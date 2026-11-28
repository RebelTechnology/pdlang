//! A host float into a run-time-queue `osc~` / `phasor~` phase inlet in the pd modes takes Pd's phase
//! (`d_osc.c` `osc_ft1` / `phasor_ft1`, read by the perform routines through `x_phase + UNITBIT32`): the JIT's
//! output against a model of Pd's perform routines, bit for bit, for constants hvcc's wrap refuses (1.0, 2.5), negative
//! and small phases (whose 43-bit `osc~` phase has low bits) and non-finite floats, at frequency 0 and 440 Hz.
use super::super::*;
use pdlang_front::pdparse::CompatMode;

const SR: f64 = 48000.0;
/// Pd's `UNITBIT32` (`d_osc.c:16`).
const UNITBIT32: f64 = 1572864.0;

/// `[r host] -> [<class> <freq>]` phase inlet, `-> [dac~]`.
fn probe(class: &str, freq: f32) -> String {
    format!(
        "#N canvas 0 0 100 100 10;\n#X obj 0 0 r host;\n#X obj 0 0 {} {};\n#X obj 0 0 dac~;\n\
         #X connect 0 0 1 1;\n#X connect 1 0 2 0;\n",
        class, freq
    )
}

/// Pd's double with its high word replaced by `hi`'s (the tabfudge `tf_i[HIOFFSET] = normhipart`).
fn with_hi(d: f64, hi: f64) -> f64 {
    f64::from_bits((hi.to_bits() & !0xffff_ffff) | (d.to_bits() & 0xffff_ffff))
}

/// Pd's `osc~` (`d_osc.h` OSCPERF) or `phasor~` (`phasor_perform`) at a constant `freq` over `ticks` 64-sample ticks,
/// the float `set` sent into its phase inlet before tick `at`.
fn pd_model(osc: bool, freq: f32, set: f32, at: usize, ticks: usize) -> Vec<f32> {
    let tab = super::super::kernels::pd_cos_table_values();
    let conv: f32 = if osc {
        2048.0f32 / SR as f32
    } else {
        (1.0 / SR) as f32
    };
    let mut x_phase = 0.0f64;
    let mut out = Vec::new();
    for t in 0..ticks {
        if t == at {
            x_phase = if osc {
                (2048.0f32 * set) as f64
            } else {
                set as f64
            };
        }
        let mut dphase = x_phase + UNITBIT32;
        for _ in 0..64 {
            if osc {
                let idx = ((dphase.to_bits() >> 32) & 2047) as usize;
                let frac = (with_hi(dphase, UNITBIT32) - UNITBIT32) as f32;
                out.push(tab[idx] + frac * (tab[idx + 1] - tab[idx]));
            } else {
                out.push((with_hi(dphase, UNITBIT32) - UNITBIT32) as f32);
            }
            dphase += (freq * conv) as f64;
        }
        x_phase = if osc {
            let big = UNITBIT32 * 2048.0;
            with_hi(dphase + (big - UNITBIT32), big) - big
        } else {
            with_hi(dphase, UNITBIT32) - UNITBIT32
        };
    }
    out
}

/// dac~ channel 0 of `pd` in `mode`: one tick, `set` sent to `host`, then `ticks - 1` ticks (host blocks of 64).
fn jit(pd: &str, mode: CompatMode, set: f32, ticks: usize) -> Vec<f32> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let mut p = pdparse::parse_patch(pd).expect("parses");
    p.compat = mode;
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &p, None).expect("lowers");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    type SendFn = unsafe extern "C" fn(*mut u8, u32, f64, *const f32, i32) -> i32;
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let send = unsafe { ee.get_function::<SendFn>("pdlang_send_message") }.unwrap();
    let proc_ = super::test_proc::PlanarProc::get(&ee).unwrap();
    let sz = unsafe { size.call() } as usize;
    let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    let mut out = vec![0f32; 128];
    let mut l = Vec::new();
    unsafe { init.call(cp, SR) };
    let h = pdlang_control::control::hv_hash_str("host");
    for t in 0..ticks {
        if t == 1 {
            let rc = unsafe { send.call(cp, h, 0.0, [set].as_ptr(), 1) };
            assert_eq!(rc, 1, "send accepted");
        }
        unsafe { proc_.call(cp, out.as_mut_ptr(), 64) };
        l.extend_from_slice(&out[..64]);
    }
    l
}

const SETS: [f32; 12] = [
    0.25,
    0.3,
    1.0,
    -1.7,
    2.5,
    1.0e-5,
    -3.0e-7,
    0.123_456_7,
    100.7,
    f32::INFINITY,
    f32::NEG_INFINITY,
    f32::NAN,
];

fn first_diff(got: &[f32], want: &[f32]) -> Option<(usize, f32, f32)> {
    got.iter()
        .zip(want)
        .enumerate()
        .find(|(_, (g, w))| g.to_bits() != w.to_bits())
        .map(|(i, (g, w))| (i, *g, *w))
}

/// At frequency 0 the phase stays where the message set it: every pd-mode slot reads Pd's phase exactly (also a
/// non-finite float's, phase 0), its low bits included until the tick ends.
#[test]
fn a_phase_float_takes_pds_phase_at_rest() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        for (class, osc) in [("osc~", true), ("phasor~", false)] {
            for set in SETS {
                let got = jit(&probe(class, 0.0), mode, set, 4);
                let want = pd_model(osc, 0.0, set, 1, 4);
                assert_eq!(
                    first_diff(&got, &want),
                    None,
                    "{:?} {} {}",
                    mode,
                    class,
                    set
                );
            }
        }
    }
}

/// At 440 Hz the phase steps on from the message's phase as Pd's does, for every finite float within Pd's normal
/// range (|f| < 256: the first tick's double stays in [2^20, 2^21)); pdlang mode's 1-word `osc~ 440` rounds the
/// phase to 2^-32 cycles at once, which Pd's block end does: equal from the tick after the message.
#[test]
fn a_phase_float_steps_on_as_pds() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        for (class, osc) in [("osc~", true), ("phasor~", false)] {
            for set in SETS.iter().copied().filter(|s| s.is_finite()) {
                let got = jit(&probe(class, 440.0), mode, set, 5);
                let want = pd_model(osc, 440.0, set, 1, 5);
                let from = if osc && mode == CompatMode::Pdlang {
                    128
                } else {
                    0
                };
                assert_eq!(
                    first_diff(&got[from..], &want[from..]),
                    None,
                    "{:?} {} {}",
                    mode,
                    class,
                    set
                );
            }
        }
    }
}
