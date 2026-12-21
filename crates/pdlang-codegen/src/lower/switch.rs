//! Vanilla Pd's `switch~` WITHOUT reblocking, in libpd and pdlang mode.
//!
//! Pd 0.56-5's rule (pure-data f009fd8d, `docs/DESIGN-control-runtime.md` section "switch~"): a `switch~` is a
//! `block~` with `x_switched` set and `x_switchon` 0 (`src/d_ugen.c:254-261`): its canvas starts OFF. A float turns it
//! on (non-zero) or off (`block_float`, `:263-274`). While off, `block_prolog` jumps past the canvas's DSP code
//! (`:306-307`), so none of its objects runs and their state does not advance, and each signal `outlet~` of a switched,
//! not reblocked canvas gets zeros (`voutlet_dspepilog`, `src/g_io.c:667-676`; the epilog runs only while off,
//! `d_ugen.c` `block_epilog` `:328-329`). A switch~ on the ROOT canvas skips the whole toplevel chain (a toplevel is
//! always `reblock`, `d_ugen.c:1155-1158`, with period 1), so its `dac~` adds nothing. A `bang` while off runs the
//! canvas's code once, AT ONCE (`block_bang`, `:276-296`); its outlets are zeroed again at the next tick, so the bang
//! is seen only through the state it advances (or, on the root canvas, a `dac~` sum made inside a clock callback,
//! `z_libpd.c:181-195` zeroes the output before `sched_tick`). During load the DSP chain is freed
//! (`g_canvas.c:2277`, `canvas_suspend_dsp` -> `ugen_stop`, `d_ugen.c:691-696`), so a loadbang's bang does nothing.
//!
//! pdlang lowers it as follows. [`lower_switches`] checks every shape it builds (refusing the rest by name) and turns
//! each `switch~` box into a hidden `sig~` with no argument (initial value 0: off): every control path into it (the
//! static loadbang schedule, the run-time queue, a host receive) then sets that cell with Pd's timing for a float into
//! a `sig~` -- the next tick start in libpd mode, the host offset for a host message in pdlang mode. The resolver
//! wraps each signal `outlet~` of a switched canvas (and the root canvas's `dac~` channels) in a [`Signal::Gate`]; its
//! lowering (`eval.rs`) evaluates the canvas's outputs in a branch taken while the cell is non-zero, and 0.0 otherwise,
//! so a switched-off canvas neither outputs nor advances. A bang is no different from Pd only where nothing can see it:
//! a source that may send one is accepted only into a canvas with no state to advance (and, on the root canvas, only
//! from the host), see [`bang_safe`].
//!
//! A plain `switch~` canvas nests in another at any depth: Pd skips the inner canvas's code with its parent's, so it
//! runs only while every switch around it is on. Each canvas keeps its gate; a box of a nested canvas is read from
//! outside through the outermost switched canvas's gate, whose exit for it is the next canvas's gate ([`gate_spec`]),
//! and a nested canvas's flag is its parent's gate over its own ([`flag_signal`]), so every gate is evaluated in its
//! parent's branch and every per-sample flag ANDs the flags around it ([`nest_gates`]).
//!
//! A sub-patch `switch~` that reblocks by a power-of-two period with overlap 1, 2 or 4 (a hop of at least one tick) is
//! a region (`unit/region.rs`) that runs only while its flag is on, with no gate on its outputs
//! ([`lower_region_switch`]); with an overlap above 1 its outlets add at a head advanced per run, not per tick, as
//! Pd's. A sub-patch `switch~ N` with `N` a power of two below 64 (overlap 1, no resampling, no offset) runs its canvas
//! `64 / N` times a tick while on: the box becomes that canvas's `block~ N` (`unit::region::sub_tick_switch_n`), so it
//! lowers as a canvas below one tick, and a hidden `sig~` flag of its own gates the canvas's exits as a plain
//! `switch~`'s. A bang into it is refused whatever the canvas holds: Pd runs the canvas once at the bang, off the
//! grid of its runs. Every other reblocking `switch~` is refused ([`SWITCH_ARGS_REFUSAL`]).

use super::memo::*;
use super::unit::region::sub_tick_switch_n;
use super::{pdparse, resolve, tabsig};
use super::{FilterKind, GateSpec, Patch, ReadKind, SendRecvPlan, Signal};
use pdlang_front::compat::GraphRules;
use pdlang_front::diag;
use pdlang_front::diag::Diag;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;
use pdlang_front::pdparse::{Arg, NodeKind};

/// The generators and arithmetic every canvas lowered apart from the root's loop accepts (a `switch~` canvas, a
/// reblocking `block~` region, a canvas below one tick, `unit/region.rs`): each is lowered only through `eval_node`.
pub(super) const BASE_SIGNAL_OK: &[&str] = &[
    "osc~", "phasor~", "noise~", "sig~", "*~", "+~", "-~", "/~", "max~", "min~",
];

/// The per-sample maths classes a switched canvas also holds: each is a function of its inputs' samples with no
/// state, no block count and no per-block cache, lowered only through `eval_node`, so the gate's branch covers all
/// of its work and it has nothing to advance while the canvas is off.
const SWITCH_MATHS: &[&str] = &[
    "clip~",
    "wrap~",
    "abs~",
    "sqrt~",
    "rsqrt~",
    "q8_sqrt~",
    "q8_rsqrt~",
    "cos~",
    "mtof~",
    "ftom~",
    "dbtopow~",
    "powtodb~",
    "dbtorms~",
    "rmstodb~",
    "exp~",
    "pow~",
    "log~",
];

/// The table readers a switched canvas also holds: each reads its table at the sample it is evaluated, with no state
/// of its own, so inside the gate's branch it reads only while the canvas is on, as Pd's perform routine does.
const SWITCH_READERS: &[&str] = &["tabreceive~", "tabread~", "tabread4~"];

/// The signal writers a switched sub-patch canvas also holds. A writer reaches no `outlet~`, so its input is an exit
/// of the canvas's gate of its own, keyed by the writer ([`gate_spec`]), and every read of what it writes reads that
/// exit (`resolve::resolve_signal`): its input while the canvas is on. While it is off Pd skips the writer's perform:
/// a `throw~` adds nothing to its `catch~` (the exit is 0.0), and a `tabsend~` or `s~` leaves its table or buffer as
/// its last run of the canvas wrote it, so every tick of the off span reads that same block (the exit is the
/// writer's 64-sample ring, which stores the exit each sample: [`SWITCH_HOLDS`]).
const SWITCH_SINKS: &[&str] = &["tabsend~", "s~", "send~", "throw~"];

/// The writers of [`SWITCH_SINKS`] whose store holds its last block while the canvas is off.
const SWITCH_HOLDS: &[&str] = &["tabsend~", "s~", "send~"];

/// The `print~` a switched sub-patch canvas also holds. Its input is an exit of the canvas's gate keyed by the box,
/// as a writer's, and its per-sample kernel call (`abi.rs`) runs only while the canvas is on: Pd skips its perform
/// while off, so a `bang` then only sets its count (`print_bang`, `src/d_misc.c:63-66`) and the first tick on again
/// posts its block (`print_perform`, `:22`).
const SWITCH_PRINTS: &[&str] = &["print~"];

/// The signal -> control objects a switched sub-patch canvas also holds. Each one's input is an exit of the canvas's
/// gate keyed by the box, as a `print~`'s, and its per-sample kernel call (`abi.rs`) runs only while the canvas is on:
/// Pd skips its perform while off. A `snapshot~`'s perform stores the block's last sample
/// (`snapshot_tilde_perform`, `src/d_ctl.c:454-463`) and its bang outputs the stored value whatever the DSP state
/// (`snapshot_tilde_bang`, `:480-483`), so a bang while the canvas is off outputs the value its last tick on stored.
/// An `env~`'s perform adds the block into its window sums and, when its period count runs out, sets the clock that
/// outputs (`env_tilde_perform`, `:654-690`, `clock_delay(x->x_clock, 0)`): while the canvas is off its sums and its
/// count freeze and it outputs nothing, and the first tick on again goes on with them. A `threshold~`'s perform spends
/// its dead time a tick at a time and looks for a crossing, setting its clock at one (`threshold_tilde_perform`,
/// `:804-840`): while the canvas is off its state and its dead time freeze; its messages (`set`, a float into its
/// right inlet, `:776-794`) set its fields at once, on or off.
const SWITCH_SIGCTLS: &[&str] = &["snapshot~", "env~", "threshold~"];

/// The message-driven table writer a switched sub-patch canvas also holds. Its input is an exit of the canvas's gate
/// keyed by the box, as a writer's, and its per-sample step (`abi.rs`, `eval/tabsig.rs` `tabw_sample`) runs only
/// while the canvas is on: Pd skips its perform while off, so its write phase holds and it writes nothing, and a
/// `bang` then only sets the phase to 0 (`tabwrite_tilde_start`, `src/d_array.c:242-252`), so the write starts at
/// the table's first point on the first tick on again. A command a bang leaves in its queue cell while the canvas is
/// off is applied by that tick at the latest; the phase it sets does not move before.
const SWITCH_TABWRITES: &[&str] = &["tabwrite~"];

/// The bus reader a switched sub-patch canvas also holds. Pd's `throw~`s add into the `catch~`'s 64-sample bus
/// whether or not the canvas runs (`sigthrow_perform`, `src/d_global.c:348-360`), and only the `catch~`'s perform,
/// skipped while the canvas is off, outputs the bus and zeroes it (`sigcatch_perform`, `:284-296`): the blocks
/// thrown over an off span pile up and come out together on the first tick on again. pdlang keeps the bus in a ring
/// of its own (`SendRecvPlan::tab_ring`, keyed by the `catch~`): the `catch~` reads the ring's point plus this
/// sample's throws, in the order Pd adds them (`resolve.rs`; an input of the gate, so evaluated whether or not the
/// canvas is on), and the ring stores the gate's bus exit, keyed [`CATCH_BUS_EXIT`]: 0.0 while the canvas is on (it
/// read the bus), that sum while it is off (`eval.rs` `eval_gate`).
const SWITCH_CATCHES: &[&str] = &["catch~"];

/// The `catch_elem_key` element of a switched `catch~`'s bus exit (the value its ring stores) and of its sum (the
/// bus with this sample's throws added, the exit's value while the canvas is off), past every throw element's.
pub(super) const CATCH_BUS_EXIT: usize = u32::MAX as usize;
pub(super) const CATCH_BUS_ACC: usize = u32::MAX as usize - 1;
/// The `catch_elem_key` elements of a switched `catch~`'s output when a `throw~` of its own canvas adds in the same
/// block (`resolve::switched_catch_sum`): the sum's last element, and its earlier ones from `CATCH_RUN_BASE` on.
pub(super) const CATCH_RUN_ACC: usize = u32::MAX as usize - 2;
pub(super) const CATCH_RUN_BASE: usize = 1 << 30;

/// The signal receives a switched sub-patch canvas also holds: a reader with no state, which inside the gate's branch
/// reads only while the canvas is on (its `outlet~`s give zeros otherwise, as Pd's do). The writer it reads from
/// outside the canvas is evaluated before the branch ([`gate_spec`]), so a writer's sources run whether or not the
/// canvas is on, as Pd's do.
const SWITCH_RECEIVES: &[&str] = &["r~", "receive~"];

/// The per-sample filters a switched canvas also holds: each keeps its state in its slot and steps it only when
/// `eval_node` evaluates it, so inside the gate's branch it freezes while the canvas is off, as Pd's does (its perform
/// routine is skipped). A filter whose Pd perform flushes its state at the block's end counts its samples itself
/// inside the gate (`eval.rs` `eval_gate`), so the flush falls after every 64 samples the canvas runs, as in Pd. A
/// control message into one (a cutoff, `clear`) sets a cell the filter reads when it runs.
const SWITCH_FILTERS: &[&str] = &[
    "lop~",
    "hip~",
    "bp~",
    "vcf~",
    "slop~",
    "rpole~",
    "rzero~",
    "rzero_rev~",
    "cpole~",
    "czero~",
    "czero_rev~",
    "biquad~",
    "samphold~",
];

/// The table oscillator a switched canvas also holds. Its phase and its place in Pd's tick live in its slot
/// (`eval/tabsig.rs` `tabosc_sample`) and step only when `eval_node` evaluates it; inside the gate's branch its tick
/// runs are off (`eval.rs` `eval_gate`), so it counts its own samples and its phase holds while the canvas is off, as
/// Pd's does (`tabosc4_tilde_perform` is skipped; the first tick on again starts from the phase the last tick on
/// left).
const SWITCH_TABOSCS: &[&str] = &["tabosc4~"];

/// The ramp generator a switched canvas also holds. Pd's `line~` takes its messages in the message call whether or
/// not its canvas runs (`line_tilde_float`, `src/d_ctl.c:164-178`: a time > 0 only stores the target and sets the
/// retarget, a time <= 0 jumps value and target at once; `line_tilde_stop`, `:180-184`), and only its perform, skipped
/// while the canvas is off, turns a pending retarget into a ramp and advances it one tick (`line_tilde_perform`,
/// `:92-123`): a ramp freezes while the canvas is off, and a target sent then starts its whole ramp at the first tick
/// on again. pdlang's `line~` keeps the same cells, written by its messages outside the gate; its per-sample step
/// (`abi.rs`, `rt.rs` `emit_pd_line_sample`) runs only while the canvas's flag is on, so it leaves the cells as they
/// are while the canvas is off ([`switched_line`]).
///
/// Pd's `vline~` too stores its segments in the message call, by logical time, whether or not its canvas runs
/// (`vline_tilde_float`, `src/d_ctl.c:322-390`), and only its perform reads them (`vline_tilde_perform`, `:246-307`):
/// while the canvas is off its value and slope freeze; the first tick on re-bases its block time on the tick's
/// logical time (the `x_lastlogicaltime` test, true at every tick), takes each segment whose start time passed while
/// off and ends a ramp at its scheduled time. pdlang's `vline~` perform re-bases at every tick start already
/// (`eval/vline.rs` `vline_sample_fn`, `tick`); its call (`abi.rs`) runs only while the canvas's flag is on, the
/// logical-time sum it reads (`VL_SYS`) growing outside that branch.
const SWITCH_LINES: &[&str] = &["line~", "vline~"];

/// The delay-line writer a switched sub-patch canvas also holds. While the canvas is off Pd skips
/// `sigdelwrite_perform` (`src/d_delay.c:120-165`): the line's write phase `c_phase` and its buffer hold, and a
/// `delread~` of the same canvas is skipped too (`sigdelread_perform`, `:251-270`, reads from `c_phase` when it runs),
/// so the first tick on again reads on as if the off span had not been. pdlang's line is a per-sample ring with a write
/// head and one read head per `delread~`, advanced together: the store and the write head's step, and each of the
/// line's reads and its head's step, run only while the canvas's flag is on (`abi.rs`, `DelayRt::gates`). The
/// writer's input is a gate of its own keyed by the writer ([`delwrite_gate`]), holding only that exit: the write
/// is due before the canvas's `delread~`s are read, and the canvas's other exits read them. Every reader of the line
/// is in its canvas ([`check_switched_delays`]); a node feeding both the writer's input and another exit of the
/// canvas ([`delwrite_shares`]), a writer beside a holding sink or a `catch~`, is refused.
const SWITCH_DELWRITES: &[&str] = &["delwrite~"];

/// The fixed-delay reader a switched sub-patch canvas also holds. It reads its line at the sample it is evaluated,
/// pre-seeded before the gate's branch: a reader of a line written outside every switched canvas reads it whether or
/// not the canvas is on (its head stays in step with the writer's) and only the canvas's outputs see it; a reader of
/// its own canvas's line reads and steps only while the canvas is on ([`SWITCH_DELWRITES`]).
const SWITCH_DELREADS: &[&str] = &["delread~"];

/// A C external's signal box (`unit/ext.rs`) a switched sub-patch canvas also holds. Its body is the external's
/// `perform`, run once a tick by `pdlang_ext_perform`; Pd skips that call while the canvas is off (`block_prolog`), so
/// the external's state holds and the canvas's `outlet~`s give zeros. Each of its signal inputs is an exit of a gate of
/// the canvas keyed by the inlet ([`unit_gate`], [`UNIT_IN_EXIT`]), holding only the unit's inputs, so what feeds it
/// inside the canvas runs only while the canvas is on; its `perform` call is taken only while the canvas's flag is on
/// (`unit.rs` `emit_tick_loop`), read once a tick, where a patch with a block unit delivers every message into the
/// flag (a host message too: `sample-clock`, docs/DESIGN-compat.md), so the unit and the gates around it see one value
/// all tick; and its outputs are read inside the gates of the canvas's other exits, zeros while off. A message into one
/// is a call of the class's method, which Pd makes whether or not the canvas runs. Each node the unit's inputs read
/// inside the canvas feeds nothing else there ([`unit_shares`]): the unit's input gate and the canvas's other gates
/// are evaluated in different segments of the tick.
pub(super) fn switched_unit(p: &Patch, i: usize) -> Option<(usize, usize)> {
    let n = p.node(NodeId::from_untyped(i))?;
    if n.kind != NodeKind::Object || super::unit::ext::lowered_class(p, &n.name).is_none() {
        return None;
    }
    p.switched
        .iter()
        .find(|(c, _)| **c != 0 && within(p, canvas_of(i), **c))
        .map(|(c, f)| (*c, (*f).untyped()))
}

/// The `fanin_add_key` element of a switched external unit's input `e`, the exit of its input gate ([`unit_gate`]),
/// past every fan-in add's.
pub(super) const UNIT_IN_EXIT: usize = u32::MAX as usize;

/// The inputs `ins` of the unit `u` (one per signal inlet), each the exit of one gate of its switched canvas holding
/// them all ([`switched_unit`]), followed by the canvas's flag, which the block-unit plan reads past the unit's inlets
/// ([`unit_gate_flag`]; a unit with no signal inlet has the flag alone); `ins` unchanged for every other unit.
pub(super) fn unit_gate(
    patch: &Patch,
    u: usize,
    ins: Vec<Signal>,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Vec<Signal>, Diag> {
    let (c, flag) = match switched_unit(patch, u) {
        Some(cf) => cf,
        None => return Ok(ins),
    };
    let mut spec = gate_spec(patch, c, flag, oscs_order, lops_order, noises_order, srp)?;
    let flag = spec.flag.clone();
    spec.exits = ins
        .into_iter()
        .enumerate()
        .map(|(e, s)| (fanin_add_key(u, InletIdx::new(e), UNIT_IN_EXIT), s))
        .collect();
    let mut out: Vec<Signal> = (0..spec.exits.len())
        .map(|e| {
            Signal::Gate(
                fanin_add_key(u, InletIdx::new(e), UNIT_IN_EXIT),
                Box::new(spec.clone()),
            )
        })
        .collect();
    out.push(flag);
    Ok(out)
}

/// The flag of the switched canvas of the C external unit `u` of `n_in` signal inlets, from its inputs `ins` as
/// [`unit_gate`] made them; `None` for every other unit.
pub(super) fn unit_gate_flag(p: &Patch, u: usize, ins: &[Signal], n_in: usize) -> Option<Signal> {
    switched_unit(p, u)?;
    ins.get(n_in).cloned()
}

/// The signal classes a node feeding both a switched `delwrite~`'s input and another exit of its canvas may be: each
/// is a function of its inputs' samples, or a value the sample loop pre-seeds, so the two gates evaluating it get the
/// same value and step nothing twice.
const SWITCH_PURE: &[&str] = &[
    "*~", "+~", "-~", "/~", "max~", "min~", "sig~", "line~", "vline~", "delread~",
];

/// Does a switched canvas hold the signal class `cls` (with the signal lets, the `switch~` itself and, on the root
/// canvas, `dac~`)? Every other signal class there is refused ([`SWITCH_CLASS_REFUSAL`]).
fn switch_signal_ok(cls: &str) -> bool {
    [
        BASE_SIGNAL_OK,
        SWITCH_MATHS,
        SWITCH_FILTERS,
        SWITCH_READERS,
        SWITCH_TABOSCS,
        SWITCH_LINES,
    ]
    .iter()
    .any(|l| l.contains(&cls))
}

/// The classes a switched SUB-PATCH canvas holds beyond [`switch_signal_ok`]'s: each one's input or store is an exit
/// of the canvas's gate of its own, which the root canvas's gate (its `dac~` only) does not have.
fn switch_sub_ok(cls: &str) -> bool {
    [
        SWITCH_SINKS,
        SWITCH_RECEIVES,
        SWITCH_PRINTS,
        SWITCH_SIGCTLS,
        SWITCH_TABWRITES,
        SWITCH_CATCHES,
        SWITCH_DELWRITES,
        SWITCH_DELREADS,
    ]
    .iter()
    .any(|l| l.contains(&cls))
}

/// The generators of [`BASE_SIGNAL_OK`] and [`SWITCH_TABOSCS`], whose phase or state a bang into the canvas's
/// `switch~` would advance ([`bang_safe`]). A message into one sets its fields at once, whether or not the canvas runs,
/// and its phase steps only while the canvas is on ([`switched_osc`] for a message-driven `osc~` / `phasor~`).
const SWITCH_STATEFUL: &[&str] = &["osc~", "phasor~", "noise~", "tabosc4~"];

/// The refusal of a reblocking `switch~` that is neither a region ([`region_switch_n`]) nor a canvas below one tick
/// (`unit::region::sub_tick_switch_n`): a root-canvas one, a block size that is no power of two, an overlap other than
/// 1, 2 or 4, a hop below one tick or, below one tick, an overlap above 1, resampling or an offset.
pub(crate) const SWITCH_ARGS_REFUSAL: &str =
    "a `switch~` that reblocks (a block size other than 64, an overlap other than \
     1, resampling or an offset) is not built";
/// The refusal of a `block~` that reblocks a canvas holding a signal object (the box is named in front of it, the
/// signal object, as "`NAME` (node N)", after it).
pub(crate) const BLOCK_REBLOCK_REFUSAL: &str = "reblocks its canvas (a block size other than 64, an overlap other \
     than 1, resampling or an offset: Pd then delays its signal output by N - 64 samples), which is not built; it \
     would reblock the signal object";
pub(crate) const SWITCH_SET_REFUSAL: &str =
    "a `set` message into a `switch~` (Pd reblocks the canvas) is not built";
pub(crate) const SWITCH_TWO_REFUSAL: &str =
    "two `block~` / `switch~` objects in one canvas (Pd: \"conflicting block~ \
     and/or switch~ objects in same window\") are not built";
pub(crate) const SWITCH_NESTED_REFUSAL: &str =
    "a `switch~` canvas inside another `switch~` canvas, where either reblocks (a region or a canvas below one \
     tick), is not built";
/// The refusal of a C external's signal box in a `switch~` canvas nested in another (the class is named in front).
pub(crate) const SWITCH_NESTED_CLASS_REFUSAL: &str =
    "(a C external) inside a `switch~` canvas nested in another `switch~` canvas is not built";
pub(crate) const SWITCH_CLASS_REFUSAL: &str =
    "inside a `switch~` canvas is not built (pdlang does not model its off state)";
pub(crate) const SWITCH_DELWRITE_REFUSAL: &str =
    "inside a `switch~` canvas is not built (while the canvas is off Pd holds the delay line's write phase, so a \
     `delread~` repeats one block of it, which pdlang's delay line does not model)";
pub(crate) const SWITCH_DELREAD_OUT_REFUSAL: &str =
    "reads the delay line of a `delwrite~` inside a `switch~` canvas from outside that canvas, which is not built \
     (while the canvas is off Pd holds the line's write phase, so the reader repeats one block of it)";
pub(crate) const SWITCH_DELSHARE_REFUSAL: &str =
    "inside a `switch~` canvas feeds both a `delwrite~` and another output of the canvas, which is not built (the \
     writer's input and the canvas's other outputs are evaluated in two branches)";
pub(crate) const SWITCH_DELHOLD_REFUSAL: &str =
    "inside a `switch~` canvas that also holds a `tabsend~`, `s~`, `send~` or `catch~` is not built";
pub(crate) const SWITCH_READ_REFUSAL: &str =
    "inside a `switch~` canvas reads a signal writer of a `switch~` canvas, which is not built (the writer's gate \
     would be evaluated inside another gate's branch)";
pub(crate) const SWITCH_CELLS_REFUSAL: &str =
    "inside a `switch~` canvas writes a table that a control `tabread` reads, which is not built";
pub(crate) const SWITCH_UNIT_SHARE_REFUSAL: &str =
    "inside a `switch~` canvas feeds both a C external's signal inlet and another output of the canvas, which is not \
     built (the external's inputs and the canvas's other outputs are evaluated in two segments of the tick)";
pub(crate) const SWITCH_BANG_REFUSAL: &str = "a source that can send `bang` into a `switch~` whose canvas holds state (or \
     into a root-canvas `switch~`, unless the host sends it) is not built (Pd runs the canvas once at the bang)";

/// The refusal of a `tabsend~` in a `switch~` canvas below one tick: its table holds the canvas's last run of the tick
/// through a window unit, which the switch's gate (whose `tabsend~` holds its last block while off) does not take.
pub(crate) const SWITCH_SUB_TICK_TABSEND_REFUSAL: &str =
    "`tabsend~` inside a `switch~` canvas below one tick is not built (its table holds the canvas's last run of the \
     tick, which pdlang does not model together with the switch's off state)";

pub(crate) const SWITCH_REGION_BANG_TILDE_REFUSAL: &str =
    "inside a reblocking `switch~` canvas is not built (it runs only on a tick the canvas runs)";

fn canvas_of(i: usize) -> usize {
    i / pdparse::SUB_BASE
}

/// `c` is canvas `anc` or one of its descendants (the flattened canvas tree, `Patch::hv_tree`; the root is 0).
fn within(p: &Patch, mut c: usize, anc: usize) -> bool {
    loop {
        if c == anc {
            return true;
        }
        match p.hv_tree.get(&c) {
            Some((parent, _)) if *parent != c => c = *parent,
            _ => return false,
        }
    }
}

/// The switched canvases holding canvas `c` (`c` itself when it is switched) with their flags, outermost first.
fn switch_chain(p: &Patch, c: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut cur = c;
    loop {
        if let Some(f) = p.switched.get(&cur) {
            out.push((cur, f.untyped()));
        }
        match p.hv_tree.get(&cur) {
            Some((parent, _)) if *parent != cur => cur = *parent,
            _ => break,
        }
    }
    out.reverse();
    out
}

/// The outermost switched sub-patch canvas holding node `i`, with its flag: the gate through which every read of a
/// box inside it from outside enters, as the gates of the canvases nested in it are evaluated in its branch.
fn outer_sub(p: &Patch, i: usize) -> Option<(usize, usize)> {
    switch_chain(p, canvas_of(i))
        .into_iter()
        .find(|(c, _)| *c != 0)
}

/// The innermost switched sub-patch canvas holding node `i`: a `throw~` adds in the same block as the `catch~` it
/// feeds only when both have this canvas, as both then run exactly while it runs ([`own_throw`]).
fn inner_sub(p: &Patch, i: usize) -> Option<usize> {
    switch_chain(p, canvas_of(i))
        .into_iter()
        .rev()
        .find(|(c, _)| *c != 0)
        .map(|(c, _)| c)
}

/// The `throw~` (or other writer) `w` is a switched one of the switched `catch~` `c`'s own canvas, the innermost
/// switched canvas around both: it adds only while the `catch~` runs. A switched writer of any other canvas, one
/// around the `catch~`'s or nested in it included, is refused there ([`SWITCH_READ_REFUSAL`]).
pub(super) fn own_throw(p: &Patch, c: usize, w: usize) -> bool {
    switched_sink(p, w).is_some() && inner_sub(p, w).is_some() && inner_sub(p, w) == inner_sub(p, c)
}

/// The switched canvas right below the switched canvas `c` on the way to node `i`, when `i` lies in a switched
/// canvas nested in `c`.
fn nested_below(p: &Patch, c: usize, i: usize) -> Option<(usize, usize)> {
    let ch = switch_chain(p, canvas_of(i));
    let k = ch.iter().position(|(cv, _)| *cv == c)?;
    ch.get(k + 1).copied()
}

/// The `catch_elem_key` element of a nested switched canvas's flag (keyed by its hidden `sig~`), the gate of the
/// enclosing switched canvas over the canvas's own flag ([`flag_signal`]).
pub(super) const FLAG_AND_EXIT: usize = u32::MAX as usize - 3;

/// The flag of the switched canvas `c` (whose hidden `sig~` is `flag`): that `sig~`'s value, or, in a canvas nested in
/// another switched canvas, the enclosing canvas's gate over it, which is 0.0 while the enclosing canvas (or any canvas
/// around it) is off. Pd's `block_prolog` skips an off canvas's code, the prologs of the canvases inside it with it
/// (`src/d_ugen.c:301-321`), so a nested canvas runs only while every switch around it is on.
fn flag_signal(
    patch: &Patch,
    c: usize,
    flag: usize,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Signal, Diag> {
    let fe = pdparse::Edge {
        src_node: NodeId::from_untyped(flag),
        src_outlet: OutletIdx::new(0),
        dst_node: NodeId::from_untyped(flag),
        dst_inlet: InletIdx::new(0),
    };
    let own = resolve::resolve_edge(
        patch,
        &fe,
        NodeId::from_untyped(flag),
        InletIdx::new(0),
        oscs_order,
        lops_order,
        noises_order,
        srp,
    )?;
    let ch = switch_chain(patch, c);
    let parent = match ch.iter().position(|(cv, _)| *cv == c) {
        Some(k) if k > 0 => ch[k - 1],
        _ => return Ok(own),
    };
    let outer = flag_signal(
        patch,
        parent.0,
        parent.1,
        oscs_order,
        lops_order,
        noises_order,
        srp,
    )?;
    let key = catch_elem_key(flag, FLAG_AND_EXIT);
    Ok(Signal::Gate(
        key,
        Box::new(GateSpec {
            canvas: parent.0,
            flag: outer,
            exits: vec![(key, own)],
            inputs: Vec::new(),
        }),
    ))
}

/// The flag that gates the box keyed `key` whose input is the gate `g`'s exit `key`: `g`'s own, or, for a box of a
/// canvas nested in `g`'s, the flag of the innermost gate on the way (the exit is that gate, `gate_spec`), which is
/// on only while every canvas around the box is.
pub(super) fn exit_flag(g: &GateSpec, key: MemoKey) -> &Signal {
    match g.exits.iter().find(|(k, _)| *k == key) {
        Some((_, Signal::Gate(k2, inner))) if *k2 == key => exit_flag(inner, key),
        _ => &g.flag,
    }
}

fn err<T: From<Diag>>(n: &pdparse::Node, what: &str) -> T {
    T::from(diag!("control: `{}` (node {}): {}", n.name, n.index, what).at_node(n.index, &n.name))
}

fn is_switch(n: &pdparse::Node) -> bool {
    n.kind == NodeKind::Object && n.name == "switch~"
}

/// Pd's `switch~` arguments (`block_set`, `d_ugen.c:169-221`) that do not reblock under a 64-sample parent: block
/// size 0 (the parent's) or 64, overlap 0 or 1 (`overlap < 1` -> 1), up-sampling 0 or 1 (`<= 0` -> 1), offset 0.
pub(super) fn args_ok(n: &pdparse::Node) -> bool {
    let ok = |i: usize, allowed: &[f64]| match n.args.get(i) {
        None => true,
        Some(Arg::Num(v)) => allowed.contains(v),
        Some(Arg::Sym(_)) => false,
    };
    n.args.len() <= 4
        && ok(0, &[0.0, 64.0])
        && ok(1, &[0.0, 1.0])
        && ok(2, &[0.0, 1.0])
        && ok(3, &[0.0])
}

/// The block size `N` of a `switch~` that reblocks its canvas into a region (`unit/region.rs`) with Pd's on / off: `N` a
/// power of two above 64, overlap 0, 1, 2 or 4 with a hop `N / overlap` of at least 64, up-sampling 0 or 1, offset 0.
/// Its period (the hop over 64) is a power of two, so the phase `block_float` gives the canvas when it turns on
/// (`u_phase & (period - 1)`, `src/d_ugen.c:263-274`) is the region's tick slot.
pub(in crate::lower) fn region_switch_n(n: &pdparse::Node) -> Option<usize> {
    if !is_switch(n) || n.args.is_empty() || n.args.len() > 4 {
        return None;
    }
    let num = |i: usize| match n.args.get(i) {
        None => Some(0.0),
        Some(Arg::Num(v)) => Some(*v),
        Some(Arg::Sym(_)) => None,
    };
    let (size, ov, up, off) = (num(0)?, num(1)?, num(2)?, num(3)?);
    let ok = size.fract() == 0.0
        && size > 64.0
        && (size as u64).is_power_of_two()
        && (ov == 0.0 || ov == 1.0 || ov == 2.0 || ov == 4.0)
        && size / ov.max(1.0) >= 64.0
        && (up == 0.0 || up == 1.0)
        && off == 0.0;
    ok.then_some(size as usize)
}

// The mark of the `block~` box a region `switch~` or one below one tick becomes ([`switch_to_flag`]) and its flag reader
// live in the control crate, which reads them in the lowered patch to refuse a host bang into the switch~'s receive.
pub(in crate::lower) use pdlang_control::control::region_switch_flag;
use pdlang_control::control::REGION_SWITCH_MARK;

/// A message box whose whole content is one number (no `,` / `;`): Pd's float atom (`inf` and `+5` are symbols).
fn one_number_msg(n: &pdparse::Node) -> bool {
    n.kind == NodeKind::Placeholder
        && n.name == "msg"
        && n.body.len() == 1
        && pdlang_front::pdlex::pd_float_text(&n.body[0]).is_some()
}

/// A message box whose first atom is `set`.
fn set_msg(n: &pdparse::Node) -> bool {
    n.kind == NodeKind::Placeholder
        && n.name == "msg"
        && n.body.first().map(|t| t == "set").unwrap_or(false)
}

/// A source whose outlet `o` only sends floats (or, `loadbang`, a bang during load, which Pd ignores: the DSP chain is
/// freed then).
fn float_only(n: &pdparse::Node, o: OutletIdx) -> bool {
    if one_number_msg(n) {
        return true;
    }
    if n.kind != NodeKind::Object {
        return false;
    }
    let c = n.name.as_str();
    (o == OutletIdx::new(0)
        && matches!(
            c,
            "f" | "float"
                | "int"
                | "i"
                | "tgl"
                | "toggle"
                | "+"
                | "-"
                | "*"
                | "/"
                | "=="
                | "!="
                | ">"
                | "<"
                | ">="
                | "<="
                | "max"
                | "min"
                | "mod"
                | "div"
                | "%"
                | "&&"
                | "||"
                | "loadbang"
        ))
        || (c == "loadbang")
        || (matches!(c, "t" | "trigger")
            && matches!(n.args.get(o.index()), Some(Arg::Sym(s)) if s == "f" || s == "float"))
        || (c == "pipe" && pipe_float_outlet(n, o))
}

/// Outlet `o` of a `pipe` sends only floats: Pd's `pipe_new` (`src/x_time.c:437-514`) takes the last argument as the
/// delay and makes one outlet per argument before it (one float outlet when there is none), a float outlet for a
/// number or a symbol other than `s...` / `p...` (`outlet_new(.., &s_float)`), and `hang_tick` (`:530-560`) sends a
/// float slot's value with `outlet_float` only.
fn pipe_float_outlet(n: &pdparse::Node, o: OutletIdx) -> bool {
    let slots = &n.args[..n.args.len().saturating_sub(1)];
    if slots.is_empty() {
        return o == OutletIdx::new(0);
    }
    match slots.get(o.index()) {
        Some(Arg::Num(_)) => true,
        Some(Arg::Sym(s)) => !(s.starts_with('s') || s.starts_with('p')),
        None => false,
    }
}

/// An `[r NAME]` / `[receive NAME]` whose name no other box of the patch mentions: only the host sends to it, between
/// two ticks, where Pd's output buffer is cleared after it (`z_libpd.c:193-194`).
fn host_only_receive(p: &Patch, n: &pdparse::Node) -> bool {
    if n.kind != NodeKind::Object || !matches!(n.name.as_str(), "r" | "receive") {
        return false;
    }
    let name = match n.args.as_slice() {
        [Arg::Sym(s)] => s.clone(),
        _ => return false,
    };
    !p.nodes.iter().any(|m| {
        m.index != n.index
            && (m
                .args
                .iter()
                .any(|a| matches!(a, Arg::Sym(s) if *s == name))
                || m.body
                    .iter()
                    .any(|t| t.trim_end_matches([',', ';']) == name))
    })
}

/// A bang from `src` (outlet `o`) into the `switch~` of canvas `c` is not observable in Pd -- so pdlang may ignore it
/// as its hidden `sig~` does: the source sends only floats; or the canvas holds no state and is not the root (a bang
/// runs it once, its outlets are zeroed at the next tick); or it is the stateless root canvas and only the host sends.
fn bang_safe(p: &Patch, c: usize, stateful: bool, src: &pdparse::Node, o: OutletIdx) -> bool {
    float_only(src, o) || (!stateful && (c != 0 || host_only_receive(p, src)))
}

fn is_block(n: &pdparse::Node) -> bool {
    n.kind == NodeKind::Object && n.name == "block~"
}

/// libpd / pdlang mode: a `block~` that reblocks (arguments [`args_ok`] does not accept) is lowered as a region
/// (`unit/region.rs`) when it is a static sub-patch canvas of the signal classes it accepts with an `outlet~`;
/// every other shape is refused there, naming the `block~` and the cause (a canvas holding another signal object names
/// the lowest-numbered one). A reblocking `switch~` is a region with on / off when [`region_switch_n`] takes it
/// ([`lower_region_switch`], the same check), a gated canvas below one tick when `unit::region::sub_tick_switch_n`
/// takes it (`region::check_sub_tick`, from [`lower_switches`]), and refused by [`SWITCH_ARGS_REFUSAL`] otherwise,
/// whatever its canvas holds.
fn check_reblocking(p: &Patch) -> Result<(), Diag> {
    for b in p.nodes.iter().filter(|n| is_block(n)) {
        if !args_ok(b) {
            super::unit::region::check(p, b)?;
        }
    }
    Ok(())
}

/// Check every `switch~` of a libpd / pdlang-mode patch and turn each into a hidden `sig~`, or, for a region or a
/// canvas below one tick, into a `block~` with a hidden `sig~` flag beside it (module docs). Every other
/// patch (hvcc mode, or no `switch~`) is returned unchanged, except that a `block~` that reblocks signal objects is
/// refused in a pd mode ([`check_reblocking`]).
pub(super) fn lower_switches(p: &Patch) -> Result<Patch, Diag> {
    if p.compat.rules().graph_rules() == GraphRules::Hvcc {
        return Ok(p.clone());
    }
    let sws: Vec<&pdparse::Node> = p.nodes.iter().filter(|n| is_switch(n)).collect();
    // A sub-patch `switch~` that reblocks by a power-of-two period with overlap 1, 2 or 4 is a region with on / off
    // ([`region_switch_n`]), one below one tick a gated canvas below one tick (`region::sub_tick_switch_n`); every
    // other reblocking `switch~` is refused.
    let region =
        |sw: &pdparse::Node| canvas_of(sw.index.untyped()) != 0 && region_switch_n(sw).is_some();
    let subtick = |sw: &pdparse::Node| sub_tick_switch_n(sw).is_some();
    for sw in &sws {
        if !args_ok(sw) && !region(sw) && !subtick(sw) {
            return Err(err(sw, SWITCH_ARGS_REFUSAL));
        }
    }
    check_reblocking(p)?;
    if sws.is_empty() {
        return Ok(p.clone());
    }
    for sw in &sws {
        let c = canvas_of(sw.index.untyped());
        let blocks = p
            .nodes
            .iter()
            .filter(|n| {
                n.kind == NodeKind::Object
                    && (n.name == "switch~" || n.name == "block~")
                    && canvas_of(n.index.untyped()) == c
            })
            .count();
        if blocks > 1 {
            return Err(err(sw, SWITCH_TWO_REFUSAL));
        }
        // A plain `switch~` canvas nests in another at any depth; a region or a canvas below one tick does not.
        let reblocks = |o: &pdparse::Node| region(o) || subtick(o);
        if sws.iter().any(|o| {
            o.index != sw.index
                && within(p, canvas_of(o.index.untyped()), c)
                && (reblocks(sw) || reblocks(o))
        }) {
            return Err(err(sw, SWITCH_NESTED_REFUSAL));
        }
    }
    // The switched canvases holding node `i` (its own included).
    let depth = |i: usize| {
        sws.iter()
            .filter(|o| within(p, canvas_of(i), canvas_of(o.index.untyped())))
            .count()
    };
    for e in &p.edges {
        if let (Some(s), Some(d)) = (p.node(e.src_node), p.node(e.dst_node)) {
            if is_switch(d) && set_msg(s) {
                return Err(err(d, SWITCH_SET_REFUSAL));
            }
        }
    }
    let mut out = p.clone();
    for sw in &sws {
        let c = canvas_of(sw.index.untyped());
        if region(sw) {
            lower_region_switch(p, sw, &mut out)?;
            continue;
        }
        let inside = |n: &pdparse::Node| within(p, canvas_of(n.index.untyped()), c);
        let mut stateful = false;
        for n in p.nodes.iter().filter(|n| inside(n)) {
            if n.kind != NodeKind::Object || is_switch(n) || pdparse::is_sig_let(&n.name) {
                continue;
            }
            let cls = n.name.as_str();
            // In a canvas nested in another switched canvas a C external is not built: its inputs' gate and its
            // `perform` call's flag are one canvas's, read in a segment of the tick of their own.
            if depth(n.index.untyped()) > 1 && super::unit::ext::lowered_class(p, cls).is_some() {
                return Err(err(
                    n,
                    &format!("`{}` {}", cls, SWITCH_NESTED_CLASS_REFUSAL),
                ));
            }
            // A writer's bang-time run would write its table or buffer (or add into its `catch~`).
            if SWITCH_FILTERS.contains(&cls)
                || SWITCH_SINKS.contains(&cls)
                || SWITCH_PRINTS.contains(&cls)
                || SWITCH_SIGCTLS.contains(&cls)
                || SWITCH_TABWRITES.contains(&cls)
                || SWITCH_CATCHES.contains(&cls)
                || SWITCH_LINES.contains(&cls)
                || SWITCH_DELWRITES.contains(&cls)
            {
                stateful = true;
            }
            if SWITCH_STATEFUL.contains(&cls) {
                stateful = true;
            }
            let signal = cls.ends_with('~');
            // A C external's signal box in a sub-patch canvas ([`switched_unit`]); on the root canvas, whose gate
            // covers only its `dac~`, it keeps the class refusal.
            let unit = c != 0 && super::unit::ext::lowered_class(p, cls).is_some();
            if unit {
                stateful = true;
                if let Some(s) = unit_shares(p, c, n.index.untyped()) {
                    let sn = p.node(NodeId::from_untyped(s)).expect("shared node");
                    return Err(err(
                        sn,
                        &format!("`{}` {}", sn.name, SWITCH_UNIT_SHARE_REFUSAL),
                    ));
                }
                continue;
            }
            // The root canvas's gate covers only its `dac~`: a writer or receive there keeps the class refusal.
            let sub = c != 0 && switch_sub_ok(cls);
            if sub && SWITCH_DELWRITES.contains(&cls) {
                let holds = p.nodes.iter().any(|m| {
                    m.kind == NodeKind::Object
                        && inside(m)
                        && (SWITCH_HOLDS.contains(&m.name.as_str())
                            || SWITCH_CATCHES.contains(&m.name.as_str()))
                });
                if holds {
                    return Err(err(n, &format!("`{}` {}", cls, SWITCH_DELHOLD_REFUSAL)));
                }
                if let Some(s) = delwrite_shares(p, c, n.index.untyped()) {
                    let sn = p.node(NodeId::from_untyped(s)).expect("shared node");
                    return Err(err(
                        sn,
                        &format!("`{}` {}", sn.name, SWITCH_DELSHARE_REFUSAL),
                    ));
                }
            }
            if signal && !switch_signal_ok(cls) && !sub && !(cls == "dac~" && c == 0) {
                if cls == "delwrite~" {
                    return Err(err(n, &format!("`{}` {}", cls, SWITCH_DELWRITE_REFUSAL)));
                }
                return Err(err(n, &format!("`{}` {}", cls, SWITCH_CLASS_REFUSAL)));
            }
        }
        if subtick(sw) {
            // A bang runs the canvas once, off its runs' grid below one tick, whatever it holds (DESIGN-block-unit.md
            // 9.2), so every source sends floats only or is a host-only receive, whose host bang the control plan
            // refuses at the call; the box becomes a `block~` of its arguments with a hidden flag
            // ([`switch_to_flag`]), so the canvas lowers below one tick, and the flag gates its exits.
            float_sources(p, sw)?;
            if let Some(t) = p
                .nodes
                .iter()
                .find(|n| n.kind == NodeKind::Object && n.name == "tabsend~" && inside(n))
            {
                return Err(err(t, SWITCH_SUB_TICK_TABSEND_REFUSAL));
            }
            super::unit::region::check_sub_tick(p, sw)?;
            let flag = switch_to_flag(p, sw, &mut out);
            out.switched.insert(c, NodeId::from_untyped(flag));
            continue;
        }
        for e in p.edges.iter().filter(|e| e.dst_node == sw.index) {
            let s = p.node(e.src_node).expect("edge source");
            if !bang_safe(p, c, stateful, s, e.src_outlet) {
                return Err(err(sw, SWITCH_BANG_REFUSAL));
            }
        }
        let n = out
            .nodes
            .iter_mut()
            .find(|n| n.index == sw.index)
            .expect("switch~ node");
        n.name = "sig~".to_string();
        n.args.clear();
        out.switched.insert(c, sw.index);
    }
    Ok(out)
}

/// A region `switch~` ([`region_switch_n`]) of `p`, lowered into `out`. Pd's `block_prolog` (`src/d_ugen.c:301-321`)
/// skips the canvas's body while it is off or off its phase, but not the `inlet~` prologs and `outlet~` epilogs around
/// it: the inlet ring keeps filling and the outlet ring keeps being read and zeroed (`src/g_io.c:198-218`,
/// `:480-493`), so a switched-off region plays the tail of its last run, then zeros, and its body's state freezes.
/// The box becomes the region's `block~` (its arguments kept), which runs on a due tick only while a hidden `sig~` of
/// its canvas is non-zero: the switch~'s float sources set that flag instead, with a plain `switch~`'s timing; the
/// region reads it once a tick, as `block_prolog` reads `x_switchon` (`unit/region.rs` `emit`). A source nothing fires
/// leaves it 0: the canvas is silent for good while its rings run, as Pd's, which starts a `switch~` off
/// (`switch_new`, `:254-261`). Every source must send floats only, or be a receive only the host sends to, whose host
/// bang the control plan refuses at the call (`pdlang_send` answers 0; `control::REGION_SWITCH_MARK`): Pd's bang runs
/// the body at once, off the tick grid, reading the inlet ring in storage order (`block_bang`, `:276-296`), which the
/// region does not model.
fn lower_region_switch(p: &Patch, sw: &pdparse::Node, out: &mut Patch) -> Result<(), Diag> {
    float_sources(p, sw)?;
    super::unit::region::check(p, sw)?;
    let c = canvas_of(sw.index.untyped());
    // A region's `bang~` queues its clock in a tick its region ran by the tick slot alone (`region::ran_this_tick`).
    if let Some(b) = p.nodes.iter().find(|n| {
        n.kind == NodeKind::Object
            && n.name == "bang~"
            && within(p, canvas_of(n.index.untyped()), c)
    }) {
        return Err(err(b, SWITCH_REGION_BANG_TILDE_REFUSAL));
    }
    switch_to_flag(p, sw, out);
    Ok(())
}

/// Every source of the reblocking `switch~` `sw` sends floats only, or is a receive only the host sends to: a bang is
/// [`SWITCH_BANG_REFUSAL`].
fn float_sources(p: &Patch, sw: &pdparse::Node) -> Result<(), Diag> {
    for e in p.edges.iter().filter(|e| e.dst_node == sw.index) {
        let s = p.node(e.src_node).expect("edge source");
        if !(float_only(s, e.src_outlet) || host_only_receive(p, s)) {
            return Err(err(sw, SWITCH_BANG_REFUSAL));
        }
    }
    Ok(())
}

/// The reblocking `switch~` `sw` of `p` in `out`: a hidden `sig~` of its canvas, its flag, takes its sources, and the
/// box becomes a `block~` of its arguments marked with the flag (`control::REGION_SWITCH_MARK`, through which the
/// control plan refuses a host bang into its receive). Returns the flag's node.
fn switch_to_flag(p: &Patch, sw: &pdparse::Node, out: &mut Patch) -> usize {
    let c = canvas_of(sw.index.untyped());
    let flag = out
        .nodes
        .iter()
        .filter(|n| canvas_of(n.index.untyped()) == c)
        .map(|n| n.index.untyped() + 1)
        .max()
        .unwrap_or(c * pdparse::SUB_BASE);
    out.nodes.push(pdparse::Node {
        index: NodeId::from_untyped(flag),
        kind: NodeKind::Object,
        name: "sig~".to_string(),
        args: Vec::new(),
        body: Vec::new(),
    });
    if let Some(m) = p.nesting.get(&sw.index).cloned() {
        out.nesting.insert(NodeId::from_untyped(flag), m);
    }
    for e in out.edges.iter_mut().filter(|e| e.dst_node == sw.index) {
        e.dst_node = NodeId::from_untyped(flag);
    }
    let b = out
        .nodes
        .iter_mut()
        .find(|n| n.index == sw.index)
        .expect("switch~ node");
    b.name = "block~".to_string();
    b.body = vec![REGION_SWITCH_MARK.to_string(), flag.to_string()];
    flag
}

/// The switched sub-patch canvas and its flag (the hidden `sig~`) of node `i` when it is a signal writer of
/// [`SWITCH_SINKS`] inside one, wired into its inlet; `None` otherwise (an unwired writer stores zeros, on or off).
/// This and the other box lookups below name the outermost such canvas, whose gate is the box's way in from outside
/// ([`outer_sub`]); [`switched_line`] and [`delwrite_flag`] name the innermost.
pub(super) fn switched_sink(p: &Patch, i: usize) -> Option<(usize, usize)> {
    switched_of(p, i, SWITCH_SINKS)
}

/// [`switched_sink`] for a `print~` ([`SWITCH_PRINTS`]) wired into its inlet.
pub(super) fn switched_print(p: &Patch, i: usize) -> Option<(usize, usize)> {
    switched_of(p, i, SWITCH_PRINTS)
}

/// The switched sub-patch canvas and its flag of node `i` when it is a `snapshot~`, `env~` or `threshold~`
/// ([`SWITCH_SIGCTLS`]) inside one, wired or not (an unwired `env~` still counts its period only while the canvas is
/// on).
pub(super) fn switched_sigctl(p: &Patch, i: usize) -> Option<(usize, usize)> {
    let n = p.node(NodeId::from_untyped(i))?;
    if n.kind != NodeKind::Object || !SWITCH_SIGCTLS.contains(&n.name.as_str()) {
        return None;
    }
    outer_sub(p, i)
}

/// [`switched_sink`] for a `tabwrite~` ([`SWITCH_TABWRITES`]) with an edge into its inlet (its bang counts).
pub(super) fn switched_tabwrite(p: &Patch, i: usize) -> Option<(usize, usize)> {
    switched_of(p, i, SWITCH_TABWRITES)
}

/// The switched sub-patch canvas and its flag of node `i` when it is a `catch~` ([`SWITCH_CATCHES`]) inside one.
pub(super) fn switched_catch(p: &Patch, i: usize) -> Option<(usize, usize)> {
    let n = p.node(NodeId::from_untyped(i))?;
    if n.kind != NodeKind::Object || !SWITCH_CATCHES.contains(&n.name.as_str()) {
        return None;
    }
    outer_sub(p, i)
}

/// The flag (the hidden `sig~`) of the innermost switched canvas holding node `i` when it is a `line~` or `vline~`
/// ([`SWITCH_LINES`]) in one (the root canvas included); `None` otherwise. A nested canvas's flag is on only while
/// the flags of the canvases around it are ([`nest_gates`]).
pub(super) fn switched_line(p: &Patch, i: usize) -> Option<usize> {
    let n = p.node(NodeId::from_untyped(i))?;
    if n.kind != NodeKind::Object || !SWITCH_LINES.contains(&n.name.as_str()) {
        return None;
    }
    switch_chain(p, canvas_of(i)).last().map(|(_, f)| *f)
}

/// The flag of the innermost switched canvas holding node `i` when it is an `osc~` or `phasor~` in one (the root
/// canvas included); `None` otherwise. A message-driven one's sample is made by the block loop before the graph
/// (`abi.rs`, the control-driven `osc~` / `phasor~` loops), outside the canvas's gate, so the loop steps its phase
/// only while the flag is on: Pd skips its perform while the canvas is off, and its methods (a float into the left
/// inlet, the phase inlet's `ft1`, `src/d_osc.c:120-123`, `:268-276`) set its fields at once.
pub(super) fn switched_osc(p: &Patch, i: usize) -> Option<usize> {
    let n = p.node(NodeId::from_untyped(i))?;
    if n.kind != NodeKind::Object || !matches!(n.name.as_str(), "osc~" | "phasor~") {
        return None;
    }
    switch_chain(p, canvas_of(i)).last().map(|(_, f)| *f)
}

/// Per switched canvas nested in another switched canvas: (its flag, the flag of the switched canvas right around
/// it), the hidden `sig~` nodes. The block loop's per-sample gates (a `line~`'s step, a delay line's write and reads,
/// `abi.rs` `switch_flag_on`) take a nested canvas's flag as on only while each flag around it is on too.
pub(super) fn nest_gates(p: &Patch) -> Vec<(usize, usize)> {
    p.switched
        .iter()
        .filter_map(|(c, f)| {
            let ch = switch_chain(p, *c);
            let k = ch.len().checked_sub(2)?;
            Some((f.untyped(), ch[k].1))
        })
        .collect()
}

/// The innermost switched sub-patch canvas and its flag of node `i` when it is a `delwrite~` ([`SWITCH_DELWRITES`])
/// inside one, wired or not (an unwired writer still steps its write head only while the canvas is on).
pub(super) fn delwrite_flag(p: &Patch, i: usize) -> Option<(usize, usize)> {
    let n = p.node(NodeId::from_untyped(i))?;
    if n.kind != NodeKind::Object || !SWITCH_DELWRITES.contains(&n.name.as_str()) {
        return None;
    }
    switch_chain(p, canvas_of(i))
        .into_iter()
        .rev()
        .find(|(c, _)| *c != 0)
}

/// The input of the `delwrite~` `i` inside a switched sub-patch canvas, wired into its inlet: a gate of the canvas
/// keyed by the writer holding only the writer's exit ([`SWITCH_DELWRITES`]); in a canvas nested in other switched
/// canvases, each enclosing canvas's such gate holds the next one in, the innermost the writer's input. `None` for
/// every other node.
pub(super) fn delwrite_gate(
    patch: &Patch,
    i: usize,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Option<Signal>, Diag> {
    if switched_of(patch, i, SWITCH_DELWRITES).is_none() {
        return Ok(None);
    }
    let mut specs = Vec::new();
    for (c, flag) in switch_chain(patch, canvas_of(i)) {
        if c != 0 {
            specs.push(gate_spec(
                patch,
                c,
                flag,
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )?);
        }
    }
    let mut s = resolve::resolve_signal_raw(
        patch,
        NodeId::from_untyped(i),
        InletIdx::new(0),
        oscs_order,
        lops_order,
        noises_order,
        srp,
    )?;
    for mut spec in specs.into_iter().rev() {
        spec.exits = vec![(node_key(i), s)];
        s = Signal::Gate(node_key(i), Box::new(spec));
    }
    Ok(Some(s))
}

/// The signal nodes of canvas `c` (and the canvases below it) that feed one of `starts`, the starts included.
fn upstream(p: &Patch, c: usize, starts: &[usize]) -> std::collections::BTreeSet<usize> {
    let mut seen: std::collections::BTreeSet<usize> = starts.iter().copied().collect();
    let mut todo: Vec<usize> = starts.to_vec();
    while let Some(d) = todo.pop() {
        for e in p
            .edges
            .iter()
            .filter(|e| e.dst_node == NodeId::from_untyped(d))
        {
            let s = match p.node(e.src_node) {
                Some(s) => s,
                None => continue,
            };
            let signal = s.name.ends_with('~') || pdparse::is_sig_let(&s.name);
            if signal
                && within(p, canvas_of(s.index.untyped()), c)
                && seen.insert(s.index.untyped())
            {
                todo.push(s.index.untyped());
            }
        }
    }
    seen
}

/// A node of the switched canvas `c` that feeds both the `delwrite~` `w`'s input and another exit of the canvas (an
/// `outlet~`, a signal writer, a `print~`, a `tabwrite~` or another `delwrite~`) and is not a pure value
/// ([`SWITCH_PURE`], [`SWITCH_MATHS`], a signal let): the two gates would step it twice a sample.
fn delwrite_shares(p: &Patch, c: usize, w: usize) -> Option<usize> {
    let others: Vec<usize> = p
        .nodes
        .iter()
        .filter(|n| {
            n.index != NodeId::from_untyped(w) && within(p, canvas_of(n.index.untyped()), c)
        })
        .filter(|n| {
            (n.name == pdparse::SIG_LET_OUT && canvas_of(n.index.untyped()) == c)
                || (n.kind == NodeKind::Object
                    && [
                        SWITCH_SINKS,
                        SWITCH_PRINTS,
                        SWITCH_TABWRITES,
                        SWITCH_DELWRITES,
                    ]
                    .iter()
                    .any(|l| l.contains(&n.name.as_str())))
        })
        .map(|n| n.index.untyped())
        .collect();
    let mine = upstream(p, c, &[w]);
    let theirs = upstream(p, c, &others);
    mine.into_iter().find(|i| {
        *i != w
            && theirs.contains(i)
            && p.node(NodeId::from_untyped(*i))
                .map(|n| {
                    !(pdparse::is_sig_let(&n.name)
                        || SWITCH_PURE.contains(&n.name.as_str())
                        || SWITCH_MATHS.contains(&n.name.as_str()))
                })
                .unwrap_or(false)
    })
}

/// The signal nodes of canvas `c` (and the canvases below it) that feed one of `starts`, the starts included, not
/// going past a C external unit that is not a start: its outputs are read from its vectors, not evaluated.
fn upstream_cut(p: &Patch, c: usize, starts: &[usize]) -> std::collections::BTreeSet<usize> {
    let is_unit = |i: usize| {
        p.node(NodeId::from_untyped(i))
            .is_some_and(|n| super::unit::ext::lowered_class(p, &n.name).is_some())
    };
    let mut seen: std::collections::BTreeSet<usize> = starts.iter().copied().collect();
    let mut todo: Vec<usize> = starts.to_vec();
    while let Some(d) = todo.pop() {
        if is_unit(d) && !starts.contains(&d) {
            continue;
        }
        for e in p
            .edges
            .iter()
            .filter(|e| e.dst_node == NodeId::from_untyped(d))
        {
            let s = match p.node(e.src_node) {
                Some(s) => s,
                None => continue,
            };
            let signal = s.name.ends_with('~') || pdparse::is_sig_let(&s.name);
            if signal
                && within(p, canvas_of(s.index.untyped()), c)
                && seen.insert(s.index.untyped())
            {
                todo.push(s.index.untyped());
            }
        }
    }
    seen
}

/// A node of the switched canvas `c` that feeds both the C external unit `u`'s inputs and another exit of the canvas
/// (an `outlet~`, a signal writer, a `print~`, a signal -> control object, a `tabwrite~`, a `delwrite~` or another
/// external's inputs), other than a signal let or a unit ([`switched_unit`]: the unit's input gate is evaluated in an
/// earlier segment of the tick than the gates reading its outputs).
fn unit_shares(p: &Patch, c: usize, u: usize) -> Option<usize> {
    let unit = |n: &pdparse::Node| super::unit::ext::lowered_class(p, &n.name).is_some();
    let others: Vec<usize> = p
        .nodes
        .iter()
        .filter(|n| {
            n.index != NodeId::from_untyped(u) && within(p, canvas_of(n.index.untyped()), c)
        })
        .filter(|n| {
            (n.name == pdparse::SIG_LET_OUT && canvas_of(n.index.untyped()) == c)
                || (n.kind == NodeKind::Object
                    && (unit(n)
                        || [
                            SWITCH_SINKS,
                            SWITCH_PRINTS,
                            SWITCH_SIGCTLS,
                            SWITCH_TABWRITES,
                            SWITCH_DELWRITES,
                        ]
                        .iter()
                        .any(|l| l.contains(&n.name.as_str()))))
        })
        .map(|n| n.index.untyped())
        .collect();
    let mine = upstream_cut(p, c, &[u]);
    let theirs = upstream_cut(p, c, &others);
    mine.into_iter().find(|i| {
        *i != u
            && theirs.contains(i)
            && p.node(NodeId::from_untyped(*i))
                .map(|n| !(pdparse::is_sig_let(&n.name) || unit(n)))
                .unwrap_or(false)
    })
}

/// Every reader of a delay line whose `delwrite~` is inside a switched sub-patch canvas is inside that canvas: a
/// `delread~`, `vd~` or `delread4~` outside it is refused ([`SWITCH_DELREAD_OUT_REFUSAL`]).
pub(super) fn check_switched_delays(p: &Patch, dp: &super::delay::DelayPlan) -> Result<(), Diag> {
    if p.switched.is_empty() {
        return Ok(());
    }
    let readers = dp
        .readers
        .iter()
        .map(|r| (r.node, r.table))
        .chain(dp.vds.iter().map(|v| (v.node, v.table)));
    for (node, t) in readers {
        let w = match dp.tables.get(t) {
            Some(tb) if tb.bare.is_none() => tb.writer,
            _ => continue,
        };
        if let Some((c, _)) = delwrite_flag(p, w) {
            if !within(p, canvas_of(node), c) {
                let n = p.node(NodeId::from_untyped(node)).expect("delay reader");
                return Err(err(n, SWITCH_DELREAD_OUT_REFUSAL));
            }
        }
    }
    Ok(())
}

/// Per used delay line (`plan_tables`: its index in `DelayPlan::tables`), the flag of the switched canvas holding its
/// `delwrite~` (`DelayRt::gates`): the line writes and reads only while that flag is on; `None` for every other line.
pub(super) fn delay_gates(
    p: &Patch,
    dp: &super::delay::DelayPlan,
    plan_tables: &[usize],
) -> Vec<Option<usize>> {
    if p.switched.is_empty() {
        return Vec::new();
    }
    plan_tables
        .iter()
        .map(|t| match dp.tables.get(*t) {
            Some(tb) if tb.bare.is_none() => delwrite_flag(p, tb.writer).map(|(_, f)| f),
            _ => None,
        })
        .collect()
}

/// Node `i` is inside a switched sub-patch canvas (or a canvas below one).
pub(in crate::lower) fn in_switched_sub(p: &Patch, i: usize) -> bool {
    p.switched
        .keys()
        .any(|c| *c != 0 && within(p, canvas_of(i), *c))
}

fn switched_of(p: &Patch, i: usize, classes: &[&str]) -> Option<(usize, usize)> {
    if p.switched.is_empty() {
        return None;
    }
    let n = p.node(NodeId::from_untyped(i))?;
    if n.kind != NodeKind::Object || !classes.contains(&n.name.as_str()) {
        return None;
    }
    let cf = outer_sub(p, i)?;
    if !p
        .edges
        .iter()
        .any(|e| e.dst_node == NodeId::from_untyped(i) && e.dst_inlet == InletIdx::new(0))
    {
        return None;
    }
    Some(cf)
}

/// The signal writers that the reader `n` reads at its own sample (a `ReadKind` alias or sum element, or the
/// `tabsend~` that runs before a `tabreceive~`), and every writer it reads at all, as `(same-sample, all)`.
fn read_writers(
    patch: &Patch,
    n: &pdparse::Node,
    srp: &SendRecvPlan,
    mtabs: &[(String, u32, u32)],
) -> Result<(Vec<usize>, Vec<usize>), Diag> {
    let cls = n.name.as_str();
    if SWITCH_RECEIVES.contains(&cls) || SWITCH_CATCHES.contains(&cls) {
        return Ok(match srp.reads.get(&n.index.untyped()) {
            Some(ReadKind::Alias(s)) => (vec![*s], vec![*s]),
            Some(ReadKind::Sum2(a, b)) => (vec![*a, *b], vec![*a, *b]),
            Some(ReadKind::Delayed(s)) | Some(ReadKind::Block(s)) => (Vec::new(), vec![*s]),
            Some(ReadKind::Mix(e)) | Some(ReadKind::PdSum(e)) => (
                e.iter().filter(|(_, d)| !d).map(|(s, _)| *s).collect(),
                e.iter().map(|(s, _)| *s).collect(),
            ),
            _ => (Vec::new(), Vec::new()),
        });
    }
    if cls == "tabreceive~" {
        if let Some((_, Some(s), None)) = tabsig::pd_tabrecv(patch, n, mtabs)? {
            let sn = patch.node(NodeId::from_untyped(s)).ok_or_else(|| {
                diag!("`tabsend~` (node {}) is missing", s)
                    .at_node(NodeId::from_untyped(s), "tabsend~")
            })?;
            let first = tabsig::tabsend_runs_first(patch, n, sn)?;
            return Ok((if first { vec![s] } else { Vec::new() }, vec![s]));
        }
    }
    Ok((Vec::new(), Vec::new()))
}

/// Every reader inside the switched sub-patch canvas `c` (its nested canvases included) reads no switched signal
/// writer, other than a `catch~`'s `throw~` of its own canvas ([`own_throw`]): [`SWITCH_READ_REFUSAL`]. Checked before
/// anything of the canvas is resolved, as such a writer of a canvas around the reader resolves through `c`'s gate.
fn check_reads(patch: &Patch, c: usize, srp: &SendRecvPlan) -> Result<(), Diag> {
    let mtabs: &[(String, u32, u32)] = srp
        .ctl
        .as_ref()
        .and_then(|q| q.queue.as_ref())
        .map(|q| q.mtabs.as_slice())
        .unwrap_or(&[]);
    for n in patch
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Object && within(patch, canvas_of(n.index.untyped()), c))
    {
        let (_, all) = read_writers(patch, n, srp, mtabs)?;
        let own = |w: usize| {
            SWITCH_CATCHES.contains(&n.name.as_str()) && own_throw(patch, n.index.untyped(), w)
        };
        if all
            .iter()
            .any(|w| switched_sink(patch, *w).is_some() && !own(*w))
        {
            return Err(err(n, SWITCH_READ_REFUSAL));
        }
    }
    Ok(())
}

/// The gate of the switched canvas `c` (whose hidden `sig~` is `flag`): every signal `outlet~` of `c` with the signal
/// feeding it, and every `inlet~`'s parent signal (evaluated before the branch). A sub-patch canvas adds each signal
/// writer inside it ([`SWITCH_SINKS`]) as an exit keyed by the writer, with, for a writer of [`SWITCH_HOLDS`], the
/// read of its ring as an input (`eval.rs` `eval_gate` takes it for the exit's value while the canvas is off), and,
/// for each receive or table reader inside it, the writer outside the canvas it reads at its own sample as an input:
/// that writer's sources then run whether or not the canvas is on, and only once a sample. Each `print~`,
/// `tabwrite~`, `catch~` and signal -> control object ([`SWITCH_SIGCTLS`]) inside it adds its input as an exit keyed
/// by the box.
#[allow(clippy::too_many_arguments)]
pub(super) fn gate_spec(
    patch: &Patch,
    c: usize,
    flag: usize,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<GateSpec, Diag> {
    if c != 0 {
        check_reads(patch, c, srp)?;
    }
    let flag_sig = flag_signal(patch, c, flag, oscs_order, lops_order, noises_order, srp)?;
    let mut exits = Vec::new();
    let mut inputs = Vec::new();
    for n in patch
        .nodes
        .iter()
        .filter(|n| canvas_of(n.index.untyped()) == c)
    {
        if n.name == pdparse::SIG_LET_OUT {
            let s = resolve::resolve_signal(
                patch,
                n.index,
                InletIdx::new(0),
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )?;
            exits.push((node_key(n.index.untyped()), s));
        } else if n.name == pdparse::SIG_LET_IN
            && patch
                .edges
                .iter()
                .any(|e| e.dst_node == n.index && e.dst_inlet == InletIdx::new(0))
        {
            let s = resolve::resolve_signal(
                patch,
                n.index,
                InletIdx::new(0),
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )?;
            inputs.push(s);
        }
    }
    if c != 0 {
        let mtabs: &[(String, u32, u32)] = srp
            .ctl
            .as_ref()
            .and_then(|q| q.queue.as_ref())
            .map(|q| q.mtabs.as_slice())
            .unwrap_or(&[]);
        for n in patch.nodes.iter().filter(|n| {
            n.kind == NodeKind::Object && within(patch, canvas_of(n.index.untyped()), c)
        }) {
            let cls = n.name.as_str();
            let (now, _) = read_writers(patch, n, srp, mtabs)?;
            // A box of a switched canvas nested in `c`: its exit is the gate of the canvas below `c` on its way, which
            // is so evaluated in this gate's branch, after this canvas's inputs. A holding writer's ring read and a
            // reader's outside writer are inputs of the innermost gate, seeded or evaluated before this branch too
            // (the ring at the sample start, the writer below), so this gate's exit takes the ring while it is off.
            let below = nested_below(patch, c, n.index.untyped());
            if let Some((cc, cf)) = below {
                if switched_sink(patch, n.index.untyped()).is_some()
                    || switched_print(patch, n.index.untyped()).is_some()
                    || switched_sigctl(patch, n.index.untyped()).is_some()
                    || switched_tabwrite(patch, n.index.untyped()).is_some()
                {
                    let inner =
                        gate_spec(patch, cc, cf, oscs_order, lops_order, noises_order, srp)?;
                    exits.push((
                        node_key(n.index.untyped()),
                        Signal::Gate(node_key(n.index.untyped()), Box::new(inner)),
                    ));
                }
                if switched_catch(patch, n.index.untyped()).is_some() {
                    // A nested `catch~`'s bus with this sample's throws is an input of every gate around it (the
                    // throws outside its canvas add whether or not any of them runs), and its bus exit, the value its
                    // ring stores, is the inner gate's: the sum unless every canvas around it is on.
                    inputs.push(resolve::switched_catch_sum(
                        patch,
                        n.index,
                        false,
                        oscs_order,
                        lops_order,
                        noises_order,
                        srp,
                    )?);
                    let key = catch_elem_key(n.index.untyped(), CATCH_BUS_EXIT);
                    let inner =
                        gate_spec(patch, cc, cf, oscs_order, lops_order, noises_order, srp)?;
                    exits.push((key, Signal::Gate(key, Box::new(inner))));
                }
            }
            if below.is_none() && switched_sink(patch, n.index.untyped()).is_some() {
                if SWITCH_HOLDS.contains(&cls) {
                    // Pd's `s~` buffer starts zeroed; a `tabsend~`'s table holds its load-time points.
                    let data: std::rc::Rc<[f32]> = if cls == "tabsend~" {
                        if tabsig::tabsend_in_cells(mtabs, n.index.untyped()) {
                            return Err(err(n, SWITCH_CELLS_REFUSAL));
                        }
                        match tabsig::pd_tabsend(patch, n, mtabs)? {
                            Some(d) => d,
                            // No table name: Pd's `tabsend~` writes nothing.
                            None => continue,
                        }
                    } else {
                        vec![0.0f32; 64].into()
                    };
                    srp.tab_ring(n.index.untyped(), n.index.untyped(), &data);
                    inputs.push(Signal::VarRead(
                        tabrecv_ring_key(n.index.untyped()),
                        srp.block_slot(n.index.untyped()),
                    ));
                }
                let s = resolve::resolve_signal_raw(
                    patch,
                    n.index,
                    InletIdx::new(0),
                    oscs_order,
                    lops_order,
                    noises_order,
                    srp,
                )?;
                exits.push((node_key(n.index.untyped()), s));
            }
            if below.is_none()
                && (switched_print(patch, n.index.untyped()).is_some()
                    || switched_sigctl(patch, n.index.untyped()).is_some())
            {
                let s = super::build::bgm_sc_input(
                    patch,
                    srp,
                    Some(n.index.untyped()),
                    true,
                    oscs_order,
                    lops_order,
                    noises_order,
                )?
                .unwrap_or(Signal::Sig(zero_inlet_key(n.index.untyped()), 0.0));
                exits.push((node_key(n.index.untyped()), s));
            }
            if below.is_none() && switched_catch(patch, n.index.untyped()).is_some() {
                // The bus with this sample's throws (before the branch: the throws outside the canvas add whether or
                // not it runs; one inside adds only in the branch, `resolve::switched_catch_sum`), and the bus exit
                // its ring stores (0.0 inside the branch, that sum outside it).
                inputs.push(resolve::switched_catch_sum(
                    patch,
                    n.index,
                    false,
                    oscs_order,
                    lops_order,
                    noises_order,
                    srp,
                )?);
                exits.push((
                    catch_elem_key(n.index.untyped(), CATCH_BUS_EXIT),
                    Signal::Sig(zero_inlet_key(n.index.untyped()), 0.0),
                ));
            }
            if below.is_none() && switched_tabwrite(patch, n.index.untyped()).is_some() {
                // The signal it records, as `build.rs` resolves a message-driven writer's (none: Pd's scalar, 0).
                let has_sig = patch.edges.iter().any(|e| {
                    e.dst_node == n.index
                        && patch
                            .node(e.src_node)
                            .map(|s| !pdlang_control::control::tabw_ctl_src(s))
                            .unwrap_or(false)
                });
                let s = if has_sig {
                    resolve::resolve_signal(
                        patch,
                        n.index,
                        InletIdx::new(0),
                        oscs_order,
                        lops_order,
                        noises_order,
                        srp,
                    )?
                } else {
                    Signal::Sig(zero_inlet_key(n.index.untyped()), 0.0)
                };
                exits.push((node_key(n.index.untyped()), s));
            }
            for w in now {
                if within(patch, canvas_of(w), c) {
                    continue;
                }
                let s = match patch.node(NodeId::from_untyped(w)) {
                    Some(wn) if wn.name == "tabsend~" => resolve::resolve_tabsend_input(
                        patch,
                        wn,
                        oscs_order,
                        lops_order,
                        noises_order,
                        srp,
                    )?,
                    _ => resolve::resolve_signal(
                        patch,
                        NodeId::from_untyped(w),
                        InletIdx::new(0),
                        oscs_order,
                        lops_order,
                        noises_order,
                        srp,
                    )?,
                };
                inputs.push(s);
            }
        }
    }
    Ok(GateSpec {
        canvas: c,
        flag: flag_sig,
        exits,
        inputs,
    })
}

/// The root canvas's gate: `dac~`'s two channel signals (absent ones stay absent).
#[allow(clippy::too_many_arguments)]
pub(super) fn gate_root(
    patch: &Patch,
    sig_l: Option<Signal>,
    sig_r: Option<Signal>,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<(Option<Signal>, Option<Signal>), Diag> {
    let flag = match patch.switched.get(&0) {
        Some(f) => *f,
        None => return Ok((sig_l, sig_r)),
    };
    let mut spec = gate_spec(
        patch,
        0,
        flag.untyped(),
        oscs_order,
        lops_order,
        noises_order,
        srp,
    )?;
    spec.exits.clear();
    spec.inputs.clear();
    for (j, s) in [&sig_l, &sig_r].into_iter().enumerate() {
        if let Some(s) = s {
            spec.exits.push((root_gate_key(j), s.clone()));
        }
    }
    let wrap = |j: usize, s: Option<Signal>| {
        s.map(|_| Signal::Gate(root_gate_key(j), Box::new(spec.clone())))
    };
    Ok((wrap(0, sig_l), wrap(1, sig_r)))
}

#[cfg(test)]
#[path = "switch_tests.rs"]
mod switch_tests;

#[cfg(test)]
#[path = "switch/blocksafe_tests.rs"]
mod blocksafe_tests;
