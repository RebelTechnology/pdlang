//! `expr~` in libpd / pdlang mode with vanilla Pd's x_vexp semantics
//! (sigexpr.rs, its last section), checked in the JIT: a scalar subtree typed as Pd's control expr (an int `/`), a
//! vector operand's element-wise float rules, the int-converting operators, an `if` with a scalar or a vector
//! condition, the top-level broadcast, several outlets, and the pd-mode refusals.

use crate::lower::*;
use pdlang_front::pdparse::CompatMode;

fn from_text(text: &str, mode: CompatMode) -> Patch {
    let mut p = pdlang_front::pdparse::hvcc_mode(
        pdlang_front::pdtree::load_patch_file("reference.pd", text).expect("loads"),
    );
    p.compat = mode;
    p
}

/// `sig~ ins[k]` into inlet k of `expr~ <body>`, its outlets 0 (and 1 when `two`) into `dac~` left (right).
fn patch(body: &str, ins: &[f32], two: bool, mode: CompatMode) -> Patch {
    let mut t = String::from("#N canvas 0 0 900 700 10;\n");
    for (k, v) in ins.iter().enumerate() {
        t.push_str(&format!("#X obj {} 20 sig~ {};\n", 20 + 80 * k, v));
    }
    let e = ins.len();
    t.push_str(&format!("#X obj 20 100 expr~ {};\n", body));
    t.push_str("#X obj 20 200 dac~;\n");
    for k in 0..ins.len() {
        t.push_str(&format!("#X connect {} 0 {} {};\n", k, e, k));
    }
    t.push_str(&format!("#X connect {} 0 {} 0;\n", e, e + 1));
    if two {
        t.push_str(&format!("#X connect {} 1 {} 1;\n", e, e + 1));
    }
    from_text(&t, mode)
}

/// The first (left, right) samples of one 64-sample block; every sample of a channel is the same.
fn render_lr(p: &Patch) -> (f32, f32) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    let ctx = Context::create();
    let m = build_module_from_graph(&ctx, "m", p).unwrap_or_else(|e| panic!("lowers: {}", e));
    m.verify().expect("verifies");
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit engine");
    type RenderFn = unsafe extern "C" fn(*mut f32, f64, i32, i32);
    let f = unsafe { ee.get_function::<RenderFn>("pdlang_render") }.expect("pdlang_render");
    let bs = 64;
    let mut out = vec![f32::NAN; 2 * bs];
    unsafe { f.call(out.as_mut_ptr(), 48000.0, bs as i32, 1) };
    assert!(out[..bs].iter().all(|x| x.to_bits() == out[0].to_bits()));
    assert!(out[bs..].iter().all(|x| x.to_bits() == out[bs].to_bits()));
    (out[0], out[bs])
}

/// The value of `expr~ <body>` over constant inputs in both pd modes (they must agree).
fn eval(body: &str, ins: &[f32]) -> f32 {
    let a = render_lr(&patch(body, ins, false, CompatMode::Libpd)).0;
    let b = render_lr(&patch(body, ins, false, CompatMode::Pdlang)).0;
    assert_eq!(
        a.to_bits(),
        b.to_bits(),
        "{}: libpd {} pdlang {}",
        body,
        a,
        b
    );
    a
}

fn refusal(p: &Patch) -> String {
    let ctx = Context::create();
    let r = build_module_from_graph(&ctx, "m", p).map(|_| ());
    match r {
        Ok(_) => panic!("lowers, expected a refusal"),
        Err(e) => e.into_text(),
    }
}

#[test]
fn a_scalar_subtree_is_typed_as_pds_control_expr() {
    // `7 / 2` is two ints (a long division) in Pd, a float division in hvcc's expr~.
    assert_eq!(eval("$v1 + 7 / 2", &[0.25]), 3.25);
    assert_eq!(eval("$v1 * (1 << 33)", &[1.0]), 2.0);
    assert_eq!(eval("$v1 + 100000 * 100000", &[0.0]), 1e10);
    // A scalar `if` takes one branch with its type: `if(1, 7, $v1) / 2` is the long 7 / 2.
    assert_eq!(eval("if(1 \\, 7 \\, $v1) / 2", &[9.0]), 3.0);
    assert_eq!(eval("if(0 \\, 7 \\, $v1) / 2", &[9.0]), 4.5);
}

#[test]
fn vector_operators_work_element_by_element_in_float() {
    assert_eq!(eval("$v1 / $v2", &[3.0, 2.0]), 1.5);
    assert_eq!(eval("$v1 / 2", &[3.0]), 1.5);
    assert_eq!(eval("$v1 / 0", &[3.0]), 0.0);
    assert_eq!(eval("$v1 / $v2", &[3.0, 0.0]), 0.0);
    assert_eq!(eval("$v1 % 3", &[7.9]), 1.0);
    assert_eq!(eval("$v1 % 0", &[7.9]), 0.0);
    assert_eq!(eval("$v1 && 1", &[0.5]), 0.0);
    assert_eq!(eval("$v1 || 0", &[1.5]), 1.0);
    assert_eq!(eval("$v1 << 2", &[7.9]), 28.0);
    assert_eq!(eval("~$v1", &[7.9]), -8.0);
    assert_eq!(eval("!$v1", &[0.5]), 0.0);
    assert_eq!(eval("-$v1", &[0.5]), -0.5);
    assert_eq!(eval("$v1 < $v2", &[1.0, 2.0]), 1.0);
    assert_eq!(eval("($v1 == $v2) != 1", &[2.0, 2.0]), 0.0);
}

#[test]
fn functions_on_a_vector() {
    assert_eq!(eval("int($v1)", &[-2.7]), -2.0);
    assert_eq!(eval("abs($v1)", &[-2.5]), 2.5);
    assert_eq!(eval("min($v1 \\, 5)", &[7.0]), 5.0);
    assert_eq!(eval("max($v1 \\, 5)", &[7.0]), 7.0);
    assert_eq!(eval("fact($v1)", &[6.0]), 720.0);
    assert_eq!(eval("isnan($v1)", &[1.0]), 0.0);
    assert_eq!(eval("finite($v1)", &[1.0]), 1.0);
    assert_eq!(eval("pow($v1 \\, 2)", &[3.0]), 9.0);
    assert_eq!(eval("ldexp($v1 \\, $v2)", &[1.5, 3.0]), 12.0);
    assert_eq!(eval("if($v1 > 0 \\, $v1 * 10 \\, $v1 - 1)", &[2.0]), 20.0);
    assert_eq!(eval("if($v1 > 0 \\, $v1 * 10 \\, $v1 - 1)", &[-2.0]), -3.0);
    // A vector condition takes the scalar branches as floats.
    assert_eq!(eval("if($v1 \\, 7 \\, 2) / 2", &[1.0]), 3.5);
}

#[test]
fn a_nan_element_follows_the_vector_loops_ieee_compares() {
    // libpd.a's vector loops compare with `cmpps` (p141a_nan): `==` ordered, `!=` unordered, `!x` ordered, a NaN
    // `if` condition true; min / max give the scalar operand for a NaN element, and of two vectors min y, max x.
    assert_eq!(eval("sqrt($v1) == sqrt($v1)", &[-1.0]), 0.0);
    assert_eq!(eval("sqrt($v1) != 0", &[-1.0]), 1.0);
    assert_eq!(eval("!sqrt($v1)", &[-1.0]), 0.0);
    assert_eq!(eval("if(sqrt($v1) \\, 5 \\, 7)", &[-1.0]), 5.0);
    assert_eq!(eval("min(sqrt($v1) \\, 1)", &[-1.0]), 1.0);
    assert_eq!(eval("min(1 \\, sqrt($v1))", &[-1.0]), 1.0);
    assert_eq!(eval("max(sqrt($v1) \\, 1)", &[-1.0]), 1.0);
    assert_eq!(eval("min(sqrt($v1) \\, $v2)", &[-1.0, 3.0]), 3.0);
    assert!(eval("min($v2 \\, sqrt($v1))", &[-1.0, 3.0]).is_nan());
    assert!(eval("max(sqrt($v1) \\, $v2)", &[-1.0, 3.0]).is_nan());
    assert_eq!(eval("max($v2 \\, sqrt($v1))", &[-1.0, 3.0]), 3.0);
    // The divide keeps the scalar test (`ucomiss`, a NaN divisor is "zero"): 0.
    assert_eq!(eval("$v2 / sqrt($v1)", &[-1.0, 3.0]), 0.0);
    // `(int)` of a NaN is INT_MIN: `NaN && 1` is 1, `NaN % 3` is -2.
    assert_eq!(eval("sqrt($v1) && 1", &[-1.0]), 1.0);
    assert_eq!(eval("sqrt($v1) % 3", &[-1.0]), -2.0);
}

#[test]
fn a_scalar_top_is_broadcast_as_a_float() {
    assert_eq!(eval("abs(-3)", &[]), 3.0);
    assert_eq!(eval("7 / 2", &[]), 3.0);
    // `(t_float) fabs((double) l)` at the top, not the control expr's `(int)` of it.
    assert_eq!(eval("abs(100000 * 100000)", &[]), 1e10);
}

#[test]
fn every_outlet_keeps_its_own_expression() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let p = patch("$v1 + 1 \\; $v1 * 10", &[3.0], true, mode);
        assert_eq!(render_lr(&p), (4.0, 30.0), "{:?}", mode);
    }
}

#[test]
fn pd_mode_refusals_name_their_cause() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        // A signal into a `$i` inlet (it takes only floats), named with the inlet and its source.
        let e = refusal(&patch("$v1 + $i2", &[1.0, 2.0], false, mode));
        assert!(
            e.contains(sigexpr::EXPR_SIG_PD_CONTROL_INLET) && e.contains("inlet 1 (from node "),
            "{:?}: {}",
            mode,
            e
        );
        let e = refusal(&patch("$i1 + $v2", &[1.0, 2.0], false, mode));
        assert!(
            e.contains(sigexpr::EXPR_SIG_PD_MAIN_CONTROL),
            "{:?}: {}",
            mode,
            e
        );
        assert!(e.contains("[expr-at "), "{}", e);
        let e = refusal(&patch("drem($v1 \\, 2)", &[1.0], false, mode));
        assert!(
            e.contains(pdlang_front::expr::pdfold::PD_EXPR_NO_DREM),
            "{}",
            e
        );
        let e = refusal(&patch("+$v1", &[1.0], false, mode));
        assert!(
            e.contains(pdlang_front::expr::pdfold::PD_EXPR_NO_UNARY_PLUS),
            "{}",
            e
        );
        let p = from_text(
            // A float into an inlet is its scalar (`sigexpr/inlets.rs`); a message that is not one keeps the refusal.
            "#N canvas 0 0 900 700 10;\n#X msg 20 20 set 4;\n#X obj 20 100 expr~ $v1 * 2;\n#X obj 20 200 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            mode,
        );
        let e = refusal(&p);
        assert!(e.contains(sigexpr::EXPR_SIG_PD_MESSAGE_REFUSAL), "{}", e);
        // `fexpr~` is lowered in the pd modes (fexpr_pd_tests.rs).
        let p = from_text(
            "#N canvas 0 0 900 700 10;\n#X obj 20 20 sig~ 4;\n#X obj 20 100 fexpr~ $x1 * 2;\n#X obj 20 200 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            mode,
        );
        assert_eq!(render_lr(&p), (8.0, 0.0), "{:?}", mode);
    }
}

/// `sig~ v1` into inlet 0 of `expr~ <body>` and `loadbang -> [f(` into inlet 1 (the message box unwired when `f` is
/// `None`), outlet 0 into `dac~` left.
fn ctl_patch(body: &str, v1: f32, f: Option<f32>, mode: CompatMode) -> Patch {
    let wire = if f.is_some() {
        "#X connect 2 0 3 1;\n"
    } else {
        ""
    };
    from_text(
        &format!(
            "#N canvas 0 0 900 700 10;\n#X obj 20 20 sig~ {};\n#X obj 100 20 loadbang;\n#X msg 100 50 {};\n\
             #X obj 20 100 expr~ {};\n#X obj 20 200 dac~;\n#X connect 0 0 3 0;\n#X connect 1 0 2 0;\n{}\
             #X connect 3 0 4 0;\n",
            v1,
            f.unwrap_or(0.0),
            body,
            wire
        ),
        mode,
    )
}

#[test]
fn a_control_inlet_reads_its_float_at_any_position() {
    // `$f2` / `$i2` read the float last sent as a scalar, typed as control expr types it (`$i2 / 2` an integer
    // divide, a mixed `if` beside a vector converted to float); an unfed one reads Pd's initial 0.
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        for (body, f, want) in [
            ("$v1 * if($f2 > 0, 1, 0.5)", Some(-2.5), 1.5),
            ("$v1 * if($f2 > 0, 1, 0.5)", Some(2.0), 3.0),
            ("$v1 * ($f2 + 1)", Some(-2.5), -4.5),
            ("$v1 * abs($f2)", Some(-2.5), 7.5),
            ("$v1 * -$f2 + !$f2", Some(-2.5), 7.5),
            ("$v1 * ($i2 / 2) + $i2 % 3", Some(-2.5), -5.0),
            ("$v1 + if($f2 < 0, $v1, 0.5)", Some(-2.5), 6.0),
            ("$v1 + if($f2 < 0, $v1, 0.5)", Some(1.0), 3.5),
            ("$f2 * 2 + 1", Some(-2.5), -4.0),
            ("abs($i2)", Some(-2.5), 2.0),
            ("$v1 * ($f2 + 1)", None, 3.0),
            ("$v1 + $i2", None, 3.0),
        ] {
            let p = ctl_patch(body, 3.0, f, mode);
            assert_eq!(render_lr(&p).0, want, "{:?} {} {:?}", mode, body, f);
        }
    }
}

#[test]
fn a_mixed_if_on_a_control_condition_is_refused_where_its_type_counts() {
    // A scalar branch beside a vector one whose int / float type the next operator keeps, and an int / float `if`
    // below an operator inside a scalar subtree: Pd's type is the chosen branch's.
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        for body in ["if($f2 > 0, $v1, 3) / 2", "$v1 * (if($f2 > 0, 3, 0.5) / 2)"] {
            let e = refusal(&ctl_patch(body, 3.0, Some(1.0), mode));
            assert!(
                e.contains(pdlang_front::expr::boxes::EXPR_SIG_PD_IF_MIXED),
                "{:?} {}: {}",
                mode,
                body,
                e
            );
        }
    }
}
