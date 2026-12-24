//! A control `tabread` of a table one `tabsend~` writes (libpd / pdlang mode; prims.rs `pd_sendtab_init`): the table is
//! queue cells, holding Pd's load-time points, with the sender's entry beside the table's in the plan's `mtabs` (the
//! lowering stores the sender's samples there, tested through the suite's `tests/cases/tabsendread.mk` rows, which the
//! reference machine does not model). Every other writer or reader shape keeps a refusal naming it; hvcc mode and the
//! static (loadbang-only) route are unchanged.
use super::super::*;
use crate::pdparse::CompatMode;
use pdlang_front::diag::Diag;
use pdlang_front::ids::NodeId;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

/// `osc~ 100` (node 0) into `tabsend~ ts` (node 1), a `metro` reader `loadbang` (2) -> `metro 10` (3) -> `[5(` (4) ->
/// `tabread ts` (5) -> `print rd` (6), then `extra` boxes from node 7, the 8-point table `ts` last, and `edges`.
fn patch(extra: &str, edges: &str) -> String {
    format!(
        "#X obj 0 0 osc~ 100;\n#X obj 0 0 tabsend~ ts;\n#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X msg 0 0 5;\n\
         #X obj 0 0 tabread ts;\n#X obj 0 0 print rd;\n{extra}#N canvas 0 0 1 1 (subpatch) 0;\n\
         #X array ts 8 float 0;\n#A 0 1 2 3 4 5 6 7 8;\n#X restore 0 0 graph;\n#X connect 0 0 1 0;\n\
         #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n{edges}"
    )
}

fn queue(p: &Patch) -> Result<QueuePlan, Diag> {
    build_queue(&desugar_gui(p))
}

/// The table is queue cells holding its load-time points, and the sender's entry (`pd_mtab_send_key`) names the same
/// first cell; `pd_sendtab_sender` names the sender.
#[test]
fn the_table_is_queue_cells_the_sender_stores_into() {
    for m in PD_MODES {
        let p = pt(&patch("", ""), m);
        assert_eq!(pd_sendtab_sender(&p, "ts"), Some(NodeId::new(1)), "{m:?}");
        let init = pd_sendtab_init(&p).unwrap_or_else(|e| panic!("{m:?}: {e}"));
        assert_eq!(
            init.get("ts").map(|v| v.as_slice()),
            Some(&[1., 2., 3., 4., 5., 6., 7., 8.][..])
        );
        let q = queue(&p).unwrap_or_else(|e| panic!("{m:?}: {e}"));
        let (_, base, len) = q
            .mtabs
            .iter()
            .find(|(t, _, _)| t == "ts")
            .expect("the table's cells");
        assert_eq!(*len, 8, "{m:?}");
        let key = pd_mtab_send_key(NodeId::new(1));
        assert!(
            q.mtabs
                .iter()
                .any(|(k, b, n)| *k == key && b == base && *n == 0),
            "{m:?}: {:?}",
            q.mtabs
        );
        let b = *base as usize;
        assert_eq!(
            &q.cells[b..b + 8],
            &[1., 2., 3., 4., 5., 6., 7., 8.],
            "{m:?}"
        );
    }
}

/// A `tabread` inside a sub-patch and a `$0` table name are the same shape (a `$0` resolves at load).
#[test]
fn a_reader_in_a_sub_patch_is_the_same_shape() {
    let text = "#X obj 0 0 osc~ 100;\n#X obj 0 0 tabsend~ \\$0-ts;\n#N canvas 0 0 400 300 rd 0;\n\
                #X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X msg 0 0 2;\n#X obj 0 0 tabread \\$0-ts;\n\
                #X obj 0 0 print rd;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                #X connect 3 0 4 0;\n#X restore 0 0 pd rd;\n#X obj 0 0 table \\$0-ts 16;\n#X connect 0 0 1 0;\n";
    for m in PD_MODES {
        let p = pt(text, m);
        let q = queue(&p).unwrap_or_else(|e| panic!("{m:?}: {e}"));
        assert!(
            q.mtabs
                .iter()
                .any(|(t, _, n)| t.ends_with("-ts") && *n == 16),
            "{m:?}: {:?}",
            q.mtabs
        );
    }
}

/// hvcc mode, a table no control `tabread` reads and a table two `tabsend~` boxes write have no sender's cells.
#[test]
fn no_sender_outside_the_shape() {
    let p = pt(&patch("", ""), CompatMode::Hvcc);
    assert_eq!(pd_sendtab_sender(&p, "ts"), None);
    assert!(pd_sendtab_init(&p).unwrap().is_empty());
    let none = "#X obj 0 0 osc~ 100;\n#X obj 0 0 tabsend~ ts;\n#X obj 0 0 table ts 8;\n#X connect 0 0 1 0;\n";
    let two = patch("#X obj 0 0 tabsend~ ts;\n", "#X connect 0 0 7 0;\n");
    for m in PD_MODES {
        assert_eq!(pd_sendtab_sender(&pt(none, m), "ts"), None, "{m:?}");
        assert!(pd_sendtab_init(&pt(none, m)).unwrap().is_empty(), "{m:?}");
        assert_eq!(pd_sendtab_sender(&pt(&two, m), "ts"), None, "{m:?}");
    }
}

/// Each shape that stays refused, with the text that names it (both pd modes, on the run-time queue).
#[test]
fn the_other_shapes_keep_a_refusal_naming_them() {
    let cases: [(&str, String, &str); 7] = [
        (
            "two tabsend~",
            patch("#X obj 0 0 tabsend~ ts;\n", "#X connect 0 0 7 0;\n"),
            "`tabread` over table `ts`, which `tabsend~` (node 1) and `tabsend~` (node 7) both write (a table two \
             `tabsend~` objects write is not built)",
        ),
        (
            // The `;` message is a message box into an `s ts` (node 9) by the time the queue is built.
            "a message to the table",
            patch("#X msg 0 0 \\; ts const 0;\n", "#X connect 2 0 7 0;\n"),
            "`tabread` over table `ts`, which `tabsend~` (node 1) writes at run time and `s` (node 9) may write too \
             (a table a `tabsend~` writes beside another writer is not built)",
        ),
        (
            "a send to the table",
            patch(
                "#X msg 0 0 const 0;\n#X obj 0 0 s ts;\n",
                "#X connect 2 0 7 0;\n#X connect 7 0 8 0;\n",
            ),
            "which `tabsend~` (node 1) writes at run time and `s` (node 8) may write too",
        ),
        (
            "a tabwrite~",
            patch("#X obj 0 0 tabwrite~ ts;\n", "#X connect 0 0 7 0;\n"),
            "which `tabsend~` (node 1) writes at run time and `tabwrite~` (node 7) may write too",
        ),
        (
            // A control writer: the control-written table's check names the `tabsend~` first.
            "a control tabwrite",
            patch(
                "#X msg 0 0 0.5;\n#X obj 0 0 tabwrite ts;\n",
                "#X connect 2 0 7 0;\n#X connect 7 0 8 0;\n",
            ),
            "`tabwrite` over table `ts`: `tabsend~` (node 1) may write it (a second writer",
        ),
        (
            "a tabread4",
            patch("#X obj 0 0 tabread4 ts;\n", "#X connect 4 0 7 0;\n"),
            "`tabread4` over table `ts`, which `tabsend~` (node 1) writes at run time (over such a table only a \
             control `tabread` is built)",
        ),
        (
            "an array get",
            patch("#X obj 0 0 array get ts;\n", "#X connect 3 0 7 0;\n"),
            "`array get` over table `ts`: `tabsend~` (node 1) may write it",
        ),
    ];
    for (what, text, want) in cases {
        for m in PD_MODES {
            match queue(&pt(&text, m)) {
                Err(e) => assert!(e.text().contains(want), "{what}, {m:?}: {e}"),
                Ok(_) => panic!("{what}, {m:?}: expected a refusal"),
            }
        }
    }
}

/// A loadbang-only reader is not built on the static schedule (its `pd_table_contents` keeps refusing a table a
/// `tabsend~` writes): the control plan is the run-time queue's, whose load-time messages read the cells before the
/// first DSP tick, as Pd's `loadbang` reads the points as loaded.
#[test]
fn a_loadbang_reader_is_built_on_the_queue_not_the_static_schedule() {
    let text = "#X obj 0 0 osc~ 100;\n#X obj 0 0 tabsend~ ts;\n#X obj 0 0 loadbang;\n#X msg 0 0 5;\n\
                #X obj 0 0 tabread ts;\n#X obj 0 0 print rd;\n#X obj 0 0 table ts 8;\n#X connect 0 0 1 0;\n\
                #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n";
    for m in PD_MODES {
        let p = pt(text, m);
        let reader = p.node(NodeId::new(4)).expect("the reader");
        let e = pd_table_contents(&p, reader, "ts").expect_err("the static schedule's read");
        assert!(
            e.text().contains("`tabsend~` (node 1) may write it"),
            "{m:?}: {e}"
        );
        let plan = ControlPlan::build(&desugar_gui(&p))
            .unwrap_or_else(|e| panic!("{m:?}: {e}"))
            .expect("a control plan");
        let q = plan.queue.expect("the run-time queue's plan");
        assert!(
            q.mtabs.iter().any(|(t, _, n)| t == "ts" && *n == 8),
            "{m:?}"
        );
    }
}
