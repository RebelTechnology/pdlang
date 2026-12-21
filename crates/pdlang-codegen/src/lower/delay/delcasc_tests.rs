//! Delay lines joined through a control path in libpd / pdlang mode (docs/DESIGN-delay.md section 12): only Pd's
//! signal connections enter its DSP sort (src/g_canvas.c:1451), so a `delread~` -> `snapshot~` -> `sig~` ->
//! `delwrite~` path is no part of a delay line's input chain there and each read keeps Pd's order against its own
//! writer (`pd_writer_first`). hvcc mode keeps every edge in the chains. The renders against libpd: the `dcc_` rows of
//! `tests/cases/delcasc.mk`.

use super::*;
use crate::lower::*;
use inkwell::context::Context;
use pdlang_front::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// The front end the driver uses (`load_patch_file_mode`) under `mode`.
fn loaded(text: &str, mode: CompatMode) -> Patch {
    let (mut p, _) = pdlang_front::pdtree::load_patch_file_mode("t.pd", text, mode).expect("loads");
    p.compat = mode;
    p
}

/// The build of `p`: `Ok` or its refusal.
fn build(p: &Patch) -> Result<(), Diag> {
    let ctx = Context::create();
    build_ctx_module_from_graph_seeded(&ctx, "t", p, None).map(|m| m.verify().expect("verifies"))
}

/// Line `b` feeds line `a` by a signal wire (`delread~ b` -> `delwrite~ a`) and line `a` feeds line `b` through a
/// control path (`delread~ a` -> `snapshot~`, banged by a `metro` -> `sig~` -> `delwrite~ b`).
const CASCADE_CTL: &str = "#N canvas 0 0 400 300 10;\n\
#X obj 10 10 delread~ a 10;\n#X obj 10 10 delwrite~ a 100;\n#X obj 10 10 snapshot~;\n\
#X obj 10 10 delread~ b 10;\n#X obj 10 10 sig~;\n#X obj 10 10 delwrite~ b 100;\n#X obj 10 10 dac~;\n\
#X obj 10 10 loadbang;\n#X obj 10 10 metro 10;\n\
#X connect 3 0 1 0;\n#X connect 0 0 2 0;\n#X connect 2 0 4 0;\n#X connect 4 0 5 0;\n#X connect 0 0 6 0;\n\
#X connect 7 0 8 0;\n#X connect 8 0 2 0;\n";

/// [`CASCADE_CTL`]'s boxes inside `[pd sub]`, an `outlet~` to the root `dac~`.
const CASCADE_CTL_SUB: &str = "#N canvas 0 0 400 300 10;\n#N canvas 0 22 450 300 sub 0;\n\
#X obj 10 10 delread~ a 10;\n#X obj 10 10 delwrite~ a 100;\n#X obj 10 10 snapshot~;\n\
#X obj 10 10 delread~ b 10;\n#X obj 10 10 sig~;\n#X obj 10 10 delwrite~ b 100;\n#X obj 10 10 outlet~;\n\
#X obj 10 10 loadbang;\n#X obj 10 10 metro 10;\n\
#X connect 3 0 1 0;\n#X connect 0 0 2 0;\n#X connect 2 0 4 0;\n#X connect 4 0 5 0;\n#X connect 0 0 6 0;\n\
#X connect 7 0 8 0;\n#X connect 8 0 2 0;\n#X restore 10 10 pd sub;\n#X obj 10 40 dac~;\n\
#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n";

/// One line whose read reaches its own writer only through a control path: `delread~ a` -> `snapshot~` (`metro`) ->
/// `sig~` -> `*~ 0.3` -> `+~` -> `delwrite~ a`, the `+~` fed by an `osc~` created last (Pd runs the writer first).
const SELF_CTL: &str = "#N canvas 0 0 900 700 10;\n\
#X obj 20 20 r pin;\n#X obj 20 50 metro 10;\n#X obj 20 80 delread~ a 5;\n#X obj 20 110 +~;\n\
#X obj 20 140 delwrite~ a 100;\n#X obj 20 170 snapshot~;\n#X obj 20 200 sig~;\n#X obj 20 230 *~ 0.3;\n\
#X obj 20 260 dac~;\n#X obj 20 290 osc~ 330;\n\
#X connect 0 0 1 0;\n#X connect 1 0 5 0;\n#X connect 9 0 3 0;\n#X connect 7 0 3 1;\n#X connect 3 0 4 0;\n\
#X connect 2 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n#X connect 2 0 8 0;\n#X connect 2 0 8 1;\n";

/// Each pd-mode reader of `plan` reads after its writer exactly when Pd runs the writer first.
fn reads_in_pd_order(plan: &DelayPlan) {
    assert!(!plan.readers.is_empty());
    for r in &plan.readers {
        let p = r.pd.expect("a pd-mode reader");
        assert!(!(p.writer_first && r.read_first), "{:?}", r);
    }
}

#[test]
fn control_path_cascade_plans_in_the_pd_modes() {
    for mode in PD_MODES {
        let plan = DelayPlan::build(&loaded(CASCADE_CTL, mode))
            .unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        assert_eq!(plan.tables.len(), 2);
        reads_in_pd_order(&plan);
        // `delread~ b` is in `delwrite~ a`'s input chain (a signal wire): read before that write. `delread~ a`
        // reaches `delwrite~ b` only through the control path: no order between them is imposed.
        let seq = plan.hv_seq.as_ref().expect("the per-graph sequence");
        let at = |o: DelOp| seq.iter().position(|x| *x == o).expect("in the sequence");
        assert!(
            at(DelOp::Read(NodeId::new(3))) < at(DelOp::Write(0)),
            "{:?}: {:?}",
            mode,
            seq
        );
    }
}

#[test]
fn control_path_cascade_in_a_sub_patch_plans_in_the_pd_modes() {
    for mode in PD_MODES {
        let p = loaded(CASCADE_CTL_SUB, mode);
        let plan = DelayPlan::build(&p).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        assert_eq!(plan.tables.len(), 2);
        reads_in_pd_order(&plan);
        assert!(
            plan.hv_seq.is_some(),
            "a sub-patch line takes the per-graph sequence"
        );
    }
}

#[test]
fn own_line_through_a_control_path_is_read_in_pd_order() {
    for mode in PD_MODES {
        let p = loaded(SELF_CTL, mode);
        let plan = DelayPlan::build(&p).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        let r = &plan.readers[0];
        assert!(r.pd.expect("pd read").writer_first, "{:?}", mode);
        assert!(
            !r.read_first,
            "{:?}: the control path does not pull the read into the write",
            mode
        );
        build(&p).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
    }
}

/// hvcc mode keeps every edge in the input chains: its plan of [`CASCADE_CTL`] is the per-graph sequence with each
/// read before the write whose chain (control path included) holds it.
#[test]
fn hvcc_mode_plan_of_the_control_path_cascade_is_unchanged() {
    let plan = DelayPlan::build(&loaded(CASCADE_CTL, CompatMode::Hvcc)).expect("plans");
    let rf: Vec<(usize, bool)> = plan
        .readers
        .iter()
        .map(|r| (r.node.index(), r.read_first))
        .collect();
    assert_eq!(rf, vec![(0, false), (3, true)]);
    assert_eq!(
        plan.hv_seq,
        Some(vec![
            DelOp::Read(NodeId::new(3)),
            DelOp::Write(0),
            DelOp::Read(NodeId::new(0)),
            DelOp::Write(1)
        ])
    );
}

/// A cascade through a true signal loop (`+~` -> `*~` -> `+~`) keeps a refusal in the pd modes, with Pd's reason and
/// no word of hvcc's schedule.
#[test]
fn pd_mode_cascade_through_a_dsp_loop_keeps_pds_reason() {
    let text = "#N canvas 0 0 900 700 10;\n\
#X obj 20 20 osc~ 220;\n#X obj 20 50 delwrite~ a 100;\n#X obj 20 80 delread~ a 10;\n#X obj 20 110 +~;\n\
#X obj 20 140 *~ 0.5;\n#X obj 20 170 delwrite~ b 100;\n#X obj 20 200 delread~ b 20;\n#X obj 20 230 dac~;\n\
#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 3 1;\n#X connect 3 0 5 0;\n\
#X connect 6 0 7 0;\n";
    for mode in PD_MODES {
        let p = loaded(text, mode);
        let e = build(&p).expect_err("refused");
        assert!(e.text().contains("DSP loop"), "{:?}: {}", mode, e);
        assert!(!e.text().contains("hvcc"), "{:?}: {}", mode, e);
        let e = DelayPlan::build(&p).expect_err("refused");
        assert!(e.text().contains("DSP loop"), "{:?}: {}", mode, e);
        assert!(!e.text().contains("hvcc"), "{:?}: {}", mode, e);
    }
}
