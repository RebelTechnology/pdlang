//! The pd modes' static loadbang schedule models a control `line` the loadbang instant feeds (`pdctlline.rs`,
//! `Sim::pd_line_send`): its outputs are Pd's per-grain values, each grain tick a scheduled dispatch, on the build
//! that models the lifted classes (so no patch an earlier route builds changes route). hvcc mode keeps the class
//! refused, and so does every shape a tick reaches that the del dispatches do not fold. The renders against libpd:
//! `tests/patches/linestatic/` (rows of `tests/cases/linestatic.mk`).
use super::super::pdctlline::{LINE_DEL_REFUSAL, LINE_MSG_REFUSAL, LINE_TICKS_REFUSAL};
use super::super::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const NOT_MODELLED: &str = "value computation is not modelled by the static loadbang schedule";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    // the front end's `sig~` var in front of a message-fed binop inlet (`*~`'s right inlet)
    insert_binop_vars(&p)
}

/// A committed row patch of `tests/patches/linestatic/`.
fn row(name: &str, mode: CompatMode) -> Patch {
    let path = format!(
        "{}/../../tests/patches/linestatic/{}.pd",
        env!("CARGO_MANIFEST_DIR"),
        name
    );
    let src = std::fs::read_to_string(&path).expect("the row patch");
    let mut p = crate::pdtree::parse_patch_file(&path, &src).expect("parses");
    p.compat = mode;
    insert_binop_vars(&p)
}

/// `loadbang -> [MSG( -> [line ARGS] -> [sig~] -> [dac~]` (nodes 0 .. 4).
fn chain(args: &str, msg: &str) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X obj 0 0 line {};\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
        msg, args
    )
}

/// The static schedule with the lifted classes (and `line`) modelled.
fn lifted(p: &Patch) -> Result<Option<ControlPlan>, String> {
    ControlPlan::build_mode_lift(p, false, true)
}

/// The static plan, which must be the static schedule's own (no run-time queue, no timed path), from the public
/// build (every route, then the lifted build).
fn static_plan(p: &Patch) -> ControlPlan {
    let plan = ControlPlan::build(p).expect("lowers").expect("engaged");
    assert!(plan.queue.is_none() && plan.timed.is_none());
    assert_eq!(Some(plan.clone()), lifted(p).expect("lowers"));
    plan
}

fn op_value(o: &CtlOp) -> Option<f32> {
    match o {
        CtlOp::SigSet { v, .. } => Some(*v),
        CtlOp::PhasorFreq { f, .. } => Some(*f),
        _ => None,
    }
}

/// The values the loadbang instant sets, then per dispatch (in Pd's delivery order) its ms and the values it sets.
fn timeline(plan: &ControlPlan) -> (Vec<f32>, Vec<(f32, Vec<f32>)>) {
    let root = plan.root_ops.iter().filter_map(op_value).collect();
    let ticks = plan.pd_ticks.as_ref().expect("a pd-mode static plan");
    let disp = ticks
        .ord
        .iter()
        .map(|&i| {
            let d = &plan.dispatches[i];
            (d.ms, d.ops.iter().filter_map(op_value).collect())
        })
        .collect();
    (root, disp)
}

/// Each dispatch's Pd time in ms, in delivery order.
fn times_ms(plan: &ControlPlan) -> Vec<f64> {
    let ticks = plan.pd_ticks.as_ref().expect("a pd-mode static plan");
    ticks.s.iter().map(|s| s / PD_UNITS_PER_MS).collect()
}

#[test]
fn a_ramp_into_a_signal_inlet_is_pds_per_grain_values() {
    for mode in PD_MODES {
        // [0, 1 50( -> [line 0 10] -> [*~] right inlet: a jump to 0 (output 0), the ramp's start (0), then a value
        // per 10 ms grain, the last tick at the target time outputting the target.
        let plan = static_plan(&row("pls_a_mulright", mode));
        let (root, disp) = timeline(&plan);
        assert_eq!(root, [0.0, 0.0], "{:?}", mode);
        assert_eq!(
            disp,
            [
                (10.0, vec![0.2]),
                (10.0, vec![0.4]),
                (10.0, vec![0.6]),
                (10.0, vec![0.8]),
                (10.0, vec![1.0])
            ],
            "{:?}",
            mode
        );
        assert_eq!(times_ms(&plan), [10.0, 20.0, 30.0, 40.0, 50.0]);
        // Each tick is scheduled from the one before (its parent), as `line_tick`'s clock_delay.
        let parents: Vec<Option<usize>> = plan.dispatches.iter().map(|d| d.parent).collect();
        assert_eq!(parents, [None, Some(0), Some(1), Some(2), Some(3)]);
        // [200, 400 50( -> [line 0 10] -> [osc~]: the frequency.
        let (root, disp) = timeline(&static_plan(&row("pls_c_oscfreq", mode)));
        assert_eq!(root, [200.0, 200.0]);
        let v: Vec<Vec<f32>> = disp.into_iter().map(|d| d.1).collect();
        assert_eq!(v, [[240.0], [280.0], [320.0], [360.0], [400.0]]);
    }
}

#[test]
fn a_line_with_no_grain_takes_pds_default_and_a_jump_schedules_nothing() {
    for mode in PD_MODES {
        // [line] -> [sig~]: grain 0 becomes DEFAULTLINEGRAIN (20 ms) when the clock is armed.
        let plan = static_plan(&row("pls_b_sig_nograin", mode));
        let (root, disp) = timeline(&plan);
        assert_eq!(root, [0.0, 0.0]);
        assert_eq!(
            disp,
            [
                (20.0, vec![0.2]),
                (20.0, vec![0.4]),
                (20.0, vec![0.6]),
                (20.0, vec![0.8]),
                (20.0, vec![1.0])
            ]
        );
        // A float alone (ramp time 0) is a jump: one output at load, no tick.
        let plan = static_plan(&row("pls_d_jump", mode));
        assert_eq!(timeline(&plan), (vec![0.5], vec![]));
        assert!(plan.dispatches.is_empty());
    }
}

#[test]
fn a_second_message_stop_and_set_at_load_act_as_pds() {
    for mode in PD_MODES {
        // [0, 1 100( then [0.25 40( at the same instant: the second ramp starts from the value at now (0) and
        // replaces the first's pending tick.
        let (root, disp) = timeline(&static_plan(&row("pls_e_two", mode)));
        assert_eq!(root, [0.0, 0.0, 0.0]);
        let v: Vec<Vec<f32>> = disp.iter().map(|d| d.1.clone()).collect();
        assert_eq!(v, [[0.0625], [0.125], [0.1875], [0.25]]);
        // [0.5, 1 50( then [stop(: the line keeps 0.5 and its tick is cancelled.
        let plan = static_plan(&row("pls_f_stop", mode));
        assert_eq!(timeline(&plan), (vec![0.5, 0.5], vec![]));
        assert!(plan.dispatches.is_empty());
        // [set 0.3( (no output) then [1 50(: the ramp starts from 0.3.
        let (root, disp) = timeline(&static_plan(&row("pls_g_set", mode)));
        assert_eq!(root, [0.3]);
        let v: Vec<f32> = disp.iter().map(|d| d.1[0]).collect();
        assert_eq!(v.len(), 5);
        assert_eq!(v[4], 1.0);
        assert_eq!(
            v[0],
            pd_line_value(
                0.3,
                1.0,
                1.0 / (50.0 * PD_UNITS_PER_MS),
                10.0 * PD_UNITS_PER_MS
            )
        );
    }
}

#[test]
fn a_tick_folds_a_control_binop_and_a_list_sets_the_grain() {
    for mode in PD_MODES {
        // [line] -> [+ 0.25] -> [sig~]: each value plus 0.25, at load and at every tick.
        let (root, disp) = timeline(&static_plan(&row("pls_h_add", mode)));
        assert_eq!(root, [0.25, 0.25]);
        let v: Vec<Vec<f32>> = disp.into_iter().map(|d| d.1).collect();
        let at = |t: f64| {
            pd_line_value(
                0.0,
                0.5,
                1.0 / (30.0 * PD_UNITS_PER_MS),
                t * PD_UNITS_PER_MS,
            )
        };
        // The last tick is at the target time: it outputs the target itself.
        assert_eq!(v, [[at(10.0) + 0.25], [at(20.0) + 0.25], [0.75]]);
        // [0, 1 50 7(: the list's third atom is the grain (7 ms), so the seventh tick comes 1 ms after the sixth
        // (msectogo below the grain) and outputs the target.
        let plan = static_plan(&row("pls_i_grain", mode));
        let ms: Vec<f32> = timeline(&plan).1.iter().map(|d| d.0).collect();
        assert_eq!(ms, [7.0, 7.0, 7.0, 7.0, 7.0, 7.0, 7.0, 1.0]);
        assert_eq!(timeline(&plan).1.last().unwrap().1, [1.0]);
    }
}

#[test]
fn ticks_and_del_bangs_fire_in_pds_order() {
    for mode in PD_MODES {
        // A line's ticks every 10 ms and a del 35's bang: delivered in time order, each with its own ops.
        let plan = static_plan(&row("pls_j_del", mode));
        assert_eq!(
            times_ms(&plan),
            [10.0, 20.0, 30.0, 35.0, 40.0, 50.0, 60.0, 70.0, 80.0]
        );
        let (_, disp) = timeline(&plan);
        assert_eq!(disp[3], (35.0, vec![660.0]));
    }
}

#[test]
fn a_jump_through_a_lifted_class_is_folded_at_load() {
    for mode in PD_MODES {
        let plan = static_plan(&row("pls_k_mtofjump", mode));
        assert!(plan.dispatches.is_empty());
        assert_eq!(plan.root_ops.iter().filter_map(op_value).count(), 1);
    }
}

#[test]
fn hvcc_mode_and_the_first_build_keep_the_refusal() {
    for name in ["pls_a_mulright", "pls_b_sig_nograin", "pls_c_oscfreq"] {
        let p = row(name, CompatMode::Hvcc);
        let e = ControlPlan::build(&p).expect_err("hvcc mode refuses");
        assert!(e.contains(NOT_MODELLED) && e.contains("`line`"), "{}", e);
        assert!(lifted(&p).expect_err("refused").contains(NOT_MODELLED));
        // The pd modes' build without the lift (the routes a patch takes first) refuses as before.
        for mode in PD_MODES {
            let e =
                ControlPlan::build_mode_lift(&row(name, mode), false, false).expect_err("refused");
            assert!(e.contains(NOT_MODELLED), "{}", e);
        }
    }
}

/// `loadbang -> [MSG( -> [line 0 10] -> [CLASS] -> [osc~] -> [dac~]`.
fn through(class: &str, msg: &str) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X obj 0 0 line 0 10;\n#X obj 0 0 {};\n#X obj 0 0 osc~;\n\
         #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
         #X connect 4 0 5 0;\n",
        msg, class
    )
}

#[test]
fn a_class_the_del_dispatch_does_not_fold_keeps_its_refusal() {
    for mode in PD_MODES {
        // A lifted class a tick reaches: VALUE_DEL_REFUSAL in the lifted build, the old text from the public one.
        for class in ["mtof", "f", "clip 0 1"] {
            let p = pt(&through(class, "60 \\, 70 50"), mode);
            let e = lifted(&p).expect_err("refused");
            assert!(e.contains(VALUE_DEL_REFUSAL), "{}: {}", class, e);
            let e = ControlPlan::build(&p).expect_err("refused");
            assert!(e.contains(NOT_MODELLED) && e.contains("`line`"), "{}", e);
        }
        // A print a tick reaches keeps the del dispatch's refusal (`line -> print` alone is the queue's).
        let p = pt(
            "#X obj 0 0 loadbang;\n#X msg 0 0 0 \\, 1 50;\n#X obj 0 0 line 0 10;\n#X obj 0 0 print L;\n\
             #X obj 0 0 sig~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
             #X connect 2 0 4 0;\n#X connect 4 0 5 0;\n",
            mode,
        );
        let e = lifted(&p).expect_err("refused");
        assert!(
            e.contains("a `print` reached from a scheduled del bang"),
            "{}",
            e
        );
        // A line fed from a del dispatch: only the loadbang instant feeds one.
        let p = pt(
            "#X obj 0 0 loadbang;\n#X obj 0 0 del 10;\n#X msg 0 0 1 50;\n#X obj 0 0 line 0 10;\n\
             #X obj 0 0 sig~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
             #X connect 3 0 4 0;\n#X connect 4 0 5 0;\n",
            mode,
        );
        assert!(lifted(&p).expect_err("refused").contains(LINE_DEL_REFUSAL));
        assert!(ControlPlan::build(&p)
            .expect_err("refused")
            .contains(NOT_MODELLED));
    }
}

#[test]
fn a_message_pd_has_no_method_for_and_a_long_ramp_are_refused() {
    for mode in PD_MODES {
        for msg in ["bang", "foo", "set", "1 foo"] {
            let e = lifted(&pt(&chain("0 10", msg), mode)).expect_err("refused");
            assert!(e.contains(LINE_MSG_REFUSAL), "{}: {}", msg, e);
        }
        // 50 s at a 10 ms grain: 5000 ticks, more than the schedule's 4096 dispatches; the public build names the
        // limit too (not the first build's class refusal).
        let p = pt(&chain("0 10", "0 \\, 1 50000"), mode);
        let e = lifted(&p).expect_err("refused");
        assert!(e.contains(LINE_TICKS_REFUSAL), "{}", e);
        let e = ControlPlan::build(&p).expect_err("refused");
        assert!(
            e.contains(LINE_TICKS_REFUSAL) && !e.contains(NOT_MODELLED),
            "{}",
            e
        );
        // A symbol creation argument keeps the class refusal.
        let e = lifted(&pt(&chain("foo", "1 50"), mode)).expect_err("refused");
        assert!(e.contains(NOT_MODELLED), "{}", e);
    }
    // The refusal names the bound.
    assert!(LINE_TICKS_REFUSAL.contains(&format!(" {} ", super::super::sim::MAX_LINE_DISPATCHES)));
}

#[test]
fn a_ramp_of_a_thousand_ticks_is_pds_per_grain_values() {
    for mode in PD_MODES {
        // [0, 1 20000( -> [line 0 20]: 1000 grain ticks, each Pd's value at its time, the last the target.
        let plan = static_plan(&pt(&chain("0 20", "0 \\, 1 20000"), mode));
        let (root, disp) = timeline(&plan);
        assert_eq!(root, [0.0, 0.0], "{:?}", mode);
        assert_eq!(disp.len(), 1000, "{:?}", mode);
        let inv = 1.0 / (PD_UNITS_PER_MS * 20000.0);
        for (k, (ms, vals)) in disp.iter().enumerate() {
            let want = if k == 999 {
                1.0
            } else {
                super::super::pdctlline::pd_line_value(
                    0.0,
                    1.0,
                    inv,
                    PD_UNITS_PER_MS * 20.0 * (k + 1) as f64,
                )
            };
            assert_eq!(
                (*ms, vals.as_slice()),
                (20.0, &[want][..]),
                "{:?} tick {}",
                mode,
                k
            );
        }
        let want_ms: Vec<f64> = (1..=1000).map(|k| 20.0 * k as f64).collect();
        assert_eq!(times_ms(&plan), want_ms, "{:?}", mode);
    }
}

/// The selection `pd_order` and `ControlPlan::sclock_order` make, done the O(D^2) way: repeatedly the smallest
/// `(key, rank(parent), dfs, index)` among the unranked dispatches whose parent is ranked.
fn brute_order<T: PartialOrd + Copy>(plan: &ControlPlan, key: &[T]) -> Vec<usize> {
    let n = plan.dispatches.len();
    let mut rank: Vec<Option<u32>> = vec![None; n];
    let mut ord = Vec::new();
    for r in 0..n {
        let mut best: Option<(T, u32, u32, usize)> = None;
        for (i, d) in plan.dispatches.iter().enumerate() {
            let pr = match (rank[i], d.parent) {
                (Some(_), _) => continue,
                (None, None) => 0,
                (None, Some(p)) => match rank[p] {
                    Some(x) => x,
                    None => continue,
                },
            };
            let less =
                best.is_none_or(|b| key[i] < b.0 || (key[i] == b.0 && (pr, d.dfs) < (b.1, b.2)));
            if less {
                best = Some((key[i], pr, d.dfs, i));
            }
        }
        let b = best.expect("eligible");
        rank[b.3] = Some(r as u32 + 1);
        ord.push(b.3);
    }
    ord
}

#[test]
fn two_long_ramps_and_a_del_are_in_pds_order_in_both_clocks() {
    // Two ramps (150 ticks at 20 ms, 67 at 30 ms) and a del at 1000 ms into the first ramp's `sig~`.
    let body = "#X obj 0 0 loadbang;\n#X msg 0 0 0 \\, 1 3000;\n#X obj 0 0 line 0 20;\n#X obj 0 0 sig~;\n\
                #X obj 0 0 dac~;\n#X msg 0 0 0 \\, 1 2000;\n#X obj 0 0 line 0 30;\n#X obj 0 0 sig~;\n\
                #X obj 0 0 del 1000;\n#X msg 0 0 0.5;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
                #X connect 0 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n#X connect 7 0 4 1;\n\
                #X connect 0 0 8 0;\n#X connect 8 0 9 0;\n#X connect 9 0 3 0;\n";
    for mode in PD_MODES {
        let plan = static_plan(&pt(body, mode));
        assert_eq!(plan.dispatches.len(), 150 + 67 + 1, "{:?}", mode);
        let ticks = plan.pd_ticks.as_ref().expect("pd ticks");
        let mut s = vec![0.0f64; plan.dispatches.len()];
        for (i, d) in plan.dispatches.iter().enumerate() {
            s[i] = pd_time_u(d.parent.map_or(0.0, |p| s[p]), d.ms, d.unit);
        }
        assert_eq!(ticks.ord, brute_order(&plan, &s), "{:?}", mode);
        let (ts, ord) = plan.sclock_order();
        let keys: Vec<u64> = ts.iter().map(|t| *t as u64).collect();
        assert_eq!(ord, brute_order(&plan, &keys), "{:?}", mode);
        // The del's bang at 1000 ms comes before the 20 ms ramp's tick of the same time: its clock was set first
        // (at the loadbang; the tick's at 980 ms), and `clock_set` inserts after every clock of the same time.
        let del = ticks
            .ord
            .iter()
            .position(|i| plan.dispatches[*i].ms == 1000.0)
            .expect("the del");
        assert_eq!(ticks.s[del], PD_UNITS_PER_MS * 1000.0, "{:?}", mode);
        assert_eq!(ticks.s[del + 1], ticks.s[del], "{:?}", mode);
        assert_eq!(plan.dispatches[ticks.ord[del + 1]].ms, 20.0, "{:?}", mode);
        assert!(ticks.s[del - 1] < ticks.s[del], "{:?}", mode);
    }
}
