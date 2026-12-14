//! `-fprecision=single`: the pd modes' control-rate value maths and expr functions in binary32. The JIT of the ctx
//! module that `compile::build` makes with `Precision::Single` equals Pd's formula written out here in binary32
//! (glibc's float functions, float constants, float arithmetic in the double kernel's order) bit for bit, in both
//! pd modes: control `mtof` .. `rmstodb` and `exp` at every branch edge and on a ramp, control `line`'s ramp,
//! control `tabread4`, `array sum` / `quantile`, env~'s window and dB output, control `expr` / `expr~` functions.
//! Each formula is first checked against the default (double) build with its double form, so the model's inputs
//! (times, table contents, window order) are the build's. `array random`'s draw is the double build's. The IR has
//! none of the moved double operations (with `-fmath=host` the float imports `pdlang_<name>f`); hvcc mode's IR is
//! the same with the flag and without.
use super::*;
use crate::compile::{build, Abi, Precision, Request};
use inkwell::context::Context;
use pdlang_front::pdparse::CompatMode;
use std::cell::RefCell;

const MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

// glibc's own functions: the JIT calls these (`nobuiltin`), and Rust's f32 / f64 maths need not be glibc's.
extern "C" {
    fn expf(x: f32) -> f32;
    fn logf(x: f32) -> f32;
    fn cosf(x: f32) -> f32;
    fn powf(x: f32, y: f32) -> f32;
    fn atan2f(x: f32, y: f32) -> f32;
    fn floorf(x: f32) -> f32;
    fn exp(x: f64) -> f64;
    fn log(x: f64) -> f64;
    fn cos(x: f64) -> f64;
    fn pow(x: f64, y: f64) -> f64;
    fn atan2(x: f64, y: f64) -> f64;
    fn floor(x: f64) -> f64;
}

#[repr(C)]
struct Atom {
    ty: u32,
    f: f32,
    s: *const std::os::raw::c_char,
}

thread_local! {
    static SEEN: RefCell<Vec<(String, f32)>> = const { RefCell::new(Vec::new()) };
}

extern "C" fn hook(
    _c: *mut u8,
    label: *const std::os::raw::c_char,
    _ts: u32,
    a: *const Atom,
    n: i32,
) {
    let l = unsafe { std::ffi::CStr::from_ptr(label) }
        .to_string_lossy()
        .into_owned();
    let atoms = unsafe { std::slice::from_raw_parts(a, n as usize) };
    for x in atoms {
        if x.ty == 1 {
            SEEN.with(|s| s.borrow_mut().push((l.clone(), x.f)));
        }
    }
}

/// The ctx module `compile::build` makes of `text` in `mode` at `precision`, `-fmath=host` or not.
fn module<'c>(
    ctx: &'c Context,
    text: &str,
    mode: CompatMode,
    precision: Precision,
    math_host: bool,
) -> inkwell::module::Module<'c> {
    let req = Request {
        path: "pprecctl_test.pd",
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
    };
    match build(ctx, &req, |_, _| -> Result<(), ()> { Ok(()) }) {
        Ok((m, _)) => m,
        Err(crate::compile::Failure::Lower(e, _)) => panic!("{mode:?} {precision:?}: {e}"),
        Err(crate::compile::Failure::Verify(e)) => panic!("{mode:?} {precision:?}: {e}"),
        Err(_) => panic!("builds in {mode:?} {precision:?}"),
    }
}

fn ir(text: &str, mode: CompatMode, precision: Precision, math_host: bool) -> String {
    let ctx = Context::create();
    let m = module(&ctx, text, mode, precision, math_host);
    m.print_to_string().to_string()
}

/// The float prints `(label, value)` and both dac~ channels of `text` over `n` samples (48 kHz, blocks of 64).
#[allow(clippy::type_complexity)]
fn run(
    text: &str,
    mode: CompatMode,
    precision: Precision,
    n: usize,
) -> (Vec<(String, f32)>, Vec<f32>, Vec<f32>) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = module(&ctx, text, mode, precision, false);
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    if let Some(f) = m.get_function("pdlang_host_print") {
        ee.add_global_mapping(&f, hook as *const () as usize);
    }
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
    SEEN.with(|s| s.borrow_mut().clear());
    unsafe { init.call(cp, 48000.0) };
    while l.len() < n {
        unsafe { proc_.call(cp, out.as_mut_ptr(), 64) };
        l.extend_from_slice(&out[..64]);
        r.extend_from_slice(&out[64..]);
    }
    (SEEN.with(|s| s.borrow().clone()), l, r)
}

/// The values printed under `label`.
fn printed(p: &[(String, f32)], label: &str) -> Vec<f32> {
    p.iter()
        .filter(|(l, _)| l == label)
        .map(|(_, v)| *v)
        .collect()
}

fn same(a: f32, b: f32) -> bool {
    a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())
}

/// A table `name` of `vals` (a graph: one box of the parent).
fn array(name: &str, vals: &[&str]) -> String {
    format!(
        "#N canvas 0 0 450 300 (subpatch) 0;\n#X array {name} {} float 0;\n#A 0 {};\n\
         #X coords 0 1 {} -1 200 140 1 0 0;\n#X restore 0 0 graph;\n",
        vals.len(),
        vals.join(" "),
        vals.len()
    )
}

/// A 1 ms counter `n = 0, 1, ...` through `src` (boxes 6.., their first box's inlet fed by the counter, the last
/// box's outlet the value) into `[t f f]`: the value is printed `i`, then through `obj` and printed `o`. Box 0 is
/// `pre` (a graph or a placeholder box), an idle `[r pin]` keeps the patch on the run-time queue.
fn counter_patch(pre: &str, src: &[&str], obj: &str) -> String {
    let mut s = format!(
        "#N canvas 0 0 1 1 10;\n{pre}#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X obj 0 0 f;\n\
         #X obj 0 0 + 1;\n#X obj 0 0 r pin;\n"
    );
    for x in src {
        s += &format!("#X obj 0 0 {x};\n");
    }
    let t = 6 + src.len();
    s += &format!(
        "#X obj 0 0 t f f;\n#X obj 0 0 {obj};\n#X obj 0 0 print o;\n#X obj 0 0 print i;\n\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 3 1;\n\
         #X connect 3 0 6 0;\n"
    );
    for k in 0..src.len() - 1 {
        s += &format!("#X connect {} 0 {} 0;\n", 6 + k, 7 + k);
    }
    s += &format!(
        "#X connect {} 0 {t} 0;\n#X connect {t} 1 {} 0;\n#X connect {t} 0 {} 0;\n#X connect {} 0 {} 0;\n",
        t - 1,
        t + 3,
        t + 1,
        t + 1,
        t + 2
    );
    s
}

/// `(input, output)` value pairs.
type Pairs = Vec<(f32, f32)>;

/// The `(i, o)` pairs of a [`counter_patch`] run.
fn pairs(p: &[(String, f32)]) -> Vec<(f32, f32)> {
    let (i, o) = (printed(p, "i"), printed(p, "o"));
    assert_eq!(i.len(), o.len());
    i.into_iter().zip(o).collect()
}

/// Pd 0.56-5 x_acoustics.c / `exp_float` in binary32: the signal objects' single forms (float constants, a constant
/// expression of doubles rounded once), `expf` / `logf`; the compares and clamps are the double kernel's.
#[allow(clippy::excessive_precision, clippy::approx_constant)]
fn ctl_single(obj: &str, f: f32) -> f32 {
    const LOGTEN: f64 = 2.302585092994046;
    let clamp = |m: f32| if f < m { f } else { m };
    unsafe {
        match obj {
            "mtof" => {
                if f <= -1500.0 {
                    0.0
                } else {
                    8.17579891564f32 * expf(0.0577622650f32 * clamp(1499.0))
                }
            }
            "ftom" => {
                if f > 0.0 {
                    17.3123405046f32 * logf(0.12231220585f32 * f)
                } else {
                    -1500.0
                }
            }
            "dbtopow" | "dbtorms" => {
                if f <= 0.0 {
                    0.0
                } else {
                    let (m, k) = if obj == "dbtopow" {
                        (870.0, (LOGTEN * 0.1) as f32)
                    } else {
                        (485.0, (LOGTEN * 0.05) as f32)
                    };
                    expf(k * (clamp(m) - 100.0))
                }
            }
            "exp" => {
                if (f as f64) > 87.3365 {
                    f32::from_bits(pdlang_control::control::PD_EXP_MAX_BITS)
                } else {
                    expf(f)
                }
            }
            _ => {
                if f <= 0.0 {
                    0.0
                } else {
                    let k = (if obj == "powtodb" { 10.0 } else { 20.0 } / LOGTEN) as f32;
                    let g = 100.0 + k * logf(f);
                    if g > 0.0 {
                        g
                    } else {
                        0.0
                    }
                }
            }
        }
    }
}

const CTL_OBJS: [&str; 7] = [
    "mtof", "ftom", "dbtopow", "dbtorms", "powtodb", "rmstodb", "exp",
];

/// Every branch edge of the seven routines (the clamps -1500 / 1499 / 485 / 870, MAXLOG, zero, tiny, huge).
const EDGES: [&str; 36] = [
    "-3000", "-1500", "-1499.99", "-1000", "-100.5", "-1", "-0.001", "0", "1e-30", "1e-07",
    "0.001", "0.5", "1", "10.25", "33.3", "60.25", "69", "69.5", "87.3365", "87.33651", "87.3366",
    "88", "100", "127.99", "440", "484", "485", "486", "869.5", "870", "871", "1498.5", "1499",
    "1500", "22050", "1e+30",
];

/// The `(i, o)` pairs of `obj` fed every [`EDGES`] value (a table read by the counter) and of a ramp
/// `n * k - c` over its range.
fn ctl_runs(obj: &str, mode: CompatMode, precision: Precision) -> (Pairs, Pairs) {
    let edges = counter_patch(&array("pev", &EDGES), &["tabread pev"], obj);
    let (k, c) = match obj {
        "mtof" => ("1.37", "2000"),
        "ftom" => ("6.3", "100"),
        "exp" => ("0.0517", "100"),
        "powtodb" => ("0.00113", "1"),
        "rmstodb" => ("0.00071", "0.5"),
        _ => ("0.31", "100"),
    };
    let ramp = counter_patch(
        "#X obj 0 0 f;\n",
        &[&format!("* {k}"), &format!("- {c}")],
        obj,
    );
    let (pe, _, _) = run(&edges, mode, precision, 48 * (EDGES.len() + 4));
    let (pr, _, _) = run(&ramp, mode, precision, 48 * 3000);
    (pairs(&pe), pairs(&pr))
}

/// Control `mtof` .. `rmstodb` and `exp`, both pd modes: every edge value and every ramp value of the single build
/// equals Pd's binary32 formula; the ramp moves against the double build, within the objects' `single:` bounds.
#[test]
fn single_ctl_acoustic_bit_exact() {
    for mode in MODES {
        for obj in CTL_OBJS {
            let (edges, ramp) = ctl_runs(obj, mode, Precision::Single);
            assert!(edges.len() >= EDGES.len(), "{mode:?} {obj}: {edges:?}");
            let got: Vec<f32> = edges.iter().map(|p| p.0).collect();
            for e in EDGES {
                let x: f32 = e.parse().unwrap();
                assert!(
                    got.iter().any(|g| same(*g, x)),
                    "{mode:?} {obj}: edge {e} not fed"
                );
            }
            for (x, y) in edges.iter().chain(&ramp) {
                let want = ctl_single(obj, *x);
                assert!(
                    same(*y, want),
                    "{mode:?} {obj} x={x}: got {y:?} want {want:?}"
                );
            }
            let (_, dramp) = ctl_runs(obj, mode, Precision::Double);
            assert_eq!(dramp.len(), ramp.len(), "{mode:?} {obj}");
            // The bounds hold over the object's domain of docs/DESIGN-inexact.md section 3 (as the signal
            // objects' test): far outside it (mtof of -1499) the argument's own rounding is a larger error.
            let (dlo, dhi) = match obj {
                "mtof" => (0.0, 127.0),
                "ftom" => (8.18, 12500.0),
                "dbtopow" | "dbtorms" => (0.0, 120.0),
                "powtodb" => (1e-10, 100.0),
                "rmstodb" => (1e-5, 10.0),
                _ => (-10.0, 10.0),
            };
            let mut moved = 0;
            for ((dx, dy), (x, y)) in dramp.iter().zip(&ramp) {
                assert!(same(*dx, *x), "{mode:?} {obj}: input moved");
                if !same(*dy, *y) {
                    moved += 1;
                    if !(dlo..=dhi).contains(x) {
                        continue;
                    }
                    let e = (*dy as f64 - *y as f64).abs();
                    let bound = match obj {
                        "ftom" | "powtodb" | "rmstodb" => 3e-5,
                        // single:dbtopow~'s measured worst relative error is 1.9e-6.
                        "dbtopow" => 2e-6 * (*dy as f64).abs(),
                        _ => 1e-6 * (*dy as f64).abs(),
                    };
                    assert!(e <= bound, "{mode:?} {obj} x={x}: double {dy} single {y}");
                }
            }
            if obj != "exp" {
                assert!(
                    moved > 0,
                    "{mode:?} {obj}: the single build equals the double one"
                );
            }
        }
    }
}

/// A `line 0 20` sent `S` then `T DUR` at load: the jump, the ramp's ticks every 20 ms, the target.
fn line_patch(s: &str, t: &str, dur: &str) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 {s} \\, {t} {dur};\n#X obj 0 0 line 0 20;\n\
         #X obj 0 0 print o;\n#X obj 0 0 r pin;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n"
    )
}

/// Control `line`, both pd modes: the single build's ramp is `((t - s) * (float) inv) * (float) d + s` at each
/// tick (`d` = 20 j ms in Pd units, `inv` = 1 / (DUR ms in Pd units); the sample clock's units are Pd's times a
/// power of two, which the float product does not see), the double build's `(float)(((double)(t - s) * inv) * d +
/// s)`; the two differ, by at most an ulp of the ramp's range.
#[test]
fn single_ctl_line_bit_exact() {
    const U: f64 = 14112.0;
    for (s, t, dur) in [("0.3", "977.7", "2900"), ("-5.25", "13.1", "1000")] {
        let (sv, tv, dv): (f32, f32, f64) =
            (s.parse().unwrap(), t.parse().unwrap(), dur.parse().unwrap());
        let ticks = (dv / 20.0) as usize;
        let inv = 1.0 / (dv * U);
        for mode in MODES {
            let text = line_patch(s, t, dur);
            let mut outs = Vec::new();
            for p in [Precision::Double, Precision::Single] {
                let (pr, _, _) = run(&text, mode, p, 48 * (dv as usize + 100));
                let o = printed(&pr, "o");
                assert_eq!(o.len(), ticks + 2, "{mode:?} {p:?}: {o:?}");
                assert!(same(o[0], sv) && same(o[1], sv), "{mode:?} {p:?}: {o:?}");
                assert!(same(o[ticks + 1], tv), "{mode:?} {p:?}: {o:?}");
                for (j, y) in o.iter().enumerate().take(ticks).skip(2) {
                    let d = (j - 1) as f64 * 20.0 * U;
                    let want = if p == Precision::Single {
                        (((tv - sv) * inv as f32) * d as f32) + sv
                    } else {
                        ((((tv - sv) as f64 * inv) * d) + sv as f64) as f32
                    };
                    assert!(
                        same(*y, want),
                        "{mode:?} {p:?} tick {j}: got {y} want {want}"
                    );
                }
                outs.push(o);
            }
            let moved = outs[0]
                .iter()
                .zip(&outs[1])
                .filter(|(a, b)| !same(**a, **b))
                .count();
            assert!(
                moved > 0,
                "{mode:?} {s} {t}: the single ramp is the double one"
            );
            let ulp = (tv.abs().max(sv.abs()) as f64) * f32::EPSILON as f64;
            for (a, b) in outs[0].iter().zip(&outs[1]) {
                assert!(
                    ((*a - *b) as f64).abs() <= ulp,
                    "{mode:?}: double {a} single {b}"
                );
            }
        }
    }
}

/// The table of the `tabread4` test.
const TAB8: [&str; 8] = ["0.5", "-0.25", "1.75", "3.1", "-2.2", "0.9", "4.25", "-1.1"];

/// `pd_tabread4`'s operations with the tail in double (`single` false) or in float.
fn tabread4(d: &[f32], f: f32, single: bool) -> f32 {
    let n = d.len();
    if f <= 1.0 {
        return d[1];
    }
    if f >= (n as i32 - 2) as f32 {
        return d[n - 2];
    }
    let i = (f as i32).clamp(1, n as i32 - 3);
    let frac = f - i as f32;
    let i = i as usize;
    let (a, b, c, dd) = (d[i - 1], d[i], d[i + 1], d[i + 2]);
    let cmb = c - b;
    let t = (((a - dd) + cmb * 3.0) * frac - (a + a)) + (b * 3.0 - dd);
    if single {
        let w = (1.0 - frac) * 0.1666667f32;
        ((t * w + cmb) * frac) + b
    } else {
        let w = (1.0 - frac as f64) * (0.1666667f32 as f64);
        ((((t as f64) * w + cmb as f64) * frac as f64) + b as f64) as f32
    }
}

/// Control `tabread4` over a constant table on a ramp from -1 past the end, both pd modes and precisions: the build
/// equals the formula of its precision; the two differ.
#[test]
fn single_ctl_tabread4_bit_exact() {
    let d: Vec<f32> = TAB8.iter().map(|s| s.parse().unwrap()).collect();
    let text = counter_patch(&array("ptt", &TAB8), &["* 0.0173", "- 1"], "tabread4 ptt");
    for mode in MODES {
        let mut outs = Vec::new();
        for p in [Precision::Double, Precision::Single] {
            let (pr, _, _) = run(&text, mode, p, 48 * 600);
            let ps = pairs(&pr);
            assert!(ps.len() > 500 && ps.iter().any(|q| q.0 < 1.0) && ps.iter().any(|q| q.0 > 6.0));
            for (x, y) in &ps {
                let want = tabread4(&d, *x, p == Precision::Single);
                assert!(same(*y, want), "{mode:?} {p:?} x={x}: got {y} want {want}");
            }
            outs.push(ps);
        }
        let moved = outs[0]
            .iter()
            .zip(&outs[1])
            .filter(|(a, b)| !same(a.1, b.1))
            .count();
        assert!(moved > 0, "{mode:?}: the single tabread4 is the double one");
    }
}

/// `pd_array_sum`'s order (up to 6 points in order; else two lanes over groups of 4, lane 1 + lane 0, the rest in
/// order) in double (`single` false) or float.
fn array_sum(x: &[f32], single: bool) -> f32 {
    macro_rules! sum {
        ($t:ty) => {{
            let k = x.len();
            if k <= 6 {
                let mut s: $t = 0.0;
                for v in x {
                    s += *v as $t;
                }
                return s as f32;
            }
            let g = k / 4;
            let init: $t = if g % 4 == 3 { -0.0 } else { 0.0 };
            let (mut a0, mut a1) = (init, init);
            for j in 0..g {
                a0 += x[4 * j] as $t + x[4 * j + 2] as $t;
                a1 += x[4 * j + 1] as $t + x[4 * j + 3] as $t;
            }
            let mut s = a1 + a0;
            for v in &x[4 * g..] {
                s += *v as $t;
            }
            s as f32
        }};
    }
    if single {
        sum!(f32)
    } else {
        sum!(f64)
    }
}

/// `pd_array_quantile` in double (`single` false) or float.
fn array_quantile(x: &[f32], f: f32, single: bool) -> f32 {
    macro_rules! q {
        ($t:ty) => {{
            let mut sum: $t = 0.0;
            for v in x {
                if *v > 0.0 {
                    sum += *v as $t;
                }
            }
            sum *= f as $t;
            let mut i = 0usize;
            while i + 1 < x.len() {
                if x[i] > 0.0 {
                    sum -= x[i] as $t;
                }
                if sum < 0.0 {
                    break;
                }
                i += 1;
            }
            i as f32
        }};
    }
    if single {
        q!(f32)
    } else {
        q!(f64)
    }
}

/// A run-time-written table `tt` of `n` points: every 1 ms the counter `c` writes `c * 0.37 - 5.1` at `c mod n`
/// (printed `wi` / `wv`), then `array sum tt` (printed `s`), `array sum tt 3 R` (`s3`) and `array quantile tt`
/// of `(c mod 7) / 7 + 0.05` (printed `f`, `q`).
fn sum_patch(n: usize, r: usize) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 table tt {n};\n#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n\
         #X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 t b f f;\n#X obj 0 0 mod {n};\n#X obj 0 0 * 0.37;\n\
         #X obj 0 0 - 5.1;\n#X obj 0 0 tabwrite tt;\n#X obj 0 0 t b b b;\n#X obj 0 0 array sum tt;\n\
         #X obj 0 0 array sum tt 3 {r};\n#X obj 0 0 print s;\n#X obj 0 0 print s3;\n#X obj 0 0 f;\n\
         #X obj 0 0 mod 7;\n#X obj 0 0 / 7;\n#X obj 0 0 + 0.05;\n#X obj 0 0 t f f;\n#X obj 0 0 array quantile tt;\n\
         #X obj 0 0 print f;\n#X obj 0 0 print q;\n#X obj 0 0 print wi;\n#X obj 0 0 print wv;\n#X obj 0 0 r pin;\n\
         #X obj 0 0 sig~;\n#X obj 0 0 dac~;\n\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 3 1;\n#X connect 3 0 5 0;\n\
         #X connect 5 2 6 0;\n#X connect 6 0 9 1;\n#X connect 6 0 23 0;\n#X connect 5 1 7 0;\n#X connect 7 0 8 0;\n\
         #X connect 8 0 9 0;\n#X connect 8 0 24 0;\n#X connect 5 0 10 0;\n#X connect 10 2 11 0;\n\
         #X connect 11 0 13 0;\n#X connect 10 1 12 0;\n#X connect 12 0 14 0;\n#X connect 10 0 15 0;\n\
         #X connect 3 0 15 1;\n#X connect 15 0 16 0;\n#X connect 16 0 17 0;\n#X connect 17 0 18 0;\n\
         #X connect 18 0 19 0;\n#X connect 19 1 21 0;\n#X connect 19 0 20 0;\n#X connect 20 0 22 0;\n\
         #X connect 25 0 26 0;\n#X connect 26 0 27 0;\n"
    )
}

/// `array sum` (the whole table and a sub-range) and `array quantile` over a run-time-written table, both pd modes
/// and precisions, table sizes in each lane case: every value equals the formula of the build's precision (the table
/// rebuilt from the printed writes); the single sums differ from the double ones.
#[test]
fn single_array_sum_quantile_bit_exact() {
    for (n, r) in [(37, 5), (19, 12), (6, 3)] {
        let text = sum_patch(n, r);
        for mode in MODES {
            let mut sums = Vec::new();
            for p in [Precision::Double, Precision::Single] {
                let single = p == Precision::Single;
                let (pr, _, _) = run(&text, mode, p, 48 * 400);
                let mut tab = vec![0f32; n];
                let (mut wi, mut fq, mut all) = (None, None, Vec::new());
                let mut checked = 0;
                for (l, v) in &pr {
                    match l.as_str() {
                        "wi" => wi = Some(*v as usize),
                        "wv" => tab[wi.take().expect("index first")] = *v,
                        "s" => {
                            assert!(
                                same(*v, array_sum(&tab, single)),
                                "{mode:?} {p:?} n={n}: s {v}"
                            );
                            all.push(*v);
                        }
                        "s3" => {
                            let want = array_sum(&tab[3..3 + r.min(n - 3)], single);
                            assert!(same(*v, want), "{mode:?} {p:?} n={n}: s3 {v} want {want}");
                        }
                        "f" => fq = Some(*v),
                        "q" => {
                            let want = array_quantile(&tab, fq.take().expect("f first"), single);
                            assert!(same(*v, want), "{mode:?} {p:?} n={n}: q {v} want {want}");
                            checked += 1;
                        }
                        _ => {}
                    }
                }
                assert!(checked > 300, "{mode:?} {p:?}: {checked}");
                sums.push(all);
            }
            if n > 6 {
                let moved = sums[0]
                    .iter()
                    .zip(&sums[1])
                    .filter(|(a, b)| !same(**a, **b))
                    .count();
                assert!(
                    moved > 0,
                    "{mode:?} n={n}: the single sum is the double one"
                );
            }
        }
    }
}

/// `array random`'s draw in binary32 is the double draw's value: the prints of both builds are equal.
#[test]
fn single_array_random_unchanged() {
    let text = format!(
        "#N canvas 0 0 1 1 10;\n{}#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X obj 0 0 array random pgt;\n\
         #X obj 0 0 print r;\n#X obj 0 0 r pin;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n#X connect 1 0 2 0;\n\
         #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n",
        array("pgt", &["1", "0.5", "3", "0", "2.25", "7", "0.125", "1"])
    );
    for mode in MODES {
        let (d, _, _) = run(&text, mode, Precision::Double, 48 * 300);
        let (s, _, _) = run(&text, mode, Precision::Single, 48 * 300);
        assert!(printed(&d, "r").len() > 250);
        assert_eq!(d, s, "{mode:?}");
        let h = ir(&text, mode, Precision::Single, false);
        assert!(h.contains("%parnd.sf = uitofp i32"), "{mode:?}\n{h}");
        assert!(!h.contains("%parnd.sd"), "{mode:?}");
    }
}

/// Pd's env~ (`env_tilde_perform`, pdlang's lane order: per window slot four lane sums `a_l += (x * x) * w` over
/// i = 4 v + l, then `(a1 + a3) + (a0 + a2)` added to the slot) on a constant input `c`, window `npts`, period `rp`
/// (a multiple of 64), weights `w`; `db` turns each result into the output.
fn env_model(
    c: f32,
    npts: usize,
    rp: usize,
    w: &[f32],
    db: impl Fn(f32) -> f32,
    outs: usize,
) -> Vec<f32> {
    let mut buf = w.to_vec();
    buf.extend([0.0f32; 64]);
    let mut sum = [0f32; 40];
    let mut phase: i64 = 0;
    let mut v = Vec::new();
    while v.len() < outs {
        let (mut count, mut j) = (phase as usize, 0usize);
        while count < npts {
            let mut a = [0f32; 4];
            for vv in 0..16 {
                for (l, al) in a.iter_mut().enumerate() {
                    let i = 4 * vv + l;
                    *al += (c * c) * buf[count + i];
                }
            }
            sum[j] += (a[1] + a[3]) + (a[0] + a[2]);
            count += rp;
            j += 1;
        }
        sum[j] = 0.0;
        phase -= 64;
        if phase < 0 {
            let res = sum[0];
            let (mut count, mut j) = (rp, 0usize);
            while count < npts {
                sum[j] = sum[j + 1];
                count += rp;
                j += 1;
            }
            sum[j] = 0.0;
            phase = rp as i64 - 64;
            v.push(db(res));
        }
    }
    v
}

/// env~'s window and dB output, both pd modes and precisions: a constant input's outputs equal [`env_model`] with
/// the precision's window (`(float)((1 - cos(i * (6.28318 * r))) * r)` in double, or `(1 - cosf((float) i *
/// (6.28318f * r))) * r` in float) and powtodb (`log` in double, or `logf` with float constants); the two differ.
#[test]
fn single_env_bit_exact() {
    let k64 = 10.0f64 / std::f64::consts::LN_10;
    let db64 = |f: f32| -> f32 {
        if f > 0.0 {
            let a = (unsafe { log(f as f64) } * k64 + 100.0) as f32;
            if a > 0.0 {
                a
            } else {
                0.0
            }
        } else {
            0.0
        }
    };
    let db32 = |f: f32| ctl_single("powtodb", f);
    let mut moved = 0;
    for (npts, period) in [(1024usize, 512usize), (256, 128), (100, 64)] {
        let r = 1.0f64 / npts as f64;
        #[allow(clippy::approx_constant)]
        let c64 = 6.28318f64 * r;
        let w64: Vec<f32> = (0..npts)
            .map(|i| ((1.0 - unsafe { cos(i as f64 * c64) }) * r) as f32)
            .collect();
        let (rf, cf) = super::super::queue_init::pd_env_window_k_f32(npts);
        let w32: Vec<f32> = (0..npts)
            .map(|i| (1.0 - unsafe { cosf(i as f32 * cf) }) * rf)
            .collect();
        let rp = if period % 64 != 0 {
            period + 64 - period % 64
        } else {
            period
        };
        for c in ["0.3", "0.71", "1.9", "0.001", "1e-06"] {
            let cv: f32 = c.parse().unwrap();
            let text = format!(
                "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ {c};\n#X obj 0 0 env~ {npts} {period};\n\
                 #X obj 0 0 print e;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                 #X connect 0 0 3 0;\n"
            );
            for mode in MODES {
                let mut outs = Vec::new();
                for p in [Precision::Double, Precision::Single] {
                    let (pr, _, _) = run(&text, mode, p, 64 * 120);
                    let e = printed(&pr, "e");
                    assert!(e.len() >= 8, "{mode:?} {p:?}: {e:?}");
                    let want = if p == Precision::Single {
                        env_model(cv, npts, rp, &w32, db32, e.len())
                    } else {
                        env_model(cv, npts, rp, &w64, db64, e.len())
                    };
                    for (k, (g, w)) in e.iter().zip(&want).enumerate() {
                        assert!(
                            same(*g, *w),
                            "{mode:?} {p:?} env~ {npts} {period} c={c} #{k}: {g} want {w}"
                        );
                    }
                    outs.push(e);
                }
                moved += outs[0]
                    .iter()
                    .zip(&outs[1])
                    .filter(|(a, b)| !same(**a, **b))
                    .count();
            }
        }
    }
    assert!(moved > 0, "env~: the single build equals the double one");
}

/// The env~ windows differ between the precisions (the single window is not the double one rounded).
#[test]
fn single_env_window_moves() {
    let npts = 1024;
    let r = 1.0f64 / npts as f64;
    #[allow(clippy::approx_constant)]
    let c64 = 6.28318f64 * r;
    let (rf, cf) = super::super::queue_init::pd_env_window_k_f32(npts);
    let moved = (0..npts)
        .filter(|&i| {
            let d = ((1.0 - unsafe { cos(i as f64 * c64) }) * r) as f32;
            let s = (1.0 - unsafe { cosf(i as f32 * cf) }) * rf;
            !same(d, s)
        })
        .count();
    assert!(moved > 100, "{moved}");
}

/// Control `expr` with Pd's double functions (`pow`, `floor`, `atan2`, `max`) of a float and of a long, both pd
/// modes and precisions: the build equals the formula of its precision (`(t_float) func((double) x ...)`, or the
/// float function of `(float) x`); the two differ.
#[test]
fn single_ctl_expr_bit_exact() {
    let obj =
        "expr pow($f1 \\, 1.5) + floor($f1) + atan2($f1 \\, 2) + max($f1 \\, 0.5) + pow(3 \\, $f1)";
    let text = counter_patch("#X obj 0 0 f;\n", &["* 0.173", "- 3"], obj);
    for mode in MODES {
        let mut outs = Vec::new();
        for p in [Precision::Double, Precision::Single] {
            let (pr, _, _) = run(&text, mode, p, 48 * 300);
            let ps = pairs(&pr);
            assert!(ps.len() > 250);
            for (x, y) in &ps {
                let want = unsafe {
                    if p == Precision::Single {
                        let m = if *x > 0.5 { *x } else { 0.5 };
                        powf(*x, 1.5) + floorf(*x) + atan2f(*x, 2.0) + m + powf(3.0, *x)
                    } else {
                        let d = *x as f64;
                        let m = (if d > 0.5 { d } else { 0.5 }) as f32;
                        pow(d, 1.5) as f32
                            + floor(d) as f32
                            + atan2(d, 2.0) as f32
                            + m
                            + pow(3.0, d) as f32
                    }
                };
                assert!(same(*y, want), "{mode:?} {p:?} x={x}: got {y} want {want}");
            }
            outs.push(ps);
        }
        let moved = outs[0]
            .iter()
            .zip(&outs[1])
            .filter(|(a, b)| !same(a.1, b.1))
            .count();
        assert!(moved > 0, "{mode:?}: the single expr is the double one");
    }
}

/// `expr~ pow($v1, 1.5)` (a vector function outside the float-narrowed set: Pd's `(double)` call) on a ramp, both pd
/// modes: the single build's right channel equals `powf` of the left; the double build's `(float) pow((double) x,
/// 1.5)`; the two differ.
#[test]
fn single_sig_expr_bit_exact() {
    let text =
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 phasor~ 11.7;\n#X obj 0 0 expr~ pow($v1 \\, 1.5);\n\
                #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n";
    for mode in MODES {
        let mut outs = Vec::new();
        for p in [Precision::Double, Precision::Single] {
            let (_, l, r) = run(text, mode, p, 4096);
            for (x, y) in l.iter().zip(&r) {
                let want = unsafe {
                    if p == Precision::Single {
                        powf(*x, 1.5)
                    } else {
                        pow(*x as f64, 1.5) as f32
                    }
                };
                assert!(same(*y, want), "{mode:?} {p:?} x={x}: got {y} want {want}");
            }
            outs.push(r);
        }
        let moved = outs[0]
            .iter()
            .zip(&outs[1])
            .filter(|(a, b)| !same(**a, **b))
            .count();
        assert!(moved > 0, "{mode:?}: the single expr~ is the double one");
    }
}

/// `pd_maxlog_f32` is the largest float at or below MAXLOG: the float test equals the double one around it.
#[test]
fn maxlog_f32_is_the_double_test() {
    let m = f64::from_bits(pdlang_control::control::PD_MAXLOG_BITS);
    let k = pd_maxlog_f32();
    assert!((k as f64) <= m && (f32::from_bits(k.to_bits() + 1) as f64) > m);
    for d in -4i32..=4 {
        let f = f32::from_bits((k.to_bits() as i32 + d) as u32);
        assert_eq!(f > k, (f as f64) > m, "{f}");
    }
}

/// The IR of each moved kernel, both pd modes: no double libm call or the double conversions of the kernel in the
/// single build (the double build has them), the float call `nobuiltin`, with `-fmath=host` the float import
/// `pdlang_<name>f` and no double one; hvcc mode's IR is the same with the flag and without.
#[test]
fn single_ir_shape() {
    // (patch, the double build's markers, the single build's markers)
    let cases: Vec<(String, Vec<&str>, Vec<&str>)> =
        vec![
        (
            counter_patch("#X obj 0 0 f;\n", &["* 0.5"], "mtof"),
            vec!["call double @exp(double"],
            vec!["call float @expf(float"],
        ),
        (
            counter_patch("#X obj 0 0 f;\n", &["* 0.5"], "rmstodb"),
            vec!["call double @log(double"],
            vec!["call float @logf(float"],
        ),
        (
            counter_patch("#X obj 0 0 f;\n", &["* 0.5"], "exp"),
            vec!["%pdexpd = fpext float"],
            vec!["%pdexpgt = fcmp ogt float"],
        ),
        (
            line_patch("0", "1", "100"),
            vec!["%pl.tsd = fpext", "%pl.v = fptrunc double"],
            vec!["%pl.v = fadd float", "%pl.invf = fptrunc double"],
        ),
        (
            counter_patch(&array("ptt", &TAB8), &["* 0.0173"], "tabread4 ptt"),
            vec!["%tr4.fd = fpext", "%tr4.r = fptrunc double"],
            vec!["%tr4.r = fadd float"],
        ),
        (
            sum_patch(37, 5),
            vec!["%crs.td = fpext", "phi double", "%cqs.xd = fpext"],
            vec!["%crs.sn = fadd float", "%cqs.sa = fadd float"],
        ),
        (
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 0.5;\n#X obj 0 0 env~;\n#X obj 0 0 print e;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
                .to_string(),
            vec!["call double @cos(double", "call double @log(double"],
            vec!["call float @cosf(float", "call float @logf(float"],
        ),
        (
            counter_patch("#X obj 0 0 f;\n", &["* 0.5"], "expr pow($f1 \\, 1.5) + floor($f1)"),
            vec!["call double @pow(double", "call double @floor(double"],
            vec!["call float @powf(float", "call float @floorf(float"],
        ),
    ];
    for (text, dmarks, smarks) in &cases {
        for mode in MODES {
            let d = ir(text, mode, Precision::Double, false);
            let s = ir(text, mode, Precision::Single, false);
            for m in dmarks {
                assert!(d.contains(m), "{mode:?} double lacks {m}\n{d}");
                assert!(!s.contains(m), "{mode:?} single has {m}\n{s}");
            }
            for m in smarks {
                assert!(s.contains(m), "{mode:?} single lacks {m}\n{s}");
                assert!(!d.contains(m), "{mode:?} double has {m}");
            }
            for f in ["exp", "log", "cos", "pow"] {
                assert!(
                    !s.contains(&format!("@{f}(double")),
                    "{mode:?} single calls {f}\n{s}"
                );
            }
            for l in s
                .lines()
                .filter(|l| l.contains("call float @") && l.contains("f(float"))
            {
                if ["@expf(", "@logf(", "@cosf(", "@powf(", "@floorf("]
                    .iter()
                    .any(|n| l.contains(n))
                {
                    let attr = l.rsplit(' ').next().unwrap();
                    assert!(
                        s.contains(&format!("attributes {attr} = {{ nobuiltin }}")),
                        "{mode:?} {l}"
                    );
                }
            }
            assert!(
                !s.lines().any(|l| l.contains(" fast ")
                    || l.contains(" afn ")
                    || l.contains(" contract ")),
                "{mode:?}\n{s}"
            );
            let h = ir(text, mode, Precision::Single, true);
            for f in ["exp", "log", "cos", "pow"] {
                if s.contains(&format!("@{f}f(float")) {
                    assert!(
                        h.contains(&format!("call float @pdlang_{f}f(float")),
                        "{mode:?} {f}\n{h}"
                    );
                    assert!(!h.contains(&format!("@{f}f(")), "{mode:?} {f}\n{h}");
                }
                assert!(
                    !h.contains(&format!("@pdlang_{f}(double")),
                    "{mode:?} {f}\n{h}"
                );
            }
        }
    }
    for text in [
        counter_patch("#X obj 0 0 f;\n", &["* 0.5"], "mtof"),
        line_patch("0", "1", "100"),
    ] {
        for host in [false, true] {
            assert_eq!(
                ir(&text, CompatMode::Hvcc, Precision::Single, host),
                ir(&text, CompatMode::Hvcc, Precision::Double, host),
                "host={host}"
            );
        }
    }
}

/// The double formulas the models above use are the default build's: control `mtof` .. `exp` with `exp` / `log` in
/// double (the default kernel, `control::pd_acoustic`), checked on the edge table in both pd modes.
#[test]
fn double_ctl_acoustic_is_pd_double() {
    use pdlang_control::control::pd_acoustic_k as K;
    let kd = f64::from_bits;
    for mode in MODES {
        for obj in ["mtof", "ftom", "rmstodb", "dbtorms"] {
            let (edges, _) = ctl_runs(obj, mode, Precision::Double);
            for (x, y) in edges {
                let clamp = |m: f32| if x < m { x } else { m };
                let want = unsafe {
                    match obj {
                        "mtof" => {
                            if x <= -1500.0 {
                                0.0
                            } else {
                                (exp(clamp(1499.0) as f64 * kd(K::MTOF_A)) * kd(K::MTOF_B)) as f32
                            }
                        }
                        "ftom" => {
                            if x > 0.0 {
                                (log(x as f64 * kd(K::FTOM_A)) * kd(K::FTOM_B)) as f32
                            } else {
                                -1500.0
                            }
                        }
                        "rmstodb" => {
                            if x <= 0.0 {
                                0.0
                            } else {
                                let r = (log(x as f64) * kd(K::RMSTODB_K) + kd(K::HUNDRED)) as f32;
                                if r > 0.0 {
                                    r
                                } else {
                                    0.0
                                }
                            }
                        }
                        _ => {
                            if x <= 0.0 {
                                0.0
                            } else {
                                exp((clamp(485.0) as f64 - kd(K::HUNDRED)) * kd(K::DBTORMS_K))
                                    as f32
                            }
                        }
                    }
                };
                assert!(same(y, want), "{mode:?} {obj} x={x}: got {y} want {want}");
            }
        }
    }
}
