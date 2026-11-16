//! Cycle 117 (w2-pdmetro, D2): Pd's `metro` (`x_time.c:141-215`) and `timer` (`:350-405`) under `-fcompat=libpd` /
//! `pdlang`, against the reference machine (`QMachine`, pd variant) and the timed plan. hvcc mode is pinned to hvcc's
//! `libs/pd/metro.pd` rule. The renders against libpd are in `35ea9b65:harness/evidence/pdmetro-cycle117/RESULTS.md`.

use super::*;
use crate::pdparse::{parse_patch, CompatMode};

fn plan(pd: &str, compat: CompatMode) -> ControlPlan {
    let mut p = parse_patch(pd).expect("parses");
    p.compat = compat;
    ControlPlan::build(&p).expect("lowers").expect("engaged")
}

fn queue(pd: &str, compat: CompatMode) -> QueuePlan {
    plan(pd, compat).queue.expect("a run-time queue plan")
}

/// The reported samples of the prints labelled `label`.
fn stamps(tr: &[(u32, String, Vec<TVal>)], label: &str) -> Vec<u32> {
    tr.iter()
        .filter(|(_, l, _)| l == label)
        .map(|(t, _, _)| *t)
        .collect()
}

/// Pd's bang times of a metro of period `ms` (after `metro_ft1`) from loadbang, below `upto` ms, as reported samples.
fn metro_stamps(ms: f32, upto_ms: f64, sr: f64) -> Vec<u32> {
    let mut out = Vec::new();
    let mut s = 0.0f64;
    while s < upto_ms * PD_UNITS_PER_MS {
        out.push(pd_print_ts(s, sr));
        s = pd_time(s, pd_metro_period(ms));
    }
    out
}

/// Cycle 123: pdlang mode's bang times of the same metro on the sample clock (`SClock`): sums of the period's clock
/// units, each reported as its sample with rule P's slack.
fn sclock_stamps(ms: f32, upto_ms: f64, sr: f64) -> Vec<u32> {
    let c = sclock_rule();
    // Cycle 135: the clock counts 2^-16 of Pd's unit; a sample is `us` units.
    let u = sclock_units(pd_ms(pd_metro_period(ms)), c);
    let us = sclock_us(sr, c);
    let end = (upto_ms * sr / 1000.0) as i64 * us;
    let mut out = Vec::new();
    let mut s = 0i64;
    while s < end {
        out.push(sclock_sample(s, us));
        s += u;
    }
    out
}

fn one_metro(arg: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 10;\n#X obj 30 30 loadbang;\n#X obj 30 60 metro{arg};\n#X obj 30 90 print m;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
    )
}

#[test]
fn metro_ft1_rule() {
    assert_eq!(pd_metro_period(0.0), 1.0);
    assert_eq!(pd_metro_period(-0.0), 1.0);
    assert_eq!(pd_metro_period(-3.0), 1.0);
    assert_eq!(pd_metro_period(0.37), 0.37);
    assert_eq!(pd_metro_period(1000.0), 1000.0);
    assert!(pd_metro_period(f32::NAN).is_nan());
}

#[test]
fn timer_value_is_ms_of_logical_time() {
    assert_eq!(pd_timer_value(0.0, 0.0), 0.0);
    assert_eq!(pd_timer_value(pd_time(0.0, 3.0), 0.0), 3.0);
    let s = pd_time(pd_time(0.0, 10.3), 0.77);
    let n = pd_time(pd_time(s, 2.5), 0.1);
    assert_eq!(pd_timer_value(n, s), 2.6);
    assert_eq!(pd_timer_value(0.0, pd_time(0.0, 1.3)), -1.3);
}

/// No argument and a period <= 0 run every 1 ms in Pd (hvcc: 1000 ms, one sample), at 48 and 44.1 kHz.
#[test]
fn pd_metro_period_rule_on_the_queue() {
    for (arg, ms) in [
        ("", 0.0f32),
        (" 0", 0.0),
        (" -5", -5.0),
        (" 0.37", 0.37),
        (" 7.01", 7.01),
    ] {
        for sr in [48000.0, 44100.0] {
            for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
                let q = queue(&one_metro(arg), mode);
                let n = (0.05 * sr) as u64; // 50 ms
                let got = stamps(&q.run(sr, n), "m");
                let pd_want = metro_stamps(ms, 60.0, sr);
                // Cycle 123 (sample clock, a listed move): pdlang mode's bang times, each within a sample of Pd's.
                let want = if mode == CompatMode::Pdlang {
                    let w = sclock_stamps(ms, 60.0, sr);
                    for (a, b) in w.iter().zip(&pd_want) {
                        assert!(a.abs_diff(*b) <= 1, "metro{arg} at {sr}: {a} vs Pd {b}");
                    }
                    w
                } else {
                    pd_want
                };
                // The run delivers the bangs of every tick it starts: at least those before its last tick.
                let full = want.iter().filter(|t| u64::from(**t) + 64 < n).count();
                assert!(
                    got.len() >= full && full > 2,
                    "metro{arg} at {sr}: {} < {full}",
                    got.len()
                );
                assert_eq!(got[..], want[..got.len()], "metro{arg} at {sr} in {mode:?}");
            }
        }
    }
}

/// hvcc mode keeps hvcc's metro.pd: no argument = 1000 ms, 0 = one sample.
#[test]
fn hvcc_metro_rule_pinned() {
    let q = queue(&one_metro(""), CompatMode::Hvcc);
    assert_eq!(stamps(&q.run(48000.0, 96000), "m"), vec![0, 48000]);
    let q = queue(&one_metro(" 0"), CompatMode::Hvcc);
    assert_eq!(stamps(&q.run(48000.0, 4), "m"), vec![0, 1, 2, 3]);
}

/// `metro_tick` outputs before it re-arms, so a period sent from the metro's own output applies at once; a `stop`
/// from its own output stops it (`x_hit`).
const RETIME: &str = "#N canvas 0 0 450 300 10;\n#X obj 30 30 loadbang;\n#X obj 30 60 metro 20;\n\
#X obj 30 90 t b b;\n#X obj 90 120 f;\n#X obj 130 120 + 1;\n#X obj 90 150 * 3.7;\n#X obj 30 200 print a;\n\
#X obj 250 30 loadbang;\n#X obj 250 60 metro 7.01;\n#X obj 250 90 t b b;\n#X obj 300 120 f;\n#X obj 340 120 + 1;\n\
#X obj 300 150 sel 3;\n#X msg 300 180 stop;\n#X obj 250 220 print b;\n\
#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 6 0;\n#X connect 2 1 3 0;\n#X connect 3 0 4 0;\n\
#X connect 4 0 3 1;\n#X connect 3 0 5 0;\n#X connect 5 0 1 1;\n#X connect 7 0 8 0;\n#X connect 8 0 9 0;\n\
#X connect 9 0 14 0;\n#X connect 9 1 10 0;\n#X connect 10 0 11 0;\n#X connect 11 0 10 1;\n#X connect 10 0 12 0;\n\
#X connect 12 0 13 0;\n#X connect 13 0 8 0;\n";

#[test]
fn pd_metro_own_output_retimes_and_stops() {
    let sr = 48000.0;
    let tr = queue(RETIME, CompatMode::Libpd).run(sr, 4800);
    // a: bang k sets the period to k * 3.7 (0 -> 1 ms) before the re-arm.
    let mut want = Vec::new();
    let mut s = 0.0f64;
    for k in 0..6 {
        want.push(pd_print_ts(s, sr));
        s = pd_time(s, pd_metro_period(k as f32 * 3.7f32));
    }
    assert_eq!(&stamps(&tr, "a")[..6], &want[..]);
    // b: the 4th bang (count 3) stops it: exactly 4 bangs.
    let mut want = Vec::new();
    let mut s = 0.0f64;
    for _ in 0..4 {
        want.push(pd_print_ts(s, sr));
        s = pd_time(s, 7.01);
    }
    assert_eq!(stamps(&tr, "b"), want);
}

/// hvcc mode keeps hvcc's order (re-armed before the output): the retimed period applies one bang later.
#[test]
fn hvcc_metro_retime_pinned() {
    let tr = queue(RETIME, CompatMode::Hvcc).run(48000.0, 4800);
    // bang 0 at 0 re-arms with 20 ms (960 samples); its output then sets period 0 (one sample).
    assert_eq!(&stamps(&tr, "a")[..3], &[0, 960, 961]);
}

/// The timed path's timer reads Pd's logical times (rule X), not the delivery sample.
#[test]
fn pd_timer_on_the_timed_path() {
    let pd = "#N canvas 0 0 450 300 10;\n#X obj 30 30 loadbang;\n#X obj 30 60 t b b;\n#X obj 30 100 del 10.3;\n\
#X obj 30 170 timer;\n#X obj 30 200 print t;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 3 0;\n\
#X connect 2 0 3 1;\n#X connect 3 0 4 0;\n";
    for (mode, want) in [
        (CompatMode::Libpd, 10.3f32),
        (CompatMode::Pdlang, 10.3),
        // hvcc: (float) 494 truncated samples / (sr / 1000).
        (CompatMode::Hvcc, 494.0f32 / 48.0f32),
    ] {
        let mut p = parse_patch(pd).expect("parses");
        p.compat = mode;
        let t = ControlPlan::build_mode(&p, true)
            .expect("lowers")
            .expect("engaged")
            .timed
            .expect("a timed plan");
        let tr = t.trace_at(48000.0, 48000);
        assert_eq!(tr.len(), 1, "{mode:?}");
        match &tr[0].2[..] {
            [TVal::F(v)] => assert_eq!(*v, want, "{mode:?}"),
            x => panic!("{x:?}"),
        }
    }
}

/// The queue's timer (`QE::PdTimer`, `QStmt::PdTimerSet`) reads Pd's logical time of the dispatched node, not the
/// tick-start delivery sample: a 7.01 ms metro measures 7.01 every period; a timer reset at 1.3 ms and read by a
/// 0.37 ms metro gives `k * 0.37 - 1.3` in Pd's double arithmetic.
#[test]
fn pd_timer_on_the_queue() {
    let pd = "#N canvas 0 0 450 300 10;\n#X obj 30 30 loadbang;\n#X obj 30 60 metro 7.01;\n#X obj 30 90 t b b;\n\
#X obj 30 130 timer;\n#X obj 30 160 print p;\n#X obj 250 30 loadbang;\n#X obj 250 60 metro 0.37;\n\
#X obj 250 130 timer;\n#X obj 250 160 print q;\n#X obj 400 60 del 1.3;\n\
#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 1 3 1;\n#X connect 3 0 4 0;\n\
#X connect 5 0 6 0;\n#X connect 6 0 7 1;\n#X connect 7 0 8 0;\n#X connect 5 0 9 0;\n#X connect 9 0 7 0;\n";
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let tr = queue(pd, mode).run(48000.0, 4800);
        let vals = |label: &str| -> Vec<f32> {
            tr.iter()
                .filter(|(_, l, _)| l == label)
                .map(|(_, _, v)| match &v[..] {
                    [TVal::F(x)] => *x,
                    x => panic!("{x:?}"),
                })
                .collect()
        };
        let p = vals("p");
        assert!(p.len() >= 10, "{mode:?}");
        assert_eq!(p[0], 0.0);
        let q = vals("q");
        if mode == CompatMode::Pdlang {
            // Cycle 123 (sample clock, a listed move): `(float)(cur - start) / (per * 2^k)` on the clock units, within
            // 1 ulp of f32 of Pd's double readings. Cycle 135: `(float)(cur - start) / (float)(14112 << k)`.
            let ulp1 = |a: f32, b: f32| (a - b).abs() <= b.abs().max(1.0) * f32::EPSILON;
            let c = sclock_rule();
            let unit = sclock_ms_unit(c) as f32;
            let u = |ms: f32| sclock_units(ms, c);
            let (mut s, mut prev, mut spd, mut ppd) = (0i64, 0i64, 0.0f64, 0.0f64);
            for (k, v) in p.iter().enumerate().skip(1) {
                s += u(7.01);
                spd = pd_time(spd, 7.01);
                assert_eq!(*v, (s - prev) as f32 / unit, "p[{k}]");
                assert!(ulp1(*v, pd_timer_value(spd, ppd)), "p[{k}] {v}");
                prev = s;
                ppd = spd;
            }
            let (start, spd0) = (u(1.3), pd_time(0.0, 1.3));
            let (mut s, mut spd) = (0i64, 0.0f64);
            for (k, v) in q.iter().enumerate() {
                let w = (s - if s < start { 0 } else { start }) as f32 / unit;
                assert_eq!(*v, w, "q[{k}]");
                let wpd = pd_timer_value(spd, if spd < spd0 { 0.0 } else { spd0 });
                assert!(ulp1(*v, wpd), "q[{k}] {v} vs {wpd}");
                s += u(0.37);
                spd = pd_time(spd, 0.37);
            }
            continue;
        }
        let (mut s, mut prev) = (0.0f64, 0.0f64);
        for (k, v) in p.iter().enumerate().skip(1) {
            s = pd_time(s, 7.01);
            assert_eq!(*v, pd_timer_value(s, prev), "p[{k}] {mode:?}");
            prev = s;
        }
        let start = pd_time(0.0, 1.3);
        let mut s = 0.0f64;
        let mut want = Vec::new();
        for _ in 0..q.len() {
            want.push(pd_timer_value(s, if s < start { 0.0 } else { start }));
            s = pd_time(s, 0.37);
        }
        assert_eq!(q, want, "{mode:?}");
        assert_eq!(q[1], 0.37);
    }
    // hvcc mode keeps timer.pd's block-time arithmetic: the 7.01 ms metro's second reading is 336 / 48 = 7.
    let tr = queue(pd, CompatMode::Hvcc).run(48000.0, 4800);
    let p: Vec<_> = tr
        .iter()
        .filter(|(_, l, _)| l == "p")
        .map(|x| x.2.clone())
        .collect();
    assert_eq!(p[1], vec![TVal::F(7.0)]);
}
