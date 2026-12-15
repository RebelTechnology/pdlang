//! libpd / pdlang mode: a control table writer (`tabwrite`, `array set`) and an `array` reader inside a sub-patch of
//! a patch that has a signal sub-patch are built as at the root. Pd runs a control write at message time, between DSP
//! ticks, wherever its box sits (pure-data f009fd8d src/d_array.c:912-967 `tabwrite_float`, src/x_array.c:663-683
//! `array_set_list`: each writes the garray's points and redraws, with no DSP-sort dependence), so the queue's table
//! cells hold the same points as Pd's table whichever canvas holds the writer. A reader the queue does not build over
//! a written table (`PD_MTAB_UNBUILT_READERS`) keeps its own refusal there. hvcc mode is unchanged. Each patch is run
//! on the queue's reference machine (48 kHz).
use super::*;
use crate::control::{desugar_gui, ControlPlan, QueuePlan, TVal};
use crate::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// A signal sub-patch `[pd sig]` (`inlet~ -> *~ 0.5 -> outlet~`) between a root `osc~ 220` and `dac~`, as root boxes
/// 0-2 (their two connections come after `body`'s); `body` adds root boxes 3 on and its own connections.
fn with_sig(body: &str) -> String {
    format!(
        "#N canvas 0 0 400 300 10;\n#X obj 0 0 osc~ 220;\n#N canvas 0 0 400 300 sig 0;\n#X obj 0 0 inlet~;\n\
         #X obj 0 0 *~ 0.5;\n#X obj 0 0 outlet~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X restore 0 0 pd sig;\n\
         #X obj 0 0 dac~;\n{}#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n",
        body
    )
}

fn pt(text: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

fn build(p: &Patch) -> Result<Option<ControlPlan>, Diag> {
    ControlPlan::build(&desugar_gui(p))
}

fn queue(p: &Patch) -> QueuePlan {
    build(p)
        .unwrap_or_else(|e| panic!("{:?}: {}", p.compat, e))
        .expect("engaged")
        .queue
        .expect("a run-time queue plan")
}

/// The print lines of the queue plan's reference machine over `samples` samples, as `label: atoms`.
fn qprints(p: &Patch, samples: u64) -> Vec<String> {
    queue(p)
        .run(48000.0, samples)
        .into_iter()
        .map(|(_, label, atoms)| {
            let v: Vec<String> = atoms
                .iter()
                .map(|a| match a {
                    TVal::F(f) => format!("{}", f),
                    a => format!("{:?}", a),
                })
                .collect();
            format!("{}: {}", label, v.join(" "))
        })
        .collect()
}

/// A run-time writer in a control-only sub-patch beside the signal sub-patch: `[pd w]` holds `table tw 4`, a
/// `metro 1` counter that writes `i * 0.5` at point `i mod 4` and reads it back through a `tabread` in the same
/// sub-patch, to `print rd`. Each tick writes, then reads, as Pd's `t f f f` orders it.
#[test]
fn a_run_time_writer_in_a_control_sub_patch_is_built() {
    let text = with_sig(
        "#N canvas 0 0 400 300 w 0;\n#X obj 0 0 table tw 4;\n#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n\
         #X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 mod 4;\n#X obj 0 0 t f f f;\n#X obj 0 0 * 0.5;\n\
         #X obj 0 0 tabwrite tw;\n#X obj 0 0 tabread tw;\n#X obj 0 0 print rd;\n#X connect 1 0 2 0;\n\
         #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 3 1;\n#X connect 3 0 5 0;\n#X connect 5 0 6 0;\n\
         #X connect 6 2 8 1;\n#X connect 6 1 7 0;\n#X connect 7 0 8 0;\n#X connect 6 0 9 0;\n\
         #X connect 9 0 10 0;\n#X restore 0 0 pd w;\n",
    );
    for m in PD_MODES {
        let p = pt(&text, m);
        // Four 64-sample ticks (5.33 ms): metro ticks at 0 .. 5 ms, indices 0, 1, 2, 3, 0, 1.
        assert_eq!(
            qprints(&p, 256),
            ["rd: 0", "rd: 0.5", "rd: 1", "rd: 1.5", "rd: 0", "rd: 0.5"],
            "{:?}",
            m
        );
        assert_eq!(
            queue(&p)
                .mtabs
                .iter()
                .map(|t| (t.0.as_str(), t.2))
                .collect::<Vec<_>>(),
            [("tw", 4)],
            "{:?}",
            m
        );
    }
}

/// A nested writer whose table a root reader reads: the `tabwrite` inside the signal sub-patch, the `tabread` at
/// the root after it (a root `del 1`).
#[test]
fn a_nested_writer_is_read_at_the_root() {
    // `[pd sig]` with a loadbang `[0.75 1( -> tabwrite tr` of its own, beside its signal chain.
    let text = "#N canvas 0 0 400 300 10;\n#X obj 0 0 osc~ 220;\n#N canvas 0 0 400 300 sig 0;\n\
                #X obj 0 0 inlet~;\n#X obj 0 0 *~ 0.5;\n#X obj 0 0 outlet~;\n#X obj 0 0 loadbang;\n\
                #X msg 0 0 0.75 1;\n#X obj 0 0 tabwrite tr;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                #X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X restore 0 0 pd sig;\n#X obj 0 0 dac~;\n\
                #X obj 0 0 table tr 3;\n#X obj 0 0 loadbang;\n#X obj 0 0 del 1;\n#X msg 0 0 0 \\, 1 \\, 2;\n\
                #X obj 0 0 tabread tr;\n#X obj 0 0 print rd;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                #X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n#X connect 7 0 8 0;\n";
    for m in PD_MODES {
        assert_eq!(
            qprints(&pt(text, m), 4800),
            ["rd: 0", "rd: 0.75", "rd: 0"],
            "{:?}",
            m
        );
    }
}

/// `array set` and `array get` / `array sum` inside the signal sub-patch, over a root `array define`: built (the
/// `array` boxes' copy of the nesting rule is gone too).
#[test]
fn array_set_and_its_readers_in_a_signal_sub_patch_are_built() {
    let text = "#N canvas 0 0 400 300 10;\n#X obj 0 0 osc~ 220;\n#N canvas 0 0 400 300 sig 0;\n\
                #X obj 0 0 inlet~;\n#X obj 0 0 *~ 0.5;\n#X obj 0 0 outlet~;\n#X obj 0 0 loadbang;\n\
                #X obj 0 0 t b b b;\n#X msg 0 0 1 2.5 -4;\n#X obj 0 0 array set ta;\n#X obj 0 0 array get ta;\n\
                #X obj 0 0 print g;\n#X obj 0 0 array sum ta;\n#X obj 0 0 print s;\n#X connect 0 0 1 0;\n\
                #X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 4 2 5 0;\n#X connect 5 0 6 0;\n\
                #X connect 4 1 7 0;\n#X connect 7 0 8 0;\n#X connect 4 0 9 0;\n#X connect 9 0 10 0;\n\
                #X restore 0 0 pd sig;\n#X obj 0 0 dac~;\n#X obj 0 0 array define ta 4;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    for m in PD_MODES {
        assert_eq!(
            qprints(&pt(text, m), 64),
            ["g: 1 2.5 -4 0", "s: -0.5"],
            "{:?}",
            m
        );
    }
}

/// Inside a sub-patch, `tabreceive~` over a table a control `tabwrite` there writes passes the control layer (it copies
/// the table's cells, lower eval/tabsig.rs `pd_tabrecv`), and a second writer the queue does not build keeps its own
/// refusal: `tabwrite~` in the place of the `tabreceive~` (the writer's text, not a nesting one).
#[test]
fn a_tabreceive_there_passes_and_a_second_writer_keeps_its_own_refusal() {
    let text = "#N canvas 0 0 400 300 10;\n#X obj 0 0 osc~ 220;\n#N canvas 0 0 400 300 sig 0;\n\
                #X obj 0 0 inlet~;\n#X obj 0 0 *~ 0.5;\n#X obj 0 0 outlet~;\n#X obj 0 0 loadbang;\n\
                #X msg 0 0 0.75 1;\n#X obj 0 0 tabwrite tq;\n#X obj 0 0 tabreceive~ tq;\n#X obj 0 0 +~;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 7 0;\n#X connect 6 0 7 1;\n#X connect 7 0 2 0;\n\
                #X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X restore 0 0 pd sig;\n#X obj 0 0 dac~;\n\
                #X obj 0 0 table tq 64;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    let second = text
        .replace("#X obj 0 0 tabreceive~ tq;", "#X obj 0 0 tabwrite~ tq;")
        .replace("#X connect 6 0 7 1;", "#X connect 1 0 6 0;");
    for m in PD_MODES {
        build(&pt(text, m)).unwrap_or_else(|e| panic!("{:?}: {}", m, e));
        let e = match build(&pt(&second, m)) {
            Err(e) => e,
            Ok(_) => panic!("{:?}: expected a refusal", m),
        };
        assert!(
            e.text().contains("`tabwrite~` (node")
                && e.text().contains("a second writer")
                && !e.text().contains("inside a signal sub-patch"),
            "{:?}: {}",
            m,
            e
        );
    }
}

/// hvcc mode never took the pd modes' nesting rule: the nested `tabwrite` of
/// [`a_run_time_writer_in_a_control_sub_patch_is_built`]'s patch is hvcc mode's own table (`bq_hv_mtab_init`).
#[test]
fn hvcc_mode_is_unchanged() {
    let text = with_sig(
        "#N canvas 0 0 400 300 w 0;\n#X obj 0 0 table tw 4;\n#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n\
         #X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 mod 4;\n#X obj 0 0 t f f f;\n#X obj 0 0 * 0.5;\n\
         #X obj 0 0 tabwrite tw;\n#X obj 0 0 tabread tw;\n#X obj 0 0 print rd;\n#X connect 1 0 2 0;\n\
         #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 3 1;\n#X connect 3 0 5 0;\n#X connect 5 0 6 0;\n\
         #X connect 6 2 8 1;\n#X connect 6 1 7 0;\n#X connect 7 0 8 0;\n#X connect 6 0 9 0;\n\
         #X connect 9 0 10 0;\n#X restore 0 0 pd w;\n",
    );
    assert_eq!(
        queue(&pt(&text, CompatMode::Hvcc)).mtabs,
        [("tw".to_string(), 3, 4)]
    );
}
