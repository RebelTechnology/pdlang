//! A list into a multi-case `sel` / `select` in libpd / pdlang mode is Pd's: `pd_defaultlist` / `obj_list`
//! (src/m_class.c, src/m_obj.c at f009fd8d) give the box its first atom, a float or `symbol s`, and answer the empty
//! list with the post `select: no method for 'bang'`; the box has no inlet past the first, so the other atoms are
//! dropped ([`super::pd_sel_list`]). Checked on the run-time queue (constant boxes and a run-time list), the static
//! loadbang schedule and a `del` dispatch (the timed path), for a float-typed and a symbol-typed box. A one-case box
//! has a right inlet, the case's, and `obj_list` gives it a list's atom 1 before atom 0 reaches the box
//! ([`super::pd_sel1_list`]; on the queue `symvals::PD_SEL1`), its right inlet wired or not; hvcc mode keeps hvcc's
//! switchcase. The renders against libpd: `tests/cases/sellist.mk`.
use super::super::symvals::PD_SEL_BANG_POST;
use super::super::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

fn plan(body: &str, mode: CompatMode) -> ControlPlan {
    let p = pt(body, mode);
    with_host_receives(Some(Vec::new()), || ControlPlan::build(&desugar_gui(&p)))
        .unwrap_or_else(|e| panic!("{:?}: {}", mode, e))
        .expect("engaged")
}

fn tval_text(v: &TVal) -> String {
    match v {
        TVal::Bang => "bang".to_string(),
        TVal::F(f) => format!("{}", f),
        TVal::S(s) => s.clone(),
    }
}

fn line(label: &str, atoms: &[TVal]) -> String {
    let v: Vec<String> = atoms.iter().map(tval_text).collect();
    format!("{}: {}", label, v.join(" "))
}

/// The static schedule's prints as `label: atoms`, in order.
fn prints(ops: &[CtlOp]) -> Vec<String> {
    ops.iter()
        .filter_map(|o| match o {
            CtlOp::Print { label, atoms } => {
                let v: Vec<String> = atoms
                    .iter()
                    .map(|a| match a {
                        MAtom::F(f) => format!("{}", f),
                        MAtom::Bang => "bang".to_string(),
                        MAtom::Sym(s) => s.clone(),
                        other => format!("{:?}", other),
                    })
                    .collect();
                Some(format!("{}: {}", label, v.join(" ")))
            }
            _ => None,
        })
        .collect()
}

/// The queue's prints for host events `events` (each a receive's name and its floats), in order.
fn qprints(p: &Patch, events: &[(&str, Vec<f32>)]) -> Vec<String> {
    let mut ev: Vec<HostEvent> = vec![Err(512)];
    for (name, v) in events {
        ev.push(Ok((hv_hash_str(name), 0.0, v.clone())));
    }
    ev.push(Err(512));
    build_queue(p)
        .unwrap_or_else(|e| panic!("{:?}: {}", p.compat, e))
        .run_host(48000.0, &ev)
        .0
        .into_iter()
        .map(|(_, l, v)| line(&l, &v))
        .collect()
}

fn post() -> String {
    format!("error: {}", PD_SEL_BANG_POST.join(" "))
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

/// `SRC -> [MSG( -> [SEL]`, the box's outlets 0..=`last` to `[print P<k>]`, a tone to `dac~`.
fn body(src: &str, msg: &str, sel: &str, last: usize) -> String {
    let mut b = format!(
        "#X obj 0 0 {};\n#X msg 0 0 {};\n#X obj 0 0 {};\n#X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n",
        src, msg, sel
    );
    for k in 0..=last {
        b.push_str(&format!("#X obj 0 0 print P{};\n", k));
    }
    b.push_str("#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n");
    for k in 0..=last {
        b.push_str(&format!("#X connect 2 {} {} 0;\n", k, 5 + k));
    }
    b
}

const FLOAT_MSG: &str =
    "list 2 \\, list foo \\, list \\, list 2 7 \\, list foo 1 \\, list 7 2 \\, 7 2 \\, 2";
const SYM_MSG: &str = "list foo \\, list 2 \\, list \\, list foo bar \\, list 2 foo \\, list bar 2";

fn float_expect() -> Vec<String> {
    let mut v = s(&["P1: bang", "P2: symbol foo"]);
    v.push(post());
    v.extend(s(&[
        "P1: bang",
        "P2: symbol foo",
        "P2: 7",
        "P2: 7",
        "P1: bang",
    ]));
    v
}

fn sym_expect() -> Vec<String> {
    let mut v = s(&["P0: bang", "P2: 2"]);
    v.push(post());
    v.extend(s(&["P0: bang", "P2: 2", "P1: bang"]));
    v
}

#[test]
fn a_constant_list_into_a_float_sel_on_the_queue_is_its_first_atom() {
    for m in PD_MODES {
        let p = pt(&body("r go", FLOAT_MSG, "sel 0 2", 2), m);
        assert_eq!(qprints(&p, &[("go", vec![])]), float_expect(), "{:?}", m);
    }
}

#[test]
fn a_constant_list_into_a_symbol_sel_on_the_queue_is_its_first_atom() {
    for m in PD_MODES {
        let p = pt(&body("r go", SYM_MSG, "select foo bar", 2), m);
        assert_eq!(qprints(&p, &[("go", vec![])]), sym_expect(), "{:?}", m);
    }
}

#[test]
fn a_run_time_list_into_sel_on_the_queue_is_its_first_atom() {
    // `[r go] -> [sel 0 2]`: host lists `2 7`, `7 2`, `0 2 4`, and a float through `[pack f 7]`.
    let b = "#X obj 0 0 r go;\n#X obj 0 0 sel 0 2;\n#X obj 0 0 print P0;\n#X obj 0 0 print P1;\n\
             #X obj 0 0 print P2;\n#X obj 0 0 r gf;\n#X obj 0 0 pack f 7;\n#X obj 0 0 osc~ 440;\n\
             #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 3 0;\n\
             #X connect 1 2 4 0;\n#X connect 5 0 6 0;\n#X connect 6 0 1 0;\n#X connect 7 0 8 0;\n";
    for m in PD_MODES {
        let p = pt(b, m);
        let got = qprints(
            &p,
            &[
                ("go", vec![2.0, 7.0]),
                ("go", vec![7.0, 2.0]),
                ("go", vec![0.0, 2.0, 4.0]),
                ("gf", vec![5.0]),
                ("gf", vec![2.0]),
            ],
        );
        assert_eq!(
            got,
            s(&["P1: bang", "P2: 7", "P0: bang", "P2: 5", "P1: bang"]),
            "{:?}",
            m
        );
    }
}

#[test]
fn a_list_into_sel_on_the_static_schedule_is_its_first_atom() {
    let msg = "list 2 \\, list 7 2 \\, 2 \\, list \\, 0 5 \\, list 2 0";
    let sym = "list 2 \\, list 2 7 \\, list";
    for m in PD_MODES {
        let p = plan(&body("loadbang", msg, "sel 0 2", 2), m);
        assert!(p.queue.is_none(), "{:?}: the static schedule", m);
        let mut want = s(&["P1: bang", "P2: 7", "P1: bang"]);
        want.push(post());
        want.extend(s(&["P0: bang", "P1: bang"]));
        assert_eq!(prints(&p.root_ops), want, "{:?}", m);
        let p = plan(&body("loadbang", sym, "sel foo bar", 2), m);
        assert!(p.queue.is_none(), "{:?}: the static schedule", m);
        let mut want = s(&["P2: 2", "P2: 2"]);
        want.push(post());
        assert_eq!(prints(&p.root_ops), want, "{:?}", m);
    }
}

#[test]
fn a_list_into_sel_at_a_del_dispatch_is_its_first_atom() {
    let b = "#X obj 0 0 loadbang;\n#X obj 0 0 del 10;\n#X msg 0 0 list 2 \\, list 7 2 \\, 2 5 \\, list;\n\
             #X obj 0 0 sel 0 2;\n#X obj 0 0 print P0;\n#X obj 0 0 print P1;\n#X obj 0 0 print P2;\n\
             #X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 3 1 5 0;\n#X connect 3 2 6 0;\n\
             #X connect 7 0 8 0;\n";
    for m in PD_MODES {
        let p = plan(b, m);
        let t = p.timed.as_ref().expect("the timed path");
        let got: Vec<(u32, String)> = t
            .trace_at(48000.0, 48 * 20)
            .into_iter()
            .map(|(ts, l, v)| (ts, line(&l, &v)))
            .collect();
        let mut want: Vec<(u32, String)> = s(&["P1: bang", "P2: 7", "P1: bang"])
            .into_iter()
            .map(|x| (480, x))
            .collect();
        want.push((480, post()));
        assert_eq!(got, want, "{:?}: the timed path", m);
    }
}

#[test]
fn a_one_case_sel_takes_a_one_atom_list_as_its_atom() {
    // `sel1_class` (one case) has the same float and symbol methods, so a list of at most one atom reaches it as
    // that atom; the empty list is the bang post.
    for m in PD_MODES {
        let p = pt(&body("r go", "list 3 \\, list 4 \\, list", "sel 3", 1), m);
        let mut want = s(&["P0: bang", "P1: 4"]);
        want.push(post());
        assert_eq!(qprints(&p, &[("go", vec![])]), want, "{:?}", m);
    }
}

#[test]
fn hvcc_mode_keeps_hvccs_switchcase() {
    // hvcc's `__switchcase` compares element 0 of the message as it is: `list 2 7` leaves the reject outlet whole.
    let p = plan(
        &body("loadbang", "list 2 7", "sel 0 2", 2),
        CompatMode::Hvcc,
    );
    let got = prints(&p.root_ops);
    assert_eq!(got.len(), 1, "{:?}", got);
    assert!(got[0].starts_with("P2: "), "{:?}", got);
}

#[test]
fn the_list_reductions_of_both_paths_agree() {
    use super::super::symvals::pd_sel_list_q;
    use super::pd_sel_list;
    let f = |x: f32| MAtom::F(x);
    let sy = |x: &str| MAtom::Sym(x.to_string());
    let qf = |x: f32| QAtom::F(QV::K(x));
    let qs = |x: &str| QAtom::Sym(x.to_string());
    assert_eq!(pd_sel_list(&[sy("list")], true), Some(vec![MAtom::Bang]));
    assert_eq!(
        pd_sel_list(&[sy("list"), f(2.0)], false),
        Some(vec![f(2.0)])
    );
    assert_eq!(
        pd_sel_list(&[sy("list"), sy("foo"), f(1.0)], true),
        Some(vec![sy("symbol"), sy("foo")])
    );
    assert_eq!(pd_sel_list(&[f(7.0), f(2.0)], true), Some(vec![f(7.0)]));
    assert_eq!(pd_sel_list(&[f(7.0), f(2.0)], false), None);
    assert_eq!(pd_sel_list(&[f(7.0)], true), None);
    assert_eq!(pd_sel_list(&[sy("symbol"), sy("foo")], true), None);
    assert_eq!(pd_sel_list_q(&[qs("list")], true), Some(vec![QAtom::Bang]));
    assert_eq!(
        pd_sel_list_q(&[qs("list"), qs("foo"), qf(1.0)], true),
        Some(vec![qs("symbol"), qs("foo")])
    );
    assert_eq!(
        pd_sel_list_q(&[qf(7.0), qf(2.0)], true),
        Some(vec![qf(7.0)])
    );
    assert_eq!(pd_sel_list_q(&[qf(7.0), qf(2.0)], false), None);
    assert_eq!(
        pd_sel_list_q(&[qs("list"), qf(2.0)], false),
        Some(vec![qf(2.0)])
    );
}

/// Pd's `inlet_wrong` post for a one-case box's right inlet of type `expected` given an atom of type `got`.
fn wrong(expected: &str, got: &str) -> String {
    format!("error: inlet: expected '{}' but got '{}'", expected, got)
}

/// A one-case box's float case, the list replacing it first: `2 4` (case 4, `2` rejected), `4` (a match), `1 4`,
/// `list 3 3` (case 3, a match), `2 float 4` (the symbol into the float inlet: the post, `2` rejected).
const ONE_FLOAT_MSG: &str = "2 4 \\, 4 \\, 1 4 \\, list 3 3 \\, 2 float 4";

fn one_float_expect() -> Vec<String> {
    let mut v = s(&["P1: 2", "P0: bang", "P1: 1", "P0: bang"]);
    v.push(wrong("float", "symbol"));
    v.push("P1: 2".to_string());
    v
}

#[test]
fn a_list_into_a_one_case_sel_on_the_queue_is_obj_lists() {
    // Atom 1 into the case's inlet first, then atom 0 compared with the case it left ([`super::pd_sel1_list`]).
    for m in PD_MODES {
        for class in ["sel 1", "select 1"] {
            let p = pt(&body("r go", ONE_FLOAT_MSG, class, 1), m);
            assert_eq!(
                qprints(&p, &[("go", vec![])]),
                one_float_expect(),
                "{:?} {}",
                m,
                class
            );
        }
        // a symbol case: `1 2` (the float into the symbol inlet: the post, `1` rejected), `list bar foo` (case
        // foo, `bar` rejected), `symbol foo` (a match)
        let p = pt(
            &body(
                "r go",
                "1 2 \\, list bar foo \\, symbol foo",
                "select foo",
                1,
            ),
            m,
        );
        let mut want = vec![wrong("symbol", "float")];
        want.extend(s(&["P1: 1", "P1: symbol bar", "P0: bang"]));
        assert_eq!(qprints(&p, &[("go", vec![])]), want, "{:?}", m);
    }
}

#[test]
fn a_list_into_a_one_case_sel_on_the_static_schedule_is_obj_lists() {
    for m in PD_MODES {
        let p = plan(&body("loadbang", ONE_FLOAT_MSG, "sel 1", 1), m);
        assert!(p.queue.is_none(), "{:?}: the static schedule", m);
        assert_eq!(prints(&p.root_ops), one_float_expect(), "{:?}", m);
        let p = plan(&body("loadbang", "1 2", "select foo", 1), m);
        assert!(p.queue.is_none(), "{:?}: the static schedule", m);
        let mut want = vec![wrong("symbol", "float")];
        want.push("P1: 1".to_string());
        assert_eq!(prints(&p.root_ops), want, "{:?}", m);
        // a symbol replacing a symbol case: the static schedule holds no such case, refused
        let p = pt(&body("loadbang", "1 foo", "select foo", 1), m);
        let e = with_host_receives(Some(Vec::new()), || ControlPlan::build(&desugar_gui(&p)))
            .expect_err("refused");
        assert!(
            e.text().contains(super::PD_SEL1_SYM_IN1_REFUSAL),
            "{:?}: {}",
            m,
            e
        );
    }
}

#[test]
fn a_list_into_a_one_case_sel_with_its_right_inlet_wired_is_obj_lists() {
    // `[t b b]`: `3` into the right inlet of `[sel 1]`, then `5 7` (case 7, `5` rejected), `7` (a match), `3`.
    let b = |src: &str| {
        format!(
            "#X obj 0 0 {};\n#X obj 0 0 t b b;\n#X msg 0 0 3;\n#X msg 0 0 5 7 \\, 7 \\, 3;\n#X obj 0 0 sel 1;\n\
             #X obj 0 0 print P0;\n#X obj 0 0 print P1;\n#X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 1 1 2 0;\n#X connect 2 0 4 1;\n#X connect 1 0 3 0;\n\
             #X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 4 1 6 0;\n#X connect 7 0 8 0;\n",
            src
        )
    };
    let want = s(&["P1: 5", "P0: bang", "P1: 3"]);
    for m in PD_MODES {
        let p = plan(&b("loadbang"), m);
        assert!(p.queue.is_none(), "{:?}: the static schedule", m);
        assert_eq!(prints(&p.root_ops), want, "{:?}: static", m);
        let p = pt(&b("r go"), m);
        assert_eq!(qprints(&p, &[("go", vec![])]), want, "{:?}: queue", m);
    }
}

#[test]
fn hvcc_mode_keeps_hvccs_one_case_switchcase() {
    // hvcc's `__switchcase` compares element 0 of `2 7` with the case: a match, the case unchanged.
    let p = plan(&body("loadbang", "2 7 \\, 7", "sel 2", 1), CompatMode::Hvcc);
    assert_eq!(prints(&p.root_ops), s(&["P0: bang", "P1: 7"]));
}
