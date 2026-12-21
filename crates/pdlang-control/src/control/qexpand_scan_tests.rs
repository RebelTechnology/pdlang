//! The queue expansion ([`expand_queue`]) asks whether a node has an input only of the node a round picks: the
//! scan of every edge, asked of every node a round passes over, would make the expansion quadratic in the patch
//! size (`docs/DESIGN-control-runtime.md` section 93).
use super::{expand_queue, INPUT_SCANS};
use crate::pdparse::parse_patch_hvcc as parse_patch;

const BNG: &str = "bng 15 250 50 0 empty empty empty 17 7 0 10 -262144 -1 -1";

/// `r a` feeding `n` prints, then three `f` boxes fed by it, a fed unnamed `bng`, an unfed one and a named fed one.
fn big_patch(n: usize) -> String {
    let mut s = String::from("#N canvas 0 0 100 100 10;\n#X obj 0 0 r a;\n");
    for k in 0..n {
        s += &format!("#X obj 0 0 print p{k};\n");
    }
    for _ in 0..3 {
        s += "#X obj 0 0 f;\n";
    }
    s += &format!("#X obj 0 0 {BNG};\n#X obj 0 0 {BNG};\n");
    s += "#X obj 0 0 bng 15 250 50 0 snd rcv empty 17 7 0 10 -262144 -1 -1;\n";
    for k in 1..=n + 3 {
        s += &format!("#X connect 0 0 {k} 0;\n");
    }
    s += &format!("#X connect 0 0 {} 0;\n", n + 4);
    s += &format!("#X connect 0 0 {} 0;\n", n + 6);
    s
}

#[test]
fn the_expansion_scans_edges_only_for_the_node_it_picks() {
    let n = 2000;
    let p = parse_patch(&big_patch(n)).unwrap();
    INPUT_SCANS.with(|c| c.set(0));
    let (x, _, _) = expand_queue(&p).unwrap();
    let scans = INPUT_SCANS.with(|c| c.get());
    assert!(
        !x.nodes.iter().any(|m| m.name == "f"),
        "every `f` is expanded"
    );
    let bngs: Vec<usize> = x
        .nodes
        .iter()
        .filter(|m| m.name == "bng")
        .map(|m| m.index.untyped())
        .collect();
    // The fed unnamed bng is expanded; the unfed one and the named one stay (as before the change).
    assert_eq!(bngs, vec![n + 5, n + 6], "the bngs left: {bngs:?}");
    assert_eq!(
        x.nodes.iter().filter(|m| m.name == "print").count(),
        n,
        "the prints stay"
    );
    // One scan per picked node, plus one per round for each unfed / named bng passed over before the pick: a few
    // dozen at most, never a scan per print per round (n = 2000 of them).
    assert!(scans < 100, "{scans} input scans for {n} prints");
}
