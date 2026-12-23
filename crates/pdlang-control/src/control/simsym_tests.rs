//! Symbol values on the static loadbang schedule in the pd modes: `symbol` (a word, a `$0-` word, `set`, its right
//! inlet, bare), `pack` with symbol slots (`s s`, `0 s`, an anything), symbol message boxes (`symbol x`, an anything,
//! `set`), `trigger`'s `a` / `s` outlets and `$k` of a symbol, and `list prepend` / `append` on a symbol. Each expected
//! print is libpd's trace of the patch of the same shape (`tests/patches/vanobj/p339*`, rows of `tests/cases/vanobj.mk`). A symbol into a box that takes numbers, a generic message into a `trigger` float / symbol outlet and a
//! message box's editing methods are refused by name; hvcc mode keeps every hash refusal and its text.
//!
//! Lists led by `list` and lists holding symbols: a box's `list` word goes before two or more atoms led by a float,
//! `print` writes Pd's `print_list` spelling and `unpack` sends each atom by its slot's type (print-only, against
//! libpd's trace of `tests/patches/simsym/pss_a_print.pd` / `pss_b_unps0print.pd`); a loadbang-only symbol-holding
//! list into `unpack` with symbol slots or `list split` / `length` whose floats reach a signal object builds on the
//! static schedule (`tests/cases/simsym.mk`). A symbol into a number box, Pd's `unpack` type mismatch and a pointer
//! slot stay refused, and hvcc mode keeps the old refusal.
use crate::control::*;
use crate::pdparse::CompatMode;
use pdlang_front::diag::Diag;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    insert_binop_vars(&p)
}

fn build_in(body: &str, mode: CompatMode) -> Result<Option<ControlPlan>, Diag> {
    ControlPlan::build(&pt(body, mode))
}

/// The loadbang instant's print lines as Pd's console spells them (`label: atoms`); the plan must be the static
/// schedule's own.
fn prints(body: &str, mode: CompatMode) -> Vec<String> {
    let plan = build_in(body, mode)
        .unwrap_or_else(|e| panic!("{:?}: {}", mode, e))
        .expect("engaged");
    assert!(
        plan.queue.is_none() && plan.timed.is_none(),
        "{:?}: not the static schedule",
        mode
    );
    plan.root_ops
        .iter()
        .filter_map(|o| match o {
            CtlOp::Print { label, atoms } => {
                let t: Vec<String> = atoms
                    .iter()
                    .map(|a| match a {
                        MAtom::F(f) => format!("{}", f),
                        MAtom::Bang => "bang".to_string(),
                        MAtom::Stop => "stop".to_string(),
                        MAtom::Sym(s) => s.clone(),
                    })
                    .collect();
                Some(format!("{}: {}", label, t.join(" ")).trim_end().to_string())
            }
            _ => None,
        })
        .collect()
}

fn pd_prints(body: &str, want: &[&str]) {
    for m in PD {
        assert_eq!(prints(body, m), want, "{:?}", m);
    }
}

fn pd_refusal(body: &str, want: &str) {
    for m in PD {
        let e = build_in(body, m).expect_err("refused");
        assert!(e.text().contains(want), "{:?}: {}", m, e);
    }
}

#[test]
fn symbol_word_bang_set_and_right_inlet() {
    // p339a: a bang outputs the creation symbol.
    pd_prints(
        "#X obj 0 0 loadbang;\n#X obj 0 0 symbol foo;\n#X obj 0 0 print S;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n",
        &["S: symbol foo"],
    );
    // p339c: Pd's `symbol` has no `set` method: `pdsymbol_anything` stores and outputs the selector.
    pd_prints(
        "#X obj 0 0 loadbang;\n#X msg 0 0 set bar;\n#X obj 0 0 symbol foo;\n#X obj 0 0 print S;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        &["S: symbol set"],
    );
    // p339d: the right inlet stores without output; the bang then outputs it.
    pd_prints(
        "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 symbol bar;\n#X obj 0 0 symbol foo;\n\
         #X obj 0 0 print S;\n#X connect 0 0 1 0;\n#X connect 1 1 2 0;\n#X connect 2 0 3 1;\n\
         #X connect 1 0 3 0;\n#X connect 3 0 4 0;\n",
        &["S: symbol bar"],
    );
}

#[test]
fn symbol_dollar0_and_bare() {
    // p339b: a `$0-` word (resolved by the front end) through `[t b]`.
    pd_prints(
        "#X obj 0 0 loadbang;\n#X obj 0 0 symbol \\$0-x;\n#X obj 0 0 t b;\n#X obj 0 0 print B;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        &["B: bang"],
    );
    // p339e: a bare `symbol` holds the empty symbol; a float stores `float` (`pd_defaultfloat`).
    pd_prints(
        "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 5;\n#X obj 0 0 symbol;\n#X obj 0 0 print S;\n\
         #X connect 0 0 1 0;\n#X connect 1 1 3 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
         #X connect 3 0 4 0;\n",
        &["S: symbol", "S: symbol float"],
    );
}

#[test]
fn pack_symbol_slots() {
    // p339f: `pack s s`, the right slot set, then a symbol into the left one.
    pd_prints(
        "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 symbol abc;\n#X msg 0 0 symbol xyz;\n\
         #X obj 0 0 pack s s;\n#X obj 0 0 print P;\n#X connect 0 0 1 0;\n#X connect 1 1 2 0;\n\
         #X connect 2 0 4 1;\n#X connect 1 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n",
        &["P: list xyz abc"],
    );
    // p339g: `pack 0 s` banged (a symbol slot starts as `symbol`), then both slots set.
    pd_prints(
        "#X obj 0 0 loadbang;\n#X obj 0 0 t b b b;\n#X msg 0 0 symbol q;\n#X msg 0 0 7;\n\
         #X obj 0 0 pack 0 s;\n#X obj 0 0 print P;\n#X connect 0 0 1 0;\n#X connect 1 2 4 0;\n\
         #X connect 1 1 2 0;\n#X connect 2 0 4 1;\n#X connect 1 0 3 0;\n#X connect 3 0 4 0;\n\
         #X connect 4 0 5 0;\n",
        &["P: 0 symbol", "P: 7 q"],
    );
    // p339o: an anything into `pack s f` is `pack_anything` (the selector, then the atoms, spread).
    pd_prints(
        "#X obj 0 0 loadbang;\n#X msg 0 0 foo 3;\n#X obj 0 0 pack s f;\n#X obj 0 0 print P;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        &["P: list foo 3"],
    );
    // A float into a symbol slot: Pd's "pack_float: wrong type", and no output.
    pd_prints(
        "#X obj 0 0 loadbang;\n#X msg 0 0 7;\n#X obj 0 0 pack s s;\n#X obj 0 0 print P;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        &["error: pack_float: wrong type"],
    );
}

#[test]
fn symbol_messages_and_set() {
    // p339h: a symbol message and an anything, printed as Pd's `print` does.
    pd_prints(
        "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 symbol x;\n#X msg 0 0 foo bar 3;\n\
         #X obj 0 0 print M;\n#X connect 0 0 1 0;\n#X connect 1 1 2 0;\n#X connect 1 0 3 0;\n\
         #X connect 2 0 4 0;\n#X connect 3 0 4 0;\n",
        &["M: symbol x", "M: foo bar 3"],
    );
    // p339i: `set foo` replaces the target box's contents (no output), the bang then sends them.
    pd_prints(
        "#X obj 0 0 loadbang;\n#X msg 0 0 set foo \\, bang;\n#X msg 0 0 x;\n#X obj 0 0 print M;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        &["M: foo"],
    );
    // A message box's other editing methods are refused by name.
    pd_refusal(
        "#X obj 0 0 loadbang;\n#X msg 0 0 add foo;\n#X msg 0 0 x;\n#X obj 0 0 print M;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        "a `add` message into a message box",
    );
}

#[test]
fn trigger_and_dollar_with_symbols() {
    // p339j: `t a b`, right to left.
    pd_prints(
        "#X obj 0 0 loadbang;\n#X msg 0 0 symbol w;\n#X obj 0 0 t a b;\n#X obj 0 0 print A;\n\
         #X obj 0 0 print B;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
         #X connect 2 1 4 0;\n",
        &["B: bang", "A: symbol w"],
    );
    // p339k: `t s b` on a symbol, then on a float (`atom_getsymbol` of a float is `float`).
    pd_prints(
        "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 symbol w;\n#X msg 0 0 5;\n#X obj 0 0 t s b;\n\
         #X obj 0 0 print S;\n#X obj 0 0 print B;\n#X connect 0 0 1 0;\n#X connect 1 1 2 0;\n\
         #X connect 1 0 3 0;\n#X connect 2 0 4 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n\
         #X connect 4 1 6 0;\n",
        &["B: bang", "S: symbol w", "B: bang", "S: symbol float"],
    );
    // p339l: `$1` of a symbol message is the symbol (`message_symbol`).
    pd_prints(
        "#X obj 0 0 loadbang;\n#X msg 0 0 symbol abc;\n#X msg 0 0 \\$1 is here;\n#X obj 0 0 print D;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        &["D: abc is here"],
    );
    // An anything into a `trigger` float outlet: Pd posts "generic messages can only be converted to 'b' or 'a'"
    // and the outlet sends nothing.
    pd_prints(
        "#X obj 0 0 loadbang;\n#X msg 0 0 foo;\n#X obj 0 0 t f;\n#X obj 0 0 print F;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        &["error: trigger: generic messages can only be converted to 'b' or 'a'"],
    );
}

#[test]
fn list_objects_and_the_read_chain() {
    // p339m / p339n.
    pd_prints(
        "#X obj 0 0 loadbang;\n#X msg 0 0 symbol abc;\n#X obj 0 0 list prepend 1;\n#X obj 0 0 print L;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        &["L: 1 abc"],
    );
    pd_prints(
        "#X obj 0 0 loadbang;\n#X msg 0 0 symbol abc;\n#X obj 0 0 list append 2;\n#X obj 0 0 print L;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        &["L: list abc 2"],
    );
    // p339p: the FFT corpus's read chain, printed in place of the soundfiler.
    pd_prints(
        "#X obj 0 0 loadbang;\n#X msg 0 0 a.wav;\n#X obj 0 0 t a b;\n#X obj 0 0 symbol tab;\n\
         #X obj 0 0 pack s s;\n#X msg 0 0 read -resize \\$1 \\$2;\n#X obj 0 0 print R;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 1 3 0;\n#X connect 3 0 4 1;\n\
         #X connect 2 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n",
        &["R: read -resize a.wav tab"],
    );
}

/// A symbol into a box that takes numbers (Pd posts and the box does nothing): Pd's post for an arithmetic box and
/// `f`, refused naming the box for the others.
#[test]
fn symbol_into_a_number_box_is_refused_by_name() {
    // An arithmetic box has a bang and a float method only (src/x_arithmetic.c): `pd_defaultsymbol`'s post.
    pd_prints(
        "#X obj 0 0 loadbang;\n#X obj 0 0 symbol foo;\n#X obj 0 0 + 1;\n#X obj 0 0 print P;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        &["error: +: no method for 'symbol'"],
    );
    // `f` has Pd's symbol method (`pdfloat_symbol`): `foo` does not convert, so Pd posts and outputs nothing.
    pd_prints(
        "#X obj 0 0 loadbang;\n#X msg 0 0 symbol foo;\n#X obj 0 0 t a;\n#X obj 0 0 f;\n#X obj 0 0 print P;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
        &["error: couldn't convert foo to float"],
    );
    // A message box straight into such a box (one reaching a print, as here, or not).
    pd_prints(
        "#X obj 0 0 loadbang;\n#X msg 0 0 symbol foo;\n#X obj 0 0 f;\n#X obj 0 0 print P;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        &["error: couldn't convert foo to float"],
    );
    pd_prints(
        "#X obj 0 0 loadbang;\n#X msg 0 0 symbol foo;\n#X obj 0 0 + 1;\n#X obj 0 0 s x;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        &["error: +: no method for 'symbol'"],
    );
}

/// hvcc mode keeps the hash rules: each shape above refuses with its old text.
#[test]
fn hvcc_mode_keeps_the_hash_refusals() {
    let e = build_in(
        "#X obj 0 0 loadbang;\n#X obj 0 0 symbol foo;\n#X obj 0 0 print S;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n",
        CompatMode::Hvcc,
    )
    .unwrap_err();
    assert!(e.text().contains(SYMBOL_HASH_ARG_REFUSAL), "{}", e);
    let e = build_in(
        "#X obj 0 0 loadbang;\n#X msg 0 0 7;\n#X obj 0 0 pack s s;\n#X obj 0 0 print P;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        CompatMode::Hvcc,
    )
    .unwrap_err();
    assert!(e.text().contains("ERROR_PACK_FLOAT_ARGUMENTS"), "{}", e);
    let e = build_in(
        "#X obj 0 0 loadbang;\n#X msg 0 0 symbol foo;\n#X obj 0 0 f;\n#X obj 0 0 print P;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        CompatMode::Hvcc,
    )
    .unwrap_err();
    assert!(e.text().contains("hvcc stores the symbol's hash"), "{}", e);
}

fn f(v: f32) -> MAtom {
    MAtom::F(v)
}

fn s(w: &str) -> MAtom {
    MAtom::Sym(w.to_string())
}

/// The Sim's list helpers: Pd's message-box list (`list` dropped before two or more atoms led by a float, a bare
/// `list` the empty list), `print_list`'s spelling, the atoms of a list method and `unpack`'s slot types.
#[test]
fn the_sims_list_helpers() {
    use super::{pd_box_msg, pd_list_atoms, pd_print_msg, pd_unpack_out, pd_unpack_slot};
    assert_eq!(
        pd_box_msg(vec![s("list"), f(0.0), f(7.0)]),
        [f(0.0), f(7.0)]
    );
    assert_eq!(
        pd_box_msg(vec![s("list"), f(2.0), s("foo")]),
        [f(2.0), s("foo")]
    );
    assert_eq!(pd_box_msg(vec![s("list"), f(4.0)]), [s("list"), f(4.0)]);
    assert_eq!(
        pd_box_msg(vec![s("list"), s("foo"), f(3.0)]),
        [s("list"), s("foo"), f(3.0)]
    );
    assert_eq!(pd_box_msg(vec![s("list")]), [s("list")]);
    assert_eq!(pd_box_msg(vec![s("foo"), f(3.0)]), [s("foo"), f(3.0)]);
    assert_eq!(pd_print_msg(vec![s("list"), f(4.0)]), [f(4.0)]);
    assert_eq!(
        pd_print_msg(vec![s("list"), s("foo")]),
        [s("symbol"), s("foo")]
    );
    assert_eq!(
        pd_print_msg(vec![s("list"), s("foo"), f(3.0)]),
        [s("list"), s("foo"), f(3.0)]
    );
    assert_eq!(pd_print_msg(vec![s("list")]), [MAtom::Bang]);
    assert_eq!(pd_print_msg(vec![s("foo"), f(3.0)]), [s("foo"), f(3.0)]);
    assert_eq!(pd_list_atoms(&[MAtom::Bang]), []);
    assert_eq!(
        pd_list_atoms(&[s("list"), s("foo"), f(3.0)]),
        [s("foo"), f(3.0)]
    );
    assert_eq!(pd_list_atoms(&[s("symbol"), s("foo")]), [s("foo")]);
    assert_eq!(pd_list_atoms(&[s("symbol")]), [s("")]);
    assert_eq!(pd_list_atoms(&[s("float"), f(2.0)]), [f(2.0)]);
    assert_eq!(pd_list_atoms(&[s("foo"), f(3.0)]), [s("foo"), f(3.0)]);
    assert_eq!(pd_list_atoms(&[f(0.0), f(7.0)]), [f(0.0), f(7.0)]);
    let arg = |w: &str| Arg::Sym(w.to_string());
    assert_eq!(pd_unpack_slot(None), Some(false));
    assert_eq!(pd_unpack_slot(Some(&arg("f"))), Some(false));
    assert_eq!(pd_unpack_slot(Some(&arg("float"))), Some(false));
    assert_eq!(pd_unpack_slot(Some(&arg("s"))), Some(true));
    assert_eq!(pd_unpack_slot(Some(&arg("symbol"))), Some(true));
    assert_eq!(pd_unpack_slot(Some(&arg("p"))), None);
    assert_eq!(pd_unpack_slot(Some(&arg("x"))), Some(false));
    assert_eq!(
        pd_unpack_out(true, &s("foo")),
        Some(vec![s("symbol"), s("foo")])
    );
    assert_eq!(pd_unpack_out(false, &f(3.0)), Some(vec![f(3.0)]));
    assert_eq!(pd_unpack_out(true, &f(3.0)), None);
    assert_eq!(pd_unpack_out(false, &s("foo")), None);
}

/// `tests/patches/simsym/pss_a_print.pd` without its tone: six boxes printed straight and three through `unpack`,
/// libpd's 13 lines in order.
#[test]
fn list_led_boxes_print_and_unpack_as_pd() {
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b b b b b;\n#X msg 0 0 list 0 7;\n#X msg 0 0 list foo 3;\n\
        #X msg 0 0 foo 3;\n#X msg 0 0 list foo;\n#X msg 0 0 list;\n#X msg 0 0 list 2 foo 7;\n\
        #X obj 0 0 print m1;\n#X obj 0 0 print m2;\n#X obj 0 0 print m3;\n#X obj 0 0 print m4;\n\
        #X obj 0 0 print m5;\n#X obj 0 0 print m6;\n#X obj 0 0 unpack f f;\n#X obj 0 0 unpack s f;\n\
        #X obj 0 0 unpack f s f;\n#X obj 0 0 print u1a;\n#X obj 0 0 print u1b;\n#X obj 0 0 print u3a;\n\
        #X obj 0 0 print u3b;\n#X obj 0 0 print u6a;\n#X obj 0 0 print u6b;\n#X obj 0 0 print u6c;\n\
        #X connect 0 0 1 0;\n#X connect 1 5 2 0;\n#X connect 1 4 3 0;\n#X connect 1 3 4 0;\n#X connect 1 2 5 0;\n\
        #X connect 1 1 6 0;\n#X connect 1 0 7 0;\n#X connect 2 0 8 0;\n#X connect 3 0 9 0;\n#X connect 4 0 10 0;\n\
        #X connect 5 0 11 0;\n#X connect 6 0 12 0;\n#X connect 7 0 13 0;\n#X connect 2 0 14 0;\n\
        #X connect 4 0 15 0;\n#X connect 7 0 16 0;\n#X connect 14 0 17 0;\n#X connect 14 1 18 0;\n\
        #X connect 15 0 19 0;\n#X connect 15 1 20 0;\n#X connect 16 0 21 0;\n#X connect 16 1 22 0;\n\
        #X connect 16 2 23 0;\n";
    pd_prints(
        body,
        &[
            "m1: 0 7",
            "u1b: 7",
            "u1a: 0",
            "m2: list foo 3",
            "m3: foo 3",
            "u3b: 3",
            "u3a: symbol foo",
            "m4: symbol foo",
            "m5: bang",
            "m6: 2 foo 7",
            "u6c: 7",
            "u6b: symbol foo",
            "u6a: 2",
        ],
    );
    // `pss_b_unps0print`: `[list foo 3( -> [unpack s 0]`, outlets right to left.
    pd_prints(
        "#X obj 0 0 loadbang;\n#X msg 0 0 list foo 3;\n#X obj 0 0 unpack s 0;\n#X obj 0 0 print a;\n\
         #X obj 0 0 print b;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 1 4 0;\n#X connect 2 0 3 0;\n",
        &["b: 3", "a: symbol foo"],
    );
    // A `set` box and a `,` box send Pd's list too.
    pd_prints(
        "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 set list 1 2;\n#X msg 0 0 0;\n\
         #X obj 0 0 print P;\n#X connect 0 0 1 0;\n#X connect 1 1 2 0;\n#X connect 2 0 3 0;\n#X connect 1 0 3 0;\n\
         #X connect 3 0 4 0;\n",
        &["P: 1 2"],
    );
    pd_prints(
        "#X obj 0 0 loadbang;\n#X msg 0 0 list 3 4 \\, list 5 6;\n#X obj 0 0 print P;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n",
        &["P: 3 4", "P: 5 6"],
    );
}

/// The lifted classes' messages on the static schedule's own plan (the public build's), as `simpack_tests`
/// reads them: every float set into a `sig~`, in order.
fn pd_sigs(body: &str) -> Vec<f32> {
    let mut out = None;
    for m in PD {
        let p = pt(body, m);
        let plan = ControlPlan::build(&p)
            .unwrap_or_else(|e| panic!("{:?}: {}", m, e))
            .expect("engaged");
        assert!(plan.queue.is_none() && plan.timed.is_none(), "{:?}", m);
        let v: Vec<f32> = plan
            .root_ops
            .iter()
            .filter_map(|o| match o {
                CtlOp::SigSet { v, .. } => Some(*v),
                _ => None,
            })
            .collect();
        if let Some(w) = &out {
            assert_eq!(&v, w, "{:?}", m);
        }
        out = Some(v);
    }
    out.expect("two modes")
}

/// `msg -> [class]`, outlet `o` of it / 40 into a `sig~` (nodes 0 loadbang, 1 msg, 2 class, 3 `/ 40`, 4 sig~).
fn into_sig(msg: &str, class: &str, o: usize) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X obj 0 0 {};\n#X obj 0 0 / 40;\n#X obj 0 0 sig~;\n\
         #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 {} 3 0;\n#X connect 3 0 4 0;\n\
         #X connect 4 0 5 0;\n",
        msg, class, o
    )
}

/// The loadbang-only shapes whose float atoms reach a signal object build on the static schedule in the pd modes
/// (`tests/cases/simsym.mk`, `listsel.mk`'s `plsel_d_static`); hvcc mode keeps the old refusal.
#[test]
fn symbol_holding_lists_into_signals() {
    // plsel_d_static: `[list foo 3( -> [unpack s 0]`.
    assert_eq!(
        pd_sigs(&into_sig("list foo 3", "unpack s 0", 1)),
        [3.0 / 40.0]
    );
    // pss_d_anyth: `[foo 3( -> [unpack s f]`; `symbol` slots too.
    assert_eq!(pd_sigs(&into_sig("foo 3", "unpack s f", 1)), [3.0 / 40.0]);
    assert_eq!(
        pd_sigs(&into_sig("foo 3", "unpack symbol float", 1)),
        [3.0 / 40.0]
    );
    // pss_e_split: `[list foo 3( -> [list split 1]`, the tail `3`; `list length` counts the symbol.
    assert_eq!(
        pd_sigs(&into_sig("list foo 3", "list split 1", 1)),
        [3.0 / 40.0]
    );
    assert_eq!(
        pd_sigs(&into_sig("list foo 3", "list length", 0)),
        [2.0 / 40.0]
    );
    // `[list 2 foo 7( -> [unpack f s f]` outlet 2; pss_g_floats: `[list 0.5 7( -> [unpack f f]`.
    assert_eq!(
        pd_sigs(&into_sig("list 2 foo 7", "unpack f s f", 2)),
        [7.0 / 40.0]
    );
    assert_eq!(
        pd_sigs(&into_sig("list 0.5 7", "unpack f f", 1)),
        [7.0 / 40.0]
    );
    assert_eq!(
        pd_sigs(&into_sig("list 0.5 7", "unpack 0 0", 0)),
        [0.5 / 40.0]
    );
    // `[foo 3( -> [route foo]`: the case matches the selector and sends `3` (absarg_tests.rs: `route` symbol cases).
    assert_eq!(pd_sigs(&into_sig("foo 3", "route foo", 0)), [3.0 / 40.0]);
    for body in [
        into_sig("list foo 3", "unpack s 0", 1),
        into_sig("foo 3", "unpack s f", 1),
        into_sig("list foo 3", "list split 1", 1),
        into_sig("list 0.5 7", "unpack f f", 1),
    ] {
        let e = build_in(&body, CompatMode::Hvcc).unwrap_err();
        assert!(
            e.text().contains("value computation is not modelled"),
            "{}",
            e
        );
    }
}

/// What stays refused: Pd's type mismatch and a `pack` symbol slot into `f` (the run-time queue refuses it too); a pointer slot
/// into a signal object is the static schedule's, which the run-time queue builds. A symbol itself into a signal object's path through `/` (which takes numbers) is Pd's post, `/` sending
/// nothing.
#[test]
fn symbols_into_signals_and_mismatches_stay_refused() {
    let lifted = |b: &str, m| ControlPlan::build_mode_lift(&pt(b, m), false, true);
    for m in PD {
        let p = lifted(&into_sig("list foo 3", "unpack s 0", 0), m)
            .unwrap_or_else(|e| panic!("{:?}: {}", m, e))
            .expect("engaged");
        assert!(
            p.root_ops
                .iter()
                .any(|o| matches!(o, CtlOp::Print { label, atoms }
                if label == "error" && atoms.first() == Some(&MAtom::Sym("/:".into())))),
            "{:?}",
            m
        );
        let e = lifted(&into_sig("foo 3", "unpack f f", 1), m).unwrap_err();
        assert!(
            e.text().contains(super::PD_UNPACK_TYPE_REFUSAL),
            "{:?}: {}",
            m,
            e
        );
        let into_float = into_sig("symbol foo", "pack s 5", 0).replace("/ 40", "f");
        let e = build_in(&into_float, m).unwrap_err();
        assert!(
            e.text().contains("value computation is not modelled"),
            "{:?}: {}",
            m,
            e
        );
        // Into `/` the list `foo 5` is Pd's post too.
        let p = build_in(&into_sig("symbol foo", "pack s 5", 0), m);
        let ops = p.expect("builds").expect("engaged").root_ops;
        assert!(
            matches!(&ops[..], [CtlOp::Print { label, atoms }]
                if label == "error" && atoms.first() == Some(&MAtom::Sym("/:".into()))),
            "{m:?}: {ops:?}"
        );
        // A pointer slot's class-level refusal is built on the run-time queue, which posts Pd's type mismatch.
        let got = build_in(&into_sig("3 4", "unpack p f", 0), m);
        assert!(
            crate::control::plan::qfallback_tests::fell_back(&got),
            "{:?}: {:?}",
            m,
            got
        );
    }
    // A print-only mismatch and pointer slot: Pd posts an error, which the schedule does not model.
    for (msg, class) in [("foo 3", "unpack f f"), ("3 4", "unpack p f")] {
        pd_refusal(
            &format!(
                "#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X obj 0 0 {};\n#X obj 0 0 print a;\n\
                 #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 1 3 0;\n",
                msg, class
            ),
            super::PD_UNPACK_TYPE_REFUSAL,
        );
    }
}
