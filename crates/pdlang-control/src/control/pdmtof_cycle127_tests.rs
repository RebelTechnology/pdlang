//! Cycle 127 (w1-pdmtof, D2): Pd 0.56-5's x_acoustics (`mtof ftom dbtopow dbtorms powtodb rmstodb`) under libpd /
//! pdlang on the static and run-time-queue paths (`ops.rs` `pd_acoustic`); hvcc mode keeps hvcc's libs/pd
//! abstractions (C3). The renders vs libpd (every probe inf in both modes) are `35ea9b65:harness/evidence/pdmtof-cycle127/` (its probe generator `844c83ab:harness/testdata/pdmtof-cycle127/gen_probes.py`).
use super::*;
use crate::pdparse::{parse_patch, CompatMode};

const H: &str = "#N canvas 0 0 400 300 10;\n";
const OBJS: [(&str, UnOp); 6] = [
    ("mtof", UnOp::PdMtof),
    ("ftom", UnOp::PdFtom),
    ("dbtopow", UnOp::PdDbtopow),
    ("dbtorms", UnOp::PdDbtorms),
    ("powtodb", UnOp::PdPowtodb),
    ("rmstodb", UnOp::PdRmstodb),
];
const INPUTS: [f32; 16] = [
    -3000.0, -1500.0, -1499.99, -1.0, 0.0, 1e-30, 1e-7, 0.5, 33.3, 69.0, 69.5, 127.99, 485.0,
    870.0, 1499.0, 2000.0,
];

fn pp(body: &str, mode: CompatMode) -> Patch {
    let mut p = parse_patch(&format!("{}{}", H, body)).unwrap();
    p.compat = mode;
    p
}

/// The static plan's print values, in order.
fn static_prints(p: &Patch) -> Vec<f32> {
    ControlPlan::build(p)
        .unwrap()
        .expect("a control plan")
        .all_ops()
        .filter_map(|o| match o {
            CtlOp::Print { atoms, .. } => match atoms.first() {
                Some(MAtom::F(v)) => Some(*v),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// `loadbang -> [msg v( -> obj -> print`, one chain per input.
fn static_body(obj: &str, xs: &[f32]) -> String {
    let mut s = String::from("#X obj 0 0 loadbang;\n");
    for (i, x) in xs.iter().enumerate() {
        let b = 1 + 3 * i;
        s += &format!(
            "#X msg 0 0 {:e};\n#X obj 0 0 {};\n#X obj 0 0 print P;\n",
            x, obj
        );
        s += &format!(
            "#X connect 0 0 {} 0;\n#X connect {} 0 {} 0;\n#X connect {} 0 {} 0;\n",
            b,
            b,
            b + 1,
            b + 1,
            b + 2
        );
    }
    s
}

fn same(a: f32, b: f32) -> bool {
    a.to_bits() == b.to_bits()
}

/// The constants are the decimal literals of x_acoustics.c, rounded once to double (the disassembled `.rodata.cst8`
/// of libpd.a's x_acoustics.o, `35ea9b65:harness/evidence/pdmtof-cycle127/RESULTS.md` section 1).
#[test]
fn constants_are_x_acoustics_literals() {
    use pd_acoustic_k as K;
    // m_pd.h's LOGTEN literal (Pd's text, not f64::consts::LN_10).
    #[allow(clippy::approx_constant)]
    let logten = 2.302585092994046_f64;
    assert_eq!(f64::from_bits(K::MTOF_A), 0.0577622650);
    assert_eq!(f64::from_bits(K::MTOF_B), 8.17579891564);
    assert_eq!(f64::from_bits(K::FTOM_A), 0.12231220585);
    assert_eq!(f64::from_bits(K::FTOM_B), 17.3123405046);
    assert_eq!(f64::from_bits(K::POWTODB_K), 10.0 / logten);
    assert_eq!(f64::from_bits(K::RMSTODB_K), 20.0 / logten);
    assert_eq!(f64::from_bits(K::HUNDRED), 100.0);
    assert_eq!(f64::from_bits(K::DBTOPOW_K), logten * 0.1);
    assert_eq!(f64::from_bits(K::DBTORMS_K), logten * 0.05);
}

/// The branches: the float compares and clamps of x_acoustics.o (NaN takes `comiss`'s path).
#[test]
fn branches_follow_x_acoustics() {
    let a = pd_acoustic;
    assert_eq!(a(UnOp::PdMtof, -1500.0), 0.0);
    assert_eq!(a(UnOp::PdMtof, -3000.0), 0.0);
    assert!(a(UnOp::PdMtof, -1499.99) > 0.0);
    assert!(same(a(UnOp::PdMtof, 2000.0), a(UnOp::PdMtof, 1499.0)));
    assert!(same(a(UnOp::PdMtof, f32::NAN), a(UnOp::PdMtof, 1499.0)));
    assert!(a(UnOp::PdMtof, 1499.0).is_finite());
    assert_eq!(a(UnOp::PdFtom, 0.0), -1500.0);
    assert_eq!(a(UnOp::PdFtom, -5.0), -1500.0);
    assert_eq!(a(UnOp::PdFtom, f32::NAN), -1500.0);
    for op in [UnOp::PdPowtodb, UnOp::PdRmstodb] {
        assert_eq!(a(op, 0.0), 0.0);
        assert_eq!(a(op, -1.0), 0.0);
        // log(1e-30) * K + 100 < 0: `maxss` gives +0.
        assert!(same(a(op, 1e-30), 0.0));
        assert!(same(a(op, f32::NAN), 0.0));
        assert_eq!(a(op, 1.0), 100.0);
    }
    for (op, m) in [(UnOp::PdDbtopow, 870.0), (UnOp::PdDbtorms, 485.0)] {
        assert_eq!(a(op, 0.0), 0.0);
        assert_eq!(a(op, -1.0), 0.0);
        assert!(same(a(op, m + 100.0), a(op, m)));
        assert!(same(a(op, f32::NAN), a(op, m)));
        assert_eq!(a(op, 100.0), 1.0);
    }
    assert_eq!(a(UnOp::PdDbtopow, 870.0), f32::INFINITY);
}

fn hv_mtof(m: f32) -> f32 {
    440.0_f32 * 2.0_f32.powf((m - 69.0) / 12.0)
}

/// mtof is Pd's double form, not hvcc's `440 * powf(2, (m - 69) / 12)`: 33.3 differs by one ulp (the drift of
/// cause A of FascinationMachine II, 35ea9b65:harness/evidence/fm2diag-cycle126/RESULTS.md; probe s_mtof_2's right channel).
#[test]
fn mtof_is_not_hvcc_form() {
    let pd = pd_acoustic(UnOp::PdMtof, 33.3);
    let hv = hv_mtof(33.3);
    let d = (pd.to_bits() as i64 - hv.to_bits() as i64).abs();
    assert_eq!(d, 1, "pd {} hvcc {}", pd, hv);
    assert_eq!(
        pd,
        ((33.3_f32 as f64 * 0.0577622650).exp() * 8.17579891564) as f32
    );
}

/// The static path in libpd and pdlang mode: one `@pd <obj>` unop, its prints = `pd_acoustic` bit for bit.
#[test]
fn static_follows_pd() {
    for (obj, op) in OBJS {
        for m in [CompatMode::Libpd, CompatMode::Pdlang] {
            let got = static_prints(&pp(&static_body(obj, &INPUTS), m));
            assert_eq!(got.len(), INPUTS.len(), "{}", obj);
            for (g, x) in got.iter().zip(INPUTS.iter()) {
                assert!(
                    same(*g, pd_acoustic(op, *x)),
                    "{} {} -> {} want {}",
                    obj,
                    x,
                    g,
                    pd_acoustic(op, *x)
                );
            }
        }
    }
}

/// Pd's x_acoustics classes declare no creation args: an extra arg is ignored in the pd modes (refused in hvcc mode,
/// as before).
#[test]
fn creation_args_ignored_in_pd_modes() {
    for (obj, op) in OBJS {
        let body = format!(
            "#X obj 0 0 loadbang;\n#X msg 0 0 60;\n#X obj 0 0 {} 3 foo;\n#X obj 0 0 print P;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
            obj
        );
        let got = static_prints(&pp(&body, CompatMode::Libpd));
        assert_eq!(got, vec![pd_acoustic(op, 60.0)], "{}", obj);
        assert!(
            ControlPlan::build(&pp(&body, CompatMode::Hvcc)).is_err(),
            "{}",
            obj
        );
    }
}

fn walk_un(b: &[QStmt], ops: &mut Vec<UnOp>) {
    for s in b {
        match s {
            QStmt::Let(_, QE::Un(op, _)) => ops.push(*op),
            QStmt::If(_, a, c) => {
                walk_un(a, ops);
                walk_un(c, ops);
            }
            _ => {}
        }
    }
}

/// `loadbang -> metro 1 -> counter -> [* 37.3] -> [- 1600] -> obj -> print`: the inputs sweep -1600 .. past 1499.
fn queue_body(obj: &str) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 * 37.3;\n\
         #X obj 0 0 - 1600;\n#X obj 0 0 {};\n#X obj 0 0 print P;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n\
         #X connect 2 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n",
        obj
    )
}

/// The run-time queue in libpd and pdlang mode: the value is a `QE::Un(Pd..)`, and the reference machine
/// (`rt_unop`) gives `pd_acoustic` of each input; hvcc mode builds none (C3).
#[test]
fn queue_follows_pd() {
    for (obj, op) in OBJS {
        for m in [CompatMode::Libpd, CompatMode::Pdlang] {
            let q = build_queue(&pp(&queue_body(obj), m)).unwrap();
            let mut ops = Vec::new();
            for t in &q.targets {
                walk_un(&t.body, &mut ops);
            }
            assert!(
                !ops.is_empty() && ops.iter().all(|o| *o == op),
                "{} {:?}",
                obj,
                ops
            );
            let pr = q.run(48000.0, 48 * 90);
            let got: Vec<f32> = pr
                .iter()
                .map(|(_, _, v)| match v[0] {
                    TVal::F(x) => x,
                    _ => f32::NAN,
                })
                .collect();
            assert!(got.len() >= 85, "{} {}", obj, got.len());
            for (k, g) in got.iter().enumerate() {
                let x = k as f32 * 37.3_f32 - 1600.0;
                assert!(same(*g, pd_acoustic(op, x)), "{} {} -> {}", obj, x, g);
            }
        }
        let q = build_queue(&pp(&queue_body(obj), CompatMode::Hvcc)).unwrap();
        let mut ops = Vec::new();
        for t in &q.targets {
            walk_un(&t.body, &mut ops);
        }
        assert!(!ops.iter().any(|o| is_pd_acoustic(*o)), "{} {:?}", obj, ops);
    }
}

/// hvcc mode (C3): the static path keeps hvcc's libs/pd abstraction (mtof = `440 * powf(2, (m - 69) / 12)`).
#[test]
fn hvcc_mode_unchanged() {
    let got = static_prints(&pp(&static_body("mtof", &[33.3, 69.5]), CompatMode::Hvcc));
    assert_eq!(got, vec![hv_mtof(33.3), hv_mtof(69.5)]);
    assert!(!same(got[0], pd_acoustic(UnOp::PdMtof, 33.3)));
}
