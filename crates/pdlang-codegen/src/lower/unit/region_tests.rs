//! A reblocked canvas (`block~ N [overlap]` in a sub-patch, `lower/unit/region.rs`): what it renders (Pd's `N - 64` delay,
//! the overlap-add, state advancing `N` samples a run) and what it refuses, each refusal by a text naming `block~` and
//! the cause, in both pd modes. The gated probes against libpd are `harness/testdata/blockunit-cycle277/`.
use super::super::switch::{BLOCK_REBLOCK_REFUSAL, SWITCH_ARGS_REFUSAL, SWITCH_TWO_REFUSAL};
use super::super::*;
use inkwell::targets::{InitializationConfig, Target};
use inkwell::OptimizationLevel;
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

fn lower(text: &str, mode: CompatMode) -> Result<(), String> {
    let ctx = Context::create();
    build_ctx_module_from_graph_seeded(&ctx, "t", &parsed(text, mode), None).map(|m| {
        m.verify().expect("verifies");
    })
}

fn refusal(text: &str, mode: CompatMode) -> String {
    lower(text, mode).expect_err("refused")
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
    type ProcFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.unwrap();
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
fn a_region_is_called_in_ticks_only() {
    // The cut tick of every block unit: a call whose length is not a multiple of 64 writes nothing.
    for mode in MODES {
        let (l, _) = render(&step("block~ 128", "1"), mode, 100);
        assert!(l.iter().all(|v| v.is_nan()), "{:?}", mode);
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
        for n in ["block~ 32", "block~ 100", "block~ 96", "block~ 63"] {
            assert_named(&refusal(&step(n, "0.5"), mode), "multiple of 64");
        }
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

#[test]
fn a_rate_dependent_object_in_an_overlapped_region_is_refused() {
    // Pd runs the canvas at overlap times the parent's sample rate: an `osc~` / `phasor~` inside would step at `1 / O`
    // of the frequency it has here. Overlap 1 and an overlapped canvas without them lower.
    for mode in MODES {
        for class in ["osc~ 330", "phasor~ 330"] {
            for block in ["block~ 256 2", "block~ 512 4"] {
                let inner = format!(
                    "#X obj 10 10 {};\n#X obj 10 40 *~ 0.5;\n#X obj 10 70 outlet~;\n#X obj 100 10 {};\n\
                     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
                    class, block
                );
                let t = text("", &inner, "#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n");
                let e = refusal(&t, mode);
                assert_named(&e, "overlap above 1");
                assert!(e.contains(class.split(' ').next().unwrap()), "{}", e);
                assert!(
                    lower(&t.replace(block, "block~ 256"), mode).is_ok(),
                    "{:?} {}",
                    mode,
                    class
                );
            }
        }
        assert!(
            lower(&step("block~ 256 2", "0.5"), mode).is_ok(),
            "{:?}",
            mode
        );
    }
}

#[test]
fn resampling_and_an_offset_are_refused() {
    for mode in MODES {
        assert_named(&refusal(&step("block~ 256 1 2", "0.5"), mode), "resamples");
        assert_named(
            &refusal(&step("block~ 256 1 0.5", "0.5"), mode),
            "resamples",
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
        for class in ["lop~ 100", "bang~", "print~ x", "tabsend~ t", "framp~"] {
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
fn a_reblocking_switch_keeps_its_refusal() {
    let t = step("switch~ 256", "0.5");
    for mode in MODES {
        let e = refusal(&t, mode);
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
                    "#X obj 10 10 inlet~;\n#X obj 10 40 {};\n#X obj 10 70 outlet~;\n#X obj 100 10 block~ 32;\n\
                     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
                    class
                ),
                "#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            );
            let e = refusal(&t, mode);
            assert!(e.contains("`block~ 32` is not built"), "{}", e);
        }
    }
}

#[test]
fn a_float_or_message_into_a_transform_in_a_region_is_refused() {
    for mode in MODES {
        let t = text(
            "#X obj 10 10 sig~ 1;\n",
            "#X obj 10 10 inlet~;\n#X obj 10 40 rfft~;\n#X msg 60 10 1;\n#X obj 10 70 outlet~;\n\
             #X obj 100 10 block~ 256;\n#X connect 0 0 1 0;\n#X connect 2 0 1 0;\n#X connect 1 0 3 0;\n",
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
