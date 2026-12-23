//! Pd's `trigger` / `t` in libpd / pdlang mode on a message whose selector is not bang, float, symbol or list, and
//! on a `float` message (src/x_connective.c at f009fd8d, `trigger_list` / `trigger_anything`; src/m_class.c
//! `pd_typedmess`): every outlet other than `b` / `a` posts `trigger: generic messages can only be converted to 'b'
//! or 'a'` once and sends nothing; a bare `float` is the float 0 and `float 3 4` the float 3. Each path is checked
//! against libpd's trace of the same shape (`tests/patches/trigany/`, rows of `tests/cases/trigany.mk`): the static
//! loadbang schedule, the timed path (whose `print` writes a `list` message as Pd's `print_list` does) and the
//! run-time queue. hvcc mode keeps its own trigger.
use super::super::qsim::pd_trigger_qmsg;
use super::{pd_trigger_msg, pd_trigger_s};
use crate::control::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const POST: &str = "error: trigger: generic messages can only be converted to 'b' or 'a'";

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

/// The static loadbang schedule's print lines (`label: atoms`); the plan must be the static schedule's own.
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

/// The timed path's print lines (`<ms> label: atoms`).
fn timed_prints(body: &str, mode: CompatMode) -> Vec<String> {
    let p = ControlPlan::build(&pt(body, mode))
        .unwrap_or_else(|e| panic!("{:?}: {}", mode, e))
        .expect("engaged");
    p.timed
        .as_ref()
        .unwrap_or_else(|| panic!("{:?}: not the timed path", mode))
        .trace_at(48000.0, 4800)
        .into_iter()
        .map(|(ts, l, v)| format!("{} {}", ts / 48, line(&l, v.iter().map(t_text).collect())))
        .collect()
}

/// The queue's print lines, in order, for one host bang into `[r go]`.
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

fn texts(m: &[MAtom]) -> Vec<String> {
    m.iter().map(m_text).collect()
}

#[test]
fn a_float_message_is_its_float_and_another_message_is_unchanged() {
    let f = |v: f32| MAtom::F(v);
    let s = |w: &str| MAtom::Sym(w.to_string());
    assert_eq!(texts(&pd_trigger_msg(&[s("float")])), ["0"]);
    assert_eq!(texts(&pd_trigger_msg(&[s("float"), f(3.0), f(4.0)])), ["3"]);
    // `float foo` is Pd's bad-arguments post, not `trigger_float`: left as it is.
    assert_eq!(
        texts(&pd_trigger_msg(&[s("float"), s("foo")])),
        ["float", "foo"]
    );
    for m in [
        vec![s("foo"), f(1.0)],
        vec![s("list"), f(4.0)],
        vec![MAtom::Bang],
    ] {
        assert_eq!(pd_trigger_msg(&m).as_ref(), m.as_slice());
    }
    let bare = [QAtom::Sym("float".into())];
    let q = pd_trigger_qmsg(&bare);
    assert!(
        matches!(q.as_ref(), [QAtom::F(QV::K(v))] if *v == 0.0),
        "{:?}",
        q
    );
    let two = [
        QAtom::Sym("float".into()),
        QAtom::F(QV::K(3.0)),
        QAtom::F(QV::K(4.0)),
    ];
    let q = pd_trigger_qmsg(&two);
    assert!(
        matches!(q.as_ref(), [QAtom::F(QV::K(v))] if *v == 3.0),
        "{:?}",
        q
    );
}

#[test]
fn the_symbol_outlet_reads_atom_getsymbol_and_posts_for_another_selector() {
    let f = |v: f32| MAtom::F(v);
    let s = |w: &str| MAtom::Sym(w.to_string());
    let sym = |m: &[MAtom]| pd_trigger_s(m).map(|a| m_text(&a));
    assert_eq!(sym(&[f(0.0)]).as_deref(), Some("float"));
    assert_eq!(sym(&[MAtom::Bang]).as_deref(), Some("symbol"));
    assert_eq!(sym(&[s("symbol"), s("w")]).as_deref(), Some("w"));
    assert_eq!(sym(&[s("symbol")]).as_deref(), Some(""));
    assert_eq!(sym(&[s("list"), f(2.0), f(7.0)]).as_deref(), Some("float"));
    assert_eq!(sym(&[s("list"), s("foo"), f(3.0)]).as_deref(), Some("foo"));
    assert_eq!(sym(&[s("foo"), f(1.0)]), None);
    assert_eq!(sym(&[MAtom::Stop]), None);
}

/// `tests/patches/trigany/trga_a_anyf.pd` and `trga_b_anys.pd`: `foo 1` into `[t b f a]`, `[t s a]` and
/// `[t b l s f a]` at the loadbang instant.
#[test]
fn static_schedule_posts_once_per_outlet_other_than_b_or_a() {
    let anyf = "#X obj 0 0 loadbang;\n#X msg 0 0 foo 1;\n#X obj 0 0 t b f a;\n#X obj 0 0 print B;\n\
                #X obj 0 0 print F;\n#X obj 0 0 print A;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                #X connect 2 0 3 0;\n#X connect 2 1 4 0;\n#X connect 2 2 5 0;\n";
    let anys = "#X obj 0 0 loadbang;\n#X msg 0 0 foo 1;\n#X obj 0 0 t s a;\n#X obj 0 0 print S;\n\
                #X obj 0 0 print A;\n#X obj 0 0 t b l s f a;\n#X obj 0 0 print B2;\n#X obj 0 0 print L2;\n\
                #X obj 0 0 print S2;\n#X obj 0 0 print F2;\n#X obj 0 0 print A2;\n#X connect 0 0 1 0;\n\
                #X connect 1 0 2 0;\n#X connect 1 0 5 0;\n#X connect 2 0 3 0;\n#X connect 2 1 4 0;\n\
                #X connect 5 0 6 0;\n#X connect 5 1 7 0;\n#X connect 5 2 8 0;\n#X connect 5 3 9 0;\n\
                #X connect 5 4 10 0;\n";
    for m in PD {
        assert_eq!(
            static_prints(anyf, m),
            ["A: foo 1", POST, "B: bang"],
            "{:?}",
            m
        );
        assert_eq!(
            static_prints(anys, m),
            ["A: foo 1", POST, "A2: foo 1", POST, POST, POST, "B2: bang"],
            "{:?}",
            m
        );
    }
}

/// A `trigger` of a class's expansion is not the user's: a symbol out of a `symbolatom`, which the compiler does not
/// follow, into `stripnote` (Pd's `stripnote` posts its own "no method for 'symbol'") stays refused on the static
/// schedule. `symbol foo` from a message box (`tests/patches/fbat/fbat-f78_sn10.pd`) and `bar 1` out of a `list trim`
/// are Pd's post.
#[test]
fn a_class_expansions_trigger_keeps_the_refusal() {
    let boxed = "#X obj 0 0 stripnote;\n#X obj 0 0 print o0;\n#X obj 0 0 print o1;\n#X obj 0 0 loadbang;\n\
                 #X msg 0 0 symbol foo;\n#X connect 0 0 1 0;\n#X connect 0 1 2 0;\n#X connect 3 0 4 0;\n\
                 #X connect 4 0 0 0;\n";
    let body = "#X obj 0 0 stripnote;\n#X obj 0 0 print o0;\n#X obj 0 0 print o1;\n#X obj 0 0 loadbang;\n\
                #X msg 0 0 bar 1;\n#X obj 0 0 list;\n#X obj 0 0 list trim;\n#X connect 0 0 1 0;\n\
                #X connect 0 1 2 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n\
                #X connect 6 0 0 0;\n";
    let atom = "#X obj 0 0 stripnote;\n#X obj 0 0 print o0;\n#X obj 0 0 print o1;\n#X obj 0 0 loadbang;\n\
                #X msg 0 0 symbol foo;\n#X symbolatom 0 0 10 0 0 0 - - -;\n#X connect 0 0 1 0;\n\
                #X connect 0 1 2 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 0 0;\n";
    for m in PD {
        let post = "error: stripnote: no method for 'symbol'";
        assert_eq!(static_prints(boxed, m), [post], "{m:?}");
        let post = "error: stripnote: no method for 'bar'";
        assert_eq!(static_prints(body, m), [post], "{m:?}");
        let atom = super::super::desugar_gui(&pt(atom, m));
        let e = match ControlPlan::build(&atom) {
            Err(e) => e,
            Ok(_) => panic!("{:?}: compiles", m),
        };
        assert!(
            e.text()
                .contains(super::super::symvals::PD_TRIGGER_ANY_REFUSAL),
            "{:?}: {}",
            m,
            e
        );
    }
}

/// `tests/patches/trigany/trga_c_barefl.pd`: a bare `float`, then `float 3 4`, into `[t s f a]` and `[t l]`.
#[test]
fn static_schedule_takes_a_float_message_as_its_float() {
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 float;\n#X msg 0 0 float 3 4;\n\
                #X obj 0 0 t s f a;\n#X obj 0 0 print S;\n#X obj 0 0 print F;\n#X obj 0 0 print A;\n\
                #X obj 0 0 t l;\n#X obj 0 0 print L;\n#X connect 0 0 1 0;\n#X connect 1 0 3 0;\n\
                #X connect 1 1 2 0;\n#X connect 2 0 4 0;\n#X connect 3 0 4 0;\n#X connect 2 0 8 0;\n\
                #X connect 3 0 8 0;\n#X connect 4 0 5 0;\n#X connect 4 1 6 0;\n#X connect 4 2 7 0;\n\
                #X connect 8 0 9 0;\n";
    for m in PD {
        assert_eq!(
            static_prints(body, m),
            [
                "A: 0",
                "F: 0",
                "S: symbol float",
                "L: 0",
                "A: 3",
                "F: 3",
                "S: symbol float",
                "L: 3"
            ],
            "{:?}",
            m
        );
    }
}

/// `tests/patches/trigany/trga_g_timedany.pd`: `foo 1`, a bare `float` and `float 3 4` into `[t b f a]` from a
/// `del 10` dispatch.
#[test]
fn timed_path_posts_for_a_float_outlet_and_takes_a_float_message_as_its_float() {
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 del 10;\n#X obj 0 0 t b b;\n#X msg 0 0 foo 1;\n\
                #X msg 0 0 float \\, float 3 4;\n#X obj 0 0 t b f a;\n#X obj 0 0 print B;\n\
                #X obj 0 0 print F;\n#X obj 0 0 print A;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                #X connect 2 0 4 0;\n#X connect 2 1 3 0;\n#X connect 3 0 5 0;\n#X connect 4 0 5 0;\n\
                #X connect 5 0 6 0;\n#X connect 5 1 7 0;\n#X connect 5 2 8 0;\n";
    for m in PD {
        assert_eq!(
            timed_prints(body, m),
            [
                "10 A: foo 1",
                &format!("10 {}", POST),
                "10 B: bang",
                "10 A: 0",
                "10 F: 0",
                "10 B: bang",
                "10 A: 3",
                "10 F: 3",
                "10 B: bang"
            ],
            "{:?}",
            m
        );
    }
}

/// `tests/patches/trigany/trga_e_timedlist.pd`: `list` messages into `print` from a `del 10` dispatch, written as
/// Pd's `print_list` writes them; hvcc mode's print writes the message as it is.
#[test]
fn timed_print_writes_a_list_message_as_pd_does() {
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 del 10;\n\
                #X msg 0 0 list 4 \\, list 4 5 \\, list foo 3 \\, list foo \\, list;\n#X obj 0 0 print L;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
    for m in PD {
        assert_eq!(
            timed_prints(body, m),
            [
                "10 L: 4",
                "10 L: 4 5",
                "10 L: list foo 3",
                "10 L: symbol foo",
                "10 L: bang"
            ],
            "{:?}",
            m
        );
    }
    let hv =
        "#X obj 0 0 loadbang;\n#X obj 0 0 del 10;\n#X msg 0 0 list 4 5;\n#X obj 0 0 print L;\n\
              #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
    assert_eq!(timed_prints(hv, CompatMode::Hvcc), ["10 L: list 4 5"]);
}

/// `tests/patches/trigany/trga_f_queue.pd` / `trga_h_queuefl.pd` / `trga_i_queueany.pd`: a host bang into
/// `[r go]` sends `foo 1`, then a bare `float`, into `[t b f s a]`, and `foo 1` into `[t b a]`.
#[test]
fn queue_posts_once_per_outlet_other_than_b_or_a_and_takes_a_float_message_as_its_float() {
    let body = "#X obj 0 0 r go;\n#X obj 0 0 t b b;\n#X msg 0 0 foo 1;\n#X msg 0 0 float;\n\
                #X obj 0 0 t b f s a;\n#X obj 0 0 print B;\n#X obj 0 0 print F;\n#X obj 0 0 print S;\n\
                #X obj 0 0 print A;\n#X connect 0 0 1 0;\n#X connect 1 0 3 0;\n#X connect 1 1 2 0;\n\
                #X connect 2 0 4 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 4 1 6 0;\n\
                #X connect 4 2 7 0;\n#X connect 4 3 8 0;\n";
    let ba = "#X obj 0 0 r go;\n#X msg 0 0 foo 1;\n#X obj 0 0 t b a;\n#X obj 0 0 print B;\n\
              #X obj 0 0 print A;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
              #X connect 2 1 4 0;\n";
    for m in PD {
        assert_eq!(
            queue_prints(body, m),
            [
                "A: foo 1",
                POST,
                POST,
                "B: bang",
                "A: 0",
                "S: symbol float",
                "F: 0",
                "B: bang"
            ],
            "{:?}",
            m
        );
        assert_eq!(queue_prints(ba, m), ["A: foo 1", "B: bang"], "{:?}", m);
    }
}
