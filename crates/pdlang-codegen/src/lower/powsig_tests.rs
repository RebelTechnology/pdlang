//! Vanilla Pd 0.56-5's signal `pow~` in libpd / pdlang mode (`Signal::PdPow`, `kernels::pd_pow_tilde_f32`; `src/d_arithmetic.c`
//! `pow_tilde_perform` / `pow_tilde_perform_scalar`, read from libpd.a's `-ffast-math` `d_arithmetic.o`): a double `pow`
//! rounded once to float behind Pd's guard (`0 ^ negative` and a negative base to a non-integer exponent are 0, `(int) g`
//! is x86's `INT_MIN` outside the int range). hvcc mode keeps the unguarded `llvm.pow.f32`.
use crate::compile::{build, Abi, Precision, Request};
use inkwell::context::Context;
use pdlang_front::pdparse::CompatMode;
use std::hint::black_box;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn request(text: &str, mode: CompatMode, precision: Precision, math_host: bool) -> Request<'_> {
    Request {
        path: "ppowsig_test.pd",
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

/// The left `dac~` channel of `text` over `n` samples (48 kHz, `pdlang_process` per 64).
fn run(text: &str, mode: CompatMode, precision: Precision, n: usize) -> Vec<f32> {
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
    let mut l = Vec::new();
    unsafe { init.call(cp, 48000.0) };
    while l.len() < n {
        unsafe { proc_.call(cp, out.as_mut_ptr(), 64) };
        l.extend_from_slice(&out[..64]);
    }
    l.truncate(n);
    l
}

/// Bit-equal; a NaN equals any NaN. A `-0` expected value is the `+0` the `dac~` accumulation (`s + 0`) stores.
fn same(a: f32, b: f32) -> bool {
    let b = b + 0.0;
    a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())
}

/// `phasor~ 3 -> *~ 4 -> -~ 2 -> pow~ <arg> -> dac~`: a base ramp over [-2, 2); `extra` adds boxes (nodes 5..) and wires.
fn ramp_patch(arg: &str, extra: &str) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 phasor~ 3;\n#X obj 0 0 *~ 4;\n#X obj 0 0 -~ 2;\n#X obj 0 0 pow~{arg};\n\
         #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
         #X connect 3 0 4 1;\n{extra}"
    )
}

/// The ramp of [`ramp_patch`] without the `pow~`.
fn ramp_input_patch() -> String {
    "#N canvas 0 0 1 1 10;\n#X obj 0 0 phasor~ 3;\n#X obj 0 0 *~ 4;\n#X obj 0 0 -~ 2;\n#X obj 0 0 dac~;\n\
     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n"
        .to_string()
}

/// `sig~ x -> pow~ <arg> -> dac~ left`.
fn const_patch(x: &str, arg: &str) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ {x};\n#X obj 0 0 pow~{arg};\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n"
    )
}

/// `sig~ x -> pow~ <- sig~ g`, `pow~ -> dac~ left`: a signal exponent.
fn const_vec_patch(x: &str, g: &str) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ {x};\n#X obj 0 0 sig~ {g};\n#X obj 0 0 pow~;\n#X obj 0 0 dac~;\n\
         #X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n"
    )
}

/// `sig~ x -> pow~ <arg> <- (msg g) <- loadbang`, `pow~ -> dac~ left`: a message-driven exponent.
fn const_msg_patch(x: &str, arg: &str, g: &str) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ {x};\n#X obj 0 0 pow~{arg};\n#X obj 0 0 dac~;\n#X obj 0 0 loadbang;\n\
         #X msg 0 0 {g};\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 4 0 1 1;\n"
    )
}

/// Pd's `pow~` on one sample as libpd.a computes it (`pow` in double on the extensions, one rounding to float; the guard
/// in float with x86's `cvttss2si` for `(int) g`).
fn pd_pow(f: f32, g: f32) -> f32 {
    if guarded(f, g) {
        0.0
    } else {
        black_box(f64::from(f)).powf(black_box(f64::from(g))) as f32
    }
}

/// `-fprecision=single`: the same guard, `powf` on the floats.
fn single_pow(f: f32, g: f32) -> f32 {
    if guarded(f, g) {
        0.0
    } else {
        black_box(f).powf(black_box(g))
    }
}

/// The guard's verdict: the output is 0, not `pow(f, g)`. libpd.a's vector body takes the pow when
/// `(0 <= f && (0 <= g || f != 0)) || (f < 0 && g - (int) g == 0)`.
fn guarded(f: f32, g: f32) -> bool {
    let int_g = if (-2147483648.0..2147483648.0).contains(&g) {
        g as i32 as f32
    } else {
        -2147483648.0
    };
    let take = (f >= 0.0 && (g >= 0.0 || f != 0.0)) || (f < 0.0 && g - int_g == 0.0);
    !take
}

const XS: [&str; 9] = ["0", "-0", "0.5", "1", "2.5", "-0.5", "-1", "-2", "-3"];
const GS: [&str; 15] = [
    "0",
    "-1",
    "1",
    "2",
    "3",
    "-2",
    "0.5",
    "-1.5",
    "2.5",
    "1e10",
    "-1e10",
    "2147483648",
    "-2147483648",
    "4294967296",
    "1e-30",
];

/// The guard's cases by hand, so the formula above is not the only witness (values from Pd's rule and libpd.a's code).
#[test]
fn hand_pinned_cases() {
    let cases: [(&str, &str, f32); 14] = [
        ("0", "-1", 0.0),
        ("-0", "-1", 0.0),
        ("0", "0", 1.0),
        ("0", "2", 0.0),
        ("-2", "0.5", 0.0),
        ("-2", "-1.5", 0.0),
        ("-2", "3", -8.0),
        ("-2", "2", 4.0),
        ("-2", "-1", -0.5),
        ("2", "0.5", std::f32::consts::SQRT_2),
        // |g| >= 2^31 with a negative base: `(int) g` is INT_MIN, so only -2^31 itself is an integer to the guard.
        ("-1", "2147483648", 0.0),
        ("-1", "1e10", 0.0),
        ("-1", "-2147483648", 1.0),
        ("-1", "4294967296", 0.0),
    ];
    for mode in PD_MODES {
        for (x, g, want) in cases {
            let arg = run(
                &const_patch(x, &format!(" {g}")),
                mode,
                Precision::Double,
                64,
            );
            let vec = run(&const_vec_patch(x, g), mode, Precision::Double, 64);
            for (what, l) in [("pow~ arg", arg), ("sig~ exponent", vec)] {
                assert!(
                    l.iter().all(|v| same(*v, want)),
                    "{mode:?} {what}: {x} ^ {g}: got {:?} want {want}",
                    &l[..2]
                );
            }
        }
    }
}

/// libpd and pdlang mode lower the guard and a double `pow`; hvcc mode keeps the unguarded `llvm.pow.f32`.
#[test]
fn ir_by_mode() {
    let text = ramp_patch(" 2", "");
    for mode in PD_MODES {
        let t = ir(&text, mode, Precision::Double, false);
        assert_eq!(t.matches("call double @pow(").count(), 1, "{t}");
        assert!(!t.contains("llvm.pow"), "{t}");
        assert!(!t.contains("@powf"), "{t}");
        assert!(t.contains("fptrunc double %pow to float"), "{t}");
        // the guard: the vector body's comparisons and the int conversion
        assert!(t.contains("fcmp une float"), "{t}");
        assert!(t.contains("fptosi float"), "{t}");
        assert!(t.contains("select i1 %pdpw_take"), "{t}");
    }
    let t = ir(&text, CompatMode::Hvcc, Precision::Double, false);
    assert!(t.contains("llvm.pow.f32"), "{t}");
    assert!(!t.contains("pdpw_"), "{t}");
    assert!(!t.contains("call double @pow("), "{t}");
}

/// A ramp over [-2, 2) to every exponent shape: a creation argument, a signal on inlet 1, a message into inlet 1
/// (with and without an argument), the bare `pow~` (exponent 0): every sample is the formula, bit for bit.
#[test]
fn ramp_matches_the_formula_per_sample() {
    for mode in PD_MODES {
        let (x, _) = (run(&ramp_input_patch(), mode, Precision::Double, 16000), ());
        assert!(x.iter().any(|v| *v < 0.0) && x.iter().any(|v| *v > 0.0));
        for g in ["0", "2", "3", "-1", "0.5", "-1.5", "-2", "1e10"] {
            let gv: f32 = g.parse().unwrap();
            let by_arg = run(
                &ramp_patch(&format!(" {g}"), ""),
                mode,
                Precision::Double,
                16000,
            );
            let by_sig = run(
                &ramp_patch("", &format!("#X obj 0 0 sig~ {g};\n#X connect 5 0 3 1;\n")),
                mode,
                Precision::Double,
                16000,
            );
            let by_msg = run(
                &ramp_patch(
                    "",
                    &format!(
                        "#X obj 0 0 loadbang;\n#X msg 0 0 {g};\n#X connect 5 0 6 0;\n#X connect 6 0 3 1;\n"
                    ),
                ),
                mode,
                Precision::Double,
                16000,
            );
            for (what, l) in [("arg", &by_arg), ("sig~", &by_sig), ("msg", &by_msg)] {
                for (i, (xi, li)) in x.iter().zip(l).enumerate() {
                    assert!(
                        same(*li, pd_pow(*xi, gv)),
                        "{mode:?} {what} g={g} sample {i}: x={xi} got {li} want {}",
                        pd_pow(*xi, gv)
                    );
                }
            }
        }
        // the bare `pow~`: x ^ 0 = 1
        let bare = run(&ramp_patch("", ""), mode, Precision::Double, 4096);
        assert!(bare.iter().all(|v| *v == 1.0), "{mode:?} bare pow~");
    }
}

/// Constants over every guard branch: argument, signal exponent and message exponent give the formula's float.
#[test]
fn values_bit_exact() {
    for mode in PD_MODES {
        for x in XS {
            for g in GS {
                let xv: f32 = x.parse().unwrap();
                let gv: f32 = g.parse().unwrap();
                let want = pd_pow(xv, gv);
                for (what, text) in [
                    ("arg", const_patch(x, &format!(" {g}"))),
                    ("sig~", const_vec_patch(x, g)),
                    ("msg", const_msg_patch(x, "", g)),
                    ("msg+arg", const_msg_patch(x, " 7", g)),
                ] {
                    let l = run(&text, mode, Precision::Double, 64);
                    assert!(
                        l.iter().all(|v| same(*v, want)),
                        "{mode:?} {what}: {x} ^ {g}: got {:?} want {want:?}",
                        &l[..2]
                    );
                }
            }
        }
    }
}

/// An unconnected left inlet is a zero base, `pow~ 0.5`, and an argument that is not a number is 0.
#[test]
fn unconnected_base_and_argument_forms() {
    for mode in PD_MODES {
        // 0 ^ -1: the guard gives 0 (a bare libm `pow` would give inf)
        let t = "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ -1;\n#X obj 0 0 pow~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 1;\n\
                 #X connect 1 0 2 0;\n";
        let l = run(t, mode, Precision::Double, 64);
        assert!(
            l.iter().all(|v| *v == 0.0),
            "{mode:?} 0 ^ sig -1: {:?}",
            &l[..2]
        );
        for arg in [" foo", " 0 5"] {
            let l = run(&const_patch("7", arg), mode, Precision::Double, 64);
            assert!(l.iter().all(|v| *v == 1.0), "{mode:?} pow~{arg}");
        }
        let l = run(&const_patch("7", " 3 5"), mode, Precision::Double, 64);
        assert!(l.iter().all(|v| *v == 343.0), "{mode:?} pow~ 3 5");
    }
}

/// `-fprecision=single`: `powf` on the floats (never the double `pow`), the same guard; the JIT equals the formula bit
/// for bit. The default build's IR differs.
#[test]
fn precision_single_is_binary32() {
    for mode in PD_MODES {
        let text = ramp_patch(" 2", "");
        let t = ir(&text, mode, Precision::Single, false);
        assert!(t.contains("call float @powf("), "{t}");
        assert!(!t.contains("@pow("), "{t}");
        assert!(t.contains("select i1 %pdpw_take"), "{t}");
        assert_ne!(t, ir(&text, mode, Precision::Double, false));
        for x in XS {
            for g in GS {
                let xv: f32 = x.parse().unwrap();
                let gv: f32 = g.parse().unwrap();
                let want = single_pow(xv, gv);
                for text in [const_patch(x, &format!(" {g}")), const_vec_patch(x, g)] {
                    let l = run(&text, mode, Precision::Single, 64);
                    assert!(
                        l.iter().all(|v| same(*v, want)),
                        "{mode:?} single {x} ^ {g}: got {:?} want {want:?}",
                        &l[..2]
                    );
                }
            }
        }
    }
}

/// `-fmath=host`: the `pow` / `powf` call is the `pdlang_pow` / `pdlang_powf` import, in both precisions, and no libm
/// `pow` is left.
#[test]
fn math_host_imports_the_pow_call() {
    for mode in PD_MODES {
        let text = ramp_patch(" 2", "");
        let t = ir(&text, mode, Precision::Double, true);
        assert_eq!(t.matches("call double @pdlang_pow(").count(), 1, "{t}");
        assert!(!t.contains("@pow(") && !t.contains("@powf("), "{t}");
        let t = ir(&text, mode, Precision::Single, true);
        assert_eq!(t.matches("call float @pdlang_powf(").count(), 1, "{t}");
        assert!(!t.contains("@pow(") && !t.contains("@powf("), "{t}");
    }
}
