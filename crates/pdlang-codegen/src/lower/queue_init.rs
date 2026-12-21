//! The run-time queue's ctx layout, init, `env~` / `snapshot~` kernels and the host send.

use super::{
    build_fp_binop_intrinsic, build_queue_fns, counted_loop, libm_call_f32, load_f64,
    ms2samples_ir, pd_pool_reset, store_f64, AddressSpace, BasicTypeEnum, Builder, Context,
    FloatValue, FunctionValue, IntPredicate, IntValue, Linkage, Module, PointerValue, SendRecvPlan,
    StateAlloc,
};
use inkwell::values::{BasicValue, BasicValueEnum};
use pdlang_control::control::CellId;
use pdlang_front::ids::NodeId;

// ===========================================================================
// The run-time control queue
// (control::QueuePlan; docs/STATE-ABI.md 4r, docs/DESIGN-control-runtime.md
// section 14). One contiguous block of 4-byte words in ctx (an entry alloca in the
// render ABI), internal functions `pdlang_q_run` (the per-sample head dispatch) and
// `pdlang_q_t<k>` (one per dispatch target), all taking the block's base pointer,
// so both ABIs share one body. Emitted ONLY for a patch with a queue plan.
// ===========================================================================

/// A run-time table ([`pdlang_control::control::QueuePlan::mtabs`]) of [`super::BLOCK_MIN_WORDS`] or more points
/// whose points are their own ctx block (docs/DESIGN-memory.md 2.1, the table class), not words of the queue block.
#[derive(Clone, Debug)]
pub(super) struct MtBlock {
    /// The table's name (the plan's `mtabs` key).
    pub(super) name: String,
    /// The plan's first cell of its points ([`QLayout::cw`] skips its `len` cells).
    pub(super) cell: CellId,
    /// Its points.
    pub(super) len: u32,
    /// The queue-block word of the block's base-pointer word (two words, `align 4`, docs/DESIGN-memory.md 2.3):
    /// `pdlang_init_blocks` stores the block's base there, the queue functions load it.
    pub(super) ptr: usize,
}

/// Is `name` a table that a host-loaded `soundfiler read -resize` of the plan sizes ([`QueuePlan::host_loads`])?
///
/// [`QueuePlan::host_loads`]: pdlang_control::control::QueuePlan::host_loads
fn host_resized(q: &pdlang_control::control::QueuePlan, name: &str) -> bool {
    q.host_loads
        .iter()
        .any(|h| h.read.resize && h.read.tables.iter().any(|t| t == name))
}

/// The host import of a host-loaded `soundfiler read` (docs/STATE-ABI.md "Sound files"), declared on first use:
/// `int32_t pdlang_host_load(void *ctx, const char *dir, const char *name, uint32_t skip, uint32_t max_frames,
/// int32_t ntables, pdlang_table_buf *tables, pdlang_load_result *result)`. The host defines it, so
/// `--symbol-prefix` never prefixes it.
pub(super) const HOST_LOAD_FN: &str = "pdlang_host_load";

/// `pdlang_init`'s calls of [`HOST_LOAD_FN`], one per [`QueuePlan::host_loads`] entry in the load cascade's order,
/// after every cell is set: the tables (a fixed-size table's points and capacity; a `-resize` table's NULL, the host
/// allocates), then the result into the read's cells (the return value, frames, rate, header size, channels, bytes
/// per sample, big-endian flag, each an f32). A `-resize` table whose read returns 0 takes the host's buffer: its
/// base-pointer word and its length cell (the table's readers load both). A failed read leaves it as it was, except
/// that a read whose header was read (an empty file) sets its length cells to 1, as Pd's resize to 1 point.
///
/// [`QueuePlan::host_loads`]: pdlang_control::control::QueuePlan::host_loads
fn build_host_loads<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    lay: &QLayout,
    q: &pdlang_control::control::QueuePlan,
    ctx: PointerValue<'ctx>,
    mtab_blocks: &[(String, PointerValue<'ctx>)],
) {
    if q.host_loads.is_empty() {
        return;
    }
    let llctx = module.get_context();
    let (i32t, f32t) = (llctx.i32_type(), llctx.f32_type());
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let buf_ty = llctx.struct_type(&[ptrt.into(), i32t.into()], false);
    let res_ty = llctx.struct_type(
        &[
            i32t.into(),
            f32t.into(),
            i32t.into(),
            i32t.into(),
            i32t.into(),
            i32t.into(),
        ],
        false,
    );
    let f = module.get_function(HOST_LOAD_FN).unwrap_or_else(|| {
        let ty = i32t.fn_type(
            &[
                ptrt.into(),
                ptrt.into(),
                ptrt.into(),
                i32t.into(),
                i32t.into(),
                i32t.into(),
                ptrt.into(),
                ptrt.into(),
            ],
            false,
        );
        module.add_function(HOST_LOAD_FN, ty, Some(Linkage::External))
    });
    let cell_ptr = |c: u32, nm: &str| qwc(builder, base, lay.cw(c as usize), nm);
    for (k, h) in q.host_loads.iter().enumerate() {
        let nt = h.read.tables.len() as u32;
        let tabs_ty = buf_ty.array_type(nt.max(1));
        // Static slots in the function's entry block, wherever the builder is.
        let tabs = super::entry_alloca(builder, tabs_ty, &format!("hl{}.tabs", k));
        let res = super::entry_alloca(builder, res_ty, &format!("hl{}.res", k));
        // Where each table's points are now: its block (a moved table) or its queue cells.
        let mut slots: Vec<(Option<&MtBlock>, PointerValue<'ctx>, u32)> = Vec::new();
        for (i, t) in h.read.tables.iter().enumerate() {
            let (_, cell, len) = q
                .mtabs
                .iter()
                .find(|(n, _, _)| n == t)
                .expect("a host-loaded table is a run-time table");
            let m = lay.mt.iter().find(|m| m.name == *t);
            let pts = match m {
                Some(m) => {
                    mtab_blocks
                        .iter()
                        .find(|(n, _)| *n == m.name)
                        .expect("a block per moved table")
                        .1
                }
                None => cell_ptr(*cell, &format!("hl{}.pts", k)),
            };
            slots.push((m, pts, *len));
            let ep = unsafe {
                builder.build_in_bounds_gep(
                    tabs_ty,
                    tabs,
                    &[i32t.const_zero(), i32t.const_int(i as u64, false)],
                    &format!("hl{}.t", k),
                )
            }
            .unwrap();
            let dp = builder.build_struct_gep(buf_ty, ep, 0, "hl.data").unwrap();
            let cp = builder.build_struct_gep(buf_ty, ep, 1, "hl.cap").unwrap();
            if h.read.resize {
                builder.build_store(dp, ptrt.const_null()).unwrap();
                builder.build_store(cp, i32t.const_zero()).unwrap();
            } else {
                builder.build_store(dp, pts).unwrap();
                builder
                    .build_store(cp, i32t.const_int(*len as u64, false))
                    .unwrap();
            }
        }
        let dir = builder
            .build_global_string_ptr(&h.read.dir, &format!("pdlang_hl{}_dir", k))
            .unwrap();
        let name = builder
            .build_global_string_ptr(&h.read.file, &format!("pdlang_hl{}_name", k))
            .unwrap();
        let ret = builder
            .build_call(
                f,
                &[
                    ctx.into(),
                    dir.as_pointer_value().into(),
                    name.as_pointer_value().into(),
                    i32t.const_int(h.read.skip as u64, false).into(),
                    i32t.const_int(h.read.max_frames as u64, false).into(),
                    i32t.const_int(nt as u64, false).into(),
                    tabs.into(),
                    res.into(),
                ],
                &format!("hl{}.ret", k),
            )
            .unwrap()
            .try_as_basic_value()
            .basic()
            .expect("an i32")
            .into_int_value();
        let to_f = |v: IntValue<'ctx>, unsigned: bool, nm: &str| {
            if unsigned {
                builder.build_unsigned_int_to_float(v, f32t, nm).unwrap()
            } else {
                builder.build_signed_int_to_float(v, f32t, nm).unwrap()
            }
        };
        builder
            .build_store(cell_ptr(h.cell.get(), "hl.c0"), to_f(ret, false, "hl.retf"))
            .unwrap();
        for j in 0..6u32 {
            let p = builder.build_struct_gep(res_ty, res, j, "hl.rp").unwrap();
            let v = if j == 1 {
                builder
                    .build_load(f32t, p, "hl.sr")
                    .unwrap()
                    .into_float_value()
            } else {
                let x = builder
                    .build_load(i32t, p, "hl.r")
                    .unwrap()
                    .into_int_value();
                to_f(x, j == 0, "hl.rf")
            };
            builder
                .build_store(cell_ptr(h.cell.get() + 1 + j, "hl.c"), v)
                .unwrap();
        }
        if !h.read.resize {
            continue;
        }
        // A `-resize` read that wrote its tables: each takes the host's buffer and length.
        let func = builder
            .get_insert_block()
            .and_then(|bb| bb.get_parent())
            .expect("pdlang_init");
        let ok = builder
            .build_int_compare(IntPredicate::EQ, ret, i32t.const_zero(), "hl.ok")
            .unwrap();
        let bset = llctx.append_basic_block(func, &format!("hl{}.set", k));
        let bfail = llctx.append_basic_block(func, &format!("hl{}.fail", k));
        let bone = llctx.append_basic_block(func, &format!("hl{}.one", k));
        let bend = llctx.append_basic_block(func, &format!("hl{}.end", k));
        builder.build_conditional_branch(ok, bset, bfail).unwrap();
        // A failed read whose header was read (channels != 0) is an empty file, for which Pd resizes each
        // table to 1 point (`garray_resize_long` clamps 0 to 1) and keeps its point 0: the length cells become 1,
        // the points stay where they are. A failed host allocation reads the same here (Pd keeps the old size).
        builder.position_at_end(bfail);
        let chp = builder.build_struct_gep(res_ty, res, 3, "hl.chp").unwrap();
        let ch = builder
            .build_load(i32t, chp, "hl.ch")
            .unwrap()
            .into_int_value();
        let hdr = builder
            .build_int_compare(IntPredicate::NE, ch, i32t.const_zero(), "hl.hdr")
            .unwrap();
        builder.build_conditional_branch(hdr, bone, bend).unwrap();
        builder.position_at_end(bone);
        for t in &h.read.tables {
            let key = pdlang_control::control::pd_mtab_len_key(t);
            let (_, lc, _) = q
                .mtabs
                .iter()
                .find(|(n, _, _)| *n == key)
                .expect("a -resize table's length cell");
            builder
                .build_store(cell_ptr(*lc, "hl.len1"), f32t.const_float(1.0))
                .unwrap();
        }
        builder.build_unconditional_branch(bend).unwrap();
        builder.position_at_end(bset);
        for (i, (m, _, _)) in slots.iter().enumerate() {
            let m = m.expect("a -resize table is a block of its own");
            let ep = unsafe {
                builder.build_in_bounds_gep(
                    tabs_ty,
                    tabs,
                    &[i32t.const_zero(), i32t.const_int(i as u64, false)],
                    "hl.t",
                )
            }
            .unwrap();
            let dp = builder.build_struct_gep(buf_ty, ep, 0, "hl.data").unwrap();
            let cp = builder.build_struct_gep(buf_ty, ep, 1, "hl.cap").unwrap();
            let d = builder.build_load(ptrt, dp, "hl.d").unwrap();
            let st = builder
                .build_store(qwc(builder, base, m.ptr, "hl.pw"), d)
                .unwrap();
            st.set_alignment(4).unwrap();
            let c = builder
                .build_load(i32t, cp, "hl.n")
                .unwrap()
                .into_int_value();
            let key = pdlang_control::control::pd_mtab_len_key(&m.name);
            let (_, lc, _) = q
                .mtabs
                .iter()
                .find(|(n, _, _)| *n == key)
                .expect("a -resize table's length cell");
            builder
                .build_store(cell_ptr(*lc, "hl.len"), to_f(c, true, "hl.nf"))
                .unwrap();
        }
        builder.build_unconditional_branch(bend).unwrap();
        builder.position_at_end(bend);
    }
}

/// Is `name` a table host-loaded reads of the plan write, holding zeros at load? Its points block is cleared by a
/// loop in `pdlang_init` (one store per point would make the function as long as the table).
fn host_zero_table(
    q: &pdlang_control::control::QueuePlan,
    name: &str,
    cell: CellId,
    len: u32,
) -> bool {
    q.host_loads
        .iter()
        .any(|h| h.read.tables.iter().any(|t| t == name))
        && q.cells[cell.index()..(cell.get() + len) as usize]
            .iter()
            .all(|v| v.to_bits() == 0)
}

/// The slot-name prefix of a run-time table's points block (`mtab_<table name>`), which the block table names
/// `table <table name>`.
pub(super) const MTAB_SLOT: &str = "mtab_";

/// Word offsets of the queue block (docs/STATE-ABI.md 4r).
#[derive(Clone, Debug)]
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
    /// `q_hcnt` (pending host messages), only with host targets (else == words).
    pub(super) hcnt: usize,
    /// The first word of the env~ region (== the word count without env~; empty without
    /// env~): per env~ in plan order `n` (i32), then `window` hanning weights, then `2 * window` buffer.
    env: usize,
    /// pd mode, `QueuePlan::pd`: the first of the eight pd words, four f64 at `align 4`: the least
    /// pending Pd time `pmin` (+inf = none), the dispatching node's Pd time `cur`, Pd's tick end `A` and `TPT`.
    /// In pd mode the `ts` region holds one f64 per node (two words), the `ds` words a delay's f32 ms and the `msk`
    /// words each constant's f32 ms. Equal to `words` in hvcc mode (no pd words).
    pub(super) pd: usize,
    /// Every mode: the head of the free list (hvcc's
    /// `HvMessageQueue` pool): the last word in hvcc mode, word 0 ([`QW_MIN`], which `pmin` replaces) in pd mode.
    /// Word [`QW_HEAD`] is the head of the time-sorted pending list and the `sq` region holds each node's next
    /// index (-1 = none) in whichever list holds it.
    pub(super) fr: usize,
    /// pd mode: the last node `pdlang_q_ins` linked in while it is still pending (-1 =
    /// none), the scratch word `dummy`; equal to `words` in hvcc mode.
    pub(super) hint: usize,
    /// libpd / pdlang mode: the first word of the delay pools' used-slot bitmaps ([`um_word`]); equal to `words`
    /// in hvcc mode (no bitmaps).
    pub(super) um: usize,
    /// libpd / pdlang mode: the first of the `n` node words that each hold the pool slot its node was scheduled
    /// into ([`super::pd_pool_release`]); equal to `words` in hvcc mode and without a delay.
    pub(super) ns: usize,
    /// libpd / pdlang mode with a [`QDelay::newest_first`] delay: the schedule counter (u32, the next schedule
    /// number), then per such delay in delay order one word per slot, the schedule number of the slot's node
    /// ([`fq_word`]); equal to `words` without one.
    ///
    /// [`QDelay::newest_first`]: pdlang_control::control::QDelay::newest_first
    pub(super) fq: usize,
    /// libpd / pdlang mode with a delay: the bitmaps and the node -> slot words exist.
    pub(super) pooled: bool,
    pub(super) words: usize,
    /// [`pdlang_control::control::QueuePlan::sclock`]: pdlang mode's sample clock rule; `None` in
    /// hvcc and libpd mode (see [`qt_ty`]).
    pub(super) sc: Option<pdlang_control::control::SClock>,
    /// The run-time tables that are their own ctx block (ctx ABI only; empty in the render ABI, whose queue block
    /// holds every cell). Their points are not in the `cells` region and their base-pointer words follow every
    /// other word of the queue block.
    pub(super) mt: Vec<MtBlock>,
}

/// The pd words (see [`QLayout::pd`]).
pub(super) const QP_MIN: usize = 0;
pub(super) const QP_CUR: usize = 2;
pub(super) const QP_A: usize = 4;
pub(super) const QP_TPT: usize = 6;
/// pdlang mode's sample clock only; the pd words grow from 8 to 12: `us` (u32, the clock units per
/// sample), Pd's tick's 32 fraction bits below the unit (u32, `control::SClockTick::frac`; its integer part is the
/// `TPT` slot's i64) and the tick end `A`'s own 32 fraction bits (u32), then a pad word.
pub(super) const QP_US: usize = 8;
pub(super) const QP_TFRAC: usize = 9;
pub(super) const QP_AFRAC: usize = 10;

/// The word offsets (n, hanning, buffer) of env~ `k` in the queue block.
fn env_words(
    q: &pdlang_control::control::QueuePlan,
    lay: &QLayout,
    k: usize,
) -> (usize, usize, usize) {
    let mut w = lay.env;
    for e in &q.envs[..k] {
        w += env_size(q, e);
    }
    (w, w + 1, w + 1 + q.envs[k].window as usize)
}

/// The pd-mode env~ state, word offsets from its first word: `x_phase` (i32), `x_sumbuf`
/// (MAXOVERLAP 32 + 1 floats: Pd's `sump[0] = 0` may store one past the 32, into `x_f`), the tick's 64 input samples,
/// then the Hanning window `x_buf` (window + INITVSTAKEN 64 floats, the tail zero), `d_ctl.c:599-650`.
const PDENV_SUM: usize = 1;
const PDENV_IN: usize = PDENV_SUM + 33;
const PDENV_HAN: usize = PDENV_IN + 64;

/// The words of one env~'s state (hvcc mode: n, window weights, 2 * window buffer; pd mode: above).
fn env_size(q: &pdlang_control::control::QueuePlan, e: &pdlang_control::control::QEnv) -> usize {
    if q.pd {
        PDENV_HAN + e.window as usize + 64
    } else {
        1 + 3 * e.window as usize
    }
}

/// The word of slot `s` of delay `d`'s pool (pools in delay order, [`QDelay::slots`] each).
///
/// [`QDelay::slots`]: pdlang_control::control::QDelay::slots
pub(super) fn sl_word(
    lay: &QLayout,
    q: &pdlang_control::control::QueuePlan,
    d: usize,
    s: usize,
) -> usize {
    debug_assert!(s < q.delays[d].slots as usize);
    lay.sl + pdlang_control::control::delay_slot_base(&q.delays, d) + s
}

/// The words of a pd-mode pool's used-slot bitmap: one bit per slot, 32 per word.
pub(super) fn pool_um_words(slots: u32) -> usize {
    (slots as usize).div_ceil(32)
}

/// The first word of delay `d`'s used-slot bitmap (libpd / pdlang mode; bitmaps in delay order): bit `s % 32` of
/// word `s / 32` is set while slot `s` holds a pending node, and the bits past the last slot are always set, so a
/// word with a clear bit always names a free slot.
pub(super) fn um_word(lay: &QLayout, q: &pdlang_control::control::QueuePlan, d: usize) -> usize {
    debug_assert!(q.pd);
    lay.um
        + q.delays[..d]
            .iter()
            .map(|x| pool_um_words(x.slots))
            .sum::<usize>()
}

/// The word of slot `s`'s schedule number in newest-first delay `d`'s pool (libpd / pdlang mode,
/// [`QDelay::newest_first`]; pools in delay order after the counter word [`QLayout::fq`]): set to the counter when a
/// schedule takes the slot, read only while the slot is used.
///
/// [`QDelay::newest_first`]: pdlang_control::control::QDelay::newest_first
pub(super) fn fq_word(
    lay: &QLayout,
    q: &pdlang_control::control::QueuePlan,
    d: usize,
    s: usize,
) -> usize {
    debug_assert!(q.pd && q.delays[d].newest_first && s < q.delays[d].slots as usize);
    lay.fq
        + 1
        + q.delays[..d]
            .iter()
            .filter(|x| x.newest_first)
            .map(|x| x.slots as usize)
            .sum::<usize>()
        + s
}

pub(super) const QW_MIN: usize = 0;
/// Every mode: the head of the sorted pending list (-1 = empty).
pub(super) const QW_HEAD: usize = 1;

impl QLayout {
    /// The layout of `q`'s queue block. With `split` (the ctx ABI) each run-time table of
    /// [`super::BLOCK_MIN_WORDS`] or more points leaves the `cells` region for a block of its own ([`MtBlock`]),
    /// its base-pointer word appended to the queue block; without one the layout is unchanged.
    pub(super) fn of(q: &pdlang_control::control::QueuePlan, nmsk: usize, split: bool) -> QLayout {
        let n = q.capacity as usize;
        let p = q.max_pay as usize;
        let d = q.delays.len();
        let ts = 2;
        // pd mode holds an f64 Pd time per node (two words).
        let sq = ts + if q.pd { 2 * n } else { n };
        let tg = sq + n;
        let pay = tg + n;
        let ds = pay + n * p;
        let sl = ds + d;
        // Every delay's pool, in delay order (8 slots each in hvcc mode).
        let msk = sl + pdlang_control::control::delay_slot_base(&q.delays, d);
        let cells = msk + nmsk;
        // The run-time tables that are their own block (docs/DESIGN-memory.md 2.1's 1 KB rule), and every table a
        // host-loaded `-resize` read sizes: `pdlang_init` points its base-pointer word at the host's buffer.
        let mut mt: Vec<MtBlock> = if split {
            q.mtabs
                .iter()
                .filter(|(name, _, n)| {
                    *n as usize >= super::BLOCK_MIN_WORDS || host_resized(q, name)
                })
                .map(|(name, c, n)| MtBlock {
                    name: name.clone(),
                    cell: CellId::new(*c),
                    len: *n,
                    ptr: 0,
                })
                .collect()
        } else {
            Vec::new()
        };
        let moved: usize = mt.iter().map(|m| m.len as usize).sum();
        let sr = cells + q.cells.len() - moved;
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
        // pdlang mode's sample clock takes 4 more pd words (QP_US, QP_TFRAC, QP_AFRAC, a pad).
        let words = if q.pd && q.sclock {
            pd + 12
        } else if q.pd {
            pd + 8
        } else {
            words
        };
        let fr = words;
        // pd mode keeps the block's size: the free head takes word 0 (`q_min`, unused there: `pmin`
        // replaces it) and the hint the scratch word (no branchless cancel left to sink).
        let (fr, words) = if q.pd { (QW_MIN, words) } else { (fr, fr + 1) };
        let hint = if q.pd { dummy } else { words };
        // pd modes: the pools' used-slot bitmaps, then the node -> slot words (none without a delay).
        let pooled = q.pd && !q.delays.is_empty();
        let (um, ns, words) = if pooled {
            let nu: usize = q.delays.iter().map(|x| pool_um_words(x.slots)).sum();
            (words, words + nu, words + nu + n)
        } else {
            (words, words, words)
        };
        // pd modes: the schedule counter and the newest-first pools' schedule numbers (none without such a pool).
        let nfq: usize = q
            .delays
            .iter()
            .filter(|x| x.newest_first)
            .map(|x| x.slots as usize)
            .sum();
        let (fq, words) = if q.pd && nfq > 0 {
            (words, words + 1 + nfq)
        } else {
            (words, words)
        };
        // Each moved table's base-pointer word: two words (a pointer on every target) after every other word.
        let mut words = words;
        for m in mt.iter_mut() {
            m.ptr = words;
            words += 2;
        }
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
            um,
            ns,
            fq,
            pooled,
            words,
            sc: (q.pd && q.sclock).then(pdlang_control::control::sclock_rule),
            mt,
        }
    }

    /// The queue-block word of the plan's cell `c` (a cell outside every moved table's points): `cells + c`, less
    /// the points of each moved table before it ([`MtBlock`]).
    pub(super) fn cw(&self, c: usize) -> usize {
        let mut w = self.cells + c;
        for m in &self.mt {
            let (a, n) = (m.cell.index(), m.len as usize);
            debug_assert!(
                c < a || c >= a + n,
                "cell {} is a point of moved table {}",
                c,
                m.name
            );
            if a < c {
                w -= n;
            }
        }
        w
    }

    /// The moved table whose points hold the plan's cell `c`, if any.
    pub(super) fn mt_of(&self, c: u32) -> Option<&MtBlock> {
        self.mt
            .iter()
            .find(|m| m.cell <= CellId::new(c) && c < m.cell.get() + m.len)
    }
}

/// The base and first word of the run of cells from the plan's cell `run` (a run-time table's points, a text's
/// cells): a moved table's block base, loaded from its base-pointer word in the queue block `base`, and the run's
/// word in that block; else `base` and the run's queue-block word ([`QLayout::cw`]). Point `i` of the run is word
/// `first + i` from the returned base.
pub(super) fn q_run<'ctx>(
    b: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    lay: &QLayout,
    run: u32,
    nm: &str,
) -> (PointerValue<'ctx>, usize) {
    match lay.mt_of(run) {
        Some(m) => {
            let ptrt = base
                .get_type()
                .get_context()
                .ptr_type(AddressSpace::default());
            let v = b.build_load(ptrt, qwc(b, base, m.ptr, nm), nm).unwrap();
            v.as_instruction_value()
                .expect("a load")
                .set_alignment(4)
                .unwrap();
            (v.into_pointer_value(), (run - m.cell.get()) as usize)
        }
        None => (base, lay.cw(run as usize)),
    }
}

/// pdlang mode's sample clock, [`pdlang_control::control::SClock`]: with [`QLayout::sc`] the four
/// pd times (`pmin`, `cur`, `A`; each node's `s`) are i64 counts of clock units in the same two words (`align 4`), and
/// the `TPT` slot's first word holds `per = (float)sr / 1000` (f32) instead of Pd's tick length (the i64
/// integer part of Pd's tick in clock units, with [`QP_US`], [`QP_TFRAC`], [`QP_AFRAC`] after it). Without it they are
/// Pd's f64 times. `qt_*` build either form.
pub(super) fn qt_ty<'ctx>(
    llctx: inkwell::context::ContextRef<'ctx>,
    lay: &QLayout,
) -> BasicTypeEnum<'ctx> {
    if lay.sc.is_some() {
        llctx.i64_type().into()
    } else {
        llctx.f64_type().into()
    }
}

/// An `align 4` load of a pd time (see [`qt_ty`]).
pub(super) fn qt_load<'ctx>(
    b: &Builder<'ctx>,
    p: PointerValue<'ctx>,
    lay: &QLayout,
    nm: &str,
) -> BasicValueEnum<'ctx> {
    if lay.sc.is_none() {
        return load_f64(b, p, nm).into();
    }
    let i64t = p.get_type().get_context().i64_type();
    let v = b.build_load(i64t, p, nm).unwrap();
    v.as_instruction_value()
        .expect("a load")
        .set_alignment(4)
        .unwrap();
    v
}

/// An `align 4` store of a pd time.
pub(super) fn qt_store<'ctx>(b: &Builder<'ctx>, p: PointerValue<'ctx>, v: BasicValueEnum<'ctx>) {
    b.build_store(p, v).unwrap().set_alignment(4).unwrap();
}

/// `x < y` (`lt`) or `x <= y` of two pd times (f64: ordered; i64: signed).
pub(super) fn qt_cmp<'ctx>(
    b: &Builder<'ctx>,
    lt: bool,
    x: BasicValueEnum<'ctx>,
    y: BasicValueEnum<'ctx>,
    nm: &str,
) -> IntValue<'ctx> {
    use inkwell::FloatPredicate as FP;
    match (x, y) {
        (BasicValueEnum::IntValue(x), BasicValueEnum::IntValue(y)) => b
            .build_int_compare(
                if lt {
                    IntPredicate::SLT
                } else {
                    IntPredicate::SLE
                },
                x,
                y,
                nm,
            )
            .unwrap(),
        (x, y) => b
            .build_float_compare(
                if lt { FP::OLT } else { FP::OLE },
                x.into_float_value(),
                y.into_float_value(),
                nm,
            )
            .unwrap(),
    }
}

/// `x + y` of two pd times.
pub(super) fn qt_add<'ctx>(
    b: &Builder<'ctx>,
    x: BasicValueEnum<'ctx>,
    y: BasicValueEnum<'ctx>,
    nm: &str,
) -> BasicValueEnum<'ctx> {
    match (x, y) {
        (BasicValueEnum::IntValue(x), BasicValueEnum::IntValue(y)) => {
            b.build_int_add(x, y, nm).unwrap().into()
        }
        (x, y) => b
            .build_float_add(x.into_float_value(), y.into_float_value(), nm)
            .unwrap()
            .into(),
    }
}

/// No pending time (`pmin` of an empty queue): +inf, or `i64::MAX` with the sample clock.
pub(super) fn qt_none<'ctx>(
    llctx: inkwell::context::ContextRef<'ctx>,
    lay: &QLayout,
) -> BasicValueEnum<'ctx> {
    if lay.sc.is_some() {
        llctx.i64_type().const_int(i64::MAX as u64, false).into()
    } else {
        llctx.f64_type().const_float(f64::INFINITY).into()
    }
}

/// Time 0.
pub(super) fn qt_zero<'ctx>(
    llctx: inkwell::context::ContextRef<'ctx>,
    lay: &QLayout,
) -> BasicValueEnum<'ctx> {
    if lay.sc.is_some() {
        llctx.i64_type().const_zero().into()
    } else {
        llctx.f64_type().const_float(0.0).into()
    }
}

/// Sample clock: `us`, the clock units per sample (`control::sclock_us`, u32 in pd word [`QP_US`]), as
/// i64.
pub(super) fn qt_us<'ctx>(
    b: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    lay: &QLayout,
) -> IntValue<'ctx> {
    let llctx = base.get_type().get_context();
    let u = b
        .build_load(
            llctx.i32_type(),
            qwc(b, base, lay.pd + QP_US, "qus.p"),
            "qus",
        )
        .unwrap()
        .into_int_value();
    b.build_int_z_extend(u, llctx.i64_type(), "qus64").unwrap()
}

/// Sample clock: the clock units of a delay. Of the non-negative f32 ms `x` (NaN -> 0), as
/// [`pdlang_control::control::sclock_units`]: `w = fptoui.sat.i32(x)`, `y = (x - (float)w) * 2^(k + 5)`, `w2 =
/// fptoui.sat.i32(y)`, `f = fptoui.sat.i32((y - (float)w2) * 441 + 0.5)`, `zext w * (14112 << k) + zext w2 * 441 +
/// zext f`. Only f32 and integer instructions (no soft-double, no 64-bit float conversion).
/// [`qt_units`] of a clock with a creation time unit `unit` (`control::sclock_units_u`): `floor(x * unit * (14112 <<
/// k) + 0.5)` in f64 (`x` a non-negative f32, extended), saturated to i64 (`llvm.fptosi.sat`; NaN -> 0), the same
/// operations in the same order as the Rust function. `unit == 1.0` is [`qt_units`] (the f32 and integer code).
pub(super) fn qt_units_u<'ctx>(
    module: &Module<'ctx>,
    b: &Builder<'ctx>,
    x: FloatValue<'ctx>,
    unit: f32,
    c: pdlang_control::control::SClock,
    nm: &str,
) -> IntValue<'ctx> {
    if unit == 1.0 {
        return qt_units(module, b, x, c, nm);
    }
    let llctx = module.get_context();
    let (i64t, f64t) = (llctx.i64_type(), llctx.f64_type());
    let sat = module
        .get_function("llvm.fptosi.sat.i64.f64")
        .unwrap_or_else(|| {
            module.add_function(
                "llvm.fptosi.sat.i64.f64",
                i64t.fn_type(&[f64t.into()], false),
                None,
            )
        });
    let n = |s: &str| format!("{}.{}", nm, s);
    let xe = b.build_float_ext(x, f64t, &n("xe")).unwrap();
    let xu = b
        .build_float_mul(xe, f64t.const_float(unit as f64), &n("xu"))
        .unwrap();
    let xm = b
        .build_float_mul(
            xu,
            f64t.const_float(pdlang_control::control::sclock_ms_unit(c) as f64),
            &n("xm"),
        )
        .unwrap();
    let v = b
        .build_float_add(xm, f64t.const_float(0.5), &n("v"))
        .unwrap();
    b.build_call(sat, &[v.into()], nm)
        .unwrap()
        .try_as_basic_value()
        .basic()
        .expect("i64")
        .into_int_value()
}

pub(super) fn qt_units<'ctx>(
    module: &Module<'ctx>,
    b: &Builder<'ctx>,
    x: FloatValue<'ctx>,
    c: pdlang_control::control::SClock,
    nm: &str,
) -> IntValue<'ctx> {
    let llctx = module.get_context();
    let (i32t, i64t, f32t) = (llctx.i32_type(), llctx.i64_type(), llctx.f32_type());
    let sat = module
        .get_function("llvm.fptoui.sat.i32.f32")
        .unwrap_or_else(|| {
            module.add_function(
                "llvm.fptoui.sat.i32.f32",
                i32t.fn_type(&[f32t.into()], false),
                None,
            )
        });
    let cvt = |v: FloatValue<'ctx>, n: &str| {
        b.build_call(sat, &[v.into()], n)
            .unwrap()
            .try_as_basic_value()
            .basic()
            .expect("i32")
            .into_int_value()
    };
    let n = |s: &str| format!("{}.{}", nm, s);
    let w = cvt(x, &n("w"));
    let wf = b.build_unsigned_int_to_float(w, f32t, &n("wf")).unwrap();
    let rem = b.build_float_sub(x, wf, &n("rem")).unwrap();
    let y = b
        .build_float_mul(
            rem,
            f32t.const_float((1u64 << (c.frac_bits + 5)) as f64),
            &n("y"),
        )
        .unwrap();
    let w2 = cvt(y, &n("w2"));
    let w2f = b.build_unsigned_int_to_float(w2, f32t, &n("w2f")).unwrap();
    let r2 = b.build_float_sub(y, w2f, &n("r2")).unwrap();
    let r441 = b
        .build_float_mul(r2, f32t.const_float(441.0), &n("r441"))
        .unwrap();
    let rr = b
        .build_float_add(r441, f32t.const_float(0.5), &n("rr"))
        .unwrap();
    let f = cvt(rr, &n("f"));
    let z = |v: IntValue<'ctx>, s: &str| b.build_int_z_extend(v, i64t, &n(s)).unwrap();
    let wm = b
        .build_int_mul(
            z(w, "w64"),
            i64t.const_int(pdlang_control::control::sclock_ms_unit(c) as u64, false),
            &n("wm"),
        )
        .unwrap();
    let w2m = b
        .build_int_mul(z(w2, "w264"), i64t.const_int(441, false), &n("w2m"))
        .unwrap();
    let s = b.build_int_add(wm, w2m, &n("s")).unwrap();
    b.build_int_add(s, z(f, "f64"), nm).unwrap()
}

/// How a queue phase cell ([`QueueRt::phase_words`]) becomes its oscillator's phase where the pending phase applies.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum QPhase {
    /// hvcc mode: the cell holds the folded phase word's bits (`phasor_phase_bits`).
    Bits,
    /// A pd-mode `osc~` (the slot's two phase words on Pd's 2^-43-cycle grid): the cell holds the message's float.
    PdOsc,
    /// A pdlang-mode 1-word `osc~` slot (`kernels::PD_OSC1_MD`, one 2^-32-cycle phase word, no block-end rounding): the
    /// cell holds the message's float, and Pd's 43-bit phase is rounded at once as Pd's block end rounds it.
    PdOsc1,
    /// A pd-mode `phasor~` (one 2^-32-cycle phase word): the cell holds the message's float.
    PdPhasor,
}

/// The queue at run time: the block, the head-dispatch function, the print ctx.
#[derive(Clone)]
pub(super) struct QueueRt<'ctx> {
    pub(super) base: PointerValue<'ctx>,
    pub(super) run: FunctionValue<'ctx>,
    pub(super) print_ctx: PointerValue<'ctx>,
    /// hvcc mode: the host target of `__hv_bang~` that takes a bang ([`hv_bang_target`]), which `pdlang_process`
    /// posts a bang to after each call ([`emit_hv_bang_post`]).
    pub(super) hv_bang: Option<u32>,
    /// The plan has host targets (`QueuePlan::host_nodes` > 0): the ctx ABI exports `pdlang_send`.
    pub(super) host_input: bool,
    /// `pdlang_q_push` ([`build_queue_push`]): with a descriptor input entry that has a host target (the ctx ABI's
    /// `pdlang_send`) or an `hv_bang` target.
    pub(super) push: Option<FunctionValue<'ctx>>,
    /// Per descriptor entry, its packed host target or -1 ([`host_index_table`]): `pdlang_send`'s index table.
    pub(super) send_index: Vec<i32>,
    /// `send_index` holds the kind mask ([`host_index_table`]): the pd modes, and hvcc mode with a typed-element arm
    /// (`send_sel` not empty).
    pub(super) send_pd: bool,
    /// hvcc mode with a typed-element arm: `pdlang_send` takes a bang element inside a message and puts no symbol id
    /// in the header (`abi.rs` `emit_send_pd_atoms`).
    pub(super) send_hv: bool,
    /// `pdlang_send`'s (target, header, atom 0's id past `--max-host-atoms` 4) entries of the arms whose message
    /// holds a symbol (or, in hvcc mode, a bang element among others) ([`host_sel_table`]); empty when no host target
    /// has one (or `send_index` is empty).
    pub(super) send_sel: Vec<(u32, u32, Option<u32>)>,
    /// `--max-host-atoms` N ([`pdlang_control::control::QueuePlan::host_atoms`]): `pdlang_send` answers 0 for
    /// `n > N`; past 4 a symbol atom 0's id stays out of the header.
    pub(super) send_atoms: u32,
    /// The plan's symbol table (`QueuePlan::syms`) when `send_sel` is not empty: `pdlang_send` looks a symbol atom
    /// up in it.
    pub(super) send_syms: Vec<String>,
    /// `-fhost-gui`: per input entry of the plan (`QueuePlan::gui_in`, box-index order), its box index, its index
    /// word ([`gui_input_word`]) and its clip; empty without the flag or without a ctx (`pdlang_gui_input` /
    /// `pdlang_box_click` then refuse every call).
    pub(super) gui_in: Vec<GuiInEntry>,
    /// `-fhost-gui`: the plan's symbol table (`QueuePlan::syms`) when an input entry takes a symbol atom:
    /// `pdlang_gui_input` looks it up there (`pdlang_q_symid`, shared with `pdlang_send`). Empty otherwise.
    pub(super) gui_syms: Vec<String>,
    /// The parameter descriptor (exported by the ctx ABI only, `pdlang_param_info`).
    pub(super) params: Vec<pdlang_control::control::HostParam>,
    /// The queue block's layout, for the word of a plan cell ([`QLayout::cw`]).
    pub(super) lay: QLayout,
    /// Per queue-driven sig~: (its memo key, word of its f32 value cell); also a queue-driven pd-mode
    /// biquad~'s coefficient cells, under [`pd_bq_coef_key`](super::pd_bq_coef_key).
    pub(super) sig_words: Vec<(super::MemoKey, usize)>,
    /// Per queue-driven osc~: (node, phase slot, word of its i32 increment cell, then the word of the cell with the
    /// low 11 bits of Pd's step: `Some` in libpd mode, `QueuePlan::pd_osc_lo`, `None` otherwise).
    pub(super) inc_words: Vec<(NodeId, usize, usize, Option<usize>)>,
    /// Per queue-driven phasor~: (node, phase slot, word of its i32 increment cell).
    pub(super) phasor_words: Vec<(NodeId, usize, usize)>,
    /// Per queue-driven line~: (node, word of its first cell n; then x m t).
    pub(super) line_words: Vec<(NodeId, usize)>,
    /// libpd / pdlang mode: per queue-driven `line~` of a region (`QueuePlan::line_blocks`, not in `line_words`):
    /// (node, word of its first cell, the canvas's block `N`). The region's run steps it once a sample of the run.
    pub(super) region_lines: Vec<(NodeId, usize, usize)>,
    /// libpd / pdlang mode: per queue-driven `line~` of a canvas below one tick (`QueuePlan::line_blocks` with a block
    /// `N < 64`, in neither list above): (node, word of its first cell, `N`). The root loop steps it each sample as a
    /// perform over `N` samples, its place in the run `now & (N - 1)`.
    pub(super) sub_lines: Vec<(NodeId, usize, usize)>,
    /// libpd / pdlang mode: the `line~` nodes with no queue cells (no message reaches them, e.g. from a receive the
    /// host does not expose): Pd's `line~` outputs its initial 0 for ever, a constant the block loop and a region's run
    /// seed.
    pub(super) zero_lines: Vec<NodeId>,
    /// Per queue-driven bp~: (node, word of its first coefficient cell b0; then a1 a2).
    pub(super) bp_words: Vec<(NodeId, usize)>,
    /// Per `bp_words` entry: `None` for hvcc's bp~ (the queue writes its three coefficient cells); for a libpd /
    /// pdlang-mode bp~ (`FilterKind::PdBp`) `Some((filter slot, creation q))`: the signal side computes Pd's
    /// coefficients from the centre-frequency cell (`bp_words` word + 3) and the slot's `x_sr` each time it reads it.
    pub(super) bp_pd: Vec<Option<(usize, f32)>>,
    /// Per queue-driven lop~ / hip~: (filter slot, word of its gain cell; then b).
    pub(super) lop_words: Vec<(usize, usize)>,
    /// Per queue-driven vcf~ q: (filter slot, word of its first cell qv; then invq, amp).
    pub(super) vcf_words: Vec<(usize, usize)>,
    /// Per osc~ / phasor~ whose phase the queue sets: (phase slot, word of its value cell;
    /// then the pending flag, how the value becomes the slot's phase).
    pub(super) phase_words: Vec<(usize, usize, QPhase)>,
    /// Per queue-driven pd-mode tabwrite~: (node, word of its onset cell; then the command).
    pub(super) tabw_words: Vec<(NodeId, usize)>,
    /// Per queue-driven pd-mode tabplay~: (node, word of its onset cell; then the length and
    /// the command).
    pub(super) tabp_words: Vec<(NodeId, usize)>,
    /// Per queue-driven pd-mode tabosc4~: (node, word of its phase cell; then the flag).
    pub(super) tabo_words: Vec<(NodeId, usize)>,
    /// Per queue-driven pd-mode delread~: (node, word of its delay cell; then the flag).
    pub(super) delr_words: Vec<(NodeId, usize)>,
    /// Per table a control object writes at run time (`QueuePlan::mtabs` order): (name,
    /// word of its first point, points). A pd-mode `tabread~` / `tabread4~` over it reads these words; a table that
    /// is its own block ([`MtBlock`], word 0 here) is read from `mtab_blocks`.
    pub(super) mtab_words: Vec<(String, usize, usize)>,
    /// Per run-time table that is its own ctx block ([`QLayout::mt`] order): (name, pointer to its first point).
    pub(super) mtab_blocks: Vec<(String, PointerValue<'ctx>)>,
    /// The names of the moved tables a signal reader reads (`eval::tabsig::mtab_buf` records each while the
    /// per-sample body is built): such a block's access class is SAMPLE, every other moved table's CONTROL.
    pub(super) mtab_read: std::rc::Rc<std::cell::RefCell<Vec<String>>>,
    /// Per env~ (plan order = hvcc's signal order): (node, its `pdlang_env<k>` kernel).
    pub(super) env_fns: Vec<(NodeId, FunctionValue<'ctx>)>,
    /// Per queue-lowered snapshot~ (plan order = hvcc's signal order): (node, its
    /// `pdlang_qsnap<k>` kernel).
    pub(super) snap_fns: Vec<(NodeId, FunctionValue<'ctx>)>,
    /// Per pd-mode queue-lowered threshold~ (plan order), its `pdlang_qthr<k>` kernel.
    pub(super) thr_fns: Vec<FunctionValue<'ctx>>,
    /// Per pd-mode queue-lowered threshold~ (plan order), its node.
    pub(super) thr_nodes: Vec<NodeId>,
    /// The parts of the pd-mode env~ / threshold~ / snapshot~ kernels a block loop's run calls apart.
    pub(super) pd_tick_parts: PdTickParts<'ctx>,
    /// Per done-connected pd-mode queue-driven tabplay~ (`QueuePlan::tabp_dones` order):
    /// (node, its `pdlang_qtpdone<k>` kernel).
    pub(super) tabpd_fns: Vec<(NodeId, FunctionValue<'ctx>)>,
    /// Per pd-mode queue-lowered `bang~` (`QueuePlan::bangs` order): (node, its `pdlang_qbang<k>` kernel).
    pub(super) bang_fns: Vec<(NodeId, FunctionValue<'ctx>)>,
    /// The clocks of the C external instances (`QueuePlan::ext_clocks`): a unit's `perform` sets them, and the tick loop
    /// queues their firing after the call (`queue_gen/ext.rs` `ext_clock_sync`).
    pub(super) ext_clocks: Vec<pdlang_control::control::QExtClock>,
    /// pd mode: [`QLayout::pd`], the first pd word; `None` in hvcc mode.
    pub(super) pd: Option<usize>,
    /// [`QLayout::sc`], pdlang mode's sample clock (`None` in hvcc and libpd mode).
    pub(super) sc: Option<pdlang_control::control::SClock>,
    /// `-fhost-gui`: the report `pdlang_process` calls at its end (`abi/hostgui.rs` `build_gui_report`), for a plan
    /// with display entries; `None` otherwise.
    pub(super) gui: Option<FunctionValue<'ctx>>,
    /// `-fhost-gui`: the box index of each display entry of the plan (`QueuePlan::gui`, box-index order), for the
    /// `host-gui-box` warning of a listed OUT box without one (`abi/hostgui.rs` `dead_box_warnings`); empty without
    /// the flag.
    pub(super) gui_out: Vec<u32>,
}

/// The pd-mode env~ / threshold~ / snapshot~ kernels split at the tick's start and end, for a block loop's run, which
/// never crosses a tick and knows its place in it (abi.rs `emit_block_loop`): the run calls the per-sample part each
/// sample and the tick parts once, so no sample tests its place in the tick. Empty in hvcc mode.
#[derive(Clone, Default)]
pub(super) struct PdTickParts<'ctx> {
    /// Per env~ (`QueuePlan::envs` order): `pdlang_envin<k>`, `pdlang_envend<k>`.
    pub(super) env: Vec<[FunctionValue<'ctx>; 2]>,
    /// Per threshold~ (`QueuePlan::thrs` order): `pdlang_qthrstart<k>`, `pdlang_qthrscan<k>`, `pdlang_qthrend<k>`.
    pub(super) thr: Vec<[FunctionValue<'ctx>; 3]>,
    /// Per snapshot~ (`QueuePlan::snaps` order): `pdlang_qsnapend<k>` for a pd-mode `snapshot~`, else `None`.
    pub(super) snap: Vec<Option<FunctionValue<'ctx>>>,
}

/// Every constant ms a `SetMs` statement uses (their samples are computed by init).
fn queue_ms_consts(q: &pdlang_control::control::QueuePlan) -> Vec<f32> {
    use pdlang_control::control::{QStmt, QV};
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
                // A loop body's or a procedure's `SetMs` constants count too. `Recur` and `CallSelf` carry no ms.
                QStmt::Loop { body, .. } | QStmt::Reentrant { body, .. } => walk(body, out),
                // What an external's outlets reach runs inside its call.
                QStmt::ExtCall { arms, .. } => {
                    for a in arms {
                        walk(&a.body, out);
                    }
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

/// Does the run-time queue drive this vcf~'s q (inlet 2)?
pub(super) fn q_vcf_driven(srp: &SendRecvPlan, node: NodeId) -> bool {
    srp.ctl
        .as_ref()
        .and_then(|c| c.queue.as_ref())
        .map(|q| q.vcf_cells.iter().any(|(n, _)| *n == node.untyped()))
        .unwrap_or(false)
}

/// Does the run-time queue drive this lop~ / hip~'s cutoff?
pub(super) fn q_lop_driven(srp: &SendRecvPlan, node: NodeId) -> bool {
    srp.ctl
        .as_ref()
        .and_then(|c| c.queue.as_ref())
        .map(|q| q.lop_cells.iter().any(|(n, _)| *n == node.untyped()))
        .unwrap_or(false)
}

/// Does the run-time queue set this osc~'s phase?
pub(super) fn q_phase_driven(srp: &SendRecvPlan, node: NodeId) -> bool {
    srp.ctl
        .as_ref()
        .and_then(|c| c.queue.as_ref())
        .map(|q| q.phase_cells.iter().any(|(n, _)| *n == node.untyped()))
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

/// pd mode: the `align 4` f64 at word `w` of the block.
pub(super) fn qf64<'ctx>(
    b: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    w: IntValue<'ctx>,
    nm: &str,
) -> PointerValue<'ctx> {
    qw(b, base, w, nm)
}

/// pd mode: node `k`'s Pd time slot (`ts + 2 k`).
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

/// pd mode: Pd's time between ticks and during the signal computation of a tick, the last tick end `A`
/// (`sched_tick` sets `pd_systime = next_sys_time` before `dsp_tick`, `m_sched.c:389`).
pub(super) fn q_pd_now<'ctx>(
    b: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    lay: &QLayout,
) -> BasicValueEnum<'ctx> {
    qt_load(b, qwc(b, base, lay.pd + QP_A, "qpa.p"), lay, "qpa")
}

/// Nodes 1 .. n of the queue, in one loop whatever the node count (it grows with the delay pools and with
/// `--max-host-pending`'s host nodes): time 0 (`pd`: Pd's f64 time, two words a node; else one word), free (target
/// -1), payload 0, a pooled plan's slot word 0, and the free list's links nx[k] = k + 1 (none for the last node).
/// Node 0, the loadbang node, is set apart by [`build_queue_init`].
pub(super) fn nodes_init<'ctx>(
    builder: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    lay: &QLayout,
    pd: bool,
) {
    if lay.n < 2 {
        return;
    }
    let i32t = base.get_type().get_context().i32_type();
    let m1 = i32t.const_all_ones();
    let w = |w0: usize, k: IntValue<'ctx>, nm: &str| {
        let wi = builder
            .build_int_add(i32t.const_int(w0 as u64, false), k, nm)
            .unwrap();
        qw(builder, base, wi, nm)
    };
    counted_loop(builder, lay.n as u64 - 1, "q.nd", |i| {
        let one = i32t.const_int(1, false);
        let k = builder.build_int_add(i, one, "q.ndk").unwrap();
        if pd {
            let k2 = builder.build_int_add(k, k, "q.ndk2").unwrap();
            builder
                .build_store(w(lay.ts, k2, "q.ts0"), i32t.const_zero())
                .unwrap();
            builder
                .build_store(w(lay.ts + 1, k2, "q.ts1"), i32t.const_zero())
                .unwrap();
        } else {
            builder
                .build_store(w(lay.ts, k, "q.ts"), i32t.const_zero())
                .unwrap();
        }
        let k1 = builder.build_int_add(k, one, "q.ndk1").unwrap();
        let last = builder
            .build_int_compare(
                IntPredicate::EQ,
                k1,
                i32t.const_int(lay.n as u64, false),
                "q.ndl",
            )
            .unwrap();
        let nx = builder.build_select(last, m1, k1, "q.ndnx").unwrap();
        builder.build_store(w(lay.sq, k, "q.nx"), nx).unwrap();
        builder.build_store(w(lay.tg, k, "q.tg"), m1).unwrap();
        if lay.pooled {
            builder
                .build_store(w(lay.ns, k, "q.ns"), i32t.const_zero())
                .unwrap();
        }
        let kp = builder
            .build_int_mul(k, i32t.const_int(lay.p as u64, false), "q.ndp")
            .unwrap();
        for j in 0..lay.p {
            builder
                .build_store(w(lay.pay + j, kp, "q.pay"), i32t.const_zero())
                .unwrap();
        }
    });
}

/// Init half: allocate the block and set every word (STATE-ABI 4r).
pub(super) fn build_queue_init<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    st: &StateAlloc<'ctx>,
    sr: FloatValue<'ctx>,
    q: &pdlang_control::control::QueuePlan,
    print_ctx: PointerValue<'ctx>,
    pd_cells: &[CellId],
) -> QueueRt<'ctx> {
    let llctx = sr.get_type().get_context();
    let i32t = llctx.i32_type();
    let i64t = llctx.i64_type();
    let f32t = llctx.f32_type();
    let msk = queue_ms_consts(q);
    let lay = QLayout::of(q, msk.len(), st.ctxp.is_some());
    // The queue block stays in the ctx's hot block whatever its size (docs/DESIGN-memory.md 2.1); a run-time
    // table of 1 KB or more is a block of its own (the table class), its base-pointer word in the queue block.
    let base = st.alloc_hot_array(builder, i32t, "q_state", lay.words);
    let mtab_blocks: Vec<(String, PointerValue<'ctx>)> = lay
        .mt
        .iter()
        .map(|m| {
            let p = st.alloc_block_in(
                builder,
                &format!("{}{}", MTAB_SLOT, m.name),
                m.len as usize,
                base,
                m.ptr,
            );
            (m.name.clone(), p)
        })
        .collect();
    let st_i = |w: usize, v: IntValue<'ctx>, nm: &str| {
        builder.build_store(qwc(builder, base, w, nm), v).unwrap();
    };
    st_i(QW_MIN, i32t.const_zero(), "q.min");
    let m1 = i32t.const_int(u32::MAX as u64, false);
    let plist = q.pd;
    {
        // hvcc mode, HvMessageQueue: the pending list holds the loadbang node 0; nodes 1 .. n are the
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
    // Node 0 (the loadbang node: pending, no next link, target 0) here; nodes 1 .. n, the free list, in one loop
    // whose code does not grow with the node count. Node 0's payload words go after the loop in a pooled plan and
    // before it otherwise: each order is the smaller thumbv7em code of its plans (by 8-16 B a patch).
    let pay0 = |at: bool| {
        if at {
            for w in 0..lay.n.min(1) * lay.p {
                st_i(lay.pay + w, i32t.const_zero(), "q.pay");
            }
        }
    };
    if lay.n > 0 {
        // pd mode's f64 Pd time is two words (0.0 = all bits zero).
        st_i(lay.ts, i32t.const_zero(), "q.ts");
        if q.pd {
            st_i(lay.ts + 1, i32t.const_zero(), "q.ts");
        }
        st_i(lay.sq, m1, "q.nx");
        if lay.pooled {
            st_i(lay.ns, i32t.const_zero(), "q.ns");
        }
        st_i(lay.tg, i32t.const_zero(), "q.tg");
    }
    pay0(!lay.pooled);
    nodes_init(builder, base, &lay, q.pd);
    pay0(lay.pooled);
    // Sample clock: a delay word holds its f32 samples `max(ms, 0) * per`. Its ms, as in libpd
    // mode; the TPT slot's word 0 holds `us`, the clock units per sample (`control::sclock_us`: `(14112000 << k) /
    // fptoui.sat(sr)`, clamped to 1..=u32::MAX), computed here once.
    let us = lay.sc.map(|c| {
        let i64t = llctx.i64_type();
        let f64t = llctx.f64_type();
        let sat = module
            .get_function("llvm.fptoui.sat.i32.f64")
            .unwrap_or_else(|| {
                module.add_function(
                    "llvm.fptoui.sat.i32.f64",
                    i32t.fn_type(&[f64t.into()], false),
                    None,
                )
            });
        let s = builder
            .build_call(sat, &[sr.into()], "q.ussr")
            .unwrap()
            .try_as_basic_value()
            .basic()
            .expect("i32")
            .into_int_value();
        let s = builder.build_int_z_extend(s, i64t, "q.ussr64").unwrap();
        let one = i64t.const_int(1, false);
        let lt1 = builder
            .build_int_compare(IntPredicate::ULT, s, one, "q.uslt1")
            .unwrap();
        let s = builder
            .build_select(lt1, one, s, "q.ussr1")
            .unwrap()
            .into_int_value();
        let n = i64t.const_int(
            pdlang_control::control::PD_UNITS_PER_SEC << c.frac_bits,
            false,
        );
        let q = builder.build_int_unsigned_div(n, s, "q.usq").unwrap();
        let mx = i64t.const_int(u32::MAX as u64, false);
        let big = builder
            .build_int_compare(IntPredicate::UGT, q, mx, "q.usbig")
            .unwrap();
        let q = builder
            .build_select(big, mx, q, "q.usc")
            .unwrap()
            .into_int_value();
        builder.build_int_truncate(q, i32t, "q.us").unwrap()
    });
    let pd_x = |ms: f32, _nm: &str| -> IntValue<'ctx> {
        i32t.const_int(pdlang_control::control::pd_ms(ms).to_bits() as u64, false)
    };
    for (d, dl) in q.delays.iter().enumerate() {
        // pd mode keeps the delay's ms (f32 bits; Pd's time is computed per message, rule X).
        let v = if q.pd {
            pd_x(dl.init_ms, "q.dx")
        } else {
            ms2samples_ir(builder, sr, dl.init_ms, &format!("q_d{}", d))
        };
        st_i(lay.ds + d, v, "q.ds");
        if q.pd {
            // Every slot free (a loop: the IR does not grow with the pool).
            pd_pool_reset(builder, base, &lay, q, d, true);
        } else {
            for s in 0..dl.slots as usize {
                st_i(sl_word(&lay, q, d, s), m1, "q.sl");
            }
        }
    }
    // The schedule counter of the newest-first pools (their slot numbers are read only while a slot is used).
    if q.pd && q.delays.iter().any(|x| x.newest_first) {
        st_i(lay.fq, i32t.const_zero(), "q.fq");
    }
    for (i, ms) in msk.iter().enumerate() {
        let v = if q.pd {
            pd_x(*ms, "q.kx")
        } else {
            ms2samples_ir(builder, sr, *ms, &format!("q_k{}", i))
        };
        st_i(lay.msk + i, v, "q.msk");
    }
    // A `print~`'s stage and text cells are written before they are read (every sample of a tick fills the stage, the
    // tick's last sample builds the text), so init leaves them alone: the zeroing would be a `memset` the optimiser
    // calls out to on thumbv7em.
    let print_scratch: Vec<std::ops::Range<usize>> = q
        .snaps
        .iter()
        .filter_map(|s| {
            let label = s.print.as_ref()?;
            let from = (s.cell.get() + pdlang_control::control::PRINT_STAGE) as usize;
            Some(
                from..(s.cell.get() + pdlang_control::control::print_cells(label.len()).get())
                    as usize,
            )
        })
        .collect();
    let zero_blocks: Vec<usize> = lay
        .mt
        .iter()
        .enumerate()
        .filter(|(_, m)| host_zero_table(q, &m.name, m.cell, m.len))
        .map(|(k, _)| k)
        .collect();
    for &k in &zero_blocks {
        let (m, p) = (&lay.mt[k], mtab_blocks[k].1);
        counted_loop(builder, m.len as u64, "q.hz", |i| {
            builder
                .build_store(qw(builder, p, i, "q.hzp"), f32t.const_zero())
                .unwrap();
        });
    }
    for (c, v) in q.cells.iter().enumerate() {
        if print_scratch.iter().any(|r| r.contains(&c)) {
            continue;
        }
        if zero_blocks.iter().any(|&k| {
            (lay.mt[k].cell.index()..(lay.mt[k].cell.get() + lay.mt[k].len) as usize).contains(&c)
        }) {
            continue;
        }
        // A `__random` state cell holds a u32, written by its bits.
        let rand = q.rand_cells.contains(&(CellId::new(c as u32)));
        // A moved table's point is stored in its own block.
        let p = match lay.mt_of(c as u32) {
            Some(m) => {
                let k = mtab_blocks
                    .iter()
                    .position(|(n, _)| *n == m.name)
                    .expect("a block per moved table");
                qwc(builder, mtab_blocks[k].1, c - m.cell.index(), "q.mcell")
            }
            None => qwc(
                builder,
                base,
                lay.cw(c),
                if rand { "q.rcell" } else { "q.cell" },
            ),
        };
        if rand {
            builder
                .build_store(p, i32t.const_int(v.to_bits() as u64, false))
                .unwrap();
            continue;
        }
        builder.build_store(p, f32t.const_float(*v as f64)).unwrap();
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
    if !q.pd {
        st_i(lay.dummy, i32t.const_zero(), "q.dummy");
    }
    if q.host_nodes > 0 {
        st_i(lay.hcnt, i32t.const_zero(), "q.hcnt");
    }
    build_host_loads(module, builder, base, &lay, q, print_ctx, &mtab_blocks);
    if q.pd {
        // Rule T: pmin 0 (the loadbang node at s = 0), cur 0, A 0, TPT = (double)((float)64 /
        // (float)sr) * 14112000 (m_sched.c:21-24), the same arithmetic as the static schedule's (rt.rs).
        for (w, nm) in [(QP_MIN, "q.pmin"), (QP_CUR, "q.pcur"), (QP_A, "q.pa")] {
            qt_store(
                builder,
                qwc(builder, base, lay.pd + w, nm),
                qt_zero(llctx, &lay),
            );
        }
        if let Some(us) = us {
            // Sample clock: the TPT slot holds `per` (word 0) and 0 (word 1). `us` in QP_US; the
            // TPT slot and QP_TFRAC are set below.
            st_i(lay.pd + QP_US, us, "q.pusp");
            st_i(lay.pd + QP_AFRAC, i32t.const_zero(), "q.pafr");
            st_i(lay.pd + QP_AFRAC + 1, i32t.const_zero(), "q.ppad");
        }
    }
    if q.pd {
        let f64t = llctx.f64_type();
        let q64 = builder
            .build_float_div(f32t.const_float(64.0), srf, "q.ptick")
            .unwrap();
        let qd = builder.build_float_ext(q64, f64t, "q.ptickd").unwrap();
        let tv = builder
            .build_float_mul(
                qd,
                f64t.const_float(pdlang_control::control::PD_UNITS_PER_MS * 1000.0),
                "q.ptpt",
            )
            .unwrap();
        if let Some(c) = lay.sc {
            // `control::sclock_tick`: Pd's tick in clock units, `t = TPT * 2^k`: the TPT slot holds
            // `(i64) t`, QP_TFRAC `(u32)((t - (double)(i64) t) * 2^32)` (f64 at init only).
            let i64t = llctx.i64_type();
            let t = builder
                .build_float_mul(tv, f64t.const_float((1u64 << c.frac_bits) as f64), "q.ptu")
                .unwrap();
            let ti = builder.build_float_to_signed_int(t, i64t, "q.pti").unwrap();
            let tif = builder
                .build_signed_int_to_float(ti, f64t, "q.ptif")
                .unwrap();
            let fr = builder.build_float_sub(t, tif, "q.ptfr").unwrap();
            let fr = builder
                .build_float_mul(fr, f64t.const_float(4294967296.0), "q.ptfr32")
                .unwrap();
            let sat = module
                .get_function("llvm.fptoui.sat.i32.f64")
                .unwrap_or_else(|| {
                    module.add_function(
                        "llvm.fptoui.sat.i32.f64",
                        i32t.fn_type(&[f64t.into()], false),
                        None,
                    )
                });
            let fu = builder
                .build_call(sat, &[fr.into()], "q.ptfu")
                .unwrap()
                .try_as_basic_value()
                .basic()
                .expect("i32")
                .into_int_value();
            qt_store(
                builder,
                qwc(builder, base, lay.pd + QP_TPT, "q.ptptp"),
                ti.into(),
            );
            st_i(lay.pd + QP_TFRAC, fu, "q.ptfrp");
        } else {
            store_f64(builder, qwc(builder, base, lay.pd + QP_TPT, "q.ptptp"), tv);
        }
    }
    // The functions (built with the builder moved, then put back).
    let saved = builder.get_insert_block().expect("init block");
    if !q.pd {
        build_hv_list_fns(module, builder, &lay);
    } else {
        // The targets a signal-side clock queues at the tick end (`pd_queue_now`): a host message goes before them.
        // Only a patch with a `bang~` has the rule (its clock is due at every tick end, so a host message at a tick
        // start always meets it), or one with a C external's clock (`peakamp~`'s `perform` sets it at the tick end:
        // a host message at that tick start, a `ft1` or a `bang`, runs before the clock's callback, as in Pd); the
        // other clocks keep their insertion order.
        let clock_tgs: Vec<u32> =
            if q.host_nodes > 0 && (!q.bangs.is_empty() || !q.ext_clocks.is_empty()) {
                q.envs
                    .iter()
                    .map(|e| e.target)
                    .chain(q.thrs.iter().map(|t| t.target))
                    .chain(q.tabp_dones.iter().map(|t| t.target))
                    .chain(q.bangs.iter().map(|t| t.target))
                    .chain(q.ext_clocks.iter().map(|c| c.target))
                    .collect()
            } else {
                Vec::new()
            };
        build_pd_list_fns(module, builder, &lay, true, &clock_tgs);
    }
    let run = build_queue_fns(module, builder, q, &lay, &msk, pd_cells);
    // `pdlang_send`'s table: only the ctx ABI exports it (lower/abi.rs). It and the `__hv_bang~` post queue through
    // one `pdlang_q_push`, so the queueing code is in the object once.
    let send_index = if q.host_nodes > 0 && st.ctxp.is_some() {
        host_index_table(q)
    } else {
        Vec::new()
    };
    let send_sel = if send_index.is_empty() {
        Vec::new()
    } else {
        host_sel_table(q)
    };
    let send_syms = if send_sel.is_empty() {
        Vec::new()
    } else {
        q.syms.clone()
    };
    let hv_bang = hv_bang_target(q);
    // `-fhost-gui`'s input entries queue through the same `pdlang_q_push` (ctx ABI only).
    let gui_in: Vec<GuiInEntry> = if st.ctxp.is_some() {
        q.gui_in
            .iter()
            .map(|g| {
                (
                    g.index,
                    gui_input_word(g.target, g.mask, g.trunc, g.click),
                    g.range,
                    g.kinds,
                )
            })
            .collect()
    } else {
        Vec::new()
    };
    // `pdlang_gui_input` looks a symbol atom up in the plan's table where a box takes one (`symbolatom`, `listbox`).
    let gui_syms = if gui_in.iter().any(|g| g.3 & 2 != 0) {
        q.syms.clone()
    } else {
        Vec::new()
    };
    let push = if send_index.iter().any(|e| *e >= 0) || hv_bang.is_some() || !gui_in.is_empty() {
        Some(build_queue_push(module, builder, q, &lay))
    } else {
        None
    };
    // Per env~ its init (n = 0, the hanning weights) and its per-sample kernel.
    let mut env_fns = Vec::new();
    let mut env_inits = Vec::new();
    for k in 0..q.envs.len() {
        env_inits.push(build_env_init(module, builder, q, &lay, k));
        env_fns.push(build_env_kernel(module, builder, q, &lay, k));
    }
    let snap_fns: Vec<(NodeId, FunctionValue<'ctx>)> = (0..q.snaps.len())
        .map(|k| {
            (
                NodeId::from_untyped(q.snaps[k].node),
                build_snap_kernel(module, builder, q, &lay, k),
            )
        })
        .collect();
    let thr_fns: Vec<FunctionValue<'ctx>> = (0..q.thrs.len())
        .map(|k| build_pd_thr_kernel(module, builder, q, &lay, k))
        .collect();
    let pd_tick_parts = if q.pd {
        PdTickParts {
            env: (0..q.envs.len())
                .map(|k| {
                    [
                        build_pd_env_in_kernel(module, builder, q, &lay, k),
                        build_pd_env_end_kernel(module, builder, q, &lay, k),
                    ]
                })
                .collect(),
            thr: (0..q.thrs.len())
                .map(|k| build_pd_thr_part_kernels(module, builder, q, &lay, k))
                .collect(),
            snap: (0..q.snaps.len())
                .map(|k| {
                    let s = &q.snaps[k];
                    (!s.vsnap && s.print.is_none())
                        .then(|| build_pd_snap_end_kernel(module, builder, q, &lay, k))
                })
                .collect(),
        }
    } else {
        PdTickParts::default()
    };
    let tabpd_fns: Vec<(NodeId, FunctionValue<'ctx>)> = (0..q.tabp_dones.len())
        .map(|k| {
            (
                NodeId::from_untyped(q.tabp_dones[k].node),
                build_pd_tabpdone_kernel(module, builder, q, &lay, k),
            )
        })
        .collect();
    let bang_fns: Vec<(NodeId, FunctionValue<'ctx>)> = (0..q.bangs.len())
        .map(|k| {
            (
                NodeId::from_untyped(q.bangs[k].node),
                build_pd_bang_kernel(module, builder, q, &lay, k),
            )
        })
        .collect();
    let gui = (!q.gui.is_empty())
        .then(|| super::abi::hostgui::build_gui_report(module, builder, q, &lay));
    builder.position_at_end(saved);
    for f in &env_inits {
        builder.build_call(*f, &[base.into()], "").unwrap();
    }
    QueueRt {
        base,
        run,
        print_ctx,
        hv_bang,
        host_input: q.host_nodes > 0,
        push,
        send_index,
        send_pd: q.pd || !send_sel.is_empty(),
        send_hv: !q.pd && !send_sel.is_empty(),
        send_sel,
        send_atoms: q.host_atoms(),
        send_syms,
        gui_in,
        gui_syms,
        params: q.params.clone(),
        lay: lay.clone(),
        sig_words: Vec::new(),
        inc_words: Vec::new(),
        phasor_words: Vec::new(),
        line_words: Vec::new(),
        region_lines: Vec::new(),
        sub_lines: Vec::new(),
        zero_lines: Vec::new(),
        bp_words: Vec::new(),
        bp_pd: Vec::new(),
        lop_words: Vec::new(),
        vcf_words: Vec::new(),
        phase_words: Vec::new(),
        tabw_words: q
            .tabw_cells
            .iter()
            .map(|(n, c)| (NodeId::from_untyped(*n), lay.cw((*c).index())))
            .collect(),
        tabp_words: q
            .tabp_cells
            .iter()
            .map(|(n, c)| (NodeId::from_untyped(*n), lay.cw((*c).index())))
            .collect(),
        tabo_words: q
            .tabo_cells
            .iter()
            .map(|(n, c)| (NodeId::from_untyped(*n), lay.cw((*c).index())))
            .collect(),
        delr_words: q
            .delr_cells
            .iter()
            .map(|(n, c)| (NodeId::from_untyped(*n), lay.cw((*c).index())))
            .collect(),
        mtab_words: q
            .mtabs
            .iter()
            .map(|(t, c, n)| {
                // A moved table's points are in its block (`mtab_blocks`), word 0 on.
                let w = if lay.mt_of(*c).is_some() {
                    0
                } else {
                    lay.cw(*c as usize)
                };
                (t.clone(), w, *n as usize)
            })
            .collect(),
        mtab_blocks,
        mtab_read: Default::default(),
        env_fns: q
            .envs
            .iter()
            .zip(env_fns)
            .map(|(e, f)| (NodeId::from_untyped(e.node), f))
            .collect(),
        snap_fns,
        thr_fns,
        thr_nodes: q
            .thrs
            .iter()
            .map(|t| NodeId::from_untyped(t.node))
            .collect(),
        pd_tick_parts,
        tabpd_fns,
        bang_fns,
        ext_clocks: q.ext_clocks.clone(),
        pd: q.pd.then_some(lay.pd),
        sc: lay.sc,
        gui_out: q.gui.iter().map(|g| g.index).collect(),
        gui,
    }
}

/// hvcc mode: hvcc's `HvMessageQueue` list operations on the queue block, as two internal
/// functions (the builder is left wherever it was; the caller restores it):
/// - `i32 pdlang_q_ins(ptr base, i32 ts)`: take the free list's head `k` (one exists: the capacity bounds every
///   caller), set `ts[k]`, link it into the pending list after every node with `ts <= ts`
///   (`mq_addMessageByTimestamp`: FIFO on equal times), lower `q_min` to `ts`, return `k`. The caller sets the
///   target and the payload.
/// - `void pdlang_q_unlink(ptr base, i32 k)`: unlink `k` from the pending list (`mq_removeMessage`, a walk from the
///   head; nothing when absent) and push it on the free list.
pub(super) fn build_hv_list_fns<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    lay: &QLayout,
) {
    let llctx = module.get_context();
    // Both stay out of line: inlined at every delay slot of every `Clear` / `Sched` they cost FascinationMachineIII
    // 9.4 KB of thumbv7em `.text` (29914 -> 39322).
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

/// libpd / pdlang mode: the pd path's queue as a sorted list on the same pool as hvcc
/// mode's ([`build_hv_list_fns`]), Pd's `clock_set` list (`m_sched.c`): nodes ordered by `(s, insertion)`. Two
/// internal noinline functions:
/// - `i32 pdlang_q_ins(ptr base, double s)`: take the free list's head `k`, set its Pd time `s`, link it in after
///   every pending node with `s' <= s` (FIFO on equal times, so the list is master's `(s, seq)` order without a seq
///   word), lower `pmin` to `s`, return `k`. With `hint`, the walk starts at the last node linked in when that node
///   is still pending and its `s' <= s` (every node before it then has `s'' <= s` too): K equal-time inserts cost
///   O(K), not O(K^2).
/// - `void pdlang_q_unlink(ptr base, i32 k)`: unlink `k` (a walk from the head; nothing when absent), push it on
///   the free list and drop the hint when it is `k`.
pub(super) fn build_pd_list_fns<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    lay: &QLayout,
    hint: bool,
    clock_tgs: &[u32],
) {
    let llctx = module.get_context();
    let noinline = || {
        llctx.create_enum_attribute(
            inkwell::attributes::Attribute::get_named_enum_kind_id("noinline"),
            0,
        )
    };
    let i32t = llctx.i32_type();
    // `s` is Pd's f64 time, or with the sample clock an i64 (qt_ty).
    let tty = qt_ty(llctx, lay);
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
    // --- pdlang_q_ins, and pdlang_q_ins_host: the same walk, except that a new node goes before the pending nodes of
    // equal time that a signal-side clock queued (`clock_tgs`). Pd runs a host message at once, at the time `A` of
    // the last tick end, so it runs before the clocks the tick's signal side set at `A`; a message's own later
    // effects queue behind them. Everything else of equal time stays in order: an earlier host message of the same
    // gap, the load's init node.
    for (name, host) in [("pdlang_q_ins", false), ("pdlang_q_ins_host", true)] {
        // A patch with no host message, no `bang~` or no such clock has no host variant: its IR is unchanged.
        if host && clock_tgs.is_empty() {
            continue;
        }
        let f = module.add_function(
            name,
            i32t.fn_type(&[ptrt.into(), tty.into()], false),
            Some(Linkage::Internal),
        );
        f.add_attribute(inkwell::attributes::AttributeLoc::Function, noinline());
        let base = f.get_nth_param(0).unwrap().into_pointer_value();
        let s = f.get_nth_param(1).unwrap();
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
        qt_store(builder, qnode_s(builder, base, lay, k, "sk"), s);
        let head = builder
            .build_load(i32t, qwc(builder, base, QW_HEAD, "headp"), "head")
            .unwrap()
            .into_int_value();
        // The host variant never starts at the hint: the hint node may be a clock of the same time.
        let (prev0, cur0) = if hint && !host {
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
            let sh = qt_load(builder, qnode_s(builder, base, lay, hs, "shp"), lay, "sh");
            let le = qt_cmp(builder, false, sh, s, "hle");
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
        let sc = qt_load(builder, qnode_s(builder, base, lay, curv, "scp"), lay, "sc");
        let le = qt_cmp(builder, false, sc, s, "le");
        let le = if host {
            // `sc <= s` holds; step past the node unless it is of equal time and a signal-side clock's.
            let tgc = builder
                .build_load(i32t, word(builder, base, lay.tg, curv, "tgcp"), "tgc")
                .unwrap()
                .into_int_value();
            let mut is_clock = llctx.bool_type().const_zero();
            for &t in clock_tgs {
                let eq = builder
                    .build_int_compare(IntPredicate::EQ, tgc, i32t.const_int(t as u64, false), "hq")
                    .unwrap();
                is_clock = builder.build_or(is_clock, eq, "hor").unwrap();
            }
            let lt = qt_cmp(builder, true, sc, s, "lt");
            let not_clock = builder.build_not(is_clock, "nclk").unwrap();
            let tie_step = builder.build_and(le, not_clock, "tieh").unwrap();
            builder.build_or(lt, tie_step, "hle").unwrap()
        } else {
            le
        };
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
        let m = qt_load(builder, minp, lay, "pmin");
        let lt = qt_cmp(builder, true, s, m, "lt.min");
        let nm = builder.build_select(lt, s, m, "nmin").unwrap();
        qt_store(builder, minp, nm);
        if hint {
            builder
                .build_store(qwc(builder, base, lay.hint, "hintp2"), k)
                .unwrap();
        }
        builder.build_return(Some(&k)).unwrap();
    }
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

/// pd mode, [`build_pd_list_fns`]: `pdlang_q_ins(base, s)`: the new pending node's index.
pub(super) fn pd_q_ins<'ctx>(
    module: &Module<'ctx>,
    b: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    s: BasicValueEnum<'ctx>,
) -> IntValue<'ctx> {
    let f = module.get_function("pdlang_q_ins").expect("pdlang_q_ins");
    b.build_call(f, &[base.into(), s.into()], "qk")
        .unwrap()
        .try_as_basic_value()
        .basic()
        .unwrap()
        .into_int_value()
}

/// `pdlang_q_ins_host(base, s)` (see [`build_pd_list_fns`]): [`pd_q_ins`] for a host message, which goes before the
/// pending nodes of its own time that a signal-side clock queued. A patch with no such clock has no host variant:
/// the plain insert is the same.
pub(super) fn pd_q_ins_host<'ctx>(
    module: &Module<'ctx>,
    b: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    s: BasicValueEnum<'ctx>,
) -> IntValue<'ctx> {
    let f = module
        .get_function("pdlang_q_ins_host")
        .or_else(|| module.get_function("pdlang_q_ins"))
        .expect("pdlang_q_ins");
    b.build_call(f, &[base.into(), s.into()], "qk")
        .unwrap()
        .try_as_basic_value()
        .basic()
        .unwrap()
        .into_int_value()
}

/// hvcc mode: `pdlang_q_ins(base, ts)` (see [`build_hv_list_fns`]): the new pending node's index.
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

/// hvcc mode: queue a message for `target` at `ts` with the payload words `pay` (`pdlang_q_ins`, then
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

/// hvcc mode: `pdlang_q_unlink(base, k)` (see [`build_hv_list_fns`]).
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

/// `pdlang_env_init<k>(base)`: sEnv_init HV_SIMD_NONE: n = 0;
/// w_i = 0.5f * (1.0f - cosf((float)(2.0 * M_PI * i) / (float)(window - 1))) summed in float in index order,
/// then w_i /= sum. `cosf` is the target libm's (nobuiltin), so each target matches its own oracle.
fn build_env_init<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    q: &pdlang_control::control::QueuePlan,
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
    // Window 1 (env~ 0 / env~ -5 after the clamp) divides 0 by 0. hvcc does that 0/0 at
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

/// A call to the external libm double function `name` (`cos`, `log`), `nobuiltin` like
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

/// `-fprecision=single`'s env~ window constants for `npoints`: `r = 1.0f / npoints` and `6.28318f * r`, float
/// arithmetic as the C computes them at run time.
#[allow(clippy::approx_constant)]
pub(super) fn pd_env_window_k_f32(npoints: usize) -> (f32, f32) {
    let r = 1.0f32 / npoints as f32;
    (r, 6.28318f32 * r)
}

/// The pd-mode env~ state word `w` of env~ `k` (see [`PDENV_SUM`]).
fn pd_env_base(q: &pdlang_control::control::QueuePlan, lay: &QLayout, k: usize) -> usize {
    env_words(q, lay, k).0
}

/// `pdlang_env_init<k>(base)` in libpd / pdlang mode, Pd 0.56-5's `env_tilde_new`
/// (`d_ctl.c:621-650`) as libpd builds it (`-ffast-math -O3`, disassembled): `x_phase = 0`, `x_sumbuf` 0,
/// `r = 1.0 / npoints`, `x_buf[i] = (float)((1.0 - cos((double) i * (6.28318 * r))) * r)` for i < npoints (the
/// constant `2 * 3.14159` folded in double; gcc's reciprocal for `/ npoints`), then 64 zeros (INITVSTAKEN).
/// `cos` is the target libm's (libpd on x86-64 calls glibc's vector `_ZGVbN2v_cos`). Under `-fprecision=single`
/// the window is the same form in binary32 ([`pd_env_window_k_f32`], `cosf`).
fn build_pd_env_init<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    q: &pdlang_control::control::QueuePlan,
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
    let w32 = if super::queue_gen::single_precision() {
        // `-fprecision=single`: `(1 - cosf((float) i * (6.28318f * r))) * r`, `r = 1.0f / npoints`.
        let (rf, cf) = pd_env_window_k_f32(npts);
        let id = builder.build_signed_int_to_float(i, f32t, "id").unwrap();
        let arg = builder
            .build_float_mul(id, f32t.const_float(cf.into()), "arg")
            .unwrap();
        let cs = libm_call_f32(module, builder, f32t, "cosf", &[arg]);
        let omc = builder
            .build_float_sub(f32t.const_float(1.0), cs, "omc")
            .unwrap();
        builder
            .build_float_mul(omc, f32t.const_float(rf.into()), "w32")
            .unwrap()
    } else {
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
        builder.build_float_trunc(wv, f32t, "w32").unwrap()
    };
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

/// Queue one message for `target` at Pd's current time `A` (pd mode): the first free node,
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
    // A sorted insert at `A` (after every pending node at or before it).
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

/// `pdlang_env<k>(base, x, ts)` in libpd / pdlang mode, called once per sample after its
/// signal with `ts` = the sample + 1. It stores `x` into the tick's input; at the tick's last sample it runs Pd
/// 0.56-5's `env_tilde_perform` for the 64-sample block (`d_ctl.c:654-690`) in the order libpd's build computes it
/// (`-ffast-math -O3`, SSE: per window slot four lane sums `a_l += (in[63 - i] * in[63 - i]) * buf[count + i]` over
/// i = 4 v + l in v order, then `old + ((a0 + a2) + (a1 + a3))`). When `x_phase` goes below 0 the result is
/// `x_sumbuf[0]`, the slots shift, and `powtodb` of it (`x_acoustics.c:24-32`: `f <= 0` -> 0, else
/// `(float)(log((double) f) * (10 / LOGTEN) + 100)`, below 0 or NaN -> 0) is queued at Pd's time `A` (the clock
/// `env_tilde_tick` set with delay 0 during `dsp_tick`), so it leaves the outlet at the next tick start. Under
/// `-fprecision=single` `powtodb` is binary32 (`logf`, float constants), powtodb~'s single kernel.
fn build_pd_env_kernel<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    q: &pdlang_control::control::QueuePlan,
    lay: &QLayout,
    k: usize,
) -> FunctionValue<'ctx> {
    let llctx = module.get_context();
    let i32t = llctx.i32_type();
    let f32t = llctx.f32_type();
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let w0 = pd_env_base(q, lay, k);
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
    let ret = llctx.append_basic_block(f, "ret");
    let c = |v: usize| i32t.const_int(v as u64, false);
    builder.position_at_end(entry);
    let slots = PdEnvSlots::new(builder, i32t, f32t, &q.envs[k]);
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
    builder.position_at_end(blk);
    emit_pd_env_tick(module, builder, q, lay, k, f, base, &slots, ret);
    builder.position_at_end(ret);
    builder.build_return(None).unwrap();
    f
}

/// `pdlang_envin<k>(base, x, i)`: the per-sample half of `pdlang_env<k>` in a block loop's run (abi.rs
/// `emit_block_loop`, `QueueRt::pd_tick_parts`): `x` into the tick's input at `i`, the sample's place in the tick
/// (the run's place plus the sample's in the run), with no test of that place; `pdlang_envend<k>` runs the block.
fn build_pd_env_in_kernel<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    q: &pdlang_control::control::QueuePlan,
    lay: &QLayout,
    k: usize,
) -> FunctionValue<'ctx> {
    let llctx = module.get_context();
    let i32t = llctx.i32_type();
    let f32t = llctx.f32_type();
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let w0 = pd_env_base(q, lay, k);
    let f = module.add_function(
        &format!("pdlang_envin{}", k),
        llctx
            .void_type()
            .fn_type(&[ptrt.into(), f32t.into(), i32t.into()], false),
        Some(Linkage::Internal),
    );
    let base = f.get_nth_param(0).unwrap().into_pointer_value();
    let x = f.get_nth_param(1).unwrap().into_float_value();
    let i = f.get_nth_param(2).unwrap().into_int_value();
    builder.position_at_end(llctx.append_basic_block(f, "entry"));
    let iidx = builder
        .build_int_add(i32t.const_int((w0 + PDENV_IN) as u64, false), i, "iidx")
        .unwrap();
    builder
        .build_store(qw(builder, base, iidx, "inp"), x)
        .unwrap();
    builder.build_return(None).unwrap();
    f
}

/// `pdlang_envend<k>(base)`: the tick-end half of `pdlang_env<k>`, Pd's `env_tilde_perform` over the tick's input
/// (`emit_pd_env_tick`), called after a block loop's run that ends a tick, where the per-sample kernel runs it after
/// the tick's last sample. Its message keeps its queue time: it is queued at Pd's time `A`, which only a tick start
/// advances, and the block loop delivers only in a run's header, so nothing between the tick's last sample and the
/// run's end reads or writes the queue.
fn build_pd_env_end_kernel<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    q: &pdlang_control::control::QueuePlan,
    lay: &QLayout,
    k: usize,
) -> FunctionValue<'ctx> {
    let llctx = module.get_context();
    let i32t = llctx.i32_type();
    let f32t = llctx.f32_type();
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let f = module.add_function(
        &format!("pdlang_envend{}", k),
        llctx.void_type().fn_type(&[ptrt.into()], false),
        Some(Linkage::Internal),
    );
    let base = f.get_nth_param(0).unwrap().into_pointer_value();
    let entry = llctx.append_basic_block(f, "entry");
    let blk = llctx.append_basic_block(f, "blk");
    let ret = llctx.append_basic_block(f, "ret");
    builder.position_at_end(entry);
    let slots = PdEnvSlots::new(builder, i32t, f32t, &q.envs[k]);
    builder.build_unconditional_branch(blk).unwrap();
    builder.position_at_end(blk);
    emit_pd_env_tick(module, builder, q, lay, k, f, base, &slots, ret);
    builder.position_at_end(ret);
    builder.build_return(None).unwrap();
    f
}

/// The pd `env~` kernels' loop slots, allocas in the function's entry block (so `mem2reg` promotes them).
struct PdEnvSlots<'ctx> {
    count: PointerValue<'ctx>,
    j: PointerValue<'ctx>,
    v: PointerValue<'ctx>,
    a: Vec<PointerValue<'ctx>>,
    /// Below one tick ([`emit_pd_env_sub`]): the run, whether a run ended a period, and its result.
    sub: Option<(PointerValue<'ctx>, PointerValue<'ctx>, PointerValue<'ctx>)>,
}

impl<'ctx> PdEnvSlots<'ctx> {
    fn new(
        builder: &Builder<'ctx>,
        i32t: inkwell::types::IntType<'ctx>,
        f32t: inkwell::types::FloatType<'ctx>,
        e: &pdlang_control::control::QEnv,
    ) -> Self {
        PdEnvSlots {
            count: builder.build_alloca(i32t, "count").unwrap(),
            j: builder.build_alloca(i32t, "j").unwrap(),
            v: builder.build_alloca(i32t, "v").unwrap(),
            a: (0..4)
                .map(|l| builder.build_alloca(f32t, &format!("a{}", l)).unwrap())
                .collect(),
            sub: (e.block < 64).then(|| {
                (
                    builder.build_alloca(i32t, "run").unwrap(),
                    builder.build_alloca(i32t, "fired").unwrap(),
                    builder.build_alloca(f32t, "res").unwrap(),
                )
            }),
        }
    }
}

/// Pd's `env_tilde_perform` over the tick's 64 stored inputs (`build_pd_env_kernel`'s doc), emitted into `f` from the
/// builder's block, then on to `ret`: the window sums, and when `x_phase` goes below 0 the slot shift and the
/// `powtodb` message queued at Pd's time `A`.
#[allow(clippy::too_many_arguments)]
fn emit_pd_env_tick<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    q: &pdlang_control::control::QueuePlan,
    lay: &QLayout,
    k: usize,
    f: FunctionValue<'ctx>,
    base: PointerValue<'ctx>,
    slots: &PdEnvSlots<'ctx>,
    ret: inkwell::basic_block::BasicBlock<'ctx>,
) {
    if q.envs[k].block < 64 {
        return emit_pd_env_sub(module, builder, q, lay, k, f, base, slots, ret);
    }
    let llctx = module.get_context();
    let i32t = llctx.i32_type();
    let f32t = llctx.f32_type();
    let e = &q.envs[k];
    let w0 = pd_env_base(q, lay, k);
    let npts = i32t.const_int(e.window as u64, false);
    let rp = if !e.period.is_multiple_of(64) {
        e.period + 64 - e.period % 64
    } else {
        e.period
    };
    let rpv = i32t.const_int(rp as u64, false);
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
    let c = |v: usize| i32t.const_int(v as u64, false);
    let (cp, jp, vp) = (slots.count, slots.j, slots.v);
    let ap = slots.a.clone();
    // the block: for (count = phase, j = 0; count < npoints; count += rp, j++)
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
    emit_pd_env_out(module, builder, f, base, lay, e.target, res, ret);
}

/// The end of a pd `env~` period: `powtodb` of the result `res` queued at Pd's time `A` into `target`, then on to
/// `ret`.
#[allow(clippy::too_many_arguments)]
fn emit_pd_env_out<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f: FunctionValue<'ctx>,
    base: PointerValue<'ctx>,
    lay: &QLayout,
    target: u32,
    res: FloatValue<'ctx>,
    ret: inkwell::basic_block::BasicBlock<'ctx>,
) {
    let llctx = module.get_context();
    let f32t = llctx.f32_type();
    let f64t = llctx.f64_type();
    if super::queue_gen::single_precision() {
        // `-fprecision=single`: powtodb in binary32, the signal powtodb~'s kernel (`logf`, float constants).
        let db = super::kernels::pd_acoustic_single_f32(
            module,
            builder,
            f32t,
            super::UnOp::PdPowtodb,
            res,
        );
        pd_queue_now(module, builder, f, base, lay, target, &[db]);
        builder.build_unconditional_branch(ret).unwrap();
        return;
    }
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
    pd_queue_now(module, builder, f, base, lay, target, &[db]);
    builder.build_unconditional_branch(ret).unwrap();
}

/// [`emit_pd_env_tick`] for an `env~` in a `block~ N` canvas below one tick (`N` = [`QEnv::block`] < 64): Pd runs
/// `env_tilde_perform` at each of the canvas's `64 / N` runs over that run's `N` samples, so here it runs over the
/// tick's consecutive `N`-sample chunks of the stored input, with `x_realperiod` the period rounded up to a multiple
/// of `N` (`env_tilde_dsp`). libpd's build sums a window slot in four SSE lanes for `N >= 4`, as at 64 samples, and in
/// order for `N` = 1, 2 (`old + p0`, `old + (p0 + p1)`), which the lane sums with the unused lanes zero give bit for
/// bit (each product is `+0` or above). A run whose `x_phase` goes below 0 sets the result and `clock_delay(x_clock,
/// 0)`, which moves a clock already set, so one message a tick leaves, holding the tick's last result.
///
/// [`QEnv::block`]: pdlang_control::control::QEnv::block
#[allow(clippy::too_many_arguments)]
fn emit_pd_env_sub<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    q: &pdlang_control::control::QueuePlan,
    lay: &QLayout,
    k: usize,
    f: FunctionValue<'ctx>,
    base: PointerValue<'ctx>,
    slots: &PdEnvSlots<'ctx>,
    ret: inkwell::basic_block::BasicBlock<'ctx>,
) {
    let llctx = module.get_context();
    let i32t = llctx.i32_type();
    let f32t = llctx.f32_type();
    let e = &q.envs[k];
    let n = e.block as usize;
    let w0 = pd_env_base(q, lay, k);
    let npts = i32t.const_int(e.window as u64, false);
    let rp = if !(e.period as usize).is_multiple_of(n) {
        e.period as usize + n - e.period as usize % n
    } else {
        e.period as usize
    };
    let lanes = n.min(4);
    let nv = (n / 4).max(1);
    let c = |v: usize| i32t.const_int(v as u64, false);
    let rpv = c(rp);
    let (cp, jp, vp) = (slots.count, slots.j, slots.v);
    let ap = slots.a.clone();
    let (runp, firedp, resp) = slots.sub.expect("a run slot below one tick");
    let rc = llctx.append_basic_block(f, "run.check");
    let rb = llctx.append_basic_block(f, "run.body");
    let sc = llctx.append_basic_block(f, "slot.check");
    let sb = llctx.append_basic_block(f, "slot.body");
    let vc = llctx.append_basic_block(f, "v.check");
    let vb = llctx.append_basic_block(f, "v.body");
    let vd = llctx.append_basic_block(f, "v.done");
    let sd = llctx.append_basic_block(f, "slot.done");
    let fire = llctx.append_basic_block(f, "fire");
    let mc = llctx.append_basic_block(f, "mv.check");
    let mb = llctx.append_basic_block(f, "mv.body");
    let md = llctx.append_basic_block(f, "mv.done");
    let rn = llctx.append_basic_block(f, "run.next");
    let rd = llctx.append_basic_block(f, "run.done");
    let out = llctx.append_basic_block(f, "out");
    let php = qwc(builder, base, w0, "ph.p");
    builder.build_store(runp, c(0)).unwrap();
    builder.build_store(firedp, c(0)).unwrap();
    builder.build_store(resp, f32t.const_float(0.0)).unwrap();
    builder.build_unconditional_branch(rc).unwrap();
    // for (run = 0; run < 64 / N; run++): one env_tilde_perform over the run's N samples
    builder.position_at_end(rc);
    let run = builder
        .build_load(i32t, runp, "run.v")
        .unwrap()
        .into_int_value();
    let more = builder
        .build_int_compare(IntPredicate::ULT, run, c(64 / n), "run.more")
        .unwrap();
    builder.build_conditional_branch(more, rb, rd).unwrap();
    // for (count = phase, j = 0; count < npoints; count += rp, j++)
    builder.position_at_end(rb);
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
        .build_int_compare(IntPredicate::ULT, v, c(nv), "vlt")
        .unwrap();
    builder.build_conditional_branch(vlt, vb, vd).unwrap();
    // a_l += (in[N - 1 - i] * in[N - 1 - i]) * buf[count + i], i = 4 v + l, `in` the run's first sample
    builder.position_at_end(vb);
    let cnt_b = builder
        .build_load(i32t, cp, "cnt.b")
        .unwrap()
        .into_int_value();
    let run_b = builder
        .build_load(i32t, runp, "run.b")
        .unwrap()
        .into_int_value();
    let last = builder
        .build_int_add(
            builder.build_int_mul(run_b, c(n), "rn").unwrap(),
            c(w0 + PDENV_IN + n - 1),
            "last",
        )
        .unwrap();
    let v4 = builder.build_int_mul(v, c(4), "v4").unwrap();
    for (l, a) in ap.iter().enumerate().take(lanes) {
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
        let xi = builder.build_int_sub(last, i, "xi").unwrap();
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
    // sump[j] = old + ((a1 + a3) + (a0 + a2))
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
    // sump[0] = 0; x_phase -= N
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
    let ph1 = builder.build_int_sub(phase, c(n), "ph1").unwrap();
    builder.build_store(php, ph1).unwrap();
    let neg = builder
        .build_int_compare(IntPredicate::SLT, ph1, c(0), "neg")
        .unwrap();
    builder.build_conditional_branch(neg, fire, rn).unwrap();
    // x_result = sumbuf[0]; shift; sump[0] = 0; x_phase = rp - N
    builder.position_at_end(fire);
    let res = builder
        .build_load(f32t, qwc(builder, base, w0 + PDENV_SUM, "s0p"), "res")
        .unwrap();
    builder.build_store(resp, res).unwrap();
    builder.build_store(firedp, c(1)).unwrap();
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
        .build_store(php, i32t.const_int((rp as i64 - n as i64) as u64, true))
        .unwrap();
    builder.build_unconditional_branch(rn).unwrap();
    builder.position_at_end(rn);
    let run = builder
        .build_load(i32t, runp, "run.n")
        .unwrap()
        .into_int_value();
    builder
        .build_store(runp, builder.build_int_add(run, c(1), "run1").unwrap())
        .unwrap();
    builder.build_unconditional_branch(rc).unwrap();
    // the tick's clock: one message, the last run's result
    builder.position_at_end(rd);
    let fired = builder
        .build_load(i32t, firedp, "fired.v")
        .unwrap()
        .into_int_value();
    let any = builder
        .build_int_compare(IntPredicate::NE, fired, c(0), "any")
        .unwrap();
    builder.build_conditional_branch(any, out, ret).unwrap();
    builder.position_at_end(out);
    let res = builder
        .build_load(f32t, resp, "res.v")
        .unwrap()
        .into_float_value();
    emit_pd_env_out(module, builder, f, base, lay, e.target, res, ret);
}

/// `pdlang_qthr<k>(base, x, ts)`, Pd 0.56-5's `threshold_tilde_perform` (`d_ctl.c:804-840`)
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
    q: &pdlang_control::control::QueuePlan,
    lay: &QLayout,
    k: usize,
) -> FunctionValue<'ctx> {
    let llctx = module.get_context();
    let i32t = llctx.i32_type();
    let f32t = llctx.f32_type();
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
    let entry = llctx.append_basic_block(f, "entry");
    let first = llctx.append_basic_block(f, "first");
    let look = llctx.append_basic_block(f, "look");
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
    emit_thr_start(module, builder, f, base, lay, t, look, ret);
    // looking for a crossing in this tick?
    builder.position_at_end(look);
    emit_thr_scan(module, builder, f, base, lay, t, x, ret);
    // the tick's last sample: queue a marked clock now, in the per-sample call order (Pd's DSP order)
    builder.position_at_end(ret);
    let tail_q = llctx.append_basic_block(f, "tail.q");
    let done = llctx.append_basic_block(f, "done");
    let is_last = builder
        .build_int_compare(IntPredicate::EQ, lo6, i32t.const_int(63, false), "islast")
        .unwrap();
    builder
        .build_conditional_branch(is_last, tail_q, done)
        .unwrap();
    builder.position_at_end(tail_q);
    emit_thr_end(module, builder, f, base, lay, t, done);
    builder.position_at_end(done);
    builder.build_return(None).unwrap();
    f
}

/// The pd `threshold~` kernels' parts (`build_pd_thr_kernel`, `build_pd_thr_part_kernels`): one of its state cells.
fn thr_cell<'ctx>(
    builder: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    lay: &QLayout,
    t: &pdlang_control::control::QThr,
    o: u32,
    nm: &str,
) -> PointerValue<'ctx> {
    qwc(builder, base, lay.cw((t.cell.get() + o) as usize), nm)
}

/// `threshold~`'s tick start, from the builder's block: with dead time left it loses `x_msecpertick` and the tick
/// looks for no crossing (on to `dead_to`); else the tick looks (on to `live_to`).
#[allow(clippy::too_many_arguments)]
fn emit_thr_start<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f: FunctionValue<'ctx>,
    base: PointerValue<'ctx>,
    lay: &QLayout,
    t: &pdlang_control::control::QThr,
    live_to: inkwell::basic_block::BasicBlock<'ctx>,
    dead_to: inkwell::basic_block::BasicBlock<'ctx>,
) {
    use pdlang_control::control::{THR_ACTIVE, THR_WAIT};
    let llctx = module.get_context();
    let f32t = llctx.f32_type();
    let f64t = llctx.f64_type();
    let cell = |o: u32, nm: &str| thr_cell(builder, base, lay, t, o, nm);
    let ld = |o: u32, nm: &str| {
        builder
            .build_load(f32t, cell(o, nm), nm)
            .unwrap()
            .into_float_value()
    };
    let dead = llctx.append_basic_block(f, "dead");
    let live = llctx.append_basic_block(f, "live");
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
    builder.build_unconditional_branch(dead_to).unwrap();
    builder.position_at_end(live);
    builder
        .build_store(cell(THR_ACTIVE, "actp1"), f32t.const_float(1.0))
        .unwrap();
    builder.build_unconditional_branch(live_to).unwrap();
}

/// `threshold~`'s sample `x`, from the builder's block, then on to `next`: while the tick looks, high state and
/// `x < lo`, or low state and `x >= hi`, flips the state, sets the dead time, stops the tick's looking and marks the
/// clock (one per tick at most, Pd's `goto done`).
#[allow(clippy::too_many_arguments)]
fn emit_thr_scan<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f: FunctionValue<'ctx>,
    base: PointerValue<'ctx>,
    lay: &QLayout,
    t: &pdlang_control::control::QThr,
    x: FloatValue<'ctx>,
    next: inkwell::basic_block::BasicBlock<'ctx>,
) {
    use pdlang_control::control::{
        THR_ACTIVE, THR_FIRED, THR_HI, THR_HIDEAD, THR_LO, THR_LODEAD, THR_STATE, THR_WAIT,
    };
    let llctx = module.get_context();
    let f32t = llctx.f32_type();
    let cell = |o: u32, nm: &str| thr_cell(builder, base, lay, t, o, nm);
    let ld = |o: u32, nm: &str| {
        builder
            .build_load(f32t, cell(o, nm), nm)
            .unwrap()
            .into_float_value()
    };
    let scan = llctx.append_basic_block(f, "scan");
    let high = llctx.append_basic_block(f, "high");
    let lowb = llctx.append_basic_block(f, "low");
    let fire = llctx.append_basic_block(f, "fire");
    let ret = next;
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
}

/// `threshold~`'s tick end, from the builder's block, then on to `done`: a marked clock is cleared and queued at Pd's
/// time `A` (it runs at the next tick start).
fn emit_thr_end<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f: FunctionValue<'ctx>,
    base: PointerValue<'ctx>,
    lay: &QLayout,
    t: &pdlang_control::control::QThr,
    done: inkwell::basic_block::BasicBlock<'ctx>,
) {
    use pdlang_control::control::THR_FIRED;
    let llctx = module.get_context();
    let f32t = llctx.f32_type();
    let cell = |o: u32, nm: &str| thr_cell(builder, base, lay, t, o, nm);
    let ld = |o: u32, nm: &str| {
        builder
            .build_load(f32t, cell(o, nm), nm)
            .unwrap()
            .into_float_value()
    };
    let tail_go = llctx.append_basic_block(f, "tail.go");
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
}

/// The parts of `pdlang_qthr<k>` a block loop's run calls apart (abi.rs `emit_block_loop`, `QueueRt::pd_tick_parts`),
/// so no sample tests its place in the tick: `pdlang_qthrstart<k>(base)`, the tick start, after the run header's
/// deliveries of a run that starts a tick (they are every message that reaches it before the tick's first sample);
/// `pdlang_qthrscan<k>(base, x)`, each sample; `pdlang_qthrend<k>(base)`, the tick end, after a run that ends a tick.
/// The clock keeps its queue time (Pd's `A`, which only a tick start advances) and its place among the tick's other
/// env~ / threshold~ clocks, which the run's end queues in the per-sample call order.
fn build_pd_thr_part_kernels<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    q: &pdlang_control::control::QueuePlan,
    lay: &QLayout,
    k: usize,
) -> [FunctionValue<'ctx>; 3] {
    let llctx = module.get_context();
    let f32t = llctx.f32_type();
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let t = &q.thrs[k];
    let mk = |nm: &str, with_x: bool| {
        let ps: Vec<inkwell::types::BasicMetadataTypeEnum> = if with_x {
            vec![ptrt.into(), f32t.into()]
        } else {
            vec![ptrt.into()]
        };
        let f = module.add_function(
            &format!("pdlang_qthr{}{}", nm, k),
            llctx.void_type().fn_type(&ps, false),
            Some(Linkage::Internal),
        );
        builder.position_at_end(llctx.append_basic_block(f, "entry"));
        let ret = llctx.append_basic_block(f, "ret");
        (f, f.get_nth_param(0).unwrap().into_pointer_value(), ret)
    };
    let (fs, base, ret) = mk("start", false);
    emit_thr_start(module, builder, fs, base, lay, t, ret, ret);
    builder.position_at_end(ret);
    builder.build_return(None).unwrap();
    let (fc, base, ret) = mk("scan", true);
    let x = fc.get_nth_param(1).unwrap().into_float_value();
    emit_thr_scan(module, builder, fc, base, lay, t, x, ret);
    builder.position_at_end(ret);
    builder.build_return(None).unwrap();
    let (fe, base, ret) = mk("end", false);
    emit_thr_end(module, builder, fe, base, lay, t, ret);
    builder.position_at_end(ret);
    builder.build_return(None).unwrap();
    [fs, fc, fe]
}

/// `pdlang_qsnapend<k>(base, x)` for a pd-mode `snapshot~` (not `vsnapshot~` or `print~`): `x`, the tick's last sample,
/// into the value cell. A block loop's run keeps its last input and calls this after a run that ends a tick (abi.rs
/// `emit_block_loop`), where `pdlang_qsnap<k>` selects per sample; a bang reads the cell only in a run's header.
fn build_pd_snap_end_kernel<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    q: &pdlang_control::control::QueuePlan,
    lay: &QLayout,
    k: usize,
) -> FunctionValue<'ctx> {
    let llctx = module.get_context();
    let f32t = llctx.f32_type();
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let f = module.add_function(
        &format!("pdlang_qsnapend{}", k),
        llctx
            .void_type()
            .fn_type(&[ptrt.into(), f32t.into()], false),
        Some(Linkage::Internal),
    );
    let base = f.get_nth_param(0).unwrap().into_pointer_value();
    let x = f.get_nth_param(1).unwrap().into_float_value();
    builder.position_at_end(llctx.append_basic_block(f, "entry"));
    let vp = qwc(builder, base, lay.cw(q.snaps[k].cell.index()), "snap.vp");
    builder.build_store(vp, x).unwrap();
    builder.build_return(None).unwrap();
    f
}

/// `pdlang_qtpdone<k>(base, x, ts)` for a done-connected pd-mode `tabplay~`, called once
/// per sample after its signal (`ts` = the sample + 1) with `x` != 0 when this sample's step reached the play's end
/// (`phase + nxfer >= endphase` in Pd's `tabplay_tilde_perform`, d_array.c). That marks the fired cell; at the tick's
/// last sample a marked cell is cleared and the clock (`clock_delay(x_clock, 0)` during `dsp_tick`) is queued at Pd's
/// time `A`, so `tabplay_tilde_tick`'s bang leaves the right outlet at the next tick start, one per tick at most, in
/// the per-sample call order among the tick's env~ / threshold~ clocks (Pd's DSP order).
fn build_pd_tabpdone_kernel<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    q: &pdlang_control::control::QueuePlan,
    lay: &QLayout,
    k: usize,
) -> FunctionValue<'ctx> {
    let llctx = module.get_context();
    let i32t = llctx.i32_type();
    let f32t = llctx.f32_type();
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let t = &q.tabp_dones[k];
    let f = module.add_function(
        &format!("pdlang_qtpdone{}", k),
        llctx
            .void_type()
            .fn_type(&[ptrt.into(), f32t.into(), i32t.into()], false),
        Some(Linkage::Internal),
    );
    let base = f.get_nth_param(0).unwrap().into_pointer_value();
    let x = f.get_nth_param(1).unwrap().into_float_value();
    let ts = f.get_nth_param(2).unwrap().into_int_value();
    let entry = llctx.append_basic_block(f, "entry");
    let mark = llctx.append_basic_block(f, "mark");
    let tail = llctx.append_basic_block(f, "tail");
    let tail_q = llctx.append_basic_block(f, "tail.q");
    let tail_go = llctx.append_basic_block(f, "tail.go");
    let done = llctx.append_basic_block(f, "done");
    builder.position_at_end(entry);
    let cp = qwc(builder, base, lay.cw(t.cell.index()), "tpd.cp");
    let hit = builder
        .build_float_compare(
            inkwell::FloatPredicate::ONE,
            x,
            f32t.const_float(0.0),
            "tpd.hit",
        )
        .unwrap();
    builder.build_conditional_branch(hit, mark, tail).unwrap();
    builder.position_at_end(mark);
    builder.build_store(cp, f32t.const_float(1.0)).unwrap();
    builder.build_unconditional_branch(tail).unwrap();
    builder.position_at_end(tail);
    let sm1 = builder
        .build_int_sub(ts, i32t.const_int(1, false), "tpd.sm1")
        .unwrap();
    let lo6 = builder
        .build_and(sm1, i32t.const_int(63, false), "tpd.lo6")
        .unwrap();
    let is_last = builder
        .build_int_compare(IntPredicate::EQ, lo6, i32t.const_int(63, false), "tpd.last")
        .unwrap();
    builder
        .build_conditional_branch(is_last, tail_q, done)
        .unwrap();
    builder.position_at_end(tail_q);
    let fired = builder
        .build_load(f32t, cp, "tpd.fired")
        .unwrap()
        .into_float_value();
    let isf = builder
        .build_float_compare(
            inkwell::FloatPredicate::ONE,
            fired,
            f32t.const_float(0.0),
            "tpd.isf",
        )
        .unwrap();
    builder
        .build_conditional_branch(isf, tail_go, done)
        .unwrap();
    builder.position_at_end(tail_go);
    builder.build_store(cp, f32t.const_float(0.0)).unwrap();
    if q.pd {
        pd_queue_now(module, builder, f, base, lay, t.target, &[]);
    } else {
        // hvcc mode's queue is stamped in samples: `ts` is the next tick's first sample, which is where Pd runs the
        // clock.
        hv_q_push(module, builder, base, lay, ts, t.target, &[]);
    }
    builder.build_unconditional_branch(done).unwrap();
    builder.position_at_end(done);
    builder.build_return(None).unwrap();
    f
}

/// `pdlang_qbang<k>(base, x, ts)` for a pd-mode `bang~`, called once per sample (`ts` = the sample + 1; `x` is
/// unused, the signature is the other clock kernels'). Pd's `bang_tilde_perform` (d_misc.c:97-102) is
/// `clock_delay(x_clock, 0)` in every `dsp_tick`, so at the tick's last sample the clock is queued at Pd's time `A`
/// and `bang_tilde_tick`'s bang leaves the outlet at the next tick start, in the per-sample call order among the
/// tick's other clocks (Pd's DSP order). There is no state: the condition of the `tabplay~` done clock is always true.
fn build_pd_bang_kernel<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    q: &pdlang_control::control::QueuePlan,
    lay: &QLayout,
    k: usize,
) -> FunctionValue<'ctx> {
    let llctx = module.get_context();
    let i32t = llctx.i32_type();
    let f32t = llctx.f32_type();
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let t = &q.bangs[k];
    let f = module.add_function(
        &format!("pdlang_qbang{}", k),
        llctx
            .void_type()
            .fn_type(&[ptrt.into(), f32t.into(), i32t.into()], false),
        Some(Linkage::Internal),
    );
    let base = f.get_nth_param(0).unwrap().into_pointer_value();
    let ts = f.get_nth_param(2).unwrap().into_int_value();
    let entry = llctx.append_basic_block(f, "entry");
    let go = llctx.append_basic_block(f, "go");
    let done = llctx.append_basic_block(f, "done");
    builder.position_at_end(entry);
    let sm1 = builder
        .build_int_sub(ts, i32t.const_int(1, false), "bng.sm1")
        .unwrap();
    let lo6 = builder
        .build_and(sm1, i32t.const_int(63, false), "bng.lo6")
        .unwrap();
    let is_last = builder
        .build_int_compare(IntPredicate::EQ, lo6, i32t.const_int(63, false), "bng.last")
        .unwrap();
    builder.build_conditional_branch(is_last, go, done).unwrap();
    builder.position_at_end(go);
    pd_queue_now(module, builder, f, base, lay, t.target, &[]);
    builder.build_unconditional_branch(done).unwrap();
    builder.position_at_end(done);
    builder.build_return(None).unwrap();
    f
}

/// A pd-mode `print~`'s kernel, `pdlang_qsnap<k>(base, x, ts, ctx)` (Pd's `print_perform`, `d_misc.c:22-49`). Every call
/// stores this sample, `x` (zero for a `print~` with no signal), in the stage at its place in the tick. At the tick's
/// last sample (`ts` is this sample + 1, a multiple of 64 there) a count above 0 is decremented and the block is
/// posted: the text `label:` and eight rows of eight `%.4g` values, each followed by two spaces, every line ended by a
/// newline, is built in the plan's text cells by [`super::fmt_g::fmt_g4_fn`] and handed to
/// `pdlang_host_print_str(ctx, ts, text)`. The count cell holds a float, read as Pd's `int` (`fptosi.sat`: a NaN is 0,
/// a negative or a fraction below 1 arms nothing).
fn build_print_kernel<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    q: &pdlang_control::control::QueuePlan,
    lay: &QLayout,
    k: usize,
) -> FunctionValue<'ctx> {
    use pdlang_control::control::{PRINT_N, PRINT_ROW, PRINT_STAGE, PRINT_TEXT};
    let llctx = module.get_context();
    let i8t = llctx.i8_type();
    let i32t = llctx.i32_type();
    let f32t = llctx.f32_type();
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let s = &q.snaps[k];
    let label = s.print.as_deref().expect("a print~");
    let f = module.add_function(
        &format!("pdlang_qsnap{}", k),
        llctx
            .void_type()
            .fn_type(&[ptrt.into(), f32t.into(), i32t.into(), ptrt.into()], false),
        Some(Linkage::Internal),
    );
    let base = f.get_nth_param(0).unwrap().into_pointer_value();
    let x = f.get_nth_param(1).unwrap().into_float_value();
    let ts = f.get_nth_param(2).unwrap().into_int_value();
    let pctx = f.get_nth_param(3).unwrap().into_pointer_value();
    let c32 = |v: u64| i32t.const_int(v, false);
    let entry = llctx.append_basic_block(f, "entry");
    let bpost = llctx.append_basic_block(f, "post");
    let bemit = llctx.append_basic_block(f, "emit");
    let bhead = llctx.append_basic_block(f, "head");
    let bbody = llctx.append_basic_block(f, "body");
    let bdone = llctx.append_basic_block(f, "done");
    let bret = llctx.append_basic_block(f, "ret");
    builder.position_at_end(entry);
    // the stage takes this sample
    let i = builder
        .build_and(
            builder.build_int_sub(ts, c32(1), "pt.t1").unwrap(),
            c32((PRINT_N - 1) as u64),
            "pt.i",
        )
        .unwrap();
    let stage = lay.cw((s.cell.get() + PRINT_STAGE) as usize);
    let w = builder.build_int_add(i, c32(stage as u64), "pt.w").unwrap();
    builder
        .build_store(qw(builder, base, w, "pt.sp"), x)
        .unwrap();
    let low = builder
        .build_and(ts, c32((PRINT_N - 1) as u64), "pt.low")
        .unwrap();
    let last = builder
        .build_int_compare(IntPredicate::EQ, low, c32(0), "pt.last")
        .unwrap();
    builder.build_conditional_branch(last, bpost, bret).unwrap();
    // the tick's last sample: a count above 0 posts
    builder.position_at_end(bpost);
    let cp = qwc(builder, base, lay.cw(s.cell.index()), "pt.cp");
    let cf = builder
        .build_load(f32t, cp, "pt.cf")
        .unwrap()
        .into_float_value();
    let nm = "llvm.fptosi.sat.i32.f32";
    let sat = module
        .get_function(nm)
        .unwrap_or_else(|| module.add_function(nm, i32t.fn_type(&[f32t.into()], false), None));
    let cnt = builder
        .build_call(sat, &[cf.into()], "pt.cnt")
        .unwrap()
        .try_as_basic_value()
        .basic()
        .expect("int")
        .into_int_value();
    let armed = builder
        .build_int_compare(IntPredicate::SGT, cnt, c32(0), "pt.armed")
        .unwrap();
    builder
        .build_conditional_branch(armed, bemit, bret)
        .unwrap();
    builder.position_at_end(bemit);
    let left = builder.build_int_sub(cnt, c32(1), "pt.left").unwrap();
    let leftf = builder
        .build_signed_int_to_float(left, f32t, "pt.leftf")
        .unwrap();
    builder.build_store(cp, leftf).unwrap();
    let buf = qwc(
        builder,
        base,
        lay.cw((s.cell.get() + PRINT_TEXT) as usize),
        "pt.buf",
    );
    let at = |p: IntValue<'ctx>, nm: &str| -> PointerValue<'ctx> {
        // SAFETY: every offset the kernel forms is inside the plan's text cells (`print_text_bytes`).
        unsafe { builder.build_in_bounds_gep(i8t, buf, &[p], nm) }.unwrap()
    };
    // `label:` and its newline
    let head: Vec<u8> = label.bytes().chain(*b":\n").collect();
    for (j, b) in head.iter().enumerate() {
        builder
            .build_store(at(c32(j as u64), "pt.hp"), i8t.const_int(*b as u64, false))
            .unwrap();
    }
    let jp = super::entry_alloca(builder, i32t, "pt.j");
    let pp = super::entry_alloca(builder, i32t, "pt.pos");
    builder.build_store(jp, c32(0)).unwrap();
    builder.build_store(pp, c32(head.len() as u64)).unwrap();
    builder.build_unconditional_branch(bhead).unwrap();
    // the 64 values: `%.4g`, two spaces, and a newline after the eighth of a row
    builder.position_at_end(bhead);
    let j = builder
        .build_load(i32t, jp, "pt.jv")
        .unwrap()
        .into_int_value();
    let more = builder
        .build_int_compare(IntPredicate::ULT, j, c32(PRINT_N as u64), "pt.more")
        .unwrap();
    builder
        .build_conditional_branch(more, bbody, bdone)
        .unwrap();
    builder.position_at_end(bbody);
    let pos = builder
        .build_load(i32t, pp, "pt.posv")
        .unwrap()
        .into_int_value();
    let vw = builder
        .build_int_add(j, c32(stage as u64), "pt.vw")
        .unwrap();
    let v = builder
        .build_load(f32t, qw(builder, base, vw, "pt.vp"), "pt.v")
        .unwrap();
    let fmt = super::fmt_g::fmt_g4_fn(module);
    let n = builder
        .build_call(fmt, &[at(pos, "pt.dst").into(), v.into()], "pt.n")
        .unwrap()
        .try_as_basic_value()
        .basic()
        .expect("int")
        .into_int_value();
    let p1 = builder.build_int_add(pos, n, "pt.p1").unwrap();
    let sp = i8t.const_int(b' ' as u64, false);
    builder.build_store(at(p1, "pt.s1"), sp).unwrap();
    let p1b = builder.build_int_add(p1, c32(1), "pt.p1b").unwrap();
    builder.build_store(at(p1b, "pt.s2"), sp).unwrap();
    let p2 = builder.build_int_add(p1, c32(2), "pt.p2").unwrap();
    // The newline is stored after every value and overwritten by the next one unless it ended a row.
    builder
        .build_store(at(p2, "pt.nl"), i8t.const_int(b'\n' as u64, false))
        .unwrap();
    let eighth = builder
        .build_int_compare(
            IntPredicate::EQ,
            builder
                .build_and(j, c32((PRINT_ROW - 1) as u64), "pt.jr")
                .unwrap(),
            c32((PRINT_ROW - 1) as u64),
            "pt.eighth",
        )
        .unwrap();
    let nl = builder.build_int_z_extend(eighth, i32t, "pt.nlz").unwrap();
    let p3 = builder.build_int_add(p2, nl, "pt.p3").unwrap();
    builder.build_store(pp, p3).unwrap();
    builder
        .build_store(jp, builder.build_int_add(j, c32(1), "pt.j1").unwrap())
        .unwrap();
    builder.build_unconditional_branch(bhead).unwrap();
    // the NUL and the call
    builder.position_at_end(bdone);
    let end = builder
        .build_load(i32t, pp, "pt.end")
        .unwrap()
        .into_int_value();
    builder
        .build_store(at(end, "pt.nul"), i8t.const_zero())
        .unwrap();
    builder
        .build_call(
            super::rt::print_str_hook(module),
            &[pctx.into(), ts.into(), buf.into()],
            "",
        )
        .unwrap();
    builder.build_unconditional_branch(bret).unwrap();
    builder.position_at_end(bret);
    builder.build_return(None).unwrap();
    f
}

/// `pdlang_qsnap<k>(base, x, ts)`: __hv_sample_f HV_SIMD_NONE: if
/// the snapshot~'s armed cell is set, clear it and queue ONE float `x` (this sample's input) for its target at `ts`
/// (= this sample + 1) with the next insertion number (equal-ts FIFO, [M1]) -- the same queue insertion as the env~
/// kernel and `pdlang_q_push`. A snapshot~ holds at most one pending message (its capacity is reserved).
fn build_snap_kernel<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    q: &pdlang_control::control::QueuePlan,
    lay: &QLayout,
    k: usize,
) -> FunctionValue<'ctx> {
    if q.pd && q.snaps[k].print.is_some() {
        return build_print_kernel(module, builder, q, lay, k);
    }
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
    if q.pd && s.vsnap {
        use pdlang_control::control::{VSNAP_HELD, VSNAP_N, VSNAP_XT};
        // Pd's `vsnapshot_tilde_perform` (`d_ctl.c:535-546`) copies the tick's block to `x_vec` and stamps `x_time` with
        // the tick end (`pd_systime` during `dsp_tick`: the queue's `A`, which the tick's start already advanced). A
        // bang (qsim.rs `pd_vsnap_msg`) reads the published block, so the stage takes this sample at its place in the
        // tick and the last sample of the tick publishes it. `ts` is this sample + 1.
        let bpub = llctx.append_basic_block(f, "publish");
        let bret = llctx.append_basic_block(f, "ret");
        let i = builder
            .build_and(
                builder
                    .build_int_sub(ts, i32t.const_int(1, false), "vs.t1")
                    .unwrap(),
                i32t.const_int((VSNAP_N - 1) as u64, false),
                "vs.i",
            )
            .unwrap();
        let w = builder
            .build_int_add(
                i,
                i32t.const_int(lay.cw(s.cell.index()) as u64, false),
                "vs.w",
            )
            .unwrap();
        builder
            .build_store(qw(builder, base, w, "vs.sp"), x)
            .unwrap();
        let low = builder
            .build_and(ts, i32t.const_int((VSNAP_N - 1) as u64, false), "vs.low")
            .unwrap();
        let last = builder
            .build_int_compare(IntPredicate::EQ, low, i32t.const_zero(), "vs.last")
            .unwrap();
        builder.build_conditional_branch(last, bpub, bret).unwrap();
        builder.position_at_end(bpub);
        let i64t = llctx.i64_type();
        builder
            .build_memcpy(
                qwc(
                    builder,
                    base,
                    lay.cw((s.cell.get() + VSNAP_HELD) as usize),
                    "vs.hp",
                ),
                4,
                qwc(builder, base, lay.cw(s.cell.index()), "vs.stp"),
                4,
                i64t.const_int(4 * VSNAP_N as u64, false),
            )
            .map_err(|e| format!("vsnapshot~ publish: {}", e))
            .unwrap();
        for k in 0..2 {
            let a = builder
                .build_load(i32t, qwc(builder, base, lay.pd + QP_A + k, "vs.ap"), "vs.a")
                .unwrap();
            builder
                .build_store(
                    qwc(
                        builder,
                        base,
                        lay.cw((s.cell.get() + VSNAP_XT) as usize) + k,
                        "vs.xp",
                    ),
                    a,
                )
                .unwrap();
        }
        builder.build_unconditional_branch(bret).unwrap();
        builder.position_at_end(bret);
        builder.build_return(None).unwrap();
        return f;
    }
    if q.pd {
        // Pd's `snapshot_tilde_perform` (`d_ctl.c:454-463`, `:476` `s_vec + n - 1`)
        // stores the LAST sample of every 64-sample tick into the value cell; a bang outputs the cell at once
        // (qsim.rs `pd_snap_msg`), so this kernel never queues. `ts` is this sample + 1: the last sample of a tick
        // is the one with `ts & 63 == 0`.
        let vp = qwc(builder, base, lay.cw(s.cell.index()), "snap.vp");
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
    let ap = qwc(builder, base, lay.cw(s.cell.index()), "snap.ap");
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
    // queue it (hvcc's sorted list; one node per snapshot~ is reserved in the capacity)
    hv_q_push(module, builder, base, lay, ts, s.target, &[x.into()]);
    builder.build_return(None).unwrap();
    f
}

/// `pdlang_env<k>(base, x, ts)`, sEnv_process HV_SIMD_NONE for ONE frame:
/// buffer[n] = x * x; n += 1; at n >= window: sum = 0.0f; sum += h[i] * buffer[i]
/// for i in index order (fmul then fadd, no contraction); dB = 4.342944819032518f * logf(sum) + 100.0f (target
/// libm `logf`, nobuiltin), max(dB, 0) (`rms < 0.0f ? 0.0f : rms`); the message is queued as this env~'s
/// target with timestamp `ts` (= the block start + 1, [Q1]) and the next insertion number (FIFO), exactly like
/// `pdlang_q_push`; then buffer[0 .. n - period) = buffer[period .. n) (forward copy) and n -= period.
fn build_env_kernel<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    q: &pdlang_control::control::QueuePlan,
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
    // queue it (hvcc's sorted list; env nodes are reserved in the capacity, one per env~)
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

/// hvcc mode: the host target `pdlang_process` posts its `__hv_bang~` bang to ([`emit_hv_bang_post`]), the last
/// target of that name that takes a bang (`QTarget::host_takes(0)`), or None (pd modes, no such receiver).
pub(super) fn hv_bang_target(q: &pdlang_control::control::QueuePlan) -> Option<u32> {
    if q.pd {
        return None;
    }
    let h = pdlang_control::control::hv_hash_str("__hv_bang~");
    q.targets
        .iter()
        .rposition(|tg| tg.host == Some(h) && tg.host_takes(0))
        .map(|k| k as u32)
}

/// `pdlang_q_push(base, now, target, delay_ms, floats, n) -> i32`, the queueing of a host message (docs/STATE-ABI.md
/// "Host message input"), shared by `pdlang_send` (by index) and the `__hv_bang~` post once the target is chosen and
/// the count checked ([`emit_q_push`]). `target` is a host target that takes `n` floats (`QTarget::host_takes`);
/// `floats` holds them. hvcc's `HeavyContext::sendMessageToReceiver` + the drain at the next process() (quotes [Q1]
/// [Q3] [Q4]): ts = now + (hv_uint32_t)(max(0, delay_ms) * (sr / 1000.0)) in f64; the message is queued with the next
/// insertion number (FIFO behind everything already queued), so it runs at its ts in queue order. The node's payload
/// is the floats in words 0..n and the message header in word N (`QTarget::host_hdr_word`), which the target's body
/// branches on. Returns 1 queued, 0 when `QueuePlan::host_nodes` host messages (`--max-host-pending`) are already
/// pending (hvcc's full input queue
/// returns false). In a plan with a symbol or selector arm ([`host_sel_table`] not empty: the pd modes at
/// `--host-atoms=all`) the function takes a 7th argument, the header `pdlang_send` computed (its atoms' kinds and a
/// symbol atom 0's id, `QTarget::host_sym_header`), and `floats` holds each atom's word (a symbol's id as its f32
/// value); every other plan computes the all-float header from `n`.
pub(super) fn build_queue_push<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    q: &pdlang_control::control::QueuePlan,
    lay: &QLayout,
) -> FunctionValue<'ctx> {
    let llctx = module.get_context();
    let i32t = llctx.i32_type();
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let mut params: Vec<inkwell::types::BasicMetadataTypeEnum> = vec![
        ptrt.into(),
        i32t.into(),
        i32t.into(),
        llctx.f64_type().into(),
        ptrt.into(),
        i32t.into(),
    ];
    let hdr_arg = !host_sel_table(q).is_empty() || gui_typed_headers(q);
    if hdr_arg {
        params.push(i32t.into());
    }
    let fty = i32t.fn_type(&params, false);
    let f = module.add_function("pdlang_q_push", fty, Some(Linkage::Internal));
    // One copy for `pdlang_send` and `pdlang_process`'s `__hv_bang~` post: inlined into each, it would add its code
    // (about 300 B of M4 `.text`) per caller.
    let noinline = inkwell::attributes::Attribute::get_named_enum_kind_id("noinline");
    f.add_attribute(
        inkwell::attributes::AttributeLoc::Function,
        llctx.create_enum_attribute(noinline, 0),
    );
    let p = |i: u32| f.get_nth_param(i).unwrap();
    let entry = llctx.append_basic_block(f, "entry");
    builder.position_at_end(entry);
    emit_q_push(
        module,
        builder,
        f,
        q,
        lay,
        [p(0).into_pointer_value(), p(4).into_pointer_value()],
        [
            p(1).into_int_value(),
            p(2).into_int_value(),
            p(5).into_int_value(),
        ],
        p(3).into_float_value(),
        hdr_arg.then(|| p(6).into_int_value()),
    );
    f
}

/// The descriptor index table of `pdlang_send` (docs/DESIGN-host-abi.md sections 4 and 5): per `QueuePlan::params`
/// entry, the host target of an input entry (type 0, 2 or 4) and the messages of floats it takes. hvcc mode packs it
/// as `target | (npay - lo) << 16 | lo << 24` where `lo` is 0 for a target that takes a bang (n = 0) and 1 otherwise,
/// so a count `n` is taken iff `n - lo <= npay - lo` unsigned (`QTarget::host_takes`). The pd modes pack the kind
/// mask: `target | mask << 16`, bit `n` of `mask` set iff the target takes `n` floats (`n` = 0: a bang, 0..=N with
/// N = `--max-host-atoms`, bits 16-28); a message whose atom 0 is a symbol is matched in [`host_sel_table`] instead. -1 for an output entry, and
/// for an input entry whose name has no host target (a `QueuePlan::no_host_input` name). A host receiver has one
/// target, so one target has the entry's hash; were there several, the entry takes the last.
pub(super) fn host_index_table(q: &pdlang_control::control::QueuePlan) -> Vec<i32> {
    let masked = q.pd || !host_sel_table(q).is_empty();
    q.params
        .iter()
        .map(|p| {
            if !matches!(p.ptype, 0 | 2 | 4) {
                return -1;
            }
            match q
                .targets
                .iter()
                .enumerate()
                .rev()
                .find(|(_, tg)| tg.host == Some(p.hash) && tg.gui_in.is_none())
            {
                Some((k, tg)) => {
                    // The queue refuses a plan past MAX_QUEUE_TARGETS (1024) targets, which pdlang-control checks
                    // statically is at most 2^16: the index fits its 16 bits.
                    assert!(
                        k < 1 << 16,
                        "host target index {k} past the table's 16 bits"
                    );
                    if masked {
                        let mask = (0..=q.host_atoms())
                            .filter(|n| tg.host_takes(*n))
                            .fold(0u32, |m, n| m | 1 << n);
                        return (k as u32 | mask << 16) as i32;
                    }
                    let lo = u32::from(!tg.host_takes(0));
                    (k as u32 | tg.npay.saturating_sub(lo) << 16 | lo << 24) as i32
                }
                None => -1,
            }
        })
        .collect()
}

/// A `-fhost-gui` input entry at run time ([`QueueRt::gui_in`]): the box's table index, its index word
/// ([`gui_input_word`]), its clip and the kinds of atom it takes (`QGuiIn::kinds`: bit 0 a float, bit 1 a symbol).
pub(super) type GuiInEntry = (u32, i32, Option<(f32, f32)>, u32);

/// Bit 29 of a `-fhost-gui` index word ([`gui_input_word`]): a `msg` box, which only `pdlang_box_click` queues to.
pub(super) const GUI_WORD_CLICK: u32 = 1 << 29;
/// Bit 30 of a `-fhost-gui` index word: a radio, whose float is truncated to an integer before its clip.
pub(super) const GUI_WORD_TRUNC: u32 = 1 << 30;

/// The rodata index word of a `-fhost-gui` input entry (docs/DESIGN-host-gui.md section 4, "Index addressing"), as
/// `pdlang_send`'s pd-mode word ([`host_index_table`]): `target | mask << 16`, `mask` bit `n` set iff the target takes
/// `n` floats (bits 16-28, `--max-host-atoms` at most 12), plus [`GUI_WORD_CLICK`] and [`GUI_WORD_TRUNC`]. A listed
/// box without an input target has the word -1.
pub(super) fn gui_input_word(target: u32, mask: u32, trunc: bool, click: bool) -> i32 {
    assert!(
        target < 1 << 16 && mask < 1 << 13,
        "a -fhost-gui index word past its fields"
    );
    let mut w = target | mask << 16;
    if trunc {
        w |= GUI_WORD_TRUNC;
    }
    if click {
        w |= GUI_WORD_CLICK;
    }
    w as i32
}

/// Does a `-fhost-gui` input target take a message whose header is not floats only or the bang (a `symbolatom`'s
/// symbol, a `listbox`'s atoms)? Then `pdlang_q_push` takes the header `pdlang_gui_input` builds from the atoms.
fn gui_typed_headers(q: &pdlang_control::control::QueuePlan) -> bool {
    use pdlang_control::control::QTarget;
    q.targets.iter().any(|tg| {
        tg.gui_in.is_some()
            && tg
                .host_hdrs
                .iter()
                .any(|h| *h != QTarget::host_header(*h & 0xff))
    })
}

/// The second kind table of `pdlang_send` (docs/DESIGN-host-abi.md section 5): `(target, header)` of every host
/// target's arm whose message is not floats only or the bang (a symbol anywhere, `symbol S`, a selector,
/// `QTarget::host_sym_header`; in hvcc mode also a bang element among others), in target order. Such a message is
/// taken iff its target and header are a pair of it. Empty for a plan with no such arm (every plan at
/// `--host-atoms=float`). Past `--max-host-atoms` 4 a symbol-led arm's header holds no id: its entry is one per
/// (header, atom 0's id) of `QTarget::host_sels`, the third field the id, which the message's word 0 must hold
/// (its f32 value); every other entry's third field is `None`. A `-fhost-gui` input target is not listed:
/// `pdlang_send` never finds one ([`gui_typed_headers`]).
pub(super) fn host_sel_table(
    q: &pdlang_control::control::QueuePlan,
) -> Vec<(u32, u32, Option<u32>)> {
    use pdlang_control::control::QTarget;
    q.targets
        .iter()
        .enumerate()
        .filter(|(_, tg)| tg.host.is_some() && tg.gui_in.is_none())
        .flat_map(|(k, tg)| {
            tg.host_hdrs
                .iter()
                .filter(|h| **h != QTarget::host_header(**h & 0xff))
                .flat_map(move |h| {
                    let ids: Vec<Option<u32>> = tg
                        .host_sels
                        .iter()
                        .filter(|(sh, _)| sh == h)
                        .map(|(_, id)| Some(*id))
                        .collect();
                    let ids = if ids.is_empty() { vec![None] } else { ids };
                    ids.into_iter().map(move |id| (k as u32, *h, id))
                })
        })
        .collect()
}

/// `QTarget::host_header(n)` at run time: `n | (((1 << 2n) - 1) & 0x55555555) << 8`, the header of `n` floats.
pub(super) fn host_float_header<'ctx>(
    builder: &Builder<'ctx>,
    n: IntValue<'ctx>,
) -> IntValue<'ctx> {
    let i32t = n.get_type();
    let one = i32t.const_int(1, false);
    let n2 = builder.build_left_shift(n, one, "hn2").unwrap();
    let km = builder
        .build_int_sub(builder.build_left_shift(one, n2, "hk").unwrap(), one, "hkm")
        .unwrap();
    let kinds = builder
        .build_and(km, i32t.const_int(0x5555_5555, false), "hkd")
        .unwrap();
    let kinds = builder
        .build_left_shift(kinds, i32t.const_int(8, false), "hks")
        .unwrap();
    builder.build_or(kinds, n, "hdr").unwrap()
}

/// The body of `pdlang_q_push`, emitted at the builder's block of `f`: with target `t` chosen
/// (`tnn` = now, t, n; `ptrs` = the queue base, the n floats), answer 0 when `q.host_nodes` host messages are pending,
/// else queue the message at its time with the floats as its payload and answer 1.
#[allow(clippy::too_many_arguments)]
fn emit_q_push<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f: FunctionValue<'ctx>,
    q: &pdlang_control::control::QueuePlan,
    lay: &QLayout,
    ptrs: [PointerValue<'ctx>; 2],
    tnn: [IntValue<'ctx>; 3],
    ms: FloatValue<'ctx>,
    pd_hdr: Option<IntValue<'ctx>>,
) {
    let [base, atoms] = ptrs;
    let [now, t, n] = tnn;
    let llctx = module.get_context();
    let i32t = llctx.i32_type();
    let i64t = llctx.i64_type();
    let f32t = llctx.f32_type();
    let f64t = llctx.f64_type();
    let one = i32t.const_int(1, false);
    let zero = i32t.const_zero();
    let bfull = llctx.append_basic_block(f, "full");
    let bfind = llctx.append_basic_block(f, "find");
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
    // A free node exists (host_nodes are reserved in the capacity): `pdlang_q_ins` takes the free list's head once
    // the time is known (below).
    builder.position_at_end(bfind);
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
    // hvcc mode: a direct sorted insert (docs/STATE-ABI.md 'Host message input'). pd mode's
    // list the same, at Pd's time between ticks, the last tick end `A`, plus `clock_delay`'s `14112 * ms` in f64 (no
    // truncation). Where Pd applies a host message is not measured (DESIGN-pd-ticks 5).
    let k = if let Some(c) = lay.sc {
        // Sample clock: `A + units(max((float)delay_ms, 0) * per)`, no f64 compare or add, from the next sample's
        // start `A - ((-now & 63) << k)` (`control::sclock_now`), not the tick end.
        // `A - (-now & 63) * us + units(max((float)delay_ms, 0))`, the exact ms.
        let a = q_pd_now(builder, base, lay).into_int_value();
        let neg = builder.build_int_neg(now, "hnn").unwrap();
        let lo = builder
            .build_and(neg, i32t.const_int(63, false), "hnlo")
            .unwrap();
        let lo = builder.build_int_z_extend(lo, i64t, "hnlo64").unwrap();
        let back = builder
            .build_int_mul(lo, qt_us(builder, base, lay), "hnb")
            .unwrap();
        let a: BasicValueEnum = builder.build_int_sub(a, back, "hnow").unwrap().into();
        let mf = builder.build_float_trunc(ms, f32t, "hmsf").unwrap();
        let m = build_fp_binop_intrinsic(
            module,
            builder,
            f32t,
            "llvm.maxnum.f32",
            mf,
            f32t.const_float(0.0),
            "hmsm",
        );
        let u = qt_units(module, builder, m, c, "hu");
        let s = qt_add(builder, a, u.into(), "hps");
        pd_q_ins_host(module, builder, base, s)
    } else if q.pd {
        let a = q_pd_now(builder, base, lay).into_float_value();
        let d = builder
            .build_float_mul(
                msc,
                f64t.const_float(pdlang_control::control::PD_UNITS_PER_MS),
                "hpd",
            )
            .unwrap();
        let s = builder.build_float_add(a, d, "hps").unwrap();
        pd_q_ins_host(module, builder, base, s.into())
    } else {
        hv_q_ins(module, builder, base, ts)
    };
    let tgi = builder
        .build_int_add(i32t.const_int(lay.tg as u64, false), k, "tgi")
        .unwrap();
    st(tgi, t, "tgp2");
    // the payload: n (<= N, `--max-host-atoms`, matched above) floats
    let na = q.host_atoms();
    let pbase = builder
        .build_int_add(
            i32t.const_int(lay.pay as u64, false),
            builder
                .build_int_mul(k, i32t.const_int(lay.p as u64, false), "pm")
                .unwrap(),
            "pb",
        )
        .unwrap();
    for j in 0..na {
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
    // the header after the atoms: the pd modes' as `pdlang_send` computed it; hvcc mode's `QTarget::host_header`,
    // n | (((1 << 2n) - 1) & 0x55555555) << 8, every atom a float (n <= N, matched above), in word N
    let hdr = match pd_hdr {
        Some(h) => h,
        None => host_float_header(builder, n),
    };
    let ph = builder
        .build_int_add(pbase, i32t.const_int(na as u64, false), "ph")
        .unwrap();
    builder
        .build_store(qw(builder, base, ph, "php"), hdr)
        .unwrap();
    // (`pdlang_q_ins` lowered q_min / pmin)
    builder
        .build_store(hcp, builder.build_int_add(hc, one, "hc1").unwrap())
        .unwrap();
    builder.build_return(Some(&one)).unwrap();
}

/// hvcc mode: hvcc's `process()` sends `__hv_bang~` a bang after its inbound drain
/// (`sendBangToReceiver(0xDD21C0EB)`, Heavy_NAME.cpp), stamped with that call's `blockStartTimestamp` and drained
/// into the message queue at the NEXT call, where its stamp (earlier than anything still pending) runs it first.
/// Emitted after a call's (a render block's) samples: `pdlang_q_push(base, t0, target, 0.0, NULL, 0)` (and the bang's
/// header, 0, where `pdlang_q_push` takes one: a plan with typed host arms, [`build_queue_push`]) with `t0` the
/// call's first sample and `target` the `__hv_bang~` host target ([`hv_bang_target`]), which queues the bang as a
/// host message at `t0` behind every node already queued; the next call's first sample (`now > t0`) dispatches it.
pub(super) fn emit_hv_bang_post<'ctx>(
    ctx: &'ctx Context,
    builder: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    push: FunctionValue<'ctx>,
    t0: IntValue<'ctx>,
    target: u32,
) {
    let i32t = ctx.i32_type();
    let nul = ctx.ptr_type(AddressSpace::default()).const_null();
    let mut args: Vec<inkwell::values::BasicMetadataValueEnum> = vec![
        base.into(),
        t0.into(),
        i32t.const_int(target as u64, false).into(),
        ctx.f64_type().const_zero().into(),
        nul.into(),
        i32t.const_zero().into(),
    ];
    // a `pdlang_q_push` that takes the header (a plan with typed host arms): the bang's, 0
    if push.count_params() == 7 {
        args.push(i32t.const_zero().into());
    }
    builder.build_call(push, &args, "hvbang.r").unwrap();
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
    // A patch with a message-driven `tabplay~` (a vanilla row in hvcc mode): Pd runs every message due inside a
    // 64-sample tick at that tick's start, before its DSP, so at a tick start the queue delivers up to the tick's last
    // sample (hvcc's own rule delivers a message at its own sample).
    let upto = if q.tabp_words.is_empty() {
        now_v
    } else {
        let lo = builder
            .build_and(now_v, i32t.const_int(63, false), "q.tlo")
            .unwrap();
        let at_start = builder
            .build_int_compare(IntPredicate::EQ, lo, i32t.const_zero(), "q.tstart")
            .unwrap();
        let end = builder
            .build_int_add(now_v, i32t.const_int(63, false), "q.tend")
            .unwrap();
        builder
            .build_select(at_start, end, now_v, "q.upto")
            .unwrap()
            .into_int_value()
    };
    let due = builder
        .build_int_compare(IntPredicate::ULE, qmin, upto, "q.due")
        .unwrap();
    let bgo = ctx.append_basic_block(func, "q.go");
    let bdone = ctx.append_basic_block(func, "q.done");
    builder.build_conditional_branch(due, bgo, bdone).unwrap();
    builder.position_at_end(bgo);
    builder
        .build_call(q.run, &[q.base.into(), q.print_ctx.into(), upto.into()], "")
        .unwrap();
    builder.build_unconditional_branch(bdone).unwrap();
    builder.position_at_end(bdone);
}

/// pd mode, docs/DESIGN-pd-ticks.md rule T: per sample, before the sample: at a tick start (`now & 63 ==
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
    let btick = ctx.append_basic_block(func, "q.ptick");
    let bgo = ctx.append_basic_block(func, "q.go");
    let bdone = ctx.append_basic_block(func, "q.done");
    if q.sc.is_some() {
        // The sample clock: no tick gate, every sample is a step.
        // Still every sample (a host message is due at its own sample), `A` grows only at a tick start (below).
        builder.build_unconditional_branch(btick).unwrap();
    } else {
        let low = builder
            .build_and(now_v, i32t.const_int(63, false), "q.tk")
            .unwrap();
        let tick = builder
            .build_int_compare(IntPredicate::EQ, low, i32t.const_zero(), "q.tick")
            .unwrap();
        builder
            .build_conditional_branch(tick, btick, bdone)
            .unwrap();
    }
    builder.position_at_end(btick);
    let ap = qwc(builder, q.base, pdw + QP_A, "q.pap");
    let due = if q.sc.is_some() {
        // Sample clock: `A += 64 << k` (i64), then `pmin < A` (signed).
        let i64t = ctx.i64_type();
        let ld = |p: PointerValue<'ctx>, nm: &str| {
            let v = builder.build_load(i64t, p, nm).unwrap();
            v.as_instruction_value()
                .expect("a load")
                .set_alignment(4)
                .unwrap();
            v.into_int_value()
        };
        // `A += 64 << k` at a tick start only (Pd's tick end again), then `pmin < A` at every
        // sample; `pdlang_q_run` holds a host message back until its own sample (queue_gen.rs).
        let a = ld(ap, "q.pa");
        let low = builder
            .build_and(now_v, i32t.const_int(63, false), "q.tk")
            .unwrap();
        let tick = builder
            .build_int_compare(IntPredicate::EQ, low, i32t.const_zero(), "q.tick")
            .unwrap();
        // `A += T` with the carry of A's 32 fraction bits (`control::SClockTick::advance`): T the TPT slot's
        // i64 and QP_TFRAC, A's fraction in QP_AFRAC (stored only at a tick start).
        let ti = ld(qwc(builder, q.base, pdw + QP_TPT, "q.ptptp"), "q.ptpt");
        let ld32 = |w: usize, nm: &str| {
            builder
                .build_load(i32t, qwc(builder, q.base, pdw + w, nm), nm)
                .unwrap()
                .into_int_value()
        };
        let tf = ld32(QP_TFRAC, "q.ptfr");
        let af = ld32(QP_AFRAC, "q.pafr");
        let af2 = builder.build_int_add(af, tf, "q.pafr2").unwrap();
        let carry = builder
            .build_int_compare(IntPredicate::ULT, af2, af, "q.pcy")
            .unwrap();
        let carry = builder.build_int_z_extend(carry, i64t, "q.pcy64").unwrap();
        let a64 = builder.build_int_add(a, ti, "q.pa64").unwrap();
        let a64 = builder.build_int_add(a64, carry, "q.pa64c").unwrap();
        let a1 = builder
            .build_select(tick, a64, a, "q.pa1")
            .unwrap()
            .into_int_value();
        let af1 = builder
            .build_select(tick, af2, af, "q.pafr1")
            .unwrap()
            .into_int_value();
        builder
            .build_store(qwc(builder, q.base, pdw + QP_AFRAC, "q.pafrp"), af1)
            .unwrap();
        builder
            .build_store(ap, a1)
            .unwrap()
            .set_alignment(4)
            .unwrap();
        let m = ld(qwc(builder, q.base, pdw + QP_MIN, "q.pminp"), "q.pmin");
        builder
            .build_int_compare(IntPredicate::SLT, m, a1, "q.pdue")
            .unwrap()
    } else {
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
        builder
            .build_float_compare(inkwell::FloatPredicate::OLT, m, a1, "q.pdue")
            .unwrap()
    };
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

/// pdlang mode's block loop: the length of the run that starts at tick offset `low`
/// (i32, `now & 63`) after this sample's delivery, `rem` = `64 - low` at most. After `pdlang_q_run`, `pmin < A` holds
/// only while the head is a host message waiting for its own sample (its `t<k>_wait`: `pmin` = its `s`); every other
/// node with `s < A` was popped, and a node the run's samples queue (`env~`, `threshold~`: at `A`) is not due before
/// the next tick. So the per-sample loop delivers nothing in the run's samples before the first sample `t` of this
/// tick where that message is due, `s < E(t) - eps` (queue_gen.rs `build_queue_run_pd`: `E(t) = A - (63 - (t & 63)) *
/// us`, `eps = us >> 7`). With `R = A - eps - s`: due iff `(63 - (t & 63)) * us < R`, i.e. (R > 0) `t & 63 >= 63 -
/// min(63, (R - 1) / us)`. The run ends there (at least one sample); without a waiting message (or `R <= 0`: not this
/// tick) it is `rem`. The division is behind a branch, taken only while a host message waits.
pub(super) fn emit_pdlang_host_run<'ctx>(
    ctx: &'ctx Context,
    builder: &Builder<'ctx>,
    func: FunctionValue<'ctx>,
    q: &QueueRt<'ctx>,
    low: IntValue<'ctx>,
    rem: IntValue<'ctx>,
) -> IntValue<'ctx> {
    let i32t = ctx.i32_type();
    let i64t = ctx.i64_type();
    let pdw = q.pd.expect("a pdlang-mode queue is a pd queue");
    let ld = |w: usize, nm: &str| {
        let v = builder
            .build_load(i64t, qwc(builder, q.base, pdw + w, nm), nm)
            .unwrap();
        v.as_instruction_value()
            .expect("a load")
            .set_alignment(4)
            .unwrap();
        v.into_int_value()
    };
    let a = ld(QP_A, "blk.ha");
    let m = ld(QP_MIN, "blk.hm");
    let pend = builder
        .build_int_compare(IntPredicate::SLT, m, a, "blk.hpend")
        .unwrap();
    let from = builder.get_insert_block().expect("in a block");
    let bw = ctx.append_basic_block(func, "blk.hwait");
    let bj = ctx.append_basic_block(func, "blk.hjoin");
    builder.build_conditional_branch(pend, bw, bj).unwrap();
    builder.position_at_end(bw);
    let us = builder
        .build_load(
            i32t,
            qwc(builder, q.base, pdw + QP_US, "blk.husp"),
            "blk.hus",
        )
        .unwrap()
        .into_int_value();
    let us = builder.build_int_z_extend(us, i64t, "blk.hus64").unwrap();
    let eps = builder
        .build_right_shift(us, i64t.const_int(7, false), false, "blk.heps")
        .unwrap();
    let r = builder.build_int_sub(a, eps, "blk.hr0").unwrap();
    let r = builder.build_int_sub(r, m, "blk.hr").unwrap();
    let rpos = builder
        .build_int_compare(IntPredicate::SGT, r, i64t.const_zero(), "blk.hrpos")
        .unwrap();
    let r1 = builder
        .build_int_sub(r, i64t.const_int(1, false), "blk.hr1")
        .unwrap();
    let r1 = builder
        .build_select(rpos, r1, i64t.const_zero(), "blk.hr1s")
        .unwrap()
        .into_int_value();
    let kq = builder.build_int_unsigned_div(r1, us, "blk.hk").unwrap();
    let klt = builder
        .build_int_compare(IntPredicate::ULT, kq, i64t.const_int(63, false), "blk.hklt")
        .unwrap();
    let k63 = builder
        .build_select(klt, kq, i64t.const_int(63, false), "blk.hk63")
        .unwrap()
        .into_int_value();
    let k32 = builder.build_int_truncate(k63, i32t, "blk.hk32").unwrap();
    let due = builder
        .build_int_sub(i32t.const_int(63, false), k32, "blk.hdue")
        .unwrap();
    let d = builder.build_int_sub(due, low, "blk.hd").unwrap();
    let dpos = builder
        .build_int_compare(IntPredicate::SGT, d, i32t.const_zero(), "blk.hdpos")
        .unwrap();
    let d1 = builder
        .build_select(dpos, d, i32t.const_int(1, false), "blk.hd1")
        .unwrap()
        .into_int_value();
    // `due <= 63`, so `d1 <= rem` whenever `d > 0`; the clamp to 1 only guards forward progress.
    let run = builder
        .build_select(rpos, d1, rem, "blk.hrun")
        .unwrap()
        .into_int_value();
    let wend = builder.get_insert_block().expect("in a block");
    builder.build_unconditional_branch(bj).unwrap();
    builder.position_at_end(bj);
    let phi = builder.build_phi(i32t, "blk.rem.h").unwrap();
    phi.add_incoming(&[(&rem, from), (&run, wend)]);
    phi.as_basic_value().into_int_value()
}
