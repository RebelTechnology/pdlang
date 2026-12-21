//! Rule I: the pending bound under the declared parameter ranges (`Iv`, `RangeFacts`).

use super::{
    decide_cond, meet_paths, non_store_cells, BinOp, CellOp, HashMap, HashSet, PathSets, QCond,
    QStmt, QTarget, TWalk, QE, QV,
};

/// REFUSES a plan body holding a [`QStmt::Loop`]. Rule I's
/// interval analysis ([`range_walk`]) joins over a finite branching body; a run-time-counted loop has no fixed
/// iteration count, so its range facts would be unsound, and it refuses (never treating the body as run once).
/// Test-only: a real plan reaches Rule I only through `bq_timing_bound` and the pd-mode `makefilename` domains, both
/// on the copy of the plan in which the cells a loop writes are unknown ([`super::bounds::loop_cells_unknown`]), and
/// only when no loop body holds a timed statement: the facts then miss nothing a loop does.
#[cfg(test)]
pub(super) fn range_loop_refusal(body: &[QStmt]) -> Option<pdlang_front::diag::Diag> {
    super::sim::body_has_loop(body).then(|| super::sim::loop_analysis_refusal(RANGE_ANALYSIS))
}

/// The range analysis's name in a loop-analysis refusal (`sim::LOOP_ANALYSIS_REFUSAL`), in the patch's terms: what
/// it bounds.
pub(super) const RANGE_ANALYSIS: &str =
    "range analysis (each value's range from the parameters' declared ranges)";

// ---- Rule I -- the pending bound under the DECLARED parameter range ------
//
// docs/DESIGN-control-runtime.md section 41. The DEFAULT (see below). Only
// where the count and the timing (docs/DESIGN-control-runtime.md section 16) / Rule R bounds all refused. An interval
// analysis whose ONLY bounded non-constant sources are the payloads of host targets of PARAMETER_IN
// receivers with a finite declared [min, max] (the assumption under test: hvcc does not clamp them), then section 14a's
// window bound with X's largest delay and M's smallest period taken from the intervals.

//
// ---- the declared range is a HOST CONTRACT
// (docs/STATE-ABI.md "Host parameter ranges are a host contract") and Rules I / T / T4 run BY DEFAULT. The variable
// is only an INTERNAL, measurement-only OPT-OUT: PDLANG_ASSUME_PARAM_RANGE=0 turns the range assumption
// off. Not a public flag; any other value, or unset, = the default (ON). Emitted code is
// unchanged for every patch that compiled before; the 8 kHz sample-rate floor (QueuePlan::sr_floor) is unchanged.

/// The INTERNAL opt-out of the range contract (measurement only; not a public flag, not part of the ABI).
pub(crate) const ASSUME_PARAM_RANGE_ENV: &str = "PDLANG_ASSUME_PARAM_RANGE";

#[cfg(test)]
thread_local! {
    /// Unit tests set the switch per test thread (never through the process environment, which tests share).
    pub(super) static RANGE_SWITCH_TEST: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Does this process assume the declared host-parameter ranges (Rules I / T / T4)? Yes unless the internal
/// opt-out `PDLANG_ASSUME_PARAM_RANGE=0` is set.
pub(crate) fn assume_param_range() -> bool {
    #[cfg(test)]
    if let Some(v) = RANGE_SWITCH_TEST.with(|c| c.get()) {
        return v;
    }
    range_switch_from(std::env::var(ASSUME_PARAM_RANGE_ENV).ok().as_deref())
}

/// The switch's value for an environment value (`None` = unset): only `"0"` opts out.
pub(super) fn range_switch_from(v: Option<&str>) -> bool {
    v != Some("0")
}

/// A set of f32 run-time values: every non-NaN value lies in [lo, hi] (held as f64, but every bound is an f32 value
/// or an infinity; a value may BE an infinity when the bound is infinite); `nan`: the value may be NaN. lo > hi = no
/// non-NaN value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Iv {
    pub(crate) lo: f64,
    pub(crate) hi: f64,
    pub(crate) nan: bool,
}

impl Iv {
    pub(crate) const TOP: Iv = Iv {
        lo: f64::NEG_INFINITY,
        hi: f64::INFINITY,
        nan: true,
    };
    pub(super) const EMPTY: Iv = Iv {
        lo: f64::INFINITY,
        hi: f64::NEG_INFINITY,
        nan: false,
    };
    pub(crate) fn k(v: f32) -> Iv {
        if v.is_nan() {
            Iv {
                nan: true,
                ..Iv::EMPTY
            }
        } else {
            Iv {
                lo: v as f64,
                hi: v as f64,
                nan: false,
            }
        }
    }
    pub(super) fn range(lo: f64, hi: f64) -> Iv {
        Iv { lo, hi, nan: false }
    }
    pub(super) fn empty(&self) -> bool {
        self.lo > self.hi
    }
    pub(crate) fn join(&self, o: &Iv) -> Iv {
        Iv {
            lo: self.lo.min(o.lo),
            hi: self.hi.max(o.hi),
            nan: self.nan || o.nan,
        }
    }
    fn has(&self, v: f64) -> bool {
        self.lo <= v && v <= self.hi
    }
    /// The corner rule of `f` over the four corners, computed IN f32 (every bound is an f32 value or an infinity, so
    /// the casts are exact): one correctly rounded f32 operation is monotone in each operand on each region where the
    /// exact operation is (round-to-nearest is monotone), so its extremes over the box are the rounded corners --
    /// exactly what rt_binop / hvcc's C compute for those operands. A NaN corner (inf - inf, 0 * inf, inf / inf)
    /// gives TOP.
    fn corners(a: &Iv, b: &Iv, f: &dyn Fn(f32, f32) -> f32) -> Iv {
        let (al, ah, bl, bh) = (a.lo as f32, a.hi as f32, b.lo as f32, b.hi as f32);
        let cs = [f(al, bl), f(al, bh), f(ah, bl), f(ah, bh)];
        if cs.iter().any(|c| c.is_nan()) {
            return Iv::TOP;
        }
        let lo = cs.iter().map(|c| *c as f64).fold(f64::INFINITY, f64::min);
        let hi = cs
            .iter()
            .map(|c| *c as f64)
            .fold(f64::NEG_INFINITY, f64::max);
        Iv {
            lo,
            hi,
            nan: a.nan || b.nan,
        }
    }
    /// rt_binop over intervals (sound: the result covers rt_binop of every pair of covered values).
    pub(crate) fn bin(op: BinOp, a: &Iv, b: &Iv) -> Iv {
        match op {
            BinOp::Lt | BinOp::Lte | BinOp::Gt | BinOp::Gte | BinOp::Eq | BinOp::Neq => {
                Iv::range(0.0, 1.0)
            }
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Max | BinOp::Min => {
                if a.empty() || b.empty() {
                    // one side has no non-NaN value: NaN (or nothing) for + - * /; max / min return the other side
                    return match op {
                        BinOp::Max | BinOp::Min if a.empty() && !b.empty() => Iv {
                            nan: b.nan || a.nan,
                            ..*b
                        },
                        BinOp::Max | BinOp::Min if b.empty() && !a.empty() => Iv {
                            nan: a.nan || b.nan,
                            ..*a
                        },
                        _ => Iv {
                            nan: a.nan || b.nan,
                            ..Iv::EMPTY
                        },
                    };
                }
                match op {
                    BinOp::Add => {
                        let mut r = Iv::corners(a, b, &|x, y| x + y);
                        r.nan |= (a.hi == f64::INFINITY && b.lo == f64::NEG_INFINITY)
                            || (a.lo == f64::NEG_INFINITY && b.hi == f64::INFINITY);
                        r
                    }
                    BinOp::Sub => {
                        let mut r = Iv::corners(a, b, &|x, y| x - y);
                        r.nan |= (a.hi == f64::INFINITY && b.hi == f64::INFINITY)
                            || (a.lo == f64::NEG_INFINITY && b.lo == f64::NEG_INFINITY);
                        r
                    }
                    BinOp::Mul => {
                        let inf = |v: &Iv| v.lo.is_infinite() || v.hi.is_infinite();
                        let mut r = Iv::corners(a, b, &|x, y| x * y);
                        r.nan |= (a.has(0.0) && inf(b)) || (b.has(0.0) && inf(a));
                        r
                    }
                    BinOp::Div => {
                        // hvcc: `k != 0 ? f / k : 0` -- a divisor that may be 0 (or tiny) is not bounded here
                        if b.has(0.0) {
                            return Iv::TOP;
                        }
                        let inf = |v: &Iv| v.lo.is_infinite() || v.hi.is_infinite();
                        let mut r = Iv::corners(a, b, &|x, y| x / y);
                        r.nan |= inf(a) && inf(b);
                        r
                    }
                    BinOp::Max | BinOp::Min => {
                        let mx = op == BinOp::Max;
                        let f = |x: f64, y: f64| if mx { x.max(y) } else { x.min(y) };
                        let mut r = Iv {
                            lo: f(a.lo, b.lo),
                            hi: f(a.hi, b.hi),
                            nan: a.nan || b.nan,
                        };
                        // fmaxf / fminf: a NaN operand yields the OTHER operand
                        if a.nan {
                            r = r.join(b);
                        }
                        if b.nan {
                            r = r.join(a);
                        }
                        r
                    }
                    _ => Iv::TOP,
                }
            }
            BinOp::ModBi | BinOp::PdModUni => Iv::int_mod(op, a, b),
            _ => Iv::TOP,
        }
    }

    /// `%` (`ModBi`: `(int) f % (int) k`, 0 for `(int) k == 0`; C's remainder, the sign of `f`) and Pd's `mod`
    /// (`PdModUni`: `n2 = |(int) k|`, 0 -> 1, the remainder made non-negative) over intervals, for a divisor
    /// inside the int range (otherwise TOP): every remainder is below the largest `|(int) k|` in magnitude, and
    /// `%`'s is non-negative for a dividend in `[0, 2^31)`. Neither is NaN.
    fn int_mod(op: BinOp, a: &Iv, b: &Iv) -> Iv {
        let lim = 2_147_483_648.0;
        if b.nan || b.empty() || !(b.lo > -lim && b.hi < lim) {
            return Iv::TOP;
        }
        let m = b.lo.trunc().abs().max(b.hi.trunc().abs());
        // The int remainder's largest magnitude, as the f32 it rounds to (above 2^24 that may be `m` itself).
        let top = (((m - 1.0).max(0.0)) as f32) as f64;
        if op == BinOp::PdModUni {
            return Iv::range(0.0, top);
        }
        let lo = if !a.nan && !a.empty() && a.lo >= 0.0 && a.hi < lim {
            0.0
        } else {
            -top
        };
        Iv::range(lo, top)
    }
}

/// The intervals Rule I reads: per target, every local's interval (locals are defined once per target).
pub(crate) struct RangeFacts {
    pub(crate) loc: Vec<HashMap<u32, Iv>>,
}

/// Cells whose `cells` value is not what a load reads (signal-side cells) or that something other than `Store`
/// writes: always TOP.
pub(super) fn range_wild_cells(targets: &[QTarget], ext: &HashSet<u32>) -> HashSet<u32> {
    let mut w: HashSet<u32> = ext.clone();
    for t in targets {
        non_store_cells(&t.body, &mut w);
        store_at_cells(&t.body, &mut w);
    }
    w
}

/// The cells a `StoreAt` writes (its whole `base .. base + len` span): a dynamic index writes an unknown one of
/// them, so a load reads any value the span can hold (TOP) and a plain `Store` that copies the span -- Pd's
/// `text` line shift, which reads one slot and writes another -- does not propagate a value the analysis could
/// pin. Without this the shift's load/store chain and the growing line count oscillate under widening and
/// [`range_facts`] gives up, which opens an unrelated bounded input (a counter into a `makefilename`).
fn store_at_cells(body: &[QStmt], out: &mut HashSet<u32>) {
    for s in body {
        match s {
            QStmt::StoreAt { base, len, .. }
            | QStmt::Fill { base, len, .. }
            | QStmt::Normalize { base, len, .. } => {
                out.extend((*base).untyped()..(base.untyped() + len))
            }
            QStmt::If(_, a, b) => {
                store_at_cells(a, out);
                store_at_cells(b, out);
            }
            _ => {}
        }
    }
}

/// One walk of a flat body for [`range_facts`]. `t0`: Some(cell state) = target 0, flow-sensitive from the exact
/// init values (a store replaces; an `If` its operand's interval decides walks only the taken arm, any other joins
/// its arms); None = any other body (a load reads `global`, a store is joined into `stores`). Err(()) = a `Flush` in
/// target 0 (a flushed body would run inside it): the rule gives up.
#[allow(clippy::too_many_arguments)]
pub(super) fn range_walk(
    body: &[QStmt],
    loc: &mut HashMap<u32, Iv>,
    t0: &mut Option<HashMap<u32, Iv>>,
    global: &HashMap<u32, Iv>,
    wild: &HashSet<u32>,
    pay: &[Iv],
    stores: &mut HashMap<u32, Iv>,
    pays: &mut HashMap<u32, Vec<Iv>>,
    tw: &mut Option<TWalk>,
) -> Result<(), ()> {
    let val = |v: &QV, loc: &HashMap<u32, Iv>| -> Iv {
        match v {
            QV::K(k) => Iv::k(*k),
            QV::L(l) => loc.get(l).cloned().unwrap_or(Iv::TOP),
        }
    };
    for s in body {
        match s {
            QStmt::Let(l, e) => {
                // T2's elapsed-time seed, the exact fold of point operands.
                if let Some(w) = tw.as_mut() {
                    if let Some(v) = w.on_let(*l, e, loc) {
                        loc.insert(*l, v);
                        continue;
                    }
                }
                let v = match e {
                    QE::Load(c) => {
                        if wild.contains(&c.untyped()) {
                            Iv::TOP
                        } else if let Some(st) = t0.as_ref() {
                            st.get(&c.untyped()).cloned().unwrap_or(Iv::TOP)
                        } else {
                            global.get(&c.untyped()).cloned().unwrap_or(Iv::TOP)
                        }
                    }
                    QE::Bin(op, a, b) => Iv::bin(*op, &val(a, loc), &val(b, loc)),
                    QE::Sr | QE::Now => Iv::range(0.0, f64::INFINITY),
                    QE::Pay(j) => pay.get(*j as usize).cloned().unwrap_or(Iv::TOP),
                    QE::Floor(a) => {
                        let a = val(a, loc);
                        Iv {
                            lo: a.lo.floor(),
                            hi: a.hi.floor(),
                            nan: a.nan,
                        }
                    }
                    QE::Ceil(a) => {
                        let a = val(a, loc);
                        Iv {
                            lo: a.lo.ceil(),
                            hi: a.hi.ceil(),
                            nan: a.nan,
                        }
                    }
                    QE::Rand(_) => Iv::range(0.0, 1.0),
                    // Pd's draw is an integer in [0, range - 1], range < 2^31.
                    QE::PdRand(_) => Iv::range(0.0, 2_147_483_647.0),
                    QE::Un(..) | QE::TabRead(..) | QE::PdTimer(_) | QE::PdVSnap(_) => Iv::TOP,
                    // A pd-mode control `line`'s value and re-arm ms; its done flag.
                    QE::PdLineVal(_) | QE::PdLineGo(_) => Iv::TOP,
                    QE::PdLineDone(_) => Iv::range(0.0, 1.0),
                    // A control `expr`'s value (any float, NaN included).
                    QE::Expr(..) | QE::PdExpr(..) => Iv::TOP,
                    // Pd's clamped table index; a run-time-written table's point (any float).
                    QE::PdIdx(n, _) => Iv::range(0.0, ((*n).max(1) - 1) as f64),
                    QE::CellAt(..) => Iv::TOP,
                    // `array sum` / `max` / `min` over a run-time-written table: any
                    // float; the index outlet -1 (no point) .. len - 1.
                    QE::CellRange(CellOp::MaxAt | CellOp::MinAt, _, n, _, _) => {
                        Iv::range(-1.0, ((*n).max(1) - 1) as f64)
                    }
                    QE::CellRange(..) => Iv::TOP,
                    // The control `tabread4`'s value (any float).
                    QE::PdTab4(..) | QE::Cell4(..) => Iv::TOP,
                    // `array quantile`'s index (0.. len - 1) and `array random`'s f in [0, 1].
                    QE::CellQuant(_, n, _, _, _) => Iv::range(0.0, ((*n).max(1) - 1) as f64),
                    QE::PdArrRand(_) => Iv::range(0.0, 1.0),
                    // The readers of a table whose length is a run-time value: any float; the index outlet -1 (no
                    // point) .. 2^31 - 1.
                    QE::CellRangeL(CellOp::MaxAt | CellOp::MinAt, ..) => {
                        Iv::range(-1.0, 2147483647.0)
                    }
                    QE::CellAtL(..) | QE::CellRangeL(..) | QE::Cell4L(..) => Iv::TOP,
                };
                loc.insert(*l, v);
            }
            QStmt::Store(c, v) => {
                if let Some(w) = tw.as_mut() {
                    w.any.insert((*c).untyped());
                    w.all.insert((*c).untyped());
                }
                let v = val(v, loc);
                if let Some(st) = t0.as_mut() {
                    st.insert((*c).untyped(), v);
                } else {
                    let e = stores.entry((*c).untyped()).or_insert(Iv::EMPTY);
                    *e = e.join(&v);
                }
            }
            QStmt::Sched {
                target, pay: pv, ..
            } => {
                let vs: Vec<Iv> = pv.iter().map(|v| val(v, loc)).collect();
                let e = pays.entry(*target).or_default();
                for (j, v) in vs.iter().enumerate() {
                    if e.len() <= j {
                        e.push(Iv::EMPTY);
                    }
                    e[j] = e[j].join(v);
                }
            }
            QStmt::Flush(_) if t0.is_some() => return Err(()),
            QStmt::If(c, a, b) => {
                // An `If` decided for every value of its operand's interval walks only the taken arm (target 0, whose
                // intervals are the load's own values, or a wild walk); the path facts of the arms are kept apart and
                // met afterwards. A local only the untaken arm defines stays unset: the load never computes it.
                let dec = if tw.is_some() || t0.is_some() {
                    decide_cond(c, loc)
                } else {
                    None
                };
                let saved = tw.as_ref().map(|w| (w.any.clone(), w.all.clone()));
                let arm = |body: &[QStmt],
                           st: &mut Option<HashMap<u32, Iv>>,
                           loc: &mut HashMap<u32, Iv>,
                           stores: &mut HashMap<u32, Iv>,
                           pays: &mut HashMap<u32, Vec<Iv>>,
                           tw: &mut Option<TWalk>|
                 -> Result<Option<PathSets>, ()> {
                    if let (Some(w), Some((any, all))) = (tw.as_mut(), saved.as_ref()) {
                        w.any = any.clone();
                        w.all = all.clone();
                    }
                    range_walk(body, loc, st, global, wild, pay, stores, pays, tw)?;
                    Ok(tw.as_ref().map(|w| (w.any.clone(), w.all.clone())))
                };
                if let Some(st) = t0.as_ref() {
                    let base = st.clone();
                    let mut sa = Some(base.clone());
                    let mut sb = Some(base);
                    let (mut pa, mut pb) = (None, None);
                    if dec != Some(false) {
                        pa = arm(a, &mut sa, loc, stores, pays, tw)?;
                    }
                    if dec != Some(true) {
                        pb = arm(b, &mut sb, loc, stores, pays, tw)?;
                    }
                    let (sa, sb) = (sa.unwrap_or_default(), sb.unwrap_or_default());
                    let j = match dec {
                        Some(true) => sa,
                        Some(false) => sb,
                        None => {
                            let mut j = sa.clone();
                            for (c, v) in &sb {
                                let e = j.entry(*c).or_insert(*v);
                                *e = e.join(v);
                            }
                            j
                        }
                    };
                    *t0 = Some(j);
                    meet_paths(tw, pa, pb);
                } else {
                    let (mut pa, mut pb) = (None, None);
                    if dec != Some(false) {
                        pa = arm(a, t0, loc, stores, pays, tw)?;
                    }
                    if dec != Some(true) {
                        pb = arm(b, t0, loc, stores, pays, tw)?;
                    }
                    meet_paths(tw, pa, pb);
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// The arms of target 0's `If` the load runs, given target 0's facts `loc` ([`RangeFacts::loc`]'s first): only the
/// one the operand's interval decides, as [`range_walk`] walks it, else both (also for `loc` None). A reader of
/// target 0's facts skips the other arm: its locals have no interval, the load never computes them.
pub(in crate::control) fn load_arms<'a>(
    c: &QCond,
    a: &'a [QStmt],
    b: &'a [QStmt],
    loc: Option<&HashMap<u32, Iv>>,
) -> [&'a [QStmt]; 2] {
    match loc.and_then(|l| decide_cond(c, l)) {
        Some(true) => [a, &[]],
        Some(false) => [&[], b],
        None => [a, b],
    }
}

#[cfg(test)]
mod tests;
