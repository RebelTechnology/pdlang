//! pdlang Slice 0 — native `osc~ -> dac~` renderer, emitted as real LLVM IR.
//!
//! This is the first actual *compilation* in pdlang: it builds the graph for
//! `test-osc.pd` (two phasor+polynomial oscillators into a stereo dac~) and
//! emits the DSP hot loop as LLVM IR via inkwell. No generated C, no Python
//! (charter G3).
//!
//! The graph walk (`build_module_from_graph` and its `_seeded` / `_opts` / ctx
//! variants) lowers whatever the parse (`pdlang_front::pdparse`) gives: every number in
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

use pdlang_control::control::{ControlPlan, CtlOp, PhasorMode};
use pdlang_front::pdparse::{self, Patch};

mod memo;
pub(in crate::lower) use memo::*;
mod signal;
#[cfg(test)]
pub(crate) use signal::is_cyclone_comparison;
pub(crate) use signal::{adc_channels, ExprSem};
pub use signal::{adc_num_inputs, queue_diag, queue_refusal_census};
pub(in crate::lower) use signal::{
    cyclone_binop, cyclone_unop, is_cyclone_bitnot, is_cyclone_trig2, BiquadState, CmpOp,
    FilterInstance, FilterKind, GateSpec, OscInstance, Signal, UnOp, PD_CFILT_WORDS, PD_FILT_WORDS,
};
mod plans;
use plans::*;
mod delay;
pub(in crate::lower) use delay::{
    pd_cap_at, pd_head_ir, pd_size_ir, pd_vd_ir, pd_writer_first, DelayPlan, PdVd, DELAY_MAX_CAP,
};
pub use delay::{DEFAULT_MAX_SR, DEFAULT_MAX_SR_ARM};
mod hv_order;
use hv_order::*;
mod resolve;
mod sendrecv;
use resolve::*;
mod filters;
use filters::*;
mod eval;
use eval::*;
mod build;
pub(crate) mod sigexpr;
pub(crate) use build::{build_ctx_module_from_graph_opts, build_module_from_graph_opts};
pub use build::{
    build_ctx_module_from_graph_seeded, build_module_from_graph, build_module_from_graph_seeded,
};
#[cfg(test)]
pub(in crate::lower) use delay::{delay_args, delread_dropped_signal_edge, vd_name};
mod rt;
use rt::*;
mod abi;
use abi::*;
mod kernels;
use kernels::*;
mod queue_init;
use queue_init::*;
mod queue_gen;
use queue_gen::*;
// Cycle 155 (w1-switch, D5): `switch~` without reblocking in libpd / pdlang mode.
mod fmt_g;
mod switch;
#[cfg(test)]
pub(crate) mod test_send;
mod unit;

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

/// Cycle 106 (B105 step 5, `-fcompat=libpd`; docs/DESIGN-compat.md "Step 5"): Pd 0.56-5's `noise~`
/// (src/d_osc.c:365-420). Per sample `out = (float)((val & 0x7fffffff) - 0x40000000) * 2^-30`,
/// then `val = val * 435898247 + 382842987` (int, wrapping). Each `noise_new` seeds
/// `x_val = (init *= 1319)` from one process-wide `static int init = 307`.
const PD_NOISE_MUL: u64 = 435_898_247;
const PD_NOISE_ADD: u64 = 382_842_987;
const PD_NOISE_SEED0: i32 = 307;
const PD_NOISE_SEED_MUL: i32 = 1319;
/// `(t_sample)(1.0 / 0x40000000)`: 2^-30, exact in f32.
const PD_NOISE_OUT_SCALE: f32 = 1.0 / 1_073_741_824.0;
/// Name of the named metadata `build.rs` adds to a pd-mode module with a `noise~`; `eval.rs`
/// lowers `noise~` on Pd's generator when it is present.
pub(crate) const PD_NOISE_MD: &str = "pdlang.pd_noise";

/// Pd's initial `x_val` for the `k`-th `noise~` (0-based) a fresh Pd process creates:
/// `307 * 1319^(k+1)` in wrapping 32-bit `int` arithmetic (d_osc.c:379-380).
pub(crate) fn pd_noise_init_state(k: usize) -> i32 {
    let mut init = PD_NOISE_SEED0;
    for _ in 0..=k {
        init = init.wrapping_mul(PD_NOISE_SEED_MUL);
    }
    init
}

/// One step of Pd's `noise_perform` (d_osc.c:392-396): the sample for state `val`, and the next state.
#[cfg(test)]
pub(crate) fn pd_noise_step(val: i32) -> (f32, i32) {
    let out = (((val & 0x7fff_ffff) - 0x4000_0000) as f32) * PD_NOISE_OUT_SCALE;
    let next = val
        .wrapping_mul(PD_NOISE_MUL as i32)
        .wrapping_add(PD_NOISE_ADD as i32);
    (out, next)
}

/// The canonical `test-osc.pd` patch (the authoritative copy lives at
/// `../owl-hvcc-migration/upstream/hvcc/tests/pd/signal/test-osc.pd`, which is
/// what `ci/run.sh` compiles). Unit-test fixture, kept
/// byte-faithful to the upstream patch.
#[cfg(test)]
pub(crate) const TEST_OSC_PD: &str = "#N canvas 643 316 211 81 10;\n\
    #X obj 23 47 dac~;\n\
    #X obj 23 21 osc~ 440;\n\
    #X obj 78 21 osc~ 880;\n\
    #X connect 1 0 0 0;\n\
    #X connect 2 0 0 1;\n";

/// The cycle-10 scalar-`*~` patch: `osc~ 440 → *~ 0.5 → dac~` (both dac~
/// inlets fed by the `*~`). hvcc compiles the SAME patch as the parity
/// reference. Now lowered through the single graph-walking pass.
#[cfg(test)]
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
#[cfg(test)]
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
#[cfg(test)]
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
#[cfg(test)]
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
#[cfg(test)]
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
#[cfg(test)]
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
#[cfg(test)]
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
#[cfg(test)]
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
#[cfg(test)]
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
#[cfg(test)]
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
#[cfg(test)]
const TEST_SIG_NOARG_PD: &str = "#N canvas 0 0 300 200 10;\n\
    #X obj 23 21 sig~;\n\
    #X obj 23 81 dac~;\n\
    #X connect 0 0 1 0;\n\
    #X connect 0 0 1 1;\n";

/// The NEW cycle-15 two-signal `max~` patch: `osc~ 440 max~ osc~ 110 → dac~`
/// (the per-sample maximum of two oscillators to both dac~ inlets). The
/// `max~` has NO creation arg — both its inlets are signals — so it lowers to
/// a two-operand `llvm.maxnum.f32` call. hvcc compiles the SAME patch
/// (`max~` → `SignalMath` max → `fmaxf` on the `HV_SIMD_NONE` path).
#[cfg(test)]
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
#[cfg(test)]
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
#[cfg(test)]
const TEST_MAX_SCALAR_PD: &str = "#N canvas 0 0 300 200 10;\n\
    #X obj 23 21 osc~ 440;\n\
    #X obj 23 51 max~ 0;\n\
    #X obj 23 81 dac~;\n\
    #X connect 0 0 1 0;\n\
    #X connect 1 0 2 0;\n\
    #X connect 1 0 2 1;\n";

/// The NEW cycle-15 scalar `min~ 0` patch: `osc~ 440 → min~ 0 → dac~`, the
/// sibling clamp (clamp the oscillator at 0 from above). hvcc compiles it.
#[cfg(test)]
const TEST_MIN_SCALAR_PD: &str = "#N canvas 0 0 300 200 10;\n\
    #X obj 23 21 osc~ 440;\n\
    #X obj 23 51 min~ 0;\n\
    #X obj 23 81 dac~;\n\
    #X connect 0 0 1 0;\n\
    #X connect 1 0 2 0;\n\
    #X connect 1 0 2 1;\n";

/// hvcc's `tests/pd/signal/test-clip.pd` (`sig~ 2 → clip~ -0.7 1.1`) with
/// the clip~ output wired to BOTH dac~ inlets so it renders (hvcc's own test
/// file leaves the outlet unconnected). Expected DC level min(2,1.1) → max(·,
/// -0.7) = 1.1.
#[cfg(test)]
const TEST_CLIP_PD: &str = "#N canvas 0 0 300 200 10;\n\
    #X obj 119 62 sig~ 2;\n\
    #X obj 119 95 clip~ -0.7 1.1;\n\
    #X obj 119 128 dac~;\n\
    #X connect 0 0 1 0;\n\
    #X connect 1 0 2 0;\n\
    #X connect 1 0 2 1;\n";

/// NEW osc~-driven clip~: the ±1 cosine crosses BOTH rails of [-0.5, 0.5].
#[cfg(test)]
const TEST_CLIP_OSC_PD: &str = "#N canvas 0 0 300 200 10;\n\
    #X obj 23 21 osc~ 440;\n\
    #X obj 23 51 clip~ -0.5 0.5;\n\
    #X obj 23 81 dac~;\n\
    #X connect 0 0 1 0;\n\
    #X connect 1 0 2 0;\n\
    #X connect 1 0 2 1;\n";

/// Two independent phasors summed: `phasor~ 440 + phasor~ 330 → +~ → dac~`.
#[cfg(test)]
const TEST_PHASOR2_PD: &str = "#N canvas 0 0 300 200 10;\n\
    #X obj 23 21 phasor~ 440;\n\
    #X obj 120 21 phasor~ 330;\n\
    #X obj 23 51 +~;\n\
    #X obj 23 81 dac~;\n\
    #X connect 0 0 2 0;\n\
    #X connect 1 0 2 1;\n\
    #X connect 2 0 3 0;\n\
    #X connect 2 0 3 1;\n";

/// hvcc's `tests/pd/signal/test-wrap.pd`, byte-for-byte (the evidence runs
/// the upstream FILE itself; this copy pins the unit tests to the same text).
#[cfg(test)]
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
#[cfg(test)]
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
#[cfg(test)]
const TEST_WRAP_OSC_PD: &str = "#N canvas 0 0 300 200 10;\n\
    #X obj 23 21 osc~ 440;\n\
    #X obj 23 61 wrap~;\n\
    #X obj 23 81 dac~;\n\
    #X connect 0 0 1 0;\n\
    #X connect 1 0 2 0;\n\
    #X connect 1 0 2 1;\n";

/// (a) `osc~ 440 → lop~ 440 → dac~` (both inlets).
#[cfg(test)]
const TEST_LOP_OSC_PD: &str = "#N canvas 0 0 300 200 10;\n\
    #X obj 23 21 osc~ 440;\n\
    #X obj 23 51 lop~ 440;\n\
    #X obj 23 81 dac~;\n\
    #X connect 0 0 1 0;\n\
    #X connect 1 0 2 0;\n\
    #X connect 1 0 2 1;\n";

/// (c) STEP: `sig~ 1 → lop~ 100 → dac~`.
#[cfg(test)]
const TEST_LOP_STEP_PD: &str = "#N canvas 0 0 300 200 10;\n\
    #X obj 23 21 sig~ 1;\n\
    #X obj 23 51 lop~ 100;\n\
    #X obj 23 81 dac~;\n\
    #X connect 0 0 1 0;\n\
    #X connect 1 0 2 0;\n\
    #X connect 1 0 2 1;\n";

/// (e) two in series: `osc~ 1000 → lop~ 500 → lop~ 500 → dac~`.
#[cfg(test)]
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
#[cfg(test)]
const TEST_LOP_FAN_PD: &str = "#N canvas 0 0 300 200 10;\n\
    #X obj 23 21 osc~ 300;\n\
    #X obj 23 51 lop~ 300;\n\
    #X obj 23 81 dac~;\n\
    #X connect 0 0 1 0;\n\
    #X connect 1 0 2 0;\n\
    #X connect 0 0 2 1;\n";

/// (c) STEP: `sig~ 1 → hip~ 100 → dac~`.
#[cfg(test)]
const TEST_HIP_STEP_PD: &str = "#N canvas 0 0 300 200 10;\n\
    #X obj 23 21 sig~ 1;\n\
    #X obj 23 51 hip~ 100;\n\
    #X obj 23 81 dac~;\n\
    #X connect 0 0 1 0;\n\
    #X connect 1 0 2 0;\n\
    #X connect 1 0 2 1;\n";

/// (a) `osc~ 440 → hip~ 440 → dac~`.
#[cfg(test)]
const TEST_HIP_OSC_PD: &str = "#N canvas 0 0 300 200 10;\n\
    #X obj 23 21 osc~ 440;\n\
    #X obj 23 51 hip~ 440;\n\
    #X obj 23 81 dac~;\n\
    #X connect 0 0 1 0;\n\
    #X connect 1 0 2 0;\n\
    #X connect 1 0 2 1;\n";

/// (e) two in series: `osc~ 1000 → hip~ 500 → hip~ 500 → dac~`.
#[cfg(test)]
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
#[cfg(test)]
const TEST_HIP_FAN_PD: &str = "#N canvas 0 0 300 200 10;\n\
    #X obj 23 21 osc~ 300;\n\
    #X obj 23 51 hip~ 300;\n\
    #X obj 23 81 dac~;\n\
    #X connect 0 0 1 0;\n\
    #X connect 1 0 2 0;\n\
    #X connect 0 0 2 1;\n";

/// (g) band-pass by composition: `osc~ 700 → lop~ 2000 → hip~ 300 → dac~`.
#[cfg(test)]
const TEST_HIP_BANDPASS_PD: &str = "#N canvas 0 0 300 200 10;\n\
    #X obj 23 21 osc~ 700;\n\
    #X obj 23 51 lop~ 2000;\n\
    #X obj 23 81 hip~ 300;\n\
    #X obj 23 111 dac~;\n\
    #X connect 0 0 1 0;\n\
    #X connect 1 0 2 0;\n\
    #X connect 2 0 3 0;\n\
    #X connect 2 0 3 1;\n";

/// hvcc's VERBATIM `tests/pd/signal/test-noise.pd` (noise~ -> both dac~ inlets).
#[cfg(test)]
const TEST_NOISE_PD: &str = "#N canvas 470 362 192 94 10;\n\
    #X obj 23 22 noise~;\n\
    #X obj 23 49 dac~;\n\
    #X connect 0 0 1 0;\n\
    #X connect 0 0 1 1;\n";

/// Two noise~, dac~ FIRST in the file, the file-second noise~ (node 3) on L
/// and the file-first noise~ (node 1, via `*~ 0.25`) on R: the graph walk
/// meets node 3 first, so slot order != file order. Seeds must follow FILE
/// order (hvcc's reduce order), not walk order.
#[cfg(test)]
const TEST_NOISE2_ASYM_PD: &str = "#N canvas 0 0 400 300 10;\n\
    #X obj 20 80 dac~;\n\
    #X obj 20 20 noise~;\n\
    #X obj 20 50 *~ 0.25;\n\
    #X obj 120 20 noise~;\n\
    #X connect 1 0 2 0;\n\
    #X connect 2 0 0 1;\n\
    #X connect 3 0 0 0;\n";

/// hvcc VERBATIM tests/pd/signal/test-send_receive.pd (dac~ inlet 1 unconnected).
#[cfg(test)]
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
#[cfg(test)]
const TEST_SEND_RECEIVE_DIRECT_PD: &str = "#N canvas 0 0 228 233 10;\n\
    #X obj 51 156 dac~;\n\
    #X obj 51 36 osc~ 440;\n\
    #X obj 51 66 *~ 0.5;\n\
    #X connect 1 0 2 0;\n\
    #X connect 2 0 0 0;\n";

/// Feedback: `phasor~ 100 -> +~` (left), `r~ fb -> +~` (right), `+~ -> *~ 0.5`,
/// `*~ -> s~ fb` and `*~ -> dac~ L`. hvcc reads `fb` before writing it.
#[cfg(test)]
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
#[cfg(test)]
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

/// Every state kind in ONE patch: osc~ (phase+inc), phasor~ (phase+inc),
/// lop~ (ym, k, b), hip~ (ym, x1, b, g), bp~ (4 cells, a1, b0, a2), noise~
/// (LCG), and a delayed s~/r~ var (feedback). 20 slots = 80 bytes.
#[cfg(test)]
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
#[cfg(test)]
const TEST_CTX_BP_OSC_PD: &str = "#N canvas 0 0 300 200 10;\n\
    #X obj 23 21 osc~ 440;\n\
    #X obj 23 51 bp~ 1000 4;\n\
    #X obj 23 81 dac~;\n\
    #X connect 0 0 1 0;\n\
    #X connect 1 0 2 0;\n\
    #X connect 1 0 2 1;\n";

#[cfg(test)]
mod tests;

/// Cycle 45: the timed event table is delivered by `pdlang_process` (JIT, ctx ABI).
#[cfg(test)]
mod timed_delivery_tests;

/// Cycle 46: the run-time control queue, JIT (ctx ABI): `pdlang_process` dispatches
/// the queue head per sample; the calls equal `control::QueuePlan::run` for any
/// host partition and sample rate.
#[cfg(test)]
mod queue_delivery_tests;

// Cycle 115 (w1-envthr, D2): env~ / threshold~ -> control under -fcompat=libpd / pdlang (Pd's rule S), JIT.
#[cfg(test)]
mod envthr_cycle115_tests;

// Cycle 120 (w1-pdvcf, D2): vcf~ under -fcompat=libpd / pdlang is Pd's sigvcf_perform, bit for bit.
#[cfg(test)]
mod pdsendrecv_cycle125_tests;
// Cycle 132 (w2-pdsigdup, D2): duplicate s~ / catch~ names and signal fan-in order under -fcompat=libpd / pdlang.
#[cfg(test)]
mod pdsigdup_cycle132_tests;
// Cycle 133 (w2-pdsnapfanin, D2): snapshot~ / threshold~ / env~ fan-in and nested fan-in in Pd's DSP chain order.
#[cfg(test)]
mod pdsnapfanin_cycle133_tests;
#[cfg(test)]
mod pdvcf_cycle120_tests;

// Cycle 121 (w1-hvqueue, B115 part 1): hvcc mode's HvMessageQueue (pool, free list, sorted list), JIT vs reference.
#[cfg(test)]
mod hvqueue_cycle121_tests;
#[cfg(test)]
mod pdclock_cycle123_tests;
#[cfg(test)]
mod pdqueue_cycle122_tests;
#[cfg(test)]
mod pdsample_cycle124_tests;

// Cycle 54 (B60 step 1): the host message-input entry point, JIT vs the reference machine.
#[cfg(test)]
mod host_input_tests;

/// Cycle 55 (w1-midiout, B60 step 2): the host output import `pdlang_host_send`.
#[cfg(test)]
mod host_output_tests;

/// Cycle 58 (w1-hvparam, B60 step 3): host parameters through the ctx ABI.
#[cfg(test)]
mod host_param_tests;

#[cfg(test)]
mod param_signal_tests;

/// Cycle 61 (w1-adc, B66): `adc~` on the ctx ABI (quotes 5d0d5ee1:harness/testdata/adc-cycle61/hvcc_quotes.txt).
#[cfg(test)]
mod adc_cycle61_tests;

#[cfg(test)]
mod env_cycle64_tests;

/// Cycle 66 (w1-fm2, B74 (b)): delay lines inside a signal sub-patch in hvcc's per-graph signal order
/// (quotes 5d0d5ee1:harness/testdata/fm2-cycle66/hvcc_quotes.txt; probes 5d0d5ee1:harness/testdata/fm2-cycle66/probes
/// p66a-f, n66).
#[cfg(test)]
mod fm2_cycle66_tests;

#[cfg(test)]
mod fm6_cycle70_tests;

/// Cycle 71 (w1-fm7, B-OP5 step 7): signal `s~` / `r~` inside a signal sub-patch in hvcc's per-graph order
/// (quotes `crates/pdlang-codegen/testdata/fm7-cycle71/hvcc_quotes.txt` [R1]-[R13]).
#[cfg(test)]
mod fm7_cycle71_tests;

/// Cycle 72 (w1-fm8, B-OP5 step 8): a SIGNAL edge into `delread~`'s inlet 0 (hvcc's control `inlet delay-ms`) is
/// dropped, the delay staying at its creation argument (quotes fm8-cycle72 [D1]-[D7]); probes p72a-c, row e72a.
#[cfg(test)]
mod fm8_cycle72_tests;

/// Cycle 84 (w1-dac, B92): several `dac~` summed into the shared output buffers in hvcc's order (quotes
/// `crates/pdlang-codegen/testdata/dac-cycle84/hvcc_quotes84.txt` M01-M17; probes dac-cycle84/probes, herr).
#[cfg(test)]
mod multi_dac_cycle84_tests;

/// Cycle 86 (w1-delay, B78 BF-24 / BF-25 / BF-7): zero-buffer inlets of samphold~ vd~ delread4~ vcf~, `else/knob`,
/// the `list APPEND` text (quotes `35ea9b65:harness/evidence/delay-cycle86/hvcc_quotes86.txt` DL01-DL35).
#[cfg(test)]
mod inletzero_cycle86_tests;

/// Cycle 91 (w1-cycbit, B78 BF-7 / BF-24 / BF-25): `bitand~` `bitor~` `bitxor~` `bitnot~`: creation arguments are unused,
/// an unconnected or message-only inlet reads hvcc's ZERO buffer (quotes `35ea9b65:harness/evidence/cycbit-cycle91/hvcc_quotes91.txt`
/// BT01-BT23).
#[cfg(test)]
mod cycbit_cycle91_tests;

/// Cycle 92 (w1-binop, B78 BF-2 / BF-5, B84 (f)): `+~` `*~` unconnected-left / `foo` / non-float-message forms, the deleted
/// `*~`, and the out-of-range lets of the cyclone bitwise objects (quotes `35ea9b65:harness/evidence/binop-cycle92/hvcc_quotes92.txt`
/// BN01-BN22).
#[cfg(test)]
mod binop_cycle92_tests;

/// Cycle 98 (w2-fma, B-OP7): `FmaPlan` replays hvcc's `reduce` (dead binops removed in object order, identity binops passed
/// through) before it counts a `*~`'s outlet connections (quotes `35ea9b65:harness/evidence/fma-cycle98/hvcc_quotes98.txt` FM01-FM10;
/// hvcc's C for 38 probes in `hvcc_c98.txt`; own rows `7b0a12d8:harness/forms/sweep-rows-fma98.txt`).
#[cfg(test)]
mod fma_cycle98_tests;

/// Cycle 99 (w1-pow, B-OP7): `pow~` lowered as hvcc lowers it (`Signal::Pow`, `llvm.pow.f32` = libm `powf`; quotes
/// `35ea9b65:harness/evidence/pow-cycle99/hvcc_quotes99.txt` PW01-PW18; hvcc's C for 33 probes in `hvcc_c99.txt`; own rows
/// `7b0a12d8:harness/forms/sweep-rows-pow99.txt`).
#[cfg(test)]
mod pow_cycle99_tests;

/// Cycle 96 (w2-delsr, B15): `s~` / `r~` / `throw~` / `catch~` beside delay lines, cascaded lines with them (quotes
/// `35ea9b65:harness/evidence/delsr-cycle96/hvcc_quotes96.txt` VS01-VS22; own rows `7b0a12d8:harness/forms/sweep-rows-delsr.txt`).
#[cfg(test)]
mod delsr_cycle96_tests;

/// Cycle 100 (w2-qin, B-OP7): `adc~` beside a control `env~` / a `metro`-driven `lop~`, and an IEM value GUI with a receive name, on the run-time
/// queue path (quotes `35ea9b65:harness/evidence/qin-cycle100/hvcc_quotes100b.txt`; own rows: the `hvfpar-q100*-hvcc` rows of `tests/cases/hvfpar.mk`,
/// `sweep-rows-qin100.txt`).
#[cfg(test)]
mod qin_cycle100_tests;

/// Cycle 84 (w1-dac, B93 / B76 (e)): threshold~'s last-sample bang waits for the next process() call; env~'s plain
/// inlet~ drops messages and an env~ with no input reads zeros (quotes dac-cycle84 M18-M32).
#[cfg(test)]
mod threshold_env_cycle84_tests;

/// Cycle 104 (w1-compat, B105 step 1): `-fcompat=libpd|hvcc` and `phasor~`'s Pd step and output rounding
/// (docs/DESIGN-compat.md).
#[cfg(test)]
mod pdphasor_cycle104_tests;

/// Cycle 105 (w1-osctab, B105 step 2): `osc~` / `cos~` on Pd's 2048-point cosine table under
/// `-fcompat=libpd` (docs/DESIGN-compat.md "Step 2").
#[cfg(test)]
mod pdosc_cycle105_tests;

/// Cycle 127 (w2-pdfma, D2): no hvcc `*~` -> `+~` fma fusion in libpd / pdlang mode (Pd's two roundings).
#[cfg(test)]
mod pdfma_cycle127_tests;
/// Cycle 126 (w1-pdoscmsg, D2): a message-driven `osc~` frequency on the run-time queue is Pd's whole
/// step in libpd mode.
#[cfg(test)]
mod pdoscmsg_cycle126_tests;

/// Cycle 106 (w3-noise, B105 step 5): `noise~` on Pd 0.56-5's generator and seeding under
/// `-fcompat=libpd` (docs/DESIGN-compat.md "Step 5").
#[cfg(test)]
mod pdnoise_cycle106_tests;

/// Cycle 107 (w1-linel, B105 step 3 part 3): `line~` rule L (Pd's block ramp) under `-fcompat=libpd`
/// (docs/DESIGN-pd-ticks.md "Step 3 as built").
#[cfg(test)]
mod pdline_cycle107_tests;
/// Cycle 109 (w1-pdprint, B105 (x)): rule P, a pd-mode `print` reports Pd's logical time
/// (docs/DESIGN-pd-ticks.md "`print` time as built").
#[cfg(test)]
mod pdprint_cycle109_tests;

// Cycle 122 (w2-pdlop, D2): lop~ / hip~ under -fcompat=libpd / pdlang are Pd's siglop / sighip, bit for bit.
#[cfg(test)]
mod pdlop_cycle122_tests;

// Cycle 129 (w3-pdsigmtof, D2): signal mtof~ / ftom~ / dbtopow~ / dbtorms~ / powtodb~ / rmstodb~ under
// -fcompat=libpd / pdlang are Pd's d_math.c perform routines, bit for bit.
#[cfg(test)]
mod pdsigmtof_cycle129_tests;

// The queue loop (`QStmt::Loop` / `QStmt::Recur`) lowered to IR, on hand-built plans.
#[cfg(test)]
mod qloop_gen_tests;
