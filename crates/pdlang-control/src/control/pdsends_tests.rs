//! `lower_pd_sends`, Pd's synchronous `;` and `list store` sends under libpd / pdlang
//! (docs/RESEARCH-pd-host-timing.md section 1 'D'). The delivery itself is tested on the JIT
//! (lower queue_delivery_tests / timed_delivery_tests); these check the rewrite and that hvcc mode is untouched.
use super::*;
use crate::pdparse::{parse_patch, CompatMode};
use pdlang_front::ids::NodeId;

const H: &str = "#N canvas 0 0 100 100 10;\n";

fn patch(body: &str, mode: CompatMode) -> Patch {
    let mut p = parse_patch(&format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

fn edges(p: &Patch) -> Vec<(usize, usize, usize, usize)> {
    p.edges
        .iter()
        .map(|e| {
            (
                e.src_node.untyped(),
                e.src_outlet.index(),
                e.dst_node.untyped(),
                e.dst_inlet.index(),
            )
        })
        .collect()
}

/// hvcc mode: desugar_gui leaves every `;` box and `list store` exactly as it was.
#[test]
fn hvcc_mode_unchanged() {
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 1 \\; ra 2 \\; rb 3;\n\
                #X msg 0 0 send rx;\n#X obj 0 0 list store 5;\n#X obj 0 0 r ra;\n#X obj 0 0 r rb;\n\
                #X obj 0 0 r rx;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 3 0;\n\
                #X connect 3 0 4 0;\n";
    let p = patch(body, CompatMode::Hvcc);
    assert_eq!(desugar_gui(&p), p);
    // The same patch is rewritten in both Pd modes.
    for m in [CompatMode::Libpd, CompatMode::Pdlang] {
        assert_ne!(desugar_gui(&patch(body, m)), patch(body, m));
    }
}

/// A box's remote parts become `[msg] -> [s]` chains fed from the SAME outlet as the box, placed right after the box's
/// own edge (an outlet fires its edges in order), so `t b b`'s right outlet runs the box's local part, then `ra`, then
/// `rb`, all before the left outlet's edge.
#[test]
fn remote_parts_follow_their_box() {
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 1 \\; ra 2 \\; rb 3;\n#X obj 0 0 print L;\n\
                #X msg 0 0 4;\n#X connect 0 0 1 0;\n#X connect 1 1 2 0;\n#X connect 1 0 4 0;\n#X connect 2 0 3 0;\n";
    let d = lower_pd_sends(&patch(body, CompatMode::Libpd));
    let n = |i: usize| d.node(NodeId::from_untyped(i)).expect("node");
    assert_eq!(n(2).body, vec!["1".to_string()]);
    // New nodes: 5 [2( 6 [s ra] 7 [3( 8 [s rb].
    assert_eq!(n(5).body, vec!["2".to_string()]);
    assert_eq!(n(6).name, "s");
    assert_eq!(n(6).args, vec![Arg::Sym("ra".into())]);
    assert_eq!(n(7).body, vec!["3".to_string()]);
    assert_eq!(n(8).args, vec![Arg::Sym("rb".into())]);
    assert_eq!(
        edges(&d),
        vec![
            (0, 0, 1, 0),
            (1, 1, 2, 0),
            (1, 1, 5, 0),
            (1, 1, 7, 0),
            (1, 0, 4, 0),
            (2, 0, 3, 0),
            (5, 0, 6, 0),
            (7, 0, 8, 0),
        ]
    );
}

/// A box with no local part (`[; ry 7(`) becomes its first remote part's box; Pd sends nothing to its outlet, so its
/// own outgoing edges are dropped. `$1` stays in the new box (read from the same incoming message).
#[test]
fn empty_local_part_and_dollar() {
    let body = "#X obj 0 0 loadbang;\n#X msg 0 0 \\; ry \\$1 \\; rz 2;\n#X obj 0 0 print L;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    let d = lower_pd_sends(&patch(body, CompatMode::Pdlang));
    assert_eq!(
        d.node(NodeId::new(1)).unwrap().body,
        vec!["\\$1".to_string()]
    );
    assert_eq!(
        d.node(NodeId::new(3)).unwrap().args,
        vec![Arg::Sym("ry".into())]
    );
    assert_eq!(d.node(NodeId::new(4)).unwrap().body, vec!["2".to_string()]);
    assert_eq!(
        d.node(NodeId::new(5)).unwrap().args,
        vec![Arg::Sym("rz".into())]
    );
    assert_eq!(
        edges(&d),
        vec![(0, 0, 1, 0), (0, 0, 4, 0), (1, 0, 3, 0), (4, 0, 5, 0)]
    );
}

/// A constant `list store` fed only by `[send <name>(` boxes: each box holds the stored list and feeds a new `[s
/// <name>]`; the `list store` becomes a comment. A `list store` whose list can change (right inlet fed) is left as it
/// is (the timed path then sends synchronously in Pd modes; the queue path keeps its refusal).
#[test]
fn constant_list_store_send() {
    let body = "#X obj 0 0 loadbang;\n#X msg 0 0 send rx;\n#X obj 0 0 list store 5 0.25;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    let d = lower_pd_sends(&patch(body, CompatMode::Libpd));
    assert_eq!(
        d.node(NodeId::new(1)).unwrap().body,
        vec!["5".to_string(), "0.25".to_string()]
    );
    assert_eq!(d.node(NodeId::new(2)).unwrap().name, "text");
    assert_eq!(
        d.node(NodeId::new(3)).unwrap().args,
        vec![Arg::Sym("rx".into())]
    );
    assert_eq!(edges(&d), vec![(0, 0, 1, 0), (1, 0, 3, 0)]);
    let dynamic = format!("{}#X msg 0 0 1 2;\n#X connect 3 0 2 1;\n", body);
    let p = patch(&dynamic, CompatMode::Libpd);
    assert_eq!(lower_pd_sends(&p), p);
    // An empty stored list, or a box that is not exactly `send <symbol>`, is left as well.
    for b in [
        "#X obj 0 0 loadbang;\n#X msg 0 0 send rx;\n#X obj 0 0 list store;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        "#X obj 0 0 loadbang;\n#X msg 0 0 send 3;\n#X obj 0 0 list store 1;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        "#X obj 0 0 loadbang;\n#X msg 0 0 get 0;\n#X obj 0 0 list store 1;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
    ] {
        let p = patch(b, CompatMode::Libpd);
        assert_eq!(lower_pd_sends(&p), p, "{}", b);
    }
}

/// Each node made of a `;` part is listed with the message box it is made of (`pd_send_parts`): the parts' `[s]`
/// boxes and a later part's message box; a `list store`'s new `[s]` is not, nor is any node of a patch left as it is.
#[test]
fn send_parts_name_their_message_box() {
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 1 \\; ra 2 \\; rb 3;\n#X obj 0 0 print L;\n\
                #X msg 0 0 4;\n#X connect 0 0 1 0;\n#X connect 1 1 2 0;\n#X connect 1 0 4 0;\n#X connect 2 0 3 0;\n";
    let d = lower_pd_sends(&patch(body, CompatMode::Libpd));
    // New nodes: 5 [2( 6 [s ra] 7 [3( 8 [s rb], all of box 2.
    let want: std::collections::BTreeMap<NodeId, NodeId> = [(5, 2), (6, 2), (7, 2), (8, 2)]
        .into_iter()
        .map(|(a, b)| (NodeId::new(a), NodeId::new(b)))
        .collect();
    assert_eq!(d.pd_send_parts, want);
    // A box with no local part is its first part's box: only its `[s]` is listed.
    let body = "#X obj 0 0 loadbang;\n#X msg 0 0 \\; ry 7;\n#X connect 0 0 1 0;\n";
    let d = lower_pd_sends(&patch(body, CompatMode::Pdlang));
    assert_eq!(
        d.pd_send_parts,
        [(NodeId::new(2), NodeId::new(1))].into_iter().collect()
    );
    let body = "#X obj 0 0 loadbang;\n#X msg 0 0 send rx;\n#X obj 0 0 list store 5 0.25;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    assert!(lower_pd_sends(&patch(body, CompatMode::Libpd))
        .pd_send_parts
        .is_empty());
}

/// A table reader refused for a second writer that is the send made of a `;` part lists that send with its message
/// box, which the text cannot name.
#[test]
fn a_writer_made_of_a_part_is_listed_with_its_message_box() {
    let body = "#X obj 0 0 loadbang;\n#X msg 0 0 \\; tb resize 4;\n#X obj 0 0 tabread tb;\n\
                #X obj 0 0 table tb 8;\n#X connect 0 0 1 0;\n";
    let d = lower_pd_sends(&patch(body, CompatMode::Libpd));
    let reader = d.node(NodeId::new(2)).expect("the reader");
    let e = pd_table_contents(&d, reader, "tb").expect_err("a second writer");
    assert!(e.text().contains("`s` (node 4) may write it"), "{e}");
    assert_eq!(e.send_part_box(NodeId::new(4)), Some(NodeId::new(1)));
}
