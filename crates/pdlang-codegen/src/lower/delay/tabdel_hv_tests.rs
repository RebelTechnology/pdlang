//! hvcc mode: `tabwrite~` / `tabread~` / `tabread4~` beside a delay line inside a signal sub-patch
//! (`DelayPlan::build_hv_mode`, docs/DESIGN-delay.md section 13). The table objects compile with no
//! `unproven-signal-order` warning, order-free or on a delay line's signal path, except a writer whose readers run
//! after it while one of them feeds a delay-line object (`hv_tabw_table`); `tabosc4~` and `expr~` keep the per-graph
//! order refusal, text unchanged. The renders against hvcc's C: the p359 rows of `tests/cases/tabsighv.mk`.

use crate::lower::*;
use inkwell::context::Context;
use pdlang_control::control::warn;
use pdlang_front::pdparse::CompatMode;

/// The front end the driver uses (`load_patch_file_mode`) in hvcc mode.
fn loaded(text: &str) -> Patch {
    let (mut p, _) =
        pdlang_front::pdtree::load_patch_file_mode("t.pd", text, CompatMode::Hvcc).expect("loads");
    p.compat = CompatMode::Hvcc;
    p
}

/// The hvcc-mode build of `text`: `Ok` or its refusal, and the names of the warnings it emitted.
fn build(text: &str) -> (Result<(), String>, Vec<&'static str>) {
    let (r, ws) = warn::collect(|| {
        let ctx = Context::create();
        build_ctx_module_from_graph_seeded(&ctx, "t", &loaded(text), None)
            .map(|m| m.verify().expect("verifies"))
    });
    (r, ws.into_iter().map(|w| w.name).collect())
}

/// `text` builds in hvcc mode with no `unproven-signal-order` warning.
fn builds_proven(text: &str) {
    let (r, ws) = build(text);
    if let Err(e) = r {
        panic!("{}", e);
    }
    assert!(!ws.contains(&warn::UNPROVEN_SIGNAL_ORDER), "{:?}", ws);
}

/// A root writer / reader pair sharing no signal path with the sub-patch delay line.
const FREE: &str = include_str!("../../../../../tests/patches/tabsighv/p359b_free.pd");
/// The writer inside the sub-patch that holds the delay line, the reader in another sub-patch.
const SUB_WRITER: &str = include_str!("../../../../../tests/patches/tabsighv/p359c_subw.pd");
/// The writer's input reads the delay line; its reader feeds the output.
const DELAY_INTO_WRITER: &str = include_str!("../../../../../tests/patches/tabsighv/p359e_dlin.pd");
/// The reader runs before its writer and feeds a `delwrite~`; the writer records another line's `delread~`.
const LATE_WRITER: &str = include_str!("../../../../../tests/patches/tabsighv/p359g_late.pd");

#[test]
fn a_reader_before_its_writer_into_a_delay_line_builds() {
    builds_proven(LATE_WRITER);
}

#[test]
fn an_order_free_table_pair_builds() {
    builds_proven(FREE);
}

#[test]
fn a_writer_in_the_delay_lines_sub_patch_builds() {
    builds_proven(SUB_WRITER);
}

#[test]
fn a_writer_recording_a_delay_read_builds() {
    builds_proven(DELAY_INTO_WRITER);
}

/// ChiptuneGroovebox's shape: a root writer whose `tabread~` (in `[pd voice]`, node 1048577) runs after it and feeds the
/// `delwrite~` of `[pd echo]` (node 2097153).
const CHIP: &str = "#N canvas 0 0 900 700 10;\n#X obj 20 20 loadbang;\n#X obj 20 50 metro 3;\n#X obj 20 80 osc~ 333;\n\
                    #X obj 20 110 tabwrite~ t;\n#X obj 20 140 phasor~ 50;\n#X obj 20 170 *~ 120;\n\
                    #N canvas 0 22 450 300 voice 0;\n#X obj 20 20 inlet~;\n#X obj 20 50 tabread~ t;\n\
                    #X obj 20 80 outlet~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X restore 20 200 pd voice;\n\
                    #N canvas 0 22 450 300 echo 0;\n#X obj 20 20 inlet~;\n#X obj 20 50 delwrite~ dl 50;\n\
                    #X obj 20 80 delread~ dl 20;\n#X obj 20 110 outlet~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n\
                    #X restore 20 230 pd echo;\n#X obj 20 260 dac~;\n#X obj 20 290 table t 100;\n#X connect 0 0 1 0;\n\
                    #X connect 1 0 3 0;\n#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n\
                    #X connect 6 0 7 0;\n#X connect 6 0 8 0;\n#X connect 7 0 8 1;\n";

/// A reader that runs after its writer and feeds a delay-line object is read in the delay-line block, before the
/// writer's store: refused, naming the reader and that object.
#[test]
fn a_late_reader_into_a_delay_line_is_refused() {
    let e = build(CHIP).0.expect_err("refused");
    assert_eq!(
        e,
        format!(
            "`tabwrite~` (node 3): {}: table `t`: its readers run after the writer, and its reader (node 1048577) \
             feeds the delay-line object `delwrite~` (node 2097153): pdlang evaluates that object's input before the \
             writer stores the sample",
            super::super::eval::tabsig::HV_TABW_REFUSAL
        )
    );
}

/// A sub-patch delay line fed by a `phasor~` (node 1), and `extra` (one box, node 2) beside it.
fn sub_line_beside(extra: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 10;\n#X obj 10 10 phasor~ 50;\n#N canvas 0 0 450 300 line 0;\n#X obj 10 10 inlet~;\n\
         #X obj 10 40 delwrite~ l 100;\n#X obj 10 70 delread~ l 15;\n#X obj 10 100 outlet~;\n#X connect 0 0 1 0;\n\
         #X connect 2 0 3 0;\n#X restore 10 40 pd line;\n{extra}\n#X obj 10 130 dac~;\n#X obj 10 160 table tb 64;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n"
    )
}

/// `tabosc4~` and `expr~` beside a sub-patch delay line keep the per-graph order refusal, text unchanged.
#[test]
fn tabosc4_and_expr_keep_the_order_refusal() {
    for (extra, class) in [
        ("#X obj 10 70 tabosc4~ tb;", "tabosc4~"),
        ("#X obj 10 70 expr~ \\$v1 * 2;", "expr~"),
    ] {
        let e = build(&sub_line_beside(extra)).0.expect_err("refused");
        assert!(
            e.contains(&format!(
                "{} (node 2): a patch with a delay line inside a signal sub-patch AND a signal send / receive / \
                 throw / catch / table object is not lowered: their relative order in hvcc's per-graph schedule is \
                 not modelled",
                class
            )),
            "{}",
            e
        );
    }
}

/// A `tabread~` / `tabread4~` on the delay line's path over a table nothing writes builds unwarned.
#[test]
fn a_reader_on_the_delay_path_builds() {
    for class in ["tabread~", "tabread4~"] {
        builds_proven(&sub_line_beside(&format!("#X obj 10 70 {} tb;", class)));
    }
}
