//! `cos~` in a reblocked canvas of any overlap, and the boxes the never-fires drop takes out of one (`dead.rs`
//! [`never_fire_drops`]): what lowers, what [`prune`] takes out and what stays refused. The probes against libpd are
//! `tests/cases/overlap.mk`'s rows.
use super::super::super::*;
use super::super::region::region_signal_ok;
use super::{never_fire_drops, prune};
use pdlang_front::diag::Diag;
use pdlang_front::ids::NodeId;
use pdlang_front::pdparse::CompatMode;

const MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

const BNG: &str = "bng 15 250 50 0 empty empty empty 0 -6 0 8 -262144 -1 -1";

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

/// `phasor~ 220 -> [pd sub: inlet~ -> <body> -> outlet~, block~ <block>] -> dac~`: `body` is the boxes between the
/// sub-patch's `inlet~` (box 0) and its `outlet~` (box 1), then its `block~` (box 2); `wires` its connections.
fn reblocked(block: &str, body: &str, wires: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 12;\n#X obj 10 10 phasor~ 220;\n#N canvas 0 0 450 300 sub 0;\n\
         #X obj 10 10 inlet~;\n#X obj 10 200 outlet~;\n#X obj 150 10 block~ {block};\n{body}{wires}\
         #X restore 10 50 pd sub;\n#X obj 10 100 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n"
    )
}

/// The sub-patch's `inlet~ -> cos~ (box 3) -> *~ 0.25 (box 4) -> outlet~`.
fn cos_body(block: &str) -> String {
    reblocked(
        block,
        "#X obj 10 40 cos~;\n#X obj 10 70 *~ 0.25;\n",
        "#X connect 0 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 1 0;\n",
    )
}

/// The sub-patch's live `inlet~ -> *~ 0.5 (box 3) -> outlet~` beside an unfed `bng` (box 4) -> `samplerate~` (5) ->
/// `/ 1024` (6) -> `osc~` (7) -> `tabwrite~ mt` (8), the `bng` also into the writer (a window table's rebuild that
/// never runs).
fn dead_chain(block: &str) -> String {
    let p = reblocked(
        block,
        &format!(
            "#X obj 10 40 *~ 0.5;\n#X obj 150 40 {BNG};\n#X obj 150 70 samplerate~;\n#X obj 150 100 / 1024;\n\
             #X obj 150 130 osc~;\n#X obj 150 160 tabwrite~ mt;\n"
        ),
        "#X connect 0 0 3 0;\n#X connect 3 0 1 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n\
         #X connect 6 0 7 0;\n#X connect 7 0 8 0;\n#X connect 4 0 8 0;\n",
    );
    format!("{p}#N canvas 0 0 450 300 (subpatch) 0;\n#X array mt 256 float 0;\n#X restore 200 10 graph;\n")
}

/// The class names of `p`'s object boxes.
fn classes(p: &pdlang_front::pdparse::Patch) -> Vec<String> {
    p.nodes
        .iter()
        .filter(|n| n.kind == pdlang_front::pdparse::NodeKind::Object)
        .map(|n| n.name.clone())
        .collect()
}

#[test]
fn cos_is_a_region_class() {
    assert!(region_signal_ok("cos~"));
}

#[test]
fn cos_alone_lowers_in_a_reblocked_canvas_of_any_overlap() {
    for mode in MODES {
        for block in ["256 4", "1024 4", "512 2", "256"] {
            lower(&cos_body(block), mode)
                .unwrap_or_else(|e| panic!("{mode:?} block~ {block}: {e}"));
        }
    }
}

#[test]
fn a_live_osc_beside_cos_lowers_at_an_overlap_above_1() {
    // The `osc~` steps at the canvas's rate (`region_tests.rs`
    // `an_oscillator_in_an_overlapped_region_steps_at_the_canvas_rate`).
    let text = reblocked(
        "256 4",
        "#X obj 10 40 cos~;\n#X obj 10 70 osc~ 100;\n#X obj 10 100 *~;\n",
        "#X connect 0 0 3 0;\n#X connect 3 0 5 0;\n#X connect 4 0 5 1;\n#X connect 5 0 1 0;\n",
    );
    for mode in MODES {
        lower(&text, mode).unwrap_or_else(|e| panic!("{mode:?}: {e}"));
    }
}

#[test]
fn a_never_firing_chain_in_a_reblocked_canvas_is_no_member_of_it() {
    for mode in MODES {
        for block in ["256 4", "256"] {
            lower(&dead_chain(block), mode)
                .unwrap_or_else(|e| panic!("{mode:?} block~ {block}: {e}"));
            let pruned = prune(&parsed(&dead_chain(block), mode));
            let left = classes(&pruned);
            for gone in ["samplerate~", "/", "osc~", "tabwrite~", "bng"] {
                assert!(
                    !left.iter().any(|c| c == gone),
                    "{mode:?} {block}: {gone} left: {left:?}"
                );
            }
            for kept in ["*~", "block~", "phasor~", "dac~"] {
                assert!(
                    left.iter().any(|c| c == kept),
                    "{mode:?} {block}: {kept} gone: {left:?}"
                );
            }
        }
    }
}

#[test]
fn the_drop_set_is_the_never_firing_chain_only() {
    let p = parsed(&dead_chain("256 4"), CompatMode::Libpd);
    let drops = never_fire_drops(&p);
    let mut got: Vec<String> = drops
        .iter()
        .map(|&i| {
            p.node(NodeId::from_untyped(i))
                .expect("a node")
                .name
                .clone()
        })
        .collect();
    got.sort();
    assert_eq!(got, ["/", "bng", "osc~", "samplerate~", "tabwrite~"]);
}

#[test]
fn a_live_fed_osc_chain_stays_refused() {
    // `r freq -> / 1024 -> osc~ -> *~ 0.5 -> outlet~` at overlap 4: a host can send `freq`, so the chain is live.
    let text = reblocked(
        "256 4",
        "#X obj 150 40 r freq;\n#X obj 150 70 / 1024;\n#X obj 150 100 osc~;\n#X obj 150 130 *~ 0.5;\n",
        "#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 1 0;\n#X connect 0 0 6 1;\n",
    );
    for mode in MODES {
        let e = lower(&text, mode).expect_err("refused");
        assert!(e.text().contains("`osc~`"), "{mode:?}: {e}");
    }
}

#[test]
fn a_canvas_the_check_passes_is_not_desugared_by_prune() {
    for mode in MODES {
        let p = parsed(&cos_body("256 4"), mode);
        assert_eq!(classes(&prune(&p)), classes(&p), "{mode:?}");
    }
}

#[test]
fn hvcc_mode_keeps_the_never_firing_chain() {
    let p = parsed(&dead_chain("256 4"), CompatMode::Hvcc);
    assert_eq!(classes(&prune(&p)), classes(&p));
}
