//! `iemmeth`: the IEM GUIs' methods from a message box, lowered or refused by name.

use super::super::desugar_gui;
use super::*;
use crate::control::check_lowered_classes_env;
use crate::pdparse::CompatMode;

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
        e.contains(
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
    assert_eq!(p.node(1).expect("msg").body, ["motion", "-3"]);
    let route = p.nodes.iter().find(|n| n.name == "route").expect("route");
    let body = p
        .edges
        .iter()
        .find(|e| e.src_node == route.index && e.src_outlet == route.args.len())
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
                && e.src_outlet == set
                && e.dst_node == d
                && e.dst_inlet == 1),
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
        .find(|e| e.src_node == route.index && e.src_outlet == 0)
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
    assert_eq!(p.node(1).expect("msg").body, vec!["5".to_string()]);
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
        .any(|e| e.src_node == 1 && e.dst_node == r.index));
    assert!(p
        .edges
        .iter()
        .any(|e| e.src_node == r.index && e.src_outlet == 1 && e.dst_node == 2));
    assert!(!p
        .edges
        .iter()
        .any(|e| e.src_node == r.index && e.src_outlet == 0));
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
        e.contains("`hradio`'s `single_change` method (vanilla Pd posts"),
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
        e.contains("`hsl`'s `init` method (at load it changes whether the box sends"),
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
        check_lowered_classes_env(&p, false, false).unwrap_err()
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
                    p.node(1).expect("msg").body,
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
                    .any(|e| e.src_node == 1 && e.dst_node == r.index));
                assert!(!p
                    .edges
                    .iter()
                    .any(|e| e.src_node == r.index && e.src_outlet == 0));
                let body = p
                    .edges
                    .iter()
                    .find(|e| e.src_node == r.index && e.src_outlet == 1)
                    .map(|e| e.dst_node)
                    .unwrap_or_else(|| panic!("{msg} {gui}: no reject edge"));
                assert!(!p
                    .edges
                    .iter()
                    .any(|e| e.src_node == 1 && e.dst_node == body));
            }
        }
    }
}

#[test]
fn a_malformed_editor_method_keeps_its_old_result() {
    // Pd's argument check refuses these (a number for `label`'s A_DEFSYM, a symbol or nothing for `orientation`'s
    // A_FLOAT; a `$` name pdlang does not read), and `orientation` is not a method of `tgl` / `nbx` / `bng`.
    let cases = [
        ("label 5", HSL),
        ("label \\$1", HSL),
        ("orientation", HSL),
        (
            "orientation foo",
            "hradio 15 1 0 8 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0",
        ),
        (
            "orientation 1",
            "tgl 15 0 empty empty empty 17 7 0 10 #fcfcfc #000000 #000000 0 1",
        ),
        (
            "orientation 1",
            "bng 15 250 50 0 empty empty empty 17 7 0 10 #fcfcfc #000000 #000000",
        ),
    ];
    for (msg, gui) in cases {
        let src = editor_patch(msg, gui, false);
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
        assert_eq!(p.node(1).expect("msg").body, body, "{msg} {gui}");
    }
}
