//! Cycle 136 (w1-ctlexpr, D4 step 1): control `expr` on the static schedule (hvcc's C semantics),
//! its outlet order in hvcc mode (pd2hv's reversed split) and the pd modes (Pd's `expr_bang`), and
//! the refusals of what it does not lower yet. The vectors are hvcc's tests/test_control_expr.py
//! (the `ctlexpr-test-*-hvcc` rows of tests/cases/ctlexpr.mk).
use super::*;
use crate::control::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).unwrap();
    p.compat = mode;
    p
}

/// The static plan's prints `label: value`, in order.
fn prints(p: &Patch) -> Vec<String> {
    ControlPlan::build(p)
        .unwrap()
        .expect("a control plan")
        .all_ops()
        .filter_map(|o| match o {
            CtlOp::Print { label, atoms } => Some(format!(
                "{}: {}",
                label,
                atoms
                    .iter()
                    .map(|a| match a {
                        MAtom::F(v) => format!("{}", v),
                        a => format!("{:?}", a),
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            )),
            _ => None,
        })
        .collect()
}

fn refusal(p: &Patch) -> String {
    match ControlPlan::build(p) {
        Err(e) => e,
        Ok(_) => panic!("built"),
    }
}

/// loadbang -> `t b b b`: 2.3 into inlet 0 last, 3.1 into inlet 1, 5.5 into inlet 2 first (hvcc's
/// test-add-sub), with the box `expr` given.
fn three_in(expr: &str, prints: &str, connects: &str) -> String {
    format!(
        "#X obj 55 17 loadbang;\n#X obj 55 152 print;\n#X msg 109 77 3.1;\n#X msg 55 77 2.3;\n\
         #X obj 55 42 t b b b;\n#X msg 164 77 5.5;\n#X obj 55 119 expr {};\n{}\
         #X connect 0 0 4 0;\n#X connect 2 0 6 1;\n#X connect 3 0 6 0;\n#X connect 4 0 3 0;\n\
         #X connect 4 1 2 0;\n#X connect 4 2 5 0;\n#X connect 5 0 6 2;\n{}",
        expr, prints, connects
    )
}

#[test]
fn hvcc_add_sub_and_typing_on_the_static_schedule() {
    let one = |e: &str| {
        prints(&pt(
            &three_in(e, "", "#X connect 6 0 1 0;\n"),
            CompatMode::Hvcc,
        ))
    };
    assert_eq!(
        one("$f1+$f2-$i3"),
        vec![format!("print: {}", (2.3f32 + 3.1f32) - 5.0f32)]
    );
    // $i3 = (int) 5.5 = 5; `$i3/2` int division; `$f1*2.3` in double then (float).
    assert_eq!(one("$i3/2 + 0*$f2"), vec!["print: 2"]);
    assert_eq!(one("$f3/2 + 0*$f2"), vec!["print: 2.75"]);
    assert_eq!(
        one("$f1*2.3 + $i3*0 + $i2*0"),
        vec![format!("print: {}", (2.3f32 as f64 * 2.3) as f32)]
    );
    assert_eq!(one("($i1 << $i3) + $f2*0"), vec!["print: 64"]);
}

#[test]
fn a_multi_expression_box_uses_hvccs_reversed_outlets_and_pds_in_the_pd_modes() {
    let body = three_in(
        "$f1+$f2 \\; $f2-$i3 \\; $i3+$f2",
        "#X obj 88 250 print b;\n#X obj 124 250 print c;\n",
        "#X connect 6 0 1 0;\n#X connect 6 1 7 0;\n#X connect 6 2 8 0;\n",
    );
    let (e0, e1, e2) = (2.3f32 + 3.1f32, 3.1f32 - 5.0, 5.0 + 3.1f32);
    // hvcc: split objects reversed, object j = outlet j, fired j = 0, 1, 2.
    assert_eq!(
        prints(&pt(&body, CompatMode::Hvcc)),
        vec![
            format!("print: {}", e2),
            format!("b: {}", e1),
            format!("c: {}", e0)
        ]
    );
    // Pd: outlet k = expression k, the last outlet first.
    for m in [CompatMode::Libpd, CompatMode::Pdlang] {
        assert_eq!(
            prints(&pt(&body, m)),
            vec![
                format!("c: {}", e2),
                format!("b: {}", e1),
                format!("print: {}", e0)
            ]
        );
    }
}

#[test]
fn cold_inlets_store_and_a_bang_or_list_into_inlet_0_outputs() {
    // A bang re-evaluates; a list stores element i in args[i]; a short list leaves the rest.
    let body = "#X obj 30 20 loadbang;\n#X obj 30 50 t b b b;\n#X msg 170 90 1.5 2 3;\n#X msg 100 90 9;\n\
                #X msg 30 90 bang;\n#X obj 30 150 expr $f1 + $f2 * $i3;\n#X obj 30 190 print;\n\
                #X connect 0 0 1 0;\n#X connect 1 2 2 0;\n#X connect 1 1 3 0;\n#X connect 1 0 4 0;\n\
                #X connect 2 0 5 0;\n#X connect 3 0 5 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n";
    for m in [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang] {
        assert_eq!(
            prints(&pt(body, m)),
            vec!["print: 7.5", "print: 15", "print: 15"],
            "{:?}",
            m
        );
    }
    // A cold inlet alone outputs nothing; args start at 0.
    let cold = "#X obj 30 20 loadbang;\n#X obj 30 50 t b b;\n#X msg 100 90 4;\n#X msg 30 90 bang;\n\
                #X obj 30 150 expr $f1 + $f2;\n#X obj 30 190 print;\n#X connect 0 0 1 0;\n\
                #X connect 1 1 2 0;\n#X connect 1 0 3 0;\n#X connect 2 0 4 1;\n#X connect 3 0 4 0;\n\
                #X connect 4 0 5 0;\n";
    assert_eq!(prints(&pt(cold, CompatMode::Hvcc)), vec!["print: 4"]);
}

#[test]
fn a_nan_result_is_output_and_copysign_from_a_nan_stays_refused() {
    // Cycle 143 (w1-exprnan, C1's NaN rule: a NaN equals any NaN): a NaN result reaches any receiver (cycle 136-142
    // refused one a receiver could observe). Its print is NaN whatever its sign.
    let lb = "#X obj 30 20 loadbang;\n#X msg 30 50 -1;\n#X obj 30 90 expr sqrt($f1);\n";
    let to_print = format!(
        "{}#X obj 30 130 print;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        lb
    );
    assert_eq!(prints(&pt(&to_print, CompatMode::Hvcc)), vec!["print: NaN"]);
    // Into an `f` and on into another expr (isnan), and into a comparison binop: as before.
    let chain = format!(
        "{}#X obj 30 120 f;\n#X obj 30 150 expr isnan($f1);\n#X obj 130 150 != 0;\n#X obj 30 190 print;\n\
         #X obj 130 190 print c;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
         #X connect 3 0 4 0;\n#X connect 4 0 6 0;\n#X connect 2 0 5 0;\n#X connect 5 0 7 0;\n",
        lb
    );
    let got = prints(&pt(&chain, CompatMode::Hvcc));
    assert_eq!(got, vec!["print: 1", "c: 1"]);
    // An `f` whose output reaches a print.
    let via_f = format!(
        "{}#X obj 30 120 f;\n#X obj 30 190 print;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
        lb
    );
    assert_eq!(prints(&pt(&via_f, CompatMode::Hvcc)), vec!["print: NaN"]);
    // Two NaN outlets of one box (hvcc's split order: outlet 0 carries the last expression).
    let two = "#X obj 30 20 loadbang;\n#X obj 30 90 expr log(-1) \\; 2;\n#X obj 30 130 print a;\n\
               #X obj 130 130 print b;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 3 0;\n";
    assert_eq!(prints(&pt(two, CompatMode::Hvcc)), vec!["a: 2", "b: NaN"]);
    // `copysign` whose sign source is a NaN is not a NaN: still refused, with the fold's text.
    let cs = "#X obj 30 20 loadbang;\n#X msg 30 50 -1;\n#X obj 30 90 expr copysign(1 \\, sqrt($f1));\n\
              #X obj 30 130 print;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
    let e = refusal(&pt(cs, CompatMode::Hvcc));
    assert!(
        e.contains("`copysign` takes its sign from a NaN, whose sign is target-defined"),
        "{}",
        e
    );
    // A NaN as copysign's magnitude is a NaN result: output.
    let cs_mag = cs.replace("copysign(1 \\, sqrt($f1))", "copysign(sqrt($f1) \\, 1)");
    assert_eq!(prints(&pt(&cs_mag, CompatMode::Hvcc)), vec!["print: NaN"]);
}

#[test]
fn what_the_static_fold_does_not_lower_is_refused_with_its_cause() {
    // Cycle 138 (w1-qexpr, D4 step 3): an `expr` reached from a del dispatch or a metro is lowered on the run-time
    // control queue now (src/control/ctlexpr_q_cycle138_tests.rs).
    let del = "#X obj 30 20 loadbang;\n#X obj 30 50 del 10;\n#X obj 30 90 expr $f1 + 1;\n\
               #X obj 30 130 print;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
    let metro = del.replace("del 10", "metro 10");
    for t in [del.to_string(), metro] {
        let p = pt(&t, CompatMode::Hvcc);
        assert!(
            ControlPlan::build(&p).unwrap().unwrap().queue.is_some(),
            "{}",
            t
        );
        assert!(build_queue(&p).is_ok(), "{}", t);
    }
    // Connections outside the box's inlets / outlets.
    let bad_in = "#X obj 30 20 loadbang;\n#X obj 30 90 expr $f1 + 1;\n#X obj 30 130 print;\n\
                  #X connect 0 0 1 1;\n#X connect 1 0 2 0;\n";
    assert!(refusal(&pt(bad_in, CompatMode::Hvcc))
        .contains("a connection into inlet 1, but this box has 1 inlet(s)"));
    let bad_out = "#X obj 30 20 loadbang;\n#X obj 30 90 expr $f1 + 1;\n#X obj 30 130 print;\n\
                   #X connect 0 0 1 0;\n#X connect 1 1 2 0;\n";
    assert!(refusal(&pt(bad_out, CompatMode::Hvcc))
        .contains("from outlet 1, but this box has 1 outlet(s)"));
    // A parse error and a C error name the construct (and carry the atom position).
    let text = |e: &str| {
        refusal(&pt(
            &format!(
                "#X obj 30 20 loadbang;\n#X obj 30 90 expr {};\n#X obj 30 130 print;\n\
                 #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
                e
            ),
            CompatMode::Hvcc,
        ))
    };
    let e = text("$s1 + 1");
    assert!(
        e.contains("`$s` (symbol / table) variables are not supported by hvcc [expr-at 0:0]"),
        "{}",
        e
    );
    let e = text("$f1 % 2");
    assert!(
        e.contains("`%` needs int operands in C") && e.contains("[expr-at 1:0]"),
        "{}",
        e
    );
    let e = text("1 / $i1");
    assert!(e.contains("divides by zero"), "{}", e);
    // An empty box.
    assert!(text("").contains("Empty expression"));
}

#[test]
fn the_pdparse_front_end_rebuilds_the_atoms_from_the_args() {
    let p = crate::pdparse::parse_patch(&format!(
        "{}#X obj 30 20 loadbang;\n#X msg 30 50 7.9;\n#X obj 30 90 expr $i1/2;\n#X obj 30 130 print;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        H
    ))
    .unwrap();
    assert_eq!(prints(&p), vec!["print: 3"]);
}

#[test]
fn the_class_check_takes_a_valid_unconnected_expr_and_refuses_a_bad_one() {
    let sig = "#X obj 10 10 osc~ 440;\n#X obj 10 50 dac~;\n";
    let conn = "#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n";
    let chk = |extra: &str| {
        check_lowered_classes(&pt(&format!("{}{}{}", sig, extra, conn), CompatMode::Hvcc))
    };
    assert!(chk("#X obj 100 100 expr $f1+1;\n").is_ok());
    // Cycle 140 (w1-ctlexprmerge): the class check is mode-aware: hvcc mode refuses `~` of a float (vanilla Pd
    // accepts it) with check_expr_boxes's text; the pd modes accept it and refuse hvcc's `drem`.
    let e = chk("#X obj 100 100 expr ~$f1;\n").unwrap_err();
    assert!(e.contains("`~` needs int operands in C"), "{}", e);
    let p = pt(
        &format!("{}#X obj 100 100 expr ~$f1;\n{}", sig, conn),
        CompatMode::Hvcc,
    );
    assert_eq!(check_expr_boxes(&p).unwrap_err(), e);
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let pd =
            |extra: &str| check_lowered_classes(&pt(&format!("{}{}{}", sig, extra, conn), mode));
        assert!(pd("#X obj 100 100 expr ~$f1;\n").is_ok());
        let e = pd("#X obj 100 100 expr drem($f1 \\, 2);\n").unwrap_err();
        let p = pt(
            &format!("{}#X obj 100 100 expr drem($f1 \\, 2);\n{}", sig, conn),
            mode,
        );
        assert_eq!(check_expr_boxes(&p).unwrap_err(), e);
    }
    let e = chk("#X obj 100 100 expr sin($f1;\n").unwrap_err();
    assert!(e.contains("expected `)`"), "{}", e);
}
