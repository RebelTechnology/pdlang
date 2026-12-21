//! Pd's value objects `f` / `float` / `int` / `i` in the libpd / pdlang modes, on the static loadbang schedule
//! (`Sim::pd_value_method_s`) and the run-time queue (`QSim::send_hv_prim`'s `__var` arm): a message box's constant
//! `send NAME` message counts as a sender of NAME (`host::pd_send_msg_names`, through `RtReach`), so under a listed
//! receive rule the receive it feeds is kept and gets the value; a selector the class has no method for (`set`,
//! `foo`) and any message but a float or a one-float list into the right inlet are Pd's posts alone
//! (`qsim::pd_value_nomethod`, `QSim::pd_pack_cold_q`, src/m_class.c `pd_defaultanything`, src/m_obj.c
//! `inlet_wrong`). The cell of an unnamed value GUI (`desugar_gui`'s marked `[f]` / `[float 0]`) keeps the queue's
//! value refusal for a selector in its left inlet that a method of the GUI takes (the GUI class's posts:
//! `guisel_tests.rs`). hvcc mode keeps its refusals. The rows of tests/cases/fvalue.mk check
//! the same shapes line by line against libpd.
use crate::control::*;
use crate::pdparse::CompatMode;
use pdlang_front::ids::InletIdx;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    insert_binop_vars(&p)
}

/// `p` as the driver hands it on under the receive rule `names` (`None`: every receive exposed).
fn exposed(body: &str, mode: CompatMode, names: Option<&[&str]>) -> Patch {
    let l = names.map(|n| n.iter().map(|s| s.to_string()).collect());
    with_host_receives(l, || without_unexposed_recvs(&pt(body, mode)).0)
}

fn atom_text(a: &MAtom) -> String {
    match a {
        MAtom::F(f) => format!("{}", f),
        MAtom::Bang => "bang".to_string(),
        MAtom::Stop => "stop".to_string(),
        MAtom::Sym(s) => s.clone(),
    }
}

fn tval_text(v: &TVal) -> String {
    match v {
        TVal::Bang => "bang".to_string(),
        TVal::F(f) => format!("{}", f),
        TVal::S(s) => s.clone(),
    }
}

/// The loadbang instant's prints (`label: atoms`) of the static schedule's own plan, under the receive rule `names`.
fn static_prints(body: &str, mode: CompatMode, names: Option<&[&str]>) -> Vec<String> {
    let l = names.map(|n| n.iter().map(|s| s.to_string()).collect());
    with_host_receives(l, || {
        let p = without_unexposed_recvs(&pt(body, mode)).0;
        let plan = ControlPlan::build(&p)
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
                    let t: Vec<String> = atoms.iter().map(atom_text).collect();
                    Some(format!("{}: {}", label, t.join(" ")))
                }
                _ => None,
            })
            .collect()
    })
}

/// The queue's prints after one host bang to `pin`, under the receive rule `names`.
fn queue_prints(body: &str, mode: CompatMode, names: Option<&[&str]>) -> Vec<String> {
    let events: Vec<HostEvent> = vec![
        Err(512),
        Ok((hv_hash_str("pin"), 0.0, Vec::new())),
        Err(512),
    ];
    let l = names.map(|n| n.iter().map(|s| s.to_string()).collect());
    with_host_receives(l, || {
        let p = without_unexposed_recvs(&pt(body, mode)).0;
        build_queue(&p)
            .unwrap_or_else(|e| panic!("{:?}: {}", mode, e))
            .run_host(48000.0, &events)
            .0
            .into_iter()
            .map(|(_, l, v)| {
                let t: Vec<String> = v.iter().map(tval_text).collect();
                format!("{}: {}", l, t.join(" "))
            })
            .collect()
    })
}

fn queue_refusal(body: &str, mode: CompatMode) -> String {
    match build_queue(&desugar_gui(&pt(body, mode))) {
        Ok(_) => panic!("{:?}: the queue builds", mode),
        Err(e) => e.into_text(),
    }
}

/// `[<msg>(` (box 1) into `[<obj>]` (2), from `<src>` (0); `[r pqx] -> [print R]` (3, 4); an `osc~` to the `dac~`
/// (5-7).
fn send_patch(src: &str, msg: &str, obj: &str) -> String {
    format!(
        "#X obj 0 0 {};\n#X msg 0 0 {};\n#X obj 0 0 {};\n#X obj 0 0 r pqx;\n#X obj 0 0 print R;\n\
         #X obj 0 0 osc~ 330;\n#X obj 0 0 *~ 0.1;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 3 0 4 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n",
        src, msg, obj
    )
}

/// `<src>` (box 0) into `[t b b]` (1): its right outlet sends `[<msg>(` (2) into inlet `inlet` of `[<obj>]` (3), then
/// its left a bang into `[<obj>]`, which prints `F` (4); an `osc~` to the `dac~` (5-7).
fn tbb_patch(src: &str, msg: &str, obj: &str, inlet: InletIdx) -> String {
    format!(
        "#X obj 0 0 {};\n#X obj 0 0 t b b;\n#X msg 0 0 {};\n#X obj 0 0 {};\n#X obj 0 0 print F;\n\
         #X obj 0 0 osc~ 330;\n#X obj 0 0 *~ 0.1;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 1 2 0;\n\
         #X connect 2 0 3 {};\n#X connect 1 0 3 0;\n#X connect 3 0 4 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n",
        src, msg, obj, inlet
    )
}

/// The names the proof counts: a connected message box's constant `send NAME` messages, in the pd modes only; not
/// a `$1` name, a float, another selector, or an unconnected box.
#[test]
fn the_constant_send_messages_are_counted_as_senders() {
    let body = "#X obj 0 0 r pin;\n#X msg 0 0 send pqa \\, 3 \\, send pqb 7 \\, send \\$1 \\, send 4 \\, sendx pqc;\n\
                #X msg 0 0 send pqd;\n#X obj 0 0 f;\n#X connect 0 0 1 0;\n#X connect 1 0 3 0;\n#X connect 2 0 3 0;\n";
    for m in PD {
        let mut got: Vec<String> = crate::control::host::pd_send_msg_names(&pt(body, m))
            .into_iter()
            .collect();
        got.sort();
        assert_eq!(got, ["pqa", "pqb"], "{:?}", m);
    }
    assert!(crate::control::host::pd_send_msg_names(&pt(body, CompatMode::Hvcc)).is_empty());
}

/// From `[r pin]` under a rule that lists `pin` only, `[send pqx(` into `[f 3]` / `[i 3.7]`, directly or through a
/// `[t a]`, keeps `[r pqx]`, which gets the value (`R: 3`), as in Pd.
#[test]
fn a_constant_send_message_keeps_its_receive_on_the_queue() {
    let via_t = "#X obj 0 0 r pin;\n#X msg 0 0 send pqx;\n#X obj 0 0 t a;\n#X obj 0 0 f 3;\n#X obj 0 0 r pqx;\n\
                 #X obj 0 0 print R;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                 #X connect 4 0 5 0;\n";
    for m in PD {
        for obj in ["f 3", "float 3", "i 3.7", "int 3"] {
            let got = queue_prints(&send_patch("r pin", "send pqx", obj), m, Some(&["pin"]));
            assert_eq!(got, ["R: 3"], "{:?} {}", m, obj);
        }
        assert_eq!(queue_prints(via_t, m, Some(&["pin"])), ["R: 3"], "{:?}", m);
    }
}

/// The receive is kept as an in-patch bus: it is no host entry under a listed rule, and under `--host-receive-all`
/// it keeps the host entry of a receive with no `s` / `;` sender.
#[test]
fn the_kept_receive_is_no_host_entry_under_a_listed_rule() {
    for m in PD {
        let body = send_patch("r pin", "send pqx", "f 3");
        let names = |l: Option<&[&str]>| {
            let p = exposed(&body, m, l);
            let l = l.map(|n| n.iter().map(|s| s.to_string()).collect());
            with_host_receives(l, || build_queue(&p).expect("builds").plain_host.clone())
        };
        let listed = names(Some(&["pin"]));
        assert!(
            !listed.iter().any(|(_, r)| r == "pqx"),
            "{:?}: {:?}",
            m,
            listed
        );
        let all = names(None);
        assert!(all.iter().any(|(_, r)| r == "pqx"), "{:?}: {:?}", m, all);
    }
}

/// A `send` whose name another box builds (`[list prepend send] -> [list trim]`) is no counted sender: under a listed
/// rule the receive of the name is dropped, and the `send` keeps its refusal.
#[test]
fn a_built_send_message_keeps_the_unlisted_refusal() {
    let body = "#X obj 0 0 r pin;\n#X msg 0 0 symbol pqx;\n#X obj 0 0 list prepend send;\n#X obj 0 0 list trim;\n\
                #X obj 0 0 f 3;\n#X obj 0 0 r pqx;\n#X obj 0 0 print R;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 5 0 6 0;\n";
    for m in PD {
        let e = with_host_receives(Some(vec!["pin".to_string()]), || {
            let (p, _) = without_unexposed_recvs(&pt(body, m));
            build_queue(&p).map(|_| ())
        })
        .expect_err("refused");
        assert!(
            e.text()
                .contains(&crate::control::host::pd_value_send_unlowered_refusal(
                    "pqx"
                )),
            "{:?}: {}",
            m,
            e
        );
    }
}

/// A loadbang `[send pqx(` into `[f 3]` / `[i 3.7]` under the driver's default rule (no name listed): the receive
/// of `pqx` is kept and prints the value (`R: 3`), as Pd does.
#[test]
fn a_constant_send_message_keeps_its_receive_on_the_static_schedule() {
    for m in PD {
        for obj in ["f 3", "i 3.7"] {
            let got = static_prints(&send_patch("loadbang", "send pqx", obj), m, Some(&[]));
            assert_eq!(got, ["R: 3"], "{:?} {}", m, obj);
        }
    }
}

/// A loadbang `send` to a name nothing is bound to, under the driver's default rule (no name listed): Pd's post.
#[test]
fn a_send_to_no_receive_posts_under_a_listed_rule() {
    let body = "#X obj 0 0 loadbang;\n#X msg 0 0 send pqz \\, bang;\n#X obj 0 0 f 3;\n#X obj 0 0 print D;\n\
                #X obj 0 0 osc~ 330;\n#X obj 0 0 *~ 0.1;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n\
                #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n";
    for m in PD {
        assert_eq!(
            static_prints(body, m, Some(&[])),
            ["error: pqz: no such object", "D: 3"],
            "{:?}",
            m
        );
    }
}

/// Pd's posts for a selector `float` / `int` has no method for and for a symbol into the right inlet, on the static
/// schedule (from `loadbang`) and on the queue (from `[r pin]`); nothing is stored, so the bang outputs the creation
/// value.
#[test]
fn a_selector_with_no_method_posts_on_both_paths() {
    let cases: [(&str, &str, usize, &str); 6] = [
        ("set 5", "f 3", 0, "error: float: no method for 'set'"),
        ("foo 1", "float 3", 0, "error: float: no method for 'foo'"),
        ("set 5", "i 3", 0, "error: int: no method for 'set'"),
        ("abc", "int 3", 0, "error: int: no method for 'abc'"),
        (
            "symbol abc",
            "f 3",
            1,
            "error: inlet: expected 'float' but got 'symbol'",
        ),
        (
            "foo 2",
            "i 3",
            1,
            "error: inlet: expected 'float' but got 'foo'",
        ),
    ];
    for m in PD {
        for (msg, obj, inlet, post) in cases {
            let want = [post, "F: 3"];
            let s = static_prints(
                &tbb_patch("loadbang", msg, obj, InletIdx::new(inlet)),
                m,
                None,
            );
            assert_eq!(s, want, "{:?} static {} {}", m, msg, obj);
            let q = queue_prints(&tbb_patch("r pin", msg, obj, InletIdx::new(inlet)), m, None);
            assert_eq!(q, want, "{:?} queue {} {}", m, msg, obj);
        }
    }
}

/// The right inlet is a float inlet (`floatinlet_new`, src/m_obj.c): a bang, the empty list and a list of two atoms
/// are its `inlet_wrong` post alone, on the static schedule (from `loadbang`) and on the queue (from `[r pin]`), so
/// the bang outputs the creation value; a float and a one-float list are stored.
#[test]
fn a_bang_or_a_list_into_the_right_inlet_posts_on_both_paths() {
    let cases: [(&str, &str, &[&str]); 7] = [
        (
            "bang",
            "f 3",
            &["error: inlet: expected 'float' but got 'bang'", "F: 3"],
        ),
        (
            "bang",
            "int 3",
            &["error: inlet: expected 'float' but got 'bang'", "F: 3"],
        ),
        (
            "1 2",
            "f 3",
            &["error: inlet: expected 'float' but got 'list'", "F: 3"],
        ),
        (
            "1 2",
            "int 3",
            &["error: inlet: expected 'float' but got 'list'", "F: 3"],
        ),
        (
            "list",
            "float 3",
            &["error: inlet: expected 'float' but got 'list'", "F: 3"],
        ),
        ("7", "i 3", &["F: 7"]),
        ("list 7", "f 3", &["F: 7"]),
    ];
    for m in PD {
        for (msg, obj, want) in cases {
            let s = static_prints(&tbb_patch("loadbang", msg, obj, InletIdx::new(1)), m, None);
            assert_eq!(s, want, "{:?} static {} {}", m, msg, obj);
            let q = queue_prints(&tbb_patch("r pin", msg, obj, InletIdx::new(1)), m, None);
            assert_eq!(q, want, "{:?} queue {} {}", m, msg, obj);
        }
    }
}

/// The user's own `[f]`, `[f 0]`, `[float]` and `[float 0]` post a selector with no method in their left inlet, on
/// both paths, as `[f 3]` does: nothing is stored, so the bang outputs 0. Its right inlet posts too.
#[test]
fn a_user_cell_holding_zero_posts_on_both_paths() {
    for m in PD {
        for obj in ["f", "f 0", "float", "float 0"] {
            for (msg, sel) in [("set 5", "set"), ("foo 1", "foo")] {
                let post = format!("error: float: no method for '{}'", sel);
                let want = [post.as_str(), "F: 0"];
                let body = tbb_patch("loadbang", msg, obj, InletIdx::new(0));
                let s = static_prints(&body, m, None);
                assert_eq!(s, want, "{:?} static {} {}", m, msg, obj);
                let q = queue_prints(&tbb_patch("r pin", msg, obj, InletIdx::new(0)), m, None);
                assert_eq!(q, want, "{:?} queue {} {}", m, msg, obj);
            }
        }
        let q = queue_prints(
            &tbb_patch("r pin", "symbol abc", "f", InletIdx::new(1)),
            m,
            None,
        );
        assert_eq!(
            q,
            ["error: inlet: expected 'float' but got 'symbol'", "F: 0"],
            "{:?}",
            m
        );
    }
}

/// `tbb_patch` with the record `gui` (an unnamed value GUI) in place of the object box, the message reaching it
/// through a `[t a]` (8), as an IEM GUI's methods are read only from a message box wired straight into it.
fn tbb_gui_patch(src: &str, msg: &str, gui: &str) -> String {
    format!(
        "#X obj 0 0 {};\n#X obj 0 0 t b b;\n#X msg 0 0 {};\n{}\n#X obj 0 0 print F;\n\
         #X obj 0 0 osc~ 330;\n#X obj 0 0 *~ 0.1;\n#X obj 0 0 dac~;\n#X obj 0 0 t a;\n#X connect 0 0 1 0;\n\
         #X connect 1 1 2 0;\n#X connect 2 0 8 0;\n#X connect 8 0 3 0;\n#X connect 1 0 3 0;\n#X connect 3 0 4 0;\n\
         #X connect 5 0 6 0;\n#X connect 6 0 7 0;\n",
        src, msg, gui
    )
}

/// The cell `desugar_gui` makes of an unnamed value GUI (a `floatatom`'s `[f]`, an `nbx`'s, slider's or `knob`'s
/// `[float 0]`) keeps the refusal of a selector in its left inlet that one of the GUI's methods (`set`, ...) takes,
/// and a `knob`'s (ELSE's external) of any selector: a GUI's methods are not Pd's `float` class's. The queue refuses
/// with its value refusal, the static schedule refuses the symbol message.
#[test]
fn an_unnamed_gui_cell_keeps_the_refusal() {
    let knob = "#X obj 0 0 knob 50 0 127 0 0 empty empty #dfdfdf #7c7c7c #000000 1 2;";
    let guis = [
        ("#X floatatom 0 0 5 0 0 0 - - - 0;", &["set 5"][..]),
        (
            "#X obj 0 0 nbx 5 14 -1e+37 1e+37 0 0 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0 256;",
            &["set 5"],
        ),
        (
            "#X obj 0 0 hsl 128 15 0 127 0 0 empty empty empty -2 -8 0 10 #fcfcfc #000000 #000000 0 1;",
            &["set 5"],
        ),
        (knob, &["set 5", "foo 1"]),
    ];
    for m in PD {
        for (gui, msgs) in guis {
            for &msg in msgs {
                let p = desugar_gui(&pt(&tbb_gui_patch("r pin", msg, gui), m));
                let e = build_queue(&p)
                    .map(|_| ())
                    .expect_err(&format!("{:?} {} {}: the queue builds", m, gui, msg));
                assert!(
                    e.text().contains(crate::control::host::QUEUE_VALUE_REFUSAL),
                    "{:?} {} {}: {}",
                    m,
                    gui,
                    msg,
                    e
                );
                let p = desugar_gui(&pt(&tbb_gui_patch("loadbang", msg, gui), m));
                assert!(
                    ControlPlan::build(&p).is_err(),
                    "{:?} {} {}: static builds",
                    m,
                    gui,
                    msg
                );
            }
        }
    }
}

/// hvcc mode keeps its refusals: the queue's value refusal and the static schedule's symbol refusal.
#[test]
fn hvcc_mode_keeps_its_refusals() {
    for (msg, inlet) in [("set 5", 0), ("foo 1", 0), ("symbol abc", 1)] {
        let e = queue_refusal(
            &tbb_patch("r pin", msg, "f 3", InletIdx::new(inlet)),
            CompatMode::Hvcc,
        );
        assert!(
            e.contains(crate::control::host::QUEUE_VALUE_REFUSAL),
            "{}: {}",
            msg,
            e
        );
        let e = ControlPlan::build(&pt(
            &tbb_patch("loadbang", msg, "f 3", InletIdx::new(inlet)),
            CompatMode::Hvcc,
        ))
        .expect_err("refused");
        assert!(e.text().contains("hvcc stores"), "{}: {}", msg, e);
    }
}
