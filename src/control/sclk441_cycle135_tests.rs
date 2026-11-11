//! Cycle 135 (w2-sclk441, operator decision K4): pdlang mode's sample clock follows Pd's tick rule at every rate. What
//! the patch schedules itself runs at the start of the 64-sample tick that holds its Pd time, and two Pd times that
//! are equal stay equal (FIFO), as in libpd mode. Pd's clock (`m_sched.c`) is exact: 14112 units per ms in double, a
//! tick `64 * 14112000 / sr` units. Cycles 123-134 counted 2^-24 samples from the f32 `ms * ((float)sr / 1000)`,
//! inexact at 44.1 kHz: a metro whose bang lands on a tick start ran a tick early, and FascinationMachineII's
//! `del 0.75` / `metro 1` tie at 8 ms ran in the wrong order (harness/evidence/sclk441-cycle135/RESULTS.md).
//!
//! Only interfaces that predate cycle 135 are used here (the reference machine `QueuePlan::run_cell`, the JIT of the
//! ctx module, and the Pd-time functions of rule T), so the same file runs on the old code.

use crate::control::*;
use crate::pdparse::{parse_patch, CompatMode};

const RATES: [f64; 5] = [22050.0, 44100.0, 48000.0, 88200.0, 96000.0];

fn patch(pd: &str, mode: CompatMode) -> crate::pdparse::Patch {
    let mut p = parse_patch(pd).expect("parses");
    p.compat = mode;
    p
}

fn queue(pd: &str, mode: CompatMode) -> QueuePlan {
    let q = ControlPlan::build(&patch(pd, mode))
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a run-time queue plan");
    assert!(q.pd);
    assert_eq!(q.sclock, mode == CompatMode::Pdlang);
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

/// The tick-start sample of each Pd time in `times` (increasing), by Pd's own accumulation `A += TPT` in f64 (rule T,
/// as [`pd_effect`], in one pass).
fn pd_ticks(times: &[f64], sr: f64) -> Vec<u32> {
    let tpt = pd_tpt(sr);
    let (mut a, mut k) = (tpt, 0u32);
    times
        .iter()
        .map(|s| {
            while *s >= a {
                a += tpt;
                k += 1;
            }
            k * 64
        })
        .collect()
}

/// Per sample, the counter value a cell shows when bang j (j = 0, 1, ...) writes j at sample `at[j]`.
fn counter_trace(at: &[u32], n: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; n];
    let mut j = 0usize;
    let mut v = 0.0f32;
    for (i, o) in out.iter_mut().enumerate() {
        while j < at.len() && at[j] as usize <= i {
            v = j as f32;
            j += 1;
        }
        *o = v;
    }
    out
}

fn first_diff(v: &[f32], w: &[f32]) -> Option<(usize, f32, f32)> {
    v.iter()
        .zip(w)
        .enumerate()
        .find(|(_, (a, b))| a.to_bits() != b.to_bits())
        .map(|(i, (a, b))| (i, *a, *b))
}

/// A counter (`[f]` x `[+ 1]`) bumped by `metro MS` from loadbang into `sig~` (node 4).
const METRO: &str = "#N canvas 0 0 600 400 12;\n#X obj 30 30 loadbang;\n#X obj 30 60 metro MS;\n#X obj 30 90 f;\n\
#X obj 30 120 + 1;\n#X obj 30 150 sig~;\n#X obj 30 180 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n#X connect 2 0 4 0;\n#X connect 4 0 5 0;\n#X connect 4 0 5 1;\n";

/// Periods whose bangs land on an exact multiple of 64 samples at 44.1 kHz (k * ms * 44.1 = 64 m: every 2560th, 640th,
/// 256th, 128th, 64th, 32nd, 16th bang; Pd's binary32 tick ends a hair before it), plus two that never do.
const PERIODS: [f32; 9] = [0.75, 1.0, 2.5, 5.0, 10.0, 20.0, 40.0, 1.37, 7.25];

/// At most this many samples per run (keeps the debug-build test short); at least 1000 periods.
const CAP: f64 = 400_000.0;

/// `metro MS` on the reference machine: bang j at Pd time `j * 14112 * ms` (f64, exact) runs at the start of the
/// tick that holds it, at every rate, over thousands of periods (no drift), including the bangs on a tick start.
#[test]
fn sclk441_metro_follows_pd_tick_rule() {
    for sr in RATES {
        for ms in PERIODS {
            let per = ms as f64 * sr / 1000.0;
            let periods = ((CAP / per) as usize).clamp(1000, 3000);
            let n = (periods as f64 * per) as usize + 64;
            let mut times = Vec::new();
            let mut s = 0.0f64;
            while s < ((n + 128) as f64 / sr * 1000.0) * PD_UNITS_PER_MS {
                times.push(s);
                s = pd_time(s, pd_metro_period(ms));
            }
            let want = counter_trace(&pd_ticks(&times, sr), n);
            for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
                let q = queue(&METRO.replace("MS", &ms.to_string()), mode);
                let (got, _) = q.run_cell(sr, n as u64, sig_cell(&q, 4));
                if let Some((i, a, b)) = first_diff(&got, &want) {
                    panic!(
                        "{mode:?} metro {ms} @{sr}: sample {i} (tick {}) got {a} want {b}",
                        i / 64
                    );
                }
            }
        }
    }
    // A case the old clock got wrong: at 44.1 kHz bang 64 of `metro 10` is at 640 ms = 9031680 units, a hair after
    // the start of tick 441 (Pd's binary32 tick: 441 * 20479.9996), so Pd runs it there.
    let s = (0..64).fold(0.0, |s, _| pd_time(s, 10.0));
    assert_eq!(s, 9031680.0);
    assert_eq!(pd_effect(s, 44100.0), 441 * 64);
}

/// FascinationMachineII's tie (phoreo.pd): `metro M` restarts `del D` (a bang into its left inlet), and the del
/// re-arms itself through `[t b b]` and bumps a counter into `sig~` (node 6). Every M / D-th del time equals a metro
/// time; Pd runs the metro first (it was set earlier), which restarts the del, so the del does not fire at the tie.
/// pdlang mode must count the same fires at the same samples as libpd mode.
fn tie_patch(metro: f32, del: f32) -> String {
    format!(
        "#N canvas 0 0 600 400 12;\n#X obj 30 30 loadbang;\n#X obj 30 60 metro {metro};\n#X obj 30 90 del {del};\n\
         #X obj 30 120 t b b;\n#X obj 30 150 f;\n#X obj 90 150 + 1;\n#X obj 30 180 sig~;\n#X obj 30 210 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 1 4 0;\n#X connect 3 0 2 0;\n\
         #X connect 4 0 5 0;\n#X connect 5 0 4 1;\n#X connect 4 0 6 0;\n#X connect 6 0 7 0;\n#X connect 6 0 7 1;\n"
    )
}

const TIES: [(f32, f32); 4] = [(3.0, 0.75), (1.0, 0.25), (5.0, 1.25), (8.0, 0.5)];

/// Two metros from loadbang write 1 (`metro A`) and 2 (`metro B`) into one `sig~` (node 5). At a common time `T` Pd runs
/// them FIFO: B (set at `T - B`, earlier) then A, so the tick shows A's 1 (no later message in that tick: both periods
/// exceed the 2.9 ms tick of 22.05 kHz). The old clock put A a few units before B at 44.1 kHz for these pairs
/// (`harness/evidence/sclk441-cycle135/tie_pairs.py`).
fn two_metro_patch(a: f32, b: f32) -> String {
    format!(
        "#N canvas 0 0 600 400 12;\n#X obj 30 30 loadbang;\n#X obj 30 60 metro {a};\n#X obj 130 60 metro {b};\n\
         #X msg 30 90 1;\n#X msg 130 90 2;\n#X obj 30 120 sig~;\n#X obj 30 150 dac~;\n#X connect 0 0 1 0;\n\
         #X connect 0 0 2 0;\n#X connect 1 0 3 0;\n#X connect 2 0 4 0;\n#X connect 3 0 5 0;\n#X connect 4 0 5 0;\n\
         #X connect 5 0 6 0;\n#X connect 5 0 6 1;\n"
    )
}

const PAIRS: [(f32, f32); 5] = [(3.0, 4.0), (3.0, 7.5), (4.0, 10.0), (6.0, 8.0), (7.0, 10.0)];

#[test]
fn sclk441_two_metro_tie_as_libpd() {
    for sr in RATES {
        for (a, b) in PAIRS {
            let pd = two_metro_patch(a, b);
            let n = ((3000.0 * a as f64 * sr / 1000.0) as usize).min(CAP as usize);
            let ql = queue(&pd, CompatMode::Libpd);
            let (want, _) = ql.run_cell(sr, n as u64, sig_cell(&ql, 5));
            let qp = queue(&pd, CompatMode::Pdlang);
            let (got, _) = qp.run_cell(sr, n as u64, sig_cell(&qp, 5));
            if let Some((i, x, y)) = first_diff(&got, &want) {
                panic!(
                    "metro {a} / metro {b} @{sr}: sample {i} (tick {}) pdlang {x} libpd {y}",
                    i / 64
                );
            }
        }
    }
}

#[test]
fn sclk441_del_metro_tie_as_libpd() {
    for sr in RATES {
        for (m, d) in TIES {
            let pd = tie_patch(m, d);
            let n = ((2000.0 * m as f64 * sr / 1000.0) as usize).min(CAP as usize);
            let ql = queue(&pd, CompatMode::Libpd);
            let (want, _) = ql.run_cell(sr, n as u64, sig_cell(&ql, 6));
            // Pd's count: D-spaced fires between metro bangs, none at a tie (m / d - 1 per period).
            let per = (m / d) as f64 - 1.0;
            let periods = n as f64 / (m as f64 * sr / 1000.0);
            assert!(
                want[n - 1] as f64 > 0.9 * per * (periods - 1.0),
                "libpd count {}",
                want[n - 1]
            );
            let qp = queue(&pd, CompatMode::Pdlang);
            let (got, _) = qp.run_cell(sr, n as u64, sig_cell(&qp, 6));
            if let Some((i, a, b)) = first_diff(&got, &want) {
                panic!(
                    "metro {m} / del {d} @{sr}: sample {i} (tick {}) pdlang {a} libpd {b}",
                    i / 64
                );
            }
        }
    }
}

/// dac~ channel 0 of the JIT'd ctx module of `pd` in `mode` at `sr` over `n` samples, in host blocks of `part`.
fn jit(pd: &str, mode: CompatMode, sr: f64, n: usize, part: usize) -> Vec<f32> {
    use inkwell::context::Context;
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = crate::slice0::build_ctx_module_from_graph_seeded(&ctx, "t", &patch(pd, mode), None)
        .expect("lowers");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    type ProcFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.unwrap();
    let sz = unsafe { size.call() } as usize;
    let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    let mut out = vec![0f32; 2 * part];
    let mut l = Vec::with_capacity(n);
    unsafe { init.call(cp, sr) };
    let mut left = n;
    while left > 0 {
        let c = left.min(part);
        unsafe { proc_.call(cp, out.as_mut_ptr(), c as i32) };
        l.extend_from_slice(&out[..c]);
        left -= c;
    }
    l
}

/// The IR: pdlang mode's JIT output equals libpd mode's (and the reference machine's), bit for bit, at every rate,
/// for the metros that land on tick starts at 44.1 kHz and for the ties above; host blocks of 256 and 37 samples.
#[test]
fn sclk441_ir_as_libpd() {
    let cases: Vec<(String, usize, f32)> = [1.0f32, 10.0, 0.75]
        .iter()
        .map(|ms| (METRO.replace("MS", &ms.to_string()), 4usize, *ms * 1000.0))
        .chain(
            TIES.iter()
                .map(|(m, d)| (tie_patch(*m, *d), 6usize, *m * 700.0)),
        )
        .chain(
            PAIRS
                .iter()
                .map(|(a, b)| (two_metro_patch(*a, *b), 5usize, *a * 1000.0)),
        )
        .collect();
    for sr in RATES {
        for (pd, node, len_ms) in &cases {
            let n = ((*len_ms as f64 * sr / 1000.0) as usize).min(CAP as usize);
            let ql = queue(pd, CompatMode::Libpd);
            let (want, _) = ql.run_cell(sr, n as u64, sig_cell(&ql, *node));
            for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
                let qp = queue(pd, mode);
                let (r, _) = qp.run_cell(sr, n as u64, sig_cell(&qp, *node));
                assert_eq!(
                    first_diff(&r, &want),
                    None,
                    "{mode:?} reference @{sr}: {pd}"
                );
                for part in [256usize, 37] {
                    let got = jit(pd, mode, sr, n, part);
                    if let Some((i, a, b)) = first_diff(&got, &want) {
                        panic!(
                            "{mode:?} JIT @{sr} part {part}: sample {i} got {a} libpd {b}: {pd}"
                        );
                    }
                }
            }
        }
    }
}
