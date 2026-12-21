//! Pd's DSP sort order in libpd / pdlang mode where hvcc mode refuses a shape inside a signal sub-patch because pdlang
//! cannot prove hvcc's per-graph schedule, and the outlet ranks of a sub-patch box in that sort (docs/DESIGN-delay.md
//! section 12). Each lifted shape builds in both pd modes and keeps its hvcc-mode refusal, text unchanged, except the
//! shapes hvcc mode compiles in an assumed order with an `unproven-signal-order` warning (signal sends of two names in
//! a sub-patch, two queue `snapshot~`s in one, a signal bus object on the path of a sub-patch delay line) and a signal
//! table writer fed by a sub-patch delay read and a signal receive / catch of a send in another graph, which hvcc mode
//! builds unwarned (the latter in hvcc's order across graphs). The renders against libpd: the p304 /
//! p305 rows of `tests/cases/vanobj.mk`.

use crate::lower::*;
use inkwell::context::Context;
use pdlang_front::diag::Diag;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;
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

/// `text` builds in both pd modes and in hvcc mode.
fn everywhere(text: &str) {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang, CompatMode::Hvcc] {
        if let Err(e) = build(&loaded(text, mode)) {
            panic!("{:?}: {}", mode, e);
        }
    }
}

/// `text` builds in every mode with no `unproven-signal-order` warning in the pd modes; in hvcc mode it builds with
/// exactly one, whose text is returned.
fn assumed(text: &str) -> String {
    use pdlang_control::control::warn;
    let unproven = |mode: CompatMode| -> Vec<String> {
        let (r, ws) = warn::collect(|| build(&loaded(text, mode)));
        if let Err(e) = r {
            panic!("{:?}: {}", mode, e);
        }
        ws.into_iter()
            .filter(|w| w.name == warn::UNPROVEN_SIGNAL_ORDER)
            .map(|w| w.text)
            .collect()
    };
    for mode in PD_MODES {
        assert_eq!(unproven(mode), Vec::<String>::new(), "{:?}", mode);
    }
    let ws = unproven(CompatMode::Hvcc);
    assert_eq!(ws.len(), 1, "{:?}", ws);
    let w = ws[0].clone();
    for internal in ["B-OP3", "cycle", "__var", "hv_"] {
        assert!(!w.contains(internal), "{}", w);
    }
    w
}

/// A sub-patch holding a delay line (inlet~ -> delwrite~ l, delread~ l -> outlet~), as the root's node 1.
const SUB_LINE: &str = "#N canvas 0 0 450 300 line 0;\n#X obj 10 10 inlet~;\n#X obj 10 40 delwrite~ l 100;\n\
                        #X obj 10 70 delread~ l 15;\n#X obj 10 100 outlet~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n\
                        #X restore 10 40 pd line;\n";

/// A delay line inside a sub-patch feeding a throw~ at the root, its catch~ into dac~: hvcc mode compiles it, the delay
/// line in its sub-patch's order and the throw~ / catch~ in theirs, with the warning (placed at the delwrite~) naming
/// the bus object and that order. The pd modes take Pd's order, unwarned.
#[test]
fn throw_catch_beside_a_sub_patch_delay_line() {
    let t = format!(
        "#N canvas 0 0 450 300 10;\n#X obj 10 10 phasor~ 50;\n{SUB_LINE}#X obj 10 70 throw~ t;\n\
         #X obj 10 100 catch~ t;\n#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n"
    );
    assert_eq!(
        assumed(&t),
        "delwrite~ (node 1048577): this delay line inside a signal sub-patch shares a signal path with the signal \
         send / receive object `throw~` (node 2), whose order against it in hvcc's per-graph schedule is not proven; \
         pdlang assumes the delay-line reads and writes run in their graph's order (`delwrite~` (node 1048577), then \
         `delread~` (node 1048578)) and each send / receive in its own model's order, so a value may differ from \
         hvcc's by one block"
    );
    use pdlang_control::control::warn;
    let (_, ws) = warn::collect(|| build(&loaded(&t, CompatMode::Hvcc)));
    let w = ws
        .iter()
        .find(|w| w.name == warn::UNPROVEN_SIGNAL_ORDER)
        .expect("warned");
    assert_eq!(w.node, Some(NodeId::new(1048577)));
}

/// The same with `s~` / `r~` at the root, and with the `r~` feeding the delay line: one warning each, naming the bus
/// object on the delay line's path.
#[test]
fn send_receive_beside_a_sub_patch_delay_line() {
    let send = format!(
        "#N canvas 0 0 450 300 10;\n#X obj 10 10 phasor~ 50;\n{SUB_LINE}#X obj 10 70 s~ a;\n\
         #X obj 10 100 r~ a;\n#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n"
    );
    let w = assumed(&send);
    assert!(
        w.starts_with("delwrite~ (node 1048577): this delay line")
            && w.contains("object `s~` (node 2), whose"),
        "{}",
        w
    );
    let recv = format!(
        "#N canvas 0 0 450 300 10;\n#X obj 10 10 phasor~ 50;\n#X obj 10 40 s~ a;\n#X obj 10 70 r~ a;\n{SUB_LINE}\
         #X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n"
    );
    let w = assumed(&recv);
    assert!(w.contains("object `r~` (node 2), whose"), "{}", w);
}

/// quadsine's shape: a sub-patch delay line beside a throw~ and a catch~ that share no signal path with it compiles in
/// every mode with no warning (their order cannot change a value), and renders as the patch without them.
#[test]
fn unconnected_bus_beside_a_sub_patch_delay_line_is_not_warned() {
    use pdlang_control::control::warn;
    let with = format!(
        "#N canvas 0 0 450 300 10;\n#X obj 10 10 phasor~ 50;\n{SUB_LINE}#X obj 10 130 dac~;\n\
         #X obj 10 70 throw~ t;\n#X obj 10 100 catch~ t;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
    );
    for mode in [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang] {
        let (r, ws) = warn::collect(|| build(&loaded(&with, mode)));
        assert_eq!(r, Ok(()), "{:?}", mode);
        assert!(
            ws.iter().all(|w| w.name != warn::UNPROVEN_SIGNAL_ORDER),
            "{:?}: {:?}",
            mode,
            ws
        );
    }
}

/// hvcc mode: a signal table writer fed by a sub-patch delay read builds, unwarned (a `tabwrite~` touches only its
/// table: `lower/delay/tabdel_hv_tests.rs`; the renders against hvcc: the p359 rows of `tests/cases/tabsighv.mk`).
#[test]
fn table_writer_beside_a_sub_patch_delay_line_builds_in_hvcc_mode() {
    let t = format!(
        "#N canvas 0 0 450 300 10;\n#X obj 10 10 phasor~ 50;\n{SUB_LINE}#X obj 10 70 tabwrite~ tb;\n\
         #X obj 10 100 table tb 64;\n#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 1 0 4 0;\n"
    );
    use pdlang_control::control::warn;
    let (r, ws) = warn::collect(|| build(&loaded(&t, CompatMode::Hvcc)));
    assert_eq!(r, Ok(()));
    assert!(
        ws.iter().all(|w| w.name != warn::UNPROVEN_SIGNAL_ORDER),
        "{:?}",
        ws
    );
}

/// The same patch in the pd modes: they build it in Pd's order (renders: `lower/delay/tabwrite_order_tests.rs`).
#[test]
fn table_writer_beside_a_sub_patch_delay_line_builds_in_the_pd_modes() {
    let t = format!(
        "#N canvas 0 0 450 300 10;\n#X obj 10 10 phasor~ 50;\n{SUB_LINE}#X obj 10 70 tabwrite~ tb;\n\
         #X obj 10 100 table tb 64;\n#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 1 0 4 0;\n"
    );
    for mode in PD_MODES {
        if let Err(e) = build(&loaded(&t, mode)) {
            panic!("{:?}: {}", mode, e);
        }
    }
}

/// grindy-lich's shape: connected signal sends of two names inside one sub-patch. hvcc mode compiles it in hvcc's
/// remap order as modelled (the names in the order they first appear) and names that order in its warning.
#[test]
fn sends_of_two_names_inside_a_sub_patch() {
    let t = "#N canvas 0 0 450 300 10;\n#N canvas 0 0 450 300 sends 0;\n#X obj 10 10 osc~ 220;\n#X obj 10 40 s~ a;\n\
             #X obj 100 10 phasor~ 330;\n#X obj 100 40 s~ b;\n#X obj 10 70 r~ a;\n#X obj 100 70 r~ b;\n\
             #X obj 10 100 +~;\n#X obj 10 130 outlet~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 4 0 6 0;\n\
             #X connect 5 0 6 1;\n#X connect 6 0 7 0;\n#X restore 10 10 pd sends;\n#X obj 10 40 dac~;\n\
             #X connect 0 0 1 0;\n";
    assert_eq!(
        assumed(t),
        "s~ (node 1048577): a sub-patch holds connected signal sends of 2 names, whose order in hvcc's schedule is \
         not proven; pdlang assumes hvcc writes them in the order their names first appear (`a` (node 1048577), \
         then `b` (node 1048579)), so a signal receive's value may differ from hvcc's by one block"
    );
}

/// An `s~` at the root, its `r~` inside a sub-patch: hvcc mode builds it too, in hvcc's order across graphs (the root
/// `s~`'s var write runs before the `dac~` that places the sub-patch, so the read is the current sample).
#[test]
fn root_send_into_a_sub_patch_receive() {
    let t = "#N canvas 0 0 450 300 10;\n#X obj 10 10 osc~ 220;\n#X obj 10 40 s~ x;\n#N canvas 0 0 450 300 rcv 0;\n\
             #X obj 10 10 r~ x;\n#X obj 10 40 outlet~;\n#X connect 0 0 1 0;\n#X restore 10 70 pd rcv;\n\
             #X obj 10 100 dac~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n";
    everywhere(t);
    let plan = SendRecvPlan::build(&loaded(t, CompatMode::Hvcc)).expect("plans");
    assert_eq!(
        plan.reads
            .get(&NodeId::new(pdlang_front::pdparse::SUB_BASE)),
        Some(&ReadKind::Alias(NodeId::new(1)))
    );
}

/// lfo-lich's shape: two run-time-queue `snapshot~`s inside a sub-patch, banged by a metro, sent out through `s`.
/// hvcc mode compiles them in plan order (the `s` leaves are not classified by the hvcc order model) and names the
/// order it assumed in its warning.
#[test]
fn two_queue_snapshots_inside_a_sub_patch() {
    let t = "#N canvas 0 0 450 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro 50;\n#X obj 10 70 s tick;\n\
             #N canvas 0 0 450 300 lfo 0;\n#X obj 10 10 r tick;\n#X obj 100 10 osc~ 3;\n#X obj 200 10 phasor~ 2;\n\
             #X obj 100 40 snapshot~;\n#X obj 200 40 snapshot~;\n#X obj 100 70 s va;\n#X obj 200 70 s vb;\n\
             #X obj 10 100 outlet~;\n#X connect 0 0 3 0;\n#X connect 0 0 4 0;\n#X connect 1 0 3 0;\n\
             #X connect 2 0 4 0;\n#X connect 3 0 5 0;\n#X connect 4 0 6 0;\n#X connect 1 0 7 0;\n\
             #X restore 10 100 pd lfo;\n#X obj 100 130 r va;\n#X obj 100 160 print A;\n#X obj 200 130 r vb;\n\
             #X obj 200 160 print B;\n#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X connect 4 0 5 0;\n#X connect 6 0 7 0;\n#X connect 3 0 8 0;\n";
    let w = assumed(t);
    assert!(
        w.starts_with(
            "control: `snapshot~` (node 1048579): hvcc's order of the `snapshot~`s (nodes 1048579 and 1048580) in \
             a patch with sub-patches is not proven ("
        ),
        "{}",
        w
    );
    assert!(
        w.ends_with(
            "); pdlang assumes node 1048579 samples before node 1048580, so their values may differ from hvcc's by \
             one block"
        ),
        "{}",
        w
    );
}

/// A `catch~` inside a sub-patch (no delay line), its `throw~` at the root: built in every mode, hvcc mode in hvcc's
/// order across graphs (as for `r~` above).
#[test]
fn catch_inside_a_sub_patch() {
    let t = "#N canvas 0 0 450 300 10;\n#X obj 10 10 osc~ 220;\n#X obj 10 40 throw~ t;\n#N canvas 0 0 450 300 c 0;\n\
             #X obj 10 10 catch~ t;\n#X obj 10 40 *~ 0.5;\n#X obj 10 70 outlet~;\n#X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n#X restore 10 70 pd c;\n#X obj 10 100 dac~;\n#X connect 0 0 1 0;\n\
             #X connect 2 0 3 0;\n";
    everywhere(t);
    let plan = SendRecvPlan::build(&loaded(t, CompatMode::Hvcc)).expect("plans");
    assert_eq!(
        plan.reads
            .get(&NodeId::new(pdlang_front::pdparse::SUB_BASE)),
        Some(&ReadKind::Alias(NodeId::new(1)))
    );
}

/// A `tabosc4~` inside a sub-patch beside a `tabwrite~`: the pd modes refuse with Pd's order not modelled.
#[test]
fn table_oscillator_inside_a_sub_patch_beside_a_table_writer_stays_refused() {
    let t = "#N canvas 0 0 450 300 10;\n#X obj 10 10 table tb 64;\n#X obj 10 40 osc~ 3;\n#X obj 10 70 tabwrite~ tb;\n\
             #N canvas 0 0 450 300 o 0;\n#X obj 10 10 sig~ 330;\n#X obj 10 40 tabosc4~ tb;\n#X obj 10 70 outlet~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X restore 10 100 pd o;\n#X obj 10 130 dac~;\n\
             #X connect 1 0 2 0;\n#X connect 3 0 4 0;\n";
    for mode in PD_MODES {
        let e = build(&loaded(t, mode)).expect_err("refused");
        assert!(
            e.text().contains(
                "control: `tabosc4~` (node 1048577): inside a signal sub-patch, under -fcompat=libpd or pdlang: its \
                 place in Pd's DSP sort against the patch's signal table writers (`tabwrite~` / `tabsend~`) is not \
                 modelled for this class"
            ),
            "{:?}: {}",
            mode,
            e
        );
    }
}

/// A sub-patch box (root node 0) whose `phasor~` leaves by the outlet at x `xp`, its `sig~ 1` by the one at x `xs`
/// (the phasor~'s outlet~ first in the file); box outlet 0 into `delwrite~ d` (node 1), outlet 1 into the delay of
/// `vd~ d` (node 2).
fn two_outlets(xp: u32, xs: u32) -> String {
    format!(
        "#N canvas 0 0 450 300 10;\n#N canvas 0 0 450 300 two 0;\n#X obj 10 10 phasor~ 50;\n#X obj 100 10 sig~ 1;\n\
         #X obj {xp} 100 outlet~;\n#X obj {xs} 100 outlet~;\n#X connect 0 0 2 0;\n#X connect 1 0 3 0;\n\
         #X restore 10 10 pd two;\n#X obj 10 40 delwrite~ d 100;\n#X obj 10 70 vd~ d;\n#X obj 10 100 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 0 1 2 0;\n#X connect 2 0 3 0;\n"
    )
}

/// Pd's sort walks a box's outlets in outlet order: the writer on outlet 0 runs before the `vd~` on outlet 1.
#[test]
fn box_outlets_are_walked_in_outlet_order() {
    for mode in PD_MODES {
        let p = loaded(&two_outlets(10, 100), mode);
        assert_eq!(
            p.outlet_ranks.values().copied().collect::<Vec<_>>(),
            vec![OutletIdx::new(0), OutletIdx::new(1)],
            "{:?}",
            mode
        );
        assert_eq!(
            crate::lower::delay::pd_writer_first(&p, NodeId::new(1), NodeId::new(2)),
            Ok(true),
            "{:?}",
            mode
        );
        assert!(build(&p).is_ok(), "{:?}", mode);
    }
}

/// The outlet number is the x rank of the `outlet~` box, not its file position; at one x Pd numbers the one later in
/// the file first (`canvas_resortoutlets`), hvcc mode keeps file order.
#[test]
fn box_outlet_ranks_follow_x_and_pd_ties() {
    for mode in PD_MODES {
        // the phasor~'s outlet~ (node 1048578) at x 100: outlet 1, the reader's input, so the writer runs second
        let p = loaded(&two_outlets(100, 10), mode);
        assert_eq!(
            p.outlet_ranks.get(&NodeId::new(1048578)),
            Some(&OutletIdx::new(1)),
            "{:?}",
            mode
        );
        assert_eq!(
            p.outlet_ranks.get(&NodeId::new(1048579)),
            Some(&OutletIdx::new(0)),
            "{:?}",
            mode
        );
        // a tie at x 50: the later `outlet~` (node 1048579) is outlet 0
        let p = loaded(&two_outlets(50, 50), mode);
        assert_eq!(
            p.outlet_ranks.get(&NodeId::new(1048579)),
            Some(&OutletIdx::new(0)),
            "{:?}",
            mode
        );
        assert_eq!(
            p.outlet_ranks.get(&NodeId::new(1048578)),
            Some(&OutletIdx::new(1)),
            "{:?}",
            mode
        );
    }
    let p = loaded(&two_outlets(50, 50), CompatMode::Hvcc);
    assert_eq!(
        p.outlet_ranks.get(&NodeId::new(1048578)),
        Some(&OutletIdx::new(0))
    );
    assert_eq!(
        p.outlet_ranks.get(&NodeId::new(1048579)),
        Some(&OutletIdx::new(1))
    );
}

/// A box inside a box: the inner box's outlets carry their ranks through the outer flattening, and the nested DSP
/// order (`pd_dsp_order`) is modelled for a box with two connected signal outlets.
#[test]
fn nested_box_outlet_ranks() {
    let t = "#N canvas 0 0 450 300 10;\n#N canvas 0 0 450 300 outer 0;\n#N canvas 0 0 450 300 inner 0;\n\
             #X obj 10 10 phasor~ 50;\n#X obj 100 10 sig~ 1;\n#X obj 10 100 outlet~;\n#X obj 100 100 outlet~;\n\
             #X connect 0 0 2 0;\n#X connect 1 0 3 0;\n#X restore 10 10 pd inner;\n#X obj 10 100 outlet~;\n\
             #X obj 100 100 outlet~;\n#X connect 0 0 2 0;\n#X connect 0 1 1 0;\n#X restore 10 10 pd outer;\n\
             #X obj 10 40 delwrite~ d 100;\n#X obj 10 70 vd~ d;\n#X obj 10 100 dac~;\n#X connect 0 0 2 0;\n\
             #X connect 0 1 1 0;\n#X connect 2 0 3 0;\n";
    for mode in PD_MODES {
        let p = loaded(t, mode);
        assert_eq!(p.outlet_ranks.len(), 4, "{:?}: {:?}", mode, p.outlet_ranks);
        // the outer box's outlet 0 (the inner sig~) is the vd~ delay: the reader is scheduled first
        assert_eq!(
            crate::lower::delay::pd_writer_first(&p, NodeId::new(1), NodeId::new(2)),
            Ok(false),
            "{:?}",
            mode
        );
        assert!(
            crate::lower::delay::pd_dsp_order(&p).is_some(),
            "{:?}",
            mode
        );
        assert!(build(&p).is_ok(), "{:?}", mode);
    }
}

/// FmDronePoly's shape: the control desugaring's `sig~` in front of a sub-patch binop's message-fed signal inlet takes
/// an index in the LAST sub-canvas's range; the DSP-order models place it beside its binop, so the last box does not
/// look like a box of 7 connected outlets (5040 orders, refused before).
#[test]
fn desugared_vars_of_sub_patch_binops_stay_in_their_canvas() {
    let voice = "#N canvas 0 0 450 300 voice 0;\n#X obj 10 10 osc~ 3;\n#X obj 10 40 +~;\n#X obj 10 70 *~;\n\
                 #X obj 10 100 outlet~;\n#X obj 100 10 r g;\n#X obj 200 10 r f;\n#X connect 0 0 1 0;\n\
                 #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 4 0 1 1;\n#X connect 5 0 2 1;\n";
    let mut t = String::from("#N canvas 0 0 450 300 10;\n");
    for k in 0..4 {
        t.push_str(voice);
        t.push_str(&format!("#X restore {} 10 pd voice;\n", 10 + 60 * k));
    }
    t.push_str(
        "#X obj 10 40 delwrite~ d 100;\n#X obj 10 70 sig~ 1;\n#X obj 10 100 vd~ d;\n#X obj 10 130 dac~;\n\
         #X connect 0 0 4 0;\n#X connect 1 0 4 0;\n#X connect 2 0 4 0;\n#X connect 3 0 4 0;\n#X connect 5 0 6 0;\n\
         #X connect 6 0 7 0;\n",
    );
    for mode in PD_MODES {
        let p = loaded(&t, mode);
        if let Err(e) = build(&p) {
            panic!("{:?}: {}", mode, e);
        }
    }
}
