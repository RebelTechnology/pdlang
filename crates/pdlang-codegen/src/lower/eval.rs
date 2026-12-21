//! `eval_node`: one node's per-sample lowering to IR.

use super::memo::*;
use super::sigexpr;
use super::signal::TabFeed;
use super::{
    bp_coef_key, build_fp_binop_intrinsic, build_hv_fminmax, cfilt_out1_key, cos_expansion_input,
    fabs_f32, floor_f32, libm_call_f32, log2_f32, lop_coef_key, osc_sample, pd_acoustic_f32,
    pd_bq_coef_key, pd_cos_out, pd_log_tilde_f32, pd_osc_1word_node, pd_osc_period,
    pd_osc_split_sig, pd_osc_step, pd_osc_word, pd_phase_out, pd_pow_tilde_f32, pd_step,
    pd_vcf_step, pd_vd_ir, phasor_sample_mode, unary_f32, BinRight, BiquadState, Builder, CmpOp,
    ExprSem, FilterInstance, FilterKind, FloatValue, IntPredicate, LogBase, LogClass, Module,
    OscInstance, PointerValue, QueueRt, Signal, UnOp, VdInst, C3, C5, HV_NOISE_LCG_MUL,
    HV_NOISE_OUT_SCALE, PD_COSTAB, PD_NOISE_ADD, PD_NOISE_MD, PD_NOISE_MUL, PD_NOISE_OUT_SCALE,
    TWO_PI,
};
use pdlang_front::ids::{NodeId, OutletIdx};

/// Evaluate a resolved `Signal` to an f32 value inside the inner loop, MEMOISED
/// by source node index (`cache`): a node is lowered exactly ONCE per sample and
/// its value reused by every consumer — so a shared `osc~` advances its phase
/// once, and a shared `*~` multiplies once (correct Pd dataflow). Reuses ONLY
/// the existing kernels: `osc_sample` for `osc~`, plain `build_float_mul` for
/// `*~`, plain `build_float_add` for `+~`, plain `build_float_sub` for `-~`,
/// plain `build_float_div` for `/~` (the last WRAPPED in hvcc's divide-by-zero
/// guard) — all 0 fast-math. Pure codegen — no new kernel.
#[allow(clippy::too_many_arguments)]
pub(super) fn eval_node<'ctx>(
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
    qrt: Option<&QueueRt<'ctx>>,
    cache: &mut std::collections::HashMap<MemoKey, FloatValue<'ctx>>,
) -> FloatValue<'ctx> {
    // One value per node per sample: if this node was already lowered this
    // sample, reuse it (do NOT re-advance an osc~ / re-multiply a *~).
    if let Some(v) = cache.get(&sig.memo_key()) {
        return *v;
    }
    let cx = EvalCx {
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
    };
    // One family function per group of variants, in the order of their arms. A family's early `return`
    // has already stored its value under `sig.memo_key()`; storing the same value again here changes nothing.
    let val = match sig {
        Signal::Osc(..) | Signal::Phasor(..) | Signal::Sig(..) => eval_sources(sig, cx, cache),
        Signal::Mul(..) | Signal::Add(..) | Signal::Sub(..) => eval_arith(sig, cx, cache),
        Signal::Div(..) => eval_div(sig, cx, cache),
        Signal::Max(..) | Signal::Cmp(..) | Signal::BitNot(..) | Signal::Min(..) => {
            eval_minmax_cmp(sig, cx, cache)
        }
        Signal::PdMax(..)
        | Signal::PdMin(..)
        | Signal::Pow(..)
        | Signal::PdPow(..)
        | Signal::LogBin(..)
        | Signal::Floor(..) => eval_pow_log(sig, cx, cache),
        Signal::RPole(..) => eval_rpole(sig, cx, cache),
        Signal::RZero(..) | Signal::HipGain(..) => eval_hip(sig, cx, cache),
        Signal::Noise(..) => eval_noise(sig, cx, cache),
        Signal::Biquad(..) => eval_biquad(sig, cx, cache),
        Signal::DelRead(..) | Signal::Ctl(..) | Signal::Adc(..) | Signal::VcfCoef(..) => {
            eval_seeded(sig, cx)
        }
        Signal::OscSig(..) => eval_osc_sig(sig, cx, cache),
        Signal::PhasorSig(..) => eval_phasor_sig(sig, cx, cache),
        Signal::Samphold(..) => eval_samphold(sig, cx, cache),
        Signal::VdRead(..) => eval_vd(sig, cx, cache),
        Signal::VarRead(..) | Signal::UnitOut(..) | Signal::Fma(..) => eval_var_fma(sig, cx, cache),
        Signal::PdClip(..) => eval_clip(sig, cx, cache),
        Signal::Unary(..) | Signal::Expr(..) | Signal::Fexpr(..) => eval_expr(sig, cx, cache),
        Signal::TabRead(..) | Signal::TabOsc(..) | Signal::TabPlay(..) => eval_tab(sig, cx, cache),
        Signal::TabRecv(..) => eval_tab_recv(sig, cx, cache),
        Signal::Gate(..) => eval_gate(sig, cx, cache),
        Signal::Atan2(..)
        | Signal::SqrtPos(..)
        | Signal::RSqrtRaw(..)
        | Signal::RSqrtPos(..)
        | Signal::RSqrtPd(..) => eval_sqrt(sig, cx, cache),
        Signal::RPoleSig(..) => eval_rpole_sig(sig, cx, cache),
        Signal::RZeroSig(..) => eval_rzero_sig(sig, cx, cache),
        Signal::CFilt(..) => eval_cfilt(sig, cx, cache),
    };
    cache.insert(sig.memo_key(), val);
    val
}

/// The arguments `eval_node` passes down unchanged to every node it lowers, for its family functions.
#[derive(Clone, Copy)]
struct EvalCx<'a, 'ctx> {
    module: &'a Module<'ctx>,
    builder: &'a Builder<'ctx>,
    fma_fn: inkwell::values::FunctionValue<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    oscs: &'a [OscInstance<'ctx>],
    lops: &'a [FilterInstance<'ctx>],
    noises: &'a [PointerValue<'ctx>],
    vds: &'a [VdInst<'ctx>],
    qrt: Option<&'a QueueRt<'ctx>>,
}

/// The memo of one sample's lowered nodes (`eval_node`'s `cache`).
type EvalCache<'ctx> = std::collections::HashMap<MemoKey, FloatValue<'ctx>>;

/// `osc~` and `phasor~` of a constant frequency, `sig~`.
fn eval_sources<'ctx>(
    sig: &Signal,
    cx: EvalCx<'_, 'ctx>,
    cache: &mut EvalCache<'ctx>,
) -> FloatValue<'ctx> {
    let EvalCx {
        module,
        builder,
        fma_fn,
        f32t,
        i32t,
        oscs,
        ..
    } = cx;
    match sig {
        Signal::Osc(_, i) => {
            let o = &oscs[*i];
            // A constant pdlang-mode slot may be 1-word (kernels.rs PD_OSC1_MD).
            let ow = pd_osc_1word_node(module, o.node_index);
            let run = pd_osc_runs(module, cache, ow, NodeId::from_untyped(o.node_index));
            let y = osc_sample(
                module,
                builder,
                fma_fn,
                f32t,
                i32t,
                o.phase_ptr,
                o.inc,
                ow,
                run,
                pd_osc_period(module, o.node_index),
            );
            if run {
                cache.insert(pd_tick_run_osc_key(*i), y);
            }
            y
        }
        Signal::Phasor(_, i) => {
            // `phasor~`: hvcc's `__hv_phasor_k_f` ramp — NO polynomial, NO fma.
            let o = &oscs[*i];
            phasor_sample_mode(builder, f32t, i32t, o.phase_ptr, o.inc, o.pd)
        }
        Signal::Sig(_, k) => {
            // `sig~`: a plain `ConstantFP` — the creation-arg constant, the same
            // value on every sample (and every channel). NO kernel call, NO
            // arithmetic op, 0 fast-math. This is the whole lowering: a
            // leaf constant source. hvcc's `sig~` fills the output block with
            // the same constant (`__var_k~f` with step=0, or `__hv_zero_f` when
            // k=0), so an f32 `const_float` per sample matches it exactly.
            f32t.const_float(*k as f64)
        }
        _ => unreachable!("eval_sources lowers osc~, phasor~ and sig~"),
    }
}

/// `*~`, `+~`, `-~`.
fn eval_arith<'ctx>(
    sig: &Signal,
    cx: EvalCx<'_, 'ctx>,
    cache: &mut EvalCache<'ctx>,
) -> FloatValue<'ctx> {
    let EvalCx {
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
    } = cx;
    match sig {
        Signal::Mul(_, left, right) => {
            let l = eval_node(
                left, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
            );
            match right {
                BinRight::Scalar(s) => {
                    let scalar = f32t.const_float(*s);
                    builder.build_float_mul(l, scalar, "mul").unwrap()
                }
                BinRight::Signal(rs) => {
                    let r = eval_node(
                        rs, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt,
                        cache,
                    );
                    builder.build_float_mul(l, r, "mul").unwrap()
                }
            }
        }
        Signal::Add(_, left, right) => {
            // `+~`: a plain `fadd float` (0 fast-math) — the sibling of the
            // `*~` plain fmul. Two signals, or signal×scalar, exactly like `*~`.
            let l = eval_node(
                left, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
            );
            match right {
                BinRight::Scalar(s) => {
                    let scalar = f32t.const_float(*s);
                    builder.build_float_add(l, scalar, "add").unwrap()
                }
                BinRight::Signal(rs) => {
                    let r = eval_node(
                        rs, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt,
                        cache,
                    );
                    builder.build_float_add(l, r, "add").unwrap()
                }
            }
        }
        Signal::Sub(_, left, right) => {
            // `-~`: a plain `fsub float` (0 fast-math) — `left - right`.
            // NON-COMMUTATIVE: `l` is the LEFT operand (inlet 0, minuend), the
            // scalar/second-signal the RIGHT (subtrahend). Matches hvcc's
            // `__hv_sub_f` (`bIn0 - bIn1`). No new kernel.
            let l = eval_node(
                left, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
            );
            match right {
                BinRight::Scalar(s) => {
                    let scalar = f32t.const_float(*s);
                    builder.build_float_sub(l, scalar, "sub").unwrap()
                }
                BinRight::Signal(rs) => {
                    let r = eval_node(
                        rs, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt,
                        cache,
                    );
                    builder.build_float_sub(l, r, "sub").unwrap()
                }
            }
        }
        _ => unreachable!("eval_arith lowers *~, +~ and -~"),
    }
}

/// `/~`: Pd's scalar class in the pd modes, hvcc's guarded divide otherwise.
fn eval_div<'ctx>(
    sig: &Signal,
    cx: EvalCx<'_, 'ctx>,
    cache: &mut EvalCache<'ctx>,
) -> FloatValue<'ctx> {
    let EvalCx {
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
    } = cx;
    match sig {
        Signal::Div(key, left, right) if pd_div_scalar_node(module, *key) => {
            // libpd / pdlang mode, a `/~` of Pd's scalar class ([`PD_DIV_SCALAR_MD`]): `scalarover_perform`
            // (`src/d_arithmetic.c`) takes the reciprocal of the float `g` once (`if (f) f = 1./f;`, rounded to
            // float: the same value as the float division `1.f / g` its perf8 twin takes) and multiplies every
            // sample by it, so `x / g` is `x * (1/g)`, not the correctly rounded quotient, and a `g` of 0 is a
            // multiply by 0. `g` is the creation argument or the float last sent to the right inlet (the
            // message-driven `sig~` of `insert_binop_vars`, constant over the tick).
            let l = eval_node(
                left, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
            );
            let recip = match right {
                BinRight::Scalar(s) => {
                    let g = *s as f32;
                    let inv: f32 = if g != 0.0 { 1.0 / g } else { 0.0 };
                    f32t.const_float(inv as f64)
                }
                BinRight::Signal(rs) => {
                    let g = eval_node(
                        rs, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt,
                        cache,
                    );
                    let zero = f32t.const_float(0.0);
                    let inv = builder
                        .build_float_div(f32t.const_float(1.0), g, "pdover_inv")
                        .unwrap();
                    let is_zero = builder
                        .build_float_compare(inkwell::FloatPredicate::OEQ, g, zero, "pdover_z")
                        .unwrap();
                    builder
                        .build_select(is_zero, zero, inv, "pdover_g")
                        .unwrap()
                        .into_float_value()
                }
            };
            builder.build_float_mul(l, recip, "pdover").unwrap()
        }
        Signal::Div(_, left, right) => {
            // `/~`: a plain `fdiv float` (0 fast-math) — `left / right`,
            // NON-COMMUTATIVE (`l` = inlet 0 dividend, right = divisor) — WRAPPED
            // in hvcc's divide-by-zero guard. hvcc's `__hv_div_f` scalar path
            // (`-DHV_SIMD_NONE`, what the harness compiles) is
            // `(bIn1 != 0.0f) ? (bIn0/bIn1) : 0.0f`, so a bare fdiv would diverge
            // wherever the divisor sample (an osc~ output) crosses zero. We MATCH
            // hvcc: `is_zero = (right == 0); result = select(is_zero, 0.0, l/right)`
            // (parity — matching hvcc, not inventing a guard it lacks).
            let l = eval_node(
                left, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
            );
            let r = match right {
                BinRight::Scalar(s) => f32t.const_float(*s),
                BinRight::Signal(rs) => eval_node(
                    rs, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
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
        _ => unreachable!("eval_div lowers /~"),
    }
}

/// hvcc's `max~` / `min~` and its comparison and bitwise binops.
fn eval_minmax_cmp<'ctx>(
    sig: &Signal,
    cx: EvalCx<'_, 'ctx>,
    cache: &mut EvalCache<'ctx>,
) -> FloatValue<'ctx> {
    let EvalCx {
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
    } = cx;
    match sig {
        Signal::Max(_, left, right) => {
            // `max~`: hvcc's `fmaxf(l, r)` (`__hv_max_f` → `hv_max_f` → `fmaxf`,
            // `HV_SIMD_NONE`), `l` = inlet 0, `r` = arg/inlet 1: `llvm.maxnum.f32`, or
            // on the Cortex-M4F libm's compares and selects (`build_hv_fminmax`); never
            // a bare `fcmp ogt`+`select`, which propagates NaN unlike `fmaxf`.
            let l = eval_node(
                left, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
            );
            let r = match right {
                BinRight::Scalar(s) => f32t.const_float(*s),
                BinRight::Signal(rs) => eval_node(
                    rs, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
                ),
            };
            build_hv_fminmax(module, builder, f32t, true, l, r, "max")
        }
        Signal::Cmp(_, op, left, right) => {
            // HvMath.h HV_SIMD_NONE. Comparisons: `(bIn0 OP bIn1) ? 1.0f : 0.0f`
            // (C's `<` `<=` `>` `>=` `==` are ordered, `!=` is unordered-or-unequal). Bitwise:
            // `(float) ((int) bIn0 OP (int) bIn1)` = fptosi (C's truncating cast; out of the
            // i32 range it is C UB in hvcc, poison here: not modelled), the i32 op, sitofp.
            let l = eval_node(
                left, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
            );
            let r = match right {
                BinRight::Scalar(s) => f32t.const_float(*s),
                BinRight::Signal(rs) => eval_node(
                    rs, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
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
            // `(float) hv_bit_not_i((int) bIn)` = `(float) ~((int) x)`.
            let x = eval_node(
                input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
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
            // `min~`: hvcc's `fminf(l, r)` (`__hv_min_f` → `hv_min_f` → `fminf`,
            // `HV_SIMD_NONE`), as `max~`.
            let l = eval_node(
                left, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
            );
            let r = match right {
                BinRight::Scalar(s) => f32t.const_float(*s),
                BinRight::Signal(rs) => eval_node(
                    rs, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
                ),
            };
            build_hv_fminmax(module, builder, f32t, false, l, r, "min")
        }
        _ => unreachable!("eval_minmax_cmp lowers max~, min~, the comparisons and bitwise binops"),
    }
}

/// The pd modes' `max~` / `min~`, `pow~` (both forms), `log~` and the internal floor.
fn eval_pow_log<'ctx>(
    sig: &Signal,
    cx: EvalCx<'_, 'ctx>,
    cache: &mut EvalCache<'ctx>,
) -> FloatValue<'ctx> {
    let EvalCx {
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
    } = cx;
    match sig {
        Signal::PdMax(_, left, right, nm, cell) | Signal::PdMin(_, left, right, nm, cell) => {
            // libpd's `max~` / `min~` (`Signal::PdMax`): one ordered compare and a select, its operands ordered as
            // libpd's `-ffast-math` `maxps` / `minps`: two signals `r > l ? r : l` (`r < l` for min~), a scalar right
            // operand `l > k ? l : k`, the value cell of a message-fed right inlet (`cell`) included. No libm call.
            // No fast-math flag in libpd mode; pdlang mode's `minmax-nm` (`nm`) marks the compare and the select
            // `nnan nsz`.
            let is_max = matches!(sig, Signal::PdMax(..));
            let l = eval_node(
                left, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
            );
            let (a, b) = match right {
                BinRight::Scalar(s) => (l, f32t.const_float(*s)),
                BinRight::Signal(rs) => {
                    let r = eval_node(
                        rs, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt,
                        cache,
                    );
                    if *cell {
                        (l, r)
                    } else {
                        (r, l)
                    }
                }
            };
            use inkwell::FloatPredicate as P;
            let (pred, name) = if is_max {
                (P::OGT, "pdmax")
            } else {
                (P::OLT, "pdmin")
            };
            let c = builder.build_float_compare(pred, a, b, name).unwrap();
            let v = builder
                .build_select(c, a, b, name)
                .unwrap()
                .into_float_value();
            if *nm {
                mark_nnan_nsz(&[c.as_instruction(), v.as_instruction()]);
            }
            v
        }
        Signal::Pow(_, left, right) => {
            // `pow~` = hvcc's `__hv_pow_f` HV_SIMD_NONE `*bOut = hv_pow_f(bIn0, bIn1)` = `powf(base,
            // exponent)` (HvMath.h, HvUtils.h:258), no guard on either operand: a negative base with a fractional exponent
            // is NaN, 0 ^ negative is +-inf, x ^ 0 is 1 (also for NaN). `llvm.pow.f32` is the LLVM form of `powf`;
            // `l` = inlet 0 (the base), the argument / inlet 1 the exponent. 0 fast-math, no new kernel.
            let l = eval_node(
                left, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
            );
            let r = match right {
                BinRight::Scalar(s) => f32t.const_float(*s),
                BinRight::Signal(rs) => eval_node(
                    rs, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
                ),
            };
            build_fp_binop_intrinsic(module, builder, f32t, "llvm.pow.f32", l, r, "pow")
        }
        Signal::PdPow(_, left, right) => {
            // libpd / pdlang mode `pow~` (Pd's `pow_tilde_perform` and `_scalar`): `l` = inlet 0 (the base), the argument or
            // inlet 1 the exponent; the kernel is `pd_pow_tilde_f32` (Pd's guard around a double `pow`).
            let l = eval_node(
                left, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
            );
            let r = match right {
                BinRight::Scalar(s) => f32t.const_float(*s),
                BinRight::Signal(rs) => eval_node(
                    rs, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
                ),
            };
            pd_pow_tilde_f32(module, builder, f32t, l, r)
        }
        Signal::LogBin(_, left, right, class) => {
            // libpd / pdlang mode `log~` (Pd's `log_tilde_perform` / `_scalar` / `_reversescalar`): `l` = the value (inlet 0),
            // the argument or the right inlet the base; the kernel is `pd_log_tilde_f32`.
            let l = eval_node(
                left, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
            );
            let base = match (right, class) {
                (BinRight::Scalar(s), _) => LogBase::Const(*s as f32),
                (BinRight::Signal(rs), LogClass::Scalar) => LogBase::Scalar(eval_node(
                    rs, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
                )),
                (BinRight::Signal(rs), LogClass::Vector) => LogBase::Vector(eval_node(
                    rs, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
                )),
                (BinRight::Signal(rs), LogClass::Reverse) => LogBase::Reverse(eval_node(
                    rs, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
                )),
            };
            pd_log_tilde_f32(module, builder, f32t, l, base)
        }
        Signal::Floor(_, input) => {
            // Internal unary floor (wrap~'s inner `__floor~f`): a call to the
            // `llvm.floor.f32` intrinsic = hvcc's `floorf` (HV_SIMD_NONE). The
            // input is memoised, so when wrap~'s `-~` already lowered it this
            // sample, this is a cache hit (no second phasor~ advance). 0 fast-math.
            let x = eval_node(
                input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
            );
            floor_f32(module, builder, f32t, x)
        }
        _ => unreachable!("eval_pow_log lowers pd max~ / min~, pow~, log~ and floor"),
    }
}

/// `lop~` and hip~'s inner one-pole (hvcc's `__hv_rpole_f`, Pd's lop~).
fn eval_rpole<'ctx>(
    sig: &Signal,
    cx: EvalCx<'_, 'ctx>,
    cache: &mut EvalCache<'ctx>,
) -> FloatValue<'ctx> {
    let EvalCx {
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
    } = cx;
    match sig {
        Signal::RPole(_, slot, input) => {
            // lop~ = `*~ k` folded into hvcc's `__hv_rpole_f` (HV_SIMD_NONE):
            //   g = x * k;  y = g - b * ym;  ym = y;
            // `x * k` keeps hvcc's operand order (`__hv_mul_f(signal, k)`), and
            // `b * ym` is `bIn1 * o->ym`. Plain fmul/fmul/fsub — NO fma
            // contraction and NO fast-math flags: hvcc's C is compiled at
            // -O2 -std=c11/c++11 (ISO => -ffp-contract=off) on baseline x86-64.
            // Exactly ONE load and ONE store of this lop~'s state slot per
            // sample; the whole node is memoised by the lop~ index, so a fanned
            // lop~ output updates its state once.
            let x = eval_node(
                input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
            );
            let l = &lops[*slot];
            if l.kind == FilterKind::PdLop {
                // Pd's lop~. A queue-driven cutoff (the scalar inlet's value, which the
                // pd-mode queue changes only at tick starts) gives this block's coef; else the init-time constants.
                let k = l.k.expect("pd lop~ slot has k");
                let (coef, fb) = match cache.get(&lop_coef_key(*slot, 1)).copied() {
                    Some(hz) => {
                        let c = pd_lop_coef(builder, f32t, hz, k, "pdlop_coef");
                        let fb = builder
                            .build_float_sub(f32t.const_float(1.0), c, "pdlop_fb")
                            .unwrap();
                        (c, fb)
                    }
                    None => (k, l.g.expect("constant pd lop~ slot has 1 - coef")),
                };
                // libpd / pdlang mode: a lowered `clear` (its count carrier; the seen count is word 2).
                if let Some(n) = sig.memo_key().as_node() {
                    sigmeth_clear(
                        module,
                        builder,
                        f32t,
                        i32t,
                        cache,
                        NodeId::from_untyped(n),
                        0,
                        l.ym_ptr,
                        "pdlop_m",
                    );
                }
                return {
                    let blk = sig.memo_key().as_node().map_or(PD_FILT_BLOCK, |n| {
                        pd_filt_period(module, NodeId::from_untyped(n))
                    });
                    let run = pd_tick_run(cache) && blk == PD_FILT_BLOCK;
                    let y = pd_lop_step(builder, f32t, i32t, l.ym_ptr, x, coef, fb, run, blk);
                    if run {
                        cache.insert(pd_tick_run_slot_key(*slot), y);
                    }
                    cache.insert(sig.memo_key(), y);
                    y
                };
            }
            // lop~ folds its `*~ k` here (`k = Some`); hip~'s RPole input is the
            // raw x (`k = None`, hvcc wires inlet~ straight into __rpole~f). SSA
            // names keep lop~'s `lop_*` so its emitted IR is byte-identical.
            let p = rpole_prefix(l.kind);
            let g = match l.k {
                // Rule D: a queue-driven lop~ reads k (and b below) loaded this sample.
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
        _ => unreachable!("eval_rpole lowers lop~'s one-pole"),
    }
}

/// The value-name prefix of an hvcc-mode one-pole's slot: `lop~`'s or hip~'s.
fn rpole_prefix(kind: FilterKind) -> &'static str {
    match kind {
        FilterKind::Lop => "lop",
        FilterKind::Hip => "hip",
        FilterKind::Bp | FilterKind::PdBp => {
            unreachable!("bp~ slots are lowered by Signal::Biquad")
        }
        FilterKind::RPoleSig
        | FilterKind::RZeroSig
        | FilterKind::RZeroRevSig
        | FilterKind::PdRPole => {
            unreachable!("user rpole~/rzero~ slots are lowered by RPoleSig/RZeroSig")
        }
        FilterKind::BiquadArgs
        | FilterKind::PdBiquad
        | FilterKind::CPole
        | FilterKind::CZero
        | FilterKind::CZeroRev
        | FilterKind::PdCPole
        | FilterKind::PdCZero
        | FilterKind::PdCZeroRev
        | FilterKind::Vcf
        | FilterKind::PdVcf
        | FilterKind::PdSlop
        | FilterKind::PdLopSig => {
            unreachable!(
                        "biquad~/cpole~/czero~/vcf~/slop~/signal-cutoff lop~ slots are lowered by Biquad/CFilt"
                    )
        }
        FilterKind::Samphold => {
            unreachable!("samphold~ slots are lowered by Signal::Samphold")
        }
        FilterKind::PdFexpr => unreachable!("fexpr~ slots are lowered by Signal::Fexpr"),
        FilterKind::PdTab => unreachable!("table slots are read by Signal::TabRead"),
        FilterKind::PdTabOsc => {
            unreachable!("tabosc4~ slots are lowered by Signal::TabOsc")
        }
        FilterKind::PdTabPlay => {
            unreachable!("tabplay~ slots are lowered by Signal::TabPlay")
        }
        FilterKind::PdLop | FilterKind::PdHip => {
            unreachable!("pd lop~ is lowered above; pd hip~ by Signal::HipGain")
        }
    }
}

/// hip~'s inner `rzero~` and its output gain (Pd's hip~ in the pd modes).
fn eval_hip<'ctx>(
    sig: &Signal,
    cx: EvalCx<'_, 'ctx>,
    cache: &mut EvalCache<'ctx>,
) -> FloatValue<'ctx> {
    let EvalCx {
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
    } = cx;
    match sig {
        Signal::RZero(_, slot, input) => {
            // hip~'s inner `rzero~` (a = 1), hvcc `__hv_del1_f` HV_SIMD_NONE:
            //   d = o->x; o->x = x;  then  z = x - d * 1.0f
            // Exactly ONE load and ONE store of the delay slot per sample (the
            // node is memoised). `* 1.0f` omitted: exact identity (see Signal doc).
            let x = eval_node(
                input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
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
                input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
            );
            let l = &lops[*slot];
            if l.kind == FilterKind::PdHip {
                // Pd's hip~ on the raw input `z`. A queue-driven cutoff's coef is sighip_ft1's
                // from the cell (changed only at tick starts, so equal to the coef the block start read); else the
                // init-time constants.
                // libpd / pdlang mode: a lowered `ft1` / right-inlet cutoff (its `HipFc` carrier, whose value is the
                // cutoff: sighip_ft1's coef is taken from it as from a queue-driven cell) and `clear` (its count
                // carrier; the seen count is word 2).
                let cs = sig
                    .memo_key()
                    .as_node()
                    .and_then(|n| sigmeth_md(module, NodeId::from_untyped(n)))
                    .map(|(cs, _)| cs);
                let fc_c = cs
                    .as_ref()
                    .and_then(|cs| carrier_value(cache, cs.first().copied().flatten()));
                let k = l.k.expect("pd hip~ slot has k");
                // A run copy whose header found the coefficient below 1 (`hip_fast_key`) steps the filter alone with
                // the header's coefficient and gain; any other sample tests `coef < 1` itself and records the
                // cutoff its coefficient is made from (`hip_step_key`, `hip_cut_key`) for the run's header.
                let fast = cache
                    .get(&hip_fast_key(*slot, 0))
                    .copied()
                    .zip(cache.get(&hip_fast_key(*slot, 1)).copied());
                let hz = fc_c.or(cache.get(&lop_coef_key(*slot, 1)).copied());
                let (coef, normal) = match (fast, hz) {
                    (Some(cn), _) => cn,
                    (None, Some(hz)) => {
                        let c = pd_hip_coef(builder, f32t, hz, k, "pdhip_coef");
                        (c, pd_hip_normal(builder, f32t, c, "pdhip_normal"))
                    }
                    (None, None) => (k, l.g.expect("constant pd hip~ slot has normal")),
                };
                if fast.is_none() {
                    cache.insert(hip_step_key(*slot), k);
                    if let Some(hz) = hz {
                        cache.insert(hip_cut_key(*slot), hz);
                    }
                }
                if let Some(n) = sig.memo_key().as_node() {
                    sigmeth_clear(
                        module,
                        builder,
                        f32t,
                        i32t,
                        cache,
                        NodeId::from_untyped(n),
                        1,
                        l.ym_ptr,
                        "pdhip_m",
                    );
                }
                let run = pd_tick_run(cache);
                let y = match fast {
                    Some(_) => pd_hip_step_lt1(builder, f32t, i32t, l.ym_ptr, z, coef, normal, run),
                    None => pd_hip_step(builder, f32t, i32t, l.ym_ptr, z, coef, normal, run),
                };
                if run {
                    cache.insert(pd_tick_run_slot_key(*slot), y);
                }
                cache.insert(sig.memo_key(), y);
                return y;
            }
            let g = lops[*slot]
                .g
                .expect("HipGain slot must be a hip~ slot with a gain");
            // Rule D: a queue-driven hip~ reads g loaded this sample.
            let g = cache.get(&lop_coef_key(*slot, 0)).copied().unwrap_or(g);
            builder.build_float_mul(z, g, "hip_out").unwrap()
        }
        _ => unreachable!("eval_hip lowers hip~'s rzero~ and gain"),
    }
}

/// `noise~`: Pd's generator in the pd modes, hvcc's LCG otherwise.
fn eval_noise<'ctx>(
    sig: &Signal,
    cx: EvalCx<'_, 'ctx>,
    cache: &mut EvalCache<'ctx>,
) -> FloatValue<'ctx> {
    let EvalCx {
        module,
        builder,
        f32t,
        i32t,
        noises,
        ..
    } = cx;
    match sig {
        Signal::Noise(key, slot) => {
            // hvcc noise~ (HV_SIMD_NONE): `__hv_mul_i` = `bIn0 * bIn1` on `int`
            // (wrapping two's-complement — a plain LLVM `mul`, no nsw/nuw),
            // `__hv_cast_if` = `(float) bIn` (`sitofp`, round-to-nearest),
            // `__hv_mul_f` by the k-rate constant 4.65661e-10f; then `vario`
            // writes the multiplied state back. ONE load + ONE store per sample
            // (memoised by node index). No fast-math, no fma.
            let x = noises[*slot];
            // libpd / pdlang mode: a lowered `seed` (its carriers; the seen count is word 1 of the state).
            if let Some(n) = key.as_node() {
                sigmeth_seed(
                    module,
                    builder,
                    f32t,
                    i32t,
                    cache,
                    NodeId::from_untyped(n),
                    x,
                );
            }
            let s = builder
                .build_load(i32t, x, "noise_s")
                .unwrap()
                .into_int_value();
            if module.get_global_metadata_size(PD_NOISE_MD) > 0 {
                // -fcompat=libpd: Pd's d_osc.c noise_perform (lines 392-396):
                //   out = (float)((val & 0x7fffffff) - 0x40000000) * 2^-30   (sitofp rounds to nearest)
                //   val = val * 435898247 + 382842987                        (int, wrapping)
                // The sample is taken from the state BEFORE the update (hvcc's after it).
                let m = builder
                    .build_and(s, i32t.const_int(0x7fff_ffff, false), "pdnoise_m")
                    .unwrap();
                let d = builder
                    .build_int_sub(m, i32t.const_int(0x4000_0000, false), "pdnoise_d")
                    .unwrap();
                let f = builder
                    .build_signed_int_to_float(d, f32t, "pdnoise_f")
                    .unwrap();
                let out = builder
                    .build_float_mul(
                        f,
                        f32t.const_float(PD_NOISE_OUT_SCALE as f64),
                        "pdnoise_out",
                    )
                    .unwrap();
                let mul = builder
                    .build_int_mul(s, i32t.const_int(PD_NOISE_MUL, false), "pdnoise_mul")
                    .unwrap();
                let next = builder
                    .build_int_add(mul, i32t.const_int(PD_NOISE_ADD, false), "pdnoise_next")
                    .unwrap();
                builder.build_store(x, next).unwrap();
                cache.insert(sig.memo_key(), out);
                return out;
            }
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
        _ => unreachable!("eval_noise lowers noise~"),
    }
}

/// `bp~` and `biquad~` (the pd modes' kernels, or hvcc's `__hv_biquad_k_f`).
fn eval_biquad<'ctx>(
    sig: &Signal,
    cx: EvalCx<'_, 'ctx>,
    cache: &mut EvalCache<'ctx>,
) -> FloatValue<'ctx> {
    let EvalCx {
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
    } = cx;
    match sig {
        Signal::Biquad(key, slot, input) => {
            let ni = &key.expect_node();
            // bp~ = hvcc `__hv_biquad_k_f` HV_SIMD_NONE, C left-to-right:
            //   y = ((((b0*x + b1*xm1) + b2*xm2) - a1*ym1) - a2*ym2)
            //   xm2 = xm1; xm1 = x; ym2 = ym1; ym1 = y;
            // Five plain fmul, two fadd, two fsub — NO fma contraction, NO
            // fast-math flags (hvcc's C is -O2 ISO => -ffp-contract=off).
            // Exactly four loads + four stores of this bp~'s cells per sample;
            // the node is memoised by the bp~ index, so a fanned bp~ updates once.
            let x = eval_node(
                input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
            );
            let q = lops[*slot]
                .bq
                .as_ref()
                .expect("Biquad slot must be a bp~ slot with biquad state");
            if lops[*slot].kind == FilterKind::PdBiquad {
                // libpd / pdlang mode: a lowered `set` / `clear` (`sigbiquad_set`: `last` and `prev` take its two
                // value carriers; the seen count is word 1 of the `last` cell).
                if let Some((cs, _)) = sigmeth_md(module, NodeId::from_untyped(*ni)) {
                    let at = |r: usize| cs.get(r).copied().flatten();
                    let seen = pd_osc_word(builder, i32t, q.xm1, 1, "pdbq_seenp");
                    sigmeth_apply(
                        builder,
                        f32t,
                        cache,
                        at(0),
                        seen,
                        &[(at(1), q.xm1), (at(2), q.xm2)],
                        "pdbq_m",
                    );
                }
                pd_biquad_sample(builder, f32t, i32t, q, NodeId::from_untyped(*ni), x, cache)
            } else if lops[*slot].kind == FilterKind::PdBp {
                // `ft1` / `ft2` and floats into the fc / q inlets, when their carriers hold them.
                sigmeth_bp_coefs(
                    module,
                    builder,
                    f32t,
                    &lops[*slot],
                    NodeId::from_untyped(*ni),
                    cache,
                );
                // A lowered `clear` (its count carrier, r 2; the seen count is the `ym2` cell).
                sigmeth_clear_words(
                    module,
                    builder,
                    f32t,
                    cache,
                    NodeId::from_untyped(*ni),
                    2,
                    q.ym2,
                    &[q.xm1, q.xm2],
                    "pdbp_c",
                );
                let run = pd_tick_run(cache);
                let y = pd_bp_sample(
                    builder,
                    f32t,
                    i32t,
                    q,
                    NodeId::from_untyped(*ni),
                    x,
                    cache,
                    run,
                );
                if run {
                    cache.insert(pd_tick_run_slot_key(*slot), y);
                }
                y
            } else {
                // A queue-driven bp~ reads b0 a1 a2 loaded this sample (emit_block_loop).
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
        }
        _ => unreachable!("eval_biquad lowers bp~ and biquad~"),
    }
}

/// The nodes the sample loop pre-seeds (`delread~`, control-driven nodes, `adc~`) and a vcf~'s constant cells.
fn eval_seeded<'ctx>(sig: &Signal, cx: EvalCx<'_, 'ctx>) -> FloatValue<'ctx> {
    let EvalCx { lops, .. } = cx;
    match sig {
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
            // `cache` (emit_block_loop); reaching here is a compiler bug.
            unreachable!(
                "control-driven node {} must be pre-seeded in the sample",
                ni
            )
        }
        Signal::Adc(key, c) => {
            // Loaded at the start of the sample and pre-seeded (emit_block_loop).
            unreachable!(
                "adc~ input {} (key {}) must be pre-seeded in the sample",
                c, key
            )
        }
        Signal::VcfCoef(slot, j) => {
            // A queue-driven vcf~'s cells were pre-seeded under this key (memo hit above); otherwise
            // the creation q's folded constant, or the init-time 6.28319 / sr.
            // A pd vcf~ slot's j = 0 is its creation q and j = 3 Pd's 6.28318f / sr.
            let f = &lops[*slot];
            if *j == 3 {
                f.k.expect("vcf~ slot has 6.28319 / sr")
            } else {
                f.vc.expect("vcf~ slot has its q constants")[*j]
            }
        }
        _ => unreachable!("eval_seeded lowers the pre-seeded nodes and vcf~'s cells"),
    }
}

/// `osc~` of a signal frequency.
fn eval_osc_sig<'ctx>(
    sig: &Signal,
    cx: EvalCx<'_, 'ctx>,
    cache: &mut EvalCache<'ctx>,
) -> FloatValue<'ctx> {
    let EvalCx {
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
    } = cx;
    match sig {
        Signal::OscSig(_, i, input) => {
            // osc~ with a signal frequency = hvcc's `__hv_phasor_f`
            // (HvSignalPhasor.h:102-107, HV_SIMD_NONE) followed by the osc~.pd
            // cosine stage, in hvcc's generated order (hvcc_quotes.txt sec. 5):
            //   p = bits((phase>>9)|0x3F800000) - 1.0f; phase += (int)(in * f2sc);
            //   x = (|p - 0.5| - 0.25) * 2pi; x2 = x*x; x3 = x*x2; x5 = x3*x2;
            //   s = fma(x3, c3, x); s = fma(x5, c5, s)
            // A SEPARATE emitter from osc_sample / PhasorSig (value names `oss_`)
            // so no other patch's IR moves. 2 llvm.fma.f32, 0 fast-math.
            let fin = eval_node(
                input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
            );
            let o = &oscs[*i];
            let f2sc = o.f2sc.expect("signal-frequency osc~ slot has f2sc");
            if o.pd {
                // -fcompat=libpd: Pd's osc~ (d_osc.h OSCPERF): out = the
                // table lerp at the phase; phase += in * conv on the 2^-32 grid (step 1's rule;
                // f2sc is pd_conv32 on a pd slot).
                // The step is on Pd's 2^-43-cycle grid (kernels.rs PD_OSC_WORDS): x43 = (in * f2sc)
                // * 2^11, both scales exact; the split takes in * f2sc.
                let xs = builder.build_float_mul(fin, f2sc, "pdoss_x").unwrap();
                // A signal-driven osc~ is always exact.
                let run = pd_osc_runs(module, cache, false, NodeId::from_untyped(o.node_index));
                let period = pd_osc_period(module, o.node_index);
                let carried = cache.get(&pd_phase_run_key(*i)).copied().filter(|_| run);
                let out = if let Some(d) = carried {
                    // The run carries the double phase (`pd_phase_run_slots`): no load, rebuild or store.
                    let (out, next) =
                        super::pd_osc_run_sample_f64(module, builder, f32t, i32t, d, xs);
                    cache.insert(pd_phase_run_next_key(*i), next);
                    out
                } else if crate::compile::lowering_has_double_fpu() {
                    // A double-precision FPU: Pd's double add of the step (kernels.rs `pd_osc_step_f64`).
                    super::pd_osc_step_f64(
                        module,
                        builder,
                        f32t,
                        i32t,
                        o.phase_ptr,
                        xs,
                        run,
                        period,
                    )
                } else {
                    let (inc, steplo) = pd_osc_split_sig(builder, f32t, i32t, xs);
                    pd_osc_step(
                        module,
                        builder,
                        f32t,
                        i32t,
                        o.phase_ptr,
                        inc,
                        steplo,
                        false,
                        run,
                        period,
                    )
                };
                if run {
                    cache.insert(pd_tick_run_osc_key(*i), out);
                }
                cache.insert(sig.memo_key(), out);
                return out;
            }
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
        _ => unreachable!("eval_osc_sig lowers a signal-frequency osc~"),
    }
}

/// `phasor~` of a signal frequency.
fn eval_phasor_sig<'ctx>(
    sig: &Signal,
    cx: EvalCx<'_, 'ctx>,
    cache: &mut EvalCache<'ctx>,
) -> FloatValue<'ctx> {
    let EvalCx {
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
    } = cx;
    match sig {
        Signal::PhasorSig(_, i, input) => {
            // `__hv_phasor_f` HV_SIMD_NONE (HvSignalPhasor.h:102-107), in order:
            //   uphase.u = (phase >> 9) | 0x3F800000; out = uphase.f - 1.0f;
            //   phase += (int)(in * f2sc)        (f32 multiply, fptosi, u32 wrap)
            let x = eval_node(
                input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
            );
            let o = &oscs[*i];
            let f2sc = o.f2sc.expect("signal-rate phasor~ slot has f2sc");
            if o.pd {
                // -fcompat=libpd: Pd's d_osc.c phasor_perform: out = the
                // phase rounded to the nearest float; dphase += in * conv, rounded to the 2^-32 grid.
                let carried = cache
                    .get(&pd_phase_run_key(*i))
                    .copied()
                    .filter(|_| cache.contains_key(&PD_PHASOR_RUN_KEY));
                if let Some(d) = carried {
                    // The run carries the double phase (`pd_phase_run_slots`): no load, rebuild or store.
                    let xs = builder.build_float_mul(x, f2sc, "pdphs_x").unwrap();
                    let (out, next) = super::pd_phasor_run_sample_f64(builder, f32t, i32t, d, xs);
                    cache.insert(pd_phase_run_next_key(*i), next);
                    cache.insert(sig.memo_key(), out);
                    return out;
                }
                let phase = builder
                    .build_load(i32t, o.phase_ptr, "pdphs_phase")
                    .unwrap()
                    .into_int_value();
                let out = pd_phase_out(builder, f32t, phase);
                let xs = builder.build_float_mul(x, f2sc, "pdphs_x").unwrap();
                if crate::compile::lowering_has_double_fpu() {
                    // A double-precision FPU: Pd's add itself. The double `1.5 * 2^52 + phase` (bits
                    // 0x43380000 over the phase) is Pd's `dphase` times 2^32, ULP one unit of the 2^-32 grid; the
                    // sum's low word is the next phase. Bit for bit the `pd_step` form below while the sum stays
                    // in that binade (a step below 2^19 cycles a sample in magnitude).
                    let (next, _) = super::pd_phase_add_f64(
                        builder,
                        i32t,
                        i32t.const_int(0x4338_0000, false),
                        phase,
                        xs,
                        "pdphd",
                    );
                    builder.build_store(o.phase_ptr, next).unwrap();
                    cache.insert(sig.memo_key(), out);
                    return out;
                }
                // Any finite frequency, at or above sr/2 too (kernels.rs `pd_step`).
                let odd = builder
                    .build_int_truncate(phase, i32t.get_context().bool_type(), "pdphs_odd")
                    .unwrap();
                let step = pd_step(module, builder, f32t, i32t, xs, Some(odd));
                let next = builder.build_int_add(phase, step, "pdphs_next").unwrap();
                builder.build_store(o.phase_ptr, next).unwrap();
                cache.insert(sig.memo_key(), out);
                return out;
            }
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
        _ => unreachable!("eval_phasor_sig lowers a signal-frequency phasor~"),
    }
}

/// `samphold~`.
fn eval_samphold<'ctx>(
    sig: &Signal,
    cx: EvalCx<'_, 'ctx>,
    cache: &mut EvalCache<'ctx>,
) -> FloatValue<'ctx> {
    let EvalCx {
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
    } = cx;
    match sig {
        Signal::Samphold(skey, slot, x, ctl) => {
            // samphold~, hvcc HV_SIMD_NONE in its generated order:
            //   d = del1.x; del1.x = c;            __hv_del1_f(c)
            //   lt = (c < d) ? 1.0f : 0.0f         __hv_lt_f(c, d)
            //   if (lt != 0.0f) s = x; out = s     __hv_samphold_f(x, lt)
            // `lt != 0` is exactly `fcmp olt c, d` (false for NaN either way).
            let xv = eval_node(
                x, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
            );
            let cv = eval_node(
                ctl, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
            );
            let l = &lops[*slot];
            let s_ptr = l.x1_ptr.expect("samphold~ slot has its s cell");
            // libpd / pdlang mode: a lowered `set` (`x_lastout`, the s cell) and `reset` (`x_lastin`, the delay cell);
            // each seen count is word 1 of its cell.
            if let Some((cs, _)) = sigmeth_md(module, NodeId::from_untyped(skey.expect_node())) {
                let at = |r: usize| cs.get(r).copied().flatten();
                let seen_set = pd_osc_word(builder, i32t, s_ptr, 1, "sh_seensp");
                sigmeth_apply(
                    builder,
                    f32t,
                    cache,
                    at(0),
                    seen_set,
                    &[(at(1), s_ptr)],
                    "sh_set",
                );
                let seen_reset = pd_osc_word(builder, i32t, l.ym_ptr, 1, "sh_seenrp");
                sigmeth_apply(
                    builder,
                    f32t,
                    cache,
                    at(2),
                    seen_reset,
                    &[(at(3), l.ym_ptr)],
                    "sh_reset",
                );
            }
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
        _ => unreachable!("eval_samphold lowers samphold~"),
    }
}

/// `vd~` / `delread4~`: Pd's `sigvd_perform` in the pd modes, hvcc's `vd~.pd` otherwise.
fn eval_vd<'ctx>(
    sig: &Signal,
    cx: EvalCx<'_, 'ctx>,
    cache: &mut EvalCache<'ctx>,
) -> FloatValue<'ctx> {
    let EvalCx {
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
    } = cx;
    match sig {
        Signal::VdRead(_, k, input) if vds[*k].pd.is_some() => {
            // A pd-mode vd~ is Pd's `sigvd_perform` (delay.rs `pd_vd_ir`).
            let din = eval_node(
                input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
            );
            pd_vd_ir(builder, f32t, i32t, vds[*k], din, *k)
        }
        Signal::VdRead(_, k, input) => {
            // `vd~` / `delread4~` — hvcc's `libs/pd/vd~.pd` as
            // its GENERATED process() runs it on HV_SIMD_NONE (`harness/testdata/vd/`),
            // op for op, f32 unless noted:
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
            // slot). Plain IEEE ops + llvm.{floor,fma}.f32 and the fminf / fmaxf of
            // `build_hv_fminmax`, 0 fast-math.
            let din = eval_node(
                input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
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
            let d1 = build_hv_fminmax(module, builder, f32t, false, d, v.szm1, &nm("dmin"));
            let d2 = build_hv_fminmax(
                module,
                builder,
                f32t,
                true,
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
        _ => unreachable!("eval_vd lowers vd~"),
    }
}

/// A unit's state read and output, and `fma` (Pd's cos~ table in libpd mode).
fn eval_var_fma<'ctx>(
    sig: &Signal,
    cx: EvalCx<'_, 'ctx>,
    cache: &mut EvalCache<'ctx>,
) -> FloatValue<'ctx> {
    let EvalCx {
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
    } = cx;
    match sig {
        Signal::VarRead(ni, slot) => {
            // Delayed r~ reads are loaded ONCE at the start of each sample and
            // pre-seeded into `cache` (build_module_from_graph_seeded), so the
            // memo lookup above always hits; reaching here is a compiler bug.
            unreachable!(
                "delayed r~ (node {}, var slot {}) must be pre-seeded at sample start",
                ni, slot
            )
        }
        Signal::UnitOut(ni, port) => {
            // A segment of a cut tick loads each unit output it reads at the sample start (`emit_block_loop`).
            unreachable!(
                "block unit output (node {}, port {}) must be seeded at sample start",
                ni, port
            )
        }
        Signal::Fma(..)
            if module.get_global(PD_COSTAB).is_some() && cos_expansion_input(sig).is_some() =>
        {
            // -fcompat=libpd: a vanilla cos~ (the root of
            // `cos_expansion`) is Pd's table lookup of its input, not hvcc's series.
            let input = cos_expansion_input(sig).expect("checked by the guard");
            let x = eval_node(
                input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
            );
            pd_cos_out(module, builder, f32t, i32t, x)
        }
        Signal::Fma(_, a, b, c) => {
            // hvcc `__hv_fma_f` HV_SIMD_NONE = `fmaf(a, b, c)` (one rounding):
            // the `llvm.fma.f32` intrinsic, no fast-math flag.
            let la = eval_node(
                a, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
            );
            let operand = |r: &BinRight,
                           cache: &mut std::collections::HashMap<MemoKey, FloatValue<'ctx>>|
             -> FloatValue<'ctx> {
                match r {
                    BinRight::Scalar(s) => f32t.const_float(*s),
                    BinRight::Signal(rs) => eval_node(
                        rs, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt,
                        cache,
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
        _ => unreachable!("eval_var_fma lowers a state read, a unit output and fma"),
    }
}

/// The pd modes' `clip~`.
fn eval_clip<'ctx>(
    sig: &Signal,
    cx: EvalCx<'_, 'ctx>,
    cache: &mut EvalCache<'ctx>,
) -> FloatValue<'ctx> {
    let EvalCx {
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
    } = cx;
    match sig {
        Signal::PdClip(_, x, lo, hi, nm) => {
            // libpd's `clip_perform` (`-ffast-math`): `lo <= f ? (f < hi ? f : hi) : lo`, two ordered compares (a NaN
            // input gives `lo`), no fast-math flag in libpd mode; pdlang mode's `minmax-nm` (`nm`) marks both
            // compares and selects `nnan nsz`.
            let f = eval_node(
                x, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
            );
            let operand = |r: &BinRight,
                           cache: &mut std::collections::HashMap<MemoKey, FloatValue<'ctx>>|
             -> FloatValue<'ctx> {
                match r {
                    BinRight::Scalar(s) => f32t.const_float(*s),
                    BinRight::Signal(rs) => eval_node(
                        rs, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt,
                        cache,
                    ),
                }
            };
            let l = operand(lo, cache);
            let h = operand(hi, cache);
            use inkwell::FloatPredicate as P;
            let below_hi = builder
                .build_float_compare(P::OLT, f, h, "pdclip_lt")
                .unwrap();
            let upper = builder
                .build_select(below_hi, f, h, "pdclip_min")
                .unwrap()
                .into_float_value();
            // `minmax-nm` with constant bounds in order compares the lower bound with `upper` instead of `f`: for every
            // non-NaN input `lo <= f` and `lo <= min(f, hi)` agree when `lo <= hi`, and the select is then the plain
            // max of `upper` and `lo`, which LLVM folds to one max before it can merge it into the arithmetic after it.
            // Equal constant bounds give the bound for every input, NaN and signed zeros included, and keep libpd
            // mode's unflagged form, which LLVM folds to that constant (the flagged min / max pair it does not fold).
            // Constant bounds in order on a target without a float min / max instruction (the Cortex-M4F,
            // `compile::lowering_has_float_min_max`) keep libpd mode's unflagged form too: there the flagged selects,
            // reordered or not, become a min and a max that LLVM expands to a compare each again, so the compares of
            // `f` that libpd's form shares between the `clip~` of one input are not shared (the OWL Wavefolder's
            // process loop: 23 `vcmp` / `vmrs` pairs against 17, and more cycles; docs/DESIGN-compat.md `minmax-nm`).
            let (in_order, equal) = match (lo, hi) {
                (BinRight::Scalar(a), BinRight::Scalar(b)) => (a < b, a == b),
                _ => (false, false),
            };
            let shared = in_order && !crate::compile::lowering_has_float_min_max();
            let nm = *nm && !equal && !shared;
            let at_lo = builder
                .build_float_compare(
                    P::OLE,
                    l,
                    if nm && in_order { upper } else { f },
                    "pdclip_ge",
                )
                .unwrap();
            let v = builder
                .build_select(at_lo, upper, l, "pdclip")
                .unwrap()
                .into_float_value();
            if nm {
                mark_nnan_nsz(&[
                    below_hi.as_instruction(),
                    upper.as_instruction(),
                    at_lo.as_instruction(),
                    v.as_instruction(),
                ]);
            }
            v
        }
        _ => unreachable!("eval_clip lowers pd clip~"),
    }
}

/// The unary maths objects, `expr~` and `fexpr~`.
fn eval_expr<'ctx>(
    sig: &Signal,
    cx: EvalCx<'_, 'ctx>,
    cache: &mut EvalCache<'ctx>,
) -> FloatValue<'ctx> {
    let EvalCx {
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
    } = cx;
    match sig {
        Signal::Unary(_, op, input) => {
            // hvcc `__hv_abs_f` / `__hv_exp_f` / `__hv_sqrt_f` HV_SIMD_NONE =
            // fabsf / expf / sqrtf: one intrinsic call, 0 fast-math.
            let x = eval_node(
                input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
            );
            if *op == UnOp::Log2 {
                log2_f32(module, builder, f32t, x)
            } else if op.is_pd_acoustic() {
                // vanilla Pd's signal mtof~ family (libpd / pdlang mode).
                pd_acoustic_f32(module, builder, f32t, *op, x)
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
        Signal::Expr(_, e, ins, sem) => {
            // hvcc's expr~; every inlet evaluated first (hvcc fills each input buffer
            // before the evaluator runs), then the expression (sigexpr.rs). Pd's expr~
            // in the pd modes (its inlets are signal vectors, read the same way).
            let vals: Vec<FloatValue<'ctx>> = ins
                .iter()
                .map(|s| {
                    eval_node(
                        s, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
                    )
                })
                .collect();
            match sem {
                ExprSem::Hvcc => sigexpr::eval_sig_expr(e, &vals, module, builder, f32t, i32t),
                ExprSem::Pd => sigexpr::eval_pd_sig_expr(e, &vals, module, builder),
            }
        }
        Signal::Fexpr(_, ni, slot, outlet, b, ins) => {
            // Pd's fexpr~ (sigexpr.rs): every inlet first, then every expression of the box
            // for this sample; the other outlets are memoised under their own keys (as CFilt's).
            let vals: Vec<FloatValue<'ctx>> = ins
                .iter()
                .map(|s| {
                    eval_node(
                        s, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
                    )
                })
                .collect();
            // The lowered methods' carriers follow the inlets (`sigexpr::resolve_pd_fexpr`): the two shared ones,
            // then each other method's carrier and the constants that give its method (`sigexpr::pd_fexpr_acts`).
            let n = b.inlets;
            let meth = (vals.len() > n).then(|| sigexpr::FxMeth {
                stop: vals[n],
                clear: vals[n + 1],
                acts: sigexpr::pd_fexpr_acts(&ins[n + 2..])
                    .into_iter()
                    .map(|(i, m)| (vals[n + 2 + i], m))
                    .collect(),
            });
            let outs =
                sigexpr::eval_pd_fexpr(b, lops[*slot].ym_ptr, &vals[..n], meth, module, builder);
            for (j, v) in outs.iter().enumerate().skip(1) {
                cache.insert(sigexpr_out_key(*ni, OutletIdx::new(j)), *v);
            }
            cache.insert(node_key(*ni), outs[0]);
            outs[outlet.index()]
        }
        _ => unreachable!("eval_expr lowers the unary objects, expr~ and fexpr~"),
    }
}

/// The table readers: `tabread~` and kin, `tabosc4~`, `tabplay~`.
fn eval_tab<'ctx>(
    sig: &Signal,
    cx: EvalCx<'_, 'ctx>,
    cache: &mut EvalCache<'ctx>,
) -> FloatValue<'ctx> {
    let EvalCx {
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
    } = cx;
    match sig {
        Signal::TabRead(ni, t, x, onset) => {
            // Pd's tabread~ / tabread4~ over a read-only table (eval/tabsig.rs).
            let xv = eval_node(
                x, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
            );
            // A constant +-0 onset (an unconnected inlet 1 is `Signal::Sig(_, 0.0)`)
            // is passed as no onset, which `tabsig_sample` splits in f32 (bit-exact); any other onset keeps the
            // double split. hvcc mode's tabread4~ reaches here only as its two integral reads (resolve.rs
            // `resolve_hv_tabread`), with no onset.
            let ov = match onset.as_deref() {
                None => None,
                Some(Signal::Sig(_, k)) if *k == 0.0 => None,
                Some(o) => Some(eval_node(
                    o, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
                )),
            };
            let buf = match t.slot {
                Some(s) => Some(tabsig::tabw_word(
                    builder,
                    i32t,
                    lops[s].pts_ptr.unwrap_or(lops[s].ym_ptr),
                    i32t.const_int(lops[s].tabw_pts, false),
                    "tr_buf",
                )),
                // A table a control `tabwrite` / `array set` writes at run time is read
                // from its queue cells (one f32 word per point; resolve checked its length and that no `tabwrite~`
                // writes it), so a write is seen from the sample after its delivery.
                None => tabsig::mtab_buf(builder, qrt, t),
            };
            tabsig::tabsig_read_sel(module, builder, f32t, i32t, t, xv, ov, buf, qrt, *ni)
        }
        Signal::TabOsc(_, slot, t, freq) => {
            // Pd's tabosc4~ (eval/tabsig.rs `tabosc_sample`).
            let fv = eval_node(
                freq, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
            );
            let buf = match t.slot {
                Some(s) => Some(tabsig::tabw_word(
                    builder,
                    i32t,
                    lops[s].pts_ptr.unwrap_or(lops[s].ym_ptr),
                    i32t.const_int(lops[s].tabw_pts, false),
                    "to_buf",
                )),
                // A table a control object writes at run time, from its queue cells.
                None => tabsig::mtab_buf(builder, qrt, t),
            };
            // A table `array size` resizes at run time is read at its current length (its length cell).
            let len = tabsig::mtab_len(builder, qrt, t);
            // A fixed-length table's object in a tabosc tick-run loop leaves the tick's start and end to the run's.
            let np = tabsig::tabosc_npoints(t.data.len()).filter(|_| {
                len.is_none() && pd_tick_run(cache) && cache.contains_key(&PD_TABOSC_RUN_KEY)
            });
            let y = tabsig::tabosc_sample(
                module,
                builder,
                f32t,
                i32t,
                t,
                lops[*slot].ym_ptr,
                fv,
                buf,
                len,
                np.is_some(),
            );
            if let Some(np) = np {
                cache.insert(pd_tick_run_tabosc_key(*slot), f32t.const_float(np as f64));
            }
            y
        }
        Signal::TabPlay(_, slot, t) => {
            // Pd's tabplay~ (eval/tabsig.rs `tabplay_sample`); its queue command
            // was applied at the sample's start (abi.rs `emit_block_loop`).
            let buf = match t.slot {
                Some(s) => Some(tabsig::tabw_word(
                    builder,
                    i32t,
                    lops[s].pts_ptr.unwrap_or(lops[s].ym_ptr),
                    i32t.const_int(lops[s].tabw_pts, false),
                    "tp_buf",
                )),
                // A table a control object writes at run time, from its queue cells.
                None => tabsig::mtab_buf(builder, qrt, t),
            };
            tabsig::tabplay_sample(module, builder, t, lops[*slot].ym_ptr, buf)
        }
        _ => unreachable!("eval_tab lowers the table readers"),
    }
}

/// `tabreceive~`.
fn eval_tab_recv<'ctx>(
    sig: &Signal,
    cx: EvalCx<'_, 'ctx>,
    cache: &mut EvalCache<'ctx>,
) -> FloatValue<'ctx> {
    let EvalCx {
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
    } = cx;
    match sig {
        Signal::TabRecv(key, t, feed, cap) => {
            let ni = &key.expect_node();
            // Pd's tabreceive~ (eval/tabsig.rs `tabrecv_sample`): the sample's index in the block, seeded into the memo
            // at the sample's start by the per-sample body (abi.rs) or, in a reblocked canvas, by the region's loop.
            let tick = *cache
                .get(&tabsig::TABRECV_TICK_KEY)
                .expect("a patch with a tabreceive~ seeds the tick index");
            match feed {
                // A table a control object writes at run time is copied from its queue cells, which change only
                // between ticks (`mtab_buf`); a read-only table from its constant global.
                TabFeed::Table => {
                    let buf = tabsig::mtab_buf(builder, qrt, t);
                    tabsig::tabrecv_sample(module, builder, t, tick, *cap, buf)
                }
                // A `tabsend~` that runs first has stored this sample's input by the time the receiver copies it.
                TabFeed::Direct(input) => {
                    let v = eval_node(
                        input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt,
                        cache,
                    );
                    let v = tabsig::tabsend_flush(builder, i32t, v, &format!("tsd{}", ni));
                    // The node is a root `tabsend~` itself (build.rs `root_tabsend_stores`) when its table is queue
                    // cells a control `tabread` reads: the sample is stored at its place in the tick, where the
                    // queue finds the points of the tick's run between ticks.
                    if let Some(buf) =
                        tabsig::tabsend_cells(builder, qrt, NodeId::from_untyped(*ni), t)
                    {
                        let at = builder
                            .build_float_to_signed_int(tick, i32t, &format!("tss{}_at", ni))
                            .unwrap();
                        tabsig::tabsend_store(
                            builder,
                            buf,
                            at,
                            v,
                            t.data.len(),
                            *cap,
                            &format!("tss{}", ni),
                        );
                    }
                    tabsig::tabrecv_fed(builder, t, tick, v, *cap)
                }
                // A `tabsend~` that runs after it: the point stored a tick ago, seeded at the sample's start.
                TabFeed::Ring => {
                    let v = *cache.get(&tabrecv_ring_key(*ni)).expect(
                        "a tabreceive~ over a ring has its point seeded at the sample start",
                    );
                    tabsig::tabrecv_fed(builder, t, tick, v, *cap)
                }
            }
        }
        _ => unreachable!("eval_tab_recv lowers tabreceive~"),
    }
}

/// A switched sub-graph's gate.
fn eval_gate<'ctx>(
    sig: &Signal,
    cx: EvalCx<'_, 'ctx>,
    cache: &mut EvalCache<'ctx>,
) -> FloatValue<'ctx> {
    let EvalCx {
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
    } = cx;
    match sig {
        Signal::Gate(_, g) => {
            // Pd's `block_prolog` skips a switched-off canvas (d_ugen.c:306-307) and its
            // outlet~s give zeros (g_io.c:671-676). The flag and the canvas's inputs first (they dominate the branch),
            // then every exit of the canvas in ONE branch (a node shared by two outlet~s advances once), each a phi with
            // 0.0. The canvas's own nodes leave the memo (their values do not dominate the merge); its exits stay.
            let fl = eval_node(
                &g.flag, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
            );
            for s in &g.inputs {
                eval_node(
                    s, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
                );
            }
            // A writer's exit whose store holds its last block while the canvas is off (`switch::gate_spec`): its ring's
            // point of this sample, one of the inputs, is the exit's value then; a switched `catch~`'s bus exit's is
            // the bus with this sample's throws added (`switch::SWITCH_CATCHES`), an input too; every other exit's is
            // 0.0.
            let offs: Vec<FloatValue<'ctx>> = g
                .exits
                .iter()
                .map(|(k, _)| match k {
                    MemoKey::Node(id) => cache.get(&tabrecv_ring_key(id.index())).copied(),
                    MemoKey::CatchElem { catch, j }
                        if *j as usize == super::switch::CATCH_BUS_EXIT =>
                    {
                        cache
                            .get(&catch_elem_key(catch.index(), super::switch::CATCH_BUS_ACC))
                            .copied()
                    }
                    _ => None,
                })
                .map(|v| v.unwrap_or_else(|| f32t.const_zero()))
                .collect();
            let on = builder
                .build_float_compare(inkwell::FloatPredicate::UNE, fl, f32t.const_zero(), "sw.on")
                .unwrap();
            let ctx = f32t.get_context();
            let func = builder
                .get_insert_block()
                .and_then(|b| b.get_parent())
                .expect("a gate is lowered inside a function");
            let from = builder.get_insert_block().expect("insert block");
            let b_on = ctx.append_basic_block(func, "sw.run");
            let b_end = ctx.append_basic_block(func, "sw.end");
            builder.build_conditional_branch(on, b_on, b_end).unwrap();
            builder.position_at_end(b_on);
            // A filter in the canvas runs only while it is on, so its block count is not the loop's place in the
            // tick: it counts and flushes per sample ([`PD_TICK_RUN_KEY`] off inside the branch). A `phasor~` in it
            // steps its words, as a sample it skips leaves them ([`PD_PHASOR_RUN_KEY`] off too).
            let tick_run = cache.remove(&PD_TICK_RUN_KEY);
            let phasor_run = cache.remove(&PD_PHASOR_RUN_KEY);
            let before: std::collections::HashSet<MemoKey> = cache.keys().copied().collect();
            let vals: Vec<(MemoKey, FloatValue<'ctx>)> = g
                .exits
                .iter()
                .map(|(k, s)| {
                    let v = eval_node(
                        s, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
                    );
                    (*k, v)
                })
                .collect();
            let on_end = builder.get_insert_block().expect("insert block");
            builder.build_unconditional_branch(b_end).unwrap();
            builder.position_at_end(b_end);
            cache.retain(|k, _| before.contains(k));
            if let Some(v) = tick_run {
                cache.insert(PD_TICK_RUN_KEY, v);
            }
            if let Some(v) = phasor_run {
                cache.insert(PD_PHASOR_RUN_KEY, v);
            }
            for ((k, v), off) in vals.into_iter().zip(offs) {
                let phi = builder.build_phi(f32t, "sw.out").unwrap();
                phi.add_incoming(&[(&v, on_end), (&off, from)]);
                cache.insert(k, phi.as_basic_value().into_float_value());
            }
            *cache
                .get(&sig.memo_key())
                .expect("the gate's own exit is one of its exits")
        }
        _ => unreachable!("eval_gate lowers a gate"),
    }
}

/// `atan2~` and the square roots.
fn eval_sqrt<'ctx>(
    sig: &Signal,
    cx: EvalCx<'_, 'ctx>,
    cache: &mut EvalCache<'ctx>,
) -> FloatValue<'ctx> {
    let EvalCx {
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
    } = cx;
    match sig {
        Signal::Atan2(_, left, right) => {
            // hvcc __hv_atan2_f NONE = atan2f(bIn0, bIn1), the target libm's.
            let l = eval_node(
                left, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
            );
            let r = eval_node(
                right, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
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
                input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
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
        Signal::RSqrtRaw(_, input) => {
            // hvcc q8_rsqrt~ (HV_SIMD_NONE): `1.0f / sqrtf(x)`, UNMASKED
            // (__hv_rsqrt_f). +inf at 0, NaN for a negative. 0 fast-math.
            let x = eval_node(
                input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
            );
            let s = unary_f32(module, builder, f32t, "llvm.sqrt.f32", x);
            let one = f32t.const_float(1.0);
            builder.build_float_div(one, s, "rsqrt_raw").unwrap()
        }
        Signal::RSqrtPos(_, input) | Signal::RSqrtPd(_, input) => {
            // hvcc masked rsqrt~ (and Pd's under `-fprecision=single`):
            //   gt = (x > 0.0f) ? 1.0f : 0.0f;  r = 1.0f / sqrtf(x);
            //   out = (gt == 0 || r == 0) ? 0.0f : r
            // Pd's rsqrt~ / q8_rsqrt~ in the pd modes: `f <= 0 ? 0 : 1./sqrt(f)`,
            // the same partition with `r = (float)(1.0 / sqrt((double)x))`.
            // `fcmp ogt` is false for NaN / +-0.0, so those give +0.0. 0 fast-math.
            let x = eval_node(
                input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
            );
            let zero = f32t.const_float(0.0);
            let gt = builder
                .build_float_compare(inkwell::FloatPredicate::OGT, x, zero, "rsqrt_gt")
                .unwrap();
            let r = if matches!(sig, Signal::RSqrtPd(..)) && !super::delay::single_precision() {
                let f64t = f32t.get_context().f64_type();
                let xd = builder.build_float_ext(x, f64t, "rsqrt_xd").unwrap();
                let s = unary_f32(module, builder, f64t, "llvm.sqrt.f64", xd);
                let rd = builder
                    .build_float_div(f64t.const_float(1.0), s, "rsqrt_rd")
                    .unwrap();
                builder.build_float_trunc(rd, f32t, "rsqrt_r").unwrap()
            } else {
                let s = unary_f32(module, builder, f32t, "llvm.sqrt.f32", x);
                let one = f32t.const_float(1.0);
                builder.build_float_div(one, s, "rsqrt_r").unwrap()
            };
            let r_nz = builder
                .build_float_compare(inkwell::FloatPredicate::UNE, r, zero, "rsqrt_rnz")
                .unwrap();
            let keep = builder.build_and(gt, r_nz, "rsqrt_keep").unwrap();
            builder
                .build_select(keep, r, zero, "rsqrt_and")
                .unwrap()
                .into_float_value()
        }
        _ => unreachable!("eval_sqrt lowers atan2~ and the square roots"),
    }
}

/// The user's `rpole~` (Pd's in the pd modes, hvcc's `__hv_rpole_f` otherwise).
fn eval_rpole_sig<'ctx>(
    sig: &Signal,
    cx: EvalCx<'_, 'ctx>,
    cache: &mut EvalCache<'ctx>,
) -> FloatValue<'ctx> {
    let EvalCx {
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
    } = cx;
    match sig {
        Signal::RPoleSig(rkey, slot, input, coef) => {
            // hvcc rpole~ (HV_SIMD_NONE): `b = a * -1.0f` (`__hv_neg_f`; the ZERO
            // buffer when inlet 1 is unconnected), `y = x - b * ym; ym = y`.
            // ONE load + ONE store of this node's own cell per sample (memoised).
            let x = eval_node(
                input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
            );
            if lops[*slot].kind == FilterKind::PdRPole {
                // Pd 0.56-5's sigrpole_perform as the -ffast-math libpd.a computes it
                // (`mulss` coef into last, `addss` in): `last = last * coef + in`, then the block-end flush.
                let c = coef
                    .as_ref()
                    .expect("pd rpole~ coefficient is set (resolve)");
                let a = eval_node(
                    c, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
                );
                let base = lops[*slot].ym_ptr;
                // A lowered `set` / `clear` (its carriers; the seen count is the slot's word 2).
                if let Some((cs, _)) = sigmeth_md(module, NodeId::from_untyped(rkey.expect_node()))
                {
                    let seen = pd_osc_word(builder, i32t, base, 2, "pdrpole_seenp");
                    let at = |r: usize| cs.get(r).copied().flatten();
                    sigmeth_apply(
                        builder,
                        f32t,
                        cache,
                        at(0),
                        seen,
                        &[(at(1), base)],
                        "pdrpole_m",
                    );
                }
                let last = builder
                    .build_load(f32t, base, "pdrpole_last")
                    .unwrap()
                    .into_float_value();
                let p = builder.build_float_mul(last, a, "pdrpole_p").unwrap();
                let y = builder.build_float_add(p, x, "pdrpole_y").unwrap();
                let blk = pd_filt_period(module, NodeId::from_untyped(rkey.expect_node()));
                let run = pd_tick_run(cache) && blk == PD_FILT_BLOCK;
                pd_filt_store(builder, f32t, i32t, base, y, "pdrpole", run, blk);
                if run {
                    cache.insert(pd_tick_run_slot_key(*slot), y);
                }
                cache.insert(sig.memo_key(), y);
                return y;
            }
            let b = match coef {
                Some(c) => {
                    let a = eval_node(
                        c, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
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
        _ => unreachable!("eval_rpole_sig lowers rpole~"),
    }
}

/// The user's `rzero~` / `rzero_rev~`.
fn eval_rzero_sig<'ctx>(
    sig: &Signal,
    cx: EvalCx<'_, 'ctx>,
    cache: &mut EvalCache<'ctx>,
) -> FloatValue<'ctx> {
    let EvalCx {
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
    } = cx;
    match sig {
        Signal::RZeroSig(rkey, slot, input, coef, rev) => {
            // hvcc rzero~ / rzero_rev~ (HV_SIMD_NONE): `d = o->x; o->x = x;`
            //   rzero~:     z = x - d * a        (unconnected a: z = x)
            //   rzero_rev~: z = d - x * a        (unconnected a: z = d)
            // ONE load + ONE store of this node's own delay cell per sample.
            let x = eval_node(
                input, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
            );
            let a = coef.as_ref().map(|c| {
                eval_node(
                    c, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
                )
            });
            let x1 = lops[*slot].ym_ptr;
            // libpd / pdlang mode: a lowered `set` / `clear` (its carriers; the seen count is the slot's word 1).
            if let Some((cs, _)) = sigmeth_md(module, NodeId::from_untyped(rkey.expect_node())) {
                let seen = pd_osc_word(builder, i32t, x1, 1, "rzero_seenp");
                let at = |r: usize| cs.get(r).copied().flatten();
                sigmeth_apply(builder, f32t, cache, at(0), seen, &[(at(1), x1)], "rzero_m");
            }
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
        _ => unreachable!("eval_rzero_sig lowers rzero~"),
    }
}

/// The complex one-pole / one-zero filters and the filters lowered with them (`cpole~`, `czero~`, `czero_rev~`,
/// `vcf~`, `slop~`, a signal-cutoff `lop~`).
fn eval_cfilt<'ctx>(
    sig: &Signal,
    cx: EvalCx<'_, 'ctx>,
    cache: &mut EvalCache<'ctx>,
) -> FloatValue<'ctx> {
    let EvalCx {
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
    } = cx;
    match sig {
        Signal::CFilt(_, ni, slot, kind, outlet, ins) => {
            // cpole~ / czero~ / czero_rev~, hvcc HV_SIMD_NONE, op for
            // op as in hvcc's generated C (evidence section 1). Both outlets are
            // computed here once per sample; the OTHER outlet's value is stored
            // in the memo under its own key so its consumers reuse it.
            let mut v: Vec<Option<FloatValue<'ctx>>> = Vec::with_capacity(4);
            for s in ins.iter() {
                v.push(s.as_ref().map(|s| {
                    eval_node(
                        s, module, builder, fma_fn, f32t, i32t, oscs, lops, noises, vds, qrt, cache,
                    )
                }));
            }
            let f = &lops[*slot];
            let blk = pd_filt_period(module, NodeId::from_untyped(*ni));
            let run = pd_tick_run(cache) && blk == PD_FILT_BLOCK;
            let c0 = f.ym_ptr;
            let c1 = f.x1_ptr.expect("complex filter slot has two cells");
            let p = CFiltIn {
                ni: NodeId::from_untyped(*ni),
                kind,
                f,
                v: &v,
                c0,
                c1,
                run,
                blk,
            };
            let (re, im) = match kind {
                FilterKind::PdVcf => {
                    // Pd's sigvcf_perform; ins = [in1, in2 (centre), q, isr].
                    let g = |j: usize| v[j].expect("pd vcf~ inputs are set (resolve)");
                    let md = sigmeth_md(module, NodeId::from_untyped(*ni));
                    // A q carrier (`desugar::SigMethRole::VcfQ`, r 1) holds the last q sent, which sigvcf_ft1 clamps
                    // (`f < 0 -> 0`, `f > BIGFLOAT -> BIGFLOAT`, a NaN kept); else the creation q or the queue's cell.
                    let q = match md
                        .as_ref()
                        .and_then(|(cs, _)| carrier_value(cache, cs.get(1).copied().flatten()))
                    {
                        Some(c) => {
                            let fcmp =
                                |p, a, b, n: &str| builder.build_float_compare(p, a, b, n).unwrap();
                            let zero = f32t.const_float(0.0);
                            let big = f32t.const_float(1.0e19f32 as f64);
                            let neg = fcmp(inkwell::FloatPredicate::OLT, c, zero, "pdvcf_qneg");
                            let c = builder
                                .build_select(neg, zero, c, "pdvcf_qlo")
                                .unwrap()
                                .into_float_value();
                            let over = fcmp(inkwell::FloatPredicate::OGT, c, big, "pdvcf_qbig");
                            builder
                                .build_select(over, big, c, "pdvcf_qc")
                                .unwrap()
                                .into_float_value()
                        }
                        None => g(2),
                    };
                    // A lowered `clear` (its count carrier, r 0; the seen count is word `PD_VCF_WORDS`).
                    if md
                        .as_ref()
                        .is_some_and(|(cs, _)| cs.first().copied().flatten().is_some())
                    {
                        let seen = pd_osc_word(
                            builder,
                            i32t,
                            c0,
                            super::PD_VCF_WORDS as u64,
                            "pdvcf_c_seenp",
                        );
                        let im = pd_osc_word(builder, i32t, c0, 1, "pdvcf_c_imp");
                        sigmeth_clear_words(
                            module,
                            builder,
                            f32t,
                            cache,
                            NodeId::from_untyped(*ni),
                            0,
                            seen,
                            &[c0, im],
                            "pdvcf_c",
                        );
                    }
                    pd_vcf_step(module, builder, f32t, i32t, g(0), g(1), q, g(3), c0, run)
                }
                FilterKind::PdSlop => cfilt_pd_slop(cx, cache, p),
                FilterKind::PdLopSig => {
                    // Pd's siglop_perf_vector; ins = [input, cutoff signal] (resolve), one output. The coefficient is
                    // formed per sample from the cutoff, as the scalar kernel forms its block's.
                    let g =
                        |j: usize| v[j].expect("pd lop~ signal-cutoff inputs are set (resolve)");
                    let conv = f.k.expect("pd lop~ signal-cutoff slot has k");
                    let coef = pd_lop_coef(builder, f32t, g(1), conv, "pdlopsig_coef");
                    let fb = builder
                        .build_float_sub(f32t.const_float(1.0), coef, "pdlopsig_fb")
                        .unwrap();
                    let y = pd_lop_step(builder, f32t, i32t, c0, g(0), coef, fb, run, p.blk);
                    (y, y)
                }
                FilterKind::PdCPole | FilterKind::PdCZero | FilterKind::PdCZeroRev => {
                    cfilt_pd_cfilt(cx, cache, p)
                }
                FilterKind::CPole | FilterKind::Vcf => cfilt_cpole(cx, p),
                FilterKind::CZero | FilterKind::CZeroRev => cfilt_czero(cx, p),
                _ => unreachable!("CFilt slot kind is cpole~/czero~/czero_rev~"),
            };
            if run
                && matches!(
                    kind,
                    FilterKind::PdSlop
                        | FilterKind::PdLopSig
                        | FilterKind::PdCPole
                        | FilterKind::PdVcf
                )
            {
                cache.insert(pd_tick_run_slot_key(*slot), re);
            }
            cache.insert(node_key(*ni), re);
            cache.insert(cfilt_out1_key(*ni), im);
            if *outlet == OutletIdx::new(0) {
                re
            } else {
                im
            }
        }
        _ => unreachable!("eval_cfilt lowers the complex filters"),
    }
}

/// One `Signal::CFilt` sample's node, slot, lowered inputs and state cells, for [`eval_cfilt`]'s per-kind functions.
#[derive(Clone, Copy)]
struct CFiltIn<'a, 'ctx> {
    ni: NodeId,
    kind: &'a FilterKind,
    f: &'a FilterInstance<'ctx>,
    v: &'a [Option<FloatValue<'ctx>>],
    c0: PointerValue<'ctx>,
    c1: PointerValue<'ctx>,
    run: bool,
    /// The samples after which the kernel flushes its state ([`pd_filt_period`]).
    blk: u64,
}

/// Pd's `slop~` (`slop_tilde_perform`).
fn cfilt_pd_slop<'ctx>(
    cx: EvalCx<'_, 'ctx>,
    cache: &mut EvalCache<'ctx>,
    p: CFiltIn<'_, 'ctx>,
) -> (FloatValue<'ctx>, FloatValue<'ctx>) {
    let EvalCx {
        module,
        builder,
        f32t,
        i32t,
        ..
    } = cx;
    let CFiltIn {
        ni, f, v, c0, run, ..
    } = p;
    // Pd's slop_tilde_perform; ins = the six signal inlets (resolve), one output.
    let g = |j: usize| v[j].expect("pd slop~ inputs are set (resolve)");
    let coef = f.k.expect("pd slop~ slot has k");
    // A lowered `set` (`slop_tilde_set`: `x_last` takes its value carrier; the seen count is word 2).
    if let Some((cs, _)) = sigmeth_md(module, ni) {
        let at = |r: usize| cs.get(r).copied().flatten();
        let seen = pd_osc_word(
            builder,
            i32t,
            c0,
            super::PD_FILT_WORDS as u64,
            "pdslop_seenp",
        );
        sigmeth_apply(
            builder,
            f32t,
            cache,
            at(0),
            seen,
            &[(at(1), c0)],
            "pdslop_m",
        );
    }
    let y = pd_slop_step(
        builder,
        f32t,
        i32t,
        c0,
        coef,
        [g(0), g(1), g(2), g(3), g(4), g(5)],
        run,
    );
    (y, y)
}

/// Pd's `cpole~`, `czero~` and `czero_rev~`.
fn cfilt_pd_cfilt<'ctx>(
    cx: EvalCx<'_, 'ctx>,
    cache: &mut EvalCache<'ctx>,
    p: CFiltIn<'_, 'ctx>,
) -> (FloatValue<'ctx>, FloatValue<'ctx>) {
    let EvalCx {
        module,
        builder,
        f32t,
        i32t,
        ..
    } = cx;
    let CFiltIn {
        ni,
        kind,
        f,
        v,
        c0,
        c1,
        run,
        blk,
    } = p;
    let ld =
        |p: PointerValue<'ctx>, n: &str| builder.build_load(f32t, p, n).unwrap().into_float_value();
    // Pd 0.56-5's kernels (d_filter.c) as the -ffast-math libpd.a
    // computes them (`objdump -d d_filter.o`):
    // ins = [nextre, nextim, coefre, coefim], all set in pd modes (resolve).
    let g = |j: usize| v[j].expect("pd cpole~ / czero~ inputs are set (resolve)");
    // cpole~'s one [`PD_CFILT_WORDS`] slot: lastim is word 1 (czero~'s are two cells).
    let c1 = if *kind == FilterKind::PdCPole {
        pd_osc_word(builder, i32t, c0, 1, "pdcp_imp")
    } else {
        c1
    };
    // A lowered `set` / `clear` (its carriers): the seen count is cpole~'s slot word 3, czero~'s
    // word 1 of its second cell.
    if let Some((cs, _)) = sigmeth_md(module, ni) {
        let seen = if *kind == FilterKind::PdCPole {
            pd_osc_word(builder, i32t, c0, 3, "pdcf_seenp")
        } else {
            let im = f.x1_ptr.expect("complex filter slot has two cells");
            pd_osc_word(builder, i32t, im, 1, "pdcf_seenp")
        };
        let at = |r: usize| cs.get(r).copied().flatten();
        sigmeth_apply(
            builder,
            f32t,
            cache,
            at(0),
            seen,
            &[(at(1), c0), (at(2), c1)],
            "pdcf_m",
        );
    }
    let (nr, ni, cr, ci) = (g(0), g(1), g(2), g(3));
    let lr = ld(c0, "pdcf_lr");
    let li = ld(c1, "pdcf_li");
    let x = [nr, ni, cr, ci];
    pd_cfilt_step(builder, f32t, i32t, *kind, c0, c1, x, lr, li, run, blk)
}

/// hvcc's `cpole~` (`__hv_cpole_f`) and vcf~'s inner `__cpole~f`.
fn cfilt_cpole<'ctx>(
    cx: EvalCx<'_, 'ctx>,
    p: CFiltIn<'_, 'ctx>,
) -> (FloatValue<'ctx>, FloatValue<'ctx>) {
    let EvalCx { builder, f32t, .. } = cx;
    let CFiltIn {
        kind, v, c0, c1, ..
    } = p;
    let ld =
        |p: PointerValue<'ctx>, n: &str| builder.build_load(f32t, p, n).unwrap().into_float_value();
    let mul = |a, b, n: &str| builder.build_float_mul(a, b, n).unwrap();
    // __hv_neg_f (`* -1.0f`) on each CONNECTED coefficient inlet,
    // hvcc's ZERO buffer (+0.0, no neg) on an unconnected one, then
    // __hv_cpole_f (HvSignalCPole.h, NONE):
    //   yr = xr - (b2*ymr - b3*ymi);  yi = xi - (b2*ymi + b3*ymr);
    //   ymr = yr; ymi = yi;     (ymr = ymi = 0 at sCPole_init)
    // vcf~'s inner `@hv_obj __cpole~f` takes its coefficients with NO neg
    // (hvcc's libs/pd/vcf~.pd).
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

/// hvcc's `czero~` and `czero_rev~` (their abstractions' generated C).
fn cfilt_czero<'ctx>(
    cx: EvalCx<'_, 'ctx>,
    p: CFiltIn<'_, 'ctx>,
) -> (FloatValue<'ctx>, FloatValue<'ctx>) {
    let EvalCx {
        builder,
        fma_fn,
        f32t,
        ..
    } = cx;
    let CFiltIn {
        kind, v, c0, c1, ..
    } = p;
    let ld =
        |p: PointerValue<'ctx>, n: &str| builder.build_load(f32t, p, n).unwrap().into_float_value();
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

/// Pd's `2 * 3.14159` (d_filter.c:43, 226), a C double.
#[allow(clippy::approx_constant)]
pub(super) const PD_FILT_TWOPI: f64 = 2.0 * 3.14159;

/// Pd's DSP block (libpd's tick) in samples; the lop~ / hip~ state flush runs after its last sample.
const PD_FILT_BLOCK: u64 = 64;

/// Module named metadata that build.rs adds only to a pd-mode module with a `lop~`, `rpole~` or `cpole~` in a canvas
/// below one tick (`unit::region::sub_tick_of_canvas`, `block~ N` with N < 64, lowered as a plain sub-patch). One node
/// per such filter: its node index and the canvas's `N`, as strings; [`pd_filt_period`] reads it. Pd performs that
/// canvas `64 / N` times a tick, so the filter's `PD_BIGORSMALL` flush runs after each `N` samples (`src/d_filter.c`).
pub(super) const PD_FILT_SUB_MD: &str = "pdlang.pd_filt_subtick";

/// The samples after which filter node `node` flushes its state: the canvas's `N` for a filter in
/// [`PD_FILT_SUB_MD`], else one tick ([`PD_FILT_BLOCK`]). Such a filter counts and flushes per sample in every loop.
pub(super) fn pd_filt_period(module: &Module<'_>, node: NodeId) -> u64 {
    if module.get_global_metadata_size(PD_FILT_SUB_MD) == 0 {
        return PD_FILT_BLOCK;
    }
    let key = node.to_string();
    module
        .get_global_metadata(PD_FILT_SUB_MD)
        .iter()
        .find_map(|md| {
            let v = md.get_node_values().unwrap_or_default();
            let s = |i: usize| -> Option<String> {
                let x = v.get(i).filter(|x| x.is_metadata_value())?;
                let m = x.into_metadata_value();
                let b = m.get_string_value()?;
                std::str::from_utf8(b).ok().map(str::to_string)
            };
            if s(0).as_deref() == Some(key.as_str()) {
                s(1).and_then(|n| n.parse().ok())
            } else {
                None
            }
        })
        .unwrap_or(PD_FILT_BLOCK)
}

/// The per-sample memo key whose presence tells the pd filters with a block-end flush (lop~, hip~, slop~, rpole~,
/// cpole~, vcf~, bp~) that the sample loop runs in runs that never cross a tick and flushes their state after a run that
/// ends a tick (`abi::emit_block_loop`): the sample then stores the unflushed state and leaves the block count to
/// the run's end. Without it (a cut tick, a `block~` region, a switched canvas) each sample counts and flushes.
/// A pd filter of such a loop records its filter slot under [`pd_tick_run_slot_key`], so the loop flushes it at a
/// tick's end (the value is the sample's unflushed state, unused). An exact pd `osc~` records its osc slot under
/// [`pd_tick_run_osc_key`], so the loop advances its block count and does Pd's block-end rounding of its phase at a
/// tick's end (`kernels::pd_osc_tick_round`; the value is the sample's output, unused). A pd-mode `tabosc4~` that
/// steps in tick runs ([`PD_TABOSC_RUN_KEY`]) records its slot under [`pd_tick_run_tabosc_key`], so the run's start
/// computes its `dphase` and the run's end keeps its tick index and, at a tick's end, renormalises its phase
/// (`tabsig::tabosc_run_start`, `tabosc_run_end`); that value is the table's accepted point count
/// (`tabsig::tabosc_npoints`) as a float constant.
pub(super) const PD_TICK_RUN_KEY: MemoKey = MemoKey::TickRun;

/// The filter slot of a [`pd_tick_run_slot_key`] key, if it is one.
pub(super) fn pd_tick_run_slot(key: MemoKey) -> Option<usize> {
    match key {
        MemoKey::TickRunSlot { slot } => Some(slot as usize),
        _ => None,
    }
}

/// Does this sample's loop flush the pd filters at its runs' ends ([`PD_TICK_RUN_KEY`])?
fn pd_tick_run(cache: &std::collections::HashMap<MemoKey, FloatValue<'_>>) -> bool {
    cache.contains_key(&PD_TICK_RUN_KEY)
}

/// The osc slot of a [`pd_tick_run_osc_key`] key, if it is one.
pub(super) fn pd_tick_run_osc(key: MemoKey) -> Option<usize> {
    match key {
        MemoKey::TickRunOsc { slot } => Some(slot as usize),
        _ => None,
    }
}

/// The slot and point count of a [`pd_tick_run_tabosc_key`] entry, if it is one.
pub(super) fn pd_tick_run_tabosc(key: MemoKey, v: FloatValue<'_>) -> Option<(usize, u32)> {
    let MemoKey::TickRunTabosc { slot } = key else {
        return None;
    };
    let np = v
        .get_constant()
        .expect("a tabosc tick-run entry holds its point count")
        .0;
    Some((slot as usize, np as u32))
}

/// The memo key whose presence (beside [`PD_TICK_RUN_KEY`], which a switched canvas removes) lets a pd-mode
/// `tabosc4~` of a fixed-length table step in tick runs: set by `abi::emit_block_loop` when the run's start sees
/// every message that reaches the object before the run's first sample (a block loop, whose header delivers them,
/// or a loop with no run-time queue).
pub(super) const PD_TABOSC_RUN_KEY: MemoKey = MemoKey::TaboscRun;

/// A run that carries a pd osc slot's double phase in a register, on a target with a double-precision FPU
/// (`compile::lowering_has_double_fpu`). `abi::emit_block_loop` seeds each sample with [`pd_phase_run_key`]`(slot)`,
/// the slot's double phase at the sample's start (`kernels::pd_phase_run_load`, an entry alloca's value: a register
/// after mem2reg), where a run's start sees every write to the slot's words before the run's first sample and none
/// comes inside the run: a block loop (its header delivers every message, a phase message among them) or a loop with
/// no control plan, never a cut tick. A signal-frequency exact `osc~` that steps in the tick run ([`pd_osc_runs`])
/// and, in a block loop ([`PD_PHASOR_RUN_KEY`]), a signal-frequency pd `phasor~` then step the double
/// (`kernels::pd_osc_run_sample_f64`, `kernels::pd_phasor_run_sample_f64`) and record the next one under
/// [`pd_phase_run_next_key`]`(slot)`, which the loop keeps for the next sample; the run's end stores the slot's
/// words from it (`kernels::pd_phase_run_store`) before an `osc~`'s tick-end rounding. Every other `osc~` and
/// `phasor~` (a message-driven or constant frequency, a switched canvas, a canvas below one tick) steps its words.
/// Returns the slots that may carry one, by slot (the pd slots that are not 1-word); none off such a target.
pub(super) fn pd_phase_run_slots(module: &Module<'_>, oscs: &[OscInstance<'_>]) -> Vec<usize> {
    if !crate::compile::lowering_has_double_fpu() {
        return Vec::new();
    }
    oscs.iter()
        .enumerate()
        .filter(|(_, o)| o.pd && !pd_osc_1word_node(module, o.node_index))
        .map(|(s, _)| s)
        .collect()
}

/// Present when a signal-frequency pd `phasor~` may carry its double phase over a run ([`pd_phase_run_slots`]): only in a
/// block loop, whose runs all end in the loop's run end (a loop with no block loop has runs only where a filter, an
/// `osc~` or a `tabosc4~` counts its place in the tick).
pub(super) const PD_PHASOR_RUN_KEY: MemoKey = MemoKey::PhasorRun;

/// Name of the module named metadata listing (one string node each) the `/~` boxes of Pd's scalar class in a libpd /
/// pdlang module: `over_new` (`src/d_arithmetic.c`) makes a `/~` with any creation argument the scalar class, whose
/// right inlet takes floats and whose perform routine multiplies by the reciprocal ([`eval_node`]'s `Signal::Div`).
/// A `/~` without one is the vector class, a division per sample with a 0 for a divisor of 0. The front-end passes
/// clear the argument of a `/~` whose right inlet takes messages (`insert_binop_vars` puts a message-driven `sig~`
/// there), so the class is read off the patch before them (`build::pd_div_scalar_nodes`) and travels here. Absent in
/// hvcc mode, which divides.
pub(super) const PD_DIV_SCALAR_MD: &str = "pdlang.pd_div_scalar";

/// Is the `Signal::Div` of memo key `key` a `/~` of Pd's scalar class ([`PD_DIV_SCALAR_MD`])?
pub(super) fn pd_div_scalar_node(module: &Module<'_>, key: MemoKey) -> bool {
    let Some(node) = key.as_node() else {
        return false;
    };
    if module.get_global_metadata_size(PD_DIV_SCALAR_MD) == 0 {
        return false;
    }
    let key = node.to_string();
    module
        .get_global_metadata(PD_DIV_SCALAR_MD)
        .iter()
        .any(|md| {
            md.get_node_values().unwrap_or_default().iter().any(|v| {
                v.is_metadata_value()
                    && v.into_metadata_value().get_string_value() == Some(key.as_bytes())
            })
        })
}

/// Does `osc~` node `node`'s slot step in a tick run ([`PD_TICK_RUN_KEY`]), leaving its block count and rounding to
/// the run's end? Only an exact pd slot (a pd module, whose `osc~` slots all hold [`kernels::PD_OSC_WORDS`] words, and
/// not a 1-word slot) in a tick-run loop, outside a canvas below one tick (whose phase rounds every `N` samples,
/// inside the run: [`kernels::pd_osc_period`]). The caller records the slot ([`pd_tick_run_osc_key`]) when it does.
pub(super) fn pd_osc_runs(
    module: &Module<'_>,
    cache: &std::collections::HashMap<MemoKey, FloatValue<'_>>,
    one_word: bool,
    node: NodeId,
) -> bool {
    !one_word
        && module.get_global(PD_COSTAB).is_some()
        && pd_tick_run(cache)
        && pd_osc_period(module, node.untyped()) == 64
}

/// Can any of `oscs` be an exact pd `osc~` slot ([`pd_osc_runs`])? Then the sample loop runs in tick runs. A pd-mode
/// `phasor~` slot counts too (the slots do not say which object they are): its loop then has the tick-run header
/// and no run end.
pub(super) fn pd_osc_tick_run_on(module: &Module<'_>, oscs: &[OscInstance<'_>]) -> bool {
    module.get_global(PD_COSTAB).is_some()
        && oscs
            .iter()
            .any(|o| o.pd && !pd_osc_1word_node(module, o.node_index))
}

/// Is this a pd filter kind with a block-end flush (the kinds [`pd_tick_flush_cells`] knows)?
pub(super) fn pd_tick_flush_kind(kind: FilterKind) -> bool {
    matches!(
        kind,
        FilterKind::PdLop
            | FilterKind::PdHip
            | FilterKind::PdSlop
            | FilterKind::PdLopSig
            | FilterKind::PdRPole
            | FilterKind::PdCPole
            | FilterKind::PdVcf
            | FilterKind::PdBp
    )
}

/// The cells of a pd filter slot with a block-end flush: its block count (i32) and the f32 state words the flush
/// stores as 0 when `PD_BIGORSMALL`. `None` for every other kind.
pub(super) fn pd_tick_flush_cells<'ctx>(
    builder: &Builder<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    l: &FilterInstance<'ctx>,
) -> Option<(PointerValue<'ctx>, Vec<PointerValue<'ctx>>)> {
    match l.kind {
        FilterKind::PdLop
        | FilterKind::PdHip
        | FilterKind::PdSlop
        | FilterKind::PdLopSig
        | FilterKind::PdRPole => Some((
            pd_osc_word(builder, i32t, l.ym_ptr, 1, "pdtr_np"),
            vec![l.ym_ptr],
        )),
        // cpole~ and vcf~ share the layout: re, im, then the block count (`kernels::PD_VCF_WORDS`)
        FilterKind::PdCPole | FilterKind::PdVcf => Some((
            pd_osc_word(builder, i32t, l.ym_ptr, 2, "pdtr_np"),
            vec![
                l.ym_ptr,
                pd_osc_word(builder, i32t, l.ym_ptr, 1, "pdtr_imp"),
            ],
        )),
        FilterKind::PdBp => l.bq.as_ref().map(|q| (q.ym1, vec![q.xm1, q.xm2])),
        _ => None,
    }
}

/// pdlang mode's `minmax-nm`: add `nnan nsz` to each compare and select of a `max~` / `min~` / `clip~`, so LLVM may
/// turn the pair into the target's own min / max (Cortex-M7 `vmaxnm` / `vminnm`, x86 `maxss`); the value then differs
/// from Pd's only for a NaN or a signed zero. A value the builder folded to a constant has no instruction to mark.
fn mark_nnan_nsz(insts: &[Option<inkwell::values::InstructionValue<'_>>]) {
    use inkwell::values::FastMathFlags as F;
    for inst in insts.iter().flatten() {
        if let Ok(flags) = inst.get_fast_math_flags() {
            let _ = inst.set_fast_math_flags(flags | F::NoNaNs | F::NoSignedZeros);
        }
    }
}

/// `a > b ? a : b` (the reference's `maxss`: NaN or a tie gives `b`).
fn pd_maxss<'ctx>(
    builder: &Builder<'ctx>,
    a: FloatValue<'ctx>,
    b: FloatValue<'ctx>,
    name: &str,
) -> FloatValue<'ctx> {
    let c = builder
        .build_float_compare(inkwell::FloatPredicate::OGT, a, b, &format!("{}_c", name))
        .unwrap();
    builder
        .build_select(c, a, b, name)
        .unwrap()
        .into_float_value()
}

/// `a < b ? a : b` (the reference's `minss`).
fn pd_minss<'ctx>(
    builder: &Builder<'ctx>,
    a: FloatValue<'ctx>,
    b: FloatValue<'ctx>,
    name: &str,
) -> FloatValue<'ctx> {
    let c = builder
        .build_float_compare(inkwell::FloatPredicate::OLT, a, b, &format!("{}_c", name))
        .unwrap();
    builder
        .build_select(c, a, b, name)
        .unwrap()
        .into_float_value()
}

/// One sample of Pd 0.56-5's `slop~` (`slop_tilde_perform`, d_filter.c) as the `-ffast-math` libpd.a computes it
/// (`objdump -d d_filter.o`; every operation is binary32, no fma):
/// - `diff = in - last`; the three increments are `freq * coef`, `posfreq * coef`, `negfreq * coef`, each clamped with
///   `minss 1` then `maxss 0` (a NaN becomes 1, a -0 becomes +0), the two limits with `maxss 0` (a NaN becomes 0);
/// - `diff > maxdiff` (ordered): `posinc * (diff - maxdiff) + inc * maxdiff`; else `-mindiff > diff` (ordered):
///   `neginc * (diff + mindiff) - inc * mindiff`; else `inc * diff`;
/// - `last = out = last + diffinc`, then the block-end flush of `last` ([`pd_filt_store`]).
///
/// `ins` = the six signal inlets' samples in Pd's order (input, frequency, negative limit, negative frequency,
/// positive limit, positive frequency); `coef` is the slot's `x_coef`; `base` the [`PD_FILT_WORDS`] slot.
pub(super) fn pd_slop_step<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    base: PointerValue<'ctx>,
    coef: FloatValue<'ctx>,
    ins: [FloatValue<'ctx>; 6],
    run: bool,
) -> FloatValue<'ctx> {
    let [x, freq, neglimit, negfreq, poslimit, posfreq] = ins;
    let zero = f32t.const_float(0.0);
    let one = f32t.const_float(1.0);
    let b = builder;
    let last = b
        .build_load(f32t, base, "pdslop_last")
        .unwrap()
        .into_float_value();
    let diff = b.build_float_sub(x, last, "pdslop_diff").unwrap();
    let inc_of = |f: FloatValue<'ctx>, n: &str| {
        let m = b.build_float_mul(f, coef, &format!("{}_m", n)).unwrap();
        let lo = pd_minss(b, m, one, &format!("{}_lo", n));
        pd_maxss(b, lo, zero, n)
    };
    let inc = inc_of(freq, "pdslop_inc");
    let posinc = inc_of(posfreq, "pdslop_pinc");
    let neginc = inc_of(negfreq, "pdslop_ninc");
    let maxdiff = pd_maxss(b, poslimit, zero, "pdslop_maxd");
    let mindiff = pd_maxss(b, neglimit, zero, "pdslop_mind");
    // The three outcomes, then the two ordered compares pick one (no side effect in either).
    let over = b.build_float_sub(diff, maxdiff, "pdslop_over").unwrap();
    let pp = b.build_float_mul(posinc, over, "pdslop_pp").unwrap();
    let pl = b.build_float_mul(inc, maxdiff, "pdslop_pl").unwrap();
    let pos = b.build_float_add(pp, pl, "pdslop_pos").unwrap();
    let under = b.build_float_add(diff, mindiff, "pdslop_under").unwrap();
    let np = b.build_float_mul(neginc, under, "pdslop_np").unwrap();
    let nl = b.build_float_mul(inc, mindiff, "pdslop_nl").unwrap();
    let neg = b.build_float_sub(np, nl, "pdslop_neg").unwrap();
    let mid = b.build_float_mul(inc, diff, "pdslop_mid").unwrap();
    let is_pos = b
        .build_float_compare(inkwell::FloatPredicate::OGT, diff, maxdiff, "pdslop_ispos")
        .unwrap();
    let nmin = b.build_float_neg(mindiff, "pdslop_nmind").unwrap();
    let is_neg = b
        .build_float_compare(inkwell::FloatPredicate::OGT, nmin, diff, "pdslop_isneg")
        .unwrap();
    let lower = b
        .build_select(is_neg, neg, mid, "pdslop_lo2")
        .unwrap()
        .into_float_value();
    let diffinc = b
        .build_select(is_pos, pos, lower, "pdslop_inc2")
        .unwrap()
        .into_float_value();
    let out = b.build_float_add(last, diffinc, "pdslop_out").unwrap();
    pd_filt_store(b, f32t, i32t, base, out, "pdslop", run, PD_FILT_BLOCK);
    out
}

/// Pd's lop~ `x_conversion = (2*3.14159)/s_sr` (d_filter.c:226): a double divide by the
/// f32 sample rate, rounded to f32. `sr` is the runtime rate (f64).
pub(super) fn pd_lop_conv<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    sr: FloatValue<'ctx>,
    name: &str,
) -> FloatValue<'ctx> {
    let f64t = sr.get_type();
    let srf = builder
        .build_float_trunc(sr, f32t, &format!("{}_srf", name))
        .unwrap();
    let srd = builder
        .build_float_ext(srf, f64t, &format!("{}_srd", name))
        .unwrap();
    let q = builder
        .build_float_div(f64t.const_float(PD_FILT_TWOPI), srd, &format!("{}_q", name))
        .unwrap();
    builder.build_float_trunc(q, f32t, name).unwrap()
}

/// siglop_perf_scalar's `coef = newhz * x_conversion` clamped to [0, 1] (d_filter.c:181-185)
/// as the reference computes it: `mulss`, `maxss 0`, `minss 1`.
pub(super) fn pd_lop_coef<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    hz: FloatValue<'ctx>,
    conv: FloatValue<'ctx>,
    name: &str,
) -> FloatValue<'ctx> {
    let c = builder
        .build_float_mul(hz, conv, &format!("{}_x", name))
        .unwrap();
    let c = pd_maxss(builder, c, f32t.const_float(0.0), &format!("{}_mx", name));
    pd_minss(builder, c, f32t.const_float(1.0), name)
}

/// sighip_ft1's coefficient (d_filter.c:38-46) as the reference computes it: `f = maxss(f, 0)`,
/// `c = (float)(1 - ((double)f * (2*3.14159)) / (double)x_sr)`, then `minss 1`, `maxss 0`. `srf` is Pd's `x_sr` (f32).
/// Under `-fprecision=single` the same formula in binary32: `1.0f - (f * (float)(2*3.14159)) / x_sr`.
pub(super) fn pd_hip_coef<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    hz: FloatValue<'ctx>,
    srf: FloatValue<'ctx>,
    name: &str,
) -> FloatValue<'ctx> {
    let f = pd_maxss(builder, hz, f32t.const_float(0.0), &format!("{}_f", name));
    if super::delay::single_precision() {
        let m = builder
            .build_float_mul(
                f,
                f32t.const_float(PD_FILT_TWOPI as f32 as f64),
                &format!("{}_m", name),
            )
            .unwrap();
        let w = builder
            .build_float_div(m, srf, &format!("{}_w", name))
            .unwrap();
        let c = builder
            .build_float_sub(f32t.const_float(1.0), w, &format!("{}_c0", name))
            .unwrap();
        let c = pd_minss(builder, c, f32t.const_float(1.0), &format!("{}_mn", name));
        return pd_maxss(builder, c, f32t.const_float(0.0), name);
    }
    let f64t = f32t.get_context().f64_type();
    let fd = builder
        .build_float_ext(f, f64t, &format!("{}_fd", name))
        .unwrap();
    let srd = builder
        .build_float_ext(srf, f64t, &format!("{}_srd", name))
        .unwrap();
    let m = builder
        .build_float_mul(fd, f64t.const_float(PD_FILT_TWOPI), &format!("{}_m", name))
        .unwrap();
    let w = builder
        .build_float_div(m, srd, &format!("{}_w", name))
        .unwrap();
    let c = builder
        .build_float_sub(f64t.const_float(1.0), w, &format!("{}_cd", name))
        .unwrap();
    let c = builder
        .build_float_trunc(c, f32t, &format!("{}_c0", name))
        .unwrap();
    let c = pd_minss(builder, c, f32t.const_float(1.0), &format!("{}_mn", name));
    pd_maxss(builder, c, f32t.const_float(0.0), name)
}

/// sighip_perform's `normal = 0.5*(1+coef)` (d_filter.c:61), which the reference computes in
/// f32 as `(1 + coef) * 0.5f`.
pub(super) fn pd_hip_normal<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    coef: FloatValue<'ctx>,
    name: &str,
) -> FloatValue<'ctx> {
    let s = builder
        .build_float_add(f32t.const_float(1.0), coef, &format!("{}_s", name))
        .unwrap();
    builder
        .build_float_mul(s, f32t.const_float(0.5), name)
        .unwrap()
}

/// The end of one sample of a pd-mode lop~ / hip~ slot ([`PD_FILT_WORDS`]): store `last`,
/// flushed to 0 when this sample ends Pd's 64-sample block and `PD_BIGORSMALL(last)` (m_pd.h:940-945: bit 29 of the
/// f32 bits equals bit 30), and advance the block count. In a tick-run loop (`run`, [`PD_TICK_RUN_KEY`]) only the
/// store: the loop counts and flushes at its runs' ends. `block`: the samples of Pd's perform, after which the flush
/// runs ([`pd_filt_period`]).
#[allow(clippy::too_many_arguments)]
fn pd_filt_store<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    base: PointerValue<'ctx>,
    last: FloatValue<'ctx>,
    p: &str,
    run: bool,
    block: u64,
) {
    if run {
        builder.build_store(base, last).unwrap();
        return;
    }
    let pn = pd_osc_word(builder, i32t, base, 1, &format!("{}_np", p));
    let n = builder
        .build_load(i32t, pn, &format!("{}_n", p))
        .unwrap()
        .into_int_value();
    let n1 = builder
        .build_int_add(n, i32t.const_int(1, false), &format!("{}_n1", p))
        .unwrap();
    let end = builder
        .build_int_compare(
            IntPredicate::EQ,
            n1,
            i32t.const_int(block, false),
            &format!("{}_end", p),
        )
        .unwrap();
    let n2 = builder
        .build_select(end, i32t.const_zero(), n1, &format!("{}_n2", p))
        .unwrap()
        .into_int_value();
    builder.build_store(pn, n2).unwrap();
    let bits = builder
        .build_bit_cast(last, i32t, &format!("{}_bits", p))
        .unwrap()
        .into_int_value();
    let m = i32t.const_int(0x2000_0000, false);
    let a = builder.build_and(bits, m, &format!("{}_ba", p)).unwrap();
    let s = builder
        .build_right_shift(bits, i32t.const_int(1, false), false, &format!("{}_bs", p))
        .unwrap();
    let c = builder.build_and(s, m, &format!("{}_bc", p)).unwrap();
    let big = builder
        .build_int_compare(IntPredicate::EQ, a, c, &format!("{}_big", p))
        .unwrap();
    let fl = builder.build_and(end, big, &format!("{}_fl", p)).unwrap();
    let v = builder
        .build_select(fl, f32t.const_float(0.0), last, &format!("{}_st", p))
        .unwrap();
    builder.build_store(base, v).unwrap();
}

/// One sample of Pd 0.56-5's lop~ (`siglop_perf_scalar`, d_filter.c:170-196) as the
/// reference libpd.a computes it: `last = last * (1 - coef) + in * coef` (two `mulss`, one `addss`, no fma), then
/// the block-end flush after each `block` samples. `coef` / `fb` are the block's coefficient and `1 - coef`.
#[allow(clippy::too_many_arguments)]
pub(super) fn pd_lop_step<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    base: PointerValue<'ctx>,
    x: FloatValue<'ctx>,
    coef: FloatValue<'ctx>,
    fb: FloatValue<'ctx>,
    run: bool,
    block: u64,
) -> FloatValue<'ctx> {
    let last = builder
        .build_load(f32t, base, "pdlop_last")
        .unwrap()
        .into_float_value();
    let a = builder.build_float_mul(last, fb, "pdlop_fl").unwrap();
    let b = builder.build_float_mul(x, coef, "pdlop_xc").unwrap();
    let y = builder.build_float_add(a, b, "pdlop_y").unwrap();
    pd_filt_store(builder, f32t, i32t, base, y, "pdlop", run, block);
    y
}

/// One sample of Pd 0.56-5's hip~ (`sighip_perform`, d_filter.c:49-111) as the reference
/// computes it: for `coef < 1`, `new = coef * last + in`, `out = (new - last) * normal`, `last = new`; otherwise
/// `out = in` and `last = 0` (the block's `c_x = 0`). Then the block-end flush.
#[allow(clippy::too_many_arguments)]
pub(super) fn pd_hip_step<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    base: PointerValue<'ctx>,
    x: FloatValue<'ctx>,
    coef: FloatValue<'ctx>,
    normal: FloatValue<'ctx>,
    run: bool,
) -> FloatValue<'ctx> {
    let last = builder
        .build_load(f32t, base, "pdhip_last")
        .unwrap()
        .into_float_value();
    let lt1 = builder
        .build_float_compare(
            inkwell::FloatPredicate::OLT,
            coef,
            f32t.const_float(1.0),
            "pdhip_lt1",
        )
        .unwrap();
    let p = builder.build_float_mul(coef, last, "pdhip_p").unwrap();
    let new = builder.build_float_add(p, x, "pdhip_new").unwrap();
    let d = builder.build_float_sub(new, last, "pdhip_d").unwrap();
    let o = builder.build_float_mul(d, normal, "pdhip_o").unwrap();
    let out = builder
        .build_select(lt1, o, x, "pdhip_out")
        .unwrap()
        .into_float_value();
    let next = builder
        .build_select(lt1, new, f32t.const_float(0.0), "pdhip_next")
        .unwrap()
        .into_float_value();
    pd_filt_store(builder, f32t, i32t, base, next, "pdhip", run, PD_FILT_BLOCK);
    out
}

/// One sample of Pd 0.56-5's hip~ where its coefficient is known to be below 1 for the whole run (`sighip_perform`'s
/// first loop, d_filter.c:62-71, which Pd picks once per block): `new = coef * last + in`,
/// `out = (new - last) * normal`, `last = new`, the same operations as [`pd_hip_step`]'s filter branch. Then the
/// block-end flush.
#[allow(clippy::too_many_arguments)]
pub(super) fn pd_hip_step_lt1<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    base: PointerValue<'ctx>,
    x: FloatValue<'ctx>,
    coef: FloatValue<'ctx>,
    normal: FloatValue<'ctx>,
    run: bool,
) -> FloatValue<'ctx> {
    let last = builder
        .build_load(f32t, base, "pdhip_last")
        .unwrap()
        .into_float_value();
    let p = builder.build_float_mul(coef, last, "pdhip_p").unwrap();
    let new = builder.build_float_add(p, x, "pdhip_new").unwrap();
    let d = builder.build_float_sub(new, last, "pdhip_d").unwrap();
    let o = builder.build_float_mul(d, normal, "pdhip_o").unwrap();
    pd_filt_store(builder, f32t, i32t, base, new, "pdhip", run, PD_FILT_BLOCK);
    o
}

/// A pd-mode `hip~`'s coefficient and gain for a run, from what a sample of the run recorded in `cache`
/// ([`hip_step_key`], [`hip_cut_key`]): the cutoff's coefficient and `normal` (as the sample computes them), or the
/// slot's init-time constants. `None` when the sample did not step the slot.
pub(super) fn pd_hip_run_coef<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    lops: &[FilterInstance<'ctx>],
    cache: &std::collections::HashMap<MemoKey, FloatValue<'ctx>>,
    slot: usize,
) -> Option<(FloatValue<'ctx>, FloatValue<'ctx>)> {
    let k = *cache.get(&hip_step_key(slot))?;
    Some(match cache.get(&hip_cut_key(slot)) {
        Some(&hz) => {
            let c = pd_hip_coef(builder, f32t, hz, k, &format!("pdhip{}_rcoef", slot));
            (
                c,
                pd_hip_normal(builder, f32t, c, &format!("pdhip{}_rnormal", slot)),
            )
        }
        None => (k, lops[slot].g.expect("constant pd hip~ slot has normal")),
    })
}

/// The pd-mode `hip~` slots a sample stepped with its per-sample test ([`hip_step_key`]), by slot.
pub(super) fn pd_hip_step_slots(
    cache: &std::collections::HashMap<MemoKey, FloatValue<'_>>,
) -> Vec<usize> {
    let mut v: Vec<usize> = cache
        .keys()
        .filter_map(|k| match k {
            MemoKey::HipStep { slot } => Some(*slot as usize),
            _ => None,
        })
        .collect();
    v.sort_unstable();
    v
}

/// One sample of Pd 0.56-5's `sigbiquad_perform` (d_filter.c) as the `-ffast-math` libpd.a
/// computes it (f32, no fma):
///   w = (in + fb1 * last) + fb2 * prev
///   PD_BIGORSMALL(w): out = ff2 * last + ff3 * prev, w = 0;  else: out = (ff3 * prev + ff2 * last) + ff1 * w
///   prev = last; last = w
/// `last` / `prev` are the slot's `xm1` / `xm2`. The coefficients are the slot's constants (Pd's fb1 fb2 ff1 ff2 ff3, see
/// `FilterKind::PdBiquad`), or a queue-driven biquad~'s cells loaded this sample (`pd_bq_coef_key`).
#[allow(clippy::too_many_arguments)]
fn pd_biquad_sample<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    q: &BiquadState<'ctx>,
    ni: NodeId,
    x: FloatValue<'ctx>,
    cache: &std::collections::HashMap<MemoKey, FloatValue<'ctx>>,
) -> FloatValue<'ctx> {
    let c = |j: usize, k: FloatValue<'ctx>| {
        cache
            .get(&pd_bq_coef_key(ni.untyped(), j))
            .copied()
            .unwrap_or(k)
    };
    let (fb1, fb2, ff1, ff2, ff3) = (c(0, q.a1), c(1, q.a2), c(2, q.b0), c(3, q.b1), c(4, q.b2));
    let ld =
        |p: PointerValue<'ctx>, n: &str| builder.build_load(f32t, p, n).unwrap().into_float_value();
    let last = ld(q.xm1, "pdbq_last");
    let prev = ld(q.xm2, "pdbq_prev");
    let m = |a: FloatValue<'ctx>, b: FloatValue<'ctx>, n: &str| {
        builder.build_float_mul(a, b, n).unwrap()
    };
    let a = |a: FloatValue<'ctx>, b: FloatValue<'ctx>, n: &str| {
        builder.build_float_add(a, b, n).unwrap()
    };
    let w0 = a(x, m(fb1, last, "pdbq_fl"), "pdbq_w0");
    let w = a(w0, m(fb2, prev, "pdbq_fp"), "pdbq_w");
    let big = pd_cfilt_bigorsmall(builder, i32t, w, "pdbq");
    let base = a(
        m(ff2, last, "pdbq_gl"),
        m(ff3, prev, "pdbq_gp"),
        "pdbq_base",
    );
    let full = a(base, m(ff1, w, "pdbq_gw"), "pdbq_full");
    let out = builder
        .build_select(big, base, full, "pdbq_out")
        .unwrap()
        .into_float_value();
    let wn = builder
        .build_select(big, f32t.const_zero(), w, "pdbq_wn")
        .unwrap()
        .into_float_value();
    builder.build_store(q.xm2, last).unwrap();
    builder.build_store(q.xm1, wn).unwrap();
    out
}

/// Module named metadata that build.rs adds only to a libpd / pdlang-mode module with a filter whose left-inlet methods
/// are lowered (`pdlang_control`'s `desugar::pd_sigmeth_inlets`): one node per such filter, the filter's node index,
/// then each of its carriers' node index (`-` for none, [`super::resolve::sigmeth_carriers`] order), then for a `bp~`
/// its creation fc and q as f32 bits, each after a `#`. The kernels have no Patch access; [`sigmeth_md`] reads it.
pub(super) const PD_SIGMETH_MD: &str = "pdlang.pd_sigmeth";

/// The class shape of a filter whose left-inlet methods are lowered: (its Pd inlets, its carriers), as
/// `desugar::sigmeth_class` (`vcf~`'s, `osc~`'s, `phasor~`'s and `hip~`'s `ft1` need none: each is routed into the
/// float inlet that calls it; `hip~`'s / `lop~`'s / `vcf~`'s `clear` has one, its count; `bp~`'s fc, q and `clear`
/// count three; `biquad~`'s `set` / `clear` three, the count and its two state words; `slop~`'s `set` and `noise~`'s
/// `seed` two, the count and the value).
pub(super) fn sigmeth_shape(name: &str) -> Option<(usize, usize)> {
    match name {
        "rpole~" | "rzero~" | "rzero_rev~" => Some((2, 2)),
        "cpole~" | "czero~" | "czero_rev~" => Some((4, 3)),
        "samphold~" => Some((2, 4)),
        "bp~" => Some((3, 3)),
        "vcf~" => Some((3, 2)),
        "hip~" => Some((2, 2)),
        "lop~" => Some((2, 1)),
        "biquad~" => Some((1, 3)),
        "slop~" => Some((6, 2)),
        "noise~" => Some((1, 2)),
        _ => None,
    }
}

/// `noise~`'s lowered `seed` (`desugar::SigMethRole::SeedGen` / `SeedVal`), before the kernel reads its state: when the
/// count carrier holds another count than the `seen` word (word 1 of the state `x`), the state becomes the value
/// carrier's `(int)` (Pd's `noise_float`: `x_val = (int)f` between DSP ticks) and `seen` takes the count.
fn sigmeth_seed<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    cache: &std::collections::HashMap<MemoKey, FloatValue<'ctx>>,
    node: NodeId,
    x: PointerValue<'ctx>,
) {
    let Some((cs, _)) = sigmeth_md(module, node) else {
        return;
    };
    let (Some(g), Some(v)) = (
        carrier_value(cache, cs.first().copied().flatten()),
        carrier_value(cache, cs.get(1).copied().flatten()),
    ) else {
        return;
    };
    let seen = pd_osc_word(builder, i32t, x, 1, "pdnoise_seenp");
    let s = builder
        .build_load(f32t, seen, "pdnoise_seen")
        .unwrap()
        .into_float_value();
    let new = builder
        .build_float_compare(inkwell::FloatPredicate::UNE, g, s, "pdnoise_new")
        .unwrap();
    let old = builder
        .build_load(i32t, x, "pdnoise_old")
        .unwrap()
        .into_int_value();
    let iv = builder
        .build_float_to_signed_int(v, i32t, "pdnoise_seed")
        .unwrap();
    let w = builder.build_select(new, iv, old, "pdnoise_set").unwrap();
    builder.build_store(x, w).unwrap();
    builder.build_store(seen, g).unwrap();
}

/// `hip~`'s / `lop~`'s lowered `clear` (`desugar::SigMethRole::ClearGen`, carrier `r`), before the kernel reads
/// `last`: when the count carrier holds another count than the `seen` word, `last` (word 0 of `base`) becomes 0 and
/// `seen` takes the count (Pd's `sighip_clear` / `siglop_clear`: `c_x = 0` between DSP ticks).
#[allow(clippy::too_many_arguments)]
fn sigmeth_clear<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    cache: &std::collections::HashMap<MemoKey, FloatValue<'ctx>>,
    node: NodeId,
    r: usize,
    base: PointerValue<'ctx>,
    p: &str,
) {
    let Some((cs, _)) = sigmeth_md(module, node) else {
        return;
    };
    let Some(g) = carrier_value(cache, cs.get(r).copied().flatten()) else {
        return;
    };
    let seen = pd_osc_word(
        builder,
        i32t,
        base,
        super::PD_FILT_WORDS as u64,
        &format!("{}_seenp", p),
    );
    sigmeth_zero(builder, f32t, g, seen, &[base], p);
}

/// `bp~`'s / `vcf~`'s lowered `clear` (`desugar::SigMethRole::ClearGen`, their last carrier `r`), before the kernel
/// reads its state: as [`sigmeth_clear`], with the two state words `words` zeroed and the seen count at `seen` (Pd's
/// `sigbp_clear`: `c_x1 = c_x2 = 0`; `sigvcf_clear`: `c_re = c_im = 0`).
#[allow(clippy::too_many_arguments)]
fn sigmeth_clear_words<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    cache: &std::collections::HashMap<MemoKey, FloatValue<'ctx>>,
    node: NodeId,
    r: usize,
    seen: PointerValue<'ctx>,
    words: &[PointerValue<'ctx>],
    p: &str,
) {
    let Some((cs, _)) = sigmeth_md(module, node) else {
        return;
    };
    let Some(g) = carrier_value(cache, cs.get(r).copied().flatten()) else {
        return;
    };
    sigmeth_zero(builder, f32t, g, seen, words, p);
}

/// When the count `g` differs from the `seen` word, each of `words` becomes 0; `seen` takes the count.
fn sigmeth_zero<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    g: FloatValue<'ctx>,
    seen: PointerValue<'ctx>,
    words: &[PointerValue<'ctx>],
    p: &str,
) {
    let s = builder
        .build_load(f32t, seen, &format!("{}_seen", p))
        .unwrap()
        .into_float_value();
    let new = builder
        .build_float_compare(inkwell::FloatPredicate::UNE, g, s, &format!("{}_new", p))
        .unwrap();
    for (j, w) in words.iter().enumerate() {
        let sfx = if j == 0 { String::new() } else { j.to_string() };
        let old = builder
            .build_load(f32t, *w, &format!("{}_old{}", p, sfx))
            .unwrap()
            .into_float_value();
        let v = builder
            .build_select(new, f32t.const_zero(), old, &format!("{}_clr{}", p, sfx))
            .unwrap();
        builder.build_store(*w, v).unwrap();
    }
    builder.build_store(seen, g).unwrap();
}

/// [`PD_SIGMETH_MD`]'s entry of filter node `node`: its carriers and the values after them, or `None` (no entry: its
/// methods, if any, are not lowered and its kernel is unchanged).
pub(super) fn sigmeth_md(
    module: &Module<'_>,
    node: NodeId,
) -> Option<(Vec<Option<NodeId>>, Vec<u32>)> {
    if module.get_global_metadata_size(PD_SIGMETH_MD) == 0 {
        return None;
    }
    let key = node.to_string();
    module
        .get_global_metadata(PD_SIGMETH_MD)
        .iter()
        .find_map(|md| {
            let vals: Vec<String> = md
                .get_node_values()
                .unwrap_or_default()
                .iter()
                .filter(|v| v.is_metadata_value())
                .filter_map(|v| {
                    v.into_metadata_value()
                        .get_string_value()
                        .map(|s| String::from_utf8_lossy(s).into_owned())
                })
                .collect();
            if vals.first() != Some(&key) {
                return None;
            }
            let rest = &vals[1..];
            Some((
                rest.iter()
                    .filter(|v| !v.starts_with('#'))
                    .map(|v| v.parse::<usize>().ok().map(NodeId::new))
                    .collect(),
                rest.iter()
                    .filter_map(|v| v.strip_prefix('#'))
                    .filter_map(|v| v.parse::<u32>().ok())
                    .collect(),
            ))
        })
}

/// Every filter-method carrier node [`PD_SIGMETH_MD`] lists, of every filter.
pub(super) fn sigmeth_carrier_nodes(module: &Module<'_>) -> Vec<NodeId> {
    if module.get_global_metadata_size(PD_SIGMETH_MD) == 0 {
        return Vec::new();
    }
    module
        .get_global_metadata(PD_SIGMETH_MD)
        .iter()
        .flat_map(|md| {
            md.get_node_values()
                .unwrap_or_default()
                .into_iter()
                .skip(1)
                .filter(|v| v.is_metadata_value())
                .filter_map(|v| {
                    v.into_metadata_value().get_string_value().and_then(|s| {
                        std::str::from_utf8(s)
                            .ok()?
                            .parse::<usize>()
                            .ok()
                            .map(NodeId::new)
                    })
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

/// The value carrier `c` holds this sample (seeded into `cache` with every message-driven `sig~`'s, after the sample's
/// due messages; in a later segment of a cut tick from its cell, which holds the tick start's value), if it is there.
fn carrier_value<'ctx>(
    cache: &std::collections::HashMap<MemoKey, FloatValue<'ctx>>,
    c: Option<NodeId>,
) -> Option<FloatValue<'ctx>> {
    c.and_then(|c| cache.get(&node_key(c.untyped())).copied())
}

/// A filter's lowered `set` / `clear` / `reset` (`desugar::SigMethRole`), before its kernel reads its state: when the
/// generation carrier `gen` holds another count than the `seen` word (the last count applied, 0 at init), each
/// `(value carrier, state word)` pair stores the carrier's value into the word, and `seen` takes the count. So a
/// method is applied once, at the first sample after it, as Pd writes the state between DSP ticks.
fn sigmeth_apply<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    cache: &std::collections::HashMap<MemoKey, FloatValue<'ctx>>,
    gen: Option<NodeId>,
    seen: PointerValue<'ctx>,
    writes: &[(Option<NodeId>, PointerValue<'ctx>)],
    p: &str,
) {
    let Some(g) = carrier_value(cache, gen) else {
        return;
    };
    let ld = |ptr: PointerValue<'ctx>, n: &str| {
        builder.build_load(f32t, ptr, n).unwrap().into_float_value()
    };
    let s = ld(seen, &format!("{}_seen", p));
    let new = builder
        .build_float_compare(inkwell::FloatPredicate::UNE, g, s, &format!("{}_new", p))
        .unwrap();
    for (j, (c, ptr)) in writes.iter().enumerate() {
        let Some(v) = carrier_value(cache, *c) else {
            continue;
        };
        let old = ld(*ptr, &format!("{}_old{}", p, j));
        let w = builder
            .build_select(new, v, old, &format!("{}_set{}", p, j))
            .unwrap()
            .into_float_value();
        builder.build_store(*ptr, w).unwrap();
    }
    builder.build_store(seen, g).unwrap();
}

/// Pd's `sigbp_docoef` (`src/d_filter.c`) as [`super::pd_bp_coefs_ir`] computes it, with the q a run-time value too:
/// a `bp~` whose q its carrier holds ([`PD_SIGMETH_MD`]). `q' = q < 0 ? 0 : q` and the `(double) q' < 0.001` branch
/// become selects; every other step is that function's, op for op. Returns `(gain, coef1, coef2)`.
fn pd_bp_coefs_rt<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    fc: FloatValue<'ctx>,
    q: FloatValue<'ctx>,
    sr_f: FloatValue<'ctx>,
    p: &str,
) -> (FloatValue<'ctx>, FloatValue<'ctx>, FloatValue<'ctx>) {
    use inkwell::FloatPredicate as P;
    let f64t = f32t.get_context().f64_type();
    let k = |bits: u32| f32t.const_float(f32::from_bits(bits) as f64);
    let one = f32t.const_float(1.0);
    let zero = f32t.const_zero();
    let n = |s: &str| format!("{}_{}", p, s);
    let mul = |a, b, s: &str| builder.build_float_mul(a, b, &n(s)).unwrap();
    let add = |a, b, s: &str| builder.build_float_add(a, b, &n(s)).unwrap();
    let sel = |c, a: FloatValue<'ctx>, b: FloatValue<'ctx>, s: &str| {
        builder
            .build_select(c, a, b, &n(s))
            .unwrap()
            .into_float_value()
    };
    let fcd = builder.build_float_ext(fc, f64t, &n("fcd")).unwrap();
    let low = builder
        .build_float_compare(P::OLT, fcd, f64t.const_float(0.001), &n("flow"))
        .unwrap();
    let f = sel(low, f32t.const_float(10.0), fc, "f");
    let fx = mul(f, k(super::PD_BP_TWOPI_BITS), "fx");
    let omega = builder.build_float_div(fx, sr_f, &n("omega")).unwrap();
    let qneg = builder
        .build_float_compare(P::OLT, q, zero, &n("qneg"))
        .unwrap();
    let qq = sel(qneg, zero, q, "qq");
    let qqd = builder.build_float_ext(qq, f64t, &n("qqd")).unwrap();
    let small = builder
        .build_float_compare(P::OLT, qqd, f64t.const_float(0.001), &n("qsmall"))
        .unwrap();
    let od = builder.build_float_div(omega, qq, &n("od")).unwrap();
    let lt = builder
        .build_float_compare(P::OLT, od, one, &n("odlt"))
        .unwrap();
    let om = sel(lt, od, one, "om");
    let r = builder.build_float_sub(one, om, &n("r")).unwrap();
    let omm1 = builder.build_float_sub(om, one, &n("omm1")).unwrap();
    let coef2 = mul(omm1, r, "coef2");
    let rw = add(mul(omega, r, "rw"), om, "rwo");
    let gain = mul(rw, add(om, om, "om2"), "gain");
    let r2 = add(r, r, "r2");
    let gain = sel(small, f32t.const_float(2.0), gain, "gainq");
    let r2 = sel(small, zero, r2, "r2q");
    let coef2 = sel(small, zero, coef2, "coef2q");
    let bound = f32::from_bits(super::PD_BP_QCOS_BOUND_BITS) as f64;
    let ge = builder
        .build_float_compare(P::OGE, omega, f32t.const_float(-bound), &n("ge"))
        .unwrap();
    let le = builder
        .build_float_compare(P::OLE, omega, f32t.const_float(bound), &n("le"))
        .unwrap();
    let inr = builder.build_and(ge, le, &n("inr")).unwrap();
    let g = mul(omega, omega, "g");
    let poly = add(
        mul(g, k(super::PD_BP_C720_BITS), "g720"),
        k(super::PD_BP_C24_BITS),
        "p24",
    );
    let pg = mul(poly, mul(g, g, "gg"), "pg");
    let gd = builder.build_float_ext(g, f64t, &n("gd")).unwrap();
    let half = builder
        .build_float_mul(gd, f64t.const_float(0.5), &n("gh"))
        .unwrap();
    let t = builder
        .build_float_sub(f64t.const_float(1.0), half, &n("t"))
        .unwrap();
    let pgd = builder.build_float_ext(pg, f64t, &n("pgd")).unwrap();
    let sd = builder.build_float_add(pgd, t, &n("sd")).unwrap();
    let qc = builder.build_float_trunc(sd, f32t, &n("qcos")).unwrap();
    let coef1 = sel(inr, mul(qc, r2, "c1"), zero, "coef1");
    (gain, coef1, coef2)
}

/// A `bp~` whose fc / q its carriers hold ([`PD_SIGMETH_MD`]): this sample's coefficients from them (a missing
/// carrier: the creation value), seeded into `cache` as a queue-driven bp~'s are (`bp_coef_key`) for
/// [`pd_bp_sample`].
fn sigmeth_bp_coefs<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    l: &FilterInstance<'ctx>,
    ni: NodeId,
    cache: &mut std::collections::HashMap<MemoKey, FloatValue<'ctx>>,
) {
    let Some((cs, vals)) = sigmeth_md(module, ni) else {
        return;
    };
    let (Some(fc0), Some(q0)) = (vals.first(), vals.get(1)) else {
        return;
    };
    let fc = carrier_value(cache, cs.first().copied().flatten());
    let q = carrier_value(cache, cs.get(1).copied().flatten());
    if fc.is_none() && q.is_none() {
        return;
    }
    let fc = fc.unwrap_or_else(|| f32t.const_float(f32::from_bits(*fc0) as f64));
    let q = q.unwrap_or_else(|| f32t.const_float(f32::from_bits(*q0) as f64));
    let sr = l.k.expect("a pd bp~ slot has x_sr");
    let (g, c1, c2) = pd_bp_coefs_rt(builder, f32t, fc, q, sr, "pdbp_m");
    for (j, v) in [g, c1, c2].into_iter().enumerate() {
        cache.insert(bp_coef_key(ni.untyped(), j), v);
    }
}

/// One sample of Pd 0.56-5's `sigbp_perform` (`src/d_filter.c`) as the `-ffast-math` libpd.a computes it (f32, no fma,
/// the source's order):
///   output = (in + coef1 * last) + coef2 * prev;  out = gain * output;  prev = last;  last = output
/// and after the 64th sample of Pd's block a `PD_BIGORSMALL` last or prev is stored as 0 (`FilterKind::PdBp`: `xm1` =
/// last, `xm2` = prev, `ym1` = the i32 sample count). The coefficients are the slot's `(b0, a1, a2)` = (gain, coef1,
/// coef2), or a queue-driven bp~'s, computed from its centre-frequency cell this sample (`bp_coef_key`). In a
/// tick-run loop (`run`, [`PD_TICK_RUN_KEY`]) the loop counts and flushes at its runs' ends.
#[allow(clippy::too_many_arguments)]
fn pd_bp_sample<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    q: &BiquadState<'ctx>,
    ni: NodeId,
    x: FloatValue<'ctx>,
    cache: &std::collections::HashMap<MemoKey, FloatValue<'ctx>>,
    run: bool,
) -> FloatValue<'ctx> {
    let c = |j: usize, k: FloatValue<'ctx>| {
        cache
            .get(&bp_coef_key(ni.untyped(), j))
            .copied()
            .unwrap_or(k)
    };
    let (gain, coef1, coef2) = (c(0, q.b0), c(1, q.a1), c(2, q.a2));
    let ld =
        |p: PointerValue<'ctx>, n: &str| builder.build_load(f32t, p, n).unwrap().into_float_value();
    let last = ld(q.xm1, "pdbp_last");
    let prev = ld(q.xm2, "pdbp_prev");
    let s = builder
        .build_float_add(
            x,
            builder.build_float_mul(coef1, last, "pdbp_c1l").unwrap(),
            "pdbp_s",
        )
        .unwrap();
    let output = builder
        .build_float_add(
            s,
            builder.build_float_mul(coef2, prev, "pdbp_c2p").unwrap(),
            "pdbp_w",
        )
        .unwrap();
    let out = builder.build_float_mul(gain, output, "pdbp_out").unwrap();
    if run {
        // A tick-run loop ([`PD_TICK_RUN_KEY`]) counts and flushes at its runs' ends.
        builder.build_store(q.xm1, output).unwrap();
        builder.build_store(q.xm2, last).unwrap();
        return out;
    }
    let n = builder
        .build_load(i32t, q.ym1, "pdbp_n")
        .unwrap()
        .into_int_value();
    let n1 = builder
        .build_int_add(n, i32t.const_int(1, false), "pdbp_n1")
        .unwrap();
    let end = builder
        .build_int_compare(
            IntPredicate::EQ,
            n1,
            i32t.const_int(PD_FILT_BLOCK, false),
            "pdbp_end",
        )
        .unwrap();
    let n2 = builder
        .build_select(end, i32t.const_zero(), n1, "pdbp_n2")
        .unwrap()
        .into_int_value();
    builder.build_store(q.ym1, n2).unwrap();
    for (ptr, v, p) in [(q.xm1, output, "pdbp_fl"), (q.xm2, last, "pdbp_fp")] {
        let big = pd_cfilt_bigorsmall(builder, i32t, v, p);
        let fl = builder.build_and(end, big, &format!("{}_fl", p)).unwrap();
        let st = builder
            .build_select(fl, f32t.const_zero(), v, &format!("{}_st", p))
            .unwrap();
        builder.build_store(ptr, st).unwrap();
    }
    out
}

/// `PD_BIGORSMALL(f)` (m_pd.h:940-945) as an i1: bit 29 of the f32 bits equals bit 30, which
/// the reference tests as `((bits >> 1) ^ bits) & 0x20000000 == 0`.
pub(super) fn pd_cfilt_bigorsmall<'ctx>(
    builder: &Builder<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    f: FloatValue<'ctx>,
    p: &str,
) -> inkwell::values::IntValue<'ctx> {
    let bits = builder
        .build_bit_cast(f, i32t, &format!("{}_bits", p))
        .unwrap()
        .into_int_value();
    let s = builder
        .build_right_shift(bits, i32t.const_int(1, false), false, &format!("{}_bs", p))
        .unwrap();
    let x = builder.build_xor(bits, s, &format!("{}_bx", p)).unwrap();
    let m = builder
        .build_and(x, i32t.const_int(0x2000_0000, false), &format!("{}_bm", p))
        .unwrap();
    builder
        .build_int_compare(
            IntPredicate::EQ,
            m,
            i32t.const_zero(),
            &format!("{}_big", p),
        )
        .unwrap()
}

/// One sample of Pd 0.56-5's `sigcpole_perform` / `sigczero_perform` /
/// `sigczero_rev_perform` (d_filter.c) as the `-ffast-math` libpd.a computes it (its `mulss` / `addss` / `subss`
/// order, f32, no fma). `x = [nextre, nextim, coefre, coefim]`,
/// `lr` / `li` the state loaded from `c0` / `c1`. Returns (outre, outim):
///   cpole~:     re = (nextre + lr*cr) - li*ci;   im = (lr*ci + li*cr) + nextim;   last = out, and after the
///               64th sample of each block a `PD_BIGORSMALL` last is stored as 0 (count in word 2 of `c0`);
///   czero~:     re = (nextre + li*ci) - lr*cr;   im = nextim - (lr*ci + li*cr);   last = next (no flush);
///   czero_rev~: re = lr - (nextre*cr + nextim*ci);  im = (nextim*cr - nextre*ci) + li;  last = next (no flush).
#[allow(clippy::too_many_arguments)]
pub(super) fn pd_cfilt_step<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    kind: FilterKind,
    c0: PointerValue<'ctx>,
    c1: PointerValue<'ctx>,
    x: [FloatValue<'ctx>; 4],
    lr: FloatValue<'ctx>,
    li: FloatValue<'ctx>,
    run: bool,
    block: u64,
) -> (FloatValue<'ctx>, FloatValue<'ctx>) {
    let [nr, ni, cr, ci] = x;
    let mul = |a, b, n: &str| builder.build_float_mul(a, b, n).unwrap();
    let add = |a, b, n: &str| builder.build_float_add(a, b, n).unwrap();
    let sub = |a, b, n: &str| builder.build_float_sub(a, b, n).unwrap();
    match kind {
        FilterKind::PdCPole => {
            let re = sub(
                add(mul(lr, cr, "pdcp_lrcr"), nr, "pdcp_s"),
                mul(li, ci, "pdcp_lici"),
                "pdcp_re",
            );
            let im = add(
                add(mul(lr, ci, "pdcp_lrci"), mul(li, cr, "pdcp_licr"), "pdcp_t"),
                ni,
                "pdcp_im",
            );
            // Block-end flush of the stored state only (the outputs are the unflushed values); a tick-run loop
            // ([`PD_TICK_RUN_KEY`]) flushes at its runs' ends.
            if run {
                builder.build_store(c0, re).unwrap();
                builder.build_store(c1, im).unwrap();
                return (re, im);
            }
            let pn = pd_osc_word(builder, i32t, c0, 2, "pdcp_np");
            let n = builder
                .build_load(i32t, pn, "pdcp_n")
                .unwrap()
                .into_int_value();
            let n1 = builder
                .build_int_add(n, i32t.const_int(1, false), "pdcp_n1")
                .unwrap();
            let end = builder
                .build_int_compare(
                    IntPredicate::EQ,
                    n1,
                    i32t.const_int(block, false),
                    "pdcp_end",
                )
                .unwrap();
            let n2 = builder
                .build_select(end, i32t.const_zero(), n1, "pdcp_n2")
                .unwrap()
                .into_int_value();
            builder.build_store(pn, n2).unwrap();
            for (ptr, v, p) in [(c0, re, "pdcp_fre"), (c1, im, "pdcp_fim")] {
                let big = pd_cfilt_bigorsmall(builder, i32t, v, p);
                let fl = builder.build_and(end, big, &format!("{}_fl", p)).unwrap();
                let st = builder
                    .build_select(fl, f32t.const_float(0.0), v, &format!("{}_st", p))
                    .unwrap();
                builder.build_store(ptr, st).unwrap();
            }
            (re, im)
        }
        FilterKind::PdCZero => {
            let re = sub(
                add(mul(li, ci, "pdcz_lici"), nr, "pdcz_s"),
                mul(lr, cr, "pdcz_lrcr"),
                "pdcz_re",
            );
            let im = sub(
                ni,
                add(mul(lr, ci, "pdcz_lrci"), mul(li, cr, "pdcz_licr"), "pdcz_t"),
                "pdcz_im",
            );
            builder.build_store(c0, nr).unwrap();
            builder.build_store(c1, ni).unwrap();
            (re, im)
        }
        FilterKind::PdCZeroRev => {
            let re = sub(
                lr,
                add(
                    mul(nr, cr, "pdczr_nrcr"),
                    mul(ni, ci, "pdczr_nici"),
                    "pdczr_t",
                ),
                "pdczr_re",
            );
            let im = add(
                sub(
                    mul(ni, cr, "pdczr_nicr"),
                    mul(nr, ci, "pdczr_nrci"),
                    "pdczr_u",
                ),
                li,
                "pdczr_im",
            );
            builder.build_store(c0, nr).unwrap();
            builder.build_store(c1, ni).unwrap();
            (re, im)
        }
        _ => unreachable!("pd_cfilt_step is for PdCPole / PdCZero / PdCZeroRev"),
    }
}

#[cfg(test)]
mod pdcpole_tests;
// libpd / pdlang mode: the filters' lowered left-inlet methods ([`PD_SIGMETH_MD`]).
#[cfg(test)]
mod sigmeth_tests;
// libpd / pdlang mode: the scalar-class `/~` ([`PD_DIV_SCALAR_MD`]) against Pd's model.
#[cfg(test)]
mod pdover_tests;

/// The pd-mode `tabread~` / `tabread4~` (its resolve-time table and per-sample kernel).
pub(super) mod tabsig;
pub(super) mod vline;
pub(super) use tabsig::TabSig;
pub(super) use tabsig::TabW;

#[cfg(test)]
mod hvtabosc_tests;
#[cfg(test)]
mod hvtabplay_tests;
#[cfg(test)]
mod hvtabread_tests;
#[cfg(test)]
mod hvtabwrite_tests;
#[cfg(test)]
mod mtabosc_tests;
#[cfg(test)]
mod mtabsig_tests;
#[cfg(test)]
mod tabosc_tests;
#[cfg(test)]
mod taboscmark_tests;
#[cfg(test)]
mod taboscphase_tests;
#[cfg(test)]
mod taboscwritten_tests;
#[cfg(test)]
mod tabplay_tests;
#[cfg(test)]
mod tabplaydone_tests;
#[cfg(test)]
mod tabsig_tests;
#[cfg(test)]
mod tabwrite_tests;
#[cfg(test)]
mod tr4float_tests;
