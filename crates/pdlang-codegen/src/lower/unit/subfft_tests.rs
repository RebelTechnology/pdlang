//! A transform in a canvas below one tick (`block~ N`, `4 <= N < 64`; `UnitBody::Chunked`): Pd runs the canvas `64 / N`
//! times a tick back to back, each run transforming its own `N` samples, so the output is the `N`-point transform of
//! each of the tick's consecutive `N`-sample chunks, with no latency. A node before the transform runs over the whole
//! tick and one after it reads the chunk's result. Below 4 points, nested in another canvas below one tick, in a
//! sub-patch of one, or beside a delay line the transform is refused by name, in both pd modes. The probes against
//! libpd are `tests/cases/subfft.mk`.
use super::unit_tests::{MODES, SR};
use inkwell::context::Context;
use inkwell::targets::{InitializationConfig, Target};
use inkwell::OptimizationLevel;
use pdlang_front::pdparse::{CompatMode, SUB_BASE};

fn parsed(text: &str, mode: CompatMode) -> pdlang_front::pdparse::Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

/// JIT the ctx module and render `n` frames in one call: `(left, right)`.
fn render(text: &str, mode: CompatMode, n: usize) -> (Vec<f32>, Vec<f32>) {
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = super::super::build_ctx_module_from_graph_seeded(&ctx, "t", &parsed(text, mode), None)
        .expect("builds");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = crate::lower::abi::test_proc::PlanarProc::get(&ee).unwrap();
    let sz = unsafe { size.call() } as usize;
    let mut buf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
    let cp = buf.as_mut_ptr() as *mut u8;
    unsafe { init.call(cp, SR) };
    let mut out = vec![f32::from_bits(0x7fc0_1234); 2 * n];
    unsafe { proc_.call(cp, out.as_mut_ptr(), n as i32) };
    (out[..n].to_vec(), out[n..].to_vec())
}

/// `osc~ 1000` (node 0) and `osc~ 300` (node 1) into the two `inlet~`s of `pd s` (node 2), whose two `outlet~`s go to
/// `dac~` (node 3). Inside: 0 and 1 the `inlet~`s, 2 `block~`, then `inner`'s boxes from 3, then the `outlet~`s, then
/// `wires`.
fn canvas(block: &str, inner: &[&str], wires: &str) -> String {
    let mut s = String::from(
        "#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 1000;\n#X obj 200 10 osc~ 300;\n\
         #N canvas 0 0 450 300 s 0;\n#X obj 10 10 inlet~;\n#X obj 100 10 inlet~;\n",
    );
    s.push_str(&format!("#X obj 300 10 {};\n", block));
    for b in inner {
        s.push_str(&format!("#X obj 10 50 {};\n", b));
    }
    s.push_str("#X obj 10 200 outlet~;\n#X obj 100 200 outlet~;\n");
    s.push_str(wires);
    s.push_str(
        "#X restore 10 50 pd s;\n#X obj 10 130 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n\
         #X connect 2 0 3 0;\n#X connect 2 1 3 1;\n",
    );
    s
}

/// The canvas of one transform `class` (inner node 3; outlets 4 and 5), each signal let wired.
fn transform(class: &str, n: usize) -> String {
    let (ins, outs) = match class {
        "rfft~" => (1, 2),
        "rifft~" => (2, 1),
        _ => (2, 2),
    };
    let mut w = String::from("#X connect 0 0 3 0;\n#X connect 3 0 4 0;\n");
    if ins == 2 {
        w.push_str("#X connect 1 0 3 1;\n");
    }
    if outs == 2 {
        w.push_str("#X connect 3 1 5 0;\n");
    }
    canvas(&format!("block~ {}", n), &[class], &w)
}

/// `osc~ 1000` and `osc~ 300` straight to the `dac~`, in `mode`: the transforms' inputs.
fn inputs(mode: CompatMode, frames: usize) -> (Vec<f32>, Vec<f32>) {
    let t = "#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 1000;\n#X obj 200 10 osc~ 300;\n#X obj 10 130 dac~;\n\
             #X connect 0 0 2 0;\n#X connect 1 0 2 1;\n";
    render(t, mode, frames)
}

/// The DFT of `(re, im)` by definition, in f64.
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

/// What `rfft~` writes for `x`: bins `0..=n/2` of the real part, `1..n/2` of the imaginary part, zeros elsewhere.
fn packed_rdft(x: &[f32]) -> (Vec<f32>, Vec<f32>) {
    let n = x.len();
    let (re, im) = naive(false, x, &vec![0f32; n]);
    let (mut a, mut b) = (vec![0f32; n], vec![0f32; n]);
    a[..=n / 2].copy_from_slice(&re[..=n / 2]);
    b[1..n / 2].copy_from_slice(&im[1..n / 2]);
    (a, b)
}

/// What `rifft~` writes for the half spectrum `(re, im)` (the Hermitian inverse, unnormalised).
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

/// `class`'s output over `n`-sample chunks of `(a, b)`, chunk by chunk: `(left, right)`.
fn chunked(class: &str, n: usize, a: &[f32], b: &[f32]) -> (Vec<f32>, Vec<f32>) {
    let (mut l, mut r) = (Vec::new(), Vec::new());
    for (x, y) in a.chunks(n).zip(b.chunks(n)) {
        let (p, q) = match class {
            "fft~" => naive(false, x, y),
            "ifft~" => naive(true, x, y),
            "rfft~" => packed_rdft(x),
            "rifft~" => (packed_irdft(x, y), vec![0f32; n]),
            _ => unreachable!(),
        };
        l.extend(p);
        r.extend(q);
    }
    (l, r)
}

fn assert_close(what: &str, want: &[f32], got: &[f32]) {
    assert_eq!(want.len(), got.len(), "{}", what);
    for (i, (w, g)) in want.iter().zip(got).enumerate() {
        assert!(
            (w - g).abs() <= 1e-4 * (1.0 + w.abs()),
            "{}: frame {}: want {} got {}",
            what,
            i,
            w,
            g
        );
    }
}

const FRAMES: usize = 192;

#[test]
fn each_transform_below_one_tick_transforms_the_runs_chunks() {
    for mode in MODES {
        let (a, b) = inputs(mode, FRAMES);
        for n in [4usize, 32] {
            for class in ["fft~", "ifft~", "rfft~", "rifft~"] {
                let (l, r) = render(&transform(class, n), mode, FRAMES);
                let (wl, wr) = chunked(class, n, &a, &b);
                let what = format!("{:?} {} block~ {}", mode, class, n);
                assert_close(&format!("{} left", what), &wl, &l);
                assert_close(&format!("{} right", what), &wr, &r);
            }
        }
    }
}

#[test]
fn a_lop_before_and_a_mul_after_the_transform_run_over_the_tick() {
    // inner 3 `lop~ 2000` (fed by inlet~ 0), 4 `rfft~`, 5 `*~ 0.5` on the real part; the outlets are 6 and 7.
    let w = "#X connect 0 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n\
             #X connect 4 1 7 0;\n";
    let lop = "#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 1000;\n#X obj 10 40 lop~ 2000;\n#X obj 10 130 dac~;\n\
               #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    for mode in MODES {
        let (x, _) = render(lop, mode, FRAMES);
        for n in [8usize, 16] {
            let t = canvas(
                &format!("block~ {}", n),
                &["lop~ 2000", "rfft~", "*~ 0.5"],
                w,
            );
            let (l, r) = render(&t, mode, FRAMES);
            let (wl, wr) = chunked("rfft~", n, &x, &x);
            let wl: Vec<f32> = wl.iter().map(|v| v * 0.5).collect();
            let what = format!("{:?} block~ {}", mode, n);
            assert_close(&format!("{} left", what), &wl, &l);
            assert_close(&format!("{} right", what), &wr, &r);
        }
    }
}

fn refusal(text: &str, mode: CompatMode) -> String {
    let ctx = Context::create();
    super::super::build_ctx_module_from_graph_seeded(&ctx, "t", &parsed(text, mode), None)
        .map(|_| ())
        .expect_err("refused")
        .into_text()
}

#[test]
fn a_transform_below_four_points_is_refused_with_what_pd_does() {
    for mode in MODES {
        for n in [1usize, 2] {
            for class in ["fft~", "ifft~", "rfft~", "rifft~"] {
                let e = refusal(&transform(class, n), mode);
                assert!(
                    e.contains(&format!("`block~` (node {})", SUB_BASE + 2))
                        && e.contains(&format!(
                            "a canvas below one tick (`block~ {}`) holds `{}` (node {})",
                            n,
                            class,
                            SUB_BASE + 3
                        ))
                        && e.contains("`fft: minimum 4 points` and outputs zeros"),
                    "{:?} {} {}: {}",
                    mode,
                    class,
                    n,
                    e
                );
            }
        }
    }
}

#[test]
fn a_transform_nested_below_one_tick_or_beside_a_delay_line_is_refused() {
    // `fft~` in `pd b` (`block~ 4`, or no `block~`: a plain sub-patch) inside `pd s` (`block~ 16`).
    let nested = |inner_block: &str| {
        format!(
            "#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 1000;\n#N canvas 0 0 450 300 s 0;\n#X obj 10 10 inlet~;\n\
             #N canvas 0 0 450 300 b 0;\n#X obj 10 10 inlet~;\n#X obj 10 40 fft~;\n#X obj 10 70 outlet~;\n{}\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X restore 10 40 pd b;\n#X obj 10 70 outlet~;\n\
             #X obj 100 10 block~ 16;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X restore 10 40 pd s;\n\
             #X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            inner_block
        )
    };
    let beside = canvas(
        "block~ 8",
        &["fft~", "delwrite~ d 10"],
        "#X connect 0 0 3 0;\n#X connect 0 0 4 0;\n#X connect 3 0 5 0;\n",
    );
    for mode in MODES {
        for inner in ["#X obj 100 10 block~ 4;\n", ""] {
            let e = refusal(&nested(inner), mode);
            assert!(
                e.contains("`fft~` (node")
                    && e.contains("a transform is built only in the `block~ N` canvas itself"),
                "{:?} {:?}: {}",
                mode,
                inner,
                e
            );
        }
        let e = refusal(&beside, mode);
        assert!(
            e.contains(&format!(
                "`delwrite~` (node {}) is a delay line beside `fft~` (node {}) in a canvas below one tick (`block~ 8`)",
                SUB_BASE + 4,
                SUB_BASE + 3
            )),
            "{:?}: {}",
            mode,
            e
        );
    }
}

#[test]
fn a_transform_below_one_tick_with_an_overlap_or_in_a_region_keeps_its_refusal() {
    // The region: `pd s` (`block~ 8`, `fft~`) inside `pd o` (`block~ 128`), the root's oscillators into `pd o`.
    let t = transform("fft~", 8);
    let from = t.find("#N canvas 0 0 450 300 s 0;").unwrap();
    let to = t.find("#X restore 10 50 pd s;\n").unwrap() + "#X restore 10 50 pd s;\n".len();
    let region = format!(
        "#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 1000;\n#X obj 200 10 osc~ 300;\n\
         #N canvas 0 0 450 300 o 0;\n#X obj 10 10 inlet~;\n#X obj 100 10 inlet~;\n#X obj 300 10 block~ 128;\n{}\
         #X obj 10 200 outlet~;\n#X obj 100 200 outlet~;\n#X connect 0 0 3 0;\n#X connect 1 0 3 1;\n\
         #X connect 3 0 4 0;\n#X connect 3 1 5 0;\n#X restore 10 50 pd o;\n#X obj 10 130 dac~;\n\
         #X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n#X connect 2 1 3 1;\n",
        &t[from..to]
    );
    for mode in MODES {
        let e = refusal(&t.replace("block~ 8", "block~ 8 2"), mode);
        assert!(
            e.contains("`block~ 8` is not built")
                && e.contains("a power of two below 64 with an overlap of 1"),
            "{:?}: {}",
            mode,
            e
        );
        let e = refusal(&region, mode);
        assert!(
            e.contains("a `block~` / `switch~` canvas inside this reblocked `block~` canvas"),
            "{:?}: {}",
            mode,
            e
        );
    }
}
