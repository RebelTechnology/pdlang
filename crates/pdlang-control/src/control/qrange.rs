//! The run-time queue's interval fold (docs/DESIGN-control-runtime.md section 100.3, shape C).
//!
//! While [`super::QSim`] generates a message chain it can bound some run-time values: `random N` draws an integer in
//! `0 .. N - 1`, `+ k` / `- k` / `* k` / `mod k` / `%` move a bounded value to another bounded one, a constant is a
//! point, and a number box or `f` passes on the value it stored. A `select` / `route` case, a comparison (`==`, `!=`,
//! `<`, `>`, `<=`, `>=`, so `moses`), or a `__if` whose outcome is the same for every value the input can take is
//! folded before its arm is generated: the arm the value can never reach is not generated at all. A counter re-seeded
//! from `[random]` through a number box (ChiptuneGroovebox's `[pd OCTAVE]`) then nests as deep as in Pd, where the
//! simulator would otherwise unroll the dead re-entry past its depth limit. The fold removes only code no value can
//! reach, so the program computes what it computed before.
//!
//! An interval is not kept as state the simulator updates: it is read from the statements already generated on the
//! current path. A local's interval is that of the `Let` defining it; a `Load` of a cell takes the value the last
//! `Store` into the cell before it holds, joined over the arms of an `If` that stores it on some paths, and becomes
//! unknown at any statement that may write the cell in another way. The statements before a point are the ones in
//! the vector being generated and, when that vector's contents are to follow its caller's statements (a send's
//! generation into a fresh body, [`RFrame`]), the caller's statements before the send, and so on outwards. An `If`
//! arm being generated starts with nothing known.
//!
//! A deep chain of sends asks many questions whose walks cross the same frames, so the answers about the end of a
//! frame's caller are kept with the frame ([`RFrame::seen`]) and an unchanging cell's value while the frames are open
//! ([`fixed_memo`]): neither changes while the frame lives, and a kept answer gives again the answers across proc
//! frames it gave, so the questions recorded with a proc are the ones a fresh walk would record.
//!
//! The run-time queue generates its program twice (`build_queue::bq_passes`): pass 0 flat, pass 1 with each send
//! generated once as a proc that `share_plan` checks, inlined, against the flat program. So a fold in a proc must be
//! decided as pass 0 decides it where the proc is inlined. A proc body's statements are not preceded by its caller's,
//! so a question about the code before the proc (a parameter's interval, a cell's) is answered at the call site and
//! recorded with the proc ([`RFrame::assume`]); the proc is reused only at a call site that gives every recorded
//! question the same answer, and a new proc is generated otherwise. A proc whose generation asked nothing is shared
//! as before.

use super::{BinOp, QProc, QStmt, QE, QV};
use crate::control::range::Iv;
use crate::control::CellId;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

/// A set of run-time f32 values: [`Iv`] (the non-NaN values lie in `[lo, hi]`; `nan`: the value may be NaN), and
/// `int`: every finite value is an integer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct R {
    pub(super) iv: Iv,
    pub(super) int: bool,
}

/// The deepest chain of definitions a question follows ([`Res::expr`]).
const MAX_EXPR_DEPTH: usize = 8;

/// `2^-23`, hvcc's `__random` scale (`cRandom_onMessage`: `(float)(state >> 9) * 0.00000011920929f`).
const HV_RANDOM_SCALE: f32 = 0.000_000_119_209_29;

impl R {
    pub(super) const TOP: R = R {
        iv: Iv::TOP,
        int: false,
    };

    pub(super) fn k(v: f32) -> R {
        R {
            iv: Iv::k(v),
            int: !v.is_finite() || v.fract() == 0.0,
        }
    }

    fn range(lo: f64, hi: f64, int: bool) -> R {
        R {
            iv: Iv::range(lo, hi),
            int,
        }
    }

    pub(super) fn join(&self, o: &R) -> R {
        R {
            iv: self.iv.join(&o.iv),
            int: self.int && o.int,
        }
    }

    /// Does no value of the set have the bits `bits` (a `select` / `route` case, compared by its bits)?
    pub(super) fn excludes_bits(&self, bits: u32) -> bool {
        let v = f32::from_bits(bits);
        if v.is_nan() {
            return !self.iv.nan;
        }
        let x = v as f64;
        !(self.iv.lo <= x && x <= self.iv.hi) || (self.int && v.is_finite() && v.fract() != 0.0)
    }

    /// The outcome of `v != 0.0f` (a `__if`'s test) for every value of the set, if it is one outcome.
    pub(super) fn nonzero(&self) -> Option<bool> {
        if self.iv.lo > 0.0 || self.iv.hi < 0.0 {
            // no zero; a NaN is non-zero too
            Some(true)
        } else if !self.iv.nan && self.iv.lo == 0.0 && self.iv.hi == 0.0 {
            Some(false)
        } else {
            None
        }
    }

    /// The point the set holds, if it holds exactly one non-NaN value (both zeros count as one: `==` cannot tell them
    /// apart).
    fn point(&self) -> Option<f64> {
        (!self.iv.nan && self.iv.lo == self.iv.hi).then_some(self.iv.lo)
    }

    /// Is the set an interval of more than one value with finite bounds? A fold decides only on such a set. A value
    /// that is one constant at run time (a constant stored in a cell and loaded back) keeps its run-time test, as the
    /// counted loops the run-time queue builds expect (`QSim::send_loop`: a counter that `[0(` starts is tested where
    /// its cell is read); a value known only to be an integer keeps its tests too.
    pub(crate) fn varies(&self) -> bool {
        self.point().is_none() && self.iv.lo.is_finite() && self.iv.hi.is_finite()
    }
}

/// The outcome of the comparison `op` (`rt_binop`'s `a op b`, a C float comparison: false for a NaN operand, except
/// `!=`) for every pair of values of `a` and `b`, if it is one outcome.
pub(crate) fn decide_cmp(op: BinOp, a: &R, b: &R) -> Option<bool> {
    let (x, y) = (&a.iv, &b.iv);
    if x.empty() && !x.nan || y.empty() && !y.nan {
        return None;
    }
    let nan = x.nan || y.nan;
    // both sides' non-NaN parts, as one point or an interval
    let disjoint = x.empty() || y.empty() || x.hi < y.lo || y.hi < x.lo || {
        // an integer set and a point that is no integer
        let off =
            |p: Option<f64>, s: &R| p.is_some_and(|p| p.is_finite() && p.fract() != 0.0) && s.int;
        off(a.point(), b) || off(b.point(), a)
    };
    let eq = match (a.point(), b.point()) {
        (Some(p), Some(q)) if !nan && p == q => Some(true),
        _ if disjoint => Some(false),
        _ => None,
    };
    let lt = |x: &Iv, y: &Iv| -> Option<bool> {
        if !nan && !x.empty() && !y.empty() && x.hi < y.lo {
            Some(true)
        } else if x.empty() || y.empty() || x.lo >= y.hi {
            Some(false)
        } else {
            None
        }
    };
    let le = |x: &Iv, y: &Iv| -> Option<bool> {
        if !nan && !x.empty() && !y.empty() && x.hi <= y.lo {
            Some(true)
        } else if x.empty() || y.empty() || x.lo > y.hi {
            Some(false)
        } else {
            None
        }
    };
    match op {
        BinOp::Eq => eq,
        BinOp::Neq => eq.map(|e| !e),
        BinOp::Lt => lt(x, y),
        BinOp::Gt => lt(y, x),
        BinOp::Lte => le(x, y),
        BinOp::Gte => le(y, x),
        _ => None,
    }
}

/// `rt_binop` over sets: [`Iv::bin`], and whether the result is an integer for integer operands (a sum, difference
/// or product of integers rounds to an integer or an infinity; a remainder and a comparison are integers).
fn bin_r(op: BinOp, a: &R, b: &R) -> R {
    let int = match op {
        BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Max | BinOp::Min => a.int && b.int,
        BinOp::ModBi
        | BinOp::PdModUni
        | BinOp::Lt
        | BinOp::Lte
        | BinOp::Gt
        | BinOp::Gte
        | BinOp::Eq
        | BinOp::Neq => true,
        _ => false,
    };
    R {
        iv: Iv::bin(op, &a.iv, &b.iv),
        int,
    }
}

/// What one question about the code before a point asks: a local's set, or a cell's value's set.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum RQ {
    Local(u32),
    Cell(u32),
}

/// One fresh vector being generated whose statements are to run right after its caller's statements before it: a
/// send's body (`QSim::loop_attempt`) or, in pass 1, a proc's body (`QSim::send`). While it is generated the caller's
/// statements are moved here (the caller does not touch them meanwhile) and put back after.
pub(super) struct RFrame {
    /// The simulator whose generation this is (the address of its `QSim`).
    pub(super) sim: usize,
    /// The caller's statements before the send.
    pub(super) caller: Vec<QStmt>,
    /// Whether the caller's vector is the body of the frame below this one.
    pub(super) caller_top: bool,
    /// The address of the vector this frame generates into.
    pub(super) body: usize,
    /// A proc's frame: its parameters' values at the call site (its locals `0 ..` are its parameters). `None`: the
    /// body continues the caller's locals.
    pub(super) params: Option<Vec<QV>>,
    /// A proc's frame: the proc's number in pass 1's memo.
    pub(super) proc: Option<u32>,
    /// A proc's frame: each question about the code before the proc its generation asked, and the answer.
    pub(super) assume: Vec<(RQ, R)>,
    /// Pass 1's memo while a flat body sets it aside (`QSim::loop_attempt`): the procs the code before it calls.
    pub(super) stash: Option<super::QMemo>,
    /// The answers already found about the end of [`RFrame::caller`] (continuing below the frame), by (question,
    /// [`Res::depth`]), each with the answers it gave across proc frames ([`Res::log`]), kept across questions
    /// ([`Res::at_frame`]). The caller's statements, the frames below and the procs their calls name do not change
    /// while the frame lives, so the answer does not either.
    seen: RefCell<FxMap<(RQ, usize), Sub>>,
}

/// An answer and the answers it gave across proc frames (each (frame, question) once, the first answer kept).
type Sub = (R, Vec<(usize, RQ, R)>);

/// The entries of `log` with the first answer of each (frame, question) only, in order.
fn dedup(log: &[(usize, RQ, R)]) -> Vec<(usize, RQ, R)> {
    let mut out: Vec<(usize, RQ, R)> = Vec::new();
    for e in log {
        if !out.iter().any(|(k, q, _)| *k == e.0 && *q == e.1) {
            out.push(*e);
        }
    }
    out
}

thread_local! {
    /// The frames of the generation running on this thread, innermost last.
    static FRAMES: RefCell<Vec<RFrame>> = const { RefCell::new(Vec::new()) };
    /// `QSim::fixed_cell`'s answers by cell while [`FRAMES`] holds frames of one simulator ([`fixed_memo`]); emptied
    /// when its first frame is pushed and when its last is popped.
    static FIXED: RefCell<FxMap<u32, Option<R>>> = RefCell::new(FxMap::default());
    /// [`Res::memo`] and [`Res::mw`] between questions, empty: a question reuses their storage rather than growing
    /// new maps.
    static MAPS: RefCell<(FxMap<MemoKey, Sub>, FxMap<MwKey, bool>)> =
        RefCell::new((FxMap::default(), FxMap::default()));
}

#[cfg(test)]
thread_local! {
    /// The fold's work on this thread so far ([`work`]).
    static WORK: std::cell::Cell<Work> = const { std::cell::Cell::new(Work { stmts: 0, fixed: 0 }) };
}

/// How much the fold has done on a thread: the statements its walks read, and `QSim::fixed_cell` evaluations.
#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Work {
    pub(crate) stmts: u64,
    pub(crate) fixed: u64,
}

/// The fold's work on this thread so far: a unit test's deterministic measure of its cost (`qrange_cost_tests.rs`).
#[cfg(test)]
pub(crate) fn work() -> Work {
    WORK.with(|w| w.get())
}

/// Count `stmts` statements read and `fixed` fixed-cell evaluations in [`work`] (unit tests only).
#[inline(always)]
fn count(stmts: u64, fixed: u64) {
    #[cfg(test)]
    WORK.with(|w| {
        let mut x = w.get();
        x.stmts += stmts;
        x.fixed += fixed;
        w.set(x);
    });
    #[cfg(not(test))]
    let _ = (stmts, fixed);
}

/// `f()`, the value of cell `c` when no message changes it (`QSim::fixed_cell` of the simulator at `sim`), kept for
/// later reads while the frames of `sim`'s generation are open. The answer depends only on the patch, its wires, the
/// node that owns the cell and the cell's creation value; none of these changes while a plan is simulated (cells are
/// only appended, never removed or rewritten), so a kept answer is the one `f` would give again. A cell `c` that
/// does not exist yet (`exists` false) is never kept.
pub(super) fn fixed_memo(
    sim: usize,
    c: u32,
    exists: bool,
    f: impl FnOnce() -> Option<R>,
) -> Option<R> {
    let open = exists && FRAMES.with(|fr| fr.borrow().last().is_some_and(|t| t.sim == sim));
    if !open {
        count(0, 1);
        return f();
    }
    if let Some(r) = FIXED.with(|m| m.borrow().get(&c).copied()) {
        return r;
    }
    count(0, 1);
    let r = f();
    FIXED.with(|m| m.borrow_mut().insert(c, r));
    r
}

/// The address of a vector, the identity [`RFrame::body`] records.
pub(super) fn addr(v: &Vec<QStmt>) -> usize {
    v as *const Vec<QStmt> as usize
}

/// Start a frame generating into `body` after the statements of `caller` (moved into the frame), for the simulator
/// at `sim`; `proc` the proc and its parameters ([`RFrame::proc`], [`RFrame::params`]), `stash` as [`RFrame::stash`].
pub(super) fn push_frame(
    sim: usize,
    caller: &mut Vec<QStmt>,
    body: usize,
    proc: Option<(u32, Vec<QV>)>,
    stash: Option<super::QMemo>,
) {
    let (proc, params) = match proc {
        Some((p, ps)) => (Some(p), Some(ps)),
        None => (None, None),
    };
    FRAMES.with(|f| {
        let mut f = f.borrow_mut();
        if f.last().is_some_and(|t| t.sim != sim) {
            // a frame left by another simulator's generation (one that stopped by a panic): not this one's
            f.clear();
        }
        if f.is_empty() {
            FIXED.with(|m| m.borrow_mut().clear());
        }
        let caller_top = f.last().is_some_and(|t| t.body == addr(caller));
        f.push(RFrame {
            sim,
            caller: std::mem::take(caller),
            caller_top,
            body,
            params,
            proc,
            assume: Vec::new(),
            stash,
            seen: RefCell::new(FxMap::default()),
        });
    })
}

/// The questions proc `p` has asked so far, while the simulator at `sim` is generating it (`None`: it is not).
pub(super) fn live_assume(sim: usize, p: u32) -> Option<Vec<(RQ, R)>> {
    FRAMES.with(|f| {
        f.borrow()
            .iter()
            .rev()
            .find(|t| t.sim == sim && t.proc == Some(p))
            .map(|t| t.assume.clone())
    })
}

/// End the innermost frame: its caller's statements go back into `caller`; the questions it recorded and its
/// stashed memo are returned.
pub(super) fn pop_frame(caller: &mut Vec<QStmt>) -> (Vec<(RQ, R)>, Option<super::QMemo>) {
    FRAMES.with(|f| {
        let mut f = f.borrow_mut();
        let fr = f.pop().expect("an interval-fold frame");
        if f.is_empty() {
            FIXED.with(|m| m.borrow_mut().clear());
        }
        *caller = fr.caller;
        (fr.assume, fr.stash)
    })
}

/// Which cells a proc's body may write ([`QSim`] keeps one per pass-1 proc): `any` when it holds a statement that
/// may write cells this module does not follow.
#[derive(Clone, Debug, Default)]
pub(super) struct WSum {
    pub(super) any: bool,
    pub(super) cells: HashSet<CellId>,
}

/// How a statement may change the cells, as [`Res`] follows it.
enum Fx<'s> {
    /// No cell (and no local) changes.
    None,
    /// Only this cell may change (a `Store` is read by value, not through this).
    Writes(u32),
    /// Some cell this module does not follow may change.
    Any,
    If(&'s [QStmt], &'s [QStmt]),
    Call(u32, &'s [QV]),
}

fn fx(s: &QStmt) -> Fx<'_> {
    match s {
        QStmt::Let(_, QE::Rand(c) | QE::PdRand(c) | QE::PdArrRand(c)) => Fx::Writes((*c).untyped()),
        QStmt::Let(..) => Fx::None,
        QStmt::Store(c, _) => Fx::Writes((*c).untyped()),
        QStmt::If(_, a, b) => Fx::If(a, b),
        QStmt::Call { proc, args } => Fx::Call(*proc, args),
        // Output and the delays' own state (a scheduled message runs later, never inside this one).
        QStmt::Print { .. }
        | QStmt::HostSend { .. }
        | QStmt::Sched { .. }
        | QStmt::Clear(_)
        | QStmt::SetMs { .. }
        | QStmt::SetSamples { .. } => Fx::None,
        _ => Fx::Any,
    }
}

/// The write summary of a completed proc body, given its callees' summaries.
pub(super) fn wsum(body: &[QStmt], procs: &[WSum]) -> WSum {
    fn walk(b: &[QStmt], procs: &[WSum], w: &mut WSum) {
        for s in b {
            match fx(s) {
                Fx::None => {}
                Fx::Writes(c) => {
                    w.cells.insert(CellId::from_untyped(c));
                }
                Fx::Any => w.any = true,
                Fx::If(a, c) => {
                    walk(a, procs, w);
                    walk(c, procs, w);
                }
                Fx::Call(p, _) => match procs.get(p as usize) {
                    Some(q) => {
                        w.any |= q.any;
                        w.cells.extend(q.cells.iter().copied());
                    }
                    None => w.any = true,
                },
            }
        }
    }
    let mut w = WSum::default();
    walk(body, procs, &mut w);
    w
}

/// Where the statements before a sequence continue.
#[derive(Clone, Copy)]
enum Up<'a> {
    /// Nothing is known before it.
    None,
    /// The sequence runs after `pre`, which continues at `up` (an arm of a completed `If`).
    Seq(&'a [QStmt], &'a Up<'a>),
    /// A completed proc's body called after `pre` with these arguments.
    Call(&'a [QV], &'a [QStmt], &'a Up<'a>),
    /// The vector frame `k` generates into: it continues at the frame's caller.
    Frame(usize),
}

/// A backward scan of a sequence for a cell: the joined sets of the stores found on the paths that store it, and
/// whether some path reaches the sequence's start without one.
struct Scan {
    found: Option<R>,
    through: bool,
}

fn join_opt(a: Option<R>, b: Option<R>) -> Option<R> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.join(&y)),
        (x, None) => x,
        (None, y) => y,
    }
}

/// A fast hasher for the fold's maps, whose keys are small tuples of integers compared whole on lookup (the
/// multiply-rotate hash rustc uses for its own tables): the default SipHash took a large share of the fold's time.
#[derive(Default)]
struct FxHasher(u64);

impl std::hash::Hasher for FxHasher {
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.write_u64(*b as u64);
        }
    }
    fn write_u8(&mut self, i: u8) {
        self.write_u64(i as u64);
    }
    fn write_u32(&mut self, i: u32) {
        self.write_u64(i as u64);
    }
    fn write_usize(&mut self, i: usize) {
        self.write_u64(i as u64);
    }
    fn write_u64(&mut self, i: u64) {
        self.0 = (self.0.rotate_left(5) ^ i).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }
    fn finish(&self) -> u64 {
        self.0
    }
}

/// A map with [`FxHasher`].
type FxMap<K, V> = HashMap<K, V, std::hash::BuildHasherDefault<FxHasher>>;

/// [`Res::memo`]'s key: (a cell, not a local; its number; the statements before the point, as their address and
/// length; where they continue, [`uid`]; [`Res::depth`]).
type MemoKey = (bool, u32, usize, usize, u64, usize);

/// [`Res::mw`]'s key: (a sequence's address and length, the cell).
type MwKey = (usize, usize, u32);

/// Answers questions about the values of the code before a point.
pub(super) struct Res<'a> {
    frames: &'a [RFrame],
    procs: &'a [QProc],
    wr: &'a [WSum],
    /// The value of a cell no message ever changes (`QSim::fixed_cell`): what a cell holds where no store precedes.
    fixed: &'a dyn Fn(u32) -> Option<R>,
    /// The answers given across each proc frame (frame index, question, answer).
    pub(super) log: Vec<(usize, RQ, R)>,
    /// How many definitions the current question is nested in ([`Res::expr`]).
    depth: usize,
    /// The answers already found in this question, by (local or cell, its number, the statements before the point,
    /// where they continue, depth): an `If` whose arms both reach the code before it would read that code twice.
    memo: FxMap<MemoKey, Sub>,
    /// [`Res::may_write`]'s answers by (sequence, cell).
    mw: FxMap<MwKey, bool>,
}

/// An identity of `up` (where the statements before a sequence continue) for [`Res::memo`].
fn uid(up: &Up) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    match *up {
        Up::None => 0u8.hash(&mut h),
        Up::Seq(p, u) => (1u8, p.as_ptr() as usize, p.len(), uid(u)).hash(&mut h),
        Up::Call(a, p, u) => (
            2u8,
            a.as_ptr() as usize,
            a.len(),
            p.as_ptr() as usize,
            p.len(),
            uid(u),
        )
            .hash(&mut h),
        Up::Frame(k) => (3u8, k).hash(&mut h),
    }
    h.finish()
}

impl<'a> Res<'a> {
    fn frame_up(&self, k: usize) -> Up<'static> {
        if self.frames[k].caller_top && k > 0 {
            Up::Frame(k - 1)
        } else {
            Up::None
        }
    }

    fn may_write(&mut self, b: &[QStmt], c: u32) -> bool {
        let key = (b.as_ptr() as usize, b.len(), c);
        if let Some(w) = self.mw.get(&key) {
            return *w;
        }
        let mut w = false;
        let mut read = 0;
        for s in b {
            read += 1;
            w = match fx(s) {
                Fx::None => false,
                Fx::Writes(x) => x == c,
                Fx::Any => true,
                Fx::If(a, e) => self.may_write(a, c) || self.may_write(e, c),
                Fx::Call(p, _) => self
                    .wr
                    .get(p as usize)
                    .is_none_or(|w| w.any || w.cells.contains(&CellId::from_untyped(c))),
            };
            if w {
                break;
            }
        }
        count(read, 0);
        self.mw.insert(key, w);
        w
    }

    fn local(&mut self, l: u32, pre: &[QStmt], up: &Up) -> R {
        let key = (
            false,
            l,
            pre.as_ptr() as usize,
            pre.len(),
            uid(up),
            self.depth,
        );
        self.memoized(key, |s| s.local_in(l, pre, up))
    }

    /// `f`'s answer, kept in [`Res::memo`] by `key`. A kept answer also gives again the answers across proc frames
    /// it gave ([`Res::log`]), so the log of a question holds every answer its walk would give without the memo.
    fn memoized(&mut self, key: MemoKey, f: impl FnOnce(&mut Self) -> R) -> R {
        if let Some((r, log)) = self.memo.get(&key) {
            self.log.extend_from_slice(log);
            return *r;
        }
        let n = self.log.len();
        let r = f(self);
        let sub = dedup(&self.log[n..]);
        self.memo.insert(key, (r, sub));
        r
    }

    /// `f`'s answer to `q` about the end of frame `k`'s caller, kept with the frame across questions
    /// ([`RFrame::seen`]); a kept answer gives again its answers across proc frames, as [`Res::memoized`] does.
    fn at_frame(&mut self, k: usize, q: RQ, f: impl FnOnce(&mut Self) -> R) -> R {
        let frames = self.frames;
        let key = (q, self.depth);
        if let Some((r, log)) = frames[k].seen.borrow().get(&key) {
            self.log.extend_from_slice(log);
            return *r;
        }
        let n = self.log.len();
        let r = f(self);
        let sub = dedup(&self.log[n..]);
        frames[k].seen.borrow_mut().insert(key, (r, sub));
        r
    }

    fn cell(&mut self, c: u32, pre: &[QStmt], up: &Up) -> R {
        let key = (
            true,
            c,
            pre.as_ptr() as usize,
            pre.len(),
            uid(up),
            self.depth,
        );
        self.memoized(key, |s| s.cell_in(c, pre, up))
    }

    fn val(&mut self, v: &QV, pre: &[QStmt], up: &Up) -> R {
        match v {
            QV::K(k) => R::k(*k),
            QV::L(l) => self.local(*l, pre, up),
        }
    }

    fn local_in(&mut self, l: u32, pre: &[QStmt], up: &Up) -> R {
        let at = pre.iter().rposition(|s| match s {
            QStmt::Let(x, _) => *x == l,
            // a loop rebinds its carried locals each time round
            QStmt::Loop { carried, .. } => carried.contains(&l),
            QStmt::Reentrant { params, .. } => params.contains(&l),
            _ => false,
        });
        count((pre.len() - at.unwrap_or(0)) as u64, 0);
        if let Some(i) = at {
            return match &pre[i] {
                QStmt::Let(_, e) => self.expr(e, &pre[..i], up),
                _ => R::TOP,
            };
        }
        match *up {
            Up::None => R::TOP,
            Up::Seq(p, u) => self.local(l, p, u),
            Up::Call(args, p, u) => match args.get(l as usize) {
                Some(a) => self.val(a, p, u),
                None => R::TOP,
            },
            Up::Frame(k) => {
                let fu = self.frame_up(k);
                let frames = self.frames;
                let fr = &frames[k];
                match &fr.params {
                    None => self.at_frame(k, RQ::Local(l), |s| s.local(l, &fr.caller, &fu)),
                    Some(ps) => {
                        let r = match ps.get(l as usize) {
                            Some(QV::K(v)) => R::k(*v),
                            Some(QV::L(a)) => {
                                self.at_frame(k, RQ::Local(*a), |s| s.local(*a, &fr.caller, &fu))
                            }
                            None => return R::TOP,
                        };
                        self.log.push((k, RQ::Local(l), r));
                        r
                    }
                }
            }
        }
    }

    /// The set of a local's definition `e`, read after `pre`. Past [`MAX_EXPR_DEPTH`] nested definitions (each a
    /// `Let` an operand or a stored value leads to) it is TOP: the walk re-reads a definition once per use, so a long
    /// chain of uses would cost exponential time. The depth counts definitions, which both passes meet alike.
    fn expr(&mut self, e: &QE, pre: &[QStmt], up: &Up) -> R {
        if self.depth >= MAX_EXPR_DEPTH {
            return R::TOP;
        }
        self.depth += 1;
        let r = self.expr_in(e, pre, up);
        self.depth -= 1;
        r
    }

    fn expr_in(&mut self, e: &QE, pre: &[QStmt], up: &Up) -> R {
        match e {
            QE::Load(c) => self.cell((*c).untyped(), pre, up),
            QE::Bin(op, a, b) => {
                let (a, b) = (self.val(a, pre, up), self.val(b, pre, up));
                bin_r(*op, &a, &b)
            }
            QE::Floor(a) | QE::Ceil(a) => {
                let a = self.val(a, pre, up);
                let f = |x: f64| {
                    if matches!(e, QE::Floor(_)) {
                        x.floor()
                    } else {
                        x.ceil()
                    }
                };
                R {
                    iv: Iv {
                        lo: f(a.iv.lo),
                        hi: f(a.iv.hi),
                        nan: a.iv.nan,
                    },
                    int: true,
                }
            }
            // hvcc's draw: `(state >> 9) * 2^-23`, below 1
            QE::Rand(_) => R::range(0.0, (8_388_607.0 * HV_RANDOM_SCALE) as f64, false),
            // Pd's draw: an integer below its range `x_f` (the cell after the state; `pd_random_range`: `trunc(x_f)`
            // for `1 <= x_f < 2^31`, else 1)
            QE::PdRand(c) => {
                let f = self.cell((*c).untyped() + 1, pre, up).iv;
                // (a NaN range is 1, at or below every other)
                let top = if f.empty() || f.hi < 1.0 {
                    1.0
                } else {
                    f.hi.min(2_147_483_647.0).trunc()
                };
                // the draw leaves as the f32 it rounds to (`pdrandom.rs`): above 2^24 `top - 1` may round up
                R::range(0.0, ((top - 1.0) as f32) as f64, true)
            }
            _ => R::TOP,
        }
    }

    /// The set of cell `c`'s value after `pre` (continuing at `up`).
    fn cell_in(&mut self, c: u32, pre: &[QStmt], up: &Up) -> R {
        // a cell no message changes holds its creation value wherever it is read
        if let Some(r) = (self.fixed)(c) {
            return r;
        }
        let s = self.scan(c, pre, up);
        match (s.through, s.found) {
            (false, Some(r)) => r,
            (false, None) => R::TOP,
            (true, f) => {
                let r = self.cell_up(c, up);
                join_opt(f, Some(r)).expect("some")
            }
        }
    }

    fn cell_up(&mut self, c: u32, up: &Up) -> R {
        match *up {
            Up::None => R::TOP,
            Up::Seq(p, u) | Up::Call(_, p, u) => self.cell(c, p, u),
            Up::Frame(k) => {
                let fu = self.frame_up(k);
                let frames = self.frames;
                let fr = &frames[k];
                let r = self.at_frame(k, RQ::Cell(c), |s| s.cell(c, &fr.caller, &fu));
                if fr.params.is_some() {
                    self.log.push((k, RQ::Cell(c), r));
                }
                r
            }
        }
    }

    /// Scan `pre` backward for the writes of cell `c` (the stores' values read at their own point, continuing at
    /// `up`); a write this module does not follow gives TOP on its path.
    fn scan(&mut self, c: u32, pre: &[QStmt], up: &Up) -> Scan {
        let mut acc: Option<R> = None;
        for i in (0..pre.len()).rev() {
            count(1, 0);
            match fx(&pre[i]) {
                Fx::None => {}
                Fx::Writes(x) if x != c => {}
                Fx::Writes(_) => {
                    let r = match &pre[i] {
                        QStmt::Store(_, v) => self.val(v, &pre[..i], up),
                        _ => R::TOP,
                    };
                    return Scan {
                        found: join_opt(acc, Some(r)),
                        through: false,
                    };
                }
                Fx::Any => {
                    return Scan {
                        found: join_opt(acc, Some(R::TOP)),
                        through: false,
                    }
                }
                Fx::If(a, b) => {
                    if !self.may_write(a, c) && !self.may_write(b, c) {
                        continue;
                    }
                    let before = Up::Seq(&pre[..i], up);
                    let sa = self.scan(c, a, &before);
                    let sb = self.scan(c, b, &before);
                    acc = join_opt(acc, join_opt(sa.found, sb.found));
                    if !(sa.through || sb.through) {
                        return Scan {
                            found: acc,
                            through: false,
                        };
                    }
                }
                Fx::Call(p, args) => {
                    if !self.may_write(&pre[i..i + 1], c) {
                        continue;
                    }
                    let procs = self.procs;
                    let body = match procs.get(p as usize) {
                        Some(q) => &q.body[..],
                        None => {
                            return Scan {
                                found: join_opt(acc, Some(R::TOP)),
                                through: false,
                            }
                        }
                    };
                    let at = Up::Call(args, &pre[..i], up);
                    let s = self.scan(c, body, &at);
                    acc = join_opt(acc, s.found);
                    if !s.through {
                        return Scan {
                            found: acc,
                            through: false,
                        };
                    }
                }
            }
        }
        Scan {
            found: acc,
            through: true,
        }
    }
}

/// The answer to `q` at the end of `out` (the vector being generated) for the simulator at `sim` whose memo is `memo`
/// (pass 1; `None` in pass 0 or while a flat body sets it aside) and whose unchanging cells `fixed` gives: its set,
/// and the answers given across proc frames (to be recorded with those frames, [`record`]).
pub(super) fn ask(
    sim: usize,
    out: &Vec<QStmt>,
    q: RQ,
    memo: Option<&super::QMemo>,
    fixed: &dyn Fn(u32) -> Option<R>,
) -> (R, Vec<(usize, RQ, R)>) {
    FRAMES.with(|f| {
        let f = f.borrow();
        let frames: &[RFrame] = if f.last().is_some_and(|t| t.sim == sim) {
            &f
        } else {
            &[]
        };
        let memo = memo.or_else(|| frames.iter().rev().find_map(|t| t.stash.as_ref()));
        let (procs, wr): (&[QProc], &[WSum]) = match memo {
            Some(m) => (&m.procs, &m.wr),
            None => (&[], &[]),
        };
        let up = match frames.last() {
            Some(t) if t.body == addr(out) => Up::Frame(frames.len() - 1),
            _ => Up::None,
        };
        let mut res = Res {
            frames,
            procs,
            wr,
            fixed,
            log: Vec::new(),
            depth: 0,
            memo: MAPS.with(|m| std::mem::take(&mut m.borrow_mut().0)),
            mw: MAPS.with(|m| std::mem::take(&mut m.borrow_mut().1)),
        };
        let r = match q {
            RQ::Local(l) => res.local(l, out, &up),
            RQ::Cell(c) => res.cell(c, out, &up),
        };
        res.memo.clear();
        res.mw.clear();
        MAPS.with(|m| *m.borrow_mut() = (res.memo, res.mw));
        (r, res.log)
    })
}

/// Record answers given across proc frames ([`ask`]) with those frames.
pub(super) fn record(log: Vec<(usize, RQ, R)>) {
    if log.is_empty() {
        return;
    }
    FRAMES.with(|f| {
        let mut f = f.borrow_mut();
        for (k, q, r) in log {
            if let Some(fr) = f.get_mut(k) {
                if !fr.assume.iter().any(|(x, _)| *x == q) {
                    fr.assume.push((q, r));
                }
            }
        }
    })
}

#[cfg(test)]
#[path = "qrange_tests.rs"]
mod qrange_tests;

#[cfg(test)]
#[path = "qrange_cost_tests.rs"]
mod qrange_cost_tests;
