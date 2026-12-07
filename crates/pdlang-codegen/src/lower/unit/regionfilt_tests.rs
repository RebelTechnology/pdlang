//! The per-sample filters inside a reblocked canvas (`unit/region.rs` `REGION_FILTERS`), in both pd modes: each lowers
//! in a `block~ 256` canvas and in canvases of overlap 2 and 4; a filter whose coefficient Pd takes from the canvas's
//! rate takes it at `O` times the patch's rate; and a filter's block-end `PD_BIGORSMALL` flush falls after the run's
//! last sample, once per `N` samples. The rows against libpd are the compliance suite's `tests/cases/regfilt.mk`.
use super::super::super::*;
use super::REGION_FILTERS;
use inkwell::targets::{InitializationConfig, Target};
use inkwell::OptimizationLevel;
use pdlang_front::pdparse::CompatMode;

const MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// `sig~ INPUT -> pd r -> dac~` (both channels), the sub-patch `pd r` holding `inlet~ -> BOX -> outlet~` and
/// `block~ BLOCK`.
fn text(input: &str, boxtext: &str, block: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 12;\n#X obj 10 10 sig~ {};\n#N canvas 0 0 450 300 r 0;\n#X obj 10 10 inlet~;\n\
         #X obj 10 40 {};\n#X obj 10 70 outlet~;\n#X obj 100 10 {};\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X restore 10 50 pd r;\n#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 1 0 2 1;\n",
        input, boxtext, block
    )
}

/// The box text of each filter class, with creation arguments.
fn boxtext(class: &str) -> String {
    let args = match class {
        "lop~" | "hip~" => "500",
        "bp~" => "1000 5",
        "vcf~" => "4",
        "slop~" => "1000 0.1 2000 0.1 500",
        "rpole~" | "rzero~" | "rzero_rev~" => "0.5",
        "cpole~" | "czero~" | "czero_rev~" => "0.5 0.1",
        "biquad~" => "1.5 -0.7 0.2 0.1 0.05",
        _ => "",
    };
    format!("{} {}", class, args).trim_end().to_string()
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

/// JIT the ctx module and render `n` frames in one call: the left channel.
fn render_left(text: &str, mode: CompatMode, n: usize) -> Vec<f32> {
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

#[test]
fn every_region_filter_lowers_in_a_reblocked_canvas() {
    for mode in MODES {
        for class in REGION_FILTERS {
            let t = text("0.5", &boxtext(class), "block~ 256");
            lower(&t, mode).unwrap_or_else(|e| panic!("{mode:?} {class}: {e}"));
        }
    }
}

#[test]
fn every_region_filter_lowers_at_overlap_two_and_four() {
    for mode in MODES {
        for block in ["block~ 256 2", "block~ 512 4"] {
            for class in REGION_FILTERS {
                let t = text("0.5", &boxtext(class), block);
                lower(&t, mode).unwrap_or_else(|e| panic!("{mode:?} {block} {class}: {e}"));
            }
        }
    }
}

/// Pd's `lop~ HZ` coefficient at the rate `sr`: `x_conversion = (2 * 3.14159) / s_sr` taken to f32 (`siglop_dsp`), then
/// `coef = hz * x_conversion` clamped to [0, 1] (`siglop_perf_scalar`, `src/d_filter.c`).
#[allow(clippy::approx_constant)] // Pd's own literal, not PI.
fn pd_lop_coef_at(hz: f32, sr: f32) -> f32 {
    let conv = ((2.0 * 3.14159) / sr as f64) as f32;
    (hz * conv).clamp(0.0, 1.0)
}

#[test]
fn a_rate_filters_coefficient_takes_the_canvas_rate() {
    // `lop~ 500` in a `block~ 256 2` canvas against its recursion written with rate-free boxes, `*~ c -> rpole~ 1-c`
    // (Pd's `last = coef * in + feedback * last`), with `c` Pd's coefficient at twice the patch's 48 kHz: the two
    // match; with `c` at 48 kHz they do not.
    for mode in MODES {
        let got = render_left(&text("0.5", "lop~ 500", "block~ 256 2"), mode, 4096);
        let model = |sr: f32| {
            let c = pd_lop_coef_at(500.0, sr);
            // Box 4 of the sub-patch, `rpole~`, between box 1 (`*~ c`) and the `outlet~`.
            let t = text("0.5", &format!("*~ {:e}", c), "block~ 256 2").replace(
                "#X connect 1 0 2 0;\n#X restore",
                &format!(
                    "#X obj 10 55 rpole~ {:e};\n#X connect 1 0 4 0;\n#X connect 4 0 2 0;\n#X restore",
                    1.0 - c
                ),
            );
            render_left(&t, mode, 4096)
        };
        let at = |want: &[f32]| {
            got.iter()
                .zip(want)
                .map(|(a, b)| (a - b).abs())
                .fold(0f32, f32::max)
        };
        let canvas = at(&model(96000.0));
        let patch = at(&model(48000.0));
        assert!(got.iter().any(|v| *v > 0.1), "{mode:?}: silent");
        assert!(
            canvas < 1e-6,
            "{mode:?}: off Pd's coefficient at 96 kHz by {canvas:e}"
        );
        assert!(patch > 1e-3, "{mode:?}: as at 48 kHz (max diff {patch:e})");
    }
}

#[test]
fn a_filters_block_end_flush_falls_after_the_runs_last_sample() {
    // `rpole~ 1` sums its input: fed 1e-30 a sample its state stays below 2^-63, which Pd's `PD_BIGORSMALL` flushes to
    // 0 at the end of each block of the canvas. In `block~ 256` the sum climbs to 256e-30 before each flush; a flush
    // every 64 samples would hold it to 64e-30.
    for mode in MODES {
        let t = text("1e-30", "rpole~ 1", "block~ 256");
        let l = render_left(&t, mode, 4096);
        let top = l.iter().copied().fold(0f32, f32::max);
        assert!(
            (top / 256e-30 - 1.0).abs() < 1e-3,
            "{mode:?}: the peak is {top:e}, want 256e-30"
        );
        // After the first full window each run's output is the ramp 1e-30 .. 256e-30, restarting every 256 samples.
        let restarts = l[1024..].windows(2).filter(|w| w[1] < w[0] * 0.5).count();
        assert_eq!(restarts, (4096 - 1024) / 256 - 1, "{mode:?}");
    }
}

#[test]
fn a_float_into_a_region_filter_builds_only_through_a_coefficient_cell() {
    // A host float into a region filter's inlet 1: a `lop~`'s scalar cutoff, a `hip~` / `bp~`'s `ft1` and `rpole~` /
    // `rzero~`'s coefficient build (the region's run reads the queue's coefficient cells, or the value cell of the
    // message-driven `sig~` in front of the coefficient inlet); `rzero_rev~`'s coefficient inlet is not built in a
    // region, so the region's message text stands.
    for mode in MODES {
        for class in ["lop~", "hip~", "bp~", "rpole~", "rzero~", "rzero_rev~"] {
            let t = text("0.5", &boxtext(class), "block~ 128").replace(
                "#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X restore",
                "#X obj 200 10 r fq;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 4 0 1 1;\n#X restore",
            );
            if class != "rzero_rev~" {
                assert_eq!(lower(&t, mode).err(), None, "{class}");
                continue;
            }
            let e = lower(&t, mode).expect_err("refused");
            assert!(e.contains("`block~` (node"), "{class}: {e}");
            assert!(
                e.contains(&format!("a float or message into `{}` (node", class)),
                "{class}: {e}"
            );
        }
    }
}
