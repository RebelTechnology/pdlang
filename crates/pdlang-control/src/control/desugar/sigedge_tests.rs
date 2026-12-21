//! Three signal-graph shapes vanilla Pd runs although one of their connections does nothing, as libpd / pdlang mode
//! lower them: a signal into the right inlet of a signal binop with a creation argument (a float inlet in Pd: its DSP
//! sort ignores the connection), dropped with a `dropped-connection` warning ([`pd_drop_sig_into_float_inlets`]);
//! a signal into an `r~` / `receive~` / `catch~` (a message inlet in Pd), dropped the same way
//! ([`pd_drop_sig_into_bus_receives`]); and a float into the frequency inlet 0 of an `osc~` / `phasor~` that also
//! has a signal there (Pd sets the scalar the signal replaces), dropped with an `ignored-signal-message` warning
//! ([`pd_osc_freq_float`]). hvcc mode keeps every such edge (its lowering refuses them). The rows vs libpd: the compliance suite's `tests/cases/sigedge.mk`.

use super::*;
use crate::pdparse::CompatMode;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn parse(text: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

/// `[osc~ 110]` (node 0) -> `<binop>` (node 2) left, `[osc~ 55]` (node 1) -> its right inlet, a `[loadbang]` (3) ->
/// `[0.5(` (4) -> its right inlet too, `<binop>` -> `[dac~]` (5).
fn binop_patch(binop: &str, mode: CompatMode) -> Patch {
    parse(
        &format!(
            "#N canvas 0 0 400 300 10;\n#X obj 0 0 osc~ 110;\n#X obj 0 0 osc~ 55;\n#X obj 0 0 {};\n\
             #X obj 0 0 loadbang;\n#X msg 0 0 0.5;\n#X obj 0 0 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n\
             #X connect 3 0 4 0;\n#X connect 4 0 2 1;\n#X connect 2 0 5 0;\n",
            binop
        ),
        mode,
    )
}

fn has_edge(p: &Patch, src: usize, dst: usize, inlet: InletIdx) -> bool {
    p.edges.iter().any(|e| {
        e.src_node == NodeId::from_untyped(src)
            && e.dst_node == NodeId::from_untyped(dst)
            && e.dst_inlet == inlet
    })
}

#[test]
fn a_signal_into_a_scalar_binops_right_inlet_is_dropped_in_pd_modes() {
    for mode in PD_MODES {
        for binop in [
            "+~ 1", "-~ 1", "*~ 0.5", "/~ 2", "max~ 0", "min~ 0.3", "log~ 2", "pow~ 2", "*~ foo",
        ] {
            let (q, w) = drop_plain_inlet_messages_named(&binop_patch(binop, mode));
            assert!(
                !has_edge(&q, 1, 2, InletIdx::new(1)),
                "{mode:?} {binop}: the signal edge is dropped"
            );
            assert!(
                has_edge(&q, 0, 2, InletIdx::new(0)),
                "{mode:?} {binop}: the left signal stays"
            );
            assert!(
                has_edge(&q, 4, 2, InletIdx::new(1)),
                "{mode:?} {binop}: the float into the float inlet stays"
            );
            assert_eq!(w.len(), 1, "{mode:?} {binop}: {w:?}");
            assert_eq!(w[0].name, crate::control::warn::DROPPED_CONNECTION);
            assert_eq!(w[0].node, Some(NodeId::new(2)));
            assert!(
                w[0].contains(
                    "the signal connection from `osc~` (node 1) outlet 0 into inlet 1 is dropped"
                ) && w[0].contains("audio signal outlet connected to nonsignal inlet (ignored)"),
                "{mode:?} {binop}: {}",
                w[0].text
            );
        }
    }
}

#[test]
fn a_binop_without_an_argument_and_hvcc_mode_keep_the_signal_edge() {
    for mode in PD_MODES {
        // No argument: the right inlet is a signal inlet.
        let p = binop_patch("pow~", mode);
        let (q, w) = pd_drop_sig_into_float_inlets(&p);
        assert!(has_edge(&q, 1, 2, InletIdx::new(1)), "{mode:?}");
        assert!(w.is_empty(), "{mode:?}: {w:?}");
        // A class that is not one of Pd's scalar binops.
        let (q, w) = pd_drop_sig_into_float_inlets(&binop_patch("clip~ -0.5 0.5", mode));
        assert!(has_edge(&q, 1, 2, InletIdx::new(1)), "{mode:?} clip~");
        assert!(w.is_empty(), "{mode:?} clip~: {w:?}");
    }
    let (q, w) = drop_plain_inlet_messages_named(&binop_patch("pow~ 2", CompatMode::Hvcc));
    assert!(has_edge(&q, 1, 2, InletIdx::new(1)), "hvcc");
    assert!(w.is_empty(), "hvcc: {w:?}");
}

/// `[sig~ 440]` (node 0) and `[loadbang]` (1) -> `<msg>` (2) into inlet `inlet` of `<osc>` (node 3) -> `[dac~]`
/// (4); the `sig~` feeds inlet 0 when `sig`.
fn osc_patch(osc: &str, msg: &str, inlet: InletIdx, sig: bool, mode: CompatMode) -> Patch {
    let s = if sig { "#X connect 0 0 3 0;\n" } else { "" };
    parse(
        &format!(
            "#N canvas 0 0 400 300 10;\n#X obj 0 0 sig~ 440;\n#X obj 0 0 loadbang;\n#X msg 0 0 {};\n\
             #X obj 0 0 {};\n#X obj 0 0 dac~;\n#X connect 1 0 2 0;\n#X connect 2 0 3 {};\n{}#X connect 3 0 4 0;\n",
            msg, osc, inlet, s
        ),
        mode,
    )
}

#[test]
fn a_float_beside_an_oscillators_frequency_signal_is_ignored_in_pd_modes() {
    for mode in PD_MODES {
        for osc in ["osc~ 0", "phasor~ 0"] {
            let (q, w) = drop_plain_inlet_messages_named(&osc_patch(
                osc,
                "220",
                InletIdx::new(0),
                true,
                mode,
            ));
            assert!(
                !has_edge(&q, 2, 3, InletIdx::new(0)),
                "{mode:?} {osc}: the float edge is dropped"
            );
            assert!(
                q.node(NodeId::new(2)).is_none(),
                "{mode:?} {osc}: the message box that only fed it goes"
            );
            assert!(
                has_edge(&q, 0, 3, InletIdx::new(0)),
                "{mode:?} {osc}: the signal stays"
            );
            assert_eq!(w.len(), 1, "{mode:?} {osc}: {w:?}");
            assert_eq!(w[0].name, crate::control::warn::IGNORED_SIGNAL_MESSAGE);
            assert!(
                w[0].contains("a float into signal inlet 0 of")
                    && w[0].contains("is ignored, as in Pd"),
                "{mode:?} {osc}: {}",
                w[0].text
            );
        }
    }
}

#[test]
fn the_phase_inlet_a_lone_frequency_float_a_method_and_hvcc_mode_keep_their_edges() {
    for mode in PD_MODES {
        for osc in ["osc~ 0", "phasor~ 0"] {
            // A float into the phase inlet 1, beside a frequency signal.
            let (q, _) = drop_plain_inlet_messages_named(&osc_patch(
                osc,
                "0.25",
                InletIdx::new(1),
                true,
                mode,
            ));
            assert!(
                has_edge(&q, 2, 3, InletIdx::new(1)),
                "{mode:?} {osc}: phase"
            );
            // No signal on inlet 0: the float sets the frequency.
            let (q, w) = drop_plain_inlet_messages_named(&osc_patch(
                osc,
                "220",
                InletIdx::new(0),
                false,
                mode,
            ));
            assert!(
                has_edge(&q, 2, 3, InletIdx::new(0)),
                "{mode:?} {osc}: lone float"
            );
            assert!(w.is_empty(), "{mode:?} {osc}: {w:?}");
            // A source that may send another word is not a plain float.
            let p = osc_patch(osc, "220 \\, set 3", InletIdx::new(0), true, mode);
            let e = p
                .edges
                .iter()
                .find(|e| e.src_node == NodeId::new(2) && e.dst_node == NodeId::new(3))
                .expect("the message edge");
            assert!(!pd_osc_freq_float(
                &p,
                p.node(NodeId::new(3)).unwrap(),
                e,
                &|i| {
                    p.node(NodeId::from_untyped(i))
                        .is_some_and(|n| !is_signal_obj(n))
                }
            ));
        }
    }
    let (q, w) = drop_plain_inlet_messages_named(&osc_patch(
        "osc~ 0",
        "220",
        InletIdx::new(0),
        true,
        CompatMode::Hvcc,
    ));
    assert!(has_edge(&q, 2, 3, InletIdx::new(0)), "hvcc");
    assert!(w.is_empty(), "hvcc: {w:?}");
}

/// `[sig~ 1]` (node 0) -> `<bus>` (node 1) -> `[dac~]` (2); `[loadbang]` (3) -> `[set bar(` (4) -> `<bus>`, and
/// `[sig~ 1]` -> `[env~]` (5) -> `<bus>` too when `ctl`.
fn bus_patch(bus: &str, ctl: bool, mode: CompatMode) -> Patch {
    let c = if ctl {
        "#X connect 3 0 4 0;\n#X connect 4 0 1 0;\n#X connect 0 0 5 0;\n#X connect 5 0 1 0;\n"
    } else {
        ""
    };
    parse(
        &format!(
            "#N canvas 0 0 400 300 10;\n#X obj 0 0 sig~ 1;\n#X obj 0 0 {};\n#X obj 0 0 dac~;\n\
             #X obj 0 0 loadbang;\n#X msg 0 0 set bar;\n#X obj 0 0 env~;\n#X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n{}",
            bus, c
        ),
        mode,
    )
}

#[test]
fn a_signal_into_a_signal_receive_or_catch_is_dropped_in_pd_modes() {
    for mode in PD_MODES {
        for bus in ["r~ foo", "receive~ foo", "catch~ foo"] {
            let cls = bus.split(' ').next().unwrap();
            let (q, w) = drop_plain_inlet_messages_named(&bus_patch(bus, false, mode));
            assert!(
                !has_edge(&q, 0, 1, InletIdx::new(0)),
                "{mode:?} {bus}: the signal edge is dropped"
            );
            assert!(
                has_edge(&q, 1, 2, InletIdx::new(0)),
                "{mode:?} {bus}: its output stays"
            );
            assert_eq!(w.len(), 1, "{mode:?} {bus}: {w:?}");
            assert_eq!(w[0].name, crate::control::warn::DROPPED_CONNECTION);
            assert_eq!(w[0].node, Some(NodeId::new(1)));
            assert_eq!(
                w[0].text,
                format!(
                    "control: `{cls}` (node 1): the signal connection from `sig~` (node 0) outlet 0 into inlet 0 \
                     is dropped, as vanilla Pd ignores it (\"audio signal outlet connected to nonsignal inlet \
                     (ignored)\"): `{cls}` has no signal inlet and reads only its bus"
                ),
                "{mode:?} {bus}"
            );
            // A message and a control outlet's float into the box are kept, for their own lowering or refusal.
            let (q, w) = pd_drop_sig_into_bus_receives(&bus_patch(bus, true, mode));
            assert!(!has_edge(&q, 0, 1, InletIdx::new(0)), "{mode:?} {bus}");
            assert!(
                has_edge(&q, 4, 1, InletIdx::new(0)),
                "{mode:?} {bus}: the message stays"
            );
            assert!(
                has_edge(&q, 5, 1, InletIdx::new(0)),
                "{mode:?} {bus}: env~'s float stays"
            );
            assert_eq!(w.len(), 1, "{mode:?} {bus}: {w:?}");
        }
    }
}

#[test]
fn hvcc_mode_and_a_signal_send_keep_their_signal_edges() {
    for bus in ["r~ foo", "receive~ foo", "catch~ foo"] {
        let p = bus_patch(bus, false, CompatMode::Hvcc);
        let (q, w) = drop_plain_inlet_messages_named(&p);
        assert!(has_edge(&q, 0, 1, InletIdx::new(0)), "hvcc {bus}");
        assert!(w.is_empty(), "hvcc {bus}: {w:?}");
    }
    for mode in PD_MODES {
        for bus in ["s~ foo", "throw~ foo"] {
            let (q, w) = pd_drop_sig_into_bus_receives(&bus_patch(bus, false, mode));
            assert!(has_edge(&q, 0, 1, InletIdx::new(0)), "{mode:?} {bus}");
            assert!(w.is_empty(), "{mode:?} {bus}: {w:?}");
        }
    }
}
