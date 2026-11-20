//! `fft~` and `ifft~`: Pd's complex transforms over the tick (`src/d_fft.c:84-141`, `mayer_fft` / `mayer_ifft` of
//! `src/d_fft_fftsg.c`), unnormalised, as block units (`lower/unit.rs`).
//!
//! Both read the real part from signal inlet 0 and the imaginary part from inlet 1 and write two signal outlets.
//! The forward transform is `X[k] = sum x[j] exp(-2 pi i j k / N)`, the inverse the same with `+`, no scaling.
//!
//! One emitter, [`emit_fft`], writes an iterative radix-2 decimation-in-time transform over `N` points, any power
//! of two from 4 up. The internal float type is a parameter ([`KernelFloat`]): binary64 reproduces the double
//! arithmetic Pd runs (`FFTFLT` is `double`) and rounds once to binary32 at the store, binary32 is the faster
//! kernel of the pdlang-mode deviation `fft-float`. The twiddles and the bit-reversal table are `internal constant`
//! globals computed at compile time, so the module needs no libm call (the ARM and wasm32 builds import nothing for
//! it). The work vectors are a stack array of `2 N` internal floats, so the units of one patch share nothing and a
//! ctx is not touched beyond its tick buffers.

use super::{entry_alloca, KernelFloat, UnitCall, TICK};
use inkwell::builder::Builder;
use inkwell::context::Context;
use inkwell::module::{Linkage, Module};
use inkwell::types::{BasicType, FloatType};
use inkwell::values::{BasicValue, FloatValue, FunctionValue, IntValue, PointerValue};
use inkwell::IntPredicate;

/// The body of `fft~`: the forward transform of the tick's `TICK` points.
pub(in crate::lower) fn fft_body(call: &UnitCall<'_, '_>) {
    emit_call(call, false);
}

/// The body of `ifft~`: the unnormalised inverse transform of the tick's `TICK` points.
pub(in crate::lower) fn ifft_body(call: &UnitCall<'_, '_>) {
    emit_call(call, true);
}

fn emit_call(call: &UnitCall<'_, '_>, inverse: bool) {
    emit_fft(
        call.ctx,
        call.module,
        call.builder,
        call.float,
        TICK as usize,
        inverse,
        [call.ins[0], call.ins[1]],
        [call.outs[0], call.outs[1]],
    );
}

/// `(cos, sin)` of `2 pi k / n`, exact at the multiples of a quarter turn and symmetric about the octants (so the
/// table's values do not depend on how far `cos` and `sin` are from their exact results near `pi / 2`).
fn twiddle(k: usize, n: usize) -> (f64, f64) {
    let direct = |k: usize| {
        let a = 2.0 * std::f64::consts::PI * k as f64 / n as f64;
        (a.cos(), a.sin())
    };
    if 4 * k > n {
        let (c, s) = twiddle(n / 2 - k, n);
        (-c, s)
    } else if 8 * k > n {
        let (c, s) = direct(n / 4 - k);
        (s, c)
    } else {
        direct(k)
    }
}

/// The constant global `name` holding `init`, created the first time the module asks for it.
fn const_table<'ctx, T: BasicType<'ctx>>(
    module: &Module<'ctx>,
    name: &str,
    ty: T,
    init: inkwell::values::ArrayValue<'ctx>,
) -> PointerValue<'ctx> {
    if let Some(g) = module.get_global(name) {
        return g.as_pointer_value();
    }
    let g = module.add_global(ty.array_type(init.get_type().len()), None, name);
    g.set_linkage(Linkage::Internal);
    g.set_constant(true);
    g.set_initializer(&init);
    g.set_alignment(8);
    g.as_pointer_value()
}

/// `for i in start..end { body(i) }` over i32, the builder left after the loop.
fn for_range<'ctx>(
    ctx: &'ctx Context,
    builder: &Builder<'ctx>,
    func: FunctionValue<'ctx>,
    name: &str,
    start: IntValue<'ctx>,
    end: IntValue<'ctx>,
    body: &mut dyn FnMut(IntValue<'ctx>),
) {
    let i32t = ctx.i32_type();
    let pre = builder.get_insert_block().unwrap();
    let check = ctx.append_basic_block(func, &format!("{}.check", name));
    let top = ctx.append_basic_block(func, &format!("{}.body", name));
    let done = ctx.append_basic_block(func, &format!("{}.end", name));
    builder.build_unconditional_branch(check).unwrap();
    builder.position_at_end(check);
    let phi = builder.build_phi(i32t, &format!("{}.i", name)).unwrap();
    phi.add_incoming(&[(&start, pre)]);
    let i = phi.as_basic_value().into_int_value();
    let more = builder
        .build_int_compare(IntPredicate::ULT, i, end, &format!("{}.lt", name))
        .unwrap();
    builder.build_conditional_branch(more, top, done).unwrap();
    builder.position_at_end(top);
    body(i);
    let next = builder
        .build_int_add(i, i32t.const_int(1, false), &format!("{}.next", name))
        .unwrap();
    let latch = builder.get_insert_block().unwrap();
    builder.build_unconditional_branch(check).unwrap();
    phi.add_incoming(&[(&next, latch)]);
    builder.position_at_end(done);
}

/// The element `idx` of the array of `ty` at `base`.
fn elem<'ctx>(
    builder: &Builder<'ctx>,
    ty: impl BasicType<'ctx>,
    base: PointerValue<'ctx>,
    idx: IntValue<'ctx>,
    name: &str,
) -> PointerValue<'ctx> {
    // SAFETY: every index the emitter forms is below the length of the table or vector it indexes.
    unsafe { builder.build_in_bounds_gep(ty, base, &[idx], name) }.unwrap()
}

fn load_f<'ctx>(
    builder: &Builder<'ctx>,
    ty: FloatType<'ctx>,
    p: PointerValue<'ctx>,
    name: &str,
) -> FloatValue<'ctx> {
    let v = builder.build_load(ty, p, name).unwrap();
    v.as_instruction_value().unwrap().set_alignment(4).unwrap();
    v.into_float_value()
}

fn store_f<'ctx>(builder: &Builder<'ctx>, p: PointerValue<'ctx>, v: FloatValue<'ctx>) {
    builder.build_store(p, v).unwrap().set_alignment(4).unwrap();
}

/// Emit the `n`-point transform of `ins` (real, imaginary; `n` binary32 each) into `outs`, at the builder's
/// position, which is left after it. `n` is a power of two of at least 4; `inverse` flips the sign of the exponent;
/// neither transform scales. `ins` and `outs` may alias in whole vectors: the input is read into the work vectors
/// before any output is written.
#[allow(clippy::too_many_arguments)]
pub(in crate::lower) fn emit_fft<'ctx>(
    ctx: &'ctx Context,
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    float: KernelFloat,
    n: usize,
    inverse: bool,
    ins: [PointerValue<'ctx>; 2],
    outs: [PointerValue<'ctx>; 2],
) {
    assert!(n >= 4 && n.is_power_of_two(), "fft: {} points", n);
    let log2n = n.trailing_zeros() as u64;
    let func = builder
        .get_insert_block()
        .and_then(|b| b.get_parent())
        .expect("builder is inside a function");
    let (i32t, f32t) = (ctx.i32_type(), ctx.f32_type());
    let (ty, tag) = match float {
        KernelFloat::F32 => (f32t, "f32"),
        KernelFloat::F64 => (ctx.f64_type(), "f64"),
    };
    let c32 = |v: u64| i32t.const_int(v, false);

    // The twiddles `cos` then `sin` of `2 pi k / n`, k < n / 2, rounded to the kernel's type.
    let half = n / 2;
    let tw: Vec<FloatValue> = (0..half)
        .map(|k| twiddle(k, n).0)
        .chain((0..half).map(|k| twiddle(k, n).1))
        .map(|v| match float {
            KernelFloat::F32 => ty.const_float(v as f32 as f64),
            KernelFloat::F64 => ty.const_float(v),
        })
        .collect();
    let tw = const_table(
        module,
        &format!("pdlang_fft_tw{}_{}", n, tag),
        ty,
        ty.const_array(&tw),
    );
    let rev: Vec<IntValue> = (0..n)
        .map(|i| c32((i as u32).reverse_bits().wrapping_shr(32 - log2n as u32) as u64))
        .collect();
    let rev = const_table(
        module,
        &format!("pdlang_fft_rev{}", n),
        i32t,
        i32t.const_array(&rev),
    );

    // The work vectors: the real parts at `work[0..n)`, the imaginary parts at `work[n..2n)`.
    let work = entry_alloca(builder, ty.array_type(2 * n as u32), "fft.work");
    let n_i = c32(n as u64);
    let at = |builder: &Builder<'ctx>, i: IntValue<'ctx>| elem(builder, ty, work, i, "fft.w");
    let at_im = |builder: &Builder<'ctx>, i: IntValue<'ctx>| {
        let j = builder.build_int_add(i, n_i, "fft.im").unwrap();
        elem(builder, ty, work, j, "fft.wi")
    };
    let widen = |builder: &Builder<'ctx>, v: FloatValue<'ctx>| match float {
        KernelFloat::F32 => v,
        KernelFloat::F64 => builder.build_float_ext(v, ty, "fft.ext").unwrap(),
    };
    let narrow = |builder: &Builder<'ctx>, v: FloatValue<'ctx>| match float {
        KernelFloat::F32 => v,
        KernelFloat::F64 => builder.build_float_trunc(v, f32t, "fft.trunc").unwrap(),
    };

    // Load the input in bit-reversed order.
    for_range(ctx, builder, func, "fft.load", c32(0), n_i, &mut |i| {
        let j = builder
            .build_load(i32t, elem(builder, i32t, rev, i, "fft.revp"), "fft.rev")
            .unwrap()
            .into_int_value();
        let xr = load_f(
            builder,
            f32t,
            elem(builder, f32t, ins[0], i, "fft.inr"),
            "fft.xr",
        );
        let xi = load_f(
            builder,
            f32t,
            elem(builder, f32t, ins[1], i, "fft.ini"),
            "fft.xi",
        );
        store_f(builder, at(builder, j), widen(builder, xr));
        store_f(builder, at_im(builder, j), widen(builder, xi));
    });

    // The stages `s = 1..=log2n`: butterflies of span `2^s`, `n / 2` of them per stage.
    for_range(
        ctx,
        builder,
        func,
        "fft.stage",
        c32(1),
        c32(log2n + 1),
        &mut |s| {
            let sm1 = builder.build_int_sub(s, c32(1), "fft.sm1").unwrap();
            let span = builder.build_left_shift(c32(1), sm1, "fft.span").unwrap();
            let mask = builder.build_int_sub(span, c32(1), "fft.mask").unwrap();
            let tshift = builder.build_int_sub(c32(log2n), s, "fft.tsh").unwrap();
            for_range(
                ctx,
                builder,
                func,
                "fft.bfly",
                c32(0),
                c32(half as u64),
                &mut |b| {
                    let j = builder.build_and(b, mask, "fft.j").unwrap();
                    let grp = builder.build_right_shift(b, sm1, false, "fft.grp").unwrap();
                    let hi = builder.build_left_shift(grp, s, "fft.hi").unwrap();
                    let i0 = builder.build_or(hi, j, "fft.i0").unwrap();
                    let i1 = builder.build_int_add(i0, span, "fft.i1").unwrap();
                    let t = builder.build_left_shift(j, tshift, "fft.t").unwrap();
                    let wr = load_f(builder, ty, elem(builder, ty, tw, t, "fft.wrp"), "fft.wr");
                    let ts = builder
                        .build_int_add(t, c32(half as u64), "fft.ts")
                        .unwrap();
                    let wsin = load_f(builder, ty, elem(builder, ty, tw, ts, "fft.wip"), "fft.ws");
                    // exp(-i x) = cos x - i sin x for the forward transform
                    let wi = if inverse {
                        wsin
                    } else {
                        builder.build_float_neg(wsin, "fft.wi").unwrap()
                    };
                    let ar = load_f(builder, ty, at(builder, i0), "fft.ar");
                    let ai = load_f(builder, ty, at_im(builder, i0), "fft.ai");
                    let br = load_f(builder, ty, at(builder, i1), "fft.br");
                    let bi = load_f(builder, ty, at_im(builder, i1), "fft.bi");
                    // v = b * w
                    let m = |x, y, nm: &str| builder.build_float_mul(x, y, nm).unwrap();
                    let vr = builder
                        .build_float_sub(m(br, wr, "fft.brwr"), m(bi, wi, "fft.biwi"), "fft.vr")
                        .unwrap();
                    let vi = builder
                        .build_float_add(m(br, wi, "fft.brwi"), m(bi, wr, "fft.biwr"), "fft.vi")
                        .unwrap();
                    let add = |x, y, nm: &str| builder.build_float_add(x, y, nm).unwrap();
                    let sub = |x, y, nm: &str| builder.build_float_sub(x, y, nm).unwrap();
                    store_f(builder, at(builder, i0), add(ar, vr, "fft.r0"));
                    store_f(builder, at_im(builder, i0), add(ai, vi, "fft.i0v"));
                    store_f(builder, at(builder, i1), sub(ar, vr, "fft.r1"));
                    store_f(builder, at_im(builder, i1), sub(ai, vi, "fft.i1v"));
                },
            );
        },
    );

    // Round once to the outlets' binary32.
    for_range(ctx, builder, func, "fft.store", c32(0), n_i, &mut |i| {
        let yr = load_f(builder, ty, at(builder, i), "fft.yr");
        let yi = load_f(builder, ty, at_im(builder, i), "fft.yi");
        store_f(
            builder,
            elem(builder, f32t, outs[0], i, "fft.outr"),
            narrow(builder, yr),
        );
        store_f(
            builder,
            elem(builder, f32t, outs[1], i, "fft.outi"),
            narrow(builder, yi),
        );
    });
}
