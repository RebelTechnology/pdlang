//! `framp~`: the frequency and amplitude of each bin of a spectrum from its neighbours (`src/d_fft.c:322-398`,
//! `sigframp_perform` and `sigsqrt_perform` of `src/d_math.c:295`), as a block unit (`lower/unit.rs`).
//!
//! It reads the real and imaginary parts of a spectrum (signal inlets 0 and 1) and writes the frequency (outlet 0, in
//! bins) and the amplitude (outlet 1) of the samples `1..=N/2 - 2` of the vector's `N` (the tick's 64, the block length
//! of a reblocked canvas, or that of a canvas below one tick, run once per `N`-sample chunk: `UnitCall::n`); every other
//! sample of both outlets is zero. Pd's arithmetic is binary32 in every mode, and so is this kernel: no `fft-float` deviation, no
//! dependence on [`KernelFloat`](super::KernelFloat). For bin `i` with neighbours `l = in[i-1]`, `c = in[i]`, `r = in[i+1]`
//! of each part:
//!
//! ```text
//! re = c - 0.5 (l + r)         pow = re^2 + im^2
//! detune = ((lr - rr) re + (li - ri) im) / (2 pow)
//! freq = i + detune, amp = pow / M^2   (M = N / 2, the first half of the vector)
//! ```
//!
//! `pow <= 1e-19` (compared as a double, as Pd's source does) or `|detune| > 2` zero both outputs; the amplitude
//! outlet is then square-rooted. The emitted loop is the formula with selects for the two branches.

use super::fft::{elem, for_range, load_f, store_f};
use super::UnitCall;
use crate::lower::unary_f32;
use inkwell::FloatPredicate;

/// The body of `framp~`: frequency to outlet 0, amplitude to outlet 1.
pub(in crate::lower) fn framp_body(call: &UnitCall<'_, '_>) {
    let (ctx, builder) = (call.ctx, call.builder);
    let (i32t, f32t, f64t) = (ctx.i32_type(), ctx.f32_type(), ctx.f64_type());
    let func = builder
        .get_insert_block()
        .and_then(|b| b.get_parent())
        .expect("builder is inside a function");
    let c32 = |v: u64| i32t.const_int(v, false);
    // Pd's `n` here is half the vector (the canvas's block length): the loop covers `n2 - 2` bins, the rest is zero.
    let len = call.n as u64;
    let n2 = len / 2;
    let (re_in, im_in) = (call.ins[0], call.ins[1]);
    let (freq_out, amp_out) = (call.outs[0], call.outs[1]);
    let zero = f32t.const_zero();
    for_range(
        ctx,
        builder,
        func,
        "framp.zero",
        c32(0),
        c32(len),
        &mut |i| {
            store_f(builder, elem(builder, f32t, freq_out, i, "framp.zf"), zero);
            store_f(builder, elem(builder, f32t, amp_out, i, "framp.za"), zero);
        },
    );
    // `1.f / ((float) n2 * (float) n2)`, exact for a power of two
    let one_over_n2 = f32t.const_float(1.0 / (n2 * n2) as f64);
    for_range(
        ctx,
        builder,
        func,
        "framp.bin",
        c32(1),
        c32(n2 - 1),
        &mut |i| {
            let at = |base, off: i64, nm: &str| {
                let j = if off < 0 {
                    builder.build_int_sub(i, c32((-off) as u64), nm).unwrap()
                } else if off > 0 {
                    builder.build_int_add(i, c32(off as u64), nm).unwrap()
                } else {
                    i
                };
                load_f(builder, f32t, elem(builder, f32t, base, j, nm), nm)
            };
            let (lr, cr, nr) = (
                at(re_in, -1, "framp.lr"),
                at(re_in, 0, "framp.cr"),
                at(re_in, 1, "framp.nr"),
            );
            let (li, ci, ni) = (
                at(im_in, -1, "framp.li"),
                at(im_in, 0, "framp.ci"),
                at(im_in, 1, "framp.ni"),
            );
            let half = f32t.const_float(0.5);
            let two = f32t.const_float(2.0);
            let fadd = |a, b, nm: &str| builder.build_float_add(a, b, nm).unwrap();
            let fsub = |a, b, nm: &str| builder.build_float_sub(a, b, nm).unwrap();
            let fmul = |a, b, nm: &str| builder.build_float_mul(a, b, nm).unwrap();
            let re = fsub(
                cr,
                fmul(half, fadd(lr, nr, "framp.sr"), "framp.hr"),
                "framp.re",
            );
            let im = fsub(
                ci,
                fmul(half, fadd(li, ni, "framp.si"), "framp.hi"),
                "framp.im",
            );
            let pow = fadd(
                fmul(re, re, "framp.rr"),
                fmul(im, im, "framp.ii"),
                "framp.pow",
            );
            let num = fadd(
                fmul(fsub(lr, nr, "framp.dr"), re, "framp.dre"),
                fmul(fsub(li, ni, "framp.di"), im, "framp.dim"),
                "framp.num",
            );
            let detune = builder
                .build_float_div(num, fmul(two, pow, "framp.2pow"), "framp.detune")
                .unwrap();
            // `pow > 1e-19`: a float against a double constant
            let wide = builder.build_float_ext(pow, f64t, "framp.wide").unwrap();
            let loud = builder
                .build_float_compare(
                    FloatPredicate::OGT,
                    wide,
                    f64t.const_float(1e-19),
                    "framp.loud",
                )
                .unwrap();
            let far = builder
                .build_or(
                    builder
                        .build_float_compare(
                            FloatPredicate::OGT,
                            detune,
                            f32t.const_float(2.0),
                            "framp.hi2",
                        )
                        .unwrap(),
                    builder
                        .build_float_compare(
                            FloatPredicate::OLT,
                            detune,
                            f32t.const_float(-2.0),
                            "framp.lo2",
                        )
                        .unwrap(),
                    "framp.far",
                )
                .unwrap();
            let keep = builder
                .build_and(
                    loud,
                    builder.build_not(far, "framp.near").unwrap(),
                    "framp.keep",
                )
                .unwrap();
            let fbin = builder
                .build_unsigned_int_to_float(i, f32t, "framp.fbin")
                .unwrap();
            let freq = builder
                .build_select(keep, fadd(fbin, detune, "framp.freq"), zero, "framp.f")
                .unwrap()
                .into_float_value();
            let pw = builder
                .build_select(keep, pow, zero, "framp.p")
                .unwrap()
                .into_float_value();
            let amp = fmul(one_over_n2, pw, "framp.amp");
            store_f(builder, elem(builder, f32t, freq_out, i, "framp.of"), freq);
            store_f(
                builder,
                elem(builder, f32t, amp_out, i, "framp.oa"),
                unary_f32(call.module, builder, f32t, "llvm.sqrt.f32", amp),
            );
        },
    );
}
