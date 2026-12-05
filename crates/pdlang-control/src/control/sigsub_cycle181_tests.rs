//! Cycle 181 (w1-fecrate, O23 crate-split prerequisite; M8 B-OP8 / G5): the two S5 signal-subpatch refusal tests
//! that exercise the control layer's `check_sig_subpatch` / `check_hvcc_rejects`. They lived in `crates/pdlang-front/src/pdtree.rs`'s
//! test module, the last front-end code to name `crate::control`; moving them here lets the front end
//! (`pdlex` / `pdtree` / `pdparse` / `expr`) name no control/lower item even in test code, so it can split into
//! its own crate. The tests are unchanged except for dropping the `crate::control::` prefixes (now direct `use`);
//! the `hv` / `named` helpers are re-created locally with the same bodies.
use crate::control::{
    check_hvcc_rejects, check_sig_subpatch, SIGSUB_EMPTY_OUTLET_REFUSAL,
    SIGSUB_INNER_INLET_REFUSAL, SIGSUB_MESSAGE_REFUSAL, SIGSUB_ZERO_REFUSAL,
};
use crate::pdparse::{Node, Patch, SIG_LET_IN, SIG_LET_INNER_INLET, SIG_LET_ZERO};
use crate::pdtree::parse_patch_file;

/// The patch as hvcc mode reads it (hvcc's front end and `-fcompat=hvcc`): these S5 refusals are hvcc mode's; the pd
/// modes' readings are `sigsub_pd_msg_tests`.
fn hv(text: &str) -> Patch {
    let mut p = parse_patch_file("t.pd", text).expect("parses");
    p.compat = crate::pdparse::CompatMode::Hvcc;
    p
}
fn named<'a>(p: &'a Patch, name: &str) -> Vec<&'a Node> {
    p.nodes.iter().filter(|n| n.name == name).collect()
}

#[test]
fn s5_zero_buffer_shapes_refused_with_cause() {
    // [V14]: a sub-patch with no signal object -> hvcc's ZERO buffer: refused, never silence.
    let t = "#N canvas 0 0 400 300 10;\n#X obj 10 10 sig~ 0.5;\n#N canvas 0 0 300 200 mix 0;\n\
            #X obj 10 10 inlet~;\n#X obj 10 60 outlet~;\n#X connect 0 0 1 0;\n#X restore 10 100 pd mix;\n\
            #X obj 10 160 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    let p = hv(t);
    assert_eq!(named(&p, SIG_LET_ZERO).len(), 1);
    let e = check_sig_subpatch(&p).unwrap_err();
    assert!(e.contains(SIGSUB_ZERO_REFUSAL), "{}", e);
    // An outlet~ with nothing inside (another object makes the sub-graph run).
    let t2 = "#N canvas 0 0 400 300 10;\n#N canvas 0 0 300 200 g 0;\n#X obj 10 10 osc~ 3;\n\
            #X obj 10 60 outlet~;\n#X obj 80 60 outlet~;\n#X connect 0 0 1 0;\n#X restore 10 10 pd g;\n\
            #X obj 10 60 dac~;\n#X connect 0 0 1 0;\n#X connect 0 1 1 1;\n";
    let e2 = check_sig_subpatch(&hv(t2)).unwrap_err();
    assert!(e2.contains(SIGSUB_EMPTY_OUTLET_REFUSAL), "{}", e2);
}

#[test]
fn s5_messages_order_classes_and_root_lets_refused() {
    // A message into a sub-patch inlet~ from the parent.
    let m = "#N canvas 0 0 400 300 10;\n#X obj 10 10 loadbang;\n#N canvas 0 0 300 200 g 0;\n\
            #X obj 10 10 inlet~;\n#X obj 10 30 *~ 2;\n#X obj 10 60 outlet~;\n#X connect 0 0 1 0;\n\
            #X connect 1 0 2 0;\n#X restore 10 50 pd g;\n#X obj 10 90 dac~;\n#X connect 0 0 1 0;\n\
            #X connect 1 0 2 0;\n";
    let e = check_sig_subpatch(&hv(m)).unwrap_err();
    assert!(e.contains(SIGSUB_MESSAGE_REFUSAL), "{}", e);
    // An order-dependent class inside a signal sub-patch.
    let d = "#N canvas 0 0 400 300 10;\n#X obj 10 10 osc~ 3;\n#N canvas 0 0 300 200 g 0;\n\
            #X obj 10 10 inlet~;\n#X obj 10 30 delwrite~ dl 10;\n#X obj 80 30 delread~ dl 1;\n\
            #X obj 80 60 outlet~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X restore 10 50 pd g;\n\
            #X obj 10 90 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    // Cycle 66 (B74 (b)): the delay family is lowered in hvcc's per-graph order (lower hv mode);
    // a signal send inside the sub-patch keeps the S5 order-class refusal.
    assert!(check_sig_subpatch(&hv(d)).is_ok());
    // Cycle 71 (B-OP5 step 7): `s~` / `r~` pass this check too (lower orders them per graph or refuses);
    // so does `throw~` in hvcc mode (hvcc's signal send under another name prefix, ordered as `s~` is).
    let s = d.replace("delwrite~ dl 10", "s~ dl");
    assert!(check_sig_subpatch(&hv(&s)).is_ok());
    let t = d.replace("delwrite~ dl 10", "throw~ dl");
    let mut pt = hv(&t);
    pt.compat = crate::pdparse::CompatMode::Hvcc;
    assert!(check_sig_subpatch(&pt).is_ok());
    // A ROOT-canvas outlet~ in a flattened (S5) file keeps hvcc's top-level text.
    let r = "#N canvas 0 0 400 300 10;\n#N canvas 0 0 300 200 g 0;\n#X obj 10 10 osc~ 3;\n\
            #X obj 10 60 outlet~;\n#X connect 0 0 1 0;\n#X restore 10 10 pd g;\n#X obj 10 60 outlet~;\n\
            #X connect 0 0 1 0;\n";
    let p = hv(r);
    assert!(!p.nesting.is_empty());
    let e = check_hvcc_rejects(&p).unwrap_err();
    assert!(e.contains("ERROR_NO_TOPLEVEL_SIGNAL_LETS"), "{}", e);
    // An edge into an inlet~ object from inside its own canvas moves to the internal inlet.
    let i = "#N canvas 0 0 400 300 10;\n#X obj 10 10 osc~ 3;\n#N canvas 0 0 300 200 g 0;\n\
            #X obj 10 10 inlet~;\n#X obj 10 30 *~ 2;\n#X obj 10 60 outlet~;\n#X obj 80 5 sig~ 1;\n\
            #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 0 0;\n#X restore 10 50 pd g;\n\
            #X obj 10 90 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    let p = hv(i);
    assert!(p.edges.iter().any(|e| e.dst_inlet == SIG_LET_INNER_INLET
        && p.node(e.dst_node)
            .map(|n| n.name == SIG_LET_IN)
            .unwrap_or(false)));
    let e = check_sig_subpatch(&p).unwrap_err();
    assert!(e.contains(SIGSUB_INNER_INLET_REFUSAL), "{}", e);
}

/// libpd / pdlang mode: `tabwrite~`, `tabread~`, `tabread4~` and `tabreceive~` in a signal sub-patch pass the
/// order-class check (the lowering orders them in Pd's nested DSP sort and names every shape it cannot), and so do
/// `throw~` and, with no signal table writer in the patch, `tabosc4~` / `tabplay~`. hvcc mode passes `tabwrite~`,
/// `tabread~` and `tabread4~` (ordered by hvcc's per-graph signal order in the lowering) and keeps the others refused.
#[test]
fn pd_modes_pass_the_table_classes_hvcc_keeps_the_refusal() {
    use crate::pdparse::CompatMode;
    let shape = |obj: &str| {
        format!(
            "#N canvas 0 0 400 300 10;\n#X obj 10 10 osc~ 3;\n#N canvas 0 0 300 200 g 0;\n#X obj 10 10 inlet~;\n\
             #X obj 10 30 {obj};\n#X obj 10 60 outlet~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X restore 10 50 pd g;\n#X obj 10 90 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
        )
    };
    let with_mode = |text: &str, mode: CompatMode| {
        let mut p = hv(text);
        p.compat = mode;
        p
    };
    for obj in ["tabread~ t", "tabread4~ t", "tabreceive~ t", "tabwrite~ t"] {
        let text = shape(obj);
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            assert!(
                check_sig_subpatch(&with_mode(&text, mode)).is_ok(),
                "{obj} {mode:?}"
            );
        }
        // hvcc mode: the lowering orders `tabwrite~` / `tabread~` / `tabread4~` by hvcc's per-graph order
        // (`HvGraphs::before`); `tabreceive~` keeps the refusal.
        let hv_mode = check_sig_subpatch(&with_mode(&text, CompatMode::Hvcc));
        if obj == "tabreceive~ t" {
            let e = hv_mode.unwrap_err();
            assert!(
                e.contains("inside a signal sub-patch: hvcc runs a sub-graph at its own place")
                    && e.ends_with("order-dependent class"),
                "{obj}: {e}"
            );
        } else {
            assert!(hv_mode.is_ok(), "{obj} Hvcc: {hv_mode:?}");
        }
    }
    // `tabosc4~`, `tabplay~` and `throw~` pass too in the pd modes (Pd's sort; no signal table writer here), and a
    // `tabreceive~` beside a `tabsend~` (the lowering places it by Pd's sort); hvcc mode keeps them refused but
    // `throw~` (ordered as hvcc's signal send).
    let sender = shape("tabreceive~ t").replace(
        "#X obj 10 90 dac~;",
        "#X obj 10 90 dac~;\n#X obj 90 90 tabsend~ t;",
    );
    for text in [
        shape("tabosc4~ t"),
        shape("tabplay~ t"),
        shape("throw~ t"),
        sender,
    ] {
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            assert!(
                check_sig_subpatch(&with_mode(&text, mode)).is_ok(),
                "{mode:?}: {text}"
            );
        }
        let hv_mode = check_sig_subpatch(&with_mode(&text, CompatMode::Hvcc));
        if text == shape("throw~ t") {
            assert!(hv_mode.is_ok(), "{hv_mode:?}");
            continue;
        }
        let e = hv_mode.unwrap_err();
        assert!(e.contains("order-dependent class"), "{e}");
    }
    // With a signal table writer in the patch a `tabosc4~` / `tabplay~` keeps a refusal in the pd modes, naming Pd's
    // sort; a `tabsend~` in a sub-patch with no reblocking `block~` keeps it too.
    let written = shape("tabosc4~ t").replace(
        "#X obj 10 90 dac~;",
        "#X obj 10 90 dac~;\n#X obj 90 90 tabwrite~ t;",
    );
    for text in [written, shape("tabsend~ t")] {
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let e = check_sig_subpatch(&with_mode(&text, mode)).unwrap_err();
            assert!(
                e.contains("under -fcompat=libpd or pdlang: its place in Pd's DSP sort"),
                "{mode:?}: {e}"
            );
        }
    }
}
