//! hvcc mode lowers `tabplay~` as vanilla Pd's class (a vanilla row of `docs/DESIGN-compat.md`): a message into its
//! inlet 0 takes the run-time queue plan, and its done outlet is a control edge as in Pd. These tests pin the plans
//! in every compat mode.
use super::Patch;
use crate::control::ControlPlan;
use crate::pdparse::{parse_patch, CompatMode};

fn patch(text: &str, mode: CompatMode) -> Patch {
    let mut p = parse_patch(text).expect("parses");
    p.compat = mode;
    p
}

/// A `tabplay~` fed a `bang` from a loadbang chain, signal outlet 0 into `dac~`, done outlet UNCONNECTED, over a
/// patch `table`.
const DONE_UNCONNECTED: &str =
    "#N canvas 0 0 600 400 10;\n#X obj 10 10 loadbang;\n#X msg 10 40 bang;\n\
#X obj 10 90 tabplay~ tpb;\n#X obj 10 140 dac~;\n#X obj 300 100 table tpb 64;\n\
#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n";

/// The same, with the done outlet (outlet 1 of the flattened `tabplay~`) into a `print`.
const DONE_CONNECTED: &str = "#N canvas 0 0 600 400 10;\n#X obj 10 10 loadbang;\n#X msg 10 40 bang;\n\
#X obj 10 90 tabplay~ tpa;\n#X obj 10 140 dac~;\n#X obj 120 120 print done;\n#X obj 300 100 table tpa 64;\n\
#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n#X connect 2 1 4 0;\n";

/// No message into inlet 0 and the done outlet UNCONNECTED: the player never plays (the signal outlet feeds a
/// carrier), the static schedule's patch.
const UNDRIVEN: &str = "#N canvas 0 0 600 400 10;\n#X obj 100 10 sig~ 1;\n#X obj 100 40 *~ 0;\n\
#X obj 10 360 dac~;\n#X obj 10 10 loadbang;\n#X obj 200 150 tabplay~ p145t;\n#X obj 300 100 table p145t 64;\n\
#X connect 0 0 1 0;\n#X connect 1 0 2 1;\n#X connect 4 0 2 0;\n";

/// A census-shaped form: no message into inlet 0, the signal outlet into a carrier and the done outlet into a
/// `print`. Pd's done bang never fires for a player no message started, so the connection is dropped.
const UNDRIVEN_DONE: &str = "#N canvas 0 0 600 400 10;\n#X obj 100 10 sig~ 1;\n#X obj 100 40 *~ 0;\n\
#X obj 10 360 dac~;\n#X obj 10 10 loadbang;\n#X obj 200 150 tabplay~ p145t;\n#X obj 300 100 table p145t 64;\n\
#X obj 70 300 print p145o1;\n#X connect 0 0 1 0;\n#X connect 1 0 2 1;\n#X connect 4 0 2 0;\n#X connect 4 1 6 0;\n";

const MODES: [CompatMode; 3] = [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang];

#[test]
fn every_mode_lowers_a_message_into_tabplays_inlet() {
    for mode in MODES {
        let r = ControlPlan::build(&patch(DONE_UNCONNECTED, mode));
        assert!(
            r.is_ok(),
            "{:?} should lower a message-driven tabplay~: {:?}",
            mode,
            r
        );
    }
}

#[test]
fn every_mode_lowers_the_done_outlet_into_a_control_object() {
    for mode in MODES {
        let r = ControlPlan::build(&patch(DONE_CONNECTED, mode));
        assert!(
            r.is_ok(),
            "{:?} should lower a done-connected tabplay~: {:?}",
            mode,
            r
        );
    }
}

#[test]
fn hvcc_mode_message_driven_tabplay_takes_the_run_time_queue() {
    // The same plan kind in hvcc mode as in the pd modes: a run-time queue holding the player's command cells.
    for mode in MODES {
        let plan = ControlPlan::build(&patch(DONE_UNCONNECTED, mode))
            .expect("lowers")
            .expect("a plan");
        let q = plan
            .queue
            .as_ref()
            .unwrap_or_else(|| panic!("{:?} has no run-time queue", mode));
        assert_eq!(
            q.tabp_cells.len(),
            1,
            "{:?}: one queue-driven tabplay~",
            mode
        );
    }
}

#[test]
fn an_undriven_tabplay_keeps_the_static_schedule_in_every_mode() {
    // No message starts the player: no queue, and the done outlet's connection is dropped (Pd sets no clock while
    // `npoints <= phase`), in every compat mode.
    for text in [UNDRIVEN, UNDRIVEN_DONE] {
        for mode in MODES {
            match ControlPlan::build(&patch(text, mode)) {
                Ok(Some(plan)) => assert!(
                    plan.queue.is_none(),
                    "{:?} built a queue for an undriven tabplay~",
                    mode
                ),
                Ok(None) => panic!("{:?} built no plan for an undriven tabplay~", mode),
                Err(e) => panic!("{:?} should lower an undriven tabplay~: {}", mode, e),
            }
        }
    }
}
