//! `fft~` / `ifft~` / `rfft~` / `rifft~` (`lower/unit/fft.rs`) and `framp~` (`lower/unit/framp.rs`): the emitted
//! kernels against a naive DFT and Pd's own loop, the kernel's float type per mode, the refusals by text, and a
//! patch's tick-start delivery of host messages.
use super::super::*;
use super::fft::{emit_fft, emit_rfft, emit_rifft};
use super::unit_tests::{bits, ir_text, module, render, HEAD, MODES, SR};
use super::{KernelFloat, UnitCall};
use crate::compile::{with_lowering_precision, Precision};
use inkwell::targets::{InitializationConfig, Target};
use inkwell::OptimizationLevel;
use pdlang_front::ids::InletIdx;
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
        None,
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

/// `tests/tools/sweep.py`'s SNR over the packed result: `10 log10(sum ref^2 / sum err^2)`, infinite when equal.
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
    module(&ctx, text, mode).expect_err("refused").into_text()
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
        // (these `block~` boxes sit in the root canvas, the toplevel whose tick length they would set)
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
    for class in ["fft~", "ifft~", "rfft~", "rifft~", "framp~"] {
        let e = refusal(&osc_unit(class, ""), CompatMode::Hvcc);
        assert!(
            e.contains(&format!("unsupported object class '{}'", class))
                || e.contains(&format!("`{}`", class)),
            "{}: {}",
            class,
            e
        );
    }
}

type Ev = Result<(u32, f64, Vec<f32>), usize>;

/// JIT `text` and run the events: `Err(n)` processes `n` samples, `Ok((hash, ms, atoms))` is a host message
/// (`pdlang_send` to the input entry with that hash).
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
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = crate::lower::abi::test_proc::PlanarProc::get(&ee).unwrap();
    let send = crate::lower::test_send::HostSend::get(&ee).expect("exported");
    let sz = unsafe { size.call() } as usize;
    let mut buf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
    let cp = buf.as_mut_ptr() as *mut u8;
    unsafe { init.call(cp, SR) };
    let (mut l, mut r) = (Vec::new(), Vec::new());
    for e in evs {
        match e {
            Ok((h, ms, a)) => {
                unsafe { send.send_hash(cp, *h, *ms, a) };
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
        // without the unit, pdlang mode delivers a host message at its own sample (the rule the unit gives up)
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

// ---- rfft~, rifft~, framp~ ----

type Ptr4 = unsafe extern "C" fn(*mut f32, *mut f32, *mut f32, *mut f32);

/// JIT a function of four binary32 pointers whose body `emit` writes, and call it with `args` (unused ones null).
fn jit4(
    emit: impl for<'c> FnOnce(&'c Context, &Module<'c>, &Builder<'c>, [PointerValue<'c>; 4]),
    args: [*mut f32; 4],
) {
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
    emit(&ctx, &m, &builder, [p(0), p(1), p(2), p(3)]);
    builder.build_return(None).unwrap();
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    let k = unsafe { ee.get_function::<Ptr4>("kernel") }.unwrap();
    unsafe { k.call(args[0], args[1], args[2], args[3]) };
}

/// JIT `emit_rfft` over `n` points: `(real outlet, imaginary outlet)`.
fn run_rfft(float: KernelFloat, n: usize, x: &[f32]) -> (Vec<f32>, Vec<f32>) {
    let (mut a, mut b) = (vec![f32::NAN; n], vec![f32::NAN; n]);
    let mut input = x.to_vec();
    jit4(
        |ctx, m, bl, p| emit_rfft(ctx, m, bl, float, (n, None), p[0], [p[1], p[2]]),
        [
            input.as_mut_ptr(),
            a.as_mut_ptr(),
            b.as_mut_ptr(),
            std::ptr::null_mut(),
        ],
    );
    (a, b)
}

/// JIT `emit_rifft` over `n` points.
fn run_rifft(float: KernelFloat, n: usize, re: &[f32], im: &[f32]) -> Vec<f32> {
    let mut out = vec![f32::NAN; n];
    let (mut r, mut i) = (re.to_vec(), im.to_vec());
    jit4(
        |ctx, m, bl, p| emit_rifft(ctx, m, bl, float, (n, None), [p[0], p[1]], p[2]),
        [
            r.as_mut_ptr(),
            i.as_mut_ptr(),
            out.as_mut_ptr(),
            std::ptr::null_mut(),
        ],
    );
    out
}

/// JIT the body of `framp~` over the 64-sample tick: `(frequency, amplitude)` of the spectrum `(re, im)`.
fn run_framp(re: &[f32], im: &[f32]) -> (Vec<f32>, Vec<f32>) {
    let (mut f, mut a) = (vec![f32::NAN; 64], vec![f32::NAN; 64]);
    let (mut r, mut i) = (re.to_vec(), im.to_vec());
    jit4(
        |ctx, m, bl, p| {
            super::framp::framp_body(&UnitCall {
                ctx,
                module: m,
                builder: bl,
                float: KernelFloat::F64,
                n: 64,
                scratch: None,
                ins: &[p[0], p[1]],
                outs: &[p[2], p[3]],
            })
        },
        [
            r.as_mut_ptr(),
            i.as_mut_ptr(),
            f.as_mut_ptr(),
            a.as_mut_ptr(),
        ],
    );
    (f, a)
}

/// What `rfft~` writes for the real signal `x`: the DFT's bins `0..=n/2` of the real part and `1..n/2` of the imaginary
/// part, zeros elsewhere (`src/d_fft.c:192-230`).
fn packed_rdft(x: &[f32]) -> (Vec<f32>, Vec<f32>) {
    let n = x.len();
    let (re, im) = naive(false, x, &vec![0f32; n]);
    let (mut a, mut b) = (vec![0f32; n], vec![0f32; n]);
    a[..=n / 2].copy_from_slice(&re[..=n / 2]);
    b[1..n / 2].copy_from_slice(&im[1..n / 2]);
    (a, b)
}

/// What `rifft~` writes for the half spectrum `(re, im)`: `x[j] = re[0] + re[n/2] (-1)^j + 2 sum_k (re[k] cos t - im[k]
/// sin t)`, `t = 2 pi j k / n`, from Ooura's `rdft` inverse and Pd's doubling (`src/d_fft_fftsg.c:209-229`), in f64.
fn packed_irdft(re: &[f32], im: &[f32]) -> Vec<f32> {
    let n = re.len();
    (0..n)
        .map(|j| {
            let sign = if j % 2 == 0 { 1.0 } else { -1.0 };
            let mut s = re[0] as f64 + re[n / 2] as f64 * sign;
            for k in 1..n / 2 {
                let t = 2.0 * std::f64::consts::PI * ((j * k) % n) as f64 / n as f64;
                s += 2.0 * (re[k] as f64 * t.cos() - im[k] as f64 * t.sin());
            }
            s as f32
        })
        .collect()
}

fn zeros(n: usize) -> Vec<f32> {
    vec![0f32; n]
}

#[test]
fn rfft_kernel_matches_a_naive_dft_and_packs_like_pd() {
    for n in [64usize, 1024] {
        for (name, x, _) in signals(n) {
            let want = packed_rdft(&x);
            let d = run_rfft(KernelFloat::F64, n, &x);
            let db = snr(&want, &d);
            assert!(db >= 200.0, "f64 rfft, n {} {}: {} dB", n, name, db);
            let s = run_rfft(KernelFloat::F32, n, &x);
            let db = snr(&want, &s);
            assert!(db >= 130.0, "f32 rfft, n {} {}: {} dB", n, name, db);
            // the packed layout, bit for bit: zeros above bin n/2 in the real outlet, and in the imaginary outlet
            // at bins 0 and n/2 and above
            for out in [&d, &s] {
                assert!(
                    out.0[n / 2 + 1..].iter().all(|v| v.to_bits() == 0),
                    "{}",
                    name
                );
                assert_eq!(out.1[0].to_bits(), 0, "{}", name);
                assert!(out.1[n / 2..].iter().all(|v| v.to_bits() == 0), "{}", name);
            }
        }
    }
}

#[test]
fn rfft_of_a_constant_is_bin_zero_only() {
    // bin 0 is the sum (64 x 0.5 = 32), bin n/2 of an alternating signal is its sum with the sign (real only)
    for float in [KernelFloat::F64, KernelFloat::F32] {
        let (re, im) = run_rfft(float, 64, &[0.5f32; 64]);
        assert_eq!(re[0], 32.0, "{:?}", float);
        assert!(re[1..].iter().all(|v| *v == 0.0), "{:?}", float);
        assert!(im.iter().all(|v| *v == 0.0), "{:?}", float);
        let alt: Vec<f32> = (0..64)
            .map(|i| if i % 2 == 0 { 1.0 } else { -1.0 })
            .collect();
        let (re, im) = run_rfft(float, 64, &alt);
        assert_eq!(re[32], 64.0, "{:?}", float);
        assert!(re[..32].iter().all(|v| *v == 0.0), "{:?}", float);
        assert!(re[33..].iter().all(|v| *v == 0.0), "{:?}", float);
        assert!(im.iter().all(|v| *v == 0.0), "{:?}", float);
    }
}

#[test]
fn rifft_kernel_matches_the_hermitian_inverse() {
    for n in [64usize, 1024] {
        for (name, re, im) in signals(n) {
            // the noise above bin n/2 and in the imaginary parts of bins 0 and n/2 is ignored by Pd and by the kernel
            let want = (packed_irdft(&re, &im), zeros(n));
            let d = (run_rifft(KernelFloat::F64, n, &re, &im), zeros(n));
            let db = snr(&want, &d);
            assert!(db >= 200.0, "f64 rifft, n {} {}: {} dB", n, name, db);
            let s = (run_rifft(KernelFloat::F32, n, &re, &im), zeros(n));
            let db = snr(&want, &s);
            assert!(db >= 130.0, "f32 rifft, n {} {}: {} dB", n, name, db);
        }
    }
}

#[test]
fn rifft_ignores_what_pd_ignores() {
    // bins above n/2 and the imaginary parts of bins 0 and n/2 do not change the output
    let (re, im) = (noise(64, 31), noise(64, 32));
    let (mut re2, mut im2) = (re.clone(), im.clone());
    for v in &mut re2[33..] {
        *v = 99.0;
    }
    for v in &mut im2[33..] {
        *v = -77.0;
    }
    im2[0] = 5.0;
    im2[32] = -5.0;
    for float in [KernelFloat::F64, KernelFloat::F32] {
        let a = run_rifft(float, 64, &re, &im);
        let b = run_rifft(float, 64, &re2, &im2);
        assert_eq!(bits(&a), bits(&b), "{:?}", float);
    }
}

#[test]
fn rfft_then_rifft_is_n_times_the_signal() {
    for float in [KernelFloat::F64, KernelFloat::F32] {
        for n in [64usize, 256] {
            let x = noise(n, 41);
            let (re, im) = run_rfft(float, n, &x);
            let y = run_rifft(float, n, &re, &im);
            let want = (x.iter().map(|v| v * n as f32).collect::<Vec<_>>(), zeros(n));
            assert!(snr(&want, &(y, zeros(n))) > 130.0, "{:?} n {}", float, n);
        }
    }
}

/// Pd's `sigframp_perform` + `sigsqrt_perform` (`src/d_fft.c:344-380`, `src/d_math.c:295`), the loop as written, over a
/// vector of `len` samples (Pd runs the loop over `len / 2`).
pub(super) fn framp_ref(re: &[f32], im: &[f32]) -> (Vec<f32>, Vec<f32>) {
    let len = re.len();
    let mut n = len / 2;
    let (mut freq, mut amp) = (vec![0f32; len], vec![0f32; len]);
    // Pd starts both `last` values at 0; the first pass overwrites them from `current` before they are read
    let (mut lastreal, mut currentreal, mut nextreal): (f32, f32, f32);
    let (mut lastimag, mut currentimag, mut nextimag): (f32, f32, f32);
    (currentreal, nextreal) = (re[0], re[1]);
    (currentimag, nextimag) = (im[0], im[1]);
    let mut m = n + 1;
    let mut fbin = 1f32;
    let oneovern2 = 1f32 / (n as f32 * n as f32);
    let (mut ip, mut op) = (2usize, 1usize);
    n -= 2;
    while n > 0 {
        n -= 1;
        lastreal = currentreal;
        currentreal = nextreal;
        nextreal = re[ip];
        lastimag = currentimag;
        currentimag = nextimag;
        nextimag = im[ip];
        ip += 1;
        let r = currentreal - 0.5f32 * (lastreal + nextreal);
        let i = currentimag - 0.5f32 * (lastimag + nextimag);
        let mut pow = r * r + i * i;
        let f;
        if pow as f64 > 1e-19 {
            let detune = ((lastreal - nextreal) * r + (lastimag - nextimag) * i) / (2.0f32 * pow);
            if detune > 2.0 || detune < -2.0 {
                pow = 0.0;
                f = 0.0;
            } else {
                f = fbin + detune;
            }
        } else {
            pow = 0.0;
            f = 0.0;
        }
        freq[op] = f;
        amp[op] = oneovern2 * pow;
        op += 1;
        fbin += 1.0;
    }
    while m > 0 {
        m -= 1;
        amp[op] = 0.0;
        freq[op] = 0.0;
        op += 1;
    }
    for v in &mut amp[..len / 2] {
        *v = if *v < 0.0 { 0.0 } else { v.sqrt() };
    }
    (freq, amp)
}

#[test]
fn framp_is_pds_loop_bit_for_bit() {
    let sine_spec = packed_rdft(&signals(64)[1].1);
    let scaled =
        |s: f32, seed: u32| -> Vec<f32> { noise(64, seed).iter().map(|v| v * s).collect() };
    let mut cases: Vec<(&str, Vec<f32>, Vec<f32>)> = vec![
        ("sine spectrum", sine_spec.0, sine_spec.1),
        ("noise", noise(64, 51), noise(64, 52)),
        ("silence", zeros(64), zeros(64)),
        // pow around the 1e-19 threshold: 1e-10 .. 1e-9 amplitudes give pow of 1e-20 .. 1e-18
        ("faint", scaled(3e-10, 53), scaled(3e-10, 54)),
        ("real only", noise(64, 55), zeros(64)),
    ];
    // a spectrum that is flat but for one bin: detune stays inside (-2, 2) next to the peak and outside beyond
    let mut spike = zeros(64);
    spike[10] = 4.0;
    spike[11] = 1.0;
    cases.push(("spike", spike, zeros(64)));
    let (mut zero_amp, mut live_amp) = (false, false);
    for (name, re, im) in &cases {
        let want = framp_ref(re, im);
        let got = run_framp(re, im);
        assert_eq!(bits(&got.0), bits(&want.0), "{}: frequency outlet", name);
        assert_eq!(bits(&got.1), bits(&want.1), "{}: amplitude outlet", name);
        // sample 0 and the second half are zero in both outlets
        for out in [&got.0, &got.1] {
            assert!(out[31..].iter().all(|v| v.to_bits() == 0), "{}", name);
            assert_eq!(out[0].to_bits(), 0, "{}", name);
        }
        zero_amp |= got.1[1..31].contains(&0.0);
        live_amp |= got.1[1..31].iter().any(|v| *v != 0.0);
    }
    // the cases reach both the live and the silent branch of `pow > 1e-19`
    assert!(zero_amp && live_amp);
}

#[test]
fn framp_of_a_spectrum_peak_finds_its_frequency() {
    // a sine of 5.37 bins: its half spectrum's peak neighbourhood gives a frequency near 5.37
    let (re, im) = packed_rdft(&signals(64)[1].1);
    let (f, a) = run_framp(&re, &im);
    let peak = (1..31).max_by(|x, y| a[*x].total_cmp(&a[*y])).unwrap();
    assert!(
        (f[peak] - 5.37).abs() < 0.2,
        "frequency {} at bin {}",
        f[peak],
        peak
    );
}

/// `class` with the unit's inlets fed by `osc~ 1234` (inlet 0) and `osc~ 700` (inlet 1, when it has one).
fn unit_of_oscs(class: &str, two_in: bool) -> String {
    let mut s = format!(
        "{}#X obj 10 10 osc~ 1234;\n#X obj 10 50 {};\n#X obj 10 90 dac~;\n#X obj 80 10 osc~ 700;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        HEAD, class
    );
    if two_in {
        s.push_str("#X connect 3 0 1 1;\n");
    }
    s
}

/// The two oscillators' first tick, by the patch without a unit.
fn osc_ticks() -> (Vec<f32>, Vec<f32>) {
    let plain = format!(
        "{}#X obj 10 10 osc~ 1234;\n#X obj 80 10 osc~ 700;\n#X obj 10 90 dac~;\n\
         #X connect 0 0 2 0;\n#X connect 1 0 2 1;\n",
        HEAD
    );
    let r = render(&plain, CompatMode::Libpd, &[64]);
    (r[0].0.clone(), r[0].1.clone())
}

#[test]
fn rfft_and_rifft_patches_are_the_transforms_in_both_modes() {
    let (x, y) = osc_ticks();
    for mode in MODES {
        // rfft~ of osc~ 1234: both outlets, to the two channels
        let text = format!(
            "{}#X obj 10 10 osc~ 1234;\n#X obj 10 50 rfft~;\n#X obj 10 90 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 2 1;\n",
            HEAD
        );
        let got = render(&text, mode, &[64]);
        let want = packed_rdft(&x);
        let db = snr(&want, &(got[0].0.clone(), got[0].1.clone()));
        assert!(db >= bar(mode), "rfft~ {:?}: {} dB", mode, db);
        assert!(got[0].0[..=32].iter().any(|v| v.abs() > 1.0), "audible");
        assert!(
            got[0].0[33..].iter().all(|v| v.to_bits() == 0),
            "{:?}",
            mode
        );
        assert!(
            got[0].1[32..].iter().all(|v| v.to_bits() == 0),
            "{:?}",
            mode
        );
        assert_eq!(got[0].1[0].to_bits(), 0, "{:?}", mode);
        // rifft~ with osc~ 1234 as the real parts and osc~ 700 as the imaginary ones
        let got = render(&unit_of_oscs("rifft~", true), mode, &[64]);
        let want = (packed_irdft(&x, &y), got[0].1.clone());
        let db = snr(&want, &(got[0].0.clone(), got[0].1.clone()));
        assert!(db >= bar(mode), "rifft~ {:?}: {} dB", mode, db);
        // the second outlet of rfft~ is an outlet, not a copy of the first: a one-inlet class has one inlet only
        let one = render(&unit_of_oscs("rifft~", false), mode, &[64]);
        let want = packed_irdft(&x, &zeros(64));
        let db = snr(&(want, zeros(64)), &(one[0].0.clone(), zeros(64)));
        assert!(
            db >= bar(mode),
            "rifft~, no imaginary part, {:?}: {} dB",
            mode,
            db
        );
    }
}

#[test]
fn framp_patch_is_pds_loop_over_the_spectrum_of_the_osc() {
    // osc~ -> rfft~ -> framp~ (real and imaginary outlets into the two inlets) -> dac~ (frequency, amplitude)
    let spectrum = format!(
        "{}#X obj 10 10 osc~ 1234;\n#X obj 10 50 rfft~;\n#X obj 10 90 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 2 1;\n",
        HEAD
    );
    let full = format!(
        "{}#X obj 10 10 osc~ 1234;\n#X obj 10 50 rfft~;\n#X obj 10 70 framp~;\n#X obj 10 90 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 2 1;\n#X connect 2 0 3 0;\n\
         #X connect 2 1 3 1;\n",
        HEAD
    );
    for mode in MODES {
        // the spectrum framp~ reads is the binary64 transform's in both modes (a patch with framp~ keeps it in pdlang
        // mode), which the patch without framp~ renders in libpd mode
        let s = render(&spectrum, CompatMode::Libpd, &[128]);
        let got = render(&full, mode, &[128]);
        for t in 0..2 {
            let r = t * 64..t * 64 + 64;
            let want = framp_ref(&s[0].0[r.clone()], &s[0].1[r.clone()]);
            assert_eq!(
                bits(&got[0].0[r.clone()]),
                bits(&want.0),
                "{:?} tick {}",
                mode,
                t
            );
            assert_eq!(bits(&got[0].1[r]), bits(&want.1), "{:?} tick {}", mode, t);
        }
        assert!(got[0].1[1..31].iter().any(|v| *v != 0.0), "audible");
    }
}

/// `osc~ 1234 -> class -> dac~`: the unit's outlets to as many dac inlets as it has, both inlets of the two-inlet
/// classes fed by `osc~` and the first oscillator.
fn class_text(class: &str) -> String {
    let outs = if class == "rifft~" { 1 } else { 2 };
    let mut s = unit_of_oscs(class, class != "rfft~");
    if outs == 2 {
        s.push_str("#X connect 1 1 2 1;\n");
    }
    s
}

#[test]
fn the_kernel_float_of_the_real_transforms_follows_the_mode_and_the_precision() {
    let has = |t: &str, f: &str| t.contains(&format!("pdlang_fft_tw64_{}", f));
    for class in ["rfft~", "rifft~"] {
        let text = class_text(class);
        let lp = ir_text(&text, CompatMode::Libpd);
        assert!(has(&lp, "f64") && !has(&lp, "f32"), "{} libpd mode", class);
        let pd = ir_text(&text, CompatMode::Pdlang);
        assert!(has(&pd, "f32") && !has(&pd, "f64"), "{} pdlang mode", class);
        let single =
            with_lowering_precision(Precision::Single, || ir_text(&text, CompatMode::Libpd));
        assert!(
            has(&single, "f32") && !has(&single, "f64"),
            "{} single",
            class
        );
        for t in [&lp, &pd, &single] {
            for lib in ["@cos", "@sin", "llvm.cos", "llvm.sin", "@pow"] {
                assert!(!t.contains(lib), "{}: {}", class, lib);
            }
        }
    }
    // framp~ is binary32 in every mode: no transform table, a binary32 square root, and no double arithmetic but the
    // one comparison of `pow` with 1e-19
    let text = class_text("framp~");
    let lp = ir_text(&text, CompatMode::Libpd);
    let pd = ir_text(&text, CompatMode::Pdlang);
    let single = with_lowering_precision(Precision::Single, || ir_text(&text, CompatMode::Libpd));
    for t in [&lp, &pd, &single] {
        assert!(!t.contains("pdlang_fft_tw") && t.contains("llvm.sqrt.f32"));
        assert!(t.contains("fpext float"), "the double comparison of pow");
    }
}

/// `osc~ -> rfft~ -> framp~ -> rifft~` and `osc~ -> fft~ -> ifft~`, all four transforms of the family beside one `framp~`
/// (`with_framp`), or the same chains with `framp~` left out of the first one.
fn transforms_beside_framp(with_framp: bool) -> String {
    let (middle, wires) = if with_framp {
        (
            "#X obj 10 70 framp~;\n",
            "#X connect 1 0 2 0;\n#X connect 1 1 2 1;\n#X connect 2 0 3 0;\n#X connect 2 1 3 1;\n",
        )
    } else {
        (
            "#X obj 10 70 +~;\n",
            "#X connect 1 0 2 0;\n#X connect 1 1 2 1;\n#X connect 2 0 3 0;\n#X connect 1 1 3 1;\n",
        )
    };
    format!(
        "{}#X obj 10 10 osc~ 1234;\n#X obj 10 50 rfft~;\n{}#X obj 10 90 rifft~;\n#X obj 110 10 osc~ 777;\n\
         #X obj 110 50 fft~;\n#X obj 110 90 ifft~;\n#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n{}\
         #X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 5 1 6 1;\n#X connect 3 0 7 0;\n#X connect 6 0 7 1;\n",
        HEAD, middle, wires
    )
}

/// Whether `ir` holds the binary64 / binary32 transform tables (`f`: "f64" / "f32").
fn has_table(ir: &str, f: &str) -> bool {
    ir.contains(&format!("pdlang_fft_tw64_{}", f))
}

#[test]
fn a_patch_with_framp_plans_binary64_transforms_in_pdlang_mode() {
    // every transform of the family beside the `framp~`, in libpd mode as well
    let text = transforms_beside_framp(true);
    for mode in MODES {
        let t = ir_text(&text, mode);
        assert!(has_table(&t, "f64") && !has_table(&t, "f32"), "{:?}", mode);
    }
}

#[test]
fn a_patch_without_framp_plans_binary32_transforms_in_pdlang_mode() {
    let text = transforms_beside_framp(false);
    let t = ir_text(&text, CompatMode::Pdlang);
    assert!(has_table(&t, "f32") && !has_table(&t, "f64"));
    let t = ir_text(&text, CompatMode::Libpd);
    assert!(has_table(&t, "f64") && !has_table(&t, "f32"), "libpd mode");
}

#[test]
fn single_precision_plans_binary32_transforms_beside_framp() {
    let text = transforms_beside_framp(true);
    for mode in MODES {
        let t = with_lowering_precision(Precision::Single, || ir_text(&text, mode));
        assert!(has_table(&t, "f32") && !has_table(&t, "f64"), "{:?}", mode);
    }
}

#[test]
fn the_new_classes_build_under_single_precision() {
    for class in ["rfft~", "rifft~", "framp~"] {
        for mode in MODES {
            let ctx = Context::create();
            with_lowering_precision(Precision::Single, || {
                module(&ctx, &class_text(class), mode).expect("builds")
            });
        }
    }
}

/// `msg` fed by a loadbang into inlet `inlet` of `class`, the other inlet and the dac as `osc_unit`: a float on a signal
/// inlet is a constant signal in the pd modes.
fn float_fed(class: &str, inlet: InletIdx, value: f64) -> String {
    let second = if class == "rifft~" {
        ""
    } else {
        "#X connect 2 1 3 1;\n"
    };
    format!(
        "{}#X obj 10 10 loadbang;\n#X msg 10 30 {};\n#X obj 10 50 {};\n#X obj 10 90 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 {};\n#X connect 2 0 3 0;\n{}",
        HEAD, value, class, inlet, second
    )
}

#[test]
fn a_float_on_the_left_inlet_is_a_constant_signal() {
    for mode in MODES {
        // fft~ / ifft~ / rfft~: the transform of a constant 0.5 over 64 points is bin 0 = 32, all else zero
        for class in ["fft~", "rfft~"] {
            let got = render(&float_fed(class, InletIdx::new(0), 0.5), mode, &[128]);
            for t in 0..2 {
                assert_eq!(got[0].0[64 * t], 32.0, "{} {:?}", class, mode);
                assert!(
                    got[0].0[64 * t + 1..64 * t + 64].iter().all(|v| *v == 0.0),
                    "{} {:?}",
                    class,
                    mode
                );
            }
        }
        // ifft~ of a constant spectrum (0.5 at every bin): the unnormalised sum at sample 0 (32), zero elsewhere
        let got = render(&float_fed("ifft~", InletIdx::new(0), 0.5), mode, &[64]);
        assert_eq!(got[0].0[0], 32.0, "ifft~ {:?}", mode);
        assert!(got[0].0[1..].iter().all(|v| *v == 0.0), "ifft~ {:?}", mode);
        // rifft~: the constant is the real part of every bin 0..=32 (the bins above are not read)
        let got = render(&float_fed("rifft~", InletIdx::new(0), 0.25), mode, &[64]);
        let want = packed_irdft(&[0.25f32; 64], &zeros(64));
        let db = snr(&(want, zeros(64)), &(got[0].0.clone(), zeros(64)));
        assert!(db >= bar(mode), "rifft~ {:?}: {} dB", mode, db);
        // framp~: a constant spectrum has no peak: every bin's re is 0.5 - 0.5 (0.5 + 0.5) = 0, so both outlets are zero
        let got = render(&float_fed("framp~", InletIdx::new(0), 0.5), mode, &[64]);
        assert!(got[0].0.iter().all(|v| *v == 0.0), "framp~ {:?}", mode);
        assert!(got[0].1.iter().all(|v| *v == 0.0), "framp~ {:?}", mode);
        // a float on the right inlet is a constant signal as well (ifft~'s imaginary part, to its second outlet)
        let got = render(&float_fed("ifft~", InletIdx::new(1), 0.5), mode, &[64]);
        assert_eq!(got[0].1[0], 32.0, "ifft~ right {:?}", mode);
        assert!(
            got[0].1[1..].iter().all(|v| *v == 0.0),
            "ifft~ right {:?}",
            mode
        );
    }
}

#[test]
fn a_float_on_a_signal_inlet_stays_refused_in_hvcc_mode() {
    for class in ["fft~", "rfft~", "framp~"] {
        let e = refusal(&float_fed(class, InletIdx::new(0), 0.5), CompatMode::Hvcc);
        assert!(e.contains(class), "{}: {}", class, e);
    }
}

/// The class `class` in `pd sub`, beside `inner` (a `block~` or `switch~`).
fn class_in_sub(class: &str, inner: &str) -> String {
    in_sub(inner).replace("fft~;", &format!("{};", class))
}

#[test]
fn the_real_units_are_refused_where_a_cut_tick_cannot_carry_them() {
    for mode in MODES {
        for class in ["rfft~", "rifft~", "framp~"] {
            // a signal loop through the unit
            let looped = format!(
                "{}#X obj 10 10 osc~ 440;\n#X obj 10 50 +~;\n#X obj 10 70 {};\n#X obj 10 90 *~ 0.5;\n\
                 #X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                 #X connect 3 0 1 1;\n#X connect 3 0 4 0;\n",
                HEAD, class
            );
            assert_eq!(
                refusal(&looped, mode),
                format!(
                    "{} (node 2) is in a signal loop: Pd does not schedule it (DSP loop)",
                    class
                ),
                "{:?}",
                mode
            );
            let e = refusal(&class_in_sub(class, "switch~"), mode);
            assert!(
                e.contains(&format!(
                    "`{}` inside a `switch~` canvas is not built",
                    class
                )),
                "{:?}: {}",
                mode,
                e
            );
            for blk in ["block~ 128", "block~ 32"] {
                let e = refusal(&class_in_sub(class, blk), mode);
                assert!(
                    e.contains("`block~`") && e.contains("reblocks its canvas"),
                    "{:?} {} {}: {}",
                    mode,
                    class,
                    blk,
                    e
                );
            }
        }
    }
}
