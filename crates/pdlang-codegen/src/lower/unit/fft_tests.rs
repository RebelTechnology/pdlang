//! `fft~` / `ifft~` (`lower/unit/fft.rs`): the emitted kernel against a naive DFT, the kernel's float type per mode,
//! the refusals by text, and a patch's tick-start delivery of host messages.
use super::super::*;
use super::fft::emit_fft;
use super::unit_tests::{bits, ir_text, module, render, HEAD, MODES, SR};
use super::KernelFloat;
use crate::compile::{with_lowering_precision, Precision};
use inkwell::targets::{InitializationConfig, Target};
use inkwell::OptimizationLevel;
use pdlang_front::pdparse::CompatMode;

type KernelFn = unsafe extern "C" fn(*const f32, *const f32, *mut f32, *mut f32);

/// JIT `emit_fft` alone over `n` points and run it on `(re, im)`.
fn run_kernel(
    float: KernelFloat,
    n: usize,
    inverse: bool,
    re: &[f32],
    im: &[f32],
) -> (Vec<f32>, Vec<f32>) {
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = ctx.create_module("k");
    let builder = ctx.create_builder();
    let ptr = ctx.ptr_type(AddressSpace::default());
    let f = m.add_function(
        "kernel",
        ctx.void_type()
            .fn_type(&[ptr.into(), ptr.into(), ptr.into(), ptr.into()], false),
        None,
    );
    builder.position_at_end(ctx.append_basic_block(f, "entry"));
    let p = |i: u32| f.get_nth_param(i).unwrap().into_pointer_value();
    emit_fft(
        &ctx,
        &m,
        &builder,
        float,
        n,
        inverse,
        [p(0), p(1)],
        [p(2), p(3)],
    );
    builder.build_return(None).unwrap();
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    let k = unsafe { ee.get_function::<KernelFn>("kernel") }.unwrap();
    let (mut ore, mut oim) = (vec![f32::NAN; n], vec![f32::NAN; n]);
    unsafe { k.call(re.as_ptr(), im.as_ptr(), ore.as_mut_ptr(), oim.as_mut_ptr()) };
    (ore, oim)
}

/// The DFT of `(re, im)` by definition, in f64, rounded to binary32 as Pd's output is.
fn naive(inverse: bool, re: &[f32], im: &[f32]) -> (Vec<f32>, Vec<f32>) {
    let n = re.len();
    let sign = if inverse { 1.0 } else { -1.0 };
    let (mut ore, mut oim) = (vec![0f32; n], vec![0f32; n]);
    for k in 0..n {
        let (mut sr, mut si) = (0f64, 0f64);
        for j in 0..n {
            let a = sign * 2.0 * std::f64::consts::PI * ((j * k) % n) as f64 / n as f64;
            let (c, s) = (a.cos(), a.sin());
            let (xr, xi) = (re[j] as f64, im[j] as f64);
            sr += xr * c - xi * s;
            si += xr * s + xi * c;
        }
        ore[k] = sr as f32;
        oim[k] = si as f32;
    }
    (ore, oim)
}

/// `harness/sweep.py`'s SNR over the packed result: `10 log10(sum ref^2 / sum err^2)`, infinite when equal.
fn snr(want: &(Vec<f32>, Vec<f32>), got: &(Vec<f32>, Vec<f32>)) -> f64 {
    let (mut sig, mut err) = (0f64, 0f64);
    for (w, g) in want.0.iter().chain(&want.1).zip(got.0.iter().chain(&got.1)) {
        sig += (*w as f64) * (*w as f64);
        err += (*w as f64 - *g as f64).powi(2);
    }
    if err == 0.0 {
        f64::INFINITY
    } else {
        10.0 * (sig / err).log10()
    }
}

/// A deterministic noise vector in [-1, 1).
fn noise(n: usize, seed: u32) -> Vec<f32> {
    let mut x = seed;
    (0..n)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            (x as f64 / 2f64.powi(31) - 1.0) as f32
        })
        .collect()
}

/// The input signals of the kernel tests: noise, a sine between bins, Hann-windowed noise, a sine plus 1e-5 noise.
fn signals(n: usize) -> Vec<(&'static str, Vec<f32>, Vec<f32>)> {
    let sine = |f: f64| -> Vec<f32> {
        (0..n)
            .map(|i| (2.0 * std::f64::consts::PI * f * i as f64 / n as f64).sin() as f32)
            .collect()
    };
    let hann: Vec<f32> = noise(n, 7)
        .iter()
        .enumerate()
        .map(|(i, x)| {
            let w = 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / n as f64).cos();
            (*x as f64 * w) as f32
        })
        .collect();
    let tiny: Vec<f32> = sine(5.3)
        .iter()
        .zip(noise(n, 11))
        .map(|(s, e)| s + 1e-5 * e)
        .collect();
    vec![
        ("noise", noise(n, 1), noise(n, 2)),
        ("sine", sine(5.37), noise(n, 3)),
        ("hann", hann, noise(n, 5)),
        ("sine+noise", tiny, sine(2.2)),
    ]
}

#[test]
fn kernel_matches_a_naive_dft() {
    for n in [64usize, 1024] {
        for inverse in [false, true] {
            for (name, re, im) in signals(n) {
                let want = naive(inverse, &re, &im);
                let d = run_kernel(KernelFloat::F64, n, inverse, &re, &im);
                assert_eq!(
                    snr(&want, &d),
                    f64::INFINITY,
                    "f64 kernel, n {} inverse {} {}",
                    n,
                    inverse,
                    name
                );
                let s = run_kernel(KernelFloat::F32, n, inverse, &re, &im);
                let db = snr(&want, &s);
                assert!(
                    db >= 135.0,
                    "f32 kernel, n {} inverse {} {}: {} dB",
                    n,
                    inverse,
                    name,
                    db
                );
            }
        }
    }
}

#[test]
fn kernel_is_the_inverse_of_its_inverse_up_to_n() {
    // ifft(fft(x)) = n x, both unnormalised, as in Pd.
    for n in [64usize, 256] {
        let (re, im) = (noise(n, 21), noise(n, 22));
        let (fr, fi) = run_kernel(KernelFloat::F64, n, false, &re, &im);
        let (br, bi) = run_kernel(KernelFloat::F64, n, true, &fr, &fi);
        let want = (
            re.iter().map(|x| x * n as f32).collect::<Vec<_>>(),
            im.iter().map(|x| x * n as f32).collect::<Vec<_>>(),
        );
        assert!(snr(&want, &(br, bi)) > 130.0, "n {}", n);
    }
}

/// The SNR a patch's render must reach against the DFT of its input, rounded to binary32. pdlang mode's binary32
/// kernel is at 135 dB or more (the kernel tests). libpd mode's binary64 kernel is the rounded DFT except where a
/// result is so near zero that two binary64 algorithms round it to different binary32 neighbours: 330 dB on these
/// patches, 250 as the bar.
fn bar(mode: CompatMode) -> f64 {
    if mode == CompatMode::Libpd {
        250.0
    } else {
        135.0
    }
}

/// `osc~ 1234 -> [fft~|ifft~] -> dac~`, the right inlet as given.
fn osc_unit(class: &str, right: &str) -> String {
    format!(
        "{}#X obj 10 10 osc~ 1234;\n#X obj 10 50 {};\n#X obj 10 90 dac~;\n{}\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 2 1;\n",
        HEAD, class, right
    )
}

#[test]
fn a_unit_patch_is_the_dft_of_the_osc_in_both_modes() {
    for mode in MODES {
        for (class, inverse) in [("fft~", false), ("ifft~", true)] {
            let osc = render(
                &format!(
                    "{}#X obj 10 10 osc~ 1234;\n#X obj 10 90 dac~;\n#X connect 0 0 1 0;\n",
                    HEAD
                ),
                mode,
                &[64],
            );
            let x = &osc[0].0;
            let want = naive(inverse, x, &vec![0f32; 64]);
            let got = render(&osc_unit(class, ""), mode, &[64]);
            let db = snr(&want, &(got[0].0.clone(), got[0].1.clone()));
            assert!(db >= bar(mode), "{} {:?}: {} dB", class, mode, db);
        }
    }
}

#[test]
fn an_unconnected_inlet_reads_zeros() {
    // the same patch with a `sig~ 0` on the right inlet
    let wired = format!(
        "{}#X obj 10 10 osc~ 1234;\n#X obj 10 50 fft~;\n#X obj 10 90 dac~;\n#X obj 80 10 sig~ 0;\n\
         #X connect 0 0 1 0;\n#X connect 3 0 1 1;\n#X connect 1 0 2 0;\n#X connect 1 1 2 1;\n",
        HEAD
    );
    for mode in MODES {
        let a = render(&osc_unit("fft~", ""), mode, &[64, 128]);
        let b = render(&wired, mode, &[64, 128]);
        for (x, y) in a.iter().zip(&b) {
            assert_eq!(bits(&x.0), bits(&y.0), "{:?}", mode);
            assert_eq!(bits(&x.1), bits(&y.1), "{:?}", mode);
        }
        // and the left inlet's absence is zeros too: the output is all zeros
        let none = format!(
            "{}#X obj 10 50 fft~;\n#X obj 10 90 dac~;\n#X connect 0 0 1 0;\n#X connect 0 1 1 1;\n",
            HEAD
        );
        let z = render(&none, mode, &[64]);
        assert!(
            z[0].0.iter().chain(&z[0].1).all(|x| *x == 0.0),
            "{:?}",
            mode
        );
    }
}

#[test]
fn the_kernel_float_follows_the_mode_and_the_precision() {
    let text = osc_unit("fft~", "");
    let has = |t: &str, f: &str| t.contains(&format!("pdlang_fft_tw64_{}", f));
    let lp = ir_text(&text, CompatMode::Libpd);
    assert!(has(&lp, "f64") && !has(&lp, "f32"), "libpd mode: binary64");
    let pd = ir_text(&text, CompatMode::Pdlang);
    assert!(has(&pd, "f32") && !has(&pd, "f64"), "pdlang mode: binary32");
    let single = with_lowering_precision(Precision::Single, || ir_text(&text, CompatMode::Libpd));
    assert!(
        has(&single, "f32") && !has(&single, "f64"),
        "libpd mode under -fprecision=single: binary32"
    );
    // the module calls no maths library function: the twiddles are constants
    for t in [&lp, &pd, &single] {
        for lib in ["@cos", "@sin", "llvm.cos", "llvm.sin", "@pow"] {
            assert!(!t.contains(lib), "{}", lib);
        }
    }
}

fn refusal(text: &str, mode: CompatMode) -> String {
    let ctx = Context::create();
    module(&ctx, text, mode).expect_err("refused")
}

/// `pd sub{osc~ -> fft~ -> dac~, <inner>}`: the unit in a canvas that also holds `inner` (a `block~` or `switch~`).
fn in_sub(inner: &str) -> String {
    format!(
        "{}#N canvas 0 0 450 300 sub 0;\n#X obj 10 10 osc~ 440;\n#X obj 10 50 fft~;\n\
         #X obj 10 90 dac~;\n#X obj 100 10 {};\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 1 1 2 1;\n#X restore 10 50 pd sub;\n",
        HEAD, inner
    )
}

#[test]
fn what_a_cut_tick_cannot_carry_is_refused_by_name() {
    for mode in MODES {
        // a signal loop through the unit
        let looped = format!(
            "{}#X obj 10 10 osc~ 440;\n#X obj 10 50 +~;\n#X obj 10 70 fft~;\n#X obj 10 90 *~ 0.5;\n\
             #X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
             #X connect 3 0 1 1;\n#X connect 3 0 4 0;\n",
            HEAD
        );
        assert_eq!(
            refusal(&looped, mode),
            "fft~ (node 2) is in a signal loop: Pd does not schedule it (DSP loop)",
            "{:?}",
            mode
        );
        // inside a switch~ canvas
        let e = refusal(&in_sub("switch~"), mode);
        assert!(
            e.contains("`fft~` inside a `switch~` canvas is not built"),
            "{:?}: {}",
            mode,
            e
        );
        // in a canvas whose block is not 64
        for blk in ["block~ 128", "block~ 32"] {
            let e = refusal(&in_sub(blk), mode);
            assert!(
                e.contains("`block~`") && e.contains("reblocks its canvas"),
                "{:?} {}: {}",
                mode,
                blk,
                e
            );
        }
        let e = refusal(&in_sub("switch~ 128"), mode);
        assert!(e.contains("a `switch~` that reblocks"), "{:?}: {}", mode, e);
    }
    // a block of 64 is the tick: accepted
    for mode in MODES {
        let ctx = Context::create();
        module(&ctx, &in_sub("block~ 64"), mode).expect("block~ 64 builds");
    }
}

#[test]
fn hvcc_mode_keeps_its_refusal() {
    for class in ["fft~", "ifft~"] {
        let e = refusal(&osc_unit(class, ""), CompatMode::Hvcc);
        assert!(
            e.contains(&format!("unsupported object class '{}'", class))
                || e.contains(&format!("`{}`", class)),
            "{}: {}",
            class,
            e
        );
    }
    // rfft~ and its relatives stay refused in every mode
    for mode in [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang] {
        let e = refusal(&osc_unit("rfft~", ""), mode);
        assert!(e.contains("rfft~"), "{:?}: {}", mode, e);
    }
}

type Ev = Result<(u32, f64, Vec<f32>), usize>;

/// JIT `text` and run the events: `Err(n)` processes `n` samples, `Ok((hash, ms, atoms))` is a host message.
fn run_events(text: &str, mode: CompatMode, evs: &[Ev]) -> (Vec<f32>, Vec<f32>) {
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = module(&ctx, text, mode).expect("builds");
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
    let send = unsafe { ee.get_function::<SendFn>("pdlang_send_message") }.expect("exported");
    let sz = unsafe { size.call() } as usize;
    let mut buf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
    let cp = buf.as_mut_ptr() as *mut u8;
    unsafe { init.call(cp, SR) };
    let (mut l, mut r) = (Vec::new(), Vec::new());
    for e in evs {
        match e {
            Ok((h, ms, a)) => {
                unsafe { send.call(cp, *h, *ms, a.as_ptr(), a.len() as i32) };
            }
            Err(n) => {
                let mut out = vec![0f32; 2 * n];
                unsafe { proc_.call(cp, out.as_mut_ptr(), *n as i32) };
                l.extend_from_slice(&out[..*n]);
                r.extend_from_slice(&out[*n..]);
            }
        }
    }
    (l, r)
}

/// `[r host] -> [sig~] -> [fft~]` left, the `sig~` also straight to the right channel (the tap).
const HOST_TAP: &str = "#N canvas 0 0 450 300 12;\n#X obj 10 10 r host;\n#X obj 10 40 sig~;\n\
    #X obj 10 70 fft~;\n#X obj 10 100 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
    #X connect 2 0 3 0;\n#X connect 1 0 3 1;\n";

/// The same without the unit: the `sig~` straight to both channels.
const HOST_PLAIN: &str = "#N canvas 0 0 450 300 12;\n#X obj 10 10 r host;\n#X obj 10 40 sig~;\n\
    #X obj 10 100 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n";

/// The samples at which `v` changes (and the new value).
fn changes(v: &[f32]) -> Vec<(usize, f32)> {
    (0..v.len())
        .filter(|i| v[*i].to_bits() != if *i == 0 { 0 } else { v[i - 1].to_bits() })
        .map(|i| (i, v[i]))
        .collect()
}

fn host(ms: f64) -> Ev {
    Ok((pdlang_control::control::hv_hash_str("host"), ms, vec![1.0]))
}

/// A host message due `k` samples after a 256-sample call. A patch without a unit takes it at its own sample in
/// pdlang mode. A patch with a unit takes it at a tick start, as libpd mode does: libpd mode at the start of the tick
/// that holds the due sample (256 for `k < 64`, 320 for `k` in [64, 128)), pdlang mode at the first tick start at or
/// after it (320 for `k` in [1, 64], 384 for `k` in [65, 128)). Both agree for a message due at a tick start.
#[test]
fn a_unit_patch_takes_host_messages_at_the_tick_start() {
    for k in [0usize, 1, 37, 63, 64, 100] {
        let ms = k as f64 * 1000.0 / SR;
        let evs = vec![Err(256), host(ms), Err(256)];
        // libpd mode: the start of the tick that holds the due sample; pdlang mode with a unit: the first tick
        // start at or after it
        let holds = 256 + 64 * (k / 64);
        let after = 256 + 64 * k.div_ceil(64);
        let (_, tap) = run_events(HOST_TAP, CompatMode::Pdlang, &evs);
        assert_eq!(changes(&tap), vec![(after, 1.0)], "pdlang, unit, k {}", k);
        let (_, tap) = run_events(HOST_TAP, CompatMode::Libpd, &evs);
        assert_eq!(changes(&tap), vec![(holds, 1.0)], "libpd, unit, k {}", k);
        let (_, tap) = run_events(HOST_PLAIN, CompatMode::Libpd, &evs);
        assert_eq!(changes(&tap), vec![(holds, 1.0)], "libpd, plain, k {}", k);
        // without the unit, pdlang mode delivers at the message's own sample (the K4 rule the unit gives up)
        let (_, plain) = run_events(HOST_PLAIN, CompatMode::Pdlang, &evs);
        assert_eq!(
            changes(&plain),
            vec![(256 + k, 1.0)],
            "pdlang, plain, k {}",
            k
        );
    }
}

#[test]
fn the_transform_sees_the_value_the_tick_started_with() {
    // A message due mid-tick moves the constant at a tick start, so the transform of that whole tick is the transform
    // of a constant: bin 0 only, `64 * v` in the real part, the rest zero; the ticks before it are the transform of 0.
    let evs = vec![Err(256), host(20.0 / SR * 1000.0), Err(192)];
    for (mode, start) in [(CompatMode::Libpd, 256), (CompatMode::Pdlang, 320)] {
        let (re, _) = run_events(HOST_TAP, mode, &evs);
        assert!(re[..start].iter().all(|x| *x == 0.0), "{:?}", mode);
        for t in (start..re.len()).step_by(64) {
            assert_eq!(re[t], 64.0, "{:?} tick at {}", mode, t);
            assert!(
                re[t + 1..t + 64].iter().all(|x| x.abs() < 1e-4),
                "{:?}",
                mode
            );
        }
    }
}

/// `[r fq] -> osc~ -> fft~` to the dac.
const QUEUE_FREQ: &str = "#N canvas 0 0 450 300 12;\n#X obj 10 10 r fq;\n#X obj 10 40 osc~ 300;\n\
    #X obj 10 70 fft~;\n#X obj 10 100 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
    #X connect 2 0 3 0;\n#X connect 2 1 3 1;\n";

/// The same without the unit: the osc~ on both channels.
const QUEUE_PLAIN: &str = "#N canvas 0 0 450 300 12;\n#X obj 10 10 r fq;\n#X obj 10 40 osc~ 300;\n\
    #X obj 10 100 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n";

/// A run-time-queue-fed `osc~` into `fft~` renders in both pd modes: every tick of the unit patch is the transform of
/// the same tick of the patch without the unit, across the frequency change (delivered at a tick start).
#[test]
fn a_queue_fed_osc_renders_through_the_transform() {
    let fq = |ms: f64, v: f32| Ok((pdlang_control::control::hv_hash_str("fq"), ms, vec![v]));
    let evs = vec![
        Err(256),
        fq(0.0, 1500.0),
        Err(256),
        fq(0.0, 345.5),
        Err(128),
    ];
    for mode in MODES {
        let (l, r) = run_events(QUEUE_FREQ, mode, &evs);
        let (x, _) = run_events(QUEUE_PLAIN, mode, &evs);
        assert!(l.iter().any(|v| v.abs() > 1.0), "{:?}: audible", mode);
        for t in 0..x.len() / 64 {
            let (a, b) = (t * 64, t * 64 + 64);
            let want = naive(false, &x[a..b], &[0f32; 64]);
            let got = (l[a..b].to_vec(), r[a..b].to_vec());
            let db = snr(&want, &got);
            assert!(db >= bar(mode), "{:?} tick {}: {} dB", mode, t, db);
        }
    }
}
