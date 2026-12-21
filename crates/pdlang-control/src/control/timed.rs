//! The TIMED static class: symbolic timestamps, the decision tree over sample rates (`TimedPlan`).

use super::ms2samples;
#[cfg(test)]
use super::QStmt;
use super::{
    c_float_literal, cerr, ctl_succ, del_args, del_is_stop, expr_connected_in, is_ctl_supported,
    is_list_store, is_signal_obj, print_label, refused_reason, Arg, HashMap, HashSet, MAtom, Node,
    NodeKind, Patch, Sim, PD_PIPE_MSG_REFUSAL,
};
use pdlang_front::compat::{HostRules, MessageRules, RefusalText, SignalInletRule};
use pdlang_front::diag;
use pdlang_front::diag::{Code, Diag};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;

/// A `set` into `threshold~` on the timed plan, per mode.
#[cfg(test)]
#[path = "thset_tests.rs"]
mod thset_tests;

#[cfg(test)]
#[path = "pdtext_tests.rs"]
mod pdtext_tests;

/// The TIMED static class runs on the pre-queue control
/// schedule ([`Sim`], a `Patch`), BEFORE the run-time queue's bodies exist, so it never meets a [`QStmt::Loop`] in
/// the real pipeline. For symmetry with the other flat-body analyses (work point 3) it still REFUSES a body holding a
/// loop with its own name, exercised by a hand-built test plan: TIMED's symbolic-timestamp decision tree has no
/// finite unrolling of a run-time-counted loop, so it could not place its sends in time. Never treats the body as
/// run once.
#[cfg(test)]
pub(super) fn timed_loop_refusal(body: &[QStmt]) -> Option<Diag> {
    super::sim::body_has_loop(body).then(|| {
        super::sim::loop_analysis_refusal(
            "static timed schedule (the send times fixed at compile time)",
        )
    })
}

// ===========================================================================
// The TIMED static class.
//
// docs/DESIGN-control-timed.md section 6 step 1 (judged against hvcc's own C by the
// `ctlprobe-*-hvcc` rows, tests/cases/ctlprobe.mk).
// A control part that has `del` / `pipe` / `timer` dispatches reaching `print` (and
// the folded value objects), with no self-rearming delay and no
// coupling to the signal graph, has a FINITE message history rooted at the
// loadbang. Every message VALUE is a compile-time constant except `timer`'s
// (`(float) ts` / `samplerate`), but every TIMESTAMP is a sum of
// `(hv_uint32_t)(fmaxf(0, ms) * sr / 1000.0)` terms (HeavyContext.hpp:39), so the
// ORDER of the queue (HvMessageQueue.c: by ts, FIFO on ties) can depend on the
// run-time sample rate. pdlang therefore runs hvcc's queue HERE, with symbolic
// timestamps (a multiset of ms terms), and FORKS on every comparison it cannot
// decide for all sample rates. The result is a decision tree over `sum(x) <= sum(y)`
// guards whose leaves are complete print traces; `pdlang_init` evaluates the guards
// for the run-time sr and stores the chosen leaf's event table, and
// `pdlang_process` delivers each event when `now` reaches its timestamp
// (docs/STATE-ABI.md 4m-4q, docs/DESIGN-control-runtime.md section 13).
// ===========================================================================

/// hvcc's `__HV_DELAY_MAX_MESSAGES` (HvControlDelay.h:20).
pub(crate) const HV_DELAY_SLOTS: usize = 8;
/// Upper bound on the decision tree's leaves (sample-rate-dependent orderings).
pub(crate) const MAX_TIMED_LEAVES: usize = 64;
/// Upper bound on print events in one trace (one ctx table entry each).
pub(crate) const MAX_TIMED_EVENTS: usize = 256;
/// Upper bound on queue dispatches along one path (a blow-up guard; a finite
/// history is guaranteed by the self-rearming check).
pub(crate) const MAX_TIMED_DISPATCHES: usize = 1024;
/// The largest timestamp total (ms) accepted: `sum * 192 kHz / 1000 < 2^32`, so
/// no timestamp or `(hv_uint32_t)` conversion wraps at any sr <= 192 kHz.
pub(crate) const TIMED_MAX_TOTAL_MS: f64 = 4294967295.0 / 192.0;

/// NEW diagnostics of the timed path (`is_new_timed_refusal` reads them by their `id`).
pub(crate) const TIMED_QUEUE_REFUSAL: &str =
    "needs hvcc's run-time message queue (a periodic `metro`, \
     a control `line`, or a `del` / `pipe` whose output re-arms its own left inlet): not lowered \
     yet (the static timed table covers only a finite message history)";
/// [`TIMED_QUEUE_REFUSAL`] in the pd modes' words.
const TIMED_QUEUE_REFUSAL_PD: &str = "needs the run-time control queue (a periodic `metro`, \
     a control `line`, or a `del` / `pipe` whose output re-arms its own left inlet): not lowered \
     yet (the static timed table covers only a finite message history)";
/// hvcc's NOTE in HvControlDelay.c: its closing memclear orphans what was just scheduled.
pub(crate) const TIMED_FLUSH_REFUSAL: &str =
    "a message flushed out of this delay reaches the same \
     delay again during the flush (hvcc then drops what the flush just scheduled) is not supported";
pub(crate) const TIMED_TS_REFUSAL: &str = "a timed message whose timestamp can reach 2^32 samples \
     (hvcc's 32-bit sample timestamps wrap) is not supported";
pub(crate) const TIMED_MS_REFUSAL: &str = "a non-finite delay time on the timed path (hvcc's \
     conversion of it to a sample count is undefined) is not supported";
/// [`TIMED_TS_REFUSAL`] in libpd / pdlang mode: Pd's clock (`m_sched.c` `clock_set`, a double) has no bound, but the
/// timed table's delivery samples are u32 (docs/STATE-ABI.md 4o). It keeps the fragment "sample timestamps wrap" the
/// driver's `hvcc-undefined` rule names.
pub(crate) const TIMED_TS_PD_REFUSAL: &str = "a timed message whose timestamp can reach 2^32 \
     samples is not supported (Pd's clock has no such bound, but the static timed table's 32-bit sample timestamps \
     wrap there, about 6.2 hours at 192 kHz)";
/// A NaN `del` / `delay` time in libpd / pdlang mode: Pd keeps it (`delay_ft1` clamps only `g < 0`), and `clock_set`
/// puts a NaN time at the head of the clock list (no `<=` holds), where `sched_tick`'s `c_settime < next_sys_time`
/// never holds either: no clock of the patch fires again.
pub(crate) const TIMED_MS_NAN_PD_REFUSAL: &str = "a NaN delay time on the timed path is not \
     supported (Pd puts that clock at the head of its clock list, where it holds back every later clock; the static \
     timed table does not model that)";
/// An infinite `pipe` (or `makenote`) delay in libpd / pdlang mode: Pd's hang never falls due, but a `flush` still
/// sends it (`x_time.c` `pipe_flush`), so it cannot be dropped like an infinite `del`.
pub(crate) const TIMED_PIPE_INF_PD_REFUSAL: &str = "an infinite `pipe` delay on the timed path is \
     not supported (Pd keeps the message pending, never due, and a `flush` still sends it; the static timed table \
     holds only messages that fall due)";
pub(crate) const TIMED_TIMER_OUT: &str =
    "a `timer` output that reaches anything but a `print` inlet \
     directly is not lowered (its value is computed at init from the run-time sample rate)";
pub(crate) const TIMED_TIMER_ARGS: &str =
    "a `timer` creation arg is dropped by hvcc (libs/pd/timer.pd \
     has no `$1`): not verified, so it is not supported";
pub(crate) const TIMED_PIPE_ARGS: &str =
    "a `pipe` with more than one creation arg (Pd's typed pipe; \
     hvcc's libs/pd/pipe.pd keeps only `$1`) is not supported";
/// [`TIMED_PIPE_ARGS`] in libpd / pdlang mode: Pd's `pipe_new` (`src/x_time.c`) takes the last creation arg as the
/// delay and makes one slot, with an outlet of its own, of each arg before it.
pub(crate) const TIMED_PIPE_ARGS_PD: &str = "a `pipe` with more than one creation arg is not built on the \
     timed schedule in libpd / pdlang mode (vanilla Pd's `pipe` takes its last arg as the delay and each arg before \
     it as one slot with an outlet of its own: a float, or `s` / `p` for a symbol / pointer)";
pub(crate) const TIMED_BOUND_REFUSAL: &str = "the timed schedule is too large to tabulate (more \
     sample-rate-dependent orderings, print events or dispatches than pdlang's static table \
     holds) and needs the run-time queue";
pub(crate) const TIMED_INLET_REFUSAL: &str = "has no such inlet on the timed path";

/// The `id`s of the timed path's own refusals (each its text constant's name).
const TIMED_NEW: [&str; 17] = [
    // pd mode's `pipe` (never produced in hvcc mode).
    "PD_PIPE_MSG_REFUSAL",
    "TIMED_QUEUE_REFUSAL",
    "TIMED_FLUSH_REFUSAL",
    "TIMED_TS_REFUSAL",
    "TIMED_MS_REFUSAL",
    "TIMED_TS_PD_REFUSAL",
    "TIMED_MS_NAN_PD_REFUSAL",
    "TIMED_PIPE_INF_PD_REFUSAL",
    "TIMED_TIMER_OUT",
    "TIMED_TIMER_ARGS",
    "TIMED_PIPE_ARGS",
    "TIMED_PIPE_ARGS_PD",
    "TIMED_BOUND_REFUSAL",
    "TIMED_INLET_REFUSAL",
    // Reported from the timed path too (makenote / random in a timed patch).
    "RANDOM_SEED_REFUSAL",
    "RANDOM_SEED_RANGE_REFUSAL",
    "LIB_LOADBANG_TIE_REFUSAL",
];

/// A `__random` output that depends on hvcc's compile-time seed. Every user `random` box has a seed (supplied or
/// default, `random_seed_map`), so this is left for a `__random` with no user box behind it (hvcc's seed:
/// `HLangRandom.reduce`).
pub(crate) const RANDOM_SEED_REFUSAL: &str =
    "a `random` that outputs before a `seed` message has set \
     its state: hvcc seeds every `__random` at compile time with Python's unseeded \
     `random.uniform(-2147483647, 2147483648)`, a different value on every \
     build, so that output cannot be reproduced";
/// `o->state = (hv_uint32_t) msg_getFloat(m, 0)` (HvControlRandom.c:40) is
/// undefined in C unless the float's integral part fits a `hv_uint32_t`.
pub(crate) const RANDOM_SEED_RANGE_REFUSAL: &str =
    "a `random` seed whose conversion to hvcc's 32-bit unsigned state \
     is undefined in C (NaN, or not in (-1, 2^32)), so it is not supported";
/// `symbol <word>` initialises hvcc's `__var` with `cVar_init_s` (a hash).
pub(crate) const SYMBOL_HASH_ARG_REFUSAL: &str =
    "a `symbol` whose creation arg is a symbol: hvcc's \
     `__var` stores it as a hash and outputs that hash, which pdlang \
     does not lower, so it is not supported (a numeric arg is lowered)";
/// [`SYMBOL_HASH_ARG_REFUSAL`] in libpd / pdlang mode, where a `symbol <word>` that feeds only `list store` messages
/// is still carried as a hash: Pd's `symbol` (`src/x_connective.c`) outputs the word itself, so a
/// `list store` holding it outputs `symbol <word>`.
pub(crate) const SYMBOL_HASH_ARG_REFUSAL_PD: &str =
    "a `symbol` whose creation arg is a symbol, into a `list store` \
     message: vanilla Pd outputs the word itself (the `list store` then outputs `symbol <word>`), but pdlang \
     stores it as a hash, which it lowers only as a `list store` `send` name, so it is not supported";
/// hvcc's `depth * 1000 - instance` priority stops ordering by depth past 1000 receivers.
pub(crate) const LOADBANG_1000_REFUSAL: &str =
    "several loadbangs in a patch of 1000 or more objects: \
     hvcc's receiver priority `depth * 1000 - instance` may then order a shallower loadbang first, \
     which pdlang does not model, so it is not supported";
/// A libs/pd abstraction's loadbang at the user loadbang's canvas depth.
pub(crate) const LIB_LOADBANG_TIE_REFUSAL: &str =
    "its libs/pd abstraction has a loadbang at the same \
     canvas depth as the patch's own loadbang: hvcc orders the two by pd2hv's receiver instance \
     counter (PdReceiveObject priority `depth * 1000 - instance`), which pdlang does not model, \
     so it is not supported";

/// Is `e` (or a cause it joins) one of the timed path's own refusals ([`TIMED_NEW`], [`SIGCTL_NEW`])?
pub(super) fn is_new_timed_refusal(e: &Diag) -> bool {
    e.holds_any(&TIMED_NEW) || e.holds_any(&SIGCTL_NEW)
}

/// The timed classes of a patch (any one makes it a candidate).
fn is_timed_obj(n: &Node) -> bool {
    n.kind == NodeKind::Object
        && matches!(
            n.name.as_str(),
            "del" | "delay" | "pipe" | "timer" | "metro" | "line"
                // libs/pd/makenote.pd contains a `pipe`.
                | "makenote"
        )
}

/// A patch the timed path may lower: it has a timed object and its
/// control part is DECOUPLED from the signal graph (no edge between a signal
/// object and a control object, either way), as the model's control-only subset.
/// A `list store` makes a patch a candidate too (its `send` is lowered only on
/// the timed path, whose events can be deferred to the next process() call).
pub(super) fn timed_eligible(patch: &Patch) -> bool {
    let sigctl = has_sigctl(patch);
    // The timed model does not lower a control `expr` (QSim::expr_q on the run-time
    // queue does); a signal-coupled patch with a connected one is left to the coupled queue entry (c63_queue_entry),
    // which keeps the queue's message-driven `sig~` cells. A decoupled one still takes the timed path's queue fallback.
    if sigctl && patch.nodes.iter().any(expr_connected_in(patch)) {
        return false;
    }
    if !sigctl
        && !patch
            .nodes
            .iter()
            .any(|n| is_timed_obj(n) || is_list_store(n))
    {
        return false;
    }
    patch
        .edges
        .iter()
        .all(|e| match (patch.node(e.src_node), patch.node(e.dst_node)) {
            // A `snapshot~` whose float sets a `sig~` var is a message
            // into the signal graph (scheduled for the next sample); the timed model has no such coupling, the run-time
            // queue lowers it. (Without this guard the edge counted as signal -> signal and was dropped.)
            (Some(s), Some(d)) if s.name == "snapshot~" && d.name == "sig~" => false,
            (Some(s), Some(d)) => {
                is_signal_obj(s) == is_signal_obj(d)
                    // The signal -> control coupling (and only it): a message into a
                    // `sig~` / `snapshot~` / `threshold~`, a signal -> control object's message outlet.
                    || (sigctl
                        && !is_signal_obj(s)
                        && (d.name == "sig~" || crate::pdparse::is_sigctl_class(&d.name)))
                    || (sigctl && crate::pdparse::is_sigctl_class(&s.name) && !is_signal_obj(d))
            }
            _ => false,
        })
}

/// Pd's post (`error: ...`) for a `threshold~` `set` without four leading floats (`pd_typedmess`'s `badarg`,
/// `m_class.c`).
pub(super) const THR_SET_BADARG: &str = "bad arguments for message 'set' to object 'threshold~'";

/// `threshold~`'s creation args as `sSchmitt_init` stores them [T1 T3]: `$1..$4` =
/// trigValue, trigDebounce, restValue, restDebounce (`@hv_arg` default 0, C float literals);
/// the dead times clamped `>= 0`. A dead time whose `(int)(deb * sr / 1000)` overflows an int at
/// 192 kHz is C UB in hvcc: refused.
pub(super) fn thr_args(n: &Node) -> Result<(f32, f32, f32, f32), Diag> {
    if n.args.len() > 4 {
        return Err(cerr::<Diag>(n, SIGCTL_ARGS_REFUSAL)
            .id("SIGCTL_ARGS_REFUSAL")
            .code(Code::BadArgument));
    }
    let mut v = [0.0f32; 4];
    for (i, a) in n.args.iter().enumerate() {
        match a {
            Arg::Num(x) => v[i] = c_float_literal(*x),
            _ => {
                return Err(cerr::<Diag>(n, SIGCTL_ARGS_REFUSAL)
                    .id("SIGCTL_ARGS_REFUSAL")
                    .code(Code::BadArgument))
            }
        }
    }
    let t_deb = v[1].max(0.0);
    let r_deb = v[3].max(0.0);
    for d in [t_deb, r_deb] {
        // NaN or >= 2^31 - 1 samples at 192 kHz: refused.
        let fits = (d as f64 * 192000.0 / 1000.0).partial_cmp(&2147483647.0)
            == Some(std::cmp::Ordering::Less);
        if !fits {
            return Err(cerr::<Diag>(n, SIGCTL_DEB_REFUSAL)
                .id("SIGCTL_DEB_REFUSAL")
                .code(Code::HvccUndefined));
        }
    }
    Ok((v[0], t_deb, v[2], r_deb))
}

/// The first node index of a flattened sub-canvas (pdparse `SUB_BASE`): a node below
/// it is on the root canvas.
pub(super) const NESTED_INDEX_BASE: usize = crate::pdparse::SUB_BASE;

/// hvcc's order of the `snapshot~` signal functions [N4]. hv2ir
/// `HeavyGraph.order_signal_objects`: for every LEAF of the graph (an object with no outgoing
/// connection) in object order, `get_parent_order` = a post-order walk over each inlet's
/// connections (inlet order, connection order), each object placed once; `__hv_sample_f` runs
/// in that order. pdlang applies it to the flattened patch: leaves in node-index order (root
/// file order), parents by (inlet, `#X connect` order). Only root-canvas `snapshot~`s reach here
/// when there are several (`NESTED_INDEX_BASE`).
pub(super) fn snapshot_signal_order(patch: &Patch, snaps: &[&Node]) -> Vec<usize> {
    if snaps.is_empty() {
        return Vec::new();
    }
    let want: HashSet<usize> = snaps.iter().map(|n| n.index.untyped()).collect();
    let mut nodes: Vec<usize> = patch.nodes.iter().map(|n| n.index.untyped()).collect();
    nodes.sort_unstable();
    // Each node's incoming connections as (inlet, connection order, source), sorted; and the nodes with an outgoing
    // one. Built once: a scan of every edge per node is quadratic in a patch of many abstraction instances.
    let has_out: HashSet<usize> = patch.edges.iter().map(|e| e.src_node.untyped()).collect();
    let mut ins_of: HashMap<usize, Vec<(InletIdx, usize, usize)>> = HashMap::new();
    for (i, e) in patch.edges.iter().enumerate() {
        ins_of.entry(e.dst_node.untyped()).or_default().push((
            e.dst_inlet,
            i,
            e.src_node.untyped(),
        ));
    }
    for v in ins_of.values_mut() {
        v.sort_unstable();
    }
    let mut seen: HashSet<usize> = HashSet::new();
    let mut order: Vec<usize> = Vec::new();
    for &leaf in &nodes {
        if has_out.contains(&leaf) {
            continue;
        }
        // iterative post-order over parents
        let mut stack: Vec<(usize, bool)> = vec![(leaf, false)];
        while let Some((x, done)) = stack.pop() {
            if done {
                if want.contains(&x) {
                    order.push(x);
                }
                continue;
            }
            if !seen.insert(x) {
                continue;
            }
            stack.push((x, true));
            // pushed in reverse so the first inlet's first connection is walked first
            for &(_, _, p) in ins_of.get(&x).into_iter().flatten().rev() {
                if !seen.contains(&p) {
                    stack.push((p, false));
                }
            }
        }
    }
    for n in snaps {
        if !order.contains(&n.index.untyped()) {
            order.push(n.index.untyped());
        }
    }
    order
}

/// Does the patch hold a signal -> control object (`snapshot~`, `threshold~`)?
pub(super) fn has_sigctl(patch: &Patch) -> bool {
    patch
        .nodes
        .iter()
        .any(|n| n.kind == NodeKind::Object && crate::pdparse::is_sigctl_class(&n.name))
}

/// A q message into `vcf~`'s control inlet 2 outside the run-time control queue.
pub(crate) const VCF_Q_STATIC_REFUSAL: &str =
    "the q inlet of `vcf~` is a control inlet (libs/pd vcf~.pd `inlet \
     q`); pdlang lowers a q message only on the run-time control queue, not on the static \
     loadbang schedule";

/// The NEW diagnostics of the signal -> control objects (reported as they are).
pub(crate) const SIGCTL_MANY_REFUSAL: &str =
    "more than one `snapshot~` / more than one `threshold~` in a \
     patch: the order of their outputs within one sample follows hvcc's signal-function order, \
     which pdlang does not model";
/// [`SIGCTL_MANY_REFUSAL`] in libpd / pdlang mode: Pd's `snapshot~` outputs, when banged, the sample its DSP routine
/// last stored (`snapshot_tilde_bang`), and `threshold~` outputs from a clock its DSP routine sets (`src/d_ctl.c`).
pub(crate) const SIGCTL_MANY_REFUSAL_PD: &str =
    "more than one `snapshot~` (one of them in a sub-patch) / more \
     than one `threshold~` in a patch: a vanilla Pd `snapshot~`, when banged, outputs at once the last sample of the \
     previous DSP block, in message order, and a `threshold~` outputs from a clock its DSP routine sets; pdlang does \
     not model the order of their outputs within one sample in such a patch";
pub(crate) const SIGCTL_SNAP_OUT_REFUSAL: &str =
    "a `snapshot~` output that reaches anything but a \
     `print` inlet directly: its value is a run-time signal sample (like `timer`'s)";
pub const SIGCTL_THR_OUT_REFUSAL: &str = "a `threshold~` output that reaches anything but `print` \
     (directly or through a `bng`): its bangs are run-time signal events";
pub(crate) const SIGCTL_ARGS_REFUSAL: &str =
    "creation args of a signal -> control object that hvcc's \
     libs/pd abstraction does not take as numbers (`snapshot~` takes none, `threshold~` at most \
     four numbers)";
pub(crate) const SIGCTL_DEB_REFUSAL: &str =
    "a `threshold~` dead time whose `(int)(ms * sr / 1000)` \
     overflows an int at some sample rate <= 192 kHz (C undefined behaviour in hvcc)";
pub(crate) const SIGCTL_INLET_REFUSAL: &str =
    "a signal into a signal -> control object inlet other \
     than its left (signal) inlet";
pub(crate) const SIGCTL_LET_ORDER_REFUSAL: &str = "a message into a sub-patch `inlet~` that has no signal \
     connection while its left outlet is connected: whether hvcc sends the message there is not modelled";
/// [`SIGCTL_LET_ORDER_REFUSAL`] in libpd / pdlang mode: Pd's `inlet~` passes a message out of its right outlet
/// (`src/g_io.c` `vinlet_fwd`).
pub(crate) const SIGCTL_LET_ORDER_REFUSAL_PD: &str = "a message into a sub-patch `inlet~` that has no \
     signal connection while its left outlet is connected: vanilla Pd's `inlet~` passes the message out of its right \
     outlet, a sub-patch shape pdlang does not build in libpd / pdlang mode";
/// The `id`s of the timed path's signal -> control refusals.
pub(super) const SIGCTL_NEW: [&str; 9] = [
    "SIGCTL_LET_ORDER_REFUSAL",
    "SIGCTL_LET_ORDER_REFUSAL_PD",
    "SIGCTL_MANY_REFUSAL",
    "SIGCTL_MANY_REFUSAL_PD",
    "SIGCTL_SNAP_OUT_REFUSAL",
    "SIGCTL_THR_OUT_REFUSAL",
    "SIGCTL_ARGS_REFUSAL",
    "SIGCTL_DEB_REFUSAL",
    "SIGCTL_INLET_REFUSAL",
];

/// `refused_reason`, with the timed path's classes: `pipe` / `timer` are lowered,
/// `metro` / control `line` get the NEW run-time-queue diagnostic.
pub(super) fn refused_reason_m(n: &Node, timed: bool) -> Option<&'static str> {
    if timed && n.kind == NodeKind::Object {
        match n.name.as_str() {
            "pipe" | "timer" => return None,
            // Lowered on the timed path (only a patch timed_eligible admits reaches it).
            "snapshot~" | "threshold~" => return None,
            "metro" | "line" => return Some(TIMED_QUEUE_REFUSAL),
            _ => {}
        }
    }
    refused_reason(n)
}

pub(super) fn is_ctl_supported_m(n: &Node, timed: bool) -> bool {
    is_ctl_supported(n)
        // A `soundfiler` whose load-time read was embedded (pd modes only, soundfiler.rs): `Sim` sends its outlets'
        // constants when its read message arrives.
        || (n.kind == NodeKind::Object && n.name == super::soundfiler::SF_EMBEDDED)
        || (timed
            && n.kind == NodeKind::Object
            && matches!(
                n.name.as_str(),
                "pipe" | "timer" | "snapshot~" | "threshold~"
            ))
}

/// `pipe`'s delay (libs/pd/pipe.pd `@hv_arg \$1 delay float 0`). In libpd / pdlang mode a symbol delay is Pd's 0
/// (`pipe_new`, `src/x_time.c:437-466` at pure-data f009fd8d, posts `bad time delay value` and makes a one-float
/// pipe of delay 0; the post is not modelled).
pub(super) fn pipe_arg_ms(patch: &Patch, n: &Node) -> Result<f32, Diag> {
    match n.args.as_slice() {
        [] => Ok(0.0),
        [Arg::Num(v)] => Ok(c_float_literal(*v)),
        [Arg::Sym(_)] if patch.compat.rules().message_rules() == MessageRules::Pd => Ok(0.0),
        [Arg::Sym(_)] => Err(cerr::<Diag>(n, "the pipe delay arg is not a number")
            .code(Code::BadArgument)
            .arg_not_a_number()),
        _ if patch.compat.rules().refusal_text() == RefusalText::PdMode => {
            Err(cerr::<Diag>(n, TIMED_PIPE_ARGS_PD)
                .id("TIMED_PIPE_ARGS_PD")
                .code(Code::BadArgument))
        }
        _ => Err(cerr::<Diag>(n, TIMED_PIPE_ARGS)
            .id("TIMED_PIPE_ARGS")
            .code(Code::BadArgument)),
    }
}

pub(super) fn timed_ms_ok(n: &Node, ms: f32) -> Result<(), Diag> {
    if !ms.is_finite() {
        return Err(cerr::<Diag>(n, TIMED_MS_REFUSAL)
            .id("TIMED_MS_REFUSAL")
            .code(Code::HvccUndefined));
    }
    Ok(())
}

/// [`timed_ms_ok`] by the patch's mode. hvcc mode refuses every non-finite time. libpd / pdlang mode takes Pd's:
/// a `del` / `delay` clamps a negative time to 0 (`x_time.c` `delay_ft1`; -inf too) and an infinite one never falls
/// due (`clock_set` at +inf, which `sched_tick` never reaches: [`Sim::tschedule`] drops it), but a NaN one stops the
/// clock list ([`TIMED_MS_NAN_PD_REFUSAL`]); a `pipe` / `makenote` hang takes `deltime >= 0 ? deltime : 0` (`x_time.c`
/// `pipe_list`, `x_midi.c` `makenote_float`: NaN and -inf are 0), and an infinite one stays pending for `flush`
/// ([`TIMED_PIPE_INF_PD_REFUSAL`]).
pub(super) fn timed_ms_ok_m(patch: &Patch, n: &Node, ms: f32) -> Result<(), Diag> {
    if !patch.compat.rules().clock().is_pd() {
        return timed_ms_ok(n, ms);
    }
    if matches!(n.name.as_str(), "del" | "delay") {
        if ms.is_nan() {
            return Err(cerr::<Diag>(n, TIMED_MS_NAN_PD_REFUSAL).id("TIMED_MS_NAN_PD_REFUSAL"));
        }
    } else if ms == f32::INFINITY {
        return Err(cerr::<Diag>(n, TIMED_PIPE_INF_PD_REFUSAL).id("TIMED_PIPE_INF_PD_REFUSAL"));
    }
    Ok(())
}

/// The refusal of `n` with `what`, a text holding [`TIMED_QUEUE_REFUSAL`]: coded `static-schedule` in hvcc mode only;
/// the pd modes say [`TIMED_QUEUE_REFUSAL_PD`] in its place, words that name no hvcc rule and take no code.
pub(super) fn timed_queue_refusal(patch: &Patch, n: &Node, what: &str) -> Diag {
    match patch.compat.rules().refusal_text() {
        RefusalText::Hvcc => cerr::<Diag>(n, what)
            .id("TIMED_QUEUE_REFUSAL")
            .code(Code::StaticSchedule),
        RefusalText::PdMode => cerr::<Diag>(
            n,
            &what.replacen(TIMED_QUEUE_REFUSAL, TIMED_QUEUE_REFUSAL_PD, 1),
        )
        .id("TIMED_QUEUE_REFUSAL"),
    }
}

/// A `del` / `pipe` whose output can reach its own LEFT inlet (through any control
/// path or bus) re-arms itself: an unbounded event stream (DESIGN-control-timed
/// section 2). Refused with the run-time-queue diagnostic.
pub(super) fn check_self_rearming(
    patch: &Patch,
    out: &HashMap<(usize, OutletIdx), Vec<(usize, InletIdx)>>,
    send_name: &HashMap<usize, String>,
    bus: &HashMap<String, Vec<usize>>,
) -> Result<(), Diag> {
    for n in &patch.nodes {
        if !(n.kind == NodeKind::Object && matches!(n.name.as_str(), "del" | "delay" | "pipe")) {
            continue;
        }
        let start = n.index;
        let mut seen: HashSet<usize> = HashSet::new();
        let mut stack: Vec<usize> = ctl_succ(patch, out, send_name, bus, start.untyped());
        let feeds_left = |v: usize| {
            out.iter()
                .any(|((s, _), ds)| *s == v && ds.contains(&(start.untyped(), InletIdx::new(0))))
        };
        if feeds_left(start.untyped()) {
            return Err(timed_queue_refusal(patch, n, TIMED_QUEUE_REFUSAL));
        }
        while let Some(v) = stack.pop() {
            if !seen.insert(v) {
                continue;
            }
            if feeds_left(v) {
                return Err(timed_queue_refusal(patch, n, TIMED_QUEUE_REFUSAL));
            }
            if v != start.untyped() {
                stack.extend(ctl_succ(patch, out, send_name, bus, v));
            }
        }
    }
    Ok(())
}

/// A symbolic timestamp: the multiset of positive ms terms whose
/// `(hv_uint32_t)(ms * sr / 1000.0)` values sum to it (sorted ascending; an empty
/// expression is ts 0). A delay of `ms <= 0` contributes 0 samples and no term.
pub(crate) type TsExpr = Vec<f32>;

/// The term of a [`TsExpr`] that is exactly ONE SAMPLE at every sample rate (hvcc's
/// `snapshot~` output, `(i + HV_N_SIMD) & ~mask` = i + 1 under HV_SIMD_NONE [N2]). Every real ms
/// term is > 0, so this negative value is never a delay; it sorts first.
pub const TS_ONE_SAMPLE: f32 = -1.0;

fn is_one_sample(ms: f32) -> bool {
    ms.to_bits() == TS_ONE_SAMPLE.to_bits()
}

/// The bound check's ms total of a timestamp (a one-sample term counts as 1 ms: >= 1 sample at
/// every sr >= 1 kHz, so the bound stays conservative).
fn ts_total_ms(t: &[f32]) -> f64 {
    t.iter()
        .map(|x| if is_one_sample(*x) { 1.0 } else { *x as f64 })
        .sum()
}

/// The refusal of `n`'s timestamp past [`TIMED_MAX_TOTAL_MS`], by the patch's mode.
fn ts_refusal(patch: &Patch, n: &Node) -> Diag {
    let (why, id) = if patch.compat.rules().refusal_text() == RefusalText::PdMode {
        (TIMED_TS_PD_REFUSAL, "TIMED_TS_PD_REFUSAL")
    } else {
        (TIMED_TS_REFUSAL, "TIMED_TS_REFUSAL")
    };
    cerr::<Diag>(n, why).code(Code::HvccUndefined).id(id)
}

/// `t` + one sample.
fn ts_push_sample(t: &TsExpr) -> TsExpr {
    let mut v = t.clone();
    v.insert(0, TS_ONE_SAMPLE);
    v
}

/// One term's samples: `ms2samples`, or 1 for [`TS_ONE_SAMPLE`].
pub(crate) fn term_samples(ms: f32, sr: f64) -> u32 {
    if is_one_sample(ms) {
        1
    } else {
        ms2samples(ms, sr)
    }
}

fn ts_push(t: &TsExpr, ms: f32) -> TsExpr {
    let mut v = t.clone();
    if ms > 0.0 {
        let at = v.partition_point(|x| *x <= ms);
        v.insert(at, ms);
    }
    v
}

/// One atom of a timed print: a compile-time constant, or (`timer`) a value the
/// init code computes in f32 from two timestamps (index into the event's timers).
#[derive(Clone, Debug, PartialEq)]
pub enum TAtom {
    C(MAtom),
    Timer(usize),
    /// The value `snapshot~` read (its ctx cell, written at the end of the read sample).
    /// The cell of the k-th `snapshot~` of `SigCtl::snaps`.
    Snap(usize),
}

/// What a timed template DOES when its event is delivered (before the
/// sample, like a print). `Print` for every template of a plan without a signal -> control class.
#[derive(Clone, Debug, PartialEq)]
pub enum TAct {
    /// `pdlang_host_print` (the template's label + atoms).
    Print,
    /// A float into a message-driven `sig~` (`sVarf_onMessage`, [O2]): its value cell := v.
    Sig { node: usize, v: f32 },
    /// A float into `threshold~`'s right inlet: state := (v != 0) ? 1 : 0 and, in hvcc mode
    /// (`sSchmitt_onMessage` inlet 2, [T3]), debounce counter := 0; in libpd / pdlang mode
    /// (`threshold_tilde_ft1`, `d_ctl.c:791-795`), the dead time left := 0.
    SchmittState { v: f32 },
    /// Under -fcompat=libpd / pdlang, `set hi hidead lo lodead` into `threshold~`
    /// (`threshold_tilde_set`, `d_ctl.c:777-789`): its thresholds and dead times := these (`lo` already
    /// clamped to `hi`); the state and a running dead time stay.
    SchmittSet {
        hi: f32,
        hidead: f32,
        lo: f32,
        lodead: f32,
    },
    /// The `snapshot~` read at THIS sample (`__hv_sample_f` after the chunk's messages, [N2]):
    /// arm it; the per-sample code stores the input sample into the snap cell and disarms.
    /// Of the k-th `snapshot~` of `SigCtl::snaps`.
    SnapArm(usize),
    /// Under -fcompat=libpd / pdlang, `set v` into the k-th `snapshot~`
    /// (`snapshot_tilde_set`, `d_ctl.c:485-494`): its value cell := v.
    SnapSet { k: usize, v: f32 },
}

/// `threshold~` = libs/pd/threshold~.pd = `__schmitt~f $1 $2 $3 $4` [T1]: the creation
/// args as sSchmitt_init stores them [T3] and, per outlet (0 trigger, 1 rest), the print labels a
/// bang out of it reaches (through bng's `__cast_b`), in hvcc's call order.
#[derive(Clone, Debug, PartialEq)]
pub struct ThrPlan {
    pub node: usize,
    pub t_val: f32,
    pub t_deb: f32,
    pub r_val: f32,
    pub r_deb: f32,
    pub outs: [Vec<String>; 2],
    /// Under -fcompat=libpd / pdlang the kernel is Pd's `threshold_tilde_perform` (its dead time counted per
    /// tick in ms, one crossing per tick at most; `set` messages change the thresholds and dead times), and a
    /// bang's print reports Pd's logical time, the end of the tick that computed the crossing
    /// (`threshold_tilde_tick` runs from a 0-delay clock set during `dsp_tick`, `d_ctl.c:797-840`,
    /// `m_sched.c:386-389`). hvcc mode: `__hv_schmitt_f`, the bang at its sample.
    pub pd: bool,
}

/// The signal -> control objects of a timed plan (at most one of each).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct SigCtl {
    /// The `snapshot~` nodes, in hvcc's signal-function order (their values feed
    /// `TAtom::Snap(k)` print atoms only). Several, all on the
    /// root canvas.
    pub snaps: Vec<usize>,
    pub thr: Option<ThrPlan>,
    /// Under -fcompat=libpd / pdlang (`patch.compat`), each snapshot~'s value cell
    /// holds the last sample of the last computed tick (Pd's `snapshot_tilde_perform`) and a bang reads it at once.
    pub pd: bool,
}

/// One print event of a trace: its timestamp, its (label, atoms) template, and per
/// `TAtom::Timer` the (now, start) timestamps (`None` start = the `-`'s k = 0).
#[derive(Clone, Debug, PartialEq)]
pub struct TEvent {
    pub ts: TsExpr,
    /// Under `-fcompat=libpd`, the event's Pd time `s` (Pd time units, [`super::pd_time`] summed
    /// in delivery order from 0), whose sample [`super::pd_print_ts`] a print reports. `None` in hvcc mode.
    pub pd: Option<f64>,
    pub tpl: usize,
    pub timers: Vec<(TsExpr, Option<TsExpr>)>,
}

/// The decision tree: `Le` tests `sum(x) <= sum(y)` (u32 sums of truncated terms).
#[derive(Clone, Debug, PartialEq)]
pub enum TTree {
    Leaf(usize),
    Le {
        x: TsExpr,
        y: TsExpr,
        yes: Box<TTree>,
        no: Box<TTree>,
    },
}

/// The timed plan: templates, one event list per leaf, and the tree.
#[derive(Clone, Debug, PartialEq)]
pub struct TimedPlan {
    pub templates: Vec<(String, Vec<TAtom>)>,
    pub leaves: Vec<Vec<TEvent>>,
    /// Per leaf, the DEFERRED print events (a `list store` `send` reaching a
    /// receive -> `print`), in send order: hvcc delivers each at the start of the process()
    /// call AFTER the one its `ts` falls in, stamped with the start of that earlier call
    /// (docs/DESIGN-control-runtime.md section 20). EMPTY (no leaf at all) on every plan
    /// without one, so their IR is unchanged.
    pub deferred: Vec<Vec<TEvent>>,
    pub tree: TTree,
    /// Per template, its action (aligned with `templates`); EMPTY on every plan without a
    /// signal -> control class (all prints, unchanged IR).
    pub acts: Vec<TAct>,
    /// `Some(hz)` when the tree was built under the sample-rate floor
    /// [`TIMED_SR_FLOOR_HZ`] (the unrestricted tree exceeded [`MAX_TIMED_LEAVES`]); `None` on every
    /// plan the unrestricted exploration tabulates (unchanged trees and IR).
    pub(crate) sr_floor: Option<f64>,
    /// hvcc mode: each box (the user's box, its class) whose `__delay` had all 8 slots taken on some ordering and
    /// dropped a schedule there, in box order. Empty in the pd modes, which keep every pending message. Only the
    /// `delay-pool-cap` warning reads it (no IR).
    pub(crate) capped: Vec<(usize, String)>,
}

/// A value of the reference trace (`TimedPlan::trace_at`).
#[derive(Clone, Debug, PartialEq)]
pub enum TVal {
    Bang,
    F(f32),
    S(String),
}

/// `(hv_uint32_t)(ms * sr / 1000.0)` summed with u32 wrap (hvcc's `ts + o->delay`).
pub fn ts_eval(t: &[f32], sr: f64) -> u32 {
    t.iter()
        .fold(0u32, |a, ms| a.wrapping_add(term_samples(*ms, sr)))
}

/// `timer`'s value (libs/pd/timer.pd): `(float) now - (float) start` (`[-]`,
/// HvControlBinop.c:27) divided (`[/]`, :29, `k != 0 ? f / k : 0`) by
/// `(float) sr / 1000` (`system samplerate` = `(float) hv_getSampleRate`,
/// HvControlSystem.c:24, then `[/ 1000]`), all f32.
pub fn timer_value(now: u32, start: Option<u32>, sr: f64) -> f32 {
    let d = now as f32 - start.map(|s| s as f32).unwrap_or(0.0);
    let k = (sr as f32) / 1000.0f32;
    if k != 0.0 {
        d / k
    } else {
        0.0
    }
}

impl TimedPlan {
    /// Any print at all (the dac~-less rule, lower).
    pub fn has_print(&self) -> bool {
        self.leaves.iter().any(|l| !l.is_empty())
    }

    /// Template `k`'s action (`Print` on every plan without a signal -> control class).
    pub(crate) fn act(&self, k: usize) -> TAct {
        self.acts.get(k).cloned().unwrap_or(TAct::Print)
    }

    /// The leaf `pdlang_init` selects for `sr` (the IR evaluates the same guards).
    pub(crate) fn leaf_at(&self, sr: f64) -> usize {
        let mut t = &self.tree;
        loop {
            match t {
                TTree::Leaf(i) => return *i,
                TTree::Le { x, y, yes, no } => {
                    t = if ts_eval(x, sr) <= ts_eval(y, sr) {
                        yes
                    } else {
                        no
                    };
                }
            }
        }
    }

    /// Reference trace for `sr` when the host processes `horizon` samples: every
    /// event with `ts < horizon` (pdlang_process delivers `ts <= now` before sample
    /// `now`), in table order. Mirrors the IR.
    pub fn trace_at(&self, sr: f64, horizon: u64) -> Vec<(u32, String, Vec<TVal>)> {
        let mut out = Vec::new();
        for ev in &self.leaves[self.leaf_at(sr)] {
            let ts = ts_eval(&ev.ts, sr);
            if (ts as u64) >= horizon {
                break;
            }
            if self.act(ev.tpl) != TAct::Print {
                continue; // a signal-cell update, not a trace line
            }
            let (label, atoms) = &self.templates[ev.tpl];
            let vals = atoms
                .iter()
                .map(|a| match a {
                    TAtom::C(MAtom::Bang) => TVal::Bang,
                    TAtom::C(MAtom::F(v)) => TVal::F(*v),
                    TAtom::C(MAtom::Stop) => TVal::S("stop".into()),
                    TAtom::C(MAtom::Sym(s)) => TVal::S(s.clone()),
                    TAtom::Timer(k) => {
                        let (n, s) = &ev.timers[*k];
                        TVal::F(timer_value(
                            ts_eval(n, sr),
                            s.as_ref().map(|s| ts_eval(s, sr)),
                            sr,
                        ))
                    }
                    // A run-time signal value: not known to the compile-time reference.
                    TAtom::Snap(_) => TVal::S("<snapshot~>".into()),
                })
                .collect();
            // Delivered at hvcc's `ts`, reported at Pd's logical time in pd mode.
            let rts = ev.pd.map(|s| super::pd_print_ts(s, sr)).unwrap_or(ts);
            out.push((rts, label.clone(), vals));
        }
        out
    }

    /// One `delay-pool-cap` warning per box whose `__delay` drops a schedule on some sample-rate ordering (hvcc
    /// mode), worded as the run-time queue's capped pool (`QueuePlan::capped_warnings`).
    pub fn capped_warnings(&self) -> Vec<super::Warning> {
        self.capped
            .iter()
            .map(|(node, cls)| {
                super::Warning::new(
                    super::warn::DELAY_POOL_CAP,
                    Some(NodeId::from_untyped(*node)),
                    format!(
                        "control: `{}` (node {}): more than {} of its messages can be pending at once (at some \
                         sample rate), so it keeps at most {} as hvcc's `__delay` does (a schedule into a full \
                         pool is dropped silently; hvcc built with asserts aborts there instead)",
                        cls, node, HV_DELAY_SLOTS, HV_DELAY_SLOTS
                    ),
                )
                .about(cls)
            })
            .collect()
    }

    /// The most events of any leaf (the ctx table capacity).
    pub fn capacity(&self) -> usize {
        self.leaves.iter().map(|l| l.len()).max().unwrap_or(0)
    }

    /// The most `timer` floats of any template (ctx floats per event).
    pub fn floats_per_event(&self) -> usize {
        self.templates
            .iter()
            .map(|(_, a)| a.iter().filter(|x| matches!(x, TAtom::Timer(_))).count())
            .max()
            .unwrap_or(0)
    }
}

#[derive(Clone, Debug)]
pub(super) enum RawAtom {
    C(MAtom),
    Timer {
        now: TsExpr,
        start: Option<TsExpr>,
    },
    /// `snapshot~`'s run-time value. Of the k-th `snapshot~` (SigCtl::snaps).
    Snap(usize),
}

#[derive(Clone, Debug)]
pub(super) struct RawEv {
    pub(super) ts: TsExpr,
    /// The Pd time of the message that produced it (Pd time units).
    pub(super) pd: f64,
    pub(super) label: String,
    pub(super) atoms: Vec<RawAtom>,
    /// A print reached through `list store` `send` (delivered at the start of the
    /// next process() call, stamped with the start of the call it was sent in).
    pub(super) deferred: bool,
    /// A signal-cell action instead of a print (`TAct::Print` for a print).
    pub(super) act: TAct,
}

#[derive(Clone, Debug)]
struct TNode {
    ts: TsExpr,
    /// Its Pd time `s` (`pd_time(parent, ms)`, `m_sched.c:113-119`).
    pd: f64,
    /// Insertion order (FIFO on equal timestamps).
    seq: u64,
    /// The `del` / `pipe` node that owns it.
    delay: usize,
    msg: Vec<MAtom>,
    live: bool,
    /// A `snapshot~` queue node instead of a delay's message (`TNodeKind::Msg` else).
    kind: TNodeKind,
}

/// What a timed queue node is.
#[derive(Clone, Copy, Debug, PartialEq)]
enum TNodeKind {
    /// A delay's message.
    Msg,
    /// The end of the signal chunk of sample ts, where `__hv_sample_f` reads `snapshot~`'s input
    /// [O1 N2]: sorts after EVERY message of the same ts (its seq is >= SNAP_SEQ), so it runs once
    /// all of that sample's messages (also ones scheduled later at the same ts) were dispatched.
    SnapRead,
    /// `snapshot~`'s float output at ts = read + 1 sample (a normal message, FIFO by its seq).
    SnapOut,
}

/// The seq base of a `TNodeKind::SnapRead` node (above every message's seq).
const SNAP_SEQ: u64 = 1 << 62;

#[derive(Clone, Debug)]
struct TDelay {
    /// The delay in ms; hvcc stores `ms2samples(ms)` at set time, the same value.
    ms: f32,
    /// The creation time unit ([`super::pd_creation_unit`]; 1.0 = none): a message is delayed `unit * ms`.
    unit: f32,
    /// The pending messages' queue nodes by slot. hvcc mode: hvcc's 8 (`__HV_DELAY_MAX_MESSAGES`); the pd modes
    /// start with 8 and add one whenever all are taken (Pd's `pipe` keeps any number).
    slots: Vec<Option<usize>>,
    /// A pd-mode `pipe`'s stored float (`pipe_new`: 0, `x_time.c:458-463`).
    stored: f32,
}

/// hvcc's queue + every `__delay` / `timer` state, with symbolic timestamps.
#[derive(Clone, Debug, Default)]
pub(super) struct TState {
    pub(super) now: TsExpr,
    /// The Pd time of the node being dispatched (0 at the loadbang instant).
    pub(super) now_pd: f64,
    q: Vec<TNode>,
    seq: u64,
    delays: HashMap<usize, TDelay>,
    /// Per `timer`: the start timestamp (`[-]`'s stored k; absent = 0).
    timers: HashMap<usize, TsExpr>,
    /// Per `timer`, the Pd time of its last left-inlet message (absent = 0, `timer_new`).
    timers_pd: HashMap<usize, f64>,
    pub(super) events: Vec<RawEv>,
    /// Delays whose flush is running (a re-entry is refused).
    flushing: HashSet<usize>,
    dispatches: usize,
    /// Every receiver name a `list store` `send` used (the proof that a receive has an in-patch sender,
    /// docs/DESIGN-control-runtime.md section 20).
    pub(super) ls_sent: std::collections::BTreeSet<String>,
    /// The pending `snapshot~` read node (hvcc's single `o->i`, [N3]). One
    /// per `snapshot~` node (its own sSample slot).
    snap_pending: HashMap<usize, usize>,
    /// hvcc mode: the boxes (user box -> class) whose `__delay` dropped a schedule on this path.
    capped: std::collections::BTreeMap<usize, String>,
}

impl<'a> Sim<'a> {
    pub(super) fn tq(&mut self) -> &mut TState {
        self.tq.as_mut().expect("timed state")
    }

    fn tdelay(&mut self, n: &Node) -> Result<&mut TDelay, Diag> {
        let (ms, unit) = if n.name == "pipe" {
            (pipe_arg_ms(self.patch, n)?, 1.0)
        } else {
            del_args(self.patch, n)?
        };
        Ok(self.tq().delays.entry(n.index.untyped()).or_insert(TDelay {
            ms,
            unit,
            slots: vec![None; HV_DELAY_SLOTS],
            stored: 0.0,
        }))
    }

    /// A message into `snapshot~` under -fcompat=libpd / pdlang. Pd 0.56-5
    /// (`d_ctl.c:454-500`): the perform routine stores the LAST sample of every tick into the value (the snap value
    /// cell, written by the per-sample code at `now & 63 == 63`); a bang outputs it at once, so each receiver's print
    /// is an event at the bang's own time, in outlet order (no read node, no one-sample term). `set` stores its first
    /// atom as a float (none: 0; `TAct::SnapSet`); a float or a list is the main signal inlet's scalar and any other
    /// selector has no method: nothing happens.
    fn pd_snap_msg(&mut self, n: &Node, msg: &[MAtom]) -> Result<bool, Diag> {
        let k = self.snap_k.get(&n.index.untyped()).copied().unwrap_or(0);
        let now = self.tq().now.clone();
        let npd = self.tq().now_pd;
        match msg {
            [] | [MAtom::Bang] => {
                let dsts = self
                    .out
                    .get(&(n.index.untyped(), OutletIdx::new(0)))
                    .cloned()
                    .unwrap_or_default();
                for (d, di) in dsts {
                    let dn = self.node(d)?;
                    if !(dn.kind == NodeKind::Object
                        && dn.name == "print"
                        && di == InletIdx::new(0))
                    {
                        return Err(cerr::<Diag>(n, SIGCTL_SNAP_OUT_REFUSAL)
                            .id("SIGCTL_SNAP_OUT_REFUSAL")
                            .code(Code::RuntimeValue));
                    }
                    let label = print_label(dn)?;
                    self.tq().events.push(RawEv {
                        ts: now.clone(),
                        pd: npd,
                        label,
                        atoms: vec![RawAtom::Snap(k)],
                        deferred: false,
                        act: TAct::Print,
                    });
                }
            }
            [MAtom::Sym(s), rest @ ..] if s == "set" => {
                let v = match rest.first() {
                    Some(MAtom::F(v)) => *v,
                    _ => 0.0,
                };
                self.tq().events.push(RawEv {
                    ts: now,
                    pd: npd,
                    label: String::new(),
                    atoms: Vec::new(),
                    deferred: false,
                    act: TAct::SnapSet { k, v },
                });
            }
            _ => {}
        }
        Ok(true)
    }

    /// A message into `threshold~`'s left inlet under -fcompat=libpd / pdlang. `set` is registered
    /// with four `A_FLOAT`s (`d_ctl.c:861-862`): four leading floats (Pd drops the rest) are a
    /// [`TAct::SchmittSet`] at the message's time, `lo > hi` -> `lo = hi` as `threshold_tilde_set` does;
    /// fewer, or a symbol among the four, is `pd_typedmess`'s `badarg`: Pd posts
    /// [`THR_SET_BADARG`] (a print line at the message's time) and changes nothing. Any other message
    /// does nothing.
    fn pd_thr_set(&mut self, msg: &[MAtom]) {
        let [MAtom::Sym(s), rest @ ..] = msg else {
            return;
        };
        if s != "set" {
            return;
        }
        let v: Vec<f32> = rest
            .iter()
            .take(4)
            .map_while(|a| match a {
                MAtom::F(x) => Some(*x),
                _ => None,
            })
            .collect();
        let now = self.tq().now.clone();
        let npd = self.tq().now_pd;
        let ev = match v[..] {
            [hi, hidead, lo, lodead] => RawEv {
                ts: now,
                pd: npd,
                label: String::new(),
                atoms: Vec::new(),
                deferred: false,
                act: TAct::SchmittSet {
                    hi,
                    hidead,
                    lo: if lo > hi { hi } else { lo },
                    lodead,
                },
            },
            _ => RawEv {
                ts: now,
                pd: npd,
                label: "error".to_string(),
                atoms: THR_SET_BADARG
                    .split(' ')
                    .map(|w| RawAtom::C(MAtom::Sym(w.to_string())))
                    .collect(),
                deferred: false,
                act: TAct::Print,
            },
        };
        self.tq().events.push(ev);
    }

    /// A user `pipe` under `-fcompat=libpd` takes Pd's `pipe_list` (`x_time.c`);
    /// a `pipe` of an expanded abstraction (makenote.pd's) keeps hvcc's `__delay`.
    fn pd_pipe(&self, n: &Node) -> bool {
        self.patch.compat.rules().clock().is_pd()
            && n.kind == NodeKind::Object
            && n.name == "pipe"
            && !self.syn_origin.contains_key(&n.index.untyped())
    }

    /// Does a `flush` into `n` send the newest pending message first? A pd-mode `pipe` ([`Self::pd_pipe`]) and the
    /// `pipe` of a pd-mode `makenote` (`msg::pd_makenote_method`: its `flush` is `makenote_stop`,
    /// `x_midi.c:910-921`, over the same LIFO hang list).
    fn pd_flush_newest_first(&self, n: &Node) -> bool {
        self.pd_pipe(n)
            || (self.patch.compat.rules().clock().is_pd()
                && n.name == "pipe"
                && self
                    .syn_origin
                    .get(&n.index.untyped())
                    .is_some_and(|(_, c)| c == "makenote"))
    }

    /// A message into a pd-mode `pipe` (see qsim.rs `pd_pipe_msg` for the rule and its
    /// Pd source lines): a bang schedules the stored float; a float or an all-float list stores atom 0 (atom 1
    /// first sets the delay) and schedules it; `flush` sends the newest first; inlet 1 takes a float only.
    fn pd_pipe_send(
        &mut self,
        n: &Node,
        inlet: InletIdx,
        msg: &[MAtom],
        depth: usize,
    ) -> Result<(), Diag> {
        match (inlet.index(), msg) {
            (0, [MAtom::Sym(s)]) if s == "flush" => self.tflush(n, depth),
            (0, [MAtom::Sym(s)]) if s == "clear" => self.tclear(n),
            (0, [MAtom::Bang]) => {
                let v = self.tdelay(n)?.stored;
                self.tschedule(n, &[MAtom::F(v)])
            }
            (0, [MAtom::F(a), rest @ ..]) if rest.iter().all(|x| matches!(x, MAtom::F(_))) => {
                if let Some(MAtom::F(ms)) = rest.first() {
                    timed_ms_ok_m(self.patch, n, *ms)?;
                    self.tdelay(n)?.ms = *ms;
                }
                self.tdelay(n)?.stored = *a;
                self.tschedule(n, &[MAtom::F(*a)])
            }
            (0, _) => Err(cerr::<Diag>(n, PD_PIPE_MSG_REFUSAL)
                .id("PD_PIPE_MSG_REFUSAL")
                .code(Code::NoMethod)),
            (1, [MAtom::F(v)]) => {
                timed_ms_ok_m(self.patch, n, *v)?;
                self.tdelay(n)?.ms = *v;
                Ok(())
            }
            (1, _) => Ok(()),
            _ => Err(cerr::<Diag>(n, TIMED_INLET_REFUSAL).id("TIMED_INLET_REFUSAL")),
        }
    }

    /// `cDelay_onMessage` inlet 0 `clear` (HvControlDelay.c:42-50).
    fn tclear(&mut self, n: &Node) -> Result<(), Diag> {
        if self.tq().flushing.contains(&n.index.untyped()) {
            return Err(cerr::<Diag>(n, TIMED_FLUSH_REFUSAL).id("TIMED_FLUSH_REFUSAL"));
        }
        let slots = self.tdelay(n)?.slots.clone();
        for q in slots.iter().flatten() {
            self.tq().q[*q].live = false; // hv_cancelMessage
        }
        self.tdelay(n)?.slots = vec![None; HV_DELAY_SLOTS];
        Ok(())
    }

    /// `cDelay_onMessage` inlet 0, anything else (:51-62): a copy of the message
    /// at `ts + delay` into the first free slot. With all 8 taken, hvcc's `hv_assert` fails; built without asserts
    /// (`-DNDEBUG`, as OwlProgram builds it) the loop finds no slot and nothing is scheduled: hvcc mode drops the
    /// message and records the box for the `delay-pool-cap` warning. The pd modes keep every pending message, as
    /// Pd's `pipe` does (`x_time.c` `pipe_list`): a new slot.
    fn tschedule(&mut self, n: &Node, msg: &[MAtom]) -> Result<(), Diag> {
        if self.tq().flushing.contains(&n.index.untyped()) {
            return Err(cerr::<Diag>(n, TIMED_FLUSH_REFUSAL).id("TIMED_FLUSH_REFUSAL"));
        }
        let (ms, unit) = {
            let d = self.tdelay(n)?;
            (d.ms, d.unit)
        };
        timed_ms_ok_m(self.patch, n, ms)?;
        if ms == f32::INFINITY {
            // libpd / pdlang mode's `del` (the only class `timed_ms_ok_m` passes +inf for): Pd's clock is set to +inf,
            // after every finite clock, and never fires; the caller has already unset the earlier one.
            return Ok(());
        }
        let free = self.tdelay(n)?.slots.iter().position(|s| s.is_none());
        let slot = match free {
            Some(i) => i,
            None if self.patch.compat.rules().clock().is_pd() => {
                let d = self.tdelay(n)?;
                d.slots.push(None);
                d.slots.len() - 1
            }
            None => {
                // The user's box: a makenote's `pipe` is reported as the `makenote`.
                let (org, cls) = self
                    .syn_origin
                    .get(&n.index.untyped())
                    .cloned()
                    .unwrap_or_else(|| (n.index.untyped(), n.name.clone()));
                self.tq().capped.insert(org, cls);
                return Ok(());
            }
        };
        // The symbolic timestamp holds the delay in ms: `unit * ms` (exact in f64, rounded to the f32 it holds).
        let eff = if unit == 1.0 {
            ms
        } else {
            (unit as f64 * ms as f64) as f32
        };
        let ts = ts_push(&self.tq().now, eff);
        if ts_total_ms(&ts) >= TIMED_MAX_TOTAL_MS {
            return Err(ts_refusal(self.patch, n));
        }
        let pd = super::pd_time_u(self.tq().now_pd, ms, unit);
        let st = self.tq();
        st.seq += 1;
        let node = TNode {
            ts,
            pd,
            seq: st.seq,
            delay: n.index.untyped(),
            msg: msg.to_vec(),
            live: true,
            kind: TNodeKind::Msg,
        };
        st.q.push(node);
        let id = st.q.len() - 1;
        self.tdelay(n)?.slots[slot] = Some(id);
        Ok(())
    }

    /// `cDelay_onMessage` inlet 0 `flush` (:27-41): in SLOT order, re-stamp each
    /// pending message to now, send it (its slot cleared first,
    /// `cDelay_clearExecutingMessage`), cancel it; then clear every slot.
    fn tflush(&mut self, n: &Node, depth: usize) -> Result<(), Diag> {
        if self.tq().flushing.contains(&n.index.untyped()) {
            return Err(cerr::<Diag>(n, TIMED_FLUSH_REFUSAL).id("TIMED_FLUSH_REFUSAL"));
        }
        self.tq().flushing.insert(n.index.untyped());
        let mut order: Vec<usize> = (0..self.tdelay(n)?.slots.len()).collect();
        if self.pd_flush_newest_first(n) {
            // Pd's `pipe_flush` (`x_time.c:618-621`) ticks the head of its hang list, the
            // NEWEST pending message first (`pipe_list` pushes at the head, `:610-611`).
            let slots = self.tdelay(n)?.slots.clone();
            let st = self.tq.as_ref().expect("timed state");
            let seqs: Vec<u64> = slots
                .iter()
                .map(|s| s.map(|q| st.q[q].seq).unwrap_or(0))
                .collect();
            order.sort_by_key(|i| std::cmp::Reverse(seqs[*i]));
        }
        for i in order {
            let q = match self.tdelay(n)?.slots[i] {
                Some(q) => q,
                None => continue,
            };
            self.tdelay(n)?.slots[i] = None;
            let msg = self.tq().q[q].msg.clone();
            self.tq().q[q].live = false;
            let mut ops = Vec::new();
            self.emit(
                n.index.untyped(),
                OutletIdx::new(0),
                &msg,
                None,
                &mut ops,
                depth,
            )?;
            if !ops.is_empty() {
                return Err(cerr(
                    n,
                    "a timed dispatch reached a signal object (internal)",
                ));
            }
        }
        self.tq().flushing.remove(&n.index.untyped());
        self.tdelay(n)?.slots = vec![None; HV_DELAY_SLOTS];
        Ok(())
    }

    /// The timed path's objects (`del` / `pipe` / `timer` / `print`). `Ok(false)`:
    /// not one of them (the static code handles the node).
    pub(super) fn timed_send(
        &mut self,
        n: &'a Node,
        inlet: InletIdx,
        msg: &[MAtom],
        depth: usize,
    ) -> Result<bool, Diag> {
        if n.kind != NodeKind::Object {
            return Ok(false);
        }
        match n.name.as_str() {
            "del" | "delay" => {
                // libs/pd/delay.pd: inlet 0 -> `__switchcase stop`: `stop` -> clear;
                // default -> [t b a a]: clear, (a float) set the delay, schedule a
                // bang. Inlet 1 -> `__delay` inlet 1 (a float sets the ms).
                match inlet.index() {
                    0 => {
                        let pd = self.patch.compat.rules().message_rules() == MessageRules::Pd;
                        // The pd modes: a `symbol` message is Pd's post (`delay` has no symbol method).
                        if pd && matches!(msg.first(), Some(MAtom::Sym(s)) if s == "symbol") {
                            self.pd_nomethod_post(n, "delay", "symbol", None, &mut Vec::new())?;
                            return Ok(true);
                        }
                        // hvcc mode: the switchcase skips a leading `symbol` ([W1] [W5]).
                        let stop = del_is_stop(n, msg, pd)?;
                        self.tclear(n)?;
                        if stop {
                            return Ok(true);
                        }
                        if let Some(MAtom::F(v)) = msg.first() {
                            timed_ms_ok_m(self.patch, n, *v)?;
                            self.tdelay(n)?.ms = *v;
                        }
                        self.tschedule(n, &[MAtom::Bang])?;
                    }
                    1 => {
                        if let Some(MAtom::F(v)) = msg.first() {
                            timed_ms_ok_m(self.patch, n, *v)?;
                            self.tdelay(n)?.ms = *v;
                        }
                    }
                    _ => return Err(cerr::<Diag>(n, TIMED_INLET_REFUSAL).id("TIMED_INLET_REFUSAL")),
                }
                Ok(true)
            }
            "pipe" if self.pd_pipe(n) => {
                self.pd_pipe_send(n, inlet, msg, depth)?;
                Ok(true)
            }
            "pipe" => {
                // libs/pd/pipe.pd: inlet 0 -> `__delay` inlet 0 (flush / clear /
                // schedule a copy of the WHOLE message), inlet 1 -> `__delay` inlet 1.
                match (inlet.index(), msg.first()) {
                    (0, Some(MAtom::Sym(s))) if s == "flush" => self.tflush(n, depth)?,
                    (0, Some(MAtom::Sym(s))) if s == "clear" => self.tclear(n)?,
                    (0, _) => self.tschedule(n, msg)?,
                    (1, Some(MAtom::F(v))) => {
                        timed_ms_ok_m(self.patch, n, *v)?;
                        self.tdelay(n)?.ms = *v;
                    }
                    (1, _) => {}
                    _ => return Err(cerr::<Diag>(n, TIMED_INLET_REFUSAL).id("TIMED_INLET_REFUSAL")),
                }
                Ok(true)
            }
            "timer" => {
                // libs/pd/timer.pd: inlet 0 (any message) -> `currentTime` -> the
                // `[-]`'s cold inlet: start = (float) ts. Inlet 1 (any) -> [t a a]:
                // `samplerate` -> `[/ 1000]` -> `[/]` k, then `currentTime` -> `[-]`
                // hot -> `[/]` hot -> outlet: ((float) now - start) / (sr / 1000).
                // Under -fcompat=libpd / pdlang, Pd's `timer` (`x_time.c:362-372`):
                // the start is the logical time of the message (`now_pd`, 0 at creation) and the value is
                // `pd_timer_value`, known at compile time (Pd times do not depend on sr).
                let pdm = self.patch.compat.rules().clock().is_pd();
                match inlet.index() {
                    0 => {
                        let now = self.tq().now.clone();
                        let npd = self.tq().now_pd;
                        self.tq().timers.insert(n.index.untyped(), now);
                        self.tq().timers_pd.insert(n.index.untyped(), npd);
                    }
                    1 => {
                        let now = self.tq().now.clone();
                        let start = self.tq().timers.get(&n.index.untyped()).cloned();
                        let npd0 = self.tq().now_pd;
                        let spd = self
                            .tq()
                            .timers_pd
                            .get(&n.index.untyped())
                            .copied()
                            .unwrap_or(0.0);
                        let atom = if pdm {
                            let unit = super::pd_clock_creation_unit(n, 0);
                            RawAtom::C(MAtom::F(super::pd_timer_value_u(npd0, spd, unit)))
                        } else {
                            RawAtom::Timer {
                                now: now.clone(),
                                start: start.clone(),
                            }
                        };
                        let dsts = self
                            .out
                            .get(&(n.index.untyped(), OutletIdx::new(0)))
                            .cloned()
                            .unwrap_or_default();
                        for (d, di) in dsts {
                            let dn = self.node(d)?;
                            if !(dn.kind == NodeKind::Object
                                && dn.name == "print"
                                && di == InletIdx::new(0))
                            {
                                return Err(cerr::<Diag>(n, TIMED_TIMER_OUT)
                                    .id("TIMED_TIMER_OUT")
                                    .code(Code::RuntimeValue));
                            }
                            let label = print_label(dn)?;
                            let npd = self.tq().now_pd;
                            self.tq().events.push(RawEv {
                                ts: now.clone(),
                                pd: npd,
                                label,
                                atoms: vec![atom.clone()],
                                deferred: false,
                                act: TAct::Print,
                            });
                        }
                    }
                    _ => return Err(cerr::<Diag>(n, TIMED_INLET_REFUSAL).id("TIMED_INLET_REFUSAL")),
                }
                Ok(true)
            }
            // The messages into the signal -> control objects and `sig~`.
            "snapshot~" if self.sigctl => {
                // libs/pd/snapshot~.pd: the one mixed inlet's messages go to __sample~f inlet 1
                // [N1]; sSample_onMessage stores the message's timestamp in its ONE slot whatever
                // the message is [N2 N3]. The read happens at the end of this sample's chunk: a
                // SnapRead node after every message of this ts [O1]. A second message before it
                // stores the same timestamp again: one read.
                if inlet != InletIdx::new(0) {
                    return Err(cerr::<Diag>(n, TIMED_INLET_REFUSAL).id("TIMED_INLET_REFUSAL"));
                }
                if self.patch.compat.rules().clock().is_pd() {
                    return self.pd_snap_msg(n, msg);
                }
                if !self.tq().snap_pending.contains_key(&n.index.untyped()) {
                    // Several `snapshot~`s read at the end of the SAME chunk run in
                    // hvcc's signal-function order (their `__hv_sample_f` calls, [N4]); each
                    // schedules its float in that order. The read node's seq is SNAP_SEQ plus
                    // that position, so equal-ts reads pop in signal order, after every message.
                    let k = self.snap_k.get(&n.index.untyped()).copied().unwrap_or(0) as u64;
                    let now = self.tq().now.clone();
                    let st = self.tq();
                    st.seq += 1; // unchanged numbering of every later message
                    let seq = SNAP_SEQ + k;
                    let pd = st.now_pd;
                    st.q.push(TNode {
                        ts: now,
                        pd,
                        seq,
                        delay: n.index.untyped(),
                        msg: Vec::new(),
                        live: true,
                        kind: TNodeKind::SnapRead,
                    });
                    st.snap_pending.insert(n.index.untyped(), st.q.len() - 1);
                }
                Ok(true)
            }
            "threshold~" if self.sigctl => {
                match inlet.index() {
                    // libpd / pdlang mode: `set` is `threshold_tilde_set` ([`Self::pd_thr_set`]); any
                    // other message into the signal inlet does nothing.
                    0 if self.patch.compat.rules().signal_inlet_rule() == SignalInletRule::Pd => {
                        self.pd_thr_set(msg)
                    }
                    // hvcc mode: inlet 0 -> `__switchcase set` -> `slice 1 1` -> sSchmitt inlet 1: at
                    // most ONE element reaches it and it needs >= 4 [T1 T2 T3]: every message is a no-op.
                    0 => {}
                    // inlet 1 -> sSchmitt inlet 2: a float sets the state and clears the counter.
                    1 => {
                        if let Some(MAtom::F(v)) = msg.first() {
                            let now = self.tq().now.clone();
                            let npd = self.tq().now_pd;
                            self.tq().events.push(RawEv {
                                ts: now,
                                pd: npd,
                                label: String::new(),
                                atoms: Vec::new(),
                                deferred: false,
                                act: TAct::SchmittState { v: *v },
                            });
                        }
                    }
                    _ => return Err(cerr::<Diag>(n, TIMED_INLET_REFUSAL).id("TIMED_INLET_REFUSAL")),
                }
                Ok(true)
            }
            "sig~" if self.sigctl => {
                // sVarf_onMessage [O2]: only a float element 0 sets v.
                if inlet != InletIdx::new(0) {
                    return Err(cerr::<Diag>(n, TIMED_INLET_REFUSAL).id("TIMED_INLET_REFUSAL"));
                }
                if let Some(MAtom::F(v)) = msg.first() {
                    let now = self.tq().now.clone();
                    let npd = self.tq().now_pd;
                    self.tq().events.push(RawEv {
                        ts: now,
                        pd: npd,
                        label: String::new(),
                        atoms: Vec::new(),
                        deferred: false,
                        act: TAct::Sig {
                            node: n.index.untyped(),
                            v: *v,
                        },
                    });
                }
                Ok(true)
            }
            "print" => {
                if inlet != InletIdx::new(0) {
                    return Err(cerr::<Diag>(n, &format!("print has no inlet {}", inlet))
                        .code(Code::HvccPort));
                }
                let label = print_label(n)?;
                // The pd modes: Pd's `print_list` writes a `list` message without its selector
                // (`pd_print_msg`), each atom after the first with `atom_string` (a symbol's `;` `,` `\`, space and
                // `$` before a digit quoted); hvcc's print writes the message as it is.
                let msg = if self.patch.compat.rules().host_rules() == HostRules::Pd {
                    let mut m = super::sim::pd_print_msg(msg.to_vec());
                    for a in m.iter_mut().skip(1) {
                        if super::hash_atom(a).is_none() {
                            if let MAtom::Sym(s) = a {
                                *s = super::print_sym_text(s);
                            }
                        }
                    }
                    m
                } else {
                    msg.to_vec()
                };
                let now = self.tq().now.clone();
                let npd = self.tq().now_pd;
                self.tq().events.push(RawEv {
                    ts: now,
                    pd: npd,
                    label,
                    atoms: msg.into_iter().map(RawAtom::C).collect(),
                    deferred: false,
                    act: TAct::Print,
                });
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    /// Pop + dispatch one queue node (Heavy_NAME.cpp process: `sendMessage` of the
    /// node's object; `__delay`'s first clears its executing slot).
    fn tdispatch(&mut self, qi: usize) -> Result<(), Diag> {
        let node = self.tq().q[qi].clone();
        let dn = self.node(node.delay)?;
        let st = self.tq();
        st.q[qi].live = false;
        st.now = node.ts.clone();
        st.now_pd = node.pd;
        st.dispatches += 1;
        if st.dispatches > MAX_TIMED_DISPATCHES {
            return Err(cerr::<Diag>(dn, TIMED_BOUND_REFUSAL).id("TIMED_BOUND_REFUSAL"));
        }
        if let Some(d) = st.delays.get_mut(&node.delay) {
            for s in d.slots.iter_mut() {
                if *s == Some(qi) {
                    *s = None;
                }
            }
        }
        match node.kind {
            TNodeKind::Msg => {}
            // The end of chunk `ts`: __hv_sample_f reads this sample and schedules its
            // float at ts + 1 sample, after every message already queued for that ts [N2 O1].
            TNodeKind::SnapRead => {
                let k = self.snap_k.get(&node.delay).copied().unwrap_or(0);
                let st = self.tq();
                st.snap_pending.remove(&node.delay);
                st.events.push(RawEv {
                    ts: node.ts.clone(),
                    pd: node.pd,
                    label: String::new(),
                    atoms: Vec::new(),
                    deferred: false,
                    act: TAct::SnapArm(k),
                });
                let ts = ts_push_sample(&node.ts);
                if ts_total_ms(&ts) >= TIMED_MAX_TOTAL_MS {
                    return Err(ts_refusal(self.patch, dn));
                }
                st.seq += 1;
                let seq = st.seq;
                st.q.push(TNode {
                    ts,
                    // Pd's snapshot~ answers its bang at once (`d_ctl.c:480-483`): the bang's own Pd time.
                    pd: node.pd,
                    seq,
                    delay: node.delay,
                    msg: Vec::new(),
                    live: true,
                    kind: TNodeKind::SnapOut,
                });
                return Ok(());
            }
            // The float out of `snapshot~` (sSample_sendMessage): each receiver must be a
            // `print` inlet (its value is a run-time sample, like `timer`'s).
            TNodeKind::SnapOut => {
                let k = self.snap_k.get(&node.delay).copied().unwrap_or(0);
                let dsts = self
                    .out
                    .get(&(node.delay, OutletIdx::new(0)))
                    .cloned()
                    .unwrap_or_default();
                for (d, di) in dsts {
                    let dn2 = self.node(d)?;
                    if !(dn2.kind == NodeKind::Object
                        && dn2.name == "print"
                        && di == InletIdx::new(0))
                    {
                        return Err(cerr::<Diag>(dn, SIGCTL_SNAP_OUT_REFUSAL)
                            .id("SIGCTL_SNAP_OUT_REFUSAL")
                            .code(Code::RuntimeValue));
                    }
                    let label = print_label(dn2)?;
                    self.tq().events.push(RawEv {
                        ts: node.ts.clone(),
                        pd: node.pd,
                        label,
                        atoms: vec![RawAtom::Snap(k)],
                        deferred: false,
                        act: TAct::Print,
                    });
                }
                return Ok(());
            }
        }
        let mut ops = Vec::new();
        self.emit(node.delay, OutletIdx::new(0), &node.msg, None, &mut ops, 0)?;
        if !ops.is_empty() {
            return Err(cerr(
                dn,
                "a timed dispatch reached a signal object (internal)",
            ));
        }
        Ok(())
    }
}

/// `sum(x) <= sum(y)` for every sample rate? Common terms cancel; `Some(true)` if
/// x is dominated term by term (ms2samples is non-decreasing in ms, extra terms
/// are >= 0); else the path's assumptions (and the linear bounds they imply) may
/// decide it; `None` = fork.
pub(super) fn decide_le(
    x: &[f32],
    y: &[f32],
    asm: &[(TsExpr, TsExpr, bool)],
) -> (TsExpr, TsExpr, Option<bool>) {
    let (xc, yc) = cancel_common(x, y);
    if xc.is_empty() {
        return (xc, yc, Some(true));
    }
    // Only one-sample terms left on both sides: a comparison of two constants.
    if xc.iter().chain(yc.iter()).all(|v| is_one_sample(*v)) {
        return (xc.clone(), yc.clone(), Some(xc.len() <= yc.len()));
    }
    if dominated(&xc, &yc) {
        return (xc, yc, Some(true));
    }
    if let Some((_, _, v)) = asm.iter().find(|(a, b, _)| *a == xc && *b == yc) {
        return (xc, yc, Some(*v));
    }
    let (lo, hi) = r_interval(asm);
    let t = feasible(lo, hi, &le_constraint(&xc, &yc, true));
    let f = feasible(lo, hi, &le_constraint(&xc, &yc, false));
    let v = match (t, f) {
        (true, false) => Some(true),
        (false, true) => Some(false),
        _ => None,
    };
    (xc, yc, v)
}

fn cancel_common(x: &[f32], y: &[f32]) -> (TsExpr, TsExpr) {
    let mut ys: Vec<f32> = y.to_vec();
    let mut xs = Vec::new();
    for v in x {
        if let Some(i) = ys.iter().position(|w| w.to_bits() == v.to_bits()) {
            ys.remove(i);
        } else {
            xs.push(*v);
        }
    }
    (xs, ys)
}

pub(super) fn dominated(x: &[f32], y: &[f32]) -> bool {
    if x.len() > y.len() {
        return false;
    }
    // A one-sample term in x (after cancelling) is not <= any one ms term at every sr.
    // In y it is a term >= 0 (1 sample), which the pairing below never needs.
    if x.iter().any(|v| is_one_sample(*v)) {
        return false;
    }
    let mut a = x.to_vec();
    let mut b = y.to_vec();
    a.sort_by(|p, q| q.total_cmp(p));
    b.sort_by(|p, q| q.total_cmp(p));
    a.iter().zip(&b).all(|(p, q)| p <= q)
}

/// The NECESSARY condition on r = sr / 1000 > 0 that one guard outcome implies,
/// as `(a, b, less)`: `a * r < b` (less) or `a * r > b`. With `v = ms * r (1 +- e)`
/// (two double roundings) and `s = floor(v)` in `(v - 1, v]`:
/// `sum x <= sum y` needs `Mx r (1-e) - kx < My r (1+e)`; `sum x >= sum y + 1`
/// needs `Mx r (1+e) > My r (1-e) - ky + 1`. Sound (never excludes a real r).
/// A one-sample term (`TS_ONE_SAMPLE`) is an exact constant 1: with `cx` / `cy` of them,
/// `sum x <= sum y` needs `Mx r (1-e) - kx + cx < My r (1+e) + cy` and `sum x >= sum y + 1` needs
/// `Mx r (1+e) + cx > My r (1-e) - ky + cy + 1` (`kx` / `ky` count only the real terms).
pub(super) fn le_constraint(x: &[f32], y: &[f32], le: bool) -> (f64, f64, bool) {
    const E: f64 = 1e-9;
    let real = |e: &[f32]| -> (f64, f64, f64) {
        let ms: f64 = e
            .iter()
            .filter(|v| !is_one_sample(**v))
            .map(|v| *v as f64)
            .sum();
        let c = e.iter().filter(|v| is_one_sample(**v)).count() as f64;
        (ms, e.len() as f64 - c, c)
    };
    let (mx, kx, cx) = real(x);
    let (my, ky, cy) = real(y);
    if le {
        (mx * (1.0 - E) - my * (1.0 + E), kx + cy - cx, true)
    } else {
        (mx * (1.0 + E) - my * (1.0 - E), 1.0 - ky + cy - cx, false)
    }
}

fn apply_constraint(lo: f64, hi: f64, c: &(f64, f64, bool)) -> Option<(f64, f64)> {
    let (a, b, less) = *c;
    let (mut lo, mut hi) = (lo, hi);
    if a.abs() < 1e-300 {
        let ok = if less { 0.0 < b } else { 0.0 > b };
        return if ok { Some((lo, hi)) } else { None };
    }
    let q = b / a;
    // a r < b: a > 0 -> r < q; a < 0 -> r > q.  a r > b: the reverse.
    if (a > 0.0) == less {
        hi = hi.min(q);
    } else {
        lo = lo.max(q);
    }
    Some((lo, hi))
}

fn r_interval(asm: &[(TsExpr, TsExpr, bool)]) -> (f64, f64) {
    let (mut lo, mut hi) = (R_FLOOR.with(|f| f.get()), f64::INFINITY);
    for (x, y, v) in asm {
        if let Some((l, h)) = apply_constraint(lo, hi, &le_constraint(x, y, *v)) {
            lo = l;
            hi = h;
        }
    }
    (lo, hi)
}

/// Is some r in (lo, hi) (after the constraint) possible? Conservative: only a
/// clearly empty interval counts as infeasible.
fn feasible(lo: f64, hi: f64, c: &(f64, f64, bool)) -> bool {
    match apply_constraint(lo, hi, c) {
        None => false,
        Some((l, h)) => l < h * (1.0 + 1e-6) + 1e-12,
    }
}

struct TAcc {
    leaves: Vec<Vec<RawEv>>,
    forks: usize,
    /// The union over every leaf of the names `list store` `send` used.
    ls_sent: std::collections::BTreeSet<String>,
    /// The union over every leaf of the boxes whose `__delay` dropped a schedule (hvcc mode).
    capped: std::collections::BTreeMap<usize, String>,
}

fn explore(mut sim: Sim, asm: Vec<(TsExpr, TsExpr, bool)>, acc: &mut TAcc) -> Result<TTree, Diag> {
    loop {
        let live: Vec<usize> = {
            let st = sim.tq();
            (0..st.q.len()).filter(|i| st.q[*i].live).collect()
        };
        if live.is_empty() {
            let ev = std::mem::take(&mut sim.tq().events);
            acc.ls_sent.extend(sim.tq().ls_sent.iter().cloned());
            acc.capped.append(&mut sim.tq().capped);
            if ev.len() > MAX_TIMED_EVENTS {
                return Err(diag!("control: {}", TIMED_BOUND_REFUSAL).id("TIMED_BOUND_REFUSAL"));
            }
            acc.leaves.push(ev);
            return Ok(TTree::Leaf(acc.leaves.len() - 1));
        }
        let mut best = live[0];
        let mut fork: Option<(TsExpr, TsExpr)> = None;
        for &c in &live[1..] {
            let st = sim.tq();
            let (a, b) = (&st.q[c], &st.q[best]);
            // `c` pops before `best` iff (ts_c, seq_c) < (ts_b, seq_b).
            let (x, y, want) = if a.seq < b.seq {
                (a.ts.clone(), b.ts.clone(), true) // ts_c <= ts_b
            } else {
                (b.ts.clone(), a.ts.clone(), false) // !(ts_b <= ts_c)
            };
            let (xc, yc, v) = decide_le(&x, &y, &asm);
            match v {
                Some(v) => {
                    if v == want {
                        best = c;
                    }
                }
                None => {
                    fork = Some((xc, yc));
                    break;
                }
            }
        }
        if let Some((x, y)) = fork {
            acc.forks += 1;
            if acc.forks >= MAX_TIMED_LEAVES {
                return Err(diag!("control: {}", TIMED_BOUND_REFUSAL).id("TIMED_BOUND_REFUSAL"));
            }
            let mut a1 = asm.clone();
            a1.push((x.clone(), y.clone(), true));
            let yes = explore(sim.clone(), a1, acc)?;
            let mut a2 = asm;
            a2.push((x.clone(), y.clone(), false));
            let no = explore(sim, a2, acc)?;
            return Ok(TTree::Le {
                x,
                y,
                yes: Box::new(yes),
                no: Box::new(no),
            });
        }
        sim.tdispatch(best)?;
    }
}

/// The sample-rate floor of a timed tree that the unrestricted exploration could
/// not tabulate. Every ordering of two timestamps that can only tie (or invert by the one-sample
/// `snapshot~` term) below this rate is decided as at every rate >= it; the tree's guards still
/// compare the run-time sums. docs/STATE-ABI.md "Timed plans below the sample-rate floor".
pub(crate) const TIMED_SR_FLOOR_HZ: f64 = 8000.0;

thread_local! {
    /// The lower bound on r = sr / 1000 that [`r_interval`] starts from (0 = every sr > 0).
    pub(super) static R_FLOOR: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) };
}

/// Run hvcc's queue from the loadbang instant (already propagated into `sim`)
/// to exhaustion on every sample-rate-dependent ordering; collect the templates.
/// A tree too large to tabulate for every sr > 0 is explored again under the
/// sample-rate floor [`TIMED_SR_FLOOR_HZ`]; every tree the unrestricted exploration tabulates is
/// kept exactly (no plan that lowered before changes).
pub(super) fn explore_timed(
    sim: Sim,
) -> Result<(TimedPlan, std::collections::BTreeSet<String>), Diag> {
    match explore_timed_at(sim.clone()) {
        Err(e) if e.is("TIMED_BOUND_REFUSAL") => {
            R_FLOOR.with(|f| f.set(TIMED_SR_FLOOR_HZ / 1000.0));
            let r = explore_timed_at(sim);
            R_FLOOR.with(|f| f.set(0.0));
            r.map(|(mut p, s)| {
                p.sr_floor = Some(TIMED_SR_FLOOR_HZ);
                (p, s)
            })
        }
        r => r,
    }
}

fn explore_timed_at(sim: Sim) -> Result<(TimedPlan, std::collections::BTreeSet<String>), Diag> {
    // The Pd times are kept only under -fcompat=libpd (hvcc mode: the same plan as before).
    let pdm = sim.patch.compat.rules().clock().is_pd();
    let mut acc = TAcc {
        leaves: Vec::new(),
        forks: 0,
        ls_sent: Default::default(),
        capped: Default::default(),
    };
    let tree = explore(sim, Vec::new(), &mut acc)?;
    let mut templates: Vec<(String, Vec<TAtom>)> = Vec::new();
    let mut acts: Vec<TAct> = Vec::new();
    let mut leaves = Vec::new();
    let mut deferred = Vec::new();
    for raw in acc.leaves {
        let mut evs = Vec::new();
        let mut devs = Vec::new();
        for r in raw {
            let mut timers = Vec::new();
            let atoms: Vec<TAtom> = r
                .atoms
                .iter()
                .map(|a| match a {
                    RawAtom::C(m) => TAtom::C(m.clone()),
                    RawAtom::Timer { now, start } => {
                        timers.push((now.clone(), start.clone()));
                        TAtom::Timer(timers.len() - 1)
                    }
                    RawAtom::Snap(k) => TAtom::Snap(*k),
                })
                .collect();
            let key = (r.label.clone(), atoms);
            // A template is (label, atoms, action).
            let tpl =
                match (0..templates.len()).position(|i| templates[i] == key && acts[i] == r.act) {
                    Some(i) => i,
                    None => {
                        templates.push(key);
                        acts.push(r.act.clone());
                        templates.len() - 1
                    }
                };
            let ev = TEvent {
                ts: r.ts,
                pd: pdm.then_some(r.pd),
                tpl,
                timers,
            };
            if r.deferred {
                devs.push(ev);
            } else {
                evs.push(ev);
            }
        }
        leaves.push(evs);
        deferred.push(devs);
    }
    // A plan with no `list store` `send` keeps an EMPTY `deferred` (no new cells, same IR).
    if deferred.iter().all(|d| d.is_empty()) {
        deferred.clear();
    }
    // A plan without a signal -> control action keeps an EMPTY `acts` (same plan, same IR).
    if acts.iter().all(|a| *a == TAct::Print) {
        acts.clear();
    }
    Ok((
        TimedPlan {
            templates,
            leaves,
            deferred,
            tree,
            acts,
            sr_floor: None,
            capped: acc.capped.into_iter().collect(),
        },
        acc.ls_sent,
    ))
}
