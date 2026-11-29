//! Pd's `vline~` (`src/d_ctl.c:217-425`) in the IR: the float method and the perform on the box's queue cells, as
//! two internal functions built once per module. They follow `pdlang_control::control::vline` operation for
//! operation (that module's layout and the reference the unit tests compare with a port of d_ctl.c).

use inkwell::builder::Builder;
use inkwell::module::{Linkage, Module};
use inkwell::values::{BasicValue, FloatValue, FunctionValue, IntValue, PointerValue};
use inkwell::{AddressSpace, FloatPredicate as FP, IntPredicate as IP};
use pdlang_control::control::vline::{
    VL_CNT, VL_HEAD, VL_IN1, VL_IN2, VL_INC, VL_NEVER, VL_SEGS, VL_SEG_WORDS, VL_TARGET, VL_TNOW,
    VL_TTIME, VL_VALUE, VS_STIME, VS_TARGET, VS_TTIME,
};

/// The word `k` of the cells at `c`.
fn wp<'ctx>(
    b: &Builder<'ctx>,
    c: PointerValue<'ctx>,
    k: IntValue<'ctx>,
    nm: &str,
) -> PointerValue<'ctx> {
    let i32t = c.get_type().get_context().i32_type();
    // SAFETY: every index is inside the box's `vline_words(cap)` cells (the ring index is below `cap`).
    unsafe { b.build_in_bounds_gep(i32t, c, &[k], nm) }.unwrap()
}

fn kw<'ctx>(c: PointerValue<'ctx>, k: u32) -> IntValue<'ctx> {
    c.get_type()
        .get_context()
        .i32_type()
        .const_int(k as u64, false)
}

fn ld64<'ctx>(b: &Builder<'ctx>, p: PointerValue<'ctx>, nm: &str) -> FloatValue<'ctx> {
    let f64t = p.get_type().get_context().f64_type();
    let v = b.build_load(f64t, p, nm).unwrap();
    v.as_instruction_value()
        .expect("a load")
        .set_alignment(4)
        .unwrap();
    v.into_float_value()
}

fn st64<'ctx>(b: &Builder<'ctx>, p: PointerValue<'ctx>, v: FloatValue<'ctx>) {
    b.build_store(p, v).unwrap().set_alignment(4).unwrap();
}

fn ld32f<'ctx>(b: &Builder<'ctx>, p: PointerValue<'ctx>, nm: &str) -> FloatValue<'ctx> {
    let f32t = p.get_type().get_context().f32_type();
    b.build_load(f32t, p, nm).unwrap().into_float_value()
}

fn ld32i<'ctx>(b: &Builder<'ctx>, p: PointerValue<'ctx>, nm: &str) -> IntValue<'ctx> {
    let i32t = p.get_type().get_context().i32_type();
    b.build_load(i32t, p, nm).unwrap().into_int_value()
}

/// The first word of ring slot `(head + k) % cap`.
fn seg_word<'ctx>(
    b: &Builder<'ctx>,
    cap: IntValue<'ctx>,
    head: IntValue<'ctx>,
    k: IntValue<'ctx>,
    nm: &str,
) -> IntValue<'ctx> {
    let i32t = cap.get_type();
    let hk = b.build_int_add(head, k, nm).unwrap();
    let ix = b.build_int_unsigned_rem(hk, cap, nm).unwrap();
    let m = b
        .build_int_mul(ix, i32t.const_int(VL_SEG_WORDS as u64, false), nm)
        .unwrap();
    b.build_int_add(m, i32t.const_int(VL_SEGS as u64, false), nm)
        .unwrap()
}

fn seg_f64<'ctx>(
    b: &Builder<'ctx>,
    c: PointerValue<'ctx>,
    s: IntValue<'ctx>,
    off: u32,
    nm: &str,
) -> FloatValue<'ctx> {
    let k = b.build_int_add(s, kw(c, off), nm).unwrap();
    ld64(b, wp(b, c, k, nm), nm)
}

/// `vline_tilde_stop` (control::vline::vline_stop) on cells `c`, at the builder's position.
fn emit_stop<'ctx>(b: &Builder<'ctx>, c: PointerValue<'ctx>) {
    let llctx = c.get_type().get_context();
    let (i32t, f32t, f64t) = (llctx.i32_type(), llctx.f32_type(), llctx.f64_type());
    b.build_store(wp(b, c, kw(c, VL_CNT), "vl.cntp"), i32t.const_zero())
        .unwrap();
    b.build_store(wp(b, c, kw(c, VL_HEAD), "vl.headp"), i32t.const_zero())
        .unwrap();
    st64(b, wp(b, c, kw(c, VL_INC), "vl.incp"), f64t.const_zero());
    b.build_store(wp(b, c, kw(c, VL_IN1), "vl.in1p"), f32t.const_zero())
        .unwrap();
    b.build_store(wp(b, c, kw(c, VL_IN2), "vl.in2p"), f32t.const_zero())
        .unwrap();
    let v = ld64(b, wp(b, c, kw(c, VL_VALUE), "vl.vp"), "vl.v");
    let t = b.build_float_trunc(v, f32t, "vl.vt").unwrap();
    b.build_store(wp(b, c, kw(c, VL_TARGET), "vl.tgp"), t)
        .unwrap();
    st64(
        b,
        wp(b, c, kw(c, VL_TTIME), "vl.ttp"),
        f64t.const_float(VL_NEVER),
    );
}

/// `void pdlang_vline_stop(ptr cells)`.
pub(in crate::lower) fn vline_stop_fn<'ctx>(module: &Module<'ctx>) -> FunctionValue<'ctx> {
    if let Some(f) = module.get_function("pdlang_vline_stop") {
        return f;
    }
    let llctx = module.get_context();
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let ty = llctx.void_type().fn_type(&[ptrt.into()], false);
    let f = module.add_function("pdlang_vline_stop", ty, Some(Linkage::Internal));
    let b = llctx.create_builder();
    b.position_at_end(llctx.append_basic_block(f, "entry"));
    let c = f.get_nth_param(0).unwrap().into_pointer_value();
    emit_stop(&b, c);
    b.build_return(None).unwrap();
    f
}

/// `i1 pdlang_vline_float(ptr cells, i32 cap, float f, double now)` (control::vline::vline_float): true when the list
/// was full and the segment dropped.
pub(in crate::lower) fn vline_float_fn<'ctx>(module: &Module<'ctx>) -> FunctionValue<'ctx> {
    if let Some(f) = module.get_function("pdlang_vline_float") {
        return f;
    }
    let llctx = module.get_context();
    let (i1t, i32t, f32t, f64t) = (
        llctx.bool_type(),
        llctx.i32_type(),
        llctx.f32_type(),
        llctx.f64_type(),
    );
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let ty = i1t.fn_type(&[ptrt.into(), i32t.into(), f32t.into(), f64t.into()], false);
    let func = module.add_function("pdlang_vline_float", ty, Some(Linkage::Internal));
    let c = func.get_nth_param(0).unwrap().into_pointer_value();
    let cap = func.get_nth_param(1).unwrap().into_int_value();
    let f_in = func.get_nth_param(2).unwrap().into_float_value();
    let now = func.get_nth_param(3).unwrap().into_float_value();
    let bb = |nm: &str| llctx.append_basic_block(func, nm);
    let (entry, bneg, bins, btail, bhead, bloop, blook, bnext, bdone, bput) = (
        bb("entry"),
        bb("neg"),
        bb("ins"),
        bb("tail"),
        bb("head"),
        bb("loop"),
        bb("look"),
        bb("next"),
        bb("done"),
        bb("put"),
    );
    let bfull = bb("full");
    let b = llctx.create_builder();
    b.position_at_end(entry);
    let zf = f32t.const_zero();
    let in1 = ld32f(&b, wp(&b, c, kw(c, VL_IN1), "vl.in1p"), "vl.in1");
    let pos = b
        .build_float_compare(FP::OGT, in1, zf, "vl.in1pos")
        .unwrap();
    let inlet1 = b
        .build_select(pos, in1, zf, "vl.inlet1")
        .unwrap()
        .into_float_value();
    let inlet2 = ld32f(&b, wp(&b, c, kw(c, VL_IN2), "vl.in2p"), "vl.inlet2");
    let in2d = b.build_float_ext(inlet2, f64t, "vl.in2d").unwrap();
    let start = b.build_float_add(in2d, now, "vl.start").unwrap();
    // PD_BIGORSMALL(f): bit 29 equal to bit 30 -> 0.
    let bits = b
        .build_bit_cast(f_in, i32t, "vl.fb")
        .unwrap()
        .into_int_value();
    let sh = b
        .build_right_shift(bits, i32t.const_int(1, false), false, "vl.fsh")
        .unwrap();
    let x = b.build_xor(sh, bits, "vl.fx").unwrap();
    let m = b
        .build_and(x, i32t.const_int(0x2000_0000, false), "vl.fm")
        .unwrap();
    let ok = b
        .build_int_compare(IP::NE, m, i32t.const_zero(), "vl.fok")
        .unwrap();
    let f = b
        .build_select(ok, f_in, zf, "vl.f")
        .unwrap()
        .into_float_value();
    let neg = b
        .build_float_compare(FP::OLT, inlet2, zf, "vl.neg")
        .unwrap();
    b.build_conditional_branch(neg, bneg, bins).unwrap();

    b.position_at_end(bneg);
    let fd = b.build_float_ext(f, f64t, "vl.fd").unwrap();
    st64(&b, wp(&b, c, kw(c, VL_VALUE), "vl.vp"), fd);
    emit_stop(&b, c);
    b.build_return(Some(&i1t.const_zero())).unwrap();

    b.position_at_end(bins);
    let head = ld32i(&b, wp(&b, c, kw(c, VL_HEAD), "vl.headp"), "vl.head");
    let cnt = ld32i(&b, wp(&b, c, kw(c, VL_CNT), "vl.cntp"), "vl.cnt");
    let pos1 = b.build_float_compare(FP::OGT, inlet1, zf, "vl.p1").unwrap();
    let empty = b
        .build_int_compare(IP::EQ, cnt, i32t.const_zero(), "vl.empty")
        .unwrap();
    b.build_conditional_branch(empty, bdone, btail).unwrap();
    // A segment k is "later" than the new one (the supplant / replace tests of d_ctl.c:352-373).
    let later = |s: IntValue<'ctx>, nm: &str| {
        let st = seg_f64(&b, c, s, VS_STIME, nm);
        let tt = seg_f64(&b, c, s, VS_TTIME, nm);
        let gt = b.build_float_compare(FP::OGT, st, start, nm).unwrap();
        let eq = b.build_float_compare(FP::OEQ, st, start, nm).unwrap();
        let ramp = b.build_float_compare(FP::OGT, tt, st, nm).unwrap();
        let jump = b.build_float_compare(FP::OLE, inlet1, zf, nm).unwrap();
        let rj = b.build_or(ramp, jump, nm).unwrap();
        let e = b.build_and(eq, rj, nm).unwrap();
        b.build_or(gt, e, nm).unwrap()
    };

    // Append after the tail: an earlier start, or an equal start after an instantaneous tail for a ramp.
    b.position_at_end(btail);
    let last = b
        .build_int_sub(cnt, i32t.const_int(1, false), "vl.last")
        .unwrap();
    let ls = seg_word(&b, cap, head, last, "vl.ls");
    let lst = seg_f64(&b, c, ls, VS_STIME, "vl.lst");
    let ltt = seg_f64(&b, c, ls, VS_TTIME, "vl.ltt");
    let lt = b.build_float_compare(FP::OLT, lst, start, "vl.lt").unwrap();
    let leq = b
        .build_float_compare(FP::OEQ, lst, start, "vl.leq")
        .unwrap();
    let linst = b
        .build_float_compare(FP::OLE, ltt, lst, "vl.linst")
        .unwrap();
    let a = b.build_and(leq, linst, "vl.a1").unwrap();
    let a = b.build_and(a, pos1, "vl.a2").unwrap();
    let app = b.build_or(lt, a, "vl.app").unwrap();
    b.build_conditional_branch(app, bdone, bhead).unwrap();

    // Supplant the head.
    b.position_at_end(bhead);
    let hs = seg_word(&b, cap, head, i32t.const_zero(), "vl.hs");
    let sup = later(hs, "vl.sup");
    b.build_conditional_branch(sup, bdone, bloop).unwrap();

    // Replace from the first later segment k >= 1 (none: append).
    b.position_at_end(bloop);
    let k = b.build_phi(i32t, "vl.k").unwrap();
    k.add_incoming(&[(&i32t.const_int(1, false), bhead)]);
    let kv = k.as_basic_value().into_int_value();
    let end = b.build_int_compare(IP::UGE, kv, cnt, "vl.end").unwrap();
    b.build_conditional_branch(end, bdone, blook).unwrap();
    b.position_at_end(blook);
    let ks = seg_word(&b, cap, head, kv, "vl.ks");
    let lk = later(ks, "vl.lk");
    b.build_conditional_branch(lk, bdone, bnext).unwrap();
    b.position_at_end(bnext);
    let k1 = b
        .build_int_add(kv, i32t.const_int(1, false), "vl.k1")
        .unwrap();
    k.add_incoming(&[(&k1, bnext)]);
    b.build_unconditional_branch(bloop).unwrap();

    b.position_at_end(bdone);
    let keep = b.build_phi(i32t, "vl.keep").unwrap();
    keep.add_incoming(&[
        (&i32t.const_zero(), bins),
        (&cnt, btail),
        (&i32t.const_zero(), bhead),
        (&cnt, bloop),
        (&kv, blook),
    ]);
    let keep = keep.as_basic_value().into_int_value();
    b.build_store(wp(&b, c, kw(c, VL_IN1), "vl.in1p0"), zf)
        .unwrap();
    b.build_store(wp(&b, c, kw(c, VL_IN2), "vl.in2p0"), zf)
        .unwrap();
    let full = b.build_int_compare(IP::UGE, keep, cap, "vl.full").unwrap();
    b.build_conditional_branch(full, bfull, bput).unwrap();
    b.position_at_end(bfull);
    b.build_return(Some(&i1t.const_int(1, false))).unwrap();

    b.position_at_end(bput);
    let s = seg_word(&b, cap, head, keep, "vl.ns");
    let in1d = b.build_float_ext(inlet1, f64t, "vl.in1d").unwrap();
    let tt = b.build_float_add(in1d, start, "vl.ntt").unwrap();
    let at = |off: u32, nm: &str| {
        let w = b.build_int_add(s, kw(c, off), nm).unwrap();
        wp(&b, c, w, nm)
    };
    st64(&b, at(VS_TTIME, "vl.nttp"), tt);
    st64(&b, at(VS_STIME, "vl.nstp"), start);
    b.build_store(at(VS_TARGET, "vl.ntgp"), f).unwrap();
    let n1 = b
        .build_int_add(keep, i32t.const_int(1, false), "vl.ncnt")
        .unwrap();
    b.build_store(wp(&b, c, kw(c, VL_CNT), "vl.cntp2"), n1)
        .unwrap();
    b.build_return(Some(&i1t.const_zero())).unwrap();
    func
}

/// `float pdlang_vline_sample(ptr cells, i32 cap, i1 tick, double lt, double msecpersamp)`
/// (control::vline::vline_sample): one sample of `vline_tilde_perform`; `tick` at a tick's first sample, `lt` then
/// the logical time (ms) of the tick's perform.
pub(in crate::lower) fn vline_sample_fn<'ctx>(module: &Module<'ctx>) -> FunctionValue<'ctx> {
    if let Some(f) = module.get_function("pdlang_vline_sample") {
        return f;
    }
    let llctx = module.get_context();
    let (i1t, i32t, f32t, f64t) = (
        llctx.bool_type(),
        llctx.i32_type(),
        llctx.f32_type(),
        llctx.f64_type(),
    );
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let ty = f32t.fn_type(
        &[
            ptrt.into(),
            i32t.into(),
            i1t.into(),
            f64t.into(),
            f64t.into(),
        ],
        false,
    );
    let func = module.add_function("pdlang_vline_sample", ty, Some(Linkage::Internal));
    let c = func.get_nth_param(0).unwrap().into_pointer_value();
    let cap = func.get_nth_param(1).unwrap().into_int_value();
    let tick = func.get_nth_param(2).unwrap().into_int_value();
    let ltm = func.get_nth_param(3).unwrap().into_float_value();
    let msp = func.get_nth_param(4).unwrap().into_float_value();
    let bb = |nm: &str| llctx.append_basic_block(func, nm);
    let (entry, btick, bgo, bloop, bhave, btake, bafter, bdone, bnorm) = (
        bb("entry"),
        bb("tick"),
        bb("go"),
        bb("loop"),
        bb("have"),
        bb("take"),
        bb("after"),
        bb("reached"),
        bb("ramp"),
    );
    let b = llctx.create_builder();
    b.position_at_end(entry);
    let tnp = wp(&b, c, kw(c, VL_TNOW), "vl.tnp");
    b.build_conditional_branch(tick, btick, bgo).unwrap();
    b.position_at_end(btick);
    let blk = b
        .build_float_mul(f64t.const_float(64.0), msp, "vl.blk")
        .unwrap();
    let t0 = b.build_float_sub(ltm, blk, "vl.t0").unwrap();
    st64(&b, tnp, t0);
    b.build_unconditional_branch(bgo).unwrap();

    b.position_at_end(bgo);
    let tn = ld64(&b, tnp, "vl.tn");
    let timenext = b.build_float_add(tn, msp, "vl.tnext").unwrap();
    let f0 = ld64(&b, wp(&b, c, kw(c, VL_VALUE), "vl.vp"), "vl.f0");
    let inc0 = ld64(&b, wp(&b, c, kw(c, VL_INC), "vl.incp"), "vl.inc0");
    b.build_unconditional_branch(bloop).unwrap();

    b.position_at_end(bloop);
    let fphi = b.build_phi(f64t, "vl.f").unwrap();
    let iphi = b.build_phi(f64t, "vl.inc").unwrap();
    fphi.add_incoming(&[(&f0, bgo)]);
    iphi.add_incoming(&[(&inc0, bgo)]);
    let fv = fphi.as_basic_value().into_float_value();
    let iv = iphi.as_basic_value().into_float_value();
    let cntp = wp(&b, c, kw(c, VL_CNT), "vl.cntp");
    let headp = wp(&b, c, kw(c, VL_HEAD), "vl.headp");
    let cnt = ld32i(&b, cntp, "vl.cnt");
    let some = b
        .build_int_compare(IP::NE, cnt, i32t.const_zero(), "vl.some")
        .unwrap();
    b.build_conditional_branch(some, bhave, bafter).unwrap();

    b.position_at_end(bhave);
    let head = ld32i(&b, headp, "vl.head");
    let s = seg_word(&b, cap, head, i32t.const_zero(), "vl.s");
    let st = seg_f64(&b, c, s, VS_STIME, "vl.st");
    let due = b
        .build_float_compare(FP::OLT, st, timenext, "vl.due")
        .unwrap();
    b.build_conditional_branch(due, btake, bafter).unwrap();

    b.position_at_end(btake);
    let tt = seg_f64(&b, c, s, VS_TTIME, "vl.tt");
    let tw = b.build_int_add(s, kw(c, VS_TARGET), "vl.tgw").unwrap();
    let target = ld32f(&b, wp(&b, c, tw, "vl.tgp"), "vl.tg");
    let targetd = b.build_float_ext(target, f64t, "vl.tgd").unwrap();
    let ttp = wp(&b, c, kw(c, VL_TTIME), "vl.xttp");
    let xtgp = wp(&b, c, kw(c, VL_TARGET), "vl.xtgp");
    let xtt = ld64(&b, ttp, "vl.xtt");
    let reached = b
        .build_float_compare(FP::OLE, xtt, timenext, "vl.rch")
        .unwrap();
    let xtg = ld32f(&b, xtgp, "vl.xtg");
    let xtgd = b.build_float_ext(xtg, f64t, "vl.xtgd").unwrap();
    let fa = b
        .build_select(reached, xtgd, fv, "vl.fa")
        .unwrap()
        .into_float_value();
    let zero = b.build_float_compare(FP::OLE, tt, st, "vl.zero").unwrap();
    let dv = b.build_float_sub(targetd, fa, "vl.dv").unwrap();
    let dt = b.build_float_sub(tt, st, "vl.dt").unwrap();
    let ipm = b.build_float_div(dv, dt, "vl.ipm").unwrap();
    let el = b.build_float_sub(timenext, st, "vl.el").unwrap();
    let mv = b.build_float_mul(el, ipm, "vl.mv").unwrap();
    let fr = b.build_float_add(mv, fa, "vl.fr").unwrap();
    let ir = b.build_float_mul(ipm, msp, "vl.ir").unwrap();
    let f1 = b
        .build_select(zero, targetd, fr, "vl.f1")
        .unwrap()
        .into_float_value();
    let i1 = b
        .build_select(zero, f64t.const_zero(), ir, "vl.i1")
        .unwrap()
        .into_float_value();
    st64(&b, wp(&b, c, kw(c, VL_INC), "vl.incp1"), i1);
    b.build_store(xtgp, target).unwrap();
    st64(&b, ttp, tt);
    let h1 = b
        .build_int_add(head, i32t.const_int(1, false), "vl.h1")
        .unwrap();
    let wrap = b.build_int_compare(IP::UGE, h1, cap, "vl.wrap").unwrap();
    let h1 = b
        .build_select(wrap, i32t.const_zero(), h1, "vl.h2")
        .unwrap()
        .into_int_value();
    b.build_store(headp, h1).unwrap();
    let c1 = b
        .build_int_sub(cnt, i32t.const_int(1, false), "vl.c1")
        .unwrap();
    b.build_store(cntp, c1).unwrap();
    fphi.add_incoming(&[(&f1, btake)]);
    iphi.add_incoming(&[(&i1, btake)]);
    b.build_unconditional_branch(bloop).unwrap();

    b.position_at_end(bafter);
    let xtt = ld64(&b, wp(&b, c, kw(c, VL_TTIME), "vl.ttp2"), "vl.xtt2");
    let done = b
        .build_float_compare(FP::OLE, xtt, timenext, "vl.done")
        .unwrap();
    b.build_conditional_branch(done, bdone, bnorm).unwrap();

    b.position_at_end(bdone);
    let t = ld32f(&b, wp(&b, c, kw(c, VL_TARGET), "vl.tgp2"), "vl.t");
    let td = b.build_float_ext(t, f64t, "vl.td").unwrap();
    st64(&b, wp(&b, c, kw(c, VL_INC), "vl.incp2"), f64t.const_zero());
    st64(
        &b,
        wp(&b, c, kw(c, VL_TTIME), "vl.ttp3"),
        f64t.const_float(VL_NEVER),
    );
    st64(&b, wp(&b, c, kw(c, VL_VALUE), "vl.vp2"), td);
    st64(&b, tnp, timenext);
    b.build_return(Some(&t)).unwrap();

    b.position_at_end(bnorm);
    let out = b.build_float_trunc(fv, f32t, "vl.out").unwrap();
    let fn1 = b.build_float_add(fv, iv, "vl.fn").unwrap();
    st64(&b, wp(&b, c, kw(c, VL_VALUE), "vl.vp3"), fn1);
    st64(&b, tnp, timenext);
    b.build_return(Some(&out)).unwrap();
    func
}
