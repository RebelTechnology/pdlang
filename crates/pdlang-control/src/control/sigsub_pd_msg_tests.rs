//! libpd / pdlang mode: messages into a signal sub-patch's inlet as Pd delivers them (`pdparse::pd_sig_let_messages`,
//! src/m_obj.c `inlet_float` / `inlet_fwd`, src/g_io.c `vinlet_fwd`), an `outlet~` with nothing inside, and a
//! sub-patch with no signal object. hvcc mode keeps the S5 refusals (`sigsub_tests` and the last test here).
use crate::control::{
    check_sig_subpatch, ControlPlan, CtlOp, MAtom, SIGSUB_EMPTY_OUTLET_REFUSAL,
    SIGSUB_INNER_INLET_REFUSAL, SIGSUB_MESSAGE_REFUSAL, SIGSUB_PD_MIXED_MESSAGE_REFUSAL,
};
use crate::pdparse::{CompatMode, Patch, SIG_LET_IN, SIG_LET_OUT, SIG_LET_ZERO};
use crate::pdtree::load_patch_file_mode;
use pdlang_front::ids::OutletIdx;

const PD: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn load(text: &str, mode: CompatMode) -> Patch {
    let (mut p, _) = load_patch_file_mode("t.pd", text, mode).expect("loads");
    p.compat = mode;
    p
}

fn count(p: &Patch, name: &str) -> usize {
    p.nodes.iter().filter(|n| n.name == name).count()
}

/// Every op of the static plan.
fn ops(p: &Patch) -> Vec<CtlOp> {
    ControlPlan::build(p)
        .expect("builds")
        .expect("a control plan")
        .all_ops()
        .cloned()
        .collect()
}

/// The value each `SigSet` of the plan sets, in order.
fn sig_sets(p: &Patch) -> Vec<f32> {
    ops(p)
        .iter()
        .filter_map(|o| match o {
            CtlOp::SigSet { v, .. } => Some(*v),
            _ => None,
        })
        .collect()
}

/// The atoms of each `print` of the plan, in order.
fn prints(p: &Patch) -> Vec<Vec<MAtom>> {
    ops(p)
        .iter()
        .filter_map(|o| match o {
            CtlOp::Print { atoms, .. } => Some(atoms.clone()),
            _ => None,
        })
        .collect()
}

/// A root `[loadbang] -> [<msg>(` into `pd g`'s left inlet (with `osc~ 220` too when `sig`), `pd g`'s `inlet~` straight
/// to its `outlet~` (with `extra` boxes and edges inside, the `inlet~` box 0, the `outlet~` box 1), `pd g -> dac~`.
fn shape(msg: &str, sig: bool, extra: &str, extra_edges: &str) -> String {
    let osc = if sig {
        "#X obj 100 10 osc~ 220;\n#X connect 4 0 2 0;\n"
    } else {
        ""
    };
    format!(
        "#N canvas 0 0 400 300 10;\n#X obj 10 10 loadbang;\n#X msg 10 30 {msg};\n#N canvas 0 0 300 200 g 0;\n\
         #X obj 10 10 inlet~;\n#X obj 10 160 outlet~;\n{extra}#X connect 0 0 1 0;\n{extra_edges}\
         #X restore 10 60 pd g;\n#X obj 10 90 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 2 0 3 0;\n{osc}"
    )
}

#[test]
fn a_float_into_an_unconnected_signal_inlet_is_its_constant() {
    for mode in PD {
        let p = load(&shape("0.25", false, "", ""), mode);
        assert_eq!(count(&p, SIG_LET_IN), 0, "{mode:?}");
        assert_eq!(count(&p, "sig~"), 1, "{mode:?}");
        assert!(check_sig_subpatch(&p).is_ok(), "{mode:?}");
        assert_eq!(sig_sets(&p), vec![0.25], "{mode:?}");
        // The last float wins: a second box, `[t b b]` firing it first.
        let extra = "#X obj 150 10 t b b;\n#X msg 150 30 0.5;\n";
        let t =
            shape("0.25", false, "", "").replace("#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n", "");
        let t = format!(
            "{t}{extra}#X connect 0 0 4 0;\n#X connect 4 0 1 0;\n#X connect 4 1 5 0;\n#X connect 5 0 2 0;\n\
             #X connect 1 0 2 0;\n"
        );
        let p = load(&t, mode);
        assert_eq!(sig_sets(&p), vec![0.5, 0.25], "{mode:?}");
    }
}

#[test]
fn a_float_into_a_signal_connected_inlet_is_dropped() {
    for mode in PD {
        let p = load(&shape("0.25", true, "", ""), mode);
        assert_eq!(count(&p, SIG_LET_IN), 1, "{mode:?}");
        assert_eq!(count(&p, "sig~"), 0, "{mode:?}");
        let msg = p.nodes.iter().find(|n| n.name == "msg").unwrap().index;
        assert!(!p.edges.iter().any(|e| e.src_node == msg), "{mode:?}");
        assert!(check_sig_subpatch(&p).is_ok(), "{mode:?}");
    }
}

#[test]
fn a_float_into_the_inlet_object_from_inside_sets_the_constant() {
    // output~'s right inlet: `[loadbang] -> [10000( -> [inlet~]` inside, nothing connected from the parent.
    let t = "#N canvas 0 0 400 300 10;\n#N canvas 0 0 300 200 g 0;\n#X obj 10 10 inlet~;\n#X obj 10 160 outlet~;\n\
             #X obj 80 10 loadbang;\n#X msg 80 30 10000;\n#X obj 10 80 *~ 1;\n#X connect 0 0 4 0;\n\
             #X connect 4 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 0 0 0;\n#X restore 10 60 pd g;\n\
             #X obj 10 90 dac~;\n#X connect 0 0 1 0;\n";
    for mode in PD {
        let p = load(t, mode);
        assert_eq!(count(&p, "sig~"), 1, "{mode:?}");
        assert!(check_sig_subpatch(&p).is_ok(), "{mode:?}");
        assert_eq!(sig_sets(&p), vec![10000.0], "{mode:?}");
    }
    // hvcc mode drops an `inlet~` its parent does not feed, with its inner connections ([V7]), and refuses the inner
    // connection into one it feeds.
    let p = load(t, CompatMode::Hvcc);
    assert_eq!(count(&p, SIG_LET_IN) + count(&p, "sig~"), 0);
    let fed = format!("{t}#X obj 100 10 osc~ 220;\n#X connect 2 0 0 0;\n");
    let e = check_sig_subpatch(&load(&fed, CompatMode::Hvcc)).unwrap_err();
    assert!(e.text().contains(SIGSUB_INNER_INLET_REFUSAL), "{e}");
    // The pd modes drop the inner float there: the inlet carries the parent's signal.
    for mode in PD {
        let p = load(&fed, mode);
        assert_eq!(count(&p, SIG_LET_IN), 1, "{mode:?}");
        assert!(check_sig_subpatch(&p).is_ok(), "{mode:?}");
        assert!(sig_sets(&p).is_empty(), "{mode:?}");
    }
}

#[test]
fn other_messages_come_out_of_the_inlet_right_outlet() {
    // `[inlet~]` outlet 1 -> `[route level]` -> `[print a]`; its outlet 1 -> `[print b]`.
    let extra = "#X obj 60 40 route level;\n#X obj 60 80 print a;\n#X obj 160 80 print b;\n";
    let edges = "#X connect 0 1 2 0;\n#X connect 2 0 3 0;\n#X connect 2 1 4 0;\n";
    for mode in PD {
        for sig in [false, true] {
            let p = load(&shape("level 1", sig, extra, edges), mode);
            assert!(check_sig_subpatch(&p).is_ok(), "{mode:?} {sig}");
            assert_eq!(prints(&p), vec![vec![MAtom::F(1.0)]], "{mode:?} {sig}");
            assert!(!p.edges.iter().any(|e| e.src_outlet == OutletIdx::new(1)
                && p.node(e.src_node)
                    .is_some_and(|n| n.name == SIG_LET_IN || n.name == "sig~")));
            let p = load(&shape("bang", sig, extra, edges), mode);
            assert_eq!(prints(&p), vec![vec![MAtom::Bang]], "{mode:?} {sig}");
            let p = load(&shape("symbol foo", sig, extra, edges), mode);
            assert_eq!(prints(&p).len(), 1, "{mode:?} {sig}");
        }
    }
}

#[test]
fn a_source_that_may_send_either_into_a_connected_right_outlet_is_refused_by_name() {
    let extra = "#X obj 60 40 print a;\n";
    let edges = "#X connect 0 1 2 0;\n";
    for mode in PD {
        let p = load(&shape("\\$1", false, extra, edges), mode);
        let e = check_sig_subpatch(&p).unwrap_err();
        assert!(
            e.text().contains(SIGSUB_PD_MIXED_MESSAGE_REFUSAL),
            "{mode:?} {e}"
        );
        // `float 3` is a float by its selector: not read at compile time here, so refused too.
        let p = load(&shape("float 3", false, extra, edges), mode);
        let e = check_sig_subpatch(&p).unwrap_err();
        assert!(
            e.text().contains(SIGSUB_PD_MIXED_MESSAGE_REFUSAL),
            "{mode:?} {e}"
        );
        // With the right outlet unconnected the same box only sets the constant.
        let p = load(&shape("float 3", false, "", ""), mode);
        assert!(check_sig_subpatch(&p).is_ok(), "{mode:?}");
        assert_eq!(count(&p, "sig~"), 1, "{mode:?}");
    }
}

#[test]
fn an_empty_outlet_and_a_straight_let_pass_in_the_pd_modes() {
    // An `outlet~` with nothing inside (an `osc~` makes the sub-graph run), and `inlet~ -> outlet~` alone.
    let empty = "#N canvas 0 0 400 300 10;\n#N canvas 0 0 300 200 g 0;\n#X obj 10 10 osc~ 3;\n\
            #X obj 10 60 outlet~;\n#X obj 80 60 outlet~;\n#X connect 0 0 1 0;\n#X restore 10 10 pd g;\n\
            #X obj 10 60 dac~;\n#X connect 0 0 1 0;\n#X connect 0 1 1 1;\n";
    let straight = "#N canvas 0 0 400 300 10;\n#X obj 10 10 sig~ 0.5;\n#N canvas 0 0 300 200 mix 0;\n\
            #X obj 10 10 inlet~;\n#X obj 10 60 outlet~;\n#X connect 0 0 1 0;\n#X restore 10 100 pd mix;\n\
            #X obj 10 160 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    for mode in PD {
        assert!(check_sig_subpatch(&load(empty, mode)).is_ok(), "{mode:?}");
        let p = load(straight, mode);
        assert_eq!(count(&p, SIG_LET_ZERO), 0, "{mode:?}");
        assert_eq!(count(&p, SIG_LET_OUT), 1, "{mode:?}");
        assert!(check_sig_subpatch(&p).is_ok(), "{mode:?}");
    }
    // hvcc mode keeps both refusals.
    let e = check_sig_subpatch(&load(empty, CompatMode::Hvcc)).unwrap_err();
    assert!(e.text().contains(SIGSUB_EMPTY_OUTLET_REFUSAL), "{e}");
    let p = load(straight, CompatMode::Hvcc);
    assert_eq!(count(&p, SIG_LET_ZERO), 1);
}

#[test]
fn hvcc_mode_keeps_the_message_refusal() {
    let extra = "#X obj 60 40 print a;\n";
    let edges = "#X connect 0 1 2 0;\n";
    for msg in ["0.25", "level 1"] {
        let p = load(&shape(msg, false, extra, edges), CompatMode::Hvcc);
        assert_eq!(count(&p, SIG_LET_IN), 1);
        let e = check_sig_subpatch(&p).unwrap_err();
        assert!(e.text().contains(SIGSUB_MESSAGE_REFUSAL), "{msg}: {e}");
    }
}
