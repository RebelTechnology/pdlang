//! Cycle 83 (B78 BF-2 / BF-5, quotes83 L22-L27): pd2hv's control -> signal conversion at `-~` `/~` `max~` `min~`
//! for an unconnected left inlet, a missing / non-number argument, and a symbol-led message into the var.

use super::*;
use crate::pdparse::parse_patch;

const H: &str = "#N canvas 0 0 400 300 10;\n";

fn pp(body: &str) -> Patch {
    parse_patch(&format!("{}{}", H, body)).unwrap()
}

/// L22 L23: no connection into the LEFT inlet -> a `var 0` (sig~ 0) is inserted there; the right signal is kept.
#[test]
fn an_unconnected_left_inlet_gets_a_zero_var() {
    for o in BF5_SIG_BINOPS {
        let p = pp(&format!(
            "#X obj 0 0 {};\n#X obj 0 0 osc~ 300;\n#X obj 0 0 dac~;\n#X connect 1 0 0 1;\n#X connect 0 0 2 0;\n",
            o
        ));
        let q = insert_binop_vars(&p);
        let v = q
            .edges
            .iter()
            .find(|e| e.dst_node == 0 && e.dst_inlet == 0)
            .unwrap_or_else(|| panic!("{}: no edge into inlet 0", o));
        let n = q.node(v.src_node).unwrap();
        assert_eq!(
            (n.name.as_str(), n.args.clone()),
            ("sig~", vec![Arg::Num(0.0)]),
            "{}",
            o
        );
        assert!(q
            .edges
            .iter()
            .any(|e| e.dst_node == 0 && e.dst_inlet == 1 && e.src_node == 1));
    }
    // `pow~` keeps its earlier diagnostics (not verified): unchanged. (`+~` / `*~` joined the loop above in cycle 92.)
    let p = pp("#X obj 0 0 pow~;\n#X obj 0 0 osc~ 300;\n#X obj 0 0 dac~;\n#X connect 1 0 0 1;\n#X connect 0 0 2 0;\n");
    assert_eq!(insert_binop_vars(&p), p);
}

/// L22 L25: no argument and nothing on the right inlet -> k = 0; a non-number argument -> k = 0 with pd2hv's
/// warning; `inf` / `nan` (which Python's float() accepts) are left alone.
#[test]
fn missing_or_non_number_args_are_zero() {
    let body = |o: &str| {
        format!(
            "#X obj 0 0 {};\n#X obj 0 0 osc~ 300;\n#X obj 0 0 dac~;\n#X connect 1 0 0 0;\n#X connect 0 0 2 0;\n",
            o
        )
    };
    for o in [
        "/~", "max~", "min~", "-~ foo", "/~ foo", "max~ bar", "min~ x1",
        // cycle 92: `+~` / `*~` too (quotes92 BN02)
        "+~", "*~", "+~ foo", "*~ foo",
    ] {
        let q = insert_binop_vars(&pp(&body(o)));
        assert_eq!(
            q.node(0).unwrap().args.first(),
            Some(&Arg::Num(0.0)),
            "{}",
            o
        );
    }
    for o in ["/~ inf", "max~ nan", "pow~ foo", "+~ inf"] {
        let p = pp(&body(o));
        // (Debug text: `nan` parses as Num(NaN), and NaN != NaN)
        assert_eq!(
            format!("{:?}", insert_binop_vars(&p).node(0).unwrap().args),
            format!("{:?}", p.node(0).unwrap().args),
            "{}",
            o
        );
    }
    let w = binop_arg_warnings(&pp(&body("-~ foo")));
    assert_eq!(w.len(), 1);
    assert!(
        w[0].starts_with("pdlang: warning: ")
            && w[0].contains("\"foo\" cannot be resolved to a number. Defaulting to zero."),
        "{}",
        w[0]
    );
    assert!(binop_arg_warnings(&pp(&body("-~ 0.5"))).is_empty());
}

/// L26: a `symbol x` / `set 3` message box into a binop's var is ignored by sVarf: its edge (and the box) is
/// dropped; a float message into the same var is kept.
#[test]
fn symbol_led_messages_into_the_var_are_dropped() {
    for (o, inlet) in [
        ("-~ 0.5", 1),
        ("/~ 0.5", 0),
        ("max~ 0.5", 1),
        ("min~ 0.5", 0),
    ] {
        let p = pp(&format!(
            "#X obj 0 0 {};\n#X obj 0 0 osc~ 300;\n#X obj 0 0 loadbang;\n#X msg 0 0 2;\n#X msg 0 0 symbol x;\n\
             #X msg 0 0 set 3;\n#X obj 0 0 dac~;\n{}#X connect 2 0 3 0;\n#X connect 2 0 4 0;\n#X connect 2 0 5 0;\n\
             #X connect 3 0 0 {};\n#X connect 4 0 0 {};\n#X connect 5 0 0 {};\n#X connect 0 0 6 0;\n",
            o,
            if inlet == 1 { "#X connect 1 0 0 0;\n" } else { "" },
            inlet,
            inlet,
            inlet
        ));
        let q = insert_binop_vars(&p);
        assert!(q.node(3).is_some(), "{}: the float box stays", o);
        assert!(
            q.node(4).is_none() && q.node(5).is_none(),
            "{}: symbol boxes dropped",
            o
        );
        assert!(
            !q.edges.iter().any(|e| e.src_node == 4 || e.src_node == 5),
            "{}",
            o
        );
    }
    let m = |b: &str| Node {
        index: 0,
        kind: NodeKind::Placeholder,
        name: "msg".into(),
        args: Vec::new(),
        body: b.split_whitespace().map(String::from).collect(),
    };
    assert!(
        symbol_led_msg(&m("symbol x")) && symbol_led_msg(&m("set 3")) && symbol_led_msg(&m("foo"))
    );
    for b in ["2", "bang", "stop", "$1 3", "-1", "1e5", ""] {
        assert!(!symbol_led_msg(&m(b)), "{:?}", b);
    }
}
