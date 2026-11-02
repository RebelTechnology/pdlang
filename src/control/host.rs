//! Run-time queue diagnostics, host events and the MIDI input / output objects.

use super::*;

// ---- the queue path: diagnostics ---------------------------------------------

/// Cycle 46: a class the run-time queue path does not lower.
pub const QUEUE_OBJ_REFUSAL: &str = "is not lowered by the run-time control queue (cycle 46)";
/// Cycle 46: a binop the run-time dispatch does not evaluate on a run-time value.
pub const QUEUE_BINOP_REFUSAL: &str = "a control binop on a run-time value that the run-time \
     control queue does not evaluate (only + - * / max min and the comparisons)";
/// Cycle 46: a unop on a run-time value.
pub const QUEUE_UNOP_REFUSAL: &str =
    "a control unop on a run-time value is not lowered by the run-time control queue";
/// Cycle 46: `;` remote sends from a dispatch (B39).
pub const QUEUE_REMOTE_REFUSAL: &str =
    "a `;` remote send on the run-time control queue path is not lowered (B39)";
/// Cycle 46: more than 8 pending messages cannot be excluded.
pub const QUEUE_SLOTS_REFUSAL: &str = "the run-time control queue cannot prove at most 8 \
     pending messages on this delay (hvcc's `__delay` has 8 slots; a 9th trips hv_assert, \
     HvControlDelay.c:61)";
/// Cycle 46: a flushed message that schedules on (or flushes) its own delay.
pub const QUEUE_FLUSH_REFUSAL: &str = "a message flushed out of this delay can reach the same \
     delay during the flush (hvcc's closing memclear orphans what it scheduled, \
     HvControlDelay.c:37-41)";
/// Cycle 46: a delay in samples that is not a `hv_uint32_t` (`metro` period).
pub const QUEUE_PERIOD_REFUSAL: &str = "a delay period whose sample count is not representable \
     as hvcc's hv_uint32_t for some sample rate <= 192 kHz (C UB in the cast)";
/// Cycle 46: host-fed receivers.
pub const QUEUE_HOST_REFUSAL: &str =
    "host / runtime input is outside the run-time control queue (cycle 46)";
/// Cycle 46: the generated dispatch program is too large / a synchronous loop.
pub const QUEUE_SIZE_REFUSAL: &str =
    "the run-time control queue dispatch program is too large (or a synchronous message loop)";
/// Cycle 46: a symbol into `__var` / an abstraction arg pdlang does not verify.
pub const QUEUE_VALUE_REFUSAL: &str =
    "a symbol stored by a value object (hvcc stores its hash) is not lowered by the run-time queue";
// Cycle 83 (B91): cycle 82's QUEUE_LOP_LIST_REFUSAL / QUEUE_VCF_LIST_REFUSAL are gone: a list into lop~'s cutoff /
// vcf~'s q is lowered (hz2rad's stored cBinop k; moses' per-message threshold, quotes83 L04 L05 L12-L20 L28).
pub const QUEUE_ARGS_REFUSAL: &str =
    "creation args of a libs/pd abstraction that pdlang does not verify on the run-time queue path";

/// Cycle 54: one step of a host event list: `Ok((hash, delay_ms, floats))` = a
/// `pdlang_send_message` call between blocks, `Err(n)` = a `pdlang_process` of n samples.
pub type HostEvent = Result<(u32, f64, Vec<f32>), u32>;

/// Cycle 54 (B60 step 1): hvcc's MIDI input objects (libs/pd/<x>in.pd, quotes [L1]-[L8]).
pub const MIDI_IN_CLASSES: [&str; 8] = [
    "notein",
    "ctlin",
    "bendin",
    "pgmin",
    "touchin",
    "polytouchin",
    "midiin",
    "midirealtimein",
];
/// Cycle 54: the receivers they listen on = hvcc's `count_midi_objects` list (quotes [C1]); in a
/// patch with a MIDI input object every receive of one of these names is a HOST receiver.
pub const MIDI_IN_RECEIVERS: [&str; 8] = [
    "__hv_bendin",
    "__hv_ctlin",
    "__hv_midiin",
    "__hv_midirealtimein",
    "__hv_notein",
    "__hv_pgmin",
    "__hv_polytouchin",
    "__hv_touchin",
];
/// Cycle 54: host messages of 1..=HOST_MAX_FLOATS floats are delivered (one compiled dispatch
/// target per receiver and float count); any other count is refused by `pdlang_send_message`.
pub const HOST_MAX_FLOATS: u32 = 4;
/// Cycle 54: queue nodes for pending host messages (hvcc: an 11 KB input ring buffer, test_midi.cpp's
/// `hv_heavy_new_with_options(48000.0, 10, 11, 0)`); a send beyond them returns 0 (hvcc: false).
pub const HOST_NODES: u32 = 256;
/// Cycle 54: a MIDI input object whose patch couples control and signal objects.
/// Cycle 88 (B99 (b)): such a patch is lowered when every coupling is one the host-parameter path lowers
/// (`control::plan::midi_signal_plan`); the text names the rest, and the failing coupling is appended.
pub const MIDI_SIGNAL_REFUSAL: &str = "a MIDI input object in a patch whose control part meets the signal \
     graph through a coupling the run-time control queue does not lower (B99 (b): host MIDI input drives the signal \
     graph only through the couplings a host parameter does; hvcc accepts it)";
/// Cycle 55: the same for a patch whose only MIDI objects are output objects (cycle 88: the same rule).
pub const MIDI_OUT_SIGNAL_REFUSAL: &str = "a MIDI output object in a patch whose control part meets the signal \
     graph through a coupling the run-time control queue does not lower (B99 (b): a patch with host MIDI output \
     drives the signal graph only through the couplings a host parameter does; hvcc accepts it)";

/// Cycle 87 (B98): the same for a patch whose MIDI input is a user receive of one of the 8 receiver names and that
/// has NO MIDI input object (the object's text above would be false for it). Cycle 88: the same rule.
pub const MIDI_RECV_SIGNAL_REFUSAL: &str = "a receive of a MIDI input receiver name (`r __hv_<x>in`, a host \
     receiver) in a patch whose control part meets the signal graph through a coupling the run-time control queue \
     does not lower (B99 (b): host MIDI input drives the signal graph only through the couplings a host parameter \
     does; hvcc accepts it)";

/// Cycle 54: is `n` one of hvcc's MIDI input objects?
pub fn is_midi_in_obj(n: &Node) -> bool {
    n.kind == NodeKind::Object && MIDI_IN_CLASSES.contains(&n.name.as_str())
}

/// Cycle 87 (B98): is `n` a receive (`r` / `receive`) of one of hvcc's 8 MIDI input receiver names? hvcc's receiver
/// set is every `__receive` grouped by NAME (quotes midirecv-cycle87 RV01 RV02), its MIDI inputs are the receivers of
/// these names (RV03), and a host message reaches the receiver of its hash whatever objects the patch has (RV04 RV05):
/// such a receive is a HOST receiver with or without a MIDI input object.
pub fn is_midi_in_recv(n: &Node) -> bool {
    is_recv_obj(n) && matches!(qbus_name(n), Ok(nm) if MIDI_IN_RECEIVERS.contains(&nm.as_str()))
}

/// Cycle 55 (B60 step 2): hvcc's MIDI output objects pdlang lowers (libs/pd/<x>out.pd, quotes
/// [L1]-[L6] of harness/evidence/midiout-cycle55/hvcc_quotes.txt). `midiout` is not one of them
/// (MIDIOUT_REFUSAL).
pub const MIDI_OUT_CLASSES: [&str; 6] = [
    "noteout",
    "ctlout",
    "bendout",
    "pgmout",
    "touchout",
    "polytouchout",
];
/// Cycle 55: the extern sends they end in (`s <name> @hv_param`, quotes [P1] [G1]) and the float
/// count their `pack` always sends = the floats hvcc's test_midi_out.cpp send hook reads ([D4]).
/// A send to one of these names is a HOST OUTPUT call (`QStmt::HostSend`, `pdlang_host_send`).
pub const MIDI_OUT_SENDS: [(&str, u32); 6] = [
    ("__hv_noteout", 3),
    ("__hv_ctlout", 3),
    ("__hv_polytouchout", 3),
    ("__hv_pgmout", 2),
    ("__hv_touchout", 2),
    ("__hv_bendout", 2),
];
/// Cycle 55: `midiout` (libs/pd/midiout.pd, quotes [L7]) stays refused.
pub const MIDIOUT_REFUSAL: &str = "`midiout` is not lowered (B60 step 2 lowers noteout / ctlout / bendout / \
     pgmout / touchout / polytouchout only: midiout sends ANY message unconverted to `__hv_midiout` and a \
     loadbang-time port number to `__hv_midioutport`, and hvcc's own test_midiout vector is @SkipTest with no \
     golden, so no oracle checks it); hvcc accepts it";
/// Cycle 55: a message into a host-output send that is not exactly the floats hvcc's send hook reads.
pub const HOST_SEND_SHAPE_REFUSAL: &str = "a message into an extern MIDI output send (`s __hv_<x>out \
     @hv_param`) that is not exactly the float count its libs/pd abstraction sends (hvcc's send hook reads \
     fixed float indices of it, test_midi_out.cpp:66-117) is not lowered";
/// Cycle 55: the reference trace's label for a host-output call (`QMachine` / `QueuePlan::run_host`):
/// this prefix + the send hash as 8 hex digits; never a `print` label (those are plain symbols).
pub const HOST_SEND_LABEL: &str = "\u{1}pdlang_host_send:";

/// Cycle 55: is `n` one of the MIDI output objects pdlang lowers?
pub fn is_midi_out_obj(n: &Node) -> bool {
    n.kind == NodeKind::Object && MIDI_OUT_CLASSES.contains(&n.name.as_str())
}

/// Cycle 55: a MIDI input or output object (a patch with one goes to the run-time queue path).
pub fn is_midi_obj(n: &Node) -> bool {
    is_midi_in_obj(n) || is_midi_out_obj(n)
}

/// Cycle 55: `s <name> @hv_param` with `<name>` one of MIDI_OUT_SENDS: (hvcc hash, float count).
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
