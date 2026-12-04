//! `iemmeth`: the IEM GUIs' methods from a message box, lowered or refused by name.

use super::super::desugar_gui;
use super::*;
use crate::control::check_lowered_classes_env;
use crate::pdparse::CompatMode;

fn parse_patch_mode(src: &str, mode: CompatMode) -> Result<Patch, String> {
    let mut p = crate::pdtree::parse_patch_file("t.pd", src)?;
    p.compat = mode;
    Ok(p)
}

fn lowered(src: &str) -> Patch {
    desugar_gui(&parse_patch_mode(src, CompatMode::Libpd).expect("parse"))
}

const HEAD: &str = "#N canvas 0 0 450 300 10;\n#X obj 20 20 loadbang;\n";

#[test]
fn nbx_range_is_refused_by_name() {
    let src = format!(
        "{HEAD}#X msg 20 50 range 0 10;\n#X obj 20 80 nbx 5 14 -1e+37 1e+37 0 0 empty empty empty 0 -8 0 10 \
         #fcfcfc #000000 #000000 0 256;\n#X obj 20 110 print N;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 2 0 3 0;\n"
    );
    let e = check_lowered_classes_env(&lowered(&src), false, false).unwrap_err();
    assert!(
        e.contains(
            "`nbx` (node 2): `nbx`'s `range` method (it clips the value the box holds to the new range, \
             `my_numbox_check_minmax`) is not supported in libpd / pdlang mode"
        ),
        "{e}"
    );
}

#[test]
fn slider_range_lowers_to_an_unconnected_route_outlet() {
    let src = format!(
        "{HEAD}#X msg 20 50 range 0 10 \\, 5;\n#X obj 20 80 hsl 128 15 0 127 0 0 empty empty empty -2 -8 0 10 \
         #fcfcfc #000000 #000000 0 1;\n#X obj 20 110 print H;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 2 0 3 0;\n"
    );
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
