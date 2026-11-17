//! A symbol atom `;` / `,` in a message box (Pd 0.51+ writes `\\\;` / `\\\,`): the tree keeps it one atom of the
//! box, the patch keeps its raw token for the control layer, and [`pdlex::restore_raw`] reads that token as Pd's
//! loaded box holds it (the libpd / pdlang modes' view; hvcc mode splits the raw text as hvcc does).

use super::*;
use crate::pdlex::{restore_raw, Restored};

const SRC: &str = "#N canvas 0 0 1 1 10;\n\
    #X msg 0 0 set 9 9 9 \\\\\\; 1 2 3 \\\\\\;;\n\
    #X msg 0 20 addline a \\\\\\, b \\; pd dsp 1;\n\
    #X obj 0 40 text define -k \\$0-t;\n\
    #A set 1 2 \\;;\n\
    #X connect 0 0 2 0;\n\
    #X connect 1 0 2 0;\n";

#[test]
fn an_escaped_separator_symbol_is_one_atom_of_its_box() {
    let f = PdFile::parse("t.pd", SRC);
    assert!(f.diags.is_empty(), "{:?}", f.diags);
    let root = &f.canvases[0];
    assert_eq!(root.items.len(), 3);
    let atoms = |i: usize| match &root.items[i].kind {
        ItemKind::Msg { atoms } => atoms.clone(),
        k => panic!("not a msg: {:?}", k),
    };
    let a = atoms(0);
    let v: Vec<&str> = a.iter().map(|t| t.text.as_str()).collect();
    assert_eq!(v, ["set", "9", "9", "9", "\\;", "1", "2", "3", "\\;"]);
    assert!(a.iter().all(|t| t.kind != Kind::EscSemi));
    let b = atoms(1);
    let kinds: Vec<&Kind> = b.iter().map(|t| &t.kind).collect();
    assert_eq!(
        kinds,
        [
            &Kind::Symbol,
            &Kind::Symbol,
            &Kind::Symbol,
            &Kind::Symbol,
            &Kind::EscSemi,
            &Kind::Symbol,
            &Kind::Symbol,
            &Kind::Float(1.0)
        ]
    );
    assert_eq!(b[2].text, "\\,");
}

#[test]
fn the_patch_keeps_the_raw_token_and_pd_reads_it_as_the_symbol() {
    let p = PdFile::parse("t.pd", SRC).to_patch(PRODUCTION).unwrap();
    assert_eq!(
        p.nodes[0].body,
        ["set", "9", "9", "9", "\\\\\\;", "1", "2", "3", "\\\\\\;"]
    );
    assert_eq!(
        p.nodes[1].body,
        ["addline", "a", "\\\\\\,", "b", "\\;", "pd", "dsp", "1"]
    );
    let r: Vec<Option<Restored>> = p.nodes[1].body.iter().map(|t| restore_raw(t)).collect();
    assert_eq!(
        r,
        [
            Some(Restored::Symbol("addline".into())),
            Some(Restored::Symbol("a".into())),
            Some(Restored::Symbol(",".into())),
            Some(Restored::Symbol("b".into())),
            Some(Restored::Semi),
            Some(Restored::Symbol("pd".into())),
            Some(Restored::Symbol("dsp".into())),
            Some(Restored::Float(1.0)),
        ]
    );
    // the `-k` record's `\;` stays a separator of the text's contents
    assert_eq!(p.nodes[2].body, ["set", "1", "2", "\\;"]);
    assert_eq!(restore_raw(&p.nodes[2].body[3]), Some(Restored::Semi));
}

/// The legacy record view reads the same raw tokens: neither front-end profile splits the atom.
#[test]
fn both_profiles_keep_the_raw_token() {
    let f = PdFile::parse("t.pd", SRC);
    let h = f.to_patch(Compat::Hvcc).unwrap();
    let l = f.to_patch(Compat::Pdparse).unwrap();
    assert_eq!(h.nodes[0].body, l.nodes[0].body);
    assert_eq!(h.nodes[1].body, l.nodes[1].body);
}
