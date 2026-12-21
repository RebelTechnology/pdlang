//! The queue loop (`QStmt::Loop` / `QStmt::Recur`) lowered to IR. Each case is a hand-built one-target plan whose
//! body is JIT-run on a zeroed queue block; the observable result is the state cells afterwards. The tests build
//! the target functions directly (`build_queue_fns`), so no patch is involved.
use super::*;
use pdlang_control::control::CellId;
use pdlang_control::control::{BinOp, QCond, QStmt, QTarget, QueuePlan, QE, QV};

fn k(x: f32) -> QV {
    QV::K(x)
}
fn l(i: u32) -> QV {
    QV::L(i)
}

/// A one-target hvcc-mode plan with the given body and initial cells.
fn plan(body: Vec<QStmt>, cells: Vec<f32>) -> QueuePlan {
    let mut t = QTarget::default();
    t.body = body;
    let mut q = QueuePlan::default();
    q.cells = cells;
    q.targets = vec![t];
    q.capacity = 2;
    q
}

/// Lowers the plan's target 0 into a verified module; returns the module text and the cells after a JIT run.
fn run(q: &QueuePlan) -> (String, Vec<f32>) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = ctx.create_module("qloop");
    let b = ctx.create_builder();
    let lay = QLayout::of(q, 0, false);
    build_hv_list_fns(&m, &b, &lay);
    let run_fn = build_queue_fns(&m, &b, q, &lay, &[], &[]);
    let _ = run_fn;
    let t0 = m.get_function("pdlang_q_t0").expect("target 0");
    t0.set_linkage(Linkage::External);
    if let Err(e) = m.verify() {
        panic!("the module does not verify: {}\n{}", e, m.print_to_string());
    }
    let text = m.print_to_string().to_string();
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    type T0 = unsafe extern "C" fn(*mut u32, *mut u8, u32, *mut u32);
    let f = unsafe { ee.get_function::<T0>("pdlang_q_t0") }.unwrap();
    let mut blk = vec![0u32; lay.words];
    for (i, c) in q.cells.iter().enumerate() {
        blk[lay.cw(i)] = c.to_bits();
    }
    let mut pay = vec![0u32; 8];
    let mut cx = [0u8; 16];
    unsafe { f.call(blk.as_mut_ptr(), cx.as_mut_ptr(), 0, pay.as_mut_ptr()) };
    let out = (0..q.cells.len())
        .map(|i| f32::from_bits(blk[lay.cw(i)]))
        .collect();
    (text, out)
}

/// Cells: 0 the last count stored by the body, 1 the iteration count, 2 N (the bound), 3 the count at entry (0), 4 the
/// count seen by the code after the `If`, 5 the count after the loop. The body stores the count, bumps the iteration
/// count, and recurs with `count + 1` while `count + 1 < N`; the code after the `If` runs only on the fall-out path.
fn counting(n: f32) -> QueuePlan {
    let body = vec![
        QStmt::Let(0, QE::Load(CellId::new(2))),
        QStmt::Let(1, QE::Load(CellId::new(3))),
        QStmt::Loop {
            carried: vec![1],
            body: vec![
                QStmt::Store(CellId::new(0), l(1)),
                QStmt::Let(2, QE::Load(CellId::new(1))),
                QStmt::Let(3, QE::Bin(BinOp::Add, l(2), k(1.0))),
                QStmt::Store(CellId::new(1), l(3)),
                QStmt::Let(4, QE::Bin(BinOp::Add, l(1), k(1.0))),
                QStmt::Let(5, QE::Bin(BinOp::Lt, l(4), l(0))),
                QStmt::If(QCond::NonZero(l(5)), vec![QStmt::Recur(vec![l(4)])], vec![]),
                QStmt::Store(CellId::new(4), l(1)),
            ],
        },
        QStmt::Store(CellId::new(5), l(1)),
    ];
    plan(body, vec![0.0, 0.0, n, 0.0, 0.0, 0.0])
}

#[test]
fn counting_loop_runs_n_iterations() {
    // A do-while: the body runs once for N = 0 and N = 1.
    for (n, iters) in [(0.0f32, 1.0f32), (1.0, 1.0), (8.0, 8.0)] {
        let (text, c) = run(&counting(n));
        let last = iters - 1.0;
        assert_eq!(c[1], iters, "iterations for N = {}", n);
        assert_eq!(c[0], last, "last count stored for N = {}", n);
        assert_eq!(
            c[4], last,
            "the code after the If runs on the fall-out path"
        );
        assert_eq!(c[5], last, "a carried local after the loop is the last one");
        // The back-edge: a `Recur` branches to the header, the entry falls into it.
        assert!(text.contains("lp.h"), "{}", text);
        assert_eq!(text.matches("br label %lp.h").count(), 2, "{}", text);
    }
}

#[test]
fn loop_without_recur_runs_once() {
    let body = vec![
        QStmt::Let(0, QE::Load(CellId::new(0))),
        QStmt::Loop {
            carried: vec![0],
            body: vec![
                QStmt::Let(1, QE::Bin(BinOp::Add, l(0), k(1.0))),
                QStmt::Store(CellId::new(0), l(1)),
            ],
        },
    ];
    let (_, c) = run(&plan(body, vec![5.0]));
    assert_eq!(c[0], 6.0);
}

#[test]
fn recur_reads_every_value_before_storing_any() {
    // Carried (a, b) recurs with (b, a + b) three times: (1, 2) -> (2, 3) -> (3, 5) -> (5, 8); cells 0, 1 hold the end.
    let body = vec![
        QStmt::Let(0, QE::Load(CellId::new(0))),
        QStmt::Let(1, QE::Load(CellId::new(1))),
        QStmt::Let(2, QE::Load(CellId::new(2))),
        QStmt::Loop {
            carried: vec![0, 1, 2],
            body: vec![
                QStmt::Store(CellId::new(0), l(0)),
                QStmt::Store(CellId::new(1), l(1)),
                QStmt::Let(3, QE::Bin(BinOp::Add, l(0), l(1))),
                QStmt::Let(4, QE::Bin(BinOp::Sub, l(2), k(1.0))),
                QStmt::If(
                    QCond::NonZero(l(2)),
                    vec![QStmt::Recur(vec![l(1), l(3), l(4)])],
                    vec![],
                ),
            ],
        },
    ];
    let (_, c) = run(&plan(body, vec![1.0, 2.0, 3.0]));
    // The body stores (a, b) before each recur; the last iteration has the counter at 0.
    assert_eq!((c[0], c[1], c[2]), (5.0, 8.0, 3.0));
}

#[test]
fn recur_in_either_arm_and_nested_loops() {
    // The then-arm and the else-arm both end in a `Recur` (the `If`'s merge block has no predecessor); the loop
    // ends through a second, inner loop that has no `Recur`.
    let body = vec![
        QStmt::Let(0, QE::Load(CellId::new(0))),
        QStmt::Loop {
            carried: vec![0],
            body: vec![
                QStmt::Let(1, QE::Bin(BinOp::Add, l(0), k(1.0))),
                QStmt::Let(2, QE::Bin(BinOp::Lt, l(0), k(3.0))),
                QStmt::If(
                    QCond::NonZero(l(2)),
                    vec![QStmt::Recur(vec![l(1)])],
                    vec![QStmt::Store(CellId::new(1), l(0))],
                ),
            ],
        },
    ];
    let (_, c) = run(&plan(body, vec![0.0, 0.0]));
    assert_eq!(c[1], 3.0);

    let body = vec![
        QStmt::Let(0, QE::Load(CellId::new(0))),
        QStmt::Loop {
            carried: vec![0],
            body: vec![
                QStmt::Let(1, QE::Bin(BinOp::Add, l(0), k(1.0))),
                QStmt::Loop {
                    carried: vec![1],
                    body: vec![
                        QStmt::Let(2, QE::Bin(BinOp::Lt, l(1), k(4.0))),
                        QStmt::Let(3, QE::Bin(BinOp::Add, l(1), k(1.0))),
                        QStmt::If(QCond::NonZero(l(2)), vec![QStmt::Recur(vec![l(3)])], vec![]),
                    ],
                },
                // The inner loop's carried local is its last value after it (4 on the first outer pass, then 5).
                QStmt::Store(CellId::new(1), l(1)),
                QStmt::Let(4, QE::Bin(BinOp::Lt, l(0), k(2.0))),
                QStmt::If(QCond::NonZero(l(4)), vec![QStmt::Recur(vec![l(1)])], vec![]),
                QStmt::Store(CellId::new(2), l(0)),
            ],
        },
    ];
    let (_, c) = run(&plan(body, vec![0.0, 0.0, 0.0]));
    assert_eq!(c[1], 5.0);
    assert_eq!(c[2], 4.0);
}

#[test]
#[should_panic(expected = "a statement follows a Recur")]
fn a_statement_after_a_recur_is_refused() {
    let body = vec![
        QStmt::Let(0, QE::Load(CellId::new(0))),
        QStmt::Loop {
            carried: vec![0],
            body: vec![QStmt::Recur(vec![l(0)]), QStmt::Store(CellId::new(0), l(0))],
        },
    ];
    run(&plan(body, vec![0.0]));
}
