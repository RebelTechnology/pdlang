//! A queue-driven pd-mode `delread~` (a control message into its delay-time inlet, `PdRead::queued`): the head is
//! re-seeked at the tick start after the message (`pd_delread_apply`), so a reader whose delay a loadbang message sets
//! renders what a reader created with that delay renders, and a metro's change takes effect at the tick of its
//! message, also in a canvas below one tick. What stays refused: a line a canvas below one tick shares with a reader
//! outside it. An hvcc-mode reader is queue-driven too (`DelayReader::hv_queued`). The renders against libpd: the p297 / p298 rows of
//! `tests/cases/vanobj.mk`, and `tests/cases/subtick.mk`'s `psub_delmsg1`.

use super::*;
use crate::lower::*;
use inkwell::context::Context;
use inkwell::targets::{InitializationConfig, Target};
use inkwell::OptimizationLevel;
use pdlang_front::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn parsed(text: &str, mode: CompatMode) -> Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

/// JIT the ctx module and render `n` frames in one call: the left channel.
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
    let mut buf = vec![0u128; sz / 16 + 1];
    let cp = buf.as_mut_ptr() as *mut u8;
    unsafe { init.call(cp, 48000.0) };
    let mut out = vec![0.0f32; 2 * n];
    unsafe { proc_.call(cp, out.as_mut_ptr(), n as i32) };
    out[..n].to_vec()
}

/// `phasor~ 50` into `delwrite~ d 100` and `delread~ d<rd>` (node 2) to `dac~`, then `ctl` (boxes from node 4).
/// `reader_first`: the reader is created first (node 0; Pd sorts it before the writer).
fn line_with(rd: &str, ctl: &str, reader_first: bool) -> String {
    let (ph, dw, dr) = if reader_first { (1, 2, 0) } else { (0, 1, 2) };
    let mut boxes = ["", "", ""];
    boxes[ph] = "#X obj 0 0 phasor~ 50;\n";
    boxes[dw] = "#X obj 0 0 delwrite~ d 100;\n";
    let r = format!("#X obj 0 0 delread~ d{rd};\n");
    boxes[dr] = &r;
    format!(
        "#N canvas 0 0 900 700 10;\n{}{}{}#X obj 0 0 dac~;\n{ctl}#X connect {ph} 0 {dw} 0;\n#X connect {dr} 0 3 0;\n",
        boxes[0], boxes[1], boxes[2]
    )
}

/// A loadbang (node 4) into `[msg(` (node 5) into the reader (node `rd_node`).
fn lb_msg(msg: &str, rd_node: usize) -> String {
    format!("#X obj 0 0 loadbang;\n#X msg 0 0 {msg};\n#X connect 4 0 5 0;\n#X connect 5 0 {rd_node} 0;\n")
}

#[test]
fn the_reader_is_queued_only_with_a_control_edge_in_a_pd_mode() {
    for mode in PD_MODES {
        let q = DelayPlan::build(&parsed(&line_with("", &lb_msg("12.5", 2), false), mode)).unwrap();
        assert_eq!(q.readers.len(), 1);
        assert!(q.readers[0].pd.expect("a pd reader").queued, "{mode:?}");
        let s = DelayPlan::build(&parsed(&line_with(" 12.5", "", false), mode)).unwrap();
        assert!(!s.readers[0].pd.expect("a pd reader").queued, "{mode:?}");
    }
}

/// A loadbang message sets the delay a creation argument sets: the same render, sample for sample, in both sort
/// orders and over Pd's clamps (delay 0, negative, past the line) and its rounding.
#[test]
fn a_loadbang_delay_renders_as_the_creation_delay() {
    for mode in PD_MODES {
        for rf in [false, true] {
            let rd = if rf { 0 } else { 2 };
            for ms in ["12.5", "0", "-5", "500", "1.0104", "0.0103", "99.99"] {
                let q = render(&line_with("", &lb_msg(ms, rd), rf), mode, 8192);
                let s = render(&line_with(&format!(" {ms}"), "", rf), mode, 8192);
                assert!(q.iter().any(|v| *v != 0.0), "{ms} {mode:?}");
                assert_eq!(q, s, "{ms} reader first {rf} {mode:?}");
            }
        }
    }
}

/// A `[del 40]` message (at sample 1920, tick 30) sets 30 ms over a creation delay of 5 ms: up to the tick start the
/// render is the 5 ms reader's, from it the 30 ms reader's.
#[test]
fn a_later_message_takes_effect_at_its_tick() {
    for mode in PD_MODES {
        let ctl = "#X obj 0 0 loadbang;\n#X obj 0 0 del 40;\n#X msg 0 0 30;\n#X connect 4 0 5 0;\n\
                   #X connect 5 0 6 0;\n#X connect 6 0 2 0;\n";
        let q = render(&line_with(" 5", ctl, false), mode, 8192);
        let a = render(&line_with(" 5", "", false), mode, 8192);
        let b = render(&line_with(" 30", "", false), mode, 8192);
        assert_eq!(q[..1920], a[..1920], "{mode:?}");
        assert_eq!(q[1920..], b[1920..], "{mode:?}");
        assert_ne!(a[1920..], b[1920..], "{mode:?}");
    }
}

/// A queue-driven reader inside a `block~ 32` canvas: Pd delivers the message between ticks and computes the delay at
/// the canvas's block length (`x_n` 32), so it renders what a reader created with that delay renders (the tick-start
/// re-seek takes the reader's block length, `PdRead::bs`). A reader outside the canvas of a line written inside it
/// keeps the canvas's refusal.
#[test]
fn a_queued_reader_below_one_tick() {
    let inside = |rd: &str, ctl: &str| {
        format!(
            "#N canvas 0 0 450 300 12;\n#N canvas 0 0 450 300 r 0;\n#X obj 10 10 phasor~ 50;\n\
             #X obj 10 40 delwrite~ d 100;\n#X obj 10 70 delread~ d {rd};\n#X obj 10 100 outlet~;\n\
             #X obj 100 10 block~ 32;\n{ctl}#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X restore 10 50 pd r;\n\
             #X obj 10 130 dac~;\n#X connect 0 0 1 0;\n"
        )
    };
    let ctl =
        "#X obj 100 40 loadbang;\n#X msg 100 70 20;\n#X connect 5 0 6 0;\n#X connect 6 0 2 0;\n";
    let outside = "#N canvas 0 0 450 300 12;\n#N canvas 0 0 450 300 r 0;\n#X obj 10 10 phasor~ 50;\n\
                   #X obj 10 40 delwrite~ d 100;\n#X obj 100 10 block~ 32;\n#X connect 0 0 1 0;\n\
                   #X restore 10 50 pd r;\n#X obj 10 70 delread~ d 10;\n#X obj 10 130 dac~;\n\
                   #X obj 100 40 loadbang;\n#X msg 100 70 20;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n\
                   #X connect 4 0 1 0;\n";
    for mode in PD_MODES {
        let q = render(&inside("10", ctl), mode, 4096);
        let c = render(&inside("20", ""), mode, 4096);
        let d = render(&inside("10", ""), mode, 4096);
        assert_eq!(q, c, "{mode:?}");
        assert_ne!(q, d, "{mode:?}");
        let ctx = Context::create();
        let e = build_ctx_module_from_graph_seeded(&ctx, "t", &parsed(outside, mode), None)
            .map(|_| ())
            .expect_err("refused");
        assert!(
            e.text().contains("below one tick (`block~ 32`)")
                && e.text()
                    .contains("and `delread~` (node 1) outside it name one delay line"),
            "{mode:?}: {e}"
        );
    }
}

/// hvcc mode: a host receive into the reader makes it a queue-driven hvcc reader (`hv_delread_apply`; no pd-mode
/// `PdRead`), its creation delay kept until a message; the renders against hvcc: `tests/cases/hvdelt.mk`.
#[test]
fn hvcc_mode_queues_the_runtime_delay() {
    let t = line_with(" 10", "#X obj 0 0 r tm;\n#X connect 4 0 2 0;\n", false);
    let plan = DelayPlan::build(&parsed(&t, CompatMode::Hvcc)).expect("plans");
    let r = &plan.readers[0];
    assert!(r.hv_queued && r.pd.is_none(), "{r:?}");
    assert_eq!(r.rms, 10.0);
    for mode in PD_MODES {
        let plan = DelayPlan::build(&parsed(&t, mode)).expect("plans");
        assert!(!plan.readers[0].hv_queued, "{mode:?}");
    }
}

/// In the pd modes a reader of a name no `delwrite~` writes is no queue-driven reader: a message into it keeps the
/// same text.
#[test]
fn a_reader_of_no_line_keeps_the_runtime_delay_text() {
    let t = line_with(" 10", "#X obj 0 0 r tm;\n#X connect 4 0 2 0;\n", false)
        .replace("delread~ d", "delread~ e");
    for mode in PD_MODES {
        let e = DelayPlan::build(&parsed(&t, mode)).unwrap_err();
        assert!(
            e.text()
                .contains("runtime delay-time messages are not supported"),
            "{mode:?}: {e}"
        );
    }
}
