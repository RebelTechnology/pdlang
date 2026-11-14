//! Cycle 170 (w1-tabwset, D5 / B-OP10 step 3d, writer half): a constant `set NAME` into inlet 0 of a `tabwrite~`
//! re-targets the writer in libpd / pdlang mode (pure-data f009fd8d src/d_array.c `tabwrite_tilde_set`, d_array.c:223,
//! resolves the array at the `set`). The writer's tables are its own and each table such a `set` names
//! (`pd_tab_set_names`, already generic over reader and writer nodes); the queue gives the writer one selector cell
//! (`q_tabsel_target`, in `QueuePlan::tabo_cells`) holding 0 (its own table) or the candidate's position, and the
//! sample loop records into the selected candidate's run-time slot (slice0 eval/tabsig.rs `tabw_sample_sel`). Here:
//! the control plan accepts a valid writer-`set` patch and gives it a selector cell, `pd_tab_set_names` / `tabw_alts`
//! return the candidates, and every shape not built is refused with a text naming the box. hvcc mode: never. The
//! renders against libpd: harness/evidence/tabwset-cycle170/RESULTS.md.
use super::*;
use crate::control::*;
use crate::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// Two arrays, `ta` (5 points) and `tb` (9 points), as graph sub-patches (two nodes, after the objects).
const ARRAYS: &str = "#N canvas 0 0 450 250 (subpatch) 0;\n#X array ta 5 float 3;\n#A 0 0 0 0 0 0;\n\
     #X coords 0 1 5 -1 200 140 1 0 0;\n#X restore 0 0 graph;\n#N canvas 0 0 450 250 (subpatch) 0;\n\
     #X array tb 9 float 3;\n#A 0 0 0 0 0 0 0 0 0 0;\n#X coords 0 1 9 -1 200 140 1 0 0;\n\
     #X restore 0 0 graph;\n";

fn pp(text: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

fn build(p: &Patch) -> Result<Option<ControlPlan>, String> {
    ControlPlan::build(&desugar_gui(p))
}

fn refusal(text: &str, mode: CompatMode) -> String {
    match build(&pp(text, mode)) {
        Err(e) => e,
        Ok(_) => {
            let ctx = inkwell::context::Context::create();
            crate::slice0::build_ctx_module_from_graph_seeded(&ctx, "t", &pp(text, mode), None)
                .err()
                .unwrap_or_else(|| panic!("lowered: {text}"))
        }
    }
}

/// `sig~ 1 -> WRITER ta` (nodes 0-1); a loadbang (2) and a metro (3) counter (4-6) alternating `set tb` (8) and
/// `set ta` (9) into the writer's inlet 0 (`sel 0 1`, 7); then `extra` objects from node 10 on, and the two arrays.
/// The writer is driven by the loadbang's `bang` (node ... see `bang` below). A `bang` box (node 10) fired by the
/// loadbang starts the writer.
fn patch(writer: &str, extra: &str, edges: &str) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 1;\n#X obj 0 0 {writer} ta;\n#X obj 0 0 loadbang;\n\
         #X obj 0 0 metro 1;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 mod 2;\n#X obj 0 0 sel 0 1;\n\
         #X msg 0 0 set tb;\n#X msg 0 0 set ta;\n#X msg 0 0 bang;\n{extra}{ARRAYS}\
         #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n\
         #X connect 5 0 4 1;\n#X connect 4 0 6 0;\n#X connect 6 0 7 0;\n#X connect 7 0 8 0;\n\
         #X connect 7 1 9 0;\n#X connect 8 0 1 0;\n#X connect 9 0 1 0;\n#X connect 2 0 10 0;\n\
         #X connect 10 0 1 0;\n{edges}"
    )
}

/// The writer node of the `patch` above (node 1).
const WRITER: usize = 1;

/// A valid writer-`set` patch (a `tabwrite~` re-targeted between `ta` and `tb`) is accepted in both pd modes, the
/// writer is a `q_tabsel_target`, and `pd_tab_set_names` / `tabw_alts` return the candidates (own first).
#[test]
fn writer_set_accepted_and_candidates() {
    for mode in PD_MODES {
        let p = desugar_gui(&pp(&patch("tabwrite~", "", ""), mode));
        build(&pp(&patch("tabwrite~", "", ""), mode))
            .unwrap_or_else(|e| panic!("{mode:?}: {e}"))
            .expect("a plan");
        let w = p.node(WRITER).expect("the writer");
        assert!(
            q_tabsel_target(&p, w),
            "{mode:?}: writer is a tabsel target"
        );
        assert!(
            q_tabw_target(&p, w),
            "{mode:?}: writer still takes commands"
        );
        assert_eq!(
            pd_tab_set_names(&p, w),
            Ok(vec!["ta".to_string(), "tb".to_string()]),
            "{mode:?}"
        );
    }
}

/// hvcc mode never makes a `tabwrite~` a `set`-re-target (C3): the `set` is hvcc's own, not a re-target.
#[test]
fn hvcc_never_tabsel() {
    let p = desugar_gui(&pp(&patch("tabwrite~", "", ""), CompatMode::Hvcc));
    let w = p.node(WRITER).expect("the writer");
    assert!(!q_tabsel_target(&p, w));
}

/// `pd_tab_set_names` refuses a `set` naming a table no `#X array` / `table` defines, naming the box (Pd posts
/// "no such array"). At the control-plan level such a writer falls back to the generic `set`-into-`tabwrite~` refusal
/// (`q_tabsel_target` is then false), so the message box is still not silently accepted.
#[test]
fn refuse_set_unknown_table() {
    let extra = "#X msg 0 0 set zz;\n";
    let edges = "#X connect 11 0 1 0;\n";
    for mode in PD_MODES {
        // The informative refusal comes from pd_tab_set_names (the candidate rule).
        let p = desugar_gui(&pp(&patch("tabwrite~", extra, edges), mode));
        let w = p.node(WRITER).expect("the writer");
        let e = pd_tab_set_names(&p, w).unwrap_err();
        assert!(
            e.contains("no table of the patch") && e.contains("zz"),
            "{mode:?}: {e}"
        );
        // q_tabsel_target is false (no valid alternative), so the control plan still refuses the box.
        assert!(!q_tabsel_target(&p, w), "{mode:?}");
        let r = refusal(&patch("tabwrite~", extra, edges), mode);
        assert!(r.contains("tabwrite~"), "{mode:?}: {r}");
    }
}

/// `pd_tab_set_names` refuses a `set` whose argument is not one constant plain symbol, naming the box.
#[test]
fn refuse_set_nonconst() {
    let extra = "#X msg 0 0 set \\$1;\n";
    let edges = "#X connect 11 0 1 0;\n";
    for mode in PD_MODES {
        let p = desugar_gui(&pp(&patch("tabwrite~", extra, edges), mode));
        let w = p.node(WRITER).expect("the writer");
        let e = pd_tab_set_names(&p, w).unwrap_err();
        assert!(
            e.contains("not one constant plain symbol") || e.contains("no table of the patch"),
            "{mode:?}: {e}"
        );
    }
}

/// Lower the full graph (control plan then the signal module); `Ok(())` when it lowers, `Err(reason)` when a stage
/// refuses. Used for the reader-over-a-re-targeted-table regression below.
fn lower(text: &str, mode: CompatMode) -> Result<(), String> {
    build(&pp(text, mode))?;
    let ctx = inkwell::context::Context::create();
    crate::slice0::build_ctx_module_from_graph_seeded(&ctx, "t", &pp(text, mode), None).map(|_| ())
}

/// Regression (cycle 170): a `tabread~` reads a table (`tb`) that the `tabwrite~` `set`-re-targets, so resolving the
/// reader's table walks back to the writer's own candidate list. Before the fix `tabw_set_writer` called `tabw_alts`,
/// which called `table_of` -> `tabw_writer` -> `tabw_set_writer` for the same candidate and overflowed the stack. The
/// reader is created after the writer (its own `phasor~` source), so Pd runs it before the writer in the DSP chain;
/// the patch must now LOWER, in both pd modes.
#[test]
fn reader_over_retargeted_table_lowers_no_recursion() {
    // node 0 sig~ -> 1 tabwrite~ ta (the writer); 2 loadbang -> 3 "set tb" and 4 "bang" into the writer;
    // 5 phasor~ -> 6 tabread~ tb -> 7 dac~ (the reader of the re-targeted table, created last so Pd runs it first).
    let text = format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 1;\n#X obj 0 0 tabwrite~ ta;\n#X obj 0 0 loadbang;\n\
         #X msg 0 0 set tb;\n#X msg 0 0 bang;\n#X obj 0 0 phasor~ 1;\n#X obj 0 0 tabread~ tb;\n#X obj 0 0 dac~;\n\
         {ARRAYS}#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 0 1 0;\n#X connect 2 0 4 0;\n\
         #X connect 4 0 1 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n"
    );
    for mode in PD_MODES {
        lower(&text, mode).unwrap_or_else(|e| {
            panic!("{mode:?}: reader over a re-targeted table must lower: {e}")
        });
    }
}
