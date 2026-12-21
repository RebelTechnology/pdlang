//! The `sig~ 0` nodes `tabosc_scalar_inlets` puts in front of a
//! pd-mode message-driven `tabosc4~` are marked (`Patch::tabosc_scalar_sigs`), and `tabosc_scalar_sigs` returns only
//! the marked ones: a user's own `sig~ 0` of the same shape, created last, stays a Pd object in Pd's DSP order
//! (a match by shape and position would drop it). Checked through the production rewrite chain
//! (insert, then `pdlang_control::control::desugar_gui`), as `build.rs` and `signal.rs` run it.
use super::tabsig::*;
use crate::lower::*;
use pdlang_front::diag::Diag;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;

const MODES: [pdparse::CompatMode; 2] = [pdparse::CompatMode::Libpd, pdparse::CompatMode::Pdlang];

fn pp(text: &str, mode: pdparse::CompatMode) -> Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

/// The production rewrite chain from the insertion on (`build.rs`, `signal.rs`).
fn chain(text: &str, mode: pdparse::CompatMode) -> Patch {
    pdlang_control::control::desugar_gui(&tabosc_scalar_inlets(&pp(text, mode)))
}

fn build(text: &str, mode: pdparse::CompatMode) -> Result<(), Diag> {
    let ctx = Context::create();
    build_ctx_module_from_graph_seeded(&ctx, "t", &pp(text, mode), None).map(|_| ())
}

/// Probe r152u_usersig0: loadbang -> msg 300 -> a user `sig~ 0` (node
/// 8, created last) -> `tabosc4~ r152u`; metro 10 -> `tabwrite~ r152u` fed by `phasor~ 5`.
const USER_LAST: &str = "#N canvas 0 0 900 700 10;\n#X obj 20 20 loadbang;\n#X msg 20 50 300;\n\
     #X obj 20 90 tabosc4~ r152u;\n#X obj 20 140 dac~;\n#X obj 200 20 metro 10;\n#X obj 200 50 phasor~ 5;\n\
     #X obj 200 90 tabwrite~ r152u;\n#X obj 300 20 table r152u 35;\n#X obj 20 70 sig~ 0;\n#X connect 0 0 1 0;\n\
     #X connect 1 0 8 0;\n#X connect 8 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n#X connect 0 0 4 0;\n\
     #X connect 4 0 6 0;\n#X connect 5 0 6 0;\n";

/// Two readers of a read-only table: `tabosc4~ m` (node 2) fed by a message (pdlang inserts its `sig~ 0`), and
/// `tabosc4~ m` (node 4) fed by a user's own `sig~ 0` (node 6, created last) driven by a message.
const MIXED: &str = "#N canvas 0 0 900 700 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 300;\n#X obj 0 0 tabosc4~ m;\n\
     #X obj 0 0 dac~;\n#X obj 0 0 tabosc4~ m;\n#X obj 0 0 table m 35;\n#X obj 0 0 sig~ 0;\n#X connect 0 0 1 0;\n\
     #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 1 0 6 0;\n#X connect 6 0 4 0;\n#X connect 4 0 3 1;\n";

/// A message-driven `tabosc4~` (node 1) whose float comes from an init `tgl` (node 0, on = 1, nonzero = 300):
/// `desugar_gui` (`lower_iemgui_init`) adds nodes after the insertion, so the inserted `sig~` is not the newest node.
const GUI: &str = "#N canvas 0 0 900 700 10;\n\
     #X obj 0 0 tgl 15 1 empty empty empty 17 7 0 10 -262144 -1 -1 1 300;\n#X obj 0 0 tabosc4~ g;\n\
     #X obj 0 0 dac~;\n#X obj 0 0 table g 35;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";

/// A user's `sig~ 0` created last in front of a `tabosc4~` is no inserted node: it is in Pd's DSP order, and
/// r152u_usersig0 lowers in both pd modes (a position rule would refuse it as writer first).
#[test]
fn users_last_sig_is_not_taken_as_inserted() {
    for mode in MODES {
        let p = chain(USER_LAST, mode);
        assert!(
            tabosc_scalar_sigs(&p).is_empty(),
            "{mode:?}: {:?}",
            tabosc_scalar_sigs(&p)
        );
        let ord = crate::lower::delay::pd_dsp_order_tab(&p).expect("modelled");
        assert!(
            ord.contains(&8),
            "{mode:?}: the user's sig~ is a Pd object: {ord:?}"
        );
        build(USER_LAST, mode).unwrap_or_else(|e| panic!("{mode:?} lowers: {e}"));
    }
}

/// An inserted `sig~ 0` beside a user one in one patch: only the inserted one is listed and dropped from the order.
#[test]
fn only_the_inserted_sig_is_listed_beside_a_users() {
    for mode in MODES {
        let p = chain(MIXED, mode);
        let sig = tabosc_scalar_sigs(&p);
        assert_eq!(sig.len(), 1, "{mode:?}: {sig:?}");
        assert_ne!(sig[0], 6, "{mode:?}");
        let n = p.node(NodeId::from_untyped(sig[0])).expect("inserted node");
        assert_eq!(n.name, "sig~", "{mode:?}");
        assert!(
            p.edges
                .iter()
                .any(|e| e.src_node == NodeId::from_untyped(sig[0])
                    && e.dst_node == NodeId::new(2)
                    && e.dst_inlet == InletIdx::new(0)),
            "{mode:?}: the inserted sig~ feeds tabosc4~ node 2"
        );
        let ord = crate::lower::delay::pd_dsp_order_tab(&p).expect("modelled");
        assert!(
            !ord.contains(&sig[0]) && ord.contains(&6),
            "{mode:?}: {ord:?}"
        );
        build(MIXED, mode).unwrap_or_else(|e| panic!("{mode:?} lowers: {e}"));
    }
}

/// The marker survives `desugar_gui` adding nodes after the insertion, and hvcc mode lists none.
#[test]
fn marker_survives_desugar_gui_and_hvcc_lists_none() {
    for mode in MODES {
        let raw = tabosc_scalar_inlets(&pp(GUI, mode));
        let ins = tabosc_scalar_sigs(&raw);
        assert_eq!(ins.len(), 1, "{mode:?}: {ins:?}");
        let p = pdlang_control::control::desugar_gui(&raw);
        assert_eq!(tabosc_scalar_sigs(&p), ins, "{mode:?}");
    }
    let p = chain(MIXED, pdparse::CompatMode::Hvcc);
    assert!(tabosc_scalar_sigs(&p).is_empty());
}
