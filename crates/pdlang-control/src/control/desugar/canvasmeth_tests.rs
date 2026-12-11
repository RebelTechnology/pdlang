//! `canvasmeth`: the messages sent to a canvas name `pd-<name>`, a GUI method dropped with its warning, every other
//! message refused by name.

use super::super::super::warn::{self, Warning};
use super::super::desugar_gui;
use super::*;
use crate::control::check_lowered_classes_env;
use crate::pdparse::CompatMode;

fn parse_patch_mode(src: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", src).expect("parse");
    p.compat = mode;
    p
}

/// `[loadbang]` into each of `msgs` (message boxes, nodes 1..), beside a `[pd sub]` and `osc~ -> dac~`.
fn patch_of(msgs: &[&str]) -> String {
    let mut s = String::from("#N canvas 0 0 450 300 10;\n#X obj 20 20 loadbang;\n");
    for m in msgs {
        s += &format!("#X msg 20 50 {m};\n");
    }
    s += "#N canvas 0 22 450 300 sub 0;\n#X obj 20 20 f 1;\n#X restore 20 230 pd sub;\n";
    s += "#X obj 20 260 osc~ 440;\n#X obj 20 290 dac~;\n";
    for i in 0..msgs.len() {
        s += &format!("#X connect 0 0 {} 0;\n", i + 1);
    }
    s += &format!("#X connect {} 0 {} 0;\n", msgs.len() + 2, msgs.len() + 3);
    s
}

/// The pass on `src` in `mode`: its patch and the warnings it raised.
fn run(src: &str, mode: CompatMode) -> (Patch, Patch, Vec<Warning>) {
    let p = parse_patch_mode(src, mode);
    let (q, w) = warn::collect(|| lower_pd_canvas_methods(&p));
    (p, q, w)
}

const MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

#[test]
fn the_gui_methods_to_a_sub_patch_name_are_dropped_with_one_warning_each() {
    let src = patch_of(&[
        "\\; pd-sub dirty 0",
        "\\; pd-sub vis 0",
        "\\; pd-sub goprect 0 0 100 100",
        "\\; pd-sub donecanvasdialog 0 0 0",
    ]);
    for mode in MODES {
        let (p, q, w) = run(&src, mode);
        assert_eq!((&q.nodes, &q.edges), (&p.nodes, &p.edges), "{mode:?}");
        let got: Vec<(&str, Option<usize>, String)> =
            w.iter().map(|w| (w.name, w.node, w.text.clone())).collect();
        let want: Vec<(&str, Option<usize>, String)> = ["dirty", "vis", "goprect", "donecanvasdialog"]
            .iter()
            .enumerate()
            .map(|(i, m)| {
                (
                    warn::CANVAS_GUI_METHOD,
                    Some(i + 1),
                    format!(
                        "control: `msg` (node {}): `{}` to the canvas name `pd-sub` dropped: a canvas's GUI method, \
                         which changes only the canvas's window or saved state, and a headless device has no window",
                        i + 1,
                        m
                    ),
                )
            })
            .collect();
        assert_eq!(got, want, "{mode:?}");
        let d = warn::collect(|| desugar_gui(&p)).0;
        check_lowered_classes_env(&d, false, false).unwrap_or_else(|e| panic!("{mode:?}: {e}"));
    }
}

#[test]
fn a_send_box_fed_two_gui_messages_warns_twice_at_the_message_box() {
    let src =
        "#N canvas 0 0 450 300 10;\n#X obj 20 20 loadbang;\n#X msg 20 50 dirty 0 \\, vis 0;\n\
               #X obj 20 80 s pd-sub;\n#N canvas 0 22 450 300 sub 0;\n#X obj 20 20 f 1;\n\
               #X restore 20 230 pd sub;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    for mode in MODES {
        let (p, q, w) = run(src, mode);
        assert_eq!((&q.nodes, &q.edges), (&p.nodes, &p.edges), "{mode:?}");
        let got: Vec<(&str, Option<usize>)> = w.iter().map(|w| (w.name, w.node)).collect();
        assert_eq!(
            got,
            vec![
                (warn::CANVAS_GUI_METHOD, Some(1)),
                (warn::CANVAS_GUI_METHOD, Some(1))
            ],
            "{mode:?}"
        );
        assert!(w[0].text.contains("`dirty` to the canvas name `pd-sub`"));
        assert!(w[1].text.contains("`vis` to the canvas name `pd-sub`"));
    }
}

#[test]
fn the_root_file_name_is_a_canvas_name() {
    let src =
        "#N canvas 0 0 450 300 10;\n#X obj 20 20 loadbang;\n#X msg 20 50 \\; pd-t.pd vis 1;\n\
               #X connect 0 0 1 0;\n";
    let (_, _, w) = run(src, CompatMode::Libpd);
    assert_eq!(w.len(), 1);
    assert!(
        w[0].text.contains("`vis` to the canvas name `pd-t.pd`"),
        "{}",
        w[0].text
    );
}

/// The class check's error on the patch after `desugar_gui`.
fn refusal(src: &str, mode: CompatMode) -> String {
    let d = warn::collect(|| desugar_gui(&parse_patch_mode(src, mode))).0;
    check_lowered_classes_env(&d, false, false).expect_err("refused")
}

#[test]
fn every_other_canvas_method_is_refused_by_name() {
    let cases = [
        (
            "obj 10 10 f 2",
            "obj",
            "an editing method: dynamic patching changes the canvas the compile has built",
        ),
        (
            "connect 0 0 1 0",
            "connect",
            "an editing method: dynamic patching changes the canvas the compile has built",
        ),
        (
            "clear",
            "clear",
            "an editing method: dynamic patching changes the canvas the compile has built",
        ),
        (
            "loadbang",
            "loadbang",
            "it sends `loadbang` to the canvas's boxes again",
        ),
        (
            "menuclose",
            "menuclose",
            "it closes the canvas, deleting its boxes",
        ),
        (
            "editmode 1",
            "editmode",
            "a canvas method pdlang does not model",
        ),
        (
            "bogus 1",
            "bogus",
            "the canvas has no method for it: Pd posts `canvas: no method for 'bogus'`",
        ),
        (
            "5",
            "float",
            "the canvas has no method for it: Pd posts `canvas: no method for 'float'`",
        ),
    ];
    for mode in MODES {
        for (msg, sel, why) in cases {
            let src = patch_of(&[&format!("\\; pd-sub {msg}")]);
            let e = refusal(&src, mode);
            let want = format!(
                "control: `msg` (node 1): `{sel}` sent to the canvas name `pd-sub` ({why}) is not supported in \
                 libpd / pdlang mode"
            );
            assert!(e.contains(&want), "{mode:?} {msg}: {e}");
        }
    }
}

#[test]
fn a_box_with_two_refused_messages_is_one_refusal() {
    let src = patch_of(&["\\; pd-sub obj 10 10 f 2 \\, clear"]);
    let (p, q, w) = run(&src, CompatMode::Libpd);
    assert!(w.is_empty(), "{w:?}");
    let added: Vec<&Node> = q.nodes.iter().skip(p.nodes.len()).collect();
    assert_eq!(added.len(), 1, "{added:?}");
    assert_eq!(added[0].name, super::super::iemmeth::IEMMETH_REFUSED);
    assert_eq!(
        added[0].args,
        vec![Arg::Sym("msg".to_string()), Arg::Num(1.0)]
    );
    assert!(added[0].body[0].starts_with("`obj` sent to the canvas name `pd-sub`"));
}

#[test]
fn a_dollar_selector_and_a_send_fed_by_a_receive_are_refused() {
    let src = "#N canvas 0 0 450 300 10;\n#X obj 20 20 r x;\n#X msg 20 50 \\$1 0;\n#X obj 20 80 s pd-sub;\n\
               #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    let e = refusal(src, CompatMode::Libpd);
    assert!(
        e.contains(
            "control: `msg` (node 1): a message whose selector `$1` is a `$` argument, sent to the canvas name \
             `pd-sub`, may call any canvas method: not supported in libpd / pdlang mode"
        ),
        "{e}"
    );
    let src = "#N canvas 0 0 450 300 10;\n#X obj 20 20 r x;\n#X obj 20 80 s pd-sub;\n#X connect 0 0 1 0;\n";
    let e = refusal(src, CompatMode::Pdlang);
    assert!(
        e.contains(
            "control: `s` (node 1): a message from `r` (node 0) to the canvas name `pd-sub`, whose selector the \
             compile does not know, may call any canvas method: not supported in libpd / pdlang mode"
        ),
        "{e}"
    );
}

#[test]
fn hvcc_mode_and_other_names_are_left_alone() {
    let src = patch_of(&["\\; pd-sub obj 10 10 f 2", "\\; pd-sub vis 0"]);
    let (p, q, w) = run(&src, CompatMode::Hvcc);
    assert_eq!((&q.nodes, &q.edges), (&p.nodes, &p.edges));
    assert!(w.is_empty(), "{w:?}");
    let src = patch_of(&["\\; pd-dsp-started obj 1", "\\; pd- vis 0", "\\; sub vis 0"]);
    for mode in MODES {
        let (p, q, w) = run(&src, mode);
        assert_eq!((&q.nodes, &q.edges), (&p.nodes, &p.edges), "{mode:?}");
        assert!(w.is_empty(), "{mode:?} {w:?}");
    }
    assert_eq!(warn::CANVAS_GUI_METHOD, "canvas-gui-method");
    assert!(warn::is_name(warn::CANVAS_GUI_METHOD));
}
