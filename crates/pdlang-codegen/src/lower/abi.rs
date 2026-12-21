//! The two ABIs' process loops: `pdlang_render`'s block loop and the ctx ABI's `pdlang_process`.

use super::memo::*;
use super::rt::{
    emit_pd_line_run_end, emit_pd_line_run_sample, emit_pd_line_run_start, PdLineRun, PdTick,
};
use super::{
    bp_coef_key, build_param_info, ctl_elem, ctx_slot_ptr, dac_accumulate, emit_deferred_delivery,
    emit_pd_line_biginc, emit_pd_line_sample, emit_pd_line_step, emit_pdlang_host_run,
    emit_queue_delivery, emit_rt_ops, emit_timed_delivery, entry_alloca, eval_node, load_f64,
    lop_coef_key, osc_sample, pd_bp_coefs_ir, pd_cfilt_bigorsmall, pd_osc_1word_node, pd_osc_step,
    phasor_sample_mode, print_call_args, qwc, store_at, store_f64, vcf_coef_key, AddressSpace,
    Builder, Context, CtlRt, DelOp, DelayRt, FilterInstance, FilterKind, FloatValue, FunctionValue,
    IntPredicate, IntValue, Linkage, Module, OscInstance, PointerValue, QueueRt, SendRecvPlan,
    Signal, StateAlloc, ThrRt, TimedRt,
};
use super::{BiquadState, DeferredRt, PdTickRt, QPhase, SigCtlRt, CTX_SLOT_BYTES, MTAB_SLOT};
use pdlang_front::ids::NodeId;

/// A queue-driven bp~'s three coefficient values at word `w` of the queue (`bp_words`): hvcc's bp~ (`pd = None`)
/// loads its three cells; Pd's (`Some((slot, q))`, `QueueRt::bp_pd`) computes `sigbp_docoef`'s gain / coef1 / coef2
/// from its centre-frequency cell (word `w + 3`), the creation q and the slot's `x_sr`.
pub(super) fn q_bp_coefs<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    q: &QueueRt<'ctx>,
    lops: &[FilterInstance<'ctx>],
    w: usize,
    pd: Option<(usize, f32)>,
    (pn, nm): (&str, &str),
) -> [FloatValue<'ctx>; 3] {
    let ld = |j: usize| {
        builder
            .build_load(f32t, qwc(builder, q.base, w + j, pn), nm)
            .unwrap()
            .into_float_value()
    };
    match pd {
        None => std::array::from_fn(ld),
        Some((slot, qv)) => {
            let sr = lops[slot].k.expect("a pd bp~ slot has x_sr");
            let (g, c1, c2) = pd_bp_coefs_ir(builder, f32t, ld(3), qv, sr, &format!("{}_pd", nm));
            [g, c1, c2]
        }
    }
}

/// The graph-level inputs of the per-sample body (shared render/ctx).
pub(super) struct SampleGraph<'a> {
    pub(super) srp: &'a SendRecvPlan,
    pub(super) var_sends: &'a [usize],
    pub(super) var_inputs: &'a [Signal],
    /// Pd modes: the writer of each block ring (`SendRecvPlan::blocks`) and its resolved input.
    pub(super) blk_sends: &'a [usize],
    pub(super) blk_inputs: &'a [Signal],
    pub(super) sig_l: &'a Option<Signal>,
    pub(super) sig_r: &'a Option<Signal>,
    /// The signal into `snapshot~` / `threshold~` inlet 0 (`None` without one: hvcc's
    /// zero buffer); both `None` on every patch without a signal -> control object.
    pub(super) sig_snap: &'a [Option<Signal>],
    pub(super) sig_thr: &'a Option<Signal>,
    /// The signal into each queue-lowered `env~` (QueuePlan::envs order); empty otherwise.
    pub(super) sig_env: &'a [Option<Signal>],
    /// Rule C: the signal into each queue-lowered `snapshot~` (QueuePlan::snaps order).
    pub(super) sig_qsnap: &'a [Option<Signal>],
    /// Rule G: the order of the per-sample `pdlang_qsnap<k>` calls (indices into `sig_qsnap`):
    /// hvcc's per-graph signal order in a nested patch, else the identity.
    pub(super) qsnap_order: &'a [usize],
    /// The signal into each pd-mode queue-lowered `threshold~` (QueuePlan::thrs order).
    pub(super) sig_qthr: &'a [Option<Signal>],
    /// In pd mode, the per-sample order of the `env~` (false, index into envs) and `threshold~` (true,
    /// index into thrs) kernels: Pd's DSP order where modelled, else the env~s then the threshold~s.
    /// And the done-connected `tabplay~`s' kernels ([`SigCtl::TabDone`]).
    pub(super) pd_sigctl_order: &'a [SigCtl],
    /// Pd modes: per done-connected queue-driven `tabplay~` (`QueuePlan::tabp_dones`
    /// order): its signal (evaluated each sample, memoised, so a player whose signal outlet reaches nothing still
    /// steps), its state slot and its table's point count.
    pub(super) sig_tabpd: &'a [(Signal, usize, usize)],
    /// Pd modes: the message-driven `tabwrite~`s (their table slot and recorded signal),
    /// emitted after everything else of the sample (their readers run first in Pd's tick); empty otherwise.
    pub(super) tab_ws: &'a [super::eval::TabW],
    /// Pd modes: the resolved `tabplay~`s as (node, state slot): each sample applies its queue
    /// command before the signal (eval/tabsig.rs `tabplay_apply`); empty otherwise. And
    /// the resolved `tabosc4~`s, whose queue phase is applied at a tick start (`tabosc_apply`).
    pub(super) tab_ps: &'a [(usize, usize)],
    /// A pd-mode patch with a `tabreceive~`: each sample seeds the memo with its index in Pd's tick
    /// (`eval::tabsig::TABRECV_TICK_KEY`), the tick cell of `dl.blk_tick`.
    pub(super) tabrecv: bool,
    /// Each `tabreceive~` that runs before the `tabsend~` writing its table: `(the memo key its point is seeded under,
    /// the sender's ring in `blk_bufs`)`. The sample start loads `ring[tick]` into the memo, as for a previous-block `r~`.
    pub(super) tab_rings: &'a [(MemoKey, usize)],
    /// A patch with block units (`lower/unit.rs`): the cut of its tick; `None` for every other patch.
    pub(super) unit: Option<&'a super::unit::UnitPlan>,
    /// Which of a cut tick's segments this loop is ([`SegRole::Only`]: the whole tick, as without a unit).
    pub(super) seg: SegRole,
    /// The unit inputs this segment stores at the end of each sample: `(flat input buffer, signal)`.
    pub(super) unit_feeds: &'a [(usize, Signal)],
    /// The nodes this segment stores for a later one at the end of each sample: `(signal, tap)`.
    pub(super) tap_stores: &'a [(Signal, usize)],
    /// The memo keys this segment seeds from a tap at the sample start: `(key, tap)`.
    pub(super) tap_seeds: &'a [(MemoKey, usize)],
    /// The unit outputs this segment seeds at the sample start: `(memo key, flat output buffer)`.
    pub(super) unit_seeds: &'a [(MemoKey, usize)],
}

/// Which of a cut tick's segments one `emit_block_loop` call is. The first one delivers the tick's messages and
/// seeds the message-driven kernels and the delay / ring reads; the last one runs the sinks and advances the sample
/// clock and the tick cells; a middle one only evaluates its roots.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum SegRole {
    /// A tick that is not cut: every role at once.
    Only,
    First,
    Middle,
    Last,
}

impl SegRole {
    fn first(self) -> bool {
        matches!(self, SegRole::Only | SegRole::First)
    }

    fn last(self) -> bool {
        matches!(self, SegRole::Only | SegRole::Last)
    }
}

/// The block loop's length, Pd's tick (fixed; no build setting yet).
const PD_BLOCK: u64 = 64;

/// The sub-tree of `root` whose memo key is `key`, on a path the sample's evaluation of `root` takes: the search stops
/// at a node `cache` already holds (a value seeded at the sample start or evaluated before), whose operands the
/// evaluation does not read. A cut tick seeds a node an earlier segment evaluated from its tap, and a `vd~` under it
/// was evaluated there too: evaluating it again would read leaves the later segment does not carry.
fn find_unmemoised<'s, V>(
    root: &'s Signal,
    key: MemoKey,
    cache: &std::collections::HashMap<MemoKey, V>,
) -> Option<&'s Signal> {
    let mut found = None;
    root.visit_once(&mut |s| {
        if found.is_some() {
            return false;
        }
        if s.memo_key() == key {
            found = Some(s);
            return false;
        }
        !cache.contains_key(&s.memo_key())
    });
    found
}

/// One pd-mode signal -> control clock kernel in the per-sample order
/// ([`SampleGraph::pd_sigctl_order`]): an `env~` (index into `QueuePlan::envs`), a `threshold~` (into `thrs`) or a
/// done-connected `tabplay~` (into `tabp_dones`) or a `bang~` (into `bangs`, which reads no signal).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum SigCtl {
    Env(usize),
    Thr(usize),
    TabDone(usize),
    Bang(usize),
}

/// Which block loop `emit_block_loop` builds, by the patch's mode ([`CtlRt::mode`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum BlkKind {
    /// libpd mode: every delivery at a tick start; the header delivers only there.
    Libpd,
    /// pdlang mode: patch messages at a tick start, a host message at its own sample; the header delivers
    /// at every run start and a run also ends at the sample where the queue's waiting host message is due.
    Pdlang,
}

/// The block loop for this control plan, or `None` for the per-sample loop. Gated on the mode
/// passed in ([`CtlRt::mode`]); the plan's shape decides which plans
/// of a mode can take it.
/// - hvcc mode: never.
/// - libpd mode: a pd queue (`q.pd`) and / or a static dispatch with its tick table (`cl.pd`),
///   and no timed plan (`cl.timed`; the pd modes' timed path delivers at the start of the tick holding each
///   event's Pd time, but it is still excluded here: the block loop's header has no timed delivery (the per-sample one
///   is skipped when `blk_on`)).
/// - pdlang mode: a sample-clock queue (`q.pd` and `q.sc`) and / or a static dispatch on the sample clock (no `cl.pd`;
///   each rank at the start of the tick that holds its time, `rt.rs`), and no timed plan, as libpd mode.
fn block_loop_kind(cl: &CtlRt<'_>) -> Option<BlkKind> {
    use pdlang_front::compat::Clock;
    match cl.mode.rules().clock() {
        Clock::Hvcc => None,
        Clock::PdTicks => {
            let q_libpd = cl.queue.as_ref().map(|q| q.pd.is_some() && q.sc.is_none());
            let q_ok = q_libpd.unwrap_or(true);
            let s_ok = cl.ndisp == 0 || cl.pd.is_some();
            let libpd_seen = cl.pd.is_some() || q_libpd == Some(true);
            (q_ok && s_ok && libpd_seen && cl.timed.is_none()).then_some(BlkKind::Libpd)
        }
        Clock::SampleClock => {
            let q_sc = cl.queue.as_ref().map(|q| q.pd.is_some() && q.sc.is_some());
            let q_ok = q_sc.unwrap_or(true);
            let s_ok = cl.pd.is_none();
            let seen = cl.ndisp > 0 || q_sc == Some(true);
            (q_ok && s_ok && seen && cl.timed.is_none()).then_some(BlkKind::Pdlang)
        }
    }
}

/// Apply a phase the queue left pending at word `w` (`QueueRt::phase_words`; its flag at `w + 1`) to the oscillator's
/// phase at `pp`, then clear the flag. hvcc mode (`QPhase::Bits`) stores the folded word. In the pd modes the cell holds
/// the message's float and the phase is Pd's (`d_osc.c`): `phasor_ft1` stores `x_phase = f` and `phasor_perform` reads
/// it as the low word of `f + UNITBIT32` in double (2^-32 cycles); `osc_ft1` stores `x_phase = COSTABLESIZE * f` and
/// the perform routine reads the bits of `x_phase + UNITBIT32` below 2^43 (the table index above 32 bits, the fraction
/// below), which are the slot's two words (hi = the bits above the low 11); a pdlang-mode 1-word slot
/// (`QPhase::PdOsc1`) takes them rounded to its one word as Pd's block end rounds them. Pd's first sample after the
/// message reads exactly that phase for any float; a non-finite float reads phase 0 (an infinity's or a NaN's low bits
/// are 0). Not modelled: for the rest of that tick Pd steps the unnormalised double, so after a non-finite float its
/// phase stays 0 until the tick ends, and from a float outside [-256, 256) (`osc~`) / [-2^19, 2^19) (`phasor~`) it
/// steps on a coarser grid, where pdlang steps the normal phase: a non-zero frequency then ends that tick at another
/// phase (docs/DESIGN-control-runtime.md, "Phase messages in the pd modes").
fn apply_queue_phase<'ctx>(
    builder: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    w: usize,
    kind: QPhase,
    pp: PointerValue<'ctx>,
) {
    let ctx = pp.get_type().get_context();
    let (f32t, f64t, i32t, i64t) = (
        ctx.f32_type(),
        ctx.f64_type(),
        ctx.i32_type(),
        ctx.i64_type(),
    );
    let fp = qwc(builder, base, w + 1, "qphs.fp");
    let flag = builder
        .build_load(f32t, fp, "qphs.f")
        .unwrap()
        .into_float_value();
    let set = builder
        .build_float_compare(
            inkwell::FloatPredicate::UNE,
            flag,
            f32t.const_zero(),
            "qphs.set",
        )
        .unwrap();
    let words: Vec<IntValue<'ctx>> = if kind == QPhase::Bits {
        let bits = builder
            .build_load(i32t, qwc(builder, base, w, "qphs.bp"), "qphs.b")
            .unwrap()
            .into_int_value();
        vec![bits]
    } else {
        let v = builder
            .build_load(f32t, qwc(builder, base, w, "qphs.vp"), "qphs.v")
            .unwrap()
            .into_float_value();
        let osc = kind != QPhase::PdPhasor;
        let x = if osc {
            builder
                .build_float_mul(v, f32t.const_float(2048.0), "qphs.tab")
                .unwrap()
        } else {
            v
        };
        let d = builder.build_float_ext(x, f64t, "qphs.d").unwrap();
        let u = builder
            .build_float_add(d, f64t.const_float(1572864.0), "qphs.u")
            .unwrap();
        let b = builder
            .build_bit_cast(u, i64t, "qphs.ub")
            .unwrap()
            .into_int_value();
        if kind == QPhase::PdOsc {
            let hi = builder
                .build_right_shift(b, i64t.const_int(11, false), false, "qphs.hi64")
                .unwrap();
            let hi = builder.build_int_truncate(hi, i32t, "qphs.hi").unwrap();
            let lo = builder.build_int_truncate(b, i32t, "qphs.lo32").unwrap();
            let lo = builder
                .build_and(lo, i32t.const_int(2047, false), "qphs.lo")
                .unwrap();
            vec![hi, lo]
        } else if kind == QPhase::PdOsc1 {
            // round to 2^-32 cycles, ties to even (the parity is bit 11), as Pd's block end does
            let odd = builder
                .build_right_shift(b, i64t.const_int(11, false), false, "qphs.p64")
                .unwrap();
            let odd = builder
                .build_and(odd, i64t.const_int(1, false), "qphs.odd")
                .unwrap();
            let half = builder
                .build_int_add(odd, i64t.const_int(1023, false), "qphs.half")
                .unwrap();
            let r = builder.build_int_add(b, half, "qphs.r").unwrap();
            let hi = builder
                .build_right_shift(r, i64t.const_int(11, false), false, "qphs.hi64")
                .unwrap();
            vec![builder.build_int_truncate(hi, i32t, "qphs.hi").unwrap()]
        } else {
            vec![builder.build_int_truncate(b, i32t, "qphs.b").unwrap()]
        }
    };
    for (k, word) in words.into_iter().enumerate() {
        let p = if k == 0 {
            pp
        } else {
            super::pd_osc_word(builder, i32t, pp, k as u64, "qphs.wp")
        };
        let old = builder
            .build_load(i32t, p, "qphs.old")
            .unwrap()
            .into_int_value();
        let ph = builder
            .build_select(set, word, old, "qphs.ph")
            .unwrap()
            .into_int_value();
        builder.build_store(p, ph).unwrap();
    }
    builder.build_store(fp, f32t.const_zero()).unwrap();
}

/// A pd-mode `tabwrite~` the block loop steps by runs (one phase, its own slot): its command applies in the run
/// header, its writes stage at the run's place in the tick and commit at the run end. A writer a `set` re-targets
/// (`TabW::alts`) keeps its per-sample command and counter (`tabw_sample_sel`).
fn tabw_run(tw: &super::eval::TabW) -> bool {
    tw.hv.is_none() && tw.alts.is_empty()
}

/// A cut tick's vector (a unit buffer or a tap): the float at the sample's place `i` in the tick.
fn seg_vec_load<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    buf: PointerValue<'ctx>,
    i: IntValue<'ctx>,
    name: &str,
) -> FloatValue<'ctx> {
    // SAFETY: `i` is in 0..64 (a cut tick's loop) and every unit buffer and tap holds 64 words.
    let p = unsafe {
        builder
            .build_in_bounds_gep(f32t, buf, &[i], &format!("{}_p", name))
            .unwrap()
    };
    builder
        .build_load(f32t, p, &format!("{}_v", name))
        .unwrap()
        .into_float_value()
}

/// Store `v` at the sample's place `i` of a cut tick's vector ([`seg_vec_load`]).
fn seg_vec_store<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    buf: PointerValue<'ctx>,
    i: IntValue<'ctx>,
    v: FloatValue<'ctx>,
    name: &str,
) {
    // SAFETY: as in `seg_vec_load`.
    let p = unsafe {
        builder
            .build_in_bounds_gep(f32t, buf, &[i], &format!("{}_wp", name))
            .unwrap()
    };
    builder.build_store(p, v).unwrap();
}

/// Where the per-sample body stores its L and R samples.
#[derive(Clone, Copy)]
pub(super) enum OutBufs<'ctx> {
    /// One planar buffer (the render ABI's `out`): L at `out[block_base + i]`, R at `out[block_base + bs + i]`.
    Planar(PointerValue<'ctx>),
    /// One buffer per channel (the ctx ABI's `out[0]` / `out[1]`, loaded once in the entry block): L at
    /// `l[block_base + i]`, R at `r[block_base + i]`.
    Split(PointerValue<'ctx>, PointerValue<'ctx>),
}

type Bb<'a> = inkwell::basic_block::BasicBlock<'a>;

/// One copy of `emit_block_loop`'s per-sample body: its first block, its latch, and which run it is made for:
/// `tabw_dup`'s idle copy (no `tabwrite~` records), a `hip_dup` copy (every `hip~` has `coef < 1`), a line copy
/// (every `line~` is idle).
#[derive(Clone, Copy)]
struct BodyCopy<'ctx> {
    body: Bb<'ctx>,
    latch: Bb<'ctx>,
    idle: bool,
    hip: bool,
    ln: bool,
}

/// The most copies of the body `emit_block_loop` makes: a copy kind that would take the count past this is not
/// made. Each copy is a whole body (its `.text` and the run's pick branches); four is what `tabw_dup` and the `hip~`
/// copies make together.
const RUN_COPIES_MAX: usize = 4;

#[cfg(test)]
thread_local! {
    /// Set by a test to build the block loop without the line copies (`ln_dup`), for a bit-exact compare.
    pub(super) static LN_DUP_OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the `line~` or `vline~` `node` steps this sample when it is inside a `switch~` canvas (`CtlRt::line_gates`): its
/// canvas's flag, the hidden `sig~`'s static-schedule or queue cell, is non-zero (a flag no message reaches stays 0,
/// off). `None` for a `line~` outside every switched canvas.
fn line_gate_on<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    cl: &CtlRt<'ctx>,
    node: usize,
) -> Option<IntValue<'ctx>> {
    let (_, flag) = cl.line_gates.iter().find(|(n, _)| *n == node)?;
    Some(switch_flag_on(builder, f32t, cl, *flag))
}

/// Whether the message-driven `osc~` or `phasor~` `node` steps its phase this sample when it is inside a `switch~`
/// canvas (`CtlRt::osc_gates`): its canvas is on ([`switch_flag_on`]). `None` for one outside every switched canvas.
fn osc_gate_on<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    cl: &CtlRt<'ctx>,
    node: usize,
) -> Option<IntValue<'ctx>> {
    let (_, flag) = cl.osc_gates.iter().find(|(n, _)| *n == node)?;
    Some(switch_flag_on(builder, f32t, cl, *flag))
}

/// Whether the switched canvas whose flag is the hidden `sig~` node `flag` is on this sample: that node's
/// static-schedule or queue cell is non-zero (a flag no message reaches stays 0, off), and, for a canvas nested in
/// other switched canvases, each of theirs is on too (the `line_gates` entries keyed by the flag node,
/// `switch::nest_gates`).
fn switch_flag_on<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    cl: &CtlRt<'ctx>,
    flag: usize,
) -> IntValue<'ctx> {
    let own = switch_flag_cell_on(builder, f32t, cl, flag);
    cl.line_gates
        .iter()
        .filter(|(n, _)| *n == flag)
        .fold(own, |on, (_, outer)| {
            let o = switch_flag_on(builder, f32t, cl, *outer);
            builder.build_and(on, o, "swnest.on").unwrap()
        })
}

/// Whether the hidden `sig~` node `flag`'s static-schedule or queue cell is non-zero.
fn switch_flag_cell_on<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    cl: &CtlRt<'ctx>,
    flag: usize,
) -> IntValue<'ctx> {
    let cell = match cl.sigs.iter().find(|(n, _)| *n == flag) {
        Some((_, vp)) => Some(*vp),
        None => cl.queue.as_ref().and_then(|q| {
            q.sig_words
                .iter()
                .find(|(k, _)| *k == node_key(flag))
                .map(|(_, w)| qwc(builder, q.base, *w, "swln.fp"))
        }),
    };
    let ctx = f32t.get_context();
    match cell {
        Some(p) => {
            let v = builder
                .build_load(f32t, p, "swln.f")
                .unwrap()
                .into_float_value();
            builder
                .build_float_compare(
                    inkwell::FloatPredicate::UNE,
                    v,
                    f32t.const_zero(),
                    "swln.on",
                )
                .unwrap()
        }
        None => ctx.bool_type().const_zero(),
    }
}

/// Emit `body` (stores only: nothing it computes is read after it) in a branch taken only while `on`; with `on`
/// `None`, as it is.
fn gated_do<'ctx>(
    ctx: &'ctx Context,
    builder: &Builder<'ctx>,
    func: FunctionValue<'ctx>,
    on: Option<IntValue<'ctx>>,
    nm: &str,
    body: impl FnOnce(),
) {
    let on = match on {
        Some(on) => on,
        None => return body(),
    };
    let b_run = ctx.append_basic_block(func, &format!("{}.run", nm));
    let b_end = ctx.append_basic_block(func, &format!("{}.end", nm));
    builder.build_conditional_branch(on, b_run, b_end).unwrap();
    builder.position_at_end(b_run);
    body();
    builder.build_unconditional_branch(b_end).unwrap();
    builder.position_at_end(b_end);
}

/// The flag of the switched canvas whose gate is `sig`, when `sig` is that gate's exit keyed by the box `node` (the
/// input of a `print~`, `snapshot~` or `env~` inside a `switch~` canvas, `lower::switch`); `None` otherwise.
fn gate_flag(sig: &Option<Signal>, node: usize) -> Option<&Signal> {
    match sig {
        Some(Signal::Gate(key, gs)) if *key == node_key(node) => {
            Some(super::switch::exit_flag(gs, *key))
        }
        _ => None,
    }
}

/// Emit `call` (a kernel call) in a branch taken only while the switch flag value `fl` is non-zero.
fn gated_call<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    fl: FloatValue<'ctx>,
    nm: &str,
    call: impl FnOnce(),
) {
    let on = builder
        .build_float_compare(
            inkwell::FloatPredicate::UNE,
            fl,
            f32t.const_zero(),
            &format!("{}.on", nm),
        )
        .unwrap();
    let func = builder
        .get_insert_block()
        .and_then(|b| b.get_parent())
        .expect("a kernel call is emitted inside a function");
    let llc = f32t.get_context();
    let b_call = llc.append_basic_block(func, &format!("{}.call", nm));
    let b_next = llc.append_basic_block(func, &format!("{}.next", nm));
    builder
        .build_conditional_branch(on, b_call, b_next)
        .unwrap();
    builder.position_at_end(b_call);
    call();
    builder.build_unconditional_branch(b_next).unwrap();
    builder.position_at_end(b_next);
}

/// A `line~`'s or `vline~`'s per-sample step `step` (its output), run in a branch taken only while `on` (one in a `switch~`
/// canvas, [`line_gate_on`]; a message-driven `osc~` / `phasor~` there too, [`osc_gate_on`]): Pd skips its perform
/// while the canvas is off, so its cells stay as they are and its output, which only the canvas's gate reads, is 0.0
/// then. With `on` `None` the step is emitted as it is.
fn gated_line<'ctx>(
    ctx: &'ctx Context,
    builder: &Builder<'ctx>,
    func: FunctionValue<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    on: Option<IntValue<'ctx>>,
    step: impl FnOnce() -> FloatValue<'ctx>,
) -> FloatValue<'ctx> {
    let on = match on {
        Some(on) => on,
        None => return step(),
    };
    let from = builder.get_insert_block().expect("insert block");
    let b_run = ctx.append_basic_block(func, "swln.run");
    let b_end = ctx.append_basic_block(func, "swln.end");
    builder.build_conditional_branch(on, b_run, b_end).unwrap();
    builder.position_at_end(b_run);
    let y = step();
    let run_end = builder.get_insert_block().expect("insert block");
    builder.build_unconditional_branch(b_end).unwrap();
    builder.position_at_end(b_end);
    let phi = builder.build_phi(f32t, "swln.y").unwrap();
    phi.add_incoming(&[(&y, run_end), (&f32t.const_zero(), from)]);
    phi.as_basic_value().into_float_value()
}

/// Whether a test turned the line copies off ([`LN_DUP_OFF`]); never outside tests.
fn ln_dup_off() -> bool {
    #[cfg(test)]
    {
        LN_DUP_OFF.with(|c| c.get())
    }
    #[cfg(not(test))]
    {
        false
    }
}

/// The run's pick at the builder's place: `tests` in order, each (its test, the copy offset it adds where it holds,
/// the offset where it does not, its two sides' block names), the last branching to `entries` directly, an earlier
/// one to a block of its own per side; no test branches to `entries[base]`.
#[allow(clippy::type_complexity)]
fn emit_run_pick<'ctx>(
    ctx: &'ctx Context,
    builder: &Builder<'ctx>,
    func: FunctionValue<'ctx>,
    entries: &[Bb<'ctx>],
    base: usize,
    tests: &[(IntValue<'ctx>, usize, usize, [&str; 2])],
) {
    let Some((&(c, on_t, on_f, [nt, nf]), rest)) = tests.split_first() else {
        builder.build_unconditional_branch(entries[base]).unwrap();
        return;
    };
    if rest.is_empty() {
        builder
            .build_conditional_branch(c, entries[base + on_t], entries[base + on_f])
            .unwrap();
        return;
    }
    let bt = ctx.append_basic_block(func, nt);
    let bf = ctx.append_basic_block(func, nf);
    builder.build_conditional_branch(c, bt, bf).unwrap();
    builder.position_at_end(bt);
    emit_run_pick(ctx, builder, func, entries, base + on_t, rest);
    builder.position_at_end(bf);
    emit_run_pick(ctx, builder, func, entries, base + on_f, rest);
}

/// `emit_block_loop`'s `hip_dup` test, at the builder's place in the run's `i.pick`: from the memos of the copies that
/// test `coef < 1` per sample (`caches`), each pd-mode `hip~` they step with its coefficient and gain for the run
/// (`eval::pd_hip_run_coef`), and whether every such coefficient is below 1. `None` (no `hip~` copy) when they step no
/// `hip~`, or when one's cutoff is a value the run's header did not read (`hdr_vals`): its coefficient may then change
/// inside the run.
#[allow(clippy::type_complexity)]
fn hip_run_test<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    lops: &[FilterInstance<'ctx>],
    caches: &[std::collections::HashMap<MemoKey, FloatValue<'ctx>>],
    hdr_vals: &[FloatValue<'ctx>],
) -> Option<(
    IntValue<'ctx>,
    Vec<(usize, FloatValue<'ctx>, FloatValue<'ctx>)>,
)> {
    let mut slots: Vec<usize> = caches
        .iter()
        .flat_map(super::eval::pd_hip_step_slots)
        .collect();
    slots.sort_unstable();
    slots.dedup();
    let cache_of = |s: usize| {
        caches
            .iter()
            .find(|c| c.contains_key(&hip_step_key(s)))
            .expect("a stepped hip~ slot is in a copy's memo")
    };
    let run_fixed = |s: usize| match cache_of(s).get(&hip_cut_key(s)) {
        None => true,
        Some(hz) => hdr_vals.contains(hz),
    };
    if slots.is_empty() || !slots.iter().all(|&s| run_fixed(s)) {
        return None;
    }
    let mut test: Option<IntValue<'ctx>> = None;
    let mut hs = Vec::with_capacity(slots.len());
    for s in slots {
        let (c, n) = super::eval::pd_hip_run_coef(builder, f32t, lops, cache_of(s), s)
            .expect("a stepped hip~ slot has its run coefficient");
        let lt1 = builder
            .build_float_compare(
                inkwell::FloatPredicate::OLT,
                c,
                f32t.const_float(1.0),
                &format!("pdhip{}_rlt1", s),
            )
            .unwrap();
        test = Some(match test {
            None => lt1,
            Some(a) => builder.build_and(a, lt1, "pdhip.rlt1").unwrap(),
        });
        hs.push((s, c, n));
    }
    test.map(|t| (t, hs))
}

/// Emit `for (i = 0; i < bs; ++i) { L, R, s~ var writes }` into `func`, writing
/// L and R where `out` says ([`OutBufs`]). Shared by the render ABI (inside its
/// block loop) and the ctx ABI's `pdlang_process` (block_base = 0) so the
/// per-sample lowering is ONE piece of code. `inp` is the ctx ABI's input
/// channel pointers (`in[c]`, loaded in the entry block), indexed by channel.
/// Leaves the builder positioned at the (empty) `i.end` block.
#[allow(
    clippy::too_many_arguments,
    clippy::needless_range_loop,
    clippy::type_complexity
)]
pub(super) fn emit_block_loop<'ctx>(
    ctx: &'ctx Context,
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    func: FunctionValue<'ctx>,
    fma_fn: FunctionValue<'ctx>,
    oscs: &[OscInstance<'ctx>],
    lops: &[FilterInstance<'ctx>],
    noises: &[PointerValue<'ctx>],
    var_ptrs: &[PointerValue<'ctx>],
    dl: &DelayRt<'ctx>,
    ctl: Option<&CtlRt<'ctx>>,
    g: &SampleGraph,
    out: OutBufs<'ctx>,
    block_base: IntValue<'ctx>,
    bs64: IntValue<'ctx>,
    inp: &[PointerValue<'ctx>],
) {
    let f32t = ctx.f32_type();
    let i32t = ctx.i32_type();
    let i64t = ctx.i64_type();
    // The queue, for a pd-mode `tabread~` / `tabread4~` over a table a control object
    // writes at run time (it reads the table's queue cells, `QueueRt::mtab_words`).
    let qrt: Option<&QueueRt<'ctx>> = ctl.and_then(|cl| cl.queue.as_ref());
    // A cut tick (`lower/unit.rs`): this call is one segment, which loops over the tick's 64 samples (`block_base` is
    // the tick's first sample, `bs64` the host call's length, the R channel's offset). The first segment alone
    // delivers and seeds; the clock and the tick cells advance in the last, so the others derive the sample's
    // place from the loop counter.
    let seg = g.seg;
    let pre = seg.first();
    let cut = seg != SegRole::Only;
    let icheck = ctx.append_basic_block(func, "i.check");
    let ibody = ctx.append_basic_block(func, "i.body");
    let iinc = ctx.append_basic_block(func, "i.inc");
    let iend = ctx.append_basic_block(func, "i.end");
    // The counter slot is a STATIC alloca in `entry`. The
    // render ABI calls this from inside its per-block loop (`b.body`), where an
    // `alloca` would grow the stack every block (wasm trapped at 48000/1/9000):
    // `entry_alloca` puts it after the entry's last alloca (`b`), exactly where
    // the hand-built osc~/dac~ builder puts it. The ctx ABI's `pdlang_process`
    // already calls this from its `entry`: built in place, unchanged.
    let in_entry = builder.get_insert_block() == func.get_first_basic_block();
    // The sample counter is an i32 (the host's `n` is an `int32_t`; a render block is an i32 too): a 32-bit target
    // then steps it with one add, where an i64 counter costs an adds / adc pair every sample. It is widened (`i.w`)
    // only where an i64 index is wanted.
    let i_slot = if in_entry {
        builder.build_alloca(i32t, "i").unwrap()
    } else {
        entry_alloca(builder, i32t, "i")
    };
    builder.build_store(i_slot, i32t.const_zero()).unwrap();
    let bs32 = builder.build_int_truncate(bs64, i32t, "bs32").unwrap();
    let bs_loop = if cut {
        i32t.const_int(PD_BLOCK, false)
    } else {
        bs32
    };
    // Block-rate control. With a libpd-mode
    // control plan, an outer loop over Pd's 64-sample ticks (absolute time 0, 64, 128, ...) delivers control only at a
    // tick start, and an inner loop of up to 64 samples runs the per-sample body with no delivery branch and the
    // message-written cells loaded once per run. hvcc mode keeps the per-sample loop (unchanged IR).
    // pdlang mode too; its runs also end at a waiting host message's sample, and the
    // header delivers at every run start (`BlkKind::Pdlang`).
    let blk_k: Option<BlkKind> = ctl.and_then(block_loop_kind).filter(|_| pre);
    let blk_b: Option<u64> = blk_k.map(|_| PD_BLOCK);
    // Tick runs for the pd filters with a block-end flush (`eval::PD_TICK_RUN_KEY`; lop~, hip~, slop~, rpole~, cpole~,
    // vcf~, bp~: `eval::pd_tick_flush_kind`): the loop runs in runs that never
    // cross a tick, and after a run that ends a tick flushes the state of every such filter the body stepped, so no
    // sample tests its place in the tick. On the root canvas a filter's block count is the samples it ran since a tick
    // start, which is the run's place in the tick: the block loop's (`blk.low`, from the clock), else the count of the
    // first filter (`tr.pos`; every filter counts every sample from 0). A cut tick (a patch with a block unit) counts
    // per sample as before. An exact pd `osc~` does Pd's block-end rounding of its phase at the same run ends, its
    // block count (`kernels::PD_OSC_WORDS` word 3) the run's place as a filter's is. A pd-mode `tabosc4~` of a
    // fixed-length table does Pd's tick start (its `dphase` from `x_phase`) at the start of a run that starts a tick
    // and Pd's tick end (`x_phase` renormalised) after a run that ends one, its tick index (`TABOSC_TICK`) the run's
    // place: only where the run's start sees every message that reaches it before the run's first sample (a block
    // loop's header delivers them; a loop with a run-time queue and no block loop delivers in each sample, and its
    // `tabosc4~` keeps the per-sample tick test).
    let tabo_run = !cut
        && (blk_b.is_some() || ctl.and_then(|c| c.queue.as_ref()).is_none())
        && lops.iter().any(|l| l.kind == FilterKind::PdTabOsc);
    let tr_on = !cut
        && (lops.iter().any(|l| super::eval::pd_tick_flush_kind(l.kind))
            || super::eval::pd_osc_tick_run_on(module, oscs)
            || tabo_run);
    // Without a block loop the tick-run header is a block of its own, filled once the body has shown which filters
    // it steps.
    let tr_hdr = (tr_on && blk_b.is_none()).then(|| ctx.append_basic_block(func, "tr.hdr"));
    // With a block loop, the `tabosc4~`s' run start: a block between the header and the body, filled once the body
    // has shown which of them step in runs.
    let tr_start = (tabo_run && blk_b.is_some()).then(|| ctx.append_basic_block(func, "tr.start"));
    // On a target with a double-precision FPU, a signal-frequency exact pd `osc~` stepped in tick runs, and in a
    // block loop a signal-frequency pd `phasor~`, carry their double phase over a run (`eval::pd_phase_run_slots`):
    // in a slot each (an entry alloca, a register after mem2reg) that the run's start (`ph.start`, between the
    // run's header and its body, filled once the body has shown which slots step so) loads from the slot's words and
    // the run's end (`ph.end`, before the tick-run end's rounding) stores back. Only where no write to the words
    // comes inside a run: a block loop, whose header delivers every message, or a loop with no control plan.
    let ph_slots: Vec<(usize, PointerValue<'ctx>)> =
        if !cut && (blk_b.is_some() || (tr_on && ctl.is_none())) {
            super::eval::pd_phase_run_slots(module, oscs)
                .into_iter()
                .map(|s| {
                    let nm = format!("ph{}.d", s);
                    let a = if in_entry {
                        builder.build_alloca(ctx.f64_type(), &nm).unwrap()
                    } else {
                        entry_alloca(builder, ctx.f64_type(), &nm)
                    };
                    (s, a)
                })
                .collect()
        } else {
            Vec::new()
        };
    let ph_start = (!ph_slots.is_empty()).then(|| ctx.append_basic_block(func, "ph.start"));
    // A pd-mode `vd~` / `delread4~` reads `fn = 63 - t`, `t` the sample's index in the tick (`DelayRt::pd_tick`'s
    // cell). Off a cut tick the loop keeps `fn` itself in a slot (a register after mem2reg): `63 - t` of the cell at
    // the call's first sample, stepped down by 1 mod 64 after each sample (as the cell steps up), and written back to
    // the cell as `63 - fn` at the call's end. The kernel then takes `fn` as it is, where the cell's `t` cost it a
    // `63 - t` and a `~t` per sample. The mask keeps the counter exact over any call and run, and keeps it opaque to
    // the loop's strength reduction: a counter it can see through (`fn` as a run's start less the loop counter, in
    // runs that never cross a tick) is rewritten into more loop invariants, which spill on a Cortex-M4. A cut tick
    // reads and advances the cell itself.
    let vd_slot = dl.pd_tick.filter(|_| !cut).map(|_| {
        if in_entry {
            builder.build_alloca(i32t, "pdvd_fn").unwrap()
        } else {
            entry_alloca(builder, i32t, "pdvd_fn")
        }
    });
    let jend_slot = blk_b.map(|_| {
        if in_entry {
            builder.build_alloca(i32t, "blk.jend").unwrap()
        } else {
            entry_alloca(builder, i32t, "blk.jend")
        }
    });
    // A pd-mode `line~` (the queue's, `q.line_words`, and the static schedule's, `cl.line_pd`) in a block loop: a run
    // never crosses a tick start and only the header writes a line's cells before the run's first sample, so the
    // line's tick-start step runs in the header of a run that starts a tick (after its deliveries), its tick-end step
    // after a run that ends a tick (`pdln.end`), and each sample only outputs and steps `f`, which the loop keeps in a
    // slot (`PdLineRun`). A loop with no block loop (a timed plan, or a plan `block_loop_kind` does not take) delivers
    // in each sample, so a line's cells can change at any sample, and a cut tick runs its samples in segments: both
    // keep the per-sample steps and their tick tests (`emit_pd_line_sample`).
    // A `line~` inside a `switch~` canvas (`CtlRt::line_gates`) keeps the per-sample steps: each sample's step runs
    // only while its canvas's flag is on ([`gated_line`]).
    let ln_run = blk_b.is_some() && !cut && ctl.map(|c| c.line_gates.is_empty()).unwrap_or(true);
    // A block loop with a pd-mode `tabwrite~` stepped by runs (`tabw_run`): the run's body is emitted twice, and the
    // header picks one copy per run. A writer's command applies in the header and no message reaches it inside a
    // run, so a writer idle at the run's start (Pd's `phase >= endphase`) is idle to its end: a run in which every
    // such writer is idle takes the idle copy, which steps the writers' inputs (their state advances as in Pd) but
    // stages no write, and a tick no recording run marked commits nothing (`tabsig::tabw_run_rec`,
    // `tabw_run_commit`). Every other loop has one body, as before.
    let tabw_dup = blk_b.is_some() && !cut && g.tab_ws.iter().any(tabw_run);
    // With `tabw_dup`: whether any such writer records in the run (the header's test).
    let mut tabw_rec: Option<IntValue<'ctx>> = None;
    // A loop in runs (a block loop, or tick runs with no block loop) with a pd-mode `hip~`: Pd tests `coef < 1` once
    // per block (`sighip_perform`, d_filter.c:61-79), and a run's coefficient is fixed when the run's header has
    // read every value it is made from (a block loop's header loads the queue cells and carriers; with no block loop
    // only an init-time constant qualifies). Then the body is emitted once more, as the filter alone, and the run's
    // header takes a run in which every such `hip~` has `coef < 1` to that copy; the other copy keeps the
    // per-sample test. With `tabw_dup` each of its copies has a `hip~` copy, four in all.
    let hip_dup = !cut
        && (blk_b.is_some() || tr_hdr.is_some())
        && lops.iter().any(|l| l.kind == FilterKind::PdHip);
    // With `ln_run`: a run in which every pd-mode `line~` the body steps is idle (`PdLineRun::ramps` false for each)
    // outputs each one's `target` on every sample and leaves `f` dead, so the body is emitted once more with each
    // such `line~` its run's `target` (no `f` load, add or store), and the header takes an all-idle run to it. Each
    // copy above has its line copy while the copies stay within `RUN_COPIES_MAX`: with both `tabw_dup` and the
    // `hip~` copies there are four already, and the line copy is not made.
    let ln_dup = ln_run && !ln_dup_off();
    // With `tabw_dup` or `hip_dup`: the block that picks the run's copy, where the header goes in place of `ibody`.
    let mut run_pick: Option<inkwell::basic_block::BasicBlock<'ctx>> = None;
    let ln_slot = |nm: &str| {
        if in_entry {
            builder.build_alloca(f32t, nm).unwrap()
        } else {
            entry_alloca(builder, f32t, nm)
        }
    };
    let qln_slots: Vec<PointerValue<'ctx>> = match qrt.filter(|q| ln_run && q.pd.is_some()) {
        Some(q) => (0..q.line_words.len())
            .map(|k| ln_slot(&format!("qpdln{}_rf", k)))
            .collect(),
        None => Vec::new(),
    };
    let kln_slots: Vec<Option<PointerValue<'ctx>>> = match ctl.filter(|_| ln_run) {
        Some(cl) => (0..cl.lines.len())
            .map(|li| {
                cl.line_pd
                    .get(li)
                    .map(|_| ln_slot(&format!("pdline{}_rf", li)))
            })
            .collect(),
        None => Vec::new(),
    };
    // The pd-mode queue's env~, threshold~ and snapshot~ in a block loop (`QueueRt::pd_tick_parts`): a run never
    // crosses a tick and knows its place in it (`blk.low`), so each sample calls only a kernel's per-sample part (an
    // env~ stores its input at the sample's place, a threshold~ looks for a crossing, a snapshot~ keeps the sample)
    // and the run calls the tick's start and end once: a threshold~'s dead-time check in the header of a run that
    // starts a tick, after its deliveries (every message that reaches it before the tick's first sample); an env~'s
    // window sum, a threshold~'s clock and a snapshot~'s value after a run that ends a tick (`sc.end`). The clocks
    // queued there keep their queue time (Pd's `A`, which only a tick start advances; the block loop delivers only in a
    // header) and their per-sample call order among themselves, so with a `tabplay~` done clock or a `bang~` in the
    // order list (both also queue at the tick's last sample) every env~ and threshold~ keeps its per-sample kernel. A
    // loop with no block loop (a timed plan, a static schedule the block loop does not take; its queue delivers in
    // each sample) and a cut tick (its samples run in segments) keep the per-sample kernels and their tick tests.
    let pd_parts = qrt
        .filter(|q| q.pd.is_some() && blk_b.is_some() && !cut)
        .map(|q| &q.pd_tick_parts);
    // An env~ or threshold~ inside a `switch~` canvas (its input is the canvas's gate) keeps its per-sample kernel,
    // called only while the canvas is on, so every env~ and threshold~ keeps its per-sample kernel there (their clocks
    // keep their order).
    let sc_split = pd_parts.is_some()
        && g.pd_sigctl_order
            .iter()
            .all(|s| matches!(s, SigCtl::Thr(_) | SigCtl::Env(_)))
        && qrt.is_some_and(|q| {
            let env_gated = q
                .env_fns
                .iter()
                .enumerate()
                .any(|(k, (n, _))| gate_flag(&g.sig_env[k], *n).is_some());
            let thr_gated = q
                .thr_nodes
                .iter()
                .enumerate()
                .any(|(k, n)| gate_flag(&g.sig_qthr[k], *n).is_some());
            !env_gated && !thr_gated
        });
    // Each split snapshot~'s last input in the run (an entry alloca, a register after mem2reg), by snapshot~.
    let mut snap_last: Vec<(usize, PointerValue<'ctx>)> = Vec::new();
    // An env~ message's stamp is the process() call's START + 1
    // (hv_getCurrentSample = blockStartTimestamp), read once before the frame loop.
    let env_ts: Option<IntValue<'ctx>> = match ctl {
        Some(cl)
            if cl
                .queue
                .as_ref()
                .map(|q| !q.env_fns.is_empty())
                .unwrap_or(false) =>
        {
            let s = builder
                .build_load(i32t, cl.now, "env.blk")
                .unwrap()
                .into_int_value();
            Some(
                builder
                    .build_int_add(s, i32t.const_int(1, false), "env.ts")
                    .unwrap(),
            )
        }
        _ => None,
    };
    // `vd_slot`: `fn` at the call's first sample, `63 - t` (`t` in `[0, 63]`).
    if let (Some(s), Some(p)) = (vd_slot, dl.pd_tick) {
        let t0 = builder
            .build_load(i32t, p, "pdvd_tick.v")
            .unwrap()
            .into_int_value();
        let f0 = builder
            .build_int_sub(i32t.const_int(63, false), t0, "pdvd_fn0")
            .unwrap();
        builder.build_store(s, f0).unwrap();
    }
    builder.build_unconditional_branch(icheck).unwrap();

    builder.position_at_end(icheck);
    let i_cur = builder
        .build_load(i32t, i_slot, "i.cur")
        .unwrap()
        .into_int_value();
    let i_lt = builder
        .build_int_compare(IntPredicate::ULT, i_cur, bs_loop, "i.lt")
        .unwrap();
    // The run's first sample and, once known, its place in the tick and its end (`tr_on`).
    let i_hdr = i_cur;
    let mut run_pos_end: Option<(IntValue<'ctx>, IntValue<'ctx>)> = None;
    // The values the per-sample body reads from message-written cells, loaded once per block in
    // the block header (empty without a block loop).
    let mut h_qsig: Vec<FloatValue<'ctx>> = Vec::new();
    let mut h_qinc: Vec<(IntValue<'ctx>, Option<IntValue<'ctx>>)> = Vec::new();
    let mut h_qph: Vec<IntValue<'ctx>> = Vec::new();
    let mut h_qbp: Vec<[FloatValue<'ctx>; 3]> = Vec::new();
    let mut h_qlop: Vec<[FloatValue<'ctx>; 2]> = Vec::new();
    let mut h_qvcf: Vec<[FloatValue<'ctx>; 3]> = Vec::new();
    let mut h_kph: Vec<IntValue<'ctx>> = Vec::new();
    let mut h_kosc: Vec<IntValue<'ctx>> = Vec::new();
    let mut h_ksig: Vec<FloatValue<'ctx>> = Vec::new();
    // A pd-mode `line~`'s retarget step `biginc` (an fdiv), per queue line (`q.line_words`) and per static-schedule
    // line (`cl.lines`, `None` for a line that is not pd-mode), computed once per run (`emit_pd_line_biginc`).
    let mut h_qln: Vec<FloatValue<'ctx>> = Vec::new();
    let mut h_kln: Vec<Option<FloatValue<'ctx>>> = Vec::new();
    // With `ln_run`, each such line's cells and its run (`PdLineRun`), set up by the header.
    type LnRun<'a> = ([PointerValue<'a>; 7], PdLineRun<'a>);
    let mut h_qlr: Vec<LnRun<'ctx>> = Vec::new();
    let mut h_klr: Vec<Option<LnRun<'ctx>>> = Vec::new();
    // The block loop's run: its place in the tick at its first sample and its end (`blk.low`, `blk.jend.v`).
    let mut blk_low: Option<IntValue<'ctx>> = None;
    let mut blk_jend: Option<IntValue<'ctx>> = None;
    if let (Some(b), Some(cl), Some(js)) = (blk_b, ctl, jend_slot) {
        let bhdr = ctx.append_basic_block(func, "blk.hdr");
        builder.build_conditional_branch(i_lt, bhdr, iend).unwrap();
        builder.position_at_end(bhdr);
        let now_h = builder
            .build_load(i32t, cl.now, "blk.now")
            .unwrap()
            .into_int_value();
        // At an absolute tick start only, every delivery, as the per-sample loop's gate does: the libpd-mode queue
        // and static schedule gate on `now & 63 == 0` and pop by Pd time (`s < A`), so they take `now_h` itself.
        // (No timed plan reaches here: `block_loop_kind`.) pdlang mode: at every run start, ungated, what
        // the per-sample loop does at that sample (the sample-clock queue steps `A` itself at a tick start only and
        // runs when `pmin < A`; the static schedule's ranks are at tick starts): a run starts at a tick start, at a
        // host message's sample (below) or at the host call's first sample.
        let low = builder
            .build_int_unsigned_rem(now_h, i32t.const_int(b, false), "blk.low")
            .unwrap();
        let pdl = blk_k == Some(BlkKind::Pdlang);
        let bjoin = if pdl {
            ctx.append_basic_block(func, "blk.join")
        } else {
            let at = builder
                .build_int_compare(IntPredicate::EQ, low, i32t.const_zero(), "blk.at")
                .unwrap();
            let bdlv = ctx.append_basic_block(func, "blk.dlv");
            let bjoin = ctx.append_basic_block(func, "blk.join");
            builder.build_conditional_branch(at, bdlv, bjoin).unwrap();
            builder.position_at_end(bdlv);
            bjoin
        };
        let now_d = now_h;
        if let Some(q) = &cl.queue {
            emit_queue_delivery(ctx, builder, func, q, now_d);
            for (slot, w, kind) in q.phase_words.iter() {
                apply_queue_phase(builder, q.base, *w, *kind, oscs[*slot].phase_ptr);
            }
        }
        if cl.ndisp > 0 {
            emit_static_dispatch(ctx, module, builder, func, cl, oscs, now_d);
        }
        builder.build_unconditional_branch(bjoin).unwrap();
        builder.position_at_end(bjoin);
        // A pd-mode `tabwrite~`'s command, set only by the deliveries above, applies to its phase here, once per run
        // (the run's samples then read the phase alone: `tabw_run`).
        if let Some(q) = &cl.queue {
            for (i, tw) in g.tab_ws.iter().enumerate().filter(|(_, tw)| tabw_run(tw)) {
                if let Some((_, w)) = q.tabw_words.iter().find(|(n, _)| *n == tw.node.untyped()) {
                    let cp = qwc(builder, q.base, *w, &format!("tabw{}_cmd", i));
                    super::eval::tabsig::tabw_apply(
                        module,
                        builder,
                        lops[tw.slot].ym_ptr,
                        cp,
                        &format!("tabw{}", i),
                    );
                }
            }
        }
        // `tabw_dup`: whether the run records, once its commands are applied.
        if tabw_dup {
            for (i, tw) in g.tab_ws.iter().enumerate().filter(|(_, tw)| tabw_run(tw)) {
                let r = super::eval::tabsig::tabw_run_rec(
                    module,
                    builder,
                    lops[tw.slot].ym_ptr,
                    tw.data.len() as u64,
                    &format!("tabw{}", i),
                );
                tabw_rec = Some(match tabw_rec {
                    None => r,
                    Some(a) => builder.build_or(a, r, "tabw.rec").unwrap(),
                });
            }
        }
        if tabw_dup || hip_dup {
            run_pick = Some(ctx.append_basic_block(func, "i.pick"));
        }
        // A run that starts a tick: each split threshold~'s tick start, after the deliveries (`pd_parts`).
        if let (true, Some(q), Some(pp)) = (sc_split, &cl.queue, pd_parts) {
            let thrs: Vec<usize> = g
                .pd_sigctl_order
                .iter()
                .filter_map(|s| match s {
                    SigCtl::Thr(k) => Some(*k),
                    _ => None,
                })
                .collect();
            if !thrs.is_empty() {
                let at0 = builder
                    .build_int_compare(IntPredicate::EQ, low, i32t.const_zero(), "thr.at0")
                    .unwrap();
                let bs = ctx.append_basic_block(func, "thr.start");
                let bj = ctx.append_basic_block(func, "thr.join");
                builder.build_conditional_branch(at0, bs, bj).unwrap();
                builder.position_at_end(bs);
                for k in thrs {
                    builder
                        .build_call(pp.thr[k][0], &[q.base.into()], "")
                        .unwrap();
                }
                builder.build_unconditional_branch(bj).unwrap();
                builder.position_at_end(bj);
            }
        }
        blk_low = Some(low);
        let ldf = |p: PointerValue<'ctx>, nm: &str| {
            builder.build_load(f32t, p, nm).unwrap().into_float_value()
        };
        let ldi = |p: PointerValue<'ctx>, nm: &str| {
            builder.build_load(i32t, p, nm).unwrap().into_int_value()
        };
        if let Some(q) = &cl.queue {
            for (_, w) in q.sig_words.iter() {
                h_qsig.push(ldf(qwc(builder, q.base, *w, "qsig.p"), "qsig.v"));
            }
            for (_, slot, w, lw) in q.inc_words.iter() {
                let inc = ldi(qwc(builder, q.base, *w, "qosc.p"), "qosc_inc.v");
                let lo = match (lw, oscs[*slot].pd) {
                    (Some(lw), true) => {
                        Some(ldi(qwc(builder, q.base, *lw, "qosclo.p"), "qosc_lo.v"))
                    }
                    _ => None,
                };
                h_qinc.push((inc, lo));
            }
            for (_, _, w) in q.phasor_words.iter() {
                h_qph.push(ldi(qwc(builder, q.base, *w, "qph.p"), "qph_inc.v"));
            }
            for (k, (_, w)) in q.bp_words.iter().enumerate() {
                let nm = ("qbp.p", "qbp.v");
                h_qbp.push(q_bp_coefs(builder, f32t, q, lops, *w, q.bp_pd[k], nm));
            }
            for (_, w) in q.lop_words.iter() {
                h_qlop.push(std::array::from_fn(|j| {
                    ldf(qwc(builder, q.base, *w + j, "qlop.p"), "qlop.v")
                }));
            }
            for (_, w) in q.vcf_words.iter() {
                h_qvcf.push(std::array::from_fn(|j| {
                    ldf(qwc(builder, q.base, *w + j, "qvcf.p"), "qvcf.v")
                }));
            }
        }
        for (_, _, incp) in cl.kph.iter() {
            h_kph.push(ldi(*incp, "kph_inc.v"));
        }
        for (_, _, incp) in cl.kosc.iter() {
            h_kosc.push(ldi(*incp, "kosc_inc.v"));
        }
        for (_, vp) in cl.sigs.iter() {
            h_ksig.push(ldf(*vp, "ksig.v"));
        }
        // A run never crosses a tick start and only this header writes a line's cells before the run's first sample,
        // so a run that holds a tick start begins with it and these are the cells' values there. With `ln_run` each
        // line's run start computes its own, only for a run with ticks left (`emit_pd_line_run_start`).
        if let Some(q) = cl.queue.as_ref().filter(|q| q.pd.is_some() && !ln_run) {
            for (_, w) in q.line_words.iter() {
                let c: [PointerValue; 7] =
                    std::array::from_fn(|i| qwc(builder, q.base, *w + i, "qpdln.hp"));
                h_qln.push(emit_pd_line_biginc(builder, f32t, i32t, c, "qpdln"));
            }
        }
        for (li, (_, [np, xp, mp, tp])) in cl.lines.iter().enumerate().filter(|_| !ln_run) {
            h_kln.push(cl.line_pd.get(li).map(|[bi, f, rt]| {
                let c = [*np, *xp, *mp, *tp, *bi, *f, *rt];
                emit_pd_line_biginc(builder, f32t, i32t, c, &format!("pdline{}", li))
            }));
        }
        // The run's start of each pd-mode `line~` stepped in runs (`ln_run`): its tick start where the run starts a
        // tick, skipped by an idle run (`PdLineRun`).
        if ln_run && (!qln_slots.is_empty() || kln_slots.iter().any(|s| s.is_some())) {
            let at0 = builder
                .build_int_compare(IntPredicate::EQ, low, i32t.const_zero(), "pdln.at0")
                .unwrap();
            if let Some(q) = cl.queue.as_ref() {
                for (k, (_, w)) in q.line_words.iter().enumerate().take(qln_slots.len()) {
                    let c: [PointerValue; 7] =
                        std::array::from_fn(|i| qwc(builder, q.base, *w + i, "qpdln.rp"));
                    let r = emit_pd_line_run_start(
                        ctx,
                        builder,
                        func,
                        f32t,
                        i32t,
                        at0,
                        c,
                        qln_slots[k],
                        "qpdln",
                    );
                    h_qlr.push((c, r));
                }
            }
            for (li, (_, [np, xp, mp, tp])) in cl.lines.iter().enumerate() {
                let r = match (kln_slots.get(li).copied().flatten(), cl.line_pd.get(li)) {
                    (Some(slot), Some([bi, f, rt])) => {
                        let c = [*np, *xp, *mp, *tp, *bi, *f, *rt];
                        let nm = format!("pdline{}", li);
                        Some((
                            c,
                            emit_pd_line_run_start(
                                ctx, builder, func, f32t, i32t, at0, c, slot, &nm,
                            ),
                        ))
                    }
                    _ => None,
                };
                h_klr.push(r);
            }
        }
        if ln_dup && (!h_qlr.is_empty() || h_klr.iter().any(Option::is_some)) {
            run_pick.get_or_insert_with(|| ctx.append_basic_block(func, "i.pick"));
        }
        // The inner loop's end: the block's end or the host call's, whichever comes first.
        let rem = builder
            .build_int_sub(i32t.const_int(b, false), low, "blk.rem")
            .unwrap();
        // pdlang mode: the run also ends at the sample where the queue's waiting host message is due.
        // A cut tick (a patch with a block unit) takes no split: a host message waits for the next tick start.
        let rem = match (&cl.queue, pdl && !cut) {
            (Some(q), true) => emit_pdlang_host_run(ctx, builder, func, q, low, rem),
            _ => rem,
        };
        let jb = builder.build_int_add(i_cur, rem, "blk.jb").unwrap();
        let jlt = builder
            .build_int_compare(IntPredicate::ULT, jb, bs_loop, "blk.jlt")
            .unwrap();
        let jend = builder
            .build_select(jlt, jb, bs_loop, "blk.jend.v")
            .unwrap()
            .into_int_value();
        builder.build_store(js, jend).unwrap();
        blk_jend = Some(jend);
        if tr_on {
            run_pos_end = Some((low, jend));
        }
        builder
            .build_unconditional_branch(ph_start.or(tr_start).or(run_pick).unwrap_or(ibody))
            .unwrap();
    } else {
        let to = tr_hdr.unwrap_or(ibody);
        builder.build_conditional_branch(i_lt, to, iend).unwrap();
        if hip_dup {
            run_pick = Some(ctx.append_basic_block(func, "i.pick"));
        }
    }
    let blk_on = blk_b.is_some();
    // The values a block loop's header read for the run (the queue's signal cells and lop~ / hip~ cutoffs, the
    // static schedule's message-driven `sig~`s): a `hip~` coefficient made from one of these, or from no cell, is the
    // run's (`hip_dup`).
    let hdr_vals: Vec<FloatValue<'ctx>> = h_qsig
        .iter()
        .chain(h_ksig.iter())
        .chain(h_qlop.iter().map(|c| &c[1]))
        .copied()
        .collect();

    // The body's copies. One copy, `ibody` to `iinc`; with `tabw_dup` the recording copy is that one and the idle copy
    // loops on a latch of its own; with `hip_dup` each of those has a copy that steps every `hip~` as the filter
    // alone, and with `ln_dup` each copy then has its all-idle `line~` copy, both emitted once the base copies have
    // shown which `hip~`s and `line~`s the body steps. The header's `i.pick` takes a run to one of them.
    let mut copies: Vec<BodyCopy<'ctx>> = vec![BodyCopy {
        body: ibody,
        latch: iinc,
        idle: false,
        hip: false,
        ln: false,
    }];
    if tabw_rec.is_some() {
        copies.push(BodyCopy {
            body: ctx.append_basic_block(func, "i.body.idle"),
            latch: ctx.append_basic_block(func, "i.inc.idle"),
            idle: true,
            hip: false,
            ln: false,
        });
    }
    let n_base = copies.len();
    // With the line copies: their test (some stepped `line~` ramps in the run), computed in `i.pick`, and the index
    // of the first line copy.
    let mut ln_pick: Option<(IntValue<'ctx>, usize)> = None;
    // With `hip_dup`, once the base copies are emitted: the run's test (every stepped `hip~` has `coef < 1`) and each
    // such `hip~`'s (slot, coefficient, gain), computed in `i.pick`.
    let mut hip_run: Option<(
        IntValue<'ctx>,
        Vec<(usize, FloatValue<'ctx>, FloatValue<'ctx>)>,
    )> = None;
    // Each copy's memo (the keys the run-end code reads) and its counter, by copy.
    let mut copy_caches: Vec<std::collections::HashMap<MemoKey, FloatValue<'ctx>>> = Vec::new();
    let mut copy_counters: Vec<IntValue<'ctx>> = Vec::new();
    let mut ci = 0;
    loop {
        if ci == n_base && hip_dup {
            if let Some(pick) = run_pick {
                builder.position_at_end(pick);
                hip_run = hip_run_test(builder, f32t, lops, &copy_caches, &hdr_vals);
            }
            if hip_run.is_some() {
                for c in 0..n_base {
                    let idle = copies[c].idle;
                    let sfx = if idle { ".idle.hip" } else { ".hip" };
                    copies.push(BodyCopy {
                        body: ctx.append_basic_block(func, &format!("i.body{}", sfx)),
                        latch: ctx.append_basic_block(func, &format!("i.inc{}", sfx)),
                        idle,
                        hip: true,
                        ln: false,
                    });
                }
            }
        }
        if ci == n_base && ln_dup && copies.len() * 2 <= RUN_COPIES_MAX {
            // The `line~`s the base copies step, by their runs: the queue's, then the static schedule's.
            let stepped = |node: usize| copy_caches.iter().any(|c| c.contains_key(&node_key(node)));
            let q_lines = qrt.map(|q| q.line_words.as_slice()).unwrap_or(&[]);
            let k_lines = ctl.map(|cl| cl.lines.as_slice()).unwrap_or(&[]);
            let ramps: Vec<IntValue<'ctx>> = h_qlr
                .iter()
                .zip(q_lines)
                .filter(|(_, (node, _))| stepped(*node))
                .map(|((_, r), _)| r.ramps())
                .chain(
                    h_klr
                        .iter()
                        .zip(k_lines)
                        .filter_map(|(r, (node, _))| r.as_ref().filter(|_| stepped(*node)))
                        .map(|(_, r)| r.ramps()),
                )
                .collect();
            if let (Some(pick), Some((&first, rest))) = (run_pick, ramps.split_first()) {
                builder.position_at_end(pick);
                let any = rest
                    .iter()
                    .fold(first, |a, &h| builder.build_or(a, h, "pdln.ramps").unwrap());
                ln_pick = Some((any, copies.len()));
                for c in 0..copies.len() {
                    let BodyCopy { idle, hip, .. } = copies[c];
                    let sfx = format!(
                        "{}{}.ln",
                        if idle { ".idle" } else { "" },
                        if hip { ".hip" } else { "" }
                    );
                    copies.push(BodyCopy {
                        body: ctx.append_basic_block(func, &format!("i.body{}", sfx)),
                        latch: ctx.append_basic_block(func, &format!("i.inc{}", sfx)),
                        idle,
                        hip,
                        ln: true,
                    });
                }
            }
        }
        let Some(&BodyCopy {
            body: body_bb,
            latch: latch_bb,
            idle: idle_copy,
            hip: hip_copy,
            ln: ln_copy,
        }) = copies.get(ci)
        else {
            break;
        };
        ci += 1;
        builder.position_at_end(body_bb);
        // The inner loop's own counter (ibody is reached from the header and from i.inc).
        let i_cur = if blk_on || tr_hdr.is_some() {
            builder
                .build_load(i32t, i_slot, "i.in")
                .unwrap()
                .into_int_value()
        } else {
            i_cur
        };
        // The counter as an i64 index (buffer and channel pointers).
        let i_w = builder.build_int_z_extend(i_cur, i64t, "i.w").unwrap();
        // One fresh value-cache per sample: every node is lowered at most once this
        // sample and its value shared by all consumers (an osc~ advances its phase
        // once; a *~ feeding both dac~ inlets multiplies once). L then R, matching
        // the hand-built osc~/dac~ emission order for byte-identity on test-osc.pd.
        let mut cache: std::collections::HashMap<MemoKey, FloatValue> =
            std::collections::HashMap::new();
        if tr_on {
            cache.insert(super::eval::PD_TICK_RUN_KEY, f32t.const_zero());
        }
        if tabo_run {
            cache.insert(super::eval::PD_TABOSC_RUN_KEY, f32t.const_zero());
        }
        for (s, a) in &ph_slots {
            let d = builder
                .build_load(ctx.f64_type(), *a, &format!("ph{}.v", s))
                .unwrap()
                .into_float_value();
            cache.insert(pd_phase_run_key(*s), d);
        }
        if !ph_slots.is_empty() && blk_on {
            cache.insert(super::eval::PD_PHASOR_RUN_KEY, f32t.const_zero());
        }
        if let (true, Some((_, hs))) = (hip_copy, &hip_run) {
            for &(s, c, n) in hs.iter() {
                cache.insert(hip_fast_key(s, 0), c);
                cache.insert(hip_fast_key(s, 1), n);
            }
        }
        // Per `g.sig_tabpd` entry, the player's phase before this sample's step.
        let mut tabpd_ph0: Vec<IntValue> = Vec::new();
        // Every reached `adc~` outlet reads `in[c][i]` at the START of the sample, before any output
        // store (hvcc's signal functions load their inputs first), so an
        // in-place host (in[c] == out[k]) is safe. A cut tick passes `inp` to its first segment only (`unit::emit_tick_loop`),
        // which reads the tick's sample at `block_base + i`; a later segment reads the value from the first's tap.
        if !inp.is_empty() {
            let idx = if cut {
                builder.build_int_add(block_base, i_w, "adc.i").unwrap()
            } else {
                i_w
            };
            for (key, c) in g.srp.adc_used.borrow().iter() {
                let p = unsafe {
                    builder
                        .build_in_bounds_gep(f32t, inp[*c], &[idx], "adc.p")
                        .unwrap()
                };
                let v = builder
                    .build_load(f32t, p, &format!("adc{}.v", c))
                    .unwrap()
                    .into_float_value();
                cache.insert(*key, v);
            }
        }
        // vd~ handles (empty without vd~). A pd-mode vd~ reads its place in the tick:
        // off a cut tick `fn` from its slot (`vd_slot`). A cut tick advances the tick cell in its last segment only: an
        // earlier segment, whose loop starts at the tick's first sample, takes the index from its loop counter.
        let early_seg = cut && !seg.last();
        let pd_tick_v: Option<PdTick<'ctx>> = dl.pd_tick.map(|p| {
            let ld = |q: PointerValue<'ctx>, nm: &str| {
                builder.build_load(i32t, q, nm).unwrap().into_int_value()
            };
            match vd_slot {
                Some(s) => PdTick::Down(ld(s, "pdvd_fn.v")),
                None if early_seg => PdTick::Index(i_cur),
                None => PdTick::Index(ld(p, "pdvd_tick.v")),
            }
        });
        let vd_insts = dl.vd_insts(pd_tick_v, early_seg);
        let vds = &vd_insts[..];
        // Per used table read by a vd~: the "mirror due" flag of this sample's write
        // (see the table write below), applied at the END of the sample.
        let mut mirror_due: Vec<(PointerValue<'ctx>, IntValue<'ctx>, IntValue<'ctx>)> = Vec::new();
        // The static loadbang event schedule: hvcc delivers every
        // message with ts < t + 1 BEFORE computing sample t (Heavy_NAME.cpp:211-218),
        // so first apply every due dispatch in queue order, then run the line~ and
        // message-driven phasor~ kernels (pre-seeded into the memo), then now += 1.
        // This sample's index, for the signal -> control kernels after the signal.
        let mut now_cur: Option<IntValue<'ctx>> = None;
        if let Some(cl) = ctl {
            let now_v = builder
                .build_load(i32t, cl.now, "ctl_now.v")
                .unwrap()
                .into_int_value();
            // A segment before the last reads a clock that has not advanced this tick (cut tick): the sample's own time
            // is the tick's start plus the loop counter.
            let now_v = if seg.last() {
                now_v
            } else {
                builder.build_int_add(now_v, i_cur, "seg.now").unwrap()
            };
            now_cur = Some(now_v);
            if pre {
                if let (false, Some(t)) = (blk_on, &cl.timed) {
                    // A threshold~ whose bangs reach a print can hold a bang from the previous call.
                    let thr_flush =
                        t.sc.as_ref()
                            .and_then(|s| s.thr.as_ref())
                            .filter(|th| th.outs.iter().any(|o| !o.is_empty()));
                    // Deferred (`list store` `send`) events, at a block's first sample.
                    if let Some(d) = &t.def {
                        let first = builder
                            .build_int_compare(IntPredicate::EQ, i_cur, i32t.const_zero(), "tdv.i0")
                            .unwrap();
                        if let Some(th) = thr_flush {
                            // A held bang and the deferred events share the timestamp only after a 1-sample call (the
                            // bang: that call's sample; the events: its start): the bang was queued first, so
                            // it goes first then; otherwise the events' earlier timestamp goes first.
                            let prev = builder
                                .build_load(i32t, d.prev, "thrf.prev")
                                .unwrap()
                                .into_int_value();
                            let pts = builder
                                .build_load(i32t, th.pts, "thrf.pts0")
                                .unwrap()
                                .into_int_value();
                            let tie = builder
                                .build_int_compare(IntPredicate::EQ, pts, prev, "thrf.tie")
                                .unwrap();
                            let c = builder.build_and(first, tie, "thrf.c0").unwrap();
                            emit_thr_flush(ctx, module, builder, func, t, th, c);
                        }
                        emit_deferred_delivery(ctx, module, builder, func, t, d, now_v, first);
                    }
                    if let Some(th) = thr_flush {
                        let first = builder
                            .build_int_compare(
                                IntPredicate::EQ,
                                i_cur,
                                i32t.const_zero(),
                                "thrf.i0",
                            )
                            .unwrap();
                        emit_thr_flush(ctx, module, builder, func, t, th, first);
                    }
                    emit_timed_delivery(ctx, module, builder, func, t, now_v);
                }
                if let Some(q) = &cl.queue {
                    if !blk_on {
                        emit_queue_delivery(ctx, builder, func, q, now_v);
                    }
                    // Rule E: a phase the queue set during this
                    // sample's due messages lands in the oscillator's phase BEFORE the sample's phasor runs (the output
                    // is the current phase); the pending flag is cleared. (Before the k-rate osc~ kernels below.)
                    for (slot, w, kind) in q.phase_words.iter().filter(|_| !blk_on) {
                        apply_queue_phase(builder, q.base, *w, *kind, oscs[*slot].phase_ptr);
                    }
                    // Pd modes: a command the queue left for a `tabplay~` during this sample's due
                    // messages sets its phase and limit before the sample's signal (Pd runs a message before the tick's DSP).
                    // hvcc mode's queue delivers a message at its own sample: a `tabplay~` command waits for the next tick
                    // start (a multiple of 64 samples), where Pd runs it.
                    for (i, (node, slot)) in g.tab_ps.iter().enumerate() {
                        if let Some((_, w)) = q.tabp_words.iter().find(|(n, _)| n == node) {
                            let tabp_tick = q.pd.is_none().then(|| {
                                let lo = builder
                                    .build_and(now_v, i32t.const_int(63, false), "tabp.lo")
                                    .unwrap();
                                builder
                                    .build_int_compare(
                                        IntPredicate::EQ,
                                        lo,
                                        i32t.const_zero(),
                                        "tabp.tick",
                                    )
                                    .unwrap()
                            });
                            let cp = qwc(builder, q.base, *w, &format!("tabp{}_cmd", i));
                            super::eval::tabsig::tabplay_apply(
                                module,
                                builder,
                                lops[*slot].ym_ptr,
                                cp,
                                tabp_tick,
                                &format!("tabp{}", i),
                            );
                        }
                        // A phase the queue left for a `tabosc4~` becomes its `x_phase` at the
                        // next tick start (eval/tabsig.rs `tabosc_apply`).
                        if let Some((_, w)) = q.tabo_words.iter().find(|(n, _)| n == node) {
                            let cp = qwc(builder, q.base, *w, &format!("tabo{}_ph", i));
                            super::eval::tabsig::tabosc_apply(
                                module,
                                builder,
                                lops[*slot].ym_ptr,
                                cp,
                                &format!("tabo{}", i),
                            );
                        }
                    }
                    // hvcc mode: a message the queue left for a `delread~` during this sample's due messages re-seeks its
                    // head from the table's write head, before the sample's delay-line reads and writes (delay.rs
                    // `hv_delread_apply`).
                    let hv_q = |node: usize| {
                        g.srp
                            .delay
                            .readers
                            .iter()
                            .any(|r| r.node == NodeId::from_untyped(node) && r.hv_queued)
                    };
                    if !q.delr_words.is_empty() {
                        for (k, &(rp, ti, _, node)) in dl.readers.iter().enumerate() {
                            if !hv_q(node) {
                                continue;
                            }
                            let Some((_, w)) = q.delr_words.iter().find(|(n, _)| *n == node) else {
                                continue;
                            };
                            let s1k = dl.s1k.expect("hvcc queue-driven delread~: s1k");
                            let (wp, _, size) = dl.tables[ti];
                            super::delay::hv_delread_apply(
                                module,
                                builder,
                                s1k,
                                qwc(builder, q.base, *w, &format!("hvdelq{}_c", k)),
                                rp,
                                wp,
                                size,
                                now_v,
                                &format!("hvdelq{}", k),
                            );
                        }
                    }
                    // A delay the queue left for a pd-mode `delread~` re-seeks its head at the next tick start, before
                    // the sample's delay-line reads and writes (delay.rs `pd_delread_apply`).
                    if !q.delr_words.is_empty() && !dl.readers.iter().any(|r| hv_q(r.3)) {
                        let lo = builder
                            .build_and(now_v, i32t.const_int(63, false), "delq.lo")
                            .unwrap();
                        let tick0 = builder
                            .build_int_compare(
                                IntPredicate::EQ,
                                lo,
                                i32t.const_zero(),
                                "delq.tick0",
                            )
                            .unwrap();
                        for (k, rd) in dl.pd_qrd.iter().enumerate() {
                            let (Some(rd), Some(srms)) = (rd, dl.pd_srv) else {
                                continue;
                            };
                            let (rp, ti, _, node) = dl.readers[k];
                            let Some((_, w)) = q.delr_words.iter().find(|(n, _)| *n == node) else {
                                continue;
                            };
                            let (wp, _, size) = dl.tables[ti];
                            super::delay::pd_delread_apply(
                                module,
                                builder,
                                srms,
                                *rd,
                                qwc(builder, q.base, *w, &format!("delq{}_c", k)),
                                rp,
                                wp,
                                size,
                                tick0,
                                &format!("delq{}", k),
                            );
                        }
                    }
                    // Each done-connected tabplay~'s phase before this sample's step.
                    for (k, (_, slot, _)) in g.sig_tabpd.iter().enumerate() {
                        tabpd_ph0.push(super::eval::tabsig::tabplay_phase(
                            builder,
                            lops[*slot].ym_ptr,
                            &format!("tpd{}_ph0", k),
                        ));
                    }
                    // The queue-driven signal cells, read AFTER this sample's due messages
                    // (Heavy_NAME.cpp's per-sample loop): a sig~ is
                    // `__hv_varread_f`, an osc~ the osc~ kernel with the cell's increment.
                    for (k, (node, w)) in q.sig_words.iter().enumerate() {
                        let y = if blk_on {
                            h_qsig[k]
                        } else {
                            builder
                                .build_load(f32t, qwc(builder, q.base, *w, "qsig.p"), "qsig.v")
                                .unwrap()
                                .into_float_value()
                        };
                        cache.insert(*node, y);
                    }
                    for (k, (node, slot, w, lw)) in q.inc_words.iter().enumerate() {
                        let inc = if blk_on {
                            h_qinc[k].0
                        } else {
                            builder
                                .build_load(i32t, qwc(builder, q.base, *w, "qosc.p"), "qosc_inc.v")
                                .unwrap()
                                .into_int_value()
                        };
                        // libpd mode's queue cell pair is Pd's whole step.
                        // Every queue-driven osc~ has a frequency edge, so it is exact.
                        if let (Some(lw), true) = (lw, oscs[*slot].pd) {
                            let lo = match (blk_on, h_qinc.get(k).and_then(|h| h.1)) {
                                (true, Some(lo)) => lo,
                                _ => builder
                                    .build_load(
                                        i32t,
                                        qwc(builder, q.base, *lw, "qosclo.p"),
                                        "qosc_lo.v",
                                    )
                                    .unwrap()
                                    .into_int_value(),
                            };
                            // A message-driven osc~ is always exact (pdlang mode too). One in a switch~ canvas
                            // steps only while the canvas is on, counting its own samples (no tick run).
                            let on = osc_gate_on(builder, f32t, cl, *node);
                            let run = on.is_none()
                                && super::eval::pd_osc_runs(
                                    module,
                                    &cache,
                                    false,
                                    NodeId::from_untyped(*node),
                                );
                            let y = gated_line(ctx, builder, func, f32t, on, || {
                                pd_osc_step(
                                    module,
                                    builder,
                                    f32t,
                                    i32t,
                                    oscs[*slot].phase_ptr,
                                    inc,
                                    lo,
                                    false,
                                    run,
                                    super::pd_osc_period(module, *node),
                                )
                            });
                            if run {
                                cache.insert(pd_tick_run_osc_key(*slot), y);
                            }
                            cache.insert(node_key(*node), y);
                            continue;
                        }
                        let on = osc_gate_on(builder, f32t, cl, *node);
                        let run = on.is_none()
                            && super::eval::pd_osc_runs(
                                module,
                                &cache,
                                false,
                                NodeId::from_untyped(*node),
                            );
                        let y = gated_line(ctx, builder, func, f32t, on, || {
                            osc_sample(
                                module,
                                builder,
                                fma_fn,
                                f32t,
                                i32t,
                                oscs[*slot].phase_ptr,
                                inc,
                                false,
                                run,
                                super::pd_osc_period(module, *node),
                            )
                        });
                        if run {
                            cache.insert(pd_tick_run_osc_key(*slot), y);
                        }
                        cache.insert(node_key(*node), y);
                    }
                    // A queue-driven phasor~ = __hv_phasor_k_f with the
                    // cell's increment (read after this sample's due messages); no cosine stage.
                    for (k, (node, slot, w)) in q.phasor_words.iter().enumerate() {
                        let inc = if blk_on {
                            h_qph[k]
                        } else {
                            builder
                                .build_load(i32t, qwc(builder, q.base, *w, "qph.p"), "qph_inc.v")
                                .unwrap()
                                .into_int_value()
                        };
                        let on = osc_gate_on(builder, f32t, cl, *node);
                        let y = gated_line(ctx, builder, func, f32t, on, || {
                            phasor_sample_mode(
                                builder,
                                f32t,
                                i32t,
                                oscs[*slot].phase_ptr,
                                inc,
                                oscs[*slot].pd,
                            )
                        });
                        cache.insert(node_key(*node), y);
                    }
                    // __hv_line_f HV_SIMD_NONE on a queue-driven
                    // line~'s cells: out = (n < 0) ? t : x; n -= 1; x += m.
                    for (k, (node, w)) in q.line_words.iter().enumerate() {
                        // Rule L: a pd-mode queue line~ is Pd's block ramp on
                        // its seven cells (control::line_words).
                        if let Some((_, r)) = h_qlr.get(k) {
                            let y = if ln_copy {
                                r.idle_out()
                            } else {
                                emit_pd_line_run_sample(builder, f32t, r, "qpdln")
                            };
                            cache.insert(node_key(*node), y);
                            continue;
                        }
                        if q.pd.is_some() {
                            let c: [PointerValue; 7] =
                                std::array::from_fn(|i| qwc(builder, q.base, *w + i, "qpdln.p"));
                            let bin = h_qln.get(k).copied();
                            let on = line_gate_on(builder, f32t, cl, *node);
                            let y = gated_line(ctx, builder, func, f32t, on, || {
                                emit_pd_line_sample(builder, f32t, i32t, now_v, c, bin, "qpdln")
                            });
                            cache.insert(node_key(*node), y);
                            continue;
                        }
                        let np = qwc(builder, q.base, *w, "qln.np");
                        let xp = qwc(builder, q.base, *w + 1, "qln.xp");
                        let n = builder
                            .build_load(i32t, np, "qln.n")
                            .unwrap()
                            .into_int_value();
                        let x = builder
                            .build_load(f32t, xp, "qln.x")
                            .unwrap()
                            .into_float_value();
                        let m = builder
                            .build_load(f32t, qwc(builder, q.base, *w + 2, "qln.mp"), "qln.m")
                            .unwrap()
                            .into_float_value();
                        let t = builder
                            .build_load(f32t, qwc(builder, q.base, *w + 3, "qln.tp"), "qln.t")
                            .unwrap()
                            .into_float_value();
                        let neg = builder
                            .build_int_compare(IntPredicate::SLT, n, i32t.const_zero(), "qln.neg")
                            .unwrap();
                        let y = builder
                            .build_select(neg, t, x, "qln.y")
                            .unwrap()
                            .into_float_value();
                        let n1 = builder
                            .build_int_sub(n, i32t.const_int(1, false), "qln.n1")
                            .unwrap();
                        builder.build_store(np, n1).unwrap();
                        let x1 = builder.build_float_add(x, m, "qln.x1").unwrap();
                        builder.build_store(xp, x1).unwrap();
                        cache.insert(node_key(*node), y);
                    }
                    // A `line~` of a canvas below one tick (`q.sub_lines`): Pd performs it at each of the canvas's
                    // `64 / N` runs a tick, so each sample steps it as a perform over `N` samples, its place in the
                    // run `now & (N - 1)`. Its cells change only at a delivery, before the sample.
                    for (node, w, n) in q.sub_lines.iter() {
                        let c: [PointerValue; 7] =
                            std::array::from_fn(|i| qwc(builder, q.base, *w + i, "qsubln.p"));
                        let lo = builder
                            .build_and(now_v, i32t.const_int(*n as u64 - 1, false), "qsubln.lo")
                            .unwrap();
                        let on = line_gate_on(builder, f32t, cl, *node);
                        let y = gated_line(ctx, builder, func, f32t, on, || {
                            emit_pd_line_step(builder, f32t, i32t, lo, *n as u64, c, None, "qsubln")
                        });
                        cache.insert(node_key(*node), y);
                    }
                    // A pd-mode `vline~`'s perform, one sample (eval/vline.rs), after this sample's due messages. At a tick's
                    // first sample its time restarts from the tick's logical time, the queue's tick end `A` in ms (Pd's
                    // `clock_gettimesince(x_referencetime)` at the perform, the box made at time 0).
                    if !cl.vlines.is_empty() {
                        let f64t = ctx.f64_type();
                        let low = builder
                            .build_and(now_v, i32t.const_int(63, false), "vl.low")
                            .unwrap();
                        let tick = builder
                            .build_int_compare(IntPredicate::EQ, low, i32t.const_zero(), "vl.tick")
                            .unwrap();
                        let units = f64t.const_float(pdlang_control::control::PD_UNITS_PER_MS);
                        let sr = builder
                            .build_load(f32t, qwc(builder, q.base, q.lay.sr, "vl.srp"), "vl.sr")
                            .unwrap()
                            .into_float_value();
                        let srd = builder.build_float_ext(sr, f64t, "vl.srd").unwrap();
                        let msp = builder
                            .build_float_div(f64t.const_float(1000.0), srd, "vl.msp")
                            .unwrap();
                        // libpd mode: `A` is Pd's f64 logical time. pdlang mode: the sample clock's tick end is exact, so
                        // each box keeps Pd's own sum (`VL_SYS`), grown by `SYSTIMEPERTICK` = `(double)(64.0f / sr) *
                        // 14112000` (the queue's TPT arithmetic) at the tick start.
                        let lt_a = if q.lay.sc.is_none() {
                            let a = super::qt_load(
                                builder,
                                qwc(builder, q.base, q.lay.pd + super::QP_A, "vl.ap"),
                                &q.lay,
                                "vl.a",
                            );
                            Some(
                                builder
                                    .build_float_div(a.into_float_value(), units, "vl.lt")
                                    .unwrap(),
                            )
                        } else {
                            None
                        };
                        let tpt = {
                            let q64 = builder
                                .build_float_div(f32t.const_float(64.0), sr, "vl.q64")
                                .unwrap();
                            let qd = builder.build_float_ext(q64, f64t, "vl.q64d").unwrap();
                            builder
                                .build_float_mul(
                                    qd,
                                    f64t.const_float(
                                        pdlang_control::control::PD_UNITS_PER_MS * 1000.0,
                                    ),
                                    "vl.tpt",
                                )
                                .unwrap()
                        };
                        let sf = super::eval::vline::vline_sample_fn(module);
                        for (node, w, cap) in cl.vlines.iter() {
                            let cp = qwc(builder, q.base, *w, "vl.cp");
                            let lt = match lt_a {
                                Some(lt) => lt,
                                None => {
                                    let sp = qwc(
                                        builder,
                                        q.base,
                                        *w + pdlang_control::control::vline::VL_SYS as usize,
                                        "vl.sysp",
                                    );
                                    let s0 = load_f64(builder, sp, "vl.sys");
                                    let s1 = builder.build_float_add(s0, tpt, "vl.sys1").unwrap();
                                    let s = builder
                                        .build_select(tick, s1, s0, "vl.sys2")
                                        .unwrap()
                                        .into_float_value();
                                    store_f64(builder, sp, s);
                                    builder.build_float_div(s, units, "vl.lt").unwrap()
                                }
                            };
                            // Inside a `switch~` canvas the perform runs only while the canvas is on; the time
                            // above grows either way.
                            let on = line_gate_on(builder, f32t, cl, *node);
                            let y = gated_line(ctx, builder, func, f32t, on, || {
                                builder
                                    .build_call(
                                        sf,
                                        &[
                                            cp.into(),
                                            i32t.const_int(*cap as u64, false).into(),
                                            tick.into(),
                                            lt.into(),
                                            msp.into(),
                                        ],
                                        "vl.y",
                                    )
                                    .unwrap()
                                    .try_as_basic_value()
                                    .basic()
                                    .expect("float")
                                    .into_float_value()
                            });
                            cache.insert(node_key(*node), y);
                        }
                    }
                    // A pd-mode `line~` no message reaches outputs Pd's initial 0 (`QueueRt::zero_lines`).
                    for node in &q.zero_lines {
                        cache.insert(node_key(*node), f32t.const_float(0.0));
                    }
                    // A queue-driven bp~'s coefficients, read after this sample's due messages
                    // (__hv_biquad_k_f reads them from the struct every sample).
                    // A pd-mode bp~'s are Pd's coefficients from its centre-frequency cell (q_bp_coefs).
                    for (k, (node, w)) in q.bp_words.iter().enumerate() {
                        let v = if blk_on {
                            h_qbp[k]
                        } else {
                            let nm = ("qbp.p", "qbp.v");
                            q_bp_coefs(builder, f32t, q, lops, *w, q.bp_pd[k], nm)
                        };
                        for (j, v) in v.into_iter().enumerate() {
                            cache.insert(bp_coef_key(*node, j), v);
                        }
                    }
                    // Rule D: a queue-driven lop~ / hip~'s gain and rpole coefficient,
                    // read after this sample's due messages (the __var~f values hvcc's signal reads every sample).
                    for (k, (slot, w)) in q.lop_words.iter().enumerate() {
                        for j in 0..2 {
                            let v = if blk_on {
                                h_qlop[k][j]
                            } else {
                                builder
                                    .build_load(
                                        f32t,
                                        qwc(builder, q.base, *w + j, "qlop.p"),
                                        "qlop.v",
                                    )
                                    .unwrap()
                                    .into_float_value()
                            };
                            cache.insert(lop_coef_key(*slot, j), v);
                        }
                    }
                    // A queue-driven vcf~'s three k-rate values (the __var~f values its *~ / min~ read
                    // every sample), after this sample's due messages.
                    for (k, (slot, w)) in q.vcf_words.iter().enumerate() {
                        for j in 0..3 {
                            let v = if blk_on {
                                h_qvcf[k][j]
                            } else {
                                builder
                                    .build_load(
                                        f32t,
                                        qwc(builder, q.base, *w + j, "qvcf.p"),
                                        "qvcf.v",
                                    )
                                    .unwrap()
                                    .into_float_value()
                            };
                            cache.insert(vcf_coef_key(*slot, j), v);
                        }
                    }
                }
                if cl.ndisp > 0 && !blk_on {
                    emit_static_dispatch(ctx, module, builder, func, cl, oscs, now_v);
                }
                for (li, (node, [np, xp, mp, tp])) in cl.lines.iter().enumerate() {
                    // Rule L: a pd-mode line~ is Pd's block ramp.
                    if let Some(Some((_, r))) = h_klr.get(li) {
                        let y = if ln_copy {
                            r.idle_out()
                        } else {
                            emit_pd_line_run_sample(builder, f32t, r, &format!("pdline{}", li))
                        };
                        cache.insert(node_key(*node), y);
                        continue;
                    }
                    if let Some([bi, f, rt]) = cl.line_pd.get(li) {
                        let on = line_gate_on(builder, f32t, cl, *node);
                        let y = gated_line(ctx, builder, func, f32t, on, || {
                            emit_pd_line_sample(
                                builder,
                                f32t,
                                i32t,
                                now_v,
                                [*np, *xp, *mp, *tp, *bi, *f, *rt],
                                h_kln.get(li).copied().flatten(),
                                &format!("pdline{}", li),
                            )
                        });
                        cache.insert(node_key(*node), y);
                        continue;
                    }
                    // __hv_line_f HV_SIMD_NONE (HvSignalLine.h:74-78):
                    //   out = (n < 0) ? t : x; n -= 1; x += m;
                    let nm = |s: &str| format!("line{}_{}", li, s);
                    let n = builder
                        .build_load(i32t, *np, &nm("n.v"))
                        .unwrap()
                        .into_int_value();
                    let x = builder
                        .build_load(f32t, *xp, &nm("x.v"))
                        .unwrap()
                        .into_float_value();
                    let m = builder
                        .build_load(f32t, *mp, &nm("m.v"))
                        .unwrap()
                        .into_float_value();
                    let t = builder
                        .build_load(f32t, *tp, &nm("t.v"))
                        .unwrap()
                        .into_float_value();
                    let neg = builder
                        .build_int_compare(IntPredicate::SLT, n, i32t.const_zero(), &nm("neg"))
                        .unwrap();
                    let y = builder
                        .build_select(neg, t, x, &nm("y"))
                        .unwrap()
                        .into_float_value();
                    let n1 = builder
                        .build_int_sub(n, i32t.const_int(1, false), &nm("n1"))
                        .unwrap();
                    builder.build_store(*np, n1).unwrap();
                    let x1 = builder.build_float_add(x, m, &nm("x1")).unwrap();
                    builder.build_store(*xp, x1).unwrap();
                    cache.insert(node_key(*node), y);
                }
                for (k, (node, slot, incp)) in cl.kph.iter().enumerate() {
                    // __hv_phasor_k_f with the increment read from its cell.
                    let inc = if blk_on {
                        h_kph[k]
                    } else {
                        builder
                            .build_load(i32t, *incp, "kph_inc.v")
                            .unwrap()
                            .into_int_value()
                    };
                    let on = osc_gate_on(builder, f32t, cl, *node);
                    let y = gated_line(ctx, builder, func, f32t, on, || {
                        phasor_sample_mode(
                            builder,
                            f32t,
                            i32t,
                            oscs[*slot].phase_ptr,
                            inc,
                            oscs[*slot].pd,
                        )
                    });
                    cache.insert(node_key(*node), y);
                }
                for (k, (node, slot, incp)) in cl.kosc.iter().enumerate() {
                    // A message-driven osc~ = the osc~ kernel (phasor + cosine
                    // polynomial, unchanged) with the increment read from its cell.
                    let inc = if blk_on {
                        h_kosc[k]
                    } else {
                        builder
                            .build_load(i32t, *incp, "kosc_inc.v")
                            .unwrap()
                            .into_int_value()
                    };
                    // A frequency-driven osc~ is always exact (pdlang mode too); an osc~ here
                    // with only phase messages (an empty left inlet) can be a 1-word slot: its cell keeps the
                    // init step, and a phase message writes word 0 only, as in libpd mode.
                    let ow = pd_osc_1word_node(module, *node);
                    let on = osc_gate_on(builder, f32t, cl, *node);
                    let run = on.is_none()
                        && super::eval::pd_osc_runs(
                            module,
                            &cache,
                            ow,
                            NodeId::from_untyped(*node),
                        );
                    let y = gated_line(ctx, builder, func, f32t, on, || {
                        osc_sample(
                            module,
                            builder,
                            fma_fn,
                            f32t,
                            i32t,
                            oscs[*slot].phase_ptr,
                            inc,
                            ow,
                            run,
                            super::pd_osc_period(module, *node),
                        )
                    });
                    if run {
                        cache.insert(pd_tick_run_osc_key(*slot), y);
                    }
                    cache.insert(node_key(*node), y);
                }
                for (k, (node, vp)) in cl.sigs.iter().enumerate() {
                    // `__hv_varread_f` of a message-driven sig~'s value.
                    let y = if blk_on {
                        h_ksig[k]
                    } else {
                        builder
                            .build_load(f32t, *vp, "ksig.v")
                            .unwrap()
                            .into_float_value()
                    };
                    cache.insert(node_key(*node), y);
                }
            } else if let Some(q) = &cl.queue {
                // A later segment of a cut tick: the queue-driven filter coefficients are no tree's nodes, so no tap
                // carries them; the queue delivers only at the tick start (the first segment), so their cells hold the
                // values the first segment read.
                let ld = |w: usize, nm: &str| {
                    builder
                        .build_load(f32t, qwc(builder, q.base, w, nm), nm)
                        .unwrap()
                        .into_float_value()
                };
                for (k, (node, w)) in q.bp_words.iter().enumerate() {
                    let nm = ("seg.qbp", "seg.qbp");
                    let v = q_bp_coefs(builder, f32t, q, lops, *w, q.bp_pd[k], nm);
                    for (j, v) in v.into_iter().enumerate() {
                        cache.insert(bp_coef_key(*node, j), v);
                    }
                }
                for (slot, w) in q.lop_words.iter() {
                    for j in 0..2 {
                        cache.insert(lop_coef_key(*slot, j), ld(*w + j, "seg.qlop"));
                    }
                }
                for (slot, w) in q.vcf_words.iter() {
                    for j in 0..3 {
                        cache.insert(vcf_coef_key(*slot, j), ld(*w + j, "seg.qvcf"));
                    }
                }
                // The last segment's done-connected tabplay~ players (`unit::emit_tick_loop`): each one's phase before
                // this sample's step, after the first segment applied the tick's commands.
                for (k, (_, slot, _)) in g.sig_tabpd.iter().enumerate() {
                    tabpd_ph0.push(super::eval::tabsig::tabplay_phase(
                        builder,
                        lops[*slot].ym_ptr,
                        &format!("tpd{}_ph0", k),
                    ));
                }
            }
            if !pre {
                // A later segment of a cut tick: a filter's method carriers (`eval::PD_SIGMETH_MD`) are read by its
                // kernel, not evaluated as nodes, so no tap carries them either; their cells hold the tick start's
                // values, as for the coefficients above.
                let carriers = super::eval::sigmeth_carrier_nodes(module);
                let ld = |p: PointerValue<'ctx>| {
                    builder
                        .build_load(f32t, p, "seg.msig")
                        .unwrap()
                        .into_float_value()
                };
                for (node, vp) in cl
                    .sigs
                    .iter()
                    .filter(|(n, _)| carriers.contains(&NodeId::from_untyped(*n)))
                {
                    cache.insert(node_key(*node), ld(*vp));
                }
                if let Some(q) = &cl.queue {
                    for (key, w) in q.sig_words.iter().filter(|(k, _)| {
                        k.as_node()
                            .is_some_and(|n| carriers.contains(&NodeId::from_untyped(n)))
                    }) {
                        cache.insert(*key, ld(qwc(builder, q.base, *w, "seg.msig.p")));
                    }
                }
            }
            if seg.last() {
                let now1 = builder
                    .build_int_add(now_v, i32t.const_int(1, false), "ctl_now.next")
                    .unwrap();
                builder.build_store(cl.now, now1).unwrap();
            }
        }
        // Delayed r~ reads: load every var slot FIRST (hvcc schedules
        // these reads before the var's write) and seed the memo for each r~ node.
        if !var_ptrs.is_empty() {
            let loaded: Vec<FloatValue> = var_ptrs
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    builder
                        .build_load(f32t, *p, &format!("srvar{}_rd", i))
                        .unwrap()
                        .into_float_value()
                })
                .collect();
            // Each delayed `r~` read, and the delayed per-throw reads of a catch~ sum.
            for (key, block, slot) in g.srp.seeded_reads(g.var_sends, g.blk_sends) {
                if !block {
                    cache.insert(key, loaded[slot]);
                }
            }
        }
        // Pd modes: previous-block r~ / catch~ reads load ring[tick] (written 64 samples ago) at the sample
        // start and seed the memo, like the one-sample vars above.
        let blk_t: Option<IntValue<'ctx>> = dl.blk_tick.map(|p| {
            let t = builder
                .build_load(i32t, p, "srblk_tick.v")
                .unwrap()
                .into_int_value();
            if seg.last() {
                t
            } else {
                // The cell advances in the last segment: here the sample's place is the cell plus the loop counter.
                let t1 = builder.build_int_add(t, i_cur, "seg.tick").unwrap();
                builder
                    .build_and(t1, i32t.const_int(63, false), "seg.tick.w")
                    .unwrap()
            }
        });
        if let (true, Some(t)) = (g.tabrecv, blk_t) {
            // `tabreceive~` reads the table at the sample's place in the tick (eval/tabsig.rs `tabrecv_sample`).
            let tf = builder
                .build_signed_int_to_float(t, f32t, "tabrecv_tick")
                .unwrap();
            cache.insert(super::eval::tabsig::TABRECV_TICK_KEY, tf);
        }
        if let (true, Some(t)) = (pre, blk_t) {
            let load = |slot: usize| -> FloatValue<'ctx> {
                // SAFETY: tick is in 0..64 and every ring holds 64 words.
                let p = unsafe {
                    builder
                        .build_in_bounds_gep(
                            f32t,
                            dl.blk_bufs[slot],
                            &[t],
                            &format!("srblk{}_p", slot),
                        )
                        .unwrap()
                };
                builder
                    .build_load(f32t, p, &format!("srblk{}_rd", slot))
                    .unwrap()
                    .into_float_value()
            };
            let mut rd: Vec<Option<FloatValue<'ctx>>> = vec![None; dl.blk_bufs.len()];
            let mut get =
                |slot: usize| -> FloatValue<'ctx> { *rd[slot].get_or_insert_with(|| load(slot)) };
            for (key, block, slot) in g.srp.seeded_reads(g.var_sends, g.blk_sends) {
                if block {
                    cache.insert(key, get(slot));
                }
            }
            // A `tabreceive~` that runs before its table's `tabsend~` copies the point the sender stored a tick ago.
            for (key, slot) in g.tab_rings {
                cache.insert(*key, get(*slot));
            }
        }
        // A cut tick: the unit outputs this segment reads and the values an earlier segment stored for it, seeded like
        // the ring reads above (the sample's place in the tick is the loop counter).
        for (key, buf) in g.unit_seeds {
            cache.insert(
                *key,
                seg_vec_load(builder, f32t, dl.unit_out[*buf], i_w, "unit_out"),
            );
        }
        for (key, tap) in g.tap_seeds {
            cache.insert(*key, seg_vec_load(builder, f32t, dl.taps[*tap], i_w, "tap"));
        }
        // hvcc mode: each message-driven tabwrite~ whose readers run after it in hvcc's signal
        // order is stored before the sample's outputs (its input holds no reader of a written table: build.rs checks), so
        // they read this sample's write (eval/tabsig.rs `hv_tabw_sample`). One whose input reads no delay line is stored
        // before the delay-line block, so a reader of its table that feeds a delay-line object reads this sample's write
        // too; one whose input reads a delay line is stored after the block, which reads it (and then no reader of its
        // table feeds a delay-line object: eval/tabsig.rs `hv_tabw_table` checks).
        macro_rules! hv_tabw_early {
            ($pre_delays:expr) => {
                for (i, tw) in g.tab_ws.iter().enumerate() {
                    if tw.hv != Some(true) || g.srp.delay.reads_in(&tw.input) == $pre_delays {
                        continue;
                    }
                    let x = eval_node(
                        &tw.input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds,
                        qrt, &mut cache,
                    );
                    let cmd = ctl.and_then(|cl| cl.queue.as_ref()).and_then(|q| {
                        q.tabw_words
                            .iter()
                            .find(|(n, _)| *n == tw.node.untyped())
                            .map(|(_, w)| qwc(builder, q.base, *w, &format!("hvtabw{}_cmd", i)))
                    });
                    super::eval::tabsig::hv_tabw_sample(
                        module,
                        builder,
                        func,
                        lops[tw.slot].ym_ptr,
                        tw.data.len() as u64,
                        lops[tw.slot].tabw_pts,
                        lops[tw.slot].pts_ptr,
                        x,
                        cmd,
                        &format!("hvtabw{}", i),
                    );
                }
            };
        }
        hv_tabw_early!(true);
        // Delay lines: hvcc's per-sample order (DelayPlan): readers that
        // feed their own writer first, then every table write, then the other
        // readers; each read is pre-seeded into the memo. Ring heads wrap at `size`
        // (`x + 1 == size ? 0 : x + 1`), reproducing hvcc's static timer resets.
        if !dl.tables.is_empty() {
            // The segment that writes line `ti`: a cut tick writes a line in its first segment when `UnitPlan::del_first`
            // says so (its `vd~`s read the tick's own samples there), every other line in the last.
            let writes_here = |ti: usize| match g.unit {
                Some(p) if p.del_first.get(ti).copied().unwrap_or(false) => seg.first(),
                _ => seg.last(),
            };
            let advance =
                |head: PointerValue<'ctx>, cur: IntValue<'ctx>, size: IntValue<'ctx>, nm: &str| {
                    let nx = builder
                        .build_int_add(cur, i32t.const_int(1, false), &format!("{}_nx", nm))
                        .unwrap();
                    let wrap = builder
                        .build_int_compare(IntPredicate::EQ, nx, size, &format!("{}_wrap", nm))
                        .unwrap();
                    let nv = builder
                        .build_select(wrap, i32t.const_zero(), nx, &format!("{}_next", nm))
                        .unwrap()
                        .into_int_value();
                    builder.build_store(head, nv).unwrap();
                };
            let elem = |buf: PointerValue<'ctx>, idx: IntValue<'ctx>, nm: &str| {
                // SAFETY: -PD_VD_GUARD <= idx < size, inside the buffer (init clamps `size`; `guarded`).
                unsafe { builder.build_in_bounds_gep(f32t, buf, &[idx], nm) }.unwrap()
            };
            // A table a pd-mode vd~ reads keeps its ring after `PD_VD_GUARD` guard words (delay.rs `pd_ring_base`): the
            // ring base every reader and the writer index, and whether the writer also stores the guard copy.
            let guarded = |ti: usize| dl.pd_lim.get(ti).is_some_and(Option::is_some);
            let ring = |ti: usize, buf: PointerValue<'ctx>| {
                if guarded(ti) {
                    super::delay::pd_ring_base(builder, f32t, buf, &format!("del{}_base", ti))
                } else {
                    buf
                }
            };
            // A line whose `delwrite~` is inside a `switch~` canvas (`DelayRt::gates`): whether that canvas is on this
            // sample. Its write and reads, with their heads' steps, run only then; a read gives 0.0 otherwise, which only
            // the canvas's gate reads.
            let del_on = |ti: usize| -> Option<IntValue<'ctx>> {
                let flag = dl.gates.get(ti).copied().flatten()?;
                Some(match ctl {
                    Some(cl) => switch_flag_on(builder, f32t, cl, flag),
                    None => ctx.bool_type().const_zero(),
                })
            };
            let read =
                |k: usize, cache: &mut std::collections::HashMap<MemoKey, FloatValue<'ctx>>| {
                    let (rp, ti, _, node) = dl.readers[k];
                    let (_, buf, size) = dl.tables[ti];
                    let buf = ring(ti, buf);
                    let v = gated_line(ctx, builder, func, f32t, del_on(ti), || {
                        let r = builder
                            .build_load(i32t, rp, &format!("delr{}_r.v", k))
                            .unwrap()
                            .into_int_value();
                        let p = elem(buf, r, &format!("delr{}_p", k));
                        let v = builder
                            .build_load(f32t, p, &format!("delr{}_y", k))
                            .unwrap()
                            .into_float_value();
                        advance(rp, r, size, &format!("delr{}_r", k));
                        v
                    });
                    cache.insert(node_key(node), v);
                };
            let write_table = |ti: usize,
                               cache: &mut std::collections::HashMap<MemoKey, FloatValue<'ctx>>,
                               mirror_due: &mut Vec<(
                PointerValue<'ctx>,
                IntValue<'ctx>,
                IntValue<'ctx>,
            )>| {
                let input = match &dl.inputs[ti] {
                    Some(i) => i,
                    None => return,
                };
                let x = eval_node(
                    input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
                );
                let (wp, buf, size) = dl.tables[ti];
                if let Some(on) = del_on(ti) {
                    // Only fixed `delread~`s of its own canvas read a switched line (`switch::check_switched_delays`;
                    // a `vd~` there is refused): no guard copy, no `vd~` head.
                    gated_do(
                        ctx,
                        builder,
                        func,
                        Some(on),
                        &format!("del{}_sw", ti),
                        || {
                            let w = builder
                                .build_load(i32t, wp, &format!("del{}_w.v", ti))
                                .unwrap()
                                .into_int_value();
                            let p = elem(ring(ti, buf), w, &format!("del{}_p", ti));
                            builder.build_store(p, x).unwrap();
                            advance(wp, w, size, &format!("del{}_w", ti));
                        },
                    );
                    return;
                }
                let w = builder
                    .build_load(i32t, wp, &format!("del{}_w.v", ti))
                    .unwrap()
                    .into_int_value();
                let rb = ring(ti, buf);
                let p = elem(rb, w, &format!("del{}_p", ti));
                builder.build_store(p, x).unwrap();
                if guarded(ti) {
                    let nm = format!("del{}_g", ti);
                    let mi = super::delay::pd_mirror_index(builder, i32t, w, size, &nm);
                    let gp = elem(rb, mi, &format!("{}p", nm));
                    builder.build_store(gp, x).unwrap();
                }
                if let Some(Some((th, _, _))) = dl.vt.get(ti) {
                    // vd~: `hTable_setHead(table, w + 1)` after the store
                    // (HvSignalTabwrite.h). hvcc's write-wrap timer (t = k*size, k >=
                    // 1) arms the `mirror` message one sample later, which copies
                    // buf[0] into the mirror slot buf[size] BEFORE that sample's
                    // signal (HvTable.c `mirror`). Equivalently: a write at w == 0
                    // whose previous head is non-zero (head is 0 only before the very
                    // first write) is mirrored at the end of this sample.
                    let th_old = builder
                        .build_load(i32t, *th, &format!("del{}_th.v", ti))
                        .unwrap()
                        .into_int_value();
                    let h = builder
                        .build_int_add(w, i32t.const_int(1, false), &format!("del{}_h", ti))
                        .unwrap();
                    builder.build_store(*th, h).unwrap();
                    let w0 = builder
                        .build_int_compare(
                            IntPredicate::EQ,
                            w,
                            i32t.const_zero(),
                            &format!("del{}_w0", ti),
                        )
                        .unwrap();
                    let lapped = builder
                        .build_int_compare(
                            IntPredicate::NE,
                            th_old,
                            i32t.const_zero(),
                            &format!("del{}_lapped", ti),
                        )
                        .unwrap();
                    let due = builder
                        .build_and(w0, lapped, &format!("del{}_mdue", ti))
                        .unwrap();
                    mirror_due.push((buf, size, due));
                }
                advance(wp, w, size, &format!("del{}_w", ti));
            };
            match g.srp.delay.hv_seq.as_ref() {
                None => {
                    // A cut tick reads in the first segment and writes each line in its `writes_here` segment.
                    for k in 0..dl.readers.len() {
                        if dl.readers[k].2 && pre {
                            read(k, &mut cache);
                        }
                    }
                    for ti in 0..dl.inputs.len() {
                        if writes_here(ti) {
                            write_table(ti, &mut cache, &mut mirror_due);
                        }
                    }
                    for k in 0..dl.readers.len() {
                        if !dl.readers[k].2 && pre {
                            read(k, &mut cache);
                        }
                    }
                }
                Some(seq) => {
                    // Every read / write in hvcc's per-graph order; a vd~ is
                    // evaluated (memoised) at its place, a delread~ loaded there; unreached ones skipped.
                    // A cut tick keeps the order within each segment: a `delread~` is loaded in the first (later ones take
                    // it through a tap), a vd~ is evaluated in the segment whose roots reach it (a later one finds it
                    // seeded), and each line's write is in its `writes_here` segment (the last but for `del_first`).
                    let roots: Vec<&Signal> = g
                        .sig_l
                        .iter()
                        .chain(g.sig_r.iter())
                        .chain(
                            dl.inputs
                                .iter()
                                .enumerate()
                                .filter(|(ti, _)| writes_here(*ti))
                                .filter_map(|(_, s)| s.as_ref()),
                        )
                        .chain(g.sig_snap.iter().flatten())
                        .chain(g.sig_thr.iter())
                        .chain(g.sig_env.iter().flatten())
                        .chain(g.sig_qthr.iter().flatten())
                        .chain(g.var_inputs.iter())
                        .chain(g.blk_inputs.iter())
                        .chain(g.unit_feeds.iter().map(|(_, s)| s))
                        .chain(g.tap_stores.iter().map(|(s, _)| s))
                        .collect();
                    for op in seq {
                        match op {
                            DelOp::Read(node) => {
                                if let Some(k) = dl.readers.iter().position(|r| r.3 == *node) {
                                    if pre {
                                        read(k, &mut cache);
                                    }
                                } else if let Some(s) = roots
                                    .iter()
                                    .find_map(|r| find_unmemoised(r, node_key(*node), &cache))
                                {
                                    eval_node(
                                        s, module, builder, fma_fn, f32t, i32t, oscs, lops, noises,
                                        vds, qrt, &mut cache,
                                    );
                                }
                            }
                            DelOp::Write(pt) => {
                                if let Some(ti) = dl.plan_tables.iter().position(|t| t == pt) {
                                    if writes_here(ti) {
                                        write_table(ti, &mut cache, &mut mirror_due);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        hv_tabw_early!(false);
        // hvcc's dac~ (HLangDac.py:41-56): each CONNECTED channel is one `__add~f`
        // whose inlet 0 is the (cascade-summed) signal and inlet 1 the output buffer
        // O<k>, zeroed every block (`__hv_zero_f`, Heavy_NAME.cpp:230-233), so the
        // stored sample is `s + 0.0f` (`__hv_add_f(s, O, O)`): a `-0.0` becomes
        // `+0.0`. An unconnected dac~ inlet stores 0.0 (+0.0, hvcc
        // creates no add and stores the zeroed buffer).
        let zero_out = f32t.const_float(0.0);
        // L sample: evaluate the signal feeding dac~ inlet 0, store at idx_l. (Only the last segment of a cut tick.)
        if seg.last() {
            let sample_l = match g.sig_l {
                Some(sl) => {
                    let s = eval_node(
                        sl, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt,
                        &mut cache,
                    );
                    dac_accumulate(builder, f32t, s, "dac_l")
                }
                None => zero_out,
            };
            let idx_l = builder.build_int_add(block_base, i_w, "idx_l").unwrap();
            let (out_l, out_r) = match out {
                OutBufs::Planar(p) => (p, p),
                OutBufs::Split(l, r) => (l, r),
            };
            store_at(builder, f32t, out_l, idx_l, sample_l);
            // R sample: evaluate the signal feeding dac~ inlet 1 (reusing any node
            // already lowered for L this sample), store at idx_r.
            let sample_r = match g.sig_r {
                Some(sr_sig) => {
                    let s = eval_node(
                        sr_sig, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt,
                        &mut cache,
                    );
                    dac_accumulate(builder, f32t, s, "dac_r")
                }
                None => zero_out,
            };
            let idx_r = match out {
                OutBufs::Planar(_) => {
                    let idx_r0 = builder.build_int_add(block_base, bs64, "idx_r0").unwrap();
                    builder.build_int_add(idx_r0, i_w, "idx_r").unwrap()
                }
                OutBufs::Split(..) => idx_l,
            };
            store_at(builder, f32t, out_r, idx_r, sample_r);
        }
        // The signal -> control objects, after this sample's messages and its
        // signal: hvcc runs __hv_sample_f / __hv_schmitt_f in the chunk's signal functions.
        if let (Some(cl), Some(now_v)) = (ctl, now_cur) {
            if let Some((t, sc)) = cl
                .timed
                .as_ref()
                .and_then(|t| t.sc.as_ref().map(|s| (t, s)))
            {
                let input =
                |sig: &Option<Signal>,
                 cache: &mut std::collections::HashMap<MemoKey, FloatValue<'ctx>>| {
                    match sig {
                        Some(sg) => eval_node(
                            sg, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt,
                            cache,
                        ),
                        None => f32t.const_float(0.0), // no signal connection: hvcc's zero buffer
                    }
                };
                // Every `snapshot~`, in hvcc's signal-function order (SigCtl::snaps).
                for (k, (arm, vp)) in sc.snap.iter().copied().enumerate() {
                    // __hv_sample_f: an armed read stores this sample and resets the slot.
                    let v = input(&g.sig_snap[k], &mut cache);
                    if sc.pd_snap {
                        // Pd's `snapshot_tilde_perform` (`d_ctl.c:454-463`, `:476`) stores
                        // the tick's LAST sample; a bang reads the cell at once (timed.rs `pd_snap_msg`).
                        let low = builder
                            .build_and(now_v, i32t.const_int(63, false), "snap.low")
                            .unwrap();
                        let last = builder
                            .build_int_compare(
                                IntPredicate::EQ,
                                low,
                                i32t.const_int(63, false),
                                "snap.last",
                            )
                            .unwrap();
                        let old = builder
                            .build_load(f32t, vp, "snap.old")
                            .unwrap()
                            .into_float_value();
                        let nv = builder
                            .build_select(last, v, old, "snap.nv")
                            .unwrap()
                            .into_float_value();
                        builder.build_store(vp, nv).unwrap();
                        continue;
                    }
                    let a = builder
                        .build_load(i32t, arm, "snap.arm.v")
                        .unwrap()
                        .into_int_value();
                    let armed = builder
                        .build_int_compare(IntPredicate::NE, a, i32t.const_zero(), "snap.armed")
                        .unwrap();
                    let old = builder
                        .build_load(f32t, vp, "snap.old")
                        .unwrap()
                        .into_float_value();
                    let nv = builder
                        .build_select(armed, v, old, "snap.nv")
                        .unwrap()
                        .into_float_value();
                    builder.build_store(vp, nv).unwrap();
                    builder.build_store(arm, i32t.const_zero()).unwrap();
                }
                if let Some(th) = &sc.thr {
                    let val = input(g.sig_thr, &mut cache);
                    // `rest` (a bang out of outlet 1) and `trig` (outlet 0) at this sample.
                    let (rest, trig) = match &th.cells {
                        // hvcc mode, __hv_schmitt_f, HV_SIMD_NONE: the counter decrements first; a triggered
                        // schmitt below rVal (counter 0) rests -> outlet 1, an idle one at or above tVal
                        // triggers -> outlet 0; the bang is stamped with this sample.
                        super::rt::ThrCells::Hv {
                            cnt,
                            tk,
                            rk,
                            t_val,
                            r_val,
                        } => {
                            let c = builder
                                .build_load(i32t, *cnt, "thr.c")
                                .unwrap()
                                .into_int_value();
                            let pos = builder
                                .build_int_compare(
                                    IntPredicate::SGT,
                                    c,
                                    i32t.const_zero(),
                                    "thr.pos",
                                )
                                .unwrap();
                            let cm = builder
                                .build_int_sub(c, i32t.const_int(1, false), "thr.cm")
                                .unwrap();
                            let c1 = builder
                                .build_select(pos, cm, c, "thr.c1")
                                .unwrap()
                                .into_int_value();
                            let stv = builder
                                .build_load(f32t, th.state, "thr.st")
                                .unwrap()
                                .into_float_value();
                            let on = builder
                                .build_float_compare(
                                    inkwell::FloatPredicate::UNE,
                                    stv,
                                    f32t.const_float(0.0),
                                    "thr.on",
                                )
                                .unwrap();
                            let z = builder
                                .build_int_compare(IntPredicate::EQ, c1, i32t.const_zero(), "thr.z")
                                .unwrap();
                            let lt = builder
                                .build_float_compare(
                                    inkwell::FloatPredicate::OLT,
                                    val,
                                    f32t.const_float(*r_val as f64),
                                    "thr.lt",
                                )
                                .unwrap();
                            let ge = builder
                                .build_float_compare(
                                    inkwell::FloatPredicate::OGE,
                                    val,
                                    f32t.const_float(*t_val as f64),
                                    "thr.ge",
                                )
                                .unwrap();
                            let lz = builder.build_and(lt, z, "thr.lz").unwrap();
                            let rest = builder.build_and(on, lz, "thr.rest").unwrap();
                            let off = builder.build_not(on, "thr.off").unwrap();
                            let gz = builder.build_and(ge, z, "thr.gz").unwrap();
                            let trig = builder.build_and(off, gz, "thr.trig").unwrap();
                            let s1 = builder
                                .build_select(trig, f32t.const_float(1.0), stv, "thr.s1")
                                .unwrap()
                                .into_float_value();
                            let ns = builder
                                .build_select(rest, f32t.const_float(0.0), s1, "thr.ns")
                                .unwrap()
                                .into_float_value();
                            builder.build_store(th.state, ns).unwrap();
                            let tk = builder
                                .build_load(i32t, *tk, "thr.tk.v")
                                .unwrap()
                                .into_int_value();
                            let rk = builder
                                .build_load(i32t, *rk, "thr.rk.v")
                                .unwrap()
                                .into_int_value();
                            let k1 = builder
                                .build_select(trig, tk, c1, "thr.k1")
                                .unwrap()
                                .into_int_value();
                            let nc = builder
                                .build_select(rest, rk, k1, "thr.nc")
                                .unwrap()
                                .into_int_value();
                            builder.build_store(*cnt, nc).unwrap();
                            (rest, trig)
                        }
                        // libpd / pdlang mode, `threshold_tilde_perform` (`d_ctl.c:804-841`) one sample at a time.
                        // At a tick's first sample (every message of that time already delivered): with dead time
                        // left it loses `x_msecpertick` and the tick looks for no crossing, else the tick looks.
                        // While it looks, high state and `x < lo` rests (outlet 1, dead time `lodead`), low state
                        // and `x >= hi` triggers (outlet 0, dead time `hidead`); either ends the tick's looking
                        // (Pd's `goto done`), so a tick makes one bang at most.
                        super::rt::ThrCells::Pd {
                            wait,
                            act,
                            hi,
                            lo,
                            hidead,
                            lodead,
                            mspt,
                        } => {
                            let ldf = |p: PointerValue<'ctx>, nm: &str| {
                                builder.build_load(f32t, p, nm).unwrap().into_float_value()
                            };
                            let zero = f32t.const_float(0.0);
                            let one = f32t.const_float(1.0);
                            let low = builder
                                .build_and(now_v, i32t.const_int(63, false), "thr.low")
                                .unwrap();
                            let first = builder
                                .build_int_compare(
                                    IntPredicate::EQ,
                                    low,
                                    i32t.const_zero(),
                                    "thr.first",
                                )
                                .unwrap();
                            let dw = ldf(*wait, "thr.dw");
                            let dead = builder
                                .build_float_compare(
                                    inkwell::FloatPredicate::OGT,
                                    dw,
                                    zero,
                                    "thr.dead",
                                )
                                .unwrap();
                            let ms = ldf(*mspt, "thr.mspt.v");
                            let dw1 = builder.build_float_sub(dw, ms, "thr.dw1").unwrap();
                            let fd = builder.build_and(first, dead, "thr.fd").unwrap();
                            let dw2 = builder
                                .build_select(fd, dw1, dw, "thr.dw2")
                                .unwrap()
                                .into_float_value();
                            let a = ldf(*act, "thr.act.v");
                            let a0 = builder
                                .build_select(dead, zero, one, "thr.a0")
                                .unwrap()
                                .into_float_value();
                            let a1 = builder
                                .build_select(first, a0, a, "thr.a1")
                                .unwrap()
                                .into_float_value();
                            let look = builder
                                .build_float_compare(
                                    inkwell::FloatPredicate::UNE,
                                    a1,
                                    zero,
                                    "thr.look",
                                )
                                .unwrap();
                            let stv = ldf(th.state, "thr.st");
                            let on = builder
                                .build_float_compare(
                                    inkwell::FloatPredicate::UNE,
                                    stv,
                                    zero,
                                    "thr.on",
                                )
                                .unwrap();
                            let hv = ldf(*hi, "thr.hi.v");
                            let lv = ldf(*lo, "thr.lo.v");
                            let lt = builder
                                .build_float_compare(
                                    inkwell::FloatPredicate::OLT,
                                    val,
                                    lv,
                                    "thr.lt",
                                )
                                .unwrap();
                            let ge = builder
                                .build_float_compare(
                                    inkwell::FloatPredicate::OGE,
                                    val,
                                    hv,
                                    "thr.ge",
                                )
                                .unwrap();
                            let lk_on = builder.build_and(look, on, "thr.lkon").unwrap();
                            let rest = builder.build_and(lk_on, lt, "thr.rest").unwrap();
                            let off = builder.build_not(on, "thr.off").unwrap();
                            let lk_off = builder.build_and(look, off, "thr.lkoff").unwrap();
                            let trig = builder.build_and(lk_off, ge, "thr.trig").unwrap();
                            let fire = builder.build_or(rest, trig, "thr.fire").unwrap();
                            let s1 = builder
                                .build_select(trig, one, stv, "thr.s1")
                                .unwrap()
                                .into_float_value();
                            let ns = builder
                                .build_select(rest, zero, s1, "thr.ns")
                                .unwrap()
                                .into_float_value();
                            builder.build_store(th.state, ns).unwrap();
                            let hd = ldf(*hidead, "thr.hd.v");
                            let lod = ldf(*lodead, "thr.ld.v");
                            let w1 = builder
                                .build_select(trig, hd, dw2, "thr.w1")
                                .unwrap()
                                .into_float_value();
                            let nw = builder
                                .build_select(rest, lod, w1, "thr.nw")
                                .unwrap()
                                .into_float_value();
                            builder.build_store(*wait, nw).unwrap();
                            let na = builder
                                .build_select(fire, zero, a1, "thr.na")
                                .unwrap()
                                .into_float_value();
                            builder.build_store(*act, na).unwrap();
                            (rest, trig)
                        }
                    };
                    // hvcc SCHEDULES the bang stamped with this sample; it
                    // is sent before the next sample, i.e. at the start of the NEXT process() call when this is the
                    // call's last sample: held in `pend` / `pts` then (emit_thr_flush), printed now otherwise.
                    let last_i = builder
                        .build_int_sub(bs32, i32t.const_int(1, false), "thr.lasti")
                        .unwrap();
                    let is_last = builder
                        .build_int_compare(IntPredicate::EQ, i_cur, last_i, "thr.last")
                        .unwrap();
                    // Rule P: pd mode reports Pd's logical time, the end of this sample's tick
                    // `(now & ~63) + 64` (ThrPlan::pd); hvcc mode this sample.
                    let rts = if th.pd() {
                        let lo = builder
                            .build_and(now_v, i32t.const_int(!63u32 as u64, false), "thr.tick")
                            .unwrap();
                        builder
                            .build_int_add(lo, i32t.const_int(64, false), "thr.pts")
                            .unwrap()
                    } else {
                        now_v
                    };
                    // The bang reaches each print of the outlet (`__cast_b` passes a bang), in order.
                    for (fire, labels, nm, k) in [
                        (rest, &th.outs[1], "thr.r", 1u64),
                        (trig, &th.outs[0], "thr.t", 0u64),
                    ] {
                        if labels.is_empty() {
                            continue;
                        }
                        let bgo = ctx.append_basic_block(func, &format!("{}.go", nm));
                        let bhold = ctx.append_basic_block(func, &format!("{}.hold", nm));
                        let bnow = ctx.append_basic_block(func, &format!("{}.now", nm));
                        let bnext = ctx.append_basic_block(func, &format!("{}.next", nm));
                        builder.build_conditional_branch(fire, bgo, bnext).unwrap();
                        builder.position_at_end(bgo);
                        builder
                            .build_conditional_branch(is_last, bhold, bnow)
                            .unwrap();
                        builder.position_at_end(bhold);
                        builder
                            .build_store(th.pend, i32t.const_int(k + 1, false))
                            .unwrap();
                        builder.build_store(th.pts, rts).unwrap();
                        builder.build_unconditional_branch(bnext).unwrap();
                        builder.position_at_end(bnow);
                        for lab in labels {
                            let (f, lp, arr, n) = print_call_args(
                                module,
                                lab,
                                &[pdlang_control::control::MAtom::Bang],
                            );
                            builder
                                .build_call(
                                    f,
                                    &[
                                        t.print_ctx.into(),
                                        lp.into(),
                                        rts.into(),
                                        arr.into(),
                                        i32t.const_int(n as u64, false).into(),
                                    ],
                                    "",
                                )
                                .unwrap();
                        }
                        builder.build_unconditional_branch(bnext).unwrap();
                        builder.position_at_end(bnext);
                    }
                }
            }
        }
        // Each queue-lowered env~ after this sample's signal (sEnv_process among the signal
        // functions), in hvcc's signal order; a completed window queues its message (dispatched before
        // the NEXT sample).
        if let (Some(cl), Some(ts)) = (ctl, env_ts) {
            // Pd mode calls its env~ kernels below, with the threshold~ ones.
            if let Some(q) = cl.queue.as_ref().filter(|q| q.pd.is_none()) {
                for (k, (_, f)) in q.env_fns.iter().enumerate() {
                    let x = match &g.sig_env[k] {
                        Some(sg) => eval_node(
                            sg, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt,
                            &mut cache,
                        ),
                        None => f32t.const_float(0.0),
                    };
                    builder
                        .build_call(*f, &[q.base.into(), x.into(), ts.into()], "")
                        .unwrap();
                }
            }
        }
        // Rule C: each queue-lowered snapshot~ after this sample's signal (__hv_sample_f among
        // the signal functions), in hvcc's signal order: an armed one queues this sample's
        // input at ts = this sample + 1 (delivered before the NEXT sample).
        if let (Some(cl), Some(now)) = (ctl, now_cur) {
            if let Some(q) = &cl.queue {
                if !q.snap_fns.is_empty() {
                    let ts = builder
                        .build_int_add(now, i32t.const_int(1, false), "qsnap.ts")
                        .unwrap();
                    for &k in g.qsnap_order {
                        let f = &q.snap_fns[k].1;
                        let x = match &g.sig_qsnap[k] {
                            Some(sg) => eval_node(
                                sg, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds,
                                qrt, &mut cache,
                            ),
                            None => f32t.const_float(0.0),
                        };
                        // A `print~` or `snapshot~` in a switched canvas (its input is the canvas's gate keyed by the
                        // box, `lower::switch`) is called only while the gate's flag is on: Pd skips its perform while
                        // the canvas is off, so a `print~`'s stage and its post wait for the canvas, and a
                        // `snapshot~` keeps the value its last tick on stored.
                        let gated = gate_flag(&g.sig_qsnap[k], q.snap_fns[k].0).map(|fl| {
                            eval_node(
                                fl, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds,
                                qrt, &mut cache,
                            )
                        });
                        // A split pd `snapshot~` (`pd_parts`) keeps the sample; the run's end stores the tick's last.
                        if gated.is_none() && pd_parts.is_some_and(|pp| pp.snap[k].is_some()) {
                            let slot = match snap_last.iter().find(|(j, _)| *j == k) {
                                Some((_, s)) => *s,
                                None => {
                                    let s =
                                        entry_alloca(builder, f32t, &format!("qsnap{}.last", k));
                                    snap_last.push((k, s));
                                    s
                                }
                            };
                            builder.build_store(slot, x).unwrap();
                            continue;
                        }
                        // A `print~` kernel takes the host's ctx as a fourth argument (its text goes to the host).
                        let mut args = vec![q.base.into(), x.into(), ts.into()];
                        if f.count_params() == 4 {
                            args.push(q.print_ctx.into());
                        }
                        if let Some(fl) = gated {
                            gated_call(builder, f32t, fl, "qsnap.sw", || {
                                builder.build_call(*f, &args, "").unwrap();
                            });
                            continue;
                        }
                        builder.build_call(*f, &args, "").unwrap();
                    }
                }
            }
        }
        // In pd mode each queue-lowered env~ and threshold~ after this sample's signal, in
        // `pd_sigctl_order` (Pd's DSP order), with ts = this sample + 1. Each queues its clock at the tick's last sample
        // at Pd's time A (it runs at the next tick start), so the calls' order is the clocks' order, as in Pd.
        if let (Some(cl), Some(now)) = (ctl, now_cur) {
            // hvcc mode has only the `tabplay~` done clocks here (its env~ kernels are called above): the order list holds
            // nothing else.
            if let Some(q) = cl
                .queue
                .as_ref()
                .filter(|q| q.pd.is_some() || !q.tabpd_fns.is_empty())
            {
                if !q.thr_fns.is_empty()
                    || !q.env_fns.is_empty()
                    || !q.tabpd_fns.is_empty()
                    || !q.bang_fns.is_empty()
                {
                    let ts = builder
                        .build_int_add(now, i32t.const_int(1, false), "qsc.ts")
                        .unwrap();
                    // Split kernels (`pd_parts`): the sample's place in the tick, the run's place plus its place in the run.
                    let place = blk_low.filter(|_| sc_split).map(|low| {
                        let d = builder.build_int_sub(i_cur, i_hdr, "qsc.d").unwrap();
                        builder.build_int_add(low, d, "qsc.place").unwrap()
                    });
                    for &sc in g.pd_sigctl_order {
                        let (f, x) = match sc {
                            SigCtl::Thr(k) | SigCtl::Env(k) => {
                                let (f, sig) = if let SigCtl::Thr(_) = sc {
                                    (q.thr_fns[k], &g.sig_qthr[k])
                                } else {
                                    (q.env_fns[k].1, &g.sig_env[k])
                                };
                                let x = match sig {
                                    Some(sg) => eval_node(
                                        sg, module, builder, fma_fn, f32t, i32t, oscs, lops,
                                        noises, vds, qrt, &mut cache,
                                    ),
                                    None => f32t.const_float(0.0),
                                };
                                if let (Some(pp), Some(place)) = (pd_parts, place) {
                                    let (pf, args): (
                                        _,
                                        Vec<inkwell::values::BasicMetadataValueEnum<'ctx>>,
                                    ) = match sc {
                                        SigCtl::Thr(_) => {
                                            (pp.thr[k][1], vec![q.base.into(), x.into()])
                                        }
                                        _ => (
                                            pp.env[k][0],
                                            vec![q.base.into(), x.into(), place.into()],
                                        ),
                                    };
                                    builder.build_call(pf, &args, "").unwrap();
                                    continue;
                                }
                                (f, x)
                            }
                            // The player steps (memoised: once per sample); its kernel
                            // gets 1 when this sample's step reached the play's end.
                            SigCtl::TabDone(k) => {
                                let (sg, slot, npts) = &g.sig_tabpd[k];
                                eval_node(
                                    sg, module, builder, fma_fn, f32t, i32t, oscs, lops, noises,
                                    vds, qrt, &mut cache,
                                );
                                let x = super::eval::tabsig::tabplay_reached(
                                    builder,
                                    lops[*slot].ym_ptr,
                                    tabpd_ph0[k],
                                    *npts,
                                    &format!("tpd{}", k),
                                );
                                (q.tabpd_fns[k].1, x)
                            }
                            // A `bang~` reads no signal: its kernel ignores `x` and queues the clock at the tick's last
                            // sample.
                            SigCtl::Bang(k) => (q.bang_fns[k].1, f32t.const_float(0.0)),
                        };
                        // A `bang~` of a region runs once per run of its canvas: in a tick the region skipped, its kernel
                        // gets `ts` 1, which is no tick's last sample, so it queues nothing. The call stays here, at the
                        // region's place in Pd's DSP order, after the tick's units ran.
                        let ts = match sc {
                            SigCtl::Bang(k) => dl
                                .regions
                                .iter()
                                .find(|r| r.bangs.contains(&NodeId::from_untyped(q.bang_fns[k].0)))
                                .and_then(|r| super::unit::region::ran_this_tick(ctx, builder, r))
                                .map_or(ts, |ran| {
                                    builder
                                        .build_select(ran, ts, i32t.const_int(1, false), "qsc.bts")
                                        .unwrap()
                                        .into_int_value()
                                }),
                            _ => ts,
                        };
                        // An env~ or threshold~ inside a `switch~` canvas runs only while the canvas is on: Pd skips
                        // its perform while off, so an env~'s window sums and period count and a threshold~'s state
                        // and dead time freeze, and neither sets its clock.
                        let flag = match sc {
                            SigCtl::Env(k) => gate_flag(&g.sig_env[k], q.env_fns[k].0),
                            SigCtl::Thr(k) => gate_flag(&g.sig_qthr[k], q.thr_nodes[k]),
                            _ => None,
                        };
                        let fl = flag.map(|fl| {
                            eval_node(
                                fl, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds,
                                qrt, &mut cache,
                            )
                        });
                        let call = || {
                            builder
                                .build_call(f, &[q.base.into(), x.into(), ts.into()], "")
                                .unwrap();
                        };
                        match fl {
                            Some(fl) => gated_call(builder, f32t, fl, "qenv.sw", call),
                            None => call(),
                        }
                    }
                }
            }
        }
        // A cut tick: this segment's unit inputs, then the values a later segment reads, at the sample's place in the
        // tick (the loop counter).
        for (buf, sig) in g.unit_feeds {
            let v = eval_node(
                sig, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, &mut cache,
            );
            seg_vec_store(builder, f32t, dl.unit_in[*buf], i_w, v, "unit_in");
        }
        for (sig, tap) in g.tap_stores {
            let v = eval_node(
                sig, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, &mut cache,
            );
            seg_vec_store(builder, f32t, dl.taps[*tap], i_w, v, "tap");
        }
        // Delayed vars: evaluate each s~ input (memoised, once per sample) and
        // store it for the NEXT sample's read (hvcc's `__hv_varwrite_f`).
        for (i, input) in g.var_inputs.iter().enumerate() {
            let v = eval_node(
                input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt,
                &mut cache,
            );
            builder.build_store(var_ptrs[i], v).unwrap();
        }
        // Pd modes: store each block ring's writer input at ring[tick] (read 64 samples later), then advance
        // the tick.
        if let (true, Some(p), Some(t)) = (seg.last(), dl.blk_tick, blk_t) {
            for (i, input) in g.blk_inputs.iter().enumerate() {
                let v = eval_node(
                    input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt,
                    &mut cache,
                );
                // Pd's `sigsend_perform` (and `sigcatch_perform` on the one-throw buffer) store `PD_BIGORSMALL(f) ? 0 : f`.
                let big = pd_cfilt_bigorsmall(builder, i32t, v, &format!("srblk{}", i));
                let v = builder
                    .build_select(big, f32t.const_zero(), v, &format!("srblk{}_fl", i))
                    .unwrap()
                    .into_float_value();
                // SAFETY: tick is in 0..64 and every ring holds 64 words.
                let q = unsafe {
                    builder
                        .build_in_bounds_gep(f32t, dl.blk_bufs[i], &[t], &format!("srblk{}_wp", i))
                        .unwrap()
                };
                builder.build_store(q, v).unwrap();
            }
            let t1 = builder
                .build_int_add(t, i32t.const_int(1, false), "srblk_tick.n")
                .unwrap();
            let t2 = builder
                .build_and(t1, i32t.const_int(63, false), "srblk_tick.w")
                .unwrap();
            builder.build_store(p, t2).unwrap();
        }
        // vd~ mirror slot: buf[size] = due ? buf[0] : buf[size].
        for (k, (buf, size, due)) in mirror_due.iter().enumerate() {
            // SAFETY: index 0 and `size` (<= cap) are inside the cap + 1 words.
            let p0 = unsafe {
                builder.build_in_bounds_gep(
                    f32t,
                    *buf,
                    &[i32t.const_zero()],
                    &format!("vdm{}_p0", k),
                )
            }
            .unwrap();
            let pm = unsafe {
                builder.build_in_bounds_gep(f32t, *buf, &[*size], &format!("vdm{}_pm", k))
            }
            .unwrap();
            let v0 = builder
                .build_load(f32t, p0, &format!("vdm{}_v0", k))
                .unwrap()
                .into_float_value();
            let vm = builder
                .build_load(f32t, pm, &format!("vdm{}_vm", k))
                .unwrap()
                .into_float_value();
            let nv = builder
                .build_select(*due, v0, vm, &format!("vdm{}_nv", k))
                .unwrap()
                .into_float_value();
            builder.build_store(pm, nv).unwrap();
        }
        // Pd modes: each message-driven tabwrite~ last (eval/tabsig.rs `tabw_sample`).
        // A writer a `set` re-targets records into the selected candidate's slot only
        // (`tabw_sample_sel`); the command and input apply to that slot (Pd resolves the array at the `set`).
        for (i, tw) in g.tab_ws.iter().enumerate() {
            if tw.hv.is_some() {
                continue;
            }
            let x = eval_node(
                &tw.input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt,
                &mut cache,
            );
            // In the block loop the run header applied the command and the run's place in the tick gives the sample's
            // (the run never crosses a tick); the run's end commits a tick it ends (`tabw.end` below).
            let in_run = blk_low.filter(|_| tabw_run(tw));
            // `tabw_dup`'s idle copy: the input is stepped above, nothing is staged.
            if idle_copy && in_run.is_some() {
                continue;
            }
            let cmd = ctl
                .and_then(|cl| cl.queue.as_ref())
                .filter(|_| in_run.is_none())
                .and_then(|q| {
                    q.tabw_words
                        .iter()
                        .find(|(n, _)| *n == tw.node.untyped())
                        .map(|(_, w)| qwc(builder, q.base, *w, &format!("tabw{}_cmd", i)))
                });
            // A `tabwrite~` in a switched canvas (its input is the canvas's gate keyed by the box, `lower::switch`)
            // steps only while the gate's flag is on: Pd skips its perform while the canvas is off, so its phase holds
            // and it stages nothing (a tick end then commits no new write). In a nested canvas the flag is the
            // innermost gate's, on only while every canvas around it is (`switch::exit_flag`).
            let sw_next = match &tw.input {
                Signal::Gate(key, gs) if *key == node_key(tw.node.untyped()) => {
                    let fl = eval_node(
                        super::switch::exit_flag(gs, *key),
                        module,
                        builder,
                        fma_fn,
                        f32t,
                        i32t,
                        oscs,
                        lops,
                        noises,
                        vds,
                        qrt,
                        &mut cache,
                    );
                    let on = builder
                        .build_float_compare(
                            inkwell::FloatPredicate::UNE,
                            fl,
                            f32t.const_zero(),
                            &format!("tabw{}_sw_on", i),
                        )
                        .unwrap();
                    let llc = f32t.get_context();
                    let b_step = llc.append_basic_block(func, &format!("tabw{}.sw.step", i));
                    let b_next = llc.append_basic_block(func, &format!("tabw{}.sw.next", i));
                    builder
                        .build_conditional_branch(on, b_step, b_next)
                        .unwrap();
                    builder.position_at_end(b_step);
                    Some(b_next)
                }
                _ => None,
            };
            if tw.alts.is_empty() {
                let place = in_run.map(|low| {
                    let d = builder
                        .build_int_sub(i_cur, i_hdr, &format!("tabw{}_d", i))
                        .unwrap();
                    builder
                        .build_int_add(low, d, &format!("tabw{}_k", i))
                        .unwrap()
                });
                super::eval::tabsig::tabw_sample(
                    module,
                    builder,
                    func,
                    lops[tw.slot].ym_ptr,
                    tw.data.len() as u64,
                    lops[tw.slot].tabw_pts,
                    lops[tw.slot].pts_ptr,
                    x,
                    cmd,
                    place,
                    &format!("tabw{}", i),
                );
            } else {
                let sel = qrt
                    .expect("a re-targeted writer is lowered on the run-time queue")
                    .tabo_words
                    .iter()
                    .find(|(n, _)| *n == tw.node.untyped())
                    .map(|(_, w)| qwc(builder, qrt.unwrap().base, *w, &format!("tabw{}_sel", i)))
                    .expect("a re-targeted writer has a selector cell");
                let mut slots: Vec<(
                    inkwell::values::PointerValue<'ctx>,
                    u64,
                    u64,
                    Option<inkwell::values::PointerValue<'ctx>>,
                )> = vec![(
                    lops[tw.slot].ym_ptr,
                    tw.data.len() as u64,
                    lops[tw.slot].tabw_pts,
                    lops[tw.slot].pts_ptr,
                )];
                for a in &tw.alts {
                    slots.push((
                        lops[a.slot].ym_ptr,
                        a.data.len() as u64,
                        lops[a.slot].tabw_pts,
                        lops[a.slot].pts_ptr,
                    ));
                }
                super::eval::tabsig::tabw_sample_sel(
                    module,
                    builder,
                    func,
                    &slots,
                    sel,
                    x,
                    cmd,
                    &format!("tabw{}", i),
                );
            }
            if let Some(b_next) = sw_next {
                builder.build_unconditional_branch(b_next).unwrap();
                builder.position_at_end(b_next);
            }
        }
        // hvcc mode: each message-driven tabwrite~ whose readers run before it in hvcc's
        // signal order, after the sample's outputs: every input first (a reader in one is read before any of these
        // writes), then the writes (eval/tabsig.rs `hv_tabw_sample`).
        let mut hv_late: Vec<(usize, FloatValue<'ctx>)> = Vec::new();
        for (i, tw) in g.tab_ws.iter().enumerate() {
            if tw.hv == Some(false) {
                let x = eval_node(
                    &tw.input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt,
                    &mut cache,
                );
                hv_late.push((i, x));
            }
        }
        for (i, x) in hv_late {
            let tw = &g.tab_ws[i];
            let cmd = ctl.and_then(|cl| cl.queue.as_ref()).and_then(|q| {
                q.tabw_words
                    .iter()
                    .find(|(n, _)| *n == tw.node.untyped())
                    .map(|(_, w)| qwc(builder, q.base, *w, &format!("hvtabw{}_cmd", i)))
            });
            super::eval::tabsig::hv_tabw_sample(
                module,
                builder,
                func,
                lops[tw.slot].ym_ptr,
                tw.data.len() as u64,
                lops[tw.slot].tabw_pts,
                lops[tw.slot].pts_ptr,
                x,
                cmd,
                &format!("hvtabw{}", i),
            );
        }
        // The next sample's tick index, or its `fn` (`vd_slot`).
        match (seg.last(), dl.pd_tick, pd_tick_v, vd_slot) {
            (_, _, Some(PdTick::Down(f)), Some(s)) => {
                let f1 = builder
                    .build_int_sub(f, i32t.const_int(1, false), "pdvd_fn.n")
                    .unwrap();
                let f2 = builder
                    .build_and(f1, i32t.const_int(63, false), "pdvd_fn.w")
                    .unwrap();
                builder.build_store(s, f2).unwrap();
            }
            (true, Some(p), Some(PdTick::Index(t)), None) => {
                let t1 = builder
                    .build_int_add(t, i32t.const_int(1, false), "pdvd_tick.n")
                    .unwrap();
                let t2 = builder
                    .build_and(t1, i32t.const_int(63, false), "pdvd_tick.w")
                    .unwrap();
                builder.build_store(p, t2).unwrap();
            }
            _ => {}
        }
        // `ph_slots`: a slot whose object stepped the double keeps the next one; an unread seed goes.
        for (s, a) in &ph_slots {
            let seed = cache.remove(&pd_phase_run_key(*s));
            match cache.get(&pd_phase_run_next_key(*s)) {
                Some(next) => {
                    builder.build_store(*a, *next).unwrap();
                }
                None => {
                    if let Some(i) = seed.and_then(|v| v.as_instruction()) {
                        assert!(
                            i.get_first_use().is_none(),
                            "a carried phase read without its next value"
                        );
                        i.erase_from_basic_block();
                    }
                }
            }
        }
        builder.build_unconditional_branch(latch_bb).unwrap();
        copy_caches.push(cache);
        copy_counters.push(i_cur);
    }
    // `i.pick`: a run whose `hip~`s all have `coef < 1` to the `hip_dup` copies, an all-idle `line~` run to the line
    // copies, a recording run to the recording copies (`tabw_dup`); the tests in that order, each one's side a block
    // of its own when another test follows.
    if let Some(pick) = run_pick {
        // With the `hip~` or the line copies, each copy is entered from a block of its own (`i.run..`), by an
        // unconditional branch: the mid-end's full-tick split (`midend::split_tick_runs`) takes a run whose body has
        // one entry, its header's unconditional branch.
        let entries: Vec<Bb<'ctx>> = if hip_run.is_some() || ln_pick.is_some() {
            copies
                .iter()
                .map(|c| {
                    let nm = format!(
                        "i.run{}{}{}",
                        if c.idle { ".idle" } else { "" },
                        if c.hip { ".hip" } else { "" },
                        if c.ln { ".ln" } else { "" }
                    );
                    let e = ctx.append_basic_block(func, &nm);
                    builder.position_at_end(e);
                    builder.build_unconditional_branch(c.body).unwrap();
                    e
                })
                .collect()
        } else {
            copies.iter().map(|c| c.body).collect()
        };
        // (the test, the copy offset where it holds, where it does not, the two sides' block names).
        let mut tests: Vec<(IntValue<'ctx>, usize, usize, [&str; 2])> = Vec::new();
        if let Some((lt1, _)) = &hip_run {
            tests.push((*lt1, n_base, 0, ["i.pick.hip", "i.pick.test"]));
        }
        if let Some((ramps, first)) = ln_pick {
            tests.push((ramps, 0, first, ["i.pick.ramp", "i.pick.ln"]));
        }
        if let Some(rec) = tabw_rec {
            tests.push((rec, 0, 1, ["i.pick.rec", "i.pick.idle"]));
        }
        builder.position_at_end(pick);
        emit_run_pick(ctx, builder, func, &entries, 0, &tests);
    }
    // The memo's keys over the copies (the idle copy steps the same objects; a key only one copy holds is kept).
    let mut copy_caches = copy_caches.into_iter();
    let mut cache = copy_caches.next().expect("one body copy");
    for c in copy_caches {
        for (k, v) in c {
            cache.entry(k).or_insert(v);
        }
    }
    let i_cur = copy_counters[0];

    // The pd filters the body stepped in tick runs (`tr_on`), by slot.
    let mut tr_slots: Vec<usize> = cache
        .keys()
        .filter_map(|k| super::eval::pd_tick_run_slot(*k))
        .collect();
    tr_slots.sort_unstable();
    // The exact pd `osc~` slots the body stepped in tick runs, by slot.
    let mut tr_oscs: Vec<usize> = cache
        .keys()
        .filter_map(|k| super::eval::pd_tick_run_osc(*k))
        .collect();
    tr_oscs.sort_unstable();
    // The pd-mode `tabosc4~` slots the body stepped in tick runs, by slot, with their tables' point counts.
    let mut tr_tabos: Vec<(usize, u32)> = cache
        .iter()
        .filter_map(|(k, v)| super::eval::pd_tick_run_tabosc(*k, *v))
        .collect();
    tr_tabos.sort_unstable();
    let tabo_tick = |s: usize, nm: &str| {
        super::eval::tabsig::tabw_word(
            builder,
            i32t,
            lops[s].ym_ptr,
            i32t.const_int(super::eval::tabsig::TABOSC_TICK as u64, false),
            nm,
        )
    };
    // Each such `tabosc4~`'s run start, once its place in the tick (`pos`) is known: in a block loop the phase the
    // header's deliveries left for it first (`tabosc_apply`; a sample of the run then finds no pending phase).
    let tabo_starts = |pos: IntValue<'ctx>| {
        if tr_tabos.is_empty() {
            return;
        }
        let at0 = builder
            .build_int_compare(IntPredicate::EQ, pos, i32t.const_zero(), "tos.at0")
            .unwrap();
        for (k, (s, np)) in tr_tabos.iter().enumerate() {
            if let Some(q) = ctl.and_then(|c| c.queue.as_ref()) {
                let node = g.tab_ps.iter().find(|(_, sl)| sl == s).map(|(n, _)| *n);
                let w = node.and_then(|n| q.tabo_words.iter().find(|(m, _)| *m == n));
                if let Some((_, w)) = w {
                    let cp = qwc(builder, q.base, *w, &format!("tos{}_ph", k));
                    super::eval::tabsig::tabosc_apply(
                        module,
                        builder,
                        lops[*s].ym_ptr,
                        cp,
                        &format!("tos{}", k),
                    );
                }
            }
            super::eval::tabsig::tabosc_run_start(builder, i32t, lops[*s].ym_ptr, *np, at0);
        }
    };
    if let (Some(ts), Some(low)) = (tr_start, blk_low) {
        builder.position_at_end(ts);
        tabo_starts(low);
        builder
            .build_unconditional_branch(run_pick.unwrap_or(ibody))
            .unwrap();
    }
    // The `ph_slots` the body stepped in double, by slot, each with whether it is an exact `osc~` (one that also
    // stepped in the tick run) or a `phasor~`.
    let ph_used: Vec<(usize, PointerValue<'ctx>, bool)> = ph_slots
        .iter()
        .filter(|(s, _)| cache.contains_key(&pd_phase_run_next_key(*s)))
        .map(|(s, a)| (*s, *a, tr_oscs.contains(s)))
        .collect();
    if let Some(ps) = ph_start {
        builder.position_at_end(ps);
        for (s, a, osc) in &ph_used {
            let d = super::pd_phase_run_load(
                builder,
                i32t,
                oscs[*s].phase_ptr,
                *osc,
                &format!("ph{}.ld", s),
            );
            builder.build_store(*a, d).unwrap();
        }
        builder
            .build_unconditional_branch(tr_start.or(run_pick).unwrap_or(ibody))
            .unwrap();
    }
    if let Some(th) = tr_hdr {
        // No block loop: the run ends at the tick's end (the first filter's count, else the first osc~'s, else the
        // first tabosc4~'s, says where the run starts in it) or at the call's end, whichever comes first.
        builder.position_at_end(th);
        let first_count = match (tr_slots.first(), tr_oscs.first(), tr_tabos.first()) {
            (Some(&s0), _, _) => Some(
                super::eval::pd_tick_flush_cells(builder, i32t, &lops[s0])
                    .expect("a tick-run slot is a pd filter with a block-end flush")
                    .0,
            ),
            (None, Some(&o0), _) => Some(super::pd_osc_word(
                builder,
                i32t,
                oscs[o0].phase_ptr,
                3,
                "tr.oscnp",
            )),
            (None, None, Some(&(t0, _))) => Some(tabo_tick(t0, "tr.tabonp")),
            (None, None, None) => None,
        };
        if let Some(np) = first_count {
            let pos = builder
                .build_load(i32t, np, "tr.pos")
                .unwrap()
                .into_int_value();
            tabo_starts(pos);
            let rem = builder
                .build_int_sub(i32t.const_int(PD_BLOCK, false), pos, "tr.rem")
                .unwrap();
            let jb = builder.build_int_add(i_hdr, rem, "tr.jb").unwrap();
            let jlt = builder
                .build_int_compare(IntPredicate::ULT, jb, bs_loop, "tr.jlt")
                .unwrap();
            let jend = builder
                .build_select(jlt, jb, bs_loop, "tr.jend")
                .unwrap()
                .into_int_value();
            run_pos_end = Some((pos, jend));
        }
        builder
            .build_unconditional_branch(ph_start.or(run_pick).unwrap_or(ibody))
            .unwrap();
    }
    if tr_slots.is_empty() && tr_oscs.is_empty() && tr_tabos.is_empty() {
        run_pos_end = None;
    }

    builder.position_at_end(iinc);
    // `nuw`: the counter is below the loop's bound, an unsigned i32, so `i + 1` does not wrap (which also lets a 64-bit
    // target widen the counter to its i64 index).
    let i_next = builder
        .build_int_nuw_add(i_cur, i32t.const_int(1, false), "i.next")
        .unwrap();
    builder.build_store(i_slot, i_next).unwrap();
    // After a tick run: the run-end block, else the loop check.
    let run_end = run_pos_end.map(|_| ctx.append_basic_block(func, "tr.end"));
    let mut after = run_end.unwrap_or(icheck);
    // The run's end of each `ph_used` slot: its words from the run's last double phase, before the tick-run end
    // rounds an `osc~`'s phase.
    if !ph_used.is_empty() {
        let bt = ctx.append_basic_block(func, "ph.end");
        let next = after;
        after = bt;
        let cur = builder.get_insert_block().expect("a block");
        builder.position_at_end(bt);
        for (s, a, osc) in &ph_used {
            let d = builder
                .build_load(ctx.f64_type(), *a, &format!("ph{}.e", s))
                .unwrap()
                .into_float_value();
            super::pd_phase_run_store(
                builder,
                i32t,
                oscs[*s].phase_ptr,
                d,
                *osc,
                &format!("ph{}.st", s),
            );
        }
        builder.build_unconditional_branch(next).unwrap();
        builder.position_at_end(cur);
    }
    // The block loop's run end: each pd-mode `tabwrite~` the run stepped (`tabw_run`) commits the writes it staged
    // over a tick when the run ends that tick, then on to the tick-run end or the loop check.
    let tabw_ends: Vec<(usize, &super::eval::TabW)> = g
        .tab_ws
        .iter()
        .enumerate()
        .filter(|(_, tw)| blk_low.is_some() && tabw_run(tw))
        .collect();
    if let (false, Some(low), Some(jend)) = (tabw_ends.is_empty(), blk_low, blk_jend) {
        let bt = ctx.append_basic_block(func, "tabw.end");
        let next = after;
        after = bt;
        let cur = builder.get_insert_block().expect("a block");
        builder.position_at_end(bt);
        let len = builder.build_int_sub(jend, i_hdr, "tabw.len").unwrap();
        let pend = builder.build_int_add(low, len, "tabw.pend").unwrap();
        let tend = builder
            .build_int_compare(
                IntPredicate::EQ,
                pend,
                i32t.const_int(PD_BLOCK, false),
                "tabw.tend",
            )
            .unwrap();
        for (i, tw) in tabw_ends {
            // `tabw_dup`: only a tick a recording run marked commits.
            let commit = if tabw_dup {
                super::eval::tabsig::tabw_run_commit
            } else {
                super::eval::tabsig::tabw_commit
            };
            commit(
                module,
                builder,
                func,
                lops[tw.slot].ym_ptr,
                lops[tw.slot].tabw_pts,
                lops[tw.slot].pts_ptr,
                tend,
                &format!("tabw{}", i),
            );
        }
        builder.build_unconditional_branch(next).unwrap();
        builder.position_at_end(cur);
    }
    // The block loop's run end of each pd-mode `line~` stepped in runs (`ln_run`): its tick end when the run ends a
    // tick, and its cells take the run's last values.
    let ln_ends: Vec<&LnRun<'ctx>> = h_qlr.iter().chain(h_klr.iter().flatten()).collect();
    if let (false, Some(low), Some(jend)) = (ln_ends.is_empty(), blk_low, blk_jend) {
        let bt = ctx.append_basic_block(func, "pdln.end");
        let next = after;
        after = bt;
        let cur = builder.get_insert_block().expect("a block");
        builder.position_at_end(bt);
        let len = builder.build_int_sub(jend, i_hdr, "pdln.len").unwrap();
        let pend = builder.build_int_add(low, len, "pdln.pend").unwrap();
        let tend = builder
            .build_int_compare(
                IntPredicate::EQ,
                pend,
                i32t.const_int(PD_BLOCK, false),
                "pdln.tend",
            )
            .unwrap();
        for (k, (c, r)) in ln_ends.into_iter().enumerate() {
            emit_pd_line_run_end(
                ctx,
                builder,
                func,
                f32t,
                i32t,
                tend,
                *c,
                r,
                &format!("pdln{}e", k),
            );
        }
        builder.build_unconditional_branch(next).unwrap();
        builder.position_at_end(cur);
    }
    // The block loop's run end for the split pd env~ / threshold~ / snapshot~ (`pd_parts`): after a run that ends a
    // tick, each snapshot~ stores the run's last input, then each env~'s window sum and threshold~'s clock in the
    // per-sample call order (`pd_sigctl_order`), as their per-sample kernels do after the tick's last sample.
    let sc_ends: Vec<SigCtl> = if sc_split {
        g.pd_sigctl_order.to_vec()
    } else {
        Vec::new()
    };
    if let (Some(pp), Some(q), Some(low), Some(jend)) = (pd_parts, qrt, blk_low, blk_jend) {
        if !snap_last.is_empty() || !sc_ends.is_empty() {
            let be = ctx.append_basic_block(func, "sc.end");
            let bt = ctx.append_basic_block(func, "sc.tick");
            let next = after;
            after = be;
            let cur = builder.get_insert_block().expect("a block");
            builder.position_at_end(be);
            let len = builder.build_int_sub(jend, i_hdr, "sc.len").unwrap();
            let pend = builder.build_int_add(low, len, "sc.pend").unwrap();
            let tend = builder
                .build_int_compare(
                    IntPredicate::EQ,
                    pend,
                    i32t.const_int(PD_BLOCK, false),
                    "sc.tend",
                )
                .unwrap();
            builder.build_conditional_branch(tend, bt, next).unwrap();
            builder.position_at_end(bt);
            for (k, slot) in &snap_last {
                let x = builder
                    .build_load(f32t, *slot, &format!("qsnap{}.x", k))
                    .unwrap();
                let f = pp.snap[*k].expect("a split snapshot~ has its end kernel");
                builder
                    .build_call(f, &[q.base.into(), x.into()], "")
                    .unwrap();
            }
            for sc in &sc_ends {
                let f = match sc {
                    SigCtl::Env(k) => pp.env[*k][1],
                    SigCtl::Thr(k) => pp.thr[*k][2],
                    _ => unreachable!("`sc_split` holds only env~ and threshold~"),
                };
                builder.build_call(f, &[q.base.into()], "").unwrap();
            }
            builder.build_unconditional_branch(next).unwrap();
            builder.position_at_end(cur);
        }
    }
    if let Some(js) = jend_slot {
        // The inner loop runs to the block's end, then back to the header.
        let jend = builder
            .build_load(i32t, js, "blk.jend.l")
            .unwrap()
            .into_int_value();
        let more = builder
            .build_int_compare(IntPredicate::ULT, i_next, jend, "blk.more")
            .unwrap();
        builder
            .build_conditional_branch(more, copies[0].body, after)
            .unwrap();
    } else if let Some((_, jend)) = run_pos_end {
        let more = builder
            .build_int_compare(IntPredicate::ULT, i_next, jend, "tr.more")
            .unwrap();
        builder
            .build_conditional_branch(more, ibody, after)
            .unwrap();
    } else {
        builder.build_unconditional_branch(icheck).unwrap();
    }
    // Every other copy loops on its own latch to the same run end (or, with no runs, to the loop check).
    for (c, &ic) in copies.iter().zip(copy_counters.iter()).skip(1) {
        let (body_bb, latch_bb) = (c.body, c.latch);
        builder.position_at_end(latch_bb);
        let i_next = builder
            .build_int_nuw_add(ic, i32t.const_int(1, false), "i.next")
            .unwrap();
        builder.build_store(i_slot, i_next).unwrap();
        let jend = match (jend_slot, run_pos_end) {
            (Some(js), _) => Some(
                builder
                    .build_load(i32t, js, "blk.jend.l")
                    .unwrap()
                    .into_int_value(),
            ),
            (None, Some((_, jend))) => Some(jend),
            (None, None) => None,
        };
        match jend {
            Some(jend) => {
                let nm = if jend_slot.is_some() {
                    "blk.more"
                } else {
                    "tr.more"
                };
                let more = builder
                    .build_int_compare(IntPredicate::ULT, i_next, jend, nm)
                    .unwrap();
                builder
                    .build_conditional_branch(more, body_bb, after)
                    .unwrap();
            }
            None => {
                builder.build_unconditional_branch(icheck).unwrap();
            }
        }
    }
    if let (Some(bend), Some((pos, jend))) = (run_end, run_pos_end) {
        emit_tick_run_end(
            ctx, builder, func, lops, &tr_slots, oscs, &tr_oscs, &tr_tabos, pos, i_hdr, jend, bend,
            icheck,
        );
    }

    builder.position_at_end(iend);
    // `vd_slot`: the cell takes the next sample's tick index back, `63 - fn`.
    if let (Some(s), Some(p)) = (vd_slot, dl.pd_tick) {
        let f = builder
            .build_load(i32t, s, "pdvd_fn.e")
            .unwrap()
            .into_int_value();
        let t = builder
            .build_int_sub(i32t.const_int(63, false), f, "pdvd_tick.e")
            .unwrap();
        builder.build_store(p, t).unwrap();
    }
}

/// The end of a tick run (`emit_block_loop`, `eval::PD_TICK_RUN_KEY`) at `bend`: the run held the samples
/// `i_hdr..jend` from the place `pos` in the tick. Each stepped pd filter's block count advances by the run's length
/// (0 at the tick's end), and when the run ends the tick each of its state words is stored as 0 if `PD_BIGORSMALL`
/// (m_pd.h:940-945), as Pd's perform routines flush after their block's last sample. Each stepped exact pd `osc~`
/// (`osc_slots`) keeps its block count the same way and, when the run ends the tick, takes Pd's block-end rounding of
/// its phase (`kernels::pd_osc_tick_round`). Each stepped pd-mode `tabosc4~` (`tabo_slots`: its slot and its
/// table's point count) keeps its tick index the same way and, when the run ends the tick, renormalises its phase
/// (`tabsig::tabosc_run_end`). Then on to `next`.
#[allow(clippy::too_many_arguments)]
fn emit_tick_run_end<'ctx>(
    ctx: &'ctx Context,
    builder: &Builder<'ctx>,
    func: FunctionValue<'ctx>,
    lops: &[FilterInstance<'ctx>],
    slots: &[usize],
    oscs: &[OscInstance<'ctx>],
    osc_slots: &[usize],
    tabo_slots: &[(usize, u32)],
    pos: IntValue<'ctx>,
    i_hdr: IntValue<'ctx>,
    jend: IntValue<'ctx>,
    bend: inkwell::basic_block::BasicBlock<'ctx>,
    next: inkwell::basic_block::BasicBlock<'ctx>,
) {
    let f32t = ctx.f32_type();
    let i32t = ctx.i32_type();
    builder.position_at_end(bend);
    let len = builder.build_int_sub(jend, i_hdr, "tr.len").unwrap();
    let pend = builder.build_int_add(pos, len, "tr.pend").unwrap();
    let tend = builder
        .build_int_compare(
            IntPredicate::EQ,
            pend,
            i32t.const_int(PD_BLOCK, false),
            "tr.tend",
        )
        .unwrap();
    let n2 = builder
        .build_select(tend, i32t.const_zero(), pend, "tr.n")
        .unwrap()
        .into_int_value();
    let cells: Vec<_> = slots
        .iter()
        .map(|s| {
            super::eval::pd_tick_flush_cells(builder, i32t, &lops[*s])
                .expect("a tick-run slot is a pd filter with a block-end flush")
        })
        .collect();
    for (np, _) in &cells {
        builder.build_store(*np, n2).unwrap();
    }
    for s in osc_slots {
        let np = super::pd_osc_word(builder, i32t, oscs[*s].phase_ptr, 3, "tr.oscnp");
        builder.build_store(np, n2).unwrap();
    }
    for (s, _) in tabo_slots {
        let tp = super::eval::tabsig::tabw_word(
            builder,
            i32t,
            lops[*s].ym_ptr,
            i32t.const_int(super::eval::tabsig::TABOSC_TICK as u64, false),
            "tr.tabonp",
        );
        builder.build_store(tp, n2).unwrap();
    }
    let bfl = ctx.append_basic_block(func, "tr.flush");
    builder.build_conditional_branch(tend, bfl, next).unwrap();
    builder.position_at_end(bfl);
    for (_, words) in &cells {
        for w in words {
            let v = builder
                .build_load(f32t, *w, "tr.v")
                .unwrap()
                .into_float_value();
            let big = super::eval::pd_cfilt_bigorsmall(builder, i32t, v, "tr");
            let st = builder
                .build_select(big, f32t.const_zero(), v, "tr.st")
                .unwrap();
            builder.build_store(*w, st).unwrap();
        }
    }
    for s in osc_slots {
        super::pd_osc_tick_round(builder, i32t, oscs[*s].phase_ptr);
    }
    for (s, np) in tabo_slots {
        super::eval::tabsig::tabosc_run_end(builder, i32t, lops[*s].ym_ptr, *np);
    }
    builder.build_unconditional_branch(next).unwrap();
}

/// The static schedule's dispatches due at `now_v` (`emit_block_loop` also calls it from its block header).
fn emit_static_dispatch<'ctx>(
    ctx: &'ctx Context,
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    func: FunctionValue<'ctx>,
    cl: &CtlRt<'ctx>,
    oscs: &[OscInstance<'ctx>],
    now_v: IntValue<'ctx>,
) {
    let f32t = ctx.f32_type();
    let i32t = ctx.i32_type();
    let bcheck = ctx.append_basic_block(func, "ev.check");
    let bts = ctx.append_basic_block(func, "ev.ts");
    let bgo = ctx.append_basic_block(func, "ev.go");
    let bdone = ctx.append_basic_block(func, "ev.done");
    let nd = i32t.const_int(cl.ndisp as u64, false);
    // -fcompat=libpd (docs/DESIGN-pd-ticks.md section 3 item 1): Pd's
    // sched_tick (m_sched.c:365-390). At a tick start (`now & 63 == 0`) A += TPT, then every pending
    // dispatch with Pd time s < A runs, in table order; at every other sample nothing is delivered.
    let pd_a = if let Some(pdr) = cl.pd {
        let btick = ctx.append_basic_block(func, "pd.tick");
        let lo = builder
            .build_and(now_v, i32t.const_int(63, false), "pd.lo")
            .unwrap();
        let at = builder
            .build_int_compare(IntPredicate::EQ, lo, i32t.const_zero(), "pd.at")
            .unwrap();
        builder.build_conditional_branch(at, btick, bdone).unwrap();
        builder.position_at_end(btick);
        let a = load_f64(builder, pdr.a, "pd.a");
        let tpt = load_f64(builder, pdr.tpt, "pd.tpt");
        let a1 = builder.build_float_add(a, tpt, "pd.a1").unwrap();
        store_f64(builder, pdr.a, a1);
        Some(a1)
    } else {
        None
    };
    builder.build_unconditional_branch(bcheck).unwrap();
    builder.position_at_end(bcheck);
    let e = builder
        .build_load(i32t, cl.ev, "ev.cur")
        .unwrap()
        .into_int_value();
    let lt = builder
        .build_int_compare(IntPredicate::ULT, e, nd, "ev.lt")
        .unwrap();
    builder.build_conditional_branch(lt, bts, bdone).unwrap();
    builder.position_at_end(bts);
    let due = if let Some(a1) = pd_a {
        let f64t = ctx.f64_type();
        // SAFETY: 0 <= e < ndisp (checked in ev.check), inside the constant table.
        let sp = unsafe { builder.build_in_bounds_gep(f64t, cl.sts, &[e], "pd.sp") }.unwrap();
        let sv = builder
            .build_load(f64t, sp, "pd.s")
            .unwrap()
            .into_float_value();
        builder
            .build_float_compare(inkwell::FloatPredicate::OLT, sv, a1, "pd.due")
            .unwrap()
    } else {
        let tsp = ctl_elem(builder, cl.sts, e, "ev.tsp");
        let tsv = builder
            .build_load(i32t, tsp, "ev.tsv")
            .unwrap()
            .into_int_value();
        builder
            .build_int_compare(IntPredicate::ULE, tsv, now_v, "ev.due")
            .unwrap()
    };
    builder.build_conditional_branch(due, bgo, bdone).unwrap();
    builder.position_at_end(bgo);
    let op = ctl_elem(builder, cl.ord, e, "ev.op");
    let d = builder
        .build_load(i32t, op, "ev.d")
        .unwrap()
        .into_int_value();
    let e1 = builder
        .build_int_add(e, i32t.const_int(1, false), "ev.next")
        .unwrap();
    builder.build_store(cl.ev, e1).unwrap();
    // One case per dispatch outside a group; a grouped dispatch takes the default, which routes it to its group's
    // case by the compile-time tables (its group, its row).
    let cases: Vec<_> = (0..cl.ndisp)
        .filter(|k| !cl.groups.as_ref().is_some_and(|gs| gs.grouped(*k)))
        .map(|k| {
            (
                k,
                i32t.const_int(k as u64, false),
                ctx.append_basic_block(func, &format!("ev.d{}", k)),
            )
        })
        .collect();
    let dflt = match cl.groups {
        None => bcheck,
        Some(_) => ctx.append_basic_block(func, "ev.grp"),
    };
    let sw: Vec<_> = cases.iter().map(|(_, v, bb)| (*v, *bb)).collect();
    builder.build_switch(d, dflt, &sw).unwrap();
    if let Some(gs) = &cl.groups {
        builder.position_at_end(dflt);
        let gp = ctl_elem(builder, gs.of, d, "ev.grp.op");
        let g1 = builder
            .build_load(i32t, gp, "ev.grp.of")
            .unwrap()
            .into_int_value();
        let rp = ctl_elem(builder, gs.row, d, "ev.grp.rp");
        let j = builder
            .build_load(i32t, rp, "ev.grp.row")
            .unwrap()
            .into_int_value();
        let gcases: Vec<_> = (0..gs.groups.len())
            .map(|gi| {
                (
                    i32t.const_int(gi as u64 + 1, false),
                    ctx.append_basic_block(func, &format!("ev.g{}", gi)),
                )
            })
            .collect();
        builder.build_switch(g1, bcheck, &gcases).unwrap();
        for (g, (_, bb)) in gs.groups.iter().zip(&gcases) {
            builder.position_at_end(*bb);
            super::emit_group_ops(module, builder, f32t, i32t, g, j, cl, oscs);
            builder.build_unconditional_branch(bcheck).unwrap();
        }
    }
    for (k, _, bb) in &cases {
        let k = *k;
        builder.position_at_end(*bb);
        // A dispatch that prints (libpd / pdlang mode) reports the sample init computed for it.
        let ts = cl.disp_pts[k].map(|p| {
            builder
                .build_load(i32t, p, &format!("ev.d{}.pts", k))
                .unwrap()
                .into_int_value()
        });
        emit_rt_ops(builder, f32t, i32t, &cl.disp_ops[k], cl, oscs, ts);
        builder.build_unconditional_branch(bcheck).unwrap();
    }
    builder.position_at_end(bdone);
}

/// When `cond`, print the `threshold~` bang held from the previous
/// process() call's last sample (`pend` = outlet + 1) to each print of its outlet, stamped with the sample it was
/// computed at (`pts`), and clear it. hvcc sends it before the first sample of the next call; a bang held at the
/// end of the last call is never printed (no later call), as in hvcc.
fn emit_thr_flush<'ctx>(
    ctx: &'ctx Context,
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    func: FunctionValue<'ctx>,
    t: &TimedRt<'ctx>,
    th: &ThrRt<'ctx>,
    cond: IntValue<'ctx>,
) {
    let i32t = ctx.i32_type();
    let bgo = ctx.append_basic_block(func, "thrf.go");
    let bdone = ctx.append_basic_block(func, "thrf.done");
    builder.build_conditional_branch(cond, bgo, bdone).unwrap();
    builder.position_at_end(bgo);
    let p = builder
        .build_load(i32t, th.pend, "thrf.p")
        .unwrap()
        .into_int_value();
    let ts = builder
        .build_load(i32t, th.pts, "thrf.ts")
        .unwrap()
        .into_int_value();
    builder.build_store(th.pend, i32t.const_zero()).unwrap();
    let cases: Vec<_> = (0..2usize)
        .filter(|k| !th.outs[*k].is_empty())
        .map(|k| {
            (
                k,
                i32t.const_int(k as u64 + 1, false),
                ctx.append_basic_block(func, &format!("thrf.o{}", k)),
            )
        })
        .collect();
    let sw: Vec<_> = cases.iter().map(|(_, v, b)| (*v, *b)).collect();
    builder.build_switch(p, bdone, &sw).unwrap();
    for (k, _, bb) in &cases {
        builder.position_at_end(*bb);
        for lab in &th.outs[*k] {
            let (f, lp, arr, n) =
                print_call_args(module, lab, &[pdlang_control::control::MAtom::Bang]);
            builder
                .build_call(
                    f,
                    &[
                        t.print_ctx.into(),
                        lp.into(),
                        ts.into(),
                        arr.into(),
                        i32t.const_int(n as u64, false).into(),
                    ],
                    "",
                )
                .unwrap();
        }
        builder.build_unconditional_branch(bdone).unwrap();
    }
    builder.position_at_end(bdone);
}

/// docs/DESIGN-memory.md 3.1: an estimate of each block's 4-byte accesses per sample (reads + writes), by
/// creation-order block index, used to order the block table (`StateAlloc::finish`). The hot block (block 0)
/// is its cell count; a MESSAGE / INIT block is 0. Every other block holds one slot, classified by its name:
/// a delay ring by the reads and writes of its table (a vd~ read counts four, its interpolation), a written
/// table's points and a large fexpr~ ring by a fixed per-sample estimate (a reader per sample), a run-time table's
/// points (`mtab_<name>`) by one reader per sample when a signal reader reads it (`mtab_read`), else 0 (CONTROL:
/// touched per message only), and a block its maker describes (`StateAlloc::alloc_own_block`, the externals runtime's
/// state) by the estimate it gave. `per_sample` is an estimate to rank blocks, never a contract (3.1).
fn block_per_sample(st: &StateAlloc<'_>, dl: &DelayRt<'_>, mtab_read: &[String]) -> Vec<u32> {
    let n = st.blocks();
    let mut ps = vec![0u32; n];
    // The hot block's per_sample is its cell count (its 4-byte words).
    let slots = st.slots.borrow();
    ps[0] = slots
        .iter()
        .filter(|s| s.block == 0)
        .map(|s| s.words as u32)
        .sum();
    for s in slots.iter().filter(|s| s.block != 0) {
        let name = &s.name;
        let est = if let Some(b) = st.own_block(s.block) {
            // A block its maker describes (the externals runtime's state): its own estimate.
            b.per_sample
        } else if let Some(t) = name.strip_prefix(MTAB_SLOT) {
            // A run-time table's points: a signal reader reads them every sample, else only the queue does.
            mtab_read.iter().any(|r| r == t) as u32
        } else if let Some(i) = name
            .strip_prefix("del")
            .and_then(|r| r.strip_suffix("_buf"))
            .and_then(|r| r.parse::<usize>().ok())
        {
            // A delay ring: 1 write per sample if it is written, plus each reader (a vd~ read counts 4).
            let writes = dl.inputs.get(i).map(|x| x.is_some() as u32).unwrap_or(1);
            let reads: u32 = dl.readers.iter().filter(|r| r.1 == i).count() as u32;
            let vreads: u32 = dl.vds.iter().filter(|&&t| t == i).count() as u32 * 4;
            (writes + reads + vreads).max(1)
        } else if name.ends_with("_pts") {
            // A written table's points: one write per sample while recording plus a reader per sample.
            2
        } else if name.starts_with("pdfexpr") {
            // An fexpr~ ring of 1 KB or more: read every sample by its taps.
            4
        } else {
            // A large hvcc-mode control table (`tabT_buf`): written by init only (INIT, dropped in B7).
            0
        };
        ps[s.block] = est;
    }
    ps
}

/// docs/DESIGN-memory.md 3.1: emit `int32_t pdlang_block_info(int32_t index, pdlang_block_info_t *info)`, the
/// block table in exposed order (block 0 hot). The struct is `{const char *name; uint32_t size; uint32_t
/// align; int32_t access; uint32_t per_sample; uint32_t offset}`. Form as `pdlang_param_info`: a NULL `info`
/// returns the count, an index out of range leaves `info` untouched, the strings are module constants, the
/// return value is the block count. `align` is 16 (CTX_ALIGN); `access` is CONTROL (1) for a run-time table no
/// signal reader reads, else SAMPLE (0) (hot, delay, table, fexpr; a large hvcc-mode control table is written by
/// init only, `per_sample` 0); a block its maker describes (`StateAlloc::alloc_own_block`) has the name and access
/// its maker gave.
fn emit_block_info<'ctx>(
    ctx: &'ctx Context,
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    st: &StateAlloc<'ctx>,
    _dl: &DelayRt<'ctx>,
    per_sample: &[u32],
) {
    let i32t = ctx.i32_type();
    let u32t = ctx.i32_type();
    let ptrt = ctx.ptr_type(AddressSpace::default());
    let sty = ctx.struct_type(
        &[
            ptrt.into(),
            u32t.into(),
            u32t.into(),
            i32t.into(),
            u32t.into(),
            u32t.into(),
        ],
        false,
    );
    let fty = i32t.fn_type(&[i32t.into(), ptrt.into()], false);
    let f = module.add_function(
        &crate::compile::entry_sym("pdlang_block_info"),
        fty,
        Some(Linkage::External),
    );
    let idx = f.get_nth_param(0).unwrap().into_int_value();
    let info = f.get_nth_param(1).unwrap().into_pointer_value();
    let order = st.exposed_order();
    let lay = st.block_layout();
    let slots = st.slots.borrow();
    let count = i32t.const_int(order.len() as u64, false);
    let entry = ctx.append_basic_block(f, "entry");
    let bnull = ctx.append_basic_block(f, "null");
    let bfill = ctx.append_basic_block(f, "fill");
    builder.position_at_end(entry);
    let isnull = builder.build_is_null(info, "isnull").unwrap();
    builder
        .build_conditional_branch(isnull, bnull, bfill)
        .unwrap();
    builder.position_at_end(bnull);
    builder.build_return(Some(&count)).unwrap();
    builder.position_at_end(bfill);
    let bdef = ctx.append_basic_block(f, "invalid");
    let cases: Vec<_> = (0..order.len())
        .map(|i| {
            (
                i32t.const_int(i as u64, false),
                ctx.append_basic_block(f, "b"),
            )
        })
        .collect();
    builder.build_switch(idx, bdef, &cases).unwrap();
    // The tool-facing name of block `internal` (one slot per non-hot block): its kind then its slot name.
    let name_of = |internal: usize| -> String {
        if internal == 0 {
            return "hot".to_string();
        }
        let nm = &slots
            .iter()
            .find(|s| s.block == internal)
            .expect("block has a slot")
            .name;
        if let Some(b) = st.own_block(internal) {
            return b.label;
        }
        let kind = if let Some(t) = nm.strip_prefix(MTAB_SLOT) {
            return format!("table {}", t);
        } else if nm.starts_with("del") && nm.ends_with("_buf") {
            "delwrite~"
        } else if nm.ends_with("_pts") {
            "tabwrite~"
        } else if nm.starts_with("pdfexpr") {
            "fexpr~"
        } else {
            "table (init)"
        };
        format!("{} {}", kind, nm)
    };
    let store = |exp: usize, internal: usize| {
        let (off, size) = lay[internal];
        let nm = name_of(internal);
        // A run-time table no signal reader reads is touched per message only (CONTROL); every other block is
        // SAMPLE (a large hvcc-mode init-only table too, `per_sample` 0).
        let control = st.own_block(internal).is_some_and(|b| b.control)
            || (internal != 0
                && per_sample[internal] == 0
                && slots
                    .iter()
                    .any(|s| s.block == internal && s.name.starts_with(MTAB_SLOT)));
        let name_g = builder
            .build_global_string_ptr(&nm, &format!("bi.{}.name", exp))
            .unwrap()
            .as_pointer_value();
        let fields: [inkwell::values::BasicValueEnum; 6] = [
            name_g.into(),
            u32t.const_int(size, false).into(),
            u32t.const_int(16, false).into(),
            i32t.const_int(control as u64, false).into(), // PDLANG_ACCESS_SAMPLE 0, PDLANG_ACCESS_CONTROL 1
            u32t.const_int(per_sample[internal] as u64, false).into(),
            u32t.const_int(off, false).into(),
        ];
        for (k, x) in fields.iter().enumerate() {
            let p = builder
                .build_struct_gep(sty, info, k as u32, "bi.f")
                .unwrap();
            builder.build_store(p, *x).unwrap();
        }
        builder.build_return(Some(&count)).unwrap();
    };
    for (exp, (_, bb)) in cases.iter().enumerate() {
        builder.position_at_end(*bb);
        store(exp, order[exp]);
    }
    // Out of range: leave `info` untouched, return the count.
    builder.position_at_end(bdef);
    builder.build_return(Some(&count)).unwrap();
}

/// Ctx ABI tail. The builder is at the end of `pdlang_init`,
/// after every state cell was allocated in ctx and initialised. This:
/// 1. stores every k-rate init constant (osc~/phasor~ inc; lop~ k, b; hip~ b, g;
///    bp~ b0, a1, a2) into its own ctx slot — the VALUES computed by the
///    unchanged init sequence above, so no arithmetic changes — and returns; the
///    layout is then final (`StateAlloc::finish` gives each non-hot block its offset);
/// 2. emits `void pdlang_process(void* ctx, float* const* out, i32 n)` (or
///    `pdlang_process_in` with an input pointer array): loads the channel pointers
///    and re-derives every slot pointer from its own `ctx` param, loads the constants once, then runs
///    the SAME per-sample body (`emit_block_loop`, block_base = 0, bs = n);
/// 3. emits `i32 pdlang_ctx_size(void)` returning the end of the last ctx block (16-byte units).
#[allow(clippy::too_many_arguments)]
pub(super) fn emit_ctx_process<'ctx>(
    ctx: &'ctx Context,
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    st: &StateAlloc<'ctx>,
    fma_fn: FunctionValue<'ctx>,
    oscs: &[OscInstance<'ctx>],
    lops: &[FilterInstance<'ctx>],
    noises: &[PointerValue<'ctx>],
    var_ptrs: &[PointerValue<'ctx>],
    dl: &DelayRt<'ctx>,
    ctl: Option<&CtlRt<'ctx>>,
    max_sr: u32,
    g: &SampleGraph,
) {
    let f32t = ctx.f32_type();
    let i32t = ctx.i32_type();
    let i64t = ctx.i64_type();
    let f32ptr = ctx.ptr_type(AddressSpace::default());
    let i8ptr = ctx.ptr_type(AddressSpace::default());
    let voidt = ctx.void_type();
    // The staged-write accesses other functions recorded: only the process function's are scoped.
    super::eval::tabsig::take_staged();

    // 1. k-rate constants -> ctx slots (in pdlang_init).
    let store_const = |v: inkwell::values::BasicValueEnum<'ctx>, name: &str| -> usize {
        let p = st.alloc(builder, v.get_type(), name);
        builder.build_store(p, v).unwrap();
        st.index_of(p)
    };
    let inc_slots: Vec<usize> = oscs
        .iter()
        .enumerate()
        .map(|(i, o)| store_const(o.inc.into(), &format!("osc{}_inc", i)))
        .collect();
    // Per filter: (k?, b, g?, (b0, a2)?) slot indices; for bp~ `b` is a1.
    type FiltSlots = (
        Option<usize>,
        Option<usize>,
        Option<usize>,
        Option<(usize, usize)>,
    );
    let filt_slots: Vec<FiltSlots> = lops
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let k = f.k.map(|k| store_const(k.into(), &format!("filt{}_k", i)));
            let pdbp = f.kind == FilterKind::PdBp;
            let b = if f.kind.is_composite() || pdbp {
                Some(store_const(f.b.into(), &format!("filt{}_b", i)))
            } else {
                None
            };
            let gg = f.g.map(|v| store_const(v.into(), &format!("filt{}_g", i)));
            // bp~'s sr-derived b0/a2 (Pd's bp~: gain / coef2) go to ctx slots; biquad~'s are
            // compile-time constants and stay literals in pdlang_process.
            let bq =
                f.bq.as_ref()
                    .filter(|_| f.kind == FilterKind::Bp || pdbp)
                    .map(|q| {
                        (
                            store_const(q.b0.into(), &format!("filt{}_b0", i)),
                            store_const(q.a2.into(), &format!("filt{}_a2", i)),
                        )
                    });
            (k, b, gg, bq)
        })
        .collect();
    // Delay tables: the runtime `size` is a k-rate constant.
    let size_slots: Vec<usize> = dl
        .tables
        .iter()
        .enumerate()
        .map(|(i, t)| store_const(t.2.into(), &format!("del{}_size", i)))
        .collect();
    // vd~: s1k once, then (SZ, SZ - 1) per table a vd~ reads.
    let s1k_slot: Option<usize> = dl.s1k.map(|v| store_const(v.into(), "vd_s1k"));
    // A pd-mode vd~'s `x_sr` and per-table limit.
    let pd_srv_slot: Option<usize> = dl.pd_srv.map(|v| store_const(v.into(), "pdvd_srv"));
    let pd_lim_slots: Vec<Option<usize>> = dl
        .pd_lim
        .iter()
        .enumerate()
        .map(|(i, v)| v.map(|v| store_const(v.into(), &format!("del{}_pdlim", i))))
        .collect();
    let vt_slots: Vec<Option<(usize, usize)>> = dl
        .vt
        .iter()
        .enumerate()
        .map(|(i, v)| {
            v.map(|(_, sz, szm1)| {
                (
                    store_const(sz.into(), &format!("del{}_szf", i)),
                    store_const(szm1.into(), &format!("del{}_szm1", i)),
                )
            })
        })
        .collect();
    // signal-rate phasor~ f2sc (one value) and the control schedule's
    // sr-dependent constants. Emitted ONLY when present (additive layout).
    let f2sc_slot: Option<usize> = oscs
        .iter()
        .filter(|o| !o.pd)
        .find_map(|o| o.f2sc)
        .map(|v| store_const(v.into(), "phs_f2sc"));
    // A pd-mode signal-rate phasor~'s scale (only under -fcompat=libpd).
    let f2sc_pd_slot: Option<usize> = oscs
        .iter()
        .filter(|o| o.pd)
        .find_map(|o| o.f2sc)
        .map(|v| store_const(v.into(), "pdphs_conv32"));
    let ctl_k_slots: Vec<usize> = ctl
        .map(|cl| {
            cl.k.iter()
                .enumerate()
                .map(|(i, v)| store_const((*v).into(), &format!("ctl_k{}", i)))
                .collect()
        })
        .unwrap_or_default();
    // The rate a dispatch group's case computes from (only when one does).
    let grp_sr_slot: Option<usize> = ctl.and_then(|cl| cl.grp_sr).map(|v| {
        let p = st.alloc_f64(builder, "ctl_grp_sr");
        store_f64(builder, p, v);
        st.index_of(p)
    });
    builder.build_return(None).unwrap();
    // Every slot is allocated (each block's base pointer word is known, so `pdlang_process` below loads them);
    // the block table's order is set once the per-sample body has been built, which records the run-time tables
    // a signal reader reads (their access class, `block_per_sample`).

    // 2. `pdlang_process(ctx, float *const *out, n)`: out[0] = L, out[1] = R, each n floats. A patch
    // with an `adc~` (hvcc's numInputBuffers > 0) gets `pdlang_process_in(ctx, const float *const *in,
    // float *const *out, n)` INSTEAD, in[c] = input channel c + 1 for c < pdlang_num_inputs()
    // (docs/STATE-ABI.md "Entry points"). Both arrays hold pointers; each channel pointer is loaded
    // once, here in the entry block, never per sample.
    let ni = g.srp.num_inputs;
    let (pf, inp_arr, out_arr, n) = if ni > 0 {
        let fn_ty = voidt.fn_type(
            &[i8ptr.into(), f32ptr.into(), f32ptr.into(), i32t.into()],
            false,
        );
        let pf = module.add_function(
            &crate::compile::entry_sym("pdlang_process_in"),
            fn_ty,
            Some(Linkage::External),
        );
        let inp = pf.get_nth_param(1).unwrap().into_pointer_value();
        inp.set_name("in");
        let out = pf.get_nth_param(2).unwrap().into_pointer_value();
        let n = pf.get_nth_param(3).unwrap().into_int_value();
        (pf, Some(inp), out, n)
    } else {
        let fn_ty = voidt.fn_type(&[i8ptr.into(), f32ptr.into(), i32t.into()], false);
        let pf = module.add_function(
            &crate::compile::entry_sym("pdlang_process"),
            fn_ty,
            Some(Linkage::External),
        );
        let out = pf.get_nth_param(1).unwrap().into_pointer_value();
        let n = pf.get_nth_param(2).unwrap().into_int_value();
        (pf, None, out, n)
    };
    let entry = ctx.append_basic_block(pf, "entry");
    builder.position_at_end(entry);
    let pctx = pf.get_nth_param(0).unwrap().into_pointer_value();
    pctx.set_name("ctx");
    out_arr.set_name("out");
    n.set_name("n");
    // `--host-block-multiple=<K>`: the call runs `n & -K` frames, so every loop over the call's frames has a trip
    // count known to be a multiple of K and the unroller makes no remainder for it; a call that breaks the promise
    // renders the frames of its whole multiples and leaves the others unwritten (docs/STATE-ABI.md).
    let k = crate::compile::lowering_host_block_multiple();
    let n = if k > 1 {
        builder
            .build_and(
                n,
                i32t.const_int(u64::from(!(k - 1)), false),
                crate::midend::HOST_BLOCK_MASK,
            )
            .unwrap()
    } else {
        n
    };
    // `arr[c]`, the pointer to channel c's buffer.
    let chan_ptr = |arr: PointerValue<'ctx>, c: usize, name: &str| -> PointerValue<'ctx> {
        // SAFETY: the caller passes an array of at least `c + 1` channel pointers (the ABI's contract).
        let p = unsafe {
            builder
                .build_in_bounds_gep(
                    f32ptr,
                    arr,
                    &[i64t.const_int(c as u64, false)],
                    &format!("{}.p", name),
                )
                .unwrap()
        };
        let v = builder
            .build_load(f32ptr, p, name)
            .unwrap()
            .into_pointer_value();
        // A 4-aligned load on every target, so the IR does not depend on the pointer size: on a 32-bit target the
        // host's pointer array is only 4-aligned, and `arr + 4` never 8-aligned.
        v.as_instruction().unwrap().set_alignment(4).unwrap();
        v
    };
    let (out_l, out_r) = (chan_ptr(out_arr, 0, "out.l"), chan_ptr(out_arr, 1, "out.r"));
    let out = OutBufs::Split(out_l, out_r);
    let inp: Vec<PointerValue> = inp_arr
        .map(|a| {
            (0..ni)
                .map(|c| chan_ptr(a, c, &format!("in{}", c)))
                .collect()
        })
        .unwrap_or_default();
    let chans: Vec<PointerValue> = [out_l, out_r]
        .into_iter()
        .chain(inp.iter().copied())
        .collect();
    // Each block's base: block 0 is `pctx` (the hot pointer = `blocks[0]`); block i > 0 is loaded once from
    // its hot pointer word (docs/DESIGN-memory.md 2.3), where `pdlang_init_blocks` stored `blocks[i]`.
    let ptr_words = st.block_ptr_words();
    let block_base: Vec<PointerValue> = ptr_words
        .iter()
        .enumerate()
        .map(|(b, w)| {
            if b == 0 {
                pctx
            } else {
                let wp = ctx_slot_ptr(builder, pctx, *w, &format!("block{}_base", b));
                let v = builder
                    .build_load(i8ptr, wp, &format!("block{}_base.v", b))
                    .unwrap()
                    .into_pointer_value();
                v.as_instruction().unwrap().set_alignment(4).unwrap();
                v
            }
        })
        .collect();
    // A slot's pointer is its block's base plus its word inside the block.
    let pp: Vec<PointerValue> = st
        .slots
        .borrow()
        .iter()
        .map(|s| ctx_slot_ptr(builder, block_base[s.block], s.word, &s.name))
        .collect();
    let remap = |p: PointerValue<'ctx>| pp[st.index_of(p)];
    let load_f = |slot: usize, name: &str| -> FloatValue<'ctx> {
        builder
            .build_load(f32t, pp[slot], name)
            .unwrap()
            .into_float_value()
    };
    let f2sc_v: Option<FloatValue> = f2sc_slot.map(|sl| load_f(sl, "phs_f2sc.v"));
    let f2sc_pd_v: Option<FloatValue> = f2sc_pd_slot.map(|sl| load_f(sl, "pdphs_conv32.v"));
    let p_oscs: Vec<OscInstance> = oscs
        .iter()
        .enumerate()
        .map(|(i, o)| OscInstance {
            node_index: o.node_index,
            phase_ptr: remap(o.phase_ptr),
            inc: builder
                .build_load(i32t, pp[inc_slots[i]], &format!("osc{}_inc.v", i))
                .unwrap()
                .into_int_value(),
            f2sc: o.f2sc.and(if o.pd { f2sc_pd_v } else { f2sc_v }),
            pd: o.pd,
        })
        .collect();
    let p_ctl: Option<CtlRt> = ctl.map(|cl| CtlRt {
        now: remap(cl.now),
        ev: remap(cl.ev),
        // A pd-mode table is two constant globals (valid in every function), not state.
        sts: if cl.pd.is_some() {
            cl.sts
        } else if cl.ndisp > 0 {
            remap(cl.sts)
        } else {
            remap(cl.now)
        },
        ord: if cl.pd.is_some() {
            cl.ord
        } else if cl.ndisp > 0 {
            remap(cl.ord)
        } else {
            remap(cl.now)
        },
        pd: cl.pd.map(|p| PdTickRt {
            a: remap(p.a),
            tpt: remap(p.tpt),
        }),
        ndisp: cl.ndisp,
        // A dispatch's print runs here: its ctx argument is this function's (init's is init's own parameter); the
        // render ABI's NULL stays NULL.
        disp_ops: cl
            .disp_ops
            .iter()
            .map(|ops| {
                ops.iter()
                    .map(|op| match *op {
                        super::RtOp::Print {
                            f,
                            ctxp,
                            label,
                            atoms,
                            n,
                        } if !ctxp.is_null() => super::RtOp::Print {
                            f,
                            ctxp: pctx,
                            label,
                            atoms,
                            n,
                        },
                        o => o,
                    })
                    .collect()
            })
            .collect(),
        // A group's tables are constant globals (valid in every function).
        groups: cl.groups.clone(),
        grp_sr: grp_sr_slot.map(|sl| load_f64(builder, pp[sl], "ctl_grp_sr.v")),
        disp_pts: cl.disp_pts.iter().map(|p| p.map(remap)).collect(),
        lines: cl
            .lines
            .iter()
            .map(|(n, c)| (*n, [remap(c[0]), remap(c[1]), remap(c[2]), remap(c[3])]))
            .collect(),
        line_pd: cl
            .line_pd
            .iter()
            .map(|c| [remap(c[0]), remap(c[1]), remap(c[2])])
            .collect(),
        kph: cl.kph.iter().map(|(n, s, p)| (*n, *s, remap(*p))).collect(),
        kosc: cl
            .kosc
            .iter()
            .map(|(n, s, p)| (*n, *s, remap(*p)))
            .collect(),
        sigs: cl.sigs.iter().map(|(n, p)| (*n, remap(*p))).collect(),
        line_gates: cl.line_gates.clone(),
        osc_gates: cl.osc_gates.clone(),
        timed: cl.timed.as_ref().map(|t| TimedRt {
            next: remap(t.next),
            n: remap(t.n),
            ts: remap(t.ts),
            tpl: remap(t.tpl),
            pts: t.pts.map(remap),
            f: t.f.map(remap),
            nf: t.nf,
            templates: t.templates.clone(),
            print_ctx: pctx,
            def: t.def.as_ref().map(|d| DeferredRt {
                next: remap(d.next),
                n: remap(d.n),
                ts: remap(d.ts),
                tpl: remap(d.tpl),
                pts: d.pts.map(remap),
                prev: remap(d.prev),
            }),
            // The signal -> control cells.
            sc: t.sc.as_ref().map(|sc| SigCtlRt {
                acts: sc.acts.clone(),
                sig_cells: sc.sig_cells.iter().map(|(n, p)| (*n, remap(*p))).collect(),
                snap: sc
                    .snap
                    .iter()
                    .map(|(a, v)| (remap(*a), remap(*v)))
                    .collect(),
                thr: sc.thr.as_ref().map(|th| th.remap(&remap)),
                pd_snap: sc.pd_snap,
            }),
        }),
        vlines: cl.vlines.clone(),
        queue: cl.queue.as_ref().map(|q| QueueRt {
            base: remap(q.base),
            run: q.run,
            print_ctx: pctx,
            hv_bang: q.hv_bang,
            host_input: q.host_input,
            push: q.push,
            send_index: q.send_index.clone(),
            send_pd: q.send_pd,
            send_hv: q.send_hv,
            send_sel: q.send_sel.clone(),
            send_atoms: q.send_atoms,
            send_syms: q.send_syms.clone(),
            gui_in: q.gui_in.clone(),
            gui_syms: q.gui_syms.clone(),
            params: q.params.clone(),
            lay: q.lay.clone(),
            sig_words: q.sig_words.clone(),
            inc_words: q.inc_words.clone(),
            phasor_words: q.phasor_words.clone(),
            line_words: q.line_words.clone(),
            region_lines: q.region_lines.clone(),
            sub_lines: q.sub_lines.clone(),
            zero_lines: q.zero_lines.clone(),
            bp_words: q.bp_words.clone(),
            bp_pd: q.bp_pd.clone(),
            lop_words: q.lop_words.clone(),
            vcf_words: q.vcf_words.clone(),
            phase_words: q.phase_words.clone(),
            tabw_words: q.tabw_words.clone(),
            tabp_words: q.tabp_words.clone(),
            tabo_words: q.tabo_words.clone(),
            delr_words: q.delr_words.clone(),
            mtab_words: q.mtab_words.clone(),
            // A moved run-time table's points from its block's base (loaded from its pointer word above).
            mtab_blocks: q
                .mtab_blocks
                .iter()
                .map(|(t, p)| (t.clone(), remap(*p)))
                .collect(),
            mtab_read: q.mtab_read.clone(),
            env_fns: q.env_fns.clone(),
            snap_fns: q.snap_fns.clone(),
            thr_fns: q.thr_fns.clone(),
            thr_nodes: q.thr_nodes.clone(),
            pd_tick_parts: q.pd_tick_parts.clone(),
            tabpd_fns: q.tabpd_fns.clone(),
            bang_fns: q.bang_fns.clone(),
            ext_clocks: q.ext_clocks.clone(),
            pd: q.pd,
            sc: q.sc,
            gui: q.gui,
            gui_out: q.gui_out.clone(),
        }),
        mode: cl.mode,
        k: ctl_k_slots
            .iter()
            .enumerate()
            .map(|(i, sl)| {
                builder
                    .build_load(i32t, pp[*sl], &format!("ctl_k{}.v", i))
                    .unwrap()
                    .into_int_value()
            })
            .collect(),
    });
    let p_lops: Vec<FilterInstance> = lops
        .iter()
        .zip(&filt_slots)
        .enumerate()
        .map(|(i, (f, (k, b, gg, bq)))| {
            let bv = match b {
                Some(b) => load_f(*b, &format!("filt{}_b.v", i)),
                None => f.b,
            };
            FilterInstance {
                kind: f.kind,
                ym_ptr: remap(f.ym_ptr),
                k: k.map(|s| load_f(s, &format!("filt{}_k.v", i))),
                b: bv,
                x1_ptr: f.x1_ptr.map(remap),
                g: gg.map(|s| load_f(s, &format!("filt{}_g.v", i))),
                bq: f.bq.as_ref().map(|q| match bq {
                    Some((b0s, a2s)) => BiquadState {
                        xm1: remap(q.xm1),
                        xm2: remap(q.xm2),
                        ym1: remap(q.ym1),
                        ym2: remap(q.ym2),
                        b0: load_f(*b0s, &format!("filt{}_b0.v", i)),
                        b1: q.b1,
                        b2: q.b2,
                        a1: bv,
                        a2: load_f(*a2s, &format!("filt{}_a2.v", i)),
                    },
                    None => BiquadState {
                        xm1: remap(q.xm1),
                        xm2: remap(q.xm2),
                        ym1: remap(q.ym1),
                        ym2: remap(q.ym2),
                        b0: q.b0,
                        b1: q.b1,
                        b2: q.b2,
                        a1: q.a1,
                        a2: q.a2,
                    },
                }),
                // compile-time constants only (valid in any function of the module).
                vc: f.vc,
                tabw_pts: if f.kind == FilterKind::PdTab {
                    st.tabw_pts(f.ym_ptr)
                } else {
                    f.tabw_pts
                },
                // B2 (docs/DESIGN-memory.md 2.3): a split written table's points are reached from the points
                // block's base, remapped like every slot; else `None` (the points follow the header).
                pts_ptr: if f.kind == FilterKind::PdTab {
                    st.tabw_pts_ptr(f.ym_ptr).map(remap)
                } else {
                    None
                },
            }
        })
        .collect();
    let p_noises: Vec<PointerValue> = noises.iter().map(|p| remap(*p)).collect();
    let p_vars: Vec<PointerValue> = var_ptrs.iter().map(|p| remap(*p)).collect();
    let p_dl = DelayRt {
        tables: dl
            .tables
            .iter()
            .enumerate()
            .map(|(i, (w, buf, _))| {
                let size = builder
                    .build_load(i32t, pp[size_slots[i]], &format!("del{}_size.v", i))
                    .unwrap()
                    .into_int_value();
                (remap(*w), remap(*buf), size)
            })
            .collect(),
        readers: dl
            .readers
            .iter()
            .map(|(r, ti, first, node)| (remap(*r), *ti, *first, *node))
            .collect(),
        inputs: dl.inputs.clone(),
        gates: dl.gates.clone(),
        vt: dl
            .vt
            .iter()
            .zip(&vt_slots)
            .enumerate()
            .map(|(i, (v, sl))| match (v, sl) {
                (Some((th, _, _)), Some((a, b))) => Some((
                    remap(*th),
                    load_f(*a, &format!("del{}_szf.v", i)),
                    load_f(*b, &format!("del{}_szm1.v", i)),
                )),
                _ => None,
            })
            .collect(),
        s1k: s1k_slot.map(|sl| load_f(sl, "vd_s1k.v")),
        vds: dl.vds.clone(),
        plan_tables: dl.plan_tables.clone(),
        pd_vd: dl.pd_vd.clone(),
        pd_qrd: dl.pd_qrd.clone(),
        pd_lim: pd_lim_slots
            .iter()
            .enumerate()
            .map(|(i, sl)| sl.map(|s| load_f(s, &format!("del{}_pdlim.v", i))))
            .collect(),
        pd_bs: dl.pd_bs.clone(),
        pd_srv: pd_srv_slot.map(|sl| load_f(sl, "pdvd_srv.v")),
        pd_tick: dl.pd_tick.map(remap),
        vd_early: dl.vd_early.clone(),
        blk_bufs: dl.blk_bufs.iter().map(|p| remap(*p)).collect(),
        blk_tick: dl.blk_tick.map(remap),
        unit_in: dl.unit_in.iter().map(|p| remap(*p)).collect(),
        unit_out: dl.unit_out.iter().map(|p| remap(*p)).collect(),
        taps: dl.taps.iter().map(|p| remap(*p)).collect(),
        regions: dl
            .regions
            .iter()
            .map(|r| super::unit::region::RegionRt {
                slot: remap(r.slot),
                ins: r.ins.iter().map(|p| remap(*p)).collect(),
                outs: r.outs.iter().map(|p| remap(*p)).collect(),
                unit_in: r.unit_in.iter().map(|p| remap(*p)).collect(),
                unit_out: r.unit_out.iter().map(|p| remap(*p)).collect(),
                taps: r.taps.iter().map(|p| remap(*p)).collect(),
                scratch: r.scratch.map(remap),
                tab_rings: r.tab_rings.iter().map(|p| remap(*p)).collect(),
                bangs: r.bangs.clone(),
                period: r.period,
                runs: r.runs.map(remap),
            })
            .collect(),
        stage: dl.stage.as_ref().map(|s| super::unit::Stage {
            out: [remap(s.out[0]), remap(s.out[1])],
            ins: s.ins.iter().map(|p| remap(*p)).collect(),
            n: remap(s.n),
            on: s.on.map(remap),
        }),
    };
    if let Some(plan) = g.unit {
        // A patch with block units: per tick, the cut segments with the unit calls between them.
        let env = super::unit::TickEnv {
            ctx,
            module,
            builder,
            func: pf,
            fma_fn,
            oscs: &p_oscs,
            lops: &p_lops,
            noises: &p_noises,
            var_ptrs: &p_vars,
            dl: &p_dl,
            ctl: p_ctl.as_ref(),
            inp: &inp,
        };
        super::unit::emit_tick_loop(&env, g, plan, out, n);
    } else {
        let bs64 = builder.build_int_z_extend(n, i64t, "bs64").unwrap();
        emit_block_loop(
            ctx,
            module,
            builder,
            pf,
            fma_fn,
            &p_oscs,
            &p_lops,
            &p_noises,
            &p_vars,
            &p_dl,
            p_ctl.as_ref(),
            g,
            out,
            i64t.const_zero(),
            bs64,
            &inp,
        );
    }
    // `-fhost-gui`: the displayed values that changed in this call, after all its dispatch.
    if let Some((f, q)) = p_ctl
        .as_ref()
        .and_then(|c| c.queue.as_ref())
        .and_then(|q| q.gui.map(|f| (f, q)))
    {
        builder
            .build_call(f, &[q.base.into(), pctx.into()], "")
            .unwrap();
    }
    builder.build_return(None).unwrap();
    let staged = super::eval::tabsig::take_staged();
    mark_process_aliasing(ctx, pf, &block_base, &chans, &staged);
    // Order the block table by each block's estimated per-sample 4-byte accesses (docs/DESIGN-memory.md 2.2,
    // 3.1) and give each non-hot block its exposed index, then the layout is final.
    let mtab_read: Vec<String> = ctl
        .and_then(|cl| cl.queue.as_ref())
        .map(|q| q.mtab_read.borrow().clone())
        .unwrap_or_default();
    let per_sample = block_per_sample(st, dl, &mtab_read);
    st.finish(&per_sample);

    // 3. pdlang_ctx_size().
    let sz_ty = i32t.fn_type(&[], false);
    let sf = module.add_function(
        &crate::compile::entry_sym("pdlang_ctx_size"),
        sz_ty,
        Some(Linkage::External),
    );
    let entry = ctx.append_basic_block(sf, "entry");
    builder.position_at_end(entry);
    builder
        .build_return(Some(&i32t.const_int(st.ctx_size(), false)))
        .unwrap();

    // 3a. `void pdlang_init(void *ctx, double sr)` (docs/DESIGN-memory.md 3.2): the single-tier wrapper. It
    // fills a stack array `blocks[i] = ctx + offset_i` (the back-to-back offsets, block-table order) and calls
    // `pdlang_init_blocks` with the C externals heap's minimum after the last block (`ctx + pdlang_ctx_size() -
    // pdlang_heap_size()`), so a host that keeps calling `pdlang_ctx_size` / `pdlang_init(ctx)` gets the exact
    // back-to-back ctx and bit-identical output.
    {
        let ptrptr = ctx.ptr_type(AddressSpace::default());
        let fn_ty = voidt.fn_type(&[i8ptr.into(), ctx.f64_type().into()], false);
        let wf = module.add_function(
            &crate::compile::entry_sym("pdlang_init"),
            fn_ty,
            Some(Linkage::External),
        );
        let entry = ctx.append_basic_block(wf, "entry");
        builder.position_at_end(entry);
        let wctx = wf.get_nth_param(0).unwrap().into_pointer_value();
        wctx.set_name("ctx");
        let wsr = wf.get_nth_param(1).unwrap().into_float_value();
        wsr.set_name("sr");
        let order = st.exposed_order();
        let lay = st.block_layout();
        let count = order.len();
        let arr_ty = i8ptr.array_type(count as u32);
        let blocks = builder.build_alloca(arr_ty, "blocks").unwrap();
        for (exp, &internal) in order.iter().enumerate() {
            let off = i32t.const_int(lay[internal].0, false);
            let bp = unsafe {
                builder
                    .build_in_bounds_gep(ctx.i8_type(), wctx, &[off], &format!("block{}_at", exp))
                    .unwrap()
            };
            let slot = unsafe {
                builder
                    .build_in_bounds_gep(
                        i8ptr,
                        blocks,
                        &[i32t.const_int(exp as u64, false)],
                        &format!("blocks{}", exp),
                    )
                    .unwrap()
            };
            builder.build_store(slot, bp).unwrap();
        }
        let heap_at = unsafe {
            builder
                .build_in_bounds_gep(
                    ctx.i8_type(),
                    wctx,
                    &[i32t.const_int(st.blocks_size(), false)],
                    "heap_at",
                )
                .unwrap()
        };
        let ib = module
            .get_function(&crate::compile::entry_sym("pdlang_init_blocks"))
            .expect("pdlang_init_blocks");
        entry_call(
            ctx,
            builder,
            ib,
            &[
                blocks.into(),
                wsr.into(),
                heap_at.into(),
                i32t.const_int(st.heap_bytes(), false).into(),
            ],
        );
        builder.build_return(None).unwrap();
        let _ = ptrptr;
    }

    // 3c. `int32_t pdlang_block_info(int32_t index, pdlang_block_info_t *info)` (docs/DESIGN-memory.md 3.1):
    // the block table, in exposed order (block 0 hot). Form as `pdlang_param_info`: NULL info returns the
    // count, an index out of range leaves info untouched, the strings are module constants.
    emit_block_info(ctx, module, builder, st, dl, &per_sample);

    // Every ctx object defines every entry point of include/pdlang.h (docs/STATE-ABI.md "Entry points"), so a host
    // links any patch without weak fallbacks; one the patch does not use is a stub. `pdlang_process` and
    // `pdlang_process_in` are paired after the process function is final ([`emit_process_pair`]).
    let const_fn = |name: &str, v: u64| {
        let f = module.add_function(
            &crate::compile::entry_sym(name),
            sz_ty,
            Some(Linkage::External),
        );
        let entry = ctx.append_basic_block(f, "entry");
        builder.position_at_end(entry);
        builder
            .build_return(Some(&i32t.const_int(v, false)))
            .unwrap();
    };

    // 3b. `int32_t pdlang_num_inputs(void)` = hvcc's getNumInputChannels (numInputBuffers): the patch's `adc~`
    // channels, 0 without one.
    const_fn("pdlang_num_inputs", ni as u64);

    // 3d. `uint32_t pdlang_heap_size(void)`: the C externals heap's minimum (docs/STATE-ABI.md "C externals as
    // units"), 0 without C externals. Its `pdlang_heap_stats` is a host entry of the externals (`unit::ext`); a
    // patch without them gets the stub.
    const_fn("pdlang_heap_size", st.heap_bytes());
    if module
        .get_function(&crate::compile::entry_sym("pdlang_heap_stats"))
        .is_none()
    {
        emit_heap_stats_stub(ctx, module, builder);
    }

    // 4. `int32_t pdlang_ctx_max_sr(void)`: the highest rate the delay buffers are sized for. A patch
    // without delay lines has no buffer that bounds the rate: `INT32_MAX`, every rate fits.
    let max_sr = if dl.tables.is_empty() {
        i32::MAX as u64
    } else {
        max_sr as u64
    };
    const_fn("pdlang_ctx_max_sr", max_sr);

    // 5. `int32_t pdlang_send(ctx, receiver, delay_ms, atoms, n)`, the host message-input entry point
    // (docs/STATE-ABI.md "Host message input"); without a host receiver a stub that refuses every call (0).
    let queue = ctl.and_then(|cl| cl.queue.as_ref().map(|q| (cl, q)));
    match queue {
        Some((cl, q)) if q.host_input => emit_send_by_index(ctx, module, builder, st, cl),
        _ => emit_send_stub(ctx, module, builder),
    }
    // 6. `int32_t pdlang_param_info(int32_t index, pdlang_param_info_t *info)`, the exported parameter descriptor
    // (docs/STATE-ABI.md "Host parameters"); without an extern receive / send a stub of 0 entries, which returns 0
    // and leaves `info` untouched.
    match queue {
        Some((_, q)) if !q.params.is_empty() => build_param_info(module, builder, &q.params),
        _ => emit_param_info_stub(ctx, module, builder),
    }
    // 7. `-fhost-gui` only: `pdlang_box_count` / `pdlang_box_info`, the box table (docs/STATE-ABI.md "Host GUI
    // table"); a build without the flag defines neither.
    hostgui::emit_host_gui(ctx, module, builder, ctl.map(|cl| (st, cl)));
}

/// The `pdlang_send` of a patch without a host receiver: every call is refused (returns 0), nothing is queued.
fn emit_send_stub<'ctx>(ctx: &'ctx Context, module: &Module<'ctx>, builder: &Builder<'ctx>) {
    let i32t = ctx.i32_type();
    let ptrt = ctx.ptr_type(AddressSpace::default());
    let fty = i32t.fn_type(
        &[
            ptrt.into(),
            i32t.into(),
            ctx.f64_type().into(),
            ptrt.into(),
            i32t.into(),
        ],
        false,
    );
    let f = module.add_function(
        &crate::compile::entry_sym("pdlang_send"),
        fty,
        Some(Linkage::External),
    );
    let entry = ctx.append_basic_block(f, "entry");
    builder.position_at_end(entry);
    builder.build_return(Some(&i32t.const_zero())).unwrap();
}

/// The `pdlang_heap_stats` of a patch without C externals: it fills the five `uint32_t` fields of
/// `pdlang_heap_stats_t` with 0 and returns 0.
fn emit_heap_stats_stub<'ctx>(ctx: &'ctx Context, module: &Module<'ctx>, builder: &Builder<'ctx>) {
    let i32t = ctx.i32_type();
    let ptrt = ctx.ptr_type(AddressSpace::default());
    let fty = i32t.fn_type(&[ptrt.into(), ptrt.into()], false);
    let f = module.add_function(
        &crate::compile::entry_sym("pdlang_heap_stats"),
        fty,
        Some(Linkage::External),
    );
    let entry = ctx.append_basic_block(f, "entry");
    builder.position_at_end(entry);
    let stats = f.get_nth_param(1).unwrap().into_pointer_value();
    stats.set_name("stats");
    for k in 0..5u64 {
        let p = unsafe {
            builder
                .build_in_bounds_gep(i32t, stats, &[i32t.const_int(k, false)], "field")
                .unwrap()
        };
        builder
            .build_store(p, i32t.const_zero())
            .unwrap()
            .set_alignment(4)
            .unwrap();
    }
    builder.build_return(Some(&i32t.const_zero())).unwrap();
}

/// A call from one exported entry point into another (`pdlang_init` into `pdlang_init_blocks`, one process entry
/// point into the other), marked `noinline` at the call site: both functions are exported, so an inlined copy would
/// sit beside the callee in every object (pdlang emits one `.text` section, which a linker's `--gc-sections` cannot
/// split). The callee itself carries no attribute, so its own code is unchanged.
fn entry_call<'ctx>(
    ctx: &'ctx Context,
    builder: &Builder<'ctx>,
    callee: FunctionValue<'ctx>,
    args: &[inkwell::values::BasicMetadataValueEnum<'ctx>],
) -> inkwell::values::CallSiteValue<'ctx> {
    let call = builder.build_call(callee, args, "").unwrap();
    call.add_attribute(
        inkwell::attributes::AttributeLoc::Function,
        ctx.create_enum_attribute(
            inkwell::attributes::Attribute::get_named_enum_kind_id("noinline"),
            0,
        ),
    );
    call
}

/// The `pdlang_param_info` of a patch without host parameters: 0 entries, so it returns the count 0 for every
/// index and never writes `info` (as `pdlang_block_info` leaves it untouched for an index out of range).
fn emit_param_info_stub<'ctx>(ctx: &'ctx Context, module: &Module<'ctx>, builder: &Builder<'ctx>) {
    let i32t = ctx.i32_type();
    let ptrt = ctx.ptr_type(AddressSpace::default());
    let fty = i32t.fn_type(&[i32t.into(), ptrt.into()], false);
    let f = module.add_function(
        &crate::compile::entry_sym("pdlang_param_info"),
        fty,
        Some(Linkage::External),
    );
    let entry = ctx.append_basic_block(f, "entry");
    builder.position_at_end(entry);
    builder.build_return(Some(&i32t.const_zero())).unwrap();
}

/// `--host-block-multiple=<K>` (`k` > 1): the process entry `f` becomes `<name>.hbm`, internal, and a new entry of
/// its name and type runs `n & -K` frames ([`crate::midend::HOST_BLOCK_MASK`]): it returns at once when that is 0,
/// so a call of fewer than K frames changes nothing, and calls `<name>.hbm` with it otherwise (inlined there, the
/// only call). The body masks its `n` too ([`emit_ctx_process`]), so its loops see a multiple of K at every level.
fn guard_host_block<'ctx>(
    ctx: &'ctx Context,
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f: FunctionValue<'ctx>,
    k: u32,
) {
    let i32t = ctx.i32_type();
    let name = f.get_name().to_string_lossy().into_owned();
    f.as_global_value().set_name(&format!("{}.hbm", name));
    f.set_linkage(Linkage::Internal);
    let g = module.add_function(&name, f.get_type(), Some(Linkage::External));
    let entry = ctx.append_basic_block(g, "entry");
    let run = ctx.append_basic_block(g, "run");
    let none = ctx.append_basic_block(g, "none");
    builder.position_at_end(entry);
    let params: Vec<_> = g.get_param_iter().collect();
    let n = params
        .last()
        .expect("a process entry's frame count")
        .into_int_value();
    n.set_name("n");
    let nk = builder
        .build_and(
            n,
            i32t.const_int(u64::from(!(k - 1)), false),
            crate::midend::HOST_BLOCK_MASK,
        )
        .unwrap();
    let empty = builder
        .build_int_compare(IntPredicate::EQ, nk, i32t.const_zero(), "n.none")
        .unwrap();
    builder.build_conditional_branch(empty, none, run).unwrap();
    builder.position_at_end(run);
    let mut args: Vec<inkwell::values::BasicMetadataValueEnum> =
        params.iter().map(|p| (*p).into()).collect();
    *args.last_mut().unwrap() = nk.into();
    builder.build_call(f, &args, "").unwrap();
    builder.build_return(None).unwrap();
    builder.position_at_end(none);
    builder.build_return(None).unwrap();
}

/// Every ctx object defines both process entry points (docs/STATE-ABI.md "The channel buffers"). The lowering
/// emits the one the patch needs, `pdlang_process_in` with an `adc~` and `pdlang_process` without; this adds the
/// other, once the emitted one is final (after [`super::build`]'s `__hv_bang~` wrapper), as a call into it:
/// - without `adc~`, `pdlang_process_in(ctx, in, out, n)` ignores `in` and calls `pdlang_process(ctx, out, n)`;
/// - with `adc~`, `pdlang_process(ctx, out, n)` zeroes `out[0]` and `out[1]` (`n` floats each) and calls
///   `pdlang_process_in` with every `in[c]` = `out[0]`: the patch reads silence. In place is allowed (the
///   module reads every input of sample `i` before it writes any output of sample `i`), so the zeroed output
///   buffer is the silent input and the call needs no buffer of its own.
///
/// Under `--host-block-multiple=<K>` the emitted one is first wrapped ([`guard_host_block`]), and the `adc~` pair's
/// `pdlang_process` zeroes only the `n & -K` frames the call runs.
///
/// `ni` is the patch's input channel count (`pdlang_num_inputs`).
pub(super) fn emit_process_pair<'ctx>(
    ctx: &'ctx Context,
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    ni: usize,
) {
    let i32t = ctx.i32_type();
    let i64t = ctx.i64_type();
    let ptrt = ctx.ptr_type(AddressSpace::default());
    let voidt = ctx.void_type();
    let proc_name = crate::compile::entry_sym("pdlang_process");
    let in_name = crate::compile::entry_sym("pdlang_process_in");
    let k = crate::compile::lowering_host_block_multiple();
    if k > 1 {
        for name in [&proc_name, &in_name] {
            if let Some(f) = module.get_function(name) {
                guard_host_block(ctx, module, builder, f, k);
            }
        }
    }
    match (
        module.get_function(&proc_name),
        module.get_function(&in_name),
    ) {
        (Some(pf), None) => {
            let fty = voidt.fn_type(&[ptrt.into(), ptrt.into(), ptrt.into(), i32t.into()], false);
            let f = module.add_function(&in_name, fty, Some(Linkage::External));
            let entry = ctx.append_basic_block(f, "entry");
            builder.position_at_end(entry);
            let p = |i: u32| f.get_nth_param(i).unwrap();
            entry_call(ctx, builder, pf, &[p(0).into(), p(2).into(), p(3).into()])
                .set_tail_call(true);
            builder.build_return(None).unwrap();
        }
        (None, Some(inf)) => {
            let ni = ni as u32;
            let fty = voidt.fn_type(&[ptrt.into(), ptrt.into(), i32t.into()], false);
            let f = module.add_function(&proc_name, fty, Some(Linkage::External));
            let entry = ctx.append_basic_block(f, "entry");
            builder.position_at_end(entry);
            let pctx = f.get_nth_param(0).unwrap().into_pointer_value();
            let out = f.get_nth_param(1).unwrap().into_pointer_value();
            let n = f.get_nth_param(2).unwrap().into_int_value();
            let run = if k > 1 {
                builder
                    .build_and(
                        n,
                        i32t.const_int(u64::from(!(k - 1)), false),
                        crate::midend::HOST_BLOCK_MASK,
                    )
                    .unwrap()
            } else {
                n
            };
            let bytes = builder
                .build_int_mul(
                    builder.build_int_z_extend(run, i64t, "n64").unwrap(),
                    i64t.const_int(4, false),
                    "bytes",
                )
                .unwrap();
            let chan = |c: u64, name: &str| {
                // SAFETY: the host passes two channel pointers (the ABI's contract).
                let p = unsafe {
                    builder
                        .build_in_bounds_gep(ptrt, out, &[i64t.const_int(c, false)], name)
                        .unwrap()
                };
                let v = builder
                    .build_load(ptrt, p, name)
                    .unwrap()
                    .into_pointer_value();
                // A 32-bit target's pointer array is only 4-aligned (as `emit_ctx_process`'s loads).
                v.as_instruction().unwrap().set_alignment(4).unwrap();
                v
            };
            let l = chan(0, "out.l");
            builder
                .build_memset(l, 4, ctx.i8_type().const_zero(), bytes)
                .unwrap();
            let arr_ty = ptrt.array_type(ni);
            let inp = builder.build_alloca(arr_ty, "in").unwrap();
            for c in 0..ni {
                // SAFETY: c < ni, the array's length.
                let slot = unsafe {
                    builder
                        .build_in_bounds_gep(
                            arr_ty,
                            inp,
                            &[i32t.const_zero(), i32t.const_int(c as u64, false)],
                            &format!("in{}", c),
                        )
                        .unwrap()
                };
                builder.build_store(slot, l).unwrap();
            }
            entry_call(
                ctx,
                builder,
                inf,
                &[pctx.into(), inp.into(), out.into(), n.into()],
            );
            builder.build_return(None).unwrap();
        }
        _ => {}
    }
}

/// `int32_t pdlang_send(ctx, receiver, delay_ms, const pdlang_atom *atoms, n)`, the host message input addressed by
/// descriptor index (docs/STATE-ABI.md "Host message input", docs/DESIGN-host-abi.md sections 4 and 5), emitted for
/// every ctx module with a host receiver. `receiver` indexes a rodata table, one word per
/// `pdlang_param_info` entry ([`super::queue_init::host_index_table`]): the entry's host target and the counts it
/// takes, or -1. The call answers 0 for an index out of range, an output entry, a count the target does not take
/// (1..=4 floats; 0, a bang: in hvcc mode and at `--host-atoms=float` only for an `@hv_event` receiver, in the pd
/// modes at `all` for every receiver whose bang arm compiles, the entry's kind mask) or an atom that is not a float (a
/// bang atom is a bang only as `n == 0`); otherwise it copies the floats and queues them (`pdlang_q_push`), answering
/// 1, or 0 when the host queue is full. A plan with a symbol or selector arm (the pd modes at `all`,
/// [`emit_send_pd_atoms`]) also takes a symbol atom; every other plan refuses one. A module whose table has no target
/// answers 0 for every index.
fn emit_send_by_index<'ctx>(
    ctx: &'ctx Context,
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    st: &StateAlloc<'ctx>,
    cl: &CtlRt<'ctx>,
) {
    let Some(q) = cl.queue.as_ref() else {
        return;
    };
    let i32t = ctx.i32_type();
    let f32t = ctx.f32_type();
    let ptrt = ctx.ptr_type(AddressSpace::default());
    let fty = i32t.fn_type(
        &[
            ptrt.into(),
            i32t.into(),
            ctx.f64_type().into(),
            ptrt.into(),
            i32t.into(),
        ],
        false,
    );
    let f = module.add_function(
        &crate::compile::entry_sym("pdlang_send"),
        fty,
        Some(Linkage::External),
    );
    let p = |i: u32| f.get_nth_param(i).unwrap();
    let entry = ctx.append_basic_block(f, "entry");
    let bno = ctx.append_basic_block(f, "refuse");
    builder.position_at_end(bno);
    builder.build_return(Some(&i32t.const_zero())).unwrap();
    let Some(push) = q.push else {
        builder.position_at_end(entry);
        builder.build_unconditional_branch(bno).unwrap();
        return;
    };
    let blook = ctx.append_basic_block(f, "look");
    let bcnt = ctx.append_basic_block(f, "count");
    builder.position_at_end(entry);
    // `--max-host-atoms` N: the most atoms a message may hold
    let na = q.send_atoms;
    let buf = builder
        .build_array_alloca(f32t, i32t.const_int(na as u64, false), "floats")
        .unwrap();
    // Only a plan with a symbol or selector arm builds the header from the atoms (`emit_send_pd_atoms`); every other
    // takes floats (and the bang) by the entry's word alone.
    let sym_path = q.send_pd && !q.send_sel.is_empty();
    let hdrp = sym_path.then(|| builder.build_alloca(i32t, "hdr").unwrap());
    let idx = p(1).into_int_value();
    let n = p(4).into_int_value();
    let nent = q.send_index.len() as u64;
    let inr = builder
        .build_int_compare(IntPredicate::ULT, idx, i32t.const_int(nent, false), "inr")
        .unwrap();
    builder.build_conditional_branch(inr, blook, bno).unwrap();
    builder.position_at_end(blook);
    let tab_ty = i32t.array_type(nent as u32);
    let tab = module.add_global(tab_ty, None, "pdlang_send.tab");
    tab.set_linkage(Linkage::Private);
    tab.set_constant(true);
    tab.set_unnamed_addr(true);
    let words: Vec<_> = q
        .send_index
        .iter()
        .map(|e| i32t.const_int(*e as u32 as u64, false))
        .collect();
    tab.set_initializer(&i32t.const_array(&words));
    // SAFETY: idx < nent, checked above.
    let ep = unsafe {
        builder.build_in_bounds_gep(
            tab_ty,
            tab.as_pointer_value(),
            &[i32t.const_zero(), idx],
            "entp",
        )
    }
    .unwrap();
    let e = builder
        .build_load(i32t, ep, "ent")
        .unwrap()
        .into_int_value();
    let isin = builder
        .build_int_compare(IntPredicate::SGE, e, i32t.const_zero(), "isin")
        .unwrap();
    builder.build_conditional_branch(isin, bcnt, bno).unwrap();
    builder.position_at_end(bcnt);
    if let Some(hdrp) = hdrp {
        emit_send_pd_atoms(ctx, module, builder, st, cl, f, [buf, hdrp], e, bno);
        return;
    }
    let t = builder
        .build_and(e, i32t.const_int(0xffff, false), "tgt")
        .unwrap();
    let takes = if q.send_pd {
        // the pd modes' kind mask (`host_index_table`): n <= N first (a shift past the word is undefined), then
        // bit 16 + n of the entry
        let bmask = ctx.append_basic_block(f, "kmask");
        let nok = builder
            .build_int_compare(
                IntPredicate::ULE,
                n,
                i32t.const_int(na as u64, false),
                "nok",
            )
            .unwrap();
        builder.build_conditional_branch(nok, bmask, bno).unwrap();
        builder.position_at_end(bmask);
        let sh = builder
            .build_int_add(n, i32t.const_int(16, false), "ksh")
            .unwrap();
        let bit = builder
            .build_and(
                builder.build_right_shift(e, sh, false, "km").unwrap(),
                i32t.const_int(1, false),
                "kbit",
            )
            .unwrap();
        builder
            .build_int_compare(IntPredicate::NE, bit, i32t.const_zero(), "takes")
            .unwrap()
    } else {
        let span = builder
            .build_and(
                builder
                    .build_right_shift(e, i32t.const_int(16, false), false, "sp")
                    .unwrap(),
                i32t.const_int(0xff, false),
                "span",
            )
            .unwrap();
        let lo = builder
            .build_right_shift(e, i32t.const_int(24, false), false, "lo")
            .unwrap();
        let nlo = builder.build_int_sub(n, lo, "nlo").unwrap();
        builder
            .build_int_compare(IntPredicate::ULE, nlo, span, "takes")
            .unwrap()
    };
    let mut next = ctx.append_basic_block(f, "atom");
    builder.build_conditional_branch(takes, next, bno).unwrap();
    // Each atom j < n (n <= N, checked above) must be a float: its value goes to floats[j].
    let atom_ty = ctx.struct_type(&[i32t.into(), f32t.into(), ptrt.into()], false);
    let atoms = p(3).into_pointer_value();
    for j in 0..na {
        builder.position_at_end(next);
        let jv = i32t.const_int(j as u64, false);
        let bty = ctx.append_basic_block(f, "atype");
        let bcp = ctx.append_basic_block(f, "acopy");
        next = ctx.append_basic_block(f, "atom");
        let inn = builder
            .build_int_compare(IntPredicate::ULT, jv, n, "inn")
            .unwrap();
        builder.build_conditional_branch(inn, bty, next).unwrap();
        builder.position_at_end(bty);
        // SAFETY: j < n, the host's array of n atoms.
        let ap = unsafe { builder.build_in_bounds_gep(atom_ty, atoms, &[jv], "ap") }.unwrap();
        let tp = builder.build_struct_gep(atom_ty, ap, 0, "atp").unwrap();
        let ty = builder
            .build_load(i32t, tp, "aty")
            .unwrap()
            .into_int_value();
        let isf = builder
            .build_int_compare(IntPredicate::EQ, ty, i32t.const_int(1, false), "isf")
            .unwrap();
        builder.build_conditional_branch(isf, bcp, bno).unwrap();
        builder.position_at_end(bcp);
        let fp = builder.build_struct_gep(atom_ty, ap, 1, "afp").unwrap();
        let v = builder.build_load(f32t, fp, "av").unwrap();
        // SAFETY: j < N, the array's length.
        let dp = unsafe { builder.build_in_bounds_gep(f32t, buf, &[jv], "fp") }.unwrap();
        builder.build_store(dp, v).unwrap();
        builder.build_unconditional_branch(next).unwrap();
    }
    builder.position_at_end(next);
    let c = p(0).into_pointer_value();
    let off = |v: PointerValue<'ctx>| (st.slot_byte_off(st.index_of(v)) / CTX_SLOT_BYTES) as usize;
    let nowp = ctx_slot_ptr(builder, c, off(cl.now), "ctl_now");
    let base = ctx_slot_ptr(builder, c, off(q.base), "q_state");
    let now = builder.build_load(i32t, nowp, "now").unwrap();
    let mut args: Vec<inkwell::values::BasicMetadataValueEnum> = vec![
        base.into(),
        now.into(),
        t.into(),
        p(2).into(),
        buf.into(),
        n.into(),
    ];
    // `-fhost-gui`: a `symbolatom` or `listbox` input makes `pdlang_q_push` take the header; floats' is computed.
    if push.count_params() == 7 {
        args.push(super::queue_init::host_float_header(builder, n).into());
    }
    let r = builder
        .build_call(push, &args, "r")
        .unwrap()
        .try_as_basic_value()
        .basic()
        .unwrap();
    builder.build_return(Some(&r)).unwrap();
}

/// The pd modes' half of `pdlang_send` after the entry `e` is found (docs/DESIGN-host-abi.md sections 3 and 5),
/// emitted at the builder's block of `f`: `n` at most N (`--max-host-atoms`); each atom a float (its value) or, in a
/// plan with a symbol or selector arm, a symbol the plan's table holds (`pdlang_q_symid`; its id as the word's f32
/// value), any other answered 0 at `bno` (a bang atom is a bang only as `n == 0`, an unknown symbol is refused until
/// the run-time pool, DESIGN-symbols.md S6); the header is built from the atoms' kinds and, at N <= 4, a symbol atom
/// 0's id (`QTarget::host_sym_header`). A message of floats (or the bang) is taken iff its count's bit is set in the
/// entry's kind mask (`queue_init.rs` `host_index_table`), one whose atom 0 is a symbol iff (target, header) is an
/// entry of `pdlang_send.sel` (`host_sel_table`; past 4, (target, header, id) with the id in word 0); a taken message
/// is queued by `pdlang_q_push` with the header.
#[allow(clippy::too_many_arguments)]
fn emit_send_pd_atoms<'ctx>(
    ctx: &'ctx Context,
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    st: &StateAlloc<'ctx>,
    cl: &CtlRt<'ctx>,
    f: FunctionValue<'ctx>,
    bufs: [PointerValue<'ctx>; 2],
    e: IntValue<'ctx>,
    bno: inkwell::basic_block::BasicBlock<'ctx>,
) {
    let q = cl.queue.as_ref().expect("a queue");
    let na = q.send_atoms;
    // past 4 atoms a symbol atom 0's id stays in word 0, and the pair table holds it
    let wide = na > pdlang_control::control::HOST_MAX_FLOATS;
    let push = q.push.expect("pdlang_q_push");
    let [buf, hdrp] = bufs;
    let i32t = ctx.i32_type();
    let f32t = ctx.f32_type();
    let ptrt = ctx.ptr_type(AddressSpace::default());
    let p = |i: u32| f.get_nth_param(i).unwrap();
    let n = p(4).into_int_value();
    let t = builder
        .build_and(e, i32t.const_int(0xffff, false), "tgt")
        .unwrap();
    let mut next = ctx.append_basic_block(f, "atom");
    let nok = builder
        .build_int_compare(
            IntPredicate::ULE,
            n,
            i32t.const_int(na as u64, false),
            "nok",
        )
        .unwrap();
    builder.build_conditional_branch(nok, next, bno).unwrap();
    builder.position_at_end(next);
    builder.build_store(hdrp, n).unwrap();
    // A symbol atom is looked up only in a plan with an arm that takes one: elsewhere it is refused at once.
    let symid = (!q.send_sel.is_empty() && !q.send_syms.is_empty())
        .then(|| super::queue_gen::build_qsym_lookup(module, builder, &q.send_syms));
    // hvcc mode's typed elements: a bang atom is an element of any message (hvcc's `'b'`), and no header carries a
    // symbol's id (hvcc has no selector).
    let hv = q.send_hv;
    builder.position_at_end(next);
    let atom_ty = ctx.struct_type(&[i32t.into(), f32t.into(), ptrt.into()], false);
    let atoms = p(3).into_pointer_value();
    let or_hdr = |bits: IntValue<'ctx>| {
        let h = builder
            .build_load(i32t, hdrp, "h")
            .unwrap()
            .into_int_value();
        let h = builder.build_or(h, bits, "h1").unwrap();
        builder.build_store(hdrp, h).unwrap();
    };
    for j in 0..na {
        builder.position_at_end(next);
        let jv = i32t.const_int(j as u64, false);
        let bty = ctx.append_basic_block(f, "atype");
        let bcp = ctx.append_basic_block(f, "acopy");
        next = ctx.append_basic_block(f, "atom");
        let inn = builder
            .build_int_compare(IntPredicate::ULT, jv, n, "inn")
            .unwrap();
        builder.build_conditional_branch(inn, bty, next).unwrap();
        builder.position_at_end(bty);
        // SAFETY: j < n, the host's array of n atoms.
        let ap = unsafe { builder.build_in_bounds_gep(atom_ty, atoms, &[jv], "ap") }.unwrap();
        let tp = builder.build_struct_gep(atom_ty, ap, 0, "atp").unwrap();
        let ty = builder
            .build_load(i32t, tp, "aty")
            .unwrap()
            .into_int_value();
        let isf = builder
            .build_int_compare(IntPredicate::EQ, ty, i32t.const_int(1, false), "isf")
            .unwrap();
        // SAFETY: j < N, the array's length.
        let dp = unsafe { builder.build_in_bounds_gep(f32t, buf, &[jv], "fp") }.unwrap();
        let bsym = if symid.is_some() || hv {
            ctx.append_basic_block(f, "asym")
        } else {
            bno
        };
        builder.build_conditional_branch(isf, bcp, bsym).unwrap();
        builder.position_at_end(bcp);
        let fp = builder.build_struct_gep(atom_ty, ap, 1, "afp").unwrap();
        let v = builder.build_load(f32t, fp, "av").unwrap();
        builder.build_store(dp, v).unwrap();
        or_hdr(i32t.const_int(1 << (8 + 2 * j), false));
        builder.build_unconditional_branch(next).unwrap();
        // the block testing for a symbol atom
        let bsymt = if hv {
            // a bang element: its kind bits are 0, its word 0
            builder.position_at_end(bsym);
            let bbg = ctx.append_basic_block(f, "abang");
            let bns = if symid.is_some() {
                ctx.append_basic_block(f, "anbang")
            } else {
                bno
            };
            let isb = builder
                .build_int_compare(IntPredicate::EQ, ty, i32t.const_zero(), "isb")
                .unwrap();
            builder.build_conditional_branch(isb, bbg, bns).unwrap();
            builder.position_at_end(bbg);
            builder.build_store(dp, f32t.const_zero()).unwrap();
            builder.build_unconditional_branch(next).unwrap();
            bns
        } else {
            bsym
        };
        if let Some(look) = symid {
            builder.position_at_end(bsymt);
            let bsy = ctx.append_basic_block(f, "asymlook");
            let bsk = ctx.append_basic_block(f, "asymid");
            let iss = builder
                .build_int_compare(IntPredicate::EQ, ty, i32t.const_int(2, false), "iss")
                .unwrap();
            builder.build_conditional_branch(iss, bsy, bno).unwrap();
            builder.position_at_end(bsy);
            let spp = builder.build_struct_gep(atom_ty, ap, 2, "asp").unwrap();
            let s = builder.build_load(ptrt, spp, "as").unwrap();
            let id = builder
                .build_call(look, &[s.into()], "sid")
                .unwrap()
                .try_as_basic_value()
                .basic()
                .unwrap()
                .into_int_value();
            let known = builder
                .build_int_compare(IntPredicate::SGE, id, i32t.const_zero(), "known")
                .unwrap();
            builder.build_conditional_branch(known, bsk, bno).unwrap();
            builder.position_at_end(bsk);
            let v = builder
                .build_unsigned_int_to_float(id, f32t, "sidf")
                .unwrap();
            builder.build_store(dp, v).unwrap();
            let mut bits = i32t.const_int(2 << (8 + 2 * j), false);
            if j == 0 && !hv && !wide {
                let sh = builder
                    .build_left_shift(id, i32t.const_int(16, false), "sid16")
                    .unwrap();
                bits = builder.build_or(bits, sh, "sidh").unwrap();
            }
            or_hdr(bits);
            builder.build_unconditional_branch(next).unwrap();
        }
    }
    // the kind check: floats (or the bang) by the entry's mask, a symbol atom 0 by the pair table
    builder.position_at_end(next);
    let mut hdr = builder
        .build_load(i32t, hdrp, "hdr")
        .unwrap()
        .into_int_value();
    let mut n = n;
    if hv {
        // hvcc mode: a message of one bang element is the bang (hv_sendBangToReceiver), n = 0
        let one = builder
            .build_int_compare(IntPredicate::EQ, hdr, i32t.const_int(1, false), "isb1")
            .unwrap();
        hdr = builder
            .build_select(one, i32t.const_zero(), hdr, "hdrb")
            .unwrap()
            .into_int_value();
        n = builder
            .build_select(one, i32t.const_zero(), n, "nb")
            .unwrap()
            .into_int_value();
    }
    let flh = super::queue_init::host_float_header(builder, n);
    let isfl = builder
        .build_int_compare(IntPredicate::EQ, hdr, flh, "isfl")
        .unwrap();
    let bfl = ctx.append_basic_block(f, "kfloat");
    let bpush = ctx.append_basic_block(f, "push");
    let bsel = if q.send_sel.is_empty() {
        bno
    } else {
        ctx.append_basic_block(f, "ksel")
    };
    builder.build_conditional_branch(isfl, bfl, bsel).unwrap();
    builder.position_at_end(bfl);
    let sh = builder
        .build_int_add(n, i32t.const_int(16, false), "ksh")
        .unwrap();
    let bit = builder
        .build_and(
            builder.build_right_shift(e, sh, false, "km").unwrap(),
            i32t.const_int(1, false),
            "kbit",
        )
        .unwrap();
    let takes = builder
        .build_int_compare(IntPredicate::NE, bit, i32t.const_zero(), "takes")
        .unwrap();
    builder.build_conditional_branch(takes, bpush, bno).unwrap();
    if !q.send_sel.is_empty() {
        // a linear scan of the (target, header) pairs; past 4 atoms (target, header, id) triples, the id the f32
        // bits word 0 must hold, or ANY_ID for an entry whose atom 0 is no symbol
        const ANY_ID: u32 = u32::MAX;
        let stride: u64 = if wide { 3 } else { 2 };
        let words: Vec<_> = q
            .send_sel
            .iter()
            .flat_map(|(tg, h, id)| {
                let mut e = vec![*tg, *h];
                if wide {
                    e.push(id.map_or(ANY_ID, |i| (i as f32).to_bits()));
                }
                e
            })
            .map(|w| i32t.const_int(w as u64, false))
            .collect();
        let sty = i32t.array_type(words.len() as u32);
        let sel = module.add_global(sty, None, "pdlang_send.sel");
        sel.set_linkage(Linkage::Private);
        sel.set_constant(true);
        sel.set_unnamed_addr(true);
        sel.set_initializer(&i32t.const_array(&words));
        let bloop = ctx.append_basic_block(f, "sloop");
        let bcmp = ctx.append_basic_block(f, "scmp");
        let bnext = ctx.append_basic_block(f, "snext");
        builder.position_at_end(bsel);
        builder.build_unconditional_branch(bloop).unwrap();
        builder.position_at_end(bloop);
        let k = builder.build_phi(i32t, "k").unwrap();
        let kv = k.as_basic_value().into_int_value();
        let more = builder
            .build_int_compare(
                IntPredicate::ULT,
                kv,
                i32t.const_int(q.send_sel.len() as u64, false),
                "more",
            )
            .unwrap();
        builder.build_conditional_branch(more, bcmp, bno).unwrap();
        builder.position_at_end(bcmp);
        let w = |o: u64, nm: &str| {
            let ks = if wide {
                builder.build_int_mul(kv, i32t.const_int(stride, false), "k3")
            } else {
                builder.build_left_shift(kv, i32t.const_int(1, false), "k2")
            };
            let i = builder
                .build_int_add(ks.unwrap(), i32t.const_int(o, false), "ki")
                .unwrap();
            // SAFETY: k < the entry count, so stride k + o < the table's length.
            let wp = unsafe {
                builder.build_in_bounds_gep(
                    sty,
                    sel.as_pointer_value(),
                    &[i32t.const_zero(), i],
                    "swp",
                )
            }
            .unwrap();
            builder.build_load(i32t, wp, nm).unwrap().into_int_value()
        };
        let st_ = w(0, "st");
        let sh_ = w(1, "sh");
        let a = builder
            .build_int_compare(IntPredicate::EQ, st_, t, "stq")
            .unwrap();
        let b = builder
            .build_int_compare(IntPredicate::EQ, sh_, hdr, "shq")
            .unwrap();
        let mut hit = builder.build_and(a, b, "shit").unwrap();
        if wide {
            let si = w(2, "si");
            let any = builder
                .build_int_compare(
                    IntPredicate::EQ,
                    si,
                    i32t.const_int(ANY_ID as u64, false),
                    "sany",
                )
                .unwrap();
            let w0 = builder
                .build_load(i32t, buf, "w0")
                .unwrap()
                .into_int_value();
            let idq = builder
                .build_int_compare(IntPredicate::EQ, si, w0, "sidq")
                .unwrap();
            let ok = builder.build_or(any, idq, "sidok").unwrap();
            hit = builder.build_and(hit, ok, "shit2").unwrap();
        }
        builder.build_conditional_branch(hit, bpush, bnext).unwrap();
        builder.position_at_end(bnext);
        let k1 = builder
            .build_int_add(kv, i32t.const_int(1, false), "k1")
            .unwrap();
        builder.build_unconditional_branch(bloop).unwrap();
        k.add_incoming(&[(&i32t.const_zero(), bsel), (&k1, bnext)]);
    }
    builder.position_at_end(bpush);
    let c = p(0).into_pointer_value();
    let off = |v: PointerValue<'ctx>| (st.slot_byte_off(st.index_of(v)) / CTX_SLOT_BYTES) as usize;
    let nowp = ctx_slot_ptr(builder, c, off(cl.now), "ctl_now");
    let base = ctx_slot_ptr(builder, c, off(q.base), "q_state");
    let now = builder.build_load(i32t, nowp, "now").unwrap();
    let r = builder
        .build_call(
            push,
            &[
                base.into(),
                now.into(),
                t.into(),
                p(2).into(),
                buf.into(),
                n.into(),
                hdr.into(),
            ],
            "r",
        )
        .unwrap()
        .try_as_basic_value()
        .basic()
        .unwrap();
    builder.build_return(Some(&r)).unwrap();
}

/// The ctx ABI's aliasing contract (docs/STATE-ABI.md "Aliasing"), told to LLVM on the process function `pf`, so
/// state stays in registers across samples instead of being loaded and stored around every channel store:
/// - `noalias` on its `ctx` parameter: what the function reaches through a pointer based on `ctx` (block 0's
///   slots, the block pointer words) is reached through no other pointer during the call. A block base or a
///   channel pointer is loaded from memory, so it is not based on `ctx`: no access through it changes block 0.
/// - Scoped alias metadata, one domain per process function: a scope per state block (`block_base[b]`) and one
///   for the audio channel buffers (`chans`, inputs and outputs alike: `in[c]` may be `out[k]`). Each load and
///   store whose address derives (through `getelementptr`, `phi` and `select`) from exactly one block base, or
///   only from channel pointers, gets its scope as `!alias.scope` and every other scope as `!noalias`. An access
///   whose address may come from anything else (a pointer loaded from state, a global, an argument array) is
///   left untagged, so it may alias everything, as before.
/// - One more scope, `staged`, when `pf` holds a pd-mode `tabwrite~`: the accesses `staged` lists (raw value
///   handles, eval/tabsig.rs `take_staged`), the loads and stores of the staged writes (a slot's 64 indices and 64
///   values, addressed by the sample's place in the tick), take it whatever block holds the slot, and are apart
///   from every other scope, the slot's own block's included. Sound because nothing else in `pf` that carries a
///   scope addresses a staged word: the slot's other accesses are its phase and tick words (constant words) and its
///   points (from word `pts`, at an index the readers clamp to the table and the commit takes from a staged index in
///   `0..n`), every other object's addresses stay inside its own slot, and the commit's `memset` back to -1 (a call)
///   carries no scope. So the words a sample reads and writes at fixed offsets (the clock, the writer's phase) stay
///   in registers across a run, which a staged store in one scope with them would prevent. A function without a
///   pd-mode writer gets no such scope: its metadata is unchanged.
///
/// The scopes are named after the function's symbol (its `entry_sym` prefix included), so two patches' modules
/// linked into one never share one. Code inlined into `pf` later (the queue functions) carries no scope and
/// stays conservative. No value changes: only what LLVM may assume about memory.
fn mark_process_aliasing<'ctx>(
    ctx: &'ctx Context,
    pf: FunctionValue<'ctx>,
    block_base: &[PointerValue<'ctx>],
    chans: &[PointerValue<'ctx>],
    staged: &[usize],
) {
    use inkwell::attributes::{Attribute, AttributeLoc};
    use inkwell::values::{AsValueRef, BasicValueEnum, InstructionOpcode, MetadataValue, Operand};
    use std::collections::{HashMap, HashSet};

    let noalias = Attribute::get_named_enum_kind_id("noalias");
    pf.add_attribute(
        AttributeLoc::Param(0),
        ctx.create_enum_attribute(noalias, 0),
    );

    let fname = pf.get_name().to_string_lossy().into_owned();
    let domain = ctx.metadata_node(&[ctx.metadata_string(&format!("{fname}.ctx-abi")).into()]);
    let scope = |what: &str| -> MetadataValue<'ctx> {
        ctx.metadata_node(&[
            ctx.metadata_string(&format!("{fname}.{what}")).into(),
            domain.into(),
        ])
    };
    // Class b < nb: state block b; class nb: the audio channel buffers; class nb + 1 (only with staged accesses):
    // the staged writes.
    let nb = block_base.len();
    let staged: HashSet<usize> = staged.iter().copied().collect();
    let last = if staged.is_empty() { nb } else { nb + 1 };
    let scopes: Vec<MetadataValue> = (0..nb)
        .map(|b| scope(&format!("block{b}")))
        .chain(std::iter::once(scope("audio")))
        .chain((last > nb).then(|| scope("staged")))
        .collect();
    let list = |cs: &mut dyn Iterator<Item = usize>| -> MetadataValue<'ctx> {
        let v: Vec<_> = cs.map(|c| scopes[c].into()).collect();
        ctx.metadata_node(&v)
    };
    let own: Vec<MetadataValue> = (0..=last).map(|c| list(&mut std::iter::once(c))).collect();
    let others: Vec<MetadataValue> = (0..=last)
        .map(|c| list(&mut (0..=last).filter(|&o| o != c)))
        .collect();
    let scope_kind = ctx.get_kind_id("alias.scope");
    let noalias_kind = ctx.get_kind_id("noalias");

    let mut roots: HashMap<PointerValue<'ctx>, usize> = HashMap::new();
    for (b, p) in block_base.iter().enumerate() {
        roots.insert(*p, b);
    }
    for p in chans {
        roots.insert(*p, nb);
    }
    // The one class every source of `ptr` has, or `None` (a source outside the roots, or two classes).
    let classify = |ptr: BasicValueEnum<'ctx>| -> Option<usize> {
        let mut seen: HashSet<BasicValueEnum<'ctx>> = HashSet::new();
        let mut work = vec![ptr];
        let mut class = None;
        while let Some(v) = work.pop() {
            if !seen.insert(v) {
                continue;
            }
            let BasicValueEnum::PointerValue(p) = v else {
                return None;
            };
            if let Some(&c) = roots.get(&p) {
                if class.is_some_and(|k| k != c) {
                    return None;
                }
                class = Some(c);
                continue;
            }
            let inst = p.as_instruction()?;
            // The operands an address is computed from: a GEP's base (never its indices), a select's two arms,
            // every incoming value of a phi.
            let ops: Vec<u32> = match inst.get_opcode() {
                InstructionOpcode::GetElementPtr | InstructionOpcode::BitCast => vec![0],
                InstructionOpcode::Select => vec![1, 2],
                InstructionOpcode::Phi => (0..inst.get_num_operands()).collect(),
                _ => return None,
            };
            for i in ops {
                match inst.get_operand(i) {
                    Some(Operand::Value(o)) => work.push(o),
                    _ => return None,
                }
            }
        }
        class
    };
    let mut memo: HashMap<BasicValueEnum<'ctx>, Option<usize>> = HashMap::new();
    for bb in pf.get_basic_blocks() {
        let mut it = bb.get_first_instruction();
        while let Some(inst) = it {
            it = inst.get_next_instruction();
            let addr = match inst.get_opcode() {
                InstructionOpcode::Load => 0,
                InstructionOpcode::Store => 1,
                _ => continue,
            };
            let Some(Operand::Value(p)) = inst.get_operand(addr) else {
                continue;
            };
            let c = if staged.contains(&(inst.as_value_ref() as usize)) {
                Some(nb + 1)
            } else {
                *memo.entry(p).or_insert_with(|| classify(p))
            };
            if let Some(c) = c {
                inst.set_metadata(own[c], scope_kind).unwrap();
                inst.set_metadata(others[c], noalias_kind).unwrap();
            }
        }
    }
}

pub(super) mod hostgui;

#[cfg(test)]
#[path = "pdlangblock_tests.rs"]
mod pdlangblock_tests;

#[cfg(test)]
#[path = "vreadseed_tests.rs"]
mod vreadseed_tests;

#[cfg(test)]
pub(crate) mod test_proc;

#[cfg(test)]
mod noalias_tests;

#[cfg(test)]
mod hdrtick_tests;

#[cfg(test)]
mod tickrun_tests;

#[cfg(test)]
mod osctick_tests;

#[cfg(test)]
mod phasedbl_tests;

#[cfg(test)]
mod vcftick_tests;

#[cfg(test)]
mod tabosctick_tests;

#[cfg(test)]
mod tabwrun_tests;

#[cfg(test)]
mod hiprun_tests;

#[cfg(test)]
mod hipcarrier_tests;

#[cfg(test)]
mod queuephase_tests;

#[cfg(test)]
mod sctick_tests;

#[cfg(test)]
mod fullrun_tests;

#[cfg(test)]
mod linetick_tests;

#[cfg(test)]
mod lnidle_tests;

#[cfg(test)]
mod lnrun_tests;

#[cfg(test)]
mod send_index_tests;

#[cfg(test)]
mod midi_index_tests;
