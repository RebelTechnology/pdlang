//! The run-time queue's bounded tail-recursive LOOP statement
//! at the PLAN level (no IR). poly.pd's `pd count` through a `spigot` runs as hvcc's C recursion, output 0 .. N-1
//! ascending; the queue models it as a [`QStmt::Loop`] carrying the count as a message float, with the body
//! re-entering itself through a [`QStmt::Recur`] in tail position (inside the `spigot`'s `If` then-arm). These tests
//! build the plan and the sends by hand and run the reference machine ([`QMachine`] via [`QueuePlan::run`]):
//!
//! - loop counts N = 0, 1, 8 give `C: 0` .. `C: N-1` ascending (the counting loop's output);
//! - a `Recur` nested in an `If` then-arm is accepted ([`body_tail_recur_ok`]);
//! - a NON-tail recursion (a statement after the recursive send on its path) is refused with
//!   [`super::host::QUEUE_LOOP_REFUSAL`];
//! - each flat-body analysis of work point 3 (t4, timed, range, pipebound, rule_t) refuses a plan body holding a
//!   `Loop` with its own named message (test-only: no real plan reaches them with a loop), and the pending-slot
//!   bound (bounds) refuses, by name, a loop whose body schedules a delivery no `Clear` of its delay covers, and
//!   accepts one that enqueues nothing or re-arms a one-slot delay (`bounds_slot_tests.rs`).
//!
//! The real `poly` / `pc223*` patches reach the loop machinery only for the WIDENED counting-loop shape in a real
//! build ([`QSim::send_loop`] / [`QSim::allow_loops`], on by default); their refusals with the loop forced off and
//! the loop built by default are checked by qloop_real_tests.rs, and `poly` staying refused by poly_tests.rs.

use crate::control::qsim::body_tail_recur_ok;
use crate::control::*;

/// A loadbang-only plan whose target 0 body is `body` with `nlocals` locals, one state cell slack.
fn plan_with_locals(body: Vec<QStmt>, nlocals: u32) -> QueuePlan {
    QueuePlan {
        targets: vec![QTarget {
            delay: None,
            body,
            nlocals,
            ..QTarget::default()
        }],
        capacity: 1,
        ..QueuePlan::default()
    }
}

/// A loadbang-only plan whose target 0 body is `body` (no locals used).
fn plan_with(body: Vec<QStmt>) -> QueuePlan {
    plan_with_locals(body, 0)
}

/// The counting loop as poly.pd's `pd count` runs it: carry `i` (local 0) and `n` (local 1), start `i = 0`, and
/// while `i < n` print `C: i` then recur with `i + 1` (the recursion sits in the `spigot`'s `If` then-arm, tail
/// position). Falls out when `i >= n`. Output: `C: 0` .. `C: n-1` ascending.
fn count_loop_body(n: f32) -> Vec<QStmt> {
    // local 0 = i, local 1 = n, local 2 = (i < n), local 3 = i + 1.
    vec![
        QStmt::Let(0, QE::Bin(BinOp::Add, QV::K(0.0), QV::K(0.0))), // i = 0
        QStmt::Let(1, QE::Bin(BinOp::Add, QV::K(n), QV::K(0.0))),   // n
        QStmt::Loop {
            carried: vec![0, 1],
            body: vec![
                QStmt::Let(2, QE::Bin(BinOp::Lt, QV::L(0), QV::L(1))),
                QStmt::If(
                    QCond::NonZero(QV::L(2)),
                    vec![
                        QStmt::Print {
                            label: "C".into(),
                            atoms: vec![QAtom::F(QV::L(0))],
                        },
                        QStmt::Let(3, QE::Bin(BinOp::Add, QV::L(0), QV::K(1.0))),
                        QStmt::Recur(vec![QV::L(3), QV::L(1)]),
                    ],
                    vec![],
                ),
            ],
        },
    ]
}

/// The `C: k` floats the reference machine printed, in order.
fn counts(q: &QueuePlan) -> Vec<f32> {
    q.run(48000.0, 1)
        .into_iter()
        .filter(|(_, l, _)| l == "C")
        .map(|(_, _, v)| match v.as_slice() {
            [TVal::F(x)] => *x,
            other => panic!("unexpected C atoms: {:?}", other),
        })
        .collect()
}

#[test]
fn loop_counts_0_1_8_ascending() {
    for n in [0u32, 1, 8] {
        let q = plan_with_locals(count_loop_body(n as f32), 4);
        let got = counts(&q);
        let want: Vec<f32> = (0..n).map(|k| k as f32).collect();
        assert_eq!(got, want, "N = {}", n);
    }
}

#[test]
fn recur_through_a_nested_if_is_accepted() {
    // The `spigot` is an `If`; the recursion sits in its then-arm, the last statement on its path. Tail-ok.
    let body = vec![QStmt::If(
        QCond::NonZero(QV::L(2)),
        vec![
            QStmt::Print {
                label: "C".into(),
                atoms: vec![QAtom::F(QV::L(0))],
            },
            QStmt::Recur(vec![QV::L(3), QV::L(1)]),
        ],
        vec![],
    )];
    assert!(body_tail_recur_ok(&body));
    // Doubly nested (an `If` inside the then-arm) is still tail-ok when the `Recur` ends every path.
    let nested = vec![QStmt::If(
        QCond::NonZero(QV::L(2)),
        vec![QStmt::If(
            QCond::NonZero(QV::L(4)),
            vec![QStmt::Recur(vec![QV::L(3)])],
            vec![QStmt::Recur(vec![QV::L(5)])],
        )],
        vec![],
    )];
    assert!(body_tail_recur_ok(&nested));
}

#[test]
fn a_non_tail_recursion_is_refused() {
    // A statement runs AFTER the recursive send on its path: hvcc's C recursion would run it after the call
    // returns, which a bounded loop cannot reproduce. `body_tail_recur_ok` rejects it and the queue keeps refusing
    // with the size refusal (its text is unchanged).

    // (a) a statement after the Recur in the same sequence.
    let after_in_seq = vec![
        QStmt::Recur(vec![QV::L(0)]),
        QStmt::Store(CellId::new(0), QV::K(1.0)),
    ];
    assert!(!body_tail_recur_ok(&after_in_seq));

    // (b) an `If` whose arm recurs is not the last statement of its sequence (a store runs after the spigot).
    let if_not_last = vec![
        QStmt::If(
            QCond::NonZero(QV::L(2)),
            vec![QStmt::Recur(vec![QV::L(0)])],
            vec![],
        ),
        QStmt::Store(CellId::new(0), QV::K(1.0)),
    ];
    assert!(!body_tail_recur_ok(&if_not_last));

    // The refusal the queue raises for such a loop names it as a loop, not a size.
    let t = super::host::QUEUE_LOOP_REFUSAL;
    assert!(
        t.contains("run-time control queue")
            && t.contains("synchronous message loop")
            && t.contains("before its last step"),
        "{}",
        t
    );
}

// ---- work point 3: each flat-body analysis refuses a plan holding a Loop, naming itself -------------------------

/// A minimal body holding a `Loop` (its body need not be a real counting loop for the refusal test).
fn body_with_loop() -> Vec<QStmt> {
    vec![QStmt::Loop {
        carried: vec![0],
        body: vec![QStmt::Recur(vec![QV::L(0)])],
    }]
}

#[test]
fn bounds_refuses_a_loop_that_enqueues_naming_itself() {
    // A loop body that schedules a delivery no `Clear` of its delay covers adds one per iteration, with no finite
    // pending bound: refused by name.
    let b = vec![QStmt::Loop {
        carried: vec![0],
        body: vec![
            QStmt::Sched {
                delay: 0,
                target: 1,
                pay: vec![],
            },
            QStmt::Recur(vec![QV::L(0)]),
        ],
    }];
    let e = super::bounds::bounds_loop_refusal(&b).expect("bounds refuses a loop");
    assert!(
        e.text()
            .contains("how many messages each `delay`, `pipe` or `metro` keeps pending"),
        "{}",
        e
    );
    assert!(
        e.text().contains("a counted loop's body sends into a box"),
        "{}",
        e
    );
    // The same schedule after a `Clear` of its delay (a one-slot re-arm) is accepted.
    let rearm = vec![QStmt::Loop {
        carried: vec![0],
        body: vec![
            QStmt::Clear(0),
            QStmt::Sched {
                delay: 0,
                target: 1,
                pay: vec![],
            },
            QStmt::Recur(vec![QV::L(0)]),
        ],
    }];
    assert!(super::bounds::bounds_loop_refusal(&rearm).is_none());
    // A loop that enqueues nothing, and a loop-free body, are accepted (no refusal).
    assert!(super::bounds::bounds_loop_refusal(&body_with_loop()).is_none());
    assert!(
        super::bounds::bounds_loop_refusal(&[QStmt::Store(CellId::new(0), QV::K(0.0))]).is_none()
    );
}

#[test]
fn t4_refuses_a_loop_naming_itself() {
    let e = super::t4::t4_loop_refusal(&body_with_loop()).expect("T4 refuses a loop");
    assert!(
        e.text()
            .contains("how many messages a counter that is reset lets through"),
        "{}",
        e
    );
    assert!(super::t4::t4_loop_refusal(&[]).is_none());
}

#[test]
fn timed_refuses_a_loop_naming_itself() {
    let e = super::timed::timed_loop_refusal(&body_with_loop()).expect("TIMED refuses a loop");
    assert!(
        e.text()
            .contains("the times of the messages a patch with no run-time input sends"),
        "{}",
        e
    );
    assert!(super::timed::timed_loop_refusal(&[]).is_none());
}

#[test]
fn range_refuses_a_loop_naming_itself() {
    let e = super::range::range_loop_refusal(&body_with_loop()).expect("Rule I refuses a loop");
    assert!(
        e.text()
            .contains("the range of each value from the host parameters' declared ranges"),
        "{}",
        e
    );
    assert!(super::range::range_loop_refusal(&[]).is_none());
}

#[test]
fn pipebound_refuses_a_loop_naming_itself() {
    let e = super::pipebound::pipebound_loop_refusal(&body_with_loop())
        .expect("pipe bound refuses a loop");
    assert!(
        e.text()
            .contains("how many messages each `pipe` keeps pending"),
        "{}",
        e
    );
    assert!(super::pipebound::pipebound_loop_refusal(&[]).is_none());
}

#[test]
fn rule_t_refuses_a_loop_naming_itself() {
    let e = super::rule_t::rule_t_loop_refusal(&body_with_loop()).expect("Rule T refuses a loop");
    assert!(
        e.text().contains("how long a restarted `delay` waits"),
        "{}",
        e
    );
    assert!(super::rule_t::rule_t_loop_refusal(&[]).is_none());
}

// ---- work point 3: the structural transforms REASON over a loop (they do not refuse) ---------------------------

#[test]
fn qsize_counts_a_loop_as_one_plus_its_body() {
    // `Loop` = 1 + its body ([`QStmt::Recur`] counts 1): here 1 + 1 = 2.
    let n = super::build_queue::qsize(&body_with_loop());
    assert_eq!(n, 2);
}

/// The reference machine sees a `Loop` whose body does not recur run its body exactly once (a path that falls out).
#[test]
fn a_loop_whose_body_never_recurs_runs_once() {
    let body = vec![QStmt::Loop {
        carried: vec![],
        body: vec![QStmt::Print {
            label: "C".into(),
            atoms: vec![QAtom::F(QV::K(42.0))],
        }],
    }];
    let q = plan_with(body);
    assert_eq!(counts(&q), vec![42.0]);
}
