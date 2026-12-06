//! The reference machine's run bounds ([`super::REF_LOOP_STEPS`], [`super::REF_CALL_DEPTH`]): hvcc mode builds loops
//! hvcc's own C never leaves (a `[f]` x `[+ 1]` fed back into the `[f]`, a host bang into an `until` nothing stops,
//! a float sent back into a running `until` at every step), and the queue's reference machine stops each with
//! [`super::REF_RUN_UNBOUNDED`] instead of running forever. The pd modes stop the same patches at Pd's stack limit in
//! the plan itself, and a finite loop just under the bound runs to its end.
use super::super::*;
use super::{REF_CALL_DEPTH, REF_LOOP_STEPS, REF_RUN_UNBOUNDED};
use crate::pdparse::CompatMode;
use std::time::{Duration, Instant};

/// A metro into a `[f]` whose `[+ 1]` feeds the `[f]`'s left inlet: each tick an endless synchronous loop.
const FEEDBACK: &str = "#N canvas 0 0 400 300 10;
#X obj 10 10 loadbang;
#X obj 10 40 metro 100;
#X obj 10 70 f;
#X obj 10 100 + 1;
#X connect 0 0 1 0;
#X connect 1 0 2 0;
#X connect 2 0 3 0;
#X connect 3 0 2 0;
";

/// A host message into an `until` nothing stops from its right inlet.
const UNSTOPPED: &str = "#N canvas 0 0 900 700 10;
#X obj 20 20 r go;
#X obj 20 60 until;
#X obj 20 100 f;
#X obj 80 100 + 1;
#X obj 20 140 print n;
#X obj 300 20 osc~ 440;
#X obj 300 60 *~ 0.1;
#X obj 300 100 dac~;
#X connect 0 0 1 0;
#X connect 1 0 2 0;
#X connect 2 0 3 0;
#X connect 3 0 2 1;
#X connect 2 0 4 0;
#X connect 5 0 6 0;
#X connect 6 0 7 0;
#X connect 6 0 7 1;
";

/// msgloop-ureent (`tests/patches/msgloop/`) from a `loadbang` into a `metro`, its `[sel 2]` a `[moses 1e+09]`: each
/// step of the `until` sends `[2(` back into it, so every step re-enters the running `until` (a nested call in hvcc's
/// C and in the plan, never returning).
const REENTERED: &str = "#N canvas 0 0 900 700 10;
#X obj 20 20 metro 1000;
#X msg 120 20 0;
#X msg 20 60 3;
#X obj 20 100 until;
#X obj 20 140 f;
#X obj 80 140 + 1;
#X obj 20 180 moses 1e+09;
#X msg 20 220 2;
#X obj 120 180 print it;
#X obj 400 20 osc~ 440;
#X obj 400 60 *~ 0.1;
#X obj 400 100 dac~;
#X obj 300 300 loadbang;
#X connect 0 0 1 0;
#X connect 0 0 2 0;
#X connect 1 0 4 1;
#X connect 2 0 3 0;
#X connect 3 0 4 0;
#X connect 4 0 5 0;
#X connect 5 0 4 1;
#X connect 4 0 8 0;
#X connect 4 0 6 0;
#X connect 6 0 7 0;
#X connect 7 0 3 0;
#X connect 9 0 10 0;
#X connect 10 0 11 0;
#X connect 10 0 11 1;
#X connect 12 0 0 0;
";

/// A host bang `go` into a counted `until` of `n` steps whose `[f]` x `[+ 1]` counts them, then prints the count.
fn counted(n: u64) -> String {
    format!(
        "#N canvas 0 0 900 700 10;
#X obj 20 20 r go;
#X obj 20 50 t b b;
#X msg 20 80 {n};
#X obj 20 110 until;
#X obj 20 140 f;
#X obj 80 140 + 1;
#X obj 150 110 f;
#X obj 150 140 print count;
#X obj 400 20 osc~ 440;
#X obj 400 60 *~ 0.1;
#X obj 400 100 dac~;
#X connect 0 0 1 0;
#X connect 1 1 2 0;
#X connect 1 0 6 0;
#X connect 2 0 3 0;
#X connect 3 0 4 0;
#X connect 4 0 5 0;
#X connect 5 0 4 1;
#X connect 5 0 6 1;
#X connect 6 0 7 0;
#X connect 8 0 9 0;
#X connect 9 0 10 0;
#X connect 9 0 10 1;
"
    )
}

fn patch(text: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

/// `f` on a thread of `CTL_STACK_BYTES` (a looping `until`'s plan, AGENTS.md 6): its value, or its panic's message.
fn on_ctl_stack<T: Send>(f: impl FnOnce() -> T + Send) -> Result<T, String> {
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(CTL_STACK_BYTES)
            .spawn_scoped(s, f)
            .expect("spawns")
            .join()
            .map_err(|e| {
                e.downcast_ref::<String>()
                    .cloned()
                    .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_default()
            })
    })
}

/// The queue plan of `p` as the driver builds it.
fn queue(p: &Patch) -> QueuePlan {
    ControlPlan::build(&desugar_gui(p))
        .expect("builds")
        .expect("engaged")
        .queue
        .expect("a run-time queue plan")
}

/// Does `body` (through every nested body) hold a `QStmt::Loop`, a `QStmt::CallSelf`?
fn holds(body: &[QStmt], call: bool) -> bool {
    body.iter().any(|s| match s {
        QStmt::Loop { body, .. } => !call || holds(body, call),
        QStmt::CallSelf { .. } => call,
        QStmt::Reentrant { body, .. } => holds(body, call),
        QStmt::If(_, a, b) => holds(a, call) || holds(b, call),
        QStmt::ExtCall { arms, .. } => arms.iter().any(|a| holds(&a.body, call)),
        _ => false,
    })
}

fn plan_holds(q: &QueuePlan, call: bool) -> bool {
    q.targets
        .iter()
        .any(|t| holds(&t.body, call) || t.sbody.as_deref().is_some_and(|b| holds(b, call)))
        || q.procs.iter().any(|p| holds(&p.body, call))
}

/// The run's panic message, checked to be the bound's, and how long the build and run took.
fn stops(r: Result<(), String>, t0: Instant, what: &str) {
    let dt = t0.elapsed();
    let msg = r.expect_err(what);
    assert!(
        msg.contains(REF_RUN_UNBOUNDED),
        "{}: another panic: {}",
        what,
        msg
    );
    // a debug build stops each within seconds; the margin covers a loaded host
    assert!(dt < Duration::from_secs(120), "{}: {:?}", what, dt);
}

/// hvcc mode builds the feedback loop as a `QStmt::Loop` every path of which recurs; the reference run stops it.
#[test]
fn qrunbound_hvcc_feedback_loop_stops_with_the_bound() {
    let t0 = Instant::now();
    let r = on_ctl_stack(|| {
        let q = queue(&patch(FEEDBACK, CompatMode::Hvcc));
        assert!(plan_holds(&q, false), "no loop in the plan");
        q.run(48000.0, 64);
    });
    stops(r, t0, "hvcc feedback");
}

/// The host message `go` with `floats` into [`UNSTOPPED`] in hvcc mode, then one 64-sample block: its prints.
fn unstopped_go(floats: Vec<f32>) -> Result<usize, String> {
    on_ctl_stack(move || {
        let q = queue(&patch(UNSTOPPED, CompatMode::Hvcc));
        assert!(plan_holds(&q, false), "no loop in the plan");
        let ev: Vec<HostEvent> = vec![Ok((hv_hash_str("go"), 0.0, floats)), Err(64)];
        let (prints, rcs) = q.run_host(48000.0, &ev);
        assert_eq!(rcs, vec![1]);
        prints.len()
    })
}

/// hvcc's `until.pd` reads a bang as the count its `[int]` holds (0) and posts its error without a step (the run
/// returns); a count of 1e+30 never ends, as hvcc's `[f]` x `[+ 1]` counter sticks at 2^24 below it: the reference
/// run of that message stops with the bound.
#[test]
fn qrunbound_hvcc_unstopped_until_stops_with_the_bound() {
    assert_eq!(unstopped_go(vec![]), Ok(0), "a bang");
    assert_eq!(unstopped_go(vec![3.0]), Ok(3), "a count of 3");
    let t0 = Instant::now();
    stops(
        unstopped_go(vec![1e30]).map(|_| ()),
        t0,
        "hvcc unstopped until",
    );
}

/// Without the host bang the `until` never runs: the reference run returns.
#[test]
fn qrunbound_hvcc_unstopped_until_without_its_bang_returns() {
    let r = on_ctl_stack(|| queue(&patch(UNSTOPPED, CompatMode::Hvcc)).run(48000.0, 4800));
    assert_eq!(r.expect("returns"), vec![]);
}

/// hvcc mode builds a float sent back into a running `until` at every step as a re-entrant procedure whose nested
/// call never stops; the reference run stops it at [`REF_CALL_DEPTH`] nested calls (before the thread's stack).
#[test]
fn qrunbound_hvcc_endless_reentry_stops_with_the_bound() {
    let t0 = Instant::now();
    let r = on_ctl_stack(|| {
        let q = queue(&patch(REENTERED, CompatMode::Hvcc));
        assert!(plan_holds(&q, true), "no nested call in the plan");
        q.run(48000.0, 64);
    });
    stops(r, t0, "hvcc endless re-entry");
}

/// The pd modes stop the feedback loop at Pd's stack limit in the plan itself: the run returns, Pd's one
/// `stack overflow` post its one print.
#[test]
fn qrunbound_pd_modes_stop_the_feedback_loop_at_pds_stack_limit() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let r = on_ctl_stack(|| queue(&patch(FEEDBACK, mode)).run(48000.0, 64).len());
        assert_eq!(
            r.unwrap_or_else(|e| panic!("{:?}: {}", mode, e)),
            1,
            "{:?}",
            mode
        );
    }
}

// Pd's stack limit (1000 nested outlet calls) is below the bound on nested calls.
const _: () = assert!(REF_CALL_DEPTH > 1000);

/// The pd modes stop the endless re-entry at Pd's stack limit too: the nested calls stay far below the bound.
#[test]
fn qrunbound_pd_modes_stop_the_endless_reentry_at_pds_stack_limit() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let r = on_ctl_stack(|| queue(&patch(REENTERED, mode)).run(48000.0, 64).len());
        assert!(
            r.unwrap_or_else(|e| panic!("{:?}: {}", mode, e)) > 0,
            "{:?}",
            mode
        );
    }
}

/// A counted `until` just under the bound runs to its end in hvcc mode (its count printed), and one step more than
/// the bound stops.
#[test]
fn qrunbound_a_counted_loop_under_the_bound_runs_to_its_end() {
    let run = |n: u64| {
        on_ctl_stack(move || {
            let q = queue(&patch(&counted(n), CompatMode::Hvcc));
            assert!(plan_holds(&q, false), "no loop in the plan");
            let ev: Vec<HostEvent> = vec![Ok((hv_hash_str("go"), 0.0, vec![])), Err(64)];
            q.run_host(48000.0, &ev).0
        })
    };
    let n = REF_LOOP_STEPS - 1;
    let got = run(n).expect("runs to its end");
    assert_eq!(got.len(), 1, "{:?}", got);
    assert_eq!(got[0].2, vec![TVal::F(n as f32)]);
    stops(
        run(REF_LOOP_STEPS + 1).map(|_| ()),
        Instant::now(),
        "past the bound",
    );
}
