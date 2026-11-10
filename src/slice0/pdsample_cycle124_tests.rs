//! Cycle 124 (w1-pdsample, B115 part 2b-ii, the `sample-clock` deviation): pdlang mode delivers every message at its
//! own sample. A host message sent between process calls with `delay_ms` = k samples in ms lands at offset k of the
//! next buffer; a `del 0.5` / `metro 1.37` the patch schedules itself takes effect at the sample its time falls in;
//! equal times run in FIFO order with the loadbang first. libpd mode keeps Pd's delivery at 64-sample tick starts.
//! Each case renders a message-driven `sig~` into `dac~`: the JIT's output against the queue's reference machine
//! (`QueuePlan::run_host_cell`, the `sig~` cell after each sample's deliveries) and against the sample the rule names.
//! The static schedule (a plan with no queue) is checked against its rule directly (it has no reference machine).
use super::*;
use crate::control::{sclock_per, sclock_print_eps, sclock_rule, sclock_units};
use crate::pdparse::CompatMode;

type Ev = crate::control::HostEvent;

fn patch(pd: &str, mode: CompatMode) -> crate::pdparse::Patch {
    let mut p = pdparse::parse_patch(pd).expect("parses");
    p.compat = mode;
    p
}

/// dac~ channel 0 of `pd` in `mode` at `sr`, driven by `ev` (`Err(n)`: process n samples in host blocks of `part`;
/// `Ok`: `pdlang_send_message`), and the send results.
fn jit(pd: &str, mode: CompatMode, sr: f64, ev: &[Ev], part: usize) -> (Vec<f32>, Vec<i32>) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch(pd, mode), None).expect("lowers");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    type ProcFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);
    type SendFn = unsafe extern "C" fn(*mut u8, u32, f64, *const f32, i32) -> i32;
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.unwrap();
    let sendf = unsafe { ee.get_function::<SendFn>("pdlang_send_message") }.ok();
    let sz = unsafe { size.call() } as usize;
    let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    let mut out = vec![0f32; 2 * part];
    let mut l = Vec::new();
    let mut rcs = Vec::new();
    unsafe { init.call(cp, sr) };
    for e in ev {
        match e {
            Ok((h, ms, f)) => {
                let s = sendf.as_ref().expect("pdlang_send_message");
                rcs.push(unsafe { s.call(cp, *h, *ms, f.as_ptr(), f.len() as i32) })
            }
            Err(n) => {
                let mut left = *n as usize;
                while left > 0 {
                    let c = left.min(part);
                    unsafe { proc_.call(cp, out.as_mut_ptr(), c as i32) };
                    l.extend_from_slice(&out[..c]);
                    left -= c;
                }
            }
        }
    }
    (l, rcs)
}

/// The reference machine's trace of the `sig~` at user node `node`.
fn reference(pd: &str, mode: CompatMode, sr: f64, ev: &[Ev], node: usize) -> (Vec<f32>, Vec<i32>) {
    let q = crate::control::ControlPlan::build(&patch(pd, mode))
        .unwrap()
        .unwrap()
        .queue
        .expect("a queue plan");
    assert!(q.pd);
    assert_eq!(q.sclock, mode == CompatMode::Pdlang);
    let c = q
        .sig_cells
        .iter()
        .find(|(n, _)| *n == node)
        .map(|(_, c)| *c)
        .expect("a queue-driven sig~");
    q.run_host_cell(sr, ev, c)
}

/// JIT == reference (every bit, every host block size); returns the JIT's output.
fn check(pd: &str, mode: CompatMode, sr: f64, ev: &[Ev], node: usize) -> Vec<f32> {
    let (want, wrc) = reference(pd, mode, sr, ev, node);
    let mut first = None;
    for part in [256usize, 64, 37, 1] {
        let (got, rc) = jit(pd, mode, sr, ev, part);
        assert_eq!(rc, wrc, "{:?} part {}", mode, part);
        assert_eq!(got.len(), want.len());
        if let Some(i) = (0..got.len()).find(|i| got[*i].to_bits() != want[*i].to_bits()) {
            panic!(
                "{:?} sr {} part {}: sample {} jit {} ref {}",
                mode, sr, part, i, got[i], want[i]
            );
        }
        first.get_or_insert(got);
    }
    first.unwrap()
}

/// The samples at which `v` changes (and the new value).
fn changes(v: &[f32]) -> Vec<(usize, f32)> {
    (0..v.len())
        .filter(|i| v[*i].to_bits() != if *i == 0 { 0 } else { v[i - 1].to_bits() })
        .map(|i| (i, v[i]))
        .collect()
}

/// The sample a clock time `s` (units) is delivered at: `(s + eps) >> k`.
fn smp(s: i64) -> usize {
    ((s + sclock_print_eps(sclock_rule())) >> sclock_rule().frac_bits) as usize
}

/// The clock units of a delay of `ms` at `sr`.
fn units(ms: f32, sr: f64) -> i64 {
    sclock_units(ms.max(0.0) * sclock_per(sr), sclock_rule())
}

const HOST: &str =
    "#N canvas 0 0 100 100 10;\n#X obj 0 0 r host;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n\
#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";

fn send(ms: f64, v: f32) -> Ev {
    Ok((crate::control::hv_hash_str("host"), ms, vec![v]))
}

/// A host message stamped at offset k of a 256-sample buffer (`delay_ms = k * 1000 / sr`, sent after the buffer) takes
/// effect at offset k of the next buffer, sample 256 + k, at 48 and 44.1 kHz. libpd mode: at the tick start that
/// holds Pd time `A + k` (A = 256): 256 for k < 64, 320 for k = 64 and 100.
#[test]
fn host_message_at_its_offset_in_the_next_buffer() {
    for sr in [48000.0, 44100.0] {
        for k in [0usize, 1, 63, 64, 100] {
            let ms = k as f64 * 1000.0 / sr;
            let ev = vec![Err(256), send(ms, 1.0), Err(256)];
            let got = check(HOST, CompatMode::Pdlang, sr, &ev, 1);
            assert_eq!(
                changes(&got),
                vec![(256 + k, 1.0)],
                "pdlang sr {} k {}",
                sr,
                k
            );
            let got = check(HOST, CompatMode::Libpd, sr, &ev, 1);
            let tick = if k < 64 { 256 } else { 320 };
            assert_eq!(changes(&got), vec![(tick, 1.0)], "libpd sr {} k {}", sr, k);
        }
    }
}

/// Two messages in one buffer at offsets 10 and 200 (in send order 200 then 10): each at its own sample, in time
/// order.
#[test]
fn host_messages_at_two_offsets() {
    let sr = 48000.0;
    let at = |k: f64| k * 1000.0 / sr;
    let ev = vec![
        Err(256),
        send(at(200.0), 2.0),
        send(at(10.0), 1.0),
        Err(512),
    ];
    let got = check(HOST, CompatMode::Pdlang, sr, &ev, 1);
    assert_eq!(changes(&got), vec![(266, 1.0), (456, 2.0)]);
}

const DEL: &str = "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 del 0.5;\n#X msg 0 0 1;\n\
#X obj 0 0 sig~;\n#X obj 0 0 r host;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
#X connect 4 0 3 0;\n#X connect 3 0 5 0;\n";

/// `del 0.5` from loadbang: pdlang mode at its own sample (24 at 48 kHz, 22.05 -> 22 at 44.1 kHz), libpd mode at
/// tick start 0 (the tick that holds it).
#[test]
fn delay_at_its_own_sample() {
    for (sr, want) in [(48000.0, 24usize), (44100.0, 22)] {
        let ev = vec![Err(512)];
        let got = check(DEL, CompatMode::Pdlang, sr, &ev, 3);
        assert_eq!(smp(units(0.5, sr)), want);
        assert_eq!(changes(&got), vec![(want, 1.0)], "pdlang sr {}", sr);
        let got = check(DEL, CompatMode::Libpd, sr, &ev, 3);
        assert_eq!(changes(&got), vec![(0, 1.0)], "libpd sr {}", sr);
    }
}

const METRO: &str = "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 metro 1.37;\n#X obj 0 0 f;\n\
#X obj 0 0 + 1;\n#X obj 0 0 sig~;\n#X obj 0 0 r host;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n#X connect 2 0 4 0;\n#X connect 5 0 4 0;\n#X connect 4 0 6 0;\n";

/// `metro 1.37` into a counter: bang j is at clock time `j * units(1.37)` (65.76 samples at 48 kHz, 60.417 at 44.1)
/// and writes j at that time's sample, so the changes are at `smp(j * u)`, not on tick starts. libpd mode: every change
/// is on a tick start.
#[test]
fn metro_at_its_own_sample() {
    for sr in [48000.0, 44100.0] {
        let n = 4800usize;
        let ev = vec![Err(n as u32)];
        let got = check(METRO, CompatMode::Pdlang, sr, &ev, 4);
        let u = units(1.37, sr);
        let want: Vec<(usize, f32)> = (1..)
            .map(|j: i64| (smp(j * u), j as f32))
            .take_while(|(i, _)| *i < n)
            .collect();
        // bang 0 writes 0 at sample 0 (no change from the initial 0)
        assert_eq!(changes(&got), want, "pdlang sr {}", sr);
        assert!(want.iter().any(|(i, _)| i % 64 != 0));
        let got = check(METRO, CompatMode::Libpd, sr, &ev, 4);
        assert!(
            changes(&got).iter().all(|(i, _)| i % 64 == 0),
            "libpd sr {}",
            sr
        );
    }
}

const FIFO: &str = "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X obj 0 0 del 1;\n\
#X obj 0 0 del 1;\n#X msg 0 0 3;\n#X msg 0 0 5;\n#X obj 0 0 sig~;\n#X msg 0 0 2;\n#X obj 0 0 r host;\n#X obj 0 0 dac~;\n\
#X connect 0 0 1 0;\n#X connect 1 1 2 0;\n#X connect 1 0 3 0;\n#X connect 2 0 4 0;\n#X connect 3 0 5 0;\n\
#X connect 4 0 6 0;\n#X connect 5 0 6 0;\n#X connect 0 0 7 0;\n#X connect 7 0 6 0;\n#X connect 8 0 6 0;\n\
#X connect 6 0 9 0;\n";

/// Equal times run FIFO and the loadbang first: loadbang's `t b b` sets `del 1` -> 3 (right outlet) before `del 1` -> 5
/// (left), both at sample 48, so the cell shows 5 from 48. The loadbang's `2` and a host 7 sent before the first
/// process (time 0, after the loadbang node) both run at sample 0: the cell shows 7 at 0.
#[test]
fn equal_time_fifo_loadbang_first() {
    let ev = vec![send(0.0, 7.0), Err(256)];
    let got = check(FIFO, CompatMode::Pdlang, 48000.0, &ev, 6);
    assert_eq!(changes(&got), vec![(0, 7.0), (48, 5.0)]);
    // libpd mode: all four in tick 0 (the dels' 48 < 64), in the same order, so the cell shows 5 from 0
    let got = check(FIFO, CompatMode::Libpd, 48000.0, &ev, 6);
    assert_eq!(changes(&got), vec![(0, 5.0)]);
}

const STATIC: &str = "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 del 0.5;\n#X msg 0 0 1;\n\
#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n#X obj 0 0 del 1.37;\n#X msg 0 0 2;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 0 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 3 0;\n";

/// The static schedule (no queue: no host input): `del 0.5` -> 1 and `del 1.37` -> 2 from loadbang. pdlang mode at
/// each one's own sample (48 kHz: 24 and 65.76 -> 65; 44.1 kHz: 22 and 60.417 -> 60), libpd mode at the tick starts
/// that hold them (48 kHz: 0 and 64; 44.1 kHz: both at 0, so one change, to 2).
#[test]
fn static_schedule_at_its_own_sample() {
    let cp = crate::control::ControlPlan::build(&patch(STATIC, CompatMode::Pdlang))
        .unwrap()
        .unwrap();
    assert!(cp.queue.is_none(), "the static schedule");
    assert!(cp.pd_ticks.as_ref().is_some_and(|t| t.sclock));
    let lp = crate::control::ControlPlan::build(&patch(STATIC, CompatMode::Libpd))
        .unwrap()
        .unwrap();
    assert!(lp.pd_ticks.as_ref().is_some_and(|t| !t.sclock));
    for (sr, a, b, lib) in [
        (48000.0, 24usize, 65usize, vec![(0usize, 1.0f32), (64, 2.0)]),
        (44100.0, 22, 60, vec![(0, 2.0)]),
    ] {
        assert_eq!(smp(units(0.5, sr)), a);
        assert_eq!(smp(units(1.37, sr)), b);
        for part in [256usize, 37, 1] {
            let (got, _) = jit(STATIC, CompatMode::Pdlang, sr, &[Err(512)], part);
            assert_eq!(
                changes(&got),
                vec![(a, 1.0), (b, 2.0)],
                "pdlang sr {} part {}",
                sr,
                part
            );
            let (got, _) = jit(STATIC, CompatMode::Libpd, sr, &[Err(512)], part);
            assert_eq!(changes(&got), lib, "libpd sr {} part {}", sr, part);
        }
    }
}
