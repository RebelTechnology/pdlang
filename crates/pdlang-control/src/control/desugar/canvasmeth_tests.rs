//! `canvasmeth`: the messages sent to a canvas name `pd-<name>`, a GUI method dropped with its warning, every other
//! message refused by name.

use super::super::super::warn::{self, Warning};
use super::super::desugar_gui;
use super::*;
use crate::control::check_lowered_classes_env;
use crate::pdparse::CompatMode;
use pdlang_front::ids::NodeId;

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
        let got: Vec<(&str, Option<usize>, String)> = w
            .iter()
            .map(|w| (w.name, w.node.map(|n| n.untyped()), w.text.clone()))
            .collect();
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
        let got: Vec<(&str, Option<usize>)> = w
            .iter()
            .map(|w| (w.name, w.node.map(|n| n.untyped())))
            .collect();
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
    check_lowered_classes_env(&d, false, false)
        .expect_err("refused")
        .into_text()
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

/// The refused box becomes the one refusal node, at its own index and without its connections; the other boxes
/// and connections stay.
#[test]
fn a_box_with_two_refused_messages_is_one_refusal() {
    let src = patch_of(&["\\; pd-sub obj 10 10 f 2 \\, clear", "\\; pd-sub vis 0"]);
    let (p, q, w) = run(&src, CompatMode::Libpd);
    assert_eq!(w.len(), 1, "{w:?}");
    assert_eq!(w[0].node, Some(NodeId::new(2)));
    assert_eq!(q.nodes.len(), p.nodes.len());
    let r = &q.nodes[1];
    assert_eq!(
        (r.index, r.kind, r.name.as_str()),
        (
            NodeId::new(1),
            NodeKind::Object,
            super::super::iemmeth::IEMMETH_REFUSED
        )
    );
    assert_eq!(r.args, vec![Arg::Sym("msg".to_string()), Arg::Num(1.0)]);
    assert_eq!(r.body.len(), 1);
    assert!(r.body[0].starts_with("`obj` sent to the canvas name `pd-sub`"));
    assert_eq!(q.nodes[2..], p.nodes[2..]);
    let kept: Vec<&crate::pdparse::Edge> = p
        .edges
        .iter()
        .filter(|e| e.src_node != NodeId::new(1) && e.dst_node != NodeId::new(1))
        .collect();
    assert_eq!(q.edges.iter().collect::<Vec<_>>(), kept);
}

/// A message box into `[s pd-sub]`: a GUI method warns at the message box, any other message is refused at the
/// send, naming the message box, one error per send.
#[test]
fn a_send_box_is_refused_at_the_send() {
    let src = "#N canvas 0 0 450 300 10;\n#X obj 20 20 loadbang;\n#X msg 20 50 vis 0 \\, clear;\n\
               #X obj 20 80 s pd-sub;\n#X msg 120 50 obj 1 2 f;\n#X obj 120 80 s pd-sub;\n\
               #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 0 0 3 0;\n#X connect 3 0 4 0;\n";
    for mode in MODES {
        let (_, q, w) = run(src, mode);
        assert_eq!(
            w.iter().map(|w| w.node).collect::<Vec<_>>(),
            vec![Some(NodeId::new(1))],
            "{mode:?}"
        );
        let refused: Vec<(usize, Vec<Arg>, Vec<String>)> = q
            .nodes
            .iter()
            .filter(|n| n.name == super::super::iemmeth::IEMMETH_REFUSED)
            .map(|n| (n.index.untyped(), n.args.clone(), n.body.clone()))
            .collect();
        let want = |s: usize, m: usize, sel: &str| {
            (
                s,
                vec![Arg::Sym("s".to_string()), Arg::Num(s as f64)],
                vec![format!(
                    "`{sel}` from `msg` (node {m}) sent to the canvas name `pd-sub` (an editing method: dynamic \
                     patching changes the canvas the compile has built) is not supported in libpd / pdlang mode"
                )],
            )
        };
        assert_eq!(
            refused,
            vec![want(2, 1, "clear"), want(4, 3, "obj")],
            "{mode:?}"
        );
    }
}

#[test]
fn a_dollar_selector_and_a_send_fed_by_a_receive_are_refused() {
    let src = "#N canvas 0 0 450 300 10;\n#X obj 20 20 r x;\n#X msg 20 50 \\$1 0;\n#X obj 20 80 s pd-sub;\n\
               #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    let e = refusal(src, CompatMode::Libpd);
    assert!(
        e.contains(
            "control: `s` (node 2): a message whose selector `$1` is a `$` argument from `msg` (node 1), sent to \
             the canvas name `pd-sub`, may call any canvas method: not supported in libpd / pdlang mode"
        ),
        "{e}"
    );
    let src =
        "#N canvas 0 0 450 300 10;\n#X obj 20 20 loadbang;\n#X msg 20 50 \\; pd-sub \\$1 0;\n\
               #X connect 0 0 1 0;\n";
    let e = refusal(src, CompatMode::Pdlang);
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

/// `click` to a canvas name is refused here, except in a patch with an ELSE `click` box, whose own refusal
/// (`ext_q::else_click_refusal`) names it: the patch is left as it is.
#[test]
fn click_is_left_to_else_clicks_refusal() {
    let src = patch_of(&["\\; pd-sub click"]);
    let e = refusal(&src, CompatMode::Libpd);
    assert!(
        e.contains(
            "`click` sent to the canvas name `pd-sub` (a canvas method pdlang does not model)"
        ),
        "{e}"
    );
    let src = "#N canvas 0 0 450 300 10;\n#X obj 20 20 loadbang;\n#X msg 20 50 click;\n#X obj 20 80 s pd-t.pd;\n\
               #X obj 20 110 else/click;\n#X obj 20 140 print out1;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
               #X connect 3 0 4 0;\n";
    for mode in MODES {
        let (p, q, w) = run(src, mode);
        assert_eq!((&q.nodes, &q.edges), (&p.nodes, &p.edges), "{mode:?}");
        assert!(w.is_empty(), "{mode:?} {w:?}");
    }
}

/// `[loadbang]` into each of `msgs` (message boxes, nodes 1..), each of `sends` fed by the message box above it,
/// then `[<setname>]` (`setname`: its class and arguments) and `osc~ -> dac~`.
fn setname_patch(setname: &str, msgs: &[(&str, bool)]) -> String {
    let mut s = String::from("#N canvas 0 0 450 300 10;\n#X obj 20 20 loadbang;\n");
    let mut wires = Vec::new();
    let mut i = 1;
    for (m, send) in msgs {
        s += &format!("#X msg 20 50 {m};\n");
        wires.push((0, i));
        if *send {
            s += "#X obj 20 80 s cnv;\n";
            wires.push((i, i + 1));
            i += 1;
        }
        i += 1;
    }
    s += &format!("#X obj 300 20 {setname};\n#X obj 20 260 osc~ 440;\n#X obj 20 290 dac~;\n");
    wires.push((i + 1, i + 2));
    for (a, b) in wires {
        s += &format!("#X connect {a} 0 {b} 0;\n");
    }
    s
}

/// The node of class `else/canvas.setname` or `canvas.setname` in `p`, if any.
fn setname_node(p: &Patch) -> Option<&Node> {
    p.nodes.iter().find(|n| n.name.ends_with("canvas.setname"))
}

/// The GUI methods sent to a `canvas.setname` name, from a `;` part and through an `[s]`, are dropped with one
/// warning each at the message box; the box is removed (a comment at its index) and the patch passes the class
/// check.
#[test]
fn the_gui_methods_to_a_canvas_setname_name_are_dropped() {
    let methods = [
        "dirty 1",
        "vis 0",
        "goprect 51 100 60 40",
        "donecanvasdialog 1 -1 3 0 -1 1 1 60 40 150 150",
    ];
    for send in [false, true] {
        let msgs: Vec<String> = methods
            .iter()
            .map(|m| {
                if send {
                    m.to_string()
                } else {
                    format!("\\; cnv {m}")
                }
            })
            .collect();
        let msgs: Vec<(&str, bool)> = msgs.iter().map(|m| (m.as_str(), send)).collect();
        let src = setname_patch("else/canvas.setname cnv 1", &msgs);
        for mode in MODES {
            let (p, q, w) = run(&src, mode);
            let got: Vec<(&str, Option<usize>, String)> = w
                .iter()
                .map(|w| (w.name, w.node.map(|n| n.untyped()), w.text.clone()))
                .collect();
            let step = if send { 2 } else { 1 };
            let want: Vec<(&str, Option<usize>, String)> = methods
                .iter()
                .enumerate()
                .map(|(i, m)| {
                    let at = 1 + i * step;
                    (
                        warn::CANVAS_GUI_METHOD,
                        Some(at),
                        format!(
                            "control: `msg` (node {at}): `{}` to the canvas name `cnv` dropped: a canvas's GUI \
                             method, which changes only the canvas's window or saved state, and a headless device \
                             has no window",
                            m.split(' ').next().unwrap()
                        ),
                    )
                })
                .collect();
            assert_eq!(got, want, "{mode:?} send={send}");
            let g = setname_node(&p).expect("the box").index;
            let n = q.node(g).expect("its index kept");
            assert_eq!(
                (&n.kind, n.name.as_str()),
                (&NodeKind::Placeholder, "text"),
                "{mode:?}"
            );
            assert_eq!(q.edges, p.edges, "{mode:?}");
            let d = warn::collect(|| desugar_gui(&p));
            assert!(
                !d.1.iter().any(|w| w.name == warn::DROPPED_BOX),
                "{mode:?} {:?}",
                d.1
            );
            check_lowered_classes_env(&d.0, false, false)
                .unwrap_or_else(|e| panic!("{mode:?}: {e}"));
        }
    }
}

/// `obj`, `connect`, `clear` and a selector the canvas has no method for, sent to a `canvas.setname` name, are
/// refused by name, one error per box; a nameless `canvas.setname` binds nothing, its box removed.
#[test]
fn every_other_message_to_a_canvas_setname_name_is_refused() {
    let cases = [
        (
            "obj 10 10 f",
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
            "vis_size 10 20",
            "vis_size",
            "the canvas has no method for it: Pd posts `canvas: no method for 'vis_size'`",
        ),
    ];
    for (msg, sel, why) in cases {
        let src = setname_patch(
            "else/canvas.setname cnv",
            &[(&format!("\\; cnv {msg}"), false)],
        );
        let e = refusal(&src, CompatMode::Libpd);
        assert!(
            e.contains(&format!(
                "control: `msg` (node 1): `{sel}` sent to the canvas name `cnv` ({why}) is not supported in libpd / \
                 pdlang mode"
            )),
            "{e}"
        );
        let src = setname_patch("else/canvas.setname cnv", &[(msg, true)]);
        let e = refusal(&src, CompatMode::Pdlang);
        assert!(
            e.contains(&format!(
                "control: `s` (node 2): `{sel}` from `msg` (node 1) sent to the canvas name `cnv` ({why}) is not \
                 supported in libpd / pdlang mode"
            )),
            "{e}"
        );
    }
    let src = setname_patch("else/canvas.setname", &[("\\; cnv obj 10 10 f", false)]);
    for mode in MODES {
        let (p, q, w) = run(&src, mode);
        assert!(w.is_empty(), "{mode:?} {w:?}");
        let g = setname_node(&p).expect("the box").index;
        assert_eq!(q.node(g).map(|n| n.name.as_str()), Some("text"), "{mode:?}");
        assert_eq!(q.node(NodeId::new(1)), p.node(NodeId::new(1)), "{mode:?}");
    }
}

/// A `canvas.setname` with a box wired into it (a `name`, `depth` or `mode` message) is refused by name, as is one
/// named by a float other than 0; a box named 0 binds nothing.
#[test]
fn a_wired_or_float_named_canvas_setname_is_refused() {
    let src = "#N canvas 0 0 450 300 10;\n#X obj 20 20 loadbang;\n#X msg 20 50 depth 2;\n\
               #X obj 20 80 else/canvas.setname cnv;\n#X obj 20 260 osc~ 440;\n#X obj 20 290 dac~;\n\
               #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n";
    for mode in MODES {
        let e = refusal(src, mode);
        assert!(
            e.contains(
                "control: `else/canvas.setname` (node 2): `else/canvas.setname` gets messages from `msg` (node 1): \
                 its `name`, `depth` and `mode` methods re-bind the canvas name while the patch runs, which is not \
                 supported in libpd / pdlang mode"
            ),
            "{mode:?} {e}"
        );
    }
    let src = setname_patch("else/canvas.setname 5", &[("\\; cnv dirty 1", false)]);
    let e = refusal(&src, CompatMode::Libpd);
    assert!(
        e.contains(
            "`else/canvas.setname` is named by the float 5: the name is a symbol, and Pd cannot create the box"
        ),
        "{e}"
    );
    let src = setname_patch("else/canvas.setname 0", &[]);
    let (p, q, _) = run(&src, CompatMode::Libpd);
    let g = setname_node(&p).expect("the box").index;
    assert_eq!(q.node(g).map(|n| n.name.as_str()), Some("text"));
}

/// The bare `canvas.setname` is ELSE's only with an ELSE descriptor loaded; hvcc mode leaves every box and message
/// as it is.
#[test]
fn bare_canvas_setname_needs_else_and_hvcc_mode_is_unchanged() {
    let src = setname_patch("canvas.setname cnv", &[("\\; cnv dirty 1", false)]);
    let (p, q, w) = run(&src, CompatMode::Libpd);
    assert_eq!((&q.nodes, &q.edges), (&p.nodes, &p.edges));
    assert!(w.is_empty(), "{w:?}");
    let (p, q, w) = pdlang_front::pdtree::elseargs::with_ext_libraries(vec!["else".into()], || {
        run(&src, CompatMode::Libpd)
    });
    assert_eq!(w.len(), 1, "{w:?}");
    assert!(
        w[0].text
            .contains("`dirty` to the canvas name `cnv` dropped"),
        "{w:?}"
    );
    let g = setname_node(&p).expect("the box").index;
    assert_eq!(q.node(g).map(|n| n.name.as_str()), Some("text"));
    let src = setname_patch("else/canvas.setname cnv", &[("\\; cnv obj 1 1 f", false)]);
    let (p, q, w) = run(&src, CompatMode::Hvcc);
    assert_eq!((&q.nodes, &q.edges), (&p.nodes, &p.edges));
    assert!(w.is_empty(), "{w:?}");
}

/// `p` with each `[pd <name>]` restore keeping `pd <name>`, as the loader reads it in Pd's reading, from `src`: a
/// sub-canvas's id is its `#N canvas` header's place in the file (the root's 0).
fn named(src: &str, mut p: Patch) -> Patch {
    let (mut stack, mut next) = (Vec::new(), 0usize);
    let mut names = Vec::new();
    for rec in src.split(";\n") {
        let t: Vec<&str> = rec.split_whitespace().collect();
        match (t.first(), t.get(1)) {
            (Some(&"#N"), Some(&"canvas")) => {
                stack.push(next);
                next += 1;
            }
            (Some(&"#X"), Some(&"restore")) => {
                let k = stack.pop().expect("an open canvas");
                if let (Some(&"pd"), Some(n)) = (t.get(4), t.get(5)) {
                    names.push((k, n.to_string()));
                }
            }
            _ => {}
        }
    }
    for (k, n) in names {
        let Some(c) = p.pd_canvases.get(&k).copied() else {
            continue;
        };
        let i = c.parent * SUB_BASE + c.ordinal;
        if let Some(r) = p
            .nodes
            .iter_mut()
            .find(|m| m.index == NodeId::from_untyped(i))
        {
            r.body = vec!["pd".to_string(), n];
        }
    }
    p
}

/// [`run`] on `src` with its sub-patch names ([`named`]).
fn run_named(src: &str, mode: CompatMode) -> (Patch, Patch, Vec<Warning>) {
    let p = named(src, parse_patch_mode(src, mode));
    let (q, w) = warn::collect(|| lower_pd_canvas_methods(&p));
    (p, q, w)
}

/// [`refusal`] on `src` with its sub-patch names ([`named`]).
fn refusal_named(src: &str, mode: CompatMode) -> String {
    let p = named(src, parse_patch_mode(src, mode));
    let d = warn::collect(|| desugar_gui(&p)).0;
    match check_lowered_classes_env(&d, false, false) {
        Ok(()) => panic!("{mode:?}: not refused:\n{src}"),
        Err(e) => e.into_text(),
    }
}

/// A root `[loadbang]` into `head` (a message box, node 1, and what follows it), beside a `[pd outer]` holding a
/// loadbang into `print O` and a `[pd deep]` holding a loadbang into `print D`, then `body` (more records of the
/// root, from node 3).
fn outer_patch(head: &str, body: &str, connects: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 10;\n#X obj 20 20 loadbang;\n{head}#N canvas 0 22 450 300 outer 0;\n\
         #X obj 20 20 loadbang;\n#X obj 20 50 print O;\n#N canvas 0 22 450 300 deep 0;\n#X obj 20 20 loadbang;\n\
         #X obj 20 50 print D;\n#X connect 0 0 1 0;\n#X restore 20 80 pd deep;\n#X connect 0 0 1 0;\n\
         #X restore 20 230 pd outer;\n{body}#X connect 0 0 1 0;\n{connects}"
    )
}

/// The `[t b ...]` the pass adds and where each of its outlets is connected, by outlet.
fn hidden_trigger(q: &Patch) -> (Vec<Arg>, Vec<(usize, usize)>) {
    let t = q
        .nodes
        .iter()
        .find(|n| n.name == "t" && n.kind == NodeKind::Object)
        .expect("the hidden trigger");
    let mut outs: Vec<(usize, usize)> = q
        .edges
        .iter()
        .filter(|e| e.src_node == t.index)
        .map(|e| (e.src_outlet.index(), e.dst_node.untyped()))
        .collect();
    outs.sort();
    (t.args.clone(), outs)
}

/// A `loadbang` to a `[pd]` sub-patch's name, from a `;` part or through `[s]`, bangs what the canvas's loadbangs
/// bang, in Pd's order (the sub-patch's before the canvas's own), from a hidden `[r] -> [route loadbang] -> [t b b]`
/// of the name; the patch builds.
#[test]
fn a_loadbang_to_a_sub_patch_name_fires_its_loadbangs_again_in_pds_order() {
    let forms = [
        outer_patch("#X msg 20 50 \\; pd-outer loadbang;\n", "", ""),
        outer_patch(
            "#X msg 20 50 loadbang;\n",
            "#X obj 20 80 s pd-outer;\n",
            "#X connect 1 0 3 0;\n",
        ),
    ];
    for src in &forms {
        for mode in MODES {
            let (p, q, w) = run_named(src, mode);
            assert!(w.is_empty(), "{mode:?} {w:?}");
            assert!(
                !q.nodes
                    .iter()
                    .any(|n| n.name == super::super::iemmeth::IEMMETH_REFUSED),
                "{mode:?}"
            );
            let new: Vec<(&str, &[Arg])> = q
                .nodes
                .iter()
                .filter(|n| !p.nodes.iter().any(|m| m.index == n.index))
                .map(|n| (n.name.as_str(), n.args.as_slice()))
                .collect();
            let sym = |s: &str| Arg::Sym(s.to_string());
            assert_eq!(
                new,
                vec![
                    ("r", &[sym("pd-outer")][..]),
                    ("route", &[sym("loadbang")][..]),
                    ("t", &[sym("b"), sym("b")][..]),
                ],
                "{mode:?}"
            );
            assert_eq!(
                hidden_trigger(&q).1,
                vec![(0, SUB_BASE + 1), (1, 2 * SUB_BASE + 1)],
                "{mode:?}"
            );
            let d = warn::collect(|| desugar_gui(&p)).0;
            check_lowered_classes_env(&d, false, false).unwrap_or_else(|e| panic!("{mode:?}: {e}"));
        }
    }
}

/// Every canvas bound to the name takes the `loadbang`, the one bound last (restored last) first, each in Pd's
/// order; a loadbang that reaches its sender only through a `delay` is no recursion.
#[test]
fn two_canvases_of_one_name_take_it_the_last_bound_first() {
    let src = "#N canvas 0 0 450 300 10;\n#X obj 20 20 loadbang;\n#X msg 20 50 \\; pd-b loadbang;\n\
               #N canvas 0 22 450 300 b 0;\n#X obj 20 20 loadbang;\n#X obj 20 50 print B1;\n\
               #X connect 0 0 1 0;\n#X restore 20 80 pd b;\n#N canvas 0 22 450 300 b 0;\n\
               #X obj 20 20 loadbang;\n#X obj 20 50 delay 10;\n#X msg 20 80 \\; pd-b loadbang;\n\
               #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X restore 20 110 pd b;\n#X connect 0 0 1 0;\n";
    for mode in MODES {
        let (_, q, w) = run_named(src, mode);
        assert!(w.is_empty(), "{mode:?} {w:?}");
        assert_eq!(
            hidden_trigger(&q),
            (
                vec![Arg::Sym("b".to_string()); 2],
                vec![(0, SUB_BASE + 1), (1, 2 * SUB_BASE + 1)]
            ),
            "{mode:?}"
        );
    }
}

/// The `loadbang`s to a canvas name that are refused, each with its own text, at the box that sends it.
#[test]
fn the_loadbangs_pdlang_does_not_model_are_refused_each_by_its_cause() {
    let sub = |inner: &str| {
        format!(
            "#N canvas 0 0 450 300 10;\n#X obj 20 20 loadbang;\n#X msg 20 50 \\; pd-sub loadbang;\n\
             #N canvas 0 22 450 300 sub 0;\n{inner}#X restore 20 80 pd sub;\n#X connect 0 0 1 0;\n"
        )
    };
    let lb = |why: &str| {
        format!(
            "control: `msg` (node 1): `loadbang` sent to the canvas name `pd-sub` ({why}) is not supported in \
             libpd / pdlang mode"
        )
    };
    let cases = [
        (
            sub("#X obj 20 20 bng;\n#X obj 20 50 loadbang;\n"),
            lb(&format!(
                "the canvas holds `bng` (node {}), whose `loadbang` method is not a `[loadbang]` box's",
                SUB_BASE
            )),
        ),
        (
            sub("#X obj 20 20 loadbang;\n#X msg 20 50 \\; pd-sub loadbang;\n#X connect 0 0 1 0;\n"),
            format!(
                "control: `msg` (node {}): `loadbang` sent to the canvas name `pd-sub` (the canvas's loadbangs \
                 reach the box that sends it, so Pd runs them inside each other until its stack overflows) is not \
                 supported in libpd / pdlang mode",
                SUB_BASE + 1
            ),
        ),
        (
            sub("#X obj 20 20 loadbang;\n").replace(
                "#X connect 0 0 1 0;\n",
                "#X obj 20 110 r pd-sub;\n#X connect 0 0 1 0;\n",
            ),
            lb("`r` (node 3) takes the message too, and the order of a canvas and a receive bound to one name is \
                not modelled"),
        ),
        (
            "#N canvas 0 0 450 300 10;\n#X obj 20 20 loadbang;\n#X msg 20 50 \\; pd-t.pd loadbang;\n\
             #X connect 0 0 1 0;\n"
                .to_string(),
            "control: `msg` (node 1): `loadbang` sent to the canvas name `pd-t.pd` (the compile knows no `[pd]` \
             sub-patch bound to it: a root patch's or an abstraction instance's `pd-<file>.pd`, or a name made at \
             load by a `$` argument, is not read; it would send `loadbang` to the canvas's boxes again) is not \
             supported in libpd / pdlang mode"
                .to_string(),
        ),
        (
            "#N canvas 0 0 450 300 10;\n#X obj 20 20 r x;\n#X msg 20 50 \\; \\$1 loadbang;\n\
             #X connect 0 0 1 0;\n"
                .to_string(),
            "control: `msg` (node 1): `loadbang` sent to the name `$1`, which a `$` argument sets while the patch \
             runs and may be a canvas's (it would send `loadbang` to the canvas's boxes again), is not supported \
             in libpd / pdlang mode"
                .to_string(),
        ),
        (
            "#N canvas 0 0 450 300 10;\n#X obj 20 20 loadbang;\n#X msg 20 50 loadbang;\n#X obj 20 80 s;\n\
             #X msg 120 50 symbol pd-sub;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 2 1;\n"
                .to_string(),
            "control: `s` (node 2): `loadbang` from `msg` (node 1) sent to the name its right inlet sets while the \
             patch runs, which may be a canvas's (it would send `loadbang` to the canvas's boxes again), is not \
             supported in libpd / pdlang mode"
                .to_string(),
        ),
    ];
    for mode in MODES {
        for (src, want) in &cases {
            let e = refusal_named(src, mode);
            assert!(
                e.contains(want.as_str()),
                "{mode:?}\n{src}\nwant {want}\ngot {e}"
            );
        }
    }
}
