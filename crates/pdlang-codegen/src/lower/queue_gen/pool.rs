//! The libpd / pdlang-mode delay pool as data with run-time loops (docs/DESIGN-delay.md, the pool section).
//!
//! Delay `d`'s pool is `QDelay::slots` words from [`sl_word`]`(d, 0)`, each the node index of a pending message
//! or -1 (free), and a used-slot bitmap from [`um_word`]`(d)` (one bit per slot, the bits past the last slot set).
//! Node `k`'s word `QLayout::ns + k` holds the slot it was scheduled into. Every operation is a loop whose trip
//! count is a constant of the pool, so the IR does not grow with the slot count:
//!
//! * a schedule takes the LOWEST free slot (the first bitmap word with a clear bit, its lowest clear bit), the slot
//!   the unrolled first-free search of hvcc mode picks, so a flush walks the messages in the same slot order;
//! * a dispatch frees its node's slot from the node's slot word, without a scan (the slot is freed only while it
//!   still holds the node: a flush's final reset may have freed it and a later schedule reused it);
//! * `clear` and `flush` walk the slots in slot order, re-reading each slot word, as hvcc mode's unrolled blocks do;
//!   except the flush of a newest-first delay (`QDelay::newest_first`: a flushed `pipe` / `makenote` that may hold
//!   more than one message), which sends the used slots newest first by the schedule number [`fq_word`] keeps per
//!   slot, as Pd's LIFO hang list does.
//!
//! hvcc mode keeps its eight-slot unrolled code (`queue_gen.rs`).

use super::{
    fq_word, hv_q_unlink, pool_um_words, qw, qwc, sl_word, um_word, Builder, IntPredicate,
    IntValue, Module, PointerValue, QLayout,
};
use pdlang_control::control::QueuePlan;

/// Emits `for i in 0..n { body(i) }` (`n` a constant; nothing when it is 0); the builder is left after the loop.
/// `body` may add blocks: the back edge leaves from wherever it leaves the builder.
pub(in crate::lower) fn counted_loop<'ctx>(
    b: &Builder<'ctx>,
    n: u64,
    nm: &str,
    body: impl FnOnce(IntValue<'ctx>),
) {
    if n == 0 {
        return;
    }
    let pre = b.get_insert_block().expect("insert block");
    let llctx = pre.get_context();
    let i32t = llctx.i32_type();
    let f = pre.get_parent().expect("function");
    let bl = llctx.append_basic_block(f, &format!("{}.l", nm));
    let bx = llctx.append_basic_block(f, &format!("{}.x", nm));
    b.build_unconditional_branch(bl).unwrap();
    b.position_at_end(bl);
    let ph = b.build_phi(i32t, nm).unwrap();
    let i = ph.as_basic_value().into_int_value();
    body(i);
    let i1 = b
        .build_int_add(i, i32t.const_int(1, false), &format!("{}.n", nm))
        .unwrap();
    let more = b
        .build_int_compare(
            IntPredicate::ULT,
            i1,
            i32t.const_int(n, false),
            &format!("{}.m", nm),
        )
        .unwrap();
    let latch = b.get_insert_block().expect("insert block");
    no_unroll(b.build_conditional_branch(more, bl, bx).unwrap());
    ph.add_incoming(&[(&i32t.const_zero(), pre), (&i1, latch)]);
    b.position_at_end(bx);
}

/// Marks the loop whose back edge is `br` `llvm.loop.unroll.disable`: the optimiser would otherwise unroll a pool
/// loop by a factor that grows with its constant trip count (up to 16 at 4096 slots), and the code with it.
fn no_unroll(br: inkwell::values::InstructionValue) {
    use inkwell::context::AsContextRef;
    use inkwell::llvm_sys::{core, debuginfo};
    use inkwell::values::AsValueRef;
    let ctx = br.get_parent().expect("in a block").get_context();
    let opt = "llvm.loop.unroll.disable";
    let kind = "llvm.loop";
    // SAFETY: every reference is of this instruction's context; the temporary node is replaced (and freed) by the
    // self-referential loop node before the node is attached, the form LLVM's `llvm.loop` metadata needs.
    unsafe {
        let c = ctx.as_ctx_ref();
        let s = core::LLVMMDStringInContext2(c, opt.as_ptr() as *const _, opt.len());
        let mut sv = [s];
        let o = core::LLVMMDNodeInContext2(c, sv.as_mut_ptr(), 1);
        let tmp = debuginfo::LLVMTemporaryMDNode(c, std::ptr::null_mut(), 0);
        let mut ops = [tmp, o];
        let lp = core::LLVMMDNodeInContext2(c, ops.as_mut_ptr(), 2);
        debuginfo::LLVMMetadataReplaceAllUsesWith(tmp, lp);
        let k = core::LLVMGetMDKindIDInContext(c, kind.as_ptr() as *const _, kind.len() as u32);
        core::LLVMSetMetadata(br.as_value_ref(), k, core::LLVMMetadataAsValue(c, lp));
    }
}

/// The queue-block word `w0 + i` (`i` a run-time index).
fn word<'ctx>(
    b: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    w0: usize,
    i: IntValue<'ctx>,
    nm: &str,
) -> PointerValue<'ctx> {
    let i32t = i.get_type();
    let wi = b
        .build_int_add(i32t.const_int(w0 as u64, false), i, nm)
        .unwrap();
    qw(b, base, wi, nm)
}

/// The bitmap word of slot `s` of delay `d` and the slot's bit in it.
fn um_bit<'ctx>(
    b: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    lay: &QLayout,
    q: &QueuePlan,
    d: usize,
    s: IntValue<'ctx>,
) -> (PointerValue<'ctx>, IntValue<'ctx>) {
    let i32t = s.get_type();
    let wi = b
        .build_right_shift(s, i32t.const_int(5, false), false, "um.w")
        .unwrap();
    let p = word(b, base, um_word(lay, q, d), wi, "um.p");
    let sh = b.build_and(s, i32t.const_int(31, false), "um.sh").unwrap();
    let bit = b
        .build_left_shift(i32t.const_int(1, false), sh, "um.bit")
        .unwrap();
    (p, bit)
}

/// Clears slot `s`'s bit in delay `d`'s bitmap.
fn um_clear<'ctx>(
    b: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    lay: &QLayout,
    q: &QueuePlan,
    d: usize,
    s: IntValue<'ctx>,
) {
    let i32t = s.get_type();
    let (p, bit) = um_bit(b, base, lay, q, d, s);
    let x = b.build_load(i32t, p, "um.x").unwrap().into_int_value();
    let nb = b.build_not(bit, "um.nb").unwrap();
    let x = b.build_and(x, nb, "um.c").unwrap();
    b.build_store(p, x).unwrap();
}

/// The lowest free slot of delay `d`'s pool, or `slots` when every slot is used: the first bitmap word with a clear
/// bit, its lowest clear bit (a loop over the `slots / 32` words that stops at the first such word).
pub(in crate::lower) fn pd_pool_find_free<'ctx>(
    module: &Module<'ctx>,
    b: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    lay: &QLayout,
    q: &QueuePlan,
    d: usize,
) -> IntValue<'ctx> {
    let pre = b.get_insert_block().expect("insert block");
    let llctx = pre.get_context();
    let i32t = llctx.i32_type();
    let f = pre.get_parent().expect("function");
    let nslot = q.delays[d].slots as u64;
    let nw = pool_um_words(q.delays[d].slots) as u64;
    let cttz = module.get_function("llvm.cttz.i32").unwrap_or_else(|| {
        module.add_function(
            "llvm.cttz.i32",
            i32t.fn_type(&[i32t.into(), llctx.bool_type().into()], false),
            None,
        )
    });
    let bh = llctx.append_basic_block(f, "pool.ff");
    let bn = llctx.append_basic_block(f, "pool.ffn");
    let bf = llctx.append_basic_block(f, "pool.fff");
    let bnone = llctx.append_basic_block(f, "pool.ff0");
    let bd = llctx.append_basic_block(f, "pool.ffd");
    b.build_unconditional_branch(bh).unwrap();
    b.position_at_end(bh);
    let ph = b.build_phi(i32t, "pool.w").unwrap();
    let w = ph.as_basic_value().into_int_value();
    let x = b
        .build_load(
            i32t,
            word(b, base, um_word(lay, q, d), w, "pool.up"),
            "pool.u",
        )
        .unwrap()
        .into_int_value();
    let fx = b.build_not(x, "pool.fx").unwrap();
    let nz = b
        .build_int_compare(IntPredicate::NE, fx, i32t.const_zero(), "pool.nz")
        .unwrap();
    b.build_conditional_branch(nz, bf, bn).unwrap();
    b.position_at_end(bn);
    let w1 = b
        .build_int_add(w, i32t.const_int(1, false), "pool.w1")
        .unwrap();
    let more = b
        .build_int_compare(IntPredicate::ULT, w1, i32t.const_int(nw, false), "pool.wm")
        .unwrap();
    no_unroll(b.build_conditional_branch(more, bh, bnone).unwrap());
    ph.add_incoming(&[(&i32t.const_zero(), pre), (&w1, bn)]);
    b.position_at_end(bf);
    let tz = b
        .build_call(
            cttz,
            &[fx.into(), llctx.bool_type().const_int(1, false).into()],
            "pool.tz",
        )
        .unwrap()
        .try_as_basic_value()
        .basic()
        .expect("i32")
        .into_int_value();
    let w32 = b
        .build_left_shift(w, i32t.const_int(5, false), "pool.w32")
        .unwrap();
    let s = b.build_int_add(w32, tz, "pool.s").unwrap();
    b.build_unconditional_branch(bd).unwrap();
    b.position_at_end(bnone);
    b.build_unconditional_branch(bd).unwrap();
    b.position_at_end(bd);
    let si = b.build_phi(i32t, "pool.si").unwrap();
    si.add_incoming(&[(&s, bf), (&i32t.const_int(nslot, false), bnone)]);
    si.as_basic_value().into_int_value()
}

/// Puts node `k` in slot `s` of delay `d` (a free slot): the slot word, its bit and the node's slot word.
pub(in crate::lower) fn pd_pool_take<'ctx>(
    b: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    lay: &QLayout,
    q: &QueuePlan,
    d: usize,
    s: IntValue<'ctx>,
    k: IntValue<'ctx>,
) {
    let i32t = s.get_type();
    b.build_store(word(b, base, sl_word(lay, q, d, 0), s, "pool.sl"), k)
        .unwrap();
    let (p, bit) = um_bit(b, base, lay, q, d, s);
    let x = b.build_load(i32t, p, "um.x").unwrap().into_int_value();
    let x = b.build_or(x, bit, "um.s").unwrap();
    b.build_store(p, x).unwrap();
    b.build_store(word(b, base, lay.ns, k, "pool.ns"), s)
        .unwrap();
    if q.delays[d].newest_first {
        // The slot's schedule number, the counter's value; the counter counts on (mod 2^32).
        let cp = qwc(b, base, lay.fq, "pool.fqc");
        let c = b.build_load(i32t, cp, "pool.fq").unwrap().into_int_value();
        b.build_store(word(b, base, fq_word(lay, q, d, 0), s, "pool.fqs"), c)
            .unwrap();
        let c1 = b
            .build_int_add(c, i32t.const_int(1, false), "pool.fq1")
            .unwrap();
        b.build_store(cp, c1).unwrap();
    }
}

/// The dispatch of node `k` of delay `d` frees its slot: the slot its node word names, when that slot still holds
/// `k` (the slot the hvcc-mode scan for the first slot holding `k` finds: a node is in at most one slot, and only a
/// schedule, which sets the node word, puts it in one). An out-of-range node word (a node never scheduled on `d`)
/// reads slot 0, which then does not hold `k`.
pub(in crate::lower) fn pd_pool_release<'ctx>(
    b: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    lay: &QLayout,
    q: &QueuePlan,
    d: usize,
    k: IntValue<'ctx>,
) {
    let pre = b.get_insert_block().expect("insert block");
    let llctx = pre.get_context();
    let i32t = llctx.i32_type();
    let f = pre.get_parent().expect("function");
    let nslot = q.delays[d].slots as u64;
    let r = b
        .build_load(i32t, word(b, base, lay.ns, k, "pool.nsp"), "pool.r")
        .unwrap()
        .into_int_value();
    let inr = b
        .build_int_compare(
            IntPredicate::ULT,
            r,
            i32t.const_int(nslot, false),
            "pool.inr",
        )
        .unwrap();
    let r = b
        .build_select(inr, r, i32t.const_zero(), "pool.rc")
        .unwrap()
        .into_int_value();
    let p = word(b, base, sl_word(lay, q, d, 0), r, "pool.slp");
    let v = b.build_load(i32t, p, "pool.v").unwrap().into_int_value();
    let hit = b
        .build_int_compare(IntPredicate::EQ, v, k, "pool.hit")
        .unwrap();
    let brel = llctx.append_basic_block(f, "pool.rel");
    let bc = llctx.append_basic_block(f, "pool.rel.end");
    b.build_conditional_branch(hit, brel, bc).unwrap();
    b.position_at_end(brel);
    b.build_store(p, i32t.const_all_ones()).unwrap();
    um_clear(b, base, lay, q, d, r);
    b.build_unconditional_branch(bc).unwrap();
    b.position_at_end(bc);
}

/// Frees every slot of delay `d`: with `slots`, every slot word = -1; the bitmap words = 0, the bits past the last
/// slot set.
pub(in crate::lower) fn pd_pool_reset<'ctx>(
    b: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    lay: &QLayout,
    q: &QueuePlan,
    d: usize,
    slots: bool,
) {
    let i32t = base.get_type().get_context().i32_type();
    let ns = q.delays[d].slots;
    if slots {
        counted_loop(b, ns as u64, "pool.rs", |s| {
            b.build_store(
                word(b, base, sl_word(lay, q, d, 0), s, "pool.rsp"),
                i32t.const_all_ones(),
            )
            .unwrap();
        });
    }
    let nw = pool_um_words(ns);
    if nw == 0 {
        return;
    }
    counted_loop(b, nw as u64 - 1, "pool.ru", |w| {
        b.build_store(
            word(b, base, um_word(lay, q, d), w, "pool.rup"),
            i32t.const_zero(),
        )
        .unwrap();
    });
    let rem = ns % 32;
    let pad = if rem == 0 { 0 } else { !((1u32 << rem) - 1) };
    b.build_store(
        qwc(b, base, um_word(lay, q, d) + nw - 1, "pool.pad"),
        i32t.const_int(pad as u64, false),
    )
    .unwrap();
}

/// `clear` on delay `d`: every used slot's node is unlinked from the pending list (slot order), then every slot is
/// free.
pub(in crate::lower) fn pd_pool_clear<'ctx>(
    module: &Module<'ctx>,
    b: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    lay: &QLayout,
    q: &QueuePlan,
    d: usize,
) {
    let llctx = base.get_type().get_context();
    let i32t = llctx.i32_type();
    counted_loop(b, q.delays[d].slots as u64, "pool.clr", |s| {
        let f = b.get_insert_block().unwrap().get_parent().unwrap();
        let p = word(b, base, sl_word(lay, q, d, 0), s, "pool.clp");
        let v = b.build_load(i32t, p, "pool.clv").unwrap().into_int_value();
        let used = b
            .build_int_compare(IntPredicate::SGE, v, i32t.const_zero(), "pool.clu")
            .unwrap();
        let bgo = llctx.append_basic_block(f, "pool.clr.go");
        let bm = llctx.append_basic_block(f, "pool.clr.end");
        b.build_conditional_branch(used, bgo, bm).unwrap();
        b.position_at_end(bgo);
        hv_q_unlink(module, b, base, v);
        b.build_store(p, i32t.const_all_ones()).unwrap();
        b.build_unconditional_branch(bm).unwrap();
        b.position_at_end(bm);
    });
    pd_pool_reset(b, base, lay, q, d, false);
}

/// The flush loop's per-slot head on delay `d`: in slot order, a used slot is freed (word -1 and its bit, before its
/// message runs, so a schedule of the message's own body may take it) and `dispatch(node)` runs; then every slot is
/// free (a node a dispatched body scheduled into a slot the walk had passed stays pending, without a slot).
pub(in crate::lower) fn pd_pool_flush<'ctx>(
    b: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    lay: &QLayout,
    q: &QueuePlan,
    d: usize,
    dispatch: impl Fn(IntValue<'ctx>),
) {
    if q.delays[d].newest_first {
        pd_pool_flush_newest(b, base, lay, q, d, dispatch);
        return;
    }
    let llctx = base.get_type().get_context();
    let i32t = llctx.i32_type();
    counted_loop(b, q.delays[d].slots as u64, "pool.fl", |s| {
        let f = b.get_insert_block().unwrap().get_parent().unwrap();
        let p = word(b, base, sl_word(lay, q, d, 0), s, "pool.flp");
        let v = b.build_load(i32t, p, "pool.flv").unwrap().into_int_value();
        let used = b
            .build_int_compare(IntPredicate::SGE, v, i32t.const_zero(), "pool.flu")
            .unwrap();
        let bgo = llctx.append_basic_block(f, "pool.fl.go");
        let bm = llctx.append_basic_block(f, "pool.fl.end");
        b.build_conditional_branch(used, bgo, bm).unwrap();
        b.position_at_end(bgo);
        b.build_store(p, i32t.const_all_ones()).unwrap();
        um_clear(b, base, lay, q, d, s);
        dispatch(v);
        b.build_unconditional_branch(bm).unwrap();
        b.position_at_end(bm);
    });
    pd_pool_reset(b, base, lay, q, d, true);
}

/// The flush of a newest-first delay ([`QDelay::newest_first`]: Pd's `pipe_flush` / `makenote_stop` tick the head of a
/// LIFO hang list): while a slot is used, the used slot whose schedule number is the newest (the least
/// `counter - 1 - number`, mod 2^32) is freed (word -1 and its bit, before its message runs) and `dispatch(node)`
/// runs. No flushed body reaches its own delay (the plan refuses that, `QUEUE_FLUSH_REFUSAL`), so each round frees
/// one of the slots used when the flush began and the loop ends after at most `slots` rounds, every slot free.
///
/// [`QDelay::newest_first`]: pdlang_control::control::QDelay::newest_first
fn pd_pool_flush_newest<'ctx>(
    b: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    lay: &QLayout,
    q: &QueuePlan,
    d: usize,
    dispatch: impl Fn(IntValue<'ctx>),
) {
    let pre = b.get_insert_block().expect("insert block");
    let llctx = pre.get_context();
    let i32t = llctx.i32_type();
    let f = pre.get_parent().expect("function");
    let nslot = q.delays[d].slots as u64;
    let bo = llctx.append_basic_block(f, "pool.fn");
    let bs = llctx.append_basic_block(f, "pool.fns");
    let be = llctx.append_basic_block(f, "pool.fne");
    let bgo = llctx.append_basic_block(f, "pool.fn.go");
    let bx = llctx.append_basic_block(f, "pool.fn.x");
    b.build_unconditional_branch(bo).unwrap();
    // A round: the counter (no schedule on this delay runs during the flush, so it holds for the round).
    b.position_at_end(bo);
    let c = b
        .build_load(i32t, qwc(b, base, lay.fq, "pool.fnc"), "pool.fnk")
        .unwrap()
        .into_int_value();
    let c1 = b
        .build_int_sub(c, i32t.const_int(1, false), "pool.fnk1")
        .unwrap();
    b.build_unconditional_branch(bs).unwrap();
    // The scan: the least age over the used slots (`nslot` = none used).
    b.position_at_end(bs);
    let ps = b.build_phi(i32t, "pool.fns.s").unwrap();
    let pa = b.build_phi(i32t, "pool.fns.a").unwrap();
    let pb = b.build_phi(i32t, "pool.fns.b").unwrap();
    let s = ps.as_basic_value().into_int_value();
    let ba = pa.as_basic_value().into_int_value();
    let bb = pb.as_basic_value().into_int_value();
    let v = b
        .build_load(
            i32t,
            word(b, base, sl_word(lay, q, d, 0), s, "pool.fnp"),
            "pool.fnv",
        )
        .unwrap()
        .into_int_value();
    let used = b
        .build_int_compare(IntPredicate::SGE, v, i32t.const_zero(), "pool.fnu")
        .unwrap();
    let n = b
        .build_load(
            i32t,
            word(b, base, fq_word(lay, q, d, 0), s, "pool.fnqp"),
            "pool.fnq",
        )
        .unwrap()
        .into_int_value();
    let age = b.build_int_sub(c1, n, "pool.fnage").unwrap();
    let lt = b
        .build_int_compare(IntPredicate::ULT, age, ba, "pool.fnlt")
        .unwrap();
    let better = b.build_and(used, lt, "pool.fnbt").unwrap();
    let na = b
        .build_select(better, age, ba, "pool.fna")
        .unwrap()
        .into_int_value();
    let nb = b
        .build_select(better, s, bb, "pool.fnb")
        .unwrap()
        .into_int_value();
    let s1 = b
        .build_int_add(s, i32t.const_int(1, false), "pool.fns1")
        .unwrap();
    let more = b
        .build_int_compare(
            IntPredicate::ULT,
            s1,
            i32t.const_int(nslot, false),
            "pool.fnm",
        )
        .unwrap();
    no_unroll(b.build_conditional_branch(more, bs, be).unwrap());
    ps.add_incoming(&[(&i32t.const_zero(), bo), (&s1, bs)]);
    pa.add_incoming(&[(&i32t.const_all_ones(), bo), (&na, bs)]);
    pb.add_incoming(&[(&i32t.const_int(nslot, false), bo), (&nb, bs)]);
    // A used slot found: free it, then its message runs; then the next round.
    b.position_at_end(be);
    let any = b
        .build_int_compare(
            IntPredicate::ULT,
            nb,
            i32t.const_int(nslot, false),
            "pool.fnany",
        )
        .unwrap();
    b.build_conditional_branch(any, bgo, bx).unwrap();
    b.position_at_end(bgo);
    let p = word(b, base, sl_word(lay, q, d, 0), nb, "pool.fngp");
    let k = b.build_load(i32t, p, "pool.fngk").unwrap().into_int_value();
    b.build_store(p, i32t.const_all_ones()).unwrap();
    um_clear(b, base, lay, q, d, nb);
    dispatch(k);
    b.build_unconditional_branch(bo).unwrap();
    b.position_at_end(bx);
}
