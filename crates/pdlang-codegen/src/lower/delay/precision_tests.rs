//! `-fprecision=single`: the pd modes' delay and table kernels in binary32 (docs/DESIGN-inexact.md section 5.2,
//! step S4). Through the JIT of the ctx module `compile::build` makes with `Precision::Single`, in both pd modes:
//! `vd~` takes the binary32 interpolation (`vd-float`'s) in libpd mode too, with Pd's `x_sr` the value Pd built
//! with 32-bit floats computes, `(float)((double) sr * 0.001)`; `tabread4~` with an onset sums `in + onset` in
//! float; `tabosc4~` keeps its phase in float. Each equals a Rust f32 model of Pd's formula bit for bit. The init /
//! message-rate coefficients (`vcf~`'s ampcorrect, `hip~`'s coefficient, the delay rings' `x_sr`) are checked as
//! functions of their inputs. The IR of each kernel holds no double operation under the flag (but `x_sr`'s product,
//! once per init in `pdlang_init`); hvcc mode's IR is the same with the flag and without, and the default build's
//! kernels are the double ones.
use super::pdvd_tests::{bits, pd_interp, vd_patch};
use super::*;
use crate::compile::{build, with_lowering_precision, Abi, Precision, Request};
use crate::lower::eval::tabsig::tabsig_ref;
use inkwell::context::Context;
use inkwell::types::FloatType;
use pdlang_front::pdparse::CompatMode;

const MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn module<'c>(
    ctx: &'c Context,
    text: &str,
    mode: CompatMode,
    precision: Precision,
) -> inkwell::module::Module<'c> {
    let req = Request {
        path: "pprecds_test.pd",
        text,
        compat: mode,
        random_seeds: None,
        noise_seeds: None,
        max_sr: 48000,
        abi: Abi::Ctx,
        include: &[],
        finite_math_only: false,
        math_host: false,
        precision,
        sym_prefix: "",
        text_line_cap: 64,
        max_pending_messages: 64,
        host_atoms: pdlang_control::control::HostAtoms::All,
        host_receives: None,
        host_block_multiple: 1,
    };
    match build(ctx, &req, |_, _| -> Result<(), ()> { Ok(()) }) {
        Ok((m, _)) => m,
        Err(crate::compile::Failure::Lower(e, _)) => panic!("{mode:?} {precision:?}: {e}"),
        Err(crate::compile::Failure::Verify(e)) => panic!("{mode:?} {precision:?}: {e}"),
        Err(_) => panic!("{mode:?} {precision:?}: the patch does not load"),
    }
}

fn ir(text: &str, mode: CompatMode, precision: Precision) -> String {
    let ctx = Context::create();
    let m = module(&ctx, text, mode, precision);
    m.print_to_string().to_string()
}

/// Both dac~ channels of `text` over `nblk` blocks of 64 at `sr`.
fn run(
    text: &str,
    mode: CompatMode,
    precision: Precision,
    sr: f64,
    nblk: usize,
) -> (Vec<f32>, Vec<f32>) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = module(&ctx, text, mode, precision);
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = crate::lower::abi::test_proc::PlanarProc::get(&ee).unwrap();
    let sz = unsafe { size.call() } as usize;
    let mut ctxbuf = vec![0u128; sz / 16 + 1];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    let mut out = vec![0f32; 2 * 64];
    let (mut l, mut r) = (Vec::new(), Vec::new());
    unsafe { init.call(cp, sr) };
    for _ in 0..nblk {
        unsafe { proc_.call(cp, out.as_mut_ptr(), 64) };
        l.extend_from_slice(&out[..64]);
        r.extend_from_slice(&out[64..]);
    }
    (l, r)
}

/// A kernel of two float arguments emitted at the builder's position.
type Kernel2 =
    for<'c> fn(&Builder<'c>, FloatType<'c>, FloatValue<'c>, FloatValue<'c>) -> FloatValue<'c>;

fn srms_k<'c>(
    b: &Builder<'c>,
    t: FloatType<'c>,
    sr: FloatValue<'c>,
    _: FloatValue<'c>,
) -> FloatValue<'c> {
    pd_srms_ir(b, t, sr, ["a", "b", "c"])
}

fn amp_k<'c>(
    b: &Builder<'c>,
    t: FloatType<'c>,
    q: FloatValue<'c>,
    _: FloatValue<'c>,
) -> FloatValue<'c> {
    crate::lower::kernels::pd_vcf_qcoefs_direct(b, t, q).1
}

fn qinv_k<'c>(
    b: &Builder<'c>,
    t: FloatType<'c>,
    q: FloatValue<'c>,
    _: FloatValue<'c>,
) -> FloatValue<'c> {
    crate::lower::kernels::pd_vcf_qcoefs_direct(b, t, q).0
}

fn hip_k<'c>(
    b: &Builder<'c>,
    t: FloatType<'c>,
    hz: FloatValue<'c>,
    sr: FloatValue<'c>,
) -> FloatValue<'c> {
    crate::lower::eval::pd_hip_coef(b, t, hz, sr, "c")
}

/// A JIT of `f(a, b) -> float` built by `kernel` under `precision`, called on every pair of `args`.
fn kernel2(precision: Precision, args: &[(f32, f32)], kernel: Kernel2) -> Vec<f32> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = ctx.create_module("k");
    let f32t = ctx.f32_type();
    let f = m.add_function("k", f32t.fn_type(&[f32t.into(), f32t.into()], false), None);
    let b = ctx.create_builder();
    b.position_at_end(ctx.append_basic_block(f, "entry"));
    let a0 = f.get_nth_param(0).unwrap().into_float_value();
    let a1 = f.get_nth_param(1).unwrap().into_float_value();
    let r = with_lowering_precision(precision, || kernel(&b, f32t, a0, a1));
    b.build_return(Some(&r)).unwrap();
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    type KFn = unsafe extern "C" fn(f32, f32) -> f32;
    let k = unsafe { ee.get_function::<KFn>("k") }.unwrap();
    args.iter()
        .map(|(x, y)| unsafe { k.call(*x, *y) })
        .collect()
}

fn same(a: f32, b: f32) -> bool {
    a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())
}

fn all_same(a: &[f32], b: &[f32]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| same(*x, *y))
}

/// C's `(int)x` on a float as the kernels compute it (`cvtt_i32`): INT_MIN outside the int range and for NaN.
fn cvt(x: f32) -> i32 {
    if x > -2147483648.0f32 && x < 2147483648.0f32 {
        x.trunc() as i32
    } else {
        i32::MIN
    }
}

// ---------------------------------------------------------------------------------------------------------------
// vd~ / delread4~

/// Pd's `sigdelwrite_perform` + `sigvd_perform` under `-fprecision=single`: Pd's `x_sr` and the binary32
/// interpolation (`pdvd_tests::pd_ref_in` with that change).
fn vd_single_ref(x: &[f32], dms: &[f32], sr: f32, wms: f32, writer_first: bool) -> Vec<f32> {
    let n = 64usize;
    let nsamps = pd_cn_at(sr, wms) as usize;
    let mut buf = vec![0f32; nsamps + 4];
    let mut phase = 4usize;
    let srv = (sr as f64 * 0.001) as f32;
    let zerodel: f32 = if writer_first { 0.0 } else { 64.0 };
    let limit = (nsamps - n) as f32;
    let mut out = vec![0f32; x.len()];
    let write = |buf: &mut Vec<f32>, phase: &mut usize, blk: &[f32]| {
        for &f in blk {
            buf[*phase] = if pdlang_control::control::pd_bigorsmall(f) {
                0.0
            } else {
                f
            };
            *phase += 1;
            if *phase == nsamps + 4 {
                for j in 0..4 {
                    buf[j] = buf[nsamps + j];
                }
                *phase = 4;
            }
        }
    };
    for t0 in (0..x.len()).step_by(n) {
        if writer_first {
            write(&mut buf, &mut phase, &x[t0..t0 + n]);
        }
        let wp = phase as i64;
        let mut fnv = (n - 1) as f32;
        for i in 0..n {
            let mut del = srv * dms[t0 + i] - zerodel;
            if del.is_nan() || del < 1.00001f32 {
                del = 1.00001f32;
            }
            if del > limit {
                del = limit;
            }
            del += fnv;
            fnv -= 1.0;
            let idel = del as i32;
            let frac = del - idel as f32;
            let mut bp = wp - idel as i64;
            if bp < 4 {
                bp += nsamps as i64;
            }
            let bp = bp as usize;
            let (d, c, b, a) = (buf[bp - 3], buf[bp - 2], buf[bp - 1], buf[bp]);
            out[t0 + i] = pd_interp(a, b, c, d, frac, true);
        }
        if !writer_first {
            write(&mut buf, &mut phase, &x[t0..t0 + n]);
        }
    }
    out
}

const MOVING: [&str; 3] = ["osc~ 3", "*~ 5", "+~ 7"];

/// A moving delay (5 .. 15 ms at 3 Hz) on a 30 ms line, both DSP orders, 48 and 44.1 kHz: in both pd modes the vd~
/// is the binary32 kernel with the float `x_sr`, bit for bit; libpd mode's default build (Pd's double term) and
/// pdlang mode's (`vd-float` with Pd's double `x_sr`) differ from it.
#[test]
fn vd_single_is_the_binary32_kernel_in_both_pd_modes() {
    for sr in [48000.0f32, 44100.0] {
        for wf in [false, true] {
            for mode in MODES {
                let nblk = 120;
                let (x, y) = run(
                    &vd_patch(30.0, &MOVING, wf, false),
                    mode,
                    Precision::Single,
                    sr as f64,
                    nblk,
                );
                let (x2, dms) = run(
                    &vd_patch(30.0, &MOVING, wf, true),
                    mode,
                    Precision::Single,
                    sr as f64,
                    nblk,
                );
                assert_eq!(bits(&x), bits(&x2), "the same input");
                let want = vd_single_ref(&x, &dms, sr, 30.0, wf);
                assert_eq!(bits(&y), bits(&want), "{mode:?} sr {sr} writer first {wf}");
                let (xd, yd) = run(
                    &vd_patch(30.0, &MOVING, wf, false),
                    mode,
                    Precision::Double,
                    sr as f64,
                    nblk,
                );
                assert_eq!(bits(&x), bits(&xd), "{mode:?}: the input moved");
                // pdlang mode's default is the binary32 kernel with Pd's `x_sr` already: the flag leaves it.
                assert_eq!(
                    bits(&y) != bits(&yd),
                    mode == CompatMode::Libpd,
                    "{mode:?} sr {sr} writer first {wf}"
                );
                // The moved samples differ by the binary32 interpolation's rounding only (the delay is the
                // default build's).
                let worst = |from: usize| {
                    y[from..]
                        .iter()
                        .zip(&yd[from..])
                        .map(|(a, b)| (a - b).abs())
                        .fold(0f32, f32::max)
                };
                assert!(
                    worst(0) < 2.5e-7,
                    "{mode:?} sr {sr} writer first {wf}: {}",
                    worst(0)
                );
            }
        }
    }
}

/// Pd's `x_sr = sp[0]->s_sr * 0.001` (vd~ and delread~): with and without the flag the double product rounded once,
/// `(float)((double) sr * 0.001)`, what Pd built with 32-bit floats computes, at every integer rate 1 ..= 768000
/// and a fractional one. The float product `sr * 0.001f` differs at 48 kHz (48.0000038 against 48).
#[test]
fn srms_is_pds_float_build_value() {
    let mut srs: Vec<(f32, f32)> = (1..=768000u32).map(|s| (s as f32, 0.0)).collect();
    srs.push((12345.678, 0.0));
    for precision in [Precision::Single, Precision::Double] {
        let got = kernel2(precision, &srs, srms_k);
        for ((sr, _), g) in srs.iter().zip(&got) {
            assert!(
                same(*g, (*sr as f64 * 0.001) as f32),
                "{precision:?} {sr}: {g}"
            );
        }
    }
    assert_eq!((48000.0f64 * 0.001) as f32, 48.0);
    assert_ne!(48000.0f32 * 0.001f32, 48.0);
}

/// `x_sr`'s double product is emitted on the init side only: `pdlang_process` of a vd~ / delread~ patch under the
/// flag has no double value, and `pdlang_init`'s double values are the product's three (`_sr64`, `_srms64` and the
/// truncation to `x_sr`).
#[test]
fn srms_double_is_init_only() {
    let delread = "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 220;\n#X obj 0 0 delwrite~ a 100;\n\
                   #X obj 0 0 delread~ a 12.3;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n\
                   #X connect 2 0 3 1;\n"
        .to_string();
    for (obj, text, prefix) in [
        ("vd~", vd_patch(30.0, &MOVING, false, false), "%pdvd"),
        ("delread~", delread, "%pdelr"),
    ] {
        for mode in MODES {
            let s = ir(&text, mode, Precision::Single);
            let mut func = String::new();
            let mut init_doubles = 0;
            for l in s.lines() {
                if l.starts_with("define ") {
                    func = l.to_string();
                }
                if !l.contains(prefix) || !l.contains("double") {
                    continue;
                }
                assert!(
                    func.contains("@pdlang_init(") || func.contains("@pdlang_init_blocks("),
                    "{mode:?} {obj}: {l} in {func}"
                );
                assert!(
                    l.contains("_sr64") || l.contains("_srms64"),
                    "{mode:?} {obj}: {l}"
                );
                init_doubles += 1;
            }
            assert!(init_doubles >= 3, "{mode:?} {obj}: {init_doubles}\n{s}");
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// tabread4~ with an onset, tabosc4~

/// A `(subpatch)` graph holding `#X array t <n>` with `vals`.
fn array(vals: &[f32]) -> String {
    let n = vals.len();
    let v: Vec<String> = vals.iter().map(|f| format!("{}", f)).collect();
    format!(
        "#N canvas 0 0 1 1 (subpatch) 0;\n#X array t {n} float 3;\n#A 0 {};\n#X coords 0 1 {n} -1 1 1 1 0 0;\n\
         #X restore 0 0 graph;\n",
        v.join(" ")
    )
}

fn vals(n: usize) -> Vec<f32> {
    (0..n)
        .map(|i| (i as f32 * 0.37).sin() * 0.8 + (i as f32 * 1.3).cos() * 0.15)
        .collect()
}

/// Pd's `tabread4~` (d_array.c:530-575) under `-fprecision=single`: `findex = in + onset` in float, the rest as
/// the default build ([`tabsig_ref`]).
fn tr4_single(data: &[f32], x: f32, onset: f32) -> f32 {
    let max = data.len() as i32 - 3;
    let fi = x + onset;
    let i = cvt(fi);
    let (i, frac) = if i < 1 {
        (1, 0.0f32)
    } else if i > max {
        (max, 1.0f32)
    } else {
        (i, fi - i as f32)
    };
    let (a, b, c, d) = (
        data[i as usize - 1],
        data[i as usize],
        data[i as usize + 1],
        data[i as usize + 2],
    );
    let cmb = c - b;
    let k = (1.0 - frac) * f32::from_bits(0x3e2a_aaab);
    let t = (cmb * 3.0 + (a - d)) * frac - (a + a) + (b * 3.0 - d);
    (t * k + cmb) * frac + b
}

/// `phasor~ 5 -> *~ <span> -> -~ <off>` into `tabread4~ t` with `sig~ <onset>` (or a `phasor~ 0.5 -> *~ <onset>`
/// ramp when `ramp`) on its onset inlet; dac~ left the output, right the index input.
fn tr4_patch(n: usize, span: f32, off: f32, onset: f32, ramp: bool) -> String {
    let src = if ramp {
        format!("#X obj 0 0 phasor~ 0.5;\n#X obj 0 0 *~ {onset};\n")
    } else {
        format!("#X obj 0 0 sig~ {onset};\n#X obj 0 0 *~ 1;\n")
    };
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 phasor~ 5;\n#X obj 0 0 *~ {span};\n#X obj 0 0 -~ {off};\n{src}\
         #X obj 0 0 tabread4~ t;\n#X obj 0 0 dac~;\n{}#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 3 0 4 0;\n#X connect 2 0 5 0;\n#X connect 4 0 5 1;\n#X connect 5 0 6 0;\n\
         #X connect 2 0 6 1;\n",
        array(&vals(n))
    )
}

/// A read far from a large onset (the index loses the bits of Pd's double sum past binary32), and an onset ramp
/// over the whole table with the clamps at both ends: the float sum's model, bit for bit, in both pd modes; the
/// default build is Pd's double sum ([`tabsig_ref`]).
#[test]
fn tabread4_onset_single_is_the_float_sum() {
    let n = 66600;
    let data = vals(n);
    // (span, off, onset, ramp): x in [-off, span - off)
    let cases = [
        (1000.0f32, 0.0f32, 65536.3f32, false),
        (40.0, 20.0, 33333.33, false),
        (300.0, 150.0, 66650.0, true),
    ];
    for mode in MODES {
        for (span, off, onset, ramp) in cases {
            let text = tr4_patch(n, span, off, onset, ramp);
            let (y, x) = run(&text, mode, Precision::Single, 48000.0, 40);
            let (yd, xd) = run(&text, mode, Precision::Double, 48000.0, 40);
            assert_eq!(bits(&x), bits(&xd), "{mode:?}: the input moved");
            // the onset per sample: the constant, or the ramp `phasor~ 0.5 * onset` (its own phasor~)
            let ons: Vec<f32> = if ramp {
                let probe = tr4_patch(n, 1.0, 0.0, onset, true)
                    .replace("#X connect 2 0 6 1;\n", "#X connect 4 0 6 1;\n");
                run(&probe, mode, Precision::Single, 48000.0, 40).1
            } else {
                vec![onset; x.len()]
            };
            let want: Vec<f32> = x
                .iter()
                .zip(&ons)
                .map(|(a, o)| tr4_single(&data, *a, *o))
                .collect();
            assert!(all_same(&y, &want), "{mode:?} onset {onset}");
            let dbl: Vec<f32> = x
                .iter()
                .zip(&ons)
                .map(|(a, o)| tabsig_ref(&data, true, *a, *o))
                .collect();
            assert!(all_same(&yd, &dbl), "{mode:?} onset {onset}: default build");
            assert!(!all_same(&y, &yd), "{mode:?} onset {onset}: nothing moved");
        }
    }
}

/// d_osc.c's `tabosc4_tilde_perform` under `-fprecision=single` (`tabosc_sample_single`): over `freqs`, ticks of
/// 64, `x_conv = 1.0f / sr`, `x_phase` starting at `xph`.
fn tabosc_single(data: &[f32], freqs: &[f32], sr: f32, mut xph: f32) -> Vec<f32> {
    let np = data.len() as i32 - 3;
    let fnp = np as f32;
    let mask = np - 1;
    let conv = fnp * (1.0f32 / sr);
    let floor = |x: f32| -> i32 {
        let t = cvt(x);
        if x < t as f32 {
            t.wrapping_sub(1)
        } else {
            t
        }
    };
    let mut out = Vec::with_capacity(freqs.len());
    for blk in freqs.chunks(64) {
        let mut dph = fnp * xph;
        for f in blk {
            let ip = floor(dph);
            let frac = dph - ip as f32;
            let idx = (ip & mask) as usize;
            dph += f * conv;
            let (a, b, c, d) = (data[idx], data[idx + 1], data[idx + 2], data[idx + 3]);
            let cmb = c - b;
            let t = ((a - d) + cmb * 3.0) * frac - (a + a) + (b * 3.0 - d);
            let k = (1.0f32 - frac) * 0.1666667f32;
            out.push((t * k + cmb) * frac + b);
        }
        let jp = floor(dph);
        let turns = jp.wrapping_sub(jp & mask) as f32;
        xph = (dph - turns) * (1.0f32 / fnp);
    }
    out
}

/// `tabosc4~ t` (dac~ left) at the frequency `<src> -> *~ <span> -> -~ <off>` (also dac~ right).
fn tabosc_patch(n: usize, src: &str, span: f32, off: f32) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 {src};\n#X obj 0 0 *~ {span};\n#X obj 0 0 -~ {off};\n\
         #X obj 0 0 tabosc4~ t;\n#X obj 0 0 dac~;\n{}#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 2 0 4 1;\n",
        array(&vals(n))
    )
}

/// A sweep through zero (negative frequencies wrap the phase down), a slow oscillator (0.37 Hz: the float phase's
/// rounding is a large part of its step) and a fast one, on 2048 + 3 and 8 + 3 points: the float-phase model bit for
/// bit in both pd modes; the default build differs.
#[test]
fn tabosc4_single_is_the_float_phase() {
    let cases = [
        (2051usize, "phasor~ 3", 2000.0f32, 1000.0f32),
        (2051, "sig~ 0.37", 1.0, 0.0),
        (2051, "sig~ 9000.25", 1.0, 0.0),
        (11, "phasor~ 7", 400.0, 150.0),
    ];
    for mode in MODES {
        for (n, src, span, off) in cases {
            let text = tabosc_patch(n, src, span, off);
            let (y, f) = run(&text, mode, Precision::Single, 48000.0, 160);
            let (yd, fd) = run(&text, mode, Precision::Double, 48000.0, 160);
            assert_eq!(bits(&f), bits(&fd), "{mode:?}: the input moved");
            let want = tabosc_single(&vals(n), &f, 48000.0, 0.0);
            assert!(all_same(&y, &want), "{mode:?} {n} {src} {span} {off}");
            assert!(!all_same(&y, &yd), "{mode:?} {n} {src}: nothing moved");
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// vcf~'s ampcorrect, hip~'s coefficient

/// `vcf~`'s `ampcorrect = 2. - 2. / (q + 2.)` (d_osc.h:145): the float `2.0f - 2.0f / (q + 2.0f)` under the flag,
/// the double expression rounded once by default; qinv `1.0f / q` (q > 0) both ways.
#[test]
fn vcf_ampcorrect_single() {
    let mut qs: Vec<(f32, f32)> = vec![
        (0.0, 0.0),
        (-0.0, 0.0),
        (-1.0, 0.0),
        (-2.0, 0.0),
        (-3.0, 0.0),
        (f32::NAN, 0.0),
        (f32::INFINITY, 0.0),
        (1e-30, 0.0),
        (1e30, 0.0),
    ];
    let mut q = 1e-3f32;
    while q < 1e4 {
        qs.push((q, 0.0));
        q *= 1.0137;
    }
    let s = kernel2(Precision::Single, &qs, amp_k);
    let d = kernel2(Precision::Double, &qs, amp_k);
    let mut moved = 0;
    for ((q, _), (s, d)) in qs.iter().zip(s.iter().zip(&d)) {
        assert!(same(*s, 2.0f32 - 2.0f32 / (q + 2.0f32)), "q {q}: {s}");
        assert!(
            same(*d, (2.0 - 2.0 / (*q as f64 + 2.0)) as f32),
            "q {q}: {d}"
        );
        moved += usize::from(!same(*s, *d));
        if q.is_finite() && *q >= 0.0 {
            assert!((s - d).abs() <= 2.5e-7, "q {q}: {s} {d}");
        }
    }
    assert!(moved > 0);
    let si = kernel2(Precision::Single, &qs, qinv_k);
    let di = kernel2(Precision::Double, &qs, qinv_k);
    assert!(all_same(&si, &di));
}

/// `sighip_ft1`'s `c_coef = 1 - f * (2 * 3.14159) / x_sr` (d_filter.c:41-50): in float under the flag, with the
/// same clamps; from 0 Hz to past the clamp at both rates.
#[test]
fn hip_coef_single() {
    let mut args: Vec<(f32, f32)> = Vec::new();
    for sr in [44100.0f32, 48000.0] {
        for hz in [-5.0f32, 0.0, f32::NAN, 1e-6, 1e9] {
            args.push((hz, sr));
        }
        let mut hz = 0.01f32;
        while hz < 30000.0 {
            args.push((hz, sr));
            hz *= 1.011;
        }
    }
    let s = kernel2(Precision::Single, &args, hip_k);
    let d = kernel2(Precision::Double, &args, hip_k);
    let maxss = |a: f32, b: f32| if a > b { a } else { b };
    let minss = |a: f32, b: f32| if a < b { a } else { b };
    let k32 = crate::lower::eval::PD_FILT_TWOPI as f32;
    let mut moved = 0;
    for ((hz, sr), (s, d)) in args.iter().zip(s.iter().zip(&d)) {
        let f = maxss(*hz, 0.0);
        let want = maxss(minss(1.0f32 - (f * k32) / sr, 1.0), 0.0);
        assert!(same(*s, want), "{hz} {sr}: {s} want {want}");
        let wd = (1.0 - (f as f64 * crate::lower::eval::PD_FILT_TWOPI) / *sr as f64) as f32;
        assert!(same(*d, maxss(minss(wd, 1.0), 0.0)), "{hz} {sr}: {d}");
        moved += usize::from(!same(*s, *d));
        assert!((s - d).abs() <= 2.5e-7, "{hz} {sr}: {s} {d}");
    }
    assert!(moved > 0);
}

// ---------------------------------------------------------------------------------------------------------------
// IR shape

/// The probe-like patches of the moved kernels, with the value-name prefixes of each kernel's IR. An idle `[r pin]`
/// drives vcf~'s q and hip~'s cutoff from queue cells (else both fold at compile time).
fn shape_patches() -> Vec<(&'static str, String, &'static [&'static str])> {
    let vd = vd_patch(30.0, &MOVING, false, false);
    let delread = "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 220;\n#X obj 0 0 delwrite~ a 100;\n\
                   #X obj 0 0 delread~ a 12.3;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n\
                   #X connect 2 0 3 1;\n"
        .to_string();
    let tr4 = tr4_patch(1000, 300.0, 0.0, 500.5, false);
    let tabosc = tabosc_patch(2051, "phasor~ 3", 400.0, 100.0);
    let vcf =
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 noise~;\n#X obj 0 0 sig~ 800;\n#X obj 0 0 r pin;\n\
               #X obj 0 0 vcf~ 4;\n#X obj 0 0 dac~;\n#X connect 0 0 3 0;\n#X connect 1 0 3 1;\n\
               #X connect 2 0 3 2;\n#X connect 3 0 4 0;\n#X connect 3 1 4 1;\n"
            .to_string();
    let hip =
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 noise~;\n#X obj 0 0 r pin;\n#X obj 0 0 hip~ 300;\n\
               #X obj 0 0 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n\
               #X connect 2 0 3 1;\n"
            .to_string();
    vec![
        ("vd~", vd, &["%pdvd"]),
        ("delread~", delread, &["%pdelr"]),
        ("tabread4~", tr4, &["%tr4_"]),
        ("tabosc4~", tabosc, &["%to_"]),
        ("vcf~", vcf, &["%pdvcf_q2", "%pdvcf_dv", "%pdvcf_amp"]),
        ("hip~", hip, &["%pdhip_coef"]),
    ]
}

/// Under the flag no value of a moved kernel is a double (no `fpext`, double op or `fptrunc`) but `x_sr`'s init-time
/// product; by default each
/// kernel has double values. hvcc mode: the same IR with the flag and without.
#[test]
fn single_ir_has_no_double_in_the_moved_kernels() {
    for (obj, text, prefixes) in shape_patches() {
        let kernel_lines = |s: &str| -> Vec<String> {
            s.lines()
                .filter(|l| prefixes.iter().any(|p| l.contains(p)))
                .map(str::to_string)
                .collect()
        };
        for mode in MODES {
            let s = ir(&text, mode, Precision::Single);
            let ks = kernel_lines(&s);
            assert!(!ks.is_empty(), "{mode:?} {obj}: no kernel lines\n{s}");
            // `x_sr`'s product stays double, once per init (`srms_double_is_init_only`).
            for l in ks
                .iter()
                .filter(|l| !l.contains("_sr64") && !l.contains("_srms64"))
            {
                assert!(!l.contains("double"), "{mode:?} {obj}: {l}");
            }
            assert!(
                !s.lines().any(|l| l.contains(" fast ")
                    || l.contains(" afn ")
                    || l.contains(" contract ")),
                "{mode:?} {obj}"
            );
            let d = ir(&text, mode, Precision::Double);
            assert!(
                kernel_lines(&d).iter().any(|l| l.contains("double")),
                "{mode:?} {obj}: the default kernel has no double\n{d}"
            );
        }
        assert_eq!(
            hvcc_ir(&text, Precision::Single),
            hvcc_ir(&text, Precision::Double),
            "hvcc {obj}"
        );
    }
}

/// hvcc mode's IR of `text`, or its refusal.
fn hvcc_ir(text: &str, precision: Precision) -> Result<String, ()> {
    let ctx = Context::create();
    let req = Request {
        path: "pprecds_test.pd",
        text,
        compat: CompatMode::Hvcc,
        random_seeds: None,
        noise_seeds: None,
        max_sr: 48000,
        abi: Abi::Ctx,
        include: &[],
        finite_math_only: false,
        math_host: false,
        precision,
        sym_prefix: "",
        text_line_cap: 64,
        max_pending_messages: 64,
        host_atoms: pdlang_control::control::HostAtoms::All,
        host_receives: None,
        host_block_multiple: 1,
    };
    build(&ctx, &req, |_, _| -> Result<(), ()> { Ok(()) })
        .map(|(m, _)| m.print_to_string().to_string())
        .map_err(|_| ())
}
