use super::*;
use crate::pdparse::parse_patch_hvcc as parse_patch;

const H: &str = "#N canvas 0 0 400 300 10;\n";

fn pp(body: &str) -> Patch {
    parse_patch(&format!("{}{}", H, body)).unwrap()
}

/// [loadbang] -> [delay 50] -> [msg 0.9( -> `<obj>` inlet `inlet`; [osc~ 300] -> inlet 0 unless `inlet` is 0.
fn body(obj: &str, inlet: usize) -> String {
    let osc = if inlet == 0 {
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
    let p = pp(&body("rpole~", 1));
    let (q, w) = drop_plain_inlet_messages(&p);
    assert!(!q.edges.iter().any(|e| e.dst_node == 0 && e.dst_inlet == 1));
    assert!(
        q.node(4).is_none(),
        "the msg box that only fed the dropped edge is removed"
    );
    assert!(!q.edges.iter().any(|e| e.dst_node == 4));
    assert!(q
        .edges
        .iter()
        .any(|e| e.src_node == 1 && e.dst_node == 0 && e.dst_inlet == 0));
    assert!(q.edges.iter().any(|e| e.src_node == 0 && e.dst_node == 5));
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
        let (_, w) = drop_plain_inlet_messages(&pp(&body(o, 1)));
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
    let two = body("rzero~", 1).replace(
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
    let (q, w) = drop_plain_inlet_messages(&pp(&body("bp~ 1000 5", 0)));
    assert!(!q.edges.iter().any(|e| e.dst_node == 0 && e.dst_inlet == 0));
    assert_eq!(w.len(), 1);
    let p = pp(&body("bp~ 1000 5", 1));
    let (q, w) = drop_plain_inlet_messages(&p);
    assert_eq!(q.edges.len(), p.edges.len());
    assert!(w.is_empty());
    let p = pp(&body("rpole~", 2));
    let (q, w) = drop_plain_inlet_messages(&p);
    assert_eq!(q.edges.len(), p.edges.len(), "rpole~ has no inlet 2: kept");
    assert!(w.is_empty());
    let p = pp(&body("cpole~", 3));
    let (q, w) = drop_plain_inlet_messages(&p);
    assert!(!q.edges.iter().any(|e| e.dst_node == 0 && e.dst_inlet == 3));
    assert_eq!(w.len(), 1);
    let p = pp(&body("lop~ 100", 1));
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
    assert!(!q.edges.iter().any(|e| e.src_node == 2 && e.dst_node == 0));
    assert!(q.node(2).is_some(), "snapshot~ is not a msg box: kept");
    assert_eq!(w.len(), 1);
    let s = "#X obj 0 0 rpole~;\n#X obj 0 0 osc~ 300;\n#X obj 0 0 sig~ 0.5;\n#X obj 0 0 dac~;\n\
             #X connect 1 0 0 0;\n#X connect 2 0 0 1;\n#X connect 0 0 3 0;\n";
    let p = pp(s);
    let (q, w) = drop_plain_inlet_messages(&p);
    assert_eq!(q.edges.len(), p.edges.len());
    assert!(w.is_empty());
}

/// End to end (slice0, F19 F21 F22 / Q23): after the drop, an unconnected inlet 0 of rpole~ rzero~ rzero_rev~ bp~
/// lowers (the ZERO buffer); an unconnected cpole~ inlet keeps its BF-25 refusal.
#[test]
fn an_unconnected_inlet_0_lowers_for_the_real_filters() {
    let ctx = inkwell::context::Context::create();
    for o in ["rpole~", "rzero~", "rzero_rev~", "bp~ 1000 5"] {
        let mut t = format!("{}{}", H, body(o, 0));
        if o != "bp~ 1000 5" {
            t.push_str("#X obj 0 0 sig~ 0.5;\n#X connect 6 0 0 1;\n");
        }
        let p = parse_patch(&t).unwrap();
        assert!(
            crate::slice0::build_module_from_graph(&ctx, "m", &p).is_ok(),
            "{} with a control-only inlet 0 lowers",
            o
        );
    }
    let t = format!("{}{}", H, body("cpole~", 0));
    let p = parse_patch(&t).unwrap();
    let e = match crate::slice0::build_module_from_graph(&ctx, "m", &p) {
        Ok(_) => panic!("cpole~ with an unconnected inlet must stay refused (BF-25)"),
        Err(e) => e,
    };
    assert!(e.contains("is unconnected"), "{}", e);
}
