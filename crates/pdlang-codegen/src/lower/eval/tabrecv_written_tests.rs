//! `tabreceive~` over a table that one message-driven top-level `tabwrite~` writes, libpd / pdlang mode (eval/tabsig.rs
//! `pd_tabrecv`, resolve.rs `resolve_table`). Pd's `tabreceive_perform` copies the table's first `min(points, 64)` points
//! at the receiver's place in the DSP order each tick; with the receiver sorted before the writer (Pd sorts from the last
//! created object, so the writer's boxes are created first) it copies the table as it stood at the tick's start: the
//! load-time points in the first tick, the writer's recording from the next. The lowering reads the writer's slot at the
//! sample's place in the tick, which the writer's staged writes leave unchanged until the tick's end. A receiver sorted
//! after the writer sees the whole tick's writes (the early writer of a cut tick). Every shape not lowered keeps a
//! refusal that names the cause.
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

/// The receiver (node 0) created BEFORE the writer's boxes (`loadbang` node 2, `phasor~ 750` node 3, `tabwrite~ tt` node
/// 4), into `dac~` (node 1), the table of `n` points: Pd sorts from the last created object, so the writer runs first.
fn writer_first(n: usize) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 tabreceive~ tt;\n#X obj 0 0 dac~;\n#X obj 0 0 loadbang;\n\
         #X obj 0 0 phasor~ 750;\n#X obj 0 0 tabwrite~ tt;\n{}#X connect 0 0 1 0;\n#X connect 2 0 4 0;\n#X connect 3 0 4 0;\n",
        array("tt", n)
    )
}

/// The writer sorted before its receiver: the receiver sees the whole tick's writes, so tick 0 already holds the ramp
/// the writer records (the writer's input and stores are segment 0 of a cut tick, the receiver is read in the last).
/// A cut tick runs whole ticks: host calls of 64 samples or a multiple.
#[test]
fn a_receiver_sorted_after_its_writer_sees_the_whole_ticks_writes() {
    for mode in MODES {
        for n in [64usize, 200] {
            let w: Vec<f32> = (0..384).map(|j| (j % 64) as f32 / 64.0).collect();
            for part in [64usize, 384] {
                let got = run(&writer_first(n), mode, 48000.0, None, part, 384);
                assert_bits(&got, &w, &format!("{mode:?} n {n} part {part}"));
            }
        }
        let e = refusal(&writer_first(16), mode);
        assert!(
            e.contains("a table shorter than the block"),
            "{mode:?}: {e}"
        );
    }
}

/// Every shape of a written table that stays refused, with the text that names its cause, in both pd modes.
#[test]
fn each_shape_not_lowered_is_refused_naming_its_cause() {
    // One receiver created BEFORE the writer's boxes (Pd runs the writer first: it sees the whole tick's writes) and one
    // after them (it sees the table as the tick started): no one segment of a cut tick gives both.
    let both_sides = format!(
        "{}#X obj 0 0 tabreceive~ tt;\n#X connect 5 0 1 0;\n",
        writer_first(64)
    );
    // `tabwrite~ other` re-targeted at `tt` by a `set tt`: the table the receiver copies is written through a `set`.
    let set_writer = written(64, "#X msg 0 0 set tt;\n", "#X connect 5 0 2 0;\n").replace(
        "#X obj 0 0 tabwrite~ tt;\n",
        "#X obj 0 0 tabwrite~ other;\n",
    ) + &array("other", 64);
    let cases: Vec<(&str, String, &str)> = vec![
        (
            "receivers on both sides of the writer",
            both_sides,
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
    let e = refusal(&filled("1", 64, ""), pdparse::CompatMode::Hvcc);
    assert!(e.contains("tabreceive~"), "{e}");
}

/// The writer in a plain sub-patch (a control `inlet` for the bang, its own `phasor~`), created before the receiver of the
/// root: Pd sorts the sub-patch box at its `#N canvas` line, so the receiver (created later) runs first and copies the
/// table as it stood at the tick's start, as with a writer in the root (docs/DESIGN-block-unit.md BT5b3 Design).
#[test]
fn a_writer_in_a_sub_patch_is_read_by_a_receiver_sorted_before_it() {
    for n in [64usize, 200] {
        let sub_writer = format!(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#N canvas 0 0 1 1 w 0;\n#X obj 0 0 inlet;\n#X obj 0 0 phasor~ 750;\n\
             #X obj 0 0 tabwrite~ tt;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X restore 0 0 pd w;\n\
             #X obj 0 0 tabreceive~ tt;\n#X obj 0 0 dac~;\n{}#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n",
            array("tt", n)
        );
        let w: Vec<f32> = (0..384).map(|j| want(n, j)).collect();
        for mode in MODES {
            for part in [64usize, 384] {
                assert_bits(
                    &run(&sub_writer, mode, 48000.0, None, part, 384),
                    &w,
                    &format!("{mode:?} n {n} part {part}"),
                );
            }
        }
    }
}

/// The receiver in a plain 64-sample sub-patch (an `outlet~`), the writer in the root created before the sub-patch box.
#[test]
fn a_receiver_in_a_sub_patch_copies_the_table_as_it_stood_at_the_tick_start() {
    let n = 200;
    let sub_reader = format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 phasor~ 750;\n#X obj 0 0 tabwrite~ tt;\n\
         #N canvas 0 0 1 1 r 0;\n#X obj 0 0 tabreceive~ tt;\n#X obj 0 0 outlet~;\n#X connect 0 0 1 0;\n\
         #X restore 0 0 pd r;\n#X obj 0 0 dac~;\n{}#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n",
        array("tt", n)
    );
    let w: Vec<f32> = (0..384).map(|j| want(n, j)).collect();
    for mode in MODES {
        assert_bits(
            &run(&sub_reader, mode, 48000.0, None, 64, 384),
            &w,
            &format!("{mode:?}"),
        );
    }
}

/// A table filled at load: `loadbang -> [const V( -> [s tt]` (nodes 0-2; V is the box's text, empty for a bare `const`),
/// `tabreceive~ tt` (node 3) into `dac~` (node 4), then `extra` boxes from node 5 and `edges`, the table `tt` of `n` points
/// last. Pd's array method `const` sets every point to V (0 with no argument) before the first tick.
fn filled(v: &str, n: usize, extra: &str) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 const {v};\n#X obj 0 0 s tt;\n#X obj 0 0 tabreceive~ tt;\n\
         #X obj 0 0 dac~;\n{extra}{}#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n",
        array("tt", n)
    )
}

#[test]
fn a_const_sent_at_load_fills_the_table_for_every_reader() {
    for mode in MODES {
        for (v, f) in [("1", 1.0f32), ("0.5", 0.5), ("-0.25", -0.25), ("", 0.0)] {
            for n in [16usize, 64, 200] {
                let w: Vec<f32> = (0..256).map(|j| if j % 64 < n { f } else { 0.0 }).collect();
                for part in [64usize, 37] {
                    assert_bits(
                        &run(&filled(v, n, ""), mode, 48000.0, None, part, 256),
                        &w,
                        &format!("{mode:?} const {v:?} n {n} part {part}"),
                    );
                }
            }
        }
    }
}

/// Two sends fed by one message, and two `loadbang -> const` chains of one value, are one fill. Any other `const` shape
/// makes the table run-time queue cells the `const` fills at message time (control prims.rs `pd_const_tables`): two
/// values (the later `loadbang` in Pd's order wins), a second source of the message, a float beside it (one atom:
/// `garray_list` writes nothing); a message of another `garray` method is refused by name, and a `const` from a `metro`
/// nothing starts (no queue holds the cells) keeps the refusal that names the `s` box.
#[test]
fn only_a_const_from_loadbang_alone_is_a_fill() {
    for mode in MODES {
        let two_sends = filled("0.75", 64, "#X obj 0 0 s tt;\n#X connect 1 0 5 0;\n");
        let w: Vec<f32> = (0..128).map(|_| 0.75).collect();
        assert_bits(
            &run(&two_sends, mode, 48000.0, None, 64, 128),
            &w,
            &format!("{mode:?} two sends"),
        );
        let two_chains = filled(
            "0.75",
            64,
            "#X obj 0 0 loadbang;\n#X msg 0 0 const 0.75;\n#X connect 5 0 6 0;\n#X connect 6 0 2 0;\n",
        );
        assert_bits(
            &run(&two_chains, mode, 48000.0, None, 64, 128),
            &w,
            &format!("{mode:?} two chains"),
        );
    }
    let cells = [
        (
            "two values",
            filled(
                "1",
                64,
                "#X obj 0 0 loadbang;\n#X msg 0 0 const 2;\n#X connect 5 0 6 0;\n#X connect 6 0 2 0;\n",
            ),
            2.0f32,
        ),
        (
            "a second source of the message",
            filled("1", 64, "#X obj 0 0 r host;\n#X connect 5 0 1 0;\n"),
            1.0,
        ),
        (
            "a message that is not const",
            filled(
                "1",
                64,
                "#X msg 0 0 1;\n#X connect 0 0 5 0;\n#X connect 5 0 2 0;\n",
            ),
            1.0,
        ),
    ];
    for mode in MODES {
        for (what, text, v) in &cells {
            let w: Vec<f32> = (0..128).map(|_| *v).collect();
            assert_bits(
                &run(text, mode, 48000.0, None, 64, 128),
                &w,
                &format!("{mode:?} {what}"),
            );
        }
        let metro = filled("1", 64, "#X obj 0 0 metro 100;\n#X connect 5 0 1 0;\n")
            .replace("#X connect 0 0 1 0;\n", "");
        // An unfed `metro` never fires: no run-time queue holds the table's cells, so the send keeps its refusal.
        let e = refusal(&metro, mode);
        assert!(
            e.contains("`s` sends a message to it"),
            "{mode:?} a const from a metro: {e}"
        );
        // A load-time `normalize 1` connected before the `const 0.5` (Pd's fan-out runs the connections in the order
        // they were made): it scales the zero points (no change), then the `const` sets 0.5.
        let norm = filled(
            "0.5",
            64,
            "#X msg 0 0 normalize 1;\n#X connect 0 0 5 0;\n#X connect 5 0 2 0;\n",
        );
        let w: Vec<f32> = (0..128).map(|_| 0.5).collect();
        assert_bits(
            &run(&norm, mode, 48000.0, None, 64, 128),
            &w,
            &format!("{mode:?} normalize then const"),
        );
    }
}
