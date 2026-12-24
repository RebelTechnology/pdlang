//! The run-time queue's synchronous-loop path on real patches: libs/pd/poly.pd's `pd count` sub-patch in the
//! `crates/pdlang-control/testdata/polycount/` probes, built on the reference machine ([`QueuePlan::run`] /
//! [`QueuePlan::run_host`]).
//!
//! - On every real build the loop path is on but gated to the WIDENED poly counting-loop shape
//!   ([`super::qsim::QSim::send_loop`]), so every `pc223*` probe that reaches the queue builds a queue plan holding
//!   a [`QStmt::Loop`]. A unit test can force the path OFF ([`super::build_queue::LOOPS_TEST`] = `Some(false)`), and
//!   then the queue refuses every such probe with [`super::host::QUEUE_DEPTH_REFUSAL`] (the loop unrolled past
//!   `MAX_DEPTH`), as `pdlang dev queue-diag` reports with
//!   the switch off.
//! - The `*_print` probes' reference-machine trace is their hvcc golden (`*.golden.txt`): `C: 0` .. `C: N-1`
//!   ascending per count. The `sig~` probes end with the last count in the `sig~` cell.
//! - `pc223a`-`d` take the static (load-time) schedule, which never uses the queue: `ControlPlan::build` gives the
//!   same plan, with no queue, whether the switch is at its real default or forced off.
//! - The pending-slot bound (`bounds_loop_refusal`) accepts a loop body that enqueues nothing or re-arms a one-slot delay, and
//!   refuses, by name, one that schedules a delivery no `Clear` of its delay covers.

use super::build_queue::LOOPS_TEST;
use super::hvcc_test::load_patch_file;
use super::*;
use pdlang_front::diag::Diag;

const DIR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../crates/pdlang-control/testdata/polycount/probes"
);

const SR: f64 = 48000.0;

fn read(name: &str, ext: &str) -> String {
    std::fs::read_to_string(format!("{}/{}.{}", DIR, name, ext)).expect("probe file")
}

fn load(name: &str) -> Patch {
    load_patch_file(&format!("{}/{}.pd", DIR, name), &read(name, "pd")).expect("loads")
}

/// `f` on a large-stack thread (as `ControlPlan::build` runs) with the loop override `loops` (`None` = the real
/// default, loop on and gated to the widened shape; `Some(false)` = forced off; `Some(true)` = forced on).
fn with_loops<T: Send>(loops: Option<bool>, f: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(CTL_STACK_BYTES)
            .spawn_scoped(s, move || {
                LOOPS_TEST.with(|c| c.set(loops));
                f()
            })
            .expect("spawns")
            .join()
            .expect("joins")
    })
}

/// The queue plan of probe `name` (hvcc mode, sub-patches flattened as the driver loads them; the class check and
/// `build_queue` as `pdlang dev queue-diag` runs them), with the loop override `loops`.
fn queue(name: &str, loops: Option<bool>) -> Result<QueuePlan, Diag> {
    let p = load(name);
    with_loops(loops, || {
        check_lowered_classes_env(&p, true, true).and_then(|_| build_queue(&p))
    })
}

fn has_loop(q: &QueuePlan) -> bool {
    q.targets.iter().any(|t| super::sim::body_has_loop(&t.body))
}

/// The reference machine's trace as hvcc's golden lines (`[@ ms] label: atoms`).
fn lines(prints: Vec<(u32, String, Vec<TVal>)>) -> Vec<String> {
    prints
        .into_iter()
        .map(|(ts, l, a)| {
            let s: Vec<String> = a
                .iter()
                .map(|x| match x {
                    TVal::Bang => "bang".into(),
                    TVal::F(f) => format!("{}", f),
                    TVal::S(s) => s.clone(),
                })
                .collect();
            format!("[@ {:.3}] {}: {}", ts as f64 * 1000.0 / SR, l, s.join(" "))
        })
        .collect()
}

fn golden(name: &str) -> Vec<String> {
    read(name, "golden.txt")
        .lines()
        .map(|l| l.to_string())
        .collect()
}

/// The probe's host event list (`send NAME DELAY_MS F...` / `process N`, the receiver by name).
fn events(name: &str) -> Vec<HostEvent> {
    let mut v = Vec::new();
    for l in read(name, "events.txt").lines() {
        let t: Vec<&str> = l.split_whitespace().collect();
        match t.first() {
            Some(&"send") => v.push(Ok((
                hv_hash_str(t[1]),
                t[2].parse().unwrap(),
                t[3..].iter().map(|x| x.parse().unwrap()).collect(),
            ))),
            Some(&"process") => v.push(Err(t[1].parse().unwrap())),
            _ => {}
        }
    }
    v
}

const ALL: [&str; 9] = [
    "pc223a_n0_print",
    "pc223b_n1_print",
    "pc223c_n8_print",
    "pc223d_twice_print",
    "pc223e_n8_sig",
    "pc223f_twice_sig",
    "pc223g_n8_both",
    "pc223h_host_print",
    "pc223i_host_sig",
];

#[test]
fn every_probe_is_refused_with_the_switch_off_and_builds_a_loop_by_default() {
    for n in ALL {
        let e = queue(n, Some(false)).expect_err(n);
        assert!(
            e.text().contains(super::host::QUEUE_DEPTH_REFUSAL),
            "{}: {}",
            n,
            e
        );
        let q = queue(n, None).unwrap_or_else(|e| panic!("{}: {}", n, e));
        assert!(has_loop(&q), "{}: no loop in the plan", n);
    }
}

#[test]
fn load_fed_print_probes_trace_their_golden() {
    for n in [
        "pc223a_n0_print",
        "pc223b_n1_print",
        "pc223c_n8_print",
        "pc223d_twice_print",
        "pc223g_n8_both",
    ] {
        let q = queue(n, None).expect(n);
        assert_eq!(lines(q.run(SR, 96)), golden(n), "{}", n);
    }
}

#[test]
fn host_fed_print_probe_traces_its_golden() {
    let n = "pc223h_host_print";
    let q = queue(n, None).expect(n);
    let (prints, rcs) = q.run_host(SR, &events(n));
    assert!(rcs.iter().all(|r| *r == 1), "{:?}", rcs);
    assert_eq!(lines(prints), golden(n));
}

/// The `sig~` cell after the loop: the last count sent (`N - 1`), or unchanged (`0`, its init) when `N` is 0.
#[test]
fn sig_probes_end_with_the_last_count() {
    for (n, want) in [
        ("pc223e_n8_sig", 7.0f32),
        ("pc223f_twice_sig", 7.0),
        ("pc223g_n8_both", 7.0),
    ] {
        let q = queue(n, None).expect(n);
        let [(_, c)] = q.sig_cells[..] else {
            panic!("{}: one sig~ cell", n)
        };
        let (vals, _) = q.run_cell(SR, 4, c);
        assert_eq!(vals, vec![want; 4], "{}", n);
    }
    // Host-fed: 8, then 3, then 0 (prints nothing, leaves 2).
    let n = "pc223i_host_sig";
    let q = queue(n, None).expect(n);
    let [(_, c)] = q.sig_cells[..] else {
        panic!("one sig~ cell")
    };
    let (vals, rcs) = q.run_host_cell(SR, &events("pc223h_host_print"), c);
    assert!(rcs.iter().all(|r| *r == 1), "{:?}", rcs);
    assert_eq!(vals.len(), 3 * 96);
    assert_eq!((vals[0], vals[95]), (7.0, 7.0));
    assert_eq!((vals[96], vals[191]), (2.0, 2.0));
    assert_eq!((vals[192], vals[287]), (2.0, 2.0));
}

/// `pc223a`-`d` take the load-time static schedule (no queue): the switch does not reach it.
#[test]
fn static_schedule_probes_are_unaffected_by_the_switch() {
    for n in [
        "pc223a_n0_print",
        "pc223b_n1_print",
        "pc223c_n8_print",
        "pc223d_twice_print",
    ] {
        let p = load(n);
        let off = with_loops(Some(false), || ControlPlan::build(&p)).expect(n);
        let on = with_loops(None, || ControlPlan::build(&p)).expect(n);
        assert_eq!(off, on, "{}", n);
        assert!(off.expect("engaged").queue.is_none(), "{}", n);
    }
}

/// The counting loop's body schedules nothing, so the pending-slot bound accepts it; the same loop with a delivery
/// scheduled in its body and no `Clear` of its delay before it (a `Sched` per iteration, a run-time number of times)
/// is refused by name, and with the `Clear` (a one-slot re-arm) accepted.
#[test]
fn bounds_accepts_a_loop_that_enqueues_nothing_and_refuses_one_that_does() {
    let q = queue("pc223h_host_print", None).expect("builds");
    for t in &q.targets {
        assert!(super::bounds::bounds_loop_refusal(&t.body).is_none());
    }
    let sched = QStmt::Sched {
        delay: 0,
        target: 1,
        pay: vec![],
    };
    let looped = |arm: Vec<QStmt>| {
        vec![QStmt::Loop {
            carried: vec![0],
            body: vec![QStmt::If(QCond::NonZero(QV::L(0)), arm, vec![])],
        }]
    };
    let rearm = looped(vec![
        QStmt::Clear(0),
        sched.clone(),
        QStmt::Recur(vec![QV::L(0)]),
    ]);
    assert!(super::bounds::bounds_loop_refusal(&rearm).is_none());
    let body = looped(vec![sched, QStmt::Recur(vec![QV::L(0)])]);
    let e = super::bounds::bounds_loop_refusal(&body).expect("refused");
    assert!(
        e.text()
            .contains("how many messages each `delay`, `pipe` or `metro` keeps pending"),
        "{}",
        e
    );
    // Nested inside an `If` arm, the loop is still found.
    let nested = vec![QStmt::If(QCond::NonZero(QV::L(1)), body, vec![])];
    assert!(super::bounds::bounds_loop_refusal(&nested).is_some());
}

/// The cells a loop writes (the counting loop stores its `f`, `<` and `spigot` cells) are listed for the timing rules,
/// which read them as unknown (`loopcells_tests.rs`); a loop whose body schedules a delivery is marked timed, which
/// the timing rules refuse by name when one is consulted; one that writes nothing lists no cell.
#[test]
fn timing_rules_list_the_cells_a_loop_writes() {
    let q = queue("pc223h_host_print", None).expect("builds");
    let lw = super::bounds::loop_writes(&q.targets);
    assert!(!lw.cells().is_empty(), "the counting loop writes cells");
    assert!(!lw.timed, "{:?}", lw);
    let sched = QTarget {
        body: vec![QStmt::Loop {
            carried: vec![],
            body: vec![QStmt::Clear(0)],
        }],
        ..QTarget::default()
    };
    assert!(super::bounds::loop_writes(&[sched]).timed);
    let e = super::sim::loop_analysis_refusal(super::bounds::TIMING_RULES);
    assert!(
        e.text()
            .contains("when the messages each `delay`, `pipe` or `metro` keeps pending come out"),
        "{}",
        e
    );
    let print_only = QTarget {
        body: vec![QStmt::Loop {
            carried: vec![],
            body: vec![QStmt::Print {
                label: "C".into(),
                atoms: vec![],
            }],
        }],
        ..QTarget::default()
    };
    let lw = super::bounds::loop_writes(&[print_only]);
    assert!(lw.cells().is_empty() && !lw.timed, "{:?}", lw);
}
