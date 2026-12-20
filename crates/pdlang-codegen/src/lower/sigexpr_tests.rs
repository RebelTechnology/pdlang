//! `expr~` in hvcc mode (sigexpr.rs), checked in the JIT against a Rust model of
//! hvcc's HV_SIMD_NONE `__hv_*_f` (HvMath.h / HvUtils.h): every operator level of the HvccSignal profile, every function
//! hvcc's expr~ has, `$v` / `$f` inlets, the outlet order, and the refusals (each pd mode, `$i`, `drem`, a message
//! inlet, a let the box does not have).

use super::*;
use crate::lower::*;
use pdlang_front::ids::OutletIdx;
use pdlang_front::pdparse::CompatMode;

extern "C" {
    fn erff(x: f32) -> f32;
    fn erfcf(x: f32) -> f32;
    fn expm1f(x: f32) -> f32;
    fn log1pf(x: f32) -> f32;
    fn remainderf(x: f32, y: f32) -> f32;
    fn ldexpf(x: f32, e: i32) -> f32;
    fn cbrtf(x: f32) -> f32;
    fn fmodf(x: f32, y: f32) -> f32;
}

fn from_text(text: &str) -> Patch {
    pdlang_front::pdparse::hvcc_mode(
        pdlang_front::pdtree::load_patch_file("reference.pd", text).expect("loads"),
    )
}

/// `sig~ ins[k]` into inlet k of `expr~ <body>`, its outlet `outlet` into `dac~` left (hvcc mode).
fn patch(body: &str, ins: &[f32], outlet: OutletIdx) -> Patch {
    let mut t = String::from("#N canvas 0 0 900 700 10;\n");
    for (k, v) in ins.iter().enumerate() {
        t.push_str(&format!("#X obj {} 20 sig~ {};\n", 20 + 80 * k, v));
    }
    let e = ins.len();
    t.push_str(&format!("#X obj 20 100 expr~ {};\n", body));
    t.push_str("#X obj 20 200 dac~;\n");
    for k in 0..ins.len() {
        // Only the inlets the box has (hvcc: its largest variable index).
        let max = (1..=ins.len())
            .filter(|n| body.contains(&format!("$v{}", n)) || body.contains(&format!("$f{}", n)))
            .max()
            .unwrap_or(1);
        if k < max {
            t.push_str(&format!("#X connect {} 0 {} {};\n", k, e, k));
        }
    }
    t.push_str(&format!("#X connect {} {} {} 0;\n", e, outlet, e + 1));
    from_text(&t)
}

/// The first left-channel sample of one 64-sample block (every input is a constant `sig~`).
fn render1(p: &Patch) -> f32 {
    render_lr(p).0
}

/// The first (left, right) samples of one 64-sample block; every sample of a channel must be the same.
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

fn eval(body: &str, ins: &[f32]) -> f32 {
    render1(&patch(body, ins, OutletIdx::new(0)))
}

fn refusal(p: &Patch) -> String {
    let ctx = Context::create();
    let r = build_module_from_graph(&ctx, "m", p).map(|_| ());
    match r {
        Ok(_) => panic!("lowers, expected a refusal"),
        Err(e) => e.into_text(),
    }
}

/// C's `(int) x` as x86 (`cvttss2si`) computes it.
fn ci(x: f32) -> i32 {
    if (-2147483648.0..2147483648.0).contains(&x) {
        x as i32
    } else {
        i32::MIN
    }
}

fn b(c: bool) -> f32 {
    if c {
        1.0
    } else {
        0.0
    }
}

/// hvcc's `__hv_modulo_f`: m = fmodf(a, b); m < 0 ? rintf(m) : floorf(m).
fn hv_mod(a: f32, b: f32) -> f32 {
    let m = unsafe { fmodf(a, b) };
    if m < 0.0 {
        m.round_ties_even()
    } else {
        m.floor()
    }
}

/// hvcc's `__hv_cast_fi_expr` (`int` / `trunc`).
fn hv_int(x: f32) -> f32 {
    if x < 0.0 {
        x.round_ties_even()
    } else if x > 0.0 {
        x.floor()
    } else {
        0.0
    }
}

fn check(body: &str, ins: &[f32], want: f32) {
    let got = eval(body, ins);
    assert_eq!(
        got.to_bits(),
        want.to_bits(),
        "expr~ {} on {:?}: got {} want {}",
        body,
        ins,
        got,
        want
    );
}

const A: f32 = 6.5;
const B: f32 = -2.25;
const C: f32 = 3.0;

#[test]
fn every_operator_level_of_the_hvcc_signal_profile() {
    let i = [A, B, C];
    // 11 (* / %) over 10 (+ -), left associative.
    check("$v1 + $v2 * $v3", &i, A + B * C);
    check("$v1 - $v2 - $v3", &i, (A - B) - C);
    check("$v1 / $v2 % $v3", &i, hv_mod(A / B, C));
    check("$v1 * $v2 / $v3", &i, (A * B) / C);
    // 10 over 9 (<< >>).
    check("$v3 << 1 + 1", &i, (3i32 << 2) as f32);
    check("$v1 >> 1 - 0", &i, (ci(A) >> 1) as f32);
    // 9 over 8 (< >).
    check("$v1 < $v3 << 2", &i, b(A < 12.0));
    check("$v1 > $v3 >> 1", &i, b(A > 1.0));
    // 8 over 7 (<= >=): hvcc's PEG gives `<` its own, tighter level (C would read `(a <= b) < c`).
    check("$v1 <= $v2 < $v3", &i, b(A <= b(B < C)));
    check("$v1 >= $v2 > $v3", &i, b(A >= b(B > C)));
    // 7 over 6 (== !=).
    check("$v3 == $v1 >= $v2", &i, b(C == b(A >= B)));
    check("$v3 != $v1 <= $v2", &i, b(C != b(A <= B)));
    // 6 over 5 (&), 5 over 4 (^), 4 over 3 (|).
    check("$v3 & 6 == 6", &i, 1.0); // 3 & (6 == 6); (3 & 6) == 6 would be 0
    check("$v3 ^ 1 & 2", &i, 3.0); // 3 ^ (1 & 2); (3 ^ 1) & 2 would be 2
    check("$v3 | 4 ^ 6", &i, 3.0); // 3 | (4 ^ 6) = 3 | 2; (3 | 4) ^ 6 would be 1
                                   // 3 over 2 (&&), 2 over 1 (||).
    check("$v3 && 0 | 0", &i, 0.0);
    check("$v2 || 0 && 0", &i, 1.0);
    check("0 || $v3 && $v2", &i, 1.0);
    // Unary binds tightest; `-x` is `0.0f - x` (so -(+0) = +0, not -0).
    check("-$v1 * 2", &i, (0.0 - A) * 2.0);
    check("!$v2 + 1", &i, 1.0);
    check("!($v2 - $v2) * 3", &i, 3.0);
    check("~$v3 * 2", &i, (!3i32) as f32 * 2.0);
    check("-$v1", &[0.0], 0.0);
    // Parentheses, a literal int and a literal with a dot (each converted to float).
    check("($v1 + 0.1) * (2 - $v2)", &i, (A + 0.1f32) * (2.0 - B));
    check("16777217 + $v1 * 0", &[1.0], 16777216.0);
}

#[test]
fn the_c_semantics_hvcc_compiles() {
    // `/` by zero is 0; `%` truncates its fmodf result (rint below zero, floor above).
    check("$v1 / $v2", &[A, 0.0], 0.0);
    check("$v1 % $v2", &[-7.1, 2.0], hv_mod(-7.1, 2.0));
    check("$v1 % $v2", &[7.6, 3.0], hv_mod(7.6, 3.0));
    // C's (int) of a NaN / an out-of-range value is x86's INT_MIN: ~INT_MIN = INT_MAX.
    check("~ sqrt(0 - $v1)", &[1.0], (!i32::MIN) as f32);
    check("$v1 | 0", &[3.0e9], i32::MIN as f32);
    // A shift count is taken mod 32 (x86); `>>` of a negative int is arithmetic.
    check("1 << $v1", &[33.0], 2.0);
    check("$v1 >> 1", &[-7.5], (-7i32 >> 1) as f32);
    // `&&` / `||` / `!` / `if` test a float for truth: NaN is true.
    check("sqrt(0 - $v1) && 1", &[1.0], 1.0);
    check("if(sqrt(0 - $v1) \\, 5 \\, 6)", &[1.0], 5.0);
    check("!sqrt(0 - $v1)", &[1.0], 0.0);
    // Comparisons are ordered (false on NaN) except `!=`.
    check("sqrt(0 - $v1) == sqrt(0 - $v1)", &[1.0], 0.0);
    check("sqrt(0 - $v1) != sqrt(0 - $v1)", &[1.0], 1.0);
    check("sqrt(0 - $v1) < 1", &[1.0], 0.0);
}

#[test]
fn every_function_of_hvcc_expr_tilde() {
    let x = 0.675f32;
    let y = 2.7f32;
    let one = |f: &str, v: f32, want: f32| check(&format!("{}($v1)", f), &[v], want);
    one("abs", -y, y.abs());
    one("acos", x, x.acos());
    one("acosh", y, y.acosh());
    one("asin", x, x.asin());
    one("asinh", y, y.asinh());
    one("atan", y, y.atan());
    one("atanh", x, x.atanh());
    one("cbrt", -y, unsafe { cbrtf(-y) });
    one("ceil", -y, (-y).ceil());
    one("cos", y, y.cos());
    one("cosh", y, y.cosh());
    one("erf", x, unsafe { erff(x) });
    one("erfc", x, unsafe { erfcf(x) });
    one("exp", y, y.exp());
    one("expm1", x, unsafe { expm1f(x) });
    one("float", -y, -y);
    one("floor", -y, (-y).floor());
    one("imodf", -y, (-y).trunc());
    one("int", -y, hv_int(-y));
    one("int", y, hv_int(y));
    one("trunc", -2.5, hv_int(-2.5));
    one("ln", y, y.ln());
    one("log", y, y.ln());
    one("log10", y, y.log10());
    one("log1p", x, unsafe { log1pf(x) });
    one("modf", -y, unsafe { fmodf(-y, 1.0) });
    one("rint", 2.5, 2.0);
    one("nearbyint", 3.5, 4.0);
    one("round", -2.5, -3.0);
    one("sin", y, y.sin());
    one("sinh", y, y.sinh());
    one("sqrt", y, y.sqrt());
    one("tan", y, y.tan());
    one("tanh", x, x.tanh());
    one("isnan", y, 0.0);
    one("isinf", y, 0.0);
    one("finite", y, 1.0);
    check("isnan(sqrt(0 - $v1))", &[1.0], 1.0);
    check("isinf(0 - exp($v1))", &[100.0], 1.0);
    check("finite(exp($v1))", &[100.0], 0.0);
    // fact: (int) x, 1 for n <= 1, inf above 34, else the f32 product n * (n-1) * ... in hvcc's loop order.
    let fact = |n: i32| {
        let mut f = 1.0f32;
        let mut i = n;
        while i > 1 {
            f *= i as f32;
            i -= 1;
        }
        f
    };
    one("fact", 6.9, 720.0);
    one("fact", 34.0, fact(34));
    one("fact", 35.0, f32::INFINITY);
    one("fact", -5.0, 1.0);
    one("fact", 3.0e9, 1.0);
    let two =
        |f: &str, a: f32, c: f32, want: f32| check(&format!("{}($v1 \\, $v2)", f), &[a, c], want);
    two("atan2", y, -x, y.atan2(-x));
    two("copysign", y, -1.0, -y);
    two("fmod", -y, 0.75, unsafe { fmodf(-y, 0.75) });
    two("ldexp", y, 3.9, unsafe { ldexpf(y, 3) });
    two("max", y, -x, y.max(-x));
    two("min", y, -x, y.min(-x));
    two("pow", y, 1.5, y.powf(1.5));
    two("remainder", y, 2.0, unsafe { remainderf(y, 2.0) });
    check("if($v1 \\, $v2 \\, $v3)", &[0.0, 4.0, 5.0], 5.0);
    check("if($v1 \\, $v2 \\, $v3)", &[-0.5, 4.0, 5.0], 4.0);
}

#[test]
fn v_and_f_inlets_are_signal_buffers_and_outlet_j_is_expression_j() {
    // `$fN` reads inlet N's signal buffer exactly as `$vN` does.
    check("$v1 + $f2 * 10", &[1.5, 2.0], 21.5);
    check("$f1 - $v2", &[1.5, 2.0], -0.5);
    // An unconnected inlet is hvcc's zero buffer.
    let p = from_text(
        "#N canvas 0 0 900 700 10;\n#X obj 20 20 sig~ 4;\n#X obj 20 100 expr~ $v1 * 2 + $v3;\n#X obj 20 200 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
    );
    assert_eq!(render1(&p), 8.0);
    // Outlet j carries expression j (pd2hv does not reverse expr~'s split, unlike control expr).
    for (j, want) in [(0, 7.0f32), (1, 2.25), (2, 3.5 + 1.25 / 8.0)] {
        let p = patch(
            "$v1 * 2 \\; $v1 - $v2 \\; max($v1 \\, $v2) + $v2 / 8",
            &[3.5, 1.25],
            OutletIdx::new(j),
        );
        assert_eq!(render1(&p), want, "outlet {}", j);
    }
}

#[test]
fn two_outlets_of_one_box_keep_their_own_values() {
    // Two outlets of one box into the two dac~ channels: each outlet has its own memo key (outlet 1 must not read
    // outlet 0's value from the per-sample memo).
    let p = from_text(
        "#N canvas 0 0 900 700 10;\n#X obj 20 20 sig~ 3;\n#X obj 20 100 expr~ $v1 + 1 \\; $v1 * 10;\n\
         #X obj 20 200 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 2 1;\n",
    );
    assert_eq!(render_lr(&p), (4.0, 30.0));
}

#[test]
fn refusals_name_their_cause() {
    // The pd modes lower a box Pd accepts (no refusal); they refuse a signal into a `$f` control inlet by name in
    // the lowering (the class check passes the box), and `$f1` in the lowering and in the class check.
    let body = "$v1 * 2";
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let mut p = patch(body, &[1.0], OutletIdx::new(0));
        p.compat = mode;
        assert_eq!(render1(&p), 2.0, "{:?}", mode);
        pdlang_control::control::check_lowered_classes(&p)
            .unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        let mut p = patch("$v1 * $f2", &[1.0, 2.0], OutletIdx::new(0));
        p.compat = mode;
        let e = refusal(&p);
        assert!(
            e.contains(sigexpr::EXPR_SIG_PD_CONTROL_INLET),
            "{:?}: {}",
            mode,
            e
        );
        pdlang_control::control::check_lowered_classes(&p)
            .unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        let mut p = patch("$f1 + $v2", &[1.0, 2.0], OutletIdx::new(0));
        p.compat = mode;
        let e = refusal(&p);
        assert!(
            e.contains(sigexpr::EXPR_SIG_PD_MAIN_CONTROL),
            "{:?}: {}",
            mode,
            e
        );
        let e = pdlang_control::control::check_lowered_classes(&p).unwrap_err();
        assert!(
            e.text().contains(sigexpr::EXPR_SIG_PD_MAIN_CONTROL),
            "{:?}: {}",
            mode,
            e
        );
    }
    let e = refusal(&patch("$v1 + $i2", &[1.0, 2.0], OutletIdx::new(0)));
    assert!(
        e.contains("`$i` variables are not supported in an `expr~`"),
        "{}",
        e
    );
    assert!(e.contains("[expr-at "), "{}", e);
    let e = refusal(&patch("drem($v1 \\, 2)", &[1.0], OutletIdx::new(0)));
    assert!(e.contains("`drem` is not supported in an `expr~`"), "{}", e);
    let e = refusal(&patch("$v1 * 2", &[1.0], OutletIdx::new(1)));
    assert!(e.contains("outlet 1 is connected"), "{}", e);
    let e = refusal(&from_text(
        "#N canvas 0 0 900 700 10;\n#X obj 20 20 sig~ 4;\n#X obj 20 100 expr~ $v1 * 2;\n#X obj 20 200 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 0 0 1 1;\n#X connect 1 0 2 0;\n",
    ));
    assert!(e.contains("inlet 1 is connected"), "{}", e);
    // A message into an inlet: hvcc's C generator fails.
    let path = format!(
        "{}/crates/pdlang-codegen/testdata/sigexpr/probes/p137_msginlet.pd",
        concat!(env!("CARGO_MANIFEST_DIR"), "/../..")
    );
    let text = std::fs::read_to_string(&path).expect("probe");
    let p = pdlang_front::pdparse::hvcc_mode(
        pdlang_front::pdtree::load_patch_file(&path, &text).expect("loads"),
    );
    let e = refusal(&p);
    assert!(e.contains(sigexpr::EXPR_SIG_MESSAGE_REFUSAL), "{}", e);
    assert!(e.contains("inlet 1"), "{}", e);
    // `fexpr~` is refused in hvcc mode with this text; the pd modes lower it.
    for mode in [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang] {
        let mut p = from_text(
            "#N canvas 0 0 900 700 10;\n#X obj 20 20 sig~ 4;\n#X obj 20 100 fexpr~ $x1 * 2;\n#X obj 20 200 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        );
        p.compat = mode;
        if mode == CompatMode::Hvcc {
            let e = refusal(&p);
            assert!(e.contains("is driven by `fexpr~`"), "{:?}: {}", mode, e);
        } else {
            let ctx = Context::create();
            build_module_from_graph(&ctx, "m", &p)
                .unwrap_or_else(|e| panic!("{:?}: fexpr~ lowers: {}", mode, e));
        }
    }
}

#[test]
fn the_fact_table_is_hvccs_loop() {
    let t = fact_table();
    assert_eq!(t[2], 2.0);
    assert_eq!(t[10], 3628800.0);
    assert_eq!(t[34].to_bits(), {
        let mut f = 1.0f32;
        for i in (2..=34).rev() {
            f *= i as f32;
        }
        f.to_bits()
    });
}
