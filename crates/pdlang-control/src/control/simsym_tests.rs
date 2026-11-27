//! Symbol values on the static loadbang schedule in the pd modes: `symbol` (a word, a `$0-` word, `set`, its right
//! inlet, bare), `pack` with symbol slots (`s s`, `0 s`, an anything), symbol message boxes (`symbol x`, an anything,
//! `set`), `trigger`'s `a` / `s` outlets and `$k` of a symbol, and `list prepend` / `append` on a symbol. Each expected
//! print is libpd's trace of the probe of the same shape (`harness/testdata/simvalue-cycle285/probes/p339*`, rows of
//! `vanobj-pd`). A symbol into a box that takes numbers, a generic message into a `trigger` float / symbol outlet and a
//! message box's editing methods are refused by name; hvcc mode keeps every hash refusal and its text.
use crate::control::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    insert_binop_vars(&p)
}

fn build_in(body: &str, mode: CompatMode) -> Result<Option<ControlPlan>, String> {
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
        assert!(e.contains(want), "{:?}: {}", m, e);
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
    // A float into a symbol slot: Pd's "pack_float: wrong type".
    pd_refusal(
        "#X obj 0 0 loadbang;\n#X msg 0 0 7;\n#X obj 0 0 pack s s;\n#X obj 0 0 print P;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        "\"wrong type\"",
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
    // An anything into a `trigger` float outlet: Pd's "generic messages can only be converted to 'b' or 'a'".
    pd_refusal(
        "#X obj 0 0 loadbang;\n#X msg 0 0 foo;\n#X obj 0 0 t f;\n#X obj 0 0 print F;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        "converted to 'b' or 'a'",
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

/// A symbol into a box that takes numbers (Pd posts and the box does nothing) is refused naming the box.
#[test]
fn symbol_into_a_number_box_is_refused_by_name() {
    pd_refusal(
        "#X obj 0 0 loadbang;\n#X obj 0 0 symbol foo;\n#X obj 0 0 + 1;\n#X obj 0 0 print P;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        "a symbol message into `+`, which takes numbers",
    );
    pd_refusal(
        "#X obj 0 0 loadbang;\n#X msg 0 0 symbol foo;\n#X obj 0 0 t a;\n#X obj 0 0 f;\n#X obj 0 0 print P;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
        "a symbol message into `f`, which takes numbers",
    );
    // A message box straight into such a box (one reaching a print, as here, or not).
    pd_refusal(
        "#X obj 0 0 loadbang;\n#X msg 0 0 symbol foo;\n#X obj 0 0 f;\n#X obj 0 0 print P;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        "a symbol message into `f`, which takes numbers",
    );
    pd_refusal(
        "#X obj 0 0 loadbang;\n#X msg 0 0 symbol foo;\n#X obj 0 0 + 1;\n#X obj 0 0 s x;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        "a symbol message into `+`, which takes numbers",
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
    assert!(e.contains(SYMBOL_HASH_ARG_REFUSAL), "{}", e);
    let e = build_in(
        "#X obj 0 0 loadbang;\n#X msg 0 0 7;\n#X obj 0 0 pack s s;\n#X obj 0 0 print P;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        CompatMode::Hvcc,
    )
    .unwrap_err();
    assert!(e.contains("ERROR_PACK_FLOAT_ARGUMENTS"), "{}", e);
    let e = build_in(
        "#X obj 0 0 loadbang;\n#X msg 0 0 symbol foo;\n#X obj 0 0 f;\n#X obj 0 0 print P;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        CompatMode::Hvcc,
    )
    .unwrap_err();
    assert!(e.contains("hvcc's `__var` stores its hash"), "{}", e);
}
