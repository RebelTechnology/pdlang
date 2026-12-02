//! Cycle 124 (w1-pdsample, B115 part 2b-ii, the `sample-clock` deviation) delivered every pdlang-mode message at its
//! own sample. Cycle 129 (w1-hostclock, B122, operator decision K4) keeps that for host messages only: a host message
//! sent between process calls with `delay_ms` = k samples in ms lands at offset k of the next buffer, while what the
//! patch schedules itself (`del`, `metro`, `pipe`, `line`, the static schedule) runs at the start of the 64-sample
//! tick that holds its time, as in libpd mode, on the sample clock (`control::SClock`): no period drift, and `timer`
//! reads the object's own time. A node a host message's body schedules into the current tick runs at once; a host
//! `line~` ramp starts at its offset.
//! Each case renders a message-driven `sig~` (or `line~`) into `dac~`: the JIT's output against the queue's reference
//! machine (`QueuePlan::run_host_cell`, the `sig~` cell after each sample's deliveries) or Pd's `line~` model, and
//! against the sample the rule names. The static schedule (a plan with no queue) is checked against its rule directly.
use super::*;
use pdlang_control::control::{
    sclock_print_eps, sclock_rule, sclock_tick, sclock_timer_ms, sclock_units, sclock_us, PdLine,
};
use pdlang_front::pdparse::CompatMode;

type Ev = pdlang_control::control::HostEvent;

fn patch(pd: &str, mode: CompatMode) -> pdlang_front::pdparse::Patch {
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
    type SendFn = unsafe extern "C" fn(*mut u8, u32, f64, *const f32, i32) -> i32;
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = crate::lower::abi::test_proc::PlanarProc::get(&ee).unwrap();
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
    let q = pdlang_control::control::ControlPlan::build(&patch(pd, mode))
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

const PARTS: [usize; 4] = [256, 64, 37, 1];

/// JIT == reference (every bit, every host block size); returns the JIT's output.
fn check(pd: &str, mode: CompatMode, sr: f64, ev: &[Ev], node: usize) -> Vec<f32> {
    let (want, wrc) = reference(pd, mode, sr, ev, node);
    let mut first = None;
    for part in PARTS {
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

/// [`check`] in both pd modes; asserts pdlang mode's output is libpd mode's, bit for bit, and returns it.
fn check_both(pd: &str, sr: f64, ev: &[Ev], node: usize) -> Vec<f32> {
    let a = check(pd, CompatMode::Pdlang, sr, ev, node);
    let b = check(pd, CompatMode::Libpd, sr, ev, node);
    if let Some(i) = (0..a.len()).find(|i| a[*i].to_bits() != b[*i].to_bits()) {
        panic!("sr {}: sample {} pdlang {} libpd {}", sr, i, a[i], b[i]);
    }
    a
}

/// The samples at which `v` changes (and the new value).
fn changes(v: &[f32]) -> Vec<(usize, f32)> {
    (0..v.len())
        .filter(|i| v[*i].to_bits() != if *i == 0 { 0 } else { v[i - 1].to_bits() })
        .map(|i| (i, v[i]))
        .collect()
}

/// The start of the tick that holds clock time `s` (units) at `sr`: `(s >> (k + 6)) << 6`; cycle 135: on Pd's own
/// binary32 tick (`SClockTick::holding`).
fn tick(s: i64, sr: f64) -> usize {
    (sclock_tick(sr, sclock_rule()).holding(s) * 64) as usize
}

/// The clock units of a delay of `ms` (cycle 135: exact, no `sr`).
fn units(ms: f32, _sr: f64) -> i64 {
    sclock_units(ms.max(0.0), sclock_rule())
}

const HOST: &str =
    "#N canvas 0 0 100 100 10;\n#X obj 0 0 r host;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n\
#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";

fn send_to(name: &str, ms: f64, v: &[f32]) -> Ev {
    Ok((pdlang_control::control::hv_hash_str(name), ms, v.to_vec()))
}

fn send(ms: f64, v: f32) -> Ev {
    send_to("host", ms, &[v])
}

/// A host message stamped at offset k of a 256-sample buffer (`delay_ms = k * 1000 / sr`, sent after the buffer) takes
/// effect at offset k of the next buffer, sample 256 + k, at 48 and 44.1 kHz. libpd mode: at the tick start that
/// holds Pd time `A + k` (A = 256): 256 for k < 64, 320 for k = 64 and 100. With k = 0 the two modes agree.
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

/// `del 0.5` from loadbang (24 samples at 48 kHz, 22.05 at 44.1 kHz): both pd modes at tick start 0, the tick that
/// holds it (cycle 124's pdlang mode: its own sample).
#[test]
fn delay_at_its_tick_start() {
    for sr in [48000.0, 44100.0] {
        assert_eq!(tick(units(0.5, sr), sr), 0);
        let got = check_both(DEL, sr, &[Err(512)], 3);
        assert_eq!(changes(&got), vec![(0, 1.0)], "sr {}", sr);
    }
}

const METRO: &str = "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 metro 1.37;\n#X obj 0 0 f;\n\
#X obj 0 0 + 1;\n#X obj 0 0 sig~;\n#X obj 0 0 r host;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n#X connect 2 0 4 0;\n#X connect 5 0 4 0;\n#X connect 4 0 6 0;\n";

/// `metro 1.37` into a counter over 1100 periods: bang j is at clock time `j * units(1.37)` (65.76 samples at 48 kHz,
/// 60.417 at 44.1) and writes j at the start of the tick that holds it, as libpd mode does (same output, every bit).
/// No drift: the clock time stays within 0.01 sample of Pd's `j * 1.37 ms` (f64) over all 1100 periods.
#[test]
fn metro_at_its_tick_start_no_drift() {
    for sr in [48000.0, 44100.0] {
        let u = units(1.37, sr);
        let us = sclock_us(sr, sclock_rule());
        let periods = 1100i64;
        let n = ((periods * u) / us) as usize + 64;
        let got = check_both(METRO, sr, &[Err(n as u32)], 4);
        let mut want: Vec<(usize, f32)> = Vec::new();
        for (i, v) in (1..)
            .map(|j: i64| (tick(j * u, sr), j as f32))
            .take_while(|(i, _)| *i < n)
        {
            // two bangs in one tick (44.1 kHz: 60.417 < 64) show the last one only
            match want.last_mut() {
                Some(w) if w.0 == i => w.1 = v,
                _ => want.push((i, v)),
            }
        }
        assert!(want.len() as i64 >= 1000);
        // bang 0 writes 0 at sample 0 (no change from the initial 0)
        let ch = changes(&got);
        if let Some(i) = (0..want.len().min(ch.len())).find(|i| ch[*i] != want[*i]) {
            panic!(
                "sr {}: change {}: got {:?} want {:?}",
                sr, i, ch[i], want[i]
            );
        }
        assert_eq!(ch.len(), want.len(), "sr {}", sr);
        let one = us as f64;
        for j in 1..=periods {
            let pd = j as f64 * (1.37f32 as f64) * sr / 1000.0;
            let sc = (j * u) as f64 / one;
            assert!(
                (sc - pd).abs() < 0.01,
                "sr {} period {}: {} vs {}",
                sr,
                j,
                sc,
                pd
            );
        }
    }
}

const PIPE: &str = "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 3;\n#X obj 0 0 pipe 1.37;\n\
#X obj 0 0 sig~;\n#X obj 0 0 r host;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
#X connect 4 0 3 0;\n#X connect 3 0 5 0;\n";

/// `pipe 1.37` from loadbang: at tick 64 (65.76 samples) at 48 kHz, tick 0 (60.417) at 44.1 kHz, as libpd mode.
#[test]
fn pipe_at_its_tick_start() {
    for (sr, at) in [(48000.0, 64usize), (44100.0, 0)] {
        assert_eq!(tick(units(1.37, sr), sr), at);
        let got = check_both(PIPE, sr, &[Err(512)], 3);
        assert_eq!(changes(&got), vec![(at, 3.0)], "sr {}", sr);
    }
}

const LINE: &str = "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 10 \\, 20 7;\n\
#X obj 0 0 line 0 1.37;\n#X obj 0 0 sig~;\n#X obj 0 0 r host;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n\
#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 4 0 3 0;\n#X connect 3 0 5 0;\n";

/// The control `line` (`10, 20 7` with a 1.37 ms grain): every output at a tick start, as libpd mode (same values).
#[test]
fn line_at_its_tick_starts() {
    for sr in [48000.0, 44100.0] {
        let got = check_both(LINE, sr, &[Err(1024)], 3);
        let ch = changes(&got);
        assert!(ch.len() >= 3, "sr {}: {:?}", sr, ch);
        assert!(ch.iter().all(|(i, _)| i % 64 == 0), "sr {}: {:?}", sr, ch);
        assert_eq!(ch.last().map(|c| c.1), Some(20.0), "sr {}", sr);
    }
}

const TIMER: &str = "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X obj 0 0 del 1.37;\n\
#X obj 0 0 timer;\n#X obj 0 0 sig~;\n#X obj 0 0 r host;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 1 3 0;\n\
#X connect 1 0 2 0;\n#X connect 2 0 3 1;\n#X connect 3 0 4 0;\n#X connect 5 0 4 0;\n#X connect 4 0 6 0;\n";

/// `timer` reads the object's own time: loadbang resets it, `del 1.37` stops it. The del runs at the tick start that
/// holds it (64 at 48 kHz, 0 at 44.1), but the reading is the clock time elapsed, `units(1.37) / (per 2^24)` in f32
/// (1.37 within f32 rounding), not the tick start's 1.333 ms / 0 ms. Cycle 135: `units(1.37) / (14112 << 16)`.
#[test]
fn timer_reads_its_own_time() {
    for (sr, at) in [(48000.0, 64usize), (44100.0, 0)] {
        let got = check(TIMER, CompatMode::Pdlang, sr, &[Err(512)], 4);
        let want = sclock_timer_ms(units(1.37, sr), sclock_rule());
        assert_eq!(changes(&got), vec![(at, want)], "sr {}", sr);
        assert!((want - 1.37).abs() < 1e-5, "sr {}: {}", sr, want);
    }
}

const FIFO: &str = "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X obj 0 0 del 1;\n\
#X obj 0 0 del 1;\n#X msg 0 0 3;\n#X msg 0 0 5;\n#X obj 0 0 sig~;\n#X msg 0 0 2;\n#X obj 0 0 r host;\n#X obj 0 0 dac~;\n\
#X connect 0 0 1 0;\n#X connect 1 1 2 0;\n#X connect 1 0 3 0;\n#X connect 2 0 4 0;\n#X connect 3 0 5 0;\n\
#X connect 4 0 6 0;\n#X connect 5 0 6 0;\n#X connect 0 0 7 0;\n#X connect 7 0 6 0;\n#X connect 8 0 6 0;\n\
#X connect 6 0 9 0;\n";

/// Equal times run FIFO and the loadbang first: the loadbang's `2`, a host 7 sent before the first process (offset 0)
/// and the two `del 1` (48 samples, in tick 0) all run at tick start 0 in that order, so the cell shows 5 from 0, in
/// both pd modes (cycle 124's pdlang mode: 7 at 0, then 5 at 48).
#[test]
fn equal_time_fifo_loadbang_first() {
    let ev = vec![send(0.0, 7.0), Err(256)];
    let got = check_both(FIFO, 48000.0, &ev, 6);
    assert_eq!(changes(&got), vec![(0, 5.0)]);
}

const HOSTDEL: &str = "#N canvas 0 0 100 100 10;\n#X obj 0 0 r host;\n#X obj 0 0 del 0.2;\n#X msg 0 0 2;\n\
#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n#X obj 0 0 r late;\n#X obj 0 0 del 2;\n#X msg 0 0 3;\n#X obj 0 0 t b;\n\
#X obj 0 0 t b;\n#X connect 0 0 8 0;\n#X connect 8 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
#X connect 3 0 4 0;\n#X connect 5 0 9 0;\n#X connect 9 0 6 0;\n#X connect 6 0 7 0;\n#X connect 7 0 3 0;\n";

/// What a host message's body schedules: `del 0.2` (9.6 samples) from a host message at offset 10 (sample 266) has its
/// time 275.6 in the tick that started at 256, which has begun, so it runs at once (266); `del 2` (96 samples) from
/// sample 266 has 362, so it runs at the start of tick 320. Nothing else moves the cell.
#[test]
fn host_body_schedules_on_the_tick_rule() {
    let sr = 48000.0;
    let at = |k: f64| k * 1000.0 / sr;
    let ev = vec![
        Err(256),
        send_to("host", at(10.0), &[0.0]),
        send_to("late", at(10.0), &[0.0]),
        Err(256),
    ];
    let got = check(HOSTDEL, CompatMode::Pdlang, sr, &ev, 3);
    assert_eq!(changes(&got), vec![(266, 2.0), (320, 3.0)]);
    // with offset 0 both pd modes agree (256, then 256 + 96 = 352 -> tick 320)
    let ev0 = vec![
        Err(256),
        send_to("host", 0.0, &[0.0]),
        send_to("late", 0.0, &[0.0]),
        Err(256),
    ];
    let got = check_both(HOSTDEL, sr, &ev0, 3);
    assert_eq!(changes(&got), vec![(256, 2.0), (320, 3.0)]);
}

const HOSTMETRO: &str = "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 del 6.25;\n#X msg 0 0 1;\n\
#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n#X obj 0 0 r host;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
#X connect 3 0 4 0;\n#X connect 5 0 3 0;\n";

/// Order is always time order: `del 6.25` (300 samples, tick 256) behind a host message at offset 10 (sample 266,
/// earlier in time) waits for it, so the host 2 and then the del's 1 both run at 266 (cell 1). Without the host
/// message the del runs at 256.
#[test]
fn patch_node_waits_for_an_earlier_host_message() {
    let sr = 48000.0;
    let ev = vec![Err(256), send(10.0 * 1000.0 / sr, 2.0), Err(256)];
    let got = check(HOSTMETRO, CompatMode::Pdlang, sr, &ev, 3);
    assert_eq!(changes(&got), vec![(266, 1.0)]);
    let got = check_both(HOSTMETRO, sr, &[Err(512)], 3);
    assert_eq!(changes(&got), vec![(256, 1.0)]);
}

const STATIC: &str = "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 del 0.5;\n#X msg 0 0 1;\n\
#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n#X obj 0 0 del 1.37;\n#X msg 0 0 2;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 0 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 3 0;\n";

/// The static schedule (no queue: no host input): `del 0.5` -> 1 and `del 1.37` -> 2 from loadbang, on the sample
/// clock in pdlang mode, both pd modes at the tick starts that hold them (48 kHz: 0 and 64; 44.1 kHz: both at 0, so
/// one change, to 2). Cycle 124's pdlang mode used their own samples (24 / 65, 22 / 60).
#[test]
fn static_schedule_at_its_tick_start() {
    let cp = pdlang_control::control::ControlPlan::build(&patch(STATIC, CompatMode::Pdlang))
        .unwrap()
        .unwrap();
    assert!(cp.queue.is_none(), "the static schedule");
    assert!(cp.pd_ticks.as_ref().is_some_and(|t| t.sclock));
    let lp = pdlang_control::control::ControlPlan::build(&patch(STATIC, CompatMode::Libpd))
        .unwrap()
        .unwrap();
    assert!(lp.pd_ticks.as_ref().is_some_and(|t| !t.sclock));
    for (sr, want) in [
        (48000.0, vec![(0usize, 1.0f32), (64, 2.0)]),
        (44100.0, vec![(0, 2.0)]),
    ] {
        assert_eq!(tick(units(0.5, sr), sr), 0);
        for part in [256usize, 64, 37, 1] {
            for mode in [CompatMode::Pdlang, CompatMode::Libpd] {
                let (got, _) = jit(STATIC, mode, sr, &[Err(512)], part);
                assert_eq!(changes(&got), want, "{:?} sr {} part {}", mode, sr, part);
            }
        }
    }
}

const HOSTLINE: &str = "#N canvas 0 0 100 100 10;\n#X obj 0 0 r host;\n#X obj 0 0 line~;\n#X obj 0 0 dac~;\n\
#X obj 0 0 r hstop;\n#X msg 0 0 stop;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n\
#X connect 4 0 1 0;\n";

/// Pd's `line~` model driven at the given samples: `Ok((v, ms))` a `v ms` message, `Err(())` a stop; mid-tick ones
/// through cycle 129's [`PdLine::msg_mid`] / [`PdLine::stop_mid`] when `pdlang`.
type LineMsg = (usize, Result<(f32, f32), ()>);

fn line_model(n: usize, sr: f64, msgs: &[LineMsg], pdlang: bool) -> Vec<f32> {
    let mut l = PdLine::default();
    let mut o = Vec::new();
    for i in 0..n {
        for (at, m) in msgs {
            if *at == i {
                let mid = pdlang && i & 63 != 0;
                match (m, mid) {
                    (Ok((v, ms)), true) => l.msg_mid(*v, Some(*ms), sr, (i & 63) as u32),
                    (Ok((v, ms)), false) => l.msg(*v, Some(*ms), sr),
                    (Err(()), true) => l.stop_mid(),
                    (Err(()), false) => l.stop(),
                }
            }
        }
        o.push(l.sample(i as u32));
    }
    o
}

/// A host `line~` ramp starts at its offset: `1 10` at offset 10 of the buffer after 256 (sample 266) in pdlang mode
/// starts there from 0 and reaches 1 at the end of its 7th tick (Pd's `nticks` = 7 at 48 kHz), sample 704 (L = 448 -
/// 10 = 438 samples); libpd mode starts it at tick 256 (rule L). A stop at offset 20 of tick 512 holds the current
/// output. JIT == model bit for bit, every host block size; with offset 0 the modes agree.
#[test]
fn host_line_ramp_starts_at_its_offset() {
    let sr = 48000.0;
    let at = |k: f64| k * 1000.0 / sr;
    let ev = |k: f64| {
        vec![
            Err(256),
            send_to("host", at(k), &[1.0, 10.0]),
            Err(256),
            send_to("hstop", at(20.0), &[0.0]),
            Err(512),
        ]
    };
    for (mode, k) in [
        (CompatMode::Pdlang, 10.0),
        (CompatMode::Libpd, 10.0),
        (CompatMode::Pdlang, 0.0),
    ] {
        let pdl = mode == CompatMode::Pdlang;
        let start = if pdl { 256 + k as usize } else { 256 };
        let stop = if pdl { 532 } else { 512 };
        let want = line_model(1024, sr, &[(start, Ok((1.0, 10.0))), (stop, Err(()))], pdl);
        for part in PARTS {
            let (got, _) = jit(HOSTLINE, mode, sr, &ev(k), part);
            if let Some(i) = (0..want.len()).find(|i| got[*i].to_bits() != want[*i].to_bits()) {
                panic!(
                    "{:?} k {} part {}: sample {} jit {} model {}",
                    mode, k, part, i, got[i], want[i]
                );
            }
        }
        if pdl && k > 0.0 {
            // flat until 266, then a ramp of 1 / 438 per sample; the stop at 532 holds 266 / 438
            assert_eq!(want[265], 0.0);
            assert_eq!(want[266], 0.0);
            assert!((want[267] - 1.0 / 438.0).abs() < 1e-6, "{}", want[267]);
            assert!((want[531] - 265.0 / 438.0).abs() < 1e-4, "{}", want[531]);
            assert!(want[532..]
                .iter()
                .all(|x| x.to_bits() == want[532].to_bits()));
            assert!((want[532] - 266.0 / 438.0).abs() < 1e-4, "{}", want[532]);
        }
    }
    // the unstopped ramp ends at 704 exactly
    let want = line_model(1024, sr, &[(266, Ok((1.0, 10.0)))], true);
    assert!((want[703] - 437.0 / 438.0).abs() < 1e-4, "{}", want[703]);
    assert_eq!(want[704], 1.0);
    // both messages at offset 0: the two pd modes agree bit for bit
    let e = vec![
        Err(256),
        send_to("host", 0.0, &[1.0, 10.0]),
        Err(256),
        send_to("hstop", 0.0, &[0.0]),
        Err(512),
    ];
    let a = jit(HOSTLINE, CompatMode::Pdlang, sr, &e, 37).0;
    let b = jit(HOSTLINE, CompatMode::Libpd, sr, &e, 37).0;
    assert!(a.iter().zip(&b).all(|(x, y)| x.to_bits() == y.to_bits()));
}

thread_local! {
    static SENT: std::cell::RefCell<Vec<(u32, i32)>> = const { std::cell::RefCell::new(Vec::new()) };
}

extern "C" fn send_hook(_c: *mut u8, send: i32, ts: u32, _a: *const u8, _n: i32) {
    SENT.with(|s| s.borrow_mut().push((ts, send)));
}

/// The JIT's `pdlang_host_send` calls `(ts, descriptor index)` over `n` samples in host blocks of `part`.
fn jit_sends(pd: &str, mode: CompatMode, sr: f64, n: usize, part: usize) -> Vec<(u32, i32)> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch(pd, mode), None).expect("lowers");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    let f = m
        .get_function("pdlang_host_send")
        .expect("send hook import");
    ee.add_global_mapping(&f, send_hook as *const () as usize);
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = crate::lower::abi::test_proc::PlanarProc::get(&ee).unwrap();
    let sz = unsafe { size.call() } as usize;
    let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    let mut out = vec![0f32; 2 * part];
    SENT.with(|s| s.borrow_mut().clear());
    unsafe { init.call(cp, sr) };
    let mut left = n;
    while left > 0 {
        let c = left.min(part);
        unsafe { proc_.call(cp, out.as_mut_ptr(), c as i32) };
        left -= c;
    }
    SENT.with(|s| s.borrow().clone())
}

const HOSTOUT: &str = "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 del 0.5;\n#X msg 0 0 1;\n\
#X obj 0 0 s out @hv_param;\n#X obj 0 0 r host;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n\
#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n";

/// A host output's time (`pdlang_host_send`'s ts) is the node's own sample in both pd modes, as a `print` reports it
/// (rule P; Pd keeps a message's logical time): `del 0.5` -> 24 at 48 kHz, 22 at 44.1 kHz, though it is delivered at
/// tick start 0. JIT == reference machine.
#[test]
fn host_output_reports_its_own_time() {
    let h = pdlang_control::control::hv_hash_str("out");
    for (sr, want) in [(48000.0, 24u32), (44100.0, 22)] {
        for (mode, ts) in [(CompatMode::Pdlang, want), (CompatMode::Libpd, want)] {
            let q = pdlang_control::control::ControlPlan::build(&patch(HOSTOUT, mode))
                .unwrap()
                .unwrap()
                .queue
                .expect("a queue plan");
            let r: Vec<(u32, u32)> = q
                .run_host(sr, &[Err(256)])
                .0
                .into_iter()
                .filter_map(|(t, l, _)| {
                    l.strip_prefix(pdlang_control::control::HOST_SEND_LABEL)
                        .map(|x| (t, u32::from_str_radix(x, 16).unwrap()))
                })
                .collect();
            assert_eq!(r, vec![(ts, h)], "{:?} sr {}", mode, sr);
            // the JIT passes the index of the send's descriptor entry
            let by_hash = |c: Vec<(u32, i32)>| -> Vec<(u32, u32)> {
                c.into_iter()
                    .map(|(t, i)| (t, q.params[i as usize].hash))
                    .collect()
            };
            for part in PARTS {
                assert_eq!(
                    by_hash(jit_sends(HOSTOUT, mode, sr, 256, part)),
                    r,
                    "{:?} sr {} part {}",
                    mode,
                    sr,
                    part
                );
            }
        }
    }
}

#[test]
fn print_eps_is_rule_p() {
    // the slack a host message's due test uses (1/128 sample); cycle 135: of `us` units (48 kHz: 294 << 16)
    assert_eq!(sclock_us(48000.0, sclock_rule()), 294 << 16);
    assert_eq!(sclock_print_eps(294 << 16), (294 << 16) >> 7);
}
