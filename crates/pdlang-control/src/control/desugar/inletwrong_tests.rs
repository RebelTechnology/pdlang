//! A message a filter's float inlet has no method for (`[set 3(` into `hip~`'s cutoff), sent through `[s NAME]` /
//! `[r NAME]` in libpd / pdlang mode ([`pd_filter_inlet_wrong`], [`receive_inlet_wrong_selector`]): the receive's
//! edge into the inlet takes the hidden `[t b] -> [inlet: expected 'float' but got 'set'( -> [print error]` post in
//! its place, as for a box wired in. A receive that another sender reaches (a float, another selector, a box naming
//! the receive), and hvcc mode, keep the edge. The rows vs libpd: the compliance suite's `tests/cases/rgsetr.mk`.

use super::*;
use crate::pdparse::CompatMode;
use pdlang_front::ids::NodeId;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn parse(text: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

/// `[osc~ 330]` (node 0) -> `<filter>` (1) -> `[dac~]` (2); `[r hx]` (3) -> `<filter>` inlet `inlet`, then
/// `[r hx]` -> `[print got]` (4); `senders` (boxes from node 5, each wired into its own `[s hx]` after it) and
/// `extra` (more boxes after those).
fn patch(filter: &str, inlet: InletIdx, senders: &[&str], extra: &str, mode: CompatMode) -> Patch {
    let mut boxes = String::new();
    let mut wires = String::new();
    for (k, s) in senders.iter().enumerate() {
        let b = 5 + 2 * k;
        boxes.push_str(&format!("#X msg 0 0 {s};\n#X obj 0 0 s hx;\n"));
        wires.push_str(&format!("#X connect {b} 0 {} 0;\n", b + 1));
    }
    parse(
        &format!(
            "#N canvas 0 0 400 300 10;\n#X obj 0 0 osc~ 330;\n#X obj 0 0 {filter};\n#X obj 0 0 dac~;\n\
             #X obj 0 0 r hx;\n#X obj 0 0 print got;\n{boxes}{extra}#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X connect 3 0 1 {inlet};\n#X connect 3 0 4 0;\n{wires}"
        ),
        mode,
    )
}

/// The node `[t b]` the receive (node 3) feeds through the patch's first edge out of it, when that `[t b]` feeds a
/// message box of `body` that feeds a `[print error]`.
fn posts_first(p: &Patch, body: &str) -> bool {
    let Some(e) = p.edges.iter().find(|e| e.src_node == NodeId::new(3)) else {
        return false;
    };
    let next = |i: usize| {
        p.edges
            .iter()
            .find(|x| x.src_node == NodeId::from_untyped(i))
            .and_then(|x| p.node(x.dst_node))
    };
    p.node(e.dst_node)
        .is_some_and(|t| t.name == "t" && t.args == vec![Arg::Sym("b".into())])
        && next(e.dst_node.untyped()).is_some_and(|m| m.name == "msg" && m.body.join(" ") == body)
        && next(e.dst_node.untyped())
            .and_then(|m| next(m.index.untyped()))
            .is_some_and(|q| q.name == "print" && q.args == vec![Arg::Sym("error".into())])
}

fn into_filter(p: &Patch) -> bool {
    p.edges
        .iter()
        .any(|e| e.src_node == NodeId::new(3) && e.dst_node == NodeId::new(1))
}

const POST: &str = "inlet: expected 'float' but got 'set'";

#[test]
fn a_set_through_a_receive_into_a_filter_float_inlet_is_pds_post_in_place_of_the_edge() {
    let rows: [(&str, usize, &[&str]); 5] = [
        ("hip~ 200", 1, &["set 3"]),
        ("bp~ 800 3", 1, &["set 3"]),
        ("bp~ 800 3", 2, &["set 3"]),
        ("vcf~ 3", 2, &["set 3"]),
        // two senders of one selector: one post per message
        ("hip~ 200", 1, &["set 3", "set 5"]),
    ];
    for mode in PD_MODES {
        for (filter, inlet, senders) in rows {
            let q = pd_filter_inlet_wrong(&patch(filter, InletIdx::new(inlet), senders, "", mode));
            assert!(
                !into_filter(&q),
                "{mode:?} {filter}:{inlet} {senders:?}: the edge is re-pointed"
            );
            // The post comes first, before the receive's print (its targets in connection order).
            assert!(
                posts_first(&q, POST),
                "{mode:?} {filter}:{inlet} {senders:?}: the post"
            );
            assert!(
                q.edges
                    .iter()
                    .any(|e| e.src_node == NodeId::new(3) && e.dst_node == NodeId::new(4)),
                "{mode:?} {filter}:{inlet}: the print keeps its edge"
            );
        }
    }
}

#[test]
fn a_receive_other_messages_or_names_reach_keeps_its_edge() {
    // A float beside the `set` (Pd sets the cutoff with it), or two selectors: the receive keeps its edge, and each
    // posting sender's edge into its `[s hx]` takes the post and the `[print got]` in the receive's order.
    for mode in PD_MODES {
        for (senders, posts) in [(&["set 3", "500"][..], 1), (&["set 3", "foo 3"], 2)] {
            let p = patch("hip~ 200", InletIdx::new(1), senders, "", mode);
            let q = pd_filter_inlet_wrong(&p);
            assert!(into_filter(&q), "{mode:?} {senders:?}: the edge stays");
            assert_eq!(
                q.nodes.len(),
                p.nodes.len() + 3 * posts,
                "{mode:?} {senders:?}: a post per posting sender"
            );
            assert!(
                q.edges
                    .iter()
                    .any(|e| e.src_node == NodeId::new(5) && e.dst_node == NodeId::new(4)),
                "{mode:?} {senders:?}: the set reaches the print"
            );
        }
    }
    let rows: [(&str, usize, &[&str], &str); 4] = [
        // a built-in selector the inlet reads, and a float alone
        ("hip~ 200", 1, &["bang"], ""),
        ("hip~ 200", 1, &["500"], ""),
        // another box names the receive (a `[print hx]`: the name may be reached otherwise)
        ("hip~ 200", 1, &["set 3"], "#X obj 0 0 print hx;\n"),
        // no sender
        ("hip~ 200", 1, &[], ""),
    ];
    for mode in PD_MODES {
        for (filter, inlet, senders, extra) in rows {
            let p = patch(filter, InletIdx::new(inlet), senders, extra, mode);
            let q = pd_filter_inlet_wrong(&p);
            assert!(
                into_filter(&q),
                "{mode:?} {filter}:{inlet} {senders:?} {extra}: the edge stays"
            );
            assert_eq!(
                q.nodes.len(),
                p.nodes.len(),
                "{mode:?} {senders:?}: no hidden post"
            );
        }
    }
    let p = patch(
        "hip~ 200",
        InletIdx::new(1),
        &["set 3"],
        "",
        CompatMode::Hvcc,
    );
    assert!(
        into_filter(&pd_filter_inlet_wrong(&p)),
        "hvcc mode keeps the edge"
    );
}
