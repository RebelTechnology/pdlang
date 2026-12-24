//! A C external on the run-time queue (`ext_q.rs`): the method a message calls, the outlet arms that run its downstream
//! depth first, the refusals, run on the reference machine with a scripted external (no C). The renders against libpd
//! running the real `choice` are the `p259` rows of the compliance suite (`tests/cases/externals.mk`). The classes
//! other than Pd's `extra/` ones are the fixture descriptors (`crates/pdlang-control/testdata/extpath/fixtures/pfx*.desc`),
//! each the shape of a class the lowering builds, loaded as `--ext-path` loads them: the registry is the process's, and
//! no other test uses the names.
use super::super::*;
use super::{
    box_heaps, else_lb_refusal, ext_boxes, is_ext_call_inlet, is_pd_ext_target,
    names_tables_to_read, resolve_ext_msg, EXT_CALL_MAX_FLOATS, EXT_ECHO_ARMS_MAX, EXT_PROXY_SHIFT,
    PD_EXT_ECHO_REFUSAL, PD_EXT_LIST_REFUSAL, PD_EXT_LIST_RUNTIME_REFUSAL, PD_EXT_MSG_REFUSAL,
    PD_EXT_OUTLET_MADE_REFUSAL, PD_EXT_OUTLET_REFUSAL, PD_EXT_REENTER_REFUSAL,
    PD_EXT_STORED_REFUSAL,
};
use crate::pdparse::CompatMode;
use pdlang_front::diag::Diag;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;

const H: &str = "#N canvas 0 0 400 300 10;\n";

/// The fixture descriptors' directory.
const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../crates/pdlang-control/testdata/extpath/fixtures"
);

/// Register every fixture descriptor (once per process).
fn load_fixtures() {
    static DONE: std::sync::Once = std::sync::Once::new();
    DONE.call_once(|| {
        let names: Vec<String> = std::fs::read_dir(FIXTURES)
            .expect("the fixtures dir")
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("desc"))
            .map(|p| p.file_stem().unwrap().to_str().unwrap().to_string())
            .collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        ExtClass::load_ext_path(&[FIXTURES.to_string()], &names).expect("the fixtures load");
    });
}

/// `n` control classes of `pfxacos`'s shape under the names `pfxcq<k>`, registered from a directory of their own.
fn many_classes(n: usize) -> Vec<String> {
    let text = std::fs::read_to_string(format!("{}/pfxacos.desc", FIXTURES)).expect("pfxacos");
    let d = std::env::temp_dir().join(format!("pdlang_ext_q_many_{}", std::process::id()));
    std::fs::create_dir_all(&d).expect("temp dir");
    let names: Vec<String> = (0..n).map(|k| format!("pfxcq{}", k)).collect();
    for name in &names {
        let t = text
            .replace(
                "class              pfxacos",
                &format!("class              {}", name),
            )
            .replace(
                "setup              pfxacos_setup",
                &format!("setup              {}_setup", name),
            );
        std::fs::write(d.join(format!("{}.desc", name)), t).expect("write");
    }
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    ExtClass::load_ext_path(&[d.to_string_lossy().to_string()], &refs).expect("loads");
    names
}

/// `pfxleak`, a control class of `pfxacos`'s shape whose `bang` leaks once the flag `-hold` (a float other than 0) or a
/// `hold` message turns its leak on (a `leaks` line, format 7), registered from a directory of its own (once per process).
fn leak_class() {
    static DONE: std::sync::Once = std::sync::Once::new();
    DONE.call_once(|| {
        let text = std::fs::read_to_string(format!("{}/pfxacos.desc", FIXTURES)).expect("pfxacos");
        let t = format!(
            "format             7\n{}leaks              -hold bang ; hold bang\n",
            text.replace("pfxacos", "pfxleak")
                .replace("A_DEFFLOAT", "A_GIMME")
                .replace(
                    "methods            bang float",
                    "methods            bang float hold(f)"
                )
                .replace("bang=0:1 float=0:1", "bang=0:1 float=0:1 hold=none")
        );
        let d = std::env::temp_dir().join(format!("pdlang_ext_q_leak_{}", std::process::id()));
        std::fs::create_dir_all(&d).expect("temp dir");
        std::fs::write(d.join("pfxleak.desc"), t).expect("write");
        ExtClass::load_ext_path(&[d.to_string_lossy().to_string()], &["pfxleak"]).expect("loads");
    });
}

/// The descriptor of `name`, the fixtures registered first.
fn ext_class(name: &str) -> Option<&'static ExtClass> {
    load_fixtures();
    crate::control::ext_class(name)
}

fn pt(body: &str, mode: CompatMode) -> Patch {
    load_fixtures();
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

fn queue(p: &Patch) -> Result<QueuePlan, Diag> {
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
        Err(e) => e.into_text(),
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
    let m = |msg: &[QAtom]| resolve_ext_msg(c, &[], msg).map(|r| r.map(|(m, a)| (m, a.len())));
    // `choice` has a list method only: a bang is the empty list, a float a one-atom list
    assert_eq!(m(&[QAtom::Bang]), Ok(Some((3, 0))));
    assert_eq!(m(&[f(2.0)]), Ok(Some((3, 1))));
    assert_eq!(m(&[f(2.0), f(3.0), f(4.0)]), Ok(Some((3, 3))));
    assert_eq!(m(&[s("list"), f(2.0), f(3.0)]), Ok(Some((3, 2))));
    // the table, in the order the class registers it after the slots: add, clear, print
    assert_eq!(m(&[s("add"), f(1.0), f(2.0)]), Ok(Some((5, 2))));
    assert_eq!(m(&[s("clear")]), Ok(Some((6, 0))));
    assert_eq!(m(&[s("print")]), Ok(Some((7, 0))));
    // a selector the class lacks calls nothing (Pd's no-method post); a symbol argument and a symbol are refused
    assert_eq!(m(&[s("frob"), f(1.0)]), Ok(None));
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

/// `[loadbang] -> [msg] -> [pfxleak ARGS] -> [print out]`.
fn leak_chain(msg: &str, args: &str) -> Patch {
    leak_class();
    pt(
        &format!(
            "#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X obj 0 0 pfxleak {};\n#X obj 0 0 print out;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
            msg, args
        ),
        CompatMode::Libpd,
    )
}

/// A box whose `leaks` flag has a value other than 0 is refused by name with its `id` on the queue and by `ext_boxes`,
/// which every route runs, with no message into it too; a message of a `leaks` method is refused whatever its value; a
/// flag at 0 and the other methods build.
#[test]
fn a_box_that_turns_on_a_heap_leak_is_refused_by_name_on_every_route() {
    let flag = "`pfxleak -hold 2` has the flag `-hold` with 2 after it at creation argument 0: a value other than 0 turns \
                on a heap leak of `pfxleak`, where each `bang` keeps a block";
    let e = queue(&leak_chain("bang", "-hold 2")).unwrap_err();
    assert!(
        e.is("LEAK_REFUSAL") && e.text().contains(flag),
        "{}",
        e.text()
    );
    let lone = pt("#X obj 0 0 pfxleak -hold 2;\n", CompatMode::Pdlang);
    let e = ext_boxes(&lone).unwrap_err();
    assert!(
        e.is("LEAK_REFUSAL") && e.text().contains(flag),
        "{}",
        e.text()
    );
    for v in ["1", "0"] {
        let e = queue(&leak_chain(&format!("hold {}", v), "")).unwrap_err();
        assert!(
            e.is("LEAK_REFUSAL")
                && e.text().contains(
                    "a `hold` message into `pfxleak` turns on a heap leak, where each `bang` keeps"
                ),
            "hold {}: {}",
            v,
            e.text()
        );
    }
    for (msg, args) in [("bang", "-hold 0"), ("bang", ""), ("3", "5")] {
        assert!(
            queue(&leak_chain(msg, args)).is_ok(),
            "{} into pfxleak {}",
            msg,
            args
        );
    }
}

#[test]
fn a_symbol_or_a_method_call_with_a_symbol_argument_is_refused_naming_the_class() {
    for msg in ["symbol hello", "add x"] {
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
    assert!(e.text().contains("choice"), "{}", e);
    let _ = index_of(&p, "choice");
}

/// `[osc~] -> [pfxavg~]` and `[loadbang] -> [pfxavg~] -> [print avg]`: the box is a unit (its signal inlet) and the target of
/// a `bang`, one instance. The scripted external answers the bang with its outlet's value.
#[test]
fn avg_answers_a_bang_with_the_scripted_outlet_value() {
    let body =
        "#X obj 0 0 osc~ 440;\n#X obj 0 0 pfxavg~;\n#X obj 0 0 loadbang;\n#X obj 0 0 print avg;\n\
                #X connect 0 0 1 0;\n#X connect 2 0 1 0;\n#X connect 1 0 3 0;\n";
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let q = queue(&pt(body, mode)).expect("lowers");
        assert_eq!(q.exts.len(), 1);
        assert_eq!(
            (q.exts[0].class.as_str(), q.exts[0].in_lets.as_str()),
            ("pfxavg~", "s")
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

/// One numbering of the external boxes of both kinds, in node order: the `ExtCall` of `choice` and of `pfxavg~` carry the
/// box's position among `choice`, `lrshift~` (a unit only) and `pfxavg~`.
#[test]
fn one_numbering_covers_the_control_the_signal_and_the_mixed_boxes() {
    let body = "#X obj 0 0 loadbang;\n#X msg 0 0 1 0 0;\n#X obj 0 0 choice;\n#X obj 0 0 phasor~ 100;\n\
                #X obj 0 0 lrshift~ 3;\n#X obj 0 0 pfxavg~;\n#X obj 0 0 print n;\n#X obj 0 0 print m;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 6 0;\n#X connect 3 0 4 0;\n\
                #X connect 4 0 5 0;\n#X connect 0 0 5 0;\n#X connect 5 0 7 0;\n";
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let q = queue(&pt(body, mode)).expect("lowers");
        let classes: Vec<&str> = q.exts.iter().map(|e| e.class.as_str()).collect();
        assert_eq!(classes, vec!["choice", "lrshift~", "pfxavg~"], "{:?}", mode);
        let mut h = Script {
            calls: Vec::new(),
            answer: |method, _| vec![(0, vec![method as f32])],
        };
        let out = run(&q, &mut h, 64);
        // choice is instance 0 (its list method), pfxavg~ instance 2 (its bang); lrshift~ (instance 1) is never called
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

/// A bang into `pfxavg~` with no `[print]` after it, and `pfxavg~` with nothing calling it: a unit alone needs no queue.
#[test]
fn avg_with_no_message_into_it_needs_no_run_time_queue() {
    let body = "#X obj 0 0 osc~ 440;\n#X obj 0 0 pfxavg~;\n#X connect 0 0 1 0;\n";
    let p = pt(body, CompatMode::Pdlang);
    assert!(
        !p.nodes.iter().any(|n| is_pd_ext_target(&p, n)),
        "no message edge reaches the box"
    );
    let body = "#X obj 0 0 osc~ 440;\n#X obj 0 0 pfxavg~;\n#X obj 0 0 loadbang;\n#X connect 0 0 1 0;\n#X connect 2 0 1 0;\n";
    let p = pt(body, CompatMode::Pdlang);
    assert!(p.nodes.iter().any(|n| is_pd_ext_target(&p, n)));
}

/// `[loadbang] -> [<msg>( -> [<class>]`, the message's float into the main signal inlet.
fn float_into(class: &str, msg: &str) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X obj 0 0 {};\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        msg, class
    )
}

/// A float into a main signal inlet declared by a `signal` method, with no float, list or anything method: Pd's
/// `pd_defaultfloat` reaches `pd_defaultanything`, which posts `<class>: no method for 'float'`; nothing is called. The
/// mixed `pfxavg~` (a bang method) and the units `pfxdelta~` / `pfxwrap~` alike, in both pd modes; a list of floats posts
/// the same.
#[test]
fn a_float_into_a_signal_method_main_inlet_posts_no_method_and_calls_nothing() {
    for class in ["pfxdelta~", "pfxwrap~", "pfxavg~"] {
        for msg in ["0.5", "list 0.5 2"] {
            for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
                let q = queue(&pt(&float_into(class, msg), mode)).expect("lowers");
                let mut h = Script {
                    calls: Vec::new(),
                    answer: |_, _| Vec::new(),
                };
                let out = run(&q, &mut h, 64);
                assert!(
                    h.calls.is_empty(),
                    "{} {} {:?}: {:?}",
                    class,
                    msg,
                    mode,
                    h.calls
                );
                assert_eq!(
                    out,
                    vec![format!("@0 error: {}: no method for 'float'", class)],
                    "{} {} {:?}",
                    class,
                    msg,
                    mode
                );
            }
        }
    }
}

/// A float into the `signal`-method main inlet of a class with a list method (`pfxlsig~`) is that method's call with a
/// list of one float (`pd_defaultfloat`), and nothing is posted.
#[test]
fn a_float_into_a_signal_method_main_inlet_of_a_list_method_class_calls_the_list_method() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let q = queue(&pt(&float_into("pfxlsig~", "0.5"), mode)).expect("lowers");
        let mut h = Script {
            calls: Vec::new(),
            answer: |_, _| Vec::new(),
        };
        let out = run(&q, &mut h, 64);
        // the list method (slot 3) of instance 0, the float as its one argument
        assert_eq!(h.calls, vec![(0, 3, vec![0.5])], "{:?}", mode);
        assert!(out.is_empty(), "{:?}: {:?}", mode, out);
    }
}

/// A scripted class with one clock: its `perform` of tick `t` issues `perform_ops[t]`, its method call issues
/// `method_ops`, its clock callback `fire_ops` and sends `fire_out` out of outlet 0. `log` records every entry in order.
struct ClockScript {
    log: Vec<String>,
    tick: usize,
    perform_ops: Vec<Vec<QClockOp>>,
    method_ops: Vec<QClockOp>,
    fire_ops: Vec<QClockOp>,
    fires: usize,
    pending: Vec<QClockOp>,
}

impl ClockScript {
    fn new(perform_ops: Vec<Vec<QClockOp>>) -> Self {
        ClockScript {
            log: Vec::new(),
            tick: 0,
            perform_ops,
            method_ops: Vec::new(),
            fire_ops: Vec::new(),
            fires: 0,
            pending: Vec::new(),
        }
    }
}

impl ExtHost for ClockScript {
    fn call(&mut self, _inst: u32, method: u32, args: &[f32]) -> Vec<(u32, Vec<f32>)> {
        if method >= EXT_CLOCK_METHOD {
            self.fires += 1;
            self.log.push(format!(
                "fire{} before perform{}",
                method - EXT_CLOCK_METHOD,
                self.tick
            ));
            self.pending = self.fire_ops.clone();
            return vec![(0, vec![self.tick as f32])];
        }
        self.log.push(format!("method{} {:?}", method, args));
        self.pending = self.method_ops.clone();
        Vec::new()
    }

    fn perform(&mut self, _inst: u32) {
        self.log.push(format!("perform{}", self.tick));
        self.pending = self.perform_ops.get(self.tick).cloned().unwrap_or_default();
        self.tick += 1;
    }

    fn clock_ops(&mut self, _inst: u32) -> Vec<QClockOp> {
        std::mem::take(&mut self.pending)
    }
}

fn delay(ms: f64) -> QClockOp {
    QClockOp::Delay { clock: 0, ms }
}

/// `[osc~] -> [pfxpeakamp~ 10] -> [print out]`: the unit's outlet reaches a print, the class has a clock.
const PEAK: &str = "#X obj 0 0 osc~ 440;\n#X obj 0 0 pfxpeakamp~ 10;\n#X obj 0 0 print out;\n\
                    #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";

/// The clock a `perform` sets with delay 0 fires at the next tick start, before that tick's unit call, and what its
/// callback sends out of the outlet reaches the downstream at that tick start: the shape of `pfxpeakamp~`.
#[test]
fn a_clock_set_in_perform_fires_at_the_next_tick_start_before_the_units_call() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let q = queue(&pt(PEAK, mode)).expect("lowers");
        assert_eq!(
            q.ext_clocks.len(),
            1,
            "{:?}: one node-owning clock per clock_new",
            mode
        );
        assert_eq!((q.ext_clocks[0].inst, q.ext_clocks[0].clock), (0, 0));
        // the instance's unit call of tick 1 sets the clock; ticks 0, 2, 3 do not
        let mut h = ClockScript::new(vec![vec![], vec![delay(0.0)]]);
        let out = q
            .run_ext_ticks(48000.0, 4, &[0], &mut h)
            .into_iter()
            .map(|(t, l, a)| format!("@{} {}: {:?}", t, l, a))
            .collect::<Vec<_>>();
        assert_eq!(
            h.log,
            vec![
                "perform0",
                "perform1",
                "fire0 before perform2",
                "perform2",
                "perform3"
            ],
            "{:?}",
            mode
        );
        // tick 1 is samples 64 .. 127: the clock fires at tick 2's start, sample 128, and the callback's float is
        // the number of unit calls so far
        assert_eq!(out, vec!["@128 out: [F(2.0)]".to_string()], "{:?}", mode);
    }
}

/// Setting a clock again takes its pending node off first (Pd's `clock_set` unsets): one firing, at the last time set.
/// `clock_unset` takes it off and nothing fires.
#[test]
fn a_second_clock_delay_replaces_the_pending_node_and_unset_removes_it() {
    let q = queue(&pt(PEAK, CompatMode::Libpd)).expect("lowers");
    // tick 0: delay 0 then delay 10 ms: 10 ms is 480 samples, so the one firing is 480 samples after tick 0's end
    // (sample 64): sample 544, delivered at the start of tick 9 (sample 576 is the first tick end past it)
    let mut h = ClockScript::new(vec![vec![delay(0.0), delay(10.0)]]);
    let out = q.run_ext_ticks(48000.0, 14, &[0], &mut h);
    assert_eq!(h.fires, 1, "{:?}", h.log);
    assert_eq!(out.len(), 1);
    assert_eq!(
        out[0].0 / 64,
        8,
        "fires at the start of the tick whose end passes 544: {:?}",
        out
    );
    // unset after set: nothing fires
    let mut h = ClockScript::new(vec![vec![delay(0.0), QClockOp::Unset { clock: 0 }]]);
    let out = q.run_ext_ticks(48000.0, 6, &[0], &mut h);
    assert_eq!((h.fires, out.len()), (0, 0), "{:?}", h.log);
    // a clock never set never fires
    let mut h = ClockScript::new(vec![]);
    assert!(q.run_ext_ticks(48000.0, 6, &[0], &mut h).is_empty());
    assert_eq!(h.fires, 0);
}

/// The queue holds at most one pending node per clock and two nodes are reserved for it: a callback that sets its own
/// clock again (a periodic clock) never exceeds the plan's capacity.
#[test]
fn a_callback_that_sets_its_own_clock_repeats_inside_the_reserved_nodes() {
    let q = queue(&pt(PEAK, CompatMode::Pdlang)).expect("lowers");
    let mut h = ClockScript::new(vec![vec![delay(0.0)]]);
    h.fire_ops = vec![delay(2.0)];
    // 2 ms is 96 samples: the clock repeats from the first firing on, a bit over one in two ticks
    let out = q.run_ext_ticks(48000.0, 20, &[0], &mut h);
    // fires at Pd times 64 + 96 j samples, each delivered at the first tick start after it: j = 0 .. 12 in 20 ticks
    assert_eq!(h.fires, 13, "{:?}", h.log);
    assert_eq!(out.len(), h.fires);
    assert!(q.capacity >= 2, "two nodes per clock reserved");
}

/// A message method (a float into the forwarding inlet 1) calls `ft1` with the float, and a clock call it makes is
/// scheduled from the dispatched node's own time.
#[test]
fn a_float_into_the_forwarding_inlet_calls_ft1_and_a_method_may_set_the_clock() {
    let body = "#X obj 0 0 osc~ 440;\n#X obj 0 0 pfxpeakamp~ 10;\n#X obj 0 0 print out;\n\
                #X obj 0 0 loadbang;\n#X msg 0 0 50;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                #X connect 3 0 4 0;\n#X connect 4 0 1 1;\n";
    let q = queue(&pt(body, CompatMode::Libpd)).expect("lowers");
    let mut h = ClockScript::new(vec![]);
    h.method_ops = vec![delay(3.0)];
    let out = q.run_ext_ticks(48000.0, 6, &[0], &mut h);
    // `ft1` is the third entry after the five slots' table (`signal`, `dsp`, `ft1`): method 7; the float is 50
    assert_eq!(h.log[0], "method7 [50.0]", "{:?}", h.log);
    // 3 ms is 144 samples after the loadbang node's time 0: the clock's Pd time is sample 144, and it is delivered at
    // the start of tick 2 (sample 128 is the first tick start whose tick end passes 144); a print reports the Pd time
    assert_eq!(h.fires, 1, "{:?}", h.log);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].0, 144, "{:?}", out);
}

/// A list into the float-forwarding inlet is re-sent as `ft1 50 7`, which Pd's `pd_typedmess` calls with the first float.
#[test]
fn a_list_into_the_forwarding_inlet_calls_ft1_with_its_first_float() {
    let body = "#X obj 0 0 osc~ 440;\n#X obj 0 0 pfxpeakamp~ 10;\n#X obj 0 0 print out;\n\
                #X obj 0 0 loadbang;\n#X msg 0 0 50 7;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                #X connect 3 0 4 0;\n#X connect 4 0 1 1;\n";
    let q = queue(&pt(body, CompatMode::Libpd)).expect("lowers");
    let mut h = ClockScript::new(vec![]);
    q.run_ext_ticks(48000.0, 2, &[0], &mut h);
    assert_eq!(h.log[0], "method7 [50.0]", "{:?}", h.log);
}

/// A symbol into the forwarding inlet is `inlet_wrong` in Pd: refused by name (a bang, which a host receiver may send, is dropped).
#[test]
fn only_a_float_goes_into_the_forwarding_inlet() {
    for msg in ["symbol x", "frob 1"] {
        let body = format!(
            "#X obj 0 0 osc~ 440;\n#X obj 0 0 pfxpeakamp~ 10;\n#X obj 0 0 print out;\n\
             #X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X connect 3 0 4 0;\n#X connect 4 0 1 1;\n",
            msg
        );
        let e = refusal(&pt(&body, CompatMode::Libpd));
        assert!(
            e.contains("`pfxpeakamp~`") && e.contains(PD_EXT_MSG_REFUSAL),
            "{}: {}",
            msg,
            e
        );
    }
}

/// A `pfxpeakamp~` whose outlet goes nowhere and that nothing calls still runs its clock, as Pd's does: its
/// `perform` may read what the clock leaves (`sigmund~`'s analysis empties the buffer its `perform` fills).
#[test]
fn peakamp_with_nothing_connected_still_runs_its_clock() {
    let p = pt(
        "#X obj 0 0 osc~ 440;\n#X obj 0 0 pfxpeakamp~ 10;\n#X connect 0 0 1 0;\n",
        CompatMode::Libpd,
    );
    assert!(p.nodes.iter().any(|n| is_pd_ext_target(&p, n)));
    let p = pt(PEAK, CompatMode::Libpd);
    assert!(p.nodes.iter().any(|n| is_pd_ext_target(&p, n)));
}

/// Control classes of a float method and a bang method: one function of the float in (`pfxacos`), and one with a
/// `floatinlet_new` right inlet beside it (`pfxcrdiv`).
const NINE: [&str; 2] = ["pfxacos", "pfxcrdiv"];

/// `[loadbang] -> [msg] -> [obj] -> [print out]`.
fn chain_of(obj: &str, msg: &str) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X obj 0 0 {};\n#X obj 0 0 print out;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        msg, obj
    )
}

#[test]
fn a_control_class_lowers_and_a_float_and_a_bang_call_its_methods() {
    for class in NINE {
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            for obj in [class.to_string(), format!("{} 0.5", class)] {
                for (msg, call, shown) in [
                    ("1.5", (0, 1, vec![1.5]), "11"),
                    ("bang", (0, 0, vec![]), "0"),
                ] {
                    let q = queue(&pt(&chain_of(&obj, msg), mode))
                        .unwrap_or_else(|e| panic!("`{}` ({:?}) does not lower: {}", obj, mode, e));
                    assert_eq!(q.exts.len(), 1, "{}", obj);
                    assert_eq!(
                        (q.exts[0].class.as_str(), q.exts[0].setup.clone()),
                        (class, format!("{}_setup", class)),
                        "{}",
                        obj
                    );
                    assert_eq!(q.exts[0].creation.len(), obj.split(' ').count() - 1);
                    let mut h = Script {
                        calls: Vec::new(),
                        answer: echo,
                    };
                    let out = run(&q, &mut h, 64);
                    // the float method (slot 1) with the float, or the bang method (slot 0); the scripted answer is
                    // method * 10 + the number of arguments, and it reaches the print
                    assert_eq!(h.calls, vec![call], "{} {}", obj, msg);
                    assert_eq!(out, vec![format!("@0 out: {}", shown)], "{} {}", obj, msg);
                }
            }
        }
    }
}

/// hvcc mode has no C externals: a loaded control class is refused with the class named.
#[test]
fn a_loaded_control_class_is_refused_by_name_in_hvcc_mode() {
    for class in NINE {
        let p = pt(&chain_of(class, "1.5"), CompatMode::Hvcc);
        // the class check's text, which `pdlang dev queue-diag` prints as `queue: <text>`
        assert_eq!(
            check_lowered_classes_env(&p, false, false).map_err(Diag::into_text),
            Err(format!(
                "control: `{c}` (node 2): class `{c}` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don't know how to parse object \"{c}\")",
                c = class
            ))
        );
    }
}

/// The `floatinlet_new` inlets of the control classes, (class box, inlet): the right inlet of `pfxcrdiv`, `pfxcpol`,
/// `pfxmaximum` and `pfxline` and both right inlets of `pfxsplit`.
const FLOAT_INLETS: [(&str, usize); 6] = [
    ("pfxcrdiv 2", 1),
    ("pfxcpol", 1),
    ("pfxsplit 1 5", 1),
    ("pfxsplit 1 5", 2),
    ("pfxmaximum 3", 1),
    ("pfxline 10 20", 1),
];

/// The class of a box text.
fn class_of(obj: &str) -> &str {
    obj.split(' ').next().expect("a class")
}

/// A float, a `float` message or a list of one float into a `floatinlet_new` inlet is a write into the object: one call
/// of [`EXT_INLET_METHOD`] `+ inlet` with the float, no arms (the class's method does not run and nothing is sent), in
/// both pd modes. The inlet is a call inlet, unlike the others of the class that have no method.
#[test]
fn a_float_into_a_floatinlet_inlet_is_a_slot_write_with_no_arms() {
    for (obj, inlet) in FLOAT_INLETS {
        let class = class_of(obj);
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            for msg in ["4", "float 4", "float 4 5", "list 4"] {
                let q = queue(&pt(&rig_of(obj, class, msg, InletIdx::new(inlet)), mode))
                    .unwrap_or_else(|e| panic!("`{}` {} {}: {}", obj, inlet, msg, e));
                let method = EXT_INLET_METHOD + inlet as u32;
                assert_eq!(ext_calls_of(&q), vec![(method, vec![])], "{} {}", obj, msg);
                // the host sends nothing out of a write and the downstream does not run
                let (calls, out) = calls_and_prints(&q, echo);
                assert_eq!(calls, vec![(0, method, vec![4.0])], "{} {}", obj, msg);
                assert!(out.is_empty(), "{} {}: {:?}", obj, msg, out);
            }
            // a `float` message with no atom is the float 0 (`pd_typedmess`)
            let q = queue(&pt(
                &rig_of(obj, class, "float", InletIdx::new(inlet)),
                mode,
            ))
            .expect("lowers");
            let (calls, _) = calls_and_prints(&q, echo);
            let method = EXT_INLET_METHOD + inlet as u32;
            assert_eq!(calls, vec![(0, method, vec![0.0])], "{}", obj);
        }
        let p = pt(
            &rig_of(obj, class, "4", InletIdx::new(inlet)),
            CompatMode::Libpd,
        );
        let n = &p.nodes[index_of(&p, class)];
        assert!(
            is_ext_call_inlet(n, InletIdx::new(0)) && is_ext_call_inlet(n, InletIdx::new(inlet)),
            "{}",
            obj
        );
        assert!(!is_ext_call_inlet(
            n,
            InletIdx::new(ext_class(class).unwrap().inlets.len())
        ));
    }
    let p = pt(PEAK, CompatMode::Libpd);
    let n = &p.nodes[index_of(&p, "pfxpeakamp~")];
    assert!(is_ext_call_inlet(n, InletIdx::new(0)) && is_ext_call_inlet(n, InletIdx::new(1)));
}

/// Pd's `floatinlet_class` has a `float` method and an `anything` one that is `inlet_wrong`: a bang, a symbol, a list of
/// two or more atoms, a `float` message that starts with a symbol and any other message post an error and change nothing.
/// A host receiver may send any of them, so none is refused: each lowers to no call at all.
#[test]
fn any_other_message_into_a_floatinlet_inlet_is_dropped_not_refused() {
    for (obj, inlet) in FLOAT_INLETS {
        let class = class_of(obj);
        for msg in [
            "bang", "symbol x", "list", "list 1 2", "1 2", "list x", "float x", "frob 3", "set 3",
        ] {
            let q = queue(&pt(
                &rig_of(obj, class, msg, InletIdx::new(inlet)),
                CompatMode::Pdlang,
            ))
            .unwrap_or_else(|e| panic!("`{}` {} {}: {}", obj, inlet, msg, e));
            assert_eq!(ext_calls_of(&q), vec![], "{} {}", obj, msg);
        }
    }
}

/// A list of two floats into the MAIN inlet of a class with more than one inlet and no `list` method stays refused by
/// name: Pd's `obj_list` would write the second float into the next inlet, which a call of the main inlet's method does
/// not. (`pfxmaximum` has a `list` method, which takes the whole list.)
#[test]
fn a_list_of_floats_into_the_main_inlet_of_a_class_with_floatinlets_is_refused_by_name() {
    for (obj, _) in FLOAT_INLETS {
        let class = class_of(obj);
        if ext_class(class)
            .unwrap()
            .methods
            .iter()
            .any(|m| m == "list")
        {
            continue;
        }
        let e = refusal(&pt(&chain_of(obj, "0.5 0.25"), CompatMode::Libpd));
        assert!(
            e.contains(&format!("`{}`", class)) && e.contains(PD_EXT_MSG_REFUSAL),
            "{}",
            e
        );
    }
}

/// A write is a call of the instance like any other: a message into the right inlet and one into the main inlet run in
/// the order they are sent, the write first, and the outlets' arms belong to the main inlet's call only.
#[test]
fn a_write_then_a_float_into_the_main_inlet_is_two_calls_in_order() {
    let body = "#X obj 0 0 loadbang;\n#X msg 0 0 2;\n#X msg 0 0 7;\n#X obj 0 0 pfxcpol;\n\
                #X obj 0 0 print o0;\n#X obj 0 0 print o1;\n\
                #X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 1 0 3 1;\n#X connect 2 0 3 0;\n\
                #X connect 3 0 4 0;\n#X connect 3 1 5 0;\n";
    let q = queue(&pt(body, CompatMode::Libpd)).expect("lowers");
    let (calls, out) = calls_and_prints(&q, |m, _| {
        if m == 1 {
            vec![(1, vec![0.5]), (0, vec![7.0])]
        } else {
            Vec::new()
        }
    });
    assert_eq!(
        calls,
        vec![(0, EXT_INLET_METHOD + 1, vec![2.0]), (0, 1, vec![7.0])]
    );
    assert_eq!(out, vec!["@0 o1: 0.5", "@0 o0: 7"]);
}

/// A list of floats into a one-inlet class with no list method goes to its float method with the first atom (Pd's
/// `obj_list`); into a class with a second inlet the same message would also write that inlet, which the queue refuses.
#[test]
fn a_list_of_floats_into_a_one_inlet_float_method_class_goes_to_the_float_method_with_the_first_atom(
) {
    let f = |x: f32| QAtom::F(QV::K(x));
    let list = [f(0.5), f(0.25)];
    for class in NINE {
        let c = ext_class(class).expect("described");
        let r = resolve_ext_msg(c, &[], &list).map(|r| r.map(|(m, a)| (m, a.len())));
        if c.inlets.len() == 1 {
            assert_eq!(r, Ok(Some((1, 1))), "{}", class);
        } else {
            assert_eq!(r, Err(PD_EXT_MSG_REFUSAL), "{}", class);
        }
    }
    let q = queue(&pt(&chain_of("pfxacos", "0.5 0.25"), CompatMode::Libpd)).expect("lowers");
    let mut h = Script {
        calls: Vec::new(),
        answer: |_, _| Vec::new(),
    };
    run(&q, &mut h, 64);
    assert_eq!(h.calls, vec![(0, 1, vec![0.5])]);
    {
        let class = "pfxcrdiv";
        let e = refusal(&pt(&chain_of(class, "0.5 0.25"), CompatMode::Libpd));
        assert!(
            e.contains(&format!("`{}`", class)) && e.contains(PD_EXT_MSG_REFUSAL),
            "{}",
            e
        );
    }
    for class in NINE {
        let e = refusal(&pt(&chain_of(class, "symbol x"), CompatMode::Libpd));
        assert!(
            e.contains(&format!("`{}`", class)) && e.contains(PD_EXT_MSG_REFUSAL),
            "{}",
            e
        );
    }
}

/// Control classes with table methods: `pfxmean` with two outlets and a `list` and a `clear` method, `pfxaccum` with
/// inlets that forward `ft1` and `ft2` and a `set` method, `pfxpeak` with three outlets and an inlet that forwards `ft1`.
const FOUR: [&str; 3] = ["pfxmean", "pfxaccum", "pfxpeak"];

/// The outlets `class` sends from, each wired to a `[print o<k>]`.
fn outlets_of(class: &str) -> usize {
    ext_class(class).expect("described").outlets.len()
}

/// `[loadbang] -> [msg] -> [obj]` into inlet `inlet`, and a `[print o<k>]` on each outlet of the class `class`.
fn rig_of(obj: &str, class: &str, msg: &str, inlet: InletIdx) -> String {
    let mut s = format!(
        "#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X obj 0 0 {};\n#X connect 0 0 1 0;\n#X connect 1 0 2 {};\n",
        msg, obj, inlet
    );
    for k in 0..outlets_of(class) {
        s.push_str(&format!(
            "#X obj 0 0 print o{};\n#X connect 2 {} {} 0;\n",
            k,
            k,
            3 + k
        ));
    }
    s
}

/// The method and the outlets of the arms of every [`QStmt::ExtCall`] in the first target's body.
fn ext_calls_of(q: &QueuePlan) -> Vec<(u32, Vec<usize>)> {
    q.targets[0]
        .body
        .iter()
        .filter_map(|s| match s {
            QStmt::ExtCall { method, arms, .. } => {
                Some((*method, arms.iter().map(|a| a.outlet.index()).collect()))
            }
            _ => None,
        })
        .collect()
}

/// The calls a scripted external received, (instance, method, floats), and the prints.
type CallsAndPrints = (Vec<(u32, u32, Vec<f32>)>, Vec<String>);

/// Run `q` against a scripted external answering every call with `answer`.
fn calls_and_prints(q: &QueuePlan, answer: fn(u32, &[f32]) -> Sent) -> CallsAndPrints {
    let mut h = Script {
        calls: Vec::new(),
        answer,
    };
    let out = run(q, &mut h, 64);
    (h.calls, out)
}

/// A float or a bang into each of the classes with table methods, with its creation argument or without, in both pd
/// modes, is a call of the float method (slot 1) or the bang method (slot 0) with an arm for the one connected outlet.
/// Pd drops the arguments past the creation types: `[pfxmean 5]` (no types) and `[pfxpeak 3 4]` lower as they would
/// run.
#[test]
fn each_table_method_control_class_lowers_and_a_float_and_a_bang_call_its_methods() {
    let boxes = |class: &str| -> Vec<String> {
        match class {
            "pfxmean" => vec!["pfxmean".into(), "pfxmean 5".into()],
            "pfxaccum" => vec![
                "pfxaccum".into(),
                "pfxaccum 1".into(),
                "pfxaccum -2.5".into(),
            ],
            _ => vec![
                class.to_string(),
                format!("{} 5", class),
                format!("{} -3", class),
                format!("{} 3 4", class),
            ],
        }
    };
    for class in FOUR {
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            for obj in boxes(class) {
                for (msg, call, shown) in [
                    ("1.5", (0, 1, vec![1.5]), "11"),
                    ("bang", (0, 0, vec![]), "0"),
                ] {
                    let q = queue(&pt(&chain_of(&obj, msg), mode))
                        .unwrap_or_else(|e| panic!("`{}` ({:?}) does not lower: {}", obj, mode, e));
                    assert_eq!(q.exts.len(), 1, "{}", obj);
                    assert_eq!(
                        (q.exts[0].class.as_str(), q.exts[0].setup.clone()),
                        (class, format!("{}_setup", class)),
                        "{}",
                        obj
                    );
                    assert_eq!(q.exts[0].creation.len(), obj.split(' ').count() - 1);
                    let (calls, out) = calls_and_prints(&q, echo);
                    // the scripted answer is method * 10 + the number of arguments, from outlet 0, into the print
                    assert_eq!(calls, vec![call], "{} {}", obj, msg);
                    assert_eq!(out, vec![format!("@0 out: {}", shown)], "{} {}", obj, msg);
                }
            }
        }
    }
}

/// hvcc mode has no C externals: each class with table methods is refused with the class named.
#[test]
fn each_table_method_control_class_is_refused_by_name_in_hvcc_mode() {
    for class in FOUR {
        let p = pt(&chain_of(class, "1.5"), CompatMode::Hvcc);
        assert_eq!(
            check_lowered_classes_env(&p, false, false).map_err(Diag::into_text),
            Err(format!(
                "control: `{c}` (node 2): class `{c}` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don't know how to parse object \"{c}\")",
                c = class
            ))
        );
    }
}

/// A class of three outlets may send three floats from them in one call, outlet 2 first, then 1, then 0 (as cyclone's
/// `peak` does). The statement holds one arm per connected outlet, in outlet number order; the order they run in is the
/// order the external sends, which the scripted external here makes 2, 1, 0 and the prints show.
#[test]
fn a_three_outlet_class_runs_the_arm_of_each_outlet_in_the_order_the_external_sends() {
    {
        let class = "pfxpeak";
        let q = queue(&pt(
            &rig_of(class, class, "7", InletIdx::new(0)),
            CompatMode::Libpd,
        ))
        .expect("lowers");
        assert_eq!(ext_calls_of(&q), vec![(1, vec![0, 1, 2])], "{}", class);
        let (calls, out) = calls_and_prints(&q, |_, _| {
            vec![(2, vec![0.0]), (1, vec![1.0]), (0, vec![7.0])]
        });
        assert_eq!(calls, vec![(0, 1, vec![7.0])], "{}", class);
        assert_eq!(out, vec!["@0 o2: 0", "@0 o1: 1", "@0 o0: 7"], "{}", class);
        // only the outlets that are connected have an arm
        let body = format!(
            "{}#X obj 0 0 print late;\n#X connect 2 1 {} 0;\n",
            chain_of(class, "7"),
            4
        );
        let q = queue(&pt(&body, CompatMode::Libpd)).expect("lowers");
        assert_eq!(ext_calls_of(&q), vec![(1, vec![0, 1])], "{}", class);
    }
}

/// The right inlet of `pfxpeak` is `inlet_new(.., &s_float, gensym("ft1"))`: a float into it calls `ft1` (the first
/// table entry, method 5) and so does the message `[ft1 4(` into the main inlet. A bang into it is `inlet_wrong` and
/// changes nothing.
#[test]
fn a_float_into_a_forwarding_right_inlet_calls_ft1() {
    {
        let class = "pfxpeak";
        for (msg, inlet) in [("4", 1), ("ft1 4", 0)] {
            let q = queue(&pt(
                &rig_of(class, class, msg, InletIdx::new(inlet)),
                CompatMode::Libpd,
            ))
            .expect("lowers");
            assert_eq!(
                ext_calls_of(&q),
                vec![(5, vec![0, 1, 2])],
                "{} {}",
                class,
                msg
            );
            let (calls, _) = calls_and_prints(&q, |_, _| Vec::new());
            assert_eq!(calls, vec![(0, 5, vec![4.0])], "{} {}", class, msg);
        }
        let q = queue(&pt(
            &rig_of(class, class, "bang", InletIdx::new(1)),
            CompatMode::Libpd,
        ))
        .expect("lowers");
        assert_eq!(ext_calls_of(&q), vec![], "{}", class);
        let e = refusal(&pt(
            &rig_of(class, class, "symbol x", InletIdx::new(1)),
            CompatMode::Libpd,
        ));
        assert!(
            e.contains(&format!("`{}`", class)) && e.contains(PD_EXT_MSG_REFUSAL),
            "{}",
            e
        );
    }
}

/// `pfxaccum`: `ft1` (method 5) adds and `ft2` (6) multiplies, from the inlets made with `inlet_new` and from the messages
/// of the same name; `set` (7) stores; none of the three sends, so the statement still has the arm of the one outlet but
/// the scripted external sends nothing. A list of two floats has no list method and the class has three inlets, so it
/// is refused by name (Pd would write the second float into the right inlet).
#[test]
fn pfxaccum_calls_ft1_ft2_and_set_and_refuses_a_list_of_two_floats() {
    let call_of = |msg: &str, inlet: InletIdx| {
        let q = queue(&pt(
            &rig_of("pfxaccum 1", "pfxaccum", msg, inlet),
            CompatMode::Pdlang,
        ))
        .expect("lowers");
        calls_and_prints(&q, |_, _| Vec::new()).0
    };
    assert_eq!(call_of("4", InletIdx::new(1)), vec![(0, 5, vec![4.0])]);
    assert_eq!(call_of("2", InletIdx::new(2)), vec![(0, 6, vec![2.0])]);
    assert_eq!(call_of("ft1 4", InletIdx::new(0)), vec![(0, 5, vec![4.0])]);
    assert_eq!(call_of("ft2 2", InletIdx::new(0)), vec![(0, 6, vec![2.0])]);
    assert_eq!(call_of("set 5", InletIdx::new(0)), vec![(0, 7, vec![5.0])]);
    let e = refusal(&pt(
        &rig_of("pfxaccum 1", "pfxaccum", "1 2", InletIdx::new(0)),
        CompatMode::Libpd,
    ));
    assert!(
        e.contains("`pfxaccum`") && e.contains(PD_EXT_MSG_REFUSAL),
        "{}",
        e
    );
    {
        let class = "pfxpeak";
        let e = refusal(&pt(
            &rig_of(class, class, "1 2", InletIdx::new(0)),
            CompatMode::Libpd,
        ));
        assert!(
            e.contains(&format!("`{}`", class)) && e.contains(PD_EXT_MSG_REFUSAL),
            "{}",
            e
        );
    }
    // `list 3` is a list of one float, which goes to the float method (`resolve_ext_msg`'s rule for a class with no list method)
    let r = resolve_ext_msg(
        ext_class("pfxaccum").expect("described"),
        &[],
        &[QAtom::Sym("list".to_string()), QAtom::F(QV::K(3.0))],
    )
    .map(|r| r.map(|(m, a)| (m, a.len())));
    assert_eq!(r, Ok(Some((1, 1))));
}

/// `pfxmean` sends out of outlet 1 and then out of outlet 0 on every call that sends (as cyclone's `mean` sends the
/// count, then the mean); it has a `list` method (slot 3, all atoms, also for three floats and for none) and `clear`
/// (the first table entry, method 5) that sends nothing.
#[test]
fn a_list_method_takes_all_its_atoms_and_clear_and_outlet_1_runs_before_outlet_0() {
    let q = queue(&pt(
        &rig_of("pfxmean", "pfxmean", "1 2 6", InletIdx::new(0)),
        CompatMode::Libpd,
    ))
    .expect("lowers");
    assert_eq!(ext_calls_of(&q), vec![(3, vec![0, 1])]);
    let (calls, out) = calls_and_prints(&q, |_, _| vec![(1, vec![3.0]), (0, vec![3.0])]);
    assert_eq!(calls, vec![(0, 3, vec![1.0, 2.0, 6.0])]);
    assert_eq!(out, vec!["@0 o1: 3", "@0 o0: 3"]);
    for (msg, call) in [
        ("list", (0, 3, vec![])),
        ("list 4", (0, 3, vec![4.0])),
        ("clear", (0, 5, vec![])),
    ] {
        let q = queue(&pt(
            &rig_of("pfxmean", "pfxmean", msg, InletIdx::new(0)),
            CompatMode::Pdlang,
        ))
        .expect("lowers");
        let (calls, _) = calls_and_prints(&q, |_, _| Vec::new());
        assert_eq!(calls, vec![call], "{}", msg);
    }
    // a symbol is refused by name
    let e = refusal(&pt(
        &rig_of("pfxmean", "pfxmean", "symbol x", InletIdx::new(0)),
        CompatMode::Libpd,
    ));
    assert!(
        e.contains("`pfxmean`") && e.contains(PD_EXT_MSG_REFUSAL),
        "{}",
        e
    );
}

/// `n` boxes of each class of `classes` (cycled), unconnected: the lowering still gives every one an instance.
fn boxes_of(classes: &[&str], n: usize) -> Patch {
    let body: String = (0..n)
        .map(|k| format!("#X obj 0 0 {};\n", classes[k % classes.len()]))
        .collect();
    pt(&body, CompatMode::Libpd)
}

#[test]
fn the_runtime_holds_128_instances_and_a_129th_box_is_refused_with_the_count() {
    assert_eq!(
        ext_boxes(&boxes_of(&["pfxacos"], 128))
            .expect("128 build")
            .len(),
        128
    );
    let e = ext_boxes(&boxes_of(&["pfxacos"], 129)).expect_err("129 are refused");
    assert!(
        e.text().contains("129 C external instances") && e.text().contains("holds 128 per patch"),
        "{}",
        e
    );
}

#[test]
fn the_runtime_holds_32_classes_and_a_33rd_class_is_refused_with_the_count() {
    let names = many_classes(33);
    let all: Vec<&str> = names.iter().map(String::as_str).collect();
    assert_eq!(
        ext_boxes(&boxes_of(&all[..32], 32))
            .expect("32 build")
            .len(),
        32
    );
    let e = ext_boxes(&boxes_of(&all[..33], 33)).expect_err("33 are refused");
    assert!(
        e.text().contains("33 C external classes") && e.text().contains("holds 32 per patch"),
        "{}",
        e
    );
}

/// `pfxcres~` makes three inlets with `signalinlet_new` beside its own: 85 boxes use 255 of the 256 entries, 86 use
/// 258.
#[test]
fn the_runtime_holds_256_inlets_and_the_box_past_them_is_refused_with_the_count() {
    assert_eq!(ext_class("pfxcres~").expect("described").inlets.len(), 4);
    assert_eq!(
        ext_boxes(&boxes_of(&["pfxcres~"], 85))
            .expect("255 build")
            .len(),
        85
    );
    let e = ext_boxes(&boxes_of(&["pfxcres~"], 86)).expect_err("258 are refused");
    assert!(
        e.text().contains("258 C external inlets") && e.text().contains("holds 256 per patch"),
        "{}",
        e
    );
}

/// `pfxcsvf~` has four outlets: 64 boxes use all 256 entries, 65 use 260. `pfxpeak` has three: 85 boxes use 255, 86
/// use 258. Two outlets (`pfxzerox~`) fill the table with 128 boxes, which the instance cap allows.
#[test]
fn the_runtime_outlet_table_holds_256_and_the_box_past_it_is_refused_with_the_count() {
    assert_eq!(ext_class("pfxcsvf~").expect("described").outlets.len(), 4);
    assert_eq!(
        ext_boxes(&boxes_of(&["pfxcsvf~"], 64))
            .expect("256 build")
            .len(),
        64
    );
    let e = ext_boxes(&boxes_of(&["pfxcsvf~"], 65)).expect_err("260 are refused");
    assert!(
        e.text().contains("260 C external outlets") && e.text().contains("holds 256 per patch"),
        "{}",
        e
    );
    assert_eq!(
        ext_boxes(&boxes_of(&["pfxpeak"], 85))
            .expect("255 build")
            .len(),
        85
    );
    let e = ext_boxes(&boxes_of(&["pfxpeak"], 86)).expect_err("258 are refused");
    assert!(
        e.text().contains("258 C external outlets") && e.text().contains("holds 256 per patch"),
        "{}",
        e
    );
    assert_eq!(
        ext_boxes(&boxes_of(&["pfxzerox~"], 128))
            .expect("256 build")
            .len(),
        128
    );
    let e = ext_boxes(&boxes_of(&["pfxzerox~"], 129)).expect_err("129 are refused");
    assert!(e.text().contains("129 C external instances"), "{}", e);
}

/// Classes that take their right inlets as writes: two floats out of two outlets.
const THREE: [&str; 2] = ["pfxcpol", "pfxsplit"];

/// A float into the main inlet of each is a call of the float method with an arm for each connected outlet; a bang is a
/// call of the bang method of `pfxcpol`, and dropped by `pfxsplit`, which has no bang method (Pd posts an error). The
/// scripted external sends out of outlet 1 and then outlet 0, as cyclone's `poltocar` does, and the arms run in that
/// order.
#[test]
fn two_outlet_write_inlet_classes_lower_and_run_outlet_1_before_outlet_0() {
    for class in THREE {
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let obj = if class == "pfxsplit" {
                "pfxsplit 2 5"
            } else {
                class
            };
            let q = queue(&pt(&rig_of(obj, class, "3.5", InletIdx::new(0)), mode)).expect("lowers");
            assert_eq!(q.exts.len(), 1, "{}", class);
            assert_eq!(
                (q.exts[0].class.as_str(), q.exts[0].setup.clone()),
                (class, format!("{}_setup", class))
            );
            assert_eq!(ext_calls_of(&q), vec![(1, vec![0, 1])], "{}", class);
            let (calls, out) =
                calls_and_prints(&q, |_, a| vec![(1, vec![a[0] + 1.0]), (0, vec![a[0]])]);
            assert_eq!(calls, vec![(0, 1, vec![3.5])], "{}", class);
            assert_eq!(out, vec!["@0 o1: 4.5", "@0 o0: 3.5"], "{}", class);
            let q =
                queue(&pt(&rig_of(obj, class, "bang", InletIdx::new(0)), mode)).expect("lowers");
            let want = if class == "pfxsplit" {
                vec![]
            } else {
                vec![(0, vec![0, 1])]
            };
            assert_eq!(ext_calls_of(&q), want, "{}", class);
        }
    }
    // the creation arguments of `pfxsplit` are floats, `pfxcpol` takes none (Pd drops what is past them)
    for (obj, n) in [
        ("pfxsplit", 0),
        ("pfxsplit 3", 1),
        ("pfxsplit 5 2", 2),
        ("pfxsplit 1 2 3", 3),
    ] {
        let q = queue(&pt(
            &rig_of(obj, "pfxsplit", "1", InletIdx::new(0)),
            CompatMode::Libpd,
        ))
        .expect("lowers");
        assert_eq!(q.exts[0].creation.len(), n, "{}", obj);
    }
}

/// hvcc mode has no C externals: each write-inlet class is refused with the class named, as the others are.
#[test]
fn each_write_inlet_control_class_is_refused_by_name_in_hvcc_mode() {
    for class in THREE {
        let p = pt(&chain_of(class, "1.5"), CompatMode::Hvcc);
        assert_eq!(
            check_lowered_classes_env(&p, false, false).map_err(Diag::into_text),
            Err(format!(
                "control: `{c}` (node 2): class `{c}` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don't know how to parse object \"{c}\")",
                c = class
            ))
        );
        // a message into a right inlet is no exception: hvcc mode refuses the box
        let p = pt(
            &rig_of(class, class, "1.5", InletIdx::new(1)),
            CompatMode::Hvcc,
        );
        assert!(
            check_lowered_classes_env(&p, false, false).is_err(),
            "{}",
            class
        );
    }
}

/// A class with a `list` method of up to 256 floats and two outlets (cyclone's `maximum` sends the index, then the
/// value).
const LISTS: [&str; 1] = ["pfxmaximum"];

/// The floats of the first [`QStmt::ExtCall`] in the first target's body, as constants.
fn first_call_args(q: &QueuePlan) -> Vec<f32> {
    q.targets[0]
        .body
        .iter()
        .find_map(|s| match s {
            QStmt::ExtCall { args, .. } => Some(
                args.iter()
                    .map(|a| match a {
                        QV::K(x) => *x,
                        other => panic!("not a constant: {:?}", other),
                    })
                    .collect(),
            ),
            _ => None,
        })
        .expect("a call")
}

/// `n` floats `1 2 3 ...` as the text of a message.
fn floats_text(n: usize) -> String {
    (1..=n).map(|k| k.to_string()).collect::<Vec<_>>().join(" ")
}

/// A float into `pfxmaximum` is a call of the float method and a bang one of the bang method, each with an arm for both
/// outlets; a list of floats, one float or none, is one call of the `list` method (slot 3) with every float, and a
/// `list` message of one float is the list method too (Pd's `float` method of the class is for a float message only).
#[test]
fn a_list_method_class_lowers_a_float_a_bang_and_a_list_to_their_own_methods() {
    for class in LISTS {
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            for obj in [
                class.to_string(),
                format!("{} 3", class),
                format!("{} -2", class),
            ] {
                for (msg, method, args) in [
                    ("1.5", 1, vec![1.5]),
                    ("bang", 0, vec![]),
                    ("list 4 7 5", 3, vec![4.0, 7.0, 5.0]),
                    ("4 7 5", 3, vec![4.0, 7.0, 5.0]),
                    ("list 4", 3, vec![4.0]),
                    ("list", 3, vec![]),
                ] {
                    let q = queue(&pt(&rig_of(&obj, class, msg, InletIdx::new(0)), mode))
                        .unwrap_or_else(|e| panic!("`{}` {}: {}", obj, msg, e));
                    assert_eq!(
                        ext_calls_of(&q),
                        vec![(method, vec![0, 1])],
                        "{} {}",
                        obj,
                        msg
                    );
                    assert_eq!(first_call_args(&q), args, "{} {}", obj, msg);
                    assert_eq!(q.exts[0].creation.len(), obj.split(' ').count() - 1);
                }
            }
        }
    }
}

/// The externals runtime's call buffer holds 256 floats: a list of 256 into `pfxmaximum` is one call with 256 arguments (the
/// last float stays the last), and 257 is refused at build time naming the class and the cap. The constant is the C one.
#[test]
fn a_list_of_256_floats_is_a_call_with_256_args_and_257_is_refused_naming_the_class() {
    let c = include_str!("../../../../externals/extrt/extrt.c");
    assert!(
        c.contains(&format!(
            "#define PDLANG_EXT_CALL_MAX {}\n",
            EXT_CALL_MAX_FLOATS
        )),
        "the runtime's PDLANG_EXT_CALL_MAX is not {}",
        EXT_CALL_MAX_FLOATS
    );
    assert_eq!(EXT_CALL_MAX_FLOATS, 256);
    assert!(PD_EXT_LIST_REFUSAL.contains(&EXT_CALL_MAX_FLOATS.to_string()));
    for class in LISTS {
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            for n in [64, 65, 128, 255, 256] {
                let q = queue(&pt(&chain_of(class, &floats_text(n)), mode)).expect("lowers");
                let args = first_call_args(&q);
                assert_eq!(
                    (ext_calls_of(&q)[0].0, args.len()),
                    (3, n),
                    "{} {}",
                    class,
                    n
                );
                assert_eq!(args[n - 1], n as f32, "{} {}", class, n);
            }
            for n in [257, 300, 1000] {
                for msg in [floats_text(n), format!("list {}", floats_text(n))] {
                    let e = refusal(&pt(&chain_of(class, &msg), mode));
                    assert!(
                        e.contains(&format!("`{}`", class)) && e.contains(PD_EXT_LIST_REFUSAL),
                        "{} {}: {}",
                        class,
                        n,
                        e
                    );
                }
            }
        }
    }
}

/// The cap is on the floats a call carries, not on the message: a list of 300 floats into a class that takes the first
/// atom (`pfxacos`, Pd's `obj_list`) is a call of one float, and a method of the table takes the whole list as
/// arguments.
#[test]
fn the_cap_counts_the_floats_of_the_call_not_those_of_the_message() {
    let q = queue(&pt(
        &chain_of("pfxacos", &floats_text(300)),
        CompatMode::Libpd,
    ))
    .expect("lowers");
    assert_eq!(first_call_args(&q), vec![1.0]);
    assert!(refusal(&pt(
        &rig_of("pfxmean", "pfxmean", &floats_text(257), InletIdx::new(0)),
        CompatMode::Libpd
    ))
    .contains(PD_EXT_LIST_REFUSAL));
}

/// The right inlet of `pfxmaximum` is a write of the test value, and the list into the main inlet is run after it: the
/// calls come in the order they are sent, the write first, whatever the main inlet's list holds.
#[test]
fn a_list_method_class_takes_a_write_first_and_runs_outlet_1_before_outlet_0() {
    for class in LISTS {
        let body = "#X obj 0 0 loadbang;\n#X msg 0 0 2;\n#X msg 0 0 list 7 3 9;\n#X obj 0 0 CLASS 1;\n\
                    #X obj 0 0 print o0;\n#X obj 0 0 print o1;\n\
                    #X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 1 0 3 1;\n#X connect 2 0 3 0;\n\
                    #X connect 3 0 4 0;\n#X connect 3 1 5 0;\n"
            .replace("CLASS", class);
        let q = queue(&pt(&body, CompatMode::Pdlang)).expect("lowers");
        let (calls, out) = calls_and_prints(&q, |m, a| {
            if m == 3 {
                vec![(1, vec![a.len() as f32]), (0, vec![a[0]])]
            } else {
                Vec::new()
            }
        });
        assert_eq!(
            calls,
            vec![
                (0, EXT_INLET_METHOD + 1, vec![2.0]),
                (0, 3, vec![7.0, 3.0, 9.0])
            ],
            "{}",
            class
        );
        assert_eq!(out, vec!["@0 o1: 3", "@0 o0: 7"], "{}", class);
    }
}

/// hvcc mode has no C externals: `pfxmaximum` is refused with the class named, a list or a write included.
#[test]
fn a_list_method_class_is_refused_by_name_in_hvcc_mode() {
    for class in LISTS {
        for p in [
            pt(&chain_of(class, "1.5"), CompatMode::Hvcc),
            pt(&chain_of(class, "1 2 3"), CompatMode::Hvcc),
            pt(
                &rig_of(class, class, "1.5", InletIdx::new(1)),
                CompatMode::Hvcc,
            ),
        ] {
            let e = check_lowered_classes_env(&p, false, false).expect_err("refused");
            assert!(
                e.text().contains(&format!("`{}`", class))
                    && e.text().contains("is not lowered by pdlang"),
                "{}",
                e
            );
        }
    }
}

/// The arms of the first [`QStmt::ExtCall`] in the first target's body as (outlet, floats, first local).
fn arms_of_first_call(q: &QueuePlan) -> Vec<(usize, u32, u32)> {
    q.targets[0]
        .body
        .iter()
        .find_map(|s| match s {
            QStmt::ExtCall { arms, .. } => Some(
                arms.iter()
                    .map(|a| (a.outlet.index(), a.nfloats, a.param))
                    .collect(),
            ),
            _ => None,
        })
        .expect("a call")
}

/// `[loadbang] -> [msg] -> [pfxline 10 20] -> [unpack f f]` with a `[print]` on each outlet of the unpack.
fn pfxline_unpack(msg: &str) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X obj 0 0 pfxline 10 20;\n#X obj 0 0 unpack f f;\n\
         #X obj 0 0 print o0;\n#X obj 0 0 print o1;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 3 1 5 0;\n",
        msg
    )
}

/// The one outlet of `pfxline` is `c:list2`: a connected outlet becomes an arm of two floats bound to two consecutive
/// locals, and the downstream receives the whole list, as one message to a `[print]` and as two floats out of an
/// `[unpack f f]` (right to left). An outlet with nothing connected has no arm.
#[test]
fn pfxline_list_outlet_is_an_arm_of_two_floats_and_the_downstream_receives_both() {
    let list_of_two: fn(u32, &[f32]) -> Sent = |_, a| vec![(0, vec![a[0] * 2.0, 9.0])];
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let c = ext_class("pfxline").expect("described");
        assert_eq!(c.outlets[0].list_len(), Some(2));
        let q = queue(&pt(&chain_of("pfxline 10 20", "5"), mode)).expect("lowers");
        assert_eq!(q.exts[0].class, "pfxline");
        let arms = arms_of_first_call(&q);
        assert_eq!(arms.len(), 1, "{:?}", mode);
        assert_eq!((arms[0].0, arms[0].1), (0, 2), "{:?}", mode);
        // the print receives the list, whole
        let (calls, out) = calls_and_prints(&q, list_of_two);
        assert_eq!(calls, vec![(0, 1, vec![5.0])], "{:?}", mode);
        assert_eq!(out, vec!["@0 out: 10 9"], "{:?}", mode);
        // the two locals are the two atoms: `unpack` sends the second, then the first
        let q = queue(&pt(&pfxline_unpack("5"), mode)).expect("lowers");
        assert_eq!(arms_of_first_call(&q).len(), 1);
        let (_, out) = calls_and_prints(&q, list_of_two);
        assert_eq!(out, vec!["@0 o1: 9", "@0 o0: 10"], "{:?}", mode);
        // the next arm of a patch starts past the two locals: two boxes in a row use four
        let two = "#X obj 0 0 loadbang;\n#X msg 0 0 5;\n#X obj 0 0 pfxline 10 20;\n#X obj 0 0 pfxline 10 20;\n\
                   #X obj 0 0 print a;\n#X obj 0 0 print b;\n\
                   #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 3 0;\n#X connect 2 0 4 0;\n#X connect 3 0 5 0;\n";
        let q = queue(&pt(two, mode)).expect("lowers");
        let (calls, mut out) = calls_and_prints(&q, |_, a| vec![(0, vec![a[0], a[0] + 1.0])]);
        assert_eq!(calls.len(), 2);
        out.sort();
        assert_eq!(out, vec!["@0 a: 5 6", "@0 b: 5 6"], "{:?}", mode);
    }
    // nothing connected to the outlet: the call has no arm
    let p = pt(
        "#X obj 0 0 loadbang;\n#X msg 0 0 5;\n#X obj 0 0 pfxline 10 20;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        CompatMode::Libpd,
    );
    let q = queue(&p).expect("lowers");
    assert_eq!(arms_of_first_call(&q), vec![]);
}

/// A list of two or more floats into the main inlet of `pfxline` is refused (Pd's `obj_list` would send the rest to the
/// right inlet, which is not lowered), a list of one float is a call of the float method (slot 1), a `list` message of
/// one float too, and a float or a bang resolve as for every class with a float method and no list method.
#[test]
fn a_list_of_two_floats_into_pfxline_is_refused_and_a_list_of_one_is_a_float_call() {
    let c = ext_class("pfxline").expect("described");
    let f = |x: f32| QAtom::F(QV::K(x));
    let s = |t: &str| QAtom::Sym(t.to_string());
    let m = |msg: &[QAtom]| resolve_ext_msg(c, &[], msg).map(|r| r.map(|(m, a)| (m, a.len())));
    assert_eq!(m(&[f(1.0), f(2.0)]), Err(PD_EXT_MSG_REFUSAL));
    assert_eq!(m(&[s("list"), f(1.0), f(2.0)]), Err(PD_EXT_MSG_REFUSAL));
    assert_eq!(m(&[s("list"), f(1.0)]), Ok(Some((1, 1))));
    assert_eq!(m(&[f(1.0)]), Ok(Some((1, 1))));
    // a bang has no method (Pd posts `no method for 'bang'` and changes nothing; pdlang posts nothing)
    assert_eq!(m(&[QAtom::Bang]), Ok(None));
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let e = refusal(&pt(&chain_of("pfxline 10 20", "1 2"), mode));
        assert!(
            e.contains("`pfxline`") && e.contains(PD_EXT_MSG_REFUSAL),
            "{}",
            e
        );
        let q = queue(&pt(&chain_of("pfxline 10 20", "list 3"), mode)).expect("lowers");
        let (calls, _) = calls_and_prints(&q, |_, _| Vec::new());
        assert_eq!(calls, vec![(0, 1, vec![3.0])], "{:?}", mode);
    }
}

/// The right inlet of `pfxline` is a `floatinlet_new` one: a float is a write (no method, nothing sent), then the next
/// float into the main inlet sends the list with the delay written.
#[test]
fn a_float_into_the_right_inlet_of_pfxline_is_a_write_and_the_list_carries_it() {
    let body = "#X obj 0 0 loadbang;\n#X msg 0 0 7;\n#X msg 0 0 5;\n#X obj 0 0 pfxline 10 20;\n#X obj 0 0 print out;\n\
                #X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 1 0 3 1;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n";
    let q = queue(&pt(body, CompatMode::Pdlang)).expect("lowers");
    // a scripted external that keeps the written delay as the real one does
    let (calls, out) = calls_and_prints(&q, |m, a| {
        if m == 1 {
            vec![(0, vec![a[0], 7.0])]
        } else {
            Vec::new()
        }
    });
    assert_eq!(
        calls,
        vec![(0, EXT_INLET_METHOD + 1, vec![7.0]), (0, 1, vec![5.0])]
    );
    assert_eq!(out, vec!["@0 out: 5 7"]);
}

/// hvcc mode has no C externals: `pfxline` is refused with the class named, its right inlet included.
#[test]
fn pfxline_is_refused_by_name_in_hvcc_mode() {
    for p in [
        pt(&chain_of("pfxline", "1.5"), CompatMode::Hvcc),
        pt(&chain_of("pfxline 10 20 1.5 5", "1.5"), CompatMode::Hvcc),
        pt(
            &rig_of("pfxline", "pfxline", "1.5", InletIdx::new(1)),
            CompatMode::Hvcc,
        ),
    ] {
        let e = check_lowered_classes_env(&p, false, false).expect_err("refused");
        assert!(
            e.text().contains("`pfxline`") && e.text().contains("is not lowered by pdlang"),
            "{}",
            e
        );
    }
}

/// What a scripted `pfxscale` answers: the pfxscaled copy of the floats it got, as one atom per float (a bang, which has none,
/// answers one).
fn pfxscale_answer(_: u32, a: &[f32]) -> Sent {
    vec![(0, vec![a.first().copied().unwrap_or(0.0) * 10.0])]
}

/// A float into `pfxscale` reaches its `list` method (slot 3) with one float, as Pd's `pd_defaultfloat` does for a class
/// with no float method; a bang is its bang method (slot 0), a `list` message of one float or of none the list method
/// (an empty list is `pfxscale_bang`). Its one outlet is an arm of one float, whatever `outlet_float` or `outlet_list` sent,
/// and the downstream receives a float.
#[test]
fn pfxscale_calls_its_list_method_for_a_float_and_a_list_of_one_and_its_bang_method_for_a_bang() {
    let c = ext_class("pfxscale").expect("described");
    let f = |x: f32| QAtom::F(QV::K(x));
    let s = |t: &str| QAtom::Sym(t.to_string());
    let m = |msg: &[QAtom]| resolve_ext_msg(c, &[], msg).map(|r| r.map(|(m, a)| (m, a.len())));
    assert_eq!(m(&[f(1.0)]), Ok(Some((3, 1))));
    assert_eq!(m(&[s("float"), f(1.0)]), Ok(Some((3, 1))));
    assert_eq!(m(&[s("list"), f(1.0)]), Ok(Some((3, 1))));
    assert_eq!(m(&[s("list")]), Ok(Some((3, 0))));
    assert_eq!(m(&[QAtom::Bang]), Ok(Some((0, 0))));
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        for (msg, want) in [
            ("5", (0, 3, vec![5.0])),
            ("list 5", (0, 3, vec![5.0])),
            ("list", (0, 3, vec![])),
            ("bang", (0, 0, vec![])),
        ] {
            let q = queue(&pt(&chain_of("pfxscale 0 10 0 100", msg), mode)).expect("lowers");
            assert_eq!(q.exts[0].class, "pfxscale");
            // the constructor's 32 bytes and the 16 a message needs for the buffer a resize allocates before it frees
            assert_eq!(
                super::box_heaps(&q.exts, Some(&q), 96000).unwrap(),
                vec![48]
            );
            let arms = arms_of_first_call(&q);
            assert_eq!(arms.len(), 1, "{:?} {}", mode, msg);
            assert_eq!((arms[0].0, arms[0].1), (0, 1), "{:?} {}", mode, msg);
            let (calls, out) = calls_and_prints(&q, pfxscale_answer);
            assert_eq!(calls, vec![want.clone()], "{:?} {}", mode, msg);
            assert_eq!(
                out,
                vec![format!(
                    "@0 out: {}",
                    want.2.first().copied().unwrap_or(0.0) * 10.0
                )],
                "{:?} {}",
                mode,
                msg
            );
        }
        // up to five creation floats lower, and the first five of more
        for obj in [
            "pfxscale",
            "pfxscale 0 127",
            "pfxscale 0 10 0 100 2",
            "pfxscale 1 2 3 4 5 6",
        ] {
            queue(&pt(&chain_of(obj, "1"), mode)).unwrap_or_else(|e| panic!("`{}`: {}", obj, e));
        }
    }
}

/// The five float inlets of `pfxscale` (inlets 1 to 5) are writes into the object, as `pfxline`'s right inlet is: no
/// method runs and nothing is sent, and the next float into the main inlet reads what was written.
#[test]
fn the_five_right_inlets_of_pfxscale_are_writes() {
    for inlet in 1..=5usize {
        let body = format!(
            "#X obj 0 0 loadbang;\n#X msg 0 0 7;\n#X msg 0 0 5;\n#X obj 0 0 pfxscale;\n#X obj 0 0 print out;\n\
             #X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 1 0 3 {};\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
            inlet
        );
        let q = queue(&pt(&body, CompatMode::Pdlang)).expect("lowers");
        let (calls, out) = calls_and_prints(&q, pfxscale_answer);
        assert_eq!(
            calls,
            vec![
                (0, EXT_INLET_METHOD + inlet as u32, vec![7.0]),
                (0, 3, vec![5.0])
            ],
            "{}",
            inlet
        );
        assert_eq!(out, vec!["@0 out: 50"], "{}", inlet);
    }
    // inlet 6 does not exist
    let e = refusal(&pt(
        "#X obj 0 0 loadbang;\n#X obj 0 0 pfxscale;\n#X connect 0 0 1 6;\n",
        CompatMode::Pdlang,
    ));
    assert!(
        e.contains("a message into inlet 6 of `pfxscale`, past the 6 inlet(s) of the C external"),
        "{}",
        e
    );
}

/// What `pfxscale` sends for a list of more than one float is a list as long, which the descriptor's `c:list1` does not
/// state: a list of two or more floats (a message box, a `list` message, a `pack`) is refused at build time naming the
/// class, in both pd modes.
#[test]
fn a_list_of_two_or_more_floats_into_pfxscale_is_refused_by_name() {
    let c = ext_class("pfxscale").expect("described");
    let f = |x: f32| QAtom::F(QV::K(x));
    let s = |t: &str| QAtom::Sym(t.to_string());
    for msg in [
        vec![f(1.0), f(2.0)],
        vec![s("list"), f(1.0), f(2.0)],
        vec![f(1.0), f(2.0), f(3.0)],
    ] {
        let e = resolve_ext_msg(c, &[], &msg).expect_err("refused");
        assert!(e.contains("two or more floats"), "{}", e);
    }
    let pack = "#X obj 0 0 loadbang;\n#X msg 0 0 3;\n#X obj 0 0 pack f f;\n#X obj 0 0 pfxscale 0 10 0 100;\n\
                #X obj 0 0 print out;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                #X connect 3 0 4 0;\n";
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        for msg in ["1 2", "list 1 2", "1 2 3 4 5", "list 1 2 3"] {
            let e = refusal(&pt(&chain_of("pfxscale 0 10 0 100", msg), mode));
            assert!(
                e.contains("`pfxscale`") && e.contains("two or more floats"),
                "{:?} {}: {}",
                mode,
                msg,
                e
            );
        }
        let e = refusal(&pt(pack, mode));
        assert!(
            e.contains("`pfxscale`") && e.contains("two or more floats"),
            "{:?} pack: {}",
            mode,
            e
        );
    }
}

/// A symbol and any other message into `pfxscale` that is not a float or one of its methods are refused at build time
/// naming the class, while a symbol creation argument (`@classic`) lowers: the box's creation atoms reach the queue as
/// written.
#[test]
fn a_symbol_message_into_pfxscale_is_refused_by_name_and_a_symbol_creation_argument_lowers() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        // (`float x` never reaches the box: its message box's responder drops it with Pd's bad-arguments post.)
        for msg in ["symbol x", "list a b"] {
            let e = refusal(&pt(&chain_of("pfxscale", msg), mode));
            assert!(
                e.contains("`pfxscale`") && e.contains(PD_EXT_MSG_REFUSAL),
                "{:?} {}: {}",
                mode,
                msg,
                e
            );
        }
        for obj in [
            "pfxscale @classic 1",
            "pfxscale 0 1 0 1 @classic 1",
            "pfxscale foo",
        ] {
            let q = queue(&pt(&chain_of(obj, "1"), mode))
                .unwrap_or_else(|e| panic!("{:?} {}: {}", mode, obj, e));
            assert_eq!(
                q.exts[0].creation,
                pt(&chain_of(obj, "1"), mode).nodes[2].args
            );
        }
    }
}

/// hvcc mode has no C externals: `pfxscale` is refused with the class named, its right inlets and a list included.
#[test]
fn pfxscale_is_refused_by_name_in_hvcc_mode() {
    for p in [
        pt(&chain_of("pfxscale", "1.5"), CompatMode::Hvcc),
        pt(&chain_of("pfxscale 0 10 0 100", "1 2 3"), CompatMode::Hvcc),
        pt(
            &rig_of("pfxscale 0 1", "pfxscale", "1.5", InletIdx::new(3)),
            CompatMode::Hvcc,
        ),
    ] {
        let e = check_lowered_classes_env(&p, false, false).expect_err("refused");
        assert!(
            e.text().contains("`pfxscale`") && e.text().contains("is not lowered by pdlang"),
            "{}",
            e
        );
    }
}

/// The queue reads no class name: a method a descriptor lists is a call whatever the class is called. `classic` of
/// a class named `scale` (parsed from the fixture's text, never registered) and of the loaded `pfxscale` resolve to
/// the same method with its float, and with no argument to the same method with none (`A_DEFFLOAT`: the runtime gives
/// the default).
#[test]
fn a_described_method_is_a_call_whatever_the_class_is_named() {
    load_fixtures();
    let text = std::fs::read_to_string(format!("{}/pfxscale.desc", FIXTURES)).expect("pfxscale");
    let named_scale = super::super::ext::parse_descriptor(
        &text.replace("class              pfxscale", "class              scale"),
    )
    .expect("validates");
    let loaded = ext_class("pfxscale").expect("described");
    for msg in [
        vec![QAtom::Sym("classic".to_string()), QAtom::F(QV::K(1.0))],
        vec![QAtom::Sym("classic".to_string())],
    ] {
        let r = |c: &ExtClass| resolve_ext_msg(c, &[], &msg).map(|r| r.map(|(m, a)| (m, a.len())));
        let named = r(&named_scale);
        assert!(
            matches!(named, Ok(Some((_, n))) if n == msg.len() - 1),
            "{:?}",
            named
        );
        assert_eq!(named, r(loaded));
    }
}

/// A `c:bang` outlet (`pfxcbang`'s left one, ELSE's `chance` / `tempo` shape) sends a bang downstream: its arm binds no
/// local and the print gets a bang, whichever method ran; a connected `c:anything` outlet beside it is still refused.
#[test]
fn a_bang_outlet_sends_a_bang_downstream() {
    fn bang_out(_method: u32, _args: &[f32]) -> Sent {
        vec![(0, vec![])]
    }
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        for (msg, call) in [("1.5", (0, 1, vec![1.5])), ("bang", (0, 0, vec![]))] {
            let q = queue(&pt(&chain_of("pfxcbang", msg), mode))
                .unwrap_or_else(|e| panic!("{:?} {}: does not lower: {}", mode, msg, e));
            let mut h = Script {
                calls: Vec::new(),
                answer: bang_out,
            };
            let out = run(&q, &mut h, 64);
            assert_eq!(h.calls, vec![call], "{:?} {}", mode, msg);
            assert_eq!(out, vec!["@0 out: bang".to_string()], "{:?} {}", mode, msg);
        }
        // each bang outlet into a counter `[f]x[+ 1]`: the arms' bodies define locals of their own
        let counters = "#X obj 0 0 loadbang;\n#X obj 0 0 pfxcbang;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n\
                        #X obj 0 0 print c0;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 print c1;\n\
                        #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n\
                        #X connect 2 0 4 0;\n#X connect 1 1 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 5 1;\n\
                        #X connect 5 0 7 0;\n";
        fn both_out(_method: u32, _args: &[f32]) -> Sent {
            vec![(0, vec![]), (1, vec![]), (0, vec![])]
        }
        let q = queue(&pt(counters, mode))
            .unwrap_or_else(|e| panic!("{:?} counters: does not lower: {}", mode, e));
        let mut h = Script {
            calls: Vec::new(),
            answer: both_out,
        };
        assert_eq!(
            run(&q, &mut h, 64),
            ["@0 c0: 0", "@0 c1: 0", "@0 c0: 1"].map(String::from),
            "{:?}",
            mode
        );
        let other = "#X obj 0 0 loadbang;\n#X obj 0 0 pfxcbang;\n#X obj 0 0 print out;\n\
                     #X connect 0 0 1 0;\n#X connect 1 2 2 0;\n";
        let e = refusal(&pt(other, mode));
        assert!(
            e.contains("`pfxcbang`") && e.contains(PD_EXT_OUTLET_REFUSAL),
            "{:?}: {}",
            mode,
            e
        );
    }
}

/// A class of ELSE `changed`'s / `selector`'s shape: its own float method, and two proxy inlets of the class `pfxpq p`
/// (a bang sends, a float is stored), registered from a directory of its own.
fn proxy_class() -> &'static ExtClass {
    static DONE: std::sync::Once = std::sync::Once::new();
    DONE.call_once(|| {
        let d = std::env::temp_dir().join(format!("pdlang_ext_q_proxy_{}", std::process::id()));
        std::fs::create_dir_all(&d).expect("temp dir");
        let text = "class              pfxpq\nsetup              pfxpq_setup\nlibrary            test\n\
                    pd                 0.56-5 f009fd8d  extrt 1\ncreation           (none)\ninlets             c c c\n\
                    outlets            c:float\nmethods            float\nsize               64\nheap_ctor          const 16\n\
                    heap_msg           0\nclocks             0\nalloc_in_perform   no\nemits_from_perform no\n\
                    variadic           none\n\
                    proxy_inlets       1=pfxpq\\x20p:bang,float 2=pfxpq\\x20p:bang,float\n\
                    sends              float=0:1 1:bang=0:1 1:float=none 2:bang=0:1 2:float=none\n";
        std::fs::write(d.join("pfxpq.desc"), text).expect("write");
        ExtClass::load_ext_path(&[d.to_string_lossy().to_string()], &["pfxpq"]).expect("loads");
    });
    ext_class("pfxpq").expect("registered")
}

/// A message into a proxy inlet is a call of its proxy class's method, picked by Pd's rules from that class's methods
/// ([`super::proxy_method`]: a float the float method, a bang the bang method, with an arm for the connected outlet),
/// in both pd modes; a message the proxy class has no method for posts Pd's `no method for` line naming the proxy class;
/// the inlet is a call inlet.
#[test]
fn a_message_into_a_proxy_inlet_calls_its_proxy_class_method() {
    let c = proxy_class();
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        for (inlet, msg, m, nargs) in [(1, "3", 1, 1), (2, "bang", 0, 0), (1, "list 4", 1, 1)] {
            let q = queue(&pt(
                &rig_of("pfxpq", "pfxpq", msg, InletIdx::new(inlet)),
                mode,
            ))
            .unwrap_or_else(|e| panic!("{} into {}: {}", msg, inlet, e));
            let method = super::proxy_method(InletIdx::new(inlet), m);
            assert_eq!(method, EXT_INLET_METHOD + ((m + 1) << 8) + inlet as u32);
            assert_eq!(
                ext_calls_of(&q),
                vec![(method, vec![0])],
                "{} into {}",
                msg,
                inlet
            );
            let (calls, out) = calls_and_prints(&q, echo);
            assert_eq!(calls.len(), 1);
            assert_eq!((calls[0].1, calls[0].2.len()), (method, nargs), "{}", msg);
            assert_eq!(out.len(), 1, "{:?}", out);
        }
        let q = queue(&pt(
            &rig_of("pfxpq", "pfxpq", "foo 1", InletIdx::new(2)),
            mode,
        ))
        .expect("lowers");
        assert!(ext_calls_of(&q).is_empty());
        let (_, out) = calls_and_prints(&q, echo);
        assert_eq!(out, vec!["@0 error: pfxpq p: no method for 'foo'"]);
    }
    let p = pt(
        &rig_of("pfxpq", "pfxpq", "3", InletIdx::new(1)),
        CompatMode::Libpd,
    );
    let n = &p.nodes[index_of(&p, "pfxpq")];
    assert!(
        is_ext_call_inlet(n, InletIdx::new(1))
            && is_ext_call_inlet(n, InletIdx::new(2))
            && !is_ext_call_inlet(n, InletIdx::new(3))
    );
    assert_eq!(c.inlet_records(&[]), 2);
}

/// A `variadic table` class lowers an instance whose row holds the descriptor's own lets (`[pfxpak]`, `[pfxpak 1 2]`),
/// and refuses by name, in both pd modes, one no row covers and one whose row has other lets, reached or not.
#[test]
fn a_variadic_table_instance_lowers_only_on_a_row_of_the_descriptors_lets() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        for obj in ["pfxpak", "pfxpak 1 2"] {
            let q = queue(&pt(&rig_of(obj, "pfxpak", "3", InletIdx::new(1)), mode))
                .unwrap_or_else(|e| panic!("{}: {}", obj, e));
            assert_eq!(
                ext_calls_of(&q),
                vec![(super::proxy_method(InletIdx::new(1), 1), vec![0])],
                "{}",
                obj
            );
        }
        let e = refusal(&pt(
            &rig_of("pfxpak 1 2 3", "pfxpak", "3", InletIdx::new(2)),
            mode,
        ));
        assert!(
            e.contains(
                "`pfxpak` (node 2): creation arguments (3) give `pfxpak 1 2 3` the lets `in c c c out c:list`"
            ),
            "{}",
            e
        );
        let e = refusal(&pt(
            &rig_of("pfxpak 4", "pfxpak", "3", InletIdx::new(0)),
            mode,
        ));
        assert!(
            e.contains("creation arguments (1) are not covered by the descriptor of `pfxpak`"),
            "{}",
            e
        );
        // a box nothing reaches is refused too: the runtime would create it with its own lets
        let e = refusal(&pt(
            &format!(
                "{}#X obj 0 0 pfxpak 1 2 3;\n",
                rig_of("pfxpak", "pfxpak", "3", InletIdx::new(1))
            ),
            mode,
        ));
        assert!(e.contains("give `pfxpak 1 2 3` the lets"), "{}", e);
    }
}

/// `pfxrow`, a class of `pfxpak`'s shape whose boxes of one and of three creation atoms, floats or names, have the lets of
/// a table row, registered from a directory of its own (once per process).
fn row_class() {
    static DONE: std::sync::Once = std::sync::Once::new();
    DONE.call_once(|| {
        let text = std::fs::read_to_string(format!("{}/pfxpak.desc", FIXTURES)).expect("pfxpak");
        let row = |n: usize, heap: u32| {
            let each = |f: &dyn Fn(usize) -> String| (0..n).map(f).collect::<Vec<_>>().join(" ");
            format!(
                "[{}] in {} out c:list{} heap {} proxies {} sends {}",
                each(&|_| "*".to_string()),
                each(&|_| "c".to_string()),
                n,
                heap,
                each(&|k| format!("{}=pfxrow-inlet:float,list", k)),
                each(&|k| format!("{}:float=0:1 {}:list=0:1", k, k)),
            )
        };
        let t = text.replace("pfxpak", "pfxrow").replace(
            "[1 2 3] in c c c out c:list\n",
            &format!("{} ; {}\n", row(1, 80), row(3, 240)),
        );
        assert!(t.contains("heap 240"));
        let d = std::env::temp_dir().join(format!("pdlang_ext_q_row_{}", std::process::id()));
        std::fs::create_dir_all(&d).expect("temp dir");
        std::fs::write(
            d.join("pfxrow.desc"),
            format!("format             24\n{}", t),
        )
        .expect("write");
        ExtClass::load_ext_path(&[d.to_string_lossy().to_string()], &["pfxrow"]).expect("loads");
    });
}

/// A box on a table row with parts lowers in both pd modes with the row's inlets, numbers and names alike: a message
/// into its third inlet calls that inlet's proxy, one past the row's last inlet is refused, and a box of one inlet,
/// which sends one atom whatever its proxy gets, takes a long list.
#[test]
fn a_box_of_a_table_row_with_parts_lowers_with_the_rows_lets() {
    row_class();
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        for obj in ["pfxrow 1 2 3", "pfxrow a b c", "pfxrow a 2 c"] {
            let q = queue(&pt(&rig_of(obj, "pfxrow", "3", InletIdx::new(2)), mode))
                .unwrap_or_else(|e| panic!("{}: {}", obj, e));
            assert_eq!(
                ext_calls_of(&q),
                vec![(super::proxy_method(InletIdx::new(2), 1), vec![0])],
                "{}",
                obj
            );
        }
        let q = queue(&pt(
            &rig_of("pfxrow 5", "pfxrow", "7 8 9", InletIdx::new(0)),
            mode,
        ))
        .expect("lowers");
        assert_eq!(ext_calls_of(&q).len(), 1);
        let e = refusal(&pt(
            &rig_of("pfxrow a b c d", "pfxrow", "3", InletIdx::new(0)),
            mode,
        ));
        assert!(
            e.contains("creation arguments (4) are not covered by the descriptor of `pfxrow`"),
            "{}",
            e
        );
    }
}

/// `osc~ 220 -> [box] -> dac~`, with `osc~ 3` into the box's inlet 1 when `sig2`, and `[loadbang] -> [msg(` into its
/// inlet 0 when `msg` is given.
fn multi_rig(bx: &str, sig2: bool, msg: Option<&str>) -> String {
    let mut s = format!(
        "#X obj 0 0 osc~ 220;\n#X obj 0 0 {};\n#X obj 0 0 dac~;\n#X obj 0 0 osc~ 3;\n\
         #X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        bx,
        msg.unwrap_or("bang")
    );
    if sig2 {
        s.push_str("#X connect 3 0 1 1;\n");
    }
    if msg.is_some() {
        s.push_str("#X connect 4 0 5 0;\n#X connect 5 0 1 0;\n");
    }
    s
}

#[test]
fn a_multichannel_shape_of_a_multiout_class_is_refused_naming_it() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        // creation: more than one float with nothing into inlet 1, reached or not
        let p = pt(&multi_rig("pfxmulti~ 10 20", false, None), mode);
        let e = ext_boxes(&p).expect_err("two delay times");
        assert!(
            e.text()
                .contains("`pfxmulti~` (node 1): `pfxmulti~ 10 20` has 2 float creation arguments")
                && e.text()
                    .contains("multichannel for more than 1 while no signal reaches its inlet 1"),
            "{}",
            e
        );
        let e = refusal(&pt(
            &multi_rig("pfxmulti~ 10 20", false, Some("set 1 5")),
            mode,
        ));
        assert!(e.contains("has 2 float creation arguments"), "{}", e);
        // a signal into inlet 1 gives Pd's output that signal's one channel
        let p = pt(&multi_rig("pfxmulti~ 10 20", true, None), mode);
        assert_eq!(ext_boxes(&p).expect("one channel").len(), 1);
        assert!(queue(&pt(
            &multi_rig("pfxmulti~ 10 20", true, Some("time 10 20")),
            mode
        ))
        .is_ok());
        assert_eq!(
            ext_boxes(&pt(&multi_rig("pfxmulti~ 10", false, None), mode))
                .expect("one delay time")
                .len(),
            1
        );
        // a `time` of more than one atom, constant or run time
        for msg in ["time 10 20", "time 1 2 3", "time \\$1 5"] {
            let e = refusal(&pt(&multi_rig("pfxmulti~ 10", false, Some(msg)), mode));
            assert!(
                e.contains("`pfxmulti~` (node 1): a `time` message of")
                    && e.contains("atoms into `pfxmulti~ 10`: Pd's `dsp` makes the output of `pfxmulti~` multichannel"),
                "{}: {}",
                msg,
                e
            );
        }
        for msg in ["time 15", "set 1 5", "size 20", "time 15 \\, freeze 1"] {
            assert!(
                queue(&pt(&multi_rig("pfxmulti~ 10", false, Some(msg)), mode)).is_ok(),
                "{}",
                msg
            );
        }
    }
}

/// A creation value outside a `letvalues` entry's ranges (`[pfxlets~ 2]`, the shape of ELSE's `xfade~ 2`) is refused
/// naming the class, the argument, the value and the line, in both pd modes, reached or not; a value in a range (one
/// Pd clips or truncates to the lines' lets: `pfxlets~ 0`, `pfxlets~ 1.5`) and none build.
#[test]
fn a_creation_value_outside_a_letvalues_entry_is_refused_on_every_route() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        for bx in [
            "pfxlets~",
            "pfxlets~ 1",
            "pfxlets~ 0",
            "pfxlets~ 1.5",
            "pfxlets~ -1",
            "pfxlets~ 1 0.3 2",
            "pfxlets~ 1 0.3 2.5",
        ] {
            let p = pt(&multi_rig(bx, false, None), mode);
            assert_eq!(
                ext_boxes(&p)
                    .unwrap_or_else(|e| panic!("{}: {}", bx, e))
                    .len(),
                1
            );
        }
        for (bx, want) in [
            ("pfxlets~ 2", "`pfxlets~ 2` has creation argument 0 of 2"),
            (
                "pfxlets~ 2.5",
                "`pfxlets~ 2.5` has creation argument 0 of 2.5",
            ),
            (
                "pfxlets~ 1 0.3 3",
                "`pfxlets~ 1 0.3 3` has creation argument 2 of 3",
            ),
        ] {
            let p = pt(&multi_rig(bx, false, None), mode);
            let e = ext_boxes(&p).expect_err(bx);
            assert!(
                e.text().contains(&format!("`pfxlets~` (node 1): {}", want))
                    && e.text()
                        .contains("its descriptor's `letvalues` line (`arg0=<2 arg2=<1,2..<3`)"),
                "{}: {}",
                bx,
                e
            );
            // the run-time queue's build refuses it too
            let e = refusal(&pt(&multi_rig(bx, false, Some("bang")), mode));
            assert!(e.contains(want), "{}: {}", bx, e);
        }
    }
}

/// `pfxmulti~`'s descriptor as `pfxvalmc~`, whose `multiout` line has only value entries (a creation atom's, the `set`
/// method's first atom's: the shape of ELSE's `repeat~ 4` and `white~`'s `ch 2`), registered from a directory of its own.
fn value_multi_class() -> &'static str {
    static DONE: std::sync::Once = std::sync::Once::new();
    DONE.call_once(|| {
        let text =
            std::fs::read_to_string(format!("{}/pfxmulti~.desc", FIXTURES)).expect("pfxmulti~");
        let d = std::env::temp_dir().join(format!("pdlang_ext_q_valmc_{}", std::process::id()));
        std::fs::create_dir_all(&d).expect("temp dir");
        let t = text
            .replace(
                "class              pfxmulti~",
                "class              pfxvalmc~",
            )
            .replace(
                "setup              pfxmulti_tilde_setup",
                "setup              pfxvalmc_tilde_setup",
            )
            .replace(
                "multiout           unconnected=1 args=1 m:time=1",
                "multiout           arg0=1 v:set=1",
            );
        std::fs::write(d.join("pfxvalmc~.desc"), t).expect("write");
        ExtClass::load_ext_path(&[d.to_string_lossy().to_string()], &["pfxvalmc~"]).expect("loads");
    });
    "pfxvalmc~"
}

#[test]
fn a_multichannel_value_of_a_multiout_class_is_refused_naming_it() {
    let c = value_multi_class();
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        // a creation value above 1, the box reached or not
        let e =
            ext_boxes(&pt(&multi_rig(&format!("{} 4", c), false, None), mode)).expect_err("four");
        assert!(
            e.text()
                .contains("`pfxvalmc~` (node 1): `pfxvalmc~ 4` has creation argument 0 of 4")
                && e.text().contains(
                    "multichannel for a value above 1 (its descriptor's `multiout` line)"
                ),
            "{}",
            e
        );
        assert!(queue(&pt(
            &multi_rig(&format!("{} 1", c), false, Some("set 1")),
            mode
        ))
        .is_ok());
        // a constant first atom above 1 into `set`; 1 still builds, and so does a longer `time`
        let e = refusal(&pt(&multi_rig(c, false, Some("set 2")), mode));
        assert!(
            e.contains("`pfxvalmc~` (node 1): a `set` message of first atom 2 into `pfxvalmc~`")
                && e.contains("multichannel after one whose first atom is above 1"),
            "{}",
            e
        );
        for msg in ["set 1", "set 0.5 7", "time 10 20"] {
            assert!(
                queue(&pt(&multi_rig(c, false, Some(msg)), mode)).is_ok(),
                "{}",
                msg
            );
        }
        // a run-time first atom: a metro's counter into `set $1`
        let body = format!(
            "#X obj 0 0 osc~ 220;\n#X obj 0 0 {};\n#X obj 0 0 dac~;\n#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n\
             #X obj 0 0 f;\n#X obj 0 0 + 1;\n#X msg 0 0 set \\$1;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 5 1;\n\
             #X connect 5 0 7 0;\n#X connect 7 0 1 0;\n",
            c
        );
        let e = refusal(&pt(&body, mode));
        assert!(
            e.contains("a `set` message whose first atom is a run-time value pdlang does not bound into `pfxvalmc~`"),
            "{}",
            e
        );
    }
}

/// `text` with the line of `key` replaced by `line`.
fn set_line(text: &str, key: &str, line: &str) -> String {
    text.lines()
        .map(|l| {
            if l.split_whitespace().next() == Some(key) {
                line.to_string()
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
}

/// Classes with the `msgheap` rules of ELSE's growing classes, registered from a directory of their own (once per
/// process): `pfxhpeak~`, `pfxhsr~` and `pfxheach~` are `pfxzerox~` (a unit with a `set(f)` method) whose `set` takes
/// `mov.avg~`'s `size` rule, `allpass.rev~`'s and `sequencer~`'s `set` rule, each with that class's `heap_ctor`;
/// `pfxhlist` is `pfxmaximum` with a `list` method and no `float` one, and `limit`'s `list` rule and heaps.
fn heap_classes() {
    static DONE: std::sync::Once = std::sync::Once::new();
    DONE.call_once(|| {
        let read = |c: &str| std::fs::read_to_string(format!("{}/{}.desc", FIXTURES, c)).unwrap();
        let d = std::env::temp_dir().join(format!("pdlang_ext_q_heap_{}", std::process::id()));
        std::fs::create_dir_all(&d).expect("temp dir");
        let zerox = read("pfxzerox~");
        let units = [
            ("pfxhpeak~", 864, "set arg0 * 8 + 64 peak"),
            ("pfxhsr~", 1072, "set arg0 * 768 + 1136 peak sr"),
            ("pfxheach~", 4112, "set const 4112 each"),
        ];
        let mut names = Vec::new();
        for (name, ctor, rule) in units {
            let stem = name.trim_end_matches('~');
            let mut t = set_line(&zerox, "class", &format!("class              {}", name));
            t = set_line(
                &t,
                "setup",
                &format!("setup              {}_tilde_setup", stem),
            );
            t = set_line(
                &t,
                "heap_ctor",
                &format!("heap_ctor          const {}", ctor),
            );
            t.push_str(&format!("msgheap            {}\n", rule));
            std::fs::write(d.join(format!("{}.desc", name)), t).expect("write");
            names.push(name);
        }
        let mut t = set_line(&read("pfxmaximum"), "class", "class              pfxhlist");
        t = set_line(&t, "setup", "setup              pfxhlist_setup");
        t = set_line(&t, "methods", "methods            bang list");
        t = set_line(&t, "sends", "sends              bang=0:1,1:1 list=0:1,1:1");
        t = set_line(&t, "heap_ctor", "heap_ctor          const 528");
        t = set_line(&t, "heap_msg", "heap_msg           1024");
        t.push_str("msgheap            list count * 16 + 16 peak\n");
        std::fs::write(d.join("pfxhlist.desc"), t).expect("write");
        names.push("pfxhlist");
        ExtClass::load_ext_path(&[d.to_string_lossy().to_string()], &names).expect("loads");
    });
}

/// `[loadbang] -> [msg(` into the main inlet of the unit `class` between `phasor~` and `dac~`; with `metro`, a
/// `[metro 10]` between the loadbang and the message box.
fn unit_heap_patch(class: &str, msg: &str, metro: bool) -> String {
    let (extra, from) = if metro {
        ("#X obj 0 150 metro 10;\n#X connect 4 0 5 0;\n", 5)
    } else {
        ("", 4)
    };
    format!(
        "#X obj 0 0 phasor~ 100;\n#X msg 0 20 {};\n#X obj 0 60 {};\n#X obj 0 90 dac~;\n#X obj 0 120 loadbang;\n{}\
         #X connect 0 0 2 0;\n#X connect {} 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 1 3 1;\n",
        msg, class, extra, from
    )
}

/// The heaps of the plan's instances at the rate `sr` ([`super::box_heaps`]).
fn heaps_of(body: &str, mode: CompatMode, sr: u32) -> Vec<u64> {
    heap_classes();
    let q = queue(&pt(body, mode)).expect("lowers");
    super::box_heaps(&q.exts, Some(&q), sr).expect("sized")
}

/// The heaps of the plan's instances and the one heap's minimum ([`super::ExtClass::heap_minimum`]) at 96 kHz.
fn minimum_of(body: &str, mode: CompatMode) -> (Vec<u64>, u64) {
    heap_classes();
    let q = queue(&pt(body, mode)).expect("lowers");
    (
        super::box_heaps(&q.exts, Some(&q), 96000).expect("sized"),
        super::ExtClass::heap_minimum(&q.exts, Some(&q), 96000).expect("sized"),
    )
}

/// A patch of two `pfxhpeak~` boxes (constructor 864 B, `set <n>` a `peak` rule of n * 8 + 64 B), the first given the
/// loadbang message `msg`, the second none.
fn two_peak_boxes(msg: &str) -> String {
    format!(
        "#X obj 0 0 phasor~ 100;\n#X msg 0 20 {};\n#X obj 0 60 pfxhpeak~;\n#X obj 0 90 dac~;\n#X obj 0 120 loadbang;\n\
         #X obj 100 60 pfxhpeak~;\n#X connect 0 0 2 0;\n#X connect 4 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
         #X connect 2 1 3 1;\n#X connect 0 0 5 0;\n#X connect 5 0 3 0;\n",
        msg
    )
}

/// The minimum of the ctx's one heap is the boxes' heaps added, each rounded up to 16; with more than one box with a
/// heap it adds the constructor's blocks of each box a constant `peak` message grows past its constructor's heap (its
/// `realloc` may then hold the old block beside the new one), and nothing for one that keeps or shrinks it or for a box
/// alone.
#[test]
fn the_heap_minimum_is_the_box_heaps_plus_the_old_blocks_of_a_growing_box_beside_another() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        // two boxes: `set 400` grows the first to 3,264 B, and its 864 of constructor blocks are counted again
        assert_eq!(
            minimum_of(&two_peak_boxes("set 400"), mode),
            (vec![3264, 864], 3264 + 864 + 864)
        );
        // `set 50` (464 B) stays within the constructor's heap: no term past the sum
        assert_eq!(
            minimum_of(&two_peak_boxes("set 50"), mode),
            (vec![864, 864], 1728)
        );
        // a box alone grows in place into the free tail: the sum alone
        assert_eq!(
            minimum_of(&unit_heap_patch("pfxhpeak~", "set 400", false), mode),
            (vec![3264], 3264)
        );
        // an `each` rule is no `peak`: the sum alone, its constructor's 4,112 and one call's 4,112 rounded to 16
        let (heaps, min) = minimum_of(&unit_heap_patch("pfxheach~", "set 1", false), mode);
        assert_eq!(min, heaps.iter().map(|h| h.div_ceil(16) * 16).sum::<u64>());
    }
}

#[test]
fn a_box_heap_is_sized_for_the_constant_messages_its_growing_method_gets() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let h = |class: &str, msg: &str, metro: bool| {
            heaps_of(&unit_heap_patch(class, msg, metro), mode, 96000)
        };
        // peak: the largest size, from a loadbang or a metro alike; a shrinking one keeps the constructor's heap
        assert_eq!(h("pfxhpeak~", "set 400", false), vec![3264]);
        assert_eq!(h("pfxhpeak~", "set 50", false), vec![864]);
        assert_eq!(h("pfxhpeak~", "set 400", true), vec![3264]);
        assert_eq!(h("pfxhpeak~", "set 50 \\, set 1000", false), vec![8064]);
        // each: a loadbang's calls are counted, one by one; a metro's are not, but for its first tick, which runs
        // from the loadbang that starts it
        assert_eq!(h("pfxheach~", "set 5", false), vec![8224]);
        assert_eq!(h("pfxheach~", "set 5 \\, set 1", false), vec![12336]);
        assert_eq!(h("pfxheach~", "set 5", true), vec![8224]);
        let q = queue(&pt(&unit_heap_patch("pfxheach~", "set 5", true), mode)).expect("lowers");
        let once: Vec<bool> = q.ext_calls().iter().map(|c| c.once).collect();
        assert_eq!(once, vec![true, false]);
        // sr: at the maximum sample rate the rule is given
        let body = unit_heap_patch("pfxhsr~", "set 30", false);
        assert_eq!(heaps_of(&body, mode, 96000), vec![47216]);
        assert_eq!(heaps_of(&body, mode, 48000), vec![24176]);
    }
}

#[test]
fn a_message_with_a_run_time_value_adds_nothing_to_the_heap() {
    // a metro's counter into `set $1`: the size is not known at build time
    let body = "#X obj 0 0 phasor~ 100;\n#X obj 0 30 pfxhpeak~;\n#X obj 0 60 dac~;\n#X obj 0 90 loadbang;\n\
                #X obj 0 120 metro 10;\n#X obj 0 150 f;\n#X obj 0 180 + 100;\n#X msg 0 210 set \\$1;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 2 1;\n#X connect 3 0 4 0;\n\
                #X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 5 1;\n#X connect 5 0 7 0;\n\
                #X connect 7 0 1 0;\n";
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        heap_classes();
        let q = queue(&pt(body, mode)).expect("lowers");
        // the metro's first tick, from the loadbang, and its later ones: each `set` of a local
        let calls = q.ext_calls();
        assert_eq!(calls.len(), 2, "{:?}", calls);
        assert!(
            calls.iter().all(|c| matches!(c.args, [QV::L(_)])),
            "{:?}",
            calls
        );
        assert_eq!(heaps_of(body, mode, 96000), vec![864]);
    }
}

#[test]
fn a_float_into_a_class_with_a_list_method_and_no_float_one_is_a_list_of_one_atom() {
    let chain = |msg: &str| {
        format!(
            "#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X obj 0 0 pfxhlist;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            msg
        )
    };
    let forty = vec!["1"; 40].join(" ");
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        // a 40-atom list: 656 bytes past the constructor's 528, plus `heap_msg`
        assert_eq!(heaps_of(&chain(&forty), mode, 96000), vec![1680]);
        // a float calls the `list` method (Pd's `pd_defaultfloat`) with one atom: 32 bytes, below the constructor's
        let body = chain("0.5");
        heap_classes();
        let q = queue(&pt(&body, mode)).expect("lowers");
        let calls = q.ext_calls();
        assert_eq!(
            calls
                .iter()
                .map(|c| (c.method, c.args.len(), c.once))
                .collect::<Vec<_>>(),
            vec![(3, 1, true)]
        );
        assert_eq!(heaps_of(&body, mode, 96000), vec![1552]);
    }
}

/// `pfqenv~`: a unit of ELSE's `adsr~`'s shape that sends its status from `perform` (a signal outlet and a float
/// outlet, a float method on its main signal inlet, no clock), registered from a directory of its own.
fn perform_sender() {
    static DONE: std::sync::Once = std::sync::Once::new();
    DONE.call_once(|| {
        load_fixtures();
        let d = std::env::temp_dir().join(format!("pdlang_ext_q_pf_{}", std::process::id()));
        std::fs::create_dir_all(&d).expect("temp dir");
        let text = "class              pfqenv~\nsetup              pfqenv_tilde_setup\n\
             library            else ea4610c  Source/Audio/adsr~.c  sha256 0  licence WTFPL\n\
             pd                 0.56-5 f009fd8d  extrt 1\ncreation           A_GIMME\ninlets             s s\n\
             outlets            s c:float\nmethods            bang float signal dsp(!) gate(f)\nsize               280\n\
             heap_ctor          const 0\nheap_msg           0\nclocks             0\nalloc_in_perform   no\n\
             emits_from_perform yes\nvariadic           none\n";
        std::fs::write(d.join("pfqenv~.desc"), text).expect("write");
        ExtClass::load_ext_path(&[d.to_string_lossy().to_string()], &["pfqenv~"]).expect("loads");
    });
}

/// `[osc~] -> [pfqenv~]`, its float outlet into the boxes of `tail` (box 2 on), each `#X connect` of `wires` after.
fn pf_patch(tail: &str, wires: &str) -> String {
    format!(
        "#X obj 0 0 osc~ 440;\n#X obj 0 0 pfqenv~;\n{}#X connect 0 0 1 0;\n{}",
        tail, wires
    )
}

/// A class that sends from `perform` out of a connected outlet gets one more target, its perform target: the call
/// `EXT_CLOCK_METHOD + PERFORM_CLOCK` of the instance, whose arm is the outlet's downstream; the box is a queue target
/// for it, with nothing calling it. With the outlet unconnected the unit is a unit alone.
#[test]
fn a_unit_that_sends_from_perform_gets_a_perform_target_whose_arm_is_its_outlets_downstream() {
    perform_sender();
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let p = pt(
            &pf_patch("#X obj 0 0 print st;\n", "#X connect 1 1 2 0;\n"),
            mode,
        );
        assert!(is_pd_ext_target(&p, &p.nodes[1]), "{:?}", mode);
        let q = queue(&p).expect("lowers");
        assert_eq!(q.ext_clocks.len(), 1, "{:?}", mode);
        let c = &q.ext_clocks[0];
        assert_eq!(
            (c.inst, c.clock),
            (0, ExtClass::PERFORM_CLOCK),
            "{:?}",
            mode
        );
        match q.targets[c.target as usize].body.as_slice() {
            [QStmt::ExtCall {
                inst: 0,
                method,
                args,
                syms,
                arms,
            }] => {
                assert_eq!(*method, EXT_CLOCK_METHOD + ExtClass::PERFORM_CLOCK);
                assert!(args.is_empty() && syms.is_empty());
                assert_eq!(
                    arms.iter()
                        .map(|a| (a.outlet.index(), a.nfloats))
                        .collect::<Vec<_>>(),
                    vec![(1, 1)]
                );
                assert!(!arms[0].body.is_empty(), "the print");
            }
            b => panic!("{:?}: {:?}", mode, b),
        }
        let alone = pt(&pf_patch("#X obj 0 0 print st;\n", ""), mode);
        assert!(!is_pd_ext_target(&alone, &alone.nodes[1]), "{:?}", mode);
    }
}

/// What a `perform` sends runs right after the unit's call, where Pd runs it inside the tick's DSP: a downstream of
/// control boxes, a print and a delay builds; one reaching a signal object's inlet (directly, or through a send and
/// its receive) is refused naming the C external and that box.
#[test]
fn a_perform_send_into_a_signal_object_is_refused_naming_it_and_control_boxes_build() {
    perform_sender();
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let ok = pf_patch(
            "#X obj 0 0 t f f;\n#X obj 0 0 sel 1;\n#X obj 0 0 del 0;\n#X obj 0 0 print st;\n#X obj 0 0 + 1;\n",
            "#X connect 1 1 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n\
             #X connect 2 1 6 0;\n#X connect 6 0 5 0;\n",
        );
        queue(&pt(&ok, mode)).unwrap_or_else(|e| panic!("{:?}: {}", mode, e.text()));
        let direct = pf_patch(
            "#X obj 0 0 * 100;\n#X obj 0 0 osc~;\n#X obj 0 0 dac~;\n",
            "#X connect 1 1 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
        );
        let sent = pf_patch(
            "#X obj 0 0 s pfq_st;\n#X obj 0 0 r pfq_st;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n",
            "#X connect 1 1 2 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n",
        );
        for (body, what) in [(direct, "`osc~`"), (sent, "`sig~`")] {
            let e = queue(&pt(&body, mode))
                .expect_err("refused")
                .text()
                .to_string();
            assert!(
                e.contains("`pfqenv~`")
                    && e.contains(super::PD_EXT_PERFORM_SEND_REFUSAL)
                    && e.contains(what),
                "{:?}: {}",
                mode,
                e
            );
        }
    }
}

/// `clqramp~`: a unit of ELSE's `ramp~`'s shape, whose clock bangs a message outlet beside its signal outlet (a float
/// and a bang method on its main signal inlet, no perform send), registered from a directory of its own.
fn clock_sender() {
    static DONE: std::sync::Once = std::sync::Once::new();
    DONE.call_once(|| {
        load_fixtures();
        let d = std::env::temp_dir().join(format!("pdlang_ext_q_cl_{}", std::process::id()));
        std::fs::create_dir_all(&d).expect("temp dir");
        let text = "class              clqramp~\nsetup              clqramp_tilde_setup\n\
             library            else ea4610c  Source/Audio/ramp~.c  sha256 0  licence WTFPL\n\
             pd                 0.56-5 f009fd8d  extrt 1\ncreation           A_GIMME\ninlets             s s s s\n\
             outlets            s c:bang\nmethods            bang float signal dsp(!) set(f) mode(f) reset()\n\
             size               136\nheap_ctor          const 0\nheap_msg           0\nclocks             1\n\
             alloc_in_perform   no\nemits_from_perform no\nvariadic           none\n";
        std::fs::write(d.join("clqramp~.desc"), text).expect("write");
        ExtClass::load_ext_path(&[d.to_string_lossy().to_string()], &["clqramp~"]).expect("loads");
    });
}

/// A unit whose clock sends out of a message outlet beside its signal outlet is a plain unit with a clock target, whose
/// arm is the outlet's downstream (a bang, no float bound) and no perform target; a bang and a float into its main inlet
/// are calls of its methods.
#[test]
fn a_unit_whose_clock_sends_gets_a_clock_target_whose_arm_is_its_outlets_downstream() {
    clock_sender();
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let p = pt(
            "#X obj 0 0 loadbang;\n#X msg 0 0 bang;\n#X msg 0 0 0.25;\n#X obj 0 0 clqramp~ 0.001 0 1;\n\
             #X obj 0 0 print w;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 1 0 3 0;\n\
             #X connect 2 0 3 0;\n#X connect 3 1 4 0;\n",
            mode,
        );
        let cls = ext_class("clqramp~").expect("registered");
        assert!(cls.sends_from_clock() && !cls.is_mixed(), "{:?}", mode);
        assert!(is_pd_ext_target(&p, &p.nodes[3]), "{:?}", mode);
        let q = queue(&p).unwrap_or_else(|e| panic!("{:?}: {}", mode, e.text()));
        assert_eq!(
            q.ext_clocks
                .iter()
                .map(|c| (c.inst, c.clock))
                .collect::<Vec<_>>(),
            vec![(0, 0)],
            "{:?}",
            mode
        );
        match q.targets[q.ext_clocks[0].target as usize].body.as_slice() {
            [QStmt::ExtCall {
                inst: 0,
                method,
                arms,
                ..
            }] => {
                assert_eq!(*method, EXT_CLOCK_METHOD);
                assert_eq!(
                    arms.iter()
                        .map(|a| (a.outlet.index(), a.nfloats))
                        .collect::<Vec<_>>(),
                    vec![(1, 0)]
                );
                assert!(!arms[0].body.is_empty(), "the print");
            }
            b => panic!("{:?}: {:?}", mode, b),
        }
    }
}

/// `pfxneed`, a control class of `pfxacos`'s shape that reads what `pfxacos`'s code makes (a `needs` line, format 8),
/// registered from a directory of its own (once per process).
fn needs_class() {
    static DONE: std::sync::Once = std::sync::Once::new();
    DONE.call_once(|| {
        let text = std::fs::read_to_string(format!("{}/pfxacos.desc", FIXTURES)).expect("pfxacos");
        let t = format!(
            "format             8\n{}needs              init_table pfxacos\n",
            text.replace("pfxacos", "pfxneed")
        );
        let d = std::env::temp_dir().join(format!("pdlang_ext_q_needs_{}", std::process::id()));
        std::fs::create_dir_all(&d).expect("temp dir");
        std::fs::write(d.join("pfxneed.desc"), t).expect("write");
        ExtClass::load_ext_path(&[d.to_string_lossy().to_string()], &["pfxneed"]).expect("loads");
    });
}

/// A box of a `needs` class is refused by `ext_boxes`, which every route runs, naming the class and the function, in a
/// patch with no box of a maker class, in both pd modes, on the queue too; with a maker box beside it the patch builds.
#[test]
fn a_needs_box_with_no_maker_in_the_patch_is_refused_by_name() {
    needs_class();
    let chain = |maker: &str| {
        format!(
            "#X obj 0 0 loadbang;\n#X msg 0 0 0.5;\n#X obj 0 0 pfxneed;\n#X obj 0 0 print out;\n{}\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
            maker
        )
    };
    let why = "`pfxneed` reads the table `init_table` makes (its descriptor's `needs` line), which its own code never \
               makes, and no box of the patch is of one of the 1 classes that make it (`pfxacos`)";
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let lone = pt(&chain(""), mode);
        let e = ext_boxes(&lone).unwrap_err();
        assert!(e.text().contains(why), "{:?}: {}", mode, e.text());
        let e = queue(&lone).unwrap_err();
        assert!(e.text().contains(why), "{:?}: {}", mode, e.text());
        let with = pt(&chain("#X obj 0 0 pfxacos;\n"), mode);
        assert!(ext_boxes(&with).is_ok(), "{:?}", mode);
        assert!(queue(&with).is_ok(), "{:?}", mode);
    }
}

/// A main patch `main` beside the abstraction files `files`, loaded and desugared in libpd mode, with ELSE's `lb`
/// and `loadbanger` registered.
fn lb_desugared(tag: &str, main: &str, files: &[(&str, &str)]) -> Patch {
    super::super::ext::ext_lb_fixture::load_else_lb();
    let base = std::env::var_os("SCRATCH_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let d = base.join(format!(
        "pdlang_ext_q_lbstore_{}_{}",
        tag,
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("dir");
    for (n, t) in files {
        std::fs::write(d.join(n), t).expect("write");
    }
    let path = d.join("main.pd");
    std::fs::write(&path, main).expect("write");
    let (mut p, _) =
        crate::pdtree::load_patch_file_mode(&path.to_string_lossy(), main, CompatMode::Libpd)
            .expect("loads");
    p.compat = CompatMode::Libpd;
    desugar_gui(&p)
}

/// ELSE's `insert.pd` init: a `[pd init]` whose `lb -init` bangs `else/args` into `list split 1`, `route float` and
/// the sub-patch's outlet; then `body`, the abstraction's own boxes from object 1 on (the sub-patch is object 0).
fn lb_init_abs(body: &str) -> String {
    format!(
        "{}#N canvas 0 0 300 200 init 0;\n#X obj 10 10 lb -init;\n#X obj 10 40 else/args;\n\
         #X obj 10 70 list split 1;\n#X obj 10 100 route float;\n#X obj 10 130 outlet;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
         #X restore 10 10 pd init;\n{}",
        H, body
    )
}

/// The parent of the probes: a loadbang's `delay 10` bangs the instance `[<abs> 7]`, whose outlet prints.
fn lb_init_parent(abs: &str) -> String {
    format!(
        "{}#X obj 10 10 loadbang;\n#X obj 10 40 delay 10;\n#X obj 10 70 {} 7;\n#X obj 10 100 print x;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        H, abs
    )
}

fn lb_box(p: &Patch) -> &Node {
    p.nodes
        .iter()
        .find(|n| n.name == "lb")
        .expect("the lb box, left as it is")
}

/// The desugaring lowered the `lb -init`: no `lb` box is left, and a `[loadbang]` of an init canvas stands for it.
fn assert_lb_init_lowered(p: &Patch) {
    assert!(!p.nodes.iter().any(|n| n.name == "lb"), "{:?}", p.nodes);
    assert!(
        p.nodes.iter().any(|n| n.name == "loadbang"
            && p.pd_canvases
                .get(&(n.index.untyped() / crate::pdparse::SUB_BASE))
                .is_some_and(|c| c.parent == super::super::hvinit::INIT_CANVAS_PARENT)),
        "{:?}",
        p.nodes
    );
}

/// An `lb -init` inside an abstraction whose bang ends in an inlet that only stores, inside the instance, is lowered:
/// the init float into a `[f]`'s right inlet that the parent's bang reads, and into `list split 3`'s right inlet.
#[test]
fn lb_init_stored_into_a_cold_inlet_inside_the_instance_is_lowered() {
    let ins = lb_init_abs(
        "#X obj 100 10 inlet;\n#X obj 10 60 f;\n#X obj 10 90 outlet;\n\
         #X connect 0 0 2 1;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
    );
    let p = lb_desugared(
        "ins",
        &lb_init_parent("pelbq_ins"),
        &[("pelbq_ins.pd", &ins)],
    );
    assert_lb_init_lowered(&p);
    let lsplit = lb_init_abs(
        "#X obj 100 10 inlet;\n#X obj 10 60 list split 3;\n#X obj 10 90 outlet;\n\
         #X connect 0 0 2 1;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 2 3 0;\n",
    );
    let p = lb_desugared(
        "lsplit",
        &lb_init_parent("pelbq_lsplit"),
        &[("pelbq_lsplit.pd", &lsplit)],
    );
    assert_lb_init_lowered(&p);
}

/// The init float into the `[f]`'s hot inlet goes on to the parent's `print`, and into the right inlet of a `[f]` of
/// the parent's (outside the instance, whose connection does not exist at `LB_INIT`): both refused with the walk's
/// text, naming the box reached.
#[test]
fn lb_init_into_a_hot_inlet_or_a_box_outside_the_instance_stays_refused() {
    let hot = lb_init_abs(
        "#X obj 100 10 inlet;\n#X obj 10 60 f;\n#X obj 10 90 outlet;\n\
         #X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n",
    );
    let p = lb_desugared(
        "hot",
        &lb_init_parent("pelbq_hot"),
        &[("pelbq_hot.pd", &hot)],
    );
    let e = else_lb_refusal(&p, lb_box(&p)).expect("refused");
    assert!(
        e.contains("its bang reaches `print` (node ")
            && e.contains("outside the abstraction, which may not exist then: not modelled"),
        "{}",
        e
    );
    let out = lb_init_abs("#X obj 10 60 outlet;\n#X connect 0 0 1 0;\n");
    let parent = format!(
        "{}#X obj 10 10 loadbang;\n#X obj 10 40 pelbq_out 7;\n#X obj 10 70 f;\n#X obj 10 100 print x;\n\
         #X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n",
        H
    );
    let p = lb_desugared("out", &parent, &[("pelbq_out.pd", &out)]);
    let e = else_lb_refusal(&p, lb_box(&p)).expect("refused");
    assert!(
        e.contains("its bang reaches `f` (node 2), outside the abstraction"),
        "{}",
        e
    );
}

/// The inlets the walk stops at: the non-first inlet of Pd's store-inlet classes, `list` with no first symbol as
/// `list append`; never a first inlet, `list trim`'s, `pack`'s or `moses`'s.
#[test]
fn only_pds_store_inlets_stop_the_lb_init_walk() {
    let box_of = |name: &str, args: Vec<Arg>| Node {
        index: NodeId::new(0),
        kind: NodeKind::Object,
        name: name.to_string(),
        args,
        body: Vec::new(),
    };
    let sym = |s: &str| Arg::Sym(s.to_string());
    for c in ["f", "float", "i", "int", "+", "pow", "==", "div", "&&"] {
        assert!(
            super::inlet_only_stores(&box_of(c, vec![]), InletIdx::new(1)),
            "{}",
            c
        );
        assert!(
            !super::inlet_only_stores(&box_of(c, vec![]), InletIdx::new(0)),
            "{}",
            c
        );
    }
    for args in [
        vec![sym("split"), Arg::Num(1.0)],
        vec![sym("append")],
        vec![sym("prepend"), Arg::Num(2.0)],
        vec![],
        vec![Arg::Num(1.0)],
    ] {
        assert!(
            super::inlet_only_stores(&box_of("list", args.clone()), InletIdx::new(1)),
            "{:?}",
            args
        );
    }
    assert!(!super::inlet_only_stores(
        &box_of("list", vec![sym("trim")]),
        InletIdx::new(1)
    ));
    assert!(!super::inlet_only_stores(
        &box_of("list", vec![sym("store")]),
        InletIdx::new(1)
    ));
    assert!(!super::inlet_only_stores(
        &box_of("pack", vec![]),
        InletIdx::new(1)
    ));
    assert!(!super::inlet_only_stores(
        &box_of("moses", vec![]),
        InletIdx::new(1)
    ));
}

/// A box whose creation atoms or words give it other outlets than its descriptor's `outlets` line is lowered with its
/// own (`fiddle~ 1024 1 20 3`: a fifth, peaks, outlet; `fiddle~ 1024 2`: a second pitch list; `sigmund~ pitch` one
/// outlet, `sigmund~ pitch env note` three): the instance's outlet kinds are its own, and a wire from an outlet past
/// the descriptor's count is kept, one past the box's own dropped as Pd drops it.
#[test]
fn a_box_is_lowered_with_the_outlets_its_creation_atoms_give() {
    let body = "#X obj 0 0 osc~ 440;\n#X obj 0 0 fiddle~ 1024 1 20 3;\n#X obj 0 0 fiddle~ 1024 2;\n\
                #X obj 0 0 sigmund~ pitch;\n#X obj 0 0 sigmund~ pitch env note;\n#X obj 0 0 print a;\n\
                #X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 0 0 3 0;\n#X connect 0 0 4 0;\n\
                #X connect 1 4 5 0;\n#X connect 2 4 5 0;\n#X connect 3 0 5 0;\n#X connect 4 2 5 0;\n\
                #X connect 3 1 5 0;\n";
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let p = pt(body, mode);
        let d = desugar_gui(&p);
        let from = |node: usize, outlet: OutletIdx| {
            d.edges
                .iter()
                .any(|e| e.src_node == NodeId::from_untyped(node) && e.src_outlet == outlet)
        };
        assert!(
            from(1, OutletIdx::new(4)) && from(2, OutletIdx::new(4)) && from(4, OutletIdx::new(2)),
            "{:?}",
            mode
        );
        assert!(
            !from(3, OutletIdx::new(1)),
            "{:?}: past the box's one outlet",
            mode
        );
        let q = queue(&p).expect("lowers");
        let lets: Vec<(&str, &str)> = q
            .exts
            .iter()
            .map(|e| (e.class.as_str(), e.out_lets.as_str()))
            .collect();
        assert_eq!(
            lets,
            vec![
                ("fiddle~", "ccccc"),
                ("fiddle~", "ccccc"),
                ("sigmund~", "c"),
                ("sigmund~", "ccc")
            ],
            "{:?}",
            mode
        );
    }
    // a list word keeps its refusal
    let body = "#X obj 0 0 osc~ 440;\n#X obj 0 0 sigmund~ pitch peaks;\n#X obj 0 0 print a;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    let e = refusal(&pt(body, CompatMode::Pdlang));
    assert!(
        e.contains("its creation words give `sigmund~` other outlets than its `outlets` line"),
        "{}",
        e
    );
}

/// Two 8-point arrays, `pkre` and `pkim`, each a graph after the patch's other boxes.
const PIQUE_ARRAYS: &str = "#N canvas 0 0 450 300 (subpatch) 0;\n#X array pkre 8 float 3;\n#A 0 1 2 3 4 5 6 7 8;\n\
     #X coords 0 1 8 -1 200 140 1 0 0;\n#X restore 300 10 graph;\n#N canvas 0 0 450 300 (subpatch) 0;\n\
     #X array pkim 8 float 2;\n#X coords 0 1 8 -1 200 140 1 0 0;\n#X restore 300 200 graph;\n";

/// `[loadbang] -> [msg] -> [pique] -> [print PK]`, then `extra` (boxes from index 4 on, and their wires), then the arrays.
fn pique_chain(msg: &str, extra: &str) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X obj 0 0 pique;\n#X obj 0 0 print PK;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n{}{}",
        msg, extra, PIQUE_ARRAYS
    )
}

/// The (method, floats, names) of every method call in the first target's body.
fn sym_calls_of(q: &QueuePlan) -> Vec<(u32, Vec<QV>, Vec<Option<String>>)> {
    q.ext_calls()
        .into_iter()
        .map(|c| (c.method, c.args.to_vec(), c.syms.to_vec()))
        .collect()
}

/// `pique`'s descriptor measures its `list` message's table atoms (`tables method list atoms 1 2`): a constant name at
/// each is a name of the call, the float atoms its floats (0 at a name), a name no table of the patch has (`nosuch`)
/// admitted as well (the class posts Pd's error). The tables the names name are registered after every creation
/// (`ExtClass::call_tables`), each once, with their saved points; a name at any other atom, or into `errthresh`, keeps
/// the symbol refusal, and a bang (no table atom: Pd's empty symbol) is a call of no atom.
#[test]
fn pique_list_admits_constant_table_names() {
    let s = |t: &str| Some(t.to_string());
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let p = pt(&pique_chain("64 pkre pkim 10", ""), mode);
        let q = queue(&p).expect("lowers");
        let k = |x: f32| QV::K(x);
        assert_eq!(
            sym_calls_of(&q),
            vec![(
                3,
                vec![k(64.0), k(0.0), k(0.0), k(10.0)],
                vec![None, s("pkre"), s("pkim"), None]
            )],
            "{:?}",
            mode
        );
        let t = ExtClass::call_tables(&p, &q.ext_calls(), &[], 1).expect("the tables");
        assert_eq!(
            t.iter()
                .map(|t| (t.name.as_str(), t.points.len(), t.before))
                .collect::<Vec<_>>(),
            vec![("pkre", 8, 1), ("pkim", 8, 1)]
        );
        assert_eq!(t[0].points, vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]);
        assert!(t[1].points.iter().all(|v| *v == 0.0));
        // a table a creation reader registers already is not registered again
        assert!(ExtClass::call_tables(&p, &q.ext_calls(), &t, 1)
            .unwrap()
            .is_empty());
        let q = queue(&pt(&pique_chain("list 64 nosuch pkim 10", ""), mode)).expect("lowers");
        assert_eq!(
            sym_calls_of(&q)[0].2,
            vec![None, s("nosuch"), s("pkim"), None]
        );
        let t = ExtClass::call_tables(&p, &q.ext_calls(), &[], 1).expect("the tables");
        assert_eq!(
            t.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(),
            vec!["pkim"]
        );
        let q = queue(&pt(&pique_chain("bang", ""), mode)).expect("lowers");
        assert_eq!(sym_calls_of(&q), vec![(3, vec![], vec![])]);
    }
    let c = ext_class("pique").expect("built in");
    let f = |x: f32| QAtom::F(QV::K(x));
    let y = |t: &str| QAtom::Sym(t.to_string());
    // a name as the selector is a message no method answers (Pd's `no method for` post)
    assert_eq!(
        super::resolve_ext_atoms(c, &[], &[y("pkre"), f(1.0)]),
        Ok(None)
    );
    for msg in [
        vec![f(64.0), y("pkre"), y("pkim"), y("ten")],
        vec![y("list"), y("pkre"), y("pkre")],
        vec![y("errthresh"), y("pkre")],
    ] {
        assert_eq!(
            super::resolve_ext_atoms(c, &[], &msg),
            Err(PD_EXT_MSG_REFUSAL),
            "{:?}",
            msg
        );
    }
    assert_eq!(
        super::resolve_ext_atoms(c, &[], &[y("errthresh"), f(0.5)]),
        Ok(Some((5, vec![QV::K(0.5)], vec![])))
    );
}

/// A table atom of pique's `list` message that only the running patch knows is refused by name: a `$1` of the message
/// box from a run-time float, and the atom of a list built at run time; a `$1` the queue folds to a constant name is
/// admitted.
#[test]
fn pique_list_refuses_a_table_name_only_the_running_patch_knows() {
    let want = "`pique`: atom 1 of the `list` message names a table only the running patch knows, which is not built";
    let random = "#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 random 5;\n";
    let dollar = format!(
        "{}#X msg 0 0 64 \\$1 pkim 10;\n#X obj 0 0 pique;\n#X obj 0 0 print PK;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n{}",
        random, PIQUE_ARRAYS
    );
    let list = format!(
        "{}#X obj 0 0 list prepend 64;\n#X obj 0 0 list append pkim 10;\n#X obj 0 0 pique;\n#X obj 0 0 print PK;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n\
         #X connect 5 0 6 0;\n{}",
        random, PIQUE_ARRAYS
    );
    let folded = format!(
        "#X obj 0 0 loadbang;\n#X msg 0 0 symbol pkre;\n#X msg 0 0 64 \\$1 pkim 10;\n#X obj 0 0 pique;\n\
         #X obj 0 0 print PK;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n{}",
        PIQUE_ARRAYS
    );
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        for body in [&dollar, &list] {
            let e = refusal(&pt(body, mode));
            assert!(e.contains(want), "{:?}: {}", mode, e);
        }
        let q = queue(&pt(&folded, mode)).expect("lowers");
        assert_eq!(
            sym_calls_of(&q)[0].2,
            vec![
                None,
                Some("pkre".to_string()),
                Some("pkim".to_string()),
                None
            ]
        );
    }
    // the check on its own: a run-time float and a run-time symbol at a table atom, nothing at another atom
    let c = ext_class("pique").expect("built in");
    let p = pt(&pique_chain("64 pkre pkim 10", ""), CompatMode::Libpd);
    let f = |x: f32| QAtom::F(QV::K(x));
    let y = |t: &str| QAtom::Sym(t.to_string());
    let at2 =
        super::table_atoms_refusal(&p, c, &[f(64.0), y("pkre"), QAtom::Id(QV::L(0)), f(10.0)]);
    assert!(at2.is_some_and(|e| e.contains("atom 2 of the `list` message")));
    assert_eq!(
        super::table_atoms_refusal(
            &p,
            c,
            &[QAtom::F(QV::L(0)), y("pkre"), y("pkim"), QAtom::F(QV::L(1))]
        ),
        None
    );
}

/// A table one `tabwrite~` of that table alone fills, started by a message, is live; one whose `tabwrite~` no message
/// reaches never changes and keeps its saved points, also beside a live writer. Both lower.
#[test]
fn pique_list_admits_a_table_one_tabwrite_fills() {
    use super::super::ext::{message_table, MessageTable};
    let idle = "#X obj 0 0 osc~ 440;\n#X obj 0 0 tabwrite~ pkim;\n#X connect 4 0 5 0;\n";
    let live = format!("{}#X connect 0 0 5 0;\n", idle);
    let both = "#X obj 0 0 osc~ 440;\n#X obj 0 0 tabwrite~ pkim;\n#X obj 0 0 tabwrite~ pkim;\n#X connect 4 0 5 0;\n\
                #X connect 4 0 6 0;\n#X connect 0 0 6 0;\n";
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        for (extra, want) in [
            (idle, MessageTable::Saved),
            (live.as_str(), MessageTable::Live),
            (both, MessageTable::Live),
        ] {
            let p = pt(&pique_chain("64 pkre pkim 10", extra), mode);
            assert_eq!(message_table(&p, "pkim"), want, "{:?} {}", mode, extra);
            assert_eq!(message_table(&p, "pkre"), MessageTable::Saved);
            assert_eq!(sym_calls_of(&queue(&p).expect("lowers")).len(), 1);
        }
    }
}

/// A constant name of a table whose writer no lookup can follow is refused by name: a second `tabwrite~`, one a `set`
/// re-targets away from the table or points at it, one of two tables, a message to the table.
#[test]
fn pique_list_refuses_a_table_no_single_tabwrite_fills() {
    let head = "#X obj 0 0 osc~ 440;\n";
    let sig = "#X connect 4 0 5 0;\n#X connect 0 0 5 0;\n";
    let cases = [
        (
            format!("{head}#X obj 0 0 tabwrite~ pkim;\n#X obj 0 0 tabwrite~ pkim;\n{sig}#X connect 0 0 6 0;\n"),
            "`tabwrite~` (node 6) writes at run time: it writes the table, a second writer",
        ),
        (
            format!("{head}#X obj 0 0 tabwrite~ pkim;\n#X msg 0 0 set pkre;\n{sig}#X connect 0 0 6 0;\n#X connect 6 0 5 0;\n"),
            // atom 1 is checked first: the `set` points the box at `pkre`
            "names the table `pkre`, which `tabwrite~` (node 5) writes at run time: a `set` message points it at the table",
        ),
        (
            format!("{head}#X obj 0 0 tabwrite~ pkim;\n#X msg 0 0 set other;\n{sig}#X connect 0 0 6 0;\n#X connect 6 0 5 0;\n#X obj 0 0 table other 8;\n"),
            "names the table `pkim`, which `tabwrite~` (node 5) writes at run time: a `set` message re-targets it",
        ),
        (
            format!("{head}#X obj 0 0 tabwrite~ other;\n#X msg 0 0 set pkim;\n{sig}#X connect 0 0 6 0;\n#X connect 6 0 5 0;\n#X obj 0 0 table other 8;\n"),
            "names the table `pkim`, which `tabwrite~` (node 5) writes at run time: a `set` message points it at the table",
        ),
        (
            format!("{head}#X obj 0 0 tabwrite~ pkim other;\n{sig}#X obj 0 0 table other 8;\n"),
            "`tabwrite~` (node 5) writes at run time: it writes the table;",
        ),
        (
            format!("{head}#X obj 0 0 tabwrite~ pkim;\n#X msg 0 0 \\; pkim const 0;\n{sig}#X connect 0 0 6 0;\n"),
            // the box's `;` part is a send of the desugared patch
            "writes at run time: it sends messages to the table, a second writer",
        ),
    ];
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        for (extra, want) in &cases {
            let e = refusal(&pt(&pique_chain("64 pkre pkim 10", extra), mode));
            assert!(e.contains(want), "{:?} want {}: {}", mode, want, e);
            assert!(
                e.contains("a table a message names may have one writer, a `tabwrite~` of that table alone"),
                "{}",
                e
            );
        }
    }
}

/// Only a message box whose every wire enters the first inlet of a class that reads the tables a message names, and
/// that sends nothing past a `;`, hands its names over to be read.
#[test]
fn a_box_that_hands_names_to_pique_alone_reads_their_tables() {
    let node =
        |p: &Patch| names_tables_to_read(p, p.node(NodeId::from_untyped(1)).expect("the box"));
    let mode = CompatMode::Libpd;
    assert!(node(&pt(&pique_chain("64 pkre pkim 10", ""), mode)));
    assert!(!node(&pt(
        &pique_chain("64 pkre pkim 10 \\; pkre const 0", ""),
        mode
    )));
    let print = "#X obj 0 0 print;\n#X connect 1 0 4 0;\n";
    assert!(!node(&pt(&pique_chain("64 pkre pkim 10", print), mode)));
}

/// Answers a symbol call: records each call's floats and names and sends pique's one-peak list.
struct SymScript {
    calls: Vec<(u32, Vec<f32>, Vec<Option<String>>)>,
}

impl ExtHost for SymScript {
    fn call(&mut self, _inst: u32, method: u32, args: &[f32]) -> Vec<(u32, Vec<f32>)> {
        self.calls.push((method, args.to_vec(), Vec::new()));
        Vec::new()
    }

    fn call_atoms(
        &mut self,
        _inst: u32,
        method: u32,
        args: &[f32],
        syms: &[Option<String>],
    ) -> Vec<(u32, Vec<f32>)> {
        self.calls.push((method, args.to_vec(), syms.to_vec()));
        vec![(0, vec![0.0, 3974.16, 1.0, -0.3, 0.95])]
    }
}

/// The reference machine runs a call with names through [`ExtHost::call_atoms`], with the names beside the floats,
/// and the list the external sends runs the outlet's arm; a host that scripts only `call` panics on such a call.
#[test]
fn the_reference_machine_runs_a_symbol_call_by_call_atoms() {
    let q = queue(&pt(&pique_chain("64 pkre pkim 10", ""), CompatMode::Libpd)).expect("lowers");
    let mut h = SymScript { calls: Vec::new() };
    let out: Vec<String> = q
        .run_ext(48000.0, 64, &mut h)
        .into_iter()
        .map(|(t, label, atoms)| format!("@{} {}: {:?}", t, label, atoms))
        .collect();
    let s = |t: &str| Some(t.to_string());
    assert_eq!(
        h.calls,
        vec![(
            3,
            vec![64.0, 0.0, 0.0, 10.0],
            vec![None, s("pkre"), s("pkim"), None]
        )]
    );
    assert_eq!(out.len(), 1, "{:?}", out);
    assert!(
        out[0].starts_with("@0 PK: ") && out[0].contains("3974.16"),
        "{:?}",
        out
    );
    let mut plain = Script {
        calls: Vec::new(),
        answer: echo,
    };
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&q, &mut plain, 64)));
    assert!(r.is_err());
}

/// cyclone's `onebang` descriptor, with the `symatoms` line `line` (format 15) when it is not empty.
fn onebang(line: &str) -> ExtClass {
    let head = if line.is_empty() {
        String::new()
    } else {
        "format             15\n".to_string()
    };
    let tail = if line.is_empty() {
        String::new()
    } else {
        format!("symatoms           {}\n", line)
    };
    super::super::ext::parse_descriptor(&format!(
        "{}class              onebang\nsetup              onebang_setup\n\
         library            cyclone 9bc7fd1  cyclone_objects/binaries/control/onebang.c  sha256 60aee966d220a5a282fa9df5fb0f4446440276715ba910223b1c9a7171c58ff0  licence BSD-3\n\
         pd                 0.56-5 f009fd8d  extrt 1\ncreation           A_DEFFLOAT\ninlets             c c\n\
         outlets            c:bang c:bang\nmethods            bang float symbol list anything bang1() stop()\n\
         size               88\nheap_ctor          const 0\nheap_msg           0\nclocks             0\n\
         alloc_in_perform   no\nemits_from_perform no\nvariadic           none\n\
         proxy_inlets       1=onebang_proxy:anything\n\
         sends              bang=1:1 float=1:1 symbol=1:1 list=1:1 anything=1:1 bang1=none stop=none 1:anything=none\n{}",
        head, tail
    ))
    .expect("parses")
}

/// A constant `symbol <name>` calls the `symbol` slot (2) with the name as atom 0, and a message whose selector is no
/// method calls the `anything` slot (4) with the selector as atom 0 and its floats after it, when the class's
/// `symatoms` line admits atom 0 of that slot; without the line both keep the symbol refusal, as does a name the line
/// does not admit, a `symbol` of no name and a run-time symbol.
#[test]
fn symatoms_admit_a_constant_name_into_the_symbol_and_anything_slots() {
    use super::resolve_ext_atoms;
    let f = |x: f32| QAtom::F(QV::K(x));
    let s = |t: &str| QAtom::Sym(t.to_string());
    let c = onebang("symbol=0 anything=0");
    assert_eq!(
        resolve_ext_atoms(&c, &[], &[s("symbol"), s("foo")]),
        Ok(Some((2, vec![QV::K(0.0)], vec![Some("foo".to_string())])))
    );
    assert_eq!(
        resolve_ext_atoms(&c, &[], &[s("foo"), f(1.0), f(2.0)]),
        Ok(Some((
            4,
            vec![QV::K(0.0), QV::K(1.0), QV::K(2.0)],
            vec![Some("foo".to_string()), None, None]
        )))
    );
    assert_eq!(
        resolve_ext_atoms(&c, &[], &[s("foo")]),
        Ok(Some((4, vec![QV::K(0.0)], vec![Some("foo".to_string())])))
    );
    // a method's own selector and the float messages call as before, with no name
    assert_eq!(
        resolve_ext_atoms(&c, &[], &[s("bang1")]),
        Ok(Some((5, Vec::new(), Vec::new())))
    );
    assert_eq!(
        resolve_ext_atoms(&c, &[], &[f(3.0)]),
        Ok(Some((1, vec![QV::K(3.0)], Vec::new())))
    );
    // `symbol` of no atom: the empty symbol, as Pd calls the slot with `&s_`
    assert_eq!(
        resolve_ext_atoms(&c, &[], &[s("symbol")]),
        Ok(Some((2, vec![QV::K(0.0)], vec![Some(String::new())])))
    );
    for msg in [
        vec![s("foo"), s("bar")],
        vec![s("symbol"), f(1.0)],
        vec![s("symbol"), s("a"), s("b")],
        vec![s("symbol"), QAtom::Id(QV::K(1.0))],
        vec![s("foo"), QAtom::Id(QV::K(1.0))],
    ] {
        assert_eq!(
            resolve_ext_atoms(&c, &[], &msg),
            Err(PD_EXT_MSG_REFUSAL),
            "{:?}",
            msg
        );
    }
    let plain = onebang("");
    for msg in [
        vec![s("symbol"), s("foo")],
        vec![s("foo"), f(1.0), f(2.0)],
        vec![s("foo")],
    ] {
        assert_eq!(
            resolve_ext_atoms(&plain, &[], &msg),
            Err(PD_EXT_MSG_REFUSAL),
            "{:?}",
            msg
        );
    }
    // the `symbol` slot alone: an `anything` message keeps the refusal
    let sym_only = onebang("symbol=0");
    assert_eq!(
        resolve_ext_atoms(&sym_only, &[], &[s("foo")]),
        Err(PD_EXT_MSG_REFUSAL)
    );
}

/// ELSE's `float2bits` descriptor (its `outshapes` line, format 16) and `pfxf2bn`, the same class whose `split` sends
/// a name it makes (an `n` atom), registered from a directory of their own (once per process).
fn float2bits_classes() {
    static DONE: std::sync::Once = std::sync::Once::new();
    DONE.call_once(|| {
        let d = std::env::temp_dir().join(format!("pdlang_ext_q_f2b_{}", std::process::id()));
        std::fs::create_dir_all(&d).expect("temp dir");
        let text = "format             16\nclass              float2bits\nsetup              float2bits_setup\n\
                    library            test\npd                 0.56-5 f009fd8d  extrt 1\n\
                    creation           A_DEFFLOAT\ninlets             c c:float\noutlets            c:anything\n\
                    methods            bang float split() set(F)\nsize               80\nheap_ctor          const 0\n\
                    heap_msg           0\nclocks             0\nalloc_in_perform   no\nemits_from_perform no\n\
                    variadic           none\nsends              bang=0:1 float=0:1 split=0:3 set=none\n\
                    outshapes          0=list:f32,mantissa:f23,exponent:f8,sign:f1\n";
        std::fs::write(d.join("float2bits.desc"), text).expect("write");
        let made = text
            .replace("float2bits", "pfxf2bn")
            .replace("sign:f1", "sign:n1");
        std::fs::write(d.join("pfxf2bn.desc"), made).expect("write");
        ExtClass::load_ext_path(&[d.to_string_lossy().to_string()], &["float2bits", "pfxf2bn"])
            .expect("loads");
    });
}

/// float2bits run as its C runs (ELSE's `float2bits.c`): a float stores and sends the 32 bits as a `list`, `split`
/// sends `mantissa` 23, `exponent` 8 and `sign` 1, `set` and inlet 1 store, each message with its selector.
struct F2b {
    f: Vec<f32>,
}

impl F2b {
    fn bits(&self, inst: u32) -> Vec<f32> {
        let u = self.f[inst as usize].to_bits();
        (0..32).map(|i| ((u >> (31 - i)) & 1) as f32).collect()
    }
}

impl ExtHost for F2b {
    fn call(&mut self, _inst: u32, _method: u32, _args: &[f32]) -> Vec<(u32, Vec<f32>)> {
        panic!("a call with an arm of a selector runs on call_sel")
    }

    fn call_sel(
        &mut self,
        inst: u32,
        method: u32,
        args: &[f32],
        _syms: &[Option<String>],
    ) -> Vec<(u32, Option<String>, Vec<f32>)> {
        let sel = |s: &str| Some(s.to_string());
        match method {
            0 => vec![(0, sel("list"), self.bits(inst))],
            1 => {
                self.f[inst as usize] = args[0];
                vec![(0, sel("list"), self.bits(inst))]
            }
            5 => {
                let b = self.bits(inst);
                vec![
                    (0, sel("mantissa"), b[9..].to_vec()),
                    (0, sel("exponent"), b[1..9].to_vec()),
                    (0, sel("sign"), b[..1].to_vec()),
                ]
            }
            6 => {
                self.f[inst as usize] = args[0];
                Vec::new()
            }
            m if m == EXT_INLET_METHOD + 1 => {
                self.f[inst as usize] = args[0];
                Vec::new()
            }
            m => panic!("float2bits has no method {}", m),
        }
    }
}

/// The prints of the reference machine running `q` against float2bits over one tick.
fn f2b_prints(q: &QueuePlan) -> Vec<String> {
    let mut h = F2b { f: vec![0.0; 4] };
    q.run_ext(48000.0, 64, &mut h)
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
            format!("{}: {}", label, v.join(" "))
        })
        .collect()
}

/// The selector of an arm: its constant, `(s)` for the given one ([`QExtSel::Given`]), None for an arm of none.
fn arm_sel(a: &QExtArm) -> Option<&str> {
    a.sel.as_ref().map(|s| match s {
        QExtSel::Const(c) => c.as_str(),
        QExtSel::Given => "(s)",
    })
}

/// `n` floats `0` with a `1` at each of `ones`, as Pd's print shows them.
fn bits_text(n: usize, ones: &[usize]) -> String {
    (0..n)
        .map(|i| if ones.contains(&i) { "1" } else { "0" })
        .collect::<Vec<_>>()
        .join(" ")
}

/// A connection from float2bits' `c:anything` outlet, whose descriptor's `outshapes` line gives its four messages, has
/// an arm per shape on outlet 0, each of its selector (`Some`), bound to its floats: the call of `0.5` and of `split`
/// both carry the four. The reference machine runs the arm whose selector and count the message has, so `[print f2b]`
/// prints Pd's four lines (libpd running ELSE's float2bits.c: the `list` as its floats, `mantissa` 23 zeros, `exponent
/// 0 1 1 1 1 1 1 0`, `sign 0`), and a `[route mantissa exponent sign]` downstream takes each part as it takes a message
/// box's `[mantissa ...(`, the list its reject. In both pd modes.
#[test]
fn float2bits_outlet_has_an_arm_per_shape_with_its_selector() {
    float2bits_classes();
    let one = "#X obj 0 0 loadbang;\n#X msg 0 0 0.5 \\, split;\n#X obj 0 0 float2bits;\n#X obj 0 0 print f2b;\n\
               #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
    let route = "#X obj 0 0 loadbang;\n#X msg 0 0 -2 \\, split;\n#X obj 0 0 float2bits;\n\
                 #X obj 0 0 route mantissa exponent sign;\n#X obj 0 0 print man;\n#X obj 0 0 print exp;\n\
                 #X obj 0 0 print sgn;\n#X obj 0 0 print rej;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                 #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 3 1 5 0;\n#X connect 3 2 6 0;\n\
                 #X connect 3 3 7 0;\n";
    // each arm of a call: its outlet, its selector, its count
    type ShapeArms<'a> = Vec<(usize, Option<&'a str>, u32)>;
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let q =
            queue(&pt(one, mode)).unwrap_or_else(|e| panic!("{:?}: does not lower: {}", mode, e));
        let calls: Vec<(u32, ShapeArms)> = q.targets[0]
            .body
            .iter()
            .filter_map(|s| match s {
                QStmt::ExtCall { method, arms, .. } => Some((
                    *method,
                    arms.iter()
                        .map(|a| (a.outlet.index(), arm_sel(a), a.nfloats))
                        .collect(),
                )),
                _ => None,
            })
            .collect();
        let arms = vec![
            (0, Some("list"), 32),
            (0, Some("mantissa"), 23),
            (0, Some("exponent"), 8),
            (0, Some("sign"), 1),
        ];
        assert_eq!(calls, vec![(1, arms.clone()), (5, arms)], "{:?}", mode);
        assert_eq!(
            f2b_prints(&q),
            vec![
                format!("f2b: {}", bits_text(32, &[2, 3, 4, 5, 6, 7])),
                format!("f2b: mantissa {}", bits_text(23, &[])),
                "f2b: exponent 0 1 1 1 1 1 1 0".to_string(),
                "f2b: sign 0".to_string(),
            ],
            "{:?}",
            mode
        );
        let q = queue(&pt(route, mode)).unwrap_or_else(|e| panic!("{:?}: route: {}", mode, e));
        assert_eq!(
            f2b_prints(&q),
            vec![
                format!("rej: {}", bits_text(32, &[0, 1])),
                format!("man: {}", bits_text(23, &[])),
                "exp: 1 0 0 0 0 0 0 0".to_string(),
                "sgn: 1".to_string(),
            ],
            "{:?}",
            mode
        );
    }
}

/// A shape with a name the class makes (an `n` atom) is refused by name, the run-time symbol pool not built; an outlet
/// with `outshapes` that nothing is connected to builds no arm and refuses nothing.
#[test]
fn an_outshape_with_a_made_symbol_is_refused_by_name() {
    float2bits_classes();
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let wired =
            "#X obj 0 0 loadbang;\n#X msg 0 0 split;\n#X obj 0 0 pfxf2bn;\n#X obj 0 0 print f2b;\n\
                     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
        let e = refusal(&pt(wired, mode));
        assert!(
            e.contains("`pfxf2bn`") && e.contains(PD_EXT_OUTLET_MADE_REFUSAL),
            "{:?}: {}",
            mode,
            e
        );
        let alone = "#X obj 0 0 loadbang;\n#X msg 0 0 split;\n#X obj 0 0 pfxf2bn;\n\
                     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
        let q = queue(&pt(alone, mode)).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        assert_eq!(ext_calls_of(&q), vec![(5, vec![])], "{:?}", mode);
    }
}

/// ELSE's `symbol2any` descriptor (pdlang-else's `descriptors/symbol2any.desc`: format 17, its `symatoms` line and
/// its `outshapes` line, whose outlet sends a bang or the name it was given as the selector), registered from a
/// directory of its own (once per process).
fn symbol2any_class() {
    static DONE: std::sync::Once = std::sync::Once::new();
    DONE.call_once(|| {
        let d = std::env::temp_dir().join(format!("pdlang_ext_q_s2a_{}", std::process::id()));
        std::fs::create_dir_all(&d).expect("temp dir");
        let text = "format             17\nclass              symbol2any\nsetup              symbol2any_setup\n\
                    library            test\npd                 0.56-5 f009fd8d  extrt 1\n\
                    creation           (none)\ninlets             c\noutlets            c:anything\n\
                    methods            bang symbol\nsize               80\nheap_ctor          const 256\n\
                    heap_msg           256\nclocks             0\nalloc_in_perform   no\nemits_from_perform no\n\
                    variadic           none\nsends              bang=0:1 symbol=0:1\nsymatoms           symbol=0\n\
                    outshapes          0=bang:-,(s):-\n";
        std::fs::write(d.join("symbol2any.desc"), text).expect("write");
        ExtClass::load_ext_path(&[d.to_string_lossy().to_string()], &["symbol2any"])
            .expect("loads");
    });
}

/// symbol2any run as its C runs (ELSE's `symbol2any.c`): a bang, and the empty symbol, send a bang; a name sends
/// itself as the selector of no atom (`outlet_anything(name, 0)`; the names the plan admits are none `strtod` reads).
struct S2a;

impl ExtHost for S2a {
    fn call(&mut self, _inst: u32, _method: u32, _args: &[f32]) -> Vec<(u32, Vec<f32>)> {
        panic!("a call with an arm of a selector runs on call_sel")
    }

    fn call_sel(
        &mut self,
        _inst: u32,
        method: u32,
        _args: &[f32],
        syms: &[Option<String>],
    ) -> Vec<(u32, Option<String>, Vec<f32>)> {
        let bang = vec![(0, Some("bang".to_string()), Vec::new())];
        match (method, syms.first()) {
            (0, _) => bang,
            (2, Some(Some(s))) if !s.is_empty() => vec![(0, Some(s.clone()), Vec::new())],
            (2, _) => bang,
            m => panic!("symbol2any has no call {:?}", m),
        }
    }
}

/// The prints of the reference machine running `q` against symbol2any over one tick.
fn s2a_prints(q: &QueuePlan) -> Vec<String> {
    q.run_ext(48000.0, 64, &mut S2a)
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
            format!("{}: {}", label, v.join(" "))
        })
        .collect()
}

/// `[loadbang] -> [msg] -> [symbol2any] -> <downstream>`: the patch text of `msg` into symbol2any, its outlet into
/// box 3, the first of `down` (boxes and their connections).
fn s2a_patch(msg: &str, down: &str) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X obj 0 0 symbol2any;\n{}#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 2 0 3 0;\n",
        msg, down
    )
}

/// A connection from symbol2any's outlet, whose `outshapes` entry gives a bang and the given selector (`(s):-`), has
/// an arm of each: the constant `bang` and the given one ([`QExtSel::Given`]), and the plan's symbol table holds the
/// names the box is sent. The reference machine runs the given arm with the name's id as the selector, so `[print
/// s2a]` prints `foo` as Pd prints `[foo(`, a `[route foo bar]` downstream takes `foo` and `bar` and rejects `baz`, and
/// `[t a a]` sends `foo` on from both outlets, right first. In both pd modes.
#[test]
fn symbol2any_sends_the_name_it_is_given_as_the_selector() {
    symbol2any_class();
    let print = "#X obj 0 0 print s2a;\n";
    let route = "#X obj 0 0 route foo bar;\n#X obj 0 0 print foo;\n#X obj 0 0 print bar;\n\
                 #X obj 0 0 print rej;\n#X connect 3 0 4 0;\n#X connect 3 1 5 0;\n#X connect 3 2 6 0;\n";
    let tee = "#X obj 0 0 t a a;\n#X obj 0 0 print left;\n#X obj 0 0 print right;\n\
               #X connect 3 0 4 0;\n#X connect 3 1 5 0;\n";
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let q = queue(&pt(&s2a_patch("symbol foo \\, bang", print), mode))
            .unwrap_or_else(|e| panic!("{:?}: does not lower: {}", mode, e));
        // each arm of a call: its outlet, its selector, its count
        type ShapeArms<'a> = Vec<(usize, Option<&'a str>, u32)>;
        let calls: Vec<(u32, ShapeArms)> = q.targets[0]
            .body
            .iter()
            .filter_map(|s| match s {
                QStmt::ExtCall { method, arms, .. } => Some((
                    *method,
                    arms.iter()
                        .map(|a| (a.outlet.index(), arm_sel(a), a.nfloats))
                        .collect(),
                )),
                _ => None,
            })
            .collect();
        let arms = vec![(0, Some("bang"), 0), (0, Some("(s)"), 0)];
        assert_eq!(calls, vec![(2, arms.clone()), (0, arms)], "{:?}", mode);
        assert!(
            q.syms.iter().any(|s| s == "foo"),
            "{:?}: {:?}",
            mode,
            q.syms
        );
        assert_eq!(s2a_prints(&q), vec!["s2a: foo", "s2a: bang"], "{:?}", mode);
        let q = queue(&pt(
            &s2a_patch("symbol baz \\, symbol foo \\, symbol bar", route),
            mode,
        ))
        .unwrap_or_else(|e| panic!("{:?}: route: {}", mode, e));
        assert_eq!(
            s2a_prints(&q),
            vec!["rej: baz", "foo: bang", "bar: bang"],
            "{:?}",
            mode
        );
        let q = queue(&pt(&s2a_patch("symbol foo", tee), mode))
            .unwrap_or_else(|e| panic!("{:?}: t: {}", mode, e));
        assert_eq!(
            s2a_prints(&q),
            vec!["right: foo", "left: foo"],
            "{:?}",
            mode
        );
    }
}

/// The empty symbol (`[symbol(`, no atom) calls symbol2any's `symbol` with the empty name, which sends a bang.
#[test]
fn symbol2any_sends_a_bang_for_the_empty_symbol() {
    symbol2any_class();
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let q = queue(&pt(
            &s2a_patch("symbol \\, bang", "#X obj 0 0 print s2a;\n"),
            mode,
        ))
        .unwrap_or_else(|e| panic!("{:?}: does not lower: {}", mode, e));
        assert_eq!(s2a_prints(&q), vec!["s2a: bang", "s2a: bang"], "{:?}", mode);
    }
}

/// A name symbol2any's echo would send on but the plan cannot (one Pd's message text would not read back as that
/// selector, a selector Pd files in a slot of its own, one `strtod` reads as a float, which the C sends as a float) is
/// refused by name, as a symbol the class makes: a space, `float`, `inf`, `1x`; a name past the class's `heap_msg`
/// too (the copy the C makes). A name of letters, digits, `_`, `-` and `.` is sent on.
#[test]
fn symbol2any_refuses_a_name_its_echo_cannot_send() {
    symbol2any_class();
    let print = "#X obj 0 0 print s2a;\n";
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let long = "a".repeat(255);
        let longer = "a".repeat(256);
        for name in ["foo\\ 1", "float", "inf", "NaN", "1x", "list", &longer] {
            let e = refusal(&pt(&s2a_patch(&format!("symbol {}", name), print), mode));
            assert!(
                e.contains("`symbol2any`") && e.contains(PD_EXT_OUTLET_MADE_REFUSAL),
                "{:?}: {}: {}",
                mode,
                name,
                e
            );
        }
        for name in ["a_b-c.d", "_x", &long] {
            let q = queue(&pt(&s2a_patch(&format!("symbol {}", name), print), mode))
                .unwrap_or_else(|e| panic!("{:?}: {}: {}", mode, name, e));
            assert_eq!(s2a_prints(&q), vec![format!("s2a: {}", name)], "{:?}", mode);
        }
    }
}

/// `pfxlsp`: ELSE's `listspread` descriptor (pdlang-else's `descriptors/listspread.desc`: its lines, its `outshapes`
/// line and its row at 3, whose three outlets each send a float or a bang), registered from a directory of its own
/// (once per process).
fn listspread_class() {
    static DONE: std::sync::Once = std::sync::Once::new();
    DONE.call_once(|| {
        let d = std::env::temp_dir().join(format!("pdlang_ext_q_lsp_{}", std::process::id()));
        std::fs::create_dir_all(&d).expect("temp dir");
        let text = "format             16\nclass              pfxlsp\nsetup              pfxlsp_setup\n\
                    library            test\npd                 0.56-5 f009fd8d  extrt 1\n\
                    creation           A_DEFFLOAT\ninlets             c\noutlets            c:anything c:anything\n\
                    methods            list\nsize               64\nheap_ctor          const 80\n\
                    heap_msg           0\nclocks             0\nalloc_in_perform   no\nemits_from_perform no\n\
                    variadic           none\nsends              list=0:1,1:1\n\
                    letvalues          arg0=<1,2..<3\n\
                    letshapes          arg0=3..<4 in c out c:anything c:anything c:anything heap 96 sends \
                    list=0:1,1:1,2:1 outshapes 0=float:f1,bang:- 1=float:f1,bang:- 2=bang:-,float:f1\n\
                    outshapes          0=float:f1,bang:- 1=bang:-,float:f1\n";
        std::fs::write(d.join("pfxlsp.desc"), text).expect("write");
        ExtClass::load_ext_path(&[d.to_string_lossy().to_string()], &["pfxlsp"]).expect("loads");
    });
}

/// listspread run as its C runs (ELSE's `listspread.c`, `listspread_list`), `n` outlets: a list of one atom bangs the
/// outlet it names (clipped to 1..n), a longer one sends its atoms past the first as floats from that outlet on, right
/// to left, the atoms past the last outlet dropped.
struct Lsp {
    n: usize,
}

impl ExtHost for Lsp {
    fn call(&mut self, _inst: u32, _method: u32, _args: &[f32]) -> Vec<(u32, Vec<f32>)> {
        panic!("a call with an arm of a selector runs on call_sel")
    }

    fn call_sel(
        &mut self,
        _inst: u32,
        _method: u32,
        args: &[f32],
        _syms: &[Option<String>],
    ) -> Vec<(u32, Option<String>, Vec<f32>)> {
        let Some(first) = args.first() else {
            return Vec::new();
        };
        let ndx = (*first as i32).clamp(1, self.n as i32) as usize - 1;
        if args.len() == 1 {
            return vec![(ndx as u32, Some("bang".to_string()), Vec::new())];
        }
        let mut out: Vec<(u32, Option<String>, Vec<f32>)> = args[1..]
            .iter()
            .enumerate()
            .filter(|(k, _)| ndx + k < self.n)
            .map(|(k, v)| ((ndx + k) as u32, Some("float".to_string()), vec![*v]))
            .collect();
        out.reverse();
        out
    }
}

/// A `pfxlsp 3` box takes its row's `outshapes`: each of its three outlets, wired, has an arm per shape of the row
/// (`float:f1`, `bang:-`), outlet 2 included, which the class's own line does not have. The reference machine prints
/// Pd's trace of the probe (libpd running ELSE's `listspread.c`: `2`, `1 5 6` and `2 9 8 7` into `[listspread 3]`):
/// `o1: bang`, `o1: 6`, `o0: 5`, `o2: 8`, `o1: 9`. In both pd modes.
#[test]
fn a_listspread_3_box_has_its_rows_arms_on_outlets_0_to_2() {
    listspread_class();
    let p = "#X obj 0 0 loadbang;\n#X msg 0 0 2 \\, 1 5 6 \\, 2 9 8 7;\n#X obj 0 0 pfxlsp 3;\n\
             #X obj 0 0 print o0;\n#X obj 0 0 print o1;\n#X obj 0 0 print o2;\n#X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 1 4 0;\n#X connect 2 2 5 0;\n";
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let q = queue(&pt(p, mode)).unwrap_or_else(|e| panic!("{:?}: does not lower: {}", mode, e));
        let arms: Vec<Vec<(usize, Option<&str>, u32)>> = q.targets[0]
            .body
            .iter()
            .filter_map(|s| match s {
                QStmt::ExtCall { arms, .. } => Some(
                    arms.iter()
                        .map(|a| (a.outlet.index(), arm_sel(a), a.nfloats))
                        .collect(),
                ),
                _ => None,
            })
            .collect();
        let row = vec![
            (0, Some("float"), 1),
            (0, Some("bang"), 0),
            (1, Some("float"), 1),
            (1, Some("bang"), 0),
            (2, Some("bang"), 0),
            (2, Some("float"), 1),
        ];
        assert_eq!(arms, vec![row.clone(), row.clone(), row], "{:?}", mode);
        let prints: Vec<String> = q
            .run_ext(48000.0, 64, &mut Lsp { n: 3 })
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
                format!("{}: {}", label, v.join(" "))
            })
            .collect();
        assert_eq!(
            prints,
            ["o1: bang", "o1: 6", "o0: 5", "o2: 8", "o1: 9"],
            "{:?}",
            mode
        );
    }
}

/// cyclone's `listfunnel` descriptor (pdlang-cyclone's `descriptors/listfunnel.desc`: format 18, a name at every
/// atom of its `list` and `anything` slots, and its outlet's `list <index> <float>` and `list <index> <name>`),
/// registered from a directory of its own (once per process).
fn listfunnel_class() {
    static DONE: std::sync::Once = std::sync::Once::new();
    DONE.call_once(|| {
        let d = std::env::temp_dir().join(format!("pdlang_ext_q_lf_{}", std::process::id()));
        std::fs::create_dir_all(&d).expect("temp dir");
        let text = "format             18\nclass              listfunnel\nsetup              listfunnel_setup\n\
                    library            test\npd                 0.56-5 f009fd8d  extrt 1\n\
                    creation           A_DEFFLOAT\ninlets             c\noutlets            c:list2\n\
                    methods            float symbol list anything offset(f)\nsize               64\n\
                    heap_ctor          const 0\nheap_msg           0\nclocks             0\n\
                    alloc_in_perform   no\nemits_from_perform no\nvariadic           none\n\
                    sends              float=0:1 symbol=0:1 list=0:unbounded anything=0:unbounded offset=none\n\
                    symatoms           symbol=0 list=* anything=*\noutshapes          0=list:f2,list:f1+s1\n";
        std::fs::write(d.join("listfunnel.desc"), text).expect("write");
        ExtClass::load_ext_path(&[d.to_string_lossy().to_string()], &["listfunnel"])
            .expect("loads");
    });
}

/// listfunnel run as its C runs (cyclone's `listfunnel.c`, offset 0): per atom of the call (an `anything`'s
/// selector its atom 0, as the runtime passes it), `list <index> <atom>`, the atom a float or its name.
struct Lf;

impl ExtHost for Lf {
    fn call(&mut self, _inst: u32, _method: u32, _args: &[f32]) -> Vec<(u32, Vec<f32>)> {
        panic!("a call with an arm of a selector runs on call_msg")
    }

    fn call_msg(
        &mut self,
        _inst: u32,
        method: u32,
        args: &[f32],
        syms: &[Option<String>],
    ) -> Vec<crate::control::ExtMsg> {
        assert!(
            (1..=4).contains(&method),
            "listfunnel has no call {}",
            method
        );
        args.iter()
            .enumerate()
            .map(|(i, f)| {
                let name = syms.get(i).cloned().flatten();
                let names = if name.is_some() {
                    vec![None, name]
                } else {
                    Vec::new()
                };
                let x = if names.is_empty() { *f } else { 0.0 };
                (0, Some("list".to_string()), vec![i as f32, x], names)
            })
            .collect()
    }
}

/// The prints of the reference machine running `q` against listfunnel over one tick.
fn lf_prints(q: &QueuePlan) -> Vec<String> {
    q.run_ext(48000.0, 64, &mut Lf)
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
            format!("{}: {}", label, v.join(" "))
        })
        .collect()
}

/// `[loadbang] -> [msg] -> [listfunnel] -> <downstream>`, the first box of `down` box 3.
fn lf_patch(msg: &str, down: &str) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X obj 0 0 listfunnel;\n{}#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 2 0 3 0;\n",
        msg, down
    )
}

/// Each call into listfunnel and its arms: (method, [(selector, atom count, names)]).
type LfCalls = Vec<(u32, Vec<(Option<String>, u32, Vec<Option<String>>)>)>;

fn lf_calls(q: &QueuePlan) -> LfCalls {
    q.targets[0]
        .body
        .iter()
        .filter_map(|s| match s {
            QStmt::ExtCall { method, arms, .. } => Some((
                *method,
                arms.iter()
                    .map(|a| (arm_sel(a).map(str::to_string), a.nfloats, a.syms.clone()))
                    .collect(),
            )),
            _ => None,
        })
        .collect()
}

/// A name at an atom past 0 (`[1 foo 3(`, the `list` slot's `*`) calls listfunnel's `list` method with the name, and
/// its outlet, whose `outshapes` entry gives `list:f2` and `list:f1+s1`, has the `list:f2` arm of floats (no names)
/// and one arm per name of the call for the `s` atom, its name a constant: `[print lf]` prints `lf: 0 1`, `lf: 1
/// foo`, `lf: 2 3` as Pd does, and `[route 0 1 2]` downstream takes each as a message box's `list 1 foo` (`r1: foo`).
/// A call of floats only keeps one arm, of floats. `foo 1 2`, `symbol bar` and `list a 7` reach the `anything`,
/// `symbol` and `list` slots with their names. In both pd modes.
#[test]
fn listfunnel_sends_the_names_it_is_given_as_constants() {
    listfunnel_class();
    let print = "#X obj 0 0 print lf;\n";
    let route = "#X obj 0 0 route 0 1 2;\n#X obj 0 0 print r0;\n#X obj 0 0 print r1;\n#X obj 0 0 print r2;\n\
                 #X connect 3 0 4 0;\n#X connect 3 1 5 0;\n#X connect 3 2 6 0;\n";
    let list = Some("list".to_string());
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let q = queue(&pt(&lf_patch("1 foo 3 \\, 1 2 3", print), mode))
            .unwrap_or_else(|e| panic!("{:?}: does not lower: {}", mode, e));
        let floats = (list.clone(), 2, Vec::new());
        let foo = (list.clone(), 2, vec![None, Some("foo".to_string())]);
        assert_eq!(
            lf_calls(&q),
            vec![(3, vec![floats.clone(), foo]), (3, vec![floats])],
            "{:?}",
            mode
        );
        assert_eq!(
            lf_prints(&q),
            [
                "lf: 0 1",
                "lf: 1 foo",
                "lf: 2 3",
                "lf: 0 1",
                "lf: 1 2",
                "lf: 2 3"
            ],
            "{:?}",
            mode
        );
        let q = queue(&pt(&lf_patch("1 foo 3", route), mode))
            .unwrap_or_else(|e| panic!("{:?}: route: {}", mode, e));
        assert_eq!(lf_prints(&q), ["r0: 1", "r1: foo", "r2: 3"], "{:?}", mode);
        let q = queue(&pt(
            &lf_patch("foo 1 2 \\, symbol bar \\, list a 7", print),
            mode,
        ))
        .unwrap_or_else(|e| panic!("{:?}: slots: {}", mode, e));
        assert_eq!(
            lf_calls(&q).iter().map(|(m, _)| *m).collect::<Vec<_>>(),
            [4, 2, 3],
            "{:?}",
            mode
        );
        assert_eq!(
            lf_prints(&q),
            [
                "lf: 0 foo",
                "lf: 1 1",
                "lf: 2 2",
                "lf: 0 bar",
                "lf: 0 a",
                "lf: 1 7"
            ],
            "{:?}",
            mode
        );
    }
}

/// The names of a call are its arms' on an outlet with `s` atoms: a list of 63 distinct names gives 64 arms (its
/// `list:f2` and one per name) and builds; one of 64 needs 65 and is refused naming the box with
/// [`PD_EXT_ECHO_REFUSAL`]. In both pd modes.
#[test]
fn more_than_64_name_arms_on_an_outlet_are_refused_by_name() {
    listfunnel_class();
    let names = |k: usize| {
        (0..k)
            .map(|i| format!("n{}", i))
            .collect::<Vec<_>>()
            .join(" ")
    };
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let q = queue(&pt(
            &lf_patch(&format!("list {}", names(63)), "#X obj 0 0 print lf;\n"),
            mode,
        ))
        .unwrap_or_else(|e| panic!("{:?}: 63 names: {}", mode, e));
        assert_eq!(lf_calls(&q)[0].1.len(), 64, "{:?}", mode);
        let e = refusal(&pt(
            &lf_patch(&format!("list {}", names(64)), "#X obj 0 0 print lf;\n"),
            mode,
        ));
        assert!(
            e.contains("`listfunnel`") && e.contains(PD_EXT_ECHO_REFUSAL),
            "{:?}: {}",
            mode,
            e
        );
    }
    assert!(PD_EXT_ECHO_REFUSAL.contains(&EXT_ECHO_ARMS_MAX.to_string()));
}

/// A descriptor as ELSE's `break`'s under the class name `class`, with the methods `methods` and, with `line`, its
/// `symatoms` and `echoparts` lines (format 19).
fn break_text(class: &str, methods: &str, line: bool) -> String {
    let (format, lines) = if line {
        (19, "symatoms           anything=*\nechoparts          0\n")
    } else {
        (1, "")
    };
    let lines = if methods.contains("symbol") {
        lines.replace("anything=*", "symbol=0 anything=*")
    } else {
        lines.to_string()
    };
    let sends: Vec<String> = methods
        .split_whitespace()
        .map(|m| format!("{}=0:1", m))
        .collect();
    format!(
        "format             {}\nclass              {}\nsetup              break_setup\nlibrary            test\n\
         pd                 0.56-5 f009fd8d  extrt 1\ncreation           A_DEFSYM\ninlets             c\n\
         outlets            c:list1\nmethods            {}\nsize               64\nheap_ctor          const 0\n\
         heap_msg           0\nclocks             0\nalloc_in_perform   no\nemits_from_perform no\n\
         variadic           none\nsends              {}\n{}",
        format,
        class,
        methods,
        sends.join(" "),
        lines
    )
}

/// ELSE's `break` (pdlang-else's `descriptors/break.desc`), registered once per process, with three classes as it:
/// `brkplain` has neither line, `brkbang` a `bang` method, `brknosym` no `symbol` one.
fn break_class() {
    static DONE: std::sync::Once = std::sync::Once::new();
    DONE.call_once(|| {
        let d = std::env::temp_dir().join(format!("pdlang_ext_q_brk_{}", std::process::id()));
        std::fs::create_dir_all(&d).expect("temp dir");
        let classes = [
            ("break", "float symbol anything", true),
            ("brkplain", "float symbol anything", false),
            ("brkbang", "bang float symbol anything", true),
            ("brknosym", "float anything", true),
        ];
        for (class, methods, line) in classes {
            let text = break_text(class, methods, line);
            std::fs::write(d.join(format!("{}.desc", class)), text).expect("write");
        }
        let names: Vec<&str> = classes.iter().map(|c| c.0).collect();
        ExtClass::load_ext_path(&[d.to_string_lossy().to_string()], &names).expect("loads");
    });
}

/// break run as its C runs (ELSE's `break.c`), its creation symbol `.0` (empty: none, each message passed on whole).
struct Brk(&'static str);

impl ExtHost for Brk {
    fn call(&mut self, _inst: u32, method: u32, args: &[f32]) -> Vec<(u32, Vec<f32>)> {
        assert_eq!(method, 1, "only a float call has no arm of a selector");
        vec![(0, args.to_vec())]
    }

    fn call_msg(
        &mut self,
        _inst: u32,
        method: u32,
        args: &[f32],
        syms: &[Option<String>],
    ) -> Vec<crate::control::ExtMsg> {
        let cuts = |s: &Option<String>| {
            !self.0.is_empty() && s.as_deref().is_some_and(|s| s.starts_with(self.0))
        };
        if method == 2 {
            return vec![if cuts(&syms[0]) {
                (0, syms[0].clone(), Vec::new(), Vec::new())
            } else {
                (0, Some("symbol".to_string()), vec![0.0], syms.to_vec())
            }];
        }
        assert_eq!(method, 4, "break has no call {}", method);
        let mut starts = vec![0];
        starts.extend((1..args.len()).filter(|i| cuts(&syms[*i])));
        let mut out = Vec::new();
        for (k, i) in starts.iter().enumerate() {
            let end = starts.get(k + 1).copied().unwrap_or(args.len());
            // a first part of no atom under `list` is not sent
            if k == 0 && end == 1 && args.len() > 1 && syms[0].as_deref() == Some("list") {
                continue;
            }
            let names = syms[i + 1..end].to_vec();
            let names = if names.iter().any(Option::is_some) {
                names
            } else {
                Vec::new()
            };
            out.push((0, syms[*i].clone(), args[i + 1..end].to_vec(), names));
        }
        out
    }
}

/// `[loadbang] -> [msg] -> [<break_box>] -> [print brk]`.
fn brk_patch(msg: &str, break_box: &str) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X obj 0 0 {};\n#X obj 0 0 print brk;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        msg, break_box
    )
}

/// The prints of the reference machine running `msg` into `[break <sym>]`, each without its label.
fn brk_prints(msg: &str, sym: &'static str, mode: CompatMode) -> Vec<String> {
    let q = queue(&pt(&brk_patch(msg, &format!("break {}", sym)), mode))
        .unwrap_or_else(|e| panic!("{:?}: `{}`: does not lower: {}", mode, msg, e));
    q.run_ext(48000.0, 64, &mut Brk(sym))
        .into_iter()
        .map(|(_, _, atoms)| {
            let v: Vec<String> = atoms
                .iter()
                .map(|a| match a {
                    TVal::F(f) => format!("{}", f),
                    TVal::S(s) => s.clone(),
                    TVal::Bang => "bang".to_string(),
                })
                .collect();
            v.join(" ")
        })
        .collect()
}

/// A call of break has one arm per part of its message, `-a 1 2 -b x 3 -c` ten, each its first atom's constant
/// selector with its names constants; those the class sends print as Pd prints them (the traces of ELSE's C under
/// libpd), under any creation symbol: the cuts, the messages it passes on whole, a bang and a list through Pd's
/// defaults. A float call keeps the one arm of its token. Parts that differ only in their floats are one arm. In both
/// pd modes.
#[test]
fn break_sends_the_parts_of_the_message_it_is_given() {
    break_class();
    let names = |s: &str| -> Vec<Option<String>> {
        s.split_whitespace()
            .map(|w| (w != "f").then(|| w.to_string()))
            .collect()
    };
    let arm = |sel: &str, n: u32, atoms: &str| (Some(sel.to_string()), n, names(atoms));
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let calls = |msg: &str| {
            lf_calls(
                &queue(&pt(&brk_patch(msg, "break -"), mode)).unwrap_or_else(|e| panic!("{}", e)),
            )
        };
        assert_eq!(
            calls("-a 1 2 -b x 3 -c"),
            vec![(
                4,
                vec![
                    arm("-a", 2, ""),
                    arm("-a", 3, "f f -b"),
                    arm("-a", 5, "f f -b x f"),
                    arm("-a", 6, "f f -b x f -c"),
                    arm("-b", 0, ""),
                    arm("-b", 2, "x f"),
                    arm("-b", 3, "x f -c"),
                    arm("x", 1, ""),
                    arm("x", 2, "f -c"),
                    arm("-c", 0, ""),
                ]
            )],
            "{:?}",
            mode
        );
        assert_eq!(
            calls("-a 1 -a 2"),
            vec![(4, vec![arm("-a", 1, ""), arm("-a", 3, "f -a f")])],
            "{:?}",
            mode
        );
        assert_eq!(calls("5"), vec![(1, vec![(None, 1, Vec::new())])]);
        for (sym, msg, want) in [
            ("-", "-a 1 2 -b x 3 -c", &["-a 1 2", "-b x 3", "-c"][..]),
            ("-", "foo 1 -b 2", &["foo 1", "-b 2"]),
            ("-", "foo -b", &["foo", "-b"]),
            ("-", "1 2 -b 3", &["1 2", "-b 3"]),
            ("-", "list -b 3", &["-b 3"]),
            ("-", "-a", &["-a"]),
            ("-", "symbol -x", &["-x"]),
            ("-", "symbol foo", &["symbol foo"]),
            ("-", "list foo", &["symbol foo"]),
            ("-", "5", &["5"]),
            ("-", "bang", &["bang"]),
            ("", "-a 1 2 -b x 3 -c", &["-a 1 2 -b x 3 -c"]),
            ("", "1 2 -b", &["1 2 -b"]),
            ("s", "a 1 symbol x 2 s 3", &["a 1", "symbol x", "s 3"]),
        ] {
            assert_eq!(brk_prints(msg, sym, mode), want, "{:?}: `{}`", mode, msg);
        }
    }
}

/// Pd's defaults hand a bang and a list to the `anything` method of a class with no `bang` / `list` one, under `bang`
/// and `list`, where the descriptor admits a name as that slot's selector: a bang method takes the bang and the empty
/// list, a float method the list of one float, a `symbol` method the list of one name (else `anything`). A run-time
/// symbol, and a class with no `symatoms` line, keep the refusal.
#[test]
fn a_bang_and_a_list_reach_the_anything_method_by_pds_defaults() {
    use super::resolve_ext_atoms;
    break_class();
    let f = |x: f32| QAtom::F(QV::K(x));
    let s = |t: &str| QAtom::Sym(t.to_string());
    let name = |t: &str| Some(t.to_string());
    let any = |args: &[f32], syms: Vec<Option<String>>| {
        Ok(Some((4, args.iter().map(|x| QV::K(*x)).collect(), syms)))
    };
    let of = |class: &str, msg: &[QAtom]| {
        resolve_ext_atoms(ext_class(class).expect("described"), &[], msg)
    };
    assert_eq!(of("break", &[QAtom::Bang]), any(&[0.0], vec![name("bang")]));
    assert_eq!(of("break", &[s("bang")]), any(&[0.0], vec![name("bang")]));
    assert_eq!(of("break", &[s("list")]), any(&[0.0], vec![name("list")]));
    for msg in [vec![f(1.0), f(2.0)], vec![s("list"), f(1.0), f(2.0)]] {
        assert_eq!(
            of("break", &msg),
            any(&[0.0, 1.0, 2.0], vec![name("list"), None, None])
        );
    }
    assert_eq!(
        of("break", &[f(1.0), s("-b")]),
        any(&[0.0, 1.0, 0.0], vec![name("list"), None, name("-b")])
    );
    assert_eq!(
        of("break", &[s("list"), f(3.0)]),
        Ok(Some((1, vec![QV::K(3.0)], Vec::new())))
    );
    assert_eq!(
        of("break", &[s("list"), s("foo")]),
        Ok(Some((2, vec![QV::K(0.0)], vec![name("foo")])))
    );
    assert_eq!(
        of("brknosym", &[s("list"), s("foo")]),
        any(&[0.0, 0.0], vec![name("list"), name("foo")])
    );
    for msg in [QAtom::Bang, s("list")] {
        assert_eq!(of("brkbang", &[msg]), Ok(Some((0, Vec::new(), Vec::new()))));
    }
    assert_eq!(
        of("break", &[f(1.0), QAtom::Id(QV::L(0))]),
        Err(PD_EXT_MSG_REFUSAL)
    );
    for msg in [vec![QAtom::Bang], vec![f(1.0), f(2.0)], vec![s("foo")]] {
        assert_eq!(of("brkplain", &msg), Err(PD_EXT_MSG_REFUSAL), "{:?}", msg);
    }
}

/// An outlet of parts past its bounds is refused naming the box with [`PD_EXT_ECHO_REFUSAL`]: nine distinct names past
/// the selector give 55 arms and build, ten need 66; and a part of 64 atoms builds where one of 65, which the outlet
/// hook clips, does not. In both pd modes.
#[test]
fn a_message_of_too_many_or_too_long_parts_is_refused_by_name() {
    break_class();
    let named = |k: usize| {
        let v: Vec<String> = (0..k).map(|i| format!("n{}", i)).collect();
        format!("z {}", v.join(" "))
    };
    let long = |k: usize| format!("z{}", " 1".repeat(k));
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        for (msg, arms) in [(named(9), 55), (long(64), 1)] {
            let q = queue(&pt(&brk_patch(&msg, "break -"), mode))
                .unwrap_or_else(|e| panic!("{:?}: `{}`: {}", mode, msg, e));
            assert_eq!(lf_calls(&q)[0].1.len(), arms, "{:?}: `{}`", mode, msg);
        }
        for msg in [named(10), long(65)] {
            let e = refusal(&pt(&brk_patch(&msg, "break -"), mode));
            assert!(
                e.contains("`break`") && e.contains(PD_EXT_ECHO_REFUSAL),
                "{:?}: {}",
                mode,
                e
            );
        }
    }
}

/// A descriptor as ELSE's `hot`'s under the class name `class`, with its `symatoms` and `stored` lines when `line`.
fn hot_text(class: &str, line: bool) -> String {
    let (format, lines) = if line {
        (
            20,
            "symatoms           list=* anything=* set=*\nstored             call *=* set zero\n",
        )
    } else {
        (1, "")
    };
    format!(
        "format             {}\nclass              {}\nsetup              hot_setup\nlibrary            test\n\
         pd                 0.56-5 f009fd8d  extrt 1\ncreation           A_DEFFLOAT\ninlets             c c\n\
         outlets            c:list1 c:list1\nmethods            list anything set(g)\nsize               80\n\
         heap_ctor          const 4352\nheap_msg           0\nclocks             0\nalloc_in_perform   no\n\
         emits_from_perform no\nvariadic           none\nproxy_inlets       1=_hot_proxy:list,anything,set(g)\n\
         sends              list=0:1,1:1 anything=0:1,1:1 set=none 1:list=0:1,1:1 1:anything=0:1,1:1 1:set=none\n{}",
        format, class, lines
    )
}

/// ELSE's `hot` and `limit` (pdlang-else's `descriptors/`), and `hotplain`, hot without the `stored` line, registered
/// once per process.
fn stored_classes() {
    static DONE: std::sync::Once = std::sync::Once::new();
    DONE.call_once(|| {
        let d = std::env::temp_dir().join(format!("pdlang_ext_q_hot_{}", std::process::id()));
        std::fs::create_dir_all(&d).expect("temp dir");
        let limit = "format             20\nclass              limit\nsetup              limit_setup\n\
                     library            test\npd                 0.56-5 f009fd8d  extrt 1\n\
                     creation           A_DEFFLOAT A_DEFFLOAT\ninlets             c c:float\noutlets            c:anything\n\
                     methods            bang float symbol list anything\nsize               128\n\
                     heap_ctor          const 528\nheap_msg           1024\nclocks             1\n\
                     alloc_in_perform   no\nemits_from_perform no\nvariadic           none\n\
                     sends              bang=0:1 float=0:1 symbol=0:1 list=0:1 anything=0:1\n\
                     symatoms           symbol=0 list=* anything=*\nstored             clock 0=0 bang\n";
        for (class, text) in [
            ("hot", hot_text("hot", true)),
            ("hotplain", hot_text("hotplain", false)),
            ("limit", limit.to_string()),
        ] {
            std::fs::write(d.join(format!("{}.desc", class)), text).expect("write");
        }
        ExtClass::load_ext_path(
            &[d.to_string_lossy().to_string()],
            &["hot", "hotplain", "limit"],
        )
        .expect("loads");
    });
}

/// `[loadbang]` into `[<left>(` and `[<right>(` (the right one first, as Pd runs a fan-out made in that order), those
/// into the left and right inlets of `[<class>]`, its outlets into `[print a]` and `[print b]`.
fn hot_patch(class: &str, left: &str, right: &str) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X msg 0 0 {};\n#X obj 0 0 {};\n#X obj 0 0 print a;\n\
         #X obj 0 0 print b;\n#X connect 0 0 2 0;\n#X connect 0 0 1 0;\n#X connect 1 0 3 0;\n#X connect 2 0 3 1;\n\
         #X connect 3 0 4 0;\n#X connect 3 1 5 0;\n",
        left, right, class
    )
}

/// hot run as its C runs (ELSE's `hot.c`): each inlet keeps its last message, and every message but `set` sends what
/// the inlets keep, the last first.
#[derive(Default)]
struct Hot([Option<HotKept>; 2]);

/// A message an inlet of [`Hot`] keeps: its selector, its floats and its names.
type HotKept = (String, Vec<f32>, Vec<Option<String>>);

impl ExtHost for Hot {
    fn call(&mut self, inst: u32, method: u32, args: &[f32]) -> Vec<(u32, Vec<f32>)> {
        self.call_msg(inst, method, args, &[])
            .into_iter()
            .map(|m| (m.0, m.2))
            .collect()
    }

    fn call_msg(
        &mut self,
        _inst: u32,
        method: u32,
        args: &[f32],
        syms: &[Option<String>],
    ) -> Vec<crate::control::ExtMsg> {
        // the right inlet's messages are the calls of its proxy's methods
        let (inlet, method) = if method >= EXT_INLET_METHOD {
            (1, ((method - EXT_INLET_METHOD) >> EXT_PROXY_SHIFT) - 1)
        } else {
            (0, method)
        };
        let mut syms = syms.to_vec();
        syms.resize(args.len(), None);
        let msg = match (method, args.len()) {
            (3, 1) if syms[0].is_none() => Some(("float".to_string(), args.to_vec(), syms)),
            (3, 0) => None,
            (3, _) => Some(("list".to_string(), args.to_vec(), syms)),
            (4, _) => Some((
                syms[0].clone().expect("a selector"),
                args[1..].to_vec(),
                syms[1..].to_vec(),
            )),
            _ => panic!("hot has no call {}", method),
        };
        if msg.is_some() {
            self.0[inlet] = msg;
        }
        (0..2)
            .rev()
            .map(|o| {
                let (sel, f, s) =
                    self.0[o]
                        .clone()
                        .unwrap_or(("float".to_string(), vec![0.0], vec![None]));
                let s = if s.iter().any(Option::is_some) {
                    s
                } else {
                    Vec::new()
                };
                (o as u32, Some(sel), f, s)
            })
            .collect()
    }
}

/// An arm of a call: its selector, atom count and names.
type ArmRow = (Option<String>, u32, Vec<Option<String>>);

/// The arms of outlet `outlet` of every call of an external in the plan.
fn outlet_arms(q: &QueuePlan, outlet: usize) -> Vec<Vec<ArmRow>> {
    q.targets
        .iter()
        .flat_map(|t| &t.body)
        .filter_map(|s| match s {
            QStmt::ExtCall { arms, .. } => Some(
                arms.iter()
                    .filter(|a| a.outlet == OutletIdx::new(outlet))
                    .map(|a| (arm_sel(a).map(str::to_string), a.nfloats, a.syms.clone()))
                    .collect(),
            ),
            _ => None,
        })
        .collect()
}

/// Every call of `hot` has, on each outlet, one arm per message the outlet's inlet can keep, whichever inlet the call
/// is into: the left inlet's own (the float 0 of an inlet that kept nothing among them) on outlet 0, the right one's
/// on outlet 1. An outlet whose messages are all floats and lists of floats has the arms of their counts, with no
/// selector. The reference machine prints what ELSE's C prints under libpd. In both pd modes.
#[test]
fn a_stored_class_sends_what_each_inlet_kept() {
    stored_classes();
    let names = |s: &str| -> Vec<Option<String>> {
        s.split_whitespace()
            .map(|w| (w != "f").then(|| w.to_string()))
            .collect()
    };
    let arm = |sel: &str, n: u32, atoms: &str| (Some(sel.to_string()), n, names(atoms));
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let q = queue(&pt(&hot_patch("hot", "foo x 1 \\, 2", "3 4"), mode))
            .unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        let left = outlet_arms(&q, 0);
        assert_eq!(left.len(), 3, "{:?}: three calls", mode);
        for arms in &left {
            assert_eq!(arms.len(), 2, "{:?}: {:?}", mode, arms);
            assert!(arms.contains(&arm("float", 1, "")), "{:?}", arms);
            assert!(arms.contains(&arm("foo", 2, "x f")), "{:?}", arms);
        }
        for arms in outlet_arms(&q, 1) {
            assert_eq!(arms.len(), 2, "{:?}: {:?}", mode, arms);
            assert!(arms.contains(&(None, 1, Vec::new())), "{:?}", arms);
            assert!(arms.contains(&(None, 2, Vec::new())), "{:?}", arms);
        }
        let prints: Vec<String> = q
            .run_ext(48000.0, 64, &mut Hot::default())
            .into_iter()
            .map(|(_, label, atoms)| {
                let v = atoms.iter().map(|a| match a {
                    TVal::F(f) => format!(" {}", f),
                    TVal::S(s) => format!(" {}", s),
                    TVal::Bang => " bang".to_string(),
                });
                format!("{}:{}", label, v.collect::<String>())
            })
            .collect();
        assert_eq!(
            prints,
            ["b: 3 4", "a: 0", "b: 3 4", "a: foo x 1", "b: 3 4", "a: 2"],
            "{:?}",
            mode
        );
    }
}

/// A message an inlet of a `stored` class can get but the build cannot list, a name made from a number, is refused by
/// name; the same patch into a class without the line keeps the refusal of a message with a name, and its float calls
/// have the arms of their outlets' tokens.
#[test]
fn a_message_the_build_cannot_list_into_a_stored_class_is_refused() {
    stored_classes();
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let text = "#X obj 0 0 loadbang;\n#X msg 0 0 3;\n#X msg 0 0 tone\\$1;\n#X obj 0 0 hot;\n#X obj 0 0 print a;\n\
                    #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n";
        let e = queue(&pt(text, mode)).map(|_| ()).unwrap_err();
        assert!(
            e.text().contains("`hot`") && e.text().contains(PD_EXT_STORED_REFUSAL),
            "{:?}: {}",
            mode,
            e
        );
        let e = queue(&pt(&hot_patch("hotplain", "foo x 1", "3"), mode))
            .map(|_| ())
            .unwrap_err();
        assert!(e.text().contains(PD_EXT_MSG_REFUSAL), "{:?}: {}", mode, e);
        let q = queue(&pt(&hot_patch("hotplain", "2", "3"), mode)).expect("lowers");
        for arms in outlet_arms(&q, 0) {
            assert_eq!(arms, vec![(None, 1, Vec::new())], "{:?}", mode);
        }
    }
}

/// An outlet of a `stored` class takes 64 distinct messages, the float 0 of a fresh inlet among them, and one more is
/// refused by name.
#[test]
fn a_stored_class_takes_64_distinct_messages_and_refuses_one_more() {
    stored_classes();
    let names = |k: usize| {
        let v: Vec<String> = (0..k).map(|i| format!("n{}", i)).collect();
        v.join(" \\, ")
    };
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let q = queue(&pt(
            &hot_patch("hot", &names(EXT_ECHO_ARMS_MAX - 1), "3"),
            mode,
        ))
        .unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        assert!(outlet_arms(&q, 0)
            .iter()
            .all(|a| a.len() == EXT_ECHO_ARMS_MAX));
        let e = queue(&pt(&hot_patch("hot", &names(EXT_ECHO_ARMS_MAX), "3"), mode))
            .map(|_| ())
            .unwrap_err();
        assert!(
            e.text().contains("`hot`") && e.text().contains(PD_EXT_ECHO_REFUSAL),
            "{:?}: {}",
            mode,
            e
        );
    }
}

/// `limit` sends a call's own message or nothing, so a method call has the arm of its message alone; its clock sends
/// what the box kept, so the clock's firing has an arm for each message into the box, a bang among them.
#[test]
fn a_class_that_keeps_for_its_clock_has_the_union_on_the_clock_alone() {
    stored_classes();
    let text = "#X obj 0 0 loadbang;\n#X msg 0 0 1 \\, foo x \\, bang;\n#X obj 0 0 limit 100;\n#X obj 0 0 print l;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
    let sel = |arms: &[ArmRow]| -> Vec<Option<String>> {
        let mut v: Vec<_> = arms.iter().map(|a| a.0.clone()).collect();
        v.sort();
        v
    };
    let some = |s: &str| Some(s.to_string());
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let q = queue(&pt(text, mode)).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        let mut calls = 0;
        for (method, arms) in q
            .targets
            .iter()
            .flat_map(|t| &t.body)
            .filter_map(|s| match s {
                QStmt::ExtCall { method, arms, .. } => Some((*method, arms)),
                _ => None,
            })
        {
            let arms: Vec<_> = arms
                .iter()
                .map(|a| (arm_sel(a).map(str::to_string), a.nfloats, a.syms.clone()))
                .collect();
            calls += 1;
            let want = match method {
                0 => vec![some("bang")],
                1 => vec![None],
                4 => vec![some("foo")],
                _ => vec![some("bang"), some("float"), some("foo")],
            };
            assert_eq!(sel(&arms), want, "{:?}: method {}", mode, method);
        }
        assert_eq!(calls, 4, "{:?}: three calls and the clock's firing", mode);
    }
}

/// Descriptors as ELSE's `robin` and `changed` (pdlang-else's `descriptors/`), registered once per process: `robin` and
/// `changed` with their `echoparts` and `stored` lines, `robparts` with the outlets' parts not whole, `robplain` and
/// `chgplain` with no such line.
fn echo_classes() {
    static DONE: std::sync::Once = std::sync::Once::new();
    DONE.call_once(|| {
        let d = std::env::temp_dir().join(format!("pdlang_ext_q_echo_{}", std::process::id()));
        std::fs::create_dir_all(&d).expect("temp dir");
        let head = |class: &str, setup: &str, creation: &str, lets: &str| {
            format!(
                "class              {}\nsetup              {}_setup\nlibrary            test\n\
                 pd                 0.56-5 f009fd8d  extrt 1\ncreation           {}\n{}size               64\n\
                 heap_ctor          const 16\nheap_msg           0\nclocks             0\nalloc_in_perform   no\n\
                 emits_from_perform no\nvariadic           none\n",
                class, setup, creation, lets
            )
        };
        let robin = "sends              anything=0:1 set=none\nletvalues          arg0=<2\n\
                     letshapes          arg0=3..<4 in c out c:list1 c:list1 c:list1 heap 32 sends \
                     anything=0:1,1:1,2:1 set=none\n";
        let changed = "proxy_inlets       1=changed\\x20proxy:anything\n\
                       sends              bang=0:1 anything=0:1,1:1 1:anything=none\n";
        let classes = [
            ("robin", "symatoms           anything=*\nechoparts          * whole\n"),
            ("robparts", "symatoms           anything=*\nechoparts          *\n"),
            ("robplain", ""),
            (
                "changed",
                "symatoms           anything=*\nechoparts          1 whole\n\
                 stored             bang 0=0,0=1 args\n",
            ),
            ("chgplain", ""),
        ];
        for (class, lines) in classes {
            let format = if lines.is_empty() { 12 } else { 21 };
            let body = if class.starts_with("rob") {
                let lets = "inlets             c\noutlets            c:list1\nmethods            anything set(f)\n";
                head(class, "robin", "A_DEFFLOAT", lets) + robin
            } else {
                let lets = "inlets             c c\noutlets            c:list1 c:anything\n\
                            methods            bang anything\n";
                head(class, "changed", "A_GIMME", lets) + changed
            };
            let text = format!("format             {}\n{}{}", format, body, lines);
            std::fs::write(d.join(format!("{}.desc", class)), text).expect("write");
        }
        let names: Vec<&str> = classes.iter().map(|c| c.0).collect();
        ExtClass::load_ext_path(&[d.to_string_lossy().to_string()], &names).expect("loads");
    });
}

/// `robin` or `changed` run as their C runs (ELSE's `robin.c`, `changed.c`).
enum Echo {
    /// The outlets of the box and the next to send.
    Robin(usize, usize),
    /// The message kept, the one the creation atoms spell at first.
    Changed(HotKept),
}

impl ExtHost for Echo {
    fn call(&mut self, inst: u32, method: u32, args: &[f32]) -> Vec<(u32, Vec<f32>)> {
        self.call_atoms(inst, method, args, &[])
    }

    fn call_atoms(
        &mut self,
        inst: u32,
        method: u32,
        args: &[f32],
        syms: &[Option<String>],
    ) -> Vec<(u32, Vec<f32>)> {
        self.call_msg(inst, method, args, syms)
            .into_iter()
            .map(|m| (m.0, m.2))
            .collect()
    }

    fn call_msg(
        &mut self,
        _inst: u32,
        method: u32,
        args: &[f32],
        syms: &[Option<String>],
    ) -> Vec<crate::control::ExtMsg> {
        let named = |s: &[Option<String>]| {
            if s.iter().any(Option::is_some) {
                s.to_vec()
            } else {
                Vec::new()
            }
        };
        let send = |o: u32, m: &HotKept| vec![(o, Some(m.0.clone()), m.1.clone(), named(&m.2))];
        let (right, slot) = if method >= EXT_INLET_METHOD {
            (true, ((method - EXT_INLET_METHOD) >> EXT_PROXY_SHIFT) - 1)
        } else {
            (false, method)
        };
        if slot == 0 {
            let Echo::Changed(kept) = self else {
                panic!("robin has no `bang` method");
            };
            assert!(!right, "the proxy has no `bang` method");
            return send(0, kept);
        }
        assert_eq!(slot, 4, "neither class has a call {}", method);
        let msg = (
            syms[0].clone().expect("a selector"),
            args[1..].to_vec(),
            syms[1..].to_vec(),
        );
        match self {
            Echo::Robin(n, at) => {
                let o = *at;
                *at = (o + 1) % *n;
                send(o as u32, &msg)
            }
            Echo::Changed(kept) => {
                let same = *kept == msg;
                *kept = msg;
                if right {
                    return Vec::new();
                }
                send(same as u32, kept)
            }
        }
    }
}

/// The prints of the reference machine running `q` against `host`, `<label>: <atoms>`.
fn echo_prints(q: &QueuePlan, mut host: Echo) -> Vec<String> {
    q.run_ext(48000.0, 64, &mut host)
        .into_iter()
        .map(|(_, label, atoms)| {
            let v = atoms.iter().map(|a| match a {
                TVal::F(f) => format!(" {}", f),
                TVal::S(s) => format!(" {}", s),
                TVal::Bang => " bang".to_string(),
            });
            format!("{}:{}", label, v.collect::<String>())
        })
        .collect()
}

/// `[loadbang] -> [<msg>( -> [<class_box>]`, its first three outlets into `[print a]`, `[print b]` and `[print c]`.
fn robin_patch(msg: &str, class_box: &str) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X obj 0 0 {};\n#X obj 0 0 print a;\n#X obj 0 0 print b;\n\
         #X obj 0 0 print c;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 1 4 0;\n\
         #X connect 2 2 5 0;\n",
        msg, class_box
    )
}

/// The names of an arm's atoms, `f` a float.
fn atom_names(s: &str) -> Vec<Option<String>> {
    s.split_whitespace()
        .map(|w| (w != "f").then(|| w.to_string()))
        .collect()
}

/// Each outlet of a box of an `echoparts * whole` class, a `letshapes` row's three outlets among them, has the arm of the
/// call's message whole and none of its parts, so a message of many names builds that a class sending parts refuses.
/// The reference machine prints what ELSE's C prints under libpd: a float, a symbol, a bang and lists, each from the
/// next outlet. In both pd modes.
#[test]
fn a_class_that_sends_its_message_whole_has_that_arm_on_each_outlet_of_its_row() {
    echo_classes();
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let build = |msg: &str, class_box: &str| {
            queue(&pt(&robin_patch(msg, class_box), mode))
                .unwrap_or_else(|e| panic!("{:?}: `{}`: {}", mode, msg, e))
        };
        let q = build("foo 1 x -b 2", "robin 3");
        for o in 0..3 {
            assert_eq!(
                outlet_arms(&q, o),
                vec![vec![(Some("foo".to_string()), 4, atom_names("f x -b f"))]],
                "{:?}: outlet {}",
                mode,
                o
            );
        }
        let q = build(
            "5 \\, symbol a \\, bang \\, 1 2 \\, foo 1 x \\, list b \\, foo",
            "robin 3",
        );
        assert_eq!(
            echo_prints(&q, Echo::Robin(3, 0)),
            [
                "a: 5",
                "b: symbol a",
                "c: bang",
                "a: 1 2",
                "b: foo 1 x",
                "c: symbol b",
                "a: foo"
            ],
            "{:?}",
            mode
        );
        let names: Vec<String> = (0..60).map(|i| format!("n{}", i)).collect();
        let many = format!("z {}", names.join(" "));
        assert_eq!(outlet_arms(&build(&many, "robin 3"), 2)[0].len(), 1);
        let e = refusal(&pt(&robin_patch(&many, "robparts 3"), mode));
        assert!(e.contains(PD_EXT_ECHO_REFUSAL), "{:?}: {}", mode, e);
        for msg in ["5", "foo 1", "symbol a"] {
            let e = refusal(&pt(&robin_patch(msg, "robplain 3"), mode));
            assert!(
                e.contains("`robplain`") && e.contains(PD_EXT_MSG_REFUSAL),
                "{:?}: `{}`: {}",
                mode,
                msg,
                e
            );
        }
    }
}

/// Pd's defaults hand a float, a symbol and their one-atom lists to the `anything` method of a class with no method for
/// them nor `list`, as they are spelt, where the descriptor admits a name there; without the lines the refusal stays.
#[test]
fn a_float_and_a_symbol_reach_the_anything_method_by_pds_defaults() {
    use super::resolve_ext_atoms;
    echo_classes();
    let f = |x: f32| QAtom::F(QV::K(x));
    let s = |t: &str| QAtom::Sym(t.to_string());
    let name = |t: &str| Some(t.to_string());
    let of = |class: &str, msg: &[QAtom]| {
        resolve_ext_atoms(ext_class(class).expect("described"), &[], msg)
    };
    for (msg, args, syms) in [
        (vec![f(5.0)], vec![0.0, 5.0], vec![name("float"), None]),
        (
            vec![s("float"), f(5.0)],
            vec![0.0, 5.0],
            vec![name("float"), None],
        ),
        (
            vec![s("list"), f(5.0)],
            vec![0.0, 5.0],
            vec![name("list"), None],
        ),
        (
            vec![s("symbol"), s("a")],
            vec![0.0, 0.0],
            vec![name("symbol"), name("a")],
        ),
        (
            vec![s("list"), s("a")],
            vec![0.0, 0.0],
            vec![name("list"), name("a")],
        ),
    ] {
        let want = Ok(Some((4, args.into_iter().map(QV::K).collect(), syms)));
        assert_eq!(of("robin", &msg), want, "{:?}", msg);
        assert_eq!(of("changed", &msg), want, "{:?}", msg);
        assert_eq!(of("robplain", &msg), Err(PD_EXT_MSG_REFUSAL), "{:?}", msg);
    }
}

/// A box of a `stored bang` class: a bang has one arm per message either inlet can have kept, the creation atoms' first,
/// on the outlet it sends from alone; another message into the first inlet has the arm of itself on both outlets; one
/// into the right inlet has none. A list of one atom stays a list. The reference machine prints what ELSE's C prints
/// under libpd, a message sent twice from the second outlet. In both pd modes.
#[test]
fn a_bang_into_a_stored_bang_class_sends_any_message_either_inlet_kept() {
    echo_classes();
    let arm = |sel: &str, n: u32, atoms: &str| (Some(sel.to_string()), n, atom_names(atoms));
    let foo = ("foo".to_string(), vec![7.0], vec![None]);
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let left = "bang \\, x 1 y \\, x 1 y \\, 5 \\, list 5 \\, bang";
        let q = queue(&pt(&hot_patch("changed foo 7", left, "r z \\, bang"), mode))
            .unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        let (a, b) = (outlet_arms(&q, 0), outlet_arms(&q, 1));
        assert_eq!((a.len(), b.len()), (8, 8), "{:?}", mode);
        let mut bangs = 0;
        for (a, b) in a.iter().zip(&b) {
            if a.len() > 1 {
                bangs += 1;
                assert!(b.is_empty(), "{:?}: {:?}", mode, b);
                assert_eq!(a.len(), 6, "{:?}: {:?}", mode, a);
                for want in [
                    arm("foo", 1, ""),
                    arm("x", 2, "f y"),
                    arm("float", 1, ""),
                    arm("list", 1, ""),
                    arm("r", 1, "z"),
                    arm("bang", 0, ""),
                ] {
                    assert!(a.contains(&want), "{:?}: {:?} in {:?}", mode, want, a);
                }
            } else {
                assert_eq!(a.is_empty(), b.is_empty(), "{:?}: {:?} {:?}", mode, a, b);
            }
        }
        assert_eq!(bangs, 2, "{:?}", mode);
        let none = a.iter().filter(|a| a.is_empty()).count();
        assert_eq!(none, 2, "{:?}: the right inlet's calls", mode);
        assert_eq!(
            echo_prints(&q, Echo::Changed(foo.clone())),
            ["a: bang", "a: x 1 y", "b: x 1 y", "a: 5", "a: 5", "a: 5"],
            "{:?}",
            mode
        );
        let q = queue(&pt(&hot_patch("changed foo 7", "bang", "r z"), mode)).expect("lowers");
        assert_eq!(
            echo_prints(&q, Echo::Changed(foo.clone())),
            ["a: r z"],
            "{:?}",
            mode
        );
        let e = refusal(&pt(&hot_patch("chgplain", "foo 1", "3"), mode));
        assert!(e.contains(PD_EXT_MSG_REFUSAL), "{:?}: {}", mode, e);
    }
}

/// What a box of a `stored bang` class keeps first is the message its creation atoms spell: led by a name that name's,
/// one float a float, more a list, none the empty selector.
#[test]
fn a_fresh_box_of_a_stored_bang_class_keeps_its_creation_atoms() {
    echo_classes();
    let text = |atoms: &str| {
        format!(
            "#X obj 0 0 loadbang;\n#X obj 0 0 changed{};\n#X obj 0 0 print a;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            atoms
        )
    };
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        for (atoms, sel, n, names) in [
            ("", Some(""), 0, ""),
            (" 5", None, 1, ""),
            (" foo", Some("foo"), 0, ""),
            (" foo 1", Some("foo"), 1, ""),
            (" 1 2", None, 2, ""),
            (" 1 a 2", Some("list"), 3, "f a f"),
        ] {
            let q = queue(&pt(&text(atoms), mode))
                .unwrap_or_else(|e| panic!("{:?}: `{}`: {}", mode, atoms, e));
            assert_eq!(
                outlet_arms(&q, 0),
                vec![vec![(sel.map(str::to_string), n, atom_names(names))]],
                "{:?}: `{}`",
                mode,
                atoms
            );
        }
    }
}

/// A message a box of a `stored bang` class sends on itself reaches the boxes after it, those of its `echoparts` outlet
/// too: `[changed]` after another's second outlet can keep what the first got. A list of one float is one to the box
/// after it, not its float. A name made from a number is refused by name.
#[test]
fn a_stored_bang_box_after_another_can_keep_what_it_sends() {
    echo_classes();
    let text = "#X obj 0 0 loadbang;\n#X msg 0 0 k 1 \\, k 1;\n#X obj 0 0 changed;\n#X obj 0 0 changed z;\n\
                #X msg 0 0 bang;\n#X obj 0 0 print a;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 1 3 0;\n\
                #X connect 0 0 4 0;\n#X connect 4 0 3 0;\n#X connect 3 0 5 0;\n";
    let made = "#X obj 0 0 loadbang;\n#X msg 0 0 3;\n#X msg 0 0 tone\\$1;\n#X obj 0 0 changed;\n#X obj 0 0 print a;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n";
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let q = queue(&pt(text, mode)).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        let both = outlet_arms(&q, 0).into_iter().find(|a| {
            let sels: Vec<_> = a.iter().filter_map(|m| m.0.as_deref()).collect();
            sels.contains(&"z") && sels.contains(&"k") && sels.len() == 2
        });
        assert!(both.is_some(), "{:?}: {:?}", mode, outlet_arms(&q, 0));
        let one = text
            .replace("k 1 \\, k 1", "list 5")
            .replace("connect 2 1 3 0", "connect 2 0 3 0");
        let q = queue(&pt(&one, mode)).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        let list = (Some("list".to_string()), 1, Vec::new());
        assert!(
            outlet_arms(&q, 0)
                .iter()
                .any(|a| a.len() == 3 && a.contains(&list)),
            "{:?}: {:?}",
            mode,
            outlet_arms(&q, 0)
        );
        let e = refusal(&pt(made, mode));
        assert!(
            e.contains("`changed`") && e.contains(PD_EXT_STORED_REFUSAL),
            "{:?}: {}",
            mode,
            e
        );
    }
}

/// Descriptors as ELSE's `delace`, `unmerge`, `slice` and `listspread` (pdlang-else's `descriptors/`, one `letshapes`
/// row each), registered once per process: `dealt*` with the `symatoms` line, `plain*` without it, and `dealteach`,
/// whose rule makes the atoms it sends; `echolist` as `routeall`, its message whole from one of two outlets, and
/// `plainlist` without its `symatoms` and `echoparts` lines.
fn dealt_classes() {
    static DONE: std::sync::Once = std::sync::Once::new();
    DONE.call_once(|| {
        let d = std::env::temp_dir().join(format!("pdlang_ext_q_dealt_{}", std::process::id()));
        std::fs::create_dir_all(&d).expect("temp dir");
        let delace = "inlets             c\noutlets            c:list1 c:anything\nmethods            list\n\
                      sends              list=0:1,1:1\nletvalues          arg0=<3\n\
                      letshapes          arg0=3..<4 in c out c:list1 c:anything c:anything heap 32 sends \
                      list=0:1,1:1,2:1\nlistsends          list=deal\n";
        let unmerge = "inlets             c c:float\noutlets            c:list1 c:anything c:anything\n\
                       methods            list anything\nsends              list=0:1,1:1,2:1 anything=0:1,1:1,2:1\n\
                       listsends          list=groups:1:1\n";
        let slice = "inlets             c c:float\noutlets            c:list1 c:list1\nmethods            list\n\
                     sends              list=0:1,1:1\nlistsends          list=split:0:1\n";
        let each = "inlets             c\noutlets            c:list1\nmethods            list\n\
                    sends              list=0:1\nlistsends          list=each:0\n";
        let spread = "inlets             c\noutlets            c:anything c:anything\nmethods            list\n\
                      sends              list=0:1,1:1\n";
        let list = "symatoms           list=*\n";
        let whole = "inlets             c c:float\noutlets            c:list1 c:list1\n\
                     methods            list anything\nsends              list=0:1,1:1 anything=0:1,1:1\n\
                     listsends          list=one:0|1\n";
        let classes = [
            (
                "echolist",
                23,
                whole,
                "symatoms           list=* anything=*\nechoparts          0 1 whole\n",
            ),
            ("plainlist", 13, whole, ""),
            ("dealtdelace", 22, delace, list),
            ("plaindelace", 13, delace, ""),
            (
                "dealtunmerge",
                22,
                unmerge,
                "symatoms           list=* anything=*\n\
                 msgheap            anything count * 16 + 96 peak\n",
            ),
            ("plainunmerge", 13, unmerge, ""),
            ("dealtslice", 22, slice, list),
            ("dealteach", 18, each, list),
            (
                "dealtspread",
                18,
                spread,
                "symatoms           list=*\n\
                 outshapes          0=float:f1,bang:-,symbol:s1 1=bang:-,float:f1,symbol:s1\n",
            ),
            (
                "plainspread",
                16,
                spread,
                "outshapes          0=float:f1,bang:- 1=bang:-,float:f1\n",
            ),
        ];
        for (class, format, body, lines) in classes {
            let text = format!(
                "format             {}\nclass              {}\nsetup              {}_setup\n\
                 library            test\npd                 0.56-5 f009fd8d  extrt 1\n\
                 creation           A_GIMME\nsize               72\nheap_ctor          const 32\n\
                 heap_msg           0\nclocks             0\nalloc_in_perform   no\nemits_from_perform no\n\
                 variadic           none\n{}{}",
                format, class, class, body, lines
            );
            std::fs::write(d.join(format!("{}.desc", class)), text).expect("write");
        }
        let names: Vec<&str> = classes.iter().map(|c| c.0).collect();
        ExtClass::load_ext_path(&[d.to_string_lossy().to_string()], &names).expect("loads");
    });
}

/// An external that answers every call with the messages it holds, and records the calls' arguments and names.
struct Dealer {
    sent: Vec<crate::control::ExtMsg>,
    got: Vec<(u32, Vec<f32>, Vec<Option<String>>)>,
}

impl ExtHost for Dealer {
    fn call(&mut self, inst: u32, method: u32, args: &[f32]) -> Vec<(u32, Vec<f32>)> {
        self.call_atoms(inst, method, args, &[])
    }

    fn call_atoms(
        &mut self,
        inst: u32,
        method: u32,
        args: &[f32],
        syms: &[Option<String>],
    ) -> Vec<(u32, Vec<f32>)> {
        self.call_msg(inst, method, args, syms)
            .into_iter()
            .map(|m| (m.0, m.2))
            .collect()
    }

    fn call_msg(
        &mut self,
        _inst: u32,
        method: u32,
        args: &[f32],
        syms: &[Option<String>],
    ) -> Vec<crate::control::ExtMsg> {
        self.got.push((method, args.to_vec(), syms.to_vec()));
        self.sent.clone()
    }
}

/// An arm or a message: the atoms `atoms` (a number a float, any other word a name) under `sel`.
fn dealt(o: usize, sel: &str, atoms: &str) -> crate::control::ExtMsg {
    let words: Vec<&str> = atoms.split_whitespace().collect();
    let names: Vec<Option<String>> = words
        .iter()
        .map(|w| w.parse::<f32>().is_err().then(|| w.to_string()))
        .collect();
    let floats = words.iter().map(|w| w.parse().unwrap_or(0.0)).collect();
    let names = if names.iter().any(Option::is_some) {
        names
    } else {
        Vec::new()
    };
    (o as u32, Some(sel.to_string()), floats, names)
}

/// The arms of outlet `outlet` of the plan's one external call, each as [`dealt`] with its floats 0.
fn dealt_arms(q: &QueuePlan, outlet: usize) -> Vec<ArmRow> {
    let calls = outlet_arms(q, outlet);
    assert_eq!(calls.len(), 1, "one call: {:?}", calls);
    calls.into_iter().next().expect("a call")
}

/// `rows` of (selector, atoms) as [`outlet_arms`] gives them.
fn arm_rows(rows: &[(&str, &str)]) -> Vec<ArmRow> {
    rows.iter()
        .map(|(sel, atoms)| {
            let m = dealt(0, sel, atoms);
            (m.1, m.2.len() as u32, m.3)
        })
        .collect()
}

/// A list with names into a class whose `listsends` rule says which atom each atom sent is has, on each outlet, the
/// arm of the rule's message with each name at its atom, first, middle or last: `delace 3`'s dealt atoms, `unmerge`'s
/// groups, `slice`'s two parts. An atom alone has the arm of a `list` of one and of the `float` or `symbol` of it. The
/// reference machine prints the messages libpd prints. The same class without the `symatoms` line, and one whose rule
/// makes its atoms, are refused as every symbol into a class is. In both pd modes.
#[test]
fn a_name_in_a_dealt_list_leaves_from_the_outlet_the_rule_gives_its_atom() {
    dealt_classes();
    let one = |a: &str, sel: &str| arm_rows(&[("list", a), (sel, a)]);
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let build = |msg: &str, class_box: &str| {
            queue(&pt(&robin_patch(msg, class_box), mode))
                .unwrap_or_else(|e| panic!("{:?}: `{}`: {}", mode, msg, e))
        };
        let q = build("list a 1 b 2 c", "dealtdelace 3");
        assert_eq!(dealt_arms(&q, 2), one("b", "symbol"), "{:?}", mode);
        assert_eq!(
            dealt_arms(&q, 1),
            arm_rows(&[("list", "1 c")]),
            "{:?}",
            mode
        );
        assert_eq!(
            dealt_arms(&q, 0),
            arm_rows(&[("list", "a 2")]),
            "{:?}",
            mode
        );
        let mut host = Dealer {
            sent: vec![
                dealt(2, "list", "b"),
                dealt(1, "list", "1 c"),
                dealt(0, "list", "a 2"),
            ],
            got: Vec::new(),
        };
        let prints: Vec<String> = q
            .run_ext(48000.0, 64, &mut host)
            .into_iter()
            .map(|(_, label, atoms)| {
                let v = atoms.iter().map(|a| match a {
                    TVal::F(f) => format!(" {}", f),
                    TVal::S(s) => format!(" {}", s),
                    TVal::Bang => " bang".to_string(),
                });
                format!("{}:{}", label, v.collect::<String>())
            })
            .collect();
        assert_eq!(
            prints,
            ["c: symbol b", "b: 1 c", "a: list a 2"],
            "{:?}",
            mode
        );
        let (_, _, floats, names) = dealt(0, "list", "a 1 b 2 c");
        assert_eq!(
            host.got,
            [(3, floats, names)],
            "{:?}: the list method",
            mode
        );

        let q = build("list 1 a 2 b", "dealtunmerge 2 1");
        assert_eq!(
            dealt_arms(&q, 2),
            arm_rows(&[("list", "2 b")]),
            "{:?}",
            mode
        );
        assert_eq!(dealt_arms(&q, 1), one("a", "symbol"), "{:?}", mode);
        assert_eq!(dealt_arms(&q, 0), one("1", "float"), "{:?}", mode);
        let q = build("list a 1 b", "dealtslice 2");
        assert_eq!(dealt_arms(&q, 1), one("b", "symbol"), "{:?}", mode);
        assert_eq!(
            dealt_arms(&q, 0),
            arm_rows(&[("list", "a 1")]),
            "{:?}",
            mode
        );

        for (msg, class_box) in [
            ("list 1 a 2 b", "plaindelace 3"),
            ("list 1 a 2 b", "plainunmerge 2 1"),
            ("foo 1", "plainunmerge 2 1"),
            ("list 1 a", "dealteach"),
            ("list 1 a", "plainspread"),
        ] {
            let e = refusal(&pt(&robin_patch(msg, class_box), mode));
            assert!(
                e.contains(PD_EXT_MSG_REFUSAL),
                "{:?}: `{}` into `{}`: {}",
                mode,
                msg,
                class_box,
                e
            );
        }
    }
}

/// `symbol a` into a class with a `list` method and no `symbol` one is the list of that name, and `foo 1 2` into one
/// whose `anything` slot is admitted is the rule's list `foo 1 2`: Pd's defaults, and `unmerge`'s own method. A bang
/// into such a class is its empty list, which sends nothing, so the call has no arm.
#[test]
fn a_symbol_a_selector_and_a_bang_are_dealt_as_the_list_they_are() {
    dealt_classes();
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let build = |msg: &str, class_box: &str| {
            queue(&pt(&robin_patch(msg, class_box), mode))
                .unwrap_or_else(|e| panic!("{:?}: `{}`: {}", mode, msg, e))
        };
        for msg in ["symbol a", "list a"] {
            for class_box in ["dealtdelace", "dealtslice 1"] {
                let q = build(msg, class_box);
                let want = arm_rows(&[("list", "a"), ("symbol", "a")]);
                assert_eq!(
                    dealt_arms(&q, 0),
                    want,
                    "{:?}: `{}` {}",
                    mode,
                    msg,
                    class_box
                );
                assert!(dealt_arms(&q, 1).is_empty(), "{:?}: `{}`", mode, msg);
            }
        }
        let q = build("foo 1 x", "dealtunmerge 2 1");
        assert_eq!(
            dealt_arms(&q, 0),
            arm_rows(&[("list", "foo"), ("symbol", "foo")])
        );
        assert_eq!(
            dealt_arms(&q, 1),
            arm_rows(&[("list", "1"), ("float", "1")])
        );
        assert_eq!(
            dealt_arms(&q, 2),
            arm_rows(&[("list", "x"), ("symbol", "x")])
        );
        for msg in ["bang", "list"] {
            for class_box in ["dealtdelace", "plaindelace", "dealtunmerge", "dealtslice"] {
                let q = build(msg, class_box);
                assert!(
                    dealt_arms(&q, 0).is_empty(),
                    "{:?}: `{}` {}",
                    mode,
                    msg,
                    class_box
                );
                assert!(
                    dealt_arms(&q, 1).is_empty(),
                    "{:?}: `{}` {}",
                    mode,
                    msg,
                    class_box
                );
            }
        }
    }
}

/// A word no method of the class takes is Pd's `no method for` post with names after it as with floats, and calls
/// nothing, whether or not the class takes names in a list. A class whose `anything` method takes the word is called; one
/// whose `anything` slot admits no name keeps the refusal, and so do Pd's own selectors with a name after them, which Pd
/// answers with other posts (`list a 1` into a class with no method for it: `no method for 'symbol'`).
#[test]
fn a_word_no_method_takes_is_pds_post_with_names_after_it_too() {
    use super::resolve_ext_atoms;
    dealt_classes();
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        for class_box in ["dealtdelace", "plaindelace", "dealtslice 1", "dealtspread"] {
            for msg in ["foo 1 a", "foo a", "foo a b 2", "foo 1"] {
                let q = queue(&pt(&robin_patch(msg, class_box), mode))
                    .unwrap_or_else(|e| panic!("{:?}: `{}` {}: {}", mode, msg, class_box, e));
                let mut h = Dealer {
                    sent: Vec::new(),
                    got: Vec::new(),
                };
                let out = q.run_ext(48000.0, 64, &mut h);
                assert!(h.got.is_empty(), "{:?}: `{}`: {:?}", mode, msg, h.got);
                let class = class_box.split(' ').next().expect("a class");
                let posts: Vec<String> = out
                    .iter()
                    .map(|(_, label, atoms)| {
                        let words = atoms.iter().map(|a| match a {
                            TVal::S(s) => s.clone(),
                            other => format!("{:?}", other),
                        });
                        format!("{}: {}", label, words.collect::<Vec<_>>().join(" "))
                    })
                    .collect();
                assert_eq!(
                    posts,
                    [format!("error: {}: no method for 'foo'", class)],
                    "{:?}: `{}`",
                    mode,
                    msg
                );
            }
        }
    }
    load_fixtures();
    let f = |x: f32| QAtom::F(QV::K(x));
    let s = |t: &str| QAtom::Sym(t.to_string());
    let of = |class: &str, msg: &[QAtom]| {
        resolve_ext_atoms(ext_class(class).expect("described"), &[], msg)
    };
    let foo = [s("foo"), f(1.0), s("a")];
    let called = of("dealtunmerge", &foo).expect("a call").expect("a method");
    assert_eq!((called.0, called.1.len()), (4, 3));
    assert_eq!(of("plainunmerge", &foo), Err(PD_EXT_MSG_REFUSAL));
    // `pfxavg~` has a bang method and none for a float, a symbol or a list
    assert_eq!(of("pfxavg~", &foo), Ok(None));
    for msg in [
        vec![s("list"), s("a"), f(1.0)],
        vec![s("float"), s("a")],
        vec![s("pointer"), s("a")],
    ] {
        assert_eq!(of("pfxavg~", &msg), Err(PD_EXT_MSG_REFUSAL), "{:?}", msg);
    }
}

/// A class that sends any message on whole from the outlet its C picks, beside a `listsends` rule of its float lists
/// (`routeall`): each outlet has the arm of the message with its names, and for a message of one atom or none the `list`
/// it reaches the class as and what that list stands for, which a box after it tells apart. A list of floats keeps the
/// rule's arms, so they are the class's without the lines; there a name is refused. In both pd modes.
#[test]
fn a_message_sent_on_whole_beside_a_list_rule_has_its_names_and_its_one_atom_forms() {
    dealt_classes();
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let arms = |msg: &str, class_box: &str| {
            let q = queue(&pt(&robin_patch(msg, class_box), mode))
                .unwrap_or_else(|e| panic!("{:?}: `{}`: {}", mode, msg, e));
            [dealt_arms(&q, 0), dealt_arms(&q, 1)]
        };
        for (msg, want) in [
            ("list a 1 b", vec![("list", "a 1 b")]),
            ("list 1 a", vec![("list", "1 a")]),
            ("foo 1 x", vec![("foo", "1 x")]),
            ("foo", vec![("foo", "")]),
            ("5", vec![("list", "5"), ("float", "5")]),
            ("list 5", vec![("list", "5"), ("float", "5")]),
            ("symbol a", vec![("list", "a"), ("symbol", "a")]),
            ("list a", vec![("list", "a"), ("symbol", "a")]),
            ("bang", vec![("list", ""), ("bang", "")]),
            ("list", vec![("list", ""), ("bang", "")]),
        ] {
            let want = arm_rows(&want);
            assert_eq!(
                arms(msg, "echolist foo"),
                [want.clone(), want],
                "{:?}: `{}`",
                mode,
                msg
            );
        }
        for msg in ["1 2", "list 1 2 3"] {
            let got = arms(msg, "echolist 1");
            assert_eq!(got, arms(msg, "plainlist 1"), "{:?}: `{}`", mode, msg);
            assert_eq!(got[0].len(), 1, "{:?}: `{}`", mode, msg);
        }
        for msg in ["list 1 a", "foo 1 x"] {
            let e = refusal(&pt(&robin_patch(msg, "plainlist 1"), mode));
            assert!(
                e.contains(PD_EXT_MSG_REFUSAL),
                "{:?}: `{}`: {}",
                mode,
                msg,
                e
            );
        }
    }
}

/// A rule whose count a message sets places no name of a list of two or more atoms: `unmerge` with its size inlet
/// connected is refused with the run-time text, names or none. One atom alone is placed: `slice`'s sign picks its
/// outlet, so both have its arms.
#[test]
fn a_count_set_at_run_time_places_no_name() {
    dealt_classes();
    let fed = |msg: &str, class_box: &str| {
        format!("{}#X connect 0 0 2 1;\n", robin_patch(msg, class_box))
    };
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        for msg in ["list a 1 b", "foo 1", "1 2 3"] {
            let e = refusal(&pt(&fed(msg, "dealtunmerge 2"), mode));
            assert!(
                e.contains(PD_EXT_LIST_RUNTIME_REFUSAL),
                "{:?}: `{}`: {}",
                mode,
                msg,
                e
            );
        }
        let q = queue(&pt(&fed("list a", "dealtslice 1"), mode)).expect("lowers");
        let want = arm_rows(&[("list", "a"), ("symbol", "a")]);
        for o in 0..2 {
            assert!(
                outlet_arms(&q, o).contains(&want),
                "{:?}: outlet {}: {:?}",
                mode,
                o,
                outlet_arms(&q, o)
            );
        }
    }
}

/// `listspread` sends an atom an outlet under its own selector: a name in its list has the `symbol` arm of its
/// `outshapes` line on every outlet, a name first (which its C refuses with a post of its own) builds as well.
#[test]
fn a_spread_list_with_a_name_has_the_symbol_arm_of_each_outlet() {
    dealt_classes();
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        for msg in ["list 1 a", "list a 1", "symbol a"] {
            let q = queue(&pt(&robin_patch(msg, "dealtspread"), mode))
                .unwrap_or_else(|e| panic!("{:?}: `{}`: {}", mode, msg, e));
            for o in 0..2 {
                let arms = dealt_arms(&q, o);
                assert_eq!(arms.len(), 3, "{:?}: `{}`: {:?}", mode, msg, arms);
                assert!(
                    arms.contains(&arm_rows(&[("symbol", "a")])[0]),
                    "{:?}: {:?}",
                    mode,
                    arms
                );
            }
        }
    }
}

/// The heap of a box whose method counts its atoms (`unmerge`'s copy of an `anything` message) is that of the longest
/// message into it, a run-time argument counted as any other atom.
#[test]
fn a_counting_heap_rule_counts_a_run_time_argument() {
    dealt_classes();
    let heap = |msg: &str| {
        let text = format!(
            "#X obj 0 0 loadbang;\n#X obj 0 0 random 9;\n#X msg 0 0 {};\n#X obj 0 0 dealtunmerge 2 1;\n\
             #X obj 0 0 print a;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
             #X connect 3 0 4 0;\n",
            msg
        );
        let q = queue(&pt(&text, CompatMode::Libpd)).unwrap_or_else(|e| panic!("`{}`: {}", msg, e));
        box_heaps(&q.exts, Some(&q), 48000).expect("sized")
    };
    let fixed = heap("foo 1 2 3");
    assert_eq!(fixed, vec![4 * 16 + 96]);
    assert_eq!(heap("foo \\$1 2 3"), fixed);
    assert_eq!(heap("list \\$1 2 3"), vec![32]);
}

/// An arm takes a message by its names: an arm of floats one of no name, an arm of names one whose names are its
/// own, at each atom ([`QExtArm::takes`]).
#[test]
fn an_arm_takes_a_message_by_its_names() {
    let arm = |syms: Vec<Option<String>>| QExtArm {
        outlet: OutletIdx::new(0),
        nfloats: 2,
        param: 0,
        sel: Some(QExtSel::Const("list".to_string())),
        syms,
        body: Vec::new(),
    };
    let foo = vec![None, Some("foo".to_string())];
    let o = OutletIdx::new(0);
    assert!(arm(Vec::new()).takes(o, Some("list"), 2, &[]));
    assert!(arm(Vec::new()).takes(o, Some("list"), 2, &[None, None]));
    assert!(!arm(Vec::new()).takes(o, Some("list"), 2, &foo));
    assert!(arm(foo.clone()).takes(o, Some("list"), 2, &foo));
    assert!(!arm(foo.clone()).takes(o, Some("list"), 2, &[]));
    assert!(!arm(foo.clone()).takes(o, Some("list"), 2, &[None, Some("bar".to_string())]));
    assert!(!arm(foo).takes(o, Some("float"), 2, &[None, Some("foo".to_string())]));
}
