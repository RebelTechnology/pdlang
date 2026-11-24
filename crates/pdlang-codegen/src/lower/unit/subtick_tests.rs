//! A canvas whose `block~ N` is below one tick (`unit/region.rs` `sub_tick_n`): Pd runs it `64 / N` times a tick with no
//! latency, so it lowers as a plain sub-patch, and its delay lines (`delwrite~` / `vd~`) take the block length `N`:
//! a `vd~` sorted before its `delwrite~` reads at least `N + 1` samples back (`docs/DESIGN-block-unit.md` "BT5b4d"). Each
//! shape that stays refused names the `block~` and the cause, in both pd modes. The gated probes against libpd are
//! `harness/testdata/bandlimited-cycle284/probes/p293*` and `p294*`.
use super::super::*;
use inkwell::targets::{InitializationConfig, Target};
use inkwell::OptimizationLevel;
use pdlang_front::pdparse::{CompatMode, SUB_BASE};

const MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// Root boxes `before`, then `pd r` of `inner`, then `after` (a box `i` of a list is node `i`; `pd r` follows `before`).
fn text(before: &str, inner: &str, after: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 12;\n{}#N canvas 0 0 450 300 r 0;\n{}#X restore 10 50 pd r;\n{}",
        before, inner, after
    )
}

/// `phasor~ 0.5` (a ramp of 1 / 96000 a frame at 48 kHz) into `pd r`, whose output is the left channel, the ramp itself the
/// right one: node 0 the ramp, 1 `pd r`, 2 `dac~`.
const RAMP_TOP: &str = "#X obj 10 10 phasor~ 0.5;\n";
const RAMP_OUT: &str =
    "#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 0 0 2 1;\n";

/// The delay line of the probes, `ms` a constant `sig~` into the `vd~`: inner nodes 0 `inlet~`, 1 `outlet~`, 2 `block~`,
/// 3 `sig~ ms`, 4 `delwrite~ d 100`, 5 `vd~ d` (created last, so Pd sorts it before the writer).
fn delay_canvas(block: &str, ms: &str) -> String {
    text(
        RAMP_TOP,
        &format!(
            "#X obj 10 10 inlet~;\n#X obj 10 40 outlet~;\n#X obj 100 10 {};\n#X obj 100 40 sig~ {};\n\
             #X obj 10 70 delwrite~ d 100;\n#X obj 100 70 vd~ d;\n\
             #X connect 0 0 4 0;\n#X connect 3 0 5 0;\n#X connect 5 0 1 0;\n",
            block, ms
        ),
        RAMP_OUT,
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
    let mut buf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
    let cp = buf.as_mut_ptr() as *mut u8;
    unsafe { init.call(cp, 48000.0) };
    let mut out = vec![f32::from_bits(0x7fc0_1234); 2 * n];
    unsafe { proc_.call(cp, out.as_mut_ptr(), n as i32) };
    (out[..n].to_vec(), out[n..].to_vec())
}

/// The lag, in samples, of the left channel behind the ramp on the right at frame `at`.
fn lag(text: &str, mode: CompatMode, at: usize) -> f32 {
    let (l, r) = render(text, mode, at + 8);
    (r[at] - l[at]) * 96000.0
}

#[test]
fn a_canvas_below_one_tick_lowers() {
    for mode in MODES {
        for n in [1, 2, 4, 8, 16, 32] {
            lower(&delay_canvas(&format!("block~ {}", n), "3"), mode)
                .unwrap_or_else(|e| panic!("{:?} block~ {}: {}", mode, n, e));
        }
    }
}

#[test]
fn a_vd_before_its_writer_reads_at_least_n_plus_one_samples_back() {
    // Measured on libpd (`docs/DESIGN-block-unit.md` "BT5b4d"): a `vd~` sorted before its `delwrite~` has the lag
    // `max(delay, N + 1)`; the delay of 0.5 ms is 24 samples at 48 kHz.
    for mode in MODES {
        for n in [1usize, 2, 4, 8, 16, 32, 64] {
            for (ms, d) in [("0", 0.0f32), ("0.5", 24.0), ("2", 96.0)] {
                let block = if n == 64 {
                    "block~ 64".to_string()
                } else {
                    format!("block~ {}", n)
                };
                let got = lag(&delay_canvas(&block, ms), mode, 3000);
                let want = d.max(n as f32 + 1.0);
                assert!(
                    (got - want).abs() < 0.02,
                    "{:?} block~ {} {} ms: lag {} want {}",
                    mode,
                    n,
                    ms,
                    got,
                    want
                );
            }
        }
    }
}

#[test]
fn a_canvas_below_one_tick_adds_no_latency() {
    // `inlet~ -> *~ 0.5 -> outlet~` under `block~ N`: the left channel is half the ramp from frame 0 (a region of 64 or more
    // delays the output by `N - 64`).
    for mode in MODES {
        for n in [1, 2, 4, 8, 16, 32] {
            let t = text(
                RAMP_TOP,
                &format!(
                    "#X obj 10 10 inlet~;\n#X obj 10 40 *~ 0.5;\n#X obj 10 70 outlet~;\n#X obj 100 10 block~ {};\n\
                     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
                    n
                ),
                RAMP_OUT,
            );
            let (l, r) = render(&t, mode, 256);
            for i in 0..256 {
                assert_eq!(l[i], r[i] * 0.5, "{:?} block~ {} frame {}", mode, n, i);
            }
        }
    }
}

fn assert_named(e: &str, cause: &str) {
    assert!(
        e.contains(&format!("`block~` (node {})", SUB_BASE + 2)),
        "box not named: {}",
        e
    );
    assert!(e.contains(cause), "cause `{}` not in: {}", cause, e);
}

#[test]
fn a_class_that_reads_the_block_length_is_refused() {
    // Pd's code of these objects reads the block length (`line~`'s ramp step, a transform, `tabsend~`'s copy, `env~`'s window).
    for mode in MODES {
        for class in [
            "line~",
            "env~",
            "tabsend~ t",
            "tabreceive~ t",
            "rfft~",
            "dac~",
        ] {
            let t = text(
                RAMP_TOP,
                &format!(
                    "#X obj 10 10 inlet~;\n#X obj 10 40 outlet~;\n#X obj 100 10 block~ 8;\n#X obj 10 70 {};\n\
                     #X connect 0 0 1 0;\n#X connect 0 0 3 0;\n",
                    class
                ),
                RAMP_OUT,
            );
            assert_named(&refusal(&t, mode), "reads the block length");
        }
    }
}

#[test]
fn a_signal_object_in_a_sub_patch_of_the_canvas_is_refused() {
    for mode in MODES {
        let t = format!(
            "#N canvas 0 0 450 300 12;\n{}#N canvas 0 0 450 300 r 0;\n#X obj 10 10 inlet~;\n#X obj 10 40 outlet~;\n\
             #X obj 100 10 block~ 8;\n#N canvas 0 0 450 300 q 0;\n#X obj 10 10 inlet~;\n#X obj 10 40 *~ 2;\n\
             #X obj 10 70 outlet~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X restore 10 70 pd q;\n\
             #X connect 0 0 3 0;\n#X connect 3 0 1 0;\n#X restore 10 50 pd r;\n{}",
            RAMP_TOP, RAMP_OUT
        );
        let e = refusal(&t, mode);
        assert!(
            e.contains("`block~` (node 1048578)")
                && e.contains("sub-patch of a canvas below one tick"),
            "{}",
            e
        );
    }
}

#[test]
fn two_blocks_in_one_canvas_are_refused() {
    for mode in MODES {
        let t = text(
            RAMP_TOP,
            "#X obj 10 10 inlet~;\n#X obj 10 40 outlet~;\n#X obj 100 10 block~ 8;\n#X obj 100 40 block~ 4;\n\
             #X connect 0 0 1 0;\n",
            RAMP_OUT,
        );
        let e = refusal(&t, mode);
        assert!(e.contains("conflicting block~"), "{}", e);
    }
}

#[test]
fn a_canvas_below_one_tick_inside_another_block_canvas_is_refused() {
    for mode in MODES {
        let t = format!(
            "#N canvas 0 0 450 300 12;\n{}#N canvas 0 0 450 300 o 0;\n#X obj 10 10 inlet~;\n#X obj 10 40 outlet~;\n\
             #X obj 100 10 block~ 128;\n#N canvas 0 0 450 300 r 0;\n#X obj 10 10 inlet~;\n#X obj 10 40 outlet~;\n\
             #X obj 100 10 block~ 8;\n#X connect 0 0 1 0;\n#X restore 10 70 pd r;\n#X connect 0 0 3 0;\n\
             #X connect 3 0 1 0;\n#X restore 10 50 pd o;\n{}",
            RAMP_TOP, RAMP_OUT
        );
        let e = refusal(&t, mode);
        assert!(
            // the outer region's own check or the inner canvas's, whichever Pd order the boxes are visited in
            e.contains("below one tick inside a canvas with its own `block~`")
                || e.contains("inside this reblocked `block~` canvas"),
            "{}",
            e
        );
    }
}

#[test]
fn a_message_into_the_block_is_refused() {
    for mode in MODES {
        let t = text(
            RAMP_TOP,
            "#X obj 10 10 inlet~;\n#X obj 10 40 outlet~;\n#X obj 100 10 block~ 8;\n#X msg 100 40 set 4;\n\
             #X connect 0 0 1 0;\n#X connect 3 0 2 0;\n",
            RAMP_OUT,
        );
        assert_named(&refusal(&t, mode), "a message into a `block~` is not built");
    }
}

#[test]
fn a_delay_line_the_canvas_shares_with_another_is_refused() {
    // Pd gives every box of one name the largest block among them (`sigdelwrite_check`), so a `vd~` outside the canvas
    // reading the canvas's line, or a `delread~` of it, is not built.
    for mode in MODES {
        for outside in ["vd~ d", "delread~ d 5", "delwrite~ d 10"] {
            let t = format!(
                "#N canvas 0 0 450 300 12;\n#X obj 10 10 phasor~ 0.5;\n#X obj 10 20 {};\n#N canvas 0 0 450 300 r 0;\n\
                 #X obj 10 10 inlet~;\n#X obj 10 40 outlet~;\n#X obj 100 10 block~ 8;\n#X obj 100 40 sig~ 3;\n\
                 #X obj 10 70 delwrite~ d 100;\n#X obj 100 70 vd~ d;\n#X connect 0 0 4 0;\n#X connect 3 0 5 0;\n\
                 #X connect 5 0 1 0;\n#X restore 10 50 pd r;\n#X obj 10 130 dac~;\n#X connect 0 0 2 0;\n\
                 #X connect 2 0 3 0;\n",
                outside
            );
            let e = refusal(&t, mode);
            assert!(
                e.contains("name one delay line") && e.contains("`block~ 8`"),
                "{}: {}",
                outside,
                e
            );
        }
    }
}

#[test]
fn a_delread_in_the_canvas_is_refused() {
    for mode in MODES {
        let t = text(
            RAMP_TOP,
            "#X obj 10 10 inlet~;\n#X obj 10 40 outlet~;\n#X obj 100 10 block~ 8;\n#X obj 10 70 delwrite~ d 100;\n\
             #X obj 100 70 delread~ d 5;\n#X connect 0 0 3 0;\n#X connect 4 0 1 0;\n",
            RAMP_OUT,
        );
        assert_named(&refusal(&t, mode), "`delread~` (node");
    }
}

#[test]
fn a_vd_without_a_writer_in_the_canvas_is_refused() {
    for mode in MODES {
        let t = text(
            RAMP_TOP,
            "#X obj 10 10 inlet~;\n#X obj 10 40 outlet~;\n#X obj 100 10 block~ 8;\n#X obj 100 40 sig~ 3;\n\
             #X obj 100 70 vd~ d;\n#X connect 3 0 4 0;\n#X connect 4 0 1 0;\n",
            RAMP_OUT,
        );
        assert_named(&refusal(&t, mode), "no `delwrite~` of the canvas writes");
    }
}

#[test]
fn a_vd_sorted_after_its_writer_is_refused() {
    // Pd sorts from the newest box: the `sig~` and the `vd~` it feeds are older than the `inlet~` that feeds the writer,
    // so the writer is reached first.
    for mode in MODES {
        let t = text(
            RAMP_TOP,
            "#X obj 100 40 sig~ 3;\n#X obj 100 70 vd~ d;\n#X obj 10 10 inlet~;\n#X obj 10 40 outlet~;\n\
             #X obj 100 10 block~ 8;\n#X obj 10 70 delwrite~ d 100;\n#X connect 2 0 5 0;\n#X connect 0 0 1 0;\n\
             #X connect 1 0 3 0;\n",
            RAMP_OUT,
        );
        let e = refusal(&t, mode);
        assert!(
            e.contains("vd~ (node 1048577)") && e.contains("Pd runs its delwrite~ `d` first"),
            "{}",
            e
        );
    }
}

#[test]
fn a_root_canvas_block_below_one_tick_is_refused() {
    for mode in MODES {
        let t = "#N canvas 0 0 450 300 12;\n#X obj 10 10 phasor~ 0.5;\n#X obj 10 40 block~ 8;\n#X obj 10 70 dac~;\n\
                 #X connect 0 0 2 0;\n";
        let e = refusal(t, mode);
        assert!(
            e.contains("`block~` (node 1)") && e.contains("reblocks its canvas"),
            "{}",
            e
        );
    }
}
