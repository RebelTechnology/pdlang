//! Vanilla Pd's class aliases and the bare iemgui boxes in libpd / pdlang mode ([`pd_class_aliases`], run by
//! [`else_knob_as_knob`]); hvcc mode keeps every box as written. Probes: the p202 rows of `tests/cases/vanobj.mk`.
use super::*;
use crate::control::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const MODES: [CompatMode; 3] = [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

fn args_text(n: &Node) -> String {
    n.args
        .iter()
        .map(|a| match a {
            Arg::Num(v) => format!("{}", v),
            Arg::Sym(s) => s.clone(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn every_alias_takes_its_targets_name_in_the_pd_modes_only() {
    let want = [
        ("toggle", "tgl"),
        ("hslider", "hsl"),
        ("vslider", "vsl"),
        ("my_canvas", "cnv"),
        ("my_numbox", "nbx"),
        ("rdb", "hradio"),
        ("radiobut", "hradio"),
        ("radiobutton", "hradio"),
        ("fswap", "swap"),
        // A lone `page` box (an empty sub-canvas) keeps its name and refusal, like a lone `pd` box.
        ("page", "page"),
    ];
    assert_eq!(PD_CLASS_ALIASES, &want[..want.len() - 1]);
    for mode in MODES {
        for (alias, target) in want {
            let p = else_knob_as_knob(&pt(&format!("#X obj 10 10 {} 1;\n", alias), mode));
            let got = &p.nodes[0];
            let name = if mode.follows_pd() { target } else { alias };
            assert_eq!(got.name, name, "{} in {:?}", alias, mode);
            // An argument the box has is kept as it is.
            assert_eq!(got.args, vec![Arg::Num(1.0)], "{} in {:?}", alias, mode);
        }
    }
}

#[test]
fn the_old_dials_keep_their_names_and_take_the_radios_defaults_in_the_pd_modes() {
    for mode in MODES {
        for class in ["hdl", "vdl"] {
            let p = else_knob_as_knob(&pt(&format!("#X obj 10 10 {};\n", class), mode));
            assert_eq!(p.nodes[0].name, class, "{:?}", mode);
            assert_eq!(p.nodes[0].args.is_empty(), !mode.follows_pd(), "{:?}", mode);
            assert_eq!(refused_reason(&p.nodes[0]), Some(HDL_VDL_REFUSAL));
        }
    }
    // A connected bare dial is lowered in a pd mode (desugar/dial_tests.rs); hvcc mode keeps hvcc's own verdict.
    let body = "#X obj 10 10 r pin;\n#X obj 10 40 hdl;\n#X obj 10 70 print P;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    for mode in MODES {
        let p = desugar_gui(&else_knob_as_knob(&pt(body, mode)));
        if mode.follows_pd() {
            assert_eq!(p.nodes[1].name, "route", "{:?}", mode);
            assert!(check_lowered_classes(&p).is_ok(), "{:?}", mode);
        } else {
            let e = check_lowered_classes(&p).unwrap_err();
            assert!(
                e.text().contains(B50_NOT_LOWERED) && e.text().contains(HVCC_REJECTS),
                "{}",
                e
            );
        }
    }
}

#[test]
fn a_bare_iemgui_takes_pds_default_record_in_the_pd_modes_only() {
    for mode in MODES {
        for (class, rec) in PD_BARE_IEMGUI {
            let p = else_knob_as_knob(&pt(&format!("#X obj 10 10 {};\n", class), mode));
            let n = &p.nodes[0];
            assert_eq!(n.name, *class);
            if mode.follows_pd() {
                // The record parses as the same box from a file.
                let saved = pt(&format!("#X obj 10 10 {} {};\n", class, rec), mode);
                assert_eq!(n.args, saved.nodes[0].args, "{}", class);
                assert!(args_text(n).starts_with(&rec[..2]), "{}", class);
                // The default state: no init value, no send / receive name.
                assert_eq!(iemgui_init_value(n), None, "{}", class);
                // The old dials name their send / receive where the radio does.
                let (_, si, ri) = *GUI_NAME_ARGS
                    .iter()
                    .find(|(k, _, _)| k == class)
                    .unwrap_or(&("hdl", 4, 5));
                assert_eq!(n.args[si], Arg::Sym("empty".into()), "{}", class);
                assert_eq!(n.args[ri], Arg::Sym("empty".into()), "{}", class);
            } else {
                assert!(n.args.is_empty(), "{} in hvcc mode", class);
            }
        }
    }
    // The aliases first take their target's name, then its defaults.
    let p = else_knob_as_knob(&pt(
        "#X obj 10 10 toggle;\n#X obj 10 40 rdb;\n",
        CompatMode::Libpd,
    ));
    assert_eq!(p.nodes[0].name, "tgl");
    assert!(tgl_names_empty(&p.nodes[0]));
    assert_eq!(
        p.nodes[0].args.len(),
        14,
        "the nonzero value 1 is the 14th field"
    );
    assert_eq!(p.nodes[0].args[13], Arg::Num(1.0));
    assert_eq!(p.nodes[1].name, "hradio");
    assert_eq!(p.nodes[1].args.len(), 15);
    assert_eq!(p.nodes[1].args[3], Arg::Num(8.0), "8 cells");
    // A box with a record (or any argument) and the boxes without defaults here are left as they are.
    let p = else_knob_as_knob(&pt(
        "#X obj 10 10 tgl 19 0 empty empty empty 0 -10 0 12 #fcfcfc #000000 #000000 0 1;\n\
         #X obj 10 40 bng;\n#X obj 10 70 cnv;\n",
        CompatMode::Pdlang,
    ));
    assert_eq!(p.nodes[0].args.len(), 14);
    assert_eq!(p.nodes[0].args[0], Arg::Num(19.0));
    assert!(p.nodes[1].args.is_empty() && p.nodes[2].args.is_empty());
}

#[test]
fn a_patch_without_an_alias_or_bare_iemgui_is_unchanged() {
    let body = "#X obj 10 10 tgl 15 0 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0 1;\n\
                #X obj 10 40 swap 1;\n";
    for mode in MODES {
        let p = pt(body, mode);
        assert_eq!(else_knob_as_knob(&p), p, "{:?}", mode);
    }
}

#[test]
fn a_bare_tgl_becomes_the_unnamed_tgl_body_in_the_pd_modes() {
    let body = "#X obj 10 10 r pin;\n#X obj 10 40 toggle;\n#X obj 10 70 print P;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let p = desugar_gui(&else_knob_as_knob(&pt(body, mode)));
        assert_eq!(p.nodes[1].name, "tgl", "{:?}", mode);
        assert!(is_fed_gui_lib(&p.nodes[1], true), "{:?}", mode);
        assert!(check_lowered_classes(&p).is_ok(), "{:?}", mode);
    }
}

#[test]
fn a_bare_slider_and_radio_become_float_bodies_in_the_pd_modes() {
    for class in [
        "hslider",
        "vslider",
        "my_numbox",
        "radiobutton",
        "hsl",
        "vradio",
    ] {
        let body = format!(
            "#X obj 10 10 r pin;\n#X obj 10 40 {};\n#X obj 10 70 print P;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            class
        );
        for mode in MODES {
            let p = desugar_gui(&else_knob_as_knob(&pt(&body, mode)));
            if mode.follows_pd() {
                assert_eq!(p.nodes[1].name, "float", "{} in {:?}", class, mode);
                assert_eq!(p.nodes[1].args, vec![Arg::Num(0.0)], "{}", class);
            } else {
                assert_eq!(p.nodes[1].name, class, "{} in hvcc mode", class);
            }
        }
    }
}

#[test]
fn a_page_sub_canvas_is_read_as_a_pd_one_in_the_pd_modes() {
    let text = "#N canvas 0 0 400 300 10;\n#X obj 10 10 r pin;\n#N canvas 0 0 300 200 sub 0;\n\
                #X obj 10 10 inlet;\n#X obj 10 40 * 2;\n#X obj 10 70 outlet;\n#X connect 0 0 1 0;\n\
                #X connect 1 0 2 0;\n#X restore 10 40 page sub;\n#X obj 10 70 print P;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    let pd_text = text.replace("restore 10 40 page sub", "restore 10 40 pd sub");
    for mode in MODES {
        let (p, _) = crate::pdtree::load_patch_file_mode("t.pd", text, mode).expect("loads");
        let (q, _) = crate::pdtree::load_patch_file_mode("t.pd", &pd_text, mode).expect("loads");
        let has_mul = p.nodes.iter().any(|n| n.name == "*");
        if mode.follows_pd() {
            assert_eq!(p, q, "{:?}: `page` reads as `pd`", mode);
            assert!(has_mul, "{:?}: the sub-canvas is flattened", mode);
        } else {
            assert_ne!(p, q, "hvcc mode keeps `page` as written");
        }
    }
}
