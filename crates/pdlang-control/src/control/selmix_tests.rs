//! `sel` / `select` / `route` in libpd / pdlang mode as Pd 0.56-5 creates them (src/x_connective.c `select_new`,
//! `route_new`): a box of mixed arguments types every case by its first (`desugar::pd_typed_cases`: a float box's
//! symbol case is 0, a symbol box's float case the empty symbol); duplicate cases are accepted, the first matching
//! (`route_list`, `route_anything`, `sel2_float`, `sel2_symbol` return on the first hit); a selector `select` has no
//! method for is Pd's `select: no method for '<sel>'` post and nothing is sent. Each expected print is libpd's trace
//! of the probe of the same shape (`tests/patches/selmix/`, rows of `tests/cases/selmix.mk`), on the static loadbang
//! schedule; the run-time queue's are the `queue_*` tests. hvcc mode keeps hvcc's `__switchcase` and its refusal of
//! two cases of one hash.
use crate::control::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

/// The patch as the compile path builds it: the front end's rename ([`else_knob_as_knob`]), then the desugaring.
fn front(body: &str, mode: CompatMode) -> Patch {
    desugar_gui(&else_knob_as_knob(&pt(body, mode)))
}

/// `class` fed `msgs` in order (one `trigger` outlet each, right to left), outlet `j` of `class` into `print O<j>`
/// for `outs` outlets. `queue`: the trigger is banged by a `metro 500` that a `delay 700` stops (the run-time queue:
/// two ticks, at 0 and 500 ms); else by the loadbang (the static schedule).
fn fan(class: &str, msgs: &[&str], outs: usize, queue: bool) -> String {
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
    for j in 0..outs {
        s.push_str(&format!("#X obj 0 0 print O{};\n", j));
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
    for j in 0..outs {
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
fn static_prints(body: &str, mode: CompatMode) -> Result<Vec<String>, String> {
    let plan = ControlPlan::build(&front(body, mode))?.expect("engaged");
    assert!(
        plan.queue.is_none() && plan.timed.is_none(),
        "{:?}: not the static schedule",
        mode
    );
    Ok(plan
        .root_ops
        .iter()
        .filter_map(|o| match o {
            CtlOp::Print { label, atoms } => {
                let t: Vec<String> = atoms.iter().map(word).collect();
                Some(format!("{}: {}", label, t.join(" ")).trim_end().to_string())
            }
            _ => None,
        })
        .collect())
}

/// The run-time queue's print lines on its reference machine (48 kHz, one second), without times.
fn queue_prints(body: &str, mode: CompatMode) -> Vec<String> {
    let plan = ControlPlan::build(&front(body, mode))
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

/// `want` on the static schedule in both pd modes.
fn on_static(class: &str, msgs: &[&str], outs: usize, want: &[&str]) {
    for m in PD {
        let got = static_prints(&fan(class, msgs, outs, false), m)
            .unwrap_or_else(|e| panic!("static {:?} {}: {}", m, class, e));
        assert_eq!(got, want, "static {:?} {}", m, class);
    }
}

/// `want` twice (two metro ticks) on the run-time queue in both pd modes.
fn on_queue(class: &str, msgs: &[&str], outs: usize, want: &[&str]) {
    for m in PD {
        let twice: Vec<&str> = want.iter().chain(want.iter()).copied().collect();
        assert_eq!(
            queue_prints(&fan(class, msgs, outs, true), m),
            twice,
            "queue {:?} {}",
            m,
            class
        );
    }
}

fn both_paths(class: &str, msgs: &[&str], outs: usize, want: &[&str]) {
    on_static(class, msgs, outs, want);
    on_queue(class, msgs, outs, want);
}

const FLOAT_ROUTE_MSGS: [&str; 7] = ["0", "1", "2", "foo", "bar", "0 7", "foo 3"];

/// libpd's trace of `route 1 foo bar` (and of `route 1 0 0`) on [`FLOAT_ROUTE_MSGS`]: the symbol cases are 0, and
/// every message led by a symbol leaves the reject outlet whole (`route_anything` of a float box).
const FLOAT_ROUTE_WANT: [&str; 7] = [
    "O1: bang",
    "O0: bang",
    "O3: 2",
    "O3: foo",
    "O3: bar",
    "O1: 7",
    "O3: foo 3",
];

#[test]
fn a_float_route_reads_its_symbol_cases_as_zero() {
    both_paths("route 1 foo bar", &FLOAT_ROUTE_MSGS, 4, &FLOAT_ROUTE_WANT);
    both_paths(
        "route 1 foo",
        &["0", "1", "2", "foo", "0 7"],
        3,
        &["O1: bang", "O0: bang", "O2: 2", "O2: foo", "O1: 7"],
    );
}

#[test]
fn the_front_end_types_the_cases_by_the_first_argument() {
    use super::super::desugar::pd_typed_cases;
    let a = |s: &str| -> Vec<Arg> {
        s.split(' ')
            .map(|t| match t.parse::<f64>() {
                Ok(v) => Arg::Num(v),
                Err(_) => Arg::Sym(t.to_string()),
            })
            .collect()
    };
    assert_eq!(pd_typed_cases("route", &a("1 foo bar")), Some(a("1 0 0")));
    assert_eq!(
        pd_typed_cases("sel", &a("foo 1 bar")),
        Some(vec![
            Arg::Sym("foo".into()),
            Arg::Sym(String::new()),
            Arg::Sym("bar".into())
        ])
    );
    assert_eq!(pd_typed_cases("select", &a("1 bang")), Some(a("1 0")));
    // one type, one `sel` argument (Pd's one-case `select` keeps its type), another class, a `$` argument
    assert_eq!(pd_typed_cases("route", &a("1 2")), None);
    assert_eq!(pd_typed_cases("sel", &a("foo")), None);
    assert_eq!(pd_typed_cases("pack", &a("1 foo")), None);
    assert_eq!(pd_typed_cases("route", &a("1 \\$1")), None);
    // hvcc mode keeps the box's own arguments: the front-end rename runs in the pd modes only
    let body = "#X obj 0 0 route 1 foo;\n";
    let p = else_knob_as_knob(&pt(body, CompatMode::Hvcc));
    assert_eq!(p.nodes[0].args, a("1 foo"));
    let p = else_knob_as_knob(&pt(body, CompatMode::Libpd));
    assert_eq!(p.nodes[0].args, a("1 0"));
}

#[test]
fn a_symbol_sel_reads_its_float_case_as_the_empty_symbol() {
    // a bare `symbol` is the empty symbol (`pd_typedmess`): case 1; a float into a symbol box is rejected
    both_paths(
        "sel foo 1",
        &["symbol", "symbol foo", "1"],
        3,
        &["O1: bang", "O0: bang", "O2: 1"],
    );
}

#[test]
fn duplicate_cases_take_the_first() {
    both_paths("route 0 0", &["0", "1"], 3, &["O0: bang", "O2: 1"]);
    both_paths("route 1 0 0", &FLOAT_ROUTE_MSGS, 4, &FLOAT_ROUTE_WANT);
    both_paths("sel 1 1", &["1", "2"], 3, &["O0: bang", "O2: 2"]);
    both_paths("route foo foo", &["foo 1", "bar"], 3, &["O0: 1", "O2: bar"]);
}

#[test]
fn hvcc_mode_refuses_a_duplicate_case_hash() {
    let e = static_prints(&fan("route 0 0", &["0"], 3, false), CompatMode::Hvcc)
        .expect_err("hvcc mode refuses");
    assert!(e.contains("has two cases with the same hash"), "{}", e);
}

const NOMETHOD: &str = "error: select: no method for 'foo'";

#[test]
fn a_selector_select_has_no_method_for_is_pds_post_on_the_static_schedule() {
    // `sel 1 foo` is `sel 1 0`: `symbol foo` is rejected, `foo` posts
    for class in ["sel 1 foo", "sel 1 0"] {
        on_static(
            class,
            &["0", "1", "2", "symbol foo", "foo"],
            3,
            &["O1: bang", "O0: bang", "O2: 2", "O2: symbol foo", NOMETHOD],
        );
    }
    on_static(
        "sel foo bar",
        &["foo", "bar 1", "symbol foo"],
        3,
        &[NOMETHOD, "error: select: no method for 'bar'", "O0: bang"],
    );
    on_static("sel 3", &["foo", "3"], 2, &[NOMETHOD, "O0: bang"]);
    on_static(
        "select foo",
        &["bar 1", "symbol foo"],
        2,
        &["error: select: no method for 'bar'", "O0: bang"],
    );
}

#[test]
fn a_selector_into_a_one_case_sel_with_its_right_inlet_wired_posts_on_the_queue() {
    // `[5(` into the right inlet of `sel 3` (its queue primitive, Pd's `floatinlet_new`), then `[foo 1(` into the
    // left: the post, nothing sent; then `[5(` there: a hit. Two ticks of a metro the delay stops.
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 metro 500;\n#X msg 0 0 stop;\n#X obj 0 0 delay 700;\n\
                #X obj 0 0 t b b b;\n#X msg 0 0 5;\n#X msg 0 0 foo 1;\n#X msg 0 0 5;\n#X obj 0 0 sel 3;\n\
                #X obj 0 0 print O0;\n#X obj 0 0 print O1;\n#X connect 0 0 1 0;\n#X connect 0 0 3 0;\n\
                #X connect 3 0 2 0;\n#X connect 2 0 1 0;\n#X connect 1 0 4 0;\n#X connect 4 2 5 0;\n\
                #X connect 5 0 8 1;\n#X connect 4 1 6 0;\n#X connect 6 0 8 0;\n#X connect 4 0 7 0;\n\
                #X connect 7 0 8 0;\n#X connect 8 0 9 0;\n#X connect 8 1 10 0;\n";
    let want = ["error: select: no method for 'foo'", "O0: bang"];
    for m in PD {
        let twice: Vec<&str> = want.iter().chain(want.iter()).copied().collect();
        assert_eq!(queue_prints(body, m), twice, "{:?}", m);
    }
}

#[test]
fn a_selector_select_has_no_method_for_is_pds_post_on_the_queue() {
    for class in ["sel 1 foo", "sel 1 0"] {
        on_queue(
            class,
            &["0", "1", "2", "symbol foo", "foo"],
            3,
            &["O1: bang", "O0: bang", "O2: 2", "O2: symbol foo", NOMETHOD],
        );
    }
    on_queue(
        "sel foo bar",
        &["foo", "bar 1", "symbol foo"],
        3,
        &[NOMETHOD, "error: select: no method for 'bar'", "O0: bang"],
    );
    on_queue("sel 3", &["foo", "3"], 2, &[NOMETHOD, "O0: bang"]);
    on_queue(
        "select foo",
        &["bar 1", "symbol foo"],
        2,
        &["error: select: no method for 'bar'", "O0: bang"],
    );
}

#[test]
fn hvcc_mode_switches_a_selector_into_sel_on_its_hash() {
    let got = static_prints(&fan("sel foo", &["foo"], 2, false), CompatMode::Hvcc).expect("builds");
    assert_eq!(got, vec!["O0: bang".to_string()]);
}
