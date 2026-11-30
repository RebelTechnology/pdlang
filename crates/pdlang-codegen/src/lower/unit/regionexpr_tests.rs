//! `abs~` and a message-fed `expr~` in a reblocked canvas (a region, `lower/unit/region.rs`), libpd / pdlang mode:
//! `abs~` runs over the window as at the root; a float into an `expr~`'s `$v` inlet, or into a `$f` inlet read only
//! as a vector operator's operand, is that inlet's Pd scalar (a `sig~` in front of it, `sigexpr/inlets.rs`), whose
//! value cell the region's run reads; an `adc~` of a patch whose tick a block unit cuts is read in the first segment.
//! The gated rows against libpd are `tests/cases/morf.mk`'s `pmorf*`.
use super::super::super::*;
use inkwell::targets::{InitializationConfig, Target};
use inkwell::OptimizationLevel;
use pdlang_front::pdparse::CompatMode;

const MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn parsed(text: &str, mode: CompatMode) -> pdlang_front::pdparse::Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

fn lower(text: &str, mode: CompatMode) -> Result<(), String> {
    let ctx = Context::create();
    build_ctx_module_from_graph_seeded(&ctx, "t", &parsed(text, mode), None).map(|m| {
        m.verify().expect("verifies");
    })
}

/// JIT the ctx module and render `n` frames in one call: the left channel.
fn render(text: &str, mode: CompatMode, n: usize) -> Vec<f32> {
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m =
        build_ctx_module_from_graph_seeded(&ctx, "t", &parsed(text, mode), None).expect("builds");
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
    let mut buf = vec![0u128; sz / 16 + 1];
    let cp = buf.as_mut_ptr() as *mut u8;
    unsafe { init.call(cp, 48000.0) };
    let mut out = vec![0f32; 2 * n];
    unsafe { proc_.call(cp, out.as_mut_ptr(), n as i32) };
    out[..n].to_vec()
}

/// `sig~ input -> pd r -> dac~` (both channels); the sub-patch holds `inlet~` (box 0), `obj` (box 1), `outlet~` (box 2),
/// `block` (box 3, empty for none), then `extra` boxes and connections, `inlet~ -> obj -> outlet~` wired.
fn sub(input: &str, obj: &str, block: &str, extra: &str) -> String {
    let block = if block.is_empty() {
        "#X obj 100 10 f;\n".to_string()
    } else {
        format!("#X obj 100 10 {};\n", block)
    };
    format!(
        "#N canvas 0 0 450 300 12;\n#X obj 10 10 sig~ {};\n#N canvas 0 0 450 300 r 0;\n#X obj 10 10 inlet~;\n\
         #X obj 10 40 {};\n#X obj 10 70 outlet~;\n{}{}#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X restore 10 50 pd r;\n#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n",
        input, obj, block, extra
    )
}

#[test]
fn abs_runs_over_the_window_at_two_block_sizes_and_overlaps() {
    // `block~ 256`: the absolute value, `N - 64` = 192 frames late. `block~ 512 4`: four windows cover each frame once
    // the pipeline is full, so the step settles at four times it.
    for mode in MODES {
        let l = render(&sub("-0.5", "abs~", "block~ 256", ""), mode, 1024);
        assert_eq!((l[191], l[192], l[1023]), (0.0, 0.5, 0.5), "{:?}", mode);
        let l = render(&sub("-0.5", "abs~", "block~ 512 4", ""), mode, 2048);
        assert_eq!(l[2047], 2.0, "{:?}", mode);
    }
}

/// morf2's selector shape: `(($v1<$v2)*$f3)+(($v1>$v2)*$f4)` with a load-time float into each of inlets 1-3
/// (`loadbang` fans to three message boxes, boxes 4-7 of the sub-patch), inlet 0 the signal `input`.
fn selector(input: &str, block: &str) -> String {
    sub(
        input,
        "expr~ (($v1<$v2)*$f3)+(($v1>$v2)*$f4)",
        block,
        "#X obj 100 40 loadbang;\n#X msg 100 70 0.5;\n#X msg 150 70 2;\n#X msg 200 70 3;\n\
         #X connect 4 0 5 0;\n#X connect 4 0 6 0;\n#X connect 4 0 7 0;\n#X connect 5 0 1 1;\n\
         #X connect 6 0 1 2;\n#X connect 7 0 1 3;\n",
    )
}

#[test]
fn a_load_time_float_into_an_expr_v_and_f_inlet_builds_at_the_root_and_in_a_region() {
    // `$v2` = 0.5, `$f3` = 2, `$f4` = 3: 0.25 < 0.5 selects `$f3`, 0.75 > 0.5 `$f4`. In the region the first window
    // holds the expression of its zeros (`$f3`) until the input arrives, `N - 64` = 192 frames late.
    for mode in MODES {
        assert_eq!(
            render(&selector("0.25", ""), mode, 64)[63],
            2.0,
            "{:?}",
            mode
        );
        assert_eq!(
            render(&selector("0.75", ""), mode, 64)[63],
            3.0,
            "{:?}",
            mode
        );
        let l = render(&selector("0.75", "block~ 256"), mode, 1024);
        assert_eq!((l[191], l[192], l[1023]), (2.0, 3.0, 3.0), "{:?}", mode);
        let l = render(&selector("0.75", "block~ 512 4"), mode, 2048);
        assert_eq!(l[2047], 12.0, "{:?}", mode);
    }
}

#[test]
fn a_f_inlet_read_as_a_scalar_keeps_its_refusal() {
    // A `$f` in a scalar subtree, a function argument or a unary operand is Pd's control typing: not rewritten. Outside
    // a region the box's own refusal names the `$f`; in one the region's message refusal comes first.
    for obj in [
        "expr~ $v1*($f2+1)",
        "expr~ min($v1, $f2)",
        "expr~ $v1 + -$f2",
    ] {
        for (block, want) in [
            (
                "",
                "a `$f` / `$i` (control) inlet of an `expr~` is not built",
            ),
            ("block~ 256", "a float or message into `expr~` (node"),
        ] {
            let t = sub(
                "0.25",
                obj,
                block,
                "#X obj 100 40 loadbang;\n#X msg 100 70 2;\n#X connect 4 0 5 0;\n#X connect 5 0 1 1;\n",
            );
            for mode in MODES {
                let e = lower(&t, mode).expect_err("refused");
                assert!(e.contains(want), "{:?} {} {}: {}", mode, obj, block, e);
            }
        }
    }
}

#[test]
fn an_adc_feeds_a_region_and_a_later_segment_of_the_cut_tick() {
    // `adc~ -> pd r (block~ 256: inlet~ -> abs~ -> outlet~) -> dac~` left, `adc~ -> dac~` right: the region (a block
    // unit) cuts the tick, its input read in the first segment, the right channel's in the last (from the tap). One
    // call of 512 frames, so the read follows the tick's place in the host buffer.
    let t = "#N canvas 0 0 450 300 12;\n#X obj 10 10 adc~;\n#N canvas 0 0 450 300 r 0;\n#X obj 10 10 inlet~;\n\
             #X obj 10 40 abs~;\n#X obj 10 70 outlet~;\n#X obj 100 10 block~ 256;\n#X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n#X restore 10 50 pd r;\n#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n#X connect 0 0 2 1;\n";
    let n = 512;
    let input: Vec<f32> = (0..2 * n).map(|k| -((k % n) as f32) / 1024.0).collect();
    for mode in MODES {
        Target::initialize_native(&InitializationConfig::default()).expect("native target");
        let ctx = Context::create();
        let m =
            build_ctx_module_from_graph_seeded(&ctx, "t", &parsed(t, mode), None).expect("builds");
        m.verify().expect("verifies");
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit");
        type SizeFn = unsafe extern "C" fn() -> i32;
        type InitFn = unsafe extern "C" fn(*mut u8, f64);
        let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
        let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
        let proc_ = crate::lower::abi::test_proc::PlanarProcIn::get(&ee).unwrap();
        let sz = unsafe { size.call() } as usize;
        let mut buf = vec![0u128; sz / 16 + 1];
        let cp = buf.as_mut_ptr() as *mut u8;
        unsafe { init.call(cp, 48000.0) };
        let mut out = vec![0f32; 2 * n];
        unsafe { proc_.call(cp, input.as_ptr(), 2, out.as_mut_ptr(), n as i32) };
        let (l, r) = out.split_at(n);
        for f in 0..n {
            assert_eq!(r[f], input[f], "{:?} right frame {}", mode, f);
            let want = if f < 192 { 0.0 } else { input[f - 192].abs() };
            assert_eq!(l[f], want, "{:?} left frame {}", mode, f);
        }
    }
}
