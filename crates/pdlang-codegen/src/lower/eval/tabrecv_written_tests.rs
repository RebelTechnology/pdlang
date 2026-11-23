//! `tabreceive~` over a table that one message-driven top-level `tabwrite~` writes, libpd / pdlang mode (eval/tabsig.rs
//! `pd_tabrecv`, resolve.rs `resolve_table`). Pd's `tabreceive_perform` copies the table's first `min(points, 64)` points
//! at the receiver's place in the DSP order each tick; with the receiver sorted before the writer (Pd sorts from the last
//! created object, so the writer's boxes are created first) it copies the table as it stood at the tick's start: the
//! load-time points in the first tick, the writer's recording from the next. The lowering reads the writer's slot at the
//! sample's place in the tick, which the writer's staged writes leave unchanged until the tick's end. Every shape not
//! lowered keeps a refusal that names the cause.
use super::tabreceive_cycle239_tests::{array, assert_bits, points, pp, refusal, run, MODES};
use crate::lower::*;

/// The patch: `loadbang` (node 0) and `phasor~ 750` (node 1, one ramp per tick: sample `j` holds `j / 64`) into
/// `tabwrite~ tt` (node 2, created first, so Pd runs it after its readers), `tabreceive~ tt` (node 3) into `dac~` (node
/// 4), then `extra` boxes from node 5 and `edges`, the table `tt` of `n` points last.
fn written(n: usize, extra: &str, edges: &str) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 phasor~ 750;\n#X obj 0 0 tabwrite~ tt;\n\
         #X obj 0 0 tabreceive~ tt;\n#X obj 0 0 dac~;\n{extra}{}#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n\
         #X connect 3 0 4 0;\n{edges}",
        array("tt", n)
    )
}

/// What the receiver outputs at sample `j` of the stream: the table's load-time point in the first tick, the ramp the
/// writer recorded after it (`n` is at least a block).
fn want(n: usize, j: usize) -> f32 {
    if j < 64 {
        points(n)[j]
    } else {
        (j % 64) as f32 / 64.0
    }
}

#[test]
fn a_receiver_copies_the_table_as_it_stood_at_the_tick_start() {
    for mode in MODES {
        for n in [64usize, 65, 200, 1000] {
            let w: Vec<f32> = (0..384).map(|j| want(n, j)).collect();
            for part in [64usize, 37, 1, 384] {
                let got = run(&written(n, "", ""), mode, 48000.0, None, part, 384);
                assert_bits(&got, &w, &format!("{mode:?} n {n} part {part}"));
            }
        }
    }
}

#[test]
fn two_receivers_of_one_table_both_copy_it() {
    for mode in MODES {
        let text = written(200, "#X obj 0 0 tabreceive~ tt;\n", "#X connect 5 0 4 0;\n");
        let w: Vec<f32> = (0..256).map(|j| 2.0 * want(200, j)).collect();
        assert_bits(
            &run(&text, mode, 48000.0, None, 64, 256),
            &w,
            &format!("{mode:?}"),
        );
    }
}

/// A `metro` re-starting the writer and a `start` / `stop` message are the writer's own controls: the shapes lower (the
/// rows `p287l`..`p287o` measure them against libpd).
#[test]
fn a_restarted_or_stopped_writer_lowers() {
    let cases = [
        (
            "a metro",
            "#X obj 0 0 metro 50;\n",
            "#X connect 0 0 5 0;\n#X connect 5 0 2 0;\n",
        ),
        (
            "a start message",
            "#X msg 0 0 start 10;\n",
            "#X connect 0 0 5 0;\n#X connect 5 0 2 0;\n",
        ),
        (
            "a stop message",
            "#X msg 0 0 stop;\n",
            "#X connect 0 0 5 0;\n#X connect 5 0 2 0;\n",
        ),
    ];
    for mode in MODES {
        for (what, extra, edges) in cases {
            let ctx = Context::create();
            let r = build_ctx_module_from_graph_seeded(
                &ctx,
                "t",
                &pp(&written(200, extra, edges), mode),
                None,
            );
            assert!(r.is_ok(), "{mode:?} {what}: {:?}", r.err());
        }
    }
}

/// Every shape of a written table that stays refused, with the text that names its cause, in both pd modes.
#[test]
fn each_shape_not_lowered_is_refused_naming_its_cause() {
    // The receiver created BEFORE the writer's boxes: Pd runs the writer first and the receiver sees the whole tick's
    // writes, which the per-sample body cannot produce.
    let writer_first = format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 tabreceive~ tt;\n#X obj 0 0 dac~;\n#X obj 0 0 loadbang;\n\
         #X obj 0 0 phasor~ 750;\n#X obj 0 0 tabwrite~ tt;\n{}#X connect 0 0 1 0;\n#X connect 2 0 4 0;\n#X connect 3 0 4 0;\n",
        array("tt", 64)
    );
    let sub_writer = format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#N canvas 0 0 1 1 w 0;\n#X obj 0 0 inlet;\n#X obj 0 0 phasor~ 750;\n\
         #X obj 0 0 tabwrite~ tt;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X restore 0 0 pd w;\n\
         #X obj 0 0 tabreceive~ tt;\n#X obj 0 0 dac~;\n{}#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n",
        array("tt", 64)
    );
    let region_reader = format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 phasor~ 750;\n#X obj 0 0 tabwrite~ tt;\n\
         #N canvas 0 0 1 1 r 0;\n#X obj 0 0 tabreceive~ tt;\n#X obj 0 0 outlet~;\n#X obj 0 0 block~ 128;\n\
         #X connect 0 0 1 0;\n#X restore 0 0 pd r;\n#X obj 0 0 dac~;\n{}#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n\
         #X connect 3 0 4 0;\n",
        array("tt", 200)
    );
    // `tabwrite~ other` re-targeted at `tt` by a `set tt`: the table the receiver copies is written through a `set`.
    let set_writer = written(64, "#X msg 0 0 set tt;\n", "#X connect 5 0 2 0;\n").replace(
        "#X obj 0 0 tabwrite~ tt;\n",
        "#X obj 0 0 tabwrite~ other;\n",
    ) + &array("other", 64);
    let cases: Vec<(&str, String, &str)> = vec![
        (
            "the writer sorted before the receiver",
            writer_first,
            "Pd runs the writer before its reader (node 0)",
        ),
        (
            "a second writer",
            written(
                64,
                "#X obj 0 0 tabwrite~ tt;\n",
                "#X connect 0 0 5 0;\n#X connect 1 0 5 0;\n",
            ),
            "has 2 writers",
        ),
        (
            "a second writer that nothing starts",
            written(64, "#X obj 0 0 tabwrite~ tt;\n", ""),
            "`tabwrite~` writes it",
        ),
        (
            "a tabsend~ besides the tabwrite~",
            written(64, "#X obj 0 0 tabsend~ tt;\n", "#X connect 1 0 5 0;\n"),
            "two writers of one table are not lowered",
        ),
        (
            "a set into the receiver",
            written(64, "#X msg 0 0 set tt;\n", "#X connect 5 0 3 0;\n"),
            "does not lower this message into a signal object (from node 5 into inlet 0)",
        ),
        (
            "a writer a set re-targets at the table",
            set_writer,
            "after a `set` re-targets it",
        ),
        (
            "a control tabwrite",
            written(64, "#X obj 0 0 tabwrite tt;\n", ""),
            "`tabwrite~` (node 2) may write it",
        ),
        (
            "a table shorter than the block",
            written(16, "", ""),
            "a table shorter than the block",
        ),
        (
            "the writer in a sub-patch",
            sub_writer,
            "one of them is in a sub-patch",
        ),
        (
            "the receiver in a block~ region",
            region_reader,
            "in a canvas of 128 samples",
        ),
    ];
    let mut bad = Vec::new();
    for mode in MODES {
        for (what, text, why) in &cases {
            let e = refusal(text, mode);
            if !e.contains(why) {
                bad.push(format!("{mode:?} {what}: {e}"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// hvcc mode keeps its refusal of `tabreceive~`.
#[test]
fn hvcc_mode_keeps_the_refusal() {
    let e = refusal(&written(64, "", ""), pdparse::CompatMode::Hvcc);
    assert!(e.contains("tabreceive~"), "{e}");
}
