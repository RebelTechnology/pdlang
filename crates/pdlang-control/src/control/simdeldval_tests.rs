//! In libpd / pdlang mode the static loadbang schedule folds value computation a scheduled `del` bang reaches (a control
//! binop, a value / routing / conversion object, a `list` object, a `,` message box) at the dispatch, on the build that
//! models the lifted classes: the plan fires its dispatches in Pd's order, so the value state each object stores
//! carries from the loadbang instant through the dispatches as Pd's does. hvcc mode keeps the refusals, and the builds
//! a patch takes first (the routes before the lifted build) refuse as before. The renders against libpd:
//! `tests/patches/deldval/` (rows of `tests/cases/deldval.mk`).
use super::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const NOT_MODELLED: &str = "value computation is not modelled by the static loadbang schedule";

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    // the front end's `sig~` var in front of a message-fed binop inlet (`*~`'s right inlet)
    insert_binop_vars(&p)
}

/// The public build's plan, which must be the static schedule's own (no run-time queue, no timed path) and the
/// lifted build's; the build without the lift refuses.
fn static_plan(body: &str, mode: CompatMode) -> ControlPlan {
    let p = pt(body, mode);
    let plan = ControlPlan::build(&p)
        .unwrap_or_else(|e| panic!("{:?}: {}", mode, e))
        .expect("engaged");
    assert!(plan.queue.is_none() && plan.timed.is_none(), "{:?}", mode);
    assert_eq!(
        Some(plan.clone()),
        ControlPlan::build_mode_lift(&p, false, true).expect("lowers")
    );
    assert!(
        ControlPlan::build_mode_lift(&p, false, false).is_err(),
        "{:?}: the unlifted build refuses",
        mode
    );
    plan
}

/// The `sig~` values and print atoms of one instant's ops, in order.
fn sets(ops: &[CtlOp]) -> Vec<f32> {
    ops.iter()
        .filter_map(|o| match o {
            CtlOp::SigSet { v, .. } => Some(*v),
            _ => None,
        })
        .collect()
}

fn prints(ops: &[CtlOp]) -> Vec<Vec<MAtom>> {
    ops.iter()
        .filter_map(|o| match o {
            CtlOp::Print { atoms, .. } => Some(atoms.clone()),
            _ => None,
        })
        .collect()
}

/// hvcc mode refuses the patch with `text` naming `node`.
fn hvcc_refuses(body: &str, class: &str, node: usize, text: &str) {
    let e = ControlPlan::build(&pt(body, CompatMode::Hvcc)).expect_err("hvcc mode refuses");
    assert!(
        e.text()
            .contains(&format!("`{}` (node {}): {}", class, node, text)),
        "{}",
        e
    );
}

/// `loadbang -> del 100 -> [f 3] -> [+ 1] -> sig~`.
const DELF: &str = "#X obj 0 0 loadbang;\n#X obj 0 0 del 100;\n#X obj 0 0 f 3;\n#X obj 0 0 + 1;\n\
     #X obj 0 0 sig~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
     #X connect 3 0 4 0;\n#X connect 4 0 5 0;\n";

#[test]
fn an_f_and_a_binop_fold_at_the_del_bang() {
    for mode in PD_MODES {
        let plan = static_plan(DELF, mode);
        assert!(plan.root_ops.is_empty());
        assert_eq!(plan.dispatches.len(), 1);
        assert_eq!(
            plan.dispatches[0].ops,
            vec![CtlOp::SigSet {
                node: NodeId::new(4),
                v: 4.0
            }]
        );
    }
    hvcc_refuses(DELF, "f", 2, NOT_MODELLED);
}

#[test]
fn a_sel_a_message_and_an_mtof_fold_at_the_del_bang() {
    // del -> [f 3] -> [sel 3] -> [440( -> osc~, and the `f` -> mtof -> print
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 del 100;\n#X obj 0 0 f 3;\n#X obj 0 0 sel 3;\n#X msg 0 0 440;\n\
         #X obj 0 0 osc~ 220;\n#X obj 0 0 dac~;\n#X obj 0 0 mtof;\n#X obj 0 0 print mt;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n\
         #X connect 5 0 6 0;\n#X connect 2 0 7 0;\n#X connect 7 0 8 0;\n";
    for mode in PD_MODES {
        let plan = static_plan(body, mode);
        let ops = &plan.dispatches[0].ops;
        assert!(
            ops.contains(&CtlOp::PhasorFreq {
                node: NodeId::new(5),
                f: 440.0
            }),
            "{:?}",
            ops
        );
        // The print is the dispatch's mtof(3), as the loadbang instant folds it.
        let at_load = static_plan(&body.replace("del 100", "t b"), mode);
        assert_eq!(prints(ops), prints(&at_load.root_ops));
        assert_eq!(prints(ops).len(), 1);
    }
    hvcc_refuses(body, "f", 2, NOT_MODELLED);
}

#[test]
fn a_pack_and_an_unpack_fold_at_the_del_bang() {
    // del 50 -> [t b b] -> [f 5] / [f 7] -> [pack 0 0] -> [unpack 0 0] -> sig~ / print
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 del 50;\n#X obj 0 0 t b b;\n#X obj 0 0 f 5;\n#X obj 0 0 f 7;\n\
         #X obj 0 0 pack 0 0;\n#X obj 0 0 unpack 0 0;\n#X obj 0 0 sig~;\n#X obj 0 0 print up;\n#X obj 0 0 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 1 4 0;\n\
         #X connect 4 0 5 1;\n#X connect 3 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n\
         #X connect 6 1 8 0;\n#X connect 7 0 9 0;\n";
    for mode in PD_MODES {
        let plan = static_plan(body, mode);
        let ops = &plan.dispatches[0].ops;
        assert_eq!(sets(ops), vec![5.0]);
        assert_eq!(prints(ops), vec![vec![MAtom::F(7.0)]]);
    }
    hvcc_refuses(body, "f", 3, NOT_MODELLED);
}

/// `loadbang -> [t b b b]` into `del 10` / `del 20` / `del 30`, each into one `[f 0]` x `[+ 1]` counter -> sig~.
const DELCOUNT: &str = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b b;\n#X obj 0 0 del 10;\n#X obj 0 0 del 20;\n\
     #X obj 0 0 del 30;\n#X obj 0 0 f 0;\n#X obj 0 0 + 1;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n\
     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 3 0;\n#X connect 1 2 4 0;\n#X connect 2 0 5 0;\n\
     #X connect 3 0 5 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 5 1;\n#X connect 5 0 7 0;\n\
     #X connect 7 0 8 0;\n";

#[test]
fn a_counter_three_dels_bang_counts_in_their_time_order() {
    for mode in PD_MODES {
        let plan = static_plan(DELCOUNT, mode);
        // The dispatches in creation order: the trigger fires right to left, so `del 30` is armed first.
        let by_ms: Vec<(f32, Vec<f32>)> = plan
            .dispatches
            .iter()
            .map(|d| (d.ms, sets(&d.ops)))
            .collect();
        assert_eq!(
            by_ms,
            vec![(30.0, vec![2.0]), (20.0, vec![1.0]), (10.0, vec![0.0])],
            "{:?}",
            mode
        );
    }
    hvcc_refuses(DELCOUNT, "f", 5, NOT_MODELLED);
}

#[test]
fn a_counter_two_dels_at_one_time_bang_counts_in_their_arming_order() {
    // [t b b] into two `del 20`s into one counter: the right outlet's del is armed first and fires first (Pd's
    // `clock_set` puts a clock after those already set for its time).
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X obj 0 0 del 20;\n#X obj 0 0 del 20;\n#X obj 0 0 f 0;\n\
         #X obj 0 0 + 1;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 1 1 3 0;\n#X connect 2 0 4 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n\
         #X connect 5 0 4 1;\n#X connect 4 0 6 0;\n#X connect 6 0 7 0;\n";
    for mode in PD_MODES {
        let plan = static_plan(body, mode);
        let got: Vec<(usize, Vec<f32>)> = plan
            .dispatches
            .iter()
            .map(|d| (d.del_node.index(), sets(&d.ops)))
            .collect();
        assert_eq!(got, vec![(3, vec![0.0]), (2, vec![1.0])], "{:?}", mode);
    }
}

#[test]
fn an_earlier_del_folds_first_whatever_its_arming_order() {
    // [t b b]: the right outlet arms `del 10`, then the left `del 5`; Pd fires `del 5` first, so it counts 0.
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X obj 0 0 del 5;\n#X obj 0 0 del 10;\n#X obj 0 0 f 0;\n\
         #X obj 0 0 + 1;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 1 1 3 0;\n#X connect 2 0 4 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n\
         #X connect 5 0 4 1;\n#X connect 4 0 6 0;\n#X connect 6 0 7 0;\n";
    for mode in PD_MODES {
        let plan = static_plan(body, mode);
        let got: Vec<(f32, Vec<f32>)> = plan
            .dispatches
            .iter()
            .map(|d| (d.ms, sets(&d.ops)))
            .collect();
        assert_eq!(got, vec![(10.0, vec![1.0]), (5.0, vec![0.0])], "{:?}", mode);
    }
}

#[test]
fn a_value_the_loadbang_instant_stores_is_read_by_a_later_dispatch() {
    // [t b b]: the right outlet's [7( into the `f`'s right inlet at load; the left's `del 20` bangs the `f` later.
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 7;\n#X obj 0 0 del 20;\n#X obj 0 0 f 3;\n\
         #X obj 0 0 + 1;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 1 2 0;\n\
         #X connect 2 0 4 1;\n#X connect 1 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n\
         #X connect 5 0 6 0;\n#X connect 6 0 7 0;\n";
    for mode in PD_MODES {
        let plan = static_plan(body, mode);
        assert!(plan.root_ops.is_empty());
        assert_eq!(sets(&plan.dispatches[0].ops), vec![8.0], "{:?}", mode);
    }
}

#[test]
fn a_comma_message_and_a_message_into_a_binop_fold_at_the_del_bang() {
    // del -> [3, 5( -> sig~: both parts, in order (the last one is the value the signal reads).
    let comma = "#X obj 0 0 loadbang;\n#X obj 0 0 del 100;\n#X msg 0 0 3 \\, 5;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n";
    // del -> [5( -> [+ 1] -> sig~
    let add = "#X obj 0 0 loadbang;\n#X obj 0 0 del 100;\n#X msg 0 0 5;\n#X obj 0 0 + 1;\n#X obj 0 0 sig~;\n\
         #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
         #X connect 4 0 5 0;\n";
    for mode in PD_MODES {
        assert_eq!(
            static_plan(comma, mode).dispatches[0].ops,
            vec![
                CtlOp::SigSet {
                    node: NodeId::new(3),
                    v: 3.0
                },
                CtlOp::SigSet {
                    node: NodeId::new(3),
                    v: 5.0
                }
            ]
        );
        assert_eq!(
            static_plan(add, mode).dispatches[0].ops,
            vec![CtlOp::SigSet {
                node: NodeId::new(4),
                v: 6.0
            }]
        );
    }
    for body in [comma, add] {
        let p = pt(body, CompatMode::Hvcc);
        assert!(ControlPlan::build(&p).is_err());
        assert!(ControlPlan::build_mode_lift(&p, false, true).is_err());
    }
    let e = ControlPlan::build_mode_lift(&pt(comma, CompatMode::Hvcc), false, true).unwrap_err();
    assert!(e.text().contains(SEQ_REFUSAL), "{}", e);
}

#[test]
fn a_comma_message_into_a_line_tilde_keeps_its_refusal() {
    // A `,` message into a `line~` (not a scalar input: its parts are a jump and a ramp) stays refused in every mode.
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 del 100;\n#X msg 0 0 0 \\, 1 50;\n#X obj 0 0 line~;\n\
         #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n";
    for mode in [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang] {
        let e = ControlPlan::build_mode_lift(&pt(body, mode), false, true).unwrap_err();
        assert!(e.text().contains(SEQ_REFUSAL), "{:?}: {}", mode, e);
    }
}

#[test]
fn a_binop_a_line_tick_reaches_after_a_del_retargets_the_line() {
    // [0, 1 100( -> [line 0 20] -> sig~ and -> [* 2] -> print; `del 50` -> [0.2 30( retargets the line mid-ramp.
    let body = "#X obj 0 0 loadbang;\n#X msg 0 0 0 \\, 1 100;\n#X obj 0 0 line 0 20;\n#X obj 0 0 * 2;\n\
         #X obj 0 0 print M;\n#X obj 0 0 sig~;\n#X obj 0 0 del 50;\n#X msg 0 0 0.2 30;\n#X obj 0 0 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
         #X connect 2 0 5 0;\n#X connect 0 0 6 0;\n#X connect 6 0 7 0;\n#X connect 7 0 2 0;\n\
         #X connect 5 0 8 0;\n";
    for mode in PD_MODES {
        let plan = static_plan(body, mode);
        // Every instant prints twice its `sig~` value; the last one is the retarget's 0.2.
        let mut last = None;
        for ops in std::iter::once(&plan.root_ops).chain(plan.dispatches.iter().map(|d| &d.ops)) {
            let s = sets(ops);
            let p: Vec<Vec<MAtom>> = s.iter().map(|v| vec![MAtom::F(v * 2.0)]).collect();
            assert_eq!(prints(ops), p, "{:?}", mode);
            if let Some(v) = s.last() {
                last = Some(*v);
            }
        }
        assert_eq!(last, Some(0.2), "{:?}", mode);
    }
    hvcc_refuses(body, "line", 2, NOT_MODELLED);
}
