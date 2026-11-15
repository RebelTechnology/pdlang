//! Cycle 157 (w4-tests2, M8 O6): unit tests of src/lower/sigexpr.rs's run-time control-expression emitters.
//!
//! `emit_ctl_expr` (hvcc mode) is documented to compute exactly `cfold::eval_rt` (the run-time control queue's
//! reference machine, docs/DESIGN-parser.md "control expr at run time": int `+ - *` wrap, int `/` `%` by 0 give 0,
//! `INT_MIN / -1` INT_MIN and `INT_MIN % -1` 0, float -> int out of range or NaN INT_MIN, a shift count mod 32), and
//! `emit_pd_ctl_expr` (libpd / pdlang mode) exactly `pdfold::eval_rt` (Pd's x_vexp: `LONG_MIN / -1` LONG_MIN,
//! `x % -1` 0). Each expression is JIT-compiled alone as `float f(float, float, float)` and run on a grid of inputs
//! (signed zeros, halves, int-range edges, NaN, infinities); its bits must equal the reference machine's. A libm call
//! the JIT makes is the image's glibc, the reference's is Rust's: for the expressions that call one, a 1-ulp
//! difference is allowed (AGENTS.md section 6, "a unit test's expected value for a libm call"). A few C cases are
//! also pinned to hand-computed values, so the comparison cannot pass by both sides sharing a mistake.

use super::*;
use crate::lower::*;
use pdlang_front::expr::{cfold, pdfold};

type F3 = unsafe extern "C" fn(f32, f32, f32) -> f32;

/// The grid each expression is run on (every pair as ($1, $2), with $3 one of three values).
const GRID: [f32; 20] = [
    0.0,
    -0.0,
    1.0,
    -1.0,
    2.5,
    -2.5,
    3.0,
    7.0,
    -7.0,
    0.5,
    31.0,
    33.0,
    1e10,
    -1e10,
    2147483648.0,
    -2147483648.0,
    16777217.0,
    f32::NAN,
    f32::INFINITY,
    f32::NEG_INFINITY,
];

/// One expression box's first expression (Profile::Control).
fn parse(text: &str) -> Ex {
    let atoms: Vec<String> = text.split(' ').map(|s| s.to_string()).collect();
    let mut b = expr::parse_box(&atoms, Profile::Control)
        .unwrap_or_else(|e| panic!("{}: parses: {:?}", text, e));
    b.exprs.remove(0)
}

/// `e` emitted by `emit` into a fresh module as `f`, JIT-compiled, run on every grid point: (inputs, output) pairs.
fn jit_run(e: &Ex, pd: bool) -> Vec<([f32; 3], f32)> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    let ctx = Context::create();
    let m = ctx.create_module("x");
    let b = ctx.create_builder();
    let f32t = ctx.f32_type();
    let fty = f32t.fn_type(&[f32t.into(), f32t.into(), f32t.into()], false);
    let f = m.add_function("f", fty, None);
    b.position_at_end(ctx.append_basic_block(f, "entry"));
    let args: Vec<FloatValue> = (0..3)
        .map(|k| f.get_nth_param(k).unwrap().into_float_value())
        .collect();
    let v = if pd {
        emit_pd_ctl_expr(e, &args, &m, &b)
    } else {
        emit_ctl_expr(e, &args, &m, &b)
    };
    b.build_return(Some(&v)).unwrap();
    m.verify().unwrap_or_else(|s| panic!("verifies: {}", s));
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    let func = unsafe { ee.get_function::<F3>("f") }.expect("f");
    let mut out = Vec::new();
    for x in GRID {
        for y in GRID {
            for z in [0.0f32, -3.0, f32::NAN] {
                let a = [x, y, z];
                out.push((a, unsafe { func.call(x, y, z) }));
            }
        }
    }
    out
}

/// The ulps between two finite floats of one sign (u32::MAX otherwise).
fn ulps(a: f32, b: f32) -> u32 {
    if !a.is_finite() || !b.is_finite() || (a.is_sign_negative() != b.is_sign_negative() && a != b)
    {
        return u32::MAX;
    }
    (a.to_bits() as i64 - b.to_bits() as i64).unsigned_abs() as u32
}

/// Compare every grid output of `text` with the reference machine `rf`; `libm`: the expression calls libm. Err = the
/// plan-time check refuses the expression (it never reaches the emitter).
fn check(text: &str, pd: bool, libm: bool) -> Result<usize, String> {
    let e = parse(text);
    let ok = if pd {
        pdfold::check(std::slice::from_ref(&e)).and_then(|_| pdfold::check_rt(&e))
    } else {
        cfold::check_rt(&e)
    };
    if let Err(x) = ok {
        return Err(format!("{}: {}", text, x.msg));
    }
    let rf: fn(&Ex, &[f32]) -> f32 = if pd { pdfold::eval_rt } else { cfold::eval_rt };
    let mut bad = Vec::new();
    let runs = jit_run(&e, pd);
    for (a, got) in &runs {
        let want = rf(&e, a);
        let same = got.to_bits() == want.to_bits() || (got.is_nan() && want.is_nan());
        let near = libm && ulps(*got, want) <= 1;
        // cfold::eval_rt's doc: maxnum / minnum of a +0 / -0 pair and copysign's NaN sign source are the target's
        let sign_free = ["max(", "min(", "copysign("]
            .iter()
            .any(|p| text.starts_with(p))
            && got.abs().to_bits() == want.abs().to_bits();
        let near = near || sign_free;
        if !same && !near {
            bad.push(format!(
                "{:?}: jit {} ({:#x}) ref {} ({:#x})",
                a,
                got,
                got.to_bits(),
                want,
                want.to_bits()
            ));
        }
    }
    assert!(
        bad.is_empty(),
        "{} ({}): {} of {} differ, first: {}",
        text,
        if pd { "pd" } else { "hvcc" },
        bad.len(),
        runs.len(),
        bad[..bad.len().min(5)].join("; ")
    );
    Ok(runs.len())
}

/// Run every expression; returns (grid runs, the refused ones' messages).
fn check_all(exact: &[&str], libm: &[&str], pd: bool) -> (usize, Vec<String>) {
    let (mut n, mut refused) = (0, Vec::new());
    for (t, l) in exact
        .iter()
        .map(|t| (t, false))
        .chain(libm.iter().map(|t| (t, true)))
    {
        match check(t, pd, l) {
            Ok(k) => n += k,
            Err(e) => refused.push(e),
        }
    }
    (n, refused)
}

/// hvcc mode: every operator and function of `CEm::ev`, in each C type it takes (int, float, double).
#[test]
fn hvcc_ctl_expr_jit_matches_eval_rt() {
    let exact = [
        // int and float arithmetic, C's usual conversions (a double literal makes the operation double)
        "$f1 + $f2",
        "$f1 - $f2 * $f3",
        "$f1 / $f2",
        "$f1 * 2.5",
        "$f1 + 1.5 / $f2",
        "$i1 + 1.5",
        "$i1 + $f2",
        "$i1 + $i2",
        "$i1 - $i2",
        "$i1 * $i2",
        "$i1 / $i2",
        "$i1 % $i2",
        "$i1 << $i2",
        "$i1 >> $i2",
        "$i1 & $i2",
        "$i1 | $i2",
        "$i1 ^ $i2",
        "~$i1",
        "~$f1",
        "-$i1",
        "-$f1",
        "-($f1 * 2.5)",
        "!$f1",
        "!$i1",
        "!($f1 * 2.5)",
        "$f1 && $i2",
        "$f1 || $f2",
        "($f1 * 2.5) && $i2",
        // comparisons in each type
        "$f1 == $f2",
        "$f1 != $f2",
        "$f1 < $f2",
        "$f1 > $f2",
        "$f1 <= $f2",
        "$f1 >= $f2",
        "$i1 == $i2",
        "$i1 != $i2",
        "$i1 < $i2",
        "$i1 > $i2",
        "$i1 <= $i2",
        "$i1 >= $i2",
        "$f1 < 2.5",
        "$f1 * 2.5 >= $f2",
        "$i1 == $f2",
        // the selection: int, float, double arms
        "if($f1, $i2, $i2 + 1)",
        "if($i1, $f2, $f3)",
        "if($f1, 2.5, $f2)",
        // the classifiers and conversions
        "isnan($f1)",
        "isinf($f1)",
        "finite($f1)",
        "isnan($f1 * 2.5)",
        "int($f1)",
        "int($f1 * 2.5)",
        "float($i1)",
        "trunc($f1)",
        "trunc($f1 * 2.5)",
        "trunc($i1)",
        "nearbyint($f1)",
        "nearbyint($f1 * 2.5)",
        // the exact intrinsics
        "abs($f1)",
        "sqrt($f1)",
        "floor($f1)",
        "ceil($f1)",
        "rint($f1)",
        "round($f1)",
        "imodf($f1)",
        "copysign($f1, $f2)",
        "max($f1, $f2)",
        "min($f1, $f2)",
        "fact($f1)",
    ];
    let libm = [
        "drem($f1, $f2)",
        "ldexp($f1, $i2)",
        "modf($f1)",
        "fmod($f1, $f2)",
        "remainder($f1, $f2)",
        "pow($f1, $f2)",
        "atan2($f1, $f2)",
        "ln($f1)",
        "log($f1)",
        "log10($f1)",
        "sin($f1)",
        "exp($f1)",
        "tanh($f1)",
    ];
    let (n, refused) = check_all(&exact, &libm, false);
    // C's `~` takes an int: refused at plan time, never emitted
    assert_eq!(
        refused,
        vec![
            "~$f1: `~` needs int operands in C, this one is a float (hvcc's C build of the expr fails)"
                .to_string()
        ]
    );
    assert!(n > 50_000, "{} runs", n);
}

/// The C cases the reference machine defines, pinned by hand (hvcc mode, cfold::eval_rt's doc).
#[test]
fn hvcc_ctl_expr_c_cases_by_hand() {
    let run = |t: &str, a: [f32; 3]| -> f32 {
        let e = parse(t);
        let r = jit_run(&e, false);
        r.iter()
            .find(|(x, _)| {
                x[0].to_bits() == a[0].to_bits()
                    && x[1].to_bits() == a[1].to_bits()
                    && x[2].to_bits() == a[2].to_bits()
            })
            .map(|p| p.1)
            .expect("grid point")
    };
    let imin = -2147483648.0f32;
    // int / and % by 0 give 0; INT_MIN / -1 = INT_MIN, INT_MIN % -1 = 0; 7 / -1 = -7
    assert_eq!(run("$i1 / $i2", [7.0, 0.0, 0.0]), 0.0);
    assert_eq!(run("$i1 % $i2", [7.0, 0.0, 0.0]), 0.0);
    assert_eq!(run("$i1 / $i2", [imin, -1.0, 0.0]), imin);
    assert_eq!(run("$i1 % $i2", [imin, -1.0, 0.0]), 0.0);
    assert_eq!(run("$i1 / $i2", [7.0, -1.0, 0.0]), -7.0);
    assert_eq!(run("$i1 % $i2", [-7.0, 3.0, 0.0]), -1.0);
    // (int) of NaN / out of range / -2.5: INT_MIN, INT_MIN, -2
    assert_eq!(run("int($f1)", [f32::NAN, 0.0, 0.0]), imin);
    assert_eq!(run("int($f1)", [2147483648.0, 0.0, 0.0]), imin);
    assert_eq!(run("int($f1)", [-2.5, 0.0, 0.0]), -2.0);
    assert_eq!(run("int($f1 * 2.5)", [1e10, 0.0, 0.0]), imin);
    // shift count mod 32: 1 << 33 = 2; 7 >> 33 = 3 (arithmetic); -7 >> 1 = -4
    assert_eq!(run("$i1 << $i2", [1.0, 33.0, 0.0]), 2.0);
    assert_eq!(run("$i1 >> $i2", [7.0, 33.0, 0.0]), 3.0);
    assert_eq!(run("$i1 >> $i2", [-7.0, 1.0, 0.0]), -4.0);
    // INT_MIN * -1 wraps to INT_MIN; -INT_MIN too
    assert_eq!(run("$i1 * $i2", [imin, -1.0, 0.0]), imin);
    assert_eq!(run("-$i1", [imin, 0.0, 0.0]), imin);
    // a NaN is true; the comparisons are ordered (NaN == NaN is 0, != is 1)
    assert_eq!(run("!$f1", [f32::NAN, 0.0, 0.0]), 0.0);
    assert_eq!(run("$f1 == $f2", [f32::NAN, f32::NAN, 0.0]), 0.0);
    assert_eq!(run("$f1 != $f2", [f32::NAN, f32::NAN, 0.0]), 1.0);
    assert_eq!(run("if($f1, $f2, $f3)", [f32::NAN, 2.5, -3.0]), 2.5);
    // 2.5 * $f1 is a double: 16777217 survives in double before the final float conversion
    assert_eq!(run("$f1 * 2.5 - $f1 * 2.5", [16777217.0, 0.0, 0.0]), 0.0);
    assert_eq!(run("fact($f1)", [3.0, 0.0, 0.0]), 6.0);
}

/// libpd / pdlang mode: `PEm`'s int (`long`) and float paths through `emit_pd_ctl_expr`.
#[test]
fn pd_ctl_expr_jit_matches_eval_rt() {
    let exact = [
        "$f1 + $f2",
        "$f1 - $f2 * $f3",
        "$f1 / $f2",
        "$i1 + $i2",
        "$i1 - $i2",
        "$i1 * $i2",
        "$i1 / $i2",
        "$i1 % $i2",
        "$i1 << $i2",
        "$i1 >> $i2",
        "$i1 & $i2",
        "$i1 | $i2",
        "$i1 ^ $i2",
        "$i1 + $f2",
        "$f1 + $i2",
        "~$i1",
        "~$f1",
        "-$i1",
        "-$f1",
        "!$i1",
        "!$f1",
        "$f1 && $i2",
        "$i1 || $i2",
        "$f1 == $f2",
        "$f1 != $f2",
        "$f1 < $f2",
        "$f1 > $f2",
        "$f1 <= $f2",
        "$f1 >= $f2",
        "$i1 == $i2",
        "$i1 < $i2",
        "$i1 >= $f2",
        "$i1 != $i2",
        "$i1 > $i2",
        "$i1 <= $i2",
        "$i1 % $f2",
        "int($i1)",
        "isinf($i1)",
        "finite($i1)",
        "$f1 % $f2",
        "if($f1, $f2, $f3)",
        "if($i1, $i2, $i3)",
        "int($f1)",
        "rint($f1)",
        "float($i1)",
        "abs($f1)",
        "abs($i1)",
        "max($f1, $f2)",
        "min($f1, $f2)",
        "max($i1, $i2)",
        "min($i1, $f2)",
        "sqrt($f1)",
        "floor($f1)",
        "ceil($f1)",
        "isnan($f1)",
        "isinf($f1)",
        "finite($f1)",
        "fact($f1)",
    ];
    let libm = [
        "pow($f1, $f2)",
        "fmod($f1, $f2)",
        "atan2($f1, $f2)",
        "ln($f1)",
        "log10($f1)",
        "exp($f1)",
        "sin($f1)",
        "tanh($f1)",
        "ldexp($f1, $i2)",
        "drem($f1, $f2)",
        "copysign($f1, $f2)",
        "imodf($f1)",
        "modf($f1)",
        "trunc($f1)",
        "round($f1)",
        "nearbyint($f1)",
    ];
    let (n, refused) = check_all(&exact, &libm, true);
    // Pd 0.56's expr has no `drem` (x_vexp_fun.c): refused at plan time, never emitted
    assert_eq!(
        refused,
        vec!["drem($f1, $f2): vanilla Pd 0.56's expr has no function `drem` (the box fails to create in Pd); use \
              `remainder`"
            .to_string()]
    );
    assert!(n > 50_000, "{} runs", n);
}
