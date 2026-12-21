//! The chains that never send on a headless device and the display chains ([`neverfire::never_fires`], run by
//! [`desugar_gui`]): libpd / pdlang mode drop one that holds a box pdlang refuses, with one `never-fires` /
//! `display-chain` warning per chain; a chain with a live source, a box with a live input as well and every chain of a
//! patch that compiles stay as they were; hvcc mode is untouched. The rows vs libpd: the compliance suite's p312
//! rows (`tests/cases/vanobj.mk`, `tests/patches/vanobj/p312*`).

use super::*;
use crate::control::{check_lowered_classes, warn, ControlPlan};
use crate::pdparse::CompatMode;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// The audible part every patch here starts with: `osc~ 440` (node 0) -> `*~ 0.1` (node 1) -> both `dac~` (node 2)
/// channels.
const TONE: &str = "#X obj 20 20 osc~ 440;\n#X obj 20 50 *~ 0.1;\n#X obj 20 80 dac~;\n";
const TONE_EDGES: &str = "#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n";

fn pp(boxes: &str, edges: &str, mode: CompatMode) -> Patch {
    let text = format!(
        "#N canvas 0 0 450 300 12;\n{}{}{}{}",
        TONE, boxes, TONE_EDGES, edges
    );
    let mut p = crate::pdtree::parse_patch_file("t.pd", &text).expect("parses");
    p.compat = mode;
    p
}

/// `desugar_gui` of the patch, with the warnings it raised.
fn desugar(boxes: &str, edges: &str, mode: CompatMode) -> (Patch, Vec<Warning>) {
    let p = pp(boxes, edges, mode);
    warn::collect(|| desugar_gui(&p))
}

/// The `never-fires` / `display-chain` warnings of `w` as (name, node, text).
fn chain_warnings(w: &[Warning]) -> Vec<(&'static str, Option<usize>, String)> {
    w.iter()
        .filter(|w| w.name == warn::NEVER_FIRES || w.name == warn::DISPLAY_CHAIN)
        .map(|w| (w.name, w.node.map(|n| n.untyped()), w.text.clone()))
        .collect()
}

fn is_comment(d: &Patch, i: usize) -> bool {
    d.node(NodeId::from_untyped(i))
        .is_some_and(|n| n.kind == NodeKind::Placeholder && n.name == "text")
}

/// No connection touches node `i`.
fn unwired(d: &Patch, i: usize) -> bool {
    !d.edges
        .iter()
        .any(|e| e.src_node == NodeId::from_untyped(i) || e.dst_node == NodeId::from_untyped(i))
}

/// The tone's connections are all there.
fn tone_kept(d: &Patch) {
    for (s, so, t, ti) in [(0, 0, 1, 0), (1, 0, 2, 0), (1, 0, 2, 1)] {
        assert!(
            d.edges
                .iter()
                .any(|e| (e.src_node, e.src_outlet, e.dst_node, e.dst_inlet)
                    == (
                        NodeId::from_untyped(s),
                        OutletIdx::new(so),
                        NodeId::from_untyped(t),
                        InletIdx::new(ti)
                    )),
            "{:?}",
            d.edges
        );
    }
}

/// The patch compiles past the class check and the control schedule.
fn lowers(d: &Patch) {
    check_lowered_classes(d).expect("every class is lowered");
    ControlPlan::build(d).expect("the control plan builds");
}

const HSL0: &str =
    "#X obj 20 110 hsl 128 15 0 127 0 0 empty empty empty 0 -9 0 10 #fcfcfc #000000 #000000 0 1;\n";
const HSL1: &str =
    "#X obj 20 110 hsl 128 15 0 127 0 1 empty empty empty 0 -9 0 10 #fcfcfc #000000 #000000 6350 1;\n";

/// `hsl` (no names, init 0) -> `int` -> `floatatom` -> `makefilename` -> `listbox`: the five boxes are one chain that
/// never sends, dropped with one warning at the `hsl`.
#[test]
fn an_unfed_gui_chain_into_a_listbox_is_dropped_with_one_warning() {
    let boxes = format!(
        "{}#X obj 20 140 int;\n#X floatatom 20 170 5 0 0 0 - - - 0;\n#X listbox 20 200 20 0 0 0 - - - 0;\n\
         #X obj 20 230 makefilename %02x;\n",
        HSL0
    );
    let edges =
        "#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 7 0;\n#X connect 7 0 6 0;\n";
    for mode in PD_MODES {
        let (d, w) = desugar(&boxes, edges, mode);
        assert_eq!(
            chain_warnings(&w),
            vec![(
                warn::NEVER_FIRES,
                Some(3),
                "control: `hsl` (node 3): a `hsl` with no receive name, no init value and nothing wired into it \
                 never sends, nor does a box fed only by boxes that never send: the chain of 5 boxes is dropped"
                    .to_string()
            )],
            "{:?}",
            mode
        );
        for i in 3..=7 {
            assert!(is_comment(&d, i) && unwired(&d, i), "{:?} node {}", mode, i);
        }
        assert_eq!(d.nodes.len(), 8, "{:?}: every node keeps its index", mode);
        tone_kept(&d);
        lowers(&d);
    }
}

/// `[245(` (nothing wired in) -> `floatatom` -> `t f f` -> `makefilename` -> `listbox`: dropped at the message box.
#[test]
fn an_unfed_message_box_chain_is_dropped_at_the_message_box() {
    let boxes = "#X msg 20 110 245;\n#X floatatom 20 140 5 0 0 0 - - - 0;\n#X obj 20 170 t f f;\n\
                 #X obj 20 200 makefilename %02x;\n#X listbox 20 230 20 0 0 0 - - - 0;\n";
    let edges =
        "#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n";
    for mode in PD_MODES {
        let (d, w) = desugar(boxes, edges, mode);
        assert_eq!(
            chain_warnings(&w),
            vec![(
                warn::NEVER_FIRES,
                Some(3),
                "control: `msg` (node 3): a message box nothing is wired into never sends, nor does a box fed only \
                 by boxes that never send: the chain of 5 boxes is dropped"
                    .to_string()
            )],
            "{:?}",
            mode
        );
        assert!((3..=7).all(|i| is_comment(&d, i)), "{:?}", mode);
        lowers(&d);
    }
}

/// `bng` (unnamed, no init) -> `openpanel` -> `[read -resize $1 tt(`: one chain at the `bng`. `openpanel` never sends
/// whatever reaches it. The unconnected `key` beside it (its `floatatom` is inert) keeps its `dropped-box` warning.
#[test]
fn openpanel_and_key_never_send() {
    let boxes = "#X obj 20 110 bng 15 250 50 0 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000;\n\
                 #X obj 20 140 openpanel;\n#X msg 20 170 read -resize \\$1 tt;\n#X obj 20 200 key;\n\
                 #X floatatom 20 230 5 0 0 0 - - - 0;\n";
    let edges = "#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 6 0 7 0;\n";
    for mode in PD_MODES {
        let (d, w) = desugar(boxes, edges, mode);
        assert_eq!(
            chain_warnings(&w),
            vec![(
                warn::NEVER_FIRES,
                Some(3),
                "control: `bng` (node 3): a `bng` with no receive name, no init value and nothing wired into it \
                 never sends, nor does a box fed only by boxes that never send: the chain of 3 boxes is dropped"
                    .to_string()
            )],
            "{:?}",
            mode
        );
        assert!(
            w.iter()
                .any(|w| w.name == warn::DROPPED_BOX && w.node == Some(NodeId::new(6))),
            "{:?}: {:?}",
            mode,
            w
        );
        assert!((3..=7).all(|i| is_comment(&d, i)), "{:?}", mode);
        lowers(&d);
    }
    // `openpanel` fed by a live `loadbang`, into a `print`: it never sends all the same.
    let boxes = "#X obj 20 110 loadbang;\n#X obj 20 140 openpanel;\n#X obj 20 170 print P;\n";
    let edges = "#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n";
    for mode in PD_MODES {
        let (d, w) = desugar(boxes, edges, mode);
        assert_eq!(
            chain_warnings(&w),
            vec![(
                warn::NEVER_FIRES,
                Some(4),
                "control: `openpanel` (node 4): `openpanel` never sends on a headless device (it waits for the GUI), \
                 nor does a box fed only by boxes that never send: the chain of 2 boxes is dropped"
                    .to_string()
            )],
            "{:?}",
            mode
        );
        assert!(
            !is_comment(&d, 3) && unwired(&d, 3),
            "{:?}: the loadbang stays",
            mode
        );
        assert!(is_comment(&d, 4) && is_comment(&d, 5), "{:?}", mode);
    }
}

/// `*~ -> env~ -> floatatom`, the `env~` only displayed: a display chain, dropped at the `env~` (the `floatatom`, fed
/// and wired to nothing, is inert already); the `*~` keeps its `dac~` connections.
#[test]
fn an_env_tilde_only_displayed_is_a_display_chain() {
    let boxes = "#X obj 20 110 env~;\n#X floatatom 20 140 5 0 0 0 - - - 0;\n";
    let edges = "#X connect 1 0 3 0;\n#X connect 3 0 4 0;\n";
    for mode in PD_MODES {
        let (d, w) = desugar(boxes, edges, mode);
        assert_eq!(
            chain_warnings(&w),
            vec![(
                warn::DISPLAY_CHAIN,
                Some(3),
                "control: `env~` (node 3): pdlang does not lower this box and its output reaches only display boxes \
                 (nothing audible, sent, written or printed): the box is dropped"
                    .to_string()
            )],
            "{:?}",
            mode
        );
        assert!(is_comment(&d, 3) && unwired(&d, 3), "{:?}", mode);
        tone_kept(&d);
        lowers(&d);
    }
    // `env~ -> makefilename -> listbox`: the chain of three.
    let boxes = "#X obj 20 110 env~;\n#X obj 20 140 makefilename %02x;\n#X listbox 20 170 20 0 0 0 - - - 0;\n";
    let edges = "#X connect 1 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n";
    for mode in PD_MODES {
        let (d, w) = desugar(boxes, edges, mode);
        let cw = chain_warnings(&w);
        assert_eq!(cw.len(), 1, "{:?}: {:?}", mode, cw);
        assert_eq!(
            (cw[0].0, cw[0].1),
            (warn::DISPLAY_CHAIN, Some(3)),
            "{:?}",
            mode
        );
        assert!(
            cw[0].2.ends_with("the chain of 3 boxes is dropped"),
            "{}",
            cw[0].2
        );
        assert!((3..=5).all(|i| is_comment(&d, i)), "{:?}", mode);
    }
}

/// In a patch the run-time queue takes (a `pipe`), the queue lowers an `env~` whose output reaches nothing: it stays,
/// as it compiles today. A `listbox` after it is refused on the queue too, so that chain is dropped.
#[test]
fn an_env_tilde_display_beside_the_queue_stays() {
    let queue = "#X obj 120 110 r tm;\n#X obj 120 140 pipe 200;\n#X obj 120 170 print P;\n";
    let edges = "#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 1 0 6 0;\n";
    for mode in PD_MODES {
        let (d, w) = desugar(&format!("{}#X obj 20 110 env~;\n", queue), edges, mode);
        assert!(chain_warnings(&w).is_empty(), "{:?}: {:?}", mode, w);
        assert_eq!(
            d.node(NodeId::new(6)).map(|n| n.name.as_str()),
            Some("env~"),
            "{:?}",
            mode
        );
        let (d, w) = desugar(
            &format!(
                "{}#X obj 20 110 env~;\n#X listbox 20 140 20 0 0 0 - - - 0;\n",
                queue
            ),
            &format!("{}#X connect 6 0 7 0;\n", edges),
            mode,
        );
        let cw = chain_warnings(&w);
        assert_eq!(cw.len(), 1, "{:?}: {:?}", mode, cw);
        assert_eq!(
            (cw[0].0, cw[0].1),
            (warn::DISPLAY_CHAIN, Some(6)),
            "{:?}",
            mode
        );
        assert!(is_comment(&d, 6) && is_comment(&d, 7), "{:?}", mode);
    }
}

/// The `display-chain` warning at `class` (node `at`) for a chain of `len` boxes.
fn display_warning(class: &str, at: usize, len: usize) -> (&'static str, Option<usize>, String) {
    let words = if len == 1 {
        "the box is".to_string()
    } else {
        format!("the chain of {} boxes is", len)
    };
    (
        warn::DISPLAY_CHAIN,
        Some(at),
        format!(
            "control: `{}` (node {}): pdlang does not lower this box and its output reaches only display boxes \
             (nothing audible, sent, written or printed): {} dropped",
            class, at, words
        ),
    )
}

/// An atom box with no send name a live box feeds, its outlet unconnected, only displays what it gets: a display
/// chain, dropped at the atom box with the boxes that feed only it. `[loadbang] -> [5( -> listbox`; through
/// `makefilename` into a `symbolatom`; `[loadbang] -> [symbol ionian( -> symbolatom`; and a `metro`-driven counter whose
/// `select` picks one of three `[symbol ...(` boxes into a `symbolatom` (the queue's patch), its `mod 3` printed.
#[test]
fn a_live_fed_display_atom_box_is_a_display_chain() {
    let counter = "#X obj 20 110 loadbang;\n#X obj 20 140 metro 100;\n#X obj 20 170 f;\n#X obj 60 170 + 1;\n\
                   #X obj 20 200 mod 3;\n#X obj 20 230 select 0 1 2;\n#X msg 20 260 symbol ionian;\n\
                   #X msg 120 260 symbol aeol;\n#X msg 220 260 symbol dorian;\n\
                   #X symbolatom 20 290 7 0 0 0 - - - 0;\n#X obj 200 230 print n;\n";
    let counter_edges = "#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 5 1;\n\
                         #X connect 5 0 7 0;\n#X connect 7 0 8 0;\n#X connect 7 0 13 0;\n#X connect 8 0 9 0;\n\
                         #X connect 8 1 10 0;\n#X connect 8 2 11 0;\n#X connect 9 0 12 0;\n#X connect 10 0 12 0;\n\
                         #X connect 11 0 12 0;\n";
    for (boxes, edges, class, at, dropped) in [
        (
            "#X obj 20 110 loadbang;\n#X msg 20 140 5;\n#X listbox 20 170 20 0 0 0 - - - 0;\n",
            "#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n",
            "listbox",
            5,
            vec![4, 5],
        ),
        (
            "#X obj 20 110 loadbang;\n#X msg 20 140 5;\n#X obj 20 170 makefilename %02x;\n\
             #X symbolatom 20 200 10 0 0 0 - - - 0;\n",
            "#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n",
            "symbolatom",
            6,
            vec![4, 5, 6],
        ),
        (
            "#X obj 20 110 loadbang;\n#X msg 20 140 symbol ionian;\n#X symbolatom 20 170 7 0 0 0 - - - 0;\n",
            "#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n",
            "symbolatom",
            5,
            vec![4, 5],
        ),
        (counter, counter_edges, "symbolatom", 12, vec![8, 9, 10, 11, 12]),
    ] {
        for mode in PD_MODES {
            let (d, w) = desugar(boxes, edges, mode);
            assert_eq!(
                chain_warnings(&w),
                vec![display_warning(class, at, dropped.len())],
                "{:?}",
                mode
            );
            assert!(
                dropped.iter().all(|&i| is_comment(&d, i) && unwired(&d, i)),
                "{:?}",
                mode
            );
            assert!(!is_comment(&d, 3), "{:?}", mode);
            tone_kept(&d);
            ControlPlan::build(&d).expect("the control plan builds");
        }
    }
    // The counter keeps its `mod 3 -> print n`.
    for mode in PD_MODES {
        let (d, _) = desugar(counter, counter_edges, mode);
        assert!(d
            .edges
            .iter()
            .any(|e| (e.src_node, e.dst_node) == (NodeId::new(7), NodeId::new(13))));
    }
}

/// An atom box a live box feeds whose output is observable is kept and lowered: one with a send name, one wired to a
/// `print`.
#[test]
fn a_live_fed_atom_box_that_sends_keeps_its_refusal() {
    for (boxes, edges, class, at) in [
        (
            "#X obj 20 110 loadbang;\n#X msg 20 140 symbol ionian;\n#X symbolatom 20 170 7 0 0 0 - - out 0;\n\
             #X obj 20 200 r out;\n#X obj 20 230 print S;\n",
            "#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 6 0 7 0;\n",
            // lowered as Pd's symbol atom box (`desugar::lower_pd_symbol_atoms`), not dropped
            "symbol",
            5,
        ),
        (
            "#X obj 20 110 loadbang;\n#X msg 20 140 5;\n#X listbox 20 170 20 0 0 0 - - - 0;\n\
             #X obj 20 200 print L;\n",
            "#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n",
            // lowered as Pd's list box (`desugar::lower_pd_list_atoms`), not dropped
            "t",
            5,
        ),
    ] {
        for mode in PD_MODES {
            let (d, w) = desugar(boxes, edges, mode);
            assert!(chain_warnings(&w).is_empty(), "{:?}: {:?}", mode, w);
            assert!(!is_comment(&d, at) && !is_comment(&d, 4), "{:?}", mode);
            assert!(
                d.node(NodeId::from_untyped(at)).is_some_and(|n| n.name == class),
                "{:?}: {:?}",
                mode,
                d.node(NodeId::from_untyped(at))
            );
        }
    }
}

/// A chain whose output reaches a `print`, a send or a signal object is no display chain: it keeps its refusal.
#[test]
fn a_chain_into_a_print_send_or_signal_keeps_its_refusal() {
    for (sink, inlet) in [("print E", 0), ("s level", 0), ("osc~", 0)] {
        let boxes = format!("#X obj 20 110 env~;\n#X obj 20 140 {};\n", sink);
        let edges = format!("#X connect 1 0 3 0;\n#X connect 3 0 4 {};\n", inlet);
        for mode in PD_MODES {
            let (d, w) = desugar(&boxes, &edges, mode);
            assert!(
                chain_warnings(&w).is_empty(),
                "{:?} {}: {:?}",
                mode,
                sink,
                w
            );
            assert_eq!(
                d.node(NodeId::new(3)).map(|n| n.name.as_str()),
                Some("env~"),
                "{:?} {}",
                mode,
                sink
            );
        }
    }
}

/// An `hsl` with its init flag set sends at load: its chain is live, so the `listbox` is kept, lowered as Pd's list
/// box.
#[test]
fn a_gui_with_init_set_is_kept() {
    let boxes = format!(
        "{}#X obj 20 140 int;\n#X listbox 20 170 20 0 0 0 - - - 0;\n#X obj 20 200 print L;\n",
        HSL1
    );
    let edges = "#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n";
    for mode in PD_MODES {
        let (d, w) = desugar(&boxes, edges, mode);
        assert!(chain_warnings(&w).is_empty(), "{:?}: {:?}", mode, w);
        assert!(
            d.node(NodeId::new(5))
                .is_some_and(crate::control::host::is_pd_listbox),
            "{:?}: {:?}",
            mode,
            d.node(NodeId::new(5))
        );
    }
    // The same `hsl` with its init flag clear: dropped.
    let boxes = format!(
        "{}#X obj 20 140 int;\n#X listbox 20 170 20 0 0 0 - - - 0;\n#X obj 20 200 print L;\n",
        HSL0
    );
    for mode in PD_MODES {
        let (d, w) = desugar(&boxes, edges, mode);
        let cw = chain_warnings(&w);
        assert_eq!(cw.len(), 1, "{:?}: {:?}", mode, cw);
        assert!(
            cw[0].2.ends_with("the chain of 4 boxes is dropped"),
            "{}",
            cw[0].2
        );
        lowers(&d);
    }
}

/// `key -> [+ 0]` never sends; `[loadbang] -> [330(` is live: the `[f]` they both feed stays, only its dead connection
/// in dropped, and drives the `osc~`.
#[test]
fn a_box_with_a_live_input_stays_and_loses_its_dead_one() {
    let boxes =
        "#X obj 20 110 key;\n#X obj 20 140 + 0;\n#X obj 120 110 loadbang;\n#X msg 120 140 330;\n\
                 #X obj 20 170 f;\n";
    let edges =
        "#X connect 3 0 4 0;\n#X connect 4 0 7 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n\
                 #X connect 7 0 0 0;\n";
    for mode in PD_MODES {
        let (d, w) = desugar(boxes, edges, mode);
        let cw = chain_warnings(&w);
        assert_eq!(
            cw,
            vec![(
                warn::NEVER_FIRES,
                Some(3),
                "control: `key` (node 3): `key` never sends on a headless device (it waits for the GUI), nor does a \
                 box fed only by boxes that never send: the chain of 2 boxes is dropped"
                    .to_string()
            )],
            "{:?}",
            mode
        );
        assert!(is_comment(&d, 3) && is_comment(&d, 4), "{:?}", mode);
        assert_eq!(
            d.node(NodeId::new(7)).map(|n| n.name.as_str()),
            Some("f"),
            "{:?}",
            mode
        );
        let into_f: Vec<usize> = d
            .edges
            .iter()
            .filter(|e| e.dst_node == NodeId::new(7))
            .map(|e| e.src_node.untyped())
            .collect();
        assert_eq!(into_f, vec![6], "{:?}", mode);
        assert!(
            d.edges
                .iter()
                .any(|e| (e.src_node, e.dst_node) == (NodeId::new(7), NodeId::new(0))),
            "{:?}",
            mode
        );
        lowers(&d);
    }
}

/// A chain that never sends but holds no refused box compiles as before, with no warning: `[440( -> osc~` frequency.
#[test]
fn a_dead_chain_that_compiles_is_left_alone() {
    let boxes = "#X msg 20 110 440;\n#X obj 20 140 t f;\n";
    let edges = "#X connect 3 0 4 0;\n#X connect 4 0 0 0;\n";
    for mode in PD_MODES {
        let p = pp(boxes, edges, mode);
        let (d, w) = warn::collect(|| desugar_gui(&p));
        assert!(chain_warnings(&w).is_empty(), "{:?}: {:?}", mode, w);
        assert_eq!(d.nodes[3..], p.nodes[3..], "{:?}", mode);
        assert_eq!(d.edges, p.edges, "{:?}", mode);
    }
}

/// Pd's `extra/output~.pd` `pd color` sub-patch (src at f009fd8d, its records verbatim), inside a canvas with the
/// tone: two chains (14 and 15 boxes) from an unnamed `hsl` each, dropped with one warning each.
const PD_COLOR: &str = "#N canvas 409 35 766 452 color 0;
#X obj 99 370 s \\$0-cnv;
#X obj 430 400 s \\$0-hsl-set;
#X obj 452 374 s \\$0-mute-set;
#X obj 102 47 hsl 162 19 0 255 0 0 empty empty empty -2 -10 0 12 #fcfcfc #000000 #000000 0 1;
#X floatatom 99 102 5 0 0 0 - - - 0;
#X obj 99 71 int;
#X msg 99 314 color \\$1 #000000 #000000;
#X obj 271 134 makefilename %02x;
#X obj 185 161 makefilename %02x;
#X obj 99 198 makefilename %02x;
#X msg 99 257 symbol #\\$1\\$2\\$3;
#X obj 99 228 pack symbol symbol symbol;
#X obj 99 127 t f f f;
#X listbox 99 286 20 0 0 0 - - - 0;
#X msg 176 91 245;
#X msg 143 76 223;
#X obj 433 63 hsl 162 19 0 255 0 0 empty empty empty -2 -10 0 12 #fcfcfc #000000 #000000 0 1;
#X floatatom 430 118 5 0 0 0 - - - 0;
#X obj 430 87 int;
#X msg 430 330 color \\$1 #000000 #000000;
#X obj 602 150 makefilename %02x;
#X obj 516 177 makefilename %02x;
#X obj 430 214 makefilename %02x;
#X msg 430 273 symbol #\\$1\\$2\\$3;
#X obj 430 244 pack symbol symbol symbol;
#X obj 430 143 t f f f;
#X listbox 430 302 20 0 0 0 - - - 0;
#X msg 507 107 245;
#X msg 474 92 223;
#X connect 3 0 5 0;
#X connect 4 0 12 0;
#X connect 5 0 4 0;
#X connect 6 0 0 0;
#X connect 7 0 11 2;
#X connect 8 0 11 1;
#X connect 9 0 11 0;
#X connect 10 0 13 0;
#X connect 11 0 10 0;
#X connect 12 0 9 0;
#X connect 12 1 8 0;
#X connect 12 2 7 0;
#X connect 13 0 6 0;
#X connect 14 0 4 0;
#X connect 15 0 4 0;
#X connect 16 0 18 0;
#X connect 17 0 25 0;
#X connect 18 0 17 0;
#X connect 19 0 2 0;
#X connect 19 0 1 0;
#X connect 20 0 24 2;
#X connect 21 0 24 1;
#X connect 22 0 24 0;
#X connect 23 0 26 0;
#X connect 24 0 23 0;
#X connect 25 0 22 0;
#X connect 25 1 21 0;
#X connect 25 2 20 0;
#X connect 26 0 19 0;
#X connect 27 0 17 0;
#X connect 28 0 17 0;
#X restore 251 113 pd color;
";

#[test]
fn output_tilde_pd_color_is_two_dropped_chains() {
    for mode in PD_MODES {
        let (d, w) = desugar(PD_COLOR, "", mode);
        // The sub-canvas's nodes are numbered from its base (the flattening's `SUB_BASE` per canvas).
        let base = d
            .nodes
            .iter()
            .filter(|n| n.index > NodeId::new(3))
            .map(|n| n.index)
            .min()
            .expect("the sub-canvas's nodes");
        let cw = chain_warnings(&w);
        assert_eq!(
            cw.iter().map(|(n, i, _)| (*n, *i)).collect::<Vec<_>>(),
            vec![
                (warn::NEVER_FIRES, Some(base.untyped() + 3)),
                (warn::NEVER_FIRES, Some(base.untyped() + 16))
            ],
            "{:?}: {:?}",
            mode,
            cw
        );
        assert!(
            cw[0].2.ends_with("the chain of 14 boxes is dropped"),
            "{}",
            cw[0].2
        );
        assert!(
            cw[1].2.ends_with("the chain of 15 boxes is dropped"),
            "{}",
            cw[1].2
        );
        for i in base.untyped()..(base.untyped() + 29) {
            assert!(is_comment(&d, i) && unwired(&d, i), "{:?} node {}", mode, i);
        }
        tone_kept(&d);
        lowers(&d);
    }
}

/// The new names are warning names (the driver's `-W<name>` / `-Wno-<name>` / `-Werror=<name>` read `warn::NAMES`),
/// and each warning here carries its name.
#[test]
fn the_new_warnings_are_named() {
    for name in [warn::NEVER_FIRES, warn::DISPLAY_CHAIN] {
        assert!(warn::is_name(name), "{}", name);
    }
    assert_eq!(warn::NEVER_FIRES, "never-fires");
    assert_eq!(warn::DISPLAY_CHAIN, "display-chain");
}

/// hvcc mode is untouched: no chain is dropped, no warning is raised, and the refusals read as they did.
#[test]
fn hvcc_mode_keeps_every_chain_and_refusal() {
    let hv = CompatMode::Hvcc;
    let cases: [(&str, &str, &str); 3] = [
        (
            "#X obj 20 110 hsl 128 15 0 127 0 0 empty empty empty 0 -9 0 10 #fcfcfc #000000 #000000 0 1;\n\
             #X obj 20 140 int;\n#X floatatom 20 170 5 0 0 0 - - - 0;\n#X listbox 20 200 20 0 0 0 - - - 0;\n\
             #X obj 20 230 makefilename %02x;\n",
            "#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 7 0;\n#X connect 7 0 6 0;\n",
            "control: `listbox` (node 6): the `#X listbox` record is not lowered by pdlang; hvcc rejects it too (\"Don't know how to parse line\")",
        ),
        (
            "#X msg 20 110 245;\n#X floatatom 20 140 5 0 0 0 - - - 0;\n#X obj 20 170 t f f;\n\
             #X obj 20 200 makefilename %02x;\n#X listbox 20 230 20 0 0 0 - - - 0;\n",
            "#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n",
            "control: `f` (node 4): value computation is not modelled by the static loadbang schedule",
        ),
        (
            "#X obj 20 110 bng 15 250 50 0 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000;\n\
             #X obj 20 140 openpanel;\n#X msg 20 170 read -resize \\$1 tt;\n",
            "#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n",
            "control: `openpanel` (node 4): is not a supported control source (loadbang, msg, t, del, bng)",
        ),
    ];
    for (boxes, edges, refusal) in cases {
        let p = pp(boxes, edges, hv);
        let (d, w) = warn::collect(|| desugar_gui(&p));
        assert!(chain_warnings(&w).is_empty(), "{:?}", w);
        let q = warn::collect(|| desugar_gui_rewrites(&p)).0;
        assert_eq!(neverfire::never_fires(&p, q.clone()), q);
        // The order the compile meets them in: the control schedule, then the class check.
        let err = match ControlPlan::build(&d) {
            Err(e) => e,
            Ok(_) => check_lowered_classes(&d).expect_err("refused"),
        };
        assert!(err.text().starts_with(refusal), "{}", err);
    }
    // The display chain too.
    let (d, w) = desugar(
        "#X obj 20 110 env~;\n#X floatatom 20 140 5 0 0 0 - - - 0;\n",
        "#X connect 1 0 3 0;\n#X connect 3 0 4 0;\n",
        hv,
    );
    assert!(chain_warnings(&w).is_empty(), "{:?}", w);
    assert_eq!(
        d.node(NodeId::new(3)).map(|n| n.name.as_str()),
        Some("env~")
    );
}

const BNG: &str =
    "#X obj 20 110 bng 15 250 50 0 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000;\n";

/// I04's recorder: an unnamed `bng` (3) bangs `tabwrite~ tt` (5), whose signal is `adc~ 1` (4), and resizes the table
/// through `samplerate~` (6) -> `* 2` (7) -> `[resize $1(` (8) -> `[s tt]` (9); `table tt` (10).
fn recorder(adc_heard: bool) -> (String, String) {
    let boxes = format!(
        "{BNG}#X obj 20 140 adc~ 1;\n#X obj 20 170 tabwrite~ tt;\n#X obj 120 140 samplerate~;\n#X obj 120 170 * 2;\n\
         #X msg 120 200 resize \\$1;\n#X obj 120 230 s tt;\n#X obj 220 110 table tt 64;\n"
    );
    let mut edges =
        "#X connect 3 0 5 0;\n#X connect 4 0 5 0;\n#X connect 3 0 6 0;\n#X connect 6 0 7 0;\n\
                     #X connect 7 0 8 0;\n#X connect 8 0 9 0;\n"
            .to_string();
    if adc_heard {
        edges += "#X connect 4 0 2 0;\n";
    }
    (boxes, edges)
}

/// A `tabwrite~` that only a never-sending `bng` starts never writes: it is dropped with the chain, with the `adc~`
/// that feeds only it and the `samplerate~` chain; the warning names it.
#[test]
fn a_tabwrite_no_message_starts_is_dropped_with_its_chain_and_its_signal_feed() {
    let (boxes, edges) = recorder(false);
    for mode in PD_MODES {
        let (d, w) = desugar(&boxes, &edges, mode);
        for i in 3..=9 {
            assert!(
                is_comment(&d, i) && unwired(&d, i),
                "{mode:?} node {i}: {:?}",
                d.node(NodeId::from_untyped(i))
            );
        }
        assert_eq!(
            d.node(NodeId::new(10)).map(|n| n.name.as_str()),
            Some("table")
        );
        tone_kept(&d);
        let cw = chain_warnings(&w);
        assert_eq!(cw.len(), 1, "{mode:?}: {cw:?}");
        let (name, node, text) = &cw[0];
        assert_eq!((*name, *node), (warn::NEVER_FIRES, Some(3)));
        assert!(
            text.contains(
                "the chain of 7 boxes (with `tabwrite~` (node 5), which no message starts: it never writes) is dropped"
            ),
            "{text}"
        );
        lowers(&d);
    }
}

/// A signal box with a live output as well stays: only the `bng` and the `tabwrite~` go, and the `adc~` keeps its
/// connection to the `dac~`.
#[test]
fn a_signal_box_heard_elsewhere_stays_beside_a_dropped_tabwrite() {
    let (boxes, edges) = recorder(true);
    for mode in PD_MODES {
        let (d, w) = desugar(&boxes, &edges, mode);
        assert_eq!(
            d.node(NodeId::new(4)).map(|n| n.name.as_str()),
            Some("adc~")
        );
        assert!(d
            .edges
            .iter()
            .any(|e| (e.src_node, e.dst_node) == (NodeId::new(4), NodeId::new(2))));
        assert!(is_comment(&d, 5) && is_comment(&d, 3), "{mode:?}");
        let cw = chain_warnings(&w);
        assert_eq!(cw.len(), 1, "{mode:?}: {cw:?}");
        assert!(
            cw[0]
                .2
                .contains("the chain of 6 boxes (with `tabwrite~` (node 5)"),
            "{}",
            cw[0].2
        );
    }
}

/// A `tabwrite~` a `loadbang` starts writes: nothing is dropped and no warning is raised.
#[test]
fn a_tabwrite_with_a_live_bang_is_kept() {
    let boxes = "#X obj 20 110 loadbang;\n#X obj 20 140 adc~ 1;\n#X obj 20 170 tabwrite~ tt;\n\
                 #X obj 220 110 table tt 64;\n";
    let edges = "#X connect 3 0 5 0;\n#X connect 4 0 5 0;\n";
    for mode in PD_MODES {
        let (d, w) = desugar(boxes, edges, mode);
        assert!(chain_warnings(&w).is_empty(), "{mode:?}: {w:?}");
        assert_eq!(
            d.node(NodeId::new(5)).map(|n| n.name.as_str()),
            Some("tabwrite~")
        );
        assert_eq!(
            d.node(NodeId::new(4)).map(|n| n.name.as_str()),
            Some("adc~")
        );
        assert_eq!(
            d.edges
                .iter()
                .filter(|e| e.dst_node == NodeId::new(5))
                .count(),
            2
        );
    }
}

/// `samplerate~` sends only when a bang reaches it: a `samplerate~` chain fed by a never-sending `bng` into a send to a
/// table (a run-time resize the table model refuses) is dropped.
#[test]
fn a_samplerate_chain_fed_by_a_dead_box_is_dropped() {
    let boxes = format!(
        "{BNG}#X obj 120 140 samplerate~;\n#X obj 120 170 * 2;\n#X msg 120 200 resize \\$1;\n#X obj 120 230 s tt;\n\
         #X obj 220 110 table tt 64;\n"
    );
    let edges =
        "#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n";
    for mode in PD_MODES {
        let (d, w) = desugar(&boxes, edges, mode);
        for i in 3..=7 {
            assert!(is_comment(&d, i), "{mode:?} node {i}");
        }
        let cw = chain_warnings(&w);
        assert_eq!(cw.len(), 1, "{mode:?}: {cw:?}");
        assert!(
            cw[0].2.ends_with("the chain of 5 boxes is dropped"),
            "{}",
            cw[0].2
        );
        lowers(&d);
    }
}

/// hvcc mode keeps the recorder chain as it is.
#[test]
fn hvcc_mode_keeps_a_dead_tabwrite() {
    let (boxes, edges) = recorder(false);
    let p = pp(&boxes, &edges, CompatMode::Hvcc);
    let q = warn::collect(|| desugar_gui_rewrites(&p)).0;
    assert_eq!(neverfire::never_fires(&p, q.clone()), q);
}

/// A chain a message box starts keeps its table writers (the table model's refusal stands): the recorder with an
/// unwired `[bang(` in place of the `bng`, and an unwired `[; tt resize 10(`.
#[test]
fn a_chain_a_message_box_starts_keeps_its_table_writers() {
    let (boxes, edges) = recorder(false);
    let boxes = boxes.replace(BNG, "#X msg 20 110 bang;\n");
    for mode in PD_MODES {
        let (d, w) = desugar(&boxes, &edges, mode);
        assert!(chain_warnings(&w).is_empty(), "{mode:?}: {w:?}");
        assert_eq!(
            d.node(NodeId::new(5)).map(|n| n.name.as_str()),
            Some("tabwrite~")
        );
        assert_eq!(
            d.node(NodeId::new(4)).map(|n| n.name.as_str()),
            Some("adc~")
        );
        let (d, w) = desugar(
            "#X msg 20 110 \\; tt resize 10;\n#X obj 220 110 table tt 64;\n",
            "",
            mode,
        );
        assert!(chain_warnings(&w).is_empty(), "{mode:?}: {w:?}");
        assert!(!is_comment(&d, 3), "{mode:?}");
    }
}

/// `loadbang` (3) -> `clock` (4) -> `f` (5) -> `sink` (6).
fn clock_chain(clock: &str, sink: &str) -> (String, &'static str) {
    (
        format!("#X obj 20 110 loadbang;\n#X obj 20 140 {clock};\n#X obj 20 170 f;\n{sink}"),
        "#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n",
    )
}

const ATOM: &str = "#X floatatom 20 200 5 0 0 0 - - - 0;\n";

/// A clock with a sample unit (refused on every path in the pd modes) whose output reaches only an atom box is a
/// display chain: dropped, its warning at the clock naming the unit's refusal; a `timer` too. The atom box, its
/// outlet unconnected, is a comment before the pass (`desugar_gui_rewrites`), so the chain is the clock and the `f`.
#[test]
fn a_sample_unit_clock_only_displayed_is_a_display_chain() {
    let timer = (
        format!("#X obj 20 110 loadbang;\n#X obj 20 140 timer 1 samp;\n{ATOM}"),
        "#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n",
    );
    let cases = [
        (
            clock_chain("metro 100 1 samp", ATOM),
            "metro 100 1 samp",
            "the chain of 2 boxes is",
            6,
        ),
        (
            clock_chain("delay 10 2 persamp", ATOM),
            "delay 10 2 persamp",
            "the chain of 2 boxes is",
            6,
        ),
        (timer, "timer 1 samp", "the box is", 5),
    ];
    for ((boxes, edges), text, words, end) in cases {
        let class = text.split(' ').next().unwrap();
        for mode in PD_MODES {
            let (d, w) = desugar(&boxes, edges, mode);
            for i in 4..=end {
                assert!(
                    is_comment(&d, i) && unwired(&d, i),
                    "{mode:?} {text}: node {i}"
                );
            }
            assert_eq!(
                chain_warnings(&w),
                vec![(
                    warn::DISPLAY_CHAIN,
                    Some(4),
                    format!(
                        "control: `{class}` (node 4): a creation tempo / time unit other than 1 millisecond (Pd's \
                         time units, `parsetimeunits` / `clock_setunit`) is not supported in libpd / pdlang mode: \
                         `{text}`, and its output reaches only display boxes (nothing audible, sent, written or \
                         printed): {words} dropped"
                    )
                )],
                "{mode:?}"
            );
            tone_kept(&d);
            lowers(&d);
        }
    }
}

/// A sample-unit clock whose chain reaches a `print` is no display chain: it keeps its refusal. hvcc mode drops no
/// chain of such a clock.
#[test]
fn a_sample_unit_clock_into_a_print_keeps_its_refusal() {
    let (boxes, edges) = clock_chain("metro 100 1 samp", "#X obj 20 200 print X;\n");
    for mode in PD_MODES {
        let (d, w) = desugar(&boxes, edges, mode);
        assert!(chain_warnings(&w).is_empty(), "{mode:?}: {w:?}");
        assert_eq!(
            d.node(NodeId::new(4)).map(|n| n.name.as_str()),
            Some("metro")
        );
        let Err(e) = ControlPlan::build(&d) else {
            panic!("{mode:?}: accepted");
        };
        assert!(
            e.text().contains("time unit other than 1 millisecond"),
            "{mode:?}: {e}"
        );
    }
    let (boxes, edges) = clock_chain("metro 100 1 samp", ATOM);
    let (d, w) = desugar(&boxes, edges, CompatMode::Hvcc);
    assert!(chain_warnings(&w).is_empty(), "{w:?}");
    assert_eq!(
        d.node(NodeId::new(4)).map(|n| n.name.as_str()),
        Some("metro")
    );
}

/// A sample-unit `metro` / `del` (4) a never-sending box (3) starts, into `f` (5) -> `print` (6): the clock never
/// runs, so the dead chain is dropped whatever starts it (a whole `bng` record, a `bng` with no arguments, which
/// takes Pd's defaults, or a message box), its warning at the start; with a `loadbang` start the clock is live and
/// keeps its refusal.
#[test]
fn a_dead_chain_holding_a_sample_unit_clock_is_dropped() {
    let gui = "a `bng` with no receive name, no init value and nothing wired into it never sends";
    let starts = [
        (BNG, gui),
        ("#X obj 20 110 bng;\n", gui),
        (
            "#X msg 20 110 1;\n",
            "a message box nothing is wired into never sends",
        ),
    ];
    let edges = "#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n";
    for clock in ["metro 100 1 samp", "del 5 1 samp"] {
        let tail = format!("#X obj 20 140 {clock};\n#X obj 20 170 f;\n#X obj 20 200 print x;\n");
        for (start, why) in starts {
            let class = if start.contains("bng") { "bng" } else { "msg" };
            for mode in PD_MODES {
                let (d, w) = desugar(&format!("{start}{tail}"), edges, mode);
                assert_eq!(
                    chain_warnings(&w),
                    vec![(
                        warn::NEVER_FIRES,
                        Some(3),
                        format!(
                            "control: `{class}` (node 3): {why}, nor does a box fed only by boxes that never send: \
                             the chain of 4 boxes is dropped"
                        )
                    )],
                    "{mode:?} {start} {clock}"
                );
                for i in 3..=6 {
                    assert!(
                        is_comment(&d, i) && unwired(&d, i),
                        "{mode:?} {start} {clock}: node {i}"
                    );
                }
                tone_kept(&d);
                lowers(&d);
            }
        }
        for mode in PD_MODES {
            let (d, w) = desugar(&format!("#X obj 20 110 loadbang;\n{tail}"), edges, mode);
            assert!(chain_warnings(&w).is_empty(), "{mode:?} {clock}: {w:?}");
            let Err(e) = ControlPlan::build(&d) else {
                panic!("{mode:?} {clock}: accepted");
            };
            assert!(
                e.text().contains("time unit other than 1 millisecond"),
                "{mode:?} {clock}: {e}"
            );
        }
    }
}
