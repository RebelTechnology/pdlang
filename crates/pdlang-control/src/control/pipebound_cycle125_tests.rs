//! Cycle 125 (w2-pipebound, D2, B77): the pd-mode pending bound and pool size ([`super::pipebound`],
//! docs/DESIGN-control-runtime.md section 46). Each test below fails on master 83be8a6a: master refuses every delay
//! whose bound is above 8 in every mode, reads no ms period in Rule I / T4, and has one refusal text.

use super::*;
use crate::pdparse::{parse_patch, CompatMode};

fn build(pd: &str, compat: CompatMode) -> Result<QueuePlan, String> {
    let mut p = parse_patch(pd).expect("parses");
    p.compat = compat;
    ControlPlan::build(&p).map(|c| c.expect("engaged").queue.expect("a run-time queue plan"))
}

fn stamps(tr: &[(u32, String, Vec<TVal>)], label: &str) -> Vec<u32> {
    tr.iter()
        .filter(|(_, l, _)| l == label)
        .map(|(t, _, _)| *t)
        .collect()
}

/// loadbang -> metro `period` -> pipe `delay` -> print p.
fn metro_pipe(period: &str, delay: &str) -> String {
    format!(
        "#N canvas 0 0 300 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro {period};\n\
         #X obj 10 70 pipe {delay};\n#X obj 10 100 print p;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 2 0 3 0;\n"
    )
}

/// FascinationMachine II's swinger4 shape: a bare metro (1 ms in pd modes) into a pipe; one host parameter sets the
/// metro's period and, divided by 4, the pipe's delay.
const PHASE: &str = "#N canvas 0 0 400 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro;\n\
     #X obj 10 70 pipe 0;\n#X obj 10 100 print p;\n#X obj 120 10 r Tempo @owl A 0 1 0;\n\
     #X obj 120 40 * 300;\n#X obj 120 70 + 250;\n#X obj 160 100 / 4;\n#X connect 0 0 1 0;\n\
     #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n\
     #X connect 6 0 1 1;\n#X connect 6 0 7 0;\n#X connect 7 0 2 1;\n";

/// The pipe `origin`'s hvcc-mode pool: hvcc's own 8 slots that drop when full (`QDelay::silent_cap`), the pool hvcc
/// mode gives a delay no rule bounds by 8.
fn hvcc_capped(pd: &str, origin: usize) {
    let q = build(pd, CompatMode::Hvcc).unwrap_or_else(|e| panic!("hvcc caps: {}", e));
    let d = q
        .delays
        .iter()
        .find(|d| d.origin == origin)
        .expect("the pipe");
    assert_eq!((d.silent_cap.as_deref(), d.slots), (Some("pipe"), 8));
}

/// A pipe 95 behind a metro 10 holds 10 messages in Pd: pd modes size its pool to the proven bound (above 8), hvcc
/// mode keeps hvcc's 8 slots (C3).
#[test]
fn pd_modes_size_a_pool_above_eight() {
    let pd = metro_pipe("10", "95");
    hvcc_capped(&pd, 2);
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let q = build(&pd, mode).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        let d = q
            .delays
            .iter()
            .find(|d| d.init_ms == 95.0)
            .expect("the pipe");
        assert!(
            d.bound >= 10 && d.bound <= PD_DELAY_SLOTS_MAX,
            "{:?}: {}",
            mode,
            d.bound
        );
        assert_eq!(d.slots, d.bound, "{:?}", mode);
        // the metro keeps hvcc's 8 slots: a pool never shrinks below 8
        assert!(q
            .delays
            .iter()
            .filter(|x| x.init_ms == 10.0)
            .all(|x| x.slots == 8));
        let n = 48000u64;
        assert!(q.max_in_use(48000.0, n) <= q.capacity, "{:?}", mode);
        let got = stamps(&q.run(48000.0, n), "p");
        // Pd: the k-th tick at 10 k ms comes out at 10 k + 95 ms
        let want: Vec<u32> = (0..)
            .map(|k| (95 + 10 * k) * 48)
            .take_while(|s| (*s as u64) < n)
            .collect();
        assert_eq!(got, want, "{:?}", mode);
    }
}

/// The phase split: the 1 ms creation period runs only while the pipe still has its creation delay 0; every later
/// pipe delay (<= 137.5 ms) is coupled to a period >= 250 ms. Bound = 1 (loadbang) + 1 (x0 window) + 1 (later).
#[test]
fn phase_split_bounds_fm2_shape() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let q = build(PHASE, mode).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        let d = q
            .delays
            .iter()
            .find(|d| d.init_ms == 0.0)
            .expect("the pipe");
        assert_eq!(d.bound, 3, "{:?}", mode);
        assert_eq!(d.slots, 8, "{:?}", mode);
        // no host Tempo: the pipe 0 passes each 1 ms tick on at once
        // (libpd mode runs whole 64-sample ticks; compare the first 470 samples)
        let got: Vec<u32> = stamps(&q.run(48000.0, 470), "p")
            .into_iter()
            .filter(|s| *s < 470)
            .collect();
        assert_eq!(
            got,
            (0..10).map(|k| k * 48).collect::<Vec<u32>>(),
            "{:?}",
            mode
        );
    }
}

/// No finite bound within the cap: hvcc mode keeps hvcc's 8 slots; pd modes give the delay the capped pool of their
/// cap (`delay-pool-cap`, sprayloops_cycle287_tests.rs).
#[test]
fn no_bound_is_capped_in_pd_modes() {
    // a pipe delay that grows without bound (a counter of the 1 ms metro's ticks) behind that metro
    let host = "#N canvas 0 0 300 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro 1;\n\
                #X obj 10 70 pipe 5;\n#X obj 10 100 print p;\n#X obj 90 70 f;\n#X obj 130 70 + 1;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 1 0 4 0;\n\
                #X connect 4 0 5 0;\n#X connect 5 0 4 1;\n#X connect 4 0 2 1;\n";
    // 1001 messages pending in the window of a pipe 1000 behind a metro 1: above the cap
    let wide = metro_pipe("1", "1000");
    for pd in [host.to_string(), wide] {
        hvcc_capped(&pd, 2);
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let q = build(&pd, mode).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
            let d = q
                .delays
                .iter()
                .find(|d| d.capped.is_some())
                .expect("the capped pipe");
            assert_eq!(d.slots, PD_DELAY_SLOTS_MAX, "{:?}", mode);
        }
    }
}

/// hvcc mode: every pool is 8 slots whatever the bound, so its layout is unchanged.
#[test]
fn hvcc_mode_keeps_eight_slots() {
    let q = build(&metro_pipe("10", "15"), CompatMode::Hvcc).expect("hvcc takes it");
    assert!(q.delays.iter().all(|d| d.slots == 8 && d.bound <= 8));
    assert_eq!(
        q.capacity as usize,
        8 * q.delays.len() + 1 + q.host_nodes as usize
    );
}

/// The window counts and the decided comparisons of pipebound.rs.
#[test]
fn window_counts_and_comparisons() {
    assert_eq!(pd_dispatches(0.0, 1.0, false), Some(1.0));
    assert_eq!(pd_dispatches(137.5, 250.0, false), Some(1.0));
    assert_eq!(pd_dispatches(250.0, 250.0, false), Some(2.0));
    assert_eq!(pd_dispatches(95.0, 10.0, false), Some(10.0));
    // the sample clock: (W r + 2) / (L r - 1) at r = 8
    assert_eq!(pd_dispatches(0.0, 1.0, true), Some(1.0));
    assert_eq!(pd_dispatches(95.0, 10.0, true), Some(10.0));
    assert_eq!(pd_dispatches(1.0, 0.1, true), None);
    assert_eq!(pd_dispatches(1.0, 0.0, false), None);
    let iv = |a: f64, b: f64| Iv::range(a, b);
    assert_eq!(
        cmp_iv(BinOp::Gte, &iv(250.0, 550.0), &Iv::k(0.0)),
        Some(Iv::k(1.0))
    );
    assert_eq!(
        cmp_iv(BinOp::Lt, &iv(250.0, 550.0), &Iv::k(0.0)),
        Some(Iv::k(0.0))
    );
    assert_eq!(
        cmp_iv(BinOp::Neq, &iv(250.0, 550.0), &Iv::k(0.0)),
        Some(Iv::k(1.0))
    );
    assert_eq!(cmp_iv(BinOp::Gte, &iv(-1.0, 1.0), &Iv::k(0.0)), None);
    assert_eq!(cmp_iv(BinOp::Gte, &Iv::TOP, &Iv::k(0.0)), None);
}
