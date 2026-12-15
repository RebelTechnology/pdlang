//! The pd modes' queue fallback (`ControlPlan::queue_fallback`): a static-schedule refusal of a box's class is built on
//! the run-time control queue with a `queue-fallback` warning; a refusal the build modelling the lifted classes gives
//! a cause of its own (about a message) stays refused, and hvcc mode is unchanged.
use super::Patch;
use crate::control::warn;
use crate::control::ControlPlan;
use crate::pdparse::{parse_patch, CompatMode};
use pdlang_front::diag::Diag;

fn patch(text: &str, mode: CompatMode) -> Patch {
    let mut p = parse_patch(text).expect("parses");
    p.compat = mode;
    p
}

/// A loadbang `[f 3]` sets the gain of an `osc~ 220`; an unfed `tgl` (user input only) is wired into the `f`.
const TGL_INTO_F: &str = "#N canvas 0 0 600 400 10;\n#X obj 10 10 loadbang;\n\
#X obj 100 10 tgl 15 0 empty empty empty 17 7 0 10 #fcfcfc #000000 #000000 0 1;\n#X obj 10 40 f 3;\n\
#X obj 10 70 sig~;\n#X obj 100 70 osc~ 220;\n#X obj 10 100 *~;\n#X obj 10 130 dac~;\n\
#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n#X connect 3 0 5 1;\n\
#X connect 5 0 6 0;\n";

/// A loadbang `[3 4(` into `[select 3]`, whose reject outlet sets a `sig~`: Pd spreads the list (4 sets the case
/// first), the queue does not, so the build modelling the lifted classes refuses it with a cause of its own.
const SELECT_LIST: &str = "#N canvas 0 0 600 400 10;\n#X obj 10 10 loadbang;\n#X msg 10 40 3 4;\n\
#X obj 10 70 select 3;\n#X obj 10 100 sig~;\n#X obj 10 130 dac~;\n\
#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 1 3 0;\n#X connect 3 0 4 0;\n";

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// Is `got` (a [`ControlPlan::build`]) the queue fallback's: the run-time queue's plan with one `queue-fallback`
/// warning? The other control tests read their moved pins through it.
pub(crate) fn fell_back(got: &Result<Option<ControlPlan>, Diag>) -> bool {
    matches!(got, Ok(Some(p)) if p.queue.is_some()
        && p.warnings.iter().filter(|w| w.name == warn::QUEUE_FALLBACK).count() == 1)
}

#[test]
fn a_class_level_refusal_builds_on_the_queue_with_the_warning() {
    for mode in PD_MODES {
        let p = patch(TGL_INTO_F, mode);
        let plan = ControlPlan::build(&p)
            .unwrap_or_else(|e| panic!("{:?}: refused: {}", mode, e))
            .expect("a plan");
        assert!(plan.queue.is_some(), "{:?}: not the queue's plan", mode);
        let fb: Vec<_> = plan
            .warnings
            .iter()
            .filter(|w| w.name == warn::QUEUE_FALLBACK)
            .collect();
        assert_eq!(fb.len(), 1, "{:?}: {:?}", mode, plan.warnings);
        let w = fb[0];
        assert!(
            w.text.starts_with("control: `tgl` (node "),
            "{:?}: {}",
            mode,
            w.text
        );
        assert!(
            w.text.ends_with(&format!(
                "): built on the run-time control queue: {}",
                warn::STATIC_RUNTIME_INPUT
            )),
            "{:?}: {}",
            mode,
            w.text
        );
        assert!(w.node.is_some(), "{:?}: no node", mode);
    }
}

#[test]
fn hvcc_mode_keeps_the_class_level_refusal() {
    let p = patch(TGL_INTO_F, CompatMode::Hvcc);
    let e = ControlPlan::build(&p).expect_err("hvcc mode refuses it");
    assert!(e.text().contains(warn::STATIC_RUNTIME_INPUT), "{}", e);
    assert!(!e.text().contains("run-time control queue"), "{}", e);
}

#[test]
fn a_lift_build_refusal_of_its_own_stays_refused() {
    for mode in PD_MODES {
        let p = patch(SELECT_LIST, mode);
        let e = ControlPlan::build(&p).expect_err("stays refused");
        assert!(
            e.text().ends_with(warn::STATIC_VALUE_COMPUTATION),
            "{:?}: {}",
            mode,
            e
        );
        let lift = ControlPlan::take_lift_verdict();
        match lift {
            Some(Err(le)) => assert!(le.text().contains("`select`"), "{:?}: {}", mode, le),
            other => panic!("{:?}: lift verdict {:?}", mode, other),
        }
    }
}

/// `loadbang -> [MSG( -> [CLASS]`, its outlet `out` into a `sig~` setting the gain of an `osc~ 220`, its outlet 0
/// into a `print`.
fn chain(msg: &str, class: &str, out: usize) -> String {
    format!(
        "#N canvas 0 0 600 400 10;\n#X obj 10 10 loadbang;\n#X msg 10 40 {};\n#X obj 10 70 {};\n\
#X obj 10 100 sig~;\n#X obj 10 130 print P;\n#X obj 100 100 osc~ 220;\n#X obj 10 160 *~;\n#X obj 10 190 dac~;\n\
#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 {} 3 0;\n#X connect 2 0 4 0;\n#X connect 3 0 6 1;\n\
#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n",
        msg, class, out
    )
}

/// `loadbang -> [t b b]`: `[RIGHT(` into `[CLASS]`'s right inlet, then `[LEFT(` into its left; its outlet 0 into a
/// `sig~` setting the gain of an `osc~ 220`.
fn right_then_left(right: &str, left: &str, class: &str) -> String {
    format!(
        "#N canvas 0 0 600 400 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 t b b;\n#X msg 100 70 {};\n\
#X msg 10 70 {};\n#X obj 10 100 {};\n#X obj 10 130 sig~;\n#X obj 100 130 osc~ 220;\n#X obj 10 160 *~;\n\
#X obj 10 190 dac~;\n#X connect 0 0 1 0;\n#X connect 1 1 2 0;\n#X connect 1 0 3 0;\n#X connect 2 0 4 1;\n\
#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 7 1;\n#X connect 6 0 7 0;\n#X connect 7 0 8 0;\n",
        right, left, class
    )
}

/// The one `queue-fallback` warning of a build that fell back, else a panic naming the mode and the result.
fn fallback_text(body: &str, mode: CompatMode) -> String {
    let got = ControlPlan::build(&patch(body, mode));
    assert!(fell_back(&got), "{:?}: {:?}", mode, got.as_ref().err());
    let plan = got.unwrap().unwrap();
    plan.warnings
        .iter()
        .find(|w| w.name == warn::QUEUE_FALLBACK)
        .map(|w| w.text.clone())
        .unwrap()
}

/// A message Pd's `sig~` has no method for (a bang, an empty list, a symbol, another selector) reaches a `sig~`
/// past a box the static schedule refuses by its class: the queue drops it where Pd posts the error, so the patch
/// builds on the queue with a warning naming Pd's post, whether the lift build refuses that message by its own
/// cause or not.
#[test]
fn a_message_sig_has_no_method_for_builds_with_the_post_named() {
    let until = chain("1", "until", 0);
    let shapes: [(&str, String, &str); 7] = [
        ("until", until, "bang"),
        ("list", chain("1", "list split 1", 1), "bang"),
        ("list", chain("bang", "list append", 0), "bang"),
        ("unpack", chain("list foo 3", "unpack s 0", 0), "symbol"),
        ("spigot", chain("symbol x", "spigot 1", 0), "symbol"),
        ("route", chain("3 x", "route 3", 0), "x"),
        ("route", right_then_left("7 8", "3", "route 3"), "bang"),
    ];
    for mode in PD_MODES {
        for (class, body, sel) in &shapes {
            let t = fallback_text(body, mode);
            let want = format!(
                "built on the run-time control queue: {}; Pd posts `sig~: no method for '{}'` here; the \
                 queue drops the message",
                warn::STATIC_VALUE_COMPUTATION,
                sel
            );
            assert!(
                t.starts_with(&format!("control: `{}` (node ", class)) && t.ends_with(&want),
                "{:?} {}: {}",
                mode,
                class,
                t
            );
        }
    }
}

/// The shapes where the queue's values differ from Pd's keep the refusal, the lift build refusing each by its own
/// cause: `[select 3]` given `3 4` (its reject outlet into the `sig~`, and its match outlet, a bang only, beside a
/// `print` of the reject outlet), `[moses 3]` given `1 2` (Pd sets the threshold to 2), a list into `spigot`'s right
/// inlet (the queue opens it, Pd posts and stays closed).
#[test]
fn the_shapes_whose_values_differ_stay_refused() {
    let sel_match = "#N canvas 0 0 600 400 10;\n#X obj 10 10 loadbang;\n#X msg 10 40 3 4;\n\
#X obj 10 70 select 3;\n#X obj 10 100 sig~;\n#X obj 10 130 dac~;\n#X obj 100 100 print R;\n\
#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 1 5 0;\n#X connect 3 0 4 0;\n";
    let shapes = [
        ("select", SELECT_LIST.to_string()),
        ("select", sel_match.to_string()),
        ("moses", chain("1 2", "moses 3", 0)),
        ("spigot", right_then_left("1 2", "3", "spigot")),
    ];
    for mode in PD_MODES {
        for (class, body) in &shapes {
            let e = ControlPlan::build(&patch(body, mode)).expect_err("stays refused");
            assert!(
                e.text()
                    .starts_with(&format!("control: `{}` (node ", class))
                    && e.text().ends_with(warn::STATIC_VALUE_COMPUTATION),
                "{:?} {}: {}",
                mode,
                class,
                e
            );
        }
    }
}

/// A loadbang `metro` counter whose bangs reach a bang box's receive name, its `f` saved before (`first`) or after
/// (`last`) its `metro`: both take the run-time queue with no `queue-fallback` warning, in the three modes.
#[test]
fn a_metro_counter_takes_one_route_whatever_its_boxes_order() {
    let first = "#N canvas 0 0 900 700 10;\n#X obj 20 20 osc~ 440;\n#X obj 20 50 *~ 0.1;\n#X obj 20 80 dac~;\n\
#X obj 20 110 bng 15 250 50 0 pcrg-st pcrg-rt empty 17 7 0 10 -262144 -1 -1;\n#X obj 20 140 f;\n\
#X obj 20 170 + 1;\n#X obj 20 200 loadbang;\n#X msg 20 230 bang;\n#X obj 20 260 s pcrg-rt;\n\
#X obj 20 290 metro 500;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n#X connect 4 0 5 0;\n\
#X connect 5 0 4 1;\n#X connect 4 0 7 0;\n#X connect 6 0 9 0;\n#X connect 7 0 8 0;\n#X connect 9 0 4 0;\n";
    let last = "#N canvas 0 0 900 700 10;\n#X obj 20 20 osc~ 440;\n#X obj 20 50 *~ 0.1;\n#X obj 20 80 dac~;\n\
#X obj 20 110 loadbang;\n#X obj 20 140 metro 500;\n\
#X obj 20 170 bng 15 250 50 0 pcrg-st pcrg-rt empty 17 7 0 10 -262144 -1 -1;\n#X obj 20 200 f;\n\
#X obj 20 230 + 1;\n#X msg 20 260 bang;\n#X obj 20 290 s pcrg-rt;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
#X connect 1 0 2 1;\n#X connect 6 0 7 0;\n#X connect 7 0 6 1;\n#X connect 6 0 8 0;\n#X connect 3 0 4 0;\n\
#X connect 8 0 9 0;\n#X connect 4 0 6 0;\n";
    for mode in [CompatMode::Libpd, CompatMode::Pdlang, CompatMode::Hvcc] {
        for (order, body) in [("first", first), ("last", last)] {
            let got = ControlPlan::build(&patch(body, mode));
            match &got {
                Ok(Some(p)) => {
                    assert!(p.queue.is_some(), "{:?} {}: not the queue", mode, order);
                    assert!(
                        !p.warnings.iter().any(|w| w.name == warn::QUEUE_FALLBACK),
                        "{:?} {}: {:?}",
                        mode,
                        order,
                        p.warnings
                    );
                }
                other => panic!("{:?} {}: {:?}", mode, order, other.as_ref().err()),
            }
        }
    }
}

#[test]
fn only_an_exact_class_level_text_is_one() {
    assert_eq!(
        super::class_level_refusal(&format!(
            "control: `tgl` (node 2): {}",
            warn::STATIC_RUNTIME_INPUT
        )),
        Some(warn::STATIC_RUNTIME_INPUT)
    );
    for e in [
        format!(
            "control: `tgl` (node 2): {}; the run-time control queue refuses it: x",
            warn::STATIC_RUNTIME_INPUT
        ),
        format!("control: `tgl` (node x): {}", warn::STATIC_RUNTIME_INPUT),
        format!("`tgl` (node 2): {}", warn::STATIC_RUNTIME_INPUT),
        "control: `select` (node 2): a bang, a list or a symbol into `select` is not modelled by the static \
         loadbang schedule"
            .to_string(),
    ] {
        assert_eq!(super::class_level_refusal(&e), None, "{}", e);
    }
    for t in warn::STATIC_CLASS_REFUSALS {
        assert_eq!(
            super::class_level_refusal(&format!("control: `x` (node 0): {}", t)),
            Some(*t)
        );
    }
}
