//! The run-time queue program (`QueuePlan`, `QStmt` ...), its run-time arithmetic and the reference machine.

use super::*;

// ---- the queue path: the program ----------------------------------------------

/// A run-time f32 value: a compile-time constant (hvcc's f32 arithmetic folded
/// exactly, `binop_eval`) or a local computed by the dispatch.
#[derive(Clone, Debug, PartialEq)]
pub enum QV {
    K(f32),
    L(u32),
}

/// One atom of a run-time message: its TYPE is known at compile time.
#[derive(Clone, Debug, PartialEq)]
pub enum QAtom {
    Bang,
    Sym(String),
    F(QV),
}

/// A local's definition (evaluated once, when the dispatch reaches it).
#[derive(Clone, Debug, PartialEq)]
pub enum QE {
    /// The f32 state cell (`__var` value, stateful binop `k`, `__if` k).
    Load(u32),
    /// hvcc's `cBinop_perform_op` in f32 (`rt_binop`).
    Bin(BinOp, QV, QV),
    /// `(float) hv_getSampleRate(_c)` (HvControlSystem.c:25).
    Sr,
    /// `(float) msg_getTimestamp(m)` (HvControlSystem.c:31): the dispatch's ts.
    Now,
    /// Float `i` of the dispatched message's payload.
    Pay(u32),
    /// Cycle 54: `hv_floor_f` / `hv_ceil_f` (HvControlUnop.c:42-43, `__floor` / `__ceil` of
    /// libs/pd/int.pd) on a run-time value.
    Floor(QV),
    Ceil(QV),
    /// Cycle 60 (B69): any other control unop on a run-time value ([`rt_unop`]).
    Un(UnOp, QV),
    /// Cycle 63 (B54): one `cRandom_onMessage` inlet-0 step on the u32 state held (as bits) in state cell
    /// `c` (quotes fire1-cycle63 [R4]): `state = (u32)((u64 state * 279470273) % 4294967291)`, stored
    /// back; the value is `(float)(state >> 9) * 0.00000011920929f`. Side-effecting: evaluated exactly
    /// once, where the dispatch reaches it (as every `Let`).
    Rand(u32),
    /// Cycle 116 (w1-pdrandom, D2): Pd's `random_bang` (x_misc.c:67-77, [`pd_random_step`]) on cell `c` (`x_state`, u32 bits)
    /// and `c + 1` (`x_f`, f32): the state advances and is stored back; the value is the drawn integer as f32.
    /// Side-effecting, as [`QE::Rand`].
    PdRand(u32),
    /// Cycle 73 (w1-fm9, B-OP5 step 9): `hTable_getBuffer(table)[(hv_uint32_t) f]` of READ-ONLY table `t`
    /// ([`QueuePlan::tables`]; quotes fm9-cycle73 [C2] [C4]). Only reached under a [`QCond::TabIn`] of the same
    /// value and table length, so the index is in range.
    TabRead(u32, QV),
    /// Cycle 117 (w2-pdmetro, D2): Pd's `timer_bang2` (`x_time.c:368-372`, [`super::pd_timer_value`]) in a pd-mode plan:
    /// `(float)((cur - start) / 14112)`, `cur` the dispatched node's Pd time and `start` the f64 held in cells `c`,
    /// `c + 1` (low, high word of its bits; [`QStmt::PdTimerSet`]).
    PdTimer(u32),
}

/// A run-time branch condition.
#[derive(Clone, Debug, PartialEq)]
pub enum QCond {
    /// The binary32 bits of the value equal a hash (`__switchcase` on a float).
    BitsEq(QV, u32),
    /// `v != 0.0f`.
    NonZero(QV),
    /// Cycle 73 (w1-fm9): cTabread_onMessage's guard on a float ([C4]: `f >= 0.0f` and
    /// `(hv_uint32_t) f < hTable_getSize`) for a table of `len` floats (HV_SIMD_NONE: size == length):
    /// `f >= 0.0f && f < (float) len` (equal for every f below 2^32, the cast's defined range; NaN: false).
    TabIn(QV, u32),
}

/// One statement of a dispatch body (structured; executed in order).
#[derive(Clone, Debug, PartialEq)]
pub enum QStmt {
    Let(u32, QE),
    Store(u32, QV),
    If(QCond, Vec<QStmt>, Vec<QStmt>),
    /// `cPrint_onMessage`: the hook with the dispatch's ts.
    Print {
        label: String,
        atoms: Vec<QAtom>,
    },
    /// Cycle 55 (B60 step 2): an extern send's `getSendHook()(_c, name, hash, m)` (ControlSend.py,
    /// quotes [G1]): `pdlang_host_send(ctx, hash, ts, floats, n)` with the dispatch's ts.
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
    /// Cycle 59 (B67): a float into the frequency inlet of a message-driven `osc~` (its inner
    /// `__phasor_k~f`, quotes paramsig-cycle59 [S3] [S4]): the i32 increment held in state cell `cell`
    /// becomes `(hv_int32_t)(f * (2^32 / sr))` with the product in DOUBLE and the run-time sr; the phase
    /// is kept. (A float into a message-driven `sig~` is a plain [`QStmt::Store`] into its cell, [S1].)
    SetInc {
        cell: u32,
        f: QV,
    },
    /// Cycle 63 (B70): `sLine_onMessage` HV_SIMD_NONE (quotes fire1-cycle63 [L4]) on a queue-driven
    /// `line~` whose state is the four cells `cell..cell+3` = n (i32 bits), x, m, t. `ms: Some` = a ramp:
    /// `x = (n > 0) ? x + m : t; n = (int) hv_millisecondsToSamples(ms); m = (v - x) / (float) n; t = v`;
    /// `ms: None` = a jump: `n = 0; x = v; m = 0; t = v`.
    LineSet {
        cell: u32,
        v: QV,
        ms: Option<QV>,
    },
    /// Cycle 63 (B70): `stop`: `x = (n > 0) ? x + m : t; n = 0; m = 0; t = x` ([L4]).
    /// Cycle 107 (rule L): in a pd-mode plan (`QueuePlan::pd`) both act on the seven cells of
    /// [`crate::control::PdLine`] instead (`line_words`): `LineSet` with `ms > 0` sets target and
    /// retarget = nticks, otherwise (and with no ms) the jump; `LineStop` is `line_tilde_stop`.
    LineStop(u32),
    /// Cycle 63 (B54): a compile-time u32 written into a cell as BITS (a `seed` into `__random`).
    SetBits {
        cell: u32,
        bits: u32,
    },
    /// Cycle 117 (w2-pdmetro, D2): Pd's `timer_bang` (`x_time.c:362-366`) in a pd-mode plan: the dispatched node's Pd
    /// time `cur` (f64) into cells `c` (low word of its bits) and `c + 1` (high word).
    PdTimerSet(u32),
    /// Cycle 74 (w1-fm10, B77 (b)): run shared dispatch body [`QueuePlan::procs`]`[proc]` to completion here, its
    /// parameter `i` = `args[i]` (docs/DESIGN-control-runtime.md section 39). Only in [`QTarget::sbody`] and in
    /// the procs; never in a flat [`QTarget::body`].
    Call {
        proc: u32,
        args: Vec<QV>,
    },
}

/// Cycle 74 (w1-fm10, B77 (b)): one shared dispatch body -- the statements of one (node, inlet, message) send, with
/// the message's run-time floats as parameters (locals `0..nparams`), called from every place that sends it (as
/// hvcc's one `_sendMessage` function per object). Holds no state: state lives in the cells.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct QProc {
    pub nparams: u32,
    pub nlocals: u32,
    pub body: Vec<QStmt>,
}

/// The shape of one atom of a scheduled message (its floats are the payload).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum QShape {
    B,
    S(String),
    F,
}

/// A dispatch target: the loadbang (target 0, `delay: None`) or the output of one
/// `__delay` for one message shape.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct QTarget {
    pub delay: Option<u32>,
    /// Cycle 54 (B60 step 1): a HOST target: the receiver hash a host addresses through
    /// `pdlang_send_message` (hvcc's `hv_sendMessageToReceiver`); its shape is `npay` floats.
    pub host: Option<u32>,
    pub shape: Vec<QShape>,
    pub npay: u32,
    pub nlocals: u32,
    pub body: Vec<QStmt>,
    /// Cycle 64 (B70): an `env~` OUTLET target: the index into [`QueuePlan::envs`] whose message
    /// (one float, the dB value, quotes fire2-cycle64 [E6]) the signal loop schedules.
    pub env: Option<u32>,
    /// Cycle 74 (w1-fm10, B77 (b)): the SHARED form of `body` (with [`QStmt::Call`]s into [`QueuePlan::procs`]) and
    /// its local count; what the IR and the reference machine run. None = no shared body is used by this plan
    /// (then `body` is run, as before). `body` stays the FLAT program every analysis reads.
    pub sbody: Option<Vec<QStmt>>,
    pub snlocals: u32,
}

/// Cycle 64 (B70): one `env~` (libs/pd/env~.pd = heavy `__env~f`, quotes fire2-cycle64 [E1]-[E7]) whose
/// output message enters the run-time queue: its window / period after sEnv_init's HV_SIMD_NONE clamps
/// ([E5]) and its dispatch target (the outlet's propagation, [Q4]). The signal loop owns its state
/// (`n`, the hanning weights, the 2 * window buffer, in the queue block after every other word).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct QEnv {
    pub node: usize,
    pub window: u32,
    pub period: u32,
    pub target: u32,
}

/// Cycle 67 (w1-fm3, Rule C): one queue-lowered `snapshot~` (quotes fm3-cycle67 [S2]), in hvcc's signal order:
/// its armed cell (f32 word, 0 = __HV_SAMPLE_NULL) and the target its queued float runs.
#[derive(Clone, Debug, PartialEq)]
pub struct QSnap {
    pub node: usize,
    pub cell: u32,
    pub target: u32,
}

/// Cycle 115 (w1-envthr, D2): one queue-lowered `threshold~` (libpd / pdlang mode only), Pd 0.56-5's
/// `threshold_tilde_perform` (`d_ctl.c:736-860`): its [`THR_CELLS`] f32 state cells from `cell` ([`THR_STATE`] ..
/// [`THR_FIRED`]) and the target its clock runs (`threshold_tilde_tick`: a bang out of outlet 0 if the state is
/// high, else out of outlet 1, read when the clock runs).
#[derive(Clone, Debug, PartialEq)]
pub struct QThr {
    pub node: usize,
    pub cell: u32,
    pub target: u32,
}

/// Cycle 115: the `threshold~` cells, offsets from [`QThr::cell`]: `x_state` (0 / 1), `x_hithresh`, `x_lothresh`,
/// `x_hideadtime`, `x_lodeadtime`, `x_deadwait` (ms), and whether this tick still looks for a crossing.
pub const THR_STATE: u32 = 0;
pub const THR_HI: u32 = 1;
pub const THR_LO: u32 = 2;
pub const THR_HIDEAD: u32 = 3;
pub const THR_LODEAD: u32 = 4;
pub const THR_WAIT: u32 = 5;
pub const THR_ACTIVE: u32 = 6;
/// Cycle 115: a crossing in this tick sets it; the clock is queued at the tick's last sample, in Pd's DSP order
/// among the tick's `env~` / `threshold~` clocks (all set during `dsp_tick`).
pub const THR_FIRED: u32 = 7;
pub const THR_CELLS: u32 = 8;

/// One `__delay` (libs/pd/delay.pd, pipe.pd, metro.pd), in creation order.
#[derive(Clone, Debug, PartialEq)]
pub struct QDelay {
    /// The user's object it belongs to (diagnostics / docs).
    pub origin: usize,
    /// `cDelay_init(.., {float(delay)}f)`: the creation ms (f32).
    pub init_ms: f32,
    /// Proven upper bound on its pending messages (<= 8 in hvcc mode; cycle 125: <= PD_DELAY_SLOTS_MAX in libpd /
    /// pdlang mode).
    pub bound: u32,
    /// Cycle 125 (w2-pipebound): the slots of its pool ([`delay_slot_count`]: 8 in hvcc mode, `max(8, bound)` in pd
    /// modes). The queue block holds them in delay order (docs/STATE-ABI.md 4r).
    pub slots: u32,
    /// Some dispatch flushes it.
    pub flushed: bool,
}

/// Cycle 46 (task 46.1, B19 step 9): hvcc's message queue AT RUN TIME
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
    /// Cycle 54: queue nodes reserved for host messages (0 = no host target: the layout and IR
    /// of every earlier queue patch are unchanged).
    pub host_nodes: u32,
    /// Cycle 58 (B60 step 3): the exported parameter descriptor (`pdlang_param_info`), empty for
    /// a patch without an extern receive / send (no symbol is emitted then).
    pub params: Vec<HostParam>,
    /// Cycle 93 (B-OP7 (c)): the plain host receivers (a `r NAME` nothing in the patch sends to), as (the first receive of the
    /// name in the user's patch numbering, name). Each is a host target (floats 1..=4 and a bang) addressed by the hash of its
    /// name, with NO descriptor entry (hvcc's getParameterInfo lists externs only). Only the render ABI reads it (a warning:
    /// it has no host input); no layout or code depends on it.
    pub plain_host: Vec<(usize, String)>,
    /// Cycle 94 (B102): receives that HAVE an in-patch sender and that hvcc therefore also addresses by hash, but that this
    /// plan could NOT make host targets because the larger dispatch program broke a queue bound (the plan was built without
    /// them): (first receive of the name in the user's patch, name, the cause). `pdlang_send_message` answers 0 for their
    /// hashes (never 1: hvcc delivers), and the compiler warns once per name on the ctx ABI. Empty for every plan where all
    /// of them are host targets (no layout or code depends on it beyond that answer).
    pub no_host_input: Vec<(usize, String, String)>,
    /// Cycle 59 (B67): the message-driven `sig~` (incl. pd2hv's inserted binop vars) the queue writes,
    /// as (node, state cell): the cell holds the f32 value the signal loop reads each sample (after
    /// that sample's due messages, [Q2]); its init value is the sig~'s arg. Empty on every earlier
    /// queue plan (unchanged layout and IR).
    pub sig_cells: Vec<(usize, u32)>,
    /// Cycle 59 (B67): the message-driven `osc~` (control on its frequency inlet) the queue drives, as
    /// (node, state cell): the cell holds the i32 phase increment (init: the creation arg's, written by
    /// the signal lowering's init). Empty on every earlier queue plan.
    pub osc_cells: Vec<(usize, u32)>,
    /// Cycle 67 (w1-fm3): the nodes of `osc_cells` that are a `phasor~` (`__phasor_k~f`, no cosine stage); the
    /// cell is the same i32 increment. Empty on every earlier queue plan.
    pub phasor_nodes: Vec<usize>,
    /// Cycle 63 (B54): the state cells that hold a `__random`'s u32 state as BITS (their init value is
    /// written by bits, never through a float constant). Empty on every earlier queue plan.
    pub rand_cells: Vec<u32>,
    /// Cycle 63 (B70): the queue-driven `line~` as (node, first of its four cells n x m t, all zero at
    /// init = sLine_init [L3]); the signal loop runs `__hv_line_f` on them each sample after the due
    /// messages. Empty on every earlier queue plan.
    pub line_cells: Vec<(usize, u32)>,
    /// Cycle 63 (B70): the `bp~` whose centre frequency the queue sets, as (node, first of its three
    /// coefficient cells b0 a1 a2; their init values are written by the signal lowering's init from the
    /// loadbang chain); the biquad reads them each sample. Empty on every earlier queue plan.
    pub bp_cells: Vec<(usize, u32)>,
    /// Cycle 64 (B70): the `env~`s whose message enters the queue, in hvcc's signal-function order
    /// ([Q5]: their equal-stamp messages are FIFO in that order). Empty on every earlier queue plan.
    pub envs: Vec<QEnv>,
    /// Cycle 67 (w1-fm3, Rule C): the queue-lowered `snapshot~`s, in hvcc's signal-function order. Empty on every
    /// earlier queue plan.
    pub snaps: Vec<QSnap>,
    /// Cycle 115 (w1-envthr, D2): the queue-lowered `threshold~`s (libpd / pdlang mode), in signal order. Empty on
    /// every earlier plan and in hvcc mode.
    pub thrs: Vec<QThr>,
    /// Cycle 68 (w1-fm4, Rule D): the queue-driven `lop~` / `hip~` cutoff, as (node, first of its three cells gain b
    /// fc: lop~'s k / hip~'s g, the rpole coefficient, the stored cutoff). gain and b start at the loadbang chain's
    /// values (written by the signal lowering's init); the filter reads them each sample. Empty on every earlier plan.
    pub lop_cells: Vec<(usize, u32)>,
    /// Cycle 68 (w1-fm4, Rule E): the `osc~`s whose phase the queue sets, as (node, first of its two cells: the u32
    /// phase as bits, a pending flag); each sample, after its due messages, a set flag copies the bits into the
    /// oscillator's phase and clears. Empty on every earlier plan.
    pub phase_cells: Vec<(usize, u32)>,
    /// Cycle 69 (w1-fm5): the queue-driven `vcf~` q, as (node, first of its four cells: min~ right, invq, ampcorrect,
    /// the stored q), initialised to the creation q's folded chain; the signal reads the first three each sample
    /// after its due messages. Empty on every earlier plan.
    pub vcf_cells: Vec<(usize, u32)>,
    /// Cycle 134 (w1-pdfiltcoef, libpd / pdlang mode): the queue-driven `biquad~` coefficients, as (node, first of its
    /// five cells fb1 fb2 ff1 ff2 ff3, Pd's `x_fb1` .. `x_ff3`), initialised to `sigbiquad_list` of the creation args;
    /// each list into the left inlet stores them ([`crate::control::pd_biquad_list`]); the signal reads all five each
    /// sample after its due messages. Empty on every earlier plan and in hvcc mode.
    pub biquad_cells: Vec<(usize, u32)>,
    /// Cycle 73 (w1-fm9, B-OP5 step 9): the control tables a run-time `__tabread` reads, as their exact binary32
    /// contents (hTable_initWithData / hTable_init, quotes fm9-cycle73 [C1] [C2]). READ-ONLY: a queue plan holds a
    /// table only when no dispatch writes or re-targets it (a `tabwrite`, a `set`, keep their refusals), so the
    /// IR emits each as a private constant global, not state (docs/STATE-ABI.md unchanged). Empty on every
    /// earlier plan.
    pub tables: Vec<Vec<f32>>,
    /// Cycle 74 (w1-fm10, B77 (b)): the shared dispatch bodies the targets' `sbody` call. Empty (and every `sbody`
    /// None) when no (node, inlet, message) send is reached from two places: the plan is then the flat one.
    pub procs: Vec<QProc>,
    /// Cycle 77 (w1-fm13, Rule T, internal switch ON only): Some(TIMED_SR_FLOOR_HZ) when a delay's pending bound was
    /// proven by Rule T, which holds for sr >= that floor (B62's; docs/STATE-ABI.md "Host parameters"); None on every
    /// other plan. Not read by the IR (no layout or code change). Cycle 78 (w1-fm14): also set when T4 proved a bound
    /// whose resets a metro spaces (design.txt T4.4).
    pub sr_floor: Option<f64>,
    /// Cycle 106 (B105 step 3 part 2, docs/DESIGN-pd-ticks.md section 3 item 2): `-fcompat=libpd`. A node's time is Pd's
    /// time `s` (f64, [`crate::control::PD_UNITS_PER_MS`] per ms; a delay's child is `s + 14112 * (f64) ms`, never
    /// truncated), nodes run in `(s, insertion)` order, and delivery happens only at 64-sample tick starts (`now & 63
    /// == 0`: `A += TPT`, then every node with `s < A`). A delay holds its ms (f32), not samples. `false` in hvcc mode
    /// (unchanged layout and IR).
    pub pd: bool,
    /// Cycle 123 (B115 part 2b-i, `-fcompat=pdlang` only; implies [`QueuePlan::pd`]): the queue's times are integer
    /// sample counts ([`SClock`]) instead of Pd's f64 time: the same 64-sample tick delivery, no f64 queue time.
    /// Cycle 129 (B122, K4): plus a host message at its own sample (`QMachine::before_sample_pd`).
    pub sclock: bool,
    /// Cycle 126 (w1-pdoscmsg, `-fcompat=libpd` only): every `osc~` of [`QueuePlan::osc_cells`] (not a
    /// `phasor~`) has a second cell after its increment cell, the low 11 bits of Pd's 2^-43-cycle step
    /// (slice0 kernels.rs `PD_OSC_WORDS` word 2), so a run-time frequency message sets Pd's whole step.
    /// `false` in hvcc and pdlang mode (unchanged layout and IR).
    pub pd_osc_lo: bool,
}

/// Cycle 123 (B115 part 2b-i): pdlang mode's queue clock. A time is an i64 count of `2^-frac_bits` samples. A delay
/// of `ms` is the f32 sample count `x = max(ms, 0) * per` (`per = (float)sr / 1000`, set at init) converted by
/// [`sclock_units`]; the tick end `A` grows by `64 << frac_bits` per tick, so the tick delivery is Pd's (every node
/// with `s < A` at the tick start, FIFO on equal times).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SClock {
    /// Fraction bits kept below the sample (0 = whole samples).
    pub frac_bits: u32,
    /// Round the last unit to nearest (half up) instead of truncating.
    pub round: bool,
}

/// Cycle 123: the clock rule pdlang mode builds, chosen by measurement (harness/evidence/pdclock-cycle123/RESULTS.md):
/// 24 fraction bits, the last unit rounded to nearest. Of the rules measured it moves the fewest pdlang-mode rows
/// against master (1 of 1495: `timer` readings 1 ulp off; whole samples, truncated or rounded, move 10). An i64 of
/// 2^-24 samples spans 2^39 samples (132 days at 48 kHz) and keeps each time's two words.
pub const fn sclock_rule() -> SClock {
    SClock {
        frac_bits: 24,
        round: true,
    }
}

/// Cycle 123: [`SClock`]'s conversion of a non-negative f32 sample count `x` (NaN -> 0) to clock units, as the IR
/// computes it: `w = fptoui.sat.i32(x)`, `f = fptoui.sat.i32((x - (float)w) * 2^k + r)` (`r` 0.5 when rounding, else
/// 0; skipped for whole samples without rounding), `(w << k) + f`. Delays of 2^32 samples or more (24.9 h at 48 kHz)
/// saturate.
pub fn sclock_units(x: f32, c: SClock) -> i64 {
    let w = x as u32;
    let f = if c.frac_bits == 0 && !c.round {
        0
    } else {
        let rem = x - w as f32;
        let r = if c.round { 0.5f32 } else { 0.0 };
        (rem * (1u64 << c.frac_bits) as f32 + r) as u32
    };
    ((w as i64) << c.frac_bits) + f as i64
}

/// Cycle 123: the slack a pdlang-mode `print` adds before taking the sample of a clock time, rule P's
/// [`super::PD_PRINT_EPS`] (1/128 sample) in clock units (0 below 7 fraction bits), so that a time a hair below a whole
/// sample (the f32 rounding of `ms * per`) reports that sample, as Pd's own print time does.
pub fn sclock_print_eps(c: SClock) -> i64 {
    (1i64 << c.frac_bits) >> 7
}

/// Cycle 129 (B122, K4): the clock time of the start of sample `now` (the samples processed so far, between process
/// calls) from the tick end `a`: `a - ((-now & 63) << k)`. At a tick start not yet opened `a` is `now`'s own time;
/// inside a tick `a` is that tick's end. (`now` wraps at 2^32, a multiple of 64, so `now & 63` stays right.)
pub fn sclock_now(a: i64, now: u32, c: SClock) -> i64 {
    a - ((now.wrapping_neg() & 63) as i64) * (1i64 << c.frac_bits)
}

/// Cycle 129 (B122, K4): the clock time of the end of sample `now` during the tick whose end is `a` (the tick has
/// been opened): `a - ((63 - (now & 63)) << k)`. A host message is due at `now` when `s + eps` is below it.
pub fn sclock_sample_end(a: i64, now: u32, c: SClock) -> i64 {
    a - ((63 - (now & 63)) as i64) * (1i64 << c.frac_bits)
}

/// Cycle 123: `per`, the f32 samples per ms of [`SClock`] (`(float)sr / 1000`).
pub fn sclock_per(sr: f64) -> f32 {
    sr as f32 / 1000.0
}

/// hvcc's `cBinop_perform_op` for every op the run-time dispatch evaluates (quotes queueops-cycle60 [B1],
/// HvControlBinop.c:24-61): f32, `/` is `k != 0 ? f / k : 0`, max / min are `fmaxf` / `fminf` (LLVM `maxnum` /
/// `minnum`), comparisons give 1.0f / 0.0f. Cycle 60 (B69): every other op, as the run-time IR computes it.
/// hvcc's `(int) f` is C's float -> int conversion, undefined outside the int range; the IR uses LLVM's defined
/// `fptosi.sat` there (= Rust's saturating `as i32`: NaN -> 0), the emcc oracle's non-trapping wasm conversion; a
/// `% 0`-shaped C division by zero (`mod k` with 0 < |k| < 1, or `INT_MIN / -1`) is a C trap in hvcc and is
/// given a defined value here (0, or the wrapping result) -- never reached by a row with a valid oracle.
/// Cycle 107 (B105 step 3 part 3): the cells of one queue-driven `line~`: hvcc's four (n x m t), or in
/// pd mode Pd's seven (ticksleft, value, inc, target, biginc, f, retarget; [`crate::control::PdLine`]).
/// Queue statements read only the first four (`LineStop` reads value); the last three are written only by
/// `LineSet` / `LineStop` and the signal kernel.
pub const fn line_words(pd: bool) -> u32 {
    if pd {
        7
    } else {
        4
    }
}

pub fn rt_binop(op: BinOp, f: f32, k: f32) -> f32 {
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
        // Cycle 59 (B67): HvControlBinop.c:57, hv_pow_f = powf (the run-time IR calls libm `powf`).
        BinOp::Pow => {
            if f > 0.0 {
                f.powf(k)
            } else {
                0.0
            }
        }
        // Cycle 60 (B69), [B1] 30-58.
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
        // Cycle 133 (w1-pdbinop): Pd's x_arithmetic.c (libpd / pdlang mode, `pd_binop`), as the run-time IR computes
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
            if k > f {
                k
            } else {
                f
            }
        }
        BinOp::PdMin => {
            if k < f {
                k
            } else {
                f
            }
        }
        BinOp::PdLogAnd => b(x86_cvtt(f) != 0 && x86_cvtt(k) != 0),
        BinOp::PdLogOr => b(x86_cvtt(f) != 0 || x86_cvtt(k) != 0),
    }
}

/// Cycle 60 (B69): `cUnop_onMessage` (quotes queueops-cycle60 [U1], HvControlUnop.c:19-51) on a run-time f32, as the
/// run-time IR computes it (libm `sinf cosf tanf atanf expf logf`, D-OP1); `Exp` here is the inner `__exp` (the
/// `[min 87.3365]` of libs/pd/exp.pd [L6] is a `QE::Bin(Min, ..)` before it), `Wrap` is libs/pd/wrap.pd's
/// `x - floorf(x)` [L5].
pub fn rt_unop(op: UnOp, f: f32) -> f32 {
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
        // Cycle 127 (w1-pdmtof): Pd's x_acoustics (libm `exp` / `log` in double).
        UnOp::PdMtof
        | UnOp::PdFtom
        | UnOp::PdDbtopow
        | UnOp::PdDbtorms
        | UnOp::PdPowtodb
        | UnOp::PdRmstodb => pd_acoustic(op, f),
        // Cycle 133 (w1-pdbinop): Pd's `[log]` / `[exp]` (libpd / pdlang mode).
        UnOp::PdLog | UnOp::PdExp => pd_logexp(op, f),
    }
}

/// Cycle 60 (B69): every control binop is evaluated on the run-time queue (was: + - * / max min pow and the
/// comparisons). Kept as a function so the one call site reads as before.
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
    /// Cycle 55: does some dispatch call the host output hook (`pdlang_host_send`)?
    pub fn has_host_send(&self) -> bool {
        fn any(b: &[QStmt]) -> bool {
            b.iter().any(|s| match s {
                QStmt::HostSend { .. } => true,
                QStmt::If(_, a, c) => any(a) || any(c),
                _ => false,
            })
        }
        self.targets.iter().any(|t| any(&t.body))
    }

    pub fn has_print(&self) -> bool {
        fn any(b: &[QStmt]) -> bool {
            b.iter().any(|s| match s {
                QStmt::Print { .. } => true,
                QStmt::If(_, a, c) => any(a) || any(c),
                _ => false,
            })
        }
        self.targets.iter().any(|t| any(&t.body))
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

    /// Cycle 74 (w1-fm10): [`QueuePlan::run`] on the FLAT bodies (the cross-check of the shared form).
    pub fn run_flat(&self, sr: f64, samples: u64) -> Vec<(u32, String, Vec<TVal>)> {
        let mut m = QMachine::new(self, sr);
        m.flat = true;
        for n in 0..samples {
            m.before_sample(n as u32);
        }
        m.prints
    }

    /// Cycle 74 (w1-fm10): the number of shared bodies the IR emits as functions.
    pub fn n_procs(&self) -> usize {
        self.procs.len()
    }

    /// Cycle 74 (w1-fm10, measurement): (flat statements, shared statements) of the dispatch program -- every target's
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

    /// Cycle 54: the reference run of a host event list (`Ok((hash, delay_ms, floats))` = a
    /// `pdlang_send_message` call between blocks, `Err(n)` = a `pdlang_process` of n samples).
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
    pub fn run_partitioned(&self, sr: f64, parts: &[u32]) -> Vec<(u32, String, Vec<TVal>)> {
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
    /// Cycle 106: the value of state cell `cell` after each of the first `samples` samples' deliveries (the value the
    /// signal loop reads at that sample), and the prints. Both modes ([`QueuePlan::pd`] picks the machine).
    #[allow(clippy::type_complexity)]
    pub fn run_cell(
        &self,
        sr: f64,
        samples: u64,
        cell: u32,
    ) -> (Vec<f32>, Vec<(u32, String, Vec<TVal>)>) {
        let mut m = QMachine::new(self, sr);
        m.trace = Some((cell as usize, Vec::new()));
        for n in 0..samples {
            m.before_sample(n as u32);
        }
        (m.trace.take().map(|t| t.1).unwrap_or_default(), m.prints)
    }

    /// Cycle 124 (B115 part 2b-ii): [`QueuePlan::run_cell`] driven by a host event list ([`QueuePlan::run_host`]): the
    /// value of `cell` after each sample's deliveries, and the send results.
    pub fn run_host_cell(&self, sr: f64, events: &[HostEvent], cell: u32) -> (Vec<f32>, Vec<i32>) {
        let mut m = QMachine::new(self, sr);
        m.trace = Some((cell as usize, Vec::new()));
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

    pub fn max_in_use(&self, sr: f64, samples: u64) -> u32 {
        let mut m = QMachine::new(self, sr);
        for n in 0..samples {
            m.before_sample(n as u32);
        }
        m.max_used
    }
}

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
    /// Cycle 125: each delay's pool ([`QDelay::slots`]).
    slots: Vec<Vec<i32>>,
    pub(super) cells: Vec<f32>,
    prints: Vec<(u32, String, Vec<TVal>)>,
    max_used: u32,
    /// Cycle 54: queue nodes holding a pending host message.
    hcnt: u32,
    /// Cycle 74 (w1-fm10): run the FLAT bodies even where a shared one exists (a unit-test cross-check only).
    flat: bool,
    /// Cycle 106 (pd mode, [`QueuePlan::pd`]): per node its Pd time `s`.
    ps: Vec<f64>,
    /// Cycle 106: per delay its ms (f32, clamped at 0 when set), as the IR's delay word holds it in pd mode.
    pms: Vec<f32>,
    /// Cycle 106: the least pending `s` (+inf = none), Pd's tick end `A` and `TPT` ([`super::pd_tpt`]).
    pmin: f64,
    pa: f64,
    ptpt: f64,
    /// Cycle 106: the Pd time of the node being dispatched (a `Sched`'s parent time; a flush keeps it).
    pcur: f64,
    /// Cycle 106: an optional per-sample trace of one cell (after the sample's deliveries), for the unit tests.
    trace: Option<(usize, Vec<f32>)>,
    /// Cycle 123 ([`QueuePlan::sclock`]): the sample clock's rule and `per` ([`sclock_per`]). With it every pd time
    /// above (`ps`, `pmin`, `pa`, `ptpt`, `pcur`) is an integer count of clock units held exactly in the f64 (tests stay
    /// far below 2^53), and `pms` holds each delay's f32 samples `max(ms, 0) * per` instead of its ms.
    sc: Option<SClock>,
    per: f32,
}

/// Cycle 106 (pd mode): a delay's ms as the IR holds it: `max(ms, 0)` (`llvm.maxnum`: NaN -> 0), as Pd's
/// `delay_ft` / `clock_delay` (`x_time.c`, `m_sched.c:113-119`) never schedule into the past.
pub fn pd_ms(ms: f32) -> f32 {
    if ms > 0.0 {
        ms
    } else {
        0.0
    }
}

impl<'a> QMachine<'a> {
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
            per: sclock_per(sr),
        };
        if let Some(c) = m.sc {
            // Cycle 129 (B122, K4): Pd's 64-sample tick again (cycle 124 stepped one sample).
            m.ptpt = (64i64 << c.frac_bits) as f64;
            let per = m.per;
            for x in m.pms.iter_mut() {
                *x *= per;
            }
        }
        m.tgt[0] = 0; // the ctor's bang @ ts 0 to __hv_init (Heavy_NAME.cpp:66-68)
        m
    }

    /// Cycle 107 (rule L): the pd-mode line~ whose seven cells start at `c`.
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

    /// Cycle 106 (pd mode, docs/DESIGN-pd-ticks.md rules T + X + O): Pd's `sched_tick` (`m_sched.c:365-390`). Only at a
    /// tick start (`now & 63 == 0`): `A += TPT`, then pop the least `(s, insertion)` node while `s < A`, re-reading the
    /// minimum after each body (a node set inside the tick also runs). A dispatch's ts is the delivery sample `now`.
    ///
    /// Cycle 129 (B122, operator decision K4, the sample clock): `A += 64 << k` only at a tick start, as above, but the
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
            self.pa += self.ptpt;
        }
        if self.pmin >= self.pa {
            return;
        }
        let send = self
            .sc
            .map(|c| sclock_sample_end(self.pa as i64, now, c) as f64);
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
            if let (Some(c), Some(e)) = (self.sc, send) {
                if self.p.targets[t].host.is_some() && self.ps[b] + sclock_print_eps(c) as f64 >= e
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
            self.exec(t, now, &pay);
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
            self.exec(t, ts, &pay);
            self.tgt[b] = -1; // mq_pop after sendMessage
            if self.p.targets[t].host.is_some() {
                self.hcnt -= 1;
            }
        }
    }

    /// Cycle 54: `pdlang_send_message(ctx, hash, delay_ms, f, n)` between process calls, `now` =
    /// the samples processed so far (hvcc's blockStartTimestamp). Returns the ABI's result.
    fn host_send(&mut self, now: u32, hash: u32, delay_ms: f64, f: &[f32]) -> i32 {
        let n = f.len() as u32;
        let t = self
            .p
            .targets
            .iter()
            .position(|t| t.host == Some(hash) && t.npay == n);
        let t = match t {
            Some(t) => t,
            // a receiver this patch has, but a float count it was not compiled for
            None if self.p.targets.iter().any(|t| t.host == Some(hash)) => return 0,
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
            // Cycle 106: Pd's time between ticks is the last tick end `A` (`m_sched.c:389`); the delay as Pd's
            // `clock_delay` (f64, not truncated). Where Pd applies a host message is not measured (DESIGN-pd-ticks 5).
            let s = match self.sc {
                // Cycle 123: `A + units(max((float)delay_ms, 0) * per)`. Cycle 129 (B122, K4): from the next
                // sample's start ([`sclock_now`]) instead of the tick end `A`, so the message lands at its offset.
                Some(c) => {
                    (sclock_now(self.pa as i64, now, c)
                        + sclock_units(pd_ms(delay_ms as f32) * self.per, c))
                        as f64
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
        if ts < self.qmin {
            self.qmin = ts;
        }
        self.hcnt += 1;
        1
    }

    fn exec(&mut self, t: usize, ts: u32, pay: &[f32]) {
        let tg = &self.p.targets[t];
        // Cycle 74 (w1-fm10): the shared form when the plan has one (what the IR runs).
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

    pub(super) fn walk(&mut self, body: &'a [QStmt], ts: u32, pay: &[f32], loc: &mut Vec<f32>) {
        for s in body {
            match s {
                QStmt::Let(i, e) => {
                    let v = match e {
                        QE::Load(c) => self.cells[*c as usize],
                        QE::Bin(op, a, b) => rt_binop(*op, Self::val(loc, a), Self::val(loc, b)),
                        QE::Sr => self.sr as f32,
                        QE::Now => ts as f32,
                        QE::Pay(j) => pay[*j as usize],
                        QE::Floor(a) => Self::val(loc, a).floor(),
                        QE::Ceil(a) => Self::val(loc, a).ceil(),
                        QE::Un(op, a) => rt_unop(*op, Self::val(loc, a)),
                        QE::Rand(c) => {
                            let (s, f) = random_step(self.cells[*c as usize].to_bits());
                            self.cells[*c as usize] = f32::from_bits(s);
                            f
                        }
                        QE::PdRand(c) => {
                            let (s, f) = pd_random_step(
                                self.cells[*c as usize].to_bits(),
                                self.cells[*c as usize + 1],
                            );
                            self.cells[*c as usize] = f32::from_bits(s);
                            f
                        }
                        QE::TabRead(t, a) => {
                            self.p.tables[*t as usize][Self::val(loc, a) as u32 as usize]
                        }
                        QE::PdTimer(c) => {
                            let lo = self.cells[*c as usize].to_bits() as u64;
                            let hi = self.cells[*c as usize + 1].to_bits() as u64;
                            match self.sc {
                                // Cycle 123: `(float)(cur - start) / (per * 2^k)`, start the i64 in the cells.
                                Some(c) => {
                                    let d = self.pcur as i64 - (lo | (hi << 32)) as i64;
                                    d as f32 / (self.per * (1u64 << c.frac_bits) as f32)
                                }
                                None => super::pd_timer_value(
                                    self.pcur,
                                    f64::from_bits(lo | (hi << 32)),
                                ),
                            }
                        }
                    };
                    loc[*i as usize] = v;
                }
                QStmt::Store(c, v) => self.cells[*c as usize] = Self::val(loc, v),
                QStmt::SetBits { cell, bits } => self.cells[*cell as usize] = f32::from_bits(*bits),
                QStmt::PdTimerSet(c) => {
                    // Cycle 123 (sample clock): the i64 `cur` itself.
                    let b = match self.sc {
                        Some(_) => self.pcur as i64 as u64,
                        None => self.pcur.to_bits(),
                    };
                    self.cells[*c as usize] = f32::from_bits(b as u32);
                    self.cells[*c as usize + 1] = f32::from_bits((b >> 32) as u32);
                }
                // Cycle 63 (B70): sLine_onMessage HV_SIMD_NONE ([L4]); n is kept as the cell's i32 bits.
                // Cycle 107 (rule L): the pd-mode line~'s seven cells (ticksleft and retarget as i32 bits).
                QStmt::LineSet { cell, v, ms } if self.p.pd => {
                    let c = *cell as usize;
                    let mut l = self.pd_line(c);
                    let (v, ms) = (Self::val(loc, v), ms.as_ref().map(|m| Self::val(loc, m)));
                    // Cycle 129 (B122, K4): pdlang mode, delivered mid-tick: the ramp starts here.
                    if self.sc.is_some() && ts & 63 != 0 {
                        l.msg_mid(v, ms, self.sr, ts & 63);
                    } else {
                        l.msg(v, ms, self.sr);
                    }
                    self.set_pd_line(c, l);
                }
                QStmt::LineStop(cell) if self.p.pd => {
                    let c = *cell as usize;
                    let mut l = self.pd_line(c);
                    if self.sc.is_some() && ts & 63 != 0 {
                        l.stop_mid();
                    } else {
                        l.stop();
                    }
                    self.set_pd_line(c, l);
                }
                QStmt::LineSet { cell, v, ms } => {
                    let c = *cell as usize;
                    let v = Self::val(loc, v);
                    match ms {
                        Some(ms) => {
                            let n_old = self.cells[c].to_bits() as i32;
                            let (x, m, t) =
                                (self.cells[c + 1], self.cells[c + 2], self.cells[c + 3]);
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
                    let c = *cell as usize;
                    let n_old = self.cells[c].to_bits() as i32;
                    let (x, m, t) = (self.cells[c + 1], self.cells[c + 2], self.cells[c + 3]);
                    let x = if n_old > 0 { x + m } else { t };
                    self.cells[c] = f32::from_bits(0);
                    self.cells[c + 1] = x;
                    self.cells[c + 2] = 0.0;
                    self.cells[c + 3] = x;
                }
                // Cycle 59: the osc~ increment, kept as the cell's bits (the IR stores an i32 there).
                QStmt::SetInc { cell, f } => {
                    let inc = (Self::val(loc, f) as f64 * (4294967296.0 / self.sr)) as i32;
                    self.cells[*cell as usize] = f32::from_bits(inc as u32);
                }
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
                QStmt::Print { label, atoms } => {
                    let v = atoms
                        .iter()
                        .map(|a| match a {
                            QAtom::Bang => TVal::Bang,
                            QAtom::Sym(s) => TVal::S(s.clone()),
                            QAtom::F(x) => TVal::F(Self::val(loc, x)),
                        })
                        .collect();
                    // Cycle 109 (rule P): pd mode reports Pd's logical time, the dispatched node's `s`.
                    let pts = if let Some(c) = self.sc {
                        // Cycle 123: the sample of `cur` with rule P's slack, `(u32)((cur + eps) >> k)`.
                        ((self.pcur as i64 + sclock_print_eps(c)) >> c.frac_bits) as u32
                    } else if self.p.pd {
                        super::pd_print_ts(self.pcur, self.sr)
                    } else {
                        ts
                    };
                    self.prints.push((pts, label.clone(), v));
                }
                // Cycle 55: the host output call, in the same trace (its order vs print matters).
                QStmt::HostSend { hash, atoms } => {
                    let v = atoms.iter().map(|x| TVal::F(Self::val(loc, x))).collect();
                    // Cycle 129 (B122, K4): pdlang mode reports the node's own sample, as a print does.
                    let hts = match self.sc {
                        Some(c) => ((self.pcur as i64 + sclock_print_eps(c)) >> c.frac_bits) as u32,
                        None => ts,
                    };
                    self.prints
                        .push((hts, format!("{}{:08x}", HOST_SEND_LABEL, hash), v));
                }
                QStmt::Sched {
                    delay,
                    target,
                    pay: pv,
                } => {
                    let d = *delay as usize;
                    let si = self.slots[d].iter().position(|s| *s < 0);
                    let k = self.tgt.iter().position(|x| *x < 0);
                    let (si, k) = match (si, k) {
                        (Some(si), Some(k)) => (si, k),
                        // Proven unreachable at compile time (QDelay::bound, capacity).
                        _ => panic!(
                            "queue capacity / delay slots exceeded (compile-time bound broken)"
                        ),
                    };
                    let nts = ts.wrapping_add(self.dsamp[d]);
                    if self.p.pd {
                        // Cycle 106 (rule X): the child's Pd time from the dispatching node's own `s`.
                        let s = match self.sc {
                            Some(c) => self.pcur + sclock_units(self.pms[d], c) as f64,
                            None => super::pd_time(self.pcur, self.pms[d]),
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
                    for i in 0..self.slots[d].len() {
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
                    self.pms[*delay as usize] = match self.sc {
                        Some(_) => pd_ms(Self::val(loc, ms)) * self.per,
                        None => pd_ms(Self::val(loc, ms)),
                    };
                    self.dsamp[*delay as usize] = ms2samples(Self::val(loc, ms), self.sr)
                }
                QStmt::SetSamples { delay, v } => {
                    // Cycle 106 (pd mode): samples as ms, `(float)(max(0, v) * 1000 / sr)` (f64 product).
                    let x = Self::val(loc, v);
                    // Cycle 123 (sample clock): the samples themselves, `max(0, v)`.
                    self.pms[*delay as usize] = match self.sc {
                        Some(_) => pd_ms(x),
                        None => pd_ms((x.max(0.0) as f64 * 1000.0 / self.sr) as f32),
                    };
                    self.dsamp[*delay as usize] = samples_of(x)
                }
                // Cycle 74 (w1-fm10): a shared body, run to completion here with the dispatch's ts.
                QStmt::Call { proc, args } => {
                    let pr = &self.p.procs[*proc as usize];
                    let mut l2 = vec![0.0f32; pr.nlocals as usize];
                    for (i, a) in args.iter().enumerate() {
                        l2[i] = Self::val(loc, a);
                    }
                    self.walk(&pr.body, ts, pay, &mut l2);
                }
            }
        }
    }
}
