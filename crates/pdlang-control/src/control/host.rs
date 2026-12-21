//! Run-time queue diagnostics, host events and the MIDI input / output objects.

use super::params::extern_decl;
use super::samplerate::PD_SAMPLERATE;
use super::symvals::makefilename::{box_format, is_pd_mkfn_box, parse_format, MkFmt};
use super::symvals::text::seq_g_targets;
use pdlang_front::compat::{ClassModel, HostRules};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;

#[cfg(test)]
#[path = "semirecv_tests.rs"]
mod semirecv_tests;
use super::msg::{is_seq_msg_in, split_msg_in};
use super::warn::{self, Warning};
use super::{
    bus_name, hv_hash_str, is_list_store, is_recv_obj, is_send_obj, qbus_name, Arg, HashSet, Node,
    NodeKind, Patch, GUI_GEN_TAG,
};

// ---- the queue path: diagnostics ---------------------------------------------

/// A class the run-time queue path does not lower.
pub(crate) const QUEUE_OBJ_REFUSAL: &str = "is not lowered by the run-time control queue";
/// A binop the run-time dispatch does not evaluate on a run-time value.
pub(crate) const QUEUE_BINOP_REFUSAL: &str =
    "a control binop on a run-time value that the run-time \
     control queue does not evaluate (only + - * / max min and the comparisons)";
/// `;` remote sends from a dispatch.
pub(crate) const QUEUE_REMOTE_REFUSAL: &str =
    "a `;` remote send on the run-time control queue path is not lowered";
/// More than 8 pending messages cannot be excluded (hvcc's `__delay` has 8 slots; a 9th trips its
/// `hv_assert`, HvControlDelay.c:61).
pub(crate) const QUEUE_SLOTS_REFUSAL: &str = "the run-time control queue cannot prove at most 8 \
     pending messages on this delay (hvcc's delay holds 8 pending messages; a 9th stops hvcc's run)";
/// libpd / pdlang mode, no finite bound proven (or one above the pool cap): the tail
/// of every such refusal, whose whole text ([`super::pipebound::queue_pd_slots_refusal`]) names the pool cap in
/// force before it.
pub(crate) const QUEUE_PD_SLOTS_REFUSAL: &str =
    "pending messages on this delay (Pd's `pipe` / `delay` keep any \
     number; the queue gives each delay a fixed pool sized to a proven bound)";
/// A flushed message that schedules on (or flushes) its own delay (hvcc's closing memclear orphans what it
/// scheduled, HvControlDelay.c:37-41).
pub(crate) const QUEUE_FLUSH_REFUSAL: &str =
    "a message flushed out of this delay can reach the same \
     delay during the flush (hvcc then drops the messages it scheduled during the flush)";
/// [`QUEUE_FLUSH_REFUSAL`] in libpd / pdlang mode.
pub(crate) const QUEUE_FLUSH_REFUSAL_PD: &str =
    "a message flushed out of this delay can reach the same \
     delay during the flush: Pd's flush outputs pending messages until none is left (src/x_time.c `pipe_flush`), \
     so a message that schedules again can keep the flush from returning";
/// A delay in samples that is not a `hv_uint32_t` (`metro` period; the cast is C UB).
pub(crate) const QUEUE_PERIOD_REFUSAL: &str =
    "a delay period whose sample count is not representable \
     as hvcc's 32-bit unsigned sample count for some sample rate <= 192 kHz (hvcc's conversion is undefined there)";
/// Host-fed receivers.
pub(crate) const QUEUE_HOST_REFUSAL: &str =
    "host / runtime input is outside the run-time control queue";
// The run-time control queue's size and loop refusals, one per cause. Each keeps "run-time control queue" so a reader
// can tell the route, and names its limit with the number (`qsize_causes_tests.rs` checks each number against the
// constant it reads: `MAX_QUEUE_FLAT_STMTS`, `MAX_QUEUE_STMTS`, `MAX_QUEUE_TARGETS` in params.rs, `MAX_DEPTH` in
// sim.rs, `MAX_EXPAND_ROUNDS` in queue_libs.rs).
/// The fully expanded (flat) dispatch program, which the analyses walk, grows past `MAX_QUEUE_FLAT_STMTS` while the
/// queue lowers the box the error names.
pub(crate) const QUEUE_FLAT_STMTS_REFUSAL: &str =
    "the run-time control queue's fully expanded dispatch program would need more than 1000000 statements here";
/// The emitted program (every dispatch body plus every shared body) is over `MAX_QUEUE_STMTS`; the site appends
/// the count and the largest dispatch target.
pub(crate) const QUEUE_STMTS_REFUSAL: &str =
    "the run-time control queue's dispatch program would need more than 50000 statements";
/// A new dispatch target past `MAX_QUEUE_TARGETS`, at the box (or host receiver) that needs it.
pub(crate) const QUEUE_TARGETS_REFUSAL: &str =
    "the run-time control queue would need more than 1024 dispatch targets (one per delay and message shape, host \
     receiver and float count, env~ / snapshot~ / threshold~ / tabplay~ / bang~ outlet and external clock)";
/// A synchronous message loop through the named box that the queue cannot emit as a bounded loop: its body recurses
/// other than as its last step, or to an enclosing loop's header, or (with the loop path off) re-enters a send still
/// being built. The site (`QSim::loop_refusal`) names the user box the loop re-enters and, before this text, the box
/// that sends the message back into it.
pub(crate) const QUEUE_LOOP_REFUSAL: &str =
    "a synchronous message loop the run-time control queue cannot build (it re-enters this box before its last \
     step, or re-enters an enclosing loop)";
/// One message's chain of boxes nested past `MAX_DEPTH`; the site (`QSim::depth_refusal`) names the loop it found on
/// the chain (the user box entered most often and the box that sends the message back into it) before this text, or
/// appends "a very long chain of boxes, or ..." when no box repeats.
pub(crate) const QUEUE_DEPTH_REFUSAL: &str =
    "the run-time control queue's message chain is nested more than 256 boxes deep here";
/// A bang into a libpd / pdlang-mode `until` whose loop nothing in the patch can stop (`QSim::pd_until_unstopped`).
pub(crate) const PD_UNTIL_UNSTOPPED_REFUSAL: &str =
    "a bang starts a loop that nothing in the patch stops (no path reaches its right inlet); Pd runs it about 4 \
     billion times, which stops the audio; send it a count, or connect a stop to its right inlet";
/// The library / value-object expansion of the queue path did not finish within `MAX_EXPAND_ROUNDS`.
pub(crate) const QUEUE_EXPAND_REFUSAL: &str =
    "the run-time control queue expands more than 10000 library and value boxes (a self-expanding abstraction?)";
/// A symbol into `__var` / an abstraction arg pdlang does not verify.
pub(crate) const QUEUE_VALUE_REFUSAL: &str =
    "a symbol stored by a value object (hvcc stores its hash) is not lowered by the run-time queue";
/// libpd / pdlang mode: a `send` / `symbol` message into `f` / `float` / `int` whose argument is a run-time symbol
/// (`qsim::pd_value_method`).
pub(crate) const PD_VALUE_RTSYM_REFUSAL: &str =
    "a `send` or `symbol` message whose argument is a run-time symbol into `f` / `float` / `int`: Pd reads the \
     symbol's text (`send` sends the stored value to that name, `symbol` converts it with strtod), which pdlang \
     does not hold at run time";
/// libpd / pdlang mode: a `send` from `f` / `float` / `int` to a name with no lowered receive, in a build that exposes
/// only the receives it lists (`qsim::pd_value_send_unlisted`), where no message box's constant `send` message names
/// it (the name was built from other boxes): the no-sender proof (`connected_plain_recvs`) counts only those
/// constant messages, so a receive of the name may have been dropped as never firing.
pub(crate) fn pd_value_send_unlowered_refusal(name: &str) -> String {
    format!(
        "a `send` from `f` / `float` / `int` to `{}`, a name no receive of this build takes: pdlang counts only a \
         message box's constant `send` message as a sender, so a receive of that name is dropped as never firing, \
         where Pd sends it the value (`--host-receive={}` or `--host-receive-all` keeps it; with no receive Pd posts \
         \"{}: no such object\")",
        name, name, name
    )
}
/// libpd / pdlang mode: a `symbol` into `f` / `float` whose text C's strtod reads as a hexadecimal float that
/// `qsim::pd_strtod` does not convert exactly (more than 53 significant bits, or a subnormal or overflowing value).
pub(crate) const PD_VALUE_HEX_REFUSAL: &str =
    "a `symbol` into `f` / `float` whose text Pd's strtod reads as a hexadecimal float of more than 53 \
     significant bits or out of the normal double range is not converted";
/// libpd / pdlang mode: a `set` into an `nbx` whose first atom is no float (Pd's `my_numbox_set` takes one `A_FLOAT`).
pub(crate) const PD_NBX_SET_REFUSAL: &str =
    "a `set` with no float into an `nbx`: Pd posts \"bad arguments for message 'set' to object 'nbx'\" and keeps the \
     value, and pdlang prints no console post";
// A list into lop~'s cutoff / vcf~'s q is lowered (hz2rad's stored cBinop k; moses' per-message threshold).
/// A pd-mode `list <ty>`'s right inlet (`append`, `prepend`: the stored list; `split`: the split point, a float) whose
/// message the queue cannot store: one that is not a constant from a message box only a `loadbang` feeds, into a
/// list kept as a compile-time value (`qsim.rs` `LStore::Static`).
pub(crate) fn queue_list_right_refusal(ty: &str) -> String {
    format!(
        "`list {}`: a run-time right inlet is not lowered by pdlang",
        ty
    )
}

/// [`queue_list_right_refusal`] for a list kept in queue cells (`qsim.rs` `LStore::Cells`), whose right-inlet message
/// has another shape than the creation atoms': `detail` says what differs.
pub(crate) fn queue_list_right_refusal_at(ty: &str, detail: &str) -> String {
    format!("{} ({})", queue_list_right_refusal(ty), detail)
}
pub(crate) const QUEUE_ARGS_REFUSAL: &str =
    "creation args of a libs/pd abstraction that pdlang does not verify on the run-time queue path";
/// A `pipe` of several creation args on the run-time queue in libpd / pdlang mode, where [`QUEUE_ARGS_REFUSAL`]'s
/// abstraction is not Pd's object: Pd's `pipe_new` (`src/x_time.c`) takes the last arg as the delay and makes one
/// slot, with an outlet of its own, of each arg before it.
pub(crate) const QUEUE_PIPE_ARGS_PD_REFUSAL: &str = "a `pipe` with more than one creation arg is not built on \
     the run-time queue path in libpd / pdlang mode (vanilla Pd's `pipe` takes its last arg as the delay and each arg \
     before it as one slot with an outlet of its own: a float, or `s` / `p` for a symbol / pointer; once the delay \
     has passed, the slots leave their outlets right to left)";

/// One step of a host event list: `Ok((hash, delay_ms, floats))` = a host message to the receiver of that
/// hvcc hash between blocks (a `pdlang_send` to its input entry's index), `Err(n)` = a `pdlang_process` of n samples.
pub type HostEvent = Result<(u32, f64, Vec<f32>), u32>;

/// hvcc's MIDI input objects (libs/pd/<x>in.pd).
pub(crate) const MIDI_IN_CLASSES: [&str; 8] = [
    "notein",
    "ctlin",
    "bendin",
    "pgmin",
    "touchin",
    "polytouchin",
    "midiin",
    "midirealtimein",
];
/// The receivers they listen on = hvcc's `count_midi_objects` list; in a
/// patch with a MIDI input object every receive of one of these names is a HOST receiver.
pub(crate) const MIDI_IN_RECEIVERS: [&str; 8] = [
    "__hv_bendin",
    "__hv_ctlin",
    "__hv_midiin",
    "__hv_midirealtimein",
    "__hv_notein",
    "__hv_pgmin",
    "__hv_polytouchin",
    "__hv_touchin",
];
/// The default of `--max-host-atoms=N` ([`HostOpts::max_atoms`]), and the most atoms of a host message that holds a
/// symbol after its first atom (or, in hvcc mode, a bang or symbol element) at every N: host messages of at most N
/// atoms are delivered: 1..=N floats, and a bang (n = 0) to an `@hv_event` receiver (hvcc mode) or to every host
/// receiver (the pd modes), whose first-hop boxes take it; in the pd modes also `symbol S` and a selector the receiver
/// takes, with 0..N-1 floats (docs/DESIGN-host-abi.md section 2). Any other message is refused by `pdlang_send`. Each
/// host receiver is ONE dispatch target whose payload is the atoms in words 0..N and the message header in word `N`
/// ([`super::QTarget::host_header`], [`super::QTarget::host_hdr_word`]).
pub const HOST_MAX_FLOATS: u32 = 4;
/// The largest `--max-host-atoms` the driver accepts: the header's 24 kind bits (bits 8-31) hold 12 atoms.
pub const HOST_ATOMS_FLAG_MAX: u32 = 12;
/// A pd-mode host target has a symbol or selector arm only for a selector whose id ([`super::QueuePlan::syms`]) is
/// below this: at N <= 4 the id is the header's bits 16-31 ([`super::QTarget::host_sym_header`]), and below 2^14 the
/// header's bits as an f32 are a finite, non-negative value.
pub const HOST_SEL_ID_MAX: u32 = 1 << 14;
/// The default queue nodes for pending host messages (hvcc: an 11 KB input ring buffer, test_midi.cpp's
/// `hv_heavy_new_with_options(48000.0, 10, 11, 0)`); a send beyond them returns 0 (hvcc: false). `--max-host-pending`
/// sets the build's count ([`HostOpts::max_pending`]).
pub const HOST_NODES: u32 = 256;
/// A MIDI input object whose patch couples control and signal objects.
/// Such a patch is lowered when every coupling is one the host-parameter path lowers
/// (`control::plan::midi_signal_plan`); the text names the rest, and the failing coupling is appended.
pub(crate) const MIDI_SIGNAL_REFUSAL: &str = "a MIDI input object in a patch whose control part meets the signal \
     graph through a coupling the run-time control queue does not lower (host MIDI input drives the signal \
     graph only through the couplings a host parameter does; hvcc accepts it)";
/// The same for a patch whose only MIDI objects are output objects (the same rule).
pub(crate) const MIDI_OUT_SIGNAL_REFUSAL: &str = "a MIDI output object in a patch whose control part meets the signal \
     graph through a coupling the run-time control queue does not lower (a patch with host MIDI output \
     drives the signal graph only through the couplings a host parameter does; hvcc accepts it)";

/// The same for a patch whose only MIDI object is a USER `s __hv_<x>out @hv_param` (no MIDI output
/// object, so the text above would be false for it). The same rule.
pub(crate) const MIDI_SEND_SIGNAL_REFUSAL: &str = "a user extern MIDI output send (`s __hv_<x>out @hv_param`) in a patch \
     whose control part meets the signal graph through a coupling the run-time control queue does not lower \
     (a patch with host MIDI output drives the signal graph only through the couplings a host parameter does; \
     hvcc accepts it)";

/// The same for a patch whose MIDI input is a user receive of one of the 8 receiver names and that
/// has NO MIDI input object (the object's text above would be false for it). The same rule.
pub(crate) const MIDI_RECV_SIGNAL_REFUSAL: &str = "a receive of a MIDI input receiver name (`r __hv_<x>in`, a host \
     receiver) in a patch whose control part meets the signal graph through a coupling the run-time control queue \
     does not lower (host MIDI input drives the signal graph only through the couplings a host parameter \
     does; hvcc accepts it)";

/// Is `n` one of hvcc's MIDI input objects?
pub(crate) fn is_midi_in_obj(n: &Node) -> bool {
    n.kind == NodeKind::Object && MIDI_IN_CLASSES.contains(&n.name.as_str())
}

/// Is `n` a receive (`r` / `receive`) of one of hvcc's 8 MIDI input receiver names? hvcc's receiver
/// set is every `__receive` grouped by NAME, its MIDI inputs are the receivers of
/// these names (RV03), and a host message reaches the receiver of its hash whatever objects the patch has (RV04 RV05):
/// such a receive is a HOST receiver with or without a MIDI input object.
pub(crate) fn is_midi_in_recv(n: &Node) -> bool {
    is_recv_obj(n) && matches!(qbus_name(n), Ok(nm) if MIDI_IN_RECEIVERS.contains(&nm.as_str()))
}

/// The text of a patch with a plain host receiver whose control part meets the signal graph through a
/// coupling the run-time queue does not lower (the cause is appended). Only ever the TAIL of another refusal.
pub(crate) const HOST_RECV_SIGNAL_REFUSAL: &str = "a receive no object of the patch sends to (a plain `r NAME`, a host receiver) \
     in a patch whose control part meets the signal graph through a coupling the run-time control queue does not lower \
     (host messages run on the run-time control queue; hvcc accepts it)";

/// The no-sender proof rule, the negative half: can anything in `p` send to a name chosen at run time? A
/// `list store` object (its `send` message hashes a symbol into a receiver name, HvControlList.c cList_store_send), an `s` /
/// `send` whose right inlet is connected (the name then comes from a message). Judged on the patch BEFORE the queue expands
/// its libs (an expanded `list store` is no longer recognisable).
pub(super) fn runtime_named_sender(p: &Patch) -> bool {
    p.nodes.iter().any(is_list_store) || send_right_inlet(p)
}

/// In the pd modes, the names every `list store` of `p` can send to, when they are known before the run
/// ([`super::msg::pd_list_store_sends_known`]), where a store's left inlet may also be fed by an object whose
/// messages never carry the `send` selector ([`never_sends_selector`]): a bang, a float, a symbol or a list into
/// the store is Pd's list method (`list_store_list`, src/x_list.c), which sends nowhere.
pub(super) fn pd_list_store_sends_known_q(p: &Patch) -> Option<Vec<String>> {
    let stores: HashSet<usize> = p
        .nodes
        .iter()
        .filter(|n| is_list_store(n))
        .map(|n| n.index.untyped())
        .collect();
    let sent = in_patch_sent_names(p)?;
    let quiet = |e: &super::Edge| {
        stores.contains(&e.dst_node.untyped())
            && e.dst_inlet == InletIdx::new(0)
            && p.node(e.src_node)
                .is_some_and(|b| never_sends_selector(b, &sent))
    };
    if !p.edges.iter().any(quiet) {
        return super::msg::pd_list_store_sends_known(p);
    }
    let mut q = p.clone();
    q.edges.retain(|e| !quiet(e));
    super::msg::pd_list_store_sends_known(&q)
}

/// Every name a connected `s` / `send` or a `;` part of `p` sends to, and in libpd / pdlang mode every name a
/// connected message box's constant `send NAME` message names ([`pd_send_msg_names`]); `None` when one of the `s` /
/// `;` names cannot be read.
pub(super) fn in_patch_sent_names(p: &Patch) -> Option<HashSet<String>> {
    let mut sent = pd_send_msg_names(p);
    for n in &p.nodes {
        if is_send_obj(n) && p.edges.iter().any(|e| e.dst_node == n.index) {
            sent.insert(qbus_name(n).ok()?);
        } else if is_seq_msg_in(p.compat, n) {
            sent.extend(
                split_msg_in(p.compat, n)
                    .ok()?
                    .remote
                    .into_iter()
                    .map(|(r, _)| r),
            );
        }
    }
    Some(sent)
}

/// libpd / pdlang mode: the names the constant `send NAME` local messages of `p`'s connected message boxes name (a
/// message whose selector is `send` and whose first argument is a symbol with no `$`), wherever the message goes.
/// Pd's `float` / `int` (`pdfloat_send`, `pdint_send`, src/x_connective.c), `list store`, `text define`, ... send to
/// that name, so [`RtReach`] and [`in_patch_sent_names`] count it: a receive of the name is kept under a listed
/// receive rule, as Pd binds it. A `send` whose name is built at run time or from other boxes (`$1`, `list prepend
/// send`) is not counted ([`super::qsim::pd_value_send_unlisted`]). Empty in hvcc mode, where no value object has a
/// `send` method.
pub(super) fn pd_send_msg_names(p: &Patch) -> HashSet<String> {
    let mut out = HashSet::new();
    if p.compat.rules().host_rules() == HostRules::Hvcc {
        return out;
    }
    for n in &p.nodes {
        if n.kind != NodeKind::Placeholder
            || n.name != "msg"
            || !p.edges.iter().any(|e| e.dst_node == n.index)
        {
            continue;
        }
        let Ok(sp) = split_msg_in(p.compat, n) else {
            continue;
        };
        for m in &sp.local {
            if let [sel, nm, ..] = m.as_slice() {
                if sel == "send" && !nm.contains('$') && nm.parse::<f64>().is_err() {
                    out.insert(nm.clone());
                }
            }
        }
    }
    out
}

/// Does no message out of `n` carry a selector other than Pd's bang, float, symbol and list? A `trigger` without an
/// `anything` / `pointer` outlet, `bang`, `float`, `int`, `loadbang`, `metro` and `delay` (each sends a bang, a float,
/// a symbol or a list only), and a receive whose name no object of the patch sends to (`sent`): it carries only
/// host messages, whose selectors are the `route` cases its first hop matches, and a `send` reaching a store from
/// the host has a run-time name, which the run-time queue refuses for that message alone.
fn never_sends_selector(n: &Node, sent: &HashSet<String>) -> bool {
    if n.kind != NodeKind::Object {
        return false;
    }
    match n.name.as_str() {
        "t" | "trigger" => n.args.iter().all(|a| match a {
            Arg::Sym(s) => matches!(
                s.as_str(),
                "b" | "bang" | "f" | "float" | "s" | "symbol" | "l" | "list"
            ),
            Arg::Num(_) => true,
        }),
        "bang" | "b" | "float" | "f" | "int" | "i" | "loadbang" | "metro" | "delay" | "del" => true,
        _ if is_recv_obj(n) => {
            matches!(qbus_name(n), Ok(nm) if !nm.is_empty() && !sent.contains(&nm))
        }
        _ => false,
    }
}

/// Is any `s` / `send` of `p` fed on its right inlet? hvcc REJECTS that connection (its error:
/// "Connections to the right inlet of a send object are not supported"); the static path refuses it with its own text. A patch with
/// one has no host receivers at all, so the run-time queue never takes it first and never accepts what hvcc rejects.
pub(super) fn send_right_inlet(p: &Patch) -> bool {
    p.nodes.iter().any(|n| {
        is_send_obj(n)
            && p.edges
                .iter()
                .any(|e| e.dst_node == n.index && e.dst_inlet == InletIdx::new(1))
    })
}

/// The plain host receivers of `p`, as (first receive node of each name in file order, name): a
/// connected `r` / `receive` with a plain name, no extern declaration, no MIDI input receiver name (those are the
/// MIDI path's), whose name NO object of the patch sends to. hvcc keeps every receiver with an outgoing connection as a receiver
/// the host addresses by the hash of its name, extern or not (HR09-HR10), and drops one
/// with no outgoing connection (HR03), so an unconnected `r` is no host receiver.
///
/// The no-sender proof rule: "no in-patch sender" must be PROVEN. A sender is any `s` / `send` with an incoming
/// connection (hvcc removes one with none, `HLangSend.reduce`), or a `;` remote part. Anything that can
/// send to a name chosen at run time makes every receive unproven, so this returns nothing and the receives stay refused:
/// a `list store` object (its `send` message), an `s` whose right inlet is connected, an `s` whose name is not a plain
/// symbol, a message box whose `;` parts cannot be read.
#[cfg(test)]
pub(super) fn plain_host_recvs(p: &Patch) -> Vec<(usize, String)> {
    plain_host_recvs_all(p)
        .into_iter()
        .filter(|(_, _, sent)| !*sent)
        .map(|(i, nm, _)| (i, nm))
        .collect()
}

/// EVERY plain host receiver of `p`, as (first receive node of each name in file order, name, sent), where `sent`
/// = a connected `s` / `send` or a `;` part of the patch sends to the name. hvcc's receiver switch does not look at
/// senders, so a connected `r NAME` WITH an in-patch sender is host-addressable too; an in-patch
/// send is a synchronous call, a host message a queued one, so the host target runs the
/// receive's connections exactly as the in-patch send does, at the host message's own timestamp.
///
/// The no-sender proof rule holds for a receive with NO in-patch sender: it is a host receiver only
/// when "no sender" is PROVEN (no `list store`, no `s` with a connected right inlet, every `s` / `;` name readable); a receive
/// WITH a sender needs no proof, so it is returned whatever else the patch holds.
///
/// Only the receives the build exposes to the host ([`with_host_receives`]) are returned: every one by default, else the names
/// listed and a value GUI's generated receive with no in-patch sender. The others are internal ([`unexposed_recvs`]).
/// hvcc mode's `__hv_bang~` (the receive of libs/pd/bang~.pd) is always returned: the module itself posts it a bang after
/// every process() call, whatever the host may send.
pub(super) fn plain_host_recvs_all(p: &Patch) -> Vec<(usize, String, bool)> {
    connected_plain_recvs(p)
        .into_iter()
        .filter(|(i, nm, sent)| nm == "__hv_bang~" || recv_exposed(p, *i, nm, *sent))
        .collect()
}

/// The connected plain receives that nothing in `p` sends to (proven, the no-sender rule) and that the build does not expose to the
/// host, as (first receive node of each name in file order, name): they never fire (`unexposed-receive`). Empty when every
/// receive is exposed (the library default).
fn unexposed_recvs(p: &Patch) -> Vec<(usize, String)> {
    if host_receives().is_none() {
        return Vec::new();
    }
    let reach = RtReach::of(p);
    connected_plain_recvs(p)
        .into_iter()
        .filter(|(i, nm, sent)| !*sent && !recv_exposed(p, *i, nm, *sent) && !reach.reaches(nm))
        .map(|(i, nm, _)| (i, nm))
        .collect()
}

/// The receive names a pd-mode in-patch sender whose target is chosen at run time may reach, as Pd binds them: a
/// message box's `;` part whose target holds a `$` (`binbuf_eval` reads the target from the incoming message), a
/// `text sequence -g` line (sent to the name its first symbol names), and a message box's constant `send NAME`
/// message ([`pd_send_msg_names`]: the box it reaches, a `float` / `int`, a `list store`, ..., sends to NAME when
/// the message arrives). [`unexposed_recvs`] keeps such a receive: it fires in Pd; the run-time queue counts its name
/// as sent (`bq_buses`). This is not the no-sender proof rule ([`connected_plain_recvs`]'s `sent`): it changes no
/// host entry.
///
/// The names are counted where the patch fixes them: a `$1` target fed only by `makefilename` boxes is a string one
/// of their formats can make, a constant text's `-g` lines name their first symbols. Any other run-time target (a
/// `$1` from a `pack`, a written text) may reach every receive. hvcc mode reaches none (its `;` targets are literal
/// names, PdMessageObject.py).
pub(super) struct RtReach {
    /// Any name may be reached.
    any: bool,
    /// The names a constant text's `-g` lines send to.
    names: HashSet<String>,
    /// The formats of the `makefilename` boxes whose strings a `$1` target may be.
    formats: Vec<MkFmt>,
}

impl RtReach {
    /// What the run-time targets of `p` may reach.
    pub(super) fn of(p: &Patch) -> RtReach {
        let mut r = RtReach {
            any: false,
            names: HashSet::new(),
            formats: Vec::new(),
        };
        if p.compat.rules().host_rules() == HostRules::Hvcc {
            return r;
        }
        match seq_g_targets(p) {
            Some(names) => r.names = names,
            None => r.any = true,
        }
        r.names.extend(pd_send_msg_names(p));
        // `binbuf_eval`'s reading: the box's atoms up to its first `;` go out of its outlet, and the first atom after
        // each `;` is the target of what follows (a box that starts with `;` has no local message).
        for n in p.nodes.iter().filter(|n| is_seq_msg_in(p.compat, n)) {
            for part in n.body.split(|t| t == "\\;").skip(1) {
                let Some(to) = part.first().map(|t| t.replace("\\$", "$")) else {
                    continue;
                };
                if !to.contains('$') {
                    continue;
                }
                match mkfn_feeds(p, n) {
                    Some(fs) if to == "$1" => r.formats.extend(fs),
                    _ => r.any = true,
                }
            }
        }
        r
    }

    /// May a run-time target be `nm`?
    pub(super) fn reaches(&self, nm: &str) -> bool {
        self.any || self.names.contains(nm) || self.formats.iter().any(|f| fmt_may_make(f, nm))
    }
}

/// The formats of the `makefilename` boxes that feed message box `n`, when only such boxes feed it (each box's
/// creation format and the constant `set <format>` messages wired into it, as `makefilename_set` takes them); `None`
/// when anything else feeds it or a format does not read.
fn mkfn_feeds(p: &Patch, n: &Node) -> Option<Vec<MkFmt>> {
    let mut out = Vec::new();
    for e in p.edges.iter().filter(|e| e.dst_node == n.index) {
        let m = p.node(e.src_node).filter(|m| is_pd_mkfn_box(m))?;
        out.push(box_format(m).ok()?);
        for f in p
            .edges
            .iter()
            .filter(|f| f.dst_node == m.index && f.dst_inlet == InletIdx::new(0))
        {
            if let Some(s) = p.node(f.src_node) {
                if let ([set, x], NodeKind::Placeholder) = (s.body.as_slice(), &s.kind) {
                    if s.name == "msg" && set == "set" {
                        out.push(parse_format(x).ok()?);
                    }
                }
            }
        }
    }
    Some(out)
}

/// Can a `makefilename` of format `f` output `nm`? Its text around the conversion is `f`'s own; an integer
/// conversion writes digits, a sign and padding (hex digits and `x` for `%x` / `%X`), every other one any text.
/// A format with no conversion outputs itself.
fn fmt_may_make(f: &MkFmt, nm: &str) -> bool {
    let Some(sp) = &f.spec else {
        return nm == f.raw || nm == f.raw.replace("%%", "%");
    };
    let Some(mid) = nm
        .strip_prefix(f.pre.as_str())
        .and_then(|r| r.strip_suffix(f.post.as_str()))
    else {
        return false;
    };
    let pad = |c: char| c.is_ascii_digit() || matches!(c, ' ' | '+' | '-');
    match sp.conv {
        b'd' | b'i' | b'u' | b'o' => !mid.is_empty() && mid.chars().all(pad),
        b'x' | b'X' => {
            !mid.is_empty()
                && mid
                    .chars()
                    .all(|c| pad(c) || c.is_ascii_hexdigit() || c == 'x' || c == 'X')
        }
        _ => true,
    }
}

thread_local! {
    /// The plain receives the build running on this thread exposes to the host ([`with_host_receives`]).
    static HOST_RECEIVES: std::cell::RefCell<Option<Vec<String>>> = const { std::cell::RefCell::new(None) };
}

/// The plain receive names the build running on this thread exposes to the host: `None` = every connected receive
/// (`--host-receive-all`, and the default outside [`with_host_receives`]), `Some(names)` = only these (`--host-receive`), besides
/// the receives that are host entries whatever the setting (externs, MIDI input names, a value GUI's receive nothing sends to).
pub fn host_receives() -> Option<Vec<String>> {
    HOST_RECEIVES.with(|c| c.borrow().clone())
}

/// The `$0` of the root canvas, in every mode: the loader numbers the root 1001, as Pd does for a patch opened first and
/// as hvcc's counter starts (`pdlang_front::pdtree`'s `$0` rule).
const ROOT_DOLLAR_ZERO: &str = "1001";

/// `nm` with each `$0` read as the root canvas's ([`ROOT_DOLLAR_ZERO`]), as a box of the root canvas spells the name:
/// `$0-freq` -> `1001-freq`. A `$` followed by more digits (`$01`, an argument number in Pd) and every other `$N` stay
/// as they are (the root canvas has no arguments).
fn root_name(nm: &str) -> String {
    let mut out = String::new();
    let mut rest = nm;
    while let Some(i) = rest.find("$0") {
        let after = &rest[i + 2..];
        out.push_str(&rest[..i]);
        if after.starts_with(|c: char| c.is_ascii_digit()) {
            out.push_str("$0");
        } else {
            out.push_str(ROOT_DOLLAR_ZERO);
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// Run `f` with [`host_receives`] = `names`, then restore the previous value (on a panic too). A name holding `$0`
/// (`--host-receive='$0-freq'`) is the root canvas's receive of that name: it is matched with `$0` read as the root's.
pub fn with_host_receives<R>(names: Option<Vec<String>>, f: impl FnOnce() -> R) -> R {
    struct Restore(Option<Vec<String>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            HOST_RECEIVES.with(|c| *c.borrow_mut() = self.0.take());
        }
    }
    let names = names.map(|ns| ns.iter().map(|nm| root_name(nm)).collect());
    let _restore = Restore(HOST_RECEIVES.with(|c| c.replace(names)));
    f()
}

/// The host messages a pd-mode host receiver takes (`--host-atoms=`, docs/DESIGN-host-abi.md section 2), one setting
/// for the whole build; hvcc mode builds the same either way.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum HostAtoms {
    /// 1..=HOST_MAX_FLOATS floats, and a bang only to an `@hv_event` receiver (and the MIDI input receivers): the
    /// smallest `pdlang_send`, for a host that sends floats only (OWL).
    Float,
    /// Also a bang, `symbol S` of a symbol the patch knows, and the selectors (with floats) a receiver's first hop
    /// takes, each as `[r NAME]` passes it on: what a Pd receive accepts.
    #[default]
    All,
}

thread_local! {
    /// The host message kinds of the build running on this thread ([`with_host_atoms`]).
    static HOST_ATOMS: std::cell::Cell<HostAtoms> = const { std::cell::Cell::new(HostAtoms::All) };
}

/// The host message kinds of the build running on this thread: what `--host-atoms=` set through [`with_host_atoms`],
/// [`HostAtoms::All`] outside one.
pub fn host_atoms() -> HostAtoms {
    HOST_ATOMS.with(|c| c.get())
}

/// Run `f` with [`host_atoms`] = `a`, then restore the previous value (on a panic too).
pub fn with_host_atoms<R>(a: HostAtoms, f: impl FnOnce() -> R) -> R {
    struct Restore(HostAtoms);
    impl Drop for Restore {
        fn drop(&mut self) {
            HOST_ATOMS.with(|c| c.set(self.0));
        }
    }
    let _restore = Restore(HOST_ATOMS.with(|c| c.replace(a)));
    f()
}

/// The largest `--max-host-pending` the driver accepts (the bound docs/CLI.md states).
pub const HOST_PENDING_FLAG_MAX: u32 = 65535;

/// The host ABI's size settings of one build (docs/DESIGN-host-abi.md section 3): one value for the whole build,
/// carried onto the control-plan thread as [`HostAtoms`] is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostOpts {
    /// `--max-host-pending=K`: the queue nodes reserved for pending host messages; the (K+1)-th pending one is
    /// refused (`pdlang_send` answers 0). [`HOST_NODES`] by default.
    pub max_pending: u32,
    /// `--host-send=<name>,...`, in command-line order: the plain sends whose messages also go to the host
    /// (`pdlang_host_send`, a type-5 descriptor entry; docs/DESIGN-host-abi.md section 6). Empty by default.
    pub sends: Vec<String>,
    /// `--max-host-atoms=N`, 1..=[`HOST_ATOMS_FLAG_MAX`]: the most atoms of a host message (`pdlang_send` answers
    /// 0 for `n > N`), and a host target's atom words ([`super::QTarget::host_hdr_word`]); [`HOST_MAX_FLOATS`] by
    /// default. Past 4 a symbol atom 0's id is in payload word 0, not the header (docs/DESIGN-host-abi.md section 3).
    pub max_atoms: u32,
    /// `-fhost-gui` (libpd and pdlang mode): the object lists its GUI and message boxes in a table addressed by box
    /// index (`pdlang_box_count`, `pdlang_box_info`; docs/DESIGN-host-gui.md). `false` by default: no table, no
    /// entry point of it.
    pub host_gui: bool,
    /// Under `-fhost-gui`, the listed boxes of the patch being lowered ([`HostOpts::add_gui_box`]; the lowering sets
    /// them from the box table, `lower/abi/hostgui.rs`), in table order. Empty otherwise.
    pub gui_boxes: std::sync::Arc<Vec<GuiBox>>,
    /// Under `-fhost-gui`, [`HostOpts::gui_boxes`] holds the box table (the lowering set it, empty for a patch with
    /// no listed box). `false` before: a pass run then (the driver's receive checks) does not know which boxes are
    /// listed, so [`super::desugar_gui`] keeps its warnings to itself there ([`gui_table_pending`]).
    pub gui_table: bool,
}

/// Is this a `-fhost-gui` build whose box table is not set yet ([`HostOpts::gui_table`])? Never without the flag.
pub(crate) fn gui_table_pending() -> bool {
    let o = host_opts();
    o.host_gui && !o.gui_table
}

#[path = "hostgui.rs"]
mod hostgui;
pub(crate) use hostgui::{
    atom_box_lowered, displayed_gui_nodes, gui_inputs, gui_keep_set, input_gui_boxes,
    listed_gui_boxes, lower_listed_atom_boxes, lower_listed_bngs, lower_listed_tgls,
    start_listed_sliders, with_gui_sources, GuiBox, GUI_LISTBOX,
};
pub(crate) use hostgui::{
    is_pd_listbox, listbox_err, PD_LISTBOX, PD_LISTBOX_MSG_REFUSAL, PD_LISTBOX_REFUSAL,
    PD_LISTBOX_TAG,
};

impl Default for HostOpts {
    fn default() -> Self {
        HostOpts {
            max_pending: HOST_NODES,
            sends: Vec::new(),
            max_atoms: HOST_MAX_FLOATS,
            host_gui: false,
            gui_boxes: Default::default(),
            gui_table: false,
        }
    }
}

impl HostOpts {
    /// Append the box-table entry `index` (class `cls`, flags `flags`: bit 0 IN, bit 1 OUT) whose node in the
    /// loaded patch is `node` (`None`: the lowering has no node of it) to [`HostOpts::gui_boxes`].
    pub fn add_gui_box(&mut self, index: u32, node: Option<usize>, cls: &'static str, flags: u32) {
        std::sync::Arc::make_mut(&mut self.gui_boxes).push(GuiBox {
            index,
            node,
            cls,
            flags,
            clip: None,
            trunc: false,
            start: None,
        });
    }

    /// The record of listed box `index` (its node in the loaded patch, before any rewrite reads its arguments): the
    /// clip of a host float into it (`hostgui::gui_input_clip`, docs/DESIGN-host-gui.md section 3 "Clipping"), which
    /// `pdlang_gui_input` applies before it queues the float.
    pub fn set_gui_record(&mut self, index: u32, record: &super::Node) {
        if let Some(b) = std::sync::Arc::make_mut(&mut self.gui_boxes)
            .iter_mut()
            .find(|b| b.index == index)
        {
            (b.clip, b.trunc) = hostgui::gui_input_clip(b.cls, record);
            b.start = hostgui::gui_start_value(b.cls, record);
        }
    }
}

/// The `--host-send` names (the build's [`host_opts`]) that a plain send of `p` uses, each with its hvcc hash (the
/// hash its type-5 entry and its `QStmt::HostSend` carry): a plain `[s NAME]` / `[send NAME]` (no extern attribute,
/// no MIDI output send) that a message reaches, or a `;` part to `NAME` of a message box that can send
/// ([`msg_box_sends`]). A name an extern send of `p` also uses is left out: that send's own entry and hook are its host
/// output already.
pub(super) fn named_host_sends(p: &Patch) -> std::collections::BTreeMap<String, u32> {
    let names = host_opts().sends;
    let mut out = std::collections::BTreeMap::new();
    if names.is_empty() {
        return out;
    }
    let (plain, ext) = send_names(p);
    for nm in names {
        if plain.contains(&nm) && !ext.contains(&nm) {
            let h = hv_hash_str(&nm);
            out.insert(nm, h);
        }
    }
    out
}

/// The constant names `p` sends to: (the plain sends' and `;` parts', the extern and MIDI output sends'). A plain
/// send counts only when a message reaches it ([`node_fed`]): an `[s NAME]` nothing feeds, or only a message box
/// nothing feeds, never sends (Pd has no message for it to pass on), so it neither gets a host-send entry nor puts
/// the patch on the run-time queue, and a `--host-send` name only such sends match is unused. A message box's `;`
/// parts count by the same rule, only when the box can send ([`msg_box_sends`]). A `;` part is one of the mode's split ([`super::msg::split_msg_in`]): in hvcc mode a box whose
/// text starts with `;` (`[; x 1(`) has no remote part, as hvcc's `PdMessageObject` reads it (its first part is the
/// local message), so it sends to no name.
fn send_names(p: &Patch) -> (HashSet<String>, HashSet<String>) {
    let mut plain: HashSet<String> = HashSet::new();
    let mut ext: HashSet<String> = HashSet::new();
    for n in &p.nodes {
        if is_send_obj(n) {
            let Some(Arg::Sym(s)) = n.args.first() else {
                continue;
            };
            if host_send_of(n).is_some() || !matches!(extern_decl(n), Ok(None)) {
                ext.insert(s.clone());
            } else if node_fed(p, n.index.untyped(), &mut HashSet::new()) {
                plain.insert(s.clone());
            }
        } else if is_seq_msg_in(p.compat, n) && msg_box_sends(p, n) {
            if let Ok(sp) = split_msg_in(p.compat, n) {
                plain.extend(sp.remote.into_iter().map(|(r, _)| r));
            }
        }
    }
    (plain, ext)
}

/// Does a message reach node `n` of `p`? When a connection enters it from a box that can send: any object, or a
/// message box that can send itself ([`msg_box_sends`]). So in libpd / pdlang mode the `[<part>( -> [s NAME]` chain
/// `desugar::lower_pd_sends` makes of an unfed box's `;` part is unfed too.
fn node_fed(p: &Patch, n: usize, seen: &mut HashSet<usize>) -> bool {
    if !seen.insert(n) {
        return false;
    }
    p.edges
        .iter()
        .filter(|e| e.dst_node == NodeId::from_untyped(n))
        .any(|e| match p.node(e.src_node) {
            Some(s) if is_msg_box(s) => msg_box_sends_in(p, s, seen),
            _ => true,
        })
}

fn is_msg_box(n: &super::Node) -> bool {
    n.kind == super::NodeKind::Placeholder && n.name == "msg"
}

/// Can message box `n` of `p` send (its local message, its `;` parts)? When a message reaches it ([`node_fed`]), or,
/// in libpd / pdlang mode under `-fhost-gui`, when the host can click it (`pdlang_box_click`,
/// docs/DESIGN-host-gui.md): a listed `msg` box of the box table, or, before the lowering set the table
/// ([`gui_table_pending`]: the driver's `unused-host-send` check), every message box. A box no message reaches and
/// the host cannot click never runs its contents.
fn msg_box_sends(p: &Patch, n: &super::Node) -> bool {
    msg_box_sends_in(p, n, &mut HashSet::new())
}

fn msg_box_sends_in(p: &Patch, n: &super::Node, seen: &mut HashSet<usize>) -> bool {
    if p.compat.rules().class_model() == ClassModel::Pd
        && (gui_table_pending() || clickable_msg_box(n.index.untyped()))
    {
        return true;
    }
    node_fed(p, n.index.untyped(), seen)
}

/// `-fhost-gui`: is node `node` a message box of the box table the host can click (`pdlang_box_click`)? Never without
/// the flag or before the lowering set the table.
pub(crate) fn clickable_msg_box(node: usize) -> bool {
    host_opts().host_gui
        && listed_gui_boxes()
            .iter()
            .any(|b| b.cls == "msg" && b.node == Some(node))
}

/// The `--host-send` names `names` that no send of `p` uses (a fed plain send, an extern send, a `;` part of a box that
/// can send), each once, in command-line order: the `unused-host-send` warnings. Each with whether `p` has sends of
/// that name that cannot send (a plain send no message reaches, a `;` part of a box that cannot send), which the
/// warning names, or none at all.
pub fn unused_host_sends(p: &Patch, names: &[String]) -> Vec<(String, bool)> {
    let (plain, ext) = send_names(p);
    let mut out: Vec<(String, bool)> = Vec::new();
    for nm in names {
        if !plain.contains(nm) && !ext.contains(nm) && !out.iter().any(|(n, _)| n == nm) {
            out.push((nm.clone(), has_send_named(p, nm)));
        }
    }
    out
}

/// Has `p` a plain send to `nm` (`[s nm]` / `[send nm]`), or a message box a `;` part to `nm` (the mode's split),
/// whether or not it can send?
fn has_send_named(p: &Patch, nm: &str) -> bool {
    p.nodes.iter().any(|n| {
        if is_send_obj(n) {
            matches!(n.args.first(), Some(Arg::Sym(s)) if s == nm)
        } else {
            is_seq_msg_in(p.compat, n)
                && split_msg_in(p.compat, n).is_ok_and(|sp| sp.remote.iter().any(|(r, _)| r == nm))
        }
    })
}

thread_local! {
    /// The host ABI settings of the build running on this thread ([`with_host_opts`]).
    static HOST_OPTS: std::cell::RefCell<HostOpts> = std::cell::RefCell::new(HostOpts::default());
}

/// The host ABI settings of the build running on this thread: what the driver's flags set through
/// [`with_host_opts`], [`HostOpts::default`] outside one.
pub fn host_opts() -> HostOpts {
    HOST_OPTS.with(|c| c.borrow().clone())
}

/// Run `f` with [`host_opts`] = `o`, then restore the previous value (on a panic too).
pub fn with_host_opts<R>(o: HostOpts, f: impl FnOnce() -> R) -> R {
    struct Restore(Option<HostOpts>);
    impl Drop for Restore {
        fn drop(&mut self) {
            if let Some(o) = self.0.take() {
                HOST_OPTS.with(|c| *c.borrow_mut() = o);
            }
        }
    }
    let _restore = Restore(Some(HOST_OPTS.with(|c| c.replace(o))));
    f()
}

/// Is the plain receive `nm` (first node `i`, `sent` = it has an in-patch sender) a host entry under [`host_receives`]? A value
/// GUI's receive name with no in-patch sender always is (the GUI is the patch's control surface): a GUI's generated receive of
/// the name, the first or beside plain receives of it (libpd / pdlang mode's send == receive GUI), or the comment a GUI
/// with no effect became (`desugar::GUI_DISPLAY_TAG`).
fn recv_exposed(p: &Patch, i: usize, nm: &str, sent: bool) -> bool {
    let gen = |n: &Node| n.body.len() == 3 && n.body[0] == GUI_GEN_TAG;
    let gui = p.node(NodeId::from_untyped(i)).is_some_and(gen)
        || p.nodes.iter().any(|n| {
            (is_recv_obj(n) && gen(n) && bus_name(n).is_ok_and(|b| b == nm))
                || (n.kind == NodeKind::Placeholder
                    && n.body.len() == 2
                    && n.body[0] == super::desugar::GUI_DISPLAY_TAG
                    && n.body[1] == nm)
        });
    name_exposed(nm, sent, gui)
}

/// Is `n` the generated `send` of a libpd / pdlang mode GUI whose send name is its receive name (`desugar_gui`: its
/// generated `receive` of the same name tagged with the same GUI)? It sends to the name only what a bang to the name makes
/// it send, so it is no sender of its own for the no-sender rule.
fn gui_echo_send(p: &Patch, n: &Node) -> bool {
    n.name == "send"
        && n.body.len() == 3
        && n.body[0] == GUI_GEN_TAG
        && p.nodes
            .iter()
            .any(|m| m.name == "receive" && m.body == n.body && m.args == n.args)
}

/// The host-receiver rule on a name, under [`host_receives`]: can the host send to a receive of `nm` (`sent` = something in
/// the patch sends to `nm`, `gui` = the receive is a value GUI's receive name)? Always with `None` (every receive
/// exposed); with `Some(names)` when `nm` is listed, or when it is a GUI's receive that nothing in the patch sends to.
pub fn name_exposed(nm: &str, sent: bool, gui: bool) -> bool {
    HOST_RECEIVES.with(|c| match &*c.borrow() {
        None => true,
        Some(names) => names.iter().any(|x| x == nm) || (!sent && gui),
    })
}

/// The classes with no effect but their outlets that send only when a message reaches them: a chain of them is a
/// display chain when its output reaches nothing else (`desugar/neverfire.rs`), and dead when all it gets comes from
/// dead boxes (there and [`without_unexposed_recvs`]).
pub(in crate::control) const PURE: &[&str] = &[
    "f",
    "float",
    "i",
    "int",
    "t",
    "trigger",
    "b",
    "bang",
    "symbol",
    "list",
    "sel",
    "select",
    "route",
    "spigot",
    "moses",
    "change",
    "swap",
    "pack",
    "unpack",
    "makefilename",
    "+",
    "-",
    "*",
    "/",
    "pow",
    "max",
    "min",
    "==",
    "!=",
    ">",
    "<",
    ">=",
    "<=",
    "&&",
    "||",
    "&",
    "|",
    "<<",
    ">>",
    "%",
    "mod",
    "div",
    "abs",
    "sqrt",
    "exp",
    "log",
    "wrap",
    "clip",
    "mtof",
    "ftom",
    "dbtorms",
    "rmstodb",
    "powtodb",
    "dbtopow",
    "tabread",
    "tabread4",
    "delay",
    "del",
    "metro",
    "pipe",
    "line",
    "timer",
    "until",
];

/// The classes that act only when a message reaches them beyond [`PURE`]: dead when every input is dead, never part
/// of a display chain (they print, send, set a value or query Pd). `samplerate~` outputs only on a bang
/// (`src/d_ugen.c` `samplerate_tilde_bang`); the desugared patch spells it [`PD_SAMPLERATE`]. The file and table
/// writers (`soundfiler`, `tabwrite`, ...) are not listed: they stay live and keep their own refusals; `tabwrite~` has
/// its own rule in `desugar/neverfire.rs`.
pub(in crate::control) const REACTIVE: &[&str] = &[
    "print",
    "s",
    "send",
    "v",
    "value",
    "pdcontrol",
    "inlet",
    "outlet",
    "samplerate~",
    PD_SAMPLERATE,
];

/// The table names of `p` (its `#X array` declarations and `table` boxes).
fn table_names(p: &Patch) -> HashSet<String> {
    let mut out: HashSet<String> = p
        .arrays
        .iter()
        .filter_map(|a| a.name.split(' ').next().map(str::to_string))
        .collect();
    for n in p
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Object && n.name == "table")
    {
        if let Some(Arg::Sym(s)) = n.args.first() {
            out.insert(s.clone());
        }
    }
    out
}

/// May [`without_unexposed_recvs`] take `n` into an unexposed receive's chain when every connection into it comes from
/// the chain: a control box of a [`PURE`] / [`REACTIVE`] class, a message box or an atom box with no receive name (an
/// atom with one is fed by its bus as well). Never a signal box (a name ending in `~`: it computes whatever reaches it,
/// and an inlet left unconnected takes its creation argument, as in Pd), nor a box that writes a table (a send, or a
/// message box's `;` part, to a table name in `tables`).
fn chain_box(p: &Patch, n: &Node, tables: &HashSet<String>) -> bool {
    match n.kind {
        NodeKind::Object => {
            let nm = n.name.as_str();
            !nm.ends_with('~')
                && nm != PD_SAMPLERATE
                && (PURE.contains(&nm) || REACTIVE.contains(&nm))
                && !(matches!(nm, "s" | "send")
                    && matches!(n.args.first(), Some(Arg::Sym(s)) if tables.contains(s)))
        }
        NodeKind::Placeholder => match n.name.as_str() {
            "msg" => split_msg_in(p.compat, n)
                .is_ok_and(|sp| sp.remote.iter().all(|(r, _)| !tables.contains(r))),
            "floatatom" | "symbolatom" | "listbox" => n.body.get(5).is_some_and(|s| s == "-"),
            _ => false,
        },
    }
}

/// The boxes of `p` that only the boxes of `start` feed, directly or through each other: the [`chain_box`] boxes
/// reached from `start` that no live box reaches. A live box is any box outside `start` that is not a [`chain_box`]
/// one, a [`chain_box`] box with no connection in (it stays as it is), and every box a live one is connected into. So a
/// box with another, live input stays, and so does everything below it; a loop among the chain's boxes (a `[f]` /
/// `[+ 1]` counter a dead `metro` drives) is taken, as nothing outside it ever starts it.
fn fed_only_by(p: &Patch, start: &HashSet<usize>) -> HashSet<usize> {
    let tables = table_names(p);
    let cand: HashSet<usize> = p
        .nodes
        .iter()
        .filter(|n| !start.contains(&n.index.untyped()) && chain_box(p, n, &tables))
        .map(|n| n.index.untyped())
        .collect();
    let fed: HashSet<usize> = p.edges.iter().map(|e| e.dst_node.untyped()).collect();
    let mut live: HashSet<usize> = p
        .nodes
        .iter()
        .map(|n| n.index.untyped())
        .filter(|i| !start.contains(i) && (!cand.contains(i) || !fed.contains(i)))
        .collect();
    let mut reached: HashSet<usize> = start.clone();
    loop {
        let before = (live.len(), reached.len());
        for e in &p.edges {
            if cand.contains(&e.dst_node.untyped()) {
                if live.contains(&e.src_node.untyped()) {
                    live.insert(e.dst_node.untyped());
                }
                if reached.contains(&e.src_node.untyped()) {
                    reached.insert(e.dst_node.untyped());
                }
            }
        }
        if (live.len(), reached.len()) == before {
            break;
        }
    }
    cand.into_iter()
        .filter(|i| reached.contains(i) && !live.contains(i))
        .collect()
}

/// `patch` with every receive the build does not expose to the host and nothing in the patch sends to ([`unexposed_recvs`],
/// judged on the patch as the control layer sees it, its GUIs' sends and receives generated) turned into a comment box (same
/// index) with its outgoing connections removed, and one `unexposed-receive` warning per such name at its first receive box.
/// Such a receive never fires, and neither does a control box that only such receives feed, directly or through each
/// other ([`fed_only_by`]): each of those becomes a comment too, with its connections in and out removed. A signal box
/// below one stays with that inlet unconnected (it takes its creation argument, as in Pd: `[sig~ 3]` keeps 3), and so does
/// a box with another input. A receive whose only senders were in such a chain (an `s`, a `;` part, a `list store`'s
/// `send`) has none left and never fires either: it goes the same way, with its own warning, until no receive is left
/// to take. Removing them changes nothing the patch does; no route (the static schedule, the run-time queue, the signal
/// lowering) sees them. With every receive exposed (the default) `patch` is returned unchanged with no warning.
pub fn without_unexposed_recvs(patch: &Patch) -> (Patch, Vec<Warning>) {
    if host_receives().is_none() {
        return (patch.clone(), Vec::new());
    }
    let mut out = patch.clone();
    let mut warnings = Vec::new();
    loop {
        let names: Vec<String> = unexposed_recvs(&super::desugar_gui(&out))
            .into_iter()
            .map(|(_, nm)| nm)
            .collect();
        if names.is_empty() {
            return (out, warnings);
        }
        let mut start: HashSet<usize> = HashSet::new();
        for nm in &names {
            let recvs: Vec<usize> = out
                .nodes
                .iter()
                .filter(|n| is_recv_obj(n) && bus_name(n).is_ok_and(|b| b == *nm))
                .map(|n| n.index.untyped())
                .collect();
            if let Some(first) = recvs.first() {
                let (cls, at) = recv_label(&out, *first);
                warnings.push(Warning::new(
                    warn::UNEXPOSED_RECEIVE,
                    at.parse().ok().map(NodeId::from_untyped),
                    format!(
                        "control: `{}` (node {}): receive '{}' has no sender and is not exposed to the host; it never \
                         fires (--host-receive={} to expose it)",
                        cls, at, nm, nm
                    ),
                )
                .about(&cls)
                .naming_receive(nm));
            }
            start.extend(recvs);
        }
        if start.is_empty() {
            return (out, warnings);
        }
        // The chain below the receives never fires either: it goes with them, and a box it feeds that stays (a signal
        // box) keeps that inlet unconnected.
        let taken = fed_only_by(&out, &start);
        out.edges.retain(|e| {
            !start.contains(&e.src_node.untyped()) && !taken.contains(&e.src_node.untyped())
        });
        out.edges.retain(|e| !taken.contains(&e.dst_node.untyped()));
        // Each box becomes a comment: no route sees a receive at all (the static schedule refuses a patch with a timing
        // class and an unconnected receive with that receive's text instead of taking the queue).
        for n in out
            .nodes
            .iter_mut()
            .filter(|n| start.contains(&n.index.untyped()) || taken.contains(&n.index.untyped()))
        {
            n.kind = NodeKind::Placeholder;
            n.name = "text".to_string();
            n.args.clear();
            n.body.clear();
        }
    }
}

/// The names of every receive (`r` / `receive`, connected or not, extern or not, a GUI's generated one) of `p`: what a
/// `--host-receive` name must match.
pub fn recv_names(p: &Patch) -> HashSet<String> {
    p.nodes
        .iter()
        .filter(|n| is_recv_obj(n))
        .filter_map(|n| bus_name(n).ok())
        .collect()
}

/// [`plain_host_recvs_all`] before the exposure setting: every connected plain receive with the no-sender proof rule.
/// The senders it counts are a connected `s` / `send` (not a GUI's echo) and a `;` part; a `list store` whose `send`
/// names are known owns the receives of those names. A name a pd-mode message box's constant `send NAME` message
/// names ([`pd_send_msg_names`]) is no sender here, so a receive of it keeps its host entry under a rule that exposes
/// it; [`RtReach`] counts it, which keeps the receive under a listed rule and makes it an in-patch bus of the
/// run-time queue. An `s` with a connected right inlet leaves "no sender" unproven: in hvcc mode, which rejects that
/// wire (HA05), the patch has no plain host receivers at all; in the pd modes a receive WITH a sender is still returned.
pub(super) fn connected_plain_recvs(p: &Patch) -> Vec<(usize, String, bool)> {
    let named_at_run_time = send_right_inlet(p);
    if named_at_run_time && p.compat.rules().host_rules() == HostRules::Hvcc {
        return Vec::new();
    }
    // A pd-mode `list store` whose `send` names are known before the run proves the other receives unsent; the
    // receives of its names are its own and no host receivers.
    let ls_known = pd_list_store_sends_known_q(p);
    let mut unproven = named_at_run_time || (runtime_named_sender(p) && ls_known.is_none());
    let ls_names = ls_known.unwrap_or_default();
    let mut senders: HashSet<String> = HashSet::new();
    for n in &p.nodes {
        if is_send_obj(n) {
            if p.edges.iter().any(|e| e.dst_node == n.index) && !gui_echo_send(p, n) {
                match qbus_name(n) {
                    Ok(nm) => {
                        senders.insert(nm);
                    }
                    Err(_) => unproven = true,
                }
            }
        } else if is_seq_msg_in(p.compat, n) {
            match split_msg_in(p.compat, n) {
                Ok(sp) => senders.extend(sp.remote.into_iter().map(|(r, _)| r)),
                Err(_) => unproven = true,
            }
        }
    }
    let mut out: Vec<(usize, String, bool)> = Vec::new();
    for n in &p.nodes {
        if !is_recv_obj(n)
            || !matches!(extern_decl(n), Ok(None))
            || !p.edges.iter().any(|e| e.src_node == n.index)
        {
            continue;
        }
        let Ok(nm) = bus_name(n) else { continue };
        if MIDI_IN_RECEIVERS.contains(&nm.as_str()) || ls_names.contains(&nm) {
            continue;
        }
        let sent = senders.contains(&nm);
        if !sent && unproven {
            continue;
        }
        if !out.iter().any(|(_, m, _)| *m == nm) {
            out.push((n.index.untyped(), nm, sent));
        }
    }
    out
}

/// How many receives that HAVE an in-patch sender one patch makes host receivers. Each costs five dispatch targets
/// (a bang and 1..4 floats) with the receive's whole downstream body in each, about 700 B of code per name; making all
/// of a large patch's internal buses addressable is not small
/// (FascinationMachine V: 18 `$0` buses, ARM `.text` +29 %, from smaller than hvcc to larger). The names over a limit are named
/// in ONE warning and answered 0 by `pdlang_send`, like any name the plan cannot take. GLOBAL names (the buses a host is
/// meant to address) get the larger share; a `$0`-derived name ("1002-vol": hvcc numbers `$0` from 1000, so it is private to its
/// abstraction instance and the host must know the instance number) the smaller. A patch with up to this many of each (every probe,
/// j93e, the corpus) is unaffected by the limits.
pub(crate) const SENT_HOST_GLOBAL_MAX: usize = 8;
/// The share of `$0`-derived names, see [`SENT_HOST_GLOBAL_MAX`].
pub(crate) const SENT_HOST_LOCAL_MAX: usize = 2;
/// The cause recorded for a global receive over [`SENT_HOST_GLOBAL_MAX`].
pub(crate) const SENT_HOST_GLOBAL_CAUSE: &str =
    "at most 8 receives that also have an in-patch sender are made host receivers per patch \
     (each costs five dispatch targets with the receive's whole body, about 700 bytes)";
/// The cause recorded for a `$0`-derived receive over [`SENT_HOST_LOCAL_MAX`].
pub(crate) const SENT_HOST_LOCAL_CAUSE: &str = "at most 2 `$0`-derived (instance-private) receives that also have an in-patch sender are \
     made host receivers per patch (each costs five dispatch targets with the receive's whole body, about 700 bytes)";

/// [`split_sent_host`]'s answer: (admitted (node, name), left out (node, name, cause)).
pub(super) type SentSplit = (Vec<(usize, String)>, Vec<(usize, String, &'static str)>);

/// Which of the receives that have an in-patch sender, given in file order as (user node, name), are made host
/// receivers: the first [`SENT_HOST_GLOBAL_MAX`] global names and the first [`SENT_HOST_LOCAL_MAX`] `$0`-derived ones (a leading digit:
/// hvcc's "1002-x"). -> (admitted, left out with the cause). The caps hold only under `--host-receive-all` ([`host_receives`]
/// `None`), where nobody chose the names; a name the user exposed by name (`--host-receive=NAME`, the only sent receives
/// listed otherwise) is always admitted, and only the queue's own bounds can leave it out (docs/DESIGN-host-abi.md section 7).
pub(super) fn split_sent_host(sent: &[(usize, String)]) -> SentSplit {
    if host_receives().is_some() {
        return (sent.to_vec(), Vec::new());
    }
    let (mut g, mut l) = (0, 0);
    let (mut admitted, mut left) = (Vec::new(), Vec::new());
    for (i, nm) in sent {
        let local = nm.starts_with(|c: char| c.is_ascii_digit());
        let (n, max, why) = if local {
            (&mut l, SENT_HOST_LOCAL_MAX, SENT_HOST_LOCAL_CAUSE)
        } else {
            (&mut g, SENT_HOST_GLOBAL_MAX, SENT_HOST_GLOBAL_CAUSE)
        };
        if *n < max {
            *n += 1;
            admitted.push((*i, nm.clone()));
        } else {
            left.push((*i, nm.clone(), why));
        }
    }
    (admitted, left)
}

/// The separator before the run-time queue's own cause in a refusal that two paths share.
pub(super) const QUEUE_REFUSES_IT: &str = "; the run-time control queue refuses it: ";

/// The static-route refusal `refusal` with the run-time queue's (or its class check's) own refusal `cause` of the
/// patch: `<refusal>; the run-time control queue refuses it: <cause>`, `cause` set
/// ([`pdlang_front::diag::Diag::joined`]), its code the cause's, else the refusal's, as the joined text reads.
pub(super) fn queue_refuses(
    refusal: pdlang_front::diag::Diag,
    cause: pdlang_front::diag::Diag,
) -> pdlang_front::diag::Diag {
    let code = cause.code.or(refusal.code);
    let d = refusal.joined(QUEUE_REFUSES_IT, cause);
    match code {
        Some(c) => d.code(c),
        None => d,
    }
}

/// How a receive is named in a diagnostic: (class, node). A GUI's generated receive names the GUI
/// box (desugar_gui's body tag), every other receive its own class and index.
pub fn recv_label(patch: &Patch, i: usize) -> (String, String) {
    match patch.node(NodeId::from_untyped(i)) {
        Some(n) if n.body.len() == 3 && n.body[0] == GUI_GEN_TAG => {
            (n.body[1].clone(), n.body[2].clone())
        }
        Some(n) => (n.name.clone(), i.to_string()),
        None => ("r".to_string(), i.to_string()),
    }
}

/// hvcc's MIDI output objects pdlang lowers (libs/pd/<x>out.pd, quoted in
/// crates/pdlang-codegen/testdata/midiout/hvcc_quotes.txt). `midiout` is the seventh
/// (libs/pd/midiout.pd).
pub(crate) const MIDI_OUT_CLASSES: [&str; 7] = [
    "noteout",
    "ctlout",
    "bendout",
    "pgmout",
    "touchout",
    "polytouchout",
    "midiout",
];
/// The float count of a MIDI output send that takes ANY message (`__hv_midiout`, `__hv_midioutport`):
/// the message passes to the host's send hook as it arrives, not as a fixed `pack`.
pub(crate) const HOST_SEND_ANY: u32 = 0;
/// The extern sends they end in (`s <name> @hv_param`) and the float
/// count their `pack` always sends = the floats hvcc's test_midi_out.cpp send hook reads.
/// A send to one of these names is a HOST OUTPUT call (`QStmt::HostSend`, `pdlang_host_send`).
/// `__hv_midiout` and `__hv_midioutport` join them with [`HOST_SEND_ANY`]: hvcc filters both from
/// its out parameters like the other six, so neither is a host parameter any more.
pub(crate) const MIDI_OUT_SENDS: [(&str, u32); 8] = [
    ("__hv_noteout", 3),
    ("__hv_ctlout", 3),
    ("__hv_polytouchout", 3),
    ("__hv_pgmout", 2),
    ("__hv_touchout", 2),
    ("__hv_bendout", 2),
    ("__hv_midiout", HOST_SEND_ANY),
    ("__hv_midioutport", HOST_SEND_ANY),
];
/// A message into a host-output send that has fewer floats than its send hook reads.
/// A LIST of at least that many floats is lowered (the hook reads the first ones, quotes89 MO05
/// MO10); this text is only for what stays refused: a message that is not all floats, or too short (hvcc's hook
/// reads fixed float indices, test_midi_out.cpp:66-117; a shorter message trips an `hv_assert` in `msg_getFloat`).
pub(crate) const HOST_SEND_SHAPE_REFUSAL: &str = "a message into an extern MIDI output send (`s __hv_<x>out \
     @hv_param`) with fewer floats than its send hook reads, or with an element that is not a float, is not \
     lowered (hvcc's send hook reads the floats at fixed places: a shorter message stops hvcc's run; a symbol or a \
     mixed message cannot be passed, `pdlang_host_send` gives the host floats only)";
/// [`HOST_SEND_SHAPE_REFUSAL`] in libpd / pdlang mode.
pub(crate) const HOST_SEND_SHAPE_REFUSAL_PD: &str = "a message into an extern MIDI output send (`s __hv_<x>out \
     @hv_param`) with fewer floats than its send hook reads, or with an element that is not a float, is not \
     lowered (pdlang's host output, `pdlang_host_send`, passes the host the MIDI message's floats only; in Pd the \
     box is a plain `send` to that name)";
/// A message into `__hv_midiout` / `__hv_midioutport` that is neither a bang nor all floats.
pub(crate) const HOST_SEND_ANY_SHAPE_REFUSAL: &str = "a message into an extern MIDI output send that takes any message \
     (`midiout`'s `s __hv_midiout @hv_param` / `s __hv_midioutport @hv_param`) that is not a bang or a list of \
     floats is not lowered (`pdlang_host_send` gives the host floats only; hvcc's hook reads element 0 as a float \
     whatever its type, and a symbol's bits are a pointer, so hvcc's own output is build dependent)";
/// The reference trace's label for a host-output call (`QMachine` / `QueuePlan::run_host`):
/// this prefix + the send hash as 8 hex digits; never a `print` label (those are plain symbols).
pub const HOST_SEND_LABEL: &str = "\u{1}pdlang_host_send:";

/// Is `n` one of the MIDI output objects pdlang lowers?
pub(crate) fn is_midi_out_obj(n: &Node) -> bool {
    n.kind == NodeKind::Object && MIDI_OUT_CLASSES.contains(&n.name.as_str())
}

/// Does `patch` hold a user `s __hv_<x>out @hv_param` (a host output call, with or without a MIDI
/// output object)?
pub fn has_midi_out_send(patch: &Patch) -> bool {
    patch.nodes.iter().any(|n| host_send_of(n).is_some())
}

/// A MIDI input or output object (a patch with one goes to the run-time queue path).
pub fn is_midi_obj(n: &Node) -> bool {
    is_midi_in_obj(n) || is_midi_out_obj(n)
}

/// `s <name> @hv_param` with `<name>` one of MIDI_OUT_SENDS: (hvcc hash, float count).
pub(super) fn host_send_of(n: &Node) -> Option<(u32, u32)> {
    if !is_send_obj(n) {
        return None;
    }
    match n.args.as_slice() {
        [Arg::Sym(s), Arg::Sym(t)] if t == "@hv_param" => MIDI_OUT_SENDS
            .iter()
            .find(|(m, _)| m == s)
            .map(|(m, k)| (hv_hash_str(m), *k)),
        _ => None,
    }
}

#[cfg(test)]
mod root_name_tests {
    use super::*;

    /// A `--host-receive` name reads each `$0` as the root canvas's; `$01` (an argument number) and `$1` stay.
    #[test]
    fn a_host_receive_name_reads_dollar_zero_as_the_roots() {
        assert_eq!(root_name("$0-freq"), "1001-freq");
        assert_eq!(root_name("a$0b$0"), "a1001b1001");
        assert_eq!(root_name("$01-x"), "$01-x");
        assert_eq!(root_name("$1-x"), "$1-x");
        assert_eq!(root_name("freq"), "freq");
        let got = with_host_receives(Some(vec!["$0-freq".into(), "pin".into()]), host_receives);
        assert_eq!(got, Some(vec!["1001-freq".to_string(), "pin".to_string()]));
    }
}
