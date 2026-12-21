//! T4: the per-burst counting bound (a reset counter bounds the feeder).

use super::{
    body_lets, pd_delay_slots_max, pd_windows, range_facts, range_wild_cells, range_writes,
    restartable, rt_binop, sched_count, sr_cells, stmt_scheds, touches_delay, walk_stmts, BinOp,
    HashMap, HashSet, Iv, QCond, QDelay, QStmt, QTarget, RWrite, HV_DELAY_SLOTS, PD_LINE_CELLS, QE,
    QV, TIMED_SR_FLOOR_HZ,
};
use crate::control::CellId;
use pdlang_front::diag;
use pdlang_front::diag::Diag;

#[cfg(test)]
mod t4_tests;

/// REFUSES a plan body holding a [`QStmt::Loop`]. T4's
/// per-burst counting walk ([`T4Walk::walk`]) assumes a finite branching body with no run-time-counted loop; a loop
/// whose trip count is a host value would make its reset-counter bound unsound, so it refuses (never treating the
/// body as run once). Test-only: a real plan reaches T4 only through `bq_timing_bound`, on the copy of the plan in
/// which the cells a loop writes are unknown ([`super::bounds::loop_cells_unknown`]), and only when no loop body
/// holds a timed statement: a loop is then invisible to T4.
#[cfg(test)]
pub(super) fn t4_loop_refusal(body: &[QStmt]) -> Option<Diag> {
    super::sim::body_has_loop(body).then(|| {
        super::sim::loop_analysis_refusal("counting bound (the sends a reset counter lets through)")
    })
}

// ---- T4 -- a per-burst COUNTING bound (a reset counter bounds the feeder's dispatches
// between resets, a metro spaces the resets, a modulo counter gates the sends), proven for sr >= TIMED_SR_FLOOR_HZ ------
//
// docs/DESIGN-control-runtime.md section 43 (item 2, the rule). Switch ON only (it is
// reached through Rule I's declared ranges), LAST in the chain, only for a delay every earlier rule (Rule T included)
// refused.

/// T4's literals: what one arm of an `If` asserts about the current dispatch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum T4Lit {
    /// `Inc(c) <= R` for an R whose every value is <= the f64 bound (finite).
    Le(u32, f64),
    /// `ModBi(Inc(g), m)` has the bits of the integer `v` (|v| < |m|): Inc(g) == v (mod |m|).
    Hit(u32, i32, i32),
}

/// T4's abstract value of a local (or of a cell stored on the current path).
#[derive(Clone, Debug, PartialEq)]
pub(super) enum T4V {
    /// Exactly this f32.
    K(f32),
    /// Cell `c`'s value at the start of the body (no store into c before on any path).
    Old(u32),
    /// `Old(c) + 1.0f`.
    Inc(u32),
    /// `ModBi(Inc(g), K(m))`, m a non-zero integer.
    Phase(u32, i32),
    /// Exactly 1.0f or 0.0f: the truth of (literal, polarity); None = a 0 / 1 value of unknown truth.
    Bool(Option<T4Lit>, bool),
    Top,
}

/// A cell stored on the current path: on every path (its value), or on some paths only.
#[derive(Clone, Debug, PartialEq)]
enum T4Cell {
    Stored(T4V),
    Maybe,
}

/// One path-state of T4's walk of one body (the walk carries a SET of them, as Rule P's [`sched_count_ps`]: an `If`
/// whose truth a state does not know sends a copy down each arm, and the states are not met after it, so sibling
/// `If`s on an exclusive gate pair are never both taken on one path).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct T4St {
    env: HashMap<u32, T4Cell>,
    lits: Vec<(T4Lit, bool)>,
    /// the most Sched(X) on one path so far
    pub(super) sx: u32,
    /// the locals whose value depends on this path (a load of a cell stored on it, or such a local); every other
    /// local's value is the same on every path and lives in [`T4Walk::loc`]
    sloc: HashMap<u32, T4V>,
    /// Rule P's facts: the truth of an exclusive-pair gate cell's value at body entry (only read while the cell is
    /// not stored on the path)
    pt: HashMap<u32, bool>,
}

impl T4St {
    pub(super) fn new() -> T4St {
        T4St {
            env: HashMap::new(),
            lits: Vec::new(),
            sx: 0,
            sloc: HashMap::new(),
            pt: HashMap::new(),
        }
    }
}

/// An `If`'s condition for T4: decided for every run, or undecided with the literal each arm asserts (and the
/// exclusive-pair cell it tests, if any).
enum T4Dec {
    Taken(bool),
    Open(Option<(T4Lit, bool)>, Option<(T4Lit, bool)>, Option<u32>),
}

/// The most path-states T4's walk keeps apart; more are joined into one (sound, only less precise).
const T4_MAX_STATES: usize = 512;

/// What T4's walk of M's bodies found: per Sched(M) its re-arm guard (counter cell, R's largest value), per Sched(X)
/// its gate witness (counter cell, modulus, residue), and the most Sched(X) on one path.
type T4Walked = (Vec<Option<(u32, f64)>>, Vec<Option<(u32, i32, i32)>>, u32);

/// T4's path walk of feeder M's dispatch bodies (docs/DESIGN-control-runtime.md section 43): per Sched(M) its re-arm guard, per Sched(X) its gate witness.
pub(super) struct T4Walk<'a> {
    pub(super) x: u32,
    pub(super) m: u32,
    /// the counters whose every store must be the one increment of the path (the enforcing pass)
    pub(super) tracked: HashSet<u32>,
    /// Rule I's pass-1 intervals of this body's locals
    pub(super) iv: &'a HashMap<u32, Iv>,
    /// Rule P's exclusive gate pairs
    pub(super) pairs: &'a HashMap<u32, Vec<u32>>,
    /// the path-independent locals
    pub(super) loc: HashMap<u32, T4V>,
    pub(super) rearm: Vec<Option<(u32, f64)>>,
    pub(super) xw: Vec<Option<(u32, i32, i32)>>,
    pub(super) err: Option<String>,
}

impl T4Walk<'_> {
    fn val(&self, st: &T4St, v: &QV) -> T4V {
        match v {
            QV::K(k) => T4V::K(*k),
            QV::L(l) => st
                .sloc
                .get(l)
                .or_else(|| self.loc.get(l))
                .cloned()
                .unwrap_or(T4V::Top),
        }
    }

    /// The largest value of an operand (a constant, or Rule I's pass-1 interval of a local): finite, or None.
    fn hi_of(&self, v: &QV) -> Option<f64> {
        let iv = match v {
            QV::K(k) => Iv::k(*k),
            QV::L(l) => self.iv.get(l).cloned()?,
        };
        if iv.empty() || !iv.hi.is_finite() {
            None
        } else {
            Some(iv.hi)
        }
    }

    /// `Let(_, e)`'s value on this path, and whether it depends on the path (see [`T4St::sloc`]).
    fn on_let(&self, e: &QE, st: &T4St) -> (T4V, bool) {
        let dep = |v: &QV| matches!(v, QV::L(l) if st.sloc.contains_key(l));
        let d = match e {
            QE::Load(c) => st.env.contains_key(&c.untyped()),
            QE::Bin(_, a, b) => dep(a) || dep(b),
            QE::Floor(a) | QE::Ceil(a) | QE::Un(_, a) | QE::TabRead(_, a) => dep(a),
            QE::Expr(_, xs) | QE::PdExpr(_, xs) => xs.iter().any(dep),
            // Pd's clamped index; a run-time-written table's point, which a `StoreAt` earlier on
            // the path may have changed.
            QE::PdIdx(_, a) => dep(a),
            QE::CellAt(..) => true,
            // A loop over a run-time-written table's points (as `CellAt`).
            QE::CellRange(..) => true,
            // The control `tabread4` (over cells: as `CellAt`).
            QE::PdTab4(_, a) => dep(a),
            QE::Cell4(..) => true,
            // `array quantile`'s walk over the cells (as `CellRange`).
            QE::CellQuant(..) => true,
            // The readers of a table whose length is a run-time value (as `CellAt`).
            QE::CellAtL(..) | QE::CellRangeL(..) | QE::Cell4L(..) => true,
            _ => false,
        };
        (self.on_let_v(e, st), d)
    }

    fn on_let_v(&self, e: &QE, st: &T4St) -> T4V {
        match e {
            QE::Load(c) => match st.env.get(&c.untyped()) {
                Some(T4Cell::Stored(v)) => v.clone(),
                Some(T4Cell::Maybe) => T4V::Top,
                None => T4V::Old((*c).untyped()),
            },
            QE::Bin(op, a, b) => {
                let (va, vb) = (self.val(st, a), self.val(st, b));
                let le = |c: CellId, r: &QV| -> T4V {
                    match self.hi_of(r) {
                        Some(h) => T4V::Bool(Some(T4Lit::Le(c.untyped(), h)), true),
                        None => T4V::Bool(None, true),
                    }
                };
                match (op, &va, &vb) {
                    (BinOp::Add, T4V::Old(c), T4V::K(k)) | (BinOp::Add, T4V::K(k), T4V::Old(c))
                        if *k == 1.0 =>
                    {
                        T4V::Inc(*c)
                    }
                    (BinOp::ModBi, T4V::Inc(g), T4V::K(k))
                        if k.fract() == 0.0 && *k != 0.0 && k.abs() < 16777216.0 =>
                    {
                        T4V::Phase(*g, *k as i32)
                    }
                    (BinOp::Lte, T4V::Inc(c), _) | (BinOp::Lt, T4V::Inc(c), _) => {
                        le(CellId::from_untyped(*c), b)
                    }
                    (BinOp::Gte, _, T4V::Inc(c)) | (BinOp::Gt, _, T4V::Inc(c)) => {
                        le(CellId::from_untyped(*c), a)
                    }
                    (BinOp::Neq, T4V::Bool(l, p), T4V::K(z))
                    | (BinOp::Neq, T4V::K(z), T4V::Bool(l, p))
                        if *z == 0.0 =>
                    {
                        T4V::Bool(*l, *p)
                    }
                    (BinOp::Eq, T4V::Bool(l, p), T4V::K(z))
                    | (BinOp::Eq, T4V::K(z), T4V::Bool(l, p))
                        if *z == 0.0 =>
                    {
                        T4V::Bool(*l, !*p)
                    }
                    // Pd's pow / atan2 / log call libm too (target libm, not folded).
                    (op, T4V::K(x), T4V::K(y))
                        if !matches!(
                            op,
                            BinOp::Pow
                                | BinOp::Atan2
                                | BinOp::PdPow
                                | BinOp::PdAtan2
                                | BinOp::PdLog
                        ) =>
                    {
                        T4V::K(rt_binop(*op, *x, *y))
                    }
                    (
                        BinOp::Lt | BinOp::Lte | BinOp::Gt | BinOp::Gte | BinOp::Eq | BinOp::Neq,
                        _,
                        _,
                    ) => T4V::Bool(None, true),
                    _ => T4V::Top,
                }
            }
            _ => T4V::Top,
        }
    }

    fn decide(&self, c: &QCond, st: &T4St) -> T4Dec {
        match c {
            QCond::NonZero(v) => match self.val(st, v) {
                T4V::K(x) => T4Dec::Taken(x != 0.0),
                T4V::Bool(Some(l), p) => T4Dec::Open(Some((l, p)), Some((l, !p)), None),
                // Rule P: an exclusive-pair gate cell's entry value, its truth known or recorded per arm
                T4V::Old(g) if self.pairs.contains_key(&g) => match st.pt.get(&g) {
                    Some(t) => T4Dec::Taken(*t),
                    None => T4Dec::Open(None, None, Some(g)),
                },
                _ => T4Dec::Open(None, None, None),
            },
            QCond::BitsEq(v, h) => match self.val(st, v) {
                T4V::K(x) => T4Dec::Taken(x.to_bits() == *h),
                T4V::Phase(g, m) => {
                    let f = f32::from_bits(*h);
                    // (float) of an int: an integer, never -0.0, |.| < |m| ([Q5])
                    if f.is_finite()
                        && f.fract() == 0.0
                        && (f.abs() as i64) < (m as i64).abs()
                        && (f.to_bits() == *h)
                        && !(f == 0.0 && *h != 0)
                    {
                        let l = T4Lit::Hit(g, m, f as i32);
                        T4Dec::Open(Some((l, true)), Some((l, false)), None)
                    } else {
                        T4Dec::Taken(false)
                    }
                }
                T4V::Bool(l, p) => {
                    if *h == 1.0f32.to_bits() {
                        match l {
                            Some(l) => T4Dec::Open(Some((l, p)), Some((l, !p)), None),
                            None => T4Dec::Open(None, None, None),
                        }
                    } else if *h == 0.0f32.to_bits() {
                        match l {
                            Some(l) => T4Dec::Open(Some((l, !p)), Some((l, p)), None),
                            None => T4Dec::Open(None, None, None),
                        }
                    } else {
                        T4Dec::Taken(false)
                    }
                }
                _ => T4Dec::Open(None, None, None),
            },
            QCond::TabIn(..) => T4Dec::Open(None, None, None),
        }
    }

    /// Two path-states as one (sound: what holds on either): a cell stored on both with different values is stored
    /// with an unknown value, on one only maybe-stored; the literals and pair facts both hold, the larger count.
    fn join(a: T4St, b: T4St) -> T4St {
        let mut env = HashMap::new();
        let keys: HashSet<u32> = a.env.keys().chain(b.env.keys()).cloned().collect();
        for c in keys {
            let (x, y) = (a.env.get(&c), b.env.get(&c));
            let v = match (x, y) {
                (Some(p), Some(q)) if p == q => p.clone(),
                (Some(T4Cell::Stored(_)), Some(T4Cell::Stored(_))) => T4Cell::Stored(T4V::Top),
                _ => T4Cell::Maybe,
            };
            env.insert(c, v);
        }
        let lits = a
            .lits
            .iter()
            .filter(|l| b.lits.contains(l))
            .cloned()
            .collect();
        // a path-dependent local: kept where both agree, else Top (it overrides the shared value)
        let mut sloc = HashMap::new();
        let lk: HashSet<u32> = a.sloc.keys().chain(b.sloc.keys()).cloned().collect();
        for l in lk {
            let v = match (a.sloc.get(&l), b.sloc.get(&l)) {
                (Some(p), Some(q)) if p == q => p.clone(),
                _ => T4V::Top,
            };
            sloc.insert(l, v);
        }
        let pt =
            a.pt.iter()
                .filter(|(k, v)| b.pt.get(k) == Some(v))
                .map(|(k, v)| (*k, *v))
                .collect();
        T4St {
            env,
            lits,
            sx: a.sx.max(b.sx),
            sloc,
            pt,
        }
    }

    /// Merge equal states (the largest count); more than T4_MAX_STATES are joined into one.
    fn norm(sts: Vec<T4St>) -> Vec<T4St> {
        let mut out: Vec<T4St> = Vec::new();
        for s in sts {
            match out
                .iter_mut()
                .find(|o| o.env == s.env && o.lits == s.lits && o.sloc == s.sloc && o.pt == s.pt)
            {
                Some(o) => o.sx = o.sx.max(s.sx),
                None => out.push(s),
            }
        }
        if out.len() > T4_MAX_STATES {
            let mut it = out.into_iter();
            let first = it.next().expect("state");
            return vec![it.fold(first, T4Walk::join)];
        }
        out
    }

    pub(super) fn walk(&mut self, body: &[QStmt], mut sts: Vec<T4St>) -> Vec<T4St> {
        for s in body {
            if self.err.is_some() || sts.is_empty() {
                return sts;
            }
            if let QStmt::If(c, a, b) = s {
                let (mut sa, mut sb) = (Vec::new(), Vec::new());
                for st in sts.drain(..) {
                    match self.decide(c, &st) {
                        T4Dec::Taken(true) => sa.push(st),
                        T4Dec::Taken(false) => sb.push(st),
                        T4Dec::Open(lt, le, g) => {
                            let mut x = st.clone();
                            let mut y = st;
                            if let Some(l) = lt {
                                x.lits.push(l);
                            }
                            if let Some(l) = le {
                                y.lits.push(l);
                            }
                            if let Some(g) = g {
                                x.pt.insert(g, true);
                                for q in self.pairs.get(&g).into_iter().flatten() {
                                    x.pt.insert(*q, false);
                                }
                                y.pt.insert(g, false);
                            }
                            sa.push(x);
                            sb.push(y);
                        }
                    }
                }
                let mut ra = self.walk(a, sa);
                let rb = self.walk(b, sb);
                ra.extend(rb);
                sts = T4Walk::norm(ra);
                continue;
            }
            let mut next = Vec::with_capacity(sts.len());
            for st in sts.drain(..) {
                if let Some(st) = self.step(s, st) {
                    next.push(st);
                }
            }
            sts = next;
        }
        sts
    }

    /// One non-`If` statement on one path-state; None = an error was recorded.
    fn step(&mut self, s: &QStmt, mut st: T4St) -> Option<T4St> {
        {
            match s {
                QStmt::Let(l, e) => {
                    let (v, dep) = self.on_let(e, &st);
                    if dep {
                        st.sloc.insert(*l, v);
                    } else {
                        st.sloc.remove(l);
                        self.loc.insert(*l, v);
                    }
                }
                QStmt::Store(c, v) => {
                    let val = self.val(&st, v);
                    if self.tracked.contains(&c.untyped())
                        && (st.env.contains_key(&c.untyped()) || val != T4V::Inc((*c).untyped()))
                    {
                        self.err = Some(format!(
                            "T4: c{} is stored other than by one increment per dispatch",
                            c
                        ));
                        return None;
                    }
                    st.env.insert((*c).untyped(), T4Cell::Stored(val));
                }
                QStmt::Sched { delay, .. } if *delay == self.m => {
                    let w = st
                        .lits
                        .iter()
                        .filter_map(|(l, p)| match (l, p) {
                            (T4Lit::Le(c, h), true)
                                if st.env.get(c) == Some(&T4Cell::Stored(T4V::Inc(*c))) =>
                            {
                                Some((*c, *h))
                            }
                            _ => None,
                        })
                        .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
                    self.rearm.push(w);
                }
                QStmt::Sched { delay, .. } if *delay == self.x => {
                    let w = st.lits.iter().find_map(|(l, p)| match (l, p) {
                        (T4Lit::Hit(g, m, v), true)
                            if st.env.get(g) == Some(&T4Cell::Stored(T4V::Inc(*g))) =>
                        {
                            Some((*g, *m, *v))
                        }
                        _ => None,
                    });
                    self.xw.push(w);
                    st.sx += 1;
                }
                // a flush runs other bodies here (they may store any cell): not modelled
                QStmt::Flush(_) => {
                    self.err = Some("T4: a flush in M's body".into());
                    return None;
                }
                QStmt::Call { .. } => {
                    self.err = Some("T4: a Call in a flat body".into());
                    return None;
                }
                // a cell written other than by Store: its entry value is gone on this path
                QStmt::SetBits { cell, .. }
                | QStmt::PdSeed { cell, .. }
                | QStmt::HvPhase { cell, .. }
                | QStmt::SetInc { cell, .. } => {
                    if self.tracked.contains(&cell.untyped()) {
                        self.err = Some(format!("T4: counter c{} written by a non-Store", cell));
                        return None;
                    }
                    st.env.insert((*cell).untyped(), T4Cell::Stored(T4V::Top));
                }
                QStmt::PdTimerSet(c) => {
                    for cell in [*c, c.offset(1)] {
                        if self.tracked.contains(&cell.untyped()) {
                            self.err =
                                Some(format!("T4: counter c{} written by a non-Store", cell));
                            return None;
                        }
                        st.env.insert(cell.untyped(), T4Cell::Stored(T4V::Top));
                    }
                }
                QStmt::LineSet { cell, .. } | QStmt::LineStop(cell) => {
                    for i in 0..4 {
                        if self.tracked.contains(&(cell.untyped() + i)) {
                            self.err = Some(format!(
                                "T4: counter c{} written by a non-Store",
                                cell.untyped() + i
                            ));
                            return None;
                        }
                        st.env.insert(cell.untyped() + i, T4Cell::Stored(T4V::Top));
                    }
                }
                // A pd-mode control `line`'s non-Store writes.
                QStmt::PdLineRamp { cell: c, .. } | QStmt::PdLineInv(c) | QStmt::PdLineStop(c) => {
                    for cell in (*c).untyped()..(c.untyped() + PD_LINE_CELLS) {
                        if self.tracked.contains(&cell) {
                            self.err =
                                Some(format!("T4: counter c{} written by a non-Store", cell));
                            return None;
                        }
                        st.env.insert(cell, T4Cell::Stored(T4V::Top));
                    }
                }
                _ => {}
            }
        }
        if let QStmt::Let(_, QE::Rand(c) | QE::PdRand(c) | QE::PdArrRand(c)) = s {
            if self.tracked.contains(&c.untyped()) {
                self.err = Some(format!("T4: counter c{} written by a non-Store", c));
                return None;
            }
            st.env.insert((*c).untyped(), T4Cell::Stored(T4V::Top));
        }
        Some(st)
    }
}

/// T4.2: in a reset body, every store into `c` is an integral constant and every Sched(m) follows one on its path.
/// Returns the range [lo, hi] of c's value at the END of the paths that stored it (None = no path stores it), or Err.
pub(super) fn t4_reset_walk(
    body: &[QStmt],
    c: CellId,
    m: u32,
    st: Option<(f32, f32, bool)>,
) -> Result<Option<(f32, f32, bool)>, Diag> {
    // st: Some((lo, hi, must)) = stored on some path (must: on every path) with these values; None = not stored
    let mut st = st;
    for s in body {
        match s {
            QStmt::Store(cc, v) if *cc == c => {
                let QV::K(k) = v else {
                    return Err(diag!("T4: a reset stores a non-constant into c{}", c));
                };
                if k.fract() != 0.0 || k.abs() > 1048576.0 {
                    return Err(diag!("T4: a reset stores {} into c{}", k, c));
                }
                st = Some((*k, *k, true));
            }
            QStmt::Sched { delay, .. } if *delay == m => {
                if !matches!(st, Some((_, _, true))) {
                    return Err(diag!(
                        "T4: a Sched(d{}) outside its bodies without a reset of c{} before it",
                        m,
                        c
                    ));
                }
            }
            QStmt::If(_, a, b) => {
                let ra = t4_reset_walk(a, c, m, st)?;
                let rb = t4_reset_walk(b, c, m, st)?;
                st = match (ra, rb) {
                    (None, None) => None,
                    (Some(p), None) | (None, Some(p)) => Some((p.0, p.1, false)),
                    (Some(p), Some(q)) => Some((p.0.min(q.0), p.1.max(q.1), p.2 && q.2)),
                };
            }
            QStmt::Call { .. } => return Err("T4: a Call in a flat body".into()),
            _ => {}
        }
    }
    Ok(st)
}

/// T4 for delay `x` (docs/DESIGN-control-runtime.md section 43): Ok((bound, needs the sr floor)) or Err(the first condition that fails).
/// `pd` = Some(sample clock) in libpd / pdlang mode (the reset metro's period in ms, the phase split and
/// the pd-mode cap, [`super::pipebound`]); None = hvcc mode, unchanged.
#[allow(clippy::too_many_arguments)]
pub(super) fn timing_bound_count_why(
    targets: &[QTarget],
    cells: &[f32],
    delays: &[QDelay],
    x: usize,
    pairs: &HashMap<u32, Vec<u32>>,
    ext: &HashSet<CellId>,
    ranges: &HashMap<u32, (f32, f32)>,
    pd: Option<bool>,
) -> Result<(u32, bool), Diag> {
    let xd = x as u32;
    if targets.is_empty() {
        return Err("no targets".into());
    }
    // T4.0: the one feeding delay M; X scheduled only in M's bodies; no flush reaches X or M; M restartable.
    let mut feeders: HashSet<u32> = HashSet::new();
    for t in &targets[1..] {
        if sched_count(&t.body, xd) > 0 {
            match t.delay {
                Some(d) => {
                    feeders.insert(d);
                }
                None => return Err("X is scheduled by a host / env body".into()),
            }
        }
    }
    if feeders.len() != 1 {
        return Err(diag!("{} feeding delays", feeders.len()));
    }
    let m = *feeders.iter().next().unwrap();
    if m == xd {
        return Err("X feeds itself".into());
    }
    if sched_count(&targets[0].body, xd) > 0 {
        return Err("X is scheduled by target 0".into());
    }
    for t in targets {
        let mut all = Vec::new();
        walk_stmts(&t.body, true, &mut all);
        for (s, _) in all {
            if let QStmt::Flush(e) = s {
                if *e == xd
                    || *e == m
                    || targets.iter().filter(|u| u.delay == Some(*e)).any(|u| {
                        touches_delay(targets, &u.body, xd, 0)
                            || touches_delay(targets, &u.body, m, 0)
                    })
                {
                    return Err("a flush reaches X or M".into());
                }
            }
        }
    }
    if !restartable(targets, m) {
        return Err(diag!(
            "T1: a Sched(d{}) without a Clear before it on some path",
            m
        ));
    }
    let facts1 =
        range_facts(targets, cells, ext, ranges).ok_or("no interval fixed point (pass 1)")?;
    // T4.1: the discovery walk of M's bodies (witnesses), then the enforcing walk (the counters' stores).
    let mbodies: Vec<usize> = (0..targets.len())
        .filter(|ti| targets[*ti].delay == Some(m))
        .collect();
    let empty = HashMap::new();
    let run = |tracked: &HashSet<u32>| -> Result<T4Walked, Diag> {
        let (mut rearm, mut xw, mut sx) = (Vec::new(), Vec::new(), 0u32);
        for ti in &mbodies {
            let mut w = T4Walk {
                x: xd,
                m,
                tracked: tracked.clone(),
                iv: facts1.loc.get(*ti).unwrap_or(&empty),
                pairs,
                loc: HashMap::new(),
                rearm: Vec::new(),
                xw: Vec::new(),
                err: None,
            };
            let sts = w.walk(&targets[*ti].body, vec![T4St::new()]);
            if let Some(e) = w.err {
                return Err(e.into());
            }
            rearm.extend(w.rearm);
            xw.extend(w.xw);
            sx = sts.iter().map(|s| s.sx).fold(sx, u32::max);
        }
        Ok((rearm, xw, sx))
    };
    let (rearm, xw, sx) = run(&HashSet::new())?;
    if rearm.is_empty() {
        return Err("T4: M never re-arms itself (no burst to count)".into());
    }
    let mut cc: Option<u32> = None;
    let mut rhi = f64::NEG_INFINITY;
    for w in &rearm {
        let Some((c, h)) = w else {
            return Err(diag!("T4: a re-arm of d{} without a counter guard", m));
        };
        if cc.is_some() && cc != Some(*c) {
            return Err("T4: two counters guard M's re-arms".into());
        }
        cc = Some(*c);
        rhi = rhi.max(*h);
    }
    let c = cc.unwrap();
    let gate = match xw.first() {
        Some(Some(g)) if xw.iter().all(|w| w.as_ref() == Some(g)) && g.0 != c => Some(*g),
        _ => None,
    };
    let mut tracked: HashSet<u32> = [c].into_iter().collect();
    if let Some((g, _, _)) = gate {
        tracked.insert(g);
    }
    run(&tracked)?;
    // T4.2: the resets, and the counters' cells.
    let wild = range_wild_cells(targets, ext);
    for k in &tracked {
        if wild.contains(&CellId::from_untyped(*k)) {
            return Err(diag!("T4: counter c{} is not a plain Store cell", k));
        }
    }
    let init = |k: CellId| cells.get(k.index()).cloned().unwrap_or(f32::NAN);
    if init(CellId::from_untyped(c)).fract() != 0.0
        || init(CellId::from_untyped(c)).abs() > 1048576.0
    {
        return Err(diag!(
            "T4: counter c{}'s init {}",
            c,
            init(CellId::from_untyped(c))
        ));
    }
    let mut kmin = f64::INFINITY;
    let mut p: Option<u32> = None;
    for (ti, t) in targets.iter().enumerate() {
        if t.delay == Some(m) {
            continue;
        }
        let mut all = Vec::new();
        walk_stmts(&t.body, true, &mut all);
        let mut stores_c = false;
        for (s, _) in &all {
            match s {
                QStmt::Store(k, _) if gate.map(|g| g.0) == Some((*k).untyped()) => {
                    return Err(diag!(
                        "T4: the gate counter c{} is stored outside M's bodies",
                        k
                    ))
                }
                QStmt::Store(k, _) if *k == CellId::from_untyped(c) => stores_c = true,
                _ => {}
            }
        }
        if !stores_c && sched_count(&t.body, m) == 0 {
            continue;
        }
        if ti != 0 {
            match t.delay {
                Some(d) if d != m && d != xd && (p.is_none() || p == Some(d)) => p = Some(d),
                _ => {
                    return Err(diag!(
                        "T4: t{} resets c{} / schedules M outside target 0 and one metro",
                        ti,
                        c
                    ))
                }
            }
        }
        if let Some((lo, _, _)) = t4_reset_walk(&t.body, CellId::from_untyped(c), m, None)? {
            kmin = kmin.min(lo as f64);
        }
    }
    if !kmin.is_finite() {
        return Err(diag!("T4: nothing resets c{}", c));
    }
    if !rhi.is_finite() || rhi.abs() >= 8388608.0 {
        return Err(diag!("T4: the re-arm bound {}", rhi));
    }
    let j = (rhi.floor() - kmin + 1.0).max(1.0);
    if j > 1048576.0 {
        return Err(diag!("T4: {} dispatches per reset", j));
    }
    // T4.5's gate: the counter's init and its saturated value.
    if let Some((g, gm, gv)) = gate {
        if init(CellId::from_untyped(g)).fract() != 0.0
            || init(CellId::from_untyped(g)).abs() > 16777216.0
        {
            return Err(diag!(
                "T4: gate counter c{}'s init {}",
                g,
                init(CellId::from_untyped(g))
            ));
        }
        if rt_binop(BinOp::ModBi, 16777216.0, gm as f32).to_bits() == (gv as f32).to_bits() {
            return Err("T4: a saturated gate counter would pass every message".into());
        }
    }
    // T4.4: X's largest delay, the resets' spacing.
    let mut lets_of: Vec<HashMap<u32, QE>> = Vec::new();
    for t in targets {
        let mut mm = HashMap::new();
        body_lets(&t.body, &mut mm);
        lets_of.push(mm);
    }
    let (sr_ok, sr_t0) = sr_cells(targets, &lets_of);
    let mut writes: Vec<RWrite> = Vec::new();
    for (ti, t) in targets.iter().enumerate() {
        let mut ready = HashSet::new();
        range_writes(
            &t.body,
            ti,
            true,
            &lets_of[ti],
            &sr_ok,
            &sr_t0,
            &mut ready,
            &mut writes,
        );
    }
    let ivof = |ti: usize, v: &QV| -> Option<Iv> {
        match v {
            QV::K(k) => Some(Iv::k(*k)),
            QV::L(l) => facts1.loc[ti].get(l).cloned(),
        }
    };
    if let Some(sclock) = pd {
        // pd mode. P's period in ms from its creation value and its feasible writes, the
        // phase split (pipebound.rs); one window per phase, each counted as T4.5 counts its one window.
        let n_es: Vec<f64> = match p {
            None => vec![1.0],
            Some(p) => {
                if !restartable(targets, p) {
                    return Err(diag!("T4: the reset metro d{} is not restartable", p));
                }
                let wild = range_wild_cells(targets, ext);
                pd_windows(targets, delays, &facts1.loc, &wild, xd, p, sclock)
                    .map_err(|e| format!("T4 (pd): {}", e))?
                    .counts
            }
        };
        let mut b = 0.0;
        for n_e in &n_es {
            let n = (n_e + 1.0) * j;
            b += match gate {
                Some((_, gm, _)) => sx as f64 * (n / (gm.unsigned_abs() as f64)).ceil(),
                None => sx as f64 * n,
            };
        }
        return if b <= pd_delay_slots_max() as f64 {
            Ok((b as u32, p.is_some() && sclock))
        } else {
            Err(diag!(
                "T4 (pd): bound {} > {} (windows {:?}, dispatches per reset {}, gate {:?}, sends per dispatch {})",
                b, pd_delay_slots_max(), n_es, j, gate, sx
            ))
        };
    }
    let dx = delays.get(x).ok_or("no such delay")?;
    if dx.unit != 1.0 {
        return Err("a clock with a creation time unit is not proven".into());
    }
    let xms = dx.init_ms;
    if !xms.is_finite() {
        return Err("non-finite init delay".into());
    }
    let mut hi_x = (xms as f64).max(0.0);
    for w in writes.iter().filter(|w| w.delay == xd) {
        if !w.ms {
            return Err("X's delay written in samples".into());
        }
        let iv = ivof(w.target, &w.v).unwrap_or(Iv::TOP);
        if iv.empty() && !iv.nan {
            continue;
        }
        if iv.nan {
            return Err(diag!("X's write in t{} may be NaN", w.target));
        }
        hi_x = hi_x.max(iv.hi);
    }
    let lim = 4294967296.0 / 192.0;
    if !hi_x.is_finite() || hi_x >= lim {
        return Err(diag!("X's largest delay {} ms", hi_x));
    }
    let r_f = TIMED_SR_FLOOR_HZ / 1000.0;
    let n_e = match p {
        None => 1.0,
        Some(p) => {
            // P: Rule T's T2 conditions on the metro (restartable, metro.pd's form, target 0 writes it first)
            if !restartable(targets, p) {
                return Err(diag!("T4: the reset metro d{} is not restartable", p));
            }
            let mut lo_b = f64::INFINITY;
            for w in writes.iter().filter(|w| w.delay == p) {
                let Some(b) = (if w.ms { None } else { w.metro_base.as_ref() }) else {
                    return Err(diag!(
                        "T4: d{}'s delay is not written in metro.pd's form",
                        p
                    ));
                };
                let iv = ivof(w.target, b).unwrap_or(Iv::TOP);
                if iv.nan || !iv.lo.is_finite() || !iv.hi.is_finite() || iv.lo <= 0.0 {
                    return Err(diag!("T4: d{}'s period {:?} ms", p, iv));
                }
                lo_b = lo_b.min(iv.lo);
            }
            if !lo_b.is_finite() {
                return Err(diag!("T4: d{}'s period is never written", p));
            }
            let t0w: Vec<&QV> = writes
                .iter()
                .filter(|w| w.target == 0 && w.top && w.delay == p && w.metro_base.is_some())
                .map(|w| &w.v)
                .collect();
            let mut written = false;
            for s in &targets[0].body {
                if let QStmt::SetSamples { delay, v } = s {
                    if *delay == p && t0w.contains(&v) {
                        written = true;
                    }
                }
                if stmt_scheds(s, p) && !written {
                    return Err(diag!(
                        "T4: target 0 schedules d{} before writing its period",
                        p
                    ));
                }
            }
            let den = lo_b * r_f * (1.0 - 1e-5) - 1.0;
            if den < 1.0 {
                return Err(diag!(
                    "T4: d{}'s period {} ms gives no spacing at the floor",
                    p,
                    lo_b
                ));
            }
            (hi_x * r_f * (1.0 + 1e-9) / den).floor() + 1.0
        }
    };
    // T4.5: the bound.
    let n = (n_e + 1.0) * j;
    let b = match gate {
        Some((_, gm, _)) => sx as f64 * (n / (gm.unsigned_abs() as f64)).ceil(),
        None => sx as f64 * n,
    };
    if b <= HV_DELAY_SLOTS as f64 {
        Ok((b as u32, p.is_some()))
    } else {
        Err(diag!(
            "T4: bound {} > 8 (resets per window {}, dispatches per reset {}, gate {:?}, sends per dispatch {}, hi_x {} ms)",
            b, n_e, j, gate, sx, hi_x
        ))
    }
}

/// T4 (docs/DESIGN-control-runtime.md section 43): the pending bound of delay `x` (and whether it needs sr >= TIMED_SR_FLOOR_HZ), if it holds.
#[allow(clippy::too_many_arguments)]
pub(super) fn timing_bound_count(
    targets: &[QTarget],
    cells: &[f32],
    delays: &[QDelay],
    x: usize,
    pairs: &HashMap<u32, Vec<u32>>,
    ext: &HashSet<CellId>,
    ranges: &HashMap<u32, (f32, f32)>,
    pd: Option<bool>,
) -> Option<(u32, bool)> {
    timing_bound_count_why(targets, cells, delays, x, pairs, ext, ranges, pd).ok()
}
