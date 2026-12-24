//! A value GUI whose receive name has no in-patch sender is host input in every mode ([`desugar_gui`]): `floatatom`,
//! `tgl`, `bng` and the IEM value GUIs become their library body behind a generated `receive`, whatever their output
//! reaches; a `symbolatom` / `listbox` receive nothing sends to never fires, with a `host-symbol-receive` warning. The
//! rows vs libpd: the compliance suite's p310 rows (`tests/cases/vanobj.mk`, `tests/patches/vanobj/p310*`); the same shapes
//! vs hvcc through `tests/tools/param_vectors.py` (their goldens are kept outside this repository).

use super::*;
use crate::control::{hv_hash_str, warn, ControlPlan};
use crate::pdparse::CompatMode;
use pdlang_front::ids::NodeId;

const MODES: [CompatMode; 3] = [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang];

fn pp(text: &str, mode: CompatMode) -> Patch {
    let mut p =
        crate::pdtree::parse_patch_file("t.pd", &format!("#N canvas 0 0 450 300 12;\n{}", text))
            .expect("parses");
    p.compat = mode;
    p
}

/// `gui` (node 0) into an `osc~`'s frequency (node 1) -> `dac~` (node 2).
fn into_osc(gui: &str) -> String {
    format!(
        "{}\n#X obj 50 70 osc~;\n#X obj 50 150 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        gui
    )
}

/// The generated `receive`s of `d` with the GUI node each feeds.
fn receives(d: &Patch) -> Vec<(String, usize)> {
    d.nodes
        .iter()
        .filter(|n| n.name == "receive" && n.body.first().map(|s| s.as_str()) == Some(GUI_GEN_TAG))
        .map(|n| {
            let to = d
                .edges
                .iter()
                .find(|e| e.src_node == n.index)
                .expect("wired")
                .dst_node;
            (format!("{:?}", n.args), to.untyped())
        })
        .collect()
}

const FATOM: &str = "#X floatatom 50 30 5 0 0 0 - freq - 0;";
const TGL: &str = "#X obj 50 30 tgl 15 0 empty freq empty 17 7 0 10 #fcfcfc #000000 #000000 0 1;";
const BNG: &str =
    "#X obj 50 30 bng 15 250 50 0 empty freq empty 17 7 0 10 #fcfcfc #000000 #000000;";
const NBX: &str =
    "#X obj 50 30 nbx 5 14 -1e+37 1e+37 0 0 empty freq empty 0 -8 0 10 #fcfcfc #000000 #000000 0 256;";

/// Each class, with its receive name `freq` and no sender, driving a signal object: in every mode the GUI is its
/// library body (`f`, `float 0`, a `tgl` / `bng` with its names cleared) and a generated `receive freq` feeds it.
#[test]
fn each_value_gui_with_an_unsent_receive_name_is_host_input_in_every_mode() {
    for mode in MODES {
        for (gui, class) in [(FATOM, "f"), (TGL, "tgl"), (BNG, "bng"), (NBX, "float")] {
            let d = desugar_gui(&pp(&into_osc(gui), mode));
            let n = d.node(NodeId::new(0)).expect("the GUI");
            assert_eq!(
                (n.kind, n.name.as_str()),
                (NodeKind::Object, class),
                "{:?} {}",
                mode,
                gui
            );
            assert!(
                !n.args.iter().any(|a| *a == Arg::Sym("freq".into())),
                "{:?} {}: the name moves to the receive",
                mode,
                gui
            );
            assert_eq!(
                receives(&d),
                vec![(format!("{:?}", vec![Arg::Sym("freq".into())]), 0)],
                "{:?} {}",
                mode,
                gui
            );
        }
    }
}

/// hvcc mode's run-time queue makes each such receive a host receiver: one dispatch target taking five messages (a bang and
/// 1..4 floats).
#[test]
fn the_generated_receive_is_a_host_receiver_on_the_queue() {
    for gui in [FATOM, TGL, BNG] {
        let p = pp(&into_osc(gui), CompatMode::Hvcc);
        let q = ControlPlan::build(&desugar_gui(&p))
            .expect("builds")
            .expect("a plan")
            .queue
            .expect("a run-time queue plan");
        let n = q
            .targets
            .iter()
            .filter(|t| t.host == Some(hv_hash_str("freq")))
            .map(|t| {
                (0..=crate::control::HOST_MAX_FLOATS)
                    .filter(|n| t.host_takes(*n))
                    .count()
            })
            .sum::<usize>();
        assert_eq!(n, 5, "{}", gui);
    }
}

/// A GUI with a send name and no outgoing connection: its value leaves through the send, so it is host input too.
#[test]
fn a_send_name_counts_as_the_value_leaving() {
    for mode in MODES {
        let d = desugar_gui(&pp(
            "#X floatatom 50 30 5 0 0 0 - freq fout 0;\n#X obj 50 70 r fout;\n#X obj 50 100 osc~;\n\
             #X obj 50 150 dac~;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
            mode,
        ));
        assert_eq!(
            d.node(NodeId::new(0)).map(|n| n.name.as_str()),
            Some("f"),
            "{:?}",
            mode
        );
        assert!(d
            .nodes
            .iter()
            .any(|n| n.name == "send" && n.args == vec![Arg::Sym("fout".into())]));
        assert_eq!(receives(&d).len(), 1, "{:?}", mode);
    }
}

/// Kept exactly as before: an unnamed `bng` / `tgl` (not a candidate at all), a GUI with an in-patch sender (lowered as
/// before, its receive fed by the `s`), two GUIs sharing one receive name (left as they were in hvcc mode), and a GUI
/// whose value never leaves it (left as it was: its refusal stands).
#[test]
fn the_other_shapes_keep_todays_behaviour() {
    for mode in MODES {
        for gui in [
            "#X obj 50 30 bng 15 250 50 0 empty empty empty 17 7 0 10 #fcfcfc #000000 #000000;",
            "#X obj 50 30 tgl 15 0 empty empty empty 17 7 0 10 #fcfcfc #000000 #000000 0 1;",
        ] {
            let p = pp(&into_osc(gui), mode);
            assert_eq!(desugar_gui(&p).nodes, p.nodes, "{:?} {}", mode, gui);
        }
        // an in-patch sender
        let p = pp(
            &format!(
                "{}\n#X obj 50 70 osc~;\n#X obj 50 150 dac~;\n#X obj 150 10 loadbang;\n#X msg 150 40 440;\n\
                 #X obj 150 70 s freq;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n\
                 #X connect 4 0 5 0;\n",
                TGL
            ),
            mode,
        );
        let d = desugar_gui(&p);
        assert_eq!(receives(&d).len(), 1, "{:?}", mode);
        // two GUIs on one receive name
        let p = pp(
            &format!(
                "{}\n{}\n#X obj 50 70 osc~;\n#X obj 50 150 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n\
                 #X connect 2 0 3 0;\n",
                FATOM, TGL
            ),
            mode,
        );
        let d = desugar_gui(&p);
        // hvcc mode leaves both as they were; the pd modes lower both, each behind a receive of the name
        // (desugar/atomshare_tests.rs)
        let pd = mode != CompatMode::Hvcc;
        assert_eq!(
            d.node(NodeId::new(0)).map(|n| n.name.as_str()),
            Some(if pd { "f" } else { "floatatom" }),
            "{:?}",
            mode
        );
        assert_eq!(
            d.node(NodeId::new(1)).map(|n| n.name.as_str()),
            Some("tgl"),
            "{:?}",
            mode
        );
        assert_eq!(receives(&d).len(), if pd { 2 } else { 0 }, "{:?}", mode);
        // the value never leaves (no outgoing connection, no send name): hvcc mode keeps the box for its refusal, the
        // pd modes make it a comment that keeps the receive name (it has no effect)
        let p = pp(TGL, mode);
        let d = desugar_gui(&p);
        if mode == CompatMode::Hvcc {
            assert_eq!(d.nodes, p.nodes, "{:?}", mode);
        } else {
            assert_eq!(
                d.node(NodeId::new(0))
                    .map(|n| (n.name.as_str(), n.body.clone())),
                Some((
                    "text",
                    vec![GUI_DISPLAY_TAG.to_string(), "freq".to_string()]
                )),
                "{:?}",
                mode
            );
        }
    }
}

/// A `symbolatom` / `listbox` with a receive name nothing sends to and no incoming connection: one
/// `host-symbol-receive` warning naming it; the pd modes turn it into a comment (it never outputs), hvcc mode builds a
/// `symbolatom` as pd2hv does. With an incoming connection, or with an in-patch sender of the name, no warning and the
/// box is left for its refusal.
#[test]
fn a_symbol_box_receive_nothing_sends_to_never_fires_with_a_warning() {
    let sat =
        "#X symbolatom 50 30 10 0 0 0 - name - 0;\n#X obj 50 60 print got;\n#X connect 0 0 1 0;\n";
    let lb =
        "#X listbox 50 30 20 0 0 0 - name - 0;\n#X obj 50 60 print got;\n#X connect 0 0 1 0;\n";
    for mode in MODES {
        for (text, what) in [(sat, "symbol"), (lb, "list")] {
            if what == "list" && mode == CompatMode::Hvcc {
                continue; // hvcc does not parse a `#X listbox` record
            }
            let (d, w) = warn::collect(|| desugar_gui(&pp(text, mode)));
            assert_eq!(w.len(), 1, "{:?} {}: {:?}", mode, what, w);
            assert_eq!(w[0].name, warn::HOST_SYMBOL_RECEIVE);
            assert_eq!(w[0].node, Some(NodeId::new(0)));
            assert!(
                w[0].text.contains(&format!(
                    "the receive name `name` of a {} box never fires",
                    what
                )),
                "{}",
                w[0].text
            );
            let n = d.node(NodeId::new(0)).expect("the box");
            if mode.follows_pd() {
                assert_eq!(
                    (n.kind, n.name.as_str()),
                    (NodeKind::Placeholder, "text"),
                    "{:?}",
                    mode
                );
                assert!(
                    !d.edges.iter().any(|e| e.src_node == NodeId::new(0)),
                    "{:?}",
                    mode
                );
            } else {
                assert_eq!(n.name, crate::control::prims::HV_SYMATOM);
            }
        }
        // fed by a connection from a live box: left as it was, no warning (fed by a message box nothing is wired
        // into, it never sends: desugar/neverfire_tests.rs)
        let fed = "#X symbolatom 50 30 10 0 0 0 - name - 0;\n#X obj 50 60 print got;\n#X msg 50 0 symbol a;\n\
                   #X obj 150 0 loadbang;\n#X connect 0 0 1 0;\n#X connect 2 0 0 0;\n#X connect 3 0 2 0;\n";
        let (d, w) = warn::collect(|| desugar_gui(&pp(fed, mode)));
        assert!(w.is_empty(), "{:?}: {:?}", mode, w);
        assert!(d
            .nodes
            .iter()
            .any(|n| n.name == "symbolatom" || n.name == crate::control::prims::HV_SYMATOM));
        // an in-patch sender of the name: no warning
        let sent = "#X symbolatom 50 30 10 0 0 0 - name - 0;\n#X obj 50 60 print got;\n#X obj 150 0 loadbang;\n\
                    #X msg 150 30 symbol a;\n#X obj 150 60 s name;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n\
                    #X connect 3 0 4 0;\n";
        let (_, w) = warn::collect(|| desugar_gui(&pp(sent, mode)));
        assert!(w.is_empty(), "{:?}: {:?}", mode, w);
    }
}

/// A display (a `floatatom` fed by an in-patch `s` of its receive name, its value never leaving it) has no effect: it
/// becomes a comment in every mode, also when a plain `r` shares the name (I07.phase.vocoder's `window-size` box); the
/// `r` is untouched.
#[test]
fn a_display_beside_a_receive_of_its_name_becomes_a_comment() {
    let text = "#X floatatom 50 30 7 0 0 0 - wsize - 0;\n#X obj 150 0 loadbang;\n#X msg 150 30 1024;\n\
                #X obj 150 60 s wsize;\n#X obj 250 0 r wsize;\n#X obj 250 30 print w;\n#X connect 1 0 2 0;\n\
                #X connect 2 0 3 0;\n#X connect 4 0 5 0;\n";
    for mode in MODES {
        let p = pp(text, mode);
        let d = desugar_gui(&p);
        let n = d.node(NodeId::new(0)).expect("the box");
        assert_eq!(
            (n.kind, n.name.as_str()),
            (NodeKind::Placeholder, "text"),
            "{:?}",
            mode
        );
        assert!(receives(&d).is_empty(), "{:?}", mode);
        assert_eq!(d.node(NodeId::new(4)), p.node(NodeId::new(4)), "{:?}", mode);
    }
}

/// `gui` (node 0) beside a plain `[r vol]` (node 1) into a `[*~ 0]`'s right inlet (node 3), an `osc~` (node 2) on
/// its left, into `dac~` (node 4): rjlib's pd/soundoutput.pd shape (`tests/patches/hslnm/`).
fn beside_plain_receive(gui: &str) -> String {
    format!(
        "{}\n#X obj 30 80 r vol;\n#X obj 30 120 osc~ 440;\n#X obj 30 160 *~ 0;\n#X obj 30 200 dac~;\n\
         #X connect 1 0 3 1;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
        gui
    )
}

const HSL_SAME: &str =
    "#X obj 30 30 hsl 50 15 0.25 1 0 0 vol vol empty 0 -8 0 10 #fcfcfc #000000 #000000 0 1;";

/// libpd / pdlang mode: an `hsl` whose send name is its receive name (Pd clears its `x_put_in2out`) is its body
/// `float x_min` behind a generated `receive vol -> [route bang set]` (a bang outputs: inlet 0; a float or `set`
/// only stores: inlet 1) and before a generated `send vol`, beside the plain `[r vol]`. hvcc mode keeps the box.
#[test]
fn a_send_equal_to_receive_float_gui_is_lowered_with_its_echo_in_the_pd_modes() {
    for mode in MODES {
        let d = desugar_gui(&pp(&beside_plain_receive(HSL_SAME), mode));
        let n = d.node(NodeId::new(0)).expect("the GUI");
        if mode == CompatMode::Hvcc {
            assert_eq!(n.name, "hsl", "hvcc mode keeps it");
            assert!(receives(&d).is_empty());
            continue;
        }
        assert_eq!(
            (n.name.as_str(), n.args.as_slice()),
            ("float", [Arg::Num(0.25)].as_slice()),
            "{:?}",
            mode
        );
        let recv = d
            .nodes
            .iter()
            .find(|n| {
                n.name == "receive" && n.body.first().map(|s| s.as_str()) == Some(GUI_GEN_TAG)
            })
            .expect("a generated receive");
        assert_eq!(recv.args, vec![Arg::Sym("vol".into())]);
        assert_eq!(recv.body[2], "0", "it binds at the GUI's place");
        let route = d
            .edges
            .iter()
            .find(|e| e.src_node == recv.index)
            .map(|e| e.dst_node)
            .and_then(|i| d.node(i))
            .expect("the receive feeds a node");
        assert_eq!(
            (route.name.as_str(), route.args.as_slice()),
            (
                "route",
                [Arg::Sym("bang".into()), Arg::Sym("set".into())].as_slice()
            )
        );
        let mut into: Vec<(usize, usize)> = d
            .edges
            .iter()
            .filter(|e| e.src_node == route.index)
            .map(|e| {
                assert_eq!(e.dst_node, NodeId::new(0));
                (e.src_outlet.index(), e.dst_inlet.index())
            })
            .collect();
        into.sort();
        assert_eq!(into, vec![(0, 0), (1, 1), (2, 1)], "{:?}", mode);
        let send = d
            .edges
            .iter()
            .filter(|e| e.src_node == NodeId::new(0))
            .filter_map(|e| d.node(e.dst_node))
            .find(|n| n.name == "send")
            .expect("a generated send");
        assert_eq!(send.args, vec![Arg::Sym("vol".into())]);
        assert_eq!(
            d.node(NodeId::new(1)).map(|n| n.name.as_str()),
            Some("r"),
            "the plain receive stays"
        );
    }
}

/// libpd / pdlang mode: a GUI with no send name and no connection out has no effect whatever reaches its receive name: a
/// comment that keeps the name (`GUI_DISPLAY_TAG`), for every value GUI class. hvcc mode keeps it.
#[test]
fn a_gui_with_no_send_name_and_no_output_is_a_display_comment_in_the_pd_modes() {
    for gui in [
        "#X obj 30 30 hsl 50 15 0 1 0 0 empty vol empty 0 -8 0 10 #fcfcfc #000000 #000000 0 1;",
        "#X obj 30 30 nbx 5 14 -1e+37 1e+37 0 0 empty vol empty 0 -8 0 10 #fcfcfc #000000 #000000 0 256;",
        "#X obj 30 30 tgl 15 0 empty vol empty 17 7 0 10 #fcfcfc #000000 #000000 0 1;",
        "#X floatatom 30 30 5 0 0 0 - vol - 0;",
    ] {
        for mode in MODES {
            let d = desugar_gui(&pp(&beside_plain_receive(gui), mode));
            let n = d.node(NodeId::new(0)).expect("the GUI");
            if mode == CompatMode::Hvcc {
                assert_ne!(n.name, "text", "{}: hvcc mode keeps it", gui);
                continue;
            }
            assert_eq!(
                (n.kind, n.name.as_str(), n.body.as_slice()),
                (
                    NodeKind::Placeholder,
                    "text",
                    [GUI_DISPLAY_TAG.to_string(), "vol".to_string()].as_slice()
                ),
                "{:?} {}",
                mode,
                gui
            );
            assert!(receives(&d).is_empty(), "{:?} {}", mode, gui);
        }
    }
}

/// The value each send == receive float GUI sends on its first bang (Pd's creation value with the init flag clear), and
/// the records it does not take: an init flag set (the GUI sends at load), a short record, another class.
#[test]
fn echo_start_values_follow_each_class_creation() {
    let node = |text: &str| {
        let p = pp(text, CompatMode::Libpd);
        p.node(NodeId::new(0)).expect("a box").clone()
    };
    let cases: [(&str, Option<f32>); 9] = [
        (HSL_SAME, Some(0.25)),
        (
            "#X obj 0 0 vsl 15 128 100 0 0 0 v v empty 0 -9 0 10 #fcfcfc #000000 #000000 0 1;",
            Some(100.0),
        ),
        (
            "#X obj 0 0 hsl 128 15 0 50 1 0 v v empty 0 -9 0 10 #fcfcfc #000000 #000000 0 1;",
            Some(0.5),
        ),
        (
            "#X obj 0 0 nbx 5 14 5 100 0 0 v v empty 0 -8 0 10 #fcfcfc #000000 #000000 0 256;",
            Some(5.0),
        ),
        (
            "#X obj 0 0 nbx 5 14 -10 -5 0 0 v v empty 0 -8 0 10 #fcfcfc #000000 #000000 0 256;",
            Some(-5.0),
        ),
        (
            "#X obj 0 0 hradio 15 1 0 8 v v empty 0 -8 0 10 #fcfcfc #000000 #000000 3;",
            Some(3.0),
        ),
        (
            "#X obj 0 0 hradio 15 1 1 8 v v empty 0 -8 0 10 #fcfcfc #000000 #000000 3;",
            None,
        ),
        (
            "#X obj 0 0 hsl 50 15 0 1 0 1 v v empty 0 -8 0 10 #fcfcfc #000000 #000000 0 1;",
            None,
        ),
        (
            "#X obj 0 0 tgl 15 0 v v empty 17 7 0 10 #fcfcfc #000000 #000000 0 1;",
            None,
        ),
    ];
    for (text, want) in cases {
        assert_eq!(echo_start_value(&node(text)), want, "{}", text);
    }
    assert_eq!(echo_start_value(&node("#X obj 0 0 hsl 50 15 v v;")), None);
}

/// A send == receive GUI with its init flag set, or with a connection into it, keeps its refusal in every mode: at load
/// (or on a bang into its inlet) it sends to the name, which these shapes do not lower.
#[test]
fn a_send_equal_to_receive_gui_with_init_or_an_input_keeps_its_refusal() {
    let init =
        "#X obj 30 30 hsl 50 15 0 1 0 1 vol vol empty 0 -8 0 10 #fcfcfc #000000 #000000 0 1;";
    let fed = beside_plain_receive(HSL_SAME).replace(
        "#X connect 1 0 3 1;",
        "#X obj 200 0 loadbang;\n#X connect 5 0 0 0;\n#X connect 1 0 3 1;",
    );
    for mode in MODES {
        for text in [beside_plain_receive(init), fed.clone()] {
            let d = desugar_gui(&pp(&text, mode));
            assert_eq!(
                d.node(NodeId::new(0)).map(|n| n.name.as_str()),
                Some("hsl"),
                "{:?} {}",
                mode,
                text
            );
        }
    }
}
