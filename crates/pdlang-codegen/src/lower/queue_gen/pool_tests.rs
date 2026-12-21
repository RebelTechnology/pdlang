//! The libpd / pdlang-mode delay pool (`queue_gen/pool.rs`): its IR does not grow with the slot count, and the
//! schedule, dispatch, `clear` and `flush` keep the unrolled pool's semantics (lowest free slot, a flush in slot
//! order, a full pool drops the schedule), and a newest-first pool flushes by schedule number. Each case is a hand-built one-delay pd plan; the JIT cases run its
//! functions on a queue block set up by the pool's own init.

use crate::lower::*;
use inkwell::context::Context;
use pdlang_control::control::CellId;
use pdlang_control::control::{BinOp, QDelay, QStmt, QTarget, QueuePlan, QE, QV};

/// Target 0 schedules cell 1's value on delay 0 (as target 1) and bumps cell 1; target 1 (delay 0's message)
/// appends its payload digit to cell 0 (`c0 = 10 * c0 + pay`); target 2 flushes delay 0; target 3 clears it. With
/// `capped`, delay 0 is a capped pool whose posted flag is cell 2.
fn plan(slots: u32, capped: bool) -> QueuePlan {
    let target = |body: Vec<QStmt>| {
        let mut t = QTarget::default();
        t.body = body;
        t
    };
    let sched = target(vec![
        QStmt::Let(0, QE::Load(CellId::new(1))),
        QStmt::Sched {
            delay: 0,
            target: 1,
            pay: vec![QV::L(0)],
        },
        QStmt::Let(1, QE::Bin(BinOp::Add, QV::L(0), QV::K(1.0))),
        QStmt::Store(CellId::new(1), QV::L(1)),
    ]);
    let mut msg = target(vec![
        QStmt::Let(0, QE::Pay(0)),
        QStmt::Let(1, QE::Load(CellId::new(0))),
        QStmt::Let(2, QE::Bin(BinOp::Mul, QV::L(1), QV::K(10.0))),
        QStmt::Let(3, QE::Bin(BinOp::Add, QV::L(2), QV::L(0))),
        QStmt::Store(CellId::new(0), QV::L(3)),
    ]);
    msg.delay = Some(0);
    msg.npay = 1;
    let mut d = QDelay::default();
    d.init_ms = 1.0;
    d.unit = 1.0;
    d.slots = slots;
    d.capped = capped.then(|| (2, "pipe".to_string()));
    let mut q = QueuePlan::default();
    q.pd = true;
    q.cells = vec![0.0; 3];
    q.targets = vec![
        sched,
        msg,
        target(vec![QStmt::Flush(0)]),
        target(vec![QStmt::Clear(0)]),
    ];
    q.delays = vec![d];
    q.capacity = slots + 2;
    q.max_pay = 1;
    q
}

/// The plan's queue functions, the pending list's and an external `pool_init(base)` that runs the pd init of the
/// nodes and of the pool, in one verified module.
fn module<'ctx>(ctx: &'ctx Context, q: &QueuePlan) -> (inkwell::module::Module<'ctx>, QLayout) {
    let m = ctx.create_module("pool");
    let b = ctx.create_builder();
    let lay = QLayout::of(q, 0, false);
    build_pd_list_fns(&m, &b, &lay, true, &[]);
    build_queue_fns(&m, &b, q, &lay, &[], &[]);
    let ptrt = ctx.ptr_type(AddressSpace::default());
    let f = m.add_function(
        "pool_init",
        ctx.void_type().fn_type(&[ptrt.into()], false),
        None,
    );
    b.position_at_end(ctx.append_basic_block(f, "entry"));
    let base = f.get_nth_param(0).unwrap().into_pointer_value();
    nodes_init(&b, base, &lay, true);
    pd_pool_reset(&b, base, &lay, q, 0, true);
    b.build_return(None).unwrap();
    for k in 0..q.targets.len() {
        m.get_function(&format!("pdlang_q_t{}", k))
            .unwrap()
            .set_linkage(Linkage::External);
    }
    m.get_function("pdlang_q_run")
        .unwrap()
        .set_linkage(Linkage::External);
    if let Err(e) = m.verify() {
        panic!("the module does not verify: {}\n{}", e, m.print_to_string());
    }
    (m, lay)
}

/// Every instruction of every function the module defines.
fn instructions(m: &inkwell::module::Module) -> usize {
    m.get_functions()
        .flat_map(|f| f.get_basic_blocks())
        .map(|bb| bb.get_instructions().count())
        .sum()
}

#[test]
fn capped_pool_ir_is_the_same_at_two_slot_counts() {
    let ctx = Context::create();
    let (m64, _) = module(&ctx, &plan(64, true));
    let (m1k, _) = module(&ctx, &plan(1024, true));
    let (n64, n1k) = (instructions(&m64), instructions(&m1k));
    assert_eq!(n64, n1k, "IR instructions at 64 slots vs 1024");
    // and an uncapped pool of 40 slots (a bitmap word with padding bits)
    let (m40, _) = module(&ctx, &plan(40, false));
    let (m200, _) = module(&ctx, &plan(200, false));
    assert_eq!(instructions(&m40), instructions(&m200));
    // and the optimiser may not unroll the pool loops by a factor of the trip count
    let text = m1k.print_to_string().to_string();
    assert!(
        text.contains("!\"llvm.loop.unroll.disable\""),
        "the pool loops carry no unroll.disable"
    );
}

/// The pool's run: the JIT'd functions on one queue block.
struct Run<'ctx> {
    ee: inkwell::execution_engine::ExecutionEngine<'ctx>,
    lay: QLayout,
    q: QueuePlan,
    blk: Vec<u32>,
}

type TFn = unsafe extern "C" fn(*mut u32, *mut u8, u32, *mut u32);
type RunFn = unsafe extern "C" fn(*mut u32, *mut u8, u32);
type InitFn = unsafe extern "C" fn(*mut u32);

impl<'ctx> Run<'ctx> {
    fn new(ctx: &'ctx Context, q: QueuePlan) -> Run<'ctx> {
        use inkwell::targets::{InitializationConfig, Target};
        Target::initialize_native(&InitializationConfig::default()).expect("native target");
        let (m, lay) = module(ctx, &q);
        let ee = m
            .create_jit_execution_engine(inkwell::OptimizationLevel::None)
            .expect("jit");
        let mut blk = vec![0u32; lay.words];
        let init = unsafe { ee.get_function::<InitFn>("pool_init") }.unwrap();
        unsafe { init.call(blk.as_mut_ptr()) };
        // nothing pending (no loadbang node); the free list starts at node 1, the hint none
        blk[QW_HEAD] = u32::MAX;
        blk[lay.fr] = 1;
        blk[lay.hint] = u32::MAX;
        blk[lay.tg] = u32::MAX;
        let ds = lay.ds;
        blk[ds] = 1.0f32.to_bits();
        let mut r = Run { ee, lay, q, blk };
        r.set_f64(QP_CUR, 0.0);
        r.set_f64(QP_A, 0.0);
        r
    }
    fn set_f64(&mut self, w: usize, x: f64) {
        let b = x.to_bits();
        self.blk[self.lay.pd + w] = b as u32;
        self.blk[self.lay.pd + w + 1] = (b >> 32) as u32;
    }
    fn target(&mut self, k: usize) {
        let f = unsafe { self.ee.get_function::<TFn>(&format!("pdlang_q_t{}", k)) }.unwrap();
        let mut pay = [0u32; 4];
        let mut cx = [0u8; 16];
        unsafe { f.call(self.blk.as_mut_ptr(), cx.as_mut_ptr(), 0, pay.as_mut_ptr()) };
    }
    /// Schedules `x` with the delay's ms set to `ms`.
    fn sched(&mut self, x: f32, ms: f32) {
        self.blk[self.lay.cw(1)] = x.to_bits();
        self.blk[self.lay.ds] = ms.to_bits();
        self.target(0);
    }
    /// Dispatches every node due before Pd time `ms` (in ms).
    fn run(&mut self, ms: f64) {
        self.set_f64(QP_A, ms * pdlang_control::control::PD_UNITS_PER_MS);
        let f = unsafe { self.ee.get_function::<RunFn>("pdlang_q_run") }.unwrap();
        let mut cx = [0u8; 16];
        unsafe { f.call(self.blk.as_mut_ptr(), cx.as_mut_ptr(), 0) };
    }
    fn cell(&self, c: usize) -> f32 {
        f32::from_bits(self.blk[self.lay.cw(c)])
    }
    fn take_order(&mut self) -> f32 {
        let c = self.cell(0);
        let w = self.lay.cw(0);
        self.blk[w] = 0;
        c
    }
    /// The node index in each slot (-1 = free).
    fn slots(&self) -> Vec<i32> {
        (0..self.q.delays[0].slots as usize)
            .map(|s| self.blk[sl_word(&self.lay, &self.q, 0, s)] as i32)
            .collect()
    }
    fn bitmap(&self) -> Vec<u32> {
        let w = um_word(&self.lay, &self.q, 0);
        self.blk[w..w + pool_um_words(self.q.delays[0].slots)].to_vec()
    }
}

#[test]
fn schedule_takes_the_lowest_free_slot_and_flush_walks_slot_order() {
    let ctx = Context::create();
    let mut r = Run::new(&ctx, plan(40, false));
    // the bits past slot 40 are set from init
    assert_eq!(r.bitmap(), vec![0, !0xffu32]);
    r.sched(1.0, 1.0);
    r.sched(2.0, 2.0);
    r.sched(3.0, 3.0);
    let s = r.slots();
    assert!(
        s[0] >= 0 && s[1] >= 0 && s[2] >= 0 && s[3] < 0,
        "{:?}",
        &s[..4]
    );
    assert_eq!(r.bitmap(), vec![0b111, !0xffu32]);
    // message 1 (due at 1 ms) is dispatched: its slot 0 is freed without touching the others
    r.run(1.5);
    assert_eq!(r.take_order(), 1.0);
    let s = r.slots();
    assert_eq!(s[0], -1);
    assert!(s[1] >= 0 && s[2] >= 0);
    assert_eq!(r.bitmap(), vec![0b110, !0xffu32]);
    // the next schedule takes slot 0 (the lowest free), so a flush sends 4 (slot 0), 2, 3
    r.sched(4.0, 5.0);
    assert!(r.slots()[0] >= 0);
    r.target(2);
    assert_eq!(r.take_order(), 423.0);
    assert!(r.slots().iter().all(|s| *s == -1));
    assert_eq!(r.bitmap(), vec![0, !0xffu32]);
    // nothing is left pending
    r.run(100.0);
    assert_eq!(r.take_order(), 0.0);
}

/// A newest-first pool (a pd-mode flushed `pipe` / `makenote`, Pd's LIFO hang list) flushes by schedule number, not
/// slot: after slot 0 is freed and taken again, the flush sends 4 (slot 0, the newest), 3, 2. Its IR does not grow
/// with the slot count either.
#[test]
fn newest_first_flush_sends_by_schedule_number() {
    let ctx = Context::create();
    let lifo = |slots: u32| {
        let mut q = plan(slots, false);
        q.delays[0].newest_first = true;
        q
    };
    let (m40, _) = module(&ctx, &lifo(40));
    let (m200, _) = module(&ctx, &lifo(200));
    assert_eq!(instructions(&m40), instructions(&m200));
    let mut r = Run::new(&ctx, lifo(40));
    r.sched(1.0, 1.0);
    r.sched(2.0, 2.0);
    r.sched(3.0, 3.0);
    r.run(1.5);
    assert_eq!(r.take_order(), 1.0);
    r.sched(4.0, 5.0);
    assert!(r.slots()[0] >= 0, "the schedule takes the lowest free slot");
    r.target(2);
    assert_eq!(r.take_order(), 432.0);
    assert!(r.slots().iter().all(|s| *s == -1));
    assert_eq!(r.bitmap(), vec![0, !0xffu32]);
    r.run(100.0);
    assert_eq!(r.take_order(), 0.0);
    // the schedule counter counts on past the flush: a later flush is newest first again
    r.sched(5.0, 1.0);
    r.sched(6.0, 1.0);
    r.target(2);
    assert_eq!(r.take_order(), 65.0);
}

#[test]
fn full_pool_drops_and_clear_frees_every_slot() {
    let ctx = Context::create();
    let mut r = Run::new(&ctx, plan(40, false));
    for i in 0..41 {
        r.sched((i % 10) as f32, 1.0 + i as f32);
    }
    assert!(r.slots().iter().all(|s| *s >= 0));
    assert_eq!(r.bitmap(), vec![u32::MAX, u32::MAX]);
    // every slot word is a distinct node
    let mut s = r.slots();
    s.sort_unstable();
    s.dedup();
    assert_eq!(s.len(), 40);
    r.target(3);
    assert!(r.slots().iter().all(|s| *s == -1));
    assert_eq!(r.bitmap(), vec![0, !0xffu32]);
    r.run(1000.0);
    assert_eq!(r.take_order(), 0.0, "clear left a message pending");
    // the pool is whole again: 40 schedules of 0 fill it, the 41st (9, the latest) is dropped; all 40 dispatch
    for i in 0..41 {
        r.sched(if i == 40 { 9.0 } else { 0.0 }, 2000.0 + i as f32);
    }
    assert!(r.slots().iter().all(|s| *s >= 0));
    r.run(3000.0);
    assert_eq!(r.take_order(), 0.0, "the dropped schedule was dispatched");
    assert!(r.slots().iter().all(|s| *s == -1));
    assert_eq!(r.bitmap(), vec![0, !0xffu32]);
    assert_eq!(r.blk[QW_HEAD], u32::MAX, "a message is still pending");
}
