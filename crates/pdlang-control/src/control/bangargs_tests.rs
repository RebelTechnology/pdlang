//! A message led by `bang`, `float` or `symbol` with atoms the method does not read, in libpd / pdlang mode: Pd's
//! `pd_typedmess` (src/m_class.c at f009fd8d) calls the bang method with no atom and the float and symbol methods
//! with the first, so every box takes `bang 7` as a bang, `float 3 4` as 3 and `symbol x 5` as `symbol x`. The
//! prints of the static loadbang schedule, the timed path and the run-time queue against libpd's traces of the same
//! shapes (`tests/patches/bangargs/`, rows of `tests/cases/bangargs.mk`), and the rule itself
//! ([`super::pd_typed_msg`], [`super::super::qsim::pd_typed_msg_q`]), which hvcc mode does not apply.
use super::super::qsim::pd_typed_msg_q;
use super::super::queue::{QAtom, QV};
use super::pd_typed_msg;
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

/// `body` (box 0 its `[t ...]`, `n` boxes) driven from a `loadbang` (the static schedule), from a `loadbang`
/// through `[del 10]` (the timed path) and from `[r go]` (the queue).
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

/// `[1 bang 7(` -> `[route 1]` into `[t a]` -> `[print T]`, `[print Q]` and `[list prepend 0]` -> `[print L]`;
/// `[list bang 8(` -> `[list trim]` -> `[print LT]`; `[1 float 3 4(` -> `[route 1]` -> `[print F]` (the shapes of
/// `pba_static` / `pba_queue`).
const SHAPES: &str = "#X obj 10 10 t b b b;\n#X msg 10 40 1 bang 7;\n#X obj 10 70 route 1;\n#X obj 10 100 t a;\n\
     #X obj 10 130 print T;\n#X obj 60 130 print Q;\n#X obj 110 100 list prepend 0;\n#X obj 110 130 print L;\n\
     #X msg 200 40 list bang 8;\n#X obj 200 70 list trim;\n#X obj 200 130 print LT;\n#X msg 300 40 1 float 3 4;\n\
     #X obj 300 70 route 1;\n#X obj 300 130 print F;\n\
     #X connect 0 2 1 0;\n#X connect 0 1 8 0;\n#X connect 0 0 11 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
     #X connect 3 0 4 0;\n#X connect 2 0 5 0;\n#X connect 2 0 6 0;\n#X connect 6 0 7 0;\n#X connect 8 0 9 0;\n\
     #X connect 9 0 10 0;\n#X connect 11 0 12 0;\n#X connect 12 0 13 0;\n";

#[test]
fn a_bang_with_atoms_reaches_every_box_as_a_bang() {
    let want = ["T: bang", "Q: bang", "L: 0", "LT: bang", "F: 3"];
    let [s, t, q] = drivers(SHAPES, 14);
    for mode in PD {
        assert_eq!(static_prints(&s, mode), want, "{:?} static", mode);
        assert_eq!(timed_prints(&t, mode), want, "{:?} timed", mode);
        assert_eq!(queue_prints(&q, mode), want, "{:?} queue", mode);
    }
}

#[test]
fn the_rule_reads_the_atoms_pd_typedmess_reads() {
    let f = MAtom::F;
    let s = |x: &str| MAtom::Sym(x.to_string());
    let cases: Vec<(Vec<MAtom>, Option<Vec<MAtom>>)> = vec![
        (vec![MAtom::Bang, f(7.0)], Some(vec![MAtom::Bang])),
        (vec![s("bang"), s("x")], Some(vec![MAtom::Bang])),
        (vec![s("float"), f(3.0), f(4.0)], Some(vec![f(3.0)])),
        (
            vec![s("symbol"), s("x"), f(5.0)],
            Some(vec![s("symbol"), s("x")]),
        ),
        // already the method's form, or one whose first atom Pd's own handling reads
        (vec![MAtom::Bang], None),
        (vec![s("float"), f(3.0)], None),
        (vec![s("float"), s("x"), f(1.0)], None),
        (vec![s("symbol"), f(5.0), f(6.0)], None),
        (vec![s("list"), MAtom::Bang, f(8.0)], None),
        (vec![f(1.0), MAtom::Bang], None),
        (vec![s("foo"), MAtom::Bang], None),
    ];
    for (m, want) in cases {
        assert_eq!(pd_typed_msg(true, &m), want, "{:?}", m);
        assert_eq!(pd_typed_msg(false, &m), None, "hvcc {:?}", m);
    }
    let qf = |v: f32| QAtom::F(QV::K(v));
    let qs = |x: &str| QAtom::Sym(x.to_string());
    let q: Vec<(Vec<QAtom>, Option<Vec<QAtom>>)> = vec![
        (vec![QAtom::Bang, qf(7.0)], Some(vec![QAtom::Bang])),
        (vec![qs("float"), qf(3.0), qf(4.0)], Some(vec![qf(3.0)])),
        (
            vec![qs("symbol"), QAtom::Id(QV::K(2.0)), qf(5.0)],
            Some(vec![qs("symbol"), QAtom::Id(QV::K(2.0))]),
        ),
        (vec![QAtom::Bang], None),
        (vec![qs("float"), qs("x"), qf(1.0)], None),
        (vec![qs("list"), QAtom::Bang, qf(8.0)], None),
    ];
    for (m, want) in q {
        assert_eq!(pd_typed_msg_q(true, &m), want, "{:?}", m);
        assert_eq!(pd_typed_msg_q(false, &m), None, "hvcc {:?}", m);
    }
}

#[test]
fn hvcc_mode_keeps_a_bangs_atoms() {
    // hvcc's message objects pass a bang's atoms on: the static schedule prints them as before.
    let body = "#X obj 10 10 t b;\n#X msg 10 40 1 bang 7;\n#X obj 10 70 route 1;\n#X obj 10 100 t a;\n\
         #X obj 10 130 print T;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n";
    let [s, _, _] = drivers(body, 5);
    assert_eq!(static_prints(&s, CompatMode::Hvcc), ["T: bang 7"]);
}
