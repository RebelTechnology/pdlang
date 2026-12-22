//! Default seeds: without `--random-seed`, the k-th `random` (file order, [`random_boxes`]) is seeded with
//! `pd_random_init_state(k)` in every mode, exactly as if that value had been listed; in hvcc mode it goes through
//! `cRandom_init`. A shorter list seeds the first boxes and defaults the rest; a longer list is an error naming both
//! counts. The `noise~` side of the rule is pinned in `crates/pdlang-codegen/src/lower/tests.rs` and
//! `pdnoise_tests.rs` (the control crate has no signal render).
use super::*;
use crate::control::{random_step, CtlOp, MAtom};
use crate::pdparse::{parse_patch, CompatMode};

const H: &str = "#N canvas 0 0 400 300 10;\n";

fn pp(body: &str, mode: CompatMode, seeds: Option<Vec<i64>>) -> Patch {
    let mut p = parse_patch(&format!("{}{}", H, body)).unwrap();
    p.compat = mode;
    p.random_seeds = seeds;
    p
}

/// The default list for `n` boxes.
fn dflt(n: usize) -> Vec<i64> {
    (0..n).map(|k| pd_random_init_state(k) as i64).collect()
}

fn plan(p: &Patch) -> String {
    format!("{:?}", ControlPlan::build(p))
}

/// Three `random` on the static path, each printed once at load.
const STATIC3: &str = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b b;\n#X obj 0 0 random 100;\n#X obj 0 0 random 50;\n\
                       #X obj 0 0 random 7;\n#X obj 0 0 print A;\n#X obj 0 0 print B;\n#X obj 0 0 print C;\n\
                       #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 3 0;\n#X connect 1 2 4 0;\n\
                       #X connect 2 0 5 0;\n#X connect 3 0 6 0;\n#X connect 4 0 7 0;\n";

/// Two `random` on the run-time queue (a metro draws from both every ms).
const QUEUE2: &str = "#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X obj 0 0 random 1000;\n#X obj 0 0 print R;\n\
                      #X obj 0 0 random 10;\n#X obj 0 0 print S;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                      #X connect 2 0 3 0;\n#X connect 1 0 4 0;\n#X connect 4 0 5 0;\n";

/// hvcc mode builds several unseeded `random` on the static path; the plan is the explicit default list's, and
/// each box's first draw is hvcc's `__random` step from its default state.
#[test]
fn hvcc_static_several_randoms_default() {
    let none = pp(STATIC3, CompatMode::Hvcc, None);
    let p = ControlPlan::build(&none).unwrap().unwrap();
    assert_eq!(
        plan(&none),
        plan(&pp(STATIC3, CompatMode::Hvcc, Some(dflt(3))))
    );
    let got: Vec<(String, f32)> = p
        .root_ops
        .iter()
        .filter_map(|o| match o {
            CtlOp::Print { label, atoms } => match atoms.first() {
                Some(MAtom::F(f)) => Some((label.clone(), *f)),
                _ => None,
            },
            _ => None,
        })
        .collect();
    let want: Vec<(String, f32)> = [("C", 7.0f32, 2usize), ("B", 50.0, 1), ("A", 100.0, 0)]
        .iter()
        .map(|(l, r, k)| {
            let (_, f) = random_step(pd_random_init_state(*k));
            (l.to_string(), (f * r).floor())
        })
        .collect();
    assert_eq!(got, want);
}

/// hvcc mode builds unseeded `random` on the run-time queue: the plan and its draws are the explicit default
/// list's.
#[test]
fn hvcc_queue_randoms_default() {
    let none = build_queue(&pp(QUEUE2, CompatMode::Hvcc, None)).unwrap();
    let expl = build_queue(&pp(QUEUE2, CompatMode::Hvcc, Some(dflt(2)))).unwrap();
    assert_eq!(format!("{:?}", none), format!("{:?}", expl));
    assert_eq!(none.rand_cells.len(), 2);
    assert_eq!(
        format!("{:?}", none.run(48000.0, 480)),
        format!("{:?}", expl.run(48000.0, 480))
    );
}

/// A `random` coupled to the signal graph (acidmachine-osm.pd's shape: a metro-driven draw sets an `osc~`
/// frequency) takes the run-time queue in hvcc mode without seeds, as it does with them; the plan is the explicit
/// default list's.
#[test]
fn hvcc_coupled_random_takes_the_queue() {
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 metro 100;\n#X obj 0 0 random 500;\n#X obj 0 0 + 100;\n\
                #X obj 0 0 osc~;\n#X obj 0 0 *~ 0.1;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n\
                #X connect 5 0 6 1;\n";
    let none = pp(body, CompatMode::Hvcc, None);
    assert!(c63_queue_entry(&none));
    let p = ControlPlan::build(&none).unwrap().unwrap();
    assert!(p.queue.is_some());
    assert_eq!(
        plan(&none),
        plan(&pp(body, CompatMode::Hvcc, Some(dflt(1))))
    );
}

/// A shorter list seeds the first boxes and defaults the rest, in every mode; a longer list is an error naming
/// both counts, in every mode.
#[test]
fn shorter_list_defaults_the_rest_longer_errors() {
    for mode in [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang] {
        let short = pp(STATIC3, mode, Some(vec![1_234_567_891]));
        let full = pp(
            STATIC3,
            mode,
            Some(vec![1_234_567_891, dflt(3)[1], dflt(3)[2]]),
        );
        assert_eq!(plan(&short), plan(&full), "{:?}", mode);
        assert_ne!(plan(&short), plan(&pp(STATIC3, mode, None)), "{:?}", mode);
        let e = ControlPlan::build(&pp(STATIC3, mode, Some(vec![1, 2, 3, 4]))).unwrap_err();
        assert!(
            e.text()
                .contains("patch has 3 random object(s) but 4 random seed(s) were supplied"),
            "{:?}: {}",
            mode,
            e
        );
        let q = pp(QUEUE2, mode, Some(vec![9]));
        let qf = pp(QUEUE2, mode, Some(vec![9, dflt(2)[1]]));
        assert_eq!(
            format!("{:?}", build_queue(&q).unwrap()),
            format!("{:?}", build_queue(&qf).unwrap()),
            "{:?}",
            mode
        );
        let e = build_queue(&pp(QUEUE2, mode, Some(vec![1, 2, 3]))).unwrap_err();
        assert!(
            e.text()
                .contains("patch has 2 random object(s) but 3 random seed(s) were supplied"),
            "{:?}: {}",
            mode,
            e
        );
    }
}

/// The pd modes keep Pd's own start state without seeds (the default IS Pd's `makeseed` sequence), so their
/// unseeded plan equals the explicit default list's, as before.
#[test]
fn pd_modes_unchanged_without_seeds() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let m = random_seed_map(&pp(STATIC3, mode, None)).unwrap();
        let boxes = random_boxes(&pp(STATIC3, mode, None));
        for (k, b) in boxes.iter().enumerate() {
            assert_eq!(m[&NodeId::new(*b)], pd_random_init_state(k), "{:?}", mode);
        }
        assert_eq!(
            plan(&pp(STATIC3, mode, None)),
            plan(&pp(STATIC3, mode, Some(dflt(3)))),
            "{:?}",
            mode
        );
    }
}

/// A `random` inside an abstraction (instantiated twice) and one at the top level: three boxes in file order, each
/// with a default; the unseeded plan equals the explicit default list's.
#[test]
fn hvcc_random_in_an_abstraction_default() {
    let dir = std::env::temp_dir().join(format!("pdlang_hvseed_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let abs =
        "#N canvas 0 0 300 200 10;\n#X obj 0 0 inlet;\n#X obj 0 0 random 20;\n#X obj 0 0 outlet;\n\
               #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    std::fs::write(dir.join("phvseed_rnd.pd"), abs).unwrap();
    let root = format!(
        "{}#X obj 0 0 loadbang;\n#X obj 0 0 t b b b;\n#X obj 0 0 phvseed_rnd;\n#X obj 0 0 random 30;\n\
         #X obj 0 0 phvseed_rnd;\n#X obj 0 0 print A;\n#X obj 0 0 print B;\n#X obj 0 0 print C;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 3 0;\n#X connect 1 2 4 0;\n\
         #X connect 2 0 5 0;\n#X connect 3 0 6 0;\n#X connect 4 0 7 0;\n",
        H
    );
    let path = dir.join("phvseed_root.pd");
    let load = |seeds: Option<Vec<i64>>| {
        let mut p = crate::pdtree::load_patch_file(path.to_str().unwrap(), &root)
            .map(crate::pdparse::hvcc_mode)
            .expect("loads");
        p.random_seeds = seeds;
        p
    };
    let none = load(None);
    assert_eq!(random_boxes(&none).len(), 3);
    assert_eq!(random_seed_map(&none).unwrap().len(), 3);
    assert!(ControlPlan::build(&none).unwrap().is_some());
    assert_eq!(plan(&none), plan(&load(Some(dflt(3)))));
    assert_ne!(plan(&none), plan(&load(Some(vec![1, 2, 3]))));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A seed list longer than the box count is the count error through `ControlPlan::build` too, on every patch and in
/// every mode, even when a route refusal would otherwise fire first. QUEUE2's `random` sits behind a `metro`, so its
/// static route is refused ("outside the static loadbang schedule" / "metro ... static loadbang schedule"); the count
/// error must still be the one reported. STATIC3 builds on the static route. Without the early `random_seed_map` call
/// in `build_on_stack`, QUEUE2 reports only its route refusal and this fails.
#[test]
fn longer_list_errors_through_build_on_every_route() {
    for mode in [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang] {
        let eq = ControlPlan::build(&pp(QUEUE2, mode, Some(vec![1, 2, 3]))).unwrap_err();
        assert!(
            eq.text()
                .contains("patch has 2 random object(s) but 3 random seed(s) were supplied"),
            "QUEUE2 {:?}: {}",
            mode,
            eq
        );
        let es = ControlPlan::build(&pp(STATIC3, mode, Some(vec![1, 2, 3, 4]))).unwrap_err();
        assert!(
            es.text()
                .contains("patch has 3 random object(s) but 4 random seed(s) were supplied"),
            "STATIC3 {:?}: {}",
            mode,
            es
        );
    }
}
