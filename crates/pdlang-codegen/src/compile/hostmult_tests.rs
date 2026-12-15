//! `--host-block-multiple=<K>` ([`Request::host_block_multiple`]) on the JIT, in every mode: a host that keeps the
//! promise gets the samples of a build without it; a call that breaks it is a call of `n & -K` frames, the frames
//! after them left as the host put them (docs/STATE-ABI.md "Host block multiple").
use super::{build, Abi, Precision, Request};
use inkwell::context::Context;
use pdlang_front::pdparse::CompatMode;

/// hvcc's test-osc: two `osc~` into the `dac~`.
const OSC: &str = "#N canvas 0 0 450 300 10;\n#X obj 23 47 dac~;\n#X obj 23 21 osc~ 440;\n\
                   #X obj 78 21 osc~ 880;\n#X connect 1 0 0 0;\n#X connect 2 0 0 1;\n";

/// A loadbang message into an `osc~` through a `lop~`, a `phasor~` through a `hip~`: the pd modes' tick runs.
const FILT: &str = "#N canvas 0 0 900 700 10;\n#X obj 20 20 loadbang;\n#X msg 20 50 660;\n\
                    #X obj 20 80 osc~ 330;\n#X obj 20 110 lop~ 1200;\n#X obj 150 80 phasor~ 3;\n\
                    #X obj 150 110 hip~ 50;\n#X obj 20 160 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                    #X connect 2 0 3 0;\n#X connect 4 0 5 0;\n#X connect 3 0 6 0;\n#X connect 5 0 6 1;\n";

/// An `adc~` patch with an `osc~` beside it: its `pdlang_process` zeroes the input it passes to `pdlang_process_in`
/// in the output buffer.
const ADC: &str = "#N canvas 0 0 450 300 10;\n#X obj 20 20 adc~;\n#X obj 120 20 osc~ 220;\n#X obj 20 80 +~;\n\
                   #X obj 20 120 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n\
                   #X connect 0 1 3 1;\n";

/// A value no render writes: a frame a call leaves unwritten keeps it.
const UNSET: f32 = -1234.5;

/// The frames of `text` in `mode` built with the promise `k`, rendered by one `pdlang_process` call of each length
/// of `calls`: per call, its two channel buffers of that length (filled with [`UNSET`] before the call).
fn render(text: &str, mode: CompatMode, k: u32, calls: &[i32]) -> Vec<(Vec<f32>, Vec<f32>)> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let req = Request {
        path: "phbm_test.pd",
        text,
        compat: mode,
        random_seeds: None,
        noise_seeds: None,
        max_sr: 48000,
        abi: Abi::Ctx,
        include: &[],
        finite_math_only: false,
        math_host: false,
        precision: Precision::Double,
        sym_prefix: "",
        text_line_cap: 64,
        max_pending_messages: 64,
        host_atoms: pdlang_control::control::HostAtoms::All,
        host_receives: None,
        host_block_multiple: k,
    };
    let m = build(&ctx, &req, |_, _| -> Result<(), ()> { Ok(()) })
        .unwrap_or_else(|_| panic!("builds in {mode:?}"))
        .0;
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    type ProcFn = unsafe extern "C" fn(*mut u8, *const *mut f32, i32);
    // SAFETY: the ctx ABI's entry points, with their C signatures (docs/STATE-ABI.md "Entry points").
    let (size, init, process) = unsafe {
        (
            ee.get_function::<SizeFn>("pdlang_ctx_size").unwrap(),
            ee.get_function::<InitFn>("pdlang_init").unwrap(),
            ee.get_function::<ProcFn>("pdlang_process").unwrap(),
        )
    };
    let sz = unsafe { size.call() } as usize;
    let mut ctxbuf = vec![0u128; sz / 16 + 1];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    // SAFETY: a 16-aligned ctx of `pdlang_ctx_size` bytes; each call's buffers hold its `n` frames.
    unsafe { init.call(cp, 48000.0) };
    calls
        .iter()
        .map(|&n| {
            let (mut l, mut r) = (vec![UNSET; n as usize], vec![UNSET; n as usize]);
            let out = [l.as_mut_ptr(), r.as_mut_ptr()];
            unsafe { process.call(cp, out.as_ptr(), n) };
            (l, r)
        })
        .collect()
}

/// Bit-equal, any NaN equal to any NaN.
fn same(a: &[f32], b: &[f32]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(x, y)| x.to_bits() == y.to_bits() || (x.is_nan() && y.is_nan()))
}

/// The promise kept (calls of 64 at K = 4 and 64, of 8 and 24 at K = 8): every frame is the frame of the build
/// without the flag, in hvcc mode (test-osc) and in both pd modes (test-osc and the tick-run probe).
#[test]
fn a_kept_promise_renders_the_frames_of_no_promise() {
    let cases = [
        (OSC, CompatMode::Hvcc),
        (OSC, CompatMode::Libpd),
        (OSC, CompatMode::Pdlang),
        (FILT, CompatMode::Libpd),
        (FILT, CompatMode::Pdlang),
    ];
    for (text, mode) in cases {
        for (k, calls) in [
            (4, vec![64; 12]),
            (64, vec![64; 12]),
            (8, [8, 24].repeat(16)),
        ] {
            let want = render(text, mode, 1, &calls);
            let got = render(text, mode, k, &calls);
            for (i, (w, g)) in want.iter().zip(&got).enumerate() {
                assert!(
                    same(&w.0, &g.0) && same(&w.1, &g.1),
                    "{mode:?} K={k} call {i}"
                );
                assert!(!g.0.contains(&UNSET), "{mode:?} K={k} call {i}");
            }
        }
    }
}

/// A broken promise at K = 4: each call is a call of `n & -4` frames, which renders the frames a build without the
/// flag renders for calls of those lengths; the frames after them keep [`UNSET`] (an `adc~` patch's `pdlang_process`
/// zeroes only the frames it runs); a call of fewer than 4 frames writes nothing and moves nothing.
#[test]
fn a_broken_promise_is_a_call_of_the_whole_multiples() {
    let calls = [64, 7, 61, 3, 64, 2, 130, 5, 64];
    // The calls a build without the flag gets for the same frames: each `n & -4`, none for one of 0.
    let masked: Vec<i32> = calls.iter().map(|n| n & -4).filter(|&m| m > 0).collect();
    for (text, mode) in [
        (OSC, CompatMode::Hvcc),
        (OSC, CompatMode::Pdlang),
        (FILT, CompatMode::Libpd),
        (FILT, CompatMode::Pdlang),
        (ADC, CompatMode::Hvcc),
        (ADC, CompatMode::Pdlang),
    ] {
        let mut want = render(text, mode, 1, &masked).into_iter();
        let got = render(text, mode, 4, &calls);
        for (i, (g, &n)) in got.iter().zip(&calls).enumerate() {
            let m = (n & -4) as usize;
            if m > 0 {
                let w = want.next().unwrap();
                assert!(
                    same(&w.0, &g.0[..m]) && same(&w.1, &g.1[..m]),
                    "{mode:?} call {i} (n = {n})"
                );
            }
            assert!(
                g.0[m..].iter().chain(&g.1[m..]).all(|&v| v == UNSET),
                "{mode:?} call {i} (n = {n}) wrote past n & -4"
            );
        }
    }
}
