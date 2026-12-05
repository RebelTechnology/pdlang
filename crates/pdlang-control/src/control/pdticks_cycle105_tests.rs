//! Cycle 105 (w2-ticks1, B105 step 3 part 1; docs/DESIGN-pd-ticks.md sections 1, 3 item 1 and 4): Pd's
//! 64-sample message tick on the static schedule under `-fcompat=libpd`. The reference functions `pd_tpt`,
//! `pd_time`, `pd_effect` against the measured table of section 1 and Pd's own `SYSTIMEPERTICK`
//! (`crates/pdlang-control/testdata/pdticks-cycle105/tpt.txt`, the output of cycle 104's `tpt.c`), and the plan's pd
//! order. The renders are in `35ea9b65:harness/evidence/pdticks-cycle105/RESULTS.md`.

use super::*;
use crate::pdparse::{parse_patch, CompatMode};

fn plan(pd: &str, compat: CompatMode) -> ControlPlan {
    let mut p = parse_patch(pd).expect("parses");
    p.compat = compat;
    ControlPlan::build(&p).expect("lowers").expect("engaged")
}

/// One `del <ms>` from loadbang: the effect sample at `sr` (rules X + T).
fn one(ms: f32, sr: f64) -> u32 {
    pd_effect(pd_time(0.0, ms), sr)
}

#[test]
fn pdticks_cycle105_section1_table() {
    // t01: del 10 @48k -> 448, @44.1k -> 384.
    assert_eq!(one(10.0, 48000.0), 448);
    assert_eq!(one(10.0, 44100.0), 384);
    // t02: del 1 -> 0; t03: del 10.3 -> 448.
    assert_eq!(one(1.0, 48000.0), 0);
    assert_eq!(one(10.3, 48000.0), 448);
    // t17: del 16 on the grid @48k stays (the f32 tick is short).
    assert_eq!(one(16.0, 48000.0), 768);
    // t22: del 16 on the grid @32k / 16k / 8k runs one tick early (the f32 tick is long).
    assert_eq!(one(16.0, 32000.0), 448);
    assert_eq!(one(16.0, 16000.0), 192);
    assert_eq!(one(16.0, 8000.0), 64);
    // f03 (cycle 105 probe): del 640 @44.1k is exactly tick 441 (28224 samples); the f32 tick is short, so it stays.
    assert_eq!(one(640.0, 44100.0), 28224);
    // t12 / t14 are t01's time (one del 10 each). t05 (pipe 10) is too, but pipe is on the run-time queue
    // (path 3), which keeps hvcc's rule this cycle.
    // The root (loadbang, s = 0) is in tick 0.
    assert_eq!(pd_effect(0.0, 48000.0), 0);
}

#[test]
fn pdticks_cycle105_tpt_matches_pd() {
    // Pd's own values, printed with %.17g (round-trips binary64): exact equality.
    let txt = include_str!("../../../../crates/pdlang-control/testdata/pdticks-cycle105/tpt.txt");
    let mut n = 0;
    for line in txt.lines() {
        let sr: f64 = line
            .strip_prefix("sr=")
            .and_then(|r| r.split_whitespace().next())
            .expect("sr=")
            .parse()
            .expect("sr");
        let tpt: f64 = line
            .split("TPT=")
            .nth(1)
            .and_then(|r| r.split_whitespace().next())
            .expect("TPT=")
            .parse()
            .expect("tpt");
        assert_eq!(pd_tpt(sr).to_bits(), tpt.to_bits(), "sr {}", sr);
        n += 1;
    }
    assert_eq!(n, 12);
}

#[test]
fn pdticks_cycle105_metro_chain_accumulates_exactly() {
    // Rule X: re-arming adds 14112 * ms in f64 from the clock's own time (t20's metro 7.01, by hand).
    let m = 7.01f32;
    let mut s = 0.0;
    for k in 1..=300u32 {
        s = pd_time(s, m);
        let real = k as f64 * m as f64 * 48.0;
        // away from a boundary the effect is floor(real / 64) * 64
        let e = pd_effect(s, 48000.0);
        if (real / 64.0).fract() > 1e-6 && (real / 64.0).fract() < 1.0 - 1e-6 {
            assert_eq!(e, (real / 64.0).floor() as u32 * 64, "bang {}", k);
        }
    }
}

#[test]
fn pdticks_cycle105_plan_orders_by_pd_time() {
    // t21: del 10.31 -> 1, del 10.30 -> 2 (hvcc: both at sample 494, FIFO, final 2; Pd: 10.30 first, final 1).
    let pd =
        include_str!("../../../../crates/pdlang-control/testdata/pdticks-cycle104/probes/t21_sig_sametrunc.pd");
    let h = plan(pd, CompatMode::Hvcc);
    assert!(h.pd_ticks.is_none(), "hvcc mode keeps the cycle-35 table");
    let (ts, ord) = h.order_at(48000.0);
    assert_eq!(ts, vec![494, 494]);
    let p = plan(pd, CompatMode::Libpd);
    let t = p.pd_ticks.as_ref().expect("pd mode table");
    assert_eq!(t.ord.len(), 2);
    assert!(t.s[0] < t.s[1]);
    let first = &p.dispatches[t.ord[0]];
    let second = &p.dispatches[t.ord[1]];
    assert_eq!(first.ms, 10.30f32);
    assert_eq!(second.ms, 10.31f32);
    assert_eq!(hvcc_first(&h, &ord), 10.31f32);
    for s in &t.s {
        assert_eq!(pd_effect(*s, 48000.0), 448);
    }
    // Everything but the table is the hvcc plan.
    assert_eq!(p.dispatches, h.dispatches);
    assert_eq!(p.root_ops, h.root_ops);
}

fn hvcc_first(h: &ControlPlan, ord: &[usize]) -> f32 {
    h.dispatches[ord[0]].ms
}

#[test]
fn pdticks_cycle105_chain_and_ties_follow_set_order() {
    // A del chain (each child at parent s + 14112 ms) and two zero delays set by one propagation.
    let pd = "#N canvas 0 0 100 100 10;\n\
              #X obj 10 10 loadbang;\n\
              #X obj 10 30 t b b;\n\
              #X obj 10 50 del 5;\n\
              #X obj 10 70 del 5;\n\
              #X msg 10 90 1;\n\
              #X obj 90 50 del 10;\n\
              #X msg 90 90 2;\n\
              #X obj 10 120 sig~;\n\
              #X obj 10 150 dac~;\n\
              #X connect 0 0 1 0;\n\
              #X connect 1 0 2 0;\n\
              #X connect 2 0 3 0;\n\
              #X connect 3 0 4 0;\n\
              #X connect 1 1 5 0;\n\
              #X connect 5 0 6 0;\n\
              #X connect 4 0 7 0;\n\
              #X connect 6 0 7 0;\n\
              #X connect 7 0 8 0;\n";
    let p = plan(pd, CompatMode::Libpd);
    let t = p.pd_ticks.as_ref().expect("pd table");
    assert_eq!(t.s.len(), 3);
    // del 10 (set first: t b b fires right to left) and the chain's second del 5 have the same s.
    assert_eq!(t.s[1], t.s[2]);
    let d1 = &p.dispatches[t.ord[1]];
    let d2 = &p.dispatches[t.ord[2]];
    // set order: the root-set del 10 before the del 5 set by the first del 5's dispatch.
    assert_eq!((d1.ms, d1.parent), (10.0, None));
    assert_eq!(d2.ms, 5.0);
    assert!(d2.parent.is_some());
    assert_eq!(pd_effect(t.s[0], 48000.0), 192);
    assert_eq!(pd_effect(t.s[2], 48000.0), 448);
}
