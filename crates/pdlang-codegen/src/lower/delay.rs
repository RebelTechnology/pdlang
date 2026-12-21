//! The delay family (`delwrite~` / `delread~` / `delread4~` / `vd~`): tables, readers, `DelayPlan`.

use super::hv_order::HV_TABLE_ORDER;
use super::pdparse;
use super::rt::PdTick;
use super::{
    arg_f32, build_fp_binop_intrinsic, build_libm_fminmax, hv_delay_seq, sendrecv_class, unary_f32,
    Builder, DelOp, FloatValue, IntPredicate, IntValue, Module, Patch, VdInst, HV_SEQ_OTHER_ORDER,
};
use inkwell::values::PointerValue;
use pdlang_front::compat::{
    FasterKernel, GraphRules, Kernels, OrderRules, RefusalText, TableModel,
};
use pdlang_front::diag;
use pdlang_front::diag::{Code, Diag};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;

/// Default compile-time maximum sample rate (Hz) for the delay-line capacity
/// (ctx ABI): native and wasm32. thumbv7em (OWL)
/// uses `DEFAULT_MAX_SR_ARM`. Only patches with `delwrite~` are affected.
pub const DEFAULT_MAX_SR: u32 = 96000;
/// Default compile-time maximum sample rate for thumbv7em-none-eabihf (OWL runs
/// at 48 kHz).
pub const DEFAULT_MAX_SR_ARM: u32 = 48000;
/// Upper bound on one delay table's capacity (floats): 16 Mi samples = 64 MiB.
/// Larger tables are a hard error (and would overflow `pdlang_ctx_size`'s i32).
pub(super) const DELAY_MAX_CAP: u32 = 1 << 24;

/// True when `build.rs` lowers a pd-mode table with `pd_cap_at` / `pd_size_ir` /
/// `pd_head_ir`. While false, `-fcompat=libpd` keeps hvcc's delay rules (no half-on mode).
pub(super) const PD_DELAY_LOWERED: bool = true;

/// One `delwrite~ <name> <ms>` table.
#[derive(Debug, Clone)]
pub(super) struct DelayTable {
    /// The `delwrite~` node index.
    pub(super) writer: usize,
    pub(super) name: String,
    /// The write delay in ms, rounded to f32 (hvcc's `58.6435f` C literal).
    pub(super) wms: f32,
    /// `Some(size)` for a bare `table del-<name> <size>` read only by
    /// vd~ (no delwrite~; `writer` is then the `table` node): hvcc's
    /// `hTable_init(size)` zero buffer, never written, head 0. hvcc mode only.
    pub(super) bare: Option<u32>,
    /// `-fcompat=libpd` and no `vd~` / `delread4~` reads this table: Pd's buffer
    /// (`pd_cn_at` + `PD_RING_EXTRA` samples, `pd_size_ir`) instead of hvcc's. Always false in hvcc mode.
    pub(super) pd: bool,
    /// The block length Pd runs this table's objects at (`sigdelwrite_check`: the vector size of the first object of its
    /// chain, which sets the line's length `c_n`, a `vd~`'s minimum lag and its limit): 64, or `N` for a table in the
    /// canvas of a `block~ N` below one tick (`unit/region.rs` `sub_tick_of_canvas`).
    pub(super) bs: u32,
}

/// What a `delread~` on a pd-mode table (`DelayTable::pd`) needs at init.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct PdRead {
    /// The creation-argument delay in ms (f32, as Pd's `t_float`); 0 when the argument is missing.
    #[allow(dead_code)] // read by `pd_head_ir`
    pub(super) ms: f32,
    /// Pd's DSP chain runs the table's `delwrite~` before this reader (`zerodel` 0, minimum delay 0);
    /// false: after it (`zerodel` = `bs`, minimum delay `bs`). `pd_writer_first`.
    pub(super) writer_first: bool,
    /// The block length Pd runs the reader at, its `x_n` (`DelayTable::bs`: 64, or `N` in a canvas below one tick).
    pub(super) bs: u32,
    /// The run-time queue drives the delay-time inlet ([`pdlang_control::control::q_delread_target`]): a float
    /// re-seeks the reader at the next tick start ([`pd_delread_apply`]).
    pub(super) queued: bool,
}

/// One `delread~ <name> <ms>`.
#[derive(Debug, Clone)]
pub(super) struct DelayReader {
    pub(super) node: usize,
    /// Index into `DelayPlan::tables`.
    pub(super) table: usize,
    /// The read delay in ms, rounded to f32.
    pub(super) rms: f32,
    /// hvcc schedules this `__tabread~f` BEFORE its table's `__tabwrite~f` in
    /// the sample (the reader lies in the writer's input chain: feedback).
    pub(super) read_first: bool,
    /// `Some` iff the table is a pd-mode table (`DelayTable::pd`); then `rms` is unused.
    pub(super) pd: Option<PdRead>,
    /// hvcc mode: the run-time queue drives the delay-time inlet ([`pdlang_control::control::q_delread_target`]):
    /// a message re-seeks the reader at its own sample ([`hv_delread_apply`]); `rms` is the delay until then.
    pub(super) hv_queued: bool,
}

/// Fixed-delay `delwrite~` / `delread~` plan (`docs/DESIGN-delay.md`),
/// built once per patch. hvcc's four `__delay` timers form a STATIC schedule
/// (design §2): per table a ring buffer of `size` samples and a write head `w`
/// (reset at k·size), per reader a read head `r` starting at `size - trunc(D)`
/// (reset each time it reaches `size`), all computed at init from sr. So there
/// is NO runtime scheduler: `pdlang_init` computes size and the read heads with
/// hvcc's exact float32 op chain and the per-sample body advances wrapping heads.
///
/// Signal order (the only thing that matters when `trunc(D) mod size == 0`, i.e.
/// the read head equals the write head): hvcc's `order_signal_objects` puts
/// every `__tabwrite~f` (a leaf) with its not-yet-ordered input chain before the
/// readers that are not in that chain. Measured in hvcc's GENERATED `process()`
/// (`harness/testdata/delay/`): write-then-read for the
/// verbatim patch, for a `delread~` placed BEFORE the `delwrite~` in file order,
/// for two readers, and read-then-write when the reader feeds its own writer
/// (feedback). Shapes whose order was NOT verified are hard errors: a reader in
/// the input chain of ANOTHER table's writer (cascaded delays; `build`
/// retries that in hvcc's per-graph order). Signal `s~` / `r~` / `throw~` / `catch~` in the
/// same patch (`SendRecvPlan`): hvcc puts the var objects after every kept graph in
/// the root dict, so the delay-line writes run before every var write and
/// a read of a table outside its own writer's chain runs after that write whichever var leaf
/// reaches it; only the var reads' own order needs `HvGraphs::var_reach`.
#[derive(Debug, Default)]
pub(super) struct DelayPlan {
    pub(super) tables: Vec<DelayTable>,
    /// Every `delread~` node, file order.
    pub(super) readers: Vec<DelayReader>,
    /// Indices into `readers` of the readers the graph walk reached, in
    /// first-encounter order (state is allocated only for these).
    pub(super) used: std::cell::RefCell<Vec<usize>>,
    /// Every `vd~` / `delread4~` node, file order.
    pub(super) vds: Vec<VdReader>,
    /// Indices into `vds` of the reached vd~ that read a `delwrite~` table, in
    /// first-encounter order.
    pub(super) used_vd: std::cell::RefCell<Vec<usize>>,
    /// `Some` iff a delay-line object sits inside a signal sub-patch: every
    /// read and write in hvcc's per-graph signal order (`hv_delay_seq`); the emission then runs
    /// them in this order instead of the historical read-first / writes / read-after phases.
    pub(super) hv_seq: Option<Vec<DelOp>>,
    /// The pd modes: the `delread~` / `vd~` / `delread4~` nodes of a line no `delwrite~` writes. Pd's
    /// `dsp` method finds no delay line and adds a zero vector (d_delay.c:299-300, 422-423): each reads 0.
    pub(super) zero_reads: Vec<usize>,
    /// The pd modes: one `missing-delwrite` warning per `zero_reads` reader of a named line, raised once the plan is
    /// built.
    nowriter: Vec<pdlang_control::control::warn::Warning>,
}

/// One `vd~ <name>` / `delread4~ <name>`.
#[derive(Debug, Clone)]
pub(super) struct VdReader {
    pub(super) node: usize,
    /// Index into `DelayPlan::tables` (a `delwrite~` table, or a bare
    /// `table del-<name> <size>` — hvcc's verbatim `test-vd.pd` — which is
    /// never written, so every read is 0 and hvcc's output is +0.0).
    pub(super) table: usize,
    /// `Some` iff the table is a pd-mode table (`DelayTable::pd`): Pd's `sigvd_perform`.
    pub(super) pd: Option<PdVd>,
}

/// What a pd-mode `vd~` / `delread4~` needs (`sigvd_perform`, d_delay.c:342-391).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct PdVd {
    /// Pd's DSP chain runs the table's `delwrite~` before this reader (`x_zerodel` 0); false: after it
    /// (`x_zerodel` = the block size, 64). `pd_writer_first`.
    pub(super) writer_first: bool,
    /// pdlang's per-sample body has already stored this sample's `delwrite~` input when it evaluates this reader.
    pub(super) written: bool,
    /// The pdlang-mode deviation `vd-float`: the interpolation's `1.-frac` term and
    /// everything after it in binary32 instead of Pd's double (`pd_vd_ir`). In libpd mode only under
    /// `-fprecision=single`.
    pub(super) float: bool,
}

/// `-fprecision=single` in a pd mode ([`crate::compile::lowering_precision`]): the delay and table kernels compute
/// in binary32 where Pd computes in double (docs/DESIGN-inexact.md section 5.2).
pub(super) fn single_precision() -> bool {
    crate::compile::lowering_precision() == crate::compile::Precision::Single
}

/// Pd's `x_sr = sp[0]->s_sr * 0.001` (d_delay.c:277, 397: a double product rounded to `t_float`), from `srf`, the
/// f32 sample rate. `names`: the IR names of the widened rate, its product and the result.
///
/// The same double product under `-fprecision=single`: it is what Pd built with 32-bit floats computes
/// (`(float)((double) sr * 0.001)`, 48 at 48 kHz, where the float product `sr * 0.001f` is 48.0000038), and both
/// callers (`build.rs`'s vd~ `pd_srv`, [`pd_head_ir`]) emit it on the init side (`pdlang_init`, or
/// `pdlang_render`'s prologue), once per init: docs/DESIGN-inexact.md section 5.2's third kind. `pdlang_process`
/// only loads the result.
pub(super) fn pd_srms_ir<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    srf: FloatValue<'ctx>,
    names: [&str; 3],
) -> FloatValue<'ctx> {
    let f64t = f32t.get_context().f64_type();
    let sr64 = builder.build_float_ext(srf, f64t, names[0]).unwrap();
    let srms64 = builder
        .build_float_mul(sr64, f64t.const_float(0.001), names[1])
        .unwrap();
    builder.build_float_trunc(srms64, f32t, names[2]).unwrap()
}

/// The single `<name>` arg of a `vd~` / `delread4~` (hard errors for every
/// unverified form, as `delay_args`).
pub(super) fn vd_name(n: &pdparse::Node) -> Result<String, Diag> {
    // hvcc's libs/pd/vd~.pd / delread4~.pd read only `$1` (`@hv_arg $1 table string "" true`,
    // in hvcc): a creation arg after the name is unused by hvcc, so it is ignored here too
    // (FascinationMachine's pingpong2vd~.pd: `vd~ $0-ping 100`). The name's own checks are unchanged.
    let args = match n.args.as_slice() {
        [first, _, ..] => std::slice::from_ref(first),
        a => a,
    };
    match args {
        [pdparse::Arg::Sym(s)] if s.contains('$') => {
            Err(diag!(
            "{} (node {}) table name `{}` contains `$`: dollar-argument names are not supported",
            n.name, n.index, s
        )
            .at_node(n.index, &n.name)
            .code(Code::DelayLine))
        }
        [pdparse::Arg::Sym(s)] => Ok(s.clone()),
        [pdparse::Arg::Num(x)] => Err(diag!(
            "{} (node {}) has a numeric table name `{}`: not supported (unverified)",
            n.name,
            n.index,
            x
        )
        .at_node(n.index, &n.name)),
        [] => Err(diag!(
            "{} (node {}) has no table name: `{} <name>` is required",
            n.name,
            n.index,
            n.name
        )
        .at_node(n.index, &n.name)
        .code(Code::NoTableName)),
        _ => Err(diag!(
            "{} (node {}) takes exactly one arg (<name>), got {}",
            n.name,
            n.index,
            n.args.len()
        )
        .at_node(n.index, &n.name)),
    }
}

/// The `(name, ms)` creation args of a `delwrite~` / `delread~` (hard errors for
/// every unverified form: missing / non-numeric / non-positive ms, `$` names,
/// numeric names, extra args).
pub(super) fn delay_args(n: &pdparse::Node) -> Result<(String, f32), Diag> {
    let name = match n.args.first() {
        Some(pdparse::Arg::Sym(s)) if s.contains('$') => {
            return Err(diag!(
                "{} (node {}) table name `{}` contains `$`: dollar-argument names are not \
                 supported",
                n.name,
                n.index,
                s
            )
            .at_node(n.index, &n.name)
            .code(Code::DelayLine))
        }
        Some(pdparse::Arg::Sym(s)) => s.clone(),
        Some(pdparse::Arg::Num(x)) => {
            return Err(diag!(
                "{} (node {}) has a numeric table name `{}`: not supported (unverified)",
                n.name,
                n.index,
                x
            )
            .at_node(n.index, &n.name))
        }
        None => {
            return Err(diag!(
                "{} (node {}) has no table name: `{} <name> <ms>` is required",
                n.name,
                n.index,
                n.name
            )
            .at_node(n.index, &n.name)
            .code(Code::NoTableName))
        }
    };
    let ms = match n.args.get(1) {
        Some(pdparse::Arg::Num(x)) => *x,
        Some(pdparse::Arg::Sym(s)) => {
            return Err(diag!(
                "{} (node {}) delay time `{}` is not a number",
                n.name,
                n.index,
                s
            )
            .at_node(n.index, &n.name)
            .code(Code::DelayLine))
        }
        None => {
            return Err(diag!(
                "{} (node {}) has no delay time: `{} <name> <ms>` is required (hvcc's \
                 defaults are not verified)",
                n.name,
                n.index,
                n.name
            )
            .at_node(n.index, &n.name)
            .code(Code::DelayLine))
        }
    };
    if n.args.len() > 2 {
        return Err(diag!(
            "{} (node {}) takes exactly two args (<name> <ms>), got {}",
            n.name,
            n.index,
            n.args.len()
        )
        .at_node(n.index, &n.name)
        .code(Code::DelayLine));
    }
    let ms32 = arg_f32(ms);
    if ms32.is_nan() || ms32 <= 0.0 || ms32.is_infinite() {
        return Err(diag!(
            "{} (node {}) delay time {} ms must be a positive finite number (unverified \
             otherwise)",
            n.name,
            n.index,
            ms
        )
        .at_node(n.index, &n.name)
        .code(Code::DelayLine));
    }
    Ok((name, ms32))
}

/// The `(name, ms)` of a `delwrite~` in the pd modes. Pd's `delwrite~ <sym> <float> <float>` (`A_DEFSYM, A_DEFFLOAT,
/// A_DEFFLOAT`, d_delay.c:195-197): a missing delay time is 0, and `sigdelwrite_update` (d_delay.c:39-44) makes a
/// line shorter than one sample (0 or negative ms) one sample long, which `pd_cn_bs` applies to the `ms` returned
/// here. A name 0 is Pd's empty symbol (`pd_typedmess`, src/m_class.c:1136-1142), and `sigdelwrite_new` names a line
/// of the empty name `delwrite~` (d_delay.c:93). A non-finite delay time is refused; another numeric name, a symbol
/// delay time and extra args keep `delay_args`'s checks.
pub(super) fn delwrite_args_pd(n: &pdparse::Node) -> Result<(String, f32), Diag> {
    let name = match n.args.first() {
        Some(pdparse::Arg::Sym(s)) if !s.contains('$') => s.clone(),
        Some(pdparse::Arg::Num(x)) if *x == 0.0 => "delwrite~".to_string(),
        _ => return delay_args(n),
    };
    let ms = match n.args.get(1) {
        None => 0.0f32,
        Some(pdparse::Arg::Num(x)) if n.args.len() == 2 => arg_f32(*x),
        _ => return delay_args(n),
    };
    if !ms.is_finite() {
        return Err(diag!(
            "{} (node {}) delay time {} ms is not finite",
            n.name,
            n.index,
            ms
        )
        .at_node(n.index, &n.name)
        .code(Code::BadArgument));
    }
    Ok((name, ms))
}

/// The pd modes: the refusal of a delay-line box (`delwrite~`, or a reader if `reader`: `delread~` / `vd~` /
/// `delread4~`) whose name is a number. Pd's object maker reads the name slot (`A_DEFSYM`) by `pd_typedmess`
/// (src/m_class.c:1127-1146): a nonzero number there is `badarg`, Pd posts `bad arguments for message '<class>' to
/// object 'objectmaker'` and does not create the box. A 0 is the empty symbol: a `delwrite~` of it is named
/// `delwrite~` ([`delwrite_args_pd`]); a reader of it finds no delay line, so its `dsp` method leaves it outputting
/// zeros, with no post (d_delay.c:299-300, 422-423): [`pd_empty_name`], a zero read ([`DelayPlan::zero_reads`]).
/// hvcc mode keeps `delay_args` / `vd_name`'s refusal.
fn pd_numeric_name(patch: &Patch, n: &pdparse::Node) -> Result<(), Diag> {
    if !pd_tables(patch) {
        return Ok(());
    }
    match n.args.first() {
        Some(pdparse::Arg::Num(x)) if *x != 0.0 => Err(diag!(
            "{} (node {}) has a numeric table name `{}`: vanilla Pd does not create the object (bad arguments: \
             its name argument is a symbol, src/m_class.c `pd_typedmess`)",
            n.name, n.index, x
        ).at_node(n.index, &n.name)
        .code(Code::BadArgument)),
        _ => Ok(()),
    }
}

/// The pd modes' delay lines: every table is Pd's line.
fn pd_tables(patch: &Patch) -> bool {
    PD_DELAY_LOWERED && patch.compat.rules().table_model() == TableModel::Pd
}

/// The pd modes: a delay reader whose name is the number 0, Pd's empty symbol, which no `delwrite~` names
/// ([`pd_numeric_name`]).
fn pd_empty_name(patch: &Patch, n: &pdparse::Node) -> bool {
    pd_tables(patch) && matches!(n.args.first(), Some(pdparse::Arg::Num(x)) if *x == 0.0)
}

/// The `missing-delwrite` warning of delay reader `n` of the line `name` no `delwrite~` writes, naming the error Pd
/// posts when it builds the DSP chain (`delread~` for a `delread~`, `delread4~` for a `vd~` / `delread4~`, its class).
fn nowriter_warning(n: &pdparse::Node, name: &str) -> pdlang_control::control::warn::Warning {
    let pd_class = if n.name == "delread~" {
        "delread~"
    } else {
        "delread4~"
    };
    pdlang_control::control::warn::Warning::new(
        pdlang_control::control::warn::MISSING_DELWRITE,
        Some(n.index),
        format!(
            "`{}` (node {}): no `delwrite~` writes `{}`, so it outputs zeros, as in Pd (Pd posts `{}: {}: no such \
             delwrite~`)",
            n.name, n.index, name, pd_class, name
        ),
    )
    .about(&n.name)
}

/// The `(name, ms)` of a `delread~` on a pd-mode table. Pd's `delread~ <sym> <float>`
/// (`A_DEFSYM, A_DEFFLOAT`, d_delay.c): a missing delay is 0, and every finite delay is accepted (0, negative and
/// longer than the line clamp, `pd_delay_samples`). The name checks are `delay_args`'s.
pub(super) fn delread_args_pd(n: &pdparse::Node) -> Result<(String, f32), Diag> {
    let ms = match n.args.get(1) {
        None => 0.0f32,
        Some(pdparse::Arg::Num(x)) => arg_f32(*x),
        Some(pdparse::Arg::Sym(s)) => {
            return Err(diag!(
                "{} (node {}) delay time `{}` is not a number",
                n.name,
                n.index,
                s
            )
            .at_node(n.index, &n.name)
            .code(Code::DelayLine))
        }
    };
    if n.args.len() > 2 {
        return Err(diag!(
            "{} (node {}) takes at most two args (<name> <ms>), got {}",
            n.name,
            n.index,
            n.args.len()
        )
        .at_node(n.index, &n.name)
        .code(Code::DelayLine));
    }
    if !ms.is_finite() {
        return Err(diag!(
            "{} (node {}) delay time {} ms is not finite",
            n.name,
            n.index,
            ms
        )
        .at_node(n.index, &n.name)
        .code(Code::BadArgument));
    }
    // the name: `delay_args` on the name alone (its own error texts), with a stand-in delay.
    let mut probe = n.clone();
    probe.args.truncate(1);
    probe.args.push(pdparse::Arg::Num(1.0));
    let (name, _) = delay_args(&probe)?;
    Ok((name, ms))
}

/// Does Pd's DSP chain run `delwrite~` node `writer` before the delay reader (`delread~` / `vd~` / `delread4~`) node
/// `reader`? That decides `x_zerodel` (d_delay.c:284-285, 407-408: 0 when the writer's `dsp` method already ran in
/// this DSP sort -- `ugen_getsortno()` is ONE counter per DSP rebuild, d_ugen.c:704 -- else the block size).
///
/// Pd's sort (d_ugen.c `ugen_done_graph` / `ugen_doit`, `canvas_dodsp` g_canvas.c:1416-1456): per canvas, every
/// object with a `dsp` method -- `~` objects, `inlet~` / `outlet~` and every sub-canvas or abstraction box -- is
/// prepended to the canvas's list in creation order, so the list runs from the LAST created; each one with no
/// connected signal inlet (a source; inside a sub-canvas an `inlet~` is one) starts a depth-first walk that
/// schedules an object when its last signal connection in is walked; an outlet's connections are walked newest
/// first (`ugen_connect` prepends). A box's `dsp` (`canvas_dsp`) sorts and runs its canvas's own list at the
/// point the box is scheduled, so a canvas's chain is contiguous and the relative order of two objects in ONE
/// canvas is decided by that canvas's own sort alone, with each child box as one object whose signal inlets /
/// outlets are its `inlet~` / `outlet~`.
///
/// Any canvas tree is modelled (the S5
/// flattening's `Patch::canvases`): reader and writer in one canvas at any depth, and in different canvases through
/// the sort of their lowest common canvas (the objects of it that hold them). Refused with their cause: an unknown
/// canvas tree, a signal edge from a class pdlang does not know as signal-only, and a DSP loop. A child box's outlets
/// are walked in outlet order (`Patch::outlet_ranks`); only for a box whose outlet numbers are not known is every
/// order of them tried, and the answer must be the same. An `inlet~` the parent does not feed is dropped by the S5
/// flattening with its inner connections, while Pd keeps it as a source: inside such a sub-canvas the model can
/// differ from Pd (not measured).
pub(super) fn pd_writer_first(patch: &Patch, writer: usize, reader: usize) -> Result<bool, Diag> {
    use std::collections::HashMap;
    let name_of = |i: usize| {
        patch
            .node(NodeId::from_untyped(i))
            .map(|n| n.name.as_str())
            .unwrap_or("")
    };
    let rname = match name_of(reader) {
        "" => "delread~",
        s => s,
    };
    let moved = pd_moved_vars(patch);
    let canvas = |i: usize| moved.get(&i).copied().unwrap_or(i / pdparse::SUB_BASE);
    // The canvas path of a node up to the root; reader and writer are ordered by the sort of their lowest common
    // canvas `c` (each canvas's chain is contiguous in its parent's), comparing the objects of `c` that hold them.
    let path = |i: usize| -> Option<Vec<usize>> {
        let mut v = vec![canvas(i)];
        while *v.last().expect("non-empty") != 0 {
            let k = *v.last().expect("non-empty");
            v.push(patch.canvases.get(&k)?.0);
        }
        Some(v)
    };
    let c = match (path(writer), path(reader)) {
        (Some(pw), Some(pr)) => *pw.iter().find(|k| pr.contains(k)).expect("the root"),
        _ => {
            return Err(diag!(
                "{} (node {}): under -fcompat=libpd or pdlang its delay follows Pd's DSP sort order; the canvas tree of \
                 delwrite~ (node {}) and this reader is not known",
                rname, reader, writer
            ).at_node(NodeId::from_untyped(reader), rname))
        }
    };
    // The object of canvas `c` that node `i` is, or whose sub-canvas (at any depth) holds it.
    let rep = |i: usize| -> Option<usize> {
        let (mut k, mut node) = (canvas(i), i);
        loop {
            if k == c {
                return Some(node);
            }
            if k == 0 {
                return None;
            }
            let (p, ord) = *patch.canvases.get(&k)?;
            node = p * pdparse::SUB_BASE + ord;
            k = p;
        }
    };
    // The canvas's DSP connections: (from, outlet group, to). A group is an outlet of a plain object (its number)
    // or of a child box (the box's `outlet~` node, whose rank pdlang does not know).
    let mut edges: Vec<(usize, (usize, usize), usize)> = Vec::new();
    // The `sig~ 0` pdlang puts in front of a message-driven `tabosc4~` frequency inlet
    // (eval/tabsig.rs `tabosc_scalar_inlets`) is no Pd object: Pd's `tabosc4~` holds the float as its scalar, so it
    // is a source of the sort at its own place. Its edge is dropped and it is no object here.
    let scalar = super::eval::tabsig::tabosc_scalar_sigs(patch);
    for e in &patch.edges {
        if scalar.contains(&e.src_node.untyped()) || scalar.contains(&e.dst_node.untyped()) {
            continue;
        }
        let s = name_of(e.src_node.untyped());
        let let_src = pdparse::is_sig_let(s);
        if !let_src && (!s.ends_with('~') || ctl_outlet(s, e.src_outlet)) {
            continue; // a control outlet: not a DSP connection
        }
        if name_of(e.dst_node.untyped()) == "delread~" {
            continue; // Pd drops it at load (delread~ has no signal inlet)
        }
        let (a, b) = match (rep(e.src_node.untyped()), rep(e.dst_node.untyped())) {
            (Some(a), Some(b)) if a != b => (a, b),
            _ => continue,
        };
        // `adc~` is a DSP object with no signal inlet (d_dac.c `adc_new`), so it
        // is a source of its canvas's sort in creation order like any `~` object; every outlet is a signal.
        if !let_src && !pd_order_src(patch, s) {
            return Err(diag!(
                "{} (node {}): under -fcompat=libpd or pdlang its minimum delay follows Pd's DSP sort order; the \
                 connection from {} (node {}) into node {} is not modelled",
                rname, reader, s, e.src_node, e.dst_node
            ).at_node(NodeId::from_untyped(reader), rname));
        }
        let grp = if a == e.src_node.untyped() {
            (e.src_outlet.index(), usize::MAX)
        } else {
            (usize::MAX, e.src_node.untyped())
        };
        edges.push((a, grp, b));
    }
    // The canvas's `dsp` objects, newest first (Pd's list order).
    let mut objs: Vec<usize> = patch
        .nodes
        .iter()
        .filter(|n| {
            canvas(n.index.untyped()) == c
                && n.kind == pdparse::NodeKind::Object
                && (n.name.ends_with('~') || pdparse::is_sig_let(&n.name))
                && !scalar.contains(&n.index.untyped())
        })
        .map(|n| n.index.untyped())
        .chain(
            patch
                .canvases
                .values()
                .filter(|(p, _)| *p == c)
                .map(|(p, o)| p * pdparse::SUB_BASE + o),
        )
        .chain(edges.iter().flat_map(|(a, _, b)| [*a, *b]))
        .collect();
    objs.sort_unstable();
    objs.dedup();
    objs.reverse();
    // Per object, its outlet groups in walk order; a box's groups take every order in turn.
    let mut groups: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
    for (a, g, _) in &edges {
        let v = groups.entry(*a).or_default();
        if !v.contains(g) {
            v.push(*g);
        }
    }
    for v in groups.values_mut() {
        v.sort_unstable();
    }
    // A box whose outlets all have their outlet number is walked in that order; the others take every order.
    for v in groups.values_mut() {
        if v.len() > 1 && v.iter().any(|x| x.0 == usize::MAX) {
            let _ = rank_box_groups(&patch.outlet_ranks, v);
        }
    }
    let boxes: Vec<usize> = {
        let mut b: Vec<usize> = groups
            .iter()
            .filter(|(_, g)| {
                g.len() > 1
                    && g.iter().any(|x| x.0 == usize::MAX)
                    && g.iter().any(|x| {
                        x.0 != usize::MAX
                            || !patch.outlet_ranks.contains_key(&NodeId::from_untyped(x.1))
                    })
            })
            .map(|(a, _)| *a)
            .collect();
        b.sort_unstable();
        b
    };
    let perms = |n: usize| -> Vec<Vec<usize>> {
        let mut out: Vec<Vec<usize>> = vec![Vec::new()];
        for k in 0..n {
            let mut next = Vec::new();
            for p in &out {
                for pos in 0..=k {
                    let mut q = p.clone();
                    q.insert(pos, k);
                    next.push(q);
                }
            }
            out = next;
        }
        out
    };
    let mut total: usize = 1;
    for b in &boxes {
        total = total.saturating_mul((1..=groups[b].len()).product());
    }
    if total > 720 {
        return Err(diag!(
            "{} (node {}): under -fcompat=libpd or pdlang its delay follows Pd's DSP sort order, which depends here on the \
             order of the signal outlets of {} sub-patch boxes; too many orders to check",
            rname,
            reader,
            boxes.len()
        ).at_node(NodeId::from_untyped(reader), rname));
    }
    let box_perms: Vec<Vec<Vec<usize>>> = boxes.iter().map(|b| perms(groups[b].len())).collect();
    let mut answer: Option<bool> = None;
    let mut choice: Vec<usize> = vec![0; boxes.len()];
    loop {
        let mut g2 = groups.clone();
        for (bi, b) in boxes.iter().enumerate() {
            let orig = &groups[b];
            g2.insert(
                *b,
                box_perms[bi][choice[bi]].iter().map(|&k| orig[k]).collect(),
            );
        }
        let order = pd_canvas_sort(&objs, &edges, &g2);
        let pos = |x: Option<usize>| x.and_then(|x| order.iter().position(|o| *o == x));
        let wf = match (pos(rep(writer)), pos(rep(reader))) {
            (Some(w), Some(r)) => w < r,
            (None, _) => {
                return Err(diag!(
                    "delwrite~ (node {}) is in a signal loop: Pd does not schedule it (DSP loop)",
                    writer
                )
                .at_node(NodeId::from_untyped(writer), "delwrite~"))
            }
            (_, None) => {
                return Err(diag!(
                    "{} (node {}) is in a signal loop: Pd does not schedule it (DSP loop)",
                    rname,
                    reader
                )
                .at_node(NodeId::from_untyped(reader), rname))
            }
        };
        match answer {
            None => answer = Some(wf),
            Some(a) if a != wf => {
                return Err(diag!(
                    "{} (node {}): under -fcompat=libpd or pdlang its delay follows Pd's DSP sort order, which depends here on \
                     the order of a sub-patch box's signal outlets; pdlang does not know their order",
                    rname, reader
                ).at_node(NodeId::from_untyped(reader), rname))
            }
            _ => {}
        }
        // the next combination of box outlet orders
        let mut i = 0;
        loop {
            if i == boxes.len() {
                return Ok(answer.expect("one order at least"));
            }
            choice[i] += 1;
            if choice[i] < box_perms[i].len() {
                break;
            }
            choice[i] = 0;
            i += 1;
        }
    }
}

/// One canvas's DSP sort (`ugen_done_graph`): `objs` newest first, `edges` (from, outlet group, to) in connection
/// order, `groups` each object's outlet groups in walk order. Returns the scheduled objects in chain order (an object
/// in a DSP loop is left out).
fn pd_canvas_sort(
    objs: &[usize],
    edges: &[(usize, (usize, usize), usize)],
    groups: &std::collections::HashMap<usize, Vec<(usize, usize)>>,
) -> Vec<usize> {
    pd_canvas_walk(objs, edges, groups).0
}

/// [`pd_canvas_sort`], also returning the index in `edges` of each connection in the order `ugen_doit` walks it
/// (each walked connection adds into its destination inlet's signal, d_ugen.c ~1003-1030): when an object is
/// scheduled its outlet groups are walked in order, each group's connections newest first, and a destination whose
/// last connection in is walked is scheduled at once, its own connections walked before the next one of its source.
fn pd_canvas_walk(
    objs: &[usize],
    edges: &[(usize, (usize, usize), usize)],
    groups: &std::collections::HashMap<usize, Vec<(usize, usize)>>,
) -> (Vec<usize>, Vec<usize>) {
    use std::collections::{HashMap, HashSet};
    let mut nin: HashMap<usize, usize> = HashMap::new();
    for (_, _, b) in edges {
        *nin.entry(*b).or_insert(0) += 1;
    }
    // each (object, outlet group)'s connections `(index in edges, destination)`, newest first
    type Group = (usize, (usize, usize));
    let mut conns: HashMap<Group, Vec<(usize, usize)>> = HashMap::new();
    for (i, e) in edges.iter().enumerate().rev() {
        conns.entry((e.0, e.1)).or_default().push((i, e.2));
    }
    let none: &[(usize, usize)] = &[];
    let mut done: HashSet<usize> = HashSet::new();
    let mut order: Vec<usize> = Vec::new();
    let mut walked: Vec<usize> = Vec::new();
    // The depth-first walk on an explicit stack (a chain of thousands of objects would overflow the call stack): each
    // entry is a scheduled object, the next of its outlet groups to walk, and the connections of the group it walks
    // with the next one's position. An object is scheduled (pushed) when its last connection in is walked, and its
    // groups are walked before the walk goes on with the next connection of the object that scheduled it.
    struct At<'a> {
        x: usize,
        group: usize,
        conns: &'a [(usize, usize)],
        next: usize,
    }
    for &u in objs {
        if done.contains(&u) || nin.get(&u).copied().unwrap_or(0) != 0 {
            continue;
        }
        done.insert(u);
        order.push(u);
        let mut stack = vec![At {
            x: u,
            group: 0,
            conns: none,
            next: 0,
        }];
        while let Some(top) = stack.last_mut() {
            if let Some(&(i, d)) = top.conns.get(top.next) {
                top.next += 1;
                walked.push(i);
                let c = nin.get_mut(&d).expect("counted");
                *c -= 1;
                if *c == 0 && done.insert(d) {
                    order.push(d);
                    stack.push(At {
                        x: d,
                        group: 0,
                        conns: none,
                        next: 0,
                    });
                }
                continue;
            }
            match groups.get(&top.x).and_then(|gs| gs.get(top.group)) {
                Some(g) => {
                    top.conns = conns.get(&(top.x, *g)).map_or(none, Vec::as_slice);
                    top.next = 0;
                    top.group += 1;
                }
                None => {
                    stack.pop();
                }
            }
        }
    }
    (order, walked)
}

/// Pd's "DSP loop detected" (`src/d_ugen.c:1307-1313`): a true signal loop, run over the whole resolved graph (the
/// canvases' signal lets are nodes of it, so a loop through a sub-patch box is one), before the resolver walks the
/// edges (a loop would recurse without end) and in every mode. The sort is [`pd_canvas_sort`]'s: it leaves out every
/// object a loop keeps from being scheduled, with the objects downstream of it. A feedback through `delwrite~` /
/// `delread~` or `s~` / `r~` / `throw~` / `catch~` has no signal edge between the two halves, so it is no loop.
/// The refusal names the block unit when one is unscheduled, else a member of a loop.
pub(super) fn signal_loop_check(patch: &Patch) -> Result<(), Diag> {
    use std::collections::{HashMap, HashSet};
    let name_of = |i: usize| {
        patch
            .node(NodeId::from_untyped(i))
            .map(|n| n.name.as_str())
            .unwrap_or("")
    };
    let scalar = super::eval::tabsig::tabosc_scalar_sigs(patch);
    let mut edges: Vec<(usize, (usize, usize), usize)> = Vec::new();
    for e in &patch.edges {
        if scalar.contains(&e.src_node.untyped()) || scalar.contains(&e.dst_node.untyped()) {
            continue;
        }
        if !pd_dsp_edge(patch, e) {
            continue;
        }
        edges.push((
            e.src_node.untyped(),
            (e.src_outlet.index(), usize::MAX),
            e.dst_node.untyped(),
        ));
    }
    let mut objs: Vec<usize> = edges.iter().flat_map(|(a, _, b)| [*a, *b]).collect();
    objs.sort_unstable();
    objs.dedup();
    objs.reverse();
    let mut groups: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
    for (a, g, _) in &edges {
        let v = groups.entry(*a).or_default();
        if !v.contains(g) {
            v.push(*g);
        }
    }
    for v in groups.values_mut() {
        v.sort_unstable();
    }
    let scheduled: HashSet<usize> = pd_canvas_sort(&objs, &edges, &groups).into_iter().collect();
    let mut left: Vec<usize> = objs
        .iter()
        .copied()
        .filter(|o| !scheduled.contains(o))
        .collect();
    if left.is_empty() {
        return Ok(());
    }
    left.sort_unstable();
    // An object on a loop reaches itself along the signal edges.
    let on_loop = |x: usize| {
        let mut seen: HashSet<usize> = HashSet::new();
        let mut stack = vec![x];
        while let Some(n) = stack.pop() {
            for (_, _, d) in edges.iter().filter(|e| e.0 == n) {
                if *d == x {
                    return true;
                }
                if seen.insert(*d) {
                    stack.push(*d);
                }
            }
        }
        false
    };
    let pick = left
        .iter()
        .copied()
        .find(|o| super::unit::unit_class(patch, name_of(*o)).is_some())
        .or_else(|| left.iter().copied().find(|o| on_loop(*o)))
        .unwrap_or(left[0]);
    Err(diag!(
        "{} (node {}) is in a signal loop: Pd does not schedule it (DSP loop)",
        name_of(pick),
        pick
    )
    .at_node(NodeId::from_untyped(pick), name_of(pick)))
}

/// A class whose outlets [`pd_dsp_order`] knows as signal-only: pdlang's signal-only classes, `adc~` and the pd-mode
/// table readers `tabread~` / `tabread4~` / `tabosc4~` / `tabreceive~` (one signal outlet each) and `tabplay~` (its
/// signal outlet; a connected right outlet is refused before any order is asked for). Each is an ordinary ugen of
/// Pd's sort, so every caller (the fan-in sum order, the `tabwrite~` order check, the signal -> control clocks, the
/// unit segments) sees the same order: a patch holding one of them is modelled, not left to the caller's own order.
fn pd_order_src(patch: &Patch, s: &str) -> bool {
    pdlang_control::control::is_signal_only_outlet_class(s)
        || matches!(s, "log~" | "slop~")
        || super::unit::unit_class(patch, s).is_some()
        || matches!(
            s,
            "adc~" | "tabread~" | "tabread4~" | "tabosc4~" | "tabplay~" | "tabreceive~"
        )
}

/// Outlet `o` of the `~` class `s` is a control outlet (a message, no DSP connection):
/// every outlet of `snapshot~` / `vsnapshot~` / `threshold~` / `env~` / `bang~`, and `tabplay~`'s right (done) outlet
/// (Pd's `outlet_new(&s_bang)`). A `bang~` has no signal outlet: it is a source of the sort at its own place, as Pd's
/// `CLASS_MAINSIGNALIN` object with no signal connection is.
fn ctl_outlet(s: &str, o: OutletIdx) -> bool {
    matches!(
        s,
        "snapshot~" | "vsnapshot~" | "threshold~" | "env~" | "bang~"
    ) || (s == "tabplay~" && o == OutletIdx::new(1))
        || pdlang_control::control::ext_class(s)
            .is_some_and(pdlang_control::control::ExtClass::is_mixed)
}

/// Edge `e` is a connection of Pd's DSP sort: only a connection from a signal outlet enters it (`canvas_dodsp`,
/// src/g_canvas.c:1451: `if (obj_issignaloutlet(t.tr_ob, t.tr_outno)) ugen_connect(...)`), into a signal inlet. A
/// control outlet (`snapshot~`'s float into a `sig~`, a `metro`'s bang) carries a message at tick granularity and
/// orders nothing inside the DSP chain; a connection into `delread~` is dropped at load (it has no signal inlet).
fn pd_dsp_edge(patch: &Patch, e: &pdparse::Edge) -> bool {
    let name_of = |i: usize| {
        patch
            .node(NodeId::from_untyped(i))
            .map(|n| n.name.as_str())
            .unwrap_or("")
    };
    let (s, d) = (name_of(e.src_node.untyped()), name_of(e.dst_node.untyped()));
    if !pdparse::is_sig_let(s) && (!s.ends_with('~') || ctl_outlet(s, e.src_outlet)) {
        return false;
    }
    d != "delread~" && (d.ends_with('~') || pdparse::is_sig_let(d))
}

/// [`pd_dsp_order`] under the name the table-order callers use (the order is the same; the table readers' and
/// `adc~`'s outlets were measured on the p147 probes and four OWL loopers vs libpd).
pub(super) fn pd_dsp_order_tab(patch: &Patch) -> Option<Vec<usize>> {
    pd_dsp_order(patch)
}

/// Pd 0.56-5's DSP chain order of a patch's `~` objects (d_ugen.c `ugen_done_graph` /
/// `ugen_doit`, `canvas_dodsp`): the sort list runs from the LAST created object; each one with no signal connection
/// in (a source) starts a depth-first walk; an object is scheduled when its last signal connection in is walked, and
/// an outlet's connections are walked newest first (`ugen_connect` prepends each to `o_connections`, and
/// `canvas_dodsp` adds them in file order). Control outlets (`env~`, `threshold~`, `snapshot~`) are no DSP
/// connections. A patch with sub-patches or abstractions is sorted canvas by canvas ([`pd_dsp_walk_nested`]).
/// `None` for a signal edge from a class whose outlets pdlang does not know as signal-only, or where the nested
/// walk is `None` (the caller keeps its own order then).
pub(super) fn pd_dsp_order(patch: &Patch) -> Option<Vec<usize>> {
    pd_dsp_walk(patch).map(|w| w.order)
}

/// Pd's DSP sort of a patch as [`pd_dsp_walk`] models it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct PdDspWalk {
    /// The `~` objects (and kept signal lets) in chain order: [`pd_dsp_order`].
    pub(super) order: Vec<usize>,
    /// Indices into `Patch::edges` of the signal connections, in the order `ugen_doit` walks them, which is the
    /// order each adds into its destination inlet's signal (the first sets it, each later one is `dsp_add_plus`ed
    /// onto it). Two connections into one inlet are walked by one canvas's sort (the canvas holding the inlet: a
    /// sub-patch box's inlet is its parent's), and a canvas's walk is listed whole before its sub-canvases', so
    /// positions in this list order the connections of one fan-in as Pd adds them.
    pub(super) edges: Vec<usize>,
}

/// [`pd_dsp_order`] with the walk order of the signal connections ([`PdDspWalk::edges`]). A source's outlet-0
/// connections, and every connection of the objects they schedule, are walked before its outlet-1 connections: the
/// order a fan-in sums in is this walk, not the sources' chain positions. `None` where [`pd_dsp_order`] is.
pub(super) fn pd_dsp_walk(patch: &Patch) -> Option<PdDspWalk> {
    if let Some(w) = DspWalkScope::lookup(patch) {
        return w;
    }
    let w = pd_dsp_walk_uncached(patch);
    DspWalkScope::store(patch, &w);
    w
}

thread_local! {
    /// The walks of the patches a live [`DspWalkScope`] holds, by the patch's address: `None` until the first
    /// [`pd_dsp_walk`] of that patch, then its result.
    static DSP_WALKS: std::cell::RefCell<Vec<(usize, Option<Option<PdDspWalk>>)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Keeps the first [`pd_dsp_walk`] of one patch for every later call while the scope lives, so a lowering that asks
/// for Pd's order once per table reader or writer sorts the patch once. The scope holds the patch borrowed, so the
/// patch cannot change (nor another one take its address) while its walk is kept; the walk is dropped with the scope.
pub(super) struct DspWalkScope<'a> {
    patch: &'a Patch,
}

impl<'a> DspWalkScope<'a> {
    pub(super) fn new(patch: &'a Patch) -> Self {
        DSP_WALKS.with(|m| m.borrow_mut().push((patch as *const Patch as usize, None)));
        DspWalkScope { patch }
    }

    fn lookup(patch: &Patch) -> Option<Option<PdDspWalk>> {
        let key = patch as *const Patch as usize;
        DSP_WALKS.with(|m| {
            m.borrow()
                .iter()
                .rev()
                .find(|(k, _)| *k == key)
                .and_then(|(_, w)| w.clone())
        })
    }

    fn store(patch: &Patch, w: &Option<PdDspWalk>) {
        let key = patch as *const Patch as usize;
        DSP_WALKS.with(|m| {
            if let Some(slot) = m.borrow_mut().iter_mut().rev().find(|(k, _)| *k == key) {
                slot.1 = Some(w.clone());
            }
        });
    }
}

impl Drop for DspWalkScope<'_> {
    fn drop(&mut self) {
        let key = self.patch as *const Patch as usize;
        DSP_WALKS.with(|m| {
            let mut m = m.borrow_mut();
            if let Some(k) = m.iter().rposition(|(k, _)| *k == key) {
                m.remove(k);
            }
        });
    }
}

/// [`pd_dsp_walk`] without the scope's memo.
fn pd_dsp_walk_uncached(patch: &Patch) -> Option<PdDspWalk> {
    use std::collections::HashMap;
    let flat = patch.nesting.is_empty()
        && patch.canvases.is_empty()
        && patch
            .nodes
            .iter()
            .all(|n| n.index < NodeId::from_untyped(pdparse::SUB_BASE));
    if !flat {
        return pd_dsp_walk_nested(patch);
    }
    let name_of = |i: usize| {
        patch
            .node(NodeId::from_untyped(i))
            .map(|n| n.name.as_str())
            .unwrap_or("")
    };
    let is_dsp = |i: usize| name_of(i).ends_with('~');
    // The `sig~ 0` pdlang puts in front of a message-driven `tabosc4~` frequency inlet
    // is no Pd object (as in the delay order above): its edge is dropped and it is no object, so the `tabosc4~` is a
    // source of the sort at its own place, as Pd's `CLASS_MAINSIGNALIN` scalar inlet makes it.
    let scalar = super::eval::tabsig::tabosc_scalar_sigs(patch);
    // signal edges `(index in patch.edges, edge)`, in file order
    let mut sig_edges = Vec::new();
    for (i, e) in patch.edges.iter().enumerate() {
        if scalar.contains(&e.src_node.untyped()) || scalar.contains(&e.dst_node.untyped()) {
            continue;
        }
        let s = name_of(e.src_node.untyped());
        if !s.ends_with('~') || ctl_outlet(s, e.src_outlet) {
            continue;
        }
        if !pd_order_src(patch, s) || !is_dsp(e.dst_node.untyped()) {
            return None;
        }
        if name_of(e.dst_node.untyped()) == "delread~" {
            continue; // Pd drops it at load (delread~ has no signal inlet)
        }
        sig_edges.push((i, e));
    }
    // one canvas: an object's outlet groups are its outlets, in outlet order
    let edges: Vec<(usize, (usize, usize), usize)> = sig_edges
        .iter()
        .map(|(_, e)| {
            (
                e.src_node.untyped(),
                (e.src_outlet.index(), usize::MAX),
                e.dst_node.untyped(),
            )
        })
        .collect();
    let mut groups: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
    for (a, g, _) in &edges {
        let v = groups.entry(*a).or_default();
        if !v.contains(g) {
            v.push(*g);
        }
    }
    for v in groups.values_mut() {
        v.sort_unstable();
    }
    let mut objs: Vec<usize> = patch
        .nodes
        .iter()
        .filter(|n| {
            n.kind == pdparse::NodeKind::Object
                && n.name.ends_with('~')
                && !scalar.contains(&n.index.untyped())
        })
        .map(|n| n.index.untyped())
        .collect();
    objs.sort_unstable();
    objs.reverse();
    let (order, walked) = pd_canvas_walk(&objs, &edges, &groups);
    Some(PdDspWalk {
        order,
        edges: walked.into_iter().map(|k| sig_edges[k].0).collect(),
    })
}

/// `pd_dsp_order` of a patch with sub-patches or abstractions (the canvas tree [`pd_dsp_tree`]: the S5
/// flattening's `Patch::canvases`, and from `Patch::pd_canvases` every other flattened `[pd]` sub-patch or
/// abstraction instance, e.g. one with control lets only). Each canvas is sorted on its own (`pd_canvas_sort`, d_ugen.c `ugen_done_graph`): its `~`
/// objects, kept signal lets and child boxes, newest first, a child box being ONE object whose signal connections are
/// those into its `inlet~` lets and out of its `outlet~` lets. When the sort schedules a box, the child canvas's own
/// chain is added there (`canvas_dsp` -> `canvas_dodsp` from the box's `dsp` method); inside it an `inlet~` is a
/// source. Measured: probes `crates/pdlang-codegen/testdata/pdsnapfanin/probes/n*.pd` and
/// `crates/pdlang-codegen/testdata/pdenvthr/probes/n1_sub_env_thr.pd`. `None` when a `~` object or let
/// lies in a canvas outside the tree, a signal edge comes from a class pdlang does not know as signal-only, or a box
/// has 2+ connected signal outlets whose outlet numbers are not known (a box's outlets are walked in outlet order,
/// `Patch::outlet_ranks`, which the S5 flattening fills). An `inlet~` the
/// parent does not feed is dropped by the S5 flattening (Pd keeps it as a source): not modelled. The walk order
/// ([`PdDspWalk::edges`]) lists each canvas's walked connections, then its sub-canvases' as their boxes are scheduled.
fn pd_dsp_walk_nested(patch: &Patch) -> Option<PdDspWalk> {
    use std::collections::HashMap;
    let name_of = |i: usize| {
        patch
            .node(NodeId::from_untyped(i))
            .map(|n| n.name.as_str())
            .unwrap_or("")
    };
    let is_let = |i: usize| pdparse::is_sig_let(name_of(i));
    let is_dsp = |i: usize| name_of(i).ends_with('~') || is_let(i);
    let moved = pd_moved_vars(patch);
    let canvas = |i: usize| moved.get(&i).copied().unwrap_or(i / pdparse::SUB_BASE);
    let tree = pd_dsp_tree(patch);
    let known = |k: usize| k == 0 || tree.contains_key(&k);
    // The inserted `sig~ 0` of a message-driven `tabosc4~` is no Pd object (flat sort).
    let scalar = super::eval::tabsig::tabosc_scalar_sigs(patch);
    // child canvas id per box node, and the boxes of each canvas
    let mut box_of: HashMap<usize, usize> = HashMap::new();
    for (&k, &(p, ord)) in &tree {
        box_of.insert(p * pdparse::SUB_BASE + ord, k);
    }
    // The object of canvas `c` that node `i` is, or whose sub-canvas (at any depth) holds it.
    let rep = |c: usize, i: usize| -> Option<usize> {
        let (mut k, mut node) = (canvas(i), i);
        loop {
            if k == c {
                return Some(node);
            }
            if k == 0 {
                return None;
            }
            let (p, ord) = *tree.get(&k)?;
            node = p * pdparse::SUB_BASE + ord;
            k = p;
        }
    };
    let dsp_objs: Vec<usize> = patch
        .nodes
        .iter()
        .filter(|n| n.kind == pdparse::NodeKind::Object && is_dsp(n.index.untyped()))
        .filter(|n| !scalar.contains(&n.index.untyped()))
        .map(|n| n.index.untyped())
        .collect();
    if dsp_objs.iter().any(|&i| !known(canvas(i))) {
        return None;
    }
    // signal edges `(index in patch.edges, edge)`, in file order
    let mut sig_edges: Vec<(usize, &pdparse::Edge)> = Vec::new();
    for (i, e) in patch.edges.iter().enumerate() {
        if scalar.contains(&e.src_node.untyped()) || scalar.contains(&e.dst_node.untyped()) {
            continue;
        }
        let s = name_of(e.src_node.untyped());
        let let_src = is_let(e.src_node.untyped());
        if !let_src && (!s.ends_with('~') || ctl_outlet(s, e.src_outlet)) {
            continue;
        }
        if (!let_src && !pd_order_src(patch, s)) || !is_dsp(e.dst_node.untyped()) {
            return None;
        }
        if name_of(e.dst_node.untyped()) == "delread~" {
            continue; // Pd drops it at load (delread~ has no signal inlet)
        }
        if !known(canvas(e.src_node.untyped())) || !known(canvas(e.dst_node.untyped())) {
            return None;
        }
        sig_edges.push((i, e));
    }
    // A connection is one of canvas `c`'s when both ends lie in `c` or its sub-canvases and in different objects of `c`
    // (`rep`): `c` is then the deepest canvas holding both ends, so each connection belongs to one canvas at most.
    // Each canvas's connections `(from, outlet group, to)` with their index in `Patch::edges`, in file order.
    type CanvasEdges = (Vec<(usize, (usize, usize), usize)>, Vec<usize>);
    let mut by_canvas: HashMap<usize, CanvasEdges> = HashMap::new();
    for &(i, e) in &sig_edges {
        // the canvases from the source's up to the root, deepest first
        let mut ups = vec![canvas(e.src_node.untyped())];
        while let Some(&(p, _)) = ups.last().and_then(|k| tree.get(k)) {
            ups.push(p);
        }
        let mut k = canvas(e.dst_node.untyped());
        let c = loop {
            if ups.contains(&k) {
                break Some(k);
            }
            match tree.get(&k) {
                Some(&(p, _)) if k != 0 => k = p,
                _ => break None,
            }
        };
        let Some(c) = c else { continue };
        let (a, b) = match (rep(c, e.src_node.untyped()), rep(c, e.dst_node.untyped())) {
            (Some(a), Some(b)) if a != b => (a, b),
            _ => continue,
        };
        let grp = if a == e.src_node.untyped() {
            (e.src_outlet.index(), usize::MAX)
        } else {
            (usize::MAX, e.src_node.untyped())
        };
        let v = by_canvas.entry(c).or_default();
        v.0.push((a, grp, b));
        v.1.push(i);
    }
    // each canvas's objects: its `~` objects and kept signal lets, and its sub-patch boxes
    let mut objs_of: HashMap<usize, Vec<usize>> = HashMap::new();
    for &i in dsp_objs.iter().chain(box_of.keys()) {
        objs_of.entry(canvas(i)).or_default().push(i);
    }
    fn chain(
        c: usize,
        by_canvas: &HashMap<usize, CanvasEdges>,
        objs_of: &HashMap<usize, Vec<usize>>,
        box_of: &HashMap<usize, usize>,
        ranks: &std::collections::BTreeMap<NodeId, OutletIdx>,
        (out, walk): (&mut Vec<usize>, &mut Vec<usize>),
    ) -> Option<()> {
        // this canvas's connections, and each one's index in `Patch::edges`
        let none: CanvasEdges = (Vec::new(), Vec::new());
        let (edges, ids) = by_canvas.get(&c).unwrap_or(&none);
        let mut groups: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
        for (a, g, _) in edges {
            let v = groups.entry(*a).or_default();
            if !v.contains(g) {
                v.push(*g);
            }
        }
        for (a, v) in groups.iter_mut() {
            if box_of.contains_key(a) && v.len() > 1 {
                // a box's signal outlets are walked in outlet order; unknown without their ranks
                rank_box_groups(ranks, v)?;
            } else {
                v.sort_unstable();
            }
        }
        let mut objs: Vec<usize> = objs_of.get(&c).cloned().unwrap_or_default();
        objs.sort_unstable();
        objs.dedup();
        objs.reverse();
        let (sorted, walked) = pd_canvas_walk(&objs, edges, &groups);
        walk.extend(walked.into_iter().map(|k| ids[k]));
        for x in sorted {
            match box_of.get(&x) {
                Some(&k) => chain(
                    k,
                    by_canvas,
                    objs_of,
                    box_of,
                    ranks,
                    (&mut *out, &mut *walk),
                )?,
                None => out.push(x),
            }
        }
        Some(())
    }
    let mut order = Vec::new();
    let mut walk = Vec::new();
    chain(
        0,
        &by_canvas,
        &objs_of,
        &box_of,
        &patch.outlet_ranks,
        (&mut order, &mut walk),
    )?;
    Some(PdDspWalk { order, edges: walk })
}

/// The canvas tree [`pd_dsp_walk_nested`] sorts: per sub-canvas id, `(parent canvas id, its box's ordinal in the
/// parent)`. A sub-patch holding signal lets is in `Patch::canvases` (the S5 flattening); every other flattened
/// `[pd]` sub-patch or abstraction instance only in `Patch::pd_canvases`, which Pd sorts the same way (its box is a
/// `dsp` object of the parent, `canvas_dsp`). The desugaring's init canvas, which no box holds, is left out.
fn pd_dsp_tree(patch: &Patch) -> std::collections::BTreeMap<usize, (usize, usize)> {
    let mut t = patch.canvases.clone();
    for (&k, c) in &patch.pd_canvases {
        if c.parent == 0 || patch.pd_canvases.contains_key(&c.parent) {
            t.entry(k).or_insert((c.parent, c.ordinal));
        }
    }
    t
}

/// The `sig~` nodes the control desugaring puts in front of a binop's signal inlet fed by messages (Pd's scalar
/// inlet), whose index lies in another canvas's range than their binop's (a sub-patch binop's var takes the next index
/// of the whole patch, the last sub-canvas's range): per such node, the canvas of the binop it feeds, so the DSP-order
/// models place it beside its binop. A node is one when it is a `sig~` with no signal connection in whose every
/// connection out goes into one other canvas, none into a kept signal let (a user's `sig~` reaches another canvas only
/// through a sub-patch's `inlet~`).
fn pd_moved_vars(patch: &Patch) -> std::collections::HashMap<usize, usize> {
    let mut out = std::collections::HashMap::new();
    if patch.canvases.is_empty() && patch.pd_canvases.is_empty() {
        return out;
    }
    let cv = |i: usize| i / pdparse::SUB_BASE;
    let name_of = |i: usize| {
        patch
            .node(NodeId::from_untyped(i))
            .map(|n| n.name.as_str())
            .unwrap_or("")
    };
    for n in patch.nodes.iter().filter(|n| n.name == "sig~") {
        let sig_in = patch.edges.iter().any(|e| {
            e.dst_node == n.index && {
                let s = name_of(e.src_node.untyped());
                s.ends_with('~') || pdparse::is_sig_let(s)
            }
        });
        let outs: Vec<&pdparse::Edge> = patch
            .edges
            .iter()
            .filter(|e| e.src_node == n.index)
            .collect();
        // a connection into a sub-patch box reaches the child's kept `inlet~` let: that is no var
        if outs
            .iter()
            .any(|e| pdparse::is_sig_let(name_of(e.dst_node.untyped())))
        {
            continue;
        }
        let dsts: std::collections::BTreeSet<usize> =
            outs.iter().map(|e| cv(e.dst_node.untyped())).collect();
        match dsts.iter().next() {
            Some(&k) if !sig_in && dsts.len() == 1 && k != cv(n.index.untyped()) => {
                out.insert(n.index.untyped(), k);
            }
            _ => {}
        }
    }
    out
}

/// A sub-patch box's outlet groups `(usize::MAX, outlet~ node)` put in Pd's walk order: the box's outlet number
/// (`Patch::outlet_ranks`; d_ugen.c `ugen_doit` walks a box's signal outlets in outlet order). `None`, `v` unchanged,
/// when a group's rank is not known.
fn rank_box_groups(
    ranks: &std::collections::BTreeMap<NodeId, OutletIdx>,
    v: &mut [(usize, usize)],
) -> Option<()> {
    let rank = |g: &(usize, usize)| {
        (g.0 == usize::MAX).then(|| ranks.get(&NodeId::from_untyped(g.1)).copied())?
    };
    if v.iter().any(|g| rank(g).is_none()) {
        return None;
    }
    v.sort_by_key(|g| rank(g).expect("ranked"));
    Some(())
}

/// Pd's `delwrite~` length `c_n` at sample rate `sr` (d_delay.c:41-44,
/// `sigdelwrite_update`): `(int)(ms * sr * 0.001f)` in float32, at least 1, rounded up to a multiple of 4
/// (`SAMPBLK`), plus the block size 64.
#[allow(dead_code)] // read by build.rs once build-rs-hook.patch is applied (and by the tests)
pub(super) fn pd_cn_at(sr: f32, wms: f32) -> u64 {
    pd_cn_bs(sr, wms, 64)
}

/// [`pd_cn_at`] for a line whose objects run at block length `bs` (the line's `x_vecsize`, `d_delay.c:44`).
pub(super) fn pd_cn_bs(sr: f32, wms: f32, bs: u32) -> u64 {
    let n = ((wms * sr * 0.001f32) as i64).max(1);
    let n = n + ((-n) & 3);
    (n + i64::from(bs)) as u64
}

/// pd mode's table capacity at the compile-time max sample rate: the ring's `c_n + 2` samples (`PD_RING_EXTRA`), so a
/// delay of the full `c_n` (a reader Pd runs before its writer) fits the per-sample ring, and so does a vd~'s 4-point
/// window one sample short of it after this sample's write (`x[t - c_n - 1]`), plus the
/// `PD_VD_GUARD` words before the ring (`pd_ring_base`). `bs` is the block length of the line's objects (64, or `N`
/// in a canvas below one tick).
pub(super) fn pd_cap_at(sr: u32, wms: f32, bs: u32) -> u64 {
    pd_cn_bs(sr as f32, wms, bs) + PD_RING_EXTRA as u64 + PD_VD_GUARD as u64
}

/// A pd-mode ring holds `S = c_n + PD_RING_EXTRA` samples (`pd_cap_at`, `pd_size_ir`).
pub(super) const PD_RING_EXTRA: u32 = 2;

/// The guard words before a pd-mode ring that a pd-mode `vd~` reads (docs/DESIGN-delay.md, "The pd-mode ring"): the
/// ring's sample `j` lives at `buf[PD_VD_GUARD + j]`, and `buf[PD_VD_GUARD - g]` (`g` in `1..=PD_VD_GUARD`) holds a
/// copy of ring sample `S - g`, which the writer stores with the sample itself ([`pd_mirror_index`]). Then the
/// reader's window, ring samples `a - 5 ..= a` for `a` in `[0, S)` (`pd_vd_ir`: `a`, `b`, `c`, `d` at `a - 0..3`,
/// cause A's `c` and `d` two further back), is a run of fixed offsets from `a` with no wrap of its own, as Pd's
/// `XTRASAMPS` guard makes it (d_delay.c:125-170, 342-391).
pub(super) const PD_VD_GUARD: u32 = 5;

/// The base of a guarded pd-mode ring ([`PD_VD_GUARD`]): ring index `j` is `base[j]`, guard `g` is `base[-g]`.
pub(super) fn pd_ring_base<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    buf: PointerValue<'ctx>,
    nm: &str,
) -> PointerValue<'ctx> {
    let i32t = f32t.get_context().i32_type();
    // SAFETY: the buffer holds `cap + 1 >= S + PD_VD_GUARD + 1` words (`pd_cap_at`, `pd_size_ir`).
    unsafe {
        builder.build_in_bounds_gep(
            f32t,
            buf,
            &[i32t.const_int(u64::from(PD_VD_GUARD), false)],
            nm,
        )
    }
    .unwrap()
}

#[cfg(test)]
thread_local! {
    /// Set by a test to build the ring-edge tests of [`pd_mirror_index`] and [`pd_vd_ir`] in their earlier form
    /// (each against a run-invariant `S - k`), for a bit-exact compare with the form below.
    pub(super) static VD_EDGE_INVARIANT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether a test asked for the run-invariant form of the ring-edge tests ([`VD_EDGE_INVARIANT`]); never outside
/// tests.
fn vd_edge_invariant() -> bool {
    #[cfg(test)]
    {
        VD_EDGE_INVARIANT.with(|c| c.get())
    }
    #[cfg(not(test))]
    {
        false
    }
}

/// The second store index of a guarded ring's write at ring index `w` (relative to [`pd_ring_base`]): `w - S`, the
/// guard copy, for the last `PD_VD_GUARD` samples of the ring, else `w` itself (the same store again).
///
/// The test is `w - S >= -PD_VD_GUARD` on the difference the guard index needs anyway, not `w >= S - PD_VD_GUARD`:
/// both are exact (`0 <= w < S`, far from overflow), but the latter keeps `S - PD_VD_GUARD` live over the whole
/// sample loop, one more register in a loop that a pd-mode `vd~` already fills on Cortex-M.
pub(super) fn pd_mirror_index<'ctx>(
    builder: &Builder<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    w: IntValue<'ctx>,
    size: IntValue<'ctx>,
    nm: &str,
) -> IntValue<'ctx> {
    let b = builder;
    let ws = b.build_int_sub(w, size, &format!("{}_ws", nm)).unwrap();
    let g = if vd_edge_invariant() {
        let lo = b
            .build_int_sub(
                size,
                i32t.const_int(u64::from(PD_VD_GUARD), false),
                &format!("{}_glo", nm),
            )
            .unwrap();
        b.build_int_compare(IntPredicate::SGE, w, lo, &format!("{}_g", nm))
            .unwrap()
    } else {
        b.build_int_compare(
            IntPredicate::SGE,
            ws,
            i32t.const_int(-i64::from(PD_VD_GUARD) as u64, true),
            &format!("{}_g", nm),
        )
        .unwrap()
    };
    b.build_select(g, ws, w, &format!("{}_m", nm))
        .unwrap()
        .into_int_value()
}

/// Pd's rounded delay `(int)(0.5 + sr_ms * ms)` (d_delay.c:243-244): `sr_ms` is `(t_float)(sr * 0.001)` (double
/// product, d_delay.c:276), the product with `ms` is float32, the add of 0.5 double, then C truncation.
#[allow(dead_code)] // read by build.rs once build-rs-hook.patch is applied (and by the tests)
pub(super) fn pd_round_ms(sr: f32, ms: f32) -> i64 {
    let srms = (sr as f64 * 0.001) as f32;
    (0.5f64 + (srms * ms) as f64) as i64
}

/// Pd's effective `delread~` delay in samples (the lag of its output behind the `delwrite~` input): `delsamps =
/// clamp(R + n - zerodel, n, c_n)` (d_delay.c:243-247) read `delsamps` behind the write phase, which already holds
/// this block (`zerodel` 0, writer first) or not yet (`zerodel` n). So `clamp(R, 0, c_n - 64)` when the writer runs
/// first and `clamp(R, 64, c_n)` when it runs after (n = 64, the root block).
#[allow(dead_code)] // read by build.rs once build-rs-hook.patch is applied (and by the tests)
pub(super) fn pd_delay_samples(sr: f32, ms: f32, wms: f32, writer_first: bool) -> u64 {
    pd_delay_samples_bs(sr, ms, wms, writer_first, 64)
}

/// [`pd_delay_samples`] for a reader and its line run at block length `bs` (`x_n`, and the writer's `x_vecsize` that
/// `zerodel` takes, d_delay.c:276-285): `clamp(R, 0, c_n - bs)` when the writer runs first, `clamp(R, bs, c_n)` after.
pub(super) fn pd_delay_samples_bs(sr: f32, ms: f32, wms: f32, writer_first: bool, bs: u32) -> u64 {
    let n = i64::from(bs);
    let cn = pd_cn_bs(sr, wms, bs) as i64;
    let zerodel = if writer_first { 0 } else { n };
    let del = (pd_round_ms(sr, ms) + n - zerodel).clamp(n, cn);
    (del - (n - zerodel)) as u64
}

/// The init IR of a pd-mode table's ring size `S = min(c_n + 2, cap - PD_VD_GUARD)`
/// (`pd_cn_at`, `PD_RING_EXTRA`; `cap` is [`pd_cap_at`]'s, which holds the guard words too), as `(S, (float) S)`.
/// `srf` is `(float) sr`.
#[allow(clippy::too_many_arguments)]
#[allow(dead_code)] // read by build.rs once build-rs-hook.patch is applied (and by the tests)
pub(super) fn pd_size_ir<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    srf: FloatValue<'ctx>,
    wms: f32,
    cap: u32,
    bs: u32,
    ti: usize,
) -> (IntValue<'ctx>, FloatValue<'ctx>) {
    let b = builder;
    let m = b
        .build_float_mul(
            f32t.const_float(wms as f64),
            srf,
            &format!("pdel{}_msr", ti),
        )
        .unwrap();
    let n = b
        .build_float_mul(
            m,
            f32t.const_float(0.001f32 as f64),
            &format!("pdel{}_n", ti),
        )
        .unwrap();
    let ni = b
        .build_float_to_signed_int(n, i32t, &format!("pdel{}_ni", ti))
        .unwrap();
    let one = i32t.const_int(1, false);
    let gt = b
        .build_int_compare(IntPredicate::SGT, ni, one, &format!("pdel{}_gt1", ti))
        .unwrap();
    let n1 = b
        .build_select(gt, ni, one, &format!("pdel{}_n1", ti))
        .unwrap()
        .into_int_value();
    let n3 = b
        .build_int_add(n1, i32t.const_int(3, false), &format!("pdel{}_n3", ti))
        .unwrap();
    let n4 = b
        .build_and(
            n3,
            i32t.const_int((-4i32) as u32 as u64, false),
            &format!("pdel{}_n4", ti),
        )
        .unwrap();
    let s = b
        .build_int_add(
            n4,
            i32t.const_int(u64::from(bs) + PD_RING_EXTRA as u64, false),
            &format!("pdel{}_s", ti),
        )
        .unwrap();
    let capv = i32t.const_int(u64::from(cap - PD_VD_GUARD), false);
    let le = b
        .build_int_compare(IntPredicate::ULE, s, capv, &format!("pdel{}_lecap", ti))
        .unwrap();
    let size = b
        .build_select(le, s, capv, &format!("pdel{}_size", ti))
        .unwrap()
        .into_int_value();
    let sizef = b
        .build_unsigned_int_to_float(size, f32t, &format!("pdel{}_sizef", ti))
        .unwrap();
    (size, sizef)
}

/// The init IR of a pd-mode reader's start head `r0` on a ring of `size` samples: `D =
/// pd_delay_samples` (bounded by `size - 2`, which is `c_n` unless the ring was capped by a sample rate above the
/// compile-time maximum), `r0 = D == 0 ? 0 : size - D`. Pd's round half up is computed exactly in float32:
/// `trunc(y) + (y - trunc(y) >= 0.5)` for `y = max(sr_ms * ms, 0)` (a negative `y` clamps to the minimum either way).
/// `sr_ms` is Pd's `x_sr` ([`pd_srms_ir`]), the same value under `-fprecision=single`.
#[allow(clippy::too_many_arguments)]
#[allow(dead_code)] // read by build.rs once build-rs-hook.patch is applied (and by the tests)
pub(super) fn pd_head_ir<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    srf: FloatValue<'ctx>,
    rd: PdRead,
    size: IntValue<'ctx>,
    k: usize,
) -> IntValue<'ctx> {
    let srms = pd_srms_ir(
        builder,
        f32t,
        srf,
        [
            &format!("pdelr{}_sr64", k),
            &format!("pdelr{}_srms64", k),
            &format!("pdelr{}_srms", k),
        ],
    );
    let ms = f32t.const_float(rd.ms as f64);
    pd_head_ms_ir(
        module,
        builder,
        f32t,
        i32t,
        srms,
        ms,
        rd,
        size,
        &format!("pdelr{}", k),
    )
}

/// [`pd_head_ir`]'s offset `r0` for a delay `ms` (a constant at init, or a queue cell at a tick start,
/// [`pd_delread_apply`]): `srms` is Pd's `x_sr`, `nm` the prefix of the instruction names. The clamp is
/// [`pd_delay_samples_bs`]'s at the reader's order and block length (`rd.writer_first`, `rd.bs`).
#[allow(clippy::too_many_arguments)]
pub(super) fn pd_head_ms_ir<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    srms: FloatValue<'ctx>,
    ms: FloatValue<'ctx>,
    rd: PdRead,
    size: IntValue<'ctx>,
    nm: &str,
) -> IntValue<'ctx> {
    let b = builder;
    let bs = u64::from(rd.bs);
    let y = b.build_float_mul(srms, ms, &format!("{}_y", nm)).unwrap();
    let y0 = build_fp_binop_intrinsic(
        module,
        b,
        f32t,
        "llvm.maxnum.f32",
        y,
        f32t.const_float(0.0),
        &format!("{}_y0", nm),
    );
    let yc = build_fp_binop_intrinsic(
        module,
        b,
        f32t,
        "llvm.minnum.f32",
        y0,
        f32t.const_float(DELAY_MAX_CAP as f64),
        &format!("{}_yc", nm),
    );
    let t = unary_f32(module, b, f32t, "llvm.trunc.f32", yc);
    let fr = b.build_float_sub(yc, t, &format!("{}_fr", nm)).unwrap();
    let up = b
        .build_float_compare(
            inkwell::FloatPredicate::OGE,
            fr,
            f32t.const_float(0.5),
            &format!("{}_up", nm),
        )
        .unwrap();
    let ti = b
        .build_float_to_unsigned_int(t, i32t, &format!("{}_ti", nm))
        .unwrap();
    let upi = b
        .build_int_z_extend(up, i32t, &format!("{}_upi", nm))
        .unwrap();
    let r = b.build_int_add(ti, upi, &format!("{}_r", nm)).unwrap();
    let cn = b
        .build_int_sub(
            size,
            i32t.const_int(PD_RING_EXTRA as u64, false),
            &format!("{}_cn", nm),
        )
        .unwrap();
    let (lo, hi) = if rd.writer_first {
        (
            i32t.const_zero(),
            b.build_int_sub(cn, i32t.const_int(bs, false), &format!("{}_hi", nm))
                .unwrap(),
        )
    } else {
        (i32t.const_int(bs, false), cn)
    };
    let ge = b
        .build_int_compare(IntPredicate::UGE, r, lo, &format!("{}_ge", nm))
        .unwrap();
    let d1 = b
        .build_select(ge, r, lo, &format!("{}_d1", nm))
        .unwrap()
        .into_int_value();
    let le = b
        .build_int_compare(IntPredicate::ULE, d1, hi, &format!("{}_le", nm))
        .unwrap();
    let d = b
        .build_select(le, d1, hi, &format!("{}_d", nm))
        .unwrap()
        .into_int_value();
    let z = b
        .build_int_compare(IntPredicate::EQ, d, i32t.const_zero(), &format!("{}_z", nm))
        .unwrap();
    let sd = b.build_int_sub(size, d, &format!("{}_sd", nm)).unwrap();
    b.build_select(z, i32t.const_zero(), sd, &format!("{}_r0", nm))
        .unwrap()
        .into_int_value()
}

/// libpd / pdlang mode: at a 64-sample tick start (`tick0`), a delay the queue left for a queue-driven `delread~`
/// (its cells at `cells`: the ms, the pending flag; `QueuePlan::delr_cells`) becomes the reader's delay, as Pd's
/// perform routine reads the `delsamps` that `sigdelread_float` computed (d_delay.c:236-249, 251-270): the head
/// moves to `w + r0` (mod `size`), `r0` = [`pd_head_ms_ir`]'s offset for the delay, `w` the table's write head (the
/// heads advance together, so at a sample start the reader lags the writer by `D` exactly as the init head does),
/// and the flag is cleared. A flag set mid-tick (a pdlang-mode host message at its own sample) waits for the next
/// tick start. Branch-free: the head and the flag keep their values when nothing is due.
#[allow(clippy::too_many_arguments)]
pub(super) fn pd_delread_apply<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    srms: FloatValue<'ctx>,
    rd: PdRead,
    cells: PointerValue<'ctx>,
    rp: PointerValue<'ctx>,
    wp: PointerValue<'ctx>,
    size: IntValue<'ctx>,
    tick0: IntValue<'ctx>,
    nm: &str,
) {
    let llctx = module.get_context();
    let f32t = llctx.f32_type();
    let i32t = llctx.i32_type();
    let b = builder;
    // SAFETY: the plan gives every queue-driven reader two cells.
    let fp = unsafe {
        b.build_in_bounds_gep(
            f32t,
            cells,
            &[i32t.const_int(1, false)],
            &format!("{}_fp", nm),
        )
    }
    .unwrap();
    let flag = b
        .build_load(f32t, fp, &format!("{}_flag", nm))
        .unwrap()
        .into_float_value();
    let ms = b
        .build_load(f32t, cells, &format!("{}_ms", nm))
        .unwrap()
        .into_float_value();
    let pend = b
        .build_float_compare(
            inkwell::FloatPredicate::ONE,
            flag,
            f32t.const_zero(),
            &format!("{}_pend", nm),
        )
        .unwrap();
    let set = b.build_and(tick0, pend, &format!("{}_set", nm)).unwrap();
    let r0 = pd_head_ms_ir(module, b, f32t, i32t, srms, ms, rd, size, nm);
    let w = b
        .build_load(i32t, wp, &format!("{}_w", nm))
        .unwrap()
        .into_int_value();
    let s = b.build_int_add(w, r0, &format!("{}_wr", nm)).unwrap();
    let ov = b
        .build_int_compare(IntPredicate::UGE, s, size, &format!("{}_ov", nm))
        .unwrap();
    let sm = b.build_int_sub(s, size, &format!("{}_wrm", nm)).unwrap();
    let rn = b
        .build_select(ov, sm, s, &format!("{}_rn", nm))
        .unwrap()
        .into_int_value();
    let r = b
        .build_load(i32t, rp, &format!("{}_rold", nm))
        .unwrap()
        .into_int_value();
    let r1 = b
        .build_select(set, rn, r, &format!("{}_r1", nm))
        .unwrap()
        .into_int_value();
    b.build_store(rp, r1).unwrap();
    let f1 = b
        .build_select(set, f32t.const_zero(), flag, &format!("{}_f1", nm))
        .unwrap()
        .into_float_value();
    b.build_store(fp, f1).unwrap();
}

/// hvcc mode: at a sample whose due messages left a pending flag in a queue-driven `delread~`'s cells (`cells`: the
/// ms, the flag; `QueuePlan::delr_cells`), the re-seek of hvcc's libs/pd/delread~.pd, before the sample's delay-line
/// reads and writes (hvcc runs a message before the signal of its sample; HV_N_SIMD is 1 in the parity build):
///
///   D = max(s1k * ms, 1)        `samplerate~` -> `/ 1000` -> `* ms` -> `max @HV_N_SIMD` (float32, `fmaxf`)
///   H = the table's head        `__tabhead`: the head after the last write, `w`; at a wrap (`w` = 0 after a
///                               write, `now` > 0) still `size`, as `__tabwrite~f`'s reset bang moves only its
///                               local head (HvSignalTabwrite.c)
///   x = H - D                   `-` (float32)
///   r = trunc(x) if x >= 0, else size - trunc(-x)       `__tabread~f`'s float seek (HvSignalTabread.c)
///
/// then `__tabread~f` outputs `r` and the re-armed `__delay` (inlet 2, samples) waits `max(size - r, 0)` before it
/// rewinds the head to 0, after which the second `__delay` rewinds it every `size` samples: the reader advances
/// with the writer and wraps at `size`, as the static read head does. A `trunc(-x)` of `size` or more (a delay
/// past the line by at least the line less the write head) makes `size - r` zero or negative, so the rewind is
/// due at once, at the same sample: the head is 0; so it is at `r = size`. The flag is cleared. Branch-free: the
/// head and the flag keep their values when nothing is due. Measured exact vs hvcc (tests/cases/hvdelt.mk).
#[allow(clippy::too_many_arguments)]
pub(super) fn hv_delread_apply<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    s1k: FloatValue<'ctx>,
    cells: PointerValue<'ctx>,
    rp: PointerValue<'ctx>,
    wp: PointerValue<'ctx>,
    size: IntValue<'ctx>,
    now: IntValue<'ctx>,
    nm: &str,
) {
    let llctx = module.get_context();
    let f32t = llctx.f32_type();
    let i32t = llctx.i32_type();
    let b = builder;
    // SAFETY: the plan gives every queue-driven reader two cells.
    let fp = unsafe {
        b.build_in_bounds_gep(
            f32t,
            cells,
            &[i32t.const_int(1, false)],
            &format!("{}_fp", nm),
        )
    }
    .unwrap();
    let flag = b
        .build_load(f32t, fp, &format!("{}_flag", nm))
        .unwrap()
        .into_float_value();
    let ms = b
        .build_load(f32t, cells, &format!("{}_ms", nm))
        .unwrap()
        .into_float_value();
    let pend = b
        .build_float_compare(
            inkwell::FloatPredicate::UNE,
            flag,
            f32t.const_zero(),
            &format!("{}_pend", nm),
        )
        .unwrap();
    let d0 = b.build_float_mul(s1k, ms, &format!("{}_d0", nm)).unwrap();
    let d = build_libm_fminmax(b, true, d0, f32t.const_float(1.0), &format!("{}_d", nm));
    let w = b
        .build_load(i32t, wp, &format!("{}_w", nm))
        .unwrap()
        .into_int_value();
    let w0 = b
        .build_int_compare(
            IntPredicate::EQ,
            w,
            i32t.const_zero(),
            &format!("{}_w0", nm),
        )
        .unwrap();
    let ran = b
        .build_int_compare(
            IntPredicate::NE,
            now,
            i32t.const_zero(),
            &format!("{}_ran", nm),
        )
        .unwrap();
    let wrap = b.build_and(w0, ran, &format!("{}_wrap", nm)).unwrap();
    let h = b
        .build_select(wrap, size, w, &format!("{}_head", nm))
        .unwrap()
        .into_int_value();
    let hf = b
        .build_unsigned_int_to_float(h, f32t, &format!("{}_headf", nm))
        .unwrap();
    let x = b.build_float_sub(hf, d, &format!("{}_x", nm)).unwrap();
    let neg = b
        .build_float_compare(
            inkwell::FloatPredicate::OLT,
            x,
            f32t.const_zero(),
            &format!("{}_neg", nm),
        )
        .unwrap();
    // x >= 0: x < H <= size, so the conversion is in range; the other arm's value is not selected.
    let rpos = b
        .build_float_to_unsigned_int(x, i32t, &format!("{}_rpos", nm))
        .unwrap();
    let nx = b.build_float_neg(x, &format!("{}_nx", nm)).unwrap();
    let sizef = b
        .build_unsigned_int_to_float(size, f32t, &format!("{}_sizef", nm))
        .unwrap();
    let past = b
        .build_float_compare(
            inkwell::FloatPredicate::OGE,
            nx,
            sizef,
            &format!("{}_past", nm),
        )
        .unwrap();
    // Only selected when -x < size (`past` false): in range.
    let hn = b
        .build_float_to_unsigned_int(nx, i32t, &format!("{}_hn", nm))
        .unwrap();
    let rn = b.build_int_sub(size, hn, &format!("{}_rn", nm)).unwrap();
    let rn = b
        .build_select(past, i32t.const_zero(), rn, &format!("{}_rneg", nm))
        .unwrap()
        .into_int_value();
    let r = b
        .build_select(neg, rn, rpos, &format!("{}_rs", nm))
        .unwrap()
        .into_int_value();
    let at_end = b
        .build_int_compare(IntPredicate::EQ, r, size, &format!("{}_end", nm))
        .unwrap();
    let r = b
        .build_select(at_end, i32t.const_zero(), r, &format!("{}_rnew", nm))
        .unwrap()
        .into_int_value();
    let rold = b
        .build_load(i32t, rp, &format!("{}_rold", nm))
        .unwrap()
        .into_int_value();
    let r1 = b
        .build_select(pend, r, rold, &format!("{}_r1", nm))
        .unwrap()
        .into_int_value();
    b.build_store(rp, r1).unwrap();
    let f1 = b
        .build_select(pend, f32t.const_zero(), flag, &format!("{}_f1", nm))
        .unwrap()
        .into_float_value();
    b.build_store(fp, f1).unwrap();
}

/// One output sample of a pd-mode `vd~` / `delread4~`, Pd 0.56-5's `sigvd_perform`
/// (d_delay.c:342-391) with `n` = 64, in float32 except where the C promotes to double (`1.-frac`), and with the
/// interpolation's float part in the order libpd's GCC `-ffast-math` build evaluates it (see the body):
///
///   delsamps = sr * in - zerodel;  !(delsamps >= 1.00001f) -> 1.00001f;  > limit -> limit
///   delsamps += fn  (fn = n - 1 - i, i = the sample's index in the block);  idelsamps = (int) delsamps
///   frac = delsamps - (float) idelsamps;  bp = wp - idelsamps;  d, c, b, a = bp[-3], bp[-2], bp[-1], bp[0]
///   out = b + frac * (cminusb - 0.1666667f * (1.-frac) * ((d - a - 3.0f*cminusb) * frac + (d + 2.0f*a - 3.0f*b)))
///
/// `wp` is the write pointer at the vd~'s turn in the block: after the block's write when the writer runs first
/// (`zerodel` 0), else before it (`zerodel` 64). In time, `bp[0]` is then `x[t + 1 - m]` with `m = idelsamps - fn +
/// zerodel` (`x[t]` the delwrite~ input at this sample), so pdlang's per-sample ring (size `S = c_n + 2`, write head
/// `w`) reads `b = x[t - m]` at `w - m - written` (mod S) and a / c / d next to it. At tick 0 with `delsamps` in
/// `[limit - 1, limit]` Pd's window reaches past its `c_n`-sample ring and reads the slot's newer sample
/// (below): exact with the reader first; with the writer first that sample lies 63 samples in the future of a
/// per-sample body, which keeps the in-time sample there.
pub(super) fn pd_vd_ir<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    v: VdInst<'ctx>,
    din: FloatValue<'ctx>,
    k: usize,
) -> FloatValue<'ctx> {
    let p = v.pd.expect("a pd-mode vd~");
    let b = builder;
    let nm = |s: &str| format!("pdvd{}_{}", k, s);
    let bs = u64::from(p.bs);
    let zerodel: u64 = if p.mode.writer_first { 0 } else { bs };
    let f64t = f32t.get_context().f64_type();
    let x = b.build_float_mul(p.srv, din, &nm("x")).unwrap();
    let d0 = b
        .build_float_sub(x, f32t.const_float(zerodel as f64), &nm("d0"))
        .unwrap();
    let lo = f32t.const_float(1.00001f32 as f64);
    let ok = b
        .build_float_compare(inkwell::FloatPredicate::OGE, d0, lo, &nm("ok"))
        .unwrap();
    let d1 = b
        .build_select(ok, d0, lo, &nm("d1"))
        .unwrap()
        .into_float_value();
    // build.rs passes `(S - 1) - 64`; with `S = c_n + PD_RING_EXTRA`, Pd's `limit = c_n - 64` is that minus
    // `PD_RING_EXTRA - 1` (integers, exact in f32)
    let limit = b
        .build_float_sub(
            p.limit,
            f32t.const_float((PD_RING_EXTRA - 1) as f64),
            &nm("limit"),
        )
        .unwrap();
    let big = b
        .build_float_compare(inkwell::FloatPredicate::OGT, d1, limit, &nm("big"))
        .unwrap();
    let d2 = b
        .build_select(big, limit, d1, &nm("d2"))
        .unwrap()
        .into_float_value();
    // `fn = n - 1 - i`, `i` the sample's index in its block: the tick index `t` modulo the block length. Off a cut
    // tick the loop hands over `63 - t` itself; as `n` divides 64, `n - 1 - (t mod n)` is `(63 - t) mod n`.
    let fni = match p.tick {
        PdTick::Index(t) => {
            let tick = if bs == 64 {
                t
            } else {
                b.build_and(t, i32t.const_int(bs - 1, false), &nm("tickb"))
                    .unwrap()
            };
            b.build_int_sub(i32t.const_int(bs - 1, false), tick, &nm("fni"))
                .unwrap()
        }
        PdTick::Down(f) if bs == 64 => f,
        PdTick::Down(f) => b
            .build_and(f, i32t.const_int(bs - 1, false), &nm("fni"))
            .unwrap(),
    };
    let fnf = b.build_signed_int_to_float(fni, f32t, &nm("fnf")).unwrap();
    let d3 = b.build_float_add(d2, fnf, &nm("d3")).unwrap();
    let idel = b.build_float_to_signed_int(d3, i32t, &nm("idel")).unwrap();
    let idelf = b
        .build_signed_int_to_float(idel, f32t, &nm("idelf"))
        .unwrap();
    let frac = b.build_float_sub(d3, idelf, &nm("frac")).unwrap();
    // m = idel - fn + zerodel in [1, c_n]; b's ring index w - m - written + S in [0, 2S - 2]
    let m0 = b.build_int_sub(idel, fni, &nm("m0")).unwrap();
    let m = b
        .build_int_add(m0, i32t.const_int(zerodel, false), &nm("m"))
        .unwrap();
    let w = b.build_load(i32t, p.w, &nm("w")).unwrap().into_int_value();
    // A cut tick's segment before the last reads before the tick's writes: the head is the tick start's, so the
    // sample's own head is `w + tick` with nothing of it written (`m >= 65` there, `bgm_units`: b's index stays in
    // `[1, 2S - 3]`).
    let (w, written) = if p.ahead {
        let PdTick::Index(t) = p.tick else {
            unreachable!("a cut tick's vd~ takes its tick index from the loop counter")
        };
        (b.build_int_add(w, t, &nm("wseg")).unwrap(), false)
    } else {
        (w, p.mode.written)
    };
    let s = p.size;
    // a = x[t + 1 - m], the window's newest sample, at ring index `w - m - written + 1` (mod S); that lies in
    // `[2 - S, S - 1]`, so one test wraps it into `[0, S)`: a negative index takes `+ S`. b, c, d are the ring samples
    // 1, 2, 3 before it: with the ring's guard words ([`PD_VD_GUARD`]) they are `base[a - 1]` .. `base[a - 3]`, a
    // copy when `a - j` is negative. The ring-edge tests here compare a per-sample value with a constant, never with
    // a run-invariant `S - k`: each such bound is one more value live over the sample loop (see `pd_mirror_index`).
    let wm = b.build_int_sub(w, m, &nm("wm")).unwrap();
    let wa = if written {
        wm
    } else {
        b.build_int_add(wm, i32t.const_int(1, false), &nm("wa"))
            .unwrap()
    };
    let a0 = b.build_int_add(wa, s, &nm("a0")).unwrap();
    let ai = if vd_edge_invariant() {
        let ge = b
            .build_int_compare(IntPredicate::SGE, a0, s, &nm("age"))
            .unwrap();
        let as_ = b.build_int_sub(a0, s, &nm("as")).unwrap();
        b.build_select(ge, as_, a0, &nm("ai"))
            .unwrap()
            .into_int_value()
    } else {
        let neg = b
            .build_int_compare(IntPredicate::SLT, wa, i32t.const_zero(), &nm("aneg"))
            .unwrap();
        b.build_select(neg, a0, wa, &nm("ai"))
            .unwrap()
            .into_int_value()
    };
    let back = |j: u64, t: &str| -> IntValue<'ctx> {
        b.build_int_sub(ai, i32t.const_int(j, false), &nm(t))
            .unwrap()
    };
    let (bi, ci, di) = (back(1, "bi"), back(2, "ci"), back(3, "di"));
    // Pd's ring holds `c_n = S - PD_RING_EXTRA` samples, so a window sample
    // `idel + 1` (c) or `idel + 2` (d) behind Pd's write pointer, which is `c_n` or more, reads the slot's sample
    // `c_n` later in time: pdlang's ring slot `PD_RING_EXTRA` before it (still inside the guard: `a - 5` at most).
    // Reached only at tick 0 with `delsamps` in `[limit - 1, limit]`. With the reader first that sample is `x[t - 1]`
    // or `x[t - 2]`, in pdlang's ring. With the writer first it is `x[t + 63]`, which a per-sample body has not
    // computed yet, so that order keeps the in-time sample.
    let (ci, di) = if p.mode.writer_first {
        (ci, di)
    } else {
        // idel - S, exact: idel is in [1, S) (the clamps above), S a ring size
        let ids = b.build_int_sub(idel, s, &nm("ids")).unwrap();
        let wrap = |i: IntValue<'ctx>, ahead: u64, t: &str| -> IntValue<'ctx> {
            // stale iff idel + ahead >= c_n, i.e. idel - S >= -(PD_RING_EXTRA + ahead)
            let k = PD_RING_EXTRA as u64 + ahead;
            let st = if vd_edge_invariant() {
                let lim = b
                    .build_int_sub(s, i32t.const_int(k, false), &nm(&format!("{}lim", t)))
                    .unwrap();
                b.build_int_compare(IntPredicate::SGE, idel, lim, &nm(&format!("{}st", t)))
                    .unwrap()
            } else {
                b.build_int_compare(
                    IntPredicate::SGE,
                    ids,
                    i32t.const_int(-(k as i64) as u64, true),
                    &nm(&format!("{}st", t)),
                )
                .unwrap()
            };
            let bk = b
                .build_int_sub(
                    i,
                    i32t.const_int(PD_RING_EXTRA as u64, false),
                    &nm(&format!("{}w", t)),
                )
                .unwrap();
            b.build_select(st, bk, i, &nm(&format!("{}x", t)))
                .unwrap()
                .into_int_value()
        };
        (wrap(ci, 1, "ci"), wrap(di, 2, "di"))
    };
    let base = pd_ring_base(b, f32t, v.buf, &nm("base"));
    let ld = |i: IntValue<'ctx>, t: &str| -> FloatValue<'ctx> {
        // SAFETY: -PD_VD_GUARD <= i < S, and the buffer holds the guard words before the ring's S (pd_size_ir clamps
        // S to cap - PD_VD_GUARD; the cap + 1 words).
        let ptr =
            unsafe { b.build_in_bounds_gep(f32t, base, &[i], &nm(&format!("{}p", t))) }.unwrap();
        b.build_load(f32t, ptr, &nm(t)).unwrap().into_float_value()
    };
    let (va, vb, vc, vd) = (ld(ai, "a"), ld(bi, "b"), ld(ci, "c"), ld(di, "d"));
    // The float part as libpd's GCC 13.3 `-O3 -ffast-math` build evaluates it (the reassociated `nh` = -h;
    // `objdump -d` of the image's libpd.a `sigvd_perform`): nh = ((3 * cminusb + (a - d)) * frac - (a +
    // a)) + (3 * b - d), then y = b + frac * (cminusb + k * nh), k = (1 - frac) * 0.1666667f, in double.
    let cmb = b.build_float_sub(vc, vb, &nm("cmb")).unwrap();
    let ad = b.build_float_sub(va, vd, &nm("ad")).unwrap();
    let c3 = b
        .build_float_mul(cmb, f32t.const_float(3.0), &nm("c3"))
        .unwrap();
    let t2 = b.build_float_add(c3, ad, &nm("t2")).unwrap();
    let t3 = b.build_float_mul(t2, frac, &nm("t3")).unwrap();
    let a2 = b.build_float_add(va, va, &nm("a2")).unwrap();
    let t4 = b.build_float_sub(t3, a2, &nm("t4")).unwrap();
    let b3 = b
        .build_float_mul(vb, f32t.const_float(3.0), &nm("b3"))
        .unwrap();
    let t5 = b.build_float_sub(b3, vd, &nm("t5")).unwrap();
    let nh = b.build_float_add(t4, t5, &nm("nh")).unwrap();
    if p.mode.float {
        // The pdlang-mode deviation `vd-float` (and either pd mode under
        // `-fprecision=single`): the same terms in the same order, in
        // binary32 (`1 - frac` is exact in binary32, the rest rounds once per operation; no soft-float double calls
        // on Cortex-M4).
        let om = b
            .build_float_sub(f32t.const_float(1.0), frac, &nm("om"))
            .unwrap();
        let kk = b
            .build_float_mul(om, f32t.const_float(0.1666667f32 as f64), &nm("k"))
            .unwrap();
        let kh = b.build_float_mul(nh, kk, &nm("kh")).unwrap();
        let q = b.build_float_add(kh, cmb, &nm("q")).unwrap();
        let r = b.build_float_mul(frac, q, &nm("r")).unwrap();
        return b.build_float_add(vb, r, &nm("y")).unwrap();
    }
    let fr64 = b.build_float_ext(frac, f64t, &nm("fr64")).unwrap();
    let om = b
        .build_float_sub(f64t.const_float(1.0), fr64, &nm("om"))
        .unwrap();
    let kk = b
        .build_float_mul(om, f64t.const_float(0.1666667f32 as f64), &nm("k"))
        .unwrap();
    let h64 = b.build_float_ext(nh, f64t, &nm("nh64")).unwrap();
    let kh = b.build_float_mul(h64, kk, &nm("kh")).unwrap();
    let c64 = b.build_float_ext(cmb, f64t, &nm("cmb64")).unwrap();
    let q = b.build_float_add(kh, c64, &nm("q")).unwrap();
    let r = b.build_float_mul(fr64, q, &nm("r")).unwrap();
    let b64 = b.build_float_ext(vb, f64t, &nm("b64")).unwrap();
    let y = b.build_float_add(b64, r, &nm("y64")).unwrap();
    b.build_float_trunc(y, f32t, &nm("y")).unwrap()
}

/// An edge from a SIGNAL outlet into `delread~`'s inlet 0 (its
/// `inlet delay-ms`, a control inlet in hvcc's libs/pd/delread~.pd) carries nothing in hvcc: the
/// `__inlet` forwards control connections only (HIrInlet.get_ir_on_message, in hvcc's source) and
/// the signal buffer it is given is read by no object (the generated C computes the source and drops the
/// buffer, measured on `d72a`). Vanilla Pd refuses to make a signal -> control connection (the edge is
/// dropped at load), so both leave the delay at its creation argument. True only for a source pdlang knows
/// to have signal outlets only (a lowered signal class other than the signal -> control ones); every other
/// edge into `delread~` keeps its refusal.
pub(super) fn delread_dropped_signal_edge(patch: &Patch, e: &pdparse::Edge) -> bool {
    if e.dst_inlet != InletIdx::new(0) {
        return false;
    }
    match patch.nodes.iter().find(|m| m.index == e.src_node) {
        Some(src) => {
            src.kind == pdparse::NodeKind::Object
                && pdlang_control::control::is_signal_only_outlet_class(&src.name)
        }
        None => false,
    }
}

/// The cause a refusal of the per-graph retry gives when a signal send's input chain holds a delay-line object in a
/// patch with cascaded delay lines; [`DelayPlan::build`] keeps that refusal over the first pass's by its `id`.
const CASCADE_SEND_READ_CAUSE: &str =
    "the order of that read against the signal send's var read is not modelled";

/// The `id` of the refusals of a delay-line read feeding another table's writer (the read/write order of cascaded
/// delay lines in hvcc's schedule), which [`DelayPlan::build`] retries in hvcc's per-graph order.
const CASCADE_ORDER_ID: &str = "CASCADE_ORDER";

impl DelayPlan {
    /// Whether signal `s` reads a delay line: it holds a `delread~`, `vd~` or `delread4~` node of this plan.
    pub(super) fn reads_in(&self, s: &super::Signal) -> bool {
        self.readers
            .iter()
            .map(|r| r.node)
            .chain(self.vds.iter().map(|v| v.node))
            .any(|n| s.find(super::node_key(n)).is_some())
    }

    pub(super) fn build(patch: &Patch) -> Result<DelayPlan, Diag> {
        let plan = Self::build_retry(patch)?;
        plan.nowriter
            .iter()
            .cloned()
            .for_each(pdlang_control::control::warn::emit);
        Ok(plan)
    }

    fn build_retry(patch: &Patch) -> Result<DelayPlan, Diag> {
        match Self::build_in(patch, false) {
            // A cascaded / cross-coupled shape the historical rules refuse is tried in
            // hvcc's per-graph order (`hv_delay_seq`, the model a delay line inside a sub-patch takes). hvcc orders the
            // ROOT graph with the same `order_signal_objects` it uses for a sub-canvas (quotes95d DF09 DF10); the model
            // refuses with its cause any shape it does not prove. In hvcc mode a shape that still fails keeps the
            // historical text; in libpd / pdlang mode, where the retry orders the reads by Pd's sort, the retry's own
            // cause is the reason (the historical text names hvcc's schedule).
            Err(e) if e.is_any(&[CASCADE_ORDER_ID, "CASCADE_SEND_READ_CAUSE"]) => {
                // A refusal of the retry that names its own cause (an `s~` chain holding a delay-line object) is
                // the more specific text; every other failure keeps the historical one.
                Self::build_in(patch, true).map_err(|e2| {
                    if patch.compat.rules().refusal_text() == RefusalText::PdMode
                        || e2.is("CASCADE_SEND_READ_CAUSE")
                    {
                        e2
                    } else {
                        e
                    }
                })
            }
            r => r,
        }
    }

    /// The phases below, in order.
    fn build_in(patch: &Patch, force_hv: bool) -> Result<DelayPlan, Diag> {
        use std::collections::HashSet;
        let mut plan = DelayPlan::default();
        let mut coupled: Vec<usize> = Vec::new();
        let hv_mode = Self::build_hv_mode(patch, force_hv, &mut coupled)?;
        let mut nodes: Vec<&pdparse::Node> = patch.nodes.iter().collect();
        nodes.sort_by_key(|n| n.index);
        Self::build_writers(patch, &mut plan, &nodes, hv_mode)?;
        Self::build_delreads(patch, &mut plan, &nodes)?;
        let bare = Self::build_bare(&plan, &nodes)?;
        Self::build_vds(patch, &mut plan, &nodes, &bare)?;
        if plan.tables.is_empty() {
            return Ok(plan);
        }
        Self::build_unread(&plan)?;
        let ancestors = |start: usize| Self::build_ancestors(patch, start);
        let anc: Vec<HashSet<usize>> = plan.tables.iter().map(|t| ancestors(t.writer)).collect();
        if hv_mode {
            Self::build_hv_order(patch, &mut plan, &anc)?;
            if !coupled.is_empty() {
                pdlang_control::control::warn::emit(Self::bus_order_warning(
                    patch, &plan, &coupled,
                ));
            }
            return Ok(plan);
        }
        Self::build_reader_order(&mut plan, &anc)?;
        Self::build_vd_order(patch, &mut plan, &anc)?;
        plan.check_pd_order()?;
        Ok(plan)
    }

    /// `build_in` phase 1: hv mode (the per-graph order) and its refusals. In hvcc mode the signal send / receive / throw /
    /// catch objects beside a delay line inside a signal sub-patch that share a signal path with a delay-line object
    /// are pushed on `coupled` (their order against the delay lines is assumed, warned once the plan is built); the
    /// `tabwrite~` / `tabread~` / `tabread4~` objects there are not (docs/DESIGN-delay.md section 13).
    fn build_hv_mode(
        patch: &Patch,
        force_hv: bool,
        coupled: &mut Vec<usize>,
    ) -> Result<bool, Diag> {
        // A delay-line object inside a signal sub-patch takes hvcc's per-graph
        // order (`hv_delay_seq`); every other patch keeps the historical rules below unchanged.
        let hv_mode = force_hv
            || patch.nodes.iter().any(|n| {
                pdlang_control::control::SIGSUB_DELAY_CLASSES.contains(&n.name.as_str())
                    && patch
                        .nesting
                        .get(&n.index)
                        .map(|d| d.0 > 1)
                        .unwrap_or(false)
            });
        if hv_mode {
            // When every signal send / receive is inside a sub-canvas,
            // `SendRecvPlan::sub_graph_reads` orders them (or refuses with its cause); a connected `s~` leaf that
            // decides a delay-line order is a var leaf of `HvGraphs::before` in hvcc mode (the pd modes order the delay
            // reads by Pd's sort, `pd_writer_first`).
            let sr_all_sub = patch
                .nodes
                .iter()
                .filter(|n| sendrecv_class(&n.name).is_some())
                .all(|n| n.index.untyped() / pdparse::SUB_BASE != 0);
            // Cascaded lines forced into the per-graph order (`force_hv`) with NO delay-line
            // object inside a sub-patch and every signal send / receive at the ROOT: the var leaves sit after every kept
            // leaf of the root dict (quotes96 VS06 VS07 VS08), so they never decide a delay read's order -- unless an
            // `s~`'s input chain holds a delay-line object, which stays refused (below).
            let sub_delay = patch.nodes.iter().any(|n| {
                pdlang_control::control::SIGSUB_DELAY_CLASSES.contains(&n.name.as_str())
                    && patch
                        .nesting
                        .get(&n.index)
                        .map(|d| d.0 > 1)
                        .unwrap_or(false)
            });
            let sr_all_root = patch
                .nodes
                .iter()
                .filter(|n| sendrecv_class(&n.name).is_some())
                .all(|n| n.index.untyped() / pdparse::SUB_BASE == 0);
            let root_vars = force_hv && !sub_delay && sr_all_root;
            if root_vars {
                Self::build_hv_root_vars(patch)?;
            }
            // In libpd / pdlang mode the reference is Pd, and hvcc's per-graph schedule of the other objects does not
            // apply: the delay reads take Pd's DSP sort against their writers (`pd_writer_first`), the signal sends /
            // receives theirs (`SendRecvPlan::pd_reads`) and the signal table readers and writers theirs
            // (eval/tabsig.rs, `pd_dsp_order_tab`), all from Pd's one sort. The per-sample body runs the delay reads
            // and writes in `hv_delay_seq`'s order (with Pd's `writer_first`), and a pd-mode `tabwrite~` records last
            // in the sample, after every delay read and write; a reader of its table must run before it in Pd's
            // order (or see the whole tick, `tabw_early_readers`), and a `tabreceive~` takes its `tabsend~`'s input
            // directly or a tick late (`tabsend_runs_first`). So where a signal path joins a delay-line object and a
            // table object, the data dependence orders them in the sample as Pd's sort does, and where none does,
            // neither can change a value the other reads within the tick (docs/DESIGN-delay.md section 12).
            if patch.compat.rules().kernels() == Kernels::Pd {
                return Ok(hv_mode);
            }
            let others: Vec<&pdparse::Node> = patch
                .nodes
                .iter()
                .filter(|n| {
                    HV_SEQ_OTHER_ORDER.contains(&n.name.as_str())
                        && !((sr_all_sub || root_vars)
                            && (if root_vars {
                                sendrecv_class(&n.name).is_some()
                            } else {
                                pdlang_control::control::SIGSUB_SENDRECV_CLASSES
                                    .contains(&n.name.as_str())
                            }))
                })
                .collect();
            if !others.is_empty() {
                // hvcc mode: an `expr~` (pd2hv's `__expr~`, kept in place), a `tabosc4~` and the other signal
                // table objects but `tabwrite~` / `tabread~` / `tabread4~` beside such a delay line stay refused;
                // only the signal send / receive / throw / catch objects and those three table objects are measured.
                if let Some(x) = others.iter().find(|n| {
                    sendrecv_class(&n.name).is_none() && !HV_TABLE_ORDER.contains(&n.name.as_str())
                }) {
                    return Err(diag!(
                        "{} (node {}): a patch with a delay line inside a signal sub-patch AND a signal \
                         send / receive / throw / catch / table object is not lowered: their relative order \
                         in hvcc's per-graph schedule is not modelled",
                        x.name, x.index
                    ).at_node(x.index, &x.name));
                }
                // The signal bus objects compile: the delay-line reads and writes keep their own graph's order
                // (`hv_delay_seq`; a bus object that is a leaf deciding it is refused there, `HvGraphs::before`) and
                // each bus object its own model's (`SendRecvPlan`). The two orders meet only where a signal path
                // joins a delay-line object and a bus object: those objects are `coupled`, and their order against
                // the delay lines is assumed (warned). One that shares no path with a delay-line object cannot change
                // a value through it, nor the delay lines its value.
                // The table objects are not assumed: a `tabwrite~` and a `tabread~` / `tabread4~` touch only their
                // table and the delay-line objects only their lines, so the two orders meet only along a signal
                // path, which the per-sample body follows as a data dependence; the writer's place against its
                // readers is hvcc's (`hv_tabw_table`, `HvGraphs::before`), and the one place the body's emission
                // order could break it (a writer stored after the delay-line block although a reader of its table
                // feeds a delay-line object) is refused there.
                coupled.extend(
                    others
                        .iter()
                        .filter(|n| sendrecv_class(&n.name).is_some())
                        .filter(|n| Self::delay_coupled(patch, n.index.untyped()))
                        .map(|n| n.index.untyped()),
                );
            }
        }
        Ok(hv_mode)
    }

    /// Whether a delay-line object lies on a directed path (any connection) into or out of node `x`.
    fn delay_coupled(patch: &Patch, x: usize) -> bool {
        use std::collections::HashSet;
        let is_delay = |i: usize| {
            patch
                .node(NodeId::from_untyped(i))
                .map(|n| pdlang_control::control::SIGSUB_DELAY_CLASSES.contains(&n.name.as_str()))
                .unwrap_or(false)
        };
        for fwd in [false, true] {
            let mut seen: HashSet<usize> = HashSet::new();
            let mut st = vec![x];
            while let Some(y) = st.pop() {
                for e in patch.edges.iter() {
                    let (from, to) = if fwd {
                        (e.src_node, e.dst_node)
                    } else {
                        (e.dst_node, e.src_node)
                    };
                    if from == NodeId::from_untyped(y) && seen.insert(to.untyped()) {
                        if is_delay(to.untyped()) {
                            return true;
                        }
                        st.push(to.untyped());
                    }
                }
            }
        }
        false
    }

    /// hvcc mode: the `unproven-signal-order` warning for the signal bus objects `coupled` to a delay line inside a
    /// signal sub-patch (`build_hv_mode`), naming them and the delay-line order the plan took.
    fn bus_order_warning(
        patch: &Patch,
        plan: &DelayPlan,
        coupled: &[usize],
    ) -> pdlang_control::control::warn::Warning {
        let box_of = |i: usize| {
            format!(
                "`{}` (node {})",
                patch
                    .node(NodeId::from_untyped(i))
                    .map(|n| n.name.as_str())
                    .unwrap_or(""),
                i
            )
        };
        let ops: Vec<usize> = plan
            .hv_seq
            .iter()
            .flatten()
            .map(|o| match o {
                DelOp::Read(n) => *n,
                DelOp::Write(t) => plan.tables[*t].writer,
            })
            .collect();
        let seq: Vec<String> = ops.iter().map(|n| box_of(*n)).collect();
        // Placed at the first delay-line object of the order, so its sub-patch's boxes read as objects there.
        let first = ops.first().copied().unwrap_or(coupled[0]);
        pdlang_control::control::warn::Warning::new(
            pdlang_control::control::warn::UNPROVEN_SIGNAL_ORDER,
            Some(NodeId::from_untyped(first)),
            format!(
                "{} (node {}): this delay line inside a signal sub-patch shares a signal path with the signal send / \
                 receive object{} {}, whose order against it in hvcc's per-graph schedule is not proven; pdlang \
                 assumes the delay-line reads and writes run in their graph's order ({}) and each send / receive \
                 in its own model's order, so a value may differ from hvcc's by one block",
                patch.node(NodeId::from_untyped(first)).map(|n| n.name.as_str()).unwrap_or(""),
                first,
                if coupled.len() > 1 { "s" } else { "" },
                coupled
                    .iter()
                    .map(|i| box_of(*i))
                    .collect::<Vec<_>>()
                    .join(", "),
                seq.join(", then ")
            ),
        )
        .about(patch.node(NodeId::from_untyped(first)).map(|n| n.name.as_str()).unwrap_or(""))
    }

    /// `build_hv_mode`'s root-vars refusal, called where it stood.
    fn build_hv_root_vars(patch: &Patch) -> Result<(), Diag> {
        use std::collections::HashSet;
        for s in patch.nodes.iter().filter(|n| {
            sendrecv_class(&n.name) == Some(true)
                && patch.edges.iter().any(|e| e.dst_node == n.index)
        }) {
            // the delay-line objects among the input-chain ancestors of this send
            let mut seen: HashSet<usize> = HashSet::new();
            let mut st = vec![s.index];
            while let Some(x) = st.pop() {
                for e in patch.edges.iter().filter(|e| e.dst_node == x) {
                    if seen.insert(e.src_node.untyped()) {
                        st.push(e.src_node);
                    }
                }
            }
            if let Some(d) = patch.nodes.iter().find(|m| {
                seen.contains(&m.index.untyped())
                    && (pdlang_control::control::SIGSUB_DELAY_CLASSES.contains(&m.name.as_str()))
            }) {
                return Err(diag!(
                            "{} (node {}): its input chain holds the delay-line object node {} in a patch with cascaded \
                             delay lines: {}",
                            s.name, s.index, d.index, CASCADE_SEND_READ_CAUSE
                        ).at_node(s.index, &s.name)
                .code(Code::DelayLine)
                .id("CASCADE_SEND_READ_CAUSE"));
            }
        }
        Ok(())
    }

    /// `build_in` phase 2: the delwrite~ tables.
    fn build_writers(
        patch: &Patch,
        plan: &mut DelayPlan,
        nodes: &[&pdparse::Node],
        hv_mode: bool,
    ) -> Result<(), Diag> {
        for n in nodes {
            #[allow(clippy::single_match)]
            match n.name.as_str() {
                "delwrite~" => {
                    // The pd modes make every table Pd's line (`build_delreads`), whatever `hv_mode` says of the
                    // order, so they take Pd's creation args too.
                    let (name, wms) =
                        if PD_DELAY_LOWERED && patch.compat.rules().kernels() == Kernels::Pd {
                            pd_numeric_name(patch, n)?;
                            delwrite_args_pd(n)?
                        } else {
                            delay_args(n)?
                        };
                    if let Some(t) = plan.tables.iter().find(|t| t.name == name) {
                        return Err(diag!(
                            "delwrite~ (node {}) table `{}` is already written by delwrite~ \
                             (node {}): two delwrite~ with one name are not supported",
                            n.index,
                            name,
                            t.writer
                        )
                        .at_node(n.index, "delwrite~")
                        .code(Code::DelayLine));
                    }
                    Self::build_writer_edges(patch, n)?;
                    // SEVERAL signal connections into the inlet are summed as
                    // for every other inlet. hvcc's delwrite~ is a `__graph` whose single `inlet~ -~>` feeds
                    // `__tabwrite~f` (quotes95d DF01); `cascade_expansion` folds the inlet's signal connections
                    // left to right into `__add~f`s in list order, descending into graphs (DF04), and the list
                    // order is the connect order as permuted by the reduce of the sources (DF06 DF07 DF08) --
                    // exactly the order `resolve_signal` -> `InletOrder` already replays for every inlet (the
                    // writer's input is resolved through it, build.rs). The sum is evaluated before the write
                    // (DF09 DF10), so a `delread~` / `vd~` among the sources is the "read before write" case
                    // `read_first` already marks. What stays refused: no connection at all, and a connection
                    // repeated from one source outlet (a repeated `#X connect`; hvcc's treatment is not proven).
                    // In the pd modes an unconnected delwrite~ writes Pd's zeros (its inlet's zero vector,
                    // `resolve_signal` of an inlet with no connection), so its readers read 0.
                    let ins = patch.edges.iter().filter(|e| e.dst_node == n.index).count();
                    if ins == 0 && patch.compat.rules().graph_rules() == GraphRules::Hvcc {
                        return Err(diag!(
                            "delwrite~ (node {}) has 0 connections into its inlet: an unconnected \
                             delwrite~ is unverified (exactly one connection, or a fan-in of \
                             several, is lowered)",
                            n.index
                        )
                        .at_node(n.index, "delwrite~"));
                    }
                    // (hvcc sums a repeated connection twice, measured, and the hv-mode path below lowers it that
                    // way; outside it the refusal stays because
                    // `tests::delay_hard_errors` pins the repeated connection as an error.)
                    if let Some((i, e)) = patch
                        .edges
                        .iter()
                        .filter(|e| e.dst_node == n.index)
                        .enumerate()
                        .find(|(i, e)| {
                            !hv_mode
                                && patch
                                    .edges
                                    .iter()
                                    .filter(|f| f.dst_node == n.index)
                                    .take(*i)
                                    .any(|f| {
                                        f.src_node == e.src_node && f.src_outlet == e.src_outlet
                                    })
                        })
                    {
                        return Err(diag!(
                            "delwrite~ (node {}) has the connection from node {} outlet {} \
                             repeated (connection {} of {}): a repeated connection is not \
                             lowered (exactly one connection per source outlet is supported)",
                            n.index,
                            e.src_node,
                            e.src_outlet,
                            i + 1,
                            ins
                        )
                        .at_node(n.index, "delwrite~"));
                    }
                    let bs = if patch.compat.rules().graph_rules() == GraphRules::Pd {
                        super::unit::region::sub_tick_of_canvas(
                            patch,
                            n.index.untyped() / pdparse::SUB_BASE,
                        )
                        .map_or(64, |b| b as u32)
                    } else {
                        64
                    };
                    plan.tables.push(DelayTable {
                        writer: n.index.untyped(),
                        name,
                        wms,
                        bare: None,
                        pd: false,
                        bs,
                    });
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// `build_writers`' edge refusals, called where they stood.
    fn build_writer_edges(patch: &Patch, n: &pdparse::Node) -> Result<(), Diag> {
        for e in patch.edges.iter() {
            if e.src_node == n.index {
                return Err(diag!(
                    "delwrite~ (node {}) has an outgoing edge (outlet {} -> node {}): \
                                 delwrite~ has no outlet",
                    n.index,
                    e.src_outlet,
                    e.dst_node
                )
                .at_node(n.index, "delwrite~"));
            }
            if e.dst_node == n.index && e.dst_inlet != InletIdx::new(0) {
                return Err(diag!(
                    "delwrite~ (node {}) inlet {} is connected: delwrite~ has one \
                                 signal inlet",
                    n.index,
                    e.dst_inlet
                )
                .at_node(n.index, "delwrite~")
                .code(Code::HvccPort));
            }
        }
        Ok(())
    }

    /// `build_in` phase 3: pd-mode tables and the delread~ readers.
    fn build_delreads(
        patch: &Patch,
        plan: &mut DelayPlan,
        nodes: &[&pdparse::Node],
    ) -> Result<(), Diag> {
        // Under `-fcompat=libpd` / `pdlang` a table takes Pd's buffer and its delread~ Pd's
        // delay rule (`pd_delay_samples`). A table a vd~ / delread4~ reads too (its vd~ is Pd's
        // `sigvd_perform`, `PdVd`). Pd's DSP sort: `pd_writer_first`.
        let pd_mode = PD_DELAY_LOWERED && patch.compat.rules().table_model() == TableModel::Pd;
        if pd_mode {
            for t in plan.tables.iter_mut() {
                t.pd = true;
            }
        }
        for n in nodes {
            if n.name != "delread~" {
                continue;
            }
            pd_numeric_name(patch, n)?;
            if pd_mode && Self::build_zero_delread(patch, plan, n)? {
                continue;
            }
            let pd_table = pd_mode
                && n.args
                    .first()
                    .and_then(|a| match a {
                        pdparse::Arg::Sym(s) => plan.tables.iter().find(|t| t.name == *s),
                        _ => None,
                    })
                    .map(|t| t.pd)
                    .unwrap_or(false);
            let (name, rms) = if pd_table {
                delread_args_pd(n)?
            } else {
                delay_args(n)?
            };
            // A pd-mode table's reader, or (hvcc mode, `!pd_mode`) any reader, the run-time queue drives.
            let queued =
                (pd_table || !pd_mode) && pdlang_control::control::q_delread_target(patch, n);
            Self::build_delread_edges(patch, n, queued)?;
            let table = plan
                .tables
                .iter()
                .position(|t| t.name == name)
                .ok_or_else(|| {
                    diag!(
                        "delread~ (node {}) reads table `{}` but no delwrite~ writes it",
                        n.index,
                        name
                    )
                    .at_node(n.index, "delread~")
                    .code(Code::DelayLine)
                })?;
            let wms = plan.tables[table].wms;
            // Pd mode clamps a delay longer than the line to the line (d_delay.c:246-247).
            if rms > wms && !pd_table {
                return Err(diag!(
                    "delread~ (node {}) delay {} ms is longer than its delwrite~ `{}` ({} ms): \
                     not supported (hvcc's head wraps the u32 and asserts)",
                    n.index,
                    rms,
                    name,
                    wms
                )
                .at_node(n.index, "delread~")
                .code(Code::DelayLine));
            }
            let pd = if pd_table {
                Some(PdRead {
                    ms: rms,
                    writer_first: pd_writer_first(
                        patch,
                        plan.tables[table].writer,
                        n.index.untyped(),
                    )?,
                    bs: plan.tables[table].bs,
                    queued,
                })
            } else {
                None
            };
            plan.readers.push(DelayReader {
                node: n.index.untyped(),
                table,
                rms,
                read_first: false,
                pd,
                hv_queued: queued && !pd_table,
            });
        }
        Ok(())
    }

    /// `build_delreads` in the pd modes: whether `delread~` `n` reads a line no `delwrite~` writes (a named one, or the
    /// empty name), made a zero read. Its delay time and edges take a pd-mode reader's checks, but a named reader
    /// with no delay time keeps `delay_args`'s refusal and a delay-time message stays refused; a `$` name keeps its own.
    fn build_zero_delread(
        patch: &Patch,
        plan: &mut DelayPlan,
        n: &pdparse::Node,
    ) -> Result<bool, Diag> {
        let name = match n.args.first() {
            Some(pdparse::Arg::Sym(s)) if !s.contains('$') => s.clone(),
            _ if pd_empty_name(patch, n) => String::new(),
            _ => return Ok(false),
        };
        if plan.tables.iter().any(|t| t.name == name) {
            return Ok(false);
        }
        if n.args.len() < 2 {
            delay_args(n)?;
        }
        let mut probe = n.clone();
        probe.args[0] = pdparse::Arg::Sym("-".to_string());
        delread_args_pd(&probe)?;
        Self::build_delread_edges(patch, n, false)?;
        plan.zero_reads.push(n.index.untyped());
        if !name.is_empty() {
            plan.nowriter.push(nowriter_warning(n, &name));
        }
        Ok(true)
    }

    /// `build_delreads`' edge refusals, called where they stood. `queued`: a pd-mode reader the run-time queue
    /// drives, whose control edges into inlet 0 are its delay-time messages.
    fn build_delread_edges(patch: &Patch, n: &pdparse::Node, queued: bool) -> Result<(), Diag> {
        for e in patch.edges.iter() {
            if e.dst_node == n.index && delread_dropped_signal_edge(patch, e) {
                continue;
            }
            if queued
                && e.dst_node == n.index
                && e.dst_inlet == InletIdx::new(0)
                && pdlang_control::control::pd_ctl_edge(patch, e)
            {
                continue;
            }
            if e.dst_node == n.index {
                return Err(diag!(
                    "delread~ (node {}) has an incoming edge (from node {} into inlet {}): \
                         runtime delay-time messages are not supported (no control scheduler)",
                    n.index,
                    e.src_node,
                    e.dst_inlet
                )
                .at_node(n.index, "delread~")
                .code(Code::DelayLine));
            }
            if e.src_node == n.index && e.src_outlet != OutletIdx::new(0) {
                return Err(diag!(
                    "delread~ (node {}) outlet {} is connected: delread~ has one outlet",
                    n.index,
                    e.src_outlet
                )
                .at_node(n.index, "delread~"));
            }
        }
        Ok(())
    }

    /// `build_in` phase 4: the bare `table`s a vd~ may read.
    fn build_bare(
        plan: &DelayPlan,
        nodes: &[&pdparse::Node],
    ) -> Result<Vec<(String, usize)>, Diag> {
        // Bare `table <name> <n>` objects: only as the zero table of a
        // vd~ with no delwrite~ (verbatim test-vd.pd). A bare table that shares
        // its name with a delwrite~'s `del-<name>` table is unverified.
        let mut bare: Vec<(String, usize)> = Vec::new();
        for n in nodes {
            if n.name != "table" {
                continue;
            }
            if let Some(pdparse::Arg::Sym(tn)) = n.args.first() {
                if let Some(t) = plan
                    .tables
                    .iter()
                    .find(|t| format!("del-{}", t.name) == *tn)
                {
                    return Err(diag!(
                        "table (node {}) `{}` has the name of delwrite~ (node {})'s table: \
                         two tables with one name are not supported (unverified)",
                        n.index,
                        tn,
                        t.writer
                    )
                    .at_node(n.index, "table"));
                }
                bare.push((tn.clone(), n.index.untyped()));
            }
        }
        Ok(bare)
    }

    /// `build_in` phase 5: the vd~ / delread4~ readers (and the bare tables they read).
    fn build_vds(
        patch: &Patch,
        plan: &mut DelayPlan,
        nodes: &[&pdparse::Node],
        bare: &[(String, usize)],
    ) -> Result<(), Diag> {
        for n in nodes {
            if n.name != "vd~" && n.name != "delread4~" {
                continue;
            }
            pd_numeric_name(patch, n)?;
            let empty = pd_empty_name(patch, n);
            let name = if empty { String::new() } else { vd_name(n)? };
            for e in patch.edges.iter() {
                if e.dst_node == n.index && e.dst_inlet != InletIdx::new(0) {
                    return Err(diag!(
                        "{} (node {}) inlet {} is connected: {} has one signal inlet",
                        n.name,
                        n.index,
                        e.dst_inlet,
                        n.name
                    )
                    .at_node(n.index, &n.name)
                    .code(Code::HvccPort));
                }
                if e.src_node == n.index && e.src_outlet != OutletIdx::new(0) {
                    return Err(diag!(
                        "{} (node {}) outlet {} is connected: {} has one outlet",
                        n.name,
                        n.index,
                        e.src_outlet,
                        n.name
                    )
                    .at_node(n.index, &n.name));
                }
            }
            // An unconnected delay-time inlet is a zero delay (resolve.rs, quotes86 DL20).
            let ins = patch.edges.iter().filter(|e| e.dst_node == n.index).count();
            if ins > 1 {
                return Err(diag!(
                    "{} (node {}) has {} connections into its delay-time inlet: fan-in into \
                     vd~ is not verified",
                    n.name,
                    n.index,
                    ins
                )
                .at_node(n.index, &n.name));
            }
            // The pd modes: a line no `delwrite~` writes reads 0 (Pd's zero vector). A `table del-<name>` beside it
            // plays no part in Pd: it stays the control table it is, not hvcc's zero table.
            let table = match plan.tables.iter().position(|t| t.name == name) {
                Some(ti) => ti,
                None if pd_tables(patch) => {
                    plan.zero_reads.push(n.index.untyped());
                    if !empty {
                        plan.nowriter.push(nowriter_warning(n, &name));
                    }
                    continue;
                }
                None => Self::build_vd_bare(patch, plan, n, &name, bare)?,
            };
            // On a pd-mode table, Pd's order of this reader against the delwrite~ (`written` is set
            // below, once pdlang's per-sample order is known).
            let pd = if plan.tables[table].pd {
                Some(PdVd {
                    writer_first: pd_writer_first(
                        patch,
                        plan.tables[table].writer,
                        n.index.untyped(),
                    )?,
                    written: false,
                    // `-fprecision=single` takes the binary32 kernel in libpd mode too.
                    float: patch.compat.rules().faster_kernel(FasterKernel::VdFloat)
                        || single_precision(),
                })
            } else {
                None
            };
            // A canvas below one tick takes either order: `pd_vd_ir` reads with `zerodel` 0 (writer first) or `N`
            // (`docs/DESIGN-block-unit.md` "BT5b4d"); a writer-first reader that pdlang would evaluate before the write
            // is refused by `check_pd_order`.
            plan.vds.push(VdReader {
                node: n.index.untyped(),
                table,
                pd,
            });
        }
        Ok(())
    }

    /// `build_vds`'s bare-table resolution (a vd~ with no delwrite~ table), called where it stood.
    #[allow(clippy::ptr_arg)]
    fn build_vd_bare(
        patch: &Patch,
        plan: &mut DelayPlan,
        n: &pdparse::Node,
        name: &String,
        bare: &[(String, usize)],
    ) -> Result<usize, Diag> {
        let tn = format!("del-{}", name);
        let b = bare.iter().find(|(b, _)| *b == tn).map(|(_, i)| *i);
        Ok(
            match b.and_then(|bi| patch.node(NodeId::from_untyped(bi))) {
                Some(bn) => {
                    let size = match bn.args.as_slice() {
                        [_, pdparse::Arg::Num(x)]
                            if *x >= 1.0 && x.fract() == 0.0 && *x <= DELAY_MAX_CAP as f64 =>
                        {
                            *x as u32
                        }
                        _ => {
                            return Err(diag!(
                                "table (node {}) `{}` read by {} (node {}): only `table \
                                         <name> <size>` with a constant integer size in [1, {}] \
                                         is supported",
                                bn.index,
                                tn,
                                n.name,
                                n.index,
                                DELAY_MAX_CAP
                            )
                            .at_node(bn.index, "table"))
                        }
                    };
                    if patch
                        .edges
                        .iter()
                        .any(|e| e.src_node == bn.index || e.dst_node == bn.index)
                    {
                        return Err(diag!(
                            "table (node {}) `{}` is connected: messages to tables are \
                                     not supported (no control scheduler)",
                            bn.index,
                            tn
                        )
                        .at_node(bn.index, "table"));
                    }
                    match plan
                        .tables
                        .iter()
                        .position(|t| t.writer == bn.index.untyped())
                    {
                        Some(ti) => ti,
                        None => {
                            plan.tables.push(DelayTable {
                                writer: bn.index.untyped(),
                                name: name.clone(),
                                wms: 0.0,
                                bare: Some(size),
                                pd: false,
                                bs: 64,
                            });
                            plan.tables.len() - 1
                        }
                    }
                }
                None => {
                    return Err(diag!(
                        "{} (node {}) reads table `{}` but no delwrite~ writes it (and \
                                 there is no `table del-{} <size>`)",
                        n.name,
                        n.index,
                        name,
                        name
                    )
                    .at_node(n.index, &n.name)
                    .code(Code::DelayLine))
                }
            },
        )
    }

    /// `build_in` phase 6: every table has a reader.
    fn build_unread(plan: &DelayPlan) -> Result<(), Diag> {
        for (ti, t) in plan.tables.iter().enumerate() {
            if !plan.readers.iter().any(|r| r.table == ti)
                && !plan.vds.iter().any(|v| v.table == ti)
            {
                return Err(diag!(
                    "delwrite~ (node {}) table `{}` has no delread~ / vd~: not supported \
                     (unverified)",
                    t.writer,
                    t.name
                )
                .at_node(NodeId::from_untyped(t.writer), "delwrite~")
                .code(Code::DelayLine)
                .id("DELWRITE_UNREAD")
                .of_table(&t.name));
            }
        }
        Ok(())
    }

    /// The nodes node `start` reaches backward: its input chain. In hvcc mode every edge counts. In libpd / pdlang
    /// mode only Pd's DSP connections ([`pd_dsp_edge`]) do: a reader that reaches a writer only through a control
    /// path (`delread~` -> `snapshot~` -> `sig~` -> `delwrite~`) is not pulled by that write's input in the sample and
    /// is ordered against it by Pd's sort alone.
    fn build_ancestors(patch: &Patch, start: usize) -> std::collections::HashSet<usize> {
        use std::collections::HashSet;
        let pd = patch.compat.rules().order_rules() == OrderRules::Pd;
        let mut seen: HashSet<usize> = HashSet::new();
        let mut stack = vec![start];
        while let Some(x) = stack.pop() {
            for e in patch
                .edges
                .iter()
                .filter(|e| e.dst_node == NodeId::from_untyped(x) && (!pd || pd_dsp_edge(patch, e)))
            {
                if seen.insert(e.src_node.untyped()) {
                    stack.push(e.src_node.untyped());
                }
            }
        }
        seen
    }

    /// `build_in` phase 7 (hv mode): every read / write in hvcc's per-graph order.
    #[allow(clippy::needless_borrow)]
    fn build_hv_order(
        patch: &Patch,
        plan: &mut DelayPlan,
        anc: &[std::collections::HashSet<usize>],
    ) -> Result<(), Diag> {
        use std::collections::HashSet;
        let ancestors = |start: usize| Self::build_ancestors(patch, start);
        // Every read / write in hvcc's order (cascades and cross-coupled lines
        // included); only a vd~ whose delay time depends on a delay read stays refused.
        let readers_nodes: HashSet<usize> = plan
            .readers
            .iter()
            .map(|r| r.node)
            .chain(plan.vds.iter().map(|v| v.node))
            .collect();
        for v in plan.vds.iter() {
            if let Some(r) = ancestors(v.node).iter().find(|x| readers_nodes.contains(x)) {
                return Err(diag!(
                    "vd~ (node {}) delay time depends on the delay-line read (node {}): that \
                         schedule is not verified",
                    v.node,
                    r
                )
                .at_node(NodeId::from_untyped(v.node), "vd~")
                .code(Code::DelayLine));
            }
        }
        // pd-mode readers are sequenced in Pd's order against their writers.
        let pd_wf: std::collections::HashMap<usize, bool> = plan
            .readers
            .iter()
            .filter_map(|r| r.pd.map(|p| (r.node, p.writer_first)))
            .chain(
                plan.vds
                    .iter()
                    .filter_map(|v| v.pd.map(|p| (v.node, p.writer_first))),
            )
            .collect();
        let seq = hv_delay_seq(patch, &plan, &anc, &pd_wf)?;
        for r in plan.readers.iter_mut() {
            let wi = seq.iter().position(|o| *o == DelOp::Write(r.table));
            let ri = seq.iter().position(|o| *o == DelOp::Read(r.node));
            r.read_first = matches!((ri, wi), (Some(a), Some(b)) if a < b);
        }
        for v in plan.vds.iter_mut() {
            let wi = seq.iter().position(|o| *o == DelOp::Write(v.table));
            let ri = seq.iter().position(|o| *o == DelOp::Read(v.node));
            if let Some(p) = v.pd.as_mut() {
                p.written = matches!((ri, wi), (Some(a), Some(b)) if b < a);
            }
        }
        plan.hv_seq = Some(seq);
        plan.check_pd_order()?;
        Ok(())
    }

    /// `build_in` phase 8: the delread~ order against the writers (historical rules).
    fn build_reader_order(
        plan: &mut DelayPlan,
        anc: &[std::collections::HashSet<usize>],
    ) -> Result<(), Diag> {
        for r in plan.readers.iter_mut() {
            for (ti, a) in anc.iter().enumerate() {
                if !a.contains(&r.node) {
                    continue;
                }
                if ti == r.table {
                    r.read_first = true;
                } else {
                    return Err(diag!(
                        "delread~ (node {}) of table `{}` feeds delwrite~ (node {}) of table \
                         `{}`: the read/write order of cascaded delay lines in hvcc's schedule \
                         is not verified",
                        r.node,
                        plan.tables[r.table].name,
                        plan.tables[ti].writer,
                        plan.tables[ti].name
                    )
                    .at_node(NodeId::from_untyped(r.node), "delread~")
                    .id(CASCADE_ORDER_ID));
                }
            }
        }
        Ok(())
    }

    /// `build_in` phase 9: the vd~ order against the writers (historical rules) and its pd-mode `written` flag.
    fn build_vd_order(
        patch: &Patch,
        plan: &mut DelayPlan,
        anc: &[std::collections::HashSet<usize>],
    ) -> Result<(), Diag> {
        use std::collections::HashSet;
        let ancestors = |start: usize| Self::build_ancestors(patch, start);
        // vd~: hvcc's order verified (generated process(),
        // `harness/testdata/vd/`) for a vd~ outside every writer's input chain (read
        // after all writes) and for a vd~ in ITS OWN writer's chain (feedback:
        // read before the write). A vd~ in another table's writer chain, or a
        // vd~ whose delay-time chain contains a delay-line read, is unverified.
        let readers_nodes: HashSet<usize> = plan
            .readers
            .iter()
            .map(|r| r.node)
            .chain(plan.vds.iter().map(|v| v.node))
            .collect();
        for v in plan.vds.iter() {
            for (ti, a) in anc.iter().enumerate() {
                if a.contains(&v.node) && v.table != ti {
                    return Err(diag!(
                        "vd~ (node {}) feeds delwrite~ (node {}) of table `{}`, not its own \
                         table: the read/write order of cascaded delay lines in hvcc's schedule \
                         is not verified",
                        v.node,
                        plan.tables[ti].writer,
                        plan.tables[ti].name
                    )
                    .at_node(NodeId::from_untyped(v.node), "vd~")
                    .id(CASCADE_ORDER_ID));
                }
            }
            if let Some(r) = ancestors(v.node).iter().find(|x| readers_nodes.contains(x)) {
                return Err(diag!(
                    "vd~ (node {}) delay time depends on the delay-line read (node {}): that \
                     schedule is not verified",
                    v.node,
                    r
                )
                .at_node(NodeId::from_untyped(v.node), "vd~")
                .code(Code::DelayLine));
            }
        }
        // A vd~ in its own writer's input chain is evaluated before the write (the hvcc order above).
        for v in plan.vds.iter_mut() {
            let first = anc[v.table].contains(&v.node);
            if let Some(p) = v.pd.as_mut() {
                p.written = !first;
            }
        }
        Ok(())
    }

    /// The pd modes' flat order (no `hv_seq`): an `r~` / `catch~` that reads its writer's CURRENT block (Pd's sort runs
    /// the `s~` / `throw~` first: `ReadKind::Alias`, a this-block `PdSum` element) is that writer's input in pdlang's
    /// per-sample body, so a `vd~` / `delread~` in the writer's input chain is evaluated inside the input chain of every
    /// `delwrite~` the receive feeds. `links` holds one `(writer node, read node)` per such read. The reader / writer
    /// order above follows the patch's edges only, which have no `s~` -> `r~` connection: a `vd~` that reaches its own
    /// `delwrite~` through a link is read before that write (`written` false, as a direct feedback loop is), and a
    /// `delread~` that reaches any line's `delwrite~` through one is loaded before the writes (it has no lazy value).
    /// Pd's own sort is unchanged ([`pd_writer_first`] has no edge between the two halves either); [`Self::check_pd_order`]
    /// then refuses a reader Pd runs after its writer. hvcc mode and the per-graph order are not touched.
    pub(super) fn pd_link_reads(
        &mut self,
        patch: &Patch,
        links: &[(usize, usize)],
    ) -> Result<(), Diag> {
        use std::collections::HashSet;
        if links.is_empty()
            || self.hv_seq.is_some()
            || patch.compat.rules().order_rules() == OrderRules::Hvcc
        {
            return Ok(());
        }
        // Backward reachability from a writer over Pd's DSP connections ([`pd_dsp_edge`], as `build_ancestors` in
        // these modes) and each link (a read reaches its writer).
        let reach = |start: usize| -> HashSet<usize> {
            let mut seen: HashSet<usize> = HashSet::new();
            let mut stack = vec![start];
            while let Some(x) = stack.pop() {
                let from_edges = patch
                    .edges
                    .iter()
                    .filter(|e| e.dst_node == NodeId::from_untyped(x) && pd_dsp_edge(patch, e))
                    .map(|e| e.src_node.untyped());
                let from_links = links.iter().filter(|l| l.1 == x).map(|l| l.0);
                for s in from_edges.chain(from_links).collect::<Vec<_>>() {
                    if seen.insert(s) {
                        stack.push(s);
                    }
                }
            }
            seen
        };
        let anc: Vec<HashSet<usize>> = self
            .tables
            .iter()
            .map(|t| match t.bare {
                Some(_) => HashSet::new(),
                None => reach(t.writer),
            })
            .collect();
        for r in self.readers.iter_mut() {
            if anc.iter().any(|a| a.contains(&r.node)) {
                r.read_first = true;
            }
        }
        for v in self.vds.iter_mut() {
            if anc[v.table].contains(&v.node) {
                if let Some(p) = v.pd.as_mut() {
                    p.written = false;
                }
            }
        }
        self.check_pd_order()
    }

    /// A pd-mode reader whose writer Pd runs first may have a zero delay, which the per-sample body
    /// produces only when it reads after the write. pdlang's order puts a reader first only when it feeds its own
    /// writer, which Pd also sorts first, so this refusal guards the model rather than a known patch.
    fn check_pd_order(&self) -> Result<(), Diag> {
        for r in self.readers.iter() {
            if let Some(p) = r.pd {
                if p.writer_first && r.read_first {
                    return Err(diag!(
                        "delread~ (node {}): under -fcompat=libpd or pdlang Pd runs its delwrite~ `{}` first but pdlang reads \
                         the line before the write: that order is not modelled",
                        r.node, self.tables[r.table].name
                    ).at_node(NodeId::from_untyped(r.node), "delread~"));
                }
            }
        }
        // A pd-mode vd~ whose writer Pd runs first can read this sample's input (a delay
        // under 2 samples), which pdlang has only when it evaluates the vd~ after the write.
        for v in self.vds.iter() {
            if let Some(p) = v.pd {
                if p.writer_first && !p.written {
                    return Err(diag!(
                        "vd~ (node {}): under -fcompat=libpd or pdlang Pd runs its delwrite~ `{}` first but pdlang reads \
                         the line before the write: that order is not modelled",
                        v.node, self.tables[v.table].name
                    ).at_node(NodeId::from_untyped(v.node), "vd~"));
                }
            }
        }
        Ok(())
    }

    /// Intern vd~ node `node` (first encounter); index into `used_vd`.
    pub(super) fn use_vd(&self, node: usize) -> Option<usize> {
        let vi = self.vds.iter().position(|v| v.node == node)?;
        let mut u = self.used_vd.borrow_mut();
        Some(match u.iter().position(|x| *x == vi) {
            Some(i) => i,
            None => {
                u.push(vi);
                u.len() - 1
            }
        })
    }

    pub(super) fn is_empty(&self) -> bool {
        self.tables.is_empty()
    }

    /// Intern reader node `node` (first encounter) and return its index into `used`.
    pub(super) fn use_reader(&self, node: usize) -> Option<usize> {
        let ri = self.readers.iter().position(|r| r.node == node)?;
        let mut u = self.used.borrow_mut();
        Some(match u.iter().position(|x| *x == ri) {
            Some(i) => i,
            None => {
                u.push(ri);
                u.len() - 1
            }
        })
    }
}

// Signal fan-in into `delwrite~`.
#[cfg(test)]
mod delw0_tests;
#[cfg(test)]
mod fanin_tests;
// A delay reader of a line no `delwrite~` writes (pd modes: a zero read).
#[cfg(test)]
mod nowriter_tests;
#[cfg(test)]
mod pddelay_tests;
// Delay lines joined through a control path: the pd modes' input chains follow Pd's DSP connections only.
#[cfg(test)]
mod delcasc_tests;
// Pd's delay-read order in sub-canvases and Pd's vd~ / delread4~.
#[cfg(test)]
mod pdvd_tests;
// A float-fed vd~ / delread4~ in Pd's DSP sort: a source at its own place.
#[cfg(test)]
mod pdvdctl_tests;
// A pd-mode vd~'s ring-edge tests against constants, bit for bit as against run-invariant bounds.
#[cfg(test)]
mod pdvdreg_tests;
// Pd's vd~ at the last sample below its clamp.
#[cfg(test)]
mod pdvdband_tests;
// A pd-mode vd~ over its guarded ring at the ring's edges (`PD_VD_GUARD`).
#[cfg(test)]
mod pdvdguard_tests;
// A pd-mode vd~'s tick index from the sample loop's `fn` counter, in runs that start mid-tick (host messages).
#[cfg(test)]
mod pdvdrun_tests;

#[cfg(test)]
mod pdvdfloat_tests;
// A control message into a pd-mode delread~'s delay-time inlet (the run-time queue).
#[cfg(test)]
mod delreadq_tests;
// The capped delay pool, root `$0` delay-line names and order-free table readers (pd modes).
#[cfg(test)]
mod precision_tests;
#[cfg(test)]
mod sprayloops_tests;
// Pd's DSP order in place of hvcc's per-graph refusals in the pd modes; sub-patch box outlet ranks.
#[cfg(test)]
mod pdorder_tests;
// A signal table writer beside a delay line inside a sub-patch, in Pd's order (pd modes).
#[cfg(test)]
mod tabwrite_order_tests;
// hvcc mode: `tabwrite~` / `tabread~` / `tabread4~` beside a delay line inside a sub-patch.
#[cfg(test)]
mod tabdel_hv_tests;
// An adc~ in Pd's delay-read order.
#[cfg(test)]
mod pdadc_tests;
// A delay line's feedback through `send~` / `receive~`, and a control-fed `lop~`'s `sig~ 0`, in Pd's order (pd modes).
#[cfg(test)]
mod sendfb_tests;
// A signal fan-in beside a table reader or an `adc~`, summed in Pd's order (pd modes).
#[cfg(test)]
mod fanin_tabsrc_tests;
#[cfg(test)]
mod fanin_walk_tests;
// Pd's DSP sort kept for one lowering (`DspWalkScope`).
#[cfg(test)]
mod dspwalk_memo_tests;
// A numeric delay-line name in the pd modes (`pd_numeric_name`, `delwrite_args_pd`).
#[cfg(test)]
mod delname_tests;

mod unit_pairs;
pub(in crate::lower) use unit_pairs::{refuse_split_delay_pairs, same_tick_tables};
#[cfg(test)]
mod unit_pairs_tests;
