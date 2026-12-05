//! Cycle 125 (w2-pipebound, D2, B77): the pending bound of a delay in `-fcompat=libpd` / `pdlang` mode
//! (docs/DESIGN-control-runtime.md section 46, 35ea9b65:harness/evidence/pipebound-cycle125/RESULTS.md).
//!
//! Pd's `pipe` / `delay` keep any number of pending messages (`x_time.c`: `pipe` holds a list of `hang`s); the
//! run-time queue gives each `__delay` a fixed slot pool, so a pd-mode delay needs a PROVEN finite bound, not hvcc's
//! 8 slots (`HvControlDelay.c`). In pd modes (hvcc mode keeps the 8 slots; a delay no rule bounds by 8 there keeps
//! hvcc's own pool of 8 that drops silently when full, `QDelay::silent_cap`):
//!
//! 1. A delay's pool holds `max(8, bound)` slots, the bound proven by the same rules as in hvcc mode, accepted up to
//!    the pool cap ([`pd_delay_slots_max`]: [`PD_DELAY_SLOTS_MAX`] by default, `--max-pending-messages`); above it, or
//!    with no bound at all, the delay keeps a capped pool of the cap's slots that drops when full (`delay-pool-cap`),
//!    or, flushed, the patch is refused with [`QUEUE_PD_SLOTS_REFUSAL`].
//! 2. Rule I (section 41) and T4 (section 43) read a pd-mode period: Pd's `metro` / `delay` set their period in ms
//!    (`metro_ft1`, [`super::pdmetro`]), not in metro.pd's `max(1, B * sr / 1000)` samples. Only writes on a FEASIBLE
//!    path count ([`pd_writes`]: an `If` the interval facts decide walks one arm), and the period starts at the
//!    delay's creation ms `p0` (no target-0 write is needed).
//! 3. The phase split. `p0` of a bare `metro` is 1 ms, which alone makes any window bound useless. When every body that
//!    writes X's delay also writes the feeder's period on every feasible path (`coupled`), X's messages split in two:
//!    those sent while X still has its creation delay `x0` (pending only within `x0` of their send; the feeder's
//!    dispatches there are at least `min(p0, lo_w)` apart) and those sent later (pending within `hi_x` of their send;
//!    every dispatch after the feeder's first period write is at least `lo_w` after the one before it, because a
//!    dispatch re-arms with the period in force at that time and Pd's period inlets never reschedule). The bound is
//!    the sum of the two windows' bounds. Without the coupling one window uses `min(p0, lo_w)`.
//!
//! The window count ([`pd_dispatches`]): in libpd mode (exact Pd logical time) at most `floor(W / L) + 1` dispatches
//! at least L apart lie in a closed window of W ms; with pdlang mode's `sample-clock` rule every time is rounded by
//! at most one sample, so `floor((W r + 2) / (L r - 1)) + 1` at r = 8 samples / ms, which bounds every sr >= 8 kHz
//! (`QueuePlan::sr_floor`).

use super::{
    decide_cond, BinOp, HashMap, HashSet, Iv, QCond, QDelay, QStmt, QTarget, HV_DELAY_SLOTS, QE,
    QUEUE_PD_SLOTS_REFUSAL, QV, TIMED_SR_FLOOR_HZ,
};

/// Cycle 225 (w1-poly-loop-plan, B131 shape A step A1): REFUSES a plan body holding a [`QStmt::Loop`]. The pd-mode
/// pipe-bound walk assumes a finite branching body; a run-time-counted loop has no bounded dispatch count, so it
/// refuses (never treating the body as run once). Test-only: a real plan reaches the pipe bound only through Rule I /
/// Rule T / T4 in `bq_timing_bound`, on the copy of the plan in which the cells a loop writes are unknown
/// ([`super::bounds::loop_cells_unknown`]), and only when no loop body holds a timed statement.
#[cfg(test)]
pub(super) fn pipebound_loop_refusal(body: &[QStmt]) -> Option<String> {
    super::sim::body_has_loop(body).then(|| {
        super::sim::loop_analysis_refusal("pipe bound (the messages each `pipe` keeps pending)")
    })
}

/// The default largest pd-mode pool of one delay (`--max-pending-messages=<n>` sets it per build,
/// [`pd_delay_slots_max`]).
pub const PD_DELAY_SLOTS_MAX: u32 = 256;

/// The largest `--max-pending-messages` the driver accepts.
pub const PD_DELAY_SLOTS_FLAG_MAX: u32 = 4096;

/// The pd-mode counting walk's give-up point (`pend_walk_cap`) at the default pool cap: far above any accepted pool,
/// so that a timed bound plus one body's schedules is counted, not given up on ([`pend_walk_cap_pd`]).
pub(crate) const PEND_WALK_CAP_PD: u32 = 4096;

thread_local! {
    /// The pd-mode pool cap of the build running on this thread ([`with_max_pending_messages`]).
    static POOL_CAP: std::cell::Cell<u32> = const { std::cell::Cell::new(PD_DELAY_SLOTS_MAX) };
}

/// The largest pd-mode pool of one delay in the build running on this thread: what `--max-pending-messages` set
/// through [`with_max_pending_messages`], [`PD_DELAY_SLOTS_MAX`] outside one. A proven bound up to it sizes the
/// pool; a delay no rule bounds by it keeps a pool of exactly this many slots and drops when full
/// (`delay-pool-cap`).
pub(crate) fn pd_delay_slots_max() -> u32 {
    POOL_CAP.with(|c| c.get())
}

/// The pd-mode counting walk's give-up point for the build on this thread: [`PEND_WALK_CAP_PD`] up to a pool cap of
/// 256, then 16 times the cap (a cap of 4096 needs 65536: a timed bound of the cap plus one body's schedules on
/// TralfamadorianDelay passes 4096).
pub(crate) fn pend_walk_cap_pd() -> u32 {
    PEND_WALK_CAP_PD.max(pd_delay_slots_max().saturating_mul(16))
}

/// The pd-mode pending-bound refusal of the build on this thread: [`QUEUE_PD_SLOTS_REFUSAL`] after the pool cap in
/// force ([`pd_delay_slots_max`]).
pub(crate) fn queue_pd_slots_refusal() -> String {
    format!(
        "the run-time control queue cannot prove a bound of at most {} {}",
        pd_delay_slots_max(),
        QUEUE_PD_SLOTS_REFUSAL
    )
}

/// Run `f` with [`pd_delay_slots_max`] = `n`, then restore the previous value (on a panic too).
pub fn with_max_pending_messages<R>(n: u32, f: impl FnOnce() -> R) -> R {
    struct Restore(u32);
    impl Drop for Restore {
        fn drop(&mut self) {
            POOL_CAP.with(|c| c.set(self.0));
        }
    }
    let _restore = Restore(POOL_CAP.with(|c| c.replace(n)));
    f()
}

/// The slots of a delay's pool: hvcc's 8 in hvcc mode; in pd modes `max(8, bound)` (so every pool that fitted in 8
/// keeps its layout). A capped pool is sized apart (`bq_delay_bounds`: exactly the cap, below 8 too).
pub(crate) fn delay_slot_count(bound: u32, pd: bool) -> usize {
    if pd {
        (bound as usize).max(HV_DELAY_SLOTS)
    } else {
        HV_DELAY_SLOTS
    }
}

/// The first slot of delay `d`'s pool among all delays' slots (pools in delay order; `d == delays.len()` = the total).
pub fn delay_slot_base(delays: &[QDelay], d: usize) -> usize {
    delays[..d].iter().map(|x| x.slots as usize).sum()
}

/// One feasible write of a delay's delay: the target, the value's interval, whether in ms (else samples).
#[derive(Clone, Debug)]
pub(super) struct PdWrite {
    pub(super) target: usize,
    pub(super) iv: Iv,
    pub(super) ms: bool,
}

/// A comparison (`rt_binop`: 1.0 or 0.0) DECIDED by its operands' intervals, as the point 1 or 0; None when not a
/// comparison, not decided, or an operand may be NaN or has no value (then [`Iv::bin`]'s [0, 1] stands).
pub(super) fn cmp_iv(op: BinOp, a: &Iv, b: &Iv) -> Option<Iv> {
    if a.nan || b.nan || a.empty() || b.empty() {
        return None;
    }
    let t = match op {
        BinOp::Lt if a.hi < b.lo => true,
        BinOp::Lt if a.lo >= b.hi => false,
        BinOp::Lte if a.hi <= b.lo => true,
        BinOp::Lte if a.lo > b.hi => false,
        BinOp::Gt if a.lo > b.hi => true,
        BinOp::Gt if a.hi <= b.lo => false,
        BinOp::Gte if a.lo >= b.hi => true,
        BinOp::Gte if a.hi < b.lo => false,
        BinOp::Eq | BinOp::Neq if a.hi < b.lo || a.lo > b.hi => op == BinOp::Neq,
        _ => return None,
    };
    Some(Iv::k(if t { 1.0 } else { 0.0 }))
}

/// The path walk of [`pd_writes`]: `base` = the interval facts of the target's locals, refined by `over` (a local that
/// loaded a cell this body stored earlier on the path, or a binop of such locals) and `cellv` (those cells).
struct PdWalk<'a> {
    base: &'a HashMap<u32, Iv>,
    wild: &'a HashSet<u32>,
    over: HashMap<u32, Iv>,
    cellv: HashMap<u32, Iv>,
}

impl PdWalk<'_> {
    fn iv(&self, v: &QV) -> Iv {
        match v {
            QV::K(k) => Iv::k(*k),
            QV::L(l) => self
                .over
                .get(l)
                .or_else(|| self.base.get(l))
                .cloned()
                .unwrap_or(Iv::TOP),
        }
    }

    fn refined(&self, v: &QV) -> bool {
        matches!(v, QV::L(l) if self.over.contains_key(l))
    }

    fn decide(&self, c: &QCond) -> Option<bool> {
        let v = match c {
            QCond::BitsEq(v, _) | QCond::NonZero(v) | QCond::TabIn(v, _) => v,
        };
        let mut one = HashMap::new();
        if let QV::L(l) = v {
            one.insert(*l, self.iv(v));
        }
        decide_cond(c, &one)
    }

    /// Walks `body` from the path states `set`, pushing the feasible writes of delay `d` (into `od`) and of delay `x`
    /// (into `ox`); returns the path states at the end. A path state is 2 bits (1: `d` written, 2: `x` written);
    /// `set` is a bit set of the 4 states.
    #[allow(clippy::too_many_arguments)]
    fn walk(
        &mut self,
        body: &[QStmt],
        d: u32,
        x: u32,
        ti: usize,
        od: &mut Vec<PdWrite>,
        ox: &mut Vec<PdWrite>,
        mut set: u8,
    ) -> u8 {
        let mark = |set: u8, bit: u8| -> u8 {
            let mut r = 0u8;
            for s in 0..4u8 {
                if set & (1 << s) != 0 {
                    r |= 1 << (s | bit);
                }
            }
            r
        };
        for s in body {
            match s {
                QStmt::Let(l, QE::Load(c)) if !self.wild.contains(c) => {
                    if let Some(v) = self.cellv.get(c) {
                        self.over.insert(*l, *v);
                    }
                }
                QStmt::Let(l, QE::Bin(op, a, b)) => {
                    let (x, y) = (self.iv(a), self.iv(b));
                    if let Some(v) = cmp_iv(*op, &x, &y) {
                        self.over.insert(*l, v);
                    } else if self.refined(a) || self.refined(b) {
                        self.over.insert(*l, Iv::bin(*op, &x, &y));
                    }
                }
                QStmt::Store(c, v) => {
                    let v = self.iv(v);
                    self.cellv.insert(*c, v);
                }
                // A flushed body runs here and may store cells.
                QStmt::Flush(_) | QStmt::Call { .. } => self.cellv.clear(),
                QStmt::SetMs { delay, ms } if *delay == d || *delay == x => {
                    let w = PdWrite {
                        target: ti,
                        iv: self.iv(ms),
                        ms: true,
                    };
                    if *delay == d {
                        od.push(w.clone());
                        set = mark(set, 1);
                    }
                    if *delay == x {
                        ox.push(w);
                        set = mark(set, 2);
                    }
                }
                QStmt::SetSamples { delay, v } if *delay == d || *delay == x => {
                    let w = PdWrite {
                        target: ti,
                        iv: self.iv(v),
                        ms: false,
                    };
                    if *delay == d {
                        od.push(w.clone());
                        set = mark(set, 1);
                    }
                    if *delay == x {
                        ox.push(w);
                        set = mark(set, 2);
                    }
                }
                QStmt::If(c, a, b) => {
                    let dec = self.decide(c);
                    let saved = self.cellv.clone();
                    let mut arms: Vec<HashMap<u32, Iv>> = Vec::new();
                    let mut out = 0u8;
                    if dec != Some(false) {
                        out |= self.walk(a, d, x, ti, od, ox, set);
                        arms.push(std::mem::replace(&mut self.cellv, saved.clone()));
                    }
                    if dec != Some(true) {
                        out |= self.walk(b, d, x, ti, od, ox, set);
                        arms.push(std::mem::replace(&mut self.cellv, saved.clone()));
                    }
                    // A cell keeps a value after the If only if every walked arm leaves it one (joined).
                    let mut j = arms.first().cloned().unwrap_or(saved);
                    for o in arms.iter().skip(1) {
                        j = j
                            .into_iter()
                            .filter_map(|(c, v)| o.get(&c).map(|w| (c, v.join(w))))
                            .collect();
                    }
                    self.cellv = j;
                    set = out;
                }
                _ => {}
            }
        }
        set
    }
}

/// The feasible writes of two delays and the coupling of their writes (see [`pd_writes`]).
pub(super) struct PdWrites {
    /// Every FEASIBLE write of `d`, of `x`.
    pub(super) d: Vec<PdWrite>,
    pub(super) x: Vec<PdWrite>,
    /// No feasible path of any body writes `x` without writing `d`.
    pub(super) coupled: bool,
}

/// Every FEASIBLE write of delays `d` and `x` in every target (`loc` = the interval facts of each target's locals: an
/// `If` they decide walks one arm), and whether every feasible path that writes `x` also writes `d`.
pub(super) fn pd_writes(
    targets: &[QTarget],
    loc: &[HashMap<u32, Iv>],
    wild: &HashSet<u32>,
    d: u32,
    x: u32,
) -> PdWrites {
    let empty = HashMap::new();
    let (mut od, mut ox) = (Vec::new(), Vec::new());
    let mut coupled = true;
    for (ti, t) in targets.iter().enumerate() {
        let mut w = PdWalk {
            base: loc.get(ti).unwrap_or(&empty),
            wild,
            over: HashMap::new(),
            cellv: HashMap::new(),
        };
        let end = w.walk(&t.body, d, x, ti, &mut od, &mut ox, 1);
        // state 2 = `x` written, `d` not
        if end & (1 << 2) != 0 {
            coupled = false;
        }
    }
    PdWrites {
        d: od,
        x: ox,
        coupled,
    }
}

/// The most dispatches at least `l` ms apart in a closed window of `w` ms (see the module text); None if `l` gives no
/// spacing. `sclock`: pdlang mode's sample clock (the bound then holds for sr >= TIMED_SR_FLOOR_HZ).
pub(super) fn pd_dispatches(w: f64, l: f64, sclock: bool) -> Option<f64> {
    if !w.is_finite() || !l.is_finite() || l <= 0.0 {
        return None;
    }
    let w = w.max(0.0);
    let n = if sclock {
        let r = TIMED_SR_FLOOR_HZ / 1000.0;
        let den = l * r * (1.0 - 1e-6) - 1.0;
        if den <= 0.0 {
            return None;
        }
        ((w * r * (1.0 + 1e-6) + 2.0) / den).floor() + 1.0
    } else {
        // f32 ms widened to f64 Pd time: a relative margin far above the rounding.
        (w * (1.0 + 1e-6) / (l * (1.0 - 1e-6))).floor() + 1.0
    };
    if n.is_finite() && n <= 1048576.0 {
        Some(n)
    } else {
        None
    }
}

/// The pd-mode timing facts of X (fed through the dispatches of a delay P whose period spaces them): the dispatches
/// of P that can send a still-pending message of X, as a list of windows (each a count of P's dispatches; the
/// caller's per-dispatch arithmetic applies to each window and the results add up).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct PdWindows {
    pub(super) counts: Vec<f64>,
    /// X's writes are coupled to P's period writes (the phase split applies).
    pub(super) coupled: bool,
    /// P's smallest written period (ms; +inf = never written) and its creation ms.
    pub(super) lo_w: f64,
    pub(super) p0: f64,
    /// X's creation delay and its largest written delay (ms; -inf = never written).
    pub(super) x0: f64,
    pub(super) hi_xw: f64,
}

/// [`PdWindows`] of X (delay `x`) behind P (delay `p`), or Err(why).
pub(super) fn pd_windows(
    targets: &[QTarget],
    delays: &[QDelay],
    loc: &[HashMap<u32, Iv>],
    wild: &HashSet<u32>,
    x: u32,
    p: u32,
    sclock: bool,
) -> Result<PdWindows, String> {
    let (dp, dx) = (
        delays.get(p as usize).ok_or("no such delay")?,
        delays.get(x as usize).ok_or("no such delay")?,
    );
    if dp.unit != 1.0 || dx.unit != 1.0 {
        return Err("a clock with a creation time unit is not proven".into());
    }
    let (p0, x0) = (dp.init_ms as f64, dx.init_ms as f64);
    if !p0.is_finite() || p0 <= 0.0 || !x0.is_finite() {
        return Err(format!("creation ms: period {} ms, delay {} ms", p0, x0));
    }
    let ws = pd_writes(targets, loc, wild, p, x);
    let mut lo_w = f64::INFINITY;
    for w in &ws.d {
        if w.iv.empty() && !w.iv.nan {
            continue;
        }
        if !w.ms || w.iv.nan || !w.iv.lo.is_finite() || w.iv.lo <= 0.0 {
            return Err(format!(
                "d{}'s period write in t{}: {:?}",
                p, w.target, w.iv
            ));
        }
        lo_w = lo_w.min(w.iv.lo);
    }
    let mut hi_xw = f64::NEG_INFINITY;
    for w in &ws.x {
        if w.iv.empty() && !w.iv.nan {
            continue;
        }
        if !w.ms || w.iv.nan || !w.iv.hi.is_finite() {
            return Err(format!("d{}'s delay write in t{}: {:?}", x, w.target, w.iv));
        }
        hi_xw = hi_xw.max(w.iv.hi);
    }
    let coupled = ws.coupled;
    let fast = p0.min(lo_w);
    let none = |w: f64, l: f64| format!("no spacing: {} ms window, {} ms period", w, l);
    let counts = if coupled {
        let mut c = vec![pd_dispatches(x0, fast, sclock).ok_or_else(|| none(x0, fast))?];
        if hi_xw.is_finite() {
            c.push(pd_dispatches(hi_xw, lo_w, sclock).ok_or_else(|| none(hi_xw, lo_w))?);
        }
        c
    } else {
        let w = x0.max(hi_xw);
        vec![pd_dispatches(w, fast, sclock).ok_or_else(|| none(w, fast))?]
    };
    Ok(PdWindows {
        counts,
        coupled,
        lo_w,
        p0,
        x0,
        hi_xw,
    })
}
