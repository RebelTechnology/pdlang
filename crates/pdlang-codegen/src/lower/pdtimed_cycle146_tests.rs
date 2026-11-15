//! Cycle 146 (w1-timedtick, D2 / G6, judge 145, K4): the timed plan's delivery sample. A patch whose control goes
//! through the timed plan (here: an idle `snapshot~` on the `sig~`, `control::timed::has_sigctl`) delivers each event
//! in libpd and pdlang mode at the start of the 64-sample tick that holds its Pd time (Pd's tick rule,
//! `m_sched.c` `sched_tick`), and in hvcc mode at hvcc's own sample `(u32)(ms * sr / 1000)`, mid-tick.
//! `del 2 / 4 / 6` into `sig~` at 48 kHz: hvcc 96 / 192 / 288, the pd modes 64 / 192 / 256; at 44.1 kHz hvcc
//! 88 / 176 / 264, the pd modes 64 / 128 / 256. Every host buffer size gives the same output. Declared from
//! `rt.rs` (lower.rs is not this task's).
use super::super::*;
use pdlang_front::pdparse::CompatMode;

/// loadbang -> t b b b -> del 2 / 4 / 6 -> [0.25( / [0.5( / [1( -> sig~ -> dac~, plus an idle snapshot~ on the sig~
/// (harness/evidence/exprleg-cycle145/probes/pexl145h_snaponly with two more delays).
const PD: &str = "#N canvas 0 0 450 300 12;
#X obj 20 20 loadbang;
#X obj 20 50 t b b b;
#X obj 20 80 del 2;
#X obj 100 80 del 4;
#X obj 180 80 del 6;
#X msg 20 110 0.25;
#X msg 100 110 0.5;
#X msg 180 110 1;
#X obj 20 140 sig~;
#X obj 20 170 dac~;
#X obj 120 200 snapshot~;
#X connect 0 0 1 0;
#X connect 1 0 2 0;
#X connect 1 1 3 0;
#X connect 1 2 4 0;
#X connect 2 0 5 0;
#X connect 3 0 6 0;
#X connect 4 0 7 0;
#X connect 5 0 8 0;
#X connect 6 0 8 0;
#X connect 7 0 8 0;
#X connect 8 0 9 0;
#X connect 8 0 9 1;
#X connect 8 0 10 0;
";

fn patch(mode: CompatMode) -> pdlang_front::pdparse::Patch {
    let mut p = pdparse::parse_patch(PD).expect("parses");
    p.compat = mode;
    p
}

/// dac~ channel 0 of [`PD`] in `mode` at `sr`: `total` samples in host buffers of `part`.
fn render(mode: CompatMode, sr: f64, total: usize, part: usize) -> Vec<f32> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch(mode), None).expect("lowers");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    if let Some(f) = m.get_function("pdlang_host_print") {
        extern "C" fn quiet(_: *mut u8, _: *const u8, _: u32, _: *const u8, _: i32) {}
        ee.add_global_mapping(&f, quiet as *const () as usize);
    }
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
    let mut l = Vec::new();
    unsafe { init.call(cp, sr) };
    let mut left = total;
    while left > 0 {
        let c = left.min(part);
        unsafe { proc_.call(cp, out.as_mut_ptr(), c as i32) };
        l.extend_from_slice(&out[..c]);
        left -= c;
    }
    l
}

/// Every sample where the output changes, with its new value.
fn steps(v: &[f32]) -> Vec<(usize, f32)> {
    let mut prev = 0.0f32;
    let mut s = Vec::new();
    for (i, x) in v.iter().enumerate() {
        if x.to_bits() != prev.to_bits() {
            s.push((i, *x));
            prev = *x;
        }
    }
    s
}

#[test]
fn the_probe_takes_the_timed_plan_in_every_mode() {
    for mode in [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang] {
        let cp = pdlang_control::control::ControlPlan::build(&patch(mode))
            .expect("plans")
            .expect("a control plan");
        assert!(cp.timed.is_some(), "{:?}: the timed plan", mode);
    }
}

#[test]
fn pd_modes_deliver_timed_events_at_their_tick_start_hvcc_at_its_sample() {
    let cases: [(CompatMode, f64, [usize; 3]); 6] = [
        (CompatMode::Hvcc, 48000.0, [96, 192, 288]),
        (CompatMode::Libpd, 48000.0, [64, 192, 256]),
        (CompatMode::Pdlang, 48000.0, [64, 192, 256]),
        (CompatMode::Hvcc, 44100.0, [88, 176, 264]),
        (CompatMode::Libpd, 44100.0, [64, 128, 256]),
        (CompatMode::Pdlang, 44100.0, [64, 128, 256]),
    ];
    for (mode, sr, at) in cases {
        let want = vec![(at[0], 0.25f32), (at[1], 0.5), (at[2], 1.0)];
        for part in [64usize, 37, 1, 512] {
            let v = render(mode, sr, 1024, part);
            assert_eq!(
                steps(&v),
                want,
                "{:?} at {} Hz, host buffers of {}",
                mode,
                sr,
                part
            );
        }
    }
}
