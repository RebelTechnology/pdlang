//! `fft~`, `ifft~`, `rfft~` and `rifft~`: Pd's transforms over the tick (`src/d_fft.c:84-320`, `mayer_fft` /
//! `mayer_ifft` / `mayer_realfft` / `mayer_realifft` of `src/d_fft_fftsg.c`), unnormalised, as block units
//! (`lower/unit.rs`).
//!
//! `fft~` and `ifft~` read the real part from signal inlet 0 and the imaginary part from inlet 1 and write two signal
//! outlets. The forward transform is `X[k] = sum x[j] exp(-2 pi i j k / N)`, the inverse the same with `+`, no scaling.
//!
//! `rfft~` takes one real signal and writes the half spectrum: bins `0..=N/2` of the real part at outlet 0 and bins
//! `1..N/2` of the imaginary part at outlet 1, every other sample of both zero. `rifft~` reads that half spectrum from
//! its two inlets (the imaginary parts of bins 0 and `N/2`, and everything above bin `N/2`, are ignored), rebuilds the
//! Hermitian spectrum and writes the real signal, scaled as the complex inverse (`x[j] = sum X[k] exp(+2 pi i j k / N)`,
//! no `1/N`). Both run the complex emitter over the full `N` points on the real signal or the Hermitian spectrum: the
//! results are those of Pd's real transform up to the rounding of a different binary64 algorithm.
//!
//! One emitter, [`emit_fft`], writes an iterative radix-2 decimation-in-time transform over `N` points, any power
//! of two from 4 up. The internal float type is a parameter ([`KernelFloat`]): binary64 reproduces the double
//! arithmetic Pd runs (`FFTFLT` is `double`) and rounds once to binary32 at the store, binary32 is the faster
//! kernel of the pdlang-mode deviation `fft-float`. The twiddles and the bit-reversal table are `internal constant`
//! globals computed at compile time, so the module needs no libm call (the ARM and wasm32 builds import nothing for
//! it). The work vectors of a unit over the 64-sample tick are a stack array of `2 N` internal floats, so the units of
//! one patch share nothing and a ctx is not touched beyond its tick buffers. A unit in a reblocked canvas
//! (`unit/region.rs`) transforms the canvas's `N` points (up to 4096), whose work vectors do not belong on the stack:
//! they are a ctx area the canvas's units share ([`scratch_words`]).

use super::{entry_alloca, KernelFloat, UnitCall};
use inkwell::builder::Builder;
use inkwell::context::Context;
use inkwell::module::{Linkage, Module};
use inkwell::types::{BasicType, FloatType};
use inkwell::values::{BasicValue, FloatValue, FunctionValue, IntValue, PointerValue};
use inkwell::IntPredicate;

/// The body of `fft~`: the forward transform of the `call.n` points of the tick (the canvas's block).
pub(in crate::lower) fn fft_body(call: &UnitCall<'_, '_>) {
    emit_call(call, false);
}

/// The body of `ifft~`: the unnormalised inverse transform of the `call.n` points of the tick.
pub(in crate::lower) fn ifft_body(call: &UnitCall<'_, '_>) {
    emit_call(call, true);
}

/// The body of `rfft~`: the half spectrum of the tick's real signal.
pub(in crate::lower) fn rfft_body(call: &UnitCall<'_, '_>) {
    emit_rfft(
        call.ctx,
        call.module,
        call.builder,
        call.float,
        call.n,
        call.scratch,
        call.ins[0],
        [call.outs[0], call.outs[1]],
    );
}

/// The body of `rifft~`: the real signal of the tick's half spectrum.
pub(in crate::lower) fn rifft_body(call: &UnitCall<'_, '_>) {
    emit_rifft(
        call.ctx,
        call.module,
        call.builder,
        call.float,
        call.n,
        call.scratch,
        [call.ins[0], call.ins[1]],
        call.outs[0],
    );
}

fn emit_call(call: &UnitCall<'_, '_>, inverse: bool) {
    emit_fft(
        call.ctx,
        call.module,
        call.builder,
        call.float,
        call.n,
        call.scratch,
        inverse,
        [call.ins[0], call.ins[1]],
        [call.outs[0], call.outs[1]],
    );
}

/// The 4-byte ctx words the work vectors of the transform class `name` over `n` points need when they live in the ctx
/// (`scratch` of [`emit_fft`]): `0` for a class that is not a transform. `rifft~` also rebuilds its half spectrum there.
pub(in crate::lower) fn scratch_words(name: &str, float: KernelFloat, n: usize) -> usize {
    let work = 2
        * n
        * match float {
            KernelFloat::F32 => 1,
            KernelFloat::F64 => 2,
        };
    match name {
        "fft~" | "ifft~" | "rfft~" => work,
        "rifft~" => 2 * n + work,
        _ => 0,
    }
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
pub(super) fn const_table<'ctx, T: BasicType<'ctx>>(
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
pub(super) fn for_range<'ctx>(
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
pub(super) fn elem<'ctx>(
    builder: &Builder<'ctx>,
    ty: impl BasicType<'ctx>,
    base: PointerValue<'ctx>,
    idx: IntValue<'ctx>,
    name: &str,
) -> PointerValue<'ctx> {
    // SAFETY: every index the emitter forms is below the length of the table or vector it indexes.
    unsafe { builder.build_in_bounds_gep(ty, base, &[idx], name) }.unwrap()
}

pub(super) fn load_f<'ctx>(
    builder: &Builder<'ctx>,
    ty: FloatType<'ctx>,
    p: PointerValue<'ctx>,
    name: &str,
) -> FloatValue<'ctx> {
    let v = builder.build_load(ty, p, name).unwrap();
    v.as_instruction_value().unwrap().set_alignment(4).unwrap();
    v.into_float_value()
}

pub(super) fn store_f<'ctx>(builder: &Builder<'ctx>, p: PointerValue<'ctx>, v: FloatValue<'ctx>) {
    builder.build_store(p, v).unwrap().set_alignment(4).unwrap();
}

/// Emit the `n`-point transform of `ins` (real, imaginary; `n` binary32 each) into `outs`, at the builder's
/// position, which is left after it. `n` is a power of two of at least 4; `inverse` flips the sign of the exponent;
/// neither transform scales. `ins` and `outs` may alias in whole vectors: the input is read into the work vectors
/// before any output is written. The work vectors (`2 n` of the kernel's float) are a stack array, or, given `scratch`,
/// that many words of the ctx from the pointer on ([`scratch_words`]), for a transform too long for the stack.
#[allow(clippy::too_many_arguments)]
pub(in crate::lower) fn emit_fft<'ctx>(
    ctx: &'ctx Context,
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    float: KernelFloat,
    n: usize,
    scratch: Option<PointerValue<'ctx>>,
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
    let work =
        scratch.unwrap_or_else(|| entry_alloca(builder, ty.array_type(2 * n as u32), "fft.work"));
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

/// The builder's function and the `i32` / `f32` types the real transforms store with.
fn real_env<'ctx>(
    ctx: &'ctx Context,
    builder: &Builder<'ctx>,
) -> (
    FunctionValue<'ctx>,
    inkwell::types::IntType<'ctx>,
    FloatType<'ctx>,
) {
    let func = builder
        .get_insert_block()
        .and_then(|b| b.get_parent())
        .expect("builder is inside a function");
    (func, ctx.i32_type(), ctx.f32_type())
}

/// Emit `rfft~` over `n` points (a power of two of at least 4): the half spectrum of the real vector `input` into
/// `outs` (real part, imaginary part), at the builder's position, which is left after it. The transform is the
/// complex one over `n` points of `input` and a constant zero vector; the samples Pd leaves zero are stored zero.
pub(in crate::lower) fn emit_rfft<'ctx>(
    ctx: &'ctx Context,
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    float: KernelFloat,
    n: usize,
    scratch: Option<PointerValue<'ctx>>,
    input: PointerValue<'ctx>,
    outs: [PointerValue<'ctx>; 2],
) {
    let (func, i32t, f32t) = real_env(ctx, builder);
    let c32 = |v: u64| i32t.const_int(v, false);
    let zeros = const_table(
        module,
        &format!("pdlang_fft_zero{}", n),
        f32t,
        f32t.const_array(&vec![f32t.const_zero(); n]),
    );
    emit_fft(
        ctx,
        module,
        builder,
        float,
        n,
        scratch,
        false,
        [input, zeros],
        outs,
    );
    let half = n as u64 / 2;
    // The real outlet holds bins 0..=n/2; the imaginary one bins 1..n/2 (bins 0 and n/2 of a real signal are real).
    for_range(
        ctx,
        builder,
        func,
        "rfft.rehi",
        c32(half + 1),
        c32(n as u64),
        &mut |i| {
            store_f(
                builder,
                elem(builder, f32t, outs[0], i, "rfft.re"),
                f32t.const_zero(),
            );
        },
    );
    for_range(
        ctx,
        builder,
        func,
        "rfft.imhi",
        c32(half),
        c32(n as u64),
        &mut |i| {
            store_f(
                builder,
                elem(builder, f32t, outs[1], i, "rfft.imh"),
                f32t.const_zero(),
            );
        },
    );
    store_f(builder, outs[1], f32t.const_zero());
}

/// Emit `rifft~` over `n` points: the real vector `out` of the half spectrum `ins` (real part, imaginary part), at the
/// builder's position, which is left after it. Bins above `n/2` and the imaginary parts of bins 0 and `n/2` are not
/// read: the spectrum is rebuilt Hermitian, `X[n-k] = conj X[k]`, and its unnormalised inverse transform is the output.
pub(in crate::lower) fn emit_rifft<'ctx>(
    ctx: &'ctx Context,
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    float: KernelFloat,
    n: usize,
    scratch: Option<PointerValue<'ctx>>,
    ins: [PointerValue<'ctx>; 2],
    out: PointerValue<'ctx>,
) {
    let (func, i32t, f32t) = real_env(ctx, builder);
    let c32 = |v: u64| i32t.const_int(v, false);
    let half = n as u64 / 2;
    let vec_t = f32t.array_type(n as u32);
    let n_i = c32(n as u64);
    // On the stack: three vectors of their own. In the ctx `scratch`: the rebuilt spectrum's two vectors (the transform
    // may write its unused imaginary output over the imaginary input, which it has read by then), then the transform's
    // work vectors.
    let (tr, ti, sink, work) = match scratch {
        None => (
            entry_alloca(builder, vec_t, "rifft.tr"),
            entry_alloca(builder, vec_t, "rifft.ti"),
            entry_alloca(builder, vec_t, "rifft.sink"),
            None,
        ),
        Some(s) => {
            let ti = elem(builder, f32t, s, n_i, "rifft.ti");
            let work = elem(builder, f32t, s, c32(2 * n as u64), "rifft.work");
            (s, ti, ti, Some(work))
        }
    };
    let at = |base: PointerValue<'ctx>, i: IntValue<'ctx>| elem(builder, f32t, base, i, "rifft.p");
    // bins 0..=n/2 of the real part
    for_range(
        ctx,
        builder,
        func,
        "rifft.re",
        c32(0),
        c32(half + 1),
        &mut |k| {
            let v = load_f(builder, f32t, at(ins[0], k), "rifft.rek");
            store_f(builder, at(tr, k), v);
        },
    );
    // bins 1..n/2 and their conjugates at n-k
    for_range(
        ctx,
        builder,
        func,
        "rifft.conj",
        c32(1),
        c32(half),
        &mut |k| {
            let nk = builder.build_int_sub(n_i, k, "rifft.nk").unwrap();
            let re = load_f(builder, f32t, at(ins[0], k), "rifft.rec");
            let im = load_f(builder, f32t, at(ins[1], k), "rifft.imc");
            store_f(builder, at(tr, nk), re);
            store_f(builder, at(ti, k), im);
            store_f(
                builder,
                at(ti, nk),
                builder.build_float_neg(im, "rifft.neg").unwrap(),
            );
        },
    );
    store_f(builder, at(ti, c32(0)), f32t.const_zero());
    store_f(builder, at(ti, c32(half)), f32t.const_zero());
    emit_fft(
        ctx,
        module,
        builder,
        float,
        n,
        work,
        true,
        [tr, ti],
        [out, sink],
    );
}
