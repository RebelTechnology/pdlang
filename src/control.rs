//! pdlang's static loadbang event schedule (cycle 35, task 35.1, R26).
//!
//! Spec: `docs/DESIGN-control.md` (hvcc file:line refs) and its executable model
//! `harness/control_model.py`. For the control subset {`loadbang`, `msg`,
//! `t`/`trigger`, `del`/`delay`, an input-less `bng`} driving `line~` and the
//! `phasor~` frequency / phase inlets, NO control object reads a signal and
//! nothing enters at runtime, so the whole control layer is a pure function of
//! (patch, sample rate). This module runs it at COMPILE time, symbolically, and
//! produces a [`ControlPlan`]:
//!
//! * the **root dispatch** (the loadbang bang at timestamp 0, delivered before
//!   sample 0) and every **`del` dispatch** (a scheduled `del` bang), each with
//!   the ordered list of state updates ([`CtlOp`]) its synchronous depth-first
//!   propagation applies to `line~` / `phasor~` cells;
//! * per `del` dispatch its parent dispatch, its insertion rank within the
//!   parent (`dfs`), and the `del` time in ms (f32) in effect when it was
//!   scheduled. Its timestamp is `ts(parent) + ms2samples(ms)` (u32), which
//!   depends on the RUNTIME sample rate and is computed by `pdlang_init`.
//!
//! Every message value is a compile-time constant (message-box literals, `$N`
//! of compile-time messages, loadbang bangs), so only the TIMING and the
//! `line~` slope arithmetic are runtime work; there is no runtime message queue.
//!
//! hvcc semantics reproduced (all from DESIGN-control.md section 1):
//! * `[t ...]` fires its outlets RIGHT to LEFT; `a` passes, `b` bangs, `f`
//!   forwards a float and drops anything else (`HLangSequence.py:61`,
//!   `HvControlCast.c:19-36`). Numeric casts are `f` (`PdTriggerObject.py`).
//! * a message box replaces its input by its literals (`{float(e)}f` C literal,
//!   rounded here exactly as the C compiler rounds it), `$N` copying element
//!   N-1 of the incoming message (`ControlMessage.py:57-66`).
//! * `del` = `libs/pd/delay.pd`: `stop` clears; anything else clears all pending
//!   bangs, sets the delay if it is a float, then schedules a bang at
//!   `ts + delay`; a float into the right inlet sets the delay (`HvControlDelay.c`).
//! * queue order: by timestamp, FIFO by insertion on equal timestamps
//!   (`HvMessageQueue.c:82-122`). A dispatch's children are inserted during
//!   the parent's dispatch in depth-first order, so the global dispatch order
//!   is: smallest `ts`, then the earliest-dispatched parent, then `dfs`. That
//!   order is sr-dependent for deep chains, so `pdlang_init` computes it from
//!   the runtime timestamps (`slice0`'s selection, a direct queue simulation).
//!
//! Shapes this static schedule does not cover are HARD errors (DESIGN-control
//! section 5): runtime / host input, control reading a signal, control out,
//! tables, `metro` and self-retriggering `del`, value objects, symbols other
//! than `stop`, control fan-out, more than one `loadbang`, a `del` touched from
//! more than one dispatch (its pending-bang bookkeeping would depend on the
//! runtime order), message boxes with `,` / `;` or `$0`.

use crate::pdparse::{Arg, Edge, Node, NodeKind, Patch};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

mod ops;
pub use ops::*;
mod prims;
pub use prims::*;
mod expand;
use expand::*;
mod desugar;
pub use desugar::*;
mod msg;
pub use msg::*;
mod sim;
pub use sim::*;
mod classes;
pub use classes::*;
mod plan;
pub use plan::*;
mod timed;
pub use timed::*;
mod libs;
use libs::*;
mod host;
pub use host::*;
mod params;
pub use params::*;
mod queue;
pub use queue::*;
mod queue_libs;
use queue_libs::*;
mod qsim;
pub use qsim::*;
mod bounds;
use bounds::*;
mod range;
pub use range::*;
mod rule_t;
pub use rule_t::*;
mod t4;
use t4::*;
// Cycle 125 (w2-pipebound, B77): the pd-mode pending bound and pool size.
mod pipebound;
pub use pipebound::*;
mod build_queue;
#[cfg(test)]
mod pipebound_cycle125_tests;
pub use build_queue::*;
mod hvinit;
pub use hvinit::*;
/// Cycle 136 (w1-ctlexpr, D4 step 1): control `expr` on the static schedule.
mod ctlexpr;
pub use ctlexpr::*;
/// Cycle 107 (w1-linel): Pd's `line~` (rule L) for `-fcompat=libpd`.
mod pdline;
pub use pdline::*;
/// Cycle 116 (w1-pdrandom, D2): Pd's `random` for `-fcompat=libpd` / `pdlang`.
mod pdrandom;
pub use pdrandom::*;
/// Cycle 117 (w2-pdmetro, D2): Pd's `metro` and `timer` for `-fcompat=libpd` / `pdlang`.
mod pdmetro;
pub use pdmetro::*;
/// Cycle 137 (w1-pdline, D2): Pd's control `line` for `-fcompat=libpd` / `pdlang`.
mod pdctlline;
pub use pdctlline::*;
/// Cycle 85 (w1-init): B95 / B58, the symbolatom text, `until <arg>`.
#[cfg(test)]
mod hvinit_cycle85_tests;
#[cfg(test)]
mod pdbinop_cycle131_tests;
#[cfg(test)]
mod pdbinop_cycle133_tests;
#[cfg(test)]
mod pdline_cycle137_tests;
#[cfg(test)]
mod pdmetro_cycle117_tests;
#[cfg(test)]
mod pdrandom_cycle116_tests;
#[cfg(test)]
mod pdrecvorder_cycle132_tests;

/// One compile-time message atom.
#[derive(Clone, Debug, PartialEq)]
pub enum MAtom {
    /// A float (already rounded to binary32 the way hvcc's C literal is).
    F(f32),
    /// `bang`.
    Bang,
    /// The symbol `stop` (the only symbol line~ / del react to).
    Stop,
    /// Cycle 39: any other symbol (`symbol`, `dog`, a naked `$`). Only accepted in
    /// a message box whose every path reaches a `print` (see `print_only_nodes`),
    /// so no other control target ever receives one.
    Sym(String),
}

/// One message-box atom before `$N` substitution.
#[derive(Clone, Debug, PartialEq)]
pub enum BoxAtom {
    Lit(MAtom),
    /// `$N` (N >= 1): element N-1 of the incoming message.
    Dollar(usize),
}

/// A state update applied to a `line~` / `phasor~` cell (DESIGN-control 4.4-4.5),
/// or (cycle 39) a `print` call.
#[derive(Clone, Debug, PartialEq)]
pub enum CtlOp {
    /// `line~` `<v> <ms>`: x = (n > 0) ? x + m : t; n = (int) ms2samples(ms);
    /// m = (v - x) / (float) n; t = v. `node` is the line~ node index.
    LineRamp { node: usize, v: f32, ms: f32 },
    /// `line~` `<v>`: n = 0; x = v; m = 0; t = v.
    LineJump { node: usize, v: f32 },
    /// `line~` `stop`: x = (n > 0) ? x + m : t; n = 0; m = 0; t = x.
    LineStop { node: usize },
    /// control-rate `phasor~` frequency: inc = (int32)(f * (2^32 / sr)).
    PhasorFreq { node: usize, f: f32 },
    /// `phasor~` phase inlet: phase = (u32)(wrap01(p) * 2^32), folded here.
    PhasorPhase { node: usize, phase: u32 },
    /// Cycle 36: a float into a message-driven `sig~` (`__var~f`,
    /// HvSignalVar.c:41-45 / 21-33 HV_SIMD_NONE): `v = msg_getFloat(m, 0)`.
    SigSet { node: usize, v: f32 },
    /// Cycle 39: hvcc's `print` (`HLangPrint.py` -> `__print`, `ControlPrint.py:46-47`
    /// `cPrint_onMessage(_c, m, "<label>")`): the host hook receives the label and
    /// the message atoms (compile-time constants). Emitted as a call to the
    /// imported `pdlang_host_print` (docs/STATE-ABI.md); only at the loadbang
    /// instant (a print reached from a `del` dispatch is refused).
    Print { label: String, atoms: Vec<MAtom> },
}

/// One scheduled `del` bang (a queue entry that is not cancelled).
#[derive(Clone, Debug, PartialEq)]
pub struct Dispatch {
    /// The dispatch whose propagation scheduled this one (`None` = the root
    /// loadbang dispatch).
    pub parent: Option<usize>,
    /// Insertion rank within the parent's propagation (0, 1, ...; gaps where a
    /// scheduled bang was cancelled again in the same propagation).
    pub dfs: u32,
    /// The `del` node that fires.
    pub del_node: usize,
    /// The del time (ms, f32) in effect when it was scheduled.
    pub ms: f32,
    /// The updates its propagation applies, in order.
    pub ops: Vec<CtlOp>,
}

/// How a `phasor~` node is driven.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhasorMode {
    /// A signal on inlet 0: hvcc's `__phasor~f` (control only on inlet 1).
    Signal,
    /// No signal on inlet 0 but message edges: `__phasor_k~f` with a mutable
    /// increment cell.
    Control,
}

/// The compile-time result: everything `slice0` needs to emit the schedule.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ControlPlan {
    /// Updates of the loadbang instant (ts 0), applied by init.
    pub root_ops: Vec<CtlOp>,
    /// Every `del` dispatch (parents precede children).
    pub dispatches: Vec<Dispatch>,
    /// Every `line~` node index, file order (one cell group each).
    pub lines: Vec<usize>,
    /// Every `phasor~` node with an incoming edge, and how it is driven.
    pub phasors: Vec<(usize, PhasorMode)>,
    /// Cycle 36: every `osc~` with an incoming message edge (file order). Its
    /// inner phasor is `__phasor_k~f` (`libs/pd/osc~.pd`), driven by
    /// [`CtlOp::PhasorFreq`] / [`CtlOp::PhasorPhase`] exactly like a
    /// message-driven `phasor~`.
    pub oscs: Vec<usize>,
    /// Cycle 36: every `sig~` with an incoming message edge (file order) and
    /// its initial value (the creation arg, default 0), driven by
    /// [`CtlOp::SigSet`].
    pub sigs: Vec<(usize, f32)>,
    /// Cycle 45: the timed class (`del` / `pipe` / `timer` dispatches reaching
    /// `print`), docs/DESIGN-control-timed.md section 6 step 1. `None` on every
    /// patch the static schedule lowers (their plan, IR and bytes are unchanged).
    pub timed: Option<TimedPlan>,
    /// Cycle 46: the run-time control queue (self-rearming delays: `metro`, control
    /// `line`), docs/DESIGN-control-timed.md section 6 step 2. `None` on every patch
    /// an earlier path lowers (their plan, IR and bytes are unchanged).
    pub queue: Option<QueuePlan>,
    /// Cycle 52 (D102): one clang-style `pdlang: warning:` line per receive name with no
    /// in-patch sender (lowered as never firing). Printed on stderr by the lowering; never part
    /// of the emitted module.
    pub warnings: Vec<String>,
    /// Cycle 94 (B102): the connected plain receives that HAVE an in-patch sender in a plan WITHOUT host input (the static or
    /// timed schedule: the run-time queue refused the patch): (first receive node of the name, name, the queue's cause). hvcc
    /// delivers a host message to such a receive; this plan exports no `pdlang_send_message`. One `warning:` per entry on the
    /// ctx ABI (printed by the lowering, stderr only; the emitted module is unaffected). Empty on every queue plan.
    pub no_host_input: Vec<(usize, String, String)>,
    /// Cycle 53 (w1-sigctl): the signal -> control objects of a timed plan (`snapshot~`,
    /// `threshold~`); `None` on every other plan (unchanged IR).
    pub sigctl: Option<SigCtl>,
    /// Cycle 105 (B105 step 3 part 1, docs/DESIGN-pd-ticks.md section 3 item 1): under `-fcompat=libpd`, the
    /// static schedule's dispatches in Pd's delivery order with their Pd times (rules X + O), delivered at
    /// 64-sample tick starts (rule T). `None` in hvcc mode and on every plan with a timed or queue part
    /// (unchanged IR). Cycle 107: `Some` (empty) on a pd-mode plan with no dispatch too; its `line~`s
    /// take rule L (Pd's block ramp) whenever this is `Some`.
    pub pd_ticks: Option<PdTicks>,
}

/// Cycle 105: the pd-mode static schedule (docs/DESIGN-pd-ticks.md section 3 item 1). Per delivery rank:
/// the dispatch's Pd time `s` (Pd units, 14112 per ms; sample-rate independent) and the dispatch index.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct PdTicks {
    /// Per rank: Pd time `s` (ascending; ties in set order).
    pub s: Vec<f64>,
    /// Per rank: the dispatch index into [`ControlPlan::dispatches`].
    pub ord: Vec<usize>,
    /// Cycle 124 (B115 part 2b-ii, the `sample-clock` deviation, `-fcompat=pdlang`): the times are the sample clock's
    /// ([`SClock`]: each child `s(parent) + units(max((float)ms, 0) * per)`, computed at init from the run-time sr),
    /// sorted at init by `(s, parent rank, dfs)` as `s` / `ord` above sort Pd's times, and each dispatch is delivered at
    /// the start of the tick that holds its time (cycle 129, B122, operator decision K4: Pd's tick rule; cycle 124
    /// delivered it at its own sample). `s` / `ord` then only fix the plan's Pd order for the tests.
    pub sclock: bool,
}

/// Classes that make a patch "have control" (engage this module).
fn is_engaging(n: &Node) -> bool {
    // Cycle 53: a signal -> control object engages the plan (its outlets are messages).
    if n.kind == NodeKind::Object && crate::pdparse::is_sigctl_class(&n.name) {
        return true;
    }
    match n.kind {
        NodeKind::Placeholder => n.name == "msg",
        NodeKind::Object => matches!(
            n.name.as_str(),
            "loadbang" | "t" | "trigger" | "del" | "delay" | "line~" | "bng"
        ),
    }
}

/// Is this node a signal-domain object (its outlets carry signals)?
fn is_signal_obj(n: &Node) -> bool {
    n.kind == NodeKind::Object && n.name.ends_with('~')
}

/// The supported control classes (message domain).
fn is_ctl_supported(n: &Node) -> bool {
    match n.kind {
        NodeKind::Placeholder => n.name == "msg",
        NodeKind::Object => {
            matches!(
                n.name.as_str(),
                "loadbang"
                    | "t"
                    | "trigger"
                    | "del"
                    | "delay"
                    | "bng"
                    | "print"
                    | "s"
                    | "send"
                    | "r"
                    | "receive"
            ) || binop_of(&n.name).is_some()
                || n.name == "expr"
                || is_hv_prim(n)
                || unop_of(&n.name).is_some()
                || is_bang_obj(n)
                || float_obj_value(n).is_some()
        }
    }
}

/// Cycle 40: a patch made only of lowered control objects (and comments): no
/// signal object, no `dac~`, nothing hvcc would compute audio for. Such a patch
/// (hvcc's test-empty_patch, test-hanging_binop) renders silent stereo.
pub fn is_control_only(patch: &Patch) -> bool {
    let defs = table_defs(patch).unwrap_or_default();
    patch.nodes.iter().all(|n| match n.kind {
        NodeKind::Placeholder => {
            n.name == "msg"
                || n.name == "text"
                || (n.name == "restore" && !patch.nesting.is_empty())
                // Cycle 50: an `#X array` graph's box (`#X restore x y graph`), in a file
                // parsed flat (D3): its canvas holds only the array records.
                || (n.name == "restore" && !patch.arrays.is_empty())
        }
        // Cycle 47: an empty object box (`#X obj 110 77;`) with no connection is
        // pd2hv's "null object placeholder" comment (PdParser.py, WARNING_EMPTY_OBJECT;
        // hvcc's test-null_object).
        NodeKind::Object if is_null_object(patch, n) => true,
        // Cycle 50: a named, unconnected `table` declaration (hvcc's test-table) and a
        // `tabread` / `tabwrite` of a declared table.
        NodeKind::Object if n.name == "table" => {
            !n.args.is_empty()
                && !patch
                    .edges
                    .iter()
                    .any(|e| e.src_node == n.index || e.dst_node == n.index)
        }
        NodeKind::Object if is_table_obj(n) => table_resolves(n, &defs),
        NodeKind::Object => is_ctl_supported(n) || is_value_obj(n),
    })
}

/// Cycle 47: an object record with no class name and no connection (pd2hv turns it
/// into a comment with a WARNING_EMPTY_OBJECT; pdlang prints no warning).
pub fn is_null_object(patch: &Patch, n: &Node) -> bool {
    n.kind == NodeKind::Object
        && n.name.is_empty()
        && n.args.is_empty()
        && !patch
            .edges
            .iter()
            .any(|e| e.src_node == n.index || e.dst_node == n.index)
}

/// Cycle 114 (w2-sends, rule D112): the front ends the control unit tests use, pinned to `-fcompat=hvcc`. Every
/// test here that checks an hvcc golden loads its patch through these (or `pdparse::parse_patch_hvcc`), never
/// through the driver default (pdlang since D1).
#[cfg(test)]
mod hvcc_test {
    use crate::pdparse::{hvcc_mode, ParseError, Patch};

    pub(super) fn parse_patch_file(path: &str, text: &str) -> Result<Patch, ParseError> {
        crate::pdtree::parse_patch_file(path, text).map(hvcc_mode)
    }

    pub(super) fn load_patch_file(
        path: &str,
        text: &str,
    ) -> Result<Patch, crate::pdtree::LoadError> {
        crate::pdtree::load_patch_file(path, text).map(hvcc_mode)
    }
}

#[cfg(test)]
mod tests;

/// Cycle 114 (w2-sends, D2): `lower_pd_sends` (Pd's synchronous `;` / `list store` sends in libpd / pdlang mode).
#[cfg(test)]
mod pdsends_cycle114_tests;

/// Cycle 154 (w1-value, D5): vanilla Pd's `value` / `v` in libpd / pdlang mode (`lower_pd_values`, the queue's cell).
#[cfg(test)]
mod value_cycle154_tests;

/// Cycle 157 (w1-arrayread, D5): vanilla Pd's reading `array` subcommands in libpd / pdlang mode (`QSim::pd_array_q`).
#[cfg(test)]
mod array_cycle157_tests;

/// Cycle 158 (w1-mtab, D5 / B88): tables written at run time in libpd / pdlang mode (`QSim::pd_tab_q`).
#[cfg(test)]
mod mtab_cycle158_tests;

/// Cycle 159 (w1-mtabrange, D5 / B88): `array sum` / `get` / `max` / `min` over a table written at run time
/// (`QSim::pd_array_cells_q`, `QE::CellRange`).
#[cfg(test)]
mod mtabrange_cycle159_tests;

/// Cycle 120 (w2-iemguiinit, D2): an iemgui's init output at load in libpd / pdlang mode (`lower_iemgui_init`).
#[cfg(test)]
mod iemguiinit_cycle120_tests;

/// Cycle 45: the timed static class (DESIGN-control-timed section 6 step 1).
#[cfg(test)]
mod timed_tests;

#[cfg(test)]
mod queue_tests;

/// Cycle 47 (w2-ctlmisc): libs/pd `tgl` / `stripnote` / `random` / `makenote` from their
/// verbatim text, the empty object box, the shapes hvcc rejects (DESIGN-control-runtime
/// section 15).
#[cfg(test)]
mod misc_tests;

/// Cycle 48 (w2-ctlstrict): B50 (no silent drop of a box pdlang does not lower).
#[cfg(test)]
mod strict_tests;

/// Cycle 50 (w1-tables): control tables (B19 step 13), quotes
/// harness/evidence/tables-cycle50/hvcc_quotes.txt.
#[cfg(test)]
mod tables_tests;
#[cfg(test)]
mod tabw_cycle101_tests;

/// Cycle 51 (B19 step 14): `desugar_gui`, rule by rule (gui-cycle51/hvcc_quotes.txt [G1]-[G18]).
#[cfg(test)]
mod gui_tests;

/// Cycle 52 (w1-hostrecv): D102 host-less receives, `list store` `send`, the `symbol` hash name.
#[cfg(test)]
mod hostrecv_tests;
// Cycle 93 (w1-hostr, B-OP7 (c)): a plain `r NAME` nothing sends to is a host receiver on the run-time queue.
#[cfg(test)]
mod hostall_cycle94_tests;
#[cfg(test)]
mod hostr_cycle93_tests;

/// Cycle 53 (w1-sigctl): signal -> control (`snapshot~`, `threshold~`) on the timed path.
#[cfg(test)]
mod sigctl_tests;

#[cfg(test)]
mod midiin_tests;

/// Cycle 55 (w1-midiout, B60 step 2): the MIDI output objects and the host output call.
#[cfg(test)]
mod midiout_tests;

#[cfg(test)]
mod cyclone_var_tests;

/// Cycle 58 (w1-hvparam, B60 step 3): pd2hv's extern declaration rules (quotes [P1] [P3] [P5] [V1]-[V7]
/// [C1] [C2] [G4] of harness/evidence/hvparam-cycle58/hvcc_quotes.txt).
#[cfg(test)]
mod host_param_decl_tests;

#[cfg(test)]
mod binop_var_tests;
#[cfg(test)]
mod pdmtof_cycle127_tests;

/// Cycle 63 (w1-fire1, B54 / B70): `random` seeded from the build, queue -> `line~`, queue -> `bp~` centre frequency, the
/// new queue entry's guards (quotes harness/evidence/fire1-cycle63/hvcc_quotes.txt).
#[cfg(test)]
mod fire1_cycle63_tests;

#[cfg(test)]
mod fire2_cycle64_tests;

#[cfg(test)]
mod fm6_cycle70_tests;

/// Cycle 72 (w1-fm8, BF-10 / BF-11): `t s` (hvcc's `__cast_s`) and a symbol into `pack`'s left inlet (a stored
/// HASH, printed `0x%X`) on the static schedule, quotes fm8-cycle72 [C2] [C4] [P1]-[P4]; probes p72d-f.
#[cfg(test)]
mod fm8_cycle72_tests;

/// Cycle 73 (w1-fm9, B-OP5 step 9): read-only `tabread` on the run-time queue
/// (`harness/evidence/fm9-cycle73/hvcc_quotes.txt` [A1] [B1] [C3]-[C5] [S1]-[S4]).
#[cfg(test)]
mod queue_tabread_tests;

/// Cycle 81 (w1-ctlbin, B78 BF-5 / BF-7 / BF-19): control binop creation args and a compile-time NaN into a
/// comparison (`harness/evidence/ctlbin-cycle81/hvcc_quotes81.txt`).
#[cfg(test)]
mod binfull_cycle81_tests;

/// Cycle 82 (w1-bp, B90): a list into bp~'s fc (element 1 = the cBinop_k's operand), hip~'s fc, and the refused
/// lop~ / vcf~ lists (`harness/evidence/bp-cycle82/hvcc_quotes82.txt` P01-P22).
#[cfg(test)]
mod bp_list_cycle82_tests;

/// Cycle 82 (w1-bp, B78 BF-24): a control message into a plain-PdGraph [inlet~] is dropped with a warning, and an
/// unconnected inlet 0 of rpole~ rzero~ rzero_rev~ bp~ lowers (quotes82 P23-P28, quotes12 F19-F22 F41).
#[cfg(test)]
mod bf24_cycle82_tests;

/// Cycle 83 (w1-lists, B91): a list into lop~'s cutoff / vcf~'s q (the stored cBinop k / moses threshold), and the
/// static / `[metro]` routes into lop~ / hip~ (`harness/evidence/lists-cycle83/hvcc_quotes83.txt` L01-L21).
#[cfg(test)]
mod lop_vcf_list_cycle83_tests;

/// Cycle 83 (w1-lists, B78 BF-2 / BF-5): `-~` `/~` `max~` `min~`: an unconnected left inlet, a missing / non-number
/// argument, a symbol-led message into the var (quotes83 L22-L27).
#[cfg(test)]
mod sigbinop_bf_cycle83_tests;

/// Cycle 90 (w2-cyccmp, B78 BF-2 / BF-5 / BF-31): the same three families for the six cyclone comparisons
/// (`lessthan~` ... `notequals~`): an unconnected left inlet, a missing / non-number argument, an argument plus
/// messages into the right inlet (hv2ir's `fc`), a symbol-led message into the var (quotes90 CY01-CY19).
#[cfg(test)]
mod cyccmp_cycle90_tests;

/// Cycle 87 (w1-midirecv): B98 (a `[r __hv_<midi>]` is a host receiver without a MIDI object), BF-29 (the MIDI input
/// objects' extra creation args), B39's MIDI half (a `;` remote send to a MIDI input receiver name).
#[cfg(test)]
mod midirecv_cycle87_tests;

/// Cycle 88 (w1-midisig): B99 (b), host MIDI I/O in a patch whose control part touches the signal graph.
#[cfg(test)]
mod midisig_cycle88_tests;

/// Cycle 89 (w2-midiout): B99 (a) `midiout` and B99 (c) a user `[s __hv_<x>out @hv_param]` of a list.
#[cfg(test)]
mod midiout_cycle89_tests;

/// Cycle 95 (w1-ctlsig): B70, a control `phasor~` on the run-time queue with control edges into its phase inlet 1.
#[cfg(test)]
mod ctlsig_cycle95_tests;

/// Cycle 97 (w2-hpsig): B70 / B-OP7, control edges into a `lop~` inlet 0, a `sig~` var set by a `snapshot~`, and `line`'s surplus args.
#[cfg(test)]
mod hpsig_cycle97_tests;

/// Cycle 99 (w2-binsc): B-OP7 (e), a signal binop inlet fed by a signal AND a control edge where hvcc compiles the patch.
#[cfg(test)]
mod binsc_cycle99_tests;

/// Cycle 100 (w2-qin): B-OP7, `adc~`, an IEM value GUI with a receive name and extra `delay` creation arguments on the run-time queue path
/// (quotes `harness/evidence/qin-cycle100/hvcc_quotes100b.txt` QI01-QI13; rows `harness/forms/paramvec-rows-qin100.txt`).
#[cfg(test)]
mod qin_cycle100_tests;
// Cycle 105 (w2-ticks1, B105 step 3 part 1): Pd's message tick on the static schedule in pd mode.
#[cfg(test)]
mod pdticks_cycle105_tests;
// Cycle 106 (w1-qticks, B105 step 3 part 2): Pd's message tick on the run-time queue in pd mode.
#[cfg(test)]
mod pdqticks_cycle106_tests;
// Cycle 108 (w2-pipebang, B105 (n)): `pipe` answers a bang with its stored float in pd mode.
#[cfg(test)]
mod pdpipe_cycle108_tests;
// Cycle 122 (w3-tablelist, D2 library cause 4): a list sent to a table's name writes it in libpd / pdlang mode.
#[cfg(test)]
mod pdtablelist_cycle122_tests;
// Cycle 134 (w1-pdfiltcoef): control into raw filter scalar inlets and biquad~ lists in libpd / pdlang mode.
#[cfg(test)]
mod pdfiltcoef_cycle134_tests;
