//! Pending bounds: the metro-fed delay timing bound, exclusive gate pairs and the relational bound (Rule R).

use super::{
    rt_binop, BinOp, HashMap, HashSet, QCond, QDelay, QStmt, QTarget, HV_DELAY_SLOTS,
    PD_LINE_CELLS, QE, QV,
};
use crate::control::CellId;
use pdlang_front::diag;
use pdlang_front::diag::Diag;

#[cfg(test)]
#[path = "bounds_slot_tests.rs"]
mod bounds_slot_tests;

#[cfg(test)]
#[path = "loopcells_tests.rs"]
mod loopcells_tests;

#[cfg(test)]
#[path = "feedbound_tests.rs"]
mod feedbound_tests;

#[cfg(test)]
#[path = "bounds/extarm_tests.rs"]
mod extarm_tests;

// ---- a timing bound for a metro-fed delay -------
//
// DESIGN-control-runtime §14a. The counting proof above has no notion of time: a
// `pipe 2` behind a `metro 5` gains one pending message per tick in the abstraction
// and is refused although it never holds more than one. `timing_bound` proves a
// bound for ONE delay X from the period of the ONE delay M that feeds it:
//  (1) X is scheduled only by the loadbang body (target 0) and by M's own dispatch
//      bodies, and X's ms / samples are never written (its delay is
//      `hv_millisecondsToSamples(init_ms)` = trunc(max(0, x) * sr / 1000), constant);
//  (2) M is scheduled only by target 0 and by its own bodies (it re-arms itself) and
//      its samples are written only at the top level of target 0, last with a value
//      `v` for which the linear lower bounds below give v >= 1 and v >= alpha * sr
//      (metro.pd: `max 1` of `period * (samplerate / 1000)`), so after init every
//      re-arm uses the same Dm = (hv_uint32_t) v >= max(1, floor(alpha * sr)) and M's
//      dispatches s_1 < s_2 < ... are exactly Dm apart (s_1 is whatever target 0
//      scheduled, at most one: M's own bound is 1);
//  (3) no `flush` reaches X or M (no out-of-schedule dispatch).
// A message of X is pending at ts tau only if it was sent at some s in [tau - Dx, tau]
// (sent at s, due at s + Dx; a due one still queued on a tie counts). That window
// holds at most floor(Dx / Dm) + 1 of M's dispatches, and Dx / Dm < 2 x' / alpha for
// EVERY sr > 0 (x' = x / 1000: if alpha sr >= 1, Dx / Dm <= (x' / alpha) u / floor(u)
// with u = alpha sr, and u / floor(u) < 2; else Dm >= 1 and Dx <= x' sr < x' / alpha).
// So pending(X) <= c0 + c * (max(0, ceil(2 x' / alpha) - 1) + 1), c0 / c = the most
// `Sched(X)` on one path of target 0 / of one M body (`if` = the larger arm). f32
// rounding of the period computation is covered by a 1e-5 relative margin.

/// The most `Sched` on delay `x` along one path of `body` (no flush recursion).
pub(super) fn sched_count(body: &[QStmt], x: u32) -> u32 {
    let mut n = 0u32;
    for s in body {
        match s {
            QStmt::Sched { delay, .. } if *delay == x => n += 1,
            QStmt::If(_, a, b) => n += sched_count(a, x).max(sched_count(b, x)),
            // What an external's outlets reach runs inside the call, once per outlet at most.
            QStmt::ExtCall { arms, .. } => {
                n += arms.iter().map(|a| sched_count(&a.body, x)).sum::<u32>()
            }
            _ => {}
        }
    }
    n
}

// ---- a bound from a finite feed -------
//
// The counting walk lets every body run any number of times, each from every delay's bound, so a delay fed from
// other delays' bodies gains one pending message per round although each feeder may run only once (a `pipe` fed by
// loadbang-started `del`s). `feed_total_bound` bounds a delay by the messages ever scheduled on it in a whole run:
// target 0 (the loadbang body) runs once, a host, `env~` or GUI target any number of times, and a delay's target
// once per message scheduled to it. A message pending at some time was scheduled before it, so the delay's pending
// count is at most that total. A flush or a clear only ends a pending message early (each runs its target at most
// once, on time or flushed), so neither adds runs. The total is finite when no delay target reaches itself through
// the targets that schedule it (a self-rearming `del`, a metro) and no schedule on the chain sits in a loop or a
// procedure (a run-time count of runs).

/// The most `Sched`s for which `hit(delay, target)` holds along one run of `body` (`if` = the larger arm, each of an
/// external's arms once); `None` when one sits in a [`QStmt::Loop`] or a [`QStmt::Reentrant`] body.
fn one_run_scheds(body: &[QStmt], hit: &dyn Fn(u32, u32) -> bool) -> Option<u64> {
    let mut n = 0u64;
    for s in body {
        n += match s {
            QStmt::Sched { delay, target, .. } => u64::from(hit(*delay, *target)),
            QStmt::If(_, a, b) => one_run_scheds(a, hit)?.max(one_run_scheds(b, hit)?),
            QStmt::ExtCall { arms, .. } => {
                let mut k = 0u64;
                for a in arms {
                    k += one_run_scheds(&a.body, hit)?;
                }
                k
            }
            QStmt::Loop { body, .. } | QStmt::Reentrant { body, .. } => {
                if one_run_scheds(body, hit)? > 0 {
                    return None;
                }
                0
            }
            _ => 0,
        };
    }
    Some(n)
}

/// The most runs of each target in a whole run (the section above), `None` for a target that may run any number of
/// times.
fn target_runs(targets: &[QTarget]) -> Vec<Option<u64>> {
    /// Past this many runs of one target the total is not used (a pool that large is refused anyway).
    const RUNS_MAX: u64 = 1 << 20;
    fn runs(
        targets: &[QTarget],
        t: usize,
        memo: &mut [Option<Option<u64>>],
        open: &mut [bool],
    ) -> Option<u64> {
        if let Some(r) = memo[t] {
            return r;
        }
        if open[t] {
            return None;
        }
        let tg = &targets[t];
        let base = if t == 0 {
            1
        } else if tg.delay.is_some() && tg.host.is_none() && tg.env.is_none() && tg.gui_in.is_none()
        {
            0
        } else {
            memo[t] = Some(None);
            return None;
        };
        open[t] = true;
        let mut r: Option<u64> = Some(base);
        for (s, ts) in targets.iter().enumerate() {
            r = match (r, one_run_scheds(&ts.body, &|_, x| x as usize == t)) {
                (Some(r), Some(0)) => Some(r),
                (Some(r), Some(k)) => runs(targets, s, memo, open)
                    .and_then(|rs| rs.checked_mul(k))
                    .and_then(|v| r.checked_add(v))
                    .filter(|v| *v <= RUNS_MAX),
                _ => None,
            };
            if r.is_none() {
                break;
            }
        }
        open[t] = false;
        memo[t] = Some(r);
        r
    }
    let mut memo = vec![None; targets.len()];
    let mut open = vec![false; targets.len()];
    (0..targets.len())
        .map(|t| runs(targets, t, &mut memo, &mut open))
        .collect()
}

/// The most messages ever scheduled on delay `d` in a whole run, when that is finite (the section above): a bound
/// on `d`'s pending count that holds whatever the timing, for a flushed delay too.
pub(super) fn feed_total_bound(targets: &[QTarget], d: u32) -> Option<u32> {
    let runs = target_runs(targets);
    let mut total = 0u64;
    for (s, ts) in targets.iter().enumerate() {
        let k = one_run_scheds(&ts.body, &|x, _| x == d)?;
        if k > 0 {
            total = total.checked_add(runs[s]?.checked_mul(k)?)?;
        }
    }
    u32::try_from(total).ok()
}

// ---- a bound from a finite feed and one periodic feeder -------
//
// A delay `d` fed both by bodies that run a fixed number of times (target 0, a loadbang-started `del`) and by a
// periodic source (a `metro`, a `del` that re-arms itself) has an unbounded feed total, and the timing rules refuse
// it because a body other than the loadbang body and the periodic delay's own schedules on it. Every message pending
// on `d` was scheduled by one of the two kinds of feeder, so `d`'s pending count is at most the sum of
//  - the FINITE part: the messages the finitely-run feeders ever schedule on `d` (as `feed_total_bound` counts them),
//    whatever the timing, and
//  - the PERIODIC part: the messages the other feeders' schedules keep pending, which a timing rule bounds on a copy
//    of the plan holding only those schedules on `d` ([`split_feed`]: every `Sched(d)` of a finitely-run body
//    removed).
// The copy differs from the plan only in those statements, which add messages of `d` and change nothing a timing
// rule reads about the periodic feeder (its schedules, clears and period, and the cells): the bodies of `d`'s
// targets stay in the copy, and the rules take their effects from every body whenever it runs. So the periodic
// messages of the plan obey the bound the rule proves on the copy. A flush of `d` only ends pending messages early:
// the rule is read on the copy without its flushes (`build_queue.rs` `flush_dropped`, which also checks that the
// bodies a flush runs early never schedule on, flush or set the period of `d` or of the periodic feeder), and the
// finite total holds whatever the timing. Two periodic feeders are refused by the rules themselves (each bounds a
// delay fed by one delay), and a sum above 8 by the flush walk (`bq_delay_bounds`).

/// The two parts of `d`'s feed (the section above): the messages the finitely-run targets ever schedule on `d`, and
/// the plan with every `Sched(d)` of those targets removed, for a timing rule's bound on what the other targets keep
/// pending. The rule: `d`'s pending count is at most the first plus that timing bound. `None` when no target of either kind schedules on `d`, or when a finitely-run
/// target's `Sched(d)` sits in an external's arm (where this does not remove it).
pub(super) fn split_feed(targets: &[QTarget], d: u32) -> Option<(u32, Vec<QTarget>)> {
    fn strip(body: &[QStmt], d: u32) -> Option<Vec<QStmt>> {
        body.iter()
            .filter(|s| !matches!(s, QStmt::Sched { delay, .. } if *delay == d))
            .map(|s| match s {
                QStmt::If(c, a, b) => Some(QStmt::If(c.clone(), strip(a, d)?, strip(b, d)?)),
                QStmt::ExtCall { arms, .. } if arms.iter().any(|a| sched_count(&a.body, d) > 0) => {
                    None
                }
                s => Some(s.clone()),
            })
            .collect()
    }
    let runs = target_runs(targets);
    let mut finite = 0u64;
    let mut periodic = false;
    let mut out = targets.to_vec();
    for (s, ts) in targets.iter().enumerate() {
        let k = one_run_scheds(&ts.body, &|x, _| x == d)?;
        if k == 0 {
            continue;
        }
        match runs[s] {
            Some(r) => {
                finite = finite.checked_add(r.checked_mul(k)?)?;
                out[s].body = strip(&ts.body, d)?;
            }
            None => periodic = true,
        }
    }
    (periodic && finite > 0).then_some((u32::try_from(finite).ok()?, out))
}

/// REFUSES a plan body holding a [`QStmt::Loop`] whose body (through `If` arms and nested loops) may leave more
/// pending deliveries the more times it runs ([`loop_body_queues`]). The pending-slot fixed point
/// ([`super::build_queue::bq_finish`], `pend_walk_cap`) counts `Sched`s per delay and a run-time trip count has no
/// finite bound, so a loop body is accepted only when every iteration ends with at most one message of each delay
/// it schedules pending, whatever was pending before: the **one-slot rule**. Then any number of iterations leaves
/// what one iteration leaves (or, run zero times, what was there), and one walk of the body bounds them all. A
/// procedure's body ([`QStmt::Reentrant`]) is also accepted when it is inside the rule read from where it is
/// entered ([`reentrant_body_one_slot`]).
pub(super) fn bounds_loop_refusal(body: &[QStmt]) -> Option<Diag> {
    /// Does some loop or procedure in `body` (through `If` arms, nested loops and external arms) fall outside the
    /// rule?
    fn bad(body: &[QStmt]) -> bool {
        body.iter().any(|s| match s {
            QStmt::Loop { body: b, .. } => loop_body_queues(b) || bad(b),
            QStmt::Reentrant { body: b, .. } => {
                (loop_body_queues(b) && !reentrant_body_one_slot(b)) || bad(b)
            }
            QStmt::If(_, a, b) => bad(a) || bad(b),
            QStmt::ExtCall { arms, .. } => arms.iter().any(|a| bad(&a.body)),
            _ => false,
        })
    }
    bad(body).then(|| {
        super::sim::loop_analysis_refusal(
            "pending-slot bound (how many messages each delay keeps pending)",
        )
    })
}

/// Does some arm of an [`QStmt::ExtCall`] in `body` (through `If` arms, loops and nested arms) have a body for which `f`
/// holds?
pub(super) fn any_ext_arm(body: &[QStmt], f: &dyn Fn(&[QStmt]) -> bool) -> bool {
    body.iter().any(|s| match s {
        QStmt::ExtCall { arms, .. } => arms.iter().any(|a| f(&a.body) || any_ext_arm(&a.body, f)),
        QStmt::Loop { body: b, .. } | QStmt::Reentrant { body: b, .. } => any_ext_arm(b, f),
        QStmt::If(_, a, b) => any_ext_arm(a, f) || any_ext_arm(b, f),
        _ => false,
    })
}

/// Is `body`, run as a loop body any number of times, outside the one-slot rule ([`bounds_loop_refusal`])?
///
/// Accepted, with the synchronous statements (lets, stores, prints, host sends, branches, the `Recur`):
/// - a `Sched(d)` preceded on its path, in the same iteration, by a `Clear(d)` with no other `Sched(d)` between
///   ([`slot_walk`]): a `delay` / `metro` re-arm (Pd's `clock_delay` unsets the clock first; hvcc's `delay.pd` and
///   pdlang's templates send `clear` before the bang), or a pd-mode `line`'s grain tick ([`super::qsim::QSim`]'s
///   `pd_line_arm`). Its slot holds at most one message after the iteration;
/// - a `Clear(d)`, and `SetMs` / `SetSamples` (a delay's period register: no message is added);
/// - the cell-only timing statements: `LineSet` / `LineStop` on a control `line~` (the ramp is replaced),
///   `PdTimerSet`, and a pd-mode `line`'s `PdLineRamp` / `PdLineInv` / `PdLineStop` (its tick is the `Clear` +
///   `Sched` above).
///
/// Refused: a `Sched` no `Clear` of its delay covers (a `pipe`, or a raw `__delay`: one more message per iteration),
/// a `Flush` (it dispatches every pending message from inside the loop), a `Call` and an `ExtCall` (bodies this rule
/// does not walk). How the timing rules read the cells a loop writes: [`loop_cells_unknown`].
fn loop_body_queues(body: &[QStmt]) -> bool {
    if bad_stmt(body) {
        return true;
    }
    let mut ds = Vec::new();
    scheds(body, &mut ds);
    ds.into_iter().any(|d| slot_walk(body, d, false).is_none())
}

/// Does `body` (through `If` arms, loops and procedures) hold a statement the one-slot rule refuses whatever came
/// before it: a `Flush`, a `Call` or an `ExtCall` ([`loop_body_queues`])?
fn bad_stmt(body: &[QStmt]) -> bool {
    body.iter().any(|s| match s {
        QStmt::If(_, a, b) => bad_stmt(a) || bad_stmt(b),
        QStmt::Loop { body, .. } | QStmt::Reentrant { body, .. } => bad_stmt(body),
        QStmt::Flush(_) | QStmt::Call { .. } | QStmt::ExtCall { .. } => true,
        QStmt::Let(..)
        | QStmt::Store(..)
        | QStmt::StoreAt { .. }
        | QStmt::Fill { .. }
        | QStmt::Normalize { .. }
        | QStmt::SetBits { .. }
        | QStmt::PdSeed { .. }
        | QStmt::HvPhase { .. }
        | QStmt::SetInc { .. }
        | QStmt::Print { .. }
        | QStmt::HostSend { .. }
        | QStmt::PdVline { .. }
        | QStmt::Recur(_)
        | QStmt::CallSelf { .. }
        | QStmt::Sched { .. }
        | QStmt::Clear(_)
        | QStmt::SetMs { .. }
        | QStmt::SetSamples { .. }
        | QStmt::LineSet { .. }
        | QStmt::LineStop(_)
        | QStmt::PdTimerSet(_)
        | QStmt::PdLineRamp { .. }
        | QStmt::PdLineInv(_)
        | QStmt::PdLineStop(_) => false,
    })
}

/// The delays `body` (through `If` arms, loops and procedures) schedules on, each once.
fn scheds(body: &[QStmt], out: &mut Vec<u32>) {
    for s in body {
        match s {
            QStmt::Sched { delay, .. } if !out.contains(delay) => out.push(*delay),
            QStmt::If(_, a, b) => {
                scheds(a, out);
                scheds(b, out);
            }
            QStmt::Loop { body, .. } | QStmt::Reentrant { body, .. } => scheds(body, out),
            _ => {}
        }
    }
}

/// Is the body of a procedure ([`QStmt::Reentrant`]) inside the one-slot rule, read from where it is entered
/// ([`entry_walk`])? Its first run is entered from the code before it, and a `Sched(d)` it makes before any
/// `Clear(d)` adds one message to what that code left pending, as the same statement outside a procedure does (the
/// pending-slot walk, `qsim::pend_walk_cap`, counts it there). Each nested run (a `CallSelf`) must then be entered
/// with nothing of `d` pending (a `Clear(d)` and no `Sched(d)` since): it leaves at most one message, and no `Sched(d)`
/// may follow it uncovered. hvcc's `metro.pd` is such a header: its `[t a a]` schedules the next tick before it
/// outputs, and the tick's chain re-enters it through the metro's `clear` (`[pd lark]`'s restart).
fn reentrant_body_one_slot(body: &[QStmt]) -> bool {
    if bad_stmt(body) {
        return false;
    }
    let mut ds = Vec::new();
    scheds(body, &mut ds);
    ds.into_iter().all(|d| {
        slot_walk(body, d, false).is_some() || entry_walk(body, d, SlotSt::Entry).is_some()
    })
}

/// The state of one delay's slot along an [`entry_walk`]: ordered, a join is the larger.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum SlotSt {
    /// Nothing of the delay is pending (a `Clear` and no `Sched` since).
    Clear,
    /// What the code before the procedure left pending, nothing added since.
    Entry,
    /// One message more than at a `Clear` or at the entry, or what a nested run left: no `Sched` may follow uncovered.
    Added,
}

/// The walk of [`reentrant_body_one_slot`] for delay `d` from `st`: the state at the end, or `None` when a `Sched(d)`
/// follows an `Added` state, a `CallSelf` is reached with something of `d` possibly pending, or the body holds a
/// statement the one-slot rule refuses. A nested loop or procedure runs zero or more times: walked to a fixed point.
fn entry_walk(body: &[QStmt], d: u32, mut st: SlotSt) -> Option<SlotSt> {
    for s in body {
        match s {
            QStmt::Clear(e) if *e == d => st = SlotSt::Clear,
            QStmt::Sched { delay, .. } if *delay == d => {
                if st == SlotSt::Added {
                    return None;
                }
                st = SlotSt::Added;
            }
            QStmt::If(_, a, b) => st = entry_walk(a, d, st)?.max(entry_walk(b, d, st)?),
            QStmt::Loop { body, .. } | QStmt::Reentrant { body, .. } => loop {
                let j = st.max(entry_walk(body, d, st)?);
                if j == st {
                    break;
                }
                st = j;
            },
            QStmt::CallSelf { .. } => {
                if st != SlotSt::Clear {
                    return None;
                }
                st = SlotSt::Added;
            }
            QStmt::Flush(_) | QStmt::Call { .. } | QStmt::ExtCall { .. } => return None,
            _ => {}
        }
    }
    Some(st)
}

/// The one-slot walk of delay `d` over `body`: is every `Sched(d)` preceded on its path by a `Clear(d)` with no
/// `Sched(d)` between? `clear` = nothing of `d` is pending since the last `Clear(d)` at the start. Returns the state
/// at the end (`true`: clear on every path), or `None` if some `Sched(d)` is not covered. A nested `Loop` runs zero or
/// more times: its first iteration starts in the state before it, each later one in the state the previous one left,
/// so its body is walked from the state before it and, unless that is clear and stays clear, again from not clear;
/// after it the state is clear only if it was clear before and its body ends clear.
pub(super) fn slot_walk(body: &[QStmt], d: u32, mut clear: bool) -> Option<bool> {
    for s in body {
        match s {
            QStmt::Clear(e) if *e == d => clear = true,
            QStmt::Sched { delay, .. } if *delay == d => {
                if !clear {
                    return None;
                }
                clear = false;
            }
            QStmt::If(_, a, b) => {
                let ca = slot_walk(a, d, clear)?;
                let cb = slot_walk(b, d, clear)?;
                clear = ca && cb;
            }
            // A procedure's body runs once from here and, nested at each `CallSelf`, from whatever its caller left.
            QStmt::Loop { body, .. } | QStmt::Reentrant { body, .. } => {
                let once = slot_walk(body, d, clear)?;
                if !(clear && once) {
                    slot_walk(body, d, false)?;
                }
                clear = clear && once;
            }
            // A nested run may leave a message of `d` pending.
            QStmt::CallSelf { .. } => clear = false,
            QStmt::Flush(_) | QStmt::Call { .. } | QStmt::ExtCall { .. } => return None,
            _ => {}
        }
    }
    Some(clear)
}

// ---- The timing rules over a plan whose loops write cells (docs/DESIGN-control-runtime.md section 100.3, shape E) ----
//
// The timing rules ([`super::build_queue`]'s `bq_timing_bound`: [`timing_bound`], [`timing_bound_rel`], Rule I
// `range.rs`, Rule T `rule_t.rs`, T4 `t4.rs`, with `pipebound.rs`'s windows) and Rule I's interval facts read by the
// pd-mode `makefilename` domains walk each flat body's lets, stores and schedules, and step over a [`QStmt::Loop`]: a
// cell a loop body writes takes a new value each time round, a run-time number of times, which their facts miss. So
// the rules are run on a copy of the plan in which every read of such a cell is UNKNOWN ([`loop_cells_unknown`]):
// each `Let` whose expression reads one becomes a load of a cell past the plan's cells, which the caller adds to the
// externally written cells (`ext`), so every rule reads it as any value at any time. A bound proven on that copy
// holds whatever the loops wrote: the rules derive nothing from those cells, and a loop writes no other cell. A
// delay only the plan with the loops stepped over bounds has a rule that reads such a cell, and is refused by name
// ([`LOOP_CELL_REFUSAL`]). A loop whose body holds a timed statement ([`LoopWrites::timed`]) changes what the rules
// count (a schedule, a period, a ramp), not only cells, so a plan holding one is not reasoned over at all.

/// The cells the loops of a plan write ([`loop_writes`]).
#[derive(Debug, Default)]
pub(super) struct LoopWrites {
    /// Per outermost [`QStmt::Loop`] (in walk order, nested loops in their outer one's): the cells its body writes,
    /// sorted and without repeats.
    pub(super) loops: Vec<Vec<u32>>,
    /// Does some loop body hold a timed statement ([`body_writes`]'s list)?
    pub(super) timed: bool,
}

impl LoopWrites {
    /// Every cell some loop writes.
    pub(super) fn cells(&self) -> HashSet<u32> {
        self.loops.iter().flatten().copied().collect()
    }
}

/// The cells each loop of `targets`' flat bodies writes, and whether a loop body holds a timed statement.
pub(super) fn loop_writes(targets: &[QTarget]) -> LoopWrites {
    fn walk(body: &[QStmt], lw: &mut LoopWrites) {
        for s in body {
            match s {
                QStmt::Loop { body, .. } | QStmt::Reentrant { body, .. } => {
                    let mut cells = Vec::new();
                    body_writes(body, &mut cells, &mut lw.timed);
                    cells.sort_unstable();
                    cells.dedup();
                    lw.loops.push(cells);
                }
                QStmt::If(_, a, b) => {
                    walk(a, lw);
                    walk(b, lw);
                }
                QStmt::ExtCall { arms, .. } => arms.iter().for_each(|a| walk(&a.body, lw)),
                _ => {}
            }
        }
    }
    let mut lw = LoopWrites::default();
    for t in targets {
        walk(&t.body, &mut lw);
    }
    lw
}

/// The cells `body` (through `If` arms and nested loops) writes, into `out`: a `Store`, `StoreAt` / `Fill` (the
/// table's whole span), `SetBits`, `PdSeed`, `HvPhase` and `SetInc` target, and the state cell a `random` draw
/// (`QE::Rand`, `QE::PdRand`, `QE::PdArrRand`) advances. `timed` is set by a statement the timing rules count
/// beyond its cells: `Sched`, `Clear`, `Flush`, `SetMs`, `SetSamples`, a control `line~`'s `LineSet` / `LineStop`,
/// `PdTimerSet`, a pd-mode `line`'s `PdLineRamp` / `PdLineInv` / `PdLineStop`, `PdVline`, `Call` and `ExtCall`.
fn body_writes(body: &[QStmt], out: &mut Vec<u32>, timed: &mut bool) {
    for s in body {
        match s {
            QStmt::Store(c, _)
            | QStmt::SetBits { cell: c, .. }
            | QStmt::PdSeed { cell: c, .. }
            | QStmt::HvPhase { cell: c, .. }
            | QStmt::SetInc { cell: c, .. } => out.push((*c).untyped()),
            QStmt::StoreAt { base, len, .. }
            | QStmt::Fill { base, len, .. }
            | QStmt::Normalize { base, len, .. } => {
                out.extend((*base).untyped()..(base.untyped() + len))
            }
            QStmt::Let(_, QE::Rand(c) | QE::PdRand(c) | QE::PdArrRand(c)) => {
                out.push((*c).untyped())
            }
            QStmt::Let(..)
            | QStmt::Print { .. }
            | QStmt::HostSend { .. }
            | QStmt::Recur(_)
            | QStmt::CallSelf { .. } => {}
            QStmt::If(_, a, b) => {
                body_writes(a, out, timed);
                body_writes(b, out, timed);
            }
            QStmt::Loop { body, .. } | QStmt::Reentrant { body, .. } => {
                body_writes(body, out, timed)
            }
            QStmt::Sched { .. }
            | QStmt::Clear(_)
            | QStmt::Flush(_)
            | QStmt::SetMs { .. }
            | QStmt::SetSamples { .. }
            | QStmt::LineSet { .. }
            | QStmt::LineStop(_)
            | QStmt::PdTimerSet(_)
            | QStmt::PdLineRamp { .. }
            | QStmt::PdLineInv(_)
            | QStmt::PdLineStop(_)
            | QStmt::PdVline { .. }
            | QStmt::Call { .. }
            | QStmt::ExtCall { .. } => *timed = true,
        }
    }
}

/// Does `e` read one of the cells `w`? A block whose extent the expression does not state (a `vsnapshot~`'s, a pd-mode
/// `line`'s, a table of run-time length) counts as every cell from its first.
fn qe_reads(e: &QE, w: &HashSet<u32>) -> bool {
    let span = |base: u32, len: u32| {
        w.iter()
            .any(|c| (base..base.saturating_add(len)).contains(c))
    };
    let from = |base: u32| w.iter().any(|c| *c >= base);
    match e {
        QE::Load(c) | QE::Rand(c) | QE::PdArrRand(c) => w.contains(&c.untyped()),
        QE::PdRand(c) | QE::PdTimer(c) => span((*c).untyped(), 2),
        QE::PdLineVal(c) | QE::PdLineDone(c) | QE::PdLineGo(c) => {
            span((*c).untyped(), PD_LINE_CELLS)
        }
        QE::PdVSnap(c) => from((*c).untyped()),
        QE::CellAt(base, len, _)
        | QE::CellRange(_, base, len, _, _)
        | QE::Cell4(base, len, _)
        | QE::CellQuant(base, len, _, _, _) => span((*base).untyped(), *len),
        QE::CellAtL(base, _, _) | QE::CellRangeL(_, base, _, _, _) | QE::Cell4L(base, _, _) => {
            from((*base).untyped())
        }
        QE::Bin(..)
        | QE::Sr
        | QE::Now
        | QE::Pay(_)
        | QE::Floor(_)
        | QE::Ceil(_)
        | QE::Un(..)
        | QE::TabRead(..)
        | QE::Expr(..)
        | QE::PdExpr(..)
        | QE::PdIdx(..)
        | QE::PdTab4(..) => false,
    }
}

/// `targets` with every read of a cell of `w` unknown: each `Let` whose expression reads one ([`qe_reads`]) loads
/// cell `fresh` instead (a cell past the plan's cells, which the caller marks externally written), and each loop's
/// carried locals are loaded from it after the loop (a `Recur` rebinds them). The copy is only read by the timing
/// rules, never lowered.
pub(super) fn loop_cells_unknown(
    targets: &[QTarget],
    w: &HashSet<u32>,
    fresh: u32,
) -> Vec<QTarget> {
    fn body(b: &[QStmt], w: &HashSet<u32>, fresh: u32) -> Vec<QStmt> {
        let mut out = Vec::with_capacity(b.len());
        for s in b {
            match s {
                QStmt::Let(l, e) if qe_reads(e, w) => {
                    out.push(QStmt::Let(*l, QE::Load(CellId::from_untyped(fresh))))
                }
                QStmt::If(c, x, y) => {
                    out.push(QStmt::If(c.clone(), body(x, w, fresh), body(y, w, fresh)))
                }
                QStmt::Loop { carried, body: lb } => {
                    out.push(QStmt::Loop {
                        carried: carried.clone(),
                        body: body(lb, w, fresh),
                    });
                    out.extend(
                        carried
                            .iter()
                            .map(|l| QStmt::Let(*l, QE::Load(CellId::from_untyped(fresh)))),
                    );
                }
                QStmt::Reentrant { params, body: rb } => out.push(QStmt::Reentrant {
                    params: params.clone(),
                    body: body(rb, w, fresh),
                }),
                QStmt::ExtCall {
                    inst,
                    method,
                    args,
                    syms,
                    arms,
                } => out.push(QStmt::ExtCall {
                    inst: *inst,
                    method: *method,
                    args: args.clone(),
                    syms: syms.clone(),
                    arms: arms
                        .iter()
                        .map(|a| super::QExtArm {
                            body: body(&a.body, w, fresh),
                            ..a.clone()
                        })
                        .collect(),
                }),
                s => out.push(s.clone()),
            }
        }
        out
    }
    targets
        .iter()
        .map(|t| QTarget {
            body: body(&t.body, w, fresh),
            ..t.clone()
        })
        .collect()
}

/// REFUSES Rule I's interval facts or the timing rules (`analysis` names the reader) for a plan in which a C
/// external's outlet reaches a statement that writes a state cell or enqueues (an [`QStmt::ExtCall`] arm): the facts
/// read a body's stores and schedules, and the rules do not walk the arms.
pub(super) fn ext_arm_refusal(targets: &[QTarget], analysis: &str) -> Option<Diag> {
    let writes = |b: &[QStmt]| {
        let (mut cells, mut timed) = (Vec::new(), false);
        body_writes(b, &mut cells, &mut timed);
        timed || !cells.is_empty()
    };
    targets
        .iter()
        .any(|t| any_ext_arm(&t.body, &writes))
        .then(|| {
            diag!(
                "control: a C external's outlet that reaches a statement writing a state cell or enqueuing a message \
                 is not read by the {} (the arms of the external's call are not walked)",
                analysis
            )
        })
}

/// What the outlet arms of the C externals' calls in `targets` do, for Rule I's interval facts: the cells they write
/// (through `If` arms, loops and nested calls' arms; [`body_writes`]' cells, which the caller makes unknown to the
/// facts, as the externally written cells are), and the instance ([`QStmt::ExtCall::inst`]) whose arm holds a
/// statement the timing rules count beyond its cells (a `Sched`, a `Clear`, a line's ramp, ...: [`body_writes`]'
/// `timed`), the first such in plan order, if any: the facts join each schedule's payload into its target, and an
/// arm's are not read.
pub(super) fn ext_arm_effects(targets: &[QTarget]) -> (Vec<u32>, Option<u32>) {
    fn walk(b: &[QStmt], inst: Option<u32>, cells: &mut Vec<u32>, timed: &mut Option<u32>) {
        for s in b {
            match s {
                QStmt::ExtCall { inst: i, arms, .. } => {
                    for a in arms {
                        walk(&a.body, Some(*i), cells, timed);
                    }
                }
                QStmt::If(_, x, y) => {
                    walk(x, inst, cells, timed);
                    walk(y, inst, cells, timed);
                }
                QStmt::Loop { body, .. } | QStmt::Reentrant { body, .. } => {
                    walk(body, inst, cells, timed)
                }
                s => {
                    if let Some(i) = inst {
                        let mut t = false;
                        body_writes(std::slice::from_ref(s), cells, &mut t);
                        if t && timed.is_none() {
                            *timed = Some(i);
                        }
                    }
                }
            }
        }
    }
    let (mut cells, mut timed) = (Vec::new(), None);
    for t in targets {
        walk(&t.body, None, &mut cells, &mut timed);
    }
    cells.sort_unstable();
    cells.dedup();
    (cells, timed)
}

/// The first table `TabRead` in an outlet arm of a C external's call in `targets` (through `If` arms, loops and
/// nested arms) for which `probe` holds, with the box `probe` gives for it.
pub(super) fn ext_arm_tab_read(
    targets: &[QTarget],
    probe: &dyn Fn(u32) -> Option<usize>,
) -> Option<usize> {
    fn find(b: &[QStmt], arm: bool, probe: &dyn Fn(u32) -> Option<usize>) -> Option<usize> {
        b.iter().find_map(|s| match s {
            QStmt::Let(_, QE::TabRead(t, _)) if arm => probe(*t),
            QStmt::ExtCall { arms, .. } => arms.iter().find_map(|a| find(&a.body, true, probe)),
            QStmt::If(_, x, y) => find(x, arm, probe).or_else(|| find(y, arm, probe)),
            QStmt::Loop { body, .. } | QStmt::Reentrant { body, .. } => find(body, arm, probe),
            _ => None,
        })
    }
    targets.iter().find_map(|t| find(&t.body, false, probe))
}

/// The refusal of a box whose run-time input (a `makefilename`'s, a nameless `send` or `value`'s name, an ELSE
/// `receiver`'s) a C external's outlet reaches, after the box (`{}`: Rule I's analysis of the names).
pub(super) const EXT_ARM_NAME_REFUSAL: &str =
    "a C external's outlet reaches this box's input, whose values the {} does not bound \
     (the values an external sends are not read there)";

/// The refusal of a C external's box whose outlet reaches a statement enqueuing a message, after the box (`{}`: Rule
/// I's analysis of the names).
pub(super) const EXT_ARM_TIMED_REFUSAL: &str =
    "this C external's outlet reaches a statement enqueuing a message (a delay, pipe, metro or line it feeds), \
     which the {} does not follow";

/// The timing rules' name in [`ext_arm_refusal`] and in the refusal of a plan whose loop body holds a timed statement.
pub(super) const TIMING_RULES: &str =
    "timing rules (the bounds on the messages each delay, pipe and metro keeps pending)";

/// The refusal of a delay whose timing rule reads a cell a loop writes, after the box owning the cell (`{}`: the
/// delay's box and node, as `` `pipe 35` (node 19) ``).
pub(super) const LOOP_CELL_REFUSAL: &str =
    "a counted loop changes this box's state each time round, and the time \
     of the messages {} keeps pending depends on it, which pdlang cannot bound";

/// [`LOOP_CELL_REFUSAL`] after the delay's box when no box owns the cell (a table's points).
pub(super) const LOOP_TABLE_REFUSAL: &str =
    "the time of the messages this box keeps pending depends on a table or \
     state that a counted loop changes each time round, which pdlang cannot bound";

/// Every statement of `body`, If arms included, with whether it is at top level.
pub(super) fn walk_stmts<'a>(body: &'a [QStmt], top: bool, out: &mut Vec<(&'a QStmt, bool)>) {
    for s in body {
        out.push((s, top));
        if let QStmt::If(_, a, b) = s {
            walk_stmts(a, false, out);
            walk_stmts(b, false, out);
        }
        if let QStmt::ExtCall { arms, .. } = s {
            for a in arms {
                walk_stmts(&a.body, false, out);
            }
        }
    }
}

/// Linear lower bounds `a * sr + b` (each one holds) of every local and cell, by
/// a forward pass over the TOP level of `body` (cells start at `cells`; a cell stored
/// inside an `if` arm, or a value not linear in sr, has no bound). Returns the bounds
/// of `v` at the LAST top-level `SetSamples` on delay `m`.
///
/// A value is EXACT (an f32 computed from constants and init-time cells: `Exact`) or
/// only BOUNDED below (`Lin`); `Exact(c) * x` (c >= 0) and `x / Exact(c)` (c > 0)
/// scale x's bounds, `max(x, y)` keeps the bounds of both, `Sr` is `Lin[(1, 0)]`.
fn set_samples_lb(body: &[QStmt], cells: &[f32], m: u32) -> Option<Vec<(f64, f64)>> {
    #[derive(Clone)]
    enum V {
        Exact(f32),
        Lin(Vec<(f64, f64)>),
    }
    let lin = |v: &V| match v {
        V::Exact(c) => vec![(0.0, *c as f64)],
        V::Lin(l) => l.clone(),
    };
    let scale = |v: &V, c: f64| V::Lin(lin(v).iter().map(|(a, b)| (a * c, b * c)).collect());
    let mut loc: HashMap<u32, Option<V>> = HashMap::new();
    let mut cell: Vec<Option<V>> = cells.iter().map(|c| Some(V::Exact(*c))).collect();
    let mut nested = Vec::new();
    for s in body {
        if let QStmt::If(_, a, b) = s {
            walk_stmts(a, false, &mut nested);
            walk_stmts(b, false, &mut nested);
        }
    }
    for (s, _) in &nested {
        if let QStmt::Store(c, _) = s {
            if let Some(slot) = cell.get_mut((*c).untyped() as usize) {
                *slot = None;
            }
        }
    }
    let val = |v: &QV, loc: &HashMap<u32, Option<V>>| -> Option<V> {
        match v {
            QV::K(k) => Some(V::Exact(*k)),
            QV::L(l) => loc.get(l).cloned().flatten(),
        }
    };
    let mut last: Option<Option<V>> = None;
    for s in body {
        match s {
            QStmt::Let(l, e) => {
                let v = match e {
                    QE::Sr => Some(V::Lin(vec![(1.0, 0.0)])),
                    QE::Load(c) => cell.get((*c).untyped() as usize).cloned().flatten(),
                    QE::Bin(op, f, k) => match (op, val(f, &loc), val(k, &loc)) {
                        (op, Some(V::Exact(f)), Some(V::Exact(k))) => {
                            Some(V::Exact(rt_binop(*op, f, k)))
                        }
                        (BinOp::Max, Some(a), Some(b)) => {
                            let mut v = lin(&a);
                            v.extend(lin(&b));
                            Some(V::Lin(v))
                        }
                        (BinOp::Max, Some(a), None) | (BinOp::Max, None, Some(a)) => {
                            Some(V::Lin(lin(&a)))
                        }
                        (BinOp::Mul, Some(V::Exact(c)), Some(x))
                        | (BinOp::Mul, Some(x), Some(V::Exact(c)))
                            if c >= 0.0 =>
                        {
                            Some(scale(&x, c as f64))
                        }
                        (BinOp::Div, Some(x), Some(V::Exact(c))) if c > 0.0 => {
                            Some(scale(&x, 1.0 / c as f64))
                        }
                        _ => None,
                    },
                    _ => None,
                };
                loc.insert(*l, v);
            }
            QStmt::Store(c, v) => {
                let v = val(v, &loc);
                if let Some(slot) = cell.get_mut((*c).untyped() as usize) {
                    if slot.is_some() {
                        *slot = v;
                    }
                }
            }
            QStmt::SetSamples { delay, v } if *delay == m => last = Some(val(v, &loc)),
            _ => {}
        }
    }
    last.flatten().map(|v| lin(&v))
}

/// The timing bound on the pending messages of delay `x` (see above), if it holds.
/// c0 / c are Rule P's path-sensitive counts (never larger than sched_count's).
pub(super) fn timing_bound(
    targets: &[QTarget],
    cells: &[f32],
    delays: &[QDelay],
    x: usize,
    pairs: &HashMap<u32, Vec<u32>>,
) -> Option<u32> {
    let xd = x as u32;
    // (1) the one feeding delay M.
    let mut feeders: HashSet<u32> = HashSet::new();
    for t in &targets[1..] {
        if sched_count(&t.body, xd) > 0 {
            feeders.insert(t.delay?);
        }
    }
    if feeders.len() != 1 {
        return None;
    }
    let m = *feeders.iter().next()?;
    if m == xd {
        return None;
    }
    let mut m_samples_writes = 0;
    for (ti, t) in targets.iter().enumerate() {
        let own_m = t.delay == Some(m);
        let mut all = Vec::new();
        walk_stmts(&t.body, true, &mut all);
        for (s, top) in all {
            match s {
                QStmt::Sched { delay, .. } if (*delay == xd || *delay == m) => {
                    if !(ti == 0 || own_m) {
                        return None;
                    }
                }
                QStmt::SetMs { delay, .. } | QStmt::SetSamples { delay, .. } if *delay == xd => {
                    return None
                }
                QStmt::SetMs { delay, .. } if *delay == m => return None,
                QStmt::SetSamples { delay, .. } if *delay == m => {
                    if ti != 0 || !top {
                        return None;
                    }
                    m_samples_writes += 1;
                }
                // (3) no flush reaches X or M.
                QStmt::Flush(e)
                    if *e == xd
                        || *e == m
                        || targets.iter().filter(|u| u.delay == Some(*e)).any(|u| {
                            touches_delay(targets, &u.body, xd, 0)
                                || touches_delay(targets, &u.body, m, 0)
                        }) =>
                {
                    return None;
                }
                _ => {}
            }
        }
    }
    if m_samples_writes == 0 {
        return None;
    }
    // (2) Dm >= max(1, floor(alpha * sr)).
    let lbs = set_samples_lb(&targets[0].body, cells, m)?;
    let one = lbs.iter().any(|(a, b)| *a == 0.0 && *b >= 1.0);
    let alpha = lbs
        .iter()
        .filter(|(a, b)| *a > 0.0 && *b >= 0.0)
        .map(|(a, _)| *a)
        .fold(0.0f64, f64::max)
        * (1.0 - 1e-5);
    if !one || alpha.is_nan() || alpha <= 0.0 {
        return None;
    }
    // The proof reads the delay's ms (init and writes) as plain ms: a clock with a creation time unit is not proven.
    let dx = delays.get(x)?;
    if dx.unit != 1.0 {
        return None;
    }
    let xms = dx.init_ms;
    if !xms.is_finite() {
        return None;
    }
    let xp = (xms.max(0.0) as f64) / 1000.0 * (1.0 + 1e-6);
    let window = ((2.0 * xp / alpha).ceil() - 1.0).max(0.0) + 1.0;
    let c0 = sched_count_ps(&targets[0].body, xd, pairs) as f64;
    let c = targets
        .iter()
        .filter(|t| t.delay == Some(m))
        .map(|t| sched_count_ps(&t.body, xd, pairs))
        .max()
        .unwrap_or(0) as f64;
    let b = c0 + c * window;
    if b <= HV_DELAY_SLOTS as f64 {
        Some(b as u32)
    } else {
        None
    }
}

/// Does `body` (or a body it flushes) schedule on or flush delay `d`?
pub(super) fn touches_delay(p: &[QTarget], body: &[QStmt], d: u32, depth: usize) -> bool {
    if depth > 32 {
        return true;
    }
    body.iter().any(|s| match s {
        QStmt::Sched { delay, .. } => *delay == d,
        QStmt::Flush(e) => {
            *e == d
                || p.iter()
                    .filter(|t| t.delay == Some(*e))
                    .any(|t| touches_delay(p, &t.body, d, depth + 1))
        }
        QStmt::If(_, a, b) => touches_delay(p, a, d, depth) || touches_delay(p, b, d, depth),
        QStmt::ExtCall { arms, .. } => arms.iter().any(|a| touches_delay(p, &a.body, d, depth)),
        // A loop body may schedule a one-slot delay ([`bounds_loop_refusal`]).
        QStmt::Loop { body, .. } | QStmt::Reentrant { body, .. } => {
            touches_delay(p, body, d, depth)
        }
        _ => false,
    })
}

// ---- exclusive gate pairs and a relational timing bound -----------------------
//
// docs/DESIGN-control-runtime.md section 40. Two additions to the pending
// proof, consulted only where the count fixed point fails (pend_walk is unchanged):
//  Rule P: `sched_count_ps` counts the `Sched`s on one path with facts about EXCLUSIVE `__if` gate pairs (two cells
//          never both nonzero, proven from their stores), so a tree of complementary spigot pairs counts one path
//          instead of the sum of its arms (FascinationMachine II: 32 -> 1).
//  Rule R: `timing_bound_rel` bounds a delay X fed by one self-rearming delay M whose delays are both run-time values,
//          from the relation Dx <= Dm proven at the end of every body that writes them (II: pipe = tempo / 8 vs the
//          metro period tempo, both from one host value).

/// A gate cell's truth as a symbolic predicate of one local (or a constant).
#[derive(Clone, Copy, PartialEq, Debug)]
enum GTruth {
    Const(bool),
    /// `x != 0.0f` of local x.
    Nz(u32),
    /// `x == 0.0f` of local x.
    Z(u32),
}

/// The lets of a flat body (every `Let`, If arms included; locals are defined once per target).
pub(super) fn body_lets(body: &[QStmt], m: &mut HashMap<u32, QE>) {
    for s in body {
        match s {
            QStmt::Let(l, e) => {
                m.insert(*l, e.clone());
            }
            QStmt::If(_, a, b) => {
                body_lets(a, m);
                body_lets(b, m);
            }
            QStmt::ExtCall { arms, .. } => {
                for a in arms {
                    body_lets(&a.body, m);
                }
            }
            _ => {}
        }
    }
}

/// Is `v` the constant zero (0.0 or -0.0)?
fn qv_is_zero(v: &QV) -> bool {
    matches!(v, QV::K(k) if *k == 0.0)
}

/// The truth of `v != 0.0f` (what `__if` tests) as a [`GTruth`]: `Neq(y, 0)` / `Eq(y, 0)` give exactly 1.0f / 0.0f
/// (rt_binop: C `!=` / `==`), so `(y != 0) != 0` is `y != 0` and `(y == 0) != 0` is `y == 0`.
fn gate_truth(v: &QV, lets: &HashMap<u32, QE>) -> GTruth {
    match v {
        QV::K(k) => GTruth::Const(*k != 0.0),
        QV::L(l) => match lets.get(l) {
            Some(QE::Bin(BinOp::Neq, QV::L(y), z)) if qv_is_zero(z) => gate_truth(&QV::L(*y), lets),
            Some(QE::Bin(BinOp::Eq, QV::L(y), z)) if qv_is_zero(z) => {
                match gate_truth(&QV::L(*y), lets) {
                    GTruth::Const(b) => GTruth::Const(!b),
                    GTruth::Nz(x) => GTruth::Z(x),
                    GTruth::Z(x) => GTruth::Nz(x),
                }
            }
            _ => GTruth::Nz(*l),
        },
    }
}

/// Can `a != 0` and `b != 0` both hold?
fn gate_exclusive(a: GTruth, b: GTruth) -> bool {
    match (a, b) {
        (GTruth::Const(false), _) | (_, GTruth::Const(false)) => true,
        (GTruth::Z(x), GTruth::Nz(y)) | (GTruth::Nz(x), GTruth::Z(y)) => x == y,
        _ => false,
    }
}

/// The cells written by something other than a `Store` (and so never a gate cell).
pub(super) fn non_store_cells(body: &[QStmt], out: &mut HashSet<u32>) {
    for s in body {
        match s {
            QStmt::Let(_, QE::Rand(c) | QE::PdRand(c) | QE::PdArrRand(c)) => {
                out.insert((*c).untyped());
            }
            QStmt::SetBits { cell, .. }
            | QStmt::PdSeed { cell, .. }
            | QStmt::HvPhase { cell, .. }
            | QStmt::SetInc { cell, .. } => {
                out.insert((*cell).untyped());
            }
            QStmt::PdTimerSet(c) => {
                out.insert((*c).untyped());
                out.insert(c.untyped() + 1);
            }
            QStmt::PdLineRamp { cell: c, .. } | QStmt::PdLineInv(c) | QStmt::PdLineStop(c) => {
                out.extend((*c).untyped()..(c.untyped() + PD_LINE_CELLS));
            }
            QStmt::LineSet { cell, .. } | QStmt::LineStop(cell) => {
                for i in 0..4 {
                    out.insert(cell.untyped() + i);
                }
            }
            QStmt::If(_, a, b) => {
                non_store_cells(a, out);
                non_store_cells(b, out);
            }
            QStmt::ExtCall { arms, .. } => {
                for a in arms {
                    non_store_cells(&a.body, out);
                }
            }
            _ => {}
        }
    }
}

/// Rule P: the EXCLUSIVE pairs among `gates` (the `__if` cells), as a partner list per cell. (a, b) is exclusive iff
/// the init values are not both nonzero and, in every statement list of every body, each `Store` into a or b is one
/// half of an adjacent couple Store(a, va) / Store(b, vb) (any order; only `Let`s between, none loading a or b) whose
/// values are never both nonzero. Then no statement outside a couple sees both nonzero.
pub(super) fn exclusive_pairs(
    targets: &[QTarget],
    cells: &[f32],
    gates: &HashSet<u32>,
) -> HashMap<u32, Vec<u32>> {
    let mut bad: HashSet<u32> = HashSet::new();
    for t in targets {
        non_store_cells(&t.body, &mut bad);
    }
    // Candidates: the next Store across only Lets.
    fn cands(b: &[QStmt], out: &mut HashSet<(u32, u32)>) {
        for (i, s) in b.iter().enumerate() {
            if let QStmt::Store(a, _) = s {
                let mut j = i + 1;
                while j < b.len() && matches!(b[j], QStmt::Let(..)) {
                    j += 1;
                }
                if let Some(QStmt::Store(c, _)) = b.get(j) {
                    if c != a {
                        out.insert(((*a).min(*c).untyped(), (*a).max(*c).untyped()));
                    }
                }
            }
            if let QStmt::If(_, x, y) = s {
                cands(x, out);
                cands(y, out);
            }
        }
    }
    let mut cand = HashSet::new();
    for t in targets {
        cands(&t.body, &mut cand);
    }
    // Check one candidate over one statement list (recursively).
    fn ok_list(b: &[QStmt], a: u32, c: u32, lets: &HashMap<u32, QE>) -> bool {
        let mut i = 0;
        while i < b.len() {
            match &b[i] {
                QStmt::Store(x, vx)
                    if *x == CellId::from_untyped(a) || *x == CellId::from_untyped(c) =>
                {
                    let other = if *x == CellId::from_untyped(a) { c } else { a };
                    let mut j = i + 1;
                    while j < b.len() {
                        match &b[j] {
                            QStmt::Let(_, QE::Load(y))
                                if *y == CellId::from_untyped(a)
                                    || *y == CellId::from_untyped(c) =>
                            {
                                return false
                            }
                            QStmt::Let(..) => j += 1,
                            _ => break,
                        }
                    }
                    match b.get(j) {
                        Some(QStmt::Store(y, vy)) if *y == CellId::from_untyped(other) => {
                            if !gate_exclusive(gate_truth(vx, lets), gate_truth(vy, lets)) {
                                return false;
                            }
                            i = j + 1;
                            continue;
                        }
                        _ => return false,
                    }
                }
                QStmt::If(_, x, y) if !ok_list(x, a, c, lets) || !ok_list(y, a, c, lets) => {
                    return false
                }
                _ => {}
            }
            i += 1;
        }
        true
    }
    let mut lets_of: Vec<HashMap<u32, QE>> = Vec::new();
    for t in targets {
        let mut m = HashMap::new();
        body_lets(&t.body, &mut m);
        lets_of.push(m);
    }
    let mut out: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut cv: Vec<(u32, u32)> = cand.into_iter().collect();
    cv.sort_unstable();
    for (a, c) in cv {
        if !gates.contains(&a) || !gates.contains(&c) || bad.contains(&a) || bad.contains(&c) {
            continue;
        }
        let (ia, ic) = match (cells.get(a as usize), cells.get(c as usize)) {
            (Some(x), Some(y)) => (*x, *y),
            _ => continue,
        };
        if ia != 0.0 && ic != 0.0 {
            continue;
        }
        if targets
            .iter()
            .zip(&lets_of)
            .all(|(t, l)| ok_list(&t.body, a, c, l))
        {
            out.entry(a).or_default().push(c);
            out.entry(c).or_default().push(a);
        }
    }
    out
}

/// Facts of [`sched_count_ps`]: cell truths that hold now, local = cell associations (the cell unchanged since the
/// local loaded it), local truths.
#[derive(Clone, Default, PartialEq)]
struct GFacts {
    cell: HashMap<u32, bool>,
    assoc: HashMap<u32, u32>,
    ltruth: HashMap<u32, bool>,
}

impl GFacts {
    fn forget(&mut self, c: u32) {
        self.cell.remove(&c);
        self.assoc.retain(|_, x| *x != c);
    }
    fn meet(a: &GFacts, b: &GFacts) -> GFacts {
        let keep = |x: &HashMap<u32, bool>, y: &HashMap<u32, bool>| {
            x.iter()
                .filter(|(k, v)| y.get(k) == Some(v))
                .map(|(k, v)| (*k, *v))
                .collect::<HashMap<u32, bool>>()
        };
        GFacts {
            cell: keep(&a.cell, &b.cell),
            assoc: a
                .assoc
                .iter()
                .filter(|(k, v)| b.assoc.get(k) == Some(v))
                .map(|(k, v)| (*k, *v))
                .collect(),
            ltruth: keep(&a.ltruth, &b.ltruth),
        }
    }
}

/// Rule P: the most states [`sched_count_ps`] keeps apart; more are merged into one (their common facts, the
/// largest count), which is sound and only loses precision.
const PS_MAX_STATES: usize = 512;

/// Rule P: the most `Sched` on delay `x` along one FEASIBLE path of `body` under the exclusive `pairs` (no flush
/// recursion, as [`sched_count`]; never larger than it). The walk carries a SET of (facts, count) states: an `If` on
/// a gate whose truth a state knows sends that state down one arm only, and a state's facts survive the `If` (the
/// arms' states are not met), so two sibling `If`s on an exclusive pair are never both taken on one path. Facts are
/// kept only about pair cells.
pub(super) fn sched_count_ps(body: &[QStmt], x: u32, pairs: &HashMap<u32, Vec<u32>>) -> u32 {
    type St = Vec<(GFacts, u32)>;
    fn norm(mut v: St) -> St {
        let mut out: St = Vec::new();
        for (f, n) in v.drain(..) {
            match out.iter_mut().find(|(g, _)| *g == f) {
                Some((_, m)) => *m = (*m).max(n),
                None => out.push((f, n)),
            }
        }
        if out.len() > PS_MAX_STATES {
            let mut it = out.into_iter();
            let (mut f, mut n) = it.next().expect("state");
            for (g, m) in it {
                f = GFacts::meet(&f, &g);
                n = n.max(m);
            }
            return vec![(f, n)];
        }
        out
    }
    fn walk(body: &[QStmt], x: u32, pairs: &HashMap<u32, Vec<u32>>, mut sts: St) -> St {
        for s in body {
            match s {
                QStmt::Let(l, QE::Load(c)) if pairs.contains_key(&c.untyped()) => {
                    for (f, _) in sts.iter_mut() {
                        f.assoc.insert(*l, (*c).untyped());
                        if let Some(t) = f.cell.get(&c.untyped()).copied() {
                            f.ltruth.insert(*l, t);
                        }
                    }
                }
                QStmt::Let(_, QE::Rand(c) | QE::PdRand(c) | QE::PdArrRand(c)) => {
                    sts.iter_mut().for_each(|(f, _)| f.forget((*c).untyped()))
                }
                QStmt::Store(c, v) if pairs.contains_key(&c.untyped()) => {
                    for (f, _) in sts.iter_mut() {
                        f.forget((*c).untyped());
                        if let QV::K(k) = v {
                            f.cell.insert((*c).untyped(), *k != 0.0);
                        }
                    }
                    sts = norm(sts);
                }
                QStmt::SetBits { cell, .. }
                | QStmt::PdSeed { cell, .. }
                | QStmt::HvPhase { cell, .. }
                | QStmt::SetInc { cell, .. } => sts
                    .iter_mut()
                    .for_each(|(f, _)| f.forget((*cell).untyped())),
                QStmt::PdTimerSet(c) => sts.iter_mut().for_each(|(f, _)| {
                    f.forget((*c).untyped());
                    f.forget(c.untyped() + 1)
                }),
                QStmt::PdLineRamp { cell: c, .. } | QStmt::PdLineInv(c) | QStmt::PdLineStop(c) => {
                    for (f, _) in sts.iter_mut() {
                        for i in (*c).untyped()..(c.untyped() + PD_LINE_CELLS) {
                            f.forget(i);
                        }
                    }
                }
                QStmt::LineSet { cell, .. } | QStmt::LineStop(cell) => {
                    for (f, _) in sts.iter_mut() {
                        for i in 0..4 {
                            f.forget(cell.untyped() + i);
                        }
                    }
                }
                // A flush runs other bodies here: they may store any cell.
                QStmt::Flush(_) => {
                    sts.iter_mut().for_each(|(f, _)| *f = GFacts::default());
                    sts = norm(sts);
                }
                QStmt::Sched { delay, .. } if *delay == x => {
                    sts.iter_mut().for_each(|(_, n)| *n = n.saturating_add(1))
                }
                QStmt::If(c, a, b) => {
                    let mut sa: St = Vec::new();
                    let mut sb: St = Vec::new();
                    for (f, n) in sts.drain(..) {
                        let l = match c {
                            QCond::NonZero(QV::L(l)) => Some(*l),
                            _ => None,
                        };
                        // A local's truth: recorded, or its cell's (unchanged since the load) known now.
                        let known = l.and_then(|l| {
                            f.ltruth
                                .get(&l)
                                .copied()
                                .or_else(|| f.assoc.get(&l).and_then(|c| f.cell.get(c).copied()))
                        });
                        match known {
                            Some(true) => sa.push((f, n)),
                            Some(false) => sb.push((f, n)),
                            None => {
                                let mut fa = f.clone();
                                let mut fb = f;
                                if let Some(l) = l {
                                    if let Some(cc) = fa.assoc.get(&l).copied() {
                                        fa.ltruth.insert(l, true);
                                        fb.ltruth.insert(l, false);
                                        fa.cell.insert(cc, true);
                                        for p in pairs.get(&cc).into_iter().flatten() {
                                            fa.cell.insert(*p, false);
                                        }
                                        fb.cell.insert(cc, false);
                                    }
                                }
                                sa.push((fa, n));
                                sb.push((fb, n));
                            }
                        }
                    }
                    let mut ra = if sa.is_empty() {
                        Vec::new()
                    } else {
                        walk(a, x, pairs, sa)
                    };
                    let rb = if sb.is_empty() {
                        Vec::new()
                    } else {
                        walk(b, x, pairs, sb)
                    };
                    ra.extend(rb);
                    sts = norm(ra);
                }
                _ => {}
            }
        }
        sts
    }
    if pairs.is_empty() {
        return sched_count(body, x);
    }
    walk(body, x, pairs, vec![(GFacts::default(), 0)])
        .into_iter()
        .map(|(_, n)| n)
        .max()
        .unwrap_or(0)
}

/// Rule R's margin: a pipe-to-period scale must be at most `1 - REL_MARGIN` (f32 / f64 rounding of the two delay
/// computations is below 2^-21 relative; docs/DESIGN-control-runtime.md section 40, R3).
pub(super) const REL_MARGIN: f64 = 1e-5;

/// The base of a delay value: a local or a constant ms.
#[derive(Clone, Copy, PartialEq, Debug)]
enum RBase {
    L(u32),
    K(f32),
}

/// The relation state of Rule R at one point of a body.
#[derive(Clone, Copy, PartialEq, Debug)]
enum RState {
    /// Dx <= Dm holds now.
    Holds,
    /// Neither delay is known relative to the other.
    Unk,
    /// Dx = ms2samples(base * scale) (scale >= 0); Dm unknown.
    PendX(RBase, f64),
    /// Dm = max(1, base * sr / 1000) in samples; Dx unknown.
    PendM(RBase),
    Bad,
}

/// Rule R: the pending bound of delay `x` from a RELATIONAL timing argument (DESIGN-control-runtime
/// section 40), if it holds: `(bound, strict)`.
pub(super) fn timing_bound_rel(
    targets: &[QTarget],
    cells: &[f32],
    delays: &[QDelay],
    x: usize,
    pairs: &HashMap<u32, Vec<u32>>,
    ext: &HashSet<u32>,
) -> Option<u32> {
    let xd = x as u32;
    // R1: the one feeding delay M.
    let mut feeders: HashSet<u32> = HashSet::new();
    for t in &targets[1..] {
        if sched_count(&t.body, xd) > 0 {
            feeders.insert(t.delay?);
        }
    }
    if feeders.len() != 1 {
        return None;
    }
    let m = *feeders.iter().next()?;
    if m == xd || targets.is_empty() {
        return None;
    }
    let mut x_written = false;
    for (ti, t) in targets.iter().enumerate() {
        let own_m = t.delay == Some(m);
        let mut all = Vec::new();
        walk_stmts(&t.body, true, &mut all);
        for (s, _) in all {
            match s {
                QStmt::Sched { delay, .. }
                    if (*delay == xd || *delay == m) && !(ti == 0 || own_m) =>
                {
                    return None
                }
                QStmt::SetMs { delay, .. } | QStmt::SetSamples { delay, .. }
                    if (*delay == xd || *delay == m) && own_m =>
                {
                    return None
                }
                QStmt::SetMs { delay, .. } | QStmt::SetSamples { delay, .. } if *delay == xd => {
                    x_written = true
                }
                // R2: no flush reaches X or M.
                QStmt::Flush(e)
                    if *e == xd
                        || *e == m
                        || targets.iter().filter(|u| u.delay == Some(*e)).any(|u| {
                            touches_delay(targets, &u.body, xd, 0)
                                || touches_delay(targets, &u.body, m, 0)
                        }) =>
                {
                    return None
                }
                _ => {}
            }
        }
    }
    // R1: at most one M message is ever pending.
    if sched_count_ps(&targets[0].body, m, pairs) > 1
        || targets
            .iter()
            .filter(|t| t.delay == Some(m))
            .any(|t| sched_count_ps(&t.body, m, pairs) > 1)
    {
        return None;
    }
    let (dx, dm) = (delays.get(x)?, delays.get(m as usize)?);
    // Plain ms only: a clock with a creation time unit is not proven.
    if dx.unit != 1.0 || dm.unit != 1.0 {
        return None;
    }
    let (xms, mms) = (dx.init_ms, dm.init_ms);
    if !xms.is_finite() || !mms.is_finite() {
        return None;
    }
    // The cells that hold f32(f32(sr) / 1000): every store is Div(Sr, 1000), and target 0 stores it at top level.
    let mut lets_of: Vec<HashMap<u32, QE>> = Vec::new();
    for t in targets {
        let mut mm = HashMap::new();
        body_lets(&t.body, &mut mm);
        lets_of.push(mm);
    }
    let is_sr_div = |v: &QV, lets: &HashMap<u32, QE>| -> bool {
        if let QV::L(q) = v {
            if let Some(QE::Bin(BinOp::Div, QV::L(r), QV::K(k))) = lets.get(q) {
                return *k == 1000.0 && matches!(lets.get(r), Some(QE::Sr));
            }
        }
        false
    };
    let mut sr_cell_ok: HashMap<u32, bool> = HashMap::new();
    for (t, lets) in targets.iter().zip(&lets_of) {
        let mut all = Vec::new();
        walk_stmts(&t.body, true, &mut all);
        for (s, _) in all {
            if let QStmt::Store(c, v) = s {
                let ok = is_sr_div(v, lets);
                let e = sr_cell_ok.entry((*c).untyped()).or_insert(true);
                *e = *e && ok;
            }
        }
    }
    let sr_t0: HashSet<u32> = targets[0]
        .body
        .iter()
        .filter_map(|s| match s {
            QStmt::Store(c, _) if sr_cell_ok.get(&c.untyped()) == Some(&true) => Some(c.untyped()),
            _ => None,
        })
        .collect();
    let mut ratio = 0.0f64;
    for (ti, t) in targets.iter().enumerate() {
        let lets = &lets_of[ti];
        let mut ctx = RelCtx {
            xd,
            m,
            lets,
            cells,
            sr_cell_ok: &sr_cell_ok,
            sr_t0: &sr_t0,
            ext,
            t0: ti == 0,
            stored: HashSet::new(),
            const_loc: HashMap::new(),
            sr_ready: HashSet::new(),
            ratio: &mut ratio,
        };
        let (st0, xk0) = if ti == 0 {
            let s = if xms <= 0.0 {
                RState::Holds
            } else {
                match ctx.cmp_const(xms as f64, mms) {
                    true => RState::Holds,
                    false => RState::Unk,
                }
            };
            (s, Some(xms))
        } else if !x_written {
            (RState::Holds, Some(xms))
        } else {
            (RState::Holds, None)
        };
        let (st, xk) = ctx.walk(&t.body, st0, xk0, true);
        let end = match (st, xk) {
            (RState::Holds, _) => true,
            (_, Some(c)) if c <= 0.0 || c.is_nan() => true,
            (RState::PendM(RBase::K(cm)), Some(cx)) => ctx.cmp_const(cx as f64, cm),
            _ => false,
        };
        if !end {
            return None;
        }
    }
    let strict = ratio <= (1.0 - REL_MARGIN) / 2.0;
    let c0 = sched_count_ps(&targets[0].body, xd, pairs);
    let c = targets
        .iter()
        .filter(|t| t.delay == Some(m))
        .map(|t| sched_count_ps(&t.body, xd, pairs))
        .max()
        .unwrap_or(0);
    let b = c0 as u64 + c as u64 * if strict { 1 } else { 2 };
    if b <= HV_DELAY_SLOTS as u64 {
        Some(b as u32)
    } else {
        None
    }
}

/// The walk of Rule R over one body (see [`RState`]).
struct RelCtx<'r> {
    xd: u32,
    m: u32,
    lets: &'r HashMap<u32, QE>,
    cells: &'r [f32],
    sr_cell_ok: &'r HashMap<u32, bool>,
    /// The sr cells target 0 stores at TOP level (valid in every other body: target 0 runs first, to completion).
    sr_t0: &'r HashSet<u32>,
    /// Cells the signal side writes or initialises (their `cells` value is not their value at the loadbang).
    ext: &'r HashSet<u32>,
    t0: bool,
    /// Target 0 only: cells stored so far (a load of any other cell reads its init value).
    stored: HashSet<u32>,
    /// Target 0 only: locals that loaded a not-yet-stored cell (= its init value).
    const_loc: HashMap<u32, f32>,
    /// Target 0 only: the sr cells stored at top level so far.
    sr_ready: HashSet<u32>,
    /// The largest Dx / Dm scale used to establish the relation.
    ratio: &'r mut f64,
}

impl RelCtx<'_> {
    /// cx <= cm * (1 - margin) for constant ms values (cx > 0); records the ratio.
    fn cmp_const(&mut self, cx: f64, cm: f32) -> bool {
        let cm = cm as f64;
        if cm.is_nan() || cm <= 0.0 || !cx.is_finite() || cx > cm * (1.0 - REL_MARGIN) {
            return false;
        }
        *self.ratio = self.ratio.max(cx / cm);
        true
    }

    fn base(&self, v: &QV) -> Option<RBase> {
        match v {
            QV::K(k) if k.is_finite() => Some(RBase::K(*k)),
            QV::K(_) => None,
            QV::L(l) => Some(match self.const_loc.get(l) {
                Some(k) if k.is_finite() => RBase::K(*k),
                Some(_) => return None,
                None => RBase::L(*l),
            }),
        }
    }

    /// X's ms value: (base, scale) or Zero (Dx = 0 whatever sr is).
    fn x_form(&self, v: &QV) -> Option<(RBase, f64)> {
        if let QV::L(l) = v {
            if !self.const_loc.contains_key(l) {
                match self.lets.get(l) {
                    Some(QE::Bin(BinOp::Div, b, QV::K(k))) if *k > 0.0 && k.is_finite() => {
                        return Some((self.base(b)?, 1.0 / *k as f64))
                    }
                    Some(QE::Bin(BinOp::Mul, b, QV::K(k)))
                    | Some(QE::Bin(BinOp::Mul, QV::K(k), b))
                        if *k >= 0.0 && k.is_finite() =>
                    {
                        return Some((self.base(b)?, *k as f64))
                    }
                    _ => {}
                }
            }
        }
        Some((self.base(v)?, 1.0))
    }

    /// Is `v` a local holding f32(f32(sr) / 1000) here?
    fn is_s(&self, v: &QV) -> bool {
        let QV::L(l) = v else { return false };
        match self.lets.get(l) {
            Some(QE::Bin(BinOp::Div, QV::L(r), QV::K(k))) => {
                *k == 1000.0 && matches!(self.lets.get(r), Some(QE::Sr))
            }
            Some(QE::Load(c)) => {
                self.sr_cell_ok.get(&c.untyped()) == Some(&true)
                    && if self.t0 {
                        self.sr_ready.contains(&c.untyped())
                    } else {
                        // target 0 runs to completion before any other body and stores the cell at top level
                        self.sr_t0.contains(&c.untyped())
                    }
            }
            _ => false,
        }
    }

    /// M's samples value `max(base * S, 1)` (either operand order): its base.
    fn m_form(&self, v: &QV) -> Option<RBase> {
        let QV::L(l) = v else { return None };
        let p = match self.lets.get(l) {
            Some(QE::Bin(BinOp::Max, p, QV::K(one))) | Some(QE::Bin(BinOp::Max, QV::K(one), p))
                if *one == 1.0 =>
            {
                p
            }
            _ => return None,
        };
        let QV::L(pl) = p else { return None };
        match self.lets.get(pl) {
            Some(QE::Bin(BinOp::Mul, a, b)) => {
                if self.is_s(b) {
                    self.base(a)
                } else if self.is_s(a) {
                    self.base(b)
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    /// An X write of (base, scale) in state `st` with X's known constant ms `xk`.
    fn on_x(&mut self, st: RState, b: RBase, s: f64) -> RState {
        if let RBase::K(k) = b {
            let v = k as f64 * s;
            if v <= 0.0 {
                *self.ratio = self.ratio.max(0.0);
                return RState::Holds;
            }
        }
        match st {
            RState::PendM(mb) if mb == b && s <= 1.0 - REL_MARGIN => {
                *self.ratio = self.ratio.max(s);
                RState::Holds
            }
            RState::PendM(RBase::K(cm)) => match b {
                RBase::K(k) if self.cmp_const(k as f64 * s, cm) => RState::Holds,
                _ => RState::PendX(b, s),
            },
            RState::Bad => RState::Bad,
            _ => RState::PendX(b, s),
        }
    }

    /// An M write of base `b` in state `st`.
    fn on_m(&mut self, st: RState, b: RBase, xk: Option<f32>) -> RState {
        if let Some(cx) = xk {
            if cx <= 0.0 || cx.is_nan() {
                return RState::Holds;
            }
            if let RBase::K(cm) = b {
                if self.cmp_const(cx as f64, cm) {
                    return RState::Holds;
                }
            }
        }
        match st {
            RState::PendX(xb, s) if xb == b && s <= 1.0 - REL_MARGIN => {
                *self.ratio = self.ratio.max(s);
                RState::Holds
            }
            RState::PendX(RBase::K(k), s) => match b {
                RBase::K(cm) if self.cmp_const(k as f64 * s, cm) => RState::Holds,
                _ => RState::PendM(b),
            },
            RState::Bad => RState::Bad,
            _ => RState::PendM(b),
        }
    }

    fn walk(
        &mut self,
        body: &[QStmt],
        mut st: RState,
        mut xk: Option<f32>,
        top: bool,
    ) -> (RState, Option<f32>) {
        for s in body {
            match s {
                QStmt::Let(l, QE::Load(c))
                    if self.t0
                        && !self.stored.contains(&c.untyped())
                        && !self.ext.contains(&c.untyped()) =>
                {
                    if let Some(v) = self.cells.get((*c).untyped() as usize) {
                        self.const_loc.insert(*l, *v);
                    }
                }
                QStmt::Store(c, _) => {
                    self.stored.insert((*c).untyped());
                    if self.t0 && top && self.sr_cell_ok.get(&c.untyped()) == Some(&true) {
                        self.sr_ready.insert((*c).untyped());
                    }
                }
                QStmt::Let(_, QE::Rand(c) | QE::PdRand(c) | QE::PdArrRand(c)) => {
                    self.stored.insert((*c).untyped());
                }
                QStmt::SetBits { cell, .. }
                | QStmt::PdSeed { cell, .. }
                | QStmt::HvPhase { cell, .. }
                | QStmt::SetInc { cell, .. } => {
                    self.stored.insert((*cell).untyped());
                }
                QStmt::PdTimerSet(c) => {
                    self.stored.insert((*c).untyped());
                    self.stored.insert(c.untyped() + 1);
                }
                QStmt::PdLineRamp { cell: c, .. } | QStmt::PdLineInv(c) | QStmt::PdLineStop(c) => {
                    self.stored
                        .extend((*c).untyped()..(c.untyped() + PD_LINE_CELLS));
                }
                QStmt::LineSet { cell, .. } | QStmt::LineStop(cell) => {
                    for i in 0..4 {
                        self.stored.insert(cell.untyped() + i);
                    }
                }
                QStmt::SetMs { delay, ms } if *delay == self.xd => match self.x_form(ms) {
                    Some((b, sc)) => {
                        xk = match b {
                            RBase::K(k) => Some((k as f64 * sc) as f32),
                            RBase::L(_) => None,
                        };
                        st = self.on_x(st, b, sc);
                    }
                    None => st = RState::Bad,
                },
                QStmt::SetSamples { delay, v } if *delay == self.xd => {
                    // Only a constant <= 0 (Dx = 0) is recognised in samples.
                    match v {
                        QV::K(k) if *k <= 0.0 || k.is_nan() => {
                            xk = Some(0.0);
                            st = RState::Holds;
                        }
                        _ => st = RState::Bad,
                    }
                }
                QStmt::SetSamples { delay, v } if *delay == self.m => match self.m_form(v) {
                    Some(b) => st = self.on_m(st, b, xk),
                    None => st = RState::Bad,
                },
                // M's delay in ms has no max(1, .): unrecognised.
                QStmt::SetMs { delay, .. } if *delay == self.m => st = RState::Bad,
                QStmt::Flush(_) => {
                    if st != RState::Holds {
                        st = RState::Bad;
                    }
                    xk = None;
                }
                QStmt::If(_, a, b) => {
                    let saved = (
                        self.stored.clone(),
                        self.const_loc.clone(),
                        self.sr_ready.clone(),
                    );
                    let (sa, xa) = self.walk(a, st, xk, false);
                    let after_a = (self.stored.clone(), self.const_loc.clone());
                    self.stored = saved.0.clone();
                    self.sr_ready = saved.2.clone();
                    let (sb, xb) = self.walk(b, st, xk, false);
                    // A cell stored in either arm is stored after the If; arm-local constants stay in their arm.
                    self.stored.extend(after_a.0);
                    for (k, v) in after_a.1 {
                        self.const_loc.entry(k).or_insert(v);
                    }
                    self.sr_ready = saved.2;
                    st = if sa == sb {
                        sa
                    } else if sa == RState::Holds && sb == RState::Holds {
                        RState::Holds
                    } else {
                        RState::Bad
                    };
                    xk = if xa.map(f32::to_bits) == xb.map(f32::to_bits) {
                        xa
                    } else {
                        None
                    };
                }
                _ => {}
            }
        }
        (st, xk)
    }
}
