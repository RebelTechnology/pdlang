//! Rule T: the pass-2 elapsed-time walk and the restartable-feeder timing bound.

use super::{
    body_lets, pd_delay_slots_max, pd_windows, range_walk, range_wild_cells, rt_binop, rt_unop,
    sched_count, sched_count_ps, touches_delay, walk_stmts, BinOp, HashMap, HashSet, Iv, QCond,
    QDelay, QStmt, QTarget, RangeFacts, UnOp, HV_DELAY_SLOTS, QE, QV, TIMED_SR_FLOOR_HZ,
};
use crate::control::CellId;
use pdlang_front::diag;
use pdlang_front::diag::Diag;

/// REFUSES a plan body holding a [`QStmt::Loop`]. Rule T's
/// elapsed-time / restartable-feeder walk assumes a finite straight-line / branching body; a run-time-counted loop
/// has no bounded restart schedule, so it refuses (never treating the body as run once). Test-only: a real plan
/// reaches Rule T only through `bq_timing_bound`, on the copy of the plan in which the cells a loop writes are unknown
/// ([`super::bounds::loop_cells_unknown`]), and only when no loop body holds a timed statement.
#[cfg(test)]
pub(super) fn rule_t_loop_refusal(body: &[QStmt]) -> Option<Diag> {
    super::sim::body_has_loop(body).then(|| {
        super::sim::loop_analysis_refusal(
            "restart-timing analysis (the time a restarted delay waits)",
        )
    })
}

// ---- Rule T's pass-2 walk -- T2's elapsed-time seeds and the constant arms ----------
//
// docs/DESIGN-control-runtime.md section 42. Used ONLY by Rule T (switch ON);
// Rule I's own analysis (pass 1) runs range_walk with `tw = None`.

/// The cells stored before on SOME path / on EVERY path of a body, after one `If` arm.
pub(super) type PathSets = (HashSet<u32>, HashSet<u32>);

/// T2's configuration: the TIMESTAMP cells (cell -> (the delay P whose bodies store / load it, q_lo = the lower bound
/// in ms of `(Now - Load(c)) / (sr / 1000)` in P's bodies, an f32 value)) and the sr-cell recognizer (Rule R's).
struct TCfg {
    tscells: HashMap<u32, (u32, f64)>,
    sr_ok: HashMap<u32, bool>,
    sr_t0: HashSet<u32>,
}

/// The per-body state of the pass-2 walk: the cells stored before on SOME path (`any`) / on EVERY path (`all`) of this
/// body so far, and what some locals are known to hold.
pub(super) struct TWalk {
    cfg: std::rc::Rc<TCfg>,
    ti: usize,
    delay: Option<u32>,
    pub(super) any: HashSet<u32>,
    pub(super) all: HashSet<u32>,
    now: HashSet<u32>,
    sr_raw: HashSet<u32>,
    /// locals holding f32(f32(sr) / 1000)
    srl: HashSet<u32>,
    /// local -> timestamp cell it loaded while the cell was stored on NO path of this body before
    fresh: HashMap<u32, u32>,
    /// local -> timestamp cell of `Now - (fresh load)`
    elapsed: HashMap<u32, u32>,
}

impl TWalk {
    fn new(cfg: std::rc::Rc<TCfg>, ti: usize, delay: Option<u32>) -> TWalk {
        TWalk {
            cfg,
            ti,
            delay,
            any: HashSet::new(),
            all: HashSet::new(),
            now: HashSet::new(),
            sr_raw: HashSet::new(),
            srl: HashSet::new(),
            fresh: HashMap::new(),
            elapsed: HashMap::new(),
        }
    }

    /// Book-keeping for `Let(l, e)`; Some(iv) = the interval to use instead of the ordinary transfer (T2's seed, or the
    /// exact fold of point operands).
    pub(super) fn on_let(&mut self, l: u32, e: &QE, loc: &HashMap<u32, Iv>) -> Option<Iv> {
        let lv = |v: &QV| -> Option<u32> {
            match v {
                QV::L(x) => Some(*x),
                QV::K(_) => None,
            }
        };
        match e {
            QE::Now => {
                self.now.insert(l);
                None
            }
            QE::Sr => {
                self.sr_raw.insert(l);
                None
            }
            QE::Load(c) => {
                if self.cfg.sr_ok.get(&c.untyped()) == Some(&true)
                    && (self.all.contains(&c.untyped())
                        || (self.ti != 0 && self.cfg.sr_t0.contains(&c.untyped())))
                {
                    self.srl.insert(l);
                }
                if let Some((p, _)) = self.cfg.tscells.get(&c.untyped()) {
                    if self.delay == Some(*p) && !self.any.contains(&c.untyped()) {
                        self.fresh.insert(l, (*c).untyped());
                    }
                }
                None
            }
            QE::Bin(BinOp::Div, a, QV::K(k))
                if *k == 1000.0 && lv(a).map(|x| self.sr_raw.contains(&x)) == Some(true) =>
            {
                self.srl.insert(l);
                None
            }
            QE::Bin(BinOp::Sub, a, b) => {
                if let (Some(n), Some(t)) = (lv(a), lv(b)) {
                    if self.now.contains(&n) {
                        if let Some(c) = self.fresh.get(&t) {
                            self.elapsed.insert(l, *c);
                            return None;
                        }
                    }
                }
                fold_points(BinOp::Sub, a, b, loc)
            }
            QE::Bin(BinOp::Div, a, b) => {
                if let (Some(x), Some(s)) = (lv(a), lv(b)) {
                    if let Some(c) = self.elapsed.get(&x) {
                        if self.srl.contains(&s) {
                            let q = self.cfg.tscells[c].1;
                            return Some(Iv {
                                lo: q,
                                hi: f64::INFINITY,
                                nan: false,
                            });
                        }
                    }
                }
                fold_points(BinOp::Div, a, b, loc)
            }
            QE::Bin(op, a, b) => fold_points(*op, a, b, loc),
            QE::Un(op, a) => {
                let iv = match a {
                    QV::K(k) => Iv::k(*k),
                    QV::L(x) => loc.get(x).cloned().unwrap_or(Iv::TOP),
                };
                if matches!(op, UnOp::Abs | UnOp::Floor | UnOp::Ceil | UnOp::Wrap)
                    && !iv.nan
                    && iv.lo == iv.hi
                    && iv.lo.is_finite()
                {
                    let r = zero_signs(iv.lo as f32)
                        .iter()
                        .map(|x| Iv::k(rt_unop(*op, *x)))
                        .fold(Iv::EMPTY, |acc, v| acc.join(&v));
                    Some(r)
                } else {
                    None
                }
            }
            _ => None,
        }
    }
}

/// Both signs of a zero, else the value.
fn zero_signs(x: f32) -> Vec<f32> {
    if x == 0.0 {
        vec![0.0, -0.0]
    } else {
        vec![x]
    }
}

/// The exact value of a binop whose operands are both non-NaN finite POINTS (every sign of a zero tried, joined); None =
/// not points (the ordinary transfer applies). Only the ops whose run-time IR is exactly rt_binop (no libm call).
pub(super) fn fold_points(op: BinOp, a: &QV, b: &QV, loc: &HashMap<u32, Iv>) -> Option<Iv> {
    // Pd's pow / atan2 / log call libm too.
    if matches!(
        op,
        BinOp::Pow | BinOp::Atan2 | BinOp::PdPow | BinOp::PdAtan2 | BinOp::PdLog
    ) {
        return None;
    }
    let iv = |v: &QV| -> Iv {
        match v {
            QV::K(k) => Iv::k(*k),
            QV::L(x) => loc.get(x).cloned().unwrap_or(Iv::TOP),
        }
    };
    let (x, y) = (iv(a), iv(b));
    let pt = |v: &Iv| !v.nan && v.lo == v.hi && v.lo.is_finite();
    if !pt(&x) || !pt(&y) {
        return None;
    }
    let mut r = Iv::EMPTY;
    for f in zero_signs(x.lo as f32) {
        for k in zero_signs(y.lo as f32) {
            r = r.join(&Iv::k(rt_binop(op, f, k)));
        }
    }
    Some(r)
}

/// Is `c` true (Some(true)) / false (Some(false)) for EVERY value its operand's interval covers? None = not decided.
pub(super) fn decide_cond(c: &QCond, loc: &HashMap<u32, Iv>) -> Option<bool> {
    let iv = |v: &QV| -> Iv {
        match v {
            QV::K(k) => Iv::k(*k),
            QV::L(x) => loc.get(x).cloned().unwrap_or(Iv::TOP),
        }
    };
    match c {
        QCond::NonZero(v) => {
            let x = iv(v);
            if x.nan || x.empty() {
                None
            } else if x.lo == 0.0 && x.hi == 0.0 {
                Some(false)
            } else if x.lo > 0.0 || x.hi < 0.0 {
                Some(true)
            } else {
                None
            }
        }
        QCond::BitsEq(v, h) => {
            let x = iv(v);
            if x.nan || x.empty() {
                return None;
            }
            let hf = f32::from_bits(*h);
            if x.lo == x.hi && x.lo != 0.0 {
                Some((x.lo as f32).to_bits() == *h)
            } else if hf.is_nan() || !(x.lo <= hf as f64 && hf as f64 <= x.hi) {
                // no covered value has these bits (an interval holds no NaN; +-0 are both inside [lo, hi] iff 0 is)
                Some(false)
            } else {
                None
            }
        }
        QCond::TabIn(..) => None,
    }
}

/// After an `If`: a cell is stored on SOME path if it is on some arm's, on EVERY path if it is on every walked arm's.
pub(super) fn meet_paths(tw: &mut Option<TWalk>, pa: Option<PathSets>, pb: Option<PathSets>) {
    let Some(w) = tw.as_mut() else { return };
    let arms: Vec<(HashSet<u32>, HashSet<u32>)> = pa.into_iter().chain(pb).collect();
    if arms.is_empty() {
        return;
    }
    let mut any = HashSet::new();
    let mut all: Option<HashSet<u32>> = None;
    for (a, l) in arms {
        any.extend(a);
        all = Some(match all {
            None => l,
            Some(x) => x.intersection(&l).cloned().collect(),
        });
    }
    w.any = any;
    w.all = all.unwrap_or_default();
}

/// Rule I's interval analysis (docs/DESIGN-control-runtime.md section 41): target 0 once, flow-sensitive from the exact init values; every other body
/// to a fixed point over the cells (end-of-target-0 value joined with every other body's stores) and the delay
/// targets' payloads (the join of every Sched into them). `ranges` = receiver hash -> declared [min, max] of a
/// PARAMETER_IN receiver; every other host / env payload is TOP. None = target 0 flushes, or no fixed point.
pub(crate) fn range_facts(
    targets: &[QTarget],
    cells: &[f32],
    ext: &HashSet<CellId>,
    ranges: &HashMap<u32, (f32, f32)>,
) -> Option<RangeFacts> {
    range_facts_ex(targets, cells, ext, ranges, None)
}

/// [`range_facts`], or (`cfg` Some) Rule T's PASS 2: the same analysis with T2's elapsed-time seeds and the
/// constant arms walked alone ([`TWalk`]).
fn range_facts_ex(
    targets: &[QTarget],
    cells: &[f32],
    ext: &HashSet<CellId>,
    ranges: &HashMap<u32, (f32, f32)>,
    cfg: Option<std::rc::Rc<TCfg>>,
) -> Option<RangeFacts> {
    if targets.is_empty() {
        return None;
    }
    let mk = |ti: usize| -> Option<TWalk> {
        cfg.as_ref()
            .map(|c| TWalk::new(c.clone(), ti, targets[ti].delay))
    };
    let wild = range_wild_cells(targets, ext);
    let mut init: HashMap<u32, Iv> = HashMap::new();
    for (c, v) in cells.iter().enumerate() {
        let c = c as u32;
        init.insert(
            c,
            if wild.contains(&CellId::from_untyped(c)) {
                Iv::TOP
            } else {
                Iv::k(*v)
            },
        );
    }
    let mut pays0: HashMap<u32, Vec<Iv>> = HashMap::new();
    let mut loc0: HashMap<u32, Iv> = HashMap::new();
    let mut st0 = Some(init);
    let mut unused = HashMap::new();
    range_walk(
        &targets[0].body,
        &mut loc0,
        &mut st0,
        &HashMap::new(),
        &wild,
        &[],
        &mut unused,
        &mut pays0,
        &mut mk(0),
    )
    .ok()?;
    let post0 = st0.unwrap_or_default();
    let host_pay = |t: &QTarget| -> Vec<Iv> {
        let r = t.host.and_then(|h| ranges.get(&h)).cloned();
        (0..t.npay)
            .map(|_| match r {
                Some((lo, hi)) => Iv::range(lo as f64, hi as f64),
                None => Iv::TOP,
            })
            .collect()
    };
    let mut stores: HashMap<u32, Iv> = HashMap::new();
    let mut pays = pays0.clone();
    let mut locs: Vec<HashMap<u32, Iv>> = vec![HashMap::new(); targets.len()];
    locs[0] = loc0;
    for round in 0..24 {
        let mut global = post0.clone();
        for (c, v) in &stores {
            let e = global.entry(*c).or_insert(*v);
            *e = e.join(v);
        }
        let mut nstores: HashMap<u32, Iv> = HashMap::new();
        let mut npays = pays0.clone();
        for (ti, t) in targets.iter().enumerate().skip(1) {
            let pay: Vec<Iv> = if t.host.is_some() {
                host_pay(t)
            } else if t.delay.is_some() {
                let p = pays.get(&(ti as u32)).cloned().unwrap_or_default();
                (0..t.npay as usize)
                    .map(|j| p.get(j).cloned().unwrap_or(Iv::EMPTY))
                    .collect()
            } else {
                vec![Iv::TOP; t.npay as usize]
            };
            let mut loc = HashMap::new();
            let mut none = None;
            range_walk(
                &t.body,
                &mut loc,
                &mut none,
                &global,
                &wild,
                &pay,
                &mut nstores,
                &mut npays,
                &mut mk(ti),
            )
            .ok()?;
            locs[ti] = loc;
        }
        if nstores == stores && npays == pays {
            return Some(RangeFacts { loc: locs });
        }
        // Widening: a bound still moving after 8 rounds goes to its infinity.
        if round >= 8 {
            for (c, v) in nstores.iter_mut() {
                if let Some(o) = stores.get(c) {
                    if v.lo < o.lo {
                        v.lo = f64::NEG_INFINITY;
                    }
                    if v.hi > o.hi {
                        v.hi = f64::INFINITY;
                    }
                }
            }
            for (t, vs) in npays.iter_mut() {
                if let Some(os) = pays.get(t) {
                    for (j, v) in vs.iter_mut().enumerate() {
                        if let Some(o) = os.get(j) {
                            if v.lo < o.lo {
                                v.lo = f64::NEG_INFINITY;
                            }
                            if v.hi > o.hi {
                                v.hi = f64::INFINITY;
                            }
                        }
                    }
                }
            }
        }
        stores = nstores;
        pays = npays;
    }
    None
}

/// The cells that hold f32(f32(sr) / 1000) (every store anywhere is `Div(Sr, 1000)`) and those of them target 0 stores
/// at top level (valid in every other body: target 0 runs to completion first) -- Rule R's recognizer, shared.
pub(super) fn sr_cells(
    targets: &[QTarget],
    lets_of: &[HashMap<u32, QE>],
) -> (HashMap<u32, bool>, HashSet<u32>) {
    let is_sr_div = |v: &QV, lets: &HashMap<u32, QE>| -> bool {
        if let QV::L(q) = v {
            if let Some(QE::Bin(BinOp::Div, QV::L(r), QV::K(k))) = lets.get(q) {
                return *k == 1000.0 && matches!(lets.get(r), Some(QE::Sr));
            }
        }
        false
    };
    let mut ok: HashMap<u32, bool> = HashMap::new();
    for (t, lets) in targets.iter().zip(lets_of) {
        let mut all = Vec::new();
        walk_stmts(&t.body, true, &mut all);
        for (s, _) in all {
            if let QStmt::Store(c, v) = s {
                let good = is_sr_div(v, lets);
                let e = ok.entry((*c).untyped()).or_insert(true);
                *e = *e && good;
            }
        }
    }
    let t0: HashSet<u32> = targets[0]
        .body
        .iter()
        .filter_map(|s| match s {
            QStmt::Store(c, _) if ok.get(&c.untyped()) == Some(&true) => Some(c.untyped()),
            _ => None,
        })
        .collect();
    (ok, t0)
}

/// One write of a delay's delay, as Rule I reads it.
pub(super) struct RWrite {
    pub(super) target: usize,
    pub(super) delay: u32,
    pub(super) ms: bool,
    pub(super) v: QV,
    /// metro.pd's form `max(B * S, 1)`: B (S recognised as sr / 1000 at this point).
    pub(super) metro_base: Option<QV>,
    pub(super) top: bool,
}

/// Every SetMs / SetSamples of `body` in order, with metro.pd's form recognised as Rule R does (in target 0 an sr cell
/// counts only once target 0 has stored it at top level).
#[allow(clippy::too_many_arguments)]
pub(super) fn range_writes(
    body: &[QStmt],
    ti: usize,
    top: bool,
    lets: &HashMap<u32, QE>,
    sr_ok: &HashMap<u32, bool>,
    sr_t0: &HashSet<u32>,
    sr_ready: &mut HashSet<u32>,
    out: &mut Vec<RWrite>,
) {
    let is_s = |v: &QV, ready: &HashSet<u32>| -> bool {
        let QV::L(l) = v else { return false };
        match lets.get(l) {
            Some(QE::Bin(BinOp::Div, QV::L(r), QV::K(k))) => {
                *k == 1000.0 && matches!(lets.get(r), Some(QE::Sr))
            }
            Some(QE::Load(c)) => {
                sr_ok.get(&c.untyped()) == Some(&true)
                    && if ti == 0 {
                        ready.contains(&c.untyped())
                    } else {
                        sr_t0.contains(&c.untyped())
                    }
            }
            _ => false,
        }
    };
    let metro = |v: &QV, ready: &HashSet<u32>| -> Option<QV> {
        let QV::L(l) = v else { return None };
        let p = match lets.get(l) {
            Some(QE::Bin(BinOp::Max, p, QV::K(one))) | Some(QE::Bin(BinOp::Max, QV::K(one), p))
                if *one == 1.0 =>
            {
                p
            }
            _ => return None,
        };
        let QV::L(pl) = p else { return None };
        match lets.get(pl) {
            Some(QE::Bin(BinOp::Mul, a, b)) => {
                if is_s(b, ready) {
                    Some(a.clone())
                } else if is_s(a, ready) {
                    Some(b.clone())
                } else {
                    None
                }
            }
            _ => None,
        }
    };
    for s in body {
        match s {
            QStmt::Store(c, _) if ti == 0 && top && sr_ok.get(&c.untyped()) == Some(&true) => {
                sr_ready.insert((*c).untyped());
            }
            QStmt::SetMs { delay, ms } => out.push(RWrite {
                target: ti,
                delay: *delay,
                ms: true,
                v: ms.clone(),
                metro_base: None,
                top,
            }),
            QStmt::SetSamples { delay, v } => out.push(RWrite {
                target: ti,
                delay: *delay,
                ms: false,
                v: v.clone(),
                metro_base: metro(v, sr_ready),
                top,
            }),
            QStmt::If(_, a, b) => {
                let saved = sr_ready.clone();
                range_writes(a, ti, false, lets, sr_ok, sr_t0, sr_ready, out);
                *sr_ready = saved.clone();
                range_writes(b, ti, false, lets, sr_ok, sr_t0, sr_ready, out);
                *sr_ready = saved;
            }
            _ => {}
        }
    }
}

/// Rule I (see above, docs/DESIGN-control-runtime.md section 41, I1-I5): the pending bound of delay `x` from the declared-range intervals, if it holds.
/// `pd` = Some(sample clock) in libpd / pdlang mode: M's period in ms, the phase split and the pd-mode cap
/// ([`super::pipebound`]); None = hvcc mode, unchanged.
#[allow(clippy::too_many_arguments)]
pub(super) fn timing_bound_range(
    targets: &[QTarget],
    cells: &[f32],
    delays: &[QDelay],
    x: usize,
    pairs: &HashMap<u32, Vec<u32>>,
    ext: &HashSet<CellId>,
    ranges: &HashMap<u32, (f32, f32)>,
    pd: Option<bool>,
) -> Option<u32> {
    let xd = x as u32;
    if targets.is_empty() {
        return None;
    }
    // I1: the one feeding delay M.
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
                // I2: no flush reaches X or M.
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
    // I1: at most one M message is ever pending.
    if sched_count_ps(&targets[0].body, m, pairs) > 1
        || targets
            .iter()
            .filter(|t| t.delay == Some(m))
            .any(|t| sched_count_ps(&t.body, m, pairs) > 1)
    {
        return None;
    }
    let facts = range_facts(targets, cells, ext, ranges)?;
    if let Some(sclock) = pd {
        // pd mode's period in ms, feasible writes only, the phase split (pipebound.rs).
        let wild = range_wild_cells(targets, ext);
        let w = pd_windows(targets, delays, &facts.loc, &wild, xd, m, sclock).ok()?;
        let c0 = sched_count_ps(&targets[0].body, xd, pairs) as f64;
        let c = targets
            .iter()
            .filter(|t| t.delay == Some(m))
            .map(|t| sched_count_ps(&t.body, xd, pairs))
            .max()
            .unwrap_or(0) as f64;
        let b = c0 + c * w.counts.iter().sum::<f64>();
        return if b <= pd_delay_slots_max() as f64 {
            Some(b as u32)
        } else {
            None
        };
    }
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
    let ivof = |ti: usize, v: &QV| -> Iv {
        match v {
            QV::K(k) => Iv::k(*k),
            QV::L(l) => facts.loc[ti].get(l).cloned().unwrap_or(Iv::TOP),
        }
    };
    // I3: X's largest delay (ms), init included.
    let dx = delays.get(x)?;
    // Plain ms only: a clock with a creation time unit is not proven.
    if dx.unit != 1.0 {
        return None;
    }
    let xms = dx.init_ms;
    if !xms.is_finite() {
        return None;
    }
    let mut hi_x = xms as f64;
    // I4: M's smallest period (ms) over metro.pd-form writes; target 0 writes it at top level.
    let mut lo_m = f64::INFINITY;
    let mut hi_m = f64::NEG_INFINITY;
    let mut m_top0 = false;
    for w in &writes {
        if w.delay == xd {
            if !w.ms {
                return None;
            }
            let iv = ivof(w.target, &w.v);
            if iv.nan {
                return None;
            }
            hi_x = hi_x.max(iv.hi);
        } else if w.delay == m {
            if w.ms {
                return None;
            }
            let b = w.metro_base.as_ref()?;
            let iv = ivof(w.target, b);
            if iv.nan {
                return None;
            }
            lo_m = lo_m.min(iv.lo);
            hi_m = hi_m.max(iv.hi);
            if w.target == 0 && w.top {
                m_top0 = true;
            }
        }
    }
    let lim = 4294967296.0 / 192.0;
    if !m_top0
        || !lo_m.is_finite()
        || lo_m <= 0.0
        || !hi_m.is_finite()
        || hi_m >= lim
        || !hi_x.is_finite()
        || hi_x >= lim
    {
        return None;
    }
    // Section 14a's window on the interval bounds.
    let xp = hi_x.max(0.0) / 1000.0 * (1.0 + 1e-6);
    let alpha = lo_m / 1000.0 * (1.0 - 1e-5);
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

// ---- Rule T -- a RESTARTABLE feeder (T1) with a `timer` elapsed-time bound (T2), proven
// for sr >= TIMED_SR_FLOOR_HZ (T3) -----------------------------------------------------------------------------------
//
// docs/DESIGN-control-runtime.md section 42. Switch ON only (it is reached
// through Rule I's declared ranges), LAST in the chain, only for a delay every earlier rule refused.

/// T1: on every path of `body`, is every `Sched(d)` preceded by a `Clear(d)` with no `Sched(d)` between? `clear` = the
/// state at the start (target 0 and d's own dispatch bodies start clear: nothing of d is pending). Returns the state at
/// the end (clear on every path), or None if some Sched is not covered or d is flushed.
pub(super) fn restart_walk(body: &[QStmt], d: u32, mut clear: bool) -> Option<bool> {
    for s in body {
        match s {
            QStmt::Clear(e) if *e == d => clear = true,
            QStmt::Sched { delay, .. } if *delay == d => {
                if !clear {
                    return None;
                }
                clear = false;
            }
            QStmt::Flush(e) if *e == d => return None,
            QStmt::If(_, a, b) => {
                let ca = restart_walk(a, d, clear)?;
                let cb = restart_walk(b, d, clear)?;
                clear = ca && cb;
            }
            QStmt::Call { .. } => return None,
            _ => {}
        }
    }
    Some(clear)
}

/// T1 for delay `d` over the whole plan: at most one `d` message is ever pending, so consecutive `d` dispatches are at
/// least the smallest value its delay register holds at a Sched apart (docs/DESIGN-control-runtime.md section 42, T1).
pub(super) fn restartable(targets: &[QTarget], d: u32) -> bool {
    targets.iter().enumerate().all(|(ti, t)| {
        let start = ti == 0 || t.delay == Some(d);
        restart_walk(&t.body, d, start).is_some()
    })
}

/// Does `s` (recursively) schedule delay `d`?
pub(super) fn stmt_scheds(s: &QStmt, d: u32) -> bool {
    match s {
        QStmt::Sched { delay, .. } => *delay == d,
        QStmt::If(_, a, b) => a.iter().chain(b.iter()).any(|x| stmt_scheds(x, d)),
        _ => false,
    }
}

/// Rule T for delay `x` (docs/DESIGN-control-runtime.md section 42: one feeder, T1-T3, the bound): Ok(bound) or Err(the first condition that fails).
#[allow(clippy::too_many_arguments)]
fn timing_bound_feeder_why(
    targets: &[QTarget],
    cells: &[f32],
    delays: &[QDelay],
    x: usize,
    pairs: &HashMap<u32, Vec<u32>>,
    ext: &HashSet<CellId>,
    ranges: &HashMap<u32, (f32, f32)>,
) -> Result<u32, Diag> {
    let xd = x as u32;
    if targets.is_empty() {
        return Err("no targets".into());
    }
    // T0: the one feeding delay M.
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
    for (ti, t) in targets.iter().enumerate() {
        let own_m = t.delay == Some(m);
        let mut all = Vec::new();
        walk_stmts(&t.body, true, &mut all);
        for (s, _) in all {
            match s {
                QStmt::Sched { delay, .. } if *delay == xd && !(ti == 0 || own_m) => {
                    return Err(diag!("Sched(X) in t{} outside target 0 / M's bodies", ti))
                }
                QStmt::Flush(e)
                    if *e == xd
                        || *e == m
                        || targets.iter().filter(|u| u.delay == Some(*e)).any(|u| {
                            touches_delay(targets, &u.body, xd, 0)
                                || touches_delay(targets, &u.body, m, 0)
                        }) =>
                {
                    return Err("a flush reaches X or M".into())
                }
                _ => {}
            }
        }
    }
    // T1: M is restartable.
    if !restartable(targets, m) {
        return Err(diag!(
            "T1: a Sched(d{}) without a Clear before it on some path",
            m
        ));
    }
    // Pass 1: Rule I's facts (only the declared ranges), and the delay writes.
    let facts1 =
        range_facts(targets, cells, ext, ranges).ok_or("no interval fixed point (pass 1)")?;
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
    // T2: the timestamp cells and their metro P.
    let r_f = TIMED_SR_FLOOR_HZ / 1000.0;
    let wild = range_wild_cells(targets, ext);
    let mut st: HashMap<u32, (bool, HashSet<usize>)> = HashMap::new();
    for (ti, t) in targets.iter().enumerate() {
        let mut all = Vec::new();
        walk_stmts(&t.body, true, &mut all);
        for (s, _) in all {
            if let QStmt::Store(c, v) = s {
                let is_now = matches!(v, QV::L(l) if matches!(lets_of[ti].get(l), Some(QE::Now)));
                let e = st.entry((*c).untyped()).or_insert((true, HashSet::new()));
                e.0 &= is_now;
                e.1.insert(ti);
            }
        }
    }
    let mut tscells: HashMap<u32, (u32, f64)> = HashMap::new();
    for (c, (all_now, tis)) in &st {
        let init = cells.get(*c as usize).cloned().unwrap_or(f32::NAN);
        if !*all_now || wild.contains(&CellId::from_untyped(*c)) || !init.is_finite() || init > 0.0
        {
            continue;
        }
        let ps: HashSet<Option<u32>> = tis
            .iter()
            .filter(|ti| **ti != 0)
            .map(|ti| targets[*ti].delay)
            .collect();
        if ps.len() != 1 {
            continue;
        }
        let Some(p) = *ps.iter().next().unwrap() else {
            continue;
        };
        if !restartable(targets, p) {
            continue;
        }
        // every write of P's delay in metro.pd's form, B finite and > 0 in pass 1; target 0 writes it at top level
        // before its first top-level statement that schedules P
        let mut lo_b = f64::INFINITY;
        let mut ok = true;
        for w in writes.iter().filter(|w| w.delay == p) {
            let Some(b) = (if w.ms { None } else { w.metro_base.as_ref() }) else {
                ok = false;
                break;
            };
            let iv = match b {
                QV::K(k) => Iv::k(*k),
                QV::L(l) => facts1.loc[w.target].get(l).cloned().unwrap_or(Iv::TOP),
            };
            if iv.nan || !iv.lo.is_finite() || !iv.hi.is_finite() || iv.lo <= 0.0 {
                ok = false;
                break;
            }
            lo_b = lo_b.min(iv.lo);
        }
        if !ok || !lo_b.is_finite() {
            continue;
        }
        let t0w: Vec<&QV> = writes
            .iter()
            .filter(|w| w.target == 0 && w.top && w.delay == p && w.metro_base.is_some())
            .map(|w| &w.v)
            .collect();
        let mut written = false;
        let mut dead = true;
        for s in &targets[0].body {
            if let QStmt::SetSamples { delay, v } = s {
                if *delay == p && t0w.contains(&v) {
                    written = true;
                }
            }
            if stmt_scheds(s, p) && !written {
                dead = false;
                break;
            }
        }
        if !dead {
            continue;
        }
        let q = (lo_b * (1.0 - 1e-5) - 257.0 / r_f) * (1.0 - 1e-6);
        if q <= 0.0 {
            continue;
        }
        let mut qf = q as f32;
        if qf as f64 > q {
            qf = f32::from_bits(qf.to_bits() - 1);
        }
        tscells.insert(*c, (p, qf as f64));
    }
    // Pass 2: the same analysis with T2's seeds and the constant arms walked alone.
    let cfg = std::rc::Rc::new(TCfg {
        tscells,
        sr_ok,
        sr_t0,
    });
    let facts = range_facts_ex(targets, cells, ext, ranges, Some(cfg))
        .ok_or("no interval fixed point (pass 2)")?;
    // The writes REACHED in pass 2 (an arm the walk decided unreachable defines no local: its write is dead).
    let ivof = |ti: usize, v: &QV| -> Option<Iv> {
        match v {
            QV::K(k) => Some(Iv::k(*k)),
            QV::L(l) => facts.loc[ti].get(l).cloned(),
        }
    };
    let (dx, dm) = (
        delays.get(x).ok_or("no such delay")?,
        delays.get(m as usize).ok_or("no such delay")?,
    );
    if dx.unit != 1.0 || dm.unit != 1.0 {
        return Err("a clock with a creation time unit is not proven".into());
    }
    let (xms, mms) = (dx.init_ms, dm.init_ms);
    if !xms.is_finite() || !mms.is_finite() {
        return Err("non-finite init delay".into());
    }
    let mut hi_x = (xms as f64).max(0.0);
    let mut lo_m = (mms as f64).max(0.0);
    for w in &writes {
        if w.delay != xd && w.delay != m {
            continue;
        }
        if !w.ms {
            return Err(diag!(
                "d{}'s delay written in samples (t{})",
                w.delay,
                w.target
            ));
        }
        let Some(iv) = ivof(w.target, &w.v) else {
            continue;
        };
        if iv.empty() && !iv.nan {
            continue;
        }
        if iv.nan {
            return Err(diag!("d{}'s write in t{} may be NaN", w.delay, w.target));
        }
        if w.delay == xd {
            hi_x = hi_x.max(iv.hi);
        } else {
            lo_m = lo_m.min(iv.lo.max(0.0));
        }
    }
    let lim = 4294967296.0 / 192.0;
    if !hi_x.is_finite() || hi_x >= lim {
        return Err(diag!("X's largest delay {} ms", hi_x));
    }
    let den = lo_m * r_f * (1.0 - 1e-9) - 1.0;
    if den < 1.0 {
        return Err(diag!(
            "T3: M's smallest delay {} ms gives no spacing at the floor",
            lo_m
        ));
    }
    let rho = hi_x * r_f * (1.0 + 1e-9) / den;
    let c0 = sched_count_ps(&targets[0].body, xd, pairs) as f64;
    let c = targets
        .iter()
        .filter(|t| t.delay == Some(m))
        .map(|t| sched_count_ps(&t.body, xd, pairs))
        .max()
        .unwrap_or(0) as f64;
    let b = c0 + c * (rho.floor() + 1.0);
    if b <= HV_DELAY_SLOTS as f64 {
        Ok(b as u32)
    } else {
        Err(diag!(
            "bound {} > 8 (c0 {}, c {}, hi_x {} ms, lo_m {} ms)",
            b,
            c0,
            c,
            hi_x,
            lo_m
        ))
    }
}

/// Rule T (docs/DESIGN-control-runtime.md section 42): the pending bound of delay `x` for every sr >= TIMED_SR_FLOOR_HZ, if it holds.
pub(super) fn timing_bound_feeder(
    targets: &[QTarget],
    cells: &[f32],
    delays: &[QDelay],
    x: usize,
    pairs: &HashMap<u32, Vec<u32>>,
    ext: &HashSet<CellId>,
    ranges: &HashMap<u32, (f32, f32)>,
) -> Option<u32> {
    timing_bound_feeder_why(targets, cells, delays, x, pairs, ext, ranges).ok()
}
