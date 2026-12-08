//! The expr parser (both profiles) and the hvcc control-expr C fold.

use super::cfold::{eval, eval_f32, ty, CTy, CVal};
use super::*;

fn atoms(s: &str) -> Vec<String> {
    s.split(' ')
        .filter(|a| !a.is_empty())
        .map(str::to_string)
        .collect()
}

fn p(s: &str, prof: Profile) -> Result<ExprBox, ExprError> {
    parse_box(&atoms(s), prof)
}

fn sx(s: &str, prof: Profile) -> String {
    let b = p(s, prof).unwrap_or_else(|e| panic!("{:?} on {:?}", e, s));
    b.exprs.iter().map(Ex::sexp).collect::<Vec<_>>().join(" ; ")
}

fn perr(s: &str, prof: Profile) -> ExprError {
    match p(s, prof) {
        Ok(b) => panic!(
            "{:?} parsed: {:?}",
            s,
            b.exprs.iter().map(Ex::sexp).collect::<Vec<_>>()
        ),
        Err(e) => e,
    }
}

const C: Profile = Profile::Control;
const H: Profile = Profile::HvccSignal;

#[test]
fn every_level_binds_tighter_than_the_one_below_it_in_both_profiles() {
    // Adjacent levels low -> high; `a LOW b HIGH c` groups the HIGH op first.
    let c_ladder: &[&[&str]] = &[
        &["||"],
        &["&&"],
        &["|"],
        &["^"],
        &["&"],
        &["==", "!="],
        &["<", "<=", ">", ">="],
        &["<<", ">>"],
        &["+", "-"],
        &["*", "/", "%"],
    ];
    let h_ladder: &[&[&str]] = &[
        &["||"],
        &["&&"],
        &["|"],
        &["^"],
        &["&"],
        &["==", "!="],
        &["<=", ">="],
        &["<", ">"],
        &["<<", ">>"],
        &["+", "-"],
        &["*", "/", "%"],
    ];
    for (prof, ladder) in [(C, c_ladder), (H, h_ladder)] {
        for w in ladder.windows(2) {
            for lo in w[0] {
                for hi in w[1] {
                    assert_eq!(
                        sx(&format!("1 {} 2 {} 3", lo, hi), prof),
                        format!("(1 {} (2 {} 3))", lo, hi),
                        "{:?}: {} below {}",
                        prof,
                        lo,
                        hi
                    );
                    assert_eq!(
                        sx(&format!("1 {} 2 {} 3", hi, lo), prof),
                        format!("((1 {} 2) {} 3)", hi, lo),
                        "{:?}: {} above {}",
                        prof,
                        hi,
                        lo
                    );
                }
            }
            // Each op's level is the table's.
            for o in w[0] {
                let op = BinOp::of(o).unwrap();
                let lv = ladder.iter().position(|l| l.contains(o)).unwrap() as u8 + 1;
                assert_eq!(level(prof, op), lv, "{:?} {}", prof, o);
            }
        }
    }
}

#[test]
fn binary_operators_are_left_associative_and_unary_is_right_recursive() {
    for prof in [C, H] {
        assert_eq!(sx("1 - 2 - 3", prof), "((1 - 2) - 3)");
        assert_eq!(sx("8 / 4 / 2", prof), "((8 / 4) / 2)");
        assert_eq!(sx("1 << 2 >> 3", prof), "((1 << 2) >> 3)");
        assert_eq!(sx("1 == 2 != 3", prof), "((1 == 2) != 3)");
        assert_eq!(sx("1 || 2 || 3", prof), "((1 || 2) || 3)");
        assert_eq!(sx("- ~ ! 1", prof), "(-(~(!1)))");
        assert_eq!(sx("-1 * 2", prof), "((-1) * 2)");
        assert_eq!(sx("(1 - 2) * 3", prof), "((1 - 2) * 3)");
    }
    // Unary `+` is C's only.
    assert_eq!(sx("+$f1", C), "(+$f1)");
    assert!(perr("+$f1", H).msg.contains("expected an operand"));
}

#[test]
fn a_lt_b_le_c_differs_between_the_profiles() {
    // hvcc's expr~ PEG: `<` binds tighter than `<=`; C / Pd: one level, left to right.
    assert_eq!(sx("$f1 < $f2 <= $f3", H), "(($f1 < $f2) <= $f3)");
    assert_eq!(sx("$f1 <= $f2 < $f3", H), "($f1 <= ($f2 < $f3))");
    assert_eq!(sx("$f1 < $f2 <= $f3", C), "(($f1 < $f2) <= $f3)");
    assert_eq!(sx("$f1 <= $f2 < $f3", C), "(($f1 <= $f2) < $f3)");
}

#[test]
fn every_function_name_parses_with_its_arity_and_refuses_another() {
    assert_eq!(FUNCS.len(), 47);
    for (f, n) in FUNCS {
        let args = (1..=*n)
            .map(|k| format!("$f{}", k))
            .collect::<Vec<_>>()
            .join(" \\, ");
        for prof in [C, H] {
            let b = p(&format!("{}({})", f, args), prof).unwrap();
            assert_eq!(b.inlets, *n);
            match &b.exprs[0] {
                Ex::Call { f: g, args, .. } => {
                    assert_eq!(g, f);
                    assert_eq!(args.len(), *n);
                }
                e => panic!("{:?}", e),
            }
            let more = format!("{}({} \\, 1)", f, args);
            let e = perr(&more, prof);
            assert!(e.msg.contains(&format!("`{}` takes {}", f, n)), "{}", e.msg);
            assert_eq!(e.loc, Some(Loc { atom: 0, off: 0 }));
        }
    }
    let e = perr("sinf($f1)", C);
    assert_eq!(e.msg, "unknown expr function `sinf`");
}

#[test]
fn numbers_follow_each_profiles_literal_rules() {
    let lit = |s: &str, prof| match &p(s, prof).unwrap().exprs[0] {
        Ex::Num { lit, .. } => *lit,
        e => panic!("{:?}", e),
    };
    assert_eq!(lit("2", C), Lit::Int(2));
    assert_eq!(lit("2.5", C), Lit::Dbl(2.5));
    assert_eq!(lit("2.", C), Lit::Dbl(2.0));
    assert_eq!(lit(".5", C), Lit::Dbl(0.5));
    assert_eq!(lit("1e3", C), Lit::Dbl(1000.0));
    assert_eq!(lit("1.5e-2", C), Lit::Dbl(0.015));
    assert_eq!(lit("0x1F", C), Lit::Int(31));
    assert_eq!(lit("010", C), Lit::Int(8));
    assert_eq!(lit("2147483647", C), Lit::Int(i32::MAX));
    assert_eq!(lit("2.3", H), Lit::Dbl(2.3));
    assert_eq!(lit("7", H), Lit::Int(7));
    for bad in ["1e3", "2.", ".5", "0x10"] {
        let e = perr(bad, H);
        assert!(e.msg.contains("hvcc's expr~ grammar takes"), "{}", e.msg);
    }
    assert!(perr("2147483648", C).msg.contains("larger than INT_MAX"));
    assert!(perr("1.5f", C).msg.contains("suffix"));
    assert!(perr("08", C).msg.contains("not a C integer literal"));
}

#[test]
fn variables_set_the_inlet_count_and_the_feature_gates_name_the_construct() {
    assert_eq!(p("$f1 + $f3", C).unwrap().inlets, 3);
    assert_eq!(p("1", C).unwrap().inlets, 1);
    assert_eq!(p("$v2 * 2", H).unwrap().inlets, 2);
    assert_eq!(p("\\$f2 * 2", C).unwrap().inlets, 2);
    let cases: &[(&str, Profile, &str, Loc)] = &[
        ("$s1", C, "`$s` (symbol / table)", Loc { atom: 0, off: 0 }),
        ("1 + $x1", H, "`$x` / `$y`", Loc { atom: 2, off: 0 }),
        ("$y1", H, "`$x` / `$y`", Loc { atom: 0, off: 0 }),
        ("$v1", C, "`$v` (signal) variables", Loc { atom: 0, off: 0 }),
        (
            "1+tab[2]",
            C,
            "the table read `tab[...]`",
            Loc { atom: 0, off: 2 },
        ),
        ("$f1[2]", C, "indexing a variable", Loc { atom: 0, off: 3 }),
        ("$f1 = 2", C, "the store `=`", Loc { atom: 1, off: 0 }),
        ("\"a\"", C, "strings", Loc { atom: 0, off: 0 }),
        ("$f101", C, "more than hvcc's 100", Loc { atom: 0, off: 0 }),
        ("$f0", C, "inlet number 1 or more", Loc { atom: 0, off: 0 }),
        (
            "$q1",
            C,
            "`$` must start a variable",
            Loc { atom: 0, off: 0 },
        ),
    ];
    for (s, prof, want, loc) in cases {
        let e = perr(s, *prof);
        assert!(e.msg.contains(want), "{:?}: {}", s, e.msg);
        assert_eq!(e.loc, Some(*loc), "{:?}", s);
    }
}

#[test]
fn every_syntax_error_class_has_its_position() {
    let cases: &[(&str, &str, Loc)] = &[
        (
            "atan2($f1 \\, 2",
            "expected `)` to close the call to `atan2`",
            Loc { atom: 2, off: 1 },
        ),
        (
            "($f1 + 2",
            "expected `)` to close the group",
            Loc { atom: 2, off: 1 },
        ),
        (
            "$f1 +",
            "expected an operand, found the end",
            Loc { atom: 1, off: 1 },
        ),
        (
            "$f1 2",
            "expected an operator, found `2`",
            Loc { atom: 1, off: 0 },
        ),
        ("$f1 )", "a `)` with no `(`", Loc { atom: 1, off: 0 }),
        (
            "$f1 \\, 2",
            "outside a function call",
            Loc { atom: 1, off: 0 },
        ),
        (
            "$f1 ? 1 : 2",
            "`?:` is not supported",
            Loc { atom: 1, off: 0 },
        ),
        ("$f1 @ 2", "the character `@`", Loc { atom: 1, off: 0 }),
        ("pi * 2", "a bare symbol", Loc { atom: 0, off: 0 }),
        (
            "$f1 \\; \\; 2",
            "an empty expression between",
            Loc { atom: 2, off: 0 },
        ),
        ("$f1 \\q", "the escape `\\q`", Loc { atom: 1, off: 0 }),
    ];
    for (s, want, loc) in cases {
        let e = perr(s, C);
        assert!(e.msg.contains(want), "{:?}: {}", s, e.msg);
        assert_eq!(e.loc, Some(*loc), "{:?}", s);
    }
    let e = parse_box(&[], C).unwrap_err();
    assert!(e.msg.contains("Empty expression") && e.loc.is_none());
}

#[test]
fn the_expr_at_marker_round_trips() {
    let e = ExprError::at(Loc { atom: 3, off: 7 }, "boom");
    let (m, l) = split_expr_at(&format!("control: `expr` (node 2): {}", e.render()));
    assert_eq!(m, "control: `expr` (node 2): boom");
    assert_eq!(l, Some(Loc { atom: 3, off: 7 }));
    assert_eq!(split_expr_at("no marker"), ("no marker".to_string(), None));
}

#[test]
fn multi_expression_boxes_split_at_escaped_semicolons() {
    let b = p("$f1+$f2 \\; $f2-$i3 \\; $i3+$f2", C).unwrap();
    assert_eq!(b.exprs.len(), 3);
    assert_eq!(b.inlets, 3);
    assert_eq!(b.exprs[2].sexp(), "($i3 + $f2)");
}

/// Every expr / expr~ box of the corpus parses with its profile
/// (crates/pdlang-front/testdata/ctlexpr/expr_boxes.txt, written by expr_boxes.py).
#[test]
fn corpus_boxes_parse() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/testdata/ctlexpr/expr_boxes.txt"
    );
    let text = std::fs::read_to_string(path).expect("expr_boxes.txt");
    let mut n = [0usize; 2];
    for line in text.lines() {
        let mut it = line.splitn(3, '\t');
        let (cls, file, body) = (it.next().unwrap(), it.next().unwrap(), it.next().unwrap());
        let prof = if cls == "expr" { C } else { H };
        if let Err(e) = p(body, prof) {
            panic!("{} {}: {:?} on {:?}", cls, file, e, body);
        }
        n[(cls != "expr") as usize] += 1;
    }
    assert_eq!(n, [76, 79]);
}

// ---------------------------------------------------------------- the C fold (hvcc control expr)

fn ev(s: &str, args: &[f32]) -> Result<CVal, ExprError> {
    let b = p(s, C).unwrap();
    ty(&b.exprs[0])?;
    eval(&b.exprs[0], args)
}

fn f(s: &str, args: &[f32]) -> f32 {
    let b = p(s, C).unwrap();
    eval_f32(&b.exprs[0], args).unwrap_or_else(|e| panic!("{:?}: {:?}", s, e))
}

fn ferr(s: &str, args: &[f32]) -> String {
    match ev(s, args) {
        Ok(v) => panic!("{:?} folded to {:?}", s, v),
        Err(e) => e.msg,
    }
}

#[test]
fn c_typing_int_float_and_double() {
    assert_eq!(ev("$i1 / 2", &[7.9]).unwrap(), CVal::I(3));
    assert_eq!(ev("$f1 / 2", &[7.0]).unwrap(), CVal::F(3.5));
    assert_eq!(
        ev("$f1 * 2.3", &[1.0]).unwrap(),
        CVal::D(1.0f32 as f64 * 2.3)
    );
    assert_eq!(ev("7 % 3", &[]).unwrap(), CVal::I(1));
    assert_eq!(ev("-7 / 2", &[]).unwrap(), CVal::I(-3));
    assert_eq!(ev("-7 % 2", &[]).unwrap(), CVal::I(-1));
    assert_eq!(ev("$f1 < 2", &[1.0]).unwrap(), CVal::I(1));
    assert_eq!(ev("!$f1", &[0.0]).unwrap(), CVal::I(1));
    assert_eq!(ev("if($f1 \\, 1 \\, 2.5)", &[1.0]).unwrap(), CVal::D(1.0));
    assert_eq!(
        ev("if($f1 \\, 1 \\, $f2)", &[0.0, 4.0]).unwrap(),
        CVal::F(4.0)
    );
    assert_eq!(ev("if($f1 \\, 1 \\, 2)", &[1.0]).unwrap(), CVal::I(1));
    assert_eq!(ev("trunc($i1)", &[2.5]).unwrap(), CVal::D(2.0));
    assert_eq!(ev("trunc($f1)", &[2.5]).unwrap(), CVal::F(2.0));
    assert_eq!(ev("drem(5 \\, 3)", &[]).unwrap(), CVal::D(-1.0));
    assert_eq!(ev("isnan($f1)", &[f32::NAN]).unwrap(), CVal::I(1));
    // `$f1*2.3` in double, rounded to float once at the return (not float * (float) 2.3): some
    // input tells the two apart, and the fold takes the double route on every one.
    let xs: Vec<f32> = (1..2000).map(|k| k as f32 * 0.37).collect();
    assert!(xs.iter().any(|&x| (x as f64 * 2.3) as f32 != x * 2.3f32));
    for &x in &xs {
        assert_eq!(f("$f1 * 2.3", &[x]), (x as f64 * 2.3) as f32);
    }
    // An int result is converted to float at the return.
    assert_eq!(f("16777217", &[]), 16777216.0);
    // Comparisons convert to the common type: (double) 0.1f != 0.1.
    assert_eq!(f("$f1 == 0.1", &[0.1]), 0.0);
    assert_eq!(f("$f1 == float(0.1)", &[0.1]), 1.0);
}

#[test]
fn the_hvcc_vectors_values() {
    // tests/pd/control_expr goldens (a sample).
    assert_eq!(
        f("$f1+$f2-$i3", &[2.3, 3.1, 5.5]),
        (2.3f32 + 3.1f32) - 5.0f32
    );
    assert_eq!(f("~$i1", &[5.0]), -6.0);
    assert_eq!(f("2 << $i1", &[2.0]), 8.0);
    // The golden prints 2.95233e+38: the float loop `f *= i` of expr_fact.
    let f34 = f("fact($f1)", &[34.0]);
    assert!(
        ((f34 as f64 - 2.95233e38) / 2.95233e38).abs() < 1e-5,
        "{}",
        f34
    );
    let mut g = 1.0f32;
    for i in (2..=34).rev() {
        g *= i as f32;
    }
    assert_eq!(f34, g);
    assert_eq!(f("fact($f1)", &[35.0]), f32::INFINITY);
    assert_eq!(f("fact($f1)", &[-5.0]), 1.0);
    assert_eq!(f("ldexp($f1 \\, $f2)", &[-5.0, 4.0]), -80.0);
    assert_eq!(f("imodf($f1)", &[-3.7]), -3.0);
    assert_eq!(f("modf($f1)", &[-3.5]), -0.5);
    assert_eq!(f("if($f1 >= 0 \\, 1 \\, -1)", &[-2.0]), -1.0);
    assert_eq!(f("0 && $i1", &[1.0]), 0.0);
    assert_eq!(f("max($f1 \\, 5)", &[7.0]), 7.0);
    assert!(f("log(-1)", &[]).is_nan());
}

#[test]
fn undefined_c_and_build_failures_are_refused() {
    assert!(ferr("$i1", &[3e9]).contains("`(int) 3000000000` (`$i1`) is undefined"));
    assert!(ferr("$i1", &[f32::NAN]).contains("is undefined in C"));
    assert!(ferr("2147483647 + $i1", &[1.0]).contains("overflows"));
    assert!(ferr("-$i1 * 65536 * 65536", &[1.0]).contains("overflows"));
    assert!(ferr("$i1 / 0", &[1.0]).contains("divides by zero"));
    assert!(ferr("$i1 % 0", &[1.0]).contains("divides by zero"));
    assert!(ferr("(-2147483647 - 1) / -1", &[]).contains("overflows"));
    assert!(ferr("1 << 32", &[]).contains("outside 0..31"));
    assert!(ferr("1 >> -1", &[]).contains("outside 0..31"));
    assert!(ferr("$f1 % 2", &[1.0]).contains("`%` needs int operands"));
    assert!(ferr("~$f1", &[1.0]).contains("`~` needs int operands"));
    assert!(ferr("1.5 & 1", &[]).contains("a double"));
    assert!(ferr("$f1 << 1", &[1.0]).contains("`<<` needs int"));
    assert!(ferr("int($f1)", &[1e10]).contains("undefined in C"));
    assert!(ferr("fact($f1)", &[1e10]).contains("undefined in C"));
    assert!(ferr("max($f1 \\, $f2)", &[-0.0, 0.0]).contains("+0 / -0"));
    assert!(ferr("copysign(1 \\, $f1)", &[f32::NAN]).contains("NaN"));
    // C skips what it does not evaluate: no refusal there.
    assert_eq!(f("0 && 1 / 0", &[]), 0.0);
    assert_eq!(f("1 || 1 / 0", &[]), 1.0);
    assert_eq!(f("if(1 \\, 2 \\, 1 / 0)", &[]), 2.0);
    // gcc's `<<` of a negative int (two's complement) and arithmetic `>>`, as the binops.
    assert_eq!(f("-1 << 1", &[]), -2.0);
    assert_eq!(f("-8 >> 1", &[]), -4.0);
    // A float divide by zero is IEEE.
    assert_eq!(f("$f1 / 0", &[1.0]), f32::INFINITY);
    assert_eq!(ty(&p("$f1 / 0", C).unwrap().exprs[0]).unwrap(), CTy::F);
}

#[test]
fn the_pd_fexpr_profile_reads_history_variables_and_their_index() {
    // `$xN[e]` / `$yN[e]` with any index expression; `$x` / `$y` alone are `$x1` / `$y1`;
    // the control profile's ladder (`7 / 2` stays two ints for the fold).
    let f = Profile::PdFexpr;
    assert_eq!(sx("$x1[-1] + $y2", f), "($x1[(-1)] + $y2)");
    assert_eq!(sx("$x[-64]*0.5 \\; $y", f), "($x1[(-64)] * 0.5) ; $y1");
    assert_eq!(sx("$x1[-(1+1)] < 7 / 2", f), "($x1[(-(1 + 1))] < (7 / 2))");
    assert_eq!(sx("$x2[$x1]", f).as_str(), "$x2[$x1]");
    // `$v` is Pd's syntax error in an fexpr~; an unclosed index names its `[`.
    assert!(perr("$v1", f).msg.contains("work only in an `expr~`"));
    assert!(perr("$x1[-1", f).msg.contains("expected `]`"));
    // The other profiles keep their refusals.
    assert!(perr("$x1[-1]", Profile::PdSignal)
        .msg
        .contains("`$x` / `$y`"));
    assert!(perr("$x", C).msg.contains("needs an inlet number"));
}

#[test]
fn the_pd_fexpr_profile_refuses_x1_after_a_bare_y() {
    // Pd's lexer gives inlet 1 the type of a bare `$x` / `$y` unchecked and refuses a
    // later `$x1` when it holds `$y`'s ("inlets can only have one type", x_vexp.c:1981-2007, 2074-2084), in text
    // order across the box's expressions.
    let f = Profile::PdFexpr;
    for s in [
        "$y[-3] * 0.2 + pow($x1 \\, 2)",
        "$y[-1] + $x1",
        "$y \\; $x1",
        "$x1 + $y[-1] + $x1",
        "$y[-1] + $x[-1] + $y[-2] * 0.5 + $x1",
    ] {
        let e = perr(s, f);
        assert_eq!(e.msg, FEXPR_ONE_TYPE, "{:?}", s);
        // The position is the refused `$x1`.
        let at = e.render();
        assert!(at.contains(EXPR_AT), "{:?}: {}", s, at);
    }
    // Pd accepts these: `$x1` before a bare `$y`, a bare `$x` (it resets inlet 1's type) or `$y1` / `$x2`.
    for s in [
        "$x1 * 0.5 + $y[-3] * 0.2",
        "$x[-1] + $y1[-1]",
        "$y[-1]",
        "$y[-1] + $x[-1] + $x1",
        "$y1[-1] + $x1",
        "$y[-1] + $x2",
        "$x1 + $y[-1] \\; $y2 + $x2",
        "$x[-2] - $x1[0]",
    ] {
        assert!(p(s, f).is_ok(), "{:?}: {:?}", s, p(s, f).err());
    }
}

#[test]
fn the_pd_fexpr_profile_reports_inlet_1_typed_by_a_bare_y() {
    // The type Pd's lexer leaves on inlet 1 (`exp_var[0].ex_type`) is ET_YO exactly when
    // the box's last bare `$x` / bare `$y` / `$x1` is a bare `$y`.
    let f = Profile::PdFexpr;
    for (s, y) in [
        ("$x1[-1] * 0.5 + $y[-1] * 0.5", true),
        ("$x1 * 0.5 + $y[-3] * 0.2", true),
        ("$x[-1] + $y", true),
        ("$x1 + $y[-1] \\; $y2 + $x2", true),
        ("$x1 \\; $y[-1]", true),
        ("$y[-1]", true),
        ("$y[-1] + $x[-1] + $x1", false),
        ("$x[-1] + $y1[-1]", false),
        ("$y1[-1] + $x1", false),
        ("$y[-1] + $x2", true),
        ("$x1[-1]", false),
    ] {
        assert_eq!(p(s, f).unwrap().inlet1_y, y, "{:?}", s);
    }
    // Every other profile: false.
    assert!(!p("$v1 + 1", Profile::PdSignal).unwrap().inlet1_y);
    assert!(!p("$f1 + 1", Profile::Control).unwrap().inlet1_y);
}

#[test]
fn pd_parse_reads_bare_names_and_top_level_stores() {
    let b = parse_box_pd(&atoms("foo = $f1 * 2 \\; foo + bar \\; sin + 1")).unwrap();
    assert_eq!(b.names, ["foo", "bar", "sin"]);
    assert_eq!(b.stores, [Some(1), None, None]);
    // A name is no inlet; `=` binds loosest (the stored expression is `$f1 * 2`).
    assert_eq!(b.inlets, 1);
    let s: Vec<String> = b.exprs.iter().map(Ex::sexp).collect();
    assert_eq!(s, ["($f1 * 2)", "($n1 + $n2)", "($n3 + 1)"]);
    // A called name is a function, an indexed one a table (still refused), a store below the top refused.
    assert!(parse_box_pd(&atoms("sin($f1)")).unwrap().names.is_empty());
    let e = parse_box_pd(&atoms("tb[2] + 1")).unwrap_err();
    assert!(e.msg.contains("the table read `tb[...]`"), "{}", e.msg);
    for s in ["(foo = 1) + 2", "foo = bar = 1", "$f1 = 2", "1 + foo = 2"] {
        let e = parse_box_pd(&atoms(s)).unwrap_err();
        assert_eq!(e.msg, PD_EXPR_STORE_INNER, "{}", s);
    }
    // The hvcc grammar keeps its refusals and their texts.
    assert!(perr("foo + 1", Profile::Control)
        .msg
        .contains("a bare symbol"));
    assert_eq!(
        perr("foo = 1", Profile::Control).msg,
        "`foo` is not a number, a variable or a function call (a bare symbol is not supported by hvcc)"
    );
    assert_eq!(
        perr("$f1 = 1", Profile::Control).msg,
        "the store `=` is not supported (hvcc has no `=`)"
    );
}
