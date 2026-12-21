//! The libpd / pdlang-mode run-time queue builds a `snapshot~` in a patch that also has an `env~`, and Pd's `until`
//! (`x_connective.c` `until_float` / `until_bang` / `until_bang2`) as one run-time loop; hvcc mode keeps the
//! `snapshot~` refusal and builds a counted `until` (hvcc's `until.pd`) on the queue too. The renders against libpd
//! are the compliance suite's `p333` rows (`tests/cases/vanobj.mk`), against hvcc its `hvuntil` rows.
use crate::control::*;
use crate::pdparse::CompatMode;
use pdlang_front::diag::Diag;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    insert_binop_vars(&p)
}

fn queue(p: &Patch) -> QueuePlan {
    ControlPlan::build(p)
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a run-time queue plan")
}

/// The queue plan's prints `@sample label: atoms` on its reference machine (48 kHz, `samples` samples).
fn qprints(p: &Patch, samples: u64) -> Vec<String> {
    run_prints(&queue(p), samples)
}

/// [`qprints`] of a built plan.
fn run_prints(q: &QueuePlan, samples: u64) -> Vec<String> {
    q.run(48000.0, samples)
        .into_iter()
        .map(|(t, label, atoms)| {
            let v: Vec<String> = atoms
                .iter()
                .map(|a| match a {
                    TVal::F(f) => format!("{}", f),
                    TVal::S(s) => s.clone(),
                    TVal::Bang => "bang".to_string(),
                })
                .collect();
            format!("@{} {}: {}", t, label, v.join(" "))
        })
        .collect()
}

/// loadbang -> metro 5 -> snapshot~ (of osc~ 440) -> print snap; noise~ -> env~ 1024 -> print env; osc~ -> dac~.
const SNAP_ENV: &str = "#X obj 20 20 loadbang;\n#X obj 20 50 metro 5;\n#X obj 20 80 osc~ 440;\n\
     #X obj 20 110 snapshot~;\n#X obj 20 140 print snap;\n#X obj 20 170 env~ 1024;\n#X obj 20 200 print env;\n\
     #X obj 20 230 noise~;\n#X obj 20 260 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 3 0;\n#X connect 2 0 3 0;\n\
     #X connect 3 0 4 0;\n#X connect 7 0 5 0;\n#X connect 5 0 6 0;\n#X connect 2 0 8 0;\n";

/// [`SNAP_ENV`] without its `env~` chain (the `noise~ -> env~ -> print` boxes unconnected).
fn snap_alone() -> String {
    SNAP_ENV
        .replace("#X connect 7 0 5 0;\n", "")
        .replace("#X connect 5 0 6 0;\n", "")
        .replace("env~ 1024", "f")
        .replace("noise~", "f")
}

/// The statements of every target body that read or write the `snapshot~`'s value cell.
fn snap_refs(q: &QueuePlan) -> Vec<String> {
    let c = q.snaps[0].cell;
    fn walk(b: &[QStmt], c: u32, out: &mut Vec<String>) {
        for s in b {
            match s {
                QStmt::Store(cc, _) | QStmt::Let(_, QE::Load(cc))
                    if *cc == CellId::from_untyped(c) =>
                {
                    out.push(format!("{:?}", s))
                }
                QStmt::If(_, a, b) => {
                    walk(a, c, out);
                    walk(b, c, out);
                }
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    for t in &q.targets {
        walk(&t.body, c, &mut out);
    }
    out
}

#[test]
fn a_pd_mode_queue_snapshot_beside_an_env_builds_and_loads_its_cell_as_alone() {
    for mode in PD_MODES {
        let q = queue(&pt(SNAP_ENV, mode));
        let alone = queue(&pt(&snap_alone(), mode));
        assert_eq!(q.snaps.len(), 1, "{:?}", mode);
        // The message loads the value cell and prints it in the same body, with or without the env~; nothing stores it.
        let (r, ra) = (snap_refs(&q), snap_refs(&alone));
        assert_eq!(r.len(), ra.len(), "{:?}: {:?} vs {:?}", mode, r, ra);
        assert!(
            !r.is_empty() && r.iter().all(|s| s.starts_with("Let(")),
            "{:?}",
            r
        );
        // The env~ is the queue's (its output a zero-delay clock); the snapshot~ prints at each metro tick (the
        // reference machine runs no signal, so it prints the cell's zero).
        assert_eq!(q.envs.len(), 1, "{:?}", mode);
        let pr = qprints(&pt(SNAP_ENV, mode), 481);
        assert_eq!(
            pr,
            ["@0 snap: 0", "@240 snap: 0", "@480 snap: 0"],
            "{:?}",
            mode
        );
    }
    // hvcc mode keeps the refusal and its text.
    let e = hv_queue(SNAP_ENV);
    assert!(e.contains(QUEUE_SNAP_ENV_REFUSAL), "{}", e);
}

/// The run-time queue plan of `body` in `mode`, built on a thread of [`CTL_STACK_BYTES`] (an `until` loops).
fn queue_in(body: &str, mode: CompatMode) -> Result<QueuePlan, Diag> {
    let p = pt(body, mode);
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(CTL_STACK_BYTES)
            .spawn_scoped(s, || build_queue(&p))
            .expect("spawns")
            .join()
            .expect("joins")
    })
}

/// The hvcc-mode run-time queue's refusal of `body` (the public build reports the static / timed text first).
fn hv_queue(body: &str) -> String {
    queue_in(body, CompatMode::Hvcc)
        .map(|_| ())
        .expect_err("refused")
        .into_text()
}

/// loadbang -> metro 50 -> [3( -> until -> print u; osc~ 440 -> dac~ (`pu3`).
const PU3: &str = "#X obj 20 20 loadbang;\n#X obj 20 50 metro 50;\n#X msg 20 80 3;\n#X obj 20 110 until;\n\
     #X obj 20 140 print u;\n#X obj 20 170 osc~ 440;\n#X obj 20 200 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
     #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 5 0 6 0;\n";

/// loadbang -> metro 50 -> [3( -> until -> [f] x [+ 1] -> print u (a counter body, `pu2`'s shape).
const PU2K: &str = "#X obj 20 20 loadbang;\n#X obj 20 50 metro 50;\n#X msg 20 80 3;\n#X obj 20 110 until;\n\
     #X obj 20 140 f;\n#X obj 60 140 + 1;\n#X obj 20 170 print u;\n#X obj 20 200 osc~ 440;\n#X obj 20 230 dac~;\n\
     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n\
     #X connect 5 0 4 1;\n#X connect 4 0 6 0;\n#X connect 7 0 8 0;\n";

/// loadbang -> metro 50 -> random 5 -> + 3 -> until -> print u (clickstrings1's count, `pu1`).
const PU1: &str = "#X obj 20 20 loadbang;\n#X obj 20 50 metro 50;\n#X obj 20 80 random 5;\n#X obj 20 110 + 3;\n\
     #X obj 20 140 until;\n#X obj 20 170 print u;\n#X obj 20 200 osc~ 440;\n#X obj 20 230 dac~;\n\
     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n\
     #X connect 6 0 7 0;\n";

const SHARED_MISMATCH: &str =
    "internal: the shared run-time queue dispatch program differs from the flat one";

#[test]
fn a_pd_mode_until_with_a_constant_count_is_one_run_time_loop() {
    for mode in PD_MODES {
        // Three bangs per metro tick (the pass-0 / pass-1 self-check passed: the plan was built).
        let pr = qprints(&pt(PU3, mode), 2400 * 2 + 1);
        let want: Vec<String> = [0, 2400, 4800]
            .iter()
            .flat_map(|t| std::iter::repeat_n(format!("@{} u: bang", t), 3))
            .collect();
        assert_eq!(pr, want, "{:?}", mode);
        // The counter body counts on across ticks.
        let pr = qprints(&pt(PU2K, mode), 2401);
        let want: Vec<String> = (0..6)
            .map(|k| format!("@{} u: {}", if k < 3 { 0 } else { 2400 }, k))
            .collect();
        assert_eq!(pr, want, "{:?}", mode);
        // The loop is a run-time loop, not an unrolled chain.
        let q = queue(&pt(PU3, mode));
        fn has_loop(b: &[QStmt]) -> bool {
            b.iter().any(|s| match s {
                QStmt::Loop { .. } => true,
                QStmt::If(_, a, c) => has_loop(a) || has_loop(c),
                _ => false,
            })
        }
        let procs: Vec<&[QStmt]> = q.procs.iter().map(|p| p.body.as_slice()).collect();
        assert!(
            q.targets.iter().any(|t| has_loop(&t.body)) || procs.iter().any(|b| has_loop(b)),
            "{:?}",
            mode
        );
    }
}

#[test]
fn a_pd_mode_until_count_is_truncated_and_zero_or_negative_bangs_nothing() {
    for mode in PD_MODES {
        for (count, n) in [("0", 0), ("-2", 0), ("2.7", 2), ("1", 1)] {
            let pr = qprints(
                &pt(
                    &PU3.replace("msg 20 80 3", &format!("msg 20 80 {}", count)),
                    mode,
                ),
                1,
            );
            assert_eq!(pr.len(), n, "{:?} {}: {:?}", mode, count, pr);
        }
    }
}

#[test]
fn a_pd_mode_until_with_a_run_time_count_builds() {
    for mode in PD_MODES {
        // random 5 + 3: 3..7 bangs per tick.
        let q = queue(&pt(PU1, mode));
        let pr = qprints(&pt(PU1, mode), 1);
        assert!((3..=7).contains(&pr.len()), "{:?}: {:?}", mode, pr);
        assert!(!q.targets.is_empty());
    }
}

/// loadbang -> [t b b]: a `0` into the counter `[f]`'s right inlet, then a BANG into `until`, whose body counts
/// `[f]` x `[+ 1]` -> `[sel 4]` -> until's right inlet (stop); every count printed.
const BANG_STOP: &str = "#X obj 20 20 loadbang;\n#X obj 20 50 metro 50;\n#X obj 20 80 until;\n#X obj 20 110 f;\n\
     #X obj 60 110 + 1;\n#X obj 20 140 sel 4;\n#X obj 20 170 print u;\n#X obj 20 200 osc~ 440;\n#X obj 20 230 dac~;\n\
     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 3 1;\n\
     #X connect 3 0 6 0;\n#X connect 3 0 5 0;\n#X connect 5 0 2 1;\n#X connect 7 0 8 0;\n";

#[test]
fn a_pd_mode_until_bang_runs_until_its_right_inlet_stops_it() {
    for mode in PD_MODES {
        // The bang runs 0, 1, 2, 3, 4 (4 stops it after its print); the next tick counts on from 5 and never stops
        // here, so only the first tick is run.
        let pr = qprints(&pt(BANG_STOP, mode), 1);
        let want: Vec<String> = (0..5).map(|k| format!("@0 u: {}", k)).collect();
        assert_eq!(pr, want, "{:?}", mode);
    }
}

/// loadbang -> metro 50 -> [4( -> until -> random 100 -> print u: a body that allocates queue state (the seed cell).
const RAND_BODY: &str = "#X obj 20 20 loadbang;\n#X obj 20 50 metro 50;\n#X msg 20 80 4;\n#X obj 20 110 until;\n\
     #X obj 20 140 random 100;\n#X obj 20 170 print u;\n#X obj 20 200 osc~ 440;\n#X obj 20 230 dac~;\n\
     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n\
     #X connect 6 0 7 0;\n";

#[test]
fn a_pd_mode_until_whose_body_allocates_is_one_loop() {
    for mode in PD_MODES {
        // Four draws per tick; the body's seed cell does not unroll the loop (no depth refusal).
        let pr = qprints(&pt(RAND_BODY, mode), 2401);
        assert_eq!(pr.len(), 8, "{:?}: {:?}", mode, pr);
        assert!(pr[..4].iter().all(|l| l.starts_with("@0 u: ")), "{:?}", pr);
    }
}

/// [`qprints`] of an hvcc-mode queue plan.
fn hv_prints(body: &str, samples: u64) -> Vec<String> {
    let q = queue_in(body, CompatMode::Hvcc).expect("an hvcc-mode run-time queue plan");
    run_prints(&q, samples)
}

#[test]
fn hvcc_mode_until_builds_on_the_queue() {
    for body in [PU1, PU2K, PU3] {
        // hvcc's `until.pd` counter re-enters with a run-time float: pass 1 binds it as pass 0 does, so the
        // shared program equals the flat one and the queue is built, also by the public build.
        if let Err(e) = queue_in(body, CompatMode::Hvcc) {
            assert!(!e.text().contains(SHARED_MISMATCH), "{}", e);
            panic!("refused: {}", e);
        }
        let plan = ControlPlan::build(&pt(body, CompatMode::Hvcc));
        assert!(
            matches!(plan, Ok(Some(ControlPlan { queue: Some(_), .. }))),
            "{:?}",
            plan.err()
        );
    }
    // Three bangs per metro tick; the counter body counts on across ticks; random 5 + 3 bangs 3..7 times.
    let pr = hv_prints(PU3, 2400 * 2 + 1);
    let want: Vec<String> = [0, 2400, 4800]
        .iter()
        .flat_map(|t| std::iter::repeat_n(format!("@{} u: bang", t), 3))
        .collect();
    assert_eq!(pr, want);
    let pr = hv_prints(PU2K, 2401);
    let want: Vec<String> = (0..6)
        .map(|k| format!("@{} u: {}", if k < 3 { 0 } else { 2400 }, k))
        .collect();
    assert_eq!(pr, want);
    let pr = hv_prints(PU1, 1);
    assert!((3..=7).contains(&pr.len()), "{:?}", pr);
}

/// loadbang -> metro 50 -> [4( -> until -> [f] x [+ 1] -> [pipe 10] -> print n: a counted loop's body that sends into a
/// `pipe`.
const PIPE_BODY: &str = "#X obj 20 20 loadbang;\n#X obj 20 50 metro 50;\n#X msg 20 80 4;\n#X obj 20 110 until;\n\
     #X obj 20 140 f;\n#X obj 60 140 + 1;\n#X obj 20 170 pipe 10;\n#X obj 20 200 print n;\n#X obj 20 230 osc~ 440;\n\
     #X obj 20 260 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
     #X connect 4 0 5 0;\n#X connect 5 0 4 1;\n#X connect 4 0 6 0;\n#X connect 6 0 7 0;\n#X connect 8 0 9 0;\n";

#[test]
fn hvcc_mode_until_into_a_pipe_is_refused_with_the_pd_modes_text() {
    let head = super::sim::LOOP_ANALYSIS_REFUSAL
        .split("{}")
        .next()
        .expect("a head");
    let e = hv_queue(PIPE_BODY);
    assert!(e.contains(head), "{}", e);
    for mode in PD_MODES {
        let e = queue_in(PIPE_BODY, mode).map(|_| ()).expect_err("refused");
        assert!(e.text().contains(head), "{:?}: {}", mode, e);
    }
}
