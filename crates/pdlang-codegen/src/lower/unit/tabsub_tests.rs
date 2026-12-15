//! A `tabsend~` in a plain sub-patch, libpd / pdlang mode. Below a region (a reblocked canvas, `lower/unit/region.rs`)
//! it is a member of the region, ordered by Pd's DSP sort against the region's `tabreceive~` of its table, in the
//! region's canvas or in the sub-patch, one level of plain sub-patch down or two, in a canvas with a transform or
//! without. In a plain sub-patch of the root (one level down or two) it builds, ordered by Pd's DSP sort against a root
//! `tabreceive~` created before the sub-patch or after it. Below a `switch~` canvas it keeps the class check's
//! refusal. The gated rows against libpd are the `p321*` rows of `tests/cases/vanobj.mk` and
//! `tests/cases/blockunit.mk` (below a region) and the `tspl_*` rows of `tests/cases/tsplace.mk` (the root).
use super::super::super::*;
use pdlang_front::diag::Diag;
use pdlang_front::pdparse::{CompatMode, SUB_BASE};

const MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn parsed(text: &str, mode: CompatMode) -> pdlang_front::pdparse::Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

fn lower(text: &str, mode: CompatMode) -> Result<(), Diag> {
    let ctx = Context::create();
    build_ctx_module_from_graph_seeded(&ctx, "t", &parsed(text, mode), None).map(|m| {
        m.verify().expect("verifies");
    })
}

/// The table `tt` of 1024 points, in a graph of the root.
const TABLE: &str =
    "#N canvas 0 0 450 300 (subpatch) 0;\n#X array tt 1024 float 0;\n#X restore 300 10 graph;\n";

/// The plain sub-patch `pd s`: `inlet~` -> (`tabreceive~ tt` -> `+~` when `ring`) -> `tabsend~ tt`, or, with `deeper`,
/// one more plain sub-patch `pd s2` around that body.
fn sender(ring: bool, deeper: bool) -> String {
    let body = if ring {
        "#X obj 10 10 inlet~;\n#X obj 100 10 tabreceive~ tt;\n#X obj 10 40 +~;\n#X obj 10 70 tabsend~ tt;\n\
         #X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n"
    } else {
        "#X obj 10 10 inlet~;\n#X obj 10 40 *~ 0.5;\n#X obj 10 70 tabsend~ tt;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n"
    };
    if deeper {
        format!(
            "#N canvas 0 0 450 300 s 0;\n#X obj 10 10 inlet~;\n#N canvas 0 0 450 300 s2 0;\n{body}#X restore 10 40 pd s2;\n\
             #X connect 0 0 1 0;\n#X restore 100 40 pd s;\n"
        )
    } else {
        format!("#N canvas 0 0 450 300 s 0;\n{body}#X restore 100 40 pd s;\n")
    }
}

/// `osc~ 330 -> pd r -> dac~`, the region `pd r` at `block~ 1024 4`: `inlet~` (0) into the sub-patch `pd s` (1, the
/// sender) and, with `fft`, through `rfft~` (4) first; `tabreceive~ tt` (2) of the region's canvas -> `outlet~` (3).
fn region(sub: &str, fft: bool) -> String {
    let (unit, wires) = if fft {
        (
            "#X obj 10 40 rfft~;\n",
            "#X connect 0 0 5 0;\n#X connect 5 0 1 0;\n#X connect 2 0 3 0;\n",
        )
    } else {
        ("", "#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n")
    };
    format!(
        "#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 330;\n#N canvas 0 0 450 300 r 0;\n#X obj 10 10 inlet~;\n{sub}\
         #X obj 200 70 tabreceive~ tt;\n#X obj 10 200 outlet~;\n#X obj 200 10 block~ 1024 4;\n{unit}{wires}\
         #X restore 10 50 pd r;\n#X obj 10 130 dac~;\n{TABLE}#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 1 0 2 1;\n"
    )
}

#[test]
fn a_tabsend_in_a_plain_sub_patch_of_a_region_builds() {
    for mode in MODES {
        for ring in [false, true] {
            for deeper in [false, true] {
                for fft in [false, true] {
                    let t = region(&sender(ring, deeper), fft);
                    assert_eq!(
                        lower(&t, mode),
                        Ok(()),
                        "{mode:?} ring {ring} deeper {deeper} fft {fft}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_tabsend_in_a_plain_sub_patch_of_the_root_builds() {
    // `osc~ 330 -> pd s` (the sender, a sub-patch of the root, one level of plain sub-patch down or two), a root
    // `tabreceive~ tt -> dac~` created after the sub-patch or before it: Pd's DSP sort runs the receiver after the
    // sender or before it (reading the points the last tick left), and the lowering orders it so.
    for deeper in [false, true] {
        let s = sender(false, deeper);
        let after = format!(
            "#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 330;\n{s}#X obj 100 10 tabreceive~ tt;\n\
             #X obj 10 130 dac~;\n{TABLE}#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n"
        );
        let before = format!(
            "#N canvas 0 0 450 300 12;\n#X obj 100 10 tabreceive~ tt;\n#X obj 10 10 osc~ 330;\n{s}\
             #X obj 10 130 dac~;\n{TABLE}#X connect 1 0 2 0;\n#X connect 0 0 3 0;\n"
        );
        for mode in MODES {
            for (order, t) in [("after", &after), ("before", &before)] {
                assert!(
                    pdlang_control::control::check_sig_subpatch(&parsed(t, mode)).is_ok(),
                    "{mode:?} deeper {deeper} receiver {order}"
                );
                assert_eq!(
                    lower(t, mode),
                    Ok(()),
                    "{mode:?} deeper {deeper} receiver {order}"
                );
            }
        }
    }
}

#[test]
fn a_tabsend_in_a_sub_patch_of_a_switch_canvas_keeps_its_refusal() {
    // The nearest `block~` / `switch~` canvas above the sender decides: a `switch~` makes no region (the canvas's
    // `tabreceive~` is refused first, by the `switch~` check).
    let t = region(&sender(false, false), false).replace("block~ 1024 4", "switch~");
    for mode in MODES {
        assert!(lower(&t, mode).is_err(), "{mode:?}");
        // The class check alone names the `tabsend~`.
        let e =
            pdlang_control::control::check_sig_subpatch(&parsed(&t, mode)).expect_err("refused");
        assert!(
            e.text()
                .contains(&format!("`tabsend~` (node {})", 2 * SUB_BASE + 2))
                && e.text()
                    .contains("inside a signal sub-patch, under -fcompat=libpd or pdlang"),
            "{mode:?}: {e}"
        );
    }
}
