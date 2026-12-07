//! A message box atom is a number as the mode reads it (`pdlang_front::pdlex::atom_float`): in libpd / pdlang mode
//! Pd's float rule (src/m_binbuf.c `binbuf_text`), where `inf`, `nan`, `infinity` (any case, optional sign) and a
//! leading `+` (`+5`) are symbols; in hvcc mode Rust's parse, which reads them as numbers as hvcc's Python `float()`
//! does. The renders against libpd are the compliance test suite's `atyp_` rows (tests/cases/atomtype.mk).
use super::super::desugar::numeric_list_msg;
use super::super::*;
use super::parse_msg_tokens_pd;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn msg_node(body: &str) -> Node {
    Node {
        index: 0,
        kind: NodeKind::Placeholder,
        name: "msg".into(),
        args: Vec::new(),
        body: body.split(' ').map(String::from).collect(),
    }
}

fn atoms(mode: CompatMode, body: &str, allow_sym: bool) -> Result<Vec<BoxAtom>, String> {
    let n = msg_node(body);
    parse_msg_tokens_pd(mode, &n, &n.body, allow_sym, false)
}

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

#[test]
fn message_atoms_inf_and_plus_are_symbols_in_the_pd_modes() {
    let sym = |s: &str| BoxAtom::Lit(MAtom::Sym(s.to_string()));
    for m in PD_MODES {
        assert_eq!(
            atoms(m, "inf 2", true),
            Ok(vec![sym("inf"), BoxAtom::Lit(MAtom::F(2.0))])
        );
        assert_eq!(atoms(m, "+5", true), Ok(vec![sym("+5")]));
        assert_eq!(
            atoms(m, "-Infinity NaN", true),
            Ok(vec![sym("-Infinity"), sym("NaN")])
        );
        // Where the static schedule takes no symbol, the atom is refused as any other symbol is.
        let e = atoms(m, "inf", false).expect_err("a symbol");
        assert!(e.contains("symbol atom `inf`"), "{}", e);
        assert!(atoms(m, "+5", false).is_err());
        assert_eq!(atoms(m, "1.e5 -0", false).map(|v| v.len()), Ok(2));
    }
}

#[test]
fn message_atoms_inf_and_plus_are_numbers_in_hvcc_mode() {
    let hv = |s: &str| atoms(CompatMode::Hvcc, s, false);
    assert_eq!(
        hv("inf +5"),
        Ok(vec![
            BoxAtom::Lit(MAtom::F(f32::INFINITY)),
            BoxAtom::Lit(MAtom::F(5.0))
        ])
    );
    match hv("nan").as_deref() {
        Ok([BoxAtom::Lit(MAtom::F(v))]) => assert!(v.is_nan()),
        other => panic!("{:?}", other),
    }
}

#[test]
fn numeric_list_msg_follows_the_mode() {
    let patch = |m: CompatMode, body: &str| pt(&format!("#X msg 10 10 {};\n", body), m);
    for m in PD_MODES {
        assert!(numeric_list_msg(&patch(m, "2 3"), 0), "{:?}", m);
        assert!(!numeric_list_msg(&patch(m, "2 inf"), 0), "{:?}", m);
        assert!(!numeric_list_msg(&patch(m, "+5 2"), 0), "{:?}", m);
        assert!(!numeric_list_msg(&patch(m, "list 1 nan"), 0), "{:?}", m);
    }
    let hv = |body: &str| numeric_list_msg(&patch(CompatMode::Hvcc, body), 0);
    assert!(hv("2 inf") && hv("+5 2") && hv("2 3"));
}
