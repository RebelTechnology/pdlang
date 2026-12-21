//! The pending-slot bound's one-slot rule ([`super::bounds_loop_refusal`], `loop_body_queues`, [`super::slot_walk`]):
//! a [`QStmt::Loop`] body is accepted when every iteration leaves at most one message of each delay it schedules
//! pending (a `Sched` covered by a `Clear` of its delay earlier in the same iteration) and its other timing
//! statements only replace a cell's state; a `pipe`-like `Sched`, a `Flush`, a `Call` and an `ExtCall` are refused.
//! The real loop is hvcc's `poly` voice search (`libs/pd/poly.pd`'s `pd count`) in the `tests/patches/msgloop/`
//! probes, whose body re-arms a `delay` (`msgloop-poly`) or sets a `line~` (`msgloop-polyline`).
use super::super::hvcc_test::load_patch_file;
use super::super::*;
use super::{bounds_loop_refusal, slot_walk, touches_delay};
use pdlang_front::diag::Diag;

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/patches/msgloop");

/// The hvcc-mode queue plan of probe `name` (`build_queue` as `pdlang dev queue-diag` runs it), on a thread of
/// `CTL_STACK_BYTES`.
fn queue(name: &str) -> Result<QueuePlan, Diag> {
    let path = format!("{}/{}.pd", DIR, name);
    let text = std::fs::read_to_string(&path).expect("probe file");
    let p = load_patch_file(&path, &text).expect("loads");
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(CTL_STACK_BYTES)
            .spawn_scoped(s, || {
                check_lowered_classes_env(&p, true, true).and_then(|_| build_queue(&p))
            })
            .expect("spawns")
            .join()
            .expect("joins")
    })
}

fn sched(d: u32) -> QStmt {
    QStmt::Sched {
        delay: d,
        target: 1,
        pay: vec![],
    }
}

/// A body holding one counting loop whose iteration runs `stmts` and then recurs (inside an `If`, as the real
/// counting loop does).
fn looped(stmts: Vec<QStmt>) -> Vec<QStmt> {
    let mut then = stmts;
    then.push(QStmt::Recur(vec![QV::L(0)]));
    vec![QStmt::Loop {
        carried: vec![0],
        body: vec![QStmt::If(QCond::NonZero(QV::L(0)), then, vec![])],
    }]
}

fn accepted(stmts: Vec<QStmt>) -> bool {
    bounds_loop_refusal(&looped(stmts)).is_none()
}

/// The statements of the one-slot list, each alone and together, with synchronous ones: accepted.
#[test]
fn one_slot_statements_are_accepted_in_a_loop() {
    let rearm = vec![QStmt::Clear(0), sched(0)];
    let line_set = QStmt::LineSet {
        cell: CellId::new(3),
        v: QV::L(0),
        ms: Some(QV::K(20.0)),
    };
    let cases: Vec<Vec<QStmt>> = vec![
        // A `delay` / `metro` re-arm, with its period set first (a float into `delay`'s left inlet).
        rearm.clone(),
        vec![
            QStmt::SetMs {
                delay: 0,
                ms: QV::L(0),
            },
            QStmt::Clear(0),
            sched(0),
        ],
        vec![
            QStmt::SetSamples {
                delay: 0,
                v: QV::K(64.0),
            },
            QStmt::Clear(0),
            sched(0),
        ],
        // A `stop` alone, and a re-arm twice in one iteration (each covered by its own clear).
        vec![QStmt::Clear(0)],
        vec![QStmt::Clear(0), sched(0), QStmt::Clear(0), sched(0)],
        // Two delays, each re-armed.
        vec![QStmt::Clear(0), QStmt::Clear(1), sched(1), sched(0)],
        // A re-arm in one arm of a branch, nothing in the other.
        vec![QStmt::If(QCond::NonZero(QV::L(1)), rearm.clone(), vec![])],
        // The clear before a branch covers a schedule in either arm.
        vec![
            QStmt::Clear(0),
            QStmt::If(QCond::NonZero(QV::L(1)), vec![sched(0)], vec![sched(0)]),
        ],
        // A control `line~`'s ramp and stop, a pd-mode `timer`, a pd-mode `line`'s state and grain tick.
        vec![line_set.clone(), QStmt::LineStop(CellId::new(3))],
        vec![QStmt::PdTimerSet(CellId::new(5))],
        vec![
            QStmt::PdLineRamp {
                cell: CellId::new(7),
                f: QV::L(0),
            },
            QStmt::PdLineInv(CellId::new(7)),
            QStmt::Clear(2),
            sched(2),
        ],
        vec![QStmt::PdLineStop(CellId::new(7)), QStmt::Clear(2)],
        // With synchronous statements around them.
        vec![
            QStmt::Let(1, QE::Load(CellId::new(0))),
            QStmt::Store(CellId::new(0), QV::L(1)),
            QStmt::Print {
                label: "voice".into(),
                atoms: vec![QAtom::F(QV::L(1))],
            },
            QStmt::Clear(0),
            sched(0),
            line_set,
        ],
    ];
    for (i, c) in cases.into_iter().enumerate() {
        assert!(accepted(c.clone()), "case {}: {:?}", i, c);
    }
}

/// A schedule no clear of its delay covers in the same iteration, and the statements the rule does not walk: refused,
/// with the pending-slot bound's text.
#[test]
fn many_slot_statements_are_refused_in_a_loop() {
    let ext = QStmt::ExtCall {
        inst: 0,
        method: 0,
        args: vec![],
        syms: vec![],
        arms: vec![],
    };
    let cases: Vec<Vec<QStmt>> = vec![
        // A `pipe` (or a raw `__delay`): one more message per iteration.
        vec![sched(0)],
        vec![sched(0), QStmt::Clear(0)],
        // Two schedules after one clear: two pending, then two more each time round.
        vec![QStmt::Clear(0), sched(0), sched(0)],
        // A clear of another delay covers nothing.
        vec![QStmt::Clear(1), sched(0)],
        // A clear in one arm only.
        vec![
            QStmt::If(QCond::NonZero(QV::L(1)), vec![QStmt::Clear(0)], vec![]),
            sched(0),
        ],
        // A flush, a call, an external's call.
        vec![QStmt::Flush(0)],
        vec![QStmt::Call {
            proc: 0,
            args: vec![],
        }],
        vec![ext],
    ];
    for (i, c) in cases.into_iter().enumerate() {
        let e = bounds_loop_refusal(&looped(c.clone()));
        let e = e.unwrap_or_else(|| panic!("case {} accepted: {:?}", i, c));
        assert!(
            e.text()
                .contains("how many messages each `delay`, `pipe` or `metro` keeps pending"),
            "{}",
            e
        );
    }
}

/// The schedules before a loop never cover one inside it, and a nested loop covers its own: the clear must be in the
/// same iteration.
#[test]
fn a_clear_covers_only_its_own_iteration() {
    // A clear before the loop: the second iteration schedules on top of the first.
    let mut b = vec![QStmt::Clear(0)];
    b.extend(looped(vec![sched(0)]));
    assert!(bounds_loop_refusal(&b).is_some());
    // A nested loop: refused when its own iteration does not clear, even if the outer one did.
    let inner_bare = looped(vec![sched(0)]);
    let mut outer = vec![QStmt::Clear(0)];
    outer.extend(inner_bare);
    assert!(bounds_loop_refusal(&looped(outer)).is_some());
    let inner_rearm = looped(vec![QStmt::Clear(0), sched(0)]);
    assert!(bounds_loop_refusal(&looped(inner_rearm.clone())).is_none());
    // After a nested loop (which may run zero times) the state is clear only if it was clear before and the nested
    // body ends clear: a schedule after a nested re-arm adds a second message, after a nested re-arm and stop it is
    // covered by the outer clear, and without that clear it is not.
    let mut two = vec![QStmt::Clear(0)];
    two.extend(inner_rearm);
    two.push(sched(0));
    assert!(bounds_loop_refusal(&looped(two)).is_some());
    let inner_stop = looped(vec![QStmt::Clear(0), sched(0), QStmt::Clear(0)]);
    let mut covered = vec![QStmt::Clear(0)];
    covered.extend(inner_stop.clone());
    covered.push(sched(0));
    assert!(bounds_loop_refusal(&looped(covered)).is_none());
    let mut uncovered = inner_stop;
    uncovered.push(sched(0));
    assert!(bounds_loop_refusal(&looped(uncovered)).is_some());
}

/// The walk itself: the state at the end, and `None` at the first uncovered schedule.
#[test]
fn slot_walk_states() {
    assert_eq!(slot_walk(&[], 0, false), Some(false));
    assert_eq!(slot_walk(&[QStmt::Clear(0)], 0, false), Some(true));
    assert_eq!(
        slot_walk(&[QStmt::Clear(0), sched(0)], 0, false),
        Some(false)
    );
    assert_eq!(slot_walk(&[sched(0)], 0, true), Some(false));
    assert_eq!(slot_walk(&[sched(0)], 0, false), None);
    // Another delay's statements leave `d`'s state alone.
    assert_eq!(slot_walk(&[sched(1), QStmt::Clear(1)], 0, true), Some(true));
    // A branch is clear at its end only if both arms are.
    let br = QStmt::If(QCond::NonZero(QV::L(0)), vec![QStmt::Clear(0)], vec![]);
    assert_eq!(slot_walk(std::slice::from_ref(&br), 0, false), Some(false));
    assert_eq!(slot_walk(&[br], 0, true), Some(true));
}

/// The flush check sees a schedule inside a loop body.
#[test]
fn touches_delay_walks_a_loop_body() {
    let b = looped(vec![QStmt::Clear(0), sched(0)]);
    assert!(touches_delay(&[], &b, 0, 0));
    assert!(!touches_delay(&[], &b, 1, 0));
}

/// hvcc's `poly` voice search builds in hvcc mode under the one-slot rule: its loop body re-arms the `[del 5]` the
/// voices reach (`msgloop-poly`), sets the voices' `line~` (`msgloop-polyline`) or only prints
/// (`msgloop-polybare`).
#[test]
fn poly_voice_search_builds_in_hvcc_mode() {
    fn find<'a>(b: &'a [QStmt], f: &dyn Fn(&QStmt) -> bool, in_loop: bool) -> bool {
        b.iter().any(|s| {
            (in_loop && f(s))
                || match s {
                    QStmt::Loop { body, .. } => find(body, f, true),
                    QStmt::If(_, a, c) => find(a, f, in_loop) || find(c, f, in_loop),
                    _ => false,
                }
        })
    }
    let is_sched = |s: &QStmt| matches!(s, QStmt::Sched { .. });
    let is_line = |s: &QStmt| matches!(s, QStmt::LineSet { .. });
    for (name, want) in [
        ("msgloop-poly", Some(&is_sched as &dyn Fn(&QStmt) -> bool)),
        (
            "msgloop-polyline",
            Some(&is_line as &dyn Fn(&QStmt) -> bool),
        ),
        ("msgloop-polybare", None),
    ] {
        let q = queue(name).unwrap_or_else(|e| panic!("{}: {}", name, e));
        let any_loop = q.targets.iter().any(|t| find(&t.body, &|_| true, false));
        assert!(any_loop, "{}: no loop", name);
        if let Some(f) = want {
            assert!(
                q.targets.iter().any(|t| find(&t.body, f, false)),
                "{}",
                name
            );
        }
        for t in &q.targets {
            assert!(bounds_loop_refusal(&t.body).is_none(), "{}", name);
        }
    }
}

/// The pending-slot fixed point's walk counts a re-arm inside a loop body: one message pending after the loop (as
/// after one iteration), on top of nothing, and the larger of that and what was pending when the loop may not run.
#[test]
fn pend_walk_counts_a_loop_body_once() {
    let walk = |body: &[QStmt], st0: u32| {
        let mut st = vec![st0];
        let mut hi = vec![st0];
        super::super::qsim::pend_walk_cap(&[], body, &mut st, &mut hi, 0, 64).expect("walks");
        (st[0], hi[0])
    };
    let rearm = looped(vec![QStmt::Clear(0), sched(0)]);
    assert_eq!(walk(&rearm, 0), (1, 1));
    assert_eq!(walk(&rearm, 3), (3, 3));
    // A schedule after the loop adds to what the loop left.
    let mut then = rearm;
    then.push(sched(0));
    assert_eq!(walk(&then, 0), (2, 2));
}
