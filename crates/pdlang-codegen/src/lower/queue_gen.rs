//! The run-time queue's dispatch functions (`QGen`: a `QueuePlan` lowered to IR).

use super::{
    build_fp_binop_intrinsic, build_libm_fminmax, entry_alloca, fq_word, freq_to_inc_pd,
    freq_to_inc_pd_osc, hv_q_push, hv_q_unlink, libm_call_f32, load_f64, pd_nticks_val_at_ir,
    pd_nticks_val_ir, pd_print_ts_ir, pd_q_ins, pool_um_words, print_call_args, q_run, qnode_s,
    qt_add, qt_cmp, qt_load, qt_none, qt_store, qt_units, qt_units_u, qt_us, qw, qwc, sl_word,
    store_f64, timed_cstr, um_word, AddressSpace, Builder, FloatValue, FunctionValue, IntPredicate,
    IntValue, Linkage, Module, PointerValue, QLayout, PD_COSTAB, QP_A, QP_CUR, QP_MIN, QP_TPT,
    QW_HEAD, QW_MIN,
};
use pdlang_control::control::CellId;

/// `-fprecision=single` ([`crate::compile::lowering_precision`], only ever set in a pd mode): the pd-mode control
/// value maths (control `line`'s value, `tabread4`, `array sum` / `quantile` / `random`'s draw, `mtof` ..
/// `rmstodb`, `exp`'s overflow test) in binary32; time, index and integer arithmetic unchanged
/// (docs/DESIGN-inexact.md section 5.2).
pub(super) fn single_precision() -> bool {
    crate::compile::lowering_precision() == crate::compile::Precision::Single
}

/// The largest float at or below Pd's double `MAXLOG` (`control::PD_MAXLOG_BITS`): for a float `f`, `(double) f >
/// MAXLOG` is `f > pd_maxlog_f32()`.
pub(super) fn pd_maxlog_f32() -> f32 {
    let m = f64::from_bits(pdlang_control::control::PD_MAXLOG_BITS);
    let r = m as f32;
    if r as f64 > m {
        f32::from_bits(r.to_bits() - 1)
    } else {
        r
    }
}

/// A C external's method call (`QStmt::ExtCall`) and the outlet and post hooks it hands the externals runtime.
mod ext;
pub(super) use ext::{ext_clock_sync, set_systime};

/// The libpd / pdlang-mode delay pool's operations as run-time loops.
mod pool;
pub(super) use pool::{
    counted_loop, pd_pool_clear, pd_pool_find_free, pd_pool_flush, pd_pool_release, pd_pool_reset,
    pd_pool_take,
};

/// The pd-mode pool's IR does not grow with the slot count; its schedule, dispatch, clear and flush, JIT-run.
#[cfg(test)]
#[path = "queue_gen/pool_tests.rs"]
mod pool_tests;

/// `-fprecision=single`'s control and expr sites: values, IR shape, `-fmath=host` imports, the default build unchanged.
#[cfg(test)]
#[path = "queue_gen/precision_tests.rs"]
mod precision_tests;

/// A pd-mode `print` of a run-time id writes it as `atom_string` does, JIT against the reference machine.
#[cfg(test)]
#[path = "queue_gen/print_tests.rs"]
mod print_tests;

/// The target functions and `pdlang_q_run`; returns the run function.
pub(super) fn build_queue_fns<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    q: &pdlang_control::control::QueuePlan,
    lay: &QLayout,
    msk: &[f32],
    pd_cells: &[CellId],
) -> FunctionValue<'ctx> {
    let llctx = module.get_context();
    let i32t = llctx.i32_type();
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let voidt = llctx.void_type();
    let tty = voidt.fn_type(&[ptrt.into(), ptrt.into(), i32t.into(), ptrt.into()], false);
    let tfns: Vec<FunctionValue> = (0..q.targets.len())
        .map(|k| module.add_function(&format!("pdlang_q_t{}", k), tty, Some(Linkage::Internal)))
        .collect();
    // One internal function per shared dispatch body, `void pdlang_q_p<j>(ptr base, ptr
    // ctx, i32 ts, float x nparams)` (docs/DESIGN-control-runtime.md section 39). None on a plan without procs.
    let pfns: Vec<FunctionValue> = q
        .procs
        .iter()
        .enumerate()
        .map(|(j, pr)| {
            let mut ps: Vec<inkwell::types::BasicMetadataTypeEnum> =
                vec![ptrt.into(), ptrt.into(), i32t.into()];
            ps.extend(
                (0..pr.nparams)
                    .map(|_| -> inkwell::types::BasicMetadataTypeEnum { llctx.f32_type().into() }),
            );
            module.add_function(
                &format!("pdlang_q_p{}", j),
                voidt.fn_type(&ps, false),
                Some(Linkage::Internal),
            )
        })
        .collect();
    for (j, pr) in q.procs.iter().enumerate() {
        let f = pfns[j];
        let entry = llctx.append_basic_block(f, "entry");
        builder.position_at_end(entry);
        let g = QGen {
            module,
            builder,
            f,
            base: f.get_nth_param(0).unwrap().into_pointer_value(),
            pctx: f.get_nth_param(1).unwrap().into_pointer_value(),
            ts: f.get_nth_param(2).unwrap().into_int_value(),
            // a shared body never reads a payload (QE::Pay is only at a target's top level)
            pay: ptrt.const_null(),
            lay: lay.clone(),
            q,
            msk,
            tfns: &tfns,
            pfns: &pfns,
            pd_cells,
            loops: Default::default(),
            reent: Vec::new(),
        };
        let mut loc = std::collections::HashMap::new();
        for i in 0..pr.nparams {
            loc.insert(i, f.get_nth_param(3 + i).unwrap().into_float_value());
        }
        g.stmts(&pr.body, &mut loc);
        builder.build_return(None).unwrap();
    }
    for (k, t) in q.targets.iter().enumerate() {
        let f = tfns[k];
        let entry = llctx.append_basic_block(f, "entry");
        builder.position_at_end(entry);
        let g = QGen {
            module,
            builder,
            f,
            base: f.get_nth_param(0).unwrap().into_pointer_value(),
            pctx: f.get_nth_param(1).unwrap().into_pointer_value(),
            ts: f.get_nth_param(2).unwrap().into_int_value(),
            pay: f.get_nth_param(3).unwrap().into_pointer_value(),
            lay: lay.clone(),
            q,
            msk,
            tfns: &tfns,
            pfns: &pfns,
            pd_cells,
            loops: Default::default(),
            reent: Vec::new(),
        };
        let mut loc = std::collections::HashMap::new();
        // The shared form when the plan has one.
        g.stmts(t.sbody.as_ref().unwrap_or(&t.body), &mut loc);
        // The load-time messages are in: the external units' `dsp` methods run now, as Pd starts DSP after the
        // loadbangs and before the first tick's clocks (`unit/ext.rs` `emit_init`).
        if let (0, Some(dsp)) = (k, module.get_function(super::unit::ext::EXT_DSP_FN)) {
            builder.build_call(dsp, &[g.pctx.into()], "").unwrap();
        }
        builder.build_return(None).unwrap();
    }
    if q.pd {
        return build_queue_run_pd(module, builder, q, lay, &tfns);
    }
    build_queue_run_hv(module, builder, q, lay, &tfns)
}

/// hvcc mode: `pdlang_q_run(base, ctx, now)`, hvcc's `hv_processInline` message loop
/// (`while (mq_hasMessageBefore(&mq, nextBlock)) { node = mq_peek(&mq); node->sendMessage(...); mq_pop(&mq); }`):
/// while the pending list's head is due (`ts <= now`), dispatch it with its `ts`, then unlink it and free it
/// (`pdlang_q_unlink`, which finds the head at once); then `q_min` = the head's ts (-1 = none).
fn build_queue_run_hv<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    q: &pdlang_control::control::QueuePlan,
    lay: &QLayout,
    tfns: &[FunctionValue<'ctx>],
) -> FunctionValue<'ctx> {
    let llctx = module.get_context();
    let i32t = llctx.i32_type();
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let voidt = llctx.void_type();
    let rty = voidt.fn_type(&[ptrt.into(), ptrt.into(), i32t.into()], false);
    let rf = module.add_function("pdlang_q_run", rty, Some(Linkage::Internal));
    let base = rf.get_nth_param(0).unwrap().into_pointer_value();
    let pctx = rf.get_nth_param(1).unwrap().into_pointer_value();
    let now = rf.get_nth_param(2).unwrap().into_int_value();
    let entry = llctx.append_basic_block(rf, "entry");
    let bloop = llctx.append_basic_block(rf, "loop");
    let bhave = llctx.append_basic_block(rf, "have");
    let bempty = llctx.append_basic_block(rf, "empty");
    let blater = llctx.append_basic_block(rf, "later");
    let bdue = llctx.append_basic_block(rf, "due");
    let bafter = llctx.append_basic_block(rf, "dispatched");
    let m1 = i32t.const_int(u32::MAX as u64, false);
    builder.position_at_end(entry);
    builder.build_unconditional_branch(bloop).unwrap();
    builder.position_at_end(bloop);
    let off = |w: usize, k: IntValue<'ctx>, nm: &str| {
        builder
            .build_int_add(i32t.const_int(w as u64, false), k, nm)
            .unwrap()
    };
    let h = builder
        .build_load(i32t, qwc(builder, base, QW_HEAD, "headp"), "head")
        .unwrap()
        .into_int_value();
    let none = builder
        .build_int_compare(IntPredicate::SLT, h, i32t.const_zero(), "none")
        .unwrap();
    builder
        .build_conditional_branch(none, bempty, bhave)
        .unwrap();
    builder.position_at_end(bempty);
    builder
        .build_store(qwc(builder, base, QW_MIN, "minp"), m1)
        .unwrap();
    builder.build_return(None).unwrap();
    builder.position_at_end(bhave);
    let hts = builder
        .build_load(i32t, qw(builder, base, off(lay.ts, h, "tsi"), "tsp"), "hts")
        .unwrap()
        .into_int_value();
    let later = builder
        .build_int_compare(IntPredicate::UGT, hts, now, "later")
        .unwrap();
    builder
        .build_conditional_branch(later, blater, bdue)
        .unwrap();
    builder.position_at_end(blater);
    builder
        .build_store(qwc(builder, base, QW_MIN, "minp"), hts)
        .unwrap();
    builder.build_return(None).unwrap();
    builder.position_at_end(bdue);
    let t = builder
        .build_load(i32t, qw(builder, base, off(lay.tg, h, "tgh"), "tghp"), "t")
        .unwrap()
        .into_int_value();
    let payp = qw(
        builder,
        base,
        builder
            .build_int_add(
                i32t.const_int(lay.pay as u64, false),
                builder
                    .build_int_mul(h, i32t.const_int(lay.p as u64, false), "pm")
                    .unwrap(),
                "pi",
            )
            .unwrap(),
        "payp",
    );
    let cases: Vec<_> = (0..q.targets.len())
        .map(|k| {
            (
                i32t.const_int(k as u64, false),
                llctx.append_basic_block(rf, &format!("t{}", k)),
            )
        })
        .collect();
    builder.build_switch(t, bafter, &cases).unwrap();
    for (k, (_, bb)) in cases.iter().enumerate() {
        builder.position_at_end(*bb);
        if let Some(d) = q.targets[k].delay {
            // cDelay_clearExecutingMessage: the first slot holding this node.
            clear_first_slot(builder, base, lay, q, d as usize, h);
        }
        builder
            .build_call(
                tfns[k],
                &[base.into(), pctx.into(), hts.into(), payp.into()],
                "",
            )
            .unwrap();
        if q.targets[k].host.is_some() {
            // The node held a host message: one fewer pending.
            let hp = qwc(builder, base, lay.hcnt, "hcp");
            let hv = builder.build_load(i32t, hp, "hc").unwrap().into_int_value();
            let hv = builder
                .build_int_sub(hv, i32t.const_int(1, false), "hc1")
                .unwrap();
            builder.build_store(hp, hv).unwrap();
        }
        builder.build_unconditional_branch(bafter).unwrap();
    }
    builder.position_at_end(bafter);
    // mq_pop after sendMessage (the node is still the head unless a body queued an earlier one)
    hv_q_unlink(module, builder, base, h);
    builder.build_unconditional_branch(bloop).unwrap();
    rf
}

/// libpd / pdlang mode: `pdlang_q_run(base, ctx, now)` on the sorted list
/// (`build_pd_list_fns`), Pd's `sched_tick` loop (`while (clock_setlist && clock_setlist->c_settime <
/// next_sys_time)`, `m_sched.c:365-390`): while the head's Pd time `s < A`, set `cur = s`, clear its delay slot, run
/// its body with ts = `now`, then unlink it; then `pmin` = the head's `s` (+inf when empty). The head is master's
/// least `(s, insertion)` node, so the order is the scan's.
fn build_queue_run_pd<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    q: &pdlang_control::control::QueuePlan,
    lay: &QLayout,
    tfns: &[FunctionValue<'ctx>],
) -> FunctionValue<'ctx> {
    let llctx = module.get_context();
    let i32t = llctx.i32_type();
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let voidt = llctx.void_type();
    let rty = voidt.fn_type(&[ptrt.into(), ptrt.into(), i32t.into()], false);
    let rf = module.add_function("pdlang_q_run", rty, Some(Linkage::Internal));
    let base = rf.get_nth_param(0).unwrap().into_pointer_value();
    let pctx = rf.get_nth_param(1).unwrap().into_pointer_value();
    let now = rf.get_nth_param(2).unwrap().into_int_value();
    let entry = llctx.append_basic_block(rf, "entry");
    let bloop = llctx.append_basic_block(rf, "loop");
    let bhave = llctx.append_basic_block(rf, "have");
    let bempty = llctx.append_basic_block(rf, "empty");
    let blater = llctx.append_basic_block(rf, "later");
    let bdue = llctx.append_basic_block(rf, "due");
    let bafter = llctx.append_basic_block(rf, "dispatched");
    builder.position_at_end(entry);
    builder.build_unconditional_branch(bloop).unwrap();
    builder.position_at_end(bloop);
    let off = |w: usize, k: IntValue<'ctx>, nm: &str| {
        builder
            .build_int_add(i32t.const_int(w as u64, false), k, nm)
            .unwrap()
    };
    let minp = qwc(builder, base, lay.pd + QP_MIN, "pminp");
    let h = builder
        .build_load(i32t, qwc(builder, base, QW_HEAD, "headp"), "head")
        .unwrap()
        .into_int_value();
    let none = builder
        .build_int_compare(IntPredicate::SLT, h, i32t.const_zero(), "none")
        .unwrap();
    builder
        .build_conditional_branch(none, bempty, bhave)
        .unwrap();
    builder.position_at_end(bempty);
    // The pd times are f64 Pd times, or i64 sample-clock units (queue_init.rs `qt_ty`).
    qt_store(builder, minp, qt_none(llctx, lay));
    builder.build_return(None).unwrap();
    builder.position_at_end(bhave);
    let hs = qt_load(builder, qnode_s(builder, base, lay, h, "hsp"), lay, "hs");
    let a = qt_load(builder, qwc(builder, base, lay.pd + QP_A, "pap"), lay, "pa");
    // The sample clock: a host target's node is due only once `s + eps < E`, the end of sample
    // `now` (`control::sclock_sample_end`: `A - ((63 - (now & 63)) << k)`), checked in its case below; every node
    // needs `s < A` first (Pd's tick rule).
    let send = lay.sc.map(|_| {
        let i64t = llctx.i64_type();
        let lo = builder
            .build_and(now, i32t.const_int(63, false), "nlo")
            .unwrap();
        let back = builder
            .build_int_sub(i32t.const_int(63, false), lo, "nback")
            .unwrap();
        let back = builder.build_int_z_extend(back, i64t, "nback64").unwrap();
        // `(63 - (now & 63)) * us`, and the slack `us >> 7`.
        let us = qt_us(builder, base, lay);
        let back = builder.build_int_mul(back, us, "nbacks").unwrap();
        let e = builder
            .build_int_sub(a.into_int_value(), back, "send")
            .unwrap();
        // `s + eps < E` as `s < E - eps` (`s` may be the empty queue's i64::MAX elsewhere; here it is a node's time)
        let eps = builder
            .build_right_shift(us, i64t.const_int(7, false), false, "seps")
            .unwrap();
        builder.build_int_sub(e, eps, "sende").unwrap()
    });
    let due = qt_cmp(builder, true, hs, a, "due");
    builder.build_conditional_branch(due, bdue, blater).unwrap();
    builder.position_at_end(blater);
    qt_store(builder, minp, hs);
    builder.build_return(None).unwrap();
    builder.position_at_end(bdue);
    qt_store(builder, qwc(builder, base, lay.pd + QP_CUR, "pcurp"), hs);
    let t = builder
        .build_load(i32t, qw(builder, base, off(lay.tg, h, "tgh"), "tghp"), "t")
        .unwrap()
        .into_int_value();
    let payp = qw(
        builder,
        base,
        builder
            .build_int_add(
                i32t.const_int(lay.pay as u64, false),
                builder
                    .build_int_mul(h, i32t.const_int(lay.p as u64, false), "pm")
                    .unwrap(),
                "pi",
            )
            .unwrap(),
        "payp",
    );
    let cases: Vec<_> = (0..q.targets.len())
        .map(|k| {
            (
                i32t.const_int(k as u64, false),
                llctx.append_basic_block(rf, &format!("t{}", k)),
            )
        })
        .collect();
    builder.build_switch(t, bafter, &cases).unwrap();
    for (k, (_, bb)) in cases.iter().enumerate() {
        builder.position_at_end(*bb);
        if let (Some(e), true) = (send, q.targets[k].host.is_some()) {
            // A host message waits for its own sample (and holds back what follows it).
            let ok = builder
                .build_int_compare(IntPredicate::SLT, hs.into_int_value(), e, "hdue")
                .unwrap();
            let bok = llctx.append_basic_block(rf, &format!("t{}_ok", k));
            let bwait = llctx.append_basic_block(rf, &format!("t{}_wait", k));
            builder.build_conditional_branch(ok, bok, bwait).unwrap();
            builder.position_at_end(bwait);
            qt_store(builder, minp, hs);
            builder.build_return(None).unwrap();
            builder.position_at_end(bok);
        }
        if let Some(d) = q.targets[k].delay {
            // The node's own slot (the first slot holding it), without a scan.
            pd_pool_release(builder, base, lay, q, d as usize, h);
        }
        builder
            .build_call(
                tfns[k],
                &[base.into(), pctx.into(), now.into(), payp.into()],
                "",
            )
            .unwrap();
        if q.targets[k].host.is_some() {
            let hp = qwc(builder, base, lay.hcnt, "hcp");
            let hv = builder.build_load(i32t, hp, "hc").unwrap().into_int_value();
            let hv = builder
                .build_int_sub(hv, i32t.const_int(1, false), "hc1")
                .unwrap();
            builder.build_store(hp, hv).unwrap();
        }
        builder.build_unconditional_branch(bafter).unwrap();
    }
    builder.position_at_end(bafter);
    // the node is still the head: a body links nothing before it (every child's s >= cur, FIFO on equal)
    hv_q_unlink(module, builder, base, h);
    builder.build_unconditional_branch(bloop).unwrap();
    rf
}

/// hvcc mode: clear the first of delay `d`'s 8 slots that holds node `k` (unrolled, branchless; the pd modes use
/// [`pd_pool_release`]).
fn clear_first_slot<'ctx>(
    builder: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    lay: &QLayout,
    q: &pdlang_control::control::QueuePlan,
    d: usize,
    k: IntValue<'ctx>,
) {
    let llctx = k.get_type().get_context();
    let i32t = llctx.i32_type();
    let i1t = llctx.bool_type();
    let m1 = i32t.const_int(u32::MAX as u64, false);
    let mut done = i1t.const_zero();
    for s in 0..q.delays[d].slots as usize {
        let p = qwc(builder, base, sl_word(lay, q, d, s), "slp");
        let v = builder.build_load(i32t, p, "sl").unwrap().into_int_value();
        let hit = builder
            .build_int_compare(IntPredicate::EQ, v, k, "hit")
            .unwrap();
        let nd = builder.build_not(done, "nd").unwrap();
        let m = builder.build_and(hit, nd, "m").unwrap();
        let nv = builder.build_select(m, m1, v, "slv").unwrap();
        builder.build_store(p, nv).unwrap();
        done = builder.build_or(done, m, "done").unwrap();
    }
}

/// A private constant global and its array type.
type QSymGlobal<'ctx> = (
    inkwell::values::GlobalValue<'ctx>,
    inkwell::types::ArrayType<'ctx>,
);

/// The plan's symbol table (`QueuePlan::syms`) as two private constant globals of `module`, created once:
/// `pdlang_qsyms` (every string, NUL-terminated, in id order) and `pdlang_qsymoff` (each id's `u32` offset into it).
pub(super) fn qsym_globals<'ctx>(
    module: &Module<'ctx>,
    syms: &[String],
) -> (QSymGlobal<'ctx>, QSymGlobal<'ctx>) {
    qsym_globals_named(module, syms, "pdlang_qsyms", "pdlang_qsymoff")
}

/// The texts a pd-mode `print` writes for the plan's ids after a message's first word: each as Pd's `atom_string`
/// writes a symbol (src/m_atom.c:83-109, called from `print_anything` / `print_list`, src/x_interface.c:80-135),
/// [`pdlang_control::control::print_sym_text`]. `None` when every text prints as it is.
fn qsym_print_texts(syms: &[String]) -> Option<Vec<String>> {
    let t: Vec<String> = syms
        .iter()
        .map(|s| pdlang_control::control::print_sym_text(s))
        .collect();
    (t.as_slice() != syms).then_some(t)
}

/// [`qsym_globals`] of the texts `syms` under the global names `bname` (the strings) and `oname` (the offsets).
fn qsym_globals_named<'ctx>(
    module: &Module<'ctx>,
    syms: &[String],
    bname: &str,
    oname: &str,
) -> (QSymGlobal<'ctx>, QSymGlobal<'ctx>) {
    let llctx = module.get_context();
    let (i8t, i32t) = (llctx.i8_type(), llctx.i32_type());
    let mut blob: Vec<u8> = Vec::new();
    let mut offs = Vec::with_capacity(syms.len());
    for s in syms {
        offs.push(i32t.const_int(blob.len() as u64, false));
        blob.extend_from_slice(s.as_bytes());
        blob.push(0);
    }
    let bty = i8t.array_type(blob.len() as u32);
    let oty = i32t.array_type(offs.len() as u32);
    let g = |name: &str,
             ty: inkwell::types::ArrayType<'ctx>,
             init: inkwell::values::ArrayValue<'ctx>| {
        module.get_global(name).unwrap_or_else(|| {
            let g = module.add_global(ty, None, name);
            g.set_initializer(&init);
            g.set_constant(true);
            g.set_linkage(Linkage::Private);
            g
        })
    };
    let bytes: Vec<IntValue<'ctx>> = blob
        .iter()
        .map(|c| i8t.const_int(*c as u64, false))
        .collect();
    let gb = g(bname, bty, i8t.const_array(&bytes));
    let go = g(oname, oty, i32t.const_array(&offs));
    ((gb, bty), (go, oty))
}

/// `pdlang_q_symid(const char *s) -> i32`, internal: the id of the string `s` in the plan's symbol table
/// ([`qsym_globals`]), -1 when no id has it (docs/DESIGN-host-abi.md section 5). A linear search in id order, each
/// string compared byte by byte up to its NUL: the static tables are small (a plan's symbols, not a pool), and the
/// search needs no sorted copy of the strings and no libc.
pub(super) fn build_qsym_lookup<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    syms: &[String],
) -> FunctionValue<'ctx> {
    let llctx = module.get_context();
    let (i8t, i32t) = (llctx.i8_type(), llctx.i32_type());
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let f = module.add_function(
        "pdlang_q_symid",
        i32t.fn_type(&[ptrt.into()], false),
        Some(Linkage::Internal),
    );
    let ((gb, bty), (go, oty)) = qsym_globals(module, syms);
    let s = f.get_nth_param(0).unwrap().into_pointer_value();
    let entry = llctx.append_basic_block(f, "entry");
    let bloop = llctx.append_basic_block(f, "sym");
    let bstr = llctx.append_basic_block(f, "str");
    let bcmp = llctx.append_basic_block(f, "cmp");
    let beq = llctx.append_basic_block(f, "eq");
    let bcont = llctx.append_basic_block(f, "cont");
    let bnext = llctx.append_basic_block(f, "next");
    let bhit = llctx.append_basic_block(f, "hit");
    let bnone = llctx.append_basic_block(f, "none");
    let zero = i32t.const_zero();
    let one = i32t.const_int(1, false);
    builder.position_at_end(entry);
    builder.build_unconditional_branch(bloop).unwrap();
    // k: the id tried
    builder.position_at_end(bloop);
    let k = builder.build_phi(i32t, "k").unwrap();
    let more = builder
        .build_int_compare(
            IntPredicate::ULT,
            k.as_basic_value().into_int_value(),
            i32t.const_int(syms.len() as u64, false),
            "more",
        )
        .unwrap();
    builder.build_conditional_branch(more, bstr, bnone).unwrap();
    builder.position_at_end(bstr);
    let kv = k.as_basic_value().into_int_value();
    // SAFETY: k < the table's length.
    let op =
        unsafe { builder.build_in_bounds_gep(oty, go.as_pointer_value(), &[zero, kv], "offp") }
            .unwrap();
    let off = builder
        .build_load(i32t, op, "off")
        .unwrap()
        .into_int_value();
    builder.build_unconditional_branch(bcmp).unwrap();
    // i: the byte compared
    builder.position_at_end(bcmp);
    let i = builder.build_phi(i32t, "i").unwrap();
    let iv = i.as_basic_value().into_int_value();
    // SAFETY: the host's NUL-terminated string, read up to the first byte that differs from the table's string or
    // its NUL; the table's string is NUL-terminated inside the blob.
    let ap = unsafe { builder.build_in_bounds_gep(i8t, s, &[iv], "ap") }.unwrap();
    let a = builder.build_load(i8t, ap, "a").unwrap().into_int_value();
    let oi = builder.build_int_add(off, iv, "oi").unwrap();
    let bp = unsafe { builder.build_in_bounds_gep(bty, gb.as_pointer_value(), &[zero, oi], "bp") }
        .unwrap();
    let bv = builder.build_load(i8t, bp, "b").unwrap().into_int_value();
    let same = builder
        .build_int_compare(IntPredicate::EQ, a, bv, "same")
        .unwrap();
    builder.build_conditional_branch(same, beq, bnext).unwrap();
    builder.position_at_end(beq);
    let end = builder
        .build_int_compare(IntPredicate::EQ, a, i8t.const_zero(), "end")
        .unwrap();
    builder.build_conditional_branch(end, bhit, bcont).unwrap();
    builder.position_at_end(bcont);
    let i1 = builder.build_int_add(iv, one, "i1").unwrap();
    builder.build_unconditional_branch(bcmp).unwrap();
    i.add_incoming(&[(&zero, bstr), (&i1, bcont)]);
    builder.position_at_end(bnext);
    let k1 = builder.build_int_add(kv, one, "k1").unwrap();
    builder.build_unconditional_branch(bloop).unwrap();
    k.add_incoming(&[(&zero, entry), (&k1, bnext)]);
    builder.position_at_end(bhit);
    builder.build_return(Some(&kv)).unwrap();
    builder.position_at_end(bnone);
    builder.build_return(Some(&i32t.const_all_ones())).unwrap();
    f
}

/// The function [`qsym_search`] builds.
pub(super) const QSYM_SEARCH: &str = "pdlang_q_symfind";

/// `pdlang_q_symfind(const char *s) -> i32`, internal, built once per module: the id of the string `s` in the plan's
/// symbol table `syms` ([`qsym_globals`]), -1 when no id has it, by a binary search over `pdlang_qsymsort`, a private
/// constant `u32` array of the ids sorted by their strings' bytes (unsigned, a shorter string first where one is the
/// other's start: `strcmp`'s order), each probe compared byte by byte up to the first difference or the NUL, no libc
/// (docs/DESIGN-externals.md 2.13). Only a module with an arm of the given selector calls it, so no other module holds
/// the index.
pub(super) fn qsym_search<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    syms: &[String],
) -> FunctionValue<'ctx> {
    if let Some(f) = module.get_function(QSYM_SEARCH) {
        return f;
    }
    let llctx = module.get_context();
    let (i8t, i32t) = (llctx.i8_type(), llctx.i32_type());
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let mut order: Vec<usize> = (0..syms.len()).collect();
    order.sort_by(|a, b| syms[*a].as_bytes().cmp(syms[*b].as_bytes()));
    let sty = i32t.array_type(order.len() as u32);
    let sorted: Vec<IntValue<'ctx>> = order
        .iter()
        .map(|k| i32t.const_int(*k as u64, false))
        .collect();
    let gs = module.add_global(sty, None, "pdlang_qsymsort");
    gs.set_initializer(&i32t.const_array(&sorted));
    gs.set_constant(true);
    gs.set_linkage(Linkage::Private);
    let ((gb, bty), (go, oty)) = qsym_globals(module, syms);
    let f = module.add_function(
        QSYM_SEARCH,
        i32t.fn_type(&[ptrt.into()], false),
        Some(Linkage::Internal),
    );
    let saved = builder.get_insert_block();
    let s = f.get_nth_param(0).unwrap().into_pointer_value();
    let bb = |name: &str| llctx.append_basic_block(f, name);
    let (entry, bhead, bmid, bcmp, beq, bcont) = (
        bb("entry"),
        bb("head"),
        bb("mid"),
        bb("cmp"),
        bb("eq"),
        bb("cont"),
    );
    let (bdiff, blt, bgt, bhit, bnone) = (bb("diff"), bb("lt"), bb("gt"), bb("hit"), bb("none"));
    let zero = i32t.const_zero();
    let one = i32t.const_int(1, false);
    builder.position_at_end(entry);
    builder.build_unconditional_branch(bhead).unwrap();
    // [lo, hi): the positions of the sorted index still possible
    builder.position_at_end(bhead);
    let lo = builder.build_phi(i32t, "lo").unwrap();
    let hi = builder.build_phi(i32t, "hi").unwrap();
    let (lov, hiv) = (
        lo.as_basic_value().into_int_value(),
        hi.as_basic_value().into_int_value(),
    );
    let more = builder
        .build_int_compare(IntPredicate::ULT, lov, hiv, "more")
        .unwrap();
    builder.build_conditional_branch(more, bmid, bnone).unwrap();
    builder.position_at_end(bmid);
    let sum = builder.build_int_add(lov, hiv, "sum").unwrap();
    let mid = builder.build_right_shift(sum, one, false, "m").unwrap();
    // SAFETY: lo <= m < hi <= the index's length, and each id of the index is one of the table's.
    let ip = unsafe { builder.build_in_bounds_gep(sty, gs.as_pointer_value(), &[zero, mid], "ip") }
        .unwrap();
    let id = builder.build_load(i32t, ip, "id").unwrap().into_int_value();
    let op = unsafe { builder.build_in_bounds_gep(oty, go.as_pointer_value(), &[zero, id], "op") }
        .unwrap();
    let off = builder
        .build_load(i32t, op, "off")
        .unwrap()
        .into_int_value();
    builder.build_unconditional_branch(bcmp).unwrap();
    // i: the byte compared
    builder.position_at_end(bcmp);
    let i = builder.build_phi(i32t, "i").unwrap();
    let iv = i.as_basic_value().into_int_value();
    // SAFETY: the runtime's NUL-terminated string, read up to the first byte that differs from the table's string
    // or its NUL; the table's string is NUL-terminated inside the blob.
    let ap = unsafe { builder.build_in_bounds_gep(i8t, s, &[iv], "ap") }.unwrap();
    let a = builder.build_load(i8t, ap, "a").unwrap().into_int_value();
    let oi = builder.build_int_add(off, iv, "oi").unwrap();
    let tp = unsafe { builder.build_in_bounds_gep(bty, gb.as_pointer_value(), &[zero, oi], "tp") }
        .unwrap();
    let t = builder.build_load(i8t, tp, "t").unwrap().into_int_value();
    let same = builder
        .build_int_compare(IntPredicate::EQ, a, t, "same")
        .unwrap();
    builder.build_conditional_branch(same, beq, bdiff).unwrap();
    builder.position_at_end(beq);
    let end = builder
        .build_int_compare(IntPredicate::EQ, a, i8t.const_zero(), "end")
        .unwrap();
    builder.build_conditional_branch(end, bhit, bcont).unwrap();
    builder.position_at_end(bcont);
    let i1 = builder.build_int_add(iv, one, "i1").unwrap();
    builder.build_unconditional_branch(bcmp).unwrap();
    i.add_incoming(&[(&zero, bmid), (&i1, bcont)]);
    // the first byte that differs orders the two strings (a NUL first: the shorter one)
    builder.position_at_end(bdiff);
    let less = builder
        .build_int_compare(IntPredicate::ULT, a, t, "less")
        .unwrap();
    builder.build_conditional_branch(less, blt, bgt).unwrap();
    builder.position_at_end(blt);
    builder.build_unconditional_branch(bhead).unwrap();
    builder.position_at_end(bgt);
    let mid1 = builder.build_int_add(mid, one, "m1").unwrap();
    builder.build_unconditional_branch(bhead).unwrap();
    let n = i32t.const_int(order.len() as u64, false);
    lo.add_incoming(&[(&zero, entry), (&lov, blt), (&mid1, bgt)]);
    hi.add_incoming(&[(&n, entry), (&mid, blt), (&hiv, bgt)]);
    builder.position_at_end(bhit);
    builder.build_return(Some(&id)).unwrap();
    builder.position_at_end(bnone);
    builder.build_return(Some(&i32t.const_all_ones())).unwrap();
    if let Some(b) = saved {
        builder.position_at_end(b);
    }
    f
}

/// Code generation of one target body (control::QStmt).
struct QGen<'a, 'ctx> {
    module: &'a Module<'ctx>,
    builder: &'a Builder<'ctx>,
    f: FunctionValue<'ctx>,
    base: PointerValue<'ctx>,
    pctx: PointerValue<'ctx>,
    ts: IntValue<'ctx>,
    pay: PointerValue<'ctx>,
    lay: QLayout,
    q: &'a pdlang_control::control::QueuePlan,
    msk: &'a [f32],
    tfns: &'a [FunctionValue<'ctx>],
    /// The shared dispatch bodies' functions (`QueuePlan::procs`).
    pfns: &'a [FunctionValue<'ctx>],
    /// The increment cells of pd-mode (`-fcompat=libpd`) phasor~s; empty in hvcc mode.
    pd_cells: &'a [CellId],
    /// The enclosing loops, innermost last: each one's header block and its carried locals' entry allocas.
    loops: std::cell::RefCell<
        Vec<(
            inkwell::basic_block::BasicBlock<'ctx>,
            Vec<PointerValue<'ctx>>,
        )>,
    >,
    /// The functions of the enclosing re-entrant procedures (`QStmt::Reentrant`), innermost last: a
    /// `QStmt::CallSelf` calls one of them.
    reent: Vec<FunctionValue<'ctx>>,
}

impl<'a, 'ctx> QGen<'a, 'ctx> {
    /// read-only queue table `t` ([`pdlang_control::control::QueuePlan::tables`]) as a private constant
    /// `[len x float]` global `pdlang_qtab<t>` holding its exact binary32 contents (created once per module).
    fn table_global(&self, t: u32) -> inkwell::values::GlobalValue<'ctx> {
        let name = format!("pdlang_qtab{}", t);
        if let Some(g) = self.module.get_global(&name) {
            return g;
        }
        let f32t = self.module.get_context().f32_type();
        let data = &self.q.tables[t as usize];
        let vals: Vec<FloatValue<'ctx>> =
            data.iter().map(|x| f32t.const_float(*x as f64)).collect();
        let aty = f32t.array_type(data.len() as u32);
        let g = self.module.add_global(aty, None, &name);
        g.set_initializer(&f32t.const_array(&vals));
        g.set_constant(true);
        g.set_linkage(Linkage::Private);
        g
    }

    /// The string of the run-time symbol whose id is the f32 value `v` ([`pdlang_control::control::QAtom::Id`]): the
    /// plan's symbol table as two private constant globals created once per module, `pdlang_qsyms` (every string,
    /// NUL-terminated, in id order) and `pdlang_qsymoff` (each id's `u32` offset into it).
    /// The text of the run-time id `v`; `quoted`: as a pd-mode `print` writes it, from the table of
    /// [`qsym_print_texts`] when some text needs a quote. The plan's own table also names sends and receives and
    /// stays raw.
    fn sym_ptr(&self, v: FloatValue<'ctx>, quoted: bool) -> PointerValue<'ctx> {
        let i32t = self.module.get_context().i32_type();
        let pr = quoted.then(|| qsym_print_texts(&self.q.syms)).flatten();
        let ((gb, bty), (go, oty)) = match pr {
            Some(t) => qsym_globals_named(self.module, &t, "pdlang_qsyms_pr", "pdlang_qsymoff_pr"),
            None => qsym_globals(self.module, &self.q.syms),
        };
        let b = self.builder;
        let id = b.build_float_to_unsigned_int(v, i32t, "sym.id").unwrap();
        // SAFETY: an id is an index of the table (`QueuePlan::syms`), so both reads are inside the globals.
        let op = unsafe {
            b.build_in_bounds_gep(
                oty,
                go.as_pointer_value(),
                &[i32t.const_zero(), id],
                "sym.op",
            )
        }
        .unwrap();
        let off = b.build_load(i32t, op, "sym.off").unwrap().into_int_value();
        unsafe {
            b.build_in_bounds_gep(
                bty,
                gb.as_pointer_value(),
                &[i32t.const_zero(), off],
                "sym.p",
            )
        }
        .unwrap()
    }

    fn v(
        &self,
        v: &pdlang_control::control::QV,
        loc: &std::collections::HashMap<u32, FloatValue<'ctx>>,
    ) -> FloatValue<'ctx> {
        use pdlang_control::control::QV;
        let f32t = self.module.get_context().f32_type();
        match v {
            QV::K(x) => f32t.const_float(*x as f64),
            QV::L(i) => *loc.get(i).expect("local defined before use"),
        }
    }

    /// Rule P: the ts a `print` reports. hvcc mode: the delivery sample. pd mode: Pd's logical time,
    /// the dispatched node's `s` (the 4r word `cur`) as a sample ([`pd_print_ts_ir`] with the 4r word `TPT`).
    fn print_ts(&self) -> IntValue<'ctx> {
        if !self.q.pd {
            return self.ts;
        }
        let b = self.builder;
        if self.lay.sc.is_some() {
            // Sample clock: the sample of `cur`, `(u32)(cur >> k)`. `(u32)((cur + eps) / us)`,
            // `eps = us >> 7` (`control::sclock_sample`; an i64 division, prints and host outputs only).
            let llctx = self.module.get_context();
            let i64t = llctx.i64_type();
            let cur = qt_load(
                b,
                qwc(b, self.base, self.lay.pd + QP_CUR, "prcurp"),
                &self.lay,
                "prcur",
            )
            .into_int_value();
            let us = qt_us(b, self.base, &self.lay);
            let eps = b
                .build_right_shift(us, i64t.const_int(7, false), false, "preps0")
                .unwrap();
            let cur = b.build_int_add(cur, eps, "preps").unwrap();
            let sh = b.build_int_unsigned_div(cur, us, "prsh").unwrap();
            return b.build_int_truncate(sh, llctx.i32_type(), "prts").unwrap();
        }
        let cur = load_f64(
            b,
            qwc(b, self.base, self.lay.pd + QP_CUR, "prcurp"),
            "prcur",
        );
        let tpt = load_f64(
            b,
            qwc(b, self.base, self.lay.pd + QP_TPT, "prtptp"),
            "prtpt",
        );
        pd_print_ts_ir(self.module, b, cur, tpt, "prts")
    }

    /// The dispatched node's pd time `cur` and a pd-mode control `line`'s time cell `w`
    /// (cells index), as `(cur, t)` (f64, or the sample clock's i64).
    fn pl_times(
        &self,
        w: usize,
        nm: &str,
    ) -> (
        inkwell::values::BasicValueEnum<'ctx>,
        inkwell::values::BasicValueEnum<'ctx>,
    ) {
        let b = self.builder;
        let cur = qt_load(
            b,
            qwc(b, self.base, self.lay.pd + QP_CUR, "pl.curp"),
            &self.lay,
            "pl.cur",
        );
        let t = qt_load(b, qwc(b, self.base, self.lay.cw(w), nm), &self.lay, nm);
        (cur, t)
    }

    /// `x - y` of two pd times as an f64 (the sample clock's i64 difference converted).
    fn pl_diff(
        &self,
        x: inkwell::values::BasicValueEnum<'ctx>,
        y: inkwell::values::BasicValueEnum<'ctx>,
    ) -> FloatValue<'ctx> {
        use inkwell::values::BasicValueEnum;
        let b = self.builder;
        let f64t = self.module.get_context().f64_type();
        match (x, y) {
            (BasicValueEnum::IntValue(x), BasicValueEnum::IntValue(y)) => {
                let d = b.build_int_sub(x, y, "pl.di").unwrap();
                b.build_signed_int_to_float(d, f64t, "pl.d").unwrap()
            }
            (x, y) => b
                .build_float_sub(x.into_float_value(), y.into_float_value(), "pl.d")
                .unwrap(),
        }
    }

    /// A pd-mode control `line`'s value at `cur` (cells from `c`), `control::pd_line_value`:
    /// `(float)((double)(float)(t - s) * inv * (cur - prev) + (double)s)`.
    ///
    /// Under `-fprecision=single` the same operations in binary32, `((t - s) * (float) inv) * (float) (cur -
    /// prev) + s`: the time difference (a double, or the sample clock's i64) and `inv` (a double per clock unit)
    /// stay the clock's and are each rounded to float once, at their use.
    fn pl_value(&self, c: usize) -> FloatValue<'ctx> {
        use inkwell::values::BasicValueEnum;
        let b = self.builder;
        let llctx = self.module.get_context();
        let (f32t, f64t) = (llctx.f32_type(), llctx.f64_type());
        let (cur, prev) = self.pl_times(c + pdlang_control::control::PL_PREV as usize, "pl.prev");
        let ldv = |k: u32, nm: &str| {
            b.build_load(f32t, qwc(b, self.base, self.lay.cw(c) + k as usize, nm), nm)
                .unwrap()
                .into_float_value()
        };
        let invp = || {
            qwc(
                b,
                self.base,
                self.lay.cw(c) + pdlang_control::control::PL_INV as usize,
                "pl.invp",
            )
        };
        if single_precision() {
            let d = match (cur, prev) {
                (BasicValueEnum::IntValue(x), BasicValueEnum::IntValue(y)) => {
                    let di = b.build_int_sub(x, y, "pl.di").unwrap();
                    b.build_signed_int_to_float(di, f32t, "pl.df").unwrap()
                }
                (x, y) => {
                    let dd = b
                        .build_float_sub(x.into_float_value(), y.into_float_value(), "pl.d")
                        .unwrap();
                    b.build_float_trunc(dd, f32t, "pl.df").unwrap()
                }
            };
            let s = ldv(pdlang_control::control::PL_SET, "pl.s");
            let t = ldv(pdlang_control::control::PL_TARGET, "pl.t");
            let inv = load_f64(b, invp(), "pl.inv");
            let invf = b.build_float_trunc(inv, f32t, "pl.invf").unwrap();
            let ts = b.build_float_sub(t, s, "pl.ts").unwrap();
            let m1 = b.build_float_mul(ts, invf, "pl.m1").unwrap();
            let m2 = b.build_float_mul(m1, d, "pl.m2").unwrap();
            return b.build_float_add(m2, s, "pl.v").unwrap();
        }
        let d = self.pl_diff(cur, prev);
        let ld = |k: u32, nm: &str| {
            b.build_load(f32t, qwc(b, self.base, self.lay.cw(c) + k as usize, nm), nm)
                .unwrap()
                .into_float_value()
        };
        let s = ld(pdlang_control::control::PL_SET, "pl.s");
        let t = ld(pdlang_control::control::PL_TARGET, "pl.t");
        let inv = load_f64(
            b,
            qwc(
                b,
                self.base,
                self.lay.cw(c) + pdlang_control::control::PL_INV as usize,
                "pl.invp",
            ),
            "pl.inv",
        );
        let ts = b.build_float_sub(t, s, "pl.ts").unwrap();
        let tsd = b.build_float_ext(ts, f64t, "pl.tsd").unwrap();
        let m1 = b.build_float_mul(tsd, inv, "pl.m1").unwrap();
        let m2 = b.build_float_mul(m1, d, "pl.m2").unwrap();
        let sd = b.build_float_ext(s, f64t, "pl.sd").unwrap();
        let a = b.build_float_add(m2, sd, "pl.a").unwrap();
        b.build_float_trunc(a, f32t, "pl.v").unwrap()
    }

    /// `clock_gettimesince(targettime)` in ms, `(cur - targettime) / 14112` (the sample clock: the i64
    /// difference over `14112 << k`, in double).
    fn pl_since(&self, c: usize) -> FloatValue<'ctx> {
        let b = self.builder;
        let f64t = self.module.get_context().f64_type();
        let (cur, tt) = self.pl_times(c + pdlang_control::control::PL_TTIME as usize, "pl.tt");
        let d = self.pl_diff(cur, tt);
        let unit = match self.lay.sc {
            Some(k) => pdlang_control::control::sclock_ms_unit(k) as f64,
            None => pdlang_control::control::PD_UNITS_PER_MS,
        };
        b.build_float_div(d, f64t.const_float(unit), "pl.since")
            .unwrap()
    }

    fn ldi(&self, w: usize, nm: &str) -> IntValue<'ctx> {
        let i32t = self.module.get_context().i32_type();
        self.builder
            .build_load(i32t, qwc(self.builder, self.base, w, nm), nm)
            .unwrap()
            .into_int_value()
    }

    /// A new internal function `void pdlang_q_r<n>(ptr base, ptr ctx, i32 ts, float x nparams)` for a re-entrant
    /// procedure, `n` the first unused number.
    fn reent_fn(&self, nparams: usize) -> FunctionValue<'ctx> {
        let llctx = self.module.get_context();
        let ptrt = llctx.ptr_type(AddressSpace::default());
        let mut ps: Vec<inkwell::types::BasicMetadataTypeEnum> =
            vec![ptrt.into(), ptrt.into(), llctx.i32_type().into()];
        ps.extend(
            (0..nparams)
                .map(|_| -> inkwell::types::BasicMetadataTypeEnum { llctx.f32_type().into() }),
        );
        let mut k = 0;
        while self
            .module
            .get_function(&format!("pdlang_q_r{}", k))
            .is_some()
        {
            k += 1;
        }
        self.module.add_function(
            &format!("pdlang_q_r{}", k),
            llctx.void_type().fn_type(&ps, false),
            Some(Linkage::Internal),
        )
    }

    /// A call of procedure function `pf` with the dispatch's base, ctx and ts and the values of `args`.
    fn call_reent(
        &self,
        pf: FunctionValue<'ctx>,
        args: &[pdlang_control::control::QV],
        loc: &std::collections::HashMap<u32, FloatValue<'ctx>>,
    ) {
        let mut av: Vec<inkwell::values::BasicMetadataValueEnum> =
            vec![self.base.into(), self.pctx.into(), self.ts.into()];
        av.extend(
            args.iter()
                .map(|a| -> inkwell::values::BasicMetadataValueEnum { self.v(a, loc).into() }),
        );
        self.builder.build_call(pf, &av, "").unwrap();
    }

    /// Whether the current block already ends in a terminator (a `Recur`'s branch back to its loop header).
    fn terminated(&self) -> bool {
        self.builder
            .get_insert_block()
            .and_then(|bb| bb.get_terminator())
            .is_some()
    }

    /// Lower a body's statements in order: one `match` on the statement, each arm calling the function of its
    /// family (the pd modes' `LineSet` and `LineStop` arms before hvcc's, by the same guard).
    fn stmts(
        &self,
        body: &[pdlang_control::control::QStmt],
        loc: &mut std::collections::HashMap<u32, FloatValue<'ctx>>,
    ) {
        use pdlang_control::control::QStmt;
        for s in body {
            assert!(
                !self.terminated(),
                "a statement follows a Recur on its path (internal)"
            );
            match s {
                QStmt::Let(i, e) => {
                    let v = self.let_value(e, loc);
                    loc.insert(*i, v);
                }
                QStmt::Store(..)
                | QStmt::StoreAt { .. }
                | QStmt::Fill { .. }
                | QStmt::Normalize { .. } => self.stmt_store(s, loc),
                QStmt::If(..) => self.stmt_if(s, loc),
                QStmt::Print { .. } => self.stmt_print(s, loc),
                QStmt::HostSend { .. } => self.stmt_host_send(s, loc),
                QStmt::Sched { .. } => self.stmt_sched(s, loc),
                QStmt::Clear(_) | QStmt::Flush(_) => self.stmt_clear_flush(s),
                QStmt::SetMs { .. } => self.stmt_set_ms(s, loc),
                QStmt::SetSamples { .. } => self.stmt_set_samples(s, loc),
                QStmt::SetInc { .. } | QStmt::SetBits { .. } => self.stmt_set_inc(s, loc),
                QStmt::PdSeed { .. } | QStmt::HvPhase { .. } => self.stmt_phase(s, loc),
                QStmt::PdLineRamp { .. } | QStmt::PdLineInv(_) | QStmt::PdLineStop(_) => {
                    self.stmt_pd_line(s, loc)
                }
                QStmt::PdVline { .. } => self.stmt_pd_vline(s, loc),
                QStmt::PdTimerSet(_) => self.stmt_pd_timer_set(s),
                QStmt::LineSet { .. } if self.q.pd => self.stmt_pd_line_set(s, loc),
                QStmt::LineStop(_) if self.q.pd => self.stmt_pd_line_stop(s),
                QStmt::LineSet { .. } | QStmt::LineStop(_) => self.stmt_hv_line(s, loc),
                QStmt::Call { .. } | QStmt::Loop { .. } => self.stmt_call_loop(s, loc),
                QStmt::ExtCall { .. } | QStmt::Reentrant { .. } | QStmt::CallSelf { .. } => {
                    self.stmt_reentrant(s, loc)
                }
                QStmt::Recur(_) => self.stmt_recur(s, loc),
            }
        }
    }

    /// A `Let`'s value: the loads, arithmetic and `random` draws here, the other readers in the `let_*` function of
    /// their family.
    fn let_value(
        &self,
        e: &pdlang_control::control::QE,
        loc: &std::collections::HashMap<u32, FloatValue<'ctx>>,
    ) -> FloatValue<'ctx> {
        use pdlang_control::control::QE;
        let b = self.builder;
        let llctx = self.module.get_context();
        let i32t = llctx.i32_type();
        let i64t = llctx.i64_type();
        let f32t = llctx.f32_type();
        match e {
            QE::Load(c) => b
                .build_load(
                    f32t,
                    qwc(b, self.base, self.lay.cw((*c).index()), "cellp"),
                    "cell",
                )
                .unwrap()
                .into_float_value(),
            QE::Sr => b
                .build_load(f32t, qwc(b, self.base, self.lay.sr, "srp"), "sr")
                .unwrap()
                .into_float_value(),
            QE::Now => b.build_unsigned_int_to_float(self.ts, f32t, "now").unwrap(),
            QE::Pay(j) => {
                // SAFETY: j < npay <= max_pay, inside the node's payload.
                let p = unsafe {
                    b.build_in_bounds_gep(
                        i32t,
                        self.pay,
                        &[i32t.const_int(*j as u64, false)],
                        "payj",
                    )
                }
                .unwrap();
                b.build_load(f32t, p, "pay").unwrap().into_float_value()
            }
            QE::Bin(op, x, y) => {
                let x = self.v(x, loc);
                let y = self.v(y, loc);
                self.bin(*op, x, y)
            }
            // Every other control unop on a run-time value.
            QE::Un(op, x) => {
                let x = self.v(x, loc);
                self.un(*op, x)
            }
            // hv_floor_f / hv_ceil_f = floorf / ceilf (llvm.floor / llvm.ceil).
            QE::Floor(x) | QE::Ceil(x) => {
                let x = self.v(x, loc);
                let nm = if matches!(e, QE::Floor(_)) {
                    "llvm.floor.f32"
                } else {
                    "llvm.ceil.f32"
                };
                let fty = f32t.fn_type(&[f32t.into()], false);
                let f = self
                    .module
                    .get_function(nm)
                    .unwrap_or_else(|| self.module.add_function(nm, fty, None));
                b.build_call(f, &[x.into()], "fl")
                    .unwrap()
                    .try_as_basic_value()
                    .basic()
                    .expect("float")
                    .into_float_value()
            }
            // cRandom_onMessage inlet 0 ([R4]) on the cell's u32 state.
            QE::Rand(c) => {
                let p = qwc(b, self.base, self.lay.cw((*c).index()), "rndp");
                let st = b.build_load(i32t, p, "rnd.s").unwrap().into_int_value();
                let s64 = b.build_int_z_extend(st, i64t, "rnd.s64").unwrap();
                let pr = b
                    .build_int_mul(s64, i64t.const_int(279_470_273, false), "rnd.mul")
                    .unwrap();
                let r = b
                    .build_int_unsigned_rem(pr, i64t.const_int(4_294_967_291, false), "rnd.rem")
                    .unwrap();
                let s = b.build_int_truncate(r, i32t, "rnd.new").unwrap();
                b.build_store(p, s).unwrap();
                let sh = b
                    .build_right_shift(s, i32t.const_int(9, false), false, "rnd.sh")
                    .unwrap();
                let fl = b.build_unsigned_int_to_float(sh, f32t, "rnd.f").unwrap();
                let k = pdlang_control::control::c_float_literal(0.000_000_119_209_29);
                b.build_float_mul(fl, f32t.const_float(k as f64), "rnd.v")
                    .unwrap()
            }
            QE::PdLineVal(_)
            | QE::Expr(..)
            | QE::PdExpr(..)
            | QE::PdLineDone(_)
            | QE::PdLineGo(_) => self.let_line_expr(e, loc),
            QE::PdTimer(_) | QE::PdVSnap(_) => self.let_clock(e),
            QE::PdRand(_) => self.let_pd_rand(e),
            QE::TabRead(..) | QE::PdIdx(..) | QE::CellAt(..) | QE::CellRange(..) => {
                self.let_tab(e, loc)
            }
            QE::CellAtL(..) | QE::CellRangeL(..) | QE::Cell4L(..) | QE::CellQuant(..) => {
                self.let_cells_l(e, loc)
            }
            QE::PdArrRand(_) | QE::PdTab4(..) | QE::Cell4(..) => self.let_tab4(e, loc),
        }
    }

    /// A `Let`'s pd-mode control `line` reader or control `expr`.
    fn let_line_expr(
        &self,
        e: &pdlang_control::control::QE,
        loc: &std::collections::HashMap<u32, FloatValue<'ctx>>,
    ) -> FloatValue<'ctx> {
        use inkwell::FloatPredicate as FP;
        use pdlang_control::control::QE;
        let b = self.builder;
        let llctx = self.module.get_context();
        let i32t = llctx.i32_type();
        let f32t = llctx.f32_type();
        let f64t = llctx.f64_type();
        match e {
            // A pd-mode control `line` (control::pd_line_value /
            // pd_line_done / pd_line_go).
            QE::PdLineVal(c) => self.pl_value((*c).index()),
            // A control `expr` with hvcc's C typing.
            QE::Expr(e, xs) => {
                let a: Vec<FloatValue<'ctx>> = xs.iter().map(|x| self.v(x, loc)).collect();
                super::sigexpr::emit_ctl_expr(e, &a, self.module, b)
            }
            // A pd-mode control `expr` with Pd's x_vexp semantics.
            QE::PdExpr(e, xs) => {
                let a: Vec<FloatValue<'ctx>> = xs.iter().map(|x| self.v(x, loc)).collect();
                super::sigexpr::emit_pd_ctl_expr(e, &a, self.module, b)
            }
            QE::PdLineDone(c) => {
                let since = self.pl_since((*c).index());
                let done = b
                    .build_float_compare(
                        FP::OGT,
                        since,
                        f64t.const_float(pdlang_control::control::PD_LINE_DONE_SINCE),
                        "pl.done",
                    )
                    .unwrap();
                b.build_select(
                    done,
                    f32t.const_float(1.0),
                    f32t.const_float(0.0),
                    "pl.donef",
                )
                .unwrap()
                .into_float_value()
            }
            QE::PdLineGo(c) => {
                // msectogo = -since, rounded to the f32 at or above it (positive here).
                let since = self.pl_since((*c).index());
                let x = b.build_float_neg(since, "pl.go").unwrap();
                let f = b.build_float_trunc(x, f32t, "pl.gof").unwrap();
                let fe = b.build_float_ext(f, f64t, "pl.goe").unwrap();
                let lt = b.build_float_compare(FP::OLT, fe, x, "pl.golt").unwrap();
                let fb = b
                    .build_bit_cast(f, i32t, "pl.gob")
                    .unwrap()
                    .into_int_value();
                let up = b
                    .build_int_add(fb, i32t.const_int(1, false), "pl.goub")
                    .unwrap();
                let upf = b
                    .build_bit_cast(up, f32t, "pl.gou")
                    .unwrap()
                    .into_float_value();
                b.build_select(lt, upf, f, "pl.gov")
                    .unwrap()
                    .into_float_value()
            }
            _ => unreachable!("let_line_expr: a pd control line reader or expr"),
        }
    }

    /// A `Let`'s clock reader: a pd-mode `timer`'s elapsed time, a `vsnapshot~`.
    fn let_clock(&self, e: &pdlang_control::control::QE) -> FloatValue<'ctx> {
        use pdlang_control::control::QE;
        let b = self.builder;
        let llctx = self.module.get_context();
        let f32t = llctx.f32_type();
        match e {
            // Pd's timer_bang2 (x_time.c:368-372, control::pd_timer_value):
            // (float)((cur - start) / 14112), start the f64 in cells c, c + 1 (pd-mode plans only).
            QE::PdTimer(c) if self.lay.sc.is_some() => {
                // Sample clock: `(float)(cur - start) / (per * 2^k)`, start the i64 in
                // cells c, c + 1. `(float)(cur - start) / (float)(14112 << k)`
                // (`control::sclock_timer_ms`).
                let ms_unit = pdlang_control::control::sclock_ms_unit(self.lay.sc.expect("sclock"));
                let cur = qt_load(
                    b,
                    qwc(b, self.base, self.lay.pd + QP_CUR, "ptm.curp"),
                    &self.lay,
                    "ptm.cur",
                )
                .into_int_value();
                let st = qt_load(
                    b,
                    qwc(b, self.base, self.lay.cw((*c).index()), "ptm.sp"),
                    &self.lay,
                    "ptm.s",
                )
                .into_int_value();
                let d = b.build_int_sub(cur, st, "ptm.d").unwrap();
                let unit = self.q.timer_unit(*c);
                if unit == 1.0 {
                    let df = b.build_signed_int_to_float(d, f32t, "ptm.df").unwrap();
                    b.build_float_div(df, f32t.const_float(ms_unit as f64), "ptm.v")
                        .unwrap()
                } else {
                    // A creation time unit: `(double) d / (ms_unit * unit)`, as an f32
                    // (`control::sclock_timer_ms_u`).
                    let f64t = self.module.get_context().f64_type();
                    let df = b.build_signed_int_to_float(d, f64t, "ptm.df").unwrap();
                    let q = b
                        .build_float_div(
                            df,
                            f64t.const_float(ms_unit as f64 * unit as f64),
                            "ptm.q",
                        )
                        .unwrap();
                    b.build_float_trunc(q, f32t, "ptm.v").unwrap()
                }
            }
            QE::PdTimer(c) => {
                let cur = load_f64(
                    b,
                    qwc(b, self.base, self.lay.pd + QP_CUR, "ptm.curp"),
                    "ptm.cur",
                );
                let st = load_f64(
                    b,
                    qwc(b, self.base, self.lay.cw((*c).index()), "ptm.sp"),
                    "ptm.s",
                );
                let d = b.build_float_sub(cur, st, "ptm.d").unwrap();
                let q = b
                    .build_float_div(
                        d,
                        self.module.get_context().f64_type().const_float(
                            pdlang_control::control::PD_UNITS_PER_MS * self.q.timer_unit(*c) as f64,
                        ),
                        "ptm.q",
                    )
                    .unwrap();
                b.build_float_trunc(q, f32t, "ptm.v").unwrap()
            }
            QE::PdVSnap(c) => self.pd_vsnap((*c).get()),
            _ => unreachable!("let_clock: a timer or vsnapshot~ reader"),
        }
    }

    /// A `Let`'s Pd `random` draw.
    fn let_pd_rand(&self, e: &pdlang_control::control::QE) -> FloatValue<'ctx> {
        use pdlang_control::control::QE;
        let b = self.builder;
        let llctx = self.module.get_context();
        let i32t = llctx.i32_type();
        let f32t = llctx.f32_type();
        let f64t = llctx.f64_type();
        match e {
            // Pd's random_bang (x_misc.c:67-77) on x_state (cell c, u32)
            // and x_f (cell c + 1, f32), `pdlang_control::control::pd_random_step` in IR. The range is
            // trunc(x_f) for 1 <= x_f < 2^31, else 1 (gcc x86-64's cvttss2si gives INT_MIN out of
            // range, which `n < 1` maps to 1); the product is in double, as Pd's.
            QE::PdRand(c) => {
                let p = qwc(b, self.base, self.lay.cw((*c).index()), "prnd.p");
                let pf = qwc(b, self.base, self.lay.cw((*c).index()) + 1, "prnd.pf");
                let st = b.build_load(i32t, p, "prnd.s").unwrap().into_int_value();
                let xf = b.build_load(f32t, pf, "prnd.f").unwrap().into_float_value();
                let ge1 = b
                    .build_float_compare(
                        inkwell::FloatPredicate::OGE,
                        xf,
                        f32t.const_float(1.0),
                        "prnd.ge1",
                    )
                    .unwrap();
                let lt = b
                    .build_float_compare(
                        inkwell::FloatPredicate::OLT,
                        xf,
                        f32t.const_float(2_147_483_648.0),
                        "prnd.lt",
                    )
                    .unwrap();
                let ok = b.build_and(ge1, lt, "prnd.ok").unwrap();
                // Clamp first so fptosi never sees an out-of-range value (poison).
                let xs = b
                    .build_select(ok, xf, f32t.const_float(1.0), "prnd.xs")
                    .unwrap()
                    .into_float_value();
                let range = b.build_float_to_signed_int(xs, i32t, "prnd.range").unwrap();
                let s = b
                    .build_int_add(
                        b.build_int_mul(st, i32t.const_int(472_940_017, false), "prnd.m")
                            .unwrap(),
                        i32t.const_int(832_416_023, false),
                        "prnd.new",
                    )
                    .unwrap();
                b.build_store(p, s).unwrap();
                let rd = b.build_signed_int_to_float(range, f64t, "prnd.rd").unwrap();
                let sd = b.build_unsigned_int_to_float(s, f64t, "prnd.sd").unwrap();
                let pr = b.build_float_mul(rd, sd, "prnd.pr").unwrap();
                let sc = b
                    .build_float_mul(pr, f64t.const_float(1.0 / 4_294_967_296.0), "prnd.sc")
                    .unwrap();
                let nv = b.build_float_to_signed_int(sc, i32t, "prnd.nv").unwrap();
                let over = b
                    .build_int_compare(inkwell::IntPredicate::SGE, nv, range, "prnd.over")
                    .unwrap();
                let rm1 = b
                    .build_int_sub(range, i32t.const_int(1, false), "prnd.rm1")
                    .unwrap();
                let nv = b
                    .build_select(over, rm1, nv, "prnd.cl")
                    .unwrap()
                    .into_int_value();
                b.build_signed_int_to_float(nv, f32t, "prnd.v").unwrap()
            }
            _ => unreachable!("let_pd_rand: a Pd random draw"),
        }
    }

    /// A `Let`'s table reader: a read-only table's point, Pd's table index, a cell's point or range.
    fn let_tab(
        &self,
        e: &pdlang_control::control::QE,
        loc: &std::collections::HashMap<u32, FloatValue<'ctx>>,
    ) -> FloatValue<'ctx> {
        use pdlang_control::control::QE;
        let b = self.builder;
        let llctx = self.module.get_context();
        let i32t = llctx.i32_type();
        let f32t = llctx.f32_type();
        match e {
            // hTable_getBuffer(t)[(hv_uint32_t) f] of a read-only table: a
            // private constant global (not state); reached only under QCond::TabIn (in range).
            QE::TabRead(t, x) => {
                let x = self.v(x, loc);
                let g = self.table_global(*t);
                let ix = b.build_float_to_unsigned_int(x, i32t, "tab.i").unwrap();
                let len = self.q.tables[*t as usize].len() as u64;
                let aty = f32t.array_type(len as u32);
                // SAFETY: ix < len (the TabIn guard), inside the global.
                let p = unsafe {
                    b.build_in_bounds_gep(
                        aty,
                        g.as_pointer_value(),
                        &[i32t.const_zero(), ix],
                        "tab.p",
                    )
                }
                .unwrap();
                b.build_load(f32t, p, "tab.v").unwrap().into_float_value()
            }
            // Pd's control-table index, `int n = f` (cvttss2si) clamped to 0 .. len - 1.
            QE::PdIdx(len, x) => {
                let x = self.v(x, loc);
                let n = self.x86_cvtt(x);
                let top = i32t.const_int((*len).max(1) as u64 - 1, false);
                let neg = b
                    .build_int_compare(IntPredicate::SLT, n, i32t.const_zero(), "pti.neg")
                    .unwrap();
                let over = b
                    .build_int_compare(IntPredicate::SGT, n, top, "pti.over")
                    .unwrap();
                let n = b
                    .build_select(over, top, n, "pti.hi")
                    .unwrap()
                    .into_int_value();
                let n = b
                    .build_select(neg, i32t.const_zero(), n, "pti.lo")
                    .unwrap()
                    .into_int_value();
                b.build_signed_int_to_float(n, f32t, "pti.f").unwrap()
            }
            // A run-time-written table's point, cells base .. base + len (idx a PdIdx value;
            // clamped again here so every input stays inside the block).
            QE::CellAt(base, len, x) => {
                let p = self.mtab_ptr((*base).get(), *len, x, loc);
                b.build_load(f32t, p, "mtab.v").unwrap().into_float_value()
            }
            // A loop over a run-time-written table's points.
            QE::CellRange(op, base, len, o, k) => {
                let lenv = i32t.const_int(*len as u64, false);
                self.cell_range(*op, (*base).get(), lenv, o, k, loc)
            }
            _ => unreachable!("let_tab: a table or cell reader"),
        }
    }

    /// A `Let`'s reader of a host-loaded `-resize` table (a point, a range, a 4-point read) or `array quantile` /
    /// `array random`'s walk over a table's cells.
    fn let_cells_l(
        &self,
        e: &pdlang_control::control::QE,
        loc: &std::collections::HashMap<u32, FloatValue<'ctx>>,
    ) -> FloatValue<'ctx> {
        use pdlang_control::control::QE;
        let b = self.builder;
        let llctx = self.module.get_context();
        let i32t = llctx.i32_type();
        let f32t = llctx.f32_type();
        match e {
            // A host-loaded `-resize` table's readers: as `CellAt` / `CellRange` / `Cell4`, the length
            // the run-time value `n` (its length cell), the points the host's buffer (the block's base).
            QE::CellAtL(base, n, x) => {
                let n = self.fptosi_sat(self.v(n, loc));
                let i = self.x86_cvtt(self.v(x, loc));
                let top = b
                    .build_int_sub(n, i32t.const_int(1, false), "ptl.top")
                    .unwrap();
                let over = b
                    .build_int_compare(IntPredicate::SGT, i, top, "ptl.over")
                    .unwrap();
                let i = b
                    .build_select(over, top, i, "ptl.hi")
                    .unwrap()
                    .into_int_value();
                let neg = b
                    .build_int_compare(IntPredicate::SLT, i, i32t.const_zero(), "ptl.neg")
                    .unwrap();
                let i = b
                    .build_select(neg, i32t.const_zero(), i, "ptl.lo")
                    .unwrap()
                    .into_int_value();
                let (rb, w0) = q_run(b, self.base, &self.lay, (*base).get(), "ptl.b");
                let w = b
                    .build_int_add(i, i32t.const_int(w0 as u64, false), "ptl.w")
                    .unwrap();
                b.build_load(f32t, qw(b, rb, w, "ptl.p"), "ptl.v")
                    .unwrap()
                    .into_float_value()
            }
            QE::CellRangeL(op, base, n, o, k) => {
                let lenv = self.fptosi_sat(self.v(n, loc));
                self.cell_range(*op, (*base).get(), lenv, o, k, loc)
            }
            QE::Cell4L(base, n, x) => {
                let n = self.fptosi_sat(self.v(n, loc));
                let x = self.v(x, loc);
                let (rb, w0) = q_run(b, self.base, &self.lay, (*base).get(), "tr4l.b");
                let w0 = w0 as u64;
                self.tab4(0, Some(n), x, &|j| {
                    let w = b
                        .build_int_add(j, i32t.const_int(w0, false), "tr4l.w")
                        .unwrap();
                    b.build_load(f32t, qw(b, rb, w, "tr4l.p"), "tr4l.v")
                        .unwrap()
                        .into_float_value()
                })
            }
            // `array quantile` / `array random`'s walk over a table's cells.
            QE::CellQuant(base, len, o, k, x) => self.cell_quant((*base).get(), *len, o, k, x, loc),
            _ => unreachable!("let_cells_l: a resizable table's reader or array quantile"),
        }
    }

    /// A `Let`'s `array random` draw or 4-point table read (Pd's `tabread4`).
    fn let_tab4(
        &self,
        e: &pdlang_control::control::QE,
        loc: &std::collections::HashMap<u32, FloatValue<'ctx>>,
    ) -> FloatValue<'ctx> {
        use pdlang_control::control::QE;
        let b = self.builder;
        let llctx = self.module.get_context();
        let i32t = llctx.i32_type();
        let f32t = llctx.f32_type();
        let f64t = llctx.f64_type();
        match e {
            // `array random`'s draw (`array_random_bang`, x_array.c:742-752): the u32 state
            // step, then `(1./4294967296.0) * (double) x_state` rounded to f32. No fast-math flag.
            QE::PdArrRand(c) => {
                let p = qwc(b, self.base, self.lay.cw((*c).index()), "parnd.p");
                let st = b.build_load(i32t, p, "parnd.s").unwrap().into_int_value();
                let s = b
                    .build_int_add(
                        b.build_int_mul(st, i32t.const_int(472_940_017, false), "parnd.m")
                            .unwrap(),
                        i32t.const_int(832_416_023, false),
                        "parnd.new",
                    )
                    .unwrap();
                b.build_store(p, s).unwrap();
                if single_precision() {
                    // `-fprecision=single`: `(float) x_state * 2^-32f`, the same value (a scaling by a
                    // power of two commutes with the rounding to float).
                    let sf = b.build_unsigned_int_to_float(s, f32t, "parnd.sf").unwrap();
                    b.build_float_mul(f32t.const_float(1.0 / 4_294_967_296.0), sf, "parnd.f")
                        .unwrap()
                } else {
                    let sd = b.build_unsigned_int_to_float(s, f64t, "parnd.sd").unwrap();
                    let sc = b
                        .build_float_mul(f64t.const_float(1.0 / 4_294_967_296.0), sd, "parnd.sc")
                        .unwrap();
                    b.build_float_trunc(sc, f32t, "parnd.f").unwrap()
                }
            }
            // Pd's control `tabread4` over a read-only table / the cells.
            QE::PdTab4(t, x) => {
                let x = self.v(x, loc);
                let g = self.table_global(*t).as_pointer_value();
                let len = self.q.tables[*t as usize].len() as u32;
                let aty = f32t.array_type(len);
                self.tab4(len, None, x, &|j| {
                    // SAFETY: tab4 passes j in 0 .. len.
                    let p =
                        unsafe { b.build_in_bounds_gep(aty, g, &[i32t.const_zero(), j], "tr4c.p") }
                            .unwrap();
                    b.build_load(f32t, p, "tr4c.v").unwrap().into_float_value()
                })
            }
            QE::Cell4(base, len, x) => {
                let x = self.v(x, loc);
                let (rb, w0) = q_run(b, self.base, &self.lay, (*base).get(), "tr4m.b");
                let w0 = w0 as u64;
                self.tab4(*len, None, x, &|j| {
                    let w = b
                        .build_int_add(j, i32t.const_int(w0, false), "tr4m.w")
                        .unwrap();
                    let p = qw(b, rb, w, "tr4m.p");
                    b.build_load(f32t, p, "tr4m.v").unwrap().into_float_value()
                })
            }
            _ => unreachable!("let_tab4: array random or a 4-point read"),
        }
    }

    /// A cell store: a cell, a run-time table's point, fill and normalize.
    fn stmt_store(
        &self,
        s: &pdlang_control::control::QStmt,
        loc: &mut std::collections::HashMap<u32, FloatValue<'ctx>>,
    ) {
        use pdlang_control::control::QStmt;
        let b = self.builder;
        let llctx = self.module.get_context();
        let i32t = llctx.i32_type();
        let f32t = llctx.f32_type();
        match s {
            QStmt::Store(c, v) => {
                let v = self.v(v, loc);
                let cp = qwc(b, self.base, self.lay.cw((*c).index()), "cellp");
                // `-fhost-gui`: a listed box's value cell keeps the ts of its last change (docs/DESIGN-host-gui.md
                // section 4): the old bits, read before the store, against the new.
                let gui = self.q.gui_of_cell((*c).untyped()).map(|g| {
                    let old = b.build_load(i32t, cp, "gui.old").unwrap().into_int_value();
                    (g.ts, old)
                });
                b.build_store(cp, v).unwrap();
                if let Some((tsc, old)) = gui {
                    let new = b
                        .build_bit_cast(v, i32t, "gui.new")
                        .unwrap()
                        .into_int_value();
                    let ne = b
                        .build_int_compare(IntPredicate::NE, old, new, "gui.ne")
                        .unwrap();
                    let tp = qwc(b, self.base, self.lay.cw(tsc as usize), "gui.tsp");
                    let prev = b.build_load(i32t, tp, "gui.prev").unwrap().into_int_value();
                    let pts = self.print_ts();
                    let ts = b.build_select(ne, pts, prev, "gui.ts").unwrap();
                    b.build_store(tp, ts).unwrap();
                }
                // An hvcc-mode `tabwrite~`'s command: its value cell becomes the head the command sets, so the
                // sample loop only tests the flag (eval/tabsig.rs `hv_tabw_sample`).
                let hv_tabw_val = (!self.q.pd)
                    .then(|| {
                        self.q.tabw_cells.iter().find(|(_, w)| {
                            (*w).get() + pdlang_control::control::HV_TABW_CMD == (*c).get()
                        })
                    })
                    .flatten()
                    .map(|(_, w)| (*w).get() + pdlang_control::control::HV_TABW_VAL);
                if let Some(vc) = hv_tabw_val {
                    let vp = qwc(b, self.base, self.lay.cw(vc as usize), "hvtabw_vp");
                    let val = b
                        .build_load(f32t, vp, "hvtabw_v")
                        .unwrap()
                        .into_float_value();
                    let h = super::eval::tabsig::hv_tabw_decode(self.module, b, v, val);
                    b.build_store(vp, h).unwrap();
                }
            }
            QStmt::StoreAt { base, len, idx, v } => {
                let v = self.v(v, loc);
                let p = self.mtab_ptr((*base).get(), *len, idx, loc);
                b.build_store(p, v).unwrap();
            }
            QStmt::Fill { base, len, v } => {
                let v = self.v(v, loc);
                self.mtab_fill((*base).get(), *len, v);
            }
            QStmt::Normalize { base, len, f } => self.mtab_normalize((*base).get(), *len, f, loc),
            _ => unreachable!("stmt_store: a cell or table store"),
        }
    }

    /// An `If`: both branches' bodies lowered, joined after.
    fn stmt_if(
        &self,
        s: &pdlang_control::control::QStmt,
        loc: &mut std::collections::HashMap<u32, FloatValue<'ctx>>,
    ) {
        use inkwell::FloatPredicate as FP;
        use pdlang_control::control::{QCond, QStmt};
        let b = self.builder;
        let llctx = self.module.get_context();
        let i32t = llctx.i32_type();
        let f32t = llctx.f32_type();
        match s {
            QStmt::If(c, x, y) => {
                let cond = match c {
                    QCond::BitsEq(v, h) => {
                        let v = self.v(v, loc);
                        let bits = b.build_bit_cast(v, i32t, "bits").unwrap().into_int_value();
                        b.build_int_compare(
                            IntPredicate::EQ,
                            bits,
                            i32t.const_int(*h as u64, false),
                            "beq",
                        )
                        .unwrap()
                    }
                    QCond::NonZero(v) => {
                        let v = self.v(v, loc);
                        b.build_float_compare(FP::UNE, v, f32t.const_float(0.0), "nz")
                            .unwrap()
                    }
                    // cTabread's guard, `f >= 0.0f && f < (float) len` (ordered: NaN false).
                    QCond::TabIn(v, len) => {
                        let v = self.v(v, loc);
                        let ge = b
                            .build_float_compare(FP::OGE, v, f32t.const_float(0.0), "tab.ge")
                            .unwrap();
                        let lt = b
                            .build_float_compare(
                                FP::OLT,
                                v,
                                f32t.const_float(*len as f64),
                                "tab.lt",
                            )
                            .unwrap();
                        b.build_and(ge, lt, "tab.in").unwrap()
                    }
                };
                let bt = llctx.append_basic_block(self.f, "if.t");
                let be = llctx.append_basic_block(self.f, "if.e");
                let bm = llctx.append_basic_block(self.f, "if.m");
                b.build_conditional_branch(cond, bt, be).unwrap();
                b.position_at_end(bt);
                let mut lt = loc.clone();
                self.stmts(x, &mut lt);
                // An arm that ended in a `Recur` already branched back to its loop header.
                if !self.terminated() {
                    b.build_unconditional_branch(bm).unwrap();
                }
                b.position_at_end(be);
                let mut le = loc.clone();
                self.stmts(y, &mut le);
                if !self.terminated() {
                    b.build_unconditional_branch(bm).unwrap();
                }
                b.position_at_end(bm);
            }
            _ => unreachable!("stmt_if: an If"),
        }
    }

    /// A `print`'s call of the host's print hook.
    fn stmt_print(
        &self,
        s: &pdlang_control::control::QStmt,
        loc: &mut std::collections::HashMap<u32, FloatValue<'ctx>>,
    ) {
        use pdlang_control::control::{QAtom, QStmt};
        let b = self.builder;
        let llctx = self.module.get_context();
        let i32t = llctx.i32_type();
        let f32t = llctx.f32_type();
        let ptrt = llctx.ptr_type(AddressSpace::default());
        match s {
            QStmt::Print { label, atoms } => {
                // In the pd modes an id after the first atom prints as `atom_string` writes it (the plan's
                // constant symbols are already in that form); the first is the selector, written as it is.
                let quote = |i: usize| self.q.pd && i > 0;
                let consts: Option<Vec<pdlang_control::control::MAtom>> = atoms
                    .iter()
                    .enumerate()
                    .map(|(i, a)| match a {
                        QAtom::Bang => Some(pdlang_control::control::MAtom::Bang),
                        QAtom::Sym(s) => Some(pdlang_control::control::MAtom::Sym(s.clone())),
                        QAtom::F(pdlang_control::control::QV::K(v)) => {
                            Some(pdlang_control::control::MAtom::F(*v))
                        }
                        QAtom::F(_) | QAtom::Id(pdlang_control::control::QV::L(_)) => None,
                        QAtom::Id(pdlang_control::control::QV::K(k)) => {
                            let s = &self.q.syms[*k as usize];
                            Some(pdlang_control::control::MAtom::Sym(if quote(i) {
                                pdlang_control::control::print_sym_text(s)
                            } else {
                                s.clone()
                            }))
                        }
                    })
                    .collect();
                let pts = self.print_ts();
                if let Some(c) = consts {
                    let (f, lab, arr, n) = print_call_args(self.module, label, &c);
                    b.build_call(
                        f,
                        &[
                            self.pctx.into(),
                            lab.into(),
                            pts.into(),
                            arr.into(),
                            i32t.const_int(n as u64, false).into(),
                        ],
                        "",
                    )
                    .unwrap();
                } else {
                    let (f, lab, _, _) = print_call_args(self.module, label, &[]);
                    let st_ty = llctx.struct_type(&[i32t.into(), f32t.into(), ptrt.into()], false);
                    let arr_ty = st_ty.array_type(atoms.len() as u32);
                    let arr = entry_alloca(b, arr_ty, "q.atoms");
                    for (i, a) in atoms.iter().enumerate() {
                        let idx = [i32t.const_zero(), i32t.const_int(i as u64, false)];
                        // SAFETY: i < atoms.len(), inside the alloca.
                        let ep =
                            unsafe { b.build_in_bounds_gep(arr_ty, arr, &idx, "q.ap") }.unwrap();
                        let (ty, fv, sp) = match a {
                            QAtom::Bang => (0u64, f32t.const_float(0.0), ptrt.const_null()),
                            QAtom::Sym(s) => (2, f32t.const_float(0.0), timed_cstr(self.module, s)),
                            QAtom::F(v) => (1, self.v(v, loc), ptrt.const_null()),
                            QAtom::Id(v) => (
                                2,
                                f32t.const_float(0.0),
                                self.sym_ptr(self.v(v, loc), quote(i)),
                            ),
                        };
                        let p0 = b.build_struct_gep(st_ty, ep, 0, "q.a0").unwrap();
                        b.build_store(p0, i32t.const_int(ty, false)).unwrap();
                        let p1 = b.build_struct_gep(st_ty, ep, 1, "q.a1").unwrap();
                        b.build_store(p1, fv).unwrap();
                        let p2 = b.build_struct_gep(st_ty, ep, 2, "q.a2").unwrap();
                        b.build_store(p2, sp).unwrap();
                    }
                    b.build_call(
                        f,
                        &[
                            self.pctx.into(),
                            lab.into(),
                            pts.into(),
                            arr.into(),
                            i32t.const_int(atoms.len() as u64, false).into(),
                        ],
                        "",
                    )
                    .unwrap();
                }
            }
            _ => unreachable!("stmt_print: a Print"),
        }
    }

    /// A host send's call of `pdlang_host_send`.
    fn stmt_host_send(
        &self,
        s: &pdlang_control::control::QStmt,
        loc: &mut std::collections::HashMap<u32, FloatValue<'ctx>>,
    ) {
        use pdlang_control::control::QStmt;
        let b = self.builder;
        let llctx = self.module.get_context();
        let i32t = llctx.i32_type();
        let f32t = llctx.f32_type();
        let ptrt = llctx.ptr_type(AddressSpace::default());
        match s {
            // `pdlang_host_send(ctx, send, ts, atoms, n)` (docs/STATE-ABI.md "Host output"), hvcc's extern
            // send `getSendHook()(_c, name, hash, m)`, called synchronously from the dispatch (quotes [G1]).
            // `send` is the index of the send's descriptor entry (type 1 or 3 for an extern parameter send,
            // 5 for a MIDI output send or a `--host-send` name; a name has one output entry), each atom a float
            // (`pdlang_atom` type
            // 1; a bang is n = 0). The import is declared on first use, so a module without such a send has
            // no new symbol.
            QStmt::HostSend { hash, atoms } => {
                let send = self
                    .q
                    .params
                    .iter()
                    .position(|p| p.hash == *hash && matches!(p.ptype, 1 | 3 | 5))
                    .unwrap_or_else(|| {
                        panic!("host send 0x{hash:08x} has no output entry in the descriptor")
                    });
                let f = self
                    .module
                    .get_function("pdlang_host_send")
                    .unwrap_or_else(|| {
                        let ty = llctx.void_type().fn_type(
                            &[
                                ptrt.into(),
                                i32t.into(),
                                i32t.into(),
                                ptrt.into(),
                                i32t.into(),
                            ],
                            false,
                        );
                        self.module
                            .add_function("pdlang_host_send", ty, Some(Linkage::External))
                    });
                let st_ty = llctx.struct_type(&[i32t.into(), f32t.into(), ptrt.into()], false);
                let arr_ty = st_ty.array_type(atoms.len() as u32);
                let arr = entry_alloca(b, arr_ty, "q.out");
                for (i, a) in atoms.iter().enumerate() {
                    let idx = [i32t.const_zero(), i32t.const_int(i as u64, false)];
                    // SAFETY: i < atoms.len(), inside the alloca.
                    let ep = unsafe { b.build_in_bounds_gep(arr_ty, arr, &idx, "q.op") }.unwrap();
                    let p0 = b.build_struct_gep(st_ty, ep, 0, "q.o0").unwrap();
                    b.build_store(p0, i32t.const_int(1, false)).unwrap();
                    let p1 = b.build_struct_gep(st_ty, ep, 1, "q.o1").unwrap();
                    b.build_store(p1, self.v(a, loc)).unwrap();
                    let p2 = b.build_struct_gep(st_ty, ep, 2, "q.o2").unwrap();
                    b.build_store(p2, ptrt.const_null()).unwrap();
                }
                // In both pd modes the send's time is the node's own logical time, as a print reports it (Pd
                // keeps a message's time), not the tick start it is delivered at; hvcc mode's is `self.ts`.
                let hts = self.print_ts();
                b.build_call(
                    f,
                    &[
                        self.pctx.into(),
                        i32t.const_int(send as u64, false).into(),
                        hts.into(),
                        arr.into(),
                        i32t.const_int(atoms.len() as u64, false).into(),
                    ],
                    "",
                )
                .unwrap();
            }
            _ => unreachable!("stmt_host_send: a HostSend"),
        }
    }

    /// A `Sched`: a free slot of the delay's pool, the drop of a capped pool, the message's node
    /// ([`Self::sched_node`]) and its slot.
    fn stmt_sched(
        &self,
        s: &pdlang_control::control::QStmt,
        loc: &mut std::collections::HashMap<u32, FloatValue<'ctx>>,
    ) {
        use pdlang_control::control::QStmt;
        let b = self.builder;
        let llctx = self.module.get_context();
        let i32t = llctx.i32_type();
        match s {
            QStmt::Sched { delay, target, pay } => {
                let d = *delay as usize;
                // The delay's pool (8 in hvcc mode).
                let nslot = self.q.delays[d].slots as usize;
                // the first free slot (nslot = none): unrolled over hvcc's 8, a loop over the pd-mode bitmap
                let si = if self.q.pd {
                    pd_pool_find_free(self.module, b, self.base, &self.lay, self.q, d)
                } else {
                    let mut si = i32t.const_int(nslot as u64, false);
                    for s in (0..nslot).rev() {
                        let v = self.ldi(sl_word(&self.lay, self.q, d, s), "sl");
                        let free = b
                            .build_int_compare(IntPredicate::SLT, v, i32t.const_zero(), "free")
                            .unwrap();
                        si = b
                            .build_select(free, i32t.const_int(s as u64, false), si, "si")
                            .unwrap()
                            .into_int_value();
                    }
                    si
                };
                let ok1f = || {
                    b.build_int_compare(
                        IntPredicate::ULT,
                        si,
                        i32t.const_int(nslot as u64, false),
                        "ok1",
                    )
                    .unwrap()
                };
                let plist = self.q.pd;
                {
                    let ok1 = ok1f();
                    // hvcc mode: hvcc's pool: a free node is the free list's head.
                    // pd mode's list shares the pool.
                    let fr = self.ldi(self.lay.fr, "fr");
                    let ok2 = b
                        .build_int_compare(IntPredicate::SGE, fr, i32t.const_zero(), "ok2")
                        .unwrap();
                    let ok = b.build_and(ok1, ok2, "ok").unwrap();
                    let bgo = llctx.append_basic_block(self.f, "sched");
                    let bm = llctx.append_basic_block(self.f, "sched.end");
                    // A full queue / delay is excluded at compile time (QDelay::bound), except a capped pool
                    // (`delay-pool-cap`): there the schedule is dropped and, in the pd modes, the box's first drop
                    // posts; hvcc mode's capped pool (`QDelay::silent_cap`) takes the silent branch below.
                    let dl = &self.q.delays[d];
                    if let Some((cell, _)) = &dl.capped {
                        let bdrop = llctx.append_basic_block(self.f, "sched.drop");
                        b.build_conditional_branch(ok, bgo, bdrop).unwrap();
                        b.position_at_end(bdrop);
                        // A local id no dispatch body uses: the posted cell's value.
                        let k = u32::MAX;
                        let drop = [
                            pdlang_control::control::QStmt::Let(
                                k,
                                pdlang_control::control::QE::Load(CellId::new(*cell)),
                            ),
                            dl.cap_drop_post(pdlang_control::control::QV::L(k))
                                .expect("capped"),
                        ];
                        let mut ld = loc.clone();
                        self.stmts(&drop, &mut ld);
                        b.build_unconditional_branch(bm).unwrap();
                    } else {
                        b.build_conditional_branch(ok, bgo, bm).unwrap();
                    }
                    b.position_at_end(bgo);
                    let kk = self.sched_node(d, target, pay, loc);
                    if plist {
                        pd_pool_take(b, self.base, &self.lay, self.q, d, si, kk);
                    } else {
                        let slidx = b
                            .build_int_add(
                                i32t.const_int(sl_word(&self.lay, self.q, d, 0) as u64, false),
                                si,
                                "sli",
                            )
                            .unwrap();
                        b.build_store(qw(b, self.base, slidx, "slk"), kk).unwrap();
                    }
                    b.build_unconditional_branch(bm).unwrap();
                    b.position_at_end(bm);
                }
            }
            _ => unreachable!("stmt_sched: a Sched"),
        }
    }

    /// A `Sched`'s message node, inserted: in the pd modes at the child's Pd time with the target and payload
    /// stored in it, in hvcc mode pushed on hvcc's queue at `ts` plus the delay's samples.
    fn sched_node(
        &self,
        d: usize,
        target: &u32,
        pay: &[pdlang_control::control::QV],
        loc: &std::collections::HashMap<u32, FloatValue<'ctx>>,
    ) -> IntValue<'ctx> {
        let b = self.builder;
        let llctx = self.module.get_context();
        let i32t = llctx.i32_type();
        let f32t = llctx.f32_type();
        let f64t = llctx.f64_type();
        let plist = self.q.pd;
        if plist {
            // Rule X: the child's Pd time `cur + 14112 * (double) ms`.
            let msf = b
                .build_load(f32t, qwc(b, self.base, self.lay.ds + d, "pdmsp"), "pdms")
                .unwrap()
                .into_float_value();
            // A creation time unit (`control::pd_time_u`, `sclock_units_u`); 1.0 = none.
            let unit = self.q.delays[d].unit;
            let dl = match self.lay.sc {
                // Sample clock: `cur + units(x)`, x the delay word's f32 samples.
                // Its ms, exact (`control::sclock_units`).
                Some(c) => qt_units_u(self.module, b, msf, unit, c, "pdu").into(),
                None => {
                    let me = b.build_float_ext(msf, f64t, "pdmse").unwrap();
                    b.build_float_mul(
                        me,
                        f64t.const_float(unit as f64 * pdlang_control::control::PD_UNITS_PER_MS),
                        "pdd",
                    )
                    .unwrap()
                    .into()
                }
            };
            let cur = qt_load(
                b,
                qwc(b, self.base, self.lay.pd + QP_CUR, "pdcurp"),
                &self.lay,
                "pdcur",
            );
            let ns = qt_add(b, cur, dl, "pds");
            let pv: Vec<FloatValue> = pay.iter().map(|v| self.v(v, loc)).collect();
            let kk = pd_q_ins(self.module, b, self.base, ns);
            let tgi = b
                .build_int_add(i32t.const_int(self.lay.tg as u64, false), kk, "tgi")
                .unwrap();
            b.build_store(
                qw(b, self.base, tgi, "tgp"),
                i32t.const_int(*target as u64, false),
            )
            .unwrap();
            let pbase = b
                .build_int_add(
                    i32t.const_int(self.lay.pay as u64, false),
                    b.build_int_mul(kk, i32t.const_int(self.lay.p as u64, false), "pm")
                        .unwrap(),
                    "pb",
                )
                .unwrap();
            for (j, v) in pv.iter().enumerate() {
                let pi = b
                    .build_int_add(pbase, i32t.const_int(j as u64, false), "pj")
                    .unwrap();
                b.build_store(qw(b, self.base, pi, "payk"), *v).unwrap();
            }
            kk
        } else {
            let ds = self.ldi(self.lay.ds + d, "ds");
            let nts = b.build_int_add(self.ts, ds, "nts").unwrap();
            let pv: Vec<inkwell::values::BasicValueEnum> =
                pay.iter().map(|v| self.v(v, loc).into()).collect();
            hv_q_push(self.module, b, self.base, &self.lay, nts, *target, &pv)
        }
    }

    /// A delay's `Clear` (every pending message removed) or `Flush` (every pending message run now, in order).
    fn stmt_clear_flush(&self, s: &pdlang_control::control::QStmt) {
        use pdlang_control::control::QStmt;
        let b = self.builder;
        let llctx = self.module.get_context();
        let i32t = llctx.i32_type();
        let m1 = i32t.const_int(u32::MAX as u64, false);
        match s {
            QStmt::Clear(d) => {
                // hvcc mode: cDelay_clearAll: mq_removeMessage of every used slot's node.
                // The same on pd mode's list.
                let d = *d as usize;
                if self.q.pd {
                    pd_pool_clear(self.module, b, self.base, &self.lay, self.q, d);
                    return;
                }
                for s in 0..self.q.delays[d].slots as usize {
                    let w = sl_word(&self.lay, self.q, d, s);
                    let v = self.ldi(w, "sl");
                    let used = b
                        .build_int_compare(IntPredicate::SGE, v, i32t.const_zero(), "used")
                        .unwrap();
                    let bgo = llctx.append_basic_block(self.f, "clr");
                    let bm = llctx.append_basic_block(self.f, "clr.end");
                    b.build_conditional_branch(used, bgo, bm).unwrap();
                    b.position_at_end(bgo);
                    hv_q_unlink(self.module, b, self.base, v);
                    b.build_store(qwc(b, self.base, w, "slp"), m1).unwrap();
                    b.build_unconditional_branch(bm).unwrap();
                    b.position_at_end(bm);
                }
            }
            QStmt::Flush(d) => {
                let d = *d as usize;
                let tks: Vec<usize> = (0..self.q.targets.len())
                    .filter(|k| self.q.targets[*k].delay == Some(d as u32))
                    .collect();
                if self.q.pd {
                    // The same walk as a loop: each used slot's message, in slot order, or newest first
                    // (`QDelay::newest_first`, Pd's LIFO hang list).
                    pd_pool_flush(b, self.base, &self.lay, self.q, d, |v| {
                        self.flush_one(&tks, v)
                    });
                    return;
                }
                let nslot = self.q.delays[d].slots as usize;
                for s in 0..nslot {
                    let w = sl_word(&self.lay, self.q, d, s);
                    let v = self.ldi(w, "fsl");
                    let used = b
                        .build_int_compare(IntPredicate::SGE, v, i32t.const_zero(), "fused")
                        .unwrap();
                    let bgo = llctx.append_basic_block(self.f, "flush");
                    let bm = llctx.append_basic_block(self.f, "flush.end");
                    b.build_conditional_branch(used, bgo, bm).unwrap();
                    b.position_at_end(bgo);
                    b.build_store(qwc(b, self.base, w, "fslp"), m1).unwrap();
                    self.flush_one(&tks, v);
                    b.build_unconditional_branch(bm).unwrap();
                    b.position_at_end(bm);
                }
                for s in 0..nslot {
                    b.build_store(
                        qwc(b, self.base, sl_word(&self.lay, self.q, d, s), "fclr"),
                        m1,
                    )
                    .unwrap();
                }
            }
            _ => unreachable!("stmt_clear_flush: a Clear or Flush"),
        }
    }

    /// A delay's time in ms (`SetMs`), as the delay word its `Sched` reads.
    fn stmt_set_ms(
        &self,
        s: &pdlang_control::control::QStmt,
        loc: &mut std::collections::HashMap<u32, FloatValue<'ctx>>,
    ) {
        use pdlang_control::control::QStmt;
        let b = self.builder;
        let llctx = self.module.get_context();
        let i32t = llctx.i32_type();
        let i64t = llctx.i64_type();
        let f32t = llctx.f32_type();
        let f64t = llctx.f64_type();
        match s {
            QStmt::SetMs { delay, ms } => {
                let d = *delay as usize;
                let v = match ms {
                    pdlang_control::control::QV::K(x) => {
                        let i = self
                            .msk
                            .iter()
                            .position(|m| m.to_bits() == x.to_bits())
                            .expect("ms const");
                        self.ldi(self.lay.msk + i, "msk")
                    }
                    pdlang_control::control::QV::L(_) if self.q.pd => {
                        // pd mode: the f32 ms, clamped at 0 (NaN -> 0), held as its bits.
                        let x = self.v(ms, loc);
                        let m = build_fp_binop_intrinsic(
                            self.module,
                            b,
                            f32t,
                            "llvm.maxnum.f32",
                            x,
                            f32t.const_float(0.0),
                            "pdmsm",
                        );
                        // Sample clock: the f32 samples `max(ms, 0) * per` instead. The ms
                        // in every pd mode.
                        b.build_bit_cast(m, i32t, "pdmsb").unwrap().into_int_value()
                    }
                    pdlang_control::control::QV::L(_) => {
                        // (hv_uint32_t)(hv_max_f(0.0f, ms) * sampleRate / 1000.0), sr as f64
                        let x = self.v(ms, loc);
                        let m = build_libm_fminmax(b, true, x, f32t.const_float(0.0), "msm");
                        let lo = b
                            .build_int_z_extend(self.ldi(self.lay.sr64, "srlo"), i64t, "srlo64")
                            .unwrap();
                        let hi = b
                            .build_int_z_extend(self.ldi(self.lay.sr64 + 1, "srhi"), i64t, "srhi64")
                            .unwrap();
                        let hs = b
                            .build_left_shift(hi, i64t.const_int(32, false), "srhs")
                            .unwrap();
                        let bits = b.build_or(hs, lo, "srbits").unwrap();
                        let sr = b
                            .build_bit_cast(bits, f64t, "sr64")
                            .unwrap()
                            .into_float_value();
                        let me = b.build_float_ext(m, f64t, "mse").unwrap();
                        let a = b.build_float_mul(me, sr, "msr").unwrap();
                        let c = b
                            .build_float_div(a, f64t.const_float(1000.0), "ms")
                            .unwrap();
                        b.build_float_to_unsigned_int(c, i32t, "smp").unwrap()
                    }
                };
                b.build_store(qwc(b, self.base, self.lay.ds + d, "dsp"), v)
                    .unwrap();
            }
            _ => unreachable!("stmt_set_ms: a SetMs"),
        }
    }

    /// A delay's time in samples (`SetSamples`): the pd modes' arm before hvcc's, by its guard.
    fn stmt_set_samples(
        &self,
        s: &pdlang_control::control::QStmt,
        loc: &mut std::collections::HashMap<u32, FloatValue<'ctx>>,
    ) {
        use pdlang_control::control::QStmt;
        let b = self.builder;
        let llctx = self.module.get_context();
        let i32t = llctx.i32_type();
        let i64t = llctx.i64_type();
        let f32t = llctx.f32_type();
        let f64t = llctx.f64_type();
        match s {
            QStmt::SetSamples { delay, v } if self.q.pd => {
                // pd mode: samples as ms, `(float)(max(0, v) * 1000 / sr)` (f64; QMachine alike).
                let d = *delay as usize;
                let x = self.v(v, loc);
                let m = build_fp_binop_intrinsic(
                    self.module,
                    b,
                    f32t,
                    "llvm.maxnum.f32",
                    f32t.const_float(0.0),
                    x,
                    "pdsmm",
                );
                // Sample clock: the delay word held the samples themselves. The ms as in
                // libpd mode (soft-double on Cortex-M4; no lowering emits SetSamples in a pd mode today).
                let cf = {
                    let lo = b
                        .build_int_z_extend(self.ldi(self.lay.sr64, "pdsrlo"), i64t, "pdsrlo64")
                        .unwrap();
                    let hi = b
                        .build_int_z_extend(self.ldi(self.lay.sr64 + 1, "pdsrhi"), i64t, "pdsrhi64")
                        .unwrap();
                    let hs = b
                        .build_left_shift(hi, i64t.const_int(32, false), "pdsrhs")
                        .unwrap();
                    let bits = b.build_or(hs, lo, "pdsrbits").unwrap();
                    let sr = b
                        .build_bit_cast(bits, f64t, "pdsr64")
                        .unwrap()
                        .into_float_value();
                    let me = b.build_float_ext(m, f64t, "pdsme").unwrap();
                    let a = b
                        .build_float_mul(me, f64t.const_float(1000.0), "pdsk")
                        .unwrap();
                    let c = b.build_float_div(a, sr, "pdsms").unwrap();
                    b.build_float_trunc(c, f32t, "pdsmf").unwrap()
                };
                b.build_store(qwc(b, self.base, self.lay.ds + d, "dsp"), cf)
                    .unwrap();
            }
            QStmt::SetSamples { delay, v } => {
                let d = *delay as usize;
                let s = match v {
                    pdlang_control::control::QV::K(x) => {
                        i32t.const_int(pdlang_control::control::samples_of(*x) as u64, false)
                    }
                    pdlang_control::control::QV::L(_) => {
                        let x = self.v(v, loc);
                        let m = build_libm_fminmax(b, true, x, f32t.const_float(0.0), "smm");
                        b.build_float_to_unsigned_int(m, i32t, "smpi").unwrap()
                    }
                };
                b.build_store(qwc(b, self.base, self.lay.ds + d, "dsp"), s)
                    .unwrap();
            }
            _ => unreachable!("stmt_set_samples: a SetSamples"),
        }
    }

    /// hvcc's `phasor~` increment from a frequency (`SetInc`), a cell's compile-time bits (`SetBits`).
    fn stmt_set_inc(
        &self,
        s: &pdlang_control::control::QStmt,
        loc: &mut std::collections::HashMap<u32, FloatValue<'ctx>>,
    ) {
        use pdlang_control::control::QStmt;
        let b = self.builder;
        let llctx = self.module.get_context();
        let i32t = llctx.i32_type();
        let i64t = llctx.i64_type();
        let f32t = llctx.f32_type();
        let f64t = llctx.f64_type();
        match s {
            QStmt::SetInc { cell, f } => {
                // sPhasor_k_updateFrequency HV_SIMD_NONE:
                // step.s = (hv_int32_t)(f * (HV_PHASOR_2_32 / r)), r = the run-time sr
                // (double), the product in double, C truncation (fptosi, as the static
                // `freq_to_inc`); inc = step.s; the phase is kept.
                let x = self.v(f, loc);
                let lo = b
                    .build_int_z_extend(self.ldi(self.lay.sr64, "srlo"), i64t, "srlo64")
                    .unwrap();
                let hi = b
                    .build_int_z_extend(self.ldi(self.lay.sr64 + 1, "srhi"), i64t, "srhi64")
                    .unwrap();
                let hs = b
                    .build_left_shift(hi, i64t.const_int(32, false), "srhs")
                    .unwrap();
                let bits = b.build_or(hs, lo, "srbits").unwrap();
                let sr = b
                    .build_bit_cast(bits, f64t, "sr64")
                    .unwrap()
                    .into_float_value();
                let scale = b
                    .build_float_div(f64t.const_float(4294967296.0), sr, "two32_over_sr")
                    .unwrap();
                // In a pd-mode module (Pd's cosine table present) an
                // osc~'s cell takes the same pd step (`rt.rs` lists only phasor~ cells).
                let pd_osc_cell = self.module.get_global(PD_COSTAB).is_some()
                    && self
                        .q
                        .osc_cells
                        .iter()
                        .any(|(n, c)| c == cell && !self.q.phasor_nodes.contains(n));
                let inc = if pd_osc_cell {
                    // The bits above the low 11 of Pd's 2^-43-cycle step (kernels.rs
                    // PD_OSC_WORDS). In libpd mode the low 11 go to
                    // the next cell (QueuePlan::pd_osc_lo), so the step is Pd's whole step;
                    // pdlang mode's osc-1word step has none.
                    let (inc, lo) = freq_to_inc_pd_osc(self.module, b, f32t, i32t, sr, x);
                    if self.q.pd_osc_lo {
                        b.build_store(
                            qwc(b, self.base, self.lay.cw((*cell).index()) + 1, "inclop"),
                            lo,
                        )
                        .unwrap();
                    }
                    inc
                } else if self.pd_cells.contains(cell) {
                    // Pd's step, rint((float)(f * (float)(1/sr)) * 2^32) mod 2^32.
                    freq_to_inc_pd(self.module, b, f32t, i32t, sr, x)
                } else {
                    let xe = b.build_float_ext(x, f64t, "fe").unwrap();
                    let prod = b.build_float_mul(xe, scale, "freq_scaled").unwrap();
                    b.build_float_to_signed_int(prod, i32t, "inc").unwrap()
                };
                b.build_store(qwc(b, self.base, self.lay.cw((*cell).index()), "incp"), inc)
                    .unwrap();
            }
            QStmt::SetBits { cell, bits } => {
                b.build_store(
                    qwc(b, self.base, self.lay.cw((*cell).index()), "bitsp"),
                    i32t.const_int(*bits as u64, false),
                )
                .unwrap();
            }
            _ => unreachable!("stmt_set_inc: a SetInc or SetBits"),
        }
    }

    /// A state cell set from a run-time float: Pd's `random` seed (`PdSeed`), hvcc's `phasor~` phase (`HvPhase`).
    fn stmt_phase(
        &self,
        s: &pdlang_control::control::QStmt,
        loc: &mut std::collections::HashMap<u32, FloatValue<'ctx>>,
    ) {
        use pdlang_control::control::QStmt;
        let b = self.builder;
        let llctx = self.module.get_context();
        let i32t = llctx.i32_type();
        let i64t = llctx.i64_type();
        let f32t = llctx.f32_type();
        let f64t = llctx.f64_type();
        match s {
            // Pd's `random_seed` / `array_random_seed` (`x_state = f`): gcc's 64-bit truncation keeps the low 32
            // bits, and NaN or |f| >= 2^63 gives 0x8000000000000000 (low half 0). LLVM's fptosi is poison
            // outside i64's range, so a value the ordered compare rejects (NaN included) is replaced by 0.0
            // before it.
            QStmt::PdSeed { cell, f } => {
                let x = self.v(f, loc);
                let ax = self.intr1("llvm.fabs.f32", x);
                let ok = b
                    .build_float_compare(
                        inkwell::FloatPredicate::OLT,
                        ax,
                        f32t.const_float(9_223_372_036_854_775_808.0),
                        "seedok",
                    )
                    .unwrap();
                let xs = b
                    .build_select(ok, x, f32t.const_float(0.0), "seedx")
                    .unwrap()
                    .into_float_value();
                let w = b.build_float_to_signed_int(xs, i64t, "seed64").unwrap();
                let s = b.build_int_truncate(w, i32t, "seed32").unwrap();
                b.build_store(qwc(b, self.base, self.lay.cw((*cell).index()), "seedp"), s)
                    .unwrap();
            }
            // hvcc's phase-inlet wrap `while (p < 0.0f) p += 1.0f; while (p > 1.0f) p -= 1.0f;` in its closed
            // form (`pdlang_control::control::phasor_phase_bits`): `p - floor(p)` for p < 0, `(p - ceil(p)) + 1`
            // for p > 1, each one f32 rounding; then `(u32)(p * 2^32)` in double. A NaN, an infinity or
            // |p| >= 2^24, and a product of exactly 2^32 (a wrap ending at 1.0), give 0, so no fptoui is out of
            // range.
            QStmt::HvPhase { cell, f } => {
                let x = self.v(f, loc);
                let zero = f32t.const_float(0.0);
                let one = f32t.const_float(1.0);
                let ax = self.intr1("llvm.fabs.f32", x);
                let small = b
                    .build_float_compare(
                        inkwell::FloatPredicate::OLT,
                        ax,
                        f32t.const_float(16_777_216.0),
                        "phok",
                    )
                    .unwrap();
                let fl = self.intr1("llvm.floor.f32", x);
                let neg = b.build_float_sub(x, fl, "phneg").unwrap();
                let ce = self.intr1("llvm.ceil.f32", x);
                let pf = b.build_float_sub(x, ce, "phfrac").unwrap();
                let pos = b.build_float_add(pf, one, "phpos").unwrap();
                let lt0 = b
                    .build_float_compare(inkwell::FloatPredicate::OLT, x, zero, "phlt0")
                    .unwrap();
                let gt1 = b
                    .build_float_compare(inkwell::FloatPredicate::OGT, x, one, "phgt1")
                    .unwrap();
                let w = b
                    .build_select(gt1, pos, x, "phw1")
                    .unwrap()
                    .into_float_value();
                let w = b
                    .build_select(lt0, neg, w, "phw0")
                    .unwrap()
                    .into_float_value();
                let w = b
                    .build_select(small, w, zero, "phw")
                    .unwrap()
                    .into_float_value();
                let we = b.build_float_ext(w, f64t, "phwe").unwrap();
                let two32 = f64t.const_float(4_294_967_296.0);
                let u = b.build_float_mul(we, two32, "phu").unwrap();
                let fits = b
                    .build_float_compare(inkwell::FloatPredicate::OLT, u, two32, "phfits")
                    .unwrap();
                let u = b
                    .build_select(fits, u, f64t.const_float(0.0), "phu0")
                    .unwrap()
                    .into_float_value();
                let bits = b.build_float_to_unsigned_int(u, i32t, "phbits").unwrap();
                b.build_store(qwc(b, self.base, self.lay.cw((*cell).index()), "php"), bits)
                    .unwrap();
            }
            _ => unreachable!("stmt_phase: a PdSeed or HvPhase"),
        }
    }

    /// A pd-mode control `line`'s ramp, its inverse and its stop.
    fn stmt_pd_line(
        &self,
        s: &pdlang_control::control::QStmt,
        loc: &mut std::collections::HashMap<u32, FloatValue<'ctx>>,
    ) {
        use pdlang_control::control::QStmt;
        let b = self.builder;
        let llctx = self.module.get_context();
        let f32t = llctx.f32_type();
        let f64t = llctx.f64_type();
        match s {
            // A pd-mode control `line`'s state statements (control::QStmt docs).
            QStmt::PdLineRamp { cell, f } => {
                use pdlang_control::control::{PL_IN1, PL_PREV, PL_SET, PL_TARGET, PL_TTIME};
                let c = (*cell).index();
                let f = self.v(f, loc);
                let w = |k: u32, nm: &str| qwc(b, self.base, self.lay.cw(c) + k as usize, nm);
                let (cur, tt) = self.pl_times(c + PL_TTIME as usize, "plr.tt");
                let past = qt_cmp(b, true, tt, cur, "plr.past");
                let t = b
                    .build_load(f32t, w(PL_TARGET, "plr.tp"), "plr.t")
                    .unwrap()
                    .into_float_value();
                let val = self.pl_value(c);
                let s = b
                    .build_select(past, t, val, "plr.s")
                    .unwrap()
                    .into_float_value();
                b.build_store(w(PL_SET, "plr.sp"), s).unwrap();
                let in1 = b
                    .build_load(f32t, w(PL_IN1, "plr.i1p"), "plr.i1")
                    .unwrap()
                    .into_float_value();
                let dl: inkwell::values::BasicValueEnum = match self.lay.sc {
                    Some(k) => qt_units(self.module, b, in1, k, "plr.u").into(),
                    None => {
                        let e = b.build_float_ext(in1, f64t, "plr.i1d").unwrap();
                        b.build_float_mul(
                            f64t.const_float(pdlang_control::control::PD_UNITS_PER_MS),
                            e,
                            "plr.dl",
                        )
                        .unwrap()
                        .into()
                    }
                };
                let nt = qt_add(b, cur, dl, "plr.nt");
                qt_store(b, w(PL_PREV, "plr.pp"), cur);
                qt_store(b, w(PL_TTIME, "plr.ttp"), nt);
                b.build_store(w(PL_TARGET, "plr.tp2"), f).unwrap();
            }
            QStmt::PdLineInv(cell) => {
                let c = (*cell).index();
                let (cur, tt) =
                    self.pl_times(c + pdlang_control::control::PL_TTIME as usize, "pli.tt");
                let d = self.pl_diff(tt, cur);
                let inv = b
                    .build_float_div(f64t.const_float(1.0), d, "pli.inv")
                    .unwrap();
                store_f64(
                    b,
                    qwc(
                        b,
                        self.base,
                        self.lay.cw(c) + pdlang_control::control::PL_INV as usize,
                        "pli.p",
                    ),
                    inv,
                );
            }
            QStmt::PdLineStop(cell) => {
                use pdlang_control::control::{PL_SET, PL_TARGET, PL_TTIME};
                let c = (*cell).index();
                let w = |k: u32, nm: &str| qwc(b, self.base, self.lay.cw(c) + k as usize, nm);
                let (cur, tt) = self.pl_times(c + PL_TTIME as usize, "pls.tt");
                let over = qt_cmp(b, false, tt, cur, "pls.over");
                let t = b
                    .build_load(f32t, w(PL_TARGET, "pls.tp"), "pls.t")
                    .unwrap()
                    .into_float_value();
                let val = self.pl_value(c);
                let s = b
                    .build_select(over, t, val, "pls.s")
                    .unwrap()
                    .into_float_value();
                b.build_store(w(PL_SET, "pls.sp"), s).unwrap();
                b.build_store(w(PL_TARGET, "pls.tp2"), s).unwrap();
            }
            _ => unreachable!("stmt_pd_line: a pd control line statement"),
        }
    }

    /// A pd-mode `vline~`'s float or stop; a float's dropped segment posts in [`Self::pd_vline_post`].
    fn stmt_pd_vline(
        &self,
        s: &pdlang_control::control::QStmt,
        loc: &mut std::collections::HashMap<u32, FloatValue<'ctx>>,
    ) {
        use pdlang_control::control::QStmt;
        let b = self.builder;
        let llctx = self.module.get_context();
        let i32t = llctx.i32_type();
        let f64t = llctx.f64_type();
        match s {
            // A pd-mode `vline~`'s float / stop (d_ctl.c:310-385, eval/vline.rs) on its cells. The float's time is
            // `clock_gettimesince(x_referencetime)`, the box made at time 0: `cur / 14112` (the sample clock's i64
            // over `14112 << k`). A segment dropped at the cap posts once per box.
            QStmt::PdVline { cell, cap, f } => {
                let cp = qwc(b, self.base, self.lay.cw((*cell).index()), "vl.cp");
                match f {
                    None => {
                        let sf = super::eval::vline::vline_stop_fn(self.module);
                        b.build_call(sf, &[cp.into()], "").unwrap();
                    }
                    Some(fv) => {
                        let cur = qt_load(
                            b,
                            qwc(b, self.base, self.lay.pd + QP_CUR, "vl.curp"),
                            &self.lay,
                            "vl.cur",
                        );
                        let (curd, unit) = match self.lay.sc {
                            Some(k) => (
                                b.build_signed_int_to_float(cur.into_int_value(), f64t, "vl.curd")
                                    .unwrap(),
                                pdlang_control::control::sclock_ms_unit(k) as f64,
                            ),
                            None => (
                                cur.into_float_value(),
                                pdlang_control::control::PD_UNITS_PER_MS,
                            ),
                        };
                        let now = b
                            .build_float_div(curd, f64t.const_float(unit), "vl.now")
                            .unwrap();
                        let ff = super::eval::vline::vline_float_fn(self.module);
                        let dropped = b
                            .build_call(
                                ff,
                                &[
                                    cp.into(),
                                    i32t.const_int(*cap as u64, false).into(),
                                    self.v(fv, loc).into(),
                                    now.into(),
                                ],
                                "vl.drop",
                            )
                            .unwrap()
                            .try_as_basic_value()
                            .basic()
                            .expect("i1")
                            .into_int_value();
                        self.pd_vline_post(cell, dropped);
                    }
                }
            }
            _ => unreachable!("stmt_pd_vline: a PdVline"),
        }
    }

    /// A pd-mode `vline~` float's overflow post: once per box, when the float `dropped` a segment at the cap.
    fn pd_vline_post(&self, cell: &CellId, dropped: IntValue<'ctx>) {
        use pdlang_control::control::vline as vl;
        let b = self.builder;
        let llctx = self.module.get_context();
        let i32t = llctx.i32_type();
        let ovp = qwc(
            b,
            self.base,
            self.lay.cw(((*cell).get() + vl::VL_OVF) as usize),
            "vl.ovp",
        );
        let ov = b.build_load(i32t, ovp, "vl.ov").unwrap().into_int_value();
        let first = b
            .build_int_compare(IntPredicate::EQ, ov, i32t.const_zero(), "vl.first")
            .unwrap();
        let post = b.build_and(dropped, first, "vl.post").unwrap();
        let func = b.get_insert_block().unwrap().get_parent().unwrap();
        let bpost = llctx.append_basic_block(func, "vl.postb");
        let bcont = llctx.append_basic_block(func, "vl.cont");
        b.build_conditional_branch(post, bpost, bcont).unwrap();
        b.position_at_end(bpost);
        b.build_store(ovp, i32t.const_int(1, false)).unwrap();
        let consts: Vec<pdlang_control::control::MAtom> = vl::VLINE_OVERFLOW_TEXT
            .iter()
            .map(|s| pdlang_control::control::MAtom::Sym(s.to_string()))
            .collect();
        let pts = self.print_ts();
        let (pf, lab, arr, n) = print_call_args(self.module, vl::VLINE_OVERFLOW_LABEL, &consts);
        b.build_call(
            pf,
            &[
                self.pctx.into(),
                lab.into(),
                pts.into(),
                arr.into(),
                i32t.const_int(n as u64, false).into(),
            ],
            "",
        )
        .unwrap();
        b.build_unconditional_branch(bcont).unwrap();
        b.position_at_end(bcont);
    }

    /// A pd-mode `timer`'s start (`PdTimerSet`).
    fn stmt_pd_timer_set(&self, s: &pdlang_control::control::QStmt) {
        use pdlang_control::control::QStmt;
        let b = self.builder;
        match s {
            // Pd's timer_bang (x_time.c:362-366): cells c, c + 1 = cur (f64).
            // Sample clock: the i64 `cur` in the same two cells.
            QStmt::PdTimerSet(c) => {
                let cur = qt_load(
                    b,
                    qwc(b, self.base, self.lay.pd + QP_CUR, "ptms.curp"),
                    &self.lay,
                    "ptms.cur",
                );
                qt_store(
                    b,
                    qwc(b, self.base, self.lay.cw((*c).index()), "ptms.sp"),
                    cur,
                );
            }
            _ => unreachable!("stmt_pd_timer_set: a PdTimerSet"),
        }
    }

    /// A pd-mode `line~`'s float (`LineSet`); a ramp delivered mid-tick in pdlang mode starts in
    /// [`Self::pd_line_mid`].
    fn stmt_pd_line_set(
        &self,
        s: &pdlang_control::control::QStmt,
        loc: &mut std::collections::HashMap<u32, FloatValue<'ctx>>,
    ) {
        use pdlang_control::control::QStmt;
        let b = self.builder;
        let llctx = self.module.get_context();
        let i32t = llctx.i32_type();
        let f32t = llctx.f32_type();
        match s {
            // Rule L: line_tilde_float / line_tilde_stop (d_ctl.c:164-184)
            // on a pd-mode line~'s seven cells (control::PdLine): ticksleft value inc target biginc f
            // retarget. A ramp (ms > 0) sets target and retarget = nticks; a jump (no ms, ms <= 0, NaN)
            // sets value = target = v, ticksleft = retarget = 0; the kernel's tick start does the rest.
            QStmt::LineSet { cell, v, ms } if self.q.pd => {
                let w = self.lay.cw((*cell).index());
                let v = self.v(v, loc);
                let tlp = qwc(b, self.base, w, "pdln.tlp");
                let vp = qwc(b, self.base, w + 1, "pdln.vp");
                let tp = qwc(b, self.base, w + 3, "pdln.tp");
                let rtp = qwc(b, self.base, w + 6, "pdln.rtp");
                // A region's `line~` counts its ramp in runs of its canvas; a patch with a region delivers only at
                // a tick start, so it takes no mid-tick ramp.
                let blk = self
                    .q
                    .line_blocks
                    .iter()
                    .find(|(c, _)| *c == (*cell))
                    .map(|x| x.1);
                match ms {
                    Some(ms) => {
                        let msv = self.v(ms, loc);
                        let sr = self.ld_sr("pdln");
                        let nt = match blk {
                            Some(blk) => pd_nticks_val_at_ir(self.module, b, sr, msv, blk, "pdln"),
                            None => pd_nticks_val_ir(self.module, b, sr, msv, "pdln"),
                        };
                        let ramp = b
                            .build_float_compare(
                                inkwell::FloatPredicate::OGT,
                                msv,
                                f32t.const_float(0.0),
                                "pdln.ramp",
                            )
                            .unwrap();
                        // ramp: target = v, retarget = nticks; jump: value = target = v, both counts 0.
                        let x = b.build_load(f32t, vp, "pdln.v").unwrap().into_float_value();
                        let tl = b.build_load(i32t, tlp, "pdln.tl").unwrap().into_int_value();
                        let x1 = b
                            .build_select(ramp, x, v, "pdln.v1")
                            .unwrap()
                            .into_float_value();
                        let tl1 = b
                            .build_select(ramp, tl, i32t.const_zero(), "pdln.tl1")
                            .unwrap()
                            .into_int_value();
                        let rt1 = b
                            .build_select(ramp, nt, i32t.const_zero(), "pdln.rt1")
                            .unwrap()
                            .into_int_value();
                        let (x1, tl1, rt1) = if self.lay.sc.is_some() && blk.is_none() {
                            self.pd_line_mid(w, tp, v, ramp, (nt, tl), (x1, tl1, rt1))
                        } else {
                            (x1, tl1, rt1)
                        };
                        b.build_store(tp, v).unwrap();
                        b.build_store(vp, x1).unwrap();
                        b.build_store(tlp, tl1).unwrap();
                        b.build_store(rtp, rt1).unwrap();
                    }
                    None => {
                        b.build_store(tp, v).unwrap();
                        b.build_store(vp, v).unwrap();
                        b.build_store(tlp, i32t.const_zero()).unwrap();
                        b.build_store(rtp, i32t.const_zero()).unwrap();
                    }
                }
            }
            _ => unreachable!("stmt_pd_line_set: a pd-mode LineSet"),
        }
    }

    /// A pd-mode `line~` ramp's new value, ticksleft and retarget in pdlang mode, where a float can arrive mid-tick:
    /// `(x1, tl1, rt1)` (the tick-start rule's) unless this is a ramp delivered mid-tick, whose inc, biginc and f it
    /// also stores in the `line~`'s cells from word `w` (`tp` its target, `nt` its ticks, `tl` its ticksleft).
    fn pd_line_mid(
        &self,
        w: usize,
        tp: PointerValue<'ctx>,
        v: FloatValue<'ctx>,
        ramp: IntValue<'ctx>,
        (nt, tl): (IntValue<'ctx>, IntValue<'ctx>),
        (x1, tl1, rt1): (FloatValue<'ctx>, IntValue<'ctx>, IntValue<'ctx>),
    ) -> (FloatValue<'ctx>, IntValue<'ctx>, IntValue<'ctx>) {
        let b = self.builder;
        let llctx = self.module.get_context();
        let i32t = llctx.i32_type();
        let f32t = llctx.f32_type();
        // pdlang mode: delivered mid-tick (`ts & 63 != 0`), a ramp
        // starts at once (control::PdLine::msg_mid): from the current output `c`, `L = 64 n
        // - o` samples, `inc = (v - c) / L`, `biginc = 64 inc`, `f = c`, `value = c - o inc`.
        let incp = qwc(b, self.base, w + 2, "pdln.incp");
        let bip = qwc(b, self.base, w + 4, "pdln.bip");
        let fp = qwc(b, self.base, w + 5, "pdln.fp");
        let o = b
            .build_and(self.ts, i32t.const_int(63, false), "pdln.o")
            .unwrap();
        let mid = b
            .build_int_compare(IntPredicate::NE, o, i32t.const_zero(), "pdln.mid")
            .unwrap();
        let mr = b.build_and(mid, ramp, "pdln.mr").unwrap();
        let t0 = b
            .build_load(f32t, tp, "pdln.t0")
            .unwrap()
            .into_float_value();
        let f0 = b
            .build_load(f32t, fp, "pdln.f0")
            .unwrap()
            .into_float_value();
        let inc0 = b
            .build_load(f32t, incp, "pdln.inc0")
            .unwrap()
            .into_float_value();
        let bi0 = b
            .build_load(f32t, bip, "pdln.bi0")
            .unwrap()
            .into_float_value();
        let run = b
            .build_int_compare(IntPredicate::NE, tl, i32t.const_zero(), "pdln.run")
            .unwrap();
        let c = b
            .build_select(run, f0, t0, "pdln.c")
            .unwrap()
            .into_float_value();
        let of = b.build_unsigned_int_to_float(o, f32t, "pdln.of").unwrap();
        let nf = b.build_signed_int_to_float(nt, f32t, "pdln.nf").unwrap();
        let n64 = b
            .build_float_mul(nf, f32t.const_float(64.0), "pdln.n64")
            .unwrap();
        let l = b.build_float_sub(n64, of, "pdln.l").unwrap();
        let d = b.build_float_sub(v, c, "pdln.d").unwrap();
        let inc = b.build_float_div(d, l, "pdln.inc").unwrap();
        let bi = b
            .build_float_mul(f32t.const_float(64.0), inc, "pdln.bi")
            .unwrap();
        let oi = b.build_float_mul(of, inc, "pdln.oi").unwrap();
        let val = b.build_float_sub(c, oi, "pdln.val").unwrap();
        let sel = |n: FloatValue<'ctx>, old: FloatValue<'ctx>, nm: &str| {
            b.build_select(mr, n, old, nm).unwrap().into_float_value()
        };
        b.build_store(incp, sel(inc, inc0, "pdln.inc1")).unwrap();
        b.build_store(bip, sel(bi, bi0, "pdln.bi1")).unwrap();
        b.build_store(fp, sel(c, f0, "pdln.f1")).unwrap();
        let x2 = sel(val, x1, "pdln.v2");
        let tl2 = b
            .build_select(mr, nt, tl1, "pdln.tl2")
            .unwrap()
            .into_int_value();
        let rt2 = b
            .build_select(mr, i32t.const_zero(), rt1, "pdln.rt2")
            .unwrap()
            .into_int_value();
        (x2, tl2, rt2)
    }

    /// A pd-mode `line~`'s stop (`LineStop`).
    fn stmt_pd_line_stop(&self, s: &pdlang_control::control::QStmt) {
        use pdlang_control::control::QStmt;
        let b = self.builder;
        let llctx = self.module.get_context();
        let i32t = llctx.i32_type();
        let f32t = llctx.f32_type();
        match s {
            QStmt::LineStop(cell) if self.q.pd => {
                let w = self.lay.cw((*cell).index());
                let x = b
                    .build_load(f32t, qwc(b, self.base, w + 1, "pdls.vp"), "pdls.v")
                    .unwrap();
                let region = self.q.line_blocks.iter().any(|(c, _)| *c == (*cell));
                let x = if self.lay.sc.is_some() && !region {
                    // pdlang mode: mid-tick, hold the current output
                    // (control::PdLine::stop_mid): `value = target = ticksleft ? f : target`.
                    let tl = b
                        .build_load(i32t, qwc(b, self.base, w, "pdls.tlp0"), "pdls.tl")
                        .unwrap()
                        .into_int_value();
                    let f0 = b
                        .build_load(f32t, qwc(b, self.base, w + 5, "pdls.fp"), "pdls.f")
                        .unwrap()
                        .into_float_value();
                    let t0 = b
                        .build_load(f32t, qwc(b, self.base, w + 3, "pdls.tp0"), "pdls.t")
                        .unwrap()
                        .into_float_value();
                    let run = b
                        .build_int_compare(IntPredicate::NE, tl, i32t.const_zero(), "pdls.run")
                        .unwrap();
                    let c = b.build_select(run, f0, t0, "pdls.c").unwrap();
                    let o = b
                        .build_and(self.ts, i32t.const_int(63, false), "pdls.o")
                        .unwrap();
                    let mid = b
                        .build_int_compare(IntPredicate::NE, o, i32t.const_zero(), "pdls.mid")
                        .unwrap();
                    let x = b.build_select(mid, c, x, "pdls.x").unwrap();
                    b.build_store(qwc(b, self.base, w + 1, "pdls.vp1"), x)
                        .unwrap();
                    x
                } else {
                    x
                };
                b.build_store(qwc(b, self.base, w + 3, "pdls.tp"), x)
                    .unwrap();
                b.build_store(qwc(b, self.base, w, "pdls.tlp"), i32t.const_zero())
                    .unwrap();
                b.build_store(qwc(b, self.base, w + 6, "pdls.rtp"), i32t.const_zero())
                    .unwrap();
            }
            _ => unreachable!("stmt_pd_line_stop: a pd-mode LineStop"),
        }
    }

    /// hvcc's `line~` float (`LineSet`) and stop (`LineStop`).
    fn stmt_hv_line(
        &self,
        s: &pdlang_control::control::QStmt,
        loc: &mut std::collections::HashMap<u32, FloatValue<'ctx>>,
    ) {
        use pdlang_control::control::QStmt;
        let b = self.builder;
        let llctx = self.module.get_context();
        let i32t = llctx.i32_type();
        let f32t = llctx.f32_type();
        match s {
            // sLine_onMessage HV_SIMD_NONE on the four
            // cells n (i32) x m t of a queue-driven line~.
            QStmt::LineSet { cell, v, ms } => {
                let w = self.lay.cw((*cell).index());
                let v = self.v(v, loc);
                let np = qwc(b, self.base, w, "ln.np");
                let xp = qwc(b, self.base, w + 1, "ln.xp");
                let mp = qwc(b, self.base, w + 2, "ln.mp");
                let tp = qwc(b, self.base, w + 3, "ln.tp");
                match ms {
                    Some(ms) => {
                        let msv = self.v(ms, loc);
                        let ns = self.ms_samples(msv);
                        let n_old = b.build_load(i32t, np, "ln.n").unwrap().into_int_value();
                        let x = b.build_load(f32t, xp, "ln.x").unwrap().into_float_value();
                        let m = b.build_load(f32t, mp, "ln.m").unwrap().into_float_value();
                        let t = b.build_load(f32t, tp, "ln.t").unwrap().into_float_value();
                        let gt = b
                            .build_int_compare(IntPredicate::SGT, n_old, i32t.const_zero(), "ln.gt")
                            .unwrap();
                        let xm = b.build_float_add(x, m, "ln.xm").unwrap();
                        let xn = b
                            .build_select(gt, xm, t, "ln.xn")
                            .unwrap()
                            .into_float_value();
                        b.build_store(np, ns).unwrap();
                        b.build_store(xp, xn).unwrap();
                        let nf = b.build_signed_int_to_float(ns, f32t, "ln.nf").unwrap();
                        let d = b.build_float_sub(v, xn, "ln.d").unwrap();
                        let mm = b.build_float_div(d, nf, "ln.mm").unwrap();
                        b.build_store(mp, mm).unwrap();
                        b.build_store(tp, v).unwrap();
                    }
                    None => {
                        b.build_store(np, i32t.const_zero()).unwrap();
                        b.build_store(xp, v).unwrap();
                        b.build_store(mp, f32t.const_float(0.0)).unwrap();
                        b.build_store(tp, v).unwrap();
                    }
                }
            }
            QStmt::LineStop(cell) => {
                let w = self.lay.cw((*cell).index());
                let np = qwc(b, self.base, w, "ls.np");
                let xp = qwc(b, self.base, w + 1, "ls.xp");
                let mp = qwc(b, self.base, w + 2, "ls.mp");
                let tp = qwc(b, self.base, w + 3, "ls.tp");
                let n_old = b.build_load(i32t, np, "ls.n").unwrap().into_int_value();
                let x = b.build_load(f32t, xp, "ls.x").unwrap().into_float_value();
                let m = b.build_load(f32t, mp, "ls.m").unwrap().into_float_value();
                let t = b.build_load(f32t, tp, "ls.t").unwrap().into_float_value();
                let gt = b
                    .build_int_compare(IntPredicate::SGT, n_old, i32t.const_zero(), "ls.gt")
                    .unwrap();
                let xm = b.build_float_add(x, m, "ls.xm").unwrap();
                let xs = b
                    .build_select(gt, xm, t, "ls.xs")
                    .unwrap()
                    .into_float_value();
                b.build_store(np, i32t.const_zero()).unwrap();
                b.build_store(xp, xs).unwrap();
                b.build_store(mp, f32t.const_float(0.0)).unwrap();
                b.build_store(tp, xs).unwrap();
            }
            _ => unreachable!("stmt_hv_line: an hvcc LineSet or LineStop"),
        }
    }

    /// A shared dispatch body's call (`Call`) and a loop over a body (`Loop`).
    fn stmt_call_loop(
        &self,
        s: &pdlang_control::control::QStmt,
        loc: &mut std::collections::HashMap<u32, FloatValue<'ctx>>,
    ) {
        use pdlang_control::control::QStmt;
        let b = self.builder;
        let llctx = self.module.get_context();
        let f32t = llctx.f32_type();
        match s {
            // A shared dispatch body, called with the dispatch's ts.
            QStmt::Call { proc, args } => {
                let mut av: Vec<inkwell::values::BasicMetadataValueEnum> =
                    vec![self.base.into(), self.pctx.into(), self.ts.into()];
                av.extend(
                    args.iter()
                        .map(|a| -> inkwell::values::BasicMetadataValueEnum {
                            self.v(a, loc).into()
                        }),
                );
                b.build_call(self.pfns[*proc as usize], &av, "").unwrap();
            }
            // A loop: each carried local lives in an entry-block alloca (mem2reg promotes it), is loaded at the
            // header for the body, and is rebound by a `Recur` (a store, then a branch back to the header). A
            // body path with no `Recur` branches to the exit block, where each carried local is reloaded: after
            // the loop it holds the value of the last iteration, as in the reference machine.
            QStmt::Loop { carried, body } => {
                let slots: Vec<PointerValue<'ctx>> = carried
                    .iter()
                    .map(|c| {
                        let p = entry_alloca(b, f32t, "lp.c");
                        let v = *loc
                            .get(c)
                            .expect("a loop's carried local is defined before the loop");
                        b.build_store(p, v).unwrap();
                        p
                    })
                    .collect();
                let bh = llctx.append_basic_block(self.f, "lp.h");
                let bx = llctx.append_basic_block(self.f, "lp.x");
                b.build_unconditional_branch(bh).unwrap();
                b.position_at_end(bh);
                let mut lb = loc.clone();
                for (c, p) in carried.iter().zip(&slots) {
                    let v = b.build_load(f32t, *p, "lp.v").unwrap().into_float_value();
                    lb.insert(*c, v);
                }
                self.loops.borrow_mut().push((bh, slots.clone()));
                self.stmts(body, &mut lb);
                self.loops.borrow_mut().pop();
                if !self.terminated() {
                    b.build_unconditional_branch(bx).unwrap();
                }
                b.position_at_end(bx);
                for (c, p) in carried.iter().zip(&slots) {
                    let v = b.build_load(f32t, *p, "lp.r").unwrap().into_float_value();
                    loc.insert(*c, v);
                }
            }
            _ => unreachable!("stmt_call_loop: a Call or Loop"),
        }
    }

    /// A C external's method (`ExtCall`), a re-entrant procedure (`Reentrant`) and its recursive call (`CallSelf`).
    fn stmt_reentrant(
        &self,
        s: &pdlang_control::control::QStmt,
        loc: &mut std::collections::HashMap<u32, FloatValue<'ctx>>,
    ) {
        use pdlang_control::control::QStmt;
        let b = self.builder;
        let llctx = self.module.get_context();
        let ptrt = llctx.ptr_type(AddressSpace::default());
        match s {
            QStmt::ExtCall {
                inst,
                method,
                args,
                syms,
                arms,
            } => self.ext_call(*inst, *method, args, syms, arms, loc),
            // A re-entrant procedure: its body is an internal function `void pdlang_q_r<n>(ptr base, ptr ctx,
            // i32 ts, float x params)`, called here with the parameters' values and at each `CallSelf`. Its
            // locals are the function's own, so a nested call leaves the caller's as they were.
            QStmt::Reentrant { params, body } => {
                let pf = self.reent_fn(params.len());
                let back = b.get_insert_block().expect("a block");
                b.position_at_end(llctx.append_basic_block(pf, "entry"));
                let mut reent = self.reent.clone();
                reent.push(pf);
                let g = QGen {
                    module: self.module,
                    builder: b,
                    f: pf,
                    base: pf.get_nth_param(0).unwrap().into_pointer_value(),
                    pctx: pf.get_nth_param(1).unwrap().into_pointer_value(),
                    ts: pf.get_nth_param(2).unwrap().into_int_value(),
                    // a procedure is a send's body, which never reads a payload
                    pay: ptrt.const_null(),
                    lay: self.lay.clone(),
                    q: self.q,
                    msk: self.msk,
                    tfns: self.tfns,
                    pfns: self.pfns,
                    pd_cells: self.pd_cells,
                    loops: Default::default(),
                    reent,
                };
                let mut pl = std::collections::HashMap::new();
                for (i, p) in params.iter().enumerate() {
                    let v = pf.get_nth_param(3 + i as u32).unwrap().into_float_value();
                    pl.insert(*p, v);
                }
                g.stmts(body, &mut pl);
                if !g.terminated() {
                    b.build_return(None).unwrap();
                }
                b.position_at_end(back);
                let args: Vec<pdlang_control::control::QV> = params
                    .iter()
                    .map(|p| pdlang_control::control::QV::L(*p))
                    .collect();
                self.call_reent(pf, &args, loc);
            }
            QStmt::CallSelf { proc, args } => {
                let at = self
                    .reent
                    .len()
                    .checked_sub(1 + *proc as usize)
                    .expect("a CallSelf inside its Reentrant (internal)");
                self.call_reent(self.reent[at], args, loc);
            }
            _ => unreachable!("stmt_reentrant: an ExtCall, Reentrant or CallSelf"),
        }
    }

    /// A `Recur`: its `Loop`'s carried locals rebound, then the branch back to the loop's header.
    fn stmt_recur(
        &self,
        s: &pdlang_control::control::QStmt,
        loc: &mut std::collections::HashMap<u32, FloatValue<'ctx>>,
    ) {
        use pdlang_control::control::QStmt;
        let b = self.builder;
        match s {
            QStmt::Recur(vals) => {
                let (bh, slots) = self
                    .loops
                    .borrow()
                    .last()
                    .cloned()
                    .expect("a Recur is inside a Loop (internal)");
                assert_eq!(
                    vals.len(),
                    slots.len(),
                    "a Recur rebinds every carried local of its Loop (internal)"
                );
                // Every value is read before any is stored: a new count may read another carried local.
                let nv: Vec<FloatValue<'ctx>> = vals.iter().map(|x| self.v(x, loc)).collect();
                for (p, v) in slots.iter().zip(nv) {
                    b.build_store(*p, v).unwrap();
                }
                b.build_unconditional_branch(bh).unwrap();
            }
            _ => unreachable!("stmt_recur: a Recur"),
        }
    }

    /// One flushed message, node `v` (its slot already freed): its target among `tks` (the flushed delay's targets)
    /// runs with the dispatch's ts, then the node is unlinked (hv_cancelMessage = mq_removeMessage).
    fn flush_one(&self, tks: &[usize], v: IntValue<'ctx>) {
        let b = self.builder;
        let llctx = self.module.get_context();
        let i32t = llctx.i32_type();
        let tgp = qw(
            b,
            self.base,
            b.build_int_add(i32t.const_int(self.lay.tg as u64, false), v, "ftgi")
                .unwrap(),
            "ftgp",
        );
        let t = b.build_load(i32t, tgp, "ft").unwrap().into_int_value();
        let payp = qw(
            b,
            self.base,
            b.build_int_add(
                i32t.const_int(self.lay.pay as u64, false),
                b.build_int_mul(v, i32t.const_int(self.lay.p as u64, false), "fpm")
                    .unwrap(),
                "fpi",
            )
            .unwrap(),
            "fpay",
        );
        let bc = llctx.append_basic_block(self.f, "flush.c");
        let cases: Vec<_> = tks
            .iter()
            .map(|k| {
                (
                    i32t.const_int(*k as u64, false),
                    llctx.append_basic_block(self.f, "flush.t"),
                )
            })
            .collect();
        b.build_switch(t, bc, &cases).unwrap();
        for (i, (_, bb)) in cases.iter().enumerate() {
            b.position_at_end(*bb);
            b.build_call(
                self.tfns[tks[i]],
                &[
                    self.base.into(),
                    self.pctx.into(),
                    self.ts.into(),
                    payp.into(),
                ],
                "",
            )
            .unwrap();
            b.build_unconditional_branch(bc).unwrap();
        }
        b.position_at_end(bc);
        hv_q_unlink(self.module, b, self.base, v);
    }

    /// `(int) hv_millisecondsToSamples(ms)` = `(hv_uint32_t)(hv_max_f(0.0f, ms) * sampleRate /
    /// 1000.0)` with the run-time double sr, the QStmt::SetMs run-time arm.
    /// The sample rate (f64) from the layout's two `sr64` words.
    fn ld_sr(&self, nm: &str) -> FloatValue<'ctx> {
        let b = self.builder;
        let llctx = self.module.get_context();
        let (i64t, f64t) = (llctx.i64_type(), llctx.f64_type());
        let lo = b
            .build_int_z_extend(
                self.ldi(self.lay.sr64, &format!("{}srlo", nm)),
                i64t,
                "srlo64",
            )
            .unwrap();
        let hi = b
            .build_int_z_extend(
                self.ldi(self.lay.sr64 + 1, &format!("{}srhi", nm)),
                i64t,
                "srhi64",
            )
            .unwrap();
        let hs = b
            .build_left_shift(hi, i64t.const_int(32, false), &format!("{}srhs", nm))
            .unwrap();
        let bits = b.build_or(hs, lo, &format!("{}srbits", nm)).unwrap();
        b.build_bit_cast(bits, f64t, &format!("{}sr", nm))
            .unwrap()
            .into_float_value()
    }

    fn ms_samples(&self, x: FloatValue<'ctx>) -> IntValue<'ctx> {
        let b = self.builder;
        let llctx = self.module.get_context();
        let (i32t, i64t, f32t, f64t) = (
            llctx.i32_type(),
            llctx.i64_type(),
            llctx.f32_type(),
            llctx.f64_type(),
        );
        let m = build_libm_fminmax(b, true, x, f32t.const_float(0.0), "lnmsm");
        let lo = b
            .build_int_z_extend(self.ldi(self.lay.sr64, "lnsrlo"), i64t, "lnsrlo64")
            .unwrap();
        let hi = b
            .build_int_z_extend(self.ldi(self.lay.sr64 + 1, "lnsrhi"), i64t, "lnsrhi64")
            .unwrap();
        let hs = b
            .build_left_shift(hi, i64t.const_int(32, false), "lnsrhs")
            .unwrap();
        let bits = b.build_or(hs, lo, "lnsrbits").unwrap();
        let sr = b
            .build_bit_cast(bits, f64t, "lnsr64")
            .unwrap()
            .into_float_value();
        let me = b.build_float_ext(m, f64t, "lnmse").unwrap();
        let a = b.build_float_mul(me, sr, "lnmsr").unwrap();
        let c = b
            .build_float_div(a, f64t.const_float(1000.0), "lnms")
            .unwrap();
        b.build_float_to_unsigned_int(c, i32t, "lnsmp").unwrap()
    }

    /// `cBinop_perform_op` (HvControlBinop.c), the ops `control::rt_binop` covers.
    fn bin(
        &self,
        op: pdlang_control::control::BinOp,
        f: FloatValue<'ctx>,
        k: FloatValue<'ctx>,
    ) -> FloatValue<'ctx> {
        use inkwell::FloatPredicate as FP;
        use pdlang_control::control::BinOp as B;
        let b = self.builder;
        let f32t = self.module.get_context().f32_type();
        let one = f32t.const_float(1.0);
        let zero = f32t.const_float(0.0);
        let cmp = |p: FP| {
            let c = b.build_float_compare(p, f, k, "cmp").unwrap();
            b.build_select(c, one, zero, "cmpv")
                .unwrap()
                .into_float_value()
        };
        match op {
            B::Add => b.build_float_add(f, k, "add").unwrap(),
            B::Sub => b.build_float_sub(f, k, "sub").unwrap(),
            B::Mul => b.build_float_mul(f, k, "mul").unwrap(),
            B::Div => {
                let nz = b.build_float_compare(FP::UNE, k, zero, "knz").unwrap();
                let q = b.build_float_div(f, k, "div").unwrap();
                b.build_select(nz, q, zero, "divv")
                    .unwrap()
                    .into_float_value()
            }
            // hv_max_f / hv_min_f = fmaxf / fminf (HvUtils.h).
            B::Max => build_libm_fminmax(b, true, f, k, "max"),
            B::Min => build_libm_fminmax(b, false, f, k, "min"),
            B::Lt => cmp(FP::OLT),
            B::Lte => cmp(FP::OLE),
            B::Gt => cmp(FP::OGT),
            B::Gte => cmp(FP::OGE),
            B::Eq => cmp(FP::OEQ),
            B::Neq => cmp(FP::UNE),
            // `mtof` on a run-time value: HvControlBinop.c:57 `(f > 0.0f) ?
            // hv_pow_f(f, k) : 0.0f`, hv_pow_f = libm `powf` (HvUtils.h:258; a nobuiltin libm
            // call, as the cyclone kernels). The call is evaluated unconditionally and selected away
            // for f <= 0 (powf has no side effect the patch can observe).
            B::Pow => {
                let pos = b.build_float_compare(FP::OGT, f, zero, "powpos").unwrap();
                let p = libm_call_f32(self.module, b, f32t, "powf", &[f, k]);
                b.build_select(pos, p, zero, "powv")
                    .unwrap()
                    .into_float_value()
            }
            // The rest of cBinop_perform_op (quotes queueops [B1] 30-58). hvcc's `(int) x` is
            // C's conversion (undefined out of range); here LLVM's DEFINED `fptosi.sat` (NaN -> 0, saturating; the
            // emcc oracle's non-trapping conversion). The C traps of hvcc (`INT_MIN / -1`, `% (int) k` with
            // (int) k = 0 but k != 0) get a defined value instead of LLVM UB: no `sdiv` / `srem` by 0 or -1 is emitted.
            B::IntDiv | B::ModBi | B::ModUni | B::Shl | B::Shr | B::BitAnd | B::BitOr => {
                let i32t = self.module.get_context().i32_type();
                let fi = self.fptosi_sat(f);
                let ik = self.fptosi_sat(k);
                let c0 = i32t.const_int(0, false);
                let c1 = i32t.const_int(1, false);
                let cm1 = i32t.const_int(u32::MAX as u64, false);
                let itof = |i: inkwell::values::IntValue<'ctx>| {
                    b.build_signed_int_to_float(i, f32t, "itof").unwrap()
                };
                let ikz = b
                    .build_int_compare(inkwell::IntPredicate::EQ, ik, c0, "ikz")
                    .unwrap();
                let ikm1 = b
                    .build_int_compare(inkwell::IntPredicate::EQ, ik, cm1, "ikm1")
                    .unwrap();
                let bad = b.build_or(ikz, ikm1, "ikbad").unwrap();
                let safe = b
                    .build_select(bad, c1, ik, "iksafe")
                    .unwrap()
                    .into_int_value();
                match op {
                    B::IntDiv => {
                        // ik = -1: the wrapping negation (C: INT_MIN / -1 traps); ik = 0: 0.
                        let q = b.build_int_signed_div(fi, safe, "idiv").unwrap();
                        let neg = b.build_int_sub(c0, fi, "ineg").unwrap();
                        let q = b
                            .build_select(ikm1, neg, q, "idivv")
                            .unwrap()
                            .into_int_value();
                        b.build_select(ikz, zero, itof(q), "idivf")
                            .unwrap()
                            .into_float_value()
                    }
                    B::ModBi => {
                        // x % -1 = x % 1 = 0.
                        let r = b.build_int_signed_rem(fi, safe, "bimod").unwrap();
                        b.build_select(ikz, zero, itof(r), "bimodf")
                            .unwrap()
                            .into_float_value()
                    }
                    B::ModUni => {
                        let r = b.build_int_signed_rem(fi, safe, "unimod").unwrap();
                        let m = b
                            .build_select(ikz, zero, itof(r), "unimodi")
                            .unwrap()
                            .into_float_value();
                        let kz = b.build_float_compare(FP::OEQ, k, zero, "kz").unwrap();
                        let m = b
                            .build_select(kz, zero, m, "unimodk")
                            .unwrap()
                            .into_float_value();
                        let neg = b.build_float_compare(FP::OLT, m, zero, "mneg").unwrap();
                        let ak = self.intr1("llvm.fabs.f32", k);
                        let mk = b.build_float_add(m, ak, "mk").unwrap();
                        b.build_select(neg, mk, m, "unimodv")
                            .unwrap()
                            .into_float_value()
                    }
                    B::Shl | B::Shr => {
                        // The count's low 5 bits (x86 `sal`/`sar` and wasm `i32.shl`/`shr_s` mask so; C UB
                        // outside 0..31).
                        let c = b.build_and(ik, i32t.const_int(31, false), "shc").unwrap();
                        let r = if op == B::Shl {
                            b.build_left_shift(fi, c, "shl").unwrap()
                        } else {
                            b.build_right_shift(fi, c, true, "shr").unwrap()
                        };
                        itof(r)
                    }
                    B::BitAnd => itof(b.build_and(fi, ik, "band").unwrap()),
                    _ => itof(b.build_or(fi, ik, "bor").unwrap()),
                }
            }
            B::LogAnd | B::LogOr => {
                let fz = b.build_float_compare(FP::OEQ, f, zero, "fz").unwrap();
                let kz = b.build_float_compare(FP::OEQ, k, zero, "kz").unwrap();
                let c = if op == B::LogAnd {
                    b.build_or(fz, kz, "land").unwrap()
                } else {
                    b.build_and(fz, kz, "lor").unwrap()
                };
                b.build_select(c, zero, one, "logv")
                    .unwrap()
                    .into_float_value()
            }
            B::Atan2 => {
                let fz = b.build_float_compare(FP::OEQ, f, zero, "fz").unwrap();
                let kz = b.build_float_compare(FP::OEQ, k, zero, "kz").unwrap();
                let both = b.build_and(fz, kz, "bothz").unwrap();
                let a = libm_call_f32(self.module, b, f32t, "atan2f", &[f, k]);
                b.build_select(both, zero, a, "atan2v")
                    .unwrap()
                    .into_float_value()
            }
            B::PdIntDiv
            | B::PdModUni
            | B::PdPow
            | B::PdAtan2
            | B::PdMax
            | B::PdMin
            | B::PdLogAnd
            | B::PdLogOr
            | B::PdLog => self.pd_bin(op, f, k),
        }
    }

    /// Pd 0.56-5's x_arithmetic.c binops (`control::pd_binop`, libpd / pdlang mode) as
    /// libpd.a's x_arithmetic.o computes them, `control::rt_binop` op for op. `(int) x` is x86's `cvttss2si`
    /// ([`Self::x86_cvtt`]). No `sdiv` / `srem` by 0 or -1 is emitted (the divisor is `|n2|` with 0 -> 1).
    fn pd_bin(
        &self,
        op: pdlang_control::control::BinOp,
        f: FloatValue<'ctx>,
        k: FloatValue<'ctx>,
    ) -> FloatValue<'ctx> {
        use inkwell::FloatPredicate as FP;
        use inkwell::IntPredicate as IP;
        use pdlang_control::control::BinOp as B;
        let b = self.builder;
        let ctx = self.module.get_context();
        let f32t = ctx.f32_type();
        let i32t = ctx.i32_type();
        let one = f32t.const_float(1.0);
        let zero = f32t.const_float(0.0);
        let fcmp = |p: FP, x: FloatValue<'ctx>, y: FloatValue<'ctx>| {
            b.build_float_compare(p, x, y, "pdc").unwrap()
        };
        let fsel = |c, x: FloatValue<'ctx>, y: FloatValue<'ctx>| {
            b.build_select(c, x, y, "pds").unwrap().into_float_value()
        };
        let isel = |c, x: inkwell::values::IntValue<'ctx>, y: inkwell::values::IntValue<'ctx>| {
            b.build_select(c, x, y, "pdis").unwrap().into_int_value()
        };
        let i0 = i32t.const_int(0, false);
        let i1 = i32t.const_int(1, false);
        let itof = |i| b.build_signed_int_to_float(i, f32t, "pditof").unwrap();
        // `n2 < 0 ? -n2 : (n2 == 0 ? 1 : n2)` (the negation wraps, as x86's `neg`).
        let absdiv = |n2| {
            let neg = b.build_int_compare(IP::SLT, n2, i0, "pdn2neg").unwrap();
            let z = b.build_int_compare(IP::EQ, n2, i0, "pdn2z").unwrap();
            let m = b.build_int_sub(i0, n2, "pdn2m").unwrap();
            let nz = isel(z, i1, n2);
            isel(neg, m, nz)
        };
        match op {
            B::PdIntDiv => {
                let n2 = absdiv(self.x86_cvtt(k));
                let n1 = self.x86_cvtt(f);
                let n2m1 = b.build_int_sub(n2, i1, "pdn2m1").unwrap();
                let adj = b.build_int_sub(n1, n2m1, "pdn1adj").unwrap();
                let n1neg = b.build_int_compare(IP::SLT, n1, i0, "pdn1neg").unwrap();
                let n1 = isel(n1neg, adj, n1);
                itof(b.build_int_signed_div(n1, n2, "pdidiv").unwrap())
            }
            B::PdModUni => {
                let n2 = absdiv(self.x86_cvtt(k));
                let r = b
                    .build_int_signed_rem(self.x86_cvtt(f), n2, "pdmod")
                    .unwrap();
                let rn = b.build_int_add(r, n2, "pdmodp").unwrap();
                let neg = b.build_int_compare(IP::SLT, r, i0, "pdmodneg").unwrap();
                itof(isel(neg, rn, r))
            }
            B::PdPow => {
                // f1 == 0 or NaN: f2 >= 0; f1 > 0: always; f1 < 0: `f2 - (float)(int) f2` equal or unordered to 0.
                // powf is evaluated unconditionally and selected away (no observable side effect).
                let p = libm_call_f32(self.module, b, f32t, "powf", &[f, k]);
                let fz = fcmp(FP::UEQ, f, zero);
                let kge = fcmp(FP::OGE, k, zero);
                let fpos = fcmp(FP::OGT, f, zero);
                let d = b
                    .build_float_sub(k, itof(self.x86_cvtt(k)), "pdpowd")
                    .unwrap();
                let dint = fcmp(FP::UEQ, d, zero);
                let t = ctx.bool_type().const_int(1, false);
                let rest = b
                    .build_select(fpos, t, dint, "pdpowr")
                    .unwrap()
                    .into_int_value();
                let take = b
                    .build_select(fz, kge, rest, "pdpowt")
                    .unwrap()
                    .into_int_value();
                fsel(take, p, zero)
            }
            B::PdAtan2 => {
                let fz = fcmp(FP::UEQ, f, zero);
                let kz = fcmp(FP::UEQ, k, zero);
                let both = b.build_and(fz, kz, "pdbothz").unwrap();
                let a = libm_call_f32(self.module, b, f32t, "atan2f", &[f, k]);
                fsel(both, k, a)
            }
            B::PdMax => fsel(fcmp(FP::OGT, f, k), f, k),
            B::PdMin => fsel(fcmp(FP::OLT, f, k), f, k),
            B::PdLogAnd | B::PdLogOr => {
                let fnz = b
                    .build_int_compare(IP::NE, self.x86_cvtt(f), i0, "pdfnz")
                    .unwrap();
                let knz = b
                    .build_int_compare(IP::NE, self.x86_cvtt(k), i0, "pdknz")
                    .unwrap();
                let c = if op == B::PdLogAnd {
                    b.build_and(fnz, knz, "pdland").unwrap()
                } else {
                    b.build_or(fnz, knz, "pdlor").unwrap()
                };
                fsel(c, one, zero)
            }
            B::PdLog if matches!(k.get_constant(), Some((kc, _)) if 0.0 >= kc) => {
                // A constant base <= 0 (`[log]`, `[log 0]` with no base reaching it): `0 >= f1 ? -1000 : logf(f1)`.
                let le = b.build_float_compare(FP::OGE, zero, f, "pdlogle").unwrap();
                let l = libm_call_f32(self.module, b, f32t, "logf", &[f]);
                b.build_select(le, f32t.const_float(-1000.0), l, "pdlogv")
                    .unwrap()
                    .into_float_value()
            }
            B::PdLog => {
                // `0 >= f1 ? -1000 : (0 >= f2 ? logf(f1) : logf(f1) / logf(f2))` (`comiss`: a NaN takes logf). Both
                // logf calls are evaluated unconditionally and selected away (no observable side effect).
                let l1 = libm_call_f32(self.module, b, f32t, "logf", &[f]);
                let l2 = libm_call_f32(self.module, b, f32t, "logf", &[k]);
                let q = b.build_float_div(l1, l2, "pdlogq").unwrap();
                let nobase = fsel(fcmp(FP::OGE, zero, k), l1, q);
                fsel(fcmp(FP::OGE, zero, f), f32t.const_float(-1000.0), nobase)
            }
            _ => unreachable!("pd_bin: not a Pd binop"),
        }
    }

    /// Pd's control `tabread4` at `x` over a table of `len >= 4` points, `load(j)` the
    /// point `j` (an i32 in `0 .. len`): [`pdlang_control::control::pd_tabread4`]'s operations in its order, branch-free, with
    /// no fast-math flag (libpd.a's `tabread4_float`).
    /// Under `-fprecision=single` the double tail is binary32, in the same order. `n`: the table's length as a
    /// run-time i32 (`>= 4`) in place of `len` (a host-loaded `-resize` table's, [`pdlang_control::control::QE::Cell4L`]).
    fn tab4(
        &self,
        len: u32,
        n: Option<inkwell::values::IntValue<'ctx>>,
        x: FloatValue<'ctx>,
        load: &dyn Fn(inkwell::values::IntValue<'ctx>) -> FloatValue<'ctx>,
    ) -> FloatValue<'ctx> {
        use inkwell::FloatPredicate as FP;
        let b = self.builder;
        let llctx = self.module.get_context();
        let i32t = llctx.i32_type();
        let f32t = llctx.f32_type();
        let k = |v: u64| i32t.const_int(v, false);
        // The length minus `d`, as an i32.
        let less = |d: u32, nm: &str| match n {
            Some(n) => b.build_int_sub(n, k(d as u64), nm).unwrap(),
            None => k((len - d) as u64),
        };
        let le1 = b
            .build_float_compare(FP::OLE, x, f32t.const_float(1.0), "tr4.le1")
            .unwrap();
        let n2 = match n {
            Some(_) => b
                .build_signed_int_to_float(less(2, "tr4.n2"), f32t, "tr4.n2f")
                .unwrap(),
            None => f32t.const_float((len - 2) as f64),
        };
        let ge = b.build_float_compare(FP::OGE, x, n2, "tr4.ge").unwrap();
        // i = (int) x, clamped to 1 .. len - 3 (a no-op wherever the formula's value is used but for NaN).
        let i = self.x86_cvtt(x);
        let top = less(3, "tr4.n3");
        let hi = b
            .build_int_compare(IntPredicate::SGT, i, top, "tr4.hi")
            .unwrap();
        let i = b
            .build_select(hi, top, i, "tr4.ih")
            .unwrap()
            .into_int_value();
        let lo = b
            .build_int_compare(IntPredicate::SLT, i, k(1), "tr4.lo")
            .unwrap();
        let i = b
            .build_select(lo, k(1), i, "tr4.i")
            .unwrap()
            .into_int_value();
        let fi = b.build_signed_int_to_float(i, f32t, "tr4.if").unwrap();
        let frac = b.build_float_sub(x, fi, "tr4.frac").unwrap();
        let at = |d: i64, nm: &str| {
            let j = b
                .build_int_add(i, i32t.const_int(d as u64, true), nm)
                .unwrap();
            load(j)
        };
        let pa = at(-1, "tr4.ja");
        let pb = at(0, "tr4.jb");
        let pc = at(1, "tr4.jc");
        let pd = at(2, "tr4.jd");
        let three = f32t.const_float(3.0);
        let cmb = b.build_float_sub(pc, pb, "tr4.cmb").unwrap();
        let t = b.build_float_sub(pa, pd, "tr4.amd").unwrap();
        let c3 = b.build_float_mul(cmb, three, "tr4.c3").unwrap();
        let t = b.build_float_add(t, c3, "tr4.t1").unwrap();
        let t = b.build_float_mul(t, frac, "tr4.t2").unwrap();
        let a2 = b.build_float_add(pa, pa, "tr4.a2").unwrap();
        let t = b.build_float_sub(t, a2, "tr4.t3").unwrap();
        let b3 = b.build_float_mul(pb, three, "tr4.b3").unwrap();
        let u = b.build_float_sub(b3, pd, "tr4.u").unwrap();
        let t = b.build_float_add(t, u, "tr4.t").unwrap();
        let r = if single_precision() {
            // `-fprecision=single`: the f64 tail in binary32, `((t * ((1 - frac) * 0.1666667f) + cminusb) * frac)
            // + b`.
            let w = b
                .build_float_sub(f32t.const_float(1.0), frac, "tr4.omf")
                .unwrap();
            let w = b
                .build_float_mul(w, f32t.const_float(0.1666667f32 as f64), "tr4.w")
                .unwrap();
            let r = b.build_float_mul(t, w, "tr4.r1").unwrap();
            let r = b.build_float_add(r, cmb, "tr4.r2").unwrap();
            let r = b.build_float_mul(r, frac, "tr4.r3").unwrap();
            b.build_float_add(r, pb, "tr4.r").unwrap()
        } else {
            self.tab4_tail_f64(t, cmb, pb, frac)
        };
        let v1 = load(k(1));
        let vn = load(less(2, "tr4.jn"));
        let r = b
            .build_select(ge, vn, r, "tr4.sge")
            .unwrap()
            .into_float_value();
        b.build_select(le1, v1, r, "tr4.v")
            .unwrap()
            .into_float_value()
    }

    /// [`Self::tab4`]'s tail in double, libpd.a's order: `(float)(((double)t * ((1 - (double)frac) *
    /// (double)0.1666667f) + (double)cminusb) * (double)frac + (double)b)`.
    fn tab4_tail_f64(
        &self,
        t: FloatValue<'ctx>,
        cmb: FloatValue<'ctx>,
        pb: FloatValue<'ctx>,
        frac: FloatValue<'ctx>,
    ) -> FloatValue<'ctx> {
        let b = self.builder;
        let llctx = self.module.get_context();
        let f32t = llctx.f32_type();
        let f64t = llctx.f64_type();
        let fd = b.build_float_ext(frac, f64t, "tr4.fd").unwrap();
        let w = b
            .build_float_sub(f64t.const_float(1.0), fd, "tr4.omf")
            .unwrap();
        let w = b
            .build_float_mul(w, f64t.const_float(0.1666667f32 as f64), "tr4.w")
            .unwrap();
        let td = b.build_float_ext(t, f64t, "tr4.td").unwrap();
        let cd = b.build_float_ext(cmb, f64t, "tr4.cd").unwrap();
        let bd = b.build_float_ext(pb, f64t, "tr4.bd").unwrap();
        let r = b.build_float_mul(td, w, "tr4.r1").unwrap();
        let r = b.build_float_add(r, cd, "tr4.r2").unwrap();
        let r = b.build_float_mul(r, fd, "tr4.r3").unwrap();
        let r = b.build_float_add(r, bd, "tr4.r4").unwrap();
        b.build_float_trunc(r, f32t, "tr4.r").unwrap()
    }

    /// The word of point `idx` (a [`pdlang_control::control::QE::PdIdx`] value) of the run-time-written
    /// table in cells `base .. base + len`: `fptosi.sat`, then an unsigned clamp to `len - 1` (defined for every f32).
    fn mtab_ptr(
        &self,
        base: u32,
        len: u32,
        idx: &pdlang_control::control::QV,
        loc: &std::collections::HashMap<u32, FloatValue<'ctx>>,
    ) -> inkwell::values::PointerValue<'ctx> {
        let b = self.builder;
        let i32t = self.module.get_context().i32_type();
        let x = self.v(idx, loc);
        let n = self.fptosi_sat(x);
        let top = i32t.const_int(len.max(1) as u64 - 1, false);
        let inr = b
            .build_int_compare(IntPredicate::ULT, n, top, "mtab.in")
            .unwrap();
        let n = b
            .build_select(inr, n, top, "mtab.i")
            .unwrap()
            .into_int_value();
        let (rb, w0) = q_run(b, self.base, &self.lay, base, "mtab.b");
        let w = b
            .build_int_add(n, i32t.const_int(w0 as u64, false), "mtab.w")
            .unwrap();
        qw(b, rb, w, "mtab.p")
    }

    /// A [`pdlang_control::control::QStmt::Fill`]: `v` stored into each of the `len` points of the run-time-written
    /// table in cells `base .. base + len`, in a loop from point 0 (Pd's `garray_const`).
    fn mtab_fill(&self, base: u32, len: u32, v: FloatValue<'ctx>) {
        if len == 0 {
            return;
        }
        let b = self.builder;
        let llctx = self.module.get_context();
        let i32t = llctx.i32_type();
        let (rb, w0) = q_run(b, self.base, &self.lay, base, "fill.b");
        let entry = b.get_insert_block().expect("block");
        let body = llctx.append_basic_block(self.f, "fill.body");
        let done = llctx.append_basic_block(self.f, "fill.done");
        b.build_unconditional_branch(body).unwrap();
        b.position_at_end(body);
        let pi = b.build_phi(i32t, "fill.i").unwrap();
        let i = pi.as_basic_value().into_int_value();
        let w = b
            .build_int_add(i, i32t.const_int(w0 as u64, false), "fill.w")
            .unwrap();
        b.build_store(qw(b, rb, w, "fill.p"), v).unwrap();
        let next = b
            .build_int_add(i, i32t.const_int(1, false), "fill.n")
            .unwrap();
        let more = b
            .build_int_compare(
                IntPredicate::ULT,
                next,
                i32t.const_int(len as u64, false),
                "fill.more",
            )
            .unwrap();
        b.build_conditional_branch(more, body, done).unwrap();
        pi.add_incoming(&[(&i32t.const_zero(), entry), (&next, body)]);
        b.position_at_end(done);
    }

    /// A [`QStmt::Normalize`]: Pd's `garray_normalize` (`src/g_array.c` ~1036) over the run-time-written table in
    /// cells `base .. base + len`, `f` the factor: a constant (already 1 for one of 0 or less) or a run-time value,
    /// on which Pd's `if (f <= 0) f = 1;` runs here (an ordered compare: a NaN factor stays NaN, as in Pd). One loop
    /// takes the largest `|point|` in double as Pd's does (`if (v > maxv) maxv = v; if (-v > maxv) maxv = -v;`,
    /// ordered compares, so a NaN point is skipped); when it is above 0, a second loop multiplies every point, widened
    /// to double, by the double `f / max` and stores it back as a float. Always double, as Pd's `double` locals (no
    /// fast-math flag).
    fn mtab_normalize(
        &self,
        base: u32,
        len: u32,
        f: &pdlang_control::control::QV,
        loc: &std::collections::HashMap<u32, FloatValue<'ctx>>,
    ) {
        use inkwell::FloatPredicate as FP;
        use pdlang_control::control::QV;
        if len == 0 {
            return;
        }
        let b = self.builder;
        let llctx = self.module.get_context();
        let i32t = llctx.i32_type();
        let f32t = llctx.f32_type();
        let f64t = llctx.f64_type();
        let (rb, w0) = q_run(b, self.base, &self.lay, base, "norm.b");
        let one = i32t.const_int(1, false);
        let lenk = i32t.const_int(len as u64, false);
        let ptr = |i: inkwell::values::IntValue<'ctx>, nm: &str| {
            let w = b
                .build_int_add(i, i32t.const_int(w0 as u64, false), nm)
                .unwrap();
            qw(b, rb, w, nm)
        };
        // The max loop.
        let entry = b.get_insert_block().expect("block");
        let mbody = llctx.append_basic_block(self.f, "norm.max");
        let mdone = llctx.append_basic_block(self.f, "norm.maxd");
        b.build_unconditional_branch(mbody).unwrap();
        b.position_at_end(mbody);
        let pi = b.build_phi(i32t, "norm.i").unwrap();
        let pm = b.build_phi(f64t, "norm.m").unwrap();
        let i = pi.as_basic_value().into_int_value();
        let m = pm.as_basic_value().into_float_value();
        let x = b
            .build_load(f32t, ptr(i, "norm.p"), "norm.x")
            .unwrap()
            .into_float_value();
        let v = b.build_float_ext(x, f64t, "norm.v").unwrap();
        let gt = b.build_float_compare(FP::OGT, v, m, "norm.gt").unwrap();
        let m1 = b
            .build_select(gt, v, m, "norm.m1")
            .unwrap()
            .into_float_value();
        let nv = b.build_float_neg(v, "norm.nv").unwrap();
        let ngt = b.build_float_compare(FP::OGT, nv, m1, "norm.ngt").unwrap();
        let m2 = b
            .build_select(ngt, nv, m1, "norm.m2")
            .unwrap()
            .into_float_value();
        let next = b.build_int_add(i, one, "norm.n").unwrap();
        let more = b
            .build_int_compare(IntPredicate::ULT, next, lenk, "norm.more")
            .unwrap();
        b.build_conditional_branch(more, mbody, mdone).unwrap();
        pi.add_incoming(&[(&i32t.const_zero(), entry), (&next, mbody)]);
        pm.add_incoming(&[(&f64t.const_zero(), entry), (&m2, mbody)]);
        // The scale loop, when the max is above 0.
        b.position_at_end(mdone);
        let sbody = llctx.append_basic_block(self.f, "norm.scale");
        let done = llctx.append_basic_block(self.f, "norm.done");
        let pos = b
            .build_float_compare(FP::OGT, m2, f64t.const_zero(), "norm.pos")
            .unwrap();
        let fd = match f {
            QV::K(k) => f64t.const_float(f64::from(*k)),
            QV::L(_) => {
                let x = self.v(f, loc);
                let le = b
                    .build_float_compare(FP::OLE, x, f32t.const_zero(), "norm.fle")
                    .unwrap();
                let x = b
                    .build_select(le, f32t.const_float(1.0), x, "norm.f")
                    .unwrap()
                    .into_float_value();
                b.build_float_ext(x, f64t, "norm.fd").unwrap()
            }
        };
        let r = b.build_float_div(fd, m2, "norm.r").unwrap();
        b.build_conditional_branch(pos, sbody, done).unwrap();
        b.position_at_end(sbody);
        let pj = b.build_phi(i32t, "norm.j").unwrap();
        let j = pj.as_basic_value().into_int_value();
        let p = ptr(j, "norm.q");
        let x = b.build_load(f32t, p, "norm.y").unwrap().into_float_value();
        let y = b.build_float_ext(x, f64t, "norm.yd").unwrap();
        let y = b.build_float_mul(y, r, "norm.s").unwrap();
        let y = b.build_float_trunc(y, f32t, "norm.st").unwrap();
        b.build_store(p, y).unwrap();
        let jn = b.build_int_add(j, one, "norm.jn").unwrap();
        let more = b
            .build_int_compare(IntPredicate::ULT, jn, lenk, "norm.jmore")
            .unwrap();
        b.build_conditional_branch(more, sbody, done).unwrap();
        pj.add_incoming(&[(&i32t.const_zero(), mdone), (&jn, sbody)]);
        b.position_at_end(done);
    }

    /// A [`pdlang_control::control::QE::CellRange`]: a loop over the `k` points from point
    /// `o` of the run-time-written table in cells `base .. base + len` (`o` clamped to `0 .. len`, `k` to `0 .. len -
    /// o`, so every load stays inside the run). `Sum`: libpd.a's `array_sum_bang` order (x_array.o; [`pdlang_control::control::pd_array_sum`]): up to 6 points in order
    /// from 0.0; more: two f64 lanes over groups of 4 (lane 0 points 0 + 2, lane 1 points 1 + 3; from -0.0 when the
    /// group count is 3 mod 4, else 0.0), lane 1 + lane 0, then the remaining points in order; the f64 sum rounded to
    /// f32. `Max` / `Min` (`MaxAt` / `MinAt` the index): from -1e30 / 1e30 and index -1, the index moves on a strictly
    /// greater (smaller) point, the value is `best > v ? best : v` (`<` for min) ([`pdlang_control::control::pd_array_extreme`]).
    /// No fast-math flag. Under `-fprecision=single` `Sum`'s lanes and sums are binary32, in the same order. `lenv` is
    /// `len` as an i32: a constant, or a host-loaded `-resize` table's run-time length ([`pdlang_control::control::QE::CellRangeL`]).
    fn cell_range(
        &self,
        op: pdlang_control::control::CellOp,
        base: u32,
        lenv: inkwell::values::IntValue<'ctx>,
        o: &pdlang_control::control::QV,
        k: &pdlang_control::control::QV,
        loc: &std::collections::HashMap<u32, FloatValue<'ctx>>,
    ) -> FloatValue<'ctx> {
        use inkwell::FloatPredicate as FP;
        use pdlang_control::control::CellOp;
        let b = self.builder;
        let llctx = self.module.get_context();
        let i32t = llctx.i32_type();
        let f32t = llctx.f32_type();
        // The sum's type: double, or float under `-fprecision=single` (the same lanes and order).
        let single = single_precision();
        let f64t = if single { f32t } else { llctx.f64_type() };
        let ext = |v: FloatValue<'ctx>, nm: &str| {
            if single {
                v
            } else {
                b.build_float_ext(v, f64t, nm).unwrap()
            }
        };
        // o, k: the f32 integers as i32, clamped (0 .. len, then 0 .. len - o).
        let clamp =
            |x: inkwell::values::IntValue<'ctx>, top: inkwell::values::IntValue<'ctx>, nm: &str| {
                let neg = b
                    .build_int_compare(IntPredicate::SLT, x, i32t.const_zero(), nm)
                    .unwrap();
                let x = b
                    .build_select(neg, i32t.const_zero(), x, nm)
                    .unwrap()
                    .into_int_value();
                let over = b.build_int_compare(IntPredicate::SGT, x, top, nm).unwrap();
                b.build_select(over, top, x, nm).unwrap().into_int_value()
            };
        let oi = clamp(self.fptosi_sat(self.v(o, loc)), lenv, "cr.o");
        let rest = b.build_int_sub(lenv, oi, "cr.rest").unwrap();
        let ki = clamp(self.fptosi_sat(self.v(k, loc)), rest, "cr.k");
        let (rb, wb) = q_run(b, self.base, &self.lay, base, "cr.b");
        let w0 = b
            .build_int_add(oi, i32t.const_int(wb as u64, false), "cr.w0")
            .unwrap();
        // Point i of the range (0 <= i < k) as f32.
        let point = |i: inkwell::values::IntValue<'ctx>, nm: &str| {
            let w = b.build_int_add(w0, i, nm).unwrap();
            b.build_load(f32t, qw(b, rb, w, nm), nm)
                .unwrap()
                .into_float_value()
        };
        let one = i32t.const_int(1, false);
        let entry = b.get_insert_block().expect("block");
        match op {
            CellOp::Sum => {
                let bvec = llctx.append_basic_block(self.f, "crs.vec");
                let bvh = llctx.append_basic_block(self.f, "crs.vh");
                let bvb = llctx.append_basic_block(self.f, "crs.vb");
                let bvx = llctx.append_basic_block(self.f, "crs.vx");
                let bth = llctx.append_basic_block(self.f, "crs.th");
                let btb = llctx.append_basic_block(self.f, "crs.tb");
                let btx = llctx.append_basic_block(self.f, "crs.tx");
                let small = b
                    .build_int_compare(IntPredicate::SLE, ki, i32t.const_int(6, false), "crs.small")
                    .unwrap();
                b.build_conditional_branch(small, bth, bvec).unwrap();
                // The vector part: g = k / 4 groups.
                b.position_at_end(bvec);
                let g = b
                    .build_right_shift(ki, i32t.const_int(2, false), false, "crs.g")
                    .unwrap();
                let g3 = b.build_and(g, i32t.const_int(3, false), "crs.g3").unwrap();
                let is3 = b
                    .build_int_compare(IntPredicate::EQ, g3, i32t.const_int(3, false), "crs.is3")
                    .unwrap();
                let init = b
                    .build_select(
                        is3,
                        f64t.const_float(-0.0),
                        f64t.const_float(0.0),
                        "crs.init",
                    )
                    .unwrap()
                    .into_float_value();
                b.build_unconditional_branch(bvh).unwrap();
                b.position_at_end(bvh);
                let pj = b.build_phi(i32t, "crs.j").unwrap();
                let pa0 = b.build_phi(f64t, "crs.a0").unwrap();
                let pa1 = b.build_phi(f64t, "crs.a1").unwrap();
                let j = pj.as_basic_value().into_int_value();
                let a0 = pa0.as_basic_value().into_float_value();
                let a1 = pa1.as_basic_value().into_float_value();
                let more = b
                    .build_int_compare(IntPredicate::SLT, j, g, "crs.more")
                    .unwrap();
                b.build_conditional_branch(more, bvb, bvx).unwrap();
                b.position_at_end(bvb);
                let i0 = b
                    .build_int_mul(j, i32t.const_int(4, false), "crs.i0")
                    .unwrap();
                let x = |d: u64, nm: &str| {
                    let i = b.build_int_add(i0, i32t.const_int(d, false), nm).unwrap();
                    ext(point(i, nm), nm)
                };
                let (x0, x1, x2, x3) = (
                    x(0, "crs.x0"),
                    x(1, "crs.x1"),
                    x(2, "crs.x2"),
                    x(3, "crs.x3"),
                );
                let s02 = b.build_float_add(x0, x2, "crs.s02").unwrap();
                let s13 = b.build_float_add(x1, x3, "crs.s13").unwrap();
                let a0n = b.build_float_add(a0, s02, "crs.a0n").unwrap();
                let a1n = b.build_float_add(a1, s13, "crs.a1n").unwrap();
                let jn = b.build_int_add(j, one, "crs.jn").unwrap();
                b.build_unconditional_branch(bvh).unwrap();
                pj.add_incoming(&[(&i32t.const_zero(), bvec), (&jn, bvb)]);
                pa0.add_incoming(&[(&init, bvec), (&a0n, bvb)]);
                pa1.add_incoming(&[(&init, bvec), (&a1n, bvb)]);
                b.position_at_end(bvx);
                let sv = b.build_float_add(a1, a0, "crs.sv").unwrap();
                let start = b
                    .build_int_mul(g, i32t.const_int(4, false), "crs.start")
                    .unwrap();
                b.build_unconditional_branch(bth).unwrap();
                // The points left (all of them for k <= 6), in order.
                b.position_at_end(bth);
                let pi = b.build_phi(i32t, "crs.i").unwrap();
                let ps = b.build_phi(f64t, "crs.s").unwrap();
                let i = pi.as_basic_value().into_int_value();
                let s = ps.as_basic_value().into_float_value();
                let more = b
                    .build_int_compare(IntPredicate::SLT, i, ki, "crs.tmore")
                    .unwrap();
                b.build_conditional_branch(more, btb, btx).unwrap();
                b.position_at_end(btb);
                let xv = ext(point(i, "crs.t"), "crs.td");
                let sn = b.build_float_add(s, xv, "crs.sn").unwrap();
                let in_ = b.build_int_add(i, one, "crs.in").unwrap();
                b.build_unconditional_branch(bth).unwrap();
                pi.add_incoming(&[(&i32t.const_zero(), entry), (&start, bvx), (&in_, btb)]);
                ps.add_incoming(&[(&f64t.const_float(0.0), entry), (&sv, bvx), (&sn, btb)]);
                b.position_at_end(btx);
                if single {
                    s
                } else {
                    b.build_float_trunc(s, f32t, "crs.v").unwrap()
                }
            }
            CellOp::Max | CellOp::MaxAt | CellOp::Min | CellOp::MinAt => {
                let max = matches!(op, CellOp::Max | CellOp::MaxAt);
                let bh = llctx.append_basic_block(self.f, "cre.h");
                let bb = llctx.append_basic_block(self.f, "cre.b");
                let bx = llctx.append_basic_block(self.f, "cre.x");
                b.build_unconditional_branch(bh).unwrap();
                b.position_at_end(bh);
                let pi = b.build_phi(i32t, "cre.i").unwrap();
                let pv = b.build_phi(f32t, "cre.best").unwrap();
                let pn = b.build_phi(i32t, "cre.bi").unwrap();
                let i = pi.as_basic_value().into_int_value();
                let best = pv.as_basic_value().into_float_value();
                let bi = pn.as_basic_value().into_int_value();
                let more = b
                    .build_int_compare(IntPredicate::SLT, i, ki, "cre.more")
                    .unwrap();
                b.build_conditional_branch(more, bb, bx).unwrap();
                b.position_at_end(bb);
                let v = point(i, "cre.v");
                let (pa, pb) = if max {
                    (FP::OGT, FP::OGT)
                } else {
                    (FP::OLT, FP::OLT)
                };
                let better = b.build_float_compare(pa, v, best, "cre.better").unwrap();
                let at = b.build_int_add(oi, i, "cre.at").unwrap();
                let bin = b
                    .build_select(better, at, bi, "cre.bin")
                    .unwrap()
                    .into_int_value();
                let keep = b.build_float_compare(pb, best, v, "cre.keep").unwrap();
                let bestn = b
                    .build_select(keep, best, v, "cre.bestn")
                    .unwrap()
                    .into_float_value();
                let in_ = b.build_int_add(i, one, "cre.in").unwrap();
                b.build_unconditional_branch(bh).unwrap();
                let init = f32t.const_float(if max { -1e30 } else { 1e30 });
                pi.add_incoming(&[(&i32t.const_zero(), entry), (&in_, bb)]);
                pv.add_incoming(&[(&init, entry), (&bestn, bb)]);
                pn.add_incoming(&[(&i32t.const_all_ones(), entry), (&bin, bb)]);
                b.position_at_end(bx);
                if matches!(op, CellOp::MaxAt | CellOp::MinAt) {
                    b.build_signed_int_to_float(bi, f32t, "cre.idx").unwrap()
                } else {
                    best
                }
            }
        }
    }

    /// A [`pdlang_control::control::QE::CellQuant`]: `array_quantile_float` (x_array.c:697-715; the order of libpd.a's x_array.o; [`pdlang_control::control::pd_array_quantile`]) over the `k` points from point `o` of the table in cells `base .. base +
    /// len` (`o`, `k` clamped as [`Self::cell_range`]'s): the f64 sum, in order, of the points `> 0`, times `(double)
    /// f`; then for `i` in `0 .. k - 1` a point `> 0` is subtracted and the walk stops when the sum is `< 0`. The value
    /// is `i` as f32. No fast-math flag. Under `-fprecision=single` the sum and the walk are binary32, in the
    /// same order.
    fn cell_quant(
        &self,
        base: u32,
        len: u32,
        o: &pdlang_control::control::QV,
        k: &pdlang_control::control::QV,
        f: &pdlang_control::control::QV,
        loc: &std::collections::HashMap<u32, FloatValue<'ctx>>,
    ) -> FloatValue<'ctx> {
        use inkwell::FloatPredicate as FP;
        let b = self.builder;
        let llctx = self.module.get_context();
        let i32t = llctx.i32_type();
        let f32t = llctx.f32_type();
        // The sums' type: double, or float under `-fprecision=single`.
        let single = single_precision();
        let f64t = if single { f32t } else { llctx.f64_type() };
        let ext = |v: FloatValue<'ctx>, nm: &str| {
            if single {
                v
            } else {
                b.build_float_ext(v, f64t, nm).unwrap()
            }
        };
        let lenv = i32t.const_int(len as u64, false);
        let clamp =
            |x: inkwell::values::IntValue<'ctx>, top: inkwell::values::IntValue<'ctx>, nm: &str| {
                let neg = b
                    .build_int_compare(IntPredicate::SLT, x, i32t.const_zero(), nm)
                    .unwrap();
                let x = b
                    .build_select(neg, i32t.const_zero(), x, nm)
                    .unwrap()
                    .into_int_value();
                let over = b.build_int_compare(IntPredicate::SGT, x, top, nm).unwrap();
                b.build_select(over, top, x, nm).unwrap().into_int_value()
            };
        let fv = self.v(f, loc);
        let oi = clamp(self.fptosi_sat(self.v(o, loc)), lenv, "cq.o");
        let rest = b.build_int_sub(lenv, oi, "cq.rest").unwrap();
        let ki = clamp(self.fptosi_sat(self.v(k, loc)), rest, "cq.k");
        let (rb, wb) = q_run(b, self.base, &self.lay, base, "cq.b");
        let w0 = b
            .build_int_add(oi, i32t.const_int(wb as u64, false), "cq.w0")
            .unwrap();
        let point = |i: inkwell::values::IntValue<'ctx>, nm: &str| {
            let w = b.build_int_add(w0, i, nm).unwrap();
            b.build_load(f32t, qw(b, rb, w, nm), nm)
                .unwrap()
                .into_float_value()
        };
        let one = i32t.const_int(1, false);
        let zero32 = f32t.const_float(0.0);
        let entry = b.get_insert_block().expect("block");
        // The sum of the positive points.
        let bsh = llctx.append_basic_block(self.f, "cqs.h");
        let bsb = llctx.append_basic_block(self.f, "cqs.b");
        let bsx = llctx.append_basic_block(self.f, "cqs.x");
        b.build_unconditional_branch(bsh).unwrap();
        b.position_at_end(bsh);
        let pi = b.build_phi(i32t, "cqs.i").unwrap();
        let ps = b.build_phi(f64t, "cqs.s").unwrap();
        let i = pi.as_basic_value().into_int_value();
        let s = ps.as_basic_value().into_float_value();
        let more = b
            .build_int_compare(IntPredicate::SLT, i, ki, "cqs.more")
            .unwrap();
        b.build_conditional_branch(more, bsb, bsx).unwrap();
        b.position_at_end(bsb);
        let x = point(i, "cqs.v");
        let pos = b
            .build_float_compare(FP::OGT, x, zero32, "cqs.pos")
            .unwrap();
        let xd = ext(x, "cqs.xd");
        let sa = b.build_float_add(s, xd, "cqs.sa").unwrap();
        let sn = b
            .build_select(pos, sa, s, "cqs.sn")
            .unwrap()
            .into_float_value();
        let in_ = b.build_int_add(i, one, "cqs.in").unwrap();
        b.build_unconditional_branch(bsh).unwrap();
        pi.add_incoming(&[(&i32t.const_zero(), entry), (&in_, bsb)]);
        ps.add_incoming(&[(&f64t.const_float(0.0), entry), (&sn, bsb)]);
        b.position_at_end(bsx);
        let fd = ext(fv, "cq.fd");
        let s0 = b.build_float_mul(s, fd, "cq.s0").unwrap();
        let km1 = b.build_int_sub(ki, one, "cq.km1").unwrap();
        // The walk over the first k - 1 points.
        let bwh = llctx.append_basic_block(self.f, "cqw.h");
        let bwb = llctx.append_basic_block(self.f, "cqw.b");
        let bwl = llctx.append_basic_block(self.f, "cqw.l");
        let bwx = llctx.append_basic_block(self.f, "cqw.x");
        b.build_unconditional_branch(bwh).unwrap();
        b.position_at_end(bwh);
        let pj = b.build_phi(i32t, "cqw.i").unwrap();
        let pw = b.build_phi(f64t, "cqw.s").unwrap();
        let j = pj.as_basic_value().into_int_value();
        let w = pw.as_basic_value().into_float_value();
        let more = b
            .build_int_compare(IntPredicate::SLT, j, km1, "cqw.more")
            .unwrap();
        b.build_conditional_branch(more, bwb, bwx).unwrap();
        b.position_at_end(bwb);
        let x = point(j, "cqw.v");
        let pos = b
            .build_float_compare(FP::OGT, x, zero32, "cqw.pos")
            .unwrap();
        let xd = ext(x, "cqw.xd");
        let wd = b.build_float_sub(w, xd, "cqw.wd").unwrap();
        let wn = b
            .build_select(pos, wd, w, "cqw.wn")
            .unwrap()
            .into_float_value();
        let neg = b
            .build_float_compare(FP::OLT, wn, f64t.const_float(0.0), "cqw.neg")
            .unwrap();
        b.build_conditional_branch(neg, bwx, bwl).unwrap();
        b.position_at_end(bwl);
        let jn = b.build_int_add(j, one, "cqw.jn").unwrap();
        b.build_unconditional_branch(bwh).unwrap();
        pj.add_incoming(&[(&i32t.const_zero(), bsx), (&jn, bwl)]);
        pw.add_incoming(&[(&s0, bsx), (&wn, bwl)]);
        b.position_at_end(bwx);
        let pr = b.build_phi(i32t, "cqw.r").unwrap();
        pr.add_incoming(&[(&j, bwh), (&j, bwb)]);
        b.build_signed_int_to_float(pr.as_basic_value().into_int_value(), f32t, "cq.idx")
            .unwrap()
    }

    /// x86's `cvttss2si` (`control::x86_cvtt`): `fptosi.sat` inside the int range, INT_MIN
    /// for NaN or outside it.
    fn x86_cvtt(&self, x: FloatValue<'ctx>) -> inkwell::values::IntValue<'ctx> {
        use inkwell::FloatPredicate as FP;
        let b = self.builder;
        let ctx = self.module.get_context();
        let f32t = ctx.f32_type();
        let i32t = ctx.i32_type();
        let lo = b
            .build_float_compare(FP::OGE, x, f32t.const_float(-2147483648.0), "cvtlo")
            .unwrap();
        let hi = b
            .build_float_compare(FP::OLT, x, f32t.const_float(2147483648.0), "cvthi")
            .unwrap();
        let inr = b.build_and(lo, hi, "cvtin").unwrap();
        let v = self.fptosi_sat(x);
        b.build_select(inr, v, i32t.const_int(0x8000_0000, false), "cvtv")
            .unwrap()
            .into_int_value()
    }

    /// A [`pdlang_control::control::QE::PdVSnap`] (`vsnapshot_tilde_bang`, `d_ctl.c:563-577`): the held block's sample at
    /// `idx`, `(int)(clock_gettimesince(x_time) * x_sampspermsec)` clamped to 0..63, as
    /// [`pdlang_control::control::pd_vsnap_index`]: `(cur - x_time) / 14112.0 * (double)(sr / 1000.0f)`, the divide and
    /// the product in double, `fptosi.sat` (NaN -> 0). With the sample clock (pdlang mode) `idx` is
    /// [`pdlang_control::control::pd_vsnap_index_sc`]: `(cur - x_time + (us >> 7)) / us` in i64, a negative sum 0.
    fn pd_vsnap(&self, c: u32) -> FloatValue<'ctx> {
        use pdlang_control::control::{VSNAP_HELD, VSNAP_N, VSNAP_XT};
        let b = self.builder;
        let llctx = self.module.get_context();
        let i32t = llctx.i32_type();
        let i64t = llctx.i64_type();
        let f32t = llctx.f32_type();
        let f64t = llctx.f64_type();
        let top = (VSNAP_N - 1) as u64;
        let idx = if self.lay.sc.is_some() {
            let cur = qt_load(
                b,
                qwc(b, self.base, self.lay.pd + QP_CUR, "vs.curp"),
                &self.lay,
                "vs.cur",
            )
            .into_int_value();
            let xt = qt_load(
                b,
                qwc(b, self.base, self.lay.cw((c + VSNAP_XT) as usize), "vs.xtp"),
                &self.lay,
                "vs.xt",
            )
            .into_int_value();
            let d = b.build_int_sub(cur, xt, "vs.d").unwrap();
            let us = qt_us(b, self.base, &self.lay);
            let eps = b
                .build_right_shift(us, i64t.const_int(7, false), false, "vs.eps")
                .unwrap();
            let t = b.build_int_add(d, eps, "vs.t").unwrap();
            let neg = b
                .build_int_compare(IntPredicate::SLT, t, i64t.const_zero(), "vs.neg")
                .unwrap();
            let t = b
                .build_select(neg, i64t.const_zero(), t, "vs.t0")
                .unwrap()
                .into_int_value();
            let q = b.build_int_unsigned_div(t, us, "vs.q").unwrap();
            let big = b
                .build_int_compare(IntPredicate::UGT, q, i64t.const_int(top, false), "vs.big")
                .unwrap();
            let q = b
                .build_select(big, i64t.const_int(top, false), q, "vs.qc")
                .unwrap()
                .into_int_value();
            b.build_int_truncate(q, i32t, "vs.i").unwrap()
        } else {
            let cur = load_f64(
                b,
                qwc(b, self.base, self.lay.pd + QP_CUR, "vs.curp"),
                "vs.cur",
            );
            let xt = load_f64(
                b,
                qwc(b, self.base, self.lay.cw((c + VSNAP_XT) as usize), "vs.xtp"),
                "vs.xt",
            );
            let d = b.build_float_sub(cur, xt, "vs.d").unwrap();
            let ms = b
                .build_float_div(
                    d,
                    f64t.const_float(pdlang_control::control::PD_UNITS_PER_MS),
                    "vs.ms",
                )
                .unwrap();
            let srf = b
                .build_load(f32t, qwc(b, self.base, self.lay.sr, "vs.srp"), "vs.sr")
                .unwrap()
                .into_float_value();
            let spm = b
                .build_float_div(srf, f32t.const_float(1000.0), "vs.spm")
                .unwrap();
            let spm = b.build_float_ext(spm, f64t, "vs.spmd").unwrap();
            let v = b.build_float_mul(ms, spm, "vs.v").unwrap();
            let nm = "llvm.fptosi.sat.i32.f64";
            let fun = self.module.get_function(nm).unwrap_or_else(|| {
                self.module
                    .add_function(nm, i32t.fn_type(&[f64t.into()], false), None)
            });
            let i = b
                .build_call(fun, &[v.into()], "vs.fi")
                .unwrap()
                .try_as_basic_value()
                .basic()
                .expect("int")
                .into_int_value();
            let lo = b
                .build_int_compare(IntPredicate::SLT, i, i32t.const_zero(), "vs.lo")
                .unwrap();
            let i = b
                .build_select(lo, i32t.const_zero(), i, "vs.i0")
                .unwrap()
                .into_int_value();
            let hi = b
                .build_int_compare(IntPredicate::SGT, i, i32t.const_int(top, false), "vs.hi")
                .unwrap();
            b.build_select(hi, i32t.const_int(top, false), i, "vs.i63")
                .unwrap()
                .into_int_value()
        };
        let held = self.lay.cw((c + VSNAP_HELD) as usize);
        let w = b
            .build_int_add(idx, i32t.const_int(held as u64, false), "vs.w")
            .unwrap();
        b.build_load(f32t, qw(b, self.base, w, "vs.p"), "vs.val")
            .unwrap()
            .into_float_value()
    }

    /// `llvm.fptosi.sat.i32.f32` (defined for every f32: NaN -> 0, out of range saturates).
    fn fptosi_sat(&self, x: FloatValue<'ctx>) -> inkwell::values::IntValue<'ctx> {
        let llctx = self.module.get_context();
        let i32t = llctx.i32_type();
        let nm = "llvm.fptosi.sat.i32.f32";
        let fty = i32t.fn_type(&[llctx.f32_type().into()], false);
        let fun = self
            .module
            .get_function(nm)
            .unwrap_or_else(|| self.module.add_function(nm, fty, None));
        self.builder
            .build_call(fun, &[x.into()], "fptosi")
            .unwrap()
            .try_as_basic_value()
            .basic()
            .expect("int")
            .into_int_value()
    }

    /// A one-argument f32 LLVM intrinsic (`llvm.fabs.f32`, `llvm.sqrt.f32`, `llvm.floor.f32`, ...).
    fn intr1(&self, nm: &str, x: FloatValue<'ctx>) -> FloatValue<'ctx> {
        let f32t = self.module.get_context().f32_type();
        let fty = f32t.fn_type(&[f32t.into()], false);
        let fun = self
            .module
            .get_function(nm)
            .unwrap_or_else(|| self.module.add_function(nm, fty, None));
        self.builder
            .build_call(fun, &[x.into()], "intr")
            .unwrap()
            .try_as_basic_value()
            .basic()
            .expect("float")
            .into_float_value()
    }

    /// `cUnop_onMessage` (quotes queueops [U1] + [H1]) on a run-time f32, the ops
    /// `control::rt_unop` covers: the transcendental ones as `nobuiltin` calls to the target libm's `sinf cosf tanf
    /// atanf expf logf` (the functions hvcc's C calls), `fabsf sqrtf floorf ceilf` as the exact LLVM
    /// intrinsics (IEEE-exact, the same value as the libm call), `log2` / `log10` = `K * logf(f)` with hvcc's f32
    /// literals, `sqrt` / `log*` give 0 for f <= 0 (the call is evaluated and selected away, no observable effect),
    /// `wrap` = `f - floorf(f)` (libs/pd/wrap.pd [L5]). No fast-math flag.
    fn un(&self, op: pdlang_control::control::UnOp, f: FloatValue<'ctx>) -> FloatValue<'ctx> {
        use inkwell::FloatPredicate as FP;
        use pdlang_control::control::UnOp as U;
        let b = self.builder;
        let f32t = self.module.get_context().f32_type();
        let zero = f32t.const_float(0.0);
        let pos = || b.build_float_compare(FP::OGT, f, zero, "upos").unwrap();
        let sel = |c, x: FloatValue<'ctx>| {
            b.build_select(c, x, zero, "uposv")
                .unwrap()
                .into_float_value()
        };
        let lib = |nm: &str| libm_call_f32(self.module, b, f32t, nm, &[f]);
        match op {
            U::Abs => self.intr1("llvm.fabs.f32", f),
            U::Sin => lib("sinf"),
            U::Cos => lib("cosf"),
            U::Tan => lib("tanf"),
            U::Atan => lib("atanf"),
            U::Exp => lib("expf"),
            U::Sqrt => {
                let c = pos();
                sel(c, self.intr1("llvm.sqrt.f32", f))
            }
            U::Log => {
                let c = pos();
                sel(c, lib("logf"))
            }
            U::Log2 | U::Log10 => {
                let c = pos();
                let kk = if op == U::Log2 {
                    pdlang_control::control::unop_k_log2()
                } else {
                    pdlang_control::control::unop_k_log10()
                };
                let l = lib("logf");
                let m = b
                    .build_float_mul(f32t.const_float(kk.into()), l, "ulogk")
                    .unwrap();
                sel(c, m)
            }
            U::Wrap => {
                let fl = self.intr1("llvm.floor.f32", f);
                b.build_float_sub(f, fl, "wrap").unwrap()
            }
            U::Floor => self.intr1("llvm.floor.f32", f),
            U::Ceil => self.intr1("llvm.ceil.f32", f),
            U::PdMtof | U::PdFtom | U::PdDbtopow | U::PdDbtorms | U::PdPowtodb | U::PdRmstodb => {
                self.pd_acoustic(op, f)
            }
            // Pd's `[exp]` (`(double) f > 87.3365 ? 8.49975e37f : expf(f)`),
            // `control::pd_logexp`.
            U::PdExp if single_precision() => {
                // `-fprecision=single`: `(double) f > MAXLOG` as the float compare `f > m`, m the largest float
                // at or below MAXLOG (no float lies between m and MAXLOG): the same result for every f.
                let big = f32t
                    .const_float(f32::from_bits(pdlang_control::control::PD_EXP_MAX_BITS).into());
                let gt = b
                    .build_float_compare(
                        FP::OGT,
                        f,
                        f32t.const_float(pd_maxlog_f32().into()),
                        "pdexpgt",
                    )
                    .unwrap();
                b.build_select(gt, big, lib("expf"), "pdexpv")
                    .unwrap()
                    .into_float_value()
            }
            U::PdExp => {
                let f64t = self.module.get_context().f64_type();
                let fd = b.build_float_ext(f, f64t, "pdexpd").unwrap();
                let maxlog =
                    f64t.const_float(f64::from_bits(pdlang_control::control::PD_MAXLOG_BITS));
                let gt = b
                    .build_float_compare(FP::OGT, fd, maxlog, "pdexpgt")
                    .unwrap();
                let big = f32t
                    .const_float(f32::from_bits(pdlang_control::control::PD_EXP_MAX_BITS).into());
                b.build_select(gt, big, lib("expf"), "pdexpv")
                    .unwrap()
                    .into_float_value()
            }
        }
    }

    /// `control::pd_acoustic` on a run-time f32, Pd 0.56-5's x_acoustics as libpd.a
    /// computes it: the float compare / clamp, the arithmetic in double with the target libm's `exp` / `log`
    /// (`nobuiltin`), `fptrunc` to float. Separate `fmul` / `fadd` (no contraction).
    ///
    /// Under `-fprecision=single` ([`crate::compile::lowering_precision`]) the formula is the signal objects'
    /// binary32 one, [`super::kernels::pd_acoustic_single_f32`]: x_acoustics.c's control forms are d_math.c's.
    fn pd_acoustic(
        &self,
        op: pdlang_control::control::UnOp,
        f: FloatValue<'ctx>,
    ) -> FloatValue<'ctx> {
        use inkwell::FloatPredicate as FP;
        use pdlang_control::control::pd_acoustic_k as K;
        use pdlang_control::control::UnOp as U;
        let b = self.builder;
        let ctx = self.module.get_context();
        let f32t = ctx.f32_type();
        if single_precision() {
            use super::UnOp as S;
            let sop = match op {
                U::PdMtof => S::PdMtof,
                U::PdFtom => S::PdFtom,
                U::PdDbtopow => S::PdDbtopow,
                U::PdDbtorms => S::PdDbtorms,
                U::PdPowtodb => S::PdPowtodb,
                U::PdRmstodb => S::PdRmstodb,
                _ => unreachable!("pd_acoustic called with {:?}", op),
            };
            return super::kernels::pd_acoustic_single_f32(self.module, b, f32t, sop, f);
        }
        let f64t = ctx.f64_type();
        let kd = |bits: u64| f64t.const_float(f64::from_bits(bits));
        let kf = |v: f32| f32t.const_float(v.into());
        let sel = |c, x: FloatValue<'ctx>, y: FloatValue<'ctx>| {
            b.build_select(c, x, y, "pdacs").unwrap().into_float_value()
        };
        // `x < m ? x : m` (`minss x, m`: a NaN gives m).
        let clamp = |m: f32| {
            let c = b.build_float_compare(FP::OLT, f, kf(m), "pdaclt").unwrap();
            sel(c, f, kf(m))
        };
        let ext = |x: FloatValue<'ctx>| b.build_float_ext(x, f64t, "pdacd").unwrap();
        let mul = |x, y| b.build_float_mul(x, y, "pdacm").unwrap();
        let call = |nm: &str, x: FloatValue<'ctx>| libm_call_f32(self.module, b, f64t, nm, &[x]);
        let trunc = |x: FloatValue<'ctx>| b.build_float_trunc(x, f32t, "pdacf").unwrap();
        match op {
            U::PdMtof => {
                let lo = b
                    .build_float_compare(FP::OLE, f, kf(-1500.0), "pdacle")
                    .unwrap();
                let e = call("exp", mul(ext(clamp(1499.0)), kd(K::MTOF_A)));
                sel(lo, kf(0.0), trunc(mul(e, kd(K::MTOF_B))))
            }
            U::PdFtom => {
                let pos = b
                    .build_float_compare(FP::OGT, f, kf(0.0), "pdacgt")
                    .unwrap();
                let l = call("log", mul(ext(f), kd(K::FTOM_A)));
                sel(pos, trunc(mul(l, kd(K::FTOM_B))), kf(-1500.0))
            }
            U::PdPowtodb | U::PdRmstodb => {
                let kk = if op == U::PdPowtodb {
                    K::POWTODB_K
                } else {
                    K::RMSTODB_K
                };
                let le = b
                    .build_float_compare(FP::OLE, f, kf(0.0), "pdacle")
                    .unwrap();
                let l = mul(call("log", ext(f)), kd(kk));
                let r = trunc(b.build_float_add(l, kd(K::HUNDRED), "pdaca").unwrap());
                let rp = b
                    .build_float_compare(FP::OGT, r, kf(0.0), "pdacgt")
                    .unwrap();
                sel(le, kf(0.0), sel(rp, r, kf(0.0)))
            }
            _ => {
                let (m, kk) = if op == U::PdDbtopow {
                    (870.0, K::DBTOPOW_K)
                } else {
                    (485.0, K::DBTORMS_K)
                };
                let le = b
                    .build_float_compare(FP::OLE, f, kf(0.0), "pdacle")
                    .unwrap();
                let d = b
                    .build_float_sub(ext(clamp(m)), kd(K::HUNDRED), "pdacs")
                    .unwrap();
                sel(le, kf(0.0), trunc(call("exp", mul(d, kd(kk)))))
            }
        }
    }
}
