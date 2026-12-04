//! Cycle 105 (w3-delread, B105 step 4, docs/DESIGN-delay.md "pd mode"): `delread~` under `-fcompat=libpd` follows
//! Pd 0.56-5's delay rule (d_delay.c:41-44, 243-247, 284-285). Measured lags vs libpd:
//! `844c83ab:harness/testdata/pdkernels-cycle103/models.txt` and `35ea9b65:harness/evidence/pddelay-cycle105/RESULTS.md`.

use super::*;
use crate::lower::*;
use inkwell::context::Context;
use pdlang_front::pdparse::CompatMode;

/// A patch of `objs` (one per line, index = line number) and `conns` as `(src, outlet, dst, inlet)`.
fn pd(objs: &[&str], conns: &[(usize, usize, usize, usize)]) -> String {
    let mut s = String::from("#N canvas 0 0 900 700 10;\n");
    for (i, o) in objs.iter().enumerate() {
        s.push_str(&format!("#X obj {} 20 {};\n", 20 + 130 * i, o));
    }
    for (a, o, b, i) in conns {
        s.push_str(&format!("#X connect {} {} {} {};\n", a, o, b, i));
    }
    s
}

fn parse_in(text: &str, compat: CompatMode) -> Patch {
    let mut p = pdparse::parse_patch(text).expect("parses");
    p.compat = compat;
    p
}

fn plan_in(text: &str, compat: CompatMode) -> Result<DelayPlan, String> {
    DelayPlan::build(&parse_in(text, compat))
}

/// `sig~ 1` into `delwrite~ a <w>`, `delread~ a <r>` to both dac~ inlets. `reader_first_created`: the reader
/// is created before the source and writer (Pd then runs the writer first).
fn step(w: &str, r: &str, reader_first_created: bool) -> String {
    let wr = format!("delwrite~ a {}", w);
    let rd = if r.is_empty() {
        "delread~ a".to_string()
    } else {
        format!("delread~ a {}", r)
    };
    if reader_first_created {
        pd(
            &[&rd, "dac~", "sig~ 1", &wr],
            &[(0, 0, 1, 0), (0, 0, 1, 1), (2, 0, 3, 0)],
        )
    } else {
        pd(
            &["sig~ 1", &wr, &rd, "dac~"],
            &[(0, 0, 1, 0), (2, 0, 3, 0), (2, 0, 3, 1)],
        )
    }
}

/// JIT `pdlang_render` in `compat` mode at `sr`: `nblk` blocks of 64 frames (block-major L, R); left channel.
fn jit_left(text: &str, compat: CompatMode, sr: f64, nblk: usize) -> Vec<f32> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let patch = parse_in(text, compat);
    let m = build_module_from_graph_opts(&ctx, "pdlang_graph", &patch, None, DEFAULT_MAX_SR)
        .expect("builds");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit engine");
    type RenderFn = unsafe extern "C" fn(*mut f32, f64, i32, i32);
    let f = unsafe { ee.get_function::<RenderFn>("pdlang_render") }.expect("pdlang_render");
    let mut out = vec![f32::NAN; 2 * 64 * nblk];
    unsafe { f.call(out.as_mut_ptr(), sr, 64, nblk as i32) };
    out.chunks(128).flat_map(|b| b[..64].to_vec()).collect()
}

/// The lag of a delayed unit step: the index of the first 1.0 (every earlier sample 0.0).
fn step_lag(y: &[f32]) -> usize {
    let k = y.iter().position(|v| *v != 0.0).expect("the step arrives");
    assert!(y[k..].iter().all(|v| *v == 1.0), "a clean step after {}", k);
    k
}

#[test]
fn pd_model_matches_the_measured_lags_at_48k() {
    // models.txt (cycle 103), libpd 0.56-5 at 48 kHz on a `delwrite~ b 20` line.
    assert_eq!(pd_cn_at(48000.0, 20.0), 1024);
    assert_eq!(pd_delay_samples(48000.0, 19.0, 20.0, false), 912);
    assert_eq!(pd_delay_samples(48000.0, 19.99, 20.0, false), 960);
    assert_eq!(pd_delay_samples(48000.0, 19.99, 20.0, true), 960);
    assert_eq!(pd_delay_samples(48000.0, 20.0, 20.0, false), 960);
    assert_eq!(pd_delay_samples(48000.0, 0.0, 20.0, false), 64);
    assert_eq!(pd_delay_samples(48000.0, 0.0, 20.0, true), 0);
    // judge probe j103e `delread~ 10.011` (RESULTS.md cycle 103): Pd 481 (hvcc 480).
    assert_eq!(pd_round_ms(48000.0, 10.011), 481);
    // the clamps: longer than the line, negative
    assert_eq!(pd_delay_samples(48000.0, 50.0, 20.0, false), 1024);
    assert_eq!(pd_delay_samples(48000.0, 50.0, 20.0, true), 960);
    assert_eq!(pd_delay_samples(48000.0, -3.0, 20.0, true), 0);
    assert_eq!(pd_delay_samples(48000.0, -3.0, 20.0, false), 64);
}

#[test]
fn pd_model_at_44k1() {
    // 20 ms at 44.1 kHz: (int)(20 * 44100 * 0.001f) = 882, rounded up to 884, + 64.
    assert_eq!(pd_cn_at(44100.0, 20.0), 948);
    assert_eq!(pd_round_ms(44100.0, 19.99), 882); // 881.559
    assert_eq!(pd_round_ms(44100.0, 10.011), 441); // 441.485
    assert_eq!(pd_delay_samples(44100.0, 20.0, 20.0, false), 882);
    assert_eq!(pd_delay_samples(44100.0, 20.0, 20.0, true), 882);
    assert_eq!(pd_delay_samples(44100.0, 0.0, 20.0, false), 64);
}

/// `pd_writer_first(writer, reader)` on `text`.
fn wf(text: &str, writer: usize, reader: usize) -> Result<bool, String> {
    pd_writer_first(&parse_in(text, CompatMode::Libpd), writer, reader)
}

/// Extra state per pd-mode line: Pd's `c_n + 2` and the vd~ guard words against hvcc's `ceil(sr / 1000 * ms)` at the
/// compile-time max sr, 70..=74 more floats (the block, the round-up to 4, the two slots for a vd~ window at the full
/// `c_n`, cycle 132, and the `PD_VD_GUARD` copies before the ring).
#[test]
fn pd_mode_extra_state_per_line() {
    for sr in [DEFAULT_MAX_SR, DEFAULT_MAX_SR_ARM] {
        for wms in [
            0.01f32, 1.0, 2.5, 7.31, 10.0, 19.99, 20.0, 33.3, 58.6435, 100.0, 1000.0,
        ] {
            let extra = pd_cap_at(sr, wms, 64) as i64 - delay_size_at(sr, wms) as i64;
            assert!(
                (70..=74).contains(&extra),
                "sr {} ms {}: {}",
                sr,
                wms,
                extra
            );
        }
    }
}

#[test]
fn pd_sort_order_rule() {
    // writer's source created first, reader after it: Pd runs the reader first (k_del_osc3_0: 64)
    assert_eq!(wf(&step("20", "0", false), 1, 2), Ok(false));
    // reader created first: the writer runs first (k_del_osc3_0_rf: 0)
    assert_eq!(wf(&step("20", "0", true), 3, 0), Ok(true));
    // the writer created BEFORE the reader but its source AFTER it: the writer still runs first (its walk
    // starts from the source, which Pd visits before the reader)
    let t = pd(
        &["delwrite~ a 20", "delread~ a 0", "dac~", "sig~ 1"],
        &[(1, 0, 2, 0), (3, 0, 0, 0)],
    );
    assert_eq!(wf(&t, 0, 1), Ok(true));
    // feedback: the reader feeds its own writer, so Pd runs the reader first
    let t = pd(
        &["sig~ 1", "delwrite~ a 20", "delread~ a 5", "*~ 0.5", "dac~"],
        &[(0, 0, 1, 0), (2, 0, 3, 0), (3, 0, 1, 0), (2, 0, 4, 0)],
    );
    assert_eq!(wf(&t, 1, 2), Ok(false));
    // a control outlet into the chain is not a DSP connection: `env~` feeds `osc~`'s frequency, and the
    // writer's only signal source is `osc~` (created after the reader)
    let t = pd(
        &[
            "delread~ a 0",
            "dac~",
            "sig~ 1",
            "env~",
            "osc~",
            "delwrite~ a 20",
        ],
        &[(0, 0, 1, 0), (2, 0, 3, 0), (3, 0, 4, 0), (4, 0, 5, 0)],
    );
    assert_eq!(wf(&t, 5, 0), Ok(true));
    if PD_DELAY_LOWERED {
        let p = plan_in(&step("20", "0", true), CompatMode::Libpd).expect("plans");
        assert_eq!(p.readers[0].pd.map(|r| r.writer_first), Some(true));
        let p = plan_in(&t, CompatMode::Libpd).expect("plans");
        assert!(!p.readers[0].read_first);
    }
}

/// While `PD_DELAY_LOWERED` is false (the build.rs hook not applied), pd mode plans hvcc's rules.
#[test]
fn pd_mode_is_off_until_lowered() {
    if PD_DELAY_LOWERED {
        return;
    }
    assert!(plan_in(&step("20", "0", false), CompatMode::Libpd).is_err());
    let p = plan_in(&step("20", "19.99", false), CompatMode::Libpd).expect("plans");
    assert!(!p.tables[0].pd && p.readers[0].pd.is_none());
}

#[test]
fn pd_mode_lags_jit_48k_and_44k1() {
    if !PD_DELAY_LOWERED {
        return; // pd_mode_is_off_until_lowered
    }
    for sr in [48000.0f64, 44100.0] {
        for (w, r, rf) in [
            ("20", "19", false),
            ("20", "19.99", false),
            ("20", "19.99", true),
            ("20", "20", false),
            ("20", "20", true),
            ("20", "0", false),
            ("20", "0", true),
            ("20", "", true),
            ("20", "10.011", false),
            ("20", "50", false),
            ("20", "50", true),
            ("1", "0.5", false),
        ] {
            let t = step(w, r, rf);
            let wms: f32 = w.parse().unwrap();
            let rms: f32 = if r.is_empty() {
                0.0
            } else {
                r.parse().unwrap()
            };
            let want = pd_delay_samples(sr as f32, rms, wms, rf) as usize;
            let y = jit_left(&t, CompatMode::Libpd, sr, 24);
            assert_eq!(
                step_lag(&y),
                want,
                "sr {} delwrite~ {} delread~ {} reader created first {}",
                sr,
                w,
                r,
                rf
            );
        }
    }
}

#[test]
fn pd_mode_two_readers_and_feedback_jit() {
    if !PD_DELAY_LOWERED {
        return; // pd_mode_is_off_until_lowered
    }
    // two readers of one line, created after the writer's source: both run before the writer
    let t = pd(
        &[
            "sig~ 1",
            "delwrite~ a 20",
            "delread~ a 0",
            "delread~ a 3",
            "-~",
            "dac~",
        ],
        &[(0, 0, 1, 0), (2, 0, 4, 0), (3, 0, 4, 1), (4, 0, 5, 0)],
    );
    let y = jit_left(&t, CompatMode::Libpd, 48000.0, 8);
    // r1 = 64 samples, r2 = 144: the difference is 1 on [64, 144) and 0 elsewhere
    for (i, v) in y.iter().enumerate() {
        let want = if (64..144).contains(&i) { 1.0 } else { 0.0 };
        assert_eq!(*v, want, "sample {}", i);
    }
    // feedback y = x[n-D] + 0.5 y[n-D] with D = 240 (5 ms): the step's first echo at 240, second at 480
    let t = pd(
        &["sig~ 1", "delwrite~ a 20", "delread~ a 5", "*~ 0.5", "dac~"],
        &[(0, 0, 1, 0), (2, 0, 3, 0), (3, 0, 1, 0), (2, 0, 4, 0)],
    );
    let y = jit_left(&t, CompatMode::Libpd, 48000.0, 12);
    assert_eq!(y[239], 0.0);
    assert_eq!(y[240], 1.0);
    assert_eq!(y[480], 1.5);
    assert_eq!(y[720], 1.75);
}

#[test]
fn hvcc_mode_keeps_its_rules() {
    // hvcc mode refuses 0 ms and a delay longer than its line, and plans no pd data
    for (w, r) in [("20", "0"), ("20", "50")] {
        assert!(
            plan_in(&step(w, r, false), CompatMode::Hvcc).is_err(),
            "{} {}",
            w,
            r
        );
    }
    let p = plan_in(&step("20", "19.99", false), CompatMode::Hvcc).expect("plans");
    assert!(!p.tables[0].pd);
    assert!(p.readers[0].pd.is_none());
    // the 20 ms read of a 20 ms line stays hvcc's zero delay (its defect, BACKLOG)
    let y = jit_left(&step("20", "20", false), CompatMode::Hvcc, 48000.0, 4);
    assert_eq!(step_lag(&y), 0);
}

#[test]
fn pd_mode_refusals_name_their_shape() {
    if !PD_DELAY_LOWERED {
        return; // pd_mode_is_off_until_lowered
    }
    // Cycle 117 (w1-pdvd): a sub-patch next to a root reader and writer is planned (the root's own sort decides,
    // pdvd_cycle117_tests has the sub-canvas cases)
    let t = "#N canvas 0 0 900 700 10;\n#X obj 20 20 sig~ 1;\n#X obj 20 60 delwrite~ a 20;\n\
             #X obj 200 20 delread~ a 0;\n#X obj 200 60 dac~;\n#N canvas 0 0 300 200 sub 0;\n\
             #X obj 20 20 sig~ 2;\n#X restore 300 20 pd sub;\n\
             #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n";
    let p = plan_in(t, CompatMode::Libpd).expect("plans");
    assert_eq!(p.readers[0].pd.map(|r| r.writer_first), Some(false));
    // Cycle 117: a vd~ on the same line takes Pd's buffer too, and the delread~ Pd's rule (0 ms planned)
    let t = pd(
        &[
            "sig~ 1",
            "delwrite~ a 20",
            "delread~ a 0",
            "dac~",
            "sig~ 2",
            "vd~ a",
        ],
        &[(0, 0, 1, 0), (2, 0, 3, 0), (4, 0, 5, 0), (5, 0, 3, 1)],
    );
    let p = plan_in(&t, CompatMode::Libpd).expect("plans");
    assert!(p.tables[0].pd && p.readers[0].pd.is_some() && p.vds[0].pd.is_some());
    // hvcc mode still refuses it (0 ms)
    assert!(plan_in(&t, CompatMode::Hvcc).is_err());
}

#[test]
fn pd_mode_builds_both_abis() {
    if !PD_DELAY_LOWERED {
        return; // pd_mode_is_off_until_lowered
    }
    let ctx = Context::create();
    let p = parse_in(&step("20", "0", false), CompatMode::Libpd);
    let m =
        build_module_from_graph_opts(&ctx, "pdlang_graph", &p, None, DEFAULT_MAX_SR).expect("mul");
    m.verify().expect("verifies");
    let m = build_ctx_module_from_graph_opts(&ctx, "pdlang_graph", &p, None, DEFAULT_MAX_SR)
        .expect("ctx");
    m.verify().expect("verifies");
}
