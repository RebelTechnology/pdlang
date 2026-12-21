//! Vanilla Pd 0.56-5's `lop~` with a signal on its cutoff inlet in libpd / pdlang mode (`FilterKind::PdLopSig` through
//! `Signal::CFilt`; `src/d_filter.c` `siglop_perf_vector`): it lowers in both pd modes and is refused in hvcc mode with the
//! text it had before; the JIT's samples equal a Rust model of the `-ffast-math` libpd.a kernel bit for bit over edge
//! and swept cutoffs (the clamps, the block-end flush); the creation argument and a float into the connected inlet are
//! ignored; an unconnected input reads zeros; a `lop~` without a signal cutoff keeps its own kernel.
use crate::compile::{build, Abi, Failure, Precision, Request};
use inkwell::context::Context;
use pdlang_front::ids::InletIdx;
use pdlang_front::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// The lowering's text for a signal on the cutoff inlet in hvcc mode, as before the pd modes lowered it.
const HVCC_REFUSAL: &str = "lop~ (node 2) inlet 1 is connected (from node 1); runtime cutoff changes (control inlet 1) are out of the signal-graph scope";

fn request(text: &str, mode: CompatMode) -> Request<'_> {
    Request {
        path: "plopsig_test.pd",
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
        host_block_multiple: 1,
    }
}

fn builds(text: &str, mode: CompatMode) -> bool {
    let ctx = Context::create();
    let ok = build(&ctx, &request(text, mode), |_, _| -> Result<(), ()> {
        Ok(())
    })
    .is_ok();
    ok
}

/// The lowering's refusal text of `text` in `mode`.
fn refusal(text: &str, mode: CompatMode) -> String {
    let ctx = Context::create();
    let r = build(&ctx, &request(text, mode), |_, _| -> Result<(), ()> {
        Ok(())
    });
    match r {
        Err(Failure::Lower(e, _)) => e.into_text(),
        Err(_) => panic!("{mode:?}: refused outside the lowering"),
        Ok(_) => panic!("{mode:?}: builds, a refusal was expected"),
    }
}

fn ir(text: &str, mode: CompatMode) -> String {
    let ctx = Context::create();
    let m = build(&ctx, &request(text, mode), |_, _| -> Result<(), ()> {
        Ok(())
    })
    .unwrap_or_else(|_| panic!("builds in {mode:?}"))
    .0;
    m.print_to_string().to_string()
}

/// Both dac~ channels of `text` over `n` samples (48 kHz, `pdlang_process` per 64).
fn run(text: &str, mode: CompatMode, n: usize) -> (Vec<f32>, Vec<f32>) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = build(&ctx, &request(text, mode), |_, _| -> Result<(), ()> {
        Ok(())
    })
    .unwrap_or_else(|_| panic!("builds in {mode:?}"))
    .0;
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = crate::lower::abi::test_proc::PlanarProc::get(&ee).unwrap();
    let sz = unsafe { size.call() } as usize;
    let mut ctxbuf = vec![0u128; sz / 16 + 1];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    let mut out = vec![0f32; 2 * 64];
    let (mut l, mut r) = (Vec::new(), Vec::new());
    unsafe { init.call(cp, 48000.0) };
    while l.len() < n {
        unsafe { proc_.call(cp, out.as_mut_ptr(), 64) };
        l.extend_from_slice(&out[..64]);
        r.extend_from_slice(&out[64..]);
    }
    l.truncate(n);
    r.truncate(n);
    (l, r)
}

/// Bit-equal, any NaN equal to any NaN, and a `-0` expected value is the `+0` the `dac~` accumulation (`s + 0`) stores.
fn same(a: f32, b: f32) -> bool {
    let b = b + 0.0;
    a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())
}

/// A patch text under construction: boxes by index, wires by (source, outlet, destination, inlet).
#[derive(Default)]
struct Pd {
    boxes: Vec<String>,
    wires: Vec<(usize, usize, usize, usize)>,
}

impl Pd {
    fn obj(&mut self, text: &str) -> usize {
        self.boxes.push(format!("#X obj 0 0 {text};"));
        self.boxes.len() - 1
    }
    fn msg(&mut self, text: &str) -> usize {
        self.boxes.push(format!("#X msg 0 0 {text};"));
        self.boxes.len() - 1
    }
    fn wire(&mut self, a: usize, b: usize, inlet: InletIdx) {
        self.wires.push((a, 0, b, inlet.index()));
    }
    /// A source of the value `v`: a `sig~`, or for `inf` / `nan` a chain through `*~`.
    fn value(&mut self, v: &str) -> usize {
        match v {
            "inf" => {
                let a = self.obj("sig~ 3e38");
                let b = self.obj("*~ 3e38");
                self.wire(a, b, InletIdx::new(0));
                b
            }
            "-inf" => {
                let a = self.obj("sig~ -3e38");
                let b = self.obj("*~ 3e38");
                self.wire(a, b, InletIdx::new(0));
                b
            }
            "nan" => {
                let a = self.value("inf");
                let n = self.obj("-~");
                self.wire(a, n, InletIdx::new(0));
                self.wire(a, n, InletIdx::new(1));
                n
            }
            _ => self.obj(&format!("sig~ {v}")),
        }
    }
    fn dac(&mut self, src: usize) {
        let d = self.obj("dac~");
        self.wire(src, d, InletIdx::new(0));
        self.wire(src, d, InletIdx::new(1));
    }
    fn text(&self) -> String {
        let mut s = String::from("#N canvas 0 0 1 1 10;\n");
        for b in &self.boxes {
            s.push_str(b);
            s.push('\n');
        }
        for (a, o, b, i) in &self.wires {
            s.push_str(&format!("#X connect {a} {o} {b} {i};\n"));
        }
        s
    }
}

/// `lop~ <args>` with constant `input` on inlet 0 (`None`: unconnected) and constant `cutoff` on inlet 1, into `dac~`.
fn lop_patch(args: &str, input: Option<&str>, cutoff: &str) -> String {
    let mut p = Pd::default();
    let i = input.map(|v| p.value(v));
    let c = p.value(cutoff);
    let l = p.obj(&format!("lop~{args}"));
    if let Some(i) = i {
        p.wire(i, l, InletIdx::new(0));
    }
    p.wire(c, l, InletIdx::new(1));
    p.dac(l);
    p.text()
}

/// `src` (a signal expression of `phasor~` ramps, written as boxes) into `dac~`: the per-sample values a probe's inlet sees.
fn ramp_patch(freq: &str, mul: &str, off: &str) -> (Pd, usize) {
    let mut p = Pd::default();
    let a = p.obj(&format!("phasor~ {freq}"));
    let b = p.obj(&format!("*~ {mul}"));
    let c = p.obj(&format!("-~ {off}"));
    p.wire(a, b, InletIdx::new(0));
    p.wire(b, c, InletIdx::new(0));
    (p, c)
}

/// Pd's `PD_BIGORSMALL` (m_pd.h): bit 29 of the float's bits equals bit 30.
fn big_or_small(x: f32) -> bool {
    let b = x.to_bits();
    ((b >> 1) ^ b) & 0x2000_0000 == 0
}

/// `x_conversion = (2 * 3.14159) / sr` as `siglop_dsp` computes it: a double quotient stored to a float.
fn conversion(sr: f32) -> f32 {
    (super::super::eval::PD_FILT_TWOPI / f64::from(sr)) as f32
}

/// `a > b ? a : b` and `a < b ? a : b`: SSE's `maxss` / `minss`, which `-ffast-math` libpd.a uses for the clamp (a NaN
/// gives the second operand).
fn maxss(a: f32, b: f32) -> f32 {
    if a > b {
        a
    } else {
        b
    }
}
fn minss(a: f32, b: f32) -> f32 {
    if a < b {
        a
    } else {
        b
    }
}

/// The kernel of the reference libpd.a (`objdump -d d_filter.o`, `siglop_perf_vector`): `coef = minss(maxss(cutoff *
/// x_conversion, 0), 1)`, `last = last * (1 - coef) + in * coef`, the `PD_BIGORSMALL` flush of `last` after every 64th
/// sample.
struct Model {
    last: f32,
    n: u32,
    conv: f32,
}

impl Model {
    fn new() -> Model {
        Model {
            last: 0.0,
            n: 0,
            conv: conversion(48000.0),
        }
    }
    fn step(&mut self, x: f32, cutoff: f32) -> f32 {
        let coef = minss(maxss(cutoff * self.conv, 0.0), 1.0);
        let out = self.last * (1.0 - coef) + x * coef;
        self.last = out;
        self.n += 1;
        if self.n == 64 {
            self.n = 0;
            if big_or_small(self.last) {
                self.last = 0.0;
            }
        }
        out
    }
}

/// The C source's own arithmetic (`if (coef > 1) coef = 1; else if (coef < 0) coef = 0`, no flush), for the inputs where
/// it and the reference's `maxss` / `minss` agree: no NaN and no `-0`.
#[allow(clippy::manual_clamp)] // the source's `if` chain, which is not `clamp` for a NaN
fn c_step(last: f32, conv: f32, x: f32, cutoff: f32) -> f32 {
    let mut coef = cutoff * conv;
    if coef > 1.0 {
        coef = 1.0;
    } else if coef < 0.0 {
        coef = 0.0;
    }
    coef * x + (1.0 - coef) * last
}

const VALUES: [&str; 17] = [
    "0", "1", "-1", "0.3", "-0.3", "2", "1500", "-500", "7639", "7640", "100000", "1e-30", "1e30",
    "3e38", "-3e38", "inf", "nan",
];

fn value_f32(v: &str) -> f32 {
    match v {
        "inf" => f32::INFINITY,
        "nan" => f32::NAN,
        _ => v.parse().unwrap(),
    }
}

/// libpd and pdlang mode lower a signal on the cutoff inlet; hvcc mode refuses it with the text it had before.
#[test]
fn lowers_in_pd_modes_and_hvcc_refusal_is_unchanged() {
    let text = "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 1;\n#X obj 0 0 sig~ 300;\n#X obj 0 0 lop~ 100;\n#X obj 0 0 dac~;\n\
                #X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n";
    for mode in PD_MODES {
        assert!(builds(text, mode), "{mode:?}");
    }
    assert_eq!(refusal(text, CompatMode::Hvcc), HVCC_REFUSAL);
}

/// The IR of one signal-cutoff `lop~`: one `x_conversion` division in double at init, the per-sample clamp (`maxss 0`
/// then `minss 1`) as ordered compares and selects, `1 - coef`, no fast-math flag and no fma call; a `lop~` without a
/// signal cutoff has none of it.
#[test]
fn ir_shape() {
    for mode in PD_MODES {
        let t = ir(&lop_patch("", Some("1"), "300"), mode);
        assert!(
            t.contains("= fdiv double 6.283180e+00, %pdlopsig0_coef_srd"),
            "{t}"
        );
        assert!(t.contains("%pdlopsig0_coef = fptrunc double"), "{t}");
        assert!(t.contains("%pdlopsig_coef_x = fmul float"), "{t}");
        assert!(t.contains("%pdlopsig_coef_mx_c = fcmp ogt float"), "{t}");
        assert!(t.contains("%pdlopsig_coef = select i1"), "{t}");
        assert!(
            t.contains("= fsub float 1.000000e+00, %pdlopsig_coef"),
            "{t}"
        );
        assert!(!t.contains("fast"), "{t}");
        assert!(!t.contains("call float @llvm.fma"), "{t}");
        // a constant-cutoff lop~ is the scalar kernel
        let c = ir(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 1;\n#X obj 0 0 lop~ 300;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n",
            mode,
        );
        assert!(!c.contains("pdlopsig"), "{c}");
        assert!(c.contains("pdlop0_coef"), "{c}");
    }
}

/// The JIT's samples equal the reference kernel's model bit for bit: a constant input and cutoff over a grid of edge
/// values (zero, signs, the clamp threshold 1 / x_conversion = 7639.4, huge, tiny, infinite and NaN), 200 samples each so
/// the block-end flush runs.
#[test]
fn values_match_the_reference_kernel() {
    for mode in PD_MODES {
        for x in ["0", "1", "-0.3", "1e30", "-1e30", "1e-30", "inf", "nan"] {
            for c in VALUES {
                let (l, _) = run(&lop_patch("", Some(x), c), mode, 200);
                let (xv, cv) = (value_f32(x), value_f32(c));
                let mut m = Model::new();
                for (i, got) in l.iter().enumerate() {
                    let want = m.step(xv, cv);
                    assert!(
                        same(*got, want),
                        "{mode:?} input {x} cutoff {c} sample {i}: got {got:?} want {want:?}"
                    );
                }
            }
        }
    }
}

/// The model of the reference agrees with the C source's own arithmetic where the two define the same function: the
/// clamp differs only for a NaN (or `-0`), and the flush only changes `last` at a block end.
#[test]
fn reference_model_is_the_c_source_without_nan() {
    let conv = conversion(48000.0);
    let mut s = 12345u64;
    let mut next = |n: u64| {
        s = s
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (s >> 33) % n
    };
    for _ in 0..20000 {
        let x = (next(2001) as f32 - 1000.0) * 0.001;
        let cutoff = (next(30001) as f32 - 10000.0) * [1.0f32, 0.01, 10.0][next(3) as usize];
        let cutoff = if cutoff == 0.0 { 1.0 } else { cutoff };
        let last = (next(2001) as f32 - 1000.0) * 0.001;
        let mut m = Model::new();
        m.last = last;
        assert_eq!(
            m.step(x, cutoff).to_bits(),
            c_step(last, conv, x, cutoff).to_bits(),
            "{x} {cutoff} {last}"
        );
    }
}

/// A NaN cutoff reaches the clamp: `maxss` returns its second operand, so the coefficient is 0 and the output holds;
/// an infinite cutoff is 1 (a pass-through); a negative or zero cutoff holds the output at 0.
#[test]
fn clamp_edges_follow_the_reference() {
    for mode in PD_MODES {
        for (cutoff, want) in [
            ("nan", 0.0f32),
            ("-500", 0.0),
            ("0", 0.0),
            ("-3e38", 0.0),
            ("inf", 0.5),
            ("100000", 0.5),
            ("7640", 0.5),
        ] {
            let (l, _) = run(&lop_patch("", Some("0.5"), cutoff), mode, 8);
            assert!(
                l.iter().all(|v| same(*v, want)),
                "{mode:?} cutoff {cutoff}: {l:?}"
            );
        }
    }
}

/// The block-end flush of `last`: a state above 2^65 is zeroed after the 64th sample. A coefficient of 0.5 (cutoff =
/// 0.5 / x_conversion) on a constant 1e30 climbs to 1e30 within a block; the next block restarts from 0, so its first
/// sample is 0.5e30, not the 0.75e30 an unflushed state gives. A tiny state (1e-30, below 2^-63) is flushed too.
#[test]
fn block_end_flush() {
    let half = 0.5 / conversion(48000.0);
    for mode in PD_MODES {
        for x in ["1e30", "1e-30"] {
            let (l, _) = run(&lop_patch("", Some(x), &format!("{half}")), mode, 192);
            let xv = value_f32(x);
            let mut m = Model::new();
            for (i, got) in l.iter().enumerate() {
                let want = m.step(xv, half);
                assert!(
                    same(*got, want),
                    "{mode:?} {x} sample {i}: {got:?} vs {want:?}"
                );
            }
            // the first sample of each block is 0.5 * x: `last` was flushed to 0 at the block's end
            assert!(
                same(l[64], l[0]) && same(l[128], l[0]),
                "{mode:?} {x}: {:?} {:?} {:?}",
                l[0],
                l[64],
                l[128]
            );
            assert!(same(l[0], 0.5 * xv), "{mode:?} {x}: {:?}", l[0]);
        }
    }
}

/// A swept cutoff and a moving input (two `phasor~` ramps): the per-sample coefficient follows the cutoff signal. The
/// expected samples run the model over the ramps' own values, read from patches that put each ramp on the `dac~`.
#[test]
fn swept_cutoff_follows_the_model() {
    for mode in PD_MODES {
        let (mut pi, i_out) = ramp_patch("110", "2", "1");
        pi.dac(i_out);
        let (mut pc, c_out) = ramp_patch("30", "12000", "1500");
        pc.dac(c_out);
        let n = 4800;
        let (xs, _) = run(&pi.text(), mode, n);
        let (cs, _) = run(&pc.text(), mode, n);
        let (mut p, ci) = ramp_patch("30", "12000", "1500");
        let xi = {
            let a = p.obj("phasor~ 110");
            let b = p.obj("*~ 2");
            let c = p.obj("-~ 1");
            p.wire(a, b, InletIdx::new(0));
            p.wire(b, c, InletIdx::new(0));
            c
        };
        let l = p.obj("lop~");
        p.wire(xi, l, InletIdx::new(0));
        p.wire(ci, l, InletIdx::new(1));
        p.dac(l);
        let (got, _) = run(&p.text(), mode, n);
        let mut m = Model::new();
        for i in 0..n {
            let want = m.step(xs[i], cs[i]);
            assert!(
                same(got[i], want),
                "{mode:?} sample {i}: x {} cutoff {}: got {:?} want {want:?}",
                xs[i],
                cs[i],
                got[i]
            );
        }
        // the sweep covers the three clamp regions: below 0, inside, above 1 / x_conversion
        let conv = conversion(48000.0);
        assert!(cs.iter().any(|c| *c < 0.0));
        assert!(cs.iter().any(|c| *c * conv > 0.0 && *c * conv < 1.0));
        assert!(cs.iter().any(|c| *c * conv > 1.0));
    }
}

/// The creation argument is the cutoff inlet's scalar: unused while a signal is connected (Pd's `siglop_new` argument
/// only seeds `signalinlet_new`).
#[test]
fn creation_argument_is_ignored() {
    for mode in PD_MODES {
        let with = run(&lop_patch(" 4000", Some("1"), "300"), mode, 200).0;
        let without = run(&lop_patch("", Some("1"), "300"), mode, 200).0;
        assert!(
            with.iter().zip(&without).all(|(a, b)| same(*a, *b)),
            "{mode:?}"
        );
        let mut m = Model::new();
        assert!(
            with.iter().all(|g| same(*g, m.step(1.0, 300.0))),
            "{mode:?}"
        );
    }
}

/// An unconnected input inlet reads zeros: the output stays 0.
#[test]
fn unconnected_input_reads_zero() {
    for mode in PD_MODES {
        let (l, _) = run(&lop_patch("", None, "1500"), mode, 128);
        assert!(l.iter().all(|v| same(*v, 0.0)), "{mode:?}: {l:?}");
    }
}

/// A float into the cutoff inlet beside a signal edge is ignored (a signal replaces the inlet's scalar): the output is
/// the signal-cutoff filter's, at the signal's value.
#[test]
fn a_float_into_the_connected_inlet_is_ignored() {
    for mode in PD_MODES {
        let mut p = Pd::default();
        let x = p.value("1");
        let c = p.value("600");
        let l = p.obj("lop~ 4000");
        let lb = p.obj("loadbang");
        let m = p.msg("9000");
        p.wire(x, l, InletIdx::new(0));
        p.wire(c, l, InletIdx::new(1));
        p.wire(lb, m, InletIdx::new(0));
        p.wire(m, l, InletIdx::new(1));
        p.dac(l);
        let (got, _) = run(&p.text(), mode, 200);
        let mut model = Model::new();
        for (i, g) in got.iter().enumerate() {
            let want = model.step(1.0, 600.0);
            assert!(same(*g, want), "{mode:?} sample {i}: {g:?} vs {want:?}");
        }
    }
}

/// Two signal-cutoff `lop~` in series each keep their own state.
#[test]
fn series_follows_the_model() {
    for mode in PD_MODES {
        let mut p = Pd::default();
        let x = p.value("1");
        let c1 = p.value("1500");
        let c2 = p.value("700");
        let a = p.obj("lop~");
        let b = p.obj("lop~");
        p.wire(x, a, InletIdx::new(0));
        p.wire(c1, a, InletIdx::new(1));
        p.wire(a, b, InletIdx::new(0));
        p.wire(c2, b, InletIdx::new(1));
        p.dac(b);
        let (got, _) = run(&p.text(), mode, 300);
        let (mut ma, mut mb) = (Model::new(), Model::new());
        for (i, g) in got.iter().enumerate() {
            let want = mb.step(ma.step(1.0, 1500.0), 700.0);
            assert!(same(*g, want), "{mode:?} sample {i}: {g:?} vs {want:?}");
        }
    }
}
