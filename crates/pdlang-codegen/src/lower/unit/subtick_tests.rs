//! A canvas whose `block~ N` is below one tick (`unit/region.rs` `sub_tick_n`): Pd runs it `64 / N` times a tick with no
//! latency, so it lowers as a plain sub-patch, and its delay lines (`delwrite~` / `vd~` / `delread~`) take the block
//! length `N`: a `vd~` sorted before its `delwrite~` reads at least `N + 1` samples back (`docs/DESIGN-block-unit.md`
//! "BT5b4d"), a `delread~` lags by Pd's `delsamps` at `x_n` = N ("BT5b16"); the per-sample `cos~` / `wrap~` / `samphold~`,
//! `clip~` and the raw filters render as in a canvas of one tick. Each shape that stays refused names the `block~` and the cause, in both pd modes.
//! The probes against libpd are `tests/cases/vanobj.mk`'s p293 / p294 rows and `tests/cases/subtick.mk`.
use super::super::*;
use super::unit_tests::{parsed, render_tree, render_tree_frames as render, tree_module};
use pdlang_front::diag::Diag;
use pdlang_front::ids::NodeId;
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

fn lower(text: &str, mode: CompatMode) -> Result<(), Diag> {
    let ctx = Context::create();
    tree_module(&ctx, text, mode).map(|m| {
        m.verify().expect("verifies");
    })
}

fn refusal(text: &str, mode: CompatMode) -> String {
    lower(text, mode).expect_err("refused").into_text()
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
    // Pd's code of these objects reads the block length (`tabreceive~`'s copy). A `tabsend~` is built through its
    // window (`unit/subtab.rs`), with the refusals of
    // `a_tabsend_below_one_tick_is_refused_where_its_canvas_runs_less_often`, a transform as a chunked unit
    // (`unit/subfft_tests.rs`), a `line~` steps once a run (`a_line_below_one_tick_steps_once_a_run`), and an `env~`
    // runs Pd's perform over each run (`unit/subenv_tests.rs`).
    for mode in MODES {
        for class in ["tabreceive~ t", "dac~"] {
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
fn a_line_below_one_tick_steps_once_a_run() {
    // `[1 2(` at load through an `inlet` into `line~ -> outlet~` under `block~ N`: Pd counts the 2 ms in runs of `N`
    // samples (`x_dspticktomsec = sr / (1000 N)`, `src/d_ctl.c`) and steps the ramp once a run, `PdLine::sample_of`
    // over `N` samples. The `line~` builds on the queue, its block the canvas's (`control::line_block`).
    use pdlang_control::control::{line_block, LineBlock, PdLine};
    for mode in MODES {
        for n in [1u32, 2, 4, 8, 16, 32] {
            let t = text(
                "#X obj 10 10 loadbang;\n#X msg 10 30 1 2;\n",
                &format!(
                    "#X obj 10 10 inlet;\n#X obj 10 40 outlet~;\n#X obj 100 10 block~ {};\n#X obj 10 70 line~;\n\
                     #X connect 0 0 3 0;\n#X connect 3 0 1 0;\n",
                    n
                ),
                "#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
            );
            let b = LineBlock { n, overlap: 1 };
            assert_eq!(
                line_block(&parsed(&t, mode), NodeId::new(SUB_BASE + 3)),
                Some(b)
            );
            let (l, _) = render(&t, mode, 256);
            let mut m = PdLine::default();
            m.msg_at(1.0, Some(2.0), 48000.0, b);
            for (i, got) in l.iter().enumerate() {
                let want = m.sample_of(i as u32 % n, n);
                assert_eq!(
                    got.to_bits(),
                    want.to_bits(),
                    "{:?} block~ {} frame {}: {} want {}",
                    mode,
                    n,
                    i,
                    got,
                    want
                );
            }
            assert_eq!(l[255], 1.0, "{:?} block~ {}: the ramp ends at 1", mode, n);
        }
    }
}

#[test]
fn a_filter_below_one_tick_flushes_after_each_run() {
    // `sig~ 1e-30` into `rpole~ 1` (and `cpole~ 1 0`) under `block~ N`: the state sums the input, a value Pd's
    // `PD_BIGORSMALL` flushes to 0 after each perform over `N` samples, so the output at a run's sample `s` is the sum of
    // `s + 1` inputs.
    for mode in MODES {
        for class in ["rpole~ 1", "cpole~ 1 0"] {
            for n in [1usize, 4, 16, 32] {
                let t = text(
                    "#X obj 10 10 sig~ 1e-30;\n",
                    &format!(
                        "#X obj 10 10 inlet~;\n#X obj 10 40 outlet~;\n#X obj 100 10 block~ {};\n#X obj 10 70 {};\n\
                         #X connect 0 0 3 0;\n#X connect 3 0 1 0;\n",
                        n, class
                    ),
                    RAMP_OUT,
                );
                let (l, _) = render(&t, mode, 192);
                let x = 1e-30f32;
                let mut last = 0f32;
                for (i, got) in l.iter().enumerate() {
                    last += x;
                    assert_eq!(
                        got.to_bits(),
                        last.to_bits(),
                        "{:?} {} block~ {} frame {}",
                        mode,
                        class,
                        n,
                        i
                    );
                    if (i + 1) % n == 0 {
                        last = 0.0;
                    }
                }
            }
        }
    }
}

#[test]
fn a_tabsend_below_one_tick_is_refused_where_its_canvas_runs_less_often() {
    // The canvas's own check takes a `tabsend~` of a canvas run at every run of its owner, and refuses one in a
    // `block~ 32` canvas inside a `block~ 16` one (Pd runs it once every second run of its owner, so its last run is
    // not the tick's), or beside a delay line (the window cuts the tick).
    let nested = "#N canvas 0 0 450 300 12;\n#N canvas 0 0 450 300 (subpatch) 0;\n#X array t 32 float 0;\n\
                  #X restore 0 0 graph;\n#X obj 10 10 osc~ 100;\n#N canvas 0 0 450 300 a 0;\n#X obj 10 10 inlet~;\n\
                  #N canvas 0 0 450 300 b 0;\n#X obj 10 10 inlet~;\n#X obj 10 40 tabsend~ t;\n#X obj 100 10 BLOCK;\n\
                  #X connect 0 0 1 0;\n#X restore 10 40 pd b;\n#X obj 100 10 block~ 16;\n#X connect 0 0 1 0;\n\
                  #X restore 10 40 pd a;\n#X connect 1 0 2 0;\n";
    let beside = "#N canvas 0 0 450 300 12;\n#N canvas 0 0 450 300 (subpatch) 0;\n#X array t 32 float 0;\n\
                  #X restore 0 0 graph;\n#X obj 10 10 osc~ 100;\n#N canvas 0 0 450 300 a 0;\n#X obj 10 10 inlet~;\n\
                  #X obj 10 40 tabsend~ t;\n#X obj 100 10 block~ 16;\n#X obj 10 70 delwrite~ d 10;\n\
                  #X connect 0 0 1 0;\n#X connect 0 0 3 0;\n#X restore 10 40 pd a;\n#X connect 1 0 2 0;\n";
    let checked = |t: &str, mode| -> Vec<Result<(), Diag>> {
        let p = parsed(t, mode);
        p.nodes
            .iter()
            .filter(|b| b.name == "block~")
            .map(|b| super::region::check_sub_tick(&p, b))
            .collect()
    };
    for mode in MODES {
        assert!(
            checked(&nested.replace("BLOCK", "block~ 8"), mode)
                .iter()
                .all(Result::is_ok),
            "{:?}",
            mode
        );
        let e: Vec<String> = checked(&nested.replace("BLOCK", "block~ 32"), mode)
            .into_iter()
            .filter_map(Result::err)
            .map(Diag::into_text)
            .collect();
        assert!(
            e.iter()
                .any(|e| e.contains("holds `tabsend~`") && e.contains("reads the block length")),
            "{:?}: {:?}",
            mode,
            e
        );
        let e: Vec<String> = checked(beside, mode)
            .into_iter()
            .filter_map(Result::err)
            .map(Diag::into_text)
            .collect();
        assert!(
            e.iter()
                .any(|e| e.contains("`delwrite~`") && e.contains("beside `tabsend~`")),
            "{:?}: {:?}",
            mode,
            e
        );
    }
}

/// The delay line of [`delay_canvas`] (`sig~ ms` into a `vd~ d` created after its `delwrite~ d 100`) as the canvas `pd q`
/// whose `inlet~` feeds the writer and whose `outlet~` the reader, with `head` (e.g. a `block~`) first in it.
fn delay_sub(name: &str, head: &str, ms: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 {} 0;\n#X obj 10 10 inlet~;\n#X obj 10 40 outlet~;\n#X obj 100 10 {};\n\
         #X obj 100 40 sig~ {};\n#X obj 10 70 delwrite~ d 100;\n#X obj 100 70 vd~ d;\n#X connect 0 0 4 0;\n\
         #X connect 3 0 5 0;\n#X connect 5 0 1 0;\n#X restore 10 70 pd {};\n",
        name, head, ms, name
    )
}

/// `pd r` holding `block` and the sub-patch `sub` (a `#N canvas` ... `#X restore` block whose box is node 3, its first
/// port wired from `pd r`'s `inlet~` and to its `outlet~`).
fn nested(block: &str, sub: &str) -> String {
    text(
        RAMP_TOP,
        &format!(
            "#X obj 10 10 inlet~;\n#X obj 10 40 outlet~;\n#X obj 100 10 {};\n{}#X connect 0 0 3 0;\n#X connect 3 0 1 0;\n",
            block, sub
        ),
        RAMP_OUT,
    )
}

#[test]
fn a_sub_patch_of_the_canvas_renders_as_the_flat_canvas() {
    // Pd gives a sub-patch without `block~` its owner's block length: the delay line in `[pd q]` (one level down, and
    // two through a plain `[pd p]`) lags as one in the canvas itself, `N + 1` samples for a `vd~` sorted first.
    for mode in MODES {
        for n in [1usize, 8, 32] {
            let block = format!("block~ {}", n);
            let flat = render(&delay_canvas(&block, "0"), mode, 512);
            let one = nested(&block, &delay_sub("q", "f", "0"));
            let two_inner = delay_sub("q", "f", "0");
            let two = nested(
                &block,
                &format!(
                    "#N canvas 0 0 450 300 p 0;\n#X obj 10 10 inlet~;\n#X obj 10 40 outlet~;\n#X obj 100 10 f;\n{}\
                     #X connect 0 0 3 0;\n#X connect 3 0 1 0;\n#X restore 10 70 pd p;\n",
                    two_inner
                ),
            );
            for (what, t) in [("one level", &one), ("two levels", &two)] {
                let got = render(t, mode, 512);
                assert_eq!(got, flat, "{:?} block~ {} {}", mode, n, what);
                let l = lag(t, mode, 3000);
                assert!(
                    (l - (n as f32 + 1.0)).abs() < 0.02,
                    "{:?} block~ {} {}: lag {}",
                    mode,
                    n,
                    what,
                    l
                );
            }
        }
    }
}

#[test]
fn a_canvas_below_one_tick_inside_a_larger_one_runs_at_its_own_block() {
    // `block~ M` in `block~ N`, M < N: Pd runs the inner canvas N / M times a run of the outer; its delay line takes M
    // (the `vd~` sorted first lags `M + 1`), as the same canvas directly under the root does.
    for mode in MODES {
        for (m, n) in [(8usize, 32usize), (16, 32), (1, 4), (8, 8)] {
            let t = nested(
                &format!("block~ {}", n),
                &delay_sub("q", &format!("block~ {}", m), "0"),
            );
            let direct = render(&delay_canvas(&format!("block~ {}", m), "0"), mode, 512);
            assert_eq!(render(&t, mode, 512), direct, "{:?} {} in {}", mode, m, n);
            let l = lag(&t, mode, 3000);
            assert!(
                (l - (m as f32 + 1.0)).abs() < 0.02,
                "{:?} {} in {}: lag {}",
                mode,
                m,
                n,
                l
            );
        }
    }
}

/// `[pd name]` holding `head` and its `inlet~` wired straight to its `outlet~`.
fn pass_sub(name: &str, head: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 {} 0;\n#X obj 10 10 inlet~;\n#X obj 10 40 outlet~;\n#X obj 100 10 {};\n\
         #X connect 0 0 1 0;\n#X restore 10 70 pd {};\n",
        name, head, name
    )
}

#[test]
fn a_larger_block_inside_a_canvas_below_one_tick_reads_its_inlet_late() {
    // `block~ M` inside `block~ N` with `N < M <= 64`: Pd runs the inner canvas once every `M / N` runs of the outer,
    // its `inlet~` `M - N` samples late and its `outlet~` on time, so a pass-through lags the ramp by `M - N`.
    for mode in MODES {
        for (n, m) in [(8usize, 16usize), (8, 64), (16, 32), (4, 8), (1, 32)] {
            let t = nested(
                &format!("block~ {}", n),
                &pass_sub("q", &format!("block~ {}", m)),
            );
            for at in [100, 300] {
                let l = lag(&t, mode, at);
                assert!(
                    (l - (m - n) as f32).abs() < 0.01,
                    "{:?} block~ {} in block~ {} at {}: lag {}",
                    mode,
                    m,
                    n,
                    at,
                    l
                );
            }
        }
    }
}

#[test]
fn a_larger_block_above_one_tick_inside_a_canvas_below_one_tick_reads_its_inlet_late() {
    // `block~ 128` inside `block~ 8` is a nested region: Pd runs it at the first run of its owner on every second tick,
    // after the owner's first 8 samples of that tick reached its `inlet~`, so a pass-through lags the ramp by `M - N`.
    for mode in MODES {
        let t = nested("block~ 8", &pass_sub("q", "block~ 128"));
        for at in [300, 1000, 1001] {
            let l = lag(&t, mode, at);
            assert!(
                (l - 120.0).abs() < 0.01,
                "{:?} block~ 128 in block~ 8 at {}: lag {}",
                mode,
                at,
                l
            );
        }
    }
}

#[test]
fn an_overlapping_block_inside_a_canvas_below_one_tick_adds_its_windows() {
    // `block~ 16 2` inside `block~ 8` (hop 8, the owner's block): Pd runs it at every run of its owner, its `inlet~`
    // window the newest 16 samples (8 samples late) and its `outlet~` the sum of two windows, so the counter
    // `[sig~ 1] -> [rpole~ 1]` (1, 2, 3, ... from sample 0) through a pass-through is `2 4 6 ...` from sample 8, as
    // libpd renders it.
    let inner = format!(
        "#X obj 10 10 inlet~;\n#X obj 10 40 outlet~;\n#X obj 100 10 block~ 8;\n{}#X connect 0 0 3 0;\n\
         #X connect 3 0 1 0;\n",
        pass_sub("q", "block~ 16 2")
    );
    let t = text(
        "#X obj 10 10 sig~ 1;\n#X obj 10 40 rpole~ 1;\n",
        &inner,
        "#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
         #X connect 2 0 3 1;\n",
    );
    for mode in MODES {
        let (l, r) = render(&t, mode, 600);
        let want: Vec<f32> = (0..600)
            .map(|k| if k < 8 { 0.0 } else { 2.0 * (k as f32 - 7.0) })
            .collect();
        assert_eq!(l, want, "{:?}", mode);
        assert_eq!(r, want, "{:?}", mode);
    }
}

#[test]
fn a_nested_region_beside_a_delay_line_or_in_a_lagged_canvas_is_refused() {
    // The nested region is a block unit, which cuts its owner's tick: a delay line beside it is refused as beside a
    // lagged `inlet~`. An owner that Pd runs less often than its own owner runs its pieces back to back, off the grid
    // of the tick's pieces the region's addressing counts.
    for mode in MODES {
        let t = text(
            RAMP_TOP,
            &format!(
                "#X obj 10 10 inlet~;\n#X obj 10 40 outlet~;\n#X obj 100 10 block~ 8;\n{}\
                 #X obj 10 100 delwrite~ d 100;\n#X obj 10 130 delread~ d 1;\n#X connect 0 0 3 0;\n\
                 #X connect 3 0 1 0;\n#X connect 0 0 4 0;\n#X connect 5 0 1 0;\n",
                pass_sub("q", "block~ 128")
            ),
            RAMP_OUT,
        );
        let e = refusal(&t, mode);
        assert!(
            e.contains(
                "is a delay line beside a `block~ 128` canvas inside a canvas of a smaller block (`block~ 8`): that \
                 canvas runs once every 16 runs of its owner as a block unit"
            ),
            "{:?}: {}",
            mode,
            e
        );
        let lagged = format!(
            "#N canvas 0 0 450 300 q 0;\n#X obj 10 10 inlet~;\n#X obj 10 40 outlet~;\n#X obj 100 10 block~ 8;\n{}\
             #X connect 0 0 3 0;\n#X connect 3 0 1 0;\n#X restore 10 70 pd q;\n",
            pass_sub("p", "block~ 128")
        );
        let e = refusal(&nested("block~ 4", &lagged), mode);
        assert!(
            e.contains(
                "is in a `block~ 128` canvas whose owner (`block~ 8`) is or is inside a `block~ 8` canvas that Pd runs \
                 once every 2 runs of its own owner (`block~ 4`)"
            ),
            "{:?}: {}",
            mode,
            e
        );
    }
}

#[test]
fn a_larger_block_inside_a_canvas_below_one_tick_is_refused() {
    // A block above 64 that is no power of two has no period of Pd's phase mask; a delay line beside a lagged `inlet~`
    // sits in a cut tick; a hop below the owner's block runs the canvas several times within one run of its owner.
    // Each names both block sizes; a `switch~` keeps the plain text.
    for mode in MODES {
        let e = refusal(&nested("block~ 8", &pass_sub("q", "block~ 192")), mode);
        assert!(
            e.contains(
                "`block~ 192` canvas inside a canvas below one tick (`block~ 8`): a block that is no power of two is not \
                 built there"
            ),
            "{:?}: {}",
            mode,
            e
        );
        let e = refusal(&nested("block~ 8", &pass_sub("q", "block~ 16 4")), mode);
        assert!(
            e.contains(
                "`block~ 16 4` canvas inside a canvas below one tick (`block~ 8`): its hop of 4 samples is below its \
                 owner's block, so Pd runs it 2 times within one run of its owner"
            ),
            "{:?}: {}",
            mode,
            e
        );
        for m in [16, 64] {
            let e = refusal(
                &nested("block~ 8", &delay_sub("q", &format!("block~ {}", m), "0")),
                mode,
            );
            assert!(
                e.contains(&format!(
                    "is a delay line beside a `block~ {}` canvas inside a canvas of a smaller block (`block~ 8`)",
                    m
                )),
                "{:?} {}: {}",
                mode,
                m,
                e
            );
        }
        // A `switch~` above its owner's block is a nested region, which a bang runs off its grid and a delay line may
        // not sit beside.
        for m in [16, 32, 64, 128] {
            let bang = counter_switch(&format!("switch~ {}", m), "5")
                .replace("#X msg 100 60 1;", "#X obj 100 60 t b;");
            let e = refusal(&nested("block~ 8", &bang), mode);
            assert!(
                e.contains(switch::SWITCH_BANG_REFUSAL),
                "{:?} {}: {}",
                mode,
                m,
                e
            );
            let e = refusal(
                &nested("block~ 8", &delay_sub("q", &format!("switch~ {}", m), "0")),
                mode,
            );
            assert!(
                e.contains(&format!(
                    "is a delay line beside a `switch~ {}` canvas inside a canvas of a smaller block (`block~ 8`)",
                    m
                )),
                "{:?} {}: {}",
                mode,
                m,
                e
            );
        }
        // A `line~` has no per-run step at a block of one tick or less there.
        for (m, cause) in [
            (
                32,
                "whose block or hop is below one tick is not built (its ramp's rate",
            ),
            (
                64,
                "inside a `switch~ 64` canvas in a canvas below one tick",
            ),
        ] {
            let line = counter_switch(&format!("switch~ {}", m), "5")
                .replace("#X obj 10 20 sig~ 1;", "#X obj 10 20 loadbang;")
                .replace("#X obj 10 30 rpole~ 1;", "#X obj 10 30 line~;");
            let e = refusal(&nested("block~ 8", &line), mode);
            assert!(e.contains(cause), "{:?} {}: {}", mode, m, e);
        }
    }
}

#[test]
fn a_switch_above_its_owners_block_reads_its_inlet_late() {
    // `switch~ M` in `block~ N`, M > N, on from load is `block~ M` there: a pass-through lags the ramp `M - N` samples,
    // `switch~ 64` too, whose arguments reblock nothing at the root.
    for mode in MODES {
        for (n, m) in [(8usize, 16usize), (8, 64), (32, 64), (16, 128)] {
            let q = format!(
                "#N canvas 0 0 450 300 q 0;\n#X obj 10 10 inlet~;\n#X obj 10 40 outlet~;\n#X obj 100 90 switch~ {};\n\
                 #X obj 100 10 loadbang;\n#X msg 100 60 1;\n#X connect 0 0 1 0;\n#X connect 3 0 4 0;\n\
                 #X connect 4 0 2 0;\n#X restore 10 70 pd q;\n",
                m
            );
            let t = nested(&format!("block~ {}", n), &q);
            for at in [300, 1000] {
                let l = lag(&t, mode, at);
                assert!(
                    (l - (m - n) as f32).abs() < 0.01,
                    "{:?} switch~ {} in block~ {} at {}: lag {}",
                    mode,
                    m,
                    n,
                    at,
                    l
                );
            }
        }
    }
}

#[test]
fn a_switch_above_its_owners_block_takes_pds_phase_when_it_turns_on() {
    // `switch~ 32` in `block~ 16`: Pd's phase counts the owner's runs modulo 2, an on sets it to the tick count modulo
    // 2. On at tick 1 it is 1, so the first run is the owner's second of the tick, sample 80, and adds its window at
    // the ring's word 0 while the owner reads word 16: each run's second half is heard first. On at tick 2 it is 0: the
    // counter from sample 128 in order. Tick 1 is `[del 2]` after load, tick 2 `[del 3]`.
    for mode in MODES {
        for (ms, start, turn) in [("2", 80usize, 16usize), ("3", 128, 0)] {
            let q =
                counter_switch("switch~ 32", ms).replace("#X msg 100 60 1;", "#X msg 100 60 0;");
            let (l, _) = render(&nested("block~ 16", &q), mode, 512);
            let want: Vec<f32> = (0..512usize)
                .map(|s| match s.checked_sub(start) {
                    None => 0.0,
                    Some(k) => (k / 32 * 32 + (k % 32 + turn) % 32 + 1) as f32,
                })
                .collect();
            assert_eq!(l, want, "{:?} on after {} ms", mode, ms);
        }
    }
}

#[test]
fn a_switch_above_its_owners_block_plays_its_last_run_out_when_off() {
    // On at tick 0, off at tick 1, on at tick 3 (phase 1): the counter in order for tick 0, whose two runs the tick's
    // four owner runs play out; zeros; then from sample 208 it goes on from 65, each run's halves swapped.
    for mode in MODES {
        let q = counter_switch("switch~ 32", "5");
        let (l, _) = render(&nested("block~ 16", &q), mode, 512);
        let want: Vec<f32> = (0..512usize)
            .map(|s| match s {
                0..=63 => s as f32 + 1.0,
                64..=207 => 0.0,
                _ => {
                    let k = s - 208;
                    (64 + k / 32 * 32 + (k % 32 + 16) % 32 + 1) as f32
                }
            })
            .collect();
        assert_eq!(l, want, "{:?}", mode);
    }
}

/// `[pd q]` holding `head` (a `switch~`), a counter `[sig~ 1] -> [rpole~ 1]` into its `outlet~`, and a loadbang that
/// turns the `switch~` on at tick 0, off at tick 1 (`[del 2]`) and on again at tick `back` (`[del MS]`).
fn counter_switch(head: &str, back_ms: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 q 0;\n#X obj 10 10 inlet~;\n#X obj 10 40 outlet~;\n#X obj 100 90 {};\n\
         #X obj 100 10 loadbang;\n#X msg 100 60 1;\n#X obj 150 40 del 2;\n#X msg 150 60 0;\n#X obj 200 40 del {};\n\
         #X msg 200 60 1;\n#X obj 10 20 sig~ 1;\n#X obj 10 30 rpole~ 1;\n#X connect 3 0 4 0;\n#X connect 4 0 2 0;\n\
         #X connect 3 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 2 0;\n#X connect 3 0 7 0;\n#X connect 7 0 8 0;\n\
         #X connect 8 0 2 0;\n#X connect 9 0 10 0;\n#X connect 10 0 1 0;\n#X restore 10 70 pd q;\n",
        head, back_ms
    )
}

#[test]
fn a_switch_canvas_inside_a_canvas_below_one_tick_freezes_while_off() {
    // A `switch~` with no block of its own, or one that divides its owner's, only skips its canvas's runs: no latency,
    // zeros at once while off, and the counter goes on from the value the last run on left (Pd's `block_prolog`).
    for mode in MODES {
        for head in ["switch~", "switch~ 16", "switch~ 4", "switch~ 0 1 1 0"] {
            let (l, _) = render(&nested("block~ 16", &counter_switch(head, "5")), mode, 512);
            let want: Vec<f32> = (0..512)
                .map(|k| match k {
                    0..=63 => k as f32 + 1.0,
                    64..=191 => 0.0,
                    _ => k as f32 - 127.0,
                })
                .collect();
            assert_eq!(l, want, "{:?} {}", mode, head);
        }
    }
}

#[test]
fn a_tabsend_in_a_switch_canvas_inside_a_canvas_below_one_tick_is_refused() {
    // Its table holds the last run of the tick while on and must keep it while off: refused also behind a hand-written
    // `*~ 1`, which reads as the identity box the window unit is made of.
    for mode in MODES {
        for (mul, wires) in [
            ("f", "#X connect 0 0 4 0;\n"),
            ("*~ 1", "#X connect 0 0 3 0;\n#X connect 3 0 4 0;\n"),
        ] {
            let q = format!(
                "#N canvas 0 0 450 300 q 0;\n#X obj 10 10 inlet~;\n#X obj 10 40 outlet~;\n#X obj 100 10 switch~;\n\
                 #X obj 50 30 {};\n#X obj 50 60 tabsend~ tb;\n#X connect 0 0 1 0;\n{}#X restore 10 70 pd q;\n",
                mul, wires
            );
            let t = format!(
                "{}#X obj 200 10 table tb 64;\n#X obj 200 40 tabreceive~ tb;\n#X connect 4 0 2 1;\n",
                nested("block~ 16", &q)
            );
            assert_named(
                &refusal(&t, mode),
                "`tabsend~` inside a `switch~` canvas below one tick is not built",
            );
        }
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

/// The ramp into `delwrite~ d 100` and a `delread~ d <ms>` to the outlet in a canvas of `block`. `writer_first`: the
/// reader is created before the `inlet~` that feeds the writer (inner node 0), so Pd, sorting from the newest box, runs
/// the writer first; else it is created last (inner node 4) and runs first.
fn delread_canvas(block: &str, ms: &str, writer_first: bool) -> String {
    let inner = if writer_first {
        format!(
            "#X obj 100 70 delread~ d {};\n#X obj 10 10 inlet~;\n#X obj 10 40 outlet~;\n#X obj 100 10 {};\n\
             #X obj 10 70 delwrite~ d 100;\n#X connect 1 0 4 0;\n#X connect 0 0 2 0;\n",
            ms, block
        )
    } else {
        format!(
            "#X obj 10 10 inlet~;\n#X obj 10 40 outlet~;\n#X obj 100 10 {};\n#X obj 10 70 delwrite~ d 100;\n\
             #X obj 100 70 delread~ d {};\n#X connect 0 0 3 0;\n#X connect 4 0 1 0;\n",
            block, ms
        )
    };
    text(RAMP_TOP, &inner, RAMP_OUT)
}

/// Pd's `delread~` lag in samples as its source computes it (src/d_delay.c:236-249, 274-300 at f009fd8d): `delsamps =
/// clamp((int)(0.5 + sr_ms * ms) + n - zerodel, n, c_n)` read behind the write phase, which holds this block's samples
/// when the writer ran first (`zerodel` 0) and not yet otherwise (`zerodel` the writer's vector size, `n` here).
fn pd_lag(r: i64, n: i64, cn: i64, writer_first: bool) -> i64 {
    let zerodel = if writer_first { 0 } else { n };
    (r + n - zerodel).clamp(n, cn) - (n - zerodel)
}

#[test]
fn the_delread_lag_follows_pds_formula_at_the_block_length() {
    for n in [1u32, 2, 4, 8, 16, 32, 64] {
        let cn = crate::lower::delay::pd_cn_bs(48000.0, 100.0, n) as i64;
        for ms in [0.0f32, 0.0625, 0.5, 2.0, 99.0, 150.0] {
            let r = crate::lower::delay::pd_round_ms(48000.0, ms);
            for wf in [false, true] {
                assert_eq!(
                    crate::lower::delay::pd_delay_samples_bs(48000.0, ms, 100.0, wf, n) as i64,
                    pd_lag(r, i64::from(n), cn, wf),
                    "block {} {} ms writer_first {}",
                    n,
                    ms,
                    wf
                );
            }
        }
    }
    // At 64 the rule is the root block's.
    for ms in [0.0f32, 3.0, 50.0] {
        for wf in [false, true] {
            assert_eq!(
                crate::lower::delay::pd_delay_samples_bs(48000.0, ms, 20.0, wf, 64),
                crate::lower::delay::pd_delay_samples(48000.0, ms, 20.0, wf)
            );
        }
    }
}

#[test]
fn a_delread_in_the_canvas_lags_by_pds_rule() {
    // 0.0625 ms is 3 samples at 48 kHz, 0.5 ms 24: a reader sorted first lags `max(R, N)`, one sorted after its writer `R`.
    for mode in MODES {
        for n in [1usize, 2, 4, 8, 16, 32] {
            for (ms, r) in [("0", 0i64), ("0.0625", 3), ("0.5", 24)] {
                for wf in [false, true] {
                    let got = lag(
                        &delread_canvas(&format!("block~ {}", n), ms, wf),
                        mode,
                        3000,
                    );
                    let cn = crate::lower::delay::pd_cn_bs(48000.0, 100.0, n as u32) as i64;
                    let want = pd_lag(r, n as i64, cn, wf) as f32;
                    assert!(
                        (got - want).abs() < 0.02,
                        "{:?} block~ {} {} ms writer_first {}: lag {} want {}",
                        mode,
                        n,
                        ms,
                        wf,
                        got,
                        want
                    );
                }
            }
        }
    }
}

#[test]
fn a_per_sample_class_renders_as_in_a_canvas_of_one_tick() {
    // cos~, wrap~ and samphold~ (sampling the input at each wrap of a 900 Hz phasor~ in the canvas) give the same samples
    // under `block~ N` as under `block~ 64`.
    for mode in MODES {
        for class in ["cos~", "wrap~", "samphold~"] {
            let canvas = |block: &str| {
                text(
                    RAMP_TOP,
                    &format!(
                        "#X obj 10 10 inlet~;\n#X obj 10 40 outlet~;\n#X obj 100 10 {};\n#X obj 10 70 *~ 7.3;\n\
                         #X obj 10 100 -~ 3.1;\n#X obj 10 130 {};\n#X obj 100 100 phasor~ 900;\n\
                         #X connect 0 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 1 0;\n{}",
                        block,
                        class,
                        if class == "samphold~" {
                            "#X connect 6 0 5 1;\n"
                        } else {
                            ""
                        }
                    ),
                    RAMP_OUT,
                )
            };
            let (want, _) = render(&canvas("block~ 64"), mode, 2048);
            assert!(want.iter().any(|v| *v != 0.0), "{:?} {}", mode, class);
            for n in [1, 8, 32] {
                let (got, _) = render(&canvas(&format!("block~ {}", n)), mode, 2048);
                assert_eq!(got, want, "{:?} {} block~ {}", mode, class, n);
            }
        }
    }
}

#[test]
fn a_raw_filter_or_clip_renders_as_in_a_canvas_of_one_tick() {
    // clip~ and the raw filters keep their state in the object from one run of the canvas to the next, so a ramp through
    // them gives the same samples under `block~ N` as under `block~ 64` (the ramp never reaches the `PD_BIGORSMALL`
    // bounds of the once-a-tick flush). Each class's right inlets take their creation arguments.
    for mode in MODES {
        for class in [
            "clip~ -0.5 0.5",
            "rpole~ 0.5",
            "cpole~ 0.5 0.3",
            "rzero~ 0.5",
            "rzero_rev~ 0.5",
            "czero~ 0.5 0.3",
            "czero_rev~ 0.5 0.3",
            "biquad~ 1.2 -0.5 0.3 0.2 0.1",
        ] {
            let canvas = |block: &str| {
                text(
                    RAMP_TOP,
                    &format!(
                        "#X obj 10 10 inlet~;\n#X obj 10 40 outlet~;\n#X obj 100 10 {};\n#X obj 10 70 *~ 7.3;\n\
                         #X obj 10 100 -~ 3.1;\n#X obj 10 130 {};\n\
                         #X connect 0 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 1 0;\n",
                        block, class
                    ),
                    RAMP_OUT,
                )
            };
            let (want, _) = render(&canvas("block~ 64"), mode, 2048);
            assert!(want.iter().any(|v| *v != 0.0), "{:?} {}", mode, class);
            for n in [1, 8, 16, 32] {
                let (got, _) = render(&canvas(&format!("block~ {}", n)), mode, 2048);
                assert_eq!(got, want, "{:?} {} block~ {}", mode, class, n);
            }
        }
    }
}

#[test]
fn a_delread_without_a_writer_in_the_canvas_is_refused() {
    for mode in MODES {
        let t = text(
            RAMP_TOP,
            "#X obj 10 10 inlet~;\n#X obj 10 40 outlet~;\n#X obj 100 10 block~ 8;\n#X obj 100 70 delread~ d 5;\n\
             #X connect 3 0 1 0;\n",
            RAMP_OUT,
        );
        let e = refusal(&t, mode);
        assert_named(&e, "no `delwrite~` of the canvas writes");
        assert!(e.contains("`delread~` (node"), "{}", e);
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
fn a_vd_sorted_after_its_writer_reads_at_least_one_sample_back() {
    // Pd sorts from the newest box: the `sig~` and the `vd~` it feeds are older than the `inlet~` that feeds the writer,
    // so the writer is reached first and the lag is `clamp(delay, 1, c_n - N)` (`docs/DESIGN-block-unit.md` "BT5b4d",
    // measured vs libpd); 0.0625 ms is 3 samples at 48 kHz, 0.5 ms 24, 150 ms past the 100 ms line.
    for mode in MODES {
        for n in [1usize, 2, 4, 8, 16, 32, 64] {
            let cn = crate::lower::delay::pd_cn_bs(48000.0, 100.0, n as u32) as f32;
            for (ms, d) in [
                ("0", 0.0f32),
                ("0.0625", 3.0),
                ("0.5", 24.0),
                ("150", 7200.0),
            ] {
                let t = text(
                    RAMP_TOP,
                    &format!(
                        "#X obj 100 40 sig~ {};\n#X obj 100 70 vd~ d;\n#X obj 10 10 inlet~;\n#X obj 10 40 outlet~;\n\
                         #X obj 100 10 block~ {};\n#X obj 10 70 delwrite~ d 100;\n#X connect 2 0 5 0;\n\
                         #X connect 0 0 1 0;\n#X connect 1 0 3 0;\n",
                        ms, n
                    ),
                    RAMP_OUT,
                );
                let got = lag(&t, mode, 8000);
                let want = d.clamp(1.0, cn - n as f32);
                // the ramp's float steps over 4800 samples round to about 0.03 of a sample (libpd: 4799.974)
                assert!(
                    (got - want).abs() < 0.05,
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

/// Pd's `osc~ f` (`src/d_osc.h` OSCPERF, `src/d_osc.c` 182-193 for the table) over `total` samples performed in
/// blocks of `block` samples at `sr`, written out independently of the code under test: the phase in double on the
/// 2^-43-cycle grid inside a block, rounded to 2^-32 cycles at the block's end (d_osc.h 121-125).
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
fn an_exact_osc_below_one_tick_rounds_once_a_canvas_block() {
    // `osc~ 1.1` (a step below sr / 2^15, so a block's steps leave bits under 2^-32 cycles; the exact kernel in pdlang
    // mode too) inside `block~ N`: Pd performs the canvas 64 / N times a tick and rounds the phase at the end of each
    // perform, every N samples. The canvas has no latency, so the output at frame `s` is its sample `s`; `block~ 64`
    // is the control (one perform a tick). Rendered in one call of 12800 frames (tick runs) and in host blocks of 37
    // frames (cut ticks).
    let total = 12800;
    let per64 = pd_osc_blocks(1.1, 48000.0, 64, total);
    for mode in MODES {
        for n in [1usize, 2, 4, 8, 16, 32, 64] {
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
            if n < 64 {
                assert_ne!(want, per64, "block~ {n}: the step has no dropped bits");
            }
            let (l, _) = render(&t, mode, total);
            let cut = render_blocks(&t, mode, total, 37);
            for (s, w) in want.iter().enumerate() {
                for (how, g) in [("one call", l[s]), ("37-frame blocks", cut[s])] {
                    assert_eq!(
                        g.to_bits(),
                        w.to_bits(),
                        "{mode:?} block~ {n} {how} sample {s}: got {g} want {w}"
                    );
                }
            }
        }
    }
}

/// JIT the ctx module and render `n` frames in host blocks of `blk` frames (the last one shorter): the left channel.
fn render_blocks(text: &str, mode: CompatMode, n: usize, blk: usize) -> Vec<f32> {
    let parts: Vec<usize> = (0..n).step_by(blk).map(|at| blk.min(n - at)).collect();
    render_tree(text, mode, &parts)
        .into_iter()
        .flat_map(|(l, _)| l)
        .collect()
}
