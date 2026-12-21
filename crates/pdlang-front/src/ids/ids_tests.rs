//! Unit tests of `ids.rs`: the index types print, order and convert as the bare number does.

use super::*;
use crate::pdparse::{parse_patch, MAX_CANVASES};

/// Indices around the canvas stride (`SUB_BASE` = 2^20), the 32-bit sign bit and the largest index.
const INDICES: [usize; 8] = [
    0,
    1,
    9,
    SUB_BASE - 1,
    SUB_BASE,
    SUB_BASE + 3,
    1 << 31,
    u32::MAX as usize,
];

/// `Display` and `Debug` give what `usize` gives, with the formatter's width, fill and flags.
#[test]
fn printing_is_the_bare_numbers() {
    for &i in &INDICES {
        for (d, g) in [
            (NodeId::new(i).to_string(), format!("{:?}", NodeId::new(i))),
            (
                InletIdx::new(i).to_string(),
                format!("{:?}", InletIdx::new(i)),
            ),
            (
                OutletIdx::new(i).to_string(),
                format!("{:?}", OutletIdx::new(i)),
            ),
        ] {
            assert_eq!(d, i.to_string());
            assert_eq!(g, format!("{i:?}"));
        }
        let n = NodeId::new(i);
        assert_eq!(
            format!("{n:>12}|{n:<12}|{n:#x?}|{n:08?}"),
            format!("{i:>12}|{i:<12}|{i:#x?}|{i:08?}")
        );
    }
    let list = vec![NodeId::new(3), NodeId::new(SUB_BASE + 1)];
    let bare = vec![3usize, SUB_BASE + 1];
    assert_eq!(format!("{list:?}"), format!("{bare:?}"));
    assert_eq!(format!("{:?}", Some(InletIdx::new(2))), "Some(2)");
    assert_eq!(
        format!("{:?}", (OutletIdx::new(1), NodeId::new(4))),
        "(1, 4)"
    );
}

/// `Ord` and `Eq` are the number's: a sort or a `BTreeMap` keyed by an index keeps the order it has with `usize`.
#[test]
fn order_is_the_numbers() {
    for &a in &INDICES {
        for &b in &INDICES {
            assert_eq!(NodeId::new(a).cmp(&NodeId::new(b)), a.cmp(&b), "{a} {b}");
            assert_eq!(
                InletIdx::new(a).cmp(&InletIdx::new(b)),
                a.cmp(&b),
                "{a} {b}"
            );
            assert_eq!(
                OutletIdx::new(a).cmp(&OutletIdx::new(b)),
                a.cmp(&b),
                "{a} {b}"
            );
            assert_eq!(NodeId::new(a) == NodeId::new(b), a == b);
        }
    }
    let mut ids: Vec<NodeId> = INDICES.iter().rev().map(|&i| NodeId::new(i)).collect();
    ids.sort();
    assert_eq!(
        ids.iter().map(|n| n.index()).collect::<Vec<_>>(),
        INDICES.to_vec()
    );
    let m: std::collections::BTreeMap<NodeId, ()> = ids.iter().map(|&n| (n, ())).collect();
    assert_eq!(
        m.keys().map(|n| n.index()).collect::<Vec<_>>(),
        INDICES.to_vec()
    );
}

/// `new` / `index` and the bridge pair `from_untyped` / `untyped` give the number back.
#[test]
fn conversions_round_trip() {
    for &i in &INDICES {
        assert_eq!(NodeId::new(i).index(), i);
        assert_eq!(NodeId::from_untyped(i).untyped(), i);
        assert_eq!(NodeId::from_untyped(i), NodeId::new(i));
        assert_eq!(InletIdx::from_untyped(i).untyped(), i);
        assert_eq!(OutletIdx::from_untyped(i).untyped(), i);
    }
    assert_eq!(std::mem::size_of::<NodeId>(), 4);
    assert_eq!(std::mem::size_of::<Option<(NodeId, OutletIdx)>>(), 12);
}

/// `from_u32`, the constant constructor, is `new` of the same number, up to the largest index.
#[test]
fn the_constant_constructor_is_new() {
    const FIFTH: InletIdx = InletIdx::from_u32(5);
    assert_eq!(FIFTH, InletIdx::new(5));
    for &i in &INDICES {
        let u = u32::try_from(i).expect("every listed index fits 32 bits");
        assert_eq!(NodeId::from_u32(u), NodeId::new(i));
        assert_eq!(InletIdx::from_u32(u).index(), i);
        assert_eq!(OutletIdx::from_u32(u), OutletIdx::new(i));
    }
}

/// `in_canvas`, `canvas` and `ordinal` round trip for every ordinal below `SUB_BASE`, on every canvas a patch may have.
#[test]
fn canvas_and_ordinal_round_trip() {
    for canvas in [0, 1, 2, 17, MAX_CANVASES - 1, MAX_CANVASES] {
        for ordinal in [0, 1, 5, SUB_BASE - 1] {
            let n = NodeId::in_canvas(canvas, ordinal);
            assert_eq!(n.index(), canvas * SUB_BASE + ordinal);
            assert_eq!(
                (n.canvas(), n.ordinal()),
                (canvas, ordinal),
                "{canvas} {ordinal}"
            );
        }
    }
    for &i in &INDICES {
        let n = NodeId::new(i);
        assert_eq!(NodeId::in_canvas(n.canvas(), n.ordinal()), n);
        assert_eq!((n.canvas(), n.ordinal()), (i / SUB_BASE, i % SUB_BASE));
    }
}

/// `succ` is the next number; `next_id` is one past the largest node index, 1 for a patch with no node.
#[test]
fn fresh_indices() {
    assert_eq!(NodeId::new(0).succ(), NodeId::new(1));
    assert_eq!(NodeId::new(SUB_BASE - 1).succ(), NodeId::new(SUB_BASE));
    let empty = parse_patch("#N canvas 0 0 100 100 10;\n").expect("parses");
    assert!(empty.nodes.is_empty());
    assert_eq!(empty.next_id(), NodeId::new(1));
    let mut p = parse_patch("#N canvas 0 0 100 100 10;\n#X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n")
        .expect("parses");
    let max = p.nodes.iter().map(|n| n.index.index()).max().unwrap();
    assert_eq!(p.next_id(), NodeId::new(max + 1));
    p.nodes[0].index = NodeId::new(SUB_BASE + 7);
    assert_eq!(p.next_id(), NodeId::new(SUB_BASE + 8));
}

/// An index past 32 bits is refused, never wrapped onto another index.
#[cfg(target_pointer_width = "64")]
#[test]
#[should_panic(expected = "node index 4294967296 does not fit a NodeId")]
fn a_node_index_past_32_bits_is_refused() {
    NodeId::new(1 << 32);
}

#[cfg(target_pointer_width = "64")]
#[test]
#[should_panic(expected = "does not fit a NodeId")]
fn a_canvas_past_the_last_is_refused() {
    NodeId::in_canvas(MAX_CANVASES + 1, 0);
}

#[cfg(target_pointer_width = "64")]
#[test]
#[should_panic(expected = "inlet index 4294967296 does not fit an InletIdx")]
fn an_inlet_index_past_32_bits_is_refused() {
    InletIdx::new(1 << 32);
}

#[cfg(target_pointer_width = "64")]
#[test]
#[should_panic(expected = "outlet index 4294967296 does not fit an OutletIdx")]
fn an_outlet_index_past_32_bits_is_refused() {
    OutletIdx::from_untyped(1 << 32);
}
