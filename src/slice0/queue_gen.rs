//! The run-time queue's dispatch functions (`QGen`: a `QueuePlan` lowered to IR).

use super::*;

/// The target functions and `pdlang_q_run`; returns the run function.
pub(super) fn build_queue_fns<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    q: &crate::control::QueuePlan,
    lay: &QLayout,
    msk: &[f32],
    pd_cells: &[u32],
) -> FunctionValue<'ctx> {
    let llctx = module.get_context();
    let i32t = llctx.i32_type();
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let voidt = llctx.void_type();
    let tty = voidt.fn_type(&[ptrt.into(), ptrt.into(), i32t.into(), ptrt.into()], false);
    let tfns: Vec<FunctionValue> = (0..q.targets.len())
        .map(|k| module.add_function(&format!("pdlang_q_t{}", k), tty, Some(Linkage::Internal)))
        .collect();
    // Cycle 74 (w1-fm10, B77 (b)): one internal function per shared dispatch body, `void pdlang_q_p<j>(ptr base, ptr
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
            lay: *lay,
            q,
            msk,
            tfns: &tfns,
            pfns: &pfns,
            pd_cells,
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
            lay: *lay,
            q,
            msk,
            tfns: &tfns,
            pfns: &pfns,
            pd_cells,
        };
        let mut loc = std::collections::HashMap::new();
        // Cycle 74 (w1-fm10): the shared form when the plan has one.
        g.stmts(t.sbody.as_ref().unwrap_or(&t.body), &mut loc);
        builder.build_return(None).unwrap();
    }
    if pdq_list(q) {
        return build_queue_run_pdlist(module, builder, q, lay, &tfns);
    }
    if q.pd {
        return build_queue_run_pd(module, builder, q, lay, &tfns);
    }
    build_queue_run_hv(module, builder, q, lay, &tfns)
}

/// Cycle 121 (B115 part 1, hvcc mode): `pdlang_q_run(base, ctx, now)`, hvcc's `hv_processInline` message loop
/// (`while (mq_hasMessageBefore(&mq, nextBlock)) { node = mq_peek(&mq); node->sendMessage(...); mq_pop(&mq); }`):
/// while the pending list's head is due (`ts <= now`), dispatch it with its `ts`, then unlink it and free it
/// (`pdlang_q_unlink`, which finds the head at once); then `q_min` = the head's ts (-1 = none).
fn build_queue_run_hv<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    q: &crate::control::QueuePlan,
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
            clear_first_slot(builder, base, lay, d as usize, h);
        }
        builder
            .build_call(
                tfns[k],
                &[base.into(), pctx.into(), hts.into(), payp.into()],
                "",
            )
            .unwrap();
        if q.targets[k].host.is_some() {
            // Cycle 54: the node held a host message: one fewer pending.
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

/// Cycle 122 (B115 part 2a, libpd / pdlang mode): `pdlang_q_run(base, ctx, now)` on the sorted list
/// (`build_pd_list_fns`), Pd's `sched_tick` loop (`while (clock_setlist && clock_setlist->c_settime <
/// next_sys_time)`, `m_sched.c:365-390`): while the head's Pd time `s < A`, set `cur = s`, clear its delay slot, run
/// its body with ts = `now`, then unlink it; then `pmin` = the head's `s` (+inf when empty). The head is master's
/// least `(s, insertion)` node, so the order is the scan's.
fn build_queue_run_pdlist<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    q: &crate::control::QueuePlan,
    lay: &QLayout,
    tfns: &[FunctionValue<'ctx>],
) -> FunctionValue<'ctx> {
    use inkwell::FloatPredicate as FP;
    let llctx = module.get_context();
    let i32t = llctx.i32_type();
    let f64t = llctx.f64_type();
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
    store_f64(builder, minp, f64t.const_float(f64::INFINITY));
    builder.build_return(None).unwrap();
    builder.position_at_end(bhave);
    let hs = load_f64(builder, qnode_s(builder, base, lay, h, "hsp"), "hs");
    let a = load_f64(builder, qwc(builder, base, lay.pd + QP_A, "pap"), "pa");
    let due = builder.build_float_compare(FP::OLT, hs, a, "due").unwrap();
    builder.build_conditional_branch(due, bdue, blater).unwrap();
    builder.position_at_end(blater);
    store_f64(builder, minp, hs);
    builder.build_return(None).unwrap();
    builder.position_at_end(bdue);
    store_f64(builder, qwc(builder, base, lay.pd + QP_CUR, "pcurp"), hs);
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
            clear_first_slot(builder, base, lay, d as usize, h);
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

/// Cycle 106 (pd mode, docs/DESIGN-pd-ticks.md rules T + O): `pdlang_q_run(base, ctx, now)`, called at a tick start
/// after `A += TPT`: pop the least `(s, insertion)` node while `s < A` (Pd's `sched_tick` loop, `m_sched.c:365-390`),
/// re-scanning after each body so a node set inside the tick also runs; then `pmin` = the least pending `s` (+inf
/// when none). A node's body runs with ts = `now` (the delivery sample) and the pd word `cur` = its `s`.
fn build_queue_run_pd<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    q: &crate::control::QueuePlan,
    lay: &QLayout,
    tfns: &[FunctionValue<'ctx>],
) -> FunctionValue<'ctx> {
    use inkwell::FloatPredicate as FP;
    let llctx = module.get_context();
    let i32t = llctx.i32_type();
    let f64t = llctx.f64_type();
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let voidt = llctx.void_type();
    let rty = voidt.fn_type(&[ptrt.into(), ptrt.into(), i32t.into()], false);
    let rf = module.add_function("pdlang_q_run", rty, Some(Linkage::Internal));
    let base = rf.get_nth_param(0).unwrap().into_pointer_value();
    let pctx = rf.get_nth_param(1).unwrap().into_pointer_value();
    let now = rf.get_nth_param(2).unwrap().into_int_value();
    let entry = llctx.append_basic_block(rf, "entry");
    let bloop = llctx.append_basic_block(rf, "loop");
    builder.position_at_end(entry);
    let bestp = builder.build_alloca(i32t, "best").unwrap();
    let bsp = builder.build_alloca(f64t, "bs").unwrap();
    let bsqp = builder.build_alloca(i32t, "bsq").unwrap();
    let kp = builder.build_alloca(i32t, "k").unwrap();
    builder.build_unconditional_branch(bloop).unwrap();
    builder.position_at_end(bloop);
    let m1 = i32t.const_int(u32::MAX as u64, false);
    let inf = f64t.const_float(f64::INFINITY);
    builder.build_store(bestp, m1).unwrap();
    builder.build_store(bsp, inf).unwrap();
    builder.build_store(bsqp, m1).unwrap();
    builder.build_store(kp, i32t.const_zero()).unwrap();
    let bscan = llctx.append_basic_block(rf, "scan");
    let bnode = llctx.append_basic_block(rf, "node");
    let btake = llctx.append_basic_block(rf, "take");
    let bnext = llctx.append_basic_block(rf, "next");
    let bend = llctx.append_basic_block(rf, "scanned");
    builder.build_unconditional_branch(bscan).unwrap();
    let scanb = pdq_variant() == "scanb";
    builder.position_at_end(bscan);
    let k = builder
        .build_load(i32t, kp, "k.v")
        .unwrap()
        .into_int_value();
    // Cycle 122 (variant scanb): bounded by the high-water mark (word `fr`), the in-use test first.
    let bound = if scanb {
        builder
            .build_load(i32t, qwc(builder, base, lay.fr, "hwmp"), "hwm")
            .unwrap()
            .into_int_value()
    } else {
        i32t.const_int(lay.n as u64, false)
    };
    let more = builder
        .build_int_compare(IntPredicate::ULT, k, bound, "more")
        .unwrap();
    builder.build_conditional_branch(more, bnode, bend).unwrap();
    builder.position_at_end(bnode);
    let off = |w: usize, k: IntValue<'ctx>, nm: &str| {
        builder
            .build_int_add(i32t.const_int(w as u64, false), k, nm)
            .unwrap()
    };
    let tgv = builder
        .build_load(i32t, qw(builder, base, off(lay.tg, k, "tgi"), "tgp"), "tg")
        .unwrap()
        .into_int_value();
    let used = builder
        .build_int_compare(IntPredicate::SGE, tgv, i32t.const_zero(), "used")
        .unwrap();
    let used = if scanb {
        let bcmp = llctx.append_basic_block(rf, "cmp");
        builder.build_conditional_branch(used, bcmp, bnext).unwrap();
        builder.position_at_end(bcmp);
        llctx.bool_type().const_all_ones()
    } else {
        used
    };
    let sv = load_f64(builder, qnode_s(builder, base, lay, k, "sp"), "s");
    let sqv = builder
        .build_load(i32t, qw(builder, base, off(lay.sq, k, "sqi"), "sqp"), "sq")
        .unwrap()
        .into_int_value();
    let best = builder
        .build_load(i32t, bestp, "best.v")
        .unwrap()
        .into_int_value();
    let bs = builder
        .build_load(f64t, bsp, "bs.v")
        .unwrap()
        .into_float_value();
    let bsq = builder
        .build_load(i32t, bsqp, "bsq.v")
        .unwrap()
        .into_int_value();
    let none = builder
        .build_int_compare(IntPredicate::EQ, best, m1, "none")
        .unwrap();
    let lt = builder.build_float_compare(FP::OLT, sv, bs, "lt").unwrap();
    let eq = builder.build_float_compare(FP::OEQ, sv, bs, "eq").unwrap();
    let slt = builder
        .build_int_compare(IntPredicate::ULT, sqv, bsq, "slt")
        .unwrap();
    let tie = builder.build_and(eq, slt, "tie").unwrap();
    let better = builder
        .build_or(none, builder.build_or(lt, tie, "b1").unwrap(), "b2")
        .unwrap();
    let take = builder.build_and(used, better, "takeit").unwrap();
    builder
        .build_conditional_branch(take, btake, bnext)
        .unwrap();
    builder.position_at_end(btake);
    builder.build_store(bestp, k).unwrap();
    builder.build_store(bsp, sv).unwrap();
    builder.build_store(bsqp, sqv).unwrap();
    builder.build_unconditional_branch(bnext).unwrap();
    builder.position_at_end(bnext);
    let k1 = builder
        .build_int_add(k, i32t.const_int(1, false), "k1")
        .unwrap();
    builder.build_store(kp, k1).unwrap();
    builder.build_unconditional_branch(bscan).unwrap();
    builder.position_at_end(bend);
    let best = builder
        .build_load(i32t, bestp, "best.f")
        .unwrap()
        .into_int_value();
    let bs = builder
        .build_load(f64t, bsp, "bs.f")
        .unwrap()
        .into_float_value();
    let none = builder
        .build_int_compare(IntPredicate::EQ, best, m1, "none.f")
        .unwrap();
    let minp = qwc(builder, base, lay.pd + QP_MIN, "pminp");
    let bempty = llctx.append_basic_block(rf, "empty");
    let bhave = llctx.append_basic_block(rf, "have");
    builder
        .build_conditional_branch(none, bempty, bhave)
        .unwrap();
    builder.position_at_end(bempty);
    store_f64(builder, minp, inf);
    if scanb {
        // nothing in use below the mark: every node is free
        builder
            .build_store(qwc(builder, base, lay.fr, "hwmp0"), i32t.const_zero())
            .unwrap();
    }
    builder.build_return(None).unwrap();
    builder.position_at_end(bhave);
    let a = load_f64(builder, qwc(builder, base, lay.pd + QP_A, "pap"), "pa");
    let due = builder.build_float_compare(FP::OLT, bs, a, "due").unwrap();
    let blater = llctx.append_basic_block(rf, "later");
    let bdue = llctx.append_basic_block(rf, "due");
    builder.build_conditional_branch(due, bdue, blater).unwrap();
    builder.position_at_end(blater);
    store_f64(builder, minp, bs);
    builder.build_return(None).unwrap();
    builder.position_at_end(bdue);
    store_f64(builder, qwc(builder, base, lay.pd + QP_CUR, "pcurp"), bs);
    let t = builder
        .build_load(
            i32t,
            qw(builder, base, off(lay.tg, best, "tgb"), "tgbp"),
            "t",
        )
        .unwrap()
        .into_int_value();
    let payp = qw(
        builder,
        base,
        builder
            .build_int_add(
                i32t.const_int(lay.pay as u64, false),
                builder
                    .build_int_mul(best, i32t.const_int(lay.p as u64, false), "pm")
                    .unwrap(),
                "pi",
            )
            .unwrap(),
        "payp",
    );
    let bafter = llctx.append_basic_block(rf, "dispatched");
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
            clear_first_slot(builder, base, lay, d as usize, best);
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
    builder
        .build_store(qw(builder, base, off(lay.tg, best, "tgf"), "tgfp"), m1)
        .unwrap();
    builder.build_unconditional_branch(bloop).unwrap();
    rf
}

/// Clear the first of delay `d`'s 8 slots that holds node `k` (unrolled, branchless).
fn clear_first_slot<'ctx>(
    builder: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    lay: &QLayout,
    d: usize,
    k: IntValue<'ctx>,
) {
    let llctx = k.get_type().get_context();
    let i32t = llctx.i32_type();
    let i1t = llctx.bool_type();
    let m1 = i32t.const_int(u32::MAX as u64, false);
    let mut done = i1t.const_zero();
    for s in 0..crate::control::HV_DELAY_SLOTS {
        let p = qwc(
            builder,
            base,
            lay.sl + crate::control::HV_DELAY_SLOTS * d + s,
            "slp",
        );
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
    q: &'a crate::control::QueuePlan,
    msk: &'a [f32],
    tfns: &'a [FunctionValue<'ctx>],
    /// Cycle 74 (w1-fm10): the shared dispatch bodies' functions (`QueuePlan::procs`).
    pfns: &'a [FunctionValue<'ctx>],
    /// Cycle 104 (B105 step 1): the increment cells of pd-mode (`-fcompat=libpd`) phasor~s; empty in hvcc mode.
    pd_cells: &'a [u32],
}

impl<'a, 'ctx> QGen<'a, 'ctx> {
    /// Cycle 73 (w1-fm9): read-only queue table `t` ([`crate::control::QueuePlan::tables`]) as a private constant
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

    fn v(
        &self,
        v: &crate::control::QV,
        loc: &std::collections::HashMap<u32, FloatValue<'ctx>>,
    ) -> FloatValue<'ctx> {
        use crate::control::QV;
        let f32t = self.module.get_context().f32_type();
        match v {
            QV::K(x) => f32t.const_float(*x as f64),
            QV::L(i) => *loc.get(i).expect("local defined before use"),
        }
    }

    /// Cycle 109 (rule P): the ts a `print` reports. hvcc mode: the delivery sample. pd mode: Pd's logical time,
    /// the dispatched node's `s` (the 4r word `cur`) as a sample ([`pd_print_ts_ir`] with the 4r word `TPT`).
    fn print_ts(&self) -> IntValue<'ctx> {
        if !self.q.pd {
            return self.ts;
        }
        let b = self.builder;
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

    fn ldi(&self, w: usize, nm: &str) -> IntValue<'ctx> {
        let i32t = self.module.get_context().i32_type();
        self.builder
            .build_load(i32t, qwc(self.builder, self.base, w, nm), nm)
            .unwrap()
            .into_int_value()
    }

    fn stmts(
        &self,
        body: &[crate::control::QStmt],
        loc: &mut std::collections::HashMap<u32, FloatValue<'ctx>>,
    ) {
        use crate::control::{QAtom, QCond, QStmt, QE};
        use inkwell::FloatPredicate as FP;
        let b = self.builder;
        let llctx = self.module.get_context();
        let i32t = llctx.i32_type();
        let i64t = llctx.i64_type();
        let f32t = llctx.f32_type();
        let f64t = llctx.f64_type();
        let ptrt = llctx.ptr_type(AddressSpace::default());
        let m1 = i32t.const_int(u32::MAX as u64, false);
        let nslot = crate::control::HV_DELAY_SLOTS;
        for s in body {
            match s {
                QStmt::Let(i, e) => {
                    let v = match e {
                        QE::Load(c) => b
                            .build_load(
                                f32t,
                                qwc(b, self.base, self.lay.cells + *c as usize, "cellp"),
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
                        // Cycle 60 (B69): every other control unop on a run-time value.
                        QE::Un(op, x) => {
                            let x = self.v(x, loc);
                            self.un(*op, x)
                        }
                        // Cycle 54: hv_floor_f / hv_ceil_f = floorf / ceilf (llvm.floor / llvm.ceil).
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
                        // Cycle 63 (B54): cRandom_onMessage inlet 0 ([R4]) on the cell's u32 state.
                        QE::Rand(c) => {
                            let p = qwc(b, self.base, self.lay.cells + *c as usize, "rndp");
                            let st = b.build_load(i32t, p, "rnd.s").unwrap().into_int_value();
                            let s64 = b.build_int_z_extend(st, i64t, "rnd.s64").unwrap();
                            let pr = b
                                .build_int_mul(s64, i64t.const_int(279_470_273, false), "rnd.mul")
                                .unwrap();
                            let r = b
                                .build_int_unsigned_rem(
                                    pr,
                                    i64t.const_int(4_294_967_291, false),
                                    "rnd.rem",
                                )
                                .unwrap();
                            let s = b.build_int_truncate(r, i32t, "rnd.new").unwrap();
                            b.build_store(p, s).unwrap();
                            let sh = b
                                .build_right_shift(s, i32t.const_int(9, false), false, "rnd.sh")
                                .unwrap();
                            let fl = b.build_unsigned_int_to_float(sh, f32t, "rnd.f").unwrap();
                            let k = crate::control::c_float_literal(0.000_000_119_209_29);
                            b.build_float_mul(fl, f32t.const_float(k as f64), "rnd.v")
                                .unwrap()
                        }
                        // Cycle 116 (w1-pdrandom, D2): Pd's random_bang (x_misc.c:67-77) on x_state (cell c, u32)
                        // and x_f (cell c + 1, f32), `crate::control::pd_random_step` in IR. The range is
                        // trunc(x_f) for 1 <= x_f < 2^31, else 1 (gcc x86-64's cvttss2si gives INT_MIN out of
                        // range, which `n < 1` maps to 1); the product is in double, as Pd's.
                        // Cycle 117 (w2-pdmetro, D2): Pd's timer_bang2 (x_time.c:368-372, control::pd_timer_value):
                        // (float)((cur - start) / 14112), start the f64 in cells c, c + 1 (pd-mode plans only).
                        QE::PdTimer(c) => {
                            let cur = load_f64(
                                b,
                                qwc(b, self.base, self.lay.pd + QP_CUR, "ptm.curp"),
                                "ptm.cur",
                            );
                            let st = load_f64(
                                b,
                                qwc(b, self.base, self.lay.cells + *c as usize, "ptm.sp"),
                                "ptm.s",
                            );
                            let d = b.build_float_sub(cur, st, "ptm.d").unwrap();
                            let q = b
                                .build_float_div(
                                    d,
                                    self.module
                                        .get_context()
                                        .f64_type()
                                        .const_float(crate::control::PD_UNITS_PER_MS),
                                    "ptm.q",
                                )
                                .unwrap();
                            b.build_float_trunc(q, f32t, "ptm.v").unwrap()
                        }
                        QE::PdRand(c) => {
                            let p = qwc(b, self.base, self.lay.cells + *c as usize, "prnd.p");
                            let pf = qwc(b, self.base, self.lay.cells + *c as usize + 1, "prnd.pf");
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
                            let range =
                                b.build_float_to_signed_int(xs, i32t, "prnd.range").unwrap();
                            let s = b
                                .build_int_add(
                                    b.build_int_mul(
                                        st,
                                        i32t.const_int(472_940_017, false),
                                        "prnd.m",
                                    )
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
                                .build_float_mul(
                                    pr,
                                    f64t.const_float(1.0 / 4_294_967_296.0),
                                    "prnd.sc",
                                )
                                .unwrap();
                            let nv = b.build_float_to_signed_int(sc, i32t, "prnd.nv").unwrap();
                            let over = b
                                .build_int_compare(
                                    inkwell::IntPredicate::SGE,
                                    nv,
                                    range,
                                    "prnd.over",
                                )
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
                        // Cycle 73 (w1-fm9): hTable_getBuffer(t)[(hv_uint32_t) f] of a read-only table: a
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
                    };
                    loc.insert(*i, v);
                }
                QStmt::Store(c, v) => {
                    let v = self.v(v, loc);
                    b.build_store(qwc(b, self.base, self.lay.cells + *c as usize, "cellp"), v)
                        .unwrap();
                }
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
                        // Cycle 73 (w1-fm9): cTabread's guard, `f >= 0.0f && f < (float) len` (ordered: NaN false).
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
                    b.build_unconditional_branch(bm).unwrap();
                    b.position_at_end(be);
                    let mut le = loc.clone();
                    self.stmts(y, &mut le);
                    b.build_unconditional_branch(bm).unwrap();
                    b.position_at_end(bm);
                }
                QStmt::Print { label, atoms } => {
                    let consts: Option<Vec<crate::control::MAtom>> = atoms
                        .iter()
                        .map(|a| match a {
                            QAtom::Bang => Some(crate::control::MAtom::Bang),
                            QAtom::Sym(s) => Some(crate::control::MAtom::Sym(s.clone())),
                            QAtom::F(crate::control::QV::K(v)) => {
                                Some(crate::control::MAtom::F(*v))
                            }
                            QAtom::F(_) => None,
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
                        let st_ty =
                            llctx.struct_type(&[i32t.into(), f32t.into(), ptrt.into()], false);
                        let arr_ty = st_ty.array_type(atoms.len() as u32);
                        let arr = entry_alloca(b, arr_ty, "q.atoms");
                        for (i, a) in atoms.iter().enumerate() {
                            let idx = [i32t.const_zero(), i32t.const_int(i as u64, false)];
                            // SAFETY: i < atoms.len(), inside the alloca.
                            let ep = unsafe { b.build_in_bounds_gep(arr_ty, arr, &idx, "q.ap") }
                                .unwrap();
                            let (ty, fv, sp) = match a {
                                QAtom::Bang => (0u64, f32t.const_float(0.0), ptrt.const_null()),
                                QAtom::Sym(s) => {
                                    (2, f32t.const_float(0.0), timed_cstr(self.module, s))
                                }
                                QAtom::F(v) => (1, self.v(v, loc), ptrt.const_null()),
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
                // Cycle 55 (B60 step 2): `pdlang_host_send(ctx, hash, ts, floats, n)` (docs/STATE-ABI.md
                // "Host output"), hvcc's extern send `getSendHook()(_c, name, hash, m)`, called
                // synchronously from the dispatch (quotes [G1]). The import is declared on first use, so
                // a module without such a send has no new symbol.
                QStmt::HostSend { hash, atoms } => {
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
                            self.module.add_function(
                                "pdlang_host_send",
                                ty,
                                Some(Linkage::External),
                            )
                        });
                    let arr_ty = f32t.array_type(atoms.len() as u32);
                    let arr = entry_alloca(b, arr_ty, "q.out");
                    for (i, a) in atoms.iter().enumerate() {
                        let idx = [i32t.const_zero(), i32t.const_int(i as u64, false)];
                        // SAFETY: i < atoms.len(), inside the alloca.
                        let ep =
                            unsafe { b.build_in_bounds_gep(arr_ty, arr, &idx, "q.op") }.unwrap();
                        b.build_store(ep, self.v(a, loc)).unwrap();
                    }
                    b.build_call(
                        f,
                        &[
                            self.pctx.into(),
                            i32t.const_int(*hash as u64, false).into(),
                            self.ts.into(),
                            arr.into(),
                            i32t.const_int(atoms.len() as u64, false).into(),
                        ],
                        "",
                    )
                    .unwrap();
                }
                QStmt::Sched { delay, target, pay } => {
                    let d = *delay as usize;
                    // the first free slot (8 = none)
                    let mut si = i32t.const_int(nslot as u64, false);
                    for s in (0..nslot).rev() {
                        let v = self.ldi(self.lay.sl + nslot * d + s, "sl");
                        let free = b
                            .build_int_compare(IntPredicate::SLT, v, i32t.const_zero(), "free")
                            .unwrap();
                        si = b
                            .build_select(free, i32t.const_int(s as u64, false), si, "si")
                            .unwrap()
                            .into_int_value();
                    }
                    let ok1f = || {
                        b.build_int_compare(
                            IntPredicate::ULT,
                            si,
                            i32t.const_int(nslot as u64, false),
                            "ok1",
                        )
                        .unwrap()
                    };
                    let plist = pdq_list(self.q);
                    if !self.q.pd || plist {
                        let ok1 = ok1f();
                        // Cycle 121 (B115 part 1, hvcc mode): hvcc's pool: a free node is the free list's head.
                        // Cycle 122: pd mode's list shares the pool.
                        let fr = self.ldi(self.lay.fr, "fr");
                        let ok2 = b
                            .build_int_compare(IntPredicate::SGE, fr, i32t.const_zero(), "ok2")
                            .unwrap();
                        let ok = b.build_and(ok1, ok2, "ok").unwrap();
                        let bgo = llctx.append_basic_block(self.f, "sched");
                        let bm = llctx.append_basic_block(self.f, "sched.end");
                        // A full queue / delay is excluded at compile time (QDelay::bound).
                        b.build_conditional_branch(ok, bgo, bm).unwrap();
                        b.position_at_end(bgo);
                        let kk = if plist {
                            // Cycle 106 (rule X): the child's Pd time `cur + 14112 * (double) ms`.
                            let msf = b
                                .build_load(
                                    f32t,
                                    qwc(b, self.base, self.lay.ds + d, "pdmsp"),
                                    "pdms",
                                )
                                .unwrap()
                                .into_float_value();
                            let me = b.build_float_ext(msf, f64t, "pdmse").unwrap();
                            let dl = b
                                .build_float_mul(
                                    me,
                                    f64t.const_float(crate::control::PD_UNITS_PER_MS),
                                    "pdd",
                                )
                                .unwrap();
                            let cur = load_f64(
                                b,
                                qwc(b, self.base, self.lay.pd + QP_CUR, "pdcurp"),
                                "pdcur",
                            );
                            let ns = b.build_float_add(cur, dl, "pds").unwrap();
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
                                    b.build_int_mul(
                                        kk,
                                        i32t.const_int(self.lay.p as u64, false),
                                        "pm",
                                    )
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
                        };
                        let slidx = b
                            .build_int_add(
                                i32t.const_int((self.lay.sl + nslot * d) as u64, false),
                                si,
                                "sli",
                            )
                            .unwrap();
                        b.build_store(qw(b, self.base, slidx, "slk"), kk).unwrap();
                        b.build_unconditional_branch(bm).unwrap();
                        b.position_at_end(bm);
                        continue;
                    }
                    // the first free node (n = none)
                    let mut kk = i32t.const_int(self.lay.n as u64, false);
                    for k in (0..self.lay.n).rev() {
                        let v = self.ldi(self.lay.tg + k, "tg");
                        let free = b
                            .build_int_compare(IntPredicate::SLT, v, i32t.const_zero(), "nfree")
                            .unwrap();
                        kk = b
                            .build_select(free, i32t.const_int(k as u64, false), kk, "kk")
                            .unwrap()
                            .into_int_value();
                    }
                    let ok1 = ok1f();
                    let ok2 = b
                        .build_int_compare(
                            IntPredicate::ULT,
                            kk,
                            i32t.const_int(self.lay.n as u64, false),
                            "ok2",
                        )
                        .unwrap();
                    let ok = b.build_and(ok1, ok2, "ok").unwrap();
                    let bgo = llctx.append_basic_block(self.f, "sched");
                    let bm = llctx.append_basic_block(self.f, "sched.end");
                    // A full queue / delay is excluded at compile time (QDelay::bound).
                    b.build_conditional_branch(ok, bgo, bm).unwrap();
                    b.position_at_end(bgo);
                    // Cycle 106 (pd mode, rule X): the child's Pd time `cur + 14112 * (double) ms`, never truncated.
                    let (nts, ns) = if self.q.pd {
                        let msf = b
                            .build_load(f32t, qwc(b, self.base, self.lay.ds + d, "pdmsp"), "pdms")
                            .unwrap()
                            .into_float_value();
                        let me = b.build_float_ext(msf, f64t, "pdmse").unwrap();
                        let dl = b
                            .build_float_mul(
                                me,
                                f64t.const_float(crate::control::PD_UNITS_PER_MS),
                                "pdd",
                            )
                            .unwrap();
                        let cur = load_f64(
                            b,
                            qwc(b, self.base, self.lay.pd + QP_CUR, "pdcurp"),
                            "pdcur",
                        );
                        (None, Some(b.build_float_add(cur, dl, "pds").unwrap()))
                    } else {
                        let ds = self.ldi(self.lay.ds + d, "ds");
                        (Some(b.build_int_add(self.ts, ds, "nts").unwrap()), None)
                    };
                    let at = |w: usize, nm: &str| {
                        qw(
                            b,
                            self.base,
                            b.build_int_add(i32t.const_int(w as u64, false), kk, nm)
                                .unwrap(),
                            nm,
                        )
                    };
                    if let Some(nts) = nts {
                        b.build_store(at(self.lay.ts, "tsk"), nts).unwrap();
                    }
                    let seq = self.ldi(QW_SEQ, "seq");
                    b.build_store(at(self.lay.sq, "sqk"), seq).unwrap();
                    let seq1 = b
                        .build_int_add(seq, i32t.const_int(1, false), "seq1")
                        .unwrap();
                    b.build_store(qwc(b, self.base, QW_SEQ, "seqp"), seq1)
                        .unwrap();
                    b.build_store(
                        at(self.lay.tg, "tgk"),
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
                    for (j, v) in pay.iter().enumerate() {
                        let v = self.v(v, loc);
                        let pi = b
                            .build_int_add(pbase, i32t.const_int(j as u64, false), "pj")
                            .unwrap();
                        b.build_store(qw(b, self.base, pi, "payk"), v).unwrap();
                    }
                    let slidx = b
                        .build_int_add(
                            i32t.const_int((self.lay.sl + nslot * d) as u64, false),
                            si,
                            "sli",
                        )
                        .unwrap();
                    b.build_store(qw(b, self.base, slidx, "slk"), kk).unwrap();
                    if let Some(ns) = ns {
                        q_pd_set_time(b, self.base, &self.lay, kk, ns);
                        pd_hwm_bump(b, self.base, &self.lay, kk);
                    }
                    if let Some(nts) = nts {
                        let qmin = self.ldi(QW_MIN, "qmin");
                        let lt = b
                            .build_int_compare(IntPredicate::ULT, nts, qmin, "qlt")
                            .unwrap();
                        let nm = b.build_select(lt, nts, qmin, "qmin1").unwrap();
                        b.build_store(qwc(b, self.base, QW_MIN, "qminp"), nm)
                            .unwrap();
                    }
                    b.build_unconditional_branch(bm).unwrap();
                    b.position_at_end(bm);
                }
                QStmt::Clear(d) if !self.q.pd || pdq_list(self.q) => {
                    // Cycle 121 (hvcc mode): cDelay_clearAll: mq_removeMessage of every used slot's node.
                    let d = *d as usize;
                    for s in 0..nslot {
                        let w = self.lay.sl + nslot * d + s;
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
                QStmt::Clear(d) => {
                    let d = *d as usize;
                    for s in 0..nslot {
                        let w = self.lay.sl + nslot * d + s;
                        let v = self.ldi(w, "sl");
                        let used = b
                            .build_int_compare(IntPredicate::SGE, v, i32t.const_zero(), "used")
                            .unwrap();
                        let ti = b
                            .build_int_add(i32t.const_int(self.lay.tg as u64, false), v, "tgi")
                            .unwrap();
                        let idx = b
                            .build_select(
                                used,
                                ti,
                                i32t.const_int(self.lay.dummy as u64, false),
                                "ci",
                            )
                            .unwrap()
                            .into_int_value();
                        b.build_store(qw(b, self.base, idx, "cp"), m1).unwrap(); // hv_cancelMessage
                        b.build_store(qwc(b, self.base, w, "slp"), m1).unwrap();
                    }
                    b.build_store(
                        qwc(b, self.base, self.lay.dummy, "dummy"),
                        i32t.const_zero(),
                    )
                    .unwrap();
                }
                QStmt::Flush(d) => {
                    let d = *d as usize;
                    let tks: Vec<usize> = (0..self.q.targets.len())
                        .filter(|k| self.q.targets[*k].delay == Some(d as u32))
                        .collect();
                    for s in 0..nslot {
                        let w = self.lay.sl + nslot * d + s;
                        let v = self.ldi(w, "fsl");
                        let used = b
                            .build_int_compare(IntPredicate::SGE, v, i32t.const_zero(), "fused")
                            .unwrap();
                        let bgo = llctx.append_basic_block(self.f, "flush");
                        let bm = llctx.append_basic_block(self.f, "flush.end");
                        b.build_conditional_branch(used, bgo, bm).unwrap();
                        b.position_at_end(bgo);
                        b.build_store(qwc(b, self.base, w, "fslp"), m1).unwrap();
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
                        if self.q.pd && !pdq_list(self.q) {
                            b.build_store(tgp, m1).unwrap(); // hv_cancelMessage
                        } else {
                            // Cycle 121 (hvcc mode): hv_cancelMessage = mq_removeMessage.
                            hv_q_unlink(self.module, b, self.base, v);
                        }
                        b.build_unconditional_branch(bm).unwrap();
                        b.position_at_end(bm);
                    }
                    for s in 0..nslot {
                        b.build_store(qwc(b, self.base, self.lay.sl + nslot * d + s, "fclr"), m1)
                            .unwrap();
                    }
                }
                QStmt::SetMs { delay, ms } => {
                    let d = *delay as usize;
                    let v = match ms {
                        crate::control::QV::K(x) => {
                            let i = self
                                .msk
                                .iter()
                                .position(|m| m.to_bits() == x.to_bits())
                                .expect("ms const");
                            self.ldi(self.lay.msk + i, "msk")
                        }
                        crate::control::QV::L(_) if self.q.pd => {
                            // Cycle 106 (pd mode): the f32 ms, clamped at 0 (NaN -> 0), held as its bits.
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
                            b.build_bit_cast(m, i32t, "pdmsb").unwrap().into_int_value()
                        }
                        crate::control::QV::L(_) => {
                            // (hv_uint32_t)(hv_max_f(0.0f, ms) * sampleRate / 1000.0), sr as f64
                            let x = self.v(ms, loc);
                            let m = build_fp_binop_intrinsic(
                                self.module,
                                b,
                                f32t,
                                "llvm.maxnum.f32",
                                x,
                                f32t.const_float(0.0),
                                "msm",
                            );
                            let lo = b
                                .build_int_z_extend(self.ldi(self.lay.sr64, "srlo"), i64t, "srlo64")
                                .unwrap();
                            let hi = b
                                .build_int_z_extend(
                                    self.ldi(self.lay.sr64 + 1, "srhi"),
                                    i64t,
                                    "srhi64",
                                )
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
                QStmt::SetSamples { delay, v } if self.q.pd => {
                    // Cycle 106 (pd mode): samples as ms, `(float)(max(0, v) * 1000 / sr)` (f64; QMachine alike).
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
                    let cf = b.build_float_trunc(c, f32t, "pdsmf").unwrap();
                    b.build_store(qwc(b, self.base, self.lay.ds + d, "dsp"), cf)
                        .unwrap();
                }
                QStmt::SetSamples { delay, v } => {
                    let d = *delay as usize;
                    let s = match v {
                        crate::control::QV::K(x) => {
                            i32t.const_int(crate::control::samples_of(*x) as u64, false)
                        }
                        crate::control::QV::L(_) => {
                            let x = self.v(v, loc);
                            let m = build_fp_binop_intrinsic(
                                self.module,
                                b,
                                f32t,
                                "llvm.maxnum.f32",
                                f32t.const_float(0.0),
                                x,
                                "smm",
                            );
                            b.build_float_to_unsigned_int(m, i32t, "smpi").unwrap()
                        }
                    };
                    b.build_store(qwc(b, self.base, self.lay.ds + d, "dsp"), s)
                        .unwrap();
                }
                QStmt::SetInc { cell, f } => {
                    // Cycle 59 (B67): sPhasor_k_updateFrequency HV_SIMD_NONE (quotes paramsig-cycle59
                    // [S3]): step.s = (hv_int32_t)(f * (HV_PHASOR_2_32 / r)), r = the run-time sr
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
                    // Cycle 105 (B105 step 2): in a pd-mode module (Pd's cosine table present) an
                    // osc~'s cell takes the same pd step (`rt.rs` lists only phasor~ cells).
                    let pd_osc_cell = self.module.get_global(PD_COSTAB).is_some()
                        && self
                            .q
                            .osc_cells
                            .iter()
                            .any(|(n, c)| c == cell && !self.q.phasor_nodes.contains(n));
                    let inc = if pd_osc_cell {
                        // The bits above the low 11 of Pd's 2^-43-cycle step (kernels.rs
                        // PD_OSC_WORDS); the low 11 stay the init frequency's (the queue cannot
                        // reach the osc~'s state), < 2^-32 cycles per sample after a change.
                        freq_to_inc_pd_osc(self.module, b, f32t, i32t, sr, x).0
                    } else if self.pd_cells.contains(cell) {
                        // Cycle 104: Pd's step, rint((float)(f * (float)(1/sr)) * 2^32) mod 2^32.
                        freq_to_inc_pd(self.module, b, f32t, i32t, sr, x)
                    } else {
                        let xe = b.build_float_ext(x, f64t, "fe").unwrap();
                        let prod = b.build_float_mul(xe, scale, "freq_scaled").unwrap();
                        b.build_float_to_signed_int(prod, i32t, "inc").unwrap()
                    };
                    b.build_store(
                        qwc(b, self.base, self.lay.cells + *cell as usize, "incp"),
                        inc,
                    )
                    .unwrap();
                }
                QStmt::SetBits { cell, bits } => {
                    b.build_store(
                        qwc(b, self.base, self.lay.cells + *cell as usize, "bitsp"),
                        i32t.const_int(*bits as u64, false),
                    )
                    .unwrap();
                }
                // Cycle 117 (w2-pdmetro, D2): Pd's timer_bang (x_time.c:362-366): cells c, c + 1 = cur (f64).
                QStmt::PdTimerSet(c) => {
                    let cur = load_f64(
                        b,
                        qwc(b, self.base, self.lay.pd + QP_CUR, "ptms.curp"),
                        "ptms.cur",
                    );
                    store_f64(
                        b,
                        qwc(b, self.base, self.lay.cells + *c as usize, "ptms.sp"),
                        cur,
                    );
                }
                // Cycle 63 (B70): sLine_onMessage HV_SIMD_NONE (quotes fire1-cycle63 [L4]) on the four
                // cells n (i32) x m t of a queue-driven line~.
                // Cycle 107 (B105 step 3 part 3, rule L): line_tilde_float / line_tilde_stop (d_ctl.c:164-184)
                // on a pd-mode line~'s seven cells (control::PdLine): ticksleft value inc target biginc f
                // retarget. A ramp (ms > 0) sets target and retarget = nticks; a jump (no ms, ms <= 0, NaN)
                // sets value = target = v, ticksleft = retarget = 0; the kernel's tick start does the rest.
                QStmt::LineSet { cell, v, ms } if self.q.pd => {
                    let w = self.lay.cells + *cell as usize;
                    let v = self.v(v, loc);
                    let tlp = qwc(b, self.base, w, "pdln.tlp");
                    let vp = qwc(b, self.base, w + 1, "pdln.vp");
                    let tp = qwc(b, self.base, w + 3, "pdln.tp");
                    let rtp = qwc(b, self.base, w + 6, "pdln.rtp");
                    match ms {
                        Some(ms) => {
                            let msv = self.v(ms, loc);
                            let sr = self.ld_sr("pdln");
                            let nt = pd_nticks_val_ir(self.module, b, sr, msv, "pdln");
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
                QStmt::LineStop(cell) if self.q.pd => {
                    let w = self.lay.cells + *cell as usize;
                    let x = b
                        .build_load(f32t, qwc(b, self.base, w + 1, "pdls.vp"), "pdls.v")
                        .unwrap();
                    b.build_store(qwc(b, self.base, w + 3, "pdls.tp"), x)
                        .unwrap();
                    b.build_store(qwc(b, self.base, w, "pdls.tlp"), i32t.const_zero())
                        .unwrap();
                    b.build_store(qwc(b, self.base, w + 6, "pdls.rtp"), i32t.const_zero())
                        .unwrap();
                }
                QStmt::LineSet { cell, v, ms } => {
                    let w = self.lay.cells + *cell as usize;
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
                                .build_int_compare(
                                    IntPredicate::SGT,
                                    n_old,
                                    i32t.const_zero(),
                                    "ln.gt",
                                )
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
                    let w = self.lay.cells + *cell as usize;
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
                // Cycle 74 (w1-fm10, B77 (b)): a shared dispatch body, called with the dispatch's ts.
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
            }
        }
    }

    /// Cycle 63: `(int) hv_millisecondsToSamples(ms)` = `(hv_uint32_t)(hv_max_f(0.0f, ms) * sampleRate /
    /// 1000.0)` with the run-time double sr (quotes fire1-cycle63 [D3]), the QStmt::SetMs run-time arm.
    /// Cycle 107: the sample rate (f64) from the layout's two `sr64` words.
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
        let m = build_fp_binop_intrinsic(
            self.module,
            b,
            f32t,
            "llvm.maxnum.f32",
            x,
            f32t.const_float(0.0),
            "lnmsm",
        );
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
        op: crate::control::BinOp,
        f: FloatValue<'ctx>,
        k: FloatValue<'ctx>,
    ) -> FloatValue<'ctx> {
        use crate::control::BinOp as B;
        use inkwell::FloatPredicate as FP;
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
            B::Max => {
                build_fp_binop_intrinsic(self.module, b, f32t, "llvm.maxnum.f32", f, k, "max")
            }
            B::Min => {
                build_fp_binop_intrinsic(self.module, b, f32t, "llvm.minnum.f32", f, k, "min")
            }
            B::Lt => cmp(FP::OLT),
            B::Lte => cmp(FP::OLE),
            B::Gt => cmp(FP::OGT),
            B::Gte => cmp(FP::OGE),
            B::Eq => cmp(FP::OEQ),
            B::Neq => cmp(FP::UNE),
            // Cycle 59 (B67, `mtof` on a run-time value): HvControlBinop.c:57 `(f > 0.0f) ?
            // hv_pow_f(f, k) : 0.0f`, hv_pow_f = libm `powf` (HvUtils.h:258; D-OP1: a nobuiltin libm
            // call, as the cyclone kernels). The call is evaluated unconditionally and selected away
            // for f <= 0 (powf has no side effect the patch can observe).
            B::Pow => {
                let pos = b.build_float_compare(FP::OGT, f, zero, "powpos").unwrap();
                let p = libm_call_f32(self.module, b, f32t, "powf", &[f, k]);
                b.build_select(pos, p, zero, "powv")
                    .unwrap()
                    .into_float_value()
            }
            // Cycle 60 (B69): the rest of cBinop_perform_op (quotes queueops-cycle60 [B1] 30-58). hvcc's `(int) x` is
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
        }
    }

    /// Cycle 60 (B69): `llvm.fptosi.sat.i32.f32` (defined for every f32: NaN -> 0, out of range saturates).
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

    /// Cycle 60: a one-argument f32 LLVM intrinsic (`llvm.fabs.f32`, `llvm.sqrt.f32`, `llvm.floor.f32`, ...).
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

    /// Cycle 60 (B69): `cUnop_onMessage` (quotes queueops-cycle60 [U1] + [H1]) on a run-time f32, the ops
    /// `control::rt_unop` covers: the transcendental ones as `nobuiltin` calls to the target libm's `sinf cosf tanf
    /// atanf expf logf` (D-OP1: the functions hvcc's C calls), `fabsf sqrtf floorf ceilf` as the exact LLVM
    /// intrinsics (IEEE-exact, the same value as the libm call), `log2` / `log10` = `K * logf(f)` with hvcc's f32
    /// literals, `sqrt` / `log*` give 0 for f <= 0 (the call is evaluated and selected away, no observable effect),
    /// `wrap` = `f - floorf(f)` (libs/pd/wrap.pd [L5]). No fast-math flag (C2).
    fn un(&self, op: crate::control::UnOp, f: FloatValue<'ctx>) -> FloatValue<'ctx> {
        use crate::control::UnOp as U;
        use inkwell::FloatPredicate as FP;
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
                    crate::control::unop_k_log2()
                } else {
                    crate::control::unop_k_log10()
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
        }
    }
}
