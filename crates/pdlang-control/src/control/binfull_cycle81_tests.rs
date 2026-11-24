//! Cycle 81 (w1-ctlbin, BACKLOG B78 BF-5 / BF-7 / BF-19): the control binops `+ - * / div mod % pow` and the six
//! comparisons take every creation-arg form hvcc takes (quotes81 K01-K08), and a compile-time NaN folds into a
//! comparison as C does (K09-K12). `min` / `max` keep their refusals (B41).

use super::*;
use crate::pdparse::parse_patch_hvcc as parse_patch;

fn plan(pd: &str) -> Result<Option<ControlPlan>, String> {
    ControlPlan::build(&parse_patch(pd).expect("parses"))
}

fn prints(p: &ControlPlan) -> Vec<String> {
    p.all_ops()
        .map(|o| match o {
            CtlOp::Print { label, atoms } => {
                let a: Vec<String> = atoms
                    .iter()
                    .map(|x| match x {
                        MAtom::F(v) => format!("{}", v),
                        other => format!("{:?}", other),
                    })
                    .collect();
                format!("{}: {}", label, a.join(" "))
            }
            other => panic!("not a print: {:?}", other),
        })
        .collect()
}

/// `[<obj>]` fed 7 at loadbang, printed (the f74_*12 / f74_*13 probe shape).
fn one(obj: &str) -> String {
    format!(
        "#N canvas 0 0 900 700 10;\n#X obj 20 20 {};\n#X obj 150 20 print o0;\n#X obj 280 20 loadbang;\n\
         #X msg 410 20 7;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 0 0 0;\n",
        obj
    )
}

/// `10 -> [* 1e+38] -> [t f f] -> [-] (inf - inf) -> <consumer> -> print` (the f75_*29 probe shape).
fn nan_into(consumer: &str) -> String {
    format!(
        "#N canvas 0 0 900 700 10;\n#X obj 20 20 * 1e+38;\n#X obj 150 20 t f f;\n#X obj 280 20 -;\n\
         #X obj 410 20 {};\n#X obj 540 20 print o0;\n#X obj 670 20 loadbang;\n#X msg 20 70 10;\n\
         #X connect 0 0 1 0;\n#X connect 1 1 2 1;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
         #X connect 3 0 4 0;\n#X connect 5 0 6 0;\n#X connect 6 0 0 0;\n",
        consumer
    )
}

fn out(pd: &str) -> Vec<String> {
    prints(&plan(pd).expect("lowers").expect("has control"))
}

const ARG_OPS: [&str; 13] = [
    "+", "-", "*", "/", "mod", "%", "pow", ">", "<", ">=", "<=", "==", "!=",
];

/// BF-7: args after the first are dropped (K03 / K04; `div`: K07, only `$1`).
#[test]
fn bf7_extra_args_are_dropped() {
    for op in ARG_OPS.iter().chain(["div"].iter()) {
        let two = out(&one(&format!("{} 2 9", op)));
        let first = out(&one(&format!("{} 2", op)));
        assert_eq!(two, first, "`{} 2 9` != `{} 2`", op, op);
    }
    // The values hvcc's tables give (binop_*.md / cmp_*.md rows *13).
    assert_eq!(out(&one("+ 2 9")), vec!["o0: 9"]);
    assert_eq!(out(&one("- 2 9")), vec!["o0: 5"]);
    assert_eq!(out(&one("div 2 9")), vec!["o0: 3"]);
    assert_eq!(out(&one("pow 2 9")), vec!["o0: 49"]);
    assert_eq!(out(&one("> 2 9")), vec!["o0: 1"]);
    assert_eq!(out(&one("== 2 9")), vec!["o0: 0"]);
    // A non-number extra arg is dropped too.
    assert_eq!(out(&one("* 2 foo")), vec!["o0: 14"]);
}

/// BF-5: a non-number first arg is k = 0 with hvcc's warning text (K03, K05), as a pdlang warning.
#[test]
fn bf5_symbol_arg_is_zero_with_a_warning() {
    for op in ARG_OPS {
        let p = plan(&one(&format!("{} foo", op)))
            .expect("lowers")
            .expect("has control");
        let zero = plan(&one(&format!("{} 0", op)))
            .expect("lowers")
            .expect("has control");
        assert_eq!(prints(&p), prints(&zero), "`{} foo` != `{} 0`", op, op);
        assert_eq!(
            p.warnings.iter().map(Warning::line).collect::<Vec<_>>(),
            vec![format!(
                "pdlang: warning: control: `{}` (node 0): \"foo\" cannot be resolved to a number. \
                 Defaulting to zero.",
                op
            )],
            "{}",
            op
        );
        assert!(zero.warnings.is_empty(), "{:?}", zero.warnings);
    }
    // `+ foo 3`: arg 0 decides (k = 0), arg 1 is dropped.
    assert_eq!(out(&one("+ foo 3")), vec!["o0: 7"]);
    assert_eq!(out(&one("/ foo")), vec!["o0: 0"]); // (k != 0) ? f/k : 0
}

/// BF-5 applies only where Python's float() raises; `div` / `min` / `max` keep their refusals.
#[test]
fn bf5_scope() {
    let refused =
        "a control binop needs no creation arg or one number (other args are not verified)";
    // `div foo`: hvcc REJECTS it (K08, `__intdiv` cannot convert k): still refused.
    for obj in ["div foo", "min foo", "max foo", "min 2 9", "max 2 9"] {
        let e = plan(&one(obj)).expect_err(obj);
        assert!(e.contains(refused), "{}: {}", obj, e);
    }
    // Python's float() accepts `1_0` (= 10): not BF-5, never guessed as 0 (pdlang keeps the refusal).
    let e = plan(&one("+ 1_0")).expect_err("1_0");
    assert!(e.contains(refused), "{}", e);
    assert_eq!(py_float_accepts("1_0"), Some(true));
    assert_eq!(py_float_accepts("_1"), Some(false));
    assert_eq!(py_float_accepts("1__0"), Some(false));
    assert_eq!(py_float_accepts("foo"), Some(false));
    assert_eq!(py_float_accepts("inf"), Some(true));
    assert_eq!(py_float_accepts("$1"), None);
    assert_eq!(py_float_accepts("é"), None);
}

/// BF-19: `inf - inf` (NaN) into each comparison folds as C does (K10 / K11): `!=` 1, the other five 0.
#[test]
fn bf19_nan_folds_into_each_comparison() {
    for (cmp, want) in [
        ("> 0", "0"),
        ("< 0", "0"),
        (">= 0", "0"),
        ("<= 0", "0"),
        ("== 0", "0"),
        ("!= 0", "1"),
    ] {
        assert_eq!(
            out(&nan_into(cmp)),
            vec![format!("o0: {}", want)],
            "{}",
            cmp
        );
    }
    // NaN into a comparison's RIGHT inlet (stored as k, K12), then a left float: still C-defined.
    // [t b b] fires right to left: first 10 -> NaN stored as the comparison's k, then 5 OP NaN.
    for (cmp, want) in [("==", "0"), ("!=", "1"), ("<", "0")] {
        let pd = format!(
            "#N canvas 0 0 900 700 10;\n#X obj 20 20 * 1e+38;\n#X obj 150 20 t f f;\n#X obj 280 20 -;\n\
             #X obj 410 20 {};\n#X obj 540 20 print o0;\n#X obj 670 20 loadbang;\n#X msg 20 70 10;\n\
             #X msg 150 70 5;\n#X obj 280 70 t b b;\n\
             #X connect 0 0 1 0;\n#X connect 1 1 2 1;\n#X connect 1 0 2 0;\n#X connect 2 0 3 1;\n\
             #X connect 3 0 4 0;\n#X connect 5 0 8 0;\n#X connect 8 1 6 0;\n#X connect 8 0 7 0;\n\
             #X connect 6 0 0 0;\n#X connect 7 0 3 0;\n",
            cmp
        );
        assert_eq!(out(&pd), vec![format!("o0: {}", want)], "{}", cmp);
    }
}

/// BF-19 scope: a NaN that reaches anything but a comparison stays refused with the unchanged text (mi24's print,
/// `min` / `max` (B41), arithmetic).
#[test]
fn bf19_observable_nan_stays_refused() {
    let nan = "the control binop result Sub(inf, inf) is NaN: its sign / payload is target-defined";
    for consumer in ["min 0", "max 0", "+ 1", "t f"] {
        let e = plan(&nan_into(consumer)).expect_err(consumer);
        assert!(e.contains(nan), "{}: {}", consumer, e);
    }
    // inf - inf straight into the print (f74_mi24).
    let mi24 = "#N canvas 0 0 900 700 10;\n#X obj 20 20 * 1e+38;\n#X obj 150 20 t f f;\n#X obj 280 20 -;\n\
                #X obj 410 20 print o0;\n#X obj 540 20 loadbang;\n#X msg 670 20 10;\n#X connect 0 0 1 0;\n\
                #X connect 1 1 2 1;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n\
                #X connect 5 0 0 0;\n";
    let e = plan(mi24).expect_err("mi24");
    assert!(e.contains(nan), "{}", e);
    // A comparison AND a print on the NaN's outlet: the print would observe it.
    let both = "#N canvas 0 0 900 700 10;\n#X obj 20 20 * 1e+38;\n#X obj 150 20 t f f;\n#X obj 280 20 -;\n\
                #X obj 410 20 > 0;\n#X obj 540 20 print o0;\n#X obj 670 20 loadbang;\n#X msg 20 70 10;\n\
                #X connect 0 0 1 0;\n#X connect 1 1 2 1;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                #X connect 2 0 4 0;\n#X connect 3 0 4 0;\n#X connect 5 0 6 0;\n#X connect 6 0 0 0;\n";
    let e = plan(both).expect_err("both");
    assert!(e.contains(nan), "{}", e);
    // binop_eval (the queue path's and the unops' fold) still refuses every NaN result.
    assert!(binop_eval(BinOp::Sub, f32::INFINITY, f32::INFINITY).is_err());
    assert!(binop_eval_raw(BinOp::Sub, f32::INFINITY, f32::INFINITY)
        .unwrap()
        .is_nan());
    for op in [
        BinOp::Eq,
        BinOp::Neq,
        BinOp::Lt,
        BinOp::Lte,
        BinOp::Gt,
        BinOp::Gte,
    ] {
        assert!(binop_nan_insensitive(op));
        let r = binop_eval(op, f32::NAN, 0.0).unwrap();
        assert_eq!(r, if op == BinOp::Neq { 1.0 } else { 0.0 }, "{:?}", op);
    }
    for op in [
        BinOp::Max,
        BinOp::Min,
        BinOp::Add,
        BinOp::BitAnd,
        BinOp::Shl,
        BinOp::Atan2,
    ] {
        assert!(!binop_nan_insensitive(op), "{:?}", op);
    }
    // inf - inf into atan2 (f76_at35): atan2f(NaN, 1) is a NaN, printed: still refused.
    let e = plan(&nan_into("atan2")).expect_err("at35");
    assert!(e.contains(nan), "{}", e);
}

// ---- checkpoint 2: batch 7 (`& | && || << >>`, `atan2`) ----

/// BF-5 / BF-7 for the batch-7 PdBinopObjects (K02 / K03), with the values of the batch-7 tables (rows 12 / 13).
#[test]
fn batch7_bf5_bf7() {
    for (obj, want) in [
        ("& foo", "0"),
        ("& 2 9", "2"),
        ("| foo", "7"),
        ("| 8 9", "15"),
        ("&& foo", "0"),
        ("&& 2 9", "1"),
        ("|| foo", "1"),
        ("|| 0 9", "1"),
        ("<< foo", "7"),
        ("<< 2 9", "28"),
        (">> foo", "7"),
        (">> 1 9", "3"),
    ] {
        assert_eq!(out(&one(obj)), vec![format!("o0: {}", want)], "{}", obj);
    }
    let p = plan(&one("<< foo")).unwrap().unwrap();
    assert_eq!(p.warnings[0].name, "binop-argument");
    assert_eq!(
        p.warnings.iter().map(Warning::line).collect::<Vec<_>>(),
        vec![
            "pdlang: warning: control: `<<` (node 0): \"foo\" cannot be resolved to a number. \
             Defaulting to zero."
                .to_string()
        ]
    );
    // The shift count UB rule is unchanged (BF-21): still refused.
    for obj in ["<< 32", ">> -1"] {
        let e = plan(&one(obj)).expect_err(obj);
        assert!(
            e.contains("is outside 0..31: undefined in C"),
            "{}: {}",
            obj,
            e
        );
    }
}

/// BF-19: a NaN into `&&` / `||` counts as true (K13: only `== 0.0f` is tested).
#[test]
fn batch7_bf19_logic() {
    assert_eq!(out(&nan_into("&& 1")), vec!["o0: 1"]);
    assert_eq!(out(&nan_into("|| 0")), vec!["o0: 1"]);
    assert_eq!(binop_eval(BinOp::LogAnd, f32::NAN, 0.0).unwrap(), 0.0);
    assert_eq!(binop_eval(BinOp::LogOr, 0.0, f32::NAN).unwrap(), 1.0);
}

/// BF-20: every `atan2` creation arg is ignored (K14: no `$1`), k = 1, no warning; also `inf` / `nan` text, which
/// hvcc never converts. Args hvcc never reads (a binop's args after the first) may be `inf` text too.
#[test]
fn batch7_bf20_atan2_args_and_unread_inf_text() {
    let base = out(&one("atan2"));
    for obj in [
        "atan2 2",
        "atan2 foo",
        "atan2 2 9",
        "atan2 inf",
        "atan2 nan 3",
    ] {
        let p = plan(&one(obj)).expect(obj).expect("has control");
        assert_eq!(prints(&p), base, "{}", obj);
        assert!(p.warnings.is_empty(), "{}: {:?}", obj, p.warnings);
    }
    assert_eq!(out(&one("+ 2 inf")), vec!["o0: 9"]);
    assert_eq!(out(&one("div 2 nan")), vec!["o0: 3"]);
    // B34's text check (pdparse::check_nonfinite_args, run by the graph build): an unread arg passes; the FIRST
    // arg is converted by hvcc (`+ inf`: hv2ir fails, U14) and `min` / `max` are not opened: still refused.
    use crate::pdparse::check_nonfinite_args;
    let chk = |obj: &str| check_nonfinite_args(&parse_patch(&one(obj)).expect("parses"));
    for obj in [
        "+ 2 inf",
        "div 2 nan",
        "atan2 inf",
        "atan2 nan 3",
        "<< 1 -inf",
    ] {
        assert!(chk(obj).is_ok(), "{}: {:?}", obj, chk(obj));
    }
    for obj in ["+ inf", "> nan", "max 2 inf", "min 2 inf"] {
        let e = chk(obj).expect_err(obj);
        assert!(
            e.contains("hvcc cannot convert inf / nan text"),
            "{}: {}",
            obj,
            e
        );
    }
}
