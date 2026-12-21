//! Unit tests of cyclone's `bitsafe~` in hvcc mode: hvcc's `libs/cyclone/bitsafe~.pd` is `inlet~ -> pd @hv_obj
//! __bitsafe~f -> outlet~`, so the box lowers to the `__bitsafe~f` op alone (HvMath.h `isnan(x) || isinf(x) ? 0 :
//! x`, `UnOp::Bitsafe`: `fabs(x) < +inf ? x : +0.0`). libpd and pdlang mode keep the class refused (vanilla Pd has no
//! `bitsafe~`).
use super::*;
use crate::lower::*;
use inkwell::context::Context;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::pdparse::CompatMode;

/// `sig~ 0.25 -> <obj> -> dac~ (both channels)`, with an idle `r pin` (node 3).
fn patch_text(obj: &str) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 0.25;\n#X obj 0 0 {};\n#X obj 0 0 dac~;\n#X obj 0 0 r pin;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n",
        obj
    )
}

fn pp(text: &str, mode: CompatMode) -> Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

/// The two dac~ roots of `text` in `mode`, after the front-end passes.
fn roots(text: &str, mode: CompatMode) -> Result<Vec<Signal>, Diag> {
    let p = pp(text, mode);
    let p =
        super::super::build::front_end_passes(&p, &super::super::build::graph_checks, &mut |_| {})?;
    let mut srp = SendRecvPlan::build(&p)?;
    srp.ctl = ControlPlan::build(&p)?;
    let (mut o, mut l, mut n) = (Vec::new(), Vec::new(), Vec::new());
    (0..2)
        .map(|i| {
            resolve_signal(
                &p,
                NodeId::new(2),
                InletIdx::new(i),
                &mut o,
                &mut l,
                &mut n,
                &srp,
            )
        })
        .collect()
}

#[test]
fn bitsafe_is_the_bitsafe_op_alone() {
    for name in ["bitsafe~", "cyclone/bitsafe~"] {
        let r = roots(&patch_text(name), CompatMode::Hvcc).expect("resolves");
        for root in &r {
            match root {
                Signal::Unary(k, UnOp::Bitsafe, x) if *k == node_key(NodeId::new(1)) => assert!(
                    matches!(**x, Signal::Sig(k, v) if k == node_key(NodeId::new(0)) && v == 0.25),
                    "{}",
                    name
                ),
                other => panic!("{}: node {}", name, other.memo_key()),
            }
        }
    }
}

#[test]
fn bitsafe_name_predicate() {
    assert!(is_cyclone_bitsafe("bitsafe~"));
    assert!(is_cyclone_bitsafe("cyclone/bitsafe~"));
    for other in [
        "bitsafe",
        "else/bitsafe~",
        "cyclone/cyclone/bitsafe~",
        "Bitsafe~",
        "asin~",
        "",
    ] {
        assert!(!is_cyclone_bitsafe(other), "{}", other);
    }
    // Not one of the transcendental abstractions (which carry a heavy op before their optional `__bitsafe~f`).
    assert_eq!(cyclone_unop("bitsafe~"), None);
    assert_eq!(cyclone_unop("cyclone/bitsafe~"), None);
}

/// The built IR: one ordered `fcmp olt` of `fabs(x)` against +inf and a select, no libm call; an asin~ before it keeps
/// its own `__bitsafe~f` (two compares in all).
#[test]
fn bitsafe_ir_shape() {
    for (obj, n_cmp) in [("bitsafe~", 1), ("cyclone/bitsafe~", 1)] {
        let ctx = Context::create();
        let p = pp(&patch_text(obj), CompatMode::Hvcc);
        let m = build_module_from_graph(&ctx, "bs", &p).expect("lowers");
        assert!(m.verify().is_ok(), "{obj}: {:?}", m.verify().err());
        let ir = m.print_to_string().to_string();
        assert_eq!(ir.matches("fcmp olt float").count(), n_cmp, "{obj}\n{ir}");
        assert!(ir.contains("@llvm.fabs.f32"), "{obj}\n{ir}");
        assert!(ir.contains("select"), "{obj}\n{ir}");
        // The only call is the fabs intrinsic: no libm call.
        let calls: Vec<&str> = ir.lines().filter(|l| l.contains("= call ")).collect();
        assert!(
            calls.iter().all(|l| l.contains("@llvm.fabs.f32(")),
            "{obj}: {calls:?}"
        );
    }
    let text =
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 0.25;\n#X obj 0 0 asin~;\n#X obj 0 0 bitsafe~;\n\
                #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
    let ctx = Context::create();
    let m = build_module_from_graph(&ctx, "bs2", &pp(text, CompatMode::Hvcc)).expect("lowers");
    let ir = m.print_to_string().to_string();
    assert_eq!(ir.matches("fcmp olt float").count(), 2, "{ir}");
}

#[test]
fn bitsafe_refused_in_pd_modes() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        for name in ["bitsafe~", "cyclone/bitsafe~"] {
            let ctx = Context::create();
            let e = build_module_from_graph(&ctx, "bs", &pp(&patch_text(name), mode))
                .err()
                .unwrap_or_else(|| panic!("{:?} {} lowered", mode, name));
            assert!(e.text().contains("bitsafe~"), "{:?} {}: {}", mode, name, e);
        }
    }
}
