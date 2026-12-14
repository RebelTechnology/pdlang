//! Vanilla Pd 0.56-5's signal `log~` in libpd / pdlang mode (`Signal::LogBin`, `kernels::pd_log_tilde_f32`;
//! `src/d_arithmetic.c` `log_tilde_perform` / `log_tilde_perform_scalar` / `log_tilde_perform_reversescalar`): it lowers
//! in both pd modes and is refused in hvcc mode with the walk's unknown-class text; the IR of each class (the double
//! `log` call, the `-1000` select, the multiplier select, the `g == 1 || g <= 0` select); the JIT's values equal Pd's
//! formulas bit for bit (the host's glibc `log` / `logf`), a scalar left operand included; the refused forms and the
//! two flags (`-fprecision=single`, `-fmath=host`).
use crate::compile::{build, Abi, Failure, Precision, Request};
use inkwell::context::Context;
use pdlang_front::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// The text hvcc mode refuses a connected `log~` with, as before `log~` was lowered in the pd modes.
const HVCC_REFUSAL: &str = "node 4 inlet 0 is driven by `log~`, expected osc~/phasor~/sig~/*~/+~/-~//~/max~/min~/clip~/wrap~/lop~/hip~/noise~/bp~/abs~/exp~/q8_sqrt~/sqrt~/rsqrt~/q8_rsqrt~/cos~/rpole~/rzero~/rzero_rev~/biquad~/cpole~/czero~/czero_rev~/r~ (osc~/phasor~/sig~/*~/+~/-~//~/max~/min~/clip~/wrap~/lop~/hip~/noise~/bp~/abs~/exp~/q8_sqrt~/sqrt~/rsqrt~/q8_rsqrt~/cos~/rpole~/rzero~/rzero_rev~/biquad~/cpole~/czero~/czero_rev~/s~/r~/dac~ scope)";

fn request(text: &str, mode: CompatMode, precision: Precision, math_host: bool) -> Request<'_> {
    Request {
        path: "plogsig_test.pd",
        text,
        compat: mode,
        random_seeds: None,
        noise_seeds: None,
        max_sr: 48000,
        abi: Abi::Ctx,
        include: &[],
        finite_math_only: false,
        math_host,
        precision,
        sym_prefix: "",
        text_line_cap: 64,
        max_pending_messages: 64,
        host_atoms: pdlang_control::control::HostAtoms::All,
        host_receives: None,
        host_block_multiple: 1,
    }
}

/// The lowering's refusal text of `text` in `mode` (the build must fail in the lowering).
fn refusal(text: &str, mode: CompatMode) -> String {
    refusal_with(text, mode, Precision::Double, false)
}

fn refusal_with(text: &str, mode: CompatMode, precision: Precision, math_host: bool) -> String {
    let ctx = Context::create();
    let r = build(
        &ctx,
        &request(text, mode, precision, math_host),
        |_, _| -> Result<(), ()> { Ok(()) },
    );
    let e = match r {
        Err(Failure::Lower(e, _)) => e.into_text(),
        Err(_) => panic!("{mode:?}: refused outside the lowering"),
        Ok(_) => panic!("{mode:?}: builds, a refusal was expected"),
    };
    e
}

fn ir(text: &str, mode: CompatMode, precision: Precision, math_host: bool) -> String {
    let ctx = Context::create();
    let m = build(
        &ctx,
        &request(text, mode, precision, math_host),
        |_, _| -> Result<(), ()> { Ok(()) },
    )
    .unwrap_or_else(|_| panic!("builds in {mode:?} {precision:?}"))
    .0;
    m.print_to_string().to_string()
}

/// Both dac~ channels of `text` over `n` samples (48 kHz, `pdlang_process` per 64).
fn run(text: &str, mode: CompatMode, precision: Precision, n: usize) -> (Vec<f32>, Vec<f32>) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = build(
        &ctx,
        &request(text, mode, precision, false),
        |_, _| -> Result<(), ()> { Ok(()) },
    )
    .unwrap_or_else(|_| panic!("builds in {mode:?} {precision:?}"))
    .0;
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
    unsafe { init.call(cp, 48000.0) };
    while l.len() < n {
        unsafe { proc_.call(cp, out.as_mut_ptr(), 64) };
        l.extend_from_slice(&out[..64]);
        r.extend_from_slice(&out[64..]);
    }
    l.truncate(n);
    r.truncate(n);
    (l, r)
}

/// Bit-equal, any NaN equal to any NaN, and a `-0` expected value is the `+0` the `dac~` accumulation (`s + 0`) stores.
fn same(a: f32, b: f32) -> bool {
    let b = b + 0.0;
    a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())
}

/// `phasor~ 3 -> *~ 100 -> -~ 50 -> log~ <arg> -> dac~` (both channels); `extra` adds boxes (nodes 5..) and wires.
fn ramp_patch(arg: &str, extra: &str) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 phasor~ 3;\n#X obj 0 0 *~ 100;\n#X obj 0 0 -~ 50;\n#X obj 0 0 log~{arg};\n\
         #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
         #X connect 3 0 4 1;\n{extra}"
    )
}

/// A signal base: `phasor~ 7` into the right inlet of the `log~` of [`ramp_patch`] (node 5).
fn vector_patch() -> String {
    ramp_patch("", "#X obj 0 0 phasor~ 7;\n#X connect 5 0 3 1;\n")
}

/// A base sent by a message at load: `loadbang -> (msg 3) -> log~ inlet 1`.
fn msg_patch(arg: &str, base: &str) -> String {
    ramp_patch(
        arg,
        &format!(
            "#X obj 0 0 loadbang;\n#X msg 0 0 {base};\n#X connect 5 0 6 0;\n#X connect 6 0 3 1;\n"
        ),
    )
}

/// The ramp of [`ramp_patch`] without the `log~`: `phasor~ 3 -> *~ 100 -> -~ 50 -> dac~`.
fn ramp_input_patch() -> String {
    "#N canvas 0 0 1 1 10;\n#X obj 0 0 phasor~ 3;\n#X obj 0 0 *~ 100;\n#X obj 0 0 -~ 50;\n#X obj 0 0 dac~;\n\
     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n"
        .to_string()
}

/// `sig~ x -> log~ <arg> <- (msg base) <- loadbang`, `log~ -> dac~ left`.
fn const_msg_patch(x: &str, arg: &str, base: &str) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ {x};\n#X obj 0 0 log~{arg};\n#X obj 0 0 dac~;\n#X obj 0 0 loadbang;\n\
         #X msg 0 0 {base};\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 4 0 1 1;\n"
    )
}

/// `sig~ x -> log~ <arg> -> dac~ left`.
fn const_patch(x: &str, arg: &str) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ {x};\n#X obj 0 0 log~{arg};\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n"
    )
}

/// `sig~ x -> log~ <- sig~ g`, `log~ -> dac~ left`.
fn const_vec_patch(x: &str, g: &str) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ {x};\n#X obj 0 0 sig~ {g};\n#X obj 0 0 log~;\n#X obj 0 0 dac~;\n\
         #X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n"
    )
}

/// Pd's `log_tilde_perform_scalar` for one sample with the host's glibc `log`: a float multiplier, double product.
fn pd_scalar(x: f32, base: f32) -> f32 {
    if x <= 0.0 {
        return -1000.0;
    }
    let mult: f32 = if base > 0.0 && base != 1.0 {
        (1.0f64 / f64::from(base).ln()) as f32
    } else {
        1.0
    };
    (f64::from(x).ln() * f64::from(mult)) as f32
}

/// Pd's `log_tilde_perform` for one sample: libpd.a's `-ffast-math` build takes `logf` for the `g == 1 || g <= 0`
/// branch (`d_arithmetic.o`: a `logf` call there, `log` / `divsd` in the other).
fn pd_vector(x: f32, g: f32) -> f32 {
    if x <= 0.0 {
        -1000.0
    } else if g == 1.0 || g <= 0.0 {
        x.ln()
    } else {
        (f64::from(x).ln() / f64::from(g).ln()) as f32
    }
}

/// `-fprecision=single`: Pd's formulas with float arithmetic and `logf` throughout.
fn single_scalar(x: f32, base: f32) -> f32 {
    if x <= 0.0 {
        return -1000.0;
    }
    let mult: f32 = if base > 0.0 && base != 1.0 {
        1.0f32 / base.ln()
    } else {
        1.0
    };
    x.ln() * mult
}

fn single_vector(x: f32, g: f32) -> f32 {
    if x <= 0.0 {
        -1000.0
    } else if g == 1.0 || g <= 0.0 {
        x.ln()
    } else {
        x.ln() / g.ln()
    }
}

const XS: [&str; 10] = [
    "-5", "0", "1e-30", "0.25", "1", "2.5", "10", "123456", "1e30", "3e38",
];
const BASES: [&str; 8] = ["0", "1", "-3", "2", "10", "0.5", "1e-30", "1e30"];

/// libpd and pdlang mode lower `log~`; hvcc mode refuses it with the text it had before, with or without the flags.
#[test]
fn lowers_in_pd_modes_and_is_refused_in_hvcc_mode() {
    let text = ramp_patch(" 2", "");
    for mode in PD_MODES {
        let ctx = Context::create();
        build(
            &ctx,
            &request(&text, mode, Precision::Double, false),
            |_, _| -> Result<(), ()> { Ok(()) },
        )
        .unwrap_or_else(|_| panic!("{mode:?} builds a `log~`"));
    }
    for (precision, host) in [
        (Precision::Double, false),
        (Precision::Single, false),
        (Precision::Double, true),
        (Precision::Single, true),
    ] {
        let e = refusal_with(&text, CompatMode::Hvcc, precision, host);
        assert_eq!(e, HVCC_REFUSAL, "{precision:?} {host}");
    }
    // An unconnected `log~` is dropped in hvcc mode with a `dropped-box` warning, and accepted (it computes nothing) in
    // the pd modes.
    let lone = "#N canvas 0 0 1 1 10;\n#X obj 0 0 log~ 2;\n#X obj 0 0 sig~ 0;\n#X obj 0 0 dac~;\n#X connect 1 0 2 0;\n";
    let ctx = Context::create();
    let (r, w) = pdlang_control::control::warn::collect(|| {
        build(
            &ctx,
            &request(lone, CompatMode::Hvcc, Precision::Double, false),
            |_, _| -> Result<(), ()> { Ok(()) },
        )
        .is_ok()
    });
    assert!(r, "hvcc mode drops the lone `log~`");
    assert_eq!(w.len(), 1, "{w:?}");
    assert_eq!(w[0].name, pdlang_control::control::warn::DROPPED_BOX);
    for mode in PD_MODES {
        let ctx = Context::create();
        assert!(build(
            &ctx,
            &request(lone, mode, Precision::Double, false),
            |_, _| -> Result<(), ()> { Ok(()) }
        )
        .is_ok());
    }
}

/// The scalar class with an argument: one double `log` call, the `-1000` select on `x <= 0` (ordered, so a NaN reaches
/// `log`), the product with the multiplier constant `(float) (1 / log(2))` extended to double, one `fptrunc`.
#[test]
fn ir_scalar_argument() {
    for mode in PD_MODES {
        let t = ir(&ramp_patch(" 2", ""), mode, Precision::Double, false);
        assert_eq!(t.matches("call double @log(").count(), 1, "{t}");
        assert!(!t.contains("@logf"), "{t}");
        assert!(t.contains("fcmp ole float %sub, 0.000000e+00"), "{t}");
        assert!(t.contains("select i1 %pdlg_c, float -1.000000e+03"), "{t}");
        // (float) (1. / log(2)) = 1.442695021629333...: the double product `log(x) * (double) multiplier`.
        let mult = (1.0f64 / 2.0f64.ln()) as f32;
        let k = format!("f0x{:016X}", f64::from(mult).to_bits());
        assert!(t.contains(&format!("fmul double %log, {k}")), "{k}\n{t}");
        assert!(t.contains("fptrunc double %pdlg_p to float"), "{t}");
        // No multiplier select and no division: the base is known at lowering.
        assert!(!t.contains("pdlg_inv"), "{t}");
        // A base of 1, 0, or less (and a NaN, an `ogt` that fails) has multiplier 1.
        for base in [" 1", " 0", " -3"] {
            let t = ir(&ramp_patch(base, ""), mode, Precision::Double, false);
            assert!(t.contains("fmul double %log, 1.000000e+00"), "{base}\n{t}");
        }
    }
}

/// The scalar class with a message-set base: the multiplier is chosen at run time, `(g > 0 && g != 1) ? (float) (1. /
/// log(g)) : 1` (an `ogt` and an `une`), the product in double.
#[test]
fn ir_scalar_message_base() {
    for mode in PD_MODES {
        for t in [
            ir(&msg_patch("", "3"), mode, Precision::Double, false),
            ir(&msg_patch(" 2", "3"), mode, Precision::Double, false),
        ] {
            assert_eq!(t.matches("call double @log(").count(), 2, "{t}");
            assert!(t.contains("fcmp ogt float %ksig.v, 0.000000e+00"), "{t}");
            assert!(t.contains("fcmp une float %ksig.v, 1.000000e+00"), "{t}");
            assert!(t.contains("fdiv double 1.000000e+00, %log"), "{t}");
            assert!(
                t.contains("select i1 %pdlg_ok, float %pdlg_f, float 1.000000e+00"),
                "{t}"
            );
            assert!(t.contains("fmul double %log, %pdlg_m"), "{t}");
            assert!(t.contains("select i1 %pdlg_c5, float -1.000000e+03"), "{t}");
        }
    }
}

/// The vector class (a signal on the right inlet): `g == 1 || g <= 0` takes the float `logf`, else the double quotient
/// `log(x) / log(g)` rounded once; the `-1000` select on `x <= 0` last.
#[test]
fn ir_vector_base() {
    for mode in PD_MODES {
        let t = ir(&vector_patch(), mode, Precision::Double, false);
        assert_eq!(t.matches("call double @log(").count(), 2, "{t}");
        assert_eq!(t.matches("call float @logf(").count(), 1, "{t}");
        assert!(t.contains("fcmp oeq float %pdph_out3, 1.000000e+00"), "{t}");
        assert!(t.contains("fcmp ole float %pdph_out3, 0.000000e+00"), "{t}");
        assert!(t.contains("fdiv double %log, %log7"), "{t}");
        assert!(
            t.contains("select i1 %pdlg_pl, float %logf, float %pdlg_f"),
            "{t}"
        );
        assert!(t.contains("select i1 %pdlg_c8, float -1.000000e+03"), "{t}");
    }
}

/// Every `log~` class and mode: the JIT's samples equal Pd's formula bit for bit, over constants that hit each branch.
#[test]
fn values_bit_exact() {
    for mode in PD_MODES {
        // scalar class: an argument; a bare `log~` is base 0.
        for x in XS {
            for base in BASES {
                let (l, _) = run(
                    &const_patch(x, &format!(" {base}")),
                    mode,
                    Precision::Double,
                    64,
                );
                let want = pd_scalar(x.parse().unwrap(), base.parse().unwrap());
                assert!(
                    l.iter().all(|v| same(*v, want)),
                    "{mode:?} log~ {base} x={x}: got {:?} want {want:?}",
                    &l[..2]
                );
            }
            let (l, _) = run(&const_patch(x, ""), mode, Precision::Double, 64);
            let want = pd_scalar(x.parse().unwrap(), 0.0);
            // a bare `log~` with a signal on neither right inlet: base 0, the natural log
            assert!(l.iter().all(|v| same(*v, want)), "{mode:?} bare x={x}");
        }
        // vector class: a signal on the right inlet.
        for x in XS {
            for g in [
                "-3",
                "0",
                "1",
                "0.5",
                "2",
                "10",
                "1e-30",
                "1e30",
                "1.0000001",
            ] {
                let (l, _) = run(&const_vec_patch(x, g), mode, Precision::Double, 64);
                let want = pd_vector(x.parse().unwrap(), g.parse().unwrap());
                assert!(
                    l.iter().all(|v| same(*v, want)),
                    "{mode:?} x={x} g={g}: got {:?} want {want:?}",
                    &l[..2]
                );
            }
        }
    }
}

/// A base sent to the right inlet by a message is the scalar class (the multiplier form), with or without an argument;
/// a `sig~` there is the vector class: `log~` of 8 over base 2 is 3 either way, but `1.25` over base 3 differs in the
/// last place between the two forms, so the two are told apart by their bits.
#[test]
fn message_base_is_the_scalar_class_and_a_sig_is_the_vector_class() {
    // x = 5 over a base of 3, 7, 0.5, 1.25: the multiplier form and the quotient form give different floats.
    let mut told_apart = 0;
    for mode in PD_MODES {
        for base in ["3", "7", "0.5", "1.25", "10", "0", "1", "-2"] {
            let x = 5.0f32;
            let g: f32 = base.parse().unwrap();
            for arg in ["", " 2"] {
                let (l, _) = run(
                    &const_msg_patch("5", arg, base),
                    mode,
                    Precision::Double,
                    64,
                );
                assert!(
                    l.iter().all(|v| same(*v, pd_scalar(x, g))),
                    "{mode:?} log~{arg} msg base {base}: {:?}",
                    &l[..2]
                );
            }
            let (l, _) = run(&const_vec_patch("5", base), mode, Precision::Double, 64);
            assert!(
                l.iter().all(|v| same(*v, pd_vector(x, g))),
                "{mode:?} sig base {base}: {:?}",
                &l[..2]
            );
            if pd_scalar(x, g).to_bits() != pd_vector(x, g).to_bits() {
                told_apart += 1;
            }
        }
    }
    assert!(told_apart > 0, "no base separates the two classes");
}

/// A ramp over [-50, 50): the `x <= 0` half is exactly -1000, the rest the formula, per sample.
#[test]
fn ramp_matches_the_formula_per_sample() {
    for mode in PD_MODES {
        for (arg, base) in [
            ("", 0.0f32),
            (" 2", 2.0),
            (" 10", 10.0),
            (" 0.5", 0.5),
            (" 1", 1.0),
        ] {
            let (l, _) = run(&ramp_patch(arg, ""), mode, Precision::Double, 16000);
            // the input, `phasor~ 3 * 100 - 50` in float, read straight from the same ramp
            let (x, _) = run(&ramp_input_patch(), mode, Precision::Double, 16000);
            assert!(x.iter().any(|v| *v <= 0.0) && x.iter().any(|v| *v > 0.0));
            for (i, (xi, li)) in x.iter().zip(&l).enumerate() {
                assert!(
                    same(*li, pd_scalar(*xi, base)),
                    "{mode:?} log~{arg} sample {i}: x={xi} got {li} want {}",
                    pd_scalar(*xi, base)
                );
            }
        }
    }
}

/// An argument that is not a number is 0 (`atom_getfloatarg`), further arguments are ignored (Pd posts a note).
#[test]
fn argument_forms() {
    for mode in PD_MODES {
        let want = pd_scalar(7.0, 0.0);
        for arg in [" foo", " 0 5", " bar 3"] {
            let (l, _) = run(&const_patch("7", arg), mode, Precision::Double, 64);
            assert!(l.iter().all(|v| same(*v, want)), "{mode:?} log~{arg}");
        }
        let want = pd_scalar(7.0, 3.0);
        let (l, _) = run(&const_patch("7", " 3 5"), mode, Precision::Double, 64);
        assert!(l.iter().all(|v| same(*v, want)), "{mode:?} log~ 3 5");
    }
}

/// An argument and a signal on the right inlet: Pd's DSP sort ignores the connection (the argument makes the inlet a
/// float inlet), so the pd modes drop it and give the argument-only `log~ 2`'s samples; hvcc mode refuses `log~` as
/// before.
#[test]
fn argument_and_right_signal_is_dropped_in_pd_modes() {
    let text = ramp_patch(" 2", "#X obj 0 0 phasor~ 7;\n#X connect 5 0 3 1;\n");
    for mode in PD_MODES {
        let (l, r) = run(&text, mode, Precision::Double, 256);
        let (wl, wr) = run(&ramp_patch(" 2", ""), mode, Precision::Double, 256);
        assert!(
            l.iter().zip(&wl).all(|(a, b)| same(*a, *b)),
            "{mode:?} left"
        );
        assert!(
            r.iter().zip(&wr).all(|(a, b)| same(*a, *b)),
            "{mode:?} right"
        );
    }
    assert_eq!(refusal(&text, CompatMode::Hvcc), HVCC_REFUSAL);
}

/// Pd's `log_tilde_perform_reversescalar` for one sample (`scalarin` the value, `base` the signal sample): `base <= 1`
/// -> -1000, `scalarin < 0` (Pd's `scalarin <- 0`) -> -1000, else `log(scalarin) / log(base)` in double (libpd.a:
/// `log` / `divsd`), so a value 0 gives -inf.
fn pd_reverse(x: f32, g: f32) -> f32 {
    if g <= 1.0 || x < 0.0 {
        -1000.0
    } else {
        (f64::from(x).ln() / f64::from(g).ln()) as f32
    }
}

/// `sig~ g -> log~ <right>`, `loadbang -> (msg x) -> log~ <left>`, `log~ -> dac~ left`: the value is the main inlet's
/// scalar (the desugar's message-driven `sig~`) over a signal base.
fn rev_msg_patch(x: &str, g: &str) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ {g};\n#X obj 0 0 log~;\n#X obj 0 0 dac~;\n#X obj 0 0 loadbang;\n\
         #X msg 0 0 {x};\n#X connect 0 0 1 1;\n#X connect 3 0 4 0;\n#X connect 4 0 1 0;\n#X connect 1 0 2 0;\n"
    )
}

/// `sig~ g -> log~ <right>`, nothing on the left inlet, `log~ -> dac~ left`.
fn rev_none_patch(g: &str) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ {g};\n#X obj 0 0 log~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 1;\n\
         #X connect 1 0 2 0;\n"
    )
}

/// The reverse scalar class: a float on the left inlet of an argument-less `log~` (or nothing there, the scalar 0)
/// over a signal base equals Pd's formula bit for bit, -inf for a value 0 over a base above 1 included. A `sig~` of the
/// same value there is the vector class (the formulas differ for a base in (0, 1) and for a value 0).
#[test]
fn reverse_scalar_values() {
    let mut told_apart = 0;
    for mode in PD_MODES {
        for g in ["0.5", "1", "2", "-3", "0", "10", "1.0000001", "1e30"] {
            for x in ["-1", "0", "3", "-0", "0.25", "1", "1e-30", "3e38"] {
                let (xf, gf): (f32, f32) = (x.parse().unwrap(), g.parse().unwrap());
                let want = pd_reverse(xf, gf);
                let (l, _) = run(&rev_msg_patch(x, g), mode, Precision::Double, 128);
                assert!(
                    l.iter().all(|v| same(*v, want)),
                    "{mode:?} reverse x={x} g={g}: got {:?} want {want:?}",
                    &l[..2]
                );
                if want.to_bits() != pd_vector(xf, gf).to_bits() {
                    told_apart += 1;
                }
            }
            let want = pd_reverse(0.0, g.parse().unwrap());
            let (l, _) = run(&rev_none_patch(g), mode, Precision::Double, 128);
            assert!(
                l.iter().all(|v| same(*v, want)),
                "{mode:?} reverse, left unconnected, g={g}: got {:?} want {want:?}",
                &l[..2]
            );
        }
    }
    assert!(pd_reverse(0.0, 2.0) == f32::NEG_INFINITY);
    assert!(
        told_apart > 0,
        "no case separates the reverse and vector classes"
    );
}

/// `-fprecision=single`: the reverse class is `logf(x) / logf(g)` in float under the same two tests.
#[test]
fn reverse_scalar_single() {
    for mode in PD_MODES {
        for g in ["0.5", "1", "2", "10", "1.0000001"] {
            for x in ["-1", "0", "3", "0.25"] {
                let (xf, gf): (f32, f32) = (x.parse().unwrap(), g.parse().unwrap());
                let want = if gf <= 1.0 || xf < 0.0 {
                    -1000.0
                } else {
                    xf.ln() / gf.ln()
                };
                let (l, _) = run(&rev_msg_patch(x, g), mode, Precision::Single, 64);
                assert!(
                    l.iter().all(|v| same(*v, want)),
                    "{mode:?} single x={x} g={g}: {:?} want {want:?}",
                    &l[..2]
                );
            }
        }
    }
}

/// Pd's two-scalar form (a float on the left inlet of an argument-less `log~`, nothing or a float on its right
/// inlet: `log_tilde_perform_scalar` on one sample, copied over the block) and nothing on the left inlet over a scalar
/// base (the argument-less box with nothing on either inlet, `log~ 2`): the scalar class, -1000 for the scalar 0.
#[test]
fn two_scalar_and_left_unconnected_forms() {
    let two = |x: &str| {
        format!(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 log~;\n#X obj 0 0 dac~;\n#X obj 0 0 loadbang;\n#X msg 0 0 {x};\n\
             #X connect 2 0 3 0;\n#X connect 3 0 0 0;\n#X connect 0 0 1 0;\n"
        )
    };
    let two_base = |x: &str, base: &str| {
        format!(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 log~;\n#X obj 0 0 dac~;\n#X obj 0 0 loadbang;\n#X msg 0 0 {x};\n\
             #X msg 0 0 {base};\n#X connect 2 0 3 0;\n#X connect 2 0 4 0;\n#X connect 3 0 0 0;\n\
             #X connect 4 0 0 1;\n#X connect 0 0 1 0;\n"
        )
    };
    let none = |arg: &str| {
        format!(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 log~{arg};\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n"
        )
    };
    for mode in PD_MODES {
        for x in ["-1", "0", "3", "8", "0.5"] {
            let xf: f32 = x.parse().unwrap();
            let (l, _) = run(&two(x), mode, Precision::Double, 128);
            assert!(
                l.iter().all(|v| same(*v, pd_scalar(xf, 0.0))),
                "{mode:?} two x={x}"
            );
            for base in ["2", "0.25", "1", "0", "-2", "10"] {
                let want = pd_scalar(xf, base.parse().unwrap());
                let (l, _) = run(&two_base(x, base), mode, Precision::Double, 128);
                assert!(
                    l.iter().all(|v| same(*v, want)),
                    "{mode:?} two x={x} base {base}: {:?} want {want:?}",
                    &l[..2]
                );
            }
        }
        for arg in ["", " 2", " 0.5"] {
            let (l, _) = run(&none(arg), mode, Precision::Double, 128);
            assert!(
                l.iter().all(|v| same(*v, -1000.0)),
                "{mode:?} log~{arg}, nothing on its left inlet"
            );
        }
    }
}

/// A list of two or more atoms into the left inlet of a `log~` is spread over the value and base inlets in the pd
/// modes, with or without an argument, as Pd's `obj_list` does: it renders as its second atom into the right inlet and
/// its first into the left, the atoms past the base dropped; one atom is the float.
#[test]
fn list_into_the_value_inlet_is_spread() {
    let patch = |arg: &str, m: &str| {
        format!(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 log~{arg};\n#X obj 0 0 dac~;\n#X obj 0 0 loadbang;\n#X msg 0 0 {m};\n\
             #X connect 2 0 3 0;\n#X connect 3 0 0 0;\n#X connect 0 0 1 0;\n"
        )
    };
    let apart = |arg: &str, x: &str, base: &str| {
        format!(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 log~{arg};\n#X obj 0 0 dac~;\n#X obj 0 0 loadbang;\n#X msg 0 0 {x};\n\
             #X msg 0 0 {base};\n#X connect 2 0 4 0;\n#X connect 2 0 3 0;\n#X connect 3 0 0 0;\n\
             #X connect 4 0 0 1;\n#X connect 0 0 1 0;\n"
        )
    };
    for mode in PD_MODES {
        for (arg, m) in [
            (" 2", "8 4"),
            ("", "8 4"),
            (" 2", "list 8 4"),
            ("", "8 4 7 9"),
        ] {
            let (l, _) = run(&patch(arg, m), mode, Precision::Double, 128);
            let (want, _) = run(&apart(arg, "8", "4"), mode, Precision::Double, 128);
            assert!(
                l.iter().zip(&want).all(|(v, w)| same(*v, *w)),
                "{mode:?} log~{arg} [{m}(: {:?} want {:?}",
                &l[..2],
                &want[..2]
            );
            if arg.is_empty() {
                assert!(
                    l.iter().all(|v| same(*v, pd_scalar(8.0, 4.0))),
                    "{mode:?} [{m}("
                );
            }
        }
        // one atom: the float, through the left inlet's `sig~`
        let (l, _) = run(&patch(" 2", "8"), mode, Precision::Double, 64);
        assert!(l.iter().all(|v| same(*v, pd_scalar(8.0, 2.0))), "{mode:?}");
    }
}

/// Signal and message edges on one right inlet are refused with the signal-only-object text (as for every signal
/// class); a signal fan-in on the left inlet lowers and sums.
#[test]
fn mixed_and_fanned_in_edges() {
    let mixed = ramp_patch(
        "",
        "#X obj 0 0 phasor~ 7;\n#X obj 0 0 loadbang;\n#X msg 0 0 3;\n#X connect 5 0 3 1;\n#X connect 6 0 7 0;\n#X connect 7 0 3 1;\n",
    );
    let fan = ramp_patch(" 2", "#X obj 0 0 sig~ 3;\n#X connect 5 0 3 0;\n");
    for mode in PD_MODES {
        let e = refusal(&mixed, mode);
        assert!(e.contains("signal-only object `log~`"), "{mode:?}: {e}");
        // ramp + 3 into the left inlet, base 2: the sum of the two signals is the value.
        let (l, _) = run(&fan, mode, Precision::Double, 16000);
        let (x, _) = run(&ramp_input_patch(), mode, Precision::Double, 16000);
        for (i, (li, xi)) in l.iter().zip(&x).enumerate() {
            assert!(same(*li, pd_scalar(xi + 3.0, 2.0)), "{mode:?} sample {i}");
        }
    }
}

/// `-fprecision=single` follows the flag: `logf` (never the double `log`), the multiplier `1.f / logf(base)` in float;
/// the JIT equals the binary32 formulas bit for bit in both classes. The default build is unchanged by the flag's
/// existence (the scalar patch's IR differs only under the flag).
#[test]
fn precision_single_is_binary32() {
    for mode in PD_MODES {
        for text in [ramp_patch(" 2", ""), vector_patch(), msg_patch("", "3")] {
            let t = ir(&text, mode, Precision::Single, false);
            assert!(t.contains("call float @logf("), "{t}");
            assert!(!t.contains("@log("), "{t}");
            assert!(!t.contains("fpext") || !t.contains("@log"), "{t}");
            assert!(t.contains("float -1.000000e+03"), "{t}");
            let d = ir(&text, mode, Precision::Double, false);
            assert_ne!(t, d);
        }
        for x in XS {
            for base in BASES {
                let (l, _) = run(
                    &const_patch(x, &format!(" {base}")),
                    mode,
                    Precision::Single,
                    64,
                );
                let want = single_scalar(x.parse().unwrap(), base.parse().unwrap());
                assert!(
                    l.iter().all(|v| same(*v, want)),
                    "{mode:?} single log~ {base} x={x}: got {:?} want {want:?}",
                    &l[..2]
                );
            }
            for g in ["-3", "0", "1", "0.5", "2", "1e30"] {
                let (l, _) = run(&const_vec_patch(x, g), mode, Precision::Single, 64);
                let want = single_vector(x.parse().unwrap(), g.parse().unwrap());
                assert!(
                    l.iter().all(|v| same(*v, want)),
                    "{mode:?} single x={x} g={g}: got {:?} want {want:?}",
                    &l[..2]
                );
            }
        }
    }
}

/// `-fmath=host`: every `log` / `logf` call is the `pdlang_log` / `pdlang_logf` import (a run-time call), in both
/// precisions, and no libm `log` is left. A constant base's multiplier is a constant of the lowering, so the scalar
/// argument form keeps one import call per sample.
#[test]
fn math_host_imports_the_log_calls() {
    for mode in PD_MODES {
        for (text, n_log, n_logf) in [
            (ramp_patch(" 2", ""), 1, 0),
            (msg_patch("", "3"), 2, 0),
            (vector_patch(), 2, 1),
        ] {
            let t = ir(&text, mode, Precision::Double, true);
            assert_eq!(t.matches("call double @pdlang_log(").count(), n_log, "{t}");
            assert_eq!(t.matches("call float @pdlang_logf(").count(), n_logf, "{t}");
            assert!(!t.contains("@log(") && !t.contains("@logf("), "{t}");
            // Single precision: only the float import.
            let t = ir(&text, mode, Precision::Single, true);
            assert!(t.contains("call float @pdlang_logf("), "{t}");
            assert!(!t.contains("@pdlang_log(") && !t.contains("@logf("), "{t}");
        }
    }
}
