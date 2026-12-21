//! Control edges into signal objects of a host-parameter / queue patch -- a `lop~` signal
//! inlet 0 (TralfamadorianDelay), a `sig~` var set by a `snapshot~` (_LICH_2LFO_GATER) and `line`'s surplus creation args
//! (_LICH_Margot_Chorus). Probes (hvcc native + emcc checked first, then pdlang):
//! rows `hvfpar-hp97*-hvcc` of `tests/cases/hvfpar.mk`.

use super::hvcc_test::parse_patch_file;
use super::*;
use pdlang_front::diag::Diag;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;

fn pp(text: &str) -> Patch {
    parse_patch_file("t.pd", &format!("#N canvas 0 0 100 100 10;\n{}", text)).expect("parses")
}

/// The pipeline order `lower::build_graph_module` uses for the new rewrite: `lop~` control inlets first, then the binop vars.
fn lowered(text: &str) -> Patch {
    desugar_gui(&insert_binop_vars(&expand_lop_controls(&pp(text))))
}

fn build(text: &str) -> Result<Option<ControlPlan>, Diag> {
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
        .filter(|e| e.dst_node == lop.index && e.dst_inlet == InletIdx::new(0))
        .collect();
    assert_eq!(into_lop.len(), 1);
    assert_eq!(into_lop[0].src_node, var.index);
    assert!(after.edges.iter().any(|e| e.src_node == NodeId::new(0)
        && e.dst_node == var.index
        && e.dst_inlet == InletIdx::new(0)));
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

// ---- a symbol-only message into a constant-argument biquad~ --------------
//
// hvcc builds `biquad~` from libs/pd/biquad~.pd, where inlet 0's message fans through five `__slice`s into the
// coefficient inlets of `__biquad_k~f`; every receiver (`cBinop_k_onMessage`, `sBiquad_k_onMessage`) acts only
// `if (msg_isFloat(m,0))`, so a non-float leaves the loadbang-seeded creation-arg coefficients unchanged (verified on
// hilbert~'s `clear`). hvcc mode drops such an edge (the filter pdlang already folds
// statically); a float / list message changes a coefficient at run time and stays refused; pd modes keep
// PD_BIQUAD_SET_REFUSAL. hilbert~ itself is the `philbert_abs` rows' patch (tests/cases/hvhilbert.mk); here are the
// top-level biquad~ shapes the same code paths see.

use crate::pdparse::CompatMode;

/// A patch at `mode`, built through the hvcc-mode pipeline (`ControlPlan::build` reads `compat`).
fn build_mode(text: &str, mode: CompatMode) -> Result<Option<ControlPlan>, Diag> {
    let mut p = pp(text);
    p.compat = mode;
    ControlPlan::build(&lowered_mode(&p))
}

fn lowered_mode(p: &Patch) -> Patch {
    desugar_gui(&insert_binop_vars(&expand_lop_controls(p)))
}

const BQ: &str = "biquad~ 0.83774 -0.06338 0.06338 -0.83774 1";

/// `[loadbang] -> [msg BODY] -> biquad~` inlet 0, with a `sig~ 1` into inlet 0 and the output to `dac~`.
fn biquad_msg_patch(body: &str) -> String {
    format!(
        "#X obj 0 0 sig~ 1;\n#X obj 0 0 *~ 0;\n#X obj 0 0 dac~;\n#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X obj 0 0 {};\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 1;\n#X connect 0 0 5 0;\n#X connect 5 0 2 0;\n#X connect 3 0 4 0;\n\
         #X connect 4 0 5 0;\n",
        body, BQ
    )
}

/// hvcc mode accepts a symbol-only message (`clear`) fired into a constant-argument biquad~ inlet 0: the message is
/// dropped (a no-op), so the patch lowers exactly as the filter without it.
#[test]
fn hvcc_mode_drops_a_symbol_message_into_biquad_inlet_0() {
    let plan = build_mode(&biquad_msg_patch("clear"), CompatMode::Hvcc);
    assert!(
        plan.is_ok(),
        "clear into biquad~ should lower: {:?}",
        plan.err()
    );
}

/// A float or a list message would change a coefficient at run time (hvcc's `__slice` + `sBiquad_k_onMessage` act on
/// each float): hvcc mode keeps it refused, with the signal-only-object text.
#[test]
fn hvcc_mode_refuses_a_float_or_list_message_into_biquad() {
    for body in ["0.5", "0.1 0.2 0.3 0.4 0.5"] {
        let e = build_mode(&biquad_msg_patch(body), CompatMode::Hvcc)
            .expect_err(&format!("a {} message must stay refused", body));
        assert!(
            e.text().contains("signal-only object `biquad~`"),
            "{}: {}",
            body,
            e
        );
    }
}

/// The pd modes keep the message into biquad~ refused, with the same text they had before (the drop is hvcc only).
#[test]
fn pd_modes_keep_the_biquad_message_refused() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let e = build_mode(&biquad_msg_patch("clear"), mode)
            .expect_err(&format!("{:?}: clear into biquad~ must stay refused", mode));
        assert!(
            e.text().contains("signal-only object `biquad~`"),
            "{:?}: {}",
            mode,
            e
        );
    }
}

/// The drop is biquad~-only: a symbol message into another signal-only object (`rpole~`) stays refused in hvcc mode.
#[test]
fn hvcc_mode_keeps_other_signal_only_objects_refused() {
    let text = "#X obj 0 0 sig~ 1;\n#X obj 0 0 *~ 0;\n#X obj 0 0 dac~;\n#X obj 0 0 loadbang;\n#X msg 0 0 clear;\n\
                #X obj 0 0 rpole~ 0.5;\n#X connect 0 0 1 0;\n#X connect 1 0 2 1;\n#X connect 0 0 5 0;\n\
                #X connect 5 0 2 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n";
    let e = build_mode(text, CompatMode::Hvcc).expect_err("clear into rpole~ must stay refused");
    assert!(e.text().contains("signal-only object `rpole~`"), "{}", e);
}

/// `hv_biquad_drops_ctl_msg` is tight: only hvcc mode, only inlet 0, only a `msg` box of non-float literals, only a
/// constant-argument biquad~.
#[test]
fn hv_biquad_drops_ctl_msg_is_tight() {
    use super::msg::hv_biquad_drops_ctl_msg;
    let msg = |body: &[&str]| Node {
        index: NodeId::new(1),
        kind: NodeKind::Placeholder,
        name: "msg".into(),
        args: vec![],
        body: body.iter().map(|s| s.to_string()).collect(),
    };
    let biquad = |args: Vec<Arg>| Node {
        index: NodeId::new(2),
        kind: NodeKind::Object,
        name: "biquad~".into(),
        args,
        body: vec![],
    };
    let const_args = vec![
        Arg::Num(0.83774),
        Arg::Num(-0.06338),
        Arg::Num(0.06338),
        Arg::Num(-0.83774),
        Arg::Num(1.0),
    ];
    let msg_clear = msg(&["clear"]);
    let bq = biquad(const_args);
    let mut hv = Patch::default();
    hv.compat = CompatMode::Hvcc;
    assert!(hv_biquad_drops_ctl_msg(
        &hv,
        &msg_clear,
        &bq,
        InletIdx::new(0)
    ));
    // not inlet 0, a float / list message, a runtime-arg biquad~: all rejected.
    assert!(!hv_biquad_drops_ctl_msg(
        &hv,
        &msg_clear,
        &bq,
        InletIdx::new(1)
    ));
    assert!(!hv_biquad_drops_ctl_msg(
        &hv,
        &msg(&["0.5"]),
        &bq,
        InletIdx::new(0)
    ));
    assert!(!hv_biquad_drops_ctl_msg(
        &hv,
        &msg(&["0.1", "0.2"]),
        &bq,
        InletIdx::new(0)
    ));
    assert!(!hv_biquad_drops_ctl_msg(
        &hv,
        &msg_clear,
        &biquad(vec![Arg::Sym("x".into())]),
        InletIdx::new(0)
    ));
    // pd modes never drop it.
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let mut p = Patch::default();
        p.compat = mode;
        assert!(
            !hv_biquad_drops_ctl_msg(&p, &msg_clear, &bq, InletIdx::new(0)),
            "{:?}",
            mode
        );
    }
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
    // `delay` (libs/pd/delay.pd writes `\$1` only) and `bang~` (libs/pd/bang~.pd writes no `\$k`) join `line`
    assert_eq!(QUEUE_LINE_EXTRA_ARGS_IGNORED, ["line", "delay", "bang~"]);
}
