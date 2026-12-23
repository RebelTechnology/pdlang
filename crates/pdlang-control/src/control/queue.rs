//! The run-time queue program (`QueuePlan`, `QStmt` ...), its run-time arithmetic and the reference machine.

use super::{
    ms2samples, pd_array_quantile, pd_array_random_step, HostEvent, TVal, HOST_SEND_LABEL, PL_IN1,
    PL_INV, PL_PREV, PL_SET, PL_TARGET, PL_TTIME,
};
use super::{
    pd_acoustic, pd_intdiv_i, pd_log2, pd_logexp, pd_mod_i, pd_pow_takes, qsize, unop_k_log10,
    unop_k_log2, x86_cvtt, BinOp, HostParam, UnOp,
};
use super::{pd_line_done, pd_line_go, pd_line_value, pd_random_step, random_step};
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;

mod cell;
pub use cell::CellId;

// ---- the queue path: the program ----------------------------------------------

/// A run-time f32 value: a compile-time constant (hvcc's f32 arithmetic folded
/// exactly, `binop_eval`) or a local computed by the dispatch.
#[derive(Clone, Debug, PartialEq)]
pub enum QV {
    K(f32),
    L(u32),
}

/// One host-loaded read ([`QueuePlan::host_loads`]; docs/DESIGN-soundfiler.md section 2, docs/STATE-ABI.md "Sound
/// files"): the arguments of `pdlang_host_load` and where its result goes.
#[derive(Clone, Debug, PartialEq)]
pub struct QHostLoad {
    /// The soundfiler box.
    pub node: NodeId,
    pub read: crate::control::soundfiler::HostRead,
    /// The first of the [`HOST_LOAD_CELLS`] result cells: the return value, then `pdlang_load_result`'s frames,
    /// sample rate, header size, channels, bytes per sample and big-endian flag, each as an f32.
    pub cell: CellId,
}

/// The result cells of one [`QHostLoad`].
pub const HOST_LOAD_CELLS: u32 = 7;

/// One atom of a run-time message: its TYPE is known at compile time.
#[derive(Clone, Debug, PartialEq)]
pub enum QAtom {
    Bang,
    Sym(String),
    F(QV),
    /// A run-time symbol (libpd / pdlang mode): the id `k` of [`QueuePlan::syms`]` [k]`, held as the f32 value `k`
    /// (exact below 2^24; docs/DESIGN-symbols.md section 1). Equal strings are one id, so Pd's symbol identity is
    /// equality of the values.
    Id(QV),
}

/// A local's definition (evaluated once, when the dispatch reaches it).
#[derive(Clone, Debug, PartialEq)]
pub enum QE {
    /// The f32 state cell (`__var` value, stateful binop `k`, `__if` k).
    Load(CellId),
    /// hvcc's `cBinop_perform_op` in f32 (`rt_binop`).
    Bin(BinOp, QV, QV),
    /// `(float) hv_getSampleRate(_c)` (HvControlSystem.c:25).
    Sr,
    /// `(float) msg_getTimestamp(m)` (HvControlSystem.c:31): the dispatch's ts.
    Now,
    /// Float `i` of the dispatched message's payload.
    Pay(u32),
    /// `hv_floor_f` / `hv_ceil_f` (HvControlUnop.c:42-43, `__floor` / `__ceil` of
    /// libs/pd/int.pd) on a run-time value.
    Floor(QV),
    Ceil(QV),
    /// Any other control unop on a run-time value ([`rt_unop`]).
    Un(UnOp, QV),
    /// One `cRandom_onMessage` inlet-0 step on the u32 state held (as bits) in state cell
    /// `c`: `state = (u32)((u64 state * 279470273) % 4294967291)`, stored
    /// back; the value is `(float)(state >> 9) * 0.00000011920929f`. Side-effecting: evaluated exactly
    /// once, where the dispatch reaches it (as every `Let`).
    Rand(CellId),
    /// Pd's `random_bang` (x_misc.c:67-77, [`pd_random_step`]) on cell `c` (`x_state`, u32 bits)
    /// and `c + 1` (`x_f`, f32): the state advances and is stored back; the value is the drawn integer as f32.
    /// Side-effecting, as [`QE::Rand`].
    PdRand(CellId),
    /// `hTable_getBuffer(table)[(hv_uint32_t) f]` of READ-ONLY table `t`
    /// ([`QueuePlan::tables`]; quotes fm9 [C2] [C4]). Only reached under a [`QCond::TabIn`] of the same
    /// value and table length, so the index is in range.
    TabRead(u32, QV),
    /// Pd's `timer_bang2` (`x_time.c:368-372`, [`super::pd_timer_value`]) in a pd-mode plan:
    /// `(float)((cur - start) / 14112)`, `cur` the dispatched node's Pd time and `start` the f64 held in cells `c`,
    /// `c + 1` (low, high word of its bits; [`QStmt::PdTimerSet`]).
    PdTimer(CellId),
    /// A pd-mode `vsnapshot~`'s bang (`vsnapshot_tilde_bang`, `d_ctl.c:563-577`): the cells from `c` are the
    /// [`QSnap`]'s block ([`VSNAP_HELD`], [`VSNAP_XT`]); the value is `held[idx]` with `idx = (int)(clock_gettimesince(
    /// x_time) * x_sampspermsec)` clamped to the block ([`pd_vsnap_index`], [`pd_vsnap_index_sc`]), `x_time` the f64
    /// (or, with the sample clock, i64) in the two cells at [`VSNAP_XT`] and `cur` the dispatched node's Pd time. Pure.
    PdVSnap(CellId),
    /// A pd-mode control `line`'s value at the dispatched node's Pd time `cur` (cells from
    /// `c`, [`super::PL_TARGET`] ..): `(float)((double)(float)(t - s) * inv * (cur - prev) + (double)s)`
    /// ([`super::pd_line_value`]; `line_tick`, `line_float`).
    PdLineVal(CellId),
    /// 1.0 when `line_tick`'s segment is over, `clock_gettimesince(targettime) > -1e-9`
    /// ([`super::pd_line_done`]), else 0.0.
    PdLineDone(CellId),
    /// `line_tick`'s `msectogo` (`(targettime - cur)` in ms) as the f32 at or above it
    /// ([`super::pd_line_go`]); read only when not done.
    PdLineGo(CellId),
    /// One hvcc control `expr` expression evaluated at run time with hvcc's C typing
    /// ([`crate::expr::cfold`]); the values are `args[0..]` (`$f1` / `$i1` = value 0, ...), each a [`QE::Load`] of the
    /// box's args cell. The undefined C cases get the defined results of [`crate::expr::cfold::eval_rt`].
    Expr(Box<crate::expr::Ex>, Vec<QV>),
    /// One control `expr` expression in the pd modes, with vanilla Pd's
    /// x_vexp semantics ([`crate::expr::pdfold`]); the values as [`QE::Expr`]'s.
    PdExpr(Box<crate::expr::Ex>, Vec<QV>),
    /// Pd's control-table index (`d_array.c:817-819` `tabread_float`, `:937-941`
    /// `tabwrite_float`) for a table of `len >= 1` points: `int n = f` (x86's `cvttss2si`, [`super::x86_cvtt`]: INT_MIN
    /// for NaN and outside the int range), then `n < 0` -> 0, `n >= len` -> `len - 1`; the value is `n` as f32 (exact).
    PdIdx(u32, QV),
    /// Point `idx` of the run-time-written table held in the cells `base.. base + len`
    /// ([`QueuePlan::mtabs`]); `idx` is a [`QE::PdIdx`] value (in range: the IR also clamps it to `len - 1`).
    CellAt(CellId, u32, QV),
    /// A range operation of `array` over the run-time-written table held in the
    /// cells `base .. base + len`: the `k` points from point `o` (`o`, `k` the clamped integer values of
    /// `array_rangeop_getrange`, `o` in `0 .. len`, `k` in `0 .. len - o`; the IR clamps both again). A loop over the
    /// cells at run time ([`CellOp`], [`cell_range_value`]).
    CellRange(CellOp, CellId, u32, QV, QV),
    /// Pd's control `tabread4` (`d_array.c:855-889` `tabread4_float`, libpd.a's
    /// order: [`pd_tabread4`]) at the float `f` over READ-ONLY table `t` ([`QueuePlan::tables`], at least 4 points).
    /// Every input reads inside the table (the IR clamps the point to `1 .. len - 3`).
    PdTab4(u32, QV),
    /// [`QE::PdTab4`] over the run-time-written table held in the cells `base.. base + len` (`len >= 4`).
    Cell4(CellId, u32, QV),
    /// `array quantile`'s walk ([`super::pd_array_quantile`], x_array.c:697-715) over the `k`
    /// points from point `o` of the table held in the cells `base .. base + len` (a run-time-written table's, or a
    /// box's copy of a read-only one), at the float `f`; `o`, `k` as [`QE::CellRange`]'s. The value is the index.
    CellQuant(CellId, u32, QV, QV, QV),
    /// `array random`'s draw ([`super::pd_array_random_step`]) on cell `c` (`x_state`, u32 bits): the
    /// state advances and is stored back; the value is the quantile's f. Side-effecting, as [`QE::Rand`].
    PdArrRand(CellId),
    /// The control `tabread` (`tabread_float`, `d_array.c:804-821`) at the float `f` over the table at `base` whose
    /// length is the run-time value `n` (a host-loaded `soundfiler read -resize` table: its length cell, and its
    /// points the host's buffer, [`QueuePlan::mtabs`]): the index is [`QE::PdIdx`]'s, clamped to `0 .. n - 1`, and the
    /// value the point there. `n >= 1` (the queue tests it first: Pd outputs 0 for an empty table).
    CellAtL(CellId, QV, QV),
    /// [`QE::CellRange`] over the table at `base` whose length is the run-time value `n` (as [`QE::CellAtL`]'s): `o`
    /// is clamped to `0 .. n` and `k` to `0 .. n - o` at run time, so `o` may be any onset at or above 0 and `k` any
    /// count at or above 0 (`array_rangeop_getrange`'s negative count, the rest of the table, is a `k` of 2^31).
    CellRangeL(CellOp, CellId, QV, QV, QV),
    /// [`QE::Cell4`] over the table at `base` whose length is the run-time value `n >= 4` (as [`QE::CellAtL`]'s; the
    /// queue tests it first: Pd outputs 0 for fewer than 4 points).
    Cell4L(CellId, QV, QV),
}

/// What a [`QE::CellRange`] computes over its points: `array sum`'s float (libpd.a's
/// summation order, [`super::pd_array_sum`]), or `array max` / `array min`'s value or index outlet
/// ([`super::pd_array_extreme`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellOp {
    Sum,
    Max,
    MaxAt,
    Min,
    MinAt,
}

/// The onset and count of a [`QE::CellRange`] over a table of `len` points, clamped as the
/// IR clamps them (a value that is not an integer in range never reaches it: `pd_array_index` computes both).
pub(crate) fn cell_range_bounds(len: u32, o: f32, k: f32) -> (usize, usize) {
    let o = (o as u32).min(len);
    let k = (k as u32).min(len - o);
    (o as usize, k as usize)
}

/// The value of a [`QE::CellRange`] of operation `op` over the points `d` (a run-time-written
/// table's cells), from `o`, `k` points.
pub fn cell_range_value(op: CellOp, d: &[f32], o: f32, k: f32) -> f32 {
    let (o, k) = cell_range_bounds(d.len() as u32, o, k);
    match op {
        CellOp::Sum => super::pd_array_sum(d, o, k),
        CellOp::Max => super::pd_array_extreme(d, o, k, true).0,
        CellOp::MaxAt => super::pd_array_extreme(d, o, k, true).1,
        CellOp::Min => super::pd_array_extreme(d, o, k, false).0,
        CellOp::MinAt => super::pd_array_extreme(d, o, k, false).1,
    }
}

/// A run-time branch condition.
#[derive(Clone, Debug, PartialEq)]
pub enum QCond {
    /// The binary32 bits of the value equal a hash (`__switchcase` on a float).
    BitsEq(QV, u32),
    /// `v != 0.0f`.
    NonZero(QV),
    /// cTabread_onMessage's guard on a float ([C4]: `f >= 0.0f` and
    /// `(hv_uint32_t) f < hTable_getSize`) for a table of `len` floats (HV_SIMD_NONE: size == length):
    /// `f >= 0.0f && f < (float) len` (equal for every f below 2^32, the cast's defined range; NaN: false).
    TabIn(QV, u32),
}

/// One statement of a dispatch body (structured; executed in order).
#[derive(Clone, Debug, PartialEq)]
pub enum QStmt {
    Let(u32, QE),
    Store(CellId, QV),
    If(QCond, Vec<QStmt>, Vec<QStmt>),
    /// `cPrint_onMessage`: the hook with the dispatch's ts.
    Print {
        label: String,
        atoms: Vec<QAtom>,
    },
    /// An extern send's `getSendHook(_c, name, hash, m)` (hvcc's ControlSend.py):
    /// `pdlang_host_send(ctx, hash, ts, floats, n)` with the dispatch's ts.
    HostSend {
        hash: u32,
        atoms: Vec<QV>,
    },
    /// `cDelay_onMessage` inlet 0 (anything but flush / clear): schedule a copy
    /// at `ts + delay` into the first free of the 8 slots, as target `target`.
    Sched {
        delay: u32,
        target: u32,
        pay: Vec<QV>,
    },
    /// inlet 0 `clear`: cancel every slot.
    Clear(u32),
    /// inlet 0 `flush`: in slot order, send each pending message at the current
    /// ts (its slot cleared first), cancel it; then clear every slot.
    Flush(u32),
    /// inlet 1: `delay = hv_millisecondsToSamples(ms)`.
    SetMs {
        delay: u32,
        ms: QV,
    },
    /// inlet 2: `delay = (hv_uint32_t) hv_max_f(0.0f, v)`.
    SetSamples {
        delay: u32,
        v: QV,
    },
    /// A float into the frequency inlet of a message-driven `osc~` (its inner
    /// `__phasor_k~f`): the i32 increment held in state cell `cell`
    /// becomes `(hv_int32_t)(f * (2^32 / sr))` with the product in DOUBLE and the run-time sr; the phase
    /// is kept. (A float into a message-driven `sig~` is a plain [`QStmt::Store`] into its cell, [S1].)
    SetInc {
        cell: CellId,
        f: QV,
    },
    /// `sLine_onMessage` HV_SIMD_NONE on a queue-driven
    /// `line~` whose state is the four cells `cell..cell+3` = n (i32 bits), x, m, t. `ms: Some` = a ramp:
    /// `x = (n > 0) ? x + m : t; n = (int) hv_millisecondsToSamples(ms); m = (v - x) / (float) n; t = v`;
    /// `ms: None` = a jump: `n = 0; x = v; m = 0; t = v`.
    LineSet {
        cell: CellId,
        v: QV,
        ms: Option<QV>,
    },
    /// `stop`: `x = (n > 0) ? x + m: t; n = 0; m = 0; t = x` ([L4]).
    /// In a pd-mode plan (`QueuePlan::pd`) both act on the seven cells of
    /// [`crate::control::PdLine`] instead (`line_words`): `LineSet` with `ms > 0` sets target and
    /// retarget = nticks, otherwise (and with no ms) the jump; `LineStop` is `line_tilde_stop`.
    LineStop(CellId),
    /// A compile-time u32 written into a cell as BITS (a `seed` into `__random`).
    SetBits {
        cell: CellId,
        bits: u32,
    },
    /// A pd-mode `seed f` into `random` or `array random` whose `f` may be a run-time value: the u32 state held as
    /// BITS in `cell` becomes Pd's conversion of `f` ([`super::pd_random_seed_of`]: the low 32 bits of a 64-bit
    /// truncation, 0 for NaN or `|f| >= 2^63`). A compile-time `f` is lowered as a [`QStmt::SetBits`] instead.
    PdSeed {
        cell: CellId,
        f: QV,
    },
    /// hvcc mode: a float `f` that may be a run-time value into a phasor's phase inlet (`sPhasor_k_onMessage` /
    /// `sPhasor_onMessage` inlet 1): the u32 phase word held as BITS in `cell` becomes
    /// [`super::phasor_phase_bits`]`(f)` (hvcc's wrap loops in closed form, then `(u32)(p * 2^32)`; 0 where that
    /// C is undefined). A compile-time `f` is lowered as a [`QStmt::SetBits`] instead.
    HvPhase {
        cell: CellId,
        f: QV,
    },
    /// Pd's `timer_bang` (`x_time.c:362-366`) in a pd-mode plan: the dispatched node's Pd
    /// time `cur` (f64) into cells `c` (low word of its bits) and `c + 1` (high word).
    PdTimerSet(CellId),
    /// The state part of a pd-mode control `line`'s ramp (`line_float`, `0x1fda-0x2006`;
    /// cells from `cell`): `setval` = `targetval` if `cur > targettime`, else the value at `cur`
    /// ([`super::pd_line_value`]); `prevtime = cur`; `targettime = cur + in1` (libpd mode `cur + 14112 * (double)
    /// in1`, `clock_getsystimeafter`; pdlang mode `cur + sclock_units(in1)`); `targetval = f`.
    PdLineRamp {
        cell: CellId,
        f: QV,
    },
    /// `x_1overtimediff = 1.0 / (targettime - cur)` (`line_float` `0x20d1-0x20fb`, f64, in the clock's
    /// units).
    PdLineInv(CellId),
    /// `line_stop`'s state (compatibility >= 48, `0x190-0x1f9`): `setval` = `targetval` if `cur >=
    /// targettime`, else the value at `cur`; then `targetval = setval` (the clock is unset by a `Clear`).
    PdLineStop(CellId),
    /// A pd-mode `vline~`'s method on its cells from `cell` (a box of `cap` segments, [`crate::control::vline`]):
    /// `Some(f)` is `vline_tilde_float` of `f` at the dispatched node's time `cur` (it reads and clears the box's
    /// inlet 1 and 2 cells), `None` is `vline_tilde_stop`.
    PdVline {
        cell: CellId,
        cap: u32,
        f: Option<QV>,
    },
    /// Run shared dispatch body [`QueuePlan::procs`]`[proc]` to completion here, its
    /// parameter `i` = `args[i]` (docs/DESIGN-control-runtime.md section 39). Only in [`QTarget::sbody`] and in
    /// the procs; never in a flat [`QTarget::body`].
    Call {
        proc: u32,
        args: Vec<QV>,
    },
    /// Store `v` into point `idx` of the run-time-written table in the cells `base..
    /// base + len` ([`QueuePlan::mtabs`]); `idx` as in [`QE::CellAt`].
    StoreAt {
        base: CellId,
        len: u32,
        idx: QV,
        v: QV,
    },
    /// Pd's `garray_const` (`src/g_array.c` ~942) on a run-time-written table: store `v` into every point of the cells
    /// `base .. base + len` ([`QueuePlan::mtabs`]), at message time. Every walker that treats a [`QStmt::StoreAt`] as a
    /// write of its whole span treats this one so too.
    Fill {
        base: CellId,
        len: u32,
        v: QV,
    },
    /// Pd's `garray_normalize` (`src/g_array.c` ~1036, [`super::pd_garray_normalize`]) on a run-time-written table, at
    /// message time: the largest `|point|` of the cells `base .. base + len` in double; when it is above 0, every
    /// point times the double `f / max`, stored as a float. `f` is the method's factor, a constant or a run-time value
    /// (a `$1`); Pd's `f <= 0` -> 1 runs at message time (a constant has it applied already, with the same result).
    /// Every walker treats it as a [`QStmt::Fill`] (a write of the whole span) that also reads the span.
    Normalize {
        base: CellId,
        len: u32,
        f: QV,
    },
    /// A bounded tail-recursive loop (poly.pd's `pd count`
    /// through a `spigot`, hvcc's C recursion). `carried` names the loop's carried-value locals (the message floats
    /// the recursion re-sends, the count); the body runs the loop iteration. A path that reaches a [`QStmt::Recur`]
    /// rebinds the carried locals and jumps to the loop header; a path with no `Recur` falls out and ends the loop.
    /// The trip count is a run-time host value (the carried floats are message floats, not cells), so no analysis may
    /// assume it runs a fixed number of times. Built on every real build, but only for the WIDENED poly counting-loop
    /// shape ([`QSim::send_loop`] / [`QSim::allow_loops`]); a finite, exactly-unrollable recursion (the vanilla
    /// `until`) keeps its unrolled program and forms no loop. `queue_gen.rs` lowers it to an LLVM loop with one
    /// entry-block alloca per carried local.
    Loop {
        carried: Vec<u32>,
        body: Vec<QStmt>,
    },
    /// Jump to the enclosing [`QStmt::Loop`]'s header, rebinding its `carried` locals to `vals` (new
    /// counts). Sound only in TAIL position on its path (no statement runs after it up to the loop header); the
    /// simulator proves that before emitting one ([`QSim::body_tail_recur_ok`]). The walk stops the current body
    /// after it (it never falls out of the loop on a `Recur` path).
    Recur(Vec<QV>),
    /// A re-entrant procedure (libpd / pdlang mode): a synchronous message loop whose box is re-entered from its own
    /// output before it has finished, with a stop that depends on run-time state (a counter reset by `[sel]` against
    /// a received limit, a toggle switched off from its metro's first tick, a float sent back into a running
    /// `until`). Pd runs each re-entry as a nested method call; so does this: `body` runs once here with `params`
    /// (locals defined before the statement, the header message's run-time floats) as they are, and each
    /// [`QStmt::CallSelf`] inside it runs `body` again, nested, with `params` bound to its arguments, returning to the
    /// statement after it with the caller's locals. `body` reads no local defined before the statement other than
    /// `params`; object state lives in cells, so a nested run reads and changes what Pd's nested method does. Made by
    /// [`super::qsim`]'s `send_loop` where the re-entry is not a tail call; `queue_gen.rs` lowers it to an internal
    /// LLVM function with one float parameter per entry of `params`, called here and at each `CallSelf`.
    Reentrant {
        params: Vec<u32>,
        body: Vec<QStmt>,
    },
    /// A nested run of an enclosing [`QStmt::Reentrant`]'s body with its `params` bound to `args`. `proc` counts the
    /// enclosing `Reentrant` statements out from this one: 0 is the innermost. Never outside a `Reentrant`.
    CallSelf {
        proc: u32,
        args: Vec<QV>,
    },
    /// Call method `method` of C external instance `inst` ([`QueuePlan::exts`]) with the message's floats `args` (a bang
    /// has none). The method is resolved at build time with Pd's own default rules (docs/DESIGN-externals.md 1.2): 0..=4
    /// the class's bang / float / symbol / list / anything slot, `5 + i` the `i`-th entry of its method table (or a write
    /// into an inlet, [`EXT_INLET_METHOD`], or a clock, [`EXT_CLOCK_METHOD`]). Whatever
    /// the external sends out of an outlet while it runs is one of `arms`, run at once, depth first, as Pd's `outlet_float`
    /// does; an outlet with no arm has no downstream. The arms are part of the statement, so every walker of a body
    /// (the delay and cell analyses, the size count) sees what the external's outlets reach as it sees an `If` arm.
    /// `syms` is empty for a call of floats only; else it has one entry per atom of `args`, the constant name of each
    /// atom that is a symbol (its `args` slot holds 0), which the call passes as a symbol (docs/DESIGN-externals.md
    /// 2.12).
    ExtCall {
        inst: u32,
        method: u32,
        args: Vec<QV>,
        syms: Vec<Option<String>>,
        arms: Vec<QExtArm>,
    },
}

/// One outlet of an [`QStmt::ExtCall`]'s instance: what runs when the external sends `nfloats` floats out of `outlet`.
/// The floats are bound to the locals `param ..` before `body` runs; `body` reads nothing else of the dispatch.
#[derive(Clone, Debug, PartialEq)]
pub struct QExtArm {
    pub outlet: OutletIdx,
    pub nfloats: u32,
    pub param: u32,
    /// The selector the message must have (a shape of the descriptor's `outshapes` line: [`QExtSel`]), or `None` for
    /// an arm matched by outlet and count alone, whatever the selector (docs/DESIGN-externals.md 2.13).
    pub sel: Option<QExtSel>,
    /// The constant names the message must hold: empty for an arm of floats only, else one entry per atom (`nfloats`
    /// of them), `Some(name)` at an atom that is that name and `None` at a float (a shape's `s` or `c<name>` atoms,
    /// docs/DESIGN-externals.md 2.13); a name's atom is bound to no local.
    pub syms: Vec<Option<String>>,
    pub body: Vec<QStmt>,
}

/// The selector a shape arm ([`QExtArm::sel`]) matches.
#[derive(Clone, Debug, PartialEq)]
pub enum QExtSel {
    /// This constant (`mantissa`): the arm sends the constant message on.
    Const(String),
    /// Any selector, the one the class was given (an `(s)` shape, `symbol2any`'s echo): the arm binds its id of the
    /// plan's symbol table ([`QueuePlan::syms`]) to the local `param` and sends it on as a run-time selector; a
    /// selector the table lacks matches no arm.
    Given,
}

impl QExtArm {
    /// Whether the arm takes a message of `nfloats` atoms under the selector `sel` out of `outlet`, its atom `i` the
    /// name `syms[i]` where that is not `None` (`syms` empty: every atom a float); `sel` `None`: a host that reports no
    /// selector, which only an arm of no selector takes. A [`QExtSel::Given`] arm takes any selector (its id is looked
    /// up apart); an arm of names ([`QExtArm::syms`]) takes the message whose names are its own, an arm of floats one
    /// of no name.
    pub fn takes(
        &self,
        outlet: OutletIdx,
        sel: Option<&str>,
        nfloats: usize,
        syms: &[Option<String>],
    ) -> bool {
        let names = |i: usize| syms.get(i).and_then(Option::as_deref);
        self.outlet == outlet
            && self.nfloats as usize == nfloats
            && (0..nfloats).all(|i| names(i) == self.syms.get(i).and_then(Option::as_deref))
            && match &self.sel {
                None => true,
                Some(QExtSel::Const(s)) => Some(s.as_str()) == sel,
                Some(QExtSel::Given) => sel.is_some(),
            }
    }
}

/// A C external instance of a plan (libpd / pdlang mode): the box the run-time queue calls methods of, in box order, so
/// `QStmt::ExtCall::inst` is its index. Empty on every plan without one (unchanged layout and IR).
#[derive(Clone, Debug, PartialEq)]
pub struct QExt {
    pub node: NodeId,
    /// The class name as the externals runtime knows it, its `setup` function and its creation atoms, floats and
    /// symbols, constant once the loader realised the box's dollar arguments (`$0-x` is `1001-x`).
    pub class: String,
    pub setup: String,
    pub creation: Vec<crate::pdparse::Arg>,
    /// The let kinds the descriptor declares (`ExtClass::let_kinds`), which the constructor's lets must equal.
    pub in_lets: String,
    pub out_lets: String,
}

/// One [`QStmt::ExtCall`] of a method of a plan's C external instance ([`QueuePlan::ext_calls`]).
#[derive(Clone, Debug, PartialEq)]
pub struct ExtCallSite<'a> {
    pub inst: u32,
    /// The method, numbered as [`QStmt::ExtCall::method`] numbers it (below [`EXT_INLET_METHOD`]).
    pub method: u32,
    pub args: &'a [QV],
    /// The constant names of its symbol atoms ([`QStmt::ExtCall::syms`]); empty for a call of floats only.
    pub syms: &'a [Option<String>],
    /// The call runs at most once in the whole run: it is in the loadbang's body (target 0) outside every
    /// [`QStmt::Loop`] and re-entered procedure ([`QStmt::Reentrant`]); an `If` arm or an outlet arm
    /// of another call keeps it so.
    pub once: bool,
}

impl QueuePlan {
    /// Every method call of a C external in the plan's bodies (each target's flat [`QTarget::body`], arms and nested
    /// bodies included), in target and body order; the writes into an inlet and the clocks' firings are not method
    /// calls and are not listed.
    pub fn ext_calls(&self) -> Vec<ExtCallSite<'_>> {
        fn walk<'a>(body: &'a [QStmt], once: bool, out: &mut Vec<ExtCallSite<'a>>) {
            for s in body {
                match s {
                    QStmt::ExtCall {
                        inst,
                        method,
                        args,
                        syms,
                        arms,
                    } => {
                        if *method < EXT_INLET_METHOD {
                            out.push(ExtCallSite {
                                inst: *inst,
                                method: *method,
                                args,
                                syms,
                                once,
                            });
                        }
                        for a in arms {
                            walk(&a.body, once, out);
                        }
                    }
                    QStmt::If(_, a, b) => {
                        walk(a, once, out);
                        walk(b, once, out);
                    }
                    QStmt::Loop { body, .. } | QStmt::Reentrant { body, .. } => {
                        walk(body, false, out)
                    }
                    _ => {}
                }
            }
        }
        let mut out = Vec::new();
        for (k, t) in self.targets.iter().enumerate() {
            walk(&t.body, k == 0, &mut out);
        }
        out
    }
}

/// [`QStmt::ExtCall::method`] from this value on is not a method: the clock `method - EXT_CLOCK_METHOD` of the instance
/// fires (the external's clock callback runs, and what it sends out of an outlet runs the statement's arms).
pub const EXT_CLOCK_METHOD: u32 = 1 << 31;

/// [`QStmt::ExtCall::method`] from this value up to [`EXT_CLOCK_METHOD`] is not a method either: `method -
/// EXT_INLET_METHOD` is an inlet `k` of the instance and the call writes its one float argument into it, as Pd's
/// `floatinlet_new` inlet does (`float` = `*slot = f`, `src/m_obj.c:247-250`): the class's method does not run and
/// nothing is sent out, so the statement has no arms. A value with bits set at or above `EXT_PROXY_SHIFT` (`ext_q.rs`),
/// `EXT_INLET_METHOD + ((m + 1) << 8) + k`, calls method `m` of the proxy class of the instance's proxy inlet `k` with the
/// call's floats, and its arms run as a method call's. The externals runtime's `PDLANG_EXT_INLET_METHOD` and
/// `PDLANG_EXT_PROXY_SHIFT` are the same numbers.
pub const EXT_INLET_METHOD: u32 = 1 << 30;

/// One clock a C external creates (`clock_new`) in a plan: the queue holds at most one pending node for it, which runs
/// `target`'s [`QStmt::ExtCall`] of the clock at the clock's Pd time. Empty on every plan whose externals have no clock.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct QExtClock {
    /// The instance ([`QueuePlan::exts`] index) and the clock's number among that instance's clocks, in creation order.
    pub inst: u32,
    pub clock: u32,
    /// The state cell holding the pending node's index plus one (0 = the clock is not set): the queue's own record,
    /// which setting the clock again reads to take the pending node off the list first.
    pub cell: CellId,
    /// The target whose body fires the clock.
    pub target: u32,
}

/// What an external did to one of its clocks during a call or a `perform`: `clock_delay` / `clock_set` (the clock fires
/// `ms` Pd milliseconds after the call's time, replacing a pending node) or `clock_unset`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum QClockOp {
    Delay { clock: u32, ms: f64 },
    Unset { clock: u32 },
}

/// The print label a C external's post reaches the host's print hook with, its one atom the line (docs/DESIGN-compat.md
/// `ext-post`, the code generator's `queue_gen/ext.rs`); the reference machine's post of a dropped outlet message has it.
const EXT_POST_LABEL: &str = "pdlang_post";

/// One message a C external sent, as [`ExtHost::call_msg`] answers it: (outlet, selector, floats, names).
pub type ExtMsg = (u32, Option<String>, Vec<f32>, Vec<Option<String>>);

/// What runs a C external for the reference machine: no C, so a unit test scripts the external's answers.
pub trait ExtHost {
    /// Run method `method` of instance `inst` on `args`; the messages it sends out, in order, as (outlet, floats). A
    /// `method` from [`EXT_CLOCK_METHOD`] on fires a clock of the instance; one from [`EXT_INLET_METHOD`] up to it writes
    /// the one float of `args` into inlet `method - EXT_INLET_METHOD` and sends nothing.
    fn call(&mut self, inst: u32, method: u32, args: &[f32]) -> Vec<(u32, Vec<f32>)>;

    /// Run method `method` of instance `inst` on a message whose atom `i` is the symbol `syms[i]` where that is not
    /// `None`, else the float `args[i]` (`syms` empty: every atom a float). The default answers a call of floats only
    /// by [`ExtHost::call`] and has no answer for a symbol: a host that runs a symbol call scripts it.
    fn call_atoms(
        &mut self,
        inst: u32,
        method: u32,
        args: &[f32],
        syms: &[Option<String>],
    ) -> Vec<(u32, Vec<f32>)> {
        assert!(
            syms.iter().all(Option::is_none),
            "a call of symbol atoms into an ExtHost that does not script one"
        );
        self.call(inst, method, args)
    }

    /// [`ExtHost::call_atoms`] answering each message with its selector as well, as (outlet, selector, floats): the
    /// atom hook of `pdlang_ext_call_a`, which a call with an arm of a selector ([`QExtArm::sel`]) runs on. The
    /// default answers by [`ExtHost::call_atoms`] with no selector, which only an arm of no selector takes.
    fn call_sel(
        &mut self,
        inst: u32,
        method: u32,
        args: &[f32],
        syms: &[Option<String>],
    ) -> Vec<(u32, Option<String>, Vec<f32>)> {
        self.call_atoms(inst, method, args, syms)
            .into_iter()
            .map(|(o, f)| (o, None, f))
            .collect()
    }

    /// [`ExtHost::call_sel`] answering each message's names as well, as (outlet, selector, floats, names): atom `i` of
    /// a message is the name at `i` where that is not `None`, else the float at `i` (names empty: every atom a float),
    /// as the atom hook gets them (`syms`). The default answers by [`ExtHost::call_sel`] with no name.
    fn call_msg(
        &mut self,
        inst: u32,
        method: u32,
        args: &[f32],
        syms: &[Option<String>],
    ) -> Vec<ExtMsg> {
        self.call_sel(inst, method, args, syms)
            .into_iter()
            .map(|(o, s, f)| (o, s, f, Vec::new()))
            .collect()
    }

    /// One tick of the instance's unit (its `perform`), called by [`QueuePlan::run_ext_ticks`] after the tick start's
    /// deliveries.
    fn perform(&mut self, _inst: u32) {}

    /// The clock calls the instance made since the last time this was asked, in order: after a `call` or a `perform`.
    fn clock_ops(&mut self, _inst: u32) -> Vec<QClockOp> {
        Vec::new()
    }
}

/// One shared dispatch body -- the statements of one (node, inlet, message) send, with
/// the message's run-time floats as parameters (locals `0..nparams`), called from every place that sends it (as
/// hvcc's one `_sendMessage` function per object). Holds no state: state lives in the cells.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct QProc {
    pub nparams: u32,
    pub(crate) nlocals: u32,
    pub body: Vec<QStmt>,
}

/// The shape of one atom of a scheduled message (its floats are the payload).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum QShape {
    B,
    S(String),
    F,
    /// A run-time symbol ([`QAtom::Id`]): its id is one payload word, as a float's value is.
    I,
}

/// A dispatch target: the loadbang (target 0, `delay: None`) or the output of one
/// `__delay` for one message shape.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct QTarget {
    pub delay: Option<u32>,
    /// A HOST target: the receiver's hvcc hash (what hvcc's `hv_sendMessageToReceiver`
    /// addresses, and the reference machine's host events), the target of its descriptor entry's index
    /// (`pdlang_send`); its shape is `npay` floats.
    pub host: Option<u32>,
    pub(crate) shape: Vec<QShape>,
    pub npay: u32,
    pub(crate) nlocals: u32,
    pub body: Vec<QStmt>,
    /// An `env~` OUTLET target: the index into [`QueuePlan::envs`] whose message
    /// (one float, the dB value) the signal loop schedules.
    pub(crate) env: Option<u32>,
    /// The SHARED form of `body` (with [`QStmt::Call`]s into [`QueuePlan::procs`]) and
    /// its local count; what the IR and the reference machine run. None = no shared body is used by this plan
    /// (then `body` is run, as before). `body` stays the FLAT program every analysis reads.
    pub sbody: Option<Vec<QStmt>>,
    pub(crate) snlocals: u32,
    /// A host target charged a budget slot for its bang (`QSim::target_charge`): an `@hv_event` receiver, or a
    /// plain receive no one sends to. Whether a host target takes a bang is [`Self::host_takes`]`(0)`.
    pub host_bang: bool,
    /// A host target's arms: the message header ([`Self::host_header`], [`Self::host_sym_header`]) each arm of the
    /// body's `If` chain tests, in chain order (the last one is the chain's final `else`). These are the messages the
    /// target takes: `pdlang_send` answers 0 for any other (docs/DESIGN-host-abi.md section 5).
    pub host_hdrs: Vec<u32>,
    /// Past `--max-host-atoms` 4 (`npay` > HOST_MAX_FLOATS), where a header has no room for a symbol's id: each
    /// symbol-led arm's (header, atom 0's symbol id). Such an arm is found by both: the arm of its header (one entry
    /// of [`Self::host_hdrs`] for all the arms that share it) is an `If` chain on payload word 0, which holds atom 0's
    /// id as its f32 value ([`Self::host_arm_sel`]). Empty at N <= 4, where the id is in the header.
    pub host_sels: Vec<(u32, u32)>,
    /// `-fhost-gui`: a GUI input target (docs/DESIGN-host-gui.md section 4): the listed box's index in the box table.
    /// Such a target is a host target (its [`Self::host`] a hash no receiver has) that only `pdlang_gui_input` /
    /// `pdlang_box_click` queue to, never `pdlang_send`. `None` on every other target.
    pub gui_in: Option<u32>,
}

impl QTarget {
    /// The payload word of a host message's header: after the `npay` (= `--max-host-atoms`) atom words, so the words
    /// the range analyses give a receiver's declared range (`rule_t.rs` `host_pay`, words `0..npay`) are the atoms
    /// only, and the header reads as unknown there.
    pub fn host_hdr_word(&self) -> u32 {
        self.npay
    }

    /// The header word of a host message of `n` floats (docs/DESIGN-host-abi.md section 3): `n` in bits 0-7, atom
    /// `i`'s kind in bits `8 + 2i`, `9 + 2i` (0 bang, 1 float, 2 symbol). A bang (n = 0) is 0.
    pub const fn host_header(n: u32) -> u32 {
        n | ((((1u32 << (2 * n)) - 1) & 0x5555_5555) << 8)
    }

    /// The header of a pd-mode host message whose atom 0 is a symbol (docs/DESIGN-host-abi.md section 3): `kinds`
    /// the atoms' kinds (0 bang, 1 float, 2 symbol; at most HOST_MAX_FLOATS), and atom 0's symbol id `id0`
    /// ([`QueuePlan::syms`]) in bits 16-31, so one compare of the header selects a selector's arm. `id0` is below
    /// [`super::HOST_SEL_ID_MAX`].
    pub fn host_sym_header(kinds: &[u32], id0: u32) -> u32 {
        let mut h = kinds.len() as u32;
        for (i, k) in kinds.iter().enumerate() {
            h |= k << (8 + 2 * i);
        }
        h | id0 << 16
    }

    /// Does this host target take a message of `n` floats (`n` = 0: a bang)?
    pub fn host_takes(&self, n: u32) -> bool {
        self.host_takes_hdr(Self::host_header(n))
    }

    /// Does this host target take a message of header `h` (one of [`Self::host_hdrs`])?
    pub fn host_takes_hdr(&self, h: u32) -> bool {
        self.host.is_some() && self.host_hdrs.contains(&h)
    }

    /// The flat body's arm a host message of `n` floats (`n` = 0: a bang) runs ([`Self::host_arm_hdr`]).
    pub fn host_arm(&self, n: u32) -> Option<&[QStmt]> {
        self.host_arm_hdr(Self::host_header(n))
    }

    /// The flat body's arm a host message of header `hdr` runs: the statements after the header test
    /// (`build_queue.rs` `bq_host_targets`: `Let(h, Pay(host_hdr_word))`, then an `If` chain on `h`'s bits, the
    /// last arm the chain's final `else`). `None` for a header the target does not take or another target. Past
    /// `--max-host-atoms` 4 the arm of a symbol-led header is the chain on atom 0's id ([`Self::host_arm_sel`]).
    pub fn host_arm_hdr(&self, hdr: u32) -> Option<&[QStmt]> {
        if !self.host_takes_hdr(hdr) {
            return None;
        }
        let h = match self.body.first() {
            Some(QStmt::Let(h, QE::Pay(w))) if *w == self.host_hdr_word() => *h,
            _ => return None,
        };
        Self::chain_arm(&self.body[1..], h, hdr, false)
    }

    /// Past `--max-host-atoms` 4: the arm a symbol-led host message of header `hdr` and atom 0's symbol id `id`
    /// runs (one of [`Self::host_sels`]): inside the header's arm, `Let(w, Pay(0))` and an `If` chain on `w`'s bits
    /// (the id's f32 value), the last arm the chain's final `else`.
    pub fn host_arm_sel(&self, hdr: u32, id: u32) -> Option<&[QStmt]> {
        if !self.host_sels.contains(&(hdr, id)) {
            return None;
        }
        let arm = self.host_arm_hdr(hdr)?;
        let w = match arm.first() {
            Some(QStmt::Let(w, QE::Pay(0))) => *w,
            _ => return None,
        };
        Self::chain_arm(&arm[1..], w, (id as f32).to_bits(), false)
    }

    /// The arm of `bits` in `rest`, a chain of `If`s on local `h`'s bits, or (`build_queue.rs`'s groups) a sequence of
    /// chains, each but the last ending in an arm tested with an empty `else`: `strict`, a chain that runs off its
    /// end does not hold the arm.
    fn chain_arm(mut rest: &[QStmt], h: u32, bits: u32, strict: bool) -> Option<&[QStmt]> {
        let on_h = |s: &QStmt| matches!(s, QStmt::If(QCond::BitsEq(QV::L(l), _), _, _) if *l == h);
        loop {
            match rest {
                [QStmt::If(QCond::BitsEq(QV::L(l), b0), a, b)] if *l == h => {
                    if *b0 == bits {
                        return Some(a);
                    }
                    if strict && b.is_empty() {
                        return None;
                    }
                    rest = b;
                }
                [.., last] if rest.len() > 1 && rest.iter().all(on_h) => {
                    let n = rest.len();
                    return rest[..n - 1]
                        .iter()
                        .find_map(|g| Self::chain_arm(std::slice::from_ref(g), h, bits, true))
                        .or_else(|| Self::chain_arm(std::slice::from_ref(last), h, bits, strict));
                }
                _ => return Some(rest),
            }
        }
    }

    /// The statement lists a dispatch of this target runs at its top level: a host target's arms, one per message
    /// it takes ([`Self::host_arm_hdr`], in [`Self::host_hdrs`]'s order), any other target's body.
    pub fn arms(&self) -> Vec<&[QStmt]> {
        if self.host.is_none() {
            return vec![&self.body];
        }
        self.host_hdrs
            .iter()
            .filter_map(|h| self.host_arm_hdr(*h))
            .collect()
    }
}

/// One `env~` (libs/pd/env~.pd = heavy `__env~f`) whose
/// output message enters the run-time queue: its window / period after sEnv_init's HV_SIMD_NONE clamps
/// ([E5]) and its dispatch target (the outlet's propagation, [Q4]). The signal loop owns its state
/// (`n`, the hanning weights, the 2 * window buffer, in the queue block after every other word).
#[derive(Clone, Debug, PartialEq)]
pub struct QEnv {
    pub node: NodeId,
    pub window: u32,
    pub period: u32,
    pub target: u32,
    /// The block length Pd runs its perform over: 64, or the `N` of a `block~ N` canvas below one tick (libpd /
    /// pdlang mode), which Pd runs `64 / N` times a tick.
    pub block: u32,
}

impl Default for QEnv {
    fn default() -> Self {
        QEnv {
            node: NodeId::new(0),
            window: 0,
            period: 0,
            target: 0,
            block: 64,
        }
    }
}

/// One queue-lowered `snapshot~`, in hvcc's signal order:
/// its armed cell (f32 word, 0 = __HV_SAMPLE_NULL) and the target its queued float runs.
#[derive(Clone, Debug, PartialEq)]
pub struct QSnap {
    pub node: NodeId,
    pub cell: CellId,
    pub target: u32,
    /// A pd-mode `vsnapshot~` (not a `snapshot~`): `cell` is the first of its [`VSNAP_CELLS`] cells (the stage the
    /// kernel writes, the block it publishes, the publish's Pd time), not one value cell.
    pub vsnap: bool,
    /// A pd-mode `print~`: its label (the creation symbol, else `print~`; [`PRINT_LABEL_MAX`] bytes at most). `cell`
    /// is the first of its [`print_cells`] cells: the count, the stage the kernel writes, the text it posts.
    pub print: Option<String>,
}

/// The lines of the control `print`s a reference run made: (the stamp, the label, the atoms).
pub type PrintLines = Vec<(u32, String, Vec<TVal>)>;
/// The posts of the `print~`s of a reference run: (the tick end, the label, the block's 64 values).
pub type PrintPosts = Vec<(u32, String, Vec<f32>)>;

/// The longest label a `print~` is lowered with: its text buffer is sized from it.
pub const PRINT_LABEL_MAX: usize = 64;
/// A `print~` posts the block's samples as rows of this many values.
pub const PRINT_ROW: u32 = 8;
/// The samples of a `print~`'s block: Pd's tick.
pub const PRINT_N: u32 = 64;
/// A `print~`'s cells from [`QSnap::cell`]: the count (word 0), then [`PRINT_N`] words of stage, then the text.
pub const PRINT_STAGE: u32 = 1;
pub const PRINT_TEXT: u32 = 1 + PRINT_N;
/// The longest row of text: [`PRINT_ROW`] values of at most 10 bytes (`%.4g`: `-1.234e+38`), two spaces after each,
/// and the newline.
pub const PRINT_ROW_BYTES: u32 = PRINT_ROW * (10 + 2) + 1;

/// The bytes of a `print~` text buffer for `label_len` bytes of label: the `label:` line, [`PRINT_N`] / [`PRINT_ROW`]
/// rows and one NUL.
pub fn print_text_bytes(label_len: usize) -> u32 {
    label_len as u32 + 2 + (PRINT_N / PRINT_ROW) * PRINT_ROW_BYTES + 1
}

/// The cells of a `print~` with a label of `label_len` bytes.
pub fn print_cells(label_len: usize) -> CellId {
    CellId::new(PRINT_TEXT + print_text_bytes(label_len).div_ceil(4))
}

/// A `vsnapshot~`'s cells from [`QSnap::cell`]: `VSNAP_N` words of stage, written one sample per call by
/// `pdlang_qsnap<k>`; the same `VSNAP_N` words of held block, the stage copied at the tick's last sample (Pd's
/// `x_vec`, which a bang reads while the next tick's stage is still being written); and the tick end `A` of that copy
/// (Pd's `x_time`), two words, f64 bits (libpd mode) or the i64 clock count (pdlang mode's sample clock).
pub const VSNAP_N: u32 = 64;
pub const VSNAP_HELD: u32 = VSNAP_N;
pub const VSNAP_XT: u32 = 2 * VSNAP_N;
pub const VSNAP_CELLS: u32 = 2 * VSNAP_N + 2;

/// Pd's `vsnapshot_tilde_bang` index (`d_ctl.c:571`) for `elapsed` clock units since `x_time`: `(int)(clock_gettimesince
/// (x_time) * x_sampspermsec)` (`m_sched.c:156-159`: `(pd_systime - x_time) / TIMEUNITPERMSEC`, a binary32 `sr / 1000`
/// as `x_sampspermsec`, `d_ctl.c:559`) clamped to `0 .. VSNAP_N - 1` (a negative index to 0).
pub fn pd_vsnap_index(elapsed: f64, sr: f64) -> usize {
    let sps = (sr as f32 / 1000.0f32) as f64;
    let i = (elapsed / super::PD_UNITS_PER_MS * sps) as i32;
    i.clamp(0, VSNAP_N as i32 - 1) as usize
}

/// [`pd_vsnap_index`] with pdlang mode's sample clock: the index is the sample of the message's own time inside the
/// tick, `(elapsed + eps) / us` ([`sclock_sample`], rule P's slack), so a host message delivered at its own sample
///  reads the previous tick's block at that offset whatever the tick end's rounding.
pub fn pd_vsnap_index_sc(elapsed: i64, us: i64) -> usize {
    (elapsed + sclock_print_eps(us))
        .div_euclid(us)
        .clamp(0, VSNAP_N as i64 - 1) as usize
}

/// One queue-lowered `threshold~` (libpd / pdlang mode only), Pd 0.56-5's
/// `threshold_tilde_perform` (`d_ctl.c:736-860`): its [`THR_CELLS`] f32 state cells from `cell` ([`THR_STATE`] ..
/// [`THR_FIRED`]) and the target its clock runs (`threshold_tilde_tick`: a bang out of outlet 0 if the state is
/// high, else out of outlet 1, read when the clock runs).
#[derive(Clone, Debug, PartialEq)]
pub struct QThr {
    pub node: NodeId,
    pub cell: CellId,
    pub target: u32,
}

/// A queue-driven `tabplay~` whose right outlet is connected. Pd's
/// `tabplay_tilde_perform` (d_array.c) calls `clock_delay(x_clock, 0)` in the tick its play reaches its end, and the
/// clock's `tabplay_tilde_tick` bangs the right outlet at the next tick start. `cell`: one f32 queue cell, set by the
/// signal side in that tick and cleared when the clock is queued at the tick's last sample (lower/queue_init.rs
/// `build_pd_tabpdone_kernel`); `target`: the bang out of outlet 1.
#[derive(Clone, Debug, PartialEq)]
pub struct QTabDone {
    pub node: NodeId,
    pub cell: CellId,
    pub target: u32,
}

/// A queue-lowered `bang~` (libpd / pdlang mode). Pd's `bang_tilde_perform` (d_misc.c) is only
/// `clock_delay(x_clock, 0)` and the clock's `bang_tilde_tick` bangs the outlet, so the bang runs at the next tick
/// start, before that tick's samples. There is no state cell: the signal side queues `target` at every tick's last
/// sample (lower/queue_init.rs `build_pd_bang_kernel`), in Pd's DSP order among the tick's other clocks; `target`:
/// the bang out of outlet 0.
#[derive(Clone, Debug, PartialEq)]
pub struct QBang {
    pub node: NodeId,
    pub target: u32,
}

/// The `threshold~` cells, offsets from [`QThr::cell`]: `x_state` (0 / 1), `x_hithresh`, `x_lothresh`,
/// `x_hideadtime`, `x_lodeadtime`, `x_deadwait` (ms), and whether this tick still looks for a crossing.
pub const THR_STATE: u32 = 0;
pub const THR_HI: u32 = 1;
pub const THR_LO: u32 = 2;
pub const THR_HIDEAD: u32 = 3;
pub const THR_LODEAD: u32 = 4;
pub const THR_WAIT: u32 = 5;
pub const THR_ACTIVE: u32 = 6;
/// A crossing in this tick sets it; the clock is queued at the tick's last sample, in Pd's DSP order
/// among the tick's `env~` / `threshold~` clocks (all set during `dsp_tick`).
pub const THR_FIRED: u32 = 7;
pub(crate) const THR_CELLS: u32 = 8;

/// One `__delay` (libs/pd/delay.pd, pipe.pd, metro.pd), in creation order.
#[derive(Clone, Debug, PartialEq)]
pub struct QDelay {
    /// The user's object it belongs to (diagnostics / docs).
    pub(crate) origin: NodeId,
    /// `cDelay_init(.., {float(delay)}f)`: the creation ms (f32).
    pub init_ms: f32,
    /// The creation time unit in ms (1.0 = none, always in hvcc mode; [`super::pd_creation_unit`]): a message set
    /// at Pd time `s` fires at `s + unit * ms` ([`super::pd_time_u`]). Only the libpd / pdlang-mode `delay` /
    /// `metro` with a creation tempo and unit (`__delay ms unit`) has another value.
    pub unit: f32,
    /// Proven upper bound on its pending messages (<= 8 in hvcc mode; <= the pool cap in libpd / pdlang mode,
    /// [`super::pd_delay_slots_max`]).
    pub(crate) bound: u32,
    /// The slots of its pool ([`delay_slot_count`]: 8 in hvcc mode, `max(8, bound)` in pd
    /// modes; exactly the cap for a capped pool). The queue block holds them in delay order (docs/STATE-ABI.md 4r).
    pub slots: u32,
    /// Some dispatch flushes it.
    pub(crate) flushed: bool,
    /// libpd / pdlang mode: a flushed `pipe` or `makenote` that may hold more than one pending message. Pd sends the
    /// pending messages of a flush (`pipe_flush`, `makenote_stop`) newest first, over a LIFO hang list
    /// (`x_time.c:618-621`, `x_midi.c:910-921`), so its pool keeps each slot's schedule number and the flush walks the
    /// used slots by it, newest first. `false` for every other delay, whose flush walks the slots in slot order
    /// (always in hvcc mode: hvcc's `cDelay_onMessage`).
    pub newest_first: bool,
    /// In libpd / pdlang mode, a delay no rule bounds by the pool cap ([`super::pd_delay_slots_max`]: 64 by
    /// default, `--max-pending-messages`) gets a pool of exactly the cap's
    /// slots (the static capacity `delay-pool-cap`, docs/DESIGN-compat.md): a schedule into a full pool is
    /// dropped, and the first drop of the box posts [`delay_pool_cap_post`]. `Some((cell, class))` holds the box's
    /// "posted" flag cell (0 at creation) and its class (`pipe`); `None` for every proven pool (and always in hvcc
    /// mode).
    pub capped: Option<(u32, String)>,
    /// In hvcc mode, a delay no rule bounds by 8 gets hvcc's own pool of 8 slots (`delay-pool-cap`): a schedule into
    /// a full pool is dropped silently, as hvcc's `__delay` does when built without asserts (HvControlDelay.c:54-61
    /// schedules nothing when no slot is free). `Some(class)` names its box's class (`pipe`) for the compile warning;
    /// `None` for every proven pool and always in the pd modes. It needs no cell: the generated code's full-pool
    /// branch skips the schedule, as it does for every pool.
    pub silent_cap: Option<String>,
}

impl Default for QDelay {
    fn default() -> Self {
        QDelay {
            origin: NodeId::new(0),
            init_ms: 0.0,
            unit: 0.0,
            bound: 0,
            slots: 0,
            flushed: false,
            newest_first: false,
            capped: None,
            silent_cap: None,
        }
    }
}

impl QDelay {
    /// The statements of a dropped schedule on a capped delay: the box's first drop posts, every later one is
    /// silent (`If(posted == 0, [Print error, Store(posted, 1)], [])`, on the posted cell's loaded value `v`).
    pub fn cap_drop_post(&self, v: QV) -> Option<QStmt> {
        let (cell, class) = self.capped.as_ref()?;
        let atoms = delay_pool_cap_post(class, self.slots)
            .into_iter()
            .map(QAtom::Sym)
            .collect();
        Some(QStmt::If(
            QCond::BitsEq(v, 0.0f32.to_bits()),
            vec![
                QStmt::Print {
                    label: "error".to_string(),
                    atoms,
                },
                QStmt::Store(CellId::new(*cell), QV::K(1.0)),
            ],
            Vec::new(),
        ))
    }
}

/// The console post of the first dropped schedule of a capped delay (`class` its box's class, e.g. `pipe`): the
/// atoms of an `error` print, `<class>: pending capacity <cap> full: message dropped` (`cap` its pool's slots, the
/// pool cap of its build: 256 by default).
pub(crate) fn delay_pool_cap_post(class: &str, cap: u32) -> Vec<String> {
    vec![
        format!("{}:", class),
        "pending".to_string(),
        "capacity".to_string(),
        cap.to_string(),
        "full:".to_string(),
        "message".to_string(),
        "dropped".to_string(),
    ]
}

impl QueuePlan {
    /// One compile warning per capped delay box (`QDelay::capped`, `QDelay::silent_cap`), in delay order: the box,
    /// its node and the cap.
    pub fn capped_warnings(&self) -> Vec<super::Warning> {
        self.delays
            .iter()
            .filter_map(|d| {
                if let Some((_, cls)) = &d.capped {
                    Some(super::Warning::new(
                        super::warn::DELAY_POOL_CAP,
                        Some(d.origin),
                        format!(
                            "control: `{}` (node {}): no rule bounds its pending messages, so it keeps \
                             at most {} (a schedule into a full pool is dropped and posts `{}: pending capacity {} \
                             full: message dropped` once)",
                            cls, d.origin, d.slots, cls, d.slots
                        ),
                    )
                    .about(cls))
                } else {
                    d.silent_cap.as_ref().map(|cls| {
                        super::Warning::new(
                            super::warn::DELAY_POOL_CAP,
                            Some(d.origin),
                            format!(
                                "control: `{}` (node {}): no rule bounds its pending messages by {}, so it keeps \
                                 at most {} as hvcc's `__delay` does (a schedule into a full pool is dropped \
                                 silently; hvcc built with asserts aborts there instead)",
                                cls, d.origin, d.slots, d.slots
                            ),
                        )
                        .about(cls)
                    })
                }
            })
            .collect()
    }
}

/// hvcc's message queue AT RUN TIME
/// (docs/DESIGN-control-timed.md sections 2-3 and 6 step 2,
/// docs/DESIGN-control-runtime.md section 14, docs/STATE-ABI.md 4r).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct QueuePlan {
    /// Initial values of the f32 state cells.
    pub cells: Vec<f32>,
    pub delays: Vec<QDelay>,
    /// Target 0 is the loadbang.
    pub targets: Vec<QTarget>,
    /// Queue nodes: 8 x delays + 1 (+1 per flushed delay).
    pub capacity: u32,
    /// The most payload floats of any target.
    pub max_pay: u32,
    /// Queue nodes reserved for host messages (0 = no host target: the layout and IR
    /// of every earlier queue patch are unchanged).
    pub host_nodes: u32,
    /// The exported parameter descriptor (`pdlang_param_info`): hvcc's entries (extern receives, out parameters, out
    /// events), then one type-4 "receive in" entry per other host receiver, by name. Empty when the patch has neither
    /// (no symbol is emitted then).
    pub params: Vec<HostParam>,
    /// The plain host receivers (a `r NAME` nothing in the patch sends to), as (the first receive of the
    /// name in the user's patch numbering, name). Each is a host target (floats 1..=4 and a bang) addressed by the hash of its
    /// name, and has a type-4 entry in `params` (hvcc's getParameterInfo lists externs only). Only the render ABI reads this
    /// list (a warning: it has no host input); no layout or code depends on it.
    pub plain_host: Vec<(NodeId, String)>,
    /// Receives that HAVE an in-patch sender and that hvcc therefore also addresses by hash, but that this
    /// plan could NOT make host targets because the larger dispatch program broke a queue bound (the plan was built without
    /// them): (first receive of the name in the user's patch, name, the cause: the queue's refusal of the larger
    /// program, or the host cap's reason, a refusal of no box). `pdlang_send` answers 0 for their
    /// entries, the reference machine for their hashes (never 1: hvcc delivers), and the compiler warns once per cause on the ctx ABI. Empty for every plan where all
    /// of them are host targets (no layout or code depends on it beyond that answer).
    pub no_host_input: Vec<(NodeId, String, pdlang_front::diag::Diag)>,
    /// The message-driven `sig~` (incl. pd2hv's inserted binop vars) the queue writes,
    /// as (node, state cell): the cell holds the f32 value the signal loop reads each sample (after
    /// that sample's due messages, [Q2]); its init value is the sig~'s arg. Empty on every earlier
    /// queue plan (unchanged layout and IR).
    pub sig_cells: Vec<(NodeId, CellId)>,
    /// The message-driven `osc~` (control on its frequency inlet) the queue drives, as
    /// (node, state cell): the cell holds the i32 phase increment (init: the creation arg's, written by
    /// the signal lowering's init). Empty on every earlier queue plan.
    pub osc_cells: Vec<(NodeId, CellId)>,
    /// The nodes of `osc_cells` that are a `phasor~` (`__phasor_k~f`, no cosine stage); the
    /// cell is the same i32 increment. Empty on every earlier queue plan.
    pub phasor_nodes: Vec<NodeId>,
    /// The state cells that hold a `__random`'s u32 state as BITS (their init value is
    /// written by bits, never through a float constant). Empty on every earlier queue plan.
    pub rand_cells: Vec<CellId>,
    /// The queue-driven `line~` as (node, first of its four cells n x m t, all zero at
    /// init = sLine_init [L3]); the signal loop runs `__hv_line_f` on them each sample after the due
    /// messages. Empty on every earlier queue plan.
    pub line_cells: Vec<(NodeId, CellId)>,
    /// libpd / pdlang mode: the `line~`s of `line_cells` in a reblocked canvas (a region, or a canvas below one tick,
    /// `n < 64`), as (first cell, block): a ramp's tick count is in runs of the canvas
    /// ([`crate::control::pd_line_nticks_at`]) and its kernel steps once a run. Empty for every patch without one.
    pub line_blocks: Vec<(CellId, crate::control::LineBlock)>,
    /// libpd / pdlang mode: each queue-driven `vline~` as (node, first cell, segment cap), node order; the signal
    /// loop runs its perform on the cells each sample after the due messages ([`crate::control::vline`]).
    pub vline_cells: Vec<(NodeId, CellId, u32)>,
    /// The `bp~` whose centre frequency the queue sets, as (node, first of its three
    /// coefficient cells b0 a1 a2; their init values are written by the signal lowering's init from the
    /// loadbang chain); the biquad reads them each sample. Empty on every earlier queue plan.
    pub bp_cells: Vec<(NodeId, CellId)>,
    /// The `env~`s whose message enters the queue, in hvcc's signal-function order
    /// ([Q5]: their equal-stamp messages are FIFO in that order). Empty on every earlier queue plan.
    pub envs: Vec<QEnv>,
    /// The queue-lowered `snapshot~`s, in hvcc's signal-function order. Empty on every
    /// earlier queue plan.
    pub snaps: Vec<QSnap>,
    /// The queue-lowered `threshold~`s (libpd / pdlang mode), in signal order. Empty on
    /// every earlier plan and in hvcc mode.
    pub thrs: Vec<QThr>,
    /// The queue-driven `lop~` / `hip~` cutoff, as (node, first of its three cells gain b
    /// fc: lop~'s k / hip~'s g, the rpole coefficient, the stored cutoff). gain and b start at the loadbang chain's
    /// values (written by the signal lowering's init); the filter reads them each sample. Empty on every earlier plan.
    pub lop_cells: Vec<(NodeId, CellId)>,
    /// The `osc~`s whose phase the queue sets, as (node, first of its two cells: the u32
    /// phase as bits, a pending flag); each sample, after its due messages, a set flag copies the bits into the
    /// oscillator's phase and clears. Empty on every earlier plan.
    pub phase_cells: Vec<(NodeId, CellId)>,
    /// The queue-driven `vcf~` q, as (node, first of its four cells: min~ right, invq, ampcorrect,
    /// the stored q), initialised to the creation q's folded chain; the signal reads the first three each sample
    /// after its due messages. Empty on every earlier plan.
    pub vcf_cells: Vec<(NodeId, CellId)>,
    /// The queue-driven `biquad~` coefficients, as (node, first of its
    /// five cells fb1 fb2 ff1 ff2 ff3, Pd's `x_fb1` .. `x_ff3`), initialised to `sigbiquad_list` of the creation args;
    /// each list into the left inlet stores them ([`crate::control::pd_biquad_list`]); the signal reads all five each
    /// sample after its due messages. Empty on every earlier plan and in hvcc mode.
    pub biquad_cells: Vec<(NodeId, CellId)>,
    /// The queue-driven `tabwrite~`s, as (node, first of its two cells:
    /// the `start` onset and a pending command, 0 none, 1 start (`bang` = `start 0`), 2 `stop`), both 0 at init. Each
    /// sample, after its due messages, the signal side applies a pending command to the writer's phase
    /// (`tabwrite_tilde_start` / `_stop`, d_array.c) and clears it (lower/eval/tabsig.rs). Empty on every earlier
    /// plan and in hvcc mode.
    pub tabw_cells: Vec<(NodeId, CellId)>,
    /// The queue-driven `tabplay~`s (every compat mode: hvcc mode lowers Pd's class), as (node, first of its three cells:
    /// the list's onset and length, then a pending command, 0 none, 1 the list method (`bang` = the empty list, a
    /// float a one-atom list), 2 `stop`), all 0 at init. Each sample, after its due messages and before its signal,
    /// the signal side applies a pending command to the player's phase and limit (`tabplay_tilde_list` / `_stop`,
    /// d_array.c) and clears it (lower/eval/tabsig.rs `tabplay_apply`; at a 64-sample tick start only). Empty on every
    /// earlier plan.
    pub tabp_cells: Vec<(NodeId, CellId)>,
    /// The queue-driven `tabosc4~`s (a control edge into the phase
    /// inlet), as (node, first of its two cells: the phase a float sets (Pd's t_float) and a pending flag, 0 none, 1
    /// set), both 0 at init. A float stores the phase and the flag (the last one before a tick start wins). At the next
    /// 64-sample tick start (the sample whose tick index is 0), before its signal, the signal side sets Pd's `x_phase`
    /// to the phase (f32 -> f64, Pd's `tabosc4_tilde_ft1`) and clears the flag (lower/eval/tabsig.rs
    /// `tabosc_apply`); a flag set mid-tick (a pdlang-mode host message at its sample offset) waits for that tick start.
    /// Empty on every earlier plan and in hvcc mode.
    pub tabo_cells: Vec<(NodeId, CellId)>,
    /// The queue-driven `delread~`s (a control edge into the delay-time inlet 0,
    /// [`crate::control::q_delread_target`]), as (node, first of its two cells: the delay in ms a float sets (Pd's
    /// `x_deltime`) and a pending flag, 0 none, 1 set), both 0 at init. A float stores the delay and the flag (the
    /// last one before a tick start wins). At the next 64-sample tick start, before its signal, the signal side turns
    /// the delay into Pd's `delsamps` (d_delay.c `sigdelread_float`: rounded, clamped to the line) and moves the
    /// reader's head that far behind its line's write head, then clears the flag (lower/delay.rs
    /// `pd_delread_apply`): Pd's perform routine reads `delsamps` once per block. hvcc mode: the ms cell starts at the
    /// creation argument, a message with a float first atom stores it and every message sets the flag; at the
    /// message's own sample, before its signal, the signal side re-seeks the reader from the table's write head as
    /// hvcc's libs/pd/delread~.pd does and clears the flag (lower/delay.rs `hv_delread_apply`).
    pub delr_cells: Vec<(NodeId, CellId)>,
    /// The narrowed candidate list of each `set`-re-targeted
    /// signal table object (a `tabread~` / `tabread4~` reader or a `tabwrite~` writer), as (node, the ordered names:
    /// own at 0, then the constant-`set` names, then the declared tables the queue's id analysis reaches). It is the
    /// single source of truth for the selector indices (control/symvals.rs `pd_sig_tab_names`) and codegen's `alts`
    /// (lower/eval/tabsig.rs): index `k + 1` in the selector cell is the name at position `k`, so the queue and the
    /// signal side never diverge. A run-time `set $k` box fed a symbol id narrows the list to that id range; a box
    /// with only constant `set`s holds every declared table. Empty on every earlier plan and in hvcc mode.
    pub tabsel_names: Vec<(NodeId, Vec<String>)>,
    /// The queue-driven `tabplay~`s whose right (done) outlet is
    /// connected, in node order: each one's fired cell and the target its clock runs (`tabplay_tilde_tick`: a bang out
    /// of outlet 1). Empty on every earlier plan and in hvcc mode.
    pub tabp_dones: Vec<QTabDone>,
    /// libpd / pdlang mode: the queue-lowered `bang~`s, in node order: each one's target (a bang out of outlet 0),
    /// queued at every tick's last sample. Empty on every earlier plan and in hvcc mode (its `bang~` is the
    /// expanded abstraction, `QueuePlan::hv_bang`).
    pub bangs: Vec<QBang>,
    /// The control tables a run-time `__tabread` reads, as their exact binary32
    /// contents (hTable_initWithData / hTable_init, quotes fm9 [C1] [C2]). READ-ONLY: a queue plan holds a
    /// table only when no dispatch writes or re-targets it (a `tabwrite`, a `set`, keep their refusals), so the
    /// IR emits each as a private constant global, not state (docs/STATE-ABI.md unchanged). Empty on every
    /// earlier plan.
    pub tables: Vec<Vec<f32>>,
    /// The tables control objects write at run time (`tabwrite`, `array
    /// set`), as (name, first cell, points): each is the run of [`QueuePlan::cells`] from its first cell, initialised
    /// to Pd's load-time contents, read by [`QE::CellAt`] and written by [`QStmt::StoreAt`]. A table `array size`
    /// resizes at run time is followed by its length cell, `(pd_mtab_len_key(name), cell, 1)`. Empty on every earlier
    /// plan and in hvcc mode (unchanged layout and IR). The pd-mode signal table readers find their cells here.
    pub mtabs: Vec<(String, u32, u32)>,
    /// libpd / pdlang mode: the host-loaded `soundfiler read`s (soundfiler.rs `host_reads`), in the load cascade's
    /// order: `pdlang_init` calls `pdlang_host_load` for each, after the cells are set, and the init target sends the
    /// result out of the box's outlets. Empty for every patch without one (no import, unchanged IR).
    pub host_loads: Vec<QHostLoad>,
    /// The shared dispatch bodies the targets' `sbody` call. Empty (and every `sbody`
    /// None) when no (node, inlet, message) send is reached from two places: the plan is then the flat one.
    pub procs: Vec<QProc>,
    /// Some(TIMED_SR_FLOOR_HZ) when a delay's pending bound was
    /// proven by Rule T, which holds for sr >= that floor (docs/STATE-ABI.md "Host parameters"); None on every
    /// other plan. Not read by the IR (no layout or code change). Also set when T4 proved a bound
    /// whose resets a metro spaces (docs/DESIGN-control-runtime.md section 43).
    pub(crate) sr_floor: Option<f64>,
    /// `-fcompat=libpd`. A node's time is Pd's
    /// time `s` (f64, [`crate::control::PD_UNITS_PER_MS`] per ms; a delay's child is `s + 14112 * (f64) ms`, never
    /// truncated), nodes run in `(s, insertion)` order, and delivery happens only at 64-sample tick starts (`now & 63
    /// == 0`: `A += TPT`, then every node with `s < A`). A delay holds its ms (f32), not samples. `false` in hvcc mode
    /// (unchanged layout and IR).
    pub pd: bool,
    /// The queue's times are integer
    /// sample counts ([`SClock`]) instead of Pd's f64 time: the same 64-sample tick delivery, no f64 queue time.
    /// Plus a host message at its own sample (`QMachine::before_sample_pd`).
    pub sclock: bool,
    /// Every `osc~` of [`QueuePlan::osc_cells`] (not a
    /// `phasor~`) has a second cell after its increment cell, the low 11 bits of Pd's 2^-43-cycle step
    /// (lower kernels.rs `PD_OSC_WORDS` word 2), so a run-time frequency message sets Pd's whole step.
    /// `false` in hvcc and pdlang mode (unchanged layout and IR).
    pub pd_osc_lo: bool,
    /// The static symbol table of a pd-mode plan with a run-time symbol ([`QAtom::Id`]): id `k` names `syms[k]`, id 0
    /// is the empty symbol, every string appears once ([`super::SymTab`]). The IR emits it as rodata (the strings and
    /// a `u32` offset each), never ctx. Empty on every plan without a run-time symbol and in hvcc mode (unchanged
    /// layout and IR).
    pub syms: Vec<String>,
    /// The C external boxes the queue calls ([`QStmt::ExtCall`]), in box order. Empty on every plan without one and in
    /// hvcc mode (unchanged layout and IR).
    pub exts: Vec<QExt>,
    /// The clocks of [`QueuePlan::exts`], in instance then creation order. Each takes two queue nodes in
    /// [`QueuePlan::capacity`]: its one pending node, and the node of its own firing while the callback sets it again.
    /// Empty on every plan whose externals have no clock (unchanged layout and IR).
    pub ext_clocks: Vec<QExtClock>,
    /// The creation time units of the pd-mode `timer`s ([`QE::PdTimer`]) that have one other than 1.0: (the timer's
    /// start cell, the unit in ms; [`super::pd_creation_unit`]). Empty on every plan without one (unchanged layout and
    /// IR) and in hvcc mode.
    pub timer_units: Vec<(u32, f32)>,
    /// `-fhost-gui`: the display entry of each listed box that reports its value (docs/DESIGN-host-gui.md section
    /// 4), in box-index order. Empty on every plan built without the flag (unchanged layout and IR).
    pub gui: Vec<QGui>,
    /// `-fhost-gui`: the cell marking that the first `pdlang_process` call's report was made (0 at init, then 1);
    /// read only when [`QueuePlan::gui`] is not empty.
    pub gui_first: CellId,
    /// `-fhost-gui`: the input entry of each listed box whose user action the queue lowers (docs/DESIGN-host-gui.md
    /// section 4, "A GUI input is a host node"), in box-index order. Empty on every plan built without the flag.
    pub gui_in: Vec<QGuiIn>,
}

/// One `-fhost-gui` input entry (docs/DESIGN-host-gui.md section 4, "Index addressing"): the box's input target and
/// what `pdlang_gui_input` / `pdlang_box_click` do before they queue a message to it.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct QGuiIn {
    /// The box's index in the `-fhost-gui` box table (`pdlang_box_info`).
    pub index: u32,
    /// The box's input target, a host target ([`QTarget::gui_in`]).
    pub target: u32,
    /// The atom counts the target takes, as `pdlang_send`'s kind mask: bit `n` set iff it takes `n` atoms (`n` = 0: a
    /// bang, the click of a `tgl`), each of a kind [`Self::kinds`] allows.
    pub mask: u32,
    /// The kinds of atom the target takes: bit 0 a float, bit 1 a symbol (one the plan's symbol table names, its id
    /// in the payload word). A `symbolatom` takes symbols only, a `listbox` both, every other box floats only.
    pub kinds: u32,
    /// A float is clipped to `lo..=hi` before it is queued (sliders, radios); `None`: not clipped.
    pub range: Option<(f32, f32)>,
    /// A float is truncated to an integer before the clip (radios: the cell a click selects).
    pub trunc: bool,
    /// A `msg` box: only `pdlang_box_click` queues to it (a bang, which its target runs as a float 0 into the box).
    pub click: bool,
}

/// One `-fhost-gui` display entry (docs/DESIGN-host-gui.md section 4, "The displayed-value store"): the box's value
/// cells, the value last reported and the ts of the last change, all queue cells (the `ts` cell holds a u32 as bits).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct QGui {
    /// The box's index in the `-fhost-gui` box table (`pdlang_box_info`).
    pub index: u32,
    /// The first of the box's `n` value cells: the value the box outputs on a bang (a `vu`'s rms then peak).
    pub cell: CellId,
    /// The value cells, one atom each: 1 for a float box, 2 for a `vu`.
    pub n: u32,
    /// The first of the `n` cells holding the value last reported.
    pub shown: u32,
    /// The cell holding the ts (u32 bits) of the last store that changed a value cell's bits.
    pub ts: u32,
    /// A `bng`: the value cell is its bang counter, reported with no atoms when it moved (not on the first call
    /// unless it moved: a bng has no value to show).
    pub bang: bool,
    /// A `symbolatom`: its one value cell holds a symbol's id ([`QueuePlan::syms`]) as its f32 value, reported as
    /// that symbol.
    pub sym: bool,
    /// A `listbox`: value cell 0 holds the header of its atoms ([`QTarget::host_sym_header`] of their kinds, id 0) as
    /// its f32 value, cells 1.. the atoms (a float, or a symbol's id as its f32 value), 0 past the count; reported as
    /// the header's count of atoms.
    pub list: bool,
}

impl QueuePlan {
    /// `-fhost-gui`: the display entry whose value cells hold cell `c`, if any.
    pub fn gui_of_cell(&self, c: u32) -> Option<&QGui> {
        self.gui
            .iter()
            .find(|g| (g.cell..CellId::new(g.cell.get() + g.n)).contains(&CellId::new(c)))
    }

    /// The build's `--max-host-atoms` N: the atom words of every host target ([`QTarget::host_hdr_word`]);
    /// HOST_MAX_FLOATS, the default, in a plan with no host target.
    pub fn host_atoms(&self) -> u32 {
        self.targets
            .iter()
            .find(|t| t.host.is_some())
            .map_or(super::HOST_MAX_FLOATS, |t| t.npay)
    }

    /// The creation time unit of the timer whose start cell is `cell` (1.0 = none).
    pub fn timer_unit(&self, cell: CellId) -> f32 {
        self.timer_units
            .iter()
            .find(|(c, _)| *c == cell.get())
            .map_or(1.0, |(_, u)| *u)
    }
}

/// pdlang mode's queue clock, an i64 time with no f64 arithmetic. The unit is `2^-frac_bits` of Pd's own time unit
/// (`m_sched.c`: [`super::PD_UNITS_PER_MS`] = 14112 per ms), so
/// a delay of `ms` is exact ([`sclock_units`]: `ms * (14112 << frac_bits)` from the f32's integer and fraction parts),
/// and so is a sample at every rate that divides `14112000 << frac_bits` (22.05, 44.1, 48, 88.2, 96 kHz and more):
/// `us` units ([`sclock_us`], set at init from the run-time sr). The tick end `A` grows by `64 * us` per tick, so the
/// tick delivery is Pd's (every node with `s < A` at the tick start, FIFO on equal times) and two Pd times that are
/// equal stay equal. (A count of `2^-24` samples from the f32 `ms * ((float)sr / 1000)` would be inexact at
/// 44.1 kHz.)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SClock {
    /// Fraction bits kept below Pd's time unit.
    pub frac_bits: u32,
}

/// The clock rule pdlang mode builds. 16 fraction bits below Pd's unit (a ms is `441 << 21`
/// units, exact in f32), so an f32 ms with at most 21 fraction bits converts exactly; an i64 spans 2^63 / (14112 <<
/// 16) ms = 115 days.
pub const fn sclock_rule() -> SClock {
    SClock { frac_bits: 16 }
}

/// Pd's time units per second (`TIMEUNITPERSECOND`, `32 * 441000`).
pub const PD_UNITS_PER_SEC: u64 = 14_112_000;

/// The clock units of one ms, `14112 << k` (= `441 << (k + 5)`).
pub const fn sclock_ms_unit(c: SClock) -> i64 {
    14112i64 << c.frac_bits
}

/// The clock units of one sample at `sr`, `(14112000 << k) / (u32) sr` (integer division, at init; exact at
/// every rate dividing `14112000 << k`), clamped to `1..=u32::MAX` (it is stored in a 32-bit word): a host message's
/// offset and a print's sample. (Pd's tick is not `64 * us`: [`sclock_tick`].)
pub fn sclock_us(sr: f64, c: SClock) -> i64 {
    let s = (sr as u32).max(1) as u64;
    ((PD_UNITS_PER_SEC << c.frac_bits) / s).clamp(1, u32::MAX as u64) as i64
}

/// Pd's tick length in clock units, libpd mode's [`super::pd_tpt`] (`m_sched.c`: `(double)((float)64 /
/// (float)sr) * 14112000`, a binary32 quotient, so a hair off `64 * 14112000 / sr`: 20479.9996 units at 44.1 kHz)
/// times `2^k`, as an integer part and 32 more fraction bits. The tick end grows by it per tick with a carry
/// ([`SClockTick::advance`]), so after `n` ticks it is `n * T` to 2^-32 units (Pd adds `TPT` in f64), with no f64 per
/// tick. Computed once at init (f64 there, as libpd mode's `TPT`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SClockTick {
    /// `floor(T)`, clock units.
    pub(crate) int: i64,
    /// `floor((T - floor(T)) * 2^32)`.
    pub(crate) frac: u32,
}

pub fn sclock_tick(sr: f64, c: SClock) -> SClockTick {
    let t = super::pd_tpt(sr) * (1u64 << c.frac_bits) as f64;
    let int = t as i64;
    let frac = ((t - int as f64) * 4294967296.0) as u32;
    SClockTick { int, frac }
}

impl SClockTick {
    /// One tick: `(a, f) += (int, frac)` with the carry of the 32-bit fraction `f`.
    pub(crate) fn advance(self, a: i64, f: u32) -> (i64, u32) {
        let (f2, carry) = f.overflowing_add(self.frac);
        (a + self.int + carry as i64, f2)
    }

    /// The end of tick `n - 1` (the start of tick `n`): `n * int + floor(n * frac / 2^32)`, what `n` advances from 0
    /// give (n < 2^32).
    pub(crate) fn end(self, n: u64) -> i64 {
        n as i64 * self.int + ((n * self.frac as u64) >> 32) as i64
    }

    /// The tick that holds time `s >= 0`: the largest `n` with `end(n) <= s` (n < `int`, about 2^30 ticks at 44.1
    /// kHz, 7.5 days).
    pub fn holding(self, s: i64) -> u64 {
        let n = (s / (self.int + 1)) as u64;
        if self.end(n + 1) <= s {
            n + 1
        } else {
            n
        }
    }
}

/// [`SClock`]'s conversion of a delay. The clock units of a non-negative f32 ms `x` (NaN -> 0),
/// `x * (14112 << k)` rounded to the unit, as the IR computes it with f32 and integer instructions only: `w =
/// fptoui.sat.i32(x)`, `y = (x - (float)w) * 2^(k + 5)` (both exact), `w2 = fptoui.sat.i32(y)`, `f =
/// fptoui.sat.i32((y - (float)w2) * 441 + 0.5)`, `w * (14112 << k) + w2 * 441 + f`. Exact unless `x` has more than
/// `k + 5` fraction bits (then within half a unit). Delays of 2^32 ms or more (49.7 days) saturate.
pub fn sclock_units(x: f32, c: SClock) -> i64 {
    let w = x as u32;
    let y = (x - w as f32) * (1u64 << (c.frac_bits + 5)) as f32;
    let w2 = y as u32;
    let f = ((y - w2 as f32) * 441.0 + 0.5) as u32;
    (w as i64) * sclock_ms_unit(c) + (w2 as i64) * 441 + f as i64
}

/// [`sclock_units`] of a clock with a creation time unit `unit` (ms; [`super::pd_creation_unit`]): the clock units of
/// `unit * x` ms, `x` a non-negative f32 ms (NaN -> 0). Pd's time of the firing is `(double) unit * 14112 * x`
/// (`m_sched.c:113-122`, [`super::pd_time_u`]); the product of two f32 is exact in f64, so this rounds that exact
/// product to the nearest clock unit (the grid is `2^-frac_bits` of Pd's unit): `floor(x * unit * (14112 <<
/// k) + 0.5)` in f64, saturated to `i64`, as the IR computes it. It is [`sclock_units`] itself for `unit == 1.0`
/// (the f32-only conversion, exact for an `x` with at most `k + 5` fraction bits). A product with more fraction
/// bits than the grid (`0.3 sec`: f32 0.3 * 1000) is within half a clock unit of Pd's time, 1/925 of a sample at
/// 48 kHz; `sec` / `min` of a dyadic value are exact.
pub fn sclock_units_u(x: f32, unit: f32, c: SClock) -> i64 {
    if unit == 1.0 {
        return sclock_units(x, c);
    }
    let v = x as f64 * unit as f64 * sclock_ms_unit(c) as f64 + 0.5;
    // `as` saturates and maps NaN to 0, as the IR's `llvm.fptosi.sat`.
    v.floor() as i64
}

/// The slack a pdlang-mode `print` adds before taking the sample of a clock time, rule P's
/// [`super::PD_PRINT_EPS`] (1/128 sample): `us >> 7` clock units.
pub fn sclock_print_eps(us: i64) -> i64 {
    us >> 7
}

/// The sample a `print` / host output reports for clock time `s`, `(u32)((s + eps) / us)` (rule P).
pub fn sclock_sample(s: i64, us: i64) -> u32 {
    ((s + sclock_print_eps(us)) / us) as u32
}

/// `timer`'s reading of a clock difference `d`, `(float)d / (float)(14112 << k)` in f32 (Pd: `(float)(d /
/// 14112)` in double; equal when `d` holds at most 24 significant bits, e.g. any whole or dyadic ms).
pub fn sclock_timer_ms(d: i64, c: SClock) -> f32 {
    d as f32 / sclock_ms_unit(c) as f32
}

/// [`sclock_timer_ms`] of a timer with a creation time unit `unit` (ms): Pd's `(pd_systime - x_settime) /
/// (TIMEUNITPERMSEC * unit)` in double, as an f32 (`m_sched.c:162-171`), the clock difference `d` over `(14112 << k)
/// * unit`. With `unit == 1.0` it is [`sclock_timer_ms`].
pub fn sclock_timer_ms_u(d: i64, unit: f32, c: SClock) -> f32 {
    if unit == 1.0 {
        return sclock_timer_ms(d, c);
    }
    (d as f64 / (sclock_ms_unit(c) as f64 * unit as f64)) as f32
}

/// The clock time of the start of sample `now` (the samples processed so far, between process
/// calls) from the tick end `a`: `a - (-now & 63) * us`. At a tick start not yet opened `a` is `now`'s own time;
/// inside a tick `a` is that tick's end. (`now` wraps at 2^32, a multiple of 64, so `now & 63` stays right.)
pub(crate) fn sclock_now(a: i64, now: u32, us: i64) -> i64 {
    a - ((now.wrapping_neg() & 63) as i64) * us
}

/// The clock time of the end of sample `now` during the tick whose end is `a` (the tick has
/// been opened): `a - (63 - (now & 63)) * us`. A host message is due at `now` when `s + eps` is below it.
pub(crate) fn sclock_sample_end(a: i64, now: u32, us: i64) -> i64 {
    a - ((63 - (now & 63)) as i64) * us
}

/// hvcc's `cBinop_perform_op` for every op the run-time dispatch evaluates (quotes queueops [B1],
/// HvControlBinop.c:24-61): f32, `/` is `k != 0 ? f / k : 0`, max / min are `fmaxf` / `fminf` (LLVM `maxnum` /
/// `minnum`), comparisons give 1.0f / 0.0f. Every other op, as the run-time IR computes it.
/// hvcc's `(int) f` is C's float -> int conversion, undefined outside the int range; the IR uses LLVM's defined
/// `fptosi.sat` there (= Rust's saturating `as i32`: NaN -> 0), the emcc oracle's non-trapping wasm conversion; a
/// `% 0`-shaped C division by zero (`mod k` with 0 < |k| < 1, or `INT_MIN / -1`) is a C trap in hvcc and is
/// given a defined value here (0, or the wrapping result) -- never reached by a row with a valid oracle.
/// The cells of one queue-driven `line~`: hvcc's four (n x m t), or in
/// pd mode Pd's seven (ticksleft, value, inc, target, biginc, f, retarget; [`crate::control::PdLine`]).
/// Queue statements read only the first four (`LineStop` reads value); the last three are written only by
/// `LineSet` / `LineStop` and the signal kernel.
pub(crate) const fn line_words(pd: bool) -> u32 {
    if pd {
        7
    } else {
        4
    }
}

pub(crate) fn rt_binop(op: BinOp, f: f32, k: f32) -> f32 {
    let b = |c: bool| if c { 1.0 } else { 0.0 };
    let i = |x: f32| x as i32;
    match op {
        BinOp::Add => f + k,
        BinOp::Sub => f - k,
        BinOp::Mul => f * k,
        BinOp::Div => {
            if k != 0.0 {
                f / k
            } else {
                0.0
            }
        }
        BinOp::Max => f.max(k),
        BinOp::Min => f.min(k),
        BinOp::Lt => b(f < k),
        BinOp::Lte => b(f <= k),
        BinOp::Gt => b(f > k),
        BinOp::Gte => b(f >= k),
        BinOp::Eq => b(f == k),
        BinOp::Neq => b(f != k),
        // HvControlBinop.c:57, hv_pow_f = powf (the run-time IR calls libm `powf`).
        BinOp::Pow => {
            if f > 0.0 {
                f.powf(k)
            } else {
                0.0
            }
        }
        BinOp::IntDiv => match i(k) {
            0 => 0.0,
            ik => i(f).wrapping_div(ik) as f32,
        },
        BinOp::ModBi => match i(k) {
            0 => 0.0,
            ik => i(f).wrapping_rem(ik) as f32,
        },
        BinOp::ModUni => {
            let m = if k == 0.0 {
                0.0
            } else {
                match i(k) {
                    0 => 0.0,
                    ik => i(f).wrapping_rem(ik) as f32,
                }
            };
            if m < 0.0 {
                m + k.abs()
            } else {
                m
            }
        }
        BinOp::Shl => i(f).wrapping_shl(i(k) as u32) as f32,
        BinOp::Shr => i(f).wrapping_shr(i(k) as u32) as f32,
        BinOp::BitAnd => (i(f) & i(k)) as f32,
        BinOp::BitOr => (i(f) | i(k)) as f32,
        BinOp::LogAnd => b(!(f == 0.0 || k == 0.0)),
        BinOp::LogOr => b(!(f == 0.0 && k == 0.0)),
        BinOp::Atan2 => {
            if f == 0.0 && k == 0.0 {
                0.0
            } else {
                f.atan2(k)
            }
        }
        // Pd's x_arithmetic.c (libpd / pdlang mode, `pd_binop`), as the run-time IR computes
        // it; `(int) x` is x86's `cvttss2si` (`x86_cvtt`: INT_MIN for NaN / out of range), as libpd.a's.
        BinOp::PdIntDiv => pd_intdiv_i(x86_cvtt(f), x86_cvtt(k)) as f32,
        BinOp::PdModUni => pd_mod_i(x86_cvtt(f), x86_cvtt(k)) as f32,
        BinOp::PdPow => {
            if pd_pow_takes(f, k, x86_cvtt(k)) {
                f.powf(k)
            } else {
                0.0
            }
        }
        BinOp::PdAtan2 => {
            if (f == 0.0 || f.is_nan()) && (k == 0.0 || k.is_nan()) {
                k
            } else {
                f.atan2(k)
            }
        }
        BinOp::PdMax => {
            if f > k {
                f
            } else {
                k
            }
        }
        BinOp::PdMin => {
            if f < k {
                f
            } else {
                k
            }
        }
        BinOp::PdLogAnd => b(x86_cvtt(f) != 0 && x86_cvtt(k) != 0),
        BinOp::PdLogOr => b(x86_cvtt(f) != 0 || x86_cvtt(k) != 0),
        BinOp::PdLog => pd_log2(f, k),
    }
}

/// `cUnop_onMessage` (quotes queueops [U1], HvControlUnop.c:19-51) on a run-time f32, as the
/// run-time IR computes it (libm `sinf cosf tanf atanf expf logf`); `Exp` here is the inner `__exp` (the
/// `[min 87.3365]` of libs/pd/exp.pd [L6] is a `QE::Bin(Min, ..)` before it), `Wrap` is libs/pd/wrap.pd's
/// `x - floorf(x)` [L5].
pub(crate) fn rt_unop(op: UnOp, f: f32) -> f32 {
    match op {
        UnOp::Abs => f.abs(),
        UnOp::Sin => f.sin(),
        UnOp::Cos => f.cos(),
        UnOp::Tan => f.tan(),
        UnOp::Atan => f.atan(),
        UnOp::Exp => f.exp(),
        UnOp::Log => {
            if f > 0.0 {
                f.ln()
            } else {
                0.0
            }
        }
        UnOp::Log2 => {
            if f > 0.0 {
                unop_k_log2() * f.ln()
            } else {
                0.0
            }
        }
        UnOp::Log10 => {
            if f > 0.0 {
                unop_k_log10() * f.ln()
            } else {
                0.0
            }
        }
        UnOp::Sqrt => {
            if f > 0.0 {
                f.sqrt()
            } else {
                0.0
            }
        }
        UnOp::Wrap => f - f.floor(),
        UnOp::Floor => f.floor(),
        UnOp::Ceil => f.ceil(),
        // Pd's x_acoustics (libm `exp` / `log` in double).
        UnOp::PdMtof
        | UnOp::PdFtom
        | UnOp::PdDbtopow
        | UnOp::PdDbtorms
        | UnOp::PdPowtodb
        | UnOp::PdRmstodb => pd_acoustic(op, f),
        // Pd's `[exp]` (libpd / pdlang mode).
        UnOp::PdExp => pd_logexp(op, f),
    }
}

/// Every control binop is evaluated on the run-time queue. Kept as a function for its one call site.
pub(super) fn rt_binop_ok(_op: BinOp) -> bool {
    true
}

/// `(hv_uint32_t) hv_max_f(0.0f, v)` (HvControlDelay.c:77), saturating where C
/// is undefined (the compile-time refusal excludes constants there).
pub fn samples_of(v: f32) -> u32 {
    let m = v.max(0.0);
    m as u32
}

impl QueuePlan {
    /// Does some dispatch call the host output hook (`pdlang_host_send`)?
    pub fn has_host_send(&self) -> bool {
        fn any(b: &[QStmt]) -> bool {
            b.iter().any(|s| match s {
                QStmt::HostSend { .. } => true,
                QStmt::If(_, a, c) => any(a) || any(c),
                QStmt::Loop { body, .. } | QStmt::Reentrant { body, .. } => any(body),
                QStmt::ExtCall { arms, .. } => arms.iter().any(|a| any(&a.body)),
                _ => false,
            })
        }
        self.targets.iter().any(|t| any(&t.body))
    }

    /// Does some dispatch call the host's print hook? An external's `post` goes through it too.
    pub fn has_print(&self) -> bool {
        fn any(b: &[QStmt]) -> bool {
            b.iter().any(|s| match s {
                QStmt::Print { .. } | QStmt::ExtCall { .. } => true,
                QStmt::If(_, a, c) => any(a) || any(c),
                QStmt::Loop { body, .. } | QStmt::Reentrant { body, .. } => any(body),
                _ => false,
            })
        }
        self.targets.iter().any(|t| any(&t.body))
    }

    /// [`QueuePlan::run`] with the C externals of [`QueuePlan::exts`] answered by `host`.
    pub fn run_ext<'a>(
        &'a self,
        sr: f64,
        samples: u64,
        host: &'a mut dyn ExtHost,
    ) -> Vec<(u32, String, Vec<TVal>)> {
        let mut m = QMachine::new(self, sr);
        m.ext = Some(host);
        for n in 0..samples {
            m.before_sample(n as u32);
        }
        m.prints
    }

    /// [`QueuePlan::run_ext`] over `ticks` ticks of a patch whose units include the C externals `units`: each tick is
    /// the tick start's deliveries (the queue runs before the tick's DSP, `sched_tick`), then the unit call of each of
    /// `units` in order (`host.perform`), whose clock calls take effect at the tick end `A`, so a clock a `perform`
    /// sets with delay 0 fires at the next tick start. A pd-mode plan only.
    pub fn run_ext_ticks<'a>(
        &'a self,
        sr: f64,
        ticks: u64,
        units: &[u32],
        host: &'a mut dyn ExtHost,
    ) -> Vec<(u32, String, Vec<TVal>)> {
        assert!(self.pd, "run_ext_ticks runs a pd-mode plan");
        let mut m = QMachine::new(self, sr);
        m.ext = Some(host);
        for t in 0..ticks {
            for i in 0..64 {
                m.before_sample((t * 64 + i) as u32);
            }
            for u in units {
                m.ext.as_mut().expect("the host").perform(*u);
                m.ext_clock_ops(*u, m.pa);
            }
        }
        m.prints
    }

    /// Reference execution (mirrors the IR op for op): the print calls a host
    /// would receive when processing `samples` samples at `sr`.
    pub fn run(&self, sr: f64, samples: u64) -> Vec<(u32, String, Vec<TVal>)> {
        let mut m = QMachine::new(self, sr);
        let mut n: u64 = 0;
        while n < samples {
            m.before_sample(n as u32);
            n += 1;
        }
        m.prints
    }

    /// [`QueuePlan::run`] with the signal side of each pd-mode `vsnapshot~` ([`QSnap::vsnap`]): after sample `n`'s
    /// deliveries every one of them takes `sig(n)` as its input sample, as the IR's `pdlang_qsnap<k>` call does. The
    /// prints the dispatches made.
    pub fn run_vsnap(
        &self,
        sr: f64,
        samples: u64,
        sig: &dyn Fn(u64) -> f32,
    ) -> Vec<(u32, String, Vec<TVal>)> {
        assert!(self.pd, "vsnapshot~ is a pd-mode object");
        let mut m = QMachine::new(self, sr);
        for n in 0..samples {
            m.before_sample(n as u32);
            for s in self.snaps.iter().filter(|s| s.vsnap) {
                m.vsnap_sample(s.cell.index(), sig(n), n as u32);
            }
        }
        m.prints
    }

    /// [`QueuePlan::run`] with the signal side of each pd-mode `print~` ([`QSnap::print`]): after sample `n`'s deliveries
    /// every one of them takes `sig(n)` as its input sample, as the IR's `pdlang_qsnap<k>` call does. The prints the
    /// dispatches made, and the posts of the `print~`s: one entry per post, `(tick end, label, the block's 64 values)`
    /// in the order the kernels run.
    pub fn run_print(
        &self,
        sr: f64,
        samples: u64,
        sig: &dyn Fn(u64) -> f32,
    ) -> (PrintLines, PrintPosts) {
        assert!(self.pd, "print~ is a pd-mode object");
        let mut m = QMachine::new(self, sr);
        let mut posts = Vec::new();
        for n in 0..samples {
            m.before_sample(n as u32);
            for s in self.snaps.iter().filter(|s| s.print.is_some()) {
                if let Some(p) = m.print_sample(s.cell.index(), sig(n), n as u32) {
                    posts.push((n as u32 + 1, s.print.clone().unwrap_or_default(), p));
                }
            }
        }
        (m.prints, posts)
    }

    /// [`QueuePlan::run_vsnap`] driven by a host event list ([`QueuePlan::run_host`]).
    pub fn run_vsnap_host(
        &self,
        sr: f64,
        events: &[HostEvent],
        sig: &dyn Fn(u64) -> f32,
    ) -> Vec<(u32, String, Vec<TVal>)> {
        assert!(self.pd, "vsnapshot~ is a pd-mode object");
        let mut m = QMachine::new(self, sr);
        let mut now: u32 = 0;
        for e in events {
            match e {
                Ok((h, ms, f)) => {
                    m.host_send(now, *h, *ms, f);
                }
                Err(n) => {
                    for _ in 0..*n {
                        m.before_sample(now);
                        for s in self.snaps.iter().filter(|s| s.vsnap) {
                            m.vsnap_sample(s.cell.index(), sig(now as u64), now);
                        }
                        now += 1;
                    }
                }
            }
        }
        m.prints
    }

    /// [`QueuePlan::run`] on the FLAT bodies (the cross-check of the shared form).
    #[cfg(test)]
    pub(crate) fn run_flat(&self, sr: f64, samples: u64) -> Vec<(u32, String, Vec<TVal>)> {
        let mut m = QMachine::new(self, sr);
        m.flat = true;
        for n in 0..samples {
            m.before_sample(n as u32);
        }
        m.prints
    }

    /// The number of shared bodies the IR emits as functions.
    pub fn n_procs(&self) -> usize {
        self.procs.len()
    }

    /// (flat statements, shared statements) of the dispatch program -- every target's
    /// flat body; every target's emitted body (`sbody`, else `body`) plus every proc (an If = 1 + arms, a Call = 1).
    pub fn program_sizes(&self) -> (usize, usize) {
        let flat = self.targets.iter().map(|t| qsize(&t.body)).sum();
        let shared = self
            .targets
            .iter()
            .map(|t| qsize(t.sbody.as_ref().unwrap_or(&t.body)))
            .sum::<usize>()
            + self.procs.iter().map(|p| qsize(&p.body)).sum::<usize>();
        (flat, shared)
    }

    /// The reference run of a host event list (`Ok((hash, delay_ms, floats))` = a host message to the
    /// receiver of that hash between blocks, `Err(n)` = a `pdlang_process` of n samples).
    #[allow(clippy::type_complexity)]
    pub fn run_host(
        &self,
        sr: f64,
        events: &[HostEvent],
    ) -> (Vec<(u32, String, Vec<TVal>)>, Vec<i32>) {
        let mut m = QMachine::new(self, sr);
        let mut now: u32 = 0;
        let mut rcs = Vec::new();
        for e in events {
            match e {
                Ok((h, ms, f)) => rcs.push(m.host_send(now, *h, *ms, f)),
                Err(n) => {
                    for _ in 0..*n {
                        m.before_sample(now);
                        now += 1;
                    }
                }
            }
        }
        (m.prints, rcs)
    }

    /// The same with the host processing `parts` block sizes in turn (the ctx
    /// ABI's partition independence: delivery is per sample).
    #[cfg(test)]
    pub(crate) fn run_partitioned(&self, sr: f64, parts: &[u32]) -> Vec<(u32, String, Vec<TVal>)> {
        let mut m = QMachine::new(self, sr);
        let mut now: u32 = 0;
        for p in parts {
            for _ in 0..*p {
                m.before_sample(now);
                now = now.wrapping_add(1);
            }
        }
        m.prints
    }

    /// The largest number of queue nodes in use at any time during `samples`
    /// samples (a unit-test probe of the capacity bound).
    /// The value of state cell `cell` after each of the first `samples` samples' deliveries (the value the
    /// signal loop reads at that sample), and the prints. Both modes ([`QueuePlan::pd`] picks the machine).
    #[allow(clippy::type_complexity)]
    pub fn run_cell(
        &self,
        sr: f64,
        samples: u64,
        cell: CellId,
    ) -> (Vec<f32>, Vec<(u32, String, Vec<TVal>)>) {
        let mut m = QMachine::new(self, sr);
        m.trace = Some((cell.index(), Vec::new()));
        for n in 0..samples {
            m.before_sample(n as u32);
        }
        (m.trace.take().map(|t| t.1).unwrap_or_default(), m.prints)
    }

    /// [`QueuePlan::run_cell`] driven by a host event list ([`QueuePlan::run_host`]): the
    /// value of `cell` after each sample's deliveries, and the send results.
    pub fn run_host_cell(
        &self,
        sr: f64,
        events: &[HostEvent],
        cell: CellId,
    ) -> (Vec<f32>, Vec<i32>) {
        let mut m = QMachine::new(self, sr);
        m.trace = Some((cell.index(), Vec::new()));
        let mut now: u32 = 0;
        let mut rcs = Vec::new();
        for e in events {
            match e {
                Ok((h, ms, f)) => rcs.push(m.host_send(now, *h, *ms, f)),
                Err(n) => {
                    for _ in 0..*n {
                        m.before_sample(now);
                        now += 1;
                    }
                }
            }
        }
        (m.trace.take().map(|t| t.1).unwrap_or_default(), rcs)
    }

    #[cfg(test)]
    pub(crate) fn max_in_use(&self, sr: f64, samples: u64) -> u32 {
        let mut m = QMachine::new(self, sr);
        for n in 0..samples {
            m.before_sample(n as u32);
        }
        m.max_used
    }
}

/// The reference machine's bound on the [`QStmt::Loop`] iterations of one dispatch (one queue node's message run to
/// completion, with every delay it flushes). A plan may hold a loop nothing stops (hvcc mode builds a `[f]` x
/// `[+ 1]` fed back into the `[f]`, or a host bang into an `until` nothing stops, as hvcc does; its C never leaves
/// them either): past this many iterations the machine panics with [`REF_RUN_UNBOUNDED`] instead of running forever.
/// Far above any finite loop a test runs.
pub(super) const REF_LOOP_STEPS: u64 = 1 << 22;

/// The reference machine's bound on the nesting of [`QStmt::CallSelf`] re-entries in one dispatch: past it the machine
/// panics with [`REF_RUN_UNBOUNDED`] before the nested walks overflow the thread's stack.
pub(super) const REF_CALL_DEPTH: u32 = 1 << 12;

/// The panic message of a reference run past [`REF_LOOP_STEPS`] or [`REF_CALL_DEPTH`] (followed by the target).
pub(super) const REF_RUN_UNBOUNDED: &str = "the queue's reference machine stopped an unbounded run: the patch loops \
     without end in one message dispatch (a synchronous loop nothing stops, which the compiled code never leaves \
     either)";

/// The reference machine: the ctx state of docs/STATE-ABI.md 4r as Rust values.
pub(super) struct QMachine<'a> {
    p: &'a QueuePlan,
    sr: f64,
    qmin: u32,
    seq: u32,
    ts: Vec<u32>,
    sq: Vec<u32>,
    tgt: Vec<i32>,
    pay: Vec<Vec<f32>>,
    dsamp: Vec<u32>,
    /// Each delay's pool ([`QDelay::slots`]).
    slots: Vec<Vec<i32>>,
    pub(super) cells: Vec<f32>,
    prints: Vec<(u32, String, Vec<TVal>)>,
    max_used: u32,
    /// Queue nodes holding a pending host message.
    hcnt: u32,
    /// Run the FLAT bodies even where a shared one exists (a unit-test cross-check only).
    flat: bool,
    /// Per node its Pd time `s`.
    ps: Vec<f64>,
    /// Per delay its ms (f32, clamped at 0 when set), as the IR's delay word holds it in pd mode.
    pms: Vec<f32>,
    /// The least pending `s` (+inf = none), Pd's tick end `A` and `TPT` ([`super::pd_tpt`]).
    pmin: f64,
    pa: f64,
    ptpt: f64,
    /// The Pd time of the node being dispatched (a `Sched`'s parent time; a flush keeps it).
    pcur: f64,
    /// An optional per-sample trace of one cell (after the sample's deliveries), for the unit tests.
    trace: Option<(usize, Vec<f32>)>,
    /// The sample clock's rule. With it every pd time above (`ps`, `pmin`, `pa`,
    /// `ptpt`, `pcur`) is an integer count of clock units held exactly in the f64 (exact below 2^53 units, 2.7 hours;
    /// tests stay below). `pms` holds each delay's ms as in libpd mode.
    sc: Option<SClock>,
    /// The clock units per sample ([`sclock_us`]), Pd's tick ([`sclock_tick`]) and the tick end's 32 fraction
    /// bits below the unit (`pa` holds the units).
    us: i64,
    ptk: SClockTick,
    pfrac: u32,
    /// The pending [`QStmt::Recur`] signal. Set when the walk hits a `Recur` inside a
    /// [`QStmt::Loop`]: the new carried-local values. While it is `Some`, every walk unwinds (no statement after the
    /// `Recur` runs, through nested `If` arms) up to the enclosing `Loop`, which rebinds the carried locals and
    /// restarts its body. `None` on every plan without a loop (unchanged behaviour).
    recur: Option<Vec<f32>>,
    /// The enclosing [`QStmt::Reentrant`] statements of the walk, innermost last: each one's parameters and body,
    /// which a [`QStmt::CallSelf`] runs again.
    reent: Vec<(&'a [u32], &'a [QStmt])>,
    /// What answers a [`QStmt::ExtCall`] (set by [`QueuePlan::run_ext`]; a plan with an external run without one panics).
    ext: Option<&'a mut dyn ExtHost>,
    /// Per [`QueuePlan::ext_clocks`] entry the queue node holding the clock's pending firing.
    xnode: Vec<Option<usize>>,
    /// Per [`QueuePlan::exts`] instance whether its dropped message posted (the runtime's `posted_shape`).
    xposted: Vec<bool>,
    /// The current dispatch's target, its [`QStmt::Loop`] iterations so far and its [`QStmt::CallSelf`] nesting
    /// ([`REF_LOOP_STEPS`], [`REF_CALL_DEPTH`]).
    dtarget: usize,
    steps: u64,
    depth: u32,
}

/// A delay's ms as the IR holds it: `max(ms, 0)` (`llvm.maxnum`: NaN -> 0), as Pd's
/// `delay_ft` / `clock_delay` (`x_time.c`, `m_sched.c:113-119`) never schedule into the past.
pub fn pd_ms(ms: f32) -> f32 {
    if ms > 0.0 {
        ms
    } else {
        0.0
    }
}

impl<'a> QMachine<'a> {
    /// The 64-bit word in cells `c`, `c + 1` (low word first).
    fn pl_word(&self, c: usize) -> u64 {
        self.cells[c].to_bits() as u64 | ((self.cells[c + 1].to_bits() as u64) << 32)
    }

    fn pl_set_word(&mut self, c: usize, w: u64) {
        self.cells[c] = f32::from_bits(w as u32);
        self.cells[c + 1] = f32::from_bits((w >> 32) as u32);
    }

    /// A pd-mode control `line`'s value at `cur` ([`QE::PdLineVal`]).
    fn pl_value(&self, c: usize) -> f32 {
        let p = self.pl_word(c + PL_PREV as usize);
        let d = match self.sc {
            Some(_) => (self.pcur as i64 - p as i64) as f64,
            None => self.pcur - f64::from_bits(p),
        };
        pd_line_value(
            self.cells[c + PL_SET as usize],
            self.cells[c + PL_TARGET as usize],
            f64::from_bits(self.pl_word(c + PL_INV as usize)),
            d,
        )
    }

    /// `clock_gettimesince(targettime)`, `(cur - targettime)` in ms (pdlang mode: the i64 difference over
    /// the clock's ms, in double).
    fn pl_since(&self, c: usize) -> f64 {
        let w = self.pl_word(c + PL_TTIME as usize);
        match self.sc {
            Some(k) => (self.pcur as i64 - w as i64) as f64 / sclock_ms_unit(k) as f64,
            None => (self.pcur - f64::from_bits(w)) / super::PD_UNITS_PER_MS,
        }
    }
    pub(super) fn new(p: &'a QueuePlan, sr: f64) -> Self {
        let n = p.capacity as usize;
        let mut m = QMachine {
            p,
            sr,
            qmin: 0,
            seq: 1,
            ts: vec![0; n],
            sq: vec![0; n],
            tgt: vec![-1; n],
            pay: vec![vec![0.0; p.max_pay as usize]; n],
            dsamp: p.delays.iter().map(|d| ms2samples(d.init_ms, sr)).collect(),
            slots: p
                .delays
                .iter()
                .map(|d| vec![-1; d.slots as usize])
                .collect(),
            cells: p.cells.clone(),
            prints: Vec::new(),
            max_used: 1,
            hcnt: 0,
            flat: false,
            ps: vec![0.0; n],
            pms: p.delays.iter().map(|d| pd_ms(d.init_ms)).collect(),
            pmin: 0.0,
            pa: 0.0,
            ptpt: super::pd_tpt(sr),
            pcur: 0.0,
            trace: None,
            sc: (p.pd && p.sclock).then(sclock_rule),
            us: sclock_us(sr, sclock_rule()),
            ptk: sclock_tick(sr, sclock_rule()),
            pfrac: 0,
            recur: None,
            reent: Vec::new(),
            ext: None,
            xnode: vec![None; p.ext_clocks.len()],
            xposted: vec![false; p.exts.len()],
            dtarget: 0,
            steps: 0,
            depth: 0,
        };
        if m.sc.is_some() {
            // Pd's 64-sample tick. Pd's own
            // binary32 tick ([`sclock_tick`], advanced in `before_sample_pd`; `ptpt` unused).
            m.ptpt = m.ptk.int as f64;
        }
        m.tgt[0] = 0; // the ctor's bang @ ts 0 to __hv_init (Heavy_NAME.cpp:66-68)
        m
    }

    /// The pd-mode line~ whose seven cells start at `c`.
    fn pd_line(&self, c: usize) -> super::PdLine {
        let w = &self.cells[c..c + line_words(true) as usize];
        super::PdLine {
            ticksleft: w[0].to_bits() as i32,
            value: w[1],
            inc: w[2],
            target: w[3],
            biginc: w[4],
            f: w[5],
            retarget: w[6].to_bits() as i32,
        }
    }

    fn set_pd_line(&mut self, c: usize, l: super::PdLine) {
        let w = [
            f32::from_bits(l.ticksleft as u32),
            l.value,
            l.inc,
            l.target,
            l.biginc,
            l.f,
            f32::from_bits(l.retarget as u32),
        ];
        self.cells[c..c + w.len()].copy_from_slice(&w);
    }

    /// The signal side of a `print~` whose cells start at `c` for sample `now` (`pdlang_qsnap<k>`, queue_init.rs
    /// `build_snap_kernel`): the input sample goes to the stage; at the tick's last sample a count above 0 is
    /// decremented and the block is posted (returned). The count is the cell's value as Pd's `int` (a conversion that
    /// saturates, NaN is 0), so a float message arms `trunc(f)` posts and a negative one none.
    fn print_sample(&mut self, c: usize, x: f32, now: u32) -> Option<Vec<f32>> {
        self.cells[c + PRINT_STAGE as usize + (now & (PRINT_N - 1)) as usize] = x;
        if (now + 1) & (PRINT_N - 1) != 0 {
            return None;
        }
        let count = self.cells[c] as i32;
        if count <= 0 {
            return None;
        }
        self.cells[c] = (count - 1) as f32;
        let s = c + PRINT_STAGE as usize;
        Some(self.cells[s..s + PRINT_N as usize].to_vec())
    }

    /// The signal side of a `vsnapshot~` whose cells start at `c` for sample `now` (`pdlang_qsnap<k>`, queue_init.rs
    /// `build_snap_kernel`): the input sample goes to the stage, and at the tick's last sample the stage is published:
    /// copied to the held block, with the tick end `A` (`pa`, which `before_sample_pd` advanced at the tick start, Pd's
    /// `pd_systime` during `dsp_tick`) as `x_time`.
    fn vsnap_sample(&mut self, c: usize, x: f32, now: u32) {
        let i = (now & (VSNAP_N - 1)) as usize;
        self.cells[c + i] = x;
        if i as u32 == VSNAP_N - 1 {
            for j in 0..VSNAP_N as usize {
                self.cells[c + VSNAP_HELD as usize + j] = self.cells[c + j];
            }
            let w = match self.sc {
                Some(_) => self.pa as i64 as u64,
                None => self.pa.to_bits(),
            };
            self.pl_set_word(c + VSNAP_XT as usize, w);
        }
    }

    fn before_sample(&mut self, now: u32) {
        if self.p.pd {
            self.before_sample_pd(now);
        } else {
            self.before_sample_hvcc(now);
        }
        if let Some((c, v)) = &mut self.trace {
            v.push(self.cells[*c]);
        }
    }

    /// Pd's `sched_tick` (`m_sched.c:365-390`). Only at a
    /// tick start (`now & 63 == 0`): `A += TPT`, then pop the least `(s, insertion)` node while `s < A`, re-reading the
    /// minimum after each body (a node set inside the tick also runs). A dispatch's ts is the delivery sample `now`.
    ///
    /// `A += 64 << k` only at a tick start, as above, but the
    /// pop runs at every sample: a node of a host target (a host message) is due only once its own sample is reached,
    /// `s + eps < E` with `E` the end of the current sample ([`sclock_sample_end`], rule P's slack); every other node
    /// is due when `s < A` (Pd's tick rule). So a host message lands at its offset, a node the patch scheduled runs at
    /// the start of the tick that holds its time, and a node a host message's body schedules into the current tick
    /// runs at once (its tick start has passed). Order is always `(s, insertion)`: a patch node behind a host message
    /// still waiting in the same tick waits for it.
    fn before_sample_pd(&mut self, now: u32) {
        if self.sc.is_none() && now & 63 != 0 {
            return;
        }
        if now & 63 == 0 {
            if self.sc.is_some() {
                // `A += T` with the fraction's carry ([`SClockTick::advance`]).
                let (a, f) = self.ptk.advance(self.pa as i64, self.pfrac);
                self.pa = a as f64;
                self.pfrac = f;
            } else {
                self.pa += self.ptpt;
            }
        }
        if self.pmin >= self.pa {
            return;
        }
        let us = self.us;
        let send = self
            .sc
            .map(|_| sclock_sample_end(self.pa as i64, now, us) as f64);
        loop {
            let mut best: Option<usize> = None;
            for k in 0..self.tgt.len() {
                if self.tgt[k] < 0 {
                    continue;
                }
                best = match best {
                    None => Some(k),
                    Some(b)
                        if self.ps[k] < self.ps[b]
                            || (self.ps[k] == self.ps[b] && self.sq[k] < self.sq[b]) =>
                    {
                        Some(k)
                    }
                    x => x,
                };
            }
            let b = match best {
                None => {
                    self.pmin = f64::INFINITY;
                    return;
                }
                Some(b) => b,
            };
            if self.ps[b] >= self.pa {
                self.pmin = self.ps[b];
                return;
            }
            let t = self.tgt[b] as usize;
            if let (Some(_), Some(e)) = (self.sc, send) {
                if self.p.targets[t].host.is_some() && self.ps[b] + sclock_print_eps(us) as f64 >= e
                {
                    self.pmin = self.ps[b];
                    return;
                }
            }
            if let Some(d) = self.p.targets[t].delay {
                if let Some(s) = self.slots[d as usize].iter_mut().find(|s| **s == b as i32) {
                    *s = -1;
                }
            }
            self.pcur = self.ps[b];
            let pay = self.pay[b].clone();
            self.dispatch(t, now, &pay);
            self.tgt[b] = -1;
            if self.p.targets[t].host.is_some() {
                self.hcnt -= 1;
            }
        }
    }

    fn before_sample_hvcc(&mut self, now: u32) {
        if self.qmin > now {
            return;
        }
        loop {
            let mut best: Option<usize> = None;
            for k in 0..self.tgt.len() {
                if self.tgt[k] < 0 {
                    continue;
                }
                best = match best {
                    None => Some(k),
                    Some(b) if (self.ts[k], self.sq[k]) < (self.ts[b], self.sq[b]) => Some(k),
                    x => x,
                };
            }
            let b = match best {
                None => {
                    self.qmin = u32::MAX;
                    return;
                }
                Some(b) => b,
            };
            if self.ts[b] > now {
                self.qmin = self.ts[b];
                return;
            }
            let t = self.tgt[b] as usize;
            if let Some(d) = self.p.targets[t].delay {
                // cDelay_clearExecutingMessage
                if let Some(s) = self.slots[d as usize].iter_mut().find(|s| **s == b as i32) {
                    *s = -1;
                }
            }
            let ts = self.ts[b];
            let pay = self.pay[b].clone();
            self.dispatch(t, ts, &pay);
            self.tgt[b] = -1; // mq_pop after sendMessage
            if self.p.targets[t].host.is_some() {
                self.hcnt -= 1;
            }
        }
    }

    /// hvcc's `hv_sendMessageToReceiver(ctx, hash, delay_ms, f, n)` between process calls, `now` =
    /// the samples processed so far (hvcc's blockStartTimestamp). Returns hvcc's result, which `pdlang_send` gives for
    /// the receiver's entry (a hash no receiver has, 1 here, has no entry to send to).
    fn host_send(&mut self, now: u32, hash: u32, delay_ms: f64, f: &[f32]) -> i32 {
        let n = f.len() as u32;
        let t = match self.p.targets.iter().position(|t| t.host == Some(hash)) {
            Some(t) if self.p.targets[t].host_takes(n) => t,
            // a receiver this patch has, but a float count it does not take
            Some(_) => return 0,
            // hvcc: queued, then dropped at drain (`default: return;`, [Q3])
            None => return 1,
        };
        if self.hcnt >= self.p.host_nodes {
            return 0;
        }
        let k = self
            .tgt
            .iter()
            .position(|x| *x < 0)
            .expect("a free node (host_nodes reserved)");
        let ts = now.wrapping_add((delay_ms.max(0.0) * (self.sr / 1000.0)) as u32);
        if self.p.pd {
            // Pd's time between ticks is the last tick end `A` (`m_sched.c:389`); the delay as Pd's
            // `clock_delay` (f64, not truncated). Where Pd applies a host message is not measured (DESIGN-pd-ticks 5).
            let s = match self.sc {
                // `A + units(max((float)delay_ms, 0) * per)`. From the next
                // sample's start ([`sclock_now`]) instead of the tick end `A`, so the message lands at its offset.
                // `units(max((float)delay_ms, 0))`, the exact ms.
                Some(c) => {
                    (sclock_now(self.pa as i64, now, self.us)
                        + sclock_units(pd_ms(delay_ms as f32), c)) as f64
                }
                None => self.pa + super::PD_UNITS_PER_MS * delay_ms.max(0.0),
            };
            self.ps[k] = s;
            if s < self.pmin {
                self.pmin = s;
            }
        }
        self.ts[k] = ts;
        self.sq[k] = self.seq;
        self.seq = self.seq.wrapping_add(1);
        self.tgt[k] = t as i32;
        for (j, x) in f.iter().enumerate() {
            self.pay[k][j] = *x;
        }
        self.pay[k][self.p.targets[t].host_hdr_word() as usize] =
            f32::from_bits(QTarget::host_header(n));
        if ts < self.qmin {
            self.qmin = ts;
        }
        self.hcnt += 1;
        1
    }

    /// What instance `inst` did to its clocks since the host was last asked, applied at Pd time `base` (the dispatched
    /// node's time in a method, the tick end `A` in `perform`): a set clock takes its pending node off the list first
    /// (Pd's `clock_set` unsets), then queues a node `ms` later; an unset one only takes it off.
    fn ext_clock_ops(&mut self, inst: u32, base: f64) {
        let Some(host) = self.ext.take() else {
            return;
        };
        let ops = host.clock_ops(inst);
        self.ext = Some(host);
        for op in ops {
            let (clock, ms) = match op {
                QClockOp::Delay { clock, ms } => (clock, Some(ms)),
                QClockOp::Unset { clock } => (clock, None),
            };
            let Some(i) = self
                .p
                .ext_clocks
                .iter()
                .position(|k| k.inst == inst && k.clock == clock)
            else {
                continue;
            };
            if let Some(k) = self.xnode[i].take() {
                self.tgt[k] = -1;
            }
            let Some(ms) = ms else { continue };
            let k = self
                .tgt
                .iter()
                .position(|x| *x < 0)
                .expect("a free node (two per external clock are reserved)");
            let ms = pd_ms(ms as f32);
            let s = match self.sc {
                Some(c) => base + sclock_units(ms, c) as f64,
                None => super::pd_time(base, ms),
            };
            self.ps[k] = s;
            if s < self.pmin {
                self.pmin = s;
            }
            self.ts[k] = 0;
            self.sq[k] = self.seq;
            self.seq = self.seq.wrapping_add(1);
            self.tgt[k] = self.p.ext_clocks[i].target as i32;
            self.xnode[i] = Some(k);
            let used = self.tgt.iter().filter(|x| **x >= 0).count() as u32;
            self.max_used = self.max_used.max(used);
        }
    }

    /// One queue node's message, run to completion: [`Self::exec`] with the run bounds reset.
    fn dispatch(&mut self, t: usize, ts: u32, pay: &[f32]) {
        self.dtarget = t;
        self.steps = 0;
        self.depth = 0;
        self.exec(t, ts, pay);
    }

    /// Stop a run past [`REF_LOOP_STEPS`] or [`REF_CALL_DEPTH`] with [`REF_RUN_UNBOUNDED`].
    fn unbounded(&self, what: &str) -> ! {
        let t = &self.p.targets[self.dtarget];
        match t.host {
            Some(h) => panic!(
                "{REF_RUN_UNBOUNDED}: {what} (queue target {}, the host receiver of hash {h:#010x})",
                self.dtarget
            ),
            None => panic!("{REF_RUN_UNBOUNDED}: {what} (queue target {})", self.dtarget),
        }
    }

    fn exec(&mut self, t: usize, ts: u32, pay: &[f32]) {
        let tg = &self.p.targets[t];
        // The shared form when the plan has one (what the IR runs).
        let (body, nl) = match (&tg.sbody, self.flat) {
            (Some(b), false) => (b, tg.snlocals),
            _ => (&tg.body, tg.nlocals),
        };
        let mut loc = vec![0.0f32; nl as usize];
        self.walk(body, ts, pay, &mut loc);
    }

    fn val(loc: &[f32], v: &QV) -> f32 {
        match v {
            QV::K(x) => *x,
            QV::L(i) => loc[*i as usize],
        }
    }

    /// Run a body's statements in order: one `match` on the statement, each arm calling the function of its
    /// family (the pd modes' `line~` arms before hvcc's, by the same guard).
    pub(super) fn walk(&mut self, body: &'a [QStmt], ts: u32, pay: &[f32], loc: &mut Vec<f32>) {
        for s in body {
            // A pending `Recur` unwinds every enclosing body up to its `Loop` (no statement after the
            // recursive send runs). `None` on every plan without a loop, so the branch is free there.
            if self.recur.is_some() {
                return;
            }
            match s {
                QStmt::Let(i, e) => {
                    let v = self.let_value(e, ts, pay, loc);
                    loc[*i as usize] = v;
                }
                QStmt::Store(..)
                | QStmt::SetBits { .. }
                | QStmt::PdSeed { .. }
                | QStmt::HvPhase { .. } => self.walk_cells(s, loc),
                QStmt::PdLineRamp { .. } | QStmt::PdLineInv(_) | QStmt::PdLineStop(_) => {
                    self.walk_pd_line(s, loc)
                }
                QStmt::PdVline { .. } | QStmt::PdTimerSet(_) => self.walk_pd_clock(s, loc),
                QStmt::LineSet { .. } | QStmt::LineStop(_) if self.p.pd => {
                    self.walk_pd_line_tilde(s, ts, loc)
                }
                QStmt::LineSet { .. } | QStmt::LineStop(_) => self.walk_hv_line(s, loc),
                QStmt::SetInc { .. } => self.walk_cells(s, loc),
                QStmt::If(..) => self.walk_branch(s, ts, pay, loc),
                QStmt::Print { .. } | QStmt::HostSend { .. } => self.walk_trace(s, ts, loc),
                QStmt::Sched { .. } => self.walk_sched(s, ts, loc),
                QStmt::Clear(_)
                | QStmt::Flush(_)
                | QStmt::SetMs { .. }
                | QStmt::SetSamples { .. } => self.walk_delay(s, ts, loc),
                QStmt::Call { .. } => self.walk_branch(s, ts, pay, loc),
                QStmt::StoreAt { .. } | QStmt::Fill { .. } | QStmt::Normalize { .. } => {
                    self.walk_cells(s, loc)
                }
                QStmt::Loop { .. } | QStmt::Recur(_) => self.walk_loop(s, ts, pay, loc),
                QStmt::Reentrant { .. } | QStmt::CallSelf { .. } => {
                    self.walk_reentrant(s, ts, pay, loc)
                }
                QStmt::ExtCall { .. } => self.walk_ext(s, ts, pay, loc),
            }
        }
    }

    /// A `Let`'s value: the loads, arithmetic and random draws here, a table or cell reader in
    /// [`Self::let_cells`], Pd's clock readers in [`Self::let_clock`].
    fn let_value(&mut self, e: &QE, ts: u32, pay: &[f32], loc: &[f32]) -> f32 {
        match e {
            QE::Load(c) => self.cells[(*c).index()],
            QE::Bin(op, a, b) => rt_binop(*op, Self::val(loc, a), Self::val(loc, b)),
            QE::Sr => self.sr as f32,
            QE::Now => ts as f32,
            QE::Pay(j) => pay[*j as usize],
            QE::Floor(a) => Self::val(loc, a).floor(),
            QE::Ceil(a) => Self::val(loc, a).ceil(),
            QE::Un(op, a) => rt_unop(*op, Self::val(loc, a)),
            QE::Rand(c) => {
                let (s, f) = random_step(self.cells[(*c).index()].to_bits());
                self.cells[(*c).index()] = f32::from_bits(s);
                f
            }
            QE::PdRand(c) => {
                let (s, f) = pd_random_step(
                    self.cells[(*c).index()].to_bits(),
                    self.cells[(*c).index() + 1],
                );
                self.cells[(*c).index()] = f32::from_bits(s);
                f
            }
            QE::TabRead(t, a) => self.p.tables[*t as usize][Self::val(loc, a) as u32 as usize],
            QE::PdLineVal(c) => self.pl_value((*c).index()),
            QE::PdLineDone(c) => {
                if pd_line_done(self.pl_since((*c).index())) {
                    1.0
                } else {
                    0.0
                }
            }
            QE::PdLineGo(c) => pd_line_go(self.pl_since((*c).index())),
            QE::Expr(e, xs) => {
                let a: Vec<f32> = xs.iter().map(|x| Self::val(loc, x)).collect();
                crate::expr::cfold::eval_rt(e, &a)
            }
            QE::PdExpr(e, xs) => {
                let a: Vec<f32> = xs.iter().map(|x| Self::val(loc, x)).collect();
                crate::expr::pdfold::eval_rt(e, &a)
            }
            QE::PdIdx(..)
            | QE::CellAt(..)
            | QE::PdTab4(..)
            | QE::Cell4(..)
            | QE::CellRange(..)
            | QE::CellAtL(..)
            | QE::CellRangeL(..)
            | QE::Cell4L(..)
            | QE::CellQuant(..)
            | QE::PdArrRand(_) => self.let_cells(e, loc),
            QE::PdTimer(_) | QE::PdVSnap(_) => self.let_clock(e),
        }
    }

    /// A `Let`'s table or cell reader: Pd's table index, the cell and table points and ranges (a fixed length or a
    /// run-time one), `array quantile` and `array random`.
    fn let_cells(&mut self, e: &QE, loc: &[f32]) -> f32 {
        match e {
            QE::PdIdx(len, a) => pd_tab_index(*len, Self::val(loc, a)) as f32,
            QE::CellAt(base, len, a) => {
                let i = (Self::val(loc, a) as u32).min(len.saturating_sub(1));
                self.cells[((*base).get() + i) as usize]
            }
            // Pd's control `tabread4`.
            QE::PdTab4(t, a) => pd_tabread4(&self.p.tables[*t as usize], Self::val(loc, a)),
            QE::Cell4(base, len, a) => pd_tabread4(
                &self.cells[(*base).index()..((*base).get() + *len) as usize],
                Self::val(loc, a),
            ),
            // `array sum` / `max` / `min` over a run-time-written table.
            QE::CellRange(op, base, len, o, k) => cell_range_value(
                *op,
                &self.cells[(*base).index()..((*base).get() + *len) as usize],
                Self::val(loc, o),
                Self::val(loc, k),
            ),
            // The readers of a table whose length is a run-time value (the test writes the host's points
            // into the table's cells, inside its block).
            QE::CellAtL(base, n, a) => {
                let n = Self::val(loc, n) as u32;
                self.cells[((*base).get() + pd_tab_index(n, Self::val(loc, a))) as usize]
            }
            QE::CellRangeL(op, base, n, o, k) => {
                let n = Self::val(loc, n) as u32;
                cell_range_value(
                    *op,
                    &self.cells[(*base).index()..((*base).get() + n) as usize],
                    Self::val(loc, o),
                    Self::val(loc, k),
                )
            }
            QE::Cell4L(base, n, a) => {
                let n = Self::val(loc, n) as u32;
                pd_tabread4(
                    &self.cells[(*base).index()..((*base).get() + n) as usize],
                    Self::val(loc, a),
                )
            }
            // `array quantile` / `array random`'s walk and draw.
            QE::CellQuant(base, len, o, k, f) => {
                let d = &self.cells[(*base).index()..((*base).get() + *len) as usize];
                let (o, k) = cell_range_bounds(*len, Self::val(loc, o), Self::val(loc, k));
                pd_array_quantile(d, o, k, Self::val(loc, f))
            }
            QE::PdArrRand(c) => {
                let (s, f) = pd_array_random_step(self.cells[(*c).index()].to_bits());
                self.cells[(*c).index()] = f32::from_bits(s);
                f
            }
            _ => unreachable!("let_cells reads the table and cell readers"),
        }
    }

    /// A `Let`'s reader of Pd's clock: a `timer`'s elapsed time, a `vsnapshot~`'s held sample.
    fn let_clock(&self, e: &QE) -> f32 {
        match e {
            QE::PdTimer(c) => {
                let lo = self.cells[(*c).index()].to_bits() as u64;
                let hi = self.cells[(*c).index() + 1].to_bits() as u64;
                let unit = self.p.timer_unit(*c);
                match self.sc {
                    // `(float)(cur - start) / (per * 2^k)`, start the i64 in the cells.
                    // `(float)(cur - start) / (float)(14112 << k)` ([`sclock_timer_ms`]).
                    Some(c) => {
                        let d = self.pcur as i64 - (lo | (hi << 32)) as i64;
                        sclock_timer_ms_u(d, unit, c)
                    }
                    None => {
                        super::pd_timer_value_u(self.pcur, f64::from_bits(lo | (hi << 32)), unit)
                    }
                }
            }
            QE::PdVSnap(c) => {
                let c = (*c).index();
                let xt = self.pl_word(c + VSNAP_XT as usize);
                let i = match self.sc {
                    Some(_) => pd_vsnap_index_sc(self.pcur as i64 - xt as i64, self.us),
                    None => pd_vsnap_index(self.pcur - f64::from_bits(xt), self.sr),
                };
                self.cells[c + VSNAP_HELD as usize + i]
            }
            _ => unreachable!("let_clock reads a timer and a vsnapshot~"),
        }
    }

    /// A store into the cells: a value, bits, a seed or phase, the `osc~` increment, a run-time-written table's
    /// point, fill and normalize.
    fn walk_cells(&mut self, s: &QStmt, loc: &[f32]) {
        match s {
            QStmt::Store(c, v) => self.cells[(*c).index()] = Self::val(loc, v),
            QStmt::SetBits { cell, bits } => self.cells[(*cell).index()] = f32::from_bits(*bits),
            QStmt::PdSeed { cell, f } => {
                self.cells[(*cell).index()] =
                    f32::from_bits(super::pd_random_seed_of(Self::val(loc, f)))
            }
            QStmt::HvPhase { cell, f } => {
                self.cells[(*cell).index()] =
                    f32::from_bits(super::phasor_phase_bits(Self::val(loc, f)))
            }
            // The osc~ increment, kept as the cell's bits (the IR stores an i32 there).
            QStmt::SetInc { cell, f } => {
                let inc = (Self::val(loc, f) as f64 * (4294967296.0 / self.sr)) as i32;
                self.cells[(*cell).index()] = f32::from_bits(inc as u32);
            }
            // A run-time-written table's point.
            QStmt::StoreAt { base, len, idx, v } => {
                let i = (Self::val(loc, idx) as u32).min(len.saturating_sub(1));
                self.cells[((*base).get() + i) as usize] = Self::val(loc, v);
            }
            QStmt::Fill { base, len, v } => {
                let x = Self::val(loc, v);
                self.cells[(*base).index()..((*base).get() + *len) as usize].fill(x);
            }
            QStmt::Normalize { base, len, f } => {
                // `pd_garray_normalize` applies Pd's `f <= 0` -> 1 to the message-time factor.
                let f = Self::val(loc, f);
                super::pd_garray_normalize(
                    &mut self.cells[(*base).index()..((*base).get() + *len) as usize],
                    f,
                );
            }
            _ => unreachable!("walk_cells runs the cell stores"),
        }
    }

    /// The pd modes' control `line`: a ramp, its inverse time, a stop.
    fn walk_pd_line(&mut self, s: &QStmt, loc: &[f32]) {
        match s {
            QStmt::PdLineRamp { cell, f } => {
                let c = (*cell).index();
                let f = Self::val(loc, f);
                let past = match self.sc {
                    Some(_) => self.pcur as i64 > self.pl_word(c + PL_TTIME as usize) as i64,
                    None => self.pcur > f64::from_bits(self.pl_word(c + PL_TTIME as usize)),
                };
                let s = if past {
                    self.cells[c + PL_TARGET as usize]
                } else {
                    self.pl_value(c)
                };
                self.cells[c + PL_SET as usize] = s;
                let in1 = self.cells[c + PL_IN1 as usize];
                let (now, tt) = match self.sc {
                    Some(k) => {
                        let now = self.pcur as i64;
                        (now as u64, (now + sclock_units(in1, k)) as u64)
                    }
                    None => (
                        self.pcur.to_bits(),
                        (self.pcur + super::PD_UNITS_PER_MS * in1 as f64).to_bits(),
                    ),
                };
                self.pl_set_word(c + PL_PREV as usize, now);
                self.pl_set_word(c + PL_TTIME as usize, tt);
                self.cells[c + PL_TARGET as usize] = f;
            }
            QStmt::PdLineInv(c) => {
                let c = (*c).index();
                let w = self.pl_word(c + PL_TTIME as usize);
                let d = match self.sc {
                    Some(_) => (w as i64 - self.pcur as i64) as f64,
                    None => f64::from_bits(w) - self.pcur,
                };
                self.pl_set_word(c + PL_INV as usize, (1.0 / d).to_bits());
            }
            QStmt::PdLineStop(c) => {
                let c = (*c).index();
                let w = self.pl_word(c + PL_TTIME as usize);
                let over = match self.sc {
                    Some(_) => self.pcur as i64 >= w as i64,
                    None => self.pcur >= f64::from_bits(w),
                };
                let s = if over {
                    self.cells[c + PL_TARGET as usize]
                } else {
                    self.pl_value(c)
                };
                self.cells[c + PL_SET as usize] = s;
                self.cells[c + PL_TARGET as usize] = s;
            }
            _ => unreachable!("walk_pd_line runs the pd modes' control line"),
        }
    }

    /// The pd modes' `vline~` message and a `timer`'s start, both at the dispatched node's Pd time.
    fn walk_pd_clock(&mut self, s: &QStmt, loc: &[f32]) {
        match s {
            QStmt::PdVline { cell, cap, f } => {
                let c = (*cell).index();
                let cells = &mut self.cells[c..c + super::vline::vline_words(*cap) as usize];
                match f {
                    Some(f) => {
                        let now = match self.sc {
                            Some(k) => self.pcur as i64 as f64 / sclock_ms_unit(k) as f64,
                            None => self.pcur / super::PD_UNITS_PER_MS,
                        };
                        let f = Self::val(loc, f);
                        if super::vline::vline_float(cells, *cap, f, now)
                            && cells[super::vline::VL_OVF as usize].to_bits() == 0
                        {
                            cells[super::vline::VL_OVF as usize] = f32::from_bits(1);
                            let pts = match self.sc {
                                Some(_) => sclock_sample(self.pcur as i64, self.us),
                                None => super::pd_print_ts(self.pcur, self.sr),
                            };
                            let text = super::vline::VLINE_OVERFLOW_TEXT;
                            self.prints.push((
                                pts,
                                super::vline::VLINE_OVERFLOW_LABEL.to_string(),
                                text.iter().map(|s| TVal::S(s.to_string())).collect(),
                            ));
                        }
                    }
                    None => super::vline::vline_stop(cells),
                }
            }
            QStmt::PdTimerSet(c) => {
                // The i64 `cur` itself.
                let b = match self.sc {
                    Some(_) => self.pcur as i64 as u64,
                    None => self.pcur.to_bits(),
                };
                self.cells[(*c).index()] = f32::from_bits(b as u32);
                self.cells[(*c).index() + 1] = f32::from_bits((b >> 32) as u32);
            }
            _ => unreachable!("walk_pd_clock runs vline~ and a timer's start"),
        }
    }

    /// The pd modes' `line~` message and stop.
    fn walk_pd_line_tilde(&mut self, s: &QStmt, ts: u32, loc: &[f32]) {
        match s {
            // The pd-mode line~'s seven cells (ticksleft and retarget as i32 bits).
            QStmt::LineSet { cell, v, ms } => {
                let c = (*cell).index();
                let mut l = self.pd_line(c);
                let (v, ms) = (Self::val(loc, v), ms.as_ref().map(|m| Self::val(loc, m)));
                // A region's or a canvas below one tick's `line~` counts its ramp in runs of its canvas (a patch
                // with a region delivers only at a tick start; below one tick, a message delivered inside a run
                // retargets at the next run's start, as Pd's perform). pdlang mode, delivered mid-tick: the ramp
                // starts here.
                if let Some((_, b)) = self.p.line_blocks.iter().find(|(c0, _)| *c0 == (*cell)) {
                    l.msg_at(v, ms, self.sr, *b);
                } else if self.sc.is_some() && ts & 63 != 0 {
                    l.msg_mid(v, ms, self.sr, ts & 63);
                } else {
                    l.msg(v, ms, self.sr);
                }
                self.set_pd_line(c, l);
            }
            QStmt::LineStop(cell) => {
                let c = (*cell).index();
                let mut l = self.pd_line(c);
                if self.sc.is_some() && ts & 63 != 0 {
                    l.stop_mid();
                } else {
                    l.stop();
                }
                self.set_pd_line(c, l);
            }
            _ => unreachable!("walk_pd_line_tilde runs the pd modes' line~"),
        }
    }

    /// hvcc's `line~` message and stop (sLine_onMessage HV_SIMD_NONE ([L4]); n is kept as the cell's i32 bits).
    fn walk_hv_line(&mut self, s: &QStmt, loc: &[f32]) {
        match s {
            QStmt::LineSet { cell, v, ms } => {
                let c = (*cell).index();
                let v = Self::val(loc, v);
                match ms {
                    Some(ms) => {
                        let n_old = self.cells[c].to_bits() as i32;
                        let (x, m, t) = (self.cells[c + 1], self.cells[c + 2], self.cells[c + 3]);
                        let x = if n_old > 0 { x + m } else { t };
                        let n = ms2samples(Self::val(loc, ms), self.sr) as i32;
                        self.cells[c] = f32::from_bits(n as u32);
                        self.cells[c + 1] = x;
                        self.cells[c + 2] = (v - x) / (n as f32);
                        self.cells[c + 3] = v;
                    }
                    None => {
                        self.cells[c] = f32::from_bits(0);
                        self.cells[c + 1] = v;
                        self.cells[c + 2] = 0.0;
                        self.cells[c + 3] = v;
                    }
                }
            }
            QStmt::LineStop(cell) => {
                let c = (*cell).index();
                let n_old = self.cells[c].to_bits() as i32;
                let (x, m, t) = (self.cells[c + 1], self.cells[c + 2], self.cells[c + 3]);
                let x = if n_old > 0 { x + m } else { t };
                self.cells[c] = f32::from_bits(0);
                self.cells[c + 1] = x;
                self.cells[c + 2] = 0.0;
                self.cells[c + 3] = x;
            }
            _ => unreachable!("walk_hv_line runs hvcc's line~"),
        }
    }

    /// A nested body run here: an `If`'s branch, a `Call`'s shared body.
    fn walk_branch(&mut self, s: &'a QStmt, ts: u32, pay: &[f32], loc: &mut Vec<f32>) {
        match s {
            QStmt::If(c, a, b) => {
                let yes = match c {
                    QCond::BitsEq(v, h) => Self::val(loc, v).to_bits() == *h,
                    QCond::NonZero(v) => Self::val(loc, v) != 0.0,
                    QCond::TabIn(v, len) => {
                        let f = Self::val(loc, v);
                        f >= 0.0 && f < *len as f32
                    }
                };
                self.walk(if yes { a } else { b }, ts, pay, loc);
            }
            // A shared body, run to completion here with the dispatch's ts.
            QStmt::Call { proc, args } => {
                let pr = &self.p.procs[*proc as usize];
                let mut l2 = vec![0.0f32; pr.nlocals as usize];
                for (i, a) in args.iter().enumerate() {
                    l2[i] = Self::val(loc, a);
                }
                self.walk(&pr.body, ts, pay, &mut l2);
            }
            _ => unreachable!("walk_branch runs If and Call"),
        }
    }

    /// The trace: a `print`'s line and the host output call (their order matters).
    fn walk_trace(&mut self, s: &QStmt, ts: u32, loc: &[f32]) {
        match s {
            QStmt::Print { label, atoms } => {
                let v = atoms
                    .iter()
                    .enumerate()
                    .map(|(i, a)| match a {
                        QAtom::Bang => TVal::Bang,
                        QAtom::Sym(s) => TVal::S(s.clone()),
                        QAtom::F(x) => TVal::F(Self::val(loc, x)),
                        // pd mode: an id after the selector as `atom_string` writes it, as the build prints it.
                        QAtom::Id(x) => {
                            let s = &self.p.syms[Self::val(loc, x) as usize];
                            TVal::S(if self.p.pd && i > 0 {
                                super::print_sym_text(s)
                            } else {
                                s.clone()
                            })
                        }
                    })
                    .collect();
                // pd mode reports Pd's logical time, the dispatched node's `s`.
                let pts = if self.sc.is_some() {
                    // The sample of `cur` with rule P's slack. `(cur + eps) / us`.
                    sclock_sample(self.pcur as i64, self.us)
                } else if self.p.pd {
                    super::pd_print_ts(self.pcur, self.sr)
                } else {
                    ts
                };
                self.prints.push((pts, label.clone(), v));
            }
            // The host output call, in the same trace (its order vs print matters).
            QStmt::HostSend { hash, atoms } => {
                let v = atoms.iter().map(|x| TVal::F(Self::val(loc, x))).collect();
                // Both pd modes report the node's own logical time, as a print does (Pd keeps a message's time).
                let hts = if self.sc.is_some() {
                    sclock_sample(self.pcur as i64, self.us)
                } else if self.p.pd {
                    super::pd_print_ts(self.pcur, self.sr)
                } else {
                    ts
                };
                self.prints
                    .push((hts, format!("{}{:08x}", HOST_SEND_LABEL, hash), v));
            }
            _ => unreachable!("walk_trace runs Print and HostSend"),
        }
    }

    /// A delay's schedule: a free slot and queue entry take the child message at its time; a full capped pool
    /// drops it.
    fn walk_sched(&mut self, s: &QStmt, ts: u32, loc: &[f32]) {
        let QStmt::Sched {
            delay,
            target,
            pay: pv,
        } = s
        else {
            unreachable!("walk_sched runs Sched")
        };
        let d = *delay as usize;
        let si = self.slots[d].iter().position(|s| *s < 0);
        let k = self.tgt.iter().position(|x| *x < 0);
        let p = self.p;
        let (si, k) = match (si, k) {
            (Some(si), Some(k)) => (si, k),
            // A capped pool (`delay-pool-cap`) drops the schedule; the box's first drop posts.
            (None, _) if p.delays[d].capped.is_some() => {
                let (c, class) = p.delays[d].capped.as_ref().expect("capped");
                if self.cells[*c as usize].to_bits() == 0 {
                    let v = delay_pool_cap_post(class, p.delays[d].slots)
                        .into_iter()
                        .map(TVal::S)
                        .collect();
                    let pts = if self.sc.is_some() {
                        sclock_sample(self.pcur as i64, self.us)
                    } else if p.pd {
                        super::pd_print_ts(self.pcur, self.sr)
                    } else {
                        ts
                    };
                    self.prints.push((pts, "error".to_string(), v));
                    self.cells[*c as usize] = 1.0;
                }
                return;
            }
            // hvcc mode's capped pool drops the schedule silently.
            (None, _) if p.delays[d].silent_cap.is_some() => return,
            // Proven unreachable at compile time (QDelay::bound, capacity).
            _ => panic!("queue capacity / delay slots exceeded (compile-time bound broken)"),
        };
        let nts = ts.wrapping_add(self.dsamp[d]);
        if self.p.pd {
            // The child's Pd time from the dispatching node's own `s`.
            let unit = self.p.delays[d].unit;
            let s = match self.sc {
                Some(c) => self.pcur + sclock_units_u(self.pms[d], unit, c) as f64,
                None => super::pd_time_u(self.pcur, self.pms[d], unit),
            };
            self.ps[k] = s;
            if s < self.pmin {
                self.pmin = s;
            }
        }
        self.ts[k] = nts;
        self.sq[k] = self.seq;
        self.seq = self.seq.wrapping_add(1);
        self.tgt[k] = *target as i32;
        for (j, x) in pv.iter().enumerate() {
            self.pay[k][j] = Self::val(loc, x);
        }
        self.slots[d][si] = k as i32;
        if nts < self.qmin {
            self.qmin = nts;
        }
        let used = self.tgt.iter().filter(|x| **x >= 0).count() as u32;
        self.max_used = self.max_used.max(used);
    }

    /// A delay's other messages: clear its slots, flush them (each pending message run now), set its time in ms or
    /// samples.
    fn walk_delay(&mut self, s: &QStmt, ts: u32, loc: &[f32]) {
        match s {
            QStmt::Clear(d) => {
                for s in self.slots[*d as usize].iter_mut() {
                    if *s >= 0 {
                        self.tgt[*s as usize] = -1;
                    }
                    *s = -1;
                }
            }
            QStmt::Flush(d) => {
                let d = *d as usize;
                // Slot order, or (`QDelay::newest_first`) the used slots by their nodes' schedule numbers, newest
                // first: no flushed body reaches its own delay (`QUEUE_FLUSH_REFUSAL`), so the order is fixed here.
                let mut order: Vec<usize> = (0..self.slots[d].len()).collect();
                if self.p.delays[d].newest_first {
                    let age = |i: &usize| match self.slots[d][*i] {
                        k if k >= 0 => self.seq.wrapping_sub(self.sq[k as usize]),
                        _ => u32::MAX,
                    };
                    order.sort_by_key(age);
                }
                for i in order {
                    let k = self.slots[d][i];
                    if k >= 0 {
                        let k = k as usize;
                        self.slots[d][i] = -1; // clearExecutingMessage (first match = i)
                        let t = self.tgt[k] as usize;
                        let pay = self.pay[k].clone();
                        self.exec(t, ts, &pay); // msg_setTimestamp(n, now)
                        self.tgt[k] = -1; // hv_cancelMessage
                    }
                }
                for s in self.slots[d].iter_mut() {
                    *s = -1;
                }
            }
            QStmt::SetMs { delay, ms } => {
                // The ms in every pd mode.
                self.pms[*delay as usize] = pd_ms(Self::val(loc, ms));
                self.dsamp[*delay as usize] = ms2samples(Self::val(loc, ms), self.sr)
            }
            QStmt::SetSamples { delay, v } => {
                // Samples as ms, `(float)(max(0, v) * 1000 / sr)` (f64 product).
                // the sample clock alike (the delay word holds ms again).
                let x = Self::val(loc, v);
                self.pms[*delay as usize] = pd_ms((x.max(0.0) as f64 * 1000.0 / self.sr) as f32);
                self.dsamp[*delay as usize] = samples_of(x)
            }
            _ => unreachable!("walk_delay runs Clear, Flush, SetMs and SetSamples"),
        }
    }

    /// A bounded tail-recursive loop and its `Recur`.
    fn walk_loop(&mut self, s: &'a QStmt, ts: u32, pay: &[f32], loc: &mut Vec<f32>) {
        match s {
            // A bounded tail-recursive loop. Run the body; a `Recur` on a path
            // sets `self.recur` with the new carried values and unwinds back to here (no statement after it
            // runs). Rebind the carried locals and run the body again; a path with no `Recur` falls out (the
            // body ends with `self.recur` None) and the loop ends. The carried values flow as locals, never
            // cells, so the body's cell writes compose exactly as hvcc's C recursion down the chain.
            // An endless loop (its every path recurs) stops past [`REF_LOOP_STEPS`] iterations of the dispatch.
            QStmt::Loop { carried, body } => loop {
                self.steps += 1;
                if self.steps > REF_LOOP_STEPS {
                    self.unbounded("a loop ran past REF_LOOP_STEPS iterations");
                }
                self.walk(body, ts, pay, loc);
                match self.recur.take() {
                    Some(vals) => {
                        for (slot, v) in carried.iter().zip(vals) {
                            loc[*slot as usize] = v;
                        }
                    }
                    None => break,
                }
            },
            // Jump to the enclosing `Loop`'s header. Evaluate the new carried values against the
            // current locals FIRST (a `Recur(count - 1)` reads the current count), then raise the signal; the
            // guard of [`Self::walk`]'s `for` loop stops this body, and every enclosing walk unwinds to the `Loop`.
            QStmt::Recur(vals) => {
                let v: Vec<f32> = vals.iter().map(|x| Self::val(loc, x)).collect();
                self.recur = Some(v);
            }
            _ => unreachable!("walk_loop runs Loop and Recur"),
        }
    }

    /// A re-entrant procedure and a nested run of it.
    fn walk_reentrant(&mut self, s: &'a QStmt, ts: u32, pay: &[f32], loc: &mut Vec<f32>) {
        match s {
            // A re-entrant procedure: its body runs here with the parameters as they are; a `CallSelf` inside it
            // runs it again, nested.
            QStmt::Reentrant { params, body } => {
                self.reent.push((params, body));
                self.walk(body, ts, pay, loc);
                self.reent.pop();
            }
            // A nested run of an enclosing procedure: its parameters bound to the arguments, every local restored
            // after it (a native call's frame), and the procedures enclosing it the only ones it sees.
            QStmt::CallSelf { proc, args } => {
                let at = self
                    .reent
                    .len()
                    .checked_sub(1 + *proc as usize)
                    .expect("a CallSelf inside its Reentrant (internal)");
                let (params, pbody) = self.reent[at];
                let a: Vec<f32> = args.iter().map(|x| Self::val(loc, x)).collect();
                let saved_loc = loc.clone();
                let saved_reent = self.reent.split_off(at + 1);
                for (p, v) in params.iter().zip(a) {
                    loc[*p as usize] = v;
                }
                self.depth += 1;
                if self.depth > REF_CALL_DEPTH {
                    self.unbounded("re-entries nested past REF_CALL_DEPTH");
                }
                self.walk(pbody, ts, pay, loc);
                self.depth -= 1;
                self.reent.extend(saved_reent);
                *loc = saved_loc;
            }
            _ => unreachable!("walk_reentrant runs Reentrant and CallSelf"),
        }
    }

    /// A C external's method: the host answers with what the external sends out, in order; each message
    /// runs its outlet's arm to completion before the next, as Pd's `outlet_float` does.
    fn walk_ext(&mut self, s: &'a QStmt, ts: u32, pay: &[f32], loc: &mut Vec<f32>) {
        let QStmt::ExtCall {
            inst,
            method,
            args,
            syms,
            arms,
        } = s
        else {
            unreachable!("walk_ext runs ExtCall")
        };
        let a: Vec<f32> = args.iter().map(|x| Self::val(loc, x)).collect();
        if *method >= EXT_CLOCK_METHOD {
            // the clock's node is running: it is no longer pending (Pd's `clock_unset` before the callback)
            let c = *method - EXT_CLOCK_METHOD;
            if let Some(i) = self
                .p
                .ext_clocks
                .iter()
                .position(|k| k.inst == *inst && k.clock == c)
            {
                self.xnode[i] = None;
            }
        }
        let host = self
            .ext
            .take()
            .expect("an ExtHost for a plan with externals");
        // a call with an arm of a selector runs on the atom hook, which reports each message's selector
        let sent: Vec<ExtMsg> = if arms.iter().any(|m| m.sel.is_some()) {
            host.call_msg(*inst, *method, &a, syms)
        } else {
            host.call_atoms(*inst, *method, &a, syms)
                .into_iter()
                .map(|(o, f)| (o, None, f, Vec::new()))
                .collect()
        };
        self.ext = Some(host);
        // what the call did to the instance's clocks, at the dispatched node's time
        self.ext_clock_ops(*inst, self.pcur);
        for (outlet, sel, fl, names) in sent {
            let outlet = OutletIdx::new(outlet as usize);
            // a given selector's id (the module's search of its sorted index): a name the table lacks takes no arm
            let id = |m: &QExtArm| match m.sel {
                Some(QExtSel::Given) => sel
                    .as_deref()
                    .and_then(|s| self.p.syms.iter().position(|t| t == s)),
                _ => Some(0),
            };
            if let Some((arm, k)) = arms
                .iter()
                .filter(|m| m.takes(outlet, sel.as_deref(), fl.len(), &names))
                .find_map(|m| id(m).map(|k| (m, k)))
            {
                if arm.sel == Some(QExtSel::Given) {
                    loc[arm.param as usize] = k as f32;
                }
                for (i, v) in fl.iter().enumerate() {
                    if arm.syms.get(i).is_none_or(Option::is_none) {
                        loc[arm.param as usize + i] = *v;
                    }
                }
                self.walk(&arm.body, ts, pay, loc);
            } else if arms.iter().any(|m| m.outlet == outlet) && !self.xposted[*inst as usize] {
                // the hook's drop of a count no arm of the outlet takes: the runtime's post, once per instance
                self.xposted[*inst as usize] = true;
                let line = format!(
                    "pdlang: {} outlet {} emitted a message of an undeclared shape, dropped",
                    self.p.exts[*inst as usize].class, outlet
                );
                let pts = if self.sc.is_some() {
                    sclock_sample(self.pcur as i64, self.us)
                } else if self.p.pd {
                    super::pd_print_ts(self.pcur, self.sr)
                } else {
                    ts
                };
                self.prints
                    .push((pts, EXT_POST_LABEL.to_string(), vec![TVal::S(line)]));
            }
        }
    }
}

/// Pd's control-table index, `tabread_float` / `tabwrite_float` (pure-data f009fd8d
/// `src/d_array.c:817-819`, `:937-941`): `int n = f` as libpd's x86-64 build converts it (`cvttss2si`, INT_MIN for NaN
/// and outside the int range), then clamped to `0 .. len - 1` (`len >= 1`; 0 for `len == 0`).
pub(crate) fn pd_tab_index(len: u32, f: f32) -> u32 {
    let n = x86_cvtt(f);
    if n < 0 || len == 0 {
        0
    } else if n as u32 >= len {
        len - 1
    } else {
        n as u32
    }
}

/// Pd 0.56-5's control `tabread4` at `f` over the points `d` (pure-data f009fd8d
/// `src/d_array.c:855-889` `tabread4_float`), in the order and types of the `-ffast-math` libpd.a
/// (its disassembly): fewer than 4 points output 0; `f <= 1` (ordered) outputs
/// point 1; `f >= (float)(n - 2)` point `n - 2`; else `i = (int)f` (`cvttss2si`), `frac = f - (float)i`, `a b c d` =
/// points `i - 1 .. i + 2`, `cminusb = c - b` and, in f32, `t = (((a - d) + cminusb * 3) * frac - (a + a)) + (b * 3 -
/// d)` (fast-math moved the C's minus inside), then in f64 `w = (1 - frac) * (double)0.1666667f` and the value
/// `(float)(((double)t * w + cminusb) * frac + b)`. A NaN `f` passes both clamps (Pd then reads `vec[INT_MIN]`,
/// outside the array): here `i` is clamped to `1 .. n - 3` (a no-op for every other `f`) and the value is NaN.
pub fn pd_tabread4(d: &[f32], f: f32) -> f32 {
    let n = d.len();
    if n < 4 {
        return 0.0;
    }
    if f <= 1.0 {
        return d[1];
    }
    if f >= (n as i32 - 2) as f32 {
        return d[n - 2];
    }
    let i = x86_cvtt(f).clamp(1, n as i32 - 3);
    let frac = f - i as f32;
    let i = i as usize;
    let (a, b, c, dd) = (d[i - 1], d[i], d[i + 1], d[i + 2]);
    let cmb = c - b;
    let t = (((a - dd) + cmb * 3.0) * frac - (a + a)) + (b * 3.0 - dd);
    let w = (1.0 - frac as f64) * (0.1666667f32 as f64);
    ((((t as f64) * w + cmb as f64) * frac as f64) + b as f64) as f32
}

// The reference machine's run bounds on loops nothing stops.
#[cfg(test)]
#[path = "qrunbound_tests.rs"]
mod qrunbound_tests;

// The control `tabread4` (reference machine and IR).
#[cfg(test)]
#[path = "ctltr4_tests.rs"]
mod ctltr4_tests;

// `array quantile` / `array random` (reference machine and IR).
#[cfg(test)]
#[path = "arrq_tests.rs"]
mod arrq_tests;

// The sample clock against Pd's double clock at every rate (reference machine and IR).
#[cfg(test)]
#[path = "sclk441_tests.rs"]
mod sclk441_tests;
