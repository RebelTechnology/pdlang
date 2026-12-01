//! A message box that starts with `list` on the pd modes' run-time queue (`qsim::pd_box_list`, the `unpack` arm of
//! `__slice`): Pd's box sends `list a b ...` as the list of the atoms after the selector (`messresponder_list`,
//! src/g_text.c at f009fd8d), so a float-led list reaches its consumers without the `list` word (`print` writes
//! `3 7`, src/x_interface.c `print_list`), and `unpack` splits a list's atoms, a symbol sent as `symbol s`
//! (`unpack_list`, src/x_connective.c). hvcc mode keeps hvcc's view. tests/cases/listsel.mk checks the same shapes
//! against libpd.
use super::{pd_box_list, pd_unpack_out};
use crate::control::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).unwrap();
    p.compat = mode;
    p
}

fn tval_text(v: &TVal) -> String {
    match v {
        TVal::Bang => "bang".to_string(),
        TVal::F(f) => format!("{}", f),
        TVal::S(s) => s.clone(),
    }
}

/// The queue's prints `label: atoms` for one host float `v` into `[r go]`, sorted (the order of a box's fan-out is
/// not what these tests pin).
fn prints(p: &Patch, v: f32) -> Vec<String> {
    let events: Vec<HostEvent> = vec![Err(512), Ok((hv_hash_str("go"), 0.0, vec![v])), Err(512)];
    let mut out: Vec<String> = build_queue(p)
        .unwrap()
        .run_host(48000.0, &events)
        .0
        .into_iter()
        .map(|(_, l, v)| {
            format!(
                "{}: {}",
                l,
                v.iter().map(tval_text).collect::<Vec<_>>().join(" ")
            )
        })
        .collect();
    out.sort();
    out
}

/// `[r go] -> [MSG( -> [print A]` and `-> [unpack ARGS] -> [print B]`, `[print C]`.
fn body(msg: &str, unpack: &str) -> String {
    format!(
        "#X obj 10 10 r go;\n#X msg 10 40 {};\n#X obj 10 80 print A;\n#X obj 100 80 {};\n\
         #X obj 100 120 print B;\n#X obj 200 120 print C;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 3 0;\n#X connect 3 0 4 0;\n#X connect 3 1 5 0;\n",
        msg, unpack
    )
}

/// The atoms of every `print A` statement of the plan.
fn print_a_atoms(q: &QueuePlan) -> Vec<Vec<QAtom>> {
    fn walk(b: &[QStmt], v: &mut Vec<Vec<QAtom>>) {
        for s in b {
            match s {
                QStmt::Print { label, atoms } if label == "A" => v.push(atoms.clone()),
                QStmt::If(_, a, c) => {
                    walk(a, v);
                    walk(c, v);
                }
                QStmt::Loop { body, .. } => walk(body, v),
                _ => {}
            }
        }
    }
    let mut v = Vec::new();
    for t in &q.targets {
        walk(&t.body, &mut v);
    }
    v
}

#[test]
fn a_float_led_list_box_reaches_print_and_unpack_without_its_list_word() {
    for mode in PD_MODES {
        let p = pt(&body("list \\$1 7", "unpack f f"), mode);
        // the float the host sends: `$1` a float, printed as the two floats alone (the plan also holds the
        // dispatch of a bang into `[r go]`, whose `$1` is no float and keeps the `list` word)
        let a_atoms = print_a_atoms(&build_queue(&p).unwrap());
        assert!(
            a_atoms
                .iter()
                .any(|a| matches!(a.as_slice(), [QAtom::F(_), QAtom::F(QV::K(v))] if *v == 7.0)),
            "{:?}: {:?}",
            mode,
            a_atoms
        );
        assert!(
            !a_atoms
                .iter()
                .any(|a| matches!(a.as_slice(), [QAtom::Sym(s), QAtom::F(_), ..] if s == "list")),
            "{:?}: {:?}",
            mode,
            a_atoms
        );
        assert_eq!(prints(&p, 3.0), ["A: 3 7", "B: 3", "C: 7"], "{:?}", mode);
    }
}

#[test]
fn a_symbol_led_list_box_keeps_its_list_word_and_unpack_sends_the_symbol() {
    for mode in PD_MODES {
        let p = pt(&body("list foo \\$1", "unpack s f"), mode);
        assert_eq!(
            prints(&p, 3.0),
            ["A: list foo 3", "B: symbol foo", "C: 3"],
            "{:?}",
            mode
        );
        let p = pt(&body("list \\$1 foo", "unpack f s"), mode);
        assert_eq!(
            prints(&p, 3.0),
            ["A: 3 foo", "B: 3", "C: symbol foo"],
            "{:?}",
            mode
        );
    }
}

#[test]
fn unpack_reads_another_selector_as_its_first_symbol() {
    for mode in PD_MODES {
        let p = pt(&body("foo \\$1", "unpack s f"), mode);
        assert_eq!(
            prints(&p, 3.0),
            ["A: foo 3", "B: symbol foo", "C: 3"],
            "{:?}",
            mode
        );
        // `symbol foo`: the list of one symbol (`pd_defaultsymbol`), nothing out of outlet 1
        let p = pt(&body("symbol foo", "unpack s f"), mode);
        assert_eq!(
            prints(&p, 3.0),
            ["A: symbol foo", "B: symbol foo"],
            "{:?}",
            mode
        );
        // a bang is the empty list: `unpack` sends nothing
        let p = pt(&body("bang", "unpack f f"), mode);
        assert_eq!(prints(&p, 3.0), ["A: bang"], "{:?}", mode);
    }
}

#[test]
fn a_one_atom_list_box_keeps_its_list_word_and_print_writes_it_as_pd_does() {
    for mode in PD_MODES {
        // `print_list` of one float writes the float, of one symbol `symbol s`
        let p = pt(&body("list \\$1", "unpack f f"), mode);
        assert_eq!(prints(&p, 3.0), ["A: 3", "B: 3"], "{:?}", mode);
        assert!(
            print_a_atoms(&build_queue(&p).unwrap())
                .iter()
                .any(|a| matches!(a.as_slice(), [QAtom::F(_)])),
            "{:?}",
            mode
        );
        let p = pt(&body("list foo", "unpack s f"), mode);
        assert_eq!(
            prints(&p, 3.0),
            ["A: symbol foo", "B: symbol foo"],
            "{:?}",
            mode
        );
    }
}

#[test]
fn hvcc_mode_keeps_the_list_word_and_hvccs_slice() {
    let p = pt(&body("list \\$1 7", "unpack f f"), CompatMode::Hvcc);
    let a_atoms = print_a_atoms(&build_queue(&p).unwrap());
    assert!(!a_atoms.is_empty());
    for a in a_atoms {
        assert!(
            matches!(a.as_slice(), [QAtom::Sym(s), _, QAtom::F(_)] if s == "list"),
            "{:?}",
            a
        );
    }
    // hvcc's `__slice 0 1` / `__slice 1 1` take the message's atoms as they come
    assert_eq!(prints(&p, 3.0), ["A: list 3 7", "B: list", "C: 3"]);
}

#[test]
fn the_box_and_outlet_helpers() {
    let f = |v: f32| QAtom::F(QV::K(v));
    let s = |x: &str| QAtom::Sym(x.into());
    assert_eq!(
        pd_box_list(vec![s("list"), f(0.0), f(7.0)]),
        [f(0.0), f(7.0)]
    );
    // `list 5` stays a list (a class with a list method takes it there, a box `5` by its float method)
    assert_eq!(pd_box_list(vec![s("list"), f(5.0)]), [s("list"), f(5.0)]);
    assert_eq!(
        pd_box_list(vec![s("list"), s("foo"), f(1.0)]),
        [s("list"), s("foo"), f(1.0)]
    );
    assert_eq!(pd_box_list(vec![s("list")]), [s("list")]);
    assert_eq!(pd_box_list(vec![s("foo"), f(1.0)]), [s("foo"), f(1.0)]);
    assert_eq!(pd_unpack_out(&f(2.0)), [f(2.0)]);
    assert_eq!(pd_unpack_out(&s("foo")), [s("symbol"), s("foo")]);
    let id = QAtom::Id(QV::K(1.0));
    assert_eq!(pd_unpack_out(&id), [s("symbol"), id.clone()]);
}
