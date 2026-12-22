//! A control `phasor~` on the run-time queue takes control edges into its PHASE inlet 1 as well
//! as its frequency inlet 0, from any queue route (hvcc: the form is
//! chosen from inlet 0 alone; `sPhasor_k_onMessage` inlet 1 sets the phase after hvcc's wrap loops). Probes (hvcc native +
//! emcc checked first, then pdlang): the `hvfpar-c95*-hvcc` rows of `tests/cases/hvfpar.mk` (`tests/patches/hvfpar/`).

use super::hvcc_test::parse_patch_file;
use super::*;
use pdlang_front::diag::Diag;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;

fn pp(text: &str) -> Patch {
    parse_patch_file("t.pd", &format!("#N canvas 0 0 100 100 10;\n{}", text)).expect("parses")
}

fn build(text: &str) -> Result<Option<ControlPlan>, Diag> {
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
        q.targets
            .iter()
            .flat_map(|t| t.arms())
            .any(|b| b.iter().any(uses)),
        "0.5 -> (uint32)(0.5 * 2^32) = 0x80000000 into the phase cell"
    );
}

/// A host float straight into the phase inlet is only known at run time: the phase cells take hvcc's conversion of it
/// at run time (`HvPhase`), then the pending flag.
#[test]
fn a_run_time_phase_is_converted_at_run_time() {
    let q = build(
        "#X obj 0 0 r Ph @hv_param 0 1 0.5;\n#X obj 0 0 phasor~ 100;\n#X obj 0 0 dac~;\n#X connect 0 0 1 1;\n#X connect 1 0 2 0;\n",
    )
    .unwrap()
    .unwrap()
    .queue
    .unwrap();
    let c = q.phase_cells[0].1;
    assert!(q
        .targets
        .iter()
        .flat_map(|t| t.arms())
        .any(|b| b.windows(2).any(|w| {
            matches!(&w[0], QStmt::HvPhase { cell, f: QV::L(_) } if *cell == c)
                && w[1] == QStmt::Store(c.offset(1), QV::K(1.0))
        })));
}

/// A constant phase that wraps to exactly 1.0 (2.0: `while (p > 1) p -= 1` stops at 1.0) is undefined in C: phase 0.
#[test]
fn a_phase_that_wraps_to_one_is_phase_zero() {
    let q = build(
        "#X obj 0 0 r Go @hv_event;\n#X msg 0 0 2;\n#X obj 0 0 phasor~ 100;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 1;\n#X connect 2 0 3 0;\n",
    )
    .unwrap()
    .unwrap()
    .queue
    .unwrap();
    let c = q.phase_cells[0].1;
    assert!(q
        .targets
        .iter()
        .flat_map(|t| t.arms())
        .any(|b| b.contains(&QStmt::SetBits { cell: c, bits: 0 })));
}

/// The shape of r60_02 (a metro counter into the frequency, no host input) takes the queue: the entry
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

// ---- clip~ with control edges into its threshold inlets (the further target) ----

const CLIP_CTL: &str = "#X obj 0 0 phasor~ 300;\n#X obj 0 0 r Lo @hv_param -1 1 0;\n#X obj 0 0 r Hi @hv_param -1 1 1;\n\
                        #X obj 0 0 clip~ -0.4;\n#X obj 0 0 dac~;\n#X connect 0 0 3 0;\n#X connect 1 0 3 1;\n#X connect 2 0 3 2;\n\
                        #X connect 3 0 4 0;\n";

/// libs/pd/clip~.pd taken literally: the clip~ box becomes the `max~ $1` (it keeps its index and its outlet edges), a new `min~ $2`
/// takes inlet 0, inlet 2 goes to the min~'s right inlet and inlet 1 stays on the max~'s right inlet; missing arguments take their
/// defaults (lower 0 / upper 1).
#[test]
fn a_clip_with_control_thresholds_is_hvccs_min_max_pair() {
    let q = expand_clip_controls(&pp(CLIP_CTL));
    let mx = q.node(NodeId::new(3)).unwrap();
    assert_eq!(
        (mx.name.as_str(), mx.args.clone()),
        ("max~", vec![Arg::Num(-0.4)])
    );
    let mn = q.nodes.last().unwrap();
    assert_eq!(
        (mn.name.as_str(), mn.args.clone()),
        ("min~", vec![Arg::Num(1.0)])
    );
    let has = |s: usize, so: usize, d: usize, di: usize| {
        q.edges.iter().any(|e| {
            (e.src_node, e.src_outlet, e.dst_node, e.dst_inlet)
                == (
                    NodeId::from_untyped(s),
                    OutletIdx::new(so),
                    NodeId::from_untyped(d),
                    InletIdx::new(di),
                )
        })
    };
    assert!(has(0, 0, mn.index.untyped(), 0), "inlet~ -> min~ left");
    assert!(
        has(2, 0, mn.index.untyped(), 1),
        "upper threshold (inlet 2) -> min~ right"
    );
    assert!(has(1, 0, 3, 1), "lower threshold (inlet 1) -> max~ right");
    assert!(has(mn.index.untyped(), 0, 3, 0), "min~ -> max~ left");
    assert!(has(3, 0, 4, 0), "the clip~'s outlet edge is the max~'s");
    assert!(!q
        .edges
        .iter()
        .any(|e| e.dst_node == NodeId::new(3) && e.dst_inlet == InletIdx::new(2)));
    // insert_binop_vars then gives each right inlet a message-driven `sig~ <arg>` (hv2ir's fc) and clears the args
    let r = insert_binop_vars(&q);
    assert!(
        r.node(NodeId::new(3)).unwrap().args.is_empty()
            && r.node(mn.index).unwrap().args.is_empty()
    );
    assert_eq!(r.nodes.iter().filter(|n| n.name == "sig~").count(), 2);
}

/// Every shape hvcc builds differently, or pdlang cannot drive, is left alone and keeps its diagnostics.
#[test]
fn other_clips_are_unchanged() {
    for text in [
        // no control edge at all
        "#X obj 0 0 phasor~ 300;\n#X obj 0 0 clip~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        // a SIGNAL into a threshold inlet
        "#X obj 0 0 phasor~ 300;\n#X obj 0 0 sig~ 0.5;\n#X obj 0 0 clip~;\n#X obj 0 0 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n\
         #X connect 2 0 3 0;\n",
        // a control edge into the signal inlet 0
        "#X obj 0 0 r X @hv_param 0 1 0;\n#X obj 0 0 clip~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        // a symbol creation argument
        "#X obj 0 0 phasor~ 300;\n#X obj 0 0 r Lo @hv_param -1 1 0;\n#X obj 0 0 clip~ foo;\n#X obj 0 0 dac~;\n#X connect 0 0 2 0;\n\
         #X connect 1 0 2 1;\n#X connect 2 0 3 0;\n",
    ] {
        let p = pp(text);
        assert_eq!(expand_clip_controls(&p), p, "{}", text);
    }
}

#[test]
fn a_clip_with_control_thresholds_takes_the_queue() {
    // the front end of build_graph_module rewrites the clip~ before the plan is built (ControlPlan::build alone still sees `clip~`)
    let p = insert_binop_vars(&expand_clip_controls(&pp(CLIP_CTL)));
    let q = ControlPlan::build(&desugar_gui(&p))
        .unwrap()
        .expect("a plan")
        .queue
        .expect("a queue plan");
    assert_eq!(q.sig_cells.len(), 2, "one message-driven var per threshold");
}

/// In the pd modes a float into a queue `phasor~` / `osc~` phase inlet is stored as it is (Pd's `phasor_ft1` /
/// `osc_ft1` take any float; the codegen turns it into Pd's phase), with the pending flag: the constants hvcc mode
/// refuses (a wrap to exactly 1.0) and a run-time value build, the flag a constant 1.
#[test]
fn the_pd_modes_store_any_phase_float() {
    let wrap = "#X obj 0 0 r Go @hv_event;\n#X msg 0 0 2;\n#X obj 0 0 phasor~ 100;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n\
                #X connect 1 0 2 1;\n#X connect 2 0 3 0;\n";
    let rt = "#X obj 0 0 r Ph @hv_param 0 1 0.5;\n#X obj 0 0 phasor~ 100;\n#X obj 0 0 dac~;\n#X connect 0 0 1 1;\n\
              #X connect 1 0 2 0;\n";
    let rt_osc = rt.replace("phasor~ 100", "osc~ 100");
    use pdlang_front::pdparse::CompatMode;
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        for (text, k) in [(wrap, Some(2.0f32)), (rt, None), (rt_osc.as_str(), None)] {
            let mut p = pp(text);
            p.compat = mode;
            let q = ControlPlan::build(&desugar_gui(&p))
                .unwrap_or_else(|e| panic!("{:?} {}: {}", mode, text, e))
                .expect("a plan")
                .queue
                .expect("a queue plan");
            assert_eq!(q.phase_cells.len(), 1, "{:?} {}", mode, text);
            let c = q.phase_cells[0].1;
            let stores: Vec<&QStmt> = q
                .targets
                .iter()
                .flat_map(|t| t.arms())
                .flatten()
                .filter(|s| matches!(s, QStmt::Store(x, _) if *x == c || *x == c.offset(1)))
                .collect();
            assert!(
                stores.contains(&&QStmt::Store(c.offset(1), QV::K(1.0))),
                "{:?} {}: {:?}",
                mode,
                text,
                stores
            );
            let value = stores.iter().find_map(|s| match s {
                QStmt::Store(x, v) if *x == c => Some(v.clone()),
                _ => None,
            });
            match k {
                Some(k) => assert_eq!(value, Some(QV::K(k)), "{:?} {}", mode, text),
                None => assert!(
                    matches!(value, Some(QV::L(_))),
                    "{:?} {}: {:?}",
                    mode,
                    text,
                    value
                ),
            }
            assert!(!q.targets.iter().flat_map(|t| t.arms()).any(|b| b
                .iter()
                .any(|s| matches!(s, QStmt::SetBits { cell, .. } if *cell == c))));
        }
    }
}

/// A `metro` into the phase of an `osc~` whose frequency is a signal takes the run-time queue in the pd modes (Pd's
/// `osc_ft1` takes the float whatever sends it); hvcc mode keeps the static schedule's refusal.
#[test]
fn a_metro_sets_a_signal_frequency_osc_phase_in_the_pd_modes() {
    use pdlang_front::pdparse::CompatMode;
    let text = "#X obj 0 0 loadbang;\n#X obj 0 0 metro 100;\n#X msg 0 0 0.3;\n#X obj 0 0 sig~ 300;\n#X obj 0 0 osc~;\n\
                #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 4 1;\n#X connect 3 0 4 0;\n\
                #X connect 4 0 5 0;\n";
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let mut p = pp(text);
        p.compat = mode;
        let q = ControlPlan::build(&desugar_gui(&p))
            .unwrap_or_else(|e| panic!("{:?}: {}", mode, e))
            .expect("a plan")
            .queue
            .expect("a queue plan");
        assert_eq!(q.phase_cells.len(), 1, "{:?}", mode);
    }
    let e = build(text).unwrap_err();
    assert!(e.text().contains(STATIC_RUNTIME_TIMED_REFUSAL), "{}", e);
}

/// The same for a `phasor~` whose frequency is a signal (Pd's `phasor_ft1`), its phase also set by an `ft1` box into
/// the frequency inlet 0 beside a float box (Pd's unused scalar there): in the pd modes the queue holds its phase
/// cells and the plan keeps the signal-rate form; hvcc mode refuses it, and `q_phasor_phase_target` never holds there.
#[test]
fn a_metro_sets_a_signal_frequency_phasor_phase_in_the_pd_modes() {
    use pdlang_front::pdparse::CompatMode;
    let text = "#X obj 0 0 loadbang;\n#X obj 0 0 metro 100;\n#X msg 0 0 0.3;\n#X obj 0 0 sig~ 300;\n#X obj 0 0 phasor~;\n\
                #X obj 0 0 dac~;\n#X msg 0 0 ft1 0.6;\n#X msg 0 0 0.9;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                #X connect 2 0 4 1;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 1 0 6 0;\n#X connect 6 0 4 0;\n\
                #X connect 1 0 7 0;\n#X connect 7 0 4 0;\n";
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let mut p = pp(text);
        p.compat = mode;
        let ph = p.nodes.iter().find(|n| n.name == "phasor~").unwrap();
        assert!(
            q_phasor_phase_target(&p, ph) && !q_phasor_target(&p, ph),
            "{:?}",
            mode
        );
        let plan = ControlPlan::build(&desugar_gui(&p))
            .unwrap_or_else(|e| panic!("{:?}: {}", mode, e))
            .expect("a plan");
        assert_eq!(
            plan.phasor_mode(NodeId::new(4)),
            Some(PhasorMode::Signal),
            "{:?}",
            mode
        );
        let q = plan.queue.expect("a queue plan");
        assert_eq!(
            q.phase_cells.iter().map(|c| c.0).collect::<Vec<_>>(),
            vec![NodeId::new(4)],
            "{:?}",
            mode
        );
        assert!(
            q.phasor_nodes.is_empty() && q.osc_cells.is_empty(),
            "{:?}",
            mode
        );
    }
    let p = pp(text);
    let ph = p.nodes.iter().find(|n| n.name == "phasor~").unwrap();
    assert!(!q_phasor_phase_target(&p, ph));
    assert!(build(text).is_err());
}
