//! Unit tests of hvcc mode's `poly` refusal ([`super::check_hv_poly`], [`super::POLY_HV_REFUSAL`]): a `poly` box is
//! refused with the reason the box is not admitted (the queue lowers the body of hvcc's libs/pd/poly.pd, but only
//! one patch of it was measured against hvcc), before any path names a symptom of the box; libpd and pdlang mode
//! keep their own refusal.
use super::*;
use crate::control::ControlPlan;
use crate::pdparse::{parse_patch, CompatMode};

/// hvcc's tests/pd/control/test-poly.pd, cut down: a loadbang drives two notes into `poly 8 1`, whose three outlets go
/// to a `pack 0 0 0` and a `print`.
const POLY: &str = "#N canvas 0 0 400 400 10;\n#X obj 10 10 loadbang;\n#X msg 10 40 60 64;\n\
#X obj 10 70 poly 8 1;\n#X obj 10 100 pack 0 0 0;\n#X obj 10 130 print;\n\
#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 1 3 1;\n#X connect 2 2 3 2;\n\
#X connect 3 0 4 0;\n";

fn patch(text: &str, mode: CompatMode) -> Patch {
    let mut p = parse_patch(text).expect("parses");
    p.compat = mode;
    p
}

#[test]
fn hvcc_mode_refuses_poly_with_its_reason() {
    let Err(e) = ControlPlan::build(&patch(POLY, CompatMode::Hvcc)) else {
        panic!("hvcc mode built a plan for `poly`");
    };
    assert!(e.starts_with("control: `poly` (node 2): "), "{}", e);
    assert!(e.ends_with(POLY_HV_REFUSAL), "{}", e);
    for part in [
        "libs/pd/poly.pd",
        // What the queue lowers of the body.
        "counting loop",
        "`table $0-pitches`, `$0-used`, `$0-ids`",
        "control `tabwrite` / `tabread`",
        // Why the box stays refused.
        "only that one patch was measured",
        "not gated against hvcc yet",
    ] {
        assert!(POLY_HV_REFUSAL.contains(part), "{}", part);
    }
    // No shape of the body is named as unlowered any more.
    for gone in ["share one canvas", "synchronous message loop", "spigot"] {
        assert!(!POLY_HV_REFUSAL.contains(gone), "{}", gone);
    }
    // The old symptoms are no longer the diagnostic.
    assert!(!e.contains("is not a supported control"), "{}", e);
}

#[test]
fn hvcc_mode_refuses_an_unconnected_poly_too() {
    let text = "#N canvas 0 0 400 400 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 print;\n\
#X obj 100 70 poly 4;\n#X connect 0 0 1 0;\n";
    assert_eq!(
        check_hv_poly(&patch(text, CompatMode::Hvcc)),
        Err(cerr(
            &patch(text, CompatMode::Hvcc).nodes[2],
            POLY_HV_REFUSAL
        ))
    );
}

#[test]
fn pd_modes_and_poly_free_patches_are_unchanged() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let p = patch(POLY, mode);
        assert_eq!(check_hv_poly(&p), Ok(()), "{:?}", mode);
        if let Err(e) = ControlPlan::build(&p) {
            assert!(!e.contains(POLY_HV_REFUSAL), "{:?}: {}", mode, e);
        }
    }
    // Only the class `poly` itself: a message or a print label naming it is no `poly` box.
    let text = POLY
        .replace("poly 8 1", "pack 0 0")
        .replace("#X msg 10 40 60 64;", "#X msg 10 40 poly;")
        .replace("#X obj 10 130 print;", "#X obj 10 130 print poly;");
    assert_eq!(check_hv_poly(&patch(&text, CompatMode::Hvcc)), Ok(()));
}
