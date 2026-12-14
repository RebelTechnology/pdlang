//! libpd / pdlang-mode `vsnapshot~` (Pd's block snapshot read at a message's own time, on the run-time queue): the
//! queue's value against Pd's own arithmetic (`d_ctl.c:535-577`, `m_sched.c:147-159`, 21-24), and what it is not built
//! with, refused by a text that names it, in both modes. The lowering itself is checked against libpd by the `p258`
//! rows of the compliance suite (`tests/cases/vanobj.mk`, patches in `tests/patches/vanobj`).
use super::*;
use pdlang_control::control::{hv_hash_str, ControlPlan, QueuePlan, TVal};
use pdlang_front::pdparse::CompatMode;

const HEAD: &str = "#N canvas 0 0 450 300 12;\n";
const MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// The refusal of `text` in `mode` (the ctx module's build).
fn refusal(text: &str, mode: CompatMode) -> String {
    let ctx = Context::create();
    let mut patch = pdparse::parse_patch(text).expect("parses");
    patch.compat = mode;
    build_ctx_module_from_graph_opts(&ctx, "t", &patch, None, DEFAULT_MAX_SR)
        .expect_err("refused")
        .into_text()
}

/// Whether `text` builds in `mode`.
fn builds(text: &str, mode: CompatMode) -> bool {
    let ctx = Context::create();
    let mut patch = pdparse::parse_patch(text).expect("parses");
    patch.compat = mode;
    let ok = build_ctx_module_from_graph_opts(&ctx, "t", &patch, None, DEFAULT_MAX_SR).is_ok();
    ok
}

/// The control plan of `text` in `mode`.
fn plan(text: &str, mode: CompatMode) -> ControlPlan {
    let mut p = pdparse::parse_patch(text).expect("parses");
    p.compat = mode;
    ControlPlan::build(&p).expect("lowers").expect("engaged")
}

fn queue(text: &str, mode: CompatMode) -> QueuePlan {
    plan(text, mode).queue.expect("a run-time queue plan")
}

/// `phasor~ -> vsnapshot~ -> print V`, the bang coming from `src` (an object line, node 3; node 1 is the
/// `vsnapshot~`).
fn vs_patch(src: &str) -> String {
    format!(
        "{}#X obj 10 10 phasor~ 11.71875;\n#X obj 10 50 vsnapshot~;\n#X obj 10 90 print V;\n#X obj 100 10 {};\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 1 0;\n",
        HEAD, src
    )
}

/// `loadbang -> metro P -> vsnapshot~` (node 1 is the `metro`), which `vs_patch` cannot hold (a loadbang has a
/// second hop).
fn metro_patch(period: &str) -> String {
    format!(
        "{}#X obj 10 10 phasor~ 11.71875;\n#X obj 10 50 vsnapshot~;\n#X obj 10 90 print V;\n#X obj 100 10 loadbang;\n\
         #X obj 100 50 metro {};\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 4 0 1 0;\n",
        HEAD, period
    )
}

/// The signal the probes use: sample `n` of the render has the value `(n mod 4096) / 4096` (`phasor~ 11.71875`).
fn ramp(n: u64) -> f32 {
    (n % 4096) as f32 / 4096.0
}

/// Pd's value for a bang handled at Pd time `s` (clock units, 14112 per ms) at `sr`: the previous tick's block at
/// `(int)((s - A_j) / 14112 * (double)(sr / 1000.0f))` clamped to 0..63, 0 before a tick has run. `A_j` is the
/// last tick end at or before `s`, the f64 sum of `TPT = (double)((float)64 / (float)sr) * 14112000`
/// (`m_sched.c:21-24`, `:386-389`); `check_vsnap_rule.py` of the spike evaluates the same rule over libpd's trace.
fn pd_rule(s: f64, sr: f64) -> f32 {
    let tpt = (64.0f32 / sr as f32) as f64 * 14112000.0;
    let sps = (sr as f32 / 1000.0f32) as f64;
    let (mut a, mut j) = (0.0f64, 0u64);
    while a + tpt <= s {
        a += tpt;
        j += 1;
    }
    if j == 0 {
        return 0.0;
    }
    let idx = (((s - a) / 14112.0 * sps) as i64).clamp(0, 63) as u64;
    ramp(64 * (j - 1) + idx)
}

/// The values of the `V` prints of a run.
fn values(tr: &[(u32, String, Vec<TVal>)]) -> Vec<f32> {
    tr.iter()
        .filter(|(_, l, _)| l == "V")
        .map(|(_, _, a)| match a.as_slice() {
            [TVal::F(v)] => *v,
            other => panic!("a float, got {:?}", other),
        })
        .collect()
}

/// The queue's `vsnapshot~` over a `metro` of period `ms` (a whole number of Pd's clock units per bang, so the
/// bang times are exact in f64) against Pd's rule, at `sr` in `mode`: how many lines, how many mismatches.
fn metro_mismatches(ms: f64, sr: f64, mode: CompatMode, run_ms: f64) -> (usize, usize) {
    let q = queue(&metro_patch(&format!("{}", ms)), mode);
    let samples = (sr * run_ms / 1000.0) as u64;
    let v = values(&q.run_vsnap(sr, samples, &ramp));
    let bad = v
        .iter()
        .enumerate()
        .filter(|(n, got)| **got != pd_rule(14112.0 * ms * *n as f64, sr))
        .count();
    // the check is not vacuous: the lines read many different samples of the ramp
    let distinct = v
        .iter()
        .map(|x| x.to_bits())
        .collect::<std::collections::HashSet<_>>()
        .len();
    assert!(distinct > 50, "{} distinct of {}", distinct, v.len());
    (v.len(), bad)
}

#[test]
fn the_queue_value_is_pds_rule_over_a_1_ms_metro_at_48_and_44_1_khz() {
    // 1003 lines at 48 kHz (the spike's `p246vb_metro`: 0 mismatches against libpd), the same ms count at 44.1 kHz
    // where `(float)sr / 1000` is inexact (44.1 is not a dyadic fraction).
    for mode in MODES {
        for sr in [48000.0, 44100.0] {
            let (n, bad) = metro_mismatches(1.0, sr, mode, 1002.7);
            assert!(n >= 1000, "{:?} {}: {} lines", mode, sr, n);
            assert_eq!(
                bad, 0,
                "{:?} {} Hz: {} of {} lines differ",
                mode, sr, bad, n
            );
        }
    }
}

#[test]
fn the_queue_value_is_pds_rule_over_sub_tick_periods() {
    // periods that put the bang at every offset of the tick (0.75 ms = 36 samples: offsets on sample boundaries,
    // where the tick end's rounding decides the index; 0.3 and 1.7 ms: between samples)
    for mode in MODES {
        for (ms, sr) in [
            (0.75, 48000.0),
            (0.3, 48000.0),
            (1.7, 44100.0),
            (1.5, 48000.0),
        ] {
            let (n, bad) = metro_mismatches(ms, sr, mode, 120.0);
            assert!(n > 50, "{:?} {} ms: {} lines", mode, ms, n);
            assert_eq!(
                bad, 0,
                "{:?} {} ms {} Hz: {} of {} lines differ",
                mode, ms, sr, bad, n
            );
        }
    }
}

#[test]
fn a_del_at_a_fractional_sample_reads_the_sample_below_it() {
    // `del 10.2` / `10.5` / `11.9` (the spike's p246vc_del: samples 489.6, 504, 571.2 of the render)
    for mode in MODES {
        for ms in [10.2f32, 10.5, 11.9] {
            let text = vs_patch(&format!("del {}", ms));
            // the `del` needs a bang: a loadbang into it (node 4)
            let text = text.replace(
                "#X connect 3 0 1 0;\n",
                "#X obj 100 50 loadbang;\n#X connect 4 0 3 0;\n#X connect 3 0 1 0;\n",
            );
            let q = queue(&text, mode);
            let v = values(&q.run_vsnap(48000.0, 1024, &ramp));
            assert_eq!(v.len(), 1, "{:?} del {}", mode, ms);
            assert_eq!(
                v[0],
                pd_rule(14112.0 * ms as f64, 48000.0),
                "{:?} del {}",
                mode,
                ms
            );
            assert_ne!(v[0], 0.0, "{:?} del {}: past the first tick", mode, ms);
        }
    }
}

#[test]
fn a_bang_before_the_first_tick_reads_zero() {
    for mode in MODES {
        let text = vs_patch("loadbang");
        let q = queue(&text, mode);
        let v = values(&q.run_vsnap(48000.0, 256, &ramp));
        assert_eq!(v, vec![0.0], "{:?}", mode);
    }
}

#[test]
fn a_host_message_reads_the_previous_block_at_its_own_offset() {
    // A host bang at sample 1100 (tick 17, offset 12). pdlang mode delivers it at its own sample, so the index is
    // its offset and the value is tick 16's sample 12; libpd mode delivers it at the next tick start with `cur = A`,
    // so the index is 0 of the tick before (tick 17's block).
    let text = format!(
        "{}#X obj 10 10 phasor~ 11.71875;\n#X obj 10 50 vsnapshot~;\n#X obj 10 90 print V;\n#X obj 100 10 r hb;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 1 0;\n",
        HEAD
    );
    let h = hv_hash_str("hb");
    let run = |mode: CompatMode, at: u32, delay_ms: f64| {
        let q = queue(&text, mode);
        let ev = vec![Err(at), Ok((h, delay_ms, vec![])), Err(256)];
        values(&q.run_vsnap_host(48000.0, &ev, &ramp))
    };
    assert_eq!(run(CompatMode::Pdlang, 1100, 0.0), vec![ramp(64 * 16 + 12)]);
    assert_eq!(run(CompatMode::Libpd, 1100, 0.0), vec![ramp(64 * 17)]);
    // a delay of 3 samples lands at offset 15
    assert_eq!(
        run(CompatMode::Pdlang, 1100, 3.0 * 1000.0 / 48000.0),
        vec![ramp(64 * 16 + 15)]
    );
    // a host bang at a tick start reads index 0 of the previous tick in both modes (the harness hosts' 512-frame blocks)
    for mode in MODES {
        assert_eq!(run(mode, 1024, 0.0), vec![ramp(64 * 15)], "{:?}", mode);
    }
    // and across the tick: offsets 0 and 63
    assert_eq!(run(CompatMode::Pdlang, 1088, 0.0), vec![ramp(64 * 16)]);
    assert_eq!(run(CompatMode::Pdlang, 1151, 0.0), vec![ramp(64 * 16 + 63)]);
}

#[test]
fn two_bangs_in_one_tick_read_the_same_value() {
    for mode in MODES {
        let text = format!(
            "{}#X obj 10 10 phasor~ 11.71875;\n#X obj 10 50 vsnapshot~;\n#X obj 10 90 print V;\n#X obj 100 10 loadbang;\n\
             #X obj 100 50 del 10.2;\n#X obj 100 90 t b b;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 1 0;\n#X connect 5 1 1 0;\n",
            HEAD
        );
        let q = queue(&text, mode);
        let v = values(&q.run_vsnap(48000.0, 1024, &ramp));
        assert_eq!(v.len(), 2, "{:?}", mode);
        assert_eq!(v[0], v[1], "{:?}", mode);
        assert_eq!(
            v[0],
            pd_rule(14112.0 * 10.2f32 as f64, 48000.0),
            "{:?}",
            mode
        );
    }
}

#[test]
fn it_is_a_queue_entry_in_both_pd_modes_and_never_a_timed_plan() {
    for mode in MODES {
        let p = plan(&metro_patch("1"), mode);
        assert!(p.queue.is_some() && p.sigctl.is_none(), "{:?}", mode);
        let q = p.queue.unwrap();
        assert_eq!(q.snaps.len(), 1);
        assert!(q.snaps[0].vsnap);
    }
}

#[test]
fn hvcc_mode_keeps_refusing_the_class() {
    // with its outlet connected the refusal is the one of every signal -> control edge hvcc mode does not lower
    let e = refusal(&vs_patch("loadbang"), CompatMode::Hvcc);
    assert!(
        e.contains("signal edge from `vsnapshot~` (node 1) into the control object `print`"),
        "{}",
        e
    );
    // with nothing but a signal into it, the class's own refusal
    let text = format!(
        "{}#X obj 10 10 phasor~ 11.71875;\n#X obj 10 50 vsnapshot~;\n#X obj 10 90 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 0 0 2 0;\n",
        HEAD
    );
    let e = refusal(&text, CompatMode::Hvcc);
    assert!(
        e.contains("class `vsnapshot~` is not lowered by pdlang")
            && e.contains("hvcc rejects it too"),
        "{}",
        e
    );
}

/// `osc~ -> rfft~ -> dac~`, with the `vsnapshot~` of [`metro_patch`] beside it when `vs` is set (nodes 0-2 the unit
/// chain).
fn unit_patch(vs: bool) -> String {
    let mut s = format!(
        "{}#X obj 10 10 osc~ 1234;\n#X obj 10 50 rfft~;\n#X obj 10 90 dac~;\n",
        HEAD
    );
    if vs {
        s.push_str(
            "#X obj 100 10 vsnapshot~;\n#X obj 100 50 print V;\n#X obj 200 10 loadbang;\n#X connect 0 0 3 0;\n\
             #X connect 3 0 4 0;\n#X connect 5 0 3 0;\n",
        );
    }
    s.push_str("#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 2 1;\n");
    s
}

#[test]
fn a_vsnapshot_beside_a_block_unit_is_refused_by_name() {
    for mode in MODES {
        let e = refusal(&unit_patch(true), mode);
        assert!(
            e.contains("rfft~ (node 1) is a block unit") && e.contains("`vsnapshot~`"),
            "{:?}: {}",
            mode,
            e
        );
        assert!(builds(&unit_patch(false), mode), "{:?}", mode);
    }
}

/// A `vsnapshot~ -> print` in a sub-patch that holds `inner` (`block~ 256`, `switch~`), beside `osc~ -> dac~`.
fn in_sub(inner: &str) -> String {
    format!(
        "{}#X obj 10 10 osc~ 440;\n#X obj 10 90 dac~;\n#N canvas 0 0 450 300 sub 0;\n#X obj 10 10 {};\n\
         #X obj 10 50 vsnapshot~;\n#X obj 10 90 print V;\n#X obj 10 130 loadbang;\n#X obj 10 170 osc~ 100;\n\
         #X connect 1 0 2 0;\n#X connect 3 0 1 0;\n#X connect 4 0 1 0;\n#X restore 100 10 pd sub;\n\
         #X connect 0 0 1 0;\n",
        HEAD, inner
    )
}

#[test]
fn a_vsnapshot_in_a_reblocked_or_switched_canvas_is_refused_by_name() {
    for mode in MODES {
        // `block~ 256` is refused by the `block~` text, which names the first signal object it would reblock
        let e = refusal(&in_sub("block~ 256"), mode);
        assert!(
            e.contains("`block~`")
                && e.contains("reblocks its canvas")
                && e.contains("it would reblock"),
            "{:?}: {}",
            mode,
            e
        );
        // `switch~` by the class's own text
        let e = refusal(&in_sub("switch~"), mode);
        assert!(
            e.contains("`vsnapshot~` inside a `switch~` canvas is not built"),
            "{:?}: {}",
            mode,
            e
        );
    }
}

/// `vsnapshot~` banged by a loadbang, with `sender` (a box line) beside it.
fn with_sender(sender: &str) -> String {
    format!(
        "{}#X obj 10 10 phasor~ 11.71875;\n#X obj 10 50 vsnapshot~;\n#X obj 10 90 print V;\n#X obj 100 10 loadbang;\n{}\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 1 0;\n",
        HEAD, sender
    )
}

#[test]
fn a_vsnapshot_beside_a_dsp_message_is_refused_by_name() {
    for mode in MODES {
        let e = refusal(&with_sender("#X msg 200 50 \\; pd dsp 0;\n"), mode);
        assert!(
            e.contains("`vsnapshot~` in a patch with a message to Pd's `pd` receiver")
                && e.contains("pdlang handles no `dsp` message"),
            "{:?}: {}",
            mode,
            e
        );
        let e = refusal(&with_sender("#X obj 200 50 s pd;\n"), mode);
        assert!(
            e.contains("`vsnapshot~` in a patch with a message to Pd's `pd` receiver"),
            "{:?}: {}",
            mode,
            e
        );
        // the same patch with a plain send builds
        assert!(
            builds(&with_sender("#X obj 200 50 s other;\n"), mode),
            "{:?}",
            mode
        );
    }
}

#[test]
fn a_message_that_is_not_a_bang_or_a_float_is_refused_by_name() {
    for mode in MODES {
        // a symbol: no method in Pd
        let e = refusal(
            &with_sender("#X msg 200 50 symbol foo;\n#X connect 3 0 4 0;\n#X connect 4 0 1 0;\n"),
            mode,
        );
        assert!(
            e.contains("`vsnapshot~` takes `bang`") && e.contains("no method"),
            "{:?}: {}",
            mode,
            e
        );
        // a float is the signal inlet's scalar, no output: the patch builds
        assert!(
            builds(
                &with_sender("#X msg 200 50 3;\n#X connect 3 0 4 0;\n#X connect 4 0 1 0;\n"),
                mode
            ),
            "{:?}",
            mode
        );
    }
}

#[test]
fn a_vsnapshot_without_a_signal_is_refused_by_name_and_one_never_banged_builds() {
    for mode in MODES {
        // a bang and no signal: the inlet's scalar is the signal, not modelled
        let no_sig = format!(
            "{}#X obj 10 10 osc~ 100;\n#X obj 10 50 vsnapshot~;\n#X obj 10 90 print V;\n#X obj 100 10 loadbang;\n\
             #X obj 10 130 dac~;\n#X connect 3 0 1 0;\n#X connect 1 0 2 0;\n#X connect 0 0 4 0;\n",
            HEAD
        );
        let e = refusal(&no_sig, mode);
        assert!(
            e.contains("`vsnapshot~` (node 1): a message into this signal object"),
            "{:?}: {}",
            mode,
            e
        );
        // a signal and no message: it copies its block and never outputs
        let no_msg = format!(
            "{}#X obj 10 10 phasor~ 1;\n#X obj 10 50 vsnapshot~;\n#X obj 10 90 print V;\n#X obj 10 130 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 0 0 3 0;\n",
            HEAD
        );
        assert!(builds(&no_msg, mode), "{:?}", mode);
    }
}
