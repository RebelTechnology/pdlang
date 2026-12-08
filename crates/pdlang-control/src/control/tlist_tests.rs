//! A one-atom or empty `list` message into `pack` and `route` in libpd / pdlang mode (src/x_connective.c at
//! f009fd8d): a float-only `pack`'s `pack_list` is `obj_list` (`list 5` sets slot 0 and outputs, the empty list is
//! the bang method), a float-case `route`'s `route_list` matches the list's first atom (the empty list is rejected
//! as a bang). The prints of the static loadbang schedule, the timed path and the run-time queue against libpd's
//! traces of the same shapes (`tests/patches/tlist/`, rows of `tests/cases/tlist.mk`), the message rule
//! ([`super::pd_typed_in`], [`super::super::qsim::pd_typed_in_q`]), and hvcc mode's `__pack`, which keeps the
//! `list` word as element 0.
use super::super::qsim::{pd_typed_in_q, PdTypedInQ};
use super::super::queue::{QAtom, QV};
use super::{pd_typed_in, PdTypedIn};
use crate::control::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    insert_binop_vars(&p)
}

fn m_text(a: &MAtom) -> String {
    match a {
        MAtom::F(f) => format!("{}", f),
        MAtom::Bang => "bang".to_string(),
        MAtom::Stop => "stop".to_string(),
        MAtom::Sym(s) => s.clone(),
    }
}

fn t_text(v: &TVal) -> String {
    match v {
        TVal::Bang => "bang".to_string(),
        TVal::F(f) => format!("{}", f),
        TVal::S(s) => s.clone(),
    }
}

fn line(label: &str, atoms: Vec<String>) -> String {
    format!("{}: {}", label, atoms.join(" "))
        .trim_end()
        .to_string()
}

/// The static loadbang schedule's print lines; the plan must be the static schedule's own.
fn static_prints(body: &str, mode: CompatMode) -> Vec<String> {
    let plan = ControlPlan::build(&pt(body, mode))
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
            CtlOp::Print { label, atoms } => Some(line(label, atoms.iter().map(m_text).collect())),
            _ => None,
        })
        .collect()
}

/// The timed path's print lines (all at 10 ms, the `del`).
fn timed_prints(body: &str, mode: CompatMode) -> Vec<String> {
    let p = ControlPlan::build(&pt(body, mode))
        .unwrap_or_else(|e| panic!("{:?}: {}", mode, e))
        .expect("engaged");
    p.timed
        .as_ref()
        .unwrap_or_else(|| panic!("{:?}: not the timed path", mode))
        .trace_at(48000.0, 4800)
        .into_iter()
        .map(|(ts, l, v)| {
            assert_eq!(ts / 48, 10, "{:?}: printed at the del's 10 ms", mode);
            line(&l, v.iter().map(t_text).collect())
        })
        .collect()
}

/// The queue's print lines for one host bang into `[r go]`.
fn queue_prints(body: &str, mode: CompatMode) -> Vec<String> {
    let events: Vec<HostEvent> = vec![Err(512), Ok((hv_hash_str("go"), 0.0, vec![])), Err(512)];
    build_queue(&pt(body, mode))
        .unwrap_or_else(|e| panic!("{:?}: {}", mode, e))
        .run_host(48000.0, &events)
        .0
        .into_iter()
        .map(|(_, l, v)| line(&l, v.iter().map(t_text).collect()))
        .collect()
}

/// `body` (box 0 its `[t ...]`, `n` boxes) driven three ways: from a `loadbang` (the static schedule), from a
/// `loadbang` through `[del 10]` (the timed path) and from `[r go]` (the queue).
fn drivers(body: &str, n: usize) -> [String; 3] {
    [
        format!("{}#X obj 300 10 loadbang;\n#X connect {} 0 0 0;\n", body, n),
        format!(
            "{}#X obj 300 10 loadbang;\n#X obj 300 40 del 10;\n#X connect {} 0 {} 0;\n#X connect {} 0 0 0;\n",
            body,
            n,
            n + 1,
            n + 1
        ),
        format!("{}#X obj 300 10 r go;\n#X connect {} 0 0 0;\n", body, n),
    ]
}

/// Every pd mode and path prints `want` (libpd's trace of the suite row of that shape).
fn all_paths(body: &str, n: usize, want: &[&str]) {
    let [s, t, q] = drivers(body, n);
    for mode in PD {
        assert_eq!(static_prints(&s, mode), want, "{:?} static", mode);
        assert_eq!(timed_prints(&t, mode), want, "{:?} timed", mode);
        assert_eq!(queue_prints(&q, mode), want, "{:?} queue", mode);
    }
}

/// `list 5`, `list 6 7`, `list 8` into `[pack 0 0]`; `list 5` into `[pack 1 2 3]` (`tlst_*_pack1`).
const PACK1: &str = "#X obj 10 10 t b b b;\n#X msg 10 40 list 5;\n#X msg 10 70 list 6 7;\n#X msg 10 100 list 8;\n\
     #X obj 10 130 pack 0 0;\n#X obj 100 130 pack 1 2 3;\n#X obj 10 160 print K;\n#X obj 100 160 print K3;\n\
     #X connect 0 2 1 0;\n#X connect 0 1 2 0;\n#X connect 0 0 3 0;\n#X connect 1 0 4 0;\n#X connect 1 0 5 0;\n\
     #X connect 2 0 4 0;\n#X connect 3 0 4 0;\n#X connect 4 0 6 0;\n#X connect 5 0 7 0;\n";

/// `list 2 3`, the empty `list`, `list 9` into `[pack 0 0]`; the empty `list` into `[pack 4 5]` (`tlst_*_pack0`).
const PACK0: &str = "#X obj 10 10 t b b b;\n#X msg 10 40 list 2 3;\n#X msg 10 70 list;\n#X msg 10 100 list 9;\n\
     #X obj 10 130 pack 0 0;\n#X obj 100 130 pack 4 5;\n#X obj 10 160 print K;\n#X obj 100 160 print K2;\n\
     #X connect 0 2 1 0;\n#X connect 0 1 2 0;\n#X connect 0 0 3 0;\n#X connect 1 0 4 0;\n#X connect 2 0 4 0;\n\
     #X connect 2 0 5 0;\n#X connect 3 0 4 0;\n#X connect 4 0 6 0;\n#X connect 5 0 7 0;\n";

/// `list 5`, `list 6`, the empty `list`, `list 5 7` into `[route 5]` and `[route 4 5]` (`tlst_*_route1`).
const ROUTE1: &str = "#X obj 10 10 t b b b b;\n#X msg 10 40 list 5;\n#X msg 10 70 list 6;\n#X msg 10 100 list;\n\
     #X msg 10 130 list 5 7;\n#X obj 10 160 route 5;\n#X obj 100 160 route 4 5;\n#X obj 10 190 print R0;\n\
     #X obj 60 190 print R1;\n#X obj 110 190 print S0;\n#X obj 160 190 print S1;\n#X obj 210 190 print S2;\n\
     #X connect 0 3 1 0;\n#X connect 0 2 2 0;\n#X connect 0 1 3 0;\n#X connect 0 0 4 0;\n\
     #X connect 1 0 5 0;\n#X connect 2 0 5 0;\n#X connect 3 0 5 0;\n#X connect 4 0 5 0;\n\
     #X connect 1 0 6 0;\n#X connect 2 0 6 0;\n#X connect 3 0 6 0;\n#X connect 4 0 6 0;\n\
     #X connect 5 0 7 0;\n#X connect 5 1 8 0;\n#X connect 6 0 9 0;\n#X connect 6 1 10 0;\n#X connect 6 2 11 0;\n";

#[test]
fn pack_one_atom_list_sets_slot_zero() {
    all_paths(PACK1, 8, &["K: 5 0", "K3: 5 2 3", "K: 6 7", "K: 8 7"]);
}

#[test]
fn pack_empty_list_is_its_bang() {
    all_paths(PACK0, 8, &["K: 2 3", "K: 2 3", "K2: 4 5", "K: 9 3"]);
}

#[test]
fn float_route_takes_a_list_by_its_first_atom() {
    all_paths(
        ROUTE1,
        12,
        &[
            "R0: bang", "S1: bang", "R1: 6", "S2: 6", "R1: bang", "S2: bang", "R0: 7", "S1: 7",
        ],
    );
}

#[test]
fn hvcc_pack_keeps_the_list_word_as_element_zero() {
    // hvcc's `cPack_onMessage` stores element 0 of `list 5` (the selector word) as its hash.
    let [s, _, _] = drivers(PACK1, 8);
    let got = static_prints(&s, CompatMode::Hvcc);
    assert_eq!(got[0], "K: 0x6CE62412 5", "{:?}", got);
}

#[test]
fn pack_message_methods() {
    // The method `pd_typedmess` calls for each message (src/m_class.c at f009fd8d): `float 1 2` is `float 1`, a
    // bare `float` is 0, `symbol 5` the empty symbol, a selector other than the four is `pack_anything`'s.
    let f = MAtom::F;
    let s = |x: &str| MAtom::Sym(x.to_string());
    let cases: Vec<(Vec<MAtom>, PdTypedIn)> = vec![
        (vec![MAtom::Bang], PdTypedIn::Bang),
        (vec![f(1.0)], PdTypedIn::Float(1.0)),
        (vec![s("float"), f(1.0), f(2.0)], PdTypedIn::Float(1.0)),
        (vec![s("float")], PdTypedIn::Float(0.0)),
        (vec![s("float"), s("foo")], PdTypedIn::BadFloat),
        (vec![s("symbol"), f(5.0)], PdTypedIn::Sym(s(""))),
        (vec![s("symbol"), s("x")], PdTypedIn::Sym(s("x"))),
        (vec![s("list")], PdTypedIn::List(vec![])),
        (vec![s("list"), s("foo")], PdTypedIn::List(vec![s("foo")])),
        (vec![f(1.0), s("x")], PdTypedIn::List(vec![f(1.0), s("x")])),
        (
            vec![s("foo"), f(1.0)],
            PdTypedIn::Any("foo".to_string(), vec![f(1.0)]),
        ),
    ];
    for (m, want) in cases {
        assert_eq!(pd_typed_in(&m), Some(want), "{:?}", m);
    }
    let qf = |v: f32| QAtom::F(QV::K(v));
    let qs = |x: &str| QAtom::Sym(x.to_string());
    assert_eq!(pd_typed_in_q(&[QAtom::Bang]), Some(PdTypedInQ::Bang));
    assert_eq!(pd_typed_in_q(&[qs("list")]), Some(PdTypedInQ::List(vec![])));
    assert_eq!(
        pd_typed_in_q(&[qs("float"), qf(1.0), qf(2.0)]),
        Some(PdTypedInQ::Float(QV::K(1.0)))
    );
    assert_eq!(
        pd_typed_in_q(&[qs("float"), qs("x")]),
        Some(PdTypedInQ::BadFloat)
    );
    assert_eq!(
        pd_typed_in_q(&[qs("symbol"), qs("x")]),
        Some(PdTypedInQ::Sym)
    );
    assert_eq!(
        pd_typed_in_q(&[qs("foo"), qf(1.0)]),
        Some(PdTypedInQ::Any("foo".to_string(), vec![qf(1.0)]))
    );
}
