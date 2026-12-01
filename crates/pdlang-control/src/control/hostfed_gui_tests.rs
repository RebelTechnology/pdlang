//! A value GUI whose receive name has no in-patch sender is host input in every mode ([`desugar_gui`]): `floatatom`,
//! `tgl`, `bng` and the IEM value GUIs become their library body behind a generated `receive`, whatever their output
//! reaches; a `symbolatom` / `listbox` receive nothing sends to never fires, with a `host-symbol-receive` warning. The
//! rows vs libpd: the compliance suite's p310 rows (`tests/cases/vanobj.mk`, `tests/patches/vanobj/p310*`); the same shapes
//! vs hvcc through `harness/param_vectors.py` (goldens: `harness/testdata/simvalue-cycle285/goldens/`).

use super::*;
use crate::control::{hv_hash_str, warn, ControlPlan};
use crate::pdparse::CompatMode;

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
            (format!("{:?}", n.args), to)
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
            let n = d.node(0).expect("the GUI");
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
        assert_eq!(d.node(0).map(|n| n.name.as_str()), Some("f"), "{:?}", mode);
        assert!(d
            .nodes
            .iter()
            .any(|n| n.name == "send" && n.args == vec![Arg::Sym("fout".into())]));
        assert_eq!(receives(&d).len(), 1, "{:?}", mode);
    }
}

/// Kept exactly as before: an unnamed `bng` / `tgl` (not a candidate at all), a GUI with an in-patch sender (lowered as
/// before, its receive fed by the `s`), two GUIs sharing one receive name (both left as they were), and a GUI whose
/// value never leaves it (left as it was: its refusal stands).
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
        assert_eq!(
            d.node(0).map(|n| n.name.as_str()),
            Some("floatatom"),
            "{:?}",
            mode
        );
        assert_eq!(
            d.node(1).map(|n| n.name.as_str()),
            Some("tgl"),
            "{:?}",
            mode
        );
        assert!(receives(&d).is_empty(), "{:?}", mode);
        // the value never leaves (no outgoing connection, no send name)
        let p = pp(TGL, mode);
        assert_eq!(desugar_gui(&p).nodes, p.nodes, "{:?}", mode);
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
            assert_eq!(w[0].node, Some(0));
            assert!(
                w[0].text.contains(&format!(
                    "the receive name `name` of a {} box never fires",
                    what
                )),
                "{}",
                w[0].text
            );
            let n = d.node(0).expect("the box");
            if mode.follows_pd() {
                assert_eq!(
                    (n.kind, n.name.as_str()),
                    (NodeKind::Placeholder, "text"),
                    "{:?}",
                    mode
                );
                assert!(!d.edges.iter().any(|e| e.src_node == 0), "{:?}", mode);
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
        let n = d.node(0).expect("the box");
        assert_eq!(
            (n.kind, n.name.as_str()),
            (NodeKind::Placeholder, "text"),
            "{:?}",
            mode
        );
        assert!(receives(&d).is_empty(), "{:?}", mode);
        assert_eq!(d.node(4), p.node(4), "{:?}", mode);
    }
}
