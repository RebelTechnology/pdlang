//! The pd modes' queue fallback (`ControlPlan::queue_fallback`): a static-schedule refusal of a box's class is built on
//! the run-time control queue with a `queue-fallback` warning; a refusal the build modelling the lifted classes gives
//! a cause of its own (about a message) stays refused, and hvcc mode is unchanged.
use super::Patch;
use crate::control::warn;
use crate::control::ControlPlan;
use crate::pdparse::{parse_patch, CompatMode};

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
pub(crate) fn fell_back(got: &Result<Option<ControlPlan>, String>) -> bool {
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
    assert!(e.contains(warn::STATIC_RUNTIME_INPUT), "{}", e);
    assert!(!e.contains("run-time control queue"), "{}", e);
}

#[test]
fn a_lift_build_refusal_of_its_own_stays_refused() {
    for mode in PD_MODES {
        let p = patch(SELECT_LIST, mode);
        let e = ControlPlan::build(&p).expect_err("stays refused");
        assert!(
            e.ends_with(warn::STATIC_VALUE_COMPUTATION),
            "{:?}: {}",
            mode,
            e
        );
        let lift = ControlPlan::take_lift_verdict();
        match lift {
            Some(Err(le)) => assert!(le.contains("`select`"), "{:?}: {}", mode, le),
            other => panic!("{:?}: lift verdict {:?}", mode, other),
        }
    }
}

/// `[1( -> [until] -> [sig~]`: the static schedule refuses `until` by its class, but Pd posts `sig~: no method for
/// 'bang'` for the bang, which the queue drops without the post: it stays refused.
#[test]
fn a_bang_into_sig_stays_refused() {
    let body = "#N canvas 0 0 600 400 10;\n#X obj 10 10 loadbang;\n#X msg 10 40 1;\n#X obj 10 70 until;\n\
#X obj 10 100 sig~;\n#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
#X connect 3 0 4 0;\n";
    for mode in PD_MODES {
        let e = ControlPlan::build(&patch(body, mode)).expect_err("stays refused");
        assert!(
            e.starts_with("control: `until` (node 2): ")
                && e.ends_with(warn::STATIC_VALUE_COMPUTATION),
            "{:?}: {}",
            mode,
            e
        );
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
