//! The control chain only an unexposed receive feeds never fires: [`without_unexposed_recvs`] comments it out with the
//! receive (same indices, its connections in and out removed), in every compat mode. A signal box below it keeps its
//! creation argument (no connection into that inlet), and a box with another, live input stays with that input.
use super::*;
use crate::pdparse::CompatMode;
use pdlang_front::ids::NodeId;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const MODES: [CompatMode; 3] = [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

/// The patch the public default (no receive exposed) compiles, and its warnings.
fn public(p: &Patch) -> (Patch, Vec<Warning>) {
    with_host_receives(Some(Vec::new()), || without_unexposed_recvs(p))
}

fn is_comment(p: &Patch, i: usize) -> bool {
    p.node(NodeId::from_untyped(i))
        .is_some_and(|n| n.kind == NodeKind::Placeholder && n.name == "text")
}

/// The connections of `p` as (src, outlet, dst, inlet).
fn edges(p: &Patch) -> Vec<(usize, usize, usize, usize)> {
    let mut out: Vec<_> = p
        .edges
        .iter()
        .map(|e| {
            (
                e.src_node.untyped(),
                e.src_outlet.index(),
                e.dst_node.untyped(),
                e.dst_inlet.index(),
            )
        })
        .collect();
    out.sort_unstable();
    out
}

/// Probe j3: `[r pin] -> [* 2] -> [osc~ 220] -> [dac~]`.
const J3: &str =
    "#X obj 20 20 r pin;\n#X obj 20 60 * 2;\n#X obj 20 100 osc~ 220;\n#X obj 20 180 dac~;\n\
                  #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";

/// Probe j1: `[r pin] -> [* 2] -> [sig~]` into `dac~`'s right inlet, beside `[receive gain] -> [*~]`.
const J1: &str = "#X obj 20 20 r pin;\n#X obj 20 60 * 2;\n#X obj 20 100 sig~;\n#X obj 120 20 receive gain;\n\
                  #X obj 20 140 *~;\n#X obj 20 180 dac~;\n#X obj 220 20 osc~ 220;\n#X connect 0 0 1 0;\n\
                  #X connect 1 0 2 0;\n#X connect 3 0 4 1;\n#X connect 6 0 4 0;\n#X connect 2 0 5 1;\n\
                  #X connect 4 0 5 0;\n";

#[test]
fn j3_chain_is_taken_and_osc_keeps_its_argument() {
    for mode in MODES {
        let p = pt(J3, mode);
        let (q, w) = public(&p);
        assert!(
            is_comment(&q, 0) && is_comment(&q, 1),
            "{:?}: {:?}",
            mode,
            q.nodes
        );
        assert_eq!(
            q.node(NodeId::new(2)).map(|n| n.name.as_str()),
            Some("osc~"),
            "{:?}",
            mode
        );
        assert_eq!(edges(&q), vec![(2, 0, 3, 0)], "{:?}", mode);
        assert_eq!(w.len(), 1, "{:?}: {:?}", mode, w);
        assert_eq!(q.nodes.len(), p.nodes.len());
    }
}

#[test]
fn j1_chains_are_taken_and_sig_has_no_input() {
    for mode in MODES {
        let (q, w) = public(&pt(J1, mode));
        assert!(
            is_comment(&q, 0) && is_comment(&q, 1) && is_comment(&q, 3),
            "{:?}: {:?}",
            mode,
            q.nodes
        );
        for i in [2, 4, 5, 6] {
            assert!(!is_comment(&q, i), "{:?}: node {}", mode, i);
        }
        assert!(
            q.edges.iter().all(|e| e.dst_node != NodeId::new(2)),
            "{:?}: {:?}",
            mode,
            edges(&q)
        );
        assert_eq!(
            edges(&q),
            vec![(2, 0, 5, 1), (4, 0, 5, 0), (6, 0, 4, 0)],
            "{:?}",
            mode
        );
        assert_eq!(w.len(), 2, "{:?}: {:?}", mode, w);
    }
}

#[test]
fn a_box_with_a_live_input_stays_with_it() {
    // [loadbang] -> [5( -> [+ ] right inlet, [r pin] -> [+ ] left inlet, [+ ] -> [print].
    let body = "#X obj 0 0 r pin;\n#X obj 0 0 loadbang;\n#X msg 0 0 5;\n#X obj 0 0 +;\n#X obj 0 0 print;\n\
                #X connect 1 0 2 0;\n#X connect 2 0 3 1;\n#X connect 0 0 3 0;\n#X connect 3 0 4 0;\n";
    for mode in MODES {
        let (q, _) = public(&pt(body, mode));
        assert!(is_comment(&q, 0), "{:?}", mode);
        for i in 1..5 {
            assert!(!is_comment(&q, i), "{:?}: node {}", mode, i);
        }
        assert_eq!(
            edges(&q),
            vec![(1, 0, 2, 0), (2, 0, 3, 1), (3, 0, 4, 0)],
            "{:?}",
            mode
        );
    }
}

#[test]
fn a_trigger_and_what_it_feeds_are_taken() {
    // [r pin] -> [t b b] -> [print] / [s x].
    let body = "#X obj 0 0 r pin;\n#X obj 0 0 t b b;\n#X obj 0 0 print;\n#X obj 0 0 s x;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 3 0;\n";
    for mode in MODES {
        let (q, w) = public(&pt(body, mode));
        assert!(
            (0..4).all(|i| is_comment(&q, i)),
            "{:?}: {:?}",
            mode,
            q.nodes
        );
        assert!(q.edges.is_empty(), "{:?}: {:?}", mode, edges(&q));
        assert_eq!(w.len(), 1, "{:?}: {:?}", mode, w);
    }
}

#[test]
fn a_signal_box_keeps_its_creation_argument() {
    // [r pin] -> [sig~ 3] -> [dac~].
    let body = "#X obj 0 0 r pin;\n#X obj 0 0 sig~ 3;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    for mode in MODES {
        let p = pt(body, mode);
        let (q, _) = public(&p);
        assert!(is_comment(&q, 0), "{:?}", mode);
        assert_eq!(q.node(NodeId::new(1)), p.node(NodeId::new(1)), "{:?}", mode);
        assert_eq!(edges(&q), vec![(1, 0, 2, 0)], "{:?}", mode);
    }
}

#[test]
fn a_send_to_a_table_stays() {
    // [r pin] -> [* 2] -> [s tab], with [table tab 4]: a send to a table's name writes it.
    let body = "#X obj 0 0 r pin;\n#X obj 0 0 * 2;\n#X obj 0 0 s tab;\n#X obj 0 0 table tab 4;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    for mode in MODES {
        let (q, _) = public(&pt(body, mode));
        assert!(is_comment(&q, 0) && is_comment(&q, 1), "{:?}", mode);
        assert!(!is_comment(&q, 2), "{:?}", mode);
        assert!(q.edges.is_empty(), "{:?}: {:?}", mode, edges(&q));
    }
}

#[test]
fn a_counter_loop_only_the_receive_starts_is_taken() {
    // [r hm] -> [metro 50] -> [f] <-> [+ 1], [f] -> [* 0.02] -> [sig~] -> [dac~]; beside it a loadbang-started
    // counter ([loadbang] -> [f] <-> [+ 1] -> [print]) the receive does not reach, which stays.
    let body = "#X obj 0 0 r hm;\n#X obj 0 0 metro 50;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 * 0.02;\n\
                #X obj 0 0 sig~;\n#X obj 0 0 dac~;\n#X obj 0 0 loadbang;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n\
                #X obj 0 0 print;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                #X connect 3 0 2 1;\n#X connect 2 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n\
                #X connect 7 0 8 0;\n#X connect 8 0 9 0;\n#X connect 9 0 8 1;\n#X connect 9 0 10 0;\n";
    for mode in MODES {
        let (q, _) = public(&pt(body, mode));
        assert!(
            (0..5).all(|i| is_comment(&q, i)),
            "{:?}: {:?}",
            mode,
            q.nodes
        );
        assert!(
            (5..11).all(|i| !is_comment(&q, i)),
            "{:?}: {:?}",
            mode,
            q.nodes
        );
        assert_eq!(
            edges(&q),
            vec![
                (5, 0, 6, 0),
                (7, 0, 8, 0),
                (8, 0, 9, 0),
                (9, 0, 8, 1),
                (9, 0, 10, 0)
            ],
            "{:?}",
            mode
        );
    }
}

#[test]
fn a_receive_only_the_chain_sends_to_goes_too() {
    // The h09_liststore probe: [r go] -> [t b b]; its right outlet -> [send rx( -> [list store 5], its left -> [; ry 7(;
    // [r rx] -> [sig~] and [r ry] -> [sig~] into [dac~]. Once the chain is gone, nothing sends to rx or ry. The pd
    // modes' loader (Pd's built-in classes first) reads it as the compile does.
    let body = "#X obj 30 30 r go;\n#X obj 30 60 t b b;\n#X msg 120 90 send rx;\n#X obj 120 120 list store 5;\n\
                #X msg 30 120 \\; ry 7;\n#X obj 30 200 r rx;\n#X obj 30 230 sig~;\n#X obj 120 200 r ry;\n\
                #X obj 120 230 sig~;\n#X obj 30 280 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 4 0;\n\
                #X connect 1 1 2 0;\n#X connect 2 0 3 0;\n#X connect 5 0 6 0;\n#X connect 6 0 9 0;\n\
                #X connect 7 0 8 0;\n#X connect 8 0 9 1;\n";
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let text = format!("{}{}", H, body);
        let (mut p, _) =
            crate::pdtree::load_patch_file_include("t.pd", &text, mode, &[]).expect("loads");
        p.compat = mode;
        let (q, w) = public(&p);
        assert!(
            [0, 1, 2, 3, 4, 5, 7].iter().all(|&i| is_comment(&q, i)),
            "{:?}: {:?}",
            mode,
            q.nodes
        );
        assert!(
            [6, 8, 9].iter().all(|&i| !is_comment(&q, i)),
            "{:?}: {:?}",
            mode,
            q.nodes
        );
        assert_eq!(edges(&q), vec![(6, 0, 9, 0), (8, 0, 9, 1)], "{:?}", mode);
        let named: Vec<bool> = ["'go'", "'rx'", "'ry'"]
            .iter()
            .map(|nm| w.iter().filter(|x| x.to_string().contains(nm)).count() == 1)
            .collect();
        assert_eq!((w.len(), named), (3, vec![true; 3]), "{:?}: {:?}", mode, w);
    }
}

#[test]
fn every_receive_exposed_leaves_the_patch_as_it_is() {
    for body in [J3, J1] {
        for mode in MODES {
            let p = pt(body, mode);
            let (q, w) = with_host_receives(None, || without_unexposed_recvs(&p));
            assert_eq!(q, p, "{:?}", mode);
            assert!(w.is_empty(), "{:?}: {:?}", mode, w);
        }
    }
}
