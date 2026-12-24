use super::*;
use crate::pdparse::parse_patch_hvcc as parse_patch;

fn load(rel: &str) -> Patch {
    load_in("crates/pdlang-control/testdata/fm8", rel)
}

/// The compliance suite's hvcc-mode refusal patch `rel` (`tests/patches/hvrefused/`, also its `refused` rows).
fn hvrefused(rel: &str) -> Patch {
    load_in("tests/patches/hvrefused", rel)
}

/// The probe `rel` in `dir` (relative to the repository root), loaded in hvcc mode.
fn load_in(dir: &str, rel: &str) -> Patch {
    let path = format!(
        "{}/{}/{}",
        concat!(env!("CARGO_MANIFEST_DIR"), "/../.."),
        dir,
        rel
    );
    let text = std::fs::read_to_string(&path).expect("probe");
    super::hvcc_test::load_patch_file(&path, &text).expect("loads")
}

/// The root print calls of a static plan, as `<label>: <atoms>` (symbols as text, floats `%g`-like).
fn prints(p: &Patch) -> Vec<String> {
    let plan = ControlPlan::build(p).expect("lowers").expect("engaged");
    plan.root_ops
        .iter()
        .filter_map(|o| match o {
            CtlOp::Print { label, atoms } => Some(format!(
                "{}: {}",
                label,
                atoms
                    .iter()
                    .map(|a| match a {
                        MAtom::Bang => "bang".to_string(),
                        MAtom::F(v) => format!("{}", v),
                        MAtom::Stop => "stop".to_string(),
                        MAtom::Sym(s) => s.clone(),
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            )),
            _ => None,
        })
        .collect()
}

#[test]
fn bf10_trigger_s_into_print() {
    assert_eq!(
        prints(&load("probes/p72d_trigger_s_casts.pd")),
        vec![
            "S: bang",
            "S: float",
            "S: symbol dog",
            "S: foo bar",
            "S: stop"
        ]
    );
    assert_eq!(
        prints(&load("probes/p72e_trigger_mixed_s_symbol.pd")),
        vec![
            "Pa: symbol stop",
            "Ps: symbol stop",
            "Pb: bang",
            "Pa: 5",
            "Pf: 5",
            "Ps: float",
            "Pb: bang"
        ]
    );
}

#[test]
fn bf10_trigger_s_elsewhere_keeps_refusal() {
    let e = ControlPlan::build(&hvrefused("e72b_trigger_s_into_float.pd")).expect_err("refused");
    assert!(e.text().ends_with(TRIGGER_S_REFUSAL), "{}", e);
    // a `t s` with an edge into a print's inlet 0 AND one into a float: refused (not every edge is a print)
    let pd = "#N canvas 0 0 400 300 10;\n#X obj 10 10 loadbang;\n#X msg 10 40 3;\n#X obj 10 70 t s s;\n\
                  #X obj 10 100 print P;\n#X obj 100 100 f;\n#X obj 100 130 print F;\n#X connect 0 0 1 0;\n\
                  #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 1 4 0;\n#X connect 4 0 5 0;\n";
    let e = ControlPlan::build(&super::hvcc_test::load_patch_file("t_s_s.pd", pd).expect("loads"))
        .expect_err("refused");
    assert!(e.text().ends_with(TRIGGER_S_REFUSAL), "{}", e);
    let _ = parse_patch;
}

#[test]
fn bf10_cast_s_rule() {
    assert_eq!(
        cast_s(&[MAtom::Bang]),
        Some(vec![MAtom::Sym("bang".into())])
    );
    assert_eq!(
        cast_s(&[MAtom::F(3.0), MAtom::F(4.0)]),
        Some(vec![MAtom::Sym("float".into())])
    );
    let m = vec![MAtom::Sym("symbol".into()), MAtom::Sym("x".into())];
    assert_eq!(cast_s(&m), Some(m.clone()));
    assert_eq!(cast_s(&[MAtom::Stop]), Some(vec![MAtom::Stop]));
    assert_eq!(cast_s(&[]), None);
    assert_eq!(
        cast_s(&[MAtom::Sym(format!("{}3:foo", HASH_TAG))]),
        None,
        "a hash element: cCast_onMessage's default case sends nothing"
    );
}

#[test]
fn bf11_pack_symbol_left_stores_hash() {
    assert_eq!(hv_hash_str("foo"), 0x8FEA_6375);
    assert_eq!(hv_hash_str("symbol"), 0x06D6_0E6E);
    assert_eq!(
        prints(&load("probes/p72f_pack_symbol_left.pd")),
        vec!["K: 0x8FEA6375 5 0", "K: 7 5 0", "K: 0x6D60E6E 0x27F6E557 0"]
    );
    let e =
        ControlPlan::build(&hvrefused("e72c_pack_symbol_left_into_float.pd")).expect_err("refused");
    assert!(e.text().contains("a symbol into `f` / `float`"), "{}", e);
}
