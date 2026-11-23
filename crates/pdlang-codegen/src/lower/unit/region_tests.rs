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
        for class in ["lop~ 100", "bang~", "print~ x", "tabsend~ t", "fft~"] {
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
