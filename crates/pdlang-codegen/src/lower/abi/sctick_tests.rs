//! The pd modes' queue `env~`, `threshold~` and `snapshot~` in the block loop (`emit_block_loop`'s `pd_parts`,
//! `queue_init::PdTickParts`): each sample calls only the kernel's per-sample part and the run does the tick's start
//! (threshold~'s dead-time check, in the header of a run that starts a tick) and end (env~'s window sum, threshold~'s
//! clock, snapshot~'s value, `sc.end`), so no sample tests its place in the tick. A cut tick (a patch with a block
//! unit) keeps the per-sample kernels, and so do the env~ and threshold~ of a patch whose order list also holds a
//! `bang~` (its clock is queued at the tick's last sample too). The prints are those of the per-sample kernels, line
//! for line, for every split of the samples into host calls (the per-sample kernels' own values against libpd:
//! `envthr_cycle115_tests`).
use super::super::envthr_cycle115_tests::run;
use super::super::*;
use super::noalias_tests::ctx_module;
use pdlang_front::pdparse::CompatMode;

const MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const PARTS: [&[usize]; 5] = [&[64], &[512], &[37], &[1], &[100, 3]];

/// The ctx module's IR, before the mid-end.
#[allow(clippy::let_and_return)]
fn ctx_text(text: &str, mode: CompatMode) -> String {
    let c = Context::create();
    let m = pdlang_control::control::with_host_receives(Some(vec!["pin".to_string()]), || {
        ctx_module(&c, text, mode, DEFAULT_MAX_SR)
    });
    let s = m.print_to_string().to_string();
    s
}

/// The IR of the build `run` makes, before the mid-end.
#[allow(clippy::let_and_return)]
fn run_ir(text: &str, mode: CompatMode) -> String {
    let c = Context::create();
    let mut patch = pdparse::parse_patch(text).unwrap();
    patch.compat = mode;
    let m = build_ctx_module_from_graph_seeded(&c, "t", &patch, None).expect("lowers");
    let s = m.print_to_string().to_string();
    s
}

/// The loop census's probes (`harness/testdata/loop-census/plc_{env,threshold,snapshot}.pd`).
const ENV: &str = "#N canvas 0 0 900 700 10;\n#X obj 20 20 adc~;\n#X obj 20 50 dac~;\n#X obj 20 80 env~;\n\
                   #X obj 20 110 print E;\n#X connect 0 0 2 0;\n#X connect 2 0 3 0;\n#X connect 0 0 1 0;\n\
                   #X connect 0 0 1 1;\n";
const THR: &str = "#N canvas 0 0 900 700 10;\n#X obj 20 20 adc~;\n#X obj 20 50 dac~;\n\
                   #X obj 20 80 threshold~ 0.5 10 0.1 10;\n#X obj 20 110 print T;\n#X obj 20 140 print U;\n\
                   #X connect 0 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 1 4 0;\n#X connect 0 0 1 0;\n\
                   #X connect 0 0 1 1;\n";
const SNAP: &str = "#N canvas 0 0 900 700 10;\n#X obj 20 20 adc~;\n#X obj 20 50 dac~;\n#X obj 20 80 r pin;\n\
                    #X obj 20 110 snapshot~;\n#X obj 20 140 print S;\n#X connect 0 0 3 0;\n#X connect 2 0 3 0;\n\
                    #X connect 3 0 4 0;\n#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n";
/// A `bang~` into a print, appended to a probe whose boxes number fewer than 10.
const BANG: &str = "#X obj 300 20 bang~;\n#X obj 300 50 print B;\n#X connect 10 0 11 0;\n";
/// A sub-patch with a `block~ 128` (its unit cuts the root's tick) into the root's `dac~` (box 1), appended likewise.
const CUT: &str = "#N canvas 0 0 450 300 r 0;\n#X obj 10 10 osc~ 100;\n#X obj 10 40 outlet~;\n\
                   #X obj 100 10 block~ 128;\n#X connect 0 0 1 0;\n#X restore 300 80 pd r;\n\
                   #X connect 10 0 1 0;\n";

/// `text` with boxes up to index 9 filled by idle `[f]`s, then `tail`, so the tails' indices hold.
fn with(text: &str, tail: &str) -> String {
    let n = text
        .lines()
        .filter(|l| l.starts_with("#X obj") || l.starts_with("#X msg"))
        .count();
    let mut s = text.to_string();
    for _ in n..10 {
        s.push_str("#X obj 400 400 f;\n");
    }
    s + tail
}

/// Whether the IR calls `name` (a kernel, called by its own name with its arguments).
fn calls(s: &str, name: &str) -> bool {
    s.contains(&format!("call void @{}(", name))
}

/// The block loop's split kernels on the census's three probes, both pd modes: no per-sample kernel is called, so no
/// sample tests its place in the tick; a cut tick calls the per-sample kernels, and a `bang~` keeps env~'s and
/// threshold~'s (a snapshot~ queues nothing and stays split).
#[test]
fn the_block_loop_splits_env_threshold_and_snapshot() {
    let split = [
        (ENV, "pdlang_env0", &["pdlang_envin0", "pdlang_envend0"][..]),
        (
            THR,
            "pdlang_qthr0",
            &["pdlang_qthrstart0", "pdlang_qthrscan0", "pdlang_qthrend0"][..],
        ),
        (SNAP, "pdlang_qsnap0", &["pdlang_qsnapend0"][..]),
    ];
    for mode in MODES {
        for (text, whole, parts) in split {
            let s = ctx_text(text, mode);
            assert!(
                s.contains("blk.hdr:") && s.contains("sc.end:"),
                "{:?}\n{}",
                mode,
                s
            );
            assert!(!calls(&s, whole), "{:?} {}\n{}", mode, whole, s);
            for p in parts {
                assert!(calls(&s, p), "{:?} {}\n{}", mode, p, s);
            }
            let s = ctx_text(&with(text, CUT), mode);
            assert!(calls(&s, whole), "cut {:?} {}\n{}", mode, whole, s);
            for p in parts {
                assert!(!calls(&s, p), "cut {:?} {}\n{}", mode, p, s);
            }
            let s = ctx_text(&with(text, BANG), mode);
            let kept = whole != "pdlang_qsnap0";
            assert_eq!(calls(&s, whole), kept, "bang~ {:?} {}\n{}", mode, whole, s);
            for p in parts {
                assert_eq!(calls(&s, p), !kept, "bang~ {:?} {}\n{}", mode, p, s);
            }
        }
    }
}

/// The prints of `text` in `mode` over `total` samples for each host split, without the `B` lines of a `bang~`.
fn prints(
    text: &str,
    mode: CompatMode,
    total: usize,
    parts: &[usize],
) -> Vec<(u32, String, String)> {
    let mut got = run(text, mode, total, parts);
    got.retain(|p| p.1 != "B");
    got
}

/// A split snapshot~ (an `rpole~ 1` ramp of `sig~ 1`, exact: sample `n` is `n + 1`) banged by a `metro` at places
/// inside ticks prints the last sample of the tick before the bang's, `64 t` for a bang in tick `t` (0 before the
/// first tick ends), for every split of the samples into host calls.
#[test]
fn the_split_snapshot_prints_the_last_sample_of_the_tick_before() {
    let pd = "#N canvas 0 0 100 100 10;\n#X obj 20 20 sig~ 1;\n#X obj 20 50 rpole~ 1;\n#X obj 20 80 dac~;\n\
              #X obj 20 110 loadbang;\n#X obj 20 140 metro 0.75;\n#X obj 20 170 snapshot~;\n\
              #X obj 20 200 print S;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 5 0;\n\
              #X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n";
    for mode in MODES {
        let s = ctx_text(pd, mode);
        assert!(
            s.contains("sc.end:") && calls(&s, "pdlang_qsnapend0"),
            "{:?}\n{}",
            mode,
            s
        );
        for parts in PARTS {
            let got = run(pd, mode, 2048, parts);
            assert!(got.len() > 40, "{:?} parts {:?}: {:?}", mode, parts, got);
            for (ts, l, v) in &got {
                assert_eq!(l, "S");
                let want = (*ts as usize / 64 * 64) as f32;
                assert_eq!(
                    v.parse::<f32>().unwrap().to_bits(),
                    want.to_bits(),
                    "{:?} parts {:?} at {}: {:?}",
                    mode,
                    parts,
                    ts,
                    got
                );
            }
        }
    }
}

/// The split kernels print what the per-sample kernels print (the same patch with a `bang~`, whose clock keeps
/// env~'s and threshold~'s per-sample kernels), line for line, for every split of the samples into host calls: env~
/// windows of a tick, of several ticks and of a period over a tick; threshold~ with whole-tick dead times, with a
/// crossing in a tick's first and last samples, and beside an env~ (a state message: `envthr_cycle115_tests`, whose
/// patches run in the block loop too).
#[test]
fn the_split_kernels_print_what_the_per_sample_kernels_print() {
    let osc = "#X obj 20 20 osc~ 300;\n#X obj 20 50 dac~;\n#X connect 0 0 1 0;\n";
    let cases: Vec<(String, usize)> = vec![
        (
            format!(
                "#N canvas 0 0 100 100 10;\n{}#X obj 20 80 env~ 256 128;\n#X obj 20 110 print E;\n\
                 #X obj 20 140 env~ 64 64;\n#X obj 20 170 print F;\n#X connect 0 0 2 0;\n#X connect 2 0 3 0;\n\
                 #X connect 0 0 4 0;\n#X connect 4 0 5 0;\n",
                osc
            ),
            2048,
        ),
        (
            format!(
                "#N canvas 0 0 100 100 10;\n{}#X obj 20 80 threshold~ 0.5 5 -0.5 3;\n#X obj 20 110 print hi;\n\
                 #X obj 20 140 print lo;\n#X obj 20 170 env~ 128 64;\n#X obj 20 200 print E;\n\
                 #X connect 0 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 1 4 0;\n#X connect 0 0 5 0;\n\
                 #X connect 5 0 6 0;\n",
                osc
            ),
            4096,
        ),
        (
            "#N canvas 0 0 100 100 10;\n#X obj 20 20 phasor~ 375;\n#X obj 20 50 dac~;\n\
             #X obj 20 80 threshold~ 0.99 0 0.01 0;\n#X obj 20 110 print hi;\n#X obj 20 140 print lo;\n\
             #X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 1 4 0;\n"
                .to_string(),
            2048,
        ),
    ];
    for (text, total) in &cases {
        for mode in MODES {
            let ir = |t: &str| run_ir(t, mode);
            assert!(ir(text).contains("sc.end:"), "{:?} split\n{}", mode, text);
            let kept = with(text, BANG);
            assert!(!ir(&kept).contains("sc.end:"), "{:?} kept\n{}", mode, kept);
            for parts in PARTS {
                let ctx = format!("{:?} parts {:?}\n{}", mode, parts, text);
                let got = prints(text, mode, *total, parts);
                assert!(!got.is_empty(), "{}", ctx);
                assert_eq!(got, prints(&kept, mode, *total, parts), "{}", ctx);
            }
        }
    }
}
