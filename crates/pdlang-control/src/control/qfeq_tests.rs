//! A run-time float into a `sel` / `select` / `route` on the run-time queue (`QSim::switch_at`). The pd modes compare
//! as libpd's `==` (`sel1_float`, `sel2_float`, `route_list`, src/x_connective.c at f009fd8d; `sim::pd_float_hit`):
//! -0 matches a 0 case, a box whose first argument is a symbol matches no float, a symbol case of a float box is the
//! float 0, and a NaN takes a float box's first case (libpd's `-ffast-math` compare). hvcc mode keeps hvcc's
//! `__switchcase`, which compares the float's bits. tests/cases/qfeq.mk checks the same shapes against libpd.
use crate::control::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).unwrap();
    p.compat = mode;
    p
}

/// `[r go] -> [BOX]`, its outlets 0, 1 and 2 (when it has them) into `[print A]`, `[print B]`, `[print C]`.
fn body(bx: &str, outlets: usize) -> String {
    let mut s = format!(
        "#X obj 10 10 r go;\n#X obj 10 40 {};\n#X obj 10 80 print A;\n#X obj 100 80 print B;\n\
         #X obj 200 80 print C;\n#X connect 0 0 1 0;\n",
        bx
    );
    for o in 0..outlets {
        s.push_str(&format!("#X connect 1 {} {} 0;\n", o, 2 + o));
    }
    s
}

/// The labels of the queue's prints for one host float `v` into `[r go]`.
fn hits(p: &Patch, v: f32) -> Vec<String> {
    let events: Vec<HostEvent> = vec![Err(512), Ok((hv_hash_str("go"), 0.0, vec![v])), Err(512)];
    build_queue(p)
        .unwrap()
        .run_host(48000.0, &events)
        .0
        .into_iter()
        .map(|(_, l, _)| l)
        .collect()
}

/// Every condition of the plan's `If`s.
fn conds(q: &QueuePlan) -> Vec<QCond> {
    fn walk(b: &[QStmt], v: &mut Vec<QCond>) {
        for s in b {
            match s {
                QStmt::If(c, a, e) => {
                    v.push(c.clone());
                    walk(a, v);
                    walk(e, v);
                }
                QStmt::Loop { body, .. } => walk(body, v),
                _ => {}
            }
        }
    }
    let mut v = Vec::new();
    for t in &q.targets {
        walk(&t.body, &mut v);
    }
    for pr in &q.procs {
        walk(&pr.body, &mut v);
    }
    v
}

#[test]
fn pd_sel_and_route_match_minus_zero_with_a_zero_case() {
    for mode in PD_MODES {
        for (bx, n) in [
            ("sel 0", 2),
            ("route 0", 2),
            ("sel 0 1", 3),
            ("route 0 1", 3),
        ] {
            let p = pt(&body(bx, n), mode);
            assert_eq!(hits(&p, -0.0), ["A"], "{} {:?}: -0", bx, mode);
            assert_eq!(hits(&p, 0.0), ["A"], "{} {:?}: 0", bx, mode);
            let rej = if n == 2 { "B" } else { "C" };
            assert_eq!(hits(&p, -1.0), [rej], "{} {:?}: -1", bx, mode);
        }
        // a -0 case matches 0
        let p = pt(&body("sel 5 -0", 3), mode);
        assert_eq!(hits(&p, 0.0), ["B"], "sel 5 -0 {:?}", mode);
        assert_eq!(hits(&p, 5.0), ["A"], "sel 5 -0 {:?}", mode);
    }
}

#[test]
fn pd_float_never_matches_a_symbol_box() {
    for mode in PD_MODES {
        for (bx, n) in [("sel a", 2), ("sel a 0", 3)] {
            let p = pt(&body(bx, n), mode);
            let rej = if n == 2 { "B" } else { "C" };
            for v in [0.0, -0.0, 1.0, f32::NAN] {
                assert_eq!(hits(&p, v), [rej], "{} {:?}: {}", bx, mode, v);
            }
            // the symbol case is not tested (hvcc mode compares the float's bits with its hash)
            let ha = hv_hash_str("a");
            let has_a = |p: &Patch| {
                conds(&build_queue(p).unwrap())
                    .iter()
                    .any(|c| matches!(c, QCond::BitsEq(_, h) if *h == ha))
            };
            assert!(!has_a(&p), "{} {:?}", bx, mode);
            assert!(has_a(&pt(&body(bx, n), CompatMode::Hvcc)), "{} hvcc", bx);
        }
    }
}

#[test]
fn pd_symbol_case_of_a_float_box_is_zero() {
    for mode in PD_MODES {
        let p = pt(&body("sel 1 a", 3), mode);
        assert_eq!(hits(&p, -0.0), ["B"], "{:?}", mode);
        assert_eq!(hits(&p, 1.0), ["A"], "{:?}", mode);
        assert_eq!(hits(&p, 2.0), ["C"], "{:?}", mode);
    }
}

#[test]
fn pd_nan_takes_the_first_case() {
    for mode in PD_MODES {
        for (bx, n) in [
            ("sel 0", 2),
            ("sel 5 -0", 3),
            ("route 1 a", 3),
            ("route 0 1", 3),
        ] {
            let p = pt(&body(bx, n), mode);
            assert_eq!(hits(&p, f32::NAN), ["A"], "{} {:?}", bx, mode);
        }
    }
}

#[test]
fn pd_wired_one_case_box_compares_as_libpd() {
    // `[r k] -> [* 1]` into the right inlet of a one-case float `sel` / `route` (`__pd_sel1` / `__pd_route1`) and
    // `[r go] -> [* 1]` into its left inlet (a `* 1` passes -0 and a NaN as they are and sends only floats): host
    // floats set the case, then one goes into the left inlet. libpd's `-ffast-math` `==` matches -0 with 0 and a NaN
    // on either side.
    for mode in PD_MODES {
        for bx in ["sel 0", "route 0"] {
            let b = format!(
                "#X obj 10 10 r go;\n#X obj 10 30 * 1;\n#X obj 100 10 r k;\n#X obj 100 30 * 1;\n\
                 #X obj 10 60 {};\n#X obj 10 90 print A;\n#X obj 100 90 print B;\n#X connect 0 0 1 0;\n\
                 #X connect 2 0 3 0;\n#X connect 1 0 4 0;\n#X connect 3 0 4 1;\n#X connect 4 0 5 0;\n\
                 #X connect 4 1 6 0;\n",
                bx
            );
            let p = pt(&b, mode);
            let q = build_queue(&p).unwrap();
            let nan = f32::NAN;
            for (k, v, want) in [
                (0.0, -0.0, "A"),
                (-0.0, 0.0, "A"),
                (0.0, nan, "A"),
                (nan, 1.0, "A"),
                (nan, nan, "A"),
                (3.0, 3.0, "A"),
                (0.0, 1.0, "B"),
                (1.0, -1.0, "B"),
            ] {
                let events: Vec<HostEvent> = vec![
                    Err(512),
                    Ok((hv_hash_str("k"), 0.0, vec![k])),
                    Ok((hv_hash_str("go"), 0.0, vec![v])),
                    Err(512),
                ];
                let got: Vec<String> = q
                    .run_host(48000.0, &events)
                    .0
                    .into_iter()
                    .map(|(_, l, _)| l)
                    .collect();
                assert_eq!(got, [want], "{} {:?}: case {} float {}", bx, mode, k, v);
            }
        }
    }
}

#[test]
fn hvcc_plan_compares_bits() {
    for (bx, n) in [("sel 0", 2), ("route 0", 2), ("sel 0 1", 3)] {
        let p = pt(&body(bx, n), CompatMode::Hvcc);
        let q = build_queue(&p).unwrap();
        let c = conds(&q);
        assert!(
            c.iter().any(|c| matches!(c, QCond::BitsEq(_, 0))),
            "{}: {:?}",
            bx,
            c
        );
        assert!(
            !c.iter().any(|c| matches!(c, QCond::NonZero(_))),
            "{}: {:?}",
            bx,
            c
        );
        assert_eq!(hits(&p, 0.0), ["A"], "{}", bx);
        let rej = if n == 2 { "B" } else { "C" };
        assert_eq!(hits(&p, -0.0), [rej], "{}", bx);
    }
}

#[test]
fn pd_plan_tests_a_zero_case_as_nonzero() {
    // `sel 1 0` against `sel 1 2` (the same plan but for the second case's test): a pd mode tests the 0 case as
    // `v != 0.0f`, hvcc mode as the bits 0
    let count = |bx: &str, mode, f: fn(&QCond) -> bool| {
        conds(&build_queue(&pt(&body(bx, 3), mode)).unwrap())
            .iter()
            .filter(|c| f(c))
            .count()
    };
    let nonzero: fn(&QCond) -> bool = |c| matches!(c, QCond::NonZero(_));
    let bits0: fn(&QCond) -> bool = |c| matches!(c, QCond::BitsEq(_, 0));
    for mode in PD_MODES {
        assert!(
            count("sel 1 0", mode, nonzero) > count("sel 1 2", mode, nonzero),
            "{:?}",
            mode
        );
        assert_eq!(
            count("sel 1 0", mode, bits0),
            count("sel 1 2", mode, bits0),
            "{:?}",
            mode
        );
    }
    let h = CompatMode::Hvcc;
    assert_eq!(count("sel 1 0", h, nonzero), count("sel 1 2", h, nonzero));
    assert!(count("sel 1 0", h, bits0) > count("sel 1 2", h, bits0));
}
