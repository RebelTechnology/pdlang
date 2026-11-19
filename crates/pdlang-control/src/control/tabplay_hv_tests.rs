//! hvcc-mode `tabplay~` is still refused, with a sharpened refusal that names the two pieces one design needs (a
//! run-time-queue signal target and the `__tabread_stoppable~f` player) and B97 for the done outlet. These tests pin
//! the sharpened text so a later cycle that lands piece (a) and (b) has to update them deliberately. libpd / pdlang
//! mode lower `tabplay~` and are unaffected.
use super::Patch;
use super::{HV_TABPLAY_DONE_REFUSAL, HV_TABPLAY_INLET_REFUSAL};
use crate::control::ControlPlan;
use crate::pdparse::{parse_patch, CompatMode};

fn patch(text: &str, mode: CompatMode) -> Patch {
    let mut p = parse_patch(text).expect("parses");
    p.compat = mode;
    p
}

/// A `tabplay~` fed a `bang` from a loadbang chain, signal outlet 0 into `dac~`, done outlet UNCONNECTED, over a
/// patch `table`. The driving message into inlet 0 is the first refused edge.
const DONE_UNCONNECTED: &str =
    "#N canvas 0 0 600 400 10;\n#X obj 10 10 loadbang;\n#X msg 10 40 bang;\n\
#X obj 10 90 tabplay~ tpb;\n#X obj 10 140 dac~;\n#X obj 300 100 table tpb 64;\n\
#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n";

/// The same, with the done outlet (outlet 1 of the flattened `tabplay~`) into a `print`.
const DONE_CONNECTED: &str = "#N canvas 0 0 600 400 10;\n#X obj 10 10 loadbang;\n#X msg 10 40 bang;\n\
#X obj 10 90 tabplay~ tpa;\n#X obj 10 140 dac~;\n#X obj 120 120 print done;\n#X obj 300 100 table tpa 64;\n\
#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n#X connect 2 1 4 0;\n";

/// A census-shaped form: no message into inlet 0, the signal outlet into a carrier and the done outlet into a
/// `print`. This is the shape the `vanilla` forms census and `hvcc-scope.tsv` record (the done edge is the first
/// refused edge), so its refusal must name B97.
const CENSUS_DONE: &str = "#N canvas 0 0 600 400 10;\n#X obj 100 10 sig~ 1;\n#X obj 100 40 *~ 0;\n\
#X obj 10 360 dac~;\n#X obj 10 10 loadbang;\n#X obj 200 150 tabplay~ p145t;\n#X obj 300 100 table p145t 64;\n\
#X obj 70 300 print p145o1;\n#X connect 0 0 1 0;\n#X connect 1 0 2 1;\n#X connect 4 0 2 0;\n#X connect 4 1 6 0;\n";

#[test]
fn hvcc_mode_refuses_the_message_into_tabplays_inlet_naming_the_two_pieces() {
    let Err(e) = ControlPlan::build(&patch(DONE_UNCONNECTED, CompatMode::Hvcc)) else {
        panic!("hvcc mode built a plan for a message-driven `tabplay~`");
    };
    assert!(e.contains("into `tabplay~` (node 2) inlet 0"), "{}", e);
    assert!(e.contains(HV_TABPLAY_INLET_REFUSAL), "{}", e);
    // It names both pieces of the one design and hvcc's oracle.
    for part in [
        "libs/pd/tabplay~.pd",
        "__tabread_stoppable~f",
        "run-time-queue signal target",
        "HvSignalTabread.c",
        "neither is observable alone",
    ] {
        assert!(HV_TABPLAY_INLET_REFUSAL.contains(part), "{}", part);
    }
    // The generic "signal-only object" symptom is no longer the diagnostic.
    assert!(
        !e.contains("a message edge into a signal-only object"),
        "{}",
        e
    );
}

#[test]
fn hvcc_mode_names_b97_for_the_done_edge() {
    // The census-shaped form (no inlet-0 message) refuses on the done edge first.
    let Err(e) = ControlPlan::build(&patch(CENSUS_DONE, CompatMode::Hvcc)) else {
        panic!("hvcc mode built a plan for a done-connected `tabplay~`");
    };
    assert!(
        e.contains("signal edge from `tabplay~` (node 4) outlet 1"),
        "{}",
        e
    );
    assert!(e.contains(HV_TABPLAY_DONE_REFUSAL), "{}", e);
    // B97 leads the done refusal so the census row's first wrapped line names it.
    assert!(
        HV_TABPLAY_DONE_REFUSAL.starts_with("B97"),
        "{}",
        HV_TABPLAY_DONE_REFUSAL
    );
    for part in [
        "__tabread_stoppable~f",
        "in-block sample stamp",
        "__hv_bang~",
    ] {
        assert!(HV_TABPLAY_DONE_REFUSAL.contains(part), "{}", part);
    }
    // The generic "control that reads a signal" symptom is no longer the diagnostic.
    assert!(
        !e.contains("control that reads a signal is outside the static loadbang schedule"),
        "{}",
        e
    );
}

#[test]
fn done_connected_driven_shape_refuses_the_inlet_message_first() {
    // With both a driving message into inlet 0 and a connected done outlet, the inlet-0 message is the first refused
    // edge; the done edge (B97) is reached only once (a) and (b) accept the inlet message.
    let Err(e) = ControlPlan::build(&patch(DONE_CONNECTED, CompatMode::Hvcc)) else {
        panic!("hvcc mode built a plan for a done-connected driven `tabplay~`");
    };
    assert!(e.contains("into `tabplay~` (node 2) inlet 0"), "{}", e);
    assert!(e.contains(HV_TABPLAY_INLET_REFUSAL), "{}", e);
}

#[test]
fn libpd_and_pdlang_modes_still_lower_the_done_unconnected_shape() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let r = ControlPlan::build(&patch(DONE_UNCONNECTED, mode));
        assert!(
            r.is_ok(),
            "{:?} should lower a pd-mode tabplay~: {:?}",
            mode,
            r
        );
    }
}
