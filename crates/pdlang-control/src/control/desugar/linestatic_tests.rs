//! The pd modes' static loadbang schedule models a control `line` the loadbang instant, `del` bangs and grain ticks
//! feed (`pdctlline.rs`, `Sim::pd_line_send`): its outputs are Pd's per-grain values, each grain tick a scheduled
//! dispatch, on the build that models the lifted classes (so no patch an earlier route builds changes route). hvcc
//! mode keeps the class refused, and so does every shape a tick reaches that the del dispatches do not fold. The
//! renders against libpd: `tests/patches/linestatic/` and, for a line fed from a line's ticks, `tests/patches/linel/`
//! (rows of `tests/cases/linestatic.mk` and `tests/cases/linel.mk`).
use super::super::pdctlline::{LINE_MSG_REFUSAL, LINE_TICKS_REFUSAL};
use super::super::*;
use crate::pdparse::CompatMode;
use pdlang_front::diag::Diag;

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
fn lifted(p: &Patch) -> Result<Option<ControlPlan>, Diag> {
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
        assert!(
            e.text().contains(NOT_MODELLED) && e.text().contains("`line`"),
            "{}",
            e
        );
        assert!(lifted(&p)
            .expect_err("refused")
            .text()
            .contains(NOT_MODELLED));
        // The pd modes' build without the lift (the routes a patch takes first) refuses as before.
        for mode in PD_MODES {
            let e =
                ControlPlan::build_mode_lift(&row(name, mode), false, false).expect_err("refused");
            assert!(e.text().contains(NOT_MODELLED), "{}", e);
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
fn a_lifted_class_a_grain_tick_reaches_is_folded_at_the_tick() {
    for mode in PD_MODES {
        // A lifted class a tick reaches folds the tick's value as the loadbang instant folds the jump's: the last
        // tick sends the class's output for the ramp's target, the value `[70(` gives it at the loadbang instant.
        for class in ["mtof", "f", "clip 0 1"] {
            let plan = static_plan(&pt(&through(class, "60 \\, 70 50"), mode));
            let at_load = static_plan(&pt(&through(class, "70"), mode));
            let last = plan.dispatches.last().expect("the ramp's ticks");
            assert_eq!(
                last.ops.iter().filter_map(op_value).collect::<Vec<_>>(),
                at_load
                    .root_ops
                    .iter()
                    .filter_map(op_value)
                    .collect::<Vec<_>>(),
                "{}",
                class
            );
            assert_eq!(plan.dispatches.len(), 5, "{}", class);
            // hvcc mode keeps the class refused.
            let e = ControlPlan::build(&pt(&through(class, "60 \\, 70 50"), CompatMode::Hvcc))
                .expect_err("refused");
            assert!(
                e.text().contains(NOT_MODELLED) && e.text().contains("`line`"),
                "{}",
                e
            );
        }
        // A line fed from a line's grain tick (the first line's values into a second, no ramp time): the second
        // jumps to each value at the tick's time (`line_float` with no ramp time unsets its clock and outputs), so
        // the plan is the first line's alone, its ticks and values, the second scheduling nothing.
        let p = pt(
            "#X obj 0 0 loadbang;\n#X msg 0 0 0 \\, 1 50;\n#X obj 0 0 line 0 10;\n#X obj 0 0 line 0 10;\n\
             #X obj 0 0 sig~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
             #X connect 3 0 4 0;\n#X connect 4 0 5 0;\n",
            mode,
        );
        let plan = static_plan(&p);
        let one = static_plan(&pt(&chain("0 10", "0 \\, 1 50"), mode));
        assert_eq!(timeline(&plan), timeline(&one), "{:?}", mode);
        assert_eq!(times_ms(&plan), times_ms(&one), "{:?}", mode);
        assert_eq!(plan.dispatches.len(), 5, "{:?}", mode);
        // hvcc mode keeps the class refused.
        let mut h = p.clone();
        h.compat = CompatMode::Hvcc;
        assert!(ControlPlan::build(&h)
            .expect_err("refused")
            .text()
            .contains(NOT_MODELLED));
    }
}

/// `loadbang -> [0, 1 50( -> [line 0 10]`, the line into a `[print L]` and a `sig~` -> `dac~`.
const TICK_PRINT: &str = "#X obj 0 0 loadbang;\n#X msg 0 0 0 \\, 1 50;\n#X obj 0 0 line 0 10;\n\
     #X obj 0 0 print L;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
     #X connect 2 0 3 0;\n#X connect 2 0 4 0;\n#X connect 4 0 5 0;\n";

/// The `print` values of one instant's ops, in order.
fn prints(ops: &[CtlOp]) -> Vec<Vec<MAtom>> {
    ops.iter()
        .filter_map(|o| match o {
            CtlOp::Print { label, atoms } if label == "L" => Some(atoms.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_print_a_grain_tick_reaches_prints_each_ticks_value() {
    for mode in PD_MODES {
        // The public build lifts it onto the static schedule: each print is an op of its instant (the loadbang's,
        // then each grain tick's), its value the one the tick also sends the `sig~`.
        let plan = static_plan(&pt(TICK_PRINT, mode));
        // The loadbang instant: the jump to 0, then the ramp's first output (its start, 0).
        assert_eq!(
            prints(&plan.root_ops),
            vec![vec![MAtom::F(0.0)], vec![MAtom::F(0.0)]],
            "{:?}",
            mode
        );
        assert_eq!(plan.dispatches.len(), 5, "{:?}", mode);
        for (k, d) in plan.dispatches.iter().enumerate() {
            let sig: Vec<f32> = d.ops.iter().filter_map(op_value).collect();
            assert_eq!(sig.len(), 1, "{:?} tick {}", mode, k);
            assert_eq!(
                prints(&d.ops),
                vec![vec![MAtom::F(sig[0])]],
                "{:?} tick {}",
                mode,
                k
            );
        }
        assert_eq!(prints(&plan.dispatches[4].ops), vec![vec![MAtom::F(1.0)]]);
        // A print after a `[+ 0.5]` and through a `[t f f]` at each tick prints the folded value.
        let p = pt(
            "#X obj 0 0 loadbang;\n#X msg 0 0 0 \\, 1 50;\n#X obj 0 0 line 0 10;\n#X obj 0 0 + 0.5;\n\
             #X obj 0 0 t f f;\n#X obj 0 0 print L;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 1 5 0;\n\
             #X connect 4 0 6 0;\n#X connect 6 0 7 0;\n",
            mode,
        );
        let plan = static_plan(&p);
        assert_eq!(
            prints(&plan.dispatches[4].ops),
            vec![vec![MAtom::F(1.5)]],
            "{:?}",
            mode
        );
    }
    // hvcc mode keeps the class refused.
    let e = ControlPlan::build(&pt(TICK_PRINT, CompatMode::Hvcc)).expect_err("refused");
    assert!(
        e.text().contains(NOT_MODELLED) && e.text().contains("`line`"),
        "{}",
        e
    );
}

#[test]
fn a_message_pd_has_no_method_for_and_a_long_ramp_are_refused() {
    for mode in PD_MODES {
        for msg in ["bang", "set", "1 foo"] {
            let e = lifted(&pt(&chain("0 10", msg), mode)).expect_err("refused");
            assert!(e.text().contains(LINE_MSG_REFUSAL), "{}: {}", msg, e);
        }
        // A selector `line` has no method for is Pd's post, and no value reaches the `sig~`.
        let plan = static_plan(&pt(&chain("0 10", "foo"), mode));
        let post = ["line:", "no", "method", "for", "'foo'"].map(|w| MAtom::Sym(w.to_string()));
        let post = CtlOp::Print {
            label: "error".to_string(),
            atoms: post.to_vec(),
        };
        assert_eq!(plan.root_ops, [post], "{mode:?}");
        assert!(plan.dispatches.is_empty(), "{mode:?}");
        // 50 s at a 10 ms grain: 5000 ticks, more than the schedule's 4096 dispatches; the public build names the
        // limit too (not the first build's class refusal).
        let p = pt(&chain("0 10", "0 \\, 1 50000"), mode);
        let e = lifted(&p).expect_err("refused");
        assert!(e.text().contains(LINE_TICKS_REFUSAL), "{}", e);
        let e = ControlPlan::build(&p).expect_err("refused");
        assert!(
            e.text().contains(LINE_TICKS_REFUSAL) && !e.text().contains(NOT_MODELLED),
            "{}",
            e
        );
        // A symbol creation argument keeps the class refusal.
        let e = lifted(&pt(&chain("foo", "1 50"), mode)).expect_err("refused");
        assert!(e.text().contains(NOT_MODELLED), "{}", e);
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

/// Pd's value of a segment from `s` at `t0` ms to `t` over `ramp` ms, at `now` ms ([`pd_line_value`] in Pd units).
fn seg(s: f32, t: f32, t0: f64, ramp: f64, now: f64) -> f32 {
    pd_line_value(
        s,
        t,
        1.0 / (ramp * PD_UNITS_PER_MS),
        (now - t0) * PD_UNITS_PER_MS,
    )
}

/// The ticks of a segment from `s` at `t0` ms to `t` over `ramp` ms, every `grain` ms from `from` ms, the last one
/// re-armed with the ms left (a whole ms here) and outputting the target: (ms, values) per tick, as [`timeline`]
/// lists them.
fn seg_ticks(s: f32, t: f32, t0: f64, ramp: f64, grain: f32, from: f64) -> Vec<(f32, Vec<f32>)> {
    let mut v = Vec::new();
    let mut now = from;
    let end = t0 + ramp;
    while now < end {
        let ms = if now + (grain as f64) > end {
            (end - now) as f32
        } else {
            grain
        };
        now += ms as f64;
        let x = if now >= end {
            t
        } else {
            seg(s, t, t0, ramp, now)
        };
        v.push((ms, vec![x]));
    }
    v
}

#[test]
fn a_del_bang_starts_a_ramp() {
    for mode in PD_MODES {
        // loadbang -> [del 200] -> [0.2 400( -> [line 0 20]: nothing at load; at 200 ms the ramp's start (0), then
        // a value per 20 ms grain from that tick, the last at 600 ms the target.
        let plan = static_plan(&row("pls_r_delonly", mode));
        let (root, disp) = timeline(&plan);
        assert!(root.is_empty(), "{:?}", mode);
        let mut want = vec![(200.0, vec![0.0])];
        want.extend(seg_ticks(0.0, 0.2, 200.0, 400.0, 20.0, 200.0));
        assert_eq!(disp, want, "{:?}", mode);
        assert_eq!(disp.len(), 21);
        let want_ms: Vec<f64> = (0..21).map(|k| 200.0 + 20.0 * k as f64).collect();
        assert_eq!(times_ms(&plan), want_ms, "{:?}", mode);
        // The first tick is armed by the del's bang: its parent is the del's dispatch.
        assert_eq!(plan.dispatches[1].parent, Some(0));
    }
}

#[test]
fn a_del_bang_retargets_a_ramp_and_cancels_the_tick_of_its_time() {
    for mode in PD_MODES {
        // [0, 1 600( at load into [line 0 20]; [del 200] -> [0.2 400(. The bang's clock was set at load, before the
        // tick of 200 ms (set at 180 ms), so it comes first: the new segment starts from the value at 200 ms, and
        // the tick of 200 ms is cancelled (clock_delay re-sets the line's clock).
        let plan = static_plan(&row("pls_t_retarget", mode));
        let (root, disp) = timeline(&plan);
        assert_eq!(root, [0.0, 0.0], "{:?}", mode);
        let mut want = seg_ticks(0.0, 1.0, 0.0, 600.0, 20.0, 0.0);
        want.truncate(9);
        let v200 = seg(0.0, 1.0, 0.0, 600.0, 200.0);
        want.push((200.0, vec![v200]));
        want.extend(seg_ticks(v200, 0.2, 200.0, 400.0, 20.0, 200.0));
        assert_eq!(disp, want, "{:?}", mode);
        let ms = times_ms(&plan);
        assert_eq!(ms.len(), 30);
        assert_eq!(ms[8..11], [180.0, 200.0, 220.0], "{:?}", mode);
        assert_eq!(*ms.last().unwrap(), 600.0);
    }
}

#[test]
fn a_del_bang_stops_a_ramp() {
    for mode in PD_MODES {
        // [0, 1 200( into [line 0 5]; [del 100] -> [stop(: the ticks of 5 .. 95 ms, then the bang (no output), and
        // no tick after it: `line_stop` unsets the clock.
        let plan = static_plan(&row("pls_u_stop", mode));
        let (root, disp) = timeline(&plan);
        assert_eq!(root, [0.0, 0.0], "{:?}", mode);
        let mut want = seg_ticks(0.0, 1.0, 0.0, 200.0, 5.0, 0.0);
        want.truncate(19);
        want.push((100.0, vec![]));
        assert_eq!(disp, want, "{:?}", mode);
        let ms = times_ms(&plan);
        assert_eq!((ms[18], ms[19], ms.len()), (95.0, 100.0, 20), "{:?}", mode);
    }
}

#[test]
fn del_bangs_set_jump_and_ramp_in_sequence() {
    for mode in PD_MODES {
        // Two dels at load: [del 100] -> [1 300( (a ramp from 0 to 1, ending at 400 ms), [del 1000] -> [0.2 400(:
        // the first segment is over, so the second starts from its target.
        let plan = static_plan(&row("pls_s_twodel", mode));
        let (root, disp) = timeline(&plan);
        assert!(root.is_empty(), "{:?}", mode);
        let mut want = vec![(100.0, vec![0.0])];
        want.extend(seg_ticks(0.0, 1.0, 100.0, 300.0, 20.0, 100.0));
        want.push((1000.0, vec![1.0]));
        want.extend(seg_ticks(1.0, 0.2, 1000.0, 400.0, 20.0, 1000.0));
        assert_eq!(disp, want, "{:?}", mode);
        // [set 0.5( at 100 ms (no output), [1 200( at 120 ms (a ramp from 0.5), [0.25( at 200 ms (a jump: the
        // pending tick of 200 ms, armed at 180 ms after the bang's clock, is cancelled), [0.8 150( at 500 ms (a ramp
        // from the jump's value).
        let plan = static_plan(&row("pls_z_setjump", mode));
        let (root, disp) = timeline(&plan);
        assert!(root.is_empty(), "{:?}", mode);
        let mut want = vec![(100.0, vec![]), (120.0, vec![0.5])];
        want.extend(seg_ticks(0.5, 1.0, 120.0, 200.0, 20.0, 120.0));
        want.truncate(2 + 3);
        want.push((200.0, vec![0.25]));
        want.push((500.0, vec![0.25]));
        want.extend(seg_ticks(0.25, 0.8, 500.0, 150.0, 20.0, 500.0));
        assert_eq!(disp, want, "{:?}", mode);
    }
}

#[test]
fn a_del_bang_at_a_ticks_time_comes_in_pds_order() {
    for mode in PD_MODES {
        // [0, 1 200( into [line 0 20]; [del 100] -> [0.5 300( (its clock set at load, before the tick of 100 ms:
        // the bang first, the tick cancelled); [del 290] -> [del 10] -> [0 100( (its clock set at 290 ms, after the
        // tick of 300 ms, set at 280 ms: the tick first, then the bang, which retargets from the value at 300 ms).
        let plan = static_plan(&row("pls_w_sametime", mode));
        let (_, disp) = timeline(&plan);
        let ms = times_ms(&plan);
        let at = |t: f64| ms.iter().position(|m| *m == t).expect("a dispatch at t");
        // 100 ms: the del's bang only (the tick of that time cancelled), the segment's start.
        let k = at(100.0);
        assert_eq!(
            disp[k],
            (100.0, vec![seg(0.0, 1.0, 0.0, 200.0, 100.0)]),
            "{:?}",
            mode
        );
        assert_ne!(ms[k + 1], 100.0);
        // 290 ms: del 290's bang (no output); 300 ms: the tick, then del 10's bang.
        let k = at(290.0);
        assert_eq!(disp[k], (290.0, vec![]), "{:?}", mode);
        let v100 = seg(0.0, 1.0, 0.0, 200.0, 100.0);
        let v300 = seg(v100, 0.5, 100.0, 300.0, 300.0);
        assert_eq!(ms[k + 1..k + 3], [300.0, 300.0], "{:?}", mode);
        assert_eq!(disp[k + 1], (20.0, vec![v300]), "{:?}", mode);
        assert_eq!(disp[k + 2], (10.0, vec![v300]), "{:?}", mode);
        assert_eq!(*disp.last().unwrap(), (20.0, vec![0.0]), "{:?}", mode);
        assert_eq!(*ms.last().unwrap(), 400.0);
    }
}

#[test]
fn hvcc_mode_keeps_the_refusal_of_a_del_fed_line() {
    for name in ["pls_r_delonly", "pls_t_retarget", "pls_u_stop"] {
        let p = row(name, CompatMode::Hvcc);
        let e = ControlPlan::build(&p).expect_err("hvcc mode refuses");
        assert!(
            e.text().contains(NOT_MODELLED) && e.text().contains("`line`"),
            "{}",
            e
        );
    }
}

/// A committed row patch of `tests/patches/linel/` (a line fed from a line's grain ticks).
fn lnl(name: &str, mode: CompatMode) -> Patch {
    let path = format!(
        "{}/../../tests/patches/linel/{}.pd",
        env!("CARGO_MANIFEST_DIR"),
        name
    );
    let src = std::fs::read_to_string(&path).expect("the row patch");
    let mut p = crate::pdtree::parse_patch_file(&path, &src).expect("parses");
    p.compat = mode;
    insert_binop_vars(&p)
}

/// Each print of `ops` as `LABEL value` (a bang as `LABEL bang`).
fn printed(ops: &[CtlOp]) -> Vec<String> {
    ops.iter()
        .filter_map(|o| match o {
            CtlOp::Print { label, atoms } => Some(match atoms.as_slice() {
                [MAtom::F(v)] => format!("{} {}", label, v),
                [MAtom::Bang] => format!("{} bang", label),
                a => format!("{} {:?}", label, a),
            }),
            _ => None,
        })
        .collect()
}

/// Per dispatch in Pd's delivery order: its Pd time in ms, the node whose clock it is, and what it prints.
fn print_timeline(plan: &ControlPlan) -> Vec<(f64, usize, Vec<String>)> {
    let ticks = plan.pd_ticks.as_ref().expect("a pd-mode static plan");
    ticks
        .ord
        .iter()
        .zip(times_ms(plan))
        .map(|(&i, t)| {
            let d = &plan.dispatches[i];
            (t, d.del_node.index(), printed(&d.ops))
        })
        .collect()
}

#[test]
fn a_line_jumps_to_each_value_a_ticks_line_sends_it() {
    // [200, 400 50( -> A [line 0 10] -> B [line 0 5]: no ramp time reaches B, so each of A's values jumps B at
    // A's instant (B's print first: Pd's outlet order) and B schedules nothing.
    for mode in PD_MODES {
        let plan = static_plan(&lnl("lnl_a_jump", mode));
        assert_eq!(
            printed(&plan.root_ops),
            ["B 200", "A 200", "B 200", "A 200"],
            "{:?}",
            mode
        );
        let tl = print_timeline(&plan);
        assert_eq!(tl.len(), 5, "{:?}", mode);
        for (k, (t, node, p)) in tl.iter().enumerate() {
            let v = 200 + 40 * (k + 1);
            assert_eq!(
                (*t, *node, p.clone()),
                (
                    10.0 * (k + 1) as f64,
                    2,
                    vec![format!("B {}", v), format!("A {}", v)]
                ),
                "{:?}",
                mode
            );
        }
    }
}

#[test]
fn a_ramp_started_from_a_tick_has_its_own_ticks_in_pds_order() {
    // A [line 0 10] ramps 200 -> 400 over 60 ms; each of its values, as `v 25`, starts a 25 ms ramp of B [line 0 7]:
    // B ticks 7 ms after each of A's instants, its next tick cancelled by A's following one (`line_float` re-arms
    // the clock), and after A's last (60 ms) B runs to 400 at 85 ms, the last tick re-armed with the 4 ms left.
    for mode in PD_MODES {
        let plan = static_plan(&lnl("lnl_b_ramp", mode));
        let tl = print_timeline(&plan);
        let times: Vec<f64> = tl.iter().map(|e| e.0).collect();
        let mut want: Vec<f64> = (0..6)
            .flat_map(|k| [10.0 * k as f64 + 7.0, 10.0 * (k + 1) as f64])
            .collect();
        want.extend([67.0, 74.0, 81.0, 85.0]);
        assert_eq!(times, want, "{:?}", mode);
        // B's clock (node 4) for the 7 ms ticks, A's (node 2) at each tenth ms.
        for (t, node, _) in &tl {
            assert_eq!(
                *node,
                if t % 10.0 == 0.0 { 2 } else { 4 },
                "{:?} {}",
                mode,
                t
            );
        }
        // B's first tick: 7 ms into the ramp 0 -> 200 over 25 ms; A's last instant prints A's target after B's
        // value there; B's last tick its own target.
        assert_eq!(tl[0].2, [format!("B {}", seg(0.0, 200.0, 0.0, 25.0, 7.0))]);
        assert_eq!(tl[11].2.last().map(String::as_str), Some("A 400"));
        assert_eq!(tl.last().unwrap().2, ["B 400"]);
        // hvcc mode keeps the class refused.
        let e = ControlPlan::build(&lnl("lnl_b_ramp", CompatMode::Hvcc)).expect_err("refused");
        assert!(
            e.text().contains(NOT_MODELLED) && e.text().contains("`line`"),
            "{}",
            e
        );
    }
}

#[test]
fn two_lines_a_tick_fans_out_to_tick_in_pds_order() {
    // A [line 0 10] into B (`v 15`, grain 4) and, through `/ 1000`, C (`v 30`, grain 6), in Pd's outlet order at
    // every instant of A. After A's last (40 ms) both ramp out; at 52 ms both tick, C first (its clock was set at
    // 46 ms, B's at 48: Pd's scheduler fires clocks of one time in the order they were set).
    for mode in PD_MODES {
        let plan = static_plan(&lnl("lnl_c_fanout", mode));
        assert_eq!(
            printed(&plan.root_ops),
            ["A 300", "B 0", "C 0", "A 300", "B 0", "C 0"],
            "{:?}",
            mode
        );
        let tl = print_timeline(&plan);
        let a10 = tl.iter().find(|e| e.0 == 10.0).expect("A's first tick");
        assert_eq!(a10.2, ["A 350", "B 200", "C 0.1"], "{:?}", mode);
        let at52: Vec<usize> = tl.iter().filter(|e| e.0 == 52.0).map(|e| e.1).collect();
        assert_eq!(at52, [7, 4], "{:?}", mode);
        let last = |node: usize| tl.iter().rev().find(|e| e.1 == node).expect("ticks");
        assert_eq!(
            (last(4).0, last(4).2.clone()),
            (55.0, vec!["B 500".to_string()])
        );
        assert_eq!(
            (last(7).0, last(7).2.clone()),
            (70.0, vec!["C 0.5".to_string()])
        );
    }
}

#[test]
fn a_ticks_value_restarts_a_del() {
    // A [line 0 10] ramps 10 -> 30 over 50 ms into a `del`'s left inlet: each value restarts it with that many ms.
    // The del armed at load (10 ms) fires at 10 ms before A's tick of that time (its clock was set first) and starts
    // B's ramp; A's last value (30, at 50 ms) arms it for 80 ms, where it starts B's ramp again.
    for mode in PD_MODES {
        let plan = static_plan(&lnl("lnl_d_del", mode));
        let tl = print_timeline(&plan);
        let bangs: Vec<f64> = tl
            .iter()
            .filter(|e| e.2.first().map(String::as_str) == Some("D bang"))
            .map(|e| e.0)
            .collect();
        assert_eq!(bangs, [10.0, 80.0], "{:?}", mode);
        assert_eq!(tl[0].1, 3, "{:?}", mode);
        assert_eq!(tl[1], (10.0, 2, vec!["A 14".to_string()]), "{:?}", mode);
        assert_eq!(
            tl.last().unwrap(),
            &(120.0, 7, vec!["B 880".to_string()]),
            "{:?}",
            mode
        );
    }
}

#[test]
fn a_line_fed_back_into_itself_through_a_del_restarts_once() {
    // A's last value (400, at 50 ms) bangs `del 20` through `sel 400`; the bang ramps A from 400 to 300 over 30 ms,
    // whose first output (400) re-arms the del for 90 ms. At 90 ms the del fires before A's tick (set at 70 ms, the
    // tick at 80) and restarts the ramp from A's value there, cancelling that tick; A then reaches 300 at 120 ms.
    for mode in PD_MODES {
        let plan = static_plan(&lnl("lnl_e_loop", mode));
        let tl = print_timeline(&plan);
        let dels: Vec<(f64, Vec<String>)> = tl
            .iter()
            .filter(|e| e.1 == 5)
            .map(|e| (e.0, e.2.clone()))
            .collect();
        let v90 = seg(400.0, 300.0, 70.0, 30.0, 90.0);
        assert_eq!(
            dels,
            [
                (70.0, vec!["A 400".to_string()]),
                (90.0, vec![format!("A {}", v90)])
            ],
            "{:?}",
            mode
        );
        assert_eq!(
            tl.last().unwrap(),
            &(120.0, 2, vec!["A 300".to_string()]),
            "{:?}",
            mode
        );
    }
}

#[test]
fn a_synchronous_loop_into_a_line_and_a_del_loop_a_tick_starts_stay_refused() {
    let big_stack = |f: &(dyn Fn() + Sync)| {
        std::thread::scope(|s| {
            std::thread::Builder::new()
                .stack_size(super::super::sim::CTL_STACK_BYTES)
                .spawn_scoped(s, f)
                .expect("spawns")
                .join()
                .expect("joins")
        })
    };
    for mode in PD_MODES {
        // A's last value (400) through `[t f f]` -> `[sel 400]` -> `[300 30(` back into A: the ramp's first output
        // (400) reaches the `sel` again in the same instant, a message loop (Pd posts "stack overflow").
        let fb = pt(
            "#X obj 0 0 loadbang;\n#X msg 0 0 200 \\, 400 50;\n#X obj 0 0 line 0 10;\n#X obj 0 0 t f f;\n\
             #X obj 0 0 sel 400;\n#X msg 0 0 300 30;\n#X obj 0 0 print A;\n#X obj 0 0 osc~;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 1 6 0;\n\
             #X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 2 0;\n#X connect 3 1 7 0;\n\
             #X connect 7 0 8 0;\n",
            mode,
        );
        big_stack(&|| {
            let e = lifted(&fb).expect_err("refused");
            assert!(
                e.text().contains(super::super::sim::SIM_LOOP_REFUSAL),
                "{}",
                e
            );
            assert!(ControlPlan::build(&fb)
                .expect_err("refused")
                .text()
                .contains(NOT_MODELLED));
        });
        // A tick's `sel` starts a del that re-arms itself: its second bang reaches it from its own first, an
        // instant that is no line's tick (a metro-like loop the static schedule does not hold).
        let dl = pt(
            "#X obj 0 0 loadbang;\n#X msg 0 0 0 \\, 1 50;\n#X obj 0 0 line 0 10;\n#X obj 0 0 sel 1;\n\
             #X obj 0 0 del 10;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n#X obj 0 0 print D;\n#X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 4 0;\n\
             #X connect 4 0 7 0;\n#X connect 2 0 5 0;\n#X connect 5 0 6 0;\n",
            mode,
        );
        let e = lifted(&dl).expect_err("refused");
        assert!(
            e.text()
                .contains("a del reached from more than one scheduled instant")
                && e.text().contains("(node 4)"),
            "{}",
            e
        );
    }
}
