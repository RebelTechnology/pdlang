//! hvcc mode lowers a connected `symbolatom` (libs/pd/symbolatom.pd = `[inlet] -> [symbol $1] -> [outlet]`, a `__var`
//! that starts as hash(`symbolatom`)); the pd modes and every shape that lets the stored hash escape a print keep the
//! refusal. The hvcc-measured forms are the forms batch's `f84_sa01..08` (the compliance suite's
//! `tests/patches/hvfctl/hvfctl-f84_sa*.pd`) and `844c83ab:harness/testdata/symbolatom-cycle221/`.

use super::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 900 700 10;\n";

fn plan(pd: &str) -> Result<Option<ControlPlan>, String> {
    ControlPlan::build(&desugar_gui(&parse_patch(pd).expect("parses")))
}

pub(super) fn lines(pd: &str) -> Vec<String> {
    let p = plan(pd).expect("lowers").expect("engaged");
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

#[test]
fn pd_modes_keep_the_refusal() {
    let pd = from_load("#X obj 20 80 print o0;\n#X connect 1 0 2 0;\n");
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let mut p = crate::pdparse::parse_patch(&pd).expect("parses");
        p.compat = mode;
        let e = ControlPlan::build(&p).unwrap_err();
        assert!(e.contains(SYMBOLATOM_REFUSAL), "{:?}: {}", mode, e);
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
    assert!(e.contains(SYMBOLATOM_REFUSAL), "{}", e);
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
