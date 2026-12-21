//! Vanilla Pd 0.56-5's `slop~` in libpd / pdlang mode (`FilterKind::PdSlop` through `Signal::CFilt`,
//! `eval::pd_slop_step`; `src/d_filter.c` `slop_tilde_perform`): it lowers in both pd modes and is refused in hvcc mode
//! with the text it had before; the JIT's samples equal a Rust model of the `-ffast-math` libpd.a kernel bit for bit
//! over edge and random inputs (the clamps, both slew branches, NaN and infinite inputs, the block-end flush); the
//! scalar of every unconnected inlet is its creation argument; a float into an inlet sets its scalar; `set <float>`
//! lowers and a `set` without its float is refused by name; a fan-in of `log~` / `slop~` sources sums in Pd's DSP order.
use crate::compile::{build, Abi, Failure, Precision, Request};
use inkwell::context::Context;
use pdlang_front::ids::InletIdx;
use pdlang_front::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// The lowering's text for a connected `slop~` in hvcc mode, as before `slop~` was lowered in the pd modes.
const HVCC_CONNECTED: &str = "node 4 inlet 0 is driven by `slop~`, expected osc~/phasor~/sig~/*~/+~/-~//~/max~/min~/clip~/wrap~/lop~/hip~/noise~/bp~/abs~/exp~/q8_sqrt~/sqrt~/rsqrt~/q8_rsqrt~/cos~/rpole~/rzero~/rzero_rev~/biquad~/cpole~/czero~/czero_rev~/r~ (osc~/phasor~/sig~/*~/+~/-~//~/max~/min~/clip~/wrap~/lop~/hip~/noise~/bp~/abs~/exp~/q8_sqrt~/sqrt~/rsqrt~/q8_rsqrt~/cos~/rpole~/rzero~/rzero_rev~/biquad~/cpole~/czero~/czero_rev~/s~/r~/dac~ scope)";

fn request(text: &str, mode: CompatMode, precision: Precision, math_host: bool) -> Request<'_> {
    Request {
        path: "pslopsig_test.pd",
        text,
        compat: mode,
        random_seeds: None,
        noise_seeds: None,
        max_sr: 48000,
        abi: Abi::Ctx,
        include: &[],
        finite_math_only: false,
        math_host,
        precision,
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
    let ok = build(
        &ctx,
        &request(text, mode, Precision::Double, false),
        |_, _| -> Result<(), ()> { Ok(()) },
    )
    .is_ok();
    ok
}

/// The lowering's refusal text of `text` in `mode`.
fn refusal(text: &str, mode: CompatMode) -> String {
    let ctx = Context::create();
    let r = build(
        &ctx,
        &request(text, mode, Precision::Double, false),
        |_, _| -> Result<(), ()> { Ok(()) },
    );
    match r {
        Err(Failure::Lower(e, _)) => e.into_text(),
        Err(_) => panic!("{mode:?}: refused outside the lowering"),
        Ok(_) => panic!("{mode:?}: builds, a refusal was expected"),
    }
}

fn ir(text: &str, mode: CompatMode, precision: Precision, math_host: bool) -> String {
    let ctx = Context::create();
    let m = build(
        &ctx,
        &request(text, mode, precision, math_host),
        |_, _| -> Result<(), ()> { Ok(()) },
    )
    .unwrap_or_else(|_| panic!("builds in {mode:?} {precision:?}"))
    .0;
    m.print_to_string().to_string()
}

/// Both dac~ channels of `text` over `n` samples (48 kHz, `pdlang_process` per 64).
fn run(text: &str, mode: CompatMode, precision: Precision, n: usize) -> (Vec<f32>, Vec<f32>) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = build(
        &ctx,
        &request(text, mode, precision, false),
        |_, _| -> Result<(), ()> { Ok(()) },
    )
    .unwrap_or_else(|_| panic!("builds in {mode:?} {precision:?}"))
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
    /// A source of the value `v` for a signal inlet: a `sig~`, or for `inf` / `nan` a chain through `*~`.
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
                // inf - inf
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

/// `slop~ <args>` fed on each inlet `k` by `ins[k]` (`None`: left unconnected), into `dac~`.
fn slop_patch(args: &str, ins: [Option<&str>; 6]) -> String {
    let mut p = Pd::default();
    let s = p.obj(&format!("slop~{args}"));
    for (k, v) in ins.iter().enumerate() {
        if let Some(v) = v {
            let src = p.value(v);
            p.wire(src, s, InletIdx::new(k));
        }
    }
    p.dac(s);
    p.text()
}

/// Pd's `PD_BIGORSMALL` (m_pd.h): bit 29 of the float's bits equals bit 30.
fn big_or_small(x: f32) -> bool {
    let b = x.to_bits();
    ((b >> 1) ^ b) & 0x2000_0000 == 0
}

/// `x_coef = (2 * 3.14159) / sr` as `slop_tilde_dsp` computes it: a double quotient stored to a float.
fn coef(sr: f32) -> f32 {
    (super::super::eval::PD_FILT_TWOPI / f64::from(sr)) as f32
}

/// `a > b ? a : b` and `a < b ? a : b`: SSE's `maxss` / `minss`, which `-ffast-math` libpd.a uses for the clamps (a NaN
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

/// The kernel of the reference libpd.a (`objdump -d d_filter.o`, `slop_tilde_perform`): the increments clamp as
/// `maxss(minss(x, 1), 0)`, the limits as `maxss(x, 0)`, the compares are ordered.
struct Model {
    last: f32,
    n: u32,
    coef: f32,
}

impl Model {
    fn new() -> Model {
        Model {
            last: 0.0,
            n: 0,
            coef: coef(48000.0),
        }
    }
    /// One sample; `ins` = input, frequency, negative limit, negative frequency, positive limit, positive frequency.
    fn step(&mut self, ins: [f32; 6]) -> f32 {
        let [x, freq, neglimit, negfreq, poslimit, posfreq] = ins;
        let clamp = |v: f32| maxss(minss(v, 1.0), 0.0);
        let diff = x - self.last;
        let inc = clamp(freq * self.coef);
        let posinc = clamp(posfreq * self.coef);
        let neginc = clamp(negfreq * self.coef);
        let maxdiff = maxss(poslimit, 0.0);
        let mindiff = maxss(neglimit, 0.0);
        let diffinc = if diff > maxdiff {
            posinc * (diff - maxdiff) + inc * maxdiff
        } else if -mindiff > diff {
            neginc * (diff + mindiff) - inc * mindiff
        } else {
            inc * diff
        };
        let out = self.last + diffinc;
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

/// The C source's own arithmetic (`if (x < 0) x = 0; else if (x > 1) x = 1`, `if (m < 0) m = 0`, no flush), for the
/// inputs where it and the reference's `maxss` / `minss` agree: no NaN and no `-0`.
#[allow(clippy::manual_clamp)] // the source's `if` chain, which is not `clamp` for a NaN
fn c_step(last: f32, coef: f32, ins: [f32; 6]) -> f32 {
    let [x, freq, neglimit, negfreq, poslimit, posfreq] = ins;
    #[allow(clippy::manual_clamp)]
    let c01 = |mut v: f32| {
        if v < 0.0 {
            v = 0.0;
        } else if v > 1.0 {
            v = 1.0;
        }
        v
    };
    let diff = x - last;
    let inc = c01(freq * coef);
    let posinc = c01(posfreq * coef);
    let neginc = c01(negfreq * coef);
    let mut maxdiff = poslimit;
    let mut mindiff = neglimit;
    if maxdiff < 0.0 {
        maxdiff = 0.0;
    }
    if mindiff < 0.0 {
        mindiff = 0.0;
    }
    let diffinc = if diff > maxdiff {
        posinc * (diff - maxdiff) + inc * maxdiff
    } else if diff < -mindiff {
        neginc * (diff + mindiff) - inc * mindiff
    } else {
        inc * diff
    };
    last + diffinc
}

const VALUES: [&str; 14] = [
    "0", "1", "-1", "0.3", "-0.3", "2", "1500", "-500", "100000", "1e-30", "1e30", "3e38", "inf",
    "nan",
];

fn value_f32(v: &str) -> f32 {
    match v {
        "inf" => f32::INFINITY,
        "nan" => f32::NAN,
        _ => v.parse().unwrap(),
    }
}

/// A deterministic pseudo-random pick (an LCG), so the grid is the same on every run.
struct Lcg(u64);
impl Lcg {
    fn next(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % n
    }
}

/// libpd and pdlang mode lower `slop~`; hvcc mode refuses a connected one with the text it had before and drops an
/// unconnected one (and an unconnected `log~`) with a warning.
#[test]
fn lowers_in_pd_modes_and_hvcc_refusal_is_unchanged() {
    let connected = "#N canvas 0 0 1 1 10;\n#X obj 0 0 phasor~ 3;\n#X obj 0 0 *~ 100;\n#X obj 0 0 -~ 50;\n#X obj 0 0 slop~ 1 2 3 4 5;\n\
                     #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n";
    let lone_slop =
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 slop~ 1 2 3 4 5;\n#X obj 0 0 sig~ 0;\n#X obj 0 0 dac~;\n#X connect 1 0 2 0;\n";
    let lone_log =
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 log~ 2;\n#X obj 0 0 sig~ 0;\n#X obj 0 0 dac~;\n#X connect 1 0 2 0;\n";
    for mode in PD_MODES {
        assert!(builds(connected, mode), "{mode:?}");
        assert!(builds(lone_slop, mode), "{mode:?}");
        assert!(builds(lone_log, mode), "{mode:?}");
    }
    assert_eq!(refusal(connected, CompatMode::Hvcc), HVCC_CONNECTED);
    // An unconnected one has no effect without input: hvcc mode drops it with a `dropped-box` warning.
    for (lone, class) in [(lone_slop, "slop~"), (lone_log, "log~")] {
        let (ok, w) = pdlang_control::control::warn::collect(|| builds(lone, CompatMode::Hvcc));
        assert!(ok, "{class}");
        assert_eq!(w.len(), 1, "{class}: {w:?}");
        assert_eq!(w[0].name, pdlang_control::control::warn::DROPPED_BOX);
        assert!(
            w[0].starts_with(&format!("control: `{class}` (node 0): ")),
            "{}",
            w[0]
        );
    }
}

/// The IR of one `slop~`: one `x_coef` division in double at init, the clamps as `fcmp olt` / `ogt` selects, two ordered
/// slew compares, and no fast-math flag and no fma call in the default build.
#[test]
fn ir_shape() {
    for mode in PD_MODES {
        let t = ir(
            &slop_patch(" 1 2 3 4 5", [Some("1"), None, None, None, None, None]),
            mode,
            Precision::Double,
            false,
        );
        // `x_coef = (2 * 3.14159) / (double) sr`, rounded once to float
        assert!(
            t.contains("= fdiv double 6.283180e+00, %pdslop0_coef_srd"),
            "{t}"
        );
        assert!(t.contains("%pdslop0_coef = fptrunc double"), "{t}");
        // the three increments: `minss 1` then `maxss 0` as ordered compares and selects
        assert_eq!(t.matches("= fcmp olt float").count(), 3, "{t}");
        let ogt = |t: &str| {
            t.lines()
                .filter(|l| {
                    l.trim_start().starts_with("%pdslop_") && l.contains("= fcmp ogt float")
                })
                .count()
        };
        // 3 `maxss 0` of the increments and the 2 slew compares (the constant limits fold)
        assert_eq!(ogt(&t), 5, "{t}");
        // the two ordered slew compares: `diff > maxdiff` and `-mindiff > diff`
        assert!(
            t.contains("%pdslop_ispos = fcmp ogt float %pdslop_diff,"),
            "{t}"
        );
        assert!(
            t.contains("%pdslop_isneg = fcmp ogt float -2.000000e+00, %pdslop_diff"),
            "{t}"
        );
        assert!(!t.contains("fast"), "{t}");
        assert!(!t.contains("call float @llvm.fma"), "{t}");
    }
}

/// The JIT's samples equal the reference kernel's model bit for bit: a constant on every inlet over a grid of edge
/// values (zero, signs, the clamp thresholds, huge, tiny, infinite and NaN), 200 samples each so the block-end flush runs.
#[test]
fn values_match_the_reference_kernel() {
    let mut rng = Lcg(236);
    for mode in PD_MODES {
        let mut combos: Vec<[&str; 6]> = Vec::new();
        // each inlet swept alone over every value, the others at a baseline that exercises both slews
        let base = ["1", "2000", "0.3", "500", "0.2", "3000"];
        for k in 0..6 {
            for v in VALUES {
                let mut c = base;
                c[k] = v;
                combos.push(c);
            }
        }
        for _ in 0..60 {
            let mut c = base;
            for slot in c.iter_mut() {
                *slot = VALUES[rng.next(VALUES.len())];
            }
            combos.push(c);
        }
        for c in combos {
            let text = slop_patch("", c.map(Some));
            let (l, _) = run(&text, mode, Precision::Double, 200);
            let v: [f32; 6] = c.map(value_f32);
            let mut m = Model::new();
            for (i, got) in l.iter().enumerate() {
                let want = m.step(v);
                assert!(
                    same(*got, want),
                    "{mode:?} inputs {c:?} sample {i}: got {got:?} want {want:?}"
                );
            }
        }
    }
}

/// The model of the reference agrees with the C source's own arithmetic where the two define the same function: the
/// clamps differ only for a NaN (or `-0`), and the flush only changes `last` at a block end.
#[test]
fn reference_model_is_the_c_source_without_nan() {
    let mut rng = Lcg(7);
    let c = coef(48000.0);
    for _ in 0..20000 {
        let mut ins = [0f32; 6];
        for slot in ins.iter_mut() {
            let a = rng.next(2001) as f32 - 1000.0;
            let scale = [1.0f32, 0.001, 1e-5, 0.1][rng.next(4)];
            *slot = if a == 0.0 { 1.0 } else { a * scale };
        }
        let last = (rng.next(2001) as f32 - 1000.0) * 0.001;
        let mut m = Model::new();
        m.last = last;
        assert_eq!(
            m.step(ins).to_bits(),
            c_step(last, c, ins).to_bits(),
            "{ins:?} {last}"
        );
    }
}

/// Where the reference differs from the C source's `if` chains (a NaN reaches the clamps): an increment that is NaN
/// clamps to 1 (`minss` returns its second operand) and a NaN limit is 0.
#[test]
fn nan_clamps_follow_the_reference() {
    for mode in PD_MODES {
        // freq is NaN: inc = 1; with both limits large the middle branch gives `last + diff` = the input.
        let (l, _) = run(
            &slop_patch(
                " 0 1000000 0 1000000 0",
                [Some("0.5"), Some("nan"), None, None, None, None],
            ),
            mode,
            Precision::Double,
            8,
        );
        assert!(l.iter().all(|v| same(*v, 0.5)), "{mode:?} NaN freq: {l:?}");
        // a NaN positive limit is 0: the positive slew runs at posfreq (here 0 -> no motion), not a NaN.
        let (l, _) = run(
            &slop_patch(
                "",
                [
                    Some("0.5"),
                    Some("1500"),
                    None,
                    None,
                    Some("nan"),
                    Some("1500"),
                ],
            ),
            mode,
            Precision::Double,
            8,
        );
        let mut m = Model::new();
        for (i, v) in l.iter().enumerate() {
            let w = m.step([0.5, 1500.0, 0.0, 0.0, f32::NAN, 1500.0]);
            assert!(
                same(*v, w) && !v.is_nan(),
                "{mode:?} NaN limit sample {i}: {v} want {w}"
            );
        }
    }
}

/// An unconnected inlet's scalar is its creation argument (inlet `k` takes argument `k - 1`; the left inlet 0): a
/// symbol or a missing argument is 0 and the arguments past the fifth are ignored.
#[test]
fn creation_arguments_are_the_inlet_scalars() {
    for mode in PD_MODES {
        for (args, scalars) in [
            ("", [0.0, 0.0, 0.0, 0.0, 0.0]),
            (" 2000 0.3 500 0.2 3000", [2000.0, 0.3, 500.0, 0.2, 3000.0]),
            (" 2000 foo 500", [2000.0, 0.0, 500.0, 0.0, 0.0]),
            (" 1 2 3 4 5 6 7", [1.0, 2.0, 3.0, 4.0, 5.0]),
        ] {
            let text = slop_patch(args, [Some("1"), None, None, None, None, None]);
            let (l, _) = run(&text, mode, Precision::Double, 200);
            let mut m = Model::new();
            let ins = [
                1.0,
                scalars[0] as f32,
                scalars[1] as f32,
                scalars[2] as f32,
                scalars[3] as f32,
                scalars[4] as f32,
            ];
            for (i, got) in l.iter().enumerate() {
                let want = m.step(ins);
                assert!(
                    same(*got, want),
                    "{mode:?} slop~{args} sample {i}: {got} want {want}"
                );
            }
        }
    }
}

/// The kernel at a non-default sample rate takes `x_coef = 2 * 3.14159 / sr` from the run-time rate: the JIT at 44.1 kHz
/// equals the model with that coefficient.
#[test]
fn coefficient_follows_the_sample_rate() {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let text = slop_patch(
        " 2000 0.3 500 0.2 3000",
        [Some("1"), None, None, None, None, None],
    );
    for mode in PD_MODES {
        let ctx = Context::create();
        let m = build(
            &ctx,
            &request(&text, mode, Precision::Double, false),
            |_, _| -> Result<(), ()> { Ok(()) },
        )
        .unwrap_or_else(|_| panic!("builds"))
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
        unsafe { init.call(cp, 44100.0) };
        let mut model = Model::new();
        model.coef = coef(44100.0);
        assert_ne!(model.coef.to_bits(), coef(48000.0).to_bits());
        for _ in 0..3 {
            unsafe { proc_.call(cp, out.as_mut_ptr(), 64) };
            for got in &out[..64] {
                let want = model.step([1.0, 2000.0, 0.3, 500.0, 0.2, 3000.0]);
                assert!(same(*got, want), "{mode:?} 44.1 kHz: {got} want {want}");
            }
        }
    }
}

/// A float sent to an inlet sets the scalar the inlet reads: the left inlet is the constant input, each of inlets 1-5 its
/// parameter. The message-driven value starts at the creation argument (or 0) and steps at the message (a `del` of
/// 100 ms, sample 4800 of the 48 kHz run, which `pdlang_process` reaches at a 64-sample block start).
#[test]
fn a_float_sets_the_inlet_scalar() {
    for mode in PD_MODES {
        for k in 0..6usize {
            let mut p = Pd::default();
            let s = p.obj("slop~ 1500 0.4 800 0.3 2500");
            // inlets other than `k` stay at their scalars; the signal input is a +-1 square-ish step only when k != 0
            let lb = p.obj("loadbang");
            let m1 = p.msg("0.7");
            p.wire(lb, m1, InletIdx::new(0));
            p.wires.push((m1, 0, s, k));
            if k != 0 {
                let x = p.value("1");
                p.wire(x, s, InletIdx::new(0));
            }
            p.dac(s);
            let (l, _) = run(&p.text(), mode, Precision::Double, 400);
            let args = [0.0, 1500.0, 0.4, 800.0, 0.3, 2500.0];
            let mut ins = args;
            ins[0] = if k == 0 { 0.0 } else { 1.0 };
            ins[k] = 0.7;
            let mut model = Model::new();
            for (i, got) in l.iter().enumerate() {
                let want = model.step(ins.map(|v| v as f32));
                assert!(
                    same(*got, want),
                    "{mode:?} inlet {k} sample {i}: {got} want {want}"
                );
            }
        }
    }
}

/// A float into an inlet that has a signal connected is ignored (the signal replaces the scalar).
#[test]
fn a_float_into_a_connected_inlet_is_ignored() {
    for mode in PD_MODES {
        let mut p = Pd::default();
        let s = p.obj("slop~ 1500 0.4 800 0.3 2500");
        let x = p.value("1");
        let f = p.value("1000");
        let lb = p.obj("loadbang");
        let m = p.msg("0");
        p.wire(x, s, InletIdx::new(0));
        p.wire(f, s, InletIdx::new(1));
        p.wire(lb, m, InletIdx::new(0));
        p.wires.push((m, 0, s, 1));
        p.dac(s);
        let (l, _) = run(&p.text(), mode, Precision::Double, 200);
        let mut model = Model::new();
        for (i, got) in l.iter().enumerate() {
            let want = model.step([1.0, 1000.0, 0.4, 800.0, 0.3, 2500.0]);
            assert!(same(*got, want), "{mode:?} sample {i}: {got} want {want}");
        }
    }
}

/// A `set` without its float into a `slop~` is not lowered: refused naming `slop~` and `set`, in both pd modes, ahead
/// of the control plan's generic text for a `set` symbol. `set 0.5` and a plain float into the same inlet lower.
#[test]
fn set_is_refused_by_name() {
    let with = |body: &str| {
        let mut p = Pd::default();
        let s = p.obj("slop~ 100 1 100 1 100");
        let x = p.value("1");
        let lb = p.obj("loadbang");
        let m = p.msg(body);
        p.wire(x, s, InletIdx::new(0));
        p.wire(lb, m, InletIdx::new(0));
        p.wires.push((m, 0, s, 0));
        p.dac(s);
        p.text()
    };
    for mode in PD_MODES {
        // `set <float>` is lowered (its carriers; the rows vs libpd: tests/cases/covsigm.mk); a `set` without its
        // float (Pd's "Bad arguments") stays refused.
        assert!(builds(&with("set 0.5"), mode), "{mode:?}");
        let e = refusal(&with("set"), mode);
        assert!(
            e.contains("`slop~` (node 0)") && e.contains("`set`") && e.contains("not lowered"),
            "{mode:?}: {e}"
        );
        assert!(builds(&with("0.5"), mode), "{mode:?}");
    }
}

/// A slop~ output into a slop~: two in series, the second sees the first's per-sample output.
#[test]
fn series_follows_the_model() {
    for mode in PD_MODES {
        let mut p = Pd::default();
        let a = p.obj("slop~ 3000 0.4 800 0.3 3000");
        let b = p.obj("slop~ 1500 1000000 1500 1000000 1500");
        let x = p.value("1");
        p.wire(x, a, InletIdx::new(0));
        p.wire(a, b, InletIdx::new(0));
        p.dac(b);
        let (l, _) = run(&p.text(), mode, Precision::Double, 300);
        let (mut ma, mut mb) = (Model::new(), Model::new());
        for (i, got) in l.iter().enumerate() {
            let y = ma.step([1.0, 3000.0, 0.4, 800.0, 0.3, 3000.0]);
            let want = mb.step([y, 1500.0, 1e6, 1500.0, 1e6, 1500.0]);
            assert!(same(*got, want), "{mode:?} sample {i}: {got} want {want}");
        }
    }
}

/// Three `slop~` / `log~` outputs into one inlet: Pd sums a fan-in in the order of its DSP chain, which the sort
/// models for `log~` and `slop~` as signal-only sources (`delay::pd_order_src`). `pd_dsp_order` is `None` for a patch
/// whose signal edges leave a class it does not know, so a `Some` here is the class being known.
#[test]
fn dsp_order_knows_log_and_slop_sources() {
    for class in ["log~ 2", "slop~ 100 1 100 1 100"] {
        let mut p = Pd::default();
        let ph = p.obj("phasor~ 5");
        let a = p.obj(class);
        let b = p.obj(class);
        let c = p.obj(class);
        let m = p.obj("*~ 0.5");
        for s in [a, b, c] {
            p.wire(ph, s, InletIdx::new(0));
            p.wire(s, m, InletIdx::new(0));
        }
        p.dac(m);
        let text = p.text();
        for mode in PD_MODES {
            let (patch, _) = pdlang_front::pdtree::load_patch_file_include(
                "pslopsig_order.pd",
                &text,
                mode,
                &[],
            )
            .unwrap_or_else(|_| panic!("loads"));
            assert!(
                super::super::delay::pd_dsp_order(&patch).is_some(),
                "{mode:?} {class}: the sort does not know the class"
            );
        }
        // hvcc mode is untouched: `pd_dsp_order` is a pd-mode order, and the class is refused there anyway.
        assert!(
            matches!(
                {
                    let ctx = Context::create();
                    build(
                        &ctx,
                        &request(&text, CompatMode::Hvcc, Precision::Double, false),
                        |_, _| -> Result<(), ()> { Ok(()) },
                    )
                    .map(|_| ())
                },
                Err(Failure::Lower(..)) | Err(Failure::Load(_))
            ),
            "{class}"
        );
    }
}

/// `phasor~ 5 -> *~ 24 -> -~ 4` into three sources that all feed one `*~ 0.001` (dac left) and one `clip~ -3 3 -> *~ 0.25`
/// (dac right): the `pj235a_fan3` shape, where the edge order's sum differs in the `clip~` path.
fn fan3_patch(classes: [&str; 3]) -> String {
    let mut p = Pd::default();
    let ph = p.obj("phasor~ 5");
    let m = p.obj("*~ 24");
    let o = p.obj("-~ 4");
    p.wire(ph, m, InletIdx::new(0));
    p.wire(m, o, InletIdx::new(0));
    let srcs: Vec<usize> = classes.iter().map(|c| p.obj(c)).collect();
    let sc = p.obj("*~ 0.001");
    let cl = p.obj("clip~ -3 3");
    let sc2 = p.obj("*~ 0.25");
    let d = p.obj("dac~");
    for s in &srcs {
        p.wire(o, *s, InletIdx::new(0));
    }
    for s in &srcs {
        p.wire(*s, sc, InletIdx::new(0));
    }
    for s in &srcs {
        p.wire(*s, cl, InletIdx::new(0));
    }
    p.wire(cl, sc2, InletIdx::new(0));
    p.wire(sc, d, InletIdx::new(0));
    p.wire(sc2, d, InletIdx::new(1));
    p.text()
}

/// The two channels `fan3_patch` renders for a sum of the sources `s`: `sum * 0.001` and `clip(sum, -3, 3) * 0.25`.
fn fan3_channels(sum: f32) -> (f32, f32) {
    (sum * 0.001, sum.clamp(-3.0, 3.0) * 0.25)
}

/// Pd's `log_tilde_perform_scalar` with a constant base, as in `logsig_tests`.
fn pd_log(x: f32, base: f32) -> f32 {
    if x <= 0.0 {
        return -1000.0;
    }
    let mult: f32 = if base > 0.0 && base != 1.0 {
        (1.0f64 / f64::from(base).ln()) as f32
    } else {
        1.0
    };
    (f64::from(x).ln() * f64::from(mult)) as f32
}

/// Three `log~` into one inlet add in Pd's DSP-chain order, not the order the edges were made: the sum of the three
/// outputs is bit-equal to `(l2 + l3) + l1` of the patch's creation order (what libpd renders for this patch: the
/// p236 probe `p236o_log3` and `pj235a_fan3` are inf dB vs libpd), and the edge order `(l1 + l2) + l3`
/// differs from it somewhere in the run (so the test tells the two apart).
#[test]
fn fan_in_of_three_log_sums_in_pds_order() {
    let ramp = "#N canvas 0 0 1 1 10;\n#X obj 0 0 phasor~ 5;\n#X obj 0 0 *~ 24;\n#X obj 0 0 -~ 4;\n#X obj 0 0 dac~;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
    for mode in PD_MODES {
        let (x, _) = run(ramp, mode, Precision::Double, 9600);
        let (gl, gr) = run(
            &fan3_patch(["log~ 2", "log~ 10", "log~ 0.5"]),
            mode,
            Precision::Double,
            9600,
        );
        let mut differs = false;
        for (i, xi) in x.iter().enumerate() {
            let (a, b, c) = (pd_log(*xi, 2.0), pd_log(*xi, 10.0), pd_log(*xi, 0.5));
            let (wl, wr) = fan3_channels((b + c) + a);
            let (el, er) = fan3_channels((a + b) + c);
            assert!(
                same(gl[i], wl) && same(gr[i], wr),
                "{mode:?} sample {i}: got {} {} want {wl} {wr}",
                gl[i],
                gr[i]
            );
            differs |= !same(el, wl) || !same(er, wr);
        }
        assert!(
            differs,
            "the run does not tell Pd's order from the edge order"
        );
    }
}

/// The same three-source fan-in of `slop~` outputs: the sum follows Pd's DSP-chain order (the same order as for `log~`:
/// sources are visited from the last created, and each one's connections newest first).
#[test]
fn fan_in_of_three_slop_sums_in_pds_order() {
    let classes = [
        "slop~ 900 0.4 300 0.3 2200",
        "slop~ 2500 1000000 2500 1000000 2500",
        "slop~ 100 0 4000 0 700",
    ];
    let args: [[f32; 5]; 3] = [
        [900.0, 0.4, 300.0, 0.3, 2200.0],
        [2500.0, 1e6, 2500.0, 1e6, 2500.0],
        [100.0, 0.0, 4000.0, 0.0, 700.0],
    ];
    let ramp = "#N canvas 0 0 1 1 10;\n#X obj 0 0 phasor~ 5;\n#X obj 0 0 *~ 24;\n#X obj 0 0 -~ 4;\n#X obj 0 0 dac~;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
    for mode in PD_MODES {
        let (x, _) = run(ramp, mode, Precision::Double, 9600);
        let (gl, gr) = run(&fan3_patch(classes), mode, Precision::Double, 9600);
        let mut models = [Model::new(), Model::new(), Model::new()];
        let mut differs = false;
        for (i, xi) in x.iter().enumerate() {
            let y: Vec<f32> = models
                .iter_mut()
                .zip(&args)
                .map(|(m, a)| m.step([*xi, a[0], a[1], a[2], a[3], a[4]]))
                .collect();
            let (wl, wr) = fan3_channels((y[1] + y[2]) + y[0]);
            let (el, er) = fan3_channels((y[0] + y[1]) + y[2]);
            assert!(
                same(gl[i], wl) && same(gr[i], wr),
                "{mode:?} sample {i}: got {} {} want {wl} {wr}",
                gl[i],
                gr[i]
            );
            differs |= !same(el, wl) || !same(er, wr);
        }
        assert!(
            differs,
            "the run does not tell Pd's order from the edge order"
        );
    }
}

/// `-fprecision=single` and `-fmath=host` need no new work: the kernel is all binary32 with no libm call, so each flag
/// builds and gives the default build's kernel IR line for line.
#[test]
fn precision_and_math_flags_leave_the_kernel_alone() {
    let text = slop_patch(
        " 2000 0.3 500 0.2 3000",
        [Some("1"), None, None, None, None, None],
    );
    let kernel = |s: &str| {
        s.lines()
            .filter(|l| l.contains("%pdslop"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    for mode in PD_MODES {
        let default = ir(&text, mode, Precision::Double, false);
        assert!(kernel(&default).contains("%pdslop_out"));
        for (precision, host) in [
            (Precision::Single, false),
            (Precision::Double, true),
            (Precision::Single, true),
        ] {
            let t = ir(&text, mode, precision, host);
            assert_eq!(
                kernel(&t),
                kernel(&default),
                "{mode:?} {precision:?} {host}"
            );
        }
    }
}
