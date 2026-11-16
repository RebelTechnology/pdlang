//! Cycle 129 (w3-pdsigmtof, D2): signal `mtof~`, `ftom~`, `dbtopow~`, `dbtorms~`, `powtodb~` and `rmstodb~` under
//! -fcompat=libpd / pdlang are Pd 0.56-5's d_math.c perform routines as libpd.a's `d_math.o` computes them
//! (35ea9b65:harness/evidence/pdsigmtof-cycle129/RESULTS.md section 1), bit for bit: Pd's formula written out in Rust here
//! (the double constants are Pd's decimal literals) against the JIT of the ctx module, both pd modes, constant
//! inputs at every branch edge and a dense ramp. hvcc mode keeps hvcc's `libs/pd` bodies (IR shape below; values in
//! `tests.rs` `mtof_family_jit_bit_exact` / `log2_family_jit_bit_exact`).
use super::*;

const MODES: [pdparse::CompatMode; 2] = [pdparse::CompatMode::Libpd, pdparse::CompatMode::Pdlang];
const OBJS: [&str; 6] = [
    "mtof~", "ftom~", "dbtopow~", "dbtorms~", "powtodb~", "rmstodb~",
];
/// Pd's `LOGTEN` literal (d_math.c), written out as Pd spells it.
#[allow(clippy::approx_constant)]
const LOGTEN: f64 = 2.302585092994046;

/// Pd 0.56-5 d_math.c, as libpd.a (gcc -O3 -ffast-math) evaluates it: float compares / clamps (`comiss`,
/// `minss`, `maxss`), double arithmetic with libm `exp` / `log`, one rounding to float.
#[allow(clippy::excessive_precision)]
fn pd(obj: &str, f: f32) -> f32 {
    let clamp = |m: f32| if f < m { f } else { m };
    match obj {
        // mtof_tilde_perform: f <= -1500 ? 0 : 8.17579891564 * exp(.0577622650 * min(f, 1499)).
        "mtof~" => {
            if f <= -1500.0 {
                0.0
            } else {
                ((0.0577622650 * clamp(1499.0) as f64).exp() * 8.17579891564) as f32
            }
        }
        // ftom_tilde_perform: f > 0 ? 17.3123405046 * log(.12231220585 * f) : -1500.
        "ftom~" => {
            if f > 0.0 {
                ((0.12231220585 * f as f64).ln() * 17.3123405046) as f32
            } else {
                -1500.0
            }
        }
        // dbtopow_tilde_perform / dbtorms_tilde_perform: f <= 0 ? 0 : exp((LOGTEN * k) * (min(f, M) - 100.)).
        "dbtopow~" | "dbtorms~" => {
            if f <= 0.0 {
                0.0
            } else {
                let (m, k) = if obj == "dbtopow~" {
                    (870.0, LOGTEN * 0.1)
                } else {
                    (485.0, LOGTEN * 0.05)
                };
                ((clamp(m) as f64 - 100.0) * k).exp() as f32
            }
        }
        // powtodb_tilde_perform / rmstodb_tilde_perform: f <= 0 ? 0 : g = 100 + k/LOGTEN * log(f), g < 0 ? 0 : g.
        _ => {
            if f <= 0.0 {
                0.0
            } else {
                let k = if obj == "powtodb~" { 10.0 } else { 20.0 } / LOGTEN;
                let g = ((f as f64).ln() * k + 100.0) as f32;
                if g > 0.0 {
                    g
                } else {
                    0.0
                }
            }
        }
    }
}

/// Both dac~ channels of `text` in `mode` over `n` samples (48 kHz, `pdlang_process` per 64 samples).
fn run(text: &str, mode: pdparse::CompatMode, n: usize) -> (Vec<f32>, Vec<f32>) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let mut patch = pdparse::parse_patch(text).expect("parses");
    patch.compat = mode;
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch, None).expect("lowers");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    type ProcFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.unwrap();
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

/// The LLVM IR of `text` in `mode` (ctx module).
fn ir(text: &str, mode: pdparse::CompatMode) -> String {
    let ctx = Context::create();
    let mut patch = pdparse::parse_patch(text).expect("parses");
    patch.compat = mode;
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch, None).expect("lowers");
    m.verify().expect("verifies");
    m.print_to_string().to_string()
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

/// Every branch edge of the six routines (the clamps -1500 / 1499 / 485 / 870, zero, tiny, huge, +inf).
const VALUES: [&str; 32] = [
    "-3000", "-1500", "-1499.99", "-1000", "-100.5", "-1", "-0.001", "0", "1e-30", "1e-07",
    "0.001", "0.5", "1", "10.25", "33.3", "60.25", "69", "69.5", "100", "127.99", "440", "484",
    "485", "486", "869.5", "870", "871", "1498.5", "1499", "1500", "22050", "1e+30",
];

/// DoD 2: constant inputs, each object, both pd modes: the JIT equals Pd's formula bit for bit.
#[test]
fn pd_sig_acoustics_constants_bit_exact() {
    for mode in MODES {
        for obj in OBJS {
            for pair in VALUES.chunks(2) {
                let (l, r) = run(&const_patch(obj, pair[0], pair[1]), mode, 64);
                for (ch, s) in [(&l, pair[0]), (&r, pair[1])] {
                    let x: f32 = s.parse().unwrap();
                    let want = pd(obj, x);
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

/// DoD 2: a dense ramp (phasor~ scaled over each object's whole range, both sides of every clamp): dac~ left
/// carries the input, right the object's output of the SAME sample; right equals Pd's formula of left.
#[test]
fn pd_sig_acoustics_ramp_bit_exact() {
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
            let (l, r) = run(&text, mode, 48000 / 11);
            let mut bad = 0;
            for (x, y) in l.iter().zip(&r) {
                if !same(*y, pd(obj, *x)) {
                    bad += 1;
                }
            }
            assert_eq!(
                bad,
                0,
                "{mode:?} {obj}: {bad} of {} samples differ",
                l.len()
            );
            // The ramp spans the routine's branches: below its lower edge and above its clamp.
            assert!(
                l.iter().any(|x| *x <= lo) && l.iter().any(|x| *x > hi),
                "{mode:?} {obj}: ramp misses a branch"
            );
        }
    }
}

/// DoD 2 / 3: the IR shape per mode. libpd / pdlang: ONE `nobuiltin` call to the double libm `exp` / `log`,
/// one `fptrunc`, no f32 exp / logf, no fma. hvcc: hvcc's body (`llvm.exp.f32` / `logf`), no double call.
#[test]
fn pd_sig_acoustics_ir_shape() {
    for obj in OBJS {
        let text = format!(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 3;\n#X obj 0 0 *~ 100;\n#X obj 0 0 {obj};\n#X obj 0 0 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n"
        );
        let f = if matches!(obj, "mtof~" | "dbtopow~" | "dbtorms~") {
            "exp"
        } else {
            "log"
        };
        for mode in MODES {
            let s = ir(&text, mode);
            let calls: Vec<&str> = s
                .lines()
                .filter(|l| l.contains(&format!("= call double @{f}(double ")))
                .collect();
            assert_eq!(calls.len(), 1, "{mode:?} {obj}\n{s}");
            let attr = calls[0].rsplit(' ').next().unwrap();
            assert!(
                s.contains(&format!("attributes {attr} = {{ nobuiltin }}")),
                "{mode:?} {obj}\n{s}"
            );
            assert!(
                !s.contains("@llvm.exp.f32") && !s.contains("@logf("),
                "{mode:?} {obj}\n{s}"
            );
            assert!(s.contains("fptrunc double"), "{mode:?} {obj}\n{s}");
            assert!(
                !s.lines().any(|l| l.contains(" fast ")
                    || l.contains(" afn ")
                    || l.contains(" contract ")),
                "{mode:?} {obj}\n{s}"
            );
        }
        let s = ir(&text, pdparse::CompatMode::Hvcc);
        assert!(
            !s.contains("call double @exp(") && !s.contains("call double @log("),
            "hvcc {obj}\n{s}"
        );
        assert!(
            s.contains("@llvm.exp.f32") || s.contains("@logf("),
            "hvcc {obj}\n{s}"
        );
    }
}

/// x1_combo's signal path (sigbr-cycle38): `osc~ 1.7 -> *~ 24.5 -> +~ 60.25 -> mtof~` in both pd modes: dac~ left
/// the mtof~ input, right its output, right equals Pd's formula of left on every sample.
#[test]
fn x1_combo_mtof_path_bit_exact() {
    let text =
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 1.7;\n#X obj 0 0 *~ 24.5;\n#X obj 0 0 +~ 60.25;\n\
                #X obj 0 0 mtof~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                #X connect 2 0 3 0;\n#X connect 2 0 4 0;\n#X connect 3 0 4 1;\n";
    for mode in MODES {
        let (l, r) = run(text, mode, 64 * 200);
        assert!(l.iter().zip(&r).all(|(x, y)| same(*y, pd("mtof~", *x))));
    }
}

/// The double constants written above are d_math.o's bit patterns (consts.py; the same as x_acoustics.o's).
#[allow(clippy::excessive_precision)]
#[test]
fn pd_sig_acoustics_constants_are_d_math_literals() {
    use pdlang_control::control::pd_acoustic_k as K;
    for (lit, bits) in [
        (0.0577622650, K::MTOF_A),
        (8.17579891564, K::MTOF_B),
        (0.12231220585, K::FTOM_A),
        (17.3123405046, K::FTOM_B),
        (10.0 / LOGTEN, K::POWTODB_K),
        (20.0 / LOGTEN, K::RMSTODB_K),
        (100.0, K::HUNDRED),
        (LOGTEN * 0.1, K::DBTOPOW_K),
        (LOGTEN * 0.05, K::DBTORMS_K),
    ] {
        assert_eq!(f64::to_bits(lit), bits, "{lit}");
    }
}
