//! Cycle 142 (w1-pdfexpr, D4 step 5): `fexpr~` in libpd / pdlang mode with vanilla Pd's x_vexp semantics
//! (sigexpr.rs, its last section), checked in the JIT over several 64-sample blocks: `$y` feedback, `$x` history
//! across a block boundary (`$x1[-1]`, `$x1[-63]`, `$x1[-64]`), two expressions reading each other's `$y`, control
//! expr's int typing per sample, the state in both ABIs, and every pd-mode refusal with its named text.

use crate::lower::*;
use pdlang_front::pdparse::CompatMode;

fn from_text(text: &str, mode: CompatMode) -> Patch {
    let mut p = pdlang_front::pdparse::hvcc_mode(
        pdlang_front::pdtree::load_patch_file("reference.pd", text).expect("loads"),
    );
    p.compat = mode;
    p
}

/// `fexpr~ $y1 + 1` (a counter: 1, 2, 3, ...) into inlet 0 of `fexpr~ <body>` (inlet 1, when `two_in`, gets
/// `sig~ 0.5`), outlets 0 (and 1 when `two_out`) into `dac~` left (right).
fn patch(body: &str, two_in: bool, two_out: bool, mode: CompatMode) -> Patch {
    let mut t = String::from("#N canvas 0 0 900 700 10;\n");
    t.push_str("#X obj 20 20 fexpr~ \\$y1 + 1;\n");
    t.push_str("#X obj 120 20 sig~ 0.5;\n");
    t.push_str(&format!("#X obj 20 100 fexpr~ {};\n", body));
    t.push_str("#X obj 20 200 dac~;\n");
    t.push_str("#X connect 0 0 2 0;\n");
    if two_in {
        t.push_str("#X connect 1 0 2 1;\n");
    }
    t.push_str("#X connect 2 0 3 0;\n");
    if two_out {
        t.push_str("#X connect 2 1 3 1;\n");
    }
    from_text(&t, mode)
}

const NBLK: usize = 3;

/// `NBLK` 64-sample blocks of the render ABI: (left, right).
fn render(p: &Patch) -> (Vec<f32>, Vec<f32>) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    let ctx = Context::create();
    let m = build_module_from_graph(&ctx, "m", p).unwrap_or_else(|e| panic!("lowers: {}", e));
    m.verify().expect("verifies");
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit engine");
    type RenderFn = unsafe extern "C" fn(*mut f32, f64, i32, i32);
    let f = unsafe { ee.get_function::<RenderFn>("pdlang_render") }.expect("pdlang_render");
    let bs = 64;
    let mut out = vec![f32::NAN; 2 * bs * NBLK];
    unsafe { f.call(out.as_mut_ptr(), 48000.0, bs as i32, NBLK as i32) };
    let (mut l, mut r) = (Vec::new(), Vec::new());
    for b in 0..NBLK {
        l.extend_from_slice(&out[2 * bs * b..2 * bs * b + bs]);
        r.extend_from_slice(&out[2 * bs * b + bs..2 * bs * (b + 1)]);
    }
    (l, r)
}

/// The left channel in both pd modes (they must agree bit for bit).
fn left(body: &str, two_in: bool) -> Vec<f32> {
    let a = render(&patch(body, two_in, false, CompatMode::Libpd)).0;
    let b = render(&patch(body, two_in, false, CompatMode::Pdlang)).0;
    let ab: Vec<u32> = a.iter().map(|x| x.to_bits()).collect();
    let bb: Vec<u32> = b.iter().map(|x| x.to_bits()).collect();
    assert_eq!(ab, bb, "{}: libpd vs pdlang", body);
    a
}

fn refusal(p: &Patch) -> String {
    let ctx = Context::create();
    match build_module_from_graph(&ctx, "m", p).map(|_| ()) {
        Ok(_) => panic!("lowers, expected a refusal"),
        Err(e) => e,
    }
}

/// The counter's value at sample n: n + 1.
fn c(n: usize) -> f32 {
    n as f32 + 1.0
}

#[test]
fn y_feedback_is_a_per_sample_recurrence_across_blocks() {
    // A one-pole IIR on `$y1`: y = x + 0.5 * y[-1] (x the counter), checked through the block boundaries.
    let got = left("\\$x1 + 0.5 * \\$y1", false);
    let mut y = 0f32;
    for (n, g) in got.iter().enumerate() {
        y = c(n) + 0.5 * y;
        assert_eq!(g.to_bits(), y.to_bits(), "sample {}", n);
    }
    // `$y1[-1]` is `$y1`; `$y1[-2]` reads two samples back.
    assert_eq!(left("\\$x1 + 0.5 * \\$y1[-1]", false), got);
    let got = left("\\$x1 - \\$y1[-2]", false);
    for n in 0..got.len() {
        let back = if n >= 2 { got[n - 2] } else { 0.0 };
        assert_eq!(got[n], c(n) - back, "sample {}", n);
    }
}

#[test]
fn x_history_reads_the_previous_block() {
    for k in [0usize, 1, 2, 63, 64] {
        let body = if k == 0 {
            "\\$x1[0]".to_string()
        } else {
            format!("\\$x1[-{}]", k)
        };
        let got = left(&body, false);
        for (n, g) in got.iter().enumerate() {
            let want = if n >= k { c(n - k) } else { 0.0 };
            assert_eq!(*g, want, "{} sample {}", body, n);
        }
    }
    // An FIR over three taps, one of them 64 back; `$x` with no number is `$x1`; an index Pd folds (`-(1+1)`).
    let got = left("\\$x1[-1] + 100 * \\$x1[-63] + 10000 * \\$x[-64]", false);
    let h = |n: usize, k: usize| if n >= k { c(n - k) } else { 0.0 };
    for (n, g) in got.iter().enumerate() {
        let want = h(n, 1) + 100.0 * h(n, 63) + 10000.0 * h(n, 64);
        assert_eq!(*g, want, "sample {}", n);
    }
    let got = left("\\$x1[-(1+1)]", false);
    assert_eq!(got[5], c(3));
}

#[test]
fn two_expressions_read_each_others_y_and_two_inlets() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        // o0 = y1[-1]... : o0[n] = o1[n-1] + 1, o1[n] = o0[n-1] * 2.
        let (l, r) = render(&patch("\\$y2 + 1 \\; \\$y1 * 2", false, true, mode));
        let (mut a, mut b) = (0f32, 0f32);
        for n in 0..l.len() {
            let (na, nb) = (b + 1.0, a * 2.0);
            a = na;
            b = nb;
            assert_eq!((l[n], r[n]), (a, b), "{:?} sample {}", mode, n);
        }
        let (l, _) = render(&patch("\\$x1 * \\$x2", true, false, mode));
        assert_eq!(l[10], c(10) * 0.5, "{:?}", mode);
    }
}

#[test]
fn each_sample_is_typed_as_pds_control_expr() {
    // `7 / 2` is a long division (3); `%` works on C ints of the float input.
    let got = left("\\$x1 + 7 / 2", false);
    assert_eq!(got[0], 4.0);
    let got = left("\\$x1 % 3", false);
    assert_eq!(&got[..4], &[1.0, 2.0, 0.0, 1.0]);
    // A float libm function: x_vexp_fun.o calls cbrtf for a float argument, not `(float) cbrt((double) x)`. At 31
    // the two differ (glibc: cbrtf 0x40490a62, the double's rounding 0x40490a61; Rust's own cbrt is not glibc's).
    let got = left("cbrt(\\$x1)", false);
    assert_eq!(got[30].to_bits(), 1_078_529_122, "cbrtf(31)");
    assert_ne!(got[30].to_bits(), ((31f64).cbrt() as f32).to_bits());
}

#[test]
fn the_ctx_abi_keeps_the_rings_between_process_calls() {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let p = patch("\\$x1[-64] + \\$x1[-3] + 0.5 * \\$y1", false, false, mode);
        let want = render(&p).0;
        let ctx = Context::create();
        let m = crate::lower::build_ctx_module_from_graph_seeded(&ctx, "m", &p, None)
            .unwrap_or_else(|e| panic!("ctx lowers: {}", e));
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
        // Garbage in the ctx: pdlang_init must zero the rings.
        let mut cbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16];
        let cp = cbuf.as_mut_ptr() as *mut u8;
        unsafe { init.call(cp, 48000.0) };
        let mut got = Vec::new();
        let mut out = vec![0f32; 2 * 37];
        while got.len() < want.len() {
            let n = 37.min(want.len() - got.len());
            unsafe { proc_.call(cp, out.as_mut_ptr(), n as i32) };
            got.extend_from_slice(&out[..n]);
        }
        let gb: Vec<u32> = got.iter().map(|x| x.to_bits()).collect();
        let wb: Vec<u32> = want.iter().map(|x| x.to_bits()).collect();
        assert_eq!(gb, wb, "{:?}: ctx (37-sample calls) vs render", mode);
    }
}

#[test]
fn hvcc_mode_keeps_the_refusal() {
    let p = patch("\\$x1 * 2", false, false, CompatMode::Hvcc);
    assert!(refusal(&p).contains("is driven by `fexpr~`"));
}

#[test]
fn pd_mode_refusals_name_their_cause() {
    use crate::lower::sigexpr as s;
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let cases: &[(&str, &str)] = &[
            // A constant index outside the history, integral or fractional (a run-time one is built: fxidx_tests).
            ("\\$x1[0.5]", s::FEXPR_PD_INDEX_RANGE),
            ("\\$x1[-64.5]", s::FEXPR_PD_INDEX_RANGE),
            ("\\$y1[0.5]", s::FEXPR_PD_INDEX_RANGE),
            ("\\$y1[-64.25]", s::FEXPR_PD_INDEX_RANGE),
            ("\\$y1[-0.5]", s::FEXPR_PD_Y_INDEX_CURRENT),
            ("\\$x1[1]", s::FEXPR_PD_INDEX_RANGE),
            ("\\$x1[-65]", s::FEXPR_PD_INDEX_RANGE),
            ("\\$y1[0]", s::FEXPR_PD_INDEX_RANGE),
            ("\\$y1[-65]", s::FEXPR_PD_INDEX_RANGE),
            ("\\$x1 + \\$y2", s::FEXPR_PD_Y_RANGE),
            // A `$f` / `$i` whose number the box also reads as `$x` / `$y` (an unfed one alone reads 0: below).
            ("\\$x1 + \\$f2 * \\$x2", s::FEXPR_PD_CONTROL_INLET),
            ("\\$x1 + \\$i2 + \\$y2", s::FEXPR_PD_CONTROL_INLET),
            ("\\$v1", pdlang_front::expr::FEXPR_NO_V),
        ];
        for (body, want) in cases {
            let e = refusal(&patch(body, false, false, mode));
            assert!(e.contains(want), "{:?} {}: {}", mode, body, e);
            assert!(e.contains("`fexpr~` (node 2)"), "{}", e);
        }
        // A message into an inlet: a method with a `$` argument such as `set \$1` (the constant methods are lowered:
        // sigexpr/fxmeth_tests.rs), a bang, or a float into an inlet that also takes a signal (a float alone is the
        // inlet's value: sigexpr/inlets_tests.rs).
        for (msg, sig) in [("set \\$1", false), ("bang", false), ("4", true)] {
            let p = from_text(
                &format!(
                    "#N canvas 0 0 900 700 10;\n#X obj 20 20 loadbang;\n#X msg 20 50 {};\n\
                     #X obj 20 100 fexpr~ \\$x1 * 2;\n#X obj 20 200 dac~;\n#X obj 120 20 osc~ 3;\n\
                     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n{}",
                    msg,
                    if sig { "#X connect 4 0 2 0;\n" } else { "" }
                ),
                mode,
            );
            let e = refusal(&p);
            assert!(
                e.contains(s::FEXPR_PD_MESSAGE_REFUSAL),
                "{:?} {}: {}",
                mode,
                msg,
                e
            );
        }
        // A signal into a `$f` / `$i` inlet (Pd does not connect it), or a symbol message into one.
        for (body, src) in [("\\$x1 + \\$f2", "osc~ 3"), ("\\$x1 + \\$i2", "msg set")] {
            let p = from_text(
                &format!(
                    "#N canvas 0 0 900 700 10;\n#X obj 20 20 loadbang;\n#X obj 120 20 {};\n\
                     #X obj 20 100 fexpr~ {};\n#X obj 20 200 dac~;\n\
                     #X connect 0 0 1 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n",
                    src, body
                ),
                mode,
            );
            let e = refusal(&p);
            let want = if src.starts_with("msg") {
                s::FEXPR_PD_MESSAGE_REFUSAL
            } else {
                s::FEXPR_PD_CONTROL_INLET
            };
            assert!(e.contains(want), "{:?} {}: {}", mode, body, e);
        }
    }
}

/// `loadbang -> msg V -> inlet 1` of `fexpr~ BODY`, the counter into inlet 0, outlet 0 into `dac~` left.
fn fed(body: &str, v: &str, mode: CompatMode) -> Patch {
    from_text(
        &format!(
            "#N canvas 0 0 900 700 10;\n#X obj 20 20 fexpr~ \\$y1 + 1;\n#X obj 120 20 loadbang;\n\
             #X msg 120 50 {};\n#X obj 20 100 fexpr~ {};\n#X obj 20 200 dac~;\n\
             #X connect 0 0 3 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 1;\n#X connect 3 0 4 0;\n",
            v, body
        ),
        mode,
    )
}

#[test]
fn f_and_i_inlets_read_the_float_sent_and_zero_unfed() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        // Unfed: `$f2` / `$i3` read 0 (the box has 3 inlets).
        let (l, _) = render(&patch("\\$x1 + \\$f2 + \\$i3", false, false, mode));
        assert_eq!(&l[..3], &[c(0), c(1), c(2)], "{:?}", mode);
        // `$f2` is the float; `$i2` its truncation toward zero, typed int: `-2 / 2` is a long division.
        let (l, _) = render(&fed("\\$x1 * \\$f2", "2.5", mode));
        assert_eq!(l[100], c(100) * 2.5, "{:?}", mode);
        let (l, _) = render(&fed("\\$x1 + \\$i2 / 2", "-2.6", mode));
        assert_eq!(l[7], c(7) - 1.0, "{:?}", mode);
        let (l, _) = render(&fed("\\$x1 + \\$i2 / 2", "3.7", mode));
        assert_eq!(l[7], c(7) + 1.0, "{:?}", mode);
    }
}
