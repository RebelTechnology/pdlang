//! Cycle 133 (w1-pdbinop, G6): under libpd / pdlang the control binops / unops follow Pd 0.56-5's x_arithmetic.c
//! (libpd.a's `-ffast-math` x_arithmetic.o, `35ea9b65:harness/evidence/pdbinop-cycle133/ref/`): `pow`, a bare `atan2`'s f2 =
//! 0, `div` / `mod` on `|n2|` with the floor, `max` / `min` as `maxss` / `minss`, `&&` / `||` on `(int)`, `log`'s
//! -1000, `exp`'s constant above 87.3365, and a list into any binop sets f2. Static and run-time-queue paths;
//! hvcc mode unchanged (C3). The probes vs libpd are `35ea9b65:harness/evidence/pdbinop-cycle133/probes/`.
use super::*;
use crate::pdparse::{parse_patch, CompatMode};

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pp(body: &str, mode: CompatMode) -> Patch {
    let mut p = parse_patch(&format!("{}{}", H, body)).unwrap();
    p.compat = mode;
    p
}

fn same(a: f32, b: f32) -> bool {
    a.to_bits() == b.to_bits()
}

/// The static plan's float prints, in order.
fn static_prints(p: &Patch) -> Vec<f32> {
    ControlPlan::build(p)
        .unwrap()
        .expect("a control plan")
        .all_ops()
        .filter_map(|o| match o {
            CtlOp::Print { atoms, .. } => match atoms.first() {
                Some(MAtom::F(v)) => Some(*v),
                _ => Some(f32::NAN),
            },
            _ => None,
        })
        .collect()
}

/// The queue's reference-machine float prints over `ms` milliseconds at 48 kHz.
fn queue_prints(p: &Patch, ms: u64) -> Vec<f32> {
    build_queue(p)
        .unwrap()
        .run(48000.0, 48 * ms)
        .into_iter()
        .map(|(_, _, v)| match v.first() {
            Some(TVal::F(x)) => *x,
            _ => f32::NAN,
        })
        .collect()
}

/// Pd's values (probe q1 / p2 lines, libpd 0.56-5) for each pd op, `(op, f1, f2, Pd)`.
fn pd_table() -> Vec<(BinOp, f32, f32, f32)> {
    use BinOp::*;
    vec![
        (PdPow, -5.5, 3.0, -166.375),
        (PdPow, 0.0, 0.0, 1.0),
        (PdPow, 1.0, 0.0, 1.0),
        (PdPow, 0.0, -2.0, 0.0),
        (PdPow, -7.0, 0.5, 0.0),
        (PdPow, -7.0, -2.0, (-7.0f32).powf(-2.0)),
        (PdPow, 0.5, 2.5, 0.5f32.powf(2.5)),
        (PdIntDiv, -5.5, 3.0, -2.0),
        (PdIntDiv, -5.5, 0.5, -5.0),
        (PdIntDiv, -7.0, -2.0, -4.0),
        (PdIntDiv, 7.0, -2.0, 3.0),
        (PdIntDiv, 7.0, 0.0, 7.0),
        (PdModUni, -7.0, 3.0, 2.0),
        (PdModUni, -5.5, 0.5, 0.0),
        (PdModUni, 7.0, -2.0, 1.0),
        (PdModUni, -5.0, 2.5, 1.0),
        (PdAtan2, 7.0, 0.0, std::f32::consts::FRAC_PI_2),
        (PdAtan2, 0.0, 0.0, 0.0),
        (PdAtan2, 0.0, -0.0, -0.0),
        // `max` / `min`, the float entry (`binop1_max_float`: `maxss f2` on the incoming f1), measured against libpd
        // 0.56-5 with `[max r]` / `[min r]` and a float into the left inlet: a NaN on either side and equal zeros of
        // either sign give the RIGHT operand (f2).
        (PdMax, -0.0, 0.0, 0.0),
        (PdMax, 0.0, -0.0, -0.0),
        (PdMax, 1.0, f32::NAN, f32::NAN),
        (PdMax, f32::NAN, 1.0, 1.0),
        (PdMax, 2.0, 5.0, 5.0),
        (PdMin, 0.0, -0.0, -0.0),
        (PdMin, -0.0, 0.0, 0.0),
        (PdMin, 1.0, f32::NAN, f32::NAN),
        (PdMin, f32::NAN, 1.0, 1.0),
        (PdMin, 3.0, 2.0, 2.0),
        (PdMin, 2.0, 5.0, 2.0),
        (PdLogAnd, 0.5, 1.0, 0.0),
        (PdLogAnd, -1.5, 2.0, 1.0),
        (PdLogOr, 0.5, -0.5, 0.0),
        (PdLogOr, 0.0, 1.0, 1.0),
    ]
}

/// Each pd op on the compile-time evaluator and the run-time model gives Pd's value.
#[test]
fn pd_ops_match_x_arithmetic() {
    for (op, f, k, want) in pd_table() {
        assert!(
            same(binop_eval_raw(op, f, k).unwrap(), want),
            "static {:?}({}, {}) = {:?}, Pd {}",
            op,
            f,
            k,
            binop_eval_raw(op, f, k),
            want
        );
        assert!(
            same(rt_binop(op, f, k), want),
            "rt {:?}({}, {}) = {}, Pd {}",
            op,
            f,
            k,
            rt_binop(op, f, k),
            want
        );
    }
    // Pd's NaN corners (`comiss`: `je` is true for unordered): pow(NaN, 0) takes powf (= 1).
    assert_eq!(rt_binop(BinOp::PdPow, f32::NAN, 0.0), 1.0);
    assert_eq!(rt_binop(BinOp::PdPow, f32::NAN, -1.0), 0.0);
    // `maxss` / `minss` return their memory operand (f2 on the float entry) for a NaN: max(NaN, 1) = 1 in libpd's
    // `[max 1]` (measured `mx: -1` for a NaN into `[max -1]`), and a NaN right operand comes out.
    assert_eq!(rt_binop(BinOp::PdMax, f32::NAN, 1.0), 1.0);
    assert!(rt_binop(BinOp::PdMax, 1.0, f32::NAN).is_nan());
    assert_eq!(rt_binop(BinOp::PdMin, f32::NAN, 1.0), 1.0);
    assert!(rt_binop(BinOp::PdMin, 1.0, f32::NAN).is_nan());
    assert!(rt_binop(BinOp::PdMax, f32::NAN, f32::NAN).is_nan());
    assert_eq!(rt_binop(BinOp::PdAtan2, f32::NAN, 0.0), 0.0);
    // x86 `cvttss2si`: (int) NaN = INT_MIN is non-zero, so `&&` is true.
    assert_eq!(rt_binop(BinOp::PdLogAnd, f32::NAN, 1.0), 1.0);
    assert_eq!(x86_cvtt(3e9), i32::MIN);
    assert_eq!(x86_cvtt(-2147483648.0), i32::MIN);
    assert_eq!(x86_cvtt(-2.9), -2);
}

/// The compile-time evaluator and the run-time model agree on every pd op over a grid of operands (where C is
/// defined: the static path refuses an undefined `(int)`).
#[test]
fn pd_static_and_runtime_agree() {
    use BinOp::*;
    let vals = [
        -100.0f32, -7.0, -5.5, -3.0, -2.5, -1.0, -0.5, -0.0, 0.0, 0.5, 1.0, 2.0, 2.5, 3.0, 7.0,
        100.0,
    ];
    for op in [
        PdIntDiv, PdModUni, PdPow, PdAtan2, PdMax, PdMin, PdLogAnd, PdLogOr,
    ] {
        for f in vals {
            for k in vals {
                let s = binop_eval_raw(op, f, k).unwrap();
                assert!(
                    same(s, rt_binop(op, f, k)),
                    "{:?}({}, {}): {} vs {}",
                    op,
                    f,
                    k,
                    s,
                    rt_binop(op, f, k)
                );
            }
        }
    }
    // `max` / `min` on NaN and signed zeros: both evaluators pick an operand the way `maxss` / `minss` do (the
    // measured table in `MAXMIN_MEASURED`), so they agree bit for bit. A NaN result is reachable here only: the static
    // schedule refuses it.
    let odd = [f32::NAN, -0.0, 0.0, 1.0, f32::INFINITY, f32::NEG_INFINITY];
    for op in [PdMax, PdMin] {
        for f in odd {
            for k in odd {
                let s = binop_eval_raw(op, f, k).unwrap();
                assert!(
                    same(s, rt_binop(op, f, k)),
                    "{:?}({}, {}): {} vs {}",
                    op,
                    f,
                    k,
                    s,
                    rt_binop(op, f, k)
                );
            }
        }
    }
    // An undefined C conversion is refused at compile time.
    assert!(binop_eval_raw(PdIntDiv, 3e9, 2.0).is_err());
    assert!(binop_eval_raw(PdModUni, 1.0, -3e9).is_err());
    assert!(binop_eval_raw(PdPow, -2.0, 1e10).is_err());
}

/// hvcc mode keeps hvcc's ops and values (C3).
#[test]
fn hvcc_ops_unchanged() {
    use BinOp::*;
    for op in [
        Add, Sub, Mul, Div, IntDiv, ModUni, ModBi, Shl, Shr, BitAnd, BitOr, Eq, Neq, LogAnd, LogOr,
        Lt, Lte, Gt, Gte, Max, Min, Pow, Atan2,
    ] {
        assert_eq!(pd_binop(op, false), op);
    }
    assert_eq!(pd_unop(UnOp::Log, false), UnOp::Log);
    assert_eq!(pd_unop(UnOp::Exp, false), UnOp::Exp);
    assert_eq!(rt_binop(Pow, -5.5, 3.0), 0.0);
    assert_eq!(rt_binop(IntDiv, -5.5, 3.0), -1.0);
    assert_eq!(rt_binop(LogAnd, 0.5, 1.0), 1.0);
    assert_eq!(unop_eval(UnOp::Log, 0.0).unwrap(), 0.0);
    // `%`, `/` and the comparisons are shared: pd mode maps them to themselves.
    for op in [ModBi, Div, Add, Lt, Shl, BitAnd] {
        assert_eq!(pd_binop(op, true), op);
    }
}

/// Pd's `[log]` (-1000 at or below 0) and `[exp]` (the constant above 87.3365 in double).
#[test]
fn pd_log_exp() {
    let ev = |op, f| unop_eval(op, f).unwrap();
    // `log` is a binop in the pd modes (no base: f2 = 0).
    let lg = |f| binop_eval(BinOp::PdLog, f, 0.0).unwrap();
    assert_eq!(lg(0.0), -1000.0);
    assert_eq!(lg(-5.5), -1000.0);
    assert_eq!(lg(7.0), 7.0f32.ln());
    let big = f32::from_bits(PD_EXP_MAX_BITS);
    assert_eq!(ev(UnOp::PdExp, 88.7), big);
    // 87.3365f = 87.33650207.. > 87.3365 (double): the constant, as Pd.
    assert_eq!(ev(UnOp::PdExp, 87.3365), big);
    assert_eq!(ev(UnOp::PdExp, -100.0), (-100.0f32).exp());
    assert_eq!(rt_binop(BinOp::PdLog, 0.0, 0.0), -1000.0);
    assert_eq!(rt_unop(UnOp::PdExp, 100.0), big);
    assert_eq!(binop_of_mode("log", true), Some(BinOp::PdLog));
    assert_eq!(pd_unop(UnOp::Sqrt, true), UnOp::Sqrt);
}

/// The message normalisation of a pd-mode binop (`list` / `float` / `bang` selectors).
#[test]
fn pd_binop_messages() {
    use MAtom as M;
    let s = |x: &str| M::Sym(x.into());
    assert_eq!(
        sim::pd_binop_msg(&[s("list"), M::F(-7.0), M::F(2.0)]),
        Some(vec![M::F(-7.0), M::F(2.0)])
    );
    assert_eq!(sim::pd_binop_msg(&[s("list")]), Some(vec![M::Bang]));
    assert_eq!(sim::pd_binop_msg(&[s("list"), s("foo"), M::F(3.0)]), None);
    assert_eq!(
        sim::pd_binop_msg(&[s("float"), M::F(6.0), M::F(7.0)]),
        Some(vec![M::F(6.0)])
    );
    assert_eq!(sim::pd_binop_msg(&[s("bang")]), Some(vec![M::Bang]));
    let q = |v: f32| QAtom::F(QV::K(v));
    assert_eq!(
        qsim::pd_binop_qmsg(&[QAtom::Sym("list".into()), q(-7.0), q(2.0)]),
        Some(vec![q(-7.0), q(2.0)])
    );
    assert_eq!(
        qsim::pd_binop_qmsg(&[QAtom::Sym("list".into())]),
        Some(vec![QAtom::Bang])
    );
}

/// `loadbang -> [t b b b]`: `3` into the right inlets, `-5.5` into the left ones, then `list -7 2` (probe q3).
const STATIC_BODY: &str = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b b;\n#X msg 0 0 3;\n#X msg 0 0 -5.5;\n\
    #X msg 0 0 list -7 2;\n#X obj 0 0 pow;\n#X obj 0 0 div;\n#X obj 0 0 mod;\n#X obj 0 0 atan2;\n\
    #X obj 0 0 log;\n#X obj 0 0 div 2;\n#X obj 0 0 print P;\n\
    #X connect 0 0 1 0;\n#X connect 1 2 2 0;\n#X connect 1 1 3 0;\n#X connect 1 0 4 0;\n\
    #X connect 2 0 5 1;\n#X connect 2 0 6 1;\n#X connect 2 0 7 1;\n\
    #X connect 3 0 5 0;\n#X connect 3 0 6 0;\n#X connect 3 0 7 0;\n#X connect 3 0 8 0;\n#X connect 3 0 9 0;\n\
    #X connect 4 0 10 0;\n#X connect 5 0 11 0;\n#X connect 6 0 11 0;\n#X connect 7 0 11 0;\n\
    #X connect 8 0 11 0;\n#X connect 9 0 11 0;\n#X connect 10 0 11 0;\n";

/// Static path: Pd's values (q3's lines), both pd modes; hvcc's in hvcc mode.
#[test]
fn static_path_pd_rules() {
    // `[atan2]` has no right connection here: Pd's f2 is 0, so atan2(-5.5, 0) = -pi/2.
    let pd = vec![
        -166.375,
        -2.0,
        1.0,
        -std::f32::consts::FRAC_PI_2,
        -1000.0,
        -4.0,
    ];
    for m in PD_MODES {
        let got = static_prints(&pp(STATIC_BODY, m));
        assert_eq!(got.len(), pd.len(), "{:?} {:?}", m, got);
        for (g, w) in got.iter().zip(&pd) {
            assert!(same(*g, *w), "{:?}: {:?} vs {:?}", m, got, pd);
        }
    }
    // hvcc: pow 0, div -1 (truncation), mod (-5 % 3 = -2) + |3| = 1, atan2(-5.5, 1), log 0, `list -7 2`
    // is a symbol-first message (ignored).
    let got = static_prints(&pp(STATIC_BODY, CompatMode::Hvcc));
    let hv = [0.0, -1.0, 1.0, (-5.5f32).atan2(1.0), 0.0];
    assert_eq!(got.len(), hv.len(), "{:?}", got);
    for (g, w) in got.iter().zip(&hv) {
        assert!(same(*g, *w), "hvcc: {:?} vs {:?}", got, hv);
    }
}

/// A list into a constant-k binop (no right connection) sets f2 for later floats and bangs, on the static path.
#[test]
fn static_list_sets_f2() {
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b b;\n#X msg 0 0 3;\n#X msg 0 0 6 -4;\n#X obj 0 0 - 1;\n\
                #X obj 0 0 print P;\n\
                #X connect 0 0 1 0;\n#X connect 1 2 3 0;\n#X connect 1 1 4 0;\n#X connect 1 0 2 0;\n\
                #X connect 3 0 4 0;\n#X connect 2 0 4 0;\n#X connect 4 0 5 0;\n";
    for m in PD_MODES {
        // `6 -4` -> 10; the bang -> f1 6 - f2 -4 = 10; `3` -> 3 - -4 = 7.
        assert_eq!(
            static_prints(&pp(body, m)),
            vec![10.0, 10.0, 7.0],
            "{:?}",
            m
        );
    }
    // hvcc: the list's element 1 is used once (10), the bang is ignored, `3` uses k = 1 again.
    assert_eq!(static_prints(&pp(body, CompatMode::Hvcc)), vec![10.0, 2.0]);
}

/// Run-time queue: per metro tick, `list -7 2` into `[pow 3]` / `[div 3]` / `[atan2]`, then `5` (f2 kept at 2).
#[test]
fn queue_path_pd_rules_and_list() {
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X obj 0 0 t b b;\n#X msg 0 0 list -7 2;\n\
                #X msg 0 0 5;\n#X obj 0 0 pow 3;\n#X obj 0 0 div 3;\n#X obj 0 0 atan2;\n#X obj 0 0 print P;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 1 3 0;\n#X connect 2 0 4 0;\n\
                #X connect 3 0 5 0;\n#X connect 3 0 6 0;\n#X connect 3 0 7 0;\n\
                #X connect 4 0 5 0;\n#X connect 4 0 6 0;\n#X connect 4 0 7 0;\n\
                #X connect 5 0 8 0;\n#X connect 6 0 8 0;\n#X connect 7 0 8 0;\n";
    let want = [
        49.0,
        -4.0,
        (-7.0f32).atan2(2.0),
        25.0,
        2.0,
        5.0f32.atan2(2.0),
    ];
    for m in PD_MODES {
        let got = queue_prints(&pp(body, m), 10);
        assert!(got.len() >= 30, "{:?} {}", m, got.len());
        for (i, chunk) in got.chunks(6).enumerate() {
            if chunk.len() < 6 {
                break;
            }
            for (g, w) in chunk.iter().zip(&want) {
                assert!(
                    same(*g, *w),
                    "{:?} tick {}: {:?} vs {:?}",
                    m,
                    i,
                    chunk,
                    want
                );
            }
        }
    }
}

/// Run-time queue, host-style floats into pd ops through a `[t f f]` from a counter: the IR model (rt_binop) of
/// each pd op, f2 from the right inlet (a stateful binop).
#[test]
fn queue_runtime_values() {
    for (obj, op) in [
        ("pow", BinOp::PdPow),
        ("div", BinOp::PdIntDiv),
        ("mod", BinOp::PdModUni),
        ("atan2", BinOp::PdAtan2),
        ("max", BinOp::PdMax),
        ("min", BinOp::PdMin),
        ("&&", BinOp::PdLogAnd),
    ] {
        // c = 0, 1, 2 ..: left = c * -0.75 (negative, fractional), right = c - 3.
        let body = format!(
            "#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 t f f;\n\
             #X obj 0 0 * -0.75;\n#X obj 0 0 - 3;\n#X obj 0 0 {};\n#X obj 0 0 print P;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n\
             #X connect 2 0 4 0;\n#X connect 4 1 6 0;\n#X connect 6 0 7 1;\n#X connect 4 0 5 0;\n\
             #X connect 5 0 7 0;\n#X connect 7 0 8 0;\n",
            obj
        );
        for m in PD_MODES {
            let got = queue_prints(&pp(&body, m), 20);
            assert!(got.len() >= 15, "{} {:?}: {}", obj, m, got.len());
            for (i, v) in got.iter().enumerate() {
                let c = i as f32;
                let w = rt_binop(op, c * -0.75, c - 3.0);
                assert!(same(*v, w), "{} {:?} tick {}: {} vs {}", obj, m, i, v, w);
            }
        }
    }
}

/// FascinationMachineII's `swinger4` (a `[f] x [+ 1] -> [% 4] -> [sel 3]` counter opening a spigot into `[pipe 100]`
/// one float in four), fed 1 float / ms: a binop fed by `[f]` (`__var`, one float in Pd) keeps its constant k in pd
/// mode, so Rule T4 still sees the `+ 1` counter and proves 26 pending (naively 101 > 64). An f2 cell on `[+ 1]`
/// hid the counter and the pipe was refused (FascinationMachineII errored, fmpd-gate).
///
/// Checked on the queue's cells: `[f] x [+ 7]` has no f2 cell (none holds 7); with a `[t a]` (which passes a list)
/// between `[f]` and `[+ 7]` it has one.
#[test]
fn var_fed_binop_keeps_constant_k() {
    let body = |mid: &str| {
        format!(
            "#X obj 0 0 loadbang;\n#X obj 0 0 metro 3;\n#X obj 0 0 f;\n#X obj 0 0 {};\n#X obj 0 0 + 7;\n\
             #X obj 0 0 print OUT;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
             #X connect 4 0 2 1;\n#X connect 4 0 5 0;\n",
            mid
        )
    };
    let sevens = |mid: &str, m| {
        build_queue(&pp(&body(mid), m))
            .unwrap()
            .cells
            .iter()
            .filter(|c| **c == 7.0)
            .count()
    };
    for m in PD_MODES {
        assert_eq!(sevens("t f", m), 0, "{:?}", m);
        assert_eq!(sevens("t a", m), 1, "{:?}", m);
    }
    // Directly fed by `[f]` (`__var`): no cell either.
    let direct = "#X obj 0 0 loadbang;\n#X obj 0 0 metro 3;\n#X obj 0 0 f;\n#X obj 0 0 + 7;\n#X obj 0 0 print OUT;\n\
                  #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n\
                  #X connect 3 0 4 0;\n";
    for m in PD_MODES {
        let q = build_queue(&pp(direct, m)).unwrap();
        assert_eq!(q.cells.iter().filter(|c| **c == 7.0).count(), 0, "{:?}", m);
    }
}

/// The libm pd ops are never folded by Rule T / T4's exact point folds (their value is the target libm's).
#[test]
fn libm_pd_ops_not_folded() {
    let loc = HashMap::new();
    for op in [BinOp::PdPow, BinOp::PdAtan2] {
        assert!(rule_t::fold_points(op, &QV::K(2.0), &QV::K(3.0), &loc).is_none());
    }
    assert!(rule_t::fold_points(BinOp::PdIntDiv, &QV::K(-7.0), &QV::K(2.0), &loc).is_some());
}

/// One operand generator of [`maxmin_body`] from a float x = 1 (Pd has no NaN literal): `N` a NaN (x * 1e30 * 1e30 is
/// inf in f32, then inf - inf), `z` -0 (x * 0 * -1), `0` +0 (x * 0), `1` 1. Returns the (first, last) object.
fn maxmin_operand(
    objs: &mut Vec<String>,
    conns: &mut Vec<(usize, usize, usize, usize)>,
    k: char,
) -> (usize, usize) {
    let mut push = |t: &str| {
        objs.push(format!("#X obj 0 0 {};", t));
        objs.len() - 1
    };
    match k {
        'N' => {
            let (a, b, t, s) = (push("* 1e30"), push("* 1e30"), push("t f f"), push("-"));
            conns.extend([(a, 0, b, 0), (b, 0, t, 0), (t, 1, s, 1), (t, 0, s, 0)]);
            (a, s)
        }
        'z' => {
            let (a, b) = (push("* 0"), push("* -1"));
            conns.push((a, 0, b, 0));
            (a, b)
        }
        '0' => {
            let a = push("* 0");
            (a, a)
        }
        _ => {
            let (a, b) = (push("* 0"), push("+ 1"));
            conns.push((a, 0, b, 0));
            (a, b)
        }
    }
}

/// `[op]` with the right operand `r` set first, then the left operand `l` as a float (the float entry's print), then
/// a bang into the left inlet (the bang entry's print), the operands from [`maxmin_operand`]: `queue` drives it from
/// a counter x = 1, 2, ... (run time), else from a constant 1 (the static plan).
fn maxmin_body(op: &str, l: char, r: char, queue: bool) -> String {
    let mut objs: Vec<String> = Vec::new();
    let mut conns: Vec<(usize, usize, usize, usize)> = Vec::new();
    let push = |objs: &mut Vec<String>, kind: &str, t: &str| {
        objs.push(format!("#X {} 0 0 {};", kind, t));
        objs.len() - 1
    };
    let lb = push(&mut objs, "obj", "loadbang");
    let x = if queue {
        let (mt, f, p1) = (
            push(&mut objs, "obj", "metro 1"),
            push(&mut objs, "obj", "f"),
            push(&mut objs, "obj", "+ 1"),
        );
        conns.extend([(lb, 0, mt, 0), (mt, 0, f, 0), (f, 0, p1, 0), (p1, 0, f, 1)]);
        p1
    } else {
        let m = push(&mut objs, "msg", "1");
        conns.push((lb, 0, m, 0));
        m
    };
    let (t, o, pr) = (
        push(&mut objs, "obj", "t f f f"),
        push(&mut objs, "obj", op),
        push(&mut objs, "obj", "print P"),
    );
    conns.extend([(x, 0, t, 0), (o, 0, pr, 0)]);
    let (ri, ro) = maxmin_operand(&mut objs, &mut conns, r);
    conns.extend([(t, 2, ri, 0), (ro, 0, o, 1)]);
    let (li, lo) = maxmin_operand(&mut objs, &mut conns, l);
    conns.extend([(t, 1, li, 0), (lo, 0, o, 0)]);
    let bg = push(&mut objs, "msg", "bang");
    conns.extend([(t, 0, bg, 0), (bg, 0, o, 0)]);
    let mut s = objs.join("\n");
    s.push('\n');
    for (a, ao, b, bi) in conns {
        s.push_str(&format!("#X connect {} {} {} {};\n", a, ao, b, bi));
    }
    s
}

/// Is `v` the value a measured code names: `N` any NaN, `z` -0, `0` +0, `1` 1.
fn is_code(v: f32, c: char) -> bool {
    match c {
        'N' => v.is_nan(),
        'z' => same(v, -0.0),
        '0' => same(v, 0.0),
        _ => same(v, 1.0),
    }
}

/// Vanilla Pd 0.56-5 (libpd) `[max]` and `[min]`, measured with the probe of this test (`maxmin_body`; the two ops
/// print the same on every row here): `(left, right, float entry's result, bang entry's result)`. The float entry
/// (`binop1_max_float`: `maxss` with f2 as the memory operand) gives the RIGHT operand for a NaN on either side and for
/// equal zeros; the bang entry (`binop1_max_bang` loads f2, `maxss` takes f1) gives the LEFT one.
const MAXMIN_MEASURED: [(char, char, char, char); 9] = [
    ('N', '1', '1', 'N'),
    ('1', 'N', 'N', '1'),
    ('N', 'N', 'N', 'N'),
    ('z', '0', '0', 'z'),
    ('0', 'z', 'z', '0'),
    ('N', 'z', 'z', 'N'),
    ('z', 'N', 'N', 'z'),
    ('N', '0', '0', 'N'),
    ('0', 'N', 'N', '0'),
];

/// Run-time queue: `[max]` / `[min]` on NaN and signed-zero operands, float and bang entry, equal to libpd's measured
/// results ([`MAXMIN_MEASURED`]) in both pd modes.
#[test]
fn queue_maxmin_nan_and_signed_zero_entries() {
    for op in ["max", "min"] {
        for (l, r, wf, wb) in MAXMIN_MEASURED {
            for m in PD_MODES {
                let got = queue_prints(&pp(&maxmin_body(op, l, r, true), m), 10);
                assert!(got.len() >= 8, "{} {} {} {:?}: {:?}", op, l, r, m, got);
                for (i, c) in got.chunks(2).enumerate().filter(|(_, c)| c.len() == 2) {
                    assert!(
                        is_code(c[0], wf) && is_code(c[1], wb),
                        "{}({}, {}) {:?} tick {}: float {} bang {}, libpd {} {}",
                        op,
                        l,
                        r,
                        m,
                        i,
                        c[0],
                        c[1],
                        wf,
                        wb
                    );
                }
            }
        }
    }
}

/// Static plan (a constant chain folded at compile time, which refuses a NaN result): signed zeros through both
/// entries equal libpd's measured results.
#[test]
fn static_maxmin_signed_zero_entries() {
    for op in ["max", "min"] {
        for (l, r, wf, wb) in MAXMIN_MEASURED.iter().filter(|r| r.0 != 'N' && r.1 != 'N') {
            for m in PD_MODES {
                let got = static_prints(&pp(&maxmin_body(op, *l, *r, false), m));
                assert_eq!(got.len(), 2, "{} {} {} {:?}: {:?}", op, l, r, m, got);
                assert!(
                    is_code(got[0], *wf) && is_code(got[1], *wb),
                    "{}({}, {}) {:?}: float {} bang {}, libpd {} {}",
                    op,
                    l,
                    r,
                    m,
                    got[0],
                    got[1],
                    wf,
                    wb
                );
            }
        }
    }
}

/// hvcc mode keeps `fmaxf` / `fminf` semantics: a NaN operand loses (the bang is ignored there, so one print).
#[test]
fn hvcc_maxmin_nan_unchanged() {
    for op in ["max", "min"] {
        let got = queue_prints(&pp(&maxmin_body(op, 'N', '1', true), CompatMode::Hvcc), 10);
        assert!(
            got.len() >= 4 && got.iter().all(|v| same(*v, 1.0)),
            "{} {:?}",
            op,
            got
        );
    }
}

/// A bang into pd's `[max]` / `[min]` swaps the operands of the float entry's form; no other pd op does.
#[test]
fn bang_entry_swaps_only_max_and_min() {
    use super::ops::pd_bang_swaps;
    use BinOp::*;
    for op in [PdMax, PdMin] {
        assert!(pd_bang_swaps(op), "{:?}", op);
    }
    for op in [
        PdIntDiv, PdModUni, PdPow, PdAtan2, PdLogAnd, PdLogOr, Add, Max, Min,
    ] {
        assert!(!pd_bang_swaps(op), "{:?}", op);
    }
    // the bang entry of `[max]` on (f1, f2) = (-0, 0) is `rt_binop(PdMax, f2, f1)` = -0 (measured: `max_m0_0: ... -0`).
    assert!(same(rt_binop(PdMax, 0.0, -0.0), -0.0));
    assert!(rt_binop(PdMax, 1.0, f32::NAN).is_nan());
}

/// `line`'s grain / ms clamp (`x_grain < ms ? x_grain : ms`, [`BinOp::PdMin`] with the grain on the left): a ms
/// smaller than, larger than and equal to the grain, and a NaN ms (the ms is the result).
#[test]
fn pd_min_grain_ms_clamp() {
    let grain = |g: f32, ms: f32| rt_binop(BinOp::PdMin, g, ms);
    assert_eq!(grain(20.0, 5.0), 5.0);
    assert_eq!(grain(20.0, 500.0), 20.0);
    assert_eq!(grain(20.0, 20.0), 20.0);
    assert!(grain(20.0, f32::NAN).is_nan());
}
