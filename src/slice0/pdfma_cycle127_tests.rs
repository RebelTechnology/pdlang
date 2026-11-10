//! Cycle 127 (w2-pdfma, D2): vanilla Pd computes `*~` then `+~` with two float roundings. libpd mode no longer
//! replays hvcc's `fma_replacement` (plans.rs `FmaPlan`), nor its identity-binop reduce or its unverified-shape
//! errors; hvcc mode still fuses (C3). Cycle 128 (D2, D-OP5): pdlang mode keeps the fusion as the interim
//! deviation `fma-fuse` (pending E3), so it fuses exactly as hvcc mode. Evidence:
//! `harness/evidence/pdfma-cycle127/RESULTS.md`, `harness/evidence/pdfmaosc-cycle128/RESULTS.md`.

use super::*;
use crate::pdparse::CompatMode;
use inkwell::context::Context;

/// The modes that fuse `*~` -> `+~` (hvcc's `fma_replacement`): hvcc, and pdlang through `fma-fuse`.
const FUSING: [CompatMode; 2] = [CompatMode::Hvcc, CompatMode::Pdlang];

/// The IR of `text` in `compat` mode.
fn ir(text: &str, compat: CompatMode) -> String {
    let ctx = Context::create();
    let mut patch = pdparse::parse_patch(text).expect("parses");
    patch.compat = compat;
    let m = build_module_from_graph_opts(&ctx, "pdlang_graph", &patch, None, DEFAULT_MAX_SR)
        .expect("builds");
    m.print_to_string().to_string()
}

/// JIT `pdlang_render` in `compat` mode at 48 kHz, `nblk` blocks; the left channel.
// The binding drops the engine's temporaries before `ctx` (a tail expression would outlive it).
#[allow(clippy::let_and_return)]
fn jit_left(text: &str, compat: CompatMode, nblk: usize) -> Vec<f32> {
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
    unsafe { f.call(out.as_mut_ptr(), 48000.0, 64, nblk as i32) };
    let left: Vec<f32> = out.chunks(128).flat_map(|b| b[..64].to_vec()).collect();
    left
}

/// `sig~ a` -> the given binop chain -> `dac~` (both inlets).
fn chain(a: f32, ops: &[String]) -> String {
    let mut s = format!("#N canvas 0 0 300 200 10;\n#X obj 10 10 sig~ {};\n", a);
    for (i, o) in ops.iter().enumerate() {
        s.push_str(&format!("#X obj 10 {} {};\n", 40 + 30 * i, o));
        s.push_str(&format!("#X connect {} 0 {} 0;\n", i, i + 1));
    }
    let n = ops.len();
    s.push_str(&format!("#X obj 10 {} dac~;\n", 40 + 30 * n));
    s.push_str(&format!(
        "#X connect {} 0 {} 0;\n#X connect {} 0 {} 1;\n",
        n,
        n + 1,
        n,
        n + 1
    ));
    s
}

/// Triples whose fused and twice-rounded results differ, so a test on them discriminates.
fn discriminating() -> Vec<(f32, f32, f32)> {
    let cand = [
        (0.1f32, 0.3f32, 0.7f32),
        (0.7, 0.9, 0.05),
        (1.1, 3.3, -3.6),
        (0.123, 4567.0, 0.987),
        (-2.2, 0.31, 1.9),
    ];
    let t: Vec<_> = cand
        .iter()
        .copied()
        .filter(|&(a, b, c)| (a * b + c).to_bits() != a.mul_add(b, c).to_bits())
        .collect();
    assert!(t.len() >= 2, "too few discriminating triples: {:?}", t);
    t
}

/// libpd mode: `sig~ a -> *~ b -> +~ c` is `a * b` then `+ c` (two roundings, Pd's `*~` and `+~` perform
/// routines), bit for bit; hvcc and pdlang mode (`fma-fuse`) stay `fmaf(a, b, c)`.
#[test]
fn libpd_mode_rounds_mul_then_add_twice() {
    for (a, b, c) in discriminating() {
        let text = chain(a, &[format!("*~ {}", b), format!("+~ {}", c)]);
        let got = jit_left(&text, CompatMode::Libpd, 2);
        let want = a * b + c;
        assert!(
            got.iter().all(|g| g.to_bits() == want.to_bits()),
            "libpd {} * {} + {}: got {} want {}",
            a,
            b,
            c,
            got[0],
            want
        );
        for mode in FUSING {
            let got = jit_left(&text, mode, 2);
            let want = a.mul_add(b, c);
            assert!(
                got.iter().all(|g| g.to_bits() == want.to_bits()),
                "{:?} {} * {} + {}: got {} want {}",
                mode,
                a,
                b,
                c,
                got[0],
                want
            );
        }
    }
}

/// The IR: no `llvm.fma` call for the pair in libpd mode, exactly one in hvcc and pdlang mode; the same with a
/// two-signal `*~` (no creation argument) and a bare `+~`.
#[test]
fn libpd_mode_emits_no_fused_binop() {
    let scalar = chain(0.1, &["*~ 0.3".into(), "+~ 0.7".into()]);
    let two_sig = "#N canvas 0 0 300 200 10;\n#X obj 10 10 sig~ 0.1;\n#X obj 80 10 sig~ 0.3;\n\
                   #X obj 150 10 sig~ 0.7;\n#X obj 10 40 *~;\n#X obj 10 70 +~;\n#X obj 10 100 dac~;\n\
                   #X connect 0 0 3 0;\n#X connect 1 0 3 1;\n#X connect 3 0 4 0;\n#X connect 2 0 4 1;\n\
                   #X connect 4 0 5 0;\n#X connect 4 0 5 1;\n";
    for text in [scalar.as_str(), two_sig] {
        let s = ir(text, CompatMode::Libpd);
        assert!(!s.contains("call float @llvm.fma.f32"), "libpd\n{}", s);
        for mode in FUSING {
            let s = ir(text, mode);
            assert_eq!(
                s.matches("call float @llvm.fma.f32").count(),
                1,
                "{:?}\n{}",
                mode,
                s
            );
        }
    }
}

/// hvcc reduces an identity `+~ 0` fed by a `*~` and fuses the `*~` into the add after it (cycle 98, HP52); Pd keeps
/// every object. `+~ 0` is exact, so libpd mode gives `a * b` then `+ c`, and hvcc / pdlang mode `fmaf(a, b, c)`.
#[test]
fn libpd_mode_keeps_identity_binop_and_rounds_twice() {
    for (a, b, c) in discriminating() {
        let text = chain(
            a,
            &[format!("*~ {}", b), "+~ 0".into(), format!("+~ {}", c)],
        );
        let got = jit_left(&text, CompatMode::Libpd, 1);
        assert_eq!(got[0].to_bits(), (a * b + c).to_bits(), "libpd");
        for mode in FUSING {
            let got = jit_left(&text, mode, 1);
            assert_eq!(got[0].to_bits(), a.mul_add(b, c).to_bits(), "{:?}", mode);
        }
    }
}

/// Cycle 128 (D-OP5): `fma-fuse` is a pdlang-mode deviation only (interim, pending E3); libpd and hvcc mode do
/// not list it.
#[test]
fn fma_fuse_is_a_pdlang_mode_deviation_only() {
    assert!(CompatMode::Pdlang.deviates("fma-fuse"));
    assert!(!CompatMode::Libpd.deviates("fma-fuse"));
    assert!(!CompatMode::Hvcc.deviates("fma-fuse"));
}
