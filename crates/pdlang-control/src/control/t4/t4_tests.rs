//! Unit tests of T4 (`src/control/t4.rs`), the per-burst counting bound. Expected
//! values come from the documented rule: docs/DESIGN-control-runtime.md section 43
//! (item 2); the pd-mode window count from src/control/pipebound.rs's
//! module doc (section 46). The whole-rule tests start from probe p78a's queue program (fm14/probes, bound 3)
//! and change one statement, cell or delay at a time so that exactly one T4 condition fails.

use super::*;
use crate::control::*;
use crate::pdparse::CompatMode;

// ---- the abstract walk (T4.1) --------------------------------------------------------------------------------------

fn walk_of<'a>(
    tracked: &[u32],
    iv: &'a HashMap<u32, Iv>,
    pairs: &'a HashMap<CellId, Vec<CellId>>,
) -> T4Walk<'a> {
    T4Walk {
        x: 2,
        m: 1,
        tracked: tracked.iter().map(|c| CellId::new(*c)).collect(),
        iv,
        pairs,
        loc: HashMap::new(),
        rearm: Vec::new(),
        xw: Vec::new(),
        err: None,
    }
}

fn sched(d: u32) -> QStmt {
    QStmt::Sched {
        delay: d,
        target: 1,
        pay: vec![],
    }
}

fn bin(op: BinOp, a: QV, b: QV) -> QE {
    QE::Bin(op, a, b)
}

/// A state whose locals are path-independent values (in `w.loc`) for the operand tests.
fn with_locals(w: &mut T4Walk<'_>, ls: &[(u32, T4V)]) {
    for (l, v) in ls {
        w.loc.insert(*l, v.clone());
    }
}

/// T4.1's local values: Load gives the stored value / Top for a maybe-stored cell / Old(c); `Old(c) + 1` is Inc(c)
/// (either operand order, only for + 1); `ModBi(Inc(g), m)` is Phase(g, m) for a non-zero integer m with |m| < 2^24;
/// `Inc(c) <= R` / `< R` / `R >= Inc(c)` / `R > Inc(c)` is the literal Le(c, R's largest value) (None when that is not
/// finite); `Bool != 0` keeps, `Bool == 0` negates; two points fold (not pow / atan2: libm); other compares are a 0 / 1
/// of unknown truth; everything else Top.
#[test]
fn t4_on_let_values() {
    let iv: HashMap<u32, Iv> = [(20, Iv::range(2.0, 7.5)), (21, Iv::TOP), (22, Iv::EMPTY)]
        .into_iter()
        .collect();
    let np = HashMap::new();
    let mut w = walk_of(&[], &iv, &np);
    let lit = T4Lit::Le(CellId::new(10), 5.0);
    with_locals(
        &mut w,
        &[
            (1, T4V::Old(CellId::new(10))),
            (2, T4V::Inc(CellId::new(10))),
            (3, T4V::Bool(Some(lit), true)),
            (4, T4V::Top),
        ],
    );
    let mut st = T4St::new();
    st.env.insert(CellId::new(30), T4Cell::Stored(T4V::K(4.0)));
    st.env.insert(CellId::new(31), T4Cell::Maybe);
    let l = QV::L;
    let k = QV::K;
    let cases: Vec<(QE, T4V)> = vec![
        (QE::Load(CellId::new(30)), T4V::K(4.0)),
        (QE::Load(CellId::new(31)), T4V::Top),
        (QE::Load(CellId::new(32)), T4V::Old(CellId::new(32))),
        (bin(BinOp::Add, l(1), k(1.0)), T4V::Inc(CellId::new(10))),
        (bin(BinOp::Add, k(1.0), l(1)), T4V::Inc(CellId::new(10))),
        (bin(BinOp::Add, l(1), k(2.0)), T4V::Top),
        (
            bin(BinOp::ModBi, l(2), k(4.0)),
            T4V::Phase(CellId::new(10), 4),
        ),
        (
            bin(BinOp::ModBi, l(2), k(-3.0)),
            T4V::Phase(CellId::new(10), -3),
        ),
        (bin(BinOp::ModBi, l(2), k(0.0)), T4V::Top),
        (bin(BinOp::ModBi, l(2), k(2.5)), T4V::Top),
        (bin(BinOp::ModBi, l(2), k(16777216.0)), T4V::Top),
        (bin(BinOp::ModBi, l(1), k(4.0)), T4V::Top),
        (
            bin(BinOp::Lte, l(2), k(5.0)),
            T4V::Bool(Some(T4Lit::Le(CellId::new(10), 5.0)), true),
        ),
        (
            bin(BinOp::Lt, l(2), k(6.0)),
            T4V::Bool(Some(T4Lit::Le(CellId::new(10), 6.0)), true),
        ),
        (
            bin(BinOp::Gte, k(9.0), l(2)),
            T4V::Bool(Some(T4Lit::Le(CellId::new(10), 9.0)), true),
        ),
        (
            bin(BinOp::Gt, k(3.0), l(2)),
            T4V::Bool(Some(T4Lit::Le(CellId::new(10), 3.0)), true),
        ),
        // R a local: its pass-1 interval's hi; an unbounded or unknown interval gives no literal
        (
            bin(BinOp::Lte, l(2), l(20)),
            T4V::Bool(Some(T4Lit::Le(CellId::new(10), 7.5)), true),
        ),
        (bin(BinOp::Lte, l(2), l(21)), T4V::Bool(None, true)),
        (bin(BinOp::Lte, l(2), l(22)), T4V::Bool(None, true)),
        (bin(BinOp::Lte, l(2), l(23)), T4V::Bool(None, true)),
        (bin(BinOp::Neq, l(3), k(0.0)), T4V::Bool(Some(lit), true)),
        (bin(BinOp::Neq, k(0.0), l(3)), T4V::Bool(Some(lit), true)),
        (bin(BinOp::Eq, l(3), k(0.0)), T4V::Bool(Some(lit), false)),
        (bin(BinOp::Eq, k(0.0), l(3)), T4V::Bool(Some(lit), false)),
        // != 1 of a Bool is not its truth: a 0 / 1 of unknown truth
        (bin(BinOp::Neq, l(3), k(1.0)), T4V::Bool(None, true)),
        (bin(BinOp::Add, k(2.0), k(3.0)), T4V::K(5.0)),
        (bin(BinOp::Lt, k(2.0), k(3.0)), T4V::K(1.0)),
        (bin(BinOp::Pow, k(2.0), k(3.0)), T4V::Top),
        (bin(BinOp::Atan2, k(2.0), k(3.0)), T4V::Top),
        (bin(BinOp::PdPow, k(2.0), k(3.0)), T4V::Top),
        (bin(BinOp::PdAtan2, k(2.0), k(3.0)), T4V::Top),
        (bin(BinOp::Pow, k(2.0), k(3.0)), T4V::Top),
        (bin(BinOp::Lt, l(1), k(3.0)), T4V::Bool(None, true)),
        (bin(BinOp::Eq, l(4), l(4)), T4V::Bool(None, true)),
        (bin(BinOp::Mul, l(1), k(2.0)), T4V::Top),
        (QE::Sr, T4V::Top),
        (QE::Floor(l(1)), T4V::Top),
    ];
    for (e, want) in cases {
        assert_eq!(w.on_let_v(&e, &st), want, "{:?}", e);
    }
}

/// `on_let`'s second value: whether the local depends on the path (a load of a cell stored on it, or an operand that
/// is such a local); every other local is shared by all paths.
#[test]
fn t4_on_let_path_dependence() {
    let iv = HashMap::new();
    let np = HashMap::new();
    let w = walk_of(&[], &iv, &np);
    let mut st = T4St::new();
    st.env.insert(CellId::new(30), T4Cell::Stored(T4V::K(4.0)));
    st.sloc.insert(5, T4V::K(1.0));
    let l = QV::L;
    let k = QV::K;
    let ex = Box::new(crate::expr::Ex::Num {
        lit: crate::expr::Lit::Int(1),
        loc: crate::expr::Loc { atom: 0, off: 0 },
    });
    let cases: Vec<(QE, bool)> = vec![
        (QE::Load(CellId::new(30)), true),
        (QE::Load(CellId::new(31)), false),
        (bin(BinOp::Add, l(5), k(1.0)), true),
        (bin(BinOp::Add, k(1.0), l(5)), true),
        (bin(BinOp::Add, l(6), k(1.0)), false),
        (QE::Floor(l(5)), true),
        (QE::Ceil(l(5)), true),
        (QE::Un(UnOp::Abs, l(5)), true),
        (QE::TabRead(0, l(5)), true),
        (QE::Floor(l(6)), false),
        (QE::Expr(ex.clone(), vec![l(6), l(5)]), true),
        (QE::PdExpr(ex.clone(), vec![l(5)]), true),
        (QE::Expr(ex, vec![l(6)]), false),
        (QE::Sr, false),
        (QE::Pay(0), false),
    ];
    for (e, want) in cases {
        assert_eq!(w.on_let(&e, &st).1, want, "{:?}", e);
    }
    // a path-dependent local goes to the state, a shared one to the walk; a later shared Let of the same local
    // removes the path copy
    let mut w = walk_of(&[], &iv, &np);
    let st = w
        .step(&QStmt::Let(7, QE::Load(CellId::new(30))), st)
        .expect("step");
    assert_eq!(st.sloc.get(&7), Some(&T4V::K(4.0)));
    assert!(!w.loc.contains_key(&7));
    let st = w
        .step(&QStmt::Let(7, QE::Load(CellId::new(31))), st)
        .expect("step");
    assert!(!st.sloc.contains_key(&7));
    assert_eq!(w.loc.get(&7), Some(&T4V::Old(CellId::new(31))));
}

fn dec(d: T4Dec) -> String {
    match d {
        T4Dec::Taken(b) => format!("Taken({})", b),
        T4Dec::Open(a, b, g) => format!("Open({:?}, {:?}, {:?})", a, b, g),
    }
}

/// T4.1's decided conditions: NonZero / BitsEq of a point; BitsEq(Phase(g, m), h) asserts Hit(g, m, v) only for the
/// bits of an integer v with |v| < |m| that is not -0.0 (else the then-arm is unreachable, [Q5]); BitsEq(Bool, h)
/// for bits(1.0) / bits(0.0) asserts the literal / its negation, any other h is unreachable; Rule P's pair cell's
/// entry value is decided by the path's pair facts or recorded per arm.
#[test]
fn t4_decide_conditions() {
    let iv = HashMap::new();
    let pairs: HashMap<CellId, Vec<CellId>> = [(CellId::new(40), vec![CellId::new(41)])]
        .into_iter()
        .collect();
    let mut w = walk_of(&[], &iv, &pairs);
    let lit = T4Lit::Le(CellId::new(10), 5.0);
    with_locals(
        &mut w,
        &[
            (1, T4V::K(0.0)),
            (2, T4V::K(2.0)),
            (3, T4V::Bool(Some(lit), true)),
            (4, T4V::Old(CellId::new(40))),
            (5, T4V::Old(CellId::new(50))),
            (6, T4V::Phase(CellId::new(11), 4)),
            (7, T4V::Phase(CellId::new(11), -4)),
            (8, T4V::Bool(None, true)),
            (9, T4V::Top),
            (12, T4V::Bool(Some(lit), false)),
        ],
    );
    let st = T4St::new();
    let mut known = T4St::new();
    known.pt.insert(CellId::new(40), false);
    let l = QV::L;
    let b = |x: f32| x.to_bits();
    let hit = |m: i32, v: i32, p: bool| Some((T4Lit::Hit(CellId::new(11), m, v), p));
    let cases: Vec<(QCond, &T4St, String)> = vec![
        (QCond::NonZero(l(1)), &st, "Taken(false)".into()),
        (QCond::NonZero(l(2)), &st, "Taken(true)".into()),
        (QCond::NonZero(QV::K(-0.0)), &st, "Taken(false)".into()),
        (
            QCond::NonZero(l(3)),
            &st,
            format!(
                "Open({:?}, {:?}, None)",
                Some((lit, true)),
                Some((lit, false))
            ),
        ),
        (
            QCond::NonZero(l(4)),
            &st,
            "Open(None, None, Some(40))".into(),
        ),
        (QCond::NonZero(l(4)), &known, "Taken(false)".into()),
        (QCond::NonZero(l(5)), &st, "Open(None, None, None)".into()),
        (QCond::NonZero(l(9)), &st, "Open(None, None, None)".into()),
        (QCond::BitsEq(l(2), b(2.0)), &st, "Taken(true)".into()),
        (QCond::BitsEq(l(2), b(-2.0)), &st, "Taken(false)".into()),
        (QCond::BitsEq(l(1), b(-0.0)), &st, "Taken(false)".into()),
        (
            QCond::BitsEq(l(6), b(3.0)),
            &st,
            format!("Open({:?}, {:?}, None)", hit(4, 3, true), hit(4, 3, false)),
        ),
        (
            QCond::BitsEq(l(6), b(-3.0)),
            &st,
            format!(
                "Open({:?}, {:?}, None)",
                hit(4, -3, true),
                hit(4, -3, false)
            ),
        ),
        (
            QCond::BitsEq(l(6), b(0.0)),
            &st,
            format!("Open({:?}, {:?}, None)", hit(4, 0, true), hit(4, 0, false)),
        ),
        (
            QCond::BitsEq(l(7), b(3.0)),
            &st,
            format!(
                "Open({:?}, {:?}, None)",
                hit(-4, 3, true),
                hit(-4, 3, false)
            ),
        ),
        (QCond::BitsEq(l(6), b(4.0)), &st, "Taken(false)".into()),
        (QCond::BitsEq(l(6), b(-4.0)), &st, "Taken(false)".into()),
        (QCond::BitsEq(l(6), b(-0.0)), &st, "Taken(false)".into()),
        (QCond::BitsEq(l(6), b(1.5)), &st, "Taken(false)".into()),
        (QCond::BitsEq(l(6), b(f32::NAN)), &st, "Taken(false)".into()),
        (
            QCond::BitsEq(l(6), b(f32::INFINITY)),
            &st,
            "Taken(false)".into(),
        ),
        (
            QCond::BitsEq(l(3), b(1.0)),
            &st,
            format!(
                "Open({:?}, {:?}, None)",
                Some((lit, true)),
                Some((lit, false))
            ),
        ),
        (
            QCond::BitsEq(l(12), b(1.0)),
            &st,
            format!(
                "Open({:?}, {:?}, None)",
                Some((lit, false)),
                Some((lit, true))
            ),
        ),
        (
            QCond::BitsEq(l(3), b(0.0)),
            &st,
            format!(
                "Open({:?}, {:?}, None)",
                Some((lit, false)),
                Some((lit, true))
            ),
        ),
        (
            QCond::BitsEq(l(8), b(1.0)),
            &st,
            "Open(None, None, None)".into(),
        ),
        (
            QCond::BitsEq(l(8), b(0.0)),
            &st,
            "Open(None, None, None)".into(),
        ),
        (QCond::BitsEq(l(3), b(2.0)), &st, "Taken(false)".into()),
        (QCond::BitsEq(l(8), b(-0.0)), &st, "Taken(false)".into()),
        (
            QCond::BitsEq(l(9), b(1.0)),
            &st,
            "Open(None, None, None)".into(),
        ),
        (QCond::TabIn(l(2), 0), &st, "Open(None, None, None)".into()),
    ];
    for (c, s, want) in cases {
        assert_eq!(dec(w.decide(&c, s)), want, "{:?}", c);
    }
}

/// The join (sound: what holds on either path): a cell stored with one value on both keeps it, with different
/// values is stored with an unknown value, on one path only (or maybe-stored on one) is maybe-stored; the common
/// literals and pair facts stay; a path local kept only where both agree; the larger count.
#[test]
fn t4_join_states() {
    let mut a = T4St::new();
    let mut b = T4St::new();
    a.env.insert(CellId::new(10), T4Cell::Stored(T4V::K(1.0)));
    b.env.insert(CellId::new(10), T4Cell::Stored(T4V::K(1.0)));
    a.env.insert(CellId::new(11), T4Cell::Stored(T4V::K(1.0)));
    b.env.insert(CellId::new(11), T4Cell::Stored(T4V::K(2.0)));
    a.env
        .insert(CellId::new(12), T4Cell::Stored(T4V::Inc(CellId::new(12))));
    b.env.insert(CellId::new(13), T4Cell::Maybe);
    a.env.insert(CellId::new(14), T4Cell::Maybe);
    b.env.insert(CellId::new(14), T4Cell::Stored(T4V::K(0.0)));
    a.env.insert(CellId::new(15), T4Cell::Maybe);
    b.env.insert(CellId::new(15), T4Cell::Maybe);
    let (l1, l2, l3) = (
        T4Lit::Le(CellId::new(10), 5.0),
        T4Lit::Hit(CellId::new(11), 4, 3),
        T4Lit::Le(CellId::new(12), 2.0),
    );
    a.lits = vec![(l1, true), (l2, true), (l3, true)];
    b.lits = vec![(l2, true), (l1, false), (l3, true)];
    a.sloc.insert(1, T4V::K(1.0));
    b.sloc.insert(1, T4V::K(1.0));
    a.sloc.insert(2, T4V::K(1.0));
    b.sloc.insert(2, T4V::K(3.0));
    a.sloc.insert(3, T4V::Inc(CellId::new(10)));
    a.pt.insert(CellId::new(40), true);
    b.pt.insert(CellId::new(40), true);
    a.pt.insert(CellId::new(41), false);
    b.pt.insert(CellId::new(41), true);
    a.pt.insert(CellId::new(42), false);
    a.sx = 2;
    b.sx = 3;
    let j = T4Walk::join(a.clone(), b.clone());
    let env: HashMap<CellId, T4Cell> = [
        (CellId::new(10), T4Cell::Stored(T4V::K(1.0))),
        (CellId::new(11), T4Cell::Stored(T4V::Top)),
        (CellId::new(12), T4Cell::Maybe),
        (CellId::new(13), T4Cell::Maybe),
        (CellId::new(14), T4Cell::Maybe),
        (CellId::new(15), T4Cell::Maybe),
    ]
    .into_iter()
    .collect();
    assert_eq!(j.env, env);
    // the common literals in a's order
    assert_eq!(j.lits, vec![(l2, true), (l3, true)]);
    let sloc: HashMap<u32, T4V> = [(1, T4V::K(1.0)), (2, T4V::Top), (3, T4V::Top)]
        .into_iter()
        .collect();
    assert_eq!(j.sloc, sloc);
    let pt: HashMap<CellId, bool> = [(CellId::new(40), true)].into_iter().collect();
    assert_eq!(j.pt, pt);
    assert_eq!(j.sx, 3);
    // symmetric up to the literals' order
    let k = T4Walk::join(b, a);
    assert_eq!((k.env, k.sloc, k.pt, k.sx), (env, sloc, pt, 3));
}

/// `norm`: equal states (env, literals, path locals, pair facts) merge with the larger count; more than
/// T4_MAX_STATES distinct ones are joined into one (sound, less precise); exactly T4_MAX_STATES are kept apart.
#[test]
fn t4_norm_merges_and_caps() {
    let mut a = T4St::new();
    a.sx = 1;
    let mut b = a.clone();
    b.sx = 4;
    let mut c = a.clone();
    c.env.insert(CellId::new(10), T4Cell::Stored(T4V::K(1.0)));
    let out = T4Walk::norm(vec![a.clone(), c.clone(), b]);
    assert_eq!(out.len(), 2);
    assert_eq!(out[0].sx, 4);
    assert_eq!(out[1], c);
    let many = |n: usize| -> Vec<T4St> {
        (0..n)
            .map(|i| {
                let mut s = T4St::new();
                s.sloc.insert(1, T4V::K(i as f32));
                s.env.insert(CellId::new(10), T4Cell::Stored(T4V::K(1.0)));
                s.sx = (i % 7) as u32;
                s
            })
            .collect()
    };
    assert_eq!(T4Walk::norm(many(T4_MAX_STATES)).len(), T4_MAX_STATES);
    let one = T4Walk::norm(many(T4_MAX_STATES + 1));
    assert_eq!(one.len(), 1);
    assert_eq!(one[0].sloc.get(&1), Some(&T4V::Top));
    assert_eq!(
        one[0].env.get(&CellId::new(10)),
        Some(&T4Cell::Stored(T4V::K(1.0)))
    );
    assert_eq!(one[0].sx, 6);
}

/// T4.1's walk refuses an M body it does not model: a flush (other bodies run there), a call, and a tracked counter
/// written by anything but its one `Store(c, Inc(c))` per path (SetBits / SetInc / a pd timer's two cells / a line's
/// four cells / a pd line's PD_LINE_CELLS cells / a random's state); an untracked cell written that way just loses
/// its value (Stored(Top)). After an error the walk stops.
#[test]
fn t4_step_non_store_writes() {
    let iv = HashMap::new();
    let np = HashMap::new();
    let k = QV::K;
    // (statement, the cells it writes)
    let writes: Vec<(QStmt, Vec<u32>)> = vec![
        (
            QStmt::SetBits {
                cell: CellId::new(10),
                bits: 0,
            },
            vec![10],
        ),
        (
            QStmt::SetInc {
                cell: CellId::new(10),
                f: k(1.0),
            },
            vec![10],
        ),
        (QStmt::PdTimerSet(CellId::new(10)), vec![10, 11]),
        (
            QStmt::LineSet {
                cell: CellId::new(10),
                v: k(0.0),
                ms: None,
            },
            vec![10, 11, 12, 13],
        ),
        (QStmt::LineStop(CellId::new(10)), vec![10, 11, 12, 13]),
        (
            QStmt::PdLineRamp {
                cell: CellId::new(10),
                f: k(1.0),
            },
            (10..10 + PD_LINE_CELLS).collect(),
        ),
        (
            QStmt::PdLineInv(CellId::new(10)),
            (10..10 + PD_LINE_CELLS).collect(),
        ),
        (
            QStmt::PdLineStop(CellId::new(10)),
            (10..10 + PD_LINE_CELLS).collect(),
        ),
        (QStmt::Let(0, QE::Rand(CellId::new(10))), vec![10]),
        (QStmt::Let(0, QE::PdRand(CellId::new(10))), vec![10]),
    ];
    for (s, cells) in &writes {
        // untracked: every written cell (and only those) is stored with an unknown value
        let mut w = walk_of(&[], &iv, &np);
        let st = w.step(s, T4St::new()).expect("untracked");
        assert_eq!(w.err, None, "{:?}", s);
        let mut got: Vec<u32> = st.env.keys().map(|c| c.get()).collect();
        got.sort();
        assert_eq!(&got, cells, "{:?}", s);
        assert!(st.env.values().all(|c| *c == T4Cell::Stored(T4V::Top)));
        // tracked: each written cell, as the counter, is refused by name
        for c in cells {
            let mut w = walk_of(&[*c], &iv, &np);
            assert!(w.step(s, T4St::new()).is_none(), "{:?} c{}", s, c);
            assert_eq!(
                w.err,
                Some(format!("T4: counter c{} written by a non-Store", c)),
                "{:?}",
                s
            );
        }
        // a cell next to the written ones is not refused
        let mut w = walk_of(&[cells[cells.len() - 1] + 1, 9], &iv, &np);
        assert!(w.step(s, T4St::new()).is_some(), "{:?}", s);
    }
    for (s, e) in [
        (QStmt::Flush(3), "T4: a flush in M's body"),
        (
            QStmt::Call {
                proc: 0,
                args: vec![],
            },
            "T4: a Call in a flat body",
        ),
    ] {
        let mut w = walk_of(&[], &iv, &np);
        assert!(w.step(&s, T4St::new()).is_none());
        assert_eq!(w.err.as_deref(), Some(e));
        // walk stops at the error: the Sched after it is never seen
        let mut w = walk_of(&[], &iv, &np);
        let sts = w.walk(&[s.clone(), sched(2)], vec![T4St::new()]);
        assert!(sts.is_empty());
        assert_eq!(w.err.as_deref(), Some(e));
        assert!(w.xw.is_empty());
    }
    // statements T4 does not track change nothing
    let mut w = walk_of(&[10], &iv, &np);
    for s in [
        QStmt::Clear(1),
        QStmt::SetMs {
            delay: 2,
            ms: k(1.0),
        },
        QStmt::Print {
            label: "x".into(),
            atoms: vec![],
        },
        sched(7),
    ] {
        assert_eq!(w.step(&s, T4St::new()), Some(T4St::new()), "{:?}", s);
    }
    assert!(w.rearm.is_empty() && w.xw.is_empty());
    // an empty state set walks nothing
    let mut w = walk_of(&[], &iv, &np);
    assert!(w.walk(&[sched(2)], vec![]).is_empty());
    assert!(w.xw.is_empty());
}

/// T4.1's witnesses: a re-arm Sched(M) takes the SMALLEST R of the asserted true Le literals whose counter holds its
/// increment; a Sched(X) the first asserted true Hit whose gate counter holds its increment, and counts one.
#[test]
fn t4_step_witnesses() {
    let iv = HashMap::new();
    let np = HashMap::new();
    let mut st = T4St::new();
    st.env
        .insert(CellId::new(10), T4Cell::Stored(T4V::Inc(CellId::new(10))));
    st.env
        .insert(CellId::new(11), T4Cell::Stored(T4V::Inc(CellId::new(11))));
    st.env.insert(CellId::new(12), T4Cell::Stored(T4V::K(3.0)));
    st.lits = vec![
        (T4Lit::Le(CellId::new(10), 9.0), true),
        (T4Lit::Le(CellId::new(11), 3.0), true),
        (T4Lit::Le(CellId::new(12), 1.0), true),
        (T4Lit::Le(CellId::new(10), 2.0), false),
        (T4Lit::Hit(CellId::new(12), 4, 1), true),
        (T4Lit::Hit(CellId::new(11), 8, 2), false),
        (T4Lit::Hit(CellId::new(10), 4, 3), true),
        (T4Lit::Hit(CellId::new(11), 4, 2), true),
    ];
    let mut w = walk_of(&[], &iv, &np);
    let st = w.step(&sched(1), st).expect("re-arm");
    assert_eq!(w.rearm, vec![Some((CellId::new(11), 3.0))]);
    let st = w.step(&sched(2), st).expect("send");
    let st = w.step(&sched(2), st).expect("send");
    assert_eq!(
        w.xw,
        vec![Some((CellId::new(10), 4, 3)), Some((CellId::new(10), 4, 3))]
    );
    assert_eq!(st.sx, 2);
    // no usable literal: None witnesses
    let mut w = walk_of(&[], &iv, &np);
    let mut bare = T4St::new();
    bare.lits = vec![
        (T4Lit::Le(CellId::new(10), 9.0), true),
        (T4Lit::Hit(CellId::new(10), 4, 3), true),
    ];
    let bare = w.step(&sched(1), bare).expect("re-arm");
    let bare = w.step(&sched(2), bare).expect("send");
    assert_eq!(w.rearm, vec![None]);
    assert_eq!(w.xw, vec![None]);
    assert_eq!(bare.sx, 1);
    // the enforcing pass: a tracked counter stored twice on one path, or stored with anything but its increment
    let mut w = walk_of(&[10], &iv, &np);
    let mut st = T4St::new();
    st.env
        .insert(CellId::new(10), T4Cell::Stored(T4V::Inc(CellId::new(10))));
    w.loc.insert(1, T4V::Inc(CellId::new(10)));
    assert!(w
        .step(&QStmt::Store(CellId::new(10), QV::L(1)), st)
        .is_none());
    assert_eq!(
        w.err.as_deref(),
        Some("T4: c10 is stored other than by one increment per dispatch")
    );
    let mut w = walk_of(&[10], &iv, &np);
    w.loc.insert(1, T4V::Inc(CellId::new(10)));
    let st = w
        .step(&QStmt::Store(CellId::new(10), QV::L(1)), T4St::new())
        .expect("one increment");
    assert_eq!(
        st.env.get(&CellId::new(10)),
        Some(&T4Cell::Stored(T4V::Inc(CellId::new(10))))
    );
    assert!(w
        .step(&QStmt::Store(CellId::new(10), QV::K(1.0)), T4St::new())
        .is_none());
}

/// T4.2's reset walk refuses a call; an If whose arms both leave c unstored leaves it unstored.
#[test]
fn t4_reset_walk_call_and_unstored_arms() {
    assert_eq!(
        t4_reset_walk(
            &[QStmt::Call {
                proc: 0,
                args: vec![]
            }],
            CellId::new(10),
            1,
            None
        ),
        Err("T4: a Call in a flat body".into())
    );
    let c = QCond::NonZero(QV::L(0));
    let body = vec![QStmt::If(c.clone(), vec![QStmt::Clear(1)], vec![])];
    assert_eq!(t4_reset_walk(&body, CellId::new(10), 1, None), Ok(None));
    // a store before the If survives it: both arms keep (k, k, true)
    let body = vec![
        QStmt::Store(CellId::new(10), QV::K(2.0)),
        QStmt::If(c, vec![QStmt::Clear(1)], vec![]),
        sched(1),
    ];
    assert_eq!(
        t4_reset_walk(&body, CellId::new(10), 1, None),
        Ok(Some((2.0, 2.0, true)))
    );
    // a larger constant than 2^20 is refused
    assert!(t4_reset_walk(
        &[QStmt::Store(CellId::new(10), QV::K(2097152.0))],
        CellId::new(10),
        1,
        None
    )
    .is_err());
    assert_eq!(
        t4_reset_walk(
            &[QStmt::Store(CellId::new(10), QV::K(1048576.0))],
            CellId::new(10),
            1,
            None
        ),
        Ok(Some((1048576.0, 1048576.0, true)))
    );
}

// ---- the whole rule (T4.0-T4.5) on probe p78a --------------------------------------------------------------------

/// p78a's queue program (switch ON) in `mode`, and its declared ranges (as build_queue builds them).
fn p78a(mode: CompatMode) -> (QueuePlan, HashMap<u32, (f32, f32)>) {
    let pd = std::fs::read_to_string(format!(
        "{}/testdata/fm14/probes/p78a_burst_sel_pipe.pd",
        env!("CARGO_MANIFEST_DIR")
    ))
    .expect("probe p78a");
    let mut p = crate::pdparse::parse_patch(&pd).expect("parses");
    p.compat = mode;
    RANGE_SWITCH_TEST.with(|c| c.set(Some(true)));
    let r = ControlPlan::build(&p).map(|p| p.expect("plan").queue.expect("queue plan"));
    RANGE_SWITCH_TEST.with(|c| c.set(None));
    let q = r.expect("p78a builds with the switch ON");
    let ranges = q
        .params
        .iter()
        .filter(|p| p.ptype == 0 && p.min.is_finite() && p.max.is_finite() && p.min <= p.max)
        .map(|p| (p.hash, (p.min, p.max)))
        .collect();
    (q, ranges)
}

/// The pipe X of p78a (origin node 17).
fn pipe_of(q: &QueuePlan) -> usize {
    q.delays
        .iter()
        .position(|d| d.origin == NodeId::new(17))
        .expect("pipe")
}

/// The target whose body is delay `d`'s dispatch.
fn body_of(q: &QueuePlan, d: u32) -> usize {
    q.targets
        .iter()
        .position(|t| t.delay == Some(d))
        .expect("body")
}

fn t4(q: &QueuePlan, r: &HashMap<u32, (f32, f32)>, pd: Option<bool>) -> Result<(u32, bool), Diag> {
    let none = HashMap::new();
    let ext = HashSet::new();
    timing_bound_count_why(
        &q.targets,
        &q.cells,
        &q.delays,
        pipe_of(q),
        &none,
        &ext,
        r,
        pd,
    )
}

/// The cells and delays of p78a's program the tests below rely on, read from the program itself: (X, M, the metro
/// P, the counter C, the gate counter G). p78a (probes/GOLDENS.md): X = pipe 50, M = the `del 0` whose body counts to
/// R = 5, P = the `metro 200` (period 200 + 100 T, T in [0, 1]), G counts M's dispatches `% 4`, `sel 3` sends.
struct P78 {
    x: u32,
    m: u32,
    p: u32,
    c: CellId,
    g: CellId,
}

fn p78_ids(q: &QueuePlan) -> P78 {
    let x = pipe_of(q) as u32;
    // M: the delay whose body schedules X
    let m = q
        .targets
        .iter()
        .find(|t| sched_count(&t.body, x) > 0)
        .and_then(|t| t.delay)
        .expect("M");
    // P: the other delay with a body that schedules M
    let p = q
        .targets
        .iter()
        .filter(|t| t.delay.is_some() && t.delay != Some(m) && sched_count(&t.body, m) > 0)
        .map(|t| t.delay.unwrap())
        .next()
        .expect("P");
    let mb = &q.targets[body_of(q, m)].body;
    // C and G: the cells of T4.1's re-arm and gate witnesses in M's body
    let iv = HashMap::new();
    let np = HashMap::new();
    let mut w = T4Walk {
        x,
        m,
        tracked: HashSet::new(),
        iv: &iv,
        pairs: &np,
        loc: HashMap::new(),
        rearm: Vec::new(),
        xw: Vec::new(),
        err: None,
    };
    w.walk(mb, vec![T4St::new()]);
    P78 {
        x,
        m,
        p,
        c: w.rearm[0].expect("re-arm witness").0,
        g: w.xw[0].expect("gate witness").0,
    }
}

/// Every statement of every body, rewritten by `f` (None keeps it); nested arms too.
fn rewrite(body: &[QStmt], f: &dyn Fn(&QStmt) -> Option<Vec<QStmt>>) -> Vec<QStmt> {
    let mut out = Vec::new();
    for s in body {
        if let Some(r) = f(s) {
            out.extend(r);
            continue;
        }
        match s {
            QStmt::If(c, a, b) => out.push(QStmt::If(c.clone(), rewrite(a, f), rewrite(b, f))),
            _ => out.push(s.clone()),
        }
    }
    out
}

fn rewrite_all(q: &mut QueuePlan, f: &dyn Fn(&QStmt) -> Option<Vec<QStmt>>) {
    for t in q.targets.iter_mut() {
        t.body = rewrite(&t.body, f);
    }
}

#[track_caller]
fn err_of(q: &QueuePlan, r: &HashMap<u32, (f32, f32)>) -> String {
    t4(q, r, None).expect_err("T4 refuses").into_text()
}

/// T4.5 on p78a, hvcc mode (GOLDENS.md / section 43 item 4: bound 3, the sample-rate floor recorded): C counts to R = 5 from
/// the resets' kmin = 1 -> J = 5; P's period >= 200 ms, X <= 50 ms -> rho = 400 (1 + 1e-9) / (1600 (1 - 1e-5) - 1) =
/// 0.25 -> n_e = 1 -> N = 10; the gate `% 4` -> ceil(10 / 4) = 3, one Sched(X) per path.
#[test]
fn t4_p78a_bound_hvcc() {
    let (q, r) = p78a(CompatMode::Hvcc);
    let id = p78_ids(&q);
    assert_eq!(q.cells[id.c.index()], 0.0);
    assert_eq!(t4(&q, &r, None), Ok((3, true)));
    assert_eq!(
        timing_bound_count(
            &q.targets,
            &q.cells,
            &q.delays,
            id.x as usize,
            &HashMap::new(),
            &HashSet::new(),
            &r,
            None
        ),
        Some((3, true))
    );
    // R = 6 -> J = 6, N = 12, ceil(12 / 4) = 3; R = 7 -> N = 14 -> 4; R = 9 -> N = 18 -> 5
    for (rr, want) in [(6.0f32, 3u32), (7.0, 4), (9.0, 5), (1.0, 1)] {
        let mut q2 = q.clone();
        rewrite_all(&mut q2, &|s| match s {
            QStmt::Let(l, QE::Bin(BinOp::Lte, a, QV::K(k))) if *k == 5.0 => Some(vec![QStmt::Let(
                *l,
                QE::Bin(BinOp::Lte, a.clone(), QV::K(rr)),
            )]),
            _ => None,
        });
        assert_eq!(t4(&q2, &r, None), Ok((want, true)), "R = {}", rr);
    }
    // without the gate (`sel 3` always sends): c_x N = 10 > 8, refused with the counts in the text
    let mut ng = q.clone();
    rewrite_all(&mut ng, &|s| match s {
        QStmt::If(QCond::BitsEq(_, h), a, b) if *h == 3.0f32.to_bits() => Some(vec![QStmt::If(
            QCond::NonZero(QV::K(1.0)),
            a.clone(),
            b.clone(),
        )]),
        _ => None,
    });
    let e = err_of(&ng, &r);
    assert!(
        e.starts_with("T4: bound 10 > 8 (resets per window 1, dispatches per reset 5, gate None"),
        "{}",
        e
    );
    // X's delay 1000 ms: rho = 8000 (1 + 1e-9) / 1598.98 = 5.003 -> n_e = 6, N = 35, ceil(35 / 4) = 9 > 8
    let mut long = q.clone();
    long.delays[id.x as usize].init_ms = 1000.0;
    let e = err_of(&long, &r);
    assert!(
        e.starts_with("T4: bound 9 > 8 (resets per window 6,"),
        "{}",
        e
    );
    // 600 ms: rho = 3.0019 -> n_e = 4, N = 25 -> 7, accepted
    long.delays[id.x as usize].init_ms = 600.0;
    assert_eq!(t4(&long, &r, None), Ok((7, true)));
}

/// T4.4 without a metro: target 0 the only reset body -> n_e = 1 and no sr floor (the bound needs none).
#[test]
fn t4_p78a_target0_only_resets() {
    for (mode, pd) in [
        (CompatMode::Hvcc, None),
        (CompatMode::Libpd, Some(false)),
        (CompatMode::Pdlang, Some(true)),
    ] {
        let (mut q, r) = p78a(mode);
        let id = p78_ids(&q);
        let pb = body_of(&q, id.p);
        // P's body keeps re-arming itself but no longer resets C or schedules M
        let (c, m) = (id.c, id.m);
        q.targets[pb].body = rewrite(&q.targets[pb].body, &|s| match s {
            QStmt::Store(k, _) if *k == c => Some(vec![]),
            QStmt::Sched { delay, .. } if *delay == m => Some(vec![]),
            _ => None,
        });
        assert_eq!(t4(&q, &r, pd), Ok((3, false)), "{:?}", mode);
    }
}

/// T4.0's refusals, one changed statement each.
#[test]
fn t4_p78a_feeder_refusals() {
    let (q, r) = p78a(CompatMode::Hvcc);
    let id = p78_ids(&q);
    let sx = QStmt::Sched {
        delay: id.x,
        target: 0,
        pay: vec![],
    };
    let none = HashMap::new();
    let ext = HashSet::new();
    assert_eq!(
        timing_bound_count_why(&[], &q.cells, &q.delays, 0, &none, &ext, &r, None),
        Err("no targets".into())
    );
    // a host body schedules X
    let host = q
        .targets
        .iter()
        .position(|t| t.host.is_some())
        .expect("host body");
    let mut a = q.clone();
    a.targets[host].body.push(sx.clone());
    assert_eq!(err_of(&a, &r), "X is scheduled by a host / env body");
    // P's body schedules X too: two feeders
    let mut b = q.clone();
    let pb = body_of(&q, id.p);
    b.targets[pb].body.push(sx.clone());
    assert_eq!(err_of(&b, &r), "2 feeding delays");
    // X's own body is the only feeder
    let mut c = q.clone();
    let mb = body_of(&q, id.m);
    let xb = body_of(&q, id.x);
    let x = id.x;
    c.targets[mb].body = rewrite(&q.targets[mb].body, &|s| match s {
        QStmt::Sched { delay, .. } if *delay == x => Some(vec![]),
        _ => None,
    });
    c.targets[xb].body.push(sx.clone());
    assert_eq!(err_of(&c, &r), "X feeds itself");
    // target 0 schedules X
    let mut d = q.clone();
    d.targets[0].body.push(sx);
    assert_eq!(err_of(&d, &r), "X is scheduled by target 0");
    // a flush of M, of X, or of a delay whose body schedules M (P), anywhere
    for f in [id.m, id.x, id.p] {
        let mut e = q.clone();
        e.targets[0].body.push(QStmt::Flush(f));
        assert_eq!(err_of(&e, &r), "a flush reaches X or M", "flush d{}", f);
    }
    // M not restartable: target 0's last Sched(M) without its Clear
    let mut g = q.clone();
    let m = id.m;
    g.targets[0].body = rewrite(&q.targets[0].body, &|s| match s {
        QStmt::Clear(k) if *k == m => Some(vec![]),
        _ => None,
    });
    assert_eq!(
        err_of(&g, &r),
        format!(
            "T1: a Sched(d{}) without a Clear before it on some path",
            id.m
        )
    );
}

/// T4.1 / T4.2 / T4.3 refusals on p78a, one change each.
#[test]
fn t4_p78a_counter_refusals() {
    let (q, r) = p78a(CompatMode::Hvcc);
    let id = p78_ids(&q);
    let mb = body_of(&q, id.m);
    let (c, m, g, x) = (id.c, id.m, id.g, id.x);
    // a flush in M's body of a delay with no body (it reaches neither X nor M): the walk refuses it
    let mut a = q.clone();
    let nd = q.delays.len() as u32;
    a.targets[mb].body.insert(0, QStmt::Flush(nd));
    assert_eq!(err_of(&a, &r), "T4: a flush in M's body");
    // M's body never re-arms M
    let mut b = q.clone();
    b.targets[mb].body = rewrite(&q.targets[mb].body, &|s| match s {
        QStmt::Sched { delay, .. } if *delay == m => Some(vec![]),
        _ => None,
    });
    assert_eq!(
        err_of(&b, &r),
        "T4: M never re-arms itself (no burst to count)"
    );
    // an unguarded re-arm
    let mut b2 = q.clone();
    b2.targets[mb].body.push(QStmt::Clear(m));
    b2.targets[mb].body.push(QStmt::Sched {
        delay: m,
        target: 0,
        pay: vec![],
    });
    assert_eq!(
        err_of(&b2, &r),
        format!("T4: a re-arm of d{} without a counter guard", m)
    );
    // a second counter c90 guards another re-arm
    let mut b3 = q.clone();
    let l = QV::L;
    b3.targets[mb].body.extend([
        QStmt::Let(90, QE::Load(CellId::new(90))),
        QStmt::Let(91, QE::Bin(BinOp::Add, l(90), QV::K(1.0))),
        QStmt::Store(CellId::new(90), l(91)),
        QStmt::Let(92, QE::Bin(BinOp::Lte, l(91), QV::K(3.0))),
        QStmt::If(
            QCond::NonZero(l(92)),
            vec![
                QStmt::Clear(m),
                QStmt::Sched {
                    delay: m,
                    target: 0,
                    pay: vec![],
                },
            ],
            vec![],
        ),
    ]);
    assert_eq!(err_of(&b3, &r), "T4: two counters guard M's re-arms");
    // the enforcing pass: a second store of C on M's path
    let mut b4 = q.clone();
    b4.targets[mb].body.push(QStmt::Store(c, QV::K(0.0)));
    assert_eq!(
        err_of(&b4, &r),
        format!(
            "T4: c{} is stored other than by one increment per dispatch",
            c
        )
    );
    // C (or G) range-wild: in ext, or written by a non-Store anywhere (here a host body's SetBits of C)
    for k in [c, g] {
        let ext: HashSet<CellId> = [k].into_iter().collect();
        let e = timing_bound_count_why(
            &q.targets,
            &q.cells,
            &q.delays,
            x as usize,
            &HashMap::new(),
            &ext,
            &r,
            None,
        )
        .unwrap_err();
        assert_eq!(
            e.text(),
            format!("T4: counter c{} is not a plain Store cell", k)
        );
    }
    // C's init not an integer / above 2^20
    for v in [0.5f32, 2097152.0, f32::NAN] {
        let mut d = q.clone();
        d.cells[c.index()] = v;
        assert_eq!(err_of(&d, &r), format!("T4: counter c{}'s init {}", c, v));
    }
    // G stored outside M's bodies
    let mut e = q.clone();
    e.targets[0].body.push(QStmt::Store(g, QV::K(0.0)));
    assert_eq!(
        err_of(&e, &r),
        format!("T4: the gate counter c{} is stored outside M's bodies", g)
    );
    // a host body resets C: neither target 0 nor the one metro
    let host = q
        .targets
        .iter()
        .position(|t| t.host.is_some())
        .expect("host");
    let mut f = q.clone();
    f.targets[host].body.push(QStmt::Store(c, QV::K(0.0)));
    assert_eq!(
        err_of(&f, &r),
        format!(
            "T4: t{} resets c{} / schedules M outside target 0 and one metro",
            host, c
        )
    );
    // a reset body that schedules M before storing C (T4.2)
    let mut f2 = q.clone();
    f2.targets[0].body.insert(0, QStmt::Clear(m));
    f2.targets[0].body.insert(
        1,
        QStmt::Sched {
            delay: m,
            target: 0,
            pay: vec![],
        },
    );
    assert_eq!(
        err_of(&f2, &r),
        format!(
            "T4: a Sched(d{}) outside its bodies without a reset of c{} before it",
            m, c
        )
    );
    // nothing resets C (and nothing outside M's bodies schedules M)
    let mut h = q.clone();
    for ti in 0..h.targets.len() {
        if ti == mb {
            continue;
        }
        h.targets[ti].body = rewrite(&h.targets[ti].body, &|s| match s {
            QStmt::Store(k, _) if *k == c => Some(vec![]),
            QStmt::Sched { delay, .. } if *delay == m => Some(vec![]),
            QStmt::Clear(k) if *k == m => Some(vec![]),
            _ => None,
        });
    }
    assert_eq!(err_of(&h, &r), format!("T4: nothing resets c{}", c));
    // R's largest value: 2^23 is refused as an inexact counter range, 2^20 + 1 dispatches per reset too many
    for (rr, want) in [
        (8388608.0f32, "T4: the re-arm bound 8388608".to_string()),
        (1048577.0, "T4: 1048577 dispatches per reset".to_string()),
    ] {
        let mut i = q.clone();
        rewrite_all(&mut i, &|s| match s {
            QStmt::Let(l, QE::Bin(BinOp::Lte, a, QV::K(k))) if *k == 5.0 => Some(vec![QStmt::Let(
                *l,
                QE::Bin(BinOp::Lte, a.clone(), QV::K(rr)),
            )]),
            _ => None,
        });
        assert_eq!(err_of(&i, &r), want);
    }
    // 2^20 dispatches per reset (R = 2^20, kmin = 1) is the largest J: refused only by the bound
    let mut i = q.clone();
    rewrite_all(&mut i, &|s| match s {
        QStmt::Let(l, QE::Bin(BinOp::Lte, a, QV::K(k))) if *k == 5.0 => Some(vec![QStmt::Let(
            *l,
            QE::Bin(BinOp::Lte, a.clone(), QV::K(1048576.0)),
        )]),
        _ => None,
    });
    assert!(err_of(&i, &r).starts_with("T4: bound "));
}

/// T4.5's gate conditions: G's init an integer with |init| <= 2^24, and a gate a saturated counter (2^24) would pass
/// every time is refused: ModBi(2^24, 4) = 0, so `sel 0` is refused and `sel 1` is not.
#[test]
fn t4_p78a_gate_refusals() {
    let (q, r) = p78a(CompatMode::Hvcc);
    let id = p78_ids(&q);
    let g = id.g;
    for v in [0.5f32, 16777218.0] {
        let mut a = q.clone();
        a.cells[g.index()] = v;
        assert_eq!(
            err_of(&a, &r),
            format!("T4: gate counter c{}'s init {}", g, v)
        );
    }
    let mut a = q.clone();
    a.cells[g.index()] = 16777216.0;
    assert_eq!(t4(&a, &r, None), Ok((3, true)));
    let sel = |v: f32| {
        let mut b = q.clone();
        rewrite_all(&mut b, &|s| match s {
            QStmt::If(QCond::BitsEq(x, h), t, e) if *h == 3.0f32.to_bits() => {
                Some(vec![QStmt::If(
                    QCond::BitsEq(x.clone(), v.to_bits()),
                    t.clone(),
                    e.clone(),
                )])
            }
            _ => None,
        });
        b
    };
    assert_eq!(
        err_of(&sel(0.0), &r),
        "T4: a saturated gate counter would pass every message"
    );
    assert_eq!(t4(&sel(1.0), &r, None), Ok((3, true)));
}

/// T4.4's conditions on X's delay and on the metro P (hvcc mode).
#[test]
fn t4_p78a_window_refusals() {
    let (q, r) = p78a(CompatMode::Hvcc);
    let id = p78_ids(&q);
    let (x, p) = (id.x, id.p);
    for v in [f32::INFINITY, f32::NAN] {
        let mut a = q.clone();
        a.delays[x as usize].init_ms = v;
        assert_eq!(err_of(&a, &r), "non-finite init delay");
    }
    // a negative creation delay counts as 0: W = 0 -> n_e = 1, the same bound
    let mut a = q.clone();
    a.delays[x as usize].init_ms = -5.0;
    assert_eq!(t4(&a, &r, None), Ok((3, true)));
    // W >= 2^32 / 192 ms
    let mut a = q.clone();
    a.delays[x as usize].init_ms = 4294967296.0 / 192.0;
    assert!(err_of(&a, &r).starts_with("X's largest delay "));
    // X's delay written in samples (a SetSamples into X)
    let host = q
        .targets
        .iter()
        .position(|t| t.host.is_some())
        .expect("host");
    let mut b = q.clone();
    b.targets[host].body.push(QStmt::SetSamples {
        delay: x,
        v: QV::K(10.0),
    });
    assert_eq!(err_of(&b, &r), "X's delay written in samples");
    // X's delay written in ms: its pass-1 hi counts; a NaN value is refused
    let mut b = q.clone();
    b.targets[host].body.push(QStmt::SetMs {
        delay: x,
        ms: QV::K(600.0),
    });
    assert_eq!(t4(&b, &r, None), Ok((7, true)));
    let mut b = q.clone();
    b.targets[host].body.push(QStmt::SetMs {
        delay: x,
        ms: QV::K(f32::NAN),
    });
    assert_eq!(err_of(&b, &r), format!("X's write in t{} may be NaN", host));
    // P not restartable: a host body schedules P without a Clear before it (target 0 starts clear)
    let mut c = q.clone();
    c.targets[host].body.push(QStmt::Sched {
        delay: p,
        target: 0,
        pay: vec![],
    });
    assert_eq!(
        err_of(&c, &r),
        format!("T4: the reset metro d{} is not restartable", p)
    );
    // P's delay written in ms (not metro.pd's samples form)
    let mut d = q.clone();
    d.targets[host].body.push(QStmt::SetMs {
        delay: p,
        ms: QV::K(200.0),
    });
    assert_eq!(
        err_of(&d, &r),
        format!("T4: d{}'s delay is not written in metro.pd's form", p)
    );
    // P's period never written (every SetSamples of P dropped)
    let mut e = q.clone();
    rewrite_all(&mut e, &|s| match s {
        QStmt::SetSamples { delay, .. } if *delay == p => Some(vec![]),
        _ => None,
    });
    assert_eq!(
        err_of(&e, &r),
        format!("T4: d{}'s period is never written", p)
    );
    // target 0 schedules P before writing its period
    let mut f = q.clone();
    f.targets[0].body.insert(0, QStmt::Clear(p));
    f.targets[0].body.insert(
        1,
        QStmt::Sched {
            delay: p,
            target: 0,
            pay: vec![],
        },
    );
    assert_eq!(
        err_of(&f, &r),
        format!("T4: target 0 schedules d{} before writing its period", p)
    );
    // the period's range: T in [-2, -2] gives 200 - 200 = 0 ms (lo_B <= 0); the creation value 200 stays in the
    // interval, so a host range alone cannot make lo_B small: set P's init cell too
    let rr: HashMap<u32, (f32, f32)> = r.keys().map(|h| (*h, (-2.0, -2.0))).collect();
    let pcell = q
        .cells
        .iter()
        .position(|v| *v == 200.0)
        .expect("P's period cell");
    let mut g = q.clone();
    g.cells[pcell] = 0.0;
    let e = t4(&g, &rr, None).unwrap_err();
    assert!(
        e.text().starts_with(&format!("T4: d{}'s period Iv", p)),
        "{}",
        e
    );
    // B = 0.2 ms: lo_B r (1 - 1e-5) - 1 = 0.6 < 1, no spacing at the floor
    let rr: HashMap<u32, (f32, f32)> = r.keys().map(|h| (*h, (-1.998, -1.998))).collect();
    g.cells[pcell] = 0.2;
    let e = t4(&g, &rr, None).unwrap_err();
    assert!(
        e.text().starts_with(&format!("T4: d{}'s period ", p))
            && e.text().ends_with(" ms gives no spacing at the floor"),
        "{}",
        e
    );
}

/// The pd modes (pipebound.rs): P's period in ms from its creation value (200) and its feasible writes
/// ([200, 300]); X's creation delay 50 ms, never written. libpd: floor(50 / 200) + 1 = 1 dispatch of P per window;
/// pdlang (`sample-clock`): floor((50 * 8 + 2) / (200 * 8 - 1)) + 1 = 1. So N = (1 + 1) 5 = 10 -> ceil(10 / 4) = 3 as
/// in hvcc mode; the floor is recorded only with the sample clock. The pd cap is PD_DELAY_SLOTS_MAX (256).
#[test]
fn t4_p78a_pd_modes() {
    for (mode, sclock) in [(CompatMode::Libpd, false), (CompatMode::Pdlang, true)] {
        let (q, r) = p78a(mode);
        let id = p78_ids(&q);
        assert_eq!(t4(&q, &r, Some(sclock)), Ok((3, sclock)), "{:?}", mode);
        // R = 127 -> J = 127, N = 254, ceil(254 / 4) = 64: within the largest pd pool
        let with_r = |rr: f32| {
            let mut q2 = q.clone();
            rewrite_all(&mut q2, &|s| match s {
                QStmt::Let(l, QE::Bin(BinOp::Lte, a, QV::K(k))) if *k == 5.0 => {
                    Some(vec![QStmt::Let(
                        *l,
                        QE::Bin(BinOp::Lte, a.clone(), QV::K(rr)),
                    )])
                }
                _ => None,
            });
            q2
        };
        assert_eq!(t4(&with_r(127.0), &r, Some(sclock)), Ok((64, sclock)));
        // without the gate (`sel 3` always sends): c_x N = 10, within the pd cap
        let mut ng = q.clone();
        rewrite_all(&mut ng, &|s| match s {
            QStmt::If(QCond::BitsEq(_, h), a, b) if *h == 3.0f32.to_bits() => {
                Some(vec![QStmt::If(
                    QCond::NonZero(QV::K(1.0)),
                    a.clone(),
                    b.clone(),
                )])
            }
            _ => None,
        });
        assert_eq!(t4(&ng, &r, Some(sclock)), Ok((10, sclock)));
        // R = 512 -> N = 1024 -> 256, the cap; R = 513 -> N = 1026 -> 257 > 256, refused
        assert_eq!(t4(&with_r(512.0), &r, Some(sclock)), Ok((256, sclock)));
        let e = t4(&with_r(513.0), &r, Some(sclock)).unwrap_err();
        assert!(
            e.text()
                .starts_with("T4 (pd): bound 257 > 256 (windows [1.0], dispatches per reset 513,"),
            "{}",
            e
        );
        // P's creation period 0 ms: pd_windows refuses, prefixed
        let mut a = q.clone();
        a.delays[id.p as usize].init_ms = 0.0;
        let e = t4(&a, &r, Some(sclock)).unwrap_err();
        assert!(e.text().starts_with("T4 (pd): creation ms"), "{}", e);
        // P not restartable: a host body schedules P without a Clear
        let mut b = q.clone();
        let host = q
            .targets
            .iter()
            .position(|t| t.host.is_some())
            .expect("host");
        b.targets[host].body.push(QStmt::Sched {
            delay: id.p,
            target: 0,
            pay: vec![],
        });
        assert_eq!(
            t4(&b, &r, Some(sclock)).map_err(Diag::into_text),
            Err(format!("T4: the reset metro d{} is not restartable", id.p))
        );
    }
}

// ---- edge cases of the T4 walk ---------------------------------------------------------------------------------------

/// `Bool == k` for k != 0 is not the literal's negation: a 0 / 1 of unknown truth (only `== 0` negates).
#[test]
fn t4_eq_nonzero_is_not_a_negation() {
    let iv = HashMap::new();
    let np = HashMap::new();
    let mut w = walk_of(&[], &iv, &np);
    let lit = T4Lit::Le(CellId::new(10), 5.0);
    with_locals(&mut w, &[(3, T4V::Bool(Some(lit), true))]);
    let st = T4St::new();
    for e in [
        bin(BinOp::Eq, QV::L(3), QV::K(1.0)),
        bin(BinOp::Eq, QV::K(1.0), QV::L(3)),
        bin(BinOp::Eq, QV::L(3), QV::K(2.0)),
    ] {
        assert_eq!(w.on_let_v(&e, &st), T4V::Bool(None, true), "{:?}", e);
    }
}

/// The walk stops at the first error: a later statement on a surviving path neither runs nor replaces the error.
#[test]
fn t4_walk_stops_at_first_error() {
    let iv = HashMap::new();
    let np = HashMap::new();
    let l = QV::L;
    // path A stores the counter in the If, so its second store is refused; path B goes on to the flush
    let body = vec![
        QStmt::Let(1, QE::Load(CellId::new(10))),
        QStmt::Let(2, bin(BinOp::Add, l(1), QV::K(1.0))),
        QStmt::If(
            QCond::NonZero(l(99)),
            vec![QStmt::Store(CellId::new(10), l(2))],
            vec![],
        ),
        QStmt::Store(CellId::new(10), l(2)),
        QStmt::Flush(3),
        sched(2),
    ];
    let mut w = walk_of(&[10], &iv, &np);
    let sts = w.walk(&body, vec![T4St::new()]);
    assert_eq!(
        w.err.as_deref(),
        Some("T4: c10 is stored other than by one increment per dispatch")
    );
    assert_eq!(sts.len(), 1);
    assert!(w.xw.is_empty());
}

/// T4.2: an If whose arms both store c, one of them on only some of its paths, stores c on some paths only (`must`
/// false), so a Sched(M) after it is refused.
#[test]
fn t4_reset_walk_must_needs_both_arms() {
    let c = || QCond::NonZero(QV::L(0));
    let arms = QStmt::If(
        c(),
        vec![QStmt::Store(CellId::new(10), QV::K(2.0))],
        vec![QStmt::If(
            c(),
            vec![QStmt::Store(CellId::new(10), QV::K(5.0))],
            vec![],
        )],
    );
    assert_eq!(
        t4_reset_walk(std::slice::from_ref(&arms), CellId::new(10), 1, None),
        Ok(Some((2.0, 5.0, false)))
    );
    assert!(t4_reset_walk(&[arms, sched(1)], CellId::new(10), 1, None).is_err());
}

/// T4.5's gate needs EVERY Sched(X) witnessed by one (G, m, v): an extra unwitnessed Sched(X) in M's body drops the
/// gate, so the bound is c_x N = 2 * 10 = 20 > 8 (refused).
#[test]
fn t4_p78a_gate_needs_every_send_witnessed() {
    let (mut q, r) = p78a(CompatMode::Hvcc);
    let id = p78_ids(&q);
    let mb = body_of(&q, id.m);
    q.targets[mb].body.push(QStmt::Sched {
        delay: id.x,
        target: 0,
        pay: vec![],
    });
    let e = err_of(&q, &r);
    assert!(
        e.starts_with("T4: bound 20 > 8 (resets per window 1, dispatches per reset 5, gate None, sends per dispatch 2"),
        "{}",
        e
    );
}

/// T4.2's counter init bound is inclusive: |init| = 2^20 is accepted.
#[test]
fn t4_p78a_counter_init_edge() {
    let (q, r) = p78a(CompatMode::Hvcc);
    let id = p78_ids(&q);
    for v in [1048576.0f32, -1048576.0] {
        let mut a = q.clone();
        a.cells[id.c.index()] = v;
        assert_eq!(t4(&a, &r, None), Ok((3, true)), "init {}", v);
    }
}

/// T4.2's reset bodies: target 0 and the bodies of ONE delay P, never X's or M's; a second body of the same P is fine.
#[test]
fn t4_p78a_reset_bodies() {
    let (q, r) = p78a(CompatMode::Hvcc);
    let id = p78_ids(&q);
    let (c, m) = (id.c, id.m);
    let xb = body_of(&q, id.x);
    let pb = body_of(&q, id.p);
    let want = format!(
        "T4: t{} resets c{} / schedules M outside target 0 and one metro",
        xb, c
    );
    // X's body resets C (P's resets kept: X is a second reset delay)
    let mut a = q.clone();
    a.targets[xb].body.push(QStmt::Store(c, QV::K(0.0)));
    assert_eq!(err_of(&a, &r), want);
    // X's body is the only reset delay (P no longer resets C or schedules M): still refused, X is never P
    let mut b = a.clone();
    b.targets[pb].body = rewrite(&b.targets[pb].body, &|s| match s {
        QStmt::Store(k, _) if *k == c => Some(vec![]),
        QStmt::Sched { delay, .. } if *delay == m => Some(vec![]),
        _ => None,
    });
    assert_eq!(err_of(&b, &r), want);
    // a second body of P that resets the same way: one metro, accepted with the same bound
    let mut d = q.clone();
    let dup = d.targets[pb].clone();
    d.targets.push(dup);
    assert_eq!(t4(&d, &r, None), Ok((3, true)));
}

/// T4.4: each of P's period interval conditions alone refuses (NaN with finite bounds; an unbounded hi with a finite
/// positive lo). The first write that fails is named exactly: a later write (a two-atom host body's, whose 0 * inf
/// is NaN) must not be the one reported.
#[test]
fn t4_p78a_period_interval_each_condition() {
    let (q, r) = p78a(CompatMode::Hvcc);
    let id = p78_ids(&q);
    let p = id.p;
    // a host body writes P in metro.pd's form from a new cell c whose init is NaN and which that body stores with
    // 100 T + 200: a non-target-0 load reads c's global interval, [200, 300] and NaN
    let host = q
        .targets
        .iter()
        .position(|t| t.host.is_some())
        .expect("host");
    let mut a = q.clone();
    let c = CellId::new(a.cells.len() as u32);
    a.cells.push(f32::NAN);
    // the host target as its 1-float message's arm alone, so the statements below run in that arm
    a.targets[host].body = q.targets[host].host_arm(1).expect("a 1-float arm").to_vec();
    let base = a.targets[host]
        .body
        .iter()
        .find_map(|s| match s {
            QStmt::Store(c, v) if *c == CellId::new(1) => Some(v.clone()),
            _ => None,
        })
        .expect("the host body stores P's period cell");
    let l = QV::L;
    a.targets[host].body.extend([
        QStmt::Store(c, base),
        QStmt::Let(50, QE::Load(c)),
        QStmt::Let(51, QE::Load(CellId::new(0))),
        QStmt::Let(52, bin(BinOp::Mul, l(50), l(51))),
        QStmt::Let(53, bin(BinOp::Max, l(52), QV::K(1.0))),
        QStmt::SetSamples { delay: p, v: l(53) },
    ]);
    assert_eq!(
        t4(&a, &r, None).map_err(Diag::into_text),
        Err(format!(
            "T4: d{}'s period Iv {{ lo: 200.0, hi: 300.0, nan: true }} ms",
            p
        ))
    );
    // T in [0, +inf]: the first host body's B in [200, +inf], lo finite and positive, hi not finite
    let rr: HashMap<u32, (f32, f32)> = r.keys().map(|h| (*h, (0.0, f32::INFINITY))).collect();
    assert_eq!(
        t4(&q, &rr, None).map_err(Diag::into_text),
        Err(format!(
            "T4: d{}'s period Iv {{ lo: 200.0, hi: inf, nan: false }} ms",
            p
        ))
    );
}

/// T4.4: target 0 must write P's period at TOP level (not inside an If), and the write that counts is P's own (a
/// SetSamples of another delay with the same value is not).
#[test]
fn t4_p78a_target0_period_write() {
    let (q, r) = p78a(CompatMode::Hvcc);
    let id = p78_ids(&q);
    let (p, m) = (id.p, id.m);
    let want = format!("T4: target 0 schedules d{} before writing its period", p);
    // inside an If
    let mut a = q.clone();
    a.targets[0].body = rewrite(&q.targets[0].body, &|s| match s {
        QStmt::SetSamples { delay, v } if *delay == p => Some(vec![QStmt::If(
            QCond::NonZero(v.clone()),
            vec![s.clone()],
            vec![],
        )]),
        _ => None,
    });
    assert_eq!(err_of(&a, &r), want);
    // P's write moved after its Sched, an M write with the same value in its place
    let mut b = q.clone();
    let mut body = Vec::new();
    let mut moved = None;
    for s in &q.targets[0].body {
        match s {
            QStmt::SetSamples { delay, v } if *delay == p => {
                body.push(QStmt::SetSamples {
                    delay: m,
                    v: v.clone(),
                });
                moved = Some(s.clone());
            }
            QStmt::Sched { delay, .. } if *delay == p => {
                body.push(s.clone());
                body.push(moved.take().expect("P written before its Sched"));
            }
            _ => body.push(s.clone()),
        }
    }
    b.targets[0].body = body;
    assert_eq!(err_of(&b, &r), want);
}

/// T4.4's margins: P's period 0.25 ms gives den = 2 (1 - 1e-5) - 1
/// < 1 (refused); lo_b = f32(0.3), hi_x = f32 0.5249910354614258: rho = hi_x 8 (1 + 1e-9) / (lo_b 8 (1 - 1e-5) - 1)
/// is just above 3 (n_e = 4 -> N = 25 -> ceil(25 / 4) = 7), the numerator's margin decides it.
#[test]
fn t4_p78a_window_margins() {
    let (q, r) = p78a(CompatMode::Hvcc);
    let id = p78_ids(&q);
    let pcell = q
        .cells
        .iter()
        .position(|v| *v == 200.0)
        .expect("P's period cell");
    let mut a = q.clone();
    a.cells[pcell] = 0.25;
    let e = t4(&a, &r, None).unwrap_err();
    assert_eq!(
        e.text(),
        format!(
            "T4: d{}'s period 0.25 ms gives no spacing at the floor",
            id.p
        )
    );
    let hi = 0.5249910354614258f64 as f32;
    assert_eq!(hi as f64, 0.5249910354614258);
    let mut b = q.clone();
    b.cells[pcell] = 0.3;
    b.delays[id.x as usize].init_ms = hi;
    assert_eq!(t4(&b, &r, None), Ok((7, true)));
}
