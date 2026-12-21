//! `iemmeth`: the IEM GUIs' methods from a message box, lowered or refused by name.

use super::super::desugar_gui;
use super::*;
use crate::control::check_lowered_classes_env;
use crate::pdparse::CompatMode;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;

fn parse_patch_mode(src: &str, mode: CompatMode) -> Result<Patch, String> {
    let mut p = crate::pdtree::parse_patch_file("t.pd", src).map_err(|e| format!("{e:?}"))?;
    p.compat = mode;
    Ok(p)
}

fn lowered(src: &str) -> Patch {
    desugar_gui(&parse_patch_mode(src, CompatMode::Libpd).expect("parse"))
}

const HEAD: &str = "#N canvas 0 0 450 300 10;\n#X obj 20 20 loadbang;\n";

#[test]
fn nbx_range_in_log_mode_is_refused_by_name() {
    let src = format!(
        "{HEAD}#X msg 20 50 range 0 10;\n#X obj 20 80 nbx 5 14 1 1000 1 0 empty empty empty 0 -8 0 10 \
         #fcfcfc #000000 #000000 0 256;\n#X obj 20 110 print N;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 2 0 3 0;\n"
    );
    let e = check_lowered_classes_env(&lowered(&src), false, false).unwrap_err();
    assert!(
        e.text().contains(
            "`nbx` (node 2): `nbx`'s `range` method (on a box in log mode, or with a `log` message, the minimum \
             it sets depends on the box's mode, `my_numbox_check_minmax`) is not supported in libpd / pdlang mode"
        ),
        "{e}"
    );
}

/// The prints of `[loadbang] -> [delay 1]`, whose bang goes to each message box of `msgs` in order (each into the
/// left inlet of GUI box `GUI`, printed as `G`, or of `GUI2`, printed as `H`, when it starts with `2 `), on the
/// plan's schedule (the static one folds the delay, or the queue) in both pd modes (the same prints).
fn queue_prints(gui: &str, gui2: &str, msgs: &[&str]) -> Vec<String> {
    let mut body = format!(
        "#N canvas 0 0 450 300 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 delay 1;\n#X obj 0 0 {gui};\n\
         #X obj 0 0 print G;\n#X obj 0 0 {gui2};\n#X obj 0 0 print H;\n"
    );
    let mut wires = String::from("#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n");
    let n = msgs.len();
    let mut t = String::from("t");
    for _ in 0..n {
        t += " b";
    }
    body += &format!("#X obj 0 0 {t};\n");
    wires += "#X connect 1 0 6 0;\n";
    for (i, m) in msgs.iter().enumerate() {
        let (to, text) = match m.strip_prefix("2 ") {
            Some(t) => (4, t),
            None => (2, *m),
        };
        body += &format!("#X msg 0 0 {text};\n");
        wires += &format!(
            "#X connect 6 {} {} 0;\n#X connect {} 0 {to} 0;\n",
            n - 1 - i,
            7 + i,
            7 + i
        );
    }
    let src = body + &wires;
    let mut out = [CompatMode::Libpd, CompatMode::Pdlang].map(|m| {
        use crate::control::{CtlOp, MAtom, TVal};
        let p = desugar_gui(&parse_patch_mode(&src, m).expect("parse"));
        let plan = crate::control::ControlPlan::build(&p)
            .unwrap_or_else(|e| panic!("{m:?}: {e}"))
            .expect("engaged");
        let run = match (plan.queue, plan.timed) {
            (Some(q), _) => Some(q.run(48000.0, 4800)),
            (None, Some(t)) => Some(t.trace_at(48000.0, 4800)),
            _ => None,
        };
        match run {
            Some(lines) => lines
                .into_iter()
                .map(|(_, label, atoms)| {
                    let v: Vec<String> = atoms
                        .iter()
                        .map(|a| match a {
                            TVal::F(f) => format!("{f}"),
                            TVal::S(s) => s.clone(),
                            TVal::Bang => "bang".to_string(),
                        })
                        .collect();
                    format!("{label}: {}", v.join(" "))
                })
                .collect::<Vec<String>>(),
            None => plan
                .root_ops
                .iter()
                .filter_map(|o| match o {
                    CtlOp::Print { label, atoms } => {
                        let v: Vec<String> = atoms
                            .iter()
                            .map(|a| match a {
                                MAtom::F(f) => format!("{f}"),
                                MAtom::Bang => "bang".to_string(),
                                MAtom::Stop => "stop".to_string(),
                                MAtom::Sym(s) => s.clone(),
                            })
                            .collect();
                        Some(format!("{label}: {}", v.join(" ")))
                    }
                    _ => None,
                })
                .collect(),
        }
    });
    assert_eq!(out[0], out[1]);
    std::mem::take(&mut out[0])
}

const NBX: &str = "nbx 5 14 0 100 0 0 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0 256";

/// Pd's prints (libpd 0.56-5): `motion` subtracts `dy` and clips, a non-zero `up` does nothing, `range` clips the
/// held value without output (a minimum above the maximum gives the maximum), `log` moves a minimum <= 0 to a
/// hundredth of the maximum and clips.
#[test]
fn nbx_motion_range_and_log_are_pds() {
    let p = queue_prints(
        NBX,
        "nbx 5 14 -5 100 0 0 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0 256",
        &[
            "motion 0 -3",
            "motion 0 -200",
            "50",
            "range 0 10",
            "bang",
            "motion 1 2 1 \\, motion 0 0.5 0",
            "range 20 5 \\, bang \\, motion 3 -1",
            "2 1000 \\, log \\, bang \\, -3 \\, log \\, bang",
        ],
    );
    assert_eq!(
        p,
        [
            "G: 3", "G: 100", "G: 50", "G: 10", "G: 9.5", "G: 5", "G: 5", "H: 1000", "H: 100",
            "H: -3", "H: 1"
        ]
    );
}

/// A `motion` part is cut to its `dy`; the body's value comes from a mirror `[f]` fed by the body's outlet and every
/// edge into its right inlet.
#[test]
fn nbx_motion_reads_a_mirror_of_the_body() {
    let src = format!(
        "{HEAD}#X msg 20 50 motion 0 -3 0;\n#X obj 20 80 {NBX};\n#X obj 20 110 print N;\n\
         #X msg 120 50 set 4;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
         #X connect 0 0 4 0;\n#X connect 4 0 2 0;\n"
    );
    let p = lowered(&src);
    check_lowered_classes_env(&p, false, false).expect("lowered");
    assert_eq!(p.node(NodeId::new(1)).expect("msg").body, ["motion", "-3"]);
    let route = p.nodes.iter().find(|n| n.name == "route").expect("route");
    let body = p
        .edges
        .iter()
        .find(|e| e.src_node == route.index && e.src_outlet == OutletIdx::new(route.args.len()))
        .map(|e| e.dst_node)
        .expect("reject outlet");
    let mirror = p
        .nodes
        .iter()
        .find(|n| {
            n.name == "f"
                && p.edges
                    .iter()
                    .any(|e| e.src_node == body && e.dst_node == n.index)
        })
        .expect("mirror");
    assert_eq!(mirror.args, [Arg::Num(0.0)]);
    // The `set` outlet sets the body and the mirror.
    let set = route
        .args
        .iter()
        .position(|a| *a == Arg::Sym("set".into()))
        .expect("set");
    for d in [body, mirror.index] {
        assert!(
            p.edges.iter().any(|e| e.src_node == route.index
                && e.src_outlet == OutletIdx::new(set)
                && e.dst_node == d
                && e.dst_inlet == InletIdx::new(1)),
            "{d}"
        );
    }
}

/// `toggle_click` is `toggle_bang`: a box that feeds only the `tgl` sends a bang, one that also feeds another box
/// goes through a route whose `click` outlet is a `[t b]` into the body.
#[test]
fn tgl_click_is_a_bang() {
    let tgl = "tgl 15 0 empty empty empty 17 7 0 10 #fcfcfc #000000 #000000 0 1";
    assert_eq!(
        queue_prints(tgl, NBX, &["click 0 0 0 0 0", "click 1 2 3 4 5 \\, 7"]),
        ["G: 1", "G: 0", "G: 7"]
    );
    let src = format!(
        "{HEAD}#X msg 20 50 click 0 0 0 0 0;\n#X obj 20 80 {tgl};\n#X obj 20 110 print T;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 1 0 3 0;\n"
    );
    let p = lowered(&src);
    check_lowered_classes_env(&p, false, false).expect("lowered");
    let route = p.nodes.iter().find(|n| n.name == "route").expect("route");
    assert_eq!(route.args, [Arg::Sym("click".into())]);
    let t = p
        .edges
        .iter()
        .find(|e| e.src_node == route.index && e.src_outlet == OutletIdx::new(0))
        .and_then(|e| p.node(e.dst_node))
        .expect("click outlet");
    assert_eq!(
        (t.name.as_str(), &t.args[..]),
        ("t", &[Arg::Sym("b".into())][..])
    );
}

#[test]
fn click_and_motion_pd_cannot_run_headless_or_pdlang_cannot_place_are_refused() {
    let slider = "hsl 128 15 0 127 0 0 empty empty empty -2 -8 0 10 #fcfcfc #000000 #000000 0 1";
    let radio = "hradio 15 1 0 8 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0";
    let nbx_log = "nbx 5 14 1 1000 1 0 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0 256";
    let cases = [
        ("click 30 5 0 0 0", slider, "click", GRAB),
        ("click 0 0 0 0 0", NBX, "click", GRAB),
        ("click 50 5 0 0 0", radio, "click", RADIO_CLICK),
        ("motion 5 0", slider, "motion", SLIDER_MOTION),
        ("motion 0 -3", nbx_log, "motion", NBX_LOG_MOTION),
        ("log \\, motion 0 -3", NBX, "motion", NBX_LOG_MOTION),
        ("motion 0 \\$1", NBX, "motion", NBX_MOTION_ARGS),
        ("send foo \\, motion 0 -3", NBX, "motion", NBX_IN2OUT),
        ("log \\, range 0 10", NBX, "range", NBX_RANGE_MODE),
        ("range 5", NBX, "range", NBX_RANGE_ARGS),
        ("range 0 foo", NBX, "range", NBX_RANGE_ARGS),
    ];
    for (msg, gui, sel, why) in cases {
        let class = gui.split(' ').next().expect("class");
        let e = refusal_of(msg, gui, "");
        assert!(
            e.contains(&format!(
                "`{class}` (node 2): {}",
                refusal_text(class, sel, why)
            )),
            "{msg} {gui}: {e}"
        );
    }
    // A `motion` from a message box that also feeds another box.
    let e = refusal_of("motion 0 -3", NBX, "#X connect 1 0 3 0;\n");
    assert!(e.contains(NBX_MOTION_ARGS), "{e}");
}

#[test]
fn slider_range_lowers_to_nothing() {
    // The message box feeds only the slider: its `range` part is dropped, the float kept.
    let only = format!(
        "{HEAD}#X msg 20 50 range 0 10 \\, 5;\n#X obj 20 80 hsl 128 15 0 127 0 0 empty empty empty -2 -8 0 10 \
         #fcfcfc #000000 #000000 0 1;\n#X obj 20 110 print H;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 2 0 3 0;\n"
    );
    let p = lowered(&only);
    check_lowered_classes_env(&p, false, false).expect("lowered");
    assert_eq!(
        p.node(NodeId::new(1)).expect("msg").body,
        vec!["5".to_string()]
    );
    assert!(!p.nodes.iter().any(|n| n.name == "route"));
    // It also feeds a print: the slider's edge goes through a route whose `range` outlet is unconnected.
    let src = format!("{only}#X connect 1 0 3 0;\n");
    let p = lowered(&src);
    check_lowered_classes_env(&p, false, false).expect("lowered");
    let r = p.nodes.iter().find(|n| n.name == "route").expect("route");
    assert_eq!(r.args, vec![Arg::Sym("range".into())]);
    // The message box feeds the route; its reject outlet feeds the body; its `range` outlet nothing.
    assert!(p
        .edges
        .iter()
        .any(|e| e.src_node == NodeId::new(1) && e.dst_node == r.index));
    assert!(p.edges.iter().any(|e| e.src_node == r.index
        && e.src_outlet == OutletIdx::new(1)
        && e.dst_node == NodeId::new(2)));
    assert!(!p
        .edges
        .iter()
        .any(|e| e.src_node == r.index && e.src_outlet == OutletIdx::new(0)));
}

#[test]
fn radio_single_change_is_refused_with_pds_error() {
    let src = format!(
        "{HEAD}#X msg 20 50 single_change;\n#X obj 20 80 hradio 15 1 0 8 empty empty empty 0 -8 0 10 #fcfcfc \
         #000000 #000000 0;\n#X obj 20 110 print R;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 2 0 3 0;\n"
    );
    let e = check_lowered_classes_env(&lowered(&src), false, false).unwrap_err();
    assert!(
        e.text()
            .contains("`hradio`'s `single_change` method (vanilla Pd posts"),
        "{e}"
    );
}

#[test]
fn init_at_load_that_changes_the_flag_is_refused() {
    let src = format!(
        "{HEAD}#X msg 20 50 init 1;\n#X obj 20 80 hsl 128 15 0 127 0 0 empty empty empty -2 -8 0 10 \
         #fcfcfc #000000 #000000 0 1;\n#X obj 20 110 print H;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 2 0 3 0;\n"
    );
    let e = check_lowered_classes_env(&lowered(&src), false, false).unwrap_err();
    assert!(
        e.text()
            .contains("`hsl`'s `init` method (at load it changes whether the box sends"),
        "{e}"
    );
}

#[test]
fn a_patch_without_methods_is_unchanged() {
    let src = format!(
        "{HEAD}#X msg 20 50 5;\n#X obj 20 80 hsl 128 15 0 127 0 0 empty empty empty -2 -8 0 10 \
         #fcfcfc #000000 #000000 0 1;\n#X obj 20 110 print H;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 2 0 3 0;\n"
    );
    let parsed = parse_patch_mode(&src, CompatMode::Libpd).expect("parse");
    let p = lowered(&src);
    assert_eq!(lower_pd_iemgui_methods(&parsed, &p), p);
}

const HSL: &str = "hsl 128 15 0 127 0 0 empty empty empty -2 -8 0 10 #fcfcfc #000000 #000000 0 1";

/// The class check's refusal of `[loadbang] -> [MSG( -> [GUI] -> [print]` (nodes 0-3) plus the `extra` records and
/// connections, in both pd modes (the same text).
fn refusal_of(msg: &str, gui: &str, extra: &str) -> String {
    let src = format!(
        "{HEAD}#X msg 20 50 {msg};\n#X obj 20 80 {gui};\n#X obj 20 110 print G;\n{extra}#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n"
    );
    let mut texts = [CompatMode::Libpd, CompatMode::Pdlang].map(|m| {
        let p = desugar_gui(&parse_patch_mode(&src, m).expect("parse"));
        check_lowered_classes_env(&p, false, false)
            .unwrap_err()
            .into_text()
    });
    assert_eq!(texts[0], texts[1]);
    std::mem::take(&mut texts[0])
}

#[test]
fn dial_number_is_refused_by_name() {
    let e = refusal_of(
        "number 4",
        "hdl 15 1 0 8 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0",
        "",
    );
    assert!(
        e.contains(
            "`hdl` (node 2): `hdl`'s `number` method (it changes the number of cells the dial's floats are \
             clipped to)"
        ),
        "{e}"
    );
}

#[test]
fn loadbang_after_an_init_that_changes_the_flag_is_refused() {
    // The `init 1` comes from a delay (not at load), the `loadbang` message at load.
    let e = refusal_of(
        "loadbang",
        HSL,
        "#X obj 120 20 delay 5;\n#X msg 120 50 init 1;\n#X connect 0 0 4 0;\n#X connect 4 0 5 0;\n\
         #X connect 5 0 2 0;\n",
    );
    assert!(
        e.contains(
            "`hsl`'s `loadbang` method (an `init` message changes whether it sends the box's value) is not \
             supported"
        ),
        "{e}"
    );
}

#[test]
fn tgl_methods_with_its_init_flag_are_refused() {
    let off = "tgl 15 1 empty empty empty 17 7 0 10 #fcfcfc #000000 #000000 0 1";
    let e = refusal_of("loadbang", off, "");
    assert!(
        e.contains(
            "`tgl`'s `loadbang` method (on a `tgl` saved with its init flag, it sends the value"
        ),
        "{e}"
    );
    let e = refusal_of("set 1", off, "");
    assert!(
        e.contains("`tgl`'s `set` method (on a `tgl` saved with its init flag, the value it sets"),
        "{e}"
    );
    let on = "tgl 15 1 empty empty empty 17 7 0 10 #fcfcfc #000000 #000000 1 1";
    let e = refusal_of("nonzero 3", on, "");
    assert!(
        e.contains(
            "`tgl`'s `nonzero` method (on a `tgl` saved on with its init flag) is not supported"
        ),
        "{e}"
    );
}

#[test]
fn send_and_receive_names_pdlang_does_not_model_are_refused() {
    let rcv_foo = "hsl 128 15 0 127 0 0 empty foo empty -2 -8 0 10 #fcfcfc #000000 #000000 0 1";
    let e = refusal_of("send foo", rcv_foo, "");
    assert!(
        e.contains(
            "`hsl`'s `send` method (a send name equal to the box's receive name stops it sending"
        ),
        "{e}"
    );
    let e = refusal_of(
        "receive bar",
        HSL,
        "#X obj 120 20 r bar;\n#X obj 120 50 print R;\n#X connect 4 0 5 0;\n",
    );
    assert!(
        e.contains(
            "`hsl`'s `receive` method (another box receives the name: the order of the receivers"
        ),
        "{e}"
    );
}

/// Each class's record (one of each body kind) and the editor methods it has, with one message Pd's argument check
/// takes for each.
const EDITOR: &[(&str, &[&str])] = &[
    (
        HSL,
        &[
            "color 1 2 3",
            "delta 5 5",
            "pos 30 40",
            "size 20 100",
            "label foo",
            "label",
            "label_pos 5 -8",
            "label_font 0 12",
            "orientation 1",
        ],
    ),
    (
        "vradio 15 1 0 8 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0",
        &[
            "color #ff0000 #00ff00",
            "size 18",
            "orientation 0",
            "label bar baz",
        ],
    ),
    (
        "hdl 15 1 0 8 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0",
        &["orientation 1", "pos 1 2"],
    ),
    (
        "tgl 15 0 empty empty empty 17 7 0 10 #fcfcfc #000000 #000000 0 1",
        &["color", "delta 1 1", "label_font 1 9", "size 30"],
    ),
    (
        "nbx 5 14 -1e+37 1e+37 0 0 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0 256",
        &["size 8 20", "label_font 2 14", "label_pos \\$1 0"],
    ),
    (
        "bng 15 250 50 0 empty empty empty 17 7 0 10 #fcfcfc #000000 #000000",
        &["size 25", "label x", "color 0 0 0"],
    ),
];

/// `[loadbang] -> [MSG \, 5( -> [GUI] -> [print]` (nodes 0-3), the message box also wired to the print when `fan`.
fn editor_patch(msg: &str, gui: &str, fan: bool) -> String {
    let fan = if fan { "#X connect 1 0 3 0;\n" } else { "" };
    format!(
        "{HEAD}#X msg 20 50 {msg} \\, 5;\n#X obj 20 80 {gui};\n#X obj 20 110 print G;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n{fan}"
    )
}

#[test]
fn editor_methods_are_routed_away_from_the_body() {
    for (gui, msgs) in EDITOR {
        for msg in *msgs {
            let sel = msg.split(' ').next().expect("selector");
            for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
                // The box feeds only the GUI: the method part goes, the float is what reaches the body.
                let p = desugar_gui(
                    &parse_patch_mode(&editor_patch(msg, gui, false), mode).expect("parse"),
                );
                check_lowered_classes_env(&p, false, false)
                    .unwrap_or_else(|e| panic!("{msg} {gui}: {e}"));
                assert_eq!(
                    p.node(NodeId::new(1)).expect("msg").body,
                    vec!["5".to_string()],
                    "{msg} {gui}"
                );
                // The box also feeds a print: through a route whose method outlet is unconnected and whose
                // reject outlet feeds the body the box fed before.
                let src = editor_patch(msg, gui, true);
                let parsed = parse_patch_mode(&src, mode).expect("parse");
                let p = desugar_gui(&parsed);
                check_lowered_classes_env(&p, false, false)
                    .unwrap_or_else(|e| panic!("{msg} {gui}: {e}"));
                let r = p
                    .nodes
                    .iter()
                    .find(|n| n.name == "route" && n.args == vec![Arg::Sym(sel.into())])
                    .unwrap_or_else(|| panic!("{msg} {gui}: no route"));
                assert!(p
                    .edges
                    .iter()
                    .any(|e| e.src_node == NodeId::new(1) && e.dst_node == r.index));
                assert!(!p
                    .edges
                    .iter()
                    .any(|e| e.src_node == r.index && e.src_outlet == OutletIdx::new(0)));
                let body = p
                    .edges
                    .iter()
                    .find(|e| e.src_node == r.index && e.src_outlet == OutletIdx::new(1))
                    .map(|e| e.dst_node)
                    .unwrap_or_else(|| panic!("{msg} {gui}: no reject edge"));
                assert!(!p
                    .edges
                    .iter()
                    .any(|e| e.src_node == NodeId::new(1) && e.dst_node == body));
            }
        }
    }
}

#[test]
fn a_malformed_editor_method_keeps_its_old_result() {
    // A `$` name pdlang does not read, a `bng` (every message is a bang to it), and a part Pd rejects from a box
    // that also feeds another box (the box cannot send a marker in its place).
    let cases = [
        ("label \\$1", HSL, false),
        (
            "orientation 1",
            "bng 15 250 50 0 empty empty empty 17 7 0 10 #fcfcfc #000000 #000000",
            false,
        ),
        ("set foo", HRADIO, true),
        ("foo 1", HRADIO, true),
    ];
    for (msg, gui, fan) in cases {
        let src = editor_patch(msg, gui, fan);
        let parsed = parse_patch_mode(&src, CompatMode::Libpd).expect("parse");
        let p = lowered(&src);
        assert!(
            !p.nodes.iter().any(|n| n.name == "route"),
            "{msg} {gui}: routed"
        );
        assert_eq!(lower_pd_iemgui_methods(&parsed, &p), p, "{msg} {gui}");
        // The whole message still reaches the body (whose symbol-message refusal is a later stage's).
        let body: Vec<String> = format!("{msg} \\, 5")
            .split(' ')
            .map(String::from)
            .collect();
        assert_eq!(
            p.node(NodeId::new(1)).expect("msg").body,
            body,
            "{msg} {gui}"
        );
    }
}

const HRADIO: &str = "hradio 15 1 0 8 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0";
const TGL: &str = "tgl 15 0 empty empty empty 17 7 0 10 #fcfcfc #000000 #000000 0 1";

fn bad(sel: &str, class: &str) -> String {
    format!("error: bad arguments for message '{sel}' to object '{class}'")
}

fn no_method(sel: &str, class: &str) -> String {
    format!("error: {class}: no method for '{sel}'")
}

/// libpd's traces (tests/patches/iempost/iempost_hrad.pd, iempost_nbx.pd): a `set` with a symbol and a selector
/// with no method post Pd's errors, and the box keeps and sends the value it held.
#[test]
fn a_rejected_message_prints_pds_post_and_leaves_the_box() {
    let p = queue_prints(
        HRADIO,
        NBX,
        &[
            "3", "set foo", "foo 1", "bang", "set 5", "bang", "2 7", "2 set x", "2 foo", "2 bang",
        ],
    );
    assert_eq!(
        p,
        vec![
            "G: 3".to_string(),
            bad("set", "hradio"),
            no_method("foo", "hradio"),
            "G: 3".to_string(),
            "G: 5".to_string(),
            "H: 7".to_string(),
            bad("set", "nbx"),
            no_method("foo", "nbx"),
            "H: 7".to_string(),
        ]
    );
}

/// Pd's posts name the class Pd made: `hsl` for a `vsl`, `hradio` for a `vradio` (tests/patches/iempost/); a `tgl`
/// has no `orientation`.
#[test]
fn each_class_posts_under_the_name_pd_gives_it() {
    let vsl = "vsl 15 128 0 127 0 0 empty empty empty 0 -9 0 10 #fcfcfc #000000 #000000 0 1";
    let vradio = "vradio 15 1 0 8 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0";
    // A bang last, so that each box is fed (a `tgl` fed by nothing is refused by the static schedule).
    for (gui, class, held) in [
        (HSL, "hsl", "0"),
        (vsl, "hsl", "0"),
        (vradio, "hradio", "0"),
        (NBX, "nbx", "0"),
        (TGL, "tgl", "1"),
    ] {
        let p = queue_prints(gui, NBX, &["set foo", "foo 1", "bang"]);
        assert_eq!(
            p,
            vec![
                bad("set", class),
                no_method("foo", class),
                format!("G: {held}")
            ],
            "{gui}"
        );
    }
    let p = queue_prints(TGL, NBX, &["orientation 1", "bang"]);
    assert_eq!(p, vec![no_method("orientation", "tgl"), "G: 1".to_string()]);
}

/// libpd's trace of tests/patches/iempost/iempost_shapes.pd: every argument shape Pd's check rejects posts, the
/// accepted parts beside them (`range a b`, `lin`) change nothing, and each box keeps its value.
#[test]
fn every_rejected_argument_shape_posts() {
    let p = queue_prints(
        HRADIO,
        HSL,
        &[
            "set \\, init foo \\, send 5 \\, number foo \\, zoom 1 \\, loadbang foo \\, click a 1 2 3 4 \\, \
             label 7 \\, orientation x",
            "2 steady foo \\, motion foo 1 \\, range a b \\, set bar",
            "bang",
            "2 bang",
        ],
    );
    let mut want: Vec<String> = [
        "set",
        "init",
        "send",
        "number",
        "zoom",
        "loadbang",
        "click",
        "label",
        "orientation",
    ]
    .iter()
    .map(|s| bad(s, "hradio"))
    .collect();
    want.extend(["steady", "motion", "set"].iter().map(|s| bad(s, "hsl")));
    want.extend(["G: 0".to_string(), "H: 0".to_string()]);
    assert_eq!(p, want);
    let p = queue_prints(
        NBX,
        TGL,
        &[
            "log_height foo \\, motion 1 x \\, lin \\, init",
            "2 nonzero foo \\, click 1 2 3 4 \\, receive 3",
            "bang",
            "2 bang",
        ],
    );
    let mut want: Vec<String> = ["log_height", "motion", "init"]
        .iter()
        .map(|s| bad(s, "nbx"))
        .collect();
    want.extend(
        ["nonzero", "click", "receive"]
            .iter()
            .map(|s| bad(s, "tgl")),
    );
    want.extend(["G: 0".to_string(), "H: 1".to_string()]);
    assert_eq!(p, want);
}

/// libpd's trace of tests/patches/iempost/iempost_mixed.pd: a rejected part posts in its place among the box's
/// floats, methods and bangs.
#[test]
fn a_rejected_part_posts_in_its_place_in_the_box() {
    let p = queue_prints(
        HRADIO,
        NBX,
        &[
            "set foo \\, 2",
            "label 5 \\, 3 \\, foo",
            "foo \\, set 4 \\, bang \\, set x",
        ],
    );
    assert_eq!(
        p,
        vec![
            bad("set", "hradio"),
            "G: 2".to_string(),
            bad("label", "hradio"),
            "G: 3".to_string(),
            no_method("foo", "hradio"),
            no_method("foo", "hradio"),
            "G: 4".to_string(),
            bad("set", "hradio"),
        ]
    );
}

/// The graph: a box of rejected parts only sends the posts into a new `[print error]` and does not feed the
/// body; a mixed box sends a marker for each rejected part, which the GUI's route sends to a new box holding the
/// post, into the print.
#[test]
fn rejected_parts_go_to_an_error_print_not_the_body() {
    let src = format!(
        "{HEAD}#X msg 20 50 set foo \\, foo 1;\n#X obj 20 80 {HRADIO};\n#X obj 20 110 print G;\n\
         #X msg 120 50 set x \\, 2;\n#X connect 0 0 1 0;\n#X connect 0 0 4 0;\n#X connect 1 0 2 0;\n\
         #X connect 2 0 3 0;\n#X connect 4 0 2 0;\n"
    );
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let p = desugar_gui(&parse_patch_mode(&src, mode).expect("parse"));
        check_lowered_classes_env(&p, false, false).unwrap_or_else(|e| panic!("{mode:?}: {e}"));
        let post: Vec<String> = format!(
            "{} \\, {}",
            &bad("set", "hradio")["error: ".len()..],
            &no_method("foo", "hradio")["error: ".len()..]
        )
        .split(' ')
        .map(String::from)
        .collect();
        assert_eq!(p.node(NodeId::new(1)).expect("msg").body, post, "{mode:?}");
        let print = p
            .nodes
            .iter()
            .find(|n| n.name == "print" && n.body == vec!["error".to_string()])
            .expect("error print")
            .index;
        let from = |s: usize| -> Vec<usize> {
            p.edges
                .iter()
                .filter(|e| e.src_node == NodeId::from_untyped(s))
                .map(|e| e.dst_node.untyped())
                .collect()
        };
        assert_eq!(from(1), vec![print.untyped()], "{mode:?}");
        // The mixed box: the marker, then the float, through the route.
        assert_eq!(
            p.node(NodeId::new(4)).expect("msg").body,
            vec!["__iemgui_post0", "\\,", "2"],
            "{mode:?}"
        );
        let route = p.nodes.iter().find(|n| n.name == "route").expect("route");
        assert_eq!(route.args, vec![Arg::Sym("__iemgui_post0".into())]);
        assert_eq!(from(4), vec![route.index.untyped()], "{mode:?}");
        assert_eq!(from(route.index.untyped()).len(), 2, "{mode:?}");
        let out_of = |o: OutletIdx| {
            p.edges
                .iter()
                .find(|e| e.src_node == route.index && e.src_outlet == o)
                .map(|e| e.dst_node)
                .expect("route edge")
        };
        let held = [out_of(OutletIdx::new(0)), out_of(OutletIdx::new(1))];
        let m = p.node(held[0]).expect("post box");
        assert_eq!(
            m.body.join(" "),
            &bad("set", "hradio")["error: ".len()..],
            "{mode:?}"
        );
        assert_eq!(from(m.index.untyped()), vec![print.untyped()], "{mode:?}");
        assert_eq!(p.node(held[1]).expect("body").name, "float", "{mode:?}");
    }
}

/// hvcc mode builds its GUIs from hvcc's abstractions: the pass leaves the patch as it is.
#[test]
fn hvcc_mode_is_unchanged() {
    for msg in ["set foo", "symbol foo \\, list 1 2 \\, float foo \\, list"] {
        let src = editor_patch(msg, HRADIO, false);
        let parsed = parse_patch_mode(&src, CompatMode::Hvcc).expect("parse");
        assert_eq!(lower_pd_iemgui_methods(&parsed, &parsed), parsed, "{msg}");
    }
}

/// The messages of the probe zz-iemfs.pd (tests/patches/iemslot/iemslot_all.pd), with the value parts
/// `a`, `b`, `c`: `symbol foo`, a float, `float foo`, `list <f>`, `list foo`, `list 1 2`, `symbol`, `list`.
fn slots(a: &str, b: &str) -> String {
    format!(
        "symbol foo \\, {a} \\, float foo \\, list {b} \\, list foo \\, list 1 2 \\, symbol \\, list"
    )
}

fn mess() -> String {
    bad("float", "messresponder")
}

/// libpd's trace of tests/patches/iemslot/iemslot_all.pd and the per-class rows: `symbol` and `list <symbol>`
/// post the class's "no method for 'symbol'" (an `nbx` nothing), `float <symbol>` the message box's responder's
/// post, `list <f> ...` is the float, a bare `list` a bang (a `tgl` flips).
#[test]
fn fixed_slot_parts_are_pds() {
    let vsl = "vsl 15 128 0 127 0 0 empty empty empty 0 -9 0 10 #fcfcfc #000000 #000000 0 1";
    let vradio = "vradio 15 1 0 8 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0";
    let hdl = "hdl 15 1 0 8 empty empty empty 0 -8 0 10 -262144 -1 -1 0";
    let vdl = "vdl 15 1 0 8 empty empty empty 0 -8 0 10 -262144 -1 -1 0";
    for (gui, class, a, b) in [
        (HSL, "hsl", "0.5", "0.25"),
        (vsl, "hsl", "0.5", "0.25"),
        (HRADIO, "hradio", "3", "2"),
        (vradio, "hradio", "3", "2"),
    ] {
        let p = queue_prints(gui, NBX, &[&slots(a, b)]);
        let g = |v: &str| format!("G: {v}");
        let nm = no_method("symbol", class);
        let want = vec![
            nm.clone(),
            g(a),
            mess(),
            g(b),
            nm.clone(),
            g("1"),
            nm,
            g("1"),
        ];
        assert_eq!(p, want, "{gui}");
    }
    // An old dial sends the cell it leaves and the one it takes (tests/patches/iempost/iempost_dial.pd): the
    // fixed-slot box prints as the box of the floats and the bang they are, with the posts in their places.
    for gui in [hdl, vdl] {
        let p = queue_prints(gui, NBX, &[&slots("3", "2")]);
        let posts: Vec<usize> = (0..p.len())
            .filter(|&i| p[i].starts_with("error:"))
            .collect();
        let nm = no_method("symbol", "hradio");
        let got: Vec<&String> = posts.iter().map(|&i| &p[i]).collect();
        assert_eq!(got, vec![&nm, &mess(), &nm, &nm], "{gui}");
        let rest: Vec<String> = p
            .iter()
            .filter(|l| !l.starts_with("error:"))
            .cloned()
            .collect();
        assert_eq!(
            rest,
            queue_prints(gui, NBX, &["3 \\, 2 \\, 1 \\, bang"]),
            "{gui}"
        );
        assert!(rest.len() > 4 && posts[0] == 0, "{gui}: {p:?}");
    }
    let p = queue_prints(
        TGL,
        NBX,
        &[&slots("1", "0"), &format!("2 {}", slots("12", "7"))],
    );
    let nm = no_method("symbol", "tgl");
    assert_eq!(
        p,
        vec![
            nm.clone(),
            "G: 1".to_string(),
            mess(),
            "G: 0".to_string(),
            nm.clone(),
            "G: 1".to_string(),
            nm,
            "G: 0".to_string(),
            "H: 12".to_string(),
            mess(),
            "H: 7".to_string(),
            "H: 1".to_string(),
            "H: 1".to_string(),
        ]
    );
}

/// A bare `float` is 0 and `float <f> ...` / `list <f> <symbol>` the float; a box of fixed-slot posts only sends
/// them into the error print, and one of `symbol` parts into an `nbx` is gone.
#[test]
fn fixed_slot_rewrites_and_drops() {
    let p = queue_prints(
        HSL,
        NBX,
        &[
            "7",
            "float",
            "float 3 x",
            "list 4 y",
            "2 symbol a \\, list b",
        ],
    );
    assert_eq!(p, vec!["G: 7", "G: 0", "G: 3", "G: 4"]);
    let src = format!(
        "{HEAD}#X msg 20 50 symbol foo \\, float x;\n#X obj 20 80 {HSL};\n#X obj 20 110 print G;\n\
         #X msg 120 50 list foo \\, symbol;\n#X obj 120 80 {NBX};\n#X obj 120 110 print H;\n\
         #X connect 0 0 1 0;\n#X connect 0 0 4 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
         #X connect 4 0 5 0;\n#X connect 5 0 6 0;\n"
    );
    let p = lowered(&src);
    check_lowered_classes_env(&p, false, false).expect("lowered");
    assert_eq!(
        p.node(NodeId::new(1)).expect("msg").body.join(" "),
        format!(
            "{} \\, {}",
            &no_method("symbol", "hsl")["error: ".len()..],
            &mess()["error: ".len()..]
        )
    );
    assert_eq!(p.node(NodeId::new(4)).expect("comment").name, "text");
    assert!(p.edges.iter().all(|e| e.src_node != NodeId::new(4)));
}

/// Left as it was: a fixed-slot part decided by a `$` argument, one of a box that also feeds another box, a `list`
/// into an `nbx` whose float method may not send (its send name equal to its receive name), and a `bng`.
#[test]
fn fixed_slots_pdlang_cannot_read_are_kept() {
    let nbx_same = "nbx 5 14 0 100 0 0 a a empty 0 -8 0 10 #fcfcfc #000000 #000000 0 256";
    let bng = "bng 15 250 50 0 empty empty empty 17 7 0 10 #fcfcfc #000000 #000000";
    for (msg, gui, fan) in [
        ("list \\$1 \\, float \\$1", HSL, false),
        ("symbol foo \\, list 2", HSL, true),
        ("list 3 \\, list 1 2", nbx_same, false),
        ("symbol foo \\, list 2 \\, list", bng, false),
    ] {
        let src = editor_patch(msg, gui, fan);
        let parsed = parse_patch_mode(&src, CompatMode::Libpd).expect("parse");
        let p = lowered(&src);
        let m = parsed
            .nodes
            .iter()
            .find(|n| n.name == "msg")
            .expect("msg")
            .index;
        assert_eq!(
            p.node(m).expect("msg").body,
            parsed.node(m).expect("msg").body,
            "{msg}"
        );
    }
}

/// `pd_slot`'s reading per token: `$` decides nothing; any `symbol` part posts, and `inf` is a symbol (Pd's float
/// rule), so `list inf` posts as `list foo 1` does.
#[test]
fn pd_slot_reads_only_sure_tokens() {
    let src = editor_patch("bang", HSL, false);
    let parsed = parse_patch_mode(&src, CompatMode::Libpd).expect("parse");
    let g = parsed.nodes.iter().find(|n| n.name == "hsl").expect("hsl");
    let s = |t: &str| -> Vec<String> { t.split(' ').map(String::from).collect() };
    let nm = Some(Slot::Post("hsl: no method for 'symbol'".to_string()));
    assert_eq!(pd_slot(&parsed, g, &s("symbol \\$1")), nm);
    assert_eq!(pd_slot(&parsed, g, &s("list foo 1")), nm);
    assert_eq!(pd_slot(&parsed, g, &s("list inf")), nm);
    assert_eq!(pd_slot(&parsed, g, &s("float \\$2")), None);
    assert_eq!(
        pd_slot(&parsed, g, &s("list")),
        Some(Slot::Send("bang".to_string()))
    );
    assert_eq!(
        pd_slot(&parsed, g, &s("float")),
        Some(Slot::Send("0".to_string()))
    );
    assert_eq!(pd_slot(&parsed, g, &s("bang 1")), None);
    assert_eq!(pd_slot(&parsed, g, &s("set 1")), None);
}
