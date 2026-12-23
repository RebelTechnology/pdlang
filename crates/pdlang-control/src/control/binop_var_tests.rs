//! pd2hv's `var` insertion at a VANILLA signal binop inlet fed only by
//! control, hv2ir's `fc` var, the arg-less `+~` / `-~` k = 0, and the run-time queue's sig~ / osc~ cells.
use super::*;
use crate::pdparse::{parse_patch_hvcc as parse_patch, CompatMode};
use pdlang_front::diag::Diag;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;

fn e(s: usize, so: OutletIdx, d: usize, di: usize) -> Edge {
    Edge {
        src_node: NodeId::from_untyped(s),
        src_outlet: so,
        dst_node: NodeId::from_untyped(d),
        dst_inlet: InletIdx::new(di),
    }
}

#[test]
fn control_only_left_inlet_gets_a_var_with_its_edges_appended() {
    // r Osc1 -> *~ 2000 (left) and -> s Send1: the re-pointed edge goes LAST.
    let pd = "#N canvas 0 0 100 100 10;\n#X obj 0 0 *~ 2000;\n#X obj 0 0 r Osc1;\n#X obj 0 0 s Send1;\n\
                  #X obj 0 0 dac~;\n#X connect 1 0 0 0;\n#X connect 1 0 2 0;\n#X connect 0 0 3 0;\n";
    let p = parse_patch(pd).unwrap();
    let q = insert_binop_vars(&p);
    let v = q.nodes.last().unwrap();
    assert_eq!(
        (v.name.as_str(), v.args.clone()),
        ("sig~", vec![Arg::Num(0.0)])
    );
    assert_eq!(
        q.node(NodeId::new(0)).unwrap().args,
        vec![Arg::Num(2000.0)],
        "the arg stays (f_)"
    );
    let i = v.index;
    assert_eq!(
        q.edges,
        vec![
            e(1, OutletIdx::new(0), 2, 0),
            e(0, OutletIdx::new(0), 3, 0),
            e(i.untyped(), OutletIdx::new(0), 0, 0),
            e(1, OutletIdx::new(0), i.untyped(), 0)
        ]
    );
}

#[test]
fn control_right_inlet_with_an_arg_is_hv2ir_fc() {
    // osc~ -> *~ 3 (left signal), r K -> right: `sig~ 3` into inlet 1, the binop loses its arg.
    let pd = "#N canvas 0 0 100 100 10;\n#X obj 0 0 osc~ 440;\n#X obj 0 0 *~ 3;\n#X obj 0 0 r K;\n\
                  #X connect 0 0 1 0;\n#X connect 2 0 1 1;\n";
    let q = insert_binop_vars(&parse_patch(pd).unwrap());
    let v = q.nodes.last().unwrap();
    assert_eq!(
        (v.name.as_str(), v.args.clone()),
        ("sig~", vec![Arg::Num(3.0)])
    );
    assert!(q.node(NodeId::new(1)).unwrap().args.is_empty());
    assert!(
        q.edges
            .contains(&e(v.index.untyped(), OutletIdx::new(0), 1, 1))
            && q.edges
                .contains(&e(2, OutletIdx::new(0), v.index.untyped(), 0))
    );
    // a no-arg binop's right inlet: `var 0`.
    let pd0 = pd.replace("*~ 3", "*~");
    let q0 = insert_binop_vars(&parse_patch(&pd0).unwrap());
    assert_eq!(q0.nodes.last().unwrap().args, vec![Arg::Num(0.0)]);
}

#[test]
fn argless_add_with_nothing_on_the_right_is_k_zero() {
    let pd = "#N canvas 0 0 100 100 10;\n#X obj 0 0 osc~ 1;\n#X obj 0 0 osc~ 2;\n#X obj 0 0 +~;\n\
                  #X obj 0 0 -~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X connect 0 0 3 0;\n";
    let q = insert_binop_vars(&parse_patch(pd).unwrap());
    assert_eq!(q.node(NodeId::new(2)).unwrap().args, vec![Arg::Num(0.0)]);
    assert_eq!(q.node(NodeId::new(3)).unwrap().args, vec![Arg::Num(0.0)]);
    assert_eq!(q.nodes.len(), 4, "no var inserted");
}

#[test]
fn untouched_shapes_return_the_same_patch() {
    for pd in [
        // two signals, an arg with nothing on the right, a mixed left inlet, an unconnected left.
        "#N canvas 0 0 100 100 10;\n#X obj 0 0 osc~ 1;\n#X obj 0 0 *~;\n#X obj 0 0 osc~ 2;\n\
             #X connect 0 0 1 0;\n#X connect 2 0 1 1;\n",
        "#N canvas 0 0 100 100 10;\n#X obj 0 0 osc~ 1;\n#X obj 0 0 *~ 0.5;\n#X connect 0 0 1 0;\n",
        "#N canvas 0 0 100 100 10;\n#X obj 0 0 osc~ 1;\n#X obj 0 0 *~ 2;\n#X msg 0 0 3;\n\
             #X connect 0 0 1 0;\n#X connect 2 0 1 0;\n",
        // (`+~` / `*~` / `pow~` with an unconnected left inlet get the var 0 too)
    ] {
        let p = parse_patch(pd).unwrap();
        assert_eq!(insert_binop_vars(&p), p, "{}", pd);
    }
}

const H: &str = "#N canvas 0 0 100 100 10;\n";

fn qp(pd: &str) -> QueuePlan {
    let p = insert_binop_vars(&parse_patch(pd).unwrap());
    ControlPlan::build(&p)
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("queue")
}

#[test]
fn a_parameter_into_a_var_is_a_store_into_its_cell() {
    let pd = format!(
        "{}#X obj 0 0 r A @hv_param 0 1 0;\n#X obj 0 0 osc~ 3;\n#X obj 0 0 *~;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 2 1;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        H
    );
    let q = qp(&pd);
    assert_eq!(q.sig_cells.len(), 1);
    let (_, c) = q.sig_cells[0];
    assert_eq!(q.cells[c.index()], 0.0, "var init 0 ([P2])");
    let host = q.targets.iter().find(|t| t.host.is_some()).unwrap();
    assert!(host
        .host_arm(1)
        .unwrap()
        .iter()
        .any(|s| matches!(s, QStmt::Store(x, QV::L(_)) if *x == c)));
    // ControlPlan exposes it as a message-driven sig~ for the signal walk.
    let cp = ControlPlan::build(&insert_binop_vars(&parse_patch(&pd).unwrap()))
        .unwrap()
        .unwrap();
    assert_eq!(cp.sigs.len(), 1);
    assert!(cp.oscs.is_empty());
}

#[test]
fn a_parameter_into_osc_frequency_sets_the_increment() {
    let pd = format!(
        "{}#X obj 0 0 r F @hv_param 0 1000 0;\n#X obj 0 0 osc~;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        H
    );
    let q = qp(&pd);
    assert_eq!(q.osc_cells.len(), 1);
    let c = q.osc_cells[0].1;
    assert!(q.targets.iter().flat_map(|t| t.arms()).any(|b| b
        .iter()
        .any(|s| matches!(s, QStmt::SetInc { cell, .. } if *cell == c))));
    // into its phase inlet instead: phase cells and the run-time phase conversion.
    let q = qp(&pd.replace("connect 0 0 1 0", "connect 0 0 1 1"));
    let c = q.phase_cells[0].1;
    assert!(q.targets.iter().flat_map(|t| t.arms()).any(|b| b
        .iter()
        .any(|s| matches!(s, QStmt::HvPhase { cell, .. } if *cell == c))));
}

#[test]
fn other_couplings_keep_the_parameter_refusal_and_mixed_inlets_get_hvcc_cause() {
    // snapshot~ (signal -> control): the parameter refusal's text.
    let pd = format!("{}#X obj 0 0 r G @hv_param;\n#X obj 0 0 osc~ 2;\n#X obj 0 0 snapshot~;\n\
                     #X obj 0 0 print S;\n#X connect 0 0 3 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n", H);
    let e = ControlPlan::build(&insert_binop_vars(&parse_patch(&pd).unwrap())).unwrap_err();
    assert!(e.text().contains(PARAM_SIGNAL_REFUSAL), "{}", e);
    // a parameter into phasor~'s PHASE inlet is lowered (its run-time phase conversion)
    let pd = format!(
        "{}#X obj 0 0 r F @hv_param;\n#X obj 0 0 phasor~;\n#X obj 0 0 dac~;\n\
                     #X connect 0 0 1 1;\n#X connect 1 0 2 0;\n",
        H
    );
    assert_eq!(qp(&pd).phase_cells.len(), 1);
    let pd = format!(
        "{}#X obj 0 0 r G @hv_param;\n#X obj 0 0 osc~ 2;\n#X obj 0 0 *~;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        H
    );
    let e = ControlPlan::build(&insert_binop_vars(&parse_patch(&pd).unwrap())).unwrap_err();
    assert!(
        e.text().contains(MIXED_INLET_REFUSAL) && e.text().contains("`*~` (node 2)"),
        "{}",
        e
    );
}

/// Rule B: a parameter into phasor~'s frequency inlet is a queue SetInc on its cell, and the
/// node is a phasor (no cosine stage); a phasor~ fed by a signal or with a phase edge is not a queue target.
#[test]
fn a_parameter_into_phasor_frequency_sets_its_increment() {
    let pd = format!(
        "{}#X obj 0 0 r F @hv_param 0 1 0;\n#X obj 0 0 phasor~ 3;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        H
    );
    let q = qp(&pd);
    assert_eq!(
        (q.osc_cells.len(), q.phasor_nodes.clone()),
        (1, vec![NodeId::new(1)])
    );
    let c = q.osc_cells[0].1;
    assert!(q.targets.iter().flat_map(|t| t.arms()).any(|b| b
        .iter()
        .any(|s| matches!(s, QStmt::SetInc { cell, .. } if *cell == c))));
    let p = parse_patch(&pd).unwrap();
    assert!(q_phasor_target(&p, p.node(NodeId::new(1)).unwrap()));
    // A control edge into the PHASE inlet 1 keeps the phasor~ a queue target (hvcc picks the form from
    // inlet 0 alone CS02); it also has phase cells.
    let ph = parse_patch(&pd.replace("connect 0 0 1 0", "connect 0 0 1 1")).unwrap();
    assert!(q_phasor_target(&ph, ph.node(NodeId::new(1)).unwrap()));
    assert!(q_has_phase_edge(&ph, ph.node(NodeId::new(1)).unwrap()));
    let sig = format!(
            "{}#X obj 0 0 osc~ 2;\n#X obj 0 0 phasor~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            H
        );
    let ps = parse_patch(&sig).unwrap();
    assert!(!q_phasor_target(&ps, ps.node(NodeId::new(1)).unwrap()));
}

/// Rule D: a parameter into lop~'s cutoff inlet: three cells (k, b, fc = the creation arg),
/// a dispatch that stores fc, then b, then k ([t a a]: outlet 1 first); hip~ stores fc, then g, then b; a SIGNAL
/// into the cutoff inlet, a control edge into inlet 0, or an edge into inlet 2 is no target.
#[test]
fn a_parameter_into_a_lop_or_hip_cutoff_runs_its_chain_on_the_queue() {
    for (cls, fc0, gain_first) in [("lop~ 500", 500.0f32, false), ("hip~", 0.0, true)] {
        let pd = format!(
                "{}#X obj 0 0 r Fc @hv_param 0 20000 0;\n#X obj 0 0 sig~ 1;\n#X obj 0 0 {};\n#X obj 0 0 dac~;\n\
                 #X connect 0 0 2 1;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
                H, cls
            );
        let p = parse_patch(&pd).unwrap();
        assert!(q_lop_target(&p, p.node(NodeId::new(2)).unwrap()), "{}", cls);
        assert!(q_sig_target(&p, p.node(NodeId::new(2)).unwrap()), "{}", cls);
        let q = qp(&pd);
        assert_eq!(q.lop_cells.len(), 1, "{}", cls);
        assert_eq!(q.lop_cells[0].0, NodeId::new(2));
        let c = q.lop_cells[0].1;
        assert_eq!(
            q.cells[c.index() + 2],
            fc0,
            "{}: fc cell = the creation arg",
            cls
        );
        let body = q
            .targets
            .iter()
            .flat_map(|t| t.arms())
            .find(|b| {
                b.iter()
                    .any(|s| matches!(s, QStmt::Store(x, _) if *x == c.offset(2)))
            })
            .map(|b| b.to_vec())
            .expect("a dispatch writes the fc cell");
        let pos = |cell: u32| {
            body.iter()
                .position(|s| matches!(s, QStmt::Store(x, _) if *x == CellId::new(cell)))
                .expect("stored")
        };
        assert!(
            pos(c.get() + 2) < pos(c.get()) && pos(c.get() + 2) < pos(c.get() + 1),
            "{}: [f $1] first",
            cls
        );
        assert_eq!(
            pos(c.get()) < pos(c.get() + 1),
            gain_first,
            "{}: [t a a] outlet 1 first",
            cls
        );
        for bad in [
            pd.replace("connect 1 0 2 0", "connect 1 0 2 1"),
            pd.replace("connect 0 0 2 1", "connect 0 0 2 0"),
            pd.replace("connect 0 0 2 1", "connect 0 0 2 2"),
        ] {
            let pb = parse_patch(&bad).unwrap();
            assert!(
                !q_lop_target(&pb, pb.node(NodeId::new(2)).unwrap()),
                "{}: {}",
                cls,
                bad
            );
        }
    }
}

/// libs/pd vcf~.pd's q chain folded: moses 1e-05's two
/// branches, the threshold itself, NaN and a negative q.
#[test]
fn vcf_q_values_folds_the_moses_chain() {
    let r = |q: f32| vcf_q_values(q).map(f32::to_bits);
    let b = |v: [f32; 3]| v.map(f32::to_bits);
    assert_eq!(r(2.0), b([2.0, 0.5, 1.5]));
    assert_eq!(r(0.0), b([-1.0, -1.0, 1.0]));
    assert_eq!(r(-3.0), b([-1.0, -1.0, 1.0]));
    assert_eq!(r(f32::NAN), b([-1.0, -1.0, 1.0]));
    let thr = c_float_literal(1e-05);
    assert_eq!(
        vcf_q_values(thr)[0].to_bits(),
        thr.to_bits(),
        "q >= 1e-05f takes the right outlet"
    );
    let below = f32::from_bits(thr.to_bits() - 1);
    assert_eq!(r(below), b([-1.0, -1.0, 1.0]));
    let q = 0.3f32;
    let amp = 2.0f32 - 2.0f32 / (q + 2.0f32);
    assert_eq!(r(q), b([q, 1.0f32 / q, amp]));
}

/// A parameter into vcf~'s q inlet 2: four cells (the creation q's folded values, then q),
/// a dispatch that stores q, then an If on q >= 1e-05f writing the three values in each arm; a signal into
/// inlet 2, a control edge into inlet 0 / 1, or an edge into inlet 3 is no target.
#[test]
fn a_parameter_into_a_vcf_q_runs_its_chain_on_the_queue() {
    let pd = format!(
            "{}#X obj 0 0 r Q @hv_param 0 10 1;\n#X obj 0 0 sig~ 1;\n#X obj 0 0 sig~ 1000;\n#X obj 0 0 vcf~ 2;\n\
             #X obj 0 0 dac~;\n#X connect 0 0 3 2;\n#X connect 1 0 3 0;\n#X connect 2 0 3 1;\n#X connect 3 0 4 0;\n",
            H
        );
    let p = parse_patch(&pd).unwrap();
    assert!(q_vcf_target(&p, p.node(NodeId::new(3)).unwrap()));
    assert!(q_sig_target(&p, p.node(NodeId::new(3)).unwrap()));
    let q = qp(&pd);
    assert_eq!(q.vcf_cells.len(), 1);
    assert_eq!(q.vcf_cells[0].0, NodeId::new(3));
    let c = q.vcf_cells[0].1.index();
    let want = vcf_q_values(2.0);
    assert_eq!(
        q.cells[c..c + 4]
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>(),
        [want[0], want[1], want[2], 2.0]
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>()
    );
    let body = q
        .targets
        .iter()
        .flat_map(|t| t.arms())
        .find(|b| {
            b.iter()
                .any(|s| matches!(s, QStmt::Store(x, _) if (*x).index() == c + 3))
        })
        .map(|b| b.to_vec())
        .expect("a dispatch writes the q cell");
    let arms = body
        .iter()
        .find_map(|s| match s {
            QStmt::If(QCond::NonZero(_), a, b) => Some((a.clone(), b.clone())),
            _ => None,
        })
        .expect("a run-time q is an If on q >= 1e-05f");
    for arm in [&arms.0, &arms.1] {
        for j in 0..3 {
            assert!(arm
                .iter()
                .any(|s| matches!(s, QStmt::Store(x, _) if (*x).index() == c + j)));
        }
    }
    for bad in [
        pd.replace("connect 0 0 3 2", "connect 1 0 3 2"),
        pd.replace("connect 0 0 3 2", "connect 0 0 3 1"),
        pd.replace("connect 0 0 3 2", "connect 0 0 3 3"),
    ] {
        let pb = parse_patch(&bad).unwrap();
        assert!(
            !q_vcf_target(&pb, pb.node(NodeId::new(3)).unwrap()),
            "{}",
            bad
        );
    }
}

/// Rule E: a constant phase into a signal-frequency osc~ (bits from phasor_phase_bits + the
/// pending flag); a k-rate osc~ with a phase edge gets both its increment cell and phase cells; a run-time phase
/// value is an `HvPhase` of the phase cells; a phase that wraps to 1.0 is phase 0 (bits 0).
#[test]
fn a_constant_phase_message_sets_an_osc_phase_on_the_queue() {
    let pd = format!(
            "{}#X obj 0 0 r P @hv_event;\n#X msg 0 0 1.6;\n#X obj 0 0 sig~ 750;\n#X obj 0 0 osc~;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 3 1;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
            H
        );
    let p = parse_patch(&pd).unwrap();
    assert!(q_osc_phase_target(&p, p.node(NodeId::new(3)).unwrap()));
    let q = qp(&pd);
    assert!(q.osc_cells.is_empty());
    assert_eq!(q.phase_cells.len(), 1);
    let c = q.phase_cells[0].1;
    let bits = phasor_phase_bits(1.6);
    assert!(q.targets.iter().flat_map(|t| t.arms()).any(|b| b
        .windows(2)
        .any(|w| w[0] == QStmt::SetBits { cell: c, bits }
            && w[1] == QStmt::Store(c.offset(1), QV::K(1.0)))));
    // k-rate (a parameter on the frequency inlet): an increment cell AND phase cells
    let k = format!(
        "{}#X obj 0 0 r F @hv_param 0 2000 0;\n#X obj 0 0 r P @hv_event;\n#X msg 0 0 -0.4;\n\
             #X obj 0 0 osc~ 300;\n#X obj 0 0 dac~;\n#X connect 0 0 3 0;\n#X connect 1 0 2 0;\n\
             #X connect 2 0 3 1;\n#X connect 3 0 4 0;\n",
        H
    );
    let qk = qp(&k);
    assert_eq!((qk.osc_cells.len(), qk.phase_cells.len()), (1, 1));
    // a run-time phase value (a parameter straight into the phase inlet): the run-time conversion, then the flag
    let rt = format!(
        "{}#X obj 0 0 r Ph @hv_param 0 1 0;\n#X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 1 1;\n#X connect 1 0 2 0;\n",
        H
    );
    let qr = qp(&rt);
    assert_eq!(qr.phase_cells.len(), 1);
    let c = qr.phase_cells[0].1;
    assert!(qr
        .targets
        .iter()
        .flat_map(|t| t.arms())
        .any(|b| b.windows(2).any(|w| {
            matches!(&w[0], QStmt::HvPhase { cell, f: QV::L(_) } if *cell == c)
                && w[1] == QStmt::Store(c.offset(1), QV::K(1.0))
        })));
    // a constant that wraps to exactly 1.0 ((u32)(1.0 * 2^32) is undefined in C): phase 0
    let one = qp(&k.replace("msg 0 0 -0.4", "msg 0 0 2"));
    let c = one.phase_cells[0].1;
    assert!(one
        .targets
        .iter()
        .flat_map(|t| t.arms())
        .any(|b| b.contains(&QStmt::SetBits { cell: c, bits: 0 })));
}

/// Rule C: an armed snapshot~ (control + signal into inlet 0) is a queue node both ways: a
/// Store into its armed cell, one target per snapshot~ in signal order; with an env~ it is refused, named.
#[test]
fn a_parameter_armed_snapshot_runs_on_the_queue() {
    let pd = format!(
        "{}#X obj 0 0 r G @hv_param 0 1 0;\n#X obj 0 0 osc~ 2;\n#X obj 0 0 snapshot~;\n\
             #X obj 0 0 print S;\n#X obj 0 0 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n\
             #X connect 2 0 3 0;\n#X connect 1 0 4 0;\n",
        H
    );
    let p = parse_patch(&pd).unwrap();
    assert!(q_snap_node(&p, p.node(NodeId::new(2)).unwrap()));
    assert!(param_coupling_ok_c67(&p) && !param_coupling_ok(&p));
    // hvcc mode: the armed cell; the libpd / pdlang snapshot~ outputs at once (below).
    let q = ControlPlan::build(&insert_binop_vars(&crate::pdparse::hvcc_mode(
        parse_patch(&pd).unwrap(),
    )))
    .expect("lowers")
    .expect("engaged")
    .queue
    .expect("queue");
    assert_eq!(q.snaps.len(), 1);
    let s = &q.snaps[0];
    assert_eq!((s.node, q.cells[s.cell.index()]), (NodeId::new(2), 0.0));
    assert!(q.targets.iter().flat_map(|t| t.arms()).any(|b| b
        .iter()
        .any(|x| matches!(x, QStmt::Store(c, QV::K(v)) if *c == s.cell && *v == 1.0))));
    // signal only (never armed): not a queue snapshot~
    let un = parse_patch(&pd.replace("#X connect 0 0 2 0;\n", "#X connect 0 0 3 0;\n")).unwrap();
    assert!(!q_snap_node(&un, un.node(NodeId::new(2)).unwrap()));
    // beside an env~: refused with its own text
    let env = format!(
        "{}#X obj 0 0 r G @hv_param 0 1 0;\n#X obj 0 0 osc~ 2;\n#X obj 0 0 snapshot~;\n\
             #X obj 0 0 print S;\n#X obj 0 0 env~;\n#X obj 0 0 print E;\n#X connect 0 0 2 0;\n\
             #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 1 0 4 0;\n#X connect 4 0 5 0;\n",
        H
    );
    let e = build_queue(&insert_binop_vars(&parse_patch(&env).unwrap())).unwrap_err();
    assert!(e.text().contains(QUEUE_SNAP_ENV_REFUSAL), "{}", e);
    // pdlang (the default) and libpd: no armed store; the message loads the value cell and
    // prints it in the same body (Pd's bang outputs at once, `d_ctl.c:480-483`). The parameter's float is the main
    // signal inlet's scalar in Pd: no output and no store; a bang (a `b` in front) loads the cell. The parameter's own
    // bang arm (the pd modes give every host receiver one) is such a bang: it loads the cell, its float arms do not.
    for mode in [CompatMode::Pdlang, CompatMode::Libpd] {
        let mut pp = parse_patch(&pd).unwrap();
        pp.compat = mode;
        let q = ControlPlan::build(&insert_binop_vars(&pp))
            .expect("lowers")
            .expect("engaged")
            .queue
            .expect("queue");
        let c = q.snaps[0].cell;
        let touches = |b: &[QStmt]| {
            b.iter()
                .filter(
                    |x| matches!(x, QStmt::Store(cc, _) | QStmt::Let(_, QE::Load(cc)) if *cc == c),
                )
                .count()
        };
        let refs: usize = q
            .targets
            .iter()
            .flat_map(|t| {
                (1..=HOST_MAX_FLOATS)
                    .filter_map(|n| t.host_arm(n))
                    .chain(t.host.is_none().then_some(t.body.as_slice()))
            })
            .map(touches)
            .sum();
        assert_eq!(refs, 0, "{:?}", mode);
        let bang: usize = q
            .targets
            .iter()
            .filter_map(|t| t.host_arm(0))
            .map(touches)
            .sum();
        assert_eq!(bang, 1, "{:?}", mode);
    }
    let bpd = pd
        .replace("#X obj 0 0 dac~;\n", "#X obj 0 0 dac~;\n#X msg 0 0 bang;\n")
        .replace(
            "#X connect 0 0 2 0;\n",
            "#X connect 0 0 5 0;\n#X connect 5 0 2 0;\n",
        );
    for mode in [CompatMode::Pdlang, CompatMode::Libpd] {
        let mut pp = parse_patch(&bpd).unwrap();
        pp.compat = mode;
        let q = ControlPlan::build(&insert_binop_vars(&pp))
            .expect("lowers")
            .expect("engaged")
            .queue
            .expect("queue");
        let c = q.snaps[0].cell;
        let all: Vec<&QStmt> = q.targets.iter().flat_map(|t| t.arms()).flatten().collect();
        assert!(!all
            .iter()
            .any(|x| matches!(x, QStmt::Store(cc, _) if *cc == c)));
        assert!(all
            .iter()
            .any(|x| matches!(x, QStmt::Let(_, QE::Load(cc)) if *cc == c)));
    }
}

/// Rule A: a fed unnamed tgl is its libs/pd body on the queue; an unfed one keeps
/// QUEUE_HOST_REFUSAL.
#[test]
fn a_fed_unnamed_tgl_runs_on_the_queue() {
    let tgl = "tgl 15 0 empty empty empty 17 7 0 10 -262144 -1 -1 0 1";
    let pd = format!(
        "{}#X obj 0 0 r B @hv_event;\n#X obj 0 0 {};\n#X obj 0 0 print T;\n#X obj 0 0 phasor~;\n\
             #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 3 0;\n\
             #X connect 3 0 4 0;\n",
        H, tgl
    );
    let q = qp(&pd);
    assert_eq!(q.phasor_nodes.len(), 1);
    let p = parse_patch(&pd).unwrap();
    let (x, _, _) = expand_queue(&p).unwrap();
    assert!(
        !x.nodes.iter().any(|n| n.name == "tgl"),
        "the tgl is expanded"
    );
    let unfed = parse_patch(&format!(
        "{}#X obj 0 0 r F @hv_param;\n#X obj 0 0 {};\n#X obj 0 0 print T;\n#X obj 0 0 phasor~;\n\
             #X obj 0 0 dac~;\n#X connect 0 0 3 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n",
        H, tgl
    ))
    .unwrap();
    // Rule F: an UNFED unnamed tgl is expanded too (tgl.pd, inert: no loadbang) ...
    let (xu, _, _) = expand_queue(&unfed).unwrap();
    assert!(
        !xu.nodes.iter().any(|n| n.name == "tgl"),
        "the unfed tgl is expanded"
    );
    let qu = build_queue(&unfed).expect("an unfed unnamed tgl is inert on the queue");
    assert_eq!(qu.phasor_nodes.len(), 1);
    // ... while a NAMED one keeps QUEUE_HOST_REFUSAL.
    let named = parse_patch(&format!(
        "{}#X obj 0 0 r F @hv_param;\n#X obj 0 0 {};\n#X obj 0 0 print T;\n#X obj 0 0 phasor~;\n\
             #X obj 0 0 dac~;\n#X connect 0 0 3 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n",
        H,
        tgl.replace("empty empty empty", "empty nm empty")
    ))
    .unwrap();
    let e = build_queue(&named).unwrap_err();
    assert!(e.text().contains(QUEUE_HOST_REFUSAL), "{}", e);
}

#[test]
fn run_time_pow_is_hvccs_positive_base_rule() {
    assert_eq!(rt_binop(BinOp::Pow, 2.0, 3.0), 8.0);
    assert_eq!(rt_binop(BinOp::Pow, 0.0, 2.0), 0.0);
    assert_eq!(
        rt_binop(BinOp::Pow, -2.0, 2.0),
        0.0,
        "f <= 0 -> 0 (HvControlBinop.c:57)"
    );
    assert!(rt_binop_ok(BinOp::Pow));
    // mtof on a host parameter lowers (libs/pd/mtof.pd's `pow` on a run-time value).
    let pd = format!(
            "{}#X obj 0 0 r N @hv_param 0 127 60;\n#X obj 0 0 mtof;\n#X obj 0 0 osc~;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
            H
        );
    let q = qp(&pd);
    assert_eq!(q.osc_cells.len(), 1);
}

#[test]
fn a_parameter_patch_without_signal_coupling_has_no_signal_cells() {
    let pd = format!(
        "{}#X obj 0 0 r A @hv_param;\n#X obj 0 0 print A;\n#X obj 0 0 osc~ 3;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n",
        H
    );
    let q = qp(&pd);
    assert!(q.sig_cells.is_empty() && q.osc_cells.is_empty());
}

fn plan(pd: &str) -> Result<Option<ControlPlan>, Diag> {
    ControlPlan::build(&insert_binop_vars(&parse_patch(pd).unwrap()))
}

/// j44's shape -- an in-patch `metro` counter into a binop var and an osc~ frequency, NO host
/// parameter -- takes the run-time queue path (it was refused by the static path's runtime-timed text).
#[test]
fn metro_into_signal_without_a_host_parameter_takes_the_queue() {
    let pd = format!(
            "{}#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 osc~;\n\
             #X obj 0 0 sig~ 0.25;\n#X obj 0 0 *~ 3;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X connect 2 0 3 0;\n#X connect 3 0 2 1;\n#X connect 2 0 4 0;\n#X connect 2 0 6 1;\n\
             #X connect 5 0 6 0;\n#X connect 4 0 7 0;\n#X connect 6 0 7 1;\n",
            H
        );
    let cp = plan(&pd).unwrap().unwrap();
    let q = cp.queue.as_ref().expect("the run-time queue");
    assert_eq!((q.sig_cells.len(), q.osc_cells.len()), (1, 1));
    assert_eq!(
        q.cells[q.sig_cells[0].1.index()],
        3.0,
        "fc: the var's k = the arg"
    );
    assert_eq!((cp.sigs.len(), cp.oscs.len()), (1, 1));
    assert!(!has_host_param(&parse_patch(&pd).unwrap()));
}

/// Every other coupling keeps its refusal text: a metro into `line~` (not a queue
/// target) keeps the static runtime-timed text; a coupled patch the static path refuses for another reason is
/// not retried; a coupled queue patch the queue refuses keeps the static text as the prefix.
#[test]
fn other_couplings_keep_their_refusal() {
    let line = format!(
        "{}#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X obj 0 0 line~;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        H
    );
    // `line~` is a queue target, so a metro into it LOWERS on the queue (the retired
    // corpus-errors row herr35_h01_metro is this shape and MATCHES hvcc).
    let q = plan(&line).unwrap().unwrap().queue.unwrap();
    assert_eq!(q.line_cells.len(), 1);
    // A metro into an osc~'s PHASE inlet with a CONSTANT phase: Rule E lowers it on the queue
    // (the retired corpus-errors row r60_01 is this shape and MATCHES hvcc).
    let ph = format!(
            "{}#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X msg 0 0 0.5;\n#X obj 0 0 osc~ 100;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 1;\n#X connect 3 0 4 0;\n",
            H
        );
    let qph = plan(&ph).unwrap().unwrap().queue.unwrap();
    assert_eq!((qph.osc_cells.len(), qph.phase_cells.len()), (1, 1));
    // ... and so does a phase that wraps to exactly 1.0, as phase 0 (hvcc mode's rule where its C is undefined).
    let q2 = plan(&ph.replace("msg 0 0 0.5", "msg 0 0 2"))
        .unwrap()
        .unwrap()
        .queue
        .unwrap();
    assert_eq!(q2.phase_cells.len(), 1);
    // A metro into a `lop~` cutoff: lop~ / hip~ are queue targets on every control route
    // (as a vcf~ q is), so it LOWERS on the queue (probes b82_a10 and the
    // b83 metro rows MATCH hvcc).
    let lp = format!(
            "{}#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X obj 0 0 noise~;\n#X obj 0 0 lop~ 100;\n\
             #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 3 1;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
            H
        );
    let q = plan(&lp).unwrap().unwrap().queue.unwrap();
    assert_eq!(q.lop_cells.len(), 1);
}

/// The run-time binops as hvcc's cBinop_perform_op: negative
/// operands, a 0 divisor, the unipolar `mod`, truncating `div` / `%`, shifts on the count's low 5 bits, and the
/// C traps / out-of-range casts given a defined value (fptosi.sat: NaN -> 0, saturating).
#[test]
fn run_time_binops_match_hvcc_c() {
    use BinOp::*;
    let t = [
        (ModUni, -3.0, 2.0, 1.0),
        (ModUni, -2.0, 2.0, 0.0),
        (ModUni, 7.0, 0.0, 0.0),
        (ModUni, -1.0, -3.0, 2.0),
        (ModUni, 5.0, 0.5, 0.0),
        (ModBi, -3.0, 2.0, -1.0),
        (ModBi, 3.0, -2.0, 1.0),
        (ModBi, 7.0, 0.0, 0.0),
        (ModBi, 7.0, 0.9, 0.0),
        (IntDiv, -3.0, 2.0, -1.0),
        (IntDiv, 7.5, 2.0, 3.0),
        (IntDiv, 7.0, 0.0, 0.0),
        (IntDiv, -2147483648.0, -1.0, -2147483648.0),
        (Shl, -2.0, 2.0, -8.0),
        (Shl, 1.0, 33.0, 2.0),
        (Shr, -3.0, 1.0, -2.0),
        (BitAnd, -2.0, 3.0, 2.0),
        (BitOr, -2.0, 1.0, -1.0),
        (BitAnd, f32::NAN, -1.0, 0.0),
        (LogAnd, 2.0, 0.0, 0.0),
        (LogAnd, -0.5, 3.0, 1.0),
        (LogOr, 0.0, -0.0, 0.0),
        (LogOr, 0.0, 1e-30, 1.0),
        (Atan2, 0.0, 0.0, 0.0),
        (Atan2, 0.0, 1.0, 0.0),
    ];
    for (op, f, k, want) in t {
        let got = rt_binop(op, f, k);
        assert_eq!(
            got.to_bits(),
            (want as f32).to_bits(),
            "{:?}({}, {})",
            op,
            f,
            k
        );
    }
    assert!(rt_binop_ok(ModUni) && rt_binop_ok(Atan2) && rt_binop_ok(Shl));
    // Inside C's defined domain the run-time op equals the static fold (binop_eval).
    for op in [
        ModUni, ModBi, IntDiv, Shl, Shr, BitAnd, BitOr, LogAnd, LogOr, Atan2,
    ] {
        for f in [-7.0f32, -2.5, -1.0, 0.0, 1.0, 3.0, 100.25] {
            for k in [-3.0f32, -1.0, 1.0, 2.0, 5.0] {
                if let Ok(s) = binop_eval(op, f, k) {
                    assert_eq!(
                        rt_binop(op, f, k).to_bits(),
                        s.to_bits(),
                        "{:?}({}, {})",
                        op,
                        f,
                        k
                    );
                }
            }
        }
    }
}

/// The run-time unops as cUnop_onMessage: domain edges give 0 (`sqrt`, `log*` of x <= 0),
/// `wrap` of a negative is in [0, 1), and every value equals the static fold (unop_eval) where it is defined.
#[test]
fn run_time_unops_match_hvcc_c() {
    use UnOp::*;
    assert_eq!(rt_unop(Sqrt, -1.0), 0.0);
    assert_eq!(rt_unop(Log, 0.0), 0.0);
    assert_eq!(rt_unop(Log2, -4.0), 0.0);
    assert_eq!(rt_unop(Log10, 0.0), 0.0);
    assert_eq!(rt_unop(Wrap, -0.5), 0.5);
    assert_eq!(rt_unop(Wrap, -2.25), 0.75);
    assert_eq!(rt_unop(Abs, -0.5), 0.5);
    for op in [
        Abs, Sin, Cos, Tan, Atan, Exp, Log, Log2, Log10, Sqrt, Wrap, Floor, Ceil,
    ] {
        for f in [-2.5f32, -0.5, 0.0, 0.5, 1.0, 2.5, 10.0] {
            if let Ok(s) = unop_eval(op, f) {
                assert_eq!(rt_unop(op, f).to_bits(), s.to_bits(), "{:?}({})", op, f);
            }
        }
    }
}

/// A run-time `mod` / `sin` lowers on the queue (was QUEUE_BINOP_REFUSAL / QUEUE_UNOP_REFUSAL);
/// a constant operand pair is still folded at compile time (no local).
#[test]
fn run_time_mod_and_sin_lower_on_the_queue() {
    let pd = format!(
            "{}#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 mod 4;\n\
             #X obj 0 0 sin;\n#X obj 0 0 print S;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
             #X connect 3 0 2 1;\n#X connect 2 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n",
            H
        );
    let q = plan(&pd).unwrap().unwrap().queue.unwrap();
    let mut stmts = Vec::new();
    for t in &q.targets {
        walk_stmts(&t.body, true, &mut stmts);
    }
    assert!(stmts
        .iter()
        .any(|(s, _)| matches!(s, QStmt::Let(_, QE::Bin(BinOp::ModUni, QV::L(_), QV::K(_))))));
    assert!(stmts
        .iter()
        .any(|(s, _)| matches!(s, QStmt::Let(_, QE::Un(UnOp::Sin, QV::L(_))))));
}

/// libpd / pdlang mode: a message box's list into the left inlet of a binop or `dac~` takes a hidden `unpack f f` in
/// its edge's place (the fan-out order kept), outlet k into inlet k: `unpack` sends right to left, so the inlets 1..
/// take their atoms before the left inlet, Pd's `obj_list` order. No outlet goes to a signal inlet a signal feeds; a
/// one-atom box, a `bang` and hvcc mode are left as they are.
#[test]
fn a_list_into_a_main_signal_inlet_is_spread_over_the_inlets() {
    use super::desugar::spread_main_lists;
    // [loadbang] (0) -> [0.25 0.5 7( (1) -> [+~ 3] (2), [dac~ 1 2] (3), [+~] (5) with [osc~ 9] (4) on its right;
    // [msg 0.25( (6) and [msg bang( (7) -> [*~] (8).
    let pd = "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 0.25 0.5 7;\n#X obj 0 0 +~ 3;\n\
              #X obj 0 0 dac~ 1 2;\n#X obj 0 0 osc~ 9;\n#X obj 0 0 +~;\n#X msg 0 0 0.25;\n#X msg 0 0 bang;\n\
              #X obj 0 0 *~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 3 0;\n#X connect 4 0 5 1;\n\
              #X connect 1 0 5 0;\n#X connect 0 0 6 0;\n#X connect 6 0 8 0;\n#X connect 0 0 7 0;\n\
              #X connect 7 0 8 0;\n";
    for mode in [CompatMode::Pdlang, CompatMode::Libpd] {
        let mut p = parse_patch(pd).unwrap();
        p.compat = mode;
        let q = spread_main_lists(&p);
        let (u1, u2, u3) = (9, 10, 11);
        for u in [u1, u2, u3] {
            let n = q.node(NodeId::from_untyped(u)).expect("an unpack");
            assert_eq!(
                (n.name.as_str(), n.args.clone()),
                ("unpack", vec![Arg::Sym("f".into()); 2]),
                "{mode:?}"
            );
        }
        assert_eq!(
            q.edges,
            vec![
                e(0, OutletIdx::new(0), 1, 0),
                e(1, OutletIdx::new(0), u1, 0),
                e(1, OutletIdx::new(0), u2, 0),
                e(4, OutletIdx::new(0), 5, 1),
                e(1, OutletIdx::new(0), u3, 0),
                e(0, OutletIdx::new(0), 6, 0),
                e(6, OutletIdx::new(0), 8, 0),
                e(0, OutletIdx::new(0), 7, 0),
                e(7, OutletIdx::new(0), 8, 0),
                e(u1, OutletIdx::new(0), 2, 0),
                e(u1, OutletIdx::new(1), 2, 1),
                e(u2, OutletIdx::new(0), 3, 0),
                e(u2, OutletIdx::new(1), 3, 1),
                e(u3, OutletIdx::new(0), 5, 0),
            ],
            "{mode:?}"
        );
        // `+~ 3`'s right inlet then takes the 0.5 as its argument (hv2ir's `fc` var, its `sig~ 3`), its left inlet a
        // `sig~ 0` fed by the unpack's outlet 0.
        let r = insert_binop_vars(&p);
        let var_into = |inlet: InletIdx| {
            r.edges
                .iter()
                .find(|x| x.dst_node == NodeId::new(2) && x.dst_inlet == inlet)
                .map(|x| x.src_node)
                .expect("a var")
        };
        assert!(
            r.edges.contains(&e(
                u1,
                OutletIdx::new(0),
                var_into(InletIdx::new(0)).untyped(),
                0
            )),
            "{mode:?}"
        );
        assert!(
            r.edges.contains(&e(
                u1,
                OutletIdx::new(1),
                var_into(InletIdx::new(1)).untyped(),
                0
            )),
            "{mode:?}"
        );
    }
    let p = parse_patch(pd).unwrap();
    assert_eq!(spread_main_lists(&p), p);
}
