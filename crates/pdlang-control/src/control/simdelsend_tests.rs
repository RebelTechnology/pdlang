//! In libpd / pdlang mode the static loadbang schedule delivers a control send (`[s NAME]`, and a message box's `;`
//! part to a literal name) that a scheduled dispatch reaches (a `del` bang, a control `line`'s grain tick) to the
//! receives of that name at the dispatch, in the order the loadbang instant uses (Pd's bindlist: the receive created
//! last first), on the build that models the lifted classes. hvcc mode keeps the refusal; a send to a table's name at
//! a dispatch and a message into a `block~` stay refused; a receive the host may also feed takes the run-time queue
//! first, as before. The renders against libpd: `tests/patches/delsend/` (rows of `tests/cases/delsend.mk`).
use crate::control::*;
use crate::pdparse::CompatMode;
use pdlang_front::diag::Diag;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const SEND_DEL: &str = "a control send reached from a scheduled del bang is not supported";

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    // The pd modes' `;` parts as the driver's front end rewrites them (`desugar_gui`): a message box and a send each.
    insert_binop_vars(&lower_pd_sends(&p))
}

/// `ControlPlan::build` as the driver runs it without `--host-receive-all`: no plain receive is a host entry.
fn build(body: &str, mode: CompatMode) -> Result<Option<ControlPlan>, Diag> {
    let p = pt(body, mode);
    with_host_receives(Some(Vec::new()), || ControlPlan::build(&p))
}

/// The public build's plan, which must be the static schedule's own (no run-time queue, no timed path) and the
/// lifted build's; the build without the lift refuses.
fn static_plan(body: &str, mode: CompatMode) -> ControlPlan {
    let p = pt(body, mode);
    with_host_receives(Some(Vec::new()), || {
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
    })
}

fn sets(ops: &[CtlOp]) -> Vec<f32> {
    ops.iter()
        .filter_map(|o| match o {
            CtlOp::SigSet { v, .. } => Some(*v),
            _ => None,
        })
        .collect()
}

/// Each print of `ops` as (label, atoms), in order.
fn prints(ops: &[CtlOp]) -> Vec<(String, Vec<MAtom>)> {
    ops.iter()
        .filter_map(|o| match o {
            CtlOp::Print { label, atoms } => Some((label.clone(), atoms.clone())),
            _ => None,
        })
        .collect()
}

fn pr(label: &str, v: f32) -> (String, Vec<MAtom>) {
    (label.to_string(), vec![MAtom::F(v)])
}

/// The ops of the dispatch scheduled `ms` after its parent.
fn at(plan: &ControlPlan, ms: f32) -> &[CtlOp] {
    &plan
        .dispatches
        .iter()
        .find(|d| d.ms == ms)
        .unwrap_or_else(|| panic!("no dispatch of {} ms", ms))
        .ops
}

/// `loadbang -> del 100 -> [5( -> [s pdabus]`; `[r pdabus] -> [+ 1]` -> sig~ and print.
const DELS: &str = "#X obj 0 0 loadbang;\n#X obj 0 0 del 100;\n#X msg 0 0 5;\n#X obj 0 0 s pdabus;\n\
     #X obj 0 0 r pdabus;\n#X obj 0 0 + 1;\n#X obj 0 0 sig~;\n#X obj 0 0 print A;\n#X obj 0 0 dac~;\n\
     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n\
     #X connect 5 0 7 0;\n#X connect 6 0 8 0;\n";

#[test]
fn a_send_a_del_bang_reaches_delivers_at_the_dispatch() {
    for mode in PD_MODES {
        let plan = static_plan(DELS, mode);
        assert!(plan.root_ops.is_empty(), "{:?}", plan.root_ops);
        assert_eq!(plan.dispatches.len(), 1);
        let ops = at(&plan, 100.0);
        assert_eq!(sets(ops), vec![6.0]);
        assert_eq!(prints(ops), vec![pr("A", 6.0)]);
    }
    let e = build(DELS, CompatMode::Hvcc).expect_err("hvcc mode refuses");
    assert!(
        e.text().contains(&format!("`s` (node 3): {}", SEND_DEL)),
        "{}",
        e
    );
}

/// `loadbang -> del 100 -> [; pdcbus 5(`; `[r pdcbus] -> [+ 1]` -> sig~ and print.
const SEMI: &str = "#X obj 0 0 loadbang;\n#X obj 0 0 del 100;\n#X msg 0 0 \\; pdcbus 5;\n#X obj 0 0 r pdcbus;\n\
     #X obj 0 0 + 1;\n#X obj 0 0 sig~;\n#X obj 0 0 print C;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n\
     #X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 4 0 6 0;\n#X connect 5 0 7 0;\n";

#[test]
fn a_semicolon_part_a_del_bang_reaches_delivers_at_the_dispatch() {
    for mode in PD_MODES {
        let plan = static_plan(SEMI, mode);
        assert!(plan.root_ops.is_empty(), "{:?}", plan.root_ops);
        let ops = at(&plan, 100.0);
        assert_eq!(sets(ops), vec![6.0]);
        assert_eq!(prints(ops), vec![pr("C", 6.0)]);
    }
}

/// Two dels (100 / 300 ms) bang `[f 3]` -> `[+ 1]` (fed back) -> `[s pddbus]`; `[r pddbus]` -> sig~, `[r pddbus]` ->
/// print.
const FSEND: &str = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X obj 0 0 del 100;\n#X obj 0 0 del 300;\n\
     #X obj 0 0 f 3;\n#X obj 0 0 + 1;\n#X obj 0 0 s pddbus;\n#X obj 0 0 r pddbus;\n#X obj 0 0 sig~;\n\
     #X obj 0 0 r pddbus;\n#X obj 0 0 print D;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
     #X connect 1 1 3 0;\n#X connect 2 0 4 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 4 1;\n\
     #X connect 5 0 6 0;\n#X connect 7 0 8 0;\n#X connect 9 0 10 0;\n#X connect 8 0 11 0;\n";

#[test]
fn a_counter_sent_from_two_dels_counts_in_their_time_order() {
    for mode in PD_MODES {
        let plan = static_plan(FSEND, mode);
        assert_eq!(plan.dispatches.len(), 2);
        assert_eq!(sets(at(&plan, 100.0)), vec![4.0]);
        assert_eq!(prints(at(&plan, 100.0)), vec![pr("D", 4.0)]);
        assert_eq!(sets(at(&plan, 300.0)), vec![5.0]);
        assert_eq!(prints(at(&plan, 300.0)), vec![pr("D", 5.0)]);
    }
}

/// `loadbang -> del 150 -> [7( -> [s pdobus]`; three `[r pdobus]`, each into its own print, the last also -> sig~.
const ORDER: &str = "#X obj 0 0 loadbang;\n#X obj 0 0 del 150;\n#X msg 0 0 7;\n#X obj 0 0 s pdobus;\n\
     #X obj 0 0 r pdobus;\n#X obj 0 0 print O1;\n#X obj 0 0 r pdobus;\n#X obj 0 0 print O2;\n\
     #X obj 0 0 r pdobus;\n#X obj 0 0 print O3;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n\
     #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n#X connect 6 0 7 0;\n#X connect 8 0 9 0;\n\
     #X connect 8 0 10 0;\n#X connect 10 0 11 0;\n";

#[test]
fn the_receives_of_one_name_take_a_dispatch_send_in_pds_binding_order() {
    for mode in PD_MODES {
        let plan = static_plan(ORDER, mode);
        let ops = at(&plan, 150.0);
        // Pd's `pd_bind` puts each new receive first in the name's bindlist: the receive created last is called first.
        assert_eq!(
            prints(ops),
            vec![pr("O3", 7.0), pr("O2", 7.0), pr("O1", 7.0)]
        );
        assert_eq!(sets(ops), vec![7.0]);
        // The same order as the loadbang instant's.
        let at_load = build(&ORDER.replace("del 150", "t b"), mode)
            .expect("builds")
            .expect("engaged");
        assert_eq!(prints(&at_load.root_ops), prints(ops));
    }
}

/// `[line 200 20]` from `[400 100(` at load into `[s pdlbus]`; `[r pdlbus]` -> sig~ and print.
const LINE: &str = "#X obj 0 0 loadbang;\n#X msg 0 0 400 100;\n#X obj 0 0 line 200 20;\n#X obj 0 0 s pdlbus;\n\
     #X obj 0 0 r pdlbus;\n#X obj 0 0 print L;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n\
     #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n#X connect 4 0 6 0;\n#X connect 6 0 7 0;\n";

#[test]
fn a_send_a_line_grain_tick_reaches_delivers_at_the_tick() {
    for mode in PD_MODES {
        let p = pt(LINE, mode);
        let plan = with_host_receives(Some(Vec::new()), || ControlPlan::build(&p))
            .unwrap_or_else(|e| panic!("{:?}: {}", mode, e))
            .expect("engaged");
        assert!(plan.queue.is_none() && plan.timed.is_none(), "{:?}", mode);
        // The ramp's start at load, then one grain tick each 20 ms up to the target.
        assert_eq!(prints(&plan.root_ops), vec![pr("L", 200.0)]);
        let ticks: Vec<Vec<f32>> = plan.dispatches.iter().map(|d| sets(&d.ops)).collect();
        assert_eq!(
            ticks,
            vec![
                vec![240.0],
                vec![280.0],
                vec![320.0],
                vec![360.0],
                vec![400.0]
            ]
        );
    }
}

/// `[r pdhbus]` with a sender at the loadbang instant (3) and one a del bang reaches (7 at 200 ms), into `[f]` ->
/// `[+ 200]` -> sig~ and print; `del 300` bangs the `[f]`.
const LOADKEPT: &str = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b b;\n#X msg 0 0 3;\n#X obj 0 0 s pdhbus;\n\
     #X obj 0 0 del 200;\n#X msg 0 0 7;\n#X obj 0 0 s pdhbus;\n#X obj 0 0 del 300;\n#X obj 0 0 r pdhbus;\n\
     #X obj 0 0 f;\n#X obj 0 0 + 200;\n#X obj 0 0 print H;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n\
     #X connect 0 0 1 0;\n#X connect 1 0 7 0;\n#X connect 1 1 4 0;\n#X connect 1 2 2 0;\n#X connect 2 0 3 0;\n\
     #X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 7 0 9 0;\n#X connect 8 0 9 0;\n#X connect 9 0 10 0;\n\
     #X connect 10 0 11 0;\n#X connect 10 0 12 0;\n#X connect 12 0 13 0;\n";

#[test]
fn a_receive_sent_at_load_and_at_a_dispatch_takes_both_in_time_order() {
    for mode in PD_MODES {
        let plan = static_plan(LOADKEPT, mode);
        assert_eq!(prints(&plan.root_ops), vec![pr("H", 203.0)]);
        assert_eq!(sets(&plan.root_ops), vec![203.0]);
        assert_eq!(prints(at(&plan, 200.0)), vec![pr("H", 207.0)]);
        // The `[f]` keeps what the dispatch's send stored.
        assert_eq!(prints(at(&plan, 300.0)), vec![pr("H", 207.0)]);
    }
}

/// `del 100 -> [0 0.5( -> [s prtab]`, `prtab` a 4-point array a `tabread~` reads.
const TABLE: &str = "#X obj 0 0 loadbang;\n#X obj 0 0 del 100;\n#X msg 0 0 0 0.5;\n#X obj 0 0 s prtab;\n\
     #N canvas 0 0 450 300 (subpatch) 0;\n#X array prtab 4 float 1;\n#A 0 0.1 0.2 0.3 0.4;\n\
     #X coords 0 1 4 -1 200 140 1 0 0;\n#X restore 0 0 graph;\n#X obj 0 0 sig~ 0;\n#X obj 0 0 tabread~ prtab;\n\
     #X obj 0 0 osc~ 220;\n#X obj 0 0 *~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
     #X connect 2 0 3 0;\n#X connect 5 0 6 0;\n#X connect 7 0 8 0;\n#X connect 6 0 8 1;\n#X connect 8 0 9 0;\n";

#[test]
fn a_send_to_a_table_name_at_a_dispatch_stays_refused() {
    for mode in PD_MODES {
        let e = build(TABLE, mode).expect_err("refused");
        assert!(
            e.text()
                .contains(&format!("`s` (node 3): {}", PD_TABLIST_RUNTIME_REFUSAL)),
            "{:?}: {}",
            mode,
            e
        );
        let p = pt(TABLE, mode);
        let le = with_host_receives(Some(Vec::new()), || {
            ControlPlan::build_mode_lift(&p, false, true)
        })
        .expect_err("the lifted build refuses");
        assert!(
            le.text().contains(PD_TABLIST_RUNTIME_REFUSAL),
            "{:?}: {}",
            mode,
            le
        );
    }
}

/// `del 100 -> [set 128( -> [s prblk]`; `[r prblk] -> [block~ 64]`, an `osc~` to the `dac~`.
const BLOCK: &str = "#X obj 0 0 loadbang;\n#X obj 0 0 del 100;\n#X msg 0 0 set 128;\n#X obj 0 0 s prblk;\n\
     #X obj 0 0 r prblk;\n#X obj 0 0 block~ 64;\n#X obj 0 0 osc~ 220;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n\
     #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n#X connect 6 0 7 0;\n";

#[test]
fn a_send_into_a_block_stays_refused() {
    for mode in PD_MODES {
        let e = build(BLOCK, mode).expect_err("refused");
        assert!(
            e.text().contains(
                "message edge from `r` (node 4) into the signal-only object `block~` (node 5)"
            ),
            "{:?}: {}",
            mode,
            e
        );
    }
}

/// `del 100 -> [5( -> [s prhost]`; `[r prhost]` into `[f]`'s right inlet, `del 300` bangs it -> `[+ 200]` -> sig~.
const HOSTFED: &str = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X obj 0 0 del 100;\n#X obj 0 0 del 300;\n\
     #X msg 0 0 5;\n#X obj 0 0 s prhost;\n#X obj 0 0 r prhost;\n#X obj 0 0 f;\n#X obj 0 0 + 200;\n\
     #X obj 0 0 sig~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 3 0;\n#X connect 1 1 2 0;\n\
     #X connect 2 0 4 0;\n#X connect 4 0 5 0;\n#X connect 6 0 7 1;\n#X connect 3 0 7 0;\n#X connect 7 0 8 0;\n\
     #X connect 8 0 9 0;\n#X connect 9 0 10 0;\n";

#[test]
fn a_receive_the_host_may_also_feed_takes_the_run_time_queue() {
    for mode in PD_MODES {
        // Not exposed (the driver's default): the static schedule folds the dispatch's send.
        let plan = static_plan(HOSTFED, mode);
        assert_eq!(sets(at(&plan, 300.0)), vec![205.0]);
        // Exposed (`--host-receive-all`): the host may send to `prhost` between the dispatches, so the patch takes
        // the run-time queue, as a receive with a sender at the loadbang instant does.
        let p = pt(HOSTFED, mode);
        let plan = with_host_receives(None, || ControlPlan::build(&p))
            .unwrap_or_else(|e| panic!("{:?}: {}", mode, e))
            .expect("engaged");
        assert!(plan.queue.is_some(), "{:?}", mode);
    }
}
