//! pdlang Slice 0 — native `osc~ -> dac~` renderer, emitted as real LLVM IR.
//!
//! This is the first actual *compilation* in pdlang: it hand-constructs the
//! graph for `test-osc.pd` (two phasor+polynomial oscillators, 440 Hz L /
//! 880 Hz R, into a stereo dac~) — allowed by Plan D4 (no general Pd parser
//! yet) — and emits the DSP hot loop as LLVM IR via inkwell. No generated C,
//! no Python (charter G3).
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
use inkwell::values::{FloatValue, IntValue, PointerValue};
use inkwell::AddressSpace;
use inkwell::IntPredicate;

/// hvcc's exact literal constants for the osc~ sine polynomial
/// (docs/SLICE0-OSC-NOTES.md §2). These MUST match hvcc bit-for-bit as f32.
/// NB: this literal is INTENTIONALLY written as hvcc's own constant, not
/// `std::f64::consts::TAU`, to preserve provenance against the parity oracle
/// (it is bit-identical to TAU anyway: 0x401921fb54442d18). Hence the allow.
#[allow(clippy::approx_constant)]
const TWO_PI: f64 = 6.283185307179586;
const C3: f64 = -0.166666666666667; // -1/6
const C5: f64 = 0.007833333333333; // tuned minimax-ish x^5 coeff

/// Build the Slice-0 module: a `pdlang_render` function implementing
/// `osc~440 -> dac~ L`, `osc~880 -> dac~ R` as real IR. Returns the module.
pub fn build_slice0_module<'ctx>(ctx: &'ctx Context, name: &str) -> Module<'ctx> {
    let module = ctx.create_module(name);
    let builder = ctx.create_builder();

    let f32t = ctx.f32_type();
    let f64t = ctx.f64_type();
    let i32t = ctx.i32_type();
    let i64t = ctx.i64_type();
    let f32ptr = f32t.ptr_type(AddressSpace::default());
    let voidt = ctx.void_type();

    // llvm.fma.f32 intrinsic declaration — true fused multiply-add, matching
    // hvcc's fmaf (SLICE0-OSC-NOTES §2). Not an fmul+fadd.
    let fma_ty = f32t.fn_type(&[f32t.into(), f32t.into(), f32t.into()], false);
    let fma_fn = module.add_function("llvm.fma.f32", fma_ty, None);

    // void pdlang_render(float* out, double sr, i32 blockSize, i32 numBlocks)
    let fn_ty = voidt.fn_type(
        &[f32ptr.into(), f64t.into(), i32t.into(), i32t.into()],
        false,
    );
    let func = module.add_function("pdlang_render", fn_ty, Some(Linkage::External));

    let entry = ctx.append_basic_block(func, "entry");
    builder.position_at_end(entry);

    let out = func.get_nth_param(0).unwrap().into_pointer_value();
    let sr = func.get_nth_param(1).unwrap().into_float_value();
    let bs = func.get_nth_param(2).unwrap().into_int_value(); // i32
    let nblk = func.get_nth_param(3).unwrap().into_int_value(); // i32

    // --- phase increments: inc = (i32)(freq * 2^32 / sr), as uint32 ----------
    // Computed once in f64 then truncated to i32 (hvcc: (hv_int32_t)(f*(2^32/r))).
    let two32 = f64t.const_float(4294967296.0);
    let inc440 = freq_to_inc(&builder, f64t, i32t, sr, two32, 440.0);
    let inc880 = freq_to_inc(&builder, f64t, i32t, sr, two32, 880.0);

    // --- mutable state: phase accumulators (uint32) in stack slots -----------
    let phase_l = builder.build_alloca(i32t, "phase_l").unwrap();
    let phase_r = builder.build_alloca(i32t, "phase_r").unwrap();
    builder.build_store(phase_l, i32t.const_zero()).unwrap();
    builder.build_store(phase_r, i32t.const_zero()).unwrap();

    // loop induction: sample-pair index is per (block, i-in-block). We iterate
    // block b in [0,nblk), and i in [0,bs); L sample at out[b*2*bs + i],
    // R sample at out[b*2*bs + bs + i]  (block-major, channel-major within block).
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
    let b_slot = builder.build_alloca(i64t, "b").unwrap();
    builder.build_store(b_slot, i64t.const_zero()).unwrap();
    builder.build_unconditional_branch(bcheck).unwrap();

    builder.position_at_end(bcheck);
    let b_cur = builder
        .build_load(b_slot, "b.cur")
        .unwrap()
        .into_int_value();
    let b_lt = builder
        .build_int_compare(IntPredicate::ULT, b_cur, nblk64, "b.lt")
        .unwrap();
    builder.build_conditional_branch(b_lt, bbody, bend).unwrap();

    builder.position_at_end(bbody);
    let block_base = builder.build_int_mul(b_cur, two_bs, "block_base").unwrap();

    // inner: for (i=0; i<bs; ++i)
    let icheck = ctx.append_basic_block(func, "i.check");
    let ibody = ctx.append_basic_block(func, "i.body");
    let iinc = ctx.append_basic_block(func, "i.inc");
    let iend = ctx.append_basic_block(func, "i.end");
    let i_slot = builder.build_alloca(i64t, "i").unwrap();
    builder.build_store(i_slot, i64t.const_zero()).unwrap();
    builder.build_unconditional_branch(icheck).unwrap();

    builder.position_at_end(icheck);
    let i_cur = builder
        .build_load(i_slot, "i.cur")
        .unwrap()
        .into_int_value();
    let i_lt = builder
        .build_int_compare(IntPredicate::ULT, i_cur, bs64, "i.lt")
        .unwrap();
    builder.build_conditional_branch(i_lt, ibody, iend).unwrap();

    builder.position_at_end(ibody);
    // L sample
    let sample_l = osc_sample(&module, &builder, fma_fn, f32t, i32t, phase_l, inc440);
    let idx_l = builder.build_int_add(block_base, i_cur, "idx_l").unwrap();
    store_at(&builder, f32t, out, idx_l, sample_l);
    // R sample
    let sample_r = osc_sample(&module, &builder, fma_fn, f32t, i32t, phase_r, inc880);
    let idx_r0 = builder.build_int_add(block_base, bs64, "idx_r0").unwrap();
    let idx_r = builder.build_int_add(idx_r0, i_cur, "idx_r").unwrap();
    store_at(&builder, f32t, out, idx_r, sample_r);
    builder.build_unconditional_branch(iinc).unwrap();

    builder.position_at_end(iinc);
    let i_next = builder
        .build_int_add(i_cur, i64t.const_int(1, false), "i.next")
        .unwrap();
    builder.build_store(i_slot, i_next).unwrap();
    builder.build_unconditional_branch(icheck).unwrap();

    builder.position_at_end(iend);
    builder.build_unconditional_branch(binc).unwrap();

    builder.position_at_end(binc);
    let b_next = builder
        .build_int_add(b_cur, i64t.const_int(1, false), "b.next")
        .unwrap();
    builder.build_store(b_slot, b_next).unwrap();
    builder.build_unconditional_branch(bcheck).unwrap();

    builder.position_at_end(bend);
    builder.build_return(None).unwrap();

    module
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
        .build_load(phase_ptr, "phase")
        .unwrap()
        .into_int_value();
    let shifted = builder
        .build_right_shift(phase, i32t.const_int(9, false), false, "phase_sh")
        .unwrap();
    let ored = builder
        .build_or(shifted, i32t.const_int(0x3F80_0000, false), "phase_or")
        .unwrap();
    let as_f32 = builder
        .build_bitcast(ored, f32t, "phase_f")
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
        .left()
        .unwrap()
        .into_float_value();
    let s2 = builder
        .build_call(fma_fn, &[x5.into(), c5.into(), s1.into()], "s2")
        .unwrap()
        .try_as_basic_value()
        .left()
        .unwrap()
        .into_float_value();
    s2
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
        .left()
        .unwrap()
        .into_float_value()
}

/// store `val` to `base[idx]` (f32).
fn store_at<'ctx>(
    builder: &Builder<'ctx>,
    _f32t: inkwell::types::FloatType<'ctx>,
    base: PointerValue<'ctx>,
    idx: IntValue<'ctx>,
    val: FloatValue<'ctx>,
) {
    let gep = unsafe { builder.build_gep(base, &[idx], "gep").unwrap() };
    builder.build_store(gep, val).unwrap();
}
