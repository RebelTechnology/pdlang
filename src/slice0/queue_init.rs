//! The run-time queue's ctx layout, init, `env~` / `snapshot~` kernels and the host send.

use super::*;

// ===========================================================================
// Cycle 46 (task 46.1, B19 step 9): the run-time control queue
// (control::QueuePlan; docs/STATE-ABI.md 4r, docs/DESIGN-control-runtime.md
// section 14). One contiguous block of 4-byte words in ctx (an entry alloca in the
// render ABI), internal functions `pdlang_q_run` (the per-sample head dispatch) and
// `pdlang_q_t<k>` (one per dispatch target), all taking the block's base pointer,
// so both ABIs share one body. Emitted ONLY for a patch with a queue plan.
// ===========================================================================

/// Word offsets of the queue block (docs/STATE-ABI.md 4r).
#[derive(Clone, Copy, Debug)]
pub(super) struct QLayout {
    pub(super) n: usize,
    pub(super) p: usize,
    pub(super) ts: usize,
    pub(super) sq: usize,
    pub(super) tg: usize,
    pub(super) pay: usize,
    pub(super) ds: usize,
    pub(super) sl: usize,
    pub(super) msk: usize,
    pub(super) cells: usize,
    pub(super) sr: usize,
    pub(super) sr64: usize,
    pub(super) dummy: usize,
    /// Cycle 54: `q_hcnt` (pending host messages), only with host targets (else == words).
    pub(super) hcnt: usize,
    /// Cycle 64 (B70): the first word of the env~ region (== the pre-cycle-64 word count; empty without
    /// env~): per env~ in plan order `n` (i32), then `window` hanning weights, then `2 * window` buffer.
    env: usize,
    /// Cycle 106 (pd mode, `QueuePlan::pd`): the first of the eight pd words, four f64 at `align 4`: the least
    /// pending Pd time `pmin` (+inf = none), the dispatching node's Pd time `cur`, Pd's tick end `A` and `TPT`.
    /// In pd mode the `ts` region holds one f64 per node (two words), the `ds` words a delay's f32 ms and the `msk`
    /// words each constant's f32 ms. Equal to `words` in hvcc mode (no pd words).
    pub(super) pd: usize,
    /// Cycle 121 (B115 part 1, hvcc mode): the head of the free list (hvcc's `HvMessageQueue` pool), the last word;
    /// equal to `words` in pd mode. In hvcc mode word [`QW_HEAD`] is the head of the time-sorted pending list and the
    /// `sq` region holds each node's next index (-1 = none) in whichever list holds it.
    pub(super) fr: usize,
    /// Cycle 122 (B115 part 2a, pd mode): the last node `pdlang_q_ins` linked in while it is still pending (-1 =
    /// none), the word after `fr`; equal to `words` in hvcc mode.
    pub(super) hint: usize,
    words: usize,
}

/// Cycle 122 (B115 part 2a, prototype): the pd-mode queue variant measured (`PDLANG_PDQ`): `scan` (master's),
/// `scanb` (the scan with the in-use test first, bounded by a high-water mark), `list` (a sorted list, hvcc's
/// structure), `hint` (the list with a last-inserted hint; the default).
pub(super) fn pdq_variant() -> &'static str {
    match std::env::var("PDLANG_PDQ").as_deref() {
        Ok("scan") => "scan",
        Ok("scanb") => "scanb",
        Ok("list") => "list",
        _ => "hint",
    }
}

/// Cycle 122: does pd mode use the sorted pending list (variants `list` / `hint`)?
pub(super) fn pdq_list(q: &crate::control::QueuePlan) -> bool {
    q.pd && matches!(pdq_variant(), "list" | "hint")
}

/// Cycle 106: the pd words (see [`QLayout::pd`]).
pub(super) const QP_MIN: usize = 0;
pub(super) const QP_CUR: usize = 2;
pub(super) const QP_A: usize = 4;
pub(super) const QP_TPT: usize = 6;

/// Cycle 64 (B70): the word offsets (n, hanning, buffer) of env~ `k` in the queue block.
fn env_words(q: &crate::control::QueuePlan, lay: &QLayout, k: usize) -> (usize, usize, usize) {
    let mut w = lay.env;
    for e in &q.envs[..k] {
        w += env_size(q, e);
    }
    (w, w + 1, w + 1 + q.envs[k].window as usize)
}

/// Cycle 115 (w1-envthr, D2): the pd-mode env~ state, word offsets from its first word: `x_phase` (i32), `x_sumbuf`
/// (MAXOVERLAP 32 + 1 floats: Pd's `sump[0] = 0` may store one past the 32, into `x_f`), the tick's 64 input samples,
/// then the Hanning window `x_buf` (window + INITVSTAKEN 64 floats, the tail zero), `d_ctl.c:599-650`.
const PDENV_SUM: usize = 1;
const PDENV_IN: usize = PDENV_SUM + 33;
const PDENV_HAN: usize = PDENV_IN + 64;

/// Cycle 115: the words of one env~'s state (hvcc mode: n, window weights, 2 * window buffer; pd mode: above).
fn env_size(q: &crate::control::QueuePlan, e: &crate::control::QEnv) -> usize {
    if q.pd {
        PDENV_HAN + e.window as usize + 64
    } else {
        1 + 3 * e.window as usize
    }
}

pub(super) const QW_MIN: usize = 0;
pub(super) const QW_SEQ: usize = 1;
/// Cycle 121 (hvcc mode): the same word as [`QW_SEQ`] holds the head of the sorted pending list (-1 = empty).
pub(super) const QW_HEAD: usize = 1;

impl QLayout {
    fn of(q: &crate::control::QueuePlan, nmsk: usize) -> QLayout {
        let n = q.capacity as usize;
        let p = q.max_pay as usize;
        let d = q.delays.len();
        let ts = 2;
        // Cycle 106: pd mode holds an f64 Pd time per node (two words).
        let sq = ts + if q.pd { 2 * n } else { n };
        let tg = sq + n;
        let pay = tg + n;
        let ds = pay + n * p;
        let sl = ds + d;
        let msk = sl + crate::control::HV_DELAY_SLOTS * d;
        let cells = msk + nmsk;
        let sr = cells + q.cells.len();
        let sr64 = sr + 1;
        let dummy = sr64 + 2;
        let hcnt = dummy + 1;
        let words = if q.host_nodes > 0 {
            hcnt + 1
        } else {
            dummy + 1
        };
        let env = words;
        let words = env + q.envs.iter().map(|e| env_size(q, e)).sum::<usize>();
        let pd = words;
        let words = if q.pd { pd + 8 } else { words };
        let fr = words;
        // Cycle 122: pd mode's list (free head, hint) or the bounded scan (high-water mark in `fr`).
        let words = match (q.pd, pdq_variant()) {
            (false, _) => fr + 1,
            (true, "list" | "hint") => fr + 2,
            (true, "scanb") => fr + 1,
            (true, _) => words,
        };
        let hint = if q.pd && words == fr + 2 {
            fr + 1
        } else {
            words
        };
        QLayout {
            n,
            p,
            ts,
            sq,
            tg,
            pay,
            ds,
            sl,
            msk,
            cells,
            sr,
            sr64,
            dummy,
            hcnt,
            env,
            pd,
            fr,
            hint,
            words,
        }
    }
}

/// The queue at run time: the block, the head-dispatch function, the print ctx.
#[derive(Clone)]
pub(super) struct QueueRt<'ctx> {
    pub(super) base: PointerValue<'ctx>,
    pub(super) run: FunctionValue<'ctx>,
    pub(super) print_ctx: PointerValue<'ctx>,
    /// Cycle 54: `pdlang_q_send` (only with host targets).
    pub(super) send: Option<FunctionValue<'ctx>>,
    /// Cycle 58: the parameter descriptor (exported by the ctx ABI only, `pdlang_param_info`).
    pub(super) params: Vec<crate::control::HostParam>,
    /// Cycle 59 (B67): the word index of the first state cell (QLayout::cells).
    pub(super) cells_off: usize,
    /// Cycle 59: per queue-driven sig~: (node, word of its f32 value cell).
    pub(super) sig_words: Vec<(usize, usize)>,
    /// Cycle 59: per queue-driven osc~: (node, phase slot, word of its i32 increment cell).
    pub(super) inc_words: Vec<(usize, usize, usize)>,
    /// Cycle 67 (w1-fm3): per queue-driven phasor~: (node, phase slot, word of its i32 increment cell).
    pub(super) phasor_words: Vec<(usize, usize, usize)>,
    /// Cycle 63 (B70): per queue-driven line~: (node, word of its first cell n; then x m t).
    pub(super) line_words: Vec<(usize, usize)>,
    /// Cycle 63 (B70): per queue-driven bp~: (node, word of its first coefficient cell b0; then a1 a2).
    pub(super) bp_words: Vec<(usize, usize)>,
    /// Cycle 68 (w1-fm4, Rule D): per queue-driven lop~ / hip~: (filter slot, word of its gain cell; then b).
    pub(super) lop_words: Vec<(usize, usize)>,
    /// Cycle 69 (w1-fm5): per queue-driven vcf~ q: (filter slot, word of its first cell qv; then invq, amp).
    pub(super) vcf_words: Vec<(usize, usize)>,
    /// Cycle 68 (w1-fm4, Rule E): per osc~ whose phase the queue sets: (phase slot, word of its bits cell; then flag).
    pub(super) phase_words: Vec<(usize, usize)>,
    /// Cycle 64 (B70): per env~ (plan order = hvcc's signal order): (node, its `pdlang_env<k>` kernel).
    pub(super) env_fns: Vec<(usize, FunctionValue<'ctx>)>,
    /// Cycle 67 (w1-fm3, Rule C): per queue-lowered snapshot~ (plan order = hvcc's signal order): (node, its
    /// `pdlang_qsnap<k>` kernel).
    pub(super) snap_fns: Vec<(usize, FunctionValue<'ctx>)>,
    /// Cycle 115 (w1-envthr, D2): per pd-mode queue-lowered threshold~ (plan order), its `pdlang_qthr<k>` kernel.
    pub(super) thr_fns: Vec<FunctionValue<'ctx>>,
    /// Cycle 106 (pd mode): [`QLayout::pd`], the first pd word; `None` in hvcc mode.
    pub(super) pd: Option<usize>,
}

/// Every constant ms a `SetMs` statement uses (their samples are computed by init).
fn queue_ms_consts(q: &crate::control::QueuePlan) -> Vec<f32> {
    use crate::control::{QStmt, QV};
    fn walk(b: &[QStmt], out: &mut Vec<f32>) {
        for s in b {
            match s {
                QStmt::SetMs { ms: QV::K(v), .. } => {
                    if !out.iter().any(|x| x.to_bits() == v.to_bits()) {
                        out.push(*v);
                    }
                }
                QStmt::If(_, a, c) => {
                    walk(a, out);
                    walk(c, out);
                }
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    for t in &q.targets {
        walk(&t.body, &mut out);
    }
    out
}

/// Cycle 63 (B70): the per-sample memo key of a queue-driven bp~'s coefficient `j` (0 = b0, 1 = a1,
/// 2 = a2): far above every node index, so it never meets a node's own memo entry.
pub(super) fn bp_coef_key(node: usize, j: usize) -> usize {
    usize::MAX - (node * 3 + j)
}

/// Cycle 68 (w1-fm4, Rule D): the per-sample cache key of a queue-driven lop~ / hip~'s cell `j` (0 = gain, 1 = b),
/// by its FILTER SLOT (the RPole / HipGain kernels know the slot; hip~'s RPole carries an inner key, not the node).
/// `usize::MAX / 256` is a region no other key uses (hip_inner_key is MAX/2, adc MAX/128, unop MAX/64, ...).
pub(super) fn lop_coef_key(slot: usize, j: usize) -> usize {
    usize::MAX / 256 - (slot * 2 + j)
}

/// Cycle 69 (w1-fm5): the memo key of the `j`-th inner node of a `vcf~` composite (j < 32). `usize::MAX / 512`
/// downward: a region no other key uses (lop_coef_key is MAX/256, adc MAX/128, unop MAX/64, ...).
pub(super) fn vcf_inner_key(node: usize, j: usize) -> usize {
    usize::MAX / 512 - (node * 32 + j)
}

/// Cycle 69 (w1-fm5): the memo / per-sample cache key of a vcf~'s k-rate value `j` (see `Signal::VcfCoef`), by its
/// FILTER SLOT. `usize::MAX / 1024` downward, below `vcf_inner_key`'s region.
pub(super) fn vcf_coef_key(slot: usize, j: usize) -> usize {
    usize::MAX / 1024 - (slot * 4 + j)
}

/// Cycle 69 (w1-fm5): does the run-time queue drive this vcf~'s q (inlet 2)?
pub(super) fn q_vcf_driven(srp: &SendRecvPlan, node: usize) -> bool {
    srp.ctl
        .as_ref()
        .and_then(|c| c.queue.as_ref())
        .map(|q| q.vcf_cells.iter().any(|(n, _)| *n == node))
        .unwrap_or(false)
}

/// Cycle 68 (w1-fm4, Rule D): does the run-time queue drive this lop~ / hip~'s cutoff?
pub(super) fn q_lop_driven(srp: &SendRecvPlan, node: usize) -> bool {
    srp.ctl
        .as_ref()
        .and_then(|c| c.queue.as_ref())
        .map(|q| q.lop_cells.iter().any(|(n, _)| *n == node))
        .unwrap_or(false)
}

/// Cycle 68 (w1-fm4, Rule E): does the run-time queue set this osc~'s phase?
pub(super) fn q_phase_driven(srp: &SendRecvPlan, node: usize) -> bool {
    srp.ctl
        .as_ref()
        .and_then(|c| c.queue.as_ref())
        .map(|q| q.phase_cells.iter().any(|(n, _)| *n == node))
        .unwrap_or(false)
}

/// `base + idx` (i32 words).
pub(super) fn qw<'ctx>(
    b: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    idx: IntValue<'ctx>,
    nm: &str,
) -> PointerValue<'ctx> {
    let i32t = idx.get_type().get_context().i32_type();
    // SAFETY: every index the queue code forms is inside the W-word block.
    unsafe { b.build_in_bounds_gep(i32t, base, &[idx], nm) }.unwrap()
}

pub(super) fn qwc<'ctx>(
    b: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    idx: usize,
    nm: &str,
) -> PointerValue<'ctx> {
    let i32t = base.get_type().get_context().i32_type();
    qw(b, base, i32t.const_int(idx as u64, false), nm)
}

/// Cycle 106 (pd mode): the `align 4` f64 at word `w` of the block.
pub(super) fn qf64<'ctx>(
    b: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    w: IntValue<'ctx>,
    nm: &str,
) -> PointerValue<'ctx> {
    qw(b, base, w, nm)
}

/// Cycle 106 (pd mode): node `k`'s Pd time slot (`ts + 2 k`).
pub(super) fn qnode_s<'ctx>(
    b: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    lay: &QLayout,
    k: IntValue<'ctx>,
    nm: &str,
) -> PointerValue<'ctx> {
    let i32t = k.get_type();
    let k2 = b.build_int_mul(k, i32t.const_int(2, false), nm).unwrap();
    let w = b
        .build_int_add(i32t.const_int(lay.ts as u64, false), k2, nm)
        .unwrap();
    qf64(b, base, w, nm)
}

/// Cycle 106 (pd mode): store node `k`'s Pd time `s` and lower `pmin` to it when smaller (`clock_set`'s insertion
/// keeps `(s, insertion)` order through the seq word; the scan picks the least pair).
pub(super) fn q_pd_set_time<'ctx>(
    b: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    lay: &QLayout,
    k: IntValue<'ctx>,
    s: FloatValue<'ctx>,
) {
    store_f64(b, qnode_s(b, base, lay, k, "qps.p"), s);
    let minp = qwc(b, base, lay.pd + QP_MIN, "qpmin.p");
    let m = load_f64(b, minp, "qpmin");
    let lt = b
        .build_float_compare(inkwell::FloatPredicate::OLT, s, m, "qpmin.lt")
        .unwrap();
    let nm = b
        .build_select(lt, s, m, "qpmin.n")
        .unwrap()
        .into_float_value();
    store_f64(b, minp, nm);
}

/// Cycle 106 (pd mode): Pd's time between ticks and during the signal computation of a tick, the last tick end `A`
/// (`sched_tick` sets `pd_systime = next_sys_time` before `dsp_tick`, `m_sched.c:389`).
pub(super) fn q_pd_now<'ctx>(
    b: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    lay: &QLayout,
) -> FloatValue<'ctx> {
    load_f64(b, qwc(b, base, lay.pd + QP_A, "qpa.p"), "qpa")
}

/// Init half: allocate the block and set every word (STATE-ABI 4r).
pub(super) fn build_queue_init<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    st: &StateAlloc<'ctx>,
    sr: FloatValue<'ctx>,
    q: &crate::control::QueuePlan,
    print_ctx: PointerValue<'ctx>,
    pd_cells: &[u32],
) -> QueueRt<'ctx> {
    let llctx = sr.get_type().get_context();
    let i32t = llctx.i32_type();
    let i64t = llctx.i64_type();
    let f32t = llctx.f32_type();
    let msk = queue_ms_consts(q);
    let lay = QLayout::of(q, msk.len());
    let base = st.alloc_array(builder, i32t, "q_state", lay.words);
    let st_i = |w: usize, v: IntValue<'ctx>, nm: &str| {
        builder.build_store(qwc(builder, base, w, nm), v).unwrap();
    };
    st_i(QW_MIN, i32t.const_zero(), "q.min");
    let m1 = i32t.const_int(u32::MAX as u64, false);
    let plist = pdq_list(q);
    if q.pd && !plist {
        st_i(QW_SEQ, i32t.const_int(1, false), "q.seq");
        if lay.fr < lay.words {
            // Cycle 122 (variant scanb): the high-water mark: node 0 (the loadbang) is in use.
            st_i(lay.fr, i32t.const_int(1, false), "q.hwm");
        }
    } else {
        // Cycle 121 (hvcc mode, HvMessageQueue): the pending list holds the loadbang node 0; nodes 1 .. n are the
        // free list in index order.
        st_i(QW_HEAD, i32t.const_zero(), "q.head");
        st_i(
            lay.fr,
            if lay.n > 1 {
                i32t.const_int(1, false)
            } else {
                m1
            },
            "q.free",
        );
        if plist {
            st_i(lay.hint, m1, "q.hint");
        }
    }
    for k in 0..lay.n {
        // Cycle 106: pd mode's f64 Pd time is two words (0.0 = all bits zero).
        if q.pd {
            st_i(lay.ts + 2 * k, i32t.const_zero(), "q.ts");
            st_i(lay.ts + 2 * k + 1, i32t.const_zero(), "q.ts");
        } else {
            st_i(lay.ts + k, i32t.const_zero(), "q.ts");
        }
        if q.pd && !plist {
            st_i(lay.sq + k, i32t.const_zero(), "q.sq");
        } else if plist {
            // Cycle 122: the free list's links 1 .. n - 2 are set by a loop below (straight-line, they cost
            // ACID_Groovebox 576 B of thumbv7em `.text` in pdlang_init).
            if k == 0 || k + 1 == lay.n {
                st_i(lay.sq + k, m1, "q.nx");
            }
        } else {
            // next: none for the loadbang node and the last node, else k + 1 (the free list)
            let nx = if k == 0 || k + 1 == lay.n {
                m1
            } else {
                i32t.const_int(k as u64 + 1, false)
            };
            st_i(lay.sq + k, nx, "q.nx");
        }
        st_i(
            lay.tg + k,
            if k == 0 { i32t.const_zero() } else { m1 },
            "q.tg",
        );
    }
    if plist && lay.n > 2 {
        // nx[k] = k + 1 for k in 1 .. n - 1 (exclusive)
        let f = builder.get_insert_block().unwrap().get_parent().unwrap();
        let pre = builder.get_insert_block().unwrap();
        let bl = llctx.append_basic_block(f, "q.frl");
        let bd = llctx.append_basic_block(f, "q.frd");
        builder.build_unconditional_branch(bl).unwrap();
        builder.position_at_end(bl);
        let kph = builder.build_phi(i32t, "q.frk").unwrap();
        let kv = kph.as_basic_value().into_int_value();
        let k1 = builder
            .build_int_add(kv, i32t.const_int(1, false), "q.frk1")
            .unwrap();
        let wi = builder
            .build_int_add(i32t.const_int(lay.sq as u64, false), kv, "q.frw")
            .unwrap();
        builder
            .build_store(qw(builder, base, wi, "q.frp"), k1)
            .unwrap();
        let more = builder
            .build_int_compare(
                IntPredicate::ULT,
                k1,
                i32t.const_int(lay.n as u64 - 1, false),
                "q.frm",
            )
            .unwrap();
        builder.build_conditional_branch(more, bl, bd).unwrap();
        kph.add_incoming(&[(&i32t.const_int(1, false), pre), (&k1, bl)]);
        builder.position_at_end(bd);
    }
    for w in 0..lay.n * lay.p {
        st_i(lay.pay + w, i32t.const_zero(), "q.pay");
    }
    for (d, dl) in q.delays.iter().enumerate() {
        // Cycle 106: pd mode keeps the delay's ms (f32 bits; Pd's time is computed per message, rule X).
        let v = if q.pd {
            i32t.const_int(crate::control::pd_ms(dl.init_ms).to_bits() as u64, false)
        } else {
            ms2samples_ir(builder, sr, dl.init_ms, &format!("q_d{}", d))
        };
        st_i(lay.ds + d, v, "q.ds");
        for s in 0..crate::control::HV_DELAY_SLOTS {
            st_i(lay.sl + crate::control::HV_DELAY_SLOTS * d + s, m1, "q.sl");
        }
    }
    for (i, ms) in msk.iter().enumerate() {
        let v = if q.pd {
            i32t.const_int(crate::control::pd_ms(*ms).to_bits() as u64, false)
        } else {
            ms2samples_ir(builder, sr, *ms, &format!("q_k{}", i))
        };
        st_i(lay.msk + i, v, "q.msk");
    }
    for (c, v) in q.cells.iter().enumerate() {
        // Cycle 63 (B54): a `__random` state cell holds a u32, written by its bits.
        if q.rand_cells.contains(&(c as u32)) {
            st_i(
                lay.cells + c,
                i32t.const_int(v.to_bits() as u64, false),
                "q.rcell",
            );
            continue;
        }
        builder
            .build_store(
                qwc(builder, base, lay.cells + c, "q.cell"),
                f32t.const_float(*v as f64),
            )
            .unwrap();
    }
    let srf = builder.build_float_trunc(sr, f32t, "q.srf").unwrap();
    builder
        .build_store(qwc(builder, base, lay.sr, "q.sr"), srf)
        .unwrap();
    let bits = builder
        .build_bit_cast(sr, i64t, "q.sr64")
        .unwrap()
        .into_int_value();
    let lo = builder.build_int_truncate(bits, i32t, "q.srlo").unwrap();
    let hi = builder
        .build_int_truncate(
            builder
                .build_right_shift(bits, i64t.const_int(32, false), false, "q.srsh")
                .unwrap(),
            i32t,
            "q.srhi",
        )
        .unwrap();
    st_i(lay.sr64, lo, "q.srlo");
    st_i(lay.sr64 + 1, hi, "q.srhi");
    st_i(lay.dummy, i32t.const_zero(), "q.dummy");
    if q.host_nodes > 0 {
        st_i(lay.hcnt, i32t.const_zero(), "q.hcnt");
    }
    if q.pd {
        // Cycle 106 (rule T): pmin 0 (the loadbang node at s = 0), cur 0, A 0, TPT = (double)((float)64 /
        // (float)sr) * 14112000 (m_sched.c:21-24), the same arithmetic as the static schedule's (rt.rs).
        let f64t = llctx.f64_type();
        for (w, nm) in [(QP_MIN, "q.pmin"), (QP_CUR, "q.pcur"), (QP_A, "q.pa")] {
            store_f64(
                builder,
                qwc(builder, base, lay.pd + w, nm),
                f64t.const_float(0.0),
            );
        }
        let q64 = builder
            .build_float_div(f32t.const_float(64.0), srf, "q.ptick")
            .unwrap();
        let qd = builder.build_float_ext(q64, f64t, "q.ptickd").unwrap();
        let tv = builder
            .build_float_mul(
                qd,
                f64t.const_float(crate::control::PD_UNITS_PER_MS * 1000.0),
                "q.ptpt",
            )
            .unwrap();
        store_f64(builder, qwc(builder, base, lay.pd + QP_TPT, "q.ptptp"), tv);
    }
    // The functions (built with the builder moved, then put back).
    let saved = builder.get_insert_block().expect("init block");
    if !q.pd {
        build_hv_list_fns(module, builder, &lay);
    } else if plist {
        build_pd_list_fns(module, builder, &lay, pdq_variant() == "hint");
    }
    let run = build_queue_fns(module, builder, q, &lay, &msk, pd_cells);
    let send = if q.host_nodes > 0 {
        Some(build_queue_send(module, builder, q, &lay))
    } else {
        None
    };
    // Cycle 64 (B70): per env~ its init (n = 0, the hanning weights) and its per-sample kernel.
    let mut env_fns = Vec::new();
    let mut env_inits = Vec::new();
    for k in 0..q.envs.len() {
        env_inits.push(build_env_init(module, builder, q, &lay, k));
        env_fns.push(build_env_kernel(module, builder, q, &lay, k));
    }
    let snap_fns: Vec<(usize, FunctionValue<'ctx>)> = (0..q.snaps.len())
        .map(|k| {
            (
                q.snaps[k].node,
                build_snap_kernel(module, builder, q, &lay, k),
            )
        })
        .collect();
    let thr_fns: Vec<FunctionValue<'ctx>> = (0..q.thrs.len())
        .map(|k| build_pd_thr_kernel(module, builder, q, &lay, k))
        .collect();
    builder.position_at_end(saved);
    for f in &env_inits {
        builder.build_call(*f, &[base.into()], "").unwrap();
    }
    QueueRt {
        base,
        run,
        print_ctx,
        send,
        params: q.params.clone(),
        cells_off: lay.cells,
        sig_words: Vec::new(),
        inc_words: Vec::new(),
        phasor_words: Vec::new(),
        line_words: Vec::new(),
        bp_words: Vec::new(),
        lop_words: Vec::new(),
        vcf_words: Vec::new(),
        phase_words: Vec::new(),
        env_fns: q
            .envs
            .iter()
            .zip(env_fns)
            .map(|(e, f)| (e.node, f))
            .collect(),
        snap_fns,
        thr_fns,
        pd: q.pd.then_some(lay.pd),
    }
}

/// Cycle 121 (B115 part 1, hvcc mode): hvcc's `HvMessageQueue` list operations on the queue block, as two internal
/// functions (the builder is left wherever it was; the caller restores it):
/// - `i32 pdlang_q_ins(ptr base, i32 ts)`: take the free list's head `k` (one exists: the capacity bounds every
///   caller), set `ts[k]`, link it into the pending list after every node with `ts <= ts`
///   (`mq_addMessageByTimestamp`: FIFO on equal times), lower `q_min` to `ts`, return `k`. The caller sets the
///   target and the payload.
/// - `void pdlang_q_unlink(ptr base, i32 k)`: unlink `k` from the pending list (`mq_removeMessage`, a walk from the
///   head; nothing when absent) and push it on the free list.
fn build_hv_list_fns<'ctx>(module: &Module<'ctx>, builder: &Builder<'ctx>, lay: &QLayout) {
    let llctx = module.get_context();
    // Both stay out of line: inlined at every delay slot of every `Clear` / `Sched` they cost FascinationMachineIII
    // 9.4 KB of thumbv7em `.text` (29914 -> 39322; harness/evidence/hvqueue-cycle121/RESULTS.md).
    let noinline = || {
        llctx.create_enum_attribute(
            inkwell::attributes::Attribute::get_named_enum_kind_id("noinline"),
            0,
        )
    };
    let i32t = llctx.i32_type();
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let m1 = i32t.const_int(u32::MAX as u64, false);
    let zero = i32t.const_zero();
    let word =
        |b: &Builder<'ctx>, base: PointerValue<'ctx>, w: usize, k: IntValue<'ctx>, nm: &str| {
            qw(
                b,
                base,
                b.build_int_add(i32t.const_int(w as u64, false), k, nm)
                    .unwrap(),
                nm,
            )
        };
    // the pointer to `prev`'s next word, or to the head word when prev < 0
    let link_ptr = |b: &Builder<'ctx>, base: PointerValue<'ctx>, prev: IntValue<'ctx>| {
        let first = b
            .build_int_compare(IntPredicate::SLT, prev, zero, "first")
            .unwrap();
        let pi = b
            .build_int_add(i32t.const_int(lay.sq as u64, false), prev, "nxpi")
            .unwrap();
        let idx = b
            .build_select(first, i32t.const_int(QW_HEAD as u64, false), pi, "lnki")
            .unwrap()
            .into_int_value();
        qw(b, base, idx, "lnkp")
    };
    // --- pdlang_q_ins
    let f = module.add_function(
        "pdlang_q_ins",
        i32t.fn_type(&[ptrt.into(), i32t.into()], false),
        Some(Linkage::Internal),
    );
    f.add_attribute(inkwell::attributes::AttributeLoc::Function, noinline());
    let base = f.get_nth_param(0).unwrap().into_pointer_value();
    let ts = f.get_nth_param(1).unwrap().into_int_value();
    let entry = llctx.append_basic_block(f, "entry");
    let bwalk = llctx.append_basic_block(f, "walk");
    let bcheck = llctx.append_basic_block(f, "check");
    let bstep = llctx.append_basic_block(f, "step");
    let blink = llctx.append_basic_block(f, "link");
    builder.position_at_end(entry);
    let frp = qwc(builder, base, lay.fr, "frp");
    let k = builder.build_load(i32t, frp, "k").unwrap().into_int_value();
    let nxk = word(builder, base, lay.sq, k, "nxk");
    let fnext = builder.build_load(i32t, nxk, "fnext").unwrap();
    builder.build_store(frp, fnext).unwrap();
    builder
        .build_store(word(builder, base, lay.ts, k, "tsk"), ts)
        .unwrap();
    let head = builder
        .build_load(i32t, qwc(builder, base, QW_HEAD, "headp"), "head")
        .unwrap()
        .into_int_value();
    builder.build_unconditional_branch(bwalk).unwrap();
    builder.position_at_end(bwalk);
    let prev = builder.build_phi(i32t, "prev").unwrap();
    let cur = builder.build_phi(i32t, "cur").unwrap();
    let prevv = prev.as_basic_value().into_int_value();
    let curv = cur.as_basic_value().into_int_value();
    let end = builder
        .build_int_compare(IntPredicate::SLT, curv, zero, "end")
        .unwrap();
    builder
        .build_conditional_branch(end, blink, bcheck)
        .unwrap();
    builder.position_at_end(bcheck);
    let tc = builder
        .build_load(i32t, word(builder, base, lay.ts, curv, "tsc"), "tc")
        .unwrap()
        .into_int_value();
    let le = builder
        .build_int_compare(IntPredicate::ULE, tc, ts, "le")
        .unwrap();
    builder.build_conditional_branch(le, bstep, blink).unwrap();
    builder.position_at_end(bstep);
    let nc = builder
        .build_load(i32t, word(builder, base, lay.sq, curv, "nxc"), "nc")
        .unwrap()
        .into_int_value();
    builder.build_unconditional_branch(bwalk).unwrap();
    prev.add_incoming(&[(&m1, entry), (&curv, bstep)]);
    cur.add_incoming(&[(&head, entry), (&nc, bstep)]);
    builder.position_at_end(blink);
    builder.build_store(nxk, curv).unwrap();
    builder
        .build_store(link_ptr(builder, base, prevv), k)
        .unwrap();
    let minp = qwc(builder, base, QW_MIN, "minp");
    let qmin = builder
        .build_load(i32t, minp, "qmin")
        .unwrap()
        .into_int_value();
    let lt = builder
        .build_int_compare(IntPredicate::ULT, ts, qmin, "lt.min")
        .unwrap();
    let nmin = builder.build_select(lt, ts, qmin, "nmin").unwrap();
    builder.build_store(minp, nmin).unwrap();
    builder.build_return(Some(&k)).unwrap();
    // --- pdlang_q_unlink
    let f = module.add_function(
        "pdlang_q_unlink",
        llctx
            .void_type()
            .fn_type(&[ptrt.into(), i32t.into()], false),
        Some(Linkage::Internal),
    );
    f.add_attribute(inkwell::attributes::AttributeLoc::Function, noinline());
    let base = f.get_nth_param(0).unwrap().into_pointer_value();
    let k = f.get_nth_param(1).unwrap().into_int_value();
    let entry = llctx.append_basic_block(f, "entry");
    let bwalk = llctx.append_basic_block(f, "walk");
    let bcheck = llctx.append_basic_block(f, "check");
    let bstep = llctx.append_basic_block(f, "step");
    let bfound = llctx.append_basic_block(f, "found");
    let babsent = llctx.append_basic_block(f, "absent");
    builder.position_at_end(entry);
    let head = builder
        .build_load(i32t, qwc(builder, base, QW_HEAD, "headp"), "head")
        .unwrap()
        .into_int_value();
    builder.build_unconditional_branch(bwalk).unwrap();
    builder.position_at_end(bwalk);
    let prev = builder.build_phi(i32t, "prev").unwrap();
    let cur = builder.build_phi(i32t, "cur").unwrap();
    let prevv = prev.as_basic_value().into_int_value();
    let curv = cur.as_basic_value().into_int_value();
    let end = builder
        .build_int_compare(IntPredicate::SLT, curv, zero, "end")
        .unwrap();
    builder
        .build_conditional_branch(end, babsent, bcheck)
        .unwrap();
    builder.position_at_end(bcheck);
    let hit = builder
        .build_int_compare(IntPredicate::EQ, curv, k, "hit")
        .unwrap();
    builder
        .build_conditional_branch(hit, bfound, bstep)
        .unwrap();
    builder.position_at_end(bstep);
    let nc = builder
        .build_load(i32t, word(builder, base, lay.sq, curv, "nxc"), "nc")
        .unwrap()
        .into_int_value();
    builder.build_unconditional_branch(bwalk).unwrap();
    prev.add_incoming(&[(&m1, entry), (&curv, bstep)]);
    cur.add_incoming(&[(&head, entry), (&nc, bstep)]);
    builder.position_at_end(babsent);
    builder.build_return(None).unwrap();
    builder.position_at_end(bfound);
    let nxk = word(builder, base, lay.sq, k, "nxk");
    let nk = builder.build_load(i32t, nxk, "nk").unwrap();
    builder
        .build_store(link_ptr(builder, base, prevv), nk)
        .unwrap();
    let frp = qwc(builder, base, lay.fr, "frp");
    let fr = builder.build_load(i32t, frp, "fr").unwrap();
    builder.build_store(nxk, fr).unwrap();
    builder.build_store(frp, k).unwrap();
    builder.build_return(None).unwrap();
}

/// Cycle 122 (B115 part 2a, libpd / pdlang mode): the pd path's queue as a sorted list on the same pool as hvcc
/// mode's ([`build_hv_list_fns`]), Pd's `clock_set` list (`m_sched.c`): nodes ordered by `(s, insertion)`. Two
/// internal noinline functions:
/// - `i32 pdlang_q_ins(ptr base, double s)`: take the free list's head `k`, set its Pd time `s`, link it in after
///   every pending node with `s' <= s` (FIFO on equal times, so the list is master's `(s, seq)` order without a seq
///   word), lower `pmin` to `s`, return `k`. With `hint`, the walk starts at the last node linked in when that node
///   is still pending and its `s' <= s` (every node before it then has `s'' <= s` too): K equal-time inserts cost
///   O(K), not O(K^2).
/// - `void pdlang_q_unlink(ptr base, i32 k)`: unlink `k` (a walk from the head; nothing when absent), push it on
///   the free list and drop the hint when it is `k`.
fn build_pd_list_fns<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    lay: &QLayout,
    hint: bool,
) {
    use inkwell::FloatPredicate as FP;
    let llctx = module.get_context();
    let noinline = || {
        llctx.create_enum_attribute(
            inkwell::attributes::Attribute::get_named_enum_kind_id("noinline"),
            0,
        )
    };
    let i32t = llctx.i32_type();
    let f64t = llctx.f64_type();
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let m1 = i32t.const_int(u32::MAX as u64, false);
    let zero = i32t.const_zero();
    let word =
        |b: &Builder<'ctx>, base: PointerValue<'ctx>, w: usize, k: IntValue<'ctx>, nm: &str| {
            qw(
                b,
                base,
                b.build_int_add(i32t.const_int(w as u64, false), k, nm)
                    .unwrap(),
                nm,
            )
        };
    let link_ptr = |b: &Builder<'ctx>, base: PointerValue<'ctx>, prev: IntValue<'ctx>| {
        let first = b
            .build_int_compare(IntPredicate::SLT, prev, zero, "first")
            .unwrap();
        let pi = b
            .build_int_add(i32t.const_int(lay.sq as u64, false), prev, "nxpi")
            .unwrap();
        let idx = b
            .build_select(first, i32t.const_int(QW_HEAD as u64, false), pi, "lnki")
            .unwrap()
            .into_int_value();
        qw(b, base, idx, "lnkp")
    };
    // --- pdlang_q_ins
    let f = module.add_function(
        "pdlang_q_ins",
        i32t.fn_type(&[ptrt.into(), f64t.into()], false),
        Some(Linkage::Internal),
    );
    f.add_attribute(inkwell::attributes::AttributeLoc::Function, noinline());
    let base = f.get_nth_param(0).unwrap().into_pointer_value();
    let s = f.get_nth_param(1).unwrap().into_float_value();
    let entry = llctx.append_basic_block(f, "entry");
    let bwalk = llctx.append_basic_block(f, "walk");
    let bcheck = llctx.append_basic_block(f, "check");
    let bstep = llctx.append_basic_block(f, "step");
    let blink = llctx.append_basic_block(f, "link");
    builder.position_at_end(entry);
    let frp = qwc(builder, base, lay.fr, "frp");
    let k = builder.build_load(i32t, frp, "k").unwrap().into_int_value();
    let nxk = word(builder, base, lay.sq, k, "nxk");
    let fnext = builder.build_load(i32t, nxk, "fnext").unwrap();
    builder.build_store(frp, fnext).unwrap();
    store_f64(builder, qnode_s(builder, base, lay, k, "sk"), s);
    let head = builder
        .build_load(i32t, qwc(builder, base, QW_HEAD, "headp"), "head")
        .unwrap()
        .into_int_value();
    let (prev0, cur0) = if hint {
        let hv = builder
            .build_load(i32t, qwc(builder, base, lay.hint, "hintp"), "hint")
            .unwrap()
            .into_int_value();
        let has = builder
            .build_int_compare(IntPredicate::SGE, hv, zero, "has")
            .unwrap();
        let hs = builder
            .build_select(has, hv, zero, "hs")
            .unwrap()
            .into_int_value();
        let sh = load_f64(builder, qnode_s(builder, base, lay, hs, "shp"), "sh");
        let le = builder.build_float_compare(FP::OLE, sh, s, "hle").unwrap();
        let ok = builder.build_and(has, le, "hok").unwrap();
        let nh = builder
            .build_load(i32t, word(builder, base, lay.sq, hs, "nxh"), "nh")
            .unwrap()
            .into_int_value();
        (
            builder
                .build_select(ok, hv, m1, "prev0")
                .unwrap()
                .into_int_value(),
            builder
                .build_select(ok, nh, head, "cur0")
                .unwrap()
                .into_int_value(),
        )
    } else {
        (m1, head)
    };
    builder.build_unconditional_branch(bwalk).unwrap();
    builder.position_at_end(bwalk);
    let prev = builder.build_phi(i32t, "prev").unwrap();
    let cur = builder.build_phi(i32t, "cur").unwrap();
    let prevv = prev.as_basic_value().into_int_value();
    let curv = cur.as_basic_value().into_int_value();
    let end = builder
        .build_int_compare(IntPredicate::SLT, curv, zero, "end")
        .unwrap();
    builder
        .build_conditional_branch(end, blink, bcheck)
        .unwrap();
    builder.position_at_end(bcheck);
    let sc = load_f64(builder, qnode_s(builder, base, lay, curv, "scp"), "sc");
    let le = builder.build_float_compare(FP::OLE, sc, s, "le").unwrap();
    builder.build_conditional_branch(le, bstep, blink).unwrap();
    builder.position_at_end(bstep);
    let nc = builder
        .build_load(i32t, word(builder, base, lay.sq, curv, "nxc"), "nc")
        .unwrap()
        .into_int_value();
    builder.build_unconditional_branch(bwalk).unwrap();
    prev.add_incoming(&[(&prev0, entry), (&curv, bstep)]);
    cur.add_incoming(&[(&cur0, entry), (&nc, bstep)]);
    builder.position_at_end(blink);
    builder.build_store(nxk, curv).unwrap();
    builder
        .build_store(link_ptr(builder, base, prevv), k)
        .unwrap();
    let minp = qwc(builder, base, lay.pd + QP_MIN, "pminp");
    let m = load_f64(builder, minp, "pmin");
    let lt = builder
        .build_float_compare(FP::OLT, s, m, "lt.min")
        .unwrap();
    let nm = builder
        .build_select(lt, s, m, "nmin")
        .unwrap()
        .into_float_value();
    store_f64(builder, minp, nm);
    if hint {
        builder
            .build_store(qwc(builder, base, lay.hint, "hintp2"), k)
            .unwrap();
    }
    builder.build_return(Some(&k)).unwrap();
    // --- pdlang_q_unlink
    let f = module.add_function(
        "pdlang_q_unlink",
        llctx
            .void_type()
            .fn_type(&[ptrt.into(), i32t.into()], false),
        Some(Linkage::Internal),
    );
    f.add_attribute(inkwell::attributes::AttributeLoc::Function, noinline());
    let base = f.get_nth_param(0).unwrap().into_pointer_value();
    let k = f.get_nth_param(1).unwrap().into_int_value();
    let entry = llctx.append_basic_block(f, "entry");
    let bwalk = llctx.append_basic_block(f, "walk");
    let bcheck = llctx.append_basic_block(f, "check");
    let bstep = llctx.append_basic_block(f, "step");
    let bfound = llctx.append_basic_block(f, "found");
    let babsent = llctx.append_basic_block(f, "absent");
    builder.position_at_end(entry);
    let head = builder
        .build_load(i32t, qwc(builder, base, QW_HEAD, "headp"), "head")
        .unwrap()
        .into_int_value();
    builder.build_unconditional_branch(bwalk).unwrap();
    builder.position_at_end(bwalk);
    let prev = builder.build_phi(i32t, "prev").unwrap();
    let cur = builder.build_phi(i32t, "cur").unwrap();
    let prevv = prev.as_basic_value().into_int_value();
    let curv = cur.as_basic_value().into_int_value();
    let end = builder
        .build_int_compare(IntPredicate::SLT, curv, zero, "end")
        .unwrap();
    builder
        .build_conditional_branch(end, babsent, bcheck)
        .unwrap();
    builder.position_at_end(bcheck);
    let hit = builder
        .build_int_compare(IntPredicate::EQ, curv, k, "hit")
        .unwrap();
    builder
        .build_conditional_branch(hit, bfound, bstep)
        .unwrap();
    builder.position_at_end(bstep);
    let nc = builder
        .build_load(i32t, word(builder, base, lay.sq, curv, "nxc"), "nc")
        .unwrap()
        .into_int_value();
    builder.build_unconditional_branch(bwalk).unwrap();
    prev.add_incoming(&[(&m1, entry), (&curv, bstep)]);
    cur.add_incoming(&[(&head, entry), (&nc, bstep)]);
    builder.position_at_end(babsent);
    builder.build_return(None).unwrap();
    builder.position_at_end(bfound);
    let nxk = word(builder, base, lay.sq, k, "nxk");
    let nk = builder.build_load(i32t, nxk, "nk").unwrap();
    builder
        .build_store(link_ptr(builder, base, prevv), nk)
        .unwrap();
    let frp = qwc(builder, base, lay.fr, "frp");
    let fr = builder.build_load(i32t, frp, "fr").unwrap();
    builder.build_store(nxk, fr).unwrap();
    builder.build_store(frp, k).unwrap();
    if hint {
        let hp = qwc(builder, base, lay.hint, "hintp");
        let hv = builder
            .build_load(i32t, hp, "hint")
            .unwrap()
            .into_int_value();
        let same = builder
            .build_int_compare(IntPredicate::EQ, hv, k, "hsame")
            .unwrap();
        let nh = builder.build_select(same, m1, hv, "nhint").unwrap();
        builder.build_store(hp, nh).unwrap();
    }
    builder.build_return(None).unwrap();
}

/// Cycle 122 (pd mode, [`build_pd_list_fns`]): `pdlang_q_ins(base, s)`: the new pending node's index.
pub(super) fn pd_q_ins<'ctx>(
    module: &Module<'ctx>,
    b: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    s: FloatValue<'ctx>,
) -> IntValue<'ctx> {
    let f = module.get_function("pdlang_q_ins").expect("pdlang_q_ins");
    b.build_call(f, &[base.into(), s.into()], "qk")
        .unwrap()
        .try_as_basic_value()
        .basic()
        .unwrap()
        .into_int_value()
}

/// Cycle 121 (hvcc mode): `pdlang_q_ins(base, ts)` (see [`build_hv_list_fns`]): the new pending node's index.
pub(super) fn hv_q_ins<'ctx>(
    module: &Module<'ctx>,
    b: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    ts: IntValue<'ctx>,
) -> IntValue<'ctx> {
    let f = module.get_function("pdlang_q_ins").expect("pdlang_q_ins");
    b.build_call(f, &[base.into(), ts.into()], "qk")
        .unwrap()
        .try_as_basic_value()
        .basic()
        .unwrap()
        .into_int_value()
}

/// Cycle 121 (hvcc mode): queue a message for `target` at `ts` with the payload words `pay` (`pdlang_q_ins`, then
/// the node's target and payload); returns the node.
pub(super) fn hv_q_push<'ctx>(
    module: &Module<'ctx>,
    b: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    lay: &QLayout,
    ts: IntValue<'ctx>,
    target: u32,
    pay: &[inkwell::values::BasicValueEnum<'ctx>],
) -> IntValue<'ctx> {
    let i32t = ts.get_type();
    let k = hv_q_ins(module, b, base, ts);
    let tgi = b
        .build_int_add(i32t.const_int(lay.tg as u64, false), k, "tgi")
        .unwrap();
    b.build_store(
        qw(b, base, tgi, "tgp"),
        i32t.const_int(target as u64, false),
    )
    .unwrap();
    let pbase = b
        .build_int_add(
            i32t.const_int(lay.pay as u64, false),
            b.build_int_mul(k, i32t.const_int(lay.p as u64, false), "pm")
                .unwrap(),
            "pb",
        )
        .unwrap();
    for (j, v) in pay.iter().enumerate() {
        let pi = b
            .build_int_add(pbase, i32t.const_int(j as u64, false), "pj")
            .unwrap();
        b.build_store(qw(b, base, pi, "payk"), *v).unwrap();
    }
    k
}

/// Cycle 121 (hvcc mode): `pdlang_q_unlink(base, k)` (see [`build_hv_list_fns`]).
pub(super) fn hv_q_unlink<'ctx>(
    module: &Module<'ctx>,
    b: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    k: IntValue<'ctx>,
) {
    let f = module
        .get_function("pdlang_q_unlink")
        .expect("pdlang_q_unlink");
    b.build_call(f, &[base.into(), k.into()], "").unwrap();
}

/// Cycle 64 (B70): `pdlang_env_init<k>(base)`: sEnv_init HV_SIMD_NONE (quotes fire2-cycle64 [E5]): n = 0;
/// w_i = 0.5f * (1.0f - cosf((float)(2.0 * M_PI * i) / (float)(window - 1))) summed in float in index order,
/// then w_i /= sum. `cosf` is the target libm's (nobuiltin, D-OP1), so each target matches its own oracle.
fn build_env_init<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    q: &crate::control::QueuePlan,
    lay: &QLayout,
    k: usize,
) -> FunctionValue<'ctx> {
    if q.pd {
        return build_pd_env_init(module, builder, q, lay, k);
    }
    let llctx = module.get_context();
    let i32t = llctx.i32_type();
    let f32t = llctx.f32_type();
    let f64t = llctx.f64_type();
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let e = &q.envs[k];
    let (nw, hw, _) = env_words(q, lay, k);
    let f = module.add_function(
        &format!("pdlang_env_init{}", k),
        llctx.void_type().fn_type(&[ptrt.into()], false),
        Some(Linkage::Internal),
    );
    let base = f.get_nth_param(0).unwrap().into_pointer_value();
    let entry = llctx.append_basic_block(f, "entry");
    let l1 = llctx.append_basic_block(f, "w.loop");
    let l1b = llctx.append_basic_block(f, "w.body");
    let l2 = llctx.append_basic_block(f, "n.loop");
    let l2b = llctx.append_basic_block(f, "n.body");
    let done = llctx.append_basic_block(f, "done");
    builder.position_at_end(entry);
    builder
        .build_store(qwc(builder, base, nw, "env.np"), i32t.const_zero())
        .unwrap();
    let ip = builder.build_alloca(i32t, "i").unwrap();
    let sp = builder.build_alloca(f32t, "sum").unwrap();
    builder.build_store(ip, i32t.const_zero()).unwrap();
    builder.build_store(sp, f32t.const_float(0.0)).unwrap();
    let wn = i32t.const_int(e.window as u64, false);
    // Window 1: the Hann divisor (0) lives in a slot read by a volatile load (see `arg` below).
    let den_slot = (e.window <= 1).then(|| {
        let dp = builder.build_alloca(f32t, "env.den").unwrap();
        builder.build_store(dp, f32t.const_float(0.0)).unwrap();
        dp
    });
    builder.build_unconditional_branch(l1).unwrap();
    builder.position_at_end(l1);
    let i = builder
        .build_load(i32t, ip, "i.v")
        .unwrap()
        .into_int_value();
    let lt = builder
        .build_int_compare(IntPredicate::ULT, i, wn, "lt")
        .unwrap();
    builder.build_conditional_branch(lt, l1b, l2).unwrap();
    builder.position_at_end(l1b);
    let id = builder.build_signed_int_to_float(i, f64t, "id").unwrap();
    let two_pi = 2.0 * std::f64::consts::PI;
    let a64 = builder
        .build_float_mul(f64t.const_float(two_pi), id, "a64")
        .unwrap();
    let a32 = builder.build_float_trunc(a64, f32t, "a32").unwrap();
    let den = f32t.const_float(((e.window as i64 - 1) as f32) as f64);
    // Cycle 114 (w1-midend, B114): window 1 (env~ 0 / env~ -5 after the clamp) divides 0 by 0. hvcc does that 0/0 at
    // run time, so the weight is the target's default NaN (x86-64 and wasm32 under wasmtime: sign set, `-nan`).
    // LLVM may fold a constant 0/0 to a NaN of either sign, and the mid-end does (`+nan`); a volatile load of the
    // divisor keeps the division at run time on every target and at every level.
    let den = if let Some(dp) = den_slot {
        let dv = builder
            .build_load(f32t, dp, "env.den.v")
            .unwrap()
            .into_float_value();
        dv.as_instruction()
            .expect("load")
            .set_volatile(true)
            .unwrap();
        dv
    } else {
        den
    };
    let arg = builder.build_float_div(a32, den, "arg").unwrap();
    let c = libm_call_f32(module, builder, f32t, "cosf", &[arg]);
    let omc = builder
        .build_float_sub(f32t.const_float(1.0), c, "omc")
        .unwrap();
    let w = builder
        .build_float_mul(f32t.const_float(0.5), omc, "w")
        .unwrap();
    let hidx = builder
        .build_int_add(i32t.const_int(hw as u64, false), i, "hidx")
        .unwrap();
    builder
        .build_store(qw(builder, base, hidx, "hp"), w)
        .unwrap();
    let s = builder
        .build_load(f32t, sp, "s")
        .unwrap()
        .into_float_value();
    let s1 = builder.build_float_add(s, w, "s1").unwrap();
    builder.build_store(sp, s1).unwrap();
    let i1 = builder
        .build_int_add(i, i32t.const_int(1, false), "i1")
        .unwrap();
    builder.build_store(ip, i1).unwrap();
    builder.build_unconditional_branch(l1).unwrap();
    // normalise: w_i /= sum
    builder.position_at_end(l2);
    builder.build_store(ip, i32t.const_zero()).unwrap();
    let l2c = llctx.append_basic_block(f, "n.check");
    builder.build_unconditional_branch(l2c).unwrap();
    builder.position_at_end(l2c);
    let i = builder
        .build_load(i32t, ip, "j.v")
        .unwrap()
        .into_int_value();
    let lt = builder
        .build_int_compare(IntPredicate::ULT, i, wn, "lt2")
        .unwrap();
    builder.build_conditional_branch(lt, l2b, done).unwrap();
    builder.position_at_end(l2b);
    let hidx = builder
        .build_int_add(i32t.const_int(hw as u64, false), i, "hidx2")
        .unwrap();
    let hp = qw(builder, base, hidx, "hp2");
    let hv = builder
        .build_load(f32t, hp, "hv")
        .unwrap()
        .into_float_value();
    let s = builder
        .build_load(f32t, sp, "s2")
        .unwrap()
        .into_float_value();
    let nv = builder.build_float_div(hv, s, "nv").unwrap();
    builder.build_store(hp, nv).unwrap();
    let i1 = builder
        .build_int_add(i, i32t.const_int(1, false), "j1")
        .unwrap();
    builder.build_store(ip, i1).unwrap();
    builder.build_unconditional_branch(l2c).unwrap();
    builder.position_at_end(done);
    builder.build_return(None).unwrap();
    f
}

/// Cycle 115 (w1-envthr, D2): a call to the external libm double function `name` (`cos`, `log`), `nobuiltin` like
/// [`libm_call_f32`], so each target uses its own libm and LLVM does not fold it with the host's.
fn libm_call_f64<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    name: &str,
    x: FloatValue<'ctx>,
) -> FloatValue<'ctx> {
    let f64t = module.get_context().f64_type();
    let func = module.get_function(name).unwrap_or_else(|| {
        module.add_function(
            name,
            f64t.fn_type(&[f64t.into()], false),
            Some(Linkage::External),
        )
    });
    let call = builder.build_call(func, &[x.into()], name).unwrap();
    let nb = module.get_context().create_enum_attribute(
        inkwell::attributes::Attribute::get_named_enum_kind_id("nobuiltin"),
        0,
    );
    call.add_attribute(inkwell::attributes::AttributeLoc::Function, nb);
    call.try_as_basic_value()
        .basic()
        .unwrap()
        .into_float_value()
}

/// Cycle 115 (w1-envthr, D2): the pd-mode env~ state word `w` of env~ `k` (see [`PDENV_SUM`]).
fn pd_env_base(q: &crate::control::QueuePlan, lay: &QLayout, k: usize) -> usize {
    env_words(q, lay, k).0
}

/// Cycle 115 (w1-envthr, D2): `pdlang_env_init<k>(base)` in libpd / pdlang mode, Pd 0.56-5's `env_tilde_new`
/// (`d_ctl.c:621-650`) as libpd builds it (`-ffast-math -O3`, disassembled, RESULTS.md): `x_phase = 0`, `x_sumbuf` 0,
/// `r = 1.0 / npoints`, `x_buf[i] = (float)((1.0 - cos((double) i * (6.28318 * r))) * r)` for i < npoints (the
/// constant `2 * 3.14159` folded in double; gcc's reciprocal for `/ npoints`), then 64 zeros (INITVSTAKEN).
/// `cos` is the target libm's (libpd on x86-64 calls glibc's vector `_ZGVbN2v_cos`, C6).
fn build_pd_env_init<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    q: &crate::control::QueuePlan,
    lay: &QLayout,
    k: usize,
) -> FunctionValue<'ctx> {
    let llctx = module.get_context();
    let i32t = llctx.i32_type();
    let f32t = llctx.f32_type();
    let f64t = llctx.f64_type();
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let e = &q.envs[k];
    let w0 = pd_env_base(q, lay, k);
    let f = module.add_function(
        &format!("pdlang_env_init{}", k),
        llctx.void_type().fn_type(&[ptrt.into()], false),
        Some(Linkage::Internal),
    );
    let base = f.get_nth_param(0).unwrap().into_pointer_value();
    let entry = llctx.append_basic_block(f, "entry");
    let lc = llctx.append_basic_block(f, "h.check");
    let lb = llctx.append_basic_block(f, "h.body");
    let done = llctx.append_basic_block(f, "done");
    builder.position_at_end(entry);
    builder
        .build_store(qwc(builder, base, w0, "penv.ph"), i32t.const_zero())
        .unwrap();
    for j in 0..33 {
        builder
            .build_store(
                qwc(builder, base, w0 + PDENV_SUM + j, "penv.s"),
                f32t.const_float(0.0),
            )
            .unwrap();
    }
    let npts = e.window as usize;
    for j in 0..64 {
        builder
            .build_store(
                qwc(builder, base, w0 + PDENV_HAN + npts + j, "penv.z"),
                f32t.const_float(0.0),
            )
            .unwrap();
    }
    let r = 1.0f64 / npts as f64;
    // Pd's `2 * 3.14159` folded in double, not TAU.
    #[allow(clippy::approx_constant)]
    let c = 6.28318f64 * r;
    let ip = builder.build_alloca(i32t, "i").unwrap();
    builder.build_store(ip, i32t.const_zero()).unwrap();
    builder.build_unconditional_branch(lc).unwrap();
    builder.position_at_end(lc);
    let i = builder
        .build_load(i32t, ip, "i.v")
        .unwrap()
        .into_int_value();
    let lt = builder
        .build_int_compare(
            IntPredicate::ULT,
            i,
            i32t.const_int(npts as u64, false),
            "lt",
        )
        .unwrap();
    builder.build_conditional_branch(lt, lb, done).unwrap();
    builder.position_at_end(lb);
    let id = builder.build_signed_int_to_float(i, f64t, "id").unwrap();
    let arg = builder
        .build_float_mul(id, f64t.const_float(c), "arg")
        .unwrap();
    let cs = libm_call_f64(module, builder, "cos", arg);
    let omc = builder
        .build_float_sub(f64t.const_float(1.0), cs, "omc")
        .unwrap();
    let wv = builder
        .build_float_mul(omc, f64t.const_float(r), "w")
        .unwrap();
    let w32 = builder.build_float_trunc(wv, f32t, "w32").unwrap();
    let hidx = builder
        .build_int_add(i32t.const_int((w0 + PDENV_HAN) as u64, false), i, "hidx")
        .unwrap();
    builder
        .build_store(qw(builder, base, hidx, "hp"), w32)
        .unwrap();
    let i1 = builder
        .build_int_add(i, i32t.const_int(1, false), "i1")
        .unwrap();
    builder.build_store(ip, i1).unwrap();
    builder.build_unconditional_branch(lc).unwrap();
    builder.position_at_end(done);
    builder.build_return(None).unwrap();
    f
}

/// Cycle 115 (w1-envthr, D2): queue one message for `target` at Pd's current time `A` (pd mode): the first free node,
/// the next insertion number, `npay` payload floats `pay`. A signal -> control clock set during `dsp_tick` (`env~`,
/// `threshold~`: `clock_delay(x, 0)` when `pd_systime` is the tick end) runs at the next tick start.
pub(super) fn pd_queue_now<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f: FunctionValue<'ctx>,
    base: PointerValue<'ctx>,
    lay: &QLayout,
    target: u32,
    pay: &[FloatValue<'ctx>],
) {
    let llctx = f.get_type().get_context();
    let i32t = llctx.i32_type();
    let zero = i32t.const_zero();
    let one = i32t.const_int(1, false);
    if matches!(pdq_variant(), "list" | "hint") {
        // Cycle 122: a sorted insert at `A` (after every pending node at or before it).
        let s = q_pd_now(builder, base, lay);
        let kv = pd_q_ins(module, builder, base, s);
        let tgi = builder
            .build_int_add(i32t.const_int(lay.tg as u64, false), kv, "tgi")
            .unwrap();
        builder
            .build_store(
                qw(builder, base, tgi, "tgp2"),
                i32t.const_int(target as u64, false),
            )
            .unwrap();
        pd_store_pay(builder, base, lay, kv, pay);
        return;
    }
    let kp = builder.build_alloca(i32t, "k").unwrap();
    builder.build_store(kp, zero).unwrap();
    let floop = llctx.append_basic_block(f, "free.loop");
    let fnext = llctx.append_basic_block(f, "free.next");
    let fgot = llctx.append_basic_block(f, "free.got");
    builder.build_unconditional_branch(floop).unwrap();
    builder.position_at_end(floop);
    let kv = builder
        .build_load(i32t, kp, "k.v")
        .unwrap()
        .into_int_value();
    let tgi = builder
        .build_int_add(i32t.const_int(lay.tg as u64, false), kv, "tgi")
        .unwrap();
    let tgv = builder
        .build_load(i32t, qw(builder, base, tgi, "tgp"), "tg")
        .unwrap()
        .into_int_value();
    let free = builder
        .build_int_compare(IntPredicate::SLT, tgv, zero, "free")
        .unwrap();
    builder.build_conditional_branch(free, fgot, fnext).unwrap();
    builder.position_at_end(fnext);
    let k1 = builder.build_int_add(kv, one, "k1").unwrap();
    builder.build_store(kp, k1).unwrap();
    builder.build_unconditional_branch(floop).unwrap();
    builder.position_at_end(fgot);
    let s = q_pd_now(builder, base, lay);
    let seqp = qwc(builder, base, QW_SEQ, "seqp");
    let seq = builder
        .build_load(i32t, seqp, "seq")
        .unwrap()
        .into_int_value();
    let sqi = builder
        .build_int_add(i32t.const_int(lay.sq as u64, false), kv, "sqi")
        .unwrap();
    builder
        .build_store(qw(builder, base, sqi, "sqp"), seq)
        .unwrap();
    builder
        .build_store(seqp, builder.build_int_add(seq, one, "seq1").unwrap())
        .unwrap();
    builder
        .build_store(
            qw(builder, base, tgi, "tgp2"),
            i32t.const_int(target as u64, false),
        )
        .unwrap();
    for (j, v) in pay.iter().enumerate() {
        let pidx = builder
            .build_int_add(
                i32t.const_int((lay.pay + j) as u64, false),
                builder
                    .build_int_mul(kv, i32t.const_int(lay.p as u64, false), "pm")
                    .unwrap(),
                "pi",
            )
            .unwrap();
        builder
            .build_store(qw(builder, base, pidx, "pp"), *v)
            .unwrap();
    }
    q_pd_set_time(builder, base, lay, kv, s);
    pd_hwm_bump(builder, base, lay, kv);
}

/// Cycle 122: node `k`'s payload words `pay`.
fn pd_store_pay<'ctx>(
    builder: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    lay: &QLayout,
    kv: IntValue<'ctx>,
    pay: &[FloatValue<'ctx>],
) {
    let i32t = kv.get_type();
    for (j, v) in pay.iter().enumerate() {
        let pidx = builder
            .build_int_add(
                i32t.const_int((lay.pay + j) as u64, false),
                builder
                    .build_int_mul(kv, i32t.const_int(lay.p as u64, false), "pm")
                    .unwrap(),
                "pi",
            )
            .unwrap();
        builder
            .build_store(qw(builder, base, pidx, "pp"), *v)
            .unwrap();
    }
}

/// Cycle 122 (variant scanb): raise the high-water mark (word `fr`) to `k + 1`; nothing in other variants.
pub(super) fn pd_hwm_bump<'ctx>(
    builder: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    lay: &QLayout,
    k: IntValue<'ctx>,
) {
    if pdq_variant() != "scanb" {
        return;
    }
    let i32t = k.get_type();
    let hp = qwc(builder, base, lay.fr, "hwmp");
    let hv = builder
        .build_load(i32t, hp, "hwm")
        .unwrap()
        .into_int_value();
    let k1 = builder
        .build_int_add(k, i32t.const_int(1, false), "hwmk")
        .unwrap();
    let gt = builder
        .build_int_compare(IntPredicate::UGT, k1, hv, "hwmgt")
        .unwrap();
    let nv = builder.build_select(gt, k1, hv, "hwmn").unwrap();
    builder.build_store(hp, nv).unwrap();
}

/// Cycle 115 (w1-envthr, D2): `pdlang_env<k>(base, x, ts)` in libpd / pdlang mode, called once per sample after its
/// signal with `ts` = the sample + 1. It stores `x` into the tick's input; at the tick's last sample it runs Pd
/// 0.56-5's `env_tilde_perform` for the 64-sample block (`d_ctl.c:654-690`) in the order libpd's build computes it
/// (`-ffast-math -O3`, SSE: per window slot four lane sums `a_l += (in[63 - i] * in[63 - i]) * buf[count + i]` over
/// i = 4 v + l in v order, then `old + ((a0 + a2) + (a1 + a3))`). When `x_phase` goes below 0 the result is
/// `x_sumbuf[0]`, the slots shift, and `powtodb` of it (`x_acoustics.c:24-32`: `f <= 0` -> 0, else
/// `(float)(log((double) f) * (10 / LOGTEN) + 100)`, below 0 or NaN -> 0) is queued at Pd's time `A` (the clock
/// `env_tilde_tick` set with delay 0 during `dsp_tick`), so it leaves the outlet at the next tick start.
fn build_pd_env_kernel<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    q: &crate::control::QueuePlan,
    lay: &QLayout,
    k: usize,
) -> FunctionValue<'ctx> {
    let llctx = module.get_context();
    let i32t = llctx.i32_type();
    let f32t = llctx.f32_type();
    let f64t = llctx.f64_type();
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let e = &q.envs[k];
    let w0 = pd_env_base(q, lay, k);
    let npts = i32t.const_int(e.window as u64, false);
    let rp = if !e.period.is_multiple_of(64) {
        e.period + 64 - e.period % 64
    } else {
        e.period
    };
    let rpv = i32t.const_int(rp as u64, false);
    let f = module.add_function(
        &format!("pdlang_env{}", k),
        llctx
            .void_type()
            .fn_type(&[ptrt.into(), f32t.into(), i32t.into()], false),
        Some(Linkage::Internal),
    );
    let base = f.get_nth_param(0).unwrap().into_pointer_value();
    let x = f.get_nth_param(1).unwrap().into_float_value();
    let ts = f.get_nth_param(2).unwrap().into_int_value();
    let entry = llctx.append_basic_block(f, "entry");
    let blk = llctx.append_basic_block(f, "blk");
    let sc = llctx.append_basic_block(f, "slot.check");
    let sb = llctx.append_basic_block(f, "slot.body");
    let vc = llctx.append_basic_block(f, "v.check");
    let vb = llctx.append_basic_block(f, "v.body");
    let vd = llctx.append_basic_block(f, "v.done");
    let sd = llctx.append_basic_block(f, "slot.done");
    let out = llctx.append_basic_block(f, "out");
    let mc = llctx.append_basic_block(f, "mv.check");
    let mb = llctx.append_basic_block(f, "mv.body");
    let md = llctx.append_basic_block(f, "mv.done");
    let ret = llctx.append_basic_block(f, "ret");
    let c = |v: usize| i32t.const_int(v as u64, false);
    builder.position_at_end(entry);
    let cp = builder.build_alloca(i32t, "count").unwrap();
    let jp = builder.build_alloca(i32t, "j").unwrap();
    let vp = builder.build_alloca(i32t, "v").unwrap();
    let ap: Vec<PointerValue> = (0..4)
        .map(|l| builder.build_alloca(f32t, &format!("a{}", l)).unwrap())
        .collect();
    // in[(ts - 1) & 63] = x
    let sm1 = builder.build_int_sub(ts, c(1), "sm1").unwrap();
    let low = builder.build_and(sm1, c(63), "low").unwrap();
    let iidx = builder
        .build_int_add(c(w0 + PDENV_IN), low, "iidx")
        .unwrap();
    builder
        .build_store(qw(builder, base, iidx, "inp"), x)
        .unwrap();
    let last = builder
        .build_int_compare(IntPredicate::EQ, low, c(63), "last")
        .unwrap();
    builder.build_conditional_branch(last, blk, ret).unwrap();
    // the block: for (count = phase, j = 0; count < npoints; count += rp, j++)
    builder.position_at_end(blk);
    let php = qwc(builder, base, w0, "ph.p");
    let phase = builder
        .build_load(i32t, php, "phase")
        .unwrap()
        .into_int_value();
    builder.build_store(cp, phase).unwrap();
    builder.build_store(jp, c(0)).unwrap();
    builder.build_unconditional_branch(sc).unwrap();
    builder.position_at_end(sc);
    let cnt = builder
        .build_load(i32t, cp, "cnt")
        .unwrap()
        .into_int_value();
    let more = builder
        .build_int_compare(IntPredicate::SLT, cnt, npts, "more")
        .unwrap();
    builder.build_conditional_branch(more, sb, sd).unwrap();
    builder.position_at_end(sb);
    for a in &ap {
        builder.build_store(*a, f32t.const_float(0.0)).unwrap();
    }
    builder.build_store(vp, c(0)).unwrap();
    builder.build_unconditional_branch(vc).unwrap();
    builder.position_at_end(vc);
    let v = builder
        .build_load(i32t, vp, "v.v")
        .unwrap()
        .into_int_value();
    let vlt = builder
        .build_int_compare(IntPredicate::ULT, v, c(16), "vlt")
        .unwrap();
    builder.build_conditional_branch(vlt, vb, vd).unwrap();
    builder.position_at_end(vb);
    let cnt_b = builder
        .build_load(i32t, cp, "cnt.b")
        .unwrap()
        .into_int_value();
    let v4 = builder.build_int_mul(v, c(4), "v4").unwrap();
    for (l, a) in ap.iter().enumerate() {
        let i = builder.build_int_add(v4, c(l), "i").unwrap();
        let hi = builder
            .build_int_add(
                builder.build_int_add(cnt_b, i, "ci").unwrap(),
                c(w0 + PDENV_HAN),
                "hi",
            )
            .unwrap();
        let h = builder
            .build_load(f32t, qw(builder, base, hi, "hp"), "h")
            .unwrap()
            .into_float_value();
        let xi = builder
            .build_int_sub(c(w0 + PDENV_IN + 63), i, "xi")
            .unwrap();
        let xv = builder
            .build_load(f32t, qw(builder, base, xi, "xp"), "x")
            .unwrap()
            .into_float_value();
        let sq = builder.build_float_mul(xv, xv, "sq").unwrap();
        let pr = builder.build_float_mul(sq, h, "pr").unwrap();
        let av = builder
            .build_load(f32t, *a, "av")
            .unwrap()
            .into_float_value();
        let an = builder.build_float_add(av, pr, "an").unwrap();
        builder.build_store(*a, an).unwrap();
    }
    builder
        .build_store(vp, builder.build_int_add(v, c(1), "v1").unwrap())
        .unwrap();
    builder.build_unconditional_branch(vc).unwrap();
    builder.position_at_end(vd);
    let lv: Vec<FloatValue> = ap
        .iter()
        .map(|a| {
            builder
                .build_load(f32t, *a, "al")
                .unwrap()
                .into_float_value()
        })
        .collect();
    let t0 = builder.build_float_add(lv[0], lv[2], "t0").unwrap();
    let t1 = builder.build_float_add(lv[1], lv[3], "t1").unwrap();
    let r = builder.build_float_add(t1, t0, "r").unwrap();
    let j = builder
        .build_load(i32t, jp, "j.v")
        .unwrap()
        .into_int_value();
    let sidx = builder.build_int_add(c(w0 + PDENV_SUM), j, "sidx").unwrap();
    let spp = qw(builder, base, sidx, "sp");
    let old = builder
        .build_load(f32t, spp, "old")
        .unwrap()
        .into_float_value();
    let ns = builder.build_float_add(r, old, "ns").unwrap();
    builder.build_store(spp, ns).unwrap();
    let cnt_d = builder
        .build_load(i32t, cp, "cnt.d")
        .unwrap()
        .into_int_value();
    builder
        .build_store(cp, builder.build_int_add(cnt_d, rpv, "cnt1").unwrap())
        .unwrap();
    builder
        .build_store(jp, builder.build_int_add(j, c(1), "j1").unwrap())
        .unwrap();
    builder.build_unconditional_branch(sc).unwrap();
    // sump[0] = 0; x_phase -= n
    builder.position_at_end(sd);
    let j = builder
        .build_load(i32t, jp, "j.e")
        .unwrap()
        .into_int_value();
    let sidx = builder
        .build_int_add(c(w0 + PDENV_SUM), j, "sidx.e")
        .unwrap();
    builder
        .build_store(qw(builder, base, sidx, "sp.e"), f32t.const_float(0.0))
        .unwrap();
    let ph1 = builder.build_int_sub(phase, c(64), "ph1").unwrap();
    builder.build_store(php, ph1).unwrap();
    let neg = builder
        .build_int_compare(IntPredicate::SLT, ph1, c(0), "neg")
        .unwrap();
    builder.build_conditional_branch(neg, out, ret).unwrap();
    // result = sumbuf[0]; shift; sump[0] = 0; phase = rp - n
    builder.position_at_end(out);
    let res = builder
        .build_load(f32t, qwc(builder, base, w0 + PDENV_SUM, "s0p"), "res")
        .unwrap()
        .into_float_value();
    builder.build_store(cp, rpv).unwrap();
    builder.build_store(jp, c(0)).unwrap();
    builder.build_unconditional_branch(mc).unwrap();
    builder.position_at_end(mc);
    let cnt = builder
        .build_load(i32t, cp, "mcnt")
        .unwrap()
        .into_int_value();
    let more = builder
        .build_int_compare(IntPredicate::SLT, cnt, npts, "mmore")
        .unwrap();
    builder.build_conditional_branch(more, mb, md).unwrap();
    builder.position_at_end(mb);
    let j = builder.build_load(i32t, jp, "mj").unwrap().into_int_value();
    let d = builder.build_int_add(c(w0 + PDENV_SUM), j, "md").unwrap();
    let s1 = builder.build_int_add(d, c(1), "ms").unwrap();
    let sv = builder
        .build_load(f32t, qw(builder, base, s1, "msp"), "mv")
        .unwrap();
    builder
        .build_store(qw(builder, base, d, "mdp"), sv)
        .unwrap();
    builder
        .build_store(cp, builder.build_int_add(cnt, rpv, "mc1").unwrap())
        .unwrap();
    builder
        .build_store(jp, builder.build_int_add(j, c(1), "mj1").unwrap())
        .unwrap();
    builder.build_unconditional_branch(mc).unwrap();
    builder.position_at_end(md);
    let j = builder
        .build_load(i32t, jp, "mj.e")
        .unwrap()
        .into_int_value();
    let d = builder.build_int_add(c(w0 + PDENV_SUM), j, "md.e").unwrap();
    builder
        .build_store(qw(builder, base, d, "mdp.e"), f32t.const_float(0.0))
        .unwrap();
    builder
        .build_store(php, i32t.const_int((rp as i64 - 64) as u64, true))
        .unwrap();
    // powtodb(result)
    let pos = builder
        .build_float_compare(
            inkwell::FloatPredicate::UGT,
            res,
            f32t.const_float(0.0),
            "pos",
        )
        .unwrap();
    let rd = builder.build_float_ext(res, f64t, "rd").unwrap();
    let lg = libm_call_f64(module, builder, "log", rd);
    // `10. / LOGTEN` (x_acoustics.c:10, LOGTEN 2.302585092994046 = the f64 LN_10).
    let kk = 10.0f64 / std::f64::consts::LN_10;
    let m = builder
        .build_float_mul(lg, f64t.const_float(kk), "m")
        .unwrap();
    let a = builder
        .build_float_add(m, f64t.const_float(100.0), "a")
        .unwrap();
    let a32 = builder.build_float_trunc(a, f32t, "a32").unwrap();
    let gt = builder
        .build_float_compare(
            inkwell::FloatPredicate::OGT,
            a32,
            f32t.const_float(0.0),
            "gt",
        )
        .unwrap();
    let mx = builder
        .build_select(gt, a32, f32t.const_float(0.0), "mx")
        .unwrap()
        .into_float_value();
    let db = builder
        .build_select(pos, mx, f32t.const_float(0.0), "db")
        .unwrap()
        .into_float_value();
    pd_queue_now(module, builder, f, base, lay, e.target, &[db]);
    builder.build_unconditional_branch(ret).unwrap();
    builder.position_at_end(ret);
    builder.build_return(None).unwrap();
    f
}

/// Cycle 115 (w1-envthr, D2): `pdlang_qthr<k>(base, x, ts)`, Pd 0.56-5's `threshold_tilde_perform` (`d_ctl.c:804-840`)
/// one sample at a time (`ts` = the sample + 1). At a tick's first sample: if `x_deadwait > 0` it loses
/// `x_msecpertick` (`(float)(64 * 1000.0 / sr)`, `threshold_tilde_dsp`) and the tick looks for no crossing; else it
/// does. While it looks: high state and `x < lo`, or low state and `x >= hi`, flips the state, sets the dead time
/// (`lodeadtime` / `hideadtime`), stops looking for the rest of the tick and marks the clock, which is queued at Pd's
/// time `A` at the tick's last sample (it runs at the next tick start; queued then, the tick's env~ / threshold~
/// clocks keep the per-sample call order, Pd's DSP order). Every message reaching it in a tick runs at the tick
/// start, before this tick's first sample, so the per-sample walk sees what Pd's block routine sees.
fn build_pd_thr_kernel<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    q: &crate::control::QueuePlan,
    lay: &QLayout,
    k: usize,
) -> FunctionValue<'ctx> {
    use crate::control::{
        THR_ACTIVE, THR_FIRED, THR_HI, THR_HIDEAD, THR_LO, THR_LODEAD, THR_STATE, THR_WAIT,
    };
    let llctx = module.get_context();
    let i32t = llctx.i32_type();
    let f32t = llctx.f32_type();
    let f64t = llctx.f64_type();
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let t = &q.thrs[k];
    let f = module.add_function(
        &format!("pdlang_qthr{}", k),
        llctx
            .void_type()
            .fn_type(&[ptrt.into(), f32t.into(), i32t.into()], false),
        Some(Linkage::Internal),
    );
    let base = f.get_nth_param(0).unwrap().into_pointer_value();
    let x = f.get_nth_param(1).unwrap().into_float_value();
    let ts = f.get_nth_param(2).unwrap().into_int_value();
    let cell = |o: u32, nm: &str| qwc(builder, base, lay.cells + (t.cell + o) as usize, nm);
    let ld = |o: u32, nm: &str| {
        builder
            .build_load(f32t, cell(o, nm), nm)
            .unwrap()
            .into_float_value()
    };
    let entry = llctx.append_basic_block(f, "entry");
    let first = llctx.append_basic_block(f, "first");
    let dead = llctx.append_basic_block(f, "dead");
    let live = llctx.append_basic_block(f, "live");
    let look = llctx.append_basic_block(f, "look");
    let scan = llctx.append_basic_block(f, "scan");
    let high = llctx.append_basic_block(f, "high");
    let lowb = llctx.append_basic_block(f, "low");
    let fire = llctx.append_basic_block(f, "fire");
    let ret = llctx.append_basic_block(f, "ret");
    builder.position_at_end(entry);
    let sm1 = builder
        .build_int_sub(ts, i32t.const_int(1, false), "sm1")
        .unwrap();
    let lo6 = builder
        .build_and(sm1, i32t.const_int(63, false), "lo6")
        .unwrap();
    let is_first = builder
        .build_int_compare(IntPredicate::EQ, lo6, i32t.const_zero(), "isfirst")
        .unwrap();
    builder
        .build_conditional_branch(is_first, first, look)
        .unwrap();
    // the tick's start: the dead-time check
    builder.position_at_end(first);
    let dw = ld(THR_WAIT, "dw");
    let isdead = builder
        .build_float_compare(
            inkwell::FloatPredicate::OGT,
            dw,
            f32t.const_float(0.0),
            "isdead",
        )
        .unwrap();
    builder
        .build_conditional_branch(isdead, dead, live)
        .unwrap();
    builder.position_at_end(dead);
    let srf = builder
        .build_load(f32t, qwc(builder, base, lay.sr, "thr.srp"), "thr.sr")
        .unwrap()
        .into_float_value();
    let srd = builder.build_float_ext(srf, f64t, "thr.srd").unwrap();
    let mspt = builder
        .build_float_div(f64t.const_float(64000.0), srd, "mspt64")
        .unwrap();
    let mspt = builder.build_float_trunc(mspt, f32t, "mspt").unwrap();
    let dw1 = builder.build_float_sub(dw, mspt, "dw1").unwrap();
    builder.build_store(cell(THR_WAIT, "dwp"), dw1).unwrap();
    builder
        .build_store(cell(THR_ACTIVE, "actp"), f32t.const_float(0.0))
        .unwrap();
    builder.build_unconditional_branch(ret).unwrap();
    builder.position_at_end(live);
    builder
        .build_store(cell(THR_ACTIVE, "actp1"), f32t.const_float(1.0))
        .unwrap();
    builder.build_unconditional_branch(look).unwrap();
    // looking for a crossing in this tick?
    builder.position_at_end(look);
    let act = ld(THR_ACTIVE, "act");
    let on = builder
        .build_float_compare(
            inkwell::FloatPredicate::ONE,
            act,
            f32t.const_float(0.0),
            "on",
        )
        .unwrap();
    builder.build_conditional_branch(on, scan, ret).unwrap();
    builder.position_at_end(scan);
    let st = ld(THR_STATE, "st");
    let ishigh = builder
        .build_float_compare(
            inkwell::FloatPredicate::ONE,
            st,
            f32t.const_float(0.0),
            "ishigh",
        )
        .unwrap();
    builder
        .build_conditional_branch(ishigh, high, lowb)
        .unwrap();
    // high: look for a low sample
    builder.position_at_end(high);
    let lo = ld(THR_LO, "lo");
    let below = builder
        .build_float_compare(inkwell::FloatPredicate::OLT, x, lo, "below")
        .unwrap();
    let hl = llctx.append_basic_block(f, "high.fire");
    builder.build_conditional_branch(below, hl, ret).unwrap();
    builder.position_at_end(hl);
    builder
        .build_store(cell(THR_STATE, "stp0"), f32t.const_float(0.0))
        .unwrap();
    let ld0 = ld(THR_LODEAD, "lodead");
    builder.build_store(cell(THR_WAIT, "dwp0"), ld0).unwrap();
    builder.build_unconditional_branch(fire).unwrap();
    // low: look for a high sample
    builder.position_at_end(lowb);
    let hi = ld(THR_HI, "hi");
    let above = builder
        .build_float_compare(inkwell::FloatPredicate::OGE, x, hi, "above")
        .unwrap();
    let lh = llctx.append_basic_block(f, "low.fire");
    builder.build_conditional_branch(above, lh, ret).unwrap();
    builder.position_at_end(lh);
    builder
        .build_store(cell(THR_STATE, "stp1"), f32t.const_float(1.0))
        .unwrap();
    let hd = ld(THR_HIDEAD, "hidead");
    builder.build_store(cell(THR_WAIT, "dwp1"), hd).unwrap();
    builder.build_unconditional_branch(fire).unwrap();
    // the crossing: stop looking this tick and mark the clock (one per tick at most, `goto done`)
    builder.position_at_end(fire);
    builder
        .build_store(cell(THR_ACTIVE, "actp2"), f32t.const_float(0.0))
        .unwrap();
    builder
        .build_store(cell(THR_FIRED, "firedp"), f32t.const_float(1.0))
        .unwrap();
    builder.build_unconditional_branch(ret).unwrap();
    // the tick's last sample: queue a marked clock now, in the per-sample call order (Pd's DSP order)
    builder.position_at_end(ret);
    let tail_q = llctx.append_basic_block(f, "tail.q");
    let tail_go = llctx.append_basic_block(f, "tail.go");
    let done = llctx.append_basic_block(f, "done");
    let is_last = builder
        .build_int_compare(IntPredicate::EQ, lo6, i32t.const_int(63, false), "islast")
        .unwrap();
    builder
        .build_conditional_branch(is_last, tail_q, done)
        .unwrap();
    builder.position_at_end(tail_q);
    let fired = ld(THR_FIRED, "fired");
    let isf = builder
        .build_float_compare(
            inkwell::FloatPredicate::ONE,
            fired,
            f32t.const_float(0.0),
            "isf",
        )
        .unwrap();
    builder
        .build_conditional_branch(isf, tail_go, done)
        .unwrap();
    builder.position_at_end(tail_go);
    builder
        .build_store(cell(THR_FIRED, "firedp0"), f32t.const_float(0.0))
        .unwrap();
    pd_queue_now(module, builder, f, base, lay, t.target, &[]);
    builder.build_unconditional_branch(done).unwrap();
    builder.position_at_end(done);
    builder.build_return(None).unwrap();
    f
}

/// Cycle 67 (w1-fm3, Rule C): `pdlang_qsnap<k>(base, x, ts)`: __hv_sample_f HV_SIMD_NONE (quotes fm3-cycle67 [S2]): if
/// the snapshot~'s armed cell is set, clear it and queue ONE float `x` (this sample's input) for its target at `ts`
/// (= this sample + 1) with the next insertion number (equal-ts FIFO, [M1]) -- the same queue insertion as the env~
/// kernel and `pdlang_q_send`. A snapshot~ holds at most one pending message (its capacity is reserved).
fn build_snap_kernel<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    q: &crate::control::QueuePlan,
    lay: &QLayout,
    k: usize,
) -> FunctionValue<'ctx> {
    let llctx = module.get_context();
    let i32t = llctx.i32_type();
    let f32t = llctx.f32_type();
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let s = &q.snaps[k];
    let f = module.add_function(
        &format!("pdlang_qsnap{}", k),
        llctx
            .void_type()
            .fn_type(&[ptrt.into(), f32t.into(), i32t.into()], false),
        Some(Linkage::Internal),
    );
    let base = f.get_nth_param(0).unwrap().into_pointer_value();
    let x = f.get_nth_param(1).unwrap().into_float_value();
    let ts = f.get_nth_param(2).unwrap().into_int_value();
    let entry = llctx.append_basic_block(f, "entry");
    builder.position_at_end(entry);
    if q.pd {
        // Cycle 113 (w2-snapshot, D2): Pd's `snapshot_tilde_perform` (`d_ctl.c:454-463`, `:476` `s_vec + n - 1`)
        // stores the LAST sample of every 64-sample tick into the value cell; a bang outputs the cell at once
        // (qsim.rs `pd_snap_msg`), so this kernel never queues. `ts` is this sample + 1: the last sample of a tick
        // is the one with `ts & 63 == 0`.
        let vp = qwc(builder, base, lay.cells + s.cell as usize, "snap.vp");
        let low = builder
            .build_and(ts, i32t.const_int(63, false), "snap.low")
            .unwrap();
        let last = builder
            .build_int_compare(IntPredicate::EQ, low, i32t.const_zero(), "snap.last")
            .unwrap();
        let old = builder
            .build_load(f32t, vp, "snap.old")
            .unwrap()
            .into_float_value();
        let nv = builder
            .build_select(last, x, old, "snap.nv")
            .unwrap()
            .into_float_value();
        builder.build_store(vp, nv).unwrap();
        builder.build_return(None).unwrap();
        return f;
    }
    let bsend = llctx.append_basic_block(f, "send");
    let bret = llctx.append_basic_block(f, "ret");
    let ap = qwc(builder, base, lay.cells + s.cell as usize, "snap.ap");
    let armed = builder
        .build_load(f32t, ap, "snap.armed")
        .unwrap()
        .into_float_value();
    let is = builder
        .build_float_compare(
            inkwell::FloatPredicate::ONE,
            armed,
            f32t.const_float(0.0),
            "snap.is",
        )
        .unwrap();
    builder.build_conditional_branch(is, bsend, bret).unwrap();
    builder.position_at_end(bret);
    builder.build_return(None).unwrap();
    builder.position_at_end(bsend);
    builder.build_store(ap, f32t.const_float(0.0)).unwrap();
    // queue it (cycle 121: hvcc's sorted list; one node per snapshot~ is reserved in the capacity)
    hv_q_push(module, builder, base, lay, ts, s.target, &[x.into()]);
    builder.build_return(None).unwrap();
    f
}

/// Cycle 64 (B70): `pdlang_env<k>(base, x, ts)`, sEnv_process HV_SIMD_NONE for ONE frame (quotes
/// fire2-cycle64 [E7] [E6]): buffer[n] = x * x; n += 1; at n >= window: sum = 0.0f; sum += h[i] * buffer[i]
/// for i in index order (fmul then fadd, no contraction); dB = 4.342944819032518f * logf(sum) + 100.0f (target
/// libm `logf`, nobuiltin), max(dB, 0) (`rms < 0.0f ? 0.0f : rms`); the message is queued as this env~'s
/// target with timestamp `ts` (= the block start + 1, [Q1]) and the next insertion number (FIFO), exactly like
/// `pdlang_q_send`; then buffer[0 .. n - period) = buffer[period .. n) (forward copy) and n -= period.
fn build_env_kernel<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    q: &crate::control::QueuePlan,
    lay: &QLayout,
    k: usize,
) -> FunctionValue<'ctx> {
    if q.pd {
        return build_pd_env_kernel(module, builder, q, lay, k);
    }
    let llctx = module.get_context();
    let i32t = llctx.i32_type();
    let f32t = llctx.f32_type();
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let e = &q.envs[k];
    let (nw, hw, bw) = env_words(q, lay, k);
    let f = module.add_function(
        &format!("pdlang_env{}", k),
        llctx
            .void_type()
            .fn_type(&[ptrt.into(), f32t.into(), i32t.into()], false),
        Some(Linkage::Internal),
    );
    let base = f.get_nth_param(0).unwrap().into_pointer_value();
    let x = f.get_nth_param(1).unwrap().into_float_value();
    let ts = f.get_nth_param(2).unwrap().into_int_value();
    let entry = llctx.append_basic_block(f, "entry");
    let bsend = llctx.append_basic_block(f, "send");
    let bret = llctx.append_basic_block(f, "ret");
    builder.position_at_end(entry);
    let ip = builder.build_alloca(i32t, "i").unwrap();
    let sp = builder.build_alloca(f32t, "sum").unwrap();
    let np = qwc(builder, base, nw, "env.np");
    let n = builder.build_load(i32t, np, "n").unwrap().into_int_value();
    let xx = builder.build_float_mul(x, x, "xx").unwrap();
    let bidx = builder
        .build_int_add(i32t.const_int(bw as u64, false), n, "bidx")
        .unwrap();
    builder
        .build_store(qw(builder, base, bidx, "bp"), xx)
        .unwrap();
    let n1 = builder
        .build_int_add(n, i32t.const_int(1, false), "n1")
        .unwrap();
    builder.build_store(np, n1).unwrap();
    let wn = i32t.const_int(e.window as u64, false);
    let full = builder
        .build_int_compare(IntPredicate::SGE, n1, wn, "full")
        .unwrap();
    builder.build_conditional_branch(full, bsend, bret).unwrap();
    builder.position_at_end(bret);
    builder.build_return(None).unwrap();
    // the weighted sum
    builder.position_at_end(bsend);
    builder.build_store(ip, i32t.const_zero()).unwrap();
    builder.build_store(sp, f32t.const_float(0.0)).unwrap();
    let lc = llctx.append_basic_block(f, "sum.check");
    let lb = llctx.append_basic_block(f, "sum.body");
    let ld = llctx.append_basic_block(f, "sum.done");
    builder.build_unconditional_branch(lc).unwrap();
    builder.position_at_end(lc);
    let i = builder
        .build_load(i32t, ip, "i.v")
        .unwrap()
        .into_int_value();
    let lt = builder
        .build_int_compare(IntPredicate::ULT, i, wn, "lt")
        .unwrap();
    builder.build_conditional_branch(lt, lb, ld).unwrap();
    builder.position_at_end(lb);
    let hv = builder
        .build_load(
            f32t,
            qw(
                builder,
                base,
                builder
                    .build_int_add(i32t.const_int(hw as u64, false), i, "hi")
                    .unwrap(),
                "hp",
            ),
            "h",
        )
        .unwrap()
        .into_float_value();
    let bv = builder
        .build_load(
            f32t,
            qw(
                builder,
                base,
                builder
                    .build_int_add(i32t.const_int(bw as u64, false), i, "bi")
                    .unwrap(),
                "bp2",
            ),
            "b",
        )
        .unwrap()
        .into_float_value();
    let pr = builder.build_float_mul(hv, bv, "hb").unwrap();
    let s = builder
        .build_load(f32t, sp, "s")
        .unwrap()
        .into_float_value();
    let s1 = builder.build_float_add(s, pr, "s1").unwrap();
    builder.build_store(sp, s1).unwrap();
    let i1 = builder
        .build_int_add(i, i32t.const_int(1, false), "i1")
        .unwrap();
    builder.build_store(ip, i1).unwrap();
    builder.build_unconditional_branch(lc).unwrap();
    builder.position_at_end(ld);
    let sum = builder
        .build_load(f32t, sp, "sum.v")
        .unwrap()
        .into_float_value();
    let lg = libm_call_f32(module, builder, f32t, "logf", &[sum]);
    // `4.342944819032518f`: the C literal rounded once from its decimal to binary32.
    let kk = f32t.const_float("4.342944819032518".parse::<f32>().expect("an f32 literal") as f64);
    let db0 = builder.build_float_mul(kk, lg, "db0").unwrap();
    let db1 = builder
        .build_float_add(db0, f32t.const_float(100.0), "db1")
        .unwrap();
    let neg = builder
        .build_float_compare(
            inkwell::FloatPredicate::OLT,
            db1,
            f32t.const_float(0.0),
            "neg",
        )
        .unwrap();
    let db = builder
        .build_select(neg, f32t.const_float(0.0), db1, "db")
        .unwrap()
        .into_float_value();
    // queue it (cycle 121: hvcc's sorted list; env nodes are reserved in the capacity, one per env~)
    hv_q_push(module, builder, base, lay, ts, e.target, &[db.into()]);
    let zero = i32t.const_zero();
    let one = i32t.const_int(1, false);
    // shift: buffer[i] = buffer[i + period] for i < n - period; n -= period
    let per = i32t.const_int(e.period as u64, false);
    let rem = builder.build_int_sub(n1, per, "rem").unwrap();
    builder.build_store(ip, zero).unwrap();
    let mc = llctx.append_basic_block(f, "mv.check");
    let mb = llctx.append_basic_block(f, "mv.body");
    let md = llctx.append_basic_block(f, "mv.done");
    builder.build_unconditional_branch(mc).unwrap();
    builder.position_at_end(mc);
    let i = builder
        .build_load(i32t, ip, "m.v")
        .unwrap()
        .into_int_value();
    let lt = builder
        .build_int_compare(IntPredicate::SLT, i, rem, "mlt")
        .unwrap();
    builder.build_conditional_branch(lt, mb, md).unwrap();
    builder.position_at_end(mb);
    let src = builder
        .build_int_add(
            i32t.const_int((bw + e.period as usize) as u64, false),
            i,
            "src",
        )
        .unwrap();
    let dst = builder
        .build_int_add(i32t.const_int(bw as u64, false), i, "dst")
        .unwrap();
    let v = builder
        .build_load(f32t, qw(builder, base, src, "srcp"), "mv")
        .unwrap();
    builder
        .build_store(qw(builder, base, dst, "dstp"), v)
        .unwrap();
    let i1 = builder.build_int_add(i, one, "m1").unwrap();
    builder.build_store(ip, i1).unwrap();
    builder.build_unconditional_branch(mc).unwrap();
    builder.position_at_end(md);
    builder.build_store(np, rem).unwrap();
    builder.build_return(None).unwrap();
    f
}

/// Cycle 54 (B60 step 1): `pdlang_q_send(base, now, hash, delay_ms, atoms, n) -> i32`, the body of
/// the ctx ABI's `pdlang_send_message` (docs/STATE-ABI.md "Host message input"). hvcc's
/// `HeavyContext::sendMessageToReceiver` + the drain at the next process() (quotes [Q1] [Q3] [Q4]):
/// ts = now + (hv_uint32_t)(max(0, delay_ms) * (sr / 1000.0)) in f64; the message is queued
/// with the next insertion number (FIFO behind everything already queued), so it runs at its ts
/// in queue order. Returns 1 (queued; also for a hash with no receiver here: hvcc queues it and
/// drops it at the drain), 0 (a float count 1..=HOST_MAX_FLOATS this receiver was not compiled for,
/// or HOST_NODES host messages already pending: hvcc's full input queue returns false).
fn build_queue_send<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    q: &crate::control::QueuePlan,
    lay: &QLayout,
) -> FunctionValue<'ctx> {
    let llctx = module.get_context();
    let i32t = llctx.i32_type();
    let i64t = llctx.i64_type();
    let f32t = llctx.f32_type();
    let f64t = llctx.f64_type();
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let fty = i32t.fn_type(
        &[
            ptrt.into(),
            i32t.into(),
            i32t.into(),
            f64t.into(),
            ptrt.into(),
            i32t.into(),
        ],
        false,
    );
    let f = module.add_function("pdlang_q_send", fty, Some(Linkage::Internal));
    let base = f.get_nth_param(0).unwrap().into_pointer_value();
    let now = f.get_nth_param(1).unwrap().into_int_value();
    let hash = f.get_nth_param(2).unwrap().into_int_value();
    let ms = f.get_nth_param(3).unwrap().into_float_value();
    let atoms = f.get_nth_param(4).unwrap().into_pointer_value();
    let n = f.get_nth_param(5).unwrap().into_int_value();
    let entry = llctx.append_basic_block(f, "entry");
    builder.position_at_end(entry);
    let m1 = i32t.const_int(u32::MAX as u64, false);
    let one = i32t.const_int(1, false);
    let zero = i32t.const_zero();
    let mut t = m1;
    let mut known = llctx.bool_type().const_zero();
    for (k, tg) in q.targets.iter().enumerate() {
        if let Some(h) = tg.host {
            let hh = builder
                .build_int_compare(
                    IntPredicate::EQ,
                    hash,
                    i32t.const_int(h as u64, false),
                    "hh",
                )
                .unwrap();
            let nn = builder
                .build_int_compare(
                    IntPredicate::EQ,
                    n,
                    i32t.const_int(tg.npay as u64, false),
                    "nn",
                )
                .unwrap();
            let both = builder.build_and(hh, nn, "hit").unwrap();
            t = builder
                .build_select(both, i32t.const_int(k as u64, false), t, "t")
                .unwrap()
                .into_int_value();
            known = builder.build_or(known, hh, "known").unwrap();
        }
    }
    // Cycle 94 (B102): a receive hvcc addresses by hash (it has an in-patch sender) that this plan could not make a host target:
    // its hash is KNOWN, so the answer is 0 (not delivered), not the 1 of a hash nothing receives.
    for (_, name, _) in &q.no_host_input {
        let hh = builder
            .build_int_compare(
                IntPredicate::EQ,
                hash,
                i32t.const_int(crate::control::hv_hash_str(name) as u64, false),
                "hr",
            )
            .unwrap();
        known = builder.build_or(known, hh, "known").unwrap();
    }
    let bnone = llctx.append_basic_block(f, "none");
    let bhave = llctx.append_basic_block(f, "have");
    let bfull = llctx.append_basic_block(f, "full");
    let bfind = llctx.append_basic_block(f, "find");
    let isnone = builder
        .build_int_compare(IntPredicate::EQ, t, m1, "isnone")
        .unwrap();
    builder
        .build_conditional_branch(isnone, bnone, bhave)
        .unwrap();
    builder.position_at_end(bnone);
    let r = builder.build_select(known, zero, one, "r").unwrap();
    builder.build_return(Some(&r)).unwrap();
    builder.position_at_end(bhave);
    let hcp = qwc(builder, base, lay.hcnt, "hcp");
    let hc = builder
        .build_load(i32t, hcp, "hc")
        .unwrap()
        .into_int_value();
    let full = builder
        .build_int_compare(
            IntPredicate::UGE,
            hc,
            i32t.const_int(q.host_nodes as u64, false),
            "isfull",
        )
        .unwrap();
    builder
        .build_conditional_branch(full, bfull, bfind)
        .unwrap();
    builder.position_at_end(bfull);
    builder.build_return(Some(&zero)).unwrap();
    // The first free node (one exists: host_nodes are reserved in the capacity). Cycle 121: pd mode only; hvcc
    // mode takes the free list's head in `pdlang_q_ins` once `ts` is known (below).
    builder.position_at_end(bfind);
    let plist = pdq_list(q);
    let pdk = if q.pd && !plist {
        let kp = builder.build_alloca(i32t, "k").unwrap();
        builder.build_store(kp, zero).unwrap();
        let bloop = llctx.append_basic_block(f, "loop");
        let bnext = llctx.append_basic_block(f, "next");
        let bgot = llctx.append_basic_block(f, "got");
        builder.build_unconditional_branch(bloop).unwrap();
        builder.position_at_end(bloop);
        let k = builder
            .build_load(i32t, kp, "k.v")
            .unwrap()
            .into_int_value();
        let tgi = builder
            .build_int_add(i32t.const_int(lay.tg as u64, false), k, "tgi")
            .unwrap();
        let tgv = builder
            .build_load(i32t, qw(builder, base, tgi, "tgp"), "tg")
            .unwrap()
            .into_int_value();
        let free = builder
            .build_int_compare(IntPredicate::SLT, tgv, zero, "free")
            .unwrap();
        builder.build_conditional_branch(free, bgot, bnext).unwrap();
        builder.position_at_end(bnext);
        let k1 = builder.build_int_add(k, one, "k1").unwrap();
        builder.build_store(kp, k1).unwrap();
        builder.build_unconditional_branch(bloop).unwrap();
        builder.position_at_end(bgot);
        Some((k, tgi))
    } else {
        None
    };
    // ts = now + (hv_uint32_t)(hv_max_d(0.0, ms) * (sr / 1000.0))
    let lo = builder
        .build_load(i32t, qwc(builder, base, lay.sr64, "srlop"), "srlo")
        .unwrap()
        .into_int_value();
    let hi = builder
        .build_load(i32t, qwc(builder, base, lay.sr64 + 1, "srhip"), "srhi")
        .unwrap()
        .into_int_value();
    let lo64 = builder.build_int_z_extend(lo, i64t, "lo64").unwrap();
    let hi64 = builder.build_int_z_extend(hi, i64t, "hi64").unwrap();
    let hish = builder
        .build_left_shift(hi64, i64t.const_int(32, false), "hish")
        .unwrap();
    let bits = builder.build_or(hish, lo64, "srbits").unwrap();
    let sr = builder
        .build_bit_cast(bits, f64t, "sr")
        .unwrap()
        .into_float_value();
    let gt0 = builder
        .build_float_compare(
            inkwell::FloatPredicate::OGT,
            f64t.const_float(0.0),
            ms,
            "gt0",
        )
        .unwrap();
    let msc = builder
        .build_select(gt0, f64t.const_float(0.0), ms, "msc")
        .unwrap()
        .into_float_value();
    let per = builder
        .build_float_div(sr, f64t.const_float(1000.0), "per")
        .unwrap();
    let smp = builder.build_float_mul(msc, per, "smp").unwrap();
    let ds = builder
        .build_float_to_unsigned_int(smp, i32t, "ds")
        .unwrap();
    let ts = builder.build_int_add(now, ds, "ts").unwrap();
    let st = |w: IntValue<'ctx>, v: IntValue<'ctx>, nm: &str| {
        builder.build_store(qw(builder, base, w, nm), v).unwrap();
    };
    let (k, tgi) = match pdk {
        Some(kt) => kt,
        None => {
            // Cycle 121 (hvcc mode): a direct sorted insert (docs/STATE-ABI.md 'Host message input'). Cycle 122:
            // pd mode's list the same, at Pd's time `A + 14112 * ms`.
            let k = if plist {
                let a = q_pd_now(builder, base, lay);
                let d = builder
                    .build_float_mul(
                        msc,
                        f64t.const_float(crate::control::PD_UNITS_PER_MS),
                        "hpd",
                    )
                    .unwrap();
                let s = builder.build_float_add(a, d, "hps").unwrap();
                pd_q_ins(module, builder, base, s)
            } else {
                hv_q_ins(module, builder, base, ts)
            };
            let tgi = builder
                .build_int_add(i32t.const_int(lay.tg as u64, false), k, "tgi")
                .unwrap();
            (k, tgi)
        }
    };
    let off = |w: usize, nm: &str| {
        builder
            .build_int_add(i32t.const_int(w as u64, false), k, nm)
            .unwrap()
    };
    if q.pd && !plist {
        let seqp = qwc(builder, base, QW_SEQ, "seqp");
        let seq = builder
            .build_load(i32t, seqp, "seq")
            .unwrap()
            .into_int_value();
        st(off(lay.sq, "sqi"), seq, "sqp");
        builder
            .build_store(seqp, builder.build_int_add(seq, one, "seq1").unwrap())
            .unwrap();
    }
    st(tgi, t, "tgp2");
    // the payload: n (<= HOST_MAX_FLOATS, matched above) floats
    let pbase = builder
        .build_int_add(
            i32t.const_int(lay.pay as u64, false),
            builder
                .build_int_mul(k, i32t.const_int(lay.p as u64, false), "pm")
                .unwrap(),
            "pb",
        )
        .unwrap();
    for j in 0..crate::control::HOST_MAX_FLOATS {
        let bst = llctx.append_basic_block(f, "pst");
        let bsk = llctx.append_basic_block(f, "psk");
        let inn = builder
            .build_int_compare(IntPredicate::ULT, i32t.const_int(j as u64, false), n, "inn")
            .unwrap();
        builder.build_conditional_branch(inn, bst, bsk).unwrap();
        builder.position_at_end(bst);
        // SAFETY: j < n, the host's array of n floats.
        let ap = unsafe {
            builder.build_in_bounds_gep(f32t, atoms, &[i32t.const_int(j as u64, false)], "ap")
        }
        .unwrap();
        let av = builder.build_load(f32t, ap, "av").unwrap();
        let pj = builder
            .build_int_add(pbase, i32t.const_int(j as u64, false), "pj")
            .unwrap();
        builder
            .build_store(qw(builder, base, pj, "pjp"), av)
            .unwrap();
        builder.build_unconditional_branch(bsk).unwrap();
        builder.position_at_end(bsk);
    }
    if q.pd && !plist {
        // Cycle 106 (pd mode): Pd's time between ticks is the last tick end `A`; the delay as `clock_delay`'s
        // `14112 * ms` in f64 (no truncation). Where Pd applies a host message is not measured (DESIGN-pd-ticks 5).
        let a = q_pd_now(builder, base, lay);
        let d = builder
            .build_float_mul(
                msc,
                f64t.const_float(crate::control::PD_UNITS_PER_MS),
                "hpd",
            )
            .unwrap();
        let s = builder.build_float_add(a, d, "hps").unwrap();
        q_pd_set_time(builder, base, lay, k, s);
        pd_hwm_bump(builder, base, lay, k);
    }
    // (hvcc mode: `pdlang_q_ins` lowered q_min)
    builder
        .build_store(hcp, builder.build_int_add(hc, one, "hc1").unwrap())
        .unwrap();
    builder.build_return(Some(&one)).unwrap();
    f
}

/// Per sample, before the sample: `if (q_min <= now) pdlang_q_run(base, ctx, now)`.
pub(super) fn emit_queue_delivery<'ctx>(
    ctx: &'ctx Context,
    builder: &Builder<'ctx>,
    func: FunctionValue<'ctx>,
    q: &QueueRt<'ctx>,
    now_v: IntValue<'ctx>,
) {
    let i32t = ctx.i32_type();
    if let Some(pdw) = q.pd {
        emit_queue_delivery_pd(ctx, builder, func, q, pdw, now_v);
        return;
    }
    let qmin = builder
        .build_load(i32t, qwc(builder, q.base, QW_MIN, "q.minp"), "q.min")
        .unwrap()
        .into_int_value();
    let due = builder
        .build_int_compare(IntPredicate::ULE, qmin, now_v, "q.due")
        .unwrap();
    let bgo = ctx.append_basic_block(func, "q.go");
    let bdone = ctx.append_basic_block(func, "q.done");
    builder.build_conditional_branch(due, bgo, bdone).unwrap();
    builder.position_at_end(bgo);
    builder
        .build_call(
            q.run,
            &[q.base.into(), q.print_ctx.into(), now_v.into()],
            "",
        )
        .unwrap();
    builder.build_unconditional_branch(bdone).unwrap();
    builder.position_at_end(bdone);
}

/// Cycle 106 (pd mode, docs/DESIGN-pd-ticks.md rule T): per sample, before the sample: at a tick start (`now & 63 ==
/// 0`) `A += TPT` and, when `pmin < A`, `pdlang_q_run(base, ctx, now)` (which pops every node with `s < A`). At every
/// other sample nothing is delivered. `pdw` is [`QLayout::pd`].
fn emit_queue_delivery_pd<'ctx>(
    ctx: &'ctx Context,
    builder: &Builder<'ctx>,
    func: FunctionValue<'ctx>,
    q: &QueueRt<'ctx>,
    pdw: usize,
    now_v: IntValue<'ctx>,
) {
    let i32t = ctx.i32_type();
    let low = builder
        .build_and(now_v, i32t.const_int(63, false), "q.tk")
        .unwrap();
    let tick = builder
        .build_int_compare(IntPredicate::EQ, low, i32t.const_zero(), "q.tick")
        .unwrap();
    let btick = ctx.append_basic_block(func, "q.ptick");
    let bgo = ctx.append_basic_block(func, "q.go");
    let bdone = ctx.append_basic_block(func, "q.done");
    builder
        .build_conditional_branch(tick, btick, bdone)
        .unwrap();
    builder.position_at_end(btick);
    let ap = qwc(builder, q.base, pdw + QP_A, "q.pap");
    let a = load_f64(builder, ap, "q.pa");
    let tpt = load_f64(
        builder,
        qwc(builder, q.base, pdw + QP_TPT, "q.ptptp"),
        "q.ptpt",
    );
    let a1 = builder.build_float_add(a, tpt, "q.pa1").unwrap();
    store_f64(builder, ap, a1);
    let m = load_f64(
        builder,
        qwc(builder, q.base, pdw + QP_MIN, "q.pminp"),
        "q.pmin",
    );
    let due = builder
        .build_float_compare(inkwell::FloatPredicate::OLT, m, a1, "q.pdue")
        .unwrap();
    builder.build_conditional_branch(due, bgo, bdone).unwrap();
    builder.position_at_end(bgo);
    builder
        .build_call(
            q.run,
            &[q.base.into(), q.print_ctx.into(), now_v.into()],
            "",
        )
        .unwrap();
    builder.build_unconditional_branch(bdone).unwrap();
    builder.position_at_end(bdone);
}
