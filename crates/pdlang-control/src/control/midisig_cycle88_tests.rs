//! Cycle 88 (w1-midisig): B99 (b), host MIDI input / output in a patch whose control part touches the signal graph
//! (quotes 35ea9b65:harness/evidence/midisig-cycle88/hvcc_quotes88.txt MS01-MS21). The audio parity is measured by
//! the hvfmidi suite rows of the m88_ probes (tests/cases/hvfmidi.mk, vs hvcc's own C); these tests pin the
//! plan the rule builds and the refusal texts.

use super::midiin_tests::events;
use super::*;
use crate::pdparse::parse_patch_hvcc as parse_patch;

const HEAD: &str = "#N canvas 0 0 100 100 10;\n";

fn build(pd: &str) -> ControlPlan {
    ControlPlan::build(&parse_patch(&format!("{}{}", HEAD, pd)).expect("parses"))
        .expect("lowers")
        .expect("engaged")
}
fn err(pd: &str) -> String {
    ControlPlan::build(&parse_patch(&format!("{}{}", HEAD, pd)).expect("parses"))
        .expect_err("refused")
}
fn trace(q: &QueuePlan, ev: &str) -> Vec<String> {
    q.run_host(48000.0, &events(ev))
        .0
        .into_iter()
        .map(|(ts, l, a)| {
            let s: Vec<String> = a
                .iter()
                .map(|x| match x {
                    TVal::Bang => "bang".into(),
                    TVal::F(f) => format!("{}", f),
                    TVal::S(s) => s.clone(),
                })
                .collect();
            format!(
                "[@ {:.3}] {}: {}",
                ts as f64 * 1000.0 / 48000.0,
                l,
                s.join(" ")
            )
        })
        .collect()
}
fn hash(n: &str) -> String {
    format!("{:08x}", hv_hash_str(n))
}

/// Rule (MS02 MS06 MS13-MS16): each of the 8 MIDI input objects, and a user `[r __hv_<x>in]`, driving a signal
/// target the host-parameter path drives is lowered on the run-time queue WITH the signal cells: `osc~` / `phasor~`
/// frequency (an osc cell / a queue-driven phasor), a message-driven `sig~` and a control-fed signal binop inlet (a
/// sig cell), `line~` and `lop~` (their queue targets).
#[test]
fn midi_input_into_each_signal_target_lowers() {
    let osc = |src: &str| {
        format!(
            "#X obj 0 0 {};\n#X obj 0 30 osc~;\n#X obj 0 60 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            src
        )
    };
    for src in [
        "notein",
        "ctlin",
        "bendin",
        "pgmin",
        "touchin",
        "polytouchin",
        "midiin",
        "midirealtimein",
    ] {
        let p = build(&osc(src));
        assert!(
            p.queue.is_some() && !p.oscs.is_empty(),
            "{}: osc~ frequency",
            src
        );
    }
    let p = build(&osc("r __hv_notein"));
    assert!(p.queue.is_some() && !p.oscs.is_empty(), "user receiver");
    // sig~ and a control-fed *~ right inlet (pd2hv's var): sig cells.
    let p = build("#X obj 0 0 bendin;\n#X obj 0 30 sig~;\n#X obj 0 60 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n");
    assert!(!p.sigs.is_empty(), "sig~");
    // (after lower's front-end rewrite `insert_binop_vars`, as build_graph_module runs it)
    let raw = parse_patch(&format!(
        "{}#X obj 0 0 midiin;\n#X obj 90 0 osc~ 220;\n#X obj 90 30 *~;\n#X obj 90 60 dac~;\n#X connect 0 0 2 1;\n\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        HEAD
    ))
    .expect("parses");
    let p = ControlPlan::build(&insert_binop_vars(&raw))
        .expect("lowers")
        .expect("engaged");
    assert!(!p.sigs.is_empty(), "*~ var");
    // phasor~ (a queue-driven __phasor_k~f), line~, lop~ cutoff.
    for (pd, what) in [
        ("#X obj 0 0 polytouchin;\n#X obj 0 30 phasor~;\n#X obj 0 60 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n", "phasor~"),
        ("#X obj 0 0 pgmin;\n#X msg 0 30 \\$1 10;\n#X obj 0 60 line~;\n#X obj 0 90 dac~;\n#X connect 0 0 1 0;\n\
          #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n", "line~"),
        ("#X obj 0 0 touchin;\n#X obj 90 0 osc~ 1000;\n#X obj 90 30 lop~;\n#X obj 90 60 dac~;\n#X connect 0 0 2 1;\n\
          #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n", "lop~"),
    ] {
        assert!(build(pd).queue.is_some(), "{}", what);
    }
}

/// Rule (MS02 MS05 MS10): the coupled patch's queue still delivers the host message to every receiver of the name
/// in hvcc's order: notein -> mtof -> (osc~, print) prints mtof's value at the message's timestamp.
#[test]
fn coupled_midi_trace_is_the_queue_trace() {
    let p = build(
        "#X obj 0 0 notein;\n#X obj 0 30 mtof;\n#X obj 0 60 osc~;\n#X obj 0 90 dac~;\n#X obj 90 60 print N;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 1 0 4 0;\n",
    );
    let q = p.queue.as_ref().expect("queue");
    assert_eq!(
        trace(
            q,
            &format!("send {} 0.5 69 100 0\nprocess 64\n", hash("__hv_notein"))
        ),
        ["[@ 0.500] N: 440"]
    );
}

/// Rule: MIDI OUTPUT beside a signal path (r55_02, MS19-MS21) lowers, and the host send is still a host send.
#[test]
fn midi_output_beside_a_signal_path_lowers() {
    let p = build(
        "#X obj 0 0 loadbang;\n#X msg 0 30 60 100;\n#X obj 0 60 noteout;\n#X obj 90 30 osc~;\n#X obj 90 60 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 3 0;\n#X connect 3 0 4 0;\n",
    );
    let q = p.queue.as_ref().expect("queue");
    assert!(q.has_host_send() && !p.oscs.is_empty());
}

/// Rule: a coupling the host-parameter path does not lower is refused with a TRUE text naming the MIDI node and the
/// first failing edge (env~ signal -> control; bp~'s q inlet), and hvcc's own error comes first for a binop inlet
/// fed by a signal AND a control edge (HLangBinop 'm', quotes 844c83ab:harness/testdata/paramsig-cycle59/hvcc_quotes.txt [V2]). Text priority: a MIDI input
/// object's text, else the user receiver's, else the output object's.
#[test]
fn midi_coupling_refusals_are_true() {
    let e = err(
        "#X obj 0 0 notein;\n#X obj 0 30 mtof;\n#X obj 0 60 osc~;\n#X obj 0 90 dac~;\n#X obj 90 90 env~;\n\
         #X obj 90 120 print E;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 4 0;\n\
         #X connect 4 0 5 0;\n",
    );
    assert!(
        e.contains(MIDI_SIGNAL_REFUSAL)
            && e.contains("`notein` (node 0)")
            && e.contains(
                "a signal -> control edge: `env~` (node 4) outlet 0 -> `print` (node 5) inlet 0"
            ),
        "{}",
        e
    );
    let e = err(
        "#X obj 0 0 r __hv_ctlin;\n#X obj 90 0 osc~ 500;\n#X obj 0 30 bp~ 1000 2;\n#X obj 0 60 dac~;\n\
         #X connect 0 0 2 2;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
    );
    assert!(
        e.contains(MIDI_RECV_SIGNAL_REFUSAL)
            && e.contains("`r` (node 0)")
            && e.contains("a control edge into a signal object the queue does not drive: `r` (node 0) outlet 0 -> `bp~` (node 2) inlet 2"),
        "{}",
        e
    );
    let e = err(
        "#X obj 0 0 notein;\n#X obj 90 0 osc~ 300;\n#X obj 0 30 *~;\n#X obj 0 60 dac~;\n#X connect 0 0 2 0;\n\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
    );
    assert!(e.contains(MIXED_INLET_REFUSAL), "{}", e);
    let e = err(
        "#X obj 0 0 loadbang;\n#X msg 0 30 60 100;\n#X obj 0 60 noteout;\n#X obj 90 30 osc~ 440;\n#X obj 90 60 dac~;\n\
         #X obj 200 60 env~;\n#X obj 200 90 print e;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n\
         #X connect 3 0 5 0;\n#X connect 5 0 6 0;\n",
    );
    assert!(
        e.contains(MIDI_OUT_SIGNAL_REFUSAL) && e.contains("`noteout` (node 2)"),
        "{}",
        e
    );
    // The texts no longer claim the queue is control-only (B99 (b)).
    for t in [
        MIDI_SIGNAL_REFUSAL,
        MIDI_RECV_SIGNAL_REFUSAL,
        MIDI_OUT_SIGNAL_REFUSAL,
    ] {
        assert!(!t.contains("control-only"), "{}", t);
    }
}

/// Rule: a DECOUPLED MIDI patch keeps cycle 54's plan (no signal cells, no queue-driven phasors).
#[test]
fn decoupled_midi_plan_unchanged() {
    let p = build(
        "#X obj 0 0 notein;\n#X obj 0 30 print n;\n#X obj 90 0 osc~ 440;\n#X obj 90 30 dac~;\n#X connect 0 0 1 0;\n\
         #X connect 2 0 3 0;\n",
    );
    assert!(p.queue.is_some() && p.sigs.is_empty() && p.oscs.is_empty() && p.phasors.is_empty());
}
