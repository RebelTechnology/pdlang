use super::*;
use crate::pdparse::parse_patch_hvcc as parse_patch;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;

const H: &str = "#N canvas 0 0 400 300 10;\n";

fn pp(body: &str) -> Patch {
    parse_patch(&format!("{}{}", H, body)).unwrap()
}

/// [loadbang] -> [delay 50] -> [msg 0.9( -> `<obj>` inlet `inlet`; [osc~ 300] -> inlet 0 unless `inlet` is 0.
fn body(obj: &str, inlet: InletIdx) -> String {
    let osc = if inlet == InletIdx::new(0) {
        String::new()
    } else {
        "#X connect 1 0 0 0;\n".to_string()
    };
    format!(
        "#X obj 0 0 {};\n#X obj 0 0 osc~ 300;\n#X obj 0 0 loadbang;\n#X obj 0 0 delay 50;\n#X msg 0 0 0.9;\n\
         #X obj 0 0 dac~;\n{}#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 0 {};\n#X connect 0 0 5 0;\n",
        obj, osc, inlet
    )
}

/// BF-24 (F20 F41, quotes82 P24-P28): the message edge into a plain [inlet~] is dropped, the msg box that only fed
/// it is removed (its input edge too), and every signal edge stays.
#[test]
fn a_message_into_a_plain_inlet_is_dropped_with_its_msg() {
    let p = pp(&body("rpole~", InletIdx::new(1)));
    let (q, w) = drop_plain_inlet_messages(&p);
    assert!(!q
        .edges
        .iter()
        .any(|e| e.dst_node == NodeId::new(0) && e.dst_inlet == InletIdx::new(1)));
    assert!(
        q.node(NodeId::new(4)).is_none(),
        "the msg box that only fed the dropped edge is removed"
    );
    assert!(!q.edges.iter().any(|e| e.dst_node == NodeId::new(4)));
    assert!(q.edges.iter().any(|e| e.src_node == NodeId::new(1)
        && e.dst_node == NodeId::new(0)
        && e.dst_inlet == InletIdx::new(0)));
    assert!(q
        .edges
        .iter()
        .any(|e| e.src_node == NodeId::new(0) && e.dst_node == NodeId::new(5)));
    assert_eq!(w.len(), 1);
    assert!(
        w[0].starts_with("pdlang: warning: control: `rpole~` (node 0): "),
        "{}",
        w[0]
    );
    assert!(
        w[0].contains("signal inlet 1 of `rpole~` is ignored"),
        "{}",
        w[0]
    );
}

/// P23: rzero~ rzero_rev~ czero~ czero_rev~ carry pd2hv's own warning text; one warning per object.
#[test]
fn zero_filters_carry_the_pd2hv_warning_text() {
    for o in ["rzero~", "rzero_rev~", "czero~", "czero_rev~"] {
        let (_, w) = drop_plain_inlet_messages(&pp(&body(o, InletIdx::new(1))));
        assert_eq!(w.len(), 1, "{}", o);
        assert!(
            w[0].ends_with(&format!(
                "[{}] accepts only signal input. Arguments and control connections are ignored.",
                o
            )),
            "{}",
            w[0]
        );
    }
    let two = body("rzero~", InletIdx::new(1)).replace(
        "#X connect 0 0 5 0;",
        "#X connect 0 0 5 0;\n#X connect 4 0 0 0;",
    );
    let (_, w) = drop_plain_inlet_messages(&pp(&two));
    assert_eq!(w.len(), 1, "one warning per object, not per edge");
}

/// Only the plain [inlet~]s: bp~'s inlet 0 (its fc / q inlets are control inlets: kept), every inlet of the six
/// raw filters; an edge into an inlet the object does not have is kept (its refusal is unchanged); a patch with no
/// such edge is unchanged and silent.
#[test]
fn only_plain_signal_inlets_are_touched() {
    let (q, w) = drop_plain_inlet_messages(&pp(&body("bp~ 1000 5", InletIdx::new(0))));
    assert!(!q
        .edges
        .iter()
        .any(|e| e.dst_node == NodeId::new(0) && e.dst_inlet == InletIdx::new(0)));
    assert_eq!(w.len(), 1);
    let p = pp(&body("bp~ 1000 5", InletIdx::new(1)));
    let (q, w) = drop_plain_inlet_messages(&p);
    assert_eq!(q.edges.len(), p.edges.len());
    assert!(w.is_empty());
    let p = pp(&body("rpole~", InletIdx::new(2)));
    let (q, w) = drop_plain_inlet_messages(&p);
    assert_eq!(q.edges.len(), p.edges.len(), "rpole~ has no inlet 2: kept");
    assert!(w.is_empty());
    let p = pp(&body("cpole~", InletIdx::new(3)));
    let (q, w) = drop_plain_inlet_messages(&p);
    assert!(!q
        .edges
        .iter()
        .any(|e| e.dst_node == NodeId::new(0) && e.dst_inlet == InletIdx::new(3)));
    assert_eq!(w.len(), 1);
    let p = pp(&body("lop~ 100", InletIdx::new(1)));
    let (q, w) = drop_plain_inlet_messages(&p);
    assert_eq!(
        q.edges.len(),
        p.edges.len(),
        "lop~ is not a plain PdGraph filter"
    );
    assert!(w.is_empty());
}

/// A `snapshot~` outlet is a CONTROL outlet: its messages into a plain [inlet~] are dropped too; a signal source
/// is never dropped.
#[test]
fn snapshot_messages_are_messages() {
    let b = "#X obj 0 0 rpole~;\n#X obj 0 0 osc~ 300;\n#X obj 0 0 snapshot~;\n#X obj 0 0 dac~;\n\
             #X connect 1 0 0 0;\n#X connect 1 0 2 0;\n#X connect 2 0 0 1;\n#X connect 0 0 3 0;\n";
    let (q, w) = drop_plain_inlet_messages(&pp(b));
    assert!(!q
        .edges
        .iter()
        .any(|e| e.src_node == NodeId::new(2) && e.dst_node == NodeId::new(0)));
    assert!(
        q.node(NodeId::new(2)).is_some(),
        "snapshot~ is not a msg box: kept"
    );
    assert_eq!(w.len(), 1);
    let s = "#X obj 0 0 rpole~;\n#X obj 0 0 osc~ 300;\n#X obj 0 0 sig~ 0.5;\n#X obj 0 0 dac~;\n\
             #X connect 1 0 0 0;\n#X connect 2 0 0 1;\n#X connect 0 0 3 0;\n";
    let p = pp(s);
    let (q, w) = drop_plain_inlet_messages(&p);
    assert_eq!(q.edges.len(), p.edges.len());
    assert!(w.is_empty());
}

/// libpd / pdlang mode: a float into the main signal inlet of `vd~` / `delread4~` is Pd's scalar of that inlet, so it is
/// kept and `insert_binop_vars` gives the inlet a message-driven `sig~`; hvcc mode drops it, as before.
#[test]
fn a_float_into_vd_is_kept_in_the_pd_modes() {
    use crate::pdparse::CompatMode;
    for o in ["vd~ d", "delread4~ d"] {
        let (q, w) = drop_plain_inlet_messages(&pp(&body(o, InletIdx::new(0))));
        assert_eq!(w.len(), 1, "hvcc warns: {}", o);
        assert!(!q
            .edges
            .iter()
            .any(|e| e.src_node == NodeId::new(4) && e.dst_node == NodeId::new(0)));
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let mut p = pp(&body(o, InletIdx::new(0)));
            p.compat = mode;
            let (q, w) = drop_plain_inlet_messages(&p);
            assert!(w.is_empty(), "{:?} {}: {:?}", mode, o, w);
            let r = insert_binop_vars(&q);
            let var = r
                .nodes
                .iter()
                .find(|n| n.name == "sig~")
                .expect("a message-driven sig~");
            assert!(r.edges.iter().any(|e| e.src_node == var.index
                && e.dst_node == NodeId::new(0)
                && e.dst_inlet == InletIdx::new(0)));
            assert!(r
                .edges
                .iter()
                .any(|e| e.src_node == NodeId::new(4) && e.dst_node == var.index));
        }
    }
}
