//! `-fprecision=single`: the signal `mtof~`, `ftom~`, `dbtopow~`, `dbtorms~`, `powtodb~` and `rmstodb~` of the pd
//! modes are Pd 0.56-5's d_math.c formulas in binary32 (`pd_acoustic_single_f32`): the JIT of the ctx module that
//! `compile::build` makes with `Precision::Single` equals the formula written out here in Rust's f32 (glibc's
//! `expf` / `logf`) bit for bit, at every branch edge and on a dense ramp, in both pd modes. The IR holds one
//! `nobuiltin` float `expf` / `logf` call per object and none of the double kernel's conversions; with `-fmath=host` that call is
//! `pdlang_expf` / `pdlang_logf`. The default build's kernel is `pdsigmtof_tests.rs`'s (unchanged);
//! hvcc mode's IR is the same with the flag and without.
use super::*;
use crate::compile::{build, lowering_precision, with_lowering_precision, Abi, Precision, Request};
use inkwell::context::Context;
use pdlang_front::pdparse::CompatMode;

const MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const OBJS: [&str; 6] = [
    "mtof~", "ftom~", "dbtopow~", "dbtorms~", "powtodb~", "rmstodb~",
];
/// Pd's `LOGTEN` literal (d_math.c).
#[allow(clippy::approx_constant)]
const LOGTEN: f64 = 2.302585092994046;

/// Pd 0.56-5 d_math.c in binary32 (`tests/tools/inexact/kernel_err.c`'s `single` case): float constants (a
/// constant expression of doubles rounded once, as `(float)(LOGTEN * 0.05)`), `expf` / `logf`, float
/// arithmetic in Pd's order; the compares and clamps are the double kernel's.
#[allow(clippy::excessive_precision)]
fn pd_single(obj: &str, f: f32) -> f32 {
    let clamp = |m: f32| if f < m { f } else { m };
    match obj {
        "mtof~" => {
            if f <= -1500.0 {
                0.0
            } else {
                8.17579891564f32 * (0.0577622650f32 * clamp(1499.0)).exp()
            }
        }
        "ftom~" => {
            if f > 0.0 {
                17.3123405046f32 * (0.12231220585f32 * f).ln()
            } else {
                -1500.0
            }
        }
        "dbtopow~" | "dbtorms~" => {
            if f <= 0.0 {
                0.0
            } else {
                let (m, k) = if obj == "dbtopow~" {
                    (870.0, (LOGTEN * 0.1) as f32)
                } else {
                    (485.0, (LOGTEN * 0.05) as f32)
                };
                (k * (clamp(m) - 100.0)).exp()
            }
        }
        _ => {
            if f <= 0.0 {
                0.0
            } else {
                let k = (if obj == "powtodb~" { 10.0 } else { 20.0 } / LOGTEN) as f32;
                let g = 100.0 + k * f.ln();
                if g > 0.0 {
                    g
                } else {
                    0.0
                }
            }
        }
    }
}

/// The ctx module `compile::build` makes of `text` in `mode` at `precision`, `-fmath=host` or not.
fn module<'c>(
    ctx: &'c Context,
    text: &str,
    mode: CompatMode,
    precision: Precision,
    math_host: bool,
) -> inkwell::module::Module<'c> {
    let req = Request {
        path: "pprecision_test.pd",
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
    };
    build(ctx, &req, |_, _| -> Result<(), ()> { Ok(()) })
        .unwrap_or_else(|_| panic!("builds in {mode:?} {precision:?}"))
        .0
}

fn ir(text: &str, mode: CompatMode, precision: Precision, math_host: bool) -> String {
    let ctx = Context::create();
    let m = module(&ctx, text, mode, precision, math_host);
    m.print_to_string().to_string()
}

/// Both dac~ channels of `text` in `mode` at `precision` over `n` samples (48 kHz, `pdlang_process` per 64).
fn run(text: &str, mode: CompatMode, precision: Precision, n: usize) -> (Vec<f32>, Vec<f32>) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = module(&ctx, text, mode, precision, false);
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

fn same(a: f32, b: f32) -> bool {
    a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())
}

/// `[sig~ a]` -> obj -> dac~ left, `[sig~ b]` -> obj -> dac~ right.
fn const_patch(obj: &str, a: &str, b: &str) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ {a};\n#X obj 0 0 sig~ {b};\n#X obj 0 0 {obj};\n\
         #X obj 0 0 {obj};\n#X obj 0 0 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 3 0;\n\
         #X connect 2 0 4 0;\n#X connect 3 0 4 1;\n"
    )
}

/// `osc~ 3 -> *~ 100 -> obj -> dac~`.
fn osc_patch(obj: &str) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 3;\n#X obj 0 0 *~ 100;\n#X obj 0 0 {obj};\n#X obj 0 0 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n"
    )
}

/// Every branch edge of the six routines (the clamps -1500 / 1499 / 485 / 870, zero, tiny, huge).
const VALUES: [&str; 32] = [
    "-3000", "-1500", "-1499.99", "-1000", "-100.5", "-1", "-0.001", "0", "1e-30", "1e-07",
    "0.001", "0.5", "1", "10.25", "33.3", "60.25", "69", "69.5", "100", "127.99", "440", "484",
    "485", "486", "869.5", "870", "871", "1498.5", "1499", "1500", "22050", "1e+30",
];

/// The float constants are C's: a literal constant rounds as its decimal text does (`.0577622650f`), a
/// constant expression as its double does (`(float)(LOGTEN * 0.05)`).
#[allow(clippy::excessive_precision)]
#[test]
fn single_constants_are_c_float_constants() {
    use pdlang_control::control::pd_acoustic_k as K;
    for (lit, bits) in [
        (0.0577622650f32, K::MTOF_A),
        (8.17579891564f32, K::MTOF_B),
        (0.12231220585f32, K::FTOM_A),
        (17.3123405046f32, K::FTOM_B),
        (100.0f32, K::HUNDRED),
    ] {
        assert_eq!(pd_acoustic_k_f32(bits).to_bits(), lit.to_bits(), "{lit}");
    }
    for (v, bits) in [
        (10.0 / LOGTEN, K::POWTODB_K),
        (20.0 / LOGTEN, K::RMSTODB_K),
        (LOGTEN * 0.1, K::DBTOPOW_K),
        (LOGTEN * 0.05, K::DBTORMS_K),
    ] {
        assert_eq!(
            pd_acoustic_k_f32(bits).to_bits(),
            (v as f32).to_bits(),
            "{v}"
        );
    }
}

/// Constant inputs, each object, both pd modes: the JIT of the single build equals Pd's binary32 formula bit for bit.
#[test]
fn single_constants_bit_exact() {
    for mode in MODES {
        for obj in OBJS {
            for pair in VALUES.chunks(2) {
                let (l, r) = run(
                    &const_patch(obj, pair[0], pair[1]),
                    mode,
                    Precision::Single,
                    64,
                );
                for (ch, s) in [(&l, pair[0]), (&r, pair[1])] {
                    let x: f32 = s.parse().unwrap();
                    let want = pd_single(obj, x);
                    assert!(
                        ch.iter().all(|v| same(*v, want)),
                        "{mode:?} {obj} x={s}: got {:?} want {want:?}",
                        &ch[..2]
                    );
                }
            }
        }
    }
}

/// A dense ramp over each object's whole range (both sides of every clamp): dac~ left carries the input, right
/// the object's output of the same sample; right equals the binary32 formula of left. Some samples differ from
/// the default build's (the flag changes the output) and none by more than the object's `single:` bound.
#[test]
fn single_ramp_bit_exact() {
    // (object, scale, offset, lower edge, upper clamp): input = phasor~ * scale - offset.
    let ranges = [
        ("mtof~", "4000", "2000", -1500.0f32, 1499.0f32),
        ("ftom~", "30000", "100", 0.0, 0.0),
        ("dbtopow~", "1100", "100", 0.0, 870.0),
        ("dbtorms~", "700", "100", 0.0, 485.0),
        ("powtodb~", "5", "1", 0.0, 0.0),
        ("rmstodb~", "3", "0.5", 0.0, 0.0),
    ];
    for mode in MODES {
        for (obj, k, c, lo, hi) in ranges {
            let text = format!(
                "#N canvas 0 0 1 1 10;\n#X obj 0 0 phasor~ 11.7;\n#X obj 0 0 *~ {k};\n#X obj 0 0 -~ {c};\n\
                 #X obj 0 0 {obj};\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                 #X connect 2 0 3 0;\n#X connect 2 0 4 0;\n#X connect 3 0 4 1;\n"
            );
            let n = 48000 / 11;
            let (l, r) = run(&text, mode, Precision::Single, n);
            let bad = l
                .iter()
                .zip(&r)
                .filter(|(x, y)| !same(**y, pd_single(obj, **x)))
                .count();
            assert_eq!(
                bad,
                0,
                "{mode:?} {obj}: {bad} of {} samples differ",
                l.len()
            );
            assert!(
                l.iter().any(|x| *x <= lo) && l.iter().any(|x| *x > hi),
                "{mode:?} {obj}: ramp misses a branch"
            );
            let (dl, dr) = run(&text, mode, Precision::Double, n);
            assert!(
                dl.iter().zip(&l).all(|(a, b)| same(*a, *b)),
                "{mode:?} {obj}: input moved"
            );
            let moved = dr.iter().zip(&r).filter(|(a, b)| !same(**a, **b)).count();
            assert!(
                moved > 0,
                "{mode:?} {obj}: the single build equals the double one"
            );
            // Over the object's domain of docs/DESIGN-inexact.md section 3 (MIDI 0..127, 8.18 Hz..12.5 kHz,
            // 0..120 dB, 1e-5..10 rms; power as rms squared): the exp forms within a relative 1e-6, the log
            // forms (an absolute unit: MIDI or dB) within 3e-5 (1.4e-3 cents is 1.4e-5 MIDI; rmstodb~
            // 1.2e-5 dB). Far outside it (mtof~ of -1499) the argument's own float rounding is a larger
            // relative error, which no limit covers.
            let (dlo, dhi) = match obj {
                "mtof~" => (0.0, 127.0),
                "ftom~" => (8.18, 12500.0),
                "dbtopow~" | "dbtorms~" => (0.0, 120.0),
                "powtodb~" => (1e-10, 100.0),
                _ => (1e-5, 10.0),
            };
            for ((a, b), x) in dr.iter().zip(&r).zip(&l) {
                if (dlo..=dhi).contains(x) && *a != 0.0 {
                    let e = ((*a as f64) - (*b as f64)).abs();
                    let bound = match obj {
                        "mtof~" | "dbtopow~" | "dbtorms~" => 1e-6 * (*a as f64).abs(),
                        _ => 3e-5,
                    };
                    assert!(e <= bound, "{mode:?} {obj}: double {a} single {b}");
                }
            }
        }
    }
}

/// The IR per object and pd mode: one `nobuiltin` call to the float `expf` / `logf`, no double maths call, one
/// `fpext` and one `fptrunc` fewer than the double kernel's, no fast-math flag; with `-fmath=host` the call is `pdlang_expf` /
/// `pdlang_logf` and no `pdlang_exp` / `pdlang_log` is declared. hvcc mode: the same IR with the flag and
/// without.
#[test]
fn single_ir_shape() {
    for obj in OBJS {
        let text = osc_patch(obj);
        let f = if matches!(obj, "mtof~" | "dbtopow~" | "dbtorms~") {
            "exp"
        } else {
            "log"
        };
        for mode in MODES {
            let s = ir(&text, mode, Precision::Single, false);
            let calls: Vec<&str> = s
                .lines()
                .filter(|l| l.contains(&format!("= call float @{f}f(float ")))
                .collect();
            assert_eq!(calls.len(), 1, "{mode:?} {obj}\n{s}");
            let attr = calls[0].rsplit(' ').next().unwrap();
            assert!(
                s.contains(&format!("attributes {attr} = {{ nobuiltin }}")),
                "{mode:?} {obj}\n{s}"
            );
            // The kernel's one `fpext` and one `fptrunc` are gone (osc~'s own conversions stay).
            let count = |t: &str, p: &str| t.matches(p).count();
            let dbl = ir(&text, mode, Precision::Double, false);
            assert!(!s.contains(&format!("@{f}(double")), "{mode:?} {obj}\n{s}");
            for p in [" fpext ", " fptrunc "] {
                assert_eq!(count(&s, p) + 1, count(&dbl, p), "{mode:?} {obj} {p}\n{s}");
            }
            assert!(
                !s.lines().any(|l| l.contains(" fast ")
                    || l.contains(" afn ")
                    || l.contains(" contract ")),
                "{mode:?} {obj}\n{s}"
            );
            let h = ir(&text, mode, Precision::Single, true);
            assert!(
                h.contains(&format!("call float @pdlang_{f}f(float ")),
                "{mode:?} {obj}\n{h}"
            );
            assert!(
                !h.contains(&format!("@pdlang_{f}(")) && !h.contains(&format!("@{f}f(")),
                "{mode:?} {obj}\n{h}"
            );
            let d = ir(&text, mode, Precision::Double, true);
            assert!(
                d.contains(&format!("call double @pdlang_{f}(double ")),
                "{mode:?} {obj}\n{d}"
            );
        }
        for host in [false, true] {
            let mode = CompatMode::Hvcc;
            assert_eq!(
                ir(&text, mode, Precision::Single, host),
                ir(&text, mode, Precision::Double, host),
                "{mode:?} {obj} host={host}"
            );
        }
    }
}

/// The lowering's precision is `Double` outside `compile::build`'s lowering call and the scope restores it
/// (after a panic too).
#[test]
fn lowering_precision_is_scoped() {
    assert_eq!(lowering_precision(), Precision::Double);
    let inner = with_lowering_precision(Precision::Single, || {
        let nested = with_lowering_precision(Precision::Double, lowering_precision);
        (lowering_precision(), nested)
    });
    assert_eq!(inner, (Precision::Single, Precision::Double));
    assert_eq!(lowering_precision(), Precision::Double);
    let r = std::panic::catch_unwind(|| {
        with_lowering_precision(Precision::Single, || panic!("inside"));
    });
    assert!(r.is_err());
    assert_eq!(lowering_precision(), Precision::Double);
    // After a single build, the next default build is double.
    let ctx = Context::create();
    let _ = module(
        &ctx,
        &osc_patch("mtof~"),
        CompatMode::Libpd,
        Precision::Single,
        false,
    );
    assert_eq!(lowering_precision(), Precision::Double);
    let s = ir(
        &osc_patch("mtof~"),
        CompatMode::Libpd,
        Precision::Double,
        false,
    );
    assert!(s.contains("call double @exp(double "), "{s}");
}
