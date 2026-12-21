//! The window unit in front of a `tabsend~` of a canvas below one tick (`unit/subtab.rs`): where the rewrite puts it and
//! what it carries. The renders against libpd are the rows of `tests/cases/tabxblk.mk`.
use super::super::nest::lag_inlets;
use super::{carry, tail_n, tail_points, windowed, SUB_TAB};
use pdlang_front::ids::NodeId;
use pdlang_front::pdparse::{CompatMode, SUB_BASE};

fn parsed(text: &str, mode: CompatMode) -> pdlang_front::pdparse::Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

/// `osc~ 440` into a `[pd s]` holding `inlet~ -> tabsend~ ts` and `block` (a `block~` box's text), a root
/// `tabreceive~ ts` to `dac~`, table `ts` of `points` points (`fill` its saved points, if any).
fn sender_below(block: &str, points: usize, fill: Option<f32>) -> String {
    let saved = match fill {
        Some(v) => format!(
            "#A 0{};\n",
            std::iter::repeat_n(format!(" {}", v), points).collect::<String>()
        ),
        None => String::new(),
    };
    format!(
        "#N canvas 0 0 450 300 12;\n#N canvas 0 0 450 300 (subpatch) 0;\n#X array ts {} float {};\n{}\
         #X coords 0 1 {} -1 200 140 1 0 0;\n#X restore 20 20 graph;\n#X obj 10 50 osc~ 440;\n\
         #N canvas 0 0 450 300 s 0;\n#X obj 10 10 inlet~;\n#X obj 10 40 tabsend~ ts;\n#X obj 10 70 {};\n\
         #X connect 0 0 1 0;\n#X restore 10 80 pd s;\n#X obj 10 110 tabreceive~ ts;\n#X obj 10 140 dac~;\n\
         #X connect 1 0 2 0;\n#X connect 3 0 4 0;\n",
        points,
        if fill.is_some() { 1 } else { 0 },
        saved,
        points,
        block
    )
}

#[test]
fn a_sender_below_one_tick_reads_its_input_through_the_window() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let p = parsed(&sender_below("block~ 32", 32, None), mode);
        let q = lag_inlets(&carry(&p)).expect("the sender is windowed");
        let s = q
            .nodes
            .iter()
            .find(|n| n.name == "tabsend~")
            .expect("the sender");
        let u = q
            .nodes
            .iter()
            .find(|n| n.name == SUB_TAB)
            .expect("the window");
        assert_eq!(
            u.index.untyped() / SUB_BASE,
            s.index.untyped() / SUB_BASE,
            "{:?}",
            mode
        );
        assert!(p.node(u.index).is_none(), "a fresh ordinal: {:?}", mode);
        assert_eq!(tail_n(u), 32);
        assert!(tail_points(u).is_empty());
        let into = |d: usize| -> Vec<usize> {
            q.edges
                .iter()
                .filter(|e| e.dst_node == NodeId::from_untyped(d))
                .map(|e| e.src_node.untyped())
                .collect()
        };
        assert_eq!(
            into(s.index.untyped()),
            vec![u.index.untyped()],
            "{:?}",
            mode
        );
        let inlet = p
            .edges
            .iter()
            .find(|e| e.dst_node == s.index)
            .map(|e| e.src_node.untyped());
        assert_eq!(
            into(u.index.untyped()),
            inlet.into_iter().collect::<Vec<_>>(),
            "{:?}",
            mode
        );
        // The carrier keeps the connections' places: the rename touches no edge.
        assert_eq!(carry(&p).edges, q.edges, "{:?}", mode);
        assert!(
            !windowed(&p, s.index.untyped())
                && windowed(&carry(&p), s.index.untyped())
                && windowed(&q, s.index.untyped())
        );
    }
}

#[test]
fn the_window_carries_the_table_points_past_the_block() {
    let p = parsed(
        &sender_below("block~ 16", 128, Some(0.25)),
        CompatMode::Libpd,
    );
    let q = lag_inlets(&carry(&p)).expect("the sender is windowed");
    let u = q
        .nodes
        .iter()
        .find(|n| n.name == SUB_TAB)
        .expect("the window");
    assert_eq!(tail_n(u), 16);
    assert_eq!(tail_points(u), vec![0.25; 48]);
}

#[test]
fn hvcc_mode_and_a_block_of_64_are_not_windowed() {
    let p = parsed(&sender_below("block~ 32", 32, None), CompatMode::Hvcc);
    assert!(lag_inlets(&carry(&p)).is_none());
    for block in ["block~ 64", "switch~"] {
        let p = parsed(&sender_below(block, 32, None), CompatMode::Libpd);
        assert!(
            lag_inlets(&carry(&p)).is_none_or(|q| q.nodes.iter().all(|n| n.name != SUB_TAB)),
            "{}",
            block
        );
    }
}
