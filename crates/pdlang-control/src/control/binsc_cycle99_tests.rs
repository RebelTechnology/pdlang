//! Cycle 99 (w2-binsc, BACKLOG B-OP7 (e)): a signal binop inlet reported as "signal AND control, hvcc rejects it" where hvcc compiles the
//! patch. Quotes: `35ea9b65:harness/evidence/binsc-cycle99/hvcc_quotes99b.txt` (BC01-BC13 hvcc, PD01-PD04 pdlang's front end); the shapes of the
//! three library patches (FmPerc, Kick_Drum, Dustbowl) in `35ea9b65:harness/evidence/binsc-cycle99/logs/shapes99b_*.txt`; hvcc builds of the probes
//! in `logs/hvcc_probes99b.txt`.
//!
//! Finding: none of the three has a mixed inlet in hvcc's graph. FmPerc and Kick_Drum are read FLAT by pdlang's front end (a control-only
//! `pd` sub-patch in a file whose `~` objects are all in the root, D3), so sub-patch connect lines land on root nodes; Dustbowl feeds a
//! `+~` from a `pd @hv_obj __rpole~f` box (an hvcc IR object, a signal source) that pdlang counts as a control source. The gate that
//! refuses them is unchanged (lowering needs the front end, `pdtree.rs`, or hvcc IR objects, `lower/**`: not this task's files); the
//! TEXT is narrowed to what is true. A compile of the Dustbowl shape no longer gets that far: the loader refuses the `pd @hv_obj`
//! box itself, an hvcc IR object (`pdtree::hv_ir_box`).

use super::hvcc_test::parse_patch_file;
use super::*;

/// lower::build_graph_module's rewrite order (build.rs), up to the control plan.
fn lowered(text: &str) -> Patch {
    let p = parse_patch_file("t.pd", text).expect("parses");
    let ek = else_knob_as_knob(&p);
    let hvi = lower_hv_init(&ek).expect("hv_init");
    let cyc = drop_cyclone_bitwise_messages(&hvi);
    let (cyc, _w) = drop_plain_inlet_messages(&cyc);
    let cyc = insert_cyclone_cmp_vars(&cyc);
    let cyc = expand_clip_controls(&cyc);
    let cyc = expand_lop_controls(&cyc);
    let cyc = insert_binop_vars(&cyc);
    desugar_gui(&cyc)
}

fn err_of(text: &str) -> String {
    ControlPlan::build(&lowered(text)).expect_err("refused")
}

/// harness/testdata/binsc-cycle99/probes/f99b_b05.pd: FmPerc / Kick_Drum's shape. The root holds `osc~` and `*~`; a control-only
/// `pd ctl` sub-patch (`inlet` -> `f` -> `outlet`, one connect line `0 0 2 0` in its own numbering) is read flat, so that line is the
/// root edge `r gate` -> `*~` inlet 0, next to the real `osc~` -> `*~` inlet 0. hvcc compiles it (logs/hvcc_probes99b.txt).
const FLAT_SUB: &str = "#N canvas 0 0 600 400 10;\n#X obj 10 10 r gate @hv_param 0 1 0.5;\n#X obj 10 40 osc~ 300;\n#X obj 10 90 *~;\n\
#X obj 10 130 dac~;\n#N canvas 0 0 450 300 ctl 0;\n#X obj 10 10 inlet;\n#X obj 10 40 f;\n#X obj 10 70 outlet;\n#X connect 0 0 2 0;\n\
#X restore 120 10 pd ctl;\n#X connect 0 0 4 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n";

/// f99b_c03.pd: Dustbowl's shape. A `+~` inlet 0 fed by `osc~ 300` and by a `pd @hv_obj __neg~f` box (an hvcc IR object with a signal
/// outlet); a host parameter puts the patch on the host-parameter path, where the mixed-inlet gate runs first. hvcc compiles it.
const IR_BOX: &str = "#N canvas 0 0 600 400 10;\n#X obj 10 10 r gate @hv_param 0 1 0.5;\n#X obj 120 10 osc~ 200;\n\
#N canvas 0 22 450 300 @hv_obj 0;\n#X restore 120 50 pd @hv_obj __neg~f;\n#X obj 10 90 +~;\n#X obj 10 130 dac~;\n#X obj 10 50 osc~ 300;\n\
#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 3 0 4 1;\n#X connect 5 0 3 0;\n";

/// A genuinely mixed inlet in a faithful graph (no sub-patch, no IR box): a host parameter and an `osc~` both into `*~` inlet 0. hvcc
/// rejects it (logs/hvcc_probes99b.txt f99b_a01 / a02: "A binary operator cannot have both a signal and control connection ...").
const TRUE_MIX: &str = "#N canvas 0 0 600 400 10;\n#X obj 10 10 r gate @hv_param 0 1 0.5;\n#X obj 10 40 osc~ 300;\n#X obj 10 90 *~;\n\
#X obj 10 130 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n";

/// Cycle 100 (w1-d3): `FLAT_SUB` is no longer read flat (a control-only `pd` sub-patch in a file whose `~` objects are all in the root is
/// flattened by the historical rule, docs/DESIGN-parser.md §2.18). The flat read stays for a sub-canvas the rule cannot take. Cycle 101
/// (w1-sublets): a `graph` restore is flattened too now (§2.19), so the stand-in is a sub-canvas closed by a restore word that is neither
/// `pd` nor `graph`.
fn flat_sub_graph() -> String {
    FLAT_SUB.replace("#X restore 120 10 pd ctl;", "#X restore 120 10 other;")
}

#[test]
fn a_flat_read_sub_patch_does_not_get_hvccs_rejection_text() {
    // cycle 100: the b05 miniature is flattened and lowers (hvcc compiles it)
    assert!(
        ControlPlan::build(&lowered(FLAT_SUB)).is_ok(),
        "{:?}",
        ControlPlan::build(&lowered(FLAT_SUB)).err()
    );
    let e = err_of(&flat_sub_graph());
    assert!(e.contains("`*~` (node 2)"), "{}", e);
    assert!(e.contains("reads flat"), "{}", e);
    assert!(e.contains("is still in the root graph"), "{}", e);
    assert!(!e.contains("hvcc rejects it"), "{}", e);
    assert!(!e.contains(MIXED_INLET_REFUSAL), "{}", e);
}

/// The loader (the front end of the driver and the render commands, in every mode) refuses a `pd @hv_obj <type>` box of
/// a type pdlang does not collapse at the box, before the control layer sees the patch: the Dustbowl shapes stop there.
/// [`IR_BOX_REFUSAL`] stays for a caller of `parse_patch_file` alone (the tests below), which skips the loader's checks.
#[test]
fn the_loader_refuses_the_hv_obj_box_at_the_box() {
    use crate::pdtree::{LoadError, HV_IR_OBJECT_REFUSAL};
    let probes = [
        (IR_BOX, "t.pd:5:19", "__neg~f"),
        (
            include_str!("../../../../harness/testdata/binsc-cycle99/probes/f99b_c01.pd"),
            "t.pd:5:19",
            "__neg~f",
        ),
        (
            include_str!("../../../../harness/testdata/binsc-cycle99/probes/f99b_c02.pd"),
            "t.pd:6:19",
            "__rpole~f",
        ),
        (
            include_str!("../../../../harness/testdata/binsc-cycle99/probes/f99b_c03.pd"),
            "t.pd:5:19",
            "__neg~f",
        ),
    ];
    for (text, at, ty) in probes {
        let want = format!(
            "{}: error: `pd @hv_obj {}`: {}",
            at, ty, HV_IR_OBJECT_REFUSAL
        );
        match super::hvcc_test::load_patch_file("t.pd", text) {
            Err(LoadError::Refused(ds)) => assert_eq!(ds, vec![want], "{}", text),
            other => panic!("not refused by the loader: {:?}", other.map(|_| ())),
        }
    }
}

#[test]
fn an_hv_obj_box_source_is_named_and_not_called_a_control_connection() {
    let e = err_of(IR_BOX);
    assert!(e.contains("`+~` (node 3)"), "{}", e);
    assert!(e.contains("`pd @hv_obj <type>` box"), "{}", e);
    // the box is the restore node: file order r gate 0, osc~ 1, box 2, +~ 3
    assert!(e.ends_with(" 2"), "{}", e);
    assert!(!e.contains("hvcc rejects it"), "{}", e);
}

#[test]
fn a_true_mix_in_a_faithful_graph_still_names_hvccs_rejection() {
    let e = err_of(TRUE_MIX);
    assert!(e.contains("`*~` (node 2)"), "{}", e);
    assert!(e.contains(MIXED_INLET_REFUSAL), "{}", e);
    assert!(
        e.contains("A binary operator cannot have both a signal and control connection"),
        "{}",
        e
    );
}

#[test]
fn the_gate_is_unchanged_only_the_text_moves() {
    // pdlang's reading still flags all three; nothing the queue path refused is accepted now.
    // (cycle 100: FLAT_SUB itself is flattened now, so the flat read is stood in by the `graph`-closed variant)
    for t in [flat_sub_graph().as_str(), IR_BOX, TRUE_MIX] {
        let p = lowered(t);
        assert!(mixed_binop_inlet(&p).is_some(), "{}", t);
        assert!(ControlPlan::build(&p).is_err(), "{}", t);
    }
}

#[test]
fn the_flat_text_is_named_before_the_ir_box_text() {
    // The IR-box patch alone names the box; with a sub-patch `inlet` left in the root graph (a flat read) the flat text comes first.
    let mut p = lowered(IR_BOX);
    let n = p.nodes.iter().find(|n| n.name == "+~").unwrap().clone();
    assert!(flat_subpatch_let(&p).is_none());
    assert!(binop_mix_refusal(&p, &n).contains("hvcc IR object"));
    p.nodes.push(Node {
        index: 90,
        kind: NodeKind::Object,
        name: "inlet".to_string(),
        args: Vec::new(),
        body: Vec::new(),
    });
    let e = binop_mix_refusal(&p, &n);
    assert!(
        e.contains("reads flat") && !e.contains("hvcc IR object"),
        "{}",
        e
    );
}

#[test]
fn a_flattened_sub_patch_leaves_no_let_behind() {
    // control only, no `~` anywhere: the historical flattening splices the lets away, so the guard never fires.
    let t = "#N canvas 0 0 600 400 10;\n#X obj 10 10 loadbang;\n#N canvas 0 0 450 300 ctl 0;\n#X obj 10 10 inlet;\n#X obj 10 40 f;\n\
             #X obj 10 70 outlet;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X restore 10 40 pd ctl;\n#X obj 10 90 print;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    let p = parse_patch_file("t.pd", t).expect("parses");
    assert!(
        flat_subpatch_let(&p).is_none(),
        "{:?}",
        p.nodes.iter().map(|n| &n.name).collect::<Vec<_>>()
    );
    // and the same shape with a `~` object in the root was the flat (D3) read the guard names; since cycle 100 it is flattened too
    let s = t.replace(
        "#X obj 10 90 print;",
        "#X obj 10 90 print;\n#X obj 10 120 osc~ 100;",
    );
    let q = parse_patch_file("t.pd", &s).expect("parses");
    assert!(flat_subpatch_let(&q).is_none());
    // the flat read remains where the rule cannot take the sub-canvas (here: closed by a restore word that is neither `pd` nor
    // `graph`; cycle 101 flattens a `graph` restore)
    let g = s.replace("#X restore 10 40 pd ctl;", "#X restore 10 40 other;");
    let r = parse_patch_file("t.pd", &g).expect("parses");
    assert!(flat_subpatch_let(&r).is_some());
}
