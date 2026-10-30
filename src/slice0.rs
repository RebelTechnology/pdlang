//! pdlang Slice 0 — native `osc~ -> dac~` renderer, emitted as real LLVM IR.
//!
//! This is the first actual *compilation* in pdlang: it builds the graph for
//! `test-osc.pd` (two phasor+polynomial oscillators into a stereo dac~) and
//! emits the DSP hot loop as LLVM IR via inkwell. No generated C, no Python
//! (charter G3).
//!
//! The graph walk (`build_module_from_graph` and its `_seeded` / `_opts` / ctx
//! variants) lowers whatever the parse (`crate::pdparse`) gives: every number in
//! the IR comes from the patch. Its first patch was `test-osc.pd`, whose osc~
//! recipe is below.
//!
//! The recipe is a faithful reproduction of hvcc's generated C for this patch
//! (see `docs/SLICE0-OSC-NOTES.md` for the cited derivation): an integer-phase
//! phasor bit-trick + a 5th-order polynomial sine evaluated with two true FMAs.
//! Fast-math is OFF (charter C2) — parity first.
//!
//! Emitted C signature of the render entry (called by the thin Rust/C shim):
//!   void pdlang_render(float *out, double sr, int blockSize, int numBlocks);
//! `out` layout matches `harness/render_driver.c`: block-major, and within each
//! block channel-major `[bs L][bs R]`. Total = 2 * blockSize * numBlocks f32.

use inkwell::builder::Builder;
use inkwell::context::Context;
use inkwell::module::{Linkage, Module};
use inkwell::types::BasicTypeEnum;
use inkwell::values::{FloatValue, FunctionValue, IntValue, PointerValue};
use inkwell::AddressSpace;
use inkwell::IntPredicate;

use crate::control::{ControlPlan, CtlOp, PhasorMode};
use crate::pdparse::{self, Patch};

/// hvcc's exact literal constants for the osc~ sine polynomial
/// (docs/SLICE0-OSC-NOTES.md §2). These MUST match hvcc bit-for-bit as f32.
/// NB: this literal is INTENTIONALLY written as hvcc's own constant, not
/// `std::f64::consts::TAU`, to preserve provenance against the parity oracle
/// (it is bit-identical to TAU anyway: 0x401921fb54442d18). Hence the allow.
#[allow(clippy::approx_constant)]
const TWO_PI: f64 = 6.283185307179586;
const C3: f64 = -0.166666666666667; // -1/6
const C5: f64 = 0.007833333333333; // tuned minimax-ish x^5 coeff
/// hvcc's `lop~.pd` hz2rad literal (`msg 6.28319 $1` → `msg_setFloat(m, 0,
/// 6.28319f)`). Deliberately NOT `TAU`: parity (C1) needs hvcc's exact
/// 6-significant-digit constant, which differs from 2π in the 6th digit.
#[allow(clippy::approx_constant)]
const HV_LOP_TWO_PI: f64 = 6.28319;
/// hvcc `bp~.pd` q floor (`max 0.001` → `cBinop_k_onMessage(.., HV_BINOP_MAX,
/// 0.001f, ..)`), cycle 22.
const HV_BP_Q_MIN: f32 = 0.001;

/// hvcc `noise~` (cycle 21, D45) constants, VERIFIED against hvcc's sources and
/// its generated C for verbatim `tests/pd/signal/test-noise.pd`:
/// - `HvControlRandom.c`: `state = (u32)(((u64)state * 279470273UL) % 4294967291UL)`,
///   `f = ((float)(state >> 9)) * 0.00000011920929f`;
/// - pd2hv `random.pd` (`random 8.38861e+06`): `* $1` (hvcc emits
///   `cBinop_k_onMessage(.., HV_BINOP_MULTIPLY, 8388610.0f, ..)`) then `floor`;
/// - `noise~.pd` signal body: `__var_k~i 16807` and `__var_k~f 4.65661e-10`.
const HV_RANDOM_MUL: u64 = 279470273;
const HV_RANDOM_MOD: u64 = 4294967291;
const HV_RANDOM_SCALE: f32 = 0.000_000_119_209_29;
const HV_NOISE_RANGE: f32 = 8388610.0;
const HV_NOISE_LCG_MUL: u64 = 16807;
const HV_NOISE_OUT_SCALE: f32 = 4.65661e-10;

/// Fold hvcc's `noise~` loadbang control chain into the int32 initial value of
/// its `var x` state (cycle 21, D45). `seed` is the integer hvcc baked into
/// `cRandom_init(&cRandom_<id>, <seed>)` (drawn by `HLangRandom.reduce` from
/// Python's `random` at build time; pdlang receives it, it never re-derives it).
/// Exact chain (all verified, evidence section 1):
///   cRandom_init:  state = (seed != 0) ? seed : 1          (int -> hv_uint32_t)
///   bang (inlet 0): state = (u32)(((u64)state * 279470273) % 4294967291)
///                   f = (float)(state >> 9) * 0.00000011920929f
///   `* 8388610.0f` (cBinop MULTIPLY, f32) -> `floor` (cUnop FLOOR, floorf)
///   msg `$1 1` -> sVari_onMessage: k = (int) msg_getFloat(m,0)   (C truncation)
/// The `1` in `$1 1` is the var's ramp STEP; it only spreads SIMD lanes
/// (`_mm_set_epi32(k+3*step, ..)`). The harness compiles hvcc `-DHV_SIMD_NONE`
/// (`o->v = k`), so it does not affect the scalar render and is not modelled.
pub fn hv_noise_init_state(seed: i64) -> i32 {
    // C passes the seed as `int`; a 64-bit value wraps like gcc's conversion.
    let seed32 = seed as i32;
    let mut state: u32 = if seed32 != 0 { seed32 as u32 } else { 1 };
    state = ((state as u64 * HV_RANDOM_MUL) % HV_RANDOM_MOD) as u32;
    let f = ((state >> 9) as f32) * HV_RANDOM_SCALE;
    let scaled = (f * HV_NOISE_RANGE).floor();
    // floor() of a value in [0, 8388610) is an exact small integer; `as` is the
    // C `(int)` truncation for it.
    scaled as i32
}

/// The canonical `test-osc.pd` patch (the authoritative copy lives at
/// `../owl-hvcc-migration/upstream/hvcc/tests/pd/signal/test-osc.pd`, which is
/// what `ci/run.sh` and `harness/bench.sh` compile). Unit-test fixture, kept
/// byte-faithful to the upstream patch.
#[cfg(test)]
pub const TEST_OSC_PD: &str = "#N canvas 643 316 211 81 10;\n\
    #X obj 23 47 dac~;\n\
    #X obj 23 21 osc~ 440;\n\
    #X obj 78 21 osc~ 880;\n\
    #X connect 1 0 0 0;\n\
    #X connect 2 0 0 1;\n";

// ===========================================================================
// Cycle 11 (Phase 3 CONSOLIDATION) — ONE graph-walking lowering pass.
//
// Cycle 10 added the first breadth object `*~` as a SECOND standalone builder
// parallel to the osc~/dac~ builder, each walking a FIXED chain. Cycle 11 pays
// that debt down: `build_module_from_graph` lowers whatever the parse gives —
// node by node, inlet by inlet from the parsed edges — so `osc~`, `*~` and
// `dac~` are driven from ONE path (the fixed per-chain `build_mul_module_*`
// builders are DELETED). The two-signal `*~` form (`osc~ * osc~`, a hard error
// in cycle 10) now works as a natural consequence of the graph walk.
//
// It reuses the EXISTING kernels only: `osc_sample` (byte-identical phasor+poly
// math, two true FMAs) and the plain `build_float_mul` (0 fast-math, C2). NO new
// DSP kernel is invented; NO fast-math flags. For `test-osc.pd` the walk emits
// the IR of the original hand-built osc~/dac~ builder (deleted in cycle 43; its
// output is the committed `harness/evidence/pdlang_render*` refs).
// ===========================================================================

/// One `osc~` instance resolved from the parse: its node index, its frequency
/// arg, the phase-accumulator stack slot allocated for it, and its phase
/// increment. Allocated once per `osc~` node in the entry block (a stateful
/// oscillator needs its own phase across samples), then sampled in the loop.
struct OscInstance<'ctx> {
    node_index: usize,
    phase_ptr: PointerValue<'ctx>,
    inc: IntValue<'ctx>,
    /// Cycle 35: a signal-rate `phasor~` (`__phasor~f`) slot's
    /// `f2sc = (float)(2^32 / sr)` (`sPhasor_init`); `None` for every other slot.
    f2sc: Option<FloatValue<'ctx>>,
}

/// Which hardcoded filter composite a state slot belongs to (cycle 20, D44).
/// Both share the internal `RPole`; `hip~` additionally owns a one-sample delay
/// (`RZero`) and a k-rate output gain.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum FilterKind {
    /// `lop~ <f>` (cycle 19): `RPole(x * k)`, `b = k - 1`.
    Lop,
    /// `hip~ <f>` (cycle 20): `RZero(RPole(x)) * g`, `b = -c`, `g = (c + 1) * 0.5`.
    Hip,
    /// `bp~ <fc> <q>` (cycle 22, D46): `Biquad(x)` = hvcc `__biquad_k~f` with the
    /// folded loadbang coefficients b0, a1, a2 (b1 = b2 = 0). State and
    /// coefficients live in `FilterInstance::bq`.
    Bp,
    /// User-facing `rpole~` (cycle 28): one zeroed f32 `ym` cell (`ym_ptr`), a
    /// per-SAMPLE signal coefficient (`Signal::RPoleSig`), no init constants.
    RPoleSig,
    /// User-facing `rzero~` (cycle 28): one zeroed f32 delay cell (`ym_ptr`).
    RZeroSig,
    /// User-facing `rzero_rev~` (cycle 28): one zeroed f32 delay cell (`ym_ptr`).
    RZeroRevSig,
    /// User-facing `biquad~ <fb1> <fb2> <ff1> <ff2> <ff3>` (cycle 31): hvcc's
    /// `__biquad_k~f` with CREATION-ARG coefficients (`biquad_args`), four zeroed
    /// cells in `FilterInstance::bq`, coefficients compile-time constants.
    BiquadArgs,
    /// User-facing `cpole~` (cycle 31): hvcc `SignalCPole` — two zeroed f32
    /// cells `ymr` (`ym_ptr`) and `ymi` (`x1_ptr`), no init constants.
    CPole,
    /// User-facing `czero~` (cycle 31): two zeroed `__del1~f` cells — of the
    /// real input a (`ym_ptr`) and the imaginary input b (`x1_ptr`).
    CZero,
    /// User-facing `czero_rev~` (cycle 31): the same two `__del1~f` cells.
    CZeroRev,
    /// `samphold~` (cycle 38): two zeroed f32 cells — the control's `__del1~f`
    /// `x` (`ym_ptr`) and `SignalSamphold::s` (`x1_ptr`). No init constants.
    Samphold,
    /// Cycle 69 (w1-fm5): `vcf~ <q>` (libs/pd/vcf~.pd, quotes fm5-cycle69 [V1]): the inner `@hv_obj __cpole~f`
    /// (two zeroed cells `ymr` / `ymi`, NO `*~ -1` on its coefficient inlets, [V2] [V3]) plus the four k-rate
    /// values `FilterInstance::vc` = [min~ right (q or -1), *~ invq (1/q or -1), *~ ampcorrect, 6.28319 / sr].
    Vcf,
}

impl FilterKind {
    /// The lop~ / hip~ / bp~ composites with init-time coefficients (cycles
    /// 19-22). The cycle-28 user filters carry no k-rate constants.
    fn is_composite(self) -> bool {
        matches!(self, FilterKind::Lop | FilterKind::Hip | FilterKind::Bp)
    }
}

/// The per-`bp~` biquad (cycle 22, D46): hvcc `SignalBiquad_k` HV_SIMD_NONE —
/// four zero-initialised f32 state slots (`sBiquad_k_init`: xm1 = xm2 = ym1 =
/// ym2 = 0) and the five coefficients, read every sample by
/// `y = b0*x + b1*xm1 + b2*xm2 - a1*ym1 - a2*ym2`.
struct BiquadState<'ctx> {
    xm1: PointerValue<'ctx>,
    xm2: PointerValue<'ctx>,
    ym1: PointerValue<'ctx>,
    ym2: PointerValue<'ctx>,
    b0: FloatValue<'ctx>,
    b1: FloatValue<'ctx>,
    b2: FloatValue<'ctx>,
    a1: FloatValue<'ctx>,
    a2: FloatValue<'ctx>,
}

/// One filter-composite instance (`lop~` cycle 19, D43; `hip~` cycle 20, D44).
/// All state is alloca'd in the entry block in ONE place (PLAN R13: keep state
/// allocation centralised), zeroed, and persists across blocks for the render:
/// - `ym_ptr`: the RPole feedback slot (hvcc `sRPole_init` `ym = 0.0f`);
/// - `x1_ptr`: hip~ only — the one-sample-delay slot of hvcc's `rzero~`
///   (`pd @hv_obj __del1~f`, `sDel1_init` `x = 0.0f`).
///
/// Coefficients are computed ONCE at init from the runtime sample rate, in
/// hvcc's f32 control-chain order (see `build_module_from_graph`):
/// - lop~: `k = max(min(fc * (6.28319f / sr), 1), 0)` (`Some`), `b = k - 1`, `g = None`;
/// - hip~: `c = max(min(1 - (max(fc,1) * 6.28319f) / sr, 1), 0)`, `k = None` (raw
///   x into the RPole), `b = c * -1`, `g = Some((c + 1) * 0.5)`.
struct FilterInstance<'ctx> {
    kind: FilterKind,
    ym_ptr: PointerValue<'ctx>,
    k: Option<FloatValue<'ctx>>,
    b: FloatValue<'ctx>,
    x1_ptr: Option<PointerValue<'ctx>>,
    g: Option<FloatValue<'ctx>>,
    /// bp~ only (cycle 22): the biquad's four state slots + five coefficients.
    /// For a bp~ slot `ym_ptr` is the same cell as `bq.ym1` and `b` is `bq.a1`
    /// (kept so the shared table stays one shape; the Biquad eval reads `bq`).
    bq: Option<BiquadState<'ctx>>,
    /// Cycle 69 (w1-fm5): vcf~ only — its three COMPILE-TIME k-rate values [min~ right, *~ invq, *~ ampcorrect]
    /// (f32 constants folded from the creation q, `vcf_q_values`); the sr-dependent `6.28319 / sr` is `k`
    /// (persisted to a ctx slot like every init-time value). See `FilterKind::Vcf`, `vcf_coef_key`.
    vc: Option<[FloatValue<'ctx>; 3]>,
}

/// A signal expression the graph walk lowers per sample: the value feeding one
/// `dac~` inlet (or one `*~` inlet), resolved from the parsed edges. Each node
/// carries its **source node index** so evaluation can be MEMOISED per node:
/// a node produces ONE value per sample, shared by every outgoing edge (correct
/// Pd dataflow — a fan-out is one computation, not one per consumer). Getting
/// this wrong double-advances a shared `osc~`'s phase. Evaluated in the inner
/// loop by `eval_node`.
#[derive(Clone)]
enum Signal {
    /// The output of an `osc~` node: `(source node index, OscInstance index)`.
    Osc(usize, usize),
    /// A `sig~` node — a constant → signal SOURCE: `(source node index,
    /// constant)`. Unlike a binop it has NO signal inlet and NO left operand;
    /// unlike `osc~` it has NO phase accumulator (no per-sample state). It just
    /// emits its creation-arg constant (no-arg default 0.0, matching hvcc's
    /// `sig~`/`__var_k~f`) on every sample as a plain `ConstantFP` — no kernel
    /// call, no arithmetic, 0 fast-math (C2). It is a leaf like `osc~` but
    /// constant, so it can feed a `dac~` inlet directly OR be the second signal
    /// of a binop (resolved through the same `resolve_signal` path).
    Sig(usize, f32),
    /// A `*~` node: `(source node index, left signal, right operand)`. Left is
    /// always a signal; right is a scalar creation-arg or a second signal.
    Mul(usize, Box<Signal>, BinRight),
    /// A `+~` node — the sibling binop of `*~`. `(source node index, left
    /// signal, right operand)`. Same shape as `Mul`: left is always a signal,
    /// right is a scalar creation-arg (`+~ <k>`) or a second signal (two-signal
    /// `+~`). Lowered to a plain `fadd` (0 fast-math, C2), not a new kernel.
    Add(usize, Box<Signal>, BinRight),
    /// A `-~` node — the non-commutative sibling binop. `(source node index,
    /// left signal, right operand)`. Same shape as `Mul`/`Add`: left (inlet 0)
    /// is always a signal, right is a scalar creation-arg (`-~ <k>`) or a second
    /// signal on inlet 1 (two-signal `-~`). Lowered to a plain `fsub` (0
    /// fast-math, C2) — `left - right`; ORDER matters (a − b ≠ b − a). This
    /// matches hvcc's `__hv_sub_f` (`bIn0 - bIn1`), no new kernel.
    Sub(usize, Box<Signal>, BinRight),
    /// A `/~` node — the non-commutative sibling binop. `(source node index,
    /// left signal, right operand)`. Same shape as `Mul`/`Add`/`Sub`: left
    /// (inlet 0) a signal, right a scalar creation-arg (`/~ <k>`) or a second
    /// signal on inlet 1. Lowered to a plain `fdiv` (0 fast-math, C2) —
    /// `left / right`, ORDER matters — WRAPPED in a divide-by-zero guard
    /// `right == 0 ? 0 : left/right` to MATCH hvcc's `__hv_div_f` scalar path
    /// (`(bIn1 != 0.0f) ? (bIn0/bIn1) : 0.0f`, compiled `-DHV_SIMD_NONE` by the
    /// harness; the SIMD paths produce the identical 0-on-zero value via a mask).
    /// This is parity-matching hvcc (C1), NOT an invented guard — a plain fdiv
    /// would diverge wherever the divisor sample crosses zero. No new kernel.
    Div(usize, Box<Signal>, BinRight),
    /// A `max~` node — a comparison-min/max binop, a genuinely NEW lowering KIND
    /// (not arithmetic). `(source node index, left signal, right operand)`. Same
    /// operand shape as `Mul`/`Add` (left inlet 0 a signal; right a scalar
    /// creation-arg `max~ <k>` or a second signal on inlet 1). Lowered to a call
    /// to the `llvm.maxnum.f32` intrinsic — NOT an `fcmp ogt + select`. hvcc maps
    /// `max~` → `SignalMath` "max" (`PdBinopObject.py`), and on the `HV_SIMD_NONE`
    /// path the harness compiles `__hv_max_f(bIn0,bIn1)` = `hv_max_f` = `fmaxf`
    /// (`HvUtils.h`). `llvm.maxnum.f32` is the exact LLVM equivalent of `fmaxf`:
    /// it returns the non-NaN operand when one argument is NaN (and the standard
    /// says −0 < +0 for the ordering), which a naive `fcmp ogt`+`select` does NOT
    /// (it propagates NaN and mishandles signed zero). C1 = match hvcc, so the
    /// intrinsic, not a compare-select. Commutative (`max(a,b)==max(b,a)`), 0
    /// fast-math, no new kernel.
    Max(usize, Box<Signal>, BinRight),
    /// A `min~` node — the sibling comparison-min/max binop. `(source node index,
    /// left signal, right operand)`. Identical operand shape; lowered to a call
    /// to `llvm.minnum.f32` — the LLVM equivalent of hvcc's `fminf` (`__hv_min_f`
    /// → `hv_min_f` → `fminf`, `HV_SIMD_NONE`), non-NaN-propagating, NOT an
    /// `fcmp olt + select`. Commutative, 0 fast-math, no new kernel.
    Min(usize, Box<Signal>, BinRight),
    /// Cycle 56 (w1-cyclone): hvcc's cyclone comparison binops (`PdBinopObject
    /// __PD_HEAVY_DICT_CYCLONE`: `lessthan~` `<~` ... `notequals~`, also spelled
    /// `cyclone/…`) and the cyclone bitwise abstractions (`libs/cyclone/bitand~.pd` =
    /// `__bit_and~f`, `bitor~` = `__bit_or~f`, `bitxor~` = `__exc_or~f`). `(source node
    /// index, op, left signal, right operand)`: the same operand shape as `Max` /
    /// `Min`. HV_SIMD_NONE (HvMath.h): `(a OP b) ? 1.0f : 0.0f` (ordered fcmp; `!=` is
    /// C's unordered-or-not-equal) and `(float) ((int) a OP (int) b)` (fptosi, the
    /// integer op, sitofp). 0 fast-math, no new kernel.
    Cmp(usize, CmpOp, Box<Signal>, BinRight),
    /// Cycle 56: `libs/cyclone/bitnot~.pd` = `__bit_not~f`: `(float) ~((int) x)`.
    BitNot(usize, Box<Signal>),
    /// Cycle 57 (w1-cyclone2): hvcc's `__atan2~f` — `(memo key, left = inlet 0, right =
    /// inlet 1)`. HV_SIMD_NONE (HvMath.h:236, HvUtils.h:250) `atan2f(bIn0, bIn1)`: a
    /// `nobuiltin` call to the target libm's `atan2f` (D-OP1). `libs/cyclone/atan2~.pd`
    /// passes its left inlet~ to inlet 0; `cartopol~.pd` passes `(im, re)`.
    Atan2(usize, Box<Signal>, Box<Signal>),
    /// A standalone `phasor~ <f>` node (cycle 17, D41) — a constant-frequency
    /// SOURCE: `(source node index, phase-slot index)`. hvcc reduces a
    /// `phasor~` with nothing on inlet 0 to `__phasor_k~f` (`HLangPhasor.py`),
    /// whose `HV_SIMD_NONE` kernel (`HvSignalPhasor.h`) is
    /// `out = bitcast<f32>((phase>>9)|0x3F800000) - 1.0f; phase += inc;` with
    /// `phase` zeroed and `inc = (int32)(f*(2^32/sr))` at init
    /// (`HvSignalPhasor.c` `sPhasor_k_init`/`sPhasor_k_updateFrequency`). It
    /// owns its own uint32 phase slot (interned in the same per-node slot table
    /// as `osc~`), and emits the ramp WITHOUT osc~'s polynomial (`phasor_sample`).
    Phasor(usize, usize),
    /// An INTERNAL unary floor (cycle 18, D42) — `(memo key, input signal)`.
    /// NOT a user-facing object: it exists only as the inner node of the
    /// hardcoded `wrap~` composite, mirroring hvcc's `wrap~.pd` body
    /// `pd @hv_obj __floor~f`. hvcc's `__floor~f` (`SignalMath.py` →
    /// `__hv_floor_f`) on the harness's `HV_SIMD_NONE` path is
    /// `hv_floor_f(bIn)` = `floorf` (`HvMath.h`, `HvUtils.h`). Lowered to a call
    /// to the `llvm.floor.f32` intrinsic — the exact LLVM equivalent of `floorf`
    /// — NOT an `fptosi`/`sitofp` round-trip (wrong toward −∞ for negatives and
    /// out of range for |x| ≥ 2^31). 0 fast-math (C2).
    Floor(usize, Box<Signal>),
    /// An INTERNAL stateful one-pole IIR (cycle 19, D43) — `(lop~ node index,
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
    /// load + one store per sample, plain `fmul`/`fsub` (no fma, 0 fast-math, C2).
    /// Cycle 20 (D44): REUSED by `hip~`, whose RPole input is the RAW x
    /// (`FilterInstance::k == None`, no pre-multiply) with `b = -c`; the memo
    /// key is then a synthetic `hip_inner_key` (the hip~ index is the gain's).
    RPole(usize, usize, Box<Signal>),
    /// An INTERNAL fused `rzero~` with `a = 1` (cycle 20, D44) — `(memo key,
    /// filter slot index, input signal)`. NOT user-facing (`rzero~` in a patch
    /// is still an unknown driver). hvcc's `rzero~.pd` is
    /// `x -> -~ left; x -> pd @hv_obj __del1~f -> *~ (right = sig~ 1) -> -~ right`,
    /// i.e. `z = x - del1(x) * 1`. `__hv_del1_f` HV_SIMD_NONE is
    /// `*bOut = o->x; o->x = bIn0;` with `sDel1_init` `o->x = 0.0f`, so per
    /// sample: `d = load x1; store x -> x1; z = x - d`. hvcc's generated C keeps
    /// the `* 1.0f` as a real `__hv_mul_f`; it is an exact IEEE identity for
    /// every non-signalling input (and gcc -O2 folds it), so it is omitted. One
    /// f32 slot per hip~, one load + one store per sample, plain `fsub`.
    RZero(usize, usize, Box<Signal>),
    /// The `hip~` OUTPUT node (cycle 20, D44) — `(hip~ node index, filter slot
    /// index, input signal)`: the abstraction's final `*~` whose right inlet is
    /// the init-time constant gain `g = (c + 1) * 0.5` read every sample
    /// (`__hv_varread_f` + `__hv_mul_f(z, g)`), i.e. `out = z * g`. Plain fmul.
    HipGain(usize, usize, Box<Signal>),
    /// A `noise~` SOURCE (cycle 21, D45) — `(noise~ node index, noise slot
    /// index)`. hvcc's `noise~.pd` body is `var x (int) -> __mul~i (16807) ->
    /// __cast~if -> __mul~f (4.65661e-10) -> outlet~`, with the `__mul~i` output
    /// also written back by `vario x`. HV_SIMD_NONE (generated C, evidence sec 1):
    ///   s = varread(x); s = s * 16807 (int, wraps); out = (float)s * 4.65661e-10f;
    ///   varwrite(x, s)
    /// so the FIRST output sample already uses the post-multiply state. One i32
    /// state slot per noise~, initialised to `hv_noise_init_state(seed)` (the
    /// folded loadbang `random` chain, in effect from sample 0).
    Noise(usize, usize),
    /// An INTERNAL control-coefficient biquad (cycle 22, D46) — `(bp~ node
    /// index, filter slot index, input signal)`. NOT user-facing (`biquad~` in a
    /// patch is still an unknown driver): it is the body of the hardcoded `bp~`
    /// composite, mirroring hvcc's `bp~.pd` `inlet~ -> pd @hv_obj biquad ->
    /// outlet~`, which `HLangBiquad.reduce` turns into `__biquad_k~f` (all five
    /// coefficient inlets control-rate). `__hv_biquad_k_f` HV_SIMD_NONE:
    ///   y = b0*x + b1*xm1 + b2*xm2 - a1*ym1 - a2*ym2;
    ///   xm2 = xm1; xm1 = x; ym2 = ym1; ym1 = y;
    /// evaluated left-to-right in f32 (plain fmul/fadd/fsub, no fma, 0
    /// fast-math, C2). Four f32 state slots per bp~, coefficients folded at init.
    Biquad(usize, usize, Box<Signal>),
    /// A DELAYED signal `r~` read (cycle 23, D47) — `(r~ node index, var slot)`.
    /// hvcc schedules this `__varread~f` before the var's `__varwrite~f` in the
    /// same sample (see `SendRecvPlan`), so it yields the value the `s~` input
    /// had on the PREVIOUS sample (slot zero-initialised, `sVarf_init(.., 0.0f)`).
    /// Lowered as one load of a centralised f32 slot at the START of each sample
    /// (pre-seeded into the per-sample memo) and one store of the `s~` input at
    /// the END of the sample. An ALIAS `r~` (read after write) has no variant:
    /// it resolves directly to the `s~` input signal.
    VarRead(usize, usize),
    /// hvcc's `__fma~f` (cycle 26, R16; see `FmaPlan`) — `(add memo key, a, b,
    /// c)` = `fmaf(a, b, c)`: a `*~` (`a` times `b`, `b` a scalar arg or a
    /// signal) fused into the `__add~f` it alone feeds, `c` that add's other
    /// input (a signal, or the `+~ k` scalar). Lowered to ONE `llvm.fma.f32`
    /// call (one rounding, = HV_SIMD_NONE `hv_fma_f` = `fmaf`), never a
    /// fast-math / `contract` flag (C2). Memoised under the ADD's key.
    Fma(usize, Box<Signal>, BinRight, BinRight),
    /// hvcc's SignalMath unary objects (cycle 27) — `(memo key, op, input)`.
    /// `abs~` / `exp~` / `q8_sqrt~` are pd2hv one-object abstractions
    /// (`libs/pd/abs~.pd:5` `pd @hv_obj __abs~f`, `exp~.pd:7` `__exp~f`,
    /// `q8_sqrt~.pd:7` `__sqrt~f`; HLangUnop.py:42-44). HV_SIMD_NONE
    /// (HvMath.h:273 / :298 / :314-332) -> `hv_sqrt_f` / `hv_abs_f` / `hv_exp_f`
    /// = `sqrtf` / `fabsf` / `expf` (HvUtils.h:251-253), confirmed as
    /// `__hv_abs_f` / `__hv_exp_f` / `__hv_sqrt_f` calls in hvcc's generated
    /// `process()`. Lowered to `llvm.fabs.f32` / `llvm.exp.f32` (target libm
    /// `expf`) / `llvm.sqrt.f32`, 0 fast-math (C2). Also `cos~`'s inner `abs~`.
    Unary(usize, UnOp, Box<Signal>),
    /// hvcc's `sqrt~` (cycle 28) — `(sqrt~ node index, input)`. NOT `q8_sqrt~`:
    /// `libs/pd/sqrt~.pd` is `x -> pd @hv_obj __gt~f (right = sig~ 0)`,
    /// `x -> pd @hv_obj __sqrt~f`, both into `pd @hv_obj __and~f` (left = the
    /// comparison, right = the root). hvcc emits the `@hv_obj` kernels and NOT
    /// the `__gt~f` sub-canvas's vanilla fallback body (generated C:
    /// `__hv_zero_f; __hv_gt_f(x, 0); __hv_sqrt_f(x); __hv_and_f(gt, s)`).
    /// HV_SIMD_NONE (HvMath.h): `gt = (x > 0) ? 1.0f : 0.0f`; `s = sqrtf(x)`;
    /// `and`: `(gt == 0 || s == 0) ? 0.0f : (gt == 1 ? s : ..)` — a SELECT on a
    /// 1.0/0.0 mask, NOT a bitwise and (only the SIMD paths use an all-ones bit
    /// mask). Lowered as `fcmp ogt x, 0`, `llvm.sqrt.f32`, `fcmp oeq s, 0`,
    /// `select(gt && !(s == 0), s, +0.0)`, 0 fast-math (C2).
    SqrtPos(usize, Box<Signal>),
    /// hvcc's user-facing `rpole~` (cycle 28) — `(rpole~ node index, own state
    /// slot, x, coefficient)`. `libs/pd/rpole~.pd`: left `inlet~` (x) ->
    /// `pd @hv_obj __rpole~f` inlet 0; right `inlet~` (a) -> `*~ -1` -> inlet 1.
    /// Generated C: `__hv_neg_f(a)` (HV_SIMD_NONE `bIn * -1.0f`) then
    /// `__hv_rpole_f(x, b)` = `y = x - b * ym; ym = y` (HvSignalRPole.h, NONE),
    /// `ym = 0` at init. With NOTHING on the right inlet hvcc wires the ZERO
    /// buffer straight into inlet 1 (no neg): `coef == None` => `b = +0.0`.
    /// The creation arg is ignored (measured). Plain fmul/fsub, 0 fast-math.
    RPoleSig(usize, usize, Box<Signal>, Option<Box<Signal>>),
    /// hvcc's user-facing `rzero~` / `rzero_rev~` (cycle 28) — `(node index,
    /// own delay slot, x, coefficient, reversed)`. `__hv_del1_f` NONE:
    /// `d = o->x; o->x = x` (`x = 0` at init). `rzero~.pd`: `z = x - d * a`;
    /// `rzero_rev~.pd`: `z = d - x * a` (`__hv_mul_f` then `__hv_sub_f`, no fms:
    /// the mul feeds the sub's RIGHT inlet). With nothing on the right inlet
    /// hvcc drops the `*~` (and so the `-~`'s right operand): rzero~ outputs `x`,
    /// rzero_rev~ outputs `d` (generated C). Creation arg ignored (measured).
    RZeroSig(usize, usize, Box<Signal>, Option<Box<Signal>>, bool),
    /// hvcc's user-facing complex filters `cpole~` / `czero~` / `czero_rev~`
    /// (cycle 31) — `(memo key, node index, own state slot, kind, outlet,
    /// inputs)`. TWO outlets (0 = real, 1 = imaginary) computed together: the
    /// memo key is the node index for outlet 0 and `cfilt_out1_key(node)` for
    /// outlet 1, and evaluating either stores BOTH in the per-sample memo (one
    /// state update per sample). `inputs` = the four signal inlets in hvcc's
    /// inlet order (`None` = unconnected; only cpole~ inlets 1..3 may be). See
    /// `eval_node` for the per-sample recurrences read from hvcc's generated C.
    CFilt(usize, usize, usize, FilterKind, usize, Vec<Option<Signal>>),
    /// A fixed-delay `delread~` (cycle 32) — `(delread~ node index, index into
    /// the delay plan's `used` readers)`. Like a delayed `r~` it is loaded from
    /// its table at a fixed point of each sample (before or after the table's
    /// write, per `DelayReader::read_first`) and pre-seeded into the memo.
    DelRead(usize, usize),
    /// A variable-delay `vd~` / `delread4~` (cycle 33, B14) — `(node index,
    /// index into the delay plan's `used_vd`, delay-time signal in ms)`. hvcc's
    /// `libs/pd/vd~.pd` op chain on the `delwrite~` table, evaluated where the
    /// graph walk reaches it (so a vd~ in its own writer's input chain reads
    /// before the write, every other vd~ after it — hvcc's schedule). See
    /// `eval_node`.
    VdRead(usize, usize, Box<Signal>),
    /// A control-driven source (cycle 35, R26; `crate::control`) — `(node
    /// index)`: a `line~`, or a message-driven `phasor~` (`__phasor_k~f` with a
    /// mutable increment cell). Neither reads a signal, so its sample is
    /// computed at the start of each sample, right after that sample's due
    /// control events (`emit_block_loop`), and pre-seeded into the memo.
    Ctl(usize),
    /// hvcc's signal-rate `phasor~` (cycle 35) — `(node index, phase slot,
    /// frequency signal)`: `__hv_phasor_f` HV_SIMD_NONE (HvSignalPhasor.h:102-107)
    /// `out = bits((phase >> 9) | 0x3F800000) - 1.0f; phase += (int)(in * f2sc)`.
    PhasorSig(usize, usize, Box<Signal>),
    /// Cycle 42 (B38): an `osc~` with a SIGNAL on its frequency inlet 0 —
    /// `(node index, phase slot, frequency signal)`. hvcc's `libs/pd/osc~.pd`
    /// is `@hv_obj phasor` + the cosine stage; HLangPhasor.reduce picks the
    /// signal-input `__phasor~f` (`sPhasor_init`: phase 0, f2sc =
    /// (float)(2^32/sr); the creation arg is unused), so per sample:
    /// `p = bits((phase>>9)|0x3F800000) - 1.0f; phase += (int)(in * f2sc);`
    /// then EXACTLY the constant osc~'s cosine stage (`osc_sample`, 2 fma).
    /// Evidence: `harness/evidence/oscsig-cycle42/hvcc_quotes.txt`.
    OscSig(usize, usize, Box<Signal>),
    /// hvcc's `samphold~` (cycle 38) — `(node index, filter slot, x, control)`.
    /// `libs/pd/samphold~.pd`: right `inlet~` (control c) -> `__del1~f` and ->
    /// `__lt~f` inlet 0, `__del1~f` -> `__lt~f` inlet 1, `__lt~f` -> inlet 1 of
    /// `__samphold~f`, left `inlet~` (x) -> its inlet 0. Generated C (evidence
    /// `sigbr-cycle38/hvcc_process_samphold_mtof.txt`): `__hv_del1_f(c) -> d`,
    /// `__hv_lt_f(c, d)`, `__hv_samphold_f(x, lt)`. HV_SIMD_NONE: del1 `d = o->x;
    /// o->x = c` (HvSignalDel1.h), lt `(c < d) ? 1.0f : 0.0f` (HvMath.h:643),
    /// samphold `if (lt != 0.0f) o->s = x; out = o->s` (HvSignalSamphold.h);
    /// `sDel1_init` x = 0, `sSamphold_init` s = 0. Lowered as one `fcmp olt` + a
    /// `select` (identical for every input incl. NaN), two zeroed f32 cells.
    Samphold(usize, usize, Box<Signal>, Box<Signal>),
    /// Cycle 61 (B66): an `adc~` outlet — `(memo key, input buffer index)`. hvcc's HLangAdc
    /// reduces outlet k to a `__inlet` whose buffer is `("input", channels[k] - 1)` (quotes
    /// adc-cycle61 [V1]) and the generated process() loads EVERY input buffer of the sample
    /// with `__hv_load_f(inputBuffers[i]+n, ..)` = `*bOut = *bIn` on HV_SIMD_NONE ([C2] [C5])
    /// before any output is stored. Lowered (ctx ABI only, `pdlang_process_in`) as one f32
    /// load of `in[c * n + i]` at the START of each sample, pre-seeded into the memo.
    Adc(usize, usize),
    /// Cycle 69 (w1-fm5): one k-rate value of a `vcf~` — `(filter slot, j)`: j = 0 min~ right (q or -1), 1 *~
    /// invq, 2 *~ ampcorrect (the creation q's folded constants, `FilterInstance::vc`, or the run-time queue's
    /// cells pre-seeded under `vcf_coef_key` after the sample's due messages), 3 = 6.28319 / sr
    /// (`FilterInstance::k`). Memo key `vcf_coef_key(slot, j)`.
    VcfCoef(usize, usize),
}

/// Cycle 61 (B66): memo key of `adc~` node `node`'s outlet `outlet`. A region
/// (`usize::MAX / 128` downward) below `usize::MAX / 64` (the catch / fan-in regions above
/// it) and distinct per (node, outlet) for outlet < 64.
fn adc_out_key(node: usize, outlet: usize) -> usize {
    usize::MAX / 128 - 64 * node - outlet
}

/// Cycle 61 (B66): hvcc's `adc~` channel list (pd2hv PdAudioIoObject.to_hv, quotes adc-cycle61
/// [P2]): no creation arg = `[1, 2]`, else Python `int()` of every arg. Outlet k reads channel
/// `channels[k]` (one-indexed). Hard errors (C6): a non-integer arg (hvcc's int() raises), a
/// channel outside 1..=64 (channel 0 makes hvcc index input buffer -1; > 64 is unverified).
pub fn adc_channels(n: &pdparse::Node) -> Result<Vec<usize>, String> {
    if n.body.is_empty() {
        return Ok(vec![1, 2]);
    }
    n.body
        .iter()
        .map(|tok| {
            let digits = tok.strip_prefix('+').unwrap_or(tok);
            if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                return Err(format!(
                    "adc~ (node {}) channel argument `{}` is not an integer (hvcc parses it with \
                     int())",
                    n.index, tok
                ));
            }
            let c: u64 = digits.parse().unwrap_or(u64::MAX);
            if !(1..=64).contains(&c) {
                return Err(format!(
                    "adc~ (node {}) channel {} is outside 1..64",
                    n.index, tok
                ));
            }
            Ok(c as usize)
        })
        .collect()
}

/// Cycle 61 (B66): hvcc's `numInputBuffers` = `max(input_channel_set)` over EVERY `adc~` of the
/// patch, connected or not (quotes [V2] [V4]; measured: an unconnected `adc~ 4` gives 4,
/// hvcc_gen_C.txt g4). 0 without an `adc~`.
/// Cycle 64 (measurement only, `pdlang dev queue-diag`): the run-time queue's own verdict on `patch` after the
/// front-end rewrites `build_graph_module` applies first, and the class check with env~ admitted; the route a real
/// emit takes may report a different (earlier) text (B26).
pub fn queue_diag(patch: &Patch) -> Result<String, String> {
    let cyc = crate::control::drop_cyclone_bitwise_messages(patch);
    let cyc = crate::control::insert_cyclone_cmp_vars(&cyc);
    let cyc = crate::control::insert_binop_vars(&cyc);
    let p = crate::control::desugar_gui(&cyc);
    crate::control::check_lowered_classes_env(&p, true, true)?;
    let q = crate::control::build_queue(&p)?;
    Ok(format!(
        "targets {} delays {} envs {} capacity {}",
        q.targets.len(),
        q.delays.len(),
        q.envs.len(),
        q.capacity
    ))
}

/// Cycle 67 (measurement only, `pdlang dev queue-diag --all`): [`crate::control::queue_census`] after the same
/// front-end rewrites as [`queue_diag`]: every reason the run-time queue path refuses the patch, one per line.
pub fn queue_census(patch: &Patch) -> Vec<String> {
    let cyc = crate::control::drop_cyclone_bitwise_messages(patch);
    let cyc = crate::control::insert_cyclone_cmp_vars(&cyc);
    let cyc = crate::control::insert_binop_vars(&cyc);
    let p = crate::control::desugar_gui(&cyc);
    crate::control::queue_census(&p)
}

pub fn adc_num_inputs(patch: &Patch) -> Result<usize, String> {
    let mut m = 0;
    for n in patch.nodes.iter().filter(|n| n.name == "adc~") {
        for c in adc_channels(n)? {
            m = m.max(c);
        }
    }
    Ok(m)
}

/// Memo key of OUTLET 1 (imaginary) of a `cpole~` / `czero~` / `czero_rev~`
/// node (cycle 31; outlet 0 keeps the node's own index). A region
/// (`usize::MAX / 16` downward) disjoint from `cos_inner_key` (`usize::MAX / 8`
/// downward), `fanin_add_key` (`usize::MAX / 4`), `hip_inner_key` and
/// `clip_inner_key` for any realistic node index.
fn cfilt_out1_key(node: usize) -> usize {
    usize::MAX / 16 - node
}

/// The SignalMath unary op of a `Signal::Unary` (cycle 27).
#[derive(Clone, Copy, Debug, PartialEq)]
enum UnOp {
    Abs,
    Exp,
    Sqrt,
    /// hvcc's `__log2~f` (cycle 41, B33; `HvMath.h:75-102` HV_SIMD_NONE):
    /// `1.442695040888963f * logf(x)`, a libm `logf` CALL (natural log) then
    /// one binary32 multiply. Lowered by `log2_f32`, NOT an intrinsic.
    Log2,
    /// Cycle 57 (w1-cyclone2): the cyclone transcendental ops (`libs/cyclone/<name>~.pd` =
    /// `__sin~f` .. `__atanh~f`). HV_SIMD_NONE (HvMath.h:104-262) = `hv_<op>_f` = the libm
    /// float function (HvUtils.h:238-249: `sinf cosf tanf asinf acosf atanf sinhf coshf tanhf
    /// asinhf acoshf atanhf`): NO hvcc approximation. Lowered as a `nobuiltin` call to the
    /// SAME libm function of the target (`libm_call_f32`, D-OP1), never constant-folded with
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
    /// Cycle 57: hvcc's `__bitsafe~f` (HvMath.h:1156-1168, HV_SIMD_NONE): `isnan(x) ||
    /// isinf(x) ? 0.0f : x` — lowered as `fabs(x) < +inf ? x : +0.0` (ordered `olt`: false
    /// exactly for NaN and +-inf), no libm call.
    Bitsafe,
}

impl UnOp {
    /// The LLVM intrinsic = hvcc's HV_SIMD_NONE libm function (see `Unary`).
    /// `Log2` has none: it is a `nobuiltin` call to the target's `logf`
    /// (`log2_f32`), so this returns the libm symbol name for it. Cycle 57: the
    /// cyclone transcendental ops return their libm symbol (`libm_call_f32`);
    /// `Bitsafe` is a compare + select (it returns the fabs intrinsic it uses).
    fn intrinsic(self) -> &'static str {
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
        }
    }

    /// Cycle 57: a cyclone transcendental op lowered as a libm call.
    fn is_libm(self) -> bool {
        !matches!(
            self,
            UnOp::Abs | UnOp::Exp | UnOp::Sqrt | UnOp::Log2 | UnOp::Bitsafe
        )
    }
}

/// Cycle 57 (w1-cyclone2): the one-inlet cyclone transcendental abstractions
/// (`libs/cyclone/<name>~.pd`, quotes [L1]-[L12]): `(heavy op, followed by __bitsafe~f)`.
/// pd2hv finds a bare name in `libs/cyclone/` (no `libs/pd` / `libs/else` file has these
/// names, measured) and `cyclone/<name>~` through `libs/<sub>/` ([P3]).
fn cyclone_unop(name: &str) -> Option<(UnOp, bool)> {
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

/// Cycle 57: the multi-inlet cyclone transcendental abstractions ([L13]-[L15]).
fn is_cyclone_trig2(name: &str) -> bool {
    matches!(
        name.strip_prefix("cyclone/").unwrap_or(name),
        "atan2~" | "poltocar~" | "cartopol~"
    )
}

/// Cycle 56 (w1-cyclone): the cyclone comparison / bitwise signal ops (`Signal::Cmp`).
#[derive(Clone, Copy, Debug, PartialEq)]
enum CmpOp {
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

/// Cycle 56: the binary cyclone signal class of `name` (pd2hv `PdBinopObject
/// __PD_HEAVY_DICT_CYCLONE`, bare and `cyclone/` spellings; and the `libs/cyclone`
/// bitwise abstractions, found by pd2hv as `libs/cyclone/<name>.pd` or, spelled
/// `cyclone/<name>`, as `libs/cyclone/<name>.pd` through `libs/<sub>/`). `true` = a
/// bitwise abstraction (its creation args are not read by its body).
fn cyclone_binop(name: &str) -> Option<(CmpOp, bool)> {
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

/// Cycle 56: `bitnot~` / `cyclone/bitnot~` (`libs/cyclone/bitnot~.pd` = `__bit_not~f`).
fn is_cyclone_bitnot(name: &str) -> bool {
    name.strip_prefix("cyclone/").unwrap_or(name) == "bitnot~"
}

/// Cycle 56: a cyclone bitwise abstraction (`bitand~` `bitor~` `bitxor~` `bitnot~`): its
/// `inlet~`s feed the heavy signal op only, so hvcc's generated C builds a message sent into
/// one and sends it NOWHERE (test-bit-and's `mode $1`, `hvcc_gen_C.txt`).
pub fn is_cyclone_bitwise(name: &str) -> bool {
    matches!(cyclone_binop(name), Some((_, true))) || is_cyclone_bitnot(name)
}

/// Cycle 56: every cyclone signal class pdlang's signal walk lowers.
pub fn is_cyclone_signal_class(name: &str) -> bool {
    cyclone_binop(name).is_some()
        || is_cyclone_bitnot(name)
        || cyclone_unop(name).is_some()
        || is_cyclone_trig2(name)
}

/// Cycle 57 (B65 a): a cyclone COMPARISON binop (pd2hv `PdBinopObject`, quotes [P1] [P2]);
/// NOT the bitwise abstractions (their `inlet~`s are plain abstraction inlets).
pub fn is_cyclone_comparison(name: &str) -> bool {
    matches!(cyclone_binop(name), Some((_, false)))
}

impl Signal {
    /// Cycle 66: the direct sub-trees of this node (every operand, in no particular order).
    fn kids(&self) -> Vec<&Signal> {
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
            | Signal::Cmp(_, _, l, r) => std::iter::once(&**l).chain(br(r)).collect(),
            Signal::Fma(_, a, b, c) => std::iter::once(&**a).chain(br(b)).chain(br(c)).collect(),
            Signal::Atan2(_, a, b) | Signal::Samphold(_, _, a, b) => vec![&**a, &**b],
            Signal::BitNot(_, s)
            | Signal::Floor(_, s)
            | Signal::Unary(_, _, s)
            | Signal::SqrtPos(_, s)
            | Signal::RPole(_, _, s)
            | Signal::RZero(_, _, s)
            | Signal::HipGain(_, _, s)
            | Signal::Biquad(_, _, s)
            | Signal::VdRead(_, _, s)
            | Signal::PhasorSig(_, _, s)
            | Signal::OscSig(_, _, s) => vec![&**s],
            Signal::RPoleSig(_, _, x, a) | Signal::RZeroSig(_, _, x, a, _) => {
                std::iter::once(&**x).chain(a.as_deref()).collect()
            }
            Signal::CFilt(_, _, _, _, _, ins) => ins.iter().flatten().collect(),
            Signal::Osc(..)
            | Signal::Sig(..)
            | Signal::Phasor(..)
            | Signal::Noise(..)
            | Signal::VarRead(..)
            | Signal::DelRead(..)
            | Signal::Ctl(..)
            | Signal::Adc(..)
            | Signal::VcfCoef(..) => Vec::new(),
        }
    }

    /// Cycle 66: the sub-tree whose memo key is `node` (depth-first), if any.
    fn find(&self, node: usize) -> Option<&Signal> {
        if self.node_index() == node {
            return Some(self);
        }
        self.kids().into_iter().find_map(|k| k.find(node))
    }

    /// The parsed node index this signal is the output of (the memoisation key).
    fn node_index(&self) -> usize {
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
            Signal::Fma(ni, _, _, _) => *ni,
            Signal::Unary(ni, _, _) => *ni,
            Signal::SqrtPos(ni, _) => *ni,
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
        }
    }
}

/// The right operand of a signal binop (`*~` or `+~`): a scalar creation-arg,
/// or a second signal. Shared by `Mul` and `Add` — both have the identical
/// two-signal / signal×scalar shape, differing only in the LLVM op emitted.
#[derive(Clone)]
enum BinRight {
    Scalar(f64),
    Signal(Box<Signal>),
}

/// How one signal `r~`/`receive~` node resolves (cycle 23, D47).
#[derive(Debug, Clone, PartialEq)]
enum ReadKind {
    /// hvcc's `__varread~f` runs AFTER the var's `__varwrite~f` in the same
    /// sample: the `r~` output IS the `s~` input (pure alias, no state). The
    /// payload is the `s~` node whose inlet-0 signal is aliased.
    Alias(usize),
    /// Exactly two connected `s~` with this name and the `r~` reached only after
    /// every write: hvcc's per-receive `__add~f(read(var0), read(var1))`
    /// (generated C verified, evidence section 1). Payload: the two `s~` nodes in
    /// file order.
    Sum2(usize, usize),
    /// hvcc's `__varread~f` runs BEFORE the var's write in the same sample, so
    /// the `r~` sees the PREVIOUS sample (var zero-initialised by
    /// `sVarf_init(.., 0.0f, ..)`). Payload: the `s~` node that writes the var.
    Delayed(usize),
    /// A `catch~` with >= 2 connected `throw~` (cycle 38). hvcc's
    /// `remap_send_receive` (HeavyGraph.py:573-598) gives the receive ONE
    /// `__add~f`: read(var0) on inlet 0, every other read on inlet 1, which
    /// `cascade_expansion` folds left: `r0 + ((r1 + r2) + r3) ..` (generated C,
    /// evidence `sigbr-cycle38/hvcc_process_throw_catch.txt`). Each element is
    /// `(throw~ node, delayed)`: `delayed` iff the read of that throw's var is
    /// scheduled before its write (same rule as `Delayed`, per var).
    Mix(Vec<(usize, bool)>),
    /// Not lowerable (honest hard error when the `r~` is reached, C6).
    Error(String),
}

/// Signal `s~`/`r~` resolution plan (cycle 23, D47), built ONCE per patch
/// before the graph walk. It reproduces hvcc's semantics exactly as read from
/// its sources AND its generated C (evidence section 1):
///
/// * `PdSendObject`/`PdReceiveObject` give every `s~ N`/`r~ N` (and the
///   `send~`/`receive~` spellings) the registered name `sndrcv_sig_N`;
///   `HeavyGraph.add_object` registers objects in FILE order, so the name dict
///   (`LocalVars`) lists names in the order of their FIRST `s~`/`r~` object.
/// * `HeavyGraph.remap_send_receive` walks names in that order and, per name,
///   appends one `__var~f` + one `__varwrite~f` per connected `s~` (file
///   order); each `r~` gets its own `__varread~f` (several sends: one read per
///   send summed by an `__add~f`). All s~/r~ objects are then removed.
/// * `order_signal_objects` iterates the graph's LEAVES in insertion order and
///   emits each leaf's not-yet-ordered parents depth-first. The `__varwrite~f`
///   leaves are the first IR objects in the graph (every other object is
///   re-added by `reduce`, which runs after the remap), so ALL writes are
///   scheduled first, in remap order, each preceded by its not-yet-scheduled
///   input chain; a `__varread~f` is a root (no inlets). Hence a read is
///   scheduled the first time a write's input chain reaches it, or after every
///   write if no write's chain contains it.
///
/// So an `r~` of name N sees the CURRENT sample unless the earliest write whose
/// input chain contains it is at or before N's own write in that order (a
/// chain `s~ b <- .. <- r~ a` with `b` registered before `a`, or a feedback loop
/// `r~ N -> .. -> s~ N`): then it reads the previous sample. Both cases were
/// confirmed in hvcc's generated `process()` (evidence: j_chain_ba, j2,
/// h_feedback vs i_chain_ab, a/b/c/e).
#[derive(Debug, Default)]
struct SendRecvPlan {
    /// Per `r~` node index: how it resolves.
    reads: std::collections::HashMap<usize, ReadKind>,
    /// Interned one-sample var slots, first-encounter order: the `s~` node index
    /// whose input is stored into the slot at the end of every sample. Interned
    /// lazily during resolution so an unreachable delayed `r~` costs nothing.
    vars: std::cell::RefCell<Vec<usize>>,
    /// hvcc's effective per-inlet signal-connection order (cycle 25, R18): the
    /// order `cascade_expansion` folds a fan-in in. Built with the plan because
    /// hvcc's `remap_send_receive` is one of the steps that permutes it.
    inlet_order: InletOrder,
    /// Fixed-delay `delwrite~` / `delread~` plan (cycle 32). Empty for every
    /// patch without delay lines.
    delay: DelayPlan,
    /// The static loadbang event schedule (cycle 35, R26; `crate::control`).
    /// `None` for every patch without control.
    ctl: Option<ControlPlan>,
    /// Cycle 61 (B66): `adc~` is lowered (ctx ABI only; the render ABI keeps its refusal text).
    adc_ok: bool,
    /// Cycle 61: every reached `adc~` outlet `(memo key, input buffer index)`, first-encounter
    /// order; each is loaded at the start of every sample (`emit_block_loop`).
    adc_used: std::cell::RefCell<Vec<(usize, usize)>>,
    /// Cycle 61: hvcc's numInputBuffers (`adc_num_inputs`); 0 = no `adc~` (or the render ABI).
    num_inputs: usize,
}

/// Pseudo-inlet holding the REST of an identity binop's split left-inlet list
/// (`+~ 0` / `-~ 0` / `*~ 1` / `/~ 1` with >1 left connections, see
/// `InletOrder`). No supported object has an inlet this high.
const IDENT_REST_INLET: usize = 7;

/// Memo key of the `j`-th (j >= 1) implicit `__add~f` hvcc's `cascade_expansion`
/// builds for the fan-in into `(dst, inlet)` (cycle 25, R18). A region
/// (`usize::MAX / 4` downward) disjoint from `hip_inner_key` (`usize::MAX / 2`
/// downward) and `clip_inner_key`/`wrap_inner_key` (`usize::MAX` downward) for
/// any realistic node index, and distinct per (dst, inlet, j) for j < 2^16.
fn fanin_add_key(dst: usize, inlet: usize, j: usize) -> usize {
    usize::MAX / 4 - ((dst * 8 + inlet) << 16) - j
}

/// hvcc's effective order of the signal connections into every inlet (cycle 25,
/// R18). Pd sums every signal connection into one inlet; hvcc makes that sum
/// explicit in `HeavyGraph.cascade_expansion` (HeavyGraph.py:646-688) as a
/// LEFT FOLD of `__add~f` over `o.inlet_connections[i]`: `((c0 + c1) + c2) + ..`.
/// f32 addition is commutative but NOT associative, so the ORDER of that list
/// decides the bits. It is NOT the `#X connect` order: it is the connect order
/// as permuted by the graph rewrites that run BEFORE `cascade_expansion`
/// (`HeavyGraph.prepare`, HeavyGraph.py:441-455), which this struct replays:
///
/// 1. `connect_objects` appends in `#X connect` (file) order.
/// 2. `remap_send_receive` (HeavyGraph.py:528-604): for each send name with a
///    connected `s~` (registration order = first `s~`/`r~` object of the name),
///    every `r~` of that name (file order) has its outlet connections re-sourced
///    from a new `__varread~f`/`__add~f`. A re-sourced connection is removed from
///    its destination inlet list and APPENDED at the end
///    (`HeavyLangObject.replace_connection`, HeavyLangObject.py:264-267:
///    "connection order doesn't matter at the inlet").
/// 3. `reduce` (HeavyGraph.py:606-644) iterates the original objects in file
///    order. Abstractions (`osc~ phasor~ sig~ noise~ lop~ hip~ bp~ clip~ wrap~`,
///    all `pd2hv/libs/pd/*.pd` graphs) reduce to themselves: their connections
///    never move. An `HLangBinop` (`*~ +~ -~ /~ max~ min~`) is replaced by an IR
///    object, so each of its OUTLET connections is appended at the end of its
///    destination's list at that moment, while its own INLET lists move
///    order-preserving. `dac~` (`HLangDac`) only moves its inlet lists
///    order-preserving. An identity binop (`+~ 0`, `-~ 0`, `*~ 1`, `/~ 1`, right
///    inlet unconnected, HLangBinop.py:100-125) with >1 left connections becomes
///    ONE `__add~f` with the current first connection on inlet 0 and the rest
///    on inlet 1 (`IDENT_REST_INLET` here), so its value is `c0 + fold(rest)`.
///
/// Verified in hvcc's GENERATED C for 3- and 4-edge fan-in in non-sorted
/// connect order with mixed-magnitude sources (evidence
/// `harness/evidence/fanin-cycle25-native.txt` section 1) and by inf dB renders.
#[derive(Debug, Default)]
struct InletOrder {
    /// (dst node, inlet) -> indices into `patch.edges`, in hvcc's order.
    lists: std::collections::HashMap<(usize, usize), Vec<usize>>,
    /// Identity binops hvcc split into `c0 + fold(rest)` (see above).
    ident_split: std::collections::HashSet<usize>,
    /// `*~ 0` nodes: hvcc removes them AND their connections (HLangBinop.py:
    /// "this object does nothing at all"). Feeding a fan-in is a hard error.
    dropped: std::collections::HashSet<usize>,
}

/// `Some(k)` if `node` is a signal binop whose right operand is the creation-arg
/// scalar `k` with NOTHING connected to inlet 1 (hvcc's `f_` connection format).
fn binop_scalar_arg(patch: &Patch, node: &pdparse::Node) -> Option<f64> {
    if !matches!(
        node.name.as_str(),
        "*~" | "+~" | "-~" | "/~" | "max~" | "min~"
    ) {
        return None;
    }
    let k = node.args.first().and_then(|a| a.as_num())?;
    if patch
        .edges
        .iter()
        .any(|e| e.dst_node == node.index && e.dst_inlet == 1)
    {
        return None;
    }
    Some(k)
}

impl InletOrder {
    fn build(patch: &Patch) -> InletOrder {
        let mut io = InletOrder::default();
        for (i, e) in patch.edges.iter().enumerate() {
            io.lists
                .entry((e.dst_node, e.dst_inlet))
                .or_default()
                .push(i);
        }
        let mut nodes: Vec<&pdparse::Node> = patch.nodes.iter().collect();
        nodes.sort_by_key(|n| n.index);
        let out_edges = |src: usize| -> Vec<usize> {
            (0..patch.edges.len())
                .filter(|&i| patch.edges[i].src_node == src)
                .collect()
        };

        // 2. remap_send_receive: r~ outlet connections re-sourced (appended).
        let sr_name = |n: &pdparse::Node| -> Option<String> {
            sendrecv_class(&n.name)?;
            match n.args.as_slice() {
                [pdparse::Arg::Sym(s)] => Some(format!("{}{}", sendrecv_ns(&n.name), s)),
                _ => None,
            }
        };
        let mut names: Vec<String> = Vec::new();
        for n in &nodes {
            if let Some(nm) = sr_name(n) {
                if !names.contains(&nm) {
                    names.push(nm);
                }
            }
        }
        for nm in &names {
            let connected_send = nodes.iter().any(|n| {
                sendrecv_class(&n.name) == Some(true)
                    && sr_name(n).as_deref() == Some(nm.as_str())
                    && patch.edges.iter().any(|e| e.dst_node == n.index)
            });
            if !connected_send {
                continue;
            }
            for r in nodes.iter().filter(|n| {
                sendrecv_class(&n.name) == Some(false) && sr_name(n).as_deref() == Some(nm.as_str())
            }) {
                for i in out_edges(r.index) {
                    io.move_to_end(i);
                }
            }
        }

        // 3. reduce: binops in file order (dac~ and abstractions never permute).
        for n in &nodes {
            // Cycle 61 (B66): HLangAdc.reduce replaces the adc by `__inlet` objects, appending
            // each connection at its destination inlet's end, outlet by outlet (quotes adc-cycle61
            // [V1] [V6]; measured on a fan-in, hvcc_gen_C.txt g5).
            if n.name == "adc~" {
                let outlets = adc_channels(n).map(|c| c.len()).unwrap_or(0);
                for o in 0..outlets {
                    let es: Vec<usize> = out_edges(n.index)
                        .into_iter()
                        .filter(|&i| patch.edges[i].src_outlet == o)
                        .collect();
                    for i in es {
                        io.move_to_end(i);
                    }
                }
                continue;
            }
            if !matches!(n.name.as_str(), "*~" | "+~" | "-~" | "/~" | "max~" | "min~") {
                continue;
            }
            if let Some(k) = binop_scalar_arg(patch, n) {
                let identity = match n.name.as_str() {
                    "+~" | "-~" => k == 0.0,
                    "*~" | "/~" => k == 1.0,
                    _ => false,
                };
                if identity {
                    let left = io.lists.entry((n.index, 0)).or_default();
                    if left.len() > 1 {
                        let rest = left.split_off(1);
                        io.lists.insert((n.index, IDENT_REST_INLET), rest);
                        io.ident_split.insert(n.index);
                    }
                } else if n.name == "*~" && k == 0.0 {
                    io.dropped.insert(n.index);
                }
            }
            for i in out_edges(n.index) {
                io.move_to_end(i);
            }
        }
        io
    }

    /// Remove edge `i` from whichever inlet list holds it and append it there.
    fn move_to_end(&mut self, i: usize) {
        for list in self.lists.values_mut() {
            if let Some(p) = list.iter().position(|x| *x == i) {
                list.remove(p);
                list.push(i);
                return;
            }
        }
    }

    /// The edges into `(dst, inlet)`, in hvcc's fold order.
    fn edges(&self, dst: usize, inlet: usize) -> &[usize] {
        self.lists
            .get(&(dst, inlet))
            .map(|v| v.as_slice())
            .unwrap_or(&[])
    }
}

/// hvcc's `HeavyGraph.fma_replacement` (cycle 26, R16; HeavyGraph.py:693-741,
/// run by `prepare` at :459 AFTER `remap_send_receive` :444, `reduce` :451 and
/// `cascade_expansion` :455). For every `__mul~f`, in the graph's object-dict
/// order, with exactly one connection on each inlet and exactly ONE outlet
/// connection whose destination is an `__add~f` (either inlet) or an `__sub~f`
/// at inlet 0, that destination itself having one connection per inlet and >= 1
/// outlet connection, hvcc builds `__fma~f` / `__fms~f` (inlets: mul-in0,
/// mul-in1, the add's OTHER input) and deletes the mul and the add. Verified
/// against hvcc's GENERATED C (`harness/evidence/fma-cycle26-native.txt`
/// section 1):
///
/// * `__hv_fma_f` HV_SIMD_NONE = `hv_fma_f(a, b, c)` = `fmaf(a, b, c)`
///   (HvMath.h:738-761, HvUtils.h:259-263): ONE rounding. pdlang lowers it to
///   the `llvm.fma.f32` intrinsic (the one osc~ already uses; NOT a fast-math /
///   `contract` flag, C2). `fmaf(a,b,c) == fmaf(a,b,c')` for `c` on either add
///   inlet (f32 addition commutes), so the inlet the mul fed is irrelevant.
/// * `__hv_fms_f` HV_SIMD_NONE = `(bIn0 * bIn1) - bIn2` (HvMath.h:763-787):
///   TWO roundings, i.e. exactly today's `fmul` + `fsub` - so an fms rewrites
///   nothing here (it is recorded only so the classification is complete).
/// * Mul candidates (HLangBinop.py:79-146): a two-signal `*~` (`ff`) and a
///   `*~ k` (`f_`) with `k` not in {0, 1, -1} are `__mul~f` (the scalar is a
///   `__var_k~f` CONNECTION on inlet 1, so it fuses). `*~ 0` is deleted, `*~ 1`
///   is a pass-through (or an `__add~f` with >1 left edges), `*~ -1` is
///   `__neg~f`: none is a mul. After `cascade_expansion` every signal inlet has
///   at most one connection, so the inlet conditions always hold.
/// * Add targets: a two-signal `+~`, `+~ k` (k != 0, `__var_k~f` on inlet 1), an
///   identity split (`+~ 0` / `-~ 0` / `*~ 1` / `/~ 1` with >1 left edges), and
///   every cascade `__add~f` of a fan-in (dac~, s~, binop, abstraction inlet).
///   NOT targets: the dac~ `__add~f` (inlet 1 is the output buffer, zero
///   connections, HLangDac.py:45-56), an `s~` (`__varwrite~f`), a `-~` right
///   inlet, an abstraction (`__graph`) inlet without fan-in.
/// * Order: the object dict holds the reduced `__mul~f`s in the FILE order of
///   their `*~` (reduce iterates objects in insertion order and appends), and an
///   add consumed by an earlier mul is gone, so when two fusable muls feed one
///   add the LOWER node index fuses and the other stays a plain `fmul` feeding
///   the fma's third input. A mul fed by an fma, and an fma feeding a later add,
///   fuse independently (chains).
#[derive(Default)]
struct FmaPlan {
    /// add memo key (`+~` node index, identity-split node index, or
    /// `fanin_add_key`) -> the `*~` node fused into it.
    fused: std::collections::HashMap<usize, usize>,
    /// `*~` nodes whose hvcc behaviour on THIS shape is unverified: lowering one
    /// is a hard error (C6), never a silent mismatch.
    errors: std::collections::HashMap<usize, String>,
}

/// What a `*~`'s single hvcc outlet connection lands on.
enum FmaTarget {
    /// An `__add~f` with this memo key: hvcc builds `__fma~f`.
    Add(usize),
    /// `__sub~f` inlet 0: hvcc builds `__fms~f` = `(a*b)-c`, value-identical to
    /// pdlang's `fmul`+`fsub` (no rewrite).
    Fms,
    /// Anything else: no replacement.
    None,
}

impl FmaPlan {
    fn build(patch: &Patch, srp: &SendRecvPlan) -> FmaPlan {
        let mut plan = FmaPlan::default();
        let io = &srp.inlet_order;
        let mut nodes: Vec<&pdparse::Node> = patch.nodes.iter().collect();
        nodes.sort_by_key(|n| n.index);
        let is_sink = |n: &pdparse::Node| {
            n.name == "dac~" || n.name == "delwrite~" || sendrecv_class(&n.name) == Some(true)
        };
        // A binop hvcc reduces to a pass-through (identity arg, one left edge).
        let passthrough = |n: &pdparse::Node| -> bool {
            match binop_scalar_arg(patch, n) {
                Some(k) => {
                    let ident = match n.name.as_str() {
                        "+~" | "-~" => k == 0.0,
                        "*~" | "/~" => k == 1.0,
                        _ => false,
                    };
                    ident && !io.ident_split.contains(&n.index)
                }
                None => false,
            }
        };
        for m in &nodes {
            if m.name != "*~" {
                continue;
            }
            let is_mul = match binop_scalar_arg(patch, m) {
                Some(k) => k != 0.0 && k != 1.0 && k != -1.0,
                // No scalar arg: the two-signal form (an arg AND an inlet-1 edge
                // is a hard error in resolve_binop_right before we get here).
                None => m.args.first().and_then(|a| a.as_num()).is_none(),
            };
            if !is_mul {
                continue;
            }
            let outs: Vec<usize> = (0..patch.edges.len())
                .filter(|&i| patch.edges[i].src_node == m.index)
                .collect();
            let mut unverified: Option<String> = None;
            for &i in &outs {
                let e = &patch.edges[i];
                let d = match patch.node(e.dst_node) {
                    Some(d) => d,
                    None => continue,
                };
                let dangling = !is_sink(d) && !patch.edges.iter().any(|x| x.src_node == d.index);
                if io.dropped.contains(&d.index) {
                    unverified = Some(format!(
                        "*~ (node {}) feeds `*~ 0` (node {}), which hvcc deletes with its \
                         connections: the resulting fma_replacement is not verified",
                        m.index, d.index
                    ));
                } else if passthrough(d) {
                    unverified = Some(format!(
                        "*~ (node {}) feeds the identity pass-through {} (node {}): hvcc re-routes \
                         the connection before fma_replacement; that shape is not verified",
                        m.index, d.name, d.index
                    ));
                } else if dangling {
                    unverified = Some(format!(
                        "*~ (node {}) feeds {} (node {}) which has no outgoing edge: hvcc's pruning \
                         before fma_replacement is not verified",
                        m.index, d.name, d.index
                    ));
                }
            }
            if let Some(msg) = unverified {
                plan.errors.insert(m.index, msg);
                continue;
            }
            if outs.len() != 1 {
                continue; // fan-out (or no outlet): hvcc does not fuse.
            }
            let i = outs[0];
            let e = &patch.edges[i];
            let target = Self::target(patch, io, i, e);
            if let FmaTarget::Add(key) = target {
                // An add already consumed by a lower-index mul is gone.
                plan.fused.entry(key).or_insert(m.index);
            }
        }
        plan
    }

    /// Classify the destination of the `*~` outlet edge `i` (= `e`).
    fn target(patch: &Patch, io: &InletOrder, i: usize, e: &pdparse::Edge) -> FmaTarget {
        // Which hvcc inlet list holds the edge (a real inlet, or the rest list
        // of an identity split).
        let li = if io.edges(e.dst_node, e.dst_inlet).contains(&i) {
            e.dst_inlet
        } else if io.edges(e.dst_node, IDENT_REST_INLET).contains(&i) {
            IDENT_REST_INLET
        } else {
            return FmaTarget::None;
        };
        let list = io.edges(e.dst_node, li);
        if list.len() > 1 {
            // A cascade `__add~f`: c0 and c1 share the first add (key j = 1).
            let j = list.iter().position(|x| *x == i).unwrap_or(0).max(1);
            return FmaTarget::Add(fanin_add_key(e.dst_node, li, j));
        }
        if io.ident_split.contains(&e.dst_node) {
            return FmaTarget::Add(e.dst_node);
        }
        let d = match patch.node(e.dst_node) {
            Some(d) => d,
            None => return FmaTarget::None,
        };
        let k = binop_scalar_arg(patch, d);
        match d.name.as_str() {
            "+~" => match k {
                Some(k) if k != 0.0 => FmaTarget::Add(d.index),
                Some(_) => FmaTarget::None, // pass-through (rejected above)
                None if d.args.is_empty() => FmaTarget::Add(d.index),
                None => FmaTarget::None,
            },
            "-~" if e.dst_inlet == 0 => FmaTarget::Fms,
            _ => FmaTarget::None,
        }
    }

    /// Rewrite a resolved tree: every planned `Add(key, Mul(m, a, b), c)` (mul
    /// on either side) becomes `Fma(key, a, b, c)`; a `*~` with an unverified
    /// shape is a hard error.
    fn apply(&self, sig: Signal) -> Result<Signal, String> {
        let bx = |s: Box<Signal>| -> Result<Box<Signal>, String> { Ok(Box::new(self.apply(*s)?)) };
        let br = |r: BinRight| -> Result<BinRight, String> {
            Ok(match r {
                BinRight::Scalar(k) => BinRight::Scalar(k),
                BinRight::Signal(s) => BinRight::Signal(Box::new(self.apply(*s)?)),
            })
        };
        Ok(match sig {
            Signal::Mul(ni, l, r) => {
                if let Some(msg) = self.errors.get(&ni) {
                    return Err(msg.clone());
                }
                Signal::Mul(ni, bx(l)?, br(r)?)
            }
            Signal::Add(key, l, r) => match self.fused.get(&key) {
                None => Signal::Add(key, bx(l)?, br(r)?),
                Some(&m) => {
                    let (a, b, c) = match (*l, r) {
                        (Signal::Mul(mi, a, b), c) if mi == m => (a, b, c),
                        (l, BinRight::Signal(rs)) => match *rs {
                            Signal::Mul(mi, a, b) if mi == m => {
                                (a, b, BinRight::Signal(Box::new(l)))
                            }
                            _ => {
                                return Err(format!(
                                    "internal: fma plan fuses *~ (node {}) into add {} but the \
                                     tree does not have it as an operand",
                                    m, key
                                ))
                            }
                        },
                        _ => {
                            return Err(format!(
                                "internal: fma plan fuses *~ (node {}) into add {} but the tree \
                                 does not have it as an operand",
                                m, key
                            ))
                        }
                    };
                    Signal::Fma(key, bx(a)?, br(b)?, br(c)?)
                }
            },
            Signal::Fma(key, a, b, c) => Signal::Fma(key, bx(a)?, br(b)?, br(c)?),
            Signal::Sub(ni, l, r) => Signal::Sub(ni, bx(l)?, br(r)?),
            Signal::Div(ni, l, r) => Signal::Div(ni, bx(l)?, br(r)?),
            Signal::Max(ni, l, r) => Signal::Max(ni, bx(l)?, br(r)?),
            Signal::Min(ni, l, r) => Signal::Min(ni, bx(l)?, br(r)?),
            Signal::Cmp(ni, op, l, r) => Signal::Cmp(ni, op, bx(l)?, br(r)?),
            Signal::BitNot(ni, s) => Signal::BitNot(ni, bx(s)?),
            Signal::Atan2(ni, l, r) => Signal::Atan2(ni, bx(l)?, bx(r)?),
            Signal::Floor(ni, s) => Signal::Floor(ni, bx(s)?),
            Signal::Unary(ni, op, s) => Signal::Unary(ni, op, bx(s)?),
            Signal::SqrtPos(ni, s) => Signal::SqrtPos(ni, bx(s)?),
            Signal::RPoleSig(ni, k, x, a) => {
                Signal::RPoleSig(ni, k, bx(x)?, a.map(bx).transpose()?)
            }
            Signal::RZeroSig(ni, k, x, a, rev) => {
                Signal::RZeroSig(ni, k, bx(x)?, a.map(bx).transpose()?, rev)
            }
            Signal::RPole(ni, k, s) => Signal::RPole(ni, k, bx(s)?),
            Signal::RZero(ni, k, s) => Signal::RZero(ni, k, bx(s)?),
            Signal::HipGain(ni, k, s) => Signal::HipGain(ni, k, bx(s)?),
            Signal::Biquad(ni, k, s) => Signal::Biquad(ni, k, bx(s)?),
            Signal::VdRead(ni, k, s) => Signal::VdRead(ni, k, bx(s)?),
            Signal::PhasorSig(ni, k, s) => Signal::PhasorSig(ni, k, bx(s)?),
            Signal::OscSig(ni, k, s) => Signal::OscSig(ni, k, bx(s)?),
            Signal::Samphold(ni, k, x, c) => Signal::Samphold(ni, k, bx(x)?, bx(c)?),
            Signal::CFilt(key, ni, k, kind, outlet, ins) => Signal::CFilt(
                key,
                ni,
                k,
                kind,
                outlet,
                ins.into_iter()
                    .map(|s| s.map(|s| self.apply(s)).transpose())
                    .collect::<Result<Vec<_>, String>>()?,
            ),
            leaf @ (Signal::Osc(..)
            | Signal::Sig(..)
            | Signal::Phasor(..)
            | Signal::Noise(..)
            | Signal::VarRead(..)
            | Signal::DelRead(..)
            | Signal::Adc(..)
            | Signal::VcfCoef(..)
            | Signal::Ctl(..)) => leaf,
        })
    }
}

/// Default compile-time maximum sample rate (Hz) for the delay-line capacity
/// (cycle 32, ctx ABI Option A, Plan D62): native and wasm32. thumbv7em (OWL)
/// uses `DEFAULT_MAX_SR_ARM`. Only patches with `delwrite~` are affected.
pub const DEFAULT_MAX_SR: u32 = 96000;
/// Default compile-time maximum sample rate for thumbv7em-none-eabihf (OWL runs
/// at 48 kHz).
pub const DEFAULT_MAX_SR_ARM: u32 = 48000;
/// Upper bound on one delay table's capacity (floats): 16 Mi samples = 64 MiB.
/// Larger tables are a hard error (and would overflow `pdlang_ctx_size`'s i32).
const DELAY_MAX_CAP: u32 = 1 << 24;

/// One `delwrite~ <name> <ms>` table (cycle 32, R25 / Plan D62).
#[derive(Debug, Clone)]
struct DelayTable {
    /// The `delwrite~` node index.
    writer: usize,
    name: String,
    /// The write delay in ms, rounded to f32 (hvcc's `58.6435f` C literal).
    wms: f32,
    /// cycle 33: `Some(size)` for a bare `table del-<name> <size>` read only by
    /// vd~ (no delwrite~; `writer` is then the `table` node): hvcc's
    /// `hTable_init(size)` zero buffer, never written, head 0.
    bare: Option<u32>,
}

/// One `delread~ <name> <ms>` (cycle 32).
#[derive(Debug, Clone)]
struct DelayReader {
    node: usize,
    /// Index into `DelayPlan::tables`.
    table: usize,
    /// The read delay in ms, rounded to f32.
    rms: f32,
    /// hvcc schedules this `__tabread~f` BEFORE its table's `__tabwrite~f` in
    /// the sample (the reader lies in the writer's input chain: feedback).
    read_first: bool,
}

/// Fixed-delay `delwrite~` / `delread~` plan (cycle 32, R25, `docs/DESIGN-delay.md`),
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
/// (evidence `harness/evidence/delay-cycle32.txt` §1): write-then-read for the
/// verbatim patch, for a `delread~` placed BEFORE the `delwrite~` in file order,
/// for two readers, and read-then-write when the reader feeds its own writer
/// (feedback). Shapes whose order was NOT verified are hard errors: a reader in
/// the input chain of ANOTHER table's writer (cascaded delays), and any patch
/// mixing delay lines with signal `s~`/`r~` (both schedule leaf writes first;
/// their relative order is unverified).
#[derive(Debug, Default)]
struct DelayPlan {
    tables: Vec<DelayTable>,
    /// Every `delread~` node, file order.
    readers: Vec<DelayReader>,
    /// Indices into `readers` of the readers the graph walk reached, in
    /// first-encounter order (state is allocated only for these).
    used: std::cell::RefCell<Vec<usize>>,
    /// Every `vd~` / `delread4~` node, file order (cycle 33).
    vds: Vec<VdReader>,
    /// Indices into `vds` of the reached vd~ that read a `delwrite~` table, in
    /// first-encounter order.
    used_vd: std::cell::RefCell<Vec<usize>>,
    /// Cycle 66 (B74 (b)): `Some` iff a delay-line object sits inside a signal sub-patch: every
    /// read and write in hvcc's per-graph signal order (`hv_delay_seq`); the emission then runs
    /// them in this order instead of the historical read-first / writes / read-after phases.
    hv_seq: Option<Vec<DelOp>>,
}

/// One `vd~ <name>` / `delread4~ <name>` (cycle 33, B14).
#[derive(Debug, Clone)]
struct VdReader {
    node: usize,
    /// Index into `DelayPlan::tables` (a `delwrite~` table, or a bare
    /// `table del-<name> <size>` — hvcc's verbatim `test-vd.pd` — which is
    /// never written, so every read is 0 and hvcc's output is +0.0).
    table: usize,
}

/// The single `<name>` arg of a `vd~` / `delread4~` (hard errors for every
/// unverified form, as `delay_args`).
fn vd_name(n: &pdparse::Node) -> Result<String, String> {
    // Cycle 69 (w1-fm5): hvcc's libs/pd/vd~.pd / delread4~.pd read only `$1` (`@hv_arg $1 table string "" true`,
    // quotes fm5-cycle69 [VD1] [VD2]): a creation arg after the name is unused by hvcc, so it is ignored here too
    // (FascinationMachine's pingpong2vd~.pd: `vd~ $0-ping 100`). The name's own checks are unchanged.
    let args = match n.args.as_slice() {
        [first, _, ..] => std::slice::from_ref(first),
        a => a,
    };
    match args {
        [pdparse::Arg::Sym(s)] if s.contains('$') => Err(format!(
            "{} (node {}) table name `{}` contains `$`: dollar-argument names are not supported",
            n.name, n.index, s
        )),
        [pdparse::Arg::Sym(s)] => Ok(s.clone()),
        [pdparse::Arg::Num(x)] => Err(format!(
            "{} (node {}) has a numeric table name `{}`: not supported (unverified)",
            n.name, n.index, x
        )),
        [] => Err(format!(
            "{} (node {}) has no table name: `{} <name>` is required",
            n.name, n.index, n.name
        )),
        _ => Err(format!(
            "{} (node {}) takes exactly one arg (<name>), got {}",
            n.name,
            n.index,
            n.args.len()
        )),
    }
}

/// The `(name, ms)` creation args of a `delwrite~` / `delread~` (hard errors for
/// every unverified form: missing / non-numeric / non-positive ms, `$` names,
/// numeric names, extra args).
fn delay_args(n: &pdparse::Node) -> Result<(String, f32), String> {
    let name = match n.args.first() {
        Some(pdparse::Arg::Sym(s)) if s.contains('$') => {
            return Err(format!(
                "{} (node {}) table name `{}` contains `$`: dollar-argument names are not \
                 supported",
                n.name, n.index, s
            ))
        }
        Some(pdparse::Arg::Sym(s)) => s.clone(),
        Some(pdparse::Arg::Num(x)) => {
            return Err(format!(
                "{} (node {}) has a numeric table name `{}`: not supported (unverified)",
                n.name, n.index, x
            ))
        }
        None => {
            return Err(format!(
                "{} (node {}) has no table name: `{} <name> <ms>` is required",
                n.name, n.index, n.name
            ))
        }
    };
    let ms = match n.args.get(1) {
        Some(pdparse::Arg::Num(x)) => *x,
        Some(pdparse::Arg::Sym(s)) => {
            return Err(format!(
                "{} (node {}) delay time `{}` is not a number",
                n.name, n.index, s
            ))
        }
        None => {
            return Err(format!(
                "{} (node {}) has no delay time: `{} <name> <ms>` is required (hvcc's \
                 defaults are not verified)",
                n.name, n.index, n.name
            ))
        }
    };
    if n.args.len() > 2 {
        return Err(format!(
            "{} (node {}) takes exactly two args (<name> <ms>), got {}",
            n.name,
            n.index,
            n.args.len()
        ));
    }
    let ms32 = arg_f32(ms);
    if ms32.is_nan() || ms32 <= 0.0 || ms32.is_infinite() {
        return Err(format!(
            "{} (node {}) delay time {} ms must be a positive finite number (unverified \
             otherwise)",
            n.name, n.index, ms
        ));
    }
    Ok((name, ms32))
}

impl DelayPlan {
    fn build(patch: &Patch) -> Result<DelayPlan, String> {
        use std::collections::HashSet;
        let mut plan = DelayPlan::default();
        // Cycle 66 (B74 (b)): a delay-line object inside a signal sub-patch takes hvcc's per-graph
        // order (`hv_delay_seq`); every other patch keeps the historical rules below unchanged.
        let hv_mode = patch.nodes.iter().any(|n| {
            crate::control::SIGSUB_DELAY_CLASSES.contains(&n.name.as_str())
                && patch
                    .nesting
                    .get(&n.index)
                    .map(|d| d.0 > 1)
                    .unwrap_or(false)
        });
        if hv_mode {
            if let Some(o) = patch
                .nodes
                .iter()
                .find(|n| HV_SEQ_OTHER_ORDER.contains(&n.name.as_str()))
            {
                return Err(format!(
                    "{} (node {}): a patch with a delay line inside a signal sub-patch AND a signal \
                     send / receive / throw / catch / table object is not lowered: their relative order \
                     in hvcc's per-graph schedule is not modelled (B-OP3 S5, cycle 66)",
                    o.name, o.index
                ));
            }
        }
        let mut nodes: Vec<&pdparse::Node> = patch.nodes.iter().collect();
        nodes.sort_by_key(|n| n.index);
        for n in &nodes {
            #[allow(clippy::single_match)]
            match n.name.as_str() {
                "delwrite~" => {
                    let (name, wms) = delay_args(n)?;
                    if let Some(t) = plan.tables.iter().find(|t| t.name == name) {
                        return Err(format!(
                            "delwrite~ (node {}) table `{}` is already written by delwrite~ \
                             (node {}): two delwrite~ with one name are not supported",
                            n.index, name, t.writer
                        ));
                    }
                    for e in patch.edges.iter() {
                        if e.src_node == n.index {
                            return Err(format!(
                                "delwrite~ (node {}) has an outgoing edge (outlet {} -> node {}): \
                                 delwrite~ has no outlet",
                                n.index, e.src_outlet, e.dst_node
                            ));
                        }
                        if e.dst_node == n.index && e.dst_inlet != 0 {
                            return Err(format!(
                                "delwrite~ (node {}) inlet {} is connected: delwrite~ has one \
                                 signal inlet",
                                n.index, e.dst_inlet
                            ));
                        }
                    }
                    let ins = patch.edges.iter().filter(|e| e.dst_node == n.index).count();
                    if ins != 1 && !(hv_mode && ins > 1) {
                        return Err(format!(
                            "delwrite~ (node {}) has {} connections into its inlet: exactly one \
                             is supported (unconnected / fan-in into delwrite~ is unverified)",
                            n.index, ins
                        ));
                    }
                    plan.tables.push(DelayTable {
                        writer: n.index,
                        name,
                        wms,
                        bare: None,
                    });
                }
                _ => {}
            }
        }
        for n in &nodes {
            if n.name != "delread~" {
                continue;
            }
            let (name, rms) = delay_args(n)?;
            for e in patch.edges.iter() {
                if e.dst_node == n.index {
                    return Err(format!(
                        "delread~ (node {}) has an incoming edge (from node {} into inlet {}): \
                         runtime delay-time messages are not supported (no control scheduler)",
                        n.index, e.src_node, e.dst_inlet
                    ));
                }
                if e.src_node == n.index && e.src_outlet != 0 {
                    return Err(format!(
                        "delread~ (node {}) outlet {} is connected: delread~ has one outlet",
                        n.index, e.src_outlet
                    ));
                }
            }
            let table = plan
                .tables
                .iter()
                .position(|t| t.name == name)
                .ok_or_else(|| {
                    format!(
                        "delread~ (node {}) reads table `{}` but no delwrite~ writes it",
                        n.index, name
                    )
                })?;
            let wms = plan.tables[table].wms;
            if rms > wms {
                return Err(format!(
                    "delread~ (node {}) delay {} ms is longer than its delwrite~ `{}` ({} ms): \
                     not supported (hvcc's head wraps the u32 and asserts)",
                    n.index, rms, name, wms
                ));
            }
            plan.readers.push(DelayReader {
                node: n.index,
                table,
                rms,
                read_first: false,
            });
        }
        // Bare `table <name> <n>` objects (cycle 33): only as the zero table of a
        // vd~ with no delwrite~ (verbatim test-vd.pd). A bare table that shares
        // its name with a delwrite~'s `del-<name>` table is unverified.
        let mut bare: Vec<(String, usize)> = Vec::new();
        for n in &nodes {
            if n.name != "table" {
                continue;
            }
            if let Some(pdparse::Arg::Sym(tn)) = n.args.first() {
                if let Some(t) = plan
                    .tables
                    .iter()
                    .find(|t| format!("del-{}", t.name) == *tn)
                {
                    return Err(format!(
                        "table (node {}) `{}` has the name of delwrite~ (node {})'s table: \
                         two tables with one name are not supported (unverified)",
                        n.index, tn, t.writer
                    ));
                }
                bare.push((tn.clone(), n.index));
            }
        }
        for n in &nodes {
            if n.name != "vd~" && n.name != "delread4~" {
                continue;
            }
            let name = vd_name(n)?;
            for e in patch.edges.iter() {
                if e.dst_node == n.index && e.dst_inlet != 0 {
                    return Err(format!(
                        "{} (node {}) inlet {} is connected: {} has one signal inlet",
                        n.name, n.index, e.dst_inlet, n.name
                    ));
                }
                if e.src_node == n.index && e.src_outlet != 0 {
                    return Err(format!(
                        "{} (node {}) outlet {} is connected: {} has one outlet",
                        n.name, n.index, e.src_outlet, n.name
                    ));
                }
            }
            let ins = patch.edges.iter().filter(|e| e.dst_node == n.index).count();
            if ins == 0 {
                return Err(format!(
                    "{} (node {}) delay-time inlet is unconnected: not supported (unverified; \
                     connect a signal, e.g. sig~ <ms>)",
                    n.name, n.index
                ));
            }
            if ins > 1 {
                return Err(format!(
                    "{} (node {}) has {} connections into its delay-time inlet: fan-in into \
                     vd~ is not verified",
                    n.name, n.index, ins
                ));
            }
            let table = match plan.tables.iter().position(|t| t.name == name) {
                Some(ti) => ti,
                None => {
                    let tn = format!("del-{}", name);
                    let b = bare.iter().find(|(b, _)| *b == tn).map(|(_, i)| *i);
                    match b.and_then(|bi| patch.node(bi)) {
                        Some(bn) => {
                            let size = match bn.args.as_slice() {
                                [_, pdparse::Arg::Num(x)]
                                    if *x >= 1.0
                                        && x.fract() == 0.0
                                        && *x <= DELAY_MAX_CAP as f64 =>
                                {
                                    *x as u32
                                }
                                _ => {
                                    return Err(format!(
                                        "table (node {}) `{}` read by {} (node {}): only `table \
                                         <name> <size>` with a constant integer size in [1, {}] \
                                         is supported",
                                        bn.index, tn, n.name, n.index, DELAY_MAX_CAP
                                    ))
                                }
                            };
                            if patch
                                .edges
                                .iter()
                                .any(|e| e.src_node == bn.index || e.dst_node == bn.index)
                            {
                                return Err(format!(
                                    "table (node {}) `{}` is connected: messages to tables are \
                                     not supported (no control scheduler)",
                                    bn.index, tn
                                ));
                            }
                            match plan.tables.iter().position(|t| t.writer == bn.index) {
                                Some(ti) => ti,
                                None => {
                                    plan.tables.push(DelayTable {
                                        writer: bn.index,
                                        name: name.clone(),
                                        wms: 0.0,
                                        bare: Some(size),
                                    });
                                    plan.tables.len() - 1
                                }
                            }
                        }
                        None => {
                            return Err(format!(
                                "{} (node {}) reads table `{}` but no delwrite~ writes it (and \
                                 there is no `table del-{} <size>`)",
                                n.name, n.index, name, name
                            ))
                        }
                    }
                }
            };
            plan.vds.push(VdReader {
                node: n.index,
                table,
            });
        }
        if plan.tables.is_empty() {
            return Ok(plan);
        }
        for (ti, t) in plan.tables.iter().enumerate() {
            if !plan.readers.iter().any(|r| r.table == ti)
                && !plan.vds.iter().any(|v| v.table == ti)
            {
                return Err(format!(
                    "delwrite~ (node {}) table `{}` has no delread~ / vd~: not supported \
                     (unverified)",
                    t.writer, t.name
                ));
            }
        }
        // Backward reachability (all edges) from each writer.
        let ancestors = |start: usize| -> HashSet<usize> {
            let mut seen: HashSet<usize> = HashSet::new();
            let mut stack = vec![start];
            while let Some(x) = stack.pop() {
                for e in patch.edges.iter().filter(|e| e.dst_node == x) {
                    if seen.insert(e.src_node) {
                        stack.push(e.src_node);
                    }
                }
            }
            seen
        };
        let anc: Vec<HashSet<usize>> = plan.tables.iter().map(|t| ancestors(t.writer)).collect();
        if hv_mode {
            // Cycle 66: every read / write in hvcc's order (cascades and cross-coupled lines
            // included); only a vd~ whose delay time depends on a delay read stays refused.
            let readers_nodes: HashSet<usize> = plan
                .readers
                .iter()
                .map(|r| r.node)
                .chain(plan.vds.iter().map(|v| v.node))
                .collect();
            for v in plan.vds.iter() {
                if let Some(r) = ancestors(v.node).iter().find(|x| readers_nodes.contains(x)) {
                    return Err(format!(
                        "vd~ (node {}) delay time depends on the delay-line read (node {}): that \
                         schedule is not verified",
                        v.node, r
                    ));
                }
            }
            let seq = hv_delay_seq(patch, &plan, &anc)?;
            for r in plan.readers.iter_mut() {
                let wi = seq.iter().position(|o| *o == DelOp::Write(r.table));
                let ri = seq.iter().position(|o| *o == DelOp::Read(r.node));
                r.read_first = matches!((ri, wi), (Some(a), Some(b)) if a < b);
            }
            plan.hv_seq = Some(seq);
            return Ok(plan);
        }
        for r in plan.readers.iter_mut() {
            for (ti, a) in anc.iter().enumerate() {
                if !a.contains(&r.node) {
                    continue;
                }
                if ti == r.table {
                    r.read_first = true;
                } else {
                    return Err(format!(
                        "delread~ (node {}) of table `{}` feeds delwrite~ (node {}) of table \
                         `{}`: the read/write order of cascaded delay lines in hvcc's schedule \
                         is not verified",
                        r.node,
                        plan.tables[r.table].name,
                        plan.tables[ti].writer,
                        plan.tables[ti].name
                    ));
                }
            }
        }
        // vd~ (cycle 33): hvcc's order verified (generated process(), evidence
        // vd-cycle33.txt) for a vd~ outside every writer's input chain (read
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
                    return Err(format!(
                        "vd~ (node {}) feeds delwrite~ (node {}) of table `{}`, not its own \
                         table: the read/write order of cascaded delay lines in hvcc's schedule \
                         is not verified",
                        v.node, plan.tables[ti].writer, plan.tables[ti].name
                    ));
                }
            }
            if let Some(r) = ancestors(v.node).iter().find(|x| readers_nodes.contains(x)) {
                return Err(format!(
                    "vd~ (node {}) delay time depends on the delay-line read (node {}): that \
                     schedule is not verified",
                    v.node, r
                ));
            }
        }
        Ok(plan)
    }

    /// Intern vd~ node `node` (first encounter); index into `used_vd`.
    fn use_vd(&self, node: usize) -> Option<usize> {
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

    fn is_empty(&self) -> bool {
        self.tables.is_empty()
    }

    /// Intern reader node `node` (first encounter) and return its index into `used`.
    fn use_reader(&self, node: usize) -> Option<usize> {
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

// ---- cycle 66 (w1-fm2, B74 (b)): hvcc's per-graph signal order for the delay family ----------
//
// Quotes `harness/evidence/fm2-cycle66/hvcc_quotes.txt`. hvcc orders each GRAPH on its own [O1]:
// for every LEAF (no outlet connection inside its graph, [O3]) in the graph's object-dict order, the
// depth-first parent order [O2], each object once. A sub-canvas / abstraction instance is ONE object
// of its parent [D2] [D3] whose body runs contiguously at its place [O6] [O7]. The dict order is
// pd2hv's ordinal order [D1]-[D4], except that reduce appends every REPLACED object's replacements at
// the end [D6]: kept = graphs (lib/pd classes, sub-canvases, abstractions, [K1]) and the IR lets
// [K2] [K3]; replaced = dac~ / adc~ [K4] and the HLang binops [K5] [K6].

/// One read or write of a delay line, in hvcc's order (cycle 66).
#[derive(Debug, Clone, Copy, PartialEq)]
enum DelOp {
    /// A `delread~` / `vd~` / `delread4~` node.
    Read(usize),
    /// A table (index into `DelayPlan::tables`): its `delwrite~`.
    Write(usize),
}

/// Cycle 66: the order classes the delay order model does not cover (a patch with one AND a delay
/// line inside a sub-patch is refused).
const HV_SEQ_OTHER_ORDER: &[&str] = &[
    "s~",
    "send~",
    "r~",
    "receive~",
    "throw~",
    "catch~",
    "tabwrite~",
    "tabread~",
    "tabread4~",
    "tabosc4~",
    "tabplay~",
    "tabreceive~",
    "tabsend~",
];

/// Cycle 66: Pd classes hvcc REPLACES in reduce (re-added at the end of their graph's dict):
/// `dac~` / `adc~` (HLangDac / HLangAdc, [K3] [K4]) and the HLang binops ([K5] [K6]).
const HV_REPLACED: &[&str] = &[
    "dac~", "adc~", "+~", "-~", "*~", "/~", "max~", "min~", "pow~",
];

/// Cycle 66: Pd `~` classes that are `libs/pd/<class>.pd` graphs (pd2hv [K1]: KEPT in place), from the
/// directory listing of mainline hvcc `interpreters/pd2hv/libs/pd/`.
const HV_KEPT_LIB: &[&str] = &[
    "abs~",
    "biquad~",
    "bp~",
    "clip~",
    "cos~",
    "cpole~",
    "czero_rev~",
    "czero~",
    "dbtopow~",
    "dbtorms~",
    "delread4~",
    "delread~",
    "delwrite~",
    "env~",
    "exp~",
    "ftom~",
    "hip~",
    "line~",
    "lop~",
    "mtof~",
    "noise~",
    "osc~",
    "phasor~",
    "powtodb~",
    "q8_rsqrt~",
    "q8_sqrt~",
    "rmstodb~",
    "rpole~",
    "rsqrt~",
    "rzero_rev~",
    "rzero~",
    "samphold~",
    "samplerate~",
    "sig~",
    "snapshot~",
    "sqrt~",
    "tabosc4~",
    "tabplay~",
    "tabread4~",
    "tabread~",
    "tabwrite~",
    "threshold~",
    "vcf~",
    "vd~",
    "wrap~",
];

/// One object of an hvcc graph as pdlang's flattened patch holds it (cycle 66).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum HvItem {
    Node(usize),
    Graph(usize),
}

/// The words a refusal of [`HvGraphs::before`] uses for the objects it orders (cycle 70: the delay-line texts of
/// cycle 66 are kept byte for byte, B26).
struct HvWhat {
    /// "on the path of <path>", "ends a path through <path> inside a signal sub-patch"
    path: &'static str,
    /// "(<pair>) are first reached from the same leaf"
    pair: &'static str,
    /// "(<one>) is reached from no leaf"
    one: &'static str,
    /// the closing tag, e.g. "(B-OP3 S5, cycle 66)"
    tag: &'static str,
}

const HV_WHAT_DELAY: HvWhat = HvWhat {
    path: "a delay-line read / write",
    pair: "a delay-line read and write in a signal sub-patch",
    one: "a delay-line read / write in a signal sub-patch",
    tag: "(B-OP3 S5, cycle 66)",
};

const HV_WHAT_SNAP: HvWhat = HvWhat {
    path: "a run-time-queue `snapshot~`",
    pair: "two run-time-queue `snapshot~`s in nested graphs",
    one: "a run-time-queue `snapshot~` in nested graphs",
    tag: "(B-OP3 S5, cycle 70)",
};

/// The canvas tree of an S5-flattened patch (`Patch::canvases`) and the per-graph order queries.
struct HvGraphs<'p> {
    patch: &'p Patch,
    /// Cycle 70 (w1-fm6): model each sub-canvas's CONTROL outlet (`Patch::hv_outlets`, dropped by the splice) as
    /// the `__outlet` leaf hvcc keeps at its ordinal ([O8] [O9] [O10]); an edge leaving a graph is then always
    /// explained by such an outlet (or a kept signal let), so the cycle-66 "spliced outlet" refusal does not
    /// arise. `false` (the delay-line caller): the cycle-66 model, unchanged.
    lets: bool,
    what: &'static HvWhat,
}

impl<'p> HvGraphs<'p> {
    fn delay(patch: &'p Patch) -> Self {
        HvGraphs {
            patch,
            lets: false,
            what: &HV_WHAT_DELAY,
        }
    }
    fn snap(patch: &'p Patch) -> Self {
        HvGraphs {
            patch,
            lets: true,
            what: &HV_WHAT_SNAP,
        }
    }
    fn canvas_of(&self, node: usize) -> usize {
        node / pdparse::SUB_BASE
    }
    /// The canvas tree: S5's `canvases` for the delay model (cycle 66), the tree of either flattening for the
    /// snapshot~ model (cycle 70, `Patch::hv_tree`).
    fn tree(&self) -> &'p std::collections::BTreeMap<usize, (usize, usize)> {
        if self.lets {
            &self.patch.hv_tree
        } else {
            &self.patch.canvases
        }
    }
    fn parent(&self, c: usize) -> Option<usize> {
        self.tree().get(&c).map(|p| p.0)
    }
    /// Canvas ids from `c` up to the root (0).
    fn chain(&self, c: usize) -> Vec<usize> {
        let mut v = vec![c];
        let mut x = c;
        while let Some(p) = self.parent(x) {
            v.push(p);
            x = p;
        }
        v
    }
    /// The item of graph `g` that holds `node` (None: `node` is not inside `g`).
    fn rep(&self, g: usize, node: usize) -> Option<HvItem> {
        let mut c = self.canvas_of(node);
        if c == g {
            return Some(HvItem::Node(node));
        }
        loop {
            let p = self.parent(c)?;
            if p == g {
                return Some(HvItem::Graph(c));
            }
            c = p;
        }
    }
    fn ordinal(&self, g: usize, it: HvItem) -> usize {
        match it {
            HvItem::Node(n) => n - g * pdparse::SUB_BASE,
            HvItem::Graph(c) => self.tree().get(&c).map(|p| p.1).unwrap_or(usize::MAX),
        }
    }
    /// hvcc's verdict for two objects `x`, `y` (node indices, x != y): does `x` run before `y`
    /// in the frame? `Err` where hvcc's order is not proven by the model (refused, C6).
    fn before(&self, x: usize, y: usize) -> Result<bool, String> {
        use std::collections::{BTreeSet, HashMap};
        let cx = self.chain(self.canvas_of(x));
        let cy = self.chain(self.canvas_of(y));
        let g = *cx
            .iter()
            .find(|c| cy.contains(c))
            .ok_or("no common canvas (internal)")?;
        let a = self.rep(g, x).ok_or("internal: no item for x")?;
        let b = self.rep(g, y).ok_or("internal: no item for y")?;
        if a == b {
            return Err(format!("internal: nodes {} and {} share an item", x, y));
        }
        // The graph's connections between its items, and the items with an edge leaving the graph
        // that is not a kept signal let (a spliced control outlet: hvcc's leaf is the outlet object,
        // whose place the flattening lost).
        let mut preds: HashMap<HvItem, BTreeSet<HvItem>> = HashMap::new();
        let mut has_out: BTreeSet<HvItem> = BTreeSet::new();
        let mut ext: BTreeSet<HvItem> = BTreeSet::new();
        let mut items: BTreeSet<HvItem> = BTreeSet::new();
        for n in &self.patch.nodes {
            if n.kind == pdparse::NodeKind::Placeholder && n.name == "restore" {
                continue;
            }
            if let Some(it) = self.rep(g, n.index) {
                items.insert(it);
            }
        }
        // Cycle 70: the modelled control outlets (kept `__outlet` leaves) and the edges into them.
        let mut outs: BTreeSet<usize> = BTreeSet::new();
        if self.lets {
            for (o, srcs) in &self.patch.hv_outlets {
                let d = match self.rep(g, *o) {
                    Some(d) => d,
                    None => continue,
                };
                items.insert(d);
                if let HvItem::Node(n) = d {
                    outs.insert(n);
                }
                for s in srcs {
                    if let Some(s) = self.rep(g, *s) {
                        if s != d {
                            preds.entry(d).or_default().insert(s);
                            has_out.insert(s);
                        }
                    }
                }
            }
        }
        for e in &self.patch.edges {
            let s = self.rep(g, e.src_node);
            let d = self.rep(g, e.dst_node);
            match (s, d) {
                (Some(s), Some(d)) if s != d => {
                    preds.entry(d).or_default().insert(s);
                    has_out.insert(s);
                }
                // Cycle 70: with the outlets modelled, an edge leaving `g` is a spliced outlet's (already an
                // edge into its `__outlet` above) or a kept signal let's.
                (Some(_), None) if self.lets => {}
                (Some(s), None) => {
                    let let_out = match s {
                        HvItem::Node(sn) => self
                            .patch
                            .node(sn)
                            .map(|n| pdparse::is_sig_let(&n.name))
                            .unwrap_or(false),
                        HvItem::Graph(_) => false,
                    };
                    if !let_out {
                        ext.insert(s);
                    }
                }
                _ => {}
            }
        }
        let closure = |it: HvItem| -> BTreeSet<HvItem> {
            let mut seen: BTreeSet<HvItem> = BTreeSet::new();
            let mut st = vec![it];
            seen.insert(it);
            while let Some(z) = st.pop() {
                for p in preds.get(&z).into_iter().flatten() {
                    if seen.insert(*p) {
                        st.push(*p);
                    }
                }
            }
            seen
        };
        let ca = closure(a);
        let cb = closure(b);
        if cb.contains(&a) {
            return Ok(true);
        }
        if ca.contains(&b) {
            return Ok(false);
        }
        let name = |it: HvItem| -> String {
            match it {
                HvItem::Node(n) => self
                    .patch
                    .node(n)
                    .map(|n| n.name.clone())
                    .unwrap_or_default(),
                HvItem::Graph(c) => format!("sub-canvas {}", c),
            }
        };
        // Leaves in hvcc's dict order: kept ones by ordinal, then the replaced ones by ordinal.
        let mut leaves: Vec<(bool, usize, HvItem)> = Vec::new();
        for it in items.iter().copied() {
            let cl = closure(it);
            let relevant = cl.contains(&a) || cl.contains(&b);
            if ext.contains(&it) && relevant {
                return Err(format!(
                    "`{}` inside the sub-patch sends a message out of it on the path of {}: hvcc's \
                     leaf there is the sub-patch's `outlet`, whose place in the signal order pdlang \
                     does not model {}",
                    name(it),
                    self.what.path,
                    self.what.tag
                ));
            }
            if has_out.contains(&it) {
                continue;
            }
            let replaced = match it {
                HvItem::Graph(_) => false,
                // Cycle 70: a modelled control outlet is hvcc's kept `__outlet` ([O6] [O9]).
                HvItem::Node(n) if outs.contains(&n) => false,
                HvItem::Node(n) => {
                    let nm = self.patch.node(n).map(|n| n.name.as_str()).unwrap_or("");
                    if HV_REPLACED.contains(&nm) {
                        true
                    } else if HV_KEPT_LIB.contains(&nm) || pdparse::is_sig_let(nm) {
                        false
                    } else if relevant {
                        return Err(format!(
                            "`{}` ends a path through {} inside a signal sub-patch: whether hvcc \
                             keeps it in place or re-adds it at the end of its graph (reduce) is \
                             not modelled {}",
                            nm, self.what.path, self.what.tag
                        ));
                    } else {
                        continue;
                    }
                }
            };
            leaves.push((replaced, self.ordinal(g, it), it));
        }
        leaves.sort();
        let first = |it: HvItem| leaves.iter().position(|l| closure(l.2).contains(&it));
        match (first(a), first(b)) {
            (Some(fa), Some(fb)) if fa < fb => Ok(true),
            (Some(fa), Some(fb)) if fa > fb => Ok(false),
            (Some(_), Some(_)) => Err(format!(
                "`{}` and `{}` ({}) are first reached from the same leaf: their order depends on \
                 hvcc's connection order there, which is not modelled {}",
                name(a),
                name(b),
                self.what.pair,
                self.what.tag
            )),
            _ => Err(format!(
                "`{}` or `{}` ({}) is reached from no leaf of its graph: hvcc's signal order for it \
                 is not modelled {}",
                name(a),
                name(b),
                self.what.one,
                self.what.tag
            )),
        }
    }
}

/// Cycle 70 (w1-fm6, Rule G): the order (indices into `nodes`, the queue plan's snapshot~ order) in which hvcc runs
/// the `__hv_sample_f` of each run-time-queue `snapshot~` of an S5-nested patch: every pair ordered by
/// `HvGraphs::before` with the control outlets modelled ([O1]-[O10]), Kahn with plan-index ties. Two snapshot~s
/// armed for one sample queue their floats at the same timestamp, so this is also their delivery order ([S2]
/// [S4]). A pair the model does not prove, or a cycle, is refused with its cause (hvcc accepts the patch).
fn hv_snap_order(patch: &Patch, nodes: &[usize]) -> Result<Vec<usize>, String> {
    use std::collections::BTreeSet;
    let hg = HvGraphs::snap(patch);
    let n = nodes.len();
    let mut succ: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut indeg: Vec<usize> = vec![0; n];
    for i in 0..n {
        for j in i + 1..n {
            let (a, b) = (nodes[i], nodes[j]);
            let first = hg.before(a, b).map_err(|cause| {
                format!(
                    "control: `snapshot~` (node {}): two run-time-queue snapshot~s (nodes {} and {}) in a \
                     nested patch whose hvcc signal order pdlang cannot prove: {} (B-OP3 S5; hvcc accepts it)",
                    a, a, b, cause
                )
            })?;
            let (x, y) = if first { (i, j) } else { (j, i) };
            succ[x].push(y);
            indeg[y] += 1;
        }
    }
    let mut ready: BTreeSet<usize> = (0..n).filter(|i| indeg[*i] == 0).collect();
    let mut order: Vec<usize> = Vec::new();
    while let Some(&i) = ready.iter().next() {
        ready.remove(&i);
        order.push(i);
        for &k in &succ[i] {
            indeg[k] -= 1;
            if indeg[k] == 0 {
                ready.insert(k);
            }
        }
    }
    if order.len() != n {
        return Err(format!(
            "control: `snapshot~` (node {}): the run-time-queue snapshot~s of this nested patch have no signal \
             order consistent with hvcc's per-graph order (a cycle in pdlang's model) (B-OP3 S5; hvcc accepts it)",
            nodes[0]
        ));
    }
    Ok(order)
}

/// Cycle 66 (B74 (b)): every read and write of the delay plan in an order hvcc's schedule
/// produces: each reader before / after its own table's writer as `HvGraphs::before` says, and
/// every reader in a writer's input chain (`anc`, all edges) before that writer (its value is
/// pulled when the write evaluates its input). Kahn's algorithm, ties by (node index); a cycle
/// is refused.
fn hv_delay_seq(
    patch: &Patch,
    plan: &DelayPlan,
    anc: &[std::collections::HashSet<usize>],
) -> Result<Vec<DelOp>, String> {
    use std::collections::BTreeSet;
    let hg = HvGraphs::delay(patch);
    let mut ops: Vec<DelOp> = Vec::new();
    for (ti, t) in plan.tables.iter().enumerate() {
        if t.bare.is_none() {
            ops.push(DelOp::Write(ti));
        }
    }
    let readers: Vec<(usize, usize)> = plan
        .readers
        .iter()
        .map(|r| (r.node, r.table))
        .chain(plan.vds.iter().map(|v| (v.node, v.table)))
        .collect();
    for (n, _) in &readers {
        ops.push(DelOp::Read(*n));
    }
    let key = |o: &DelOp| -> usize {
        match o {
            DelOp::Read(n) => *n,
            DelOp::Write(ti) => plan.tables[*ti].writer,
        }
    };
    let mut edges: BTreeSet<(usize, usize)> = BTreeSet::new(); // (from op idx, to op idx)
    let idx = |o: DelOp| ops.iter().position(|x| *x == o).expect("op");
    for (n, t) in &readers {
        if plan.tables[*t].bare.is_some() {
            continue;
        }
        let w = plan.tables[*t].writer;
        let (ri, wi) = (idx(DelOp::Read(*n)), idx(DelOp::Write(*t)));
        if hg.before(*n, w)? {
            edges.insert((ri, wi));
        } else {
            edges.insert((wi, ri));
        }
    }
    for (ti, a) in anc.iter().enumerate() {
        if plan.tables[ti].bare.is_some() {
            continue;
        }
        for (n, _) in readers.iter().filter(|(n, _)| a.contains(n)) {
            edges.insert((idx(DelOp::Read(*n)), idx(DelOp::Write(ti))));
        }
    }
    let mut indeg: Vec<usize> = vec![0; ops.len()];
    for (_, b) in &edges {
        indeg[*b] += 1;
    }
    let mut ready: BTreeSet<(usize, usize)> = (0..ops.len())
        .filter(|i| indeg[*i] == 0)
        .map(|i| (key(&ops[i]), i))
        .collect();
    let mut seq: Vec<DelOp> = Vec::new();
    while let Some(&(k, i)) = ready.iter().next() {
        ready.remove(&(k, i));
        seq.push(ops[i]);
        for (_, b) in edges.iter().filter(|(a, _)| *a == i) {
            indeg[*b] -= 1;
            if indeg[*b] == 0 {
                ready.insert((key(&ops[*b]), *b));
            }
        }
    }
    if seq.len() != ops.len() {
        return Err("the delay-line reads and writes of this patch have no order consistent with \
                    hvcc's schedule and their input chains (a cycle): not lowered (B-OP3 S5, cycle 66)"
            .to_string());
    }
    Ok(seq)
}

/// hvcc's table capacity for `delwrite~ .. <wms>` at sample rate `sr`, in its
/// exact float32 chain (`samplerate` -> `/ 1000` -> `* ms` -> `resize ceilf`):
/// `ceil(f32(f32(f32(sr) / 1000) * wms))`. Monotone in sr (every f32 op is),
/// so the capacity at the compile-time max sr bounds every `sr <= max`.
fn delay_size_at(sr: u32, wms: f32) -> u64 {
    let n = ((sr as f32) / 1000.0f32) * wms;
    n.ceil().max(1.0) as u64
}

fn sendrecv_class(name: &str) -> Option<bool> {
    match name {
        // Cycle 38: `throw~` / `catch~` are hvcc's SAME send/receive objects
        // (PdParser.py:819/824 -> PdSendObject / PdReceiveObject), only the
        // registered name prefix differs (`sendrecv_ns`).
        "s~" | "send~" | "throw~" => Some(true),
        "r~" | "receive~" | "catch~" => Some(false),
        _ => None,
    }
}

/// hvcc's registered-name prefix of a signal send/receive (cycle 38):
/// `PdSendObject.to_hv` / `PdReceiveObject.to_hv` name `s~`/`send~`/`r~`/
/// `receive~` `sndrcv_sig_<name>` and `throw~`/`catch~` `thrwctch_sig_<name>`,
/// so `throw~ a` never meets `s~ a`: two namespaces of ONE `LocalVars` dict
/// (names still registered in file order of their first object, across both).
fn sendrecv_ns(name: &str) -> &'static str {
    match name {
        "throw~" | "catch~" => "thrwctch_sig_",
        _ => "sndrcv_sig_",
    }
}

/// Memo key of element `i` of a `catch~` sum (cycle 38, `ReadKind::Mix`): the
/// delayed var read of the `i`-th throw~ (`2 * i`) or the `i`-th inner cascade
/// `__add~f` (`2 * i + 1`). A region (`usize::MAX / 32` downward) disjoint from
/// `cfilt_out1_key` (`usize::MAX / 16`), `cos_inner_key` (`usize::MAX / 8`),
/// `fanin_add_key` (`usize::MAX / 4`) and `hip_inner_key` for any realistic node
/// index and fewer than 2^15 throws.
fn catch_elem_key(catch_node: usize, j: usize) -> usize {
    usize::MAX / 32 - (catch_node << 16) - j
}

impl SendRecvPlan {
    fn build(patch: &Patch) -> Result<SendRecvPlan, String> {
        use std::collections::{HashMap, HashSet};
        let mut plan = SendRecvPlan {
            inlet_order: InletOrder::build(patch),
            delay: DelayPlan::build(patch)?,
            ..SendRecvPlan::default()
        };
        // (node index, is_send, name), file order.
        let mut objs: Vec<(usize, bool, String)> = Vec::new();
        let mut nodes: Vec<&pdparse::Node> = patch.nodes.iter().collect();
        nodes.sort_by_key(|n| n.index);
        for n in nodes {
            let is_send = match sendrecv_class(&n.name) {
                Some(s) => s,
                None => continue,
            };
            let name = match n.args.as_slice() {
                [pdparse::Arg::Sym(s)] if !s.contains('$') => s.clone(),
                [] => {
                    return Err(format!(
                        "{} (node {}) has no name: an unnamed signal send/receive is not \
                         supported",
                        n.name, n.index
                    ))
                }
                [pdparse::Arg::Num(x)] => {
                    return Err(format!(
                        "{} (node {}) has a numeric name `{}`: not supported (hvcc's handling \
                         of numeric names is unverified)",
                        n.name, n.index, x
                    ))
                }
                [pdparse::Arg::Sym(s)] => {
                    return Err(format!(
                        "{} (node {}) name `{}` contains `$`: dollar-argument names are not \
                         supported",
                        n.name, n.index, s
                    ))
                }
                _ => {
                    return Err(format!(
                        "{} (node {}) takes exactly one name argument, got {}",
                        n.name,
                        n.index,
                        n.args.len()
                    ))
                }
            };
            // Structural checks (hard errors, C6).
            for e in &patch.edges {
                if e.src_node == n.index && is_send {
                    return Err(format!(
                        "{} (node {}) has an outgoing edge (outlet {} -> node {}): a signal send has no \
                         outlet",
                        n.name, n.index, e.src_outlet, e.dst_node
                    ));
                }
                if e.dst_node == n.index && !is_send && n.name == "catch~" {
                    return Err(format!(
                        "catch~ (node {}) has an incoming edge (from node {}): hvcc's catch~ \
                         receive has no inlet (hv2ir: connects to out-of-range let)",
                        n.index, e.src_node
                    ));
                }
                if e.dst_node == n.index && !is_send {
                    return Err(format!(
                        "{} (node {}) has an incoming edge (from node {}): hvcc rejects inlet \
                         connections to [receive~]",
                        n.name, n.index, e.src_node
                    ));
                }
                if e.dst_node == n.index && is_send && e.dst_inlet != 0 {
                    return Err(format!(
                        "{} (node {}) inlet {} is connected: signal sends have one inlet",
                        n.name, n.index, e.dst_inlet
                    ));
                }
            }
            // Several connections into a signal send (cycle 25, R18): hvcc moves
            // them all onto the `__varwrite~f` (remap_send_receive, order
            // preserved) and `cascade_expansion` sums them; the sum is lowered
            // by `resolve_signal(s~, 0)` like any other fan-in.
            objs.push((
                n.index,
                is_send,
                format!("{}{}", sendrecv_ns(&n.name), name),
            ));
        }
        if objs.is_empty() {
            return Ok(plan);
        }
        if !plan.delay.is_empty() {
            return Err(format!(
                "{} (node {}) in a patch with delwrite~/delread~: the relative schedule order of \
                 hvcc's __varwrite~f and __tabwrite~f leaves is not verified",
                patch
                    .node(objs[0].0)
                    .map(|n| n.name.as_str())
                    .unwrap_or("s~/r~"),
                objs[0].0
            ));
        }

        // Name registration order: first s~/r~ object of each name (file order).
        let mut names: Vec<String> = Vec::new();
        for (_, _, nm) in &objs {
            if !names.contains(nm) {
                names.push(nm.clone());
            }
        }
        // Connected sends per name (hvcc's s_list), file order.
        let s_list = |nm: &str| -> Vec<usize> {
            objs.iter()
                .filter(|(ni, s, n)| *s && n == nm && patch.edges.iter().any(|e| e.dst_node == *ni))
                .map(|(ni, _, _)| *ni)
                .collect()
        };
        // hvcc's write order (remap order).
        let mut writes: Vec<usize> = Vec::new();
        for nm in &names {
            writes.extend(s_list(nm));
        }
        // Backward reachability (all edges) from each write's s~ node.
        let ancestors = |start: usize| -> HashSet<usize> {
            let mut seen: HashSet<usize> = HashSet::new();
            let mut stack = vec![start];
            while let Some(x) = stack.pop() {
                for e in patch.edges.iter().filter(|e| e.dst_node == x) {
                    if seen.insert(e.src_node) {
                        stack.push(e.src_node);
                    }
                }
            }
            seen
        };
        let anc: Vec<HashSet<usize>> = writes.iter().map(|w| ancestors(*w)).collect();
        let write_pos: HashMap<usize, usize> =
            writes.iter().enumerate().map(|(i, w)| (*w, i)).collect();

        // The user-facing name (without hvcc's namespace prefix) for messages.
        let disp = |nm: &str| -> String {
            nm.strip_prefix("sndrcv_sig_")
                .or_else(|| nm.strip_prefix("thrwctch_sig_"))
                .unwrap_or(nm)
                .to_string()
        };
        for (ri, is_send, nm) in &objs {
            if *is_send {
                continue;
            }
            let sends = s_list(nm);
            let first = anc.iter().position(|a| a.contains(ri));
            let is_catch = patch.node(*ri).map(|n| n.name == "catch~").unwrap_or(false);
            if is_catch {
                // Cycle 38: catch~ = hvcc's receive in the `thrwctch_sig_`
                // namespace. 1 throw: exactly the r~ rule. >= 2 throws: one
                // `__add~f` per catch~ over per-throw reads, each read delayed iff
                // the earliest write whose chain contains the catch~ is at or
                // before that throw's own write (all reads of one catch~ feed one
                // add tree, so they are scheduled together).
                let kind = match sends.len() {
                    0 => ReadKind::Error(format!(
                        "catch~ (node {}) `{}` has no connected throw~ with that name: hvcc drops \
                         it and its connections (not reproduced in pdlang)",
                        ri,
                        disp(nm)
                    )),
                    1 => {
                        let s = sends[0];
                        match first {
                            Some(j) if write_pos[&s] >= j => ReadKind::Delayed(s),
                            _ => ReadKind::Alias(s),
                        }
                    }
                    _ => ReadKind::Mix(
                        sends
                            .iter()
                            .map(|s| (*s, matches!(first, Some(j) if write_pos[s] >= j)))
                            .collect(),
                    ),
                };
                plan.reads.insert(*ri, kind);
                continue;
            }
            let nm = &disp(nm);
            let kind = match sends.len() {
                0 => ReadKind::Error(format!(
                    "r~ (node {}) `{}` has no connected s~ with that name: hvcc drops it and its \
                     connections (unconnected-inlet semantics not reproduced in pdlang)",
                    ri, nm
                )),
                1 => {
                    let s = sends[0];
                    match first {
                        Some(j) if write_pos[&s] >= j => ReadKind::Delayed(s),
                        _ => ReadKind::Alias(s),
                    }
                }
                2 => match first {
                    None => ReadKind::Sum2(sends[0], sends[1]),
                    Some(_) => ReadKind::Error(format!(
                        "r~ (node {}) `{}` with 2 sends lies inside a s~ input chain: hvcc's \
                         per-send read order for that shape is not verified",
                        ri, nm
                    )),
                },
                k => ReadKind::Error(format!(
                    "r~ (node {}) `{}` has {} connected s~: only 1 or 2 sends are verified \
                     against hvcc",
                    ri, nm, k
                )),
            };
            plan.reads.insert(*ri, kind);
        }
        Ok(plan)
    }

    /// Intern the one-sample var slot written by `s~` node `s`.
    fn var_slot(&self, s: usize) -> usize {
        let mut v = self.vars.borrow_mut();
        match v.iter().position(|x| *x == s) {
            Some(i) => i,
            None => {
                v.push(s);
                v.len() - 1
            }
        }
    }
}

/// Resolve the `Signal` feeding `(dst_node, dst_inlet)` by walking the parsed
/// edges back to the driving node. Each `osc~` encountered is interned into
/// `oscs_order` (node index, freq) in first-encounter order so the entry-block
/// pre-pass can allocate one phase slot per oscillator in that order. Honesty
/// discipline (C6): every unresolved/surprising endpoint is a hard error, never
/// a silent default — scoped to the proven objects (osc~/sig~/*~/+~/-~//~/dac~).
fn resolve_signal(
    patch: &Patch,
    dst_node: usize,
    dst_inlet: usize,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Signal, String> {
    resolve_fanin(
        patch,
        dst_node,
        dst_inlet,
        dst_inlet,
        oscs_order,
        lops_order,
        noises_order,
        srp,
    )
}

/// Signal-inlet FAN-IN (cycle 25, R18): every signal connection into
/// `(dst_node, list_inlet)` (a real inlet, or `IDENT_REST_INLET`), summed as
/// hvcc's `cascade_expansion` left fold of `__add~f` in hvcc's order
/// (`InletOrder`): `((c0 + c1) + c2) + ..`, each add a plain `fadd` (0
/// fast-math, C2) with a synthetic memo key. A single connection takes the
/// pre-cycle-25 path unchanged (byte-identical IR). `dst_inlet` is the inlet
/// named in errors.
#[allow(clippy::too_many_arguments)]
fn resolve_fanin(
    patch: &Patch,
    dst_node: usize,
    list_inlet: usize,
    dst_inlet: usize,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Signal, String> {
    let order = srp.inlet_order.edges(dst_node, list_inlet).to_vec();
    if order.is_empty() {
        return Err(format!(
            "no connection into node {} inlet {}",
            dst_node, dst_inlet
        ));
    }
    if order.len() > 1 {
        for &i in &order {
            let s = patch.edges[i].src_node;
            if srp.inlet_order.dropped.contains(&s) {
                return Err(format!(
                    "node {} inlet {} has {} signal connections and one comes from `*~ 0` (node \
                     {}), which hvcc deletes with its connections: that fan-in is not verified",
                    dst_node,
                    dst_inlet,
                    order.len(),
                    s
                ));
            }
        }
    }
    let mut acc = resolve_edge(
        patch,
        &patch.edges[order[0]],
        dst_node,
        dst_inlet,
        oscs_order,
        lops_order,
        noises_order,
        srp,
    )?;
    for (j, &i) in order.iter().enumerate().skip(1) {
        let next = resolve_edge(
            patch,
            &patch.edges[i],
            dst_node,
            dst_inlet,
            oscs_order,
            lops_order,
            noises_order,
            srp,
        )?;
        acc = Signal::Add(
            fanin_add_key(dst_node, list_inlet, j),
            Box::new(acc),
            BinRight::Signal(Box::new(next)),
        );
    }
    Ok(acc)
}

/// hvcc's identity-binop fan-in (cycle 25, R18; HLangBinop.py:100-125): `+~ 0`,
/// `-~ 0`, `*~ 1` or `/~ 1` with >1 left connections is ONE `__add~f` with the
/// first connection on inlet 0 and the rest (cascade-summed) on inlet 1: the
/// node's value is `c0 + fold(rest)` — no `+ 0` / `* 1` op, and a `-~ 0` sums.
#[allow(clippy::too_many_arguments)]
fn resolve_ident_split(
    patch: &Patch,
    src: &pdparse::Node,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Signal, String> {
    let c0 = resolve_fanin(
        patch,
        src.index,
        0,
        0,
        oscs_order,
        lops_order,
        noises_order,
        srp,
    )?;
    let rest = resolve_fanin(
        patch,
        src.index,
        IDENT_REST_INLET,
        0,
        oscs_order,
        lops_order,
        noises_order,
        srp,
    )?;
    Ok(Signal::Add(
        src.index,
        Box::new(c0),
        BinRight::Signal(Box::new(rest)),
    ))
}

/// Resolve the `Signal` carried by ONE parsed edge `edge` into
/// `(dst_node, dst_inlet)` (the per-connection body of `resolve_signal`).
#[allow(clippy::too_many_arguments)]
fn resolve_edge(
    patch: &Patch,
    edge: &pdparse::Edge,
    dst_node: usize,
    dst_inlet: usize,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Signal, String> {
    let src = patch
        .node(edge.src_node)
        .ok_or_else(|| format!("edge src node {} not found", edge.src_node))?;
    if srp.inlet_order.ident_split.contains(&src.index) {
        return resolve_ident_split(patch, src, oscs_order, lops_order, noises_order, srp);
    }
    match src.name.as_str() {
        "osc~" => {
            // Cycle 42 (B38): with a signal frequency the arg is unused
            // (`sPhasor_init` takes none), so a bare `osc~` is fine there.
            let sig_freq = osc_signal_driven(patch, src.index);
            // Cycle 59 (B67): a bare `osc~` driven by the run-time queue starts at frequency 0
            // (hvcc's generated C, paramsig-cycle59/hvcc_gen_C.txt: `sPhasor_k_init(&.., 0.0f, ..)`).
            // The static-schedule path keeps its refusal (no corpus row moves, B26).
            let q_osc = srp
                .ctl
                .as_ref()
                .map(|c| c.queue.is_some() && c.oscs.contains(&src.index))
                .unwrap_or(false);
            let freq = match src.args.first().and_then(|a| a.as_num()) {
                Some(f) => f,
                None if (sig_freq || q_osc) && src.args.is_empty() => 0.0,
                None => {
                    return Err(format!("osc~ (node {}) has no numeric freq arg", src.index))
                }
            };
            // Cycle 37 (B27, docs/DESIGN-args.md row osc~): hvcc emits the freq as
            // the C float literal `sPhasor_k_init(&o, 440.1f, sampleRate)`, so the
            // increment `(hv_int32_t)(f*(2^32/r))` starts from that f32, promoted.
            let freq = arg_f32(freq) as f64;
            // Cycle 36: hvcc's osc~ (libs/pd/osc~.pd) is `@hv_obj phasor` + the
            // cosine polynomial. A SIGNAL into either inlet (signal-rate
            // `__phasor~f` frequency, or a signal phase) was silently ignored
            // before cycle 36; it is now a hard error. A message edge is the
            // static schedule's (`crate::control`), any other incoming edge too.
            let msg_driven = srp
                .ctl
                .as_ref()
                .map(|c| c.oscs.contains(&src.index))
                .unwrap_or(false);
            // Cycle 42 (B38): a SIGNAL on inlet 0 selects hvcc's signal-input
            // `__phasor~f` (HLangPhasor.reduce, format f_ / fc). Message edges into
            // inlet 1 (phase) stay the static loadbang schedule's (`CtlOp::PhasorPhase`,
            // the same `phase = (uint32)(p * 2^32)` as `sPhasor_onMessage`).
            if sig_freq {
                if let Some(e) = patch.edges.iter().find(|e| {
                    e.dst_node == src.index
                        && e.dst_inlet == 0
                        && !patch
                            .node(e.src_node)
                            .map(|n| n.name.ends_with('~'))
                            .unwrap_or(false)
                }) {
                    return Err(format!(
                        "osc~ (node {}) has a signal on its frequency inlet 0 and also a message \
                         edge into inlet 0 (from node {}): hvcc's signal-rate __phasor~f ignores \
                         frequency messages, a mixed signal + message frequency inlet is not \
                         supported",
                        src.index, e.src_node
                    ));
                }
            }
            // Cycle 68 (w1-fm4, Rule E): a control edge into the phase inlet of an osc~ whose phase the run-time
            // queue sets (its plan holds the phase cells; quotes fm4-cycle68 [O4] [O5]).
            let q_phase = q_phase_driven(srp, src.index);
            if let Some(e) = patch.edges.iter().find(|e| {
                e.dst_node == src.index
                    && !(sig_freq && e.dst_inlet == 0)
                    && !(q_phase
                        && e.dst_inlet == 1
                        && !patch
                            .node(e.src_node)
                            .map(|n| n.name.ends_with('~'))
                            .unwrap_or(false))
                    && (!msg_driven
                        || patch
                            .node(e.src_node)
                            .map(|n| n.name.ends_with('~'))
                            .unwrap_or(false))
            }) {
                return Err(format!(
                    "osc~ (node {}) inlet {} is connected (from node {}): only a constant \
                     osc~ <f> or loadbang-schedule messages into its frequency / phase inlets \
                     are supported (a signal-rate osc~ input is not)",
                    src.index, e.dst_inlet, e.src_node
                ));
            }
            // Intern this oscillator in first-encounter order (so phase slots
            // are allocated L-first, matching the hand-built osc~/dac~ order).
            if sig_freq {
                // The frequency signal is resolved BEFORE the slot is interned,
                // exactly like the signal-rate phasor~ (`PhasorMode::Signal`).
                let input =
                    resolve_signal(patch, src.index, 0, oscs_order, lops_order, noises_order, srp)?;
                let idx = match oscs_order.iter().position(|(ni, _)| *ni == src.index) {
                    Some(i) => i,
                    None => {
                        oscs_order.push((src.index, 0.0));
                        oscs_order.len() - 1
                    }
                };
                return Ok(Signal::OscSig(src.index, idx, Box::new(input)));
            }
            let idx = match oscs_order.iter().position(|(ni, _)| *ni == src.index) {
                Some(i) => i,
                None => {
                    oscs_order.push((src.index, freq));
                    oscs_order.len() - 1
                }
            };
            if msg_driven {
                // Pre-seeded each sample after the due control events, from the
                // slot's phase and a mutable increment cell (emit_block_loop).
                return Ok(Signal::Ctl(src.index));
            }
            Ok(Signal::Osc(src.index, idx))
        }
        "phasor~" => {
            // Standalone `phasor~ <f>` (cycle 17, D41): hvcc's k-rate
            // `__phasor_k~f`. hvcc's abstraction (pd2hv/libs/pd/phasor~.pd) is
            // `inlet -~> (0) -> @hv_obj phasor $1 (inlet 0)`, `inlet phase (1) ->
            // @hv_obj (inlet 1)`, `@hv_arg $1 frequency float 0`. HLangPhasor.py
            // picks the SIGNAL-rate `__phasor~f` when inlet 0 carries a signal
            // connection, else `__phasor_k~f`. Only the k-rate, constant-frequency
            // form is in scope, so ANY edge into this node is an honest hard error
            // (C6): inlet 0 (signal-rate frequency `__phasor~f`, or a control-rate
            // frequency message) and inlet 1 (phase reset). Never silently ignored.
            //
            // Cycle 35 (R26): a phasor~ driven by the static loadbang schedule
            // (`crate::control`) or by a signal on inlet 0 takes the arms below.
            let mode = srp.ctl.as_ref().and_then(|c| c.phasor_mode(src.index));
            // Cycle 67 (w1-fm3): a run-time-queue-driven phasor~ (control into its frequency inlet only,
            // control::q_phasor_target): its slot's inc is the creation arg's (sPhasor_k_init), the queue's cell
            // holds the live increment; pre-seeded each sample after the due messages (emit_block_loop).
            let queue_driven = mode.is_none()
                && srp
                    .ctl
                    .as_ref()
                    .map(|c| c.queue.is_some() && c.oscs.contains(&src.index))
                    .unwrap_or(false);
            if queue_driven {
                let freq = match src.args.first() {
                    None => 0.0,
                    Some(a) => a.as_num().ok_or_else(|| {
                        format!("phasor~ (node {}) frequency arg is not a number", src.index)
                    })?,
                };
                if !oscs_order.iter().any(|(ni, _)| *ni == src.index) {
                    oscs_order.push((src.index, arg_f32(freq) as f64));
                }
                return Ok(Signal::Ctl(src.index));
            }
            if let Some(mode) = mode {
                if let Some(e) = patch.edges.iter().find(|e| {
                    e.dst_node == src.index
                        && e.dst_inlet == 1
                        && patch
                            .node(e.src_node)
                            .map(|n| n.name.ends_with('~'))
                            .unwrap_or(false)
                }) {
                    return Err(format!(
                        "phasor~ (node {}) inlet 1 (phase reset) is connected to a signal (from                          node {}): only control (message) phase resets are supported",
                        src.index, e.src_node
                    ));
                }
                let intern = |oscs_order: &mut Vec<(usize, f64)>, freq: f64| -> usize {
                    match oscs_order.iter().position(|(ni, _)| *ni == src.index) {
                        Some(i) => i,
                        None => {
                            oscs_order.push((src.index, freq));
                            oscs_order.len() - 1
                        }
                    }
                };
                return match mode {
                    PhasorMode::Signal => {
                        // hvcc's `__phasor~f` (HLangPhasor.py: a signal on inlet 0):
                        // phase zeroed, f2sc = (float)(2^32/sr) (`sPhasor_init`); the
                        // frequency arg is unused. The slot's `inc` is unused too.
                        let input = resolve_signal(
                            patch,
                            src.index,
                            0,
                            oscs_order,
                            lops_order,
                            noises_order,
                            srp,
                        )?;
                        let idx = intern(oscs_order, 0.0);
                        Ok(Signal::PhasorSig(src.index, idx, Box::new(input)))
                    }
                    PhasorMode::Control => {
                        // `__phasor_k~f` with message-driven frequency / phase: the
                        // slot's inc is the INITIAL increment (from the arg, exactly as
                        // the constant phasor~), copied into a mutable cell.
                        let freq = match src.args.first() {
                            None => 0.0,
                            Some(a) => a.as_num().ok_or_else(|| {
                                format!("phasor~ (node {}) frequency arg is not a number", src.index)
                            })?,
                        };
                        intern(oscs_order, arg_f32(freq) as f64);
                        Ok(Signal::Ctl(src.index))
                    }
                };
            }
            if let Some(e) = patch.edges.iter().find(|e| e.dst_node == src.index) {
                let what = if e.dst_inlet == 0 {
                    "inlet 0 (frequency) is connected: signal-rate __phasor~f / runtime \
                     frequency changes are out of scope (only constant phasor~ <f>)"
                } else {
                    "inlet 1 (phase reset) is connected: control-rate phase reset is out of \
                     scope"
                };
                return Err(format!(
                    "phasor~ (node {}) {} (from node {}, edge into inlet {})",
                    src.index, what, e.src_node, e.dst_inlet
                ));
            }
            // Default frequency 0 (hvcc `@hv_arg $1 frequency float 0`); a
            // non-numeric arg is a hard error. hvcc's frequency is a C `float`
            // promoted to double in `f*(HV_PHASOR_2_32/r)`, so round the arg
            // through f32 first (a no-op for exactly representable values such
            // as 440/330/220/1).
            let freq = match src.args.first() {
                None => 0.0,
                Some(a) => a.as_num().ok_or_else(|| {
                    format!("phasor~ (node {}) frequency arg is not a number", src.index)
                })?,
            };
            let freq = arg_f32(freq) as f64;
            // One phase slot per phasor~ node, interned in the shared slot table
            // (first-encounter order) exactly like osc~.
            let idx = match oscs_order.iter().position(|(ni, _)| *ni == src.index) {
                Some(i) => i,
                None => {
                    oscs_order.push((src.index, freq));
                    oscs_order.len() - 1
                }
            };
            Ok(Signal::Phasor(src.index, idx))
        }
        "line~" => {
            // Cycle 35 (R26): `line~` driven by the static loadbang schedule
            // (`crate::control`; its creation args / inputs were validated there).
            // Its per-sample kernel runs after the sample's control events and is
            // pre-seeded into the memo (`emit_block_loop`).
            if srp.ctl.is_none() {
                return Err(format!("line~ (node {}) without a control plan", src.index));
            }
            if edge.src_outlet != 0 {
                return Err(format!("line~ (node {}) has no outlet {}", src.index, edge.src_outlet));
            }
            Ok(Signal::Ctl(src.index))
        }
        "adc~" if srp.adc_ok => {
            // Cycle 61 (B66): hvcc's HLangAdc (quotes adc-cycle61 [P2] [P3] [V1]): no inlet, outlet k
            // reads input buffer `channels[k] - 1`. pd2hv refuses a control connection into adc~
            // ([P2] validate_configuration); heavy.lang.json's adc has no inlet at all, so ANY
            // incoming edge is refused here.
            if let Some(e) = patch.edges.iter().find(|e| e.dst_node == src.index) {
                return Err(format!(
                    "adc~ (node {}) has an incoming connection (from node {}, inlet {}): hvcc's adc \
                     has no inlet",
                    src.index, e.src_node, e.dst_inlet
                ));
            }
            let chans = adc_channels(src)?;
            let c = *chans.get(edge.src_outlet).ok_or_else(|| {
                format!(
                    "adc~ (node {}) has {} outlet(s) but outlet {} is connected",
                    src.index,
                    chans.len(),
                    edge.src_outlet
                )
            })?;
            let key = adc_out_key(src.index, edge.src_outlet);
            let mut used = srp.adc_used.borrow_mut();
            if !used.iter().any(|(k, _)| *k == key) {
                used.push((key, c - 1));
            }
            Ok(Signal::Adc(key, c - 1))
        }
        "sig~" => {
            // `sig~` is a constant SOURCE (a `SignalVar`), NOT a binop: it has
            // NO signal inlet, just a creation-arg constant it emits every
            // sample. The no-arg default is 0.0, matching hvcc (`sig~` with no
            // arg → heavy `var`/`__var_k~f` with k=0, which emits `__hv_zero_f`
            // = all zeros). A present arg is the constant. It is NOT routed
            // through `resolve_binop_right` (it has no left operand); it is a
            // leaf like `osc~` but with no phase accumulator. Because it is a
            // first-class source here, it resolves identically whether it feeds
            // a `dac~` inlet or a binop's inlet (the binop's `resolve_binop_right`
            // recurses into `resolve_signal` on inlet 1, reaching this arm).
            //
            // hvcc's sig~ (pd2hv/libs/pd/sig~.pd) has ONE CONTROL `inlet`
            // (runtime value); any connection into it is out of scope and was
            // silently ignored before cycle 25 — now an honest hard error (C6).
            // Cycle 36: a sig~ driven by the static loadbang schedule
            // (`crate::control`) is hvcc's `__var~f` + `__varread~f`
            // (HLangVar.py:41-52): its value cell is pre-seeded each sample.
            let msg_driven = srp
                .ctl
                .as_ref()
                .map(|c| c.sigs.iter().any(|x| x.0 == src.index))
                .unwrap_or(false);
            if let Some(e) = patch.edges.iter().find(|e| {
                e.dst_node == src.index
                    && (!msg_driven
                        || patch
                            .node(e.src_node)
                            .map(|n| n.name.ends_with('~'))
                            .unwrap_or(false))
            }) {
                return Err(format!(
                    "sig~ (node {}) inlet {} is connected (from node {}); sig~ has only a \
                     control inlet (runtime value), out of the signal-graph scope",
                    src.index, e.dst_inlet, e.src_node
                ));
            }
            if msg_driven {
                return Ok(Signal::Ctl(src.index));
            }
            let k = arg_f32(src.args.first().and_then(|a| a.as_num()).unwrap_or(0.0));
            Ok(Signal::Sig(src.index, k))
        }
        "*~" => {
            // Left (signal) inlet 0 — always a signal; recurse.
            let left = resolve_signal(patch, src.index, 0, oscs_order, lops_order, noises_order, srp)?;
            // Right operand: scalar creation-arg if present, else a second
            // signal on inlet 1 (the two-signal form).
            let right = resolve_binop_right(patch, src, "*~", oscs_order, lops_order, noises_order, srp)?;
            Ok(Signal::Mul(src.index, Box::new(left), right))
        }
        "+~" => {
            // `+~` is the sibling of `*~`: identical two-signal / signal×scalar
            // shape (left inlet 0 is a signal; right is a scalar `+~ <k>` arg or
            // a second signal on inlet 1), lowered to a plain `fadd` in eval_node.
            let left = resolve_signal(patch, src.index, 0, oscs_order, lops_order, noises_order, srp)?;
            let right = resolve_binop_right(patch, src, "+~", oscs_order, lops_order, noises_order, srp)?;
            Ok(Signal::Add(src.index, Box::new(left), right))
        }
        "-~" => {
            // `-~` is the NON-COMMUTATIVE sibling: same operand shape as `*~`/`+~`
            // (left inlet 0 a signal; right a scalar `-~ <k>` arg or a second
            // signal on inlet 1). Lowered to a plain `fsub` (`left - right`) in
            // eval_node — inlet 0 is the LEFT operand (minuend), the arg/inlet 1
            // the RIGHT (subtrahend); order preserved to match hvcc's bIn0-bIn1.
            let left = resolve_signal(patch, src.index, 0, oscs_order, lops_order, noises_order, srp)?;
            let right = resolve_binop_right(patch, src, "-~", oscs_order, lops_order, noises_order, srp)?;
            Ok(Signal::Sub(src.index, Box::new(left), right))
        }
        "/~" => {
            // `/~` is the NON-COMMUTATIVE sibling: same operand shape. Lowered to
            // a plain `fdiv` (`left / right`) WRAPPED in hvcc's divide-by-zero
            // guard (`right == 0 ? 0 : left/right`) in eval_node — inlet 0 the
            // LEFT operand (dividend), the arg/inlet 1 the RIGHT (divisor); order
            // preserved to match hvcc's bIn0/bIn1.
            let left = resolve_signal(patch, src.index, 0, oscs_order, lops_order, noises_order, srp)?;
            let right = resolve_binop_right(patch, src, "/~", oscs_order, lops_order, noises_order, srp)?;
            Ok(Signal::Div(src.index, Box::new(left), right))
        }
        "max~" => {
            // `max~` is a comparison-min/max binop — the SAME operand shape as
            // `*~`/`+~` (left inlet 0 a signal; right a scalar `max~ <k>` arg or a
            // second signal on inlet 1), differing ONLY in how it lowers: a call
            // to `llvm.maxnum.f32` (= hvcc's `fmaxf`), emitted in eval_node.
            let left = resolve_signal(patch, src.index, 0, oscs_order, lops_order, noises_order, srp)?;
            let right = resolve_binop_right(patch, src, "max~", oscs_order, lops_order, noises_order, srp)?;
            Ok(Signal::Max(src.index, Box::new(left), right))
        }
        "min~" => {
            // `min~` is the sibling comparison-min/max binop. Same operand shape;
            // lowered to a call to `llvm.minnum.f32` (= hvcc's `fminf`).
            let left = resolve_signal(patch, src.index, 0, oscs_order, lops_order, noises_order, srp)?;
            let right = resolve_binop_right(patch, src, "min~", oscs_order, lops_order, noises_order, srp)?;
            Ok(Signal::Min(src.index, Box::new(left), right))
        }
        "clip~" => {
            // `clip~` is hvcc's first COMPOSITE abstraction (cycle 16, D40). It is
            // NOT a new lowering kind: it EXPANDS to the two proven cycle-15
            // comparison arms. hvcc's real body (pd2hv/libs/pd/clip~.pd) is
            //     inlet~ -> min~ $2 -> max~ $1 -> outlet~
            // with `@hv_arg $1 lower_threshold float 0` and
            //      `@hv_arg $2 upper_threshold float 1`
            // i.e. clip(x, lo, hi) = max(min(x, hi), lo) — `min~` (UPPER) is applied
            // FIRST, `max~` (LOWER) second. VERIFIED against the real patch (C1):
            // this differs from min(max(x,lo),hi) exactly when lo > hi, where hvcc
            // yields `lo`; we match hvcc's nesting, not the textbook one.
            //
            // Only the hardcoded clip~ expansion — NO general sub-canvas /
            // abstraction / $N / inlet-outlet loader (D40 scope guard).
            //
            // hvcc's clip~ also has two CONTROL inlets (1 = lower, 2 = upper) that
            // retune the bounds at runtime. Control-rate messages are out of this
            // slice's scope, so a connection into them is an honest hard error
            // (C6), never silently ignored.
            if let Some(e) = patch
                .edges
                .iter()
                .find(|e| e.dst_node == src.index && e.dst_inlet >= 1)
            {
                return Err(format!(
                    "clip~ (node {}) control inlet {} is connected (from node {}); runtime \
                     bound changes are out of the signal-graph scope",
                    src.index, e.dst_inlet, e.src_node
                ));
            }
            // $1 = lower (default 0), $2 = upper (default 1), per hvcc's @hv_arg
            // defaults; a missing arg takes its default independently (clip~ 0.2
            // -> lower 0.2, upper 1). A non-numeric arg is a hard error (C6).
            let bound = |i: usize, default: f64, what: &str| -> Result<f64, String> {
                match src.args.get(i) {
                    None => Ok(default),
                    // B27: hvcc's `__hv_var_k_f(.., <repr>f, ..)` literal.
                    Some(a) => a.as_num().map(|v| arg_f32(v) as f64).ok_or_else(|| {
                        format!("clip~ (node {}) {} arg is not a number", src.index, what)
                    }),
                }
            };
            let lo = bound(0, 0.0, "lower ($1)")?;
            let hi = bound(1, 1.0, "upper ($2)")?;
            let input = resolve_signal(patch, src.index, 0, oscs_order, lops_order, noises_order, srp)?;
            // Inner `min~ $2` gets a SYNTHETIC memo key distinct from the clip~
            // node's own index (which the outer `max~ $1` — the clip~ output —
            // keeps), so eval_node's per-node cache holds the two expanded
            // values separately.
            let inner_min = Signal::Min(
                clip_inner_key(src.index),
                Box::new(input),
                BinRight::Scalar(hi),
            );
            Ok(Signal::Max(
                src.index,
                Box::new(inner_min),
                BinRight::Scalar(lo),
            ))
        }
        "wrap~" => {
            // `wrap~` is hvcc's second COMPOSITE abstraction (cycle 18, D42). hvcc's
            // real body (pd2hv/libs/pd/wrap~.pd), VERIFIED (C1):
            //     0 inlet~, 1 pd @hv_obj __floor~f, 2 -~ (no arg), 3 outlet~
            //     connect 0->1:0, 0->2:0, 1->2:1, 2->3:0
            // i.e. wrap(x) = x - floor(x): the SAME input fans into the floor AND
            // the LEFT (minuend) inlet of a two-signal `-~`. Lowered as the
            // hardcoded expansion `Sub(wrap, input, Floor(inner, input))` — NO
            // general abstraction loader (D42 scope guard).
            //
            // The abstraction has exactly ONE inlet (`inlet~`), so an edge into
            // any other wrap~ inlet is an honest hard error (C6).
            if let Some(e) = patch
                .edges
                .iter()
                .find(|e| e.dst_node == src.index && e.dst_inlet != 0)
            {
                return Err(format!(
                    "wrap~ (node {}) inlet {} is connected (from node {}); hvcc's wrap~ \
                     has a single signal inlet (0)",
                    src.index, e.dst_inlet, e.src_node
                ));
            }
            // Creation args are IGNORED, matching hvcc (C1): wrap~.pd declares no
            // `@hv_arg` and uses no `$N`, and hvcc was MEASURED to compile
            // `wrap~ 5` / `wrap~ 3 7` and render them identically (inf dB) to a
            // no-arg `wrap~` (cycle-18 evidence §3). So `src.args` is not read.
            //
            // The input is resolved ONCE; the tree is cloned into both uses, but
            // evaluation is memoised by the input's node index, so it is LOWERED
            // once per sample — a phasor~ feeding wrap~ advances once.
            let input = resolve_signal(patch, src.index, 0, oscs_order, lops_order, noises_order, srp)?;
            let floor = Signal::Floor(wrap_inner_key(src.index), Box::new(input.clone()));
            Ok(Signal::Sub(
                src.index,
                Box::new(input),
                BinRight::Signal(Box::new(floor)),
            ))
        }
        "lop~" => {
            // `lop~ <f>` is hvcc's third COMPOSITE abstraction (cycle 19, D43) and
            // the first STATEFUL one. hvcc's real body (pd2hv/libs/pd/lop~.pd),
            // VERIFIED (C1, evidence §1):
            //   @hv_arg $1 fc float 22050
            //   control: loadbang -> t a a -> f $1 -> pd hz2rad -> clip 0 1 -> t a a
            //     hz2rad = fc * (6.28319 / samplerate~)   (all f32 control binops)
            //     clip 0 1 = max(min(x, 1), 0)            (hvcc emits MIN then MAX)
            //     t a a: right (first) -> - 1 -> sig~ -> __rpole~f inlet 1 (b = k-1)
            //            left          -> *~ inlet 1 (k)
            //   signal: inlet~ -> *~ -> pd @hv_obj __rpole~f -> outlet~
            // Lowered as the hardcoded expansion `RPole(lop, slot, input)` whose
            // eval is `y = (x*k) - b*ym` — NO general abstraction loader, NO real
            // control objects: the loadbang/f/hz2rad/clip/t/- chain is folded into
            // the entry-block constants k, b (computed from the runtime sr, in
            // hvcc's f32 order). hvcc schedules the loadbang at timestamp 0 and
            // processes it before the first sample, so k/b are in effect from
            // sample 0 (no first-block transient) — matched by init-time constants.
            //
            // Inlet 1 is a CONTROL inlet (runtime cutoff) — out of scope, so any
            // edge into an inlet other than 0 is an honest hard error (C6).
            // Cycle 68 (w1-fm4, Rule D): except cutoff edges into a lop~ the run-time queue
            // drives (its plan holds the gain / b cells; quotes fm4-cycle68 [L1]).
            let q_lop = q_lop_driven(srp, src.index);
            if let Some(e) = patch
                .edges
                .iter()
                .find(|e| e.dst_node == src.index && e.dst_inlet != 0 && !(q_lop && e.dst_inlet == 1))
            {
                return Err(format!(
                    "lop~ (node {}) inlet {} is connected (from node {}); runtime cutoff \
                     changes (control inlet 1) are out of the signal-graph scope",
                    src.index, e.dst_inlet, e.src_node
                ));
            }
            // $1 = cutoff fc, default 22050 (hvcc `@hv_arg $1 fc float 22050`); a
            // non-numeric arg is a hard error (C6). hvcc's fc is a C `float`
            // (`cVar_init_f(.., <fc>f)`), so round through f32.
            let fc = match src.args.first() {
                None => 22050.0f32,
                Some(a) => arg_f32(a.as_num().ok_or_else(|| {
                    format!("lop~ (node {}) cutoff arg is not a number", src.index)
                })?),
            };
            let input = resolve_signal(patch, src.index, 0, oscs_order, lops_order, noises_order, srp)?;
            // One f32 state slot per lop~ node, interned in first-encounter order.
            let slot = match lops_order.iter().position(|(ni, _, _)| *ni == src.index) {
                Some(i) => i,
                None => {
                    lops_order.push((src.index, fc, FilterKind::Lop));
                    lops_order.len() - 1
                }
            };
            Ok(Signal::RPole(src.index, slot, Box::new(input)))
        }
        "hip~" => {
            // `hip~ <f>` is hvcc's fourth COMPOSITE abstraction (cycle 20, D44) and
            // the second STATEFUL one. hvcc's real body (pd2hv/libs/pd/hip~.pd),
            // VERIFIED incl. hvcc's generated C (C1, evidence §1):
            //   @hv_arg $1 fc float 0
            //   control: loadbang -> t a a: right (first) -> samplerate~ -> `/` right;
            //     left -> f $1 -> max 1 -> * 6.28319 -> `/`  => w = (max(fc,1)*6.28319)/sr
            //     -> msg `1 $1` -> `-` (= 1 - w) -> clip 0 1 (MIN then MAX) = c -> t a a:
            //       right (first) -> + 1 -> * 0.5 -> *~ right (g)
            //       left          -> * -1 -> sig~ -> __rpole~f inlet 1 (b = -c)
            //   signal: inlet~ -> __rpole~f -> rzero~ (a = sig~ 1) -> *~ g -> outlet~
            // Lowered as the hardcoded expansion
            //   HipGain(hip, slot, RZero(k0, slot, RPole(k1, slot, input)))
            // — NO general abstraction loader, NO real control objects: the chain
            // is folded into init-time constants b, g (runtime sr, hvcc's f32 order).
            //
            // Inlet 1 is a CONTROL inlet (runtime cutoff) — out of scope, so any
            // edge into an inlet other than 0 is an honest hard error (C6).
            // Cycle 68 (w1-fm4, Rule D): except cutoff edges into a hip~ the run-time queue drives ([L2]).
            let q_hip = q_lop_driven(srp, src.index);
            if let Some(e) = patch
                .edges
                .iter()
                .find(|e| e.dst_node == src.index && e.dst_inlet != 0 && !(q_hip && e.dst_inlet == 1))
            {
                return Err(format!(
                    "hip~ (node {}) inlet {} is connected (from node {}); runtime cutoff \
                     changes (control inlet 1) are out of the signal-graph scope",
                    src.index, e.dst_inlet, e.src_node
                ));
            }
            // $1 = cutoff fc, default 0 (hvcc `@hv_arg $1 fc float 0`; `max 1` then
            // limits it to 1 Hz — NOT a passthrough); non-numeric => hard error (C6).
            // hvcc's fc is a C `float` (`cVar_init_f(.., <fc>f)`): round through f32.
            let fc = match src.args.first() {
                None => 0.0f32,
                Some(a) => arg_f32(a.as_num().ok_or_else(|| {
                    format!("hip~ (node {}) cutoff arg is not a number", src.index)
                })?),
            };
            let input = resolve_signal(patch, src.index, 0, oscs_order, lops_order, noises_order, srp)?;
            // One filter slot (RPole ym + Del1 x1) per hip~, first-encounter order,
            // shared with lop~'s slot table (centralised state allocation, R13).
            let slot = match lops_order.iter().position(|(ni, _, _)| *ni == src.index) {
                Some(i) => i,
                None => {
                    lops_order.push((src.index, fc, FilterKind::Hip));
                    lops_order.len() - 1
                }
            };
            let rpole = Signal::RPole(hip_inner_key(src.index, 1), slot, Box::new(input));
            let rzero = Signal::RZero(hip_inner_key(src.index, 0), slot, Box::new(rpole));
            Ok(Signal::HipGain(src.index, slot, Box::new(rzero)))
        }
        "noise~" => {
            // `noise~` is hvcc's fifth COMPOSITE abstraction (cycle 21, D45) and the
            // first with an INTEGER state. hvcc's real body (pd2hv/libs/pd/noise~.pd),
            // VERIFIED incl. hvcc's generated C (C1, evidence section 1):
            //   control: loadbang -> random 8.38861e+06 -> msg `$1 1` -> var x (int)
            //            inlet ("set state") -> the same msg
            //   signal:  var x -> __mul~i (16807) -> __cast~if -> __mul~f
            //            (4.65661e-10) -> outlet~ ; __mul~i -> vario x (write-back)
            // Lowered as the hardcoded source `Noise(node, slot)` — NO general
            // abstraction loader, NO user-facing `random`: the loadbang chain is
            // folded into an init-time int32 constant from the build's seed.
            //
            // The only inlet is the control "set state" inlet — out of scope, so
            // ANY edge into noise~ is an honest hard error (C6).
            if let Some(e) = patch.edges.iter().find(|e| e.dst_node == src.index) {
                return Err(format!(
                    "noise~ (node {}) inlet {} is connected (from node {}); the \"set state\" \
                     control inlet is out of the signal-graph scope",
                    src.index, e.dst_inlet, e.src_node
                ));
            }
            // Creation args are IGNORED, matching hvcc (C1): noise~.pd declares no
            // `@hv_arg` and uses no `$N`; hvcc was MEASURED to emit the identical
            // seed + process body for `noise~ 5` / `noise~ 3 7` as for `noise~`
            // (cycle-21 evidence section 3). So `src.args` is not read.
            let slot = match noises_order.iter().position(|ni| *ni == src.index) {
                Some(i) => i,
                None => {
                    noises_order.push(src.index);
                    noises_order.len() - 1
                }
            };
            Ok(Signal::Noise(src.index, slot))
        }
        "bp~" => {
            // `bp~ <fc> <q>` is hvcc's sixth COMPOSITE abstraction (cycle 22, D46).
            // hvcc's real body (pd2hv/libs/pd/bp~.pd) + its generated C for
            // verbatim test-bp.pd, VERIFIED (C1, evidence section 1):
            //   @hv_arg $1 fc float 22050 ; @hv_arg $2 q float 1
            //   signal: inlet~ -> pd @hv_obj biquad (inlet 0) -> outlet~
            //   control (loadbang, folded): b0 -> biquad inlet 1, a1 -> inlet 4,
            //   a2 -> inlet 5; inlets 2/3 (b1, b2) unconnected = 0.
            // Lowered as the hardcoded expansion `Biquad(bp, slot, input)` — NO
            // general abstraction loader, NO real control objects, NO user-facing
            // biquad~: the loadbang chain is folded into init-time coefficients
            // computed from the runtime sr in hvcc's f32 order (bp_coeffs_ir).
            //
            // Inlets 1 (fc) and 2 (q) are CONTROL inlets (runtime retune) — out
            // of scope, so any edge into an inlet other than 0 is a hard error (C6).
            // Cycle 63 (B70): except fc edges into a bp~ the run-time queue drives (its plan holds the
            // coefficient cells; quotes fire1-cycle63 [B1] [B3]).
            let q_bp = srp
                .ctl
                .as_ref()
                .and_then(|c| c.queue.as_ref())
                .map(|q| q.bp_cells.iter().any(|(n, _)| *n == src.index))
                .unwrap_or(false);
            if let Some(e) = patch
                .edges
                .iter()
                .find(|e| e.dst_node == src.index && e.dst_inlet != 0 && !(q_bp && e.dst_inlet == 1))
            {
                return Err(format!(
                    "bp~ (node {}) inlet {} is connected (from node {}); runtime fc/q \
                     changes (control inlets 1, 2) are out of the signal-graph scope",
                    src.index, e.dst_inlet, e.src_node
                ));
            }
            let (fc, _q) = bp_args(src)?;
            let input = resolve_signal(patch, src.index, 0, oscs_order, lops_order, noises_order, srp)?;
            // One filter slot (4 biquad cells) per bp~, first-encounter order,
            // shared with lop~/hip~'s slot table (centralised state allocation, R13).
            let slot = match lops_order.iter().position(|(ni, _, _)| *ni == src.index) {
                Some(i) => i,
                None => {
                    lops_order.push((src.index, fc, FilterKind::Bp));
                    lops_order.len() - 1
                }
            };
            Ok(Signal::Biquad(src.index, slot, Box::new(input)))
        }
        "abs~" | "exp~" | "q8_sqrt~" => {
            // hvcc SignalMath unary abstractions (cycle 27, see `Signal::Unary`):
            // `inlet~ -> pd @hv_obj __abs~f|__exp~f|__sqrt~f -> outlet~`. ONE
            // signal inlet (0); no `@hv_arg` / `$N`, so creation args are ignored
            // (hvcc measured: `abs~ 5` == `abs~`, evidence section 1). An edge
            // into any other inlet is a hard error (C6). Fan-in into inlet 0 is
            // the generic cascade (`resolve_signal`).
            unop_inlet_check(patch, src)?;
            let op = match src.name.as_str() {
                "abs~" => UnOp::Abs,
                "exp~" => UnOp::Exp,
                _ => UnOp::Sqrt,
            };
            let input = resolve_signal(patch, src.index, 0, oscs_order, lops_order, noises_order, srp)?;
            Ok(Signal::Unary(src.index, op, Box::new(input)))
        }
        "mtof~" | "dbtopow~" | "dbtorms~" => {
            // Cycle 38: hvcc's `libs/pd/<name>.pd` bodies, over primitives
            // already lowered and proven (`*~ k`, `-~ k`, `exp~`):
            //   mtof~:    x *~ 0.057762265046662 -> exp~ -> *~ 8.175798915643707
            //   dbtopow~: x -~ 100 -> *~ 0.230258509299405 -> exp~
            //   dbtorms~: x -~ 100 -> *~ 0.115129254649702 -> exp~
            // Generated C (evidence sigbr-cycle38/hvcc_process_samphold_mtof.txt):
            // `__hv_var_k_f(.., 0.057762265046662f ..); __hv_mul_f; __hv_exp_f;
            // __hv_mul_f(.., 8.175798915643707f)` and `__hv_sub_f(x, 100.0f);
            // __hv_mul_f(.., 0.230258509299405f); __hv_exp_f` — no fma inside (no
            // internal mul feeds an add) and none across the abstraction boundary
            // (an `__graph`, not an `__add~f`/`__mul~f`). Constants are the C
            // float literals (`arg_f32`, B27). ONE signal inlet; args unverified.
            unop_inlet_check(patch, src)?;
            if !src.args.is_empty() {
                return Err(format!(
                    "{} (node {}) has creation arguments: hvcc's {}.pd declares none and \
                     ignoring them is not verified in pdlang",
                    src.name, src.index, src.name
                ));
            }
            let x = resolve_signal(patch, src.index, 0, oscs_order, lops_order, noises_order, srp)?;
            let k = |j: usize| unop_abs_key(src.index, j);
            let sc = |v: f64| BinRight::Scalar(arg_f32(v) as f64);
            Ok(match src.name.as_str() {
                "mtof~" => {
                    let m = Signal::Mul(k(0), Box::new(x), sc(0.057762265046662));
                    let e = Signal::Unary(k(1), UnOp::Exp, Box::new(m));
                    Signal::Mul(src.index, Box::new(e), sc(8.175798915643707))
                }
                nm => {
                    let c = if nm == "dbtopow~" {
                        0.230258509299405
                    } else {
                        0.115129254649702
                    };
                    let d = Signal::Sub(k(0), Box::new(x), sc(100.0));
                    let m = Signal::Mul(k(1), Box::new(d), sc(c));
                    Signal::Unary(src.index, UnOp::Exp, Box::new(m))
                }
            })
        }
        "ftom~" | "powtodb~" | "rmstodb~" => {
            // Cycle 41 (B33, docs/DESIGN-log2.md §2-§3): hvcc's `libs/pd/<name>.pd`
            // bodies over `max~ 0`, `*~ k`, `+~ k` and the `__log2~f` primitive
            // (`UnOp::Log2`, HV_SIMD_NONE `1.442695040888963f * logf(x)`):
            //   ftom~:    max~ 0 -> *~ 0.122312205855086 -> __log2~f -> *~ 12
            //   powtodb~: max~ 0 -> __log2~f -> *~ 3.010299956639812 -> +~ 100 -> max~ 0
            //   rmstodb~: max~ 0 -> __log2~f -> *~ 6.020599913279624 -> +~ 100 -> max~ 0
            // hvcc's generated process() (shimlog2-cycle40/log2/hvcc_process_ops.txt)
            // fuses the internal `*~ k` -> `+~ 100` of powtodb~ / rmstodb~ into ONE
            // `__hv_fma_f(log2, k, 100)`; ftom~'s `*~ 12` stays a mul (no add follows
            // inside the body, and none across the `__graph` boundary — as mtof~).
            // `max~ 0` = `__hv_max_f(x, zero)` = fmaxf(x, 0.0f) (llvm.maxnum.f32).
            log2_family_checks(patch, src)?;
            let x = resolve_signal(patch, src.index, 0, oscs_order, lops_order, noises_order, srp)?;
            let k = |j: usize| unop_abs_key(src.index, j);
            let sc = |v: f64| BinRight::Scalar(arg_f32(v) as f64);
            let m0 = Signal::Max(k(0), Box::new(x), sc(0.0));
            Ok(match src.name.as_str() {
                "ftom~" => {
                    let m = Signal::Mul(k(1), Box::new(m0), sc(0.122312205855086));
                    let l = Signal::Unary(k(2), UnOp::Log2, Box::new(m));
                    Signal::Mul(src.index, Box::new(l), sc(12.0))
                }
                nm => {
                    let c = if nm == "powtodb~" {
                        3.010299956639812
                    } else {
                        6.020599913279624
                    };
                    let l = Signal::Unary(k(1), UnOp::Log2, Box::new(m0));
                    let f = Signal::Fma(k(2), Box::new(l), sc(c), sc(100.0));
                    Signal::Max(src.index, Box::new(f), sc(0.0))
                }
            })
        }
        "samphold~" => {
            // Cycle 38 (see `Signal::Samphold`): inlet 0 = x, inlet 1 = the
            // control signal; both must carry a signal (an unconnected inlet is
            // hvcc's zero buffer: not verified here). Message edges are refused by
            // `crate::control` (signal-only object). Args: none in samphold~.pd.
            if let Some(e) = patch
                .edges
                .iter()
                .find(|e| e.dst_node == src.index && e.dst_inlet >= 2)
            {
                return Err(format!(
                    "samphold~ (node {}) inlet {} is connected (from node {}); hvcc's samphold~ \
                     has two signal inlets (0 = x, 1 = control)",
                    src.index, e.dst_inlet, e.src_node
                ));
            }
            for inlet in 0..2 {
                if !patch
                    .edges
                    .iter()
                    .any(|e| e.dst_node == src.index && e.dst_inlet == inlet)
                {
                    return Err(format!(
                        "samphold~ (node {}) inlet {} is unconnected: hvcc's zero-buffer input \
                         is not verified for samphold~",
                        src.index, inlet
                    ));
                }
            }
            if !src.args.is_empty() {
                return Err(format!(
                    "samphold~ (node {}) has creation arguments: hvcc's samphold~.pd declares \
                     none and ignoring them is not verified in pdlang",
                    src.index
                ));
            }
            let x = resolve_signal(patch, src.index, 0, oscs_order, lops_order, noises_order, srp)?;
            let c = resolve_signal(patch, src.index, 1, oscs_order, lops_order, noises_order, srp)?;
            let slot = match lops_order.iter().position(|(ni, _, _)| *ni == src.index) {
                Some(i) => i,
                None => {
                    lops_order.push((src.index, 0.0, FilterKind::Samphold));
                    lops_order.len() - 1
                }
            };
            Ok(Signal::Samphold(src.index, slot, Box::new(x), Box::new(c)))
        }
        "cos~" => {
            unop_inlet_check(patch, src)?;
            let input = resolve_signal(patch, src.index, 0, oscs_order, lops_order, noises_order, srp)?;
            Ok(cos_expansion(src.index, input))
        }
        "sqrt~" => {
            // hvcc's masked `sqrt~` (cycle 28, see `Signal::SqrtPos`): ONE signal
            // inlet (`libs/pd/sqrt~.pd` has a single `inlet~`; hvcc rejects an
            // edge into inlet 1 as an "out-of-range let"), no `@hv_arg` / `$N`
            // => creation args ignored. Fan-in into inlet 0 is the generic cascade.
            unop_inlet_check(patch, src)?;
            let input = resolve_signal(patch, src.index, 0, oscs_order, lops_order, noises_order, srp)?;
            Ok(Signal::SqrtPos(src.index, Box::new(input)))
        }
        "rpole~" | "rzero~" | "rzero_rev~" => {
            // hvcc's raw real filters as USER objects (cycle 28, see
            // `Signal::RPoleSig` / `RZeroSig`): two signal inlets (0 = x, 1 = the
            // per-sample coefficient). No `@hv_arg` / `$N`, so a creation arg is
            // IGNORED (measured: `rpole~ 0.9` with nothing on inlet 1 renders
            // exactly like `rpole~`, = coefficient 0). An edge into inlet >= 2 is
            // a hard error (C6). Fan-in into either inlet is the generic cascade.
            if let Some(e) = patch
                .edges
                .iter()
                .find(|e| e.dst_node == src.index && e.dst_inlet >= 2)
            {
                return Err(format!(
                    "{} (node {}) inlet {} is connected (from node {}); hvcc's {} has two \
                     signal inlets (0 = x, 1 = coefficient)",
                    src.name, src.index, e.dst_inlet, e.src_node, src.name
                ));
            }
            let x = resolve_signal(patch, src.index, 0, oscs_order, lops_order, noises_order, srp)?;
            let coef = if patch
                .edges
                .iter()
                .any(|e| e.dst_node == src.index && e.dst_inlet == 1)
            {
                Some(Box::new(resolve_signal(
                    patch,
                    src.index,
                    1,
                    oscs_order,
                    lops_order,
                    noises_order,
                    srp,
                )?))
            } else {
                None
            };
            let kind = match src.name.as_str() {
                "rpole~" => FilterKind::RPoleSig,
                "rzero~" => FilterKind::RZeroSig,
                _ => FilterKind::RZeroRevSig,
            };
            // One f32 state cell per node, in the shared filter slot table
            // (centralised state allocation, R13).
            let slot = match lops_order.iter().position(|(ni, _, _)| *ni == src.index) {
                Some(i) => i,
                None => {
                    lops_order.push((src.index, 0.0, kind));
                    lops_order.len() - 1
                }
            };
            Ok(match kind {
                FilterKind::RPoleSig => Signal::RPoleSig(src.index, slot, Box::new(x), coef),
                _ => Signal::RZeroSig(
                    src.index,
                    slot,
                    Box::new(x),
                    coef,
                    kind == FilterKind::RZeroRevSig,
                ),
            })
        }
        "biquad~" => {
            // hvcc's user-facing `biquad~` (cycle 31). `libs/pd/biquad~.pd`:
            //   signal: `inlet~ -~>` -> `pd @hv_obj biquad $3 $4 $5 0 0` inlet 0
            //           -> outlet~   (HLangBiquad.reduce -> `__biquad_k~f`)
            //   control: loadbang -> `__var $1` -> `* -1` -> biquad inlet 4 (a1)
            //            loadbang -> `__var $2` -> `* -1` -> biquad inlet 5 (a2)
            //   (a list on the left inlet -> to_control -> 5 `__slice`s -> the
            //   same five coefficient inlets: a CONTROL message, out of scope.)
            // Generated C: `sBiquad_k_init(.., $3, $4, $5, 0, 0)` and the __hv_init
            // loadbang (timestamp 0, delivered before sample 0) sets a1/a2 =
            // `$1 * -1.0f` / `$2 * -1.0f`; missing args take the @hv_arg defaults
            // ($3 -> 1, the rest -> 0). Folded at compile time (`biquad_args`).
            // The abstraction has ONE inlet: any edge into inlet >= 1 is a hard
            // error; a control object on inlet 0 fails in its own resolve (C6).
            if let Some(e) = patch
                .edges
                .iter()
                .find(|e| e.dst_node == src.index && e.dst_inlet != 0)
            {
                return Err(format!(
                    "biquad~ (node {}) inlet {} is connected (from node {}); hvcc's biquad~ has \
                     one inlet (signal in / coefficient list)",
                    src.index, e.dst_inlet, e.src_node
                ));
            }
            if edge.src_outlet != 0 {
                return Err(format!(
                    "biquad~ (node {}) outlet {} is connected; biquad~ has one outlet",
                    src.index, edge.src_outlet
                ));
            }
            biquad_args(src)?;
            let input = resolve_signal(patch, src.index, 0, oscs_order, lops_order, noises_order, srp)?;
            // Four biquad cells per biquad~, in the shared filter slot table (R13).
            let slot = match lops_order.iter().position(|(ni, _, _)| *ni == src.index) {
                Some(i) => i,
                None => {
                    lops_order.push((src.index, 0.0, FilterKind::BiquadArgs));
                    lops_order.len() - 1
                }
            };
            Ok(Signal::Biquad(src.index, slot, Box::new(input)))
        }
        "cpole~" | "czero~" | "czero_rev~" => {
            // hvcc's complex one-pole / one-zero filters (cycle 31). Four signal
            // inlets, in hvcc's (x-position) order — read from libs/pd/*.pd:
            //   cpole~:     0 = re(x), 1 = im(x), 2 = re(a), 3 = im(a)
            //               (inlets 2/3 pass `*~ -1` = __hv_neg_f into __cpole~f)
            //   czero~ / czero_rev~: 0 = a (re x), 1 = b (im x), 2 = c (re coef),
            //               3 = d (im coef)
            // Two outlets: 0 = real, 1 = imaginary. No @hv_arg / `$N` in any of
            // the three: creation args are IGNORED (cpole~ 0.5 0.3 generates the
            // same C as cpole~). Unconnected inlets: cpole~ inlets 1..3 take
            // hvcc's ZERO buffer (and the neg is dropped, generated C); a
            // czero~ / czero_rev~ with an unconnected inlet, or a cpole~ without
            // inlet 0, is an UNVERIFIED shape (hvcc rewrites the inner graph) and
            // a hard error (C6). Fan-in into an inlet is the generic cascade.
            if let Some(e) = patch
                .edges
                .iter()
                .find(|e| e.dst_node == src.index && e.dst_inlet >= 4)
            {
                return Err(format!(
                    "{} (node {}) inlet {} is connected (from node {}); hvcc's {} has four \
                     signal inlets",
                    src.name, src.index, e.dst_inlet, e.src_node, src.name
                ));
            }
            if edge.src_outlet >= 2 {
                return Err(format!(
                    "{} (node {}) outlet {} is connected; {} has two outlets (0 = real, 1 = \
                     imaginary)",
                    src.name, src.index, edge.src_outlet, src.name
                ));
            }
            let kind = match src.name.as_str() {
                "cpole~" => FilterKind::CPole,
                "czero~" => FilterKind::CZero,
                _ => FilterKind::CZeroRev,
            };
            let mut ins: Vec<Option<Signal>> = Vec::with_capacity(4);
            for k in 0..4 {
                let connected = patch
                    .edges
                    .iter()
                    .any(|e| e.dst_node == src.index && e.dst_inlet == k);
                if !connected && (k == 0 || kind != FilterKind::CPole) {
                    return Err(format!(
                        "{} (node {}) inlet {} is unconnected: hvcc rewrites the abstraction's \
                         inner graph for that shape and it is not verified (connect {})",
                        src.name,
                        src.index,
                        k,
                        if kind == FilterKind::CPole {
                            "inlet 0"
                        } else {
                            "all four signal inlets"
                        }
                    ));
                }
                ins.push(if connected {
                    Some(resolve_signal(
                        patch,
                        src.index,
                        k,
                        oscs_order,
                        lops_order,
                        noises_order,
                        srp,
                    )?)
                } else {
                    None
                });
            }
            // Two f32 state cells per node, in the shared filter slot table (R13).
            let slot = match lops_order.iter().position(|(ni, _, _)| *ni == src.index) {
                Some(i) => i,
                None => {
                    lops_order.push((src.index, 0.0, kind));
                    lops_order.len() - 1
                }
            };
            let key = if edge.src_outlet == 0 {
                src.index
            } else {
                cfilt_out1_key(src.index)
            };
            Ok(Signal::CFilt(key, src.index, slot, kind, edge.src_outlet, ins))
        }
        "vcf~" => {
            // Cycle 69 (w1-fm5, B-OP5 step 5): hvcc's `libs/pd/vcf~.pd` (quotes fm5-cycle69 [V1]), op for op as
            // its graph computes it (HV_SIMD_NONE; no fma applies inside it, [V12]):
            //   inlets (x order): 0 = `inlet~ in`, 1 = `inlet~ f` (centre frequency, a SIGNAL), 2 = `inlet q`
            //   w    = f * (6.28319 / sr)            *~ (13), right = the loadbang `/` (k-rate)
            //   cf   = fmaxf(w, 1e-05f)              max~ 1e-05 (45)
            //   m    = fminf(cf, qv)                 min~ (39), right = q (q >= 1e-05) or -1
            //   omr  = m * invq                      *~ (14), right = 1 / q or -1
            //   negr = omr - 1                       -~ (16), right = sig~ 1
            //   re   = (in * omr) * amp              *~ (20), *~ (21), right = ampcorrect
            //   c    = cosf(cf)                      @hv_obj __cos~f (34): libm, D-OP1
            //   s    = sqrt~(1 - c * c)              *~ (24) square, -~ (25), libs/pd sqrt~ (masked)
            //   __cpole~f(re, ZERO, negr * c, negr * s)   NO `*~ -1` (unlike the user cpole~, [V2])
            // outlet 0 = the real output, outlet 1 = the imaginary one. qv / invq / amp come from the creation q
            // (`control::vcf_q_values`, folded) or, when the run-time queue drives inlet 2, from its cells
            // (`vcf_coef_key`, read each sample after the due messages, [Q1]).
            let q_vcf = q_vcf_driven(srp, src.index);
            if let Some(e) = patch.edges.iter().find(|e| {
                e.dst_node == src.index && (e.dst_inlet >= 3 || (e.dst_inlet == 2 && !q_vcf))
            }) {
                return Err(format!(
                    "vcf~ (node {}) inlet {} is connected (from node {}); a q message (control inlet 2) is \
                     lowered only on the run-time control queue, and vcf~ has three inlets",
                    src.index, e.dst_inlet, e.src_node
                ));
            }
            if edge.src_outlet >= 2 {
                return Err(format!(
                    "vcf~ (node {}) outlet {} is connected; vcf~ has two outlets (0 = real, 1 = imaginary)",
                    src.index, edge.src_outlet
                ));
            }
            for k in 0..2 {
                if !patch
                    .edges
                    .iter()
                    .any(|e| e.dst_node == src.index && e.dst_inlet == k)
                {
                    return Err(format!(
                        "vcf~ (node {}) signal inlet {} is unconnected: hvcc reduces the abstraction's inner \
                         graph differently for that shape and it is not verified (connect inlets 0 and 1)",
                        src.index, k
                    ));
                }
            }
            // $1 = q, default 0 (`f $1`); hvcc's C float literal of it.
            let q = match src.args.first() {
                None => 0.0f32,
                Some(a) => arg_f32(a.as_num().ok_or_else(|| {
                    format!("vcf~ (node {}) q arg is not a number", src.index)
                })?),
            };
            let x = resolve_signal(patch, src.index, 0, oscs_order, lops_order, noises_order, srp)?;
            let f = resolve_signal(patch, src.index, 1, oscs_order, lops_order, noises_order, srp)?;
            let slot = match lops_order.iter().position(|(ni, _, _)| *ni == src.index) {
                Some(i) => i,
                None => {
                    lops_order.push((src.index, q, FilterKind::Vcf));
                    lops_order.len() - 1
                }
            };
            let k = |j: usize| vcf_inner_key(src.index, j);
            let coef = |j: usize| BinRight::Signal(Box::new(Signal::VcfCoef(slot, j)));
            let sig = |s: &Signal| BinRight::Signal(Box::new(s.clone()));
            let w = Signal::Mul(k(0), Box::new(f), coef(3));
            let cf = Signal::Max(k(1), Box::new(w), BinRight::Scalar(arg_f32(1e-05) as f64));
            let m = Signal::Min(k(2), Box::new(cf.clone()), coef(0));
            let omr = Signal::Mul(k(3), Box::new(m), coef(1));
            let negr = Signal::Sub(k(4), Box::new(omr.clone()), BinRight::Scalar(1.0));
            let re0 = Signal::Mul(k(5), Box::new(x), sig(&omr));
            let re = Signal::Mul(k(6), Box::new(re0), coef(2));
            let c = Signal::Unary(k(7), UnOp::Cos, Box::new(cf));
            let c2 = Signal::Mul(k(8), Box::new(c.clone()), sig(&c));
            let om = Signal::Sub(k(9), Box::new(Signal::Sig(k(10), 1.0)), sig(&c2));
            let s = Signal::SqrtPos(k(11), Box::new(om));
            let coefr = Signal::Mul(k(12), Box::new(negr.clone()), sig(&c));
            let coefi = Signal::Mul(k(13), Box::new(negr), sig(&s));
            let key = if edge.src_outlet == 0 {
                src.index
            } else {
                cfilt_out1_key(src.index)
            };
            Ok(Signal::CFilt(
                key,
                src.index,
                slot,
                FilterKind::Vcf,
                edge.src_outlet,
                vec![Some(re), None, Some(coefr), Some(coefi)],
            ))
        }
        "r~" | "receive~" | "catch~" => {
            // Signal receive (cycle 23, D47): resolved per the hvcc-derived
            // `SendRecvPlan` (read-after-write alias, 2-send sum, or a delayed
            // one-sample var read). Structural errors were raised when the plan
            // was built; per-read errors (no send, 3+ sends, ..) surface here.
            // Cycle 38: `catch~` takes the same arms plus `Mix` (>= 2 throw~).
            match srp.reads.get(&src.index) {
                Some(ReadKind::Mix(elems)) => {
                    let mut vals: Vec<Signal> = Vec::new();
                    for (i, (s, delayed)) in elems.iter().enumerate() {
                        vals.push(if *delayed {
                            Signal::VarRead(catch_elem_key(src.index, 2 * i), srp.var_slot(*s))
                        } else {
                            resolve_signal(patch, *s, 0, oscs_order, lops_order, noises_order, srp)?
                        });
                    }
                    // r0 + ((r1 + r2) + r3) .. (cascade_expansion of inlet 1).
                    let mut it = vals.into_iter();
                    let r0 = it.next().expect("Mix has >= 2 elements");
                    let mut rest = it.next().expect("Mix has >= 2 elements");
                    for (j, v) in it.enumerate() {
                        rest = Signal::Add(
                            catch_elem_key(src.index, 2 * (j + 1) + 1),
                            Box::new(rest),
                            BinRight::Signal(Box::new(v)),
                        );
                    }
                    Ok(Signal::Add(src.index, Box::new(r0), BinRight::Signal(Box::new(rest))))
                }
                Some(ReadKind::Alias(s)) => {
                    resolve_signal(patch, *s, 0, oscs_order, lops_order, noises_order, srp)
                }
                Some(ReadKind::Sum2(s0, s1)) => {
                    let a = resolve_signal(patch, *s0, 0, oscs_order, lops_order, noises_order, srp)?;
                    let b = resolve_signal(patch, *s1, 0, oscs_order, lops_order, noises_order, srp)?;
                    Ok(Signal::Add(src.index, Box::new(a), BinRight::Signal(Box::new(b))))
                }
                Some(ReadKind::Delayed(s)) => Ok(Signal::VarRead(src.index, srp.var_slot(*s))),
                Some(ReadKind::Error(msg)) => Err(msg.clone()),
                None => Err(format!(
                    "{} (node {}) was not planned (internal error)",
                    src.name, src.index
                )),
            }
        }
        "delread~" => {
            // Fixed delay (cycle 32): validated by `DelayPlan::build` (no inlet
            // edge, outlet 0 only, a matching delwrite~).
            let k = srp.delay.use_reader(src.index).ok_or_else(|| {
                format!("delread~ (node {}) was not planned (internal error)", src.index)
            })?;
            Ok(Signal::DelRead(src.index, k))
        }
        "vd~" | "delread4~" => {
            // Variable delay (cycle 33): validated by `DelayPlan::build` (one
            // signal into inlet 0, outlet 0 only, a matching delwrite~ or bare
            // zero table).
            let k = srp.delay.use_vd(src.index).ok_or_else(|| {
                format!("{} (node {}) was not planned (internal error)", src.name, src.index)
            })?;
            let input = resolve_signal(patch, src.index, 0, oscs_order, lops_order, noises_order, srp)?;
            Ok(Signal::VdRead(src.index, k, Box::new(input)))
        }
        // Cycle 56 (w1-cyclone): the cyclone comparison binops (HLangBinop `ff` / `f_`
        // forms, as `max~`) and the cyclone bitwise abstractions (`inlet~` x-order = the heavy
        // op's inlets; NO creation arg is read by their body, so an arg is refused rather than
        // guessed; a missing inlet-1 signal is refused by resolve_signal as for any binop).
        name if cyclone_binop(name).is_some() => {
            let (op, bitwise) = cyclone_binop(name).expect("checked");
            if bitwise && !src.args.is_empty() {
                return Err(format!(
                    "`{}` (node {}) has creation args: hvcc's libs/cyclone/{}.pd body reads none \
                     (its `__{}~f` takes two signals), which pdlang does not model",
                    name,
                    src.index,
                    name.strip_prefix("cyclone/").unwrap_or(name),
                    match op {
                        CmpOp::BitAnd => "bit_and",
                        CmpOp::BitOr => "bit_or",
                        _ => "exc_or",
                    }
                ));
            }
            let left = resolve_signal(patch, src.index, 0, oscs_order, lops_order, noises_order, srp)?;
            let right = if bitwise {
                BinRight::Signal(Box::new(resolve_signal(
                    patch, src.index, 1, oscs_order, lops_order, noises_order, srp,
                )?))
            } else {
                resolve_binop_right(patch, src, name, oscs_order, lops_order, noises_order, srp)?
            };
            Ok(Signal::Cmp(src.index, op, Box::new(left), right))
        }
        name if is_cyclone_bitnot(name) => {
            if !src.args.is_empty() {
                return Err(format!(
                    "`{}` (node {}) has creation args: hvcc's libs/cyclone/bitnot~.pd body reads \
                     none, which pdlang does not model",
                    name, src.index
                ));
            }
            let input = resolve_signal(patch, src.index, 0, oscs_order, lops_order, noises_order, srp)?;
            Ok(Signal::BitNot(src.index, Box::new(input)))
        }
        // Cycle 57 (w1-cyclone2): the cyclone transcendental abstractions (quotes [L1]-[L15]):
        // `inlet~ -> pd @hv_obj __<op>~f [-> pd @hv_obj __bitsafe~f] -> outlet~`, `atan2~`,
        // `poltocar~` and `cartopol~` as their bodies (generated C, hvcc_gen_C.txt). Their bodies
        // read no `$N`, so an arg is refused rather than guessed (as the bitwise objects);
        // an unconnected signal inlet (hvcc's zero buffer) is refused by resolve_signal.
        name if cyclone_unop(name).is_some() || is_cyclone_trig2(name) => {
            let base = name.strip_prefix("cyclone/").unwrap_or(name);
            if !src.args.is_empty() {
                return Err(format!(
                    "`{}` (node {}) has creation args: hvcc's libs/cyclone/{}.pd body reads none, \
                     which pdlang does not model",
                    name, src.index, base
                ));
            }
            let two_out = matches!(base, "poltocar~" | "cartopol~");
            if edge.src_outlet >= if two_out { 2 } else { 1 } {
                return Err(format!(
                    "`{}` (node {}) outlet {} is connected: hvcc's libs/cyclone/{}.pd has {} \
                     outlet~",
                    name,
                    src.index,
                    edge.src_outlet,
                    base,
                    if two_out { 2 } else { 1 }
                ));
            }
            let n_in = if cyclone_unop(name).is_some() { 1 } else { 2 };
            if let Some(e) = patch
                .edges
                .iter()
                .find(|e| e.dst_node == src.index && e.dst_inlet >= n_in)
            {
                return Err(format!(
                    "`{}` (node {}) inlet {} is connected (from node {}): hvcc's \
                     libs/cyclone/{}.pd has {} signal inlet(s)",
                    name, src.index, e.dst_inlet, e.src_node, base, n_in
                ));
            }
            let k = |j: usize| unop_abs_key(src.index, j);
            let b = Box::new;
            for i in 0..n_in {
                if !patch
                    .edges
                    .iter()
                    .any(|e| e.dst_node == src.index && e.dst_inlet == i)
                {
                    return Err(format!(
                        "`{}` (node {}) has no signal into inlet {}: hvcc feeds its zero buffer to \
                         that libs/cyclone/{}.pd inlet~, which pdlang does not model",
                        name, src.index, i, base
                    ));
                }
            }
            if let Some((op, safe)) = cyclone_unop(name) {
                let x = resolve_signal(patch, src.index, 0, oscs_order, lops_order, noises_order, srp)?;
                return Ok(if safe {
                    Signal::Unary(src.index, UnOp::Bitsafe, b(Signal::Unary(k(0), op, b(x))))
                } else {
                    Signal::Unary(src.index, op, b(x))
                });
            }
            let in0 = resolve_signal(patch, src.index, 0, oscs_order, lops_order, noises_order, srp)?;
            let in1 = resolve_signal(patch, src.index, 1, oscs_order, lops_order, noises_order, srp)?;
            // Outlet 1 of a two-outlet object is memoised under its own key (as CFilt).
            let key = if edge.src_outlet == 0 {
                src.index
            } else {
                cfilt_out1_key(src.index)
            };
            Ok(match (base, edge.src_outlet) {
                // atan2~.pd: atan2f(inlet 0, inlet 1).
                ("atan2~", _) => Signal::Atan2(key, b(in0), b(in1)),
                // poltocar~.pd (generated C): x = a * cosf(p), y = a * sinf(p); a = inlet 0.
                ("poltocar~", o) => {
                    let (op, j) = if o == 0 { (UnOp::Cos, 0) } else { (UnOp::Sin, 1) };
                    let t = Signal::Unary(k(j), op, b(in1));
                    Signal::Mul(key, b(in0), BinRight::Signal(b(t)))
                }
                // cartopol~.pd (generated C): `__hv_mul_f(im, im, t); __hv_fma_f(re, re, t, t);
                // __hv_sqrt_f(t)` (hvcc fuses the `*~ re re` on the `+~`'s inlet 0) and
                // `__hv_atan2_f(im, re)`; re = inlet 0, im = inlet 1.
                (_, 0) => {
                    let im2 = Signal::Mul(k(2), b(in1.clone()), BinRight::Signal(b(in1)));
                    let f = Signal::Fma(
                        k(3),
                        b(in0.clone()),
                        BinRight::Signal(b(in0)),
                        BinRight::Signal(b(im2)),
                    );
                    Signal::Unary(key, UnOp::Sqrt, b(f))
                }
                _ => Signal::Atan2(key, b(in1), b(in0)),
            })
        }
        // Cycle 62 (B72 = B-OP3 S5): a kept sub-patch `inlet~` / `outlet~` is a buffer pass-through
        // (hvcc's `__graph` let, quotes sigsub-cycle62 [V12]): its value is its OWN inlet list folded
        // as hvcc's `cascade_expansion` does ([V10]; the parent's connections into a sub-patch inlet,
        // the child's into an outlet), no arithmetic of its own. Every shape hvcc gives its zero
        // buffer, and every message through a let, is refused before lowering
        // (`control::check_sig_subpatch`).
        n if (n == pdparse::SIG_LET_IN || n == pdparse::SIG_LET_OUT) && edge.src_outlet == 0 => {
            resolve_signal(patch, src.index, 0, oscs_order, lops_order, noises_order, srp)
        }
        other => Err(format!(
            "node {} inlet {} is driven by `{}`, expected osc~/phasor~/sig~/*~/+~/-~//~/max~/min~/clip~/wrap~/lop~/hip~/noise~/bp~/abs~/exp~/q8_sqrt~/sqrt~/cos~/rpole~/rzero~/rzero_rev~/biquad~/cpole~/czero~/czero_rev~/r~ (osc~/phasor~/sig~/*~/+~/-~//~/max~/min~/clip~/wrap~/lop~/hip~/noise~/bp~/abs~/exp~/q8_sqrt~/sqrt~/cos~/rpole~/rzero~/rzero_rev~/biquad~/cpole~/czero~/czero_rev~/s~/r~/dac~ scope)",
            dst_node, dst_inlet, other
        )),
    }
}

/// `bp~`'s creation args (cycle 22): `$1` = fc (default 22050, hvcc `@hv_arg $1
/// fc float 22050`), `$2` = q (default 1, `@hv_arg $2 q float 1`). hvcc's values
/// are C `float`s (`cVar_init_f(.., 440.0f)`), so both round through f32. A
/// non-numeric arg is an honest hard error (C6). Extra args are ignored, as
/// hvcc's abstraction declares only `$1`/`$2`.
fn bp_args(node: &pdparse::Node) -> Result<(f32, f32), String> {
    let arg = |i: usize, name: &str, default: f32| -> Result<f32, String> {
        match node.args.get(i) {
            None => Ok(default),
            Some(a) => a
                .as_num()
                .map(arg_f32)
                .ok_or_else(|| format!("bp~ (node {}) {} arg is not a number", node.index, name)),
        }
    };
    Ok((arg(0, "fc", 22050.0)?, arg(1, "q", 1.0)?))
}

/// `biquad~ <fb1> <fb2> <ff1> <ff2> <ff3>` creation args (cycle 31) folded to
/// hvcc's `SignalBiquad_k` coefficients `(b0, b1, b2, a1, a2)`, each an f32:
/// `b0 = $3` (default 1, `@hv_arg $3 x0 float 1`), `b1 = $4`, `b2 = $5`
/// (default 0), and the loadbang chain's `a1 = $1 * -1.0f`, `a2 = $2 * -1.0f`
/// (`__var $N` default 0, `cBinop_k_onMessage(.., HV_BINOP_MULTIPLY, -1.0f, ..)`,
/// so a missing `$1` gives a1 = -0.0). A non-numeric arg, or more than five
/// args (unverified), is a hard error (C6).
// `fb * -1.0` deliberately mirrors hvcc's control `* -1` (f32 multiply).
#[allow(clippy::neg_multiply)]
fn biquad_args(node: &pdparse::Node) -> Result<(f32, f32, f32, f32, f32), String> {
    if node.args.len() > 5 {
        return Err(format!(
            "biquad~ (node {}) has {} creation args; hvcc's biquad~ takes five (fb1 fb2 ff1 ff2 \
             ff3) and more is not verified",
            node.index,
            node.args.len()
        ));
    }
    let arg = |i: usize, default: f32| -> Result<f32, String> {
        match node.args.get(i) {
            None => Ok(default),
            Some(a) => a.as_num().map(arg_f32).ok_or_else(|| {
                format!(
                    "biquad~ (node {}) arg {} is not a number (runtime coefficient lists are out \
                     of scope)",
                    node.index,
                    i + 1
                )
            }),
        }
    };
    let (fb1, fb2) = (arg(0, 0.0)?, arg(1, 0.0)?);
    let (ff1, ff2, ff3) = (arg(2, 1.0)?, arg(3, 0.0)?, arg(4, 0.0)?);
    Ok((ff1, ff2, ff3, fb1 * -1.0, fb2 * -1.0))
}

/// hvcc's `bp~` loadbang control chain, emitted at init in hvcc's f32 order from
/// the RUNTIME sample rate (cycle 22, D46). Transcribed from hvcc's generated C
/// for verbatim test-bp.pd (evidence section 1); every op is a C `float`
/// control binop/unop (`HvControlBinop.c` `cBinop_perform_op`,
/// `HvControlUnop.c`, `HvUtils.h`):
///   qq    = fmaxf(q, 0.001f)                    f $2 -> max 0.001
///   fcx   = fc * 6.28319f                       f $1 -> * 6.28319
///   omega = (sr_f != 0) ? fcx / sr_f : 0        `/` (right = samplerate~)
///   c2    = cosf(omega) * 2.0f                  cos -> * 2 (coef1 right inlet)
///   onemr = fminf(omega / qq, 1.0f)             `/` (qq >= 0.001f, never 0) -> min 1
///   r     = (onemr * -1.0f) + 1.0f              * -1 -> + 1
///   a2    = ((r > 0 ? powf(r, 2) : 0) * -1) * -1   pow 2 -> * -1 -> * -1 -> inlet 5
///   a1    = (r * c2) * -1.0f                    * (coef1) -> * -1 -> inlet 4
///   b0    = (onemr * 2.0f) * (onemr + r*omega)  gain chain -> inlet 1
/// `cosf` is `llvm.cos.f32` (a libm `cosf` call; native = the same glibc cosf
/// hvcc's C calls). `powf(r, 2.0f)` is emitted as the f32 product `r * r`:
/// MEASURED bit-equal to this host's glibc `powf(r, 2.0f)` for EVERY positive
/// float r <= 1 (exhaustive, 1065353216 values, evidence section 2), and r is
/// always in [0, 1] here; the hvcc `f > 0 ? .. : 0` guard is kept as a select.
/// The `/ qq` divide-by-zero guard is omitted: qq >= 0.001f by construction.
/// Returns `(b0, a1, a2)`; b1 = b2 = 0 (biquad inlets 2/3 unconnected).
#[allow(clippy::too_many_arguments)]
fn bp_coeffs_ir<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    sr_f: FloatValue<'ctx>,
    sr_nz: inkwell::values::IntValue<'ctx>,
    fc: f32,
    q: f32,
    i: usize,
) -> (FloatValue<'ctx>, FloatValue<'ctx>, FloatValue<'ctx>) {
    let zero = f32t.const_float(0.0);
    let one = f32t.const_float(1.0);
    let two = f32t.const_float(2.0);
    let neg1 = f32t.const_float(-1.0);
    let n = |s: &str| format!("bp{}_{}", i, s);
    let qq = build_fp_binop_intrinsic(
        module,
        builder,
        f32t,
        "llvm.maxnum.f32",
        f32t.const_float(q as f64),
        f32t.const_float(HV_BP_Q_MIN as f64),
        &n("qq"),
    );
    let fcx = builder
        .build_float_mul(
            f32t.const_float(fc as f64),
            f32t.const_float(HV_LOP_TWO_PI),
            &n("fcx"),
        )
        .unwrap();
    let wdiv = builder.build_float_div(fcx, sr_f, &n("wdiv")).unwrap();
    let omega = builder
        .build_select(sr_nz, wdiv, zero, &n("w"))
        .unwrap()
        .into_float_value();
    let cos_fn = module.get_function("llvm.cos.f32").unwrap_or_else(|| {
        let ty = f32t.fn_type(&[f32t.into()], false);
        module.add_function("llvm.cos.f32", ty, None)
    });
    let c = builder
        .build_call(cos_fn, &[omega.into()], &n("cos"))
        .unwrap()
        .try_as_basic_value()
        .basic()
        .unwrap()
        .into_float_value();
    let c2 = builder.build_float_mul(c, two, &n("c2")).unwrap();
    let odiv = builder.build_float_div(omega, qq, &n("odiv")).unwrap();
    let onemr = build_fp_binop_intrinsic(
        module,
        builder,
        f32t,
        "llvm.minnum.f32",
        odiv,
        one,
        &n("onemr"),
    );
    let rneg = builder.build_float_mul(onemr, neg1, &n("rneg")).unwrap();
    let r = builder.build_float_add(rneg, one, &n("r")).unwrap();
    // pow 2 (guarded exactly like hvcc's HV_BINOP_POW: f > 0 ? powf(f, k) : 0).
    let rsq = builder.build_float_mul(r, r, &n("rsq")).unwrap();
    let rpos = builder
        .build_float_compare(inkwell::FloatPredicate::OGT, r, zero, &n("rpos"))
        .unwrap();
    let pw = builder
        .build_select(rpos, rsq, zero, &n("pow"))
        .unwrap()
        .into_float_value();
    let coef2 = builder.build_float_mul(pw, neg1, &n("coef2")).unwrap();
    let a2 = builder.build_float_mul(coef2, neg1, &n("a2")).unwrap();
    let coef1 = builder.build_float_mul(r, c2, &n("coef1")).unwrap();
    let a1 = builder.build_float_mul(coef1, neg1, &n("a1")).unwrap();
    let rw = builder.build_float_mul(r, omega, &n("rw")).unwrap();
    let s = builder.build_float_add(onemr, rw, &n("s")).unwrap();
    let g2 = builder.build_float_mul(onemr, two, &n("g2")).unwrap();
    let b0 = builder.build_float_mul(g2, s, &n("b0")).unwrap();
    (b0, a1, a2)
}

/// Memo keys for the two INNER nodes of a `hip~` composite expansion (cycle 20):
/// `j = 0` the fused `rzero~`, `j = 1` the `__rpole~f` (the outer gain keeps the
/// hip~ node's own index). Drawn from a region (`usize::MAX / 2` downward) that
/// cannot meet `clip_inner_key`/`wrap_inner_key` (`usize::MAX` downward) for any
/// realistic node index, and distinct per (hip~, j).
fn hip_inner_key(hip_index: usize, j: usize) -> usize {
    usize::MAX / 2 - 2 * hip_index - j
}

/// Memo key for the INNER `min~ $2` of a `clip~` composite expansion. The outer
/// `max~ $1` keeps the clip~ node's own parsed index (it IS the clip~ output, so
/// any consumer of the clip~ node shares it); the inner node is not a parsed node,
/// so it needs a key that can never collide with a real node index. Real indices
/// are small (line positions in a .pd file), so counting down from `usize::MAX`
/// is collision-free in practice and deterministic.
fn clip_inner_key(clip_index: usize) -> usize {
    usize::MAX - clip_index
}

/// Memo key for the INNER `__floor~f` of a `wrap~` composite expansion (the outer
/// `-~` keeps the wrap~ node's own index). Same synthetic key space as
/// `clip_inner_key`: a parsed node is exactly ONE object class, so a given
/// index is never both a clip~ and a wrap~ — the keys cannot collide.
fn wrap_inner_key(wrap_index: usize) -> usize {
    clip_inner_key(wrap_index)
}

/// Memo key of the `j`-th INNER node of a `cos~` composite expansion (cycle 27;
/// the final `+~`, here an fma, keeps the cos~ node's own index). A region
/// (`usize::MAX / 8` downward) disjoint from `fanin_add_key` (`usize::MAX / 4`
/// downward), `hip_inner_key` and `clip_inner_key` for any realistic node
/// index; distinct per (cos~, j) for j < 16.
fn cos_inner_key(cos_index: usize, j: usize) -> usize {
    usize::MAX / 8 - 16 * cos_index - j
}

/// Memo key of the `j`-th internal op of a `mtof~` / `dbtopow~` / `dbtorms~`
/// expansion (cycle 38; the last op keeps the node's own index). A region
/// (`usize::MAX / 64` downward) below `catch_elem_key` (`usize::MAX / 32`
/// downward, < 2^36 wide for any realistic node) and above every small node
/// index; distinct per (node, j) for j < 8.
fn unop_abs_key(node: usize, j: usize) -> usize {
    usize::MAX / 64 - 8 * node - j
}

/// Shapes of `ftom~` / `powtodb~` / `rmstodb~` (cycle 41) that pdlang still
/// refuses, each under its own diagnostic (B26: sweep-err matches this text).
/// The three bodies have ONE `inlet~` and read no `$N`; pdlang lowers only the
/// bare object with a connected signal inlet 0:
///   * an edge into an inlet other than 0;
///   * creation arguments (hvcc's body ignores them; pdlang does not verify that);
///   * nothing connected to inlet 0 (hvcc feeds its zero buffer, `max~ 0` of
///     which is +0 and `logf(+0)` = -inf; that path is not verified in pdlang).
fn log2_family_checks(patch: &Patch, src: &pdparse::Node) -> Result<(), String> {
    if let Some(e) = patch
        .edges
        .iter()
        .find(|e| e.dst_node == src.index && e.dst_inlet != 0)
    {
        return Err(format!(
            "{} (node {}) inlet {} is connected (from node {}): hvcc's libs/pd/{}.pd has one \
             `inlet~` (the `__log2~f` chain's input) and no inlet {}",
            src.name, src.index, e.dst_inlet, e.src_node, src.name, e.dst_inlet
        ));
    }
    if !src.args.is_empty() {
        return Err(format!(
            "{} (node {}) has {} creation argument(s): hvcc's libs/pd/{}.pd reads no `$N`; \
             pdlang lowers only the bare `{}` (argument handling not verified)",
            src.name,
            src.index,
            src.args.len(),
            src.name,
            src.name
        ));
    }
    if !patch
        .edges
        .iter()
        .any(|e| e.dst_node == src.index && e.dst_inlet == 0)
    {
        return Err(format!(
            "{} (node {}) has no signal into inlet 0: hvcc's zero-buffer input to its \
             `__log2~f` chain (logf(+0) = -inf) is not verified in pdlang",
            src.name, src.index
        ));
    }
    Ok(())
}

/// abs~ / exp~ / q8_sqrt~ / cos~ have exactly ONE signal inlet (`inlet~`); an
/// edge into any other inlet is a hard error (C6).
fn unop_inlet_check(patch: &Patch, src: &pdparse::Node) -> Result<(), String> {
    if let Some(e) = patch
        .edges
        .iter()
        .find(|e| e.dst_node == src.index && e.dst_inlet != 0)
    {
        return Err(format!(
            "{} (node {}) inlet {} is connected (from node {}); hvcc's {} has a single \
             signal inlet (0)",
            src.name, src.index, e.dst_inlet, e.src_node, src.name
        ));
    }
    Ok(())
}

/// hvcc's `cos~` (pd2hv `libs/pd/cos~.pd`, cycle 27), VERIFIED against the .pd
/// AND hvcc's generated `process()` (evidence section 1). Body (object index:
/// class): 6 `wrap~` -> 4 `-~ 0.5` -> 5 `abs~` -> 3 `-~ 0.25` -> 0 `*~ 6.28319`
/// = x; 9 `*~` x*x = x2; 7 x*x2 = x3; 8 x3*x2 = x5; 17 x5*x2 = x7; 20 x7*x2 = x9;
/// 15 `*~ 0.166667` (x3); 14 `-~` x - that; 16 `*~ 0.00833333` (x5) -> 13 `+~`;
/// 18 `*~ 0.000198413` (x7) -> 19 `-~`; 22 `*~ 2.75573e-06` (x9) -> 21 `+~` ->
/// outlet. hvcc's `fma_replacement` (HeavyGraph.py:693-741, recursing into the
/// abstraction's subgraph) fuses exactly the two muls whose single outlet edge
/// lands on an `__add~f` (16 -> 13, 22 -> 21): the generated C has exactly two
/// `__hv_fma_f`; 15 and 18 feed a `-~` RIGHT inlet (no fms), 0/7/8/9/17 fan out.
/// The body is fixed and internal, so the fusion is independent of the outer
/// patch and emitted directly here (the outer `FmaPlan` still governs a `*~`
/// feeding cos~'s inlet: only a fan-in cascade add there fuses). Constants are
/// hvcc's C `float` literals, parsed as f32 (`6.28319f`, ..) - exact in f64.
// 6.28319 is hvcc's literal (cos~.pd:2), deliberately NOT f32::consts::TAU.
#[allow(clippy::approx_constant)]
fn cos_expansion(cos_index: usize, input: Signal) -> Signal {
    let k = |j: usize| cos_inner_key(cos_index, j);
    let b = Box::new;
    let sig = |s: &Signal| BinRight::Signal(Box::new(s.clone()));
    let sc = |v: f32| BinRight::Scalar(v as f64);
    // wrap~ (wrap~.pd): x - floor(x).
    let floor = Signal::Floor(k(0), b(input.clone()));
    let w = Signal::Sub(k(1), b(input), sig(&floor));
    let a = Signal::Sub(k(2), b(w), sc(0.5));
    let ab = Signal::Unary(k(3), UnOp::Abs, b(a));
    let c = Signal::Sub(k(4), b(ab), sc(0.25));
    let x = Signal::Mul(k(5), b(c), sc(6.28319_f32));
    let x2 = Signal::Mul(k(6), b(x.clone()), sig(&x));
    let x3 = Signal::Mul(k(7), b(x.clone()), sig(&x2));
    let x5 = Signal::Mul(k(8), b(x3.clone()), sig(&x2));
    let x7 = Signal::Mul(k(9), b(x5.clone()), sig(&x2));
    let x9 = Signal::Mul(k(10), b(x7.clone()), sig(&x2));
    let t3 = Signal::Mul(k(11), b(x3), sc(0.166667_f32));
    let s1 = Signal::Sub(k(12), b(x), sig(&t3));
    let s2 = Signal::Fma(k(13), b(x5), sc(0.00833333_f32), sig(&s1));
    let t7 = Signal::Mul(k(14), b(x7), sc(0.000198413_f32));
    let s3 = Signal::Sub(k(15), b(s2), sig(&t7));
    Signal::Fma(cos_index, b(x9), sc(2.75573e-06_f32), sig(&s3))
}

/// Resolve the right operand of a signal binop (`*~` / `+~` / `-~` / `/~` /
/// `max~` / `min~`) from the parse: a scalar creation-arg if the node carries
/// one (`*~ 0.5`, `-~ 0.5`, `/~ 2.0`, `max~ 0`), else a second signal on inlet 1
/// (the two-signal form). A binop with neither is a hard error, never a silent
/// guess (C6). `class` names the object for the error message. Shared by all six
/// binops — their operand resolution is identical; only the emitted LLVM op
/// differs.
fn resolve_binop_right(
    patch: &Patch,
    src: &pdparse::Node,
    class: &str,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<BinRight, String> {
    match src.args.first().and_then(|a| a.as_num()) {
        Some(scalar) => {
            // A signal into the RIGHT inlet of a scalar-arg binop (`*~ 0.5`):
            // Pd makes that inlet control-rate, while hvcc's HLangBinop (`ff`
            // format) silently drops the arg and multiplies two signals. Before
            // cycle 25 pdlang silently dropped the EDGE. Unverified against Pd
            // semantics -> honest hard error (C6), never a silent drop.
            if let Some(e) = patch
                .edges
                .iter()
                .find(|e| e.dst_node == src.index && e.dst_inlet == 1)
            {
                return Err(format!(
                    "{} (node {}) has a scalar arg {} AND a connection into inlet 1 (from node \
                     {}): a signal into the right inlet of a scalar-arg binop is not supported",
                    class, src.index, scalar, e.src_node
                ));
            }
            // B27: the value is hvcc's `__hv_var_k_f(.., <repr>f, ..)` literal; the
            // identity reductions above stay on the f64 (HLangBinop.py:102-135).
            Ok(BinRight::Scalar(arg_f32(scalar) as f64))
        }
        None => {
            let sig = resolve_signal(
                patch,
                src.index,
                1,
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )
            .map_err(|e| {
                format!(
                    "{} (node {}) has no scalar arg and no signal on inlet 1: {}",
                    class, src.index, e
                )
            })?;
            Ok(BinRight::Signal(Box::new(sig)))
        }
    }
}

/// Evaluate a resolved `Signal` to an f32 value inside the inner loop, MEMOISED
/// by source node index (`cache`): a node is lowered exactly ONCE per sample and
/// its value reused by every consumer — so a shared `osc~` advances its phase
/// once, and a shared `*~` multiplies once (correct Pd dataflow). Reuses ONLY
/// the existing kernels: `osc_sample` for `osc~`, plain `build_float_mul` for
/// `*~`, plain `build_float_add` for `+~`, plain `build_float_sub` for `-~`,
/// plain `build_float_div` for `/~` (the last WRAPPED in hvcc's divide-by-zero
/// guard) — all 0 fast-math, C2. Pure codegen — no new kernel.
#[allow(clippy::too_many_arguments)]
fn eval_node<'ctx>(
    sig: &Signal,
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    fma_fn: inkwell::values::FunctionValue<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    oscs: &[OscInstance<'ctx>],
    lops: &[FilterInstance<'ctx>],
    noises: &[PointerValue<'ctx>],
    vds: &[VdInst<'ctx>],
    cache: &mut std::collections::HashMap<usize, FloatValue<'ctx>>,
) -> FloatValue<'ctx> {
    // One value per node per sample: if this node was already lowered this
    // sample, reuse it (do NOT re-advance an osc~ / re-multiply a *~).
    if let Some(v) = cache.get(&sig.node_index()) {
        return *v;
    }
    let val = match sig {
        Signal::Osc(_, i) => {
            let o = &oscs[*i];
            osc_sample(module, builder, fma_fn, f32t, i32t, o.phase_ptr, o.inc)
        }
        Signal::Phasor(_, i) => {
            // `phasor~`: hvcc's `__hv_phasor_k_f` ramp — NO polynomial, NO fma.
            let o = &oscs[*i];
            phasor_sample(builder, f32t, i32t, o.phase_ptr, o.inc)
        }
        Signal::Sig(_, k) => {
            // `sig~`: a plain `ConstantFP` — the creation-arg constant, the same
            // value on every sample (and every channel). NO kernel call, NO
            // arithmetic op, 0 fast-math (C2). This is the whole lowering: a
            // leaf constant source. hvcc's `sig~` fills the output block with
            // the same constant (`__var_k~f` with step=0, or `__hv_zero_f` when
            // k=0), so an f32 `const_float` per sample matches it exactly.
            f32t.const_float(*k as f64)
        }
        Signal::Mul(_, left, right) => {
            let l = eval_node(
                left, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, cache,
            );
            match right {
                BinRight::Scalar(s) => {
                    let scalar = f32t.const_float(*s);
                    builder.build_float_mul(l, scalar, "mul").unwrap()
                }
                BinRight::Signal(rs) => {
                    let r = eval_node(
                        rs, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, cache,
                    );
                    builder.build_float_mul(l, r, "mul").unwrap()
                }
            }
        }
        Signal::Add(_, left, right) => {
            // `+~`: a plain `fadd float` (0 fast-math, C2) — the sibling of the
            // `*~` plain fmul. Two signals, or signal×scalar, exactly like `*~`.
            let l = eval_node(
                left, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, cache,
            );
            match right {
                BinRight::Scalar(s) => {
                    let scalar = f32t.const_float(*s);
                    builder.build_float_add(l, scalar, "add").unwrap()
                }
                BinRight::Signal(rs) => {
                    let r = eval_node(
                        rs, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, cache,
                    );
                    builder.build_float_add(l, r, "add").unwrap()
                }
            }
        }
        Signal::Sub(_, left, right) => {
            // `-~`: a plain `fsub float` (0 fast-math, C2) — `left - right`.
            // NON-COMMUTATIVE: `l` is the LEFT operand (inlet 0, minuend), the
            // scalar/second-signal the RIGHT (subtrahend). Matches hvcc's
            // `__hv_sub_f` (`bIn0 - bIn1`). No new kernel.
            let l = eval_node(
                left, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, cache,
            );
            match right {
                BinRight::Scalar(s) => {
                    let scalar = f32t.const_float(*s);
                    builder.build_float_sub(l, scalar, "sub").unwrap()
                }
                BinRight::Signal(rs) => {
                    let r = eval_node(
                        rs, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, cache,
                    );
                    builder.build_float_sub(l, r, "sub").unwrap()
                }
            }
        }
        Signal::Div(_, left, right) => {
            // `/~`: a plain `fdiv float` (0 fast-math, C2) — `left / right`,
            // NON-COMMUTATIVE (`l` = inlet 0 dividend, right = divisor) — WRAPPED
            // in hvcc's divide-by-zero guard. hvcc's `__hv_div_f` scalar path
            // (`-DHV_SIMD_NONE`, what the harness compiles) is
            // `(bIn1 != 0.0f) ? (bIn0/bIn1) : 0.0f`, so a bare fdiv would diverge
            // wherever the divisor sample (an osc~ output) crosses zero. We MATCH
            // hvcc: `is_zero = (right == 0); result = select(is_zero, 0.0, l/right)`
            // (C1 parity — matching hvcc, not inventing a guard it lacks).
            let l = eval_node(
                left, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, cache,
            );
            let r = match right {
                BinRight::Scalar(s) => f32t.const_float(*s),
                BinRight::Signal(rs) => eval_node(
                    rs, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, cache,
                ),
            };
            let quotient = builder.build_float_div(l, r, "div").unwrap();
            let zero = f32t.const_float(0.0);
            // `right == 0.0` — ordered-equal; matches C `!=`'s complement for the
            // finite oscillator divisors here (no NaN divisor occurs).
            let is_zero = builder
                .build_float_compare(inkwell::FloatPredicate::OEQ, r, zero, "divzero")
                .unwrap();
            // select(is_zero, 0.0, quotient) == hvcc's `(d!=0) ? q : 0`.
            builder
                .build_select(is_zero, zero, quotient, "divguard")
                .unwrap()
                .into_float_value()
        }
        Signal::Max(_, left, right) => {
            // `max~`: a call to the `llvm.maxnum.f32` intrinsic — the LLVM
            // equivalent of hvcc's `fmaxf` (`__hv_max_f` → `hv_max_f` → `fmaxf`,
            // `HV_SIMD_NONE`). NOT an `fcmp ogt`+`select` (which propagates NaN
            // and mishandles signed zero, diverging from `fmaxf`). C1 = match
            // hvcc. Commutative, but keep `l` = inlet 0, `r` = arg/inlet 1 for
            // provenance. 0 fast-math, no new kernel.
            let l = eval_node(
                left, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, cache,
            );
            let r = match right {
                BinRight::Scalar(s) => f32t.const_float(*s),
                BinRight::Signal(rs) => eval_node(
                    rs, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, cache,
                ),
            };
            build_fp_binop_intrinsic(module, builder, f32t, "llvm.maxnum.f32", l, r, "max")
        }
        Signal::Cmp(_, op, left, right) => {
            // Cycle 56: HvMath.h HV_SIMD_NONE. Comparisons: `(bIn0 OP bIn1) ? 1.0f : 0.0f`
            // (C's `<` `<=` `>` `>=` `==` are ordered, `!=` is unordered-or-unequal). Bitwise:
            // `(float) ((int) bIn0 OP (int) bIn1)` = fptosi (C's truncating cast; out of the
            // i32 range it is C UB in hvcc, poison here: not modelled), the i32 op, sitofp.
            let l = eval_node(
                left, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, cache,
            );
            let r = match right {
                BinRight::Scalar(s) => f32t.const_float(*s),
                BinRight::Signal(rs) => eval_node(
                    rs, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, cache,
                ),
            };
            use inkwell::FloatPredicate as P;
            let pred = match op {
                CmpOp::Gt => Some(P::OGT),
                CmpOp::Gte => Some(P::OGE),
                CmpOp::Lt => Some(P::OLT),
                CmpOp::Lte => Some(P::OLE),
                CmpOp::Eq => Some(P::OEQ),
                CmpOp::Neq => Some(P::UNE),
                _ => None,
            };
            if let Some(p) = pred {
                let c = builder.build_float_compare(p, l, r, "ccmp").unwrap();
                builder
                    .build_select(c, f32t.const_float(1.0), f32t.const_float(0.0), "ccmp_sel")
                    .unwrap()
                    .into_float_value()
            } else {
                let li = builder
                    .build_float_to_signed_int(l, i32t, "cbit_l")
                    .unwrap();
                let ri = builder
                    .build_float_to_signed_int(r, i32t, "cbit_r")
                    .unwrap();
                let v = match op {
                    CmpOp::BitAnd => builder.build_and(li, ri, "cbit_and").unwrap(),
                    CmpOp::BitOr => builder.build_or(li, ri, "cbit_or").unwrap(),
                    _ => builder.build_xor(li, ri, "cbit_xor").unwrap(),
                };
                builder
                    .build_signed_int_to_float(v, f32t, "cbit_f")
                    .unwrap()
            }
        }
        Signal::BitNot(_, input) => {
            // Cycle 56: `(float) hv_bit_not_i((int) bIn)` = `(float) ~((int) x)`.
            let x = eval_node(
                input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, cache,
            );
            let xi = builder
                .build_float_to_signed_int(x, i32t, "cbnot_i")
                .unwrap();
            let v = builder.build_not(xi, "cbnot").unwrap();
            builder
                .build_signed_int_to_float(v, f32t, "cbnot_f")
                .unwrap()
        }
        Signal::Min(_, left, right) => {
            // `min~`: a call to the `llvm.minnum.f32` intrinsic — the LLVM
            // equivalent of hvcc's `fminf` (`__hv_min_f` → `hv_min_f` → `fminf`,
            // `HV_SIMD_NONE`). NOT an `fcmp olt`+`select`. C1 = match hvcc.
            // Commutative, 0 fast-math, no new kernel.
            let l = eval_node(
                left, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, cache,
            );
            let r = match right {
                BinRight::Scalar(s) => f32t.const_float(*s),
                BinRight::Signal(rs) => eval_node(
                    rs, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, cache,
                ),
            };
            build_fp_binop_intrinsic(module, builder, f32t, "llvm.minnum.f32", l, r, "min")
        }
        Signal::Floor(_, input) => {
            // Internal unary floor (wrap~'s inner `__floor~f`): a call to the
            // `llvm.floor.f32` intrinsic = hvcc's `floorf` (HV_SIMD_NONE). The
            // input is memoised, so when wrap~'s `-~` already lowered it this
            // sample, this is a cache hit (no second phasor~ advance). 0 fast-math.
            let x = eval_node(
                input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, cache,
            );
            floor_f32(module, builder, f32t, x)
        }
        Signal::RPole(_, slot, input) => {
            // lop~ = `*~ k` folded into hvcc's `__hv_rpole_f` (HV_SIMD_NONE):
            //   g = x * k;  y = g - b * ym;  ym = y;
            // `x * k` keeps hvcc's operand order (`__hv_mul_f(signal, k)`), and
            // `b * ym` is `bIn1 * o->ym`. Plain fmul/fmul/fsub — NO fma
            // contraction and NO fast-math flags (C2): hvcc's C is compiled at
            // -O2 -std=c11/c++11 (ISO => -ffp-contract=off) on baseline x86-64.
            // Exactly ONE load and ONE store of this lop~'s state slot per
            // sample; the whole node is memoised by the lop~ index, so a fanned
            // lop~ output updates its state once.
            let x = eval_node(
                input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, cache,
            );
            let l = &lops[*slot];
            // lop~ folds its `*~ k` here (`k = Some`); hip~'s RPole input is the
            // raw x (`k = None`, hvcc wires inlet~ straight into __rpole~f). SSA
            // names keep lop~'s `lop_*` so its emitted IR is byte-identical.
            let p = match l.kind {
                FilterKind::Lop => "lop",
                FilterKind::Hip => "hip",
                FilterKind::Bp => unreachable!("bp~ slots are lowered by Signal::Biquad"),
                FilterKind::RPoleSig | FilterKind::RZeroSig | FilterKind::RZeroRevSig => {
                    unreachable!("user rpole~/rzero~ slots are lowered by RPoleSig/RZeroSig")
                }
                FilterKind::BiquadArgs
                | FilterKind::CPole
                | FilterKind::CZero
                | FilterKind::CZeroRev
                | FilterKind::Vcf => {
                    unreachable!("biquad~/cpole~/czero~/vcf~ slots are lowered by Biquad/CFilt")
                }
                FilterKind::Samphold => {
                    unreachable!("samphold~ slots are lowered by Signal::Samphold")
                }
            };
            let g = match l.k {
                // Cycle 68 (w1-fm4, Rule D): a queue-driven lop~ reads k (and b below) loaded this sample.
                Some(k) => {
                    let k = cache.get(&lop_coef_key(*slot, 0)).copied().unwrap_or(k);
                    builder.build_float_mul(x, k, &format!("{}_g", p)).unwrap()
                }
                None => x,
            };
            let lb = cache.get(&lop_coef_key(*slot, 1)).copied().unwrap_or(l.b);
            let ym = builder
                .build_load(f32t, l.ym_ptr, &format!("{}_ym", p))
                .unwrap()
                .into_float_value();
            let fb = builder
                .build_float_mul(lb, ym, &format!("{}_fb", p))
                .unwrap();
            let y = builder.build_float_sub(g, fb, &format!("{}_y", p)).unwrap();
            builder.build_store(l.ym_ptr, y).unwrap();
            y
        }
        Signal::RZero(_, slot, input) => {
            // hip~'s inner `rzero~` (a = 1), hvcc `__hv_del1_f` HV_SIMD_NONE:
            //   d = o->x; o->x = x;  then  z = x - d * 1.0f
            // Exactly ONE load and ONE store of the delay slot per sample (the
            // node is memoised). `* 1.0f` omitted: exact identity (see Signal doc).
            let x = eval_node(
                input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, cache,
            );
            let x1 = lops[*slot]
                .x1_ptr
                .expect("RZero slot must be a hip~ slot with a delay cell");
            let d = builder
                .build_load(f32t, x1, "hip_d1")
                .unwrap()
                .into_float_value();
            builder.build_store(x1, x).unwrap();
            builder.build_float_sub(x, d, "hip_z").unwrap()
        }
        Signal::HipGain(_, slot, input) => {
            // hip~'s output `*~ g`: hvcc `__hv_varread_f(g)` + `__hv_mul_f(z, g)`.
            let z = eval_node(
                input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, cache,
            );
            let g = lops[*slot]
                .g
                .expect("HipGain slot must be a hip~ slot with a gain");
            // Cycle 68 (w1-fm4, Rule D): a queue-driven hip~ reads g loaded this sample.
            let g = cache.get(&lop_coef_key(*slot, 0)).copied().unwrap_or(g);
            builder.build_float_mul(z, g, "hip_out").unwrap()
        }
        Signal::Noise(_, slot) => {
            // hvcc noise~ (HV_SIMD_NONE): `__hv_mul_i` = `bIn0 * bIn1` on `int`
            // (wrapping two's-complement — a plain LLVM `mul`, no nsw/nuw),
            // `__hv_cast_if` = `(float) bIn` (`sitofp`, round-to-nearest),
            // `__hv_mul_f` by the k-rate constant 4.65661e-10f; then `vario`
            // writes the multiplied state back. ONE load + ONE store per sample
            // (memoised by node index). No fast-math, no fma (C2).
            let x = noises[*slot];
            let s = builder
                .build_load(i32t, x, "noise_s")
                .unwrap()
                .into_int_value();
            let s2 = builder
                .build_int_mul(s, i32t.const_int(HV_NOISE_LCG_MUL, false), "noise_s2")
                .unwrap();
            builder.build_store(x, s2).unwrap();
            let f = builder
                .build_signed_int_to_float(s2, f32t, "noise_f")
                .unwrap();
            builder
                .build_float_mul(f, f32t.const_float(HV_NOISE_OUT_SCALE as f64), "noise_out")
                .unwrap()
        }
        Signal::Biquad(ni, slot, input) => {
            // bp~ = hvcc `__hv_biquad_k_f` HV_SIMD_NONE, C left-to-right:
            //   y = ((((b0*x + b1*xm1) + b2*xm2) - a1*ym1) - a2*ym2)
            //   xm2 = xm1; xm1 = x; ym2 = ym1; ym1 = y;
            // Five plain fmul, two fadd, two fsub — NO fma contraction, NO
            // fast-math flags (C2; hvcc's C is -O2 ISO => -ffp-contract=off).
            // Exactly four loads + four stores of this bp~'s cells per sample;
            // the node is memoised by the bp~ index, so a fanned bp~ updates once.
            let x = eval_node(
                input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, cache,
            );
            let q = lops[*slot]
                .bq
                .as_ref()
                .expect("Biquad slot must be a bp~ slot with biquad state");
            // Cycle 63 (B70): a queue-driven bp~ reads b0 a1 a2 loaded this sample (emit_block_loop).
            let (qb0, qa1, qa2) = match (
                cache.get(&bp_coef_key(*ni, 0)),
                cache.get(&bp_coef_key(*ni, 1)),
                cache.get(&bp_coef_key(*ni, 2)),
            ) {
                (Some(b0), Some(a1), Some(a2)) => (*b0, *a1, *a2),
                _ => (q.b0, q.a1, q.a2),
            };
            let ld = |p: PointerValue<'ctx>, n: &str| {
                builder.build_load(f32t, p, n).unwrap().into_float_value()
            };
            let xm1 = ld(q.xm1, "bq_xm1");
            let xm2 = ld(q.xm2, "bq_xm2");
            let ym1 = ld(q.ym1, "bq_ym1");
            let ym2 = ld(q.ym2, "bq_ym2");
            let p0 = builder.build_float_mul(qb0, x, "bq_p0").unwrap();
            let p1 = builder.build_float_mul(q.b1, xm1, "bq_p1").unwrap();
            let s1 = builder.build_float_add(p0, p1, "bq_s1").unwrap();
            let p2 = builder.build_float_mul(q.b2, xm2, "bq_p2").unwrap();
            let s2 = builder.build_float_add(s1, p2, "bq_s2").unwrap();
            let p3 = builder.build_float_mul(qa1, ym1, "bq_p3").unwrap();
            let s3 = builder.build_float_sub(s2, p3, "bq_s3").unwrap();
            let p4 = builder.build_float_mul(qa2, ym2, "bq_p4").unwrap();
            let y = builder.build_float_sub(s3, p4, "bq_y").unwrap();
            builder.build_store(q.xm2, xm1).unwrap();
            builder.build_store(q.xm1, x).unwrap();
            builder.build_store(q.ym2, ym1).unwrap();
            builder.build_store(q.ym1, y).unwrap();
            y
        }
        Signal::DelRead(ni, k) => {
            // Loaded at its fixed point of the sample and pre-seeded into
            // `cache` (emit_block_loop); reaching here is a compiler bug.
            unreachable!(
                "delread~ (node {}, reader {}) must be pre-seeded in the sample",
                ni, k
            )
        }
        Signal::Ctl(ni) => {
            // Computed after the sample's due control events and pre-seeded into
            // `cache` (emit_block_loop, cycle 35); reaching here is a compiler bug.
            unreachable!(
                "control-driven node {} must be pre-seeded in the sample",
                ni
            )
        }
        Signal::Adc(key, c) => {
            // Cycle 61: loaded at the start of the sample and pre-seeded (emit_block_loop).
            unreachable!(
                "adc~ input {} (key {}) must be pre-seeded in the sample",
                c, key
            )
        }
        Signal::VcfCoef(slot, j) => {
            // Cycle 69: a queue-driven vcf~'s cells were pre-seeded under this key (memo hit above); otherwise
            // the creation q's folded constant, or the init-time 6.28319 / sr.
            let f = &lops[*slot];
            if *j == 3 {
                f.k.expect("vcf~ slot has 6.28319 / sr")
            } else {
                f.vc.expect("vcf~ slot has its q constants")[*j]
            }
        }
        Signal::OscSig(_, i, input) => {
            // Cycle 42 (B38): osc~ with a signal frequency = hvcc's `__hv_phasor_f`
            // (HvSignalPhasor.h:102-107, HV_SIMD_NONE) followed by the osc~.pd
            // cosine stage, in hvcc's generated order (hvcc_quotes.txt sec. 5):
            //   p = bits((phase>>9)|0x3F800000) - 1.0f; phase += (int)(in * f2sc);
            //   x = (|p - 0.5| - 0.25) * 2pi; x2 = x*x; x3 = x*x2; x5 = x3*x2;
            //   s = fma(x3, c3, x); s = fma(x5, c5, s)
            // A SEPARATE emitter from osc_sample / PhasorSig (value names `oss_`)
            // so no existing patch's IR moves. 2 llvm.fma.f32, 0 fast-math (C2).
            let fin = eval_node(
                input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, cache,
            );
            let o = &oscs[*i];
            let f2sc = o.f2sc.expect("signal-frequency osc~ slot has f2sc");
            let phase = builder
                .build_load(i32t, o.phase_ptr, "oss_phase")
                .unwrap()
                .into_int_value();
            let shifted = builder
                .build_right_shift(phase, i32t.const_int(9, false), false, "oss_sh")
                .unwrap();
            let ored = builder
                .build_or(shifted, i32t.const_int(0x3F80_0000, false), "oss_or")
                .unwrap();
            let as_f32 = builder
                .build_bit_cast(ored, f32t, "oss_f")
                .unwrap()
                .into_float_value();
            let p = builder
                .build_float_sub(as_f32, f32t.const_float(1.0), "oss_p")
                .unwrap();
            let step_f = builder.build_float_mul(fin, f2sc, "oss_stepf").unwrap();
            let step = builder
                .build_float_to_signed_int(step_f, i32t, "oss_step")
                .unwrap();
            let next = builder.build_int_add(phase, step, "oss_next").unwrap();
            builder.build_store(o.phase_ptr, next).unwrap();
            let pm = builder
                .build_float_sub(p, f32t.const_float(0.5), "oss_pm")
                .unwrap();
            let absf = fabs_f32(module, builder, f32t, pm);
            let y = builder
                .build_float_sub(absf, f32t.const_float(0.25), "oss_y")
                .unwrap();
            let x = builder
                .build_float_mul(y, f32t.const_float(TWO_PI), "oss_x")
                .unwrap();
            let x2 = builder.build_float_mul(x, x, "oss_x2").unwrap();
            let x3 = builder.build_float_mul(x, x2, "oss_x3").unwrap();
            let x5 = builder.build_float_mul(x3, x2, "oss_x5").unwrap();
            let fma = |a: FloatValue<'ctx>, b: FloatValue<'ctx>, c: FloatValue<'ctx>, nm: &str| {
                builder
                    .build_call(fma_fn, &[a.into(), b.into(), c.into()], nm)
                    .unwrap()
                    .try_as_basic_value()
                    .basic()
                    .unwrap()
                    .into_float_value()
            };
            let s1 = fma(x3, f32t.const_float(C3), x, "oss_s1");
            fma(x5, f32t.const_float(C5), s1, "oss_s2")
        }
        Signal::PhasorSig(_, i, input) => {
            // `__hv_phasor_f` HV_SIMD_NONE (HvSignalPhasor.h:102-107), in order:
            //   uphase.u = (phase >> 9) | 0x3F800000; out = uphase.f - 1.0f;
            //   phase += (int)(in * f2sc)        (f32 multiply, fptosi, u32 wrap)
            let x = eval_node(
                input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, cache,
            );
            let o = &oscs[*i];
            let f2sc = o.f2sc.expect("signal-rate phasor~ slot has f2sc");
            let phase = builder
                .build_load(i32t, o.phase_ptr, "phs_phase")
                .unwrap()
                .into_int_value();
            let shifted = builder
                .build_right_shift(phase, i32t.const_int(9, false), false, "phs_sh")
                .unwrap();
            let ored = builder
                .build_or(shifted, i32t.const_int(0x3F80_0000, false), "phs_or")
                .unwrap();
            let as_f32 = builder
                .build_bit_cast(ored, f32t, "phs_f")
                .unwrap()
                .into_float_value();
            let out = builder
                .build_float_sub(as_f32, f32t.const_float(1.0), "phs_out")
                .unwrap();
            let step_f = builder.build_float_mul(x, f2sc, "phs_stepf").unwrap();
            let step = builder
                .build_float_to_signed_int(step_f, i32t, "phs_step")
                .unwrap();
            let next = builder.build_int_add(phase, step, "phs_next").unwrap();
            builder.build_store(o.phase_ptr, next).unwrap();
            out
        }
        Signal::Samphold(_, slot, x, ctl) => {
            // samphold~ (cycle 38), hvcc HV_SIMD_NONE in its generated order:
            //   d = del1.x; del1.x = c;            __hv_del1_f(c)
            //   lt = (c < d) ? 1.0f : 0.0f         __hv_lt_f(c, d)
            //   if (lt != 0.0f) s = x; out = s     __hv_samphold_f(x, lt)
            // `lt != 0` is exactly `fcmp olt c, d` (false for NaN either way).
            let xv = eval_node(
                x, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, cache,
            );
            let cv = eval_node(
                ctl, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, cache,
            );
            let l = &lops[*slot];
            let s_ptr = l.x1_ptr.expect("samphold~ slot has its s cell");
            let d = builder
                .build_load(f32t, l.ym_ptr, "sh_d")
                .unwrap()
                .into_float_value();
            builder.build_store(l.ym_ptr, cv).unwrap();
            let lt = builder
                .build_float_compare(inkwell::FloatPredicate::OLT, cv, d, "sh_lt")
                .unwrap();
            let s_old = builder
                .build_load(f32t, s_ptr, "sh_s")
                .unwrap()
                .into_float_value();
            let s = builder
                .build_select(lt, xv, s_old, "sh_out")
                .unwrap()
                .into_float_value();
            builder.build_store(s_ptr, s).unwrap();
            s
        }
        Signal::VdRead(_, k, input) => {
            // `vd~` / `delread4~` (cycle 33, B14) — hvcc's `libs/pd/vd~.pd` as
            // its GENERATED process() runs it on HV_SIMD_NONE (evidence
            // harness/evidence/vd-cycle33.txt §1), op for op, f32 unless noted:
            //   H    = (float) table->head        __hv_tabhead_f (u32 -> f32)
            //   a0   = H + -1.0f                  __hv_var_k_f_r(-1) ; __hv_add_f
            //   d    = in * s1k                   __hv_mul_f (ms -> samples)
            //   d    = fminf(d, SZ - 1)           __hv_min_f
            //   d    = fmaxf(d, 0.0f)             __hv_zero_f ; __hv_max_f
            //   x    = a0 - d                     __hv_sub_f
            //   f    = floorf(x)                  __hv_floor_f
            //   wv   = (f < 0) ? SZ : 0.0f        __hv_lt_f ; __hv_and_f(SZ, lt)
            //   i    = (int) (f + wv)  (i32)      __hv_add_f ; __hv_cast_fi
            //   b    = buf[i + 1], a = buf[i]     __hv_add_i ; __hv_tabread_if x2
            //   y    = fmaf(b - a, x - f, a)      __hv_sub_f x2 ; __hv_fma_f
            // `__hv_and_f` NONE returns SZ when lt == 1 and 0 when lt == 0 (SZ >= 1
            // always, init clamps), so it is a select. 0 <= i <= size - 1 because
            // 0 <= H <= size and 0 <= d <= size - 1, so i + 1 <= size (the mirror
            // slot). Plain IEEE ops + llvm.{minnum,maxnum,floor,fma}.f32, 0
            // fast-math (C2).
            let din = eval_node(
                input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, cache,
            );
            let v = vds[*k];
            let nm = |s: &str| format!("vd{}_{}", k, s);
            let th = builder
                .build_load(i32t, v.th, &nm("th"))
                .unwrap()
                .into_int_value();
            let hf = builder
                .build_unsigned_int_to_float(th, f32t, &nm("h"))
                .unwrap();
            let a0 = builder
                .build_float_add(hf, f32t.const_float(-1.0), &nm("a0"))
                .unwrap();
            let d = builder.build_float_mul(din, v.s1k, &nm("d")).unwrap();
            let d1 = build_fp_binop_intrinsic(
                module,
                builder,
                f32t,
                "llvm.minnum.f32",
                d,
                v.szm1,
                &nm("dmin"),
            );
            let d2 = build_fp_binop_intrinsic(
                module,
                builder,
                f32t,
                "llvm.maxnum.f32",
                d1,
                f32t.const_float(0.0),
                &nm("dmax"),
            );
            let x = builder.build_float_sub(a0, d2, &nm("x")).unwrap();
            let f = floor_f32(module, builder, f32t, x);
            let lt = builder
                .build_float_compare(
                    inkwell::FloatPredicate::OLT,
                    f,
                    f32t.const_float(0.0),
                    &nm("lt"),
                )
                .unwrap();
            let wv = builder
                .build_select(lt, v.sz, f32t.const_float(0.0), &nm("wv"))
                .unwrap()
                .into_float_value();
            let idxf = builder.build_float_add(f, wv, &nm("idxf")).unwrap();
            let i = builder
                .build_float_to_signed_int(idxf, i32t, &nm("i"))
                .unwrap();
            let i1 = builder
                .build_int_add(i, i32t.const_int(1, false), &nm("i1"))
                .unwrap();
            // SAFETY: 0 <= i, i + 1 <= size <= cap (see above), inside cap + 1 words.
            let pb = unsafe { builder.build_in_bounds_gep(f32t, v.buf, &[i1], &nm("pb")) }.unwrap();
            let pa = unsafe { builder.build_in_bounds_gep(f32t, v.buf, &[i], &nm("pa")) }.unwrap();
            let b = builder
                .build_load(f32t, pb, &nm("b"))
                .unwrap()
                .into_float_value();
            let a = builder
                .build_load(f32t, pa, &nm("a"))
                .unwrap()
                .into_float_value();
            let diff = builder.build_float_sub(b, a, &nm("diff")).unwrap();
            let frac = builder.build_float_sub(x, f, &nm("frac")).unwrap();
            builder
                .build_call(fma_fn, &[diff.into(), frac.into(), a.into()], &nm("y"))
                .unwrap()
                .try_as_basic_value()
                .basic()
                .unwrap()
                .into_float_value()
        }
        Signal::VarRead(ni, slot) => {
            // Delayed r~ reads are loaded ONCE at the start of each sample and
            // pre-seeded into `cache` (build_module_from_graph_seeded), so the
            // memo lookup above always hits; reaching here is a compiler bug.
            unreachable!(
                "delayed r~ (node {}, var slot {}) must be pre-seeded at sample start",
                ni, slot
            )
        }
        Signal::Fma(_, a, b, c) => {
            // hvcc `__hv_fma_f` HV_SIMD_NONE = `fmaf(a, b, c)` (one rounding):
            // the `llvm.fma.f32` intrinsic, no fast-math flag (C2).
            let la = eval_node(
                a, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, cache,
            );
            let operand = |r: &BinRight,
                           cache: &mut std::collections::HashMap<usize, FloatValue<'ctx>>|
             -> FloatValue<'ctx> {
                match r {
                    BinRight::Scalar(s) => f32t.const_float(*s),
                    BinRight::Signal(rs) => eval_node(
                        rs, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, cache,
                    ),
                }
            };
            let lb = operand(b, cache);
            let lc = operand(c, cache);
            builder
                .build_call(fma_fn, &[la.into(), lb.into(), lc.into()], "fma")
                .unwrap()
                .try_as_basic_value()
                .basic()
                .unwrap()
                .into_float_value()
        }
        Signal::Unary(_, op, input) => {
            // hvcc `__hv_abs_f` / `__hv_exp_f` / `__hv_sqrt_f` HV_SIMD_NONE =
            // fabsf / expf / sqrtf: one intrinsic call, 0 fast-math (C2).
            let x = eval_node(
                input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, cache,
            );
            if *op == UnOp::Log2 {
                log2_f32(module, builder, f32t, x)
            } else if op.is_libm() {
                libm_call_f32(module, builder, f32t, op.intrinsic(), &[x])
            } else if *op == UnOp::Bitsafe {
                // hvcc __hv_bitsafe_f NONE: isnan(x) || isinf(x) ? 0.0f : x.
                let a = unary_f32(module, builder, f32t, "llvm.fabs.f32", x);
                let finite = builder
                    .build_float_compare(
                        inkwell::FloatPredicate::OLT,
                        a,
                        f32t.const_float(f64::INFINITY),
                        "bitsafe_fin",
                    )
                    .unwrap();
                builder
                    .build_select(finite, x, f32t.const_float(0.0), "bitsafe")
                    .unwrap()
                    .into_float_value()
            } else {
                unary_f32(module, builder, f32t, op.intrinsic(), x)
            }
        }
        Signal::Atan2(_, left, right) => {
            // Cycle 57: hvcc __hv_atan2_f NONE = atan2f(bIn0, bIn1), the target libm's.
            let l = eval_node(
                left, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, cache,
            );
            let r = eval_node(
                right, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, cache,
            );
            libm_call_f32(module, builder, f32t, "atan2f", &[l, r])
        }
        Signal::SqrtPos(_, input) => {
            // hvcc sqrt~ (HV_SIMD_NONE, generated C order):
            //   gt = (x > 0.0f) ? 1.0f : 0.0f;  s = sqrtf(x);
            //   out = (gt == 0 || s == 0) ? 0.0f : s   (gt is 1.0 otherwise)
            // `fcmp ogt` is false for NaN / -0.0 / +0.0 (as C's `>`), so those
            // give +0.0; `sqrtf` of a negative is NaN but masked. 0 fast-math.
            let x = eval_node(
                input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, cache,
            );
            let zero = f32t.const_float(0.0);
            let gt = builder
                .build_float_compare(inkwell::FloatPredicate::OGT, x, zero, "sqrt_gt")
                .unwrap();
            let s = unary_f32(module, builder, f32t, "llvm.sqrt.f32", x);
            let s_nz = builder
                .build_float_compare(inkwell::FloatPredicate::UNE, s, zero, "sqrt_snz")
                .unwrap();
            let keep = builder.build_and(gt, s_nz, "sqrt_keep").unwrap();
            builder
                .build_select(keep, s, zero, "sqrt_and")
                .unwrap()
                .into_float_value()
        }
        Signal::RPoleSig(_, slot, input, coef) => {
            // hvcc rpole~ (HV_SIMD_NONE): `b = a * -1.0f` (`__hv_neg_f`; the ZERO
            // buffer when inlet 1 is unconnected), `y = x - b * ym; ym = y`.
            // ONE load + ONE store of this node's own cell per sample (memoised).
            let x = eval_node(
                input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, cache,
            );
            let b = match coef {
                Some(c) => {
                    let a = eval_node(
                        c, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, cache,
                    );
                    builder
                        .build_float_mul(a, f32t.const_float(-1.0), "rpole_b")
                        .unwrap()
                }
                None => f32t.const_float(0.0),
            };
            let ym_ptr = lops[*slot].ym_ptr;
            let ym = builder
                .build_load(f32t, ym_ptr, "rpole_ym")
                .unwrap()
                .into_float_value();
            let fb = builder.build_float_mul(b, ym, "rpole_fb").unwrap();
            let y = builder.build_float_sub(x, fb, "rpole_y").unwrap();
            builder.build_store(ym_ptr, y).unwrap();
            y
        }
        Signal::RZeroSig(_, slot, input, coef, rev) => {
            // hvcc rzero~ / rzero_rev~ (HV_SIMD_NONE): `d = o->x; o->x = x;`
            //   rzero~:     z = x - d * a        (unconnected a: z = x)
            //   rzero_rev~: z = d - x * a        (unconnected a: z = d)
            // ONE load + ONE store of this node's own delay cell per sample.
            let x = eval_node(
                input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, cache,
            );
            let a = coef.as_ref().map(|c| {
                eval_node(
                    c, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, cache,
                )
            });
            let x1 = lops[*slot].ym_ptr;
            let d = builder
                .build_load(f32t, x1, "rzero_d")
                .unwrap()
                .into_float_value();
            builder.build_store(x1, x).unwrap();
            let (keep, scaled) = if *rev { (d, x) } else { (x, d) };
            match a {
                Some(a) => {
                    let p = builder.build_float_mul(scaled, a, "rzero_p").unwrap();
                    builder.build_float_sub(keep, p, "rzero_z").unwrap()
                }
                None => keep,
            }
        }
        Signal::CFilt(_, ni, slot, kind, outlet, ins) => {
            // cpole~ / czero~ / czero_rev~ (cycle 31), hvcc HV_SIMD_NONE, op for
            // op as in hvcc's generated C (evidence section 1). Both outlets are
            // computed here once per sample; the OTHER outlet's value is stored
            // in the memo under its own key so its consumers reuse it.
            let mut v: Vec<Option<FloatValue<'ctx>>> = Vec::with_capacity(4);
            for s in ins.iter() {
                v.push(s.as_ref().map(|s| {
                    eval_node(
                        s, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, cache,
                    )
                }));
            }
            let f = &lops[*slot];
            let c0 = f.ym_ptr;
            let c1 = f.x1_ptr.expect("complex filter slot has two cells");
            let ld = |p: PointerValue<'ctx>, n: &str| {
                builder.build_load(f32t, p, n).unwrap().into_float_value()
            };
            let mul = |a, b, n: &str| builder.build_float_mul(a, b, n).unwrap();
            let fma = |a: FloatValue<'ctx>, b: FloatValue<'ctx>, c: FloatValue<'ctx>, n: &str| {
                builder
                    .build_call(fma_fn, &[a.into(), b.into(), c.into()], n)
                    .unwrap()
                    .try_as_basic_value()
                    .basic()
                    .unwrap()
                    .into_float_value()
            };
            let (re, im) = match kind {
                FilterKind::CPole | FilterKind::Vcf => {
                    // __hv_neg_f (`* -1.0f`) on each CONNECTED coefficient inlet,
                    // hvcc's ZERO buffer (+0.0, no neg) on an unconnected one, then
                    // __hv_cpole_f (HvSignalCPole.h, NONE):
                    //   yr = xr - (b2*ymr - b3*ymi);  yi = xi - (b2*ymi + b3*ymr);
                    //   ymr = yr; ymi = yi;     (ymr = ymi = 0 at sCPole_init)
                    // Cycle 69: vcf~'s inner `@hv_obj __cpole~f` takes its coefficients with NO neg
                    // (quotes fm5-cycle69 [V1] [V2]).
                    let zero = f32t.const_float(0.0);
                    let raw = *kind == FilterKind::Vcf;
                    let neg = |a: Option<FloatValue<'ctx>>, n: &str| match a {
                        Some(a) if raw => a,
                        Some(a) => mul(a, f32t.const_float(-1.0), n),
                        None => zero,
                    };
                    let xr = v[0].expect("cpole~ inlet 0 is connected (resolve)");
                    let xi = v[1].unwrap_or(zero);
                    let b2 = neg(v[2], "cpole_b2");
                    let b3 = neg(v[3], "cpole_b3");
                    let ymr = ld(c0, "cpole_ymr");
                    let ymi = ld(c1, "cpole_ymi");
                    let p0 = mul(b2, ymr, "cpole_p0");
                    let p1 = mul(b3, ymi, "cpole_p1");
                    let dr = builder.build_float_sub(p0, p1, "cpole_dr").unwrap();
                    let yr = builder.build_float_sub(xr, dr, "cpole_yr").unwrap();
                    let p2 = mul(b2, ymi, "cpole_p2");
                    let p3 = mul(b3, ymr, "cpole_p3");
                    let di = builder.build_float_add(p2, p3, "cpole_di").unwrap();
                    let yi = builder.build_float_sub(xi, di, "cpole_yi").unwrap();
                    builder.build_store(c0, yr).unwrap();
                    builder.build_store(c1, yi).unwrap();
                    (yr, yi)
                }
                FilterKind::CZero | FilterKind::CZeroRev => {
                    let a = v[0].expect("czero~ inlets connected (resolve)");
                    let b = v[1].expect("czero~ inlets connected (resolve)");
                    let c = v[2].expect("czero~ inlets connected (resolve)");
                    let d = v[3].expect("czero~ inlets connected (resolve)");
                    // __hv_del1_f (NONE): `out = o->x; o->x = in` (x = 0 at init),
                    // on a (cell 0, `e`) and on b (cell 1, `f`).
                    let ea = ld(c0, "czero_ea");
                    builder.build_store(c0, a).unwrap();
                    let eb = ld(c1, "czero_eb");
                    builder.build_store(c1, b).unwrap();
                    if *kind == FilterKind::CZero {
                        // libs/pd/czero~.pd + generated C (fma_replacement fuses the
                        // lower-index `*~` 12 = eb*c into `+~` 14; `*~` 3 = d*eb into
                        // `-~` 11 inlet 0 is __hv_fms_f = two roundings):
                        //   im = b - fmaf(eb, c, ea*d)
                        //   re = a + ((d*eb) - (ea*c))
                        let p = mul(ea, d, "czero_p");
                        let s = fma(eb, c, p, "czero_s");
                        let im = builder.build_float_sub(b, s, "czero_im").unwrap();
                        let q = mul(ea, c, "czero_q");
                        let m = mul(d, eb, "czero_m");
                        let t = builder.build_float_sub(m, q, "czero_t").unwrap();
                        let re = builder.build_float_add(a, t, "czero_re").unwrap();
                        (re, im)
                    } else {
                        // libs/pd/czero_rev~.pd + generated C (`*~` 12 = a*d fuses
                        // into `+~` 15; `*~` 10 = a*c into `-~` 9 inlet 0 = fms):
                        //   im = eb - fmaf(a, d, b*c)
                        //   re = ea - ((a*c) - (b*d))
                        let p = mul(b, c, "czrev_p");
                        let s = fma(a, d, p, "czrev_s");
                        let im = builder.build_float_sub(eb, s, "czrev_im").unwrap();
                        let q = mul(b, d, "czrev_q");
                        let m = mul(a, c, "czrev_m");
                        let t = builder.build_float_sub(m, q, "czrev_t").unwrap();
                        let re = builder.build_float_sub(ea, t, "czrev_re").unwrap();
                        (re, im)
                    }
                }
                _ => unreachable!("CFilt slot kind is cpole~/czero~/czero_rev~"),
            };
            cache.insert(*ni, re);
            cache.insert(cfilt_out1_key(*ni), im);
            if *outlet == 0 {
                re
            } else {
                im
            }
        }
    };
    cache.insert(sig.node_index(), val);
    val
}

/// Build the `pdlang_render` module for an arbitrary (in-scope) patch by WALKING
/// THE PARSED GRAPH — the single lowering pass that replaces the two cycle-10
/// chain builders. It finds the `dac~`, resolves the `Signal` feeding each of
/// its inlets (0 = L, 1 = R) from the parsed edges, allocates one phase slot per
/// `osc~` in first-encounter order, and in the inner loop evaluates each inlet's
/// signal and stores it. Scope: `osc~`/`sig~`/`*~`/`+~`/`-~`/`/~`/`dac~` (both
/// scalar and two-signal binops; `sig~` a constant source); any other object or
/// missing endpoint is a hard error (C6). Reuses the existing `osc_sample` +
/// plain `build_float_mul` / `build_float_add` / `build_float_sub` /
/// `build_float_div` and a `sig~` `ConstantFP` — no new kernel, 0 fast-math.
///
/// Output geometry matches the osc~/dac~ slice: stereo, block-major,
/// `[bs L][bs R]` within each block (see the module header + `render_driver.c`).
pub fn build_module_from_graph<'ctx>(
    ctx: &'ctx Context,
    name: &str,
    patch: &Patch,
) -> Result<Module<'ctx>, String> {
    build_module_from_graph_seeded(ctx, name, patch, None)
}

/// `build_module_from_graph` with the per-build `noise~` seeds (cycle 21, D45).
///
/// `noise_seeds[k]` is the integer seed of the k-th `noise~` object of the patch
/// in FILE order (ascending parsed node index, counting every `noise~` node,
/// connected or not). hvcc reduces objects in that order and bakes one
/// `cRandom_init(.., <seed>)` per noise~ into its C; the harness prints them
/// (`--print-hvcc-seeds`, cRandom_init order) and the CLI takes them as
/// `--noise-seed s1[,s2..]`. A patch with a reachable noise~ and NO seeds is an
/// honest HARD ERROR (C6): hvcc has no canonical seed — it draws a fresh one per
/// build — so there is no default pdlang could truthfully claim to match. A seed
/// count different from the patch's noise~ count is likewise a hard error.
pub fn build_module_from_graph_seeded<'ctx>(
    ctx: &'ctx Context,
    name: &str,
    patch: &Patch,
    noise_seeds: Option<&[i64]>,
) -> Result<Module<'ctx>, String> {
    build_graph_module(
        ctx,
        name,
        patch,
        noise_seeds,
        StateAbi::Render,
        DEFAULT_MAX_SR,
    )
}

/// `build_module_from_graph_seeded` with an explicit compile-time maximum sample
/// rate (cycle 32, Plan D62 Option A): the capacity of every `delwrite~` table
/// is its size at `max_sr`. No effect on patches without delay lines.
pub fn build_module_from_graph_opts<'ctx>(
    ctx: &'ctx Context,
    name: &str,
    patch: &Patch,
    noise_seeds: Option<&[i64]>,
    max_sr: u32,
) -> Result<Module<'ctx>, String> {
    build_graph_module(ctx, name, patch, noise_seeds, StateAbi::Render, max_sr)
}

/// `build_ctx_module_from_graph_seeded` with an explicit compile-time maximum
/// sample rate (cycle 32, see `build_module_from_graph_opts`).
pub fn build_ctx_module_from_graph_opts<'ctx>(
    ctx: &'ctx Context,
    name: &str,
    patch: &Patch,
    noise_seeds: Option<&[i64]>,
    max_sr: u32,
) -> Result<Module<'ctx>, String> {
    build_graph_module(ctx, name, patch, noise_seeds, StateAbi::Ctx, max_sr)
}

/// The persistent-state ABI module for the SAME graphs (and the same hard
/// errors) as `build_module_from_graph_seeded` (cycle 24, Plan D48 / R13):
/// ```c
/// int32_t pdlang_ctx_size(void);                     /* bytes, 16-aligned */
/// void    pdlang_init(void *ctx, double sr);         /* zero/seed all state */
/// void    pdlang_process(void *ctx, float *out, int32_t n); /* one block */
/// ```
/// Every cell that is an `alloca` in `pdlang_render` lives in the host-owned
/// ctx (flat 4-byte slots, allocation order — docs/STATE-ABI.md); `pdlang_init`
/// runs today's exact init instruction sequence and stores the k-rate constants
/// in ctx; `pdlang_process` runs the shared per-sample body for one block
/// (`out[0..n)` = L, `out[n..2n)` = R). No arithmetic differs from the render
/// path, so init + per-block process is bit-identical to `pdlang_render`.
pub fn build_ctx_module_from_graph_seeded<'ctx>(
    ctx: &'ctx Context,
    name: &str,
    patch: &Patch,
    noise_seeds: Option<&[i64]>,
) -> Result<Module<'ctx>, String> {
    build_graph_module(ctx, name, patch, noise_seeds, StateAbi::Ctx, DEFAULT_MAX_SR)
}

/// hvcc's `dac~` channel map (cycle 36, B24): for pdlang's two output channels
/// (L = 0, R = 1) the dac~ inlet feeding it, if any. hvcc parses each arg with
/// Python's `int()` (PdAudioIoObject.py:50), gives the dac~ one inlet per arg
/// (HLangDac.py:37) and adds inlet i into output buffer `args[i] - 1`
/// (HLangDac.py:46-50); no args = channels `[1, 2]`. hvcc renders
/// `max(channels)` buffers (HeavyGraph.py:894), so a `dac~ 1` patch has ONE
/// channel there and pdlang's R stays `+0.0`. Hard errors (pdlang's shims are
/// fixed stereo; shapes not proven against hvcc): a channel outside 1..2, a
/// non-integer arg, two inlets on one channel (the order of the two `__add~f`
/// into one buffer is not verified), and an edge into an inlet the args do not
/// create.
fn dac_channel_map(patch: &Patch, dac: &pdparse::Node) -> Result<[Option<usize>; 2], String> {
    if dac.body.is_empty() {
        return Ok([Some(0), Some(1)]);
    }
    let mut chan: [Option<usize>; 2] = [None, None];
    for (i, tok) in dac.body.iter().enumerate() {
        let digits = tok.strip_prefix('+').unwrap_or(tok);
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return Err(format!(
                "dac~ (node {}) channel argument `{}` is not an integer (hvcc parses it with \
                 int())",
                dac.index, tok
            ));
        }
        let c: u64 = digits.parse().unwrap_or(u64::MAX);
        if !(1..=2).contains(&c) {
            return Err(format!(
                "dac~ (node {}) channel {} is outside 1..2: pdlang renders stereo only",
                dac.index, tok
            ));
        }
        let c = (c - 1) as usize;
        if let Some(j) = chan[c] {
            return Err(format!(
                "dac~ (node {}) inlets {} and {} both write channel {}: two dac~ inlets on one \
                 channel are not verified against hvcc",
                dac.index,
                j,
                i,
                c + 1
            ));
        }
        chan[c] = Some(i);
    }
    if let Some(e) = patch
        .edges
        .iter()
        .find(|e| e.dst_node == dac.index && e.dst_inlet >= dac.body.len())
    {
        return Err(format!(
            "dac~ (node {}) has {} inlet(s) but node {} connects to inlet {}",
            dac.index,
            dac.body.len(),
            e.src_node,
            e.dst_inlet
        ));
    }
    Ok(chan)
}

/// The one graph-walk lowering behind both ABIs (`abi` picks where state lives
/// and which entry points are emitted; the per-sample lowering is shared).
/// Cycle 48 (B50): the lowering below, then — only for a patch it ACCEPTED, so no
/// refused patch changes its diagnostic (B26) — `control::check_lowered_classes`:
/// a box of a class pdlang does not lower is refused wherever it sits instead of
/// being dropped because neither the signal walk nor the control plan reached it.
fn build_graph_module<'ctx>(
    ctx: &'ctx Context,
    name: &str,
    patch: &Patch,
    noise_seeds: Option<&[i64]>,
    abi: StateAbi,
    max_sr: u32,
) -> Result<Module<'ctx>, String> {
    // Cycle 51 (B19 step 14): hvcc's GUI value objects as pd2hv builds them (a GUI whose
    // reading is not proven is left as it was, so its refusal is unchanged).
    // Cycle 56: a message into a cyclone bitwise abstraction goes nowhere in hvcc (dropped, with
    // the message chain that only fed it); every other patch is unchanged.
    let cyc = crate::control::drop_cyclone_bitwise_messages(patch);
    // Cycle 57 (B65 a): a control-only inlet of a cyclone comparison gets pd2hv's `var` (sig~).
    let cyc = crate::control::insert_cyclone_cmp_vars(&cyc);
    // Cycle 59 (B67, B65 e): a control-only inlet of a VANILLA signal binop gets pd2hv's `var` too.
    let cyc = crate::control::insert_binop_vars(&cyc);
    let desugared = crate::control::desugar_gui(&cyc);
    let patch = &desugared;
    let m = build_graph_module_inner(ctx, name, patch, noise_seeds, abi, max_sr)?;
    crate::control::check_lowered_classes_env(
        patch,
        matches!(abi, StateAbi::Ctx),
        // Cycle 64: only a module whose queue lowered the env~s (their kernels exist) admits them.
        m.get_function("pdlang_env_init0").is_some(),
    )?;
    Ok(m)
}

fn build_graph_module_inner<'ctx>(
    ctx: &'ctx Context,
    name: &str,
    patch: &Patch,
    noise_seeds: Option<&[i64]>,
    abi: StateAbi,
    max_sr: u32,
) -> Result<Module<'ctx>, String> {
    // Resolve the two dac~ inlets to signal trees, interning oscillators in
    // first-encounter order (L inlet first, then R) so phase-slot allocation
    // order matches the hand-built osc~/dac~ builder for test-osc.pd.
    // Cycle 40 (B34): `inf` / `nan` creation-arg text is refused first.
    crate::pdparse::check_nonfinite_args(patch)?;
    let dac = patch.nodes.iter().find(|n| n.name == "dac~");
    // Cycle 39: a patch with a `print` op may have no dac~ (hvcc's control tests:
    // test-print.pd); it renders silent stereo. Every other dac~-less patch keeps
    // the historical error, decided BEFORE the control plan so no diagnostic moves.
    let plan_prints = |p: &Option<ControlPlan>| {
        p.as_ref()
            .map(|c| {
                c.all_ops().any(|o| matches!(o, CtlOp::Print { .. }))
                    // Cycle 45: a timed plan's print events.
                    || c.timed.as_ref().map(|t| t.has_print()).unwrap_or(false)
                    // Cycle 46: a run-time queue plan's prints.
                    || c.queue.as_ref().map(|q| q.has_print()).unwrap_or(false)
                    // Cycle 55: a run-time queue plan's host output calls (test_midi_out: no dac~, no print).
                    || c.queue.as_ref().map(|q| q.has_host_send()).unwrap_or(false)
                    // Cycle 53: a `threshold~` whose bangs reach a print (run-time prints).
                    || c
                        .sigctl
                        .as_ref()
                        .and_then(|s| s.thr.as_ref())
                        .map(|t| t.outs.iter().any(|o| !o.is_empty()))
                        .unwrap_or(false)
            })
            .unwrap_or(false)
    };
    if dac.is_none() {
        // A dac~-less patch that contains a `print` object reports its control
        // diagnostic (the reason it cannot print); any other keeps the old text.
        let has_print_obj = patch.nodes.iter().any(|n| n.name == "print")
            // Cycle 55: a MIDI patch (hvcc's test_midi_out vectors have no dac~ and no print) reports
            // its control diagnostic too, not "patch has no dac~ node".
            || patch
                .nodes
                .iter()
                .any(|n| crate::control::is_midi_obj(n) || n.name == "midiout")
            // Cycle 58: so does a patch with a host parameter (an extern receive / send).
            || crate::control::has_host_param(patch);
        // Cycle 40: a dac~-less patch made ONLY of lowered control objects
        // (hvcc's test-empty_patch / test-hanging_binop: no dac~, no print op)
        // renders silent stereo too (docs/STATE-ABI.md).
        match ControlPlan::build(patch) {
            Ok(ref p) if plan_prints(p) || crate::control::is_control_only(patch) => {}
            Err(e) if has_print_obj => return Err(e),
            // Cycle 47: a shape hvcc rejects too (its expect-error vectors, e.g.
            // test_trigger_invalid_args: a lone `t f 1 2 b a e`) names its cause.
            Err(e) if e.contains(crate::control::HVCC_REJECTS) => return Err(e),
            _ => return Err("patch has no dac~ node".to_string()),
        }
    }

    let mut oscs_order: Vec<(usize, f64)> = Vec::new();
    let mut lops_order: Vec<(usize, f32, FilterKind)> = Vec::new();
    let mut noises_order: Vec<usize> = Vec::new();
    // Signal s~/r~ plan (cycle 23, D47): hvcc's var write/read order, computed
    // once from the whole patch (a patch with no s~/r~ gets an empty plan).
    // Control first (cycle 35): its section-5 hard errors name the control cause.
    let ctl_plan = ControlPlan::build(patch)?;
    // Cycle 52 (D102): one warning per receive name with no in-patch sender, on stderr (the
    // emitted module is unaffected).
    if let Some(c) = &ctl_plan {
        for w in &c.warnings {
            eprintln!("{}", w);
        }
    }
    let mut srp = SendRecvPlan::build(patch)?;
    srp.ctl = ctl_plan;
    // Cycle 61 (B66): `adc~` is lowered on the ctx ABI only (an input buffer, `pdlang_process_in`);
    // the render ABI (`pdlang_render`, the sweep oracle path) keeps its refusal text.
    if matches!(abi, StateAbi::Ctx) {
        srp.adc_ok = true;
        srp.num_inputs = adc_num_inputs(patch)?;
    }
    let srp = srp;
    let has_print = plan_prints(&srp.ctl);
    // A dac~ inlet with NO connection renders silence, as hvcc's (its output
    // buffer is zeroed and nothing is added). Needed by hvcc's verbatim
    // test-send_receive.pd (dac~ inlet 1 unconnected). A connected inlet takes
    // the unchanged path, so every prior patch's IR is untouched.
    let dac_index = dac.map(|d| d.index).unwrap_or(usize::MAX);
    let dac_inlet_connected = |k: usize| {
        dac.is_some()
            && patch
                .edges
                .iter()
                .any(|e| e.dst_node == dac_index && e.dst_inlet == k)
    };
    // Cycle 36 (B24): hvcc routes dac~ inlet i to output channel args[i] - 1
    // (HLangDac.py:46-50; no args = [1, 2], PdAudioIoObject.py:47-51). `chan[c]`
    // is the dac~ inlet feeding pdlang's output channel c (L = 0, R = 1); the
    // no-arg / `dac~ 1 2` / `dac~ 1` maps are the identity, so their IR is unchanged.
    let chan = match dac {
        Some(d) => dac_channel_map(patch, d)?,
        None => [None, None],
    };
    let chan_connected = |c: usize| chan[c].map(dac_inlet_connected).unwrap_or(false);
    let sig_l = if chan_connected(0) {
        Some(resolve_signal(
            patch,
            dac_index,
            chan[0].expect("connected channel has an inlet"),
            &mut oscs_order,
            &mut lops_order,
            &mut noises_order,
            &srp,
        )?)
    } else {
        None
    };
    let sig_r = if chan_connected(1) {
        Some(resolve_signal(
            patch,
            dac_index,
            chan[1].expect("connected channel has an inlet"),
            &mut oscs_order,
            &mut lops_order,
            &mut noises_order,
            &srp,
        )?)
    } else {
        None
    };
    if dac.is_some() && sig_l.is_none() && sig_r.is_none() && !has_print {
        return Err(format!("dac~ (node {}) has no connected inlet", dac_index));
    }
    // The input of every interned one-sample var's s~ (resolved AFTER the dac~
    // trees, so prior patches' slot order is unchanged; resolving a var input
    // may intern further vars, hence the index loop).
    let mut var_inputs: Vec<Signal> = Vec::new();
    while var_inputs.len() < srp.vars.borrow().len() {
        let s = srp.vars.borrow()[var_inputs.len()];
        var_inputs.push(resolve_signal(
            patch,
            s,
            0,
            &mut oscs_order,
            &mut lops_order,
            &mut noises_order,
            &srp,
        )?);
    }
    let var_sends: Vec<usize> = srp.vars.borrow().clone();

    // Delay lines (cycle 32): the tables of every reached delread~, in
    // first-use order, and each table's writer input (resolved AFTER the dac~
    // trees and s~ vars, so no prior patch's slot order changes; a writer's
    // input may reach more readers of its own table — feedback — hence the loop).
    let dp = &srp.delay;
    let mut del_tables: Vec<usize> = Vec::new();
    let mut del_inputs: Vec<Option<Signal>> = Vec::new();
    loop {
        for ri in dp.used.borrow().iter() {
            let t = dp.readers[*ri].table;
            if !del_tables.contains(&t) {
                del_tables.push(t);
            }
        }
        // vd~ tables (cycle 33) after every fixed-reader table: a patch without
        // vd~ keeps its table order (and IR) unchanged.
        for vi in dp.used_vd.borrow().iter() {
            let t = dp.vds[*vi].table;
            if !del_tables.contains(&t) {
                del_tables.push(t);
            }
        }
        if del_inputs.len() == del_tables.len() {
            break;
        }
        let tb = &dp.tables[del_tables[del_inputs.len()]];
        if tb.bare.is_some() {
            // Bare vd~ table (cycle 33): never written, no input.
            del_inputs.push(None);
            continue;
        }
        let w = tb.writer;
        del_inputs.push(Some(resolve_signal(
            patch,
            w,
            0,
            &mut oscs_order,
            &mut lops_order,
            &mut noises_order,
            &srp,
        )?));
    }
    let del_used: Vec<usize> = dp.used.borrow().clone();
    let vd_used: Vec<usize> = dp.used_vd.borrow().clone();
    // Cycle 53: the signal into each signal -> control object's inlet 0 (resolved after every
    // earlier tree, so no other patch's slot order changes). Only its SIGNAL connections count
    // (its messages are the control plan's); none = hvcc's zero buffer; a fan-in is refused.
    let sc_input = |node: Option<usize>,
                    oscs_order: &mut Vec<(usize, f64)>,
                    lops_order: &mut Vec<(usize, f32, FilterKind)>,
                    noises_order: &mut Vec<usize>|
     -> Result<Option<Signal>, String> {
        let node = match node {
            Some(n) => n,
            None => return Ok(None),
        };
        let sig: Vec<&pdparse::Edge> = patch
            .edges
            .iter()
            .filter(|e| {
                e.dst_node == node
                    && e.dst_inlet == 0
                    && patch
                        .node(e.src_node)
                        .map(crate::pdparse::sig_src_node)
                        .unwrap_or(false)
            })
            .collect();
        match sig.as_slice() {
            [] => Ok(None),
            [e] => Ok(Some(resolve_edge(
                patch,
                e,
                node,
                0,
                oscs_order,
                lops_order,
                noises_order,
                &srp,
            )?)),
            _ => Err(format!(
                "control: node {} inlet 0 has {} signal connections: a signal fan-in into a \
                 signal -> control object is not verified (cycle 53)",
                node,
                sig.len()
            )),
        }
    };
    let scp = srp.ctl.as_ref().and_then(|c| c.sigctl.clone());
    // Cycle 56: one input per `snapshot~` (SigCtl::snaps order); a single `snapshot~` resolves
    // exactly as in cycle 53 (same slot interning order).
    let mut sig_snap: Vec<Option<Signal>> = Vec::new();
    for sn in scp.as_ref().map(|s| s.snaps.clone()).unwrap_or_default() {
        sig_snap.push(sc_input(
            Some(sn),
            &mut oscs_order,
            &mut lops_order,
            &mut noises_order,
        )?);
    }
    let sig_thr = sc_input(
        scp.as_ref().and_then(|s| s.thr.as_ref().map(|t| t.node)),
        &mut oscs_order,
        &mut lops_order,
        &mut noises_order,
    )?;
    // Cycle 64 (B70): the signal into each queue-lowered env~ (plan order), resolved after every earlier
    // tree (no other patch's slot order changes).
    let env_nodes: Vec<usize> = srp
        .ctl
        .as_ref()
        .and_then(|c| c.queue.as_ref())
        .map(|q| q.envs.iter().map(|e| e.node).collect())
        .unwrap_or_default();
    let mut sig_env: Vec<Option<Signal>> = Vec::new();
    for en in env_nodes {
        sig_env.push(sc_input(
            Some(en),
            &mut oscs_order,
            &mut lops_order,
            &mut noises_order,
        )?);
    }
    // Cycle 67 (w1-fm3, Rule C): the signal into each queue-lowered snapshot~ (plan order), resolved after
    // every earlier tree (no other patch's slot order changes). A nested patch with >= 2 of them: their plan
    // order must be hvcc's per-graph order (HvGraphs), else refused.
    let qsnap_nodes: Vec<usize> = srp
        .ctl
        .as_ref()
        .and_then(|c| c.queue.as_ref())
        .map(|q| q.snaps.iter().map(|s| s.node).collect())
        .unwrap_or_default();
    // Cycle 70 (w1-fm6, Rule G): in a nested patch with >= 2 of them, the per-sample `__hv_sample_f` calls run in
    // hvcc's per-graph signal order ([O1]-[O10]; equal-ts FIFO [S4]) whatever the plan order; a pair whose order
    // the model does not prove is refused with its cause. Every other patch: plan order (identity, same IR).
    // (`hv_tree`: S5 or historical flattening -- a sub-patch with snapshot~ and no outlet~ is historical, and its
    // plan order is NOT hvcc's order in general: probes p70a-c, which master renders in the wrong order.)
    let qsnap_order: Vec<usize> = if qsnap_nodes.len() >= 2 && !patch.hv_tree.is_empty() {
        hv_snap_order(patch, &qsnap_nodes)?
    } else {
        (0..qsnap_nodes.len()).collect()
    };
    let mut sig_qsnap: Vec<Option<Signal>> = Vec::new();
    for sn in qsnap_nodes {
        sig_qsnap.push(sc_input(
            Some(sn),
            &mut oscs_order,
            &mut lops_order,
            &mut noises_order,
        )?);
    }

    // hvcc's fma_replacement (cycle 26, R16): rewrite the resolved trees AFTER
    // resolution, so slot interning order (and every non-fusing patch's IR) is
    // unchanged.
    let fma_plan = FmaPlan::build(patch, &srp);
    let sig_l = sig_l.map(|s| fma_plan.apply(s)).transpose()?;
    let sig_r = sig_r.map(|s| fma_plan.apply(s)).transpose()?;
    let sig_snap = sig_snap
        .into_iter()
        .map(|s| s.map(|s| fma_plan.apply(s)).transpose())
        .collect::<Result<Vec<Option<Signal>>, String>>()?;
    let sig_thr = sig_thr.map(|s| fma_plan.apply(s)).transpose()?;
    let sig_env = sig_env
        .into_iter()
        .map(|s| s.map(|s| fma_plan.apply(s)).transpose())
        .collect::<Result<Vec<Option<Signal>>, String>>()?;
    let sig_qsnap = sig_qsnap
        .into_iter()
        .map(|s| s.map(|s| fma_plan.apply(s)).transpose())
        .collect::<Result<Vec<Option<Signal>>, String>>()?;
    let var_inputs = var_inputs
        .into_iter()
        .map(|s| fma_plan.apply(s))
        .collect::<Result<Vec<Signal>, String>>()?;
    let del_inputs = del_inputs
        .into_iter()
        .map(|s| s.map(|s| fma_plan.apply(s)).transpose())
        .collect::<Result<Vec<Option<Signal>>, String>>()?;
    // Compile-time capacity per used table at `max_sr` (Option A, D62).
    let del_caps: Vec<u32> = del_tables
        .iter()
        .map(|t| {
            let tb = &dp.tables[*t];
            let cap = match tb.bare {
                Some(n) => n as u64,
                None => delay_size_at(max_sr, tb.wms),
            };
            if cap > DELAY_MAX_CAP as u64 {
                Err(format!(
                    "delwrite~ (node {}) `{}` needs {} samples at the max sample rate {} Hz: \
                     more than the {} supported",
                    tb.writer, tb.name, cap, max_sr, DELAY_MAX_CAP
                ))
            } else {
                Ok(cap as u32)
            }
        })
        .collect::<Result<Vec<u32>, String>>()?;

    // Per-noise~ init state from its seed (file-order rank among ALL noise~).
    let mut all_noise: Vec<usize> = patch
        .nodes
        .iter()
        .filter(|n| n.name == "noise~")
        .map(|n| n.index)
        .collect();
    all_noise.sort_unstable();
    // Supplied seeds must match the patch's noise~ count even when no noise~
    // is reachable (a stray seed list is a caller mistake, not silently dropped).
    if let Some(seeds) = noise_seeds {
        if seeds.len() != all_noise.len() {
            return Err(format!(
                "patch has {} noise~ object(s) but {} noise seed(s) were supplied",
                all_noise.len(),
                seeds.len()
            ));
        }
    }
    let noise_inits: Vec<i32> = if noises_order.is_empty() {
        Vec::new()
    } else {
        let seeds = noise_seeds.ok_or_else(|| {
            format!(
                "patch has {} noise~ object(s) but no seed was supplied: hvcc draws a fresh \
                 `random` seed per build, so pdlang needs the build's seed(s) explicitly \
                 (--noise-seed s1[,s2..], file order; read them from hvcc's generated C)",
                all_noise.len()
            )
        })?;
        noises_order
            .iter()
            .map(|ni| {
                let rank = all_noise
                    .iter()
                    .position(|a| a == ni)
                    .expect("noise~ node listed");
                hv_noise_init_state(seeds[rank])
            })
            .collect()
    };

    let module = ctx.create_module(name);
    let builder = ctx.create_builder();

    let f32t = ctx.f32_type();
    let f64t = ctx.f64_type();
    let i32t = ctx.i32_type();
    let i64t = ctx.i64_type();
    let f32ptr = ctx.ptr_type(AddressSpace::default());
    let i8ptr = ctx.ptr_type(AddressSpace::default());
    let voidt = ctx.void_type();

    // llvm.fma.f32 — the same true FMA the osc~ kernel uses (SLICE0-OSC-NOTES §2).
    let fma_ty = f32t.fn_type(&[f32t.into(), f32t.into(), f32t.into()], false);
    let fma_fn = module.add_function("llvm.fma.f32", fma_ty, None);

    // The init-side function. Render ABI: `void pdlang_render(float* out,
    // double sr, i32 blockSize, i32 numBlocks)` — init AND the block loop in one
    // call (byte-identical to every prior cycle). Ctx ABI (cycle 24, D48):
    // `void pdlang_init(void* ctx, double sr)` — the SAME init instruction
    // sequence, but every state cell lives in the host-owned `ctx` and the
    // k-rate constants are stored there for `pdlang_process` to load.
    let (func, sr, render_params, st) = match abi {
        StateAbi::Render => {
            let fn_ty = voidt.fn_type(
                &[f32ptr.into(), f64t.into(), i32t.into(), i32t.into()],
                false,
            );
            let func = module.add_function("pdlang_render", fn_ty, Some(Linkage::External));
            let entry = ctx.append_basic_block(func, "entry");
            builder.position_at_end(entry);
            let out = func.get_nth_param(0).unwrap().into_pointer_value();
            let sr = func.get_nth_param(1).unwrap().into_float_value();
            let bs = func.get_nth_param(2).unwrap().into_int_value();
            let nblk = func.get_nth_param(3).unwrap().into_int_value();
            (func, sr, Some((out, bs, nblk)), StateAlloc::new(None))
        }
        StateAbi::Ctx => {
            let fn_ty = voidt.fn_type(&[i8ptr.into(), f64t.into()], false);
            let func = module.add_function("pdlang_init", fn_ty, Some(Linkage::External));
            let entry = ctx.append_basic_block(func, "entry");
            builder.position_at_end(entry);
            let ctxp = func.get_nth_param(0).unwrap().into_pointer_value();
            ctxp.set_name("ctx");
            let sr = func.get_nth_param(1).unwrap().into_float_value();
            sr.set_name("sr");
            (func, sr, None, StateAlloc::new(Some(ctxp)))
        }
    };

    // --- phase increments: one per oscillator, in first-encounter order ------
    // (Computed up front, exactly as the hand-built osc~/dac~ builder does, so
    // the SSA naming sequence is identical for test-osc.pd → byte-identical IR.)
    let two32 = f64t.const_float(4294967296.0);
    let incs: Vec<IntValue> = oscs_order
        .iter()
        .map(|(_, freq)| freq_to_inc(&builder, f64t, i32t, sr, two32, *freq))
        .collect();

    // --- one phase accumulator (uint32) per oscillator -----------------------
    // The first two slots keep the historical names phase_l / phase_r so the
    // two-oscillator osc~/dac~ shape stays byte-identical; a third+ oscillator
    // (not reachable in the osc~/*~/dac~ scope today) would get phaseN.
    let phase_name = |i: usize| -> String {
        match i {
            0 => "phase_l".to_string(),
            1 => "phase_r".to_string(),
            n => format!("phase{}", n),
        }
    };
    let phase_ptrs: Vec<PointerValue> = (0..oscs_order.len())
        .map(|i| st.alloc(&builder, i32t.into(), &phase_name(i)))
        .collect();
    for p in &phase_ptrs {
        builder.build_store(*p, i32t.const_zero()).unwrap();
    }

    // Signal-rate phasor~ slots (cycle 35): one `f2sc = (float)(2^32 / sr)`
    // (`sPhasor_init`), emitted ONLY when such a slot exists.
    let mut sig_slots: Vec<usize> = srp
        .ctl
        .as_ref()
        .map(|c| {
            c.phasors
                .iter()
                .filter(|p| p.1 == PhasorMode::Signal)
                .filter_map(|p| oscs_order.iter().position(|(ni, _)| *ni == p.0))
                .collect()
        })
        .unwrap_or_default();
    // Cycle 42 (B38): a signal-frequency osc~'s inner `__phasor~f` shares the
    // same f2sc (`sPhasor_init`); appended, so cycle-35 slots are unchanged.
    for (i, (ni, _)) in oscs_order.iter().enumerate() {
        if osc_signal_driven(patch, *ni) && !sig_slots.contains(&i) {
            sig_slots.push(i);
        }
    }
    let f2sc = if sig_slots.is_empty() {
        None
    } else {
        let q = builder.build_float_div(two32, sr, "phs_2_32_sr").unwrap();
        Some(builder.build_float_trunc(q, f32t, "phs_f2sc").unwrap())
    };
    let oscs: Vec<OscInstance> = oscs_order
        .iter()
        .enumerate()
        .map(|(i, (node_index, _))| OscInstance {
            node_index: *node_index,
            phase_ptr: phase_ptrs[i],
            inc: incs[i],
            f2sc: if sig_slots.contains(&i) { f2sc } else { None },
        })
        .collect();
    // node_index is retained for provenance/debuggability of the instance table.
    debug_assert!(oscs.iter().all(|o| patch.node(o.node_index).is_some()));

    // --- lop~ / hip~ init (cycle 19 D43, cycle 20 D44): hvcc's loadbang control
    // chains, folded. Emitted ONLY when the patch has a lop~ or hip~ (so every
    // filter-free module, incl. test-osc.pd, is byte-identical; a lop~-only module
    // is byte-identical to cycle 19). The hip~ chain is in the Hip arm below. lop~
    // reproduces hvcc's f32 control math in its order (evidence §1):
    //   sr_f = (float) sr                          cSystem "samplerate"
    //   w    = (sr_f != 0) ? 6.28319f / sr_f : 0   cBinop DIVIDE (msg `6.28319 $1`)
    //   k    = fminf(fc * w, 1.0f)                 cBinop MULTIPLY, then MIN 1
    //   k    = fmaxf(k, 0.0f)                      cBinop MAX 0      (clip 0 1)
    //   b    = k - 1.0f                            cBinop SUBTRACT 1 -> sig~
    // computed once from the RUNTIME sample rate; one zeroed f32 `ym` per lop~.
    let lops: Vec<FilterInstance> = if lops_order.is_empty() {
        Vec::new()
    } else {
        // Shared prefix. With any lop~ present it is EXACTLY cycle 19's
        // (srf, wdiv, srnz, w — same names, same order), so lop~-only modules are
        // byte-identical; a hip~-only module emits just `sr_f` + the sr != 0 test
        // (hip~'s divide is per-instance: `(max(fc,1) * 6.28319f) / sr`).
        let any_lop = lops_order.iter().any(|(_, _, k)| *k == FilterKind::Lop);
        let zero = f32t.const_float(0.0);
        let one = f32t.const_float(1.0);
        // The cycle-28 user filters (rpole~/rzero~/rzero_rev~) need no prefix:
        // a module whose filters are ALL user filters emits none (`None`).
        let prefix = if !lops_order.iter().any(|(_, _, k)| k.is_composite()) {
            None
        } else if any_lop {
            let sr_f = builder.build_float_trunc(sr, f32t, "lop_srf").unwrap();
            let w_div = builder
                .build_float_div(f32t.const_float(HV_LOP_TWO_PI), sr_f, "lop_wdiv")
                .unwrap();
            let sr_nz = builder
                .build_float_compare(inkwell::FloatPredicate::UNE, sr_f, zero, "lop_srnz")
                .unwrap();
            let w = builder
                .build_select(sr_nz, w_div, zero, "lop_w")
                .unwrap()
                .into_float_value();
            Some((sr_f, sr_nz, Some(w)))
        } else if lops_order.iter().any(|(_, _, k)| *k == FilterKind::Hip) {
            let sr_f = builder.build_float_trunc(sr, f32t, "hip_srf").unwrap();
            let sr_nz = builder
                .build_float_compare(inkwell::FloatPredicate::UNE, sr_f, zero, "hip_srnz")
                .unwrap();
            Some((sr_f, sr_nz, None))
        } else {
            // bp~-only module (cycle 22): same `sr_f` + `sr != 0` prefix, own names.
            let sr_f = builder.build_float_trunc(sr, f32t, "bp_srf").unwrap();
            let sr_nz = builder
                .build_float_compare(inkwell::FloatPredicate::UNE, sr_f, zero, "bp_srnz")
                .unwrap();
            Some((sr_f, sr_nz, None))
        };
        let pre = || prefix.expect("composite prefix emitted when a lop~/hip~/bp~ exists");
        lops_order
            .iter()
            .enumerate()
            .map(|(i, (_, fc, kind))| match kind {
                FilterKind::Lop => {
                    let w = pre().2.expect("lop~ prefix emitted when any lop~ exists");
                    let kx = builder
                        .build_float_mul(f32t.const_float(*fc as f64), w, &format!("lop{}_kx", i))
                        .unwrap();
                    let kmin = build_fp_binop_intrinsic(
                        &module,
                        &builder,
                        f32t,
                        "llvm.minnum.f32",
                        kx,
                        one,
                        &format!("lop{}_kmin", i),
                    );
                    let k = build_fp_binop_intrinsic(
                        &module,
                        &builder,
                        f32t,
                        "llvm.maxnum.f32",
                        kmin,
                        zero,
                        &format!("lop{}_k", i),
                    );
                    let b = builder
                        .build_float_sub(k, one, &format!("lop{}_b", i))
                        .unwrap();
                    let ym_ptr = st.alloc(&builder, f32t.into(), &format!("lop{}_ym", i));
                    builder.build_store(ym_ptr, zero).unwrap();
                    FilterInstance {
                        kind: FilterKind::Lop,
                        ym_ptr,
                        k: Some(k),
                        b,
                        x1_ptr: None,
                        g: None,
                        bq: None,
                        vc: None,
                    }
                }
                FilterKind::Hip => {
                    let (sr_f, sr_nz, _) = pre();
                    // hvcc's hip~ loadbang chain (generated C, evidence §1), all f32:
                    //   fce = fmaxf(fc, 1.0f)                   cBinop_k MAX 1
                    //   wx  = fce * 6.28319f                    cBinop_k MULTIPLY
                    //   w   = (sr_f != 0) ? wx / sr_f : 0       cBinop DIVIDE (k = sr)
                    //   c0  = 1.0f - w                          msg `1 $1` -> SUBTRACT
                    //   c   = fmaxf(fminf(c0, 1.0f), 0.0f)      clip 0 1 (MIN, MAX)
                    //   g   = (c + 1.0f) * 0.5f                 t a a right (first)
                    //   b   = c * -1.0f                         t a a left -> sig~
                    let fce = build_fp_binop_intrinsic(
                        &module,
                        &builder,
                        f32t,
                        "llvm.maxnum.f32",
                        f32t.const_float(*fc as f64),
                        one,
                        &format!("hip{}_fce", i),
                    );
                    let wx = builder
                        .build_float_mul(
                            fce,
                            f32t.const_float(HV_LOP_TWO_PI),
                            &format!("hip{}_wx", i),
                        )
                        .unwrap();
                    let wdiv = builder
                        .build_float_div(wx, sr_f, &format!("hip{}_wdiv", i))
                        .unwrap();
                    let w = builder
                        .build_select(sr_nz, wdiv, zero, &format!("hip{}_w", i))
                        .unwrap()
                        .into_float_value();
                    let c0 = builder
                        .build_float_sub(one, w, &format!("hip{}_c0", i))
                        .unwrap();
                    let cmin = build_fp_binop_intrinsic(
                        &module,
                        &builder,
                        f32t,
                        "llvm.minnum.f32",
                        c0,
                        one,
                        &format!("hip{}_cmin", i),
                    );
                    let c = build_fp_binop_intrinsic(
                        &module,
                        &builder,
                        f32t,
                        "llvm.maxnum.f32",
                        cmin,
                        zero,
                        &format!("hip{}_c", i),
                    );
                    let c1 = builder
                        .build_float_add(c, one, &format!("hip{}_c1", i))
                        .unwrap();
                    let g = builder
                        .build_float_mul(c1, f32t.const_float(0.5), &format!("hip{}_g", i))
                        .unwrap();
                    let b = builder
                        .build_float_mul(c, f32t.const_float(-1.0), &format!("hip{}_b", i))
                        .unwrap();
                    let ym_ptr = st.alloc(&builder, f32t.into(), &format!("hip{}_ym", i));
                    builder.build_store(ym_ptr, zero).unwrap();
                    let x1_ptr = st.alloc(&builder, f32t.into(), &format!("hip{}_x1", i));
                    builder.build_store(x1_ptr, zero).unwrap();
                    FilterInstance {
                        kind: FilterKind::Hip,
                        ym_ptr,
                        k: None,
                        b,
                        x1_ptr: Some(x1_ptr),
                        g: Some(g),
                        bq: None,
                        vc: None,
                    }
                }
                FilterKind::Bp => {
                    let (sr_f, sr_nz, _) = pre();
                    // hvcc's bp~ loadbang chain (bp_coeffs_ir, evidence section 1),
                    // then four zeroed f32 cells (sBiquad_k_init), allocated here
                    // with every other filter state (centralised, PLAN R13).
                    let node = patch
                        .node(lops_order[i].0)
                        .expect("bp~ slot node exists (interned by resolve_signal)");
                    let (fc_n, q) = bp_args(node).expect("bp~ args validated by resolve_signal");
                    debug_assert_eq!(fc_n.to_bits(), fc.to_bits());
                    let (b0, a1, a2) =
                        bp_coeffs_ir(&module, &builder, f32t, sr_f, sr_nz, *fc, q, i);
                    let cell = |s: &str| {
                        let p = st.alloc(&builder, f32t.into(), &format!("bp{}_{}", i, s));
                        builder.build_store(p, zero).unwrap();
                        p
                    };
                    let xm1 = cell("xm1");
                    let xm2 = cell("xm2");
                    let ym1 = cell("ym1");
                    let ym2 = cell("ym2");
                    FilterInstance {
                        kind: FilterKind::Bp,
                        ym_ptr: ym1,
                        k: None,
                        b: a1,
                        x1_ptr: None,
                        g: None,
                        bq: Some(BiquadState {
                            xm1,
                            xm2,
                            ym1,
                            ym2,
                            b0,
                            b1: zero,
                            b2: zero,
                            a1,
                            a2,
                        }),
                        vc: None,
                    }
                }
                FilterKind::RPoleSig | FilterKind::RZeroSig | FilterKind::RZeroRevSig => {
                    // Cycle 28 user filters: ONE zeroed f32 cell (`sRPole_init`
                    // `ym = 0.0f` / `sDel1_init` `x = 0.0f`), no init constants
                    // (the coefficient is a per-sample signal). `b` is unused.
                    let nm = match kind {
                        FilterKind::RPoleSig => format!("rpole{}_ym", i),
                        _ => format!("rzero{}_x1", i),
                    };
                    let ym_ptr = st.alloc(&builder, f32t.into(), &nm);
                    builder.build_store(ym_ptr, zero).unwrap();
                    FilterInstance {
                        kind: *kind,
                        ym_ptr,
                        k: None,
                        b: zero,
                        x1_ptr: None,
                        g: None,
                        bq: None,
                        vc: None,
                    }
                }
                FilterKind::BiquadArgs => {
                    // biquad~ (cycle 31): sBiquad_k_init with the creation-arg
                    // coefficients + the folded loadbang a1/a2 (`biquad_args`):
                    // compile-time f32 constants (no sr dependence, no init code),
                    // then four zeroed cells, centralised here (R13).
                    let node = patch
                        .node(lops_order[i].0)
                        .expect("biquad~ slot node exists (interned by resolve_signal)");
                    let (b0, b1, b2, a1, a2) =
                        biquad_args(node).expect("biquad~ args validated by resolve_signal");
                    let k = |v: f32| f32t.const_float(v as f64);
                    let cell = |s: &str| {
                        let p = st.alloc(&builder, f32t.into(), &format!("biquad{}_{}", i, s));
                        builder.build_store(p, zero).unwrap();
                        p
                    };
                    let xm1 = cell("xm1");
                    let xm2 = cell("xm2");
                    let ym1 = cell("ym1");
                    let ym2 = cell("ym2");
                    FilterInstance {
                        kind: FilterKind::BiquadArgs,
                        ym_ptr: ym1,
                        k: None,
                        b: k(a1),
                        x1_ptr: None,
                        g: None,
                        bq: Some(BiquadState {
                            xm1,
                            xm2,
                            ym1,
                            ym2,
                            b0: k(b0),
                            b1: k(b1),
                            b2: k(b2),
                            a1: k(a1),
                            a2: k(a2),
                        }),
                        vc: None,
                    }
                }
                FilterKind::CPole | FilterKind::CZero | FilterKind::CZeroRev => {
                    // cpole~: `sCPole_init` ymr = ymi = 0.0f; czero~ / czero_rev~:
                    // two `sDel1_init` x = 0.0f (of a, then of b). No constants.
                    let (n0, n1) = match kind {
                        FilterKind::CPole => ("ymr", "ymi"),
                        _ => ("xa", "xb"),
                    };
                    let p = match kind {
                        FilterKind::CPole => "cpole",
                        FilterKind::CZero => "czero",
                        _ => "czrev",
                    };
                    let c0 = st.alloc(&builder, f32t.into(), &format!("{}{}_{}", p, i, n0));
                    builder.build_store(c0, zero).unwrap();
                    let c1 = st.alloc(&builder, f32t.into(), &format!("{}{}_{}", p, i, n1));
                    builder.build_store(c1, zero).unwrap();
                    FilterInstance {
                        kind: *kind,
                        ym_ptr: c0,
                        k: None,
                        b: zero,
                        x1_ptr: Some(c1),
                        g: None,
                        bq: None,
                        vc: None,
                    }
                }
                FilterKind::Vcf => {
                    // Cycle 69 (w1-fm5): vcf~ (quotes fm5-cycle69 [V1]). Its own sr prefix (no other filter's
                    // IR moves): kw = (sr_f != 0) ? 6.28319f / sr_f : 0 (the loadbang `/` of msg `6.28319 $1`
                    // <- samplerate~, cBinop DIVIDE [V10]); the q chain's three values are compile-time
                    // constants (`control::vcf_q_values`); then `sCPole_init` ymr = ymi = 0.0f.
                    let sr_f = builder
                        .build_float_trunc(sr, f32t, &format!("vcf{}_srf", i))
                        .unwrap();
                    let wdiv = builder
                        .build_float_div(
                            f32t.const_float(arg_f32(HV_LOP_TWO_PI) as f64),
                            sr_f,
                            &format!("vcf{}_wdiv", i),
                        )
                        .unwrap();
                    let nz = builder
                        .build_float_compare(
                            inkwell::FloatPredicate::UNE,
                            sr_f,
                            zero,
                            &format!("vcf{}_srnz", i),
                        )
                        .unwrap();
                    let kw = builder
                        .build_select(nz, wdiv, zero, &format!("vcf{}_kw", i))
                        .unwrap()
                        .into_float_value();
                    let qv = crate::control::vcf_q_values(*fc);
                    let c0 = st.alloc(&builder, f32t.into(), &format!("vcf{}_ymr", i));
                    builder.build_store(c0, zero).unwrap();
                    let c1 = st.alloc(&builder, f32t.into(), &format!("vcf{}_ymi", i));
                    builder.build_store(c1, zero).unwrap();
                    FilterInstance {
                        kind: FilterKind::Vcf,
                        ym_ptr: c0,
                        k: Some(kw),
                        b: zero,
                        x1_ptr: Some(c1),
                        g: None,
                        bq: None,
                        vc: Some([
                            f32t.const_float(qv[0] as f64),
                            f32t.const_float(qv[1] as f64),
                            f32t.const_float(qv[2] as f64),
                        ]),
                    }
                }
                FilterKind::Samphold => {
                    // samphold~ (cycle 38): `sDel1_init` x = 0.0f (the control's
                    // delay) then `sSamphold_init` s = 0.0f. No constants.
                    let c0 = st.alloc(&builder, f32t.into(), &format!("samphold{}_x1", i));
                    builder.build_store(c0, zero).unwrap();
                    let c1 = st.alloc(&builder, f32t.into(), &format!("samphold{}_s", i));
                    builder.build_store(c1, zero).unwrap();
                    FilterInstance {
                        kind: FilterKind::Samphold,
                        ym_ptr: c0,
                        k: None,
                        b: zero,
                        x1_ptr: Some(c1),
                        g: None,
                        bq: None,
                        vc: None,
                    }
                }
            })
            .collect()
    };

    // --- noise~ state (cycle 21, D45): one i32 slot per noise~, allocated here
    // with the other state slots (PLAN R13: centralised), initialised to the
    // folded loadbang `random` value. Emitted ONLY when the patch has a noise~, so
    // every noise-free module is byte-identical to before.
    let noises: Vec<PointerValue> = noise_inits
        .iter()
        .enumerate()
        .map(|(i, init)| {
            let p = st.alloc(&builder, i32t.into(), &format!("noise{}_x", i));
            builder
                .build_store(p, i32t.const_int(*init as u32 as u64, false))
                .unwrap();
            p
        })
        .collect();

    // One f32 slot per delayed s~/r~ var (cycle 23, D47), zero-initialised like
    // hvcc's `sVarf_init(.., 0.0f, 0.0f, false)`; allocated here with the other
    // per-object state (centralised, R13). Empty for every patch without a
    // delayed r~, so no prior IR changes.
    let var_ptrs: Vec<PointerValue> = (0..var_sends.len())
        .map(|i| {
            let p = st.alloc(&builder, f32t.into(), &format!("srvar{}", i));
            builder.build_store(p, f32t.const_float(0.0)).unwrap();
            p
        })
        .collect();

    // --- delay lines (cycle 32, R25 / D62; docs/DESIGN-delay.md §1, §4) -------
    // Emitted ONLY when a delread~ is reached, so every other module is
    // byte-identical. hvcc's loadbang chain, in float32 exactly as it runs:
    //   srf  = (float) sr                        cSystem "samplerate"
    //   sr1k = srf / 1000.0f                     cBinop_k DIVIDE (k != 0)
    //   delwrite~:  n = sr1k * wms; size = (int) ceilf(n)     `resize $1`
    //   delread~:   D = fmaxf(sr1k * rms, 1.0f)  `max @HV_N_SIMD` (HV_N_SIMD = 1)
    //               h = (u32) |0 - D| = trunc(D); r0 = size - h   __tabread~f float
    // plus two guards that are the identity for every sr <= max_sr (capacity is
    // monotone in sr): size is clamped to [1, cap] and h to [1, size], so an
    // `sr > max_sr` (or a non-finite / non-positive sr) can never index outside
    // the buffer (docs/STATE-ABI.md). Heads: w = 0 per table, r = r0 per reader;
    // the buffer (cap + 1 words: hvcc's `size + HV_N_SIMD` mirror slot, never
    // read by a fixed-delay read) is zeroed. Render ABI: the buffer is an
    // internal zero-initialised global (NOT a stack array: up to cap*4 bytes,
    // R23), re-zeroed at every call; ctx ABI: a ctx slot of cap + 1 words.
    let mut del_rt = DelayRt::default();
    if !del_tables.is_empty() {
        let srf = builder.build_float_trunc(sr, f32t, "del_srf").unwrap();
        let sr1k = builder
            .build_float_div(srf, f32t.const_float(1000.0), "del_sr1k")
            .unwrap();
        let one = f32t.const_float(1.0);
        let mut sizes: Vec<(IntValue, FloatValue)> = Vec::new();
        for (ti, t) in del_tables.iter().enumerate() {
            let tb = &dp.tables[*t];
            if let Some(n) = tb.bare {
                // Bare vd~ table (cycle 33): `hTable_init(n)`, size n (HV_N_SIMD = 1).
                sizes.push((i32t.const_int(n as u64, false), f32t.const_float(n as f64)));
                continue;
            }
            let n = builder
                .build_float_mul(
                    sr1k,
                    f32t.const_float(tb.wms as f64),
                    &format!("del{}_n", ti),
                )
                .unwrap();
            let c = unary_f32(&module, &builder, f32t, "llvm.ceil.f32", n);
            let ge1 = builder
                .build_float_compare(
                    inkwell::FloatPredicate::OGE,
                    c,
                    one,
                    &format!("del{}_ge1", ti),
                )
                .unwrap();
            let c1 = builder
                .build_select(ge1, c, one, &format!("del{}_c1", ti))
                .unwrap()
                .into_float_value();
            let capf = f32t.const_float(del_caps[ti] as f64);
            let lecap = builder
                .build_float_compare(
                    inkwell::FloatPredicate::OLE,
                    c1,
                    capf,
                    &format!("del{}_lecap", ti),
                )
                .unwrap();
            let c2 = builder
                .build_select(lecap, c1, capf, &format!("del{}_sizef", ti))
                .unwrap()
                .into_float_value();
            let size = builder
                .build_float_to_unsigned_int(c2, i32t, &format!("del{}_size", ti))
                .unwrap();
            sizes.push((size, c2));
        }
        let mut r0s: Vec<IntValue> = Vec::new();
        for (k, ri) in del_used.iter().enumerate() {
            let rd = &dp.readers[*ri];
            let ti = del_tables
                .iter()
                .position(|t| *t == rd.table)
                .expect("table used");
            let (size, sizef) = sizes[ti];
            let d0 = builder
                .build_float_mul(
                    sr1k,
                    f32t.const_float(rd.rms as f64),
                    &format!("delr{}_d0", k),
                )
                .unwrap();
            let d = build_fp_binop_intrinsic(
                &module,
                &builder,
                f32t,
                "llvm.maxnum.f32",
                d0,
                one,
                &format!("delr{}_d", k),
            );
            let le = builder
                .build_float_compare(
                    inkwell::FloatPredicate::OLE,
                    d,
                    sizef,
                    &format!("delr{}_le", k),
                )
                .unwrap();
            let dc = builder
                .build_select(le, d, sizef, &format!("delr{}_dc", k))
                .unwrap()
                .into_float_value();
            let h = builder
                .build_float_to_unsigned_int(dc, i32t, &format!("delr{}_h", k))
                .unwrap();
            r0s.push(
                builder
                    .build_int_sub(size, h, &format!("delr{}_r0", k))
                    .unwrap(),
            );
        }
        // Heads (state cells, centralised in the one allocator, R13).
        let w_ptrs: Vec<PointerValue> = (0..del_tables.len())
            .map(|ti| {
                let p = st.alloc(&builder, i32t.into(), &format!("del{}_w", ti));
                builder.build_store(p, i32t.const_zero()).unwrap();
                p
            })
            .collect();
        for (k, ri) in del_used.iter().enumerate() {
            let rd = &dp.readers[*ri];
            let ti = del_tables
                .iter()
                .position(|t| *t == rd.table)
                .expect("table used");
            let p = st.alloc(&builder, i32t.into(), &format!("delr{}_r", k));
            builder.build_store(p, r0s[k]).unwrap();
            del_rt.readers.push((p, ti, rd.read_first, rd.node));
        }
        // Buffers: cap + 1 words each, zeroed.
        for (ti, cap) in del_caps.iter().enumerate() {
            let words = *cap as usize + 1;
            let buf = match st.ctxp {
                None => {
                    let aty = f32t.array_type(words as u32);
                    let g = module.add_global(aty, None, &format!("pdlang_del{}_buf", ti));
                    g.set_linkage(Linkage::Internal);
                    g.set_initializer(&aty.const_zero());
                    g.set_alignment(16);
                    g.as_pointer_value()
                }
                Some(c) => {
                    st.alloc_words(&builder, c, f32t.into(), &format!("del{}_buf", ti), words)
                }
            };
            builder
                .build_memset(
                    buf,
                    4,
                    ctx.i8_type().const_zero(),
                    i32t.const_int(words as u64 * CTX_SLOT_BYTES, false),
                )
                .unwrap();
            del_rt.tables.push((w_ptrs[ti], buf, sizes[ti].0));
        }
        // vd~ (cycle 33, B14): per table a vd~ reads, hvcc's remote table head
        // (`HvTable.head`, 0 at `hTable_init`, set to `w + 1` by every
        // `__hv_tabwrite_f`) and the k-rate constants of `vd~.pd`'s loadbang
        // chain (priority -1, so after delwrite~'s `resize`):
        //   SZ   = (float) size        `table del-$1 size` -> `system`
        //   SZm1 = SZ - 1.0f           `- 1` (cBinop_k SUBTRACT)
        //   s1k  = (float) sr / 1000.0f `samplerate~` -> `/ 1000` (== del_sr1k)
        // Emitted ONLY when a vd~ is reached: every other module is unchanged.
        if !vd_used.is_empty() {
            del_rt.s1k = Some(sr1k);
            for (ti, t) in del_tables.iter().enumerate() {
                let has_vd = vd_used.iter().any(|vi| dp.vds[*vi].table == *t);
                if !has_vd {
                    del_rt.vt.push(None);
                    continue;
                }
                let th = st.alloc(&builder, i32t.into(), &format!("del{}_th", ti));
                builder.build_store(th, i32t.const_zero()).unwrap();
                let szf = builder
                    .build_unsigned_int_to_float(sizes[ti].0, f32t, &format!("del{}_szf", ti))
                    .unwrap();
                let szm1 = builder
                    .build_float_sub(szf, one, &format!("del{}_szm1", ti))
                    .unwrap();
                del_rt.vt.push(Some((th, szf, szm1)));
            }
            for vi in vd_used.iter() {
                let t = dp.vds[*vi].table;
                del_rt.vds.push(
                    del_tables
                        .iter()
                        .position(|x| *x == t)
                        .expect("vd~ table used"),
                );
            }
        }
        del_rt.inputs = del_inputs;
        del_rt.plan_tables = del_tables.clone();
    }

    // --- the static loadbang event schedule (cycle 35, R26) -------------------
    // Emitted ONLY for a patch with control, so every other module is unchanged.
    let mut ctl_rt: Option<CtlRt> = srp
        .ctl
        .as_ref()
        .map(|cp| build_ctl_rt(&module, &builder, &st, sr, two32, &oscs_order, &oscs, cp));
    // Cycle 63 (B70): a queue-driven bp~'s coefficient cells start at the loadbang chain's values (the
    // constant bp~'s own init, bp_coeffs_ir); a queue-driven line~'s four cells are zero (sLine_init).
    if let (Some(cl), Some(cp)) = (ctl_rt.as_mut(), srp.ctl.as_ref()) {
        if let (Some(qr), Some(q)) = (cl.queue.as_mut(), cp.queue.as_ref()) {
            for (node, c) in &q.bp_cells {
                let w = qr.cells_off + *c as usize;
                if let Some(s) = lops_order.iter().position(|(ni, _, _)| ni == node) {
                    if let Some(bq) = lops[s].bq.as_ref() {
                        for (j, v) in [bq.b0, bq.a1, bq.a2].iter().enumerate() {
                            builder
                                .build_store(qwc(&builder, qr.base, w + j, "q.bpc"), *v)
                                .unwrap();
                        }
                        qr.bp_words.push((*node, w));
                    }
                }
            }
            for (node, c) in &q.line_cells {
                qr.line_words.push((*node, qr.cells_off + *c as usize));
            }
            // Cycle 68 (w1-fm4, Rule D): a queue-driven lop~ / hip~'s gain / b cells start at the loadbang
            // chain's values (the constant filter's own init IR above, so the arithmetic is identical).
            for (node, c) in &q.lop_cells {
                let w = qr.cells_off + *c as usize;
                if let Some(s) = lops_order.iter().position(|(ni, _, _)| ni == node) {
                    let gain = match lops[s].kind {
                        FilterKind::Lop => lops[s].k,
                        FilterKind::Hip => lops[s].g,
                        _ => None,
                    };
                    if let Some(gain) = gain {
                        builder
                            .build_store(qwc(&builder, qr.base, w, "q.lopg"), gain)
                            .unwrap();
                        builder
                            .build_store(qwc(&builder, qr.base, w + 1, "q.lopb"), lops[s].b)
                            .unwrap();
                        qr.lop_words.push((s, w));
                    }
                }
            }
            // Cycle 69 (w1-fm5): a queue-driven vcf~'s q cells [qv, invq, amp, q]; their init values are the creation
            // q's folded chain (compile-time, in `QueuePlan::cells`), so only the words are registered here.
            for (node, c) in &q.vcf_cells {
                if let Some(s) = lops_order.iter().position(|(ni, _, _)| ni == node) {
                    qr.vcf_words.push((s, qr.cells_off + *c as usize));
                }
            }
        }
    }

    // --- control tables (cycle 50, B19 step 13): hvcc's `HvTable` buffers in the ctx --------
    // Ctx ABI only, AFTER every other slot (no existing offset moves) and only for a patch that
    // declares a table: per table with at least one element (declaration order: `#X array`
    // records, then `table` objects) one slot of `len` f32 words, written by `pdlang_init` with
    // hvcc's CONSTRUCTION contents (`hTable_initWithData`: the `#A` values as C literals, the
    // rest 0; `hTable_init`: zeros). Every read / write reachable from the static or timed
    // schedule is folded at compile time on a copy (docs/DESIGN-control-runtime.md section 18),
    // so nothing at run time reads or writes these words yet (docs/STATE-ABI.md 4s).
    if let (Some(c), true) = (st.ctxp, crate::control::uses_control_tables(patch)) {
        // A `table del-<name>` the delay-line plan owns (cycle 33: a bare vd~ table, hvcc's
        // verbatim test-vd.pd) keeps its delay-line storage only (no second copy, no IR change).
        let delay_owned = |nm: &str| {
            srp.delay
                .tables
                .iter()
                .any(|t| nm == t.name || nm == format!("del-{}", t.name))
        };
        for (ti, d) in crate::control::table_defs(patch)?.iter().enumerate() {
            let words = d.len as usize;
            if words == 0 || delay_owned(&d.name) {
                continue;
            }
            let buf = st.alloc_words(&builder, c, f32t.into(), &format!("tab{}_buf", ti), words);
            let bytes = i32t.const_int(words as u64 * CTX_SLOT_BYTES, false);
            if d.init.iter().all(|v| v.to_bits() == 0) {
                builder
                    .build_memset(buf, 4, ctx.i8_type().const_zero(), bytes)
                    .unwrap();
            } else {
                let vals: Vec<FloatValue> =
                    d.init.iter().map(|v| f32t.const_float(*v as f64)).collect();
                let aty = f32t.array_type(words as u32);
                let g = module.add_global(aty, None, &format!("pdlang_tab{}_init", ti));
                g.set_linkage(Linkage::Private);
                g.set_constant(true);
                g.set_initializer(&f32t.const_array(&vals));
                g.set_alignment(4);
                builder
                    .build_memcpy(buf, 4, g.as_pointer_value(), 4, bytes)
                    .map_err(|e| format!("control table init: {}", e))?;
            }
        }
    }

    let (out, bs, nblk) = match render_params {
        Some(p) => p,
        None => {
            // Ctx ABI: finish pdlang_init, then emit pdlang_process + ctx_size.
            emit_ctx_process(
                ctx,
                &module,
                &builder,
                &st,
                fma_fn,
                &oscs,
                &lops,
                &noises,
                &var_ptrs,
                &del_rt,
                ctl_rt.as_ref(),
                max_sr,
                &SampleGraph {
                    srp: &srp,
                    var_sends: &var_sends,
                    var_inputs: &var_inputs,
                    sig_l: &sig_l,
                    sig_r: &sig_r,
                    sig_snap: &sig_snap,
                    sig_thr: &sig_thr,
                    sig_env: &sig_env,
                    sig_qsnap: &sig_qsnap,
                    qsnap_order: &qsnap_order,
                },
            );
            return Ok(module);
        }
    };

    let bs64 = builder.build_int_z_extend(bs, i64t, "bs64").unwrap();
    let nblk64 = builder.build_int_z_extend(nblk, i64t, "nblk64").unwrap();
    let two_bs = builder
        .build_int_mul(bs64, i64t.const_int(2, false), "two_bs")
        .unwrap();

    // for (b=0; b<nblk; ++b)
    let bcheck = ctx.append_basic_block(func, "b.check");
    let bbody = ctx.append_basic_block(func, "b.body");
    let binc = ctx.append_basic_block(func, "b.inc");
    let bend = ctx.append_basic_block(func, "b.end");
    let b_slot = entry_alloca(&builder, i64t, "b");
    builder.build_store(b_slot, i64t.const_zero()).unwrap();
    builder.build_unconditional_branch(bcheck).unwrap();

    builder.position_at_end(bcheck);
    let b_cur = builder
        .build_load(i64t, b_slot, "b.cur")
        .unwrap()
        .into_int_value();
    let b_lt = builder
        .build_int_compare(IntPredicate::ULT, b_cur, nblk64, "b.lt")
        .unwrap();
    builder.build_conditional_branch(b_lt, bbody, bend).unwrap();

    builder.position_at_end(bbody);
    let block_base = builder.build_int_mul(b_cur, two_bs, "block_base").unwrap();

    // inner: for (i=0; i<bs; ++i) — the per-sample body, shared with the ctx
    // ABI's pdlang_process (cycle 24). Leaves the builder at `i.end`.
    emit_block_loop(
        ctx,
        &module,
        &builder,
        func,
        fma_fn,
        &oscs,
        &lops,
        &noises,
        &var_ptrs,
        &del_rt,
        ctl_rt.as_ref(),
        &SampleGraph {
            srp: &srp,
            var_sends: &var_sends,
            var_inputs: &var_inputs,
            sig_l: &sig_l,
            sig_r: &sig_r,
            sig_snap: &sig_snap,
            sig_thr: &sig_thr,
            sig_env: &sig_env,
            sig_qsnap: &sig_qsnap,
            qsnap_order: &qsnap_order,
        },
        out,
        block_base,
        bs64,
        None,
    );
    builder.build_unconditional_branch(binc).unwrap();

    builder.position_at_end(binc);
    let b_next = builder
        .build_int_add(b_cur, i64t.const_int(1, false), "b.next")
        .unwrap();
    builder.build_store(b_slot, b_next).unwrap();
    builder.build_unconditional_branch(bcheck).unwrap();

    builder.position_at_end(bend);
    builder.build_return(None).unwrap();

    Ok(module)
}

/// Which state ABI a graph module is emitted for (cycle 24, Plan D48 / R13).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum StateAbi {
    /// `pdlang_render(out, sr, bs, nblk)`: every state cell is an entry-block
    /// `alloca`, all blocks rendered in ONE call (the oracle path, unchanged).
    Render,
    /// `pdlang_ctx_size` / `pdlang_init(ctx, sr)` / `pdlang_process(ctx, out, n)`:
    /// every state cell and every k-rate init constant lives in the host-owned
    /// `ctx`; one `pdlang_process` call renders one block. See docs/STATE-ABI.md.
    Ctx,
}

/// Bytes per ctx slot. Every state cell / k-rate constant pdlang emits today is
/// an f32 or i32 (osc~/phasor~ phase + inc, filter cells + coefficients, noise~
/// LCG, s~/r~ var), so the layout is a flat array of 4-byte slots.
const CTX_SLOT_BYTES: u64 = 4;
/// Host allocation alignment (and size granularity) of the ctx (STATE-ABI.md).
const CTX_ALIGN: u64 = 16;

/// The ONE state allocator (PLAN R13): every per-object state cell is created
/// through `alloc`, so the render ABI gets the historical entry-block `alloca`
/// (same type, same name => byte-identical IR) and the ctx ABI gets a slot in
/// the host-owned context at the next 4-byte offset.
struct StateAlloc<'ctx> {
    /// `Some(ctx)` (the `i8*` param of the current function) in the ctx ABI.
    ctxp: Option<PointerValue<'ctx>>,
    /// Ctx ABI only: (type, name, pointer-in-pdlang_init, first word, words) per
    /// slot, in slot order. Every cell is one 4-byte word except a delay table
    /// buffer (cycle 32), one slot of `capacity + 1` words.
    #[allow(clippy::type_complexity)]
    slots: std::cell::RefCell<
        Vec<(
            BasicTypeEnum<'ctx>,
            String,
            PointerValue<'ctx>,
            usize,
            usize,
        )>,
    >,
}

impl<'ctx> StateAlloc<'ctx> {
    fn new(ctxp: Option<PointerValue<'ctx>>) -> Self {
        StateAlloc {
            ctxp,
            slots: std::cell::RefCell::new(Vec::new()),
        }
    }

    /// A pointer to one fresh 4-byte state cell of type `ty` (f32 or i32).
    fn alloc(
        &self,
        builder: &Builder<'ctx>,
        ty: BasicTypeEnum<'ctx>,
        name: &str,
    ) -> PointerValue<'ctx> {
        match self.ctxp {
            None => entry_alloca(builder, ty, name),
            Some(c) => self.alloc_words(builder, c, ty, name, 1),
        }
    }

    /// Ctx ABI: one slot of `words` consecutive 4-byte words at the next offset.
    fn alloc_words(
        &self,
        builder: &Builder<'ctx>,
        c: PointerValue<'ctx>,
        ty: BasicTypeEnum<'ctx>,
        name: &str,
        words: usize,
    ) -> PointerValue<'ctx> {
        let off = self.words();
        let p = ctx_slot_ptr(builder, c, off, name);
        self.slots
            .borrow_mut()
            .push((ty, name.to_string(), p, off, words));
        p
    }

    /// A pointer to `n` consecutive 4-byte cells of type `ty` (cycle 35: the
    /// control schedule's `sts` / `ord` tables): an entry-block `[n x ty]`
    /// alloca in the render ABI, one `n`-word slot in the ctx ABI.
    fn alloc_array(
        &self,
        builder: &Builder<'ctx>,
        ty: inkwell::types::IntType<'ctx>,
        name: &str,
        n: usize,
    ) -> PointerValue<'ctx> {
        match self.ctxp {
            None => entry_alloca(builder, ty.array_type(n as u32), name),
            Some(c) => self.alloc_words(builder, c, ty.into(), name, n),
        }
    }

    /// Ctx ABI: 4-byte words allocated so far.
    fn words(&self) -> usize {
        self.slots.borrow().iter().map(|s| s.4).sum()
    }

    /// Ctx ABI: the slot index of a pointer this allocator returned in pdlang_init.
    fn index_of(&self, p: PointerValue<'ctx>) -> usize {
        self.slots
            .borrow()
            .iter()
            .position(|(_, _, q, _, _)| *q == p)
            .expect("pointer was allocated by this StateAlloc")
    }

    /// Ctx ABI: bytes the host must allocate (whole 16-byte units, at least one).
    fn ctx_size(&self) -> u64 {
        let raw = self.words() as u64 * CTX_SLOT_BYTES;
        raw.div_ceil(CTX_ALIGN).max(1) * CTX_ALIGN
    }
}

/// `ctx + idx * 4` (an i8 GEP) — slot `idx` of the ctx. Pointers are opaque
/// (LLVM >= 15), so the slot's element type lives on each load/store, not here.
fn ctx_slot_ptr<'ctx>(
    builder: &Builder<'ctx>,
    ctxp: PointerValue<'ctx>,
    idx: usize,
    name: &str,
) -> PointerValue<'ctx> {
    let llctx = ctxp.get_type().get_context();
    let off = llctx
        .i32_type()
        .const_int(idx as u64 * CTX_SLOT_BYTES, false);
    // SAFETY: `off` is within the host-allocated ctx (pdlang_ctx_size covers it).
    unsafe { builder.build_in_bounds_gep(llctx.i8_type(), ctxp, &[off], name) }.unwrap()
}

/// Delay-line handles for the per-sample body (cycle 32). Empty for every patch
/// without a reached `delread~`.
#[derive(Default)]
struct DelayRt<'ctx> {
    /// Per used table (first-use order): (write head `w`, buffer base, `size`).
    tables: Vec<(PointerValue<'ctx>, PointerValue<'ctx>, IntValue<'ctx>)>,
    /// Per used reader (first-encounter order): (read head `r`, table index,
    /// read-before-write, delread~ node index).
    readers: Vec<(PointerValue<'ctx>, usize, bool, usize)>,
    /// Per used table: the resolved signal feeding its `delwrite~` (`None` for
    /// a bare vd~ table, cycle 33: never written).
    inputs: Vec<Option<Signal>>,
    /// vd~ (cycle 33). Per used table (empty without vd~): `Some((table head
    /// cell, SZ, SZ - 1))` when a vd~ reads the table.
    #[allow(clippy::type_complexity)]
    vt: Vec<Option<(PointerValue<'ctx>, FloatValue<'ctx>, FloatValue<'ctx>)>>,
    /// `(float) sr / 1000.0f` for vd~ (`None` without vd~).
    s1k: Option<FloatValue<'ctx>>,
    /// Per used vd~ (first-encounter order): its table index.
    vds: Vec<usize>,
    /// Cycle 66: per used table (the index `tables` uses), its index in `DelayPlan::tables`
    /// (read only by the hvcc-order emission, `DelayPlan::hv_seq`).
    plan_tables: Vec<usize>,
}

/// What one `vd~` needs in the per-sample body (cycle 33): its table's buffer,
/// remote head cell and k-rate constants.
#[derive(Clone, Copy)]
struct VdInst<'ctx> {
    buf: PointerValue<'ctx>,
    th: PointerValue<'ctx>,
    sz: FloatValue<'ctx>,
    szm1: FloatValue<'ctx>,
    s1k: FloatValue<'ctx>,
}

impl<'ctx> DelayRt<'ctx> {
    /// The per-vd~ handles, in `Signal::VdRead` index order.
    fn vd_insts(&self) -> Vec<VdInst<'ctx>> {
        self.vds
            .iter()
            .map(|ti| {
                let (th, sz, szm1) = self.vt[*ti].expect("vd~ table has vd state");
                VdInst {
                    buf: self.tables[*ti].1,
                    th,
                    sz,
                    szm1,
                    s1k: self.s1k.expect("vd~ s1k"),
                }
            })
            .collect()
    }
}

/// One control-schedule state update, resolved to cells (cycle 35, R26; see
/// `crate::control::CtlOp` for hvcc's semantics). `k` indexes `CtlRt::k`, the
/// sr-dependent i32 constants computed once by init.
#[derive(Clone, Copy, Debug)]
enum RtOp<'ctx> {
    Ramp {
        line: usize,
        v: f32,
        k: usize,
    },
    Jump {
        line: usize,
        v: f32,
    },
    Stop {
        line: usize,
    },
    Freq {
        kph: usize,
        k: usize,
    },
    Phase {
        slot: usize,
        u: u32,
    },
    /// Cycle 36: a message-driven osc~'s increment (`kosc` index).
    OscFreq {
        kosc: usize,
        k: usize,
    },
    /// Cycle 36: a message-driven sig~'s value (`sigs` index).
    Sig {
        sig: usize,
        v: f32,
    },
    /// Cycle 39: `pdlang_host_print(ctx, label, ts, atoms, n)` (docs/STATE-ABI.md).
    Print {
        f: FunctionValue<'ctx>,
        ctxp: PointerValue<'ctx>,
        label: PointerValue<'ctx>,
        atoms: PointerValue<'ctx>,
        n: u32,
    },
}

/// The static loadbang event schedule at run time (cycle 35, R26;
/// docs/DESIGN-control.md section 4, docs/STATE-ABI.md). `None` for every patch
/// without control (byte-identical IR).
struct CtlRt<'ctx> {
    /// Absolute sample counter (u32, wraps like hvcc's timestamps).
    now: PointerValue<'ctx>,
    /// Next undelivered dispatch rank.
    ev: PointerValue<'ctx>,
    /// Per rank: the dispatch timestamp (`[ndisp x i32]`).
    sts: PointerValue<'ctx>,
    /// Per rank: the dispatch index (`[ndisp x i32]`).
    ord: PointerValue<'ctx>,
    ndisp: usize,
    /// Per dispatch index: its updates in order.
    disp_ops: Vec<Vec<RtOp<'ctx>>>,
    /// Per `line~` (file order): (node, [n, x, m, t] cells).
    lines: Vec<(usize, [PointerValue<'ctx>; 4])>,
    /// Per message-driven `phasor~`: (node, phase slot, increment cell).
    kph: Vec<(usize, usize, PointerValue<'ctx>)>,
    /// Cycle 36: per message-driven `osc~`: (node, phase slot, increment cell).
    kosc: Vec<(usize, usize, PointerValue<'ctx>)>,
    /// Cycle 36: per message-driven `sig~`: (node, f32 value cell).
    sigs: Vec<(usize, PointerValue<'ctx>)>,
    /// The sr-dependent i32 constants (line~ ramp lengths, phasor~ increments).
    k: Vec<IntValue<'ctx>>,
    /// Cycle 45: the timed print-event table (docs/STATE-ABI.md 4m-4q); `None`
    /// on every static-schedule patch (unchanged IR).
    timed: Option<TimedRt<'ctx>>,
    /// Cycle 46: the run-time control queue (docs/STATE-ABI.md 4r); `None` on every
    /// patch without a queue plan (unchanged IR).
    queue: Option<QueueRt<'ctx>>,
}

/// Cycle 45: the init-computed print-event table of a timed plan
/// (control::TimedPlan), delivered by the per-sample loop when `now >= ts`.
#[derive(Clone)]
struct TimedRt<'ctx> {
    /// Next undelivered event (i32).
    next: PointerValue<'ctx>,
    /// Events in the chosen leaf (i32).
    n: PointerValue<'ctx>,
    /// `[cap x i32]` timestamps.
    ts: PointerValue<'ctx>,
    /// `[cap x i32]` template indices.
    tpl: PointerValue<'ctx>,
    /// `[cap * nf x f32]` timer values (only if some template has one).
    f: Option<PointerValue<'ctx>>,
    nf: usize,
    templates: Vec<(String, Vec<crate::control::TAtom>)>,
    /// `pdlang_host_print`'s ctx argument (the current function's ctx, or NULL).
    print_ctx: PointerValue<'ctx>,
    /// Cycle 52: the deferred (`list store` `send`) events; `None` on every plan without one.
    def: Option<DeferredRt<'ctx>>,
    /// Cycle 53: the signal -> control cells (`snapshot~`, `threshold~`, timed `sig~` values);
    /// `None` on every plan without a signal -> control object (unchanged layout and IR).
    sc: Option<SigCtlRt<'ctx>>,
}

/// Cycle 53 (w1-sigctl): the run-time state of the signal -> control objects of a timed plan
/// (docs/STATE-ABI.md 4qf-4qk, docs/DESIGN-control-runtime.md section 21).
#[derive(Clone)]
struct SigCtlRt<'ctx> {
    /// Per template, its action (control::TimedPlan::acts; empty = all prints).
    acts: Vec<crate::control::TAct>,
    /// The value cell of every message-driven `sig~` (CtlRt::sigs).
    sig_cells: Vec<(usize, PointerValue<'ctx>)>,
    /// `snapshot~`: (armed i32, value f32). Cycle 56: one pair per `snapshot~` (SigCtl::snaps).
    snap: Vec<(PointerValue<'ctx>, PointerValue<'ctx>)>,
    thr: Option<ThrRt<'ctx>>,
}

/// Cycle 53: `threshold~`'s `SignalSchmitt` [T3/T4]: state (f32), debounceCounter (i32), the two
/// dead times in samples (i32, computed once in init from the run-time sr), its thresholds and
/// the print labels of each outlet.
#[derive(Clone)]
struct ThrRt<'ctx> {
    state: PointerValue<'ctx>,
    cnt: PointerValue<'ctx>,
    tk: PointerValue<'ctx>,
    rk: PointerValue<'ctx>,
    t_val: f32,
    r_val: f32,
    outs: [Vec<String>; 2],
}

/// Cycle 52: the chosen leaf's DEFERRED print events (control::TimedPlan::deferred) and the
/// start of the previous block (the host's previous process() call / render block).
#[derive(Clone)]
struct DeferredRt<'ctx> {
    /// Next undelivered deferred event (i32).
    next: PointerValue<'ctx>,
    /// Deferred events in the chosen leaf (i32).
    n: PointerValue<'ctx>,
    /// `[dcap x i32]` the send timestamps.
    ts: PointerValue<'ctx>,
    /// `[dcap x i32]` template indices.
    tpl: PointerValue<'ctx>,
    /// The sample index of the current block's first sample, from the previous block (i32).
    prev: PointerValue<'ctx>,
}

/// hvcc's `(hv_uint32_t)(hv_max_f(0.0f, ms) * sampleRate / 1000.0)`
/// (HeavyContext.hpp:39): `fmaxf(0, ms)` folded (ms is a literal), then double
/// multiply, double divide, `fptoui` to u32. Init-time only.
fn ms2samples_ir<'ctx>(
    builder: &Builder<'ctx>,
    sr: FloatValue<'ctx>,
    ms: f32,
    nm: &str,
) -> IntValue<'ctx> {
    let llctx = sr.get_type().get_context();
    let m = if ms > 0.0 { ms } else { 0.0 };
    let a = builder
        .build_float_mul(
            llctx.f64_type().const_float(m as f64),
            sr,
            &format!("{}_msr", nm),
        )
        .unwrap();
    let b = builder
        .build_float_div(
            a,
            llctx.f64_type().const_float(1000.0),
            &format!("{}_ms", nm),
        )
        .unwrap();
    builder
        .build_float_to_unsigned_int(b, llctx.i32_type(), &format!("{}_smp", nm))
        .unwrap()
}

/// Apply control updates (cycle 35), every op in hvcc's type and order
/// (HvSignalLine.c:76-81 / 99-104 / 132-137, HvSignalPhasor.c:74-77 / 102-115).
fn emit_rt_ops<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    ops: &[RtOp<'ctx>],
    cl: &CtlRt<'ctx>,
    oscs: &[OscInstance<'ctx>],
) {
    let zf = f32t.const_float(0.0);
    // `(o->n > 0) ? (o->x + o->m) : o->t` — the current output value.
    let current = |line: usize, nm: &str| {
        let [np, xp, mp, tp] = cl.lines[line].1;
        let n = builder
            .build_load(i32t, np, &format!("{}_n", nm))
            .unwrap()
            .into_int_value();
        let x = builder
            .build_load(f32t, xp, &format!("{}_x", nm))
            .unwrap()
            .into_float_value();
        let m = builder
            .build_load(f32t, mp, &format!("{}_m", nm))
            .unwrap()
            .into_float_value();
        let t = builder
            .build_load(f32t, tp, &format!("{}_t", nm))
            .unwrap()
            .into_float_value();
        let pos = builder
            .build_int_compare(
                IntPredicate::SGT,
                n,
                i32t.const_zero(),
                &format!("{}_pos", nm),
            )
            .unwrap();
        let xm = builder
            .build_float_add(x, m, &format!("{}_xm", nm))
            .unwrap();
        builder
            .build_select(pos, xm, t, &format!("{}_cur", nm))
            .unwrap()
            .into_float_value()
    };
    for op in ops {
        match *op {
            RtOp::Ramp { line, v, k } => {
                let [np, xp, mp, tp] = cl.lines[line].1;
                let xn = current(line, &format!("lr{}", line));
                let n = cl.k[k];
                builder.build_store(np, n).unwrap();
                let vv = f32t.const_float(v as f64);
                let d = builder
                    .build_float_sub(vv, xn, &format!("lr{}_d", line))
                    .unwrap();
                let nf = builder
                    .build_signed_int_to_float(n, f32t, &format!("lr{}_nf", line))
                    .unwrap();
                let m = builder
                    .build_float_div(d, nf, &format!("lr{}_slope", line))
                    .unwrap();
                builder.build_store(xp, xn).unwrap();
                builder.build_store(mp, m).unwrap();
                builder.build_store(tp, vv).unwrap();
            }
            RtOp::Jump { line, v } => {
                let [np, xp, mp, tp] = cl.lines[line].1;
                let vv = f32t.const_float(v as f64);
                builder.build_store(np, i32t.const_zero()).unwrap();
                builder.build_store(xp, vv).unwrap();
                builder.build_store(mp, zf).unwrap();
                builder.build_store(tp, vv).unwrap();
            }
            RtOp::Stop { line } => {
                let [np, xp, mp, tp] = cl.lines[line].1;
                let x = current(line, &format!("ls{}", line));
                builder.build_store(np, i32t.const_zero()).unwrap();
                builder.build_store(xp, x).unwrap();
                builder.build_store(mp, zf).unwrap();
                builder.build_store(tp, x).unwrap();
            }
            RtOp::Freq { kph, k } => {
                builder.build_store(cl.kph[kph].2, cl.k[k]).unwrap();
            }
            RtOp::Phase { slot, u } => {
                builder
                    .build_store(oscs[slot].phase_ptr, i32t.const_int(u as u64, false))
                    .unwrap();
            }
            RtOp::OscFreq { kosc, k } => {
                builder.build_store(cl.kosc[kosc].2, cl.k[k]).unwrap();
            }
            RtOp::Sig { sig, v } => {
                builder
                    .build_store(cl.sigs[sig].1, f32t.const_float(v as f64))
                    .unwrap();
            }
            RtOp::Print {
                f,
                ctxp,
                label,
                atoms,
                n,
            } => {
                // The loadbang instant: hvcc's message timestamp is 0.
                builder
                    .build_call(
                        f,
                        &[
                            ctxp.into(),
                            label.into(),
                            i32t.const_zero().into(),
                            atoms.into(),
                            i32t.const_int(n as u64, false).into(),
                        ],
                        "",
                    )
                    .unwrap();
            }
        }
    }
}

/// Cycle 39: the `pdlang_atom` constant array + label string of one `print`
/// call, as private rodata globals, and the `pdlang_host_print` import (declared
/// on first use, so a module without `print` has no import). The atom layout is
/// C's `struct { uint32_t type; float f; const char *s; }` (type 0 bang, 1 float,
/// 2 symbol); LLVM's data layout pads it exactly as the target's C ABI does.
fn print_call_args<'ctx>(
    module: &Module<'ctx>,
    label: &str,
    atoms: &[crate::control::MAtom],
) -> (
    FunctionValue<'ctx>,
    PointerValue<'ctx>,
    PointerValue<'ctx>,
    u32,
) {
    use crate::control::MAtom;
    let llctx = module.get_context();
    let i32t = llctx.i32_type();
    let f32t = llctx.f32_type();
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let f = module.get_function("pdlang_host_print").unwrap_or_else(|| {
        let ty = llctx.void_type().fn_type(
            &[
                ptrt.into(),
                ptrt.into(),
                i32t.into(),
                ptrt.into(),
                i32t.into(),
            ],
            false,
        );
        module.add_function("pdlang_host_print", ty, Some(Linkage::External))
    });
    let fresh = |prefix: &str| -> String {
        let mut k = 0usize;
        while module.get_global(&format!("{}{}", prefix, k)).is_some() {
            k += 1;
        }
        format!("{}{}", prefix, k)
    };
    let cstr = |text: &str| -> PointerValue<'ctx> {
        let v = llctx.const_string(text.as_bytes(), true);
        let g = module.add_global(v.get_type(), None, &fresh("pdlang_print_str"));
        g.set_initializer(&v);
        g.set_constant(true);
        g.set_linkage(Linkage::Private);
        g.set_unnamed_addr(true);
        g.as_pointer_value()
    };
    let lab = cstr(label);
    let st = llctx.struct_type(&[i32t.into(), f32t.into(), ptrt.into()], false);
    let elems: Vec<_> = atoms
        .iter()
        .map(|a| {
            let (ty, fv, sp) = match a {
                MAtom::Bang => (0u64, 0.0f64, ptrt.const_null()),
                MAtom::F(v) => (1, *v as f64, ptrt.const_null()),
                MAtom::Stop => (2, 0.0, cstr("stop")),
                MAtom::Sym(t) => (2, 0.0, cstr(t)),
            };
            st.const_named_struct(&[
                i32t.const_int(ty, false).into(),
                f32t.const_float(fv).into(),
                sp.into(),
            ])
        })
        .collect();
    let arr = st.const_array(&elems);
    let g = module.add_global(arr.get_type(), None, &fresh("pdlang_print_atoms"));
    g.set_initializer(&arr);
    g.set_constant(true);
    g.set_linkage(Linkage::Private);
    g.set_unnamed_addr(true);
    (f, lab, g.as_pointer_value(), atoms.len() as u32)
}

/// Cycle 45: the timed plan's init half (docs/STATE-ABI.md 4m-4q). Allocates the
/// event table, computes every `(hv_uint32_t)(ms * sr / 1000.0)` term once, walks
/// the plan's decision tree (`sum(x) <= sum(y)`, u32) for the run-time `sr`, and
/// stores the chosen leaf's events: timestamp, template, and each `timer` value
/// (`((float) now - (float) start) / ((float) sr / 1000)`, f32, control::timer_value).
/// Leaves the builder in the join block.
fn build_timed_init<'ctx>(
    builder: &Builder<'ctx>,
    st: &StateAlloc<'ctx>,
    sr: FloatValue<'ctx>,
    tp: &crate::control::TimedPlan,
    print_ctx: PointerValue<'ctx>,
    sigctl: Option<&crate::control::SigCtl>,
    sig_cells: &[(usize, PointerValue<'ctx>)],
) -> TimedRt<'ctx> {
    use crate::control::TTree;
    use std::collections::HashMap;
    let llctx = sr.get_type().get_context();
    let i32t = llctx.i32_type();
    let f32t = llctx.f32_type();
    let cap = tp.capacity().max(1);
    let nf = tp.floats_per_event();
    let next = st.alloc(builder, i32t.into(), "tev_next");
    builder.build_store(next, i32t.const_zero()).unwrap();
    let n = st.alloc(builder, i32t.into(), "tev_n");
    builder.build_store(n, i32t.const_zero()).unwrap();
    let ts = st.alloc_array(builder, i32t, "tev_ts", cap);
    let tpl = st.alloc_array(builder, i32t, "tev_tpl", cap);
    let f = if nf > 0 {
        Some(st.alloc_array(builder, i32t, "tev_f", cap * nf))
    } else {
        None
    };
    // Every distinct term, computed once before the tree (dominates every use).
    let mut terms: Vec<f32> = Vec::new();
    let mut add = |e: &[f32]| {
        for v in e {
            if !terms.iter().any(|t| t.to_bits() == v.to_bits()) {
                terms.push(*v);
            }
        }
    };
    fn walk<'t>(t: &'t TTree, out: &mut Vec<&'t [f32]>) {
        if let TTree::Le { x, y, yes, no } = t {
            out.push(x);
            out.push(y);
            walk(yes, out);
            walk(no, out);
        }
    }
    let mut guards: Vec<&[f32]> = Vec::new();
    walk(&tp.tree, &mut guards);
    for g in &guards {
        add(g);
    }
    for leaf in tp.leaves.iter().chain(tp.deferred.iter()) {
        for ev in leaf {
            add(&ev.ts);
            for (a, b) in &ev.timers {
                add(a);
                if let Some(b) = b {
                    add(b);
                }
            }
        }
    }
    let term_v: HashMap<u32, IntValue<'ctx>> = terms
        .iter()
        .enumerate()
        .map(|(i, ms)| {
            (
                ms.to_bits(),
                // Cycle 53: the exact one-sample term of a `snapshot~` output.
                if ms.to_bits() == crate::control::TS_ONE_SAMPLE.to_bits() {
                    i32t.const_int(1, false)
                } else {
                    ms2samples_ir(builder, sr, *ms, &format!("tev_t{}", i))
                },
            )
        })
        .collect();
    let sum = |e: &[f32], nm: &str| -> IntValue<'ctx> {
        let mut acc = i32t.const_zero();
        for (k, v) in e.iter().enumerate() {
            acc = builder
                .build_int_add(acc, term_v[&v.to_bits()], &format!("{}_{}", nm, k))
                .unwrap();
        }
        acc
    };
    // `(float) hv_getSampleRate / 1000` (`system samplerate` -> `[/ 1000]`).
    let srk = if nf > 0 {
        let srf = builder.build_float_trunc(sr, f32t, "tev_srf").unwrap();
        Some(
            builder
                .build_float_div(srf, f32t.const_float(1000.0), "tev_srk")
                .unwrap(),
        )
    } else {
        None
    };
    let func = builder
        .get_insert_block()
        .and_then(|b| b.get_parent())
        .expect("builder in a function");
    let join = llctx.append_basic_block(func, "tev.join");
    #[allow(clippy::too_many_arguments)]
    fn emit<'ctx>(
        t: &TTree,
        tp: &crate::control::TimedPlan,
        builder: &Builder<'ctx>,
        func: FunctionValue<'ctx>,
        join: inkwell::basic_block::BasicBlock<'ctx>,
        sum: &dyn Fn(&[f32], &str) -> IntValue<'ctx>,
        cells: (PointerValue<'ctx>, PointerValue<'ctx>, PointerValue<'ctx>),
        f: Option<PointerValue<'ctx>>,
        nf: usize,
        srk: Option<FloatValue<'ctx>>,
        dcells: Option<(PointerValue<'ctx>, PointerValue<'ctx>, PointerValue<'ctx>)>,
    ) {
        let llctx = cells.0.get_type().get_context();
        let i32t = llctx.i32_type();
        let f32t = llctx.f32_type();
        let (n, ts, tpl) = cells;
        match t {
            TTree::Leaf(li) => {
                let leaf = &tp.leaves[*li];
                builder
                    .build_store(n, i32t.const_int(leaf.len() as u64, false))
                    .unwrap();
                for (e, ev) in leaf.iter().enumerate() {
                    let ei = i32t.const_int(e as u64, false);
                    let tv = sum(&ev.ts, &format!("tev_l{}_e{}", li, e));
                    builder
                        .build_store(ctl_elem(builder, ts, ei, "tev_tsp"), tv)
                        .unwrap();
                    builder
                        .build_store(
                            ctl_elem(builder, tpl, ei, "tev_tplp"),
                            i32t.const_int(ev.tpl as u64, false),
                        )
                        .unwrap();
                    for (j, (now, start)) in ev.timers.iter().enumerate() {
                        let nm = format!("tev_l{}_e{}_f{}", li, e, j);
                        let nowv = builder
                            .build_unsigned_int_to_float(sum(now, &nm), f32t, &format!("{}_n", nm))
                            .unwrap();
                        let startv = match start {
                            Some(s) => builder
                                .build_unsigned_int_to_float(
                                    sum(s, &format!("{}_s0", nm)),
                                    f32t,
                                    &format!("{}_s", nm),
                                )
                                .unwrap(),
                            None => f32t.const_float(0.0),
                        };
                        let d = builder
                            .build_float_sub(nowv, startv, &format!("{}_d", nm))
                            .unwrap();
                        let k = srk.expect("timer k");
                        let q = builder.build_float_div(d, k, &format!("{}_q", nm)).unwrap();
                        let nz = builder
                            .build_float_compare(
                                inkwell::FloatPredicate::UNE,
                                k,
                                f32t.const_float(0.0),
                                &format!("{}_nz", nm),
                            )
                            .unwrap();
                        let v = builder
                            .build_select(nz, q, f32t.const_float(0.0), &format!("{}_v", nm))
                            .unwrap();
                        let fi = i32t.const_int((e * nf + j) as u64, false);
                        builder
                            .build_store(ctl_elem(builder, f.expect("tev_f"), fi, "tev_fp"), v)
                            .unwrap();
                    }
                }
                // Cycle 52: the leaf's deferred events (send timestamp + template).
                if let Some((dn, dts, dtpl)) = dcells {
                    let dl = &tp.deferred[*li];
                    builder
                        .build_store(dn, i32t.const_int(dl.len() as u64, false))
                        .unwrap();
                    for (e, ev) in dl.iter().enumerate() {
                        let ei = i32t.const_int(e as u64, false);
                        let tv = sum(&ev.ts, &format!("tdv_l{}_e{}", li, e));
                        builder
                            .build_store(ctl_elem(builder, dts, ei, "tdv_tsp"), tv)
                            .unwrap();
                        builder
                            .build_store(
                                ctl_elem(builder, dtpl, ei, "tdv_tplp"),
                                i32t.const_int(ev.tpl as u64, false),
                            )
                            .unwrap();
                    }
                }
                builder.build_unconditional_branch(join).unwrap();
            }
            TTree::Le { x, y, yes, no } => {
                let a = sum(x, "tev_gx");
                let b = sum(y, "tev_gy");
                let c = builder
                    .build_int_compare(IntPredicate::ULE, a, b, "tev_le")
                    .unwrap();
                let by = llctx.append_basic_block(func, "tev.le");
                let bn = llctx.append_basic_block(func, "tev.gt");
                builder.build_conditional_branch(c, by, bn).unwrap();
                builder.position_at_end(by);
                emit(yes, tp, builder, func, join, sum, cells, f, nf, srk, dcells);
                builder.position_at_end(bn);
                emit(no, tp, builder, func, join, sum, cells, f, nf, srk, dcells);
            }
        }
    }
    // Cycle 52: the deferred table's cells come after every earlier timed cell, and only
    // when the plan has deferred events (every other plan keeps its layout and IR).
    let def = if tp.deferred.is_empty() {
        None
    } else {
        let dcap = tp
            .deferred
            .iter()
            .map(|l| l.len())
            .max()
            .unwrap_or(0)
            .max(1);
        let dnext = st.alloc(builder, i32t.into(), "tdv_next");
        builder.build_store(dnext, i32t.const_zero()).unwrap();
        let dn = st.alloc(builder, i32t.into(), "tdv_n");
        builder.build_store(dn, i32t.const_zero()).unwrap();
        let dts = st.alloc_array(builder, i32t, "tdv_ts", dcap);
        let dtpl = st.alloc_array(builder, i32t, "tdv_tpl", dcap);
        let prev = st.alloc(builder, i32t.into(), "tdv_prev");
        builder.build_store(prev, i32t.const_zero()).unwrap();
        Some(DeferredRt {
            next: dnext,
            n: dn,
            ts: dts,
            tpl: dtpl,
            prev,
        })
    };
    let dcells = def.as_ref().map(|d| (d.n, d.ts, d.tpl));
    emit(
        &tp.tree,
        tp,
        builder,
        func,
        join,
        &sum,
        (n, ts, tpl),
        f,
        nf,
        srk,
        dcells,
    );
    builder.position_at_end(join);
    // Cycle 53: the signal -> control cells, after every earlier timed cell, only when the plan has
    // a signal -> control object.
    let sc = sigctl.map(|scp| {
        let snap: Vec<(PointerValue<'ctx>, PointerValue<'ctx>)> = scp
            .snaps
            .iter()
            .map(|_| {
                let arm = st.alloc(builder, i32t.into(), "snap_arm");
                builder.build_store(arm, i32t.const_zero()).unwrap();
                let v = st.alloc(builder, f32t.into(), "snap_v");
                builder.build_store(v, f32t.const_float(0.0)).unwrap();
                (arm, v)
            })
            .collect();
        let thr = scp.thr.as_ref().map(|t| {
            // sSchmitt_init [T3]: state 0, debounceCounter 0.
            let state = st.alloc(builder, f32t.into(), "thr_state");
            builder.build_store(state, f32t.const_float(0.0)).unwrap();
            let cnt = st.alloc(builder, i32t.into(), "thr_cnt");
            builder.build_store(cnt, i32t.const_zero()).unwrap();
            // `(int) (deb * hv_getSampleRate(_c) / 1000.0f)` [T4 T5]: float * double -> double,
            // / 1000.0 (double), `fptosi` (thr_args bounds it below 2^31 at 192 kHz).
            let deb = |d: f32, nm: &str| -> PointerValue<'ctx> {
                let f64t = llctx.f64_type();
                let dv = builder
                    .build_float_mul(f64t.const_float(d as f64), sr, &format!("{}_m", nm))
                    .unwrap();
                let q = builder
                    .build_float_div(dv, f64t.const_float(1000.0), &format!("{}_q", nm))
                    .unwrap();
                let k = builder
                    .build_float_to_signed_int(q, i32t, &format!("{}_k", nm))
                    .unwrap();
                let p = st.alloc(builder, i32t.into(), nm);
                builder.build_store(p, k).unwrap();
                p
            };
            let tk = deb(t.t_deb, "thr_tk");
            let rk = deb(t.r_deb, "thr_rk");
            ThrRt {
                state,
                cnt,
                tk,
                rk,
                t_val: t.t_val,
                r_val: t.r_val,
                outs: t.outs.clone(),
            }
        });
        SigCtlRt {
            acts: tp.acts.clone(),
            sig_cells: sig_cells.to_vec(),
            snap,
            thr,
        }
    });
    TimedRt {
        next,
        n,
        ts,
        tpl,
        f,
        nf,
        templates: tp.templates.clone(),
        print_ctx,
        def,
        sc,
    }
}

/// A private NUL-terminated rodata string (cycle 45; same form as print_call_args').
fn timed_cstr<'ctx>(module: &Module<'ctx>, text: &str) -> PointerValue<'ctx> {
    let llctx = module.get_context();
    let mut k = 0usize;
    while module.get_global(&format!("pdlang_tev_str{}", k)).is_some() {
        k += 1;
    }
    let v = llctx.const_string(text.as_bytes(), true);
    let g = module.add_global(v.get_type(), None, &format!("pdlang_tev_str{}", k));
    g.set_initializer(&v);
    g.set_constant(true);
    g.set_linkage(Linkage::Private);
    g.set_unnamed_addr(true);
    g.as_pointer_value()
}

/// Cycle 45: per sample, before the sample: deliver every timed event with
/// `ts <= now` in table order (hvcc dispatches every message with `ts < n + 1`
/// before sample n, HV_SIMD_NONE), calling `pdlang_host_print(ctx, label, ts,
/// atoms, n)` with the event's OWN timestamp. An event past the last processed
/// sample is never printed (the host's horizon, like hvcc's).
fn emit_timed_delivery<'ctx>(
    ctx: &'ctx Context,
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    func: FunctionValue<'ctx>,
    t: &TimedRt<'ctx>,
    now_v: IntValue<'ctx>,
) {
    use crate::control::{MAtom, TAtom};
    let i32t = ctx.i32_type();
    let f32t = ctx.f32_type();
    let ptrt = ctx.ptr_type(AddressSpace::default());
    let bcheck = ctx.append_basic_block(func, "tev.check");
    let bts = ctx.append_basic_block(func, "tev.ts");
    let bgo = ctx.append_basic_block(func, "tev.go");
    let bdone = ctx.append_basic_block(func, "tev.done");
    builder.build_unconditional_branch(bcheck).unwrap();
    builder.position_at_end(bcheck);
    let e = builder
        .build_load(i32t, t.next, "tev.e")
        .unwrap()
        .into_int_value();
    let nv = builder
        .build_load(i32t, t.n, "tev.nv")
        .unwrap()
        .into_int_value();
    let lt = builder
        .build_int_compare(IntPredicate::ULT, e, nv, "tev.lt")
        .unwrap();
    builder.build_conditional_branch(lt, bts, bdone).unwrap();
    builder.position_at_end(bts);
    let tsv = builder
        .build_load(i32t, ctl_elem(builder, t.ts, e, "tev.tsp"), "tev.tsv")
        .unwrap()
        .into_int_value();
    let due = builder
        .build_int_compare(IntPredicate::ULE, tsv, now_v, "tev.due")
        .unwrap();
    builder.build_conditional_branch(due, bgo, bdone).unwrap();
    builder.position_at_end(bgo);
    let e1 = builder
        .build_int_add(e, i32t.const_int(1, false), "tev.e1")
        .unwrap();
    builder.build_store(t.next, e1).unwrap();
    let tp = builder
        .build_load(i32t, ctl_elem(builder, t.tpl, e, "tev.tplp"), "tev.tpl")
        .unwrap()
        .into_int_value();
    let cases: Vec<_> = (0..t.templates.len())
        .map(|k| {
            (
                i32t.const_int(k as u64, false),
                ctx.append_basic_block(func, &format!("tev.t{}", k)),
            )
        })
        .collect();
    builder.build_switch(tp, bcheck, &cases).unwrap();
    let st_ty = ctx.struct_type(&[i32t.into(), f32t.into(), ptrt.into()], false);
    for (k, (_, bb)) in cases.iter().enumerate() {
        builder.position_at_end(*bb);
        // Cycle 53: a signal -> control action instead of a print.
        if let Some(sc) = &t.sc {
            use crate::control::TAct;
            let act = sc.acts.get(k).cloned().unwrap_or(TAct::Print);
            if act != TAct::Print {
                match act {
                    TAct::Sig { node, v } => {
                        let p = sc
                            .sig_cells
                            .iter()
                            .find(|(n, _)| *n == node)
                            .map(|(_, p)| *p)
                            .expect("a timed sig~ has a value cell");
                        builder.build_store(p, f32t.const_float(v as f64)).unwrap();
                    }
                    TAct::SchmittState { v } => {
                        let th = sc.thr.as_ref().expect("threshold~ cells");
                        let st = if v != 0.0 { 1.0 } else { 0.0 };
                        builder.build_store(th.state, f32t.const_float(st)).unwrap();
                        builder.build_store(th.cnt, i32t.const_zero()).unwrap();
                    }
                    TAct::SnapArm(k) => {
                        let (arm, _) = *sc.snap.get(k).expect("snapshot~ cells");
                        builder.build_store(arm, i32t.const_int(1, false)).unwrap();
                    }
                    TAct::Print => unreachable!(),
                }
                builder.build_unconditional_branch(bcheck).unwrap();
                continue;
            }
        }
        let (label, atoms) = &t.templates[k];
        let has_timer = atoms
            .iter()
            .any(|a| matches!(a, TAtom::Timer(_) | TAtom::Snap(_)));
        if !has_timer {
            let consts: Vec<MAtom> = atoms
                .iter()
                .map(|a| match a {
                    TAtom::C(m) => m.clone(),
                    TAtom::Timer(_) | TAtom::Snap(_) => unreachable!(),
                })
                .collect();
            let (f, lab, arr, n) = print_call_args(module, label, &consts);
            builder
                .build_call(
                    f,
                    &[
                        t.print_ctx.into(),
                        lab.into(),
                        tsv.into(),
                        arr.into(),
                        i32t.const_int(n as u64, false).into(),
                    ],
                    "",
                )
                .unwrap();
        } else {
            // A runtime atom array (entry-block alloca), filled per call.
            let (f, lab, _, _) = print_call_args(module, label, &[]);
            let arr_ty = st_ty.array_type(atoms.len() as u32);
            let arr = entry_alloca(builder, arr_ty, &format!("tev.atoms{}", k));
            let mut fj = 0usize;
            for (i, a) in atoms.iter().enumerate() {
                let idx = [i32t.const_zero(), i32t.const_int(i as u64, false)];
                // SAFETY: i < atoms.len(), inside the alloca.
                let ep =
                    unsafe { builder.build_in_bounds_gep(arr_ty, arr, &idx, "tev.ap") }.unwrap();
                let (ty, fv, sp) = match a {
                    TAtom::C(MAtom::Bang) => (0u64, f32t.const_float(0.0), ptrt.const_null()),
                    TAtom::C(MAtom::F(v)) => (1, f32t.const_float(*v as f64), ptrt.const_null()),
                    TAtom::C(MAtom::Stop) => (2, f32t.const_float(0.0), timed_cstr(module, "stop")),
                    TAtom::C(MAtom::Sym(s)) => (2, f32t.const_float(0.0), timed_cstr(module, s)),
                    TAtom::Timer(_) => {
                        let fi = builder
                            .build_int_add(
                                builder
                                    .build_int_mul(e, i32t.const_int(t.nf as u64, false), "tev.fe")
                                    .unwrap(),
                                i32t.const_int(fj as u64, false),
                                "tev.fi",
                            )
                            .unwrap();
                        fj += 1;
                        let v = builder
                            .build_load(
                                f32t,
                                ctl_elem(builder, t.f.expect("tev_f"), fi, "tev.fp"),
                                "tev.fv",
                            )
                            .unwrap()
                            .into_float_value();
                        (1, v, ptrt.const_null())
                    }
                    // Cycle 53: the value snapshot~ read (written at the end of its read sample).
                    TAtom::Snap(sk) => {
                        let (_, vp) = *t
                            .sc
                            .as_ref()
                            .and_then(|sc| sc.snap.get(*sk))
                            .expect("snapshot~ cells");
                        let v = builder
                            .build_load(f32t, vp, "tev.snap")
                            .unwrap()
                            .into_float_value();
                        (1, v, ptrt.const_null())
                    }
                };
                let p0 = builder.build_struct_gep(st_ty, ep, 0, "tev.a0").unwrap();
                builder.build_store(p0, i32t.const_int(ty, false)).unwrap();
                let p1 = builder.build_struct_gep(st_ty, ep, 1, "tev.a1").unwrap();
                builder.build_store(p1, fv).unwrap();
                let p2 = builder.build_struct_gep(st_ty, ep, 2, "tev.a2").unwrap();
                builder.build_store(p2, sp).unwrap();
            }
            builder
                .build_call(
                    f,
                    &[
                        t.print_ctx.into(),
                        lab.into(),
                        tsv.into(),
                        arr.into(),
                        i32t.const_int(atoms.len() as u64, false).into(),
                    ],
                    "",
                )
                .unwrap();
        }
        builder.build_unconditional_branch(bcheck).unwrap();
    }
    builder.position_at_end(bdone);
}

/// Cycle 52: at the FIRST sample of a block (a host process() call / render block), before
/// that sample's timed delivery: every deferred event whose send timestamp is before this
/// block (`ts < now`: it was sent during an earlier block) is printed, in table order, stamped
/// with the previous block's first sample (hvcc: the `list store` `send` went into the input
/// queue stamped `blockStartTimestamp`, drained at the start of the next process() call,
/// HeavyContext.cpp:114-136, Heavy_NAME.cpp:178-187); then `prev = now`.
#[allow(clippy::too_many_arguments)]
fn emit_deferred_delivery<'ctx>(
    ctx: &'ctx Context,
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    func: FunctionValue<'ctx>,
    t: &TimedRt<'ctx>,
    d: &DeferredRt<'ctx>,
    now_v: IntValue<'ctx>,
    first: IntValue<'ctx>,
) {
    use crate::control::{MAtom, TAtom};
    let i32t = ctx.i32_type();
    let bfirst = ctx.append_basic_block(func, "tdv.first");
    let bcheck = ctx.append_basic_block(func, "tdv.check");
    let bts = ctx.append_basic_block(func, "tdv.ts");
    let bgo = ctx.append_basic_block(func, "tdv.go");
    let bset = ctx.append_basic_block(func, "tdv.set");
    let bdone = ctx.append_basic_block(func, "tdv.done");
    builder
        .build_conditional_branch(first, bfirst, bdone)
        .unwrap();
    builder.position_at_end(bfirst);
    let prev = builder
        .build_load(i32t, d.prev, "tdv.prev")
        .unwrap()
        .into_int_value();
    builder.build_unconditional_branch(bcheck).unwrap();
    builder.position_at_end(bcheck);
    let e = builder
        .build_load(i32t, d.next, "tdv.e")
        .unwrap()
        .into_int_value();
    let nv = builder
        .build_load(i32t, d.n, "tdv.nv")
        .unwrap()
        .into_int_value();
    let lt = builder
        .build_int_compare(IntPredicate::ULT, e, nv, "tdv.lt")
        .unwrap();
    builder.build_conditional_branch(lt, bts, bset).unwrap();
    builder.position_at_end(bts);
    let tsv = builder
        .build_load(i32t, ctl_elem(builder, d.ts, e, "tdv.tsp"), "tdv.tsv")
        .unwrap()
        .into_int_value();
    let due = builder
        .build_int_compare(IntPredicate::ULT, tsv, now_v, "tdv.due")
        .unwrap();
    builder.build_conditional_branch(due, bgo, bset).unwrap();
    builder.position_at_end(bgo);
    let e1 = builder
        .build_int_add(e, i32t.const_int(1, false), "tdv.e1")
        .unwrap();
    builder.build_store(d.next, e1).unwrap();
    let tp = builder
        .build_load(i32t, ctl_elem(builder, d.tpl, e, "tdv.tplp"), "tdv.tpl")
        .unwrap()
        .into_int_value();
    let cases: Vec<_> = (0..t.templates.len())
        .map(|k| {
            (
                i32t.const_int(k as u64, false),
                ctx.append_basic_block(func, &format!("tdv.t{}", k)),
            )
        })
        .collect();
    builder.build_switch(tp, bcheck, &cases).unwrap();
    for (k, (_, bb)) in cases.iter().enumerate() {
        builder.position_at_end(*bb);
        let (label, atoms) = &t.templates[k];
        // A deferred event's atoms are compile-time constants (the stored list at send time);
        // a timer template is never deferred (it has no `list store` path), so it is skipped.
        // Cycle 53: neither is a snapshot~ template, nor an action (never deferred).
        let action =
            t.sc.as_ref()
                .map(|sc| {
                    sc.acts
                        .get(k)
                        .map(|a| *a != crate::control::TAct::Print)
                        .unwrap_or(false)
                })
                .unwrap_or(false);
        if action
            || atoms
                .iter()
                .any(|a| matches!(a, TAtom::Timer(_) | TAtom::Snap(_)))
        {
            builder.build_unconditional_branch(bcheck).unwrap();
            continue;
        }
        let consts: Vec<MAtom> = atoms
            .iter()
            .map(|a| match a {
                TAtom::C(m) => m.clone(),
                TAtom::Timer(_) | TAtom::Snap(_) => unreachable!(),
            })
            .collect();
        let (f, lab, arr, n) = print_call_args(module, label, &consts);
        builder
            .build_call(
                f,
                &[
                    t.print_ctx.into(),
                    lab.into(),
                    prev.into(),
                    arr.into(),
                    i32t.const_int(n as u64, false).into(),
                ],
                "",
            )
            .unwrap();
        builder.build_unconditional_branch(bcheck).unwrap();
    }
    builder.position_at_end(bset);
    builder.build_store(d.prev, now_v).unwrap();
    builder.build_unconditional_branch(bdone).unwrap();
    builder.position_at_end(bdone);
}

/// `p + i` for an i32 cell table (render alloca or ctx slot).
fn ctl_elem<'ctx>(
    builder: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    idx: IntValue<'ctx>,
    nm: &str,
) -> PointerValue<'ctx> {
    let i32t = idx.get_type().get_context().i32_type();
    // SAFETY: 0 <= idx < ndisp, inside the table (callers check `idx < ndisp`).
    unsafe { builder.build_in_bounds_gep(i32t, base, &[idx], nm) }.unwrap()
}

/// Build the control schedule's cells, sr-dependent constants and dispatch
/// order in the init path (render entry / `pdlang_init`), and apply the
/// loadbang instant (cycle 35, R26; DESIGN-control section 4.2-4.3).
///
/// The dispatch order is hvcc's message queue replayed at init: repeatedly the
/// smallest `(ts, rank(parent), dfs)` among the not-yet-ranked dispatches whose
/// parent is ranked (the root has rank 0). That is exactly the queue's pop
/// order — sorted by timestamp, FIFO by insertion, a child inserted during its
/// parent's dispatch in depth-first order — at the RUNTIME sample rate
/// (`ControlPlan::order_at` is the same algorithm in Rust). Unrolled, O(D^2).
#[allow(clippy::too_many_arguments)]
fn build_ctl_rt<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    st: &StateAlloc<'ctx>,
    sr: FloatValue<'ctx>,
    two32: FloatValue<'ctx>,
    oscs_order: &[(usize, f64)],
    oscs: &[OscInstance<'ctx>],
    cp: &ControlPlan,
) -> CtlRt<'ctx> {
    let llctx = sr.get_type().get_context();
    let i32t = llctx.i32_type();
    let f32t = llctx.f32_type();
    let f64t = llctx.f64_type();
    let i1t = llctx.bool_type();
    let zi = i32t.const_zero();
    let zf = f32t.const_float(0.0);
    let now = st.alloc(builder, i32t.into(), "ctl_now");
    builder.build_store(now, zi).unwrap();
    let ev = st.alloc(builder, i32t.into(), "ctl_ev");
    builder.build_store(ev, zi).unwrap();
    let nd = cp.dispatches.len();
    let (sts, ord) = if nd == 0 {
        (now, now)
    } else {
        (
            st.alloc_array(builder, i32t, "ctl_sts", nd),
            st.alloc_array(builder, i32t, "ctl_ord", nd),
        )
    };
    let lines: Vec<(usize, [PointerValue; 4])> = cp
        .lines
        .iter()
        .enumerate()
        .map(|(li, node)| {
            let c = |nm: &str, ty: BasicTypeEnum<'ctx>| {
                st.alloc(builder, ty, &format!("line{}_{}", li, nm))
            };
            let n = c("n", i32t.into());
            builder.build_store(n, zi).unwrap();
            let x = c("x", f32t.into());
            builder.build_store(x, zf).unwrap();
            let m = c("m", f32t.into());
            builder.build_store(m, zf).unwrap();
            let t = c("t", f32t.into());
            builder.build_store(t, zf).unwrap();
            (*node, [n, x, m, t])
        })
        .collect();
    let slot_of = |node: usize| oscs_order.iter().position(|(ni, _)| *ni == node);
    let kph: Vec<(usize, usize, PointerValue)> = cp
        .phasors
        .iter()
        .filter(|(_, m)| *m == PhasorMode::Control)
        .filter_map(|(node, _)| slot_of(*node).map(|s| (*node, s)))
        .enumerate()
        .map(|(i, (node, slot))| {
            let p = st.alloc(builder, i32t.into(), &format!("kph{}_inc", i));
            builder.build_store(p, oscs[slot].inc).unwrap();
            (node, slot, p)
        })
        .collect();
    // Cycle 36 (appended after every cycle-35 cell: additive layout): the
    // message-driven osc~ increment cells (initial value = the arg's increment,
    // exactly as the constant osc~), then the sig~ value cells (= the arg).
    let kosc: Vec<(usize, usize, PointerValue)> = cp
        .oscs
        .iter()
        // Cycle 59: a run-time queue plan's osc~ increments live in the queue's state cells.
        .filter(|_| cp.queue.is_none())
        .filter_map(|node| slot_of(*node).map(|s| (*node, s)))
        // Cycle 42 (B38): a signal-frequency osc~ (f2sc slot) is evaluated in
        // the graph walk (`Signal::OscSig`); only its phase messages apply here.
        .filter(|(_, s)| oscs[*s].f2sc.is_none())
        .enumerate()
        .map(|(i, (node, slot))| {
            let p = st.alloc(builder, i32t.into(), &format!("kosc{}_inc", i));
            builder.build_store(p, oscs[slot].inc).unwrap();
            (node, slot, p)
        })
        .collect();
    let sigs: Vec<(usize, PointerValue)> = cp
        .sigs
        .iter()
        // Cycle 59: a run-time queue plan's sig~ values live in the queue's state cells.
        .filter(|_| cp.queue.is_none())
        .enumerate()
        .map(|(i, (node, v0))| {
            let p = st.alloc(builder, f32t.into(), &format!("ksig{}_v", i));
            builder
                .build_store(p, f32t.const_float(*v0 as f64))
                .unwrap();
            (*node, p)
        })
        .collect();
    let mut k: Vec<IntValue> = Vec::new();
    // Cycle 39: `print`'s ctx argument: the ctx pointer (ctx ABI) or NULL (the
    // render ABI has no host context).
    let print_ctx = st
        .ctxp
        .unwrap_or_else(|| llctx.ptr_type(AddressSpace::default()).const_null());
    let conv = |ops: &[CtlOp], k: &mut Vec<IntValue<'ctx>>| -> Vec<RtOp<'ctx>> {
        let mut out = Vec::new();
        for op in ops {
            match *op {
                CtlOp::Print {
                    ref label,
                    ref atoms,
                } => {
                    let (f, label, atoms, n) = print_call_args(module, label, atoms);
                    out.push(RtOp::Print {
                        f,
                        ctxp: print_ctx,
                        label,
                        atoms,
                        n,
                    });
                }
                CtlOp::LineRamp { node, v, ms } => {
                    let line = cp
                        .lines
                        .iter()
                        .position(|n| *n == node)
                        .expect("line~ cell");
                    k.push(ms2samples_ir(builder, sr, ms, &format!("ctlk{}", k.len())));
                    out.push(RtOp::Ramp {
                        line,
                        v,
                        k: k.len() - 1,
                    });
                }
                CtlOp::LineJump { node, v } => {
                    let line = cp
                        .lines
                        .iter()
                        .position(|n| *n == node)
                        .expect("line~ cell");
                    out.push(RtOp::Jump { line, v });
                }
                CtlOp::LineStop { node } => {
                    let line = cp
                        .lines
                        .iter()
                        .position(|n| *n == node)
                        .expect("line~ cell");
                    out.push(RtOp::Stop { line });
                }
                CtlOp::PhasorFreq { node, f } => {
                    // An unreached phasor~ has no cells: its updates are unobservable.
                    if let Some(i) = kph.iter().position(|x| x.0 == node) {
                        k.push(freq_to_inc(builder, f64t, i32t, sr, two32, f as f64));
                        out.push(RtOp::Freq {
                            kph: i,
                            k: k.len() - 1,
                        });
                    } else if let Some(i) = kosc.iter().position(|x| x.0 == node) {
                        // Cycle 36: osc~'s inner `__phasor_k~f`, the same increment.
                        k.push(freq_to_inc(builder, f64t, i32t, sr, two32, f as f64));
                        out.push(RtOp::OscFreq {
                            kosc: i,
                            k: k.len() - 1,
                        });
                    }
                }
                CtlOp::SigSet { node, v } => {
                    if let Some(i) = sigs.iter().position(|x| x.0 == node) {
                        out.push(RtOp::Sig { sig: i, v });
                    }
                }
                CtlOp::PhasorPhase { node, phase } => {
                    if let Some(slot) = slot_of(node) {
                        out.push(RtOp::Phase { slot, u: phase });
                    }
                }
            }
        }
        out
    };
    let root_ops = conv(&cp.root_ops, &mut k);
    let disp_ops: Vec<Vec<RtOp>> = cp.dispatches.iter().map(|d| conv(&d.ops, &mut k)).collect();
    // Dispatch timestamps: ts(parent) + ms2samples(ms), u32 wrapping (hvcc's
    // `msg_setTimestamp(m, ts + o->delay)`).
    let mut ts: Vec<IntValue> = Vec::new();
    for (i, d) in cp.dispatches.iter().enumerate() {
        let p = d.parent.map(|p| ts[p]).unwrap_or(zi);
        let o = ms2samples_ir(builder, sr, d.ms, &format!("ctld{}", i));
        ts.push(
            builder
                .build_int_add(p, o, &format!("ctld{}_ts", i))
                .unwrap(),
        );
    }
    // The queue order (see the doc comment), unrolled.
    let fls = i1t.const_zero();
    let tru = i1t.const_all_ones();
    let mut ranked: Vec<IntValue> = vec![fls; nd];
    let mut rank: Vec<IntValue> = vec![zi; nd];
    for r in 0..nd {
        let nm = |s: &str| format!("ctlsel{}_{}", r, s);
        let mut have = fls;
        let mut b_i = zi;
        let mut b_ts = zi;
        let mut b_pr = zi;
        let mut b_dfs = zi;
        for (di, d) in cp.dispatches.iter().enumerate() {
            let (pr, pok) = match d.parent {
                None => (zi, tru),
                Some(p) => (rank[p], ranked[p]),
            };
            let nr = builder.build_not(ranked[di], &nm("nr")).unwrap();
            let elig = builder.build_and(nr, pok, &nm("elig")).unwrap();
            let dfs = i32t.const_int(d.dfs as u64, false);
            let cmp = |p: IntPredicate, a: IntValue<'ctx>, b: IntValue<'ctx>, s: &str| {
                builder.build_int_compare(p, a, b, &nm(s)).unwrap()
            };
            let ts_lt = cmp(IntPredicate::ULT, ts[di], b_ts, "tslt");
            let ts_eq = cmp(IntPredicate::EQ, ts[di], b_ts, "tseq");
            let pr_lt = cmp(IntPredicate::ULT, pr, b_pr, "prlt");
            let pr_eq = cmp(IntPredicate::EQ, pr, b_pr, "preq");
            let dfs_lt = cmp(IntPredicate::ULT, dfs, b_dfs, "dfslt");
            let t1 = builder.build_and(pr_eq, dfs_lt, &nm("t1")).unwrap();
            let t2 = builder.build_or(pr_lt, t1, &nm("t2")).unwrap();
            let t3 = builder.build_and(ts_eq, t2, &nm("t3")).unwrap();
            let less = builder.build_or(ts_lt, t3, &nm("less")).unwrap();
            let nh = builder.build_not(have, &nm("nh")).unwrap();
            let better = builder.build_or(nh, less, &nm("better")).unwrap();
            let take = builder.build_and(elig, better, &nm("take")).unwrap();
            let sel = |a: IntValue<'ctx>, b: IntValue<'ctx>, s: &str| {
                builder
                    .build_select(take, a, b, &nm(s))
                    .unwrap()
                    .into_int_value()
            };
            b_i = sel(i32t.const_int(di as u64, false), b_i, "bi");
            b_ts = sel(ts[di], b_ts, "bts");
            b_pr = sel(pr, b_pr, "bpr");
            b_dfs = sel(dfs, b_dfs, "bdfs");
            have = builder.build_or(have, take, &nm("have")).unwrap();
        }
        let ri = i32t.const_int(r as u64, false);
        builder
            .build_store(ctl_elem(builder, sts, ri, &nm("sts")), b_ts)
            .unwrap();
        builder
            .build_store(ctl_elem(builder, ord, ri, &nm("ord")), b_i)
            .unwrap();
        for di in 0..nd {
            let is = builder
                .build_int_compare(
                    IntPredicate::EQ,
                    b_i,
                    i32t.const_int(di as u64, false),
                    &nm("is"),
                )
                .unwrap();
            ranked[di] = builder.build_or(ranked[di], is, &nm("rk")).unwrap();
            rank[di] = builder
                .build_select(
                    is,
                    i32t.const_int(r as u64 + 1, false),
                    rank[di],
                    &nm("rank"),
                )
                .unwrap()
                .into_int_value();
        }
    }
    // Cycle 45: the timed event table (appended after every earlier cell).
    let timed = cp
        .timed
        .as_ref()
        .map(|tp| build_timed_init(builder, st, sr, tp, print_ctx, cp.sigctl.as_ref(), &sigs));
    // Cycle 46: the run-time queue block (appended after every earlier cell).
    let queue = cp
        .queue
        .as_ref()
        .map(|q| build_queue_init(module, builder, st, sr, q, print_ctx));
    // Cycle 59 (B67): the queue-driven osc~ increment cells start at the creation arg's increment
    // (sPhasor_k_init, quotes paramsig-cycle59 [S4]: the constant osc~'s own `inc`).
    let queue = queue.map(|mut qr| {
        if let Some(q) = cp.queue.as_ref() {
            for (node, c) in &q.osc_cells {
                if let Some(slot) = slot_of(*node) {
                    if oscs[slot].f2sc.is_some() {
                        continue;
                    }
                    let w = qr.cells_off + *c as usize;
                    builder
                        .build_store(qwc(builder, qr.base, w, "q.oscinc"), oscs[slot].inc)
                        .unwrap();
                    if q.phasor_nodes.contains(node) {
                        // Cycle 67: a queue-driven phasor~ (sPhasor_k_init: the creation arg's increment).
                        qr.phasor_words.push((*node, slot, w));
                    } else {
                        qr.inc_words.push((*node, slot, w));
                    }
                }
            }
            for (node, c) in &q.sig_cells {
                qr.sig_words.push((*node, qr.cells_off + *c as usize));
            }
            // Cycle 68 (w1-fm4, Rule E): an osc~ whose phase the queue sets: its (bits, flag) cells (both 0 at init).
            for (node, c) in &q.phase_cells {
                if let Some(slot) = slot_of(*node) {
                    qr.phase_words.push((slot, qr.cells_off + *c as usize));
                }
            }
        }
        qr
    });
    let rt = CtlRt {
        now,
        ev,
        sts,
        ord,
        ndisp: nd,
        disp_ops,
        lines,
        kph,
        kosc,
        sigs,
        k,
        timed,
        queue,
    };
    // The loadbang instant (ts 0): delivered before sample 0.
    emit_rt_ops(builder, f32t, i32t, &root_ops, &rt, oscs);
    rt
}

/// The graph-level inputs of the per-sample body (shared render/ctx).
struct SampleGraph<'a> {
    srp: &'a SendRecvPlan,
    var_sends: &'a [usize],
    var_inputs: &'a [Signal],
    sig_l: &'a Option<Signal>,
    sig_r: &'a Option<Signal>,
    /// Cycle 53: the signal into `snapshot~` / `threshold~` inlet 0 (`None` without one: hvcc's
    /// zero buffer); both `None` on every patch without a signal -> control object.
    sig_snap: &'a [Option<Signal>],
    sig_thr: &'a Option<Signal>,
    /// Cycle 64 (B70): the signal into each queue-lowered `env~` (QueuePlan::envs order); empty otherwise.
    sig_env: &'a [Option<Signal>],
    /// Cycle 67 (w1-fm3, Rule C): the signal into each queue-lowered `snapshot~` (QueuePlan::snaps order).
    sig_qsnap: &'a [Option<Signal>],
    /// Cycle 70 (w1-fm6, Rule G): the order of the per-sample `pdlang_qsnap<k>` calls (indices into `sig_qsnap`):
    /// hvcc's per-graph signal order in a nested patch, else the identity.
    qsnap_order: &'a [usize],
}

/// Emit `for (i = 0; i < bs; ++i) { L, R, s~ var writes }` into `func`, writing
/// `out[block_base + i]` (L) and `out[block_base + bs + i]` (R). Shared by the
/// render ABI (inside its block loop) and the ctx ABI's `pdlang_process`
/// (block_base = 0) so the per-sample lowering is ONE piece of code. The
/// instruction/block sequence is exactly the pre-cycle-24 inline code (render IR
/// byte-identical). Leaves the builder positioned at the (empty) `i.end` block.
#[allow(clippy::too_many_arguments)]
fn emit_block_loop<'ctx>(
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
    out: PointerValue<'ctx>,
    block_base: IntValue<'ctx>,
    bs64: IntValue<'ctx>,
    inp: Option<PointerValue<'ctx>>,
) {
    let f32t = ctx.f32_type();
    let i32t = ctx.i32_type();
    let i64t = ctx.i64_type();
    let icheck = ctx.append_basic_block(func, "i.check");
    let ibody = ctx.append_basic_block(func, "i.body");
    let iinc = ctx.append_basic_block(func, "i.inc");
    let iend = ctx.append_basic_block(func, "i.end");
    // The counter slot is a STATIC alloca in `entry` (B3 / R23, cycle 34). The
    // render ABI calls this from inside its per-block loop (`b.body`), where an
    // `alloca` would grow the stack every block (wasm trapped at 48000/1/9000):
    // `entry_alloca` puts it after the entry's last alloca (`b`), exactly where
    // the hand-built osc~/dac~ builder puts it. The ctx ABI's `pdlang_process`
    // already calls this from its `entry`: built in place, unchanged.
    let in_entry = builder.get_insert_block() == func.get_first_basic_block();
    let i_slot = if in_entry {
        builder.build_alloca(i64t, "i").unwrap()
    } else {
        entry_alloca(builder, i64t, "i")
    };
    builder.build_store(i_slot, i64t.const_zero()).unwrap();
    // Cycle 64 (B70): an env~ message's stamp is the process() call's START + 1 ([Q1]:
    // hv_getCurrentSample = blockStartTimestamp), read once before the frame loop.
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
    builder.build_unconditional_branch(icheck).unwrap();

    builder.position_at_end(icheck);
    let i_cur = builder
        .build_load(i64t, i_slot, "i.cur")
        .unwrap()
        .into_int_value();
    let i_lt = builder
        .build_int_compare(IntPredicate::ULT, i_cur, bs64, "i.lt")
        .unwrap();
    builder.build_conditional_branch(i_lt, ibody, iend).unwrap();

    builder.position_at_end(ibody);
    // One fresh value-cache per sample: every node is lowered at most once this
    // sample and its value shared by all consumers (an osc~ advances its phase
    // once; a *~ feeding both dac~ inlets multiplies once). L then R, matching
    // the hand-built osc~/dac~ emission order for byte-identity on test-osc.pd.
    let mut cache: std::collections::HashMap<usize, FloatValue> = std::collections::HashMap::new();
    // Cycle 61 (B66): every reached `adc~` outlet reads `in[c * n + i]` (hvcc's processInline
    // layout, quotes adc-cycle61 [C3]) at the START of the sample, before any output store
    // ([C2]: the loads precede the signal functions), so an in-place host (in == out) is safe.
    if let Some(inp) = inp {
        for (key, c) in g.srp.adc_used.borrow().iter() {
            let base = builder
                .build_int_mul(i64t.const_int(*c as u64, false), bs64, "adc.base")
                .unwrap();
            let idx = builder.build_int_add(base, i_cur, "adc.idx").unwrap();
            let p = unsafe {
                builder
                    .build_in_bounds_gep(f32t, inp, &[idx], "adc.p")
                    .unwrap()
            };
            let v = builder
                .build_load(f32t, p, &format!("adc{}.v", c))
                .unwrap()
                .into_float_value();
            cache.insert(*key, v);
        }
    }
    // vd~ handles (cycle 33; empty without vd~).
    let vd_insts = dl.vd_insts();
    let vds = &vd_insts[..];
    // Per used table read by a vd~: the "mirror due" flag of this sample's write
    // (see the table write below), applied at the END of the sample.
    let mut mirror_due: Vec<(PointerValue<'ctx>, IntValue<'ctx>, IntValue<'ctx>)> = Vec::new();
    // The static loadbang event schedule (cycle 35, R26): hvcc delivers every
    // message with ts < t + 1 BEFORE computing sample t (Heavy_NAME.cpp:211-218),
    // so first apply every due dispatch in queue order, then run the line~ and
    // message-driven phasor~ kernels (pre-seeded into the memo), then now += 1.
    // Cycle 53: this sample's index, for the signal -> control kernels after the signal.
    let mut now_cur: Option<IntValue<'ctx>> = None;
    if let Some(cl) = ctl {
        let now_v = builder
            .build_load(i32t, cl.now, "ctl_now.v")
            .unwrap()
            .into_int_value();
        now_cur = Some(now_v);
        if let Some(t) = &cl.timed {
            // Cycle 52: deferred (`list store` `send`) events, at a block's first sample.
            if let Some(d) = &t.def {
                let first = builder
                    .build_int_compare(IntPredicate::EQ, i_cur, i64t.const_zero(), "tdv.i0")
                    .unwrap();
                emit_deferred_delivery(ctx, module, builder, func, t, d, now_v, first);
            }
            emit_timed_delivery(ctx, module, builder, func, t, now_v);
        }
        if let Some(q) = &cl.queue {
            emit_queue_delivery(ctx, builder, func, q, now_v);
            // Cycle 68 (w1-fm4, Rule E, quotes fm4-cycle68 [O4] [O5] [Q1]): a phase the queue set during this
            // sample's due messages lands in the oscillator's phase BEFORE the sample's phasor runs ([O6]: the output
            // is the current phase); the pending flag is cleared. (Before the k-rate osc~ kernels below.)
            for (slot, w) in q.phase_words.iter() {
                let fp = qwc(builder, q.base, *w + 1, "qphs.fp");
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
                let bits = builder
                    .build_load(i32t, qwc(builder, q.base, *w, "qphs.bp"), "qphs.b")
                    .unwrap()
                    .into_int_value();
                let pp = oscs[*slot].phase_ptr;
                let old = builder
                    .build_load(i32t, pp, "qphs.old")
                    .unwrap()
                    .into_int_value();
                let ph = builder
                    .build_select(set, bits, old, "qphs.ph")
                    .unwrap()
                    .into_int_value();
                builder.build_store(pp, ph).unwrap();
                builder.build_store(fp, f32t.const_zero()).unwrap();
            }
            // Cycle 59 (B67): the queue-driven signal cells, read AFTER this sample's due messages
            // (Heavy_NAME.cpp's per-sample loop, quotes paramsig-cycle59 [Q2]): a sig~ is
            // `__hv_varread_f` ([S2]), an osc~ the osc~ kernel with the cell's increment.
            for (node, w) in q.sig_words.iter() {
                let y = builder
                    .build_load(f32t, qwc(builder, q.base, *w, "qsig.p"), "qsig.v")
                    .unwrap()
                    .into_float_value();
                cache.insert(*node, y);
            }
            for (node, slot, w) in q.inc_words.iter() {
                let inc = builder
                    .build_load(i32t, qwc(builder, q.base, *w, "qosc.p"), "qosc_inc.v")
                    .unwrap()
                    .into_int_value();
                let y = osc_sample(
                    module,
                    builder,
                    fma_fn,
                    f32t,
                    i32t,
                    oscs[*slot].phase_ptr,
                    inc,
                );
                cache.insert(*node, y);
            }
            // Cycle 67 (w1-fm3, quotes fm3-cycle67 [P5]): a queue-driven phasor~ = __hv_phasor_k_f with the
            // cell's increment (read after this sample's due messages, [Q1]); no cosine stage.
            for (node, slot, w) in q.phasor_words.iter() {
                let inc = builder
                    .build_load(i32t, qwc(builder, q.base, *w, "qph.p"), "qph_inc.v")
                    .unwrap()
                    .into_int_value();
                let y = phasor_sample(builder, f32t, i32t, oscs[*slot].phase_ptr, inc);
                cache.insert(*node, y);
            }
            // Cycle 63 (B70): __hv_line_f HV_SIMD_NONE (quotes fire1-cycle63 [L5]) on a queue-driven
            // line~'s cells: out = (n < 0) ? t : x; n -= 1; x += m.
            for (node, w) in q.line_words.iter() {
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
                cache.insert(*node, y);
            }
            // Cycle 63 (B70): a queue-driven bp~'s coefficients, read after this sample's due messages
            // ([Q1], [B5]: __hv_biquad_k_f reads them from the struct every sample).
            for (node, w) in q.bp_words.iter() {
                for j in 0..3 {
                    let v = builder
                        .build_load(f32t, qwc(builder, q.base, *w + j, "qbp.p"), "qbp.v")
                        .unwrap()
                        .into_float_value();
                    cache.insert(bp_coef_key(*node, j), v);
                }
            }
            // Cycle 68 (w1-fm4, Rule D, [V1] [R2] [Q1]): a queue-driven lop~ / hip~'s gain and rpole coefficient,
            // read after this sample's due messages (the __var~f values hvcc's signal reads every sample).
            for (slot, w) in q.lop_words.iter() {
                for j in 0..2 {
                    let v = builder
                        .build_load(f32t, qwc(builder, q.base, *w + j, "qlop.p"), "qlop.v")
                        .unwrap()
                        .into_float_value();
                    cache.insert(lop_coef_key(*slot, j), v);
                }
            }
            // Cycle 69 (w1-fm5): a queue-driven vcf~'s three k-rate values (the __var~f values its *~ / min~ read
            // every sample, quotes fm5-cycle69 [V11]), after this sample's due messages ([Q1]).
            for (slot, w) in q.vcf_words.iter() {
                for j in 0..3 {
                    let v = builder
                        .build_load(f32t, qwc(builder, q.base, *w + j, "qvcf.p"), "qvcf.v")
                        .unwrap()
                        .into_float_value();
                    cache.insert(vcf_coef_key(*slot, j), v);
                }
            }
        }
        if cl.ndisp > 0 {
            let bcheck = ctx.append_basic_block(func, "ev.check");
            let bts = ctx.append_basic_block(func, "ev.ts");
            let bgo = ctx.append_basic_block(func, "ev.go");
            let bdone = ctx.append_basic_block(func, "ev.done");
            let nd = i32t.const_int(cl.ndisp as u64, false);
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
            let tsp = ctl_elem(builder, cl.sts, e, "ev.tsp");
            let tsv = builder
                .build_load(i32t, tsp, "ev.tsv")
                .unwrap()
                .into_int_value();
            let due = builder
                .build_int_compare(IntPredicate::ULE, tsv, now_v, "ev.due")
                .unwrap();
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
            let cases: Vec<_> = (0..cl.ndisp)
                .map(|k| {
                    (
                        i32t.const_int(k as u64, false),
                        ctx.append_basic_block(func, &format!("ev.d{}", k)),
                    )
                })
                .collect();
            builder.build_switch(d, bcheck, &cases).unwrap();
            for (k, (_, bb)) in cases.iter().enumerate() {
                builder.position_at_end(*bb);
                emit_rt_ops(builder, f32t, i32t, &cl.disp_ops[k], cl, oscs);
                builder.build_unconditional_branch(bcheck).unwrap();
            }
            builder.position_at_end(bdone);
        }
        for (li, (node, [np, xp, mp, tp])) in cl.lines.iter().enumerate() {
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
            cache.insert(*node, y);
        }
        for (node, slot, incp) in cl.kph.iter() {
            // __hv_phasor_k_f with the increment read from its cell.
            let inc = builder
                .build_load(i32t, *incp, "kph_inc.v")
                .unwrap()
                .into_int_value();
            let y = phasor_sample(builder, f32t, i32t, oscs[*slot].phase_ptr, inc);
            cache.insert(*node, y);
        }
        for (node, slot, incp) in cl.kosc.iter() {
            // Cycle 36: a message-driven osc~ = the osc~ kernel (phasor + cosine
            // polynomial, unchanged) with the increment read from its cell.
            let inc = builder
                .build_load(i32t, *incp, "kosc_inc.v")
                .unwrap()
                .into_int_value();
            let y = osc_sample(
                module,
                builder,
                fma_fn,
                f32t,
                i32t,
                oscs[*slot].phase_ptr,
                inc,
            );
            cache.insert(*node, y);
        }
        for (node, vp) in cl.sigs.iter() {
            // Cycle 36: `__hv_varread_f` of a message-driven sig~'s value.
            let y = builder
                .build_load(f32t, *vp, "ksig.v")
                .unwrap()
                .into_float_value();
            cache.insert(*node, y);
        }
        let now1 = builder
            .build_int_add(now_v, i32t.const_int(1, false), "ctl_now.next")
            .unwrap();
        builder.build_store(cl.now, now1).unwrap();
    }
    // Delayed r~ reads (cycle 23): load every var slot FIRST (hvcc schedules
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
        for (r, kind) in &g.srp.reads {
            if let ReadKind::Delayed(s) = kind {
                if let Some(slot) = g.var_sends.iter().position(|x| x == s) {
                    cache.insert(*r, loaded[slot]);
                }
            }
            // Cycle 38: the delayed per-throw reads of a catch~ sum.
            if let ReadKind::Mix(elems) = kind {
                for (i, (s, delayed)) in elems.iter().enumerate() {
                    if !*delayed {
                        continue;
                    }
                    if let Some(slot) = g.var_sends.iter().position(|x| x == s) {
                        cache.insert(catch_elem_key(*r, 2 * i), loaded[slot]);
                    }
                }
            }
        }
    }
    // Delay lines (cycle 32): hvcc's per-sample order (DelayPlan): readers that
    // feed their own writer first, then every table write, then the other
    // readers; each read is pre-seeded into the memo. Ring heads wrap at `size`
    // (`x + 1 == size ? 0 : x + 1`), reproducing hvcc's static timer resets.
    if !dl.tables.is_empty() {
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
            // SAFETY: 0 <= idx < size <= cap (init clamps), inside the buffer.
            unsafe { builder.build_in_bounds_gep(f32t, buf, &[idx], nm) }.unwrap()
        };
        let read = |k: usize, cache: &mut std::collections::HashMap<usize, FloatValue<'ctx>>| {
            let (rp, ti, _, node) = dl.readers[k];
            let (_, buf, size) = dl.tables[ti];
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
            cache.insert(node, v);
        };
        let write_table = |ti: usize,
                           cache: &mut std::collections::HashMap<usize, FloatValue<'ctx>>,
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
                input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, cache,
            );
            let (wp, buf, size) = dl.tables[ti];
            let w = builder
                .build_load(i32t, wp, &format!("del{}_w.v", ti))
                .unwrap()
                .into_int_value();
            let p = elem(buf, w, &format!("del{}_p", ti));
            builder.build_store(p, x).unwrap();
            if let Some(Some((th, _, _))) = dl.vt.get(ti) {
                // vd~ (cycle 33): `hTable_setHead(table, w + 1)` after the store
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
                for k in 0..dl.readers.len() {
                    if dl.readers[k].2 {
                        read(k, &mut cache);
                    }
                }
                for ti in 0..dl.inputs.len() {
                    write_table(ti, &mut cache, &mut mirror_due);
                }
                for k in 0..dl.readers.len() {
                    if !dl.readers[k].2 {
                        read(k, &mut cache);
                    }
                }
            }
            Some(seq) => {
                // Cycle 66 (B74 (b)): every read / write in hvcc's per-graph order; a vd~ is
                // evaluated (memoised) at its place, a delread~ loaded there; unreached ones skipped.
                let roots: Vec<&Signal> = g
                    .sig_l
                    .iter()
                    .chain(g.sig_r.iter())
                    .chain(dl.inputs.iter().flatten())
                    .chain(g.sig_snap.iter().flatten())
                    .chain(g.sig_thr.iter())
                    .chain(g.sig_env.iter().flatten())
                    .chain(g.var_inputs.iter())
                    .collect();
                for op in seq {
                    match op {
                        DelOp::Read(node) => {
                            if let Some(k) = dl.readers.iter().position(|r| r.3 == *node) {
                                read(k, &mut cache);
                            } else if let Some(s) = roots.iter().find_map(|r| r.find(*node)) {
                                eval_node(
                                    s, module, builder, fma_fn, f32t, i32t, oscs, lops, noises,
                                    vds, &mut cache,
                                );
                            }
                        }
                        DelOp::Write(pt) => {
                            if let Some(ti) = dl.plan_tables.iter().position(|t| t == pt) {
                                write_table(ti, &mut cache, &mut mirror_due);
                            }
                        }
                    }
                }
            }
        }
    }
    // hvcc's dac~ (HLangDac.py:41-56): each CONNECTED channel is one `__add~f`
    // whose inlet 0 is the (cascade-summed) signal and inlet 1 the output buffer
    // O<k>, zeroed every block (`__hv_zero_f`, Heavy_NAME.cpp:230-233), so the
    // stored sample is `s + 0.0f` (`__hv_add_f(s, O, O)`): a `-0.0` becomes
    // `+0.0` (R27, cycle 34). An unconnected dac~ inlet stores 0.0 (+0.0, hvcc
    // creates no add and stores the zeroed buffer).
    let zero_out = f32t.const_float(0.0);
    // L sample: evaluate the signal feeding dac~ inlet 0, store at idx_l.
    let sample_l = match g.sig_l {
        Some(sl) => {
            let s = eval_node(
                sl, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, &mut cache,
            );
            dac_accumulate(builder, f32t, s, "dac_l")
        }
        None => zero_out,
    };
    let idx_l = builder.build_int_add(block_base, i_cur, "idx_l").unwrap();
    store_at(builder, f32t, out, idx_l, sample_l);
    // R sample: evaluate the signal feeding dac~ inlet 1 (reusing any node
    // already lowered for L this sample), store at idx_r.
    let sample_r = match g.sig_r {
        Some(sr_sig) => {
            let s = eval_node(
                sr_sig, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, &mut cache,
            );
            dac_accumulate(builder, f32t, s, "dac_r")
        }
        None => zero_out,
    };
    let idx_r0 = builder.build_int_add(block_base, bs64, "idx_r0").unwrap();
    let idx_r = builder.build_int_add(idx_r0, i_cur, "idx_r").unwrap();
    store_at(builder, f32t, out, idx_r, sample_r);
    // Cycle 53 (w1-sigctl): the signal -> control objects, after this sample's messages and its
    // signal [O1]: hvcc runs __hv_sample_f / __hv_schmitt_f in the chunk's signal functions.
    if let (Some(cl), Some(now_v)) = (ctl, now_cur) {
        if let Some((t, sc)) = cl
            .timed
            .as_ref()
            .and_then(|t| t.sc.as_ref().map(|s| (t, s)))
        {
            let input =
                |sig: &Option<Signal>,
                 cache: &mut std::collections::HashMap<usize, FloatValue<'ctx>>| {
                    match sig {
                        Some(sg) => eval_node(
                            sg, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, cache,
                        ),
                        None => f32t.const_float(0.0), // no signal connection: hvcc's zero buffer
                    }
                };
            // Cycle 56: every `snapshot~`, in hvcc's signal-function order (SigCtl::snaps).
            for (k, (arm, vp)) in sc.snap.iter().copied().enumerate() {
                // __hv_sample_f [N2]: an armed read stores this sample and resets the slot.
                let v = input(&g.sig_snap[k], &mut cache);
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
                // __hv_schmitt_f, HV_SIMD_NONE [T4]: the counter decrements first; a triggered
                // schmitt below rVal (counter 0) rests -> outlet 1, an idle one at or above tVal
                // triggers -> outlet 0; the bang is stamped with this sample.
                let val = input(g.sig_thr, &mut cache);
                let c = builder
                    .build_load(i32t, th.cnt, "thr.c")
                    .unwrap()
                    .into_int_value();
                let pos = builder
                    .build_int_compare(IntPredicate::SGT, c, i32t.const_zero(), "thr.pos")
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
                        f32t.const_float(th.r_val as f64),
                        "thr.lt",
                    )
                    .unwrap();
                let ge = builder
                    .build_float_compare(
                        inkwell::FloatPredicate::OGE,
                        val,
                        f32t.const_float(th.t_val as f64),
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
                    .build_load(i32t, th.tk, "thr.tk.v")
                    .unwrap()
                    .into_int_value();
                let rk = builder
                    .build_load(i32t, th.rk, "thr.rk.v")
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
                builder.build_store(th.cnt, nc).unwrap();
                // The bang reaches each print of the outlet (`__cast_b` passes a bang), in order.
                for (fire, labels, nm) in
                    [(rest, &th.outs[1], "thr.r"), (trig, &th.outs[0], "thr.t")]
                {
                    if labels.is_empty() {
                        continue;
                    }
                    let bgo = ctx.append_basic_block(func, &format!("{}.go", nm));
                    let bnext = ctx.append_basic_block(func, &format!("{}.next", nm));
                    builder.build_conditional_branch(fire, bgo, bnext).unwrap();
                    builder.position_at_end(bgo);
                    for lab in labels {
                        let (f, lp, arr, n) =
                            print_call_args(module, lab, &[crate::control::MAtom::Bang]);
                        builder
                            .build_call(
                                f,
                                &[
                                    t.print_ctx.into(),
                                    lp.into(),
                                    now_v.into(),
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
    // Cycle 64 (B70): each queue-lowered env~ after this sample's signal (sEnv_process among the signal
    // functions, [E7]), in hvcc's signal order; a completed window queues its message (dispatched before
    // the NEXT sample, [Q2]).
    if let (Some(cl), Some(ts)) = (ctl, env_ts) {
        if let Some(q) = &cl.queue {
            for (k, (_, f)) in q.env_fns.iter().enumerate() {
                let x = match &g.sig_env[k] {
                    Some(sg) => eval_node(
                        sg, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds,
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
    // Cycle 67 (w1-fm3, Rule C): each queue-lowered snapshot~ after this sample's signal (__hv_sample_f among
    // the signal functions, quotes fm3-cycle67 [S2]), in hvcc's signal order: an armed one queues this sample's
    // input at ts = this sample + 1 (delivered before the NEXT sample, [Q1]).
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
    }
    // Delayed vars: evaluate each s~ input (memoised, once per sample) and
    // store it for the NEXT sample's read (hvcc's `__hv_varwrite_f`).
    for (i, input) in g.var_inputs.iter().enumerate() {
        let v = eval_node(
            input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, &mut cache,
        );
        builder.build_store(var_ptrs[i], v).unwrap();
    }
    // vd~ mirror slot (cycle 33): buf[size] = due ? buf[0] : buf[size].
    for (k, (buf, size, due)) in mirror_due.iter().enumerate() {
        // SAFETY: index 0 and `size` (<= cap) are inside the cap + 1 words.
        let p0 = unsafe {
            builder.build_in_bounds_gep(f32t, *buf, &[i32t.const_zero()], &format!("vdm{}_p0", k))
        }
        .unwrap();
        let pm =
            unsafe { builder.build_in_bounds_gep(f32t, *buf, &[*size], &format!("vdm{}_pm", k)) }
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
    builder.build_unconditional_branch(iinc).unwrap();

    builder.position_at_end(iinc);
    let i_next = builder
        .build_int_add(i_cur, i64t.const_int(1, false), "i.next")
        .unwrap();
    builder.build_store(i_slot, i_next).unwrap();
    builder.build_unconditional_branch(icheck).unwrap();

    builder.position_at_end(iend);
}

/// Ctx ABI tail (cycle 24, D48). The builder is at the end of `pdlang_init`,
/// after every state cell was allocated in ctx and initialised. This:
/// 1. stores every k-rate init constant (osc~/phasor~ inc; lop~ k, b; hip~ b, g;
///    bp~ b0, a1, a2) into its own ctx slot — the VALUES computed by the
///    unchanged init sequence above, so no arithmetic changes — and returns;
/// 2. emits `void pdlang_process(void* ctx, float* out, i32 n)`: re-derives every
///    slot pointer from its own `ctx` param, loads the constants once, then runs
///    the SAME per-sample body (`emit_block_loop`, block_base = 0, bs = n);
/// 3. emits `i32 pdlang_ctx_size(void)` returning the slot total (16-byte units).
#[allow(clippy::too_many_arguments)]
fn emit_ctx_process<'ctx>(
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
            let b = if f.kind.is_composite() {
                Some(store_const(f.b.into(), &format!("filt{}_b", i)))
            } else {
                None
            };
            let gg = f.g.map(|v| store_const(v.into(), &format!("filt{}_g", i)));
            // bp~'s sr-derived b0/a2 go to ctx slots; biquad~'s (cycle 31) are
            // compile-time constants and stay literals in pdlang_process.
            let bq = f.bq.as_ref().filter(|_| f.kind == FilterKind::Bp).map(|q| {
                (
                    store_const(q.b0.into(), &format!("filt{}_b0", i)),
                    store_const(q.a2.into(), &format!("filt{}_a2", i)),
                )
            });
            (k, b, gg, bq)
        })
        .collect();
    // Delay tables (cycle 32): the runtime `size` is a k-rate constant.
    let size_slots: Vec<usize> = dl
        .tables
        .iter()
        .enumerate()
        .map(|(i, t)| store_const(t.2.into(), &format!("del{}_size", i)))
        .collect();
    // vd~ (cycle 33): s1k once, then (SZ, SZ - 1) per table a vd~ reads.
    let s1k_slot: Option<usize> = dl.s1k.map(|v| store_const(v.into(), "vd_s1k"));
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
    // Cycle 35: signal-rate phasor~ f2sc (one value) and the control schedule's
    // sr-dependent constants. Emitted ONLY when present (additive layout).
    let f2sc_slot: Option<usize> = oscs
        .iter()
        .find_map(|o| o.f2sc)
        .map(|v| store_const(v.into(), "phs_f2sc"));
    let ctl_k_slots: Vec<usize> = ctl
        .map(|cl| {
            cl.k.iter()
                .enumerate()
                .map(|(i, v)| store_const((*v).into(), &format!("ctl_k{}", i)))
                .collect()
        })
        .unwrap_or_default();
    builder.build_return(None).unwrap();

    // 2. pdlang_process(ctx, out, n). Cycle 61 (B66): a patch with an `adc~` (hvcc numInputBuffers
    // > 0) gets `pdlang_process_in(ctx, in, out, n)` INSTEAD (the host must supply its input,
    // `in[c*n .. c*n+n)` = channel c + 1 for c < pdlang_num_inputs()); every other module keeps
    // the 3-argument `pdlang_process`, byte-identical.
    let ni = g.srp.num_inputs;
    let (pf, inp, out, n) = if ni > 0 {
        let fn_ty = voidt.fn_type(
            &[i8ptr.into(), f32ptr.into(), f32ptr.into(), i32t.into()],
            false,
        );
        let pf = module.add_function("pdlang_process_in", fn_ty, Some(Linkage::External));
        let inp = pf.get_nth_param(1).unwrap().into_pointer_value();
        inp.set_name("in");
        let out = pf.get_nth_param(2).unwrap().into_pointer_value();
        let n = pf.get_nth_param(3).unwrap().into_int_value();
        (pf, Some(inp), out, n)
    } else {
        let fn_ty = voidt.fn_type(&[i8ptr.into(), f32ptr.into(), i32t.into()], false);
        let pf = module.add_function("pdlang_process", fn_ty, Some(Linkage::External));
        let out = pf.get_nth_param(1).unwrap().into_pointer_value();
        let n = pf.get_nth_param(2).unwrap().into_int_value();
        (pf, None, out, n)
    };
    let entry = ctx.append_basic_block(pf, "entry");
    builder.position_at_end(entry);
    let pctx = pf.get_nth_param(0).unwrap().into_pointer_value();
    pctx.set_name("ctx");
    out.set_name("out");
    n.set_name("n");
    let pp: Vec<PointerValue> = st
        .slots
        .borrow()
        .iter()
        .map(|(_, name, _, off, _)| ctx_slot_ptr(builder, pctx, *off, name))
        .collect();
    let remap = |p: PointerValue<'ctx>| pp[st.index_of(p)];
    let load_f = |slot: usize, name: &str| -> FloatValue<'ctx> {
        builder
            .build_load(f32t, pp[slot], name)
            .unwrap()
            .into_float_value()
    };
    let f2sc_v: Option<FloatValue> = f2sc_slot.map(|sl| load_f(sl, "phs_f2sc.v"));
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
            f2sc: o.f2sc.and(f2sc_v),
        })
        .collect();
    let p_ctl: Option<CtlRt> = ctl.map(|cl| CtlRt {
        now: remap(cl.now),
        ev: remap(cl.ev),
        sts: if cl.ndisp > 0 {
            remap(cl.sts)
        } else {
            remap(cl.now)
        },
        ord: if cl.ndisp > 0 {
            remap(cl.ord)
        } else {
            remap(cl.now)
        },
        ndisp: cl.ndisp,
        disp_ops: cl.disp_ops.clone(),
        lines: cl
            .lines
            .iter()
            .map(|(n, c)| (*n, [remap(c[0]), remap(c[1]), remap(c[2]), remap(c[3])]))
            .collect(),
        kph: cl.kph.iter().map(|(n, s, p)| (*n, *s, remap(*p))).collect(),
        kosc: cl
            .kosc
            .iter()
            .map(|(n, s, p)| (*n, *s, remap(*p)))
            .collect(),
        sigs: cl.sigs.iter().map(|(n, p)| (*n, remap(*p))).collect(),
        timed: cl.timed.as_ref().map(|t| TimedRt {
            next: remap(t.next),
            n: remap(t.n),
            ts: remap(t.ts),
            tpl: remap(t.tpl),
            f: t.f.map(remap),
            nf: t.nf,
            templates: t.templates.clone(),
            print_ctx: pctx,
            def: t.def.as_ref().map(|d| DeferredRt {
                next: remap(d.next),
                n: remap(d.n),
                ts: remap(d.ts),
                tpl: remap(d.tpl),
                prev: remap(d.prev),
            }),
            // Cycle 53: the signal -> control cells.
            sc: t.sc.as_ref().map(|sc| SigCtlRt {
                acts: sc.acts.clone(),
                sig_cells: sc.sig_cells.iter().map(|(n, p)| (*n, remap(*p))).collect(),
                snap: sc
                    .snap
                    .iter()
                    .map(|(a, v)| (remap(*a), remap(*v)))
                    .collect(),
                thr: sc.thr.as_ref().map(|th| ThrRt {
                    state: remap(th.state),
                    cnt: remap(th.cnt),
                    tk: remap(th.tk),
                    rk: remap(th.rk),
                    t_val: th.t_val,
                    r_val: th.r_val,
                    outs: th.outs.clone(),
                }),
            }),
        }),
        queue: cl.queue.as_ref().map(|q| QueueRt {
            base: remap(q.base),
            run: q.run,
            print_ctx: pctx,
            send: q.send,
            params: q.params.clone(),
            cells_off: q.cells_off,
            sig_words: q.sig_words.clone(),
            inc_words: q.inc_words.clone(),
            phasor_words: q.phasor_words.clone(),
            line_words: q.line_words.clone(),
            bp_words: q.bp_words.clone(),
            lop_words: q.lop_words.clone(),
            vcf_words: q.vcf_words.clone(),
            phase_words: q.phase_words.clone(),
            env_fns: q.env_fns.clone(),
            snap_fns: q.snap_fns.clone(),
        }),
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
                // Cycle 69: compile-time constants only (valid in any function of the module).
                vc: f.vc,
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
    };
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
        inp,
    );
    builder.build_return(None).unwrap();

    // 3. pdlang_ctx_size().
    let sz_ty = i32t.fn_type(&[], false);
    let sf = module.add_function("pdlang_ctx_size", sz_ty, Some(Linkage::External));
    let entry = ctx.append_basic_block(sf, "entry");
    builder.position_at_end(entry);
    builder
        .build_return(Some(&i32t.const_int(st.ctx_size(), false)))
        .unwrap();

    // 3b. Cycle 61 (B66): `int32_t pdlang_num_inputs(void)` = hvcc's getNumInputChannels
    // (numInputBuffers, quotes adc-cycle61 [C6] [V4]), emitted only with `pdlang_process_in`.
    if ni > 0 {
        let nf = module.add_function("pdlang_num_inputs", sz_ty, Some(Linkage::External));
        let entry = ctx.append_basic_block(nf, "entry");
        builder.position_at_end(entry);
        builder
            .build_return(Some(&i32t.const_int(ni as u64, false)))
            .unwrap();
    }

    // 4. pdlang_ctx_max_sr() (cycle 32, D62 Option A): emitted only when the
    // patch has delay lines, so every other ctx module is byte-identical.
    if !dl.tables.is_empty() {
        let mf = module.add_function("pdlang_ctx_max_sr", sz_ty, Some(Linkage::External));
        let entry = ctx.append_basic_block(mf, "entry");
        builder.position_at_end(entry);
        builder
            .build_return(Some(&i32t.const_int(max_sr as u64, false)))
            .unwrap();
    }

    // 5. Cycle 54 (B60 step 1): `int32_t pdlang_send_message(ctx, hash, delay_ms, atoms, n)`, the
    // host message-input entry point (docs/STATE-ABI.md "Host message input"): emitted ONLY for a
    // patch with a host receiver, so every other ctx module is byte-identical.
    if let Some(cl) = ctl {
        if let Some(send) = cl.queue.as_ref().and_then(|q| q.send) {
            let f64t = ctx.f64_type();
            let fty = i32t.fn_type(
                &[
                    i8ptr.into(),
                    i32t.into(),
                    f64t.into(),
                    f32ptr.into(),
                    i32t.into(),
                ],
                false,
            );
            let mf = module.add_function("pdlang_send_message", fty, Some(Linkage::External));
            let entry = ctx.append_basic_block(mf, "entry");
            builder.position_at_end(entry);
            let c = mf.get_nth_param(0).unwrap().into_pointer_value();
            let off = |p: PointerValue<'ctx>| st.slots.borrow()[st.index_of(p)].3;
            let q = cl.queue.as_ref().expect("queue");
            let nowp = ctx_slot_ptr(builder, c, off(cl.now), "ctl_now");
            let base = ctx_slot_ptr(builder, c, off(q.base), "q_state");
            let now = builder
                .build_load(i32t, nowp, "now")
                .unwrap()
                .into_int_value();
            let r = builder
                .build_call(
                    send,
                    &[
                        base.into(),
                        now.into(),
                        mf.get_nth_param(1).unwrap().into(),
                        mf.get_nth_param(2).unwrap().into(),
                        mf.get_nth_param(3).unwrap().into(),
                        mf.get_nth_param(4).unwrap().into(),
                    ],
                    "r",
                )
                .unwrap()
                .try_as_basic_value()
                .basic()
                .unwrap();
            builder.build_return(Some(&r)).unwrap();
        }
        // 6. Cycle 58 (B60 step 3): `int32_t pdlang_param_info(int32_t index, pdlang_param_info_t
        // *info)`, the exported parameter descriptor (docs/STATE-ABI.md "Host parameters"):
        // emitted ONLY for a patch with an extern receive / send, so every other module is
        // byte-identical.
        if let Some(q) = cl.queue.as_ref() {
            if !q.params.is_empty() {
                build_param_info(module, builder, &q.params);
            }
        }
    }
}

/// Cycle 58 (B60 step 3): the descriptor function. hvcc's `getParameterInfo(index, info)`
/// (quotes [G4] [H1]) with the same field prefix {name, hash, type, min, max, default} and two
/// more strings {raw, type}; entries 0..k = hvcc's extern receivers in its order, then the out
/// parameters, then the out events (hvcc lists those only in its header enums, [G5]). Returns
/// the number of entries; `info == NULL` only counts; an index out of range fills hvcc's
/// "invalid parameter index" entry.
fn build_param_info<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    ps: &[crate::control::HostParam],
) {
    let c = module.get_context();
    let i32t = c.i32_type();
    let f32t = c.f32_type();
    let ptrt = c.ptr_type(AddressSpace::default());
    let st = c.struct_type(
        &[
            ptrt.into(),
            i32t.into(),
            i32t.into(),
            f32t.into(),
            f32t.into(),
            f32t.into(),
            ptrt.into(),
            ptrt.into(),
        ],
        false,
    );
    let fty = i32t.fn_type(&[i32t.into(), ptrt.into()], false);
    let f = module.add_function("pdlang_param_info", fty, Some(Linkage::External));
    let idx = f.get_nth_param(0).unwrap().into_int_value();
    let info = f.get_nth_param(1).unwrap().into_pointer_value();
    let count = i32t.const_int(ps.len() as u64, false);
    let entry = c.append_basic_block(f, "entry");
    let bfill = c.append_basic_block(f, "fill");
    let bnull = c.append_basic_block(f, "null");
    builder.position_at_end(entry);
    let isnull = builder.build_is_null(info, "isnull").unwrap();
    builder
        .build_conditional_branch(isnull, bnull, bfill)
        .unwrap();
    builder.position_at_end(bnull);
    builder.build_return(Some(&count)).unwrap();
    builder.position_at_end(bfill);
    let bdef = c.append_basic_block(f, "invalid");
    let cases: Vec<_> = (0..ps.len())
        .map(|i| {
            (
                i32t.const_int(i as u64, false),
                c.append_basic_block(f, "p"),
            )
        })
        .collect();
    builder.build_switch(idx, bdef, &cases).unwrap();
    let store = |name: &str, hash: u32, ty: u32, v: [f32; 3], raw: &str, vt: &str, tag: &str| {
        let s = |s: &str, nm: &str| {
            builder
                .build_global_string_ptr(s, nm)
                .unwrap()
                .as_pointer_value()
        };
        let fields: [inkwell::values::BasicValueEnum; 8] = [
            s(name, &format!("pi.{}.name", tag)).into(),
            i32t.const_int(hash as u64, false).into(),
            i32t.const_int(ty as u64, false).into(),
            f32t.const_float(v[0] as f64).into(),
            f32t.const_float(v[1] as f64).into(),
            f32t.const_float(v[2] as f64).into(),
            s(raw, &format!("pi.{}.raw", tag)).into(),
            s(vt, &format!("pi.{}.type", tag)).into(),
        ];
        for (k, x) in fields.iter().enumerate() {
            let p = builder
                .build_struct_gep(st, info, k as u32, "pi.f")
                .unwrap();
            builder.build_store(p, *x).unwrap();
        }
        builder.build_return(Some(&count)).unwrap();
    };
    for (i, (_, bb)) in cases.iter().enumerate() {
        builder.position_at_end(*bb);
        let p = &ps[i];
        store(
            &p.name,
            p.hash,
            p.ptype,
            [p.min, p.max, p.def],
            &p.raw,
            &p.vtype,
            &i.to_string(),
        );
    }
    builder.position_at_end(bdef);
    store("invalid parameter index", 0, 0, [0.0; 3], "", "", "x");
}

/// Build the `pdlang_render` module for a patch given as TEXT, by parsing it and
/// driving the single graph-walking pass (`build_module_from_graph`). Panics on a
/// parse/resolve error — callers pass a known-good in-scope patch (the gate / CLI
/// validate real input before this). This is the one entry the `*~` CLI
/// subcommands use.
pub fn build_module_from_text<'ctx>(ctx: &'ctx Context, name: &str, text: &str) -> Module<'ctx> {
    let patch =
        pdparse::parse_patch(text).unwrap_or_else(|e| panic!("patch failed to parse: {}", e));
    build_module_from_graph(ctx, name, &patch)
        .unwrap_or_else(|e| panic!("graph lowering failed: {}", e))
}

/// A numeric creation arg / message float as hvcc's C sees it (B27,
/// docs/DESIGN-args.md): hvcc prints `f"{float(text)}f"` (Python's shortest
/// repr) and the C compiler rounds that DECIMAL once to binary32. Every site that
/// turns an `Arg::Num` into f32 math goes through this, never `as f32` on the f64.
fn arg_f32(v: f64) -> f32 {
    crate::control::c_float_literal(v)
}

/// Cycle 42 (B38): does `osc~` node `node` have a SIGNAL edge into its
/// frequency inlet 0 (hvcc's `__phasor~f` form, HLangPhasor.reduce)? A source
/// whose class name ends in `~` carries a signal (the same test the osc~
/// refusal used since cycle 36).
fn osc_signal_driven(patch: &pdparse::Patch, node: usize) -> bool {
    patch.node(node).map(|n| n.name == "osc~").unwrap_or(false)
        && patch.edges.iter().any(|e| {
            e.dst_node == node
                && e.dst_inlet == 0
                && patch
                    .node(e.src_node)
                    .map(|n| n.name.ends_with('~'))
                    .unwrap_or(false)
        })
}

/// inc = (i32)(freq * (2^32 / sr)), computed in f64 then truncated — matches
/// hvcc `o->step.s = (hv_int32_t)(f*(HV_PHASOR_2_32/r))`.
fn freq_to_inc<'ctx>(
    builder: &Builder<'ctx>,
    f64t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    sr: FloatValue<'ctx>,
    two32: FloatValue<'ctx>,
    freq: f64,
) -> IntValue<'ctx> {
    let scale = builder.build_float_div(two32, sr, "two32_over_sr").unwrap();
    let f = f64t.const_float(freq);
    let prod = builder.build_float_mul(f, scale, "freq_scaled").unwrap();
    // C cast double->int32 is truncation toward zero (fptosi).
    builder
        .build_float_to_signed_int(prod, i32t, "inc")
        .unwrap()
}

/// Emit one sample of a phasor+polynomial oscillator, advancing `phase_ptr`.
/// Returns the f32 sample value. Reproduces hvcc exactly (SLICE0-OSC-NOTES §1-2).
fn osc_sample<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    fma_fn: inkwell::values::FunctionValue<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    phase_ptr: PointerValue<'ctx>,
    inc: IntValue<'ctx>,
) -> FloatValue<'ctx> {
    // phasor: p = bitcast<f32>((phase>>9)|0x3F800000) - 1.0
    let phase = builder
        .build_load(i32t, phase_ptr, "phase")
        .unwrap()
        .into_int_value();
    let shifted = builder
        .build_right_shift(phase, i32t.const_int(9, false), false, "phase_sh")
        .unwrap();
    let ored = builder
        .build_or(shifted, i32t.const_int(0x3F80_0000, false), "phase_or")
        .unwrap();
    let as_f32 = builder
        .build_bit_cast(ored, f32t, "phase_f")
        .unwrap()
        .into_float_value();
    let p = builder
        .build_float_sub(as_f32, f32t.const_float(1.0), "p")
        .unwrap();
    // advance: phase += inc (i32 add, wraps mod 2^32 == uint32 wrap)
    let phase_next = builder.build_int_add(phase, inc, "phase_next").unwrap();
    builder.build_store(phase_ptr, phase_next).unwrap();

    // y = |p - 0.5| - 0.25
    let pm = builder
        .build_float_sub(p, f32t.const_float(0.5), "pm")
        .unwrap();
    let absf = fabs_f32(module, builder, f32t, pm);
    let y = builder
        .build_float_sub(absf, f32t.const_float(0.25), "y")
        .unwrap();
    // x = y * 2*pi
    let x = builder
        .build_float_mul(y, f32t.const_float(TWO_PI), "x")
        .unwrap();
    // x2 = x*x ; x3 = x*x2 ; x5 = x3*x2
    let x2 = builder.build_float_mul(x, x, "x2").unwrap();
    let x3 = builder.build_float_mul(x, x2, "x3").unwrap();
    let x5 = builder.build_float_mul(x3, x2, "x5").unwrap();
    // s = fma(x3, c3, x) ; s = fma(x5, c5, s)   -- true FMAs (llvm.fma.f32)
    let c3 = f32t.const_float(C3);
    let c5 = f32t.const_float(C5);
    let s1 = builder
        .build_call(fma_fn, &[x3.into(), c3.into(), x.into()], "s1")
        .unwrap()
        .try_as_basic_value()
        .basic()
        .unwrap()
        .into_float_value();
    let s2 = builder
        .build_call(fma_fn, &[x5.into(), c5.into(), s1.into()], "s2")
        .unwrap()
        .try_as_basic_value()
        .basic()
        .unwrap()
        .into_float_value();
    s2
}

/// Emit one sample of a standalone `phasor~` (hvcc `__hv_phasor_k_f`,
/// `HV_SIMD_NONE`): `out = bitcast<f32>((phase>>9)|0x3F800000) - 1.0f;
/// phase += inc;` — output BEFORE advance, i32 add wrapping mod 2^32 like the
/// C `hv_uint32_t += hv_int32_t`. Deliberately a SEPARATE emitter from
/// `osc_sample` (same bit-trick, but factoring it out would rename/reorder
/// osc~'s SSA values and break test-osc.pd byte-identity — D41). The value
/// names carry a `ph_` prefix so a phasor~ ramp is distinguishable in the IR.
/// No polynomial, no fma, 0 fast-math (C2).
fn phasor_sample<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    phase_ptr: PointerValue<'ctx>,
    inc: IntValue<'ctx>,
) -> FloatValue<'ctx> {
    let phase = builder
        .build_load(i32t, phase_ptr, "ph_phase")
        .unwrap()
        .into_int_value();
    let shifted = builder
        .build_right_shift(phase, i32t.const_int(9, false), false, "ph_sh")
        .unwrap();
    let ored = builder
        .build_or(shifted, i32t.const_int(0x3F80_0000, false), "ph_or")
        .unwrap();
    let as_f32 = builder
        .build_bit_cast(ored, f32t, "ph_f")
        .unwrap()
        .into_float_value();
    let out = builder
        .build_float_sub(as_f32, f32t.const_float(1.0), "ph_out")
        .unwrap();
    let next = builder.build_int_add(phase, inc, "ph_next").unwrap();
    builder.build_store(phase_ptr, next).unwrap();
    out
}

/// Emit a call to a two-operand f32 LLVM intrinsic (`llvm.maxnum.f32` /
/// `llvm.minnum.f32`), declaring it lazily the same way `llvm.fma.f32` /
/// `llvm.fabs.f32` are declared. Used to lower `max~`/`min~` to the exact LLVM
/// equivalent of hvcc's `fmaxf`/`fminf` (C1) — a real intrinsic call, NOT an
/// `fcmp`+`select`. No fast-math flags (C2).
fn build_fp_binop_intrinsic<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    intrinsic: &str,
    a: FloatValue<'ctx>,
    b: FloatValue<'ctx>,
    name: &str,
) -> FloatValue<'ctx> {
    let func = module.get_function(intrinsic).unwrap_or_else(|| {
        let ty = f32t.fn_type(&[f32t.into(), f32t.into()], false);
        module.add_function(intrinsic, ty, None)
    });
    builder
        .build_call(func, &[a.into(), b.into()], name)
        .unwrap()
        .try_as_basic_value()
        .basic()
        .unwrap()
        .into_float_value()
}

/// floorf via llvm.floor.f32 — matches hvcc's `__hv_floor_f` → `hv_floor_f` →
/// `floorf` (HV_SIMD_NONE). Declared lazily, exactly like `llvm.fabs.f32`, so a
/// module with no wrap~ declares nothing new (test-osc.pd IR byte-identical).
fn floor_f32<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    v: FloatValue<'ctx>,
) -> FloatValue<'ctx> {
    let floor_fn = module.get_function("llvm.floor.f32").unwrap_or_else(|| {
        let ty = f32t.fn_type(&[f32t.into()], false);
        module.add_function("llvm.floor.f32", ty, None)
    });
    builder
        .build_call(floor_fn, &[v.into()], "floor")
        .unwrap()
        .try_as_basic_value()
        .basic()
        .unwrap()
        .into_float_value()
}

/// fabsf via llvm.fabs.f32 — matches hvcc's `fabsf` (SLICE0-OSC-NOTES §2).
fn fabs_f32<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    v: FloatValue<'ctx>,
) -> FloatValue<'ctx> {
    let fabs_fn = module.get_function("llvm.fabs.f32").unwrap_or_else(|| {
        let ty = f32t.fn_type(&[f32t.into()], false);
        module.add_function("llvm.fabs.f32", ty, None)
    });
    builder
        .build_call(fabs_fn, &[v.into()], "absf")
        .unwrap()
        .try_as_basic_value()
        .basic()
        .unwrap()
        .into_float_value()
}

/// A unary f32 intrinsic call (cycle 27, `Signal::Unary`): `llvm.fabs.f32` /
/// `llvm.exp.f32` / `llvm.sqrt.f32`, declared lazily (a module without the
/// object declares nothing new, so existing IR is byte-identical). No flags.
fn unary_f32<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    intrinsic: &str,
    v: FloatValue<'ctx>,
) -> FloatValue<'ctx> {
    let func = module.get_function(intrinsic).unwrap_or_else(|| {
        let ty = f32t.fn_type(&[f32t.into()], false);
        module.add_function(intrinsic, ty, None)
    });
    builder
        .build_call(func, &[v.into()], "unop")
        .unwrap()
        .try_as_basic_value()
        .basic()
        .unwrap()
        .into_float_value()
}

/// hvcc's C literal `1.442695040888963f` (HvMath.h:101) rounded once to
/// binary32 = 0x3FB8AA3B (the `log2_family_ir_shape` test parses the literal).
const LOG2_K: f32 = f32::from_bits(0x3FB8_AA3B);

/// hvcc's `__log2~f` HV_SIMD_NONE (cycle 41, B33, docs/DESIGN-log2.md §3):
/// `1.442695040888963f * logf(x)`. A call to the external libm `logf` (the
/// target libc resolves it at link time: glibc native, wasi-libc wasm, newlib
/// thumbv7em), marked `nobuiltin` at the call site so LLVM neither constant-
/// folds it with the host's math, nor vectorises it through a veclib, nor
/// rewrites it to `llvm.log.f32`; then ONE plain `fmul` by the binary32
/// constant 0x3FB8AA3B, constant first as in the C. No fast-math flag (C2).
fn log2_f32<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    v: FloatValue<'ctx>,
) -> FloatValue<'ctx> {
    let func = module.get_function("logf").unwrap_or_else(|| {
        let ty = f32t.fn_type(&[f32t.into()], false);
        module.add_function("logf", ty, Some(Linkage::External))
    });
    let call = builder.build_call(func, &[v.into()], "logf").unwrap();
    let nb = module.get_context().create_enum_attribute(
        inkwell::attributes::Attribute::get_named_enum_kind_id("nobuiltin"),
        0,
    );
    call.add_attribute(inkwell::attributes::AttributeLoc::Function, nb);
    let l = call
        .try_as_basic_value()
        .basic()
        .unwrap()
        .into_float_value();
    builder
        .build_float_mul(f32t.const_float(LOG2_K.into()), l, "log2")
        .unwrap()
}

/// Cycle 57 (w1-cyclone2, D-OP1): a call to the external libm float function `name`
/// (`sinf` .. `atanhf`, `atan2f`) with `args`, resolved by the target libc at link time
/// (glibc native, wasi-libc wasm, newlib thumbv7em) — the same functions hvcc's
/// HV_SIMD_NONE C calls (HvUtils.h:238-250). Marked `nobuiltin` at the call site (as
/// `log2_f32`'s `logf`) so LLVM neither constant-folds it with the host's maths nor
/// rewrites it; declared lazily (a module without these objects declares nothing new).
fn libm_call_f32<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    name: &str,
    args: &[FloatValue<'ctx>],
) -> FloatValue<'ctx> {
    let func = module.get_function(name).unwrap_or_else(|| {
        let params: Vec<inkwell::types::BasicMetadataTypeEnum> =
            args.iter().map(|_| f32t.into()).collect();
        let ty = f32t.fn_type(&params, false);
        module.add_function(name, ty, Some(Linkage::External))
    });
    let argv: Vec<inkwell::values::BasicMetadataValueEnum> =
        args.iter().map(|a| (*a).into()).collect();
    let call = builder.build_call(func, &argv, name).unwrap();
    let nb = module.get_context().create_enum_attribute(
        inkwell::attributes::Attribute::get_named_enum_kind_id("nobuiltin"),
        0,
    );
    call.add_attribute(inkwell::attributes::AttributeLoc::Function, nb);
    call.try_as_basic_value()
        .basic()
        .unwrap()
        .into_float_value()
}

/// store `val` to `base[idx]` (f32).
fn store_at<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    base: PointerValue<'ctx>,
    idx: IntValue<'ctx>,
    val: FloatValue<'ctx>,
) {
    let gep = unsafe { builder.build_gep(f32t, base, &[idx], "gep").unwrap() };
    builder.build_store(gep, val).unwrap();
}

/// hvcc's `dac~` output accumulation for ONE connected channel (R27, cycle 34):
/// `O = 0.0f; O = s + O` (`__hv_zero_f(VOf(O))` then `__hv_add_f(VIf(s),
/// VIf(O), VOf(O))`, HvMath.h:27-37 / 385-395, HV_SIMD_NONE `bIn0 + bIn1`), i.e.
/// `fadd s, +0.0` with `s` the cascade-summed fan-in as operand 0. A plain
/// `fadd` with NO fast-math flag: without `nsz` LLVM may not fold `x + +0.0`,
/// so a `-0.0` sample is stored as `+0.0`, exactly as hvcc's.
fn dac_accumulate<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    s: FloatValue<'ctx>,
    name: &str,
) -> FloatValue<'ctx> {
    builder
        .build_float_add(s, f32t.const_float(0.0), name)
        .unwrap()
}

/// A STATIC stack slot (B3 / R23, cycle 34): an `alloca` of `ty` inserted in
/// the ENTRY block of the function the builder is in, right after the entry's
/// last `alloca` (at the very top of `entry` if there is none yet), wherever the
/// builder itself currently is. Every render-ABI slot is created through this,
/// so all allocas form one contiguous run at the top of `entry`: never inside a
/// loop (no per-block stack growth), and never behind an entry-block `select`
/// that codegen-prepare expands into blocks (an alloca after the split is a
/// DYNAMIC alloca to ISel). The builder's own position is unchanged.
fn entry_alloca<'ctx, T: inkwell::types::BasicType<'ctx>>(
    builder: &Builder<'ctx>,
    ty: T,
    name: &str,
) -> PointerValue<'ctx> {
    let entry = builder
        .get_insert_block()
        .and_then(|b| b.get_parent())
        .and_then(|f| f.get_first_basic_block())
        .expect("builder is inside a function with an entry block");
    let eb = entry.get_context().create_builder();
    let mut last_alloca = None;
    let mut cur = entry.get_first_instruction();
    while let Some(ins) = cur {
        if ins.get_opcode() == inkwell::values::InstructionOpcode::Alloca {
            last_alloca = Some(ins);
        }
        cur = ins.get_next_instruction();
    }
    let at = match last_alloca {
        Some(a) => a.get_next_instruction(),
        None => entry.get_first_instruction(),
    };
    match at {
        Some(i) => eb.position_before(&i),
        None => eb.position_at_end(entry),
    }
    eb.build_alloca(ty, name).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cycle-10 scalar-`*~` patch: `osc~ 440 → *~ 0.5 → dac~` (both dac~
    /// inlets fed by the `*~`). hvcc compiles the SAME patch as the parity
    /// reference. Now lowered through the single graph-walking pass.
    const TEST_MUL_PD: &str = "#N canvas 0 0 300 200 10;\n\
        #X obj 23 21 osc~ 440;\n\
        #X obj 23 51 *~ 0.5;\n\
        #X obj 23 81 dac~;\n\
        #X connect 0 0 1 0;\n\
        #X connect 1 0 2 0;\n\
        #X connect 1 0 2 1;\n";

    /// The NEW cycle-11 two-signal `*~` patch: `osc~ 440 → *~ ← osc~ 110`, the
    /// product to both dac~ inlets. The `*~` has NO creation arg — both its
    /// inlets are signals. This is the form cycle 10 rejected as a hard error;
    /// the graph walk expresses it naturally. hvcc compiles the same patch.
    const TEST_MUL2_PD: &str = "#N canvas 0 0 300 200 10;\n\
        #X obj 23 21 osc~ 440;\n\
        #X obj 120 21 osc~ 110;\n\
        #X obj 23 51 *~;\n\
        #X obj 23 81 dac~;\n\
        #X connect 0 0 2 0;\n\
        #X connect 1 0 2 1;\n\
        #X connect 2 0 3 0;\n\
        #X connect 2 0 3 1;\n";

    /// The cycle-12 scalar-`+~` patch: `osc~ 440 → +~ 0.5 → dac~` (both dac~
    /// inlets fed by the `+~`). The sibling of `TEST_MUL_PD`; a plain `fadd`
    /// with a constant. hvcc compiles the SAME patch as the parity reference.
    const TEST_ADD_PD: &str = "#N canvas 0 0 300 200 10;\n\
        #X obj 23 21 osc~ 440;\n\
        #X obj 23 51 +~ 0.5;\n\
        #X obj 23 81 dac~;\n\
        #X connect 0 0 1 0;\n\
        #X connect 1 0 2 0;\n\
        #X connect 1 0 2 1;\n";

    /// The cycle-12 two-signal `+~` patch: `osc~ 440 → +~ ← osc~ 110`, the sum
    /// to both dac~ inlets. The sibling of `TEST_MUL2_PD`: the `+~` has NO
    /// creation arg — both its inlets are signals — so it lowers to a plain
    /// `fadd` of two oscillator samples. hvcc compiles the same patch.
    const TEST_ADD2_PD: &str = "#N canvas 0 0 300 200 10;\n\
        #X obj 23 21 osc~ 440;\n\
        #X obj 120 21 osc~ 110;\n\
        #X obj 23 51 +~;\n\
        #X obj 23 81 dac~;\n\
        #X connect 0 0 2 0;\n\
        #X connect 1 0 2 1;\n\
        #X connect 2 0 3 0;\n\
        #X connect 2 0 3 1;\n";

    /// The cycle-13 scalar-`-~` patch: `osc~ 440 → -~ 0.5 → dac~`. The
    /// NON-COMMUTATIVE sibling of `TEST_ADD_PD`; a plain `fsub` with a constant
    /// (`osc − 0.5`, NOT `0.5 − osc`). hvcc compiles the SAME patch.
    const TEST_SUB_PD: &str = "#N canvas 0 0 300 200 10;\n\
        #X obj 23 21 osc~ 440;\n\
        #X obj 23 51 -~ 0.5;\n\
        #X obj 23 81 dac~;\n\
        #X connect 0 0 1 0;\n\
        #X connect 1 0 2 0;\n\
        #X connect 1 0 2 1;\n";

    /// The cycle-13 two-signal `-~` patch: `osc~ 440 − osc~ 110 → dac~`. The
    /// `-~` has NO creation arg — both inlets are signals — so it lowers to a
    /// plain `fsub` of two oscillator samples. ORDER matters: inlet 0 (osc~ 440)
    /// is the minuend, inlet 1 (osc~ 110) the subtrahend. hvcc compiles it.
    const TEST_SUB2_PD: &str = "#N canvas 0 0 300 200 10;\n\
        #X obj 23 21 osc~ 440;\n\
        #X obj 120 21 osc~ 110;\n\
        #X obj 23 51 -~;\n\
        #X obj 23 81 dac~;\n\
        #X connect 0 0 2 0;\n\
        #X connect 1 0 2 1;\n\
        #X connect 2 0 3 0;\n\
        #X connect 2 0 3 1;\n";

    /// The cycle-13 scalar-`/~` patch: `osc~ 440 → /~ 2.0 → dac~`. The
    /// NON-COMMUTATIVE sibling; a plain guarded `fdiv` (`osc / 2.0`). The
    /// constant divisor 2.0 is never zero, so the divide-by-zero guard is inert
    /// here but present. hvcc compiles the SAME patch.
    const TEST_DIV_PD: &str = "#N canvas 0 0 300 200 10;\n\
        #X obj 23 21 osc~ 440;\n\
        #X obj 23 51 /~ 2.0;\n\
        #X obj 23 81 dac~;\n\
        #X connect 0 0 1 0;\n\
        #X connect 1 0 2 0;\n\
        #X connect 1 0 2 1;\n";

    /// The cycle-13 two-signal `/~` patch: `osc~ 440 / osc~ 110 → dac~`. Both
    /// inlets are signals — a plain guarded `fdiv` of two oscillator samples.
    /// ORDER matters: inlet 0 (osc~ 440) is the dividend, inlet 1 (osc~ 110) the
    /// divisor. The divisor osc~ 110 CROSSES ZERO, so the divide-by-zero guard
    /// (matching hvcc's `(d!=0)?q:0`) is exercised. hvcc compiles it.
    const TEST_DIV2_PD: &str = "#N canvas 0 0 300 200 10;\n\
        #X obj 23 21 osc~ 440;\n\
        #X obj 120 21 osc~ 110;\n\
        #X obj 23 51 /~;\n\
        #X obj 23 81 dac~;\n\
        #X connect 0 0 2 0;\n\
        #X connect 1 0 2 1;\n\
        #X connect 2 0 3 0;\n\
        #X connect 2 0 3 1;\n";

    /// The cycle-14 `sig~ → dac~` patch: `sig~ 0.25 → dac~` (a constant 0.25 to
    /// BOTH output channels). `sig~` is a SOURCE node with NO signal inlet and
    /// NO phase accumulator — just the creation-arg constant. hvcc compiles the
    /// SAME patch (`sig~`/`__var_k~f`) as the parity reference.
    const TEST_SIG_PD: &str = "#N canvas 0 0 300 200 10;\n\
        #X obj 23 21 sig~ 0.25;\n\
        #X obj 23 81 dac~;\n\
        #X connect 0 0 1 0;\n\
        #X connect 0 0 1 1;\n";

    /// The cycle-14 `sig~`-into-a-binop patch: `osc~ 440 × sig~ 0.5 → dac~`. The
    /// signal-×-signal `*~` where ONE operand (inlet 1) is a `sig~` source
    /// instead of a scalar creation arg — proving `sig~` genuinely composes as a
    /// signal source into another signal object's inlet, resolved as the "second
    /// signal" exactly like a second `osc~`. hvcc compiles the SAME patch.
    /// Parse: [0]osc~440 [1]sig~0.5 [2]*~ [3]dac~; edges 0:0->2:0 (left signal),
    /// 1:0->2:1 (right = sig~ source), 2:0->3:0, 2:0->3:1.
    const TEST_SIG_MUL_PD: &str = "#N canvas 0 0 300 200 10;\n\
        #X obj 23 21 osc~ 440;\n\
        #X obj 120 21 sig~ 0.5;\n\
        #X obj 23 51 *~;\n\
        #X obj 23 81 dac~;\n\
        #X connect 0 0 2 0;\n\
        #X connect 1 0 2 1;\n\
        #X connect 2 0 3 0;\n\
        #X connect 2 0 3 1;\n";

    /// A no-arg `sig~ → dac~`: hvcc defaults the constant to 0 (all zeros). Used
    /// to prove pdlang matches that no-arg default.
    const TEST_SIG_NOARG_PD: &str = "#N canvas 0 0 300 200 10;\n\
        #X obj 23 21 sig~;\n\
        #X obj 23 81 dac~;\n\
        #X connect 0 0 1 0;\n\
        #X connect 0 0 1 1;\n";

    // ===================== CYCLE 15: max~ and min~ =========================

    /// The NEW cycle-15 two-signal `max~` patch: `osc~ 440 max~ osc~ 110 → dac~`
    /// (the per-sample maximum of two oscillators to both dac~ inlets). The
    /// `max~` has NO creation arg — both its inlets are signals — so it lowers to
    /// a two-operand `llvm.maxnum.f32` call. hvcc compiles the SAME patch
    /// (`max~` → `SignalMath` max → `fmaxf` on the `HV_SIMD_NONE` path).
    const TEST_MAX2_PD: &str = "#N canvas 0 0 300 200 10;\n\
        #X obj 23 21 osc~ 440;\n\
        #X obj 120 21 osc~ 110;\n\
        #X obj 23 51 max~;\n\
        #X obj 23 81 dac~;\n\
        #X connect 0 0 2 0;\n\
        #X connect 1 0 2 1;\n\
        #X connect 2 0 3 0;\n\
        #X connect 2 0 3 1;\n";

    /// The NEW cycle-15 two-signal `min~` patch: `osc~ 440 min~ osc~ 110 → dac~`.
    /// The sibling of `TEST_MAX2_PD`; lowers to a two-operand `llvm.minnum.f32`
    /// call. hvcc compiles the SAME patch (`min~` → `fminf`).
    const TEST_MIN2_PD: &str = "#N canvas 0 0 300 200 10;\n\
        #X obj 23 21 osc~ 440;\n\
        #X obj 120 21 osc~ 110;\n\
        #X obj 23 51 min~;\n\
        #X obj 23 81 dac~;\n\
        #X connect 0 0 2 0;\n\
        #X connect 1 0 2 1;\n\
        #X connect 2 0 3 0;\n\
        #X connect 2 0 3 1;\n";

    /// The NEW cycle-15 scalar `max~ 0` patch: `osc~ 440 → max~ 0 → dac~`, a
    /// half-wave rectifier (clamp the oscillator at 0 from below). hvcc compiles
    /// the SAME patch (`max~ 0` → `__max~f`/`SignalMath` max with the scalar 0).
    const TEST_MAX_SCALAR_PD: &str = "#N canvas 0 0 300 200 10;\n\
        #X obj 23 21 osc~ 440;\n\
        #X obj 23 51 max~ 0;\n\
        #X obj 23 81 dac~;\n\
        #X connect 0 0 1 0;\n\
        #X connect 1 0 2 0;\n\
        #X connect 1 0 2 1;\n";

    /// The NEW cycle-15 scalar `min~ 0` patch: `osc~ 440 → min~ 0 → dac~`, the
    /// sibling clamp (clamp the oscillator at 0 from above). hvcc compiles it.
    const TEST_MIN_SCALAR_PD: &str = "#N canvas 0 0 300 200 10;\n\
        #X obj 23 21 osc~ 440;\n\
        #X obj 23 51 min~ 0;\n\
        #X obj 23 81 dac~;\n\
        #X connect 0 0 1 0;\n\
        #X connect 1 0 2 0;\n\
        #X connect 1 0 2 1;\n";

    fn build_from_text<'c>(ctx: &'c Context, name: &str, text: &str) -> Module<'c> {
        let patch = pdparse::parse_patch(text).expect("patch must parse");
        build_module_from_graph(ctx, name, &patch).expect("graph must lower")
    }

    /// Byte-identity anchor for `test-osc.pd` (replaces the cycle-11 comparison
    /// with the hand-built osc~/dac~ builder, deleted in cycle 43): the graph
    /// walk, emitted to wasm32 exactly as `render-emit-mul-wasm` does, prints
    /// the committed `harness/evidence/pdlang_render_wasm.ll` byte for byte.
    /// That ref was re-baselined in cycle 43 from the hand-built builder's
    /// output with only the module name changed
    /// (`harness/evidence/mainclean-cycle43/`).
    #[test]
    fn graph_walk_test_osc_matches_committed_wasm_ref() {
        crate::init_all_targets();
        let ctx = Context::create();
        let m = build_from_text(&ctx, "pdlang_graph", TEST_OSC_PD);
        let out = std::env::temp_dir().join(format!("pdlang_osc_ref_{}.o", std::process::id()));
        crate::emit_object_for_triple(&m, &out, "wasm32-unknown-unknown", "generic", "")
            .expect("wasm emit");
        let _ = std::fs::remove_file(&out);
        assert_eq!(
            m.print_to_string().to_string(),
            include_str!("../../harness/evidence/pdlang_render_wasm.ll"),
            "graph-walk IR for test-osc.pd must equal the committed wasm ref"
        );
    }

    /// `*~` is recognised by the parser as a lowerable `NodeKind::Object` with
    /// its scalar creation arg, and the graph walk lowers the scalar-`*~` chain
    /// from the parse (C6: the numbers come from the patch, not literals).
    #[test]
    fn scalar_mul_lowers_from_parse() {
        let ctx = Context::create();
        let patch = pdparse::parse_patch(TEST_MUL_PD).expect("mul patch must parse");
        // the `*~` node is a lowerable Object carrying its scalar arg.
        let mul = patch
            .nodes
            .iter()
            .find(|n| n.name == "*~")
            .expect("*~ node");
        assert_eq!(
            mul.kind,
            pdparse::NodeKind::Object,
            "*~ is a lowerable Object"
        );
        assert_eq!(
            mul.args,
            vec![pdparse::Arg::Num(0.5)],
            "*~ carries its scalar"
        );
        // it lowers through the single pass to valid IR with pdlang_render.
        let module = build_module_from_graph(&ctx, "test_mul", &patch).expect("lowers");
        assert!(
            module.verify().is_ok(),
            "scalar *~ module invalid IR: {:?}",
            module.verify().err().map(|e| e.to_string())
        );
        let f = module
            .get_function("pdlang_render")
            .expect("pdlang_render must be defined");
        assert_eq!(f.count_params(), 4);
    }

    /// CYCLE 11 CAPABILITY: the two-signal `*~` (`osc~ * osc~`, no scalar arg) —
    /// a hard error in cycle 10 — now lowers through the graph walk to valid IR.
    /// Two oscillators (two phase slots) feed the two signal inlets of `*~`, and
    /// their product reaches dac~.
    #[test]
    fn two_signal_mul_lowers_through_graph_walk() {
        let ctx = Context::create();
        let patch = pdparse::parse_patch(TEST_MUL2_PD).expect("two-signal mul must parse");
        let module = build_module_from_graph(&ctx, "test_mul2", &patch)
            .expect("two-signal *~ must lower through the graph walk");
        assert!(
            module.verify().is_ok(),
            "two-signal *~ module invalid IR: {:?}",
            module.verify().err().map(|e| e.to_string())
        );
        let ir = module.print_to_string().to_string();
        // two oscillators -> two phase accumulators.
        assert!(ir.contains("%phase_l"), "first osc~ phase slot");
        assert!(ir.contains("%phase_r"), "second osc~ phase slot");
        // the `*~` is a plain fmul of two SIGNALS (both operands are %s2-class
        // SSA values, not a float constant) — no scalar constant multiply.
        assert!(
            ir.contains("fmul float %s2"),
            "two-signal *~ multiplies two oscillator samples (fmul of two SSA values)"
        );
        let f = module.get_function("pdlang_render").expect("pdlang_render");
        assert_eq!(f.count_params(), 4);
    }

    /// C2: every path the single pass emits carries ZERO fast-math flags — the
    /// `*~` is the plain `build_float_mul`, the osc~ kernel the existing true-FMA
    /// one. Checked on BOTH the scalar and the two-signal forms.
    #[test]
    fn graph_walk_has_no_fast_math() {
        let ctx = Context::create();
        for (name, pd) in [
            ("scalar_mul", TEST_MUL_PD),
            ("two_signal_mul", TEST_MUL2_PD),
            ("scalar_add", TEST_ADD_PD),
            ("two_signal_add", TEST_ADD2_PD),
            ("scalar_sub", TEST_SUB_PD),
            ("two_signal_sub", TEST_SUB2_PD),
            ("scalar_div", TEST_DIV_PD),
            ("two_signal_div", TEST_DIV2_PD),
            ("scalar_max", TEST_MAX_SCALAR_PD),
            ("two_signal_max", TEST_MAX2_PD),
            ("scalar_min", TEST_MIN_SCALAR_PD),
            ("two_signal_min", TEST_MIN2_PD),
        ] {
            let ir = build_from_text(&ctx, "c2", pd)
                .print_to_string()
                .to_string();
            for flag in ["fast", "reassoc", "contract", "afn", "nnan", "ninf"] {
                assert!(
                    !ir.contains(flag),
                    "C2 violation: fast-math flag `{}` in {} IR",
                    flag,
                    name
                );
            }
            assert!(
                ir.contains("llvm.fma.f32"),
                "osc~ must use true llvm.fma.f32 ({})",
                name
            );
            // The binop lowers to its OWN op: `*~`->fmul, `+~`->fadd, `-~`->fsub,
            // `/~`->fdiv (wrapped in a divide-by-zero select), `max~`->the
            // llvm.maxnum.f32 intrinsic, `min~`->llvm.minnum.f32 (NOT arithmetic,
            // NOT an fcmp+select).
            let op = if name.contains("add") {
                "fadd float"
            } else if name.contains("sub") {
                "fsub float"
            } else if name.contains("div") {
                "fdiv float"
            } else if name.contains("max") {
                "llvm.maxnum.f32"
            } else if name.contains("min") {
                "llvm.minnum.f32"
            } else {
                "fmul float"
            };
            assert!(ir.contains(op), "binop must lower to `{}` ({})", op, name);
        }
    }

    /// The scalar is LIVE in codegen (C6 negative control): changing the `*~`
    /// scalar MUST change the emitted IR. If the scalar were ignored this would
    /// wrongly stay identical.
    #[test]
    fn mul_scalar_is_live_in_codegen() {
        let ctx = Context::create();
        let half = build_from_text(&ctx, "m", TEST_MUL_PD)
            .print_to_string()
            .to_string();
        let quarter_pd = TEST_MUL_PD.replace("*~ 0.5", "*~ 0.25");
        let quarter = build_from_text(&ctx, "m", &quarter_pd)
            .print_to_string()
            .to_string();
        assert_ne!(
            half, quarter,
            "changing the *~ scalar must change the IR (scalar is live)"
        );
    }

    /// The two-signal and scalar forms produce DIFFERENT IR — the graph walk
    /// genuinely expresses two signal inlets, not a scalar in disguise (the exact
    /// failure mode Task 11.1 warns against).
    #[test]
    fn two_signal_differs_from_scalar() {
        let ctx = Context::create();
        let scalar = build_from_text(&ctx, "m", TEST_MUL_PD)
            .print_to_string()
            .to_string();
        let two_signal = build_from_text(&ctx, "m", TEST_MUL2_PD)
            .print_to_string()
            .to_string();
        assert_ne!(
            scalar, two_signal,
            "two-signal *~ must differ from scalar *~ (a second oscillator + fmul of two signals)"
        );
    }

    /// CYCLE 12 CAPABILITY: `+~` is lowered through the graph walk and emits a
    /// plain `fadd` (the sibling of `*~`'s fmul), 0 fast-math. Checked on both
    /// the scalar `+~ 0.5` and the two-signal `osc~ + osc~` forms.
    #[test]
    fn add_emits_fadd_through_graph_walk() {
        let ctx = Context::create();
        // scalar +~ 0.5 -> `fadd float %s, 5.0e-01`
        let scalar_ir = build_from_text(&ctx, "add_s", TEST_ADD_PD)
            .print_to_string()
            .to_string();
        assert!(
            scalar_ir.contains("fadd float"),
            "+~ must lower to a plain fadd"
        );
        assert!(
            scalar_ir.contains("5.000000e-01"),
            "scalar +~ 0.5 must add the constant 0.5"
        );
        assert!(
            !scalar_ir.contains("fmul float %s2, 5.000000e-01")
                && !scalar_ir.contains("fmul float 5.000000e-01"),
            "scalar +~ must be an add, not a multiply by the scalar"
        );
        // two-signal +~ -> `fadd float %sL, %sR` (both SSA signal values)
        let two_ir = build_from_text(&ctx, "add_2", TEST_ADD2_PD)
            .print_to_string()
            .to_string();
        assert!(
            two_ir.contains("fadd float %s2"),
            "two-signal +~ must add two oscillator samples (fadd of two SSA values)"
        );
        assert!(two_ir.contains("%phase_l"), "first osc~ phase slot");
        assert!(two_ir.contains("%phase_r"), "second osc~ phase slot");
        // both produce valid IR with the pdlang_render entry.
        for pd in [TEST_ADD_PD, TEST_ADD2_PD] {
            let m = build_from_text(&ctx, "add_v", pd);
            assert!(
                m.verify().is_ok(),
                "+~ module invalid IR: {:?}",
                m.verify().err().map(|e| e.to_string())
            );
            assert_eq!(
                m.get_function("pdlang_render")
                    .expect("pdlang_render")
                    .count_params(),
                4
            );
        }
    }

    /// The two-signal and scalar `+~` forms produce DIFFERENT IR — the graph
    /// walk genuinely expresses two signal inlets for `+~`, not a scalar in
    /// disguise (mirrors `two_signal_differs_from_scalar` for `*~`).
    #[test]
    fn two_signal_add_differs_from_scalar() {
        let ctx = Context::create();
        let scalar = build_from_text(&ctx, "m", TEST_ADD_PD)
            .print_to_string()
            .to_string();
        let two_signal = build_from_text(&ctx, "m", TEST_ADD2_PD)
            .print_to_string()
            .to_string();
        assert_ne!(
            scalar, two_signal,
            "two-signal +~ must differ from scalar +~ (a second oscillator + fadd of two signals)"
        );
    }

    /// `+~` and `*~` of the same shape emit DIFFERENT IR — the dispatch arm
    /// genuinely chooses `fadd` vs `fmul` from the parsed object class, not a
    /// shared op. (Scalar forms: `+~ 0.5` vs `*~ 0.5`.)
    #[test]
    fn add_differs_from_mul() {
        let ctx = Context::create();
        let add = build_from_text(&ctx, "m", TEST_ADD_PD)
            .print_to_string()
            .to_string();
        let mul = build_from_text(&ctx, "m", TEST_MUL_PD)
            .print_to_string()
            .to_string();
        assert_ne!(add, mul, "+~ (fadd) must emit different IR from *~ (fmul)");
        assert!(add.contains("fadd float") && !add.contains("fmul float %s2, 5"));
        assert!(mul.contains("fmul float"));
    }

    /// The `+~` scalar is LIVE in codegen (C6 negative control): changing the
    /// `+~` scalar MUST change the emitted IR.
    #[test]
    fn add_scalar_is_live_in_codegen() {
        let ctx = Context::create();
        let half = build_from_text(&ctx, "m", TEST_ADD_PD)
            .print_to_string()
            .to_string();
        let quarter_pd = TEST_ADD_PD.replace("+~ 0.5", "+~ 0.25");
        let quarter = build_from_text(&ctx, "m", &quarter_pd)
            .print_to_string()
            .to_string();
        assert_ne!(
            half, quarter,
            "changing the +~ scalar must change the IR (scalar is live)"
        );
    }

    // ===================== CYCLE 13: -~ and /~ =============================

    /// CYCLE 13 CAPABILITY: `-~` lowers through the graph walk and emits a plain
    /// `fsub` (the non-commutative sibling of `*~`/`+~`), 0 fast-math. Checked
    /// on both the scalar `-~ 0.5` and the two-signal `osc~ - osc~` forms.
    #[test]
    fn sub_emits_fsub_through_graph_walk() {
        let ctx = Context::create();
        // scalar -~ 0.5 -> `fsub float %s, 5.0e-01`
        let scalar_ir = build_from_text(&ctx, "sub_s", TEST_SUB_PD)
            .print_to_string()
            .to_string();
        assert!(
            scalar_ir.contains("fsub float"),
            "-~ must lower to a plain fsub"
        );
        assert!(
            scalar_ir.contains("5.000000e-01"),
            "scalar -~ 0.5 must subtract the constant 0.5"
        );
        // two-signal -~ -> `fsub float %sL, %sR` (both SSA signal values)
        let two_ir = build_from_text(&ctx, "sub_2", TEST_SUB2_PD)
            .print_to_string()
            .to_string();
        assert!(
            two_ir.contains("fsub float %s2"),
            "two-signal -~ must subtract two oscillator samples (fsub of two SSA values)"
        );
        assert!(two_ir.contains("%phase_l"), "first osc~ phase slot");
        assert!(two_ir.contains("%phase_r"), "second osc~ phase slot");
        for pd in [TEST_SUB_PD, TEST_SUB2_PD] {
            let m = build_from_text(&ctx, "sub_v", pd);
            assert!(
                m.verify().is_ok(),
                "-~ module invalid IR: {:?}",
                m.verify().err().map(|e| e.to_string())
            );
            assert_eq!(
                m.get_function("pdlang_render")
                    .expect("pdlang_render")
                    .count_params(),
                4
            );
        }
    }

    /// CYCLE 13 CAPABILITY: `/~` lowers through the graph walk and emits a plain
    /// `fdiv` WRAPPED in hvcc's divide-by-zero guard (an `fcmp oeq … 0` + a
    /// `select`), 0 fast-math. Checked on scalar `/~ 2.0` and two-signal forms.
    #[test]
    fn div_emits_fdiv_through_graph_walk() {
        let ctx = Context::create();
        // scalar /~ 2.0 -> `fdiv float %s, 2.0e+00`
        let scalar_ir = build_from_text(&ctx, "div_s", TEST_DIV_PD)
            .print_to_string()
            .to_string();
        assert!(
            scalar_ir.contains("fdiv float"),
            "/~ must lower to a plain fdiv"
        );
        assert!(
            scalar_ir.contains("2.000000e+00"),
            "scalar /~ 2.0 must divide by the constant 2.0"
        );
        // the divide-by-zero guard (matches hvcc `(d!=0)?q:0`) is emitted as a
        // `select`. For a CONSTANT non-zero divisor (2.0) LLVM constant-folds the
        // `fcmp oeq 2.0, 0.0` to `false`, so the printed form is
        // `select i1 false, float 0.0, float %div` — the guard is present but
        // proven inert at compile time (correct: 2.0 is never zero). The live
        // `fcmp oeq` is exercised in the two-signal form (div_has_hvcc_… test).
        assert!(
            scalar_ir.contains("select i1"),
            "/~ must carry hvcc's divide-by-zero guard (a select): {}",
            scalar_ir
        );
        // two-signal /~ -> `fdiv float %sL, %sR` (both SSA signal values)
        let two_ir = build_from_text(&ctx, "div_2", TEST_DIV2_PD)
            .print_to_string()
            .to_string();
        assert!(
            two_ir.contains("fdiv float %s2"),
            "two-signal /~ must divide two oscillator samples (fdiv of two SSA values)"
        );
        assert!(two_ir.contains("%phase_l"), "first osc~ phase slot");
        assert!(two_ir.contains("%phase_r"), "second osc~ phase slot");
        assert!(
            two_ir.contains("fcmp oeq float") && two_ir.contains("select i1"),
            "two-signal /~ must carry the divide-by-zero guard"
        );
        for pd in [TEST_DIV_PD, TEST_DIV2_PD] {
            let m = build_from_text(&ctx, "div_v", pd);
            assert!(
                m.verify().is_ok(),
                "/~ module invalid IR: {:?}",
                m.verify().err().map(|e| e.to_string())
            );
            assert_eq!(
                m.get_function("pdlang_render")
                    .expect("pdlang_render")
                    .count_params(),
                4
            );
        }
    }

    /// The two-signal and scalar `-~` forms produce DIFFERENT IR — the graph
    /// walk genuinely expresses two signal inlets for `-~`, not a scalar in
    /// disguise (mirrors `two_signal_differs_from_scalar`).
    #[test]
    fn two_signal_sub_differs_from_scalar() {
        let ctx = Context::create();
        let scalar = build_from_text(&ctx, "m", TEST_SUB_PD)
            .print_to_string()
            .to_string();
        let two_signal = build_from_text(&ctx, "m", TEST_SUB2_PD)
            .print_to_string()
            .to_string();
        assert_ne!(
            scalar, two_signal,
            "two-signal -~ must differ from scalar -~ (a second oscillator + fsub of two signals)"
        );
    }

    /// The two-signal and scalar `/~` forms produce DIFFERENT IR.
    #[test]
    fn two_signal_div_differs_from_scalar() {
        let ctx = Context::create();
        let scalar = build_from_text(&ctx, "m", TEST_DIV_PD)
            .print_to_string()
            .to_string();
        let two_signal = build_from_text(&ctx, "m", TEST_DIV2_PD)
            .print_to_string()
            .to_string();
        assert_ne!(
            scalar, two_signal,
            "two-signal /~ must differ from scalar /~ (a second oscillator + fdiv of two signals)"
        );
    }

    /// The FOUR elementary arithmetic binops emit FOUR DISTINCT ops — the
    /// dispatch arm genuinely chooses `fmul`/`fadd`/`fsub`/`fdiv` from the parsed
    /// object class, not a shared op. (Scalar forms of the same osc~→bin→dac~
    /// shape.) Extends `add_differs_from_mul` to the whole family.
    #[test]
    fn four_binops_emit_distinct_ops() {
        let ctx = Context::create();
        let mul = build_from_text(&ctx, "m", TEST_MUL_PD)
            .print_to_string()
            .to_string();
        let add = build_from_text(&ctx, "m", TEST_ADD_PD)
            .print_to_string()
            .to_string();
        let sub = build_from_text(&ctx, "m", TEST_SUB_PD)
            .print_to_string()
            .to_string();
        let div = build_from_text(&ctx, "m", TEST_DIV_PD)
            .print_to_string()
            .to_string();
        // each carries its own op.
        assert!(mul.contains("fmul float"), "*~ emits fmul");
        assert!(add.contains("fadd float"), "+~ emits fadd");
        assert!(sub.contains("fsub float"), "-~ emits fsub");
        assert!(div.contains("fdiv float"), "/~ emits fdiv");
        // and the four IRs are pairwise distinct (distinct dispatch).
        let all = [&mul, &add, &sub, &div];
        for i in 0..all.len() {
            for j in (i + 1)..all.len() {
                assert_ne!(all[i], all[j], "binop IRs {} and {} must differ", i, j);
            }
        }
    }

    /// `/~` divide-by-zero MATCHES hvcc (C1): hvcc's `__hv_div_f` scalar path is
    /// `(bIn1 != 0.0f) ? (bIn0/bIn1) : 0.0f`, so pdlang wraps the fdiv in an
    /// `fcmp oeq …, 0` + `select` yielding 0 on a zero divisor. The guard must
    /// be present; a bare fdiv would diverge where the divisor crosses zero.
    #[test]
    fn div_has_hvcc_divide_by_zero_guard() {
        let ctx = Context::create();
        let ir = build_from_text(&ctx, "m", TEST_DIV2_PD)
            .print_to_string()
            .to_string();
        assert!(ir.contains("fdiv float"), "the division itself (fdiv)");
        assert!(
            ir.contains("fcmp oeq float"),
            "the zero test (fcmp oeq against 0) — hvcc's `bIn1 != 0`"
        );
        assert!(
            ir.contains("select i1"),
            "the select that yields 0 on a zero divisor — hvcc's `? q : 0`"
        );
    }

    /// The `-~`/`/~` scalars are LIVE in codegen (C6 negative control): changing
    /// the creation arg MUST change the emitted IR.
    #[test]
    fn sub_div_scalars_are_live_in_codegen() {
        let ctx = Context::create();
        let sub_half = build_from_text(&ctx, "m", TEST_SUB_PD)
            .print_to_string()
            .to_string();
        let sub_q = build_from_text(&ctx, "m", &TEST_SUB_PD.replace("-~ 0.5", "-~ 0.25"))
            .print_to_string()
            .to_string();
        assert_ne!(sub_half, sub_q, "changing the -~ scalar must change the IR");
        let div_two = build_from_text(&ctx, "m", TEST_DIV_PD)
            .print_to_string()
            .to_string();
        let div_four = build_from_text(&ctx, "m", &TEST_DIV_PD.replace("/~ 2.0", "/~ 4.0"))
            .print_to_string()
            .to_string();
        assert_ne!(
            div_two, div_four,
            "changing the /~ scalar must change the IR"
        );
    }

    /// A `/~` with no scalar arg AND no signal on inlet 1 is an honest hard error, never a silent guess
    /// (C6). Cycle 59: an arg-less `-~` is pd2hv's k = 0.0 (paramsig-cycle59 [P1]), hv2ir's `f_` identity
    /// ([V2]): it lowers exactly as `-~ 0`.
    #[test]
    fn sub_div_with_no_second_operand_is_error() {
        let ctx = Context::create();
        let pd = |class: &str| {
            format!(
                "#N canvas 0 0 300 200 10;\n\
                 #X obj 23 21 osc~ 440;\n\
                 #X obj 23 51 {};\n\
                 #X obj 23 81 dac~;\n\
                 #X connect 0 0 1 0;\n\
                 #X connect 1 0 2 0;\n\
                 #X connect 1 0 2 1;\n",
                class
            )
        };
        let patch = pdparse::parse_patch(&pd("/~")).expect("parses");
        let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
        assert!(
            err.contains("no signal on inlet 1") || err.contains("no connection into"),
            "/~: {}",
            err
        );
        let ir = |c: &str| {
            let p = pdparse::parse_patch(&pd(c)).expect("parses");
            let m = build_module_from_graph(&ctx, "m", &p).expect("lowers");
            m.print_to_string().to_string()
        };
        assert_eq!(ir("-~"), ir("-~ 0"));
    }

    /// Cycle 59: an arg-less `+~` with nothing on inlet 1 is pd2hv's k = 0.0 (paramsig-cycle59 [P1]),
    /// hv2ir's `f_` identity ([V2] lines 101-126): it lowers exactly as `+~ 0` (before cycle 59: refused).
    #[test]
    fn add_with_no_second_operand_is_error() {
        // osc~ 440 -> +~ (no arg), second inlet left unfed.
        let pd = |c: &str| {
            format!(
                "#N canvas 0 0 300 200 10;\n\
                 #X obj 23 21 osc~ 440;\n\
                 #X obj 23 51 {};\n\
                 #X obj 23 81 dac~;\n\
                 #X connect 0 0 1 0;\n\
                 #X connect 1 0 2 0;\n\
                 #X connect 1 0 2 1;\n",
                c
            )
        };
        let ctx = Context::create();
        let ir = |c: &str| {
            let p = pdparse::parse_patch(&pd(c)).expect("parses");
            let m = build_module_from_graph(&ctx, "m", &p).expect("lowers");
            m.print_to_string().to_string()
        };
        assert_eq!(ir("+~"), ir("+~ 0"));
    }

    /// A `*~` with no scalar arg AND no signal on inlet 1 is an honest hard
    /// error, never a silent guess (C6).
    #[test]
    fn mul_with_no_second_operand_is_error() {
        // osc~ 440 -> *~ (no arg), second inlet left unfed.
        let pd = "#N canvas 0 0 300 200 10;\n\
            #X obj 23 21 osc~ 440;\n\
            #X obj 23 51 *~;\n\
            #X obj 23 81 dac~;\n\
            #X connect 0 0 1 0;\n\
            #X connect 1 0 2 0;\n\
            #X connect 1 0 2 1;\n";
        let ctx = Context::create();
        let patch = pdparse::parse_patch(pd).expect("parses");
        let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
        assert!(
            err.contains("no signal on inlet 1") || err.contains("no connection into"),
            "{}",
            err
        );
    }

    // ===================== CYCLE 14: sig~ ==================================

    /// CYCLE 14 CAPABILITY: `sig~` lowers through the graph walk as a constant
    /// SOURCE — it emits a plain `ConstantFP` (`float 2.5e-01` for `sig~ 0.25`),
    /// NOT a kernel call, NOT an arithmetic op, and carries NO phase accumulator
    /// (unlike `osc~`). A pure `sig~ → dac~` chain has NO `%phase` slot and no
    /// `llvm.fma`/`osc` math at all.
    #[test]
    fn sig_emits_constant_float_not_kernel() {
        let ctx = Context::create();
        let ir = build_from_text(&ctx, "sig", TEST_SIG_PD)
            .print_to_string()
            .to_string();
        // the constant 0.25 is present as an f32 literal stored to the output…
        assert!(
            ir.contains("2.500000e-01"),
            "sig~ 0.25 must emit the constant 0.25 as a ConstantFP:\n{}",
            ir
        );
        // …and a pure sig~ -> dac~ chain uses NO oscillator machinery: no phase
        // accumulator, no osc~ kernel call. sig~ is a leaf constant, not osc~.
        assert!(
            !ir.contains("%phase"),
            "a pure sig~ -> dac~ chain must have NO phase accumulator (sig~ is stateless)"
        );
        // The `llvm.fma.f32` DECLARATION is always emitted by the builder, but a
        // pure sig~ chain must never CALL it (no osc~ kernel runs).
        assert!(
            !ir.contains("call float @llvm.fma.f32"),
            "a pure sig~ -> dac~ chain must NOT call the osc~ FMA kernel"
        );
        // and sig~ emits no arithmetic op by itself (it is a plain constant).
        for op in ["fmul float", "fadd float", "fsub float", "fdiv float"] {
            assert!(
                !ir.contains(op),
                "a pure sig~ -> dac~ chain must emit no `{}` (sig~ is a constant source)",
                op
            );
        }
        let m = build_from_text(&ctx, "sig_v", TEST_SIG_PD);
        assert!(
            m.verify().is_ok(),
            "sig~ module invalid IR: {:?}",
            m.verify().err().map(|e| e.to_string())
        );
        assert_eq!(
            m.get_function("pdlang_render")
                .expect("pdlang_render")
                .count_params(),
            4
        );
    }

    /// `sig~` with NO creation arg defaults to the constant 0.0 — matching
    /// hvcc's `sig~` (heavy `var`/`__var_k~f` with k=0, which emits all zeros).
    /// The emitted IR stores `float 0.0...` to both output channels and carries
    /// no other non-zero constant / arithmetic (a constant-0 source).
    #[test]
    fn sig_no_arg_defaults_to_zero() {
        let ctx = Context::create();
        let ir = build_from_text(&ctx, "sig0", TEST_SIG_NOARG_PD)
            .print_to_string()
            .to_string();
        // The stored sample value is 0.0 (printed as `0.000000e+00`).
        assert!(
            ir.contains("store float 0.000000e+00"),
            "no-arg sig~ must emit a constant 0.0 to the output (hvcc default):\n{}",
            ir
        );
        // No other (non-zero) signal constant appears and no arithmetic op runs.
        assert!(
            !ir.contains("2.500000e-01") && !ir.contains("5.000000e-01"),
            "no-arg sig~ must not carry a non-zero signal constant"
        );
        // And the no-arg form differs from the 0.25 form (the arg is LIVE).
        let ir_025 = build_from_text(&ctx, "sig025", TEST_SIG_PD)
            .print_to_string()
            .to_string();
        assert_ne!(
            ir, ir_025,
            "changing the sig~ creation arg must change the IR (the constant is live)"
        );
    }

    /// CYCLE 14 KEY BAR: a `sig~` output feeds a binop inlet and resolves as the
    /// SECOND SIGNAL — exactly as a second `osc~` does. In `osc~ 440 * sig~ 0.5`,
    /// the `*~` is a two-signal `fmul` whose right operand is the `sig~`
    /// constant (0.5), NOT a scalar creation arg folded into the `*~`. The `*~`
    /// node carries no creation arg, so the right operand comes from inlet 1 =
    /// the sig~ source. There is exactly ONE oscillator (ONE phase slot): the
    /// sig~ adds no phase accumulator.
    #[test]
    fn sig_feeds_binop_as_second_signal() {
        let ctx = Context::create();
        let patch = pdparse::parse_patch(TEST_SIG_MUL_PD).expect("sig*osc patch must parse");
        // The `*~` has NO creation arg — its right operand is the sig~ SIGNAL.
        let mul = patch
            .nodes
            .iter()
            .find(|n| n.name == "*~")
            .expect("*~ node");
        assert!(
            mul.args.is_empty(),
            "the *~ must have no scalar arg (its second operand is the sig~ signal)"
        );
        let ir = build_module_from_graph(&ctx, "sigmul", &patch)
            .expect("sig~-into-binop must lower")
            .print_to_string()
            .to_string();
        // The multiply is a two-operand fmul and the sig~ constant 0.5 is the
        // right operand reaching the binop (the `*~` carries no 0.5 arg itself).
        assert!(ir.contains("fmul float"), "the *~ emits an fmul");
        assert!(
            ir.contains("5.000000e-01"),
            "the sig~ 0.5 constant must reach the binop as its operand:\n{}",
            ir
        );
        // Exactly ONE oscillator: the left operand is osc~ 440 (one phase slot);
        // sig~ is a stateless constant, so it adds no second phase accumulator.
        assert!(ir.contains("%phase_l"), "the osc~ 440 phase slot");
        assert!(
            !ir.contains("%phase_r"),
            "sig~ must NOT allocate a phase accumulator (only the one osc~ has one)"
        );
        assert!(
            ir.contains("llvm.fma.f32"),
            "the osc~ 440 operand still uses the true FMA kernel"
        );
        let m = build_module_from_graph(&ctx, "sigmul_v", &patch).expect("lowers");
        assert!(
            m.verify().is_ok(),
            "sig~-into-binop module invalid IR: {:?}",
            m.verify().err().map(|e| e.to_string())
        );
    }

    /// `sig~` is DISTINCT from the `osc~` source: `sig~ 0.25 → dac~` and
    /// `osc~ 0.25 → dac~` (nonsensical freq, but valid shape) emit different IR
    /// — the sig~ path is a bare constant with no phase/FMA, the osc~ path the
    /// full phasor+poly kernel. Proves sig~ is not silently treated as an osc~.
    #[test]
    fn sig_is_distinct_from_osc() {
        let ctx = Context::create();
        let sig_ir = build_from_text(&ctx, "s", TEST_SIG_PD)
            .print_to_string()
            .to_string();
        // Same topology but an osc~ 0.25 source instead of sig~ 0.25.
        let osc_pd = TEST_SIG_PD.replace("sig~ 0.25", "osc~ 0.25");
        let osc_ir = build_from_text(&ctx, "o", &osc_pd)
            .print_to_string()
            .to_string();
        assert_ne!(
            sig_ir, osc_ir,
            "sig~ 0.25 must emit different IR from osc~ 0.25 (constant vs phasor kernel)"
        );
        // Positive discriminators: sig~ has no phase/FMA call; osc~ has both.
        assert!(!sig_ir.contains("%phase") && !sig_ir.contains("call float @llvm.fma.f32"));
        assert!(osc_ir.contains("%phase") && osc_ir.contains("call float @llvm.fma.f32"));
    }

    /// C2: the sig~ paths carry ZERO fast-math flags (a plain ConstantFP has no
    /// flags; the sig~-into-binop path keeps the plain fmul + true-FMA osc~).
    #[test]
    fn sig_has_no_fast_math() {
        let ctx = Context::create();
        for (name, pd) in [("sig", TEST_SIG_PD), ("sig_mul", TEST_SIG_MUL_PD)] {
            let ir = build_from_text(&ctx, "c2sig", pd)
                .print_to_string()
                .to_string();
            for flag in ["fast", "reassoc", "contract", "afn", "nnan", "ninf"] {
                assert!(
                    !ir.contains(flag),
                    "C2 violation: fast-math flag `{}` in {} IR",
                    flag,
                    name
                );
            }
        }
    }

    // ===================== CYCLE 15: max~ and min~ =========================

    /// CYCLE 15 CAPABILITY: `max~` lowers through the graph walk to a call to the
    /// `llvm.maxnum.f32` intrinsic (= hvcc's `fmaxf`), NOT an `fcmp`+`select` or
    /// an arithmetic op (C1 match-hvcc). Checked on both the scalar `max~ 0` and
    /// the two-signal `osc~ max~ osc~` forms.
    #[test]
    fn max_emits_maxnum_through_graph_walk() {
        let ctx = Context::create();
        // scalar max~ 0 -> `call float @llvm.maxnum.f32(float %s, float 0.0)`
        let scalar_ir = build_from_text(&ctx, "max_s", TEST_MAX_SCALAR_PD)
            .print_to_string()
            .to_string();
        assert!(
            scalar_ir.contains("call float @llvm.maxnum.f32"),
            "max~ must lower to a call to llvm.maxnum.f32:\n{}",
            scalar_ir
        );
        // it is NOT an fcmp+select and NOT an arithmetic op (C1). (The osc~
        // kernel itself legitimately uses fsub/fmul/fadd for the phasor+poly
        // math; the C1 risk is the max~ node being lowered as a compare-select
        // instead of the intrinsic, so that is what we forbid.)
        assert!(
            !scalar_ir.contains("fcmp ogt") && !scalar_ir.contains("fcmp olt"),
            "max~ must NOT be an fcmp compare-select (C1): use the intrinsic"
        );
        // two-signal max~ -> the intrinsic call on two SSA signal operands.
        let two_ir = build_from_text(&ctx, "max_2", TEST_MAX2_PD)
            .print_to_string()
            .to_string();
        assert!(
            two_ir.contains("call float @llvm.maxnum.f32(float %s2"),
            "two-signal max~ must call llvm.maxnum.f32 on two oscillator samples:\n{}",
            two_ir
        );
        assert!(two_ir.contains("%phase_l"), "first osc~ phase slot");
        assert!(two_ir.contains("%phase_r"), "second osc~ phase slot");
        for pd in [TEST_MAX_SCALAR_PD, TEST_MAX2_PD] {
            let m = build_from_text(&ctx, "max_v", pd);
            assert!(
                m.verify().is_ok(),
                "max~ module invalid IR: {:?}",
                m.verify().err().map(|e| e.to_string())
            );
            assert_eq!(
                m.get_function("pdlang_render")
                    .expect("pdlang_render")
                    .count_params(),
                4
            );
        }
    }

    /// CYCLE 15 CAPABILITY: `min~` lowers to a call to `llvm.minnum.f32`
    /// (= hvcc's `fminf`), NOT an `fcmp`+`select` or arithmetic (C1). Checked on
    /// the scalar `min~ 0` and the two-signal forms.
    #[test]
    fn min_emits_minnum_through_graph_walk() {
        let ctx = Context::create();
        let scalar_ir = build_from_text(&ctx, "min_s", TEST_MIN_SCALAR_PD)
            .print_to_string()
            .to_string();
        assert!(
            scalar_ir.contains("call float @llvm.minnum.f32"),
            "min~ must lower to a call to llvm.minnum.f32:\n{}",
            scalar_ir
        );
        assert!(
            !scalar_ir.contains("fcmp ogt") && !scalar_ir.contains("fcmp olt"),
            "min~ must NOT be an fcmp compare-select (C1): use the intrinsic"
        );
        // (The osc~ kernel legitimately uses fsub/fmul/fadd; see the max~ test.)
        let two_ir = build_from_text(&ctx, "min_2", TEST_MIN2_PD)
            .print_to_string()
            .to_string();
        assert!(
            two_ir.contains("call float @llvm.minnum.f32(float %s2"),
            "two-signal min~ must call llvm.minnum.f32 on two oscillator samples:\n{}",
            two_ir
        );
        assert!(two_ir.contains("%phase_l"), "first osc~ phase slot");
        assert!(two_ir.contains("%phase_r"), "second osc~ phase slot");
        for pd in [TEST_MIN_SCALAR_PD, TEST_MIN2_PD] {
            let m = build_from_text(&ctx, "min_v", pd);
            assert!(
                m.verify().is_ok(),
                "min~ module invalid IR: {:?}",
                m.verify().err().map(|e| e.to_string())
            );
        }
    }

    /// `max~` and `min~` emit DIFFERENT IR — the dispatch arm genuinely chooses
    /// `llvm.maxnum.f32` vs `llvm.minnum.f32` from the parsed object class.
    #[test]
    fn max_differs_from_min() {
        let ctx = Context::create();
        let max = build_from_text(&ctx, "m", TEST_MAX2_PD)
            .print_to_string()
            .to_string();
        let min = build_from_text(&ctx, "m", TEST_MIN2_PD)
            .print_to_string()
            .to_string();
        assert_ne!(
            max, min,
            "max~ (maxnum) must emit different IR from min~ (minnum)"
        );
        assert!(max.contains("llvm.maxnum.f32") && !max.contains("llvm.minnum.f32"));
        assert!(min.contains("llvm.minnum.f32") && !min.contains("llvm.maxnum.f32"));
    }

    /// The two-signal and scalar `max~`/`min~` forms produce DIFFERENT IR — the
    /// graph walk genuinely expresses two signal inlets, not a scalar in
    /// disguise (two phase slots + an intrinsic call on two SSA values).
    #[test]
    fn two_signal_minmax_differs_from_scalar() {
        let ctx = Context::create();
        for (scalar_pd, two_pd, which) in [
            (TEST_MAX_SCALAR_PD, TEST_MAX2_PD, "max~"),
            (TEST_MIN_SCALAR_PD, TEST_MIN2_PD, "min~"),
        ] {
            let scalar = build_from_text(&ctx, "m", scalar_pd)
                .print_to_string()
                .to_string();
            let two = build_from_text(&ctx, "m", two_pd)
                .print_to_string()
                .to_string();
            assert_ne!(
                scalar, two,
                "two-signal {} must differ from scalar {} (a second oscillator)",
                which, which
            );
            // the two-signal form has two phase accumulators; the scalar one.
            assert!(two.contains("%phase_l") && two.contains("%phase_r"));
            assert!(scalar.contains("%phase_l") && !scalar.contains("%phase_r"));
        }
    }

    /// `max~`/`min~` are DISTINCT from the arithmetic binops (`*~`/`+~`/`-~`/`/~`)
    /// of the same osc~→bin→dac~ shape — the dispatch genuinely chooses the
    /// intrinsic over an arithmetic op from the parsed class.
    #[test]
    fn minmax_distinct_from_arithmetic() {
        let ctx = Context::create();
        let max = build_from_text(&ctx, "m", TEST_MAX_SCALAR_PD)
            .print_to_string()
            .to_string();
        let min = build_from_text(&ctx, "m", TEST_MIN_SCALAR_PD)
            .print_to_string()
            .to_string();
        // scalar max~/min~ carry the intrinsic and no arithmetic binop on the signal.
        assert!(max.contains("llvm.maxnum.f32"));
        assert!(min.contains("llvm.minnum.f32"));
        // pairwise distinct from the four arithmetic ops.
        for arith_pd in [TEST_MUL_PD, TEST_ADD_PD, TEST_SUB_PD, TEST_DIV_PD] {
            let a = build_from_text(&ctx, "m", arith_pd)
                .print_to_string()
                .to_string();
            assert_ne!(max, a, "max~ IR must differ from an arithmetic binop");
            assert_ne!(min, a, "min~ IR must differ from an arithmetic binop");
        }
    }

    /// A `max~` / `min~` with no scalar arg AND no signal on inlet 1 is an honest
    /// hard error, never a silent guess (C6) — same discipline as the other binops.
    #[test]
    fn minmax_with_no_second_operand_is_error() {
        let ctx = Context::create();
        for class in ["max~", "min~"] {
            let pd = format!(
                "#N canvas 0 0 300 200 10;\n\
                 #X obj 23 21 osc~ 440;\n\
                 #X obj 23 51 {};\n\
                 #X obj 23 81 dac~;\n\
                 #X connect 0 0 1 0;\n\
                 #X connect 1 0 2 0;\n\
                 #X connect 1 0 2 1;\n",
                class
            );
            let patch = pdparse::parse_patch(&pd).expect("parses");
            let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
            assert!(
                err.contains("no signal on inlet 1") || err.contains("no connection into"),
                "{}: {}",
                class,
                err
            );
        }
    }

    // ===================== CYCLE 16: clip~ (composite) =====================

    /// hvcc's `tests/pd/signal/test-clip.pd` (`sig~ 2 → clip~ -0.7 1.1`) with
    /// the clip~ output wired to BOTH dac~ inlets so it renders (hvcc's own test
    /// file leaves the outlet unconnected). Expected DC level min(2,1.1) → max(·,
    /// -0.7) = 1.1.
    const TEST_CLIP_PD: &str = "#N canvas 0 0 300 200 10;\n\
        #X obj 119 62 sig~ 2;\n\
        #X obj 119 95 clip~ -0.7 1.1;\n\
        #X obj 119 128 dac~;\n\
        #X connect 0 0 1 0;\n\
        #X connect 1 0 2 0;\n\
        #X connect 1 0 2 1;\n";

    /// NEW osc~-driven clip~: the ±1 cosine crosses BOTH rails of [-0.5, 0.5].
    const TEST_CLIP_OSC_PD: &str = "#N canvas 0 0 300 200 10;\n\
        #X obj 23 21 osc~ 440;\n\
        #X obj 23 51 clip~ -0.5 0.5;\n\
        #X obj 23 81 dac~;\n\
        #X connect 0 0 1 0;\n\
        #X connect 1 0 2 0;\n\
        #X connect 1 0 2 1;\n";

    /// `sig~ <k> → clip~ <args> → dac~` (both inlets).
    fn sig_clip_pd(k: &str, clip_args: &str) -> String {
        format!(
            "#N canvas 0 0 300 200 10;\n\
             #X obj 23 21 sig~ {};\n\
             #X obj 23 51 clip~{};\n\
             #X obj 23 81 dac~;\n\
             #X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n\
             #X connect 1 0 2 1;\n",
            k, clip_args
        )
    }

    /// JIT-execute the emitted `pdlang_render` for ONE block of `bs` samples and
    /// return the block-major `[bs L][bs R]` output. Runs the real emitted code.
    fn jit_render(m: &Module, bs: usize) -> Vec<f32> {
        use inkwell::targets::{InitializationConfig, Target};
        use inkwell::OptimizationLevel;
        Target::initialize_native(&InitializationConfig::default()).expect("native target");
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit engine");
        type RenderFn = unsafe extern "C" fn(*mut f32, f64, i32, i32);
        let f = unsafe { ee.get_function::<RenderFn>("pdlang_render") }.expect("pdlang_render");
        let mut out = vec![f32::NAN; 2 * bs];
        unsafe { f.call(out.as_mut_ptr(), 48000.0, bs as i32, 1) };
        out
    }

    /// CYCLE 16 CAPABILITY: `clip~ <lo> <hi>` expands to a min~-INSIDE-max~
    /// composite — hvcc's clip~.pd order `max(min(x, hi), lo)` — reusing the
    /// cycle-15 intrinsics. The `llvm.maxnum.f32` call's first operand is the
    /// `llvm.minnum.f32` result (`%min`), and the bounds sit on the right arms.
    #[test]
    fn clip_emits_min_inside_max() {
        let ctx = Context::create();
        let ir = build_from_text(&ctx, "clip", TEST_CLIP_OSC_PD)
            .print_to_string()
            .to_string();
        let min_line = ir
            .lines()
            .find(|l| l.contains("= call float @llvm.minnum.f32("))
            .unwrap_or_else(|| panic!("clip~ must call llvm.minnum.f32:\n{}", ir));
        let max_line = ir
            .lines()
            .find(|l| l.contains("= call float @llvm.maxnum.f32("))
            .unwrap_or_else(|| panic!("clip~ must call llvm.maxnum.f32:\n{}", ir));
        // inner: min(osc, hi=0.5); outer: max(%min, lo=-0.5)
        assert!(
            min_line.contains("%min = ") && min_line.contains("float 5.000000e-01)"),
            "inner min~ $2 must clamp the UPPER bound 0.5: {}",
            min_line
        );
        assert!(
            max_line.contains("(float %min, float -5.000000e-01)"),
            "outer max~ $1 must take the min~ result and the LOWER bound -0.5: {}",
            max_line
        );
        // exactly one of each (one composite) and the min precedes the max.
        assert_eq!(ir.matches("= call float @llvm.minnum.f32(").count(), 1);
        assert_eq!(ir.matches("= call float @llvm.maxnum.f32(").count(), 1);
        assert!(ir.find(min_line).unwrap() < ir.find(max_line).unwrap());
        for pd in [TEST_CLIP_PD, TEST_CLIP_OSC_PD] {
            let m = build_from_text(&ctx, "clip_v", pd);
            assert!(
                m.verify().is_ok(),
                "clip~ module invalid IR: {:?}",
                m.verify().err().map(|e| e.to_string())
            );
        }
    }

    /// The default form binds hvcc's `@hv_arg` defaults lower=0, upper=1, each
    /// independently (`clip~ 0.2` keeps upper=1).
    #[test]
    fn clip_default_binds_0_1() {
        let ctx = Context::create();
        let none = build_from_text(&ctx, "c0", &sig_clip_pd("0.25", ""))
            .print_to_string()
            .to_string();
        assert!(
            none.contains("call float @llvm.minnum.f32(float 2.500000e-01, float 1.000000e+00)"),
            "no-arg clip~ upper default must be 1:\n{}",
            none
        );
        assert!(
            none.contains("call float @llvm.maxnum.f32(float %min, float 0.000000e+00)"),
            "no-arg clip~ lower default must be 0:\n{}",
            none
        );
        let one = build_from_text(&ctx, "c1", &sig_clip_pd("0.25", " 0.125"))
            .print_to_string()
            .to_string();
        assert!(one.contains("call float @llvm.minnum.f32(float 2.500000e-01, float 1.000000e+00)"));
        assert!(one.contains("call float @llvm.maxnum.f32(float %min, float 1.250000e-01)"));
    }

    /// The clamp is numerically correct on known inputs — the EMITTED code is
    /// JIT-executed. Includes the lo > hi case, which DISCRIMINATES hvcc's
    /// max(min(x,hi),lo) order (→ lo) from min(max(x,lo),hi) (→ hi).
    #[test]
    fn clip_clamps_known_inputs() {
        let cases: [(&str, &str, f32); 7] = [
            ("2", " -0.7 1.1", 1.1_f32),     // hvcc test-clip.pd: above upper
            ("-3", " -0.7 1.1", -0.7_f32),   // below lower
            ("0.25", " -0.7 1.1", 0.25_f32), // inside: pass-through
            ("5", "", 1.0_f32),              // default upper 1
            ("-5", "", 0.0_f32),             // default lower 0
            ("0.5", "", 0.5_f32),            // default inside
            ("0", " 0.5 -0.5", 0.5_f32),     // lo > hi: hvcc order yields lo
        ];
        for (k, args, want) in cases {
            let ctx = Context::create();
            let m = build_from_text(&ctx, "jit", &sig_clip_pd(k, args));
            let out = jit_render(&m, 8);
            for (i, v) in out.iter().enumerate() {
                assert_eq!(
                    v.to_bits(),
                    want.to_bits(),
                    "sig~ {} -> clip~{}: sample {} = {} (want {})",
                    k,
                    args,
                    i,
                    v,
                    want
                );
            }
        }
    }

    /// C2 + no new intrinsic: clip~ IR carries ZERO fast-math flags and declares
    /// nothing beyond the existing llvm.fma / llvm.fabs / llvm.maxnum / llvm.minnum.
    #[test]
    fn clip_has_no_fast_math_and_no_new_intrinsic() {
        let ctx = Context::create();
        for (name, pd) in [("clip", TEST_CLIP_PD), ("clip_osc", TEST_CLIP_OSC_PD)] {
            let ir = build_from_text(&ctx, "c2clip", pd)
                .print_to_string()
                .to_string();
            for flag in ["fast", "reassoc", "contract", "afn", "nnan", "ninf"] {
                assert!(
                    !ir.contains(flag),
                    "C2 violation: fast-math flag `{}` in {} IR",
                    flag,
                    name
                );
            }
            // fma + fabs are the pre-existing osc~ kernel; maxnum/minnum the
            // cycle-15 comparison arms clip~ reuses. Anything else is new.
            for decl in ir.lines().filter(|l| l.starts_with("declare")) {
                assert!(
                    decl.contains("@llvm.fma.f32")
                        || decl.contains("@llvm.fabs.f32")
                        || decl.contains("@llvm.maxnum.f32")
                        || decl.contains("@llvm.minnum.f32"),
                    "{}: unexpected declaration (new intrinsic/kernel?): {}",
                    name,
                    decl
                );
            }
        }
    }

    /// Out-of-scope clip~ inputs are honest hard errors (C6): a connection into a
    /// control (bound) inlet, and a non-numeric creation arg.
    #[test]
    fn clip_out_of_scope_is_error() {
        let ctx = Context::create();
        let ctl = "#N canvas 0 0 300 200 10;\n\
                   #X obj 23 21 osc~ 440;\n\
                   #X obj 23 51 clip~ -0.5 0.5;\n\
                   #X obj 23 81 dac~;\n\
                   #X obj 120 21 sig~ 0.1;\n\
                   #X connect 0 0 1 0;\n\
                   #X connect 3 0 1 1;\n\
                   #X connect 1 0 2 0;\n\
                   #X connect 1 0 2 1;\n";
        let patch = pdparse::parse_patch(ctl).expect("parses");
        let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
        assert!(err.contains("control inlet 1"), "{}", err);
        let patch = pdparse::parse_patch(&sig_clip_pd("1", " lo 1")).expect("parses");
        let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
        assert!(err.contains("not a number"), "{}", err);
    }

    // ---------------- cycle 17: standalone phasor~ <f> (D41) ----------------

    /// `phasor~ <args> → dac~` (both inlets).
    fn phasor_pd(args: &str) -> String {
        format!(
            "#N canvas 0 0 300 200 10;\n\
             #X obj 23 21 phasor~{};\n\
             #X obj 23 81 dac~;\n\
             #X connect 0 0 1 0;\n\
             #X connect 0 0 1 1;\n",
            args
        )
    }

    /// Two independent phasors summed: `phasor~ 440 + phasor~ 330 → +~ → dac~`.
    const TEST_PHASOR2_PD: &str = "#N canvas 0 0 300 200 10;\n\
        #X obj 23 21 phasor~ 440;\n\
        #X obj 120 21 phasor~ 330;\n\
        #X obj 23 51 +~;\n\
        #X obj 23 81 dac~;\n\
        #X connect 0 0 2 0;\n\
        #X connect 1 0 2 1;\n\
        #X connect 2 0 3 0;\n\
        #X connect 2 0 3 1;\n";

    /// hvcc's `__hv_phasor_k_f` (HV_SIMD_NONE) reference, computed in Rust:
    /// phase=0; inc=(int32)((double)(float)f * (2^32/sr)); out-then-advance.
    fn hvcc_phasor_ref(freq: f64, n: usize) -> Vec<f32> {
        let inc = ((freq as f32) as f64 * (4294967296.0 / 48000.0)) as i32;
        let mut phase: u32 = 0;
        (0..n)
            .map(|_| {
                let out = f32::from_bits((phase >> 9) | 0x3F80_0000) - 1.0;
                phase = phase.wrapping_add(inc as u32);
                out
            })
            .collect()
    }

    /// phasor~ lowers to the bare ramp: the `ph_` bit-trick + `fsub 1.0` +
    /// i32 advance — NO polynomial, NO `llvm.fma`/`llvm.fabs` call of its own
    /// (distinct from osc~), and a valid module.
    #[test]
    fn phasor_emits_ramp_without_polynomial() {
        let ctx = Context::create();
        let m = build_from_text(&ctx, "ph", &phasor_pd(" 440"));
        assert!(m.verify().is_ok(), "{:?}", m.verify().err());
        let ir = m.print_to_string().to_string();
        for needle in [
            "%ph_phase = load i32",
            "%ph_sh = lshr i32 %ph_phase, 9",
            "%ph_or = or i32 %ph_sh, 1065353216",
            "%ph_f = bitcast i32 %ph_or to float",
            "%ph_out = fsub float %ph_f, 1.000000e+00",
            "%ph_next = add i32 %ph_phase, %inc",
        ] {
            assert!(ir.contains(needle), "missing `{}` in:\n{}", needle, ir);
        }
        // No kernel call at all in the body: no fma, no fabs, no polynomial.
        assert!(
            !ir.contains("call float"),
            "phasor~ must not call any kernel:\n{}",
            ir
        );
        for poly in ["%x2", "%x3", "%x5", "%absf", "%s1", "%s2"] {
            assert!(
                !ir.contains(poly),
                "osc~ polynomial value `{}` leaked:\n{}",
                poly,
                ir
            );
        }
        // Fan-out to both dac~ inlets advances the ONE phase once per sample.
        assert_eq!(ir.matches("%ph_next = add").count(), 1);
        // And it is not osc~'s IR.
        let osc = build_from_text(&ctx, "o", &phasor_pd(" 440").replace("phasor~", "osc~"))
            .print_to_string()
            .to_string();
        assert_ne!(osc, ir);
    }

    /// Two `phasor~` nodes get two independent phase slots and two advances.
    #[test]
    fn two_phasors_get_two_slots() {
        let ctx = Context::create();
        let m = build_from_text(&ctx, "ph2", TEST_PHASOR2_PD);
        assert!(m.verify().is_ok(), "{:?}", m.verify().err());
        let ir = m.print_to_string().to_string();
        assert!(ir.contains("%phase_l = alloca i32"), "{}", ir);
        assert!(ir.contains("%phase_r = alloca i32"), "{}", ir);
        assert_eq!(ir.matches("= fptosi double").count(), 2, "{}", ir);
        assert_eq!(ir.matches("= add i32 %ph_phase").count(), 2, "{}", ir);
        assert_eq!(ir.matches("fadd float %ph_out").count(), 1, "{}", ir);
        // JIT: the sum equals the two independent hvcc ramps summed (f32 add).
        let out = jit_render(&m, 64);
        let a = hvcc_phasor_ref(440.0, 64);
        let b = hvcc_phasor_ref(330.0, 64);
        for i in 0..64 {
            let want = a[i] + b[i];
            assert_eq!(out[i].to_bits(), want.to_bits(), "L sample {}", i);
            assert_eq!(out[64 + i].to_bits(), want.to_bits(), "R sample {}", i);
        }
    }

    /// No-arg `phasor~` is hvcc's default frequency 0 → inc 0 → DC 0.0.
    #[test]
    fn phasor_no_arg_is_freq_zero() {
        let ctx = Context::create();
        let m = build_from_text(&ctx, "ph0", &phasor_pd(""));
        let ir = m.print_to_string().to_string();
        assert!(
            ir.contains("fmul double 0.000000e+00, %two32_over_sr"),
            "no-arg phasor~ must use freq 0:\n{}",
            ir
        );
        for v in jit_render(&m, 32) {
            assert_eq!(v.to_bits(), 0.0f32.to_bits());
        }
    }

    /// The EMITTED code is JIT-executed and matches hvcc's `__hv_phasor_k_f`
    /// formula BIT-EXACTLY, incl. a high frequency that wraps the uint32
    /// phase several times inside the block.
    #[test]
    fn phasor_jit_bit_exact_vs_hvcc_formula() {
        for freq in [440.0, 1.0, 220.0, 7919.0, 0.5] {
            let ctx = Context::create();
            let m = build_from_text(&ctx, "phj", &phasor_pd(&format!(" {}", freq)));
            let out = jit_render(&m, 64);
            let want = hvcc_phasor_ref(freq, 64);
            for i in 0..64 {
                assert_eq!(
                    out[i].to_bits(),
                    want[i].to_bits(),
                    "{} Hz L sample {}",
                    freq,
                    i
                );
                assert_eq!(
                    out[64 + i].to_bits(),
                    want[i].to_bits(),
                    "{} Hz R sample {}",
                    freq,
                    i
                );
            }
            // First sample is exactly 0 (phase zeroed, output before advance).
            assert_eq!(out[0].to_bits(), 0.0f32.to_bits());
        }
    }

    /// Out-of-scope phasor~ inputs are honest hard errors (C6): a SIGNAL into
    /// inlet 1 (phase reset) and a non-numeric frequency arg. Cycle 35: a signal
    /// into inlet 0 is now hvcc's signal-rate `__phasor~f` (`Signal::PhasorSig`),
    /// so that shape lowers.
    #[test]
    fn phasor_out_of_scope_is_error() {
        let ctx = Context::create();
        let sig_in0 = "#N canvas 0 0 300 200 10;\n\
                       #X obj 23 21 osc~ 2;\n\
                       #X obj 23 51 phasor~ 440;\n\
                       #X obj 23 81 dac~;\n\
                       #X connect 0 0 1 0;\n\
                       #X connect 1 0 2 0;\n\
                       #X connect 1 0 2 1;\n";
        let patch = pdparse::parse_patch(sig_in0).expect("parses");
        let m = build_module_from_graph(&ctx, "m", &patch).expect("__phasor~f lowers (cycle 35)");
        let ll = m.print_to_string().to_string();
        assert!(ll.contains("phs_f2sc") && ll.contains("phs_step"), "{}", ll);
        let reset_in1 = "#N canvas 0 0 300 200 10;\n\
                         #X obj 120 21 sig~ 0.25;\n\
                         #X obj 23 51 phasor~ 440;\n\
                         #X obj 23 81 dac~;\n\
                         #X connect 0 0 1 1;\n\
                         #X connect 1 0 2 0;\n\
                         #X connect 1 0 2 1;\n";
        let patch = pdparse::parse_patch(reset_in1).expect("parses");
        let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
        assert!(err.contains("inlet 1 (phase reset)"), "{}", err);
        let patch = pdparse::parse_patch(&phasor_pd(" fast")).expect("parses");
        let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
        assert!(err.contains("not a number"), "{}", err);
    }

    /// C2: phasor~ IR carries ZERO fast-math flags and declares nothing new.
    #[test]
    fn phasor_has_no_fast_math() {
        let ctx = Context::create();
        for pd in [
            phasor_pd(" 440"),
            phasor_pd(""),
            TEST_PHASOR2_PD.to_string(),
        ] {
            let ir = build_from_text(&ctx, "c2ph", &pd)
                .print_to_string()
                .to_string();
            for flag in [
                " fast ", "reassoc", "contract", "afn", "nnan", "ninf", "nsz", "arcp",
            ] {
                assert!(
                    !ir.contains(flag),
                    "C2 violation: `{}` in phasor~ IR:\n{}",
                    flag,
                    ir
                );
            }
            for decl in ir.lines().filter(|l| l.starts_with("declare")) {
                assert!(
                    decl.contains("@llvm.fma.f32"),
                    "unexpected declaration: {}",
                    decl
                );
            }
        }
    }

    // ---------------- cycle 18: wrap~ composite x - floor(x) (D42) ----------------

    /// hvcc's `tests/pd/signal/test-wrap.pd`, byte-for-byte (the evidence runs
    /// the upstream FILE itself; this copy pins the unit tests to the same text).
    const TEST_WRAP_PD: &str = "#N canvas 212 173 266 196 10;\n\
        #X obj 13 81 dac~;\n\
        #X obj 13 11 phasor~ 1;\n\
        #X obj 13 57 wrap~;\n\
        #X obj 13 33 *~ 2.5;\n\
        #X connect 1 0 3 0;\n\
        #X connect 2 0 0 0;\n\
        #X connect 2 0 0 1;\n\
        #X connect 3 0 2 0;\n";

    /// Negative input: `phasor~ 300 → *~ -3.5 → wrap~ → dac~`.
    const TEST_WRAP_NEG_PD: &str = "#N canvas 0 0 300 200 10;\n\
        #X obj 23 21 phasor~ 300;\n\
        #X obj 23 41 *~ -3.5;\n\
        #X obj 23 61 wrap~;\n\
        #X obj 23 81 dac~;\n\
        #X connect 0 0 1 0;\n\
        #X connect 1 0 2 0;\n\
        #X connect 2 0 3 0;\n\
        #X connect 2 0 3 1;\n";

    /// `osc~ 440 → wrap~ → dac~` (the cosine crosses 0 both ways).
    const TEST_WRAP_OSC_PD: &str = "#N canvas 0 0 300 200 10;\n\
        #X obj 23 21 osc~ 440;\n\
        #X obj 23 61 wrap~;\n\
        #X obj 23 81 dac~;\n\
        #X connect 0 0 1 0;\n\
        #X connect 1 0 2 0;\n\
        #X connect 1 0 2 1;\n";

    /// `sig~ <k> → wrap~<args> → dac~` (both inlets).
    fn sig_wrap_pd(k: &str, wrap_args: &str) -> String {
        format!(
            "#N canvas 0 0 300 200 10;\n\
             #X obj 23 21 sig~ {};\n\
             #X obj 23 61 wrap~{};\n\
             #X obj 23 81 dac~;\n\
             #X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n\
             #X connect 1 0 2 1;\n",
            k, wrap_args
        )
    }

    /// The internal `Floor` lowers to a call to `llvm.floor.f32` (hvcc `floorf`),
    /// NOT an `fptosi`/`sitofp` round-trip; wrap~ = that floor + ONE `fsub` whose
    /// minuend is the SAME input value the floor consumed.
    #[test]
    fn wrap_emits_floor_intrinsic_and_fsub() {
        let ctx = Context::create();
        let m = build_from_text(&ctx, "w", &sig_wrap_pd("-1.25", ""));
        assert!(m.verify().is_ok(), "{:?}", m.verify().err());
        let ir = m.print_to_string().to_string();
        assert!(
            ir.contains("declare float @llvm.floor.f32(float)"),
            "llvm.floor.f32 must be declared:\n{}",
            ir
        );
        assert!(
            ir.contains("%floor = call float @llvm.floor.f32(float -1.250000e+00)"),
            "{}",
            ir
        );
        assert!(
            ir.contains("%sub = fsub float -1.250000e+00, %floor"),
            "wrap~ must be x - floor(x):\n{}",
            ir
        );
        for bad in ["fptosi", "sitofp", "fptoui", "uitofp"] {
            assert!(
                !ir.contains(bad),
                "floor must not round-trip via `{}`:\n{}",
                bad,
                ir
            );
        }
        assert_eq!(
            ir.matches("call float @llvm.floor.f32").count(),
            1,
            "{}",
            ir
        );
        assert_eq!(ir.matches("= fsub float").count(), 1, "{}", ir);
        // hvcc's verbatim test-wrap.pd: floor(%mul) and %mul - %floor.
        let tw = build_from_text(&ctx, "tw", TEST_WRAP_PD)
            .print_to_string()
            .to_string();
        assert!(
            tw.contains("%floor = call float @llvm.floor.f32(float %mul)"),
            "{}",
            tw
        );
        assert!(tw.contains("%sub = fsub float %mul, %floor"), "{}", tw);
        // The only fptosi is phasor~'s init-time `inc`, not part of the floor.
        assert_eq!(tw.matches("fptosi").count(), 1, "{}", tw);
        assert!(!tw.contains("sitofp"), "{}", tw);
    }

    /// The wrap~ input is evaluated ONCE per sample: a phasor~ feeding
    /// `*~ → wrap~` advances its phase once (one `ph_next`, one `*~` fmul), and
    /// the JIT output equals hvcc's formula `y - floorf(y)`, `y = ramp*k`,
    /// BIT-EXACTLY — a double advance would desynchronise the ramp.
    #[test]
    fn wrap_evaluates_input_once_and_matches_hvcc_formula() {
        let ctx = Context::create();
        for (pd, freq, k) in [
            (TEST_WRAP_PD, 1.0_f64, 2.5_f32),
            (TEST_WRAP_NEG_PD, 300.0, -3.5),
        ] {
            let m = build_from_text(&ctx, "wj", pd);
            let ir = m.print_to_string().to_string();
            assert_eq!(ir.matches("%ph_next = add").count(), 1, "{}", ir);
            assert_eq!(ir.matches("store i32 %ph_next").count(), 1, "{}", ir);
            assert_eq!(ir.matches("= fmul float %ph_out").count(), 1, "{}", ir);
            let out = jit_render(&m, 256);
            let ramp = hvcc_phasor_ref(freq, 256);
            for i in 0..256 {
                let y = ramp[i] * k;
                let want = y - y.floor();
                assert_eq!(
                    out[i].to_bits(),
                    want.to_bits(),
                    "{} Hz L sample {}",
                    freq,
                    i
                );
                assert_eq!(out[256 + i].to_bits(), want.to_bits(), "R sample {}", i);
            }
        }
        // osc~ feeding wrap~ directly: one oscillator advance per sample.
        let osc = build_from_text(&ctx, "wo", TEST_WRAP_OSC_PD)
            .print_to_string()
            .to_string();
        let plain = build_from_text(&ctx, "wo", &TEST_WRAP_OSC_PD.replace("wrap~", "*~ 1"))
            .print_to_string()
            .to_string();
        let advances = |s: &str| s.matches("store i32").count();
        assert_eq!(advances(&osc), advances(&plain), "{}", osc);
    }

    /// JIT bit-exact vs `x - x.floor()` on negative, integer-boundary, tiny and
    /// large inputs (where an fptosi round-trip would be wrong or overflow).
    #[test]
    fn wrap_jit_bit_exact_on_boundaries() {
        for k in [
            2.0_f32,
            -1.25,
            0.0,
            -0.0,
            -3.0,
            0.75,
            -0.5,
            0.999_999_9,
            -1.0e-8,
            1.0e-8,
            8_388_607.5,
            -8_388_607.5,
            3.0e9,
            -3.0e9,
        ] {
            let ctx = Context::create();
            let m = build_from_text(&ctx, "wb", &sig_wrap_pd(&format!("{:e}", k), ""));
            let out = jit_render(&m, 8);
            let want = k - k.floor();
            for (i, v) in out.iter().enumerate() {
                assert_eq!(
                    v.to_bits(),
                    want.to_bits(),
                    "sig~ {} -> wrap~ sample {} = {}",
                    k,
                    i,
                    v
                );
            }
        }
        // The task's named DC cases: 2 -> 0, -1.25 -> 0.75.
        let ctx = Context::create();
        assert_eq!(
            jit_render(&build_from_text(&ctx, "w2", &sig_wrap_pd("2", "")), 4)[0],
            0.0
        );
        let ctx = Context::create();
        assert_eq!(
            jit_render(&build_from_text(&ctx, "w3", &sig_wrap_pd("-1.25", "")), 4)[0],
            0.75
        );
    }

    /// Out-of-scope wrap~ input is an honest hard error (C6): hvcc's wrap~.pd
    /// has a single `inlet~`, so any edge into inlet >= 1 is refused. Creation
    /// args, by contrast, are IGNORED exactly as hvcc ignores them (measured in
    /// the cycle-18 evidence): `wrap~ 5` emits the same IR as `wrap~`.
    #[test]
    fn wrap_out_of_scope_is_error_and_args_ignored() {
        let ctx = Context::create();
        let in1 = "#N canvas 0 0 300 200 10;\n\
                   #X obj 23 21 osc~ 440;\n\
                   #X obj 23 51 wrap~;\n\
                   #X obj 23 81 dac~;\n\
                   #X obj 120 21 sig~ 0.1;\n\
                   #X connect 0 0 1 0;\n\
                   #X connect 3 0 1 1;\n\
                   #X connect 1 0 2 0;\n\
                   #X connect 1 0 2 1;\n";
        let patch = pdparse::parse_patch(in1).expect("parses");
        let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
        assert!(err.contains("wrap~") && err.contains("inlet 1"), "{}", err);
        // No input at all is an error too (no silent zero).
        let none = "#N canvas 0 0 300 200 10;\n\
                    #X obj 23 51 wrap~;\n\
                    #X obj 23 81 dac~;\n\
                    #X connect 0 0 1 0;\n\
                    #X connect 0 0 1 1;\n";
        let patch = pdparse::parse_patch(none).expect("parses");
        assert!(build_module_from_graph(&ctx, "m", &patch).is_err());
        // Args ignored (hvcc parity): identical IR.
        let plain = build_from_text(&ctx, "a", &sig_wrap_pd("-1.25", ""))
            .print_to_string()
            .to_string();
        for args in [" 5", " 3 7", " foo"] {
            let with = build_from_text(&ctx, "a", &sig_wrap_pd("-1.25", args))
                .print_to_string()
                .to_string();
            assert_eq!(plain, with, "wrap~{} must lower like wrap~", args);
        }
    }

    /// C2 + minimal surface: wrap~ IR carries ZERO fast-math flags and declares
    /// nothing beyond llvm.fma (always declared by the pass) and llvm.floor.
    #[test]
    fn wrap_has_no_fast_math() {
        let ctx = Context::create();
        let sig = sig_wrap_pd("-1.25", "");
        for pd in [
            TEST_WRAP_PD,
            TEST_WRAP_NEG_PD,
            TEST_WRAP_OSC_PD,
            sig.as_str(),
        ] {
            let m = build_from_text(&ctx, "c2w", pd);
            assert!(m.verify().is_ok(), "{:?}", m.verify().err());
            let ir = m.print_to_string().to_string();
            for flag in [
                " fast ", "reassoc", "contract", "afn", "nnan", "ninf", "nsz", "arcp",
            ] {
                assert!(
                    !ir.contains(flag),
                    "C2 violation: `{}` in wrap~ IR:\n{}",
                    flag,
                    ir
                );
            }
            for decl in ir.lines().filter(|l| l.starts_with("declare")) {
                assert!(
                    decl.contains("@llvm.fma.f32")
                        || decl.contains("@llvm.fabs.f32")
                        || decl.contains("@llvm.floor.f32"),
                    "unexpected declaration: {}",
                    decl
                );
            }
        }
        // test-osc.pd declares NO floor (lazy declaration keeps it byte-identical).
        let osc = build_from_text(&ctx, "m", TEST_OSC_PD)
            .print_to_string()
            .to_string();
        assert!(!osc.contains("llvm.floor"), "{}", osc);
    }

    // ---------------- cycle 19: lop~ <f> over an internal stateful RPole (D43) ----------------

    /// (a) `osc~ 440 → lop~ 440 → dac~` (both inlets).
    const TEST_LOP_OSC_PD: &str = "#N canvas 0 0 300 200 10;\n\
        #X obj 23 21 osc~ 440;\n\
        #X obj 23 51 lop~ 440;\n\
        #X obj 23 81 dac~;\n\
        #X connect 0 0 1 0;\n\
        #X connect 1 0 2 0;\n\
        #X connect 1 0 2 1;\n";

    /// (c) STEP: `sig~ 1 → lop~ 100 → dac~`.
    const TEST_LOP_STEP_PD: &str = "#N canvas 0 0 300 200 10;\n\
        #X obj 23 21 sig~ 1;\n\
        #X obj 23 51 lop~ 100;\n\
        #X obj 23 81 dac~;\n\
        #X connect 0 0 1 0;\n\
        #X connect 1 0 2 0;\n\
        #X connect 1 0 2 1;\n";

    /// (e) two in series: `osc~ 1000 → lop~ 500 → lop~ 500 → dac~`.
    const TEST_LOP_SERIES_PD: &str = "#N canvas 0 0 300 200 10;\n\
        #X obj 23 21 osc~ 1000;\n\
        #X obj 23 51 lop~ 500;\n\
        #X obj 23 81 lop~ 500;\n\
        #X obj 23 111 dac~;\n\
        #X connect 0 0 1 0;\n\
        #X connect 1 0 2 0;\n\
        #X connect 2 0 3 0;\n\
        #X connect 2 0 3 1;\n";

    /// (g) fan-out: `osc~ 300` → `lop~ 300` → dac~ L, and `osc~ 300` raw → dac~ R.
    const TEST_LOP_FAN_PD: &str = "#N canvas 0 0 300 200 10;\n\
        #X obj 23 21 osc~ 300;\n\
        #X obj 23 51 lop~ 300;\n\
        #X obj 23 81 dac~;\n\
        #X connect 0 0 1 0;\n\
        #X connect 1 0 2 0;\n\
        #X connect 0 0 2 1;\n";

    /// `osc~ 440 → lop~<args> → dac~` (both inlets).
    fn osc_lop_pd(lop_args: &str) -> String {
        format!(
            "#N canvas 0 0 300 200 10;\n\
             #X obj 23 21 osc~ 440;\n\
             #X obj 23 51 lop~{};\n\
             #X obj 23 81 dac~;\n\
             #X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n\
             #X connect 1 0 2 1;\n",
            lop_args
        )
    }

    /// JIT-render `nblk` blocks of `bs` frames at sr=48000 (block-major [L][R]).
    fn jit_render_blocks(m: &Module, bs: usize, nblk: usize) -> Vec<f32> {
        use inkwell::targets::{InitializationConfig, Target};
        use inkwell::OptimizationLevel;
        Target::initialize_native(&InitializationConfig::default()).expect("native target");
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit engine");
        type RenderFn = unsafe extern "C" fn(*mut f32, f64, i32, i32);
        let f = unsafe { ee.get_function::<RenderFn>("pdlang_render") }.expect("pdlang_render");
        let mut out = vec![f32::NAN; 2 * bs * nblk];
        unsafe { f.call(out.as_mut_ptr(), 48000.0, bs as i32, nblk as i32) };
        out
    }

    /// hvcc's lop~ control chain in f32, in hvcc's order (evidence §1):
    /// `w = 6.28319f / (float)sr; k = fmaxf(fminf(fc * w, 1), 0); b = k - 1`.
    #[allow(clippy::approx_constant, clippy::manual_clamp)]
    fn hvcc_lop_kb(fc: f32, sr: f64) -> (f32, f32) {
        let srf = sr as f32;
        let w = if srf != 0.0 { 6.28319f32 / srf } else { 0.0 };
        // fminf THEN fmaxf, hvcc's clip order (not `clamp`, which panics/differs on NaN).
        let k = (fc * w).min(1.0f32).max(0.0f32);
        (k, k - 1.0f32)
    }

    /// hvcc `__hv_rpole_f` (HV_SIMD_NONE) after `*~ k`: `y = x*k - b*ym; ym = y`.
    fn hvcc_lop_ref(fc: f32, input: &[f32]) -> Vec<f32> {
        let (k, b) = hvcc_lop_kb(fc, 48000.0);
        let mut ym = 0.0f32;
        input
            .iter()
            .map(|&x| {
                let g = x * k;
                let y = g - b * ym;
                ym = y;
                y
            })
            .collect()
    }

    /// Split a block-major stereo render into (L, R) sample streams.
    fn split_lr(out: &[f32], bs: usize) -> (Vec<f32>, Vec<f32>) {
        let (mut l, mut r) = (Vec::new(), Vec::new());
        for blk in out.chunks(2 * bs) {
            l.extend_from_slice(&blk[..bs]);
            r.extend_from_slice(&blk[bs..]);
        }
        (l, r)
    }

    /// CYCLE 19 CAPABILITY: lop~ lowers to exactly ONE state load + ONE state
    /// store per sample, `fmul` (x*k), `fmul` (b*ym), `fsub` — no fma on the
    /// rpole path — with k/b computed ONCE in the entry block from the runtime sr.
    #[test]
    fn lop_emits_one_state_load_store_fmul_fsub() {
        let ctx = Context::create();
        let m = build_from_text(&ctx, "lop", TEST_LOP_STEP_PD);
        assert!(m.verify().is_ok(), "{:?}", m.verify().err());
        let ir = m.print_to_string().to_string();
        assert!(ir.contains("%lop0_ym = alloca float"), "{}", ir);
        assert!(
            ir.contains("store float 0.000000e+00, ptr %lop0_ym"),
            "{}",
            ir
        );
        assert_eq!(
            ir.matches("= load float, ptr %lop0_ym").count(),
            1,
            "{}",
            ir
        );
        // exactly two stores to the slot: the zero-init and the per-sample one
        assert_eq!(
            ir.lines()
                .filter(|l| l.contains("store float") && l.contains("%lop0_ym"))
                .count(),
            2,
            "{}",
            ir
        );
        assert!(ir.contains("%lop_g = fmul float"), "{}", ir);
        assert!(
            ir.contains("%lop_fb = fmul float %lop0_b, %lop_ym"),
            "{}",
            ir
        );
        assert!(ir.contains("%lop_y = fsub float %lop_g, %lop_fb"), "{}", ir);
        assert!(ir.contains("store float %lop_y, ptr %lop0_ym"), "{}", ir);
        // k from the runtime sample rate (fptrunc of the `double sr` param).
        assert!(
            ir.contains("%lop_srf = fptrunc double %1 to float"),
            "{}",
            ir
        );
        assert!(ir.contains("%lop_wdiv = fdiv float"), "{}", ir);
        assert!(
            ir.contains("call float @llvm.minnum.f32(float %lop0_kx, float 1.000000e+00)"),
            "{}",
            ir
        );
        assert!(
            ir.contains("call float @llvm.maxnum.f32(float %lop0_kmin, float 0.000000e+00)"),
            "{}",
            ir
        );
        assert!(
            ir.contains("%lop0_b = fsub float %lop0_k, 1.000000e+00"),
            "{}",
            ir
        );
        // sig~ input: no osc~, so no fma call at all in this module.
        assert!(!ir.contains("call float @llvm.fma.f32"), "{}", ir);
    }

    /// The f32 constant pdlang emits for hvcc's `6.28319f` has the same bits.
    #[test]
    #[allow(clippy::approx_constant)]
    fn lop_two_pi_constant_matches_hvcc_float_literal() {
        let ctx = Context::create();
        let c = ctx.f32_type().const_float(HV_LOP_TWO_PI);
        let (v, _) = c.get_constant().expect("const");
        assert_eq!((v as f32).to_bits(), 6.28319f32.to_bits());
    }

    /// lop~ JIT output is BIT-EXACT vs a Rust f32 reference of hvcc's recurrence
    /// (k in hvcc's f32 order) on a STEP, over 3 blocks (state persists across
    /// blocks; k in effect from sample 0), and matches the closed form.
    #[test]
    fn lop_step_jit_bit_exact_vs_hvcc_recurrence() {
        let ctx = Context::create();
        let m = build_from_text(&ctx, "lops", TEST_LOP_STEP_PD);
        let bs = 64;
        let out = jit_render_blocks(&m, bs, 3);
        let (l, r) = split_lr(&out, bs);
        let want = hvcc_lop_ref(100.0, &vec![1.0f32; 3 * bs]);
        for i in 0..3 * bs {
            assert_eq!(l[i].to_bits(), want[i].to_bits(), "L sample {}", i);
            assert_eq!(r[i].to_bits(), want[i].to_bits(), "R sample {}", i);
        }
        let (k, _) = hvcc_lop_kb(100.0, 48000.0);
        assert_eq!(l[0], k, "first sample = k (y0 = k*1 - b*0)");
        for (n, y) in l.iter().take(8).enumerate() {
            let cf = 1.0 - (1.0 - k as f64).powi(n as i32 + 1);
            assert!((*y as f64 - cf).abs() < 1e-6, "n={} {} vs {}", n, y, cf);
        }
    }

    /// Sine input: the lop~ (L) of a fanned osc~ is bit-exact vs hvcc's
    /// recurrence applied to the raw osc~ (R) — which also proves the osc~
    /// advances ONCE per sample (memoised input).
    #[test]
    fn lop_sine_jit_bit_exact_and_input_memoised() {
        let ctx = Context::create();
        let m = build_from_text(&ctx, "lopf", TEST_LOP_FAN_PD);
        assert!(m.verify().is_ok(), "{:?}", m.verify().err());
        let ir = m.print_to_string().to_string();
        assert_eq!(
            ir.matches("= add i32 %phase").count(),
            1,
            "one osc advance: {}",
            ir
        );
        let bs = 128;
        let out = jit_render_blocks(&m, bs, 4);
        let (l, r) = split_lr(&out, bs);
        let want = hvcc_lop_ref(300.0, &r);
        for i in 0..l.len() {
            assert_eq!(l[i].to_bits(), want[i].to_bits(), "sample {}", i);
        }
        assert!(
            l.iter().zip(&r).any(|(a, b)| a != b),
            "lop~ must change the signal"
        );
    }

    /// Two lop~ in series get TWO distinct state slots and render bit-exact
    /// vs two cascaded hvcc recurrences.
    #[test]
    fn two_lops_get_two_slots() {
        let ctx = Context::create();
        let m = build_from_text(&ctx, "lop2", TEST_LOP_SERIES_PD);
        assert!(m.verify().is_ok(), "{:?}", m.verify().err());
        let ir = m.print_to_string().to_string();
        assert!(ir.contains("%lop0_ym = alloca float"), "{}", ir);
        assert!(ir.contains("%lop1_ym = alloca float"), "{}", ir);
        assert_eq!(
            ir.matches("= load float, ptr %lop0_ym").count(),
            1,
            "{}",
            ir
        );
        assert_eq!(
            ir.matches("= load float, ptr %lop1_ym").count(),
            1,
            "{}",
            ir
        );
        // Raw osc~ 1000 (via a fan-out patch: lop~ on L, raw on R).
        let one = build_from_text(
            &ctx,
            "lop1",
            "#N canvas 0 0 300 200 10;\n#X obj 23 21 osc~ 1000;\n#X obj 23 51 lop~ 500;\n\
             #X obj 23 81 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 0 0 2 1;\n",
        );
        let bs = 64;
        let (l1, raw) = split_lr(&jit_render_blocks(&one, bs, 2), bs);
        let first = hvcc_lop_ref(500.0, &raw);
        for i in 0..l1.len() {
            assert_eq!(l1[i].to_bits(), first[i].to_bits(), "stage-1 sample {}", i);
        }
        let want = hvcc_lop_ref(500.0, &first);
        let (l2, r2) = split_lr(&jit_render_blocks(&m, bs, 2), bs);
        for i in 0..l2.len() {
            assert_eq!(l2[i].to_bits(), want[i].to_bits(), "L sample {}", i);
            assert_eq!(r2[i].to_bits(), want[i].to_bits(), "R sample {}", i);
        }
    }

    /// No-arg lop~ = hvcc default fc 22050 → k clips to 1, b = 0 → passthrough
    /// (bit-identical to the raw osc~).
    #[test]
    fn lop_no_arg_is_passthrough() {
        let (k, b) = hvcc_lop_kb(22050.0, 48000.0);
        assert_eq!((k, b), (1.0, 0.0));
        let ctx = Context::create();
        let m = build_from_text(&ctx, "lopn", &osc_lop_pd(""));
        // Capture IR BEFORE the JIT (the execution engine stamps a datalayout +
        // stackprotector decl into the module it runs).
        let m_ir = m.print_to_string().to_string();
        let raw = build_from_text(
            &ctx,
            "raw",
            "#N canvas 0 0 300 200 10;\n#X obj 23 21 osc~ 440;\n#X obj 23 81 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 0 0 1 1;\n",
        );
        let bs = 64;
        let a = jit_render_blocks(&m, bs, 2);
        let b2 = jit_render_blocks(&raw, bs, 2);
        for i in 0..a.len() {
            assert_eq!(a[i].to_bits(), b2[i].to_bits(), "sample {}", i);
        }
        // An explicit default arg lowers identically.
        let d = build_from_text(&ctx, "lopn", &osc_lop_pd(" 22050"))
            .print_to_string()
            .to_string();
        assert_eq!(m_ir, d);
    }

    /// Out of scope → honest hard errors: an edge into lop~ inlet 1 (runtime
    /// cutoff), a non-numeric arg, no input at all; `rpole~` is not user-facing.
    #[test]
    fn lop_out_of_scope_is_error() {
        let ctx = Context::create();
        let in1 = "#N canvas 0 0 300 200 10;\n\
                   #X obj 23 21 osc~ 440;\n\
                   #X obj 23 51 lop~ 440;\n\
                   #X obj 23 81 dac~;\n\
                   #X obj 120 21 sig~ 1000;\n\
                   #X connect 0 0 1 0;\n\
                   #X connect 3 0 1 1;\n\
                   #X connect 1 0 2 0;\n\
                   #X connect 1 0 2 1;\n";
        let patch = pdparse::parse_patch(in1).expect("parses");
        let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
        assert!(err.contains("lop~") && err.contains("inlet 1"), "{}", err);
        let patch = pdparse::parse_patch(&osc_lop_pd(" foo")).expect("parses");
        let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
        assert!(
            err.contains("lop~") && err.contains("not a number"),
            "{}",
            err
        );
        let none = "#N canvas 0 0 300 200 10;\n\
                    #X obj 23 51 lop~ 440;\n\
                    #X obj 23 81 dac~;\n\
                    #X connect 0 0 1 0;\n\
                    #X connect 0 0 1 1;\n";
        let patch = pdparse::parse_patch(none).expect("parses");
        assert!(build_module_from_graph(&ctx, "m", &patch).is_err());
        // rpole~ is a user object since cycle 28 and cpole~ since cycle 31 (its
        // creation args ignored); vcf~ since cycle 69, but not with its centre-frequency
        // inlet 1 unconnected (an unverified hvcc reduction, refused by name).
        let rp = osc_lop_pd(" 440").replace("lop~ 440", "cpole~ 0.5");
        let patch = pdparse::parse_patch(&rp).expect("parses");
        assert!(build_module_from_graph(&ctx, "m", &patch).is_ok());
        let vcf = osc_lop_pd(" 440").replace("lop~ 440", "vcf~ 0.5");
        let patch = pdparse::parse_patch(&vcf).expect("parses");
        let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
        assert!(
            err.contains("vcf~") && err.contains("inlet 1 is unconnected"),
            "{}",
            err
        );
    }

    /// Cycle 69 (w1-fm5): `vcf~` (libs/pd/vcf~.pd, quotes fm5-cycle69 [V1]): both outlets of a connected vcf~ lower;
    /// its IR calls the libm `cosf` (hvcc's @hv_obj __cos~f) and carries no fma and no fast-math; a non-numeric q, an
    /// unconnected signal inlet, a q message outside the run-time queue, and an edge into inlet 3 are refused by name.
    #[test]
    fn vcf_lowers_both_outlets_and_refuses_unverified_shapes() {
        let ctx = Context::create();
        let pd = |vcf: &str, extra: &str| {
            format!(
                "#N canvas 0 0 300 200 10;\n#X obj 23 21 phasor~ 440;\n#X obj 120 21 sig~ 1000;\n#X obj 23 51 {};\n\
                 #X obj 23 81 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n\
                 #X connect 2 1 3 1;\n{}",
                vcf, extra
            )
        };
        for v in ["vcf~", "vcf~ 3", "vcf~ 0.00001", "vcf~ 600 23"] {
            let patch = pdparse::parse_patch(&pd(v, "")).expect("parses");
            let m = build_module_from_graph(&ctx, "m", &patch)
                .unwrap_or_else(|e| panic!("{}: {}", v, e));
            let ir = m.print_to_string().to_string();
            assert!(ir.contains("@cosf("), "{}: libm cosf", v);
            assert!(
                !ir.contains("call float @llvm.fma"),
                "{}: no fma call inside vcf~ ([V12]; the module may still declare it)",
                v
            );
            assert!(
                !ir.contains(" fast ") && !ir.contains(" contract "),
                "{}: no fast-math",
                v
            );
        }
        let patch = pdparse::parse_patch(&pd("vcf~ foo", "")).expect("parses");
        let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
        assert!(
            err.contains("vcf~") && err.contains("not a number"),
            "{}",
            err
        );
        let unf = pd("vcf~ 2", "").replace("#X connect 0 0 2 0;\n", "");
        let patch = pdparse::parse_patch(&unf).expect("parses");
        let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
        assert!(err.contains("inlet 0 is unconnected"), "{}", err);
        let in3 = pd("vcf~ 2", "#X connect 1 0 2 3;\n");
        let patch = pdparse::parse_patch(&in3).expect("parses");
        let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
        assert!(err.contains("vcf~") && err.contains("inlet 3"), "{}", err);
    }

    /// Cycle 69 (w1-fm5): hvcc's vd~.pd / delread4~.pd read only `$1` (quotes [VD1] [VD2]): an arg after the table
    /// name is ignored; the name's own checks are unchanged.
    #[test]
    fn vd_name_ignores_args_after_the_name() {
        let one = |body: &str| {
            let p = pdparse::parse_patch(&format!(
                "#N canvas 0 0 300 200 10;\n#X obj 0 0 {};\n",
                body
            ))
            .expect("parses");
            vd_name(&p.nodes[0])
        };
        assert_eq!(one("vd~ dl 100").unwrap(), "dl");
        assert_eq!(one("delread4~ dl 5 7").unwrap(), "dl");
        assert_eq!(one("vd~ dl").unwrap(), "dl");
        assert!(one("vd~ 5 dl").unwrap_err().contains("numeric table name"));
        assert!(one("vd~").unwrap_err().contains("no table name"));
    }

    /// C2 + minimal surface: lop~ IR carries ZERO fast-math flags and declares
    /// nothing beyond llvm.fma/fabs (osc~) and llvm.minnum/maxnum (k clip); a
    /// lop~-free module (test-osc.pd) gets no lop code and no minnum/maxnum.
    #[test]
    fn lop_has_no_fast_math() {
        let ctx = Context::create();
        let noarg = osc_lop_pd("");
        for pd in [
            TEST_LOP_OSC_PD,
            TEST_LOP_STEP_PD,
            TEST_LOP_SERIES_PD,
            TEST_LOP_FAN_PD,
            noarg.as_str(),
        ] {
            let m = build_from_text(&ctx, "c2l", pd);
            assert!(m.verify().is_ok(), "{:?}", m.verify().err());
            let ir = m.print_to_string().to_string();
            for flag in [
                " fast ", "reassoc", "contract", "afn", "nnan", "ninf", "nsz", "arcp",
            ] {
                assert!(
                    !ir.contains(flag),
                    "C2 violation: `{}` in lop~ IR:\n{}",
                    flag,
                    ir
                );
            }
            for decl in ir.lines().filter(|l| l.starts_with("declare")) {
                assert!(
                    decl.contains("@llvm.fma.f32")
                        || decl.contains("@llvm.fabs.f32")
                        || decl.contains("@llvm.minnum.f32")
                        || decl.contains("@llvm.maxnum.f32"),
                    "unexpected declaration: {}",
                    decl
                );
            }
        }
        let osc = build_from_text(&ctx, "m", TEST_OSC_PD)
            .print_to_string()
            .to_string();
        assert!(
            !osc.contains("lop") && !osc.contains("minnum") && !osc.contains("maxnum"),
            "{}",
            osc
        );
    }

    // ---- cycle 20 (D44): hip~ <f> = RZero(RPole(x, b = -c)) * g --------------

    /// (c) STEP: `sig~ 1 → hip~ 100 → dac~`.
    const TEST_HIP_STEP_PD: &str = "#N canvas 0 0 300 200 10;\n\
        #X obj 23 21 sig~ 1;\n\
        #X obj 23 51 hip~ 100;\n\
        #X obj 23 81 dac~;\n\
        #X connect 0 0 1 0;\n\
        #X connect 1 0 2 0;\n\
        #X connect 1 0 2 1;\n";

    /// (a) `osc~ 440 → hip~ 440 → dac~`.
    const TEST_HIP_OSC_PD: &str = "#N canvas 0 0 300 200 10;\n\
        #X obj 23 21 osc~ 440;\n\
        #X obj 23 51 hip~ 440;\n\
        #X obj 23 81 dac~;\n\
        #X connect 0 0 1 0;\n\
        #X connect 1 0 2 0;\n\
        #X connect 1 0 2 1;\n";

    /// (e) two in series: `osc~ 1000 → hip~ 500 → hip~ 500 → dac~`.
    const TEST_HIP_SERIES_PD: &str = "#N canvas 0 0 300 200 10;\n\
        #X obj 23 21 osc~ 1000;\n\
        #X obj 23 51 hip~ 500;\n\
        #X obj 23 81 hip~ 500;\n\
        #X obj 23 111 dac~;\n\
        #X connect 0 0 1 0;\n\
        #X connect 1 0 2 0;\n\
        #X connect 2 0 3 0;\n\
        #X connect 2 0 3 1;\n";

    /// (h) fan-out: `osc~ 300` → `hip~ 300` → dac~ L, and `osc~ 300` raw → dac~ R.
    const TEST_HIP_FAN_PD: &str = "#N canvas 0 0 300 200 10;\n\
        #X obj 23 21 osc~ 300;\n\
        #X obj 23 51 hip~ 300;\n\
        #X obj 23 81 dac~;\n\
        #X connect 0 0 1 0;\n\
        #X connect 1 0 2 0;\n\
        #X connect 0 0 2 1;\n";

    /// (g) band-pass by composition: `osc~ 700 → lop~ 2000 → hip~ 300 → dac~`.
    const TEST_HIP_BANDPASS_PD: &str = "#N canvas 0 0 300 200 10;\n\
        #X obj 23 21 osc~ 700;\n\
        #X obj 23 51 lop~ 2000;\n\
        #X obj 23 81 hip~ 300;\n\
        #X obj 23 111 dac~;\n\
        #X connect 0 0 1 0;\n\
        #X connect 1 0 2 0;\n\
        #X connect 2 0 3 0;\n\
        #X connect 2 0 3 1;\n";

    /// `osc~ 440 → hip~<args> → dac~` (both inlets).
    fn osc_hip_pd(hip_args: &str) -> String {
        osc_lop_pd(hip_args).replace("lop~", "hip~")
    }

    /// hvcc's hip~ control chain in f32, in hvcc's order (evidence §1):
    /// `w = (sr != 0) ? (fmaxf(fc,1) * 6.28319f) / sr : 0; c = fmaxf(fminf(1 - w, 1), 0);
    /// g = (c + 1) * 0.5; b = c * -1`. Returns `(c, g, b)`.
    // `c * -1.0` is hvcc's literal `* -1` (kept verbatim for provenance).
    #[allow(clippy::approx_constant, clippy::manual_clamp, clippy::neg_multiply)]
    fn hvcc_hip_cgb(fc: f32, sr: f64) -> (f32, f32, f32) {
        let srf = sr as f32;
        let wx = fc.max(1.0f32) * 6.28319f32;
        let w = if srf != 0.0 { wx / srf } else { 0.0 };
        // fminf THEN fmaxf, hvcc's clip order.
        let c = (1.0f32 - w).min(1.0f32).max(0.0f32);
        (c, (c + 1.0f32) * 0.5f32, c * -1.0f32)
    }

    /// hvcc's hip~ signal path (HV_SIMD_NONE): `__hv_rpole_f` (`y = x - b*ym; ym = y`),
    /// `__hv_del1_f` (`d = x1; x1 = y`), `z = y - d*1`, `out = z * g`.
    fn hvcc_hip_ref(fc: f32, input: &[f32]) -> Vec<f32> {
        let (_, g, b) = hvcc_hip_cgb(fc, 48000.0);
        let (mut ym, mut x1) = (0.0f32, 0.0f32);
        input
            .iter()
            .map(|&x| {
                let y = x - b * ym;
                ym = y;
                let d = x1;
                x1 = y;
                let z = y - d * 1.0f32;
                z * g
            })
            .collect()
    }

    /// CYCLE 20 CAPABILITY: hip~ lowers to the RPole (raw x, no pre-multiply)
    /// and the internal Del1 — exactly ONE load + ONE store per sample of EACH
    /// slot — then `fsub` (rzero) and `fmul` by g; coefficients computed ONCE in
    /// the entry block from the runtime sr in hvcc's f32 order; no fma.
    #[test]
    fn hip_emits_one_del1_and_rpole_load_store_per_sample() {
        let ctx = Context::create();
        let m = build_from_text(&ctx, "hip", TEST_HIP_STEP_PD);
        assert!(m.verify().is_ok(), "{:?}", m.verify().err());
        let ir = m.print_to_string().to_string();
        for slot in ["%hip0_ym", "%hip0_x1"] {
            assert!(ir.contains(&format!("{} = alloca float", slot)), "{}", ir);
            assert!(
                ir.contains(&format!("store float 0.000000e+00, ptr {}", slot)),
                "zero-init {}: {}",
                slot,
                ir
            );
            assert_eq!(
                ir.matches(&format!("= load float, ptr {}", slot)).count(),
                1,
                "one load of {}: {}",
                slot,
                ir
            );
            assert_eq!(
                ir.lines()
                    .filter(|l| l.contains("store float") && l.contains(slot))
                    .count(),
                2,
                "zero-init + one per-sample store of {}: {}",
                slot,
                ir
            );
        }
        // RPole on the RAW input: no `x * k` pre-multiply for hip~.
        assert!(!ir.contains("%hip_g = "), "{}", ir);
        assert!(
            !ir.contains("lop"),
            "no lop~ code in a hip~-only module: {}",
            ir
        );
        assert!(
            ir.contains("%hip_fb = fmul float %hip0_b, %hip_ym"),
            "{}",
            ir
        );
        assert!(
            ir.contains("%hip_y = fsub float 1.000000e+00, %hip_fb"),
            "{}",
            ir
        );
        assert!(ir.contains("store float %hip_y, ptr %hip0_ym"), "{}", ir);
        // Del1: read previous, store current, z = y - d.
        assert!(ir.contains("%hip_d1 = load float, ptr %hip0_x1"), "{}", ir);
        assert!(ir.contains("store float %hip_y, ptr %hip0_x1"), "{}", ir);
        assert!(ir.contains("%hip_z = fsub float %hip_y, %hip_d1"), "{}", ir);
        assert!(
            ir.contains("%hip_out = fmul float %hip_z, %hip0_g"),
            "{}",
            ir
        );
        // init chain, hvcc order
        assert!(
            ir.contains("%hip_srf = fptrunc double %1 to float"),
            "{}",
            ir
        );
        assert!(
            ir.contains(
                "%hip0_fce = call float @llvm.maxnum.f32(float 1.000000e+02, float 1.000000e+00)"
            ),
            "{}",
            ir
        );
        // 6.28319f; LLVM >= 21 prints float constants as the shortest decimal
        // that round-trips in float semantics (LLVM 11: 0x401921FC80000000).
        assert!(
            ir.contains("%hip0_wx = fmul float %hip0_fce, 6.283190e+00"),
            "{}",
            ir
        );
        assert!(
            ir.contains("%hip0_wdiv = fdiv float %hip0_wx, %hip_srf"),
            "{}",
            ir
        );
        assert!(
            ir.contains("%hip0_c0 = fsub float 1.000000e+00, %hip0_w"),
            "{}",
            ir
        );
        assert!(
            ir.contains(
                "%hip0_cmin = call float @llvm.minnum.f32(float %hip0_c0, float 1.000000e+00)"
            ),
            "{}",
            ir
        );
        assert!(
            ir.contains(
                "%hip0_c = call float @llvm.maxnum.f32(float %hip0_cmin, float 0.000000e+00)"
            ),
            "{}",
            ir
        );
        assert!(
            ir.contains("%hip0_c1 = fadd float %hip0_c, 1.000000e+00"),
            "{}",
            ir
        );
        assert!(
            ir.contains("%hip0_g = fmul float %hip0_c1, 5.000000e-01"),
            "{}",
            ir
        );
        assert!(
            ir.contains("%hip0_b = fmul float %hip0_c, -1.000000e+00"),
            "{}",
            ir
        );
        assert!(!ir.contains("call float @llvm.fma.f32"), "{}", ir);
    }

    /// hip~ JIT output is BIT-EXACT vs a Rust f32 reference of hvcc's recurrence
    /// on a DC STEP over 3 blocks (both states persist across blocks; both inits
    /// zero; coefficients in effect from sample 0) and matches the closed form
    /// `out[n] = g * c^n`.
    #[test]
    fn hip_step_jit_bit_exact_vs_hvcc_recurrence() {
        let ctx = Context::create();
        let m = build_from_text(&ctx, "hips", TEST_HIP_STEP_PD);
        let bs = 64;
        let out = jit_render_blocks(&m, bs, 3);
        let (l, r) = split_lr(&out, bs);
        let want = hvcc_hip_ref(100.0, &vec![1.0f32; 3 * bs]);
        for i in 0..3 * bs {
            assert_eq!(l[i].to_bits(), want[i].to_bits(), "L sample {}", i);
            assert_eq!(r[i].to_bits(), want[i].to_bits(), "R sample {}", i);
        }
        let (c, g, _) = hvcc_hip_cgb(100.0, 48000.0);
        assert_eq!(l[0], g, "first sample = g (y0 = 1, del1 = 0)");
        for (n, y) in l.iter().take(8).enumerate() {
            let cf = g as f64 * (c as f64).powi(n as i32);
            assert!((*y as f64 - cf).abs() < 1e-6, "n={} {} vs {}", n, y, cf);
        }
    }

    /// Sine input: hip~ (L) of a fanned osc~ is bit-exact vs hvcc's recurrence
    /// applied to the raw osc~ (R) — also proves the osc~ advances ONCE.
    #[test]
    fn hip_sine_jit_bit_exact_and_input_memoised() {
        let ctx = Context::create();
        let m = build_from_text(&ctx, "hipf", TEST_HIP_FAN_PD);
        assert!(m.verify().is_ok(), "{:?}", m.verify().err());
        let ir = m.print_to_string().to_string();
        assert_eq!(ir.matches("= add i32 %phase").count(), 1, "{}", ir);
        let bs = 128;
        let out = jit_render_blocks(&m, bs, 4);
        let (l, r) = split_lr(&out, bs);
        let want = hvcc_hip_ref(300.0, &r);
        for i in 0..l.len() {
            assert_eq!(l[i].to_bits(), want[i].to_bits(), "sample {}", i);
        }
        assert!(
            l.iter().zip(&r).any(|(a, b)| a != b),
            "hip~ must change the signal"
        );
    }

    /// Two hip~ in series get TWO distinct slot pairs and render bit-exact vs
    /// two cascaded hvcc recurrences (fed by pdlang's own osc~ 1000).
    #[test]
    fn two_hips_get_two_slots() {
        let ctx = Context::create();
        let m = build_from_text(&ctx, "hip2", TEST_HIP_SERIES_PD);
        assert!(m.verify().is_ok(), "{:?}", m.verify().err());
        let ir = m.print_to_string().to_string();
        for slot in ["%hip0_ym", "%hip0_x1", "%hip1_ym", "%hip1_x1"] {
            assert!(ir.contains(&format!("{} = alloca float", slot)), "{}", ir);
            assert_eq!(
                ir.matches(&format!("= load float, ptr {}", slot)).count(),
                1,
                "{}: {}",
                slot,
                ir
            );
        }
        // Reference input = pdlang's own osc~ 1000 (R of the fan patch = raw osc~).
        let fan = TEST_HIP_FAN_PD.replace("osc~ 300", "osc~ 1000");
        let bs = 64;
        let (_, x) = split_lr(
            &jit_render_blocks(&build_from_text(&ctx, "x", &fan), bs, 3),
            bs,
        );
        let want = hvcc_hip_ref(500.0, &hvcc_hip_ref(500.0, &x));
        let (l, _) = split_lr(&jit_render_blocks(&m, bs, 3), bs);
        for i in 0..l.len() {
            assert_eq!(l[i].to_bits(), want[i].to_bits(), "sample {}", i);
        }
    }

    /// No arg = hvcc's `@hv_arg $1 fc float 0` → `max 1` → fc_eff 1 Hz: NOT a
    /// passthrough. Output is bit-identical to `hip~ 1` and differs from raw osc~.
    #[test]
    fn hip_no_arg_is_fc_one_not_passthrough() {
        let ctx = Context::create();
        let bs = 64;
        let noarg = build_from_text(&ctx, "h0", &osc_hip_pd(""));
        let one = build_from_text(&ctx, "h1", &osc_hip_pd(" 1"));
        let a = jit_render_blocks(&noarg, bs, 3);
        let b = jit_render_blocks(&one, bs, 3);
        assert!(a.iter().zip(&b).all(|(p, q)| p.to_bits() == q.to_bits()));
        let ir = noarg.print_to_string().to_string();
        assert!(
            ir.contains("call float @llvm.maxnum.f32(float 0.000000e+00, float 1.000000e+00)"),
            "fc default 0, then max 1: {}",
            ir
        );
        let (c, g, _) = hvcc_hip_cgb(0.0, 48000.0);
        assert!(c < 1.0 && g < 1.0, "fc_eff = 1 Hz: c={} g={}", c, g);
        // vs hvcc's recurrence at fc 0 (-> 1 Hz) over pdlang's own raw osc~ 440.
        let fan = TEST_HIP_FAN_PD
            .replace("osc~ 300", "osc~ 440")
            .replace("hip~ 300", "hip~");
        let (l, r) = split_lr(
            &jit_render_blocks(&build_from_text(&ctx, "f", &fan), bs, 3),
            bs,
        );
        let want = hvcc_hip_ref(0.0, &r);
        for i in 0..l.len() {
            assert_eq!(l[i].to_bits(), want[i].to_bits(), "sample {}", i);
        }
        assert!(l.iter().zip(&r).any(|(p, q)| p != q), "not a passthrough");
    }

    /// Out of scope → honest hard errors: an edge into hip~ inlet 1 (runtime
    /// cutoff), a non-numeric arg, no input; `rzero~` is not user-facing.
    #[test]
    fn hip_out_of_scope_is_error() {
        let ctx = Context::create();
        let in1 = "#N canvas 0 0 300 200 10;\n\
                   #X obj 23 21 osc~ 440;\n\
                   #X obj 23 51 hip~ 440;\n\
                   #X obj 23 81 dac~;\n\
                   #X obj 120 21 sig~ 1000;\n\
                   #X connect 0 0 1 0;\n\
                   #X connect 3 0 1 1;\n\
                   #X connect 1 0 2 0;\n\
                   #X connect 1 0 2 1;\n";
        let patch = pdparse::parse_patch(in1).expect("parses");
        let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
        assert!(err.contains("hip~") && err.contains("inlet 1"), "{}", err);
        let patch = pdparse::parse_patch(&osc_hip_pd(" foo")).expect("parses");
        let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
        assert!(
            err.contains("hip~") && err.contains("not a number"),
            "{}",
            err
        );
        let none = "#N canvas 0 0 300 200 10;\n\
                    #X obj 23 51 hip~ 440;\n\
                    #X obj 23 81 dac~;\n\
                    #X connect 0 0 1 0;\n\
                    #X connect 0 0 1 1;\n";
        let patch = pdparse::parse_patch(none).expect("parses");
        assert!(build_module_from_graph(&ctx, "m", &patch).is_err());
        // rzero~ is a user object since cycle 28; czero~ since cycle 31, but only
        // with all four signal inlets connected (this shape is a hard error).
        let rz = osc_hip_pd(" 440").replace("hip~ 440", "czero~ 1");
        let patch = pdparse::parse_patch(&rz).expect("parses");
        let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
        assert!(
            err.contains("czero~") && err.contains("unconnected"),
            "{}",
            err
        );
    }

    /// lop~ + hip~ in one module (band-pass by composition): bit-exact vs the
    /// composed hvcc references; the lop~ keeps its cycle-19 prefix/names and the
    /// slots are distinct (lop0, hip1).
    #[test]
    fn lop_into_hip_bandpass_bit_exact() {
        let ctx = Context::create();
        let m = build_from_text(&ctx, "bp", TEST_HIP_BANDPASS_PD);
        assert!(m.verify().is_ok(), "{:?}", m.verify().err());
        let ir = m.print_to_string().to_string();
        assert!(
            ir.contains("%lop_srf = fptrunc double %1 to float"),
            "{}",
            ir
        );
        assert!(!ir.contains("%hip_srf"), "shared sr_f with lop~: {}", ir);
        assert!(ir.contains("%lop0_ym = alloca float"), "{}", ir);
        assert!(ir.contains("%hip1_ym = alloca float"), "{}", ir);
        assert!(ir.contains("%hip1_x1 = alloca float"), "{}", ir);
        // drive the references from pdlang's own osc~ 700 (fan patch R = raw osc).
        let fan = TEST_HIP_FAN_PD.replace("osc~ 300", "osc~ 700");
        let bs = 64;
        let (_, x) = split_lr(
            &jit_render_blocks(&build_from_text(&ctx, "x", &fan), bs, 3),
            bs,
        );
        let want = hvcc_hip_ref(300.0, &hvcc_lop_ref(2000.0, &x));
        let (l, r) = split_lr(&jit_render_blocks(&m, bs, 3), bs);
        for i in 0..l.len() {
            assert_eq!(l[i].to_bits(), want[i].to_bits(), "L sample {}", i);
            assert_eq!(r[i].to_bits(), want[i].to_bits(), "R sample {}", i);
        }
    }

    /// C2 + minimal surface for hip~: ZERO fast-math flags; declarations only
    /// llvm.fma/fabs (osc~) + llvm.minnum/maxnum; lop~-only modules carry no hip~
    /// code (their IR is byte-identical to master — evidence §6) and test-osc.pd
    /// carries neither.
    #[test]
    fn hip_has_no_fast_math() {
        let ctx = Context::create();
        let noarg = osc_hip_pd("");
        for pd in [
            TEST_HIP_STEP_PD,
            TEST_HIP_OSC_PD,
            TEST_HIP_SERIES_PD,
            TEST_HIP_FAN_PD,
            TEST_HIP_BANDPASS_PD,
            noarg.as_str(),
        ] {
            let m = build_from_text(&ctx, "c2h", pd);
            assert!(m.verify().is_ok(), "{:?}", m.verify().err());
            let ir = m.print_to_string().to_string();
            for flag in [
                " fast ", "reassoc", "contract", "afn", "nnan", "ninf", "nsz", "arcp",
            ] {
                assert!(!ir.contains(flag), "C2 violation: `{}`:\n{}", flag, ir);
            }
            for decl in ir.lines().filter(|l| l.starts_with("declare")) {
                assert!(
                    decl.contains("@llvm.fma.f32")
                        || decl.contains("@llvm.fabs.f32")
                        || decl.contains("@llvm.minnum.f32")
                        || decl.contains("@llvm.maxnum.f32"),
                    "unexpected declaration: {}",
                    decl
                );
            }
        }
        for pd in [
            TEST_LOP_OSC_PD,
            TEST_LOP_STEP_PD,
            TEST_LOP_SERIES_PD,
            TEST_LOP_FAN_PD,
            TEST_OSC_PD,
        ] {
            let ir = build_from_text(&ctx, "l", pd).print_to_string().to_string();
            assert!(!ir.contains("hip") && !ir.contains("_x1"), "{}", ir);
        }
    }

    // ---------------------------------------------------------------- noise~ ---
    // Cycle 21 (D45): hvcc's `noise~` composite with an explicit per-build seed.

    /// hvcc's VERBATIM `tests/pd/signal/test-noise.pd` (noise~ -> both dac~ inlets).
    const TEST_NOISE_PD: &str = "#N canvas 470 362 192 94 10;\n\
        #X obj 23 22 noise~;\n\
        #X obj 23 49 dac~;\n\
        #X connect 0 0 1 0;\n\
        #X connect 0 0 1 1;\n";

    /// Two noise~, dac~ FIRST in the file, the file-second noise~ (node 3) on L
    /// and the file-first noise~ (node 1, via `*~ 0.25`) on R: the graph walk
    /// meets node 3 first, so slot order != file order. Seeds must follow FILE
    /// order (hvcc's reduce order), not walk order.
    const TEST_NOISE2_ASYM_PD: &str = "#N canvas 0 0 400 300 10;\n\
        #X obj 20 80 dac~;\n\
        #X obj 20 20 noise~;\n\
        #X obj 20 50 *~ 0.25;\n\
        #X obj 120 20 noise~;\n\
        #X connect 1 0 2 0;\n\
        #X connect 2 0 0 1;\n\
        #X connect 3 0 0 0;\n";

    /// Seed -> folded init, produced by compiling hvcc's chain VERBATIM in C
    /// (HvControlRandom.c arithmetic, `* 8388610.0f`, `floorf`, `(int)`) with
    /// gcc -O2 (cycle-21 evidence section 2, `hv_init_ref.c`). Independent of the
    /// Rust implementation under test.
    const HVCC_C_INIT_TABLE: [(i64, i32); 10] = [
        (-1570393612, 6762049),
        (0, 545840),
        (1, 545840),
        (-1, 2183361),
        (2147483647, 5013065),
        (-2147483647, 6104746),
        (2029437491, 4314938),
        (1479280588, 8083215),
        (-756632512, 594376),
        (42, 6148080),
    ];

    /// A second, straight-line Rust transcription of hvcc's chain (reference).
    fn hvcc_noise_init_ref(seed: i64) -> i32 {
        let s = seed as i32;
        let st0: u32 = if s != 0 { s as u32 } else { 1 };
        let st1 = ((st0 as u64 * 279470273u64) % 4294967291u64) as u32;
        let f = ((st1 >> 9) as f32) * 0.000_000_119_209_29f32;
        (f * 8388610.0f32).floor() as i32
    }

    /// hvcc noise~ per-sample recurrence (HV_SIMD_NONE): `x *= 16807` (wrapping
    /// int), output `(float)x * 4.65661e-10f`, post-multiply state.
    fn hvcc_noise_ref(seed: i64, n: usize) -> Vec<f32> {
        let mut x = hvcc_noise_init_ref(seed);
        (0..n)
            .map(|_| {
                x = x.wrapping_mul(16807);
                (x as f32) * 4.65661e-10f32
            })
            .collect()
    }

    fn noise_module<'c>(ctx: &'c Context, pd: &str, seeds: &[i64]) -> Module<'c> {
        let patch = pdparse::parse_patch(pd).expect("parses");
        build_module_from_graph_seeded(ctx, "noise", &patch, Some(seeds)).expect("lowers")
    }

    /// The folded loadbang seed constant equals hvcc's C arithmetic for every
    /// tabulated seed, incl. seed 0 (-> state 1, same as seed 1), a negative seed
    /// and both int32 extremes; and equals the Rust reference transcription.
    #[test]
    fn noise_init_matches_hvcc_c_reference() {
        for (seed, want) in HVCC_C_INIT_TABLE {
            assert_eq!(hv_noise_init_state(seed), want, "seed {}", seed);
            assert_eq!(hvcc_noise_init_ref(seed), want, "ref seed {}", seed);
        }
        assert_eq!(hv_noise_init_state(0), hv_noise_init_state(1));
        // a 64-bit seed wraps like C's int conversion (2^31 -> INT_MIN)
        assert_eq!(
            hv_noise_init_state(2147483648),
            hv_noise_init_state(-2147483648)
        );
    }

    /// The emitted noise~ is exactly: one i32 slot (alloca + init store of the
    /// folded constant), ONE load and ONE store per sample, a WRAPPING `mul`
    /// (no nsw/nuw), `sitofp`, and an `fmul` by 4.65661e-10f.
    #[test]
    fn noise_emits_one_i32_slot_wrapping_mul_sitofp_fmul() {
        let ctx = Context::create();
        let ir = noise_module(&ctx, TEST_NOISE_PD, &[-1570393612])
            .print_to_string()
            .to_string();
        assert!(ir.contains("%noise0_x = alloca i32"), "{}", ir);
        assert!(ir.contains("store i32 6762049, ptr %noise0_x"), "{}", ir);
        assert_eq!(ir.matches("load i32, ptr %noise0_x").count(), 1, "{}", ir);
        assert_eq!(ir.matches("ptr %noise0_x, align").count(), 3, "{}", ir); // init st, ld, st
        assert!(ir.contains("%noise_s2 = mul i32 %noise_s, 16807"), "{}", ir);
        assert!(!ir.contains("mul nsw") && !ir.contains("mul nuw"), "{}", ir);
        assert!(
            ir.contains("%noise_f = sitofp i32 %noise_s2 to float"),
            "{}",
            ir
        );
        // LLVM >= 21 prints a float constant as the shortest decimal that
        // round-trips in FLOAT semantics (LLVM 11 printed the f64 hex form), so
        // parse the printed operand back and compare the f32 bits exactly.
        let line = ir
            .lines()
            .find(|l| l.contains("%noise_out = fmul float %noise_f, "))
            .unwrap_or_else(|| panic!("no noise_out fmul: {}", ir));
        let k: f32 = line.rsplit(", ").next().unwrap().trim().parse().unwrap();
        assert_eq!(k.to_bits(), 4.65661e-10f32.to_bits(), "{}", line);
        assert!(!ir.contains("noise1_x"), "one slot only: {}", ir);
    }

    /// JIT output is BIT-EXACT vs the Rust i32/f32 reference of hvcc's recurrence
    /// across 3 blocks (state persists across blocks), on L and R (fan-out: one
    /// state update per sample), for several seeds incl. 0 and a negative one.
    #[test]
    fn noise_jit_bit_exact_vs_hvcc_recurrence() {
        let ctx = Context::create();
        for seed in [-1570393612i64, 0, 2029437491, -1] {
            let m = noise_module(&ctx, TEST_NOISE_PD, &[seed]);
            let out = jit_render_blocks(&m, 64, 3);
            let (l, r) = split_lr(&out, 64);
            let want = hvcc_noise_ref(seed, 3 * 64);
            assert_eq!(
                l.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                want.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                "L seed {}",
                seed
            );
            assert_eq!(l, r, "R must equal L (one noise~, fanned) seed {}", seed);
            assert!(l.iter().any(|v| *v != 0.0) && l.iter().all(|v| v.abs() <= 1.0));
        }
    }

    /// Two noise~ get two distinct slots, and seeds are bound in FILE order even
    /// when the graph walk meets them in the other order.
    #[test]
    fn two_noises_get_two_slots_seeded_in_file_order() {
        let ctx = Context::create();
        let (s_first, s_second) = (527858760i64, 1038467211i64);
        let m = noise_module(&ctx, TEST_NOISE2_ASYM_PD, &[s_first, s_second]);
        let ir = m.print_to_string().to_string();
        assert!(ir.contains("%noise0_x = alloca i32") && ir.contains("%noise1_x = alloca i32"));
        assert_eq!(ir.matches("load i32, ptr %noise0_x").count(), 1);
        assert_eq!(ir.matches("load i32, ptr %noise1_x").count(), 1);
        let out = jit_render_blocks(&m, 32, 2);
        let (l, r) = split_lr(&out, 32);
        // L = file-second noise~ (node 3); R = file-first noise~ (node 1) * 0.25
        assert_eq!(l, hvcc_noise_ref(s_second, 64));
        let r_want: Vec<f32> = hvcc_noise_ref(s_first, 64)
            .iter()
            .map(|v| v * 0.25f32)
            .collect();
        assert_eq!(r, r_want);
        // swapping the seeds changes the render (the binding is live)
        let m2 = noise_module(&ctx, TEST_NOISE2_ASYM_PD, &[s_second, s_first]);
        assert_ne!(jit_render_blocks(&m2, 32, 2), out);
    }

    /// Missing seed / wrong seed count are honest hard errors; noise-free patches
    /// still build unseeded (byte-identical path), but reject a stray seed list.
    #[test]
    fn noise_missing_or_mismatched_seed_is_error() {
        let ctx = Context::create();
        let patch = pdparse::parse_patch(TEST_NOISE_PD).unwrap();
        let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
        assert!(err.contains("noise~") && err.contains("no seed"), "{}", err);
        let err = build_module_from_graph_seeded(&ctx, "m", &patch, Some(&[1, 2])).unwrap_err();
        assert!(
            err.contains("1 noise~") && err.contains("2 noise seed"),
            "{}",
            err
        );
        let p2 = pdparse::parse_patch(TEST_NOISE2_ASYM_PD).unwrap();
        assert!(build_module_from_graph_seeded(&ctx, "m", &p2, Some(&[1])).is_err());
        let osc = pdparse::parse_patch(TEST_OSC_PD).unwrap();
        assert!(build_module_from_graph(&ctx, "m", &osc).is_ok());
        assert!(build_module_from_graph_seeded(&ctx, "m", &osc, Some(&[1])).is_err());
    }

    /// Any edge into noise~ ("set state") is a hard error; creation args are
    /// ignored exactly as hvcc does (identical IR to a bare `noise~`).
    #[test]
    fn noise_inlet_edge_is_error_and_args_ignored() {
        let ctx = Context::create();
        let edge = "#N canvas 0 0 300 200 10;\n\
            #X obj 20 20 noise~;\n\
            #X obj 20 80 dac~;\n\
            #X obj 120 20 sig~ 3;\n\
            #X connect 2 0 0 0;\n\
            #X connect 0 0 1 0;\n\
            #X connect 0 0 1 1;\n";
        let p = pdparse::parse_patch(edge).unwrap();
        let err = build_module_from_graph_seeded(&ctx, "m", &p, Some(&[5])).unwrap_err();
        assert!(err.contains("noise~") && err.contains("inlet 0"), "{}", err);
        let bare = noise_module(&ctx, TEST_NOISE_PD, &[9])
            .print_to_string()
            .to_string();
        for args in ["5", "3 7"] {
            let pd = TEST_NOISE_PD.replace("noise~;", &format!("noise~ {};", args));
            let ir = noise_module(&ctx, &pd, &[9]).print_to_string().to_string();
            assert_eq!(ir, bare, "args {}", args);
        }
    }

    /// C2: no fast-math in any noise~ module; and the noise~ change leaves every
    /// noise-free anchor free of noise code (lop~/hip~/test-osc unchanged shape).
    #[test]
    fn noise_has_no_fast_math_and_anchors_untouched() {
        let ctx = Context::create();
        for (pd, seeds) in [
            (TEST_NOISE_PD, vec![1i64]),
            (TEST_NOISE2_ASYM_PD, vec![2, 3]),
        ] {
            let ir = noise_module(&ctx, pd, &seeds).print_to_string().to_string();
            for flag in [
                "fast", "reassoc", "contract", "afn", "nnan", "ninf", "nsz", "arcp",
            ] {
                assert!(!ir.contains(flag), "C2: `{}` in {}", flag, ir);
            }
            assert!(!ir.contains("call float @llvm.fma"), "{}", ir);
        }
        for pd in [
            TEST_OSC_PD,
            TEST_LOP_OSC_PD,
            TEST_LOP_STEP_PD,
            TEST_HIP_OSC_PD,
            TEST_HIP_STEP_PD,
        ] {
            let ir = build_from_text(&ctx, "a", pd).print_to_string().to_string();
            assert!(!ir.contains("noise"), "{}", ir);
        }
    }

    // ---- cycle 22 (D46): bp~ <fc> <q> over an internal biquad (__biquad_k~f) ----

    /// hvcc's bp~ loadbang chain compiled VERBATIM in C (`hv_bp_ref.c`, gcc -O2,
    /// glibc cosf/powf, values through `volatile` so nothing is constant-folded;
    /// cycle-22 evidence section 2): `(fc, q, sr, b0, a1, a2)` as raw f32 bits.
    /// Independent of the Rust/IR code under test. Includes min-1 clipping rows
    /// (22050/1, 20000/0.5), q <= 0 (-> max 0.001) and non-48k rates. The SAME
    /// table compiled for wasm32-wasi (wasi-libc cosf) printed identical bits.
    const HVCC_C_BP_TABLE: [(f32, f32, f32, u32, u32, u32); 14] = [
        (440.0, 10.0, 48000.0, 0x3a3e4fd7, 0xbffe1a7e, 0x3f7d0f41),
        (440.0, 10.0, 44100.0, 0x3a615b1f, 0xbffde53c, 0x3f7ccce5),
        (1000.0, 2.0, 48000.0, 0x3cc95d63, 0xbfed32b3, 0x3f5f9616),
        (500.0, 5.0, 48000.0, 0x3b054884, 0xbffc1ba8, 0x3f795781),
        (22050.0, 1.0, 48000.0, 0x40000000, 0x00000000, 0x00000000),
        (440.0, 1.0, 48000.0, 0x3c53241e, 0xbff0dafb, 0x3f635c31),
        (300.0, 3.0, 48000.0, 0x3ab1e831, 0xbffc7445, 0x3f795781),
        (20000.0, 0.5, 48000.0, 0x40000000, 0x00000000, 0x00000000),
        (441.0, 10.0, 48000.0, 0x3a3f2cf8, 0xbffe1925, 0x3f7d0d8b),
        (100.0, 0.0, 48000.0, 0x40000000, 0x80000000, 0x00000000),
        (100.0, -3.0, 48000.0, 0x40000000, 0x80000000, 0x00000000),
        (5000.0, 0.7, 96000.0, 0x3f199c85, 0xbf8115ef, 0x3e912e63),
        (1.0, 100.0, 48000.0, 0x2fbe4849, 0xbfffffea, 0x3f7fffd4),
        (12345.678, 3.3, 32000.0, 0x400190be, 0x3eccc978, 0x3d904aa5),
    ];

    /// JIT the REAL init emission (`bp_coeffs_ir`, the same helper
    /// `build_module_from_graph` calls) for one (fc, q) with sr a runtime
    /// argument, and return (b0, a1, a2).
    fn jit_bp_coeffs(fc: f32, q: f32, sr: f64) -> (f32, f32, f32) {
        use inkwell::targets::{InitializationConfig, Target};
        use inkwell::OptimizationLevel;
        Target::initialize_native(&InitializationConfig::default()).expect("native target");
        let ctx = Context::create();
        let m = ctx.create_module("bpc");
        let b = ctx.create_builder();
        let f32t = ctx.f32_type();
        let f64t = ctx.f64_type();
        let pt = ctx.ptr_type(AddressSpace::default());
        let fnt = ctx.void_type().fn_type(&[f64t.into(), pt.into()], false);
        let f = m.add_function("bp_coeffs", fnt, Some(Linkage::External));
        b.position_at_end(ctx.append_basic_block(f, "entry"));
        let sr_v = f.get_nth_param(0).unwrap().into_float_value();
        let out = f.get_nth_param(1).unwrap().into_pointer_value();
        let sr_f = b.build_float_trunc(sr_v, f32t, "srf").unwrap();
        let sr_nz = b
            .build_float_compare(
                inkwell::FloatPredicate::UNE,
                sr_f,
                f32t.const_float(0.0),
                "nz",
            )
            .unwrap();
        let (b0, a1, a2) = bp_coeffs_ir(&m, &b, f32t, sr_f, sr_nz, fc, q, 0);
        let i64t = ctx.i64_type();
        for (k, v) in [b0, a1, a2].into_iter().enumerate() {
            store_at(&b, f32t, out, i64t.const_int(k as u64, false), v);
        }
        b.build_return(None).unwrap();
        assert!(m.verify().is_ok(), "{:?}", m.verify().err());
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit engine");
        type CoeffFn = unsafe extern "C" fn(f64, *mut f32);
        let cf = unsafe { ee.get_function::<CoeffFn>("bp_coeffs") }.expect("bp_coeffs");
        let mut o = [f32::NAN; 3];
        unsafe { cf.call(sr, o.as_mut_ptr()) };
        (o[0], o[1], o[2])
    }

    /// A straight-line Rust transcription of hvcc's bp~ chain (test reference).
    /// The `* -1.0` are hvcc's literal `* -1` control objects, kept verbatim.
    #[allow(clippy::approx_constant, clippy::neg_multiply)]
    fn hvcc_bp_coeffs_ref(fc: f32, q: f32, sr: f32) -> (f32, f32, f32) {
        let qq = q.max(0.001f32);
        let fcx = fc * 6.28319f32;
        let omega = if sr != 0.0 { fcx / sr } else { 0.0 };
        let c2 = omega.cos() * 2.0f32;
        let onemr = (omega / qq).min(1.0f32);
        let r = (onemr * -1.0f32) + 1.0f32;
        let pw = if r > 0.0 { r * r } else { 0.0 };
        let a2 = (pw * -1.0f32) * -1.0f32;
        let a1 = (r * c2) * -1.0f32;
        let b0 = (onemr * 2.0f32) * (onemr + r * omega);
        (b0, a1, a2)
    }

    /// FOLDED-COEFFICIENT PROOF (Do-3/Do-8): the emitted init IR (JIT, calling this
    /// host's libm cosf) is BIT-EQUAL to hvcc's chain compiled in C, for every
    /// table row incl. the min-1 clip rows, q <= 0 and three sample rates; the
    /// Rust reference transcription agrees too.
    #[test]
    fn bp_coeffs_bit_exact_vs_hvcc_c_reference() {
        for (fc, q, sr, b0, a1, a2) in HVCC_C_BP_TABLE {
            let (jb0, ja1, ja2) = jit_bp_coeffs(fc, q, sr as f64);
            assert_eq!(
                (jb0.to_bits(), ja1.to_bits(), ja2.to_bits()),
                (b0, a1, a2),
                "IR fc={} q={} sr={}",
                fc,
                q,
                sr
            );
            let (rb0, ra1, ra2) = hvcc_bp_coeffs_ref(fc, q, sr);
            assert_eq!(
                (rb0.to_bits(), ra1.to_bits(), ra2.to_bits()),
                (b0, a1, a2),
                "ref fc={} q={} sr={}",
                fc,
                q,
                sr
            );
        }
    }

    /// hvcc `__hv_biquad_k_f` HV_SIMD_NONE recurrence, C left-to-right, f32.
    fn hvcc_biquad_ref(c: (f32, f32, f32), input: &[f32]) -> Vec<f32> {
        let (b0, a1, a2) = c;
        let (b1, b2) = (0.0f32, 0.0f32);
        let (mut xm1, mut xm2, mut ym1, mut ym2) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        input
            .iter()
            .map(|&x| {
                let y = b0 * x + b1 * xm1 + b2 * xm2 - a1 * ym1 - a2 * ym2;
                xm2 = xm1;
                xm1 = x;
                ym2 = ym1;
                ym1 = y;
                y
            })
            .collect()
    }

    fn table_coeffs(fc: f32, q: f32) -> (f32, f32, f32) {
        let row = HVCC_C_BP_TABLE
            .iter()
            .find(|r| r.0 == fc && r.1 == q && r.2 == 48000.0)
            .expect("row in table");
        (
            f32::from_bits(row.3),
            f32::from_bits(row.4),
            f32::from_bits(row.5),
        )
    }

    /// `<src> -> bp~<args> -> dac~` (both inlets).
    fn src_bp_pd(src: &str, bp_args: &str) -> String {
        format!(
            "#N canvas 0 0 300 200 10;\n\
             #X obj 23 21 {};\n\
             #X obj 23 51 bp~{};\n\
             #X obj 23 81 dac~;\n\
             #X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n\
             #X connect 1 0 2 1;\n",
            src, bp_args
        )
    }

    /// JIT RECURRENCE PROOF (Do-8): `sig~ 1 -> bp~ 500 5` (step response) and
    /// `sig~ -0.3 -> bp~ 1000 2` render BIT-EXACT vs the Rust f32 reference of
    /// hvcc's recurrence driven by the C-table coefficients, over 7 blocks of 64
    /// (state carried across block boundaries), on both dac~ channels.
    #[test]
    fn bp_jit_bit_exact_vs_hvcc_recurrence_over_blocks() {
        for (src, x, fc, q) in [
            ("sig~ 1", 1.0f32, 500.0f32, 5.0f32),
            ("sig~ -0.3", -0.3, 1000.0, 2.0),
        ] {
            let ctx = Context::create();
            let pd = src_bp_pd(src, &format!(" {} {}", fc, q));
            let m = build_from_text(&ctx, "bp", &pd);
            assert!(m.verify().is_ok(), "{:?}", m.verify().err());
            let (bs, nblk) = (64, 7);
            let (l, r) = split_lr(&jit_render_blocks(&m, bs, nblk), bs);
            let want = hvcc_biquad_ref(table_coeffs(fc, q), &vec![x; bs * nblk]);
            let bits = |v: &[f32]| v.iter().map(|f| f.to_bits()).collect::<Vec<_>>();
            assert_eq!(bits(&l), bits(&want), "{} L", pd);
            assert_eq!(bits(&r), bits(&want), "{} R", pd);
            assert!(want.iter().any(|v| v.abs() > 1e-3), "non-silent");
        }
    }

    /// CYCLE 22 CAPABILITY: bp~ lowers to four zero-initialised f32 cells, the
    /// init chain (cos via llvm.cos.f32, min/max intrinsics), and per sample
    /// exactly four loads + four stores of its cells, five fmul, two fadd, two
    /// fsub in hvcc's order — no fma on the biquad path, no fast-math.
    #[test]
    fn bp_emits_four_cells_and_hvcc_order() {
        let ctx = Context::create();
        let ir = build_from_text(&ctx, "bp", &src_bp_pd("sig~ 1", " 500 5"))
            .print_to_string()
            .to_string();
        for c in ["xm1", "xm2", "ym1", "ym2"] {
            assert!(ir.contains(&format!("%bp0_{} = alloca float", c)), "{}", ir);
            assert!(
                ir.contains(&format!("store float 0.000000e+00, ptr %bp0_{}", c)),
                "{}",
                ir
            );
            assert_eq!(
                ir.matches(&format!("load float, ptr %bp0_{}", c)).count(),
                1,
                "{}",
                ir
            );
        }
        assert!(
            ir.contains("call float @llvm.cos.f32(float %bp0_w)"),
            "{}",
            ir
        );
        assert!(
            ir.contains("%bp0_qq = call float @llvm.maxnum.f32"),
            "{}",
            ir
        );
        assert!(
            ir.contains("%bp0_onemr = call float @llvm.minnum.f32"),
            "{}",
            ir
        );
        let order = [
            "%bq_p0 = fmul float %bp0_b0,",
            "%bq_p1 = fmul float 0.000000e+00, %bq_xm1",
            "%bq_s1 = fadd float %bq_p0, %bq_p1",
            "%bq_p2 = fmul float 0.000000e+00, %bq_xm2",
            "%bq_s2 = fadd float %bq_s1, %bq_p2",
            "%bq_p3 = fmul float %bp0_a1, %bq_ym1",
            "%bq_s3 = fsub float %bq_s2, %bq_p3",
            "%bq_p4 = fmul float %bp0_a2, %bq_ym2",
            "%bq_y = fsub float %bq_s3, %bq_p4",
            "store float %bq_xm1, ptr %bp0_xm2",
            "store float 1.000000e+00, ptr %bp0_xm1",
            "store float %bq_ym1, ptr %bp0_ym2",
            "store float %bq_y, ptr %bp0_ym1",
        ];
        let mut at = 0;
        for needle in order {
            let pos = ir[at..]
                .find(needle)
                .unwrap_or_else(|| panic!("missing/out of order `{}`:\n{}", needle, ir));
            at += pos + needle.len();
        }
        assert!(!ir.contains("call float @llvm.fma"), "{}", ir);
        for flag in [
            "fast", "reassoc", "contract", "afn", "nnan", "ninf", "nsz", "arcp",
        ] {
            assert!(!ir.contains(flag), "C2: `{}` in {}", flag, ir);
        }
    }

    /// Two bp~ get two DISTINCT 4-cell states and coefficient sets, and each
    /// channel renders bit-exact vs its own reference (no shared state).
    #[test]
    fn two_bps_get_two_distinct_states() {
        let pd = "#N canvas 0 0 400 300 10;\n\
                  #X obj 23 21 sig~ 1;\n\
                  #X obj 23 51 bp~ 500 5;\n\
                  #X obj 123 51 bp~ 1000 2;\n\
                  #X obj 23 141 dac~;\n\
                  #X connect 0 0 1 0;\n\
                  #X connect 0 0 2 0;\n\
                  #X connect 1 0 3 0;\n\
                  #X connect 2 0 3 1;\n";
        let ctx = Context::create();
        let m = build_from_text(&ctx, "bp2", pd);
        let ir = m.print_to_string().to_string();
        for i in 0..2 {
            for c in ["xm1", "xm2", "ym1", "ym2", "b0", "a1", "a2"] {
                assert!(ir.contains(&format!("%bp{}_{} =", i, c)), "{}", ir);
            }
        }
        let bs = 48;
        let (l, r) = split_lr(&jit_render_blocks(&m, bs, 3), bs);
        let x = vec![1.0f32; bs * 3];
        assert_eq!(l, hvcc_biquad_ref(table_coeffs(500.0, 5.0), &x));
        assert_eq!(r, hvcc_biquad_ref(table_coeffs(1000.0, 2.0), &x));
        assert_ne!(l, r);
    }

    /// Defaults (Do-4): `bp~` == `bp~ 22050 1`, `bp~ 800` == `bp~ 800 1` (IR-identical).
    #[test]
    fn bp_defaults_follow_hv_arg() {
        let ctx = Context::create();
        let ir = |a: &str| {
            build_from_text(&ctx, "d", &src_bp_pd("osc~ 440", a))
                .print_to_string()
                .to_string()
        };
        assert_eq!(ir(""), ir(" 22050 1"));
        assert_eq!(ir(" 800"), ir(" 800 1"));
        assert_ne!(ir(" 800"), ir(" 800 2"));
    }

    /// Out of scope -> honest hard errors (Do-5): an edge into bp~ inlet 1 (fc)
    /// or inlet 2 (q); a non-numeric fc or q arg. `biquad~` stays unknown.
    #[test]
    fn bp_out_of_scope_is_error() {
        let ctx = Context::create();
        for inlet in [1, 2] {
            let pd = format!(
                "#N canvas 0 0 300 200 10;\n\
                 #X obj 23 21 osc~ 440;\n\
                 #X obj 23 51 bp~ 440 10;\n\
                 #X obj 23 81 dac~;\n\
                 #X obj 120 21 sig~ 1000;\n\
                 #X connect 0 0 1 0;\n\
                 #X connect 3 0 1 {};\n\
                 #X connect 1 0 2 0;\n\
                 #X connect 1 0 2 1;\n",
                inlet
            );
            let patch = pdparse::parse_patch(&pd).expect("parses");
            let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
            assert!(
                err.contains("bp~") && err.contains(&format!("inlet {}", inlet)),
                "{}",
                err
            );
        }
        for (args, which) in [(" foo 10", "fc"), (" 440 bar", "q")] {
            let patch = pdparse::parse_patch(&src_bp_pd("osc~ 440", args)).expect("parses");
            let err = build_module_from_graph(&ctx, "m", &patch).unwrap_err();
            assert!(
                err.contains("bp~") && err.contains(which) && err.contains("not a number"),
                "{}",
                err
            );
        }
        // biquad~ is a user object since cycle 31 (creation-arg coefficients).
        let patch = pdparse::parse_patch(&src_bp_pd("osc~ 440", " 1 2").replace("bp~", "biquad~"))
            .expect("parses");
        assert!(build_module_from_graph(&ctx, "m", &patch).is_ok());
    }

    /// The bp~ change leaves every bp-free anchor free of biquad code.
    #[test]
    fn bp_anchors_untouched() {
        let ctx = Context::create();
        for pd in [
            TEST_OSC_PD,
            TEST_LOP_OSC_PD,
            TEST_LOP_STEP_PD,
            TEST_HIP_OSC_PD,
            TEST_HIP_STEP_PD,
        ] {
            let ir = build_from_text(&ctx, "a", pd).print_to_string().to_string();
            assert!(
                !ir.contains("bp") && !ir.contains("bq_") && !ir.contains("llvm.cos"),
                "{}",
                ir
            );
        }
    }

    // ---------------------------------------------------------------------
    // CYCLE 23 (D47): signal s~/r~ (+ send~/receive~) with hvcc's var semantics.
    // ---------------------------------------------------------------------

    /// hvcc VERBATIM tests/pd/signal/test-send_receive.pd (dac~ inlet 1 unconnected).
    const TEST_SEND_RECEIVE_PD: &str = "#N canvas 433 131 228 233 10;\n\
        #X obj 51 96 s~ dog;\n\
        #X obj 51 126 r~ dog;\n\
        #X obj 51 156 dac~;\n\
        #X obj 51 36 osc~ 440;\n\
        #X obj 51 66 *~ 0.5;\n\
        #X connect 1 0 2 0;\n\
        #X connect 3 0 4 0;\n\
        #X connect 4 0 0 0;\n";

    /// The same graph WITHOUT s~/r~: `osc~ 440 -> *~ 0.5 -> dac~` inlet 0.
    const TEST_SEND_RECEIVE_DIRECT_PD: &str = "#N canvas 0 0 228 233 10;\n\
        #X obj 51 156 dac~;\n\
        #X obj 51 36 osc~ 440;\n\
        #X obj 51 66 *~ 0.5;\n\
        #X connect 1 0 2 0;\n\
        #X connect 2 0 0 0;\n";

    /// `phasor~ 100 -> s~ a; r~ a -> *~ 0.5 -> s~ b; r~ b -> dac~ L`. With
    /// `b_first` the s~ b / r~ b objects come first in the file, so hvcc
    /// registers name `b` first and reads var `a` BEFORE writing it (one-sample
    /// delay); otherwise it is a pure alias (generated C, evidence section 1).
    fn chain_pd(b_first: bool) -> String {
        let a_part =
            "#X obj 10 10 phasor~ 100;\n#X obj 10 40 s~ a;\n#X obj 10 70 r~ a;\n#X obj 10 100 *~ 0.5;\n";
        let b_part = "#X obj 10 130 s~ b;\n#X obj 10 160 r~ b;\n#X obj 10 190 dac~;\n";
        let (body, (ph, sa, ra, mul, sb, rb, dac)) = if b_first {
            (format!("{}{}", b_part, a_part), (3, 4, 5, 6, 0, 1, 2))
        } else {
            (format!("{}{}", a_part, b_part), (0, 1, 2, 3, 4, 5, 6))
        };
        format!(
            "#N canvas 0 0 300 300 10;\n{}#X connect {} 0 {} 0;\n#X connect {} 0 {} 0;\n#X connect {} 0 {} 0;\n#X connect {} 0 {} 0;\n",
            body, ph, sa, ra, mul, mul, sb, rb, dac
        )
    }

    /// Feedback: `phasor~ 100 -> +~` (left), `r~ fb -> +~` (right), `+~ -> *~ 0.5`,
    /// `*~ -> s~ fb` and `*~ -> dac~ L`. hvcc reads `fb` before writing it.
    const TEST_SR_FEEDBACK_PD: &str = "#N canvas 0 0 300 300 10;\n\
        #X obj 10 10 phasor~ 100;\n\
        #X obj 10 40 +~;\n\
        #X obj 10 70 *~ 0.5;\n\
        #X obj 10 100 s~ fb;\n\
        #X obj 100 10 r~ fb;\n\
        #X obj 10 140 dac~;\n\
        #X connect 0 0 1 0;\n\
        #X connect 4 0 1 1;\n\
        #X connect 1 0 2 0;\n\
        #X connect 2 0 3 0;\n\
        #X connect 2 0 5 0;\n";

    /// hvcc's 2-send shape: `phasor~ 100 -> s~ m`, `sig~ 0.25 -> s~ m`, `r~ m -> dac~`.
    const TEST_SR_MULTISEND_PD: &str = "#N canvas 0 0 300 300 10;\n\
        #X obj 10 10 phasor~ 100;\n\
        #X obj 10 40 s~ m;\n\
        #X obj 100 10 sig~ 0.25;\n\
        #X obj 100 40 s~ m;\n\
        #X obj 10 70 r~ m;\n\
        #X obj 10 140 dac~;\n\
        #X connect 0 0 1 0;\n\
        #X connect 2 0 3 0;\n\
        #X connect 4 0 5 0;\n\
        #X connect 4 0 5 1;\n";

    fn ir_body(m: &Module) -> String {
        // Drop the module-identifier/source-filename header lines.
        m.print_to_string()
            .to_string()
            .lines()
            .filter(|l| !l.starts_with("; ModuleID") && !l.starts_with("source_filename"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn lower_err(pd: &str) -> String {
        let ctx = Context::create();
        let patch = pdparse::parse_patch(pd).expect("patch must parse");
        let r = build_module_from_graph(&ctx, "e", &patch).map(|_| ());
        match r {
            Ok(()) => panic!("expected a hard error for:\n{}", pd),
            Err(e) => e,
        }
    }

    /// Parse: s~/r~ and send~/receive~ are Object nodes with one Sym name arg.
    #[test]
    fn sendrecv_parse_names() {
        let p = pdparse::parse_patch(TEST_SEND_RECEIVE_PD).unwrap();
        assert_eq!(p.nodes[0].name, "s~");
        assert_eq!(p.nodes[0].args, vec![pdparse::Arg::Sym("dog".into())]);
        assert_eq!(p.nodes[1].name, "r~");
        assert_eq!(p.nodes[1].args, vec![pdparse::Arg::Sym("dog".into())]);
        let t = TEST_SEND_RECEIVE_PD
            .replace(" s~ dog", " send~ dog")
            .replace(" r~ dog", " receive~ dog");
        let p = pdparse::parse_patch(&t).unwrap();
        assert_eq!(p.nodes[0].name, "send~");
        assert_eq!(p.nodes[1].name, "receive~");
    }

    /// hvcc writes before it reads for the verbatim patch, so r~ is a PURE
    /// alias: the IR is byte-identical to the same graph without s~/r~ (no
    /// state slot, no extra op). Same for reversed file order and send~/receive~.
    #[test]
    fn sendrecv_alias_ir_equals_direct_graph() {
        let ctx = Context::create();
        let a = build_from_text(&ctx, "sr", TEST_SEND_RECEIVE_PD);
        assert!(a.verify().is_ok(), "{:?}", a.verify().err());
        let b = build_from_text(&ctx, "sr", TEST_SEND_RECEIVE_DIRECT_PD);
        assert_eq!(ir_body(&a), ir_body(&b));
        assert!(!ir_body(&a).contains("srvar"));
        let rev = "#N canvas 433 131 228 233 10;\n#X obj 51 126 r~ dog;\n#X obj 51 96 s~ dog;\n#X obj 51 156 dac~;\n#X obj 51 36 osc~ 440;\n#X obj 51 66 *~ 0.5;\n#X connect 0 0 2 0;\n#X connect 3 0 4 0;\n#X connect 4 0 1 0;\n";
        let spell = TEST_SEND_RECEIVE_PD
            .replace(" s~ dog", " send~ dog")
            .replace(" r~ dog", " receive~ dog");
        for t in [rev.to_string(), spell] {
            let c = build_from_text(&ctx, "sr", &t);
            assert_eq!(ir_body(&c), ir_body(&b), "{}", t);
        }
    }

    /// The unconnected dac~ inlet renders silence (+0.0); JIT over 2 blocks.
    #[test]
    fn sendrecv_unconnected_dac_inlet_is_silent() {
        let ctx = Context::create();
        let m = build_from_text(&ctx, "sr", TEST_SEND_RECEIVE_PD);
        let out = jit_render_blocks(&m, 32, 2);
        let (l, r) = split_lr(&out, 32);
        assert!(r.iter().all(|x| x.to_bits() == 0), "R must be +0.0");
        assert!(l.iter().any(|x| x.abs() > 0.1), "L must be non-silent");
    }

    /// Fan-out: one s~ read by two r~ (L `*~ 0.5`, R `lop~ 500`). The source
    /// osc~ is evaluated ONCE per sample (2 fma = one osc~ kernel), no var slot.
    #[test]
    fn sendrecv_fanout_two_receives_share_one_source() {
        let pd = "#N canvas 0 0 400 400 10;\n#X obj 10 10 osc~ 440;\n#X obj 10 40 s~ x;\n#X obj 10 70 r~ x;\n#X obj 10 100 *~ 0.5;\n#X obj 100 70 r~ x;\n#X obj 100 100 lop~ 500;\n#X obj 10 140 dac~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 0 6 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 1;\n";
        let ctx = Context::create();
        let m = build_from_text(&ctx, "fan", pd);
        assert!(m.verify().is_ok(), "{:?}", m.verify().err());
        let ir = m.print_to_string().to_string();
        assert_eq!(ir.matches("call float @llvm.fma.f32").count(), 2, "{}", ir);
        assert!(ir.contains("lop0_ym") && !ir.contains("srvar"), "{}", ir);
    }

    /// Chain with `b` registered first: hvcc reads var `a` BEFORE writing it, so
    /// L[n] = 0.5 * phasor[n-1] (L[0] = 0); with `a` first it is a pure alias,
    /// L[n] = 0.5 * phasor[n]. JIT bit-exact vs the Rust reference over 3 blocks.
    #[test]
    fn sendrecv_delayed_var_jit_bit_exact_vs_hvcc_order() {
        let bs = 48;
        let n = 3 * bs;
        let ph = hvcc_phasor_ref(100.0, n);
        for b_first in [true, false] {
            let ctx = Context::create();
            let m = build_from_text(&ctx, "ch", &chain_pd(b_first));
            assert!(m.verify().is_ok(), "{:?}", m.verify().err());
            let ir = m.print_to_string().to_string();
            assert_eq!(ir.contains("%srvar0 = alloca float"), b_first, "{}", ir);
            let (l, r) = split_lr(&jit_render_blocks(&m, bs, 3), bs);
            for i in 0..n {
                let want = if b_first {
                    if i == 0 {
                        0.0f32
                    } else {
                        ph[i - 1] * 0.5
                    }
                } else {
                    ph[i] * 0.5
                };
                assert_eq!(
                    l[i].to_bits(),
                    want.to_bits(),
                    "b_first={} i={}",
                    b_first,
                    i
                );
                assert_eq!(r[i].to_bits(), 0);
            }
        }
    }

    /// Feedback loop through s~/r~: y[n] = (phasor[n] + y[n-1]) * 0.5, y[-1] = 0
    /// (hvcc: read fb, add, mul, write fb). JIT bit-exact over 3 blocks; one var
    /// slot, one load at sample start, one store at sample end.
    #[test]
    fn sendrecv_feedback_jit_bit_exact() {
        let bs = 40;
        let n = 3 * bs;
        let ph = hvcc_phasor_ref(100.0, n);
        let ctx = Context::create();
        let m = build_from_text(&ctx, "fb", TEST_SR_FEEDBACK_PD);
        assert!(m.verify().is_ok(), "{:?}", m.verify().err());
        let ir = m.print_to_string().to_string();
        assert_eq!(ir.matches("%srvar0 = alloca float").count(), 1, "{}", ir);
        assert_eq!(ir.matches("%srvar0_rd = load float").count(), 1, "{}", ir);
        let stores = ir
            .lines()
            .filter(|l| l.contains("store float") && l.contains("ptr %srvar0,"))
            .count();
        assert_eq!(stores, 2, "init + per-sample store\n{}", ir);
        let (l, _) = split_lr(&jit_render_blocks(&m, bs, 3), bs);
        let mut y = 0.0f32;
        for i in 0..n {
            y = (ph[i] + y) * 0.5;
            assert_eq!(l[i].to_bits(), y.to_bits(), "i={}", i);
        }
    }

    /// Two s~ with one name: hvcc's per-receive `__add~f(read0, read1)` (generated
    /// C verified for exactly 2 sends) -> one fadd, no var slot. JIT exact.
    #[test]
    fn sendrecv_two_sends_summed() {
        let ctx = Context::create();
        let m = build_from_text(&ctx, "ms", TEST_SR_MULTISEND_PD);
        let ir = m.print_to_string().to_string();
        assert!(ir.contains("fadd float") && !ir.contains("srvar"), "{}", ir);
        let out = jit_render(&m, 64);
        let ph = hvcc_phasor_ref(100.0, 64);
        for i in 0..64 {
            let want = ph[i] + 0.25f32;
            assert_eq!(out[i].to_bits(), want.to_bits());
            assert_eq!(out[64 + i].to_bits(), want.to_bits());
        }
    }

    /// Every unsupported/ill-formed s~/r~ shape is an honest HARD ERROR (C6),
    /// never a hang or stack overflow.
    #[test]
    fn sendrecv_out_of_scope_is_error() {
        let h = "#N canvas 0 0 300 300 10;\n";
        let cases: Vec<(&str, &str)> = vec![
            // edge INTO r~ (hvcc: "[receive~] inlet connections are not supported")
            ("#X obj 0 0 osc~ 440;\n#X obj 0 0 s~ a;\n#X obj 0 0 r~ a;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 2 0 3 0;\n", "incoming edge"),
            ("#X obj 0 0 osc~ 440;\n#X obj 0 0 s~;\n#X obj 0 0 r~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n", "no name"),
            ("#X obj 0 0 osc~ 440;\n#X obj 0 0 s~ 1;\n#X obj 0 0 r~ 1;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n", "numeric name"),
            ("#X obj 0 0 osc~ 440;\n#X obj 0 0 s~ $0-a;\n#X obj 0 0 r~ $0-a;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n", "contains `$`"),
            ("#X obj 0 0 osc~ 440;\n#X obj 0 0 s~ a b;\n#X obj 0 0 r~ a;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n", "exactly one name"),
            ("#X obj 0 0 r~ none;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n", "no connected s~"),
            ("#X obj 0 0 s~ a;\n#X obj 0 0 r~ a;\n#X obj 0 0 dac~;\n#X connect 1 0 2 0;\n", "no connected s~"),
            ("#X obj 0 0 osc~ 440;\n#X obj 0 0 s~ m;\n#X obj 0 0 s~ m;\n#X obj 0 0 s~ m;\n#X obj 0 0 r~ m;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 0 0 3 0;\n#X connect 4 0 5 0;\n", "3 connected s~"),
            ("#X obj 0 0 osc~ 440;\n#X obj 0 0 s~ m;\n#X obj 0 0 r~ m;\n#X obj 0 0 s~ m;\n#X obj 0 0 dac~;\n#X obj 0 0 *~ 0.5;\n#X connect 0 0 1 0;\n#X connect 2 0 5 0;\n#X connect 5 0 3 0;\n#X connect 5 0 4 0;\n", "2 sends"),
            // (cycle 25, R18: s~ fan-in is now SUMMED like hvcc, not an error —
            // see `fanin_*` tests; the former "more than one incoming" case is gone.)
            ("#X obj 0 0 osc~ 440;\n#X obj 0 0 s~ a;\n#X obj 0 0 r~ a;\n#X obj 0 0 dac~;\n#X connect 0 0 1 1;\n#X connect 2 0 3 0;\n", "inlet 1 is connected"),
            ("#X obj 0 0 osc~ 440;\n#X obj 0 0 s~ a;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n", "outgoing edge"),
            ("#X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n", "no connected inlet"),
        ];
        for (body, needle) in cases {
            let pd = format!("{}{}", h, body);
            let e = lower_err(&pd);
            assert!(
                e.contains(needle),
                "want `{}` in error `{}` for\n{}",
                needle,
                e,
                pd
            );
        }
    }

    /// C2: no fast-math flags on any s~/r~ shape (alias, delayed, feedback, sum).
    #[test]
    fn sendrecv_has_no_fast_math() {
        let ctx = Context::create();
        for pd in [
            TEST_SEND_RECEIVE_PD.to_string(),
            chain_pd(true),
            chain_pd(false),
            TEST_SR_FEEDBACK_PD.to_string(),
            TEST_SR_MULTISEND_PD.to_string(),
        ] {
            let ir = build_from_text(&ctx, "c2", &pd)
                .print_to_string()
                .to_string();
            for flag in [
                "fast", "reassoc", "contract", "afn", "nnan", "ninf", "nsz", "arcp",
            ] {
                assert!(!ir.contains(flag), "C2 violation: `{}` in\n{}", flag, ir);
            }
        }
    }

    /// Prior anchors carry no s~/r~ state (full byte-identity vs master a98aed1
    /// is checked by cmp in harness/evidence/send-receive-cycle23-native.txt).
    #[test]
    fn sendrecv_anchors_untouched() {
        let ctx = Context::create();
        for pd in [TEST_OSC_PD, TEST_LOP_OSC_PD, TEST_HIP_OSC_PD, TEST_MUL2_PD] {
            let ir = build_from_text(&ctx, "a", pd).print_to_string().to_string();
            assert!(!ir.contains("srvar"), "{}", ir);
        }
    }

    // ---- cycle 24 (D48, R13): persistent-state ABI ---------------------------

    /// Every state kind in ONE patch: osc~ (phase+inc), phasor~ (phase+inc),
    /// lop~ (ym, k, b), hip~ (ym, x1, b, g), bp~ (4 cells, a1, b0, a2), noise~
    /// (LCG), and a delayed s~/r~ var (feedback). 20 slots = 80 bytes.
    const TEST_CTX_ALLKINDS_PD: &str = "#N canvas 0 0 400 400 10;\n\
        #X obj 10 10 osc~ 440;\n\
        #X obj 60 10 phasor~ 110;\n\
        #X obj 10 40 lop~ 500;\n\
        #X obj 60 40 hip~ 200;\n\
        #X obj 110 40 bp~ 1000 4;\n\
        #X obj 110 10 noise~;\n\
        #X obj 10 70 +~;\n\
        #X obj 10 100 +~;\n\
        #X obj 10 130 +~;\n\
        #X obj 10 160 *~ 0.25;\n\
        #X obj 60 190 s~ fb;\n\
        #X obj 160 10 r~ fb;\n\
        #X obj 10 220 dac~;\n\
        #X connect 0 0 2 0;\n\
        #X connect 1 0 3 0;\n\
        #X connect 5 0 4 0;\n\
        #X connect 2 0 6 0;\n\
        #X connect 11 0 6 1;\n\
        #X connect 6 0 7 0;\n\
        #X connect 3 0 7 1;\n\
        #X connect 7 0 8 0;\n\
        #X connect 4 0 8 1;\n\
        #X connect 8 0 9 0;\n\
        #X connect 9 0 10 0;\n\
        #X connect 9 0 12 0;\n\
        #X connect 9 0 12 1;\n";

    /// A bp~ anchor (no noise~) for the JIT bit-exactness sweep.
    const TEST_CTX_BP_OSC_PD: &str = "#N canvas 0 0 300 200 10;\n\
        #X obj 23 21 osc~ 440;\n\
        #X obj 23 51 bp~ 1000 4;\n\
        #X obj 23 81 dac~;\n\
        #X connect 0 0 1 0;\n\
        #X connect 1 0 2 0;\n\
        #X connect 1 0 2 1;\n";

    fn build_ctx_from_text<'c>(ctx: &'c Context, text: &str, seeds: &[i64]) -> Module<'c> {
        let patch = pdparse::parse_patch(text).expect("patch must parse");
        let s = if seeds.is_empty() { None } else { Some(seeds) };
        build_ctx_module_from_graph_seeded(ctx, "pdlang_graph", &patch, s)
            .expect("ctx module must lower")
    }

    /// The function body of `@name` in printed IR (for per-function checks).
    fn ir_fn<'a>(ir: &'a str, name: &str) -> &'a str {
        let start = ir
            .find(&format!("@{}(", name))
            .unwrap_or_else(|| panic!("no @{} in IR", name));
        let end = ir[start..].find("\n}\n").expect("function end") + start;
        &ir[start..end]
    }

    /// JIT the ctx module: init once (on a 0xA5-garbage ctx), then process the
    /// `bs * nblk` frames per channel in chunks cycling through `parts`, and
    /// reassemble into the render file layout ([L bs][R bs] per block).
    fn jit_ctx_render(m: &Module, bs: usize, nblk: usize, parts: &[usize]) -> Vec<f32> {
        use inkwell::targets::{InitializationConfig, Target};
        use inkwell::OptimizationLevel;
        Target::initialize_native(&InitializationConfig::default()).expect("native target");
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit engine");
        type SizeFn = unsafe extern "C" fn() -> i32;
        type InitFn = unsafe extern "C" fn(*mut u8, f64);
        type ProcFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);
        let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.expect("size");
        let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.expect("init");
        let proc_ = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.expect("process");
        let sz = unsafe { size.call() } as usize;
        assert!(
            sz > 0 && sz.is_multiple_of(16),
            "ctx size {} not a positive multiple of 16",
            sz
        );
        // u128 storage => 16-byte aligned ctx, pre-filled with garbage.
        let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16];
        let cp = ctxbuf.as_mut_ptr() as *mut u8;
        let per = bs * nblk;
        let (mut l, mut r) = (vec![f32::NAN; per], vec![f32::NAN; per]);
        let mut chunk = vec![f32::NAN; 2 * parts.iter().max().unwrap()];
        unsafe { init.call(cp, 48000.0) };
        let (mut pos, mut k) = (0usize, 0usize);
        while pos < per {
            let c = parts[k % parts.len()].min(per - pos);
            k += 1;
            unsafe { proc_.call(cp, chunk.as_mut_ptr(), c as i32) };
            l[pos..pos + c].copy_from_slice(&chunk[..c]);
            r[pos..pos + c].copy_from_slice(&chunk[c..2 * c]);
            pos += c;
        }
        let mut out = Vec::with_capacity(2 * per);
        for b in 0..nblk {
            out.extend_from_slice(&l[b * bs..(b + 1) * bs]);
            out.extend_from_slice(&r[b * bs..(b + 1) * bs]);
        }
        out
    }

    /// The ctx module verifies, defines exactly the three ABI functions with the
    /// documented signatures, and does NOT define pdlang_render.
    #[test]
    fn ctx_module_verifies_with_three_entry_points() {
        let ctx = Context::create();
        let m = build_ctx_from_text(&ctx, TEST_CTX_ALLKINDS_PD, &[7]);
        m.verify().expect("ctx module verifies");
        let sz = m.get_function("pdlang_ctx_size").expect("pdlang_ctx_size");
        assert_eq!(sz.count_params(), 0);
        let init = m.get_function("pdlang_init").expect("pdlang_init");
        assert_eq!(init.count_params(), 2);
        let pr = m.get_function("pdlang_process").expect("pdlang_process");
        assert_eq!(pr.count_params(), 3);
        assert!(m.get_function("pdlang_render").is_none());
    }

    /// JIT `pdlang_init` + N x `pdlang_process` is BIT-EXACT vs JIT
    /// `pdlang_render`, per-block (n = bs), n = 1, and irregular partitions, for
    /// anchors covering every state kind.
    #[test]
    fn ctx_init_process_bit_exact_vs_render() {
        let (bs, nblk) = (64usize, 12usize);
        let anchors: [(&str, &str, &[i64]); 12] = [
            ("osc", TEST_OSC_PD, &[]),
            ("phasor2", TEST_PHASOR2_PD, &[]),
            ("lop_series", TEST_LOP_SERIES_PD, &[]),
            ("hip_fan", TEST_HIP_FAN_PD, &[]),
            ("hip_bandpass", TEST_HIP_BANDPASS_PD, &[]),
            ("bp_osc", TEST_CTX_BP_OSC_PD, &[]),
            ("noise2", TEST_NOISE2_ASYM_PD, &[11, -22]),
            ("sr_feedback", TEST_SR_FEEDBACK_PD, &[]),
            ("sr_multisend", TEST_SR_MULTISEND_PD, &[]),
            ("send_receive", TEST_SEND_RECEIVE_PD, &[]),
            ("wrap_osc", TEST_WRAP_OSC_PD, &[]),
            ("allkinds", TEST_CTX_ALLKINDS_PD, &[7]),
        ];
        for (name, pd, seeds) in anchors {
            let ctx = Context::create();
            let patch = pdparse::parse_patch(pd).expect("parse");
            let s = if seeds.is_empty() { None } else { Some(seeds) };
            let rm = build_module_from_graph_seeded(&ctx, "r", &patch, s).expect("render");
            let want = jit_render_blocks(&rm, bs, nblk);
            assert!(want.iter().any(|x| *x != 0.0), "{}: render is silent", name);
            for parts in [&[bs][..], &[1][..], &[1, 7, 64, 13, 100][..], &[777][..]] {
                // A fresh module per JIT engine (an engine takes ownership).
                let cm = build_ctx_from_text(&ctx, pd, seeds);
                let got = jit_ctx_render(&cm, bs, nblk, parts);
                let diff = want
                    .iter()
                    .zip(&got)
                    .position(|(a, b)| a.to_bits() != b.to_bits());
                assert!(
                    diff.is_none(),
                    "{} parts {:?}: first bit difference at {:?}",
                    name,
                    parts,
                    diff
                );
            }
        }
    }

    /// Cycle 50 (B19 step 13, docs/STATE-ABI.md 4s): every control table with at least one element
    /// gets `len` f32 words AFTER every other slot; `pdlang_init` writes hvcc's construction
    /// contents (`#A` values as pd2hv finalizes them, B59; a `table` object: zeros) into a garbage ctx, and
    /// `pdlang_ctx_size` covers them. A patch without a table has no such slot (unchanged IR).
    #[test]
    fn ctx_control_table_storage_init() {
        use inkwell::targets::{InitializationConfig, Target};
        use inkwell::OptimizationLevel;
        let text = "#N canvas 0 0 100 100 10;\n#X obj 10 10 osc~ 440;\n#X obj 10 40 dac~;\n\
            #N canvas 0 22 450 278 (subpatch) 0;\n#X array a 4 float 3;\n#A 0 1 0 -1;\n\
            #X restore 10 10 graph;\n#X obj 10 10 table z 2;\n#X obj 10 10 table e;\n\
            #X connect 0 0 1 0;\n";
        let patch = crate::pdtree::parse_patch_file("t.pd", text).expect("parses");
        let ctx = Context::create();
        let m =
            build_ctx_module_from_graph_seeded(&ctx, "pdlang_graph", &patch, None).expect("lowers");
        let ir = m.print_to_string().to_string();
        let init = ir_fn(&ir, "pdlang_init");
        let off = |name: &str| -> usize {
            let k = init
                .find(&format!(
                    "%{} = getelementptr inbounds i8, ptr %ctx, i32 ",
                    name
                ))
                .unwrap_or_else(|| panic!("no {} in init:\n{}", name, init));
            let rest = &init[k..];
            let rest = &rest[rest.find("i32 ").unwrap() + 4..];
            rest[..rest.find('\n').unwrap()].trim().parse().unwrap()
        };
        let (o0, o1) = (off("tab0_buf"), off("tab1_buf"));
        // B59 (cycle 51): `#X array a 4` with 3 `#A` values is finalized at its restore and
        // extended by max(4, 3) - 4 = 0 zeros; HLangTable then sets length = 3 values
        // (gui-cycle51/hvcc_quotes.txt [B1] [B6]), so tab0 is 3 words, not 4.
        assert_eq!(o1, o0 + 12, "tab1 follows tab0's 3 words");
        assert!(
            !init.contains("%tab2_buf"),
            "a zero-length table has no slot"
        );
        assert!(ir.contains("@pdlang_tab0_init = private constant [3 x float]"));
        Target::initialize_native(&InitializationConfig::default()).expect("native target");
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit engine");
        type SizeFn = unsafe extern "C" fn() -> i32;
        type InitFn = unsafe extern "C" fn(*mut u8, f64);
        let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.expect("size");
        let initf = unsafe { ee.get_function::<InitFn>("pdlang_init") }.expect("init");
        let sz = unsafe { size.call() } as usize;
        assert!(sz >= o1 + 8 && sz.is_multiple_of(16));
        let mut buf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16];
        unsafe { initf.call(buf.as_mut_ptr() as *mut u8, 48000.0) };
        let bytes: &[u8] = unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const u8, sz) };
        let word = |o: usize| f32::from_le_bytes(bytes[o..o + 4].try_into().unwrap());
        let got: Vec<f32> = (0..5).map(|i| word(o0 + 4 * i)).collect();
        assert_eq!(got, vec![1.0, 0.0, -1.0, 0.0, 0.0]);
        // no table: no tab slot at all
        let plain = build_ctx_from_text(
            &ctx,
            "#N canvas 0 0 100 100 10;\n#X obj 10 10 osc~ 440;\n\
            #X obj 10 40 dac~;\n#X connect 0 0 1 0;\n",
            &[],
        );
        assert!(!plain.print_to_string().to_string().contains("tab0"));
    }

    /// `pdlang_ctx_size` covers every slot: the all-kinds patch has 20 four-byte
    /// slots (80 bytes), every kind's slot is named in pdlang_init, and NO state
    /// is an alloca in init or process (only process's loop counter `%i`).
    #[test]
    fn ctx_size_covers_every_state_kind() {
        let ctx = Context::create();
        let m = build_ctx_from_text(&ctx, TEST_CTX_ALLKINDS_PD, &[7]);
        let ir = m.print_to_string().to_string();
        assert!(
            ir_fn(&ir, "pdlang_ctx_size").contains("ret i32 80"),
            "{}",
            ir_fn(&ir, "pdlang_ctx_size")
        );
        let init = ir_fn(&ir, "pdlang_init");
        for slot in [
            "%phase_l",
            "%phase_r",
            "%lop",
            "_ym",
            "%hip",
            "_x1",
            "_xm1",
            "_xm2",
            "_ym1",
            "_ym2",
            "%noise0_x",
            "%srvar0",
            "%osc0_inc",
            "%osc1_inc",
            "_k",
            "_g",
            "_b0",
            "_a2",
        ] {
            assert!(
                init.contains(slot),
                "slot {} missing from pdlang_init:\n{}",
                slot,
                init
            );
        }
        assert!(
            !init.contains("alloca"),
            "state alloca in pdlang_init:\n{}",
            init
        );
        let pr = ir_fn(&ir, "pdlang_process");
        assert_eq!(pr.matches("alloca").count(), 1, "{}", pr);
        assert!(pr.contains("%i = alloca i64"), "{}", pr);
        // A stateless patch still gets one 16-byte unit (malloc(0) is not portable).
        let m0 = build_ctx_from_text(&ctx, TEST_SIG_PD, &[]);
        let ir0 = m0.print_to_string().to_string();
        assert!(ir_fn(&ir0, "pdlang_ctx_size").contains("ret i32 16"));
    }

    /// Two ctx instances are independent (no hidden globals) and re-init resets
    /// a used ctx (JIT, all-kinds patch incl. noise~ and the feedback var).
    #[test]
    fn ctx_instances_independent_and_reinit_resets() {
        use inkwell::targets::{InitializationConfig, Target};
        use inkwell::OptimizationLevel;
        let ctx = Context::create();
        let m = build_ctx_from_text(&ctx, TEST_CTX_ALLKINDS_PD, &[7]);
        assert!(
            m.get_globals().next().is_none(),
            "ctx module must have no globals"
        );
        Target::initialize_native(&InitializationConfig::default()).expect("native target");
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit");
        type InitFn = unsafe extern "C" fn(*mut u8, f64);
        type ProcFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);
        let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
        let pr = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.unwrap();
        let (n, blocks) = (32usize, 20usize);
        let mut a = vec![0u128; 5];
        let mut b = vec![!0u128; 5];
        let (pa, pb) = (a.as_mut_ptr() as *mut u8, b.as_mut_ptr() as *mut u8);
        let run = |p: *mut u8, out: &mut Vec<f32>| {
            let mut blk = vec![0f32; 2 * n];
            unsafe { pr.call(p, blk.as_mut_ptr(), n as i32) };
            out.extend_from_slice(&blk);
        };
        let (mut oa, mut ob, mut solo) = (Vec::new(), Vec::new(), Vec::new());
        unsafe {
            init.call(pa, 48000.0);
            init.call(pb, 48000.0);
        }
        for _ in 0..blocks {
            run(pa, &mut oa);
            run(pb, &mut ob);
        }
        // Re-init the USED ctx `a` and render solo.
        unsafe { init.call(pa, 48000.0) };
        for _ in 0..blocks {
            run(pa, &mut solo);
        }
        let bits = |v: &Vec<f32>| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
        assert!(oa.iter().any(|x| *x != 0.0));
        assert_eq!(bits(&oa), bits(&ob), "interleaved instances differ");
        assert_eq!(bits(&oa), bits(&solo), "re-init did not reset the ctx");
    }

    /// C2: zero fast-math flags in every ctx module the sweep builds.
    #[test]
    fn ctx_module_has_no_fast_math() {
        let ctx = Context::create();
        for (pd, seeds) in [
            (TEST_OSC_PD, &[][..]),
            (TEST_CTX_ALLKINDS_PD, &[7][..]),
            (TEST_CTX_BP_OSC_PD, &[][..]),
            (TEST_HIP_BANDPASS_PD, &[][..]),
            (TEST_NOISE2_ASYM_PD, &[1, 2][..]),
            (TEST_SR_MULTISEND_PD, &[][..]),
        ] {
            let ir = build_ctx_from_text(&ctx, pd, seeds)
                .print_to_string()
                .to_string();
            for flag in [
                "fast", "reassoc", "contract", "afn", "nnan", "ninf", "arcp", "nsz",
            ] {
                assert!(!ir.contains(flag), "C2: `{}` in ctx IR:\n{}", flag, ir);
            }
        }
    }

    /// The render (alloca) path IR is UNCHANGED by the cycle-24 refactor: the
    /// `pdlang_graph` module of every TEST_*_PD anchor, emitted to a native object
    /// and THEN printed exactly as `render-emit-mul` does (emission sets the
    /// datalayout and codegen-prepare folds the empty latch blocks), hashes
    /// (FNV-1a 64) to the `.ll` master fd07f25's `render-emit-mul` wrote for it
    /// (noise seeds 1..k, as in the cycle-24 evidence cmp). Cycle 29 (B6/R24):
    /// RE-BASELINED once to LLVM 23.1.4 / inkwell 0.11 (opaque pointers, new
    /// attribute + constant printing); parity of every anchor re-proven vs hvcc
    /// in `harness/evidence/toolchain-cycle29.txt`. Cycle 34 (R27 + B3):
    /// RE-BASELINED once more — the ONLY IR changes are the dac~ accumulation
    /// `%dac_l/%dac_r = fadd float s, 0.0` and the `%i` alloca moved to `entry`
    /// (every hunk classified by `harness/evidence/outfix-cycle34/classify_ll.py`;
    /// old hashes reproduced from the master 7d5979d binary by `anchor_hashes.py`).
    #[test]
    fn render_path_ir_unchanged_by_ctx_refactor() {
        fn fnv1a(b: &[u8]) -> u64 {
            b.iter().fold(0xcbf29ce484222325u64, |h, x| {
                (h ^ *x as u64).wrapping_mul(0x100000001b3)
            })
        }
        let anchors: [(&str, &[i64], u64); 37] = [
            (TEST_ADD2_PD, &[], 0x1019a52de0bb5c2e),
            (TEST_ADD_PD, &[], 0x7ba21ab404ff9bd7),
            (TEST_CLIP_OSC_PD, &[], 0x5d0ce5e73cddf4c7),
            (TEST_CLIP_PD, &[], 0x97633b475495dc01),
            (TEST_DIV2_PD, &[], 0xc2c920739a124f9e),
            (TEST_DIV_PD, &[], 0x98e800ff47871674),
            (TEST_HIP_BANDPASS_PD, &[], 0x84e8e38de82b4c53),
            (TEST_HIP_FAN_PD, &[], 0xcc0699388756105e),
            (TEST_HIP_OSC_PD, &[], 0xfb9bc530caf98c2b),
            (TEST_HIP_SERIES_PD, &[], 0x14858afc60e64459),
            (TEST_HIP_STEP_PD, &[], 0x7ba3b860e9bb0d92),
            (TEST_LOP_FAN_PD, &[], 0x02c880074cc800b9),
            (TEST_LOP_OSC_PD, &[], 0xd589bda3b70bc511),
            (TEST_LOP_SERIES_PD, &[], 0x7a5edf79fb971c8f),
            (TEST_LOP_STEP_PD, &[], 0xd078a191bfb353f6),
            (TEST_MAX2_PD, &[], 0x366ec1badf4cacf6),
            (TEST_MAX_SCALAR_PD, &[], 0x831d902b10f44255),
            (TEST_MIN2_PD, &[], 0xf11105412c325a14),
            (TEST_MIN_SCALAR_PD, &[], 0xfeba15f910e65a2b),
            (TEST_MUL2_PD, &[], 0x661742348a8fe42e),
            (TEST_MUL_PD, &[], 0x5af047d548285ea3),
            (TEST_NOISE2_ASYM_PD, &[1, 2], 0x4887a36072a4c806),
            (TEST_NOISE_PD, &[1], 0x067f1241f68af1e5),
            (TEST_OSC_PD, &[], 0xd9fcdd1cc584da00),
            (TEST_PHASOR2_PD, &[], 0xc7f7cb84eac2cc5c),
            (TEST_SEND_RECEIVE_DIRECT_PD, &[], 0xc4d483caefcb1e14),
            (TEST_SEND_RECEIVE_PD, &[], 0xc4d483caefcb1e14),
            (TEST_SIG_MUL_PD, &[], 0x5af047d548285ea3),
            (TEST_SIG_NOARG_PD, &[], 0x4da99f5b3d44559e),
            (TEST_SIG_PD, &[], 0x9d8eeba4d295f9ea),
            (TEST_SR_FEEDBACK_PD, &[], 0x7638df72f9f93bbf),
            (TEST_SR_MULTISEND_PD, &[], 0x7f822520188197b3),
            (TEST_SUB2_PD, &[], 0xff6c647a892c3576),
            (TEST_SUB_PD, &[], 0x45b50178a795105b),
            (TEST_WRAP_NEG_PD, &[], 0x3a765c775cadb021),
            (TEST_WRAP_OSC_PD, &[], 0x79eb4a16806c92ac),
            (TEST_WRAP_PD, &[], 0x8bd917c7913d5035),
        ];
        for (i, (pd, seeds, want)) in anchors.iter().enumerate() {
            let ctx = Context::create();
            let patch = pdparse::parse_patch(pd).expect("parse");
            let s = if seeds.is_empty() { None } else { Some(*seeds) };
            let m = build_module_from_graph_seeded(&ctx, "pdlang_graph", &patch, s).expect("lower");
            let obj = std::env::temp_dir().join(format!(
                "pdlang_c24_lock_{}_{}.o",
                std::process::id(),
                i
            ));
            crate::emit_native_object(&m, &obj).expect("native emit");
            let _ = std::fs::remove_file(&obj);
            let ir = m.print_to_string().to_string();
            assert_eq!(
                fnv1a(ir.as_bytes()),
                *want,
                "anchor #{} render IR changed vs the cycle-34 (R27 + B3) re-baseline:\n{}",
                i,
                ir
            );
        }
    }

    // ---------------------------------------------------------------------
    // Cycle 25 (R18): signal-inlet FAN-IN = hvcc's implicit left-fold sum.
    // ---------------------------------------------------------------------

    /// A patch: `objs` (one `#X obj` each, index = position) and `conns`
    /// `(src, dst, inlet)` in `#X connect` order.
    fn fanin_pd(objs: &[&str], conns: &[(usize, usize, usize)]) -> String {
        let mut s = String::from("#N canvas 0 0 300 300 10;\n");
        for o in objs {
            s.push_str(&format!("#X obj 0 0 {};\n", o));
        }
        for (a, b, i) in conns {
            s.push_str(&format!("#X connect {} 0 {} {};\n", a, b, i));
        }
        s
    }

    /// One per-sample f32 source of the Rust reference.
    #[derive(Clone, Copy)]
    enum RefSrc {
        K(f32),
        Ph(f64),
    }

    fn ref_src(s: RefSrc, n: usize) -> Vec<f32> {
        match s {
            RefSrc::K(k) => vec![k; n],
            RefSrc::Ph(f) => hvcc_phasor_ref(f, n),
        }
    }

    /// hvcc `cascade_expansion` reference: `((c0 + c1) + c2) + ..` per sample.
    fn ref_fold(srcs: &[RefSrc], n: usize) -> Vec<f32> {
        let cols: Vec<Vec<f32>> = srcs.iter().map(|s| ref_src(*s, n)).collect();
        (0..n)
            .map(|t| {
                let mut acc = cols[0][t];
                for c in &cols[1..] {
                    acc += c[t];
                }
                acc
            })
            .collect()
    }

    fn src_obj(s: RefSrc) -> String {
        match s {
            RefSrc::K(k) => format!("sig~ {:e}", k),
            RefSrc::Ph(f) => format!("phasor~ {}", f),
        }
    }

    /// JIT: 2/3/4 edges into dac~ L in a NON-sorted connect order are summed
    /// bit-exactly as hvcc's left fold in connect order (all sources here are
    /// abstraction graphs, which hvcc never re-orders), and the reference
    /// DISCRIMINATES the order (a different association gives other bits).
    #[test]
    fn fanin_jit_bit_exact_vs_hvcc_fold_2_3_4() {
        let ctx = Context::create();
        let (bs, nblk) = (64usize, 4usize);
        let n = bs * nblk;
        // (sources in file order, connect order as indices into them)
        let cases: Vec<(Vec<RefSrc>, Vec<usize>)> = vec![
            (vec![RefSrc::Ph(440.0), RefSrc::K(0.37)], vec![1, 0]),
            (
                vec![RefSrc::K(1e8), RefSrc::Ph(440.0), RefSrc::K(-1e8)],
                vec![2, 0, 1],
            ),
            (
                vec![
                    RefSrc::K(1e8),
                    RefSrc::Ph(440.0),
                    RefSrc::K(-1e8),
                    RefSrc::Ph(330.0),
                ],
                vec![1, 3, 0, 2],
            ),
        ];
        for (srcs, order) in cases {
            let mut objs = vec!["dac~".to_string()];
            objs.extend(srcs.iter().map(|s| src_obj(*s)));
            let objs_ref: Vec<&str> = objs.iter().map(|s| s.as_str()).collect();
            let conns: Vec<(usize, usize, usize)> = order.iter().map(|&k| (k + 1, 0, 0)).collect();
            let pd = fanin_pd(&objs_ref, &conns);
            let m = build_from_text(&ctx, "fanin", &pd);
            assert!(m.verify().is_ok(), "{:?}", m.verify().err());
            let out = jit_render_blocks(&m, bs, nblk);
            let in_order: Vec<RefSrc> = order.iter().map(|&k| srcs[k]).collect();
            let want = ref_fold(&in_order, n);
            for b in 0..nblk {
                for i in 0..bs {
                    let got = out[b * 2 * bs + i];
                    assert_eq!(
                        got.to_bits(),
                        want[b * bs + i].to_bits(),
                        "fan-in L sample {} of\n{}",
                        b * bs + i,
                        pd
                    );
                    assert_eq!(out[b * 2 * bs + bs + i], 0.0, "R must be silent");
                }
            }
            if order.len() >= 3 {
                // File order (a plausible wrong model) is measurably different.
                assert_ne!(ref_fold(&srcs, n), want, "case does not discriminate order");
            }
        }
    }

    /// hvcc's REDUCE re-appends a binop source's connection (file order) and its
    /// remap re-appends an r~'s (InletOrder): verified orders, checked directly.
    #[test]
    fn fanin_order_replays_hvcc_rewrites() {
        // d_binsrc: 0 dac, 1 sig 1e8, 2 +~ 0.5, 3 sig 7, 4 sig -1e8, 5 max~ 2, 6 sig 3
        // connect into dac L: 5, 2, 4, 1 -> hvcc (generated C): [4, 1, 2, 5]
        let pd = fanin_pd(
            &[
                "dac~",
                "sig~ 1e+08",
                "+~ 0.5",
                "sig~ 7",
                "sig~ -1e+08",
                "max~ 2",
                "sig~ 3",
            ],
            &[
                (3, 2, 0),
                (6, 5, 0),
                (5, 0, 0),
                (2, 0, 0),
                (4, 0, 0),
                (1, 0, 0),
            ],
        );
        let p = pdparse::parse_patch(&pd).unwrap();
        let io = InletOrder::build(&p);
        let srcs: Vec<usize> = io
            .edges(0, 0)
            .iter()
            .map(|&i| p.edges[i].src_node)
            .collect();
        assert_eq!(srcs, vec![4, 1, 2, 5]);
        // and the JIT value is hvcc's ((-1e8 + 1e8) + 7.5) + max(3, 2) = 10.5
        // (connect order would give ((3 + 7.5) - 1e8) + 1e8 = 8).
        let ctx = Context::create();
        let out = jit_render_blocks(&build_from_text(&ctx, "b", &pd), 16, 1);
        assert!(out[..16].iter().all(|x| *x == 10.5), "{:?}", &out[..16]);

        // r~ source: remap re-appends it. 0 dac, 1 r~ y, 2 sig 1e8, 3 sig -1e8,
        // 4 s~ y, 5 phasor 440 -> s~ y ; dac L connect: 1, 2, 3 -> [2, 3, 1]
        let pd = fanin_pd(
            &[
                "dac~",
                "r~ y",
                "sig~ 1e+08",
                "sig~ -1e+08",
                "s~ y",
                "phasor~ 440",
            ],
            &[(5, 4, 0), (1, 0, 0), (2, 0, 0), (3, 0, 0)],
        );
        let p = pdparse::parse_patch(&pd).unwrap();
        let io = InletOrder::build(&p);
        let srcs: Vec<usize> = io
            .edges(0, 0)
            .iter()
            .map(|&i| p.edges[i].src_node)
            .collect();
        assert_eq!(srcs, vec![2, 3, 1]);
        let out = jit_render_blocks(&build_from_text(&ctx, "r", &pd), 16, 1);
        assert_eq!(&out[..16], &hvcc_phasor_ref(440.0, 16)[..]);

        // Identity split, `+~ 0` BEFORE its binop source in file order: the split
        // sees connect order [max, 1e8, -1e8, ph] -> c0 = max~, rest = rest.
        let early = fanin_pd(
            &[
                "dac~",
                "+~ 0",
                "max~ 0.2",
                "phasor~ 440",
                "sig~ 1e+08",
                "sig~ -1e+08",
                "phasor~ 300",
            ],
            &[
                (3, 2, 0),
                (2, 1, 0),
                (4, 1, 0),
                (5, 1, 0),
                (6, 1, 0),
                (1, 0, 0),
            ],
        );
        let p = pdparse::parse_patch(&early).unwrap();
        let io = InletOrder::build(&p);
        assert!(io.ident_split.contains(&1));
        let c0: Vec<usize> = io
            .edges(1, 0)
            .iter()
            .map(|&i| p.edges[i].src_node)
            .collect();
        let rest: Vec<usize> = io
            .edges(1, IDENT_REST_INLET)
            .iter()
            .map(|&i| p.edges[i].src_node)
            .collect();
        assert_eq!((c0, rest), (vec![2], vec![4, 5, 6]));
        // `-~ 0` AFTER its binop source: max~ is re-appended BEFORE the split.
        let late = fanin_pd(
            &[
                "dac~",
                "max~ 0.2",
                "phasor~ 440",
                "sig~ 1e+08",
                "sig~ -1e+08",
                "phasor~ 300",
                "-~ 0",
            ],
            &[
                (2, 1, 0),
                (5, 6, 0),
                (1, 6, 0),
                (3, 6, 0),
                (4, 6, 0),
                (6, 0, 0),
            ],
        );
        let p = pdparse::parse_patch(&late).unwrap();
        let io = InletOrder::build(&p);
        let c0: Vec<usize> = io
            .edges(6, 0)
            .iter()
            .map(|&i| p.edges[i].src_node)
            .collect();
        let rest: Vec<usize> = io
            .edges(6, IDENT_REST_INLET)
            .iter()
            .map(|&i| p.edges[i].src_node)
            .collect();
        assert_eq!((c0, rest), (vec![5], vec![3, 4, 1]));
        // value: ph300 + ((1e8 + -1e8) + max(ph440, 0.2)) — and `-~ 0` SUMS.
        let out = jit_render_blocks(&build_from_text(&ctx, "l", &late), 32, 1);
        let (a, b) = (hvcc_phasor_ref(300.0, 32), hvcc_phasor_ref(440.0, 32));
        for t in 0..32 {
            let want = a[t] + ((1e8f32 + -1e8f32) + b[t].max(0.2));
            assert_eq!(out[t].to_bits(), want.to_bits(), "sample {}", t);
        }
    }

    /// Fan-in into every summing inlet kind lowers, and the ctx ABI renders the
    /// SAME bits as the render path (both share the lowering).
    #[test]
    fn fanin_ctx_matches_render_all_inlet_kinds() {
        let ctx = Context::create();
        let pds = [
            // *~ left, two-signal *~ right, dac~ L+R
            fanin_pd(
                &[
                    "dac~",
                    "*~ 0.5",
                    "osc~ 440",
                    "phasor~ 220",
                    "*~",
                    "osc~ 100",
                    "osc~ 330",
                    "sig~ 0.3",
                ],
                &[
                    (3, 1, 0),
                    (2, 1, 0),
                    (1, 0, 0),
                    (5, 4, 0),
                    (7, 4, 1),
                    (6, 4, 1),
                    (4, 0, 1),
                    (2, 0, 1),
                ],
            ),
            // lop~ / hip~ / bp~ / clip~ / wrap~ / s~
            fanin_pd(
                &[
                    "dac~",
                    "lop~ 2000",
                    "hip~ 50",
                    "bp~ 800 4",
                    "clip~ -0.3 0.4",
                    "wrap~",
                    "osc~ 440",
                    "phasor~ 220",
                    "s~ q",
                    "r~ q",
                ],
                &[
                    (6, 1, 0),
                    (7, 1, 0),
                    (6, 2, 0),
                    (7, 2, 0),
                    (6, 3, 0),
                    (7, 3, 0),
                    (6, 4, 0),
                    (7, 4, 0),
                    (6, 5, 0),
                    (7, 5, 0),
                    (1, 0, 0),
                    (2, 0, 0),
                    (3, 8, 0),
                    (4, 8, 0),
                    (5, 8, 0),
                    (9, 0, 1),
                ],
            ),
        ];
        for pd in &pds {
            let p = pdparse::parse_patch(pd).unwrap();
            let r = build_module_from_graph(&ctx, "r", &p).expect("render lowers");
            let c = build_ctx_module_from_graph_seeded(&ctx, "c", &p, None).expect("ctx lowers");
            let a = jit_render_blocks(&r, 64, 3);
            let b = jit_ctx_render(&c, 64, 3, &[17, 64, 1, 100]);
            assert!(a.iter().any(|x| *x != 0.0), "silent render for\n{}", pd);
            assert_eq!(
                a.iter().map(|x| x.to_bits()).collect::<Vec<_>>(),
                b.iter().map(|x| x.to_bits()).collect::<Vec<_>>(),
                "ctx != render for\n{}",
                pd
            );
            let ir = r.print_to_string().to_string();
            for flag in [
                "fast", "reassoc", "contract", "afn", "nnan", "ninf", "nsz", "arcp",
            ] {
                assert!(!ir.contains(flag), "C2 violation `{}`", flag);
            }
        }
    }

    /// Unverified shapes are HARD ERRORS, never a silent drop (C6).
    #[test]
    fn fanin_unverified_shapes_are_errors() {
        let cases: Vec<(String, &str)> = vec![
            // `*~ 0` (hvcc deletes it with its connections) feeding a fan-in
            (
                fanin_pd(
                    &["dac~", "*~ 0", "osc~ 440", "osc~ 220"],
                    &[(2, 1, 0), (1, 0, 0), (3, 0, 0)],
                ),
                "`*~ 0`",
            ),
            // signal into the right inlet of a scalar-arg binop
            (
                fanin_pd(
                    &["dac~", "*~ 0.5", "osc~ 440", "osc~ 220"],
                    &[(2, 1, 0), (3, 1, 1), (1, 0, 0)],
                ),
                "scalar arg",
            ),
            // any edge into sig~ (control-only inlet)
            (
                fanin_pd(&["dac~", "sig~ 1", "osc~ 440"], &[(2, 1, 0), (1, 0, 0)]),
                "sig~ (node 1) inlet 0 is connected",
            ),
        ];
        for (pd, needle) in cases {
            let e = lower_err(&pd);
            assert!(
                e.contains(needle),
                "want `{}` in `{}` for\n{}",
                needle,
                e,
                pd
            );
        }
    }

    /// A single connection takes the unchanged path: no `+ 0`, no fold, the
    /// SAME IR as before (the 47-anchor .ll/.o cmp sweep vs 39631b0 is in
    /// harness/evidence/fanin-cycle25-native.txt); here: a 1-edge inlet emits NO fold add
    /// while a k-edge inlet emits exactly k - 1 (the fold), plus — since cycle 34
    /// (R27) — the ONE dac~ output accumulation `fadd s, 0.0` of the connected
    /// channel (inlet 1 is unconnected: no add there), nothing else. (test-osc's
    /// own byte-identity is `graph_walk_test_osc_matches_committed_wasm_ref`.)
    #[test]
    fn fanin_single_edge_ir_unchanged() {
        let ctx = Context::create();
        let objs = [
            "dac~",
            "phasor~ 100",
            "phasor~ 200",
            "phasor~ 300",
            "phasor~ 400",
        ];
        for k in 1..=4usize {
            let conns: Vec<(usize, usize, usize)> = (1..=k).rev().map(|s| (s, 0, 0)).collect();
            let ir = ir_body(&build_from_text(&ctx, "m", &fanin_pd(&objs, &conns)));
            assert_eq!(ir.matches(" = fadd float").count(), k, "k={}\n{}", k, ir);
            assert_eq!(ir.matches("%dac_l = fadd float").count(), 1, "k={}", k);
            assert_eq!(ir.matches("%dac_r = fadd").count(), 0, "k={}", k);
        }
    }

    /// MUTANT helper (cycle 34 tests): replace every use of the dac~ output
    /// accumulation `%dac_l` / `%dac_r` in function `f` by its operand 0 (the raw
    /// signal) and erase it, i.e. the pre-cycle-34 lowering `O = s`.
    fn strip_dac_accumulation(m: &Module, f: &str) -> usize {
        use inkwell::values::BasicValue;
        let func = m.get_function(f).expect("function");
        let mut n = 0;
        for bb in func.get_basic_blocks() {
            let mut cur = bb.get_first_instruction();
            while let Some(ins) = cur {
                cur = ins.get_next_instruction();
                let nm = ins.get_name().and_then(|c| c.to_str().ok()).unwrap_or("");
                if nm == "dac_l" || nm == "dac_r" {
                    let s = ins
                        .get_operand(0)
                        .and_then(|o| o.value())
                        .and_then(|v| v.as_instruction_value())
                        .expect("dac~ operand 0 is a runtime instruction");
                    ins.replace_all_uses_with(&s);
                    ins.erase_from_basic_block();
                    n += 1;
                }
            }
        }
        n
    }

    /// R27 (cycle 34): hvcc's dac~ is `__add~f(s, O)` with `O` zeroed per block
    /// (HLangDac.py:41-56, Heavy_NAME.cpp:230-233), so a channel stores `s + 0.0f`
    /// and an UNCONNECTED channel stores the zeroed buffer `+0.0`. A runtime
    /// `-0.0` (`phasor~ 0` -> `*~ -1` = `__neg~f`) into dac~ inlet 0 only: L is
    /// `+0.0` bit-exactly (0x00000000) and R (unconnected) `+0.0`, render AND ctx
    /// (partitioned); the R channel emits NO add. Discriminating: the MUTANT with
    /// the accumulation stripped stores `-0.0` (0x80000000) on L.
    #[test]
    fn dac_signed_zero_and_unconnected_channel() {
        let pd = fanin_pd(&["phasor~ 0", "*~ -1", "dac~"], &[(0, 1, 0), (1, 2, 0)]);
        let (bs, nblk) = (8, 3);
        for mutant in [false, true] {
            let ctx = Context::create();
            let m = build_from_text(&ctx, "z", &pd);
            let ir = ir_body(&m);
            assert_eq!(ir.matches("%dac_l = fadd float %").count(), 1, "{}", ir);
            assert!(!ir.contains("%dac_r"), "unconnected R: no add\n{}", ir);
            if mutant {
                assert_eq!(strip_dac_accumulation(&m, "pdlang_render"), 1);
            }
            let out = jit_render_blocks(&m, bs, nblk);
            let want_l = if mutant { 0x8000_0000u32 } else { 0 };
            for b in 0..nblk {
                for i in 0..bs {
                    let l = out[b * 2 * bs + i].to_bits();
                    let r = out[b * 2 * bs + bs + i].to_bits();
                    assert_eq!(l, want_l, "mutant={} L b{} i{}", mutant, b, i);
                    assert_eq!(r, 0, "mutant={} R b{} i{}", mutant, b, i);
                }
            }
            let cctx = Context::create();
            let cm = build_ctx_from_text(&cctx, &pd, &[]);
            let cir = ir_fn(&cm.print_to_string().to_string(), "pdlang_process").to_string();
            assert_eq!(cir.matches("%dac_l = fadd float %").count(), 1, "{}", cir);
            assert!(!cir.contains("%dac_r"), "{}", cir);
            if mutant {
                assert_eq!(strip_dac_accumulation(&cm, "pdlang_process"), 1);
            }
            let co = jit_ctx_render(&cm, bs, nblk, &[1, 5, 3]);
            for b in 0..nblk {
                for i in 0..bs {
                    assert_eq!(
                        co[b * 2 * bs + i].to_bits(),
                        want_l,
                        "ctx mutant={}",
                        mutant
                    );
                    assert_eq!(co[b * 2 * bs + bs + i].to_bits(), 0, "ctx R");
                }
            }
        }
    }

    /// R27 (cycle 34): the dac~ accumulation comes AFTER hvcc's fan-in fold
    /// (`cascade_expansion` folds the inlet's connections into ONE signal, which
    /// HLangDac's `__add~f` takes on inlet 0: `fold(c0..ck) + O`, never
    /// `((O + c0) + c1)..`). IR: the stored value is `%dac_l = fadd <last fold
    /// add>, 0.0` with the fold result as operand 0. Values: the f32 fold order
    /// is hvcc's connect order — `((1e8 + 1) + -1e8) + 0 = +0.0` vs `((1e8 +
    /// -1e8) + 1) + 0 = 1.0` — render AND ctx; and a fold of two `-0.0` edges
    /// (`-0 + -0 = -0`) stores `+0.0` on both channels.
    #[test]
    fn dac_fanin_fold_then_accumulate_in_hvcc_order() {
        // structure, on runtime sources (no constant folding)
        let ctx = Context::create();
        let pd = fanin_pd(
            &["dac~", "phasor~ 100", "phasor~ 200", "phasor~ 300"],
            &[(3, 0, 0), (1, 0, 0), (2, 0, 0)],
        );
        let ir = ir_body(&build_from_text(&ctx, "o", &pd));
        let folds: Vec<&str> = ir
            .lines()
            .map(str::trim)
            .filter(|l| l.contains(" = fadd float") && !l.starts_with("%dac_"))
            .collect();
        assert_eq!(folds.len(), 2, "{}", ir);
        let last = folds[1].split(" = ").next().unwrap();
        let dac = ir
            .lines()
            .map(str::trim)
            .find(|l| l.starts_with("%dac_l = fadd float"))
            .expect("dac_l");
        assert_eq!(
            dac,
            format!("%dac_l = fadd float {}, 0.000000e+00", last),
            "{}",
            ir
        );
        // values: hvcc's fold order, then + 0.0
        for (conns, want) in [
            (&[(1usize, 0usize, 0usize), (2, 0, 0), (3, 0, 0)], 0.0f32),
            (&[(1, 0, 0), (3, 0, 0), (2, 0, 0)], 1.0f32),
        ] {
            let pd = fanin_pd(&["dac~", "sig~ 1e8", "sig~ 1", "sig~ -1e8"], conns);
            let ctx = Context::create();
            let out = jit_render(&build_from_text(&ctx, "v", &pd), 4);
            let cctx = Context::create();
            let co = jit_ctx_render(&build_ctx_from_text(&cctx, &pd, &[]), 4, 2, &[3, 1]);
            for v in out[..4]
                .iter()
                .chain(co[..4].iter())
                .chain(co[8..12].iter())
            {
                assert_eq!(v.to_bits(), want.to_bits(), "{:?}", conns);
            }
        }
        // two -0.0 edges (sig~ -1 * sig~ 0 twice) into each channel -> +0.0
        let pd = fanin_pd(
            &["dac~", "sig~ -1", "sig~ 0", "*~", "*~"],
            &[
                (1, 3, 0),
                (2, 3, 1),
                (2, 4, 0),
                (1, 4, 1),
                (3, 0, 0),
                (4, 0, 0),
                (4, 0, 1),
                (3, 0, 1),
            ],
        );
        let ctx = Context::create();
        let out = jit_render(&build_from_text(&ctx, "nz", &pd), 4);
        let cctx = Context::create();
        let co = jit_ctx_render(&build_ctx_from_text(&cctx, &pd, &[]), 4, 1, &[4]);
        for v in out.iter().chain(co.iter()) {
            assert_eq!(v.to_bits(), 0, "two -0.0 edges -> +0.0");
        }
    }

    // ---- cycle 26 (R16): hvcc fma_replacement -> llvm.fma.f32 ----------------

    /// A patch from `(object, ...)` + `(src, outlet, dst, inlet)` lists.
    fn fma_pd(objs: &[String], conns: &[(usize, usize, usize, usize)]) -> String {
        let mut s = String::from("#N canvas 0 0 300 300 10;\n");
        for (i, o) in objs.iter().enumerate() {
            s.push_str(&format!("#X obj 10 {} {};\n", 10 + 30 * i, o));
        }
        for (a, b, c, d) in conns {
            s.push_str(&format!("#X connect {} {} {} {};\n", a, b, c, d));
        }
        s
    }

    fn fma_calls(ir: &str) -> usize {
        ir.matches("call float @llvm.fma.f32").count()
    }

    /// True iff the IR has an `fadd float` OTHER than the dac~ output
    /// accumulation (`%dac_l` / `%dac_r = fadd float <s>, 0.000000e+00`, R27).
    fn has_non_dac_fadd(ir: &str) -> bool {
        ir.lines().any(|l| {
            l.contains("fadd float")
                && !(l.trim_start().starts_with("%dac_l = fadd float")
                    || l.trim_start().starts_with("%dac_r = fadd float"))
        })
    }

    fn assert_no_fast_math(ir: &str, what: &str) {
        for flag in [
            " fast ", "reassoc", "contract", " afn ", " nnan ", " ninf ", " nsz ", " arcp ",
        ] {
            assert!(!ir.contains(flag), "C2: flag `{}` in {} IR", flag, what);
        }
    }

    /// Deterministic "hard" f32 triples: exact-residual cancellations
    /// (`c = -(a*b rounded)`, where the fused result is the non-zero rounding
    /// error and the unfused one is 0), ties, and LCG-random near-cancellations.
    fn hard_triples() -> Vec<(f32, f32, f32)> {
        let mut v = vec![
            // (1+2^-12)^2 = 1 + 2^-11 + 2^-24: the 2^-24 tie rounds away unfused.
            (
                f32::from_bits(0x3F80_0800),
                f32::from_bits(0x3F80_0800),
                -f32::from_bits(0x3F80_1000),
            ),
            (0.1, 10.0, -1.0),
            (1.0 / 3.0, 3.0, -1.0),
            (0.3, 220.0 / 48000.0, 0.7),
        ];
        let mut s: u32 = 0x1234_5678;
        let mut next = || {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            s
        };
        while v.len() < 24 {
            let a = f32::from_bits(0x3F00_0000 | (next() >> 9));
            let b = f32::from_bits(0x3E00_0000 | (next() >> 9));
            let p = a * b;
            let c = f32::from_bits((-p).to_bits().wrapping_add((next() % 5).wrapping_sub(2)));
            v.push((a, b, c));
        }
        v
    }

    /// Fused shape `sig~ a -> *~ (sig~ b) -> +~ <- sig~ c` and the scalar-arg
    /// shape `sig~ a -> *~ b -> +~ c`: JIT output bit-exact vs `f32::mul_add`
    /// (one rounding) on every hard triple, render AND ctx IR carry
    /// `llvm.fma.f32` with no fast-math flag; and the triples DISCRIMINATE (the
    /// two-rounding `a*b+c` differs on at least half of them).
    #[test]
    fn fma_fused_shape_is_bit_exact_mul_add() {
        let ctx = Context::create();
        let mut discriminating = 0;
        let triples = hard_triples();
        for (i, &(a, b, c)) in triples.iter().enumerate() {
            let two_sig = fma_pd(
                &[
                    format!("sig~ {:?}", a),
                    format!("sig~ {:?}", b),
                    "*~".into(),
                    format!("sig~ {:?}", c),
                    "+~".into(),
                    "dac~".into(),
                ],
                &[
                    (0, 0, 2, 0),
                    (1, 0, 2, 1),
                    (2, 0, 4, 0),
                    (3, 0, 4, 1),
                    (4, 0, 5, 0),
                ],
            );
            let scalar = fma_pd(
                &[
                    format!("sig~ {:?}", a),
                    format!("*~ {:?}", b),
                    format!("+~ {:?}", c),
                    "dac~".into(),
                ],
                &[(0, 0, 1, 0), (1, 0, 2, 0), (2, 0, 3, 0)],
            );
            let want = a.mul_add(b, c);
            if (a * b + c).to_bits() != want.to_bits() {
                discriminating += 1;
            }
            for (what, pd) in [("two-signal", &two_sig), ("scalar", &scalar)] {
                let patch = pdparse::parse_patch(pd).unwrap();
                let m = build_module_from_graph(&ctx, "fma", &patch).unwrap();
                let ir = m.print_to_string().to_string();
                assert_eq!(fma_calls(&ir), 1, "{} #{}: one fused op\n{}", what, i, ir);
                assert!(
                    !ir.contains("fmul float"),
                    "{} #{}: no fmul left\n{}",
                    what,
                    i,
                    ir
                );
                assert!(
                    !has_non_dac_fadd(&ir),
                    "{} #{}: no fadd left (but the dac~ accumulation)\n{}",
                    what,
                    i,
                    ir
                );
                assert_no_fast_math(&ir, what);
                let cm = build_ctx_module_from_graph_seeded(&ctx, "fmac", &patch, None).unwrap();
                let cir = cm.print_to_string().to_string();
                assert_eq!(fma_calls(&cir), 1, "ctx {} #{}", what, i);
                assert_no_fast_math(&cir, "ctx");
                let out = jit_render(&m, 4);
                for (k, x) in out.iter().take(4).enumerate() {
                    assert_eq!(
                        x.to_bits(),
                        want.to_bits(),
                        "{} #{} sample {}: fma({:?},{:?},{:?}) = {:?}, got {:?}",
                        what,
                        i,
                        k,
                        a,
                        b,
                        c,
                        want,
                        x
                    );
                }
            }
        }
        assert!(
            discriminating * 2 >= triples.len(),
            "hard triples must separate fused from unfused ({} of {})",
            discriminating,
            triples.len()
        );
    }

    /// Non-fusing shapes keep plain fmul + fadd/fsub (hvcc builds no `__fma~f`):
    /// `*~` fan-out 2, `*~` into the `-~` RIGHT inlet, `*~ -1` (`__neg~f`), a
    /// `*~` straight into dac~, and `*~` into the `-~` LEFT inlet (`__fms~f`,
    /// HV_SIMD_NONE `(a*b)-c`, two roundings = fmul + fsub).
    #[test]
    fn fma_non_fusing_shapes_keep_fmul() {
        let ctx = Context::create();
        let s = |x: &str| x.to_string();
        let cases: Vec<(&str, String, &str)> = vec![
            (
                "fan-out",
                fma_pd(
                    &[
                        s("phasor~ 220"),
                        s("*~ 0.3"),
                        s("sig~ 0.7"),
                        s("+~"),
                        s("dac~"),
                    ],
                    &[
                        (0, 0, 1, 0),
                        (1, 0, 3, 0),
                        (2, 0, 3, 1),
                        (3, 0, 4, 0),
                        (1, 0, 4, 1),
                    ],
                ),
                "fadd float",
            ),
            (
                "sub-right",
                fma_pd(
                    &[
                        s("phasor~ 220"),
                        s("*~ 0.3"),
                        s("sig~ 0.7"),
                        s("-~"),
                        s("dac~"),
                    ],
                    &[(0, 0, 1, 0), (1, 0, 3, 1), (2, 0, 3, 0), (3, 0, 4, 0)],
                ),
                "fsub float",
            ),
            (
                "sub-left-fms",
                fma_pd(
                    &[
                        s("phasor~ 220"),
                        s("*~ 0.3"),
                        s("sig~ 0.7"),
                        s("-~"),
                        s("dac~"),
                    ],
                    &[(0, 0, 1, 0), (1, 0, 3, 0), (2, 0, 3, 1), (3, 0, 4, 0)],
                ),
                "fsub float",
            ),
            (
                "neg1",
                fma_pd(
                    &[
                        s("phasor~ 220"),
                        s("*~ -1"),
                        s("sig~ 0.7"),
                        s("+~"),
                        s("dac~"),
                    ],
                    &[(0, 0, 1, 0), (1, 0, 3, 0), (2, 0, 3, 1), (3, 0, 4, 0)],
                ),
                "fadd float",
            ),
            (
                "into-dac",
                fma_pd(
                    &[s("phasor~ 220"), s("*~ 0.3"), s("dac~")],
                    &[(0, 0, 1, 0), (1, 0, 2, 0), (1, 0, 2, 1)],
                ),
                "fmul float",
            ),
        ];
        for (what, pd, op) in &cases {
            let patch = pdparse::parse_patch(pd).unwrap();
            let ir = build_module_from_graph(&ctx, "nf", &patch)
                .unwrap()
                .print_to_string()
                .to_string();
            assert_eq!(fma_calls(&ir), 0, "{}: must not fuse\n{}", what, ir);
            assert!(ir.contains("fmul float"), "{}: fmul kept\n{}", what, ir);
            assert!(ir.contains(op), "{}: `{}` kept\n{}", what, op, ir);
            assert_no_fast_math(&ir, what);
        }
        // The fms value really is the two-rounding (a*b)-c (hvcc HV_SIMD_NONE).
        let (a, b, c) = hard_triples()[0];
        let pd = fma_pd(
            &[
                format!("sig~ {:?}", a),
                format!("*~ {:?}", b),
                format!("-~ {:?}", -c),
                "dac~".into(),
            ],
            &[(0, 0, 1, 0), (1, 0, 2, 0), (2, 0, 3, 0)],
        );
        let m = build_module_from_graph(&ctx, "fms", &pdparse::parse_patch(&pd).unwrap()).unwrap();
        let out = jit_render(&m, 2);
        assert_eq!(out[0].to_bits(), (a * b - (-c)).to_bits());
        assert_ne!(
            out[0].to_bits(),
            a.mul_add(b, c).to_bits(),
            "fms is NOT fused"
        );
    }

    /// Two fusable `*~` into ONE `+~`: hvcc fuses the lower node index (object
    /// dict = file order) and the other stays an fmul feeding the fma's third
    /// input — for the mul on either inlet.
    #[test]
    fn fma_two_candidates_lower_index_wins() {
        let ctx = Context::create();
        let (a1, b1, _) = hard_triples()[0];
        let (a2, b2) = (f32::from_bits(0x3F80_0800), -f32::from_bits(0x3F80_1000));
        let want = a1.mul_add(b1, a2 * b2);
        let other = a2.mul_add(b2, a1 * b1);
        assert_ne!(
            want.to_bits(),
            other.to_bits(),
            "test values must discriminate"
        );
        for lo_inlet in [0usize, 1] {
            let pd = fma_pd(
                &[
                    format!("sig~ {:?}", a1),
                    format!("*~ {:?}", b1),
                    format!("sig~ {:?}", a2),
                    format!("*~ {:?}", b2),
                    "+~".into(),
                    "dac~".into(),
                ],
                &[
                    (0, 0, 1, 0),
                    (2, 0, 3, 0),
                    (1, 0, 4, lo_inlet),
                    (3, 0, 4, 1 - lo_inlet),
                    (4, 0, 5, 0),
                ],
            );
            let m =
                build_module_from_graph(&ctx, "two", &pdparse::parse_patch(&pd).unwrap()).unwrap();
            let ir = m.print_to_string().to_string();
            assert_eq!(fma_calls(&ir), 1, "{}", ir);
            assert_eq!(
                jit_render(&m, 2)[0].to_bits(),
                want.to_bits(),
                "inlet {}",
                lo_inlet
            );
        }
    }

    /// A `*~` into a 3-edge dac~ fan-in fuses into its cascade `__add~f`, and a
    /// chain fuses each stage (an fma feeding a later fusable add, and a `*~`
    /// fed by an fma).
    #[test]
    fn fma_fanin_and_chain() {
        let ctx = Context::create();
        let s = |x: &str| x.to_string();
        let fanin = fma_pd(
            &[
                s("sig~ 0.1"),
                s("*~ 0.3"),
                s("sig~ 0.7"),
                s("sig~ 0.125"),
                s("dac~"),
            ],
            &[(0, 0, 1, 0), (1, 0, 4, 0), (2, 0, 4, 0), (3, 0, 4, 0)],
        );
        let ir = build_from_text(&ctx, "fi", &fanin)
            .print_to_string()
            .to_string();
        assert_eq!(fma_calls(&ir), 1, "{}", ir);
        let chain = fma_pd(
            &[
                s("sig~ 0.1"),
                s("*~ 0.3"),
                s("sig~ 0.7"),
                s("+~"),
                s("*~ 0.9"),
                s("+~ 0.05"),
                s("dac~"),
            ],
            &[
                (0, 0, 1, 0),
                (1, 0, 3, 0),
                (2, 0, 3, 1),
                (3, 0, 4, 0),
                (4, 0, 5, 0),
                (5, 0, 6, 0),
            ],
        );
        let m = build_from_text(&ctx, "ch", &chain);
        let ir = m.print_to_string().to_string();
        assert_eq!(fma_calls(&ir), 2, "{}", ir);
        assert!(
            !ir.contains("fmul float") && !has_non_dac_fadd(&ir),
            "{}",
            ir
        );
        let first = 0.1f32.mul_add(0.3, 0.7);
        assert_eq!(
            jit_render(&m, 2)[0].to_bits(),
            first.mul_add(0.9, 0.05).to_bits()
        );
    }

    /// Shapes whose hvcc rewrite was NOT verified are hard errors (C6): a `*~`
    /// into an identity pass-through `+~ 0` (hvcc re-routes the connection
    /// before fma_replacement).
    #[test]
    fn fma_unverified_shape_is_error() {
        let ctx = Context::create();
        let s = |x: &str| x.to_string();
        let pd = fma_pd(
            &[
                s("sig~ 0.1"),
                s("*~ 0.3"),
                s("+~ 0"),
                s("sig~ 0.7"),
                s("+~"),
                s("dac~"),
            ],
            &[
                (0, 0, 1, 0),
                (1, 0, 2, 0),
                (2, 0, 4, 0),
                (3, 0, 4, 1),
                (4, 0, 5, 0),
            ],
        );
        let err = build_module_from_graph(&ctx, "e", &pdparse::parse_patch(&pd).unwrap())
            .expect_err("must be a hard error");
        assert!(err.contains("pass-through"), "{}", err);
    }

    // ============ cycle 27: abs~ / exp~ / q8_sqrt~ + cos~ composite ============

    /// `<src> -> <obj> -> dac~` (both inlets).
    /// The parsed `sig~ k` constant is `k` itself, sign of zero included (read
    /// from the PARSE, since the dac~ accumulation (R27) stores `-0.0` as
    /// `+0.0`), and the `sig~ k -> *~ 1 -> dac~` render `id` is hvcc's `k + 0.0f`.
    fn assert_sig_round_trip(id: &[f32], k: f32) {
        let p = pdparse::parse_patch(&unop_pd(&format!("sig~ {:e}", k), "*~ 1")).unwrap();
        let a = p
            .nodes
            .iter()
            .find(|n| n.name == "sig~")
            .and_then(|n| n.args.first())
            .and_then(|a| a.as_num())
            .expect("sig~ arg");
        assert_eq!((a as f32).to_bits(), k.to_bits(), "sig~ {:e} parse", k);
        assert_eq!(
            id[0].to_bits(),
            (std::hint::black_box(k) + 0.0).to_bits(),
            "sig~ {:e} round-trip (k + 0.0f)",
            k
        );
    }

    /// Cycle 57 (w1-cyclone2, D-OP1): every cyclone transcendental op is ONE `nobuiltin` call to
    /// the libm float function hvcc's HV_SIMD_NONE C calls (HvUtils.h:238-250), never an LLVM
    /// math intrinsic and never vanilla cos~'s polynomial; asin~ / acos~ / acosh~ / atanh~ add
    /// `__bitsafe~f` as `fabs(x) < inf ? x : 0` (fcmp olt + select, no call).
    #[test]
    fn cyclone_trig_libm_calls_ir_shape() {
        for (obj, f, safe) in [
            ("cyclone/sinx~", "sinf", false),
            ("cosx~", "cosf", false),
            ("cyclone/tanx~", "tanf", false),
            ("cyclone/asin~", "asinf", true),
            ("acos~", "acosf", true),
            ("cyclone/atan~", "atanf", false),
            ("sinh~", "sinhf", false),
            ("cyclone/cosh~", "coshf", false),
            ("tanh~", "tanhf", false),
            ("cyclone/asinh~", "asinhf", false),
            ("cyclone/acosh~", "acoshf", true),
            ("atanh~", "atanhf", true),
        ] {
            let ctx = Context::create();
            let m = build_from_text(&ctx, "tr", &unop_pd("sig~ 0.25", obj));
            assert!(m.verify().is_ok(), "{obj}: {:?}", m.verify().err());
            let ir = m.print_to_string().to_string();
            assert!(
                ir.contains(&format!("declare float @{f}(float)")),
                "{obj}\n{ir}"
            );
            let calls: Vec<&str> = ir
                .lines()
                .filter(|l| l.contains(&format!("= call float @{f}(")))
                .collect();
            assert_eq!(calls.len(), 1, "{obj}\n{ir}");
            let attr = calls[0].rsplit(' ').next().unwrap();
            assert!(
                ir.contains(&format!("attributes {attr} = {{ nobuiltin }}")),
                "{obj}\n{ir}"
            );
            assert!(
                !ir.contains("@llvm.sin") && !ir.contains("@llvm.cos"),
                "{obj}\n{ir}"
            );
            assert_eq!(ir.contains("fcmp olt float"), safe, "{obj} bitsafe\n{ir}");
            // no polynomial: no fma at all (sig~ -> op -> dac~)
            assert!(!ir.contains("call float @llvm.fma.f32("), "{obj}\n{ir}");
        }
    }

    /// Cycle 57: `atan2~` = ONE `atan2f(inlet 0, inlet 1)`; `cartopol~` = hvcc's generated C
    /// `im*im`, `fmaf(re, re, t)` (one llvm.fma.f32), `sqrt`, `atan2f(im, re)`; `poltocar~` =
    /// `a * cosf(p)`, `a * sinf(p)` (no fma).
    #[test]
    fn cyclone_atan2_cartopol_poltocar_ir_shape() {
        let two = |obj: &str| {
            format!(
                "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ -3;\n#X obj 0 0 sig~ 4;\n#X obj 0 0 {obj};\n\
                 #X obj 0 0 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n\
                 #X connect 2 {} 3 1;\n",
                if obj.contains("atan2") { 0 } else { 1 }
            )
        };
        for (obj, want) in [
            (
                "cyclone/atan2~",
                &[("@atan2f(", 1), ("@llvm.fma.f32(", 0)][..],
            ),
            (
                "cyclone/cartopol~",
                &[
                    ("@atan2f(", 1),
                    ("@llvm.fma.f32(", 1),
                    ("@llvm.sqrt.f32(", 1),
                ][..],
            ),
            (
                "cyclone/poltocar~",
                &[("@cosf(", 1), ("@sinf(", 1), ("@llvm.fma.f32(", 0)][..],
            ),
        ] {
            let ctx = Context::create();
            let m = build_from_text(&ctx, "tr2", &two(obj));
            assert!(m.verify().is_ok(), "{obj}: {:?}", m.verify().err());
            let ir = m.print_to_string().to_string();
            for (pat, n) in want {
                assert_eq!(
                    ir.matches(&format!("call float {pat}")).count(),
                    *n,
                    "{obj} {pat}\n{ir}"
                );
            }
        }
    }

    /// Cycle 57: the shapes pdlang refuses for the transcendental classes, each positioned and
    /// naming its cause (r57_01, r57_02; hvcc accepts both).
    #[test]
    fn cyclone_trig_refusals() {
        let err = |pd: &str| {
            let ctx = Context::create();
            let patch = pdparse::parse_patch(pd).unwrap();
            let r = build_module_from_graph(&ctx, "e", &patch).map(|_| ());
            match r {
                Ok(()) => panic!("must be refused"),
                Err(e) => e,
            }
        };
        let e = err(&unop_pd("sig~ 1", "cyclone/sinx~ 3"));
        assert!(
            e.contains("`cyclone/sinx~` (node 1) has creation args"),
            "{e}"
        );
        let e = err(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 1;\n#X obj 0 0 atan2~;\n\
                     #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        );
        assert!(
            e.contains("`atan2~` (node 1) has no signal into inlet 1"),
            "{e}"
        );
        let e = err(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 1;\n#X obj 0 0 sinx~;\n\
                     #X obj 0 0 dac~;\n#X connect 0 0 1 1;\n#X connect 1 0 2 0;\n",
        );
        assert!(e.contains("`sinx~` (node 1) inlet 1 is connected"), "{e}");
        let e = err(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 1;\n#X obj 0 0 cyclone/atan~;\n\
                     #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 1 2 0;\n",
        );
        assert!(
            e.contains("`cyclone/atan~` (node 1) outlet 1 is connected"),
            "{e}"
        );
    }

    fn unop_pd(src: &str, obj: &str) -> String {
        format!(
            "#N canvas 0 0 300 200 10;\n\
             #X obj 23 21 {};\n\
             #X obj 23 51 {};\n\
             #X obj 23 81 dac~;\n\
             #X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n\
             #X connect 1 0 2 1;\n",
            src, obj
        )
    }

    /// hvcc's cos~.pd body op-for-op (generated C, evidence section 1), with
    /// `mul_add` exactly where hvcc's `fma_replacement` fuses (x5 and x9 terms).
    #[allow(clippy::approx_constant)]
    fn hvcc_cos_ref(input: f32, c5: f32) -> f32 {
        let w = input - input.floor();
        let x = ((w - 0.5).abs() - 0.25) * 6.28319_f32;
        let x2 = x * x;
        let x3 = x * x2;
        let x5 = x3 * x2;
        let x7 = x5 * x2;
        let x9 = x7 * x2;
        let s1 = x - x3 * 0.166667_f32;
        let s2 = x5.mul_add(c5, s1);
        let s3 = s2 - x7 * 0.000198413_f32;
        x9.mul_add(2.75573e-06_f32, s3)
    }

    /// Each new object emits its intrinsic (= hvcc's HV_SIMD_NONE libm call) and
    /// NO fast-math flag (C2); cos~ of a constant has exactly hvcc's 2 fmas.
    #[test]
    fn unops_emit_intrinsic_no_fast_math() {
        for (obj, intr) in [
            ("abs~", "@llvm.fabs.f32("),
            ("exp~", "@llvm.exp.f32("),
            ("q8_sqrt~", "@llvm.sqrt.f32("),
            ("cos~", "@llvm.floor.f32("),
        ] {
            let ctx = Context::create();
            let ir = build_from_text(&ctx, "u", &unop_pd("sig~ 0.3", obj))
                .print_to_string()
                .to_string();
            assert!(
                ir.lines()
                    .any(|l| l.contains("= call float") && l.contains(intr)),
                "{} must call {}:\n{}",
                obj,
                intr,
                ir
            );
            for flag in [
                " fast ",
                " reassoc ",
                " nnan ",
                " ninf ",
                " nsz ",
                " arcp ",
                " contract ",
                " afn ",
            ] {
                assert!(
                    !ir.contains(flag),
                    "{}: fast-math flag `{}`:\n{}",
                    obj,
                    flag,
                    ir
                );
            }
            let fmas = ir.matches("call float @llvm.fma.f32(").count();
            let want = if obj == "cos~" { 2 } else { 0 };
            assert_eq!(fmas, want, "{}: fma count (hvcc __hv_fma_f)\n{}", obj, ir);
            if obj == "cos~" {
                assert_eq!(
                    ir.matches("call float @llvm.fabs.f32(").count(),
                    1,
                    "{}",
                    ir
                );
            }
        }
    }

    /// JIT values bit-exact vs Rust's `f32::abs` / `f32::sqrt` / libm `expf`
    /// (`f32::exp`) on edge inputs, incl. -0.0, a denormal, overflow/underflow,
    /// and sqrt of a negative -> the same NaN bits hvcc's `sqrtf` gives.
    #[test]
    fn unops_jit_bit_exact_on_edges() {
        let ks: [f32; 14] = [
            0.0, -0.0, 1.0e-40, -1.0e-40, 0.5, -0.5, 1.0, -2.0, 3.75, -7.25, 88.0, 89.0, -104.0,
            1.0e30,
        ];
        for k in ks {
            for (obj, want) in [
                ("abs~", k.abs()),
                ("exp~", std::hint::black_box(k).exp()),
                ("q8_sqrt~", std::hint::black_box(k).sqrt()),
            ] {
                let ctx = Context::create();
                let m = build_from_text(&ctx, "e", &unop_pd(&format!("sig~ {:e}", k), obj));
                let out = jit_render(&m, 4);
                // the parsed constant must be k itself (else the test is vacuous)
                let ctx2 = Context::create();
                let id = jit_render(
                    &build_from_text(&ctx2, "i", &unop_pd(&format!("sig~ {:e}", k), "*~ 1")),
                    1,
                );
                assert_sig_round_trip(&id, k);
                // hvcc's dac~ stores `y + 0.0f` (R27): -0.0 -> +0.0.
                let want = std::hint::black_box(want) + 0.0;
                for v in &out {
                    assert_eq!(
                        v.to_bits(),
                        want.to_bits(),
                        "{} of {:e}: {} vs {}",
                        obj,
                        k,
                        v,
                        want
                    );
                }
            }
        }
        // the named NaN case
        let ctx = Context::create();
        let v = jit_render(
            &build_from_text(&ctx, "n", &unop_pd("sig~ -2", "q8_sqrt~")),
            1,
        )[0];
        assert!(v.is_nan());
    }

    /// cos~ JIT == the op-for-op hvcc reference on a phasor~ ramp AND on
    /// out-of-[0,1) constants (wrap~ inside), bit-exact; perturbing the x5
    /// constant by 1 ulp in the reference is detected (the test discriminates).
    #[test]
    fn cos_jit_matches_hvcc_body() {
        let (bs, nblk) = (64, 8);
        let ctx = Context::create();
        let ramp = jit_render_blocks(
            &build_from_text(&ctx, "p", &unop_pd("phasor~ 441", "*~ 1")),
            bs,
            nblk,
        );
        let ctx = Context::create();
        let cos = jit_render_blocks(
            &build_from_text(&ctx, "c", &unop_pd("phasor~ 441", "cos~")),
            bs,
            nblk,
        );
        assert_eq!(ramp.len(), cos.len());
        let c5 = 0.00833333_f32;
        let c5_bad = f32::from_bits(c5.to_bits() + 1);
        let mut differs = 0;
        for (i, (&p, &c)) in ramp.iter().zip(cos.iter()).enumerate() {
            assert_eq!(
                c.to_bits(),
                hvcc_cos_ref(p, c5).to_bits(),
                "sample {} in {}",
                i,
                p
            );
            if hvcc_cos_ref(p, c5_bad).to_bits() != c.to_bits() {
                differs += 1;
            }
        }
        assert!(
            differs > 0,
            "1-ulp perturbed reference must differ somewhere"
        );
        for k in [
            -3.3_f32, -0.25, 0.0, 0.125, 0.5, 0.75, 1.9, 1234.567, -1.0e6,
        ] {
            let ctx = Context::create();
            let v = jit_render(
                &build_from_text(&ctx, "k", &unop_pd(&format!("sig~ {:e}", k), "cos~")),
                2,
            );
            assert_eq!(
                v[0].to_bits(),
                hvcc_cos_ref(k, c5).to_bits(),
                "cos~ of {}",
                k
            );
            if k.abs() < 10.0 {
                // sanity only (f32 2*pi*k is meaningless for huge |k|)
                assert!(
                    (v[0] - (2.0 * std::f32::consts::PI * k).cos()).abs() < 1.0e-3,
                    "{}",
                    k
                );
            }
        }
    }

    /// Fan-in into the new inlets (cycle 25 cascade) works: abs~ of two sig~
    /// sums |a + b|; a `*~` in a cos~ inlet fan-in fuses into the cascade add
    /// exactly as hvcc does (generated C: 2 + 1 `__hv_fma_f`).
    #[test]
    fn unops_fanin() {
        let pd = "#N canvas 0 0 300 200 10;\n\
                  #X obj 23 21 sig~ 0.3;\n\
                  #X obj 90 21 sig~ -1.1;\n\
                  #X obj 23 51 abs~;\n\
                  #X obj 23 81 dac~;\n\
                  #X connect 0 0 2 0;\n\
                  #X connect 1 0 2 0;\n\
                  #X connect 2 0 3 0;\n\
                  #X connect 2 0 3 1;\n";
        let ctx = Context::create();
        let v = jit_render(&build_from_text(&ctx, "f", pd), 2)[0];
        assert_eq!(v.to_bits(), (0.3_f32 + -1.1_f32).abs().to_bits());
        let pd = "#N canvas 0 0 300 200 10;\n\
                  #X obj 23 21 sig~ 0.3;\n\
                  #X obj 90 21 sig~ 0.7;\n\
                  #X obj 90 41 *~ 0.3;\n\
                  #X obj 23 51 cos~;\n\
                  #X obj 23 81 dac~;\n\
                  #X connect 0 0 3 0;\n\
                  #X connect 1 0 2 0;\n\
                  #X connect 2 0 3 0;\n\
                  #X connect 3 0 4 0;\n\
                  #X connect 3 0 4 1;\n";
        let ctx = Context::create();
        let m = build_from_text(&ctx, "g", pd);
        let ir = m.print_to_string().to_string();
        assert_eq!(ir.matches("call float @llvm.fma.f32(").count(), 3, "{}", ir);
        let v = jit_render(&m, 2)[0];
        let input = 0.7_f32.mul_add(0.3, 0.3);
        assert_eq!(v.to_bits(), hvcc_cos_ref(input, 0.00833333).to_bits());
    }

    /// Unverified shapes are hard errors (C6): an edge into a non-existent
    /// inlet, and no input at all. Creation args are ignored (hvcc parity,
    /// measured: `abs~ 5` / `cos~ 3` render identically to the bare object).
    #[test]
    fn unops_hard_errors_and_args_ignored() {
        for obj in ["abs~", "exp~", "q8_sqrt~", "cos~"] {
            let pd = format!(
                "#N canvas 0 0 300 200 10;\n\
                 #X obj 23 21 osc~ 440;\n\
                 #X obj 23 51 {};\n\
                 #X obj 23 81 dac~;\n\
                 #X obj 120 21 sig~ 0.1;\n\
                 #X connect 0 0 1 0;\n\
                 #X connect 3 0 1 1;\n\
                 #X connect 1 0 2 0;\n\
                 #X connect 1 0 2 1;\n",
                obj
            );
            let ctx = Context::create();
            let err = build_module_from_graph(&ctx, "m", &pdparse::parse_patch(&pd).unwrap())
                .expect_err("edge into inlet 1 must be a hard error");
            assert!(err.contains(obj) && err.contains("inlet 1"), "{}", err);
            let none = format!(
                "#N canvas 0 0 300 200 10;\n\
                 #X obj 23 51 {};\n\
                 #X obj 23 81 dac~;\n\
                 #X connect 0 0 1 0;\n\
                 #X connect 0 0 1 1;\n",
                obj
            );
            assert!(
                build_module_from_graph(&ctx, "m", &pdparse::parse_patch(&none).unwrap()).is_err()
            );
            let plain = build_from_text(&ctx, "a", &unop_pd("sig~ 0.3", obj))
                .print_to_string()
                .to_string();
            let with = build_from_text(&ctx, "a", &unop_pd("sig~ 0.3", &format!("{} 5", obj)))
                .print_to_string()
                .to_string();
            assert_eq!(plain, with, "{} 5 must lower like {}", obj, obj);
        }
    }

    // ============ cycle 28: sqrt~ + rpole~ / rzero~ / rzero_rev~ ============

    /// hvcc's sqrt~ HV_SIMD_NONE op-for-op: `__hv_gt_f(x, 0)` (1.0 / 0.0),
    /// `__hv_sqrt_f` (sqrtf), `__hv_and_f` (`gt == 0 || s == 0 ? 0 : gt == 1 ? s`).
    fn hvcc_sqrt_ref(x: f32) -> f32 {
        let gt = if x > 0.0 { 1.0_f32 } else { 0.0 };
        let s = std::hint::black_box(x).sqrt();
        if gt == 0.0 || s == 0.0 {
            0.0
        } else {
            assert_eq!(gt, 1.0);
            s
        }
    }

    /// `osc~ 440 -> <obj> (inlet 1 = osc~ 3 -> *~ 0.4 -> +~ 0.5) -> dac~`, or no coef.
    fn rfilt_pd(obj: &str, with_coef: bool) -> String {
        let mut s = String::from("#N canvas 0 0 300 200 10;\n#X obj 23 21 osc~ 440;\n");
        s += &format!("#X obj 23 51 {};\n#X obj 23 81 dac~;\n", obj);
        if with_coef {
            s += "#X obj 120 21 osc~ 3;\n#X obj 120 41 *~ 0.4;\n#X obj 120 61 +~ 0.5;\n";
            s += "#X connect 0 0 1 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n";
            s += "#X connect 5 0 1 1;\n";
        } else {
            s += "#X connect 0 0 1 0;\n";
        }
        s += "#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n";
        s
    }

    /// The IR of each new object has hvcc's ops and no fast-math flag (C2):
    /// sqrt~ = fcmp ogt + llvm.sqrt.f32 + select (no fma, not a bitwise and);
    /// rpole~ = fmul by -1 (`__hv_neg_f`) + fmul + fsub on its own cell;
    /// rzero~ / rzero_rev~ = delay cell + fmul + fsub.
    #[test]
    fn sqrt_rfilt_emit_expected_ops_no_fast_math() {
        let ctx = Context::create();
        let ir = build_from_text(&ctx, "s", &unop_pd("osc~ 440", "sqrt~"))
            .print_to_string()
            .to_string();
        assert!(ir.contains("fcmp ogt float"), "{}", ir);
        assert!(ir.contains("call float @llvm.sqrt.f32("), "{}", ir);
        assert!(ir.contains("select i1 %sqrt_keep"), "{}", ir);
        assert!(
            !ir.contains("bitcast float"),
            "NONE path is a select: {}",
            ir
        );
        // osc~ 440 alone carries hvcc's 2 fmas; sqrt~ adds none.
        assert_eq!(ir.matches("call float @llvm.fma.f32(").count(), 2, "{}", ir);
        assert_no_fast_math(&ir, "sqrt~");
        for obj in ["rpole~", "rzero~", "rzero_rev~"] {
            let ctx = Context::create();
            let ir = build_from_text(&ctx, "f", &rfilt_pd(obj, true))
                .print_to_string()
                .to_string();
            if obj == "rpole~" {
                assert!(ir.contains("%rpole_b = fmul float"), "{}", ir);
                assert!(ir.contains("-1.000000e+00"), "rpole~ neg: {}", ir);
                assert!(ir.contains("%rpole_y = fsub float"), "{}", ir);
            } else {
                assert!(ir.contains("%rzero_p = fmul float"), "{}", ir);
                assert!(ir.contains("%rzero_z = fsub float"), "{}", ir);
            }
            // 2 per osc~ (x2) + the coefficient's *~ 0.4 -> +~ 0.5 = 5, as hvcc.
            assert_eq!(
                ir.matches("call float @llvm.fma.f32(").count(),
                5,
                "{}: {}",
                obj,
                ir
            );
            assert_no_fast_math(&ir, obj);
        }
    }

    /// sqrt~ JIT is bit-exact vs the op-for-op hvcc reference on -1, -0.0, 0.0,
    /// +-denormal, 4, 1e30, +inf (sig~ 1e39 overflows f32) and NaN (from
    /// `q8_sqrt~` of -2): every input <= 0 or NaN gives +0.0, never NaN.
    #[test]
    fn sqrt_masked_jit_bit_exact_on_edges() {
        let ks: [f32; 9] = [-1.0, -0.0, 0.0, 1.0e-40, -1.0e-40, 4.0, 2.0, 1.0e30, 0.25];
        for k in ks {
            let ctx = Context::create();
            let v = jit_render(
                &build_from_text(&ctx, "q", &unop_pd(&format!("sig~ {:e}", k), "sqrt~")),
                2,
            );
            let ctx2 = Context::create();
            let id = jit_render(
                &build_from_text(&ctx2, "i", &unop_pd(&format!("sig~ {:e}", k), "*~ 1")),
                1,
            );
            assert_sig_round_trip(&id, k);
            for x in &v {
                assert_eq!(x.to_bits(), hvcc_sqrt_ref(k).to_bits(), "sqrt~ of {:e}", k);
            }
        }
        assert_eq!(hvcc_sqrt_ref(-0.0).to_bits(), 0.0_f32.to_bits());
        let ctx = Context::create();
        let v = jit_render(
            &build_from_text(&ctx, "i", &unop_pd("sig~ 1e39", "sqrt~")),
            1,
        )[0];
        assert_eq!(v.to_bits(), f32::INFINITY.to_bits());
        let pd = "#N canvas 0 0 300 200 10;\n\
                  #X obj 23 21 sig~ -2;\n\
                  #X obj 23 41 q8_sqrt~;\n\
                  #X obj 23 61 sqrt~;\n\
                  #X obj 23 81 dac~;\n\
                  #X connect 0 0 1 0;\n\
                  #X connect 1 0 2 0;\n\
                  #X connect 2 0 3 0;\n\
                  #X connect 2 0 3 1;\n";
        let ctx = Context::create();
        let v = jit_render(&build_from_text(&ctx, "n", pd), 1)[0];
        assert_eq!(v.to_bits(), 0.0_f32.to_bits());
        assert_eq!(hvcc_sqrt_ref(f32::NAN).to_bits(), 0.0_f32.to_bits());
    }

    /// The three filters with a time-varying coefficient over 4 blocks (state
    /// carries across blocks) are bit-exact vs a Rust op-for-op mirror of hvcc,
    /// render AND ctx (irregular partition); a per-block state reset is
    /// detected (the test discriminates). Unconnected coefficient = hvcc's
    /// generated C: rpole~ = x - 0*ym, rzero~ = x, rzero_rev~ = x delayed.
    // `ai * -1.0` deliberately mirrors hvcc's `__hv_neg_f` (`bIn * -1.0f`).
    #[allow(clippy::neg_multiply)]
    #[test]
    fn rfilt_jit_match_hvcc_across_blocks() {
        let (bs, nblk) = (64, 4);
        let left = |v: &[f32]| -> Vec<f32> {
            (0..nblk)
                .flat_map(|b| v[2 * b * bs..2 * b * bs + bs].to_vec())
                .collect()
        };
        let ctx = Context::create();
        let x = left(&jit_render_blocks(
            &build_from_text(&ctx, "x", &unop_pd("osc~ 440", "*~ 1")),
            bs,
            nblk,
        ));
        let coef_pd = "#N canvas 0 0 300 200 10;\n\
                       #X obj 120 21 osc~ 3;\n\
                       #X obj 120 41 *~ 0.4;\n\
                       #X obj 120 61 +~ 0.5;\n\
                       #X obj 23 81 dac~;\n\
                       #X connect 0 0 1 0;\n\
                       #X connect 1 0 2 0;\n\
                       #X connect 2 0 3 0;\n\
                       #X connect 2 0 3 1;\n";
        let ctx = Context::create();
        let a = left(&jit_render_blocks(
            &build_from_text(&ctx, "a", coef_pd),
            bs,
            nblk,
        ));
        assert!(a.iter().any(|v| *v != a[0]), "coefficient must vary");
        let refs = |obj: &str, reset: bool| -> Vec<f32> {
            let mut st = 0.0_f32;
            (0..x.len())
                .map(|i| {
                    if reset && i % bs == 0 {
                        st = 0.0;
                    }
                    let (xi, ai) = (x[i], a[i]);
                    match obj {
                        "rpole~" => {
                            let b = ai * -1.0;
                            let y = xi - b * st;
                            st = y;
                            y
                        }
                        "rzero~" => {
                            let d = st;
                            st = xi;
                            xi - d * ai
                        }
                        _ => {
                            let d = st;
                            st = xi;
                            d - xi * ai
                        }
                    }
                })
                .collect()
        };
        for obj in ["rpole~", "rzero~", "rzero_rev~"] {
            let pd = rfilt_pd(obj, true);
            let ctx = Context::create();
            let r = jit_render_blocks(&build_from_text(&ctx, "r", &pd), bs, nblk);
            let ctx = Context::create();
            let c = jit_ctx_render(
                &build_ctx_from_text(&ctx, &pd, &[]),
                bs,
                nblk,
                &[1, 7, 64, 13],
            );
            let (want, bad) = (refs(obj, false), refs(obj, true));
            let got = left(&r);
            for i in 0..got.len() {
                assert_eq!(got[i].to_bits(), want[i].to_bits(), "{} sample {}", obj, i);
            }
            assert_eq!(
                r.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                c.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                "{}: ctx (partition 1,7,64,13) != render",
                obj
            );
            assert!(
                got.iter()
                    .zip(&bad)
                    .any(|(g, b)| g.to_bits() != b.to_bits()),
                "{}: per-block reset must be detected",
                obj
            );
        }
        for obj in ["rpole~", "rzero~", "rzero_rev~"] {
            let ctx = Context::create();
            let got = left(&jit_render_blocks(
                &build_from_text(&ctx, "u", &rfilt_pd(obj, false)),
                bs,
                nblk,
            ));
            for i in 0..got.len() {
                let want = match (obj, i) {
                    ("rzero_rev~", 0) => 0.0,
                    ("rzero_rev~", _) => x[i - 1],
                    _ => x[i],
                };
                assert_eq!(
                    got[i].to_bits(),
                    want.to_bits(),
                    "{} (no coef) sample {}",
                    obj,
                    i
                );
            }
        }
    }

    /// Unverified shapes are hard errors (C6): sqrt~ inlet 1, a filter's inlet
    /// 2, no input. Creation args are ignored (hvcc measured: `rpole~ 0.9` with
    /// nothing on inlet 1 renders like `rpole~`).
    #[test]
    fn sqrt_rfilt_hard_errors_and_args_ignored() {
        for (obj, bad_inlet) in [
            ("sqrt~", 1),
            ("rpole~", 2),
            ("rzero~", 2),
            ("rzero_rev~", 2),
        ] {
            let pd = format!(
                "#N canvas 0 0 300 200 10;\n\
                 #X obj 23 21 osc~ 440;\n\
                 #X obj 23 51 {};\n\
                 #X obj 23 81 dac~;\n\
                 #X obj 120 21 sig~ 0.1;\n\
                 #X connect 0 0 1 0;\n\
                 #X connect 3 0 1 {};\n\
                 #X connect 1 0 2 0;\n",
                obj, bad_inlet
            );
            let ctx = Context::create();
            let err = build_module_from_graph(&ctx, "m", &pdparse::parse_patch(&pd).unwrap())
                .expect_err("edge into an out-of-range inlet must be a hard error");
            assert!(
                err.contains(obj) && err.contains(&format!("inlet {}", bad_inlet)),
                "{}",
                err
            );
            let none = format!(
                "#N canvas 0 0 300 200 10;\n\
                 #X obj 23 51 {};\n\
                 #X obj 23 81 dac~;\n\
                 #X connect 0 0 1 0;\n",
                obj
            );
            assert!(
                build_module_from_graph(&ctx, "m", &pdparse::parse_patch(&none).unwrap()).is_err()
            );
            let plain = build_from_text(&ctx, "a", &rfilt_pd(obj, false))
                .print_to_string()
                .to_string();
            let with = build_from_text(&ctx, "a", &rfilt_pd(&format!("{} 0.9", obj), false))
                .print_to_string()
                .to_string();
            assert_eq!(plain, with, "{} 0.9 must lower like {}", obj, obj);
        }
    }

    // ===== cycle 31: biquad~ + cpole~ / czero~ / czero_rev~ (signal-only) =====

    /// Left channel of a block-major render, as one stream.
    fn left_of(v: &[f32], bs: usize, nblk: usize) -> Vec<f32> {
        (0..nblk)
            .flat_map(|b| v[2 * b * bs..2 * b * bs + bs].to_vec())
            .collect()
    }

    /// Right channel of a block-major render, as one stream.
    fn right_of(v: &[f32], bs: usize, nblk: usize) -> Vec<f32> {
        (0..nblk)
            .flat_map(|b| v[2 * b * bs + bs..2 * b * bs + 2 * bs].to_vec())
            .collect()
    }

    /// The per-sample stream of `src` (one object line) as pdlang renders it
    /// through `*~ 1` (an exact identity).
    fn stream(src: &str, bs: usize, nblk: usize) -> Vec<f32> {
        let ctx = Context::create();
        let v = jit_render_blocks(&build_from_text(&ctx, "s", &unop_pd(src, "*~ 1")), bs, nblk);
        left_of(&v, bs, nblk)
    }

    /// `osc~ 440 -> biquad~<args> -> dac~ L+R`.
    fn biquad_pd(args: &str) -> String {
        format!(
            "#N canvas 0 0 300 200 10;\n\
             #X obj 23 21 osc~ 440;\n\
             #X obj 23 51 biquad~{};\n\
             #X obj 23 81 dac~;\n\
             #X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n\
             #X connect 1 0 2 1;\n",
            args
        )
    }

    /// The creation-arg mapping read from hvcc's generated C (`sBiquad_k_init`
    /// args + the loadbang `* -1`): defaults b0 = 1, a1 = 0 * -1 = -0.0.
    #[test]
    fn biquad_args_map_like_hvcc() {
        let p = pdparse::parse_patch(&biquad_pd(" 1.2 -0.5 0.3 0.2 0.1")).unwrap();
        let n = p.nodes.iter().find(|n| n.name == "biquad~").unwrap();
        assert_eq!(
            biquad_args(n).unwrap(),
            (0.3f32, 0.2f32, 0.1f32, -1.2f32, 0.5f32)
        );
        let p = pdparse::parse_patch(&biquad_pd("")).unwrap();
        let n = p.nodes.iter().find(|n| n.name == "biquad~").unwrap();
        let (b0, b1, b2, a1, a2) = biquad_args(n).unwrap();
        assert_eq!((b0, b1, b2), (1.0, 0.0, 0.0));
        assert_eq!(a1.to_bits(), (-0.0f32).to_bits(), "0 * -1 = -0.0");
        assert_eq!(a2.to_bits(), (-0.0f32).to_bits());
        let p = pdparse::parse_patch(&biquad_pd(" 1.2 -0.5")).unwrap();
        let n = p.nodes.iter().find(|n| n.name == "biquad~").unwrap();
        assert_eq!(
            biquad_args(n).unwrap().0,
            1.0,
            "missing $3 -> @hv_arg default 1"
        );
    }

    /// biquad~ JIT (render AND ctx, irregular partition) is bit-exact vs a Rust
    /// op-for-op mirror of `__hv_biquad_k_f` with the folded coefficients, over
    /// 4 blocks; a per-block state reset is detected. The IR has the bp~
    /// recurrence ops, no extra fma (osc~'s 2 only) and no fast-math flag.
    #[test]
    fn biquad_jit_match_hvcc_across_blocks() {
        let (bs, nblk) = (64, 4);
        let x = stream("osc~ 440", bs, nblk);
        for args in [" 1.8 -0.9 0.05 0 -0.05", "", " 1.2 -0.5 0.3"] {
            let pd = biquad_pd(args);
            let p = pdparse::parse_patch(&pd).unwrap();
            let n = p.nodes.iter().find(|n| n.name == "biquad~").unwrap();
            let (b0, b1, b2, a1, a2) = biquad_args(n).unwrap();
            let refs = |reset: bool| -> Vec<f32> {
                let (mut xm1, mut xm2, mut ym1, mut ym2) = (0f32, 0f32, 0f32, 0f32);
                (0..x.len())
                    .map(|i| {
                        if reset && i % bs == 0 {
                            (xm1, xm2, ym1, ym2) = (0.0, 0.0, 0.0, 0.0);
                        }
                        let y = b0 * x[i] + b1 * xm1 + b2 * xm2 - a1 * ym1 - a2 * ym2;
                        (xm2, xm1, ym2, ym1) = (xm1, x[i], ym1, y);
                        y
                    })
                    .collect()
            };
            let ctx = Context::create();
            let m = build_from_text(&ctx, "b", &pd);
            let ir = m.print_to_string().to_string();
            assert!(ir.contains("%bq_y = fsub float"), "{}", ir);
            assert_eq!(ir.matches("call float @llvm.fma.f32(").count(), 2, "{}", ir);
            assert_no_fast_math(&ir, "biquad~");
            let r = jit_render_blocks(&m, bs, nblk);
            let ctx = Context::create();
            let c = jit_ctx_render(
                &build_ctx_from_text(&ctx, &pd, &[]),
                bs,
                nblk,
                &[1, 7, 64, 13],
            );
            assert_eq!(
                r.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                c.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                "biquad~{}: ctx != render",
                args
            );
            let got = left_of(&r, bs, nblk);
            let (want, bad) = (refs(false), refs(true));
            for i in 0..got.len() {
                assert_eq!(
                    got[i].to_bits(),
                    want[i].to_bits(),
                    "biquad~{} sample {}",
                    args,
                    i
                );
            }
            if !args.is_empty() {
                assert!(
                    got.iter()
                        .zip(&bad)
                        .any(|(g, b)| g.to_bits() != b.to_bits()),
                    "biquad~{}: per-block reset must be detected",
                    args
                );
            }
        }
    }

    /// `osc~ 300 / osc~ 500 / <c> / <d> -> <obj> -> dac~ (outlet 0 L, 1 R)`;
    /// `skip` lists inlets left unconnected.
    fn cfilt_pd(obj: &str, c: &str, d: &str, skip: &[usize]) -> String {
        let mut s = format!(
            "#N canvas 0 0 400 200 10;\n\
             #X obj 20 20 osc~ 300;\n\
             #X obj 80 20 osc~ 500;\n\
             #X obj 140 20 {};\n\
             #X obj 200 20 {};\n\
             #X obj 20 60 {};\n\
             #X obj 20 100 dac~;\n",
            c, d, obj
        );
        for k in 0..4 {
            if !skip.contains(&k) {
                s += &format!("#X connect {} 0 4 {};\n", k, k);
            }
        }
        s += "#X connect 4 0 5 0;\n#X connect 4 1 5 1;\n";
        s
    }

    /// Rust op-for-op mirrors of hvcc's generated C (HV_SIMD_NONE) for the three
    /// complex filters: inputs (a, b, c, d) per sample -> (re, im). `None` =
    /// unconnected cpole~ inlet (hvcc's ZERO buffer, no neg).
    // `v * -1.0` deliberately mirrors hvcc's `__hv_neg_f` (`bIn * -1.0f`).
    #[allow(clippy::neg_multiply)]
    fn cfilt_ref(
        obj: &str,
        ins: &[Option<Vec<f32>>; 4],
        n: usize,
        bs: usize,
        reset: bool,
    ) -> (Vec<f32>, Vec<f32>) {
        let at = |k: usize, i: usize| ins[k].as_ref().map(|v| v[i]);
        let (mut s0, mut s1) = (0f32, 0f32);
        let (mut re, mut im) = (Vec::with_capacity(n), Vec::with_capacity(n));
        for i in 0..n {
            if reset && i % bs == 0 {
                (s0, s1) = (0.0, 0.0);
            }
            let (r, j) = match obj {
                "cpole~" => {
                    let xr = at(0, i).unwrap();
                    let xi = at(1, i).unwrap_or(0.0);
                    let b2 = at(2, i).map(|v| v * -1.0).unwrap_or(0.0);
                    let b3 = at(3, i).map(|v| v * -1.0).unwrap_or(0.0);
                    let yr = xr - (b2 * s0 - b3 * s1);
                    let yi = xi - (b2 * s1 + b3 * s0);
                    (s0, s1) = (yr, yi);
                    (yr, yi)
                }
                _ => {
                    let (a, b, c, d) = (
                        at(0, i).unwrap(),
                        at(1, i).unwrap(),
                        at(2, i).unwrap(),
                        at(3, i).unwrap(),
                    );
                    let (ea, eb) = (s0, s1);
                    (s0, s1) = (a, b);
                    if obj == "czero~" {
                        (a + (d * eb - ea * c), b - eb.mul_add(c, ea * d))
                    } else {
                        (ea - (a * c - b * d), eb - a.mul_add(d, b * c))
                    }
                }
            };
            re.push(r);
            im.push(j);
        }
        (re, im)
    }

    /// cpole~ / czero~ / czero_rev~ JIT (render AND ctx, irregular partition)
    /// bit-exact vs the hvcc mirrors on BOTH outlets over 4 blocks, with a
    /// time-varying coefficient (osc~ 3 -> *~ 0.4); a per-block reset is
    /// detected; czero~ / czero_rev~ carry exactly hvcc's ONE extra fma; and
    /// cpole~ with unconnected inlets 1 / 3 follows hvcc's ZERO-buffer rule.
    #[test]
    fn cfilt_jit_match_hvcc_across_blocks() {
        let (bs, nblk) = (64, 4);
        let n = bs * nblk;
        let xa = stream("osc~ 300", bs, nblk);
        let xb = stream("osc~ 500", bs, nblk);
        let ctx = Context::create();
        let cvar = left_of(
            &jit_render_blocks(
                &build_from_text(
                    &ctx,
                    "c",
                    "#N canvas 0 0 300 200 10;\n#X obj 1 1 osc~ 3;\n#X obj 1 2 *~ 0.4;\n\
                     #X obj 1 3 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
                ),
                bs,
                nblk,
            ),
            bs,
            nblk,
        );
        assert!(cvar.iter().any(|v| *v != cvar[0]), "coefficient must vary");
        let k = |v: f32| vec![v; n];
        for (obj, skip, fma_extra) in [
            ("cpole~", vec![], 0usize),
            ("cpole~", vec![1usize, 3], 0),
            ("czero~", vec![], 1),
            ("czero_rev~", vec![], 1),
        ] {
            // inlet 2 = sig~ 0.6, inlet 3 = osc~ 3 -> *~ 0.4 (a varying coefficient)
            let mut pd = format!(
                "#N canvas 0 0 400 200 10;\n#X obj 1 1 osc~ 300;\n#X obj 1 2 osc~ 500;\n\
                 #X obj 1 3 sig~ 0.6;\n#X obj 1 4 osc~ 3;\n#X obj 1 5 *~ 0.4;\n\
                 #X obj 1 6 {};\n#X obj 1 7 dac~;\n#X connect 3 0 4 0;\n",
                obj
            );
            for (k, src) in [(0usize, 0usize), (1, 1), (2, 2), (3, 4)] {
                if !skip.contains(&k) {
                    pd += &format!("#X connect {} 0 5 {};\n", src, k);
                }
            }
            pd += "#X connect 5 0 6 0;\n#X connect 5 1 6 1;\n";
            let ins: [Option<Vec<f32>>; 4] = [
                (!skip.contains(&0)).then(|| xa.clone()),
                (!skip.contains(&1)).then(|| xb.clone()),
                (!skip.contains(&2)).then(|| k(0.6)),
                (!skip.contains(&3)).then(|| cvar.clone()),
            ];
            let ctx = Context::create();
            let m = build_from_text(&ctx, "f", &pd);
            let ir = m.print_to_string().to_string();
            // 2 per osc~ (osc~ 300, osc~ 500 when connected, osc~ 3) + the filter's own.
            let oscs = 3 - usize::from(skip.contains(&1)) - usize::from(skip.contains(&3));
            assert_eq!(
                ir.matches("call float @llvm.fma.f32(").count(),
                2 * oscs + fma_extra,
                "{} {:?}: {}",
                obj,
                skip,
                ir
            );
            assert_no_fast_math(&ir, obj);
            let r = jit_render_blocks(&m, bs, nblk);
            let ctx = Context::create();
            let c = jit_ctx_render(
                &build_ctx_from_text(&ctx, &pd, &[]),
                bs,
                nblk,
                &[1, 7, 64, 13],
            );
            assert_eq!(
                r.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                c.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                "{} {:?}: ctx != render",
                obj,
                skip
            );
            let (wr, wi) = cfilt_ref(obj, &ins, n, bs, false);
            let (br, bi) = cfilt_ref(obj, &ins, n, bs, true);
            let (gr, gi) = (left_of(&r, bs, nblk), right_of(&r, bs, nblk));
            for i in 0..n {
                assert_eq!(
                    gr[i].to_bits(),
                    wr[i].to_bits(),
                    "{} {:?} re sample {}",
                    obj,
                    skip,
                    i
                );
                assert_eq!(
                    gi[i].to_bits(),
                    wi[i].to_bits(),
                    "{} {:?} im sample {}",
                    obj,
                    skip,
                    i
                );
            }
            assert!(
                gr.iter()
                    .zip(&br)
                    .chain(gi.iter().zip(&bi))
                    .any(|(g, b)| g.to_bits() != b.to_bits()),
                "{} {:?}: per-block reset must be detected",
                obj,
                skip
            );
        }
    }

    /// A fanned-out complex outlet is computed once per sample (memo): two
    /// consumers of cpole~ outlet 1 emit ONE state update.
    #[test]
    fn cfilt_outlets_share_one_state_update() {
        let pd = "#N canvas 0 0 300 200 10;\n\
                  #X obj 1 1 osc~ 300;\n\
                  #X obj 1 2 sig~ 0.5;\n\
                  #X obj 1 3 cpole~;\n\
                  #X obj 1 4 +~;\n\
                  #X obj 1 5 dac~;\n\
                  #X connect 0 0 2 0;\n\
                  #X connect 1 0 2 2;\n\
                  #X connect 2 1 3 0;\n\
                  #X connect 2 0 3 1;\n\
                  #X connect 2 1 4 1;\n\
                  #X connect 3 0 4 0;\n";
        let ctx = Context::create();
        let ir = build_from_text(&ctx, "f", pd).print_to_string().to_string();
        assert_eq!(ir.matches("%cpole_yr = fsub").count(), 1, "{}", ir);
        assert_eq!(
            ir.matches("store float %cpole_yi, ptr %cpole0_ymi").count(),
            1,
            "{}",
            ir
        );
        assert_eq!(
            ir.matches("load float, ptr %cpole0_ymi").count(),
            1,
            "{}",
            ir
        );
    }

    /// Unverified shapes / control messages are hard errors (C6); cpole~ /
    /// czero~ creation args are ignored (hvcc: no @hv_arg / $N, same C).
    #[test]
    fn cfilt_biquad_hard_errors_and_args_ignored() {
        let ctx = Context::create();
        let lower =
            |pd: &str| build_module_from_graph(&ctx, "m", &pdparse::parse_patch(pd).unwrap());
        // biquad~: edge into inlet 1, outlet 1, non-numeric / too many args, a
        // message box (control list) into inlet 0, no input.
        let in1 = biquad_pd(" 1 0 1").replace(
            "#X connect 0 0 1 0;\n",
            "#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n",
        );
        let e = lower(&in1).unwrap_err();
        assert!(e.contains("biquad~") && e.contains("inlet 1"), "{}", e);
        let out1 = biquad_pd(" 1 0 1").replace("#X connect 1 0 2 1;\n", "#X connect 1 1 2 1;\n");
        let e = lower(&out1).unwrap_err();
        assert!(e.contains("biquad~") && e.contains("outlet 1"), "{}", e);
        let e = lower(&biquad_pd(" 1 foo 1")).unwrap_err();
        assert!(e.contains("biquad~") && e.contains("not a number"), "{}", e);
        let e = lower(&biquad_pd(" 1 0 1 0 0 7")).unwrap_err();
        assert!(
            e.contains("biquad~") && e.contains("6 creation args"),
            "{}",
            e
        );
        let msg = "#N canvas 0 0 300 200 10;\n\
                   #X obj 23 21 osc~ 440;\n\
                   #X obj 23 51 biquad~ 1 0 1;\n\
                   #X obj 23 81 dac~;\n\
                   #X msg 120 21 0.5 0 1 0 0;\n\
                   #X connect 0 0 1 0;\n\
                   #X connect 3 0 1 0;\n\
                   #X connect 1 0 2 0;\n";
        let e = lower(msg).unwrap_err();
        assert!(e.contains("msg"), "{}", e);
        let none = "#N canvas 0 0 300 200 10;\n#X obj 1 1 biquad~;\n#X obj 1 2 dac~;\n\
                    #X connect 0 0 1 0;\n";
        assert!(lower(none).is_err());
        // complex filters: inlet 4, outlet 2, cpole~ inlet 0 / czero~ inlet k unconnected.
        for obj in ["cpole~", "czero~", "czero_rev~"] {
            let in4 = cfilt_pd(obj, "sig~ 0.6", "sig~ 0.3", &[]) + "#X connect 0 0 4 4;\n";
            let e = lower(&in4).unwrap_err();
            assert!(e.contains(obj) && e.contains("inlet 4"), "{}", e);
            let out2 = cfilt_pd(obj, "sig~ 0.6", "sig~ 0.3", &[])
                .replace("#X connect 4 1 5 1;\n", "#X connect 4 2 5 1;\n");
            let e = lower(&out2).unwrap_err();
            assert!(e.contains(obj) && e.contains("outlet 2"), "{}", e);
            let e = lower(&cfilt_pd(obj, "sig~ 0.6", "sig~ 0.3", &[0])).unwrap_err();
            assert!(
                e.contains(obj) && e.contains("inlet 0 is unconnected"),
                "{}",
                e
            );
            let base = cfilt_pd(obj, "sig~ 0.6", "sig~ 0.3", &[]);
            let plain = build_from_text(&ctx, "a", &base)
                .print_to_string()
                .to_string();
            let with = build_from_text(
                &ctx,
                "a",
                &base.replace(&format!("{};", obj), &format!("{} 0.5 0.3;", obj)),
            )
            .print_to_string()
            .to_string();
            assert_eq!(plain, with, "{} 0.5 0.3 must lower like {}", obj, obj);
        }
        for obj in ["czero~", "czero_rev~"] {
            for k in 1..4 {
                let e = lower(&cfilt_pd(obj, "sig~ 0.6", "sig~ 0.3", &[k])).unwrap_err();
                assert!(e.contains(&format!("inlet {} is unconnected", k)), "{}", e);
            }
        }
        // cpole~ inlets 1..3 may be unconnected (hvcc ZERO buffer).
        assert!(lower(&cfilt_pd("cpole~", "sig~ 0.6", "sig~ 0.3", &[1, 2, 3])).is_ok());
    }

    /// The new objects leave every anchor without them untouched: no biquad /
    /// cpole / czero code in a patch that does not use them.
    #[test]
    fn cfilt_absent_from_unrelated_anchors() {
        let ctx = Context::create();
        for pd in [TEST_OSC_PD, TEST_HIP_BANDPASS_PD, TEST_WRAP_PD] {
            let ir = build_from_text(&ctx, "a", pd).print_to_string().to_string();
            for t in ["biquad", "cpole", "czero", "czrev"] {
                assert!(!ir.contains(t), "{} in an anchor without it", t);
            }
        }
    }

    // ---- cycle 32: delwrite~ / delread~ (fixed delay), ctx ABI Option A ----

    /// hvcc's verbatim tests/pd/signal/test-delwrite.pd (byte-faithful).
    const DELAY_VERBATIM_PD: &str = "#N canvas 54 274 254 151 10;\n\
        #X obj 29 25 noise~;\n\
        #X obj 29 108 dac~;\n\
        #X obj 29 53 delwrite~ table 58.6435;\n\
        #X obj 29 79 delread~ table 58.6435;\n\
        #X connect 0 0 2 0;\n\
        #X connect 3 0 1 0;\n\
        #X connect 3 0 1 1;\n";

    /// sig~ 0.5 -> delwrite~ a 1 ; delread~ a <rd> -> dac~ L ; sig~ -> dac~ R.
    fn delay_sig_pd(rd: &str) -> String {
        format!(
            "#N canvas 0 0 300 200 10;\n#X obj 10 10 sig~ 0.5;\n#X obj 10 40 delwrite~ a 1;\n\
             #X obj 10 70 delread~ a {};\n#X obj 10 100 dac~;\n#X connect 0 0 1 0;\n\
             #X connect 2 0 3 0;\n#X connect 0 0 3 1;\n",
            rd
        )
    }

    /// Feedback: sig~ 0.5 -> +~ -> delwrite~ fb 1 ; delread~ fb 1 -> *~ 0.5 -> +~ R.
    const DELAY_FEEDBACK_PD: &str = "#N canvas 0 0 300 200 10;\n\
        #X obj 10 10 sig~ 0.5;\n\
        #X obj 10 40 +~;\n\
        #X obj 10 70 delwrite~ fb 1;\n\
        #X obj 110 10 delread~ fb 1;\n\
        #X obj 110 40 *~ 0.5;\n\
        #X obj 10 100 dac~;\n\
        #X connect 0 0 1 0;\n\
        #X connect 1 0 2 0;\n\
        #X connect 3 0 4 0;\n\
        #X connect 4 0 1 1;\n\
        #X connect 3 0 5 0;\n\
        #X connect 1 0 5 1;\n";

    fn delay_build(
        text: &str,
        seeds: &[i64],
        ctx_abi: bool,
        max_sr: u32,
    ) -> Result<String, String> {
        let ctx = Context::create();
        let patch = pdparse::parse_patch(text).map_err(|e| e.to_string())?;
        let s = if seeds.is_empty() { None } else { Some(seeds) };
        let m = if ctx_abi {
            build_ctx_module_from_graph_opts(&ctx, "pdlang_graph", &patch, s, max_sr)?
        } else {
            build_module_from_graph_opts(&ctx, "pdlang_graph", &patch, s, max_sr)?
        };
        m.verify().map_err(|e| e.to_string())?;
        Ok(m.print_to_string().to_string())
    }

    /// JIT pdlang_render at `sr`.
    fn delay_jit_render(m: &Module, sr: f64, bs: usize, nblk: usize) -> Vec<f32> {
        use inkwell::targets::{InitializationConfig, Target};
        use inkwell::OptimizationLevel;
        Target::initialize_native(&InitializationConfig::default()).expect("native target");
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit engine");
        type RenderFn = unsafe extern "C" fn(*mut f32, f64, i32, i32);
        let f = unsafe { ee.get_function::<RenderFn>("pdlang_render") }.expect("pdlang_render");
        let mut out = vec![f32::NAN; 2 * bs * nblk];
        unsafe { f.call(out.as_mut_ptr(), sr, bs as i32, nblk as i32) };
        out
    }

    /// JIT the ctx module on a guarded ctx: init at `sr`, process `total` frames
    /// in chunks cycling through `parts`. Returns (L, R, ctx_size, max_sr) and
    /// asserts the 256 guard bytes after `pdlang_ctx_size()` are untouched.
    fn delay_jit_ctx(
        m: &Module,
        sr: f64,
        total: usize,
        parts: &[usize],
    ) -> (Vec<f32>, Vec<f32>, usize, i32) {
        use inkwell::targets::{InitializationConfig, Target};
        use inkwell::OptimizationLevel;
        Target::initialize_native(&InitializationConfig::default()).expect("native target");
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit engine");
        type SizeFn = unsafe extern "C" fn() -> i32;
        type InitFn = unsafe extern "C" fn(*mut u8, f64);
        type ProcFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);
        let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.expect("size");
        let msr = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_max_sr") }.expect("max_sr");
        let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.expect("init");
        let pr = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.expect("process");
        let sz = unsafe { size.call() } as usize;
        assert!(sz > 0 && sz.is_multiple_of(16));
        let guard = 256usize;
        let mut buf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; (sz + guard) / 16];
        let cp = buf.as_mut_ptr() as *mut u8;
        unsafe { init.call(cp, sr) };
        let (mut l, mut r) = (Vec::new(), Vec::new());
        let mut done = 0;
        let mut pi = 0;
        while done < total {
            let n = parts[pi % parts.len()].min(total - done);
            pi += 1;
            let mut blk = vec![f32::NAN; 2 * n];
            unsafe { pr.call(cp, blk.as_mut_ptr(), n as i32) };
            l.extend_from_slice(&blk[..n]);
            r.extend_from_slice(&blk[n..]);
            done += n;
        }
        let bytes = unsafe { std::slice::from_raw_parts(cp.add(sz), guard) };
        assert!(
            bytes.iter().all(|b| *b == 0xA5),
            "pdlang wrote past pdlang_ctx_size() (sr {})",
            sr
        );
        (l, r, sz, unsafe { msr.call() })
    }

    fn delay_module<'c>(
        ctx: &'c Context,
        text: &str,
        seeds: &[i64],
        ctx_abi: bool,
        max_sr: u32,
    ) -> Module<'c> {
        let patch = pdparse::parse_patch(text).expect("parse");
        let s = if seeds.is_empty() { None } else { Some(seeds) };
        let m = if ctx_abi {
            build_ctx_module_from_graph_opts(ctx, "d", &patch, s, max_sr)
        } else {
            build_module_from_graph_opts(ctx, "d", &patch, s, max_sr)
        }
        .expect("lower");
        m.verify().expect("verify");
        m
    }

    /// Reference: hvcc's closed form (DESIGN-delay §1) for a constant input c:
    /// size = ceil(f32(f32(sr)/1000)*wms), D = max(f32(f32(sr)/1000)*rms, 1),
    /// k = trunc(D) mod size, write-then-read: y[t] = c for t >= k else 0.
    fn delay_ref_k(sr: f32, wms: f32, rms: f32) -> (usize, usize) {
        let sr1k = sr / 1000.0f32;
        let size = (sr1k * wms).ceil() as usize;
        let d = (sr1k * rms).max(1.0f32);
        (size, (d as usize) % size)
    }

    #[test]
    fn delay_parse_args_and_plan() {
        let p = pdparse::parse_patch(DELAY_VERBATIM_PD).unwrap();
        let plan = DelayPlan::build(&p).unwrap();
        assert_eq!(plan.tables.len(), 1);
        assert_eq!(plan.tables[0].name, "table");
        assert_eq!(plan.tables[0].wms.to_bits(), 58.6435f32.to_bits());
        assert_eq!(plan.readers.len(), 1);
        assert!(!plan.readers[0].read_first);
        let p = pdparse::parse_patch(DELAY_FEEDBACK_PD).unwrap();
        let plan = DelayPlan::build(&p).unwrap();
        assert!(
            plan.readers[0].read_first,
            "feedback reader reads before the write"
        );
        // hvcc's f32 size chain at 48 kHz / 44.1 kHz (DESIGN-delay §3: 2815 / 2587).
        assert_eq!(delay_size_at(48000, 58.6435), 2815);
        assert_eq!(delay_size_at(44100, 58.6435), 2587);
        assert_eq!(delay_size_at(96000, 58.6435), 5630);
        assert_eq!(delay_size_at(48000, 0.01), 1);
    }

    #[test]
    fn delay_hard_errors() {
        let err = |text: &str| -> String {
            match delay_build(text, &[], false, DEFAULT_MAX_SR) {
                Ok(_) => panic!("expected a hard error for:\n{}", text),
                Err(e) => e,
            }
        };
        let base = |w: &str, r: &str, extra: &str| {
            format!(
                "#N canvas 0 0 300 200 10;\n#X obj 10 10 sig~ 0.5;\n#X obj 10 40 {};\n\
                 #X obj 10 70 {};\n#X obj 10 100 dac~;\n#X connect 0 0 1 0;\n\
                 #X connect 2 0 3 0;\n{}",
                w, r, extra
            )
        };
        // any edge into delread~
        assert!(err(&base(
            "delwrite~ a 10",
            "delread~ a 5",
            "#X connect 0 0 2 0;\n"
        ))
        .contains("incoming edge"));
        // read ms > write ms
        assert!(err(&base("delwrite~ a 10", "delread~ a 10.5", "")).contains("longer than"));
        // delread~ without delwrite~
        assert!(err(&base("delwrite~ a 10", "delread~ b 5", "")).contains("no delwrite~"));
        // two delwrite~ with one name
        let two =
            "#N canvas 0 0 300 200 10;\n#X obj 10 10 sig~ 0.5;\n#X obj 10 40 delwrite~ a 10;\n\
                   #X obj 10 70 delread~ a 5;\n#X obj 10 100 dac~;\n#X obj 10 130 delwrite~ a 20;\n\
                   #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 0 0 4 0;\n";
        assert!(err(two).contains("already written"));
        // non-numeric / missing / non-positive ms
        assert!(err(&base("delwrite~ a x", "delread~ a 5", "")).contains("not a number"));
        assert!(err(&base("delwrite~ a 10", "delread~ a", "")).contains("no delay time"));
        assert!(err(&base("delwrite~ a 0", "delread~ a 5", "")).contains("positive"));
        assert!(err(&base("delwrite~ a 10", "delread~ a -1", "")).contains("positive"));
        // $N names
        assert!(err(&base("delwrite~ \\$1 10", "delread~ \\$1 5", "")).contains("`$`"));
        // numeric name, extra args, no name
        assert!(err(&base("delwrite~ 3 10", "delread~ 3 5", "")).contains("numeric table name"));
        assert!(err(&base("delwrite~ a 10 1", "delread~ a 5", "")).contains("exactly two"));
        assert!(err(&base("delwrite~", "delread~ a 5", "")).contains("no table name"));
        // vd~ / delread4~ with an unconnected delay-time inlet (cycle 33)
        assert!(err(&base("delwrite~ a 10", "vd~ a", "")).contains("unconnected"));
        assert!(err(&base("delwrite~ a 10", "delread4~ a", "")).contains("unconnected"));
        // delwrite~ unconnected / fan-in / outlet edge
        let unconn =
            "#N canvas 0 0 300 200 10;\n#X obj 10 10 sig~ 0.5;\n#X obj 10 40 delwrite~ a 10;\n\
                      #X obj 10 70 delread~ a 5;\n#X obj 10 100 dac~;\n#X connect 2 0 3 0;\n\
                      #X connect 0 0 3 1;\n";
        assert!(err(unconn).contains("exactly one"));
        assert!(err(&base(
            "delwrite~ a 10",
            "delread~ a 5",
            "#X connect 0 0 1 0;\n"
        ))
        .contains("exactly one"));
        assert!(err(&base(
            "delwrite~ a 10",
            "delread~ a 5",
            "#X connect 1 0 3 1;\n"
        ))
        .contains("no outlet"));
        // delwrite~ with no reader
        let lone =
            "#N canvas 0 0 300 200 10;\n#X obj 10 10 sig~ 0.5;\n#X obj 10 40 delwrite~ a 10;\n\
                    #X obj 10 100 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n";
        assert!(err(lone).contains("has no delread~"));
        // cascaded delay lines (order unverified)
        let casc =
            "#N canvas 0 0 300 200 10;\n#X obj 10 10 sig~ 0.5;\n#X obj 10 40 delwrite~ a 10;\n\
                    #X obj 10 70 delread~ a 5;\n#X obj 10 100 delwrite~ b 10;\n\
                    #X obj 10 130 delread~ b 5;\n#X obj 10 160 dac~;\n#X connect 0 0 1 0;\n\
                    #X connect 2 0 3 0;\n#X connect 4 0 5 0;\n";
        assert!(err(casc).contains("cascaded"));
        // mixed with s~ / r~
        let sr =
            "#N canvas 0 0 300 200 10;\n#X obj 10 10 sig~ 0.5;\n#X obj 10 40 delwrite~ a 10;\n\
                  #X obj 10 70 delread~ a 5;\n#X obj 10 100 dac~;\n#X obj 10 130 s~ x;\n\
                  #X obj 10 160 r~ x;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n\
                  #X connect 0 0 4 0;\n#X connect 5 0 3 1;\n";
        assert!(err(sr).contains("__varwrite~f"));
    }

    #[test]
    fn delay_offset_quirk_and_feedback_match_hvcc_closed_form() {
        let ctx = Context::create();
        for (sr, rd) in [
            (48000.0f64, "0.5"),
            (48000.0, "1"),
            (44100.0, "0.7"),
            (96000.0, "0.01"),
        ] {
            let text = delay_sig_pd(rd);
            let m = delay_module(&ctx, &text, &[], false, DEFAULT_MAX_SR);
            let out = delay_jit_render(&m, sr, 64, 4);
            let (size, k) = delay_ref_k(sr as f32, 1.0, rd.parse::<f32>().unwrap());
            for (t, chunk) in out.chunks(128).enumerate() {
                for i in 0..64 {
                    let n = t * 64 + i;
                    let want = if n >= k { 0.5f32 } else { 0.0 };
                    assert_eq!(
                        chunk[i].to_bits(),
                        want.to_bits(),
                        "sr {} rd {} n {} size {} k {}",
                        sr,
                        rd,
                        n,
                        size,
                        k
                    );
                    assert_eq!(chunk[64 + i].to_bits(), 0.5f32.to_bits());
                }
            }
        }
        // Feedback at the quirk (write 1 ms == read 1 ms, k = 0, reader FIRST):
        // y reads the previous lap, so y[n] = 0 for n < size, then x[n - size],
        // with x = fma(y, 0.5, 0.5).
        let m = delay_module(&ctx, DELAY_FEEDBACK_PD, &[], false, DEFAULT_MAX_SR);
        let out = delay_jit_render(&m, 48000.0, 48, 4);
        let mut x: Vec<f32> = Vec::new();
        for (b, chunk) in out.chunks(96).enumerate() {
            for i in 0..48 {
                let n = b * 48 + i;
                let y = if n >= 48 { x[n - 48] } else { 0.0 };
                x.push(y.mul_add(0.5, 0.5));
                assert_eq!(chunk[i].to_bits(), y.to_bits(), "feedback L n {}", n);
                assert_eq!(
                    chunk[48 + i].to_bits(),
                    x[n].to_bits(),
                    "feedback R n {}",
                    n
                );
            }
        }
    }

    #[test]
    fn delay_ctx_matches_render_any_partition_and_sizes() {
        let ctx = Context::create();
        for (text, seeds) in [
            (DELAY_VERBATIM_PD.to_string(), &[12345i64][..]),
            (delay_sig_pd("0.3"), &[][..]),
            (DELAY_FEEDBACK_PD.to_string(), &[][..]),
        ] {
            for sr in [48000.0f64, 44100.0, 96000.0] {
                let mr = delay_module(&ctx, &text, seeds, false, DEFAULT_MAX_SR);
                let (bs, nblk) = (480usize, 30usize);
                let rend = delay_jit_render(&mr, sr, bs, nblk);
                for parts in [&[480usize][..], &[1, 7, 64, 480, 13][..]] {
                    let mc = delay_module(&ctx, &text, seeds, true, DEFAULT_MAX_SR);
                    let (l, r, _, msr) = delay_jit_ctx(&mc, sr, bs * nblk, parts);
                    assert_eq!(msr, DEFAULT_MAX_SR as i32);
                    for b in 0..nblk {
                        for i in 0..bs {
                            let n = b * bs + i;
                            assert_eq!(rend[b * 2 * bs + i].to_bits(), l[n].to_bits());
                            assert_eq!(rend[b * 2 * bs + bs + i].to_bits(), r[n].to_bits());
                        }
                    }
                }
            }
        }
        // ctx size: verbatim at 96 kHz = noise + w + r + size (4 words) + 5630 + 1 buffer.
        let mc = delay_module(&ctx, DELAY_VERBATIM_PD, &[1], true, DEFAULT_MAX_SR);
        let (_, _, sz, _) = delay_jit_ctx(&mc, 48000.0, 10, &[10]);
        assert_eq!(sz, (4 * (5630 + 1) + 4 * 4usize).div_ceil(16) * 16);
        let mc = delay_module(&ctx, DELAY_VERBATIM_PD, &[1], true, 48000);
        let (_, _, sz, msr) = delay_jit_ctx(&mc, 48000.0, 10, &[10]);
        assert_eq!(msr, 48000);
        assert_eq!(sz, (4 * (2815 + 1) + 4 * 4usize).div_ceil(16) * 16);
    }

    /// `sr > pdlang_ctx_max_sr()` (and degenerate sr) never writes outside the
    /// ctx: the table is clamped to its capacity (docs/STATE-ABI.md).
    #[test]
    fn delay_sr_above_max_is_clamped_in_bounds() {
        let ctx = Context::create();
        let text = delay_sig_pd("0.75");
        let mc = || delay_module(&ctx, &text, &[], true, 48000);
        // At max sr: exact. size 48, k = 36.
        let (l, _, _, _) = delay_jit_ctx(&mc(), 48000.0, 200, &[17]);
        assert!(l[..36].iter().all(|v| *v == 0.0) && l[36..].iter().all(|v| *v == 0.5));
        // Above max: size clamps to cap 48, D = 72 > 48 -> h = 48 -> k = 0.
        let (l, _, _, _) = delay_jit_ctx(&mc(), 96000.0, 200, &[17]);
        assert!(l.iter().all(|v| *v == 0.5), "clamped table: delay 0");
        for sr in [1.0e9f64, f64::INFINITY, f64::NAN, 0.0, -48000.0, 1.0] {
            let (l, r, _, _) = delay_jit_ctx(&mc(), sr, 300, &[7, 64]);
            assert!(
                l.iter().chain(r.iter()).all(|v| *v == 0.0 || *v == 0.5),
                "sr {}",
                sr
            );
        }
        // Render ABI: same guards (the buffer is a global of cap + 1 floats).
        let mr = delay_module(&ctx, &text, &[], false, 48000);
        let out = delay_jit_render(&mr, 96000.0, 50, 2);
        assert!(out.iter().all(|v| *v == 0.5));
    }

    /// Patches without delay lines: no new symbol, slot or global, and the
    /// max-sr option changes nothing.
    #[test]
    fn delay_absent_leaves_other_patches_unchanged() {
        for pd in [TEST_OSC_PD, TEST_CTX_ALLKINDS_PD] {
            let seeds: &[i64] = if pd.contains("noise~") { &[7] } else { &[] };
            for abi in [false, true] {
                let a = delay_build(pd, seeds, abi, DEFAULT_MAX_SR).unwrap();
                let b = delay_build(pd, seeds, abi, 48000).unwrap();
                assert_eq!(a, b);
                assert!(
                    !a.contains("pdlang_ctx_max_sr")
                        && !a.contains("del0")
                        && !a.contains("memset")
                );
            }
        }
        let ctx = Context::create();
        let a = build_ctx_from_text(&ctx, TEST_OSC_PD, &[])
            .print_to_string()
            .to_string();
        assert_eq!(a, delay_build(TEST_OSC_PD, &[], true, 12345).unwrap());
    }

    /// The render buffer is a module global (no per-block / per-call stack
    /// array, R23), and the ctx buffer lives in ctx.
    #[test]
    fn delay_buffer_not_an_alloca() {
        let r = delay_build(DELAY_VERBATIM_PD, &[1], false, DEFAULT_MAX_SR).unwrap();
        assert!(r.contains("@pdlang_del0_buf = internal global [5631 x float] zeroinitializer"));
        assert!(!r.contains("alloca ["), "no array alloca");
        let c = delay_build(DELAY_VERBATIM_PD, &[1], true, DEFAULT_MAX_SR).unwrap();
        assert!(!c.contains("@pdlang_del0_buf") && c.contains("define i32 @pdlang_ctx_max_sr()"));
    }

    // ---- cycle 33: vd~ / delread4~ (variable delay, B14) ----

    /// sig~ 0.5 -> delwrite~ a <wms> ; sig~ <ms> -> <obj> a -> dac~ L ; sig~ -> dac~ R.
    fn vd_sig_pd(obj: &str, wms: &str, ms: &str) -> String {
        format!(
            "#N canvas 0 0 300 200 10;\n#X obj 10 10 sig~ 0.5;\n#X obj 10 40 delwrite~ a {};\n\
             #X obj 110 10 sig~ {};\n#X obj 110 40 {} a;\n#X obj 10 100 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 0 0 4 1;\n",
            wms, ms, obj
        )
    }

    #[test]
    fn vd_plan_and_constant_delays() {
        let p = pdparse::parse_patch(&vd_sig_pd("vd~", "10", "2")).unwrap();
        let plan = DelayPlan::build(&p).unwrap();
        assert_eq!(plan.tables.len(), 1);
        assert_eq!(plan.vds.len(), 1);
        assert_eq!(plan.vds[0].table, 0);
        assert!(plan.readers.is_empty());
        let ctx = Context::create();
        // 2 ms @ 48 kHz = 96 samples (integer): 0 before, 0.5 from t = 96.
        for obj in ["vd~", "delread4~"] {
            let m = delay_module(&ctx, &vd_sig_pd(obj, "10", "2"), &[], false, 48000);
            let out = delay_jit_render(&m, 48000.0, 64, 20);
            let mut lft = Vec::new();
            for b in 0..20 {
                lft.extend_from_slice(&out[b * 128..b * 128 + 64]);
            }
            assert!(lft[..96].iter().all(|v| *v == 0.0), "{}", obj);
            assert!(lft[96..].iter().all(|v| *v == 0.5), "{}", obj);
        }
        // 2.01 ms = 96.48 samples: interpolates the unwritten (0) slot and the
        // first-lap mirror (0) at t = 96, so the onset is t = 97.
        let m = delay_module(&ctx, &vd_sig_pd("vd~", "10", "2.01"), &[], true, 48000);
        let (l, r, _, _) = delay_jit_ctx(&m, 48000.0, 1200, &[13, 1, 480]);
        assert!(l[..97].iter().all(|v| *v == 0.0) && l[97..].iter().all(|v| *v == 0.5));
        assert!(r.iter().all(|v| *v == 0.5));
    }

    /// Render ABI == ctx ABI under uneven block partitions, and sr > max / NaN /
    /// inf / 0 / negative never write outside the ctx (guard bytes checked by
    /// `delay_jit_ctx`) and stay finite.
    #[test]
    fn vd_ctx_partition_and_sr_guards() {
        let ctx = Context::create();
        let pd = "#N canvas 0 0 300 200 10;\n#X obj 10 10 osc~ 440;\n#X obj 10 40 delwrite~ m 5;\n\
                  #X obj 110 10 osc~ 3;\n#X obj 110 30 *~ 8;\n#X obj 110 50 +~ 3;\n\
                  #X obj 110 70 vd~ m;\n#X obj 10 100 dac~;\n#X connect 0 0 1 0;\n\
                  #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n\
                  #X connect 5 0 6 0;\n#X connect 0 0 6 1;\n";
        let mr = delay_module(&ctx, pd, &[], false, 48000);
        let out = delay_jit_render(&mr, 48000.0, 100, 30);
        let (mut rl, mut rr) = (Vec::new(), Vec::new());
        for b in 0..30 {
            rl.extend_from_slice(&out[b * 200..b * 200 + 100]);
            rr.extend_from_slice(&out[b * 200 + 100..b * 200 + 200]);
        }
        let mc = || delay_module(&ctx, pd, &[], true, 48000);
        for parts in [&[1usize][..], &[7, 64, 480, 13], &[3000]] {
            let (l, r, _, _) = delay_jit_ctx(&mc(), 48000.0, 3000, parts);
            assert!(
                l.iter().zip(&rl).all(|(a, b)| a.to_bits() == b.to_bits()),
                "{:?}",
                parts
            );
            assert!(r.iter().zip(&rr).all(|(a, b)| a.to_bits() == b.to_bits()));
        }
        assert!(rl.iter().any(|v| *v != 0.0), "non-silent");
        for sr in [
            96000.0f64,
            1.0e9,
            f64::INFINITY,
            f64::NAN,
            0.0,
            -48000.0,
            1.0,
        ] {
            let (l, _, _, _) = delay_jit_ctx(&mc(), sr, 900, &[7, 64]);
            assert!(l.iter().all(|v| v.is_finite()), "sr {}", sr);
        }
        let o = delay_jit_render(&delay_module(&ctx, pd, &[], false, 48000), 1.0e9, 50, 4);
        assert!(o.iter().all(|v| v.is_finite()));
    }

    /// hvcc's verbatim tests/pd/signal/test-vd.pd: a vd~ on a bare
    /// `table del-name 1024` (no delwrite~) — lowered (never-written zero
    /// table), renders silence like hvcc.
    #[test]
    fn vd_bare_table_verbatim_is_silent() {
        let pd = "#N canvas 212 173 255 123 10;\n#X obj 13 11 sig~ 1;\n#X obj 13 34 vd~ name;\n\
                  #X obj 13 58 dac~;\n#X obj 71 34 table del-name 1024;\n#X connect 0 0 1 0;\n\
                  #X connect 1 0 2 0;\n#X connect 1 0 2 1;\n";
        let p = pdparse::parse_patch(pd).unwrap();
        let plan = DelayPlan::build(&p).unwrap();
        assert_eq!(plan.tables[0].bare, Some(1024));
        let ctx = Context::create();
        let m = delay_module(&ctx, pd, &[], false, 48000);
        let out = delay_jit_render(&m, 48000.0, 64, 40);
        assert!(out.iter().all(|v| v.to_bits() == 0), "+0.0 everywhere");
        let mc = delay_module(&ctx, pd, &[], true, 48000);
        let (l, r, _, _) = delay_jit_ctx(&mc, 44100.0, 2000, &[5, 64]);
        assert!(l.iter().chain(r.iter()).all(|v| v.to_bits() == 0));
    }

    #[test]
    fn vd_hard_errors() {
        let err = |text: &str| -> String {
            match delay_build(text, &[], false, DEFAULT_MAX_SR) {
                Ok(_) => panic!("expected a hard error for:\n{}", text),
                Err(e) => e,
            }
        };
        let hdr =
            "#N canvas 0 0 300 200 10;\n#X obj 10 10 sig~ 0.5;\n#X obj 10 40 delwrite~ a 10;\n\
                   #X obj 110 10 sig~ 2;\n";
        let mk = |vd: &str, extra: &str| {
            format!(
                "{}#X obj 110 40 {};\n#X obj 10 100 dac~;\n#X connect 0 0 1 0;\n\
                 #X connect 3 0 4 0;\n{}",
                hdr, vd, extra
            )
        };
        let wired = |vd: &str, extra: &str| mk(vd, &format!("#X connect 2 0 3 0;\n{}", extra));
        // unconnected delay-time inlet
        assert!(err(&mk("vd~ a", "")).contains("unconnected"));
        // no delwrite~ of that name (and no table)
        assert!(err(&wired("vd~ b", "")).contains("no delwrite~"));
        // $N / numeric / missing name args
        assert!(err(&wired("vd~ \\$1", "")).contains("`$`"));
        assert!(err(&wired("vd~ 3", "")).contains("numeric table name"));
        assert!(err(&wired("vd~", "")).contains("no table name"));
        // Cycle 69 (w1-fm5): an arg after the name is ignored, as hvcc's vd~.pd reads only $1 (quotes
        // fm5-cycle69 [VD1]); it used to be the "exactly one arg" hard error.
        assert!(delay_build(&wired("vd~ a 5", ""), &[], false, DEFAULT_MAX_SR).is_ok());
        // fan-in into the delay-time inlet
        assert!(err(&wired("vd~ a", "#X connect 0 0 3 0;\n")).contains("fan-in"));
        // a message box into vd~ (message edge)
        let msg = "#N canvas 0 0 300 200 10;\n#X obj 10 10 sig~ 0.5;\n#X obj 10 40 delwrite~ a 10;\n\
                   #X msg 110 10 2;\n#X obj 110 40 vd~ a;\n#X obj 10 100 dac~;\n#X connect 0 0 1 0;\n\
                   #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n";
        assert!(err(msg).contains("`msg`"), "{}", err(msg));
        // vd~ feeding ANOTHER table's writer (cascade)
        let casc =
            "#N canvas 0 0 300 200 10;\n#X obj 10 10 sig~ 0.5;\n#X obj 10 40 delwrite~ a 10;\n\
                    #X obj 110 10 sig~ 2;\n#X obj 110 40 vd~ a;\n#X obj 110 70 delwrite~ b 10;\n\
                    #X obj 210 10 sig~ 1;\n#X obj 210 40 vd~ b;\n#X obj 10 100 dac~;\n\
                    #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
                    #X connect 5 0 6 0;\n#X connect 6 0 7 0;\n#X connect 3 0 7 1;\n";
        assert!(err(casc).contains("not its own"), "{}", err(casc));
        // delay time computed from a delay-line read
        let dep =
            "#N canvas 0 0 300 200 10;\n#X obj 10 10 sig~ 0.5;\n#X obj 10 40 delwrite~ a 10;\n\
                   #X obj 110 10 delread~ a 1;\n#X obj 110 40 vd~ a;\n#X obj 10 100 dac~;\n\
                   #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n";
        assert!(
            err(dep).contains("depends on the delay-line read"),
            "{}",
            err(dep)
        );
        // inlet 1 / outlet 1
        assert!(err(&wired("vd~ a", "#X connect 0 0 3 1;\n")).contains("inlet 1"));
        assert!(err(&wired("vd~ a", "#X connect 3 1 4 1;\n")).contains("outlet 1"));
        // bare table: name clash with a delwrite~, non-integer size, connected
        assert!(err(&wired("vd~ a", "#X obj 300 10 table del-a 100;\n"))
            .contains("two tables with one name"));
        let bare = |tbl: &str, extra: &str| {
            format!(
                "#N canvas 0 0 300 200 10;\n#X obj 10 10 sig~ 1;\n#X obj 10 40 vd~ n;\n\
                 #X obj 10 70 dac~;\n#X obj 100 40 {};\n#X obj 200 10 bang;\n\
                 #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n{}",
                tbl, extra
            )
        };
        assert!(err(&bare("table del-n 10.5", "")).contains("integer size"));
        assert!(err(&bare("table del-n", "")).contains("integer size"));
        assert!(err(&bare("table del-n 10", "#X connect 4 0 3 0;\n")).contains("is connected"));
        // vd~ + signal s~/r~ in one patch (unverified relative order, cycle 32 rule)
        let sr = wired(
            "vd~ a",
            "#X obj 300 10 s~ q;\n#X obj 300 40 r~ q;\n#X connect 0 0 5 0;\n",
        );
        assert!(err(&sr).contains("relative schedule order"), "{}", err(&sr));
        // cycle-32 errors still hold with a vd~ present: read > write
        let rw = wired(
            "vd~ a",
            "#X obj 300 40 delread~ a 20;\n#X connect 5 0 4 1;\n",
        );
        assert!(err(&rw).contains("longer than"), "{}", err(&rw));
    }

    /// Patches without vd~ are unchanged by the vd~ machinery (no head cell,
    /// no mirror code, no new constants).
    #[test]
    fn vd_absent_leaves_delay_patches_unchanged() {
        for abi in [false, true] {
            let a = delay_build(DELAY_VERBATIM_PD, &[1], abi, DEFAULT_MAX_SR).unwrap();
            assert!(!a.contains("_th") && !a.contains("vdm") && !a.contains("vd_s1k"));
        }
        let b = delay_build(&vd_sig_pd("vd~", "10", "2"), &[], true, DEFAULT_MAX_SR).unwrap();
        assert!(b.contains("del0_th") && b.contains("vdm0_nv") && b.contains("vd_s1k"));
    }

    // ---------------------------------------------------------------------
    // Cycle 35 (R26): the static loadbang event schedule (`crate::control`).
    // ---------------------------------------------------------------------

    /// hvcc's verbatim `tests/pd/signal/test-line.pd` (not a `TEST_*_PD` anchor:
    /// `dac~ 1` is a 1-channel hvcc render, outside the sweep's 2-channel rows).
    const CTL_TEST_LINE: &str = "#N canvas 446 209 231 190 10;\n\
        #X obj 14 9 loadbang;\n#X obj 14 129 line~;\n#X obj 14 152 dac~ 1;\n\
        #X obj 93 73 del 500;\n#X msg 14 73 1 2000;\n#X obj 14 33 t a a a a;\n\
        #X msg 63 73 0;\n#X obj 147 73 del 750;\n#X msg 93 95 1 500;\n#X msg 147 95 1;\n\
        #X connect 0 0 5 0;\n#X connect 1 0 2 0;\n#X connect 3 0 8 0;\n#X connect 4 0 1 0;\n\
        #X connect 5 0 4 0;\n#X connect 5 1 6 0;\n#X connect 5 2 3 0;\n#X connect 5 3 7 0;\n\
        #X connect 6 0 1 0;\n#X connect 7 0 9 0;\n#X connect 8 0 1 0;\n#X connect 9 0 1 0;\n";

    /// hvcc's line~ (HV_SIMD_NONE) driven by test-line's event list at 48 kHz,
    /// in Rust f32 — an independent reference of the kernel and the ramp op.
    fn ref_test_line(total: usize) -> Vec<f32> {
        struct L {
            n: i32,
            x: f32,
            m: f32,
            t: f32,
        }
        fn ramp(o: &mut L, v: f32, ms: f32) {
            let nn = (ms as f64 * 48000.0 / 1000.0) as u32 as i32;
            o.x = if o.n > 0 { o.x + o.m } else { o.t };
            o.n = nn;
            o.m = (v - o.x) / (nn as f32);
            o.t = v;
        }
        // ts 0: [0( jump (a no-op from the zeroed state), then [1 2000( ramp.
        let mut o = L {
            n: 0,
            x: 0.0,
            m: 0.0,
            t: 0.0,
        };
        ramp(&mut o, 1.0, 2000.0);
        let mut out = Vec::with_capacity(total);
        for s in 0..total {
            if s == 24000 {
                ramp(&mut o, 1.0, 500.0);
            }
            if s == 36000 {
                o = L {
                    n: 0,
                    x: 1.0,
                    m: 0.0,
                    t: 1.0,
                };
            }
            out.push(if o.n < 0 { o.t } else { o.x } + 0.0);
            o.n -= 1;
            o.x += o.m;
        }
        out
    }

    /// test-line.pd lowers in both ABIs; the render path equals an independent
    /// f32 reference of hvcc's line~ + event list BIT-EXACTLY on L, R is +0.0,
    /// and the ctx path equals the render for an odd block partition.
    #[test]
    fn ctl_test_line_render_and_ctx_exact() {
        let ctx = Context::create();
        let patch = pdparse::parse_patch(CTL_TEST_LINE).unwrap();
        let m = build_module_from_graph(&ctx, "m", &patch).expect("test-line lowers");
        m.verify().expect("verifies");
        let (bs, nblk) = (480usize, 100usize);
        let out = jit_render_blocks(&m, bs, nblk);
        let refv = ref_test_line(bs * nblk);
        let mut l = Vec::new();
        for b in 0..nblk {
            l.extend_from_slice(&out[2 * b * bs..2 * b * bs + bs]);
            assert!(out[2 * b * bs + bs..2 * (b + 1) * bs]
                .iter()
                .all(|v| v.to_bits() == 0));
        }
        let ndiff = l
            .iter()
            .zip(&refv)
            .filter(|(a, b)| a.to_bits() != b.to_bits())
            .count();
        assert_eq!(ndiff, 0, "test-line L vs f32 reference");
        assert_eq!(l[47999], 1.0);
        let c = build_ctx_module_from_graph_seeded(&ctx, "c", &patch, None).expect("ctx lowers");
        c.verify().expect("ctx verifies");
        let co = jit_ctx_render(&c, bs, nblk, &[1, 7, 64, 480, 13]);
        assert_eq!(
            out.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            co.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            "ctx (partitioned) == render"
        );
    }

    /// B3: a control patch's render IR keeps every alloca in `entry`; the
    /// per-sample loop has no `double` op (f64 only at init); 0 fast-math.
    #[test]
    fn ctl_allocas_in_entry_and_no_f64_in_loop() {
        let ctx = Context::create();
        let patch = pdparse::parse_patch(CTL_TEST_LINE).unwrap();
        let ir = build_module_from_graph(&ctx, "m", &patch)
            .unwrap()
            .print_to_string()
            .to_string();
        let mut block = String::from("entry");
        for line in ir.lines() {
            let s = line.trim();
            let is_label = !line.starts_with(' ')
                && !s.is_empty()
                && !s.starts_with(';')
                && !s.starts_with("define")
                && !s.starts_with("declare")
                && !s.starts_with('}')
                && !s.starts_with('!')
                && !s.starts_with("attributes")
                && !s.starts_with("source_filename")
                && !s.starts_with("target")
                && s.contains(':');
            if is_label {
                block = s.split(':').next().unwrap().to_string();
                continue;
            }
            if s.starts_with("define") {
                block = String::from("entry");
            }
            if block != "entry" {
                assert!(
                    !s.contains("alloca"),
                    "alloca outside entry ({}): {}",
                    block,
                    s
                );
                assert!(
                    !s.contains("double"),
                    "f64 outside entry ({}): {}",
                    block,
                    s
                );
            }
            for f in [
                "fast", "reassoc", "contract", "afn", "nnan", "ninf", "arcp", "nsz",
            ] {
                assert!(!s.contains(&format!(" {} ", f)), "fast-math `{}`: {}", f, s);
            }
        }
        assert!(
            ir.contains("ev.check") && ir.contains("ctlsel1_bi"),
            "{}",
            ir
        );
    }

    /// Section-5 shapes are hard errors through the lowering entry (rc 15 path).
    #[test]
    fn ctl_hard_errors_through_lowering() {
        let ctx = Context::create();
        let lower =
            |pd: &str| build_module_from_graph(&ctx, "m", &pdparse::parse_patch(pd).unwrap());
        let metro = CTL_TEST_LINE.replace("del 500", "metro 500");
        // Cycle 63 (B70): line~ is a run-time queue target, so a metro into it lowers (= retired row
        // herr35_h01_metro, this very shape, MATCH hvcc native + emcc).
        assert!(lower(&metro).is_ok());
        // Cycle 40: control fan-out is lowered (hvcc's #X connect order), so this
        // shape (t outlet 0 -> msg AND line~) now compiles.
        let fanout = format!("{}#X connect 5 0 1 0;\n", CTL_TEST_LINE);
        assert!(lower(&fanout).is_ok());
        let sym = CTL_TEST_LINE.replace("#X msg 147 95 1;", "#X msg 147 95 set 1;");
        // Cycle 63 (B70): `set 1` into a queue-driven line~ is ignored as by sLine_onMessage (= retired row
        // herr35_h07_symbol, this shape, MATCH hvcc).
        assert!(lower(&sym).is_ok());
        let into_dac = CTL_TEST_LINE.replace("#X connect 9 0 1 0;", "#X connect 9 0 2 0;");
        let e = lower(&into_dac).unwrap_err();
        assert!(e.contains("signal-only") && e.contains("dac~"), "{}", e);
    }

    /// Message-driven phasor~ (test-phasor-control.pd shape) and a signal-rate
    /// phasor~ with a phase reset (probe p6 shape) lower in both ABIs; the
    /// partitioned ctx equals the render bit for bit.
    #[test]
    fn ctl_phasor_shapes_ctx_equals_render() {
        let pc = "#N canvas 457 266 247 281 10;\n#X obj 92 151 phasor~;\n#X obj 60 62 t b b b;\n\
            #X obj 42 92 del 750;\n#X obj 60 30 loadbang;\n\
            #X obj 140 30 bng 15 250 50 0 empty empty empty 17 7 0 10 -262144 -1\n-1;\n\
            #X obj 92 179 dac~ 1;\n#X msg 147 115 220;\n#X obj 96 91 del 250;\n#X msg 92 113 -440;\n\
            #X msg 42 115 880;\n#X connect 0 0 5 0;\n#X connect 1 0 2 0;\n#X connect 1 1 7 0;\n\
            #X connect 1 2 6 0;\n#X connect 2 0 9 0;\n#X connect 3 0 1 0;\n#X connect 4 0 1 0;\n\
            #X connect 6 0 0 0;\n#X connect 7 0 8 0;\n#X connect 8 0 0 0;\n#X connect 9 0 0 0;\n";
        let p6 = "#N canvas 0 0 300 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 t b b b b;\n\
            #X msg 10 80 300;\n#X msg 60 80 1500 333.3;\n#X obj 120 80 del 211.7;\n\
            #X msg 120 110 0.25;\n#X obj 60 150 line~;\n#X obj 60 180 phasor~;\n\
            #X obj 60 210 dac~ 1 2;\n#X obj 180 80 del 400;\n#X msg 180 110 -700 100;\n\
            #X connect 0 0 1 0;\n#X connect 1 0 3 0;\n#X connect 1 1 2 0;\n#X connect 1 2 4 0;\n\
            #X connect 1 3 9 0;\n#X connect 2 0 6 0;\n#X connect 3 0 6 0;\n#X connect 4 0 5 0;\n\
            #X connect 5 0 7 1;\n#X connect 6 0 7 0;\n#X connect 7 0 8 1;\n#X connect 6 0 8 0;\n\
            #X connect 9 0 10 0;\n#X connect 10 0 6 0;\n";
        for pd in [pc, p6] {
            let ctx = Context::create();
            let patch = pdparse::parse_patch(pd).unwrap();
            let m = build_module_from_graph(&ctx, "m", &patch).expect("lowers");
            m.verify().expect("verifies");
            let c = build_ctx_module_from_graph_seeded(&ctx, "c", &patch, None).expect("ctx");
            c.verify().expect("ctx verifies");
            let (bs, nblk) = (64usize, 600usize);
            let r = jit_render_blocks(&m, bs, nblk);
            let k = jit_ctx_render(&c, bs, nblk, &[1, 7, 64, 480, 13]);
            assert!(r.iter().any(|v| *v != 0.0));
            assert_eq!(
                r.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                k.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
            );
        }
    }

    // ---- cycle 36 (w1-dacargs): dac~ channel args (B24) + sig~/osc~ messages ----

    fn pd36(objs: &[&str], conns: &[(usize, usize, usize, usize)]) -> String {
        let mut s = String::from("#N canvas 0 0 400 400 10;\n");
        for (i, o) in objs.iter().enumerate() {
            match o.strip_prefix("msg ") {
                Some(b) => s += &format!("#X msg 10 {} {};\n", 20 + 20 * i, b),
                None => s += &format!("#X obj 10 {} {};\n", 20 + 20 * i, o),
            }
        }
        for (a, b, c, d) in conns {
            s += &format!("#X connect {} {} {} {};\n", a, b, c, d);
        }
        s
    }

    /// Render + partitioned ctx of `pd`; asserts they are bit-identical.
    fn render36(pd: &str, bs: usize, nblk: usize) -> Vec<u32> {
        let ctx = Context::create();
        let patch = pdparse::parse_patch(pd).unwrap();
        let m = build_module_from_graph(&ctx, "m", &patch).expect("lowers");
        m.verify().expect("verifies");
        let c = build_ctx_module_from_graph_seeded(&ctx, "c", &patch, None).expect("ctx");
        c.verify().expect("ctx verifies");
        let r: Vec<u32> = jit_render_blocks(&m, bs, nblk)
            .iter()
            .map(|v| v.to_bits())
            .collect();
        let k: Vec<u32> = jit_ctx_render(&c, bs, nblk, &[1, 7, 64, 480, 13])
            .iter()
            .map(|v| v.to_bits())
            .collect();
        assert_eq!(r, k, "ctx (partitioned) must equal render bit for bit");
        r
    }

    /// Block-major [bs L][bs R] -> (L, R).
    fn split36(v: &[u32], bs: usize) -> (Vec<u32>, Vec<u32>) {
        let (mut l, mut r) = (Vec::new(), Vec::new());
        for b in v.chunks(2 * bs) {
            l.extend_from_slice(&b[..bs]);
            r.extend_from_slice(&b[bs..]);
        }
        (l, r)
    }

    /// hvcc HLangDac.py:46-50: inlet i -> channel args[i] - 1. `dac~ 2` puts
    /// inlet 0 on R and leaves L +0.0; `dac~ 2 1` swaps; the identity maps
    /// (`dac~ 1 2`, `dac~ 1`) keep the IR byte-identical to the no-arg form.
    #[test]
    fn dac_args_route_channels() {
        let (bs, nb) = (64, 40);
        let id = render36(&pd36(&["osc~ 440", "dac~"], &[(0, 0, 1, 0)]), bs, nb);
        let d2 = render36(&pd36(&["osc~ 440", "dac~ 2"], &[(0, 0, 1, 0)]), bs, nb);
        let (idl, idr) = split36(&id, bs);
        let (d2l, d2r) = split36(&d2, bs);
        assert!(idr.iter().all(|b| *b == 0), "identity R unconnected = +0.0");
        assert!(d2l.iter().all(|b| *b == 0), "dac~ 2: L is +0.0 bits");
        assert_eq!(d2r, idl, "dac~ 2: inlet 0 lands on R");
        let two = |dac: &str, a: usize, b: usize| {
            pd36(
                &["osc~ 440", "phasor~ 330", dac],
                &[(0, 0, 2, a), (1, 0, 2, b)],
            )
        };
        let sw = render36(&two("dac~ 2 1", 0, 1), bs, nb);
        let crossed = render36(&two("dac~", 1, 0), bs, nb);
        assert_eq!(sw, crossed, "dac~ 2 1 == crossed edges into dac~");
        let ir = |pd: &str| {
            let ctx = Context::create();
            let m = build_module_from_graph(&ctx, "m", &pdparse::parse_patch(pd).unwrap()).unwrap();
            m.print_to_string().to_string()
        };
        assert_eq!(ir(&two("dac~ 1 2", 0, 1)), ir(&two("dac~", 0, 1)));
        assert_eq!(
            ir(&pd36(&["osc~ 440", "dac~ 1"], &[(0, 0, 1, 0)])),
            ir(&pd36(&["osc~ 440", "dac~"], &[(0, 0, 1, 0)]))
        );
    }

    /// Every new dac~ refusal (rc 15 path): out of range, non-integer (hvcc's
    /// `int()`), two inlets on one channel, an edge into an inlet the args lack.
    #[test]
    fn dac_args_hard_errors() {
        let one = |dac: &str| pd36(&["osc~ 440", dac], &[(0, 0, 1, 0)]);
        let e = lower_err(&one("dac~ 3"));
        assert!(e.contains("channel 3 is outside 1..2"), "{}", e);
        let e = lower_err(&one("dac~ 0 2"));
        assert!(e.contains("channel 0 is outside 1..2"), "{}", e);
        let e = lower_err(&one("dac~ 2.0"));
        assert!(e.contains("`2.0` is not an integer"), "{}", e);
        let e = lower_err(&one("dac~ left"));
        assert!(e.contains("`left` is not an integer"), "{}", e);
        let both = |dac: &str| {
            pd36(
                &["osc~ 440", "osc~ 220", dac],
                &[(0, 0, 2, 0), (1, 0, 2, 1)],
            )
        };
        let e = lower_err(&both("dac~ 1 1"));
        assert!(e.contains("inlets 0 and 1 both write channel 1"), "{}", e);
        let e = lower_err(&both("dac~ 2"));
        assert!(
            e.contains("has 1 inlet(s) but node 1 connects to inlet 1"),
            "{}",
            e
        );
    }

    /// sig~ set at the loadbang instant and after `del 7.3` (sVarf_onMessage):
    /// L = sig~ = 0.3f from sample 0, -0.6f from sample 350 (48 kHz:
    /// (u32)(7.3f * 48000 / 1000) = 350); R = osc~ * sig~. Render == ctx.
    #[test]
    fn ctl_sig_message_values() {
        let pd = pd36(
            &[
                "loadbang", "t b b", "msg 0.3", "del 7.3", "msg -0.6", "sig~ 0.7", "osc~ 440",
                "*~", "dac~",
            ],
            &[
                (0, 0, 1, 0),
                (1, 1, 2, 0),
                (1, 0, 3, 0),
                (2, 0, 5, 0),
                (3, 0, 4, 0),
                (4, 0, 5, 0),
                (6, 0, 7, 0),
                (5, 0, 7, 1),
                (5, 0, 8, 0),
                (7, 0, 8, 1),
            ],
        );
        let (l, r) = split36(&render36(&pd, 64, 10), 64);
        assert!(l[..350].iter().all(|b| *b == 0.3f32.to_bits()));
        assert!(l[350..].iter().all(|b| *b == (-0.6f32).to_bits()));
        assert!(r.iter().any(|b| *b != 0));
    }

    /// osc~ frequency / phase messages (osc~.pd's `__phasor_k~f`): a frequency
    /// change after `del 2` (96 samples at 48 kHz) leaves the first 96 samples
    /// equal to the constant osc~ and changes the rest; a loadbang phase reset
    /// changes sample 0.
    #[test]
    fn ctl_osc_messages_lower() {
        let base = pd36(&["osc~ 330", "dac~"], &[(0, 0, 1, 0)]);
        let fq = pd36(
            &["loadbang", "del 2", "msg 660", "osc~ 330", "dac~"],
            &[(0, 0, 1, 0), (1, 0, 2, 0), (2, 0, 3, 0), (3, 0, 4, 0)],
        );
        let (b, _) = split36(&render36(&base, 64, 10), 64);
        let (f, _) = split36(&render36(&fq, 64, 10), 64);
        assert_eq!(b[..96], f[..96]);
        assert_ne!(b[96..], f[96..]);
        let ph = pd36(
            &["loadbang", "msg 0.25", "osc~ 330", "dac~"],
            &[(0, 0, 1, 0), (1, 0, 2, 1), (2, 0, 3, 0)],
        );
        let (p, _) = split36(&render36(&ph, 64, 2), 64);
        assert_ne!(p[0], b[0], "phase reset applied before sample 0");
    }

    /// Cycle 42 (B38) reference model of a signal-frequency osc~ (hvcc
    /// `__hv_phasor_f` + the osc~.pd cosine stage, HV_SIMD_NONE), one channel:
    /// constant input `f` (a `sig~`), initial phase bits `ph0`, sr 48000.
    fn osc_sig_model(f: f32, ph0: u32, n: usize) -> Vec<u32> {
        let f2sc = (4294967296.0f64 / 48000.0) as f32;
        let mut phase = ph0;
        (0..n)
            .map(|_| {
                let p = f32::from_bits((phase >> 9) | 0x3F80_0000) - 1.0;
                phase = phase.wrapping_add((f * f2sc) as i32 as u32);
                let x = ((p - 0.5).abs() - 0.25) * (TWO_PI as f32);
                let x2 = x * x;
                let x3 = x * x2;
                let x5 = x3 * x2;
                let s = x3.mul_add(C3 as f32, x);
                (x5.mul_add(C5 as f32, s) + 0.0).to_bits()
            })
            .collect()
    }

    /// `sig~ 1000 -> osc~ -> dac~` and `sig~ -440 -> osc~` (render + ctx ABIs,
    /// partitioned ctx) are bit-exact to the hvcc model; the creation arg is
    /// unused (sPhasor_init) and a bare `osc~` is accepted.
    #[test]
    fn osc_signal_freq_jit_bit_exact() {
        for (f, arg) in [(1000.0f32, "osc~ 220"), (-440.0, "osc~")] {
            let sig = format!("sig~ {}", f);
            let pd = pd36(
                &[&sig, arg, "dac~"],
                &[(0, 0, 1, 0), (1, 0, 2, 0), (1, 0, 2, 1)],
            );
            let (l, r) = split36(&render36(&pd, 64, 10), 64);
            let want = osc_sig_model(f, 0, 640);
            assert_eq!(l, want, "{}", f);
            assert_eq!(r, want, "{}", f);
        }
    }

    /// A loadbang phase message into a signal-frequency osc~ sets the
    /// `__phasor~f` phase before sample 0 (`sPhasor_onMessage` letIn 1).
    #[test]
    fn osc_signal_freq_phase_message() {
        let pd = pd36(
            &["loadbang", "msg 0.25", "sig~ 500", "osc~ 440", "dac~"],
            &[(0, 0, 1, 0), (1, 0, 3, 1), (2, 0, 3, 0), (3, 0, 4, 0)],
        );
        let (l, _) = split36(&render36(&pd, 64, 4), 64);
        assert_eq!(l, osc_sig_model(500.0, 0x4000_0000, 256));
    }

    /// IR shape: the signal osc~ emits its own `oss_` values, exactly 2
    /// llvm.fma.f32 (= hvcc's 2 __hv_fma_f), the f2sc init, 0 fast-math.
    #[test]
    fn osc_signal_freq_ir_shape() {
        let ctx = Context::create();
        let pd = pd36(
            &["sig~ 1000", "osc~", "dac~"],
            &[(0, 0, 1, 0), (1, 0, 2, 0)],
        );
        let m = build_module_from_text(&ctx, "m", &pd);
        let ll = m.print_to_string().to_string();
        assert!(
            ll.contains("%oss_stepf") && ll.contains("%oss_s2") && ll.contains("phs_f2sc"),
            "{}",
            ll
        );
        assert_eq!(ll.matches("call float @llvm.fma.f32").count(), 2, "{}", ll);
        for flag in [" fast ", " reassoc ", " contract ", " afn "] {
            assert!(!ll.contains(flag), "{}", ll);
        }
    }

    /// Every new sig~ / osc~ refusal through the lowering entry (rc 15 path).
    /// Cycle 42 (B38): `sig~ -> osc~` and a signal freq + a loadbang phase now
    /// LOWER (`osc_signal_freq_*` tests); the two signal-osc~ shapes that stay
    /// refused replace them (herr42_e01 / herr42_e02).
    #[test]
    fn ctl_sig_osc_hard_errors() {
        let e = lower_err(&pd36(
            &["loadbang", "msg 220", "sig~ 440", "osc~ 0", "dac~"],
            &[(0, 0, 1, 0), (1, 0, 3, 0), (2, 0, 3, 0), (3, 0, 4, 0)],
        ));
        assert!(
            e.contains(
                "osc~ (node 3) has a signal on its frequency inlet 0 and also a message edge \
                 into inlet 0 (from node 1)"
            ),
            "{}",
            e
        );
        let e = lower_err(&pd36(
            &["phasor~ 2", "sig~ 440", "osc~", "dac~"],
            &[(1, 0, 2, 0), (0, 0, 2, 1), (2, 0, 3, 0)],
        ));
        assert!(
            e.contains("osc~ (node 2) inlet 1 is connected (from node 0)"),
            "{}",
            e
        );
        let e = lower_err(&pd36(
            &["loadbang", "msg 0.5", "sig~", "dac~"],
            &[(0, 0, 1, 0), (1, 0, 2, 1), (2, 0, 3, 0)],
        ));
        assert!(e.contains("sig~ has 1 inlet(s) in hvcc"), "{}", e);
        let e = lower_err(&pd36(
            &["loadbang", "msg 0.5", "osc~ 100", "dac~"],
            &[(0, 0, 1, 0), (1, 0, 2, 2), (2, 0, 3, 0)],
        ));
        assert!(e.contains("osc~ has 2 inlet(s) in hvcc"), "{}", e);
        let e = lower_err(&pd36(
            &["loadbang", "msg 0.5", "sig~ foo", "dac~"],
            &[(0, 0, 1, 0), (1, 0, 2, 0), (2, 0, 3, 0)],
        ));
        assert!(
            e.contains("a message-driven sig~ needs no creation arg or one number"),
            "{}",
            e
        );
        let e = lower_err(&pd36(
            &["loadbang", "msg 2", "osc~ 100", "dac~"],
            &[(0, 0, 1, 0), (1, 0, 2, 1), (2, 0, 3, 0)],
        ));
        assert!(e.contains("osc~ phase 2 wraps"), "{}", e);
    }

    // ---- cycle 37 (B27, docs/DESIGN-args.md): creation args as hvcc's C literal ----

    /// `1 + 2^-24` is an exact binary32 MIDPOINT. Its shortest f64 repr
    /// `1.0000000596046448` is ABOVE the midpoint, so hvcc's C literal
    /// `1.0000000596046448f` rounds UP to `1 + 2^-23`, while `f64 as f32`
    /// ties-to-even DOWN to 1.0. `arg_f32` must be the C literal.
    #[test]
    fn arg_f32_is_the_c_literal_not_a_double_rounding() {
        let mid = 1.0000000596046448f64;
        assert_eq!(mid, 1.0 + 2f64.powi(-24));
        assert_eq!((mid as f32).to_bits(), 0x3F80_0000, "f64->f32 ties to even");
        assert_eq!(
            arg_f32(mid).to_bits(),
            0x3F80_0001,
            "C literal rounds the decimal"
        );
        assert_eq!(arg_f32(440.1), 440.1f32);
        assert_eq!(arg_f32(1000.3), 1000.3f32);
        assert_eq!(arg_f32(1e-7), 1e-7f32);
        assert_eq!(arg_f32(-0.3), -0.3f32);
        assert_eq!(arg_f32(440.0), 440.0f32);
    }

    /// Patch text with `{}` replaced by the arg.
    fn args_ir(tmpl: &str, arg: &str) -> String {
        let ctx = Context::create();
        let m = build_from_text(&ctx, "argx", &tmpl.replace("{}", arg));
        let ir: String = m.print_to_string().to_string();
        drop(m);
        ir
    }

    /// One template per arg-consuming object (DESIGN-args rows). Each must lower a
    /// non-f32-exact decimal EXACTLY as the f32 hvcc's C literal denotes (the same
    /// IR as the patch written with that f32's exact decimal).
    const ARGX_TEMPLATES: &[(&str, &str)] = &[
        ("osc~", "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ {};\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n"),
        ("phasor~", "#N canvas 0 0 1 1 10;\n#X obj 0 0 phasor~ {};\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n"),
        ("sig~", "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ {};\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n"),
        ("*~", "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 3;\n#X obj 0 0 *~ {};\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n"),
        ("+~", "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 3;\n#X obj 0 0 +~ {};\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n"),
        ("clip~", "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 3;\n#X obj 0 0 clip~ -0.5 {};\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n"),
        ("lop~", "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 3;\n#X obj 0 0 lop~ {};\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n"),
        ("hip~", "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 3;\n#X obj 0 0 hip~ {};\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n"),
        ("bp~", "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 3;\n#X obj 0 0 bp~ 1000 {};\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n"),
        ("biquad~", "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 3;\n#X obj 0 0 biquad~ 0 0 {};\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n"),
    ];

    #[test]
    fn creation_args_lower_as_hvcc_c_float_literals() {
        // (decimal in the patch, exact decimal of hvcc's f32 literal)
        let cases = [
            ("1.0000000596046448", "1.00000011920928955078125"),
            ("440.1", "440.100006103515625"),
        ];
        for (obj, tmpl) in ARGX_TEMPLATES {
            for (dec, exact) in cases {
                assert_eq!(
                    args_ir(tmpl, dec),
                    args_ir(tmpl, exact),
                    "{} {}: must lower as hvcc's f32 literal {}",
                    obj,
                    dec,
                    exact
                );
            }
        }
    }

    /// Discrimination: the midpoint arg is NOT lowered as 1.0 (what `as f32`
    /// gave), for every object whose IR carries the value directly.
    #[test]
    fn midpoint_arg_is_not_ties_to_even() {
        for (obj, tmpl) in ARGX_TEMPLATES {
            assert_ne!(
                args_ir(tmpl, "1.0000000596046448"),
                args_ir(tmpl, "1"),
                "{}: 1.0000000596046448 must not lower as 1.0",
                obj
            );
        }
    }

    /// `osc~ 440.1`: the phase increment is `(i32)((double)440.1f * (2^32/sr))`
    /// (hvcc `sPhasor_k_updateFrequency`), NOT from the f64 440.1 (cycle-36 f1).
    #[test]
    fn osc_frac_freq_increment_from_f32_literal() {
        let t = ARGX_TEMPLATES[0].1;
        let ir = args_ir(t, "440.1");
        let want = format!("{:?}", 440.1f32 as f64); // 440.1000061035156
        assert!(
            ir.contains("0x407B8199A0000000"),
            "osc~ 440.1 must carry the f32-exact double {} (0x407B8199A0000000):\n{}",
            want,
            ir
        );
        // The cycle-36 defect: the raw f64 440.1 (0x407B81999999999A) as the factor.
        assert!(
            !ir.contains("0x407B81999999999A"),
            "f64 440.1 must not reach the IR"
        );
    }

    /// delwrite~ / delread~ ms and `del` times go through the same literal.
    #[test]
    fn delay_ms_args_lower_as_c_float_literals() {
        let t = "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 3;\n#X obj 0 0 delwrite~ q 100;\n\
                 #X obj 0 0 delread~ q {};\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n\
                 #X connect 2 0 3 0;\n#X connect 2 0 3 1;\n";
        assert_eq!(args_ir(t, "10.7"), args_ir(t, "10.69999980926513671875"));
        assert_eq!(
            args_ir(t, "1.0000000596046448"),
            args_ir(t, "1.00000011920928955078125")
        );
        let (_, ms) = delay_args(
            &pdparse::parse_patch(&t.replace("{}", "1.0000000596046448"))
                .unwrap()
                .nodes[2],
        )
        .unwrap();
        assert_eq!(ms.to_bits(), 0x3F80_0001);
    }

    // ---- cycle 38 (w1-sigbr): throw~/catch~, samphold~, the mtof~ family ----

    /// A 1-throw `throw~ a`/`catch~ a` patch lowers to the SAME IR as the
    /// `s~ a`/`r~ a` spelling (hvcc: same send/receive objects, other prefix).
    #[test]
    fn throwcatch_single_is_sendrecv_alias() {
        let tc = "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 440.1;\n#X obj 0 0 *~ 0.3;\n\
                  #X obj 0 0 throw~ a;\n#X obj 0 0 catch~ a;\n#X obj 0 0 dac~;\n\
                  #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 3 0 4 1;\n";
        let sr = tc.replace("throw~ a", "s~ a").replace("catch~ a", "r~ a");
        let ctx = Context::create();
        let a = build_from_text(&ctx, "tc", tc);
        assert!(a.verify().is_ok(), "{:?}", a.verify().err());
        let b = build_from_text(&ctx, "tc", &sr);
        assert_eq!(ir_body(&a), ir_body(&b));
        assert!(!ir_body(&a).contains("srvar"));
    }

    /// `throw~ a` and `s~ a` are DIFFERENT names (`thrwctch_sig_a` vs
    /// `sndrcv_sig_a`): catch~ a hears only the throw, r~ a only the send.
    #[test]
    fn throwcatch_namespace_is_distinct_from_sendrecv() {
        let pd = "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 0.25;\n#X obj 0 0 throw~ a;\n\
                  #X obj 0 0 sig~ -0.75;\n#X obj 0 0 s~ a;\n#X obj 0 0 catch~ a;\n#X obj 0 0 r~ a;\n\
                  #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 4 0 6 0;\n\
                  #X connect 5 0 6 1;\n";
        let ctx = Context::create();
        let m = build_from_text(&ctx, "ns", pd);
        let (l, r) = split_lr(&jit_render(&m, 16), 16);
        assert!(
            l.iter().all(|x| x.to_bits() == 0.25f32.to_bits()),
            "{:?}",
            l
        );
        assert!(
            r.iter().all(|x| x.to_bits() == (-0.75f32).to_bits()),
            "{:?}",
            r
        );
    }

    /// 3 throws into one catch~: hvcc's `r0 + (r1 + r2)` (generated C, evidence
    /// tc3/tc14), NOT the left fold. 1e8 + (-1e8 + 20.5) = 16 in f32, while the
    /// left fold gives 20.5: the IR must produce 16 bit-exactly. 4 throws:
    /// `r0 + ((r1 + r2) + r3)`.
    #[test]
    fn throwcatch_sum_order_is_hvcc_cascade() {
        let h = "#N canvas 0 0 1 1 10;\n";
        let three = format!(
            "{h}#X obj 0 0 sig~ 1e+08;\n#X obj 0 0 throw~ b;\n#X obj 0 0 sig~ -1e+08;\n\
             #X obj 0 0 throw~ b;\n#X obj 0 0 sig~ 20.5;\n#X obj 0 0 throw~ b;\n#X obj 0 0 catch~ b;\n\
             #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n\
             #X connect 6 0 7 0;\n"
        );
        let (a, b, c) = (1e8f32, -1e8f32, 20.5f32);
        assert_ne!((a + (b + c)).to_bits(), ((a + b) + c).to_bits());
        let ctx = Context::create();
        let m = build_from_text(&ctx, "t3", &three);
        let (l, _) = split_lr(&jit_render(&m, 8), 8);
        assert!(
            l.iter().all(|x| x.to_bits() == (a + (b + c)).to_bits()),
            "{:?}",
            l
        );
        let four = three.replace(
            "#X obj 0 0 catch~ b;\n#X obj 0 0 dac~;\n",
            "#X obj 0 0 catch~ b;\n#X obj 0 0 dac~;\n#X obj 0 0 sig~ 3e+07;\n#X obj 0 0 throw~ b;\n",
        ) + "#X connect 8 0 9 0;\n";
        let d = 3e7f32;
        let m = build_from_text(&ctx, "t4", &four);
        let (l, _) = split_lr(&jit_render(&m, 8), 8);
        let want = a + ((b + c) + d);
        assert_ne!(want.to_bits(), (a + (b + (c + d))).to_bits());
        assert!(l.iter().all(|x| x.to_bits() == want.to_bits()), "{:?}", l);
    }

    /// Feedback with 2 throws (tc5 shape without lop~): throw 0 = phasor~ (its
    /// write precedes the catch~'s chain -> CURRENT), throw 1 = catch~ * 0.45
    /// (its own chain -> PREVIOUS sample): y[n] = ph[n] + 0.45 * y[n-1]. JIT
    /// bit-exact over 3 blocks; one var slot (only the delayed throw).
    #[test]
    fn throwcatch_feedback_mixes_current_and_delayed() {
        let pd = "#N canvas 0 0 1 1 10;\n#X obj 0 0 phasor~ 100;\n#X obj 0 0 throw~ a;\n\
                  #X obj 0 0 catch~ a;\n#X obj 0 0 dac~;\n#X obj 0 0 *~ 0.45;\n#X obj 0 0 throw~ a;\n\
                  #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 2 0 4 0;\n#X connect 4 0 5 0;\n";
        let bs = 40;
        let n = 3 * bs;
        let ph = hvcc_phasor_ref(100.0, n);
        let ctx = Context::create();
        let m = build_from_text(&ctx, "fb", pd);
        assert!(m.verify().is_ok(), "{:?}", m.verify().err());
        let ir = m.print_to_string().to_string();
        assert_eq!(ir.matches("%srvar0 = alloca float").count(), 1, "{}", ir);
        assert!(!ir.contains("%srvar1 = alloca"), "{}", ir);
        let (l, r) = split_lr(&jit_render_blocks(&m, bs, 3), bs);
        let mut y = 0.0f32;
        for i in 0..n {
            y = ph[i] + y * 0.45f32;
            assert_eq!(l[i].to_bits(), y.to_bits(), "i={}", i);
            assert_eq!(r[i].to_bits(), 0);
        }
    }

    /// throw~/catch~ shapes hvcc rejects or pdlang does not reproduce are hard
    /// errors with NEW messages; s~/r~ refusals (3 sends) are unchanged.
    #[test]
    fn throwcatch_out_of_scope_is_error() {
        let h = "#N canvas 0 0 1 1 10;\n";
        let e = lower_err(&format!(
            "{h}#X obj 0 0 osc~ 220;\n#X obj 0 0 throw~ a;\n#X obj 0 0 catch~ a;\n#X obj 0 0 dac~;\n\
             #X obj 0 0 osc~ 3;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 4 0 2 0;\n"
        ));
        assert!(
            e.contains("catch~ (node 2) has an incoming edge (from node 4)"),
            "{}",
            e
        );
        let e = lower_err(&format!(
            "{h}#X obj 0 0 osc~ 220;\n#X obj 0 0 throw~ a;\n#X obj 0 0 catch~ b;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n"
        ));
        assert!(
            e.contains("catch~ (node 2) `b` has no connected throw~"),
            "{}",
            e
        );
        let e = lower_err(&format!(
            "{h}#X obj 0 0 osc~ 440;\n#X obj 0 0 s~ m;\n#X obj 0 0 s~ m;\n#X obj 0 0 s~ m;\n\
             #X obj 0 0 r~ m;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n\
             #X connect 0 0 3 0;\n#X connect 4 0 5 0;\n"
        ));
        assert!(
            e.contains("r~ (node 4) `m` has 3 connected s~: only 1 or 2"),
            "{}",
            e
        );
        let e = lower_err(&format!(
            "{h}#X obj 0 0 r~ none;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n"
        ));
        assert!(
            e.contains("r~ (node 0) `none` has no connected s~"),
            "{}",
            e
        );
    }

    /// samphold~ = hvcc `__del1~f` + `__lt~f` + `__samphold~f` (HV_SIMD_NONE):
    /// d = c[n-1] (c[-1] = 0); if c[n] < d { s = x[n] }; out = s (s starts 0).
    /// x = phasor~ 230 * 3 (so it varies), c = phasor~ 1700 (wraps often). JIT
    /// bit-exact over 3 blocks; two zeroed cells, one `fcmp olt`, no fma.
    #[test]
    fn samphold_jit_bit_exact_vs_hvcc_kernel() {
        let pd = "#N canvas 0 0 1 1 10;\n#X obj 0 0 phasor~ 230;\n#X obj 0 0 *~ 3;\n\
                  #X obj 0 0 phasor~ 1700;\n#X obj 0 0 samphold~;\n#X obj 0 0 dac~;\n\
                  #X connect 0 0 1 0;\n#X connect 1 0 3 0;\n#X connect 2 0 3 1;\n#X connect 3 0 4 0;\n";
        let bs = 37;
        let n = 3 * bs;
        let x: Vec<f32> = hvcc_phasor_ref(230.0, n)
            .iter()
            .map(|v| v * 3.0f32)
            .collect();
        let c = hvcc_phasor_ref(1700.0, n);
        let ctx = Context::create();
        let m = build_from_text(&ctx, "sh", pd);
        assert!(m.verify().is_ok(), "{:?}", m.verify().err());
        let ir = m.print_to_string().to_string();
        assert!(ir.contains("%samphold0_x1 = alloca float"), "{}", ir);
        assert!(ir.contains("%samphold0_s = alloca float"), "{}", ir);
        assert_eq!(ir.matches("fcmp olt").count(), 1, "{}", ir);
        assert!(!ir.contains("call float @llvm.fma"), "{}", ir);
        let (l, _) = split_lr(&jit_render_blocks(&m, bs, 3), bs);
        let (mut d, mut s) = (0.0f32, 0.0f32);
        let mut held = 0;
        for i in 0..n {
            let lt = c[i] < d;
            d = c[i];
            if lt {
                s = x[i];
                held += 1;
            }
            assert_eq!(l[i].to_bits(), s.to_bits(), "i={}", i);
        }
        assert!(held > 2, "the control must wrap several times");
    }

    /// samphold~ shapes outside the proven scope are hard errors (new messages).
    #[test]
    fn samphold_out_of_scope_is_error() {
        let h = "#N canvas 0 0 1 1 10;\n";
        let e = lower_err(&format!(
            "{h}#X obj 0 0 osc~ 1234;\n#X obj 0 0 samphold~;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
        ));
        assert!(
            e.contains("samphold~ (node 1) inlet 1 is unconnected"),
            "{}",
            e
        );
        let e = lower_err(&format!(
            "{h}#X obj 0 0 osc~ 1234;\n#X obj 0 0 phasor~ 9;\n#X obj 0 0 samphold~ 1;\n\
             #X obj 0 0 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n"
        ));
        assert!(
            e.contains("samphold~ (node 2) has creation arguments"),
            "{}",
            e
        );
        let e = lower_err(&format!(
            "{h}#X obj 0 0 osc~ 1234;\n#X obj 0 0 phasor~ 9;\n#X obj 0 0 samphold~;\n\
             #X obj 0 0 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 1 0 2 2;\n\
             #X connect 2 0 3 0;\n"
        ));
        assert!(
            e.contains("samphold~ (node 2) inlet 2 is connected"),
            "{}",
            e
        );
    }

    /// mtof~ / dbtopow~ / dbtorms~ = hvcc's libs/pd bodies over `*~ k`, `-~ k`,
    /// `exp~` (= `expf`), constants as C float literals: JIT bit-exact vs the
    /// same f32 op chain in Rust (`f32::exp` = libm `expf`, like the JIT's
    /// `llvm.exp.f32`); no fma, one `llvm.exp.f32` per object.
    // The constants are hvcc's C float literals verbatim (rounded once to f32).
    #[allow(clippy::excessive_precision)]
    #[test]
    fn mtof_family_jit_bit_exact() {
        for (obj, x) in [
            ("mtof~", 69.37f32),
            ("mtof~", 12.25),
            ("dbtopow~", 77.75),
            ("dbtorms~", 93.5),
            ("dbtorms~", 101.125),
        ] {
            let pd = format!(
                "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ {x};\n#X obj 0 0 {obj};\n#X obj 0 0 dac~;\n\
                 #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
            );
            let want = match obj {
                "mtof~" => (x * 0.057762265046662f32).exp() * 8.175798915643707f32,
                "dbtopow~" => ((x - 100.0f32) * 0.230258509299405f32).exp(),
                _ => ((x - 100.0f32) * 0.115129254649702f32).exp(),
            };
            let ctx = Context::create();
            let m = build_from_text(&ctx, "mt", &pd);
            assert!(m.verify().is_ok(), "{:?}", m.verify().err());
            let ir = m.print_to_string().to_string();
            assert_eq!(ir.matches("call float @llvm.exp.f32").count(), 1, "{}", ir);
            assert!(!ir.contains("call float @llvm.fma"), "{}", ir);
            let (l, _) = split_lr(&jit_render(&m, 8), 8);
            assert!(
                l.iter().all(|v| v.to_bits() == want.to_bits()),
                "{} {:?} {}",
                obj,
                l,
                want
            );
        }
    }

    /// Cycle 41 (B33): hvcc's `__log2~f` = `1.442695040888963f * logf(x)` is ONE
    /// `nobuiltin` call to the external libm `logf` (not `llvm.log*`, not
    /// `log2f`) then ONE `fmul` by the binary32 0x3FB8AA3B; no fast-math flag.
    /// ftom~ has 0 fma, powtodb~ / rmstodb~ 1 each (hvcc's fused `*~ k -> +~ 100`).
    #[test]
    fn log2_family_ir_shape() {
        assert_eq!(
            "1.442695040888963".parse::<f32>().unwrap().to_bits(),
            0x3FB8_AA3B
        );
        assert_eq!(LOG2_K.to_bits(), 0x3FB8_AA3B);
        for (obj, nfma) in [("ftom~", 0), ("powtodb~", 1), ("rmstodb~", 1)] {
            let pd = format!(
                "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 3;\n#X obj 0 0 {obj};\n#X obj 0 0 dac~;\n\
                 #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
            );
            let ctx = Context::create();
            let m = build_from_text(&ctx, "l2", &pd);
            assert!(m.verify().is_ok(), "{:?}", m.verify().err());
            let ir = m.print_to_string().to_string();
            assert!(ir.contains("declare float @logf(float)"), "{}", ir);
            assert_eq!(ir.matches("= call float @logf(float ").count(), 1, "{}", ir);
            let call = ir
                .lines()
                .find(|l| l.contains("= call float @logf("))
                .unwrap();
            let attr = call.rsplit(' ').next().unwrap();
            assert!(attr.starts_with('#'), "{}", call);
            assert!(
                ir.contains(&format!("attributes {attr} = {{ nobuiltin }}")),
                "{}",
                ir
            );
            let lv = call.split('=').next().unwrap().trim();
            assert!(
                ir.contains(&format!("= fmul float f0x3FB8AA3B, {lv}\n")),
                "{}",
                ir
            );
            assert!(!ir.contains("@llvm.log"), "{}", ir);
            assert!(!ir.contains("log2f"), "{}", ir);
            assert_eq!(
                ir.matches("call float @llvm.fma.f32(").count(),
                nfma + 2, // osc~'s own two fmas
                "{}",
                ir
            );
            assert!(
                !ir.lines().any(|l| l.contains(" fmul ")
                    && (l.contains(" fast ") || l.contains(" afn ") || l.contains(" contract "))),
                "{}",
                ir
            );
        }
    }

    /// ftom~ / powtodb~ / rmstodb~ JIT values are bit-exact vs the same f32 op
    /// chain in Rust over libm `logf` (`f32::ln`, black-boxed so rustc cannot
    /// fold it), incl. inputs <= 0 (ftom~ -inf; powtodb~ / rmstodb~ 0) and +inf.
    #[allow(clippy::excessive_precision)]
    #[test]
    fn log2_family_jit_bit_exact() {
        let log2 = |v: f32| LOG2_K * std::hint::black_box(v).ln();
        for obj in ["ftom~", "powtodb~", "rmstodb~"] {
            for x in [440.0f32, 1.0, 0.03125, 1e-3, 0.0, -2.5, 1e-40, 3e38] {
                let pd = format!(
                    "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ {x:e};\n#X obj 0 0 {obj};\n\
                     #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
                );
                let m0 = x.max(0.0);
                let want = match obj {
                    "ftom~" => log2(m0 * 0.122312205855086f32) * 12.0f32,
                    "powtodb~" => log2(m0).mul_add(3.010299956639812f32, 100.0).max(0.0),
                    _ => log2(m0).mul_add(6.020599913279624f32, 100.0).max(0.0),
                };
                let ctx = Context::create();
                let m = build_from_text(&ctx, "l2j", &pd);
                assert!(m.verify().is_ok(), "{:?}", m.verify().err());
                let (l, _) = split_lr(&jit_render(&m, 8), 8);
                assert!(
                    l.iter().all(|v| v.to_bits() == want.to_bits()),
                    "{} x={} {:?} want {}",
                    obj,
                    x,
                    l,
                    want
                );
            }
        }
    }

    /// Cycle 41: the ftom~ / powtodb~ / rmstodb~ shapes pdlang still refuses
    /// (`log2_family_checks`: a creation arg, an inlet-1 edge, no inlet-0
    /// signal); a mtof~ creation arg or a second inlet edge too.
    #[test]
    fn mtof_family_out_of_scope_is_error() {
        let h = "#N canvas 0 0 1 1 10;\n";
        for obj in ["ftom~", "powtodb~", "rmstodb~"] {
            let e = lower_err(&format!(
                "{h}#X obj 0 0 sig~ 440;\n#X obj 0 0 {obj} 3;\n#X obj 0 0 dac~;\n\
                 #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
            ));
            assert!(
                e.contains(&format!(
                    "{obj} (node 1) has 1 creation argument(s): hvcc's libs/pd/{obj}.pd reads no"
                )),
                "{}",
                e
            );
            let e = lower_err(&format!(
                "{h}#X obj 0 0 sig~ 440;\n#X obj 0 0 {obj};\n#X obj 0 0 dac~;\n\
                 #X connect 0 0 1 0;\n#X connect 0 0 1 1;\n#X connect 1 0 2 0;\n"
            ));
            assert!(
                e.contains(&format!(
                    "{obj} (node 1) inlet 1 is connected (from node 0): hvcc's"
                )),
                "{}",
                e
            );
            let e = lower_err(&format!(
                "{h}#X obj 0 0 {obj};\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n"
            ));
            assert!(
                e.contains(&format!("{obj} (node 0) has no signal into inlet 0")),
                "{}",
                e
            );
        }
        let e = lower_err(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 60;\n#X obj 0 0 mtof~ 3;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        );
        assert!(e.contains("mtof~ (node 1) has creation arguments"), "{}", e);
        let e = lower_err(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 60;\n#X obj 0 0 dbtopow~;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 0 0 1 1;\n#X connect 1 0 2 0;\n",
        );
        assert!(
            e.contains("dbtopow~ (node 1) inlet 1 is connected"),
            "{}",
            e
        );
    }

    /// Cycle 39 (task 39.1): hvcc's test-print.pd (no dac~): the ctx module
    /// imports `pdlang_host_print`, calls it 8 times from `pdlang_init` with the
    /// ctx pointer and ts 0, renders silence; the render ABI passes NULL. A
    /// patch without `print` has no import, and a dac~-less patch without
    /// `print` keeps the historical error.
    #[test]
    fn print_host_import_only_with_print() {
        let pd = "#N canvas 231 101 279 228 10;\n#X obj 33 124 t;\n#X obj 61 124 t b b;\n\
            #X obj 33 32 loadbang;\n#X obj 182 179 print B;\n#X obj 33 178 print A;\n\
            #X obj 106 125 t a a;\n#X msg 155 93 0.5;\n#X obj 155 124 t f f;\n\
            #X msg 76 94 symbol dog;\n#X obj 33 54 t b b b b;\n#X connect 0 0 4 0;\n\
            #X connect 0 1 3 0;\n#X connect 1 0 4 0;\n#X connect 1 1 3 0;\n#X connect 2 0 9 0;\n\
            #X connect 5 0 4 0;\n#X connect 5 1 3 0;\n#X connect 6 0 7 0;\n#X connect 7 0 4 0;\n\
            #X connect 7 1 3 0;\n#X connect 8 0 5 0;\n#X connect 9 0 0 0;\n#X connect 9 1 1 0;\n\
            #X connect 9 2 8 0;\n#X connect 9 3 6 0;\n";
        let patch = pdparse::parse_patch(pd).unwrap();
        let ctx = Context::create();
        let c = build_ctx_module_from_graph_seeded(&ctx, "c", &patch, None).expect("ctx lowers");
        assert!(c.verify().is_ok());
        let ir = c.print_to_string().to_string();
        assert!(ir.contains("declare void @pdlang_host_print(ptr, ptr, i32, ptr, i32)"));
        assert_eq!(
            ir.matches("call void @pdlang_host_print(ptr %ctx, ")
                .count(),
            8,
            "{}",
            ir
        );
        assert_eq!(ir.matches(", i32 0, ptr @pdlang_print_atoms").count(), 8);
        let r = build_module_from_graph(&ctx, "r", &patch).expect("render lowers");
        assert!(r.verify().is_ok());
        let ir = r.print_to_string().to_string();
        assert_eq!(
            ir.matches("call void @pdlang_host_print(ptr null, ")
                .count(),
            8
        );
        // no print -> no import (test-osc.pd through the graph walk and a control patch)
        let osc = build_from_text(&ctx, "o", TEST_OSC_PD)
            .print_to_string()
            .to_string();
        assert!(!osc.contains("pdlang_host_print"));
        let line = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 1 20;\n\
            #X obj 0 0 line~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
            #X connect 2 0 3 0;\n";
        let lp = pdparse::parse_patch(line).unwrap();
        let li = build_ctx_module_from_graph_seeded(&ctx, "l", &lp, None)
            .unwrap()
            .print_to_string()
            .to_string();
        assert!(!li.contains("pdlang_host_print") && !li.contains("pdlang_print_"));
        // dac~-less, print-less: the historical error, not a control error
        let nodac =
            pdparse::parse_patch(&line.replace("#X obj 0 0 dac~;\n", "#X obj 0 0 f;\n")).unwrap();
        let e = build_module_from_graph(&ctx, "n", &nodac).unwrap_err();
        assert_eq!(e, "patch has no dac~ node");
    }
}

/// Cycle 45: the timed event table is delivered by `pdlang_process` (JIT, ctx ABI).
#[cfg(test)]
mod timed_delivery_tests {
    use super::*;
    use std::cell::RefCell;

    #[repr(C)]
    struct Atom {
        ty: u32,
        f: f32,
        s: *const std::os::raw::c_char,
    }

    thread_local! {
        static SEEN: RefCell<Vec<(u32, String, String)>> = const { RefCell::new(Vec::new()) };
    }

    extern "C" fn hook(
        _c: *mut u8,
        label: *const std::os::raw::c_char,
        ts: u32,
        a: *const Atom,
        n: i32,
    ) {
        let l = unsafe { std::ffi::CStr::from_ptr(label) }
            .to_string_lossy()
            .into_owned();
        let atoms = unsafe { std::slice::from_raw_parts(a, n as usize) };
        let t: Vec<String> = atoms
            .iter()
            .map(|x| match x.ty {
                0 => "bang".to_string(),
                1 => format!("{}", x.f),
                _ => unsafe { std::ffi::CStr::from_ptr(x.s) }
                    .to_string_lossy()
                    .into_owned(),
            })
            .collect();
        SEEN.with(|s| s.borrow_mut().push((ts, l, t.join(" "))));
    }

    /// Run the ctx module: init at `sr`, process `total` samples in `parts` chunks;
    /// return every print the module called.
    fn run(pd: &str, sr: f64, total: usize, parts: &[usize]) -> Vec<(u32, String, String)> {
        use inkwell::targets::{InitializationConfig, Target};
        use inkwell::OptimizationLevel;
        Target::initialize_native(&InitializationConfig::default()).expect("native target");
        let ctx = Context::create();
        let patch = pdparse::parse_patch(pd).unwrap();
        let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch, None).expect("lowers");
        m.verify().expect("verifies");
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit");
        let f = m
            .get_function("pdlang_host_print")
            .expect("imports the print hook");
        ee.add_global_mapping(&f, hook as *const () as usize);
        type SizeFn = unsafe extern "C" fn() -> i32;
        type InitFn = unsafe extern "C" fn(*mut u8, f64);
        type ProcFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);
        let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
        let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
        let proc_ = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.unwrap();
        let sz = unsafe { size.call() } as usize;
        let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16];
        let cp = ctxbuf.as_mut_ptr() as *mut u8;
        let mut out = vec![0f32; 2 * parts.iter().max().unwrap()];
        SEEN.with(|s| s.borrow_mut().clear());
        unsafe { init.call(cp, sr) };
        assert!(
            SEEN.with(|s| s.borrow().is_empty()),
            "nothing is printed from pdlang_init"
        );
        let (mut pos, mut k) = (0usize, 0usize);
        while pos < total {
            let c = parts[k % parts.len()].min(total - pos);
            k += 1;
            unsafe { proc_.call(cp, out.as_mut_ptr(), c as i32) };
            pos += c;
        }
        SEEN.with(|s| s.borrow().clone())
    }

    fn up(name: &str) -> String {
        std::fs::read_to_string(format!(
            "/work/crew/workspace/owl-hvcc-migration/upstream/hvcc/tests/pd/control/{}",
            name
        ))
        .unwrap()
    }

    fn r(ts: u32, l: &str, a: &str) -> (u32, String, String) {
        (ts, l.to_string(), a.to_string())
    }

    /// Cycle 52: a `list store` `send` prints at the first sample of the NEXT host block,
    /// stamped with the start of the block it was sent in (hvcc's input queue): so, unlike every
    /// other timed event, the trace depends on the host's block partition, as hvcc's does.
    #[test]
    fn deferred_list_store_send_delivery() {
        let pd = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../harness/evidence/hostrecv-cycle52/probes/p52c_list_store_send_next_block.pd"
        ))
        .unwrap();
        // 1024-sample blocks (hvcc's test main): the p52c golden.
        let b1024 = vec![
            r(0, "P", "9"),
            r(0, "F", "7 8"),
            r(1440, "P", "after"),
            r(1024, "F", "5 8"),
        ];
        assert_eq!(run(&pd, 48000.0, 3 * 1024, &[1024]), b1024);
        // The second send (at 1440) is delivered only by a third block.
        assert_eq!(run(&pd, 48000.0, 2 * 1024, &[1024]), b1024[..3].to_vec());
        // One block: the first send is never delivered.
        assert_eq!(run(&pd, 48000.0, 1024, &[1024]), b1024[..1].to_vec());
        // 1000-sample blocks: stamped 0 and 1000 (the start of the block holding 1440).
        assert_eq!(
            run(&pd, 48000.0, 3000, &[1000]),
            vec![
                r(0, "P", "9"),
                r(0, "F", "7 8"),
                r(1440, "P", "after"),
                r(1000, "F", "5 8"),
            ]
        );
        // Irregular blocks 7, 1500, ...: the first send (in block [0, 7)) is delivered at 7.
        let v = run(&pd, 48000.0, 4000, &[7, 1500]);
        assert_eq!(v[1], r(0, "F", "7 8"));
        assert_eq!(v[3], r(7, "F", "5 8"), "1440 falls in the block [7, 1507)");
    }

    /// Cycle 53: test-inlet and test-threshold through the ctx ABI, at 48 kHz in 1024-sample
    /// blocks AND in irregular blocks (the signal -> control path is block-partition independent:
    /// every event is per sample under HV_SIMD_NONE), and test-threshold at 44.1 kHz (the dead
    /// time is `(int)(100 * sr / 1000)` = 4410 samples there).
    #[test]
    fn sigctl_targets_delivery() {
        let inlet = vec![
            r(0, "right", "test"),
            r(241, "left", "0.5"),
            r(480, "right", "test2"),
            r(721, "left", "0.5"),
        ];
        let thr48 = vec![
            r(4800, "rest", "bang"),
            r(24000, "trigger", "bang"),
            r(28800, "rest", "bang"),
            r(48000, "trigger", "bang"),
            r(120000, "rest", "bang"),
        ];
        for parts in [&[1024usize][..], &[7, 1500, 64][..]] {
            assert_eq!(run(&up("test-inlet.pd"), 48000.0, 1024, parts), inlet);
            assert_eq!(
                run(&up("test-threshold.pd"), 48000.0, 120 * 1024, parts),
                thr48
            );
        }
        assert_eq!(
            run(&up("test-threshold.pd"), 44100.0, 120 * 1024, &[1024]),
            vec![
                r(4410, "rest", "bang"),
                r(22050, "trigger", "bang"),
                r(26460, "rest", "bang"),
                r(44100, "trigger", "bang"),
                r(110250, "rest", "bang"),
            ]
        );
    }

    /// Cycle 56 (w1-cyclone): three `snapshot~`s banged in ONE instant read the cyclone ops'
    /// HV_SIMD_NONE values (`bitand~` -7.3 & 11 = 9, `lessthan~` 2.5 < 2.3 = 0, `bitnot~` ~(-7) =
    /// 6) and print one sample later in hvcc's signal-function order (A, B, C: the order of their
    /// leaf prints); block-partition and sample-rate independent.
    #[test]
    fn cyclone_ops_three_snapshots_one_instant() {
        let pd = "#N canvas 0 0 400 400 12;\n#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n\
                  #X obj 0 0 sig~ -7.3;\n#X obj 0 0 sig~ 11;\n#X obj 0 0 cyclone/bitand~;\n\
                  #X obj 0 0 snapshot~;\n#X obj 0 0 print A;\n#X obj 0 0 sig~ 2.5;\n\
                  #X obj 0 0 sig~ 2.3;\n#X obj 0 0 cyclone/lessthan~;\n#X obj 0 0 snapshot~;\n\
                  #X obj 0 0 print B;\n#X obj 0 0 cyclone/bitnot~;\n#X obj 0 0 snapshot~;\n\
                  #X obj 0 0 print C;\n#X connect 0 0 1 0;\n#X connect 1 0 5 0;\n\
                  #X connect 1 1 10 0;\n#X connect 1 1 13 0;\n#X connect 2 0 4 0;\n\
                  #X connect 3 0 4 1;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n\
                  #X connect 7 0 9 0;\n#X connect 8 0 9 1;\n#X connect 9 0 10 0;\n\
                  #X connect 10 0 11 0;\n#X connect 2 0 12 0;\n#X connect 12 0 13 0;\n\
                  #X connect 13 0 14 0;\n";
        let want = vec![r(1, "A", "9"), r(1, "B", "0"), r(1, "C", "6")];
        assert_eq!(run(pd, 48000.0, 1024, &[1024]), want);
        assert_eq!(run(pd, 48000.0, 1024, &[1, 7, 64]), want);
        assert_eq!(run(pd, 44100.0, 1024, &[1024]), want);
    }

    /// Cycle 57 (w1-cyclone2): six `snapshot~`s banged in ONE instant read the cyclone
    /// transcendental ops' libm values (= hvcc's HV_SIMD_NONE: sinf(1), atanhf(1) = inf ->
    /// __bitsafe~f 0, atan2f(-0, -0) = -pi, cartopol~ (-3, 4) = (5, atan2f(4, -3)), poltocar~
    /// (-2, 0.5) y = -2 * sinf(0.5)) and print one sample later in leaf order (A..F).
    #[test]
    fn cyclone_trig_six_snapshots_one_instant() {
        let pd = "#N canvas 0 0 400 400 12;\n#X obj 0 0 loadbang;\n#X obj 0 0 sig~ 1;\n\
                  #X obj 0 0 cyclone/sinx~;\n#X obj 0 0 snapshot~;\n#X obj 0 0 print A;\n\
                  #X obj 0 0 atanh~;\n#X obj 0 0 snapshot~;\n#X obj 0 0 print B;\n\
                  #X obj 0 0 sig~ 0;\n#X obj 0 0 *~ -1;\n#X obj 0 0 cyclone/atan2~;\n\
                  #X obj 0 0 snapshot~;\n#X obj 0 0 print C;\n#X obj 0 0 sig~ -3;\n\
                  #X obj 0 0 sig~ 4;\n#X obj 0 0 cyclone/cartopol~;\n#X obj 0 0 snapshot~;\n\
                  #X obj 0 0 print D;\n#X obj 0 0 snapshot~;\n#X obj 0 0 print E;\n\
                  #X obj 0 0 sig~ -2;\n#X obj 0 0 sig~ 0.5;\n#X obj 0 0 cyclone/poltocar~;\n\
                  #X obj 0 0 snapshot~;\n#X obj 0 0 print F;\n\
                  #X connect 0 0 3 0;\n#X connect 0 0 6 0;\n#X connect 0 0 11 0;\n\
                  #X connect 0 0 16 0;\n#X connect 0 0 18 0;\n#X connect 0 0 23 0;\n\
                  #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
                  #X connect 1 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n\
                  #X connect 8 0 9 0;\n#X connect 9 0 10 0;\n#X connect 9 0 10 1;\n\
                  #X connect 10 0 11 0;\n#X connect 11 0 12 0;\n#X connect 13 0 15 0;\n\
                  #X connect 14 0 15 1;\n#X connect 15 0 16 0;\n#X connect 16 0 17 0;\n\
                  #X connect 15 1 18 0;\n#X connect 18 0 19 0;\n#X connect 20 0 22 0;\n\
                  #X connect 21 0 22 1;\n#X connect 22 1 23 0;\n#X connect 23 0 24 0;\n";
        let want = vec![
            r(1, "A", "0.84147096"),
            r(1, "B", "0"),
            r(1, "C", "-3.1415927"),
            r(1, "D", "5"),
            r(1, "E", "2.2142975"),
            r(1, "F", "-0.9588511"),
        ];
        assert_eq!(run(pd, 48000.0, 1024, &[1024]), want);
        assert_eq!(run(pd, 44100.0, 1024, &[1, 7, 64]), want);
    }

    /// Cycle 53: snapshot~ of phasor~ 375 (out = (n mod 128) / 128 exactly): one read for two
    /// bangs at ts 0, +1 sample, FIFO behind a message queued earlier for the same sample, and
    /// a read at 1023 printed at the next block's first sample (probe p53a).
    #[test]
    fn snapshot_values_and_order() {
        let pd = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../harness/evidence/sigctl-cycle53/probes/p53a_snapshot_phasor_times.pd"
        ))
        .unwrap();
        let want = vec![
            r(1, "P", "0"),
            r(241, "Q", "bang"),
            r(241, "P", "0.875"),
            r(1024, "P", "0.9921875"),
        ];
        assert_eq!(run(&pd, 48000.0, 2048, &[1024]), want);
        assert_eq!(run(&pd, 48000.0, 2048, &[1, 1023, 13]), want);
        // The host's horizon: the 1024 output needs a 1025th sample.
        assert_eq!(run(&pd, 48000.0, 1024, &[1024]), want[..3].to_vec());
    }

    /// Process-time delivery: each event at its OWN timestamp, only once `now`
    /// reaches it; an event past the processed horizon is NOT printed; any host
    /// partition gives the same calls; the JIT equals the Rust reference.
    #[test]
    fn process_time_delivery_and_horizon() {
        let pipe = up("test-pipe.pd");
        assert_eq!(
            run(&pipe, 48000.0, 0, &[1]),
            vec![],
            "no process call, no print"
        );
        assert_eq!(
            run(&pipe, 48000.0, 1024, &[1024]),
            vec![r(0, "print", "100")]
        );
        let full = vec![
            r(0, "print", "100"),
            r(48000, "print", "1 500"),
            r(52800, "print", "-200"),
        ];
        assert_eq!(run(&pipe, 48000.0, 100 * 1024, &[1024]), full);
        assert_eq!(run(&pipe, 48000.0, 100 * 1024, &[1, 7, 64, 480, 13]), full);
        assert_eq!(
            run(&pipe, 48000.0, 48000, &[4096]).len(),
            1,
            "ts 48000 is sample 48000"
        );
        assert_eq!(run(&pipe, 48000.0, 48001, &[4096]).len(), 2);
        let timer = up("test-timer.pd");
        let want = vec![
            r(3312, "print", "69"),
            r(10272, "print", "214"),
            r(16560, "print", "345"),
        ];
        assert_eq!(run(&timer, 48000.0, 20 * 1024, &[1024]), want);
        // 44.1 kHz: every timestamp and timer value from the run-time sr.
        let plan = crate::control::ControlPlan::build(&pdparse::parse_patch(&timer).unwrap())
            .unwrap()
            .unwrap()
            .timed
            .unwrap();
        let reference: Vec<(u32, String, String)> = plan
            .trace_at(44100.0, 20 * 1024)
            .into_iter()
            .map(|(ts, l, v)| {
                let a = match &v[0] {
                    crate::control::TVal::F(f) => format!("{}", f),
                    _ => unreachable!(),
                };
                (ts, l, a)
            })
            .collect();
        assert_eq!(run(&timer, 44100.0, 20 * 1024, &[333]), reference);
        assert_eq!(reference[0].0, crate::control::ms2samples(69.0, 44100.0));
    }

    /// A timed module imports the hook and calls it only from pdlang_process; a
    /// static-schedule print patch still prints from pdlang_init (unchanged).
    #[test]
    fn timed_ir_shape() {
        let ctx = Context::create();
        let patch = pdparse::parse_patch(&up("test-delay.pd")).unwrap();
        let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch, None).unwrap();
        let ir = m.print_to_string().to_string();
        let init = ir.split("define void @pdlang_process").next().unwrap();
        assert!(!init.contains("call void @pdlang_host_print"));
        assert!(ir.contains("tev.check"));
        assert!(!ir.contains("fast"), "no fast-math flags");
        // docs/STATE-ABI.md: test-pipe.pd = now, ev + tev_next, tev_n + 3 + 3 = 10 slots -> 48 bytes.
        let pipe = pdparse::parse_patch(&up("test-pipe.pd")).unwrap();
        let mp = build_ctx_module_from_graph_seeded(&ctx, "p", &pipe, None).unwrap();
        let irp = mp.print_to_string().to_string();
        let sz = irp.split("define i32 @pdlang_ctx_size").nth(1).unwrap();
        assert!(sz.contains("ret i32 48"), "{}", &sz[..sz.len().min(200)]);
    }
}

// ===========================================================================
// Cycle 46 (task 46.1, B19 step 9): the run-time control queue
// (control::QueuePlan; docs/STATE-ABI.md 4r, docs/DESIGN-control-runtime.md
// section 14). One contiguous block of 4-byte words in ctx (an entry alloca in the
// render ABI), internal functions `pdlang_q_run` (the per-sample head dispatch) and
// `pdlang_q_t<k>` (one per dispatch target), all taking the block's base pointer,
// so both ABIs share one body. Emitted ONLY for a patch with a queue plan.
// ===========================================================================

/// Word offsets of the queue block (docs/STATE-ABI.md 4r).
#[derive(Clone, Copy, Debug)]
struct QLayout {
    n: usize,
    p: usize,
    ts: usize,
    sq: usize,
    tg: usize,
    pay: usize,
    ds: usize,
    sl: usize,
    msk: usize,
    cells: usize,
    sr: usize,
    sr64: usize,
    dummy: usize,
    /// Cycle 54: `q_hcnt` (pending host messages), only with host targets (else == words).
    hcnt: usize,
    /// Cycle 64 (B70): the first word of the env~ region (== the pre-cycle-64 word count; empty without
    /// env~): per env~ in plan order `n` (i32), then `window` hanning weights, then `2 * window` buffer.
    env: usize,
    words: usize,
}

/// Cycle 64 (B70): the word offsets (n, hanning, buffer) of env~ `k` in the queue block.
fn env_words(q: &crate::control::QueuePlan, lay: &QLayout, k: usize) -> (usize, usize, usize) {
    let mut w = lay.env;
    for e in &q.envs[..k] {
        w += 1 + 3 * e.window as usize;
    }
    (w, w + 1, w + 1 + q.envs[k].window as usize)
}

const QW_MIN: usize = 0;
const QW_SEQ: usize = 1;

impl QLayout {
    fn of(q: &crate::control::QueuePlan, nmsk: usize) -> QLayout {
        let n = q.capacity as usize;
        let p = q.max_pay as usize;
        let d = q.delays.len();
        let ts = 2;
        let sq = ts + n;
        let tg = sq + n;
        let pay = tg + n;
        let ds = pay + n * p;
        let sl = ds + d;
        let msk = sl + crate::control::HV_DELAY_SLOTS * d;
        let cells = msk + nmsk;
        let sr = cells + q.cells.len();
        let sr64 = sr + 1;
        let dummy = sr64 + 2;
        let hcnt = dummy + 1;
        let words = if q.host_nodes > 0 {
            hcnt + 1
        } else {
            dummy + 1
        };
        let env = words;
        let words = env
            + q.envs
                .iter()
                .map(|e| 1 + 3 * e.window as usize)
                .sum::<usize>();
        QLayout {
            n,
            p,
            ts,
            sq,
            tg,
            pay,
            ds,
            sl,
            msk,
            cells,
            sr,
            sr64,
            dummy,
            hcnt,
            env,
            words,
        }
    }
}

/// The queue at run time: the block, the head-dispatch function, the print ctx.
#[derive(Clone)]
struct QueueRt<'ctx> {
    base: PointerValue<'ctx>,
    run: FunctionValue<'ctx>,
    print_ctx: PointerValue<'ctx>,
    /// Cycle 54: `pdlang_q_send` (only with host targets).
    send: Option<FunctionValue<'ctx>>,
    /// Cycle 58: the parameter descriptor (exported by the ctx ABI only, `pdlang_param_info`).
    params: Vec<crate::control::HostParam>,
    /// Cycle 59 (B67): the word index of the first state cell (QLayout::cells).
    cells_off: usize,
    /// Cycle 59: per queue-driven sig~: (node, word of its f32 value cell).
    sig_words: Vec<(usize, usize)>,
    /// Cycle 59: per queue-driven osc~: (node, phase slot, word of its i32 increment cell).
    inc_words: Vec<(usize, usize, usize)>,
    /// Cycle 67 (w1-fm3): per queue-driven phasor~: (node, phase slot, word of its i32 increment cell).
    phasor_words: Vec<(usize, usize, usize)>,
    /// Cycle 63 (B70): per queue-driven line~: (node, word of its first cell n; then x m t).
    line_words: Vec<(usize, usize)>,
    /// Cycle 63 (B70): per queue-driven bp~: (node, word of its first coefficient cell b0; then a1 a2).
    bp_words: Vec<(usize, usize)>,
    /// Cycle 68 (w1-fm4, Rule D): per queue-driven lop~ / hip~: (filter slot, word of its gain cell; then b).
    lop_words: Vec<(usize, usize)>,
    /// Cycle 69 (w1-fm5): per queue-driven vcf~ q: (filter slot, word of its first cell qv; then invq, amp).
    vcf_words: Vec<(usize, usize)>,
    /// Cycle 68 (w1-fm4, Rule E): per osc~ whose phase the queue sets: (phase slot, word of its bits cell; then flag).
    phase_words: Vec<(usize, usize)>,
    /// Cycle 64 (B70): per env~ (plan order = hvcc's signal order): (node, its `pdlang_env<k>` kernel).
    env_fns: Vec<(usize, FunctionValue<'ctx>)>,
    /// Cycle 67 (w1-fm3, Rule C): per queue-lowered snapshot~ (plan order = hvcc's signal order): (node, its
    /// `pdlang_qsnap<k>` kernel).
    snap_fns: Vec<(usize, FunctionValue<'ctx>)>,
}

/// Every constant ms a `SetMs` statement uses (their samples are computed by init).
fn queue_ms_consts(q: &crate::control::QueuePlan) -> Vec<f32> {
    use crate::control::{QStmt, QV};
    fn walk(b: &[QStmt], out: &mut Vec<f32>) {
        for s in b {
            match s {
                QStmt::SetMs { ms: QV::K(v), .. } => {
                    if !out.iter().any(|x| x.to_bits() == v.to_bits()) {
                        out.push(*v);
                    }
                }
                QStmt::If(_, a, c) => {
                    walk(a, out);
                    walk(c, out);
                }
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    for t in &q.targets {
        walk(&t.body, &mut out);
    }
    out
}

/// Cycle 63 (B70): the per-sample memo key of a queue-driven bp~'s coefficient `j` (0 = b0, 1 = a1,
/// 2 = a2): far above every node index, so it never meets a node's own memo entry.
fn bp_coef_key(node: usize, j: usize) -> usize {
    usize::MAX - (node * 3 + j)
}

/// Cycle 68 (w1-fm4, Rule D): the per-sample cache key of a queue-driven lop~ / hip~'s cell `j` (0 = gain, 1 = b),
/// by its FILTER SLOT (the RPole / HipGain kernels know the slot; hip~'s RPole carries an inner key, not the node).
/// `usize::MAX / 256` is a region no other key uses (hip_inner_key is MAX/2, adc MAX/128, unop MAX/64, ...).
fn lop_coef_key(slot: usize, j: usize) -> usize {
    usize::MAX / 256 - (slot * 2 + j)
}

/// Cycle 69 (w1-fm5): the memo key of the `j`-th inner node of a `vcf~` composite (j < 32). `usize::MAX / 512`
/// downward: a region no other key uses (lop_coef_key is MAX/256, adc MAX/128, unop MAX/64, ...).
fn vcf_inner_key(node: usize, j: usize) -> usize {
    usize::MAX / 512 - (node * 32 + j)
}

/// Cycle 69 (w1-fm5): the memo / per-sample cache key of a vcf~'s k-rate value `j` (see `Signal::VcfCoef`), by its
/// FILTER SLOT. `usize::MAX / 1024` downward, below `vcf_inner_key`'s region.
fn vcf_coef_key(slot: usize, j: usize) -> usize {
    usize::MAX / 1024 - (slot * 4 + j)
}

/// Cycle 69 (w1-fm5): does the run-time queue drive this vcf~'s q (inlet 2)?
fn q_vcf_driven(srp: &SendRecvPlan, node: usize) -> bool {
    srp.ctl
        .as_ref()
        .and_then(|c| c.queue.as_ref())
        .map(|q| q.vcf_cells.iter().any(|(n, _)| *n == node))
        .unwrap_or(false)
}

/// Cycle 68 (w1-fm4, Rule D): does the run-time queue drive this lop~ / hip~'s cutoff?
fn q_lop_driven(srp: &SendRecvPlan, node: usize) -> bool {
    srp.ctl
        .as_ref()
        .and_then(|c| c.queue.as_ref())
        .map(|q| q.lop_cells.iter().any(|(n, _)| *n == node))
        .unwrap_or(false)
}

/// Cycle 68 (w1-fm4, Rule E): does the run-time queue set this osc~'s phase?
fn q_phase_driven(srp: &SendRecvPlan, node: usize) -> bool {
    srp.ctl
        .as_ref()
        .and_then(|c| c.queue.as_ref())
        .map(|q| q.phase_cells.iter().any(|(n, _)| *n == node))
        .unwrap_or(false)
}

/// `base + idx` (i32 words).
fn qw<'ctx>(
    b: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    idx: IntValue<'ctx>,
    nm: &str,
) -> PointerValue<'ctx> {
    let i32t = idx.get_type().get_context().i32_type();
    // SAFETY: every index the queue code forms is inside the W-word block.
    unsafe { b.build_in_bounds_gep(i32t, base, &[idx], nm) }.unwrap()
}

fn qwc<'ctx>(
    b: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    idx: usize,
    nm: &str,
) -> PointerValue<'ctx> {
    let i32t = base.get_type().get_context().i32_type();
    qw(b, base, i32t.const_int(idx as u64, false), nm)
}

/// Init half: allocate the block and set every word (STATE-ABI 4r).
fn build_queue_init<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    st: &StateAlloc<'ctx>,
    sr: FloatValue<'ctx>,
    q: &crate::control::QueuePlan,
    print_ctx: PointerValue<'ctx>,
) -> QueueRt<'ctx> {
    let llctx = sr.get_type().get_context();
    let i32t = llctx.i32_type();
    let i64t = llctx.i64_type();
    let f32t = llctx.f32_type();
    let msk = queue_ms_consts(q);
    let lay = QLayout::of(q, msk.len());
    let base = st.alloc_array(builder, i32t, "q_state", lay.words);
    let st_i = |w: usize, v: IntValue<'ctx>, nm: &str| {
        builder.build_store(qwc(builder, base, w, nm), v).unwrap();
    };
    st_i(QW_MIN, i32t.const_zero(), "q.min");
    st_i(QW_SEQ, i32t.const_int(1, false), "q.seq");
    let m1 = i32t.const_int(u32::MAX as u64, false);
    for k in 0..lay.n {
        st_i(lay.ts + k, i32t.const_zero(), "q.ts");
        st_i(lay.sq + k, i32t.const_zero(), "q.sq");
        st_i(
            lay.tg + k,
            if k == 0 { i32t.const_zero() } else { m1 },
            "q.tg",
        );
    }
    for w in 0..lay.n * lay.p {
        st_i(lay.pay + w, i32t.const_zero(), "q.pay");
    }
    for (d, dl) in q.delays.iter().enumerate() {
        let v = ms2samples_ir(builder, sr, dl.init_ms, &format!("q_d{}", d));
        st_i(lay.ds + d, v, "q.ds");
        for s in 0..crate::control::HV_DELAY_SLOTS {
            st_i(lay.sl + crate::control::HV_DELAY_SLOTS * d + s, m1, "q.sl");
        }
    }
    for (i, ms) in msk.iter().enumerate() {
        let v = ms2samples_ir(builder, sr, *ms, &format!("q_k{}", i));
        st_i(lay.msk + i, v, "q.msk");
    }
    for (c, v) in q.cells.iter().enumerate() {
        // Cycle 63 (B54): a `__random` state cell holds a u32, written by its bits.
        if q.rand_cells.contains(&(c as u32)) {
            st_i(
                lay.cells + c,
                i32t.const_int(v.to_bits() as u64, false),
                "q.rcell",
            );
            continue;
        }
        builder
            .build_store(
                qwc(builder, base, lay.cells + c, "q.cell"),
                f32t.const_float(*v as f64),
            )
            .unwrap();
    }
    let srf = builder.build_float_trunc(sr, f32t, "q.srf").unwrap();
    builder
        .build_store(qwc(builder, base, lay.sr, "q.sr"), srf)
        .unwrap();
    let bits = builder
        .build_bit_cast(sr, i64t, "q.sr64")
        .unwrap()
        .into_int_value();
    let lo = builder.build_int_truncate(bits, i32t, "q.srlo").unwrap();
    let hi = builder
        .build_int_truncate(
            builder
                .build_right_shift(bits, i64t.const_int(32, false), false, "q.srsh")
                .unwrap(),
            i32t,
            "q.srhi",
        )
        .unwrap();
    st_i(lay.sr64, lo, "q.srlo");
    st_i(lay.sr64 + 1, hi, "q.srhi");
    st_i(lay.dummy, i32t.const_zero(), "q.dummy");
    if q.host_nodes > 0 {
        st_i(lay.hcnt, i32t.const_zero(), "q.hcnt");
    }
    // The functions (built with the builder moved, then put back).
    let saved = builder.get_insert_block().expect("init block");
    let run = build_queue_fns(module, builder, q, &lay, &msk);
    let send = if q.host_nodes > 0 {
        Some(build_queue_send(module, builder, q, &lay))
    } else {
        None
    };
    // Cycle 64 (B70): per env~ its init (n = 0, the hanning weights) and its per-sample kernel.
    let mut env_fns = Vec::new();
    let mut env_inits = Vec::new();
    for k in 0..q.envs.len() {
        env_inits.push(build_env_init(module, builder, q, &lay, k));
        env_fns.push(build_env_kernel(module, builder, q, &lay, k));
    }
    let snap_fns: Vec<(usize, FunctionValue<'ctx>)> = (0..q.snaps.len())
        .map(|k| {
            (
                q.snaps[k].node,
                build_snap_kernel(module, builder, q, &lay, k),
            )
        })
        .collect();
    builder.position_at_end(saved);
    for f in &env_inits {
        builder.build_call(*f, &[base.into()], "").unwrap();
    }
    QueueRt {
        base,
        run,
        print_ctx,
        send,
        params: q.params.clone(),
        cells_off: lay.cells,
        sig_words: Vec::new(),
        inc_words: Vec::new(),
        phasor_words: Vec::new(),
        line_words: Vec::new(),
        bp_words: Vec::new(),
        lop_words: Vec::new(),
        vcf_words: Vec::new(),
        phase_words: Vec::new(),
        env_fns: q
            .envs
            .iter()
            .zip(env_fns)
            .map(|(e, f)| (e.node, f))
            .collect(),
        snap_fns,
    }
}

/// Cycle 64 (B70): `pdlang_env_init<k>(base)`: sEnv_init HV_SIMD_NONE (quotes fire2-cycle64 [E5]): n = 0;
/// w_i = 0.5f * (1.0f - cosf((float)(2.0 * M_PI * i) / (float)(window - 1))) summed in float in index order,
/// then w_i /= sum. `cosf` is the target libm's (nobuiltin, D-OP1), so each target matches its own oracle.
fn build_env_init<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    q: &crate::control::QueuePlan,
    lay: &QLayout,
    k: usize,
) -> FunctionValue<'ctx> {
    let llctx = module.get_context();
    let i32t = llctx.i32_type();
    let f32t = llctx.f32_type();
    let f64t = llctx.f64_type();
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let e = &q.envs[k];
    let (nw, hw, _) = env_words(q, lay, k);
    let f = module.add_function(
        &format!("pdlang_env_init{}", k),
        llctx.void_type().fn_type(&[ptrt.into()], false),
        Some(Linkage::Internal),
    );
    let base = f.get_nth_param(0).unwrap().into_pointer_value();
    let entry = llctx.append_basic_block(f, "entry");
    let l1 = llctx.append_basic_block(f, "w.loop");
    let l1b = llctx.append_basic_block(f, "w.body");
    let l2 = llctx.append_basic_block(f, "n.loop");
    let l2b = llctx.append_basic_block(f, "n.body");
    let done = llctx.append_basic_block(f, "done");
    builder.position_at_end(entry);
    builder
        .build_store(qwc(builder, base, nw, "env.np"), i32t.const_zero())
        .unwrap();
    let ip = builder.build_alloca(i32t, "i").unwrap();
    let sp = builder.build_alloca(f32t, "sum").unwrap();
    builder.build_store(ip, i32t.const_zero()).unwrap();
    builder.build_store(sp, f32t.const_float(0.0)).unwrap();
    let wn = i32t.const_int(e.window as u64, false);
    builder.build_unconditional_branch(l1).unwrap();
    builder.position_at_end(l1);
    let i = builder
        .build_load(i32t, ip, "i.v")
        .unwrap()
        .into_int_value();
    let lt = builder
        .build_int_compare(IntPredicate::ULT, i, wn, "lt")
        .unwrap();
    builder.build_conditional_branch(lt, l1b, l2).unwrap();
    builder.position_at_end(l1b);
    let id = builder.build_signed_int_to_float(i, f64t, "id").unwrap();
    let two_pi = 2.0 * std::f64::consts::PI;
    let a64 = builder
        .build_float_mul(f64t.const_float(two_pi), id, "a64")
        .unwrap();
    let a32 = builder.build_float_trunc(a64, f32t, "a32").unwrap();
    let den = f32t.const_float(((e.window as i64 - 1) as f32) as f64);
    let arg = builder.build_float_div(a32, den, "arg").unwrap();
    let c = libm_call_f32(module, builder, f32t, "cosf", &[arg]);
    let omc = builder
        .build_float_sub(f32t.const_float(1.0), c, "omc")
        .unwrap();
    let w = builder
        .build_float_mul(f32t.const_float(0.5), omc, "w")
        .unwrap();
    let hidx = builder
        .build_int_add(i32t.const_int(hw as u64, false), i, "hidx")
        .unwrap();
    builder
        .build_store(qw(builder, base, hidx, "hp"), w)
        .unwrap();
    let s = builder
        .build_load(f32t, sp, "s")
        .unwrap()
        .into_float_value();
    let s1 = builder.build_float_add(s, w, "s1").unwrap();
    builder.build_store(sp, s1).unwrap();
    let i1 = builder
        .build_int_add(i, i32t.const_int(1, false), "i1")
        .unwrap();
    builder.build_store(ip, i1).unwrap();
    builder.build_unconditional_branch(l1).unwrap();
    // normalise: w_i /= sum
    builder.position_at_end(l2);
    builder.build_store(ip, i32t.const_zero()).unwrap();
    let l2c = llctx.append_basic_block(f, "n.check");
    builder.build_unconditional_branch(l2c).unwrap();
    builder.position_at_end(l2c);
    let i = builder
        .build_load(i32t, ip, "j.v")
        .unwrap()
        .into_int_value();
    let lt = builder
        .build_int_compare(IntPredicate::ULT, i, wn, "lt2")
        .unwrap();
    builder.build_conditional_branch(lt, l2b, done).unwrap();
    builder.position_at_end(l2b);
    let hidx = builder
        .build_int_add(i32t.const_int(hw as u64, false), i, "hidx2")
        .unwrap();
    let hp = qw(builder, base, hidx, "hp2");
    let hv = builder
        .build_load(f32t, hp, "hv")
        .unwrap()
        .into_float_value();
    let s = builder
        .build_load(f32t, sp, "s2")
        .unwrap()
        .into_float_value();
    let nv = builder.build_float_div(hv, s, "nv").unwrap();
    builder.build_store(hp, nv).unwrap();
    let i1 = builder
        .build_int_add(i, i32t.const_int(1, false), "j1")
        .unwrap();
    builder.build_store(ip, i1).unwrap();
    builder.build_unconditional_branch(l2c).unwrap();
    builder.position_at_end(done);
    builder.build_return(None).unwrap();
    f
}

/// Cycle 67 (w1-fm3, Rule C): `pdlang_qsnap<k>(base, x, ts)`: __hv_sample_f HV_SIMD_NONE (quotes fm3-cycle67 [S2]): if
/// the snapshot~'s armed cell is set, clear it and queue ONE float `x` (this sample's input) for its target at `ts`
/// (= this sample + 1) with the next insertion number (equal-ts FIFO, [M1]) -- the same queue insertion as the env~
/// kernel and `pdlang_q_send`. A snapshot~ holds at most one pending message (its capacity is reserved).
fn build_snap_kernel<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    q: &crate::control::QueuePlan,
    lay: &QLayout,
    k: usize,
) -> FunctionValue<'ctx> {
    let llctx = module.get_context();
    let i32t = llctx.i32_type();
    let f32t = llctx.f32_type();
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let s = &q.snaps[k];
    let f = module.add_function(
        &format!("pdlang_qsnap{}", k),
        llctx
            .void_type()
            .fn_type(&[ptrt.into(), f32t.into(), i32t.into()], false),
        Some(Linkage::Internal),
    );
    let base = f.get_nth_param(0).unwrap().into_pointer_value();
    let x = f.get_nth_param(1).unwrap().into_float_value();
    let ts = f.get_nth_param(2).unwrap().into_int_value();
    let entry = llctx.append_basic_block(f, "entry");
    let bsend = llctx.append_basic_block(f, "send");
    let bret = llctx.append_basic_block(f, "ret");
    builder.position_at_end(entry);
    let ap = qwc(builder, base, lay.cells + s.cell as usize, "snap.ap");
    let armed = builder
        .build_load(f32t, ap, "snap.armed")
        .unwrap()
        .into_float_value();
    let is = builder
        .build_float_compare(
            inkwell::FloatPredicate::ONE,
            armed,
            f32t.const_float(0.0),
            "snap.is",
        )
        .unwrap();
    builder.build_conditional_branch(is, bsend, bret).unwrap();
    builder.position_at_end(bret);
    builder.build_return(None).unwrap();
    builder.position_at_end(bsend);
    builder.build_store(ap, f32t.const_float(0.0)).unwrap();
    // queue it: the first free node (one node per snapshot~ is reserved in the capacity)
    let zero = i32t.const_zero();
    let one = i32t.const_int(1, false);
    let kp = builder.build_alloca(i32t, "k").unwrap();
    builder.build_store(kp, zero).unwrap();
    let floop = llctx.append_basic_block(f, "free.loop");
    let fnext = llctx.append_basic_block(f, "free.next");
    let fgot = llctx.append_basic_block(f, "free.got");
    builder.build_unconditional_branch(floop).unwrap();
    builder.position_at_end(floop);
    let kv = builder
        .build_load(i32t, kp, "k.v")
        .unwrap()
        .into_int_value();
    let tgi = builder
        .build_int_add(i32t.const_int(lay.tg as u64, false), kv, "tgi")
        .unwrap();
    let tgv = builder
        .build_load(i32t, qw(builder, base, tgi, "tgp"), "tg")
        .unwrap()
        .into_int_value();
    let free = builder
        .build_int_compare(IntPredicate::SLT, tgv, zero, "free")
        .unwrap();
    builder.build_conditional_branch(free, fgot, fnext).unwrap();
    builder.position_at_end(fnext);
    let k1 = builder.build_int_add(kv, one, "k1").unwrap();
    builder.build_store(kp, k1).unwrap();
    builder.build_unconditional_branch(floop).unwrap();
    builder.position_at_end(fgot);
    let at = |w: usize, nm: &str| {
        builder
            .build_int_add(i32t.const_int(w as u64, false), kv, nm)
            .unwrap()
    };
    builder
        .build_store(qw(builder, base, at(lay.ts, "tsi"), "tsp"), ts)
        .unwrap();
    let seqp = qwc(builder, base, QW_SEQ, "seqp");
    let seq = builder
        .build_load(i32t, seqp, "seq")
        .unwrap()
        .into_int_value();
    builder
        .build_store(qw(builder, base, at(lay.sq, "sqi"), "sqp"), seq)
        .unwrap();
    builder
        .build_store(seqp, builder.build_int_add(seq, one, "seq1").unwrap())
        .unwrap();
    builder
        .build_store(
            qw(builder, base, tgi, "tgp2"),
            i32t.const_int(s.target as u64, false),
        )
        .unwrap();
    let pidx = builder
        .build_int_add(
            i32t.const_int(lay.pay as u64, false),
            builder
                .build_int_mul(kv, i32t.const_int(lay.p as u64, false), "pm")
                .unwrap(),
            "pi",
        )
        .unwrap();
    builder
        .build_store(qw(builder, base, pidx, "pp"), x)
        .unwrap();
    let minp = qwc(builder, base, QW_MIN, "minp");
    let qmin = builder
        .build_load(i32t, minp, "qmin")
        .unwrap()
        .into_int_value();
    let lt = builder
        .build_int_compare(IntPredicate::ULT, ts, qmin, "lt.min")
        .unwrap();
    let nmin = builder.build_select(lt, ts, qmin, "nmin").unwrap();
    builder.build_store(minp, nmin).unwrap();
    builder.build_return(None).unwrap();
    f
}

/// Cycle 64 (B70): `pdlang_env<k>(base, x, ts)`, sEnv_process HV_SIMD_NONE for ONE frame (quotes
/// fire2-cycle64 [E7] [E6]): buffer[n] = x * x; n += 1; at n >= window: sum = 0.0f; sum += h[i] * buffer[i]
/// for i in index order (fmul then fadd, no contraction); dB = 4.342944819032518f * logf(sum) + 100.0f (target
/// libm `logf`, nobuiltin), max(dB, 0) (`rms < 0.0f ? 0.0f : rms`); the message is queued as this env~'s
/// target with timestamp `ts` (= the block start + 1, [Q1]) and the next insertion number (FIFO), exactly like
/// `pdlang_q_send`; then buffer[0 .. n - period) = buffer[period .. n) (forward copy) and n -= period.
fn build_env_kernel<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    q: &crate::control::QueuePlan,
    lay: &QLayout,
    k: usize,
) -> FunctionValue<'ctx> {
    let llctx = module.get_context();
    let i32t = llctx.i32_type();
    let f32t = llctx.f32_type();
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let e = &q.envs[k];
    let (nw, hw, bw) = env_words(q, lay, k);
    let f = module.add_function(
        &format!("pdlang_env{}", k),
        llctx
            .void_type()
            .fn_type(&[ptrt.into(), f32t.into(), i32t.into()], false),
        Some(Linkage::Internal),
    );
    let base = f.get_nth_param(0).unwrap().into_pointer_value();
    let x = f.get_nth_param(1).unwrap().into_float_value();
    let ts = f.get_nth_param(2).unwrap().into_int_value();
    let entry = llctx.append_basic_block(f, "entry");
    let bsend = llctx.append_basic_block(f, "send");
    let bret = llctx.append_basic_block(f, "ret");
    builder.position_at_end(entry);
    let ip = builder.build_alloca(i32t, "i").unwrap();
    let sp = builder.build_alloca(f32t, "sum").unwrap();
    let np = qwc(builder, base, nw, "env.np");
    let n = builder.build_load(i32t, np, "n").unwrap().into_int_value();
    let xx = builder.build_float_mul(x, x, "xx").unwrap();
    let bidx = builder
        .build_int_add(i32t.const_int(bw as u64, false), n, "bidx")
        .unwrap();
    builder
        .build_store(qw(builder, base, bidx, "bp"), xx)
        .unwrap();
    let n1 = builder
        .build_int_add(n, i32t.const_int(1, false), "n1")
        .unwrap();
    builder.build_store(np, n1).unwrap();
    let wn = i32t.const_int(e.window as u64, false);
    let full = builder
        .build_int_compare(IntPredicate::SGE, n1, wn, "full")
        .unwrap();
    builder.build_conditional_branch(full, bsend, bret).unwrap();
    builder.position_at_end(bret);
    builder.build_return(None).unwrap();
    // the weighted sum
    builder.position_at_end(bsend);
    builder.build_store(ip, i32t.const_zero()).unwrap();
    builder.build_store(sp, f32t.const_float(0.0)).unwrap();
    let lc = llctx.append_basic_block(f, "sum.check");
    let lb = llctx.append_basic_block(f, "sum.body");
    let ld = llctx.append_basic_block(f, "sum.done");
    builder.build_unconditional_branch(lc).unwrap();
    builder.position_at_end(lc);
    let i = builder
        .build_load(i32t, ip, "i.v")
        .unwrap()
        .into_int_value();
    let lt = builder
        .build_int_compare(IntPredicate::ULT, i, wn, "lt")
        .unwrap();
    builder.build_conditional_branch(lt, lb, ld).unwrap();
    builder.position_at_end(lb);
    let hv = builder
        .build_load(
            f32t,
            qw(
                builder,
                base,
                builder
                    .build_int_add(i32t.const_int(hw as u64, false), i, "hi")
                    .unwrap(),
                "hp",
            ),
            "h",
        )
        .unwrap()
        .into_float_value();
    let bv = builder
        .build_load(
            f32t,
            qw(
                builder,
                base,
                builder
                    .build_int_add(i32t.const_int(bw as u64, false), i, "bi")
                    .unwrap(),
                "bp2",
            ),
            "b",
        )
        .unwrap()
        .into_float_value();
    let pr = builder.build_float_mul(hv, bv, "hb").unwrap();
    let s = builder
        .build_load(f32t, sp, "s")
        .unwrap()
        .into_float_value();
    let s1 = builder.build_float_add(s, pr, "s1").unwrap();
    builder.build_store(sp, s1).unwrap();
    let i1 = builder
        .build_int_add(i, i32t.const_int(1, false), "i1")
        .unwrap();
    builder.build_store(ip, i1).unwrap();
    builder.build_unconditional_branch(lc).unwrap();
    builder.position_at_end(ld);
    let sum = builder
        .build_load(f32t, sp, "sum.v")
        .unwrap()
        .into_float_value();
    let lg = libm_call_f32(module, builder, f32t, "logf", &[sum]);
    // `4.342944819032518f`: the C literal rounded once from its decimal to binary32.
    let kk = f32t.const_float("4.342944819032518".parse::<f32>().expect("an f32 literal") as f64);
    let db0 = builder.build_float_mul(kk, lg, "db0").unwrap();
    let db1 = builder
        .build_float_add(db0, f32t.const_float(100.0), "db1")
        .unwrap();
    let neg = builder
        .build_float_compare(
            inkwell::FloatPredicate::OLT,
            db1,
            f32t.const_float(0.0),
            "neg",
        )
        .unwrap();
    let db = builder
        .build_select(neg, f32t.const_float(0.0), db1, "db")
        .unwrap()
        .into_float_value();
    // queue it: the first free node (env nodes are reserved in the capacity, one per env~)
    let zero = i32t.const_zero();
    let one = i32t.const_int(1, false);
    let kp = builder.build_alloca(i32t, "k").unwrap();
    builder.build_store(kp, zero).unwrap();
    let floop = llctx.append_basic_block(f, "free.loop");
    let fnext = llctx.append_basic_block(f, "free.next");
    let fgot = llctx.append_basic_block(f, "free.got");
    builder.build_unconditional_branch(floop).unwrap();
    builder.position_at_end(floop);
    let kv = builder
        .build_load(i32t, kp, "k.v")
        .unwrap()
        .into_int_value();
    let tgi = builder
        .build_int_add(i32t.const_int(lay.tg as u64, false), kv, "tgi")
        .unwrap();
    let tgv = builder
        .build_load(i32t, qw(builder, base, tgi, "tgp"), "tg")
        .unwrap()
        .into_int_value();
    let free = builder
        .build_int_compare(IntPredicate::SLT, tgv, zero, "free")
        .unwrap();
    builder.build_conditional_branch(free, fgot, fnext).unwrap();
    builder.position_at_end(fnext);
    let k1 = builder.build_int_add(kv, one, "k1").unwrap();
    builder.build_store(kp, k1).unwrap();
    builder.build_unconditional_branch(floop).unwrap();
    builder.position_at_end(fgot);
    let at = |w: usize, nm: &str| {
        builder
            .build_int_add(i32t.const_int(w as u64, false), kv, nm)
            .unwrap()
    };
    builder
        .build_store(qw(builder, base, at(lay.ts, "tsi"), "tsp"), ts)
        .unwrap();
    let seqp = qwc(builder, base, QW_SEQ, "seqp");
    let seq = builder
        .build_load(i32t, seqp, "seq")
        .unwrap()
        .into_int_value();
    builder
        .build_store(qw(builder, base, at(lay.sq, "sqi"), "sqp"), seq)
        .unwrap();
    builder
        .build_store(seqp, builder.build_int_add(seq, one, "seq1").unwrap())
        .unwrap();
    builder
        .build_store(
            qw(builder, base, tgi, "tgp2"),
            i32t.const_int(e.target as u64, false),
        )
        .unwrap();
    let pidx = builder
        .build_int_add(
            i32t.const_int(lay.pay as u64, false),
            builder
                .build_int_mul(kv, i32t.const_int(lay.p as u64, false), "pm")
                .unwrap(),
            "pi",
        )
        .unwrap();
    builder
        .build_store(qw(builder, base, pidx, "pp"), db)
        .unwrap();
    let minp = qwc(builder, base, QW_MIN, "minp");
    let qmin = builder
        .build_load(i32t, minp, "qmin")
        .unwrap()
        .into_int_value();
    let lt = builder
        .build_int_compare(IntPredicate::ULT, ts, qmin, "lt.min")
        .unwrap();
    let nmin = builder.build_select(lt, ts, qmin, "nmin").unwrap();
    builder.build_store(minp, nmin).unwrap();
    // shift: buffer[i] = buffer[i + period] for i < n - period; n -= period
    let per = i32t.const_int(e.period as u64, false);
    let rem = builder.build_int_sub(n1, per, "rem").unwrap();
    builder.build_store(ip, zero).unwrap();
    let mc = llctx.append_basic_block(f, "mv.check");
    let mb = llctx.append_basic_block(f, "mv.body");
    let md = llctx.append_basic_block(f, "mv.done");
    builder.build_unconditional_branch(mc).unwrap();
    builder.position_at_end(mc);
    let i = builder
        .build_load(i32t, ip, "m.v")
        .unwrap()
        .into_int_value();
    let lt = builder
        .build_int_compare(IntPredicate::SLT, i, rem, "mlt")
        .unwrap();
    builder.build_conditional_branch(lt, mb, md).unwrap();
    builder.position_at_end(mb);
    let src = builder
        .build_int_add(
            i32t.const_int((bw + e.period as usize) as u64, false),
            i,
            "src",
        )
        .unwrap();
    let dst = builder
        .build_int_add(i32t.const_int(bw as u64, false), i, "dst")
        .unwrap();
    let v = builder
        .build_load(f32t, qw(builder, base, src, "srcp"), "mv")
        .unwrap();
    builder
        .build_store(qw(builder, base, dst, "dstp"), v)
        .unwrap();
    let i1 = builder.build_int_add(i, one, "m1").unwrap();
    builder.build_store(ip, i1).unwrap();
    builder.build_unconditional_branch(mc).unwrap();
    builder.position_at_end(md);
    builder.build_store(np, rem).unwrap();
    builder.build_return(None).unwrap();
    f
}

/// Cycle 54 (B60 step 1): `pdlang_q_send(base, now, hash, delay_ms, atoms, n) -> i32`, the body of
/// the ctx ABI's `pdlang_send_message` (docs/STATE-ABI.md "Host message input"). hvcc's
/// `HeavyContext::sendMessageToReceiver` + the drain at the next process() (quotes [Q1] [Q3] [Q4]):
/// ts = now + (hv_uint32_t)(max(0, delay_ms) * (sr / 1000.0)) in f64; the message is queued
/// with the next insertion number (FIFO behind everything already queued), so it runs at its ts
/// in queue order. Returns 1 (queued; also for a hash with no receiver here: hvcc queues it and
/// drops it at the drain), 0 (a float count 1..=HOST_MAX_FLOATS this receiver was not compiled for,
/// or HOST_NODES host messages already pending: hvcc's full input queue returns false).
fn build_queue_send<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    q: &crate::control::QueuePlan,
    lay: &QLayout,
) -> FunctionValue<'ctx> {
    let llctx = module.get_context();
    let i32t = llctx.i32_type();
    let i64t = llctx.i64_type();
    let f32t = llctx.f32_type();
    let f64t = llctx.f64_type();
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let fty = i32t.fn_type(
        &[
            ptrt.into(),
            i32t.into(),
            i32t.into(),
            f64t.into(),
            ptrt.into(),
            i32t.into(),
        ],
        false,
    );
    let f = module.add_function("pdlang_q_send", fty, Some(Linkage::Internal));
    let base = f.get_nth_param(0).unwrap().into_pointer_value();
    let now = f.get_nth_param(1).unwrap().into_int_value();
    let hash = f.get_nth_param(2).unwrap().into_int_value();
    let ms = f.get_nth_param(3).unwrap().into_float_value();
    let atoms = f.get_nth_param(4).unwrap().into_pointer_value();
    let n = f.get_nth_param(5).unwrap().into_int_value();
    let entry = llctx.append_basic_block(f, "entry");
    builder.position_at_end(entry);
    let m1 = i32t.const_int(u32::MAX as u64, false);
    let one = i32t.const_int(1, false);
    let zero = i32t.const_zero();
    let mut t = m1;
    let mut known = llctx.bool_type().const_zero();
    for (k, tg) in q.targets.iter().enumerate() {
        if let Some(h) = tg.host {
            let hh = builder
                .build_int_compare(
                    IntPredicate::EQ,
                    hash,
                    i32t.const_int(h as u64, false),
                    "hh",
                )
                .unwrap();
            let nn = builder
                .build_int_compare(
                    IntPredicate::EQ,
                    n,
                    i32t.const_int(tg.npay as u64, false),
                    "nn",
                )
                .unwrap();
            let both = builder.build_and(hh, nn, "hit").unwrap();
            t = builder
                .build_select(both, i32t.const_int(k as u64, false), t, "t")
                .unwrap()
                .into_int_value();
            known = builder.build_or(known, hh, "known").unwrap();
        }
    }
    let bnone = llctx.append_basic_block(f, "none");
    let bhave = llctx.append_basic_block(f, "have");
    let bfull = llctx.append_basic_block(f, "full");
    let bfind = llctx.append_basic_block(f, "find");
    let isnone = builder
        .build_int_compare(IntPredicate::EQ, t, m1, "isnone")
        .unwrap();
    builder
        .build_conditional_branch(isnone, bnone, bhave)
        .unwrap();
    builder.position_at_end(bnone);
    let r = builder.build_select(known, zero, one, "r").unwrap();
    builder.build_return(Some(&r)).unwrap();
    builder.position_at_end(bhave);
    let hcp = qwc(builder, base, lay.hcnt, "hcp");
    let hc = builder
        .build_load(i32t, hcp, "hc")
        .unwrap()
        .into_int_value();
    let full = builder
        .build_int_compare(
            IntPredicate::UGE,
            hc,
            i32t.const_int(q.host_nodes as u64, false),
            "isfull",
        )
        .unwrap();
    builder
        .build_conditional_branch(full, bfull, bfind)
        .unwrap();
    builder.position_at_end(bfull);
    builder.build_return(Some(&zero)).unwrap();
    // The first free node (one exists: host_nodes are reserved in the capacity).
    builder.position_at_end(bfind);
    let kp = builder.build_alloca(i32t, "k").unwrap();
    builder.build_store(kp, zero).unwrap();
    let bloop = llctx.append_basic_block(f, "loop");
    let bnext = llctx.append_basic_block(f, "next");
    let bgot = llctx.append_basic_block(f, "got");
    builder.build_unconditional_branch(bloop).unwrap();
    builder.position_at_end(bloop);
    let k = builder
        .build_load(i32t, kp, "k.v")
        .unwrap()
        .into_int_value();
    let tgi = builder
        .build_int_add(i32t.const_int(lay.tg as u64, false), k, "tgi")
        .unwrap();
    let tgv = builder
        .build_load(i32t, qw(builder, base, tgi, "tgp"), "tg")
        .unwrap()
        .into_int_value();
    let free = builder
        .build_int_compare(IntPredicate::SLT, tgv, zero, "free")
        .unwrap();
    builder.build_conditional_branch(free, bgot, bnext).unwrap();
    builder.position_at_end(bnext);
    let k1 = builder.build_int_add(k, one, "k1").unwrap();
    builder.build_store(kp, k1).unwrap();
    builder.build_unconditional_branch(bloop).unwrap();
    builder.position_at_end(bgot);
    // ts = now + (hv_uint32_t)(hv_max_d(0.0, ms) * (sr / 1000.0))
    let lo = builder
        .build_load(i32t, qwc(builder, base, lay.sr64, "srlop"), "srlo")
        .unwrap()
        .into_int_value();
    let hi = builder
        .build_load(i32t, qwc(builder, base, lay.sr64 + 1, "srhip"), "srhi")
        .unwrap()
        .into_int_value();
    let lo64 = builder.build_int_z_extend(lo, i64t, "lo64").unwrap();
    let hi64 = builder.build_int_z_extend(hi, i64t, "hi64").unwrap();
    let hish = builder
        .build_left_shift(hi64, i64t.const_int(32, false), "hish")
        .unwrap();
    let bits = builder.build_or(hish, lo64, "srbits").unwrap();
    let sr = builder
        .build_bit_cast(bits, f64t, "sr")
        .unwrap()
        .into_float_value();
    let gt0 = builder
        .build_float_compare(
            inkwell::FloatPredicate::OGT,
            f64t.const_float(0.0),
            ms,
            "gt0",
        )
        .unwrap();
    let msc = builder
        .build_select(gt0, f64t.const_float(0.0), ms, "msc")
        .unwrap()
        .into_float_value();
    let per = builder
        .build_float_div(sr, f64t.const_float(1000.0), "per")
        .unwrap();
    let smp = builder.build_float_mul(msc, per, "smp").unwrap();
    let ds = builder
        .build_float_to_unsigned_int(smp, i32t, "ds")
        .unwrap();
    let ts = builder.build_int_add(now, ds, "ts").unwrap();
    let st = |w: IntValue<'ctx>, v: IntValue<'ctx>, nm: &str| {
        builder.build_store(qw(builder, base, w, nm), v).unwrap();
    };
    let off = |w: usize, nm: &str| {
        builder
            .build_int_add(i32t.const_int(w as u64, false), k, nm)
            .unwrap()
    };
    st(off(lay.ts, "tsi"), ts, "tsp");
    let seqp = qwc(builder, base, QW_SEQ, "seqp");
    let seq = builder
        .build_load(i32t, seqp, "seq")
        .unwrap()
        .into_int_value();
    st(off(lay.sq, "sqi"), seq, "sqp");
    builder
        .build_store(seqp, builder.build_int_add(seq, one, "seq1").unwrap())
        .unwrap();
    st(tgi, t, "tgp2");
    // the payload: n (<= HOST_MAX_FLOATS, matched above) floats
    let pbase = builder
        .build_int_add(
            i32t.const_int(lay.pay as u64, false),
            builder
                .build_int_mul(k, i32t.const_int(lay.p as u64, false), "pm")
                .unwrap(),
            "pb",
        )
        .unwrap();
    for j in 0..crate::control::HOST_MAX_FLOATS {
        let bst = llctx.append_basic_block(f, "pst");
        let bsk = llctx.append_basic_block(f, "psk");
        let inn = builder
            .build_int_compare(IntPredicate::ULT, i32t.const_int(j as u64, false), n, "inn")
            .unwrap();
        builder.build_conditional_branch(inn, bst, bsk).unwrap();
        builder.position_at_end(bst);
        // SAFETY: j < n, the host's array of n floats.
        let ap = unsafe {
            builder.build_in_bounds_gep(f32t, atoms, &[i32t.const_int(j as u64, false)], "ap")
        }
        .unwrap();
        let av = builder.build_load(f32t, ap, "av").unwrap();
        let pj = builder
            .build_int_add(pbase, i32t.const_int(j as u64, false), "pj")
            .unwrap();
        builder
            .build_store(qw(builder, base, pj, "pjp"), av)
            .unwrap();
        builder.build_unconditional_branch(bsk).unwrap();
        builder.position_at_end(bsk);
    }
    let minp = qwc(builder, base, QW_MIN, "minp");
    let qmin = builder
        .build_load(i32t, minp, "qmin")
        .unwrap()
        .into_int_value();
    let lt = builder
        .build_int_compare(IntPredicate::ULT, ts, qmin, "lt")
        .unwrap();
    let nmin = builder.build_select(lt, ts, qmin, "nmin").unwrap();
    builder.build_store(minp, nmin).unwrap();
    builder
        .build_store(hcp, builder.build_int_add(hc, one, "hc1").unwrap())
        .unwrap();
    builder.build_return(Some(&one)).unwrap();
    f
}

/// Per sample, before the sample: `if (q_min <= now) pdlang_q_run(base, ctx, now)`.
fn emit_queue_delivery<'ctx>(
    ctx: &'ctx Context,
    builder: &Builder<'ctx>,
    func: FunctionValue<'ctx>,
    q: &QueueRt<'ctx>,
    now_v: IntValue<'ctx>,
) {
    let i32t = ctx.i32_type();
    let qmin = builder
        .build_load(i32t, qwc(builder, q.base, QW_MIN, "q.minp"), "q.min")
        .unwrap()
        .into_int_value();
    let due = builder
        .build_int_compare(IntPredicate::ULE, qmin, now_v, "q.due")
        .unwrap();
    let bgo = ctx.append_basic_block(func, "q.go");
    let bdone = ctx.append_basic_block(func, "q.done");
    builder.build_conditional_branch(due, bgo, bdone).unwrap();
    builder.position_at_end(bgo);
    builder
        .build_call(
            q.run,
            &[q.base.into(), q.print_ctx.into(), now_v.into()],
            "",
        )
        .unwrap();
    builder.build_unconditional_branch(bdone).unwrap();
    builder.position_at_end(bdone);
}

/// The target functions and `pdlang_q_run`; returns the run function.
fn build_queue_fns<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    q: &crate::control::QueuePlan,
    lay: &QLayout,
    msk: &[f32],
) -> FunctionValue<'ctx> {
    let llctx = module.get_context();
    let i32t = llctx.i32_type();
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let voidt = llctx.void_type();
    let tty = voidt.fn_type(&[ptrt.into(), ptrt.into(), i32t.into(), ptrt.into()], false);
    let tfns: Vec<FunctionValue> = (0..q.targets.len())
        .map(|k| module.add_function(&format!("pdlang_q_t{}", k), tty, Some(Linkage::Internal)))
        .collect();
    for (k, t) in q.targets.iter().enumerate() {
        let f = tfns[k];
        let entry = llctx.append_basic_block(f, "entry");
        builder.position_at_end(entry);
        let g = QGen {
            module,
            builder,
            f,
            base: f.get_nth_param(0).unwrap().into_pointer_value(),
            pctx: f.get_nth_param(1).unwrap().into_pointer_value(),
            ts: f.get_nth_param(2).unwrap().into_int_value(),
            pay: f.get_nth_param(3).unwrap().into_pointer_value(),
            lay: *lay,
            q,
            msk,
            tfns: &tfns,
        };
        let mut loc = std::collections::HashMap::new();
        g.stmts(&t.body, &mut loc);
        builder.build_return(None).unwrap();
    }
    // pdlang_q_run(base, ctx, now)
    let rty = voidt.fn_type(&[ptrt.into(), ptrt.into(), i32t.into()], false);
    let rf = module.add_function("pdlang_q_run", rty, Some(Linkage::Internal));
    let base = rf.get_nth_param(0).unwrap().into_pointer_value();
    let pctx = rf.get_nth_param(1).unwrap().into_pointer_value();
    let now = rf.get_nth_param(2).unwrap().into_int_value();
    let entry = llctx.append_basic_block(rf, "entry");
    let bloop = llctx.append_basic_block(rf, "loop");
    builder.position_at_end(entry);
    let bestp = builder.build_alloca(i32t, "best").unwrap();
    let btsp = builder.build_alloca(i32t, "bts").unwrap();
    let bsqp = builder.build_alloca(i32t, "bsq").unwrap();
    let kp = builder.build_alloca(i32t, "k").unwrap();
    builder.build_unconditional_branch(bloop).unwrap();
    builder.position_at_end(bloop);
    let m1 = i32t.const_int(u32::MAX as u64, false);
    builder.build_store(bestp, m1).unwrap();
    builder.build_store(kp, i32t.const_zero()).unwrap();
    let bscan = llctx.append_basic_block(rf, "scan");
    let bnode = llctx.append_basic_block(rf, "node");
    let btake = llctx.append_basic_block(rf, "take");
    let bnext = llctx.append_basic_block(rf, "next");
    let bend = llctx.append_basic_block(rf, "scanned");
    builder.build_unconditional_branch(bscan).unwrap();
    builder.position_at_end(bscan);
    let k = builder
        .build_load(i32t, kp, "k.v")
        .unwrap()
        .into_int_value();
    let more = builder
        .build_int_compare(
            IntPredicate::ULT,
            k,
            i32t.const_int(lay.n as u64, false),
            "more",
        )
        .unwrap();
    builder.build_conditional_branch(more, bnode, bend).unwrap();
    builder.position_at_end(bnode);
    let off = |w: usize, k: IntValue<'ctx>, nm: &str| {
        builder
            .build_int_add(i32t.const_int(w as u64, false), k, nm)
            .unwrap()
    };
    let tgv = builder
        .build_load(i32t, qw(builder, base, off(lay.tg, k, "tgi"), "tgp"), "tg")
        .unwrap()
        .into_int_value();
    let used = builder
        .build_int_compare(IntPredicate::SGE, tgv, i32t.const_zero(), "used")
        .unwrap();
    let tsv = builder
        .build_load(i32t, qw(builder, base, off(lay.ts, k, "tsi"), "tsp"), "ts")
        .unwrap()
        .into_int_value();
    let sqv = builder
        .build_load(i32t, qw(builder, base, off(lay.sq, k, "sqi"), "sqp"), "sq")
        .unwrap()
        .into_int_value();
    let best = builder
        .build_load(i32t, bestp, "best.v")
        .unwrap()
        .into_int_value();
    let bts = builder
        .build_load(i32t, btsp, "bts.v")
        .unwrap()
        .into_int_value();
    let bsq = builder
        .build_load(i32t, bsqp, "bsq.v")
        .unwrap()
        .into_int_value();
    let none = builder
        .build_int_compare(IntPredicate::EQ, best, m1, "none")
        .unwrap();
    let lt = builder
        .build_int_compare(IntPredicate::ULT, tsv, bts, "lt")
        .unwrap();
    let eq = builder
        .build_int_compare(IntPredicate::EQ, tsv, bts, "eq")
        .unwrap();
    let slt = builder
        .build_int_compare(IntPredicate::ULT, sqv, bsq, "slt")
        .unwrap();
    let tie = builder.build_and(eq, slt, "tie").unwrap();
    let better = builder
        .build_or(none, builder.build_or(lt, tie, "b1").unwrap(), "b2")
        .unwrap();
    let take = builder.build_and(used, better, "takeit").unwrap();
    builder
        .build_conditional_branch(take, btake, bnext)
        .unwrap();
    builder.position_at_end(btake);
    builder.build_store(bestp, k).unwrap();
    builder.build_store(btsp, tsv).unwrap();
    builder.build_store(bsqp, sqv).unwrap();
    builder.build_unconditional_branch(bnext).unwrap();
    builder.position_at_end(bnext);
    let k1 = builder
        .build_int_add(k, i32t.const_int(1, false), "k1")
        .unwrap();
    builder.build_store(kp, k1).unwrap();
    builder.build_unconditional_branch(bscan).unwrap();
    builder.position_at_end(bend);
    let best = builder
        .build_load(i32t, bestp, "best.f")
        .unwrap()
        .into_int_value();
    let bts = builder
        .build_load(i32t, btsp, "bts.f")
        .unwrap()
        .into_int_value();
    let none = builder
        .build_int_compare(IntPredicate::EQ, best, m1, "none.f")
        .unwrap();
    let bempty = llctx.append_basic_block(rf, "empty");
    let bhave = llctx.append_basic_block(rf, "have");
    builder
        .build_conditional_branch(none, bempty, bhave)
        .unwrap();
    builder.position_at_end(bempty);
    builder
        .build_store(qwc(builder, base, QW_MIN, "minp"), m1)
        .unwrap();
    builder.build_return(None).unwrap();
    builder.position_at_end(bhave);
    let later = builder
        .build_int_compare(IntPredicate::UGT, bts, now, "later")
        .unwrap();
    let blater = llctx.append_basic_block(rf, "later");
    let bdue = llctx.append_basic_block(rf, "due");
    builder
        .build_conditional_branch(later, blater, bdue)
        .unwrap();
    builder.position_at_end(blater);
    builder
        .build_store(qwc(builder, base, QW_MIN, "minp"), bts)
        .unwrap();
    builder.build_return(None).unwrap();
    builder.position_at_end(bdue);
    let t = builder
        .build_load(
            i32t,
            qw(builder, base, off(lay.tg, best, "tgb"), "tgbp"),
            "t",
        )
        .unwrap()
        .into_int_value();
    let payp = qw(
        builder,
        base,
        builder
            .build_int_add(
                i32t.const_int(lay.pay as u64, false),
                builder
                    .build_int_mul(best, i32t.const_int(lay.p as u64, false), "pm")
                    .unwrap(),
                "pi",
            )
            .unwrap(),
        "payp",
    );
    let bafter = llctx.append_basic_block(rf, "dispatched");
    let cases: Vec<_> = (0..q.targets.len())
        .map(|k| {
            (
                i32t.const_int(k as u64, false),
                llctx.append_basic_block(rf, &format!("t{}", k)),
            )
        })
        .collect();
    builder.build_switch(t, bafter, &cases).unwrap();
    for (k, (_, bb)) in cases.iter().enumerate() {
        builder.position_at_end(*bb);
        if let Some(d) = q.targets[k].delay {
            // cDelay_clearExecutingMessage: the first slot holding this node.
            clear_first_slot(builder, base, lay, d as usize, best);
        }
        builder
            .build_call(
                tfns[k],
                &[base.into(), pctx.into(), bts.into(), payp.into()],
                "",
            )
            .unwrap();
        if q.targets[k].host.is_some() {
            // Cycle 54: the node held a host message: one fewer pending.
            let hp = qwc(builder, base, lay.hcnt, "hcp");
            let hv = builder.build_load(i32t, hp, "hc").unwrap().into_int_value();
            let hv = builder
                .build_int_sub(hv, i32t.const_int(1, false), "hc1")
                .unwrap();
            builder.build_store(hp, hv).unwrap();
        }
        builder.build_unconditional_branch(bafter).unwrap();
    }
    builder.position_at_end(bafter);
    // mq_pop after sendMessage
    builder
        .build_store(qw(builder, base, off(lay.tg, best, "tgf"), "tgfp"), m1)
        .unwrap();
    builder.build_unconditional_branch(bloop).unwrap();
    rf
}

/// Clear the first of delay `d`'s 8 slots that holds node `k` (unrolled, branchless).
fn clear_first_slot<'ctx>(
    builder: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    lay: &QLayout,
    d: usize,
    k: IntValue<'ctx>,
) {
    let llctx = k.get_type().get_context();
    let i32t = llctx.i32_type();
    let i1t = llctx.bool_type();
    let m1 = i32t.const_int(u32::MAX as u64, false);
    let mut done = i1t.const_zero();
    for s in 0..crate::control::HV_DELAY_SLOTS {
        let p = qwc(
            builder,
            base,
            lay.sl + crate::control::HV_DELAY_SLOTS * d + s,
            "slp",
        );
        let v = builder.build_load(i32t, p, "sl").unwrap().into_int_value();
        let hit = builder
            .build_int_compare(IntPredicate::EQ, v, k, "hit")
            .unwrap();
        let nd = builder.build_not(done, "nd").unwrap();
        let m = builder.build_and(hit, nd, "m").unwrap();
        let nv = builder.build_select(m, m1, v, "slv").unwrap();
        builder.build_store(p, nv).unwrap();
        done = builder.build_or(done, m, "done").unwrap();
    }
}

/// Code generation of one target body (control::QStmt).
struct QGen<'a, 'ctx> {
    module: &'a Module<'ctx>,
    builder: &'a Builder<'ctx>,
    f: FunctionValue<'ctx>,
    base: PointerValue<'ctx>,
    pctx: PointerValue<'ctx>,
    ts: IntValue<'ctx>,
    pay: PointerValue<'ctx>,
    lay: QLayout,
    q: &'a crate::control::QueuePlan,
    msk: &'a [f32],
    tfns: &'a [FunctionValue<'ctx>],
}

impl<'a, 'ctx> QGen<'a, 'ctx> {
    fn v(
        &self,
        v: &crate::control::QV,
        loc: &std::collections::HashMap<u32, FloatValue<'ctx>>,
    ) -> FloatValue<'ctx> {
        use crate::control::QV;
        let f32t = self.module.get_context().f32_type();
        match v {
            QV::K(x) => f32t.const_float(*x as f64),
            QV::L(i) => *loc.get(i).expect("local defined before use"),
        }
    }

    fn ldi(&self, w: usize, nm: &str) -> IntValue<'ctx> {
        let i32t = self.module.get_context().i32_type();
        self.builder
            .build_load(i32t, qwc(self.builder, self.base, w, nm), nm)
            .unwrap()
            .into_int_value()
    }

    fn stmts(
        &self,
        body: &[crate::control::QStmt],
        loc: &mut std::collections::HashMap<u32, FloatValue<'ctx>>,
    ) {
        use crate::control::{QAtom, QCond, QStmt, QE};
        use inkwell::FloatPredicate as FP;
        let b = self.builder;
        let llctx = self.module.get_context();
        let i32t = llctx.i32_type();
        let i64t = llctx.i64_type();
        let f32t = llctx.f32_type();
        let f64t = llctx.f64_type();
        let ptrt = llctx.ptr_type(AddressSpace::default());
        let m1 = i32t.const_int(u32::MAX as u64, false);
        let nslot = crate::control::HV_DELAY_SLOTS;
        for s in body {
            match s {
                QStmt::Let(i, e) => {
                    let v = match e {
                        QE::Load(c) => b
                            .build_load(
                                f32t,
                                qwc(b, self.base, self.lay.cells + *c as usize, "cellp"),
                                "cell",
                            )
                            .unwrap()
                            .into_float_value(),
                        QE::Sr => b
                            .build_load(f32t, qwc(b, self.base, self.lay.sr, "srp"), "sr")
                            .unwrap()
                            .into_float_value(),
                        QE::Now => b.build_unsigned_int_to_float(self.ts, f32t, "now").unwrap(),
                        QE::Pay(j) => {
                            // SAFETY: j < npay <= max_pay, inside the node's payload.
                            let p = unsafe {
                                b.build_in_bounds_gep(
                                    i32t,
                                    self.pay,
                                    &[i32t.const_int(*j as u64, false)],
                                    "payj",
                                )
                            }
                            .unwrap();
                            b.build_load(f32t, p, "pay").unwrap().into_float_value()
                        }
                        QE::Bin(op, x, y) => {
                            let x = self.v(x, loc);
                            let y = self.v(y, loc);
                            self.bin(*op, x, y)
                        }
                        // Cycle 60 (B69): every other control unop on a run-time value.
                        QE::Un(op, x) => {
                            let x = self.v(x, loc);
                            self.un(*op, x)
                        }
                        // Cycle 54: hv_floor_f / hv_ceil_f = floorf / ceilf (llvm.floor / llvm.ceil).
                        QE::Floor(x) | QE::Ceil(x) => {
                            let x = self.v(x, loc);
                            let nm = if matches!(e, QE::Floor(_)) {
                                "llvm.floor.f32"
                            } else {
                                "llvm.ceil.f32"
                            };
                            let fty = f32t.fn_type(&[f32t.into()], false);
                            let f = self
                                .module
                                .get_function(nm)
                                .unwrap_or_else(|| self.module.add_function(nm, fty, None));
                            b.build_call(f, &[x.into()], "fl")
                                .unwrap()
                                .try_as_basic_value()
                                .basic()
                                .expect("float")
                                .into_float_value()
                        }
                        // Cycle 63 (B54): cRandom_onMessage inlet 0 ([R4]) on the cell's u32 state.
                        QE::Rand(c) => {
                            let p = qwc(b, self.base, self.lay.cells + *c as usize, "rndp");
                            let st = b.build_load(i32t, p, "rnd.s").unwrap().into_int_value();
                            let s64 = b.build_int_z_extend(st, i64t, "rnd.s64").unwrap();
                            let pr = b
                                .build_int_mul(s64, i64t.const_int(279_470_273, false), "rnd.mul")
                                .unwrap();
                            let r = b
                                .build_int_unsigned_rem(
                                    pr,
                                    i64t.const_int(4_294_967_291, false),
                                    "rnd.rem",
                                )
                                .unwrap();
                            let s = b.build_int_truncate(r, i32t, "rnd.new").unwrap();
                            b.build_store(p, s).unwrap();
                            let sh = b
                                .build_right_shift(s, i32t.const_int(9, false), false, "rnd.sh")
                                .unwrap();
                            let fl = b.build_unsigned_int_to_float(sh, f32t, "rnd.f").unwrap();
                            let k = crate::control::c_float_literal(0.000_000_119_209_29);
                            b.build_float_mul(fl, f32t.const_float(k as f64), "rnd.v")
                                .unwrap()
                        }
                    };
                    loc.insert(*i, v);
                }
                QStmt::Store(c, v) => {
                    let v = self.v(v, loc);
                    b.build_store(qwc(b, self.base, self.lay.cells + *c as usize, "cellp"), v)
                        .unwrap();
                }
                QStmt::If(c, x, y) => {
                    let cond = match c {
                        QCond::BitsEq(v, h) => {
                            let v = self.v(v, loc);
                            let bits = b.build_bit_cast(v, i32t, "bits").unwrap().into_int_value();
                            b.build_int_compare(
                                IntPredicate::EQ,
                                bits,
                                i32t.const_int(*h as u64, false),
                                "beq",
                            )
                            .unwrap()
                        }
                        QCond::NonZero(v) => {
                            let v = self.v(v, loc);
                            b.build_float_compare(FP::UNE, v, f32t.const_float(0.0), "nz")
                                .unwrap()
                        }
                    };
                    let bt = llctx.append_basic_block(self.f, "if.t");
                    let be = llctx.append_basic_block(self.f, "if.e");
                    let bm = llctx.append_basic_block(self.f, "if.m");
                    b.build_conditional_branch(cond, bt, be).unwrap();
                    b.position_at_end(bt);
                    let mut lt = loc.clone();
                    self.stmts(x, &mut lt);
                    b.build_unconditional_branch(bm).unwrap();
                    b.position_at_end(be);
                    let mut le = loc.clone();
                    self.stmts(y, &mut le);
                    b.build_unconditional_branch(bm).unwrap();
                    b.position_at_end(bm);
                }
                QStmt::Print { label, atoms } => {
                    let consts: Option<Vec<crate::control::MAtom>> = atoms
                        .iter()
                        .map(|a| match a {
                            QAtom::Bang => Some(crate::control::MAtom::Bang),
                            QAtom::Sym(s) => Some(crate::control::MAtom::Sym(s.clone())),
                            QAtom::F(crate::control::QV::K(v)) => {
                                Some(crate::control::MAtom::F(*v))
                            }
                            QAtom::F(_) => None,
                        })
                        .collect();
                    if let Some(c) = consts {
                        let (f, lab, arr, n) = print_call_args(self.module, label, &c);
                        b.build_call(
                            f,
                            &[
                                self.pctx.into(),
                                lab.into(),
                                self.ts.into(),
                                arr.into(),
                                i32t.const_int(n as u64, false).into(),
                            ],
                            "",
                        )
                        .unwrap();
                    } else {
                        let (f, lab, _, _) = print_call_args(self.module, label, &[]);
                        let st_ty =
                            llctx.struct_type(&[i32t.into(), f32t.into(), ptrt.into()], false);
                        let arr_ty = st_ty.array_type(atoms.len() as u32);
                        let arr = entry_alloca(b, arr_ty, "q.atoms");
                        for (i, a) in atoms.iter().enumerate() {
                            let idx = [i32t.const_zero(), i32t.const_int(i as u64, false)];
                            // SAFETY: i < atoms.len(), inside the alloca.
                            let ep = unsafe { b.build_in_bounds_gep(arr_ty, arr, &idx, "q.ap") }
                                .unwrap();
                            let (ty, fv, sp) = match a {
                                QAtom::Bang => (0u64, f32t.const_float(0.0), ptrt.const_null()),
                                QAtom::Sym(s) => {
                                    (2, f32t.const_float(0.0), timed_cstr(self.module, s))
                                }
                                QAtom::F(v) => (1, self.v(v, loc), ptrt.const_null()),
                            };
                            let p0 = b.build_struct_gep(st_ty, ep, 0, "q.a0").unwrap();
                            b.build_store(p0, i32t.const_int(ty, false)).unwrap();
                            let p1 = b.build_struct_gep(st_ty, ep, 1, "q.a1").unwrap();
                            b.build_store(p1, fv).unwrap();
                            let p2 = b.build_struct_gep(st_ty, ep, 2, "q.a2").unwrap();
                            b.build_store(p2, sp).unwrap();
                        }
                        b.build_call(
                            f,
                            &[
                                self.pctx.into(),
                                lab.into(),
                                self.ts.into(),
                                arr.into(),
                                i32t.const_int(atoms.len() as u64, false).into(),
                            ],
                            "",
                        )
                        .unwrap();
                    }
                }
                // Cycle 55 (B60 step 2): `pdlang_host_send(ctx, hash, ts, floats, n)` (docs/STATE-ABI.md
                // "Host output"), hvcc's extern send `getSendHook()(_c, name, hash, m)`, called
                // synchronously from the dispatch (quotes [G1]). The import is declared on first use, so
                // a module without such a send has no new symbol.
                QStmt::HostSend { hash, atoms } => {
                    let f = self
                        .module
                        .get_function("pdlang_host_send")
                        .unwrap_or_else(|| {
                            let ty = llctx.void_type().fn_type(
                                &[
                                    ptrt.into(),
                                    i32t.into(),
                                    i32t.into(),
                                    ptrt.into(),
                                    i32t.into(),
                                ],
                                false,
                            );
                            self.module.add_function(
                                "pdlang_host_send",
                                ty,
                                Some(Linkage::External),
                            )
                        });
                    let arr_ty = f32t.array_type(atoms.len() as u32);
                    let arr = entry_alloca(b, arr_ty, "q.out");
                    for (i, a) in atoms.iter().enumerate() {
                        let idx = [i32t.const_zero(), i32t.const_int(i as u64, false)];
                        // SAFETY: i < atoms.len(), inside the alloca.
                        let ep =
                            unsafe { b.build_in_bounds_gep(arr_ty, arr, &idx, "q.op") }.unwrap();
                        b.build_store(ep, self.v(a, loc)).unwrap();
                    }
                    b.build_call(
                        f,
                        &[
                            self.pctx.into(),
                            i32t.const_int(*hash as u64, false).into(),
                            self.ts.into(),
                            arr.into(),
                            i32t.const_int(atoms.len() as u64, false).into(),
                        ],
                        "",
                    )
                    .unwrap();
                }
                QStmt::Sched { delay, target, pay } => {
                    let d = *delay as usize;
                    // the first free slot (8 = none)
                    let mut si = i32t.const_int(nslot as u64, false);
                    for s in (0..nslot).rev() {
                        let v = self.ldi(self.lay.sl + nslot * d + s, "sl");
                        let free = b
                            .build_int_compare(IntPredicate::SLT, v, i32t.const_zero(), "free")
                            .unwrap();
                        si = b
                            .build_select(free, i32t.const_int(s as u64, false), si, "si")
                            .unwrap()
                            .into_int_value();
                    }
                    // the first free node (n = none)
                    let mut kk = i32t.const_int(self.lay.n as u64, false);
                    for k in (0..self.lay.n).rev() {
                        let v = self.ldi(self.lay.tg + k, "tg");
                        let free = b
                            .build_int_compare(IntPredicate::SLT, v, i32t.const_zero(), "nfree")
                            .unwrap();
                        kk = b
                            .build_select(free, i32t.const_int(k as u64, false), kk, "kk")
                            .unwrap()
                            .into_int_value();
                    }
                    let ok1 = b
                        .build_int_compare(
                            IntPredicate::ULT,
                            si,
                            i32t.const_int(nslot as u64, false),
                            "ok1",
                        )
                        .unwrap();
                    let ok2 = b
                        .build_int_compare(
                            IntPredicate::ULT,
                            kk,
                            i32t.const_int(self.lay.n as u64, false),
                            "ok2",
                        )
                        .unwrap();
                    let ok = b.build_and(ok1, ok2, "ok").unwrap();
                    let bgo = llctx.append_basic_block(self.f, "sched");
                    let bm = llctx.append_basic_block(self.f, "sched.end");
                    // A full queue / delay is excluded at compile time (QDelay::bound).
                    b.build_conditional_branch(ok, bgo, bm).unwrap();
                    b.position_at_end(bgo);
                    let ds = self.ldi(self.lay.ds + d, "ds");
                    let nts = b.build_int_add(self.ts, ds, "nts").unwrap();
                    let at = |w: usize, nm: &str| {
                        qw(
                            b,
                            self.base,
                            b.build_int_add(i32t.const_int(w as u64, false), kk, nm)
                                .unwrap(),
                            nm,
                        )
                    };
                    b.build_store(at(self.lay.ts, "tsk"), nts).unwrap();
                    let seq = self.ldi(QW_SEQ, "seq");
                    b.build_store(at(self.lay.sq, "sqk"), seq).unwrap();
                    let seq1 = b
                        .build_int_add(seq, i32t.const_int(1, false), "seq1")
                        .unwrap();
                    b.build_store(qwc(b, self.base, QW_SEQ, "seqp"), seq1)
                        .unwrap();
                    b.build_store(
                        at(self.lay.tg, "tgk"),
                        i32t.const_int(*target as u64, false),
                    )
                    .unwrap();
                    let pbase = b
                        .build_int_add(
                            i32t.const_int(self.lay.pay as u64, false),
                            b.build_int_mul(kk, i32t.const_int(self.lay.p as u64, false), "pm")
                                .unwrap(),
                            "pb",
                        )
                        .unwrap();
                    for (j, v) in pay.iter().enumerate() {
                        let v = self.v(v, loc);
                        let pi = b
                            .build_int_add(pbase, i32t.const_int(j as u64, false), "pj")
                            .unwrap();
                        b.build_store(qw(b, self.base, pi, "payk"), v).unwrap();
                    }
                    let slidx = b
                        .build_int_add(
                            i32t.const_int((self.lay.sl + nslot * d) as u64, false),
                            si,
                            "sli",
                        )
                        .unwrap();
                    b.build_store(qw(b, self.base, slidx, "slk"), kk).unwrap();
                    let qmin = self.ldi(QW_MIN, "qmin");
                    let lt = b
                        .build_int_compare(IntPredicate::ULT, nts, qmin, "qlt")
                        .unwrap();
                    let nm = b.build_select(lt, nts, qmin, "qmin1").unwrap();
                    b.build_store(qwc(b, self.base, QW_MIN, "qminp"), nm)
                        .unwrap();
                    b.build_unconditional_branch(bm).unwrap();
                    b.position_at_end(bm);
                }
                QStmt::Clear(d) => {
                    let d = *d as usize;
                    for s in 0..nslot {
                        let w = self.lay.sl + nslot * d + s;
                        let v = self.ldi(w, "sl");
                        let used = b
                            .build_int_compare(IntPredicate::SGE, v, i32t.const_zero(), "used")
                            .unwrap();
                        let ti = b
                            .build_int_add(i32t.const_int(self.lay.tg as u64, false), v, "tgi")
                            .unwrap();
                        let idx = b
                            .build_select(
                                used,
                                ti,
                                i32t.const_int(self.lay.dummy as u64, false),
                                "ci",
                            )
                            .unwrap()
                            .into_int_value();
                        b.build_store(qw(b, self.base, idx, "cp"), m1).unwrap(); // hv_cancelMessage
                        b.build_store(qwc(b, self.base, w, "slp"), m1).unwrap();
                    }
                    b.build_store(
                        qwc(b, self.base, self.lay.dummy, "dummy"),
                        i32t.const_zero(),
                    )
                    .unwrap();
                }
                QStmt::Flush(d) => {
                    let d = *d as usize;
                    let tks: Vec<usize> = (0..self.q.targets.len())
                        .filter(|k| self.q.targets[*k].delay == Some(d as u32))
                        .collect();
                    for s in 0..nslot {
                        let w = self.lay.sl + nslot * d + s;
                        let v = self.ldi(w, "fsl");
                        let used = b
                            .build_int_compare(IntPredicate::SGE, v, i32t.const_zero(), "fused")
                            .unwrap();
                        let bgo = llctx.append_basic_block(self.f, "flush");
                        let bm = llctx.append_basic_block(self.f, "flush.end");
                        b.build_conditional_branch(used, bgo, bm).unwrap();
                        b.position_at_end(bgo);
                        b.build_store(qwc(b, self.base, w, "fslp"), m1).unwrap();
                        let tgp = qw(
                            b,
                            self.base,
                            b.build_int_add(i32t.const_int(self.lay.tg as u64, false), v, "ftgi")
                                .unwrap(),
                            "ftgp",
                        );
                        let t = b.build_load(i32t, tgp, "ft").unwrap().into_int_value();
                        let payp = qw(
                            b,
                            self.base,
                            b.build_int_add(
                                i32t.const_int(self.lay.pay as u64, false),
                                b.build_int_mul(v, i32t.const_int(self.lay.p as u64, false), "fpm")
                                    .unwrap(),
                                "fpi",
                            )
                            .unwrap(),
                            "fpay",
                        );
                        let bc = llctx.append_basic_block(self.f, "flush.c");
                        let cases: Vec<_> = tks
                            .iter()
                            .map(|k| {
                                (
                                    i32t.const_int(*k as u64, false),
                                    llctx.append_basic_block(self.f, "flush.t"),
                                )
                            })
                            .collect();
                        b.build_switch(t, bc, &cases).unwrap();
                        for (i, (_, bb)) in cases.iter().enumerate() {
                            b.position_at_end(*bb);
                            b.build_call(
                                self.tfns[tks[i]],
                                &[
                                    self.base.into(),
                                    self.pctx.into(),
                                    self.ts.into(),
                                    payp.into(),
                                ],
                                "",
                            )
                            .unwrap();
                            b.build_unconditional_branch(bc).unwrap();
                        }
                        b.position_at_end(bc);
                        b.build_store(tgp, m1).unwrap(); // hv_cancelMessage
                        b.build_unconditional_branch(bm).unwrap();
                        b.position_at_end(bm);
                    }
                    for s in 0..nslot {
                        b.build_store(qwc(b, self.base, self.lay.sl + nslot * d + s, "fclr"), m1)
                            .unwrap();
                    }
                }
                QStmt::SetMs { delay, ms } => {
                    let d = *delay as usize;
                    let v = match ms {
                        crate::control::QV::K(x) => {
                            let i = self
                                .msk
                                .iter()
                                .position(|m| m.to_bits() == x.to_bits())
                                .expect("ms const");
                            self.ldi(self.lay.msk + i, "msk")
                        }
                        crate::control::QV::L(_) => {
                            // (hv_uint32_t)(hv_max_f(0.0f, ms) * sampleRate / 1000.0), sr as f64
                            let x = self.v(ms, loc);
                            let m = build_fp_binop_intrinsic(
                                self.module,
                                b,
                                f32t,
                                "llvm.maxnum.f32",
                                x,
                                f32t.const_float(0.0),
                                "msm",
                            );
                            let lo = b
                                .build_int_z_extend(self.ldi(self.lay.sr64, "srlo"), i64t, "srlo64")
                                .unwrap();
                            let hi = b
                                .build_int_z_extend(
                                    self.ldi(self.lay.sr64 + 1, "srhi"),
                                    i64t,
                                    "srhi64",
                                )
                                .unwrap();
                            let hs = b
                                .build_left_shift(hi, i64t.const_int(32, false), "srhs")
                                .unwrap();
                            let bits = b.build_or(hs, lo, "srbits").unwrap();
                            let sr = b
                                .build_bit_cast(bits, f64t, "sr64")
                                .unwrap()
                                .into_float_value();
                            let me = b.build_float_ext(m, f64t, "mse").unwrap();
                            let a = b.build_float_mul(me, sr, "msr").unwrap();
                            let c = b
                                .build_float_div(a, f64t.const_float(1000.0), "ms")
                                .unwrap();
                            b.build_float_to_unsigned_int(c, i32t, "smp").unwrap()
                        }
                    };
                    b.build_store(qwc(b, self.base, self.lay.ds + d, "dsp"), v)
                        .unwrap();
                }
                QStmt::SetSamples { delay, v } => {
                    let d = *delay as usize;
                    let s = match v {
                        crate::control::QV::K(x) => {
                            i32t.const_int(crate::control::samples_of(*x) as u64, false)
                        }
                        crate::control::QV::L(_) => {
                            let x = self.v(v, loc);
                            let m = build_fp_binop_intrinsic(
                                self.module,
                                b,
                                f32t,
                                "llvm.maxnum.f32",
                                f32t.const_float(0.0),
                                x,
                                "smm",
                            );
                            b.build_float_to_unsigned_int(m, i32t, "smpi").unwrap()
                        }
                    };
                    b.build_store(qwc(b, self.base, self.lay.ds + d, "dsp"), s)
                        .unwrap();
                }
                QStmt::SetInc { cell, f } => {
                    // Cycle 59 (B67): sPhasor_k_updateFrequency HV_SIMD_NONE (quotes paramsig-cycle59
                    // [S3]): step.s = (hv_int32_t)(f * (HV_PHASOR_2_32 / r)), r = the run-time sr
                    // (double), the product in double, C truncation (fptosi, as the static
                    // `freq_to_inc`); inc = step.s; the phase is kept.
                    let x = self.v(f, loc);
                    let lo = b
                        .build_int_z_extend(self.ldi(self.lay.sr64, "srlo"), i64t, "srlo64")
                        .unwrap();
                    let hi = b
                        .build_int_z_extend(self.ldi(self.lay.sr64 + 1, "srhi"), i64t, "srhi64")
                        .unwrap();
                    let hs = b
                        .build_left_shift(hi, i64t.const_int(32, false), "srhs")
                        .unwrap();
                    let bits = b.build_or(hs, lo, "srbits").unwrap();
                    let sr = b
                        .build_bit_cast(bits, f64t, "sr64")
                        .unwrap()
                        .into_float_value();
                    let scale = b
                        .build_float_div(f64t.const_float(4294967296.0), sr, "two32_over_sr")
                        .unwrap();
                    let xe = b.build_float_ext(x, f64t, "fe").unwrap();
                    let prod = b.build_float_mul(xe, scale, "freq_scaled").unwrap();
                    let inc = b.build_float_to_signed_int(prod, i32t, "inc").unwrap();
                    b.build_store(
                        qwc(b, self.base, self.lay.cells + *cell as usize, "incp"),
                        inc,
                    )
                    .unwrap();
                }
                QStmt::SetBits { cell, bits } => {
                    b.build_store(
                        qwc(b, self.base, self.lay.cells + *cell as usize, "bitsp"),
                        i32t.const_int(*bits as u64, false),
                    )
                    .unwrap();
                }
                // Cycle 63 (B70): sLine_onMessage HV_SIMD_NONE (quotes fire1-cycle63 [L4]) on the four
                // cells n (i32) x m t of a queue-driven line~.
                QStmt::LineSet { cell, v, ms } => {
                    let w = self.lay.cells + *cell as usize;
                    let v = self.v(v, loc);
                    let np = qwc(b, self.base, w, "ln.np");
                    let xp = qwc(b, self.base, w + 1, "ln.xp");
                    let mp = qwc(b, self.base, w + 2, "ln.mp");
                    let tp = qwc(b, self.base, w + 3, "ln.tp");
                    match ms {
                        Some(ms) => {
                            let msv = self.v(ms, loc);
                            let ns = self.ms_samples(msv);
                            let n_old = b.build_load(i32t, np, "ln.n").unwrap().into_int_value();
                            let x = b.build_load(f32t, xp, "ln.x").unwrap().into_float_value();
                            let m = b.build_load(f32t, mp, "ln.m").unwrap().into_float_value();
                            let t = b.build_load(f32t, tp, "ln.t").unwrap().into_float_value();
                            let gt = b
                                .build_int_compare(
                                    IntPredicate::SGT,
                                    n_old,
                                    i32t.const_zero(),
                                    "ln.gt",
                                )
                                .unwrap();
                            let xm = b.build_float_add(x, m, "ln.xm").unwrap();
                            let xn = b
                                .build_select(gt, xm, t, "ln.xn")
                                .unwrap()
                                .into_float_value();
                            b.build_store(np, ns).unwrap();
                            b.build_store(xp, xn).unwrap();
                            let nf = b.build_signed_int_to_float(ns, f32t, "ln.nf").unwrap();
                            let d = b.build_float_sub(v, xn, "ln.d").unwrap();
                            let mm = b.build_float_div(d, nf, "ln.mm").unwrap();
                            b.build_store(mp, mm).unwrap();
                            b.build_store(tp, v).unwrap();
                        }
                        None => {
                            b.build_store(np, i32t.const_zero()).unwrap();
                            b.build_store(xp, v).unwrap();
                            b.build_store(mp, f32t.const_float(0.0)).unwrap();
                            b.build_store(tp, v).unwrap();
                        }
                    }
                }
                QStmt::LineStop(cell) => {
                    let w = self.lay.cells + *cell as usize;
                    let np = qwc(b, self.base, w, "ls.np");
                    let xp = qwc(b, self.base, w + 1, "ls.xp");
                    let mp = qwc(b, self.base, w + 2, "ls.mp");
                    let tp = qwc(b, self.base, w + 3, "ls.tp");
                    let n_old = b.build_load(i32t, np, "ls.n").unwrap().into_int_value();
                    let x = b.build_load(f32t, xp, "ls.x").unwrap().into_float_value();
                    let m = b.build_load(f32t, mp, "ls.m").unwrap().into_float_value();
                    let t = b.build_load(f32t, tp, "ls.t").unwrap().into_float_value();
                    let gt = b
                        .build_int_compare(IntPredicate::SGT, n_old, i32t.const_zero(), "ls.gt")
                        .unwrap();
                    let xm = b.build_float_add(x, m, "ls.xm").unwrap();
                    let xs = b
                        .build_select(gt, xm, t, "ls.xs")
                        .unwrap()
                        .into_float_value();
                    b.build_store(np, i32t.const_zero()).unwrap();
                    b.build_store(xp, xs).unwrap();
                    b.build_store(mp, f32t.const_float(0.0)).unwrap();
                    b.build_store(tp, xs).unwrap();
                }
            }
        }
    }

    /// Cycle 63: `(int) hv_millisecondsToSamples(ms)` = `(hv_uint32_t)(hv_max_f(0.0f, ms) * sampleRate /
    /// 1000.0)` with the run-time double sr (quotes fire1-cycle63 [D3]), the QStmt::SetMs run-time arm.
    fn ms_samples(&self, x: FloatValue<'ctx>) -> IntValue<'ctx> {
        let b = self.builder;
        let llctx = self.module.get_context();
        let (i32t, i64t, f32t, f64t) = (
            llctx.i32_type(),
            llctx.i64_type(),
            llctx.f32_type(),
            llctx.f64_type(),
        );
        let m = build_fp_binop_intrinsic(
            self.module,
            b,
            f32t,
            "llvm.maxnum.f32",
            x,
            f32t.const_float(0.0),
            "lnmsm",
        );
        let lo = b
            .build_int_z_extend(self.ldi(self.lay.sr64, "lnsrlo"), i64t, "lnsrlo64")
            .unwrap();
        let hi = b
            .build_int_z_extend(self.ldi(self.lay.sr64 + 1, "lnsrhi"), i64t, "lnsrhi64")
            .unwrap();
        let hs = b
            .build_left_shift(hi, i64t.const_int(32, false), "lnsrhs")
            .unwrap();
        let bits = b.build_or(hs, lo, "lnsrbits").unwrap();
        let sr = b
            .build_bit_cast(bits, f64t, "lnsr64")
            .unwrap()
            .into_float_value();
        let me = b.build_float_ext(m, f64t, "lnmse").unwrap();
        let a = b.build_float_mul(me, sr, "lnmsr").unwrap();
        let c = b
            .build_float_div(a, f64t.const_float(1000.0), "lnms")
            .unwrap();
        b.build_float_to_unsigned_int(c, i32t, "lnsmp").unwrap()
    }

    /// `cBinop_perform_op` (HvControlBinop.c), the ops `control::rt_binop` covers.
    fn bin(
        &self,
        op: crate::control::BinOp,
        f: FloatValue<'ctx>,
        k: FloatValue<'ctx>,
    ) -> FloatValue<'ctx> {
        use crate::control::BinOp as B;
        use inkwell::FloatPredicate as FP;
        let b = self.builder;
        let f32t = self.module.get_context().f32_type();
        let one = f32t.const_float(1.0);
        let zero = f32t.const_float(0.0);
        let cmp = |p: FP| {
            let c = b.build_float_compare(p, f, k, "cmp").unwrap();
            b.build_select(c, one, zero, "cmpv")
                .unwrap()
                .into_float_value()
        };
        match op {
            B::Add => b.build_float_add(f, k, "add").unwrap(),
            B::Sub => b.build_float_sub(f, k, "sub").unwrap(),
            B::Mul => b.build_float_mul(f, k, "mul").unwrap(),
            B::Div => {
                let nz = b.build_float_compare(FP::UNE, k, zero, "knz").unwrap();
                let q = b.build_float_div(f, k, "div").unwrap();
                b.build_select(nz, q, zero, "divv")
                    .unwrap()
                    .into_float_value()
            }
            B::Max => {
                build_fp_binop_intrinsic(self.module, b, f32t, "llvm.maxnum.f32", f, k, "max")
            }
            B::Min => {
                build_fp_binop_intrinsic(self.module, b, f32t, "llvm.minnum.f32", f, k, "min")
            }
            B::Lt => cmp(FP::OLT),
            B::Lte => cmp(FP::OLE),
            B::Gt => cmp(FP::OGT),
            B::Gte => cmp(FP::OGE),
            B::Eq => cmp(FP::OEQ),
            B::Neq => cmp(FP::UNE),
            // Cycle 59 (B67, `mtof` on a run-time value): HvControlBinop.c:57 `(f > 0.0f) ?
            // hv_pow_f(f, k) : 0.0f`, hv_pow_f = libm `powf` (HvUtils.h:258; D-OP1: a nobuiltin libm
            // call, as the cyclone kernels). The call is evaluated unconditionally and selected away
            // for f <= 0 (powf has no side effect the patch can observe).
            B::Pow => {
                let pos = b.build_float_compare(FP::OGT, f, zero, "powpos").unwrap();
                let p = libm_call_f32(self.module, b, f32t, "powf", &[f, k]);
                b.build_select(pos, p, zero, "powv")
                    .unwrap()
                    .into_float_value()
            }
            // Cycle 60 (B69): the rest of cBinop_perform_op (quotes queueops-cycle60 [B1] 30-58). hvcc's `(int) x` is
            // C's conversion (undefined out of range); here LLVM's DEFINED `fptosi.sat` (NaN -> 0, saturating; the
            // emcc oracle's non-trapping conversion). The C traps of hvcc (`INT_MIN / -1`, `% (int) k` with
            // (int) k = 0 but k != 0) get a defined value instead of LLVM UB: no `sdiv` / `srem` by 0 or -1 is emitted.
            B::IntDiv | B::ModBi | B::ModUni | B::Shl | B::Shr | B::BitAnd | B::BitOr => {
                let i32t = self.module.get_context().i32_type();
                let fi = self.fptosi_sat(f);
                let ik = self.fptosi_sat(k);
                let c0 = i32t.const_int(0, false);
                let c1 = i32t.const_int(1, false);
                let cm1 = i32t.const_int(u32::MAX as u64, false);
                let itof = |i: inkwell::values::IntValue<'ctx>| {
                    b.build_signed_int_to_float(i, f32t, "itof").unwrap()
                };
                let ikz = b
                    .build_int_compare(inkwell::IntPredicate::EQ, ik, c0, "ikz")
                    .unwrap();
                let ikm1 = b
                    .build_int_compare(inkwell::IntPredicate::EQ, ik, cm1, "ikm1")
                    .unwrap();
                let bad = b.build_or(ikz, ikm1, "ikbad").unwrap();
                let safe = b
                    .build_select(bad, c1, ik, "iksafe")
                    .unwrap()
                    .into_int_value();
                match op {
                    B::IntDiv => {
                        // ik = -1: the wrapping negation (C: INT_MIN / -1 traps); ik = 0: 0.
                        let q = b.build_int_signed_div(fi, safe, "idiv").unwrap();
                        let neg = b.build_int_sub(c0, fi, "ineg").unwrap();
                        let q = b
                            .build_select(ikm1, neg, q, "idivv")
                            .unwrap()
                            .into_int_value();
                        b.build_select(ikz, zero, itof(q), "idivf")
                            .unwrap()
                            .into_float_value()
                    }
                    B::ModBi => {
                        // x % -1 = x % 1 = 0.
                        let r = b.build_int_signed_rem(fi, safe, "bimod").unwrap();
                        b.build_select(ikz, zero, itof(r), "bimodf")
                            .unwrap()
                            .into_float_value()
                    }
                    B::ModUni => {
                        let r = b.build_int_signed_rem(fi, safe, "unimod").unwrap();
                        let m = b
                            .build_select(ikz, zero, itof(r), "unimodi")
                            .unwrap()
                            .into_float_value();
                        let kz = b.build_float_compare(FP::OEQ, k, zero, "kz").unwrap();
                        let m = b
                            .build_select(kz, zero, m, "unimodk")
                            .unwrap()
                            .into_float_value();
                        let neg = b.build_float_compare(FP::OLT, m, zero, "mneg").unwrap();
                        let ak = self.intr1("llvm.fabs.f32", k);
                        let mk = b.build_float_add(m, ak, "mk").unwrap();
                        b.build_select(neg, mk, m, "unimodv")
                            .unwrap()
                            .into_float_value()
                    }
                    B::Shl | B::Shr => {
                        // The count's low 5 bits (x86 `sal`/`sar` and wasm `i32.shl`/`shr_s` mask so; C UB
                        // outside 0..31).
                        let c = b.build_and(ik, i32t.const_int(31, false), "shc").unwrap();
                        let r = if op == B::Shl {
                            b.build_left_shift(fi, c, "shl").unwrap()
                        } else {
                            b.build_right_shift(fi, c, true, "shr").unwrap()
                        };
                        itof(r)
                    }
                    B::BitAnd => itof(b.build_and(fi, ik, "band").unwrap()),
                    _ => itof(b.build_or(fi, ik, "bor").unwrap()),
                }
            }
            B::LogAnd | B::LogOr => {
                let fz = b.build_float_compare(FP::OEQ, f, zero, "fz").unwrap();
                let kz = b.build_float_compare(FP::OEQ, k, zero, "kz").unwrap();
                let c = if op == B::LogAnd {
                    b.build_or(fz, kz, "land").unwrap()
                } else {
                    b.build_and(fz, kz, "lor").unwrap()
                };
                b.build_select(c, zero, one, "logv")
                    .unwrap()
                    .into_float_value()
            }
            B::Atan2 => {
                let fz = b.build_float_compare(FP::OEQ, f, zero, "fz").unwrap();
                let kz = b.build_float_compare(FP::OEQ, k, zero, "kz").unwrap();
                let both = b.build_and(fz, kz, "bothz").unwrap();
                let a = libm_call_f32(self.module, b, f32t, "atan2f", &[f, k]);
                b.build_select(both, zero, a, "atan2v")
                    .unwrap()
                    .into_float_value()
            }
        }
    }

    /// Cycle 60 (B69): `llvm.fptosi.sat.i32.f32` (defined for every f32: NaN -> 0, out of range saturates).
    fn fptosi_sat(&self, x: FloatValue<'ctx>) -> inkwell::values::IntValue<'ctx> {
        let llctx = self.module.get_context();
        let i32t = llctx.i32_type();
        let nm = "llvm.fptosi.sat.i32.f32";
        let fty = i32t.fn_type(&[llctx.f32_type().into()], false);
        let fun = self
            .module
            .get_function(nm)
            .unwrap_or_else(|| self.module.add_function(nm, fty, None));
        self.builder
            .build_call(fun, &[x.into()], "fptosi")
            .unwrap()
            .try_as_basic_value()
            .basic()
            .expect("int")
            .into_int_value()
    }

    /// Cycle 60: a one-argument f32 LLVM intrinsic (`llvm.fabs.f32`, `llvm.sqrt.f32`, `llvm.floor.f32`, ...).
    fn intr1(&self, nm: &str, x: FloatValue<'ctx>) -> FloatValue<'ctx> {
        let f32t = self.module.get_context().f32_type();
        let fty = f32t.fn_type(&[f32t.into()], false);
        let fun = self
            .module
            .get_function(nm)
            .unwrap_or_else(|| self.module.add_function(nm, fty, None));
        self.builder
            .build_call(fun, &[x.into()], "intr")
            .unwrap()
            .try_as_basic_value()
            .basic()
            .expect("float")
            .into_float_value()
    }

    /// Cycle 60 (B69): `cUnop_onMessage` (quotes queueops-cycle60 [U1] + [H1]) on a run-time f32, the ops
    /// `control::rt_unop` covers: the transcendental ones as `nobuiltin` calls to the target libm's `sinf cosf tanf
    /// atanf expf logf` (D-OP1: the functions hvcc's C calls), `fabsf sqrtf floorf ceilf` as the exact LLVM
    /// intrinsics (IEEE-exact, the same value as the libm call), `log2` / `log10` = `K * logf(f)` with hvcc's f32
    /// literals, `sqrt` / `log*` give 0 for f <= 0 (the call is evaluated and selected away, no observable effect),
    /// `wrap` = `f - floorf(f)` (libs/pd/wrap.pd [L5]). No fast-math flag (C2).
    fn un(&self, op: crate::control::UnOp, f: FloatValue<'ctx>) -> FloatValue<'ctx> {
        use crate::control::UnOp as U;
        use inkwell::FloatPredicate as FP;
        let b = self.builder;
        let f32t = self.module.get_context().f32_type();
        let zero = f32t.const_float(0.0);
        let pos = || b.build_float_compare(FP::OGT, f, zero, "upos").unwrap();
        let sel = |c, x: FloatValue<'ctx>| {
            b.build_select(c, x, zero, "uposv")
                .unwrap()
                .into_float_value()
        };
        let lib = |nm: &str| libm_call_f32(self.module, b, f32t, nm, &[f]);
        match op {
            U::Abs => self.intr1("llvm.fabs.f32", f),
            U::Sin => lib("sinf"),
            U::Cos => lib("cosf"),
            U::Tan => lib("tanf"),
            U::Atan => lib("atanf"),
            U::Exp => lib("expf"),
            U::Sqrt => {
                let c = pos();
                sel(c, self.intr1("llvm.sqrt.f32", f))
            }
            U::Log => {
                let c = pos();
                sel(c, lib("logf"))
            }
            U::Log2 | U::Log10 => {
                let c = pos();
                let kk = if op == U::Log2 {
                    crate::control::unop_k_log2()
                } else {
                    crate::control::unop_k_log10()
                };
                let l = lib("logf");
                let m = b
                    .build_float_mul(f32t.const_float(kk.into()), l, "ulogk")
                    .unwrap();
                sel(c, m)
            }
            U::Wrap => {
                let fl = self.intr1("llvm.floor.f32", f);
                b.build_float_sub(f, fl, "wrap").unwrap()
            }
            U::Floor => self.intr1("llvm.floor.f32", f),
            U::Ceil => self.intr1("llvm.ceil.f32", f),
        }
    }
}

/// Cycle 46: the run-time control queue, JIT (ctx ABI): `pdlang_process` dispatches
/// the queue head per sample; the calls equal `control::QueuePlan::run` for any
/// host partition and sample rate.
#[cfg(test)]
mod queue_delivery_tests {
    use super::*;
    use std::cell::RefCell;

    #[repr(C)]
    struct Atom {
        ty: u32,
        f: f32,
        s: *const std::os::raw::c_char,
    }

    thread_local! {
        static SEEN: RefCell<Vec<(u32, String, String)>> = const { RefCell::new(Vec::new()) };
    }

    extern "C" fn hook(
        _c: *mut u8,
        label: *const std::os::raw::c_char,
        ts: u32,
        a: *const Atom,
        n: i32,
    ) {
        let l = unsafe { std::ffi::CStr::from_ptr(label) }
            .to_string_lossy()
            .into_owned();
        let atoms = unsafe { std::slice::from_raw_parts(a, n as usize) };
        let t: Vec<String> = atoms
            .iter()
            .map(|x| match x.ty {
                0 => "bang".to_string(),
                1 => format!("{:?}", x.f),
                _ => unsafe { std::ffi::CStr::from_ptr(x.s) }
                    .to_string_lossy()
                    .into_owned(),
            })
            .collect();
        SEEN.with(|s| s.borrow_mut().push((ts, l, t.join(" "))));
    }

    fn run(pd: &str, sr: f64, total: usize, parts: &[usize]) -> Vec<(u32, String, String)> {
        use inkwell::targets::{InitializationConfig, Target};
        use inkwell::OptimizationLevel;
        Target::initialize_native(&InitializationConfig::default()).expect("native target");
        let ctx = Context::create();
        let patch = pdparse::parse_patch(pd).unwrap();
        let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch, None).expect("lowers");
        m.verify().expect("verifies");
        assert!(m.get_function("pdlang_q_run").is_some());
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit");
        let f = m
            .get_function("pdlang_host_print")
            .expect("imports the print hook");
        ee.add_global_mapping(&f, hook as *const () as usize);
        type SizeFn = unsafe extern "C" fn() -> i32;
        type InitFn = unsafe extern "C" fn(*mut u8, f64);
        type ProcFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);
        let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
        let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
        let proc_ = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.unwrap();
        let sz = unsafe { size.call() } as usize;
        let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16];
        let cp = ctxbuf.as_mut_ptr() as *mut u8;
        let mut out = vec![0f32; 2 * parts.iter().max().unwrap()];
        SEEN.with(|s| s.borrow_mut().clear());
        unsafe { init.call(cp, sr) };
        assert!(
            SEEN.with(|s| s.borrow().is_empty()),
            "nothing is printed from pdlang_init"
        );
        let (mut pos, mut k) = (0usize, 0usize);
        while pos < total {
            let c = parts[k % parts.len()].min(total - pos);
            k += 1;
            unsafe { proc_.call(cp, out.as_mut_ptr(), c as i32) };
            pos += c;
        }
        SEEN.with(|s| s.borrow().clone())
    }

    fn reference(pd: &str, sr: f64, total: u64) -> Vec<(u32, String, String)> {
        let q = crate::control::ControlPlan::build(&pdparse::parse_patch(pd).unwrap())
            .unwrap()
            .unwrap()
            .queue
            .expect("a queue plan");
        q.run(sr, total)
            .into_iter()
            .map(|(ts, l, v)| {
                let a: Vec<String> = v
                    .iter()
                    .map(|x| match x {
                        crate::control::TVal::Bang => "bang".to_string(),
                        crate::control::TVal::F(f) => format!("{:?}", f),
                        crate::control::TVal::S(s) => s.clone(),
                    })
                    .collect();
                (ts, l, a.join(" "))
            })
            .collect()
    }

    fn read(p: &str) -> String {
        std::fs::read_to_string(p).unwrap()
    }

    const HV: &str =
        "/work/crew/workspace/owl-hvcc-migration/upstream/hvcc/tests/pd/control";

    /// The JIT equals the reference (every f32 bit, `{:?}`) for test-metro / test-line /
    /// the long-render probe q5, block partitions 1024 and 1,7,64,480,13, at 48 and
    /// 44.1 kHz; the horizon bounds the trace.
    #[test]
    fn jit_equals_reference_across_partitions_and_rates() {
        let q5 = format!(
            "{}/../harness/evidence/ctlqueue-cycle46/probes/q5_free_metros_counter_line.pd",
            env!("CARGO_MANIFEST_DIR")
        );
        for (pd, total) in [
            (read(&format!("{}/test-metro.pd", HV)), 100 * 1024usize),
            (read(&format!("{}/test-line.pd", HV)), 2 * 1024),
            (read(&q5), 50 * 1024),
        ] {
            for sr in [48000.0, 44100.0] {
                let want = reference(&pd, sr, total as u64);
                assert!(!want.is_empty());
                assert_eq!(run(&pd, sr, total, &[1024]), want);
                assert_eq!(run(&pd, sr, total, &[1, 7, 64, 480, 13]), want);
            }
        }
        let m = read(&format!("{}/test-metro.pd", HV));
        assert!(
            run(&m, 48000.0, 0, &[1]).is_empty(),
            "no process call, no print"
        );
        assert_eq!(run(&m, 48000.0, 4800, &[64]).len(), 1);
        assert_eq!(run(&m, 48000.0, 4801, &[64]).len(), 2);
    }

    /// Cycle 60 (B69): the run-time binops / unops this cycle adds (mod % div << >> & | && || atan2, abs sin exp
    /// log sqrt wrap ...): the JIT's IR equals the reference machine (`control::rt_binop` / `rt_unop`) for every
    /// host partition and two sample rates, on the cycle's own probes (each value a run-time counter).
    #[test]
    fn jit_equals_reference_runtime_binops_unops() {
        for stem in [
            "p60b_runtime_mod_div_negative",
            "p60c_runtime_unops_domain_edges",
            "p60d_runtime_bitwise_logical_atan2",
            "q46_r05_runtime_unop",
        ] {
            let pd = read(&format!(
                "{}/../harness/evidence/queueops-cycle60/probes/{}.pd",
                env!("CARGO_MANIFEST_DIR"),
                stem
            ));
            for sr in [48000.0, 44100.0] {
                let want = reference(&pd, sr, 4096);
                assert!(!want.is_empty(), "{}", stem);
                assert_eq!(run(&pd, sr, 4096, &[1024]), want, "{}", stem);
                assert_eq!(run(&pd, sr, 4096, &[1, 7, 64, 480, 13]), want, "{}", stem);
            }
        }
    }
}

// Cycle 54 (B60 step 1): the host message-input entry point, JIT vs the reference machine.
#[cfg(test)]
mod host_input_tests {
    use super::*;
    use std::cell::RefCell;

    #[repr(C)]
    struct Atom {
        ty: u32,
        f: f32,
        s: *const std::os::raw::c_char,
    }

    thread_local! {
        static SEEN: RefCell<Vec<(u32, String, String)>> = const { RefCell::new(Vec::new()) };
    }

    extern "C" fn hook(
        _c: *mut u8,
        label: *const std::os::raw::c_char,
        ts: u32,
        a: *const Atom,
        n: i32,
    ) {
        let l = unsafe { std::ffi::CStr::from_ptr(label) }
            .to_string_lossy()
            .into_owned();
        let atoms = unsafe { std::slice::from_raw_parts(a, n as usize) };
        let t: Vec<String> = atoms
            .iter()
            .map(|x| match x.ty {
                0 => "bang".to_string(),
                1 => format!("{:?}", x.f),
                _ => unsafe { std::ffi::CStr::from_ptr(x.s) }
                    .to_string_lossy()
                    .into_owned(),
            })
            .collect();
        SEEN.with(|s| s.borrow_mut().push((ts, l, t.join(" "))));
    }

    type Ev = crate::control::HostEvent;

    fn events(text: &str) -> Vec<Ev> {
        let mut v = Vec::new();
        for l in text.lines() {
            let t: Vec<&str> = l.split_whitespace().collect();
            match t.first() {
                Some(&"send") => v.push(Ok((
                    u32::from_str_radix(t[1], 16).unwrap(),
                    t[2].parse().unwrap(),
                    t[3..]
                        .iter()
                        .map(|x| if *x == "?" { 0.0 } else { x.parse().unwrap() })
                        .collect(),
                ))),
                Some(&"process") => v.push(Err(t[1].parse().unwrap())),
                _ => {}
            }
        }
        v
    }

    /// JIT run: a `process n` is split into `parts` block sizes; returns (prints, send results).
    fn jit(pd: &str, ev: &[Ev], parts: &[u32]) -> (Vec<(u32, String, String)>, Vec<i32>) {
        use inkwell::targets::{InitializationConfig, Target};
        use inkwell::OptimizationLevel;
        Target::initialize_native(&InitializationConfig::default()).expect("native target");
        let ctx = Context::create();
        let patch = pdparse::parse_patch(pd).unwrap();
        let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch, None).expect("lowers");
        m.verify().expect("verifies");
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit");
        let f = m.get_function("pdlang_host_print").expect("print hook");
        ee.add_global_mapping(&f, hook as *const () as usize);
        type SizeFn = unsafe extern "C" fn() -> i32;
        type InitFn = unsafe extern "C" fn(*mut u8, f64);
        type ProcFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);
        type SendFn = unsafe extern "C" fn(*mut u8, u32, f64, *const f32, i32) -> i32;
        let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
        let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
        let proc_ = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.unwrap();
        let send = unsafe { ee.get_function::<SendFn>("pdlang_send_message") }.expect("exported");
        let sz = unsafe { size.call() } as usize;
        let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16];
        let cp = ctxbuf.as_mut_ptr() as *mut u8;
        let mut out = vec![0f32; 2 * 4096];
        SEEN.with(|s| s.borrow_mut().clear());
        unsafe { init.call(cp, 48000.0) };
        let mut rcs = Vec::new();
        let mut k = 0usize;
        for e in ev {
            match e {
                Ok((h, ms, f)) => {
                    rcs.push(unsafe { send.call(cp, *h, *ms, f.as_ptr(), f.len() as i32) })
                }
                Err(n) => {
                    let mut left = *n;
                    while left > 0 {
                        let c = parts[k % parts.len()].min(left);
                        k += 1;
                        unsafe { proc_.call(cp, out.as_mut_ptr(), c as i32) };
                        left -= c;
                    }
                }
            }
        }
        (SEEN.with(|s| s.borrow().clone()), rcs)
    }

    fn reference(pd: &str, ev: &[Ev]) -> (Vec<(u32, String, String)>, Vec<i32>) {
        let q = crate::control::ControlPlan::build(&pdparse::parse_patch(pd).unwrap())
            .unwrap()
            .unwrap()
            .queue
            .expect("a queue plan");
        let (p, rc) = q.run_host(48000.0, ev);
        let p = p
            .into_iter()
            .map(|(ts, l, v)| {
                let a: Vec<String> = v
                    .iter()
                    .map(|x| match x {
                        crate::control::TVal::Bang => "bang".to_string(),
                        crate::control::TVal::F(f) => format!("{:?}", f),
                        crate::control::TVal::S(s) => s.clone(),
                    })
                    .collect();
                (ts, l, a.join(" "))
            })
            .collect();
        (p, rc)
    }

    const MIDI: &str =
        "/work/crew/workspace/owl-hvcc-migration/upstream/hvcc/tests/pd/midi";

    /// Every test_midi vector + probes p54a-d: the JIT (prints AND send results) equals the
    /// reference, for block partitions 1024 and 1,7,64,480,13; the result codes 1 / 0 / full.
    #[test]
    fn jit_equals_reference_host_input() {
        let root = env!("CARGO_MANIFEST_DIR");
        let tm =
            std::fs::read_to_string(format!("{}/../harness/midi_test_events.txt", root)).unwrap();
        let mut cases: Vec<(String, String)> = std::fs::read_dir(MIDI)
            .unwrap()
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().map(|x| x == "pd").unwrap_or(false))
            .map(|p| (std::fs::read_to_string(&p).unwrap(), tm.clone()))
            .collect();
        assert_eq!(cases.len(), 14);
        for p in [
            "p54a_two_notein",
            "p54b_chan_filter_chain",
            "p54c_host_vs_del",
            "p54d_touch_int",
        ] {
            let b = format!("{}/../harness/evidence/midiin-cycle54/probes/{}", root, p);
            cases.push((
                std::fs::read_to_string(format!("{}.pd", b)).unwrap(),
                std::fs::read_to_string(format!("{}.events.txt", b)).unwrap(),
            ));
        }
        for (pd, evs) in &cases {
            let mut ev = events(evs);
            // result codes: an unknown hash (1), 5 floats (0)
            ev.insert(0, Ok((0x0BAD_F00D, 0.0, vec![1.0])));
            ev.insert(0, Ok((0x67E3_7CA3, 0.0, vec![1.0, 2.0, 3.0, 4.0, 5.0])));
            ev.push(Err(64));
            let want = reference(pd, &ev);
            assert_eq!(jit(pd, &ev, &[1024]), want);
            assert_eq!(jit(pd, &ev, &[1, 7, 64, 480, 13]), want);
        }
        // more than HOST_NODES pending: the 257th send returns 0, in IR as in the reference
        let pd = std::fs::read_to_string(format!("{}/test-touchin.pd", MIDI)).unwrap();
        let mut ev: Vec<Ev> = (0..crate::control::HOST_NODES + 1)
            .map(|i| Ok((0x5539_25BD, 0.0, vec![i as f32, 0.0])))
            .collect();
        ev.push(Err(2));
        let (p, rc) = jit(&pd, &ev, &[1024]);
        assert_eq!((p.clone(), rc.clone()), reference(&pd, &ev));
        assert_eq!(rc.iter().filter(|r| **r == 0).count(), 1);
        assert_eq!(p.len(), crate::control::HOST_NODES as usize); // one `pack` print per message
    }

    /// The entry point exists ONLY in a patch with a host receiver.
    #[test]
    fn send_entry_only_with_host_receivers() {
        let ctx = Context::create();
        let pd = "#N canvas 0 0 100 100 10;\n#X obj 0 0 metro 10;\n#X obj 0 30 print m;\n#X obj 0 60 loadbang;\n#X connect 0 0 1 0;\n#X connect 2 0 0 0;\n";
        let m =
            build_ctx_module_from_graph_seeded(&ctx, "t", &pdparse::parse_patch(pd).unwrap(), None)
                .unwrap();
        assert!(m.get_function("pdlang_send_message").is_none());
        assert!(m.get_function("pdlang_q_send").is_none());
    }
}

/// Cycle 55 (w1-midiout, B60 step 2): the host output import `pdlang_host_send`.
#[cfg(test)]
mod host_output_tests {
    use super::*;
    use std::cell::RefCell;

    thread_local! {
        static SEEN: RefCell<Vec<(u32, u32, Vec<f32>)>> = const { RefCell::new(Vec::new()) };
    }

    extern "C" fn send_hook(_c: *mut u8, hash: u32, ts: u32, f: *const f32, n: i32) {
        let v = unsafe { std::slice::from_raw_parts(f, n as usize) }.to_vec();
        SEEN.with(|s| s.borrow_mut().push((ts, hash, v)));
    }

    type Ev = crate::control::HostEvent;

    fn events(text: &str) -> Vec<Ev> {
        let mut v = Vec::new();
        for l in text.lines() {
            let t: Vec<&str> = l.split_whitespace().collect();
            match t.first() {
                Some(&"send") => v.push(Ok((
                    u32::from_str_radix(t[1], 16).unwrap(),
                    t[2].parse().unwrap(),
                    t[3..]
                        .iter()
                        .map(|x| if *x == "?" { 0.0 } else { x.parse().unwrap() })
                        .collect(),
                ))),
                Some(&"process") => v.push(Err(t[1].parse().unwrap())),
                _ => {}
            }
        }
        v
    }

    /// JIT run of a print-less MIDI output patch, `process n` split into `parts`.
    fn jit(pd: &str, ev: &[Ev], parts: &[u32]) -> Vec<(u32, u32, Vec<f32>)> {
        use inkwell::targets::{InitializationConfig, Target};
        use inkwell::OptimizationLevel;
        Target::initialize_native(&InitializationConfig::default()).expect("native target");
        let ctx = Context::create();
        let patch = pdparse::parse_patch(pd).unwrap();
        let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch, None).expect("lowers");
        m.verify().expect("verifies");
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit");
        let f = m
            .get_function("pdlang_host_send")
            .expect("send hook import");
        ee.add_global_mapping(&f, send_hook as *const () as usize);
        type SizeFn = unsafe extern "C" fn() -> i32;
        type InitFn = unsafe extern "C" fn(*mut u8, f64);
        type ProcFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);
        type SendFn = unsafe extern "C" fn(*mut u8, u32, f64, *const f32, i32) -> i32;
        let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
        let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
        let proc_ = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.unwrap();
        let send = unsafe { ee.get_function::<SendFn>("pdlang_send_message") }.ok();
        let sz = unsafe { size.call() } as usize;
        let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
        let cp = ctxbuf.as_mut_ptr() as *mut u8;
        let mut out = vec![0f32; 2 * 4096];
        SEEN.with(|s| s.borrow_mut().clear());
        unsafe { init.call(cp, 48000.0) };
        let mut k = 0usize;
        for e in ev {
            match e {
                Ok((h, ms, f)) => {
                    if let Some(s) = &send {
                        unsafe { s.call(cp, *h, *ms, f.as_ptr(), f.len() as i32) };
                    }
                }
                Err(n) => {
                    let mut left = *n;
                    while left > 0 {
                        let c = parts[k % parts.len()].min(left);
                        k += 1;
                        unsafe { proc_.call(cp, out.as_mut_ptr(), c as i32) };
                        left -= c;
                    }
                }
            }
        }
        SEEN.with(|s| s.borrow().clone())
    }

    fn reference(pd: &str, ev: &[Ev]) -> Vec<(u32, u32, Vec<f32>)> {
        let q = crate::control::ControlPlan::build(&pdparse::parse_patch(pd).unwrap())
            .unwrap()
            .unwrap()
            .queue
            .expect("a queue plan");
        q.run_host(48000.0, ev)
            .0
            .into_iter()
            .map(|(ts, l, v)| {
                let h = l
                    .strip_prefix(crate::control::HOST_SEND_LABEL)
                    .expect("only host sends");
                let f = v
                    .iter()
                    .map(|x| match x {
                        crate::control::TVal::F(f) => *f,
                        _ => panic!("float atoms only"),
                    })
                    .collect();
                (ts, u32::from_str_radix(h, 16).unwrap(), f)
            })
            .collect()
    }

    const MIDI_OUT: &str =
        "/work/crew/workspace/owl-hvcc-migration/upstream/hvcc/tests/pd/midi_out";

    /// Every non-skipped test_midi_out vector + probes p55a / p55b: the JIT's host output calls
    /// (ts, hash, floats) equal the reference, for block partitions 1024 and 1,7,64,480,13.
    #[test]
    fn jit_equals_reference_host_output() {
        let root = env!("CARGO_MANIFEST_DIR");
        let tm =
            std::fs::read_to_string(format!("{}/../harness/midi_test_events.txt", root)).unwrap();
        let mut cases: Vec<(String, String)> = std::fs::read_dir(MIDI_OUT)
            .unwrap()
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().map(|x| x == "pd").unwrap_or(false))
            .filter(|p| p.file_stem().unwrap() != "test-midiout")
            .map(|p| (std::fs::read_to_string(&p).unwrap(), tm.clone()))
            .collect();
        assert_eq!(cases.len(), 13);
        for p in ["p55a_two_outs_one_instant", "p55b_noteout_from_del"] {
            let b = format!("{}/../harness/evidence/midiout-cycle55/probes/{}", root, p);
            cases.push((
                std::fs::read_to_string(format!("{}.pd", b)).unwrap(),
                std::fs::read_to_string(format!("{}.events.txt", b)).unwrap(),
            ));
        }
        for (pd, evs) in &cases {
            let ev = events(evs);
            let want = reference(pd, &ev);
            assert!(!want.is_empty());
            assert_eq!(jit(pd, &ev, &[1024]), want);
            assert_eq!(jit(pd, &ev, &[1, 7, 64, 480, 13]), want);
        }
    }

    /// The import exists ONLY in a module whose patch sends to a MIDI output name; a MIDI-input-only
    /// module (cycle 54) and a print / metro module do not declare it.
    #[test]
    fn host_send_import_only_when_needed() {
        let ctx = Context::create();
        let build = |pd: &str| {
            build_ctx_module_from_graph_seeded(&ctx, "t", &pdparse::parse_patch(pd).unwrap(), None)
                .unwrap()
        };
        let m = build(&std::fs::read_to_string(format!("{}/test-noteout.pd", MIDI_OUT)).unwrap());
        assert!(m.get_function("pdlang_host_send").is_some());
        assert!(m.get_function("pdlang_host_print").is_none());
        let m = build("#N canvas 0 0 100 100 10;\n#X obj 0 0 notein;\n#X obj 0 30 print n;\n#X connect 0 0 1 0;\n");
        assert!(m.get_function("pdlang_host_send").is_none());
        let m = build("#N canvas 0 0 100 100 10;\n#X obj 0 0 metro 10;\n#X obj 0 30 print m;\n#X obj 0 60 loadbang;\n#X connect 0 0 1 0;\n#X connect 2 0 0 0;\n");
        assert!(m.get_function("pdlang_host_send").is_none());
        // a MIDI-output-only patch has no host receiver, so no pdlang_send_message either
        let m = build("#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X msg 0 30 5;\n#X obj 0 60 pgmout;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n");
        assert!(m.get_function("pdlang_host_send").is_some());
        assert!(m.get_function("pdlang_send_message").is_none());
    }
}

/// Cycle 58 (w1-hvparam, B60 step 3): host parameters through the ctx ABI.
#[cfg(test)]
mod host_param_tests {
    use super::*;
    use std::cell::RefCell;

    #[repr(C)]
    struct Atom {
        ty: u32,
        f: f32,
        s: *const std::os::raw::c_char,
    }

    /// `pdlang_param_info_t` (docs/STATE-ABI.md "Host parameters").
    #[repr(C)]
    struct Info {
        name: *const std::os::raw::c_char,
        hash: u32,
        ty: i32,
        min: f32,
        max: f32,
        def: f32,
        raw: *const std::os::raw::c_char,
        vtype: *const std::os::raw::c_char,
    }

    thread_local! {
        static SEEN: RefCell<Vec<(u32, String, String)>> = const { RefCell::new(Vec::new()) };
    }

    extern "C" fn print_hook(
        _c: *mut u8,
        label: *const std::os::raw::c_char,
        ts: u32,
        a: *const Atom,
        n: i32,
    ) {
        let l = unsafe { std::ffi::CStr::from_ptr(label) }
            .to_string_lossy()
            .into_owned();
        let atoms = unsafe { std::slice::from_raw_parts(a, n as usize) };
        let t: Vec<String> = atoms
            .iter()
            .map(|x| match x.ty {
                0 => "bang".to_string(),
                1 => format!("{:?}", x.f),
                _ => unsafe { std::ffi::CStr::from_ptr(x.s) }
                    .to_string_lossy()
                    .into_owned(),
            })
            .collect();
        SEEN.with(|s| s.borrow_mut().push((ts, l, t.join(" "))));
    }

    extern "C" fn send_hook(_c: *mut u8, hash: u32, ts: u32, f: *const f32, n: i32) {
        let v: Vec<String> = unsafe { std::slice::from_raw_parts(f, n as usize) }
            .iter()
            .map(|x| format!("{:?}", x))
            .collect();
        let l = format!("{}{:08x}", crate::control::HOST_SEND_LABEL, hash);
        SEEN.with(|s| s.borrow_mut().push((ts, l, v.join(" "))));
    }

    type Ev = crate::control::HostEvent;

    /// A param_vectors.py event list: a receiver NAME is hashed with hvcc's hash (pdlang's
    /// `hv_hash_str`, unit-tested against hvcc's constants since cycle 54).
    fn events(text: &str) -> Vec<Ev> {
        let mut v = Vec::new();
        for l in text.lines() {
            let t: Vec<&str> = l.split_whitespace().collect();
            match t.first() {
                Some(&"send") => v.push(Ok((
                    match t[1].strip_prefix("0x") {
                        Some(h) => u32::from_str_radix(h, 16).unwrap(),
                        None => crate::control::hv_hash_str(t[1]),
                    },
                    t[2].parse().unwrap(),
                    t[3..].iter().map(|x| x.parse().unwrap()).collect(),
                ))),
                Some(&"process") => v.push(Err(t[1].parse().unwrap())),
                _ => {}
            }
        }
        v
    }

    fn engine<'c>(
        ctx: &'c Context,
        pd: &str,
    ) -> (Module<'c>, inkwell::execution_engine::ExecutionEngine<'c>) {
        use inkwell::targets::{InitializationConfig, Target};
        use inkwell::OptimizationLevel;
        Target::initialize_native(&InitializationConfig::default()).expect("native target");
        let patch = pdparse::parse_patch(pd).unwrap();
        let m = build_ctx_module_from_graph_seeded(ctx, "t", &patch, None).expect("lowers");
        m.verify().expect("verifies");
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit");
        if let Some(f) = m.get_function("pdlang_host_print") {
            ee.add_global_mapping(&f, print_hook as *const () as usize);
        }
        if let Some(f) = m.get_function("pdlang_host_send") {
            ee.add_global_mapping(&f, send_hook as *const () as usize);
        }
        (m, ee)
    }

    /// JIT run: prints and host sends in one trace (their order matters); `process n` split
    /// into `parts`. Returns (trace, pdlang_send_message results).
    fn jit(pd: &str, ev: &[Ev], parts: &[u32]) -> (Vec<(u32, String, String)>, Vec<i32>) {
        let ctx = Context::create();
        let (_m, ee) = engine(&ctx, pd);
        type SizeFn = unsafe extern "C" fn() -> i32;
        type InitFn = unsafe extern "C" fn(*mut u8, f64);
        type ProcFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);
        type SendFn = unsafe extern "C" fn(*mut u8, u32, f64, *const f32, i32) -> i32;
        let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
        let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
        let proc_ = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.unwrap();
        let send = unsafe { ee.get_function::<SendFn>("pdlang_send_message") }.ok();
        let sz = unsafe { size.call() } as usize;
        let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
        let cp = ctxbuf.as_mut_ptr() as *mut u8;
        let mut out = vec![0f32; 2 * 4096];
        SEEN.with(|s| s.borrow_mut().clear());
        unsafe { init.call(cp, 48000.0) };
        let mut rcs = Vec::new();
        let mut k = 0usize;
        for e in ev {
            match e {
                Ok((h, ms, f)) => {
                    if let Some(s) = &send {
                        rcs.push(unsafe { s.call(cp, *h, *ms, f.as_ptr(), f.len() as i32) });
                    }
                }
                Err(n) => {
                    let mut left = *n;
                    while left > 0 {
                        let c = parts[k % parts.len()].min(left);
                        k += 1;
                        unsafe { proc_.call(cp, out.as_mut_ptr(), c as i32) };
                        left -= c;
                    }
                }
            }
        }
        (SEEN.with(|s| s.borrow().clone()), rcs)
    }

    fn plan(pd: &str) -> crate::control::QueuePlan {
        crate::control::ControlPlan::build(&pdparse::parse_patch(pd).unwrap())
            .unwrap()
            .unwrap()
            .queue
            .expect("a queue plan")
    }

    fn reference(pd: &str, ev: &[Ev]) -> (Vec<(u32, String, String)>, Vec<i32>) {
        let (p, rc) = plan(pd).run_host(48000.0, ev);
        let p = p
            .into_iter()
            .map(|(ts, l, v)| {
                let a: Vec<String> = v
                    .iter()
                    .map(|x| match x {
                        crate::control::TVal::Bang => "bang".to_string(),
                        crate::control::TVal::F(f) => format!("{:?}", f),
                        crate::control::TVal::S(s) => s.clone(),
                    })
                    .collect();
                (ts, l, a.join(" "))
            })
            .collect();
        (p, rc)
    }

    const PROBES: [&str; 6] = [
        "p58a_two_params_one_instant",
        "p58b_del_to_param_send",
        "p58c_owl_default_quirk",
        "p58d_digit_name_event_out",
        "p58e_heavytest_ctl",
        "p58f_unconnected_externs",
    ];

    fn probe(p: &str) -> (String, String) {
        let b = format!(
            "{}/../harness/evidence/hvparam-cycle58/probes/{}",
            env!("CARGO_MANIFEST_DIR"),
            p
        );
        (
            std::fs::read_to_string(format!("{}.pd", b)).unwrap(),
            std::fs::read_to_string(format!("{}.events.txt", b)).unwrap(),
        )
    }

    /// Every cycle-58 probe: the JIT's prints + host sends (and send results) equal the reference
    /// machine, for block partitions 1024 and 1,7,64,480,13; a bang (n = 0) reaches an @hv_event
    /// receiver; n = 0 to a float-only receiver and 5 floats are refused (0), an unknown hash is 1.
    #[test]
    fn jit_equals_reference_host_params() {
        for p in PROBES {
            let (pd, evs) = probe(p);
            let mut ev = events(&evs);
            ev.insert(0, Ok((0x0BAD_F00D, 0.0, vec![1.0])));
            ev.push(Err(64));
            let want = reference(&pd, &ev);
            assert!(!want.0.is_empty(), "{}", p);
            assert_eq!(jit(&pd, &ev, &[1024]), want, "{}", p);
            assert_eq!(jit(&pd, &ev, &[1, 7, 64, 480, 13]), want, "{}", p);
        }
        let (pd, _) = probe("p58a_two_params_one_instant");
        let a = crate::control::hv_hash_str("A");
        let b = crate::control::hv_hash_str("B");
        let ev = vec![
            Ok((a, 0.0, vec![])),
            Ok((a, 0.0, vec![1.0, 2.0, 3.0, 4.0, 5.0])),
            Ok((b, 0.0, vec![])),
            Ok((0x0BAD_F00D, 0.0, vec![])),
            Err(16),
        ];
        let (p, rc) = jit(&pd, &ev, &[16]);
        assert_eq!(rc, vec![0, 0, 1, 1]);
        assert_eq!(p, vec![(0, "B".to_string(), "bang".to_string())]);
        assert_eq!((p, rc), reference(&pd, &ev));
    }

    /// The JIT's `pdlang_param_info` returns the plan's descriptor field by field (and the count
    /// for a NULL info, hvcc's "invalid parameter index" entry past the end).
    #[test]
    fn param_info_reads_back_the_plan() {
        type InfoFn = unsafe extern "C" fn(i32, *mut Info) -> i32;
        let s = |p: *const std::os::raw::c_char| {
            unsafe { std::ffi::CStr::from_ptr(p) }
                .to_string_lossy()
                .into_owned()
        };
        for p in PROBES {
            let (pd, _) = probe(p);
            let want = plan(&pd).params;
            assert!(!want.is_empty(), "{}", p);
            let ctx = Context::create();
            let (_m, ee) = engine(&ctx, &pd);
            let f = unsafe { ee.get_function::<InfoFn>("pdlang_param_info") }.expect("exported");
            let n = unsafe { f.call(0, std::ptr::null_mut()) };
            assert_eq!(n as usize, want.len(), "{}", p);
            for (i, w) in want.iter().enumerate() {
                let mut x = Info {
                    name: std::ptr::null(),
                    hash: 0,
                    ty: -1,
                    min: f32::NAN,
                    max: f32::NAN,
                    def: f32::NAN,
                    raw: std::ptr::null(),
                    vtype: std::ptr::null(),
                };
                assert_eq!(unsafe { f.call(i as i32, &mut x) }, n);
                assert_eq!(
                    (
                        s(x.name),
                        x.hash,
                        x.ty as u32,
                        x.min.to_bits(),
                        x.max.to_bits(),
                        x.def.to_bits(),
                        s(x.raw),
                        s(x.vtype)
                    ),
                    (
                        w.name.clone(),
                        w.hash,
                        w.ptype,
                        w.min.to_bits(),
                        w.max.to_bits(),
                        w.def.to_bits(),
                        w.raw.clone(),
                        w.vtype.clone()
                    ),
                    "{} entry {}",
                    p,
                    i
                );
            }
            let mut x = Info {
                name: std::ptr::null(),
                hash: 7,
                ty: 7,
                min: 1.0,
                max: 1.0,
                def: 1.0,
                raw: std::ptr::null(),
                vtype: std::ptr::null(),
            };
            assert_eq!(unsafe { f.call(n, &mut x) }, n);
            assert_eq!(
                (s(x.name), x.hash, x.ty, x.min, s(x.raw)),
                (
                    "invalid parameter index".to_string(),
                    0,
                    0,
                    0.0,
                    String::new()
                )
            );
        }
    }

    /// `pdlang_param_info` exists ONLY in a module with an extern receive / send; a MIDI module
    /// (cycles 54 / 55: its libs' extern sends are not parameters) and a plain queue patch have none.
    #[test]
    fn param_info_only_when_needed() {
        let ctx = Context::create();
        let build = |pd: &str| {
            build_ctx_module_from_graph_seeded(&ctx, "t", &pdparse::parse_patch(pd).unwrap(), None)
                .unwrap()
        };
        let (pd, _) = probe("p58b_del_to_param_send");
        let m = build(&pd);
        assert!(m.get_function("pdlang_param_info").is_some());
        assert!(m.get_function("pdlang_host_send").is_some());
        let m = build("#N canvas 0 0 100 100 10;\n#X obj 0 0 notein;\n#X obj 0 30 print n;\n#X connect 0 0 1 0;\n");
        assert!(m.get_function("pdlang_param_info").is_none());
        let m = build("#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X msg 0 30 5;\n#X obj 0 60 pgmout;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n");
        assert!(m.get_function("pdlang_param_info").is_none());
        let m = build("#N canvas 0 0 100 100 10;\n#X obj 0 0 metro 10;\n#X obj 0 30 print m;\n#X obj 0 60 loadbang;\n#X connect 0 0 1 0;\n#X connect 2 0 0 0;\n");
        assert!(m.get_function("pdlang_param_info").is_none());
        // the render ABI never exports it
        let r = build_module_from_graph(&ctx, "r", &pdparse::parse_patch(&pd).unwrap())
            .expect("the render ABI lowers it");
        assert!(r.get_function("pdlang_param_info").is_none());
    }
}

#[cfg(test)]
mod param_signal_tests {
    //! Cycle 59 (w1-paramsig, B67): the run-time queue drives the signal graph through state cells
    //! (`harness/evidence/paramsig-cycle59/hvcc_quotes.txt` [S1]-[S4] [Q2]).
    use super::*;

    fn ir(pd: &str) -> String {
        let ctx = Context::create();
        let p = crate::pdparse::parse_patch(pd).expect("parses");
        let m = build_ctx_module_from_graph_opts(&ctx, "t", &p, None, 192_000).expect("lowers");
        let s = m.print_to_string().to_string();
        // The module borrows `ctx`: drop it before `ctx` goes (a tail expression would outlive it).
        drop(m);
        s
    }

    const HEAVYTEST_SHAPE: &str = "#N canvas 0 0 100 100 10;\n#X obj 0 0 r Osc1 @owl A;\n#X obj 0 0 *~ 2000;\n\
        #X obj 0 0 osc~;\n#X obj 0 0 r Osc3 @owl C;\n#X obj 0 0 osc~;\n#X obj 0 0 +~;\n#X obj 0 0 dac~;\n\
        #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 2 0 5 0;\n\
        #X connect 4 0 5 0;\n#X connect 5 0 6 0;\n";

    #[test]
    fn queue_cells_are_read_in_the_sample_loop_and_written_by_the_dispatch() {
        let s = ir(HEAVYTEST_SHAPE);
        assert!(s.contains("pdlang_q_run"));
        assert!(
            s.contains("%qsig.v = load float"),
            "the var read per sample"
        );
        assert!(
            s.contains("%qosc_inc.v = load i32"),
            "the osc~ increment read per sample"
        );
        // the dispatch: f * (2^32 / sr) in double, fptosi to i32.
        assert!(s.contains("two32_over_sr") && s.contains("fptosi double"));
        // the osc~ init increment stored into its queue cell by init.
        assert!(s.contains("q.oscinc"));
    }

    #[test]
    fn mtof_on_a_parameter_calls_libm_powf_nobuiltin() {
        let pd =
            "#N canvas 0 0 100 100 10;\n#X obj 0 0 r N @hv_param 0 127 60;\n#X obj 0 0 mtof;\n\
                  #X obj 0 0 osc~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                  #X connect 2 0 3 0;\n";
        let s = ir(pd);
        assert!(
            s.contains("declare float @powf(float, float)"),
            "{}",
            &s[..400.min(s.len())]
        );
        assert!(s.contains("call float @powf(") && s.contains("nobuiltin"));
        assert!(
            !s.contains("llvm.pow"),
            "no LLVM pow intrinsic (D-OP1: the libm call)"
        );
    }

    #[test]
    fn a_patch_without_the_coupling_has_no_queue_signal_reads() {
        let pd = "#N canvas 0 0 100 100 10;\n#X obj 0 0 r A @hv_param;\n#X obj 0 0 print A;\n\
                  #X obj 0 0 osc~ 3;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n";
        let s = ir(pd);
        assert!(!s.contains("qsig.v") && !s.contains("qosc_inc.v") && !s.contains("q.oscinc"));
    }

    /// Cycle 60 (B69): a run-time `sin` / `exp` / `atan2` is ONE nobuiltin libm call each (D-OP1, no LLVM sin / exp
    /// intrinsic); the int ops convert with the defined `llvm.fptosi.sat` (never a bare `fptosi`, poison out of
    /// range), and the queue drives a `sig~` / `osc~` with NO host parameter in the patch (j44's shape).
    #[test]
    fn runtime_unops_call_libm_and_int_ops_use_fptosi_sat() {
        let dir = format!(
            "{}/../harness/evidence/queueops-cycle60/probes",
            env!("CARGO_MANIFEST_DIR")
        );
        let rd = |s: &str| std::fs::read_to_string(format!("{}/{}.pd", dir, s)).unwrap();
        let e = ir(&rd("p60e_witch_ramp_sin_into_sig"));
        assert!(e.contains("call float @sinf(") && e.contains("nobuiltin"));
        assert!(!e.contains("llvm.sin"), "no LLVM sin intrinsic");
        assert!(
            e.contains("qsig.v"),
            "the queue writes the sig~ cell (no host parameter)"
        );
        let c = ir(&rd("p60c_runtime_unops_domain_edges"));
        assert!(c.contains("call float @expf(") && c.contains("call float @logf("));
        assert!(!c.contains("llvm.exp") && !c.contains("llvm.log."));
        let b = ir(&rd("p60b_runtime_mod_div_negative"));
        assert!(b.contains("llvm.fptosi.sat.i32.f32"));
        assert!(!b.contains(" fptosi float"), "no bare fptosi");
        let d = ir(&rd("p60d_runtime_bitwise_logical_atan2"));
        assert!(d.contains("call float @atan2f(") && d.contains("ashr") && d.contains("shl i32"));
        let a = ir(&rd("j44_metro_counter_into_signal"));
        assert!(a.contains("qsig.v") && a.contains("q.oscinc"));
    }
}

/// Cycle 61 (w1-adc, B66): `adc~` on the ctx ABI (quotes harness/evidence/adc-cycle61/hvcc_quotes.txt).
#[cfg(test)]
mod adc_cycle61_tests {
    use super::*;
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;

    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    type ProcInFn = unsafe extern "C" fn(*mut u8, *const f32, *mut f32, i32);
    type NumFn = unsafe extern "C" fn() -> i32;

    fn patch(t: &str) -> Patch {
        pdparse::parse_patch(t).expect("parses")
    }

    fn ctx_mod<'c>(c: &'c Context, t: &str) -> Result<Module<'c>, String> {
        build_ctx_module_from_graph_seeded(c, "pdlang_graph", &patch(t), None)
    }

    /// Run `blocks` blocks of `n` with the NON-interleaved input `inp(ch, sample)` for `nin` channels.
    fn run(
        t: &str,
        nin: usize,
        n: usize,
        blocks: usize,
        inp: &dyn Fn(usize, usize) -> f32,
    ) -> Vec<f32> {
        let c = Context::create();
        let m = ctx_mod(&c, t).expect("lowers");
        Target::initialize_native(&InitializationConfig::default()).expect("native");
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit");
        let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
        let pr = unsafe { ee.get_function::<ProcInFn>("pdlang_process_in") }.unwrap();
        let ni = unsafe { ee.get_function::<NumFn>("pdlang_num_inputs") }.unwrap();
        assert_eq!(unsafe { ni.call() } as usize, nin);
        let mut st = vec![0u128; 64];
        unsafe { init.call(st.as_mut_ptr() as *mut u8, 48000.0) };
        let mut out_all = Vec::new();
        for b in 0..blocks {
            let mut i = vec![0f32; nin * n];
            for ch in 0..nin {
                for j in 0..n {
                    i[ch * n + j] = inp(ch, b * n + j);
                }
            }
            let mut o = vec![0f32; 2 * n];
            unsafe {
                pr.call(
                    st.as_mut_ptr() as *mut u8,
                    i.as_ptr(),
                    o.as_mut_ptr(),
                    n as i32,
                )
            };
            out_all.extend_from_slice(&o);
        }
        out_all
    }

    #[test]
    fn adc_channels_rules() {
        let n = |t: &str| patch(t).nodes[0].clone();
        let one = "#N canvas 0 0 1 1 10;\n#X obj 0 0 adc~";
        assert_eq!(
            adc_channels(&n(&format!("{};\n", one))).unwrap(),
            vec![1, 2]
        );
        assert_eq!(adc_channels(&n(&format!("{} 3;\n", one))).unwrap(), vec![3]);
        assert_eq!(
            adc_channels(&n(&format!("{} 2 1;\n", one))).unwrap(),
            vec![2, 1]
        );
        assert!(adc_channels(&n(&format!("{} 1.5;\n", one)))
            .unwrap_err()
            .contains("not an integer"));
        assert!(adc_channels(&n(&format!("{} 0;\n", one)))
            .unwrap_err()
            .contains("outside 1..64"));
        // hvcc numInputBuffers = max over every adc~, connected or not ([V2] [V4], gen_c g4).
        let p = patch("#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 1;\n#X obj 0 0 dac~;\n#X obj 0 0 adc~ 4;\n#X connect 0 0 1 0;\n");
        assert_eq!(adc_num_inputs(&p).unwrap(), 4);
        let q = patch(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 1;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n",
        );
        assert_eq!(adc_num_inputs(&q).unwrap(), 0);
    }

    const PASS: &str = "#N canvas 0 0 1 1 10;\n#X obj 0 0 adc~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 0 1 1 1;\n";

    #[test]
    fn adc_ctx_exports_process_in_and_render_keeps_its_refusal() {
        let c = Context::create();
        let m = ctx_mod(&c, PASS).unwrap();
        assert!(m.get_function("pdlang_process").is_none());
        assert!(m.get_function("pdlang_process_in").is_some());
        assert!(m.get_function("pdlang_num_inputs").is_some());
        let e = build_module_from_graph_seeded(&c, "r", &patch(PASS), None)
            .err()
            .unwrap();
        assert!(e.contains("is driven by `adc~`"), "{}", e);
        // A patch without adc~ keeps the 3-argument pdlang_process and no pdlang_num_inputs.
        let m2 = ctx_mod(
            &c,
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 1;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n",
        )
        .unwrap();
        assert!(m2.get_function("pdlang_process").is_some());
        assert!(
            m2.get_function("pdlang_process_in").is_none()
                && m2.get_function("pdlang_num_inputs").is_none()
        );
        // An incoming edge into adc~ is refused (hvcc's adc has no inlet).
        let bad = "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 1;\n#X obj 0 0 adc~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
        assert!(ctx_mod(&c, bad)
            .err()
            .unwrap()
            .contains("adc~ (node 1) has an incoming connection"));
    }

    #[test]
    fn adc_passthrough_bits_and_minus_zero() {
        // L = in ch 0, R = in ch 1, through the dac~'s `x + 0.0` (-0.0 -> +0.0, [C2]); 3 blocks of 5.
        let v = |ch: usize, i: usize| {
            if i == 3 {
                -0.0
            } else {
                (ch * 100 + i) as f32 * 0.5 - 7.0
            }
        };
        let o = run(PASS, 2, 5, 3, &v);
        for b in 0..3 {
            for j in 0..5 {
                let i = b * 5 + j;
                let want = |ch: usize| (v(ch, i) + 0.0).to_bits();
                assert_eq!(o[b * 10 + j].to_bits(), want(0), "L {}", i);
                assert_eq!(o[b * 10 + 5 + j].to_bits(), want(1), "R {}", i);
            }
        }
        assert_eq!(o[3].to_bits(), 0.0f32.to_bits());
    }

    #[test]
    fn adc_channel_map_and_missing_channel_count() {
        // `adc~ 2 3` -> numInputs 3; L = channel 2, R = channel 3.
        let t = "#N canvas 0 0 1 1 10;\n#X obj 0 0 adc~ 2 3;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 0 1 1 1;\n";
        let v = |ch: usize, i: usize| (ch * 10 + i) as f32;
        let o = run(t, 3, 4, 2, &v);
        assert_eq!(&o[0..4], &[10.0, 11.0, 12.0, 13.0]);
        assert_eq!(&o[4..8], &[20.0, 21.0, 22.0, 23.0]);
        assert_eq!(&o[8..12], &[14.0, 15.0, 16.0, 17.0]);
    }

    #[test]
    fn adc_in_place_host_is_safe() {
        // c2owl passes the same buffers as input and output ([O1]): in == out must work.
        let c = Context::create();
        let m = ctx_mod(&c, "#N canvas 0 0 1 1 10;\n#X obj 0 0 adc~;\n#X obj 0 0 dac~;\n#X connect 0 1 1 0;\n#X connect 0 0 1 1;\n").unwrap();
        Target::initialize_native(&InitializationConfig::default()).expect("native");
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit");
        let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
        let pr = unsafe { ee.get_function::<ProcInFn>("pdlang_process_in") }.unwrap();
        let mut st = vec![0u128; 4];
        unsafe { init.call(st.as_mut_ptr() as *mut u8, 48000.0) };
        let mut buf: Vec<f32> = (0..8).map(|k| k as f32 + 1.0).collect();
        let p = buf.as_mut_ptr();
        unsafe { pr.call(st.as_mut_ptr() as *mut u8, p, p, 4) };
        // swapped channels, read before written per sample
        assert_eq!(buf, vec![5.0, 6.0, 7.0, 8.0, 1.0, 2.0, 3.0, 4.0]);
    }

    #[test]
    fn adc_fanin_order_is_hvcc_reduce_order() {
        // gen_c g6 (hvcc's generated C: `__hv_fma_f(-2, 0.5, I0); __hv_add_f(.., I1)`): dac~ inlet 0 <- adc~ out 0,
        // `*~ 0.5`, adc~ out 1 in file order, with the `*~` BEFORE the adc~ in object order. hvcc's reduce moves the
        // `*~`'s connection first, then the adc~'s two (outlet order): ((s*0.5 + I0) + I1), the mul fused. With
        // s = -2, I0 = 1, I1 = 1e-8: fma(-2, 0.5, 1) + 1e-8 = 1e-8, while the connect order (I0 + I1) + .. gives 0.
        let t = "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ -2;\n#X obj 0 0 *~ 0.5;\n#X obj 0 0 adc~;\n#X obj 0 0 dac~;\n#X connect 2 0 3 0;\n#X connect 1 0 3 0;\n#X connect 0 0 1 0;\n#X connect 2 1 3 0;\n";
        let o = run(t, 2, 1, 1, &|ch, _| if ch == 0 { 1.0 } else { 1e-8 });
        let want = (-2.0f32).mul_add(0.5, 1.0) + 1e-8f32 + 0.0;
        assert_eq!(o[0].to_bits(), want.to_bits());
        assert_eq!(o[0], 1e-8f32);
    }

    #[test]
    fn adc_with_static_control_part_lowers() {
        // Cycle 61: adc~ left control.rs's host-input refusal list (it has no control let).
        let t = "#N canvas 0 0 1 1 10;\n#X obj 0 0 adc~;\n#X obj 0 0 dac~;\n#X obj 0 0 loadbang;\n#X obj 0 0 print P;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n";
        let c = Context::create();
        assert!(ctx_mod(&c, t).is_ok());
    }
}

#[cfg(test)]
mod env_cycle64_tests {
    use super::*;
    use std::cell::RefCell;

    #[repr(C)]
    struct Atom {
        ty: u32,
        f: f32,
        s: *const std::os::raw::c_char,
    }

    thread_local! {
        static SEEN: RefCell<Vec<(u32, String, f32)>> = const { RefCell::new(Vec::new()) };
    }

    extern "C" fn hook(
        _c: *mut u8,
        label: *const std::os::raw::c_char,
        ts: u32,
        a: *const Atom,
        n: i32,
    ) {
        let l = unsafe { std::ffi::CStr::from_ptr(label) }
            .to_string_lossy()
            .into_owned();
        let atoms = unsafe { std::slice::from_raw_parts(a, n as usize) };
        SEEN.with(|s| s.borrow_mut().push((ts, l, atoms[0].f)));
    }

    /// JIT run of `total` samples in blocks `parts` (cycled); returns (prints, L channel).
    fn jit(pd: &str, total: u32, parts: &[u32]) -> (Vec<(u32, String, f32)>, Vec<f32>) {
        use inkwell::targets::{InitializationConfig, Target};
        use inkwell::OptimizationLevel;
        Target::initialize_native(&InitializationConfig::default()).expect("native target");
        let ctx = Context::create();
        let patch = pdparse::parse_patch(pd).unwrap();
        let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch, None).expect("lowers");
        m.verify().expect("verifies");
        assert!(
            m.get_function("pdlang_env_init0").is_some(),
            "the env~ kernels exist"
        );
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit");
        if let Some(f) = m.get_function("pdlang_host_print") {
            ee.add_global_mapping(&f, hook as *const () as usize);
        }
        type SizeFn = unsafe extern "C" fn() -> i32;
        type InitFn = unsafe extern "C" fn(*mut u8, f64);
        type ProcFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);
        let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
        let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
        let proc_ = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.unwrap();
        let sz = unsafe { size.call() } as usize;
        let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16];
        let cp = ctxbuf.as_mut_ptr() as *mut u8;
        SEEN.with(|s| s.borrow_mut().clear());
        unsafe { init.call(cp, 48000.0) };
        let mut left = total;
        let mut k = 0usize;
        let mut l = Vec::new();
        while left > 0 {
            let c = parts[k % parts.len()].min(left);
            k += 1;
            let mut out = vec![0f32; 2 * c as usize];
            unsafe { proc_.call(cp, out.as_mut_ptr(), c as i32) };
            l.extend_from_slice(&out[..c as usize]);
            left -= c;
        }
        (SEEN.with(|s| s.borrow().clone()), l)
    }

    /// sEnv HV_SIMD_NONE (quotes fire2-cycle64 [E5]-[E7]) in f32, the reference for the JIT.
    fn env_ref(x: impl Fn(usize) -> f32, total: usize, w: usize, p: usize) -> Vec<(usize, f32)> {
        let mut h: Vec<f32> = (0..w)
            .map(|i| {
                let a = ((2.0 * std::f64::consts::PI * i as f64) as f32) / ((w - 1) as f32);
                0.5f32 * (1.0f32 - a.cos())
            })
            .collect();
        let s: f32 = h.iter().fold(0.0f32, |acc, v| acc + *v);
        for v in h.iter_mut() {
            *v /= s;
        }
        let k: f32 = "4.342944819032518".parse().unwrap();
        let (mut buf, mut n, mut out) = (vec![0f32; 2 * w], 0usize, Vec::new());
        for i in 0..total {
            buf[n] = x(i) * x(i);
            n += 1;
            if n >= w {
                let mut sum = 0.0f32;
                for (hv, bv) in h.iter().zip(&buf[..w]) {
                    sum += *hv * *bv;
                }
                let db = k * sum.ln() + 100.0;
                out.push((i, if db < 0.0 { 0.0 } else { db }));
                buf.copy_within(p..n, 0);
                n -= p;
            }
        }
        out
    }

    const P64A: &str = "#N canvas 0 0 400 300 10;\n#X obj 10 10 sig~ 0.5;\n#X obj 10 50 env~;\n\
                        #X obj 10 90 print E;\n#X obj 120 90 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                        #X connect 0 0 3 0;\n";

    /// [Q1] [Q2]: the stamp is the process() call's START + 1 (blocks of 1000: 1001, 1001, 2001, 2001; blocks of 1:
    /// the completing frame + 1), the value equals the f32 reference, a message queued in the LAST frame of the
    /// render does not run inside it.
    #[test]
    fn env_stamp_is_block_start_plus_one() {
        let r = env_ref(|_| 0.5, 3000, 1024, 512);
        assert_eq!(
            r.iter().map(|x| x.0).collect::<Vec<_>>(),
            vec![1023, 1535, 2047, 2559]
        );
        let (p, _) = jit(P64A, 3000, &[1000]);
        let st: Vec<u32> = p.iter().map(|x| x.0).collect();
        assert_eq!(st, vec![1001, 1001, 2001, 2001]);
        for (k, (_, l, v)) in p.iter().enumerate() {
            assert_eq!(l, "E");
            assert_eq!(v.to_bits(), r[k].1.to_bits(), "print {}", k);
        }
        let (p1, _) = jit(P64A, 3000, &[1]);
        assert_eq!(
            p1.iter().map(|x| x.0).collect::<Vec<_>>(),
            vec![1024, 1536, 2048, 2560]
        );
        let (p7, _) = jit(P64A, 3000, &[7, 1500, 64]);
        assert_eq!(p7.len(), 4);
        // 2560 samples: the 4th window completes in frame 2559, its message would run before frame 2560
        let (pe, _) = jit(P64A, 2560, &[1024]);
        assert_eq!(pe.len(), 3);
    }

    /// [E5] window / period args on a ramp (p64b's class) and an env~ value driving a queue sig~ (p64c's class): the
    /// sig~ takes the value from the frame after the window completes; partitions agree.
    #[test]
    fn env_args_ramp_and_sig_target() {
        let ramp = "#N canvas 0 0 400 300 10;\n#X obj 10 10 loadbang;\n#X msg 10 40 1 10;\n#X obj 10 70 line~;\n\
                    #X obj 10 110 env~ 256 128;\n#X obj 10 150 print E;\n#X obj 120 150 dac~;\n#X connect 0 0 1 0;\n\
                    #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 2 0 5 0;\n";
        let (p, l) = jit(ramp, 700, &[64]);
        let r = env_ref(|i| l[i], 700, 256, 128);
        assert_eq!(p.len(), r.len());
        for (k, (_, _, v)) in p.iter().enumerate() {
            assert_eq!(v.to_bits(), r[k].1.to_bits(), "print {}", k);
        }
        let (p2, _) = jit(ramp, 700, &[1, 13, 300]);
        assert_eq!(
            p2.iter().map(|x| x.2.to_bits()).collect::<Vec<_>>(),
            p.iter().map(|x| x.2.to_bits()).collect::<Vec<_>>()
        );
        let sig = "#N canvas 0 0 400 300 10;\n#X obj 10 10 sig~ 0.5;\n#X obj 10 50 env~;\n#X obj 10 90 / 100;\n\
                   #X obj 10 130 sig~;\n#X obj 10 170 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                   #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n";
        let (_, l) = jit(sig, 1100, &[64]);
        let v = env_ref(|_| 0.5, 1100, 1024, 512)[0].1 / 100.0;
        assert_eq!(l[1023].to_bits(), 0f32.to_bits());
        assert_eq!(l[1024].to_bits(), v.to_bits());
        assert_eq!(l[1099].to_bits(), v.to_bits());
    }
}

/// Cycle 66 (w1-fm2, B74 (b)): delay lines inside a signal sub-patch in hvcc's per-graph signal order
/// (quotes harness/evidence/fm2-cycle66/hvcc_quotes.txt; probes fm2-cycle66/probes p66a-f, n66).
#[cfg(test)]
mod fm2_cycle66_tests {
    use super::*;

    const SUB_READ_FIRST: &str = "#N canvas 0 0 400 300 10;\n#X obj 10 10 sig~ 1;\n\
        #N canvas 0 0 300 200 dly 0;\n#X obj 10 10 inlet~;\n#X obj 100 60 vd~ t;\n#X obj 100 100 outlet~;\n\
        #X obj 10 60 delwrite~ t 100;\n#X obj 100 10 sig~ 0;\n#X connect 0 0 3 0;\n#X connect 4 0 1 0;\n\
        #X connect 1 0 2 0;\n#X restore 10 50 pd dly;\n#X obj 10 90 dac~;\n#X connect 0 0 1 0;\n\
        #X connect 1 0 2 0;\n#X connect 1 0 2 1;\n";
    const WRITER_IN_SUB: &str = "#N canvas 0 0 400 300 10;\n#X obj 10 10 sig~ 1;\n#X obj 150 10 sig~ 0;\n\
        #X obj 150 50 vd~ t;\n#X obj 150 90 dac~;\n#N canvas 0 0 300 200 wr 0;\n#X obj 10 10 inlet~;\n\
        #X obj 10 60 delwrite~ t 100;\n#X connect 0 0 1 0;\n#X restore 10 50 pd wr;\n#X connect 0 0 4 0;\n\
        #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n";
    const PINGPONG_SUB: &str = "#N canvas 0 0 400 300 10;\n#X obj 10 10 sig~ 1;\n\
        #N canvas 0 0 400 300 pp 0;\n#X obj 10 10 inlet~;\n#X obj 200 200 outlet~;\n\
        #X obj 10 120 delwrite~ a 100;\n#X obj 200 120 delwrite~ b 100;\n#X obj 10 160 vd~ a;\n\
        #X obj 200 160 vd~ b;\n#X obj 300 10 sig~ 0;\n#X obj 200 60 *~ 0.5;\n#X connect 0 0 2 0;\n\
        #X connect 5 0 2 0;\n#X connect 4 0 7 0;\n#X connect 7 0 3 0;\n#X connect 4 0 1 0;\n\
        #X connect 6 0 4 0;\n#X connect 6 0 5 0;\n#X restore 10 50 pd pp;\n#X obj 10 90 dac~;\n\
        #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n";

    fn parse(pd: &str) -> Patch {
        crate::pdtree::parse_patch_file("t.pd", pd).expect("parses")
    }

    /// The S5 flattening records the canvas tree: `pd dly` is canvas 1, ordinal 1 of the root.
    #[test]
    fn canvases_recorded_by_the_s5_flattening() {
        let p = parse(SUB_READ_FIRST);
        assert_eq!(p.canvases.get(&1), Some(&(0, 1)));
        assert_eq!(p.canvases.len(), 1);
        // A flat patch records none (every pre-cycle-66 Patch is unchanged).
        let flat = parse("#N canvas 0 0 100 100 10;\n#X obj 0 0 osc~ 1;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n");
        assert!(flat.canvases.is_empty());
    }

    /// [O1]-[O3] [D6] [K1]-[K4]: inside a sub-patch the outlet~ leaf (ordinal 2) is taken before the
    /// delwrite~ leaf (ordinal 3): the vd~ reads first. At the root a sub-patch writer (a kept leaf)
    /// runs before dac~ (replaced, last): the vd~ reads after.
    #[test]
    fn hv_order_per_graph() {
        let p = parse(SUB_READ_FIRST);
        let plan = DelayPlan::build(&p).expect("plans");
        let seq = plan.hv_seq.clone().expect("hv mode");
        assert_eq!(seq, vec![DelOp::Read(plan.vds[0].node), DelOp::Write(0)]);
        let p = parse(WRITER_IN_SUB);
        let plan = DelayPlan::build(&p).expect("plans");
        assert_eq!(
            plan.hv_seq.clone().expect("hv mode"),
            vec![DelOp::Write(0), DelOp::Read(plan.vds[0].node)]
        );
    }

    /// Cross-coupled lines (the pingpong2vd~ shape): both vd~ before both writes.
    #[test]
    fn hv_order_cross_coupled() {
        let p = parse(PINGPONG_SUB);
        let plan = DelayPlan::build(&p).expect("plans (a cascade is no longer refused in hv mode)");
        let seq = plan.hv_seq.clone().expect("hv mode");
        assert_eq!(seq.len(), 4);
        assert!(matches!(seq[0], DelOp::Read(_)) && matches!(seq[1], DelOp::Read(_)));
        assert!(matches!(seq[2], DelOp::Write(_)) && matches!(seq[3], DelOp::Write(_)));
    }

    /// A delay line in a sub-patch AND a signal send in the patch: refused with the cycle-66 cause;
    /// the S5 check no longer refuses the delay classes themselves, still `s~` inside a sub-patch.
    #[test]
    fn hv_mode_refusals() {
        let mixed = SUB_READ_FIRST.replace(
            "#X obj 10 90 dac~;\n",
            "#X obj 10 90 dac~;\n#X obj 200 10 s~ q;\n",
        );
        let e = DelayPlan::build(&parse(&mixed)).expect_err("refused");
        assert!(e.contains("cycle 66") && e.contains("s~"), "{}", e);
        assert!(crate::control::check_sig_subpatch(&parse(SUB_READ_FIRST)).is_ok());
        let s_in_sub = SUB_READ_FIRST.replace("delwrite~ t 100", "s~ t");
        let e = crate::control::check_sig_subpatch(&parse(&s_in_sub)).expect_err("refused");
        assert!(e.contains("order-dependent class"), "{}", e);
    }

    /// JIT the cross-coupled patch: the hand-written golden of probe p66e (hvcc native = it, measured).
    #[test]
    fn jit_cross_coupled_matches_hvcc_golden() {
        use inkwell::targets::{InitializationConfig, Target};
        use inkwell::OptimizationLevel;
        Target::initialize_native(&InitializationConfig::default()).expect("native target");
        let ctx = Context::create();
        let patch = parse(PINGPONG_SUB);
        let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch, None).expect("lowers");
        m.verify().expect("verifies");
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit");
        type SizeFn = unsafe extern "C" fn() -> i32;
        type InitFn = unsafe extern "C" fn(*mut u8, f64);
        type ProcFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);
        let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
        let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
        let proc_ = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.unwrap();
        let sz = unsafe { size.call() } as usize;
        let mut ctxbuf = vec![0u128; sz / 16 + 1];
        let cp = ctxbuf.as_mut_ptr() as *mut u8;
        unsafe { init.call(cp, 48000.0) };
        let mut out = vec![0f32; 2 * 8];
        unsafe { proc_.call(cp, out.as_mut_ptr(), 8) };
        assert_eq!(&out[..7], &[0.0, 1.0, 1.0, 1.5, 1.5, 1.75, 1.75]);
        assert_eq!(&out[8..15], &[0.0, 1.0, 1.0, 1.5, 1.5, 1.75, 1.75]);
    }
}

#[cfg(test)]
mod fm6_cycle70_tests {
    use super::*;

    const P70A: &str = include_str!(
        "../../harness/evidence/fm6-cycle70/probes/p70a_two_snaps_sub_outlet_order.pd"
    );
    const P70B: &str =
        include_str!("../../harness/evidence/fm6-cycle70/probes/p70b_nested_subs_outlet_order.pd");
    const P70C: &str =
        include_str!("../../harness/evidence/fm6-cycle70/probes/p70c_unconnected_outlet_leaf.pd");

    fn parse(pd: &str) -> Patch {
        crate::pdtree::parse_patch_file("t.pd", pd).expect("parses")
    }

    const B: usize = pdparse::SUB_BASE;

    /// The S5 flattening records every control outlet of a sub-canvas with its in-canvas sources ([O8] [O9]),
    /// connected in the parent (p70a's two) or not (p70c's outlet 2, fed by `+ 1`); a flat patch records none.
    #[test]
    fn hv_outlets_recorded() {
        let p = parse(P70A);
        // snapshot~ and no outlet~: the historical (cycle 53) flattening, so `canvases` (S5-only) stays empty
        assert!(p.canvases.is_empty());
        assert_eq!(p.hv_tree.get(&1), Some(&(0, 1)));
        assert_eq!(p.hv_outlets.get(&(B + 5)), Some(&vec![B + 4]));
        assert_eq!(p.hv_outlets.get(&(B + 6)), Some(&vec![B + 3]));
        assert_eq!(p.hv_outlets.len(), 2);
        let p = parse(P70C);
        assert_eq!(p.hv_outlets.get(&(B + 6)), Some(&vec![B + 5]));
        assert_eq!(p.hv_outlets.len(), 3);
        let flat = parse("#N canvas 0 0 100 100 10;\n#X obj 0 0 osc~ 1;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n");
        assert!(flat.hv_outlets.is_empty());
    }

    /// Rule G ([O1]-[O10]): the outlet leaves decide. p70a: outlet object 5 (sig~ 7's snapshot~) is the first leaf;
    /// p70b: the same one level up (`pd Y` before `pd X` inside `pd outer`); p70c: an UNCONNECTED outlet (object 6,
    /// via `+ 1`) puts sig~ 3's snapshot~ first -- the cycle-66 delay model refuses that shape (its `+ 1` leaf).
    #[test]
    fn snap_order_follows_outlet_leaves() {
        let p = parse(P70A);
        assert_eq!(HvGraphs::snap(&p).before(B + 4, B + 3), Ok(true));
        assert_eq!(hv_snap_order(&p, &[B + 3, B + 4]), Ok(vec![1, 0]));
        let p = parse(P70B);
        let (x, y) = (2 * B + 2, 3 * B + 2);
        assert_eq!(HvGraphs::snap(&p).before(y, x), Ok(true));
        assert_eq!(hv_snap_order(&p, &[x, y]), Ok(vec![1, 0]));
        let p = parse(P70C);
        assert_eq!(HvGraphs::snap(&p).before(B + 3, B + 4), Ok(true));
        assert_eq!(hv_snap_order(&p, &[B + 4, B + 3]), Ok(vec![1, 0]));
        assert!(HvGraphs::delay(&p).before(B + 3, B + 4).is_err());
    }

    /// The delay-line model keeps its cycle-66 texts byte for byte (HvWhat, B26).
    #[test]
    fn delay_texts_unchanged() {
        let p = parse(P70C);
        let e = HvGraphs::delay(&p).before(B + 3, B + 4).unwrap_err();
        assert_eq!(
            e,
            "`snapshot~` inside the sub-patch sends a message out of it on the path of a delay-line read / write: \
             hvcc's leaf there is the sub-patch's `outlet`, whose place in the signal order pdlang does not model \
             (B-OP3 S5, cycle 66)"
        );
        // p70a's chronos-free shape without the `+ 1`: the cycle-66 "same" text for a leaf of unknown class.
        let q = parse(
            "#N canvas 0 0 450 300 10;\n#N canvas 0 0 400 300 s 0;\n#X obj 10 10 sig~ 3;\n#X obj 10 60 snapshot~;\n\
             #X obj 200 10 sig~ 7;\n#X obj 200 60 snapshot~;\n#X obj 200 90 + 1;\n#X connect 0 0 1 0;\n\
             #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 1 0 4 1;\n#X restore 10 50 pd s;\n\
             #X obj 0 0 osc~ 1;\n#X obj 0 0 dac~;\n#X connect 1 0 2 0;\n",
        );
        assert_eq!(
            HvGraphs::delay(&q).before(B + 1, B + 3).unwrap_err(),
            "`+` ends a path through a delay-line read / write inside a signal sub-patch: whether hvcc keeps it \
             in place or re-adds it at the end of its graph (reduce) is not modelled (B-OP3 S5, cycle 66)"
        );
    }
}
