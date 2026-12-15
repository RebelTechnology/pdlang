//! Pd's `trigger` list outlet `l` in libpd / pdlang mode (src/x_connective.c at f009fd8d: `trigger_new` reads a cast
//! by its first character, `trigger_list` sends the incoming atoms with `outlet_list`, `trigger_anything` posts for a
//! message with another selector): the casts read, the message the outlet sends for each input on the static
//! schedule ([`super::pd_trigger_l`]) and the run-time queue ([`super::super::qsim::pd_trigger_ql`]), and the prints
//! of the static loadbang schedule, the timed path and the queue against libpd's traces of the same shapes
//! (`tests/patches/trigl/`, rows of `tests/cases/trigl.mk`). A pointer outlet and an unknown cast stay refused with
//! Pd's reason; hvcc mode keeps its refusal of `l` and its text.
use super::super::msg::{trigger_casts, trigger_casts_pd, Cast, PdTrigL};
use super::super::qsim::pd_trigger_ql;
use super::pd_trigger_l;
use crate::control::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    insert_binop_vars(&p)
}

fn node(text: &str) -> Node {
    let p = pt(&format!("#X obj 10 10 {};\n", text), CompatMode::Libpd);
    p.nodes
        .into_iter()
        .find(|n| n.kind == NodeKind::Object)
        .expect("a box")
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

/// `[SRC] -> [MSG( -> [t l a b]`, outlets into `print L` / `A` / `B`.
fn lab(src: &str, msg: &str) -> String {
    format!(
        "{}\n#X msg 10 40 {};\n#X obj 10 70 t l a b;\n#X obj 10 100 print L;\n#X obj 60 100 print A;\n\
         #X obj 110 100 print B;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
         #X connect 2 1 4 0;\n#X connect 2 2 5 0;\n",
        src, msg
    )
}

/// libpd's trace of `[t l a b]` for `5, bang, list 2 7, list, list foo 3, foo 1, list 4`
/// (`tests/patches/trigl/trl_c_static.pd`).
const LAB_STATIC: &[&str] = &[
    "B: bang",
    "A: 5",
    "L: 5",
    "B: bang",
    "A: bang",
    "L: bang",
    "B: bang",
    "A: 2 7",
    "L: 2 7",
    "B: bang",
    "A: bang",
    "L: bang",
    "B: bang",
    "A: list foo 3",
    "L: list foo 3",
    "B: bang",
    "A: foo 1",
    "error: trigger: generic messages can only be converted to 'b' or 'a'",
    "B: bang",
    "A: 4",
    "L: 4",
];

const LAB_MSG: &str = "5 \\, bang \\, list 2 7 \\, list \\, list foo 3 \\, foo 1 \\, list 4";

#[test]
fn casts_by_first_character() {
    use Cast::*;
    let c = trigger_casts_pd(&node("t l a b s f 3 list bang anything symbol float"), true).unwrap();
    assert_eq!(c, [L, A, B, S, F, F, L, B, A, S, F]);
    assert_eq!(trigger_casts_pd(&node("t"), true).unwrap(), [B, B]);
    // `s` off the pd modes' static schedule (not into a print) keeps its refusal text.
    let e = trigger_casts_pd(&node("t l s"), false).unwrap_err();
    assert!(
        e.text()
            .ends_with("trigger cast `s` is not supported (only a, b, f)"),
        "{}",
        e
    );
    let e = trigger_casts_pd(&node("t b p"), true).unwrap_err();
    assert!(
        e.text()
            .contains("trigger cast `p` (a pointer outlet) is not supported"),
        "{}",
        e
    );
    assert!(!e.text().contains("hvcc"), "{}", e);
    let e = trigger_casts_pd(&node("t x"), true).unwrap_err();
    assert!(
        e.text().contains(
            "trigger cast `x` is not supported (vanilla Pd posts \"trigger: x: bad type\""
        ),
        "{}",
        e
    );
    assert!(!e.text().contains("hvcc"), "{}", e);
    // hvcc mode: `l` and every other cast but a, b, f keep hvcc's refusal.
    for t in ["t l", "t p", "t x", "t bang"] {
        let e = trigger_casts(&node(t)).unwrap_err();
        assert!(
            e.text().contains("(ERROR_TRIGGER_ABFS: only a, f, s, b)"),
            "{}: {}",
            t,
            e
        );
    }
}

#[test]
fn list_outlet_message_static_and_queue() {
    let f = MAtom::F;
    let s = |x: &str| MAtom::Sym(x.to_string());
    let l = |v: Vec<MAtom>| PdTrigL::List(v);
    let cases: Vec<(Vec<MAtom>, PdTrigL<MAtom>)> = vec![
        (vec![MAtom::Bang], l(vec![s("list")])),
        (vec![s("bang")], l(vec![s("list")])),
        (vec![f(5.0)], l(vec![s("list"), f(5.0)])),
        (vec![s("float"), f(5.0)], l(vec![s("list"), f(5.0)])),
        (vec![s("float")], l(vec![s("list"), f(0.0)])),
        (vec![s("float"), s("x")], PdTrigL::BadArg),
        (vec![s("symbol"), s("foo")], l(vec![s("list"), s("foo")])),
        (vec![s("symbol")], l(vec![s("list"), s("")])),
        (vec![s("symbol"), f(3.0)], l(vec![s("list"), s("")])),
        (vec![f(2.0), f(7.0)], l(vec![f(2.0), f(7.0)])),
        (vec![s("list"), f(2.0), f(7.0)], l(vec![f(2.0), f(7.0)])),
        (vec![s("list")], l(vec![s("list")])),
        (vec![s("list"), f(4.0)], l(vec![s("list"), f(4.0)])),
        (
            vec![s("list"), s("foo"), f(3.0)],
            l(vec![s("list"), s("foo"), f(3.0)]),
        ),
        (vec![s("foo"), f(1.0)], PdTrigL::Generic),
        (vec![s("set"), f(1.0)], PdTrigL::Generic),
    ];
    let q = |a: &MAtom| match a {
        MAtom::F(v) => QAtom::F(QV::K(*v)),
        MAtom::Bang => QAtom::Bang,
        MAtom::Sym(x) => QAtom::Sym(x.clone()),
        MAtom::Stop => QAtom::Sym("stop".to_string()),
    };
    for (msg, want) in cases {
        assert_eq!(pd_trigger_l(&msg), want, "static {:?}", msg);
        let qwant = match &want {
            PdTrigL::List(v) => PdTrigL::List(v.iter().map(q).collect()),
            PdTrigL::Generic => PdTrigL::Generic,
            PdTrigL::BadArg => PdTrigL::BadArg,
        };
        let qmsg: Vec<QAtom> = msg.iter().map(q).collect();
        assert_eq!(pd_trigger_ql(&qmsg), qwant, "queue {:?}", msg);
    }
    // A run-time symbol after `symbol` is the list of that symbol; a run-time selector is `trigger_anything`.
    let id = QAtom::Id(QV::K(3.0));
    assert_eq!(
        pd_trigger_ql(&[QAtom::Sym("symbol".into()), id.clone()]),
        PdTrigL::List(vec![QAtom::Sym("list".into()), id.clone()])
    );
    assert_eq!(pd_trigger_ql(&[id, QAtom::F(QV::K(1.0))]), PdTrigL::Generic);
}

#[test]
fn static_schedule_prints_as_libpd() {
    let lb = "#X obj 10 10 loadbang;";
    for mode in PD {
        assert_eq!(
            static_prints(&lab(lb, LAB_MSG), mode),
            LAB_STATIC,
            "{:?}",
            mode
        );
        // `[t b f l]` (`trl_c_static`'s second box): `float` is the float 0, its list `0`.
        let body = "#X obj 10 10 loadbang;\n#X msg 10 40 5 \\, list \\, 7 2 \\, float;\n#X obj 10 70 t b f l;\n\
                    #X obj 10 100 print B2;\n#X obj 60 100 print F2;\n#X obj 110 100 print L2;\n\
                    #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 1 4 0;\n\
                    #X connect 2 2 5 0;\n";
        assert_eq!(
            static_prints(body, mode),
            [
                "L2: 5", "F2: 5", "B2: bang", "L2: bang", "F2: 0", "B2: bang", "L2: 7 2", "F2: 7",
                "B2: bang", "L2: 0", "F2: 0", "B2: bang"
            ],
            "{:?}",
            mode
        );
    }
}

#[test]
fn queue_prints_as_libpd() {
    let msg = format!("{} \\, symbol foo \\, symbol \\, list bar", LAB_MSG);
    let mut want: Vec<&str> = LAB_STATIC.to_vec();
    want.extend([
        "B: bang",
        "A: symbol foo",
        "L: symbol foo",
        "B: bang",
        "A: symbol",
        "L: symbol",
        "B: bang",
        "A: symbol bar",
        "L: symbol bar",
    ]);
    for mode in PD {
        assert_eq!(
            queue_prints(&lab("#X obj 10 10 r go;", &msg), mode),
            want,
            "{:?}",
            mode
        );
        // `[t l]` into `[sel 0 2]` (`trl_b_cons`): a list is its first atom; the empty list posts.
        let body = "#X obj 10 10 r go;\n#X msg 10 40 2 \\, 2 7 \\, 7 2 \\, 0 \\, bang \\, symbol foo;\n\
                    #X obj 10 70 t l;\n#X obj 10 100 sel 0 2;\n#X obj 10 130 print S0;\n\
                    #X obj 60 130 print S1;\n#X obj 110 130 print S2;\n#X connect 0 0 1 0;\n\
                    #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 3 1 5 0;\n\
                    #X connect 3 2 6 0;\n";
        assert_eq!(
            queue_prints(body, mode),
            [
                "S1: bang",
                "S1: bang",
                "S2: 7",
                "S0: bang",
                "error: select: no method for 'bang'",
                "S2: symbol foo"
            ],
            "{:?}",
            mode
        );
    }
}

#[test]
fn timed_path_prints_as_libpd() {
    // `trl_d_timed`'s first box at 10 ms through `[t l b]`.
    let body = "#X obj 10 10 loadbang;\n#X obj 10 40 del 10;\n\
                #X msg 10 70 5 \\, bang \\, symbol foo \\, list 2 7 \\, list \\, list foo 3 \\, foo 1 \\, list 4;\n\
                #X obj 10 100 t l b;\n#X obj 10 130 print L;\n#X obj 60 130 print B;\n#X connect 0 0 1 0;\n\
                #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 3 1 5 0;\n";
    let want: Vec<String> = [
        "B: bang",
        "L: 5",
        "B: bang",
        "L: bang",
        "B: bang",
        "L: symbol foo",
        "B: bang",
        "L: 2 7",
        "B: bang",
        "L: bang",
        "B: bang",
        "L: list foo 3",
        "B: bang",
        "error: trigger: generic messages can only be converted to 'b' or 'a'",
        "B: bang",
        "L: 4",
    ]
    .iter()
    .map(|l| format!("10 {}", l))
    .collect();
    for mode in PD {
        assert_eq!(timed_prints(body, mode), want, "{:?}", mode);
    }
}

#[test]
fn refusals_by_mode() {
    let one = |t: &str| {
        format!(
            "#X obj 10 10 loadbang;\n#X obj 10 40 {};\n#X obj 10 70 print P;\n#X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n",
            t
        )
    };
    for mode in PD {
        let e = ControlPlan::build(&pt(&one("t p"), mode)).unwrap_err();
        assert!(
            e.text()
                .contains("(a pointer outlet) is not supported: pdlang has no pointers"),
            "{:?}: {}",
            mode,
            e
        );
        let e = ControlPlan::build(&pt(&one("t q"), mode)).unwrap_err();
        assert!(
            e.text().contains("\"trigger: q: bad type\""),
            "{:?}: {}",
            mode,
            e
        );
        // `float` with a symbol argument from a message box: its responder's bad-arguments post, nothing sent.
        let body = "#X obj 10 10 loadbang;\n#X msg 10 40 float x;\n#X obj 10 70 t l;\n#X obj 10 100 print L;\n\
                    #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
        assert_eq!(
            static_prints(body, mode),
            ["error: bad arguments for message 'float' to object 'messresponder'"],
            "{:?}",
            mode
        );
    }
    let e = ControlPlan::build(&pt(&one("t l"), CompatMode::Hvcc)).unwrap_err();
    assert!(
        e.text()
            .contains("trigger cast `l` is not supported (only a, b, f)")
            && e.text().contains("ERROR_TRIGGER_ABFS"),
        "{}",
        e
    );
}
