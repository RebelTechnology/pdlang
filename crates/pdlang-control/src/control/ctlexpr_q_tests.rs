//! Control `expr` on the run-time control queue (QE::Expr): its inlet rules and
//! outlet order (hvcc mode: pd2hv's reversed split, each evaluated when the message reaches it; the pd modes: Pd's
//! `expr_bang`), run on the queue's reference machine, the defined results of C's undefined cases at run time, the
//! refusals of those cases on constants, and the routes that take a patch holding an `expr` to the queue.
use super::*;
use crate::control::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).unwrap();
    p.compat = mode;
    p
}

/// The queue plan's prints `label: value`, in order (the reference machine, 48 kHz, 50 ms).
fn qprints(body: &str, mode: CompatMode) -> Vec<String> {
    build_queue(&pt(body, mode))
        .unwrap()
        .run(48000.0, 2400)
        .into_iter()
        .map(|(_, label, atoms)| {
            let v: Vec<String> = atoms
                .iter()
                .map(|a| match a {
                    TVal::F(f) => format!("{}", f),
                    a => format!("{:?}", a),
                })
                .collect();
            format!("{}: {}", label, v.join(" "))
        })
        .collect()
}

/// `del 1` -> `t b b b b b` -> five messages, right to left, into `expr $f1 + $i2 * 10 + $f3 * 100`.
fn inlets_patch(m: [&str; 5], inl: [usize; 5]) -> String {
    let mut s = String::from(
        "#X obj 30 20 loadbang;\n#X obj 30 50 del 1;\n#X obj 30 80 t b b b b b;\n\
         #X obj 30 170 expr $f1 + $i2 * 10 + $f3 * 100;\n#X obj 30 210 print x;\n",
    );
    for (i, t) in m.iter().enumerate() {
        s.push_str(&format!("#X msg {} 120 {};\n", 30 + 100 * i, t));
    }
    s.push_str("#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n");
    for (i, k) in inl.iter().enumerate() {
        // message box 5 + i is fired by trigger outlet i (outlet 4 first).
        s.push_str(&format!("#X connect 2 {} {} 0;\n", i, 5 + i));
        s.push_str(&format!("#X connect {} 0 3 {};\n", 5 + i, k));
    }
    s
}

#[test]
fn inlet0_bang_stores_nothing_and_args_start_at_zero() {
    // A bang first: every arg is still 0.0f (cExpr_init); a second bang repeats the same value.
    let p = inlets_patch(["bang", "bang", "1", "1", "1"], [0, 0, 0, 0, 0]);
    // Fired right to left: 1, 1, 1 (stores args[0] = 1, outputs 1), then the two bangs output 1 again.
    assert_eq!(
        qprints(&p, CompatMode::Hvcc),
        ["x: 1", "x: 1", "x: 1", "x: 1", "x: 1"]
    );
    let p = inlets_patch(["1", "1", "bang", "bang", "bang"], [0, 0, 0, 0, 0]);
    assert_eq!(
        qprints(&p, CompatMode::Hvcc),
        ["x: 0", "x: 0", "x: 0", "x: 1", "x: 1"]
    );
}

#[test]
fn cold_inlets_store_a_float_and_output_nothing() {
    // 4.5 into inlet 2, 5.9 into inlet 1 ($i2 = 5): no output; the bang into inlet 0 outputs 0 + 50 + 450.
    let p = inlets_patch(["bang", "bang", "bang", "5.9", "4.5"], [0, 0, 0, 1, 2]);
    assert_eq!(
        qprints(&p, CompatMode::Hvcc),
        ["x: 500", "x: 500", "x: 500"]
    );
    // A bang into a cold inlet stores nothing either.
    let p = inlets_patch(["bang", "bang", "bang", "bang", "3"], [0, 0, 0, 1, 1]);
    assert_eq!(qprints(&p, CompatMode::Hvcc), ["x: 30", "x: 30", "x: 30"]);
}

#[test]
fn a_list_into_inlet0_stores_every_float_element() {
    let p = inlets_patch(
        ["1.75 -2.5 3", "bang", "bang", "bang", "bang"],
        [0, 0, 0, 0, 0],
    );
    // $i2 of -2.5 truncates to -2: 1.75 - 20 + 300.
    assert_eq!(
        qprints(&p, CompatMode::Hvcc),
        ["x: 0", "x: 0", "x: 0", "x: 0", "x: 281.75"]
    );
    // A list whose second element is a symbol stores the floats only (args[1] keeps 5).
    let p = inlets_patch(["2 foo 1", "bang", "bang", "bang", "5"], [0, 0, 0, 0, 1]);
    assert_eq!(
        qprints(&p, CompatMode::Hvcc),
        ["x: 50", "x: 50", "x: 50", "x: 152"]
    );
}

/// `del 1` -> 2 -> a three-expression box, outlets 0..2 to print o0..o2; outlet 0 also into inlet 1 through `t f`.
fn multi_patch(feedback: bool) -> String {
    let mut s = String::from(
        "#X obj 30 20 loadbang;\n#X obj 30 50 del 1;\n#X msg 30 80 2;\n\
         #X obj 30 120 expr $f1 + $f2 \\; $f1 * 10 \\; $f1 * 3 + $f2;\n\
         #X obj 30 170 print o0;\n#X obj 130 170 print o1;\n#X obj 230 170 print o2;\n#X obj 330 170 t f;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
         #X connect 3 1 5 0;\n#X connect 3 2 6 0;\n",
    );
    if feedback {
        s.push_str("#X connect 3 0 7 0;\n#X connect 7 0 3 1;\n");
    }
    s
}

#[test]
fn hvcc_outlet_order_is_the_reversed_split_in_order() {
    // Outlet j carries expression k-1-j, fired j = 0, 1, 2.
    assert_eq!(
        qprints(&multi_patch(false), CompatMode::Hvcc),
        ["o0: 6", "o1: 20", "o2: 2"]
    );
    // Each split object is evaluated when the message reaches it: outlet 0's 6 is stored into $f2 before outlets 1
    // and 2 are evaluated (hvcc's own trace of the same shape: tests/patches/ctlexpr/p138h_feedback.pd, its
    // p138h_feedback-hvcc row).
    assert_eq!(
        qprints(&multi_patch(true), CompatMode::Hvcc),
        ["o0: 6", "o1: 20", "o2: 8"]
    );
}

#[test]
fn pd_outlet_order_evaluates_every_expression_then_outputs_last_to_first() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        // Outlet k carries expression k, output from the last outlet.
        assert_eq!(
            qprints(&multi_patch(false), mode),
            ["o2: 6", "o1: 20", "o0: 2"],
            "{:?}",
            mode
        );
        // Outlet 0 is output last (Pd evaluates expression k and outputs it before evaluating k-1), so
        // the feedback into $f2 reaches no expression of this message.
        assert_eq!(
            qprints(&multi_patch(true), mode),
            ["o2: 6", "o1: 20", "o0: 2"],
            "{:?}",
            mode
        );
    }
}

#[test]
fn a_metro_or_del_patch_takes_the_queue() {
    let metro = "#X obj 30 20 loadbang;\n#X obj 30 50 metro 10;\n#X obj 30 90 expr $f1 + 1;\n\
                 #X obj 30 130 print;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
    let del = metro.replace("metro 10", "del 10");
    // tests/patches/ctlexpr/p138c_bus.pd: a loadbang message through a bus (`s` / `r`) into the expr.
    let bus =
        "#X obj 30 20 loadbang;\n#X msg 30 50 3;\n#X obj 30 80 s qx138;\n#X obj 200 20 r qx138;\n\
               #X obj 200 60 expr $f1 * $f1 - 1;\n#X obj 200 100 print bus;\n#X connect 0 0 1 0;\n\
               #X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n";
    for t in [metro.to_string(), del, bus.to_string()] {
        let plan = ControlPlan::build(&pt(&t, CompatMode::Hvcc))
            .unwrap()
            .unwrap();
        assert!(plan.queue.is_some(), "{}", t);
    }
    // A bang into `expr $f1 + 1` outputs 1 (args[0] = 0).
    assert_eq!(
        qprints(metro, CompatMode::Hvcc)[..2],
        ["print: 1", "print: 1"]
    );
}

#[test]
fn a_signal_coupled_del_patch_takes_the_queue_with_its_sig_cells() {
    // hvcc's tests/pd/signal_expr/test-isnan.pd shape: a del-fired `expr log(-1)` into `sig~`.
    let p = "#X obj 30 20 loadbang;\n#X obj 30 50 t b b;\n#X obj 30 80 del 10;\n#X obj 130 80 del 8;\n\
             #X obj 130 110 expr log(-1);\n#X obj 130 140 sig~;\n#X obj 130 170 expr~ isnan($v1);\n\
             #X obj 30 200 snapshot~;\n#X obj 30 230 print;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X connect 1 1 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n\
             #X connect 6 0 7 0;\n#X connect 2 0 7 0;\n#X connect 7 0 8 0;\n";
    let p = pt(p, CompatMode::Hvcc);
    assert!(!timed_eligible(&p));
    assert!(c63_queue_entry(&p));
    let plan = ControlPlan::build(&p).unwrap().unwrap();
    assert!(plan.queue.is_some());
    assert_eq!(plan.sigs.len(), 1);
}

fn ex(src: &str) -> crate::expr::Ex {
    let atoms: Vec<String> = src.split(' ').map(|s| s.to_string()).collect();
    crate::expr::parse_box(&atoms, crate::expr::Profile::Control)
        .unwrap()
        .exprs
        .remove(0)
}

#[test]
fn run_time_undefined_cases_get_the_defined_results() {
    use crate::expr::cfold::eval_rt;
    // int / or % by zero: 0; INT_MIN / -1: INT_MIN; INT_MIN % -1: 0 (2147483648.0f = 2^31 is out of range: INT_MIN).
    assert_eq!(eval_rt(&ex("$i1 / $i2"), &[7.0, 0.0]), 0.0);
    assert_eq!(eval_rt(&ex("$i1 % $i2"), &[7.0, 0.0]), 0.0);
    assert_eq!(
        eval_rt(&ex("$i1 / $i2"), &[-2147483648.0, -1.0]),
        -2147483648.0
    );
    assert_eq!(eval_rt(&ex("$i1 % $i2"), &[-2147483648.0, -1.0]), 0.0);
    // A float -> int conversion out of range or of a NaN: INT_MIN.
    assert_eq!(eval_rt(&ex("$i1"), &[3e9]), -2147483648.0);
    assert_eq!(eval_rt(&ex("int($f1)"), &[f32::NAN]), -2147483648.0);
    // A shift count mod 32; int + - * wrap.
    assert_eq!(eval_rt(&ex("$i1 << $i2"), &[1.0, 33.0]), 2.0);
    assert_eq!(eval_rt(&ex("$i1 * $i2"), &[65536.0, 65536.0]), 0.0);
    assert_eq!(eval_rt(&ex("$i1 + $i1"), &[2147483520.0]), -256.0);
    // The strict fold refuses each of them.
    assert!(crate::expr::cfold::eval(&ex("$i1 / $i2"), &[7.0, 0.0]).is_err());
    assert!(crate::expr::cfold::eval(&ex("$i1"), &[3e9]).is_err());
}

#[test]
fn a_constant_undefined_operand_is_refused_on_the_queue() {
    use crate::expr::cfold::check_rt;
    assert!(check_rt(&ex("$i1 / 0")).is_err());
    assert!(check_rt(&ex("$i1 % (2 - 2)")).is_err());
    assert!(check_rt(&ex("$i1 << 32")).is_err());
    assert!(check_rt(&ex("$f1 + (2147483647 + 1)")).is_err());
    assert!(check_rt(&ex("$f1 + int(3e9)")).is_err());
    assert!(check_rt(&ex("$i1 / $i2 + log(-1)")).is_ok());
    // A float division by zero is defined (IEEE).
    assert!(check_rt(&ex("$f1 / 0")).is_ok());
    // On the queue: the refusal names the queue and the construct.
    let metro = "#X obj 30 20 loadbang;\n#X obj 30 50 metro 10;\n#X obj 30 90 expr $i1 / 0;\n\
                 #X obj 30 130 print;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
    let e = build_queue(&pt(metro, CompatMode::Hvcc)).unwrap_err();
    assert!(
        e.text().contains(EXPR_QUEUE_REFUSAL) && e.text().contains("divides by zero"),
        "{}",
        e
    );
}

const PDM: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// The queue plan's prints with symbol atoms as their text.
fn qposts(body: &str, mode: CompatMode) -> Result<Vec<String>, String> {
    Ok(build_queue(&pt(body, mode))?
        .run(48000.0, 2400)
        .into_iter()
        .map(|(_, label, atoms)| {
            let v: Vec<String> = atoms
                .iter()
                .map(|a| match a {
                    TVal::F(f) => format!("{}", f),
                    TVal::S(s) => s.clone(),
                    a => format!("{:?}", a),
                })
                .collect();
            format!("{}: {}", label, v.join(" "))
        })
        .collect())
}

/// loadbang -> `del 1` -> `t b b b`, right to left: `[N(` into box 0, a bang into box 1, a bang into
/// `[value foo]`; box 0's outlet 0 to `print A`, box 1's outlets to `print B0` / `print B1`, the value to `print V`.
fn store_patch(n: &str, b0: &str, b1: &str) -> String {
    format!(
        "#X obj 20 10 loadbang;\n#X obj 20 30 del 1;\n#X obj 20 50 t b b b;\n#X msg 20 80 {};\n\
         #X obj 20 110 expr {};\n#X obj 20 140 expr {};\n#X obj 20 170 value foo;\n#X obj 20 200 print A;\n\
         #X obj 20 230 print B0;\n#X obj 20 260 print B1;\n#X obj 20 290 print V;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n#X connect 2 2 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 7 0;\n\
         #X connect 2 1 5 0;\n#X connect 5 0 8 0;\n#X connect 5 1 9 0;\n#X connect 2 0 6 0;\n\
         #X connect 6 0 10 0;\n",
        n, b0, b1
    )
}

#[test]
fn value_reads_and_stores_on_the_queue_are_pds() {
    // libpd's trace of tests/patches/exprvar/exvr_store_q.pd: `foo * 2` (evaluated first) reads the stored 4.5, then
    // the int `7 / 2` is stored as 3.
    let p = store_patch("4", "foo = $f1 + 0.5", "foo = 7 / 2 \\; foo * 2");
    for mode in PDM {
        assert_eq!(
            qposts(&p, mode).unwrap(),
            ["A: 4.5", "B1: 9", "B0: 3", "V: 3"],
            "{:?}",
            mode
        );
    }
    // A stored int is the value's float: `foo / 2` divides as a float; `sys_idx` is 0.
    let p = store_patch("0", "foo = 7", "foo / 2 \\; sys_idx");
    assert_eq!(
        qposts(&p, CompatMode::Libpd).unwrap(),
        ["A: 7", "B1: 0", "B0: 3.5", "V: 7"]
    );
    // A bound name in an `if` branch reads its cell.
    let p = store_patch("5", "foo = $f1", "if(foo > 1 \\, foo \\, 0.5) * 2 \\; 0");
    assert_eq!(
        qposts(&p, CompatMode::Pdlang).unwrap(),
        ["A: 5", "B1: 0", "B0: 10", "V: 5"]
    );
}

/// loadbang -> `del 1` -> `t b b`: `[5(` into `[value foo]`, then a bang into the expr -> `print X`.
fn novar_patch(b: &str) -> String {
    format!(
        "#X obj 20 10 loadbang;\n#X obj 20 30 del 1;\n#X obj 20 50 t b b;\n#X msg 20 80 5;\n\
         #X obj 20 110 value foo;\n#X obj 20 140 expr {};\n#X obj 20 170 print X;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n#X connect 2 1 3 0;\n#X connect 3 0 4 0;\n#X connect 2 0 5 0;\n\
         #X connect 5 0 6 0;\n",
        b
    )
}

#[test]
fn a_missing_name_on_the_queue_posts_and_reads_an_int_zero() {
    // libpd's trace of tests/patches/exprvar/exvr_novar_q.pd's first box.
    for mode in PDM {
        assert_eq!(
            qposts(&novar_patch("bar + foo"), mode).unwrap(),
            [
                "error: expr: 'bar + foo'",
                "error: no such var 'bar'",
                "X: 5"
            ]
        );
        // `(bar + 7) / 2`: int division of the int 0.
        assert_eq!(
            qposts(&novar_patch("(bar + 7) / 2"), mode).unwrap()[2],
            "X: 3"
        );
    }
    for (b, want) in [
        ("if(foo \\, bar \\, 1)", "inside an `if` branch"),
        (
            "bar = 1",
            "a `=` store into a name no `value` box of the patch has",
        ),
        ("bar \\; 1", "in a box whose text holds a `\\;`"),
    ] {
        for mode in PDM {
            let e = qposts(&novar_patch(b), mode).unwrap_err();
            assert!(e.contains(want), "{:?} {}: {}", mode, b, e);
        }
    }
}
