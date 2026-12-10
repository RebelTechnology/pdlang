//! The pd modes' exact `osc~` and `phasor~` of a signal frequency stepped with Pd's double add
//! (`compile::lowering_has_double_fpu`, the Cortex-M7: `kernels::pd_osc_step_f64`, `kernels::pd_phase_add_f64`,
//! and where a run carries the double phase in a register, `kernels::pd_osc_run_sample_f64`,
//! `kernels::pd_phasor_run_sample_f64`, `eval::pd_phase_run_slots`) against the 32-bit form every other target keeps (`kernels::pd_osc_split_sig`, `kernels::pd_step`): both forms
//! built on the JIT, the query forced each way around the build, give the same output and the same state (every byte
//! of the ctx, the phase words with it) after every host call, bit for bit, over a sweep of signal frequencies
//! (negative, 0, very small, sr/2 and above), in both pd modes and in both loops (the sample loop's tick runs, and the
//! block loop of a patch with a host receive), for host calls of 1, 32, 64 and 100 frames and other splits across
//! tick ends, with phase messages inside a run. The double form's `osc~` is also Pd's (`pdosc_tests::pd_osc_ref_phase`).
//! A message-driven frequency keeps its integer step in both forms (its IR is the same).
use super::super::pdosc_tests::{assert_bits, pd_osc_ref_phase};
use super::super::*;
use super::noalias_tests::{ctx_module, m7_o2};
use super::test_proc::PlanarProcIn;
use crate::compile::{has_double_fpu, with_double_fpu, Target as CTarget};
use crate::lower::test_send::HostSend;
use pdlang_front::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

const TOTAL: usize = 64 * 12;

/// `[adc~] -> [<class>] -> [dac~]`, with `phase` an `[r <phase>]` (a host receive: a control plan, the block loop)
/// into an `osc~`'s right (phase) inlet, or for a `phasor~` into a `[sig~]` on the dac~'s right channel (the host
/// receive then still reaches the block loop; the queue-set phase of a signal-frequency `phasor~` is
/// `tests/cases/phsph.mk`'s); `freq` an `[r <freq>]` into the left inlet in place of the `adc~`.
fn patch(class: &str, freq: Option<&str>, phase: Option<&str>) -> String {
    let osc = class == "osc~";
    let mut s = format!(
        "#N canvas 0 0 900 700 10;\n#X obj 20 20 adc~;\n#X obj 20 50 dac~;\n#X obj 20 80 r {};\n\
         #X obj 20 110 {};\n#X obj 20 140 r {};\n#X obj 20 170 sig~;\n#X connect 3 0 1 0;\n",
        phase.unwrap_or("idle"),
        class,
        freq.unwrap_or("idle2"),
    );
    match freq {
        None => s.push_str("#X connect 0 0 3 0;\n"),
        Some(_) => s.push_str("#X connect 4 0 3 0;\n"),
    }
    match (phase.is_some(), osc) {
        (true, true) => s.push_str("#X connect 2 0 3 1;\n#X connect 3 0 1 1;\n"),
        (true, false) => s.push_str("#X connect 2 0 5 0;\n#X connect 5 0 1 1;\n"),
        (false, _) => s.push_str("#X connect 3 0 1 1;\n"),
    }
    s
}

/// The host receives a [`patch`] names.
fn recvs(freq: Option<&str>, phase: Option<&str>) -> Vec<String> {
    let mut v = vec!["idle".to_string(), "idle2".to_string()];
    v.extend(freq.into_iter().chain(phase).map(str::to_string));
    v
}

/// Host-call splits of [`TOTAL`] frames: runs of 1, 32, 64 and 100 frames, and calls that end mid-tick.
fn splits() -> Vec<Vec<usize>> {
    let mut v = vec![vec![1; TOTAL], vec![32; 24], vec![64; 12]];
    v.push(vec![100, 100, 100, 100, 100, 100, 100, 68]);
    v.push(vec![1, 63, 1, 65, 62, 576]);
    v.push(vec![TOTAL]);
    v
}

/// One render: dac~ channel 0, and the whole ctx after each host call.
struct Run {
    out: Vec<f32>,
    states: Vec<Vec<u8>>,
}

/// A ctx module built with the double form `double`: `init` at `sr`, then each `Ok(n)` renders `n` frames of `input`
/// in host calls of `split`, each `Err((name, k, v))` sends `[v(` to `name` due `k` samples after the current time.
#[allow(clippy::too_many_arguments)]
fn render(
    text: &str,
    mode: CompatMode,
    recv: &[String],
    double: bool,
    sr: f64,
    input: &[f32],
    steps: &[Result<usize, (&str, usize, f32)>],
    split: &[usize],
) -> Run {
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    type SizeFn = unsafe extern "C" fn() -> i32;
    inkwell::targets::Target::initialize_native(&inkwell::targets::InitializationConfig::default())
        .expect("native");
    let c = Context::create();
    let m = with_double_fpu(double, || {
        pdlang_control::control::with_host_receives(Some(recv.to_vec()), || {
            ctx_module(&c, text, mode, DEFAULT_MAX_SR)
        })
    });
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
    let mut run = Run {
        out: Vec::new(),
        states: Vec::new(),
    };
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
                    let at = run.out.len();
                    let mut o = vec![0f32; 2 * k];
                    let inp = &input[at..at + k];
                    unsafe { pr.call(cp, inp.as_ptr(), 1, o.as_mut_ptr(), k as i32) };
                    run.out.extend_from_slice(&o[..k]);
                    run.states
                        .push(unsafe { std::slice::from_raw_parts(cp, sz) }.to_vec());
                    left -= k;
                    pending -= k;
                }
            }
            Err((name, k, v)) => {
                let sendf = HostSend::get(&ee).unwrap();
                let ms = *k as f64 * 1000.0 / sr;
                let rc = unsafe { sendf.send_name(cp, name, ms, &[*v]) };
                assert_eq!(rc, 1, "pdlang_send: queued");
            }
        }
    }
    run
}

/// Both forms of one render, compared: output and every state bit for bit; returns the output.
#[allow(clippy::too_many_arguments)]
fn both(
    text: &str,
    mode: CompatMode,
    recv: &[String],
    sr: f64,
    input: &[f32],
    steps: &[Result<usize, (&str, usize, f32)>],
    split: &[usize],
    what: &str,
) -> Vec<f32> {
    let a = render(text, mode, recv, false, sr, input, steps, split);
    let b = render(text, mode, recv, true, sr, input, steps, split);
    assert_bits(&b.out, &a.out, what);
    assert_eq!(a.states.len(), b.states.len(), "{}", what);
    for (k, (sa, sb)) in a.states.iter().zip(&b.states).enumerate() {
        assert!(
            sa == sb,
            "{}: the state after host call {} differs",
            what,
            k
        );
    }
    b.out
}

/// A signal frequency that moves inside ticks: audio ones, negative, 0, very small (steps with bits far below 2^-32
/// cycles), sr/2 and just above, and some sr apart from it.
fn freq_input(n: usize) -> Vec<f32> {
    let fs = [
        440.0f32, 1234.567, -300.0, 3.0, 0.5, -7.25, 0.0, 1e-3, -2.5e-5, 1e-30, 30000.0, -50000.0,
        24000.0, 24000.5, -24000.0, 1.0e6, -2.0e6, 5000.0, 0.01,
    ];
    (0..n).map(|i| fs[(i * 7 / 23) % fs.len()]).collect()
}

#[test]
fn the_query_is_the_cortex_m7_only() {
    assert!(has_double_fpu(CTarget::Arm, Some("cortex-m7")));
    assert!(!has_double_fpu(CTarget::Arm, Some("cortex-m4")));
    assert!(!has_double_fpu(CTarget::Arm, None));
    assert!(!has_double_fpu(CTarget::Native, None));
    assert!(!has_double_fpu(CTarget::Wasm, None));
    assert!(!crate::compile::lowering_has_double_fpu());
    assert!(with_double_fpu(
        true,
        crate::compile::lowering_has_double_fpu
    ));
    assert!(!crate::compile::lowering_has_double_fpu());
}

/// The double form adds in double, the 32-bit form never does; the M7's -O2 IR keeps the double add.
#[test]
fn only_the_double_form_adds_in_double() {
    for class in ["osc~", "phasor~"] {
        let text = patch(class, None, None);
        for mode in PD_MODES {
            let ir = |double: bool| {
                with_double_fpu(double, || {
                    pdlang_control::control::with_host_receives(Some(recvs(None, None)), || {
                        m7_o2(&text, mode)
                    })
                })
            };
            let (off, on) = (ir(false), ir(true));
            assert!(
                !off.contains("fadd double"),
                "{} {:?} off\n{}",
                class,
                mode,
                off
            );
            assert!(
                on.contains("fadd double"),
                "{} {:?} on\n{}",
                class,
                mode,
                on
            );
            // The 32-bit signal steps' own values: the osc~ split's rint, the phasor~ step's parity.
            assert!(
                off.contains("pdoss_l") || off.contains("pdphs_odd"),
                "{} {:?}\n{}",
                class,
                mode,
                off
            );
            assert!(
                !on.contains("pdoss_l") && !on.contains("pdphs_odd"),
                "{} {:?}\n{}",
                class,
                mode,
                on
            );
        }
    }
}

/// In a block loop (a patch with a host receive) and in the tick runs of a loop with no control plan, a signal
/// `osc~`'s run carries its double phase (`kernels::pd_osc_run_sample_f64`): the samples neither load nor rebuild
/// the phase words (`pd_osc_step_f64`'s `pdosd_` values), the run's start and end do (`ph.start`, `ph.end`). A
/// `phasor~` carries it in a block loop only (`kernels::pd_phasor_run_sample_f64`); with no control plan it keeps the
/// per-sample double add (`pdphd`). The 32-bit form has neither.
#[test]
fn a_run_carries_the_double_phase() {
    let plain = |class: &str| {
        format!(
            "#N canvas 0 0 900 700 10;\n#X obj 20 20 adc~;\n#X obj 20 50 dac~;\n#X obj 20 110 {};\n\
             #X connect 0 0 2 0;\n#X connect 2 0 1 0;\n#X connect 2 0 1 1;\n",
            class
        )
    };
    for (class, run, step) in [
        ("osc~", "pdosr_sum", "pdosd_"),
        ("phasor~", "pdphr_sum", "pdphd"),
    ] {
        for mode in PD_MODES {
            for (text, recv) in [
                (
                    patch(class, None, Some("ph")),
                    Some(recvs(None, Some("ph"))),
                ),
                (plain(class), None),
            ] {
                // The lowering's own IR, its block and value names whole.
                let ir = |double: bool| {
                    with_double_fpu(double, || {
                        pdlang_control::control::with_host_receives(recv.clone(), || {
                            let c = Context::create();
                            let m = ctx_module(&c, &text, mode, DEFAULT_MAX_SR);
                            m.verify().expect("verifies");
                            m.print_to_string().to_string()
                        })
                    })
                };
                let (off, on) = (ir(false), ir(true));
                let what = format!("{} {:?} receives {:?}", class, mode, recv.is_some());
                assert!(
                    !off.contains(run) && !off.contains("ph.start"),
                    "{}\n{}",
                    what,
                    off
                );
                let carried = recv.is_some() || class == "osc~";
                assert_eq!(on.contains(run), carried, "{}\n{}", what, on);
                assert_eq!(on.contains(step), !carried, "{}\n{}", what, on);
                assert_eq!(on.contains("ph.start"), carried, "{}\n{}", what, on);
                assert_eq!(on.contains("ph.end"), carried, "{}\n{}", what, on);
            }
        }
    }
}

/// Several carried phases in one run, beside a `lop~` (whose block count gives a loop with no control plan its place
/// in the tick): an `osc~` frequency-modulating another (negative frequencies too), a `phasor~`, and, with a host
/// receive, phase messages into the modulated `osc~` and the `phasor~` inside runs. Both forms alike, output and state.
#[test]
fn several_carried_phases_in_one_run_alike_in_both_forms() {
    let sr = 48000.0;
    let input = freq_input(TOTAL);
    for ph in [None, Some("ph")] {
        let mut text = String::from(
            "#N canvas 0 0 900 700 10;\n#X obj 20 20 adc~;\n#X obj 20 50 dac~;\n#X obj 20 80 r idle;\n\
             #X obj 20 110 osc~;\n#X obj 20 140 *~ 2000;\n#X obj 20 170 osc~;\n#X obj 120 110 phasor~;\n\
             #X obj 20 200 lop~ 1000;\n#X obj 20 230 +~;\n#X connect 0 0 3 0;\n#X connect 3 0 4 0;\n\
             #X connect 4 0 5 0;\n#X connect 0 0 6 0;\n#X connect 5 0 7 0;\n#X connect 7 0 8 0;\n\
             #X connect 6 0 8 1;\n#X connect 8 0 1 0;\n#X connect 3 0 1 1;\n",
        );
        if let Some(p) = ph {
            text = text.replace("r idle", &format!("r {}", p));
            text.push_str("#X connect 2 0 5 1;\n#X connect 2 0 6 1;\n");
        }
        let rv = recvs(None, ph);
        let steps = [
            Ok(293),
            Err(("ph", 37, 0.25)),
            Ok(307),
            Err(("ph", 5, 0.6)),
            Ok(TOTAL - 600),
        ];
        let steps: &[Result<usize, (&str, usize, f32)>] = match ph {
            Some(_) => &steps,
            None => &[Ok(TOTAL)],
        };
        for mode in PD_MODES {
            for split in splits() {
                let what = format!("phase {:?} {:?} split {:?}", ph, mode, split);
                both(&text, mode, &rv, sr, &input, steps, &split, &what);
            }
        }
    }
}

#[test]
fn a_signal_osc_steps_alike_in_both_forms_and_as_pd() {
    for sr in [48000.0, 44100.0] {
        let input = freq_input(TOTAL);
        let want = pd_osc_ref_phase(&|i| input[i], sr, TOTAL, &[]);
        for phase in [None, Some("pin")] {
            let text = patch("osc~", None, phase);
            let rv = recvs(None, phase);
            for mode in PD_MODES {
                for split in splits() {
                    let what = format!(
                        "osc~ phase {:?} {:?} sr {} split {:?}",
                        phase, mode, sr, split
                    );
                    let got = both(&text, mode, &rv, sr, &input, &[Ok(TOTAL)], &split, &what);
                    assert_bits(&got, &want, &what);
                }
            }
        }
    }
}

#[test]
fn a_signal_phasor_steps_alike_in_both_forms() {
    for sr in [48000.0, 44100.0] {
        let input = freq_input(TOTAL);
        for phase in [None, Some("pin")] {
            let text = patch("phasor~", None, phase);
            let rv = recvs(None, phase);
            for mode in PD_MODES {
                for split in splits() {
                    let what = format!(
                        "phasor~ phase {:?} {:?} sr {} split {:?}",
                        phase, mode, sr, split
                    );
                    both(&text, mode, &rv, sr, &input, &[Ok(TOTAL)], &split, &what);
                }
            }
        }
    }
}

/// Phase messages into a signal-driven `osc~` / `phasor~` inside a run and at a tick start, and a message-driven
/// frequency with its phase set mid-run.
#[test]
fn phase_messages_mid_run_alike_in_both_forms() {
    let sr = 48000.0;
    let input = freq_input(TOTAL);
    let zero = vec![0f32; TOTAL];
    for class in ["osc~", "phasor~"] {
        for mode in PD_MODES {
            for (start, k) in [(256usize, 0usize), (256, 37), (293, 1), (293, 63)] {
                let text = patch(class, None, Some("ph"));
                let rv = recvs(None, Some("ph"));
                let steps = [
                    Ok(start),
                    Err(("ph", k, 0.25)),
                    Ok(600 - start),
                    Err(("ph", 5, 0.6)),
                    Ok(TOTAL - 600),
                ];
                for split in splits() {
                    let what = format!(
                        "{} sig {:?} start {} k {} split {:?}",
                        class, mode, start, k, split
                    );
                    both(&text, mode, &rv, sr, &input, &steps, &split, &what);
                }
                let text = patch(class, Some("fq"), Some("ph"));
                let rv = recvs(Some("fq"), Some("ph"));
                let steps = [
                    Err(("fq", 0, 440.0)),
                    Ok(start),
                    Err(("ph", k, 0.25)),
                    Err(("fq", k + 3, -0.01)),
                    Ok(600 - start),
                    Err(("ph", 5, 0.6)),
                    Err(("fq", 9, 24000.0)),
                    Ok(TOTAL - 600),
                ];
                for split in splits() {
                    let what = format!(
                        "{} msg {:?} start {} k {} split {:?}",
                        class, mode, start, k, split
                    );
                    both(&text, mode, &rv, sr, &zero, &steps, &split, &what);
                }
            }
        }
    }
}
