//! Cycle 106 (w1-qticks, B105 step 3 part 2; docs/DESIGN-pd-ticks.md section 3 item 2, "Step 2 as built"): Pd's
//! 64-sample message tick on the RUN-TIME QUEUE under `-fcompat=libpd`. The queue's reference machine (`QMachine`, pd
//! variant: Pd time `s` per node, `(s, insertion)` order, delivery only at tick starts) against the effect samples
//! that cycle 105's reference functions predict (`pd_time` chains for rule X, `pd_effect` for rule T). The renders
//! are in `35ea9b65:harness/evidence/pdqticks-cycle106/RESULTS.md`.

use super::*;
use crate::pdparse::{parse_patch, CompatMode};

fn queue(pd: &str, compat: CompatMode) -> QueuePlan {
    let mut p = parse_patch(pd).expect("parses");
    p.compat = compat;
    let q = ControlPlan::build(&p)
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a run-time queue plan");
    assert_eq!(q.pd, compat == CompatMode::Libpd);
    q
}

/// The state cell of the message-driven `sig~` at user node `node`.
fn sig_cell(q: &QueuePlan, node: usize) -> u32 {
    q.sig_cells
        .iter()
        .find(|(n, _)| *n == node)
        .map(|(_, c)| *c)
        .expect("a queue-driven sig~")
}

/// The expected per-sample value of a cell written by `events` (Pd time, value; in set order) at `sr`, starting
/// from `init`: at each sample the value of the LAST event whose effect sample (`pd_effect`) is at or before it
/// (rule O: every message of a tick runs before its first sample, so the cell shows the last one).
fn expect(events: &[(f64, f32)], sr: f64, n: usize, init: f32) -> Vec<f32> {
    let eff: Vec<(u32, f32)> = events
        .iter()
        .map(|(s, v)| (pd_effect(*s, sr), *v))
        .collect();
    (0..n as u32)
        .map(|i| {
            eff.iter()
                .rev()
                .find(|(e, _)| *e <= i)
                .map(|(_, v)| *v)
                .unwrap_or(init)
        })
        .collect()
}

/// A counter (`[f]` x `[+ 1]`) bumped by a re-arming clock of `ms` from loadbang: bang k (k = 0, 1, ...) is at Pd
/// time `s_k = pd_time(s_(k-1), ms)` (rule X: re-armed from its own exact time, never truncated) and writes k.
fn clock_events(ms: f32, upto: f64) -> Vec<(f64, f32)> {
    let mut out = Vec::new();
    let (mut s, mut k) = (0.0f64, 0.0f32);
    while s < upto {
        out.push((s, k));
        s = pd_time(s, ms);
        k += 1.0;
    }
    out
}

/// The first sample at which `v` differs from `w`, for a readable failure.
fn first_diff(v: &[f32], w: &[f32]) -> Option<(usize, f32, f32)> {
    v.iter()
        .zip(w)
        .enumerate()
        .find(|(_, (a, b))| a.to_bits() != b.to_bits())
        .map(|(i, (a, b))| (i, *a, *b))
}

const METRO: &str = "#N canvas 0 0 600 400 12;\n#X obj 30 30 loadbang;\n#X obj 30 60 metro MS;\n#X obj 30 90 f;\n\
#X obj 30 120 + 1;\n#X obj 30 150 sig~;\n#X obj 30 180 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n#X connect 2 0 4 0;\n#X connect 4 0 5 0;\n#X connect 4 0 5 1;\n";

fn metro_case(ms: &str, msf: f32, sr: f64, n: usize) {
    let q = queue(&METRO.replace("MS", ms), CompatMode::Libpd);
    let c = sig_cell(&q, 4);
    let (got, _) = q.run_cell(sr, n as u64, c);
    let units = n as f64 / sr * 1000.0 * PD_UNITS_PER_MS + 2.0 * pd_tpt(sr);
    let want = expect(&clock_events(msf, units), sr, n, 0.0);
    assert_eq!(first_diff(&got, &want), None, "metro {} @{}", ms, sr);
    // Every change is on a tick start (rule T).
    for i in 1..n {
        if got[i].to_bits() != got[i - 1].to_bits() {
            assert_eq!(i % 64, 0, "metro {} @{}: a change at sample {}", ms, sr, i);
        }
    }
}

#[test]
fn pdqticks_cycle106_t04_metro7() {
    // t04: metro 7 @48k, 20 blocks of 480 (the host block plays no part in the model: delivery is per tick).
    metro_case("7", 7.0, 48000.0, 9600);
    // and at 44.1 kHz, a long run (TPT is not a whole number of samples' worth of Pd time there).
    metro_case("7", 7.0, 44100.0, 44100);
}

#[test]
fn pdqticks_cycle106_t20_metro7_01() {
    // t20: metro 7.01 @48k (150 blocks of 480): hvcc's truncated re-arm drifts; Pd's exact time does not.
    metro_case("7.01", 7.01, 48000.0, 72000);
}

#[test]
fn pdqticks_cycle106_hvcc_mode_unchanged() {
    // The same plan in hvcc mode keeps hvcc's per-sample delivery: metro 7 @48k changes at 336 k exactly.
    let q = queue(&METRO.replace("MS", "7"), CompatMode::Hvcc);
    let c = sig_cell(&q, 4);
    let (got, _) = q.run_cell(48000.0, 3400, c);
    for (i, v) in got.iter().enumerate() {
        assert_eq!(*v, (i / 336) as f32, "hvcc sample {}", i);
    }
}

const PIPE: &str = "#N canvas 0 0 600 400 12;\n#X obj 30 30 loadbang;\n#X msg 30 60 V;\n#X obj 30 90 pipe MS;\n\
#X obj 30 120 sig~;\n#X obj 30 150 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
#X connect 3 0 4 0;\n#X connect 3 0 4 1;\n";

#[test]
fn pdqticks_cycle106_pipe() {
    // t05 (pipe 10, 1) and f02 (pipe 12.7, 0.5): the queue's pipe at its Pd time, delivered at the tick start.
    for (ms, msf, v, sr, want) in [
        ("10", 10.0f32, 1.0f32, 48000.0, 448u32),
        ("12.7", 12.7, 0.5, 48000.0, 576),
        ("12.7", 12.7, 0.5, 32000.0, 384),
    ] {
        let q = queue(
            &PIPE.replace("MS", ms).replace(" V;", &format!(" {};", v)),
            CompatMode::Libpd,
        );
        let c = sig_cell(&q, 3);
        let ev = [(pd_time(0.0, msf), v)];
        assert_eq!(pd_effect(ev[0].0, sr), want, "pipe {} @{}", ms, sr);
        let (got, _) = q.run_cell(sr, 1600, c);
        assert_eq!(
            first_diff(&got, &expect(&ev, sr, 1600, 0.0)),
            None,
            "pipe {} @{}",
            ms,
            sr
        );
    }
}

#[test]
fn pdqticks_cycle106_t06_two_in_one_tick() {
    // t06's shape on the queue: `pipe 10` -> 1 and `pipe 10.4` -> 2 both fall in tick 7 (Pd times 141120 and
    // 146764.8, both < A_8 = 150528 @48k): both run at sample 448, in time order, so the cell shows 2 from there on
    // and is never 1 (rule O). (t06 itself, two `del`s, is on the static schedule: step 1.)
    let pd = "#N canvas 0 0 600 400 12;\n#X obj 30 30 loadbang;\n#X msg 30 60 1;\n#X obj 30 90 pipe 10;\n\
#X msg 130 60 2;\n#X obj 130 90 pipe 10.4;\n#X obj 30 150 sig~;\n#X obj 30 180 dac~;\n#X connect 0 0 1 0;\n\
#X connect 1 0 2 0;\n#X connect 2 0 5 0;\n#X connect 0 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n\
#X connect 5 0 6 0;\n#X connect 5 0 6 1;\n";
    let q = queue(pd, CompatMode::Libpd);
    let c = sig_cell(&q, 5);
    let (got, _) = q.run_cell(48000.0, 1920, c);
    let ev = [(pd_time(0.0, 10.0), 1.0), (pd_time(0.0, 10.4), 2.0)];
    assert_eq!(pd_effect(ev[0].0, 48000.0), 448);
    assert_eq!(pd_effect(ev[1].0, 48000.0), 448);
    assert_eq!(first_diff(&got, &expect(&ev, 48000.0, 1920, 0.0)), None);
    assert!(got.iter().all(|v| *v != 1.0));
}

#[test]
fn pdqticks_cycle106_del_set_in_delivery() {
    // A `del 3.3` set from inside each `metro 5` delivery, chained into a `del 0`, bumping a counter into a sig~:
    // metro bang k at m_k (re-armed from its own exact time), the del at pd_time(m_k, 3.3) -- from the metro node's
    // exact Pd time, not from the tick start (rule X) -- and the `del 0` at that same time, set inside the del's
    // delivery and run in the same tick (the run loop re-scans after each pop). Value k from the k-th del 0.
    let pd = "#N canvas 0 0 600 400 12;\n#X obj 30 30 loadbang;\n#X obj 30 60 metro 5;\n#X obj 30 90 del 3.3;\n\
#X obj 30 120 del 0;\n#X obj 30 150 f;\n#X obj 30 180 + 1;\n#X obj 30 210 sig~;\n#X obj 30 240 dac~;\n\
#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n\
#X connect 5 0 4 1;\n#X connect 4 0 6 0;\n#X connect 6 0 7 0;\n#X connect 6 0 7 1;\n";
    for sr in [48000.0, 44100.0, 32000.0] {
        let q = queue(pd, CompatMode::Libpd);
        let c = sig_cell(&q, 6);
        let n = 20000usize;
        let (got, _) = q.run_cell(sr, n as u64, c);
        let units = n as f64 / sr * 1000.0 * PD_UNITS_PER_MS + 2.0 * pd_tpt(sr);
        let ev: Vec<(f64, f32)> = clock_events(5.0, units)
            .into_iter()
            .map(|(m, k)| (pd_time(pd_time(m, 3.3), 0.0), k))
            .collect();
        assert_eq!(
            first_diff(&got, &expect(&ev, sr, n, 0.0)),
            None,
            "metro 5 -> del 3.3 -> del 0 @{}",
            sr
        );
        // The del's time is NOT the tick start's: at 48k, metro bang 1 (s = 70560, tick 3) sets the del at
        // 70560 + 46569.6 = 117129.6 (tick 6, sample 384); from the tick start (A_3 = 56448) it would be tick 5.
        if sr == 48000.0 {
            assert_eq!(pd_effect(pd_time(pd_time(0.0, 5.0), 3.3), sr), 384);
            assert_eq!(got[383], 0.0);
            assert_eq!(got[384], 1.0);
        }
    }
}

#[test]
fn pdqticks_cycle106_prints_at_tick_start() {
    // Cycle 109 (rule P): a print is still DELIVERED at its tick start (only those with effect < 4800 run), but its
    // ts is Pd's logical time `s` (pd_print_ts): 336 k for `metro 7` at 48 kHz, not the tick start.
    let pd = "#N canvas 0 0 600 400 12;\n#X obj 30 30 loadbang;\n#X obj 30 60 metro 7;\n#X obj 30 90 print tick;\n\
#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    let mut p = parse_patch(pd).expect("parses");
    p.compat = CompatMode::Libpd;
    if let Some(q) = ControlPlan::build(&p).ok().flatten().and_then(|c| c.queue) {
        let (_, pr) = q.run_cell(48000.0, 4800, 0);
        assert!(!pr.is_empty());
        let want: Vec<u32> = clock_events(7.0, 4800.0 / 48.0 * PD_UNITS_PER_MS)
            .iter()
            .filter(|(s, _)| pd_effect(*s, 48000.0) < 4800)
            .map(|(s, _)| pd_print_ts(*s, 48000.0))
            .collect();
        let got: Vec<u32> = pr.iter().map(|(t, _, _)| *t).collect();
        assert_eq!(got, want);
        assert_eq!(&got[..3], &[0, 336, 672]);
    }
}
