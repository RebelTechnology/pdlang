//! Control boxes nothing can fire (`lower/unit/dead.rs`): which boxes are dead, what the lowering then lets through and
//! what stays refused. The probes against libpd are `tests/cases/vanobj.mk`'s p290 rows.
use super::super::*;
use super::dead::{dead_nodes, prune};
use pdlang_front::diag::Diag;
use pdlang_front::ids::NodeId;
use pdlang_front::pdparse::{CompatMode, SUB_BASE};

const MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

const BNG: &str = "bng 19 250 50 0 empty empty empty 0 -6 0 8 #dfdfdf #000000 #000000";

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

/// A root patch of `top` boxes around nothing: the box indices of `top` are the nodes'.
fn root(top: &str) -> String {
    format!("#N canvas 0 0 450 300 12;\n{}", top)
}

#[test]
fn unfired_atoms_and_gui_boxes_are_dead_and_what_only_they_reach() {
    let p = parsed(
        &root(&format!(
            "#X floatatom 0 0 5 0 0 0 - - -;\n#X obj 0 0 tabread t;\n#X floatatom 0 0 5 0 0 0 - - -;\n\
             #X obj 0 0 {BNG};\n#X msg 0 0 1;\n#X obj 0 0 loadbang;\n#X obj 0 0 f;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 5 0 6 0;\n\
             #X connect 4 0 6 1;\n"
        )),
        CompatMode::Libpd,
    );
    let d = dead_nodes(&p);
    // atom -> tabread -> atom; bng -> msg (the msg feeds `f`'s right inlet, which `loadbang` also feeds on the left)
    for n in [0, 1, 2, 3, 4] {
        assert!(d.contains(&NodeId::new(n)), "node {n} is dead: {d:?}");
    }
    // `loadbang` fires; `f` has a live source on its left inlet
    for n in [5, 6] {
        assert!(!d.contains(&NodeId::new(n)), "node {n} is live: {d:?}");
    }
}

#[test]
fn a_receive_name_an_init_flag_or_a_live_source_makes_a_box_live() {
    let p = parsed(
        &root(&format!(
            "#X floatatom 0 0 5 0 0 0 - rcv -;\n#X obj 0 0 bng 19 250 50 1 empty empty empty 0 -6 0 8 #dfdfdf #000000 #000000;\n\
             #X obj 0 0 tgl 19 1 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0 1;\n\
             #X obj 0 0 bng 19 250 50 0 empty rcv empty 0 -6 0 8 #dfdfdf #000000 #000000;\n\
             #X obj 0 0 r x;\n#X obj 0 0 {BNG};\n#X obj 0 0 metro 100;\n#X floatatom 0 0 5 0 0 0 - - -;\n\
             #X connect 4 0 5 0;\n#X connect 5 0 7 0;\n"
        )),
        CompatMode::Libpd,
    );
    let d = dead_nodes(&p);
    // a named floatatom, a `bng` / `tgl` with the init flag, a `bng` with a receive name: live roots
    for n in [0, 1, 2, 3] {
        assert!(!d.contains(&NodeId::new(n)), "node {n} is live: {d:?}");
    }
    // a bng fed by `r x` is live, and so is the atom after it
    for n in [5, 7] {
        assert!(!d.contains(&NodeId::new(n)), "node {n} is live: {d:?}");
    }
    // `metro` is not a root, and nothing feeds it
    assert!(!d.contains(&NodeId::new(6)), "{d:?}");
}

#[test]
fn hvcc_mode_takes_nothing_out() {
    let text = root(&format!(
        "#X floatatom 0 0 5 0 0 0 - - -;\n#X obj 0 0 {BNG};\n#X connect 1 0 0 0;\n"
    ));
    let p = parsed(&text, CompatMode::Hvcc);
    let q = prune(&p);
    assert_eq!(q.nodes, p.nodes);
    assert_eq!(q.edges, p.edges);
}

/// `osc~ 330 -> pd r -> dac~`, the sub-patch `inlet~ -> *~ 0.5 -> outlet~` reblocked by `block~ 256` and holding `extra`
/// (boxes 4 on, then connections).
fn live_region(extra: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 330;\n#N canvas 0 0 450 300 r 0;\n#X obj 10 10 inlet~;\n\
         #X obj 10 40 *~ 0.5;\n#X obj 10 70 outlet~;\n#X obj 100 10 block~ 256;\n{extra}#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n#X restore 10 50 pd r;\n#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
    )
}

#[test]
fn an_unfired_cluster_in_a_region_is_not_a_message_into_it() {
    for mode in MODES {
        // `floatatom -> tabread -> floatatom` and `bng -> msg -> bng`: nothing fires either
        let atoms = "#X floatatom 10 100 5 0 0 0 - - -;\n#X obj 10 130 tabread tt;\n#X floatatom 10 160 5 0 0 0 - - -;\n\
                     #X connect 4 0 5 0;\n#X connect 5 0 6 0;\n";
        lower(&live_region(atoms), mode).unwrap_or_else(|e| panic!("{mode:?}: {e}"));
        let chain = format!(
            "#X obj 10 100 {BNG};\n#X msg 10 130 1;\n#X obj 10 160 {BNG};\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n"
        );
        lower(&live_region(&chain), mode).unwrap_or_else(|e| panic!("{mode:?}: {e}"));
    }
}

#[test]
fn a_cluster_a_live_source_reaches_stays_refused() {
    for mode in MODES {
        // a `loadbang` feeds the atom: the cluster is kept, so its `tabread` over a table the patch lacks is refused
        // (the region's control boxes build as at the root)
        let missing = "`tabread` (node 1048582): `tabread` over table `tt`: no `#X array`";
        let live = "#X obj 10 100 loadbang;\n#X floatatom 10 130 5 0 0 0 - - -;\n#X obj 10 160 tabread tt;\n\
                    #X connect 4 0 5 0;\n#X connect 5 0 6 0;\n";
        let e = lower(&live_region(live), mode).expect_err("refused");
        assert!(e.text().contains(missing), "{mode:?}: {e}");
        // an atom with a receive name is live
        let named = "#X floatatom 10 130 5 0 0 0 - rcv -;\n#X obj 10 160 tabread tt;\n#X connect 4 0 5 0;\n";
        let e = lower(&live_region(named), mode).expect_err("refused");
        assert!(
            e.text()
                .contains("`tabread` over table `tt`: no `#X array`"),
            "{mode:?}: {e}"
        );
    }
}

/// `osc~ 330 -> pd g`, the sub-patch `inlet~ -> sqrt~ -> tabsend~ tt` reblocked by `block~ 256`, no `outlet~`; `dac~`
/// takes the `osc~`. `top` adds boxes after the sub-patch (their nodes follow `dac~`, node 2).
fn tabsend_region(top: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 330;\n#N canvas 0 0 450 300 g 0;\n#X obj 10 10 inlet~;\n\
         #X obj 10 40 sqrt~;\n#X obj 10 70 tabsend~ tt;\n#X obj 100 10 block~ 256;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n#X restore 10 50 pd g;\n#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n\
         #X connect 0 0 2 1;\n{top}"
    )
}

#[test]
fn a_region_without_an_outlet_whose_tables_nothing_reads_is_dropped() {
    for mode in MODES {
        // the table is declared, and the region's only work is to fill it
        let text = tabsend_region(
            "#N canvas 0 0 450 300 (subpatch) 0;\n#X array tt 256 float 2;\n#X coords 0 1 256 -1 200 140 1 0 0;\n\
             #X restore 10 90 graph;\n",
        );
        lower(&text, mode).unwrap_or_else(|e| panic!("{mode:?}: {e}"));
    }
}

#[test]
fn a_region_without_an_outlet_keeps_its_refusal_where_the_table_is_named_elsewhere() {
    for mode in MODES {
        for reader in [
            "#X obj 10 90 tabreceive~ tt;\n",
            "#X obj 10 90 tabread~ tt;\n",
            // a control reader a `loadbang` fires
            "#X obj 10 90 loadbang;\n#X obj 10 120 tabread tt;\n#X connect 3 0 4 0;\n",
        ] {
            let text = tabsend_region(reader);
            let e = lower(&text, mode).expect_err("refused");
            assert!(
                e.text().contains("without an `outlet~`"),
                "{mode:?} {reader}: {e}"
            );
        }
    }
}

/// `loadbang -> tabwrite~ tt` fed by `phasor~ 750`, and a second `tabwrite~ tt` started by `start` (a `bng` pair when
/// `dead`, a `loadbang` when not), then a reader created before both (`phasor~ 750 -> *~ 64 -> tabread~ tt -> dac~`).
fn two_writers(dead: bool) -> String {
    let starter = if dead {
        format!("#X obj 0 0 {BNG};\n#X obj 0 0 {BNG};\n")
    } else {
        "#X obj 0 0 loadbang;\n#X obj 0 0 t b;\n".to_string()
    };
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 phasor~ 750;\n#X obj 0 0 *~ 64;\n#X obj 0 0 tabread~ tt;\n#X obj 0 0 dac~;\n\
         #X obj 0 0 loadbang;\n#X obj 0 0 phasor~ 750;\n#X obj 0 0 tabwrite~ tt;\n{starter}#X obj 0 0 phasor~ 330;\n\
         #X obj 0 0 tabwrite~ tt;\n#N canvas 0 0 1 1 (subpatch) 0;\n#X array tt 64 float 2;\n\
         #X coords 0 1 64 -1 200 140 1 0 0;\n#X restore 0 0 graph;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 2 0 3 0;\n#X connect 4 0 6 0;\n#X connect 5 0 6 0;\n#X connect 7 0 8 0;\n#X connect 8 0 10 0;\n\
         #X connect 9 0 10 0;\n"
    )
}

#[test]
fn a_second_tabwrite_nothing_can_start_is_not_a_writer() {
    for mode in MODES {
        lower(&two_writers(true), mode).unwrap_or_else(|e| panic!("{mode:?}: {e}"));
        let e = lower(&two_writers(false), mode).expect_err("refused");
        assert!(e.text().contains("has 2 writers"), "{mode:?}: {e}");
    }
}

#[test]
fn the_dead_nodes_of_a_sub_patch_canvas_are_in_its_range() {
    // the unfired atom of a sub-patch is indexed in the sub-patch's range
    let p = parsed(
        &root("#N canvas 0 0 1 1 s 0;\n#X floatatom 0 0 5 0 0 0 - - -;\n#X obj 0 0 f;\n#X connect 0 0 1 0;\n#X restore 0 0 pd s;\n"),
        CompatMode::Libpd,
    );
    let d = dead_nodes(&p);
    assert!(
        d.contains(&NodeId::new(SUB_BASE)) && d.contains(&(NodeId::new(SUB_BASE + 1))),
        "{d:?}"
    );
}
