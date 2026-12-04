//! `-fhost-gui`'s control part (`control/hostgui.rs`): the keep-set, the listed `tgl`'s rewrite and the display
//! entries of the run-time queue plan, on patches whose box table is written by hand (a flat patch: a box's node is
//! its index).
use super::super::super::*;
use super::gui_keep_set;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";

fn pt(body: &str) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = CompatMode::Libpd;
    p
}

/// The build's host options under `-fhost-gui` with the listed boxes `(node, class, flags)`, table index in order.
fn gui_opts(boxes: &[(usize, &'static str, u32)]) -> HostOpts {
    let mut o = HostOpts {
        host_gui: true,
        ..HostOpts::default()
    };
    for (i, (n, cls, flags)) in boxes.iter().enumerate() {
        o.add_gui_box(i as u32, Some(*n), cls, *flags);
    }
    o
}

const NBX: &str =
    "nbx 5 14 -1e+37 1e+37 0 0 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0 256";
const HSL: &str = "hsl 128 15 0 127 0 0 empty empty empty -2 -8 0 10 #fcfcfc #000000 #000000 0 1";
const TGL: &str = "tgl 15 0 empty empty empty 17 7 0 10 #fcfcfc #000000 #000000 0 1";

/// tests/patches/hostgui/phg_set.pd: `[r s] -> [set $1(` into an nbx, an hsl and a tgl, each into a print.
fn set_patch() -> Patch {
    pt(&format!(
        "#X obj 20 20 r s;\n#X msg 20 50 set \\$1;\n#X obj 20 80 {};\n#X obj 20 110 {};\n#X obj 20 140 {};\n\
         #X obj 20 170 print N;\n#X obj 20 200 print H;\n#X obj 20 230 print T;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n#X connect 1 0 3 0;\n#X connect 1 0 4 0;\n#X connect 2 0 5 0;\n#X connect 3 0 6 0;\n\
         #X connect 4 0 7 0;\n",
        NBX, HSL, TGL
    ))
}

#[test]
fn without_the_flag_nothing_is_kept_listed_or_reported() {
    let p = set_patch();
    assert!(gui_keep_set(&p).is_empty());
    let q = build_queue(&desugar_gui(&p));
    // without the flag the boxes' `set` is lowered (desugar/iemmeth.rs) and nothing is reported to a host
    let q = q.expect("lowered");
    assert!(q.gui.is_empty() && q.gui_in.is_empty());
}

#[test]
fn a_set_into_listed_boxes_is_stored_and_reported() {
    let p = set_patch();
    let o = gui_opts(&[(1, "msg", 1), (2, "nbx", 3), (3, "hsl", 3), (4, "tgl", 3)]);
    let q = with_host_opts(o, || build_queue(&desugar_gui(&p)))
        .unwrap_or_else(|e| panic!("lowers: {}", e));
    let idx: Vec<u32> = q.gui.iter().map(|g| g.index).collect();
    assert_eq!(idx, vec![1, 2, 3]);
    assert!(q.gui.iter().all(|g| g.n == 1));
    // nothing prints: a `set` outputs nothing
    assert!(q.run(48000.0, 512).is_empty());
}
