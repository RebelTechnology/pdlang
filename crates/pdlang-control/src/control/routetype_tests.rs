//! Pd's `route` with a symbol first argument in libpd / pdlang mode (prims.rs `pd_route_types`): `float`, `symbol`,
//! `list` and `bang` cases route by type (`route_list`), any other case by selector (`route_anything`), the reject
//! outlet sends the whole message, on the static loadbang schedule (sim.rs) and on the run-time queue (symvals.rs).
//! Each expected print is libpd's trace of the probe of the same shape (`tests/patches/vanobj/p341*.pd`, rows of the
//! compliance suite's `tests/cases/vanobj.mk`). hvcc mode keeps hvcc's `__switchcase` (a hash of element 0, or of element 1 after a
//! `symbol`); a message into a one-case symbol box's right inlet and a `float` message without a float are refused.
use crate::control::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

/// `class` fed `msgs` in order (one `trigger` outlet each, right to left), outlet `j` of `class` into `print
/// labels[j]`. `queue`: the trigger is banged by a `metro 500` that a `delay 700` stops (the run-time queue: two
/// ticks, at 0 and 500 ms); else by the loadbang (the static schedule).
fn fan(class: &str, msgs: &[&str], labels: &[&str], queue: bool) -> String {
    let n = msgs.len();
    let mut s = String::from("#X obj 0 0 loadbang;\n");
    if queue {
        s.push_str("#X obj 0 0 metro 500;\n#X msg 0 0 stop;\n#X obj 0 0 delay 700;\n");
    }
    let t = if queue { 4 } else { 1 };
    s.push_str(&format!("#X obj 0 0 t{};\n", " b".repeat(n)));
    for m in msgs {
        s.push_str(&format!("#X msg 0 0 {};\n", m));
    }
    let r = t + 1 + n;
    s.push_str(&format!("#X obj 0 0 {};\n", class));
    for l in labels {
        s.push_str(&format!("#X obj 0 0 print {};\n", l));
    }
    if queue {
        s.push_str(
            "#X connect 0 0 1 0;\n#X connect 0 0 3 0;\n#X connect 3 0 2 0;\n#X connect 2 0 1 0;\n",
        );
        s.push_str("#X connect 1 0 4 0;\n");
    } else {
        s.push_str("#X connect 0 0 1 0;\n");
    }
    for i in 0..n {
        s.push_str(&format!(
            "#X connect {} {} {} 0;\n",
            t,
            n - 1 - i,
            t + 1 + i
        ));
        s.push_str(&format!("#X connect {} 0 {} 0;\n", t + 1 + i, r));
    }
    for j in 0..labels.len() {
        s.push_str(&format!("#X connect {} {} {} 0;\n", r, j, r + 1 + j));
    }
    s
}

fn word(a: &MAtom) -> String {
    match a {
        MAtom::F(f) => format!("{}", f),
        MAtom::Bang => "bang".to_string(),
        MAtom::Stop => "stop".to_string(),
        MAtom::Sym(s) => s.clone(),
    }
}

/// The static schedule's print lines (`label: atoms`); the plan must be the static schedule's own.
fn static_prints(body: &str, mode: CompatMode) -> Vec<String> {
    let plan = ControlPlan::build(&insert_binop_vars(&pt(body, mode)))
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
            CtlOp::Print { label, atoms } => {
                let t: Vec<String> = atoms.iter().map(word).collect();
                Some(format!("{}: {}", label, t.join(" ")).trim_end().to_string())
            }
            _ => None,
        })
        .collect()
}

/// The run-time queue's print lines on its reference machine (48 kHz, one second), without times.
fn queue_prints(body: &str, mode: CompatMode) -> Vec<String> {
    let plan = ControlPlan::build(&desugar_gui(&pt(body, mode)))
        .unwrap_or_else(|e| panic!("{:?}: {}", mode, e))
        .expect("engaged");
    let q = plan.queue.expect("a run-time queue plan");
    q.run(48000.0, 48000)
        .into_iter()
        .map(|(_, label, atoms)| {
            let v: Vec<String> = atoms
                .iter()
                .map(|a| match a {
                    TVal::F(f) => format!("{}", f),
                    TVal::S(s) => s.clone(),
                    TVal::Bang => "bang".to_string(),
                })
                .collect();
            format!("{}: {}", label, v.join(" ")).trim_end().to_string()
        })
        .collect()
}

/// `want` on the static schedule, and twice (two metro ticks) on the queue, in both pd modes.
fn both_paths(class: &str, msgs: &[&str], labels: &[&str], want: &[&str]) {
    for m in PD {
        assert_eq!(
            static_prints(&fan(class, msgs, labels, false), m),
            want,
            "static {:?} {}",
            m,
            class
        );
        let twice: Vec<&str> = want.iter().chain(want.iter()).copied().collect();
        assert_eq!(
            queue_prints(&fan(class, msgs, labels, true), m),
            twice,
            "queue {:?} {}",
            m,
            class
        );
    }
}

const FIVE: [&str; 5] = ["symbol q", "7", "bang", "1 2", "foo 3"];

#[test]
fn each_type_case_routes_by_type_on_both_paths() {
    // p341a / p341b: Pd prints each message by its own case; the selector case drops the selector.
    both_paths(
        "route symbol float bang list foo",
        &FIVE,
        &["S", "F", "B", "L", "FOO", "REJ"],
        &["S: symbol q", "F: 7", "B: bang", "L: 1 2", "FOO: 3"],
    );
    // the typed selectors are the types: `float 4` a float, `list` alone and `bang` the empty list (bang),
    // `list x` and `symbol x` one symbol
    both_paths(
        "route float bang symbol",
        &["float 4", "list", "bang", "list x", "symbol y"],
        &["F", "B", "S", "REJ"],
        &["F: 4", "B: bang", "B: bang", "S: symbol x", "S: symbol y"],
    );
}

#[test]
fn a_mixed_box_routes_types_and_selectors() {
    // p341c: `route float foo`: a float by type, `foo 3` / `foo` by selector (the rest; none left is a bang)
    both_paths(
        "route float foo",
        &[
            "7",
            "foo 3",
            "foo",
            "float 4",
            "symbol q",
            "bar 1",
            "foo bar 2",
        ],
        &["F", "FOO", "REJ"],
        &[
            "F: 7",
            "FOO: 3",
            "FOO: bang",
            "F: 4",
            "REJ: symbol q",
            "REJ: bar 1",
            "FOO: bar 2",
        ],
    );
}

#[test]
fn the_reject_outlet_sends_the_whole_message() {
    // p341d: `route list`: a 1-atom list is one float (rejected), a symbol-led list leaves as its anything
    both_paths(
        "route list",
        &["list 5", "1 2", "list foo 3", "bang", "list"],
        &["L", "REJ"],
        &["REJ: 5", "L: 1 2", "L: foo 3", "REJ: bang", "REJ: bang"],
    );
    // a symbol message is `route_list` (rejected by a selector box, never matched by its symbol), an unnamed
    // selector and a symbol-led list are rejected whole
    both_paths(
        "route foo",
        &["symbol foo", "bar 1", "list foo 3", "3 4", "foo"],
        &["FOO", "REJ"],
        &[
            "REJ: symbol foo",
            "REJ: bar 1",
            "REJ: list foo 3",
            "REJ: 3 4",
            "FOO: bang",
        ],
    );
    // a float argument of a symbol box is the empty symbol (`atom_getsymbolarg`): `3` never matches it
    both_paths(
        "route foo 3",
        &["3", "foo 1"],
        &["FOO", "THREE", "REJ"],
        &["REJ: 3", "FOO: 1"],
    );
}

#[test]
fn a_float_route_keeps_its_float_cases() {
    // `route 1 2`: the first float selects and the rest leaves; a symbol is rejected
    both_paths(
        "route 1 2",
        &["1 5", "2", "3 4", "symbol q"],
        &["ONE", "TWO", "REJ"],
        &["ONE: 5", "TWO: bang", "REJ: 3 4", "REJ: symbol q"],
    );
}

#[test]
fn hvcc_mode_keeps_hvccs_switchcase() {
    // hvcc's `__switchcase` hashes element 0 (element 1 after `symbol`): `symbol q`, `7` and `1 2` reach no case,
    // a bang hashes as `bang`, and each case drops element 0 (`__slice 1 -1`)
    let body = fan(
        "route symbol float bang list foo",
        &FIVE,
        &["S", "F", "B", "L", "FOO", "REJ"],
        false,
    );
    assert_eq!(
        static_prints(&body, CompatMode::Hvcc),
        ["REJ: symbol q", "REJ: 7", "B: bang", "REJ: 1 2", "FOO: 3"]
    );
    // hvcc's `float` first case wraps a lone float (`float 7`, then the slice drops `float`); `symbol foo` matches
    // `foo` by its element 1
    let body = fan(
        "route float foo",
        &["7", "symbol foo"],
        &["F", "FOO", "REJ"],
        false,
    );
    assert_eq!(static_prints(&body, CompatMode::Hvcc), ["F: 7", "FOO: foo"]);
}

#[test]
fn a_one_case_symbol_box_right_inlet_and_a_bad_float_message_are_refused() {
    // Pd's `symbolinlet_new` replaces the one case: lowered on the run-time queue (`PD_ROUTE1`, symvals_tests.rs), not
    // on the static schedule (a float there is Pd's "inlet: expected 'symbol'"), where a symbol message stops before,
    // at the box's symbol refusal.
    let right = |head: &str, m: &str| {
        format!(
            "#X obj 0 0 loadbang;\n#X obj 0 0 {};\n#X msg 0 0 {};\n#X obj 0 0 route float;\n\
             #X obj 0 0 print o;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 1;\n\
             #X connect 3 0 4 0;\n",
            head, m
        )
    };
    const IN1: &str = "right inlet of a one-argument symbol `route`";
    for m in PD {
        for msg in ["symbol bar", "5"] {
            // the queue sets the case (a float there is the "inlet: expected 'symbol'" post)
            let q = build_queue(&desugar_gui(&pt(&right("metro 500", msg), m)));
            assert!(q.is_ok(), "{:?} queue [{}]: {:?}", m, msg, q.err());
        }
        let e = ControlPlan::build(&insert_binop_vars(&pt(&right("t b", "5"), m)))
            .expect_err("refused");
        assert!(e.contains(IN1), "{:?} static: {}", m, e);
        let e = ControlPlan::build(&insert_binop_vars(&pt(&right("t b", "symbol bar"), m)))
            .expect_err("refused");
        assert!(
            e.contains("a symbol message into `route` is not modelled"),
            "{:?} static: {}",
            m,
            e
        );
    }
    // `float` with a symbol argument: Pd's "bad arguments", no call
    for m in PD {
        let e = ControlPlan::build(&insert_binop_vars(&pt(
            &fan("route float", &["float x"], &["F", "R"], false),
            m,
        )))
        .expect_err("refused");
        assert!(
            e.contains("a `float` message whose argument is not a float"),
            "{:?}: {}",
            m,
            e
        );
    }
}
