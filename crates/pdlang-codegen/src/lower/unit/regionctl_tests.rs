//! A float into a reblocked canvas (a region, `lower/unit/region.rs`), libpd / pdlang mode: the control boxes of the
//! canvas build as at the root, a float into a binop's scalar inlet or `clip~`'s bounds builds through a value cell
//! of the canvas, and every other message into a signal object keeps its refusal text
//! (docs/DESIGN-region-control.md 2.2 items 1-2, section 3). The gated rows against libpd are
//! `harness/testdata/regionctl-cycle295/`.
use super::super::super::switch::BLOCK_REBLOCK_REFUSAL;
use super::super::super::*;
use super::canvas_of;
use pdlang_front::pdparse::{CompatMode, SUB_BASE};

const MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// The text of a refused message into a region's signal object.
const MSG_REFUSAL: &str =
    "inside the reblocked canvas is not built (its kernel runs at the canvas's block size, which \
                           the message's tick does not reach)";

/// `osc~ 330 -> pd r -> dac~` (both channels), the sub-patch `pd r` holding `inner` (boxes, then connections) after
/// `inlet~` (node `SUB_BASE`), `outlet~` (`SUB_BASE + 1`) and `block~ 256` (`SUB_BASE + 2`); `inner`'s first box is
/// `SUB_BASE + 3`. `top` boxes follow the root's `dac~` (node 2); the sub-patch is node 1.
fn region(inner: &str, top: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 330;\n#N canvas 0 0 450 300 r 0;\n#X obj 10 10 inlet~;\n\
         #X obj 10 200 outlet~;\n#X obj 200 10 block~ 256;\n{}#X restore 10 50 pd r;\n#X obj 10 130 dac~;\n{}\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n",
        inner, top
    )
}

fn parsed(text: &str, mode: CompatMode) -> pdlang_front::pdparse::Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

fn lower(text: &str, mode: CompatMode) -> Result<(), String> {
    let ctx = Context::create();
    build_ctx_module_from_graph_seeded(&ctx, "t", &parsed(text, mode), None).map(|m| {
        m.verify().expect("verifies");
    })
}

/// `inlet~ -> X -> outlet~` with `X` the sub-patch's box `SUB_BASE + 3`.
const THROUGH: &str = "#X connect 0 0 3 0;\n#X connect 3 0 1 0;\n";

#[test]
fn a_float_into_a_scalar_inlet_and_control_boxes_in_a_region_build() {
    let rows = [
        // `r -> *~ 1` (its scalar right inlet)
        format!("#X obj 10 40 *~ 1;\n#X obj 100 40 r x;\n{}#X connect 4 0 3 1;\n", THROUGH),
        // every binop with a creation argument
        format!("#X obj 10 40 max~ 0;\n#X obj 100 40 r x;\n{}#X connect 4 0 3 1;\n", THROUGH),
        // an argument-less `*~` (a signal right inlet that takes the float as a constant)
        format!("#X obj 10 40 *~;\n#X obj 100 40 r x;\n{}#X connect 4 0 3 1;\n", THROUGH),
        // `clip~`'s lower bound, and I05 / I06's squelch `r -> expr -> clip~` upper bound
        format!("#X obj 10 40 clip~ -1 1;\n#X obj 100 40 r x;\n{}#X connect 4 0 3 1;\n", THROUGH),
        format!(
            "#X obj 10 40 clip~ -1 1;\n#X obj 100 40 r x;\n#X obj 100 70 expr 0.01*$f1*$f1;\n{}\
             #X connect 4 0 5 0;\n#X connect 5 0 3 2;\n",
            THROUGH
        ),
        // a control chain of the canvas: `r -> f -> + 1 -> t f f -> *~`, and a number box
        format!(
            "#X obj 10 40 *~ 1;\n#X obj 100 40 r x;\n#X obj 100 70 f;\n#X obj 100 100 + 1;\n#X obj 100 130 t f f;\n\
             #X floatatom 200 70 5 0 0 0 - - - 0;\n{}#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n\
             #X connect 7 0 3 1;\n#X connect 7 1 8 0;\n",
            THROUGH
        ),
        // a message box of one number
        format!("#X obj 10 40 *~ 1;\n#X obj 100 40 r x;\n#X msg 100 70 0.5;\n{}#X connect 4 0 5 0;\n#X connect 5 0 3 1;\n", THROUGH),
    ];
    for mode in MODES {
        for inner in &rows {
            let t = region(inner, "");
            assert_eq!(lower(&t, mode), Ok(()), "{:?}: {}", mode, inner);
        }
    }
}

#[test]
fn a_float_from_a_root_number_box_through_a_receive_builds() {
    // I05's squelch: a root number box whose send name the region's `[r]` takes, into `expr -> clip~`.
    let inner = format!(
        "#X obj 10 40 clip~ -1 1;\n#X obj 100 40 r sq;\n#X obj 100 70 expr 0.01*$f1*$f1;\n{}\
         #X connect 4 0 5 0;\n#X connect 5 0 3 2;\n",
        THROUGH
    );
    let t = region(&inner, "#X floatatom 200 10 5 0 0 0 - sq-set sq 0;\n");
    for mode in MODES {
        assert_eq!(lower(&t, mode), Ok(()), "{:?}", mode);
    }
}

fn assert_msg_refusal(t: &str, mode: CompatMode, class: &str, node: usize) {
    let e = lower(t, mode)
        .err()
        .unwrap_or_else(|| panic!("{:?}: not refused: {}", mode, t));
    let want = format!(
        "`block~` (node {}): a float or message into `{}` (node {}) {}",
        SUB_BASE + 2,
        class,
        node,
        MSG_REFUSAL
    );
    assert!(e.contains(&want), "{:?}: want {:?} in {}", mode, want, e);
}

#[test]
fn a_message_no_value_cell_carries_keeps_its_refusal() {
    let x = SUB_BASE + 3;
    let rows = [
        // a float into a binop's left inlet (no signal reaches it)
        ("#X obj 10 40 *~ 1;\n#X obj 100 40 r x;\n#X connect 3 0 1 0;\n#X connect 4 0 3 0;\n".to_string(), "*~"),
        // a non-float message into a scalar inlet: a `set` box, a bang (each fed: an unfed box never sends)
        (
            format!(
                "#X obj 10 40 *~ 1;\n#X msg 100 40 set 3;\n#X obj 100 10 r x;\n{}#X connect 5 0 4 0;\n#X connect 4 0 3 1;\n",
                THROUGH
            ),
            "*~",
        ),
        (format!("#X obj 10 40 *~ 1;\n#X obj 100 40 loadbang;\n{}#X connect 4 0 3 1;\n", THROUGH), "*~"),
        (
            format!(
                "#X obj 10 40 *~ 1;\n#X obj 100 40 t b;\n#X obj 100 10 r x;\n{}#X connect 5 0 4 0;\n#X connect 4 0 3 1;\n",
                THROUGH
            ),
            "*~",
        ),
        // a scalar inlet fed by a signal and a message at once
        (
            format!("#X obj 10 40 *~;\n#X obj 100 40 r x;\n{}#X connect 4 0 3 1;\n#X connect 0 0 3 1;\n", THROUGH),
            "*~",
        ),
        // `clip~`'s main inlet
        ("#X obj 10 40 clip~ -1 1;\n#X obj 100 40 r x;\n#X connect 3 0 1 0;\n#X connect 4 0 3 0;\n".to_string(), "clip~"),
        // `osc~` / `phasor~` inlets (state, not a scalar)
        ("#X obj 10 40 osc~ 100;\n#X obj 100 40 r x;\n#X connect 3 0 1 0;\n#X connect 4 0 3 0;\n".to_string(), "osc~"),
        ("#X obj 10 40 phasor~ 100;\n#X obj 100 40 r x;\n#X connect 3 0 1 0;\n#X connect 4 0 3 1;\n".to_string(), "phasor~"),
        // a `sig~`'s value: not a step-1 form
        ("#X obj 10 40 sig~ 1;\n#X obj 100 40 r x;\n#X connect 3 0 1 0;\n#X connect 4 0 3 0;\n".to_string(), "sig~"),
    ];
    for mode in MODES {
        for (inner, class) in &rows {
            assert_msg_refusal(&region(inner, ""), mode, class, x);
        }
    }
}

#[test]
fn bang_tilde_line_tilde_tabread4_and_signal_to_control_objects_keep_the_reblock_refusal() {
    // Steps 2-3 and the classes that send to control once a run: today's text, naming the object.
    let x = SUB_BASE + 3;
    let rows = [
        ("bang~", "#X obj 10 40 bang~;\n#X obj 100 40 print B;\n#X obj 10 70 *~ 1;\n#X connect 3 0 4 0;\n#X connect 0 0 5 0;\n#X connect 5 0 1 0;\n"),
        ("line~", "#X obj 10 40 line~;\n#X msg 100 40 1 50;\n#X connect 4 0 3 0;\n#X connect 3 0 1 0;\n"),
        ("tabread4~", "#X obj 10 40 tabread4~ t;\n#X obj 100 40 r x;\n#X connect 0 0 3 0;\n#X connect 4 0 3 1;\n#X connect 3 0 1 0;\n"),
        ("snapshot~", "#X obj 10 40 snapshot~;\n#X obj 100 40 print S;\n#X connect 0 0 3 0;\n#X connect 3 0 4 0;\n#X connect 0 0 1 0;\n"),
        ("env~", "#X obj 10 40 env~;\n#X obj 100 40 print S;\n#X connect 0 0 3 0;\n#X connect 3 0 4 0;\n#X connect 0 0 1 0;\n"),
        ("threshold~", "#X obj 10 40 threshold~;\n#X obj 100 40 print S;\n#X connect 0 0 3 0;\n#X connect 3 0 4 0;\n#X connect 0 0 1 0;\n"),
        ("print~", "#X obj 10 40 print~;\n#X connect 0 0 3 0;\n#X connect 0 0 1 0;\n"),
    ];
    for mode in MODES {
        for (class, inner) in rows {
            let e = lower(&region(inner, ""), mode).expect_err("refused");
            let want = format!(
                "`block~` (node {}): {} `{}` (node {})",
                SUB_BASE + 2,
                BLOCK_REBLOCK_REFUSAL,
                class,
                x
            );
            assert!(e.contains(&want), "{:?}: want {:?} in {}", mode, want, e);
        }
    }
}

/// `osc~ 330` into two sub-patches, `pd r` (canvas 1, reblocked by `block~ 256`, `r_inner` after its `inlet~`,
/// `outlet~` and `block~`) and `pd s` (canvas 2, no `block~`: `inlet~ -> *~ 1 -> outlet~` with `r y` into the `*~`'s
/// right inlet), each to one channel.
fn two_canvases(r_inner: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 330;\n#N canvas 0 0 450 300 r 0;\n#X obj 10 10 inlet~;\n\
         #X obj 10 200 outlet~;\n#X obj 200 10 block~ 256;\n{}#X restore 10 50 pd r;\n\
         #N canvas 0 0 450 300 s 0;\n#X obj 10 10 inlet~;\n#X obj 10 40 *~ 1;\n#X obj 10 70 outlet~;\n#X obj 100 10 r y;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 1 1;\n#X restore 100 50 pd s;\n#X obj 10 130 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 1 0 3 0;\n#X connect 2 0 3 1;\n",
        r_inner
    )
}

/// The patch after the two desugar passes of `build.rs` (`expand_clip_controls`, then `insert_binop_vars`), and the
/// nodes they added.
fn desugared(t: &str, mode: CompatMode) -> (pdlang_front::pdparse::Patch, Vec<usize>) {
    let p = parsed(t, mode);
    let q = pdlang_control::control::insert_binop_vars(
        &pdlang_control::control::expand_clip_controls(&p),
    );
    let added = q
        .nodes
        .iter()
        .map(|n| n.index)
        .filter(|i| p.node(*i).is_none())
        .collect();
    (q, added)
}

#[test]
fn the_vars_of_a_regions_binops_and_clip_bounds_are_in_its_canvas() {
    let mul = format!(
        "#X obj 10 40 *~ 1;\n#X obj 100 40 r x;\n{}#X connect 4 0 3 1;\n",
        THROUGH
    );
    let clip = format!(
        "#X obj 10 40 clip~ -1 1;\n#X obj 100 40 r x;\n#X obj 100 70 r z;\n{}#X connect 4 0 3 1;\n#X connect 5 0 3 2;\n",
        THROUGH
    );
    for mode in MODES {
        // `*~`'s var in the region (canvas 1); the plain sub-patch's var keeps the index past the whole patch.
        let (q, added) = desugared(&two_canvases(&mul), mode);
        let vars: Vec<&pdlang_front::pdparse::Node> = added
            .iter()
            .filter_map(|i| q.node(*i))
            .filter(|n| n.name == "sig~")
            .collect();
        assert_eq!(vars.len(), 2, "{:?}: {:?}", mode, added);
        let into = |n: &pdlang_front::pdparse::Node| {
            q.edges
                .iter()
                .find(|e| e.src_node == n.index)
                .map(|e| e.dst_node)
        };
        for v in &vars {
            let dst = into(v).expect("feeds its binop");
            if canvas_of(dst) == 1 {
                assert_eq!(v.index, SUB_BASE + 5, "{:?}", mode);
            } else {
                assert_eq!(v.index, 2 * SUB_BASE + 4, "{:?}", mode);
            }
        }
        // `clip~`'s `min~` and both bounds' vars in the region.
        let (q, added) = desugared(&two_canvases(&clip), mode);
        let ns: Vec<(String, usize)> = added
            .iter()
            .filter_map(|i| q.node(*i))
            .filter(|n| canvas_of(n.index) == 1)
            .map(|n| (n.name.clone(), n.index))
            .collect();
        let count = |c: &str| ns.iter().filter(|(n, _)| n == c).count();
        assert_eq!(
            (count("min~"), count("sig~")),
            (1, 2),
            "{:?}: {:?}",
            mode,
            ns
        );
    }
}

#[test]
fn hvcc_mode_keeps_the_vars_past_the_whole_patch() {
    let mul = format!(
        "#X obj 10 40 *~ 1;\n#X obj 100 40 r x;\n{}#X connect 4 0 3 1;\n",
        THROUGH
    );
    let (_, added) = desugared(&two_canvases(&mul), CompatMode::Hvcc);
    assert!(added.iter().all(|i| canvas_of(*i) == 2), "{:?}", added);
}
