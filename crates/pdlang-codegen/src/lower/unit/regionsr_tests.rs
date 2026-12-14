//! A `send~` / `receive~` pair inside one reblocked canvas (`unit/region.rs` `region_receive`), in both pd modes: the
//! receiver Pd sorts after its sender copies the sender's samples of the same run of the canvas, one sorted before it
//! those of the previous run (zeros before the first), each flushed as Pd's `sigsend_perform` stores them; a pair
//! across the region's edge is refused by a text naming Pd's dimension mismatch. The rows against libpd are the
//! compliance suite's `tests/cases/region.mk`.
use super::super::super::*;
use inkwell::targets::{InitializationConfig, Target};
use inkwell::OptimizationLevel;
use pdlang_front::diag::Diag;
use pdlang_front::pdparse::CompatMode;

const MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// `sig~ INPUT -> pd r -> dac~` (both channels), the sub-patch `pd r` holding `inner` (boxes, then connections).
fn text(input: &str, inner: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 12;\n#X obj 10 10 sig~ {};\n#N canvas 0 0 450 300 r 0;\n{}#X restore 10 50 pd r;\n\
         #X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n",
        input, inner
    )
}

/// The region `block~ BLOCK` with `inlet~ -> send~ x` and `receive~ x -> *~ 0.5 -> outlet~`. With `sender_first` the
/// `receive~` is created before the `inlet~` (Pd walks a canvas's sources newest first, so the `inlet~` and the
/// `send~` it feeds are sorted before it); otherwise after it, and Pd sorts the `receive~` first.
fn pair(sender_first: bool, block: &str, input: &str) -> String {
    let inner = if sender_first {
        "#X obj 10 10 receive~ x;\n#X obj 10 40 inlet~;\n#X obj 10 70 send~ x;\n#X obj 10 100 *~ 0.5;\n\
         #X obj 10 130 outlet~;\n#X obj 100 10 block~ B;\n#X connect 1 0 2 0;\n#X connect 0 0 3 0;\n#X connect 3 0 4 0;\n"
    } else {
        "#X obj 10 10 inlet~;\n#X obj 10 40 send~ x;\n#X obj 10 70 receive~ x;\n#X obj 10 100 *~ 0.5;\n\
         #X obj 10 130 outlet~;\n#X obj 100 10 block~ B;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n"
    };
    text(input, &inner.replace('B', block))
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

/// JIT the ctx module and render `n` frames in one call: the left channel (the right is checked equal).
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
    // Garbage in the ctx: `pdlang_init` must zero every ring.
    let mut buf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
    let cp = buf.as_mut_ptr() as *mut u8;
    unsafe { init.call(cp, 48000.0) };
    let mut out = vec![f32::from_bits(0x7fc0_1234); 2 * n];
    unsafe { proc_.call(cp, out.as_mut_ptr(), n as i32) };
    assert_eq!(out[..n], out[n..], "both channels");
    out[..n].to_vec()
}

/// The sender's input at sample `s` of the canvas's run `window` (`block~ n`, overlap 1): a constant `c` that reaches the
/// first run only in its last tick (the window holds the last `n` samples, zeros before the start).
fn sent(n: usize, c: f32, s: usize, window: usize) -> f32 {
    if window == 0 && s < n - 64 {
        0.0
    } else {
        c
    }
}

#[test]
fn a_receiver_sorted_after_its_sender_reads_the_same_run() {
    for mode in MODES {
        for n in [128usize, 256] {
            let l = render(&pair(true, &n.to_string(), "1"), mode, 4 * n);
            for (f, v) in l.iter().enumerate() {
                let (window, s) = (f / n, f % n);
                assert_eq!(
                    *v,
                    0.5 * sent(n, 1.0, s, window),
                    "{:?} block~ {} frame {}",
                    mode,
                    n,
                    f
                );
            }
        }
    }
}

#[test]
fn a_receiver_sorted_before_its_sender_reads_the_previous_run() {
    for mode in MODES {
        for n in [128usize, 256] {
            let l = render(&pair(false, &n.to_string(), "1"), mode, 4 * n);
            for (f, v) in l.iter().enumerate() {
                let (window, s) = (f / n, f % n);
                let want = if window == 0 {
                    0.0
                } else {
                    0.5 * sent(n, 1.0, s, window - 1)
                };
                assert_eq!(*v, want, "{:?} block~ {} frame {}", mode, n, f);
            }
        }
    }
}

#[test]
fn a_pair_builds_in_each_order_at_an_overlap_above_one() {
    for mode in MODES {
        for block in ["256 2", "256 4", "2048 4"] {
            for sender_first in [true, false] {
                assert_eq!(
                    lower(&pair(sender_first, block, "1"), mode),
                    Ok(()),
                    "{:?} block~ {} sender first {}",
                    mode,
                    block,
                    sender_first
                );
            }
        }
    }
}

#[test]
fn a_send_flushes_what_pd_flags_as_big_or_small_in_each_order() {
    // `sigsend_perform` stores 0 for a sample `PD_BIGORSMALL` flags (|x| < 2^-63 or >= 2^65): 1e-25 reads as 0 from the
    // same run and from the ring, 1e-15 (not flagged) passes.
    for mode in MODES {
        for sender_first in [true, false] {
            let l = render(&pair(sender_first, "128", "1e-25"), mode, 512);
            assert!(
                l.iter().all(|v| *v == 0.0),
                "{:?} sender first {}",
                mode,
                sender_first
            );
            let l = render(&pair(sender_first, "128", "1e-15"), mode, 512);
            assert_eq!(l[511], 0.5e-15, "{:?} sender first {}", mode, sender_first);
        }
    }
}

#[test]
fn a_receiver_in_a_plain_sub_patch_of_the_region_builds() {
    // The `pd inner` box is a source of the canvas's sort created after the `inlet~`: its `receive~` reads the previous run.
    let t = text(
        "1",
        "#X obj 10 10 inlet~;\n#X obj 10 40 send~ deep;\n#N canvas 0 0 450 300 inner 0;\n#X obj 10 10 receive~ deep;\n\
         #X obj 10 40 outlet~;\n#X connect 0 0 1 0;\n#X restore 10 70 pd inner;\n#X obj 10 100 outlet~;\n\
         #X obj 100 10 block~ 128;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n",
    );
    for mode in MODES {
        let l = render(&t, mode, 512);
        for (f, v) in l.iter().enumerate() {
            let (window, s) = (f / 128, f % 128);
            let want = if window == 0 {
                0.0
            } else {
                sent(128, 1.0, s, window - 1)
            };
            assert_eq!(*v, want, "{:?} frame {}", mode, f);
        }
    }
}

/// Two sub-patches `pd a` (`block~ NA`, boxes `a`) and `pd b` (`block~ NB`, boxes `b`) fed by `sig~ 1`, both into `dac~`.
fn two_regions(a: &str, na: usize, b: &str, nb: usize) -> String {
    format!(
        "#N canvas 0 0 450 300 12;\n#X obj 10 10 sig~ 1;\n#N canvas 0 0 450 300 a 0;\n{}#X obj 100 10 block~ {};\n\
         #X restore 10 50 pd a;\n#N canvas 0 0 450 300 b 0;\n{}#X obj 100 10 block~ {};\n#X restore 100 50 pd b;\n\
         #X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 1 0 3 0;\n#X connect 2 0 3 1;\n",
        a, na, b, nb
    )
}

#[test]
fn a_pair_across_the_regions_edge_is_refused_by_name() {
    let send = "#X obj 10 10 inlet~;\n#X obj 10 40 send~ x;\n#X obj 10 70 outlet~;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n";
    let recv = "#X obj 10 10 inlet~;\n#X obj 10 40 receive~ x;\n#X obj 10 70 outlet~;\n#X connect 1 0 2 0;\n";
    let cases: Vec<(String, &str)> = vec![
        // a root `send~` read in the region
        (
            text(
                "1",
                "#X obj 10 10 receive~ x;\n#X obj 10 40 outlet~;\n#X obj 100 10 block~ 128;\n#X connect 0 0 1 0;\n",
            )
            .replace("#X obj 10 130 dac~;\n", "#X obj 10 130 dac~;\n#X obj 80 10 sig~ 1;\n#X obj 80 40 send~ x;\n")
            + "#X connect 3 0 4 0;\n",
            "dimensions 1x128 don't match the send~ (1x64)",
        ),
        // a region `send~` read at the root
        (
            text(
                "1",
                "#X obj 10 10 inlet~;\n#X obj 10 40 send~ x;\n#X obj 10 70 outlet~;\n#X obj 100 10 block~ 128;\n\
                 #X connect 0 0 1 0;\n#X connect 0 0 2 0;\n",
            )
            .replace("#X obj 10 130 dac~;\n", "#X obj 10 130 dac~;\n#X obj 80 10 receive~ x;\n")
            + "#X connect 3 0 2 0;\n",
            "dimensions 1x64 don't match the send~ (1x128)",
        ),
        // another region of another block length
        (two_regions(send, 128, recv, 256), "dimensions 1x256 don't match the send~ (1x128)"),
        // another region of the same block length
        (two_regions(send, 128, recv, 128), "another reblocked canvas of the same block length 128"),
    ];
    for mode in MODES {
        for (t, want) in &cases {
            let e = lower(t, mode).expect_err("refused");
            assert!(
                e.text().contains("`block~` (node") && e.text().contains(want),
                "{:?}: {}",
                mode,
                e
            );
        }
    }
}

#[test]
fn two_senders_of_one_name_and_a_multichannel_send_are_refused_by_name() {
    let dup = text(
        "1",
        "#X obj 10 10 inlet~;\n#X obj 10 40 send~ x;\n#X obj 80 40 send~ x;\n#X obj 10 70 receive~ x;\n\
         #X obj 10 100 outlet~;\n#X obj 100 10 block~ 128;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 3 0 4 0;\n",
    );
    let multi = text(
        "1",
        "#X obj 10 10 inlet~;\n#X obj 10 40 send~ x 2;\n#X obj 10 70 receive~ x;\n#X obj 10 100 outlet~;\n\
         #X obj 100 10 block~ 128;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n",
    );
    for mode in MODES {
        let e = lower(&dup, mode).expect_err("refused");
        assert!(
            e.text().contains("x: multiply defined"),
            "{:?}: {}",
            mode,
            e
        );
        let e = lower(&multi, mode).expect_err("refused");
        assert!(
            e.text().contains("a multichannel `send~` is not built"),
            "{:?}: {}",
            mode,
            e
        );
    }
}
