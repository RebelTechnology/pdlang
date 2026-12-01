//! A unit patch called with any `n` (`lower/unit.rs` `emit_tick_loop`, [`super::Stage`]): without `adc~` the calls of
//! any lengths render the 64-frame host's samples bit for bit; with `adc~` a run of calls whose lengths are multiples of
//! 64 keeps the zero-latency render, and from the first call of another length on the output is that render 64 frames
//! late. A call of 0 changes nothing. Both pd modes. The suite's rows at other host blocks: `tests/cases/hostblock.mk`.
use super::super::*;
use inkwell::targets::{InitializationConfig, Target};
use inkwell::OptimizationLevel;
use pdlang_front::pdparse::CompatMode;

const MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// Frames each render covers.
const FRAMES: usize = 2048;

/// `osc~ 440 -> rfft~ -> rifft~ -> *~ 1/64 -> dac~` left, the bare `osc~` right: a level-0 unit pair.
const FFT: &str = "#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 440;\n#X obj 10 40 rfft~;\n#X obj 10 70 rifft~;\n\
#X obj 10 100 *~ 0.015625;\n#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 2 1;\n\
#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 0 0 4 1;\n";

/// `phasor~ 330 -> pd r (block~ 256 4: inlet~ -> *~ 0.25 -> outlet~) -> dac~`: a region whose period is a tick and
/// whose window is four.
const REGION: &str = "#N canvas 0 0 450 300 12;\n#X obj 10 10 phasor~ 330;\n#N canvas 0 0 450 300 r 0;\n\
#X obj 10 10 inlet~;\n#X obj 10 40 *~ 0.25;\n#X obj 10 70 outlet~;\n#X obj 100 10 block~ 256 4;\n#X connect 0 0 1 0;\n\
#X connect 1 0 2 0;\n#X restore 10 50 pd r;\n#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
#X connect 1 0 2 1;\n";

/// `osc~ 1000 -> pd r (block~ 1024: inlet~ -> outlet~) -> dac~` left, `noise~ -> dac~` right: a region that runs once
/// every 16 ticks.
const LONG: &str = "#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 1000;\n#N canvas 0 0 450 300 r 0;\n\
#X obj 10 10 inlet~;\n#X obj 10 70 outlet~;\n#X obj 100 10 block~ 1024;\n#X connect 0 0 1 0;\n#X restore 10 50 pd r;\n\
#X obj 200 10 noise~;\n#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 3 0;\n#X connect 2 0 3 1;\n";

/// `adc~` 1 through `pd r (block~ 256: inlet~ -> clip~ -0.5 0.5 -> outlet~)` left, `adc~` 2 straight to the right.
const ADC: &str = "#N canvas 0 0 450 300 12;\n#X obj 10 10 adc~;\n#N canvas 0 0 450 300 r 0;\n#X obj 10 10 inlet~;\n\
#X obj 10 40 clip~ -0.5 0.5;\n#X obj 10 70 outlet~;\n#X obj 100 10 block~ 256;\n#X connect 0 0 1 0;\n\
#X connect 1 0 2 0;\n#X restore 10 50 pd r;\n#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
#X connect 0 1 2 1;\n";

/// The call lengths that cover `FRAMES` by repeating `pattern` (the last call cut to fit).
fn calls(pattern: &[usize]) -> Vec<usize> {
    let mut v = Vec::new();
    let mut at = 0;
    for &k in pattern.iter().cycle() {
        if at == FRAMES {
            break;
        }
        let k = k.min(FRAMES - at);
        v.push(k);
        at += k;
    }
    v
}

/// The input channels' sample `i`: two distinct ramps through the clip's knees.
fn input(c: usize, i: usize) -> f32 {
    let x = (i as f32 * 0.013 + c as f32).sin();
    x * if c == 0 { 0.9 } else { 0.3 }
}

/// JIT `text` in `mode` and render `FRAMES` frames in calls of the lengths `seq` (0 allowed): `(left, right)`, each frame
/// the module did not write left as a NaN marker.
fn render(text: &str, mode: CompatMode, seq: &[usize]) -> (Vec<f32>, Vec<f32>) {
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &p, None).expect("builds");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = crate::lower::abi::test_proc::PlanarProc::get(&ee).ok();
    let proc_in = crate::lower::abi::test_proc::PlanarProcIn::get(&ee).ok();
    let sz = unsafe { size.call() } as usize;
    // Garbage in the ctx: `pdlang_init` must zero the staging.
    let mut buf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
    let cp = buf.as_mut_ptr() as *mut u8;
    unsafe { init.call(cp, 48000.0) };
    let marker = f32::from_bits(0x7fc0_1234);
    let (mut l, mut r) = (Vec::new(), Vec::new());
    let mut at = 0;
    for &k in seq {
        let mut out = vec![marker; 2 * k];
        match (&proc_, &proc_in) {
            (Some(pf), _) => unsafe { pf.call(cp, out.as_mut_ptr(), k as i32) },
            (None, Some(pf)) => {
                let inp: Vec<f32> = (0..2)
                    .flat_map(|c| (at..at + k).map(move |i| input(c, i)))
                    .collect();
                unsafe { pf.call(cp, inp.as_ptr(), 2, out.as_mut_ptr(), k as i32) }
            }
            (None, None) => panic!("no process entry point"),
        }
        l.extend_from_slice(&out[..k]);
        r.extend_from_slice(&out[k..]);
        at += k;
    }
    (l, r)
}

fn bits(v: &[f32]) -> Vec<u32> {
    v.iter().map(|x| x.to_bits()).collect()
}

/// The call patterns every test runs: odd, below a tick, a whole buffer above one, single frames, a mix with calls of
/// 0 among them.
const PATTERNS: [&[usize]; 6] = [
    &[37],
    &[32],
    &[480],
    &[1],
    &[37, 64, 5, 100],
    &[0, 37, 0, 64, 0, 5, 100],
];

#[test]
fn a_unit_patch_without_adc_renders_the_64_frame_host_at_any_call_length() {
    for (name, text) in [("fft", FFT), ("region", REGION), ("long", LONG)] {
        for mode in MODES {
            let (l64, r64) = render(text, mode, &calls(&[64]));
            assert!(
                l64.iter().chain(&r64).all(|x| !x.is_nan()),
                "{} {:?}",
                name,
                mode
            );
            assert!(
                l64.iter().any(|x| *x != 0.0),
                "{} {:?}: audible",
                name,
                mode
            );
            for pat in PATTERNS {
                let (l, r) = render(text, mode, &calls(pat));
                assert_eq!(bits(&l), bits(&l64), "{} {:?} {:?} left", name, mode, pat);
                assert_eq!(bits(&r), bits(&r64), "{} {:?} {:?} right", name, mode, pat);
            }
            // Calls that are multiples of 64 other than 64 keep the render too.
            let (l, _) = render(text, mode, &calls(&[128, 512, 192]));
            assert_eq!(bits(&l), bits(&l64), "{} {:?} multiples", name, mode);
        }
    }
}

#[test]
fn a_unit_patch_with_adc_is_64_frames_late_from_its_first_odd_call() {
    for mode in MODES {
        let (l64, r64) = render(ADC, mode, &calls(&[64]));
        assert!(l64.iter().any(|x| *x != 0.0), "{:?}: audible", mode);
        // Multiples of 64 keep the zero-latency render (the right channel is the input itself).
        let (l, r) = render(ADC, mode, &calls(&[128, 512, 64]));
        assert_eq!(bits(&l), bits(&l64), "{:?} multiples", mode);
        assert_eq!(bits(&r), bits(&r64), "{:?} multiples", mode);
        assert_eq!(r64[100], input(1, 100), "{:?}: no latency", mode);
        let late = |v: &[f32]| -> Vec<u32> {
            let mut w = vec![0u32; 64];
            w.extend(bits(&v[..FRAMES - 64]));
            w
        };
        for pat in PATTERNS {
            let (l, r) = render(ADC, mode, &calls(pat));
            assert_eq!(bits(&l), late(&l64), "{:?} {:?} left", mode, pat);
            assert_eq!(bits(&r), late(&r64), "{:?} {:?} right", mode, pat);
        }
        // A host that starts with whole ticks and turns to 37: the zero-latency render up to the turn, then 64 frames of
        // silence and the render 64 frames late.
        let mut seq = vec![128, 64];
        seq.extend(calls(&[37]).into_iter().take_while({
            let mut at = 192;
            move |k| {
                at += k;
                at <= FRAMES
            }
        }));
        let total: usize = seq.iter().sum();
        let (l, _) = render(ADC, mode, &seq);
        assert_eq!(
            bits(&l[..192]),
            bits(&l64[..192]),
            "{:?} before the turn",
            mode
        );
        assert!(l[192..256].iter().all(|x| *x == 0.0), "{:?} the turn", mode);
        assert_eq!(
            bits(&l[256..total]),
            bits(&l64[192..total - 64]),
            "{:?} after the turn",
            mode
        );
    }
}

#[test]
fn a_call_of_zero_frames_changes_nothing() {
    for mode in MODES {
        let (l64, _) = render(FFT, mode, &calls(&[64]));
        let mut seq = vec![0, 0];
        for k in calls(&[64]) {
            seq.push(k);
            seq.push(0);
        }
        let (l, _) = render(FFT, mode, &seq);
        assert_eq!(bits(&l), bits(&l64), "{:?}", mode);
    }
}
