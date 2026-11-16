//! Cycle 131 (w1-pdbinoptrig, D2): under libpd / pdlang a bang into a control binop's left inlet sends `f1 op f2`
//! (Pd 0.56-5 x_arithmetic.c `binop1_bang`, f1 the last float the left inlet got, 0 at creation), and a
//! `[trigger]`'s `f` outlet sends Pd's float for a non-float message (x_connective.c `trigger_list`: `argc ?
//! atom_getfloat(argv) : 0`; `trigger_anything` sends nothing). Both on the static and run-time-queue paths; hvcc
//! mode unchanged (C3). The probes vs libpd are `35ea9b65:harness/evidence/pdbinop-cycle131/`.
use super::*;
use crate::pdparse::{parse_patch, CompatMode};

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
/// Every binop kind the change touches (all of them: the bang path is op-generic), as `(name, op)`.
const KINDS: [(&str, BinOp); 11] = [
    ("+", BinOp::Add),
    ("-", BinOp::Sub),
    ("*", BinOp::Mul),
    ("/", BinOp::Div),
    ("div", BinOp::IntDiv),
    ("mod", BinOp::ModUni),
    ("pow", BinOp::Pow),
    ("max", BinOp::Max),
    ("min", BinOp::Min),
    ("<", BinOp::Lt),
    ("atan2", BinOp::Atan2),
];

fn pp(body: &str, mode: CompatMode) -> Patch {
    let mut p = parse_patch(&format!("{}{}", H, body)).unwrap();
    p.compat = mode;
    p
}

/// The static plan's prints, in order (a float as `Some`, anything else `None`).
fn static_prints(p: &Patch) -> Vec<Option<f32>> {
    ControlPlan::build(p)
        .unwrap()
        .expect("a control plan")
        .all_ops()
        .filter_map(|o| match o {
            CtlOp::Print { atoms, .. } => Some(match atoms.first() {
                Some(MAtom::F(v)) => Some(*v),
                _ => None,
            }),
            _ => None,
        })
        .collect()
}

/// The queue's reference-machine prints (label, float) over `ms` milliseconds at 48 kHz.
fn queue_prints(p: &Patch, ms: u64) -> Vec<(String, f32)> {
    let q = build_queue(p).unwrap();
    q.run(48000.0, 48 * ms)
        .into_iter()
        .map(|(_, l, v)| {
            let f = match v.first() {
                Some(TVal::F(x)) => *x,
                _ => f32::NAN,
            };
            (l, f)
        })
        .collect()
}

/// The right operand at creation of `[<obj> 5]` (`binop_arg`: `atan2` ignores its argument, k = 1).
fn k0(op: BinOp) -> f32 {
    if op == BinOp::Atan2 {
        1.0
    } else {
        5.0
    }
}

/// Cycle 133 (w1-pdbinop): the pd-mode op and creation k (`pd_binop`; Pd's `atan2_new` starts with f2 = 0).
fn pd_op_k0(op: BinOp) -> (BinOp, f32) {
    let k = if op == BinOp::Atan2 { 0.0 } else { k0(op) };
    (pd_binop(op, true), k)
}

fn same(a: f32, b: f32) -> bool {
    a.to_bits() == b.to_bits()
}

/// `loadbang -> [t b b b b]`: a bang, then `7` into the left inlet, `3` into the right, a bang (p3's shape).
fn static_binop_body(obj: &str) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 t b b b b;\n#X msg 0 0 7;\n#X msg 0 0 3;\n#X obj 0 0 {} 5;\n\
         #X obj 0 0 print P;\n\
         #X connect 0 0 1 0;\n#X connect 1 3 4 0;\n#X connect 1 2 2 0;\n#X connect 1 1 3 0;\n\
         #X connect 1 0 4 0;\n#X connect 2 0 4 0;\n#X connect 3 0 4 1;\n#X connect 4 0 5 0;\n",
        obj
    )
}

/// Static path, each kind: Pd's `op(0, 5)`, `op(7, 5)`, `op(7, 3)` (the two bangs send f1 op f2).
#[test]
fn static_bang_sends_f1_op_f2() {
    for (obj, op) in KINDS {
        let (op, k) = pd_op_k0(op);
        let want = [
            binop_eval_raw(op, 0.0, k).unwrap(),
            binop_eval_raw(op, 7.0, k).unwrap(),
            binop_eval_raw(op, 7.0, 3.0).unwrap(),
        ];
        for m in PD_MODES {
            let got = static_prints(&pp(&static_binop_body(obj), m));
            assert_eq!(got.len(), 3, "{} {:?}: {:?}", obj, m, got);
            for (g, w) in got.iter().zip(want) {
                assert!(
                    same(g.unwrap(), w),
                    "{} {:?}: {:?} vs {:?}",
                    obj,
                    m,
                    got,
                    want
                );
            }
        }
    }
}

/// `loadbang -> metro 1 -> counter c -> [t b f f]`: `[* 2]` sends 2c into the binop's left inlet, then c goes
/// into its right inlet and a bang into its left (a stateful binop: its right inlet is connected).
fn queue_binop_body(obj: &str) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 t b f f;\n\
         #X obj 0 0 * 2;\n#X obj 0 0 {} 5;\n#X obj 0 0 print P;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n\
         #X connect 2 0 4 0;\n#X connect 4 2 5 0;\n#X connect 5 0 6 0;\n#X connect 4 1 6 1;\n\
         #X connect 4 0 6 0;\n#X connect 6 0 7 0;\n",
        obj
    )
}

/// Run-time queue, each kind: per tick c, `op(2c, k)` (k the previous c, 5 at first) then the bang's `op(2c, c)`.
#[test]
fn queue_bang_sends_f1_op_f2() {
    for (obj, op) in KINDS {
        let (op, k_0) = pd_op_k0(op);
        for m in PD_MODES {
            let got = queue_prints(&pp(&queue_binop_body(obj), m), 20);
            assert!(got.len() >= 30, "{} {:?}: {}", obj, m, got.len());
            let mut k = k_0;
            for (i, pair) in got.chunks(2).enumerate() {
                if pair.len() < 2 {
                    break;
                }
                let c = i as f32;
                let w0 = rt_binop(op, 2.0 * c, k);
                let w1 = rt_binop(op, 2.0 * c, c);
                assert!(
                    same(pair[0].1, w0) && same(pair[1].1, w1),
                    "{} {:?} tick {}: {:?} vs {} {}",
                    obj,
                    m,
                    i,
                    pair,
                    w0,
                    w1
                );
                k = c;
            }
        }
    }
}

/// A binop with no right connection (the constant `k` form): a bang sends `f1 op k`, on both paths.
#[test]
fn constant_k_form_bang() {
    let st = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 9;\n#X obj 0 0 - 3;\n#X obj 0 0 print P;\n\
              #X connect 0 0 1 0;\n#X connect 1 1 2 0;\n#X connect 1 0 3 0;\n#X connect 2 0 3 0;\n\
              #X connect 3 0 4 0;\n";
    let qu = "#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 t b f;\n\
              #X obj 0 0 - 3;\n#X obj 0 0 print P;\n\
              #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n\
              #X connect 2 0 4 0;\n#X connect 4 1 5 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n";
    for m in PD_MODES {
        assert_eq!(
            static_prints(&pp(st, m)),
            vec![Some(6.0), Some(6.0)],
            "{:?}",
            m
        );
        let got = queue_prints(&pp(qu, m), 10);
        assert!(got.len() >= 16, "{:?} {}", m, got.len());
        for (i, (_, v)) in got.iter().enumerate() {
            assert_eq!(*v, (i / 2) as f32 - 3.0, "{:?} {:?}", m, got);
        }
    }
}

/// `loadbang -> [<msg>( -> [t f] -> print`: Pd's float outlet (probe p1_trig_shapes, both modes line-exact).
fn trig_body(msg: &str) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X obj 0 0 t f;\n#X obj 0 0 print F;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        msg
    )
}

#[test]
fn static_trigger_f_on_non_float() {
    let cases: [(&str, Vec<Option<f32>>); 7] = [
        ("bang", vec![Some(0.0)]),
        ("symbol foo", vec![Some(0.0)]),
        ("list foo 3", vec![Some(0.0)]),
        ("list 3 4", vec![Some(3.0)]),
        ("list", vec![Some(0.0)]),
        ("float 6", vec![Some(6.0)]),
        ("7 8", vec![Some(7.0)]),
    ];
    for m in PD_MODES {
        for (msg, want) in &cases {
            assert_eq!(
                &static_prints(&pp(&trig_body(msg), m)),
                want,
                "{} {:?}",
                msg,
                m
            );
        }
    }
    // A generic message (`trigger_anything`): nothing from a float outlet.
    assert_eq!(
        sim::pd_trigger_f(&[MAtom::Sym("foo".into()), MAtom::F(3.0)]),
        None
    );
    assert_eq!(sim::pd_trigger_f(&[MAtom::Stop]), None);
}

/// Run-time queue: `metro 1 -> [t f]` sends 0 per tick (cycle 130's ADSR shape `[t f 0]` on a bang).
#[test]
fn queue_trigger_f_on_bang() {
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X obj 0 0 t f 0;\n#X obj 0 0 print F;\n\
                #X obj 0 0 print G;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 1 4 0;\n";
    for m in PD_MODES {
        let got = queue_prints(&pp(body, m), 10);
        assert!(got.len() >= 16, "{:?} {}", m, got.len());
        assert!(got.iter().all(|(_, v)| *v == 0.0), "{:?} {:?}", m, got);
    }
    assert!(queue_prints(&pp(body, CompatMode::Hvcc), 10).is_empty());
    assert_eq!(
        qsim::pd_trigger_qf(&[QAtom::Sym("symbol".into()), QAtom::Sym("x".into())]),
        Some(QV::K(0.0))
    );
    assert_eq!(qsim::pd_trigger_qf(&[QAtom::Sym("foo".into())]), None);
}

/// hvcc mode (C3): a bang into a binop is ignored and `[t f]` sends nothing on a bang, on both paths.
#[test]
fn hvcc_mode_unchanged() {
    for (obj, op) in KINDS {
        let got = static_prints(&pp(&static_binop_body(obj), CompatMode::Hvcc));
        assert_eq!(got.len(), 1, "{} {:?}", obj, got);
        assert!(
            same(got[0].unwrap(), binop_eval_raw(op, 7.0, k0(op)).unwrap()),
            "{}",
            obj
        );
        let q = queue_prints(&pp(&queue_binop_body(obj), CompatMode::Hvcc), 20);
        assert!(q.len() >= 15, "{} {}", obj, q.len());
        let mut k = k0(op);
        for (i, (_, v)) in q.iter().enumerate() {
            let c = i as f32;
            assert!(
                same(*v, rt_binop(op, 2.0 * c, k)),
                "{} tick {}: {}",
                obj,
                i,
                v
            );
            k = c;
        }
    }
    assert_eq!(
        static_prints(&pp(&trig_body("bang"), CompatMode::Hvcc)),
        vec![]
    );
}
