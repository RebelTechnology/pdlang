//! Cycle 105 (w1-osctab, B105 step 2, docs/DESIGN-compat.md "Step 2"): `osc~` and `cos~` on Pd
//! 0.56's 2048-point cosine table under `-fcompat=libpd`, against references that follow Pd's
//! `d_osc.c` / `d_osc.h` (`cos_maketable`, OSCPERF with its double phase in table units offset by
//! 3*2^19, COSPERF with `(double)(in * 2048.f)`), and hvcc mode unchanged.

use super::*;
use inkwell::context::Context;
use pdlang_front::pdparse::CompatMode;

const UNITBIT32: f64 = 1572864.0;

/// `<src> -> dac~` (both inlets) with optional extra lines before it.
fn to_dac(objs: &[&str], chain: &[(usize, usize)]) -> String {
    let mut s = String::from("#N canvas 0 0 300 200 10;\n");
    for (i, o) in objs.iter().enumerate() {
        let y = 10 + 20 * i;
        match o.strip_prefix("msg ") {
            Some(m) => s.push_str(&format!("#X msg 23 {} {};\n", y, m)),
            None => s.push_str(&format!("#X obj 23 {} {};\n", y, o)),
        }
    }
    for (a, b) in chain {
        s.push_str(&format!("#X connect {} 0 {} 0;\n", a, b));
    }
    let last = objs.len() - 1;
    s.push_str(&format!("#X connect {} 0 {} 1;\n", last - 1, last));
    s
}

/// JIT `pdlang_render` in `compat` mode at `sr`: `nblk` blocks of 64 frames (block-major L, R).
pub(super) fn jit(text: &str, compat: CompatMode, sr: f64, nblk: usize) -> Vec<f32> {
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

// The binding drops the module's temporaries before `ctx` (a tail expression would outlive it).
#[allow(clippy::let_and_return)]
pub(super) fn ir(text: &str, compat: CompatMode) -> String {
    let ctx = Context::create();
    let mut patch = pdparse::parse_patch(text).expect("parses");
    patch.compat = compat;
    let m = build_module_from_graph_opts(&ctx, "pdlang_graph", &patch, None, DEFAULT_MAX_SR)
        .expect("builds");
    let s = m.print_to_string().to_string();
    s
}

/// The left channel of a [`jit`] result.
pub(super) fn left(out: &[f32]) -> Vec<f32> {
    out.chunks(128).flat_map(|b| b[..64].to_vec()).collect()
}

/// Pd's table, written out from `d_osc.c:182-193` independently of the code under test.
fn pd_table() -> Vec<f32> {
    let mut t = vec![0f32; 2049];
    for (i, v) in t.iter_mut().enumerate() {
        *v = (2.0 * std::f64::consts::PI * i as f64 / 2048.0).cos() as f32;
    }
    t[0] = 1.0;
    t[2048] = 1.0;
    t[512] = 0.0;
    t[1536] = 0.0;
    t[1024] = -1.0;
    t
}

fn hi(d: f64) -> i32 {
    (d.to_bits() >> 32) as u32 as i32
}

fn with_hi(d: f64, h: i32) -> f64 {
    f64::from_bits(((h as u32 as u64) << 32) | (d.to_bits() & 0xffff_ffff))
}

/// Pd's OSCPERF: `inp(n)` the input sample n, blocks of 64, phase wrapped per block.
pub(super) fn pd_osc_ref(inp: &dyn Fn(usize) -> f32, sr: f64, n: usize) -> Vec<f32> {
    pd_osc_ref_phase(inp, sr, n, &[])
}

/// [`pd_osc_ref`] with phase messages: `(s, f)` sets the phase to `f` cycles before sample `s` (Pd's `osc_ft1`,
/// `x_phase = COSTABSIZE * f` in float, which the perform routine adds to `UNITBIT32`). At a block start that is
/// Pd's own timing; inside a block it is pdlang mode's host message at its own sample, the block-end wrap unmoved.
pub(super) fn pd_osc_ref_phase(
    inp: &dyn Fn(usize) -> f32,
    sr: f64,
    n: usize,
    sets: &[(usize, f32)],
) -> Vec<f32> {
    let tab = pd_table();
    let conv: f32 = 2048.0f32 / sr as f32;
    let normhi = hi(UNITBIT32);
    let normhi2 = hi(UNITBIT32 * 2048.0);
    let mut phase = 0f64;
    let mut out = Vec::with_capacity(n);
    for b in 0..n / 64 {
        let mut dphase = phase + UNITBIT32;
        for j in 0..64 {
            for &(s, f) in sets {
                if s == b * 64 + j {
                    dphase = (f * 2048.0f32) as f64 + UNITBIT32;
                }
            }
            let tf = dphase;
            dphase += (inp(b * 64 + j) * conv) as f64;
            let idx = (hi(tf) & 2047) as usize;
            let frac = (with_hi(tf, normhi) - UNITBIT32) as f32;
            let (f1, f2) = (tab[idx], tab[idx + 1]);
            out.push(f1 + frac * (f2 - f1));
        }
        let tf = with_hi(dphase + (UNITBIT32 * 2048.0 - UNITBIT32), normhi2);
        phase = tf - UNITBIT32 * 2048.0;
    }
    out
}

/// Pd's COSPERF of one sample.
fn pd_cos_ref(x: f32) -> f32 {
    let tab = pd_table();
    let tf = (x * 2048.0f32) as f64 + UNITBIT32;
    let idx = (hi(tf) & 2047) as usize;
    let frac = (with_hi(tf, hi(UNITBIT32)) - UNITBIT32) as f32;
    tab[idx] + frac * (tab[idx + 1] - tab[idx])
}

fn snr(r: &[f32], c: &[f32]) -> f64 {
    assert_eq!(r.len(), c.len());
    let (mut s, mut e) = (0f64, 0f64);
    for (a, b) in r.iter().zip(c) {
        let d = *a as f64 - *b as f64;
        s += (*a as f64) * (*a as f64);
        e += d * d;
    }
    if e == 0.0 {
        f64::INFINITY
    } else {
        10.0 * (s / e).log10()
    }
}

const CASES: &[(f32, f64)] = &[
    (440.0, 48000.0),
    (1234.567, 44100.0),
    (731.0, 48000.0),
    (110.0, 44100.0),
    (5000.0, 48000.0),
    (-300.0, 48000.0),
];

/// Low frequencies, whose step has bits below 2^-32 cycles (Pd's grid is 2^-43).
const LOW: &[(f32, f64)] = &[
    (3.0, 48000.0),
    (0.5, 44100.0),
    (20.0, 48000.0),
    (-7.25, 44100.0),
];

/// At or above sr/2 (signal-rate only: Pd takes any step, corpus row o3_neg_hi).
const HIGH: &[(f32, f64)] = &[(30000.0, 48000.0), (-50000.0, 44100.0), (24000.0, 48000.0)];

pub(super) fn assert_bits(got: &[f32], want: &[f32], what: &str) {
    assert_eq!(got.len(), want.len());
    for (i, (g, w)) in got.iter().zip(want).enumerate() {
        assert_eq!(
            g.to_bits(),
            w.to_bits(),
            "{} sample {}: got {} want {}",
            what,
            i,
            g,
            w
        );
    }
}

#[test]
fn table_matches_pd_formula() {
    let t = kernels::pd_cos_table_values();
    assert_eq!(t.len(), 2049);
    for (i, want) in [
        (0, 1.0f32),
        (512, 0.0),
        (1024, -1.0),
        (1536, 0.0),
        (2048, 1.0),
    ] {
        assert_eq!(t[i].to_bits(), want.to_bits(), "quarter point {}", i);
    }
    let r = pd_table();
    for i in [
        1usize, 2, 3, 100, 255, 256, 511, 513, 700, 1023, 1025, 1500, 2000, 2047,
    ] {
        assert_eq!(t[i].to_bits(), r[i].to_bits(), "index {}", i);
    }
    // cos(2*pi*256/2048) = sqrt(1/2), rounded to float.
    assert_eq!(t[256], std::f32::consts::FRAC_1_SQRT_2);
}

#[test]
fn hvcc_mode_ir_has_no_table_and_the_default_has_it() {
    let osc = to_dac(&["osc~ 440", "dac~"], &[(0, 1)]);
    let cos = to_dac(&["phasor~ 110", "cos~", "dac~"], &[(0, 1), (1, 2)]);
    for text in [&osc, &cos] {
        // Cycle 112 (D1): the default is pdlang now, a vanilla-Pd mode, so the default carries Pd's
        // table and hvcc mode does not. Cycle 113: pdlang's osc~ is the 1-word deviation
        // (osc-1word), so only the cos~ patch's pdlang IR is libpd's.
        let p = pdparse::parse_patch(text).unwrap();
        assert_eq!(p.compat, CompatMode::Pdlang);
        let pl = ir(text, CompatMode::Pdlang);
        assert!(pl.contains(kernels::PD_COSTAB), "{}", pl);
        if text == &cos {
            assert_eq!(pl, ir(text, CompatMode::Libpd));
        } else {
            assert_ne!(pl, ir(text, CompatMode::Libpd));
        }
        let h = ir(text, CompatMode::Hvcc);
        assert!(!h.contains(kernels::PD_COSTAB), "{}", h);
        let pd = ir(text, CompatMode::Libpd);
        assert!(pd.contains(kernels::PD_COSTAB), "{}", pd);
        assert!(pd.contains("pdtab_out"), "{}", pd);
    }
    // pd mode drops hvcc's osc~ polynomial (no fma) and cos~ series.
    assert!(!ir(&osc, CompatMode::Libpd).contains("call float @llvm.fma.f32"));
    assert!(ir(&osc, CompatMode::Hvcc).contains("call float @llvm.fma.f32"));
    // A pd-mode module without osc~ / cos~ gets no table (phasor~ alone).
    let ph = to_dac(&["phasor~ 440", "dac~"], &[(0, 1)]);
    assert!(!ir(&ph, CompatMode::Libpd).contains(kernels::PD_COSTAB));
}

#[test]
fn pd_mode_osc_differs_from_hvcc_mode() {
    let text = to_dac(&["osc~ 440", "dac~"], &[(0, 1)]);
    let a = left(&jit(&text, CompatMode::Libpd, 48000.0, 4));
    let b = left(&jit(&text, CompatMode::Hvcc, 48000.0, 4));
    assert_ne!(a, b);
    // both are a 440 Hz cosine; hvcc's polynomial is ~66 dB from Pd's table
    let s = snr(&a, &b);
    assert!(s > 60.0 && s < 75.0, "pd vs hvcc {} dB", s);
}

/// Constant frequency: bit-identical to Pd over 1 s (Pd's 2^-43-cycle phase grid).
#[test]
fn pd_mode_constant_osc_matches_pd() {
    for &(f, sr) in CASES.iter().chain(LOW) {
        let text = to_dac(&[&format!("osc~ {}", f), "dac~"], &[(0, 1)]);
        let n = 64 * 750;
        let got = left(&jit(&text, CompatMode::Libpd, sr, n / 64));
        let want = pd_osc_ref(&|_| f, sr, n);
        assert_eq!(got[0], 1.0, "osc~ starts at cos(0)");
        assert_bits(&got, &want, &format!("osc~ {} @{}", f, sr));
    }
}

/// Signal-rate frequency (`sig~ f -> osc~`).
#[test]
fn pd_mode_signal_osc_matches_pd() {
    for &(f, sr) in CASES.iter().chain(LOW).chain(HIGH) {
        let text = to_dac(&[&format!("sig~ {}", f), "osc~", "dac~"], &[(0, 1), (1, 2)]);
        let n = 64 * 750;
        let got = left(&jit(&text, CompatMode::Libpd, sr, n / 64));
        let want = pd_osc_ref(&|_| f, sr, n);
        assert_bits(&got, &want, &format!("sig~ {} -> osc~ @{}", f, sr));
    }
}

/// `cos~` of a ramp: exactly Pd's COSPERF of the same input (pd-mode phasor~ is Pd's).
#[test]
fn pd_mode_cos_matches_pd_per_sample() {
    for &(f, sr) in CASES {
        let ph = to_dac(&[&format!("phasor~ {}", f), "dac~"], &[(0, 1)]);
        let cs = to_dac(
            &[&format!("phasor~ {}", f), "cos~", "dac~"],
            &[(0, 1), (1, 2)],
        );
        let x = left(&jit(&ph, CompatMode::Libpd, sr, 16));
        let y = left(&jit(&cs, CompatMode::Libpd, sr, 16));
        for (i, (xi, yi)) in x.iter().zip(&y).enumerate() {
            assert_eq!(
                yi.to_bits(),
                pd_cos_ref(*xi).to_bits(),
                "sample {} cos~({})",
                i,
                xi
            );
        }
    }
}

/// `cos~` of constants, negative and beyond one cycle (floor, not truncation).
#[test]
fn pd_mode_cos_constants() {
    for k in [
        0.0f32, 0.25, 0.5, -0.25, -0.3, 1.75, -2.1, 0.123456, 3.999, 1e-6, -1e-6,
    ] {
        let text = to_dac(
            &[&format!("sig~ {:e}", k), "cos~", "dac~"],
            &[(0, 1), (1, 2)],
        );
        let y = left(&jit(&text, CompatMode::Libpd, 48000.0, 1));
        assert_eq!(
            y[0].to_bits(),
            pd_cos_ref(k).to_bits(),
            "cos~ {} got {}",
            k,
            y[0]
        );
    }
}

/// Message-driven frequency on the static schedule (`loadbang -> [f( -> osc~`): Pd's table and,
/// cycle 106, Pd's step (`rt.rs` `RtOp::OscFreq` stores the pd (inc, steplo)): bit-identical
/// to Pd over 1 s.
#[test]
fn pd_mode_message_osc_reads_the_table() {
    for &(f, sr) in CASES.iter().chain(LOW) {
        let text = to_dac(
            &["loadbang", &format!("msg {}", f), "osc~ 0", "dac~"],
            &[(0, 1), (1, 2), (2, 3)],
        );
        assert!(ir(&text, CompatMode::Libpd).contains("pdosc_idx"));
        let n = 64 * 750;
        let got = left(&jit(&text, CompatMode::Libpd, sr, n / 64));
        let want = pd_osc_ref(&|_| f, sr, n);
        assert_bits(&got, &want, &format!("[{}( -> osc~ @{}", f, sr));
    }
}

/// Cycle 106: a frequency set after a `del` on the static schedule (`loadbang -> [f0( -> osc~`,
/// `loadbang -> del 13.3 -> [f1( -> osc~`, judge probe j105c's shape): Pd delivers the clock
/// before the DSP block it falls in (block `floor(t / 64)`), and the phase carries on (no reset).
/// Bit-identical to Pd over 1 s.
#[test]
fn pd_mode_message_osc_after_del_keeps_phase() {
    let pairs: &[(f32, f32, f64)] = &[
        (220.0, 440.0, 48000.0),
        (0.0, 440.0, 48000.0),
        (1234.567, 3.0, 44100.0),
        (731.0, -300.0, 48000.0),
        (5000.0, 0.5, 44100.0),
    ];
    for &(f0, f1, sr) in pairs {
        let text = to_dac(
            &[
                "loadbang",
                &format!("msg {}", f0),
                "del 13.3",
                &format!("msg {}", f1),
                "osc~ 0",
                "dac~",
            ],
            &[(0, 1), (1, 4), (0, 2), (2, 3), (3, 4), (4, 5)],
        );
        let n = 64 * 750;
        let got = left(&jit(&text, CompatMode::Libpd, sr, n / 64));
        let t = 13.3 * sr / 1000.0;
        let sw = (t / 64.0).floor() as usize * 64;
        let want = pd_osc_ref(&|i| if i < sw { f0 } else { f1 }, sr, n);
        assert_bits(
            &got,
            &want,
            &format!("[{}( del [{}( -> osc~ @{}", f0, f1, sr),
        );
    }
}

/// Message-driven frequency on the run-time queue (`metro -> [f( -> osc~`, `QStmt::SetInc` with
/// the pd step on the osc~'s cell).
#[test]
fn pd_mode_queue_osc_matches_pd() {
    for &(f, sr) in CASES {
        let text = to_dac(
            &[
                "loadbang",
                "metro 10",
                &format!("msg {}", f),
                "osc~ 0",
                "dac~",
            ],
            &[(0, 1), (1, 2), (2, 3), (3, 4)],
        );
        let i = ir(&text, CompatMode::Libpd);
        assert!(
            i.contains("pdlang_q_run") && i.contains("pdosc_inc"),
            "not the queue path"
        );
        let n = 64 * 750;
        let got = left(&jit(&text, CompatMode::Libpd, sr, n / 64));
        let want = pd_osc_ref(&|_| f, sr, n);
        // Cycle 126 (w1-pdoscmsg): the queue sets Pd's whole step (its low 11 bits too): Pd's bits.
        assert_bits(&got, &want, &format!("metro [{}( -> osc~ @{}", f, sr));
    }
}

/// FM (`osc~ 3 -> *~ 200 -> +~ 440 -> osc~`, the shape of corpus row o2_fm): bit-identical to Pd's
/// osc~ kernels and Pd's carrier input: cycle 127 (w2-pdfma) dropped hvcc's `*~` -> `+~` fusion
/// (plans.rs FmaPlan) in libpd mode, so the carrier is `m * 200` then `+ 440`, two roundings, as Pd.
#[test]
fn pd_mode_fm_osc_matches_pd() {
    let text = to_dac(
        &["osc~ 3", "*~ 200", "+~ 440", "osc~", "dac~"],
        &[(0, 1), (1, 2), (2, 3), (3, 4)],
    );
    let (sr, n) = (48000.0, 64 * 750);
    let got = left(&jit(&text, CompatMode::Libpd, sr, n / 64));
    let m = pd_osc_ref(&|_| 3.0, sr, n);
    // Cycle 127 (w2-pdfma): Pd's `*~` then `+~`, two roundings (no hvcc fma_replacement in libpd mode).
    let want = pd_osc_ref(&|i| m[i] * 200.0 + 440.0, sr, n);
    assert_bits(&got, &want, "osc~ 3 FM");
    // Cycle 129 (E3 answered, `fma-fuse` removed): pdlang mode splits too. Cycle 135 (K6): both
    // oscillators are exact there (osc~ 3 is below sr/512, the carrier signal-driven), so pdlang mode
    // is Pd's bit for bit as well.
    let got = left(&jit(&text, CompatMode::Pdlang, sr, n / 64));
    assert_bits(&got, &want, "pdlang osc~ 3 FM");
}

/// Pd mode must not panic on an `Fma` keyed by an expansion's inner key, not a node's (here the `ftom~` /
/// `powtodb~` expansions of corpus row l3_nonpos_osc): `cos_expansion_input` takes it for no cos~ root.
#[test]
fn pd_mode_synthetic_fma_key_is_not_a_cos_root() {
    let text = "#N canvas 0 0 400 300 10;\n#X obj 10 10 osc~ 2.5;\n#X obj 10 40 *~ 3000;\n\
                #X obj 10 100 ftom~;\n#X obj 120 100 powtodb~;\n#X obj 10 140 dac~;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 3 0;\n\
                #X connect 2 0 4 0;\n#X connect 3 0 4 1;\n";
    let pd = ir(text, CompatMode::Libpd);
    assert!(pd.contains(kernels::PD_COSTAB));
}

// ---- Cycle 108 (w3-osccost): the call-free fptosi(rint) of pd mode's phase grids ----

/// Which emitted rounding a [`rint_jit`] runs.
#[derive(Clone, Copy, Debug)]
enum RintKind {
    /// `kernels::lrint_f32` to i64 (the wide osc~ / phasor~ step, init and message time).
    Wide,
    /// `kernels::lrint_f32` to i32 (the per-sample phasor~ step).
    Narrow,
    /// `kernels::lrint_small_i32` (the per-sample osc~ split, v in (-2048, 2048); defined on [-2^22, 2^22]).
    Small,
}

impl RintKind {
    /// Whether `fptosi(rint(x))` is defined for this kind (else the IR is poison and not compared).
    fn defined(self, x: f32) -> bool {
        let r = x.round_ties_even();
        match self {
            RintKind::Wide => r.is_finite() && r.abs() < 9.223372e18,
            RintKind::Narrow => r.is_finite() && r.abs() < 2147483648.0,
            RintKind::Small => (-4194304.0..=4194304.0).contains(&x),
        }
    }
}

/// JIT `void map(const float *in, i64 *out, i64 n)` storing the emitted rounding of each element
/// (sign-extended to i64), at codegen level `opt`; returns `f(in) -> out`.
fn rint_jit(kind: RintKind, opt: inkwell::OptimizationLevel) -> impl Fn(&[f32]) -> Vec<i64> {
    use inkwell::targets::{InitializationConfig, Target};
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx: &'static Context = Box::leak(Box::new(Context::create()));
    let m = ctx.create_module("rint108");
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
    let dst = unsafe { b.build_in_bounds_gep(i64t, pout, &[iv], "dst").unwrap() };
    let v = b.build_load(f32t, src, "v").unwrap().into_float_value();
    let r = match kind {
        RintKind::Wide => kernels::lrint_f32(&m, &b, f32t, i64t, v, "r"),
        RintKind::Narrow => {
            let r = kernels::lrint_f32(&m, &b, f32t, i32t, v, "r32");
            b.build_int_s_extend(r, i64t, "r").unwrap()
        }
        RintKind::Small => {
            let r = kernels::lrint_small_i32(&b, f32t, i32t, v, "r32");
            b.build_int_s_extend(r, i64t, "r").unwrap()
        }
    };
    b.build_store(dst, r).unwrap();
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
        "call-free rounding must not use llvm.(l)rint:\n{}",
        ir
    );
    let ee = m.create_jit_execution_engine(opt).expect("jit engine");
    type MapFn = unsafe extern "C" fn(*const f32, *mut i64, i64);
    let mf = unsafe { ee.get_function::<MapFn>("map") }.expect("map");
    let raw = unsafe { mf.into_raw() };
    std::mem::forget(ee);
    move |xs: &[f32]| {
        let mut out = vec![0i64; xs.len()];
        unsafe { raw(xs.as_ptr(), out.as_mut_ptr(), xs.len() as i64) };
        out
    }
}

/// Every defined input equal to `f32::round_ties_even(x) as i64` (Rust's rint, then an exact
/// conversion); returns the number compared.
fn check_rint(kind: RintKind, f: &dyn Fn(&[f32]) -> Vec<i64>, xs: &[f32], what: &str) -> usize {
    let got = f(xs);
    let mut n = 0;
    for (x, g) in xs.iter().zip(&got) {
        if !kind.defined(*x) {
            continue;
        }
        let w = x.round_ties_even() as i64;
        assert_eq!(
            *g,
            w,
            "{:?} {}: rint({:e} = {:#010x})",
            kind,
            what,
            x,
            x.to_bits()
        );
        n += 1;
    }
    n
}

/// The edge values: +-0, ties at every scale, the 2^23 / 2^24 / 2^31 / 2^63 edges, subnormals.
fn rint_edges() -> Vec<f32> {
    let mut v = vec![
        0.0f32,
        -0.0,
        0.5,
        -0.5,
        1.5,
        -1.5,
        2.5,
        -2.5,
        0.49999997,
        -0.49999997,
        0.50000006,
        1.0,
        2047.5,
        2048.0,
        2046.5,
        8388607.5,
        -8388607.5,
        8388607.0,
        8388608.0,
        -8388608.0,
        8388609.0,
        16777215.0,
        16777216.0,
        2147483520.0,
        -2147483648.0,
        4294967296.0,
        9.2233715e18,
        -9.223372e18,
        f32::MIN_POSITIVE,
        -f32::MIN_POSITIVE,
        f32::from_bits(1),
        f32::from_bits(0x8000_0001),
    ];
    // Every k + 0.5 tie and its neighbours for k in [-4096, 4096].
    for k in -4096i32..=4096 {
        let t = k as f32 + 0.5;
        v.extend([
            t,
            f32::from_bits(t.to_bits() + 1),
            f32::from_bits(t.to_bits() - 1),
        ]);
    }
    v
}

#[test]
fn lrint_callfree_matches_rint_on_edges_and_a_sample() {
    use inkwell::OptimizationLevel as O;
    for kind in [RintKind::Wide, RintKind::Narrow] {
        for opt in [O::None, O::Aggressive] {
            let f = rint_jit(kind, opt);
            assert!(check_rint(kind, &f, &rint_edges(), "edges") > 24000);
            // Every bit pattern with stride 65521 (a prime) over 0..2^32, plus 3 upper neighbours each.
            let mut xs = Vec::new();
            let mut b: u64 = 0;
            while b < (1u64 << 32) {
                for d in 0..4u64 {
                    xs.push(f32::from_bits(((b + d) & 0xFFFF_FFFF) as u32));
                }
                b += 65521;
            }
            check_rint(kind, &f, &xs, "stride sample");
            // Exhaustive where the f32 unit is 1/4, 1/2 and 1 (every tie there) and 2^23 itself:
            // |x| in [2^21, 2^24), both signs.
            let lo = 2097152.0f32.to_bits();
            let hi = 16777216.0f32.to_bits();
            for sign in [0u32, 0x8000_0000] {
                let xs: Vec<f32> = (lo..hi).map(|b| f32::from_bits(b | sign)).collect();
                assert_eq!(
                    check_rint(kind, &f, &xs, "exhaustive [2^21, 2^24)"),
                    xs.len()
                );
            }
        }
    }
}

#[test]
fn lrint_small_matches_rint_on_the_osc_split_range() {
    use inkwell::OptimizationLevel as O;
    let kind = RintKind::Small;
    for opt in [O::None, O::Aggressive] {
        let f = rint_jit(kind, opt);
        assert!(check_rint(kind, &f, &rint_edges(), "edges") > 24000);
        // Both signs: exhaustive on [256, 2048] (the split's top binades, every tie) and strided over [0, 256).
        for sign in [0u32, 0x8000_0000] {
            let xs: Vec<f32> = (256.0f32.to_bits()..=2048.0f32.to_bits())
                .map(|b| f32::from_bits(b | sign))
                .collect();
            assert_eq!(
                check_rint(kind, &f, &xs, "exhaustive |x| in [256, 2048]"),
                xs.len()
            );
            let xs: Vec<f32> = (0..256.0f32.to_bits())
                .step_by(97)
                .map(|b| f32::from_bits(b | sign))
                .collect();
            assert_eq!(
                check_rint(kind, &f, &xs, "stride |x| in [0, 256)"),
                xs.len()
            );
        }
    }
}

/// The full proof: every f32 for both widths of `lrint_f32` (the defined ones), every f32 in
/// [-2^22, 2^22] for `lrint_small_i32`. About a minute in a release build:
/// `ci/container.sh run bash -c 'cargo test --release --lib rint_exhaustive -- --ignored --nocapture'`.
#[test]
#[ignore]
fn rint_exhaustive_all_f32() {
    use inkwell::OptimizationLevel as O;
    let chunk = 1u64 << 24;
    for kind in [RintKind::Wide, RintKind::Narrow] {
        let f = rint_jit(kind, O::Aggressive);
        let mut n = 0usize;
        let mut s = 0u64;
        while s < (1u64 << 32) {
            let xs: Vec<f32> = (s..s + chunk).map(|b| f32::from_bits(b as u32)).collect();
            n += check_rint(kind, &f, &xs, "all f32");
            s += chunk;
        }
        eprintln!(
            "rint_exhaustive_all_f32: {:?}: {} defined f32 of 2^32, all equal to fptosi(rint)",
            kind, n
        );
    }
    let f = rint_jit(RintKind::Small, O::Aggressive);
    let top = 4194304.0f32.to_bits() as u64;
    let mut m = 0usize;
    for sign in [0u64, 0x8000_0000] {
        let mut s = 0u64;
        while s <= top {
            let e = (s + chunk).min(top + 1);
            let xs: Vec<f32> = (s..e).map(|b| f32::from_bits((b | sign) as u32)).collect();
            m += check_rint(RintKind::Small, &f, &xs, "all f32 in [-2^22, 2^22]");
            s = e;
        }
    }
    assert_eq!(m as u64, 2 * (top + 1));
    eprintln!(
        "rint_exhaustive_all_f32: Small: all {} f32 in [-2^22, 2^22] (both zeros) equal to fptosi(rint)",
        m
    );
}

// ---- The per-sample split of a signal frequency's step (`kernels::pd_osc_split_sig`) ----

/// JIT `void map(const float *q, i64 *out, i64 n)` storing `pd_osc_split_sig(q[i])` as `inc << 32 | steplo`, at
/// codegen level `opt`.
fn split_jit(opt: inkwell::OptimizationLevel) -> impl Fn(&[f32]) -> Vec<(u32, u32)> {
    use inkwell::targets::{InitializationConfig, Target};
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx: &'static Context = Box::leak(Box::new(Context::create()));
    let m = ctx.create_module("split");
    let b = ctx.create_builder();
    let (f32t, i32t, i64t) = (ctx.f32_type(), ctx.i32_type(), ctx.i64_type());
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
    let dst = unsafe { b.build_in_bounds_gep(i64t, pout, &[iv], "dst").unwrap() };
    let q = b.build_load(f32t, src, "q").unwrap().into_float_value();
    let (inc, lo) = kernels::pd_osc_split_sig(&b, f32t, i32t, q);
    let hi64 = b.build_int_z_extend(inc, i64t, "hi64").unwrap();
    let hi64 = b
        .build_left_shift(hi64, i64t.const_int(32, false), "hish")
        .unwrap();
    let lo64 = b.build_int_z_extend(lo, i64t, "lo64").unwrap();
    let w = b.build_or(hi64, lo64, "w").unwrap();
    b.build_store(dst, w).unwrap();
    let i1 = b.build_int_add(iv, i64t.const_int(1, false), "i1").unwrap();
    i.add_incoming(&[(&i1, body)]);
    let more = b
        .build_int_compare(IntPredicate::ULT, i1, n, "more")
        .unwrap();
    b.build_conditional_branch(more, body, done).unwrap();
    b.position_at_end(done);
    b.build_return(None).unwrap();
    m.verify().expect("verifies");
    let ee = m.create_jit_execution_engine(opt).expect("jit engine");
    type MapFn = unsafe extern "C" fn(*const f32, *mut i64, i64);
    let mf = unsafe { ee.get_function::<MapFn>("map") }.expect("map");
    let raw = unsafe { mf.into_raw() };
    std::mem::forget(ee);
    move |xs: &[f32]| {
        let mut out = vec![0i64; xs.len()];
        unsafe { raw(xs.as_ptr(), out.as_mut_ptr(), xs.len() as i64) };
        out.iter()
            .map(|w| ((*w as u64 >> 32) as u32, *w as u64 as u32))
            .collect()
    }
}

/// Pd's step from `q = in * conv * 2^32` (an f32): its double add rounds `x43 = q * 2^11` (exact) to the nearest
/// 2^-43 cycle, ties to even; split into the bits above the low 11 (mod 2^32) and the low 11. `None` where the
/// per-sample split is not defined: where its whole-cycle reduction, done in f32 as the kernel does it, leaves `q`
/// outside the i32 range (from |q| = 2^55, a frequency of about 2^23 * sr, where `q / 2^32 + 1/2` rounds), or not
/// finite.
fn split_ref(q: f32) -> Option<(u32, u32)> {
    if !q.is_finite() {
        return None;
    }
    let cyc_h = q * 2.0f32.powi(-32) + 0.5;
    if cyc_h.abs() >= 2147483648.0 {
        return None;
    }
    let r = q - cyc_h.floor() * 4294967296.0;
    if !(-2147483648.0..2147483648.0).contains(&r) {
        return None;
    }
    let t = (q as f64 * 2048.0).round_ties_even() as i128;
    Some(((t >> 11) as u32, (t & 2047) as u32))
}

/// `pd_osc_split_sig` is Pd's rounded step, split, at every defined input of a 2^32-pattern stride, exhaustively
/// over |q| in [2^-1, 2^12] (the low bits of every audio frequency's step: q = f * 2^32 / sr), across the whole-cycle
/// reduction's ties (q an odd multiple of 2^31) and at the i32 edges, both signs, at both codegen levels.
#[test]
fn signal_split_is_pds_rounded_step() {
    use inkwell::OptimizationLevel as O;
    type SplitFn = dyn Fn(&[f32]) -> Vec<(u32, u32)>;
    let check = |f: &SplitFn, xs: &[f32], what: &str| -> usize {
        let got = f(xs);
        let mut n = 0;
        for (x, g) in xs.iter().zip(&got) {
            if let Some(w) = split_ref(*x) {
                // The one input whose reduction rounds: q = 2^31 - 128 (a frequency of sr/2 * (1 - 2^-24)) has
                // q / 2^32 + 1/2 = 1 - 2^-25, a tie that rounds to 1, so q - 2^32 = -2^31 - 128 rounds to -2^31:
                // a step of half a cycle, 128 * 2^-32 cycles from Pd's (the kernel's reduction is unchanged here).
                let w = if *x == 2147483520.0 { (1 << 31, 0) } else { w };
                assert_eq!(*g, w, "{}: q = {:e} ({:#010x})", what, x, x.to_bits());
                n += 1;
            }
        }
        n
    };
    for opt in [O::None, O::Aggressive] {
        let f = split_jit(opt);
        let xs: Vec<f32> = (0..=u32::MAX).step_by(4099).map(f32::from_bits).collect();
        // Defined below |q| = 2^55: 182 of the 256 exponents, each sign.
        assert!(check(&f, &xs, "stride") > 700_000);
        for sign in [0u32, 0x8000_0000] {
            let xs: Vec<f32> = (0.5f32.to_bits()..=4096.0f32.to_bits())
                .map(|b| f32::from_bits(b | sign))
                .collect();
            assert_eq!(check(&f, &xs, "|q| in [2^-1, 2^12]"), xs.len());
            let mut xs = Vec::new();
            for k in [1u64, 3, 5, 7, 1023, 4095, (1 << 31) - 1] {
                let c = (k as f32) * 2147483648.0;
                for d in -64i32..=64 {
                    xs.push(f32::from_bits(
                        (c.to_bits() as i64 + d as i64) as u32 | sign,
                    ));
                }
            }
            for c in [2147483648.0f32, 2147483520.0, 16777216.0, 8388608.0] {
                for d in -64i32..=64 {
                    xs.push(f32::from_bits(
                        (c.to_bits() as i64 + d as i64) as u32 | sign,
                    ));
                }
            }
            assert_eq!(check(&f, &xs, "reduction ties and edges"), xs.len());
        }
    }
}

// ---- Cycle 113 (w1-osc1word): pdlang mode's first deviation, osc-1word (K1, E1 option B) ----

/// The 1-word osc~ written out independently of the code under test: hvcc's uint32 phase and
/// step `(int)(in * f2sc)` (f2sc = Pd's `(float)(1/sr) * 2^32`, truncation toward zero, mod 2^32),
/// Pd's table and lerp at the phase (index = the top 11 bits, fraction = the 21 below), output
/// before the advance. No block-end rounding.
fn osc1_ref(inp: &dyn Fn(usize) -> f32, sr: f64, n: usize) -> Vec<f32> {
    let tab = pd_table();
    let c32: f32 = (1.0 / sr) as f32 * 4294967296.0f32;
    let mut phase = 0u32;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let idx = (phase >> 21) as usize;
        let fr = (((phase & 0x1F_FFFF) << 11) as f32) * 2.0f32.powi(-32);
        let (f1, f2) = (tab[idx], tab[idx + 1]);
        out.push(f1 + fr * (f2 - f1));
        let q = inp(i) * c32;
        phase = phase.wrapping_add((q as f64).trunc() as i64 as u32);
    }
    out
}

/// Cycle 135 (K6): the IR. pdlang mode makes an `osc~` 1-word (module metadata naming the node, the
/// 1-word step with no block-end rounding) only for a constant |f| >= max_sr/512 with an empty left
/// inlet; every other `osc~` gets libpd mode's 4-word step (its 11 low bits, `pdosc_lo2`). libpd and
/// hvcc mode have no flag.
#[test]
fn osc1word_ir_is_per_slot() {
    // 1-word: a constant 440 Hz and -440 Hz osc~ with nothing in its left inlet.
    for f in ["440", "-440"] {
        let osc = to_dac(&[&format!("osc~ {}", f), "dac~"], &[(0, 1)]);
        let pl = ir(&osc, CompatMode::Pdlang);
        assert!(pl.contains(kernels::PD_OSC1_MD), "{}", pl);
        assert!(
            pl.contains("pdosc1_next") && !pl.contains("pdosc_lo2"),
            "{}",
            pl
        );
        let pd = ir(&osc, CompatMode::Libpd);
        assert!(!pd.contains(kernels::PD_OSC1_MD) && pd.contains("pdosc_lo2"));
        let h = ir(&osc, CompatMode::Hvcc);
        assert!(!h.contains(kernels::PD_OSC1_MD) && !h.contains("pdosc1_"));
    }
    // Exact: a constant 10 Hz, a signal-driven and a message-driven osc~ (libpd mode's IR).
    let exact = [
        to_dac(&["osc~ 10", "dac~"], &[(0, 1)]),
        to_dac(&["sig~ 440", "osc~", "dac~"], &[(0, 1), (1, 2)]),
        to_dac(
            &["loadbang", "msg 440", "osc~ 440", "dac~"],
            &[(0, 1), (1, 2), (2, 3)],
        ),
    ];
    for text in &exact {
        let pl = ir(text, CompatMode::Pdlang);
        assert!(!pl.contains(kernels::PD_OSC1_MD), "{}", pl);
        assert!(
            !pl.contains("pdosc1_") && pl.contains("pdosc_lo2"),
            "{}",
            pl
        );
    }
    // With no control (no `sample-clock`), an exact-only pdlang module is libpd mode's IR.
    for text in &exact[..2] {
        assert_eq!(ir(text, CompatMode::Pdlang), ir(text, CompatMode::Libpd));
    }
    // One module with both kinds: osc~ 440 (node 0) is 1-word, osc~ 10 (node 1) exact.
    let both = "#N canvas 0 0 400 300 10;\n#X obj 10 10 osc~ 440;\n#X obj 100 10 osc~ 10;\n\
                #X obj 10 100 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n";
    let pl = ir(both, CompatMode::Pdlang);
    assert!(pl.contains(kernels::PD_OSC1_MD), "{}", pl);
    assert!(
        pl.contains("!{!\"0\"}") && !pl.contains("!{!\"1\"}"),
        "{}",
        pl
    );
    assert!(
        pl.contains("pdosc1_next") && pl.contains("pdosc_lo2"),
        "{}",
        pl
    );
    // A pdlang module without osc~ gets no flag (cos~ and phasor~ stay libpd's).
    let ph = to_dac(&["phasor~ 110", "cos~", "dac~"], &[(0, 1), (1, 2)]);
    assert!(!ir(&ph, CompatMode::Pdlang).contains(kernels::PD_OSC1_MD));
}

/// Cycle 135 (K6 (ii)): phase messages into a 1-word osc~'s right inlet (static schedule: loadbang and a
/// `delay`) keep it libpd mode's bit for bit; the slot stays 1-word.
#[test]
fn osc1word_phase_message_is_libpd() {
    let text = "#N canvas 0 0 400 300 10;\n#X obj 100 10 loadbang;\n#X msg 100 30 0.25;\n\
                #X obj 200 30 delay 100;\n#X msg 200 50 0.6;\n#X obj 10 100 osc~ 440;\n\
                #X obj 10 250 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n\
                #X connect 1 0 4 1;\n#X connect 2 0 3 0;\n#X connect 3 0 4 1;\n\
                #X connect 4 0 5 0;\n";
    let pl = ir(text, CompatMode::Pdlang);
    assert!(
        pl.contains(kernels::PD_OSC1_MD) && pl.contains("pdosc1_next"),
        "{}",
        pl
    );
    let n = 64 * 750;
    let a = left(&jit(text, CompatMode::Pdlang, 48000.0, n / 64));
    let b = left(&jit(text, CompatMode::Libpd, 48000.0, n / 64));
    assert_bits(&a, &b, "osc~ 440 with phase messages");
}

/// Cycle 135 (K6): the compile-time condition. Pd's step at max_sr has no bits below 2^-32 cycles
/// exactly when |f32 step| >= 2^34 (|f| >= max_sr/512).
#[test]
fn osc1word_condition_is_sr_over_512_at_max_sr() {
    for (f, sr, want) in [
        (440.0, 96000, true),
        (-440.0, 96000, true),
        (200.0, 96000, true),
        (187.0, 96000, false),
        (150.0, 96000, false),
        (100.0, 48000, true),
        (93.0, 48000, false),
        (10.0, 96000, false),
        (0.0, 96000, false),
        (f64::NAN, 96000, false),
        (f64::INFINITY, 96000, false),
        (5000.0, 48000, true),
    ] {
        assert_eq!(kernels::pd_osc_1word_exact(f, sr), want, "{} @{}", f, sr);
    }
    // Wherever it holds, Pd's (f32) step in 2^-43-cycle units is a multiple of 2^11 at every sr up
    // to max_sr (a sample of rates; the step grows as sr falls).
    for f in [188.0f64, 440.0, 1234.567, 5000.0, -300.0, 23999.0] {
        assert!(kernels::pd_osc_1word_exact(f, 96000));
        for sr in [8000.0f64, 22050.0, 44100.0, 48000.0, 88200.0, 96000.0] {
            let c = (1.0 / sr) as f32 * 2.0f32.powi(43);
            let x = (f as f32 * c) as f64;
            assert_eq!(x.rem_euclid(2048.0), 0.0, "{} @{}", f, sr);
        }
    }
}

/// Cycle 135 (K6): constant, signal-rate, static-schedule message and run-time-queue frequency, above
/// and below sr/512: pdlang's osc~ is Pd's (the independent reference) bit for bit over 1 s, and a
/// 1-word constant slot is also the 1-word reference (the two agree there).
#[test]
fn osc_matches_pd_in_every_shape() {
    let n = 64 * 750;
    for &(f, sr) in CASES.iter().chain(LOW) {
        let want = pd_osc_ref(&|_| f, sr, n);
        let shapes = [
            to_dac(&[&format!("osc~ {}", f), "dac~"], &[(0, 1)]),
            to_dac(&[&format!("sig~ {}", f), "osc~", "dac~"], &[(0, 1), (1, 2)]),
            to_dac(
                &["loadbang", &format!("msg {}", f), "osc~ 0", "dac~"],
                &[(0, 1), (1, 2), (2, 3)],
            ),
            to_dac(
                &[
                    "loadbang",
                    "metro 10",
                    &format!("msg {}", f),
                    "osc~ 0",
                    "dac~",
                ],
                &[(0, 1), (1, 2), (2, 3), (3, 4)],
            ),
        ];
        for (k, text) in shapes.iter().enumerate() {
            let got = left(&jit(text, CompatMode::Pdlang, sr, n / 64));
            assert_bits(&got, &want, &format!("shape {} osc~ {} @{}", k, f, sr));
        }
        if kernels::pd_osc_1word_exact(f as f64, DEFAULT_MAX_SR) {
            assert_bits(
                &osc1_ref(&|_| f, sr, n),
                &want,
                &format!("1-word ref osc~ {} @{}", f, sr),
            );
        }
    }
    for &(f, sr) in HIGH {
        let text = to_dac(&[&format!("sig~ {}", f), "osc~", "dac~"], &[(0, 1), (1, 2)]);
        let got = left(&jit(&text, CompatMode::Pdlang, sr, n / 64));
        let want = left(&jit(&text, CompatMode::Libpd, sr, n / 64));
        assert_bits(&got, &want, &format!("sig~ {} @{}", f, sr));
    }
}

/// Cycle 135 (K6): pdlang mode's osc~ is libpd mode's bit for bit at every frequency and in every
/// shape, the low ones included (cycles 113-134 drifted there: `osc-1word` was module-wide).
#[test]
fn pdlang_osc_is_libpd_at_every_frequency() {
    let n = 64 * 750;
    for &(f, sr) in CASES.iter().chain(LOW) {
        for text in [
            to_dac(&[&format!("osc~ {}", f), "dac~"], &[(0, 1)]),
            to_dac(&[&format!("sig~ {}", f), "osc~", "dac~"], &[(0, 1), (1, 2)]),
        ] {
            let a = left(&jit(&text, CompatMode::Pdlang, sr, n / 64));
            let b = left(&jit(&text, CompatMode::Libpd, sr, n / 64));
            assert_bits(&a, &b, &format!("{} @{}", text, sr));
        }
    }
    // One module with a 1-word osc~ 440 and an exact osc~ 3 (left / right): both are Pd's.
    let both = "#N canvas 0 0 400 300 10;\n#X obj 10 10 osc~ 440;\n#X obj 100 10 osc~ 3;\n\
                #X obj 10 100 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n";
    let out = jit(both, CompatMode::Pdlang, 48000.0, n / 64);
    let right: Vec<f32> = out.chunks(128).flat_map(|b| b[64..].to_vec()).collect();
    assert_bits(
        &left(&out),
        &pd_osc_ref(&|_| 440.0, 48000.0, n),
        "both: osc~ 440",
    );
    assert_bits(&right, &pd_osc_ref(&|_| 3.0, 48000.0, n), "both: osc~ 3");
}
