//! `env~` in a canvas below one tick (`block~ N`, `N < 64`), libpd / pdlang mode: Pd runs the canvas `64 / N` times a
//! tick and `env_tilde_perform` over each run's `N` samples, its period rounded up to a multiple of `N`
//! (`env_tilde_dsp`, `src/d_ctl.c`); the clock a run sets is moved by each later run of the tick, so one message a
//! tick leaves at the next tick start, holding the tick's last result. Here the run-time queue's kernel is checked bit
//! for bit against a reference of that perform in libpd's sum order (four SSE lanes for `N >= 4`, in order below),
//! at every host partition. The probes against libpd are `tests/cases/subenv.mk`.
use super::unit_tests::{tree_module, MODES};
use crate::lower::abi::test_proc::{jit_engine, take_host_calls, HostAtom, PlanarProc};
use pdlang_front::pdparse::CompatMode;

const PARTS: [&[usize]; 4] = [&[64], &[512], &[32], &[37]];

/// `osc~ 1000` times `phasor~ 5` into `pd s` (`inner`, its `env~` into an `outlet`) printed as `e`, and into the
/// left channel, so the left channel is the `env~`'s input.
fn patch(inner: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 1000;\n#X obj 100 10 phasor~ 5;\n#X obj 10 40 *~;\n\
         #N canvas 0 0 450 300 s 0;\n{}#X restore 10 70 pd s;\n#X obj 10 100 print e;\n#X obj 100 100 dac~;\n\
         #X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 2 0 5 0;\n",
        inner
    )
}

/// `inlet~ -> env~ ARGS -> outlet` under `block~ n`.
fn flat(n: usize, args: &str) -> String {
    patch(&format!(
        "#X obj 10 10 inlet~;\n#X obj 10 40 env~ {};\n#X obj 10 70 outlet;\n#X obj 100 10 block~ {};\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        args, n
    ))
}

/// The prints `(ts, value)` and the left channel of `text` in `mode` over `total` frames, `pdlang_process` called
/// with `parts` (cycled).
fn run(text: &str, mode: CompatMode, total: usize, parts: &[usize]) -> (Vec<(u32, f32)>, Vec<f32>) {
    use inkwell::context::Context;
    use inkwell::targets::{InitializationConfig, Target};
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = tree_module(&ctx, text, mode).expect("builds");
    m.verify().expect("verifies");
    assert!(m.get_function("pdlang_q_run").is_some(), "a queue plan");
    let ee = jit_engine(&m);
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = PlanarProc::get(&ee).unwrap();
    let sz = unsafe { size.call() } as usize;
    let mut buf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
    let cp = buf.as_mut_ptr() as *mut u8;
    take_host_calls();
    unsafe { init.call(cp, 48000.0) };
    let mut left = Vec::new();
    let (mut pos, mut k) = (0usize, 0usize);
    while pos < total {
        let c = parts[k % parts.len()].min(total - pos);
        k += 1;
        let mut out = vec![0f32; 2 * c];
        unsafe { proc_.call(cp, out.as_mut_ptr(), c as i32) };
        left.extend_from_slice(&out[..c]);
        pos += c;
    }
    let prints = take_host_calls()
        .into_iter()
        .filter_map(|h| match h {
            crate::lower::abi::test_proc::HostCall::Print { label, ts, atoms } if label == "e" => {
                match atoms.as_slice() {
                    [HostAtom::Float(v)] => Some((ts, *v)),
                    a => panic!("env~ printed {:?}", a),
                }
            }
            _ => None,
        })
        .collect();
    (prints, left)
}

/// `powtodb` (`x_acoustics.c`): `f <= 0` -> 0, else `(float)(log((double) f) * (10 / LOGTEN) + 100)`, below 0 -> 0.
fn powtodb(f: f32) -> f32 {
    if f > 0.0 {
        let v = ((f as f64).ln() * (10.0 / std::f64::consts::LN_10) + 100.0) as f32;
        if v > 0.0 {
            v
        } else {
            0.0
        }
    } else {
        0.0
    }
}

/// Pd's `env~ window period` over `x` at block `n`: `env_tilde_new`'s clamps (no window below 1 here), its Hann window
/// (`(1 - cos(i * (2 * 3.14159 / npoints))) / npoints` in double), `env_tilde_perform` at each of the tick's `64 / n`
/// runs in libpd's order (`N >= 4`: lane `l` sums `i = 4 v + l`, then `old + ((a1 + a3) + (a0 + a2))`; `N` = 2:
/// `old + (p0 + p1)`; `N` = 1: `old + p0`), and its clock: one message a tick, at the next tick start, of the tick's
/// last result.
fn env_ref(x: &[f32], n: usize, window: usize, period: usize) -> Vec<(u32, f32)> {
    let period = period.max(window / 32 + 1);
    let rp = if !period.is_multiple_of(n) {
        period + n - period % n
    } else {
        period
    };
    let r = 1.0f64 / window as f64;
    #[allow(clippy::approx_constant)]
    let c = 6.28318f64 * r;
    let mut buf: Vec<f32> = (0..window)
        .map(|i| ((1.0 - (i as f64 * c).cos()) * r) as f32)
        .collect();
    buf.extend([0.0; 64]);
    let mut sum = [0f32; 33];
    let mut phase = 0i64;
    let mut out = Vec::new();
    for (t, tick) in x.as_chunks::<64>().0.iter().enumerate() {
        let mut fired = None;
        for inp in tick.chunks_exact(n) {
            let mut count = phase as usize;
            let mut j = 0;
            while count < window {
                let p = |i: usize| (inp[n - 1 - i] * inp[n - 1 - i]) * buf[count + i];
                sum[j] = match n {
                    1 => sum[j] + p(0),
                    2 => sum[j] + (p(0) + p(1)),
                    _ => {
                        let mut a = [0f32; 4];
                        for i in 0..n {
                            a[i % 4] += p(i);
                        }
                        sum[j] + ((a[1] + a[3]) + (a[0] + a[2]))
                    }
                };
                count += rp;
                j += 1;
            }
            sum[j] = 0.0;
            phase -= n as i64;
            if phase < 0 {
                fired = Some(sum[0]);
                let (mut count, mut j) = (rp, 0);
                while count < window {
                    sum[j] = sum[j + 1];
                    count += rp;
                    j += 1;
                }
                sum[j] = 0.0;
                phase = (rp - n) as i64;
            }
        }
        if let Some(v) = fired {
            out.push((64 * (t as u32 + 1), powtodb(v)));
        }
    }
    out
}

fn bits(v: &[(u32, f32)]) -> Vec<(u32, u32)> {
    v.iter().map(|(t, x)| (*t, x.to_bits())).collect()
}

/// `text`'s prints are `env_ref` of its left channel at block `n`, in every mode and host partition.
fn check(text: &str, n: usize, window: usize, period: usize, total: usize, what: &str) {
    for mode in MODES {
        for parts in PARTS {
            let (got, left) = run(text, mode, total, parts);
            let want = env_ref(&left[..total / 64 * 64], n, window, period);
            assert!(want.len() > 4, "{}: {:?}", what, want);
            // the last tick's message leaves after the run
            let want: Vec<(u32, f32)> = want
                .into_iter()
                .filter(|p| (p.0 as usize) < total)
                .collect();
            let ctx = format!("{} {:?} parts {:?}", what, mode, parts);
            assert_eq!(
                bits(&got),
                bits(&want),
                "{}: got {:?} want {:?}",
                ctx,
                got,
                want
            );
        }
    }
}

#[test]
fn env_below_one_tick_is_pds_perform_over_each_run_bit_for_bit() {
    // (window, period): a period of several ticks, a period below one tick (several results a tick, the last one
    // leaves), and a period no multiple of `N` (rounded up)
    for n in [1usize, 2, 4, 8, 16, 32] {
        for (w, p) in [(256usize, 128usize), (32, 16), (128, 50), (64, 6)] {
            let what = format!("block~ {} env~ {} {}", n, w, p);
            check(&flat(n, &format!("{} {}", w, p)), n, w, p, 2048, &what);
        }
    }
}

#[test]
fn env_below_one_tick_sends_once_a_tick() {
    // `env~ 32 16` at `block~ 16`: four results a tick, one message a tick from the first tick
    for mode in MODES {
        let (got, _) = run(&flat(16, "32 16"), mode, 1024, &[64]);
        let ts: Vec<u32> = got.iter().map(|p| p.0).collect();
        assert_eq!(
            ts,
            (1..16).map(|t| 64 * t).collect::<Vec<u32>>(),
            "{:?}",
            mode
        );
    }
}

#[test]
fn env_in_a_nested_canvas_below_one_tick_runs_at_its_own_block() {
    // `pd n` (`block~ 4`, or no `block~`: the owner's 16) inside `pd s` (`block~ 16`)
    let nested = |inner: &str| {
        patch(&format!(
            "#X obj 10 10 inlet~;\n#X obj 10 70 outlet;\n#X obj 100 10 block~ 16;\n#N canvas 0 0 450 300 n 0;\n\
             #X obj 10 10 inlet~;\n#X obj 10 40 env~ 64 24;\n#X obj 10 70 outlet;\n{}#X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n#X restore 10 40 pd n;\n#X connect 0 0 3 0;\n#X connect 3 0 1 0;\n",
            inner
        ))
    };
    check(
        &nested("#X obj 100 10 block~ 4;\n"),
        4,
        64,
        24,
        2048,
        "block~ 4 in block~ 16",
    );
    check(
        &nested(""),
        16,
        64,
        24,
        2048,
        "a plain sub-patch of block~ 16",
    );
}
