//! Cycle 104 (w1-compat, B105 step 1, docs/DESIGN-compat.md): the `-fcompat=libpd|hvcc` value and
//! `phasor~`'s Pd 0.56 step and output rounding in pd mode, against a reference that follows
//! Pd's `d_osc.c` `phasor_perform` (a double phase offset by 3*2^19, `dphase += in * conv` with a
//! float32 product, `out = tf.tf_d - UNITBIT32` stored to a float).

use super::*;
use inkwell::context::Context;
use pdlang_front::pdparse::CompatMode;

/// `phasor~ <args> -> dac~` (both inlets).
fn phasor_pd(args: &str) -> String {
    format!(
        "#N canvas 0 0 300 200 10;\n\
         #X obj 23 21 phasor~{};\n\
         #X obj 23 81 dac~;\n\
         #X connect 0 0 1 0;\n\
         #X connect 0 0 1 1;\n",
        args
    )
}

/// `sig~ <f> -> phasor~ -> dac~`: the signal-rate frequency inlet.
fn sig_phasor_pd(f: &str) -> String {
    format!(
        "#N canvas 0 0 300 200 10;\n\
         #X obj 23 21 sig~ {};\n\
         #X obj 23 51 phasor~;\n\
         #X obj 23 81 dac~;\n\
         #X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n\
         #X connect 1 0 2 1;\n",
        f
    )
}

/// `loadbang -> [<f>( -> phasor~ -> dac~`: a message-driven frequency (the static schedule).
fn msg_phasor_pd(f: &str) -> String {
    format!(
        "#N canvas 0 0 300 200 10;\n\
         #X obj 23 11 loadbang;\n\
         #X msg 23 31 {};\n\
         #X obj 23 51 phasor~;\n\
         #X obj 23 81 dac~;\n\
         #X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n\
         #X connect 2 0 3 0;\n\
         #X connect 2 0 3 1;\n",
        f
    )
}

/// JIT `pdlang_render` in `compat` mode at `sr`: `nblk` blocks of 64 frames (block-major L, R).
fn jit(text: &str, compat: CompatMode, sr: f64, nblk: usize) -> Vec<f32> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let mut patch = pdparse::parse_patch(text).expect("parses");
    patch.compat = compat;
    let m = build_module_from_graph_opts(&ctx, "pdlang_graph", &patch, None, DEFAULT_MAX_SR)
        .expect("builds");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit engine");
    type RenderFn = unsafe extern "C" fn(*mut f32, f64, i32, i32);
    let f = unsafe { ee.get_function::<RenderFn>("pdlang_render") }.expect("pdlang_render");
    let mut out = vec![f32::NAN; 2 * 64 * nblk];
    unsafe { f.call(out.as_mut_ptr(), sr, 64, nblk as i32) };
    out
}

/// The left channel of a [`jit`] result.
fn left(out: &[f32]) -> Vec<f32> {
    out.chunks(128).flat_map(|b| b[..64].to_vec()).collect()
}

/// Pd 0.56's `phasor_perform` for a constant input `f` (float) at `sr`, `n` samples, in double
/// arithmetic as `d_osc.c:87-116` does it: `conv = (float)(1./sr)`; per sample the output is
/// the wrapped phase (`tf.tf_d - UNITBIT32`, a double stored to a float), then `dphase +=
/// (float)(f * conv)` in double. The wrap (setting the high word to UNITBIT32's) keeps the low 32
/// mantissa bits, i.e. the fraction on the 2^-32 grid; the sum's rounding happens at the same
/// 2^-32 ULP before and after the wrap, so wrapping every sample is exact.
fn pd_phasor_ref(f: f32, sr: f64, n: usize) -> Vec<f32> {
    const UNITBIT32: f64 = 1572864.0;
    let conv = (1.0 / sr) as f32;
    let s = f * conv;
    let mut dphase = UNITBIT32;
    (0..n)
        .map(|_| {
            let frac = f64::from_bits(
                (UNITBIT32.to_bits() & !0xFFFF_FFFF) | (dphase.to_bits() & 0xFFFF_FFFF),
            );
            let out = (frac - UNITBIT32) as f32;
            dphase = frac + s as f64;
            out
        })
        .collect()
}

/// hvcc's `__hv_phasor_k_f` (the same formula as `tests.rs::hvcc_phasor_ref`), at `sr`.
fn hvcc_phasor_ref(freq: f32, sr: f64, n: usize) -> Vec<f32> {
    let inc = (freq as f64 * (4294967296.0 / sr)) as i32;
    let mut phase: u32 = 0;
    (0..n)
        .map(|_| {
            let out = f32::from_bits((phase >> 9) | 0x3F80_0000) - 1.0;
            phase = phase.wrapping_add(inc as u32);
            out
        })
        .collect()
}

fn assert_bits(got: &[f32], want: &[f32], what: &str) {
    assert_eq!(got.len(), want.len(), "{}", what);
    for i in 0..got.len() {
        assert_eq!(
            got[i].to_bits(),
            want[i].to_bits(),
            "{} sample {}: got {} want {}",
            what,
            i,
            got[i],
            want[i]
        );
    }
}

/// The frequencies of the DoD (300 / 2000 @48k, 160 @44.1k, 0.5 Hz) plus two below 2^-9 * sr
/// below 2^-9 * sr (50 @48k, 60 @44.1k, no tie) and four where Pd's step is an exact tie.
const CASES: &[(f32, f64)] = &[
    (300.0, 48000.0),
    (2000.0, 48000.0),
    (160.0, 44100.0),
    (0.5, 48000.0),
    (0.5, 44100.0),
    (50.0, 48000.0),
    (60.0, 44100.0),
    (1000.0, 48000.0),
    (-300.0, 48000.0),
    // Ties: `(float)(f * conv) * 2^32` ends in exactly .5 (checked in the cycle-104 evidence).
    (24.0, 48000.0),
    (49.0, 48000.0),
    (41.0, 44100.0),
    (-49.0, 48000.0),
];

#[test]
fn compat_value_parses() {
    assert_eq!(CompatMode::parse("libpd"), Some(CompatMode::Libpd));
    assert_eq!(CompatMode::parse("hvcc"), Some(CompatMode::Hvcc));
    // Cycle 110 (D1 step 1): `pd` was renamed `libpd`.
    assert_eq!(CompatMode::parse("pd"), None);
    assert_eq!(CompatMode::parse("Pd"), None);
    assert_eq!(CompatMode::parse(""), None);
    // Cycle 112 (D1): the default is pdlang.
    assert_eq!(CompatMode::default(), CompatMode::Pdlang);
    assert_eq!(Patch::default().compat, CompatMode::Pdlang);
}

/// pd mode, constant frequency: sample for sample Pd's formula (16 blocks).
#[test]
fn pd_mode_constant_phasor_equals_pd() {
    for &(f, sr) in CASES {
        let args = format!(" {}", f);
        let got = left(&jit(&phasor_pd(&args), CompatMode::Libpd, sr, 16));
        assert_bits(
            &got,
            &pd_phasor_ref(f, sr, 64 * 16),
            &format!("phasor~ {} @{}", f, sr),
        );
    }
}

/// pd mode, signal-rate frequency (`sig~ f -> phasor~`): the same.
#[test]
fn pd_mode_signal_phasor_equals_pd() {
    for &(f, sr) in CASES {
        let got = left(&jit(
            &sig_phasor_pd(&f.to_string()),
            CompatMode::Libpd,
            sr,
            16,
        ));
        assert_bits(
            &got,
            &pd_phasor_ref(f, sr, 64 * 16),
            &format!("sig~ {} -> phasor~ @{}", f, sr),
        );
    }
}

/// pd mode, a loadbang message sets the frequency before the first sample: the same.
#[test]
fn pd_mode_message_phasor_equals_pd() {
    for &(f, sr) in CASES {
        let got = left(&jit(
            &msg_phasor_pd(&f.to_string()),
            CompatMode::Libpd,
            sr,
            16,
        ));
        assert_bits(
            &got,
            &pd_phasor_ref(f, sr, 64 * 16),
            &format!("[{}( -> phasor~ @{}", f, sr),
        );
    }
}

/// hvcc mode is still hvcc's formula, and differs from pd mode where the
/// research says the step differs (300 Hz @48k: 26843545 vs 26843546 units).
#[test]
fn hvcc_mode_is_unchanged() {
    for &(f, sr) in CASES {
        let args = format!(" {}", f);
        let want = hvcc_phasor_ref(f, sr, 64 * 4);
        let got = left(&jit(&phasor_pd(&args), CompatMode::Hvcc, sr, 4));
        assert_bits(&got, &want, &format!("hvcc phasor~ {} @{}", f, sr));
    }
    let pd = left(&jit(&phasor_pd(" 300"), CompatMode::Libpd, 48000.0, 4));
    let hv = left(&jit(&phasor_pd(" 300"), CompatMode::Hvcc, 48000.0, 4));
    assert_ne!(pd, hv);
}

/// Cycle 112 (D1): a patch that never set the field is in pdlang mode, whose IR is libpd's (the deviation
/// table is empty); hvcc mode differs from it.
#[test]
fn default_ir_is_pdlang_ir() {
    for text in [
        phasor_pd(" 440"),
        sig_phasor_pd("440"),
        msg_phasor_pd("440"),
    ] {
        let ctx = Context::create();
        let p0 = pdparse::parse_patch(&text).unwrap();
        let mut p1 = p0.clone();
        p1.compat = CompatMode::Hvcc;
        let mut p2 = p0.clone();
        p2.compat = CompatMode::Libpd;
        let ir = |p: &Patch| {
            build_ctx_module_from_graph_opts(&ctx, "pdlang_graph", p, None, DEFAULT_MAX_SR)
                .unwrap()
                .print_to_string()
                .to_string()
        };
        let mut p3 = p0.clone();
        p3.compat = CompatMode::Pdlang;
        let pd_ir = ir(&p2);
        assert_eq!(ir(&p0), ir(&p3));
        assert_eq!(ir(&p0), pd_ir);
        assert_ne!(ir(&p1), pd_ir);
        assert!(pd_ir.contains("uitofp i32"), "{}", pd_ir);
    }
}

/// pd mode on the run-time queue (`loadbang -> metro -> [f( -> phasor~`, `QStmt::SetInc`): the
/// metro's first tick at t = 0 sets the frequency before the first sample, so the output is
/// Pd's formula sample for sample (later ticks re-send the same value and keep the phase).
#[test]
fn pd_mode_queue_phasor_equals_pd() {
    for &(f, sr) in CASES {
        let text = format!(
            "#N canvas 0 0 300 200 10;\n\
             #X obj 23 11 loadbang;\n\
             #X obj 23 21 metro 10;\n\
             #X msg 23 31 {};\n\
             #X obj 23 51 phasor~;\n\
             #X obj 23 81 dac~;\n\
             #X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n\
             #X connect 2 0 3 0;\n\
             #X connect 3 0 4 0;\n\
             #X connect 3 0 4 1;\n",
            f
        );
        let ctx = Context::create();
        let mut p = pdparse::parse_patch(&text).unwrap();
        p.compat = CompatMode::Libpd;
        let ir = build_module_from_graph_opts(&ctx, "pdlang_graph", &p, None, DEFAULT_MAX_SR)
            .unwrap()
            .print_to_string()
            .to_string();
        assert!(
            ir.contains("pdlang_q_run") && ir.contains("pd_step"),
            "not the queue path:\n{}",
            ir
        );
        let got = left(&jit(&text, CompatMode::Libpd, sr, 16));
        assert_bits(
            &got,
            &pd_phasor_ref(f, sr, 64 * 16),
            &format!("metro [{}( -> phasor~ @{}", f, sr),
        );
    }
}

// Cycle 105: B105 step 2 moved osc~ to Pd's table in pd mode; its tests are in
// pdosc_cycle105_tests.rs (the cycle-104 `pd_mode_leaves_osc_alone` asserted the old rule).

// ---- Cycle 109 (w2-phasorwide, B105 (y)): pd-mode phasor~ at any finite frequency ----

/// Pd 0.56's `phasor_perform` (`d_osc.c:87-112`) for a per-sample input, block by block (host block
/// `blk`), in Pd's own double arithmetic and with NO per-sample wrap of `dphase`: per block `dphase
/// = x_phase + UNITBIT32`; per sample the high word of the copy `tf` is reset to UNITBIT32's (line
/// 104), `dphase += in * conv` (line 105, a float product added in double), `out = tf - UNITBIT32`
/// (line 106) and `tf = dphase` (107); at block end `x_phase = tf (high word reset) - UNITBIT32`.
fn pd_phasor_blocks_ref(input: &[f32], sr: f64, blk: usize) -> Vec<f32> {
    const UNITBIT32: f64 = 1572864.0;
    let hi = UNITBIT32.to_bits() & !0xFFFF_FFFF;
    let norm = |d: f64| f64::from_bits(hi | (d.to_bits() & 0xFFFF_FFFF));
    let conv = (1.0 / sr) as f32;
    let mut x_phase = 0.0f64;
    let mut out = Vec::with_capacity(input.len());
    for b in input.chunks(blk) {
        let mut dphase = x_phase + UNITBIT32;
        let mut tf = dphase;
        for &v in b {
            tf = norm(tf);
            dphase += (v * conv) as f64;
            out.push((tf - UNITBIT32) as f32);
            tf = dphase;
        }
        x_phase = norm(tf) - UNITBIT32;
    }
    out
}

/// One Pd step from the phase `p` (2^-32 units, even) by the f32 `x = in * conv * 2^32`, in Pd's
/// double arithmetic (`d_osc.c:104-105`): the new phase's low 32 mantissa bits.
fn pd_double_step(p: u32, x: f32) -> u32 {
    const UNITBIT32: f64 = 1572864.0;
    let d = UNITBIT32 + p as f64 * 2.0f64.powi(-32);
    let s = (x as f64) * 2.0f64.powi(-32);
    ((d + s).to_bits() & 0xFFFF_FFFF) as u32
}

/// JIT `void map(const float *in, i32 *io, i64 n)`: `io[i] += kernels::pd_step(in[i], io[i] & 1)`
/// (the per-sample form, given the phase's parity); returns `f(xs, phases) -> new phases`.
fn step_jit(opt: inkwell::OptimizationLevel) -> impl Fn(&[f32], &[u32]) -> Vec<u32> {
    use inkwell::targets::{InitializationConfig, Target};
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx: &'static Context = Box::leak(Box::new(Context::create()));
    let m = ctx.create_module("pdstep109");
    let b = ctx.create_builder();
    let f32t = ctx.f32_type();
    let i32t = ctx.i32_type();
    let i64t = ctx.i64_type();
    let ptrt = ctx.ptr_type(inkwell::AddressSpace::default());
    let fty = ctx
        .void_type()
        .fn_type(&[ptrt.into(), ptrt.into(), i64t.into()], false);
    let f = m.add_function("map", fty, None);
    let entry = ctx.append_basic_block(f, "entry");
    let body = ctx.append_basic_block(f, "body");
    let done = ctx.append_basic_block(f, "done");
    b.position_at_end(entry);
    let n = f.get_nth_param(2).unwrap().into_int_value();
    let z = b
        .build_int_compare(IntPredicate::EQ, n, i64t.const_zero(), "z")
        .unwrap();
    b.build_conditional_branch(z, done, body).unwrap();
    b.position_at_end(body);
    let i = b.build_phi(i64t, "i").unwrap();
    i.add_incoming(&[(&i64t.const_zero(), entry)]);
    let iv = i.as_basic_value().into_int_value();
    let pin = f.get_nth_param(0).unwrap().into_pointer_value();
    let pout = f.get_nth_param(1).unwrap().into_pointer_value();
    let src = unsafe { b.build_in_bounds_gep(f32t, pin, &[iv], "src").unwrap() };
    let dst = unsafe { b.build_in_bounds_gep(i32t, pout, &[iv], "dst").unwrap() };
    let v = b.build_load(f32t, src, "v").unwrap().into_float_value();
    let p = b.build_load(i32t, dst, "p").unwrap().into_int_value();
    let odd = b.build_int_truncate(p, ctx.bool_type(), "odd").unwrap();
    let r = kernels::pd_step(&m, &b, f32t, i32t, v, Some(odd));
    let np = b.build_int_add(p, r, "np").unwrap();
    b.build_store(dst, np).unwrap();
    let i1 = b.build_int_add(iv, i64t.const_int(1, false), "i1").unwrap();
    i.add_incoming(&[(&i1, body)]);
    let more = b
        .build_int_compare(IntPredicate::ULT, i1, n, "more")
        .unwrap();
    b.build_conditional_branch(more, body, done).unwrap();
    b.position_at_end(done);
    b.build_return(None).unwrap();
    m.verify().expect("verifies");
    let ir = m.print_to_string().to_string();
    assert!(
        !ir.contains("@llvm.rint") && !ir.contains("@llvm.lrint"),
        "the step must be call-free:\n{}",
        ir
    );
    assert!(
        !ir.lines()
            .any(|l| l.contains("fptosi") && l.contains("i64")),
        "the step must not convert to 64 bits:\n{}",
        ir
    );
    let ee = m.create_jit_execution_engine(opt).expect("jit engine");
    type MapFn = unsafe extern "C" fn(*const f32, *mut u32, i64);
    let mf = unsafe { ee.get_function::<MapFn>("map") }.expect("map");
    let raw = unsafe { mf.into_raw() };
    std::mem::forget(ee);
    move |xs: &[f32], ps: &[u32]| {
        assert_eq!(xs.len(), ps.len());
        let mut io = ps.to_vec();
        unsafe { raw(xs.as_ptr(), io.as_mut_ptr(), xs.len() as i64) };
        io
    }
}

/// A [`step_jit`] map: (steps, phases) -> new phases.
type StepFn = dyn Fn(&[f32], &[u32]) -> Vec<u32>;

/// Where Pd's single-step arithmetic is the mod-2^32 rule: a finite step below 2^50 units (2^18
/// cycles: the sum stays in UNITBIT32's binade [2^20, 2^21), unit 2^-32).
fn in_pd_modular_range(x: f32) -> bool {
    x.is_finite() && (x.abs() as f64) < 2.0f64.powi(50)
}

/// The step against Pd's double arithmetic from even and odd phases (0, 1, 2, 3, 2^31 +- 1,
/// 2^32 - 1, 2^32 - 2): Pd rounds the sum's tie to even, so the parity matters.
fn check_steps(f: &StepFn, xs: &[f32], what: &str) -> usize {
    let xs: Vec<f32> = xs
        .iter()
        .copied()
        .filter(|x| in_pd_modular_range(*x))
        .collect();
    for p in [
        0u32,
        1,
        2,
        3,
        0x7FFF_FFFF,
        0x8000_0000,
        0x8000_0001,
        0xFFFF_FFFE,
        0xFFFF_FFFF,
    ] {
        let got = f(&xs, &vec![p; xs.len()]);
        for (x, g) in xs.iter().zip(&got) {
            let want = pd_double_step(p, *x);
            assert_eq!(
                *g,
                want,
                "{}: phase {:#x} + step({:e} = {:#010x})",
                what,
                p,
                x,
                x.to_bits()
            );
        }
    }
    xs.len()
}

/// Edge steps (2^-32 units): sr/2 (2^31) and its neighbours, multiples of 2^31 and 2^32, near 2^31
/// below and above, ties below 2^23, 10 * sr, both signs, up to 2^51.
fn step_edges() -> Vec<f32> {
    let mut v: Vec<f32> = vec![
        0.0,
        -0.0,
        0.5,
        -0.5,
        1.5,
        2.5,
        8388607.5,
        -8388607.5,
        8388608.0,
        2147483520.0,
        2147483648.0,
        2147483904.0,
        -2147483648.0,
        -2147483520.0,
        -2147483904.0,
        4294967296.0,
        -4294967296.0,
        6442450944.0,
        -6442450944.0,
        8589934592.0,
        -8589934592.0,
        4294967040.0,
        4294967552.0,
        1.5 * 4294967296.0,
        10.0 * 4294967296.0,
        -20.0 * 4294967296.0,
    ];
    for k in 0..=50 {
        let t = 2.0f32.powi(k);
        for s in [1.0f32, -1.0] {
            v.push(s * t);
            v.push(s * f32::from_bits(t.to_bits() + 1));
            v.push(s * f32::from_bits(t.to_bits() - 1));
            v.push(s * t * 1.5);
        }
    }
    v
}

/// The step equals Pd's double add on the edges and on every 997th f32 bit pattern (both signs)
/// in Pd's modular range, unoptimised and at -O3 (the codegen must not fold the 1.5 * 2^55 add).
#[test]
fn pd_step_is_pd_double_add_mod_2_32() {
    for opt in [
        inkwell::OptimizationLevel::None,
        inkwell::OptimizationLevel::Aggressive,
    ] {
        let f = step_jit(opt);
        // Every tie k + 1/2 for k in -4096..4096 and near 2^22 (odd phases take the other side).
        let mut ties: Vec<f32> = (-4096..4096).map(|k| k as f32 + 0.5).collect();
        ties.extend((0..64).map(|k| 4194304.0f32 + k as f32 + 0.5));
        ties.extend((0..64).map(|k| -4194304.0f32 - k as f32 - 0.5));
        assert_eq!(check_steps(&f, &ties, "ties"), ties.len());
        let n = check_steps(&f, &step_edges(), "edges");
        assert!(n > 300, "{}", n);
        let xs: Vec<f32> = (0u32..=0xFFFF_FFFF)
            .step_by(997)
            .map(f32::from_bits)
            .collect();
        let n = check_steps(&f, &xs, "stride 997");
        assert!(n > 2_000_000, "{}", n);
    }
}

/// Every input (NaN, infinities, beyond 2^54) gives a step without UB: the kernel's own range
/// guard maps it to 2^31 mod 2^32 (= i32::MIN) rather than an out-of-range fptosi.
#[test]
fn pd_step_non_finite_and_huge_are_defined() {
    let f = step_jit(inkwell::OptimizationLevel::Aggressive);
    let xs = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::MAX,
        f32::MIN,
        3.0e30,
        -3.0e30,
    ];
    for p in [0u32, 1] {
        for (x, g) in xs.iter().zip(f(&xs, &vec![p; xs.len()])) {
            if x.is_nan() || x.is_infinite() {
                assert_eq!(g, p.wrapping_add(0x8000_0000), "{}", x);
            }
        }
    }
    // 2^55 and beyond are multiples of 2^32: step 0.
    let big = [2.0f32.powi(56), -(2.0f32.powi(60)), 2.0f32.powi(100)];
    for (x, g) in big.iter().zip(f(&big, &[0; 3])) {
        assert_eq!(g, 0, "{}", x);
    }
}

/// `sig~ f -> phasor~` (signal rate), `phasor~ f` (constant) and `[f( -> phasor~` (message) at and
/// above sr/2, negative and near the i32 edge, against Pd's block-by-block double arithmetic.
#[test]
fn pd_mode_phasor_wide_equals_pd() {
    for sr in [48000.0f64, 44100.0] {
        let below = ((2147483520.0f64 / 4294967296.0) * sr) as f32; // just under sr/2
        let fs = [
            (sr / 2.0) as f32,
            (-sr / 2.0) as f32,
            (1.5 * sr) as f32,
            (-2.0 * sr) as f32,
            (10.0 * sr) as f32,
            (-10.0 * sr) as f32,
            30000.0,
            -30000.0,
            below,
            -below,
            (0.75 * sr) as f32,
            1.0e6,
            -1234567.0,
        ];
        for f in fs {
            let n = 64 * 16;
            let want = pd_phasor_blocks_ref(&vec![f; n], sr, 64);
            let fs_ = format!("{}", f);
            let sig = left(&jit(&sig_phasor_pd(&fs_), CompatMode::Libpd, sr, 16));
            assert_bits(&sig, &want, &format!("sig~ {} -> phasor~ @{}", f, sr));
            let k = left(&jit(
                &phasor_pd(&format!(" {}", f)),
                CompatMode::Libpd,
                sr,
                16,
            ));
            assert_bits(&k, &want, &format!("phasor~ {} @{}", f, sr));
            let msg = left(&jit(&msg_phasor_pd(&fs_), CompatMode::Libpd, sr, 16));
            assert_bits(&msg, &want, &format!("[{}( -> phasor~ @{}", f, sr));
        }
    }
}

/// A signal-rate frequency that sweeps through small and wide steps: `phasor~ 37 -> *~ 61000 ->
/// phasor~` (0 .. 61000 Hz, both sr/2 crossings each cycle), against the block reference applied
/// twice (the first phasor~'s output is itself Pd's, then the f32 product).
#[test]
fn pd_mode_phasor_fm_by_phasor_equals_pd() {
    for sr in [48000.0f64, 44100.0] {
        let text = "#N canvas 0 0 300 200 10;\n\
             #X obj 23 11 phasor~ 37;\n\
             #X obj 23 31 *~ 61000;\n\
             #X obj 23 51 phasor~;\n\
             #X obj 23 81 dac~;\n\
             #X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n\
             #X connect 2 0 3 0;\n\
             #X connect 2 0 3 1;\n";
        let n = 64 * 64;
        let ramp = pd_phasor_blocks_ref(&vec![37.0f32; n], sr, 64);
        let inp: Vec<f32> = ramp.iter().map(|v| v * 61000.0f32).collect();
        let want = pd_phasor_blocks_ref(&inp, sr, 64);
        let got = left(&jit(text, CompatMode::Libpd, sr, 64));
        assert_bits(&got, &want, &format!("phasor~ fm @{}", sr));
    }
}

/// The block-level reference agrees with the cycle-104 per-sample-wrap reference below sr/2 (so
/// both describe the same Pd code where the old one applies).
#[test]
fn pd_block_ref_matches_wrap_ref_below_nyquist() {
    for &(f, sr) in CASES {
        let n = 64 * 8;
        assert_bits(
            &pd_phasor_blocks_ref(&vec![f; n], sr, 64),
            &pd_phasor_ref(f, sr, n),
            &format!("refs {} @{}", f, sr),
        );
    }
}

/// hvcc mode never emits the cycle-109 pd step (its IR is master's: checked by the irdiff in
/// 35ea9b65:harness/evidence/pdphasor-cycle109/RESULTS.md); pd mode does, on every phasor~ path.
#[test]
fn pd_step_is_pd_mode_only() {
    for text in [
        phasor_pd(" 30000"),
        sig_phasor_pd("30000"),
        msg_phasor_pd("30000"),
    ] {
        let ctx = Context::create();
        // Cycle 112 (D1): hvcc mode explicitly (the default is pdlang).
        let mut p = pdparse::parse_patch_hvcc(&text).unwrap();
        let ir = |p: &Patch| {
            build_ctx_module_from_graph_opts(&ctx, "pdlang_graph", p, None, DEFAULT_MAX_SR)
                .unwrap()
                .print_to_string()
                .to_string()
        };
        assert!(!ir(&p).contains("pd_step"));
        p.compat = CompatMode::Libpd;
        assert!(ir(&p).contains("pd_step_m"));
    }
}
