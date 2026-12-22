//! The timing rules over a plan whose loops write cells ([`super::loop_writes`], [`super::loop_cells_unknown`],
//! `build_queue::bq_loop_cell_refusal`; docs/DESIGN-control-runtime.md section 100.3, shape E): the cells a
//! [`QStmt::Loop`] body writes are unknown to the rules, so a delay whose bound reads none of them is bounded as
//! without the loop, and one whose bound reads one is refused naming the box whose state the loop changes and the
//! delay's box. A loop body with a timed statement is still not reasoned over.
//!
//! The patches are pd-mode `until` loops (an `[8(` into `until` -> `i` / `+ 1`) beside a `[loadbang]` -> `[metro 10]`
//! that sends a `[0(` into a `[pipe]` and bangs an `[f]` into the pipe's delay-time inlet. In `READ` the loop's count
//! is also stored into that `[f]` (its right inlet), so the time of the pipe's messages depends on a cell the loop
//! writes; in `FREE` it is not. The suite rows `msgloop-until8-*` (`tests/patches/msgloop/msgloop-until8.pd`, the
//! shape with a `[tabwrite]` of `[random 2]` per step as PolySequer's) render a loop beside a capped pipe.
use super::super::*;
use super::{loop_cells_unknown, loop_writes, LOOP_CELL_REFUSAL};
use crate::pdparse::CompatMode;
use pdlang_front::diag::Diag;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// Objects: 0 `r go`, 1 `8(`, 2 `until`, 3 `i`, 4 `+ 1`, 5 `f`, 6 `loadbang`, 7 `metro 10`, 8 `t b b`, 9 `0(`,
/// 10 `pipe`, 11 `print pipe`; the wire `3 0 5 1` stores the count into `[f]`.
const READ: &str = "#N canvas 0 0 900 700 10;
#X obj 20 20 r go;
#X msg 20 60 8;
#X obj 20 100 until;
#X obj 20 140 i;
#X obj 80 140 + 1;
#X obj 200 140 f;
#X obj 300 20 loadbang;
#X obj 300 60 metro 10;
#X obj 300 100 t b b;
#X msg 300 140 0;
#X obj 300 180 pipe;
#X obj 300 220 print pipe;
#X connect 0 0 1 0;
#X connect 1 0 2 0;
#X connect 2 0 3 0;
#X connect 3 0 4 0;
#X connect 4 0 3 1;
#X connect 3 0 5 1;
#X connect 6 0 7 0;
#X connect 7 0 8 0;
#X connect 8 1 5 0;
#X connect 5 0 10 1;
#X connect 8 0 9 0;
#X connect 9 0 10 0;
#X connect 10 0 11 0;
";

/// `READ` without the wire from the loop's count into `[f]`.
fn free() -> String {
    READ.replace("#X connect 3 0 5 1;\n", "")
}

fn patch(text: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

/// The queue plan of `p` (`ControlPlan::build` as the driver runs it, every plain receive a host input), on a thread
/// of `CTL_STACK_BYTES`.
fn queue(p: &Patch) -> Result<QueuePlan, Diag> {
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(CTL_STACK_BYTES)
            .spawn_scoped(s, || {
                ControlPlan::build(&desugar_gui(p))
                    .map(|c| c.expect("engaged").queue.expect("a run-time queue plan"))
            })
            .expect("spawns")
            .join()
            .expect("joins")
    })
}

fn has_loop(q: &QueuePlan) -> bool {
    q.targets
        .iter()
        .any(|t| super::super::sim::body_has_loop(&t.body))
}

/// The pipe's bound is read from a cell no loop writes: a timing rule bounds it as without the loop (a proven pool,
/// not the capped one), and the plan holds the loop.
#[test]
fn a_loop_whose_cells_no_rule_reads_is_accepted() {
    for mode in PD_MODES {
        let q = queue(&patch(&free(), mode)).expect("builds");
        assert!(has_loop(&q), "{:?}: the until is a loop", mode);
        let pipe = q
            .delays
            .iter()
            .find(|d| d.origin == NodeId::new(10))
            .expect("the pipe");
        assert!(pipe.capped.is_none(), "{:?}: {:?}", mode, pipe);
        assert!(pipe.bound <= 8, "{:?}: bound {}", mode, pipe.bound);
    }
}

/// The pipe's delay time is `[f]`'s cell, which the loop writes each time round: refused, naming `[f]` and the pipe.
#[test]
fn a_loop_whose_written_cell_a_rule_reads_is_refused_by_name() {
    for mode in PD_MODES {
        let e = queue(&patch(READ, mode)).expect_err("refused");
        let want = format!(
            "`f` (node 5): {}",
            LOOP_CELL_REFUSAL.replace("{}", "`pipe` (node 10)")
        );
        assert!(e.text().contains(&want), "{:?}: {}", mode, e);
        assert!(
            !e.text().contains(".rs`"),
            "{:?}: names no source file: {}",
            mode,
            e
        );
    }
}

/// The cells each kind of write puts in a loop's list (a table's whole span; a `random` draw's state), nested loops
/// in their outer one's, and the statements that mark the loop timed.
#[test]
fn loop_writes_lists_every_written_cell() {
    let t = |body: Vec<QStmt>| QTarget {
        body,
        ..QTarget::default()
    };
    let looped = |b: Vec<QStmt>| QStmt::Loop {
        carried: vec![0],
        body: vec![QStmt::If(QCond::NonZero(QV::L(0)), b, vec![])],
    };
    let writes = vec![
        QStmt::Store(CellId::new(1), QV::K(0.0)),
        QStmt::StoreAt {
            base: CellId::new(10),
            len: 3,
            idx: QV::L(0),
            v: QV::K(1.0),
        },
        QStmt::Fill {
            base: CellId::new(20),
            len: 2,
            v: QV::K(0.0),
        },
        QStmt::Normalize {
            base: CellId::new(22),
            len: 2,
            f: QV::K(1.0),
        },
        QStmt::SetBits {
            cell: CellId::new(2),
            bits: 7,
        },
        QStmt::PdSeed {
            cell: CellId::new(3),
            f: QV::L(0),
        },
        QStmt::HvPhase {
            cell: CellId::new(4),
            f: QV::L(0),
        },
        QStmt::SetInc {
            cell: CellId::new(5),
            f: QV::L(0),
        },
        QStmt::Let(7, QE::PdRand(CellId::new(6))),
        QStmt::Let(8, QE::Load(CellId::new(30))),
        QStmt::Print {
            label: "p".into(),
            atoms: vec![],
        },
        looped(vec![QStmt::Store(CellId::new(31), QV::K(0.0))]),
        QStmt::Recur(vec![QV::L(0)]),
    ];
    let lw = loop_writes(&[t(vec![
        QStmt::Store(CellId::new(40), QV::K(0.0)),
        looped(writes),
        QStmt::If(
            QCond::NonZero(QV::L(9)),
            vec![looped(vec![QStmt::Let(1, QE::Rand(CellId::new(41)))])],
            vec![],
        ),
    ])]);
    assert_eq!(
        lw.loops,
        vec![
            vec![
                CellId::new(1),
                CellId::new(2),
                CellId::new(3),
                CellId::new(4),
                CellId::new(5),
                CellId::new(6),
                CellId::new(10),
                CellId::new(11),
                CellId::new(12),
                CellId::new(20),
                CellId::new(21),
                CellId::new(22),
                CellId::new(23),
                CellId::new(31)
            ],
            vec![CellId::new(41)]
        ]
    );
    assert!(!lw.timed);
    assert!(
        !lw.cells().contains(&CellId::new(40)),
        "a store outside a loop"
    );
    for s in [
        QStmt::Sched {
            delay: 0,
            target: 1,
            pay: vec![],
        },
        QStmt::Clear(0),
        QStmt::SetMs {
            delay: 0,
            ms: QV::K(5.0),
        },
        QStmt::LineStop(CellId::new(3)),
        QStmt::PdTimerSet(CellId::new(3)),
    ] {
        assert!(
            loop_writes(&[t(vec![looped(vec![s.clone()])])]).timed,
            "{:?}",
            s
        );
    }
    // A timed statement outside a loop does not mark the plan.
    assert!(!loop_writes(&[t(vec![QStmt::Clear(0)])]).timed);
}

/// The copy the rules read: a `Let` reading a written cell (directly, a table span over it, a `random` on its state)
/// loads the unknown cell, a `Let` of another cell is kept, inside `If` arms too, and a loop's carried locals are
/// loaded from the unknown cell after it.
#[test]
fn reads_of_written_cells_are_unknown_in_the_rules_copy() {
    let w: HashSet<CellId> = [1, 11].map(CellId::new).into_iter().collect();
    let fresh = 99;
    let body = vec![
        QStmt::Let(0, QE::Load(CellId::new(1))),
        QStmt::Let(1, QE::Load(CellId::new(2))),
        QStmt::If(
            QCond::NonZero(QV::L(1)),
            vec![QStmt::Let(2, QE::CellAt(CellId::new(10), 4, QV::L(0)))],
            vec![QStmt::Let(3, QE::CellAt(CellId::new(12), 4, QV::L(0)))],
        ),
        QStmt::Let(4, QE::Rand(CellId::new(1))),
        QStmt::Loop {
            carried: vec![5],
            body: vec![QStmt::Let(6, QE::Load(CellId::new(1)))],
        },
        QStmt::Store(CellId::new(1), QV::L(5)),
    ];
    let t = QTarget {
        body,
        ..QTarget::default()
    };
    let u = loop_cells_unknown(&[t], &w, CellId::new(fresh));
    let unk = |l| QStmt::Let(l, QE::Load(CellId::new(fresh)));
    assert_eq!(
        u[0].body,
        vec![
            unk(0),
            QStmt::Let(1, QE::Load(CellId::new(2))),
            QStmt::If(
                QCond::NonZero(QV::L(1)),
                vec![unk(2)],
                vec![QStmt::Let(3, QE::CellAt(CellId::new(12), 4, QV::L(0)))],
            ),
            unk(4),
            QStmt::Loop {
                carried: vec![5],
                body: vec![unk(6)],
            },
            unk(5),
            QStmt::Store(CellId::new(1), QV::L(5)),
        ]
    );
}

/// The suite row's patch (shape E beside a metro-fed `[pipe 35]`) builds in both pd modes with its loop; its pipe
/// keeps the capped pool it has without the loop (a host `ck` restarts the metro, so no rule bounds the pipe).
#[test]
fn the_until8_row_builds_in_the_pd_modes() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/patches/msgloop/msgloop-until8.pd"
    );
    let text = std::fs::read_to_string(path).expect("the row's patch");
    for mode in PD_MODES {
        let q = queue(&patch(&text, mode)).expect("builds");
        assert!(has_loop(&q), "{:?}", mode);
        let without = text.replace("#X connect 0 0 1 0;\n", "");
        let q0 = queue(&patch(&without, mode)).expect("builds without the loop");
        assert_eq!(
            q.delays
                .iter()
                .map(|d| d.capped.is_some())
                .collect::<Vec<_>>(),
            q0.delays
                .iter()
                .map(|d| d.capped.is_some())
                .collect::<Vec<_>>(),
            "{:?}",
            mode
        );
    }
}
