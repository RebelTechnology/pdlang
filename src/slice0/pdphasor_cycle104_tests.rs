//! Cycle 104 (w1-compat, B105 step 1, docs/DESIGN-compat.md): the `-fcompat=pd|hvcc` value and
//! `phasor~`'s Pd 0.56 step and output rounding in pd mode, against a reference that follows
//! Pd's `d_osc.c` `phasor_perform` (a double phase offset by 3*2^19, `dphase += in * conv` with a
//! float32 product, `out = tf.tf_d - UNITBIT32` stored to a float).

use super::*;
use crate::pdparse::CompatMode;
use inkwell::context::Context;

/// `phasor~ <args> -> dac~` (both inlets).
fn phasor_pd(args: &str) -> String {
    format!(
        "#N canvas 0 0 300 200 10;\n\
         #X obj 23 21 phasor~{};\n\
         #X obj 23 81 dac~;\n\
         #X connect 0 0 1 0;\n\
         #X connect 0 0 1 1;\n",
        args
    )
}

/// `sig~ <f> -> phasor~ -> dac~`: the signal-rate frequency inlet.
fn sig_phasor_pd(f: &str) -> String {
    format!(
        "#N canvas 0 0 300 200 10;\n\
         #X obj 23 21 sig~ {};\n\
         #X obj 23 51 phasor~;\n\
         #X obj 23 81 dac~;\n\
         #X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n\
         #X connect 1 0 2 1;\n",
        f
    )
}

/// `loadbang -> [<f>( -> phasor~ -> dac~`: a message-driven frequency (the static schedule).
fn msg_phasor_pd(f: &str) -> String {
    format!(
        "#N canvas 0 0 300 200 10;\n\
         #X obj 23 11 loadbang;\n\
         #X msg 23 31 {};\n\
         #X obj 23 51 phasor~;\n\
         #X obj 23 81 dac~;\n\
         #X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n\
         #X connect 2 0 3 0;\n\
         #X connect 2 0 3 1;\n",
        f
    )
}

/// JIT `pdlang_render` in `compat` mode at `sr`: `nblk` blocks of 64 frames (block-major L, R).
fn jit(text: &str, compat: CompatMode, sr: f64, nblk: usize) -> Vec<f32> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let mut patch = pdparse::parse_patch(text).expect("parses");
    patch.compat = compat;
    let m = build_module_from_graph_opts(&ctx, "pdlang_graph", &patch, None, DEFAULT_MAX_SR)
        .expect("builds");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit engine");
    type RenderFn = unsafe extern "C" fn(*mut f32, f64, i32, i32);
    let f = unsafe { ee.get_function::<RenderFn>("pdlang_render") }.expect("pdlang_render");
    let mut out = vec![f32::NAN; 2 * 64 * nblk];
    unsafe { f.call(out.as_mut_ptr(), sr, 64, nblk as i32) };
    out
}

/// The left channel of a [`jit`] result.
fn left(out: &[f32]) -> Vec<f32> {
    out.chunks(128).flat_map(|b| b[..64].to_vec()).collect()
}

/// Pd 0.56's `phasor_perform` for a constant input `f` (float) at `sr`, `n` samples, in double
/// arithmetic as `d_osc.c:87-116` does it: `conv = (float)(1./sr)`; per sample the output is
/// the wrapped phase (`tf.tf_d - UNITBIT32`, a double stored to a float), then `dphase +=
/// (float)(f * conv)` in double. The wrap (setting the high word to UNITBIT32's) keeps the low 32
/// mantissa bits, i.e. the fraction on the 2^-32 grid; the sum's rounding happens at the same
/// 2^-32 ULP before and after the wrap, so wrapping every sample is exact.
fn pd_phasor_ref(f: f32, sr: f64, n: usize) -> Vec<f32> {
    const UNITBIT32: f64 = 1572864.0;
    let conv = (1.0 / sr) as f32;
    let s = f * conv;
    let mut dphase = UNITBIT32;
    (0..n)
        .map(|_| {
            let frac = f64::from_bits(
                (UNITBIT32.to_bits() & !0xFFFF_FFFF) | (dphase.to_bits() & 0xFFFF_FFFF),
            );
            let out = (frac - UNITBIT32) as f32;
            dphase = frac + s as f64;
            out
        })
        .collect()
}

/// hvcc's `__hv_phasor_k_f` (the same formula as `tests.rs::hvcc_phasor_ref`), at `sr`.
fn hvcc_phasor_ref(freq: f32, sr: f64, n: usize) -> Vec<f32> {
    let inc = (freq as f64 * (4294967296.0 / sr)) as i32;
    let mut phase: u32 = 0;
    (0..n)
        .map(|_| {
            let out = f32::from_bits((phase >> 9) | 0x3F80_0000) - 1.0;
            phase = phase.wrapping_add(inc as u32);
            out
        })
        .collect()
}

fn assert_bits(got: &[f32], want: &[f32], what: &str) {
    assert_eq!(got.len(), want.len(), "{}", what);
    for i in 0..got.len() {
        assert_eq!(
            got[i].to_bits(),
            want[i].to_bits(),
            "{} sample {}: got {} want {}",
            what,
            i,
            got[i],
            want[i]
        );
    }
}

/// The frequencies of the DoD (300 / 2000 @48k, 160 @44.1k, 0.5 Hz) plus two below 2^-9 * sr
/// below 2^-9 * sr (50 @48k, 60 @44.1k, no tie) and four where Pd's step is an exact tie.
const CASES: &[(f32, f64)] = &[
    (300.0, 48000.0),
    (2000.0, 48000.0),
    (160.0, 44100.0),
    (0.5, 48000.0),
    (0.5, 44100.0),
    (50.0, 48000.0),
    (60.0, 44100.0),
    (1000.0, 48000.0),
    (-300.0, 48000.0),
    // Ties: `(float)(f * conv) * 2^32` ends in exactly .5 (checked in the cycle-104 evidence).
    (24.0, 48000.0),
    (49.0, 48000.0),
    (41.0, 44100.0),
    (-49.0, 48000.0),
];

#[test]
fn compat_value_parses() {
    assert_eq!(CompatMode::parse("pd"), Some(CompatMode::Pd));
    assert_eq!(CompatMode::parse("hvcc"), Some(CompatMode::Hvcc));
    assert_eq!(CompatMode::parse("Pd"), None);
    assert_eq!(CompatMode::parse(""), None);
    assert_eq!(CompatMode::default(), CompatMode::Hvcc);
    assert_eq!(Patch::default().compat, CompatMode::Hvcc);
}

/// pd mode, constant frequency: sample for sample Pd's formula (16 blocks).
#[test]
fn pd_mode_constant_phasor_equals_pd() {
    for &(f, sr) in CASES {
        let args = format!(" {}", f);
        let got = left(&jit(&phasor_pd(&args), CompatMode::Pd, sr, 16));
        assert_bits(
            &got,
            &pd_phasor_ref(f, sr, 64 * 16),
            &format!("phasor~ {} @{}", f, sr),
        );
    }
}

/// pd mode, signal-rate frequency (`sig~ f -> phasor~`): the same.
#[test]
fn pd_mode_signal_phasor_equals_pd() {
    for &(f, sr) in CASES {
        let got = left(&jit(&sig_phasor_pd(&f.to_string()), CompatMode::Pd, sr, 16));
        assert_bits(
            &got,
            &pd_phasor_ref(f, sr, 64 * 16),
            &format!("sig~ {} -> phasor~ @{}", f, sr),
        );
    }
}

/// pd mode, a loadbang message sets the frequency before the first sample: the same.
#[test]
fn pd_mode_message_phasor_equals_pd() {
    for &(f, sr) in CASES {
        let got = left(&jit(&msg_phasor_pd(&f.to_string()), CompatMode::Pd, sr, 16));
        assert_bits(
            &got,
            &pd_phasor_ref(f, sr, 64 * 16),
            &format!("[{}( -> phasor~ @{}", f, sr),
        );
    }
}

/// hvcc mode (and the default) is still hvcc's formula, and differs from pd mode where the
/// research says the step differs (300 Hz @48k: 26843545 vs 26843546 units).
#[test]
fn hvcc_mode_is_unchanged() {
    for &(f, sr) in CASES {
        let args = format!(" {}", f);
        let want = hvcc_phasor_ref(f, sr, 64 * 4);
        let got = left(&jit(&phasor_pd(&args), CompatMode::Hvcc, sr, 4));
        assert_bits(&got, &want, &format!("hvcc phasor~ {} @{}", f, sr));
    }
    let pd = left(&jit(&phasor_pd(" 300"), CompatMode::Pd, 48000.0, 4));
    let hv = left(&jit(&phasor_pd(" 300"), CompatMode::Hvcc, 48000.0, 4));
    assert_ne!(pd, hv);
}

/// hvcc mode emits byte-identical IR to a patch that never set the field; pd mode does not.
#[test]
fn hvcc_mode_ir_is_the_default_ir() {
    for text in [
        phasor_pd(" 440"),
        sig_phasor_pd("440"),
        msg_phasor_pd("440"),
    ] {
        let ctx = Context::create();
        let p0 = pdparse::parse_patch(&text).unwrap();
        let mut p1 = p0.clone();
        p1.compat = CompatMode::Hvcc;
        let mut p2 = p0.clone();
        p2.compat = CompatMode::Pd;
        let ir = |p: &Patch| {
            build_ctx_module_from_graph_opts(&ctx, "pdlang_graph", p, None, DEFAULT_MAX_SR)
                .unwrap()
                .print_to_string()
                .to_string()
        };
        assert_eq!(ir(&p0), ir(&p1));
        let pd_ir = ir(&p2);
        assert_ne!(ir(&p0), pd_ir);
        assert!(pd_ir.contains("uitofp i32"), "{}", pd_ir);
    }
}

/// pd mode on the run-time queue (`loadbang -> metro -> [f( -> phasor~`, `QStmt::SetInc`): the
/// metro's first tick at t = 0 sets the frequency before the first sample, so the output is
/// Pd's formula sample for sample (later ticks re-send the same value and keep the phase).
#[test]
fn pd_mode_queue_phasor_equals_pd() {
    for &(f, sr) in CASES {
        let text = format!(
            "#N canvas 0 0 300 200 10;\n\
             #X obj 23 11 loadbang;\n\
             #X obj 23 21 metro 10;\n\
             #X msg 23 31 {};\n\
             #X obj 23 51 phasor~;\n\
             #X obj 23 81 dac~;\n\
             #X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n\
             #X connect 2 0 3 0;\n\
             #X connect 3 0 4 0;\n\
             #X connect 3 0 4 1;\n",
            f
        );
        let ctx = Context::create();
        let mut p = pdparse::parse_patch(&text).unwrap();
        p.compat = CompatMode::Pd;
        let ir = build_module_from_graph_opts(&ctx, "pdlang_graph", &p, None, DEFAULT_MAX_SR)
            .unwrap()
            .print_to_string()
            .to_string();
        assert!(
            ir.contains("pdlang_q_run") && ir.contains("pd_inc"),
            "not the queue path:\n{}",
            ir
        );
        let got = left(&jit(&text, CompatMode::Pd, sr, 16));
        assert_bits(
            &got,
            &pd_phasor_ref(f, sr, 64 * 16),
            &format!("metro [{}( -> phasor~ @{}", f, sr),
        );
    }
}

/// osc~ stays hvcc's kernel in pd mode this cycle (B105 step 2 changes it).
#[test]
fn pd_mode_leaves_osc_alone() {
    let text = phasor_pd(" 440").replace("phasor~", "osc~");
    let a = jit(&text, CompatMode::Pd, 48000.0, 2);
    let b = jit(&text, CompatMode::Hvcc, 48000.0, 2);
    assert_bits(&a, &b, "osc~ pd vs hvcc mode");
}
