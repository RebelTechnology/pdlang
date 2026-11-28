//! The pd modes' exact `osc~` in tick runs (`eval::PD_TICK_RUN_KEY`): on the root canvas its samples take no block
//! count and no rounding, and the run that ends a tick does Pd's block-end wrap of its phase
//! (`kernels::pd_osc_tick_round`, d_osc.h:121-125); a cut tick and a switched canvas keep the per-sample count. The
//! output is Pd's bit for bit (`pdosc_cycle105_tests::pd_osc_ref_phase`, the model the per-sample kernel matched)
//! for a signal frequency (at and above sr/2 too) and a constant one, both pd modes, both loops (the sample loop's
//! own tick-run header, and the block loop of a patch with a control plan), every split of the samples into host
//! calls, and with phase messages at a tick start and, in pdlang mode, inside a tick.
use super::super::pdosc_cycle105_tests::{assert_bits, pd_osc_ref_phase};
use super::super::*;
use super::hdrtick_tests::sites_where;
use super::noalias_tests::{ctx_module, m7_o2};
use super::test_proc::PlanarProcIn;
use pdlang_front::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// `[adc~] -> [osc~] -> [dac~]` (`sig`) or `[osc~ <f>] -> [dac~]`, and with `phase` an `[r <phase>]` into the
/// osc~'s phase inlet, built with it a host receive (a control plan: the block loop).
fn osc_patch(freq: Option<f32>, phase: Option<&str>) -> String {
    let osc = match freq {
        Some(f) => format!("osc~ {}", f),
        None => "osc~".to_string(),
    };
    let mut s = format!(
        "#N canvas 0 0 900 700 10;\n#X obj 20 20 adc~;\n#X obj 20 50 dac~;\n#X obj 20 80 r {};\n\
         #X obj 20 110 {};\n#X connect 3 0 1 0;\n#X connect 3 0 1 1;\n",
        phase.unwrap_or("idle"),
        osc
    );
    if freq.is_none() {
        s.push_str("#X connect 0 0 3 0;\n");
    }
    if phase.is_some() {
        s.push_str("#X connect 2 0 3 1;\n");
    }
    s
}

/// `f` with `[r <name>]` a host receive (`None`: the unconnected `[r idle]`).
fn with_recv<R>(name: Option<&str>, f: impl FnOnce() -> R) -> R {
    let n = name.unwrap_or("idle").to_string();
    pdlang_control::control::with_host_receives(Some(vec![n]), f)
}

/// A test of a place in the tick, as the census counts one: `icmp eq|ne i32 %x, 63|64` or `and i32 %x, 63`.
fn tick_test(l: &str) -> bool {
    let cmp = l.contains("icmp eq i32 ") || l.contains("icmp ne i32 ");
    (cmp && (l.ends_with(", 64") || l.ends_with(", 63")))
        || (l.contains("and i32 ") && l.ends_with(", 63"))
}

/// The exact osc~ probes: signal-driven, and a constant 10 Hz (below sr/512, so exact in pdlang mode too), each in
/// the sample loop and the block loop.
fn probes() -> Vec<(String, Option<&'static str>, String)> {
    let mut v = Vec::new();
    for freq in [None, Some(10.0)] {
        for phase in [None, Some("pin")] {
            let what = format!("freq {:?} phase {:?}", freq, phase);
            v.push((what, phase, osc_patch(freq, phase)));
        }
    }
    v
}

#[test]
fn the_exact_osc_tests_no_tick_place_per_sample() {
    for (what, phase, text) in probes() {
        for mode in PD_MODES {
            let ir = with_recv(phase, || m7_o2(&text, mode));
            assert_eq!(
                ir.contains("blk."),
                phase.is_some(),
                "{} {:?}\n{}",
                what,
                mode,
                ir
            );
            let (inside, outside) = sites_where(&ir, tick_test);
            assert!(
                inside.is_empty(),
                "{} {:?}: a tick test in the sample loop: {:?}\n{}",
                what,
                mode,
                inside,
                ir
            );
            assert!(outside > 0, "{} {:?}: no tick-end test\n{}", what, mode, ir);
        }
    }
}

/// The unoptimised IR text of `text`'s ctx module. (The binding drops the module's temporaries before `c`: a tail
/// expression would outlive it.)
#[allow(clippy::let_and_return)]
fn ctx_text(text: &str, mode: CompatMode) -> String {
    let c = Context::create();
    let m = ctx_module(&c, text, mode, DEFAULT_MAX_SR);
    let s = m.print_to_string().to_string();
    s
}

/// The root canvas's exact osc~ rounds at the run end; one in a switched canvas, or any osc~ of a patch whose tick is
/// cut by a `block~` unit, counts and rounds per sample; a 1-word osc~ (pdlang mode, 440 Hz) has neither.
#[test]
fn only_the_root_tick_run_moves_the_rounding() {
    let root = osc_patch(Some(10.0), None);
    let switched = "#N canvas 0 0 450 300 12;\n#N canvas 0 0 300 200 sw 0;\n#X obj 20 20 osc~ 10;\n\
                    #X obj 20 60 outlet~;\n#X obj 100 20 inlet;\n#X obj 100 60 switch~;\n#X connect 0 0 1 0;\n\
                    #X connect 2 0 3 0;\n#X restore 20 60 pd sw;\n#X obj 20 100 dac~;\n#X obj 100 10 loadbang;\n\
                    #X msg 100 40 1;\n#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n#X connect 2 0 3 0;\n\
                    #X connect 3 0 0 0;\n";
    let cut = "#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 10;\n#N canvas 0 0 450 300 r 0;\n\
               #X obj 10 10 inlet~;\n#X obj 10 40 *~ 0.5;\n#X obj 10 70 outlet~;\n#X obj 100 10 block~ 128;\n\
               #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X restore 10 50 pd r;\n#X obj 10 130 dac~;\n\
               #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 0 0 2 1;\n";
    for mode in PD_MODES {
        let s = ctx_text(&root, mode);
        assert!(
            s.contains("pdosc_tr_rnd") && s.contains("pdosc_lo2") && !s.contains("pdosc_cnt1"),
            "root {:?}\n{}",
            mode,
            s
        );
        let s = ctx_text(switched, mode);
        assert!(
            s.contains("pdosc_cnt1") && !s.contains("pdosc_tr_rnd"),
            "switched {:?}\n{}",
            mode,
            s
        );
        let s = ctx_text(cut, mode);
        assert!(
            s.contains("pdosc_cnt1") && !s.contains("pdosc_tr_rnd"),
            "cut {:?}\n{}",
            mode,
            s
        );
    }
    let s = ctx_text(&osc_patch(Some(440.0), None), CompatMode::Pdlang);
    assert!(
        s.contains("pdosc1_next") && !s.contains("pdosc_tr_rnd") && !s.contains("pdosc_cnt1"),
        "1-word\n{}",
        s
    );
}

const TOTAL: usize = 64 * 12;

/// Splits of [`TOTAL`] frames into host calls: one call, ticks, calls that end mid-tick, single frames.
fn splits() -> Vec<Vec<usize>> {
    let mut v = vec![vec![TOTAL], vec![64; 12], vec![48; 16]];
    v.push(vec![100, 28, 64, 576]);
    v.push(vec![1, 63, 1, 65, 62, 576]);
    let mut s37 = vec![37; 20];
    s37.push(TOTAL - 37 * 20);
    v.push(s37);
    v
}

/// A ctx module's process: `init` at `sr`, then each `Ok(n)` renders `n` frames of `input` (channel 0) in host calls
/// of `part`, each `Err((k, v))` sends `[v(` to `host` due `k` samples after the current time; returns dac~ channel 0.
fn render(
    text: &str,
    mode: CompatMode,
    recv: Option<&str>,
    sr: f64,
    input: &[f32],
    steps: &[Result<usize, (usize, f32)>],
    split: &[usize],
) -> Vec<f32> {
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    type SizeFn = unsafe extern "C" fn() -> i32;
    type SendFn = unsafe extern "C" fn(*mut u8, u32, f64, *const f32, i32) -> i32;
    inkwell::targets::Target::initialize_native(&inkwell::targets::InitializationConfig::default())
        .expect("native");
    let c = Context::create();
    let m = with_recv(recv, || ctx_module(&c, text, mode, DEFAULT_MAX_SR));
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(inkwell::OptimizationLevel::None)
        .expect("jit");
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let pr = PlanarProcIn::get(&ee).unwrap();
    let sz = unsafe { size.call() } as usize;
    let mut st = vec![0u128; sz / 16 + 1];
    let cp = st.as_mut_ptr() as *mut u8;
    unsafe { init.call(cp, sr) };
    let mut out = Vec::new();
    // The host calls: `split`'s sizes in turn, each cut where a step ends.
    let mut calls = split.iter().copied();
    let mut pending = 0usize;
    for step in steps {
        match step {
            Ok(n) => {
                let mut left = *n;
                while left > 0 {
                    if pending == 0 {
                        pending = calls.next().expect("the split covers the render");
                    }
                    let k = left.min(pending);
                    let at = out.len();
                    let mut o = vec![0f32; 2 * k];
                    let inp = &input[at..at + k];
                    unsafe { pr.call(cp, inp.as_ptr(), 1, o.as_mut_ptr(), k as i32) };
                    out.extend_from_slice(&o[..k]);
                    left -= k;
                    pending -= k;
                }
            }
            Err((k, v)) => {
                let sendf = unsafe { ee.get_function::<SendFn>("pdlang_send_message") }.unwrap();
                let h = pdlang_control::control::hv_hash_str("host");
                let ms = *k as f64 * 1000.0 / sr;
                let rc = unsafe { sendf.call(cp, h, ms, [*v].as_ptr(), 1) };
                assert_eq!(rc, 1, "pdlang_send_message: queued");
            }
        }
    }
    out
}

/// A signal frequency that moves inside ticks, over Pd's whole range: low ones with bits below 2^-32 cycles, a
/// negative one, 0, and ones at and above sr/2.
fn freq_input(n: usize) -> Vec<f32> {
    let fs = [
        440.0f32, 1234.567, -300.0, 3.0, 0.5, -7.25, 0.0, 30000.0, -50000.0, 24000.0, 24000.5,
        5000.0,
    ];
    (0..n).map(|i| fs[(i / 50) % fs.len()]).collect()
}

#[test]
fn the_exact_osc_is_pds_for_any_call_sizes() {
    for sr in [48000.0, 44100.0] {
        let input = freq_input(TOTAL);
        for (freq, inp) in [(None, input.clone()), (Some(10.0f32), vec![0f32; TOTAL])] {
            let fv = inp.clone();
            let want = match freq {
                None => pd_osc_ref_phase(&|i| fv[i], sr, TOTAL, &[]),
                Some(f) => pd_osc_ref_phase(&|_| f, sr, TOTAL, &[]),
            };
            for phase in [None, Some("pin")] {
                let text = osc_patch(freq, phase);
                for mode in PD_MODES {
                    for split in splits() {
                        let got = render(&text, mode, phase, sr, &inp, &[Ok(TOTAL)], &split);
                        let what = format!(
                            "freq {:?} phase {:?} {:?} sr {} split {:?}",
                            freq, phase, mode, sr, split
                        );
                        assert_bits(&got, &want, &what);
                    }
                }
            }
        }
    }
}

/// Where a host message sent with `k` samples' delay after `start` lands: pdlang mode at its own sample; libpd mode at
/// a tick start, Pd's scheduler delivering at the start of the tick that holds it, or the next one when that has
/// already begun.
fn lands(mode: CompatMode, start: usize, k: usize) -> usize {
    let t = start + k;
    match mode {
        CompatMode::Pdlang => t,
        _ => {
            let s = t / 64 * 64;
            if s >= start {
                s
            } else {
                s + 64
            }
        }
    }
}

/// Phase messages through `[r host]` into the osc~'s phase inlet, sent at offsets 0, 1, 37 and 63 after a tick start
/// and after a place inside a tick, then a second one later: Pd's phase set at the sample each mode delivers it, the
/// block-end wrap where it was, for every split.
#[test]
fn phase_messages_inside_a_run_are_pds() {
    let sr = 48000.0;
    let input = freq_input(TOTAL);
    for (freq, inp) in [(None, input.clone()), (Some(10.0f32), vec![0f32; TOTAL])] {
        let text = osc_patch(freq, Some("host"));
        for start in [256usize, 293] {
            for k in [0usize, 1, 37, 63] {
                for mode in PD_MODES {
                    let a = lands(mode, start, k);
                    let b = lands(mode, 600, 5);
                    let fv = inp.clone();
                    let sets = [(a, 0.25f32), (b, 0.6f32)];
                    let want = match freq {
                        None => pd_osc_ref_phase(&|i| fv[i], sr, TOTAL, &sets),
                        Some(f) => pd_osc_ref_phase(&|_| f, sr, TOTAL, &sets),
                    };
                    let steps = [
                        Ok(start),
                        Err((k, 0.25)),
                        Ok(600 - start),
                        Err((5, 0.6)),
                        Ok(TOTAL - 600),
                    ];
                    for split in splits() {
                        let got = render(&text, mode, Some("host"), sr, &inp, &steps, &split);
                        let what = format!(
                            "freq {:?} {:?} start {} k {} split {:?}",
                            freq, mode, start, k, split
                        );
                        assert_bits(&got, &want, &what);
                    }
                }
            }
        }
    }
}
