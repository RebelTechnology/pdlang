//! Cycle 97 (w2-hpsig, BACKLOG B70 / B-OP7): control edges into signal objects of a host-parameter / queue patch -- a `lop~` signal
//! inlet 0 (TralfamadorianDelay), a `sig~` var set by a `snapshot~` (_LICH_2LFO_GATER) and `line`'s surplus creation args
//! (_LICH_Margot_Chorus). Quotes: `35ea9b65:harness/evidence/hpsig-cycle97/hvcc_quotes97.txt` (HP01-HP05 line, HP10-HP19 sig~ / snapshot~,
//! HP20-HP23 lop~, HP40 signal fan-in). Probes (hvcc native + emcc checked first, then pdlang): `harness/testdata/hpsig-cycle97/probes/`,
//! rows in `harness/forms/paramvec-rows-hpsig.txt` and `harness/forms/sweep-rows-hpsig.txt`.

use super::hvcc_test::parse_patch_file;
use super::*;

fn pp(text: &str) -> Patch {
    parse_patch_file("t.pd", &format!("#N canvas 0 0 100 100 10;\n{}", text)).expect("parses")
}

/// The pipeline order `lower::build_graph_module` uses for the new rewrite: `lop~` control inlets first, then the binop vars.
fn lowered(text: &str) -> Patch {
    desugar_gui(&insert_binop_vars(&expand_lop_controls(&pp(text))))
}

fn build(text: &str) -> Result<Option<ControlPlan>, String> {
    ControlPlan::build(&lowered(text))
}

/// hp97d: a host parameter straight into a `lop~`'s signal inlet 0 (TralfamadorianDelay's `r Orbit1Length -> lop~`).
const LOP_HOST: &str = "#X obj 0 0 r X @hv_param 0 1 0.5;\n#X obj 0 0 lop~ 200;\n#X obj 0 0 osc~ 440;\n#X obj 0 0 *~;\n\
                        #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 3 1;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
                        #X connect 3 0 4 1;\n";

/// HP21: a `lop~` whose inlet 0 has control connections only gets a `var 0` (pdlang's message-driven `sig~ 0`) in front of it, and the
/// control edges are re-pointed to the var.
#[test]
fn a_control_edge_into_lop_inlet_0_gets_a_var() {
    let before = pp(LOP_HOST);
    let after = expand_lop_controls(&before);
    assert_eq!(after.nodes.len(), before.nodes.len() + 1);
    let var = after.nodes.last().unwrap();
    assert_eq!((var.name.as_str(), var.kind), ("sig~", NodeKind::Object));
    let lop = after.nodes.iter().find(|n| n.name == "lop~").unwrap();
    // var -> lop~ inlet 0 is the only edge into inlet 0; the host parameter's edge now ends at the var.
    let into_lop: Vec<&Edge> = after
        .edges
        .iter()
        .filter(|e| e.dst_node == lop.index && e.dst_inlet == 0)
        .collect();
    assert_eq!(into_lop.len(), 1);
    assert_eq!(into_lop[0].src_node, var.index);
    assert!(after
        .edges
        .iter()
        .any(|e| e.src_node == 0 && e.dst_node == var.index && e.dst_inlet == 0));
    assert!(q_lop_input_var(&after, lop));
}

/// A signal edge into inlet 0, a lop~ with no inlet-0 edge, and a patch without a `lop~` are left as they were (HP21 inserts the var
/// only for control-only connections).
#[test]
fn a_signal_or_missing_inlet_0_edge_is_left_alone() {
    let sig = "#X obj 0 0 osc~ 100;\n#X obj 0 0 lop~ 200;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    let none = "#X obj 0 0 lop~ 200;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n";
    let other = "#X obj 0 0 r X @hv_param 0 1 0.5;\n#X obj 0 0 hip~ 200;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    for text in [sig, none, other] {
        let p = pp(text);
        assert_eq!(
            expand_lop_controls(&p).nodes.len(),
            p.nodes.len(),
            "{}",
            text
        );
        assert_eq!(
            expand_lop_controls(&p).edges.len(),
            p.edges.len(),
            "{}",
            text
        );
    }
}

/// The lowered patch takes the queue: one message-driven `sig~` target, no refusal of the lop~ edge.
#[test]
fn a_host_parameter_into_lop_inlet_0_builds_a_queue_plan() {
    let plan = build(LOP_HOST).expect("lowers").expect("a plan");
    assert!(plan.queue.is_some(), "the run-time queue carries the var");
}

/// hp97a: a queue-lowered `snapshot~` (armed by a metro) sets a `sig~` var on the right inlet of a `*~` (_LICH_2LFO_GATER).
const SNAP_SIG: &str = "#X obj 0 0 r Rate @hv_param 0 20 5;\n#X obj 0 0 osc~;\n#X obj 0 0 snapshot~;\n#X obj 0 0 loadbang;\n\
                        #X obj 0 0 metro 10;\n#X obj 0 0 osc~ 440;\n#X obj 0 0 *~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n\
                        #X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 4 0 2 0;\n#X connect 2 0 6 1;\n#X connect 5 0 6 0;\n\
                        #X connect 6 0 7 0;\n#X connect 6 0 7 1;\n";

/// HP16 HP17: the snapshot~'s float is a message scheduled for the next sample, so the pd2hv var in front of the `*~` inlet is
/// a `sig~` target of the queue, and the entry check admits the patch.
#[test]
fn a_snapshot_into_a_sig_var_is_a_queue_target() {
    let p = lowered(SNAP_SIG);
    let sig = p.nodes.iter().find(|n| n.name == "sig~").expect("the var");
    assert!(q_snap_sig_target(&p, sig));
    assert!(c97_snap_sig_entry(&p));
    let plan = ControlPlan::build(&p).expect("lowers").expect("a plan");
    assert!(plan.queue.is_some());
}

/// A `sig~` fed by a SIGNAL source other than a queue-lowered `snapshot~` is still no message-driven target.
#[test]
fn a_signal_edge_into_a_sig_is_no_snapshot_target() {
    let p = pp("#X obj 0 0 osc~ 3;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n");
    let sig = p.nodes.iter().find(|n| n.name == "sig~").unwrap();
    assert!(!q_snap_sig_target(&p, sig));
    assert!(!c97_snap_sig_entry(&p));
}

/// hp97i / hp97j: `line 0 1 500` -- libs/pd/line.pd names `\$1` and `\$2` only, so a third (or fifth) creation arg is never read
/// (HP01-HP05) and the queue path accepts it; master refused it with QUEUE_ARGS_REFUSAL.
#[test]
fn line_surplus_creation_args_are_ignored() {
    for args in ["0 1 500", "0 1 500 7 9", "0 1"] {
        let text = format!(
            "#X obj 0 0 r Mix @hv_param 0 1 0.5;\n#X obj 0 0 pack f 300;\n#X obj 0 0 line {};\n#X obj 0 0 osc~ 220;\n#X obj 0 0 *~;\n\
             #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 4 1;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n",
            args
        );
        let plan = build(&text);
        assert!(plan.is_ok(), "line {}: {:?}", args, plan.err());
    }
    // cycle 100 (w2-qin): `delay` joined `line` (qin_cycle100_tests: libs/pd/delay.pd writes `\$1` only)
    assert_eq!(QUEUE_LINE_EXTRA_ARGS_IGNORED, ["line", "delay"]);
}
