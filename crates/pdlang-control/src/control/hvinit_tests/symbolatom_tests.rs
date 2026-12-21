//! hvcc mode lowers a connected `symbolatom` (libs/pd/symbolatom.pd = `[inlet] -> [symbol $1] -> [outlet]`, a `__var`
//! that starts as hash(`symbolatom`)); every shape that lets the stored hash escape a print keeps the refusal. The pd
//! modes lower it as Pd's symbol atom box (src/g_text.c `gatom_*`). The hvcc-measured forms are the forms batch's `f84_sa01..08` (the compliance suite's
//! `tests/patches/hvfctl/hvfctl-f84_sa*.pd`).

use super::*;
use crate::pdparse::CompatMode;
use pdlang_front::diag::Diag;
use pdlang_front::ids::NodeId;

const H: &str = "#N canvas 0 0 900 700 10;\n";

fn plan(pd: &str) -> Result<Option<ControlPlan>, Diag> {
    ControlPlan::build(&desugar_gui(&parse_patch(pd).expect("parses")))
}

pub(super) fn lines(pd: &str) -> Vec<String> {
    pd_lines(&desugar_gui(&parse_patch(pd).expect("parses")))
}

/// "label: atoms" of every loadbang-instant print of the desugared patch `p`.
pub(super) fn pd_lines(p: &Patch) -> Vec<String> {
    let p = ControlPlan::build(p).expect("lowers").expect("engaged");
    p.root_ops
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
                Some(format!("{}: {}", label, t.join(" ")))
            }
            _ => None,
        })
        .collect()
}

/// `[loadbang] -> [symbolatom] -> <tail>`; `tail` is the objects from node 2 on and their connections.
fn from_load(tail: &str) -> String {
    format!(
        "{H}#X obj 20 20 loadbang;\n#X symbolatom 20 50 10 0 0 0 - - -;\n{tail}#X connect 0 0 1 0;\n"
    )
}

#[test]
fn hash_of_the_class_name_on_a_bang() {
    let pd = from_load("#X obj 20 80 print o0;\n#X connect 1 0 2 0;\n");
    assert_eq!(
        lines(&pd),
        vec![format!("o0: 0x{:X}", hv_hash_str("symbolatom"))]
    );
    assert_eq!(hv_hash_str("symbolatom"), 0x99B9_39E0);
}

#[test]
fn float_is_stored_and_forwarded_a_symbol_stores_its_first_hash() {
    let pd = format!(
        "{H}#X obj 20 20 loadbang;\n#X obj 20 40 t b b;\n#X msg 20 60 3;\n#X msg 80 60 bang;\n\
         #X symbolatom 20 90 10 0 0 0 - - -;\n#X obj 20 120 print o0;\n#X connect 0 0 1 0;\n#X connect 1 1 2 0;\n\
         #X connect 2 0 4 0;\n#X connect 1 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n"
    );
    assert_eq!(lines(&pd), vec!["o0: 3", "o0: 3"]);
    // `set foo` forwards the message and stores hash(`set`) (hvcc's msg_getHash(m, 0)).
    let pd = format!(
        "{H}#X obj 20 20 loadbang;\n#X obj 20 40 t b b;\n#X msg 20 60 set foo;\n#X msg 80 60 bang;\n\
         #X symbolatom 20 90 10 0 0 0 - - -;\n#X obj 20 120 print o0;\n#X connect 0 0 1 0;\n#X connect 1 1 2 0;\n\
         #X connect 2 0 4 0;\n#X connect 1 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n"
    );
    assert_eq!(
        lines(&pd),
        vec![
            "o0: set foo".to_string(),
            format!("o0: 0x{:X}", hv_hash_str("set"))
        ]
    );
}

/// `pd` parsed in the pd mode `mode` and desugared.
fn in_mode(pd: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdparse::parse_patch(pd).expect("parses");
    p.compat = mode;
    desugar_gui(&p)
}

/// `[loadbang] -> [t b b ...]` sending each of `msgs` (in order) into a symbolatom wired to `[print o0]`.
fn methods(msgs: &[&str]) -> String {
    let k = msgs.len();
    let mut s = format!(
        "{H}#X obj 20 20 loadbang;\n#X obj 20 40 t{};\n",
        " b".repeat(k)
    );
    for m in msgs {
        s += &format!("#X msg 20 60 {};\n", m);
    }
    s += "#X symbolatom 20 90 10 0 0 0 - - -;\n#X obj 20 120 print o0;\n#X connect 0 0 1 0;\n";
    for i in 0..k {
        // the trigger fires right to left: outlet k-1 sends the first message
        s += &format!(
            "#X connect 1 {} {} 0;\n#X connect {} 0 {} 0;\n",
            k - 1 - i,
            2 + i,
            2 + i,
            2 + k
        );
    }
    s + &format!("#X connect {} 0 {} 0;\n", 2 + k, 3 + k)
}

/// The pd modes lower a connected symbolatom as Pd's symbol atom box (src/g_text.c `gatom_*`): the lines are
/// libpd's trace of the suite's `tests/patches/symatom/syat_meth.pd` and `syat_nometh.pd`.
#[test]
fn pd_modes_lower_the_symbol_atom_box() {
    let pd = methods(&[
        "bang",
        "5",
        "set bar",
        "bang",
        "list",
        "list baz 1",
        "1 2",
        "symbol",
        "set 7",
        "float 3",
        "set",
    ]);
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        assert_eq!(
            pd_lines(&in_mode(&pd, mode)),
            vec![
                "o0: symbol ",
                "o0: symbol float",
                "o0: symbol bar",
                "o0: symbol bar",
                "o0: symbol baz",
                "o0: symbol float",
                "o0: symbol ",
                "o0: symbol float",
            ],
            "{:?}",
            mode
        );
        // a selector it has no method for: Pd's post, and the stored symbol is kept
        assert_eq!(
            pd_lines(&in_mode(&methods(&["symbol hi", "foo bar", "bang"]), mode)),
            vec![
                "o0: symbol hi",
                "error: gatom: no method for 'foo'",
                "o0: symbol hi"
            ],
            "{:?}",
            mode
        );
    }
}

/// A send name is a generated `send` of the output to the name (Pd gives the box no outlet then); a receive name sent
/// to in the patch is a generated `receive` into it (no inlet then), tagged with the box so it binds where the box is
/// created (the suite's `tests/patches/symatom/syat_names.pd` checks the trace against libpd's).
#[test]
fn pd_modes_send_and_receive_names() {
    let pd = format!(
        "{H}#X obj 20 20 loadbang;\n#X obj 20 50 t b b;\n#X msg 20 80 symbol one;\n#X msg 20 110 symbol two;\n\
         #X symbolatom 20 140 10 0 0 0 - - ss 0;\n#X obj 20 170 r ss;\n#X obj 20 200 print viass;\n\
         #X obj 20 230 s rr;\n#X symbolatom 20 260 10 0 0 0 - rr - 0;\n#X obj 20 290 print fromrr;\n\
         #X obj 20 320 r rr;\n#X obj 20 350 print plainrr;\n#X connect 0 0 1 0;\n#X connect 1 1 2 0;\n\
         #X connect 1 0 3 0;\n#X connect 2 0 4 0;\n#X connect 3 0 7 0;\n#X connect 5 0 6 0;\n\
         #X connect 8 0 9 0;\n#X connect 10 0 11 0;\n"
    );
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let p = in_mode(&pd, mode);
        for (atom, class, name, out) in [(4, "send", "ss", true), (8, "receive", "rr", false)] {
            assert!(
                super::super::symvals::is_symatom_box(
                    p.node(NodeId::from_untyped(atom)).expect("atom")
                ),
                "{:?}",
                mode
            );
            let g = p
                .nodes
                .iter()
                .find(|n| n.name == class && n.body.first().is_some_and(|b| b == GUI_GEN_TAG))
                .expect("generated box");
            assert_eq!(g.args, vec![Arg::Sym(name.into())]);
            assert_eq!(g.body[2], atom.to_string());
            let (src, dst) = if out {
                (atom, g.index)
            } else {
                (g.index.untyped(), NodeId::from_untyped(atom))
            };
            assert!(
                p.edges
                    .iter()
                    .any(|e| e.src_node == NodeId::from_untyped(src) && e.dst_node == dst),
                "{:?}",
                mode
            );
        }
    }
}

/// The shapes the pd modes leave as a placeholder, each refused with [`PD_SYMBOLATOM_REFUSAL`]: a send name equal
/// to the receive name, a connection out of a box with a send name (Pd gives it no outlet), into one with a receive
/// name (no inlet), and a `$` name.
#[test]
fn pd_modes_refuse_the_shapes_pd_does_not_build() {
    use super::super::symvals::PD_SYMBOLATOM_REFUSAL;
    let shapes = [
        "#X symbolatom 20 50 10 0 0 0 - x x;\n#X obj 20 80 s x;\n#X connect 0 0 2 0;\n",
        "#X symbolatom 20 50 10 0 0 0 - - y;\n#X obj 20 80 print o0;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        "#X symbolatom 20 50 10 0 0 0 - z -;\n#X obj 20 80 print o0;\n#X obj 20 110 s z;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n#X connect 0 0 3 0;\n",
        "#X symbolatom 20 50 10 0 0 0 - - \\$1;\n#X connect 0 0 1 0;\n",
    ];
    for (i, tail) in shapes.iter().enumerate() {
        let pd = format!("{H}#X obj 20 20 loadbang;\n{tail}");
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let e = ControlPlan::build(&in_mode(&pd, mode)).unwrap_err();
            assert!(
                e.text().contains(PD_SYMBOLATOM_REFUSAL),
                "shape {} {:?}: {}",
                i,
                mode,
                e
            );
        }
    }
}

/// hit_43's shape: the box's empty symbol into `[+ 1]` is Pd's `+: no method for 'symbol'` post (src/x_arithmetic.c:
/// a bang and a float method only), and the `+` sends nothing.
#[test]
fn pd_modes_post_a_symbol_into_an_arithmetic_box() {
    let pd = from_load(
        "#X obj 20 80 + 1;\n#X obj 20 110 print o0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
    );
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        assert_eq!(
            pd_lines(&in_mode(&pd, mode)),
            vec!["error: +: no method for 'symbol'"],
            "{:?}",
            mode
        );
    }
}

#[test]
fn the_hash_reaching_more_than_a_print_is_refused() {
    // arithmetic: hvcc's binop ignores a message whose first element is not a float, so the hash is dropped
    // (psa_arith, measured against hvcc): it lowers, with no output.
    assert!(lines(&from_load(
        "#X obj 20 80 + 1;\n#X obj 20 110 print o0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
    ))
    .is_empty());
    // the signal graph
    let e = plan(&from_load(
        "#X obj 20 80 sig~;\n#X obj 20 110 dac~;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
    ))
    .unwrap_err();
    assert!(e.text().contains(SYMBOLATOM_REFUSAL), "{}", e);
}

#[test]
fn a_symbol_into_the_var_reaching_more_than_a_print_is_refused() {
    let pd = format!(
        "{H}#X obj 20 20 loadbang;\n#X msg 20 40 symbol foo;\n#X symbolatom 20 70 10 0 0 0 - - -;\n\
         #X obj 20 100 sig~;\n#X obj 20 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n"
    );
    assert!(plan(&pd).is_err());
}
