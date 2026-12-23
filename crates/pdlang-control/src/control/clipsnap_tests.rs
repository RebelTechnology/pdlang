//! libpd / pdlang mode: a `snapshot~` on the run-time queue (banged by a `metro`) reading a `clip~` whose bound a
//! message sets. `expand_clip_controls` gives each message-fed bound a message-driven `sig~`; the patch enters the
//! queue as decoupled from the signal graph (its timed static path refuses it), and the plan lists that `sig~`'s
//! queue cell in `sigs`, so the lowering reads the `sig~` from the cell. hvcc mode keeps its refusal (pinned with
//! the compile in `crates/pdlang-codegen/src/lower/resolve/clipsnap_tests.rs`). The gated rows against libpd are the
//! compliance suite's `clipsnap-` rows (`tests/cases/clipsnap.mk`).

use super::*;
use crate::pdparse::CompatMode;

fn pp(text: &str, compat: CompatMode) -> Patch {
    let mut p =
        crate::pdtree::parse_patch_file("t.pd", &format!("#N canvas 0 0 100 100 10;\n{}", text))
            .expect("parses");
    p.compat = compat;
    p
}

/// `loadbang -> metro 50 -> [t b b]`, its right outlet banging `snapshot~ -> print X`; `osc~ 330 -> clip~ 0 ->
/// snapshot~` and `-> *~ 0.1 -> dac~`; the metro also sends `[1(` to the `clip~`'s upper bound (inlet 2).
const HI: &str = "#X obj 20 20 loadbang;\n#X obj 20 50 metro 50;\n#X obj 20 80 t b b;\n#X obj 20 110 snapshot~;\n\
                  #X obj 20 140 print X;\n#X obj 20 170 osc~ 330;\n#X obj 20 200 clip~ 0;\n#X msg 20 230 1;\n\
                  #X obj 20 260 *~ 0.1;\n#X obj 20 290 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                  #X connect 2 1 3 0;\n#X connect 3 0 4 0;\n#X connect 5 0 6 0;\n#X connect 1 0 7 0;\n\
                  #X connect 7 0 6 2;\n#X connect 6 0 3 0;\n#X connect 6 0 8 0;\n#X connect 8 0 9 1;\n";

/// The same with the message into the lower bound (inlet 1) of a `clip~ -1 1`.
const LO: &str = "#X obj 20 20 loadbang;\n#X obj 20 50 metro 50;\n#X obj 20 80 t b b;\n#X obj 20 110 snapshot~;\n\
                  #X obj 20 140 print X;\n#X obj 20 170 osc~ 330;\n#X obj 20 200 clip~ -1 1;\n#X msg 20 230 -0.5;\n\
                  #X obj 20 260 *~ 0.1;\n#X obj 20 290 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                  #X connect 2 1 3 0;\n#X connect 3 0 4 0;\n#X connect 5 0 6 0;\n#X connect 1 0 7 0;\n\
                  #X connect 7 0 6 1;\n#X connect 6 0 3 0;\n#X connect 6 0 8 0;\n#X connect 8 0 9 1;\n";

/// Both bounds of a `clip~ -1 1`, `[-0.5(` into inlet 1 and `[0.25(` into inlet 2.
const BOTH: &str = "#X obj 20 20 loadbang;\n#X obj 20 50 metro 50;\n#X obj 20 80 t b b;\n#X obj 20 110 snapshot~;\n\
                    #X obj 20 140 print X;\n#X obj 20 170 osc~ 330;\n#X obj 20 200 clip~ -1 1;\n#X msg 20 230 -0.5;\n\
                    #X obj 20 260 *~ 0.1;\n#X obj 20 290 dac~;\n#X msg 120 230 0.25;\n#X connect 0 0 1 0;\n\
                    #X connect 1 0 2 0;\n#X connect 2 1 3 0;\n#X connect 3 0 4 0;\n#X connect 5 0 6 0;\n\
                    #X connect 1 0 7 0;\n#X connect 7 0 6 1;\n#X connect 1 0 10 0;\n#X connect 10 0 6 2;\n\
                    #X connect 6 0 3 0;\n#X connect 6 0 8 0;\n#X connect 8 0 9 1;\n";

/// [`HI`]'s `clip~` inside a signal sub-patch `[pd c]` (`inlet~`, a control `inlet` into the upper bound, `outlet~`).
const SUB: &str = "#X obj 20 20 loadbang;\n#X obj 20 50 metro 50;\n#X obj 20 80 t b b;\n#X obj 20 110 snapshot~;\n\
                   #X obj 20 140 print X;\n#X obj 20 170 osc~ 330;\n#N canvas 0 22 450 300 c 0;\n\
                   #X obj 20 20 inlet~;\n#X obj 120 20 inlet;\n#X obj 20 80 clip~ 0;\n#X obj 20 120 outlet~;\n\
                   #X connect 0 0 2 0;\n#X connect 1 0 2 2;\n#X connect 2 0 3 0;\n#X restore 20 200 pd c;\n\
                   #X msg 20 230 1;\n#X obj 20 260 *~ 0.1;\n#X obj 20 290 dac~;\n#X connect 0 0 1 0;\n\
                   #X connect 1 0 2 0;\n#X connect 2 1 3 0;\n#X connect 3 0 4 0;\n#X connect 5 0 6 0;\n\
                   #X connect 1 0 7 0;\n#X connect 7 0 6 1;\n#X connect 6 0 3 0;\n#X connect 6 0 8 0;\n\
                   #X connect 8 0 9 1;\n";

/// A decoupled queue patch with no `sig~`: `loadbang -> metro 50 -> snapshot~ -> print`, `osc~ 330 -> snapshot~`
/// and `-> dac~`.
const NO_SIG: &str = "#X obj 20 20 loadbang;\n#X obj 20 50 metro 50;\n#X obj 20 110 snapshot~;\n\
                      #X obj 20 140 print X;\n#X obj 20 170 osc~ 330;\n#X obj 20 290 dac~;\n#X connect 0 0 1 0;\n\
                      #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 4 0 2 0;\n#X connect 4 0 5 0;\n";

/// The plan of `text` after the lowering's `clip~` rewrites (main inlet, then bounds), and that patch.
fn plan(text: &str, compat: CompatMode) -> (Patch, ControlPlan) {
    let p = expand_clip_controls(&expand_clip_main_controls(&pp(text, compat)));
    let c = ControlPlan::build(&p)
        .expect("a plan")
        .expect("a control part");
    (p, c)
}

/// The synthesized bound `sig~` nodes (the ones the source patch lacks), in node order.
fn bound_sigs(p: &Patch, text: &str) -> Vec<usize> {
    let before = pp(text, p.compat);
    p.nodes
        .iter()
        .filter(|n| n.name == "sig~" && before.node(n.index).is_none())
        .map(|n| n.index.untyped())
        .collect()
}

#[test]
fn each_bound_sig_is_a_queue_cell_the_plan_lists_in_the_pd_modes() {
    for (text, nsig) in [(HI, 1), (LO, 1), (BOTH, 2), (SUB, 1)] {
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let (p, c) = plan(text, mode);
            let q = c.queue.as_ref().expect("the run-time queue takes it");
            let sigs = bound_sigs(&p, text);
            assert_eq!(sigs.len(), nsig, "{:?}", mode);
            for s in sigs {
                let cell = q
                    .sig_cells
                    .iter()
                    .find(|(n, _)| *n == NodeId::new(s))
                    .map(|(_, c)| q.cells[(*c).index()])
                    .expect("a queue cell for the bound sig~");
                assert_eq!(
                    c.sigs
                        .iter()
                        .find(|(n, _)| *n == NodeId::from_untyped(s))
                        .map(|x| x.1),
                    Some(cell),
                    "{:?}: the plan lists sig~ {} with its cell's initial value",
                    mode,
                    s
                );
            }
        }
    }
}

#[test]
fn a_decoupled_queue_patch_without_a_sig_keeps_an_empty_list() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let (_, c) = plan(NO_SIG, mode);
        let q = c.queue.as_ref().expect("the run-time queue takes it");
        assert!(q.sig_cells.is_empty());
        assert!(c.sigs.is_empty() && c.oscs.is_empty() && c.phasors.is_empty());
    }
}
