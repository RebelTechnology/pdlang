//! A reblocked canvas (`block~ N [overlap]` in a sub-patch, `lower/unit/region.rs`): what it renders (Pd's `N - 64` delay,
//! the overlap-add, state advancing `N` samples a run) and what it refuses, each refusal by a text naming `block~` and
//! the cause, in both pd modes. The gated probes against libpd are `tests/cases/blockunit.mk`'s `p280*`.
use super::super::switch::{BLOCK_REBLOCK_REFUSAL, SWITCH_ARGS_REFUSAL, SWITCH_TWO_REFUSAL};
use super::super::*;
use inkwell::targets::{InitializationConfig, Target};
use inkwell::OptimizationLevel;
use pdlang_front::diag::Diag;
use pdlang_front::ids::NodeId;
use pdlang_front::pdparse::{CompatMode, SUB_BASE};

const MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// `top` boxes (then connections) around one sub-patch `pd r` of `inner` boxes (and connections); box `i` of a list is
/// node `i`, the sub-patch is the top box after `top_before`.
fn text(top_before: &str, inner: &str, top_after: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 12;\n{}#N canvas 0 0 450 300 r 0;\n{}#X restore 10 50 pd r;\n{}",
        top_before, inner, top_after
    )
}

/// `sig~ 1 -> pd r -> dac~` (both channels), the sub-patch holding `inlet~ -> *~ gain -> outlet~` and `block~ args`.
fn step(block: &str, gain: &str) -> String {
    text(
        "#X obj 10 10 sig~ 1;\n",
        &format!(
            "#X obj 10 10 inlet~;\n#X obj 10 40 *~ {};\n#X obj 10 70 outlet~;\n#X obj 100 10 {};\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            gain, block
        ),
        "#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n",
    )
}

fn parsed(text: &str, mode: CompatMode) -> pdlang_front::pdparse::Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

fn lower(text: &str, mode: CompatMode) -> Result<(), Diag> {
    let ctx = Context::create();
    build_ctx_module_from_graph_seeded(&ctx, "t", &parsed(text, mode), None).map(|m| {
        m.verify().expect("verifies");
    })
}

fn refusal(text: &str, mode: CompatMode) -> String {
    lower(text, mode).expect_err("refused").into_text()
}

/// JIT the ctx module and render `n` frames in one call: `(left, right)`.
fn render(text: &str, mode: CompatMode, n: usize) -> (Vec<f32>, Vec<f32>) {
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
    // Garbage in the ctx: `pdlang_init` must zero every ring.
    let mut buf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
    let cp = buf.as_mut_ptr() as *mut u8;
    unsafe { init.call(cp, 48000.0) };
    let mut out = vec![f32::from_bits(0x7fc0_1234); 2 * n];
    unsafe { proc_.call(cp, out.as_mut_ptr(), n as i32) };
    (out[..n].to_vec(), out[n..].to_vec())
}

fn first_nonzero(v: &[f32]) -> Option<usize> {
    v.iter().position(|x| *x != 0.0)
}

#[test]
fn a_region_delays_its_output_by_n_minus_64_samples() {
    // A constant 1 through `block~ N`: silence for N - 64 frames, then the gain (Pd's start-up, DESIGN-block-unit.md 2.4).
    for mode in MODES {
        for (n, want) in [(128usize, 64usize), (256, 192), (1024, 960)] {
            let (l, r) = render(&step(&format!("block~ {}", n), "0.5"), mode, 1280);
            assert_eq!(first_nonzero(&l), Some(want), "{:?} block~ {}", mode, n);
            assert!(
                l[want..].iter().all(|v| *v == 0.5),
                "{:?} block~ {}",
                mode,
                n
            );
            assert_eq!(l, r);
        }
    }
}

#[test]
fn an_overlap_adds_its_windows() {
    // `block~ 256 4` (hop 64): four windows cover every frame once the first one starts to deliver, so the step settles at
    // 4 times the gain; `block~ 256 2` at twice.
    for mode in MODES {
        for (o, mult) in [(4usize, 4.0f32), (2, 2.0)] {
            let (l, _) = render(&step(&format!("block~ 256 {}", o), "0.25"), mode, 1024);
            assert_eq!(first_nonzero(&l), Some(192), "{:?} overlap {}", mode, o);
            assert_eq!(l[1023], 0.25 * mult, "{:?} overlap {}", mode, o);
        }
    }
}

#[test]
fn a_region_renders_a_call_that_is_no_whole_tick() {
    // A call whose length is not a multiple of 64 writes every frame: the second tick runs into the staging and hands
    // over its first 36 frames (`hostblock_tests.rs` covers the call patterns).
    for mode in MODES {
        let (l, _) = render(&step("block~ 128", "1"), mode, 100);
        let (w, _) = render(&step("block~ 128", "1"), mode, 128);
        assert_eq!(l[..], w[..100], "{:?}", mode);
        assert_eq!(first_nonzero(&l), Some(64), "{:?}", mode);
    }
}

#[test]
fn an_inner_oscillator_advances_n_samples_a_run() {
    // `osc~ 330` inside `block~ 256` and the same oscillator outside: a run computes the next 256 samples of the
    // oscillator, one tick of them delivered a tick, so with no inlet to wait for the output is the oscillator's own
    // (the `N - 64` delay is the input's, which a generator has none of).
    let inner = "#X obj 10 10 osc~ 330;\n#X obj 10 40 outlet~;\n#X obj 100 10 block~ 256;\n#X connect 0 0 1 0;\n";
    let top = |a: &str, b: &str| text(a, inner, b);
    let region = top("", "#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n");
    let direct = "#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 330;\n#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n";
    for mode in MODES {
        let (r, _) = render(&region, mode, 1024);
        let (d, _) = render(direct, mode, 1024);
        assert_eq!(r, d, "{:?}", mode);
        assert!(r[0] == 1.0 && r[255] != r[0], "{:?}", mode);
    }
}

#[test]
fn a_patch_without_a_region_lowers_as_before() {
    // `block~ 64` and the argument forms that keep 64 are no region: the patch is not cut.
    for mode in MODES {
        for args in ["", " 64", " 0", " 64 1 1"] {
            let ctx = Context::create();
            let m = build_ctx_module_from_graph_seeded(
                &ctx,
                "t",
                &parsed(&step(&format!("block~{}", args), "0.5"), mode),
                None,
            )
            .expect("lowers");
            let ir = m.print_to_string().to_string();
            assert!(!ir.contains("reg0_in0"), "{:?} block~{}", mode, args);
            let (l, _) = render(&step(&format!("block~{}", args), "0.5"), mode, 128);
            assert_eq!(first_nonzero(&l), Some(0), "{:?} block~{}", mode, args);
        }
    }
}

/// A refusal names the `block~` box (the sub-patch's own, node `SUB_BASE + 3`) and the cause.
fn assert_named(e: &str, cause: &str) {
    assert!(
        e.contains(&format!("`block~` (node {})", SUB_BASE + 3)),
        "box not named: {}",
        e
    );
    assert!(e.contains(cause), "cause `{}` not in: {}", cause, e);
}

#[test]
fn a_block_size_that_is_no_multiple_of_64_is_refused() {
    for mode in MODES {
        // `block~ 32` is a canvas below one tick, which lowers; these are neither a multiple of 64 nor a power of two below it
        for n in [
            "block~ 100",
            "block~ 96",
            "block~ 63",
            "block~ 3",
            "block~ 32 2",
        ] {
            assert_named(&refusal(&step(n, "0.5"), mode), "multiple of 64");
        }
        lower(&step("block~ 32", "0.5"), mode).expect("block~ 32 lowers");
    }
}

#[test]
fn an_overlap_that_is_not_1_2_or_4_is_refused() {
    for mode in MODES {
        for n in ["block~ 512 3", "block~ 1024 8"] {
            assert_named(&refusal(&step(n, "0.5"), mode), "overlap of");
        }
    }
}

#[test]
fn a_hop_below_one_tick_is_refused() {
    for mode in MODES {
        for n in ["block~ 128 4", "block~ 64 2"] {
            assert_named(&refusal(&step(n, "0.5"), mode), "below one tick");
        }
    }
}

/// The unoptimised ctx module of `text` as IR text.
fn ir(text: &str, mode: CompatMode) -> String {
    let ctx = Context::create();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &parsed(text, mode), None)
        .unwrap_or_else(|e| panic!("{mode:?}: {e}"));
    m.verify().expect("verifies");
    m.print_to_string().to_string()
}

#[test]
fn an_oscillator_in_an_overlapped_region_steps_at_the_canvas_rate() {
    // Pd runs the canvas at overlap times the parent's sample rate (`src/d_ugen.c` 1143): a constant `osc~` /
    // `phasor~` inside takes its init-time step from `sr * O`, a signal-frequency one (through the canvas's `inlet~`)
    // multiplies its per-sample scale by `1 / O`, and an exact `osc~` rounds its phase after the run's `N`th sample (its
    // block count starts the run at `64 - N`). At overlap 1 only the `osc~`'s block count is emitted.
    for mode in MODES {
        for class in ["osc~ 20", "phasor~ 330"] {
            for (block, o, cnt) in [("block~ 256 2", "2.0", -192), ("block~ 512 4", "4.0", -448)] {
                let inner = format!(
                    "#X obj 10 10 {};\n#X obj 10 40 *~ 0.5;\n#X obj 10 70 outlet~;\n#X obj 100 10 {};\n\
                     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
                    class, block
                );
                let t = text("", &inner, "#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n");
                let s = ir(&t, mode);
                let scale = format!(
                    "%osc_canvas_sr = fmul double %sr, {}",
                    o.replace(".0", ".000000e+00")
                );
                assert!(s.contains(&scale), "{mode:?} {class} {block}: {s}");
                let runcnt = format!("store i32 {cnt}, ptr %reg.osc.cnt");
                assert_eq!(
                    s.contains(&runcnt),
                    class.starts_with("osc~"),
                    "{mode:?} {class} {block}"
                );
                let one = ir(&t.replace(block, "block~ 256"), mode);
                assert!(!one.contains("osc_canvas_sr"), "{mode:?} {class}");
                assert_eq!(
                    one.contains("store i32 -192, ptr %reg.osc.cnt"),
                    class.starts_with("osc~"),
                    "{mode:?} {class}"
                );
            }
        }
        for class in ["osc~", "phasor~"] {
            for (block, inv) in [
                ("block~ 256 2", "5.000000e-01"),
                ("block~ 512 4", "2.500000e-01"),
            ] {
                let inner = format!(
                    "#X obj 10 10 inlet~;\n#X obj 10 40 {};\n#X obj 10 70 outlet~;\n#X obj 100 10 {};\n\
                     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
                    class, block
                );
                let t = text(
                    "#X obj 10 10 sig~ 300;\n",
                    &inner,
                    "#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
                );
                let s = ir(&t, mode);
                assert!(
                    s.lines()
                        .any(|l| l.contains("%reg.osc0_conv = fmul float") && l.ends_with(inv)),
                    "{mode:?} {class} {block}: {s}"
                );
                assert!(
                    !ir(&t.replace(block, "block~ 256"), mode).contains("reg.osc0_conv"),
                    "{mode:?} {class}"
                );
            }
        }
    }
}

#[test]
fn resampling_and_an_offset_are_refused() {
    for mode in MODES {
        assert_named(&refusal(&step("block~ 256 1 3", "0.5"), mode), "resamples");
        assert_named(
            &refusal(&step("block~ 256 2 0.5", "0.5"), mode),
            "resamples",
        );
        assert_named(
            &refusal(&step("block~ 256 1 0.5 32", "0.5"), mode),
            "offset",
        );
        assert_named(&refusal(&step("block~ 256 1 1 32", "0.5"), mode), "offset");
        assert_named(
            &refusal(&step("block~ 256 1 1 0 7", "0.5"), mode),
            "more than four",
        );
    }
}

#[test]
fn a_run_time_set_is_refused() {
    // A `set 512` message box into the sub-patch's control `inlet`, which is wired to the `block~`.
    let direct = "#N canvas 0 0 450 300 12;\n#X msg 10 10 set 512;\n#N canvas 0 0 450 300 r 0;\n#X obj 10 10 inlet;\n\
         #X obj 10 40 osc~ 330;\n#X obj 10 70 outlet~;\n#X obj 100 10 block~ 256;\n#X connect 0 0 3 0;\n#X connect 1 0 2 0;\n\
         #X restore 10 50 pd r;\n#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    for mode in MODES {
        let e = refusal(direct, mode);
        assert!(e.contains("`block~` (node"), "{}", e);
        assert!(
            e.contains("block~") && (e.contains("`set`") || e.contains("message")),
            "{}",
            e
        );
    }
}

#[test]
fn a_root_canvas_block_is_refused() {
    let t = "#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 440;\n#X obj 10 50 block~ 1024;\n#X obj 10 90 dac~;\n\
             #X connect 0 0 2 0;\n";
    for mode in MODES {
        let e = refusal(t, mode);
        assert!(e.contains("`block~` (node 1)"), "{}", e);
        assert!(e.contains(BLOCK_REBLOCK_REFUSAL), "{}", e);
    }
}

#[test]
fn two_blocks_in_one_canvas_are_refused() {
    let t = text(
        "#X obj 10 10 sig~ 1;\n",
        "#X obj 10 10 inlet~;\n#X obj 10 40 outlet~;\n#X obj 100 10 block~ 256;\n#X obj 200 10 block~ 128;\n\
         #X connect 0 0 1 0;\n",
        "#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
    );
    for mode in MODES {
        let e = refusal(&t, mode);
        assert!(e.contains("`block~` (node"), "{}", e);
        assert!(e.contains(SWITCH_TWO_REFUSAL), "{}", e);
    }
}

#[test]
fn a_region_inside_a_region_is_refused() {
    let t = "#N canvas 0 0 450 300 12;\n#X obj 10 10 sig~ 1;\n#N canvas 0 0 450 300 outer 0;\n#X obj 10 10 inlet~;\n\
             #N canvas 0 0 450 300 inner 0;\n#X obj 10 10 inlet~;\n#X obj 10 40 outlet~;\n#X obj 100 10 block~ 128;\n\
             #X connect 0 0 1 0;\n#X restore 10 40 pd inner;\n#X obj 10 70 outlet~;\n#X obj 100 10 block~ 256;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X restore 10 50 pd outer;\n#X obj 10 130 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    for mode in MODES {
        let e = refusal(t, mode);
        assert!(e.contains("`block~` (node"), "{}", e);
        assert!(
            e.contains("inside another reblocked") || e.contains("inside this reblocked"),
            "{}",
            e
        );
    }
}

#[test]
fn a_message_into_an_object_inside_the_region_is_refused() {
    // A message box into the region's `osc~` frequency inlet.
    let t = "#N canvas 0 0 450 300 12;\n#X msg 10 10 440;\n#N canvas 0 0 450 300 r 0;\n#X obj 10 10 inlet;\n\
             #X obj 10 40 osc~ 330;\n#X obj 10 70 outlet~;\n#X obj 100 10 block~ 256;\n#X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n#X restore 10 50 pd r;\n#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    for mode in MODES {
        let e = refusal(t, mode);
        assert!(e.contains("`block~` (node"), "{}", e);
        assert!(e.contains("float or message into"), "{}", e);
    }
}

#[test]
fn a_region_without_an_outlet_is_refused() {
    let t = text(
        "#X obj 10 10 sig~ 1;\n",
        "#X obj 10 10 inlet~;\n#X obj 10 40 *~ 2;\n#X obj 100 10 block~ 256;\n#X connect 0 0 1 0;\n",
        "#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n",
    );
    for mode in MODES {
        let e = refusal(&t, mode);
        assert!(e.contains("`block~` (node"), "{}", e);
        assert!(e.contains("without an `outlet~`"), "{}", e);
    }
}

#[test]
fn a_signal_class_outside_the_region_set_is_named() {
    for mode in MODES {
        for class in ["print~ x", "tabwrite~ t"] {
            let t = text(
                "#X obj 10 10 sig~ 1;\n",
                &format!(
                    "#X obj 10 10 inlet~;\n#X obj 10 40 outlet~;\n#X obj 100 10 block~ 256;\n#X obj 10 90 {};\n\
                     #X connect 0 0 1 0;\n",
                    class
                ),
                "#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            );
            let e = refusal(&t, mode);
            let name = class.split(' ').next().unwrap();
            assert!(e.contains("`block~` (node"), "{}", e);
            assert!(e.contains(BLOCK_REBLOCK_REFUSAL), "{}", e);
            assert!(
                e.contains(&format!("`{}` (node {})", name, SUB_BASE + 3)),
                "{}: {}",
                class,
                e
            );
        }
    }
}

#[test]
fn a_reblocking_switch_with_no_source_is_a_silent_region() {
    // A `switch~` starts off (`switch_new`, `src/d_ugen.c:254-261`) and nothing turns this one on: its region never
    // runs; the same canvas under `block~ 256` plays the input 192 samples late. A period that is no power of two keeps
    // the `switch~`'s refusal.
    for mode in MODES {
        let (l, r) = render(&step("switch~ 256", "0.5"), mode, 1024);
        assert!(l.iter().chain(&r).all(|x| *x == 0.0), "{:?}", mode);
        let (l, _) = render(&step("block~ 256", "0.5"), mode, 1024);
        assert_eq!(first_nonzero(&l), Some(192), "{:?}", mode);
        let e = refusal(&step("switch~ 192", "0.5"), mode);
        assert!(e.contains("`switch~` (node"), "{}", e);
        assert!(e.contains(SWITCH_ARGS_REFUSAL), "{}", e);
    }
}

#[test]
fn hvcc_mode_compiles_the_block_as_before() {
    // hvcc mode ignores `block~` (hvcc's own rule): the region is a libpd / pdlang-mode lowering only.
    let t = "#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 440;\n#N canvas 0 0 450 300 s256 0;\n#X obj 10 10 inlet~;\n\
             #X obj 10 40 *~ 0.5;\n#X obj 10 70 outlet~;\n#X obj 100 10 block~ 256;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X restore 10 50 pd s256;\n#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    lower(t, CompatMode::Hvcc).expect("hvcc mode lowers the same file");
}

/// `osc~ 330 -> pd r -> dac~` (both channels), the sub-patch `inlet~ -> rfft~ -> rifft~ -> *~ scale -> outlet~` with
/// `block~ args`.
fn round_trip(block: &str, scale: &str) -> String {
    text(
        "#X obj 10 10 osc~ 330;\n",
        &format!(
            "#X obj 10 10 inlet~;\n#X obj 10 40 rfft~;\n#X obj 10 70 rifft~;\n#X obj 10 100 *~ {};\n\
             #X obj 10 130 outlet~;\n#X obj 100 10 {};\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X connect 1 1 2 1;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
            scale, block
        ),
        "#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n",
    )
}

#[test]
fn a_transform_pair_in_a_region_returns_the_input_n_minus_64_frames_late() {
    // `rfft~ -> rifft~ * 1/N` over the canvas's block is the identity on the window, so the output is the oscillator
    // delayed by the region's `N - 64` (Pd's own start-up), at every block length from 128 to 4096 and in both kernels.
    let direct = "#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 330;\n#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n";
    for mode in MODES {
        for n in [128usize, 512, 2048, 4096] {
            let scale = format!("{:?}", 1.0 / n as f64);
            let frames = n + 192;
            let (r, _) = render(&round_trip(&format!("block~ {}", n), &scale), mode, frames);
            let (d, _) = render(direct, mode, frames);
            let delay = n - 64;
            // (the window's leading zeros come back as rounding noise of the transforms, not exact zeros)
            assert!(
                r[..delay].iter().all(|v| v.abs() < 2e-5),
                "{:?} N={}",
                mode,
                n
            );
            let worst = (delay..frames)
                .map(|f| (r[f] - d[f - delay]).abs())
                .fold(0.0f32, f32::max);
            assert!(worst < 2e-5, "{:?} N={}: worst error {}", mode, n, worst);
            assert!(
                d[..frames - delay].iter().any(|v| v.abs() > 0.5),
                "{:?} N={}",
                mode,
                n
            );
        }
    }
}

#[test]
fn a_plain_sub_patch_inside_a_region_shares_its_block_and_one_beside_it_keeps_the_tick() {
    // The transforms in a plain sub-patch inside `block~ 128` run over 128 points, like those written in the canvas itself;
    // a plain sub-patch beside the region (its own transforms over the 64-point tick, no delay) is not the region's.
    let nested = "#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 330;\n#N canvas 0 0 450 300 r 0;\n#X obj 10 10 inlet~;\n\
         #N canvas 0 0 450 300 inner 0;\n#X obj 10 10 inlet~;\n#X obj 10 40 rfft~;\n#X obj 10 70 rifft~;\n\
         #X obj 10 100 *~ 0.0078125;\n#X obj 10 130 outlet~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 1 1 2 1;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X restore 10 40 pd inner;\n\
         #X obj 10 70 outlet~;\n#X obj 100 10 block~ 128;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X restore 10 50 pd r;\n#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n";
    let beside = "#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 330;\n#N canvas 0 0 450 300 r 0;\n#X obj 10 10 inlet~;\n\
         #X obj 10 40 rfft~;\n#X obj 10 70 rifft~;\n#X obj 10 100 *~ 0.0078125;\n#X obj 10 130 outlet~;\n\
         #X obj 100 10 block~ 128;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 2 1;\n\
         #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X restore 10 50 pd r;\n\
         #N canvas 0 0 450 300 p 0;\n#X obj 10 10 inlet~;\n#X obj 10 40 rfft~;\n#X obj 10 70 rifft~;\n\
         #X obj 10 100 *~ 0.015625;\n#X obj 10 130 outlet~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 1 1 2 1;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X restore 60 50 pd p;\n\
         #X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 1 0 3 0;\n#X connect 2 0 3 1;\n";
    let direct = "#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 330;\n#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n";
    for mode in MODES {
        let want = render(&round_trip("block~ 128", "0.0078125"), mode, 320).0;
        let (n, _) = render(nested, mode, 320);
        let worst = (0..320)
            .map(|f| (n[f] - want[f]).abs())
            .fold(0.0f32, f32::max);
        assert!(worst < 1e-6, "{:?}: nested differs by {}", mode, worst);
        let (l, r) = render(beside, mode, 320);
        let osc = render(direct, mode, 320).0;
        let worst = (0..320)
            .map(|f| (l[f] - want[f]).abs())
            .fold(0.0f32, f32::max);
        assert!(
            worst < 1e-6,
            "{:?}: region beside differs by {}",
            mode,
            worst
        );
        let worst = (0..320)
            .map(|f| (r[f] - osc[f]).abs())
            .fold(0.0f32, f32::max);
        assert!(
            worst < 2e-5,
            "{:?}: 64-point pair beside differs by {}",
            mode,
            worst
        );
    }
}

#[test]
fn rfft_in_a_region_writes_the_packed_half_spectrum() {
    // A constant 1 into `rfft~` with both outlets straight out: the first window is N - 64 zeros then 64 ones, delivered
    // as the first N output frames. Bin 0 is their sum; the real part above bin N/2 and the imaginary part at bins 0 and
    // from N/2 up are the zeros Pd writes.
    let n = 256;
    let t = text(
        "#X obj 10 10 sig~ 1;\n",
        &format!(
            "#X obj 10 10 inlet~;\n#X obj 10 40 rfft~;\n#X obj 10 70 outlet~;\n#X obj 50 70 outlet~;\n\
             #X obj 100 10 block~ {};\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 3 0;\n",
            n
        ),
        "#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 2 1;\n",
    );
    for mode in MODES {
        let (re, im) = render(&t, mode, n);
        assert!(
            (re[0] - 64.0).abs() < 1e-3,
            "{:?}: bin 0 is {}",
            mode,
            re[0]
        );
        assert!(re[1..=n / 2].iter().any(|v| v.abs() > 1.0), "{:?}", mode);
        assert!(re[n / 2 + 1..].iter().all(|v| *v == 0.0), "{:?}", mode);
        assert!(
            im[0] == 0.0 && im[n / 2..].iter().all(|v| *v == 0.0),
            "{:?}",
            mode
        );
        assert!(im[1..n / 2].iter().any(|v| v.abs() > 1.0), "{:?}", mode);
    }
}

#[test]
fn a_stateful_source_read_by_a_transform_and_directly_advances_once_a_sample() {
    // `noise~` feeds `rfft~ -> rifft~ * 1/N` (left) and `*~ 0.5` (right): the two outlets read the one generator, so the
    // transform's identity round trip is twice the right channel, frame for frame (a second advance would break it).
    let n = 256;
    let t = text(
        "",
        &format!(
            "#X obj 10 10 noise~;\n#X obj 10 40 rfft~;\n#X obj 10 70 rifft~;\n#X obj 10 100 *~ {:?};\n\
             #X obj 10 130 outlet~;\n#X obj 60 40 *~ 0.5;\n#X obj 60 130 outlet~;\n#X obj 100 10 block~ {};\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 2 1;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
             #X connect 0 0 5 0;\n#X connect 5 0 6 0;\n",
            1.0 / n as f64,
            n
        ),
        "#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 0 1 1 1;\n",
    );
    for mode in MODES {
        let (l, r) = render(&t, mode, n);
        assert!(r.iter().any(|v| v.abs() > 0.1), "{:?}", mode);
        let worst = (0..n)
            .map(|f| (l[f] - 2.0 * r[f]).abs())
            .fold(0.0f32, f32::max);
        assert!(worst < 2e-5, "{:?}: worst error {}", mode, worst);
    }
}

#[test]
fn a_transform_over_a_block_that_is_not_a_power_of_two_is_refused() {
    // Pd posts "fft: blocksize (192) not a power of 2" and outputs zeros (`src/d_fft.c:110-119`): refused by name.
    for mode in MODES {
        for (n, class) in [
            (192, "rfft~"),
            (384, "rifft~"),
            (192, "fft~"),
            (384, "ifft~"),
        ] {
            let t = text(
                "#X obj 10 10 sig~ 1;\n",
                &format!(
                    "#X obj 10 10 inlet~;\n#X obj 10 40 {};\n#X obj 10 70 outlet~;\n#X obj 100 10 block~ {};\n\
                     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
                    class, n
                ),
                "#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            );
            let e = refusal(&t, mode);
            assert!(e.contains("`block~` (node"), "{}", e);
            assert!(
                e.contains(&format!("`{}` (node {})", class, SUB_BASE + 1)),
                "{}: {}",
                class,
                e
            );
            assert!(
                e.contains(&format!("block length {} is not a power of 2", n)),
                "{}",
                e
            );
        }
    }
}

#[test]
fn a_transform_in_a_block_below_a_tick_is_refused_by_the_block() {
    for mode in MODES {
        for class in ["rfft~", "fft~"] {
            let t = text(
                "#X obj 10 10 sig~ 1;\n",
                &format!(
                    "#X obj 10 10 inlet~;\n#X obj 10 40 {};\n#X obj 10 70 outlet~;\n#X obj 100 10 block~ 2;\n\
                     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
                    class
                ),
                "#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            );
            let e = refusal(&t, mode);
            assert!(
                e.contains("`block~ 2`") && e.contains("`fft: minimum 4 points`"),
                "{}",
                e
            );
        }
    }
}

#[test]
fn a_float_or_message_into_a_transform_in_a_region_is_refused() {
    for mode in MODES {
        let t = text(
            "#X obj 10 10 sig~ 1;\n",
            "#X obj 10 10 inlet~;\n#X obj 10 40 rfft~;\n#X msg 60 10 1;\n#X obj 10 70 outlet~;\n\
             #X obj 100 10 block~ 256;\n#X obj 100 40 loadbang;\n#X connect 0 0 1 0;\n#X connect 2 0 1 0;\n\
             #X connect 1 0 3 0;\n#X connect 5 0 2 0;\n",
            "#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        );
        let e = refusal(&t, mode);
        assert!(
            e.contains(&format!(
                "a float or message into `rfft~` (node {}) inside the reblocked canvas is not built",
                SUB_BASE + 1
            )),
            "{}",
            e
        );
    }
}

#[test]
fn the_largest_block_builds_with_its_work_vectors_in_the_ctx() {
    // `block~ 4096`: the transforms' work vectors (2 N words of the kernel's float, more for `rifft~`) do not fit a
    // Cortex-M stack; they are ctx words, so the module needs no stack array of that size.
    for mode in MODES {
        let t = round_trip("block~ 4096", "0.000244140625");
        let ctx = Context::create();
        let m =
            build_ctx_module_from_graph_seeded(&ctx, "t", &parsed(&t, mode), None).expect("builds");
        m.verify().expect("verifies");
        let ir = m.print_to_string().to_string();
        assert!(
            !ir.contains("%fft.work = alloca"),
            "{:?}: a stack array of work vectors",
            mode
        );
        assert!(
            !ir.contains("%rifft.tr = alloca"),
            "{:?}: a stack array of work vectors",
            mode
        );
        assert!(ir.contains("reg0_scratch"), "{:?}", mode);
    }
}

/// `sig~ SIG -> pd r -> dac~` (both channels), the sub-patch `inlet~ -> OBJ -> outlet~` with `block~ BLOCK`.
fn through(sig: &str, obj: &str, block: &str) -> String {
    text(
        &format!("#X obj 10 10 sig~ {};\n", sig),
        &format!(
            "#X obj 10 10 inlet~;\n#X obj 10 40 {};\n#X obj 10 70 outlet~;\n#X obj 100 10 {};\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            obj, block
        ),
        "#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n",
    )
}

#[test]
fn sqrt_and_clip_run_over_the_window() {
    // The per-sample classes without state: the same arithmetic as outside a region, delivered `N - 64` frames late.
    // (Pd's `clip~` takes a missing bound as 0, so no argument limits to [0, 0] and one argument to [lo, 0]).
    let cases: [(&str, &str, f32); 6] = [
        ("4", "sqrt~", 2.0),
        ("-4", "sqrt~", 0.0),
        ("3", "clip~ -0.5 0.5", 0.5),
        ("-3", "clip~ -0.5 0.5", -0.5),
        ("0.7", "clip~", 0.0),
        ("-0.7", "clip~ -0.5", -0.5),
    ];
    for mode in MODES {
        for (sig, obj, want) in cases {
            let (l, r) = render(&through(sig, obj, "block~ 128"), mode, 256);
            assert!(
                l[64..].iter().all(|v| (v - want).abs() < 1e-3),
                "{:?} {} of {}: {:?}",
                mode,
                obj,
                sig,
                &l[60..70]
            );
            assert_eq!(l, r);
        }
    }
}

/// Pd's `CLIP_DO(f, lo, hi)` (`src/d_math.c` 38-39).
fn clip_do(f: f32, lo: f32, hi: f32) -> f32 {
    if f < lo {
        lo
    } else if f > hi {
        hi
    } else {
        f
    }
}

#[test]
fn a_clip_with_its_lower_bound_above_the_upper_one_gives_pds_values() {
    // Pd's `x < lo ? lo : x > hi ? hi : x`: below `lo` the lower bound, at or over it the upper one (not the min / max
    // pair, which gives `lo` there). One argument is `[lo, 0]`.
    let cases: [(&str, &str, f32, f32); 6] = [
        ("1", "clip~ 0.25", 0.25, 0.0),
        ("0.1", "clip~ 0.25", 0.25, 0.0),
        ("1", "clip~ 0.5 -0.5", 0.5, -0.5),
        ("0.2", "clip~ 0.5 -0.5", 0.5, -0.5),
        ("0.5", "clip~ 0.5 -0.5", 0.5, -0.5),
        ("-0.7", "clip~ 0.5 -0.5", 0.5, -0.5),
    ];
    for mode in MODES {
        for (sig, obj, lo, hi) in cases {
            let want = clip_do(sig.parse().unwrap(), lo, hi);
            let (l, r) = render(&through(sig, obj, "block~ 128"), mode, 256);
            assert!(
                l[64..].iter().all(|v| *v == want),
                "{:?} {} of {}: want {} got {:?}",
                mode,
                obj,
                sig,
                want,
                &l[60..70]
            );
            assert_eq!(l, r);
        }
    }
}

#[test]
fn a_load_time_float_into_a_region_clip_sets_its_bound() {
    // A float into `clip~`'s lower bound at load: the region renders as the `clip~` with that bound as its argument
    // (Pd's rule: a load-time float applies from the first run; the run-time forms are `regionctl_tests.rs`).
    let clip = |box_: &str, msg: &str| {
        text(
            "#X obj 10 10 sig~ 0.1;\n",
            &format!(
                "#X obj 10 10 inlet~;\n#X obj 10 40 {};\n#X obj 10 70 outlet~;\n#X obj 100 10 block~ 128;\n{}\
                 #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
                box_, msg
            ),
            "#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        )
    };
    let t = clip(
        "clip~ -0.5 0.5",
        "#X msg 100 40 0.25;\n#X obj 100 70 loadbang;\n#X connect 4 0 1 1;\n#X connect 5 0 4 0;\n",
    );
    let want = clip("clip~ 0.25 0.5", "");
    for mode in MODES {
        let (l, _) = render(&t, mode, 512);
        assert_eq!(l, render(&want, mode, 512).0, "{:?}", mode);
        assert_eq!(l[511], 0.25, "{:?}", mode);
    }
}

/// `osc~ HZ -> pd r -> dac~` (left channel), the sub-patch `inlet~ -> rfft~ -> framp~` with the frequency outlet on
/// `outlet~` and `block~ N`.
fn framp_region(hz: &str, n: usize) -> String {
    text(
        &format!("#X obj 10 10 osc~ {};\n", hz),
        &format!(
            "#X obj 10 10 inlet~;\n#X obj 10 40 rfft~;\n#X obj 10 70 framp~;\n#X obj 10 100 outlet~;\n\
             #X obj 100 10 block~ {};\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 2 1;\n\
             #X connect 2 0 3 0;\n",
            n
        ),
        "#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
    )
}

#[test]
fn framp_runs_over_the_block_length() {
    // The frequency outlet of a spectrum over N points: bins `1 ..= N/2 - 2` hold the estimate, which for an oscillator
    // between bins is its frequency in bins (`hz N / 48000`); every other sample is 0 (`src/d_fft.c:362-398`).
    for mode in MODES {
        for (hz, n) in [(3100.0f64, 128usize), (1234.0, 512), (5000.0, 1024)] {
            let (l, _) = render(&framp_region(&format!("{}", hz), n), mode, 3 * n);
            let win = &l[2 * n..3 * n];
            let bin = (hz * n as f64 / 48000.0) as f32;
            assert_eq!(win[0], 0.0, "{:?} N={}", mode, n);
            assert!(
                win[n / 2 - 1..].iter().all(|v| *v == 0.0),
                "{:?} N={}: the upper half is zero",
                mode,
                n
            );
            let near = (bin as usize - 1..=bin as usize + 2).any(|i| (win[i] - bin).abs() < 0.2);
            assert!(near, "{:?} N={}: want {} in {:?}", mode, n, bin, win);
        }
    }
}

/// `pd r` holding `inlet~`-less `tabreceive~ ARGS -> outlet~` with `block~ N`, a table `tt` of `len` points on the top
/// canvas (the points of `tab_points`), into `dac~`.
fn tab_region(args: &str, n: usize, len: usize) -> String {
    let pts: Vec<String> = tab_points(len).iter().map(|v| format!("{}", v)).collect();
    text(
        "",
        &format!(
            "#X obj 10 10 tabreceive~ {};\n#X obj 10 40 outlet~;\n#X obj 100 10 block~ {};\n#X connect 0 0 1 0;\n",
            args, n
        ),
        &format!(
            "#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n#N canvas 0 0 1 1 (subpatch) 0;\n\
             #X array tt {} float 1;\n#A 0 {};\n#X restore 0 0 graph;\n",
            len,
            pts.join(" ")
        ),
    )
}

/// The table's points: distinct, none 0, exact in f32.
fn tab_points(n: usize) -> Vec<f32> {
    (1..=n).map(|i| i as f32 * 0.25).collect()
}

/// A `tabreceive~` in a region copies the first `min(points, N)` points of its table a window and zeros after them.
/// The control layer lets a read-only `tabreceive~` into a region's canvas in the pd modes (`control/classes.rs`).
#[test]
fn a_region_tabreceive_copies_min_of_points_and_the_block() {
    for mode in MODES {
        for (n, len) in [(128usize, 200usize), (128, 128), (128, 100), (256, 64)] {
            let (l, r) = render(&tab_region("tt", n, len), mode, 3 * n);
            let win = &l[2 * n..3 * n];
            let pts = tab_points(len);
            for (s, v) in win.iter().enumerate() {
                let want = if s < len.min(n) { pts[s] } else { 0.0 };
                assert_eq!(*v, want, "{:?} N={} points={} sample {}", mode, n, len, s);
            }
            assert_eq!(l, r);
        }
        // no argument: Pd's empty array name, zeros
        let (l, _) = render(&tab_region("", 128, 16), mode, 384);
        assert!(l.iter().all(|v| *v == 0.0), "{:?}", mode);
    }
}

/// `sig~ INPUT -> pd r -> dac~` (both channels); the region of `block~ N` holds `inlet~ -> tabsend~ tt` and `tabreceive~ tt
/// -> outlet~` over a table of `len` points, created in the order that sorts the sender first (`sender_first`: Pd walks a
/// canvas's objects newest first, so the `tabsend~`'s `inlet~` created after the `tabreceive~` is walked before it) or last.
fn tab_pair(sender_first: bool, n: usize, len: usize, input: &str) -> String {
    let pts: Vec<String> = tab_points(len).iter().map(|v| v.to_string()).collect();
    let inner = if sender_first {
        "#X obj 10 10 tabreceive~ tt;\n#X obj 10 40 inlet~;\n#X obj 10 70 tabsend~ tt;\n#X obj 10 100 outlet~;\n\
         #X obj 100 10 block~ N;\n#X connect 1 0 2 0;\n#X connect 0 0 3 0;\n"
    } else {
        "#X obj 10 10 inlet~;\n#X obj 10 40 tabsend~ tt;\n#X obj 10 70 tabreceive~ tt;\n#X obj 10 100 outlet~;\n\
         #X obj 100 10 block~ N;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n"
    };
    text(
        &format!("#X obj 10 10 sig~ {};\n", input),
        &inner.replace('N', &n.to_string()),
        &format!(
            "#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n#N canvas 0 0 1 1 (subpatch) 0;\n\
             #X array tt {} float 1;\n#A 0 {};\n#X restore 0 0 graph;\n",
            len,
            pts.join(" ")
        ),
    )
}

#[test]
fn a_tabsend_and_tabreceive_of_one_region_follow_pds_order() {
    // Pd's `tabsend~` stores `min(N, points)` points at each run of its canvas and a `tabreceive~` of the same canvas
    // copies `min(N, points)` at its own place in the sort: the sender's samples of the same window when the sender runs
    // first, those of the previous run (the table's points at load, before the first) when it runs after. The input
    // is a constant 0.5 arriving after `N - 64` frames of zeros (the region's delay).
    let (n, c) = (128usize, 0.5f32);
    for mode in MODES {
        for len in [100usize, 128, 300] {
            let cap = len.min(n);
            let pts = tab_points(len);
            let run = |sender_first: bool| {
                let (l, r) = render(&tab_pair(sender_first, n, len, "0.5"), mode, 4 * n);
                assert_eq!(l, r);
                l
            };
            let sent = |s: usize, window: usize| -> f32 {
                // the sender's input at window sample `s`: zeros until the input arrives in the first window
                if window == 0 && s < n - 64 {
                    0.0
                } else {
                    c
                }
            };
            let first = run(true);
            let after = run(false);
            for f in 0..4 * n {
                let (window, s) = (f / n, f % n);
                let sender_first = if s < cap { sent(s, window) } else { 0.0 };
                assert_eq!(
                    first[f], sender_first,
                    "{:?} points {} sender first, frame {}",
                    mode, len, f
                );
                let recv_first = if s >= cap {
                    0.0
                } else if window == 0 {
                    pts[s]
                } else {
                    sent(s, window - 1)
                };
                assert_eq!(
                    after[f], recv_first,
                    "{:?} points {} receiver first, frame {}",
                    mode, len, f
                );
            }
        }
    }
}

#[test]
fn a_receiver_before_its_sender_in_a_region_with_a_transform_builds() {
    // The previous window's samples are kept in a ring every segment of the canvas's cut around its `fft~` reads, and
    // the last stores (the values are gated by tests/cases/blockunit.mk's p321 rows).
    let t = text(
        "#X obj 10 10 sig~ 1;\n",
        "#X obj 10 10 inlet~;\n#X obj 10 40 tabsend~ tt;\n#X obj 10 70 tabreceive~ tt;\n#X obj 10 100 fft~;\n\
         #X obj 10 130 outlet~;\n#X obj 100 10 block~ 128;\n#X connect 0 0 1 0;\n#X connect 0 0 3 0;\n\
         #X connect 2 0 3 1;\n#X connect 3 0 4 0;\n",
        "#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#N canvas 0 0 1 1 (subpatch) 0;\n\
         #X array tt 8 float 1;\n#A 0 1 2 3 4 5 6 7 8;\n#X restore 0 0 graph;\n",
    );
    for mode in MODES {
        assert_eq!(lower(&t, mode), Ok(()), "{:?}", mode);
    }
}

#[test]
fn a_tabsend_flushes_what_pd_flags_as_big_or_small() {
    // `tabsend~` stores 0 for a sample `PD_BIGORSMALL` flags, so the receiver (after the sender in Pd's order) sees 0.
    for mode in MODES {
        let (l, _) = render(&tab_pair(true, 128, 128, "1e20"), mode, 512);
        assert!(l.iter().all(|v| *v == 0.0), "{:?}", mode);
    }
}

#[test]
fn a_tabsend_and_tabreceive_across_canvases_of_different_blocks_are_refused_by_name() {
    // Measured against libpd (docs/DESIGN-block-unit.md, BT5b2): a plain reader beside a region holds the first 64
    // points of the region's last window: not built. A region reading a root `tabsend~` sees the first 64 points of the
    // tick it runs in (or of the tick before), then the table's load-time points: built.
    let region_send = |plain_reader: bool| {
        let (r_in, top_obj, top_conn) = if plain_reader {
            (
                "#X obj 10 10 inlet~;\n#X obj 10 40 tabsend~ tt;\n#X obj 10 70 outlet~;\n#X obj 100 10 block~ 256;\n\
                 #X connect 0 0 1 0;\n#X connect 0 0 2 0;\n",
                "#X obj 10 10 sig~ 1;\n",
                "",
            )
        } else {
            (
                "#X obj 10 10 tabreceive~ tt;\n#X obj 10 40 outlet~;\n#X obj 100 10 block~ 256;\n#X connect 0 0 1 0;\n",
                "#X obj 10 10 sig~ 1;\n#X obj 80 10 tabsend~ tt;\n",
                "#X connect 0 0 1 0;\n",
            )
        };
        text(
            top_obj,
            r_in,
            &format!(
                "#X obj 10 130 dac~;\n{}{}#N canvas 0 0 1 1 (subpatch) 0;\n#X array tt 8 float 1;\n#A 0 1 2 3 4 5 6 7 8;\n\
                 #X restore 0 0 graph;\n",
                if plain_reader {
                    "#X obj 10 90 tabreceive~ tt;\n#X connect 3 0 2 0;\n#X connect 0 0 1 0;\n"
                } else {
                    "#X connect 2 0 3 0;\n"
                },
                top_conn
            ),
        )
    };
    for mode in MODES {
        // a region's `tabsend~` read by a `tabreceive~` of the root canvas
        let e = refusal(&region_send(true), mode);
        assert!(
            e.contains("`tabreceive~` (node")
                && e.contains("written by `tabsend~`")
                && e.contains("in a canvas of 256 samples and read in a canvas of 64"),
            "{:?}: {}",
            mode,
            e
        );
        // a root `tabsend~` read by a region's `tabreceive~`: built, the region fed from a copy of the sender's ticks
        // (`fed_receivers`; the rows against libpd are `tests/cases/tabxblk.mk`)
        lower(&region_send(false), mode).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        // a `tabsend~` below one tick read by a region's `tabreceive~`: refused
        let t = text(
            "#X obj 10 10 sig~ 1;\n",
            "#X obj 10 10 tabreceive~ tt;\n#X obj 10 40 outlet~;\n#X obj 100 10 block~ 256;\n#X connect 0 0 1 0;\n",
            "#X obj 10 130 dac~;\n#X connect 1 0 2 0;\n#N canvas 0 0 1 1 (subpatch) 0;\n#X array tt 8 float 1;\n\
             #A 0 1 2 3 4 5 6 7 8;\n#X restore 0 0 graph;\n#N canvas 0 0 1 1 low 0;\n#X obj 10 10 osc~ 100;\n\
             #X obj 10 40 tabsend~ tt;\n#X obj 10 70 block~ 32;\n#X connect 0 0 1 0;\n#X restore 0 0 pd low;\n",
        );
        let p = parsed(&t, mode);
        let tr = p
            .node(NodeId::new(SUB_BASE))
            .expect("the region's tabreceive~");
        let e = super::super::eval::tabsig::pd_tabrecv(&p, tr, &[]).expect_err("refused");
        assert!(
            e.text().contains("`tabreceive~` (node")
                && e.text().contains("written by `tabsend~`")
                && e.text()
                    .contains("in a canvas of 64 samples and read in a canvas of 256")
                && e.text().contains("a reader below one tick not at all"),
            "{:?}: {}",
            mode,
            e
        );
    }
}

#[test]
fn a_tabreceive_takes_the_block_length_of_its_canvas() {
    use super::super::eval::tabsig::tabrecv_block;
    for mode in MODES {
        // in the region of `block~ 128`: 128; in the root canvas beside it: 64
        let p = parsed(&tab_region("tt", 128, 200), mode);
        let tr = p
            .node(NodeId::new(SUB_BASE))
            .expect("tabreceive~ of the region");
        assert_eq!(tr.name, "tabreceive~");
        assert_eq!(tabrecv_block(&p, tr).ok(), Some(128), "{:?}", mode);
        let beside = text(
            "#X obj 10 10 tabreceive~ tt;\n",
            "#X obj 10 10 inlet~;\n#X obj 10 40 outlet~;\n#X obj 100 10 block~ 256;\n#X connect 0 0 1 0;\n",
            "#X obj 10 130 dac~;\n#X connect 0 0 2 0;\n",
        );
        let p = parsed(&beside, mode);
        let tr = p
            .node(NodeId::new(0))
            .expect("tabreceive~ of the root canvas");
        assert_eq!(tabrecv_block(&p, tr).ok(), Some(64), "{:?}", mode);
        // a root-canvas `block~ 128` reblocks the whole patch: the box is named
        let root = "#N canvas 0 0 450 300 12;\n#X obj 10 10 tabreceive~ tt;\n#X obj 100 10 block~ 128;\n#X obj 10 130 dac~;\n\
                    #X connect 0 0 2 0;\n";
        let p = parsed(root, mode);
        let tr = p.node(NodeId::new(0)).unwrap();
        let b = tabrecv_block(&p, tr).expect_err("the root block~ is named");
        assert_eq!(b.name, "block~", "{:?}", mode);
    }
}

#[test]
fn a_region_tabreceive_of_a_signal_written_table_is_refused_by_name_and_of_a_control_written_one_reads_it(
) {
    // A table a `tabwrite~` writes keeps its refusal for a region's `tabreceive~`, naming the writer; one a root
    // `tabsend~` writes is read through the sender (`region::fed_sender`). A table a control `tabwrite` writes is read:
    // its load-time points, the lowering reads its queue cells.
    use super::super::eval::tabsig::pd_tabrecv;
    let base = |extra: &str| {
        text(
            "#X obj 10 10 sig~ 1;\n",
            "#X obj 10 10 tabreceive~ tt;\n#X obj 10 40 outlet~;\n#X obj 100 10 block~ 128;\n#X connect 0 0 1 0;\n",
            &format!(
                "#X obj 10 130 dac~;\n#X connect 1 0 2 0;\n#N canvas 0 0 1 1 (subpatch) 0;\n#X array tt 8 float 1;\n\
                 #A 0 1 2 3 4 5 6 7 8;\n#X restore 0 0 graph;\n{}",
                extra
            ),
        )
    };
    for mode in MODES {
        let p = parsed(&base("#X obj 10 50 tabsend~ tt;\n"), mode);
        let tr = p
            .node(NodeId::new(SUB_BASE))
            .expect("the region's tabreceive~");
        let (_, sender, _) = pd_tabrecv(&p, tr, &[])
            .unwrap_or_else(|e| panic!("{:?}: {}", mode, e))
            .expect("a table");
        assert!(sender.is_some(), "{:?}", mode);
        assert_eq!(super::region::fed_sender(&p, tr), sender, "{:?}", mode);
    }
    let cases = [(
        "a `tabwrite~`",
        base("#X obj 10 50 tabwrite~ tt;\n"),
        "written at run time",
    )];
    for mode in MODES {
        for (what, t, why) in &cases {
            let p = parsed(t, mode);
            let tr = p
                .node(NodeId::new(SUB_BASE))
                .expect("the region's tabreceive~");
            let e = pd_tabrecv(&p, tr, &[]).expect_err(what);
            assert!(
                e.text().contains("`tabreceive~`") && e.text().contains(why),
                "{:?} {}: {}",
                mode,
                what,
                e
            );
        }
        // a control `tabwrite` writes it at run time (the queue plan's cells name the table): its load-time points
        let p = parsed(&base("#X obj 10 60 tabwrite tt;\n"), mode);
        let tr = p.node(NodeId::new(SUB_BASE)).unwrap();
        let (data, sender, writer) = pd_tabrecv(&p, tr, &[("tt".to_string(), 0, 8)])
            .unwrap_or_else(|e| panic!("{:?}: {}", mode, e))
            .expect("a table");
        assert_eq!(
            &data[..],
            &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0],
            "{:?}",
            mode
        );
        assert!(sender.is_none() && writer.is_none(), "{:?}", mode);
    }
}

#[test]
fn expr_runs_over_the_window() {
    // `expr~` is per-sample code without state: the same arithmetic as outside a region, delivered `N - 64` frames late.
    // A constant expression (no `$v`) is its constant on every sample. The `N - 64` frames before the input arrives are
    // the expression of the input's zeros (`log(0)` is -inf, so J09's form starts at -inf). The expected values are the
    // f32 results of the formulas (the tolerance covers the binary32 rounding of the chain).
    let cases: [(&str, &str, f32, f32); 4] = [
        ("0.5", "expr~ $v1 * $v1 + 1", 1.0, 1.25),
        (
            "4",
            "expr~ 50 + 20 * log($v1)/log(10)",
            f32::NEG_INFINITY,
            62.041,
        ),
        ("3", "expr~ 0.25", 0.25, 0.25),
        ("-2", "expr~ $v1 * 3 - 1", -1.0, -7.0),
    ];
    for mode in MODES {
        for (sig, obj, at_zero, want) in cases {
            let (l, r) = render(&through(sig, obj, "block~ 128"), mode, 256);
            assert!(
                l[64..].iter().all(|v| (v - want).abs() < 1e-3),
                "{:?} {} of {}: {:?}",
                mode,
                obj,
                sig,
                &l[60..70]
            );
            assert!(l[..64].iter().all(|v| *v == at_zero), "{:?} {}", mode, obj);
            assert_eq!(l, r);
        }
    }
}

/// Two constants into the region's two `inlet~`s, `OBJ` over them, `outlet~`s: the top boxes are `sig~ a` (node 0),
/// `sig~ b` (node 1), the region (node 2), `dac~` (node 3).
fn two_inlets(a: &str, b: &str, obj: &str, block: &str, outs: usize) -> String {
    let outlets: String = (0..outs)
        .map(|k| format!("#X obj 10 {} outlet~;\n", 70 + 30 * k))
        .collect();
    let wires: String = (0..outs)
        .map(|k| format!("#X connect 2 {} 3 {};\n", k, k))
        .collect();
    text(
        &format!("#X obj 10 10 sig~ {};\n#X obj 80 10 sig~ {};\n", a, b),
        &format!(
            "#X obj 10 10 inlet~;\n#X obj 80 10 inlet~;\n#X obj 10 40 {};\n{}#X obj 100 100 {};\n\
             #X connect 0 0 2 0;\n#X connect 1 0 2 1;\n{}",
            obj,
            outlets,
            block,
            (0..outs)
                .map(|k| format!("#X connect 2 {} {} 0;\n", k, 3 + k))
                .collect::<String>()
        ),
        &format!(
            "#X obj 10 130 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n{}",
            wires
        ),
    )
}

#[test]
fn expr_with_several_signal_inlets_and_outlets_runs_over_the_window() {
    // `$v1`, `$v2` from two `inlet~`s, three of them, and a `;`-separated box with one outlet~ per expression.
    for mode in MODES {
        let (l, _) = render(
            &two_inlets("0.5", "4", "expr~ $v1 * $v2", "block~ 128", 1),
            mode,
            256,
        );
        assert!(l[64..].iter().all(|v| (v - 2.0).abs() < 1e-6), "{:?}", mode);
        let (l, _) = render(
            &two_inlets("2", "3", "expr~ $v1 + 1 \\; $v2 * 10", "block~ 256", 2),
            mode,
            512,
        );
        // the first expression of the zeros before the input arrives is 1
        assert!(l[..192].iter().all(|v| *v == 1.0), "{:?}", mode);
        assert!(
            l[192..].iter().all(|v| (v - 3.0).abs() < 1e-6),
            "{:?}",
            mode
        );
        // the second outlet is the second expression (`dac~` right is wired to region outlet 1)
        let (_, r) = render(
            &two_inlets("2", "3", "expr~ $v1 + 1 \\; $v2 * 10", "block~ 256", 2),
            mode,
            512,
        );
        assert!(r[..192].iter().all(|v| *v == 0.0), "{:?}", mode);
        assert!(
            r[192..].iter().all(|v| (v - 30.0).abs() < 1e-6),
            "{:?}",
            mode
        );
    }
}

#[test]
fn expr_over_an_overlapped_window_is_added_per_window() {
    // `expr~ $v1 + 0.5` at `block~ 256 2`: two windows cover each frame once the first delivers, so the step settles at
    // twice the expression (1.5); before it the windows hold the expression of the zeros (0.5).
    for mode in MODES {
        let (l, _) = render(
            &through("0.25", "expr~ $v1 + 0.5", "block~ 256 2"),
            mode,
            1024,
        );
        assert_eq!(l[0], 0.5, "{:?}", mode);
        assert_eq!(l[1023], 1.5, "{:?}", mode);
    }
}

#[test]
fn an_expr_reading_its_main_inlet_as_a_control_inlet_is_refused_in_a_region() {
    // `$f1` / `$i1` (Pd does not create the box) is refused outside a region too: the root's text, naming the box.
    for mode in MODES {
        for obj in ["expr~ $f1 + $v2", "expr~ $i1 + $v2"] {
            let e = refusal(&through("1", obj, "block~ 128"), mode);
            assert!(
                e.contains("`expr~` (node") && e.contains("`$f1` / `$i1` in an `expr~` is refused"),
                "{:?} {}: {}",
                mode,
                obj,
                e
            );
        }
    }
}

/// A `block~ 128` region reading the table `tt` (`len` points of `tab_points`) beside a `tabwrite~ tt` fed by `phasor~ 750`
/// (one ramp per tick: sample `j` holds `j / 64`) that `loadbang -> delay 128` starts at sample 6144, tick 96, a tick the
/// region runs in. `writer_first` creates the carrier (`sig~ 1`) BEFORE the writer's boxes, so Pd sorts the writer first;
/// else after them, so the region's chain runs first. Nodes: 0 `loadbang`, 1 `delay`, then the writer's `phasor~` and
/// `tabwrite~` and the carrier in their creation order, the region, `dac~`.
fn written_region(writer_first: bool, len: usize) -> String {
    let pts: Vec<String> = tab_points(len).iter().map(|v| v.to_string()).collect();
    let (boxes, ph, tw, sig) = if writer_first {
        (
            "#X obj 10 10 loadbang;\n#X obj 10 20 delay 128;\n#X obj 10 30 sig~ 1;\n#X obj 10 40 phasor~ 750;\n\
             #X obj 10 50 tabwrite~ tt;\n",
            3,
            4,
            2,
        )
    } else {
        (
            "#X obj 10 10 loadbang;\n#X obj 10 20 delay 128;\n#X obj 10 30 phasor~ 750;\n#X obj 10 40 tabwrite~ tt;\n\
             #X obj 10 50 sig~ 1;\n",
            2,
            3,
            4,
        )
    };
    text(
        boxes,
        "#X obj 10 10 inlet~;\n#X obj 10 40 tabreceive~ tt;\n#X obj 10 70 *~;\n#X obj 10 100 outlet~;\n\
         #X obj 100 10 block~ 128;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n",
        &format!(
            "#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 {tw} 0;\n#X connect {ph} 0 {tw} 0;\n\
             #X connect {sig} 0 5 0;\n#X connect 5 0 6 0;\n#X connect 5 0 6 1;\n#N canvas 0 0 1 1 (subpatch) 0;\n\
             #X array tt {len} float 1;\n#A 0 {};\n#X restore 0 0 graph;\n",
            pts.join(" ")
        ),
    )
}

/// A region's `tabreceive~` over a table a `tabwrite~` writes copies the table as it stood at the START of the tick the
/// region runs in, when Pd sorts the region before the writer: the writer's stores are committed after the tick's region
/// run. Measured against libpd (`block~ 128`, the writer started at tick 96: nothing written is seen at tick 96, the
/// first 128 points at tick 98; the carrier created before the writer shows the first 64 points already at tick 96,
/// `tests/cases/vanobj.mk`'s p288 / p289 rows, docs/DESIGN-block-unit.md BT5b4b). The region's input is a step of ones, so
/// the output of the run at tick `t` is `1 * table[s]` at frame `64 t + s` (the `N - 64` frames of delay put the window's
/// own first samples at its input's start).
#[test]
fn a_region_tabreceive_over_a_written_table_sees_the_table_as_the_tick_started() {
    let len = 200usize;
    let pts = tab_points(len);
    for mode in MODES {
        let frames = 64 * 104;
        let (l, r) = render(&written_region(false, len), mode, frames);
        for (g, v) in l.iter().enumerate() {
            let (t, s) = (2 * (g / 128), g % 128);
            let table = if t >= 98 {
                (s % 64) as f32 / 64.0
            } else {
                pts[s]
            };
            let x = if g >= 64 { 1.0f32 } else { 0.0 };
            assert_eq!(
                v.to_bits(),
                (x * table).to_bits(),
                "{:?} frame {} (run tick {}, window sample {}): {} vs {}",
                mode,
                g,
                t,
                s,
                v,
                x * table
            );
        }
        assert_eq!(l, r);
    }
}

/// The writer created after the carrier: Pd runs it before the region, whose copy then holds the writer's stores of the
/// tick it runs in (measured against libpd: the run at tick 96, the writer's first tick, already shows the first 64
/// points, docs/DESIGN-block-unit.md BT5b4b). The writer is the early writer of a cut tick beside the region unit: its
/// input and stores are segment 0, which commits them before the region's call.
#[test]
fn a_region_receiver_sorted_after_its_writer_sees_the_ticks_writes() {
    let len = 200usize;
    let pts = tab_points(len);
    for mode in MODES {
        let frames = 64 * 104;
        let (l, r) = render(&written_region(true, len), mode, frames);
        for (g, v) in l.iter().enumerate() {
            let (t, s) = (2 * (g / 128), g % 128);
            let table = if t >= 98 || (t == 96 && s < 64) {
                (s % 64) as f32 / 64.0
            } else {
                pts[s]
            };
            let x = if g >= 64 { 1.0f32 } else { 0.0 };
            assert_eq!(
                v.to_bits(),
                (x * table).to_bits(),
                "{:?} frame {} (run tick {}, window sample {}): {} vs {}",
                mode,
                g,
                t,
                s,
                v,
                x * table
            );
        }
        assert_eq!(l, r);
    }
}

#[test]
fn a_region_receiver_over_a_short_table_or_on_both_sides_of_its_writer_is_refused_by_name() {
    for mode in MODES {
        // A root `tabreceive~` created after the writer's boxes (sorted before the writer) beside the region's (after it).
        let both = written_region(true, 200).replace(
            "#X obj 10 130 dac~;\n",
            "#X obj 10 130 dac~;\n#X obj 10 140 tabreceive~ tt;\n",
        ) + "#X connect 7 0 6 0;\n";
        let e = refusal(&both, mode);
        assert!(
            e.contains("`tabwrite~`") && e.contains("Pd runs the writer before its reader"),
            "{:?}: {}",
            mode,
            e
        );
        let e = refusal(&written_region(false, 100), mode);
        assert!(
            e.contains("`tabreceive~` (node") && e.contains("a table shorter than the block"),
            "{:?}: {}",
            mode,
            e
        );
    }
}

/// The same table read through a transform region (the cut loop of `region::emit_cut`, not the single loop): the window's
/// index seeds the receiver's read in every segment, and the writer is a sink of the patch's last segment.
#[test]
fn a_region_with_a_transform_reads_a_written_table_too() {
    let t = text(
        "#X obj 10 10 loadbang;\n#X obj 10 20 phasor~ 750;\n#X obj 10 30 tabwrite~ tt;\n#X obj 10 40 sig~ 1;\n",
        "#X obj 10 10 inlet~;\n#X obj 10 40 tabreceive~ tt;\n#X obj 10 70 *~;\n#X obj 10 100 rfft~;\n\
         #X obj 10 130 rifft~;\n#X obj 10 160 outlet~;\n#X obj 100 10 block~ 128;\n#X connect 0 0 2 0;\n\
         #X connect 1 0 2 1;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 3 1 4 1;\n#X connect 4 0 5 0;\n",
        "#X obj 10 130 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 4 0 5 1;\n\
         #N canvas 0 0 1 1 (subpatch) 0;\n#X array tt 200 float 0;\n#X restore 0 0 graph;\n",
    );
    for mode in MODES {
        lower(&t, mode).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        let (l, r) = render(&t, mode, 64 * 40);
        assert!(l.iter().any(|v| *v != 0.0), "{:?}: silent", mode);
        assert_eq!(l, r);
    }
}

#[test]
fn a_class_still_outside_the_region_set_is_refused_after_the_new_ones() {
    // `tabwrite~` and `vline~` (a writer, a sub-sample ramp) are still outside the set, named as before.
    for mode in MODES {
        for class in ["tabwrite~ t", "vline~"] {
            let t = text(
                "#X obj 10 10 sig~ 1;\n",
                &format!(
                    "#X obj 10 10 inlet~;\n#X obj 10 40 outlet~;\n#X obj 100 10 block~ 256;\n#X obj 10 90 {};\n\
                     #X connect 0 0 1 0;\n",
                    class
                ),
                "#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            );
            let e = refusal(&t, mode);
            let name = class.split(' ').next().unwrap();
            assert!(e.contains("`block~` (node"), "{}", e);
            assert!(
                e.contains(&format!("`{}` (node {})", name, SUB_BASE + 3)),
                "{}: {}",
                class,
                e
            );
        }
    }
}

/// Pd's `osc~ f` (`src/d_osc.h`, `src/d_osc.c` 182-193 for the table) over `total` samples of blocks of `block`
/// samples at `sr`, written out independently of the code under test: the phase in double on the 2^-43-cycle grid
/// inside a block, rounded to 2^-32 cycles at the block's end.
fn pd_osc_blocks(f: f32, sr: f32, block: usize, total: usize) -> Vec<f32> {
    const UNITBIT32: f64 = 1572864.0;
    let hi = |d: f64| (d.to_bits() >> 32) as u32;
    let with_hi = |d: f64, h: u32| f64::from_bits(((h as u64) << 32) | (d.to_bits() & 0xffff_ffff));
    let mut tab: Vec<f32> = (0..=2048)
        .map(|i| (2.0 * std::f64::consts::PI * i as f64 / 2048.0).cos() as f32)
        .collect();
    tab[0] = 1.0;
    tab[2048] = 1.0;
    tab[512] = 0.0;
    tab[1536] = 0.0;
    tab[1024] = -1.0;
    let conv = 2048.0f32 / sr;
    let (normhi, normhi2) = (hi(UNITBIT32), hi(UNITBIT32 * 2048.0));
    let mut phase = 0f64;
    let mut out = Vec::with_capacity(total);
    for _ in 0..total / block {
        let mut dphase = phase + UNITBIT32;
        for _ in 0..block {
            let tf = dphase;
            dphase += (f * conv) as f64;
            let idx = (hi(tf) & 2047) as usize;
            let frac = (with_hi(tf, normhi) - UNITBIT32) as f32;
            out.push(tab[idx] + frac * (tab[idx + 1] - tab[idx]));
        }
        phase = with_hi(dphase + (UNITBIT32 * 2048.0 - UNITBIT32), normhi2) - UNITBIT32 * 2048.0;
    }
    out
}

#[test]
fn an_exact_osc_in_a_region_of_overlap_1_rounds_once_a_canvas_block() {
    // `osc~ 1.1` (a step below sr / 2^15, so 64 steps leave bits under 2^-32 cycles) inside `block~ N`, N = 128, 256:
    // Pd rounds the phase once per N samples of the canvas, which differs from rounding every 64. With no `inlet~` the
    // region's output at frame `s` is the canvas's sample `s`.
    let total = 16384;
    let per64 = pd_osc_blocks(1.1, 48000.0, 64, total);
    for mode in MODES {
        for n in [128usize, 256] {
            let inner = format!(
                "#X obj 10 10 osc~ 1.1;\n#X obj 10 70 outlet~;\n#X obj 100 10 block~ {};\n#X connect 0 0 1 0;\n",
                n
            );
            let t = text(
                "",
                &inner,
                "#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n",
            );
            let want = pd_osc_blocks(1.1, 48000.0, n, total);
            assert_ne!(want, per64, "block~ {n}: the step has no dropped bits");
            let (l, _) = render(&t, mode, total);
            for (s, w) in want.iter().enumerate() {
                let g = l[s];
                assert_eq!(
                    g.to_bits(),
                    w.to_bits(),
                    "{mode:?} block~ {n} sample {s}: got {g} want {w}"
                );
            }
        }
    }
}

/// The counter `sig~ 1 -> rpole~ 1` (sample `n` holds `n + 1`) into `pd r` (`inlet~ method -> outlet~` under `block`)
/// -> both `dac~` channels.
fn counter_through(block: &str, method: &str) -> String {
    text(
        "#X obj 10 10 sig~ 1;\n#X obj 10 30 rpole~ 1;\n",
        &format!(
            "#X obj 10 10 inlet~ {};\n#X obj 10 70 outlet~;\n#X obj 100 10 {};\n#X connect 0 0 1 0;\n",
            method, block
        ),
        "#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
         #X connect 2 0 3 1;\n",
    )
}

#[test]
fn an_up_sampling_block_runs_once_a_tick_with_no_latency() {
    // `N == 64 U`: the inlet ring holds the tick's own resampled samples, so the decimated output is the input.
    for mode in MODES {
        for block in ["block~ 128 1 2", "block~ 1024 1 16"] {
            let (l, r) = render(&step(block, "0.5"), mode, 640);
            assert!(l.iter().all(|v| *v == 0.5), "{mode:?} {block}");
            assert_eq!(l, r);
            for method in ["hold", "pad", ""] {
                let (l, _) = render(&counter_through(block, method), mode, 640);
                for (s, v) in l.iter().enumerate() {
                    assert_eq!(*v, (s + 1) as f32, "{mode:?} {block} {method} sample {s}");
                }
            }
        }
    }
}

#[test]
fn an_up_sampling_block_runs_several_times_a_tick_with_no_latency() {
    // `N < 64 U`: the `R / N` runs of a tick read and add the ring's words `k N ..`, so the decimated output is the
    // tick's own input (an add head that did not advance per run would sum the runs; a window that did not, repeat one).
    for mode in MODES {
        for block in ["block~ 64 1 2", "block~ 128 1 4", "block~ 64 1 16"] {
            let (l, r) = render(&step(block, "0.5"), mode, 640);
            assert!(l.iter().all(|v| *v == 0.5), "{mode:?} {block}");
            assert_eq!(l, r);
            for method in ["hold", "pad", ""] {
                let (l, _) = render(&counter_through(block, method), mode, 640);
                for (s, v) in l.iter().enumerate() {
                    assert_eq!(*v, (s + 1) as f32, "{mode:?} {block} {method} sample {s}");
                }
            }
        }
        // `lin` over four runs a tick: inner sample `4 j` is `1/4` of the way from `x[j - 1]` to `x[j]`, as at `N == R`.
        let (l, _) = render(&counter_through("block~ 64 1 4", "lin"), mode, 640);
        for (s, v) in l.iter().enumerate() {
            let want = ((0.25f32 * (s + 1) as f32) as f64 + s as f64 * 0.75) as f32;
            assert_eq!(v.to_bits(), want.to_bits(), "{mode:?} sample {s}");
        }
    }
}

#[test]
fn an_up_sampling_block_over_several_ticks_delays_by_its_ring() {
    // `N > 64 U`: each tick resamples into its `R` words of the `N`-word ring, the run every `N / R` ticks reads the
    // ring oldest-first and each tick decimates its `R` words of the outlet ring, so the input is heard `N / U - 64`
    // parent samples late (Pd's latency, measured in libpd). A slot held at 0 would give no latency.
    for mode in MODES {
        for (block, lat) in [
            ("block~ 256 1 2", 64),
            ("block~ 512 1 4", 64),
            ("block~ 1024 1 2", 448),
        ] {
            let (l, r) = render(&step(block, "0.5"), mode, 640);
            for (s, v) in l.iter().enumerate() {
                let want = if s < lat { 0.0 } else { 0.5 };
                assert_eq!(*v, want, "{mode:?} {block} sample {s}");
            }
            assert_eq!(l, r);
            for method in ["hold", "pad", ""] {
                let (l, _) = render(&counter_through(block, method), mode, 640);
                for (s, v) in l.iter().enumerate() {
                    let want = if s < lat { 0.0 } else { (s + 1 - lat) as f32 };
                    assert_eq!(*v, want, "{mode:?} {block} {method} sample {s}");
                }
            }
        }
    }
}

#[test]
fn an_up_sampling_lin_inlet_takes_pds_arithmetic() {
    // Decimated, inner sample `4 j` of `block~ 256 1 4` is `f = 1/4` of the way from `x[j - 1]` to `x[j]`: the binary32
    // product `f x[j]` widened and added in binary64 to `x[j - 1] (1 - f)`, rounded once (`upsampling_perform_linear` in
    // the `-ffast-math` libpd build); `x[-1]` is 0 at load, then the previous tick's last sample.
    for mode in MODES {
        let (l, _) = render(&counter_through("block~ 256 1 4", "lin"), mode, 640);
        for (s, v) in l.iter().enumerate() {
            let x = (s + 1) as f32;
            let prev = s as f32;
            let want = ((0.25f32 * x) as f64 + prev as f64 * (1.0 - 0.25f64)) as f32;
            assert_eq!(
                v.to_bits(),
                want.to_bits(),
                "{mode:?} sample {s}: {v} vs {want}"
            );
        }
    }
}

/// The counter `sig~ 1 -> rpole~ 1` (sample `n` holds `n + 1`) into `pd r` (`inlet~ -> outlet~ method` under `block`)
/// -> both `dac~` channels.
fn counter_out(block: &str, method: &str) -> String {
    text(
        "#X obj 10 10 sig~ 1;\n#X obj 10 30 rpole~ 1;\n",
        &format!(
            "#X obj 10 10 inlet~;\n#X obj 10 70 outlet~ {};\n#X obj 100 10 {};\n#X connect 0 0 1 0;\n",
            method, block
        ),
        "#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
         #X connect 2 0 3 1;\n",
    )
}

#[test]
fn a_down_sampling_block_decimates_in_and_up_samples_out() {
    // `N D == 64`: the inlet keeps parent samples `0, D, 2 D, ...` of the tick and the outlet makes 64 of the `N` inner
    // ones, with no latency: `hold` (and no method) repeats each `D` times, `pad` follows it by `D - 1` zeros.
    for mode in MODES {
        for (block, d) in [("block~ 32 1 0.5", 2), ("block~ 16 1 0.25", 4)] {
            let (l, r) = render(&step(block, "0.5"), mode, 640);
            assert!(l.iter().all(|v| *v == 0.5), "{mode:?} {block}");
            assert_eq!(l, r);
            for method in ["hold", "pad", ""] {
                let (l, _) = render(&counter_out(block, method), mode, 640);
                for (s, v) in l.iter().enumerate() {
                    let held = (s / d * d + 1) as f32;
                    let want = if method == "pad" && s % d != 0 {
                        0.0
                    } else {
                        held
                    };
                    assert_eq!(*v, want, "{mode:?} {block} {method} sample {s}");
                }
            }
        }
    }
}

#[test]
fn a_down_sampling_lin_outlet_takes_pds_arithmetic() {
    // `block~ 16 1 0.25`: inner sample `g` is the counter's `4 g + 1`; output sample `4 g + k` is `f = (k + 1) / 4` of
    // the way from inner sample `g - 1` to `g`: the binary32 product `f x[g]` widened and added in binary64 to
    // `x[g - 1] (1 - f)`, rounded once, and `x[g] + 0` at `f = 1` (`upsampling_perform_linear` in the `-ffast-math`
    // libpd build); `x[-1]` is 0 at load, then the previous tick's last inner sample.
    for mode in MODES {
        let (l, _) = render(&counter_out("block~ 16 1 0.25", "lin"), mode, 640);
        for (s, v) in l.iter().enumerate() {
            let (g, k) = (s / 4, s % 4);
            let x = (4 * g + 1) as f32;
            let prev = if g == 0 { 0.0 } else { (4 * g - 3) as f32 };
            let f = (k + 1) as f32 * 0.25;
            let want = if k == 3 {
                x
            } else {
                ((f * x) as f64 + prev as f64 * (1.0 - f as f64)) as f32
            };
            assert_eq!(
                v.to_bits(),
                want.to_bits(),
                "{mode:?} sample {s}: {v} vs {want}"
            );
        }
    }
}

#[test]
fn a_down_sampling_block_runs_several_times_a_tick_or_once_every_period() {
    // `N D < 64`: the canvas runs `64 / (N D)` times a tick over the tick's `R = 64 / D` decimated samples, with no
    // latency. `N D > 64`: it runs once every `N D / 64` ticks over its `N`-word ring, the input heard `N D - 64` parent
    // samples late (Pd's latency, measured in libpd). Either way the outlet repeats each inner sample `D` times (`hold`,
    // no method) or follows it by `D - 1` zeros (`pad`).
    for mode in MODES {
        for (block, d, lat) in [
            ("block~ 16 1 0.5", 2, 0),
            ("block~ 8 1 0.25", 4, 0),
            ("block~ 1 1 0.5", 2, 0),
            ("block~ 64 1 0.5", 2, 64),
            ("block~ 128 1 0.5", 2, 192),
            ("block~ 256 1 0.5", 2, 448),
            ("block~ 64 1 0.25", 4, 192),
        ] {
            let (l, r) = render(&step(block, "0.5"), mode, 640);
            for (s, v) in l.iter().enumerate() {
                let want = if s < lat { 0.0 } else { 0.5 };
                assert_eq!(*v, want, "{mode:?} {block} sample {s}");
            }
            assert_eq!(l, r);
            for method in ["hold", "pad", ""] {
                let (l, _) = render(&counter_out(block, method), mode, 640);
                for (s, v) in l.iter().enumerate() {
                    let want = if s < lat {
                        0.0
                    } else if method == "pad" && (s - lat) % d != 0 {
                        0.0
                    } else {
                        ((s - lat) / d * d + 1) as f32
                    };
                    assert_eq!(*v, want, "{mode:?} {block} {method} sample {s}");
                }
            }
        }
    }
}

#[test]
fn the_resampling_shapes_not_built_keep_their_refusals() {
    for mode in MODES {
        for (block, cause) in [
            ("block~ 192 1 0.5", "resamples down"),
            ("block~ 8 2 0.25", "resamples down"),
            (
                "block~ 64 1 0.3",
                "resamples down by 3, a factor that is not a power of two",
            ),
            ("block~ 64 1 0.0078125", "resamples down"),
            ("block~ 128 2 0.5", "resamples down"),
            ("block~ 256 2 2", "resamples with an overlap above 1"),
            ("block~ 192 1 3", "not a power of two"),
            ("block~ 128 1 2.5", "not a power of two"),
            ("block~ 128 1 2 64", "offset"),
            (
                "block~ 192 1 2",
                "only at a block size that is a power of two",
            ),
            (
                "block~ 192 1 4",
                "only at a block size that is a power of two",
            ),
        ] {
            let e = refusal(&step(block, "0.5"), mode);
            assert_named(&e, cause);
            assert!(e.contains("resamples") || cause == "offset", "{block}: {e}");
        }
        // A block below one tick keeps the block-size refusal when it resamples (it is no canvas below one tick then).
        let e = refusal(&step("block~ 32 1 2", "0.5"), mode);
        assert_named(
            &e,
            "`block~ 32` is not built: a reblocked canvas is lowered only at a block size",
        );
        // A `switch~` keeps its refusal of every resampling.
        let e = refusal(&step("switch~ 128 1 2", "0.5"), mode);
        assert!(e.contains(SWITCH_ARGS_REFUSAL), "{mode:?}: {e}");
        // A `line~` counts its ramp at a rate that takes the overlap alone: refused by name in a resampling canvas.
        let line = text(
            "#X obj 10 10 sig~ 1;\n",
            "#X obj 10 10 inlet~;\n#X obj 10 40 line~;\n#X obj 10 70 outlet~;\n#X obj 100 10 block~ 128 1 2;\n\
             #X obj 10 55 +~;\n#X connect 0 0 4 0;\n#X connect 1 0 4 1;\n#X connect 4 0 2 0;\n",
            "#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        );
        assert_named(
            &refusal(&line, mode),
            &format!(
                "`line~` (node {}) inside a `block~` canvas that resamples",
                SUB_BASE + 1
            ),
        );
        lower(&line.replace("block~ 128 1 2", "block~ 128"), mode).expect("builds");
        assert_named(
            &refusal(&line.replace("block~ 128 1 2", "block~ 32 1 0.5"), mode),
            "inside a `block~` canvas that resamples",
        );
        // A down-sampling canvas below one tick refuses the classes that keep a window of a block, at one run a tick
        // and at several; from one tick up a transform there lowers.
        for (n, block) in [(32, "block~ 32 1 0.5"), (16, "block~ 16 1 0.5")] {
            for class in ["rfft~", "tabreceive~ t"] {
                let win = text(
                    "#X obj 10 10 sig~ 1;\n",
                    &format!(
                        "#X obj 10 10 inlet~;\n#X obj 10 40 {};\n#X obj 10 70 outlet~;\n#X obj 100 10 {};\n\
                         #X connect 1 0 2 0;\n",
                        class, block
                    ),
                    "#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
                );
                assert_named(
                    &refusal(&win, mode),
                    &format!(
                        "(node {}) inside a `block~` canvas that resamples down to a block length of {}",
                        SUB_BASE + 1,
                        n
                    ),
                );
                if class == "rfft~" {
                    lower(&win.replace(block, "block~ 64 1 0.5"), mode).expect("builds");
                }
            }
        }
    }
}
