//! A C external on the run-time queue (`ext_q.rs`): the method a message calls, the outlet arms that run its downstream
//! depth first, the refusals, run on the reference machine with a scripted external (no C). The renders against libpd
//! running the real `choice` are the `p259` rows of the `externals-pd` leg.
use super::super::*;
use super::{is_pd_ext_target, resolve_ext_msg, PD_EXT_MSG_REFUSAL, PD_EXT_REENTER_REFUSAL};
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

fn queue(p: &Patch) -> Result<QueuePlan, String> {
    ControlPlan::build(&desugar_gui(p))
        .map(|c| c.expect("engaged").queue.expect("a run-time queue plan"))
}

/// What an external sends out of its outlets: (outlet, floats), in order.
type Sent = Vec<(u32, Vec<f32>)>;

/// Records every call and answers with `answer(method, args)`.
struct Script {
    calls: Vec<(u32, u32, Vec<f32>)>,
    answer: fn(u32, &[f32]) -> Sent,
}

impl ExtHost for Script {
    fn call(&mut self, inst: u32, method: u32, args: &[f32]) -> Vec<(u32, Vec<f32>)> {
        self.calls.push((inst, method, args.to_vec()));
        (self.answer)(method, args)
    }
}

/// The prints `@sample label: atoms` of the reference machine over `samples` samples.
fn run(q: &QueuePlan, host: &mut Script, samples: u64) -> Vec<String> {
    q.run_ext(48000.0, samples, host)
        .into_iter()
        .map(|(t, label, atoms)| {
            let v: Vec<String> = atoms
                .iter()
                .map(|a| match a {
                    TVal::F(f) => format!("{}", f),
                    TVal::S(s) => s.clone(),
                    TVal::Bang => "bang".to_string(),
                })
                .collect();
            format!("@{} {}: {}", t, label, v.join(" "))
        })
        .collect()
}

fn index_of(p: &Patch, name: &str) -> usize {
    p.nodes.iter().position(|n| n.name == name).expect("a box")
}

fn refusal(p: &Patch) -> String {
    match queue(p) {
        Err(e) => e,
        Ok(_) => panic!("expected a refusal"),
    }
}

/// `[loadbang] -> [msg] -> [choice] -> [print out]`.
fn chain(msg: &str) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X obj 0 0 choice;\n#X obj 0 0 print out;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        msg
    )
}

fn echo(method: u32, args: &[f32]) -> Vec<(u32, Vec<f32>)> {
    vec![(0, vec![method as f32 * 10.0 + args.len() as f32])]
}

#[test]
fn a_scripted_external_answers_a_list_and_its_outlet_runs_the_downstream() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let p = pt(&chain("1 0 0"), mode);
        let q = queue(&p).expect("lowers");
        assert_eq!(q.exts.len(), 1);
        assert_eq!(
            (q.exts[0].class.as_str(), q.exts[0].setup.as_str()),
            ("choice", "choice_setup")
        );
        let mut h = Script {
            calls: Vec::new(),
            answer: echo,
        };
        let out = run(&q, &mut h, 64);
        // the list method (slot 3) with the three floats; the scripted answer 33 reaches the print
        assert_eq!(h.calls, vec![(0, 3, vec![1.0, 0.0, 0.0])], "{:?}", mode);
        assert_eq!(out, vec!["@0 out: 33".to_string()], "{:?}", mode);
    }
}

#[test]
fn the_default_rules_pick_the_method() {
    let p = pt(&chain("0"), CompatMode::Libpd);
    let c = ext_class("choice").expect("described");
    let f = |x: f32| QAtom::F(QV::K(x));
    let s = |t: &str| QAtom::Sym(t.to_string());
    let m = |msg: &[QAtom]| resolve_ext_msg(c, msg).map(|r| r.map(|(m, a)| (m, a.len())));
    // `choice` has a list method only: a bang is the empty list, a float a one-atom list
    assert_eq!(m(&[QAtom::Bang]), Ok(Some((3, 0))));
    assert_eq!(m(&[f(2.0)]), Ok(Some((3, 1))));
    assert_eq!(m(&[f(2.0), f(3.0), f(4.0)]), Ok(Some((3, 3))));
    assert_eq!(m(&[s("list"), f(2.0), f(3.0)]), Ok(Some((3, 2))));
    // the table, in the order the class registers it after the slots: add, clear, print
    assert_eq!(m(&[s("add"), f(1.0), f(2.0)]), Ok(Some((5, 2))));
    assert_eq!(m(&[s("clear")]), Ok(Some((6, 0))));
    assert_eq!(m(&[s("print")]), Ok(Some((7, 0))));
    // a symbol, a selector the class lacks and a symbol argument are refused
    assert_eq!(m(&[s("frob"), f(1.0)]), Err(PD_EXT_MSG_REFUSAL));
    assert_eq!(m(&[s("add"), s("x")]), Err(PD_EXT_MSG_REFUSAL));
    assert_eq!(m(&[f(1.0), s("x")]), Err(PD_EXT_MSG_REFUSAL));
    drop(p);
}

#[test]
fn a_method_message_reaches_the_table_entry() {
    let q = queue(&pt(&chain("add 1 2 3"), CompatMode::Pdlang)).expect("lowers");
    let mut h = Script {
        calls: Vec::new(),
        answer: |_, _| Vec::new(),
    };
    let out = run(&q, &mut h, 64);
    assert_eq!(h.calls, vec![(0, 5, vec![1.0, 2.0, 3.0])]);
    assert!(out.is_empty(), "no message out of the outlet, so no print");
}

/// The first test of the pass-0 visibility: the downstream of the external's outlet holds a `[delay]`. The `Sched` lives
/// in the outlet arm, not in the dispatch body, so a bound that walks only the body would count no pending message.
#[test]
fn a_delay_after_the_external_is_bounded_and_runs() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let body =
            "#X obj 0 0 loadbang;\n#X msg 0 0 1 0 0;\n#X obj 0 0 choice;\n#X obj 0 0 delay 5;\n\
                    #X obj 0 0 print late;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                    #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n";
        let q = queue(&pt(body, mode)).expect("lowers");
        assert_eq!(q.delays.len(), 1);
        assert!(
            q.delays[0].bound >= 1,
            "the delay's pending bound sees the arm's Sched"
        );
        assert!(
            q.targets[0]
                .body
                .iter()
                .any(|s| matches!(s, QStmt::ExtCall { arms, .. } if !arms.is_empty())),
            "the flat body of the loadbang target holds the call with its arm"
        );
        let mut h = Script {
            calls: Vec::new(),
            answer: |_, _| vec![(0, vec![7.0])],
        };
        // 5 ms is 240 samples at 48 kHz: the delay's bang is delivered at a tick start after it
        let out = run(&q, &mut h, 512);
        assert_eq!(out.len(), 1, "{:?}: {:?}", mode, out);
        assert!(out[0].ends_with("late: bang"), "{}", out[0]);
    }
}

/// Pd's `outlet_float` runs each connection in turn, each to its end before the next, in the order they were made.
#[test]
fn two_connections_run_in_connection_order_depth_first() {
    for (first, second) in [("a", "b"), ("b", "a")] {
        let (c0, c1) = if first == "a" { (3, 4) } else { (4, 3) };
        let body = format!(
            "#X obj 0 0 loadbang;\n#X msg 0 0 1;\n#X obj 0 0 choice;\n#X obj 0 0 print a;\n\
             #X obj 0 0 print b;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X connect 2 0 {} 0;\n#X connect 2 0 {} 0;\n",
            c0, c1
        );
        let q = queue(&pt(&body, CompatMode::Pdlang)).expect("lowers");
        let mut h = Script {
            calls: Vec::new(),
            answer: |_, _| vec![(0, vec![1.0]), (0, vec![2.0])],
        };
        let out = run(&q, &mut h, 64);
        // two sends out of the outlet: each runs both prints before the next send
        assert_eq!(
            out,
            vec![
                format!("@0 {}: 1", first),
                format!("@0 {}: 1", second),
                format!("@0 {}: 2", first),
                format!("@0 {}: 2", second)
            ]
        );
    }
}

#[test]
fn a_feedback_path_into_the_same_instance_is_refused_by_name() {
    // `[choice]` out -> `[f]` -> `[msg 1(`'s left inlet is a plain loop; the path from the outlet back into the inlet:
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 choice;\n#X obj 0 0 + 1;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 1 0;\n";
    let e = refusal(&pt(body, CompatMode::Pdlang));
    assert!(e.contains("`choice`"), "{}", e);
    assert!(e.contains(PD_EXT_REENTER_REFUSAL), "{}", e);
}

#[test]
fn a_symbol_or_an_unknown_selector_is_refused_naming_the_class() {
    for msg in ["symbol hello", "frob 1"] {
        let e = refusal(&pt(&chain(msg), CompatMode::Libpd));
        assert!(
            e.contains("`choice`") && e.contains(PD_EXT_MSG_REFUSAL),
            "{}: {}",
            msg,
            e
        );
    }
}

#[test]
fn hvcc_mode_keeps_refusing_the_class() {
    let p = pt(&chain("1 0 0"), CompatMode::Hvcc);
    let e = check_lowered_classes(&p).expect_err("an unknown class in hvcc mode");
    assert!(e.contains("choice"), "{}", e);
    let _ = index_of(&p, "choice");
}

/// `[osc~] -> [avg~]` and `[loadbang] -> [avg~] -> [print avg]`: the box is a unit (its signal inlet) and the target of
/// a `bang`, one instance. The scripted external answers the bang with its outlet's value.
#[test]
fn avg_answers_a_bang_with_the_scripted_outlet_value() {
    let body =
        "#X obj 0 0 osc~ 440;\n#X obj 0 0 avg~;\n#X obj 0 0 loadbang;\n#X obj 0 0 print avg;\n\
                #X connect 0 0 1 0;\n#X connect 2 0 1 0;\n#X connect 1 0 3 0;\n";
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let q = queue(&pt(body, mode)).expect("lowers");
        assert_eq!(q.exts.len(), 1);
        assert_eq!(
            (q.exts[0].class.as_str(), q.exts[0].in_lets.as_str()),
            ("avg~", "s")
        );
        let mut h = Script {
            calls: Vec::new(),
            answer: |_, _| vec![(0, vec![0.25])],
        };
        let out = run(&q, &mut h, 64);
        // the bang method (slot 0), no arguments, instance 0; its float reaches the print
        assert_eq!(h.calls, vec![(0, 0, Vec::new())], "{:?}", mode);
        assert_eq!(out, vec!["@0 avg: 0.25".to_string()], "{:?}", mode);
    }
}

/// One numbering of the external boxes of both kinds, in node order: the `ExtCall` of `choice` and of `avg~` carry the
/// box's position among `choice`, `lrshift~` (a unit only) and `avg~`.
#[test]
fn one_numbering_covers_the_control_the_signal_and_the_mixed_boxes() {
    let body = "#X obj 0 0 loadbang;\n#X msg 0 0 1 0 0;\n#X obj 0 0 choice;\n#X obj 0 0 phasor~ 100;\n\
                #X obj 0 0 lrshift~ 3;\n#X obj 0 0 avg~;\n#X obj 0 0 print n;\n#X obj 0 0 print m;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 6 0;\n#X connect 3 0 4 0;\n\
                #X connect 4 0 5 0;\n#X connect 0 0 5 0;\n#X connect 5 0 7 0;\n";
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let q = queue(&pt(body, mode)).expect("lowers");
        let classes: Vec<&str> = q.exts.iter().map(|e| e.class.as_str()).collect();
        assert_eq!(classes, vec!["choice", "lrshift~", "avg~"], "{:?}", mode);
        let mut h = Script {
            calls: Vec::new(),
            answer: |method, _| vec![(0, vec![method as f32])],
        };
        let out = run(&q, &mut h, 64);
        // choice is instance 0 (its list method), avg~ instance 2 (its bang); lrshift~ (instance 1) is never called
        assert_eq!(
            h.calls,
            vec![(0, 3, vec![1.0, 0.0, 0.0]), (2, 0, Vec::new())],
            "{:?}",
            mode
        );
        assert_eq!(
            out,
            vec!["@0 n: 3".to_string(), "@0 m: 0".to_string()],
            "{:?}",
            mode
        );
    }
}

/// A bang into `avg~` with no `[print]` after it, and `avg~` with nothing calling it: a unit alone needs no queue.
#[test]
fn avg_with_no_message_into_it_needs_no_run_time_queue() {
    let body = "#X obj 0 0 osc~ 440;\n#X obj 0 0 avg~;\n#X connect 0 0 1 0;\n";
    let p = pt(body, CompatMode::Pdlang);
    assert!(
        !p.nodes.iter().any(|n| is_pd_ext_target(&p, n)),
        "no message edge reaches the box"
    );
    let body = "#X obj 0 0 osc~ 440;\n#X obj 0 0 avg~;\n#X obj 0 0 loadbang;\n#X connect 0 0 1 0;\n#X connect 2 0 1 0;\n";
    let p = pt(body, CompatMode::Pdlang);
    assert!(p.nodes.iter().any(|n| is_pd_ext_target(&p, n)));
}
