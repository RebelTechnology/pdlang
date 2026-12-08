//! A message `lop~`'s signal cutoff inlet has no method for, and a receive that mixes such messages with floats, in
//! libpd / pdlang mode ([`pd_filter_inlet_wrong`], [`mixed_receive_inlet_wrong`]). Pd's inlet posts `inlet: expected
//! 'signal' but got '<sel>'` for `lop~` (`expected 'float'` for `hip~` / `bp~` / `vcf~`), and a receive hands each
//! message on unchanged: in a mixed receive the posting senders' edges into their `[s NAME]` take the hidden post,
//! the float senders keep the receive's path. The rows vs libpd: the compliance suite's `tests/cases/lopset.mk`.

use super::*;
use crate::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn parse(text: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

/// `[osc~ 330]` (node 0) -> `<filter>` (1) -> `[dac~]` (2); `[r hx]` (3) -> `<filter>` inlet `inlet`; `senders`
/// (boxes from node 4, each wired into its own `[s hx]` after it), then `extra` (boxes and wires after those).
fn patch(filter: &str, inlet: usize, senders: &[&str], extra: &str, mode: CompatMode) -> Patch {
    let mut boxes = String::new();
    let mut wires = String::new();
    for (k, s) in senders.iter().enumerate() {
        let b = 4 + 2 * k;
        boxes.push_str(&format!("#X msg 0 0 {s};\n#X obj 0 0 s hx;\n"));
        wires.push_str(&format!("#X connect {b} 0 {} 0;\n", b + 1));
    }
    parse(
        &format!(
            "#N canvas 0 0 400 300 10;\n#X obj 0 0 osc~ 330;\n#X obj 0 0 {filter};\n#X obj 0 0 dac~;\n\
             #X obj 0 0 r hx;\n{boxes}{extra}#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X connect 3 0 1 {inlet};\n{wires}"
        ),
        mode,
    )
}

/// Whether the edge out of `src` (its first) leads into a hidden `[t b]` -> `[<body>(` -> `[print error]`.
fn posts(p: &Patch, src: usize, body: &str) -> bool {
    let next = |i: usize| {
        p.edges
            .iter()
            .find(|x| x.src_node == i)
            .and_then(|x| p.node(x.dst_node))
    };
    next(src).is_some_and(|t| t.name == "t" && t.args == vec![Arg::Sym("b".into())])
        && next(src)
            .and_then(|t| next(t.index))
            .is_some_and(|m| m.name == "msg" && m.body.join(" ") == body)
        && next(src)
            .and_then(|t| next(t.index))
            .and_then(|m| next(m.index))
            .is_some_and(|q| q.name == "print" && q.args == vec![Arg::Sym("error".into())])
}

fn has_edge(p: &Patch, s: usize, d: usize, k: usize) -> bool {
    p.edges
        .iter()
        .any(|e| e.src_node == s && e.dst_node == d && e.dst_inlet == k)
}

const LOP_POST: &str = "inlet: expected 'signal' but got 'set'";

#[test]
fn a_set_into_lop_cutoff_is_pds_signal_inlet_post() {
    for mode in PD_MODES {
        // wired straight in: `[set 3(` (node 4) -> lop~ inlet 1
        let p = parse(
            "#N canvas 0 0 400 300 10;\n#X obj 0 0 osc~ 330;\n#X obj 0 0 lop~ 200;\n#X obj 0 0 dac~;\n\
             #X obj 0 0 r pin;\n#X msg 0 0 set 3;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X connect 3 0 4 0;\n#X connect 4 0 1 1;\n",
            mode,
        );
        let q = pd_filter_inlet_wrong(&p);
        assert!(
            !has_edge(&q, 4, 1, 1),
            "{mode:?}: the wired edge is re-pointed"
        );
        assert!(posts(&q, 4, LOP_POST), "{mode:?}: the wired post");
        // through `[s hx]` / `[r hx]`, one sender or two of one selector
        for senders in [&["set 3"][..], &["set 3", "set 5"]] {
            let q = pd_filter_inlet_wrong(&patch("lop~ 200", 1, senders, "", mode));
            assert!(
                !has_edge(&q, 3, 1, 1),
                "{mode:?} {senders:?}: the receive's edge"
            );
            assert!(posts(&q, 3, LOP_POST), "{mode:?} {senders:?}: the post");
        }
        // another selector names itself in the post
        let q = pd_filter_inlet_wrong(&patch("lop~ 200", 1, &["foo 1"], "", mode));
        assert!(
            posts(&q, 3, "inlet: expected 'signal' but got 'foo'"),
            "{mode:?}: foo"
        );
    }
}

#[test]
fn a_signal_selector_into_lop_cutoff_and_hvcc_mode_keep_the_edge() {
    // A `signal` message is forwarded to `lop~` by its signal inlet (`inlet_anything`), not posted as the wrong type.
    for mode in PD_MODES {
        let p = patch("lop~ 200", 1, &["signal 3"], "", mode);
        let q = pd_filter_inlet_wrong(&p);
        assert!(has_edge(&q, 3, 1, 1), "{mode:?}: signal keeps the edge");
        assert_eq!(q.nodes.len(), p.nodes.len(), "{mode:?}: no hidden post");
    }
    let p = patch("lop~ 200", 1, &["set 3"], "", CompatMode::Hvcc);
    let q = pd_filter_inlet_wrong(&p);
    assert!(has_edge(&q, 3, 1, 1), "hvcc mode keeps the edge");
    assert_eq!(q.nodes.len(), p.nodes.len(), "hvcc mode: no hidden post");
}

#[test]
fn a_mixed_receive_posts_for_its_set_senders_and_keeps_its_floats() {
    let rows: [(&str, &str); 4] = [
        ("hip~ 20", "inlet: expected 'float' but got 'set'"),
        ("lop~ 5000", LOP_POST),
        ("bp~ 800 3", "inlet: expected 'float' but got 'set'"),
        ("vcf~ 3", "inlet: expected 'float' but got 'set'"),
    ];
    for mode in PD_MODES {
        for (filter, post) in rows {
            let inlet = if filter.starts_with("vcf~") { 2 } else { 1 };
            // senders: `[set 3(` (4) -> `[s hx]` (5), `[2000(` (6) -> `[s hx]` (7)
            let q = pd_filter_inlet_wrong(&patch(filter, inlet, &["set 3", "2000"], "", mode));
            assert!(
                !has_edge(&q, 4, 5, 0),
                "{mode:?} {filter}: the set's edge is re-pointed"
            );
            assert!(posts(&q, 4, post), "{mode:?} {filter}: the post");
            assert!(
                has_edge(&q, 6, 7, 0),
                "{mode:?} {filter}: the float keeps its send"
            );
            assert!(
                has_edge(&q, 3, 1, inlet),
                "{mode:?} {filter}: the receive keeps its edge"
            );
        }
        // two posting senders of two selectors beside a float: one post each, in its own text
        let q = pd_filter_inlet_wrong(&patch("hip~ 20", 1, &["set 3", "foo 1", "50"], "", mode));
        assert!(
            posts(&q, 4, "inlet: expected 'float' but got 'set'"),
            "{mode:?}: set"
        );
        assert!(
            posts(&q, 6, "inlet: expected 'float' but got 'foo'"),
            "{mode:?}: foo"
        );
        assert!(has_edge(&q, 8, 9, 0), "{mode:?}: the float keeps its send");
    }
}

#[test]
fn a_mixed_receive_another_target_or_receive_reaches_keeps_its_senders() {
    let rows: [(&str, &str); 4] = [
        // the receive also feeds a `[print got]` (node 8), which Pd hands the `set` too
        ("hip~ 20", "#X obj 0 0 print got;\n#X connect 3 0 8 0;\n"),
        // a second receive of the name (its `[print]` would get the `set`)
        (
            "lop~ 200",
            "#X obj 0 0 r hx;\n#X obj 0 0 print got;\n#X connect 8 0 9 0;\n",
        ),
        // the receive feeds a second filter inlet
        ("hip~ 20", "#X obj 0 0 hip~ 50;\n#X connect 3 0 8 1;\n"),
        // another box names the receive
        ("hip~ 20", "#X obj 0 0 print hx;\n"),
    ];
    for mode in PD_MODES {
        for (filter, extra) in rows {
            let p = patch(filter, 1, &["set 3", "2000"], extra, mode);
            let q = pd_filter_inlet_wrong(&p);
            assert!(
                has_edge(&q, 4, 5, 0),
                "{mode:?} {filter} {extra}: the set keeps its send"
            );
            assert_eq!(
                q.nodes.len(),
                p.nodes.len(),
                "{mode:?} {extra}: no hidden post"
            );
        }
        // a receive into a non-filter inlet (lop~'s signal input 0)
        let p = patch("lop~ 200", 0, &["set 3", "2000"], "", mode);
        assert_eq!(
            pd_filter_inlet_wrong(&p).nodes.len(),
            p.nodes.len(),
            "{mode:?}: lop~ 0"
        );
    }
    let p = patch("hip~ 20", 1, &["set 3", "2000"], "", CompatMode::Hvcc);
    assert_eq!(
        pd_filter_inlet_wrong(&p).nodes.len(),
        p.nodes.len(),
        "hvcc mode"
    );
}
