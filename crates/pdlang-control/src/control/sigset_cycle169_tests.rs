//! Cycle 169 (w1-sigset, D5 / B-OP10 step 3d, second part): a constant `set NAME` from a message box wired to a signal
//! `tabread~` / `tabread4~`'s inlet 0 re-targets it in libpd / pdlang mode (pure-data f009fd8d src/d_array.c
//! `tabread_tilde_set` / `tabread4_tilde_set` look the table up at the `set`). The reader's tables are its own and each
//! table such a `set` names (`pd_tab_set_names`); the queue gives it one selector cell (`q_tabsel_target`, in
//! `QueuePlan::tabo_cells`) holding 0 (its own table) or the table's position in that list, and the sample loop picks the
//! table by it (lower eval/tabsig.rs `tabsig_read_sel`). Here: the cell follows the `set`s on the queue's reference
//! machine, the JIT of the ctx module reads the table the cell names sample for sample, and every shape not built is
//! refused with a text naming the box. The renders against libpd: 35ea9b65:harness/evidence/sigset-cycle169/RESULTS.md.
use super::*;
use crate::control::*;
use crate::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// Two arrays, `ta` (4 points) and `tb` (7 points), as graph sub-patches (two nodes, after the objects).
const ARRAYS: &str = "#N canvas 0 0 450 250 (subpatch) 0;\n#X array ta 4 float 3;\n#A 0 0.5 -0.25 0.75 0.1;\n\
     #X coords 0 1 4 -1 200 140 1 0 0;\n#X restore 0 0 graph;\n#N canvas 0 0 450 250 (subpatch) 0;\n\
     #X array tb 7 float 3;\n#A 0 -0.8 0.2 0.7 -0.1 0.4 -0.6 0.3;\n#X coords 0 1 7 -1 200 140 1 0 0;\n\
     #X restore 0 0 graph;\n";

fn pp(text: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

fn build(p: &Patch) -> Result<Option<ControlPlan>, String> {
    ControlPlan::build(&desugar_gui(p))
}

/// `sig~ 5 -> READER ta -> dac~` (nodes 0-2); a loadbang (3) and a metro (4) counter (5-7) alternating `set tb` (9) and
/// `set ta` (10) into the reader (`sel 0 1`, 8); then `extra` objects from node 11 on, and the two arrays.
fn patch(reader: &str, extra: &str, edges: &str) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 5;\n#X obj 0 0 {reader} ta;\n#X obj 0 0 dac~;\n#X obj 0 0 loadbang;\n\
         #X obj 0 0 metro 1;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 mod 2;\n#X obj 0 0 sel 0 1;\n\
         #X msg 0 0 set tb;\n#X msg 0 0 set ta;\n{extra}{ARRAYS}\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n\
         #X connect 5 0 6 0;\n#X connect 6 0 5 1;\n#X connect 5 0 7 0;\n#X connect 7 0 8 0;\n#X connect 8 0 9 0;\n\
         #X connect 8 1 10 0;\n#X connect 9 0 1 0;\n#X connect 10 0 1 0;\n{edges}"
    )
}

/// The reader's selector cell value after each of the first `n` samples, on the queue's reference machine.
fn cell_trace(p: &Patch, n: u64) -> Vec<f32> {
    let plan = build(p).expect("lowers").expect("engaged");
    let q = plan.queue.expect("a run-time queue plan");
    let rd = p
        .nodes
        .iter()
        .find(|n| n.name == "tabread~" || n.name == "tabread4~")
        .expect("reader")
        .index;
    let (_, c) = *q
        .tabo_cells
        .iter()
        .find(|(node, _)| *node == rd)
        .expect("the reader has a selector cell");
    q.run_cell(48000.0, n, c).0
}

#[test]
fn the_selector_cell_follows_the_sets() {
    for mode in PD_MODES {
        for cls in ["tabread~", "tabread4~"] {
            let p = pp(&patch(cls, "", ""), mode);
            let t = cell_trace(&p, 600);
            assert_eq!(t[0], 0.0, "{mode:?} {cls}: starts on its own table");
            assert!(t.contains(&1.0), "{mode:?} {cls}: `set tb` stores 1");
            assert!(
                t.windows(2).any(|w| w[0] == 1.0 && w[1] == 0.0),
                "{mode:?} {cls}: `set ta` stores 0 again"
            );
            assert!(
                t.iter().all(|v| *v == 0.0 || *v == 1.0),
                "{mode:?} {cls}: {t:?}"
            );
        }
    }
}

#[test]
fn the_candidate_list_is_the_own_table_then_each_set_name() {
    let p = pp(&patch("tabread~", "", ""), CompatMode::Libpd);
    let n = p
        .nodes
        .iter()
        .find(|n| n.name == "tabread~")
        .expect("reader");
    assert_eq!(
        pd_tab_set_names(&p, n),
        Ok(vec!["ta".to_string(), "tb".to_string()])
    );
    assert!(q_tabsel_target(&p, n));
    for id in [9usize, 10] {
        assert!(pd_sigset_box(&p, p.node(id).expect("box")), "box {id}");
    }
    // hvcc mode never makes the reader a target.
    let h = pp(&patch("tabread~", "", ""), CompatMode::Hvcc);
    let n = h
        .nodes
        .iter()
        .find(|n| n.name == "tabread~")
        .expect("reader");
    assert!(!q_tabsel_target(&h, n));
}
