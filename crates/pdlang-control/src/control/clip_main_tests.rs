//! libpd / pdlang mode: a float into the main (signal) inlet 0 of `clip~` when no signal reaches it
//! (`expand_clip_main_controls`). Pd's `clip~` is `CLASS_MAINSIGNALIN` (`src/d_math.c`), so the float is the inlet's
//! scalar, which Pd copies into a full vector every tick: a message-driven `sig~`. hvcc mode and every shape with a signal
//! edge into inlet 0 keep their diagnostics.

use super::*;
use crate::pdparse::CompatMode;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;

fn pp(text: &str, compat: CompatMode) -> Patch {
    let mut p =
        crate::pdtree::parse_patch_file("t.pd", &format!("#N canvas 0 0 100 100 10;\n{}", text))
            .expect("parses");
    p.compat = compat;
    p
}

/// `loadbang -> [800( -> clip~ 1 999999 -> *~ (right)`, an `osc~` on the left: J09's shape.
const LOADBANG_FLOAT: &str = "#X obj 0 0 loadbang;\n#X msg 0 0 800;\n#X obj 0 0 clip~ 1 999999;\n#X obj 0 0 osc~ 300;\n\
                              #X obj 0 0 *~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 4 1;\n\
                              #X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 4 0 5 1;\n";

/// The same with an `osc~` into the `clip~` AND the float: a signal plus a control edge on inlet 0.
const MIXED: &str = "#X obj 0 0 loadbang;\n#X msg 0 0 800;\n#X obj 0 0 clip~ 1 999999;\n#X obj 0 0 osc~ 300;\n\
                     #X obj 0 0 *~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 2 0;\n\
                     #X connect 2 0 4 1;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 4 0 5 1;\n";

/// A control edge into the lower bound too (`[r lo]` into inlet 1), with the float on inlet 0.
const BOUND_TOO: &str = "#X obj 0 0 loadbang;\n#X msg 0 0 800;\n#X obj 0 0 clip~ 1 999999;\n#X obj 0 0 osc~ 300;\n\
                         #X obj 0 0 *~;\n#X obj 0 0 dac~;\n#X obj 0 0 r lo;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                         #X connect 6 0 2 1;\n#X connect 2 0 4 1;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 4 0 5 1;\n";

/// The same with a signal source into inlet 1: the `clip~` is not rewritten by this function either way.
const SIGNAL_BOUND: &str = "#X obj 0 0 loadbang;\n#X msg 0 0 800;\n#X obj 0 0 clip~ 1 999999;\n#X obj 0 0 osc~ 300;\n\
                            #X obj 0 0 *~;\n#X obj 0 0 dac~;\n#X obj 0 0 phasor~ 2;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                            #X connect 6 0 2 1;\n#X connect 2 0 4 1;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 4 0 5 1;\n";

fn into(p: &Patch, node: usize, inlet: InletIdx) -> Vec<&Edge> {
    p.edges
        .iter()
        .filter(|e| e.dst_node == NodeId::from_untyped(node) && e.dst_inlet == inlet)
        .collect()
}

fn clip_index(p: &Patch) -> usize {
    p.nodes
        .iter()
        .find(|n| n.name == "clip~")
        .unwrap()
        .index
        .untyped()
}

#[test]
fn a_float_into_clip_inlet_0_gets_a_sig_in_front_in_the_pd_modes() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let before = pp(LOADBANG_FLOAT, mode);
        let after = expand_clip_main_controls(&before);
        assert_eq!(after.nodes.len(), before.nodes.len() + 1, "{:?}", mode);
        let var = after.nodes.last().unwrap();
        assert_eq!((var.name.as_str(), var.kind), ("sig~", NodeKind::Object));
        assert_eq!(var.args, vec![Arg::Num(0.0)]);
        let clip = clip_index(&after);
        // The `sig~` is the only edge into inlet 0, and the float's edge now ends at the `sig~`.
        let main = into(&after, clip, InletIdx::new(0));
        assert_eq!(main.len(), 1, "{:?}", mode);
        assert_eq!(
            (main[0].src_node, main[0].src_outlet),
            (var.index, OutletIdx::new(0))
        );
        let fed = into(&after, var.index.untyped(), InletIdx::new(0));
        assert_eq!(fed.len(), 1);
        assert_eq!(
            fed[0].src_node,
            NodeId::new(1),
            "the message box feeds the sig~"
        );
        // The rest of the patch is untouched.
        assert_eq!(after.edges.len(), before.edges.len() + 1);
    }
}

#[test]
fn hvcc_mode_keeps_the_clip_unchanged() {
    let before = pp(LOADBANG_FLOAT, CompatMode::Hvcc);
    let after = expand_clip_main_controls(&before);
    assert_eq!(after.nodes.len(), before.nodes.len());
    assert_eq!(after.edges.len(), before.edges.len());
    let clip = clip_index(&after);
    assert_eq!(
        into(&after, clip, InletIdx::new(0))[0].src_node,
        NodeId::new(1)
    );
}

#[test]
fn a_signal_plus_a_control_edge_on_inlet_0_is_left_alone() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang, CompatMode::Hvcc] {
        let before = pp(MIXED, mode);
        let after = expand_clip_main_controls(&before);
        assert_eq!(after.nodes.len(), before.nodes.len(), "{:?}", mode);
        assert_eq!(after.edges.len(), before.edges.len(), "{:?}", mode);
    }
}

/// A `clip~` in a sub-patch (a `block~` region is one) keeps its refusal: only the top-level canvas is rewritten, and the
/// `sig~` of a top-level `clip~` stays in the top-level canvas, whatever sub-patches the patch holds.
#[test]
fn only_a_top_level_clip_is_rewritten() {
    let sub = "#X obj 0 0 loadbang;\n#X msg 0 0 800;\n#N canvas 0 0 1 1 s 0;\n#X obj 0 0 inlet;\n#X obj 0 0 clip~ 0 1;\n\
               #X obj 0 0 outlet~;\n#X obj 0 0 block~ 128;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X restore 0 0 pd s;\n\
               #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let before = pp(sub, mode);
        assert!(before.nodes.iter().any(
            |n| n.name == "clip~" && n.index >= NodeId::from_untyped(crate::pdparse::SUB_BASE)
        ));
        let after = expand_clip_main_controls(&before);
        assert_eq!(after.nodes.len(), before.nodes.len(), "{:?}", mode);
        assert_eq!(after.edges.len(), before.edges.len(), "{:?}", mode);
        // With a sub-patch beside it, a top-level `clip~`'s `sig~` still lands in the top-level canvas.
        let beside = format!(
            "{}#N canvas 0 0 1 1 s 0;\n#X obj 0 0 inlet;\n#X obj 0 0 outlet~;\n#X connect 0 0 1 0;\n#X restore 0 0 pd s;\n",
            LOADBANG_FLOAT
        );
        let before = pp(&beside, mode);
        assert!(before
            .nodes
            .iter()
            .any(|n| n.index >= NodeId::from_untyped(crate::pdparse::SUB_BASE)));
        let after = expand_clip_main_controls(&before);
        assert_eq!(after.nodes.len(), before.nodes.len() + 1, "{:?}", mode);
        let var = after.nodes.iter().find(|n| n.name == "sig~").unwrap();
        assert!(
            var.index < NodeId::from_untyped(crate::pdparse::SUB_BASE),
            "{:?}",
            mode
        );
    }
}

#[test]
fn a_clip_with_no_edge_into_inlet_0_is_left_alone() {
    let before = pp(
        "#X obj 0 0 clip~ 0 1;\n#X obj 0 0 osc~ 300;\n#X obj 0 0 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n",
        CompatMode::Pdlang,
    );
    let after = expand_clip_main_controls(&before);
    assert_eq!(after.nodes.len(), before.nodes.len());
}

/// A `bang` or a symbol into `clip~` is a Pd error ("clip~: no method for 'bang'"), which a `sig~` would swallow: the
/// refusal stays. A list is the same, a float is the rewrite.
#[test]
fn a_message_box_that_is_not_one_float_keeps_the_refusal() {
    for (body, rewritten) in [
        ("bang", false),
        ("symbol x", false),
        ("1 2", false),
        ("-2", true),
        ("0.5", true),
    ] {
        let text = LOADBANG_FLOAT.replace("#X msg 0 0 800;", &format!("#X msg 0 0 {};", body));
        let before = pp(&text, CompatMode::Pdlang);
        let after = expand_clip_main_controls(&before);
        assert_eq!(
            after.nodes.len(),
            before.nodes.len() + usize::from(rewritten),
            "{}",
            body
        );
    }
}

#[test]
fn another_signal_only_class_is_left_alone() {
    // `wrap~` and `abs~` keep the message-into-signal-only-object refusal.
    for class in ["wrap~", "abs~"] {
        let before = pp(
            &format!(
                "#X obj 0 0 loadbang;\n#X msg 0 0 800;\n#X obj 0 0 {};\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n\
                 #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
                class
            ),
            CompatMode::Pdlang,
        );
        let after = expand_clip_main_controls(&before);
        assert_eq!(after.nodes.len(), before.nodes.len(), "{}", class);
    }
}

#[test]
fn control_edges_into_the_bounds_compose_with_the_main_inlet_rewrite() {
    let p = pp(BOUND_TOO, CompatMode::Pdlang);
    let main = expand_clip_main_controls(&p);
    let clip = clip_index(&main);
    // After the main-inlet rewrite the bound's control edge is still on inlet 1 ...
    assert_eq!(into(&main, clip, InletIdx::new(1)).len(), 1);
    // ... and `expand_clip_controls` (run next) gives the bound its own message-driven `sig~` (the pd modes keep the
    // `clip~`), which it leaves alone otherwise.
    let alone = expand_clip_controls(&p);
    assert_eq!(alone, p);
    let both = expand_clip_controls(&main);
    assert_eq!(both.nodes.len(), main.nodes.len() + 1);
    assert!(both
        .nodes
        .iter()
        .all(|n| n.name != "min~" && n.name != "max~"));
    let var = into(&both, clip, InletIdx::new(1));
    assert_eq!(var.len(), 1);
    let v = both.node(var[0].src_node).expect("the bound's var");
    assert_eq!(
        (v.name.as_str(), v.args.clone()),
        ("sig~", vec![crate::pdparse::Arg::Num(1.0)])
    );
    assert_eq!(
        into(&both, v.index.untyped(), InletIdx::new(0)).len(),
        1,
        "the `r lo` edge moved to the var"
    );
    assert!(
        matches!(both.node(NodeId::from_untyped(clip)).unwrap().args[0], crate::pdparse::Arg::Sym(ref s) if s == super::desugar::PD_CLIP_CELL)
    );
}

#[test]
fn a_signal_into_a_bound_is_not_this_rewrites_business() {
    let p = pp(SIGNAL_BOUND, CompatMode::Pdlang);
    let after = expand_clip_main_controls(&p);
    // The float on inlet 0 is still rewritten (the bound's signal edge is the lowering's to refuse or lower).
    assert_eq!(after.nodes.len(), p.nodes.len() + 1);
    let clip = clip_index(&after);
    assert_eq!(into(&after, clip, InletIdx::new(1)).len(), 1);
}
