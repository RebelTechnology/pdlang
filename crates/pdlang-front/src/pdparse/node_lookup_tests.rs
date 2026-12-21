//! `Patch::node` finds the node a scan of `Patch::nodes` finds, for every index (one no node has included), whether
//! the list is in index order, as the parser leaves it, or out of it, as a pass that inserts, moves or drops nodes
//! leaves it.

use super::*;

/// Twelve boxes, a comment and a message among them, and the wires that make it a chain.
fn patch() -> Patch {
    let mut t = String::from("#N canvas 0 0 400 400 10;\n");
    for i in 0..12 {
        match i {
            3 => t.push_str("#X text 10 10 a comment;\n"),
            7 => t.push_str("#X msg 10 10 1;\n"),
            _ => t.push_str(&format!("#X obj 10 {} *~ {};\n", 10 * i, i)),
        }
    }
    t.push_str("#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n");
    parse_patch(&t).expect("parses")
}

fn scanned(p: &Patch, index: usize) -> Option<*const Node> {
    p.nodes
        .iter()
        .find(|n| n.index == NodeId::from_untyped(index))
        .map(|n| n as *const Node)
}

fn same_as_scan(p: &Patch, what: &str) {
    for index in 0..p.nodes.len() + 4 {
        assert_eq!(
            p.node(NodeId::from_untyped(index))
                .map(|n| n as *const Node),
            scanned(p, index),
            "{what}: node {index}"
        );
    }
    for index in [
        crate::pdparse::SUB_BASE,
        crate::pdparse::SUB_BASE + 1,
        u32::MAX as usize,
    ] {
        assert_eq!(
            p.node(NodeId::from_untyped(index))
                .map(|n| n as *const Node),
            scanned(p, index),
            "{what}: node {index}"
        );
    }
}

#[test]
fn lookup_is_the_scan_in_index_order() {
    let p = patch();
    assert!(
        p.nodes.windows(2).all(|w| w[0].index < w[1].index),
        "the parser keeps index order"
    );
    same_as_scan(&p, "parsed");
}

#[test]
fn lookup_is_the_scan_out_of_index_order() {
    let mut p = patch();
    p.nodes.reverse();
    same_as_scan(&p, "reversed");
    let mut p = patch();
    p.nodes.rotate_left(5);
    same_as_scan(&p, "rotated");
    let mut p = patch();
    let moved = p.nodes.remove(2);
    p.nodes.push(moved);
    same_as_scan(&p, "one node moved to the end");
    let mut p = patch();
    p.nodes.swap(0, 11);
    same_as_scan(&p, "two nodes swapped");
}

#[test]
fn lookup_is_the_scan_with_gaps_and_added_nodes() {
    let mut p = patch();
    p.nodes.retain(|n| n.index.untyped() % 3 != 1);
    same_as_scan(&p, "every third node dropped");
    let mut extra = p.nodes[0].clone();
    extra.index = NodeId::from_untyped(crate::pdparse::SUB_BASE + 4);
    p.nodes.insert(1, extra);
    same_as_scan(&p, "a sub-patch node inserted out of order");
    let mut p = patch();
    let mut tail = p.nodes[0].clone();
    tail.index = NodeId::new(40);
    p.nodes.push(tail);
    same_as_scan(&p, "a node appended past a gap");
}
