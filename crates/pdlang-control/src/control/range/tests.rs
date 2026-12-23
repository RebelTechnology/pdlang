//! Unit tests of `Iv` and the Rule I walk (`range_wild_cells`, `range_walk`).
//!
//! Every expected value follows the rule written at the code: `Iv`'s doc (`nan` = the value may be NaN; lo > hi = no
//! non-NaN value), `Iv::corners` (the extremes over a box are the f32-rounded corners, exactly what `rt_binop`
//! computes; a NaN corner gives TOP), the comment of `Iv::bin`'s empty-operand case ("NaN (or nothing) for + - * /;
//! max / min return the other side"), and `range_walk`'s doc (a `Flush` in target 0 gives up; a `Sched` payload is
//! joined per target and position). Soundness (the result covers every `rt_binop` value) is checked as well where a
//! test reads a point value; `strict_tests.rs` checks it over a grid of non-empty intervals.

use super::*;
use crate::control::*;

const INF: f64 = f64::INFINITY;

fn iv(lo: f64, hi: f64) -> Iv {
    Iv::range(lo, hi)
}

/// `r` covers `rt_binop(op, x, y)`.
fn covers(op: BinOp, r: &Iv, x: f32, y: f32) -> bool {
    let z = rt_binop(op, x, y);
    if z.is_nan() {
        r.nan
    } else {
        r.lo <= z as f64 && z as f64 <= r.hi
    }
}

#[test]
fn k_of_nan_is_nan_only() {
    let n = Iv::k(f32::NAN);
    assert!(n.nan, "{:?}", n);
    assert!(n.empty(), "{:?}", n);
    assert_eq!(
        Iv::k(1.5),
        Iv {
            lo: 1.5,
            hi: 1.5,
            nan: false
        }
    );
}

#[test]
fn empty_is_lo_above_hi() {
    assert!(Iv::EMPTY.empty());
    assert!(iv(1.0, 0.0).empty());
    assert!(!iv(0.0, 0.0).empty());
    assert!(!Iv::TOP.empty());
}

#[test]
fn join_keeps_either_nan() {
    let a = Iv::k(1.0);
    let b = Iv::k(f32::NAN);
    assert!(a.join(&b).nan);
    assert!(b.join(&a).nan);
    assert!(!a.join(&Iv::k(2.0)).nan);
    assert_eq!(a.join(&Iv::k(-3.0)), iv(-3.0, 1.0));
}

#[test]
fn comparisons_are_zero_or_one() {
    for op in [
        BinOp::Lt,
        BinOp::Lte,
        BinOp::Gt,
        BinOp::Gte,
        BinOp::Eq,
        BinOp::Neq,
    ] {
        // even with unbounded, NaN-carrying operands the result is 0 or 1 (never NaN)
        assert_eq!(Iv::bin(op, &Iv::TOP, &Iv::TOP), iv(0.0, 1.0), "{:?}", op);
        assert_eq!(
            Iv::bin(op, &iv(1.0, 2.0), &iv(3.0, 4.0)),
            iv(0.0, 1.0),
            "{:?}",
            op
        );
    }
}

/// A NaN-only operand (no non-NaN value): `+ - * /` give NaN only (empty, nan), per the comment in `Iv::bin`.
#[test]
fn arith_with_a_nan_only_operand_is_nan_only() {
    let n = Iv::k(f32::NAN);
    let b = iv(1.0, 2.0);
    for op in [BinOp::Add, BinOp::Sub, BinOp::Mul, BinOp::Div] {
        for nan_left in [true, false] {
            let (x, y, p, q) = if nan_left {
                (&n, &b, f32::NAN, 1.5f32)
            } else {
                (&b, &n, 1.5f32, f32::NAN)
            };
            let r = Iv::bin(op, x, y);
            assert!(r.empty() && r.nan, "{:?} {:?} {:?} -> {:?}", op, x, y, r);
            assert!(covers(op, &r, p, q), "{:?} {} {} not in {:?}", op, p, q, r);
        }
    }
    // an operand with no value at all (EMPTY, not even NaN) gives nothing
    let r = Iv::bin(BinOp::Add, &Iv::EMPTY, &b);
    assert!(r.empty() && !r.nan, "{:?}", r);
}

/// max / min with an operand that has no non-NaN value return the other side (fmaxf / fminf of NaN and y is y).
#[test]
fn max_min_with_a_nan_only_operand_is_the_other_side() {
    let n = Iv::k(f32::NAN);
    let b = iv(1.0, 2.0);
    for op in [BinOp::Max, BinOp::Min] {
        for nan_left in [true, false] {
            let (x, y) = if nan_left { (&n, &b) } else { (&b, &n) };
            let r = Iv::bin(op, x, y);
            assert_eq!(
                (r.lo, r.hi),
                (1.0, 2.0),
                "{:?} {:?} {:?} -> {:?}",
                op,
                x,
                y,
                r
            );
            for v in [1.0f32, 1.5, 2.0] {
                let (p, q) = if nan_left {
                    (f32::NAN, v)
                } else {
                    (v, f32::NAN)
                };
                assert!(covers(op, &r, p, q), "{:?} {} {} not in {:?}", op, p, q, r);
            }
        }
        // both NaN-only: NaN only
        let r = Iv::bin(op, &n, &n);
        assert!(r.empty() && r.nan, "{:?} -> {:?}", op, r);
    }
}

/// The corner rule for + and -: no NaN unless an `inf - inf` pair is possible (then a corner is NaN: TOP).
#[test]
fn add_sub_corners_and_nan() {
    let cases: [(BinOp, Iv, Iv, Iv); 12] = [
        (BinOp::Add, iv(0.0, 1.0), iv(-INF, 0.0), iv(-INF, 1.0)),
        (BinOp::Add, iv(0.0, INF), iv(0.0, 1.0), iv(0.0, INF)),
        (BinOp::Add, iv(0.0, 1.0), iv(0.0, INF), iv(0.0, INF)),
        (BinOp::Add, iv(-INF, 0.0), iv(0.0, 1.0), iv(-INF, 1.0)),
        (BinOp::Add, iv(0.0, INF), iv(-INF, 0.0), Iv::TOP),
        (BinOp::Add, iv(1.0, 2.0), iv(10.0, 20.0), iv(11.0, 22.0)),
        (BinOp::Sub, iv(0.0, 1.0), iv(0.0, INF), iv(-INF, 1.0)),
        (BinOp::Sub, iv(0.0, INF), iv(0.0, 1.0), iv(-1.0, INF)),
        (BinOp::Sub, iv(0.0, 1.0), iv(-INF, 0.0), iv(0.0, INF)),
        (BinOp::Sub, iv(-INF, 0.0), iv(0.0, 1.0), iv(-INF, 0.0)),
        (BinOp::Sub, iv(0.0, INF), iv(0.0, INF), Iv::TOP),
        (BinOp::Sub, iv(1.0, 2.0), iv(0.0, 1.0), iv(0.0, 2.0)),
    ];
    for (op, a, b, want) in cases {
        assert_eq!(Iv::bin(op, &a, &b), want, "{:?} {:?} {:?}", op, a, b);
    }
}

#[test]
fn max_min_of_disjoint_ranges() {
    let (a, b) = (iv(0.0, 1.0), iv(2.0, 3.0));
    assert_eq!(Iv::bin(BinOp::Max, &a, &b), iv(2.0, 3.0));
    assert_eq!(Iv::bin(BinOp::Min, &a, &b), iv(0.0, 1.0));
    assert_eq!(Iv::bin(BinOp::Max, &iv(0.0, 5.0), &b), iv(2.0, 5.0));
    assert_eq!(Iv::bin(BinOp::Min, &iv(0.0, 5.0), &b), iv(0.0, 3.0));
}

#[test]
fn wild_cells_are_ext_plus_non_store_writes() {
    let t = QTarget {
        body: vec![
            QStmt::Store(CellId::new(5), QV::K(1.0)),
            QStmt::SetBits {
                cell: CellId::new(2),
                bits: 7,
            },
        ],
        ..Default::default()
    };
    let u = QTarget {
        body: vec![QStmt::Let(0, QE::Rand(CellId::new(9)))],
        ..Default::default()
    };
    let ext: HashSet<CellId> = [CellId::new(7)].into_iter().collect();
    let w = range_wild_cells(&[t, u], &ext);
    let want: HashSet<CellId> = [2, 7, 9].map(CellId::new).into_iter().collect();
    assert_eq!(w, want);
}

struct Walk {
    loc: HashMap<u32, Iv>,
    stores: HashMap<CellId, Iv>,
    pays: HashMap<u32, Vec<Iv>>,
}

fn walk(body: &[QStmt], t0: &mut Option<HashMap<CellId, Iv>>) -> (Result<(), ()>, Walk) {
    let mut w = Walk {
        loc: HashMap::new(),
        stores: HashMap::new(),
        pays: HashMap::new(),
    };
    let r = range_walk(
        body,
        &mut w.loc,
        t0,
        &HashMap::new(),
        &HashSet::new(),
        &[iv(1.0, 5.0)],
        &mut w.stores,
        &mut w.pays,
        &mut None,
    );
    (r, w)
}

/// A `Sched`'s payload intervals are joined per target and position.
#[test]
fn sched_payloads_are_joined_per_target() {
    let body = vec![
        QStmt::Let(0, QE::Pay(0)),
        QStmt::Sched {
            delay: 0,
            target: 3,
            pay: vec![QV::K(2.0), QV::L(0)],
        },
        QStmt::Sched {
            delay: 0,
            target: 3,
            pay: vec![QV::K(-1.0)],
        },
    ];
    let (r, w) = walk(&body, &mut None);
    assert_eq!(r, Ok(()));
    assert_eq!(w.pays.len(), 1);
    assert_eq!(w.pays[&3], vec![iv(-1.0, 2.0), iv(1.0, 5.0)]);
    assert_eq!(w.loc[&0], iv(1.0, 5.0));
}

/// A `Flush` in target 0 makes the rule give up; in any other body it is no fact.
#[test]
fn flush_gives_up_only_in_target_0() {
    let body = vec![QStmt::Store(CellId::new(4), QV::K(1.0)), QStmt::Flush(0)];
    let (r, _) = walk(&body, &mut Some(HashMap::new()));
    assert_eq!(r, Err(()));
    let (r, w) = walk(&body, &mut None);
    assert_eq!(r, Ok(()));
    assert_eq!(w.stores[&CellId::new(4)], Iv::k(1.0));
}

/// Target 0 walks only the arm of an `If` its exact cell state decides (a cell that is 0 at load: the else arm),
/// so the other arm's store and locals are no fact; an undecided `If` joins both arms; any other body, which reads
/// the joined `global`, still walks both.
#[test]
fn target_0_walks_only_the_decided_arm_of_an_if() {
    let body = |c: u32| {
        vec![
            QStmt::Let(0, QE::Load(CellId::new(c))),
            QStmt::If(
                QCond::NonZero(QV::L(0)),
                vec![
                    QStmt::Store(CellId::new(7), QV::K(5.0)),
                    QStmt::Let(1, QE::Bin(BinOp::Add, QV::K(1.0), QV::K(1.0))),
                ],
                vec![
                    QStmt::Store(CellId::new(7), QV::K(1.0)),
                    QStmt::Let(2, QE::Bin(BinOp::Add, QV::K(2.0), QV::K(2.0))),
                ],
            ),
        ]
    };
    let c7 = CellId::new(7);
    let st = |c3: Iv| -> HashMap<CellId, Iv> {
        [(CellId::new(3), c3), (c7, Iv::k(0.0))]
            .into_iter()
            .collect()
    };
    let mut t0 = Some(st(Iv::k(0.0)));
    let (r, w) = walk(&body(3), &mut t0);
    assert_eq!(r, Ok(()));
    assert_eq!(t0.as_ref().unwrap()[&c7], Iv::k(1.0));
    assert_eq!(w.loc.get(&1), None);
    assert_eq!(w.loc[&2], Iv::k(4.0));
    // an operand the load does not know (cell 3 in [0, 1]): both arms, their stores joined
    let mut t0 = Some(st(iv(0.0, 1.0)));
    let (r, w) = walk(&body(3), &mut t0);
    assert_eq!(r, Ok(()));
    assert_eq!(t0.as_ref().unwrap()[&c7], iv(1.0, 5.0));
    assert_eq!((w.loc[&1], w.loc[&2]), (Iv::k(2.0), Iv::k(4.0)));
    // not target 0: the load reads `global` (empty here: TOP), both arms are walked
    let (r, w) = walk(&body(3), &mut None);
    assert_eq!(r, Ok(()));
    assert_eq!(w.stores[&c7], iv(1.0, 5.0));
}

/// `%` (`ModBi`) and Pd's `mod` (`PdModUni`) over intervals: below the largest `|(int) k|` in magnitude, `%`
/// non-negative for a dividend in `[0, 2^31)`, Pd's `mod` always; never NaN; TOP for a divisor that may be NaN or
/// past the int range. Sound for `rt_binop` over a grid of points of each pair of intervals.
#[test]
fn int_mod_bounds_the_remainder_by_the_divisor() {
    assert_eq!(
        Iv::bin(BinOp::ModBi, &iv(0.0, 1e9), &Iv::k(60.0)),
        iv(0.0, 59.0)
    );
    // A dividend past the int range converts to INT_MIN (x86's cvttss2si): a negative remainder.
    assert_eq!(
        Iv::bin(BinOp::ModBi, &iv(0.0, INF), &Iv::k(60.0)),
        iv(-59.0, 59.0)
    );
    assert_eq!(
        Iv::bin(BinOp::ModBi, &Iv::TOP, &Iv::k(60.0)),
        iv(-59.0, 59.0)
    );
    assert_eq!(
        Iv::bin(BinOp::ModBi, &iv(-5.0, 5.0), &iv(-3.5, 2.0)),
        iv(-2.0, 2.0)
    );
    assert_eq!(
        Iv::bin(BinOp::ModBi, &iv(0.0, 9.0), &Iv::k(0.5)),
        iv(0.0, 0.0)
    );
    assert_eq!(
        Iv::bin(BinOp::PdModUni, &Iv::TOP, &Iv::k(-7.0)),
        iv(0.0, 6.0)
    );
    assert_eq!(
        Iv::bin(BinOp::PdModUni, &Iv::TOP, &Iv::k(0.0)),
        iv(0.0, 0.0)
    );
    for op in [BinOp::ModBi, BinOp::PdModUni] {
        assert_eq!(Iv::bin(op, &iv(0.0, 9.0), &iv(1.0, INF)), Iv::TOP);
        assert_eq!(Iv::bin(op, &iv(0.0, 9.0), &Iv::TOP), Iv::TOP);
    }
    let ivs = [
        (0.0, 1e9),
        (-1e10, 1e10),
        (-3.5, -0.25),
        (0.0, f32::INFINITY),
        (7.0, 7.0),
    ];
    let divs = [
        (60.0, 60.0),
        (-3.5, 2.0),
        (0.0, 0.5),
        (1.0, 1000.0),
        (-1e9, -2.0),
    ];
    for op in [BinOp::ModBi, BinOp::PdModUni] {
        for (alo, ahi) in ivs {
            for (blo, bhi) in divs {
                let r = Iv::bin(op, &iv(alo as f64, ahi as f64), &iv(blo as f64, bhi as f64));
                for i in 0..=8 {
                    for j in 0..=8 {
                        let x = if ahi.is_infinite() {
                            [alo, 1e20, ahi][i % 3]
                        } else {
                            alo + (ahi - alo) * i as f32 / 8.0
                        };
                        let y = blo + (bhi - blo) * j as f32 / 8.0;
                        let z = rt_binop(op, x, y) as f64;
                        assert!(
                            r.lo <= z && z <= r.hi,
                            "{:?} {} {} = {} not in {:?}",
                            op,
                            x,
                            y,
                            z,
                            r
                        );
                    }
                }
            }
        }
    }
}
