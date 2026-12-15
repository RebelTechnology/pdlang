//! The graph walk's value types (`Signal`, osc / filter instances), `adc~` keys, the signal unops and cyclone classes.

use super::pdparse;
use super::{vcf_coef_key, BinRight, FloatValue, IntValue, LogClass, MemoKey, Patch, PointerValue};
use pdlang_front::compat::{HostRules, RefusalText};
use pdlang_front::diag;
use pdlang_front::diag::{Code, Diag};
use std::rc::Rc;

// ===========================================================================
// ONE graph-walking lowering pass.
//
// `build_module_from_graph` lowers whatever the parse gives — node by node,
// inlet by inlet from the parsed edges — so `osc~`, `*~` and `dac~` are driven
// from ONE path. The two-signal `*~` form (`osc~ * osc~`) is a natural
// consequence of the graph walk.
//
// It reuses the EXISTING kernels only: `osc_sample` (byte-identical phasor+poly
// math, two true FMAs) and the plain `build_float_mul` (0 fast-math). NO new
// DSP kernel is invented; NO fast-math flags. For `test-osc.pd` the walk emits
// the committed `crates/pdlang-codegen/testdata/render-refs/pdlang_render*` refs, checked byte for
// byte by `crate::render_refs_tests`.
// ===========================================================================

/// One `osc~` instance resolved from the parse: its node index, its frequency
/// arg, the phase-accumulator stack slot allocated for it, and its phase
/// increment. Allocated once per `osc~` node in the entry block (a stateful
/// oscillator needs its own phase across samples), then sampled in the loop.
pub(super) struct OscInstance<'ctx> {
    pub(super) node_index: usize,
    pub(super) phase_ptr: PointerValue<'ctx>,
    pub(super) inc: IntValue<'ctx>,
    /// A signal-rate `phasor~` (`__phasor~f`) slot's
    /// `f2sc = (float)(2^32 / sr)` (`sPhasor_init`); `None` for every other slot.
    pub(super) f2sc: Option<FloatValue<'ctx>>,
    /// A `phasor~` or `osc~` slot under `-fcompat=libpd`
    /// (docs/DESIGN-compat.md). A `phasor~` slot takes Pd's step and output rounding: its `inc`
    /// is Pd's and its `f2sc` is `pd_conv32`. An `osc~` slot holds `PD_OSC_WORDS` (kernels.rs) words on
    /// Pd's 2^-43-cycle grid: its `inc` is the step above the low 11 bits, which live in word 2
    /// (set at init and, by a static-schedule frequency message, `RtOp::OscFreq`).
    /// `false` in hvcc mode.
    pub(super) pd: bool,
}

/// Which hardcoded filter composite a state slot belongs to.
/// Both share the internal `RPole`; `hip~` additionally owns a one-sample delay
/// (`RZero`) and a k-rate output gain.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum FilterKind {
    /// `lop~ <f>`: `RPole(x * k)`, `b = k - 1`.
    Lop,
    /// `hip~ <f>`: `RZero(RPole(x)) * g`, `b = -c`, `g = (c + 1) * 0.5`.
    Hip,
    /// `bp~ <fc> <q>`: `Biquad(x)` = hvcc `__biquad_k~f` with the
    /// folded loadbang coefficients b0, a1, a2 (b1 = b2 = 0). State and
    /// coefficients live in `FilterInstance::bq`.
    Bp,
    /// `bp~ <fc> <q>` under `-fcompat=libpd` / `pdlang`: Pd 0.56-5's `sigbp_perform` (`src/d_filter.c`,
    /// `eval::pd_bp_sample`) with `sigbp_docoef`'s coefficients (`filters::pd_bp_coefs_ir`) from the DSP rate. Its
    /// `FilterInstance::bq` holds `xm1` = Pd's `c_x1` (last), `xm2` = `c_x2` (prev), `ym1` = `ym2` = the i32 sample
    /// count in Pd's 64-sample block (the `PD_BIGORSMALL` flush of last and prev runs once per block), and `b0` /
    /// `a1` / `a2` = gain / coef1 / coef2 (`b1` / `b2` unused). `k` is the DSP rate as an f32 (`x_sr`), from which a
    /// queue-driven bp~ recomputes its coefficients from its centre-frequency cell.
    PdBp,
    /// User-facing `rpole~`: one zeroed f32 `ym` cell (`ym_ptr`), a
    /// per-SAMPLE signal coefficient (`Signal::RPoleSig`), no init constants.
    RPoleSig,
    /// User-facing `rzero~`: one zeroed f32 delay cell (`ym_ptr`).
    RZeroSig,
    /// User-facing `rzero_rev~`: one zeroed f32 delay cell (`ym_ptr`).
    RZeroRevSig,
    /// User-facing `biquad~ <fb1> <fb2> <ff1> <ff2> <ff3>`: hvcc's
    /// `__biquad_k~f` with CREATION-ARG coefficients (`biquad_args`), four zeroed
    /// cells in `FilterInstance::bq`, coefficients compile-time constants.
    BiquadArgs,
    /// `biquad~` in libpd / pdlang mode: Pd 0.56-5's `sigbiquad_perform` (direct form II
    /// with the `PD_BIGORSMALL` flush of `w`), the same four cells (`xm1` = Pd's `x_last`, `xm2` = `x_prev`; `ym1` /
    /// `ym2` unused) and `bq` holding Pd's own coefficients (`a1` = fb1, `a2` = fb2, `b0..b2` = ff1..ff3), creation
    /// args through `sigbiquad_list`; a queue-driven one reads its five cells instead (`pd_bq_coef_key`).
    PdBiquad,
    /// User-facing `cpole~`: hvcc `SignalCPole` — two zeroed f32
    /// cells `ymr` (`ym_ptr`) and `ymi` (`x1_ptr`), no init constants.
    CPole,
    /// User-facing `czero~`: two zeroed `__del1~f` cells — of the
    /// real input a (`ym_ptr`) and the imaginary input b (`x1_ptr`).
    CZero,
    /// User-facing `czero_rev~`: the same two `__del1~f` cells.
    CZeroRev,
    /// `samphold~`: two zeroed f32 cells — the control's `__del1~f`
    /// `x` (`ym_ptr`) and `SignalSamphold::s` (`x1_ptr`). No init constants.
    Samphold,
    /// `vcf~ <q>` (hvcc's libs/pd/vcf~.pd): the inner `@hv_obj __cpole~f`
    /// (two zeroed cells `ymr` / `ymi`, NO `*~ -1` on its coefficient inlets) plus the four k-rate
    /// values `FilterInstance::vc` = [min~ right (q or -1), *~ invq (1/q or -1), *~ ampcorrect, 6.28319 / sr].
    Vcf,
    /// `vcf~ <q>` under `-fcompat=libpd` / `pdlang`: Pd 0.56-5's `sigvcf_perform`
    /// (d_osc.h:131-192), one kernel (`kernels::pd_vcf_coefs` plus the recurrence in eval.rs). One slot of three
    /// words: re (`ym_ptr`), im, and the sample count in Pd's 64-sample block (the `PD_BIGORSMALL` state flush runs
    /// once per block, d_osc.h:185-188). `FilterInstance::vc[0]` is the creation q (no clamp, d_osc.c:308-321) and
    /// `k` is Pd's `c_isr = 6.28318f / sr` (d_osc.c:332); a queue-driven q's cell 0 holds the q sigvcf_ft1 stored.
    PdVcf,
    /// `lop~ <f>` under `-fcompat=libpd` / `pdlang`: Pd 0.56-5's `siglop_perf_scalar`
    /// (d_filter.c:170-196, `Signal::RPole`): `last = coef * in + (1 - coef) * last`, the `PD_BIGORSMALL` flush of
    /// `last` after each 64-sample block. One slot of [`PD_FILT_WORDS`] words: `last` (`ym_ptr`) and the sample
    /// count in Pd's block. A constant cutoff's `k` is `coef` and `g` is `1 - coef`; a queue-driven one's `k` is
    /// `x_conversion` and its cutoff (the scalar inlet's value) is read from the queue's cell every sample.
    PdLop,
    /// `hip~ <f>` under `-fcompat=libpd` / `pdlang`: Pd 0.56-5's `sighip_ft1` /
    /// `sighip_perform` (d_filter.c:38-111, `Signal::HipGain` straight on the input): `new = in + coef * last`,
    /// `out = normal * (new - last)`, the block-end flush, and `out = in` with `last = 0` when `coef >= 1`.
    /// The [`PD_FILT_WORDS`] slot of `PdLop`. A constant cutoff's `k` is `coef` and `g` is `normal`; a queue-driven
    /// one's `k` is Pd's `x_sr` (f32).
    PdHip,
    /// libpd / pdlang mode only (hvcc has no `slop~`): vanilla Pd 0.56-5's `slop_tilde_perform` (`src/d_filter.c`), the
    /// slewing low-pass, as a `Signal::CFilt` of six inputs (`ins` = the six signal inlets in Pd's order: input,
    /// frequency, negative limit, negative frequency, positive limit, positive frequency) and one output. The slot is
    /// the [`PD_FILT_WORDS`] one of `PdLop` (`last`, the sample count in Pd's block, the `PD_BIGORSMALL` flush of
    /// `last` after each 64-sample block); `k` is `x_coef = (2 * 3.14159) / sr`, taken once at dsp time.
    PdSlop,
    /// libpd / pdlang mode only: a `lop~` whose cutoff inlet 1 has a signal connection, Pd 0.56-5's `siglop_perf_vector`
    /// (`src/d_filter.c`) as a `Signal::CFilt` of two inputs (`ins` = the input and the cutoff signal) and one output.
    /// Each sample forms `coef = clamp(cutoff * x_conversion, 0, 1)` and `last = coef * in + (1 - coef) * last`, then
    /// the block-end `PD_BIGORSMALL` flush of `last`. The slot is the [`PD_FILT_WORDS`] one of `PdLop`; `k` is
    /// `x_conversion = (2 * 3.14159) / sr`, taken once at dsp time. The creation argument is the cutoff's scalar, unused
    /// while a signal is connected.
    PdLopSig,
    /// `rpole~` under `-fcompat=libpd` / `pdlang`: Pd 0.56-5's `sigrpole_perform`
    /// (`Signal::RPoleSig`): `last = last * coef + in`, the `PD_BIGORSMALL` flush of `last` after each 64-sample
    /// block. The [`PD_FILT_WORDS`] slot of `PdLop` (`ym_ptr`), no init constants.
    PdRPole,
    /// `cpole~` under `-fcompat=libpd` / `pdlang`: Pd 0.56-5's `sigcpole_perform`
    /// (`Signal::CFilt`), the `PD_BIGORSMALL` flush of both state words after each 64-sample block. One slot of
    /// [`PD_CFILT_WORDS`] words: `lastre` (`ym_ptr`), `lastim` (`x1_ptr`) and the sample count in Pd's block.
    PdCPole,
    /// `czero~` under `-fcompat=libpd` / `pdlang`: Pd 0.56-5's `sigczero_perform`
    /// (no flush): the two zeroed cells of `CZero` (`lastre` = the previous re input, `lastim` the previous im).
    PdCZero,
    /// `czero_rev~` under `-fcompat=libpd` / `pdlang`: Pd 0.56-5's
    /// `sigczero_rev_perform` (no flush), the two cells of `CZero`.
    PdCZeroRev,
    /// A libpd / pdlang-mode `fexpr~` (`Signal::Fexpr`): one slot of
    /// `sigexpr::FexprBox::words` words, zeroed at init: 0 = the ring position (i32), then one ring of the box's
    /// history depth per `$x` inlet and `$y` expression it reads (f32). No constants, no flush.
    PdFexpr,
    /// The run-time copy of a libpd / pdlang-mode table a message-driven
    /// `tabwrite~` writes (keyed by the writer's node): one slot of `eval::tabsig::TABW_BUF + n` words (the
    /// writer's phase, its place in Pd's tick, the tick's staged writes, then the table's `n` points). Its readers
    /// read it (`Signal::TabRead`), the writer records into it (`eval::tabsig::tabw_sample`).
    /// An hvcc-mode writer's table takes the same slot (word 0 its head, the points from `TABW_BUF`; the tick and
    /// staged words unused), recorded by `eval::tabsig::hv_tabw_sample`.
    PdTab,
    /// A libpd / pdlang-mode `tabosc4~` (`Signal::TabOsc`): one slot of
    /// `eval::tabsig::TABOSC_WORDS` words (Pd's `x_phase`, the running `dphase`, the place in Pd's tick, `x_conv`),
    /// zeroed at init, then `x_conv = 1.0f / sr`.
    PdTabOsc,
    /// A libpd / pdlang-mode `tabplay~` (`Signal::TabPlay`): one slot of
    /// `eval::tabsig::TABPLAY_WORDS` words (Pd's `d_phase` and `x_limit`, i32), the phase 0x7fffffff (not playing)
    /// and the limit 0 at init, as `tabplay_tilde_new`.
    PdTabPlay,
}

/// The words of a pd-mode `lop~` / `hip~` slot: 0 = `last` (f32), 1 = the sample count in
/// Pd's 64-sample block (i32, 0..63).
pub(super) const PD_FILT_WORDS: usize = 2;

/// The words of a pd-mode `cpole~` slot (`FilterKind::PdCPole`): 0 = `lastre`, 1 = `lastim`
/// (f32), 2 = the sample count in Pd's 64-sample block (i32, 0..63).
pub(super) const PD_CFILT_WORDS: usize = 3;

impl FilterKind {
    /// The lop~ / hip~ / bp~ composites with init-time coefficients. The user filters (`rpole~`, ...) carry no k-rate constants.
    pub(super) fn is_composite(self) -> bool {
        matches!(self, FilterKind::Lop | FilterKind::Hip | FilterKind::Bp)
    }
}

/// The per-`bp~` biquad: hvcc `SignalBiquad_k` HV_SIMD_NONE —
/// four zero-initialised f32 state slots (`sBiquad_k_init`: xm1 = xm2 = ym1 =
/// ym2 = 0) and the five coefficients, read every sample by
/// `y = b0*x + b1*xm1 + b2*xm2 - a1*ym1 - a2*ym2`.
pub(super) struct BiquadState<'ctx> {
    pub(super) xm1: PointerValue<'ctx>,
    pub(super) xm2: PointerValue<'ctx>,
    pub(super) ym1: PointerValue<'ctx>,
    pub(super) ym2: PointerValue<'ctx>,
    pub(super) b0: FloatValue<'ctx>,
    pub(super) b1: FloatValue<'ctx>,
    pub(super) b2: FloatValue<'ctx>,
    pub(super) a1: FloatValue<'ctx>,
    pub(super) a2: FloatValue<'ctx>,
}

/// One filter-composite instance (`lop~`, `hip~`).
/// All state is alloca'd in the entry block in ONE place (state allocation
/// is kept centralised), zeroed, and persists across blocks for the render:
/// - `ym_ptr`: the RPole feedback slot (hvcc `sRPole_init` `ym = 0.0f`);
/// - `x1_ptr`: hip~ only — the one-sample-delay slot of hvcc's `rzero~`
///   (`pd @hv_obj __del1~f`, `sDel1_init` `x = 0.0f`).
///
/// Coefficients are computed ONCE at init from the runtime sample rate, in
/// hvcc's f32 control-chain order (see `build_module_from_graph`):
/// - lop~: `k = max(min(fc * (6.28319f / sr), 1), 0)` (`Some`), `b = k - 1`, `g = None`;
/// - hip~: `c = max(min(1 - (max(fc,1) * 6.28319f) / sr, 1), 0)`, `k = None` (raw
///   x into the RPole), `b = c * -1`, `g = Some((c + 1) * 0.5)`.
pub(super) struct FilterInstance<'ctx> {
    pub(super) kind: FilterKind,
    pub(super) ym_ptr: PointerValue<'ctx>,
    pub(super) k: Option<FloatValue<'ctx>>,
    pub(super) b: FloatValue<'ctx>,
    pub(super) x1_ptr: Option<PointerValue<'ctx>>,
    pub(super) g: Option<FloatValue<'ctx>>,
    /// bp~ only: the biquad's four state slots + five coefficients.
    /// For a bp~ slot `ym_ptr` is the same cell as `bq.ym1` and `b` is `bq.a1`
    /// (kept so the shared table stays one shape; the Biquad eval reads `bq`).
    pub(super) bq: Option<BiquadState<'ctx>>,
    /// vcf~ only — its three COMPILE-TIME k-rate values [min~ right, *~ invq, *~ ampcorrect]
    /// (f32 constants folded from the creation q, `vcf_q_values`); the sr-dependent `6.28319 / sr` is `k`
    /// (persisted to a ctx slot like every init-time value). See `FilterKind::Vcf`, `vcf_coef_key`.
    pub(super) vc: Option<[FloatValue<'ctx>; 3]>,
    /// `FilterKind::PdTab` only: the word index, from `pts_ptr`, of the table's first point. It is
    /// `eval::tabsig::TABW_BUF` when the points follow the header in one slot (`pts_ptr` == `ym_ptr`), and 0
    /// when the points are their own ctx block (`pts_ptr` the points block's base); `TABW_BUF` for every other
    /// kind.
    pub(super) tabw_pts: u64,
    /// `FilterKind::PdTab` only: `Some(base)` the base a point is addressed from (its index plus `tabw_pts`)
    /// when it differs from `ym_ptr` — the points block's base of a split written table (docs/DESIGN-memory.md
    /// 2.3, B2); `None` means the points follow the header from `ym_ptr`. `None` for every other kind.
    pub(super) pts_ptr: Option<PointerValue<'ctx>>,
}

/// Where a pd-mode `tabreceive~` ([`Signal::TabRecv`]) takes the points of its table from. Pd's `tabsend~` writes the
/// table once per tick at its place in the DSP order, and a `tabreceive~` copies it once per tick at its own, so the
/// receiver sees this tick's samples when the sender runs first and the previous tick's when it runs after.
#[derive(Clone)]
pub(super) enum TabFeed {
    /// Nothing writes the table: its load-time points (a constant global).
    Table,
    /// A `tabsend~` runs before the receiver: the sender's input at the same sample, flushed as `tabsend~` stores it.
    Direct(Rc<Signal>),
    /// A `tabsend~` runs after the receiver: the point the sender stored one tick ago (the table's load-time points
    /// on the first tick), a previous-block ring the sample start seeds into the memo (`eval::tabsig::tabrecv_ring_key`).
    Ring,
}

/// A signal expression the graph walk lowers per sample: the value feeding one
/// `dac~` inlet (or one `*~` inlet), resolved from the parsed edges. Each node
/// carries its **source node index** so evaluation can be MEMOISED per node:
/// a node produces ONE value per sample, shared by every outgoing edge (correct
/// Pd dataflow — a fan-out is one computation, not one per consumer). Getting
/// this wrong double-advances a shared `osc~`'s phase. Evaluated in the inner
/// loop by `eval_node`.
#[derive(Clone)]
pub(super) enum Signal {
    /// The output of an `osc~` node: `(source node index, OscInstance index)`.
    Osc(MemoKey, usize),
    /// A `sig~` node — a constant → signal SOURCE: `(source node index,
    /// constant)`. Unlike a binop it has NO signal inlet and NO left operand;
    /// unlike `osc~` it has NO phase accumulator (no per-sample state). It just
    /// emits its creation-arg constant (no-arg default 0.0, matching hvcc's
    /// `sig~`/`__var_k~f`) on every sample as a plain `ConstantFP` — no kernel
    /// call, no arithmetic, 0 fast-math. It is a leaf like `osc~` but
    /// constant, so it can feed a `dac~` inlet directly OR be the second signal
    /// of a binop (resolved through the same `resolve_signal` path).
    Sig(MemoKey, f32),
    /// A `*~` node: `(source node index, left signal, right operand)`. Left is
    /// always a signal; right is a scalar creation-arg or a second signal.
    Mul(MemoKey, Rc<Signal>, BinRight),
    /// A `+~` node — the sibling binop of `*~`. `(source node index, left
    /// signal, right operand)`. Same shape as `Mul`: left is always a signal,
    /// right is a scalar creation-arg (`+~ <k>`) or a second signal (two-signal
    /// `+~`). Lowered to a plain `fadd` (0 fast-math), not a new kernel.
    Add(MemoKey, Rc<Signal>, BinRight),
    /// A `-~` node — the non-commutative sibling binop. `(source node index,
    /// left signal, right operand)`. Same shape as `Mul`/`Add`: left (inlet 0)
    /// is always a signal, right is a scalar creation-arg (`-~ <k>`) or a second
    /// signal on inlet 1 (two-signal `-~`). Lowered to a plain `fsub` (0 fast-math) — `left - right`; ORDER matters (a − b ≠ b − a). This
    /// matches hvcc's `__hv_sub_f` (`bIn0 - bIn1`), no new kernel.
    Sub(MemoKey, Rc<Signal>, BinRight),
    /// A `/~` node — the non-commutative sibling binop. `(source node index,
    /// left signal, right operand)`. Same shape as `Mul`/`Add`/`Sub`: left
    /// (inlet 0) a signal, right a scalar creation-arg (`/~ <k>`) or a second
    /// signal on inlet 1. Lowered to a plain `fdiv` (0 fast-math) —
    /// `left / right`, ORDER matters — WRAPPED in a divide-by-zero guard
    /// `right == 0 ? 0 : left/right` to MATCH hvcc's `__hv_div_f` scalar path
    /// (`(bIn1 != 0.0f) ? (bIn0/bIn1) : 0.0f`, compiled `-DHV_SIMD_NONE` by the
    /// harness; the SIMD paths produce the identical 0-on-zero value via a mask).
    /// This is parity-matching hvcc, NOT an invented guard — a plain fdiv
    /// would diverge wherever the divisor sample crosses zero. No new kernel.
    Div(MemoKey, Rc<Signal>, BinRight),
    /// A `max~` node — a comparison-min/max binop
    /// (not arithmetic). `(source node index, left signal, right operand)`. Same
    /// operand shape as `Mul`/`Add` (left inlet 0 a signal; right a scalar
    /// creation-arg `max~ <k>` or a second signal on inlet 1). Lowered to a call
    /// to the `llvm.maxnum.f32` intrinsic — NOT an `fcmp ogt + select`. hvcc maps
    /// `max~` → `SignalMath` "max" (`PdBinopObject.py`), and on the `HV_SIMD_NONE`
    /// path the harness compiles `__hv_max_f(bIn0,bIn1)` = `hv_max_f` = `fmaxf`
    /// (`HvUtils.h`). `llvm.maxnum.f32` is the exact LLVM equivalent of `fmaxf`:
    /// it returns the non-NaN operand when one argument is NaN (and the standard
    /// says −0 < +0 for the ordering), which a naive `fcmp ogt`+`select` does NOT
    /// (it propagates NaN and mishandles signed zero). hvcc mode matches hvcc, so the
    /// intrinsic, not a compare-select. Commutative (`max(a,b)==max(b,a)`), 0
    /// fast-math, no new kernel.
    Max(MemoKey, Rc<Signal>, BinRight),
    /// A `min~` node — the sibling comparison-min/max binop. `(source node index,
    /// left signal, right operand)`. Identical operand shape; lowered to a call
    /// to `llvm.minnum.f32` — the LLVM equivalent of hvcc's `fminf` (`__hv_min_f`
    /// → `hv_min_f` → `fminf`, `HV_SIMD_NONE`), non-NaN-propagating, NOT an
    /// `fcmp olt + select`. Commutative, 0 fast-math, no new kernel.
    Min(MemoKey, Rc<Signal>, BinRight),
    /// libpd / pdlang mode: a vanilla `max~` — `(node index, left signal = inlet 0, right operand)`, the operand shape
    /// of [`Signal::Max`]. Pd's kernels are a compare and a select (`src/d_arithmetic.c` `max_perf8` / `scalarmax_perf8`:
    /// `f > g ? f : g`), and libpd's `-ffast-math` build orders each as one `maxps` / `maxss`, read off its object
    /// (`d_arithmetic.o`): two signals give `r > l ? r : l` (inlet 0's value on a tie or a NaN on either side), a
    /// scalar right operand `l > k ? l : k` (the scalar's). The scalar is the creation argument, or the right inlet's
    /// float when no signal is connected there: with an argument the inlet is a float inlet, without one an
    /// unconnected signal inlet, whose one-sample input makes `any_binop_dsp` (`src/d_arithmetic.c`) pick the scalar
    /// routine too. Lowered to that `fcmp ogt` and `select`: Pd's value for a NaN and a signed zero, with no libm call
    /// on any target (the M4F has no min / max instruction, so `llvm.maxnum.f32` is newlib's `fmaxf` there). No
    /// fast-math flag in libpd mode. The fourth field is pdlang mode's `minmax-nm` deviation: `nnan nsz` on the
    /// compare and the select, so LLVM may pick the target's own min / max instruction (Cortex-M7 `vmaxnm`); it then
    /// differs from Pd only for a NaN or a signed zero. The fifth: the right operand, a `BinRight::Signal`, is the
    /// value cell of the floats sent to a right inlet with no signal connection (the message-driven `sig~` the
    /// front end puts there, [`resolve::PD_SCALAR_RIGHT_TAG`](super::resolve::PD_SCALAR_RIGHT_TAG)), so it takes the
    /// scalar order.
    PdMax(MemoKey, Rc<Signal>, BinRight, bool, bool),
    /// libpd / pdlang mode: a vanilla `min~`, as [`Signal::PdMax`] with `fcmp olt` (`min_perf8` / `scalarmin_perf8`):
    /// two signals `r < l ? r : l`, a scalar right operand `l < k ? l : k`. The last two fields are `PdMax`'s.
    PdMin(MemoKey, Rc<Signal>, BinRight, bool, bool),
    /// A `pow~` node.
    /// `(source node index, left signal = the base, right operand = the exponent)`: the same operand shape as `Max` / `Min`
    /// (left inlet 0 a signal; right a scalar `pow~ <k>` argument or a signal on inlet 1). pd2hv's `pow~` is heavy `pow`
    /// (PW01), hv2ir's `__pow~f` (PW05-PW07), and on `HV_SIMD_NONE` `__hv_pow_f` is `*bOut = hv_pow_f(bIn0, bIn1)` =
    /// libm `powf(a, b)` with NO guard on either operand (PW11 PW12; the CONTROL `pow` is the one with `(f > 0) ? .. : 0`,
    /// PW14). Lowered to the `llvm.pow.f32` intrinsic (libm / LLVM intrinsics, never hvcc's own approximation), which
    /// is a `powf` call in every object. 0 fast-math, no new kernel. NOT commutative.
    Pow(MemoKey, Rc<Signal>, BinRight),
    /// libpd / pdlang mode only (hvcc has no `log~`): vanilla Pd 0.56-5's signal `log~` (`src/d_arithmetic.c`
    /// `log_tilde_perform`, `log_tilde_perform_scalar`, `log_tilde_perform_reversescalar`). `(source node index, left
    /// signal = the value, right operand = the base, which class of `log~` it is)`. Lowered by
    /// `kernels::pd_log_tilde_f32`: double `log`, one rounding to float, `-1000` for a value <= 0 (the reverse class:
    /// below 0, or a base <= 1). [`LogClass`] says which of Pd's three perform routines the inlets select.
    LogBin(MemoKey, Rc<Signal>, BinRight, LogClass),
    /// libpd / pdlang mode only: vanilla Pd 0.56-5's signal `pow~` (`src/d_arithmetic.c` `pow_tilde_perform` and its
    /// scalar form). `(source node index, left signal = the base, right operand = the exponent)`, the operand shape of
    /// [`Signal::Pow`]. Lowered by `kernels::pd_pow_tilde_f32`: Pd's guard (`0 ^ negative` and a negative base to a
    /// non-integer exponent give 0) around a double `pow` rounded once to float. hvcc mode keeps [`Signal::Pow`].
    PdPow(MemoKey, Rc<Signal>, BinRight),
    /// hvcc's cyclone comparison binops (`PdBinopObject
    /// __PD_HEAVY_DICT_CYCLONE`: `lessthan~` `<~` ... `notequals~`, also spelled
    /// `cyclone/…`) and the cyclone bitwise abstractions (`libs/cyclone/bitand~.pd` =
    /// `__bit_and~f`, `bitor~` = `__bit_or~f`, `bitxor~` = `__exc_or~f`). `(source node
    /// index, op, left signal, right operand)`: the same operand shape as `Max` /
    /// `Min`. HV_SIMD_NONE (HvMath.h): `(a OP b) ? 1.0f : 0.0f` (ordered fcmp; `!=` is
    /// C's unordered-or-not-equal) and `(float) ((int) a OP (int) b)` (fptosi, the
    /// integer op, sitofp). 0 fast-math, no new kernel.
    Cmp(MemoKey, CmpOp, Rc<Signal>, BinRight),
    /// `libs/cyclone/bitnot~.pd` = `__bit_not~f`: `(float) ~((int) x)`.
    BitNot(MemoKey, Rc<Signal>),
    /// hvcc's `__atan2~f` — `(memo key, left = inlet 0, right =
    /// inlet 1)`. HV_SIMD_NONE (HvMath.h:236, HvUtils.h:250) `atan2f(bIn0, bIn1)`: a
    /// `nobuiltin` call to the target libm's `atan2f`. `libs/cyclone/atan2~.pd`
    /// passes its left inlet~ to inlet 0; `cartopol~.pd` passes `(im, re)`.
    Atan2(MemoKey, Rc<Signal>, Rc<Signal>),
    /// A standalone `phasor~ <f>` node — a constant-frequency
    /// SOURCE: `(source node index, phase-slot index)`. hvcc reduces a
    /// `phasor~` with nothing on inlet 0 to `__phasor_k~f` (`HLangPhasor.py`),
    /// whose `HV_SIMD_NONE` kernel (`HvSignalPhasor.h`) is
    /// `out = bitcast<f32>((phase>>9)|0x3F800000) - 1.0f; phase += inc;` with
    /// `phase` zeroed and `inc = (int32)(f*(2^32/sr))` at init
    /// (`HvSignalPhasor.c` `sPhasor_k_init`/`sPhasor_k_updateFrequency`). It
    /// owns its own uint32 phase slot (interned in the same per-node slot table
    /// as `osc~`), and emits the ramp WITHOUT osc~'s polynomial (`phasor_sample`).
    Phasor(MemoKey, usize),
    /// An INTERNAL unary floor — `(memo key, input signal)`.
    /// NOT a user-facing object: it exists only as the inner node of the
    /// hardcoded `wrap~` composite, mirroring hvcc's `wrap~.pd` body
    /// `pd @hv_obj __floor~f`. hvcc's `__floor~f` (`SignalMath.py` →
    /// `__hv_floor_f`) on the harness's `HV_SIMD_NONE` path is
    /// `hv_floor_f(bIn)` = `floorf` (`HvMath.h`, `HvUtils.h`). Lowered to a call
    /// to the `llvm.floor.f32` intrinsic — the exact LLVM equivalent of `floorf`
    /// — NOT an `fptosi`/`sitofp` round-trip (wrong toward −∞ for negatives and
    /// out of range for |x| ≥ 2^31). 0 fast-math.
    Floor(MemoKey, Rc<Signal>),
    /// An INTERNAL stateful one-pole IIR — `(lop~ node index,
    /// lop slot index, input signal)`. NOT a user-facing object (`rpole~` in a
    /// patch is still an unknown driver): it exists only as the body of the
    /// hardcoded `lop~` composite, mirroring hvcc's `lop~.pd` signal path
    /// `inlet~ -> *~ k -> pd @hv_obj __rpole~f (right inlet = k - 1) -> outlet~`.
    /// The `*~ k` is folded into this node (its right inlet is a control-rate
    /// constant `sVarf` read every sample, so it is a k-rate scalar multiply by
    /// an init-time value): per sample `g = x * k; y = g - b * ym; ym = y;`
    /// (hvcc `__hv_rpole_f` HV_SIMD_NONE `*bOut = bIn0 - bIn1 * o->ym; o->ym =
    /// *bOut;`, `sRPole_init` `ym = 0.0f`), with `k`/`b = k - 1` computed ONCE
    /// in the entry block from the runtime sample rate (`FilterInstance`). pdlang's
    /// first per-sample FEEDBACK kernel: one f32 state slot per lop~ node, one
    /// load + one store per sample, plain `fmul`/`fsub` (no fma, 0 fast-math).
    /// REUSED by `hip~`, whose RPole input is the RAW x
    /// (`FilterInstance::k == None`, no pre-multiply) with `b = -c`; the memo
    /// key is then a synthetic `hip_inner_key` (the hip~ index is the gain's).
    RPole(MemoKey, usize, Rc<Signal>),
    /// An INTERNAL fused `rzero~` with `a = 1` — `(memo key,
    /// filter slot index, input signal)`. NOT user-facing (`rzero~` in a patch
    /// is still an unknown driver). hvcc's `rzero~.pd` is
    /// `x -> -~ left; x -> pd @hv_obj __del1~f -> *~ (right = sig~ 1) -> -~ right`,
    /// i.e. `z = x - del1(x) * 1`. `__hv_del1_f` HV_SIMD_NONE is
    /// `*bOut = o->x; o->x = bIn0;` with `sDel1_init` `o->x = 0.0f`, so per
    /// sample: `d = load x1; store x -> x1; z = x - d`. hvcc's generated C keeps
    /// the `* 1.0f` as a real `__hv_mul_f`; it is an exact IEEE identity for
    /// every non-signalling input (and gcc -O2 folds it), so it is omitted. One
    /// f32 slot per hip~, one load + one store per sample, plain `fsub`.
    RZero(MemoKey, usize, Rc<Signal>),
    /// The `hip~` OUTPUT node — `(hip~ node index, filter slot
    /// index, input signal)`: the abstraction's final `*~` whose right inlet is
    /// the init-time constant gain `g = (c + 1) * 0.5` read every sample
    /// (`__hv_varread_f` + `__hv_mul_f(z, g)`), i.e. `out = z * g`. Plain fmul.
    HipGain(MemoKey, usize, Rc<Signal>),
    /// A `noise~` SOURCE — `(noise~ node index, noise slot
    /// index)`. hvcc's `noise~.pd` body is `var x (int) -> __mul~i (16807) ->
    /// __cast~if -> __mul~f (4.65661e-10) -> outlet~`, with the `__mul~i` output
    /// also written back by `vario x`. HV_SIMD_NONE (generated C):
    ///   s = varread(x); s = s * 16807 (int, wraps); out = (float)s * 4.65661e-10f;
    ///   varwrite(x, s)
    /// so the FIRST output sample already uses the post-multiply state. One i32
    /// state slot per noise~, initialised to `hv_noise_init_state(seed)` (the
    /// folded loadbang `random` chain, in effect from sample 0).
    Noise(MemoKey, usize),
    /// An INTERNAL control-coefficient biquad — `(bp~ node
    /// index, filter slot index, input signal)`. NOT user-facing (`biquad~` in a
    /// patch is still an unknown driver): it is the body of the hardcoded `bp~`
    /// composite, mirroring hvcc's `bp~.pd` `inlet~ -> pd @hv_obj biquad ->
    /// outlet~`, which `HLangBiquad.reduce` turns into `__biquad_k~f` (all five
    /// coefficient inlets control-rate). `__hv_biquad_k_f` HV_SIMD_NONE:
    ///   y = b0*x + b1*xm1 + b2*xm2 - a1*ym1 - a2*ym2;
    ///   xm2 = xm1; xm1 = x; ym2 = ym1; ym1 = y;
    /// evaluated left-to-right in f32 (plain fmul/fadd/fsub, no fma, 0 fast-math). Four f32 state slots per bp~, coefficients folded at init.
    Biquad(MemoKey, usize, Rc<Signal>),
    /// A DELAYED signal `r~` read — `(r~ node index, var slot)`.
    /// hvcc schedules this `__varread~f` before the var's `__varwrite~f` in the
    /// same sample (see `SendRecvPlan`), so it yields the value the `s~` input
    /// had on the PREVIOUS sample (slot zero-initialised, `sVarf_init(.., 0.0f)`).
    /// Lowered as one load of a centralised f32 slot at the START of each sample
    /// (pre-seeded into the per-sample memo) and one store of the `s~` input at
    /// the END of the sample. An ALIAS `r~` (read after write) has no variant:
    /// it resolves directly to the `s~` input signal.
    VarRead(MemoKey, usize),
    /// One output port of a block unit (`lower/unit.rs`): `(unit node index, port)`. A leaf: the segment that reads it
    /// loads `unit<K>_out<P>[tick]` at the sample start and seeds the memo under [`unit_out_key`].
    UnitOut(usize, usize),
    /// hvcc's `__fma~f` (see `FmaPlan`) — `(add memo key, a, b,
    /// c)` = `fmaf(a, b, c)`: a `*~` (`a` times `b`, `b` a scalar arg or a
    /// signal) fused into the `__add~f` it alone feeds, `c` that add's other
    /// input (a signal, or the `+~ k` scalar). Lowered to ONE `llvm.fma.f32`
    /// call (one rounding, = HV_SIMD_NONE `hv_fma_f` = `fmaf`), never a
    /// fast-math / `contract` flag. Memoised under the ADD's key.
    Fma(MemoKey, Rc<Signal>, BinRight, BinRight),
    /// libpd / pdlang mode: a vanilla `clip~` whose bounds may be in either order — `(node index, input, lower, upper)`,
    /// each bound its creation argument or the value cell of the message-driven `sig~` that takes the floats sent to
    /// its inlet. Pd's `clip_perform` is `CLIP_DO(f, lo, hi) = f < lo ? lo : f > hi ? hi : f` (`src/d_math.c` 38-39);
    /// libpd's `-ffast-math` build of it computes `lo <= f ? (f < hi ? f : hi) : lo` (`minss` / `minps` under a
    /// `comiss` / `cmpleps` mask), which this lowers to two ordered compares and two selects: the same value for every
    /// input, a NaN input giving `lo`. Every pd-mode `clip~` lowers to it; the `max(min(f, hi), lo)` nest (`Max` over
    /// `Min`, hvcc mode's) gives `lo` for an input at or over `lo` when `lo > hi`, and may differ for a NaN or a zero.
    /// The last field is pdlang mode's `minmax-nm` deviation (`nnan nsz` on both compares and selects), as
    /// [`Signal::PdMax`]'s.
    PdClip(MemoKey, Rc<Signal>, BinRight, BinRight, bool),
    /// hvcc's SignalMath unary objects — `(memo key, op, input)`.
    /// `abs~` / `exp~` / `q8_sqrt~` are pd2hv one-object abstractions
    /// (`libs/pd/abs~.pd:5` `pd @hv_obj __abs~f`, `exp~.pd:7` `__exp~f`,
    /// `q8_sqrt~.pd:7` `__sqrt~f`; HLangUnop.py:42-44). HV_SIMD_NONE
    /// (HvMath.h:273 / :298 / :314-332) -> `hv_sqrt_f` / `hv_abs_f` / `hv_exp_f`
    /// = `sqrtf` / `fabsf` / `expf` (HvUtils.h:251-253), confirmed as
    /// `__hv_abs_f` / `__hv_exp_f` / `__hv_sqrt_f` calls in hvcc's generated
    /// `process()`. Lowered to `llvm.fabs.f32` / `llvm.exp.f32` (target libm
    /// `expf`) / `llvm.sqrt.f32`, 0 fast-math. Also `cos~`'s inner `abs~`.
    Unary(MemoKey, UnOp, Rc<Signal>),
    /// hvcc's `sqrt~` — `(sqrt~ node index, input)`. NOT `q8_sqrt~`:
    /// `libs/pd/sqrt~.pd` is `x -> pd @hv_obj __gt~f (right = sig~ 0)`,
    /// `x -> pd @hv_obj __sqrt~f`, both into `pd @hv_obj __and~f` (left = the
    /// comparison, right = the root). hvcc emits the `@hv_obj` kernels and NOT
    /// the `__gt~f` sub-canvas's vanilla fallback body (generated C:
    /// `__hv_zero_f; __hv_gt_f(x, 0); __hv_sqrt_f(x); __hv_and_f(gt, s)`).
    /// HV_SIMD_NONE (HvMath.h): `gt = (x > 0) ? 1.0f : 0.0f`; `s = sqrtf(x)`;
    /// `and`: `(gt == 0 || s == 0) ? 0.0f : (gt == 1 ? s : ..)` — a SELECT on a
    /// 1.0/0.0 mask, NOT a bitwise and (only the SIMD paths use an all-ones bit
    /// mask). Lowered as `fcmp ogt x, 0`, `llvm.sqrt.f32`, `fcmp oeq s, 0`,
    /// `select(gt && !(s == 0), s, +0.0)`, 0 fast-math.
    SqrtPos(MemoKey, Rc<Signal>),
    /// hvcc's `q8_rsqrt~` — `(node index, input)`. UNMASKED
    /// reciprocal square root: `libs/pd/q8_rsqrt~.pd` is a single
    /// `pd @hv_obj __rsqrt~f`, HV_SIMD_NONE `__hv_rsqrt_f(x) = 1.0f/hv_sqrt_f(x)`
    /// = `1.0f/sqrtf(x)` (HvMath.h:277-287, HvUtils.h `hv_sqrt_f`=`sqrtf`). No
    /// guard: +inf at 0, NaN for a negative (hvcc does not mask it). Lowered as
    /// `llvm.sqrt.f32` then `fdiv 1.0, s`, 0 fast-math. NOT the compat<55
    /// table approximation; pd modes use the masked `RSqrtPd` instead (Pd's
    /// `sigrsqrt` is ONE class guarding `f<=0`).
    RSqrtRaw(MemoKey, Rc<Signal>),
    /// hvcc's masked `rsqrt~` — `(node index, input)`. `libs/pd/rsqrt~.pd` is
    /// masked exactly like `sqrt~.pd` but over `__rsqrt~f`: `gt = __gt~f(x, 0)`,
    /// `r = __rsqrt~f(x) = 1/sqrtf(x)`, `out = __and~f(gt, r)` =
    /// `(gt==0 || r==0) ? 0 : r`. Lowered as `fcmp ogt x, 0`, `llvm.sqrt.f32`,
    /// `fdiv 1.0, s`, `fcmp une r, 0`, `select(gt && r!=0, r, +0.0)`, 0
    /// fast-math, like `Signal::SqrtPos`.
    RSqrtPos(MemoKey, Rc<Signal>),
    /// Vanilla Pd's `rsqrt~` / `q8_rsqrt~` in the pd modes — `(node index,
    /// input)`. Pd's `sigrsqrt_perform` (d_math.c, compat>=55) is
    /// `f <= 0 ? 0 : 1./sqrt(f)`: a double sqrt and divide rounded once to float
    /// (the `-ffast-math` libpd.a: `cvtps2pd`, `sqrtpd`, `divpd`, `cvtpd2ps`, then
    /// `cmpltps 0 < f` + `andps`). Lowered as `fpext`, `llvm.sqrt.f64`,
    /// `fdiv double 1.0`, `fptrunc`, then `RSqrtPos`'s mask (NaN, +-0 and
    /// negatives give +0); under `-fprecision=single` the whole of `RSqrtPos`.
    RSqrtPd(MemoKey, Rc<Signal>),
    /// hvcc's user-facing `rpole~` — `(rpole~ node index, own state
    /// slot, x, coefficient)`. `libs/pd/rpole~.pd`: left `inlet~` (x) ->
    /// `pd @hv_obj __rpole~f` inlet 0; right `inlet~` (a) -> `*~ -1` -> inlet 1.
    /// Generated C: `__hv_neg_f(a)` (HV_SIMD_NONE `bIn * -1.0f`) then
    /// `__hv_rpole_f(x, b)` = `y = x - b * ym; ym = y` (HvSignalRPole.h, NONE),
    /// `ym = 0` at init. With NOTHING on the right inlet hvcc wires the ZERO
    /// buffer straight into inlet 1 (no neg): `coef == None` => `b = +0.0`.
    /// The creation arg is ignored (measured). Plain fmul/fsub, 0 fast-math.
    RPoleSig(MemoKey, usize, Rc<Signal>, Option<Rc<Signal>>),
    /// hvcc's user-facing `rzero~` / `rzero_rev~` — `(node index,
    /// own delay slot, x, coefficient, reversed)`. `__hv_del1_f` NONE:
    /// `d = o->x; o->x = x` (`x = 0` at init). `rzero~.pd`: `z = x - d * a`;
    /// `rzero_rev~.pd`: `z = d - x * a` (`__hv_mul_f` then `__hv_sub_f`, no fms:
    /// the mul feeds the sub's RIGHT inlet). With nothing on the right inlet
    /// hvcc drops the `*~` (and so the `-~`'s right operand): rzero~ outputs `x`,
    /// rzero_rev~ outputs `d` (generated C). Creation arg ignored (measured).
    RZeroSig(MemoKey, usize, Rc<Signal>, Option<Rc<Signal>>, bool),
    /// hvcc's user-facing complex filters `cpole~` / `czero~` / `czero_rev~` — `(memo key, node index, own state slot, kind, outlet,
    /// inputs)`. TWO outlets (0 = real, 1 = imaginary) computed together: the
    /// memo key is the node index for outlet 0 and `cfilt_out1_key(node)` for
    /// outlet 1, and evaluating either stores BOTH in the per-sample memo (one
    /// state update per sample). `inputs` = the four signal inlets in hvcc's
    /// inlet order (`None` = unconnected; only cpole~ inlets 1..3 may be). See
    /// `eval_node` for the per-sample recurrences read from hvcc's generated C.
    CFilt(
        MemoKey,
        usize,
        usize,
        FilterKind,
        usize,
        Vec<Option<Signal>>,
    ),
    /// A fixed-delay `delread~` — `(delread~ node index, index into
    /// the delay plan's `used` readers)`. Like a delayed `r~` it is loaded from
    /// its table at a fixed point of each sample (before or after the table's
    /// write, per `DelayReader::read_first`) and pre-seeded into the memo.
    DelRead(MemoKey, usize),
    /// A variable-delay `vd~` / `delread4~` — `(node index,
    /// index into the delay plan's `used_vd`, delay-time signal in ms)`. hvcc's
    /// `libs/pd/vd~.pd` op chain on the `delwrite~` table, evaluated where the
    /// graph walk reaches it (so a vd~ in its own writer's input chain reads
    /// before the write, every other vd~ after it — hvcc's schedule). See
    /// `eval_node`.
    VdRead(MemoKey, usize, Rc<Signal>),
    /// A control-driven source (`pdlang_control::control`) — `(node
    /// index)`: a `line~`, or a message-driven `phasor~` (`__phasor_k~f` with a
    /// mutable increment cell). Neither reads a signal, so its sample is
    /// computed at the start of each sample, right after that sample's due
    /// control events (`emit_block_loop`), and pre-seeded into the memo.
    Ctl(MemoKey),
    /// hvcc's signal-rate `phasor~` — `(node index, phase slot,
    /// frequency signal)`: `__hv_phasor_f` HV_SIMD_NONE (HvSignalPhasor.h:102-107)
    /// `out = bits((phase >> 9) | 0x3F800000) - 1.0f; phase += (int)(in * f2sc)`.
    PhasorSig(MemoKey, usize, Rc<Signal>),
    /// An `osc~` with a SIGNAL on its frequency inlet 0 —
    /// `(node index, phase slot, frequency signal)`. hvcc's `libs/pd/osc~.pd`
    /// is `@hv_obj phasor` + the cosine stage; HLangPhasor.reduce picks the
    /// signal-input `__phasor~f` (`sPhasor_init`: phase 0, f2sc =
    /// (float)(2^32/sr); the creation arg is unused), so per sample:
    /// `p = bits((phase>>9)|0x3F800000) - 1.0f; phase += (int)(in * f2sc);`
    /// then EXACTLY the constant osc~'s cosine stage (`osc_sample`, 2 fma).
    /// Read from hvcc's source and generated C.
    OscSig(MemoKey, usize, Rc<Signal>),
    /// hvcc's `samphold~` — `(node index, filter slot, x, control)`.
    /// `libs/pd/samphold~.pd`: right `inlet~` (control c) -> `__del1~f` and ->
    /// `__lt~f` inlet 0, `__del1~f` -> `__lt~f` inlet 1, `__lt~f` -> inlet 1 of
    /// `__samphold~f`, left `inlet~` (x) -> its inlet 0. hvcc's generated C
    /// for a `samphold~` probe: `__hv_del1_f(c) -> d`,
    /// `__hv_lt_f(c, d)`, `__hv_samphold_f(x, lt)`. HV_SIMD_NONE: del1 `d = o->x;
    /// o->x = c` (HvSignalDel1.h), lt `(c < d) ? 1.0f : 0.0f` (HvMath.h:643),
    /// samphold `if (lt != 0.0f) o->s = x; out = o->s` (HvSignalSamphold.h);
    /// `sDel1_init` x = 0, `sSamphold_init` s = 0. Lowered as one `fcmp olt` + a
    /// `select` (identical for every input incl. NaN), two zeroed f32 cells.
    Samphold(MemoKey, usize, Rc<Signal>, Rc<Signal>),
    /// An `adc~` outlet — `(memo key, input buffer index)`. hvcc's HLangAdc
    /// reduces outlet k to a `__inlet` whose buffer is `("input", channels[k] - 1)`
    /// and the generated process() loads EVERY input buffer of the sample
    /// with `__hv_load_f(inputBuffers[i]+n, ..)` = `*bOut = *bIn` on HV_SIMD_NONE
    /// before any output is stored. Lowered (ctx ABI only, `pdlang_process_in`) as one f32
    /// load of `in[c * n + i]` at the START of each sample, pre-seeded into the memo.
    Adc(MemoKey, usize),
    /// One k-rate value of a `vcf~` — `(filter slot, j)`: j = 0 min~ right (q or -1), 1 *~
    /// invq, 2 *~ ampcorrect (the creation q's folded constants, `FilterInstance::vc`, or the run-time queue's
    /// cells pre-seeded under `vcf_coef_key` after the sample's due messages), 3 = 6.28319 / sr
    /// (`FilterInstance::k`). Memo key `vcf_coef_key(slot, j)`.
    VcfCoef(usize, usize),
    /// One outlet of an `expr~` -- `(memo key, the outlet's expression, the box's
    /// inlet signals in inlet order, whose semantics)`. Outlet 0 keeps the node index, outlet j >= 1
    /// `sigexpr_out_key`. Lowered per sample by `sigexpr::eval_sig_expr` (hvcc's HV_SIMD_NONE `__hv_*_f`, hvcc mode)
    /// or `sigexpr::eval_pd_sig_expr` (vanilla Pd's x_vexp, the pd modes).
    Expr(MemoKey, Box<pdlang_front::expr::Ex>, Vec<Signal>, ExprSem),
    /// One outlet of a libpd / pdlang-mode `fexpr~` -- `(memo key, node index,
    /// filter slot (`FilterKind::PdFexpr`, its rings), the outlet, the whole box, the box's inlet signals in inlet
    /// order)`. Outlet 0 keeps the node index, outlet j >= 1 `sigexpr_out_key`; one evaluation per sample
    /// (`sigexpr::eval_pd_fexpr`) computes every outlet and memoises the others under their keys.
    Fexpr(
        MemoKey,
        usize,
        usize,
        usize,
        Box<super::sigexpr::FexprBox>,
        Vec<Signal>,
    ),
    /// A libpd / pdlang-mode `tabread~` / `tabread4~` over a read-only table --
    /// `(node index, the reader and its table, index signal, onset signal (`tabread4~` only))`. Lowered per sample by
    /// `eval::tabsig::tabsig_sample` (vanilla Pd's d_array.c as libpd.a computes it). It also reads a written
    /// table's run-time slot or queue cells (`TabSig::slot`, `tabsig::mtab_buf`). hvcc mode
    /// uses it as the integral-index read of its libs/pd graphs (resolve.rs `resolve_hv_tabread`, no onset), over a
    /// read-only table or the slot an hvcc-mode `tabwrite~` writes.
    TabRead(
        MemoKey,
        Box<super::eval::TabSig>,
        Rc<Signal>,
        Option<Rc<Signal>>,
    ),
    /// A libpd / pdlang-mode `tabosc4~` -- `(node index, its state slot
    /// (`FilterKind::PdTabOsc`), its table, frequency signal)`. Lowered per sample by `eval::tabsig::tabosc_sample`
    /// (vanilla Pd's d_osc.c as libpd.a computes it).
    TabOsc(MemoKey, usize, Box<super::eval::TabSig>, Rc<Signal>),
    /// A libpd / pdlang-mode `tabplay~` -- `(node index, its state slot
    /// (`FilterKind::PdTabPlay`), its table)`. A leaf: its messages arrive through the queue's cells; lowered per
    /// sample by `eval::tabsig::tabplay_sample` (vanilla Pd's d_array.c as libpd.a computes it).
    TabPlay(MemoKey, usize, Box<super::eval::TabSig>),
    /// A libpd / pdlang-mode `tabreceive~` -- `(node index, its table, where the table's points come from, its
    /// canvas's block length)`: the table's first `min(points, block length)` points by the sample's index in the
    /// block (Pd's tick of 64, or a reblocked canvas's `N`), zeros after them (`eval::tabsig::tabrecv_sample`; the
    /// index is the memo's `TABRECV_TICK_KEY` cell). A leaf unless a `tabsend~` that runs before it in Pd's DSP order
    /// writes the table ([`TabFeed::Direct`], only in a canvas of 64).
    TabRecv(MemoKey, Box<super::eval::TabSig>, TabFeed, usize),
    /// One output of a `switch~` canvas -- `(memo key: the `outlet~` let's node index, or
    /// `switch::root_gate_key(channel)` on the root canvas, the canvas's whole gate)`. Lowered by `eval_node`: every
    /// exit of the gate in one branch taken while its flag is non-zero, 0.0 otherwise (`lower::switch`).
    Gate(MemoKey, Box<GateSpec>),
}

/// A switched canvas's gate (`lower::switch::gate_spec`).
#[derive(Clone)]
pub(super) struct GateSpec {
    /// The canvas id (root 0).
    pub(crate) canvas: usize,
    /// The hidden `sig~` that was the canvas's `switch~`: on while non-zero.
    pub(crate) flag: Signal,
    /// Every output of the canvas: (its gate memo key, the signal computed inside the canvas). An `outlet~`'s is keyed
    /// by the let, a signal writer's (`tabsend~`, `s~`, `throw~`) by the writer.
    pub(crate) exits: Vec<(MemoKey, Signal)>,
    /// The signals evaluated before the branch: the parent's signals into the canvas's `inlet~`s, the writers outside
    /// the canvas that a receive inside it reads at its own sample, and the ring read (keyed by
    /// `tabrecv_ring_key(writer)`) that is a holding writer's exit value while the canvas is off.
    pub(crate) inputs: Vec<Signal>,
}

/// Whose `expr~` semantics a [`Signal::Expr`] carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ExprSem {
    /// hvcc's expr~ (hvcc mode).
    Hvcc,
    /// Vanilla Pd 0.56-5's expr~ (`x_vexp`, libpd / pdlang mode).
    Pd,
}

/// Vanilla Pd's channel number of a `dac~` / `adc~` creation argument (src/d_dac.c `dac_new` / `adc_new`): the
/// atom's float (`atom_getfloatarg`, a `t_float`; a symbol atom is 0) stored in an int, so truncated toward 0.
/// The token is read as Pd's file parser reads an atom ([`pdlang_front::expr::pdfold::pd_float_atom`]: `2.0`,
/// `1e0`, `-1` are floats, `+2` and `left` symbols).
pub(crate) fn pd_io_channel(tok: &str) -> i64 {
    match pdlang_front::expr::pdfold::pd_float_atom(tok) {
        Some(f) => (f as f32).trunc() as i64,
        None => 0,
    }
}

/// hvcc's `adc~` channel list (pd2hv PdAudioIoObject.to_hv):
/// no creation arg = `[1, 2]`, else Python `int()` of every arg. Outlet k reads channel
/// `channels[k]` (one-indexed). Hard errors: a non-integer arg (hvcc's int() raises), a
/// channel outside 1..=64 (channel 0 makes hvcc index input buffer -1; > 64 is unverified).
/// The pd modes' list is [`adc_channels_mode`]'s.
pub(crate) fn adc_channels(n: &pdparse::Node) -> Result<Vec<usize>, Diag> {
    adc_channels_mode(n, false)
}

/// [`adc_channels`] in hvcc mode (`pd` false). `pd` (libpd / pdlang mode): each arg is Pd's channel number
/// ([`pd_io_channel`]); a channel below 1 is `0` in the list, an outlet Pd zeroes (src/d_dac.c `adc_dsp`: a channel
/// outside the device's inputs); above 64 is the hard error, and so is a first arg `-m` (`adc_new`'s multichannel
/// form, one outlet of several channels).
pub(super) fn adc_channels_mode(n: &pdparse::Node, pd: bool) -> Result<Vec<usize>, Diag> {
    if n.body.is_empty() {
        return Ok(vec![1, 2]);
    }
    if pd {
        if n.body[0] == "-m" {
            return Err(diag!(
                "adc~ (node {}) channel argument `-m` (Pd's multichannel adc~) is not lowered",
                n.index
            )
            .code(Code::IoChannel));
        }
        return n
            .body
            .iter()
            .map(|tok| match pd_io_channel(tok) {
                c if c < 1 => Ok(0),
                c if c <= 64 => Ok(c as usize),
                _ => Err(
                    diag!("adc~ (node {}) channel {} is outside 1..64", n.index, tok)
                        .code(Code::IoChannel),
                ),
            })
            .collect();
    }
    n.body
        .iter()
        .map(|tok| {
            let digits = tok.strip_prefix('+').unwrap_or(tok);
            if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                return Err(diag!(
                    "adc~ (node {}) channel argument `{}` is not an integer (hvcc parses it with \
                     int())",
                    n.index,
                    tok
                )
                .code(Code::IoChannel));
            }
            let c: u64 = digits.parse().unwrap_or(u64::MAX);
            if !(1..=64).contains(&c) {
                return Err(
                    diag!("adc~ (node {}) channel {} is outside 1..64", n.index, tok)
                        .code(Code::IoChannel),
                );
            }
            Ok(c as usize)
        })
        .collect()
}

/// hvcc's `numInputBuffers` = `max(input_channel_set)` over EVERY `adc~` of the
/// patch, connected or not (quotes [V2] [V4]; measured: an unconnected `adc~ 4` gives 4,
/// hvcc_gen_C.txt g4). 0 without an `adc~`.
/// Measurement only, `pdlang dev queue-diag`: the run-time queue's own verdict on `patch` after the
/// front-end rewrites `build_graph_module` applies first ([`front_end_passes`]: `lower_switches`
/// included, the graph walk's checks and warnings not), and the class check with env~ admitted; the route a real
/// emit takes may report a different (earlier) text.
pub fn queue_diag(patch: &Patch) -> Result<String, Diag> {
    let p = super::build::front_end_passes(patch, &super::build::no_checks, &mut |_| {})?;
    pdlang_control::control::check_lowered_classes_env(&p, true, true)?;
    // libpd / pdlang mode: the queue's refusal in Pd's or pdlang's words, as the lowering prints it.
    let q = pdlang_control::control::build_queue(&p).map_err(|e| {
        if p.compat.rules().refusal_text() == RefusalText::PdMode {
            e.map_text(|t| pdlang_front::pdtree::pd_mode_text(&t))
        } else {
            e
        }
    })?;
    // + the dispatch program's flat / shared statement counts and its shared bodies.
    let (flat, shared) = q.program_sizes();
    Ok(format!(
        "targets {} delays {} envs {} capacity {} flat-stmts {} shared-stmts {} procs {}",
        q.targets.len(),
        q.delays.len(),
        q.envs.len(),
        q.capacity,
        flat,
        shared,
        q.n_procs()
    ))
}

/// Measurement only, `pdlang dev route`: the route the control plan of `patch` takes after the same front-end
/// rewrites as [`queue_diag`]: `queue` (a plan with a run-time queue), `timed` (a plan on the timed path), `static`
/// (the static schedule) or `none` (no control plan), else the plan's refusal (in Pd's or pdlang's words in the pd
/// modes, as the lowering prints it). The lowering's checks before and after the plan are not run, so a patch the
/// emit refuses elsewhere may still name a route.
///
/// The second value is the verdict of the plan's second build, the one modelling the lifted value classes, from the
/// same [`pdlang_control::control::ControlPlan::build`] call
/// ([`pdlang_control::control::ControlPlan::take_lift_verdict`]): `None` when the first build took the patch (or the
/// rewrites refused it), `Some(Ok(()))` when the second build did (the route is its plan's), else its own refusal in
/// the words a refusal of the route is printed in.
pub fn route_diag(patch: &Patch) -> (Result<&'static str, Diag>, Option<Result<(), Diag>>) {
    let p = match super::build::front_end_passes(patch, &super::build::no_checks, &mut |_| {}) {
        Ok(p) => p,
        Err(e) => return (Err(e), None),
    };
    let words = |e: Diag| -> Diag {
        if p.compat.rules().refusal_text() == RefusalText::PdMode {
            e.map_text(|t| pdlang_front::pdtree::pd_mode_text(&t))
        } else {
            e
        }
    };
    let plan = pdlang_control::control::ControlPlan::build(&p);
    let lift = pdlang_control::control::ControlPlan::take_lift_verdict().map(|v| v.map_err(words));
    let route = plan.map_err(words).map(|plan| match plan {
        None => "none",
        Some(c) if c.queue.is_some() => "queue",
        Some(c) if c.timed.is_some() => "timed",
        Some(_) => "static",
    });
    (route, lift)
}

/// Measurement only, `pdlang dev route` on a patch [`route_diag`] routes to the timed path or the run-time queue:
/// the static schedule's own verdict after the same front-end rewrites
/// ([`pdlang_control::control::ControlPlan::static_refusal`]): `static` when it builds a plan for the patch too,
/// `none` when it builds the patch with no plan, else its refusal, in Pd's or pdlang's words in the pd modes as
/// [`route_diag`] prints a refusal.
pub fn static_route_diag(patch: &Patch) -> Result<&'static str, Diag> {
    let p = super::build::front_end_passes(patch, &super::build::no_checks, &mut |_| {})?;
    match pdlang_control::control::ControlPlan::static_refusal(&p) {
        Ok(true) => Ok("static"),
        Ok(false) => Ok("none"),
        Err(e) if p.compat.rules().refusal_text() == RefusalText::PdMode => {
            Err(e.map_text(|t| pdlang_front::pdtree::pd_mode_text(&t)))
        }
        Err(e) => Err(e),
    }
}

/// Measurement only, `pdlang dev queue-diag --all`: [`pdlang_control::control::queue_census`] after the same
/// front-end rewrites as [`queue_diag`]: every reason the run-time queue path refuses the patch, one per line
/// (a refusal of the rewrites themselves is the one line).
pub fn queue_refusal_census(patch: &Patch) -> Vec<String> {
    match super::build::front_end_passes(patch, &super::build::no_checks, &mut |_| {}) {
        Ok(p) => pdlang_control::control::queue_census(&p),
        Err(e) => vec![e.into_text()],
    }
}

pub fn adc_num_inputs(patch: &Patch) -> Result<usize, Diag> {
    let mut m = 0;
    for n in patch.nodes.iter().filter(|n| n.name == "adc~") {
        for c in adc_channels_mode(n, patch.compat.rules().host_rules() == HostRules::Pd)? {
            m = m.max(c);
        }
    }
    Ok(m)
}

/// The SignalMath unary op of a `Signal::Unary`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum UnOp {
    Abs,
    Exp,
    Sqrt,
    /// hvcc's `__log2~f` (`HvMath.h:75-102` HV_SIMD_NONE):
    /// `1.442695040888963f * logf(x)`, a libm `logf` CALL (natural log) then
    /// one binary32 multiply. Lowered by `log2_f32`, NOT an intrinsic.
    Log2,
    /// The cyclone transcendental ops (`libs/cyclone/<name>~.pd` =
    /// `__sin~f` .. `__atanh~f`). HV_SIMD_NONE (HvMath.h:104-262) = `hv_<op>_f` = the libm
    /// float function (HvUtils.h:238-249: `sinf cosf tanf asinf acosf atanf sinhf coshf tanhf
    /// asinhf acoshf atanhf`): NO hvcc approximation. Lowered as a `nobuiltin` call to the
    /// SAME libm function of the target (`libm_call_f32`), never constant-folded with
    /// the host's maths. `Cos` is cyclone's `__cos~f` (libm `cosf`), NOT vanilla `cos~`'s
    /// polynomial (`cos_expansion`).
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Sinh,
    Cosh,
    Tanh,
    Asinh,
    Acosh,
    Atanh,
    /// hvcc's `__bitsafe~f` (HvMath.h:1156-1168, HV_SIMD_NONE): `isnan(x) ||
    /// isinf(x) ? 0.0f : x` — lowered as `fabs(x) < +inf ? x : +0.0` (ordered `olt`: false
    /// exactly for NaN and +-inf), no libm call.
    Bitsafe,
    /// Vanilla Pd 0.56-5's signal `mtof~` .. `rmstodb~` (d_math.c), the
    /// libpd and pdlang mode form of each, as libpd.a's `d_math.o` computes it: a float compare / clamp, the arithmetic in
    /// double with the target libm's `exp` / `log`, rounded once to float. Lowered by
    /// `kernels::pd_acoustic_f32`; hvcc mode keeps hvcc's `libs/pd` bodies (the ops above).
    PdMtof,
    PdFtom,
    PdDbtopow,
    PdDbtorms,
    PdPowtodb,
    PdRmstodb,
}

impl UnOp {
    /// The LLVM intrinsic = hvcc's HV_SIMD_NONE libm function (see `Unary`).
    /// `Log2` has none: it is a `nobuiltin` call to the target's `logf`
    /// (`log2_f32`), so this returns the libm symbol name for it. the
    /// cyclone transcendental ops return their libm symbol (`libm_call_f32`);
    /// `Bitsafe` is a compare + select (it returns the fabs intrinsic it uses).
    pub(super) fn intrinsic(self) -> &'static str {
        match self {
            UnOp::Abs => "llvm.fabs.f32",
            UnOp::Exp => "llvm.exp.f32",
            UnOp::Sqrt => "llvm.sqrt.f32",
            UnOp::Log2 => "logf",
            UnOp::Sin => "sinf",
            UnOp::Cos => "cosf",
            UnOp::Tan => "tanf",
            UnOp::Asin => "asinf",
            UnOp::Acos => "acosf",
            UnOp::Atan => "atanf",
            UnOp::Sinh => "sinhf",
            UnOp::Cosh => "coshf",
            UnOp::Tanh => "tanhf",
            UnOp::Asinh => "asinhf",
            UnOp::Acosh => "acoshf",
            UnOp::Atanh => "atanhf",
            UnOp::Bitsafe => "llvm.fabs.f32",
            // The double libm function each Pd form calls (`pd_acoustic_f32`).
            UnOp::PdMtof | UnOp::PdDbtopow | UnOp::PdDbtorms => "exp",
            UnOp::PdFtom | UnOp::PdPowtodb | UnOp::PdRmstodb => "log",
        }
    }

    /// A cyclone transcendental op lowered as a libm call.
    pub(super) fn is_libm(self) -> bool {
        !matches!(
            self,
            UnOp::Abs | UnOp::Exp | UnOp::Sqrt | UnOp::Log2 | UnOp::Bitsafe
        ) && !self.is_pd_acoustic()
    }

    /// One of vanilla Pd's signal `mtof~` family (`pd_acoustic_f32`).
    pub(super) fn is_pd_acoustic(self) -> bool {
        matches!(
            self,
            UnOp::PdMtof
                | UnOp::PdFtom
                | UnOp::PdDbtopow
                | UnOp::PdDbtorms
                | UnOp::PdPowtodb
                | UnOp::PdRmstodb
        )
    }
}

/// The one-inlet cyclone transcendental abstractions
/// (`libs/cyclone/<name>~.pd`, quotes [L1]-[L12]): `(heavy op, followed by __bitsafe~f)`.
/// pd2hv finds a bare name in `libs/cyclone/` (no `libs/pd` / `libs/else` file has these
/// names, measured) and `cyclone/<name>~` through `libs/<sub>/` ([P3]). `None` for a bare name an `--ext-path`
/// external replaces (`pdlang_control::cyclone_classes::is_ext_path_class`): the lowering builds that external.
pub(super) fn cyclone_unop(name: &str) -> Option<(UnOp, bool)> {
    if pdlang_control::cyclone_classes::is_ext_path_class(name) {
        return None;
    }
    let b = name.strip_prefix("cyclone/").unwrap_or(name);
    Some(match b {
        "sinx~" => (UnOp::Sin, false),
        "cosx~" => (UnOp::Cos, false),
        "tanx~" => (UnOp::Tan, false),
        "asin~" => (UnOp::Asin, true),
        "acos~" => (UnOp::Acos, true),
        "atan~" => (UnOp::Atan, false),
        "sinh~" => (UnOp::Sinh, false),
        "cosh~" => (UnOp::Cosh, false),
        "tanh~" => (UnOp::Tanh, false),
        "asinh~" => (UnOp::Asinh, false),
        "acosh~" => (UnOp::Acosh, true),
        "atanh~" => (UnOp::Atanh, true),
        _ => return None,
    })
}

/// cyclone's `bitsafe~` / `cyclone/bitsafe~` (hvcc's `libs/cyclone/bitsafe~.pd` = `inlet~ -> pd @hv_obj
/// __bitsafe~f -> outlet~`): the `__bitsafe~f` op alone. hvcc mode only; libpd / pdlang mode keep the class
/// refused (vanilla Pd has no `bitsafe~`).
pub(super) fn is_cyclone_bitsafe(name: &str) -> bool {
    name.strip_prefix("cyclone/").unwrap_or(name) == "bitsafe~"
}

// The multi-inlet cyclone transcendental abstractions ([L13]-[L15]): `is_cyclone_trig2`,
// in `pdlang_control::cyclone_classes`.
pub(crate) use pdlang_control::cyclone_classes::is_cyclone_trig2;

/// The cyclone comparison / bitwise signal ops (`Signal::Cmp`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum CmpOp {
    Gt,
    Gte,
    Lt,
    Lte,
    Eq,
    Neq,
    BitAnd,
    BitOr,
    BitXor,
}

/// The binary cyclone signal class of `name` (pd2hv `PdBinopObject
/// __PD_HEAVY_DICT_CYCLONE`, bare and `cyclone/` spellings; and the `libs/cyclone`
/// bitwise abstractions, found by pd2hv as `libs/cyclone/<name>.pd` or, spelled
/// `cyclone/<name>`, as `libs/cyclone/<name>.pd` through `libs/<sub>/`). `true` = a
/// bitwise abstraction (its creation args are not read by its body).
pub(super) fn cyclone_binop(name: &str) -> Option<(CmpOp, bool)> {
    let b = name.strip_prefix("cyclone/").unwrap_or(name);
    Some(match b {
        ">~" | "greaterthan~" => (CmpOp::Gt, false),
        ">=~" | "greaterthaneq~" => (CmpOp::Gte, false),
        "<~" | "lessthan~" => (CmpOp::Lt, false),
        "<=~" | "lessthaneq~" => (CmpOp::Lte, false),
        "==~" | "equals~" => (CmpOp::Eq, false),
        "!=~" | "notequals~" => (CmpOp::Neq, false),
        "bitand~" => (CmpOp::BitAnd, true),
        "bitor~" => (CmpOp::BitOr, true),
        "bitxor~" => (CmpOp::BitXor, true),
        _ => return None,
    })
}

// `is_cyclone_bitnot`, `is_cyclone_bitwise`, `is_cyclone_signal_class` and
// `is_cyclone_comparison` moved to `pdlang_control::cyclone_classes` (control calls them too).
pub(crate) use pdlang_control::cyclone_classes::is_cyclone_bitnot;
#[cfg(test)]
pub(crate) use pdlang_control::cyclone_classes::{
    is_cyclone_bitwise, is_cyclone_comparison, is_cyclone_signal_class,
};

impl Signal {
    /// The direct sub-trees of this node (every operand, in no particular order).
    pub(super) fn kids(&self) -> Vec<&Signal> {
        fn br(r: &BinRight) -> Option<&Signal> {
            match r {
                BinRight::Signal(s) => Some(s),
                BinRight::Scalar(_) => None,
            }
        }
        match self {
            Signal::Mul(_, l, r)
            | Signal::Add(_, l, r)
            | Signal::Sub(_, l, r)
            | Signal::Div(_, l, r)
            | Signal::Max(_, l, r)
            | Signal::Min(_, l, r)
            | Signal::PdMax(_, l, r, ..)
            | Signal::PdMin(_, l, r, ..)
            | Signal::Pow(_, l, r)
            | Signal::LogBin(_, l, r, _)
            | Signal::PdPow(_, l, r)
            | Signal::Cmp(_, _, l, r) => std::iter::once(&**l).chain(br(r)).collect(),
            Signal::Fma(_, a, b, c) | Signal::PdClip(_, a, b, c, _) => {
                std::iter::once(&**a).chain(br(b)).chain(br(c)).collect()
            }
            Signal::Atan2(_, a, b) | Signal::Samphold(_, _, a, b) => vec![&**a, &**b],
            Signal::BitNot(_, s)
            | Signal::Floor(_, s)
            | Signal::Unary(_, _, s)
            | Signal::SqrtPos(_, s)
            | Signal::RSqrtRaw(_, s)
            | Signal::RSqrtPos(_, s)
            | Signal::RSqrtPd(_, s)
            | Signal::RPole(_, _, s)
            | Signal::RZero(_, _, s)
            | Signal::HipGain(_, _, s)
            | Signal::Biquad(_, _, s)
            | Signal::VdRead(_, _, s)
            | Signal::PhasorSig(_, _, s)
            | Signal::OscSig(_, _, s)
            | Signal::TabOsc(_, _, _, s) => vec![&**s],
            Signal::RPoleSig(_, _, x, a) | Signal::RZeroSig(_, _, x, a, _) => {
                std::iter::once(&**x).chain(a.as_deref()).collect()
            }
            Signal::CFilt(_, _, _, _, _, ins) => ins.iter().flatten().collect(),
            Signal::TabRead(_, _, x, o) => std::iter::once(&**x).chain(o.as_deref()).collect(),
            Signal::TabRecv(_, _, TabFeed::Direct(s), _) => vec![&**s],
            Signal::Expr(_, _, ins, _) | Signal::Fexpr(_, _, _, _, _, ins) => ins.iter().collect(),
            Signal::Gate(_, g) => std::iter::once(&g.flag)
                .chain(g.inputs.iter())
                .chain(g.exits.iter().map(|(_, s)| s))
                .collect(),
            Signal::Osc(..)
            | Signal::Sig(..)
            | Signal::Phasor(..)
            | Signal::Noise(..)
            | Signal::VarRead(..)
            | Signal::UnitOut(..)
            | Signal::DelRead(..)
            | Signal::Ctl(..)
            | Signal::Adc(..)
            | Signal::TabPlay(..)
            | Signal::TabRecv(..)
            | Signal::VcfCoef(..) => Vec::new(),
        }
    }

    /// Call `f` on every node under `self` once, depth-first in [`Signal::kids`] order, a node before its operands;
    /// `f` returning false skips the node's operands. A resolved tree shares the operands that several consumers read
    /// (`SendRecvPlan::resolved`), so a walk without this visited set takes time exponential in a reconverging
    /// fan-out's depth.
    pub(super) fn visit_once<'a>(&'a self, f: &mut dyn FnMut(&'a Signal) -> bool) {
        fn go<'a>(
            s: &'a Signal,
            seen: &mut std::collections::HashSet<*const Signal>,
            f: &mut dyn FnMut(&'a Signal) -> bool,
        ) {
            if seen.insert(s) && f(s) {
                for k in s.kids() {
                    go(k, seen, f);
                }
            }
        }
        go(self, &mut std::collections::HashSet::new(), f)
    }

    /// The sub-tree whose memo key is `node` (depth-first), if any.
    pub(super) fn find(&self, key: MemoKey) -> Option<&Signal> {
        let mut found = None;
        self.visit_once(&mut |s| {
            if found.is_none() && s.memo_key() == key {
                found = Some(s);
            }
            found.is_none()
        });
        found
    }

    /// The memoisation key of this signal's value: its node's for a parsed node's output.
    pub(super) fn memo_key(&self) -> MemoKey {
        match self {
            Signal::Phasor(ni, _) => *ni,
            Signal::Osc(ni, _) => *ni,
            Signal::Sig(ni, _) => *ni,
            Signal::Mul(ni, _, _) => *ni,
            Signal::Add(ni, _, _) => *ni,
            Signal::Sub(ni, _, _) => *ni,
            Signal::Div(ni, _, _) => *ni,
            Signal::Max(ni, _, _) => *ni,
            Signal::Min(ni, _, _) => *ni,
            Signal::PdMax(ni, ..) => *ni,
            Signal::PdMin(ni, ..) => *ni,
            Signal::Pow(ni, _, _) => *ni,
            Signal::LogBin(ni, _, _, _) => *ni,
            Signal::PdPow(ni, _, _) => *ni,
            Signal::Cmp(ni, _, _, _) => *ni,
            Signal::BitNot(ni, _) => *ni,
            Signal::Atan2(ni, _, _) => *ni,
            Signal::Floor(ni, _) => *ni,
            Signal::RPole(ni, _, _) => *ni,
            Signal::RZero(ni, _, _) => *ni,
            Signal::HipGain(ni, _, _) => *ni,
            Signal::Noise(ni, _) => *ni,
            Signal::Biquad(ni, _, _) => *ni,
            Signal::VarRead(ni, _) => *ni,
            Signal::UnitOut(ni, port) => super::unit_out_key(*ni, *port),
            Signal::Fma(ni, _, _, _) => *ni,
            Signal::PdClip(ni, _, _, _, _) => *ni,
            Signal::Unary(ni, _, _) => *ni,
            Signal::SqrtPos(ni, _) => *ni,
            Signal::RSqrtRaw(ni, _) => *ni,
            Signal::RSqrtPos(ni, _) => *ni,
            Signal::RSqrtPd(ni, _) => *ni,
            Signal::RPoleSig(ni, _, _, _) => *ni,
            Signal::RZeroSig(ni, _, _, _, _) => *ni,
            Signal::CFilt(key, _, _, _, _, _) => *key,
            Signal::DelRead(ni, _) => *ni,
            Signal::VdRead(ni, _, _) => *ni,
            Signal::Ctl(ni) => *ni,
            Signal::PhasorSig(ni, _, _) => *ni,
            Signal::OscSig(ni, _, _) => *ni,
            Signal::Samphold(ni, _, _, _) => *ni,
            Signal::Adc(key, _) => *key,
            Signal::VcfCoef(slot, j) => vcf_coef_key(*slot, *j),
            Signal::Expr(key, _, _, _) => *key,
            Signal::Fexpr(key, _, _, _, _, _) => *key,
            Signal::TabRead(ni, _, _, _) => *ni,
            Signal::TabOsc(ni, _, _, _) => *ni,
            Signal::TabPlay(ni, _, _) => *ni,
            Signal::TabRecv(ni, _, _, _) => *ni,
            Signal::Gate(key, _) => *key,
        }
    }
}

#[cfg(test)]
mod signal_tests;

#[cfg(test)]
mod hv_bitsafe_tests;
