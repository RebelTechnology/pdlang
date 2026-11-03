//! Cycle 95 (w1-ctlsig, BACKLOG B70): a control `phasor~` on the run-time queue takes control edges into its PHASE inlet 1 as well
//! as its frequency inlet 0, from any queue route. Quotes: `harness/evidence/ctlsig-cycle95/hvcc_quotes95.txt` (CS02: the form is
//! chosen from inlet 0 alone; CS05: `sPhasor_k_onMessage` inlet 1 sets the phase after hvcc's wrap loops). Probes (hvcc native +
//! emcc checked first, then pdlang): `harness/evidence/ctlsig-cycle95/probes/`, rows in `harness/forms/paramvec-rows-ctlsig.txt`.

use super::*;
use crate::pdtree::parse_patch_file;

fn pp(text: &str) -> Patch {
    parse_patch_file("t.pd", &format!("#N canvas 0 0 100 100 10;\n{}", text)).expect("parses")
}

fn build(text: &str) -> Result<Option<ControlPlan>, String> {
    ControlPlan::build(&desugar_gui(&pp(text)))
}

/// ACID_Groovebox's shape: a host parameter -> `t f b` -> `phasor~` inlet 0, the bang leg -> `[0.5(` -> inlet 1.
const ACID_SHAPE: &str = "#X obj 0 0 r Freq @hv_param 0 2000 100;\n#X obj 0 0 t f b;\n#X msg 0 0 0.5;\n#X obj 0 0 phasor~;\n\
                          #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 3 0;\n#X connect 1 1 2 0;\n#X connect 2 0 3 1;\n\
                          #X connect 3 0 4 0;\n#X connect 3 0 4 1;\n";

#[test]
fn a_phase_edge_keeps_the_phasor_a_queue_target() {
    let p = pp(ACID_SHAPE);
    let ph = p.nodes.iter().find(|n| n.name == "phasor~").unwrap();
    assert!(
        q_phasor_target(&p, ph),
        "inlet 0 and inlet 1 are both control edges"
    );
    assert!(q_has_phase_edge(&p, ph));
    assert!(q_sig_target(&p, ph));
    assert!(param_coupling_ok(&p));
    assert!(param_coupling_failures(&p).is_empty());
}

/// Inlet 1 only (the frequency stays the creation argument, `__phasor_k~f` all the same, CS02).
#[test]
fn a_phase_edge_alone_is_a_target() {
    let p = pp("#X obj 0 0 r Rst @hv_event;\n#X msg 0 0 0.25;\n#X obj 0 0 phasor~ 200;\n#X obj 0 0 dac~;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n");
    let ph = p.nodes.iter().find(|n| n.name == "phasor~").unwrap();
    assert!(q_phasor_target(&p, ph) && q_has_phase_edge(&p, ph));
}

/// A SIGNAL edge into either inlet, or any edge into another inlet, is no target (the signal-rate form is a different object).
#[test]
fn a_signal_edge_is_no_target() {
    for (src, inlet) in [("sig~ 3", 1), ("sig~ 3", 0), ("osc~ 3", 1)] {
        let p = pp(&format!(
            "#X obj 0 0 {};\n#X obj 0 0 phasor~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 {};\n#X connect 1 0 2 0;\n",
            src, inlet
        ));
        let ph = p.nodes.iter().find(|n| n.name == "phasor~").unwrap();
        assert!(!q_phasor_target(&p, ph), "{} -> inlet {}", src, inlet);
    }
}

#[test]
fn the_acid_shape_takes_the_queue_with_one_phase_cell_pair() {
    let plan = build(ACID_SHAPE).unwrap().expect("a plan");
    let q = plan.queue.expect("a queue plan");
    assert_eq!(q.phasor_nodes.len(), 1);
    assert_eq!(q.osc_cells.len(), 1);
    assert_eq!(
        q.phase_cells.len(),
        1,
        "one (bits, pending) cell pair for the phasor~"
    );
    assert_eq!(q.phase_cells[0].0, q.phasor_nodes[0]);
    assert!(
        q.phase_cells[0].1 > q.osc_cells[0].1,
        "allocated after the increment cell"
    );
}

/// The phase message is a constant: one `SetBits` and the pending flag in the host target's body (no run-time value).
#[test]
fn a_constant_phase_message_sets_bits_and_the_flag() {
    let q = build(ACID_SHAPE).unwrap().unwrap().queue.unwrap();
    let c = q.phase_cells[0].1;
    let uses = |s: &QStmt| matches!(s, QStmt::SetBits { cell, bits } if *cell == c && *bits == 0x8000_0000);
    assert!(
        q.targets.iter().any(|t| t.body.iter().any(uses)),
        "0.5 -> (uint32)(0.5 * 2^32) = 0x80000000 into the phase cell"
    );
}

/// A host float straight into the phase inlet is only known at run time: refused with a true text, not the osc~ text.
#[test]
fn a_run_time_phase_is_refused_with_the_phasor_text() {
    let e = build(
        "#X obj 0 0 r Ph @hv_param 0 1 0.5;\n#X obj 0 0 phasor~ 100;\n#X obj 0 0 dac~;\n#X connect 0 0 1 1;\n#X connect 1 0 2 0;\n",
    )
    .unwrap_err();
    assert!(
        e.contains("the run-time control queue refuses it: control: `phasor~` (node 1): "),
        "{}",
        e
    );
    assert!(e.contains(QUEUE_PHASOR_PHASE_REFUSAL), "{}", e);
    assert!(!e.contains(QUEUE_OSC_PHASE_REFUSAL), "{}", e);
}

/// A constant phase that wraps to exactly 1.0 (2.0: `while (p > 1) p -= 1` stops at 1.0) is undefined in C: refused.
#[test]
fn a_phase_that_wraps_to_one_is_refused() {
    let e = build(
        "#X obj 0 0 r Go @hv_event;\n#X msg 0 0 2;\n#X obj 0 0 phasor~ 100;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 1;\n#X connect 2 0 3 0;\n",
    )
    .unwrap_err();
    assert!(e.contains(QUEUE_PHASOR_PHASE_WRAP_REFUSAL), "{}", e);
}

/// The retired corpus-errors row r60_02 (a metro counter into the frequency, no host input) now takes the queue: the entry
/// `c63_queue_entry` admits a patch with a queue-driven phasor~.
#[test]
fn a_metro_counter_into_a_phasor_takes_the_queue() {
    let text = "#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 * 100;\n#X obj 0 0 phasor~;\n\
                #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n\
                #X connect 2 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 5 0 6 1;\n";
    assert!(c63_queue_entry(&pp(text)));
    let q = build(text)
        .unwrap()
        .expect("a plan")
        .queue
        .expect("a queue plan");
    assert_eq!(q.phasor_nodes.len(), 1);
    assert!(
        q.phase_cells.is_empty(),
        "no edge into inlet 1: no phase cells"
    );
}

/// A host-less patch whose only phasor~ edge is a loadbang message stays on the static schedule (no queue).
#[test]
fn a_loadbang_phasor_stays_static() {
    let plan = build(
        "#X obj 0 0 loadbang;\n#X msg 0 0 220;\n#X obj 0 0 phasor~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 2 0 3 0;\n",
    )
    .unwrap();
    assert!(plan.map(|p| p.queue.is_none()).unwrap_or(true));
}
