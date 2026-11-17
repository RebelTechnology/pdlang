//! Owl mode's fma split (`split_owl_fma`, O4), the fork's 5th-order `cos~` (`owl-cos5`, O6) and
//! `bp~`'s `pow 2` as `fast_powf` (`owl-pow`), against hvcc mode on the same patch.
// 6.28319 is the patches' literal (`cos~.pd`), not f32::consts::TAU.
#![allow(clippy::approx_constant)]

use super::split_owl_fma;
use crate::lower::build_module_from_graph;
use crate::lower::filters::cos_expansion;
use crate::lower::{BinRight, Signal};
use inkwell::context::Context;
use pdlang_front::pdparse::{CompatMode, Patch};

fn patch(text: &str, mode: CompatMode) -> Patch {
    let mut p = pdlang_front::pdtree::load_patch_file("p_owlfma.pd", text).expect("loads");
    p.compat = mode;
    p
}

fn ir(text: &str, mode: CompatMode) -> String {
    let ctx = Context::create();
    let m = build_module_from_graph(&ctx, "m", &patch(text, mode))
        .unwrap_or_else(|e| panic!("{:?} lowers: {}", mode, e));
    m.verify().expect("verifies");
    m.print_to_string().to_string()
}

/// LLVM's text of a binary32 constant: `%e`-style decimal when its 6-digit form reads back as
/// the same binary32, else `f0x<bits>`.
fn k(v: f32) -> String {
    let dec = format!("{:.6e}", v as f64);
    let (m, e) = dec.split_once('e').expect("an exponent");
    if dec.parse::<f32>() == Ok(v) {
        let e: i32 = e.parse().expect("an integer exponent");
        let sign = if e < 0 { '-' } else { '+' };
        format!("{}e{}{:02}", m, sign, e.abs())
    } else {
        format!("f0x{:08X}", v.to_bits())
    }
}

const FMA_CALL: &str = "call float @llvm.fma.f32(";

/// A `*~` whose one edge lands on a `+~`: hvcc's `fma_replacement` fuses them (`Signal::Fma`).
const FUSED: &str = "#N canvas 0 0 450 300 12;\n#X obj 30 30 phasor~ 100;\n\
     #X obj 30 60 *~ 0.5;\n#X obj 30 90 +~ 0.25;\n#X obj 30 120 dac~;\n\
     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n";

/// `cos~` of a phasor.
const COS: &str = "#N canvas 0 0 450 300 12;\n#X obj 30 30 phasor~ 100;\n#X obj 30 60 cos~;\n\
     #X obj 30 90 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n";

/// `bp~ 1000 2` on a phasor.
const BP: &str = "#N canvas 0 0 450 300 12;\n#X obj 30 30 phasor~ 100;\n#X obj 30 60 bp~ 1000 2;\n\
     #X obj 30 90 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n";

/// The fused `*~` -> `+~`: hvcc mode has one `llvm.fma.f32` call, owl mode none and in its place
/// `fmul contract` of the `*~`'s operands and `fadd contract` of that and the `+~`'s 0.25.
#[test]
fn fused_mul_add_is_fmul_and_fadd_contract_in_owl_mode() {
    let hv = ir(FUSED, CompatMode::Hvcc);
    let owl = ir(FUSED, CompatMode::Owl);
    assert_eq!(hv.matches(FMA_CALL).count(), 1, "{}", hv);
    assert!(!hv.contains(" contract "), "{}", hv);
    assert!(!owl.contains("llvm.fma.f32"), "{}", owl);
    let mul = owl
        .lines()
        .find(|l| l.contains("%fma.m = fmul contract float "))
        .unwrap_or_else(|| panic!("the product\n{}", owl));
    assert!(mul.ends_with(", 5.000000e-01"), "{}", mul);
    assert!(
        owl.contains("%fma = fadd contract float %fma.m, 2.500000e-01"),
        "{}",
        owl
    );
}

/// `cos~`: hvcc mode's 9th-order series has two fused terms, owl mode's 5th-order one has one,
/// split; neither mode has an `llvm.fma.f32` left in owl mode.
#[test]
fn cos_fma_terms_are_split_in_owl_mode() {
    let hv = ir(COS, CompatMode::Hvcc);
    let owl = ir(COS, CompatMode::Owl);
    assert_eq!(hv.matches(FMA_CALL).count(), 2, "{}", hv);
    assert!(!owl.contains("llvm.fma.f32"), "{}", owl);
    assert_eq!(owl.matches(" = fmul contract float ").count(), 1, "{}", owl);
    assert_eq!(owl.matches(" = fadd contract float ").count(), 1, "{}", owl);
}

/// The owl `cos~` takes the fork's constants (`libs/pd/cos~.pd`: `*~ 6.28319`, `*~ 0.166667`,
/// `*~ 0.00784314`) and none of hvcc's x5 .. x9 terms; hvcc mode keeps its own.
#[test]
fn owl_cos_has_the_forks_constants() {
    let hv = ir(COS, CompatMode::Hvcc);
    let owl = ir(COS, CompatMode::Owl);
    for c in [6.28319_f32, 0.166667] {
        assert!(hv.contains(&k(c)), "hvcc has {} ({})\n{}", c, k(c), hv);
        assert!(owl.contains(&k(c)), "owl has {} ({})\n{}", c, k(c), owl);
    }
    assert!(owl.contains(&k(0.00784314)), "{}", owl);
    assert!(!hv.contains(&k(0.00784314)), "{}", hv);
    for c in [0.00833333_f32, 0.000198413, 2.75573e-06] {
        assert!(hv.contains(&k(c)), "hvcc has {}\n{}", c, hv);
        assert!(!owl.contains(&k(c)), "owl has {}\n{}", c, owl);
    }
    // Hvcc's series multiplies x, x2, x3, x5, x7, x9, x3 * k3 and x7 * k7 (8); the fork's x, x2,
    // x3, x5, x3 * k3 and the split term's product (6).
    let fmuls = |s: &str| s.matches(" = fmul ").count();
    assert_eq!(fmuls(&hv) - fmuls(&owl), 2, "hvcc:\n{}\nowl:\n{}", hv, owl);
}

/// The 5th-order tree's shape: `fma(x5, 0.00784314, x - x3 * 0.166667)`, x = (|w - 0.5| - 0.25) *
/// 6.28319 with w = in - floor(in), x2 = x * x, x3 = x * x2, x5 = x3 * x2; its root keeps the
/// `cos~`'s index. Hvcc mode's root is the 9th-order tree's last term.
#[test]
fn owl_cos_tree_is_the_forks_fifth_order_series() {
    let input = || Signal::Sig(1000, 0.25);
    let ci = 7;
    let Signal::Fma(root, x5, BinRight::Scalar(c5), BinRight::Signal(s1)) =
        cos_expansion(ci, input(), CompatMode::Owl)
    else {
        panic!("the root is a fused multiply-add");
    };
    assert_eq!(root, ci);
    assert_eq!(c5, 0.00784314_f32 as f64);
    let Signal::Sub(_, x, BinRight::Signal(t3)) = *s1 else {
        panic!("x - t3");
    };
    let Signal::Mul(_, x3, BinRight::Scalar(c3)) = *t3 else {
        panic!("x3 * 0.166667");
    };
    assert_eq!(c3, 0.166667_f32 as f64);
    let Signal::Mul(_, x3b, BinRight::Signal(x2)) = *x5 else {
        panic!("x5 = x3 * x2");
    };
    assert_eq!(x3b.node_index(), x3.node_index());
    let Signal::Mul(_, xa, BinRight::Signal(x2b)) = *x3 else {
        panic!("x3 = x * x2");
    };
    assert_eq!(x2b.node_index(), x2.node_index());
    assert_eq!(xa.node_index(), x.node_index());
    let Signal::Mul(_, xb, BinRight::Signal(xc)) = *x2 else {
        panic!("x2 = x * x");
    };
    assert_eq!(xb.node_index(), x.node_index());
    assert_eq!(xc.node_index(), x.node_index());
    let Signal::Mul(_, c, BinRight::Scalar(tau)) = *x else {
        panic!("x = c * 6.28319");
    };
    assert_eq!(tau, 6.28319_f32 as f64);
    let Signal::Sub(_, ab, BinRight::Scalar(q)) = *c else {
        panic!("c = |a| - 0.25");
    };
    assert_eq!(q, 0.25);
    let Signal::Unary(_, _, a) = *ab else {
        panic!("|a|");
    };
    let Signal::Sub(_, w, BinRight::Scalar(h)) = *a else {
        panic!("a = w - 0.5");
    };
    assert_eq!(h, 0.5);
    let Signal::Sub(_, inp, BinRight::Signal(fl)) = *w else {
        panic!("w = in - floor(in)");
    };
    assert!(matches!(*inp, Signal::Sig(1000, _)));
    assert!(matches!(*fl, Signal::Floor(..)));
    // Hvcc mode: the 9th-order tree's last term, x9 * 2.75573e-06.
    let Signal::Fma(root, _, BinRight::Scalar(c9), _) =
        cos_expansion(ci, input(), CompatMode::Hvcc)
    else {
        panic!("the hvcc root is a fused multiply-add");
    };
    assert_eq!(root, ci);
    assert_eq!(c9, 2.75573e-06_f32 as f64);
}

/// `bp~`'s `pow 2`: owl mode calls `fast_powf(r, 2.0)`, hvcc mode multiplies `r * r` and calls no
/// pow at all.
#[test]
fn bp_pow_is_fast_powf_in_owl_mode_only() {
    let hv = ir(BP, CompatMode::Hvcc);
    let owl = ir(BP, CompatMode::Owl);
    let call = owl
        .lines()
        .find(|l| l.contains("call float @fast_powf("))
        .unwrap_or_else(|| panic!("owl calls fast_powf\n{}", owl));
    assert!(
        call.contains("_rsq = call float @fast_powf(float %bp"),
        "{}",
        call
    );
    assert!(call.contains(", float 2.000000e+00)"), "{}", call);
    for callee in ["@llvm.pow.f32(", "@powf(", "@fast_powf("] {
        assert!(!hv.contains(callee), "hvcc calls {}\n{}", callee, hv);
    }
    assert!(hv.contains("_rsq = fmul float %bp"), "{}", hv);
}

/// No mode but owl splits anything.
#[test]
fn other_modes_keep_llvm_fma() {
    for mode in [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang] {
        let ctx = Context::create();
        let m = build_module_from_graph(&ctx, "m", &patch(FUSED, CompatMode::Hvcc)).unwrap();
        let before = m.print_to_string().to_string();
        assert_eq!(split_owl_fma(&m, mode), 0, "{:?}", mode);
        assert_eq!(m.print_to_string().to_string(), before, "{:?}", mode);
    }
}
