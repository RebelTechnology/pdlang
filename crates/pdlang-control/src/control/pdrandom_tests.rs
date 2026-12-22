//! Pd's `random` under libpd / pdlang on the static, timed and run-time-queue paths
//! (`pdrandom.rs`, x_misc.c:42-99); hvcc mode keeps hvcc's `__random`.
use super::*;
use crate::pdparse::{parse_patch, CompatMode};

const H: &str = "#N canvas 0 0 400 300 10;\n";

fn pp(body: &str, mode: CompatMode, seeds: Option<Vec<i64>>) -> Patch {
    let mut p = parse_patch(&format!("{}{}", H, body)).unwrap();
    p.compat = mode;
    p.random_seeds = seeds;
    p
}

/// The static plan's print values, in order.
fn static_prints(p: &Patch) -> Vec<(String, f32)> {
    ControlPlan::build(p)
        .unwrap()
        .expect("a control plan")
        .all_ops()
        .filter_map(|o| match o {
            CtlOp::Print { label, atoms } => match atoms.first() {
                Some(MAtom::F(v)) => Some((label.clone(), *v)),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// The model: draws of one `random` from state `s` with ranges `fs` (one per draw).
fn model(mut s: u32, fs: &[f32]) -> Vec<f32> {
    fs.iter()
        .map(|f| {
            let (n, v) = pd_random_step(s, *f);
            s = n;
            v
        })
        .collect()
}

/// makeseed order: two root `random`s with a sub-patch `random` between them in the file. Pd creates the sub-patch's
/// contents where its `#N canvas` block appears, so the sub-patch box is rank 1 although pdlang numbers its node
/// after every root node; each draws twice from its own makeseed state.
#[test]
fn static_draws_follow_creation_order() {
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b b b b b;\n#X obj 0 0 random 1000;\n\
                #N canvas 0 0 100 100 sub 0;\n#X obj 0 0 inlet;\n#X obj 0 0 random 50;\n#X obj 0 0 outlet;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X restore 0 0 pd sub;\n#X obj 0 0 random 7;\n\
                #X obj 0 0 print a;\n#X obj 0 0 print b;\n#X obj 0 0 print c;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 3 0;\n#X connect 1 2 4 0;\n\
                #X connect 1 3 2 0;\n#X connect 1 4 3 0;\n#X connect 1 5 4 0;\n\
                #X connect 2 0 5 0;\n#X connect 3 0 6 0;\n#X connect 4 0 7 0;\n";
    for m in [CompatMode::Libpd, CompatMode::Pdlang] {
        let got = static_prints(&pp(body, m, None));
        let a = model(pd_random_init_state(0), &[1000.0, 1000.0]);
        let b = model(pd_random_init_state(1), &[50.0, 50.0]);
        let c = model(pd_random_init_state(2), &[7.0, 7.0]);
        // `t` fires right to left: c, b, a, then c, b, a.
        let want = vec![
            ("c".to_string(), c[0]),
            ("b".to_string(), b[0]),
            ("a".to_string(), a[0]),
            ("c".to_string(), c[1]),
            ("b".to_string(), b[1]),
            ("a".to_string(), a[1]),
        ];
        assert_eq!(got, want, "{:?}", m);
    }
}

/// `seed`, the right inlet, a float into the left inlet (range + draw), a list, ignored messages (`seed` with no
/// float, a symbol), a negative seed (the unsigned wrap) and no creation arg (range 1: always 0).
#[test]
fn static_messages_follow_pd() {
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b b b b b b b b b;\n#X obj 0 0 random 10;\n\
                #X obj 0 0 print o;\n#X msg 0 0 seed 5;\n#X msg 0 0 100;\n#X msg 0 0 3;\n#X msg 0 0 seed -1;\n\
                #X msg 0 0 2.5;\n#X msg 0 0 seed;\n#X msg 0 0 6 2;\n\
                #X connect 0 0 1 0;\n#X connect 1 9 4 0;\n#X connect 1 8 2 0;\n#X connect 1 7 5 0;\n\
                #X connect 1 6 6 0;\n#X connect 1 5 2 0;\n#X connect 1 4 7 0;\n#X connect 1 3 9 0;\n\
                #X connect 1 2 2 0;\n#X connect 1 1 8 0;\n#X connect 1 0 10 0;\n#X connect 2 0 3 0;\n\
                #X connect 4 0 2 0;\n#X connect 5 0 2 1;\n#X connect 6 0 2 0;\n#X connect 7 0 2 0;\n\
                #X connect 8 0 2 1;\n#X connect 9 0 2 0;\n#X connect 10 0 2 0;\n";
    let got: Vec<f32> = static_prints(&pp(body, CompatMode::Libpd, None))
        .into_iter()
        .map(|x| x.1)
        .collect();
    // seed 5; bang (10); 100 -> right; `3` (range 3, draw); bang (3); seed -1; `seed` (ignored); bang (3);
    // 2.5 -> right; `6 2` (list: range 6, draw).
    let mut want = model(5, &[10.0, 3.0, 3.0]);
    want.extend(model(u32::MAX, &[3.0, 6.0]));
    assert_eq!(got, want);
    let none = "#X obj 0 0 loadbang;\n#X obj 0 0 random;\n#X obj 0 0 print o;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    assert_eq!(
        static_prints(&pp(none, CompatMode::Pdlang, None)),
        vec![("o".to_string(), 0.0)]
    );
}

/// With `--random-seed`, seed k is box k's raw state in the pd modes (no 0 -> 1 mapping); the count rule is hvcc
/// mode's: a shorter list defaults the rest, a longer one is an error.
#[test]
fn supplied_seed_is_the_raw_state() {
    let body = "#X obj 0 0 random 5;\n#X obj 0 0 random 7;\n#X obj 0 0 print;\n";
    let m = random_seed_map(&pp(body, CompatMode::Libpd, Some(vec![0, -1]))).unwrap();
    assert_eq!((m[&NodeId::new(0)], m[&NodeId::new(1)]), (0, u32::MAX));
    let m = random_seed_map(&pp(body, CompatMode::Pdlang, None)).unwrap();
    assert_eq!(
        (m[&NodeId::new(0)], m[&NodeId::new(1)]),
        (pd_random_init_state(0), pd_random_init_state(1))
    );
    let m = random_seed_map(&pp(body, CompatMode::Libpd, Some(vec![3]))).unwrap();
    assert_eq!(
        (m[&NodeId::new(0)], m[&NodeId::new(1)]),
        (3, pd_random_init_state(1))
    );
    assert!(
        random_seed_map(&pp(body, CompatMode::Libpd, Some(vec![3, 4, 5])))
            .unwrap_err()
            .text()
            .contains("patch has 2 random object(s) but 3 random seed(s) were supplied")
    );
}

/// The timed path (a `delay` before the draw): the draws keep Pd's state.
#[test]
fn timed_draws_follow_pd() {
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 delay 10;\n#X obj 0 0 random 1000;\n#X obj 0 0 print o;\n\
                #X obj 0 0 delay 20;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                #X connect 0 0 4 0;\n#X connect 4 0 2 0;\n";
    let p = ControlPlan::build(&pp(body, CompatMode::Libpd, None))
        .unwrap()
        .expect("a control plan");
    let t = p.timed.as_ref().expect("a timed plan");
    let got: Vec<f32> = t
        .trace_at(48000.0, 4800)
        .into_iter()
        .map(|(_, _, v)| match v[0] {
            TVal::F(x) => x,
            _ => f32::NAN,
        })
        .collect();
    assert_eq!(got, model(pd_random_init_state(0), &[1000.0, 1000.0]));
}

/// The run-time queue: a metro-driven `random` (no seed needed) draws on `QE::PdRand` from its makeseed state; a
/// run-time value into the right inlet is stored into its `x_f` cell; the reference machine matches the model.
#[test]
fn queue_draws_follow_pd() {
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X obj 0 0 t b b;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n\
                #X obj 0 0 random 10;\n#X obj 0 0 print R;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 1 3 0;\n#X connect 3 0 4 0;\n\
                #X connect 4 0 3 1;\n#X connect 3 0 5 1;\n#X connect 2 0 5 0;\n#X connect 5 0 6 0;\n";
    let q = build_queue(&pp(body, CompatMode::Libpd, None)).unwrap();
    assert!(q.pd);
    assert_eq!(q.rand_cells.len(), 1);
    let c = q.rand_cells[0].index();
    assert_eq!(q.cells[c].to_bits(), pd_random_init_state(0));
    assert_eq!(q.cells[c + 1], 10.0);
    let mut kinds = (false, false);
    for t in &q.targets {
        fn walk(b: &[QStmt], k: &mut (bool, bool)) {
            for s in b {
                match s {
                    QStmt::Let(_, QE::PdRand(_)) => k.0 = true,
                    QStmt::Let(_, QE::Rand(_)) => k.1 = true,
                    QStmt::If(_, a, c) => {
                        walk(a, k);
                        walk(c, k);
                    }
                    _ => {}
                }
            }
        }
        walk(&t.body, &mut kinds);
    }
    assert!(kinds.0 && !kinds.1, "{:?}", kinds);
    let pr = q.run(48000.0, 48 * 5);
    let got: Vec<f32> = pr
        .iter()
        .map(|(_, _, v)| match v[0] {
            TVal::F(x) => x,
            _ => f32::NAN,
        })
        .collect();
    // The counter outputs 0, 1, 2, ... into the right inlet before each bang.
    let fs: Vec<f32> = (0..got.len()).map(|k| k as f32).collect();
    assert!(got.len() >= 3);
    assert_eq!(got, model(pd_random_init_state(0), &fs));
}

/// A constant `seed` value is a SetBits of Pd's unsigned conversion; a run-time one is a `PdSeed` on the random's
/// state cell.
#[test]
fn queue_seed_values() {
    let k =
        "#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X msg 0 0 seed -1;\n#X obj 0 0 random 9;\n\
             #X obj 0 0 print R;\n#X obj 0 0 t b b;\n#X connect 0 0 1 0;\n#X connect 1 0 5 0;\n\
             #X connect 5 1 2 0;\n#X connect 2 0 3 0;\n#X connect 5 0 3 0;\n#X connect 3 0 4 0;\n";
    let q = build_queue(&pp(k, CompatMode::Libpd, None)).unwrap();
    let any = q.targets.iter().any(|t| {
        t.body
            .iter()
            .any(|s| matches!(s, QStmt::SetBits { bits, .. } if *bits == u32::MAX))
    });
    assert!(any);
    let l = "#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X msg 0 0 seed \\$1;\n\
             #X obj 0 0 random 9;\n#X obj 0 0 print R;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X connect 2 0 3 0;\n#X connect 3 0 2 1;\n#X connect 2 0 4 0;\n#X connect 4 0 5 0;\n\
             #X connect 5 0 6 0;\n";
    for m in [CompatMode::Libpd, CompatMode::Pdlang] {
        let q = build_queue(&pp(l, m, None)).unwrap();
        assert_eq!(q.rand_cells.len(), 1);
        let c = q.rand_cells[0];
        let seeds: Vec<&QStmt> = q
            .targets
            .iter()
            .flat_map(|t| t.body.iter())
            .filter(|s| matches!(s, QStmt::PdSeed { .. }))
            .collect();
        assert!(!seeds.is_empty(), "{:?}", m);
        for s in seeds {
            assert!(
                matches!(s, QStmt::PdSeed { cell, f: QV::L(_) } if *cell == c),
                "{:?}",
                s
            );
        }
    }
}

/// Replace the run-time value of every `PdSeed` in `body` (If arms included) by the constant `v`.
fn set_seed_value(body: &mut [QStmt], v: f32) {
    for s in body {
        match s {
            QStmt::PdSeed { f, .. } => *f = QV::K(v),
            QStmt::If(_, a, b) => {
                set_seed_value(a, v);
                set_seed_value(b, v);
            }
            _ => {}
        }
    }
}

/// The queue interpreter's `PdSeed` conversion is Pd's (`pd_random_seed_of`) on the edge values: each tick reseeds
/// with `v` and then draws once, so every print is the first draw from `pd_random_seed_of(v)`.
#[test]
fn queue_seed_conversion() {
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X obj 0 0 t b b;\n#X obj 0 0 f;\n\
                #X obj 0 0 + 7;\n#X msg 0 0 seed \\$1;\n#X obj 0 0 random 1000000;\n#X obj 0 0 print R;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 1 3 0;\n#X connect 3 0 4 0;\n\
                #X connect 4 0 3 1;\n#X connect 3 0 5 0;\n#X connect 5 0 6 0;\n#X connect 2 0 6 0;\n\
                #X connect 6 0 7 0;\n";
    let two63 = 9_223_372_036_854_775_808.0f32;
    let vals = [
        f32::NAN,
        0.0,
        -0.0,
        -1.0,
        0.5,
        4_294_967_296.0,
        two63,
        -two63,
        f32::INFINITY,
        f32::NEG_INFINITY,
        -3.75,
        123_456_789.0,
    ];
    let base = build_queue(&pp(body, CompatMode::Libpd, None)).unwrap();
    for v in vals {
        let mut q = base.clone();
        for t in q.targets.iter_mut() {
            set_seed_value(&mut t.body, v);
            if let Some(sb) = t.sbody.as_mut() {
                set_seed_value(sb, v);
            }
        }
        for p in q.procs.iter_mut() {
            set_seed_value(&mut p.body, v);
        }
        let pr = q.run(48000.0, 48 * 4);
        assert!(pr.len() >= 3, "{}: {:?}", v, pr);
        let want = pd_random_step(pd_random_seed_of(v), 1_000_000.0).1;
        for (_, _, a) in &pr {
            match a[0] {
                TVal::F(x) => assert_eq!(x, want, "seed {}", v),
                _ => panic!("{}: {:?}", v, a),
            }
        }
    }
}

/// A symbol stored by a value object (`[symbol]`'s right inlet) keeps the queue's value refusal in hvcc mode: the
/// run-time `seed` does not lift it.
#[test]
fn queue_value_symbol_still_refused() {
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X obj 0 0 t b b;\n#X msg 0 0 symbol foo;\n\
                #X obj 0 0 symbol;\n#X obj 0 0 print V;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                #X connect 2 1 3 0;\n#X connect 3 0 4 1;\n#X connect 2 0 4 0;\n#X connect 4 0 5 0;\n";
    let e = build_queue(&pp(body, CompatMode::Hvcc, None)).unwrap_err();
    assert!(e.text().contains(QUEUE_VALUE_REFUSAL), "{}", e);
}

/// hvcc mode: an unseeded `random` keeps hvcc's `__random`, seeded through `cRandom_init` with the default seed
/// (the plan equals the explicit default list's) on both paths, and never builds `__pd_random`.
#[test]
fn hvcc_mode_unchanged() {
    let st = "#X obj 0 0 loadbang;\n#X obj 0 0 random 100;\n#X obj 0 0 print R;\n\
              #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    let dflt = Some(vec![pd_random_init_state(0) as i64]);
    assert_eq!(
        format!("{:?}", ControlPlan::build(&pp(st, CompatMode::Hvcc, None))),
        format!(
            "{:?}",
            ControlPlan::build(&pp(st, CompatMode::Hvcc, dflt.clone()))
        )
    );
    let q =
        "#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X obj 0 0 random 1000;\n#X obj 0 0 print R;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
    let d = build_queue(&pp(q, CompatMode::Hvcc, None)).unwrap();
    let e = build_queue(&pp(q, CompatMode::Hvcc, dflt)).unwrap();
    assert_eq!(format!("{:?}", d), format!("{:?}", e));
    let q = build_queue(&pp(q, CompatMode::Hvcc, Some(vec![12345]))).unwrap();
    assert!(!q.targets.iter().any(|t| t
        .body
        .iter()
        .any(|s| matches!(s, QStmt::Let(_, QE::PdRand(_))))));
}

/// A symbol creation arg: Pd does not create the object (bad arguments); refused in the pd modes.
#[test]
fn symbol_creation_arg_is_refused() {
    let st = "#X obj 0 0 loadbang;\n#X obj 0 0 random foo;\n#X obj 0 0 print R;\n\
              #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    let e = ControlPlan::build(&pp(st, CompatMode::Libpd, None)).unwrap_err();
    assert!(
        e.text().contains("vanilla Pd does not create the object"),
        "{}",
        e
    );
}
