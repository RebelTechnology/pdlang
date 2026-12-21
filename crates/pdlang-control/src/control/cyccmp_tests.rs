//! pd2hv's control -> signal conversion at the six cyclone comparison
//! signal binops (`lessthan~` `greaterthan~` `lessthaneq~` `greaterthaneq~` `equals~` `notequals~`, their `<~` ...
//! aliases and `cyclone/` spellings): an unconnected left inlet, a missing / non-number argument, an argument plus
//! messages into the right inlet (hv2ir's `fc`), and a symbol-led message into the var.

use super::*;
use crate::pdparse::parse_patch_hvcc as parse_patch;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;

const H: &str = "#N canvas 0 0 400 300 10;\n";

fn pp(body: &str) -> Patch {
    parse_patch(&format!("{}{}", H, body)).unwrap()
}

/// The comparison spellings: the six names, three aliases and a `cyclone/` prefix.
const CMPS: [&str; 10] = [
    "lessthan~",
    "greaterthan~",
    "lessthaneq~",
    "greaterthaneq~",
    "equals~",
    "notequals~",
    "<~",
    ">=~",
    "!=~",
    "cyclone/equals~",
];

/// What the front end hands the signal walk for a comparison: the cyclone comparison var, then the other
/// control -> signal conversions.
fn rewrite(p: &Patch) -> Patch {
    insert_binop_vars(&insert_cyclone_cmp_vars(p))
}

fn sig_arg(q: &Patch, node: usize) -> Option<Vec<Arg>> {
    q.node(NodeId::from_untyped(node))
        .filter(|n| n.name == "sig~")
        .map(|n| n.args.clone())
}

/// CY02 CY08 (BF-5 id 10): no connection into the LEFT inlet -> a `var 0` (sig~ 0) is inserted there.
#[test]
fn an_unconnected_left_inlet_of_a_comparison_gets_a_zero_var() {
    for o in CMPS {
        let p = pp(&format!(
            "#X obj 0 0 {};\n#X obj 0 0 osc~ 300;\n#X obj 0 0 dac~;\n#X connect 1 0 0 1;\n#X connect 0 0 2 0;\n",
            o
        ));
        let q = rewrite(&p);
        let v = q
            .edges
            .iter()
            .find(|e| e.dst_node == NodeId::new(0) && e.dst_inlet == InletIdx::new(0))
            .unwrap_or_else(|| panic!("{}: no edge into inlet 0", o));
        assert_eq!(
            sig_arg(&q, v.src_node.untyped()),
            Some(vec![Arg::Num(0.0)]),
            "{}",
            o
        );
        // the right signal is kept
        assert!(
            q.edges.iter().any(|e| e.dst_node == NodeId::new(0)
                && e.dst_inlet == InletIdx::new(1)
                && e.src_node == NodeId::new(1)),
            "{}",
            o
        );
    }
}

/// CY02 CY06 (BF-5 ids 03 13): no argument with nothing on the right inlet -> k = 0; a non-number argument -> k = 0
/// and pd2hv's warning; `inf` / `nan` (which Python's float() accepts, hvcc then rejects them) are left alone.
#[test]
fn missing_or_non_number_args_of_a_comparison_are_zero() {
    let body = |o: &str| {
        format!(
            "#X obj 0 0 {};\n#X obj 0 0 osc~ 300;\n#X obj 0 0 dac~;\n#X connect 1 0 0 0;\n#X connect 0 0 2 0;\n",
            o
        )
    };
    for name in CMPS {
        for o in [name.to_string(), format!("{} foo", name)] {
            let q = rewrite(&pp(&body(&o)));
            assert_eq!(
                q.node(NodeId::new(0)).unwrap().args.first(),
                Some(&Arg::Num(0.0)),
                "{}",
                o
            );
        }
        for o in [format!("{} inf", name), format!("{} nan", name)] {
            let p = pp(&body(&o));
            // (Debug text: `nan` parses as Num(NaN), and NaN != NaN)
            assert_eq!(
                format!("{:?}", rewrite(&p).node(NodeId::new(0)).unwrap().args),
                format!("{:?}", p.node(NodeId::new(0)).unwrap().args),
                "{}",
                o
            );
        }
        // a real argument is untouched
        assert_eq!(
            rewrite(&pp(&body(&format!("{} 0.3", name))))
                .node(NodeId::new(0))
                .unwrap()
                .args,
            vec![Arg::Num(0.3)]
        );
    }
    let w = binop_arg_warnings(&pp(&body("lessthan~ foo")));
    assert_eq!(w.len(), 1);
    assert!(
        w[0].starts_with("pdlang: warning: ")
            && w[0].contains("\"foo\" cannot be resolved to a number. Defaulting to zero."),
        "{}",
        w[0]
    );
    assert!(binop_arg_warnings(&pp(&body("lessthan~ 0.5"))).is_empty());
    // the bitwise abstractions are not PdBinopObjects: untouched
    let p = pp(&body("bitand~ foo"));
    assert_eq!(rewrite(&p), p);
}

/// CY02 CY05 (BF-31 ids 04 15-18): an argument plus messages into the right inlet is hv2ir's `fc`: a `__var~f` whose
/// initial value is the ARGUMENT. In pdlang's graph: a `sig~ <arg>` into the right inlet, the argument removed from the
/// comparison, the messages re-pointed to the `sig~`'s inlet 0. Only obj_args[0] is read.
#[test]
fn an_arg_plus_messages_into_the_right_inlet_is_the_fc_var() {
    for o in CMPS {
        for args in ["0.3", "0.3 7", "foo"] {
            let p = pp(&format!(
                "#X obj 0 0 {} {};\n#X obj 0 0 osc~ 300;\n#X obj 0 0 loadbang;\n#X msg 0 0 0.5;\n#X obj 0 0 dac~;\n\
                 #X connect 1 0 0 0;\n#X connect 2 0 3 0;\n#X connect 3 0 0 1;\n#X connect 0 0 4 0;\n",
                o, args
            ));
            let q = rewrite(&p);
            let b = q.node(NodeId::new(0)).unwrap();
            assert!(
                b.args.is_empty(),
                "{} {}: the arg moves to the var",
                o,
                args
            );
            let v = q
                .edges
                .iter()
                .find(|e| e.dst_node == NodeId::new(0) && e.dst_inlet == InletIdx::new(1))
                .unwrap_or_else(|| panic!("{} {}: no var on inlet 1", o, args));
            let k = if args == "foo" { 0.0 } else { 0.3 };
            assert_eq!(
                sig_arg(&q, v.src_node.untyped()),
                Some(vec![Arg::Num(k)]),
                "{} {}",
                o,
                args
            );
            // the message box now feeds the var, not the comparison
            assert!(q.edges.iter().any(|e| e.src_node == NodeId::new(3)
                && e.dst_node == v.src_node
                && e.dst_inlet == InletIdx::new(0)));
            assert!(!q
                .edges
                .iter()
                .any(|e| e.src_node == NodeId::new(3) && e.dst_node == NodeId::new(0)));
            // the left signal is kept
            assert!(q.edges.iter().any(|e| e.dst_node == NodeId::new(0)
                && e.dst_inlet == InletIdx::new(0)
                && e.src_node == NodeId::new(1)));
        }
    }
}

/// CY02 CY05: the same with the LEFT inlet unconnected (pd2hv's var 0 is a signal there, so the right inlet is `fc`).
#[test]
fn an_arg_plus_right_messages_with_an_unconnected_left_inlet() {
    let p = pp(
        "#X obj 0 0 equals~ 0.3;\n#X obj 0 0 loadbang;\n#X msg 0 0 0.5;\n#X obj 0 0 dac~;\n\
         #X connect 1 0 2 0;\n#X connect 2 0 0 1;\n#X connect 0 0 3 0;\n",
    );
    let q = rewrite(&p);
    assert!(q.node(NodeId::new(0)).unwrap().args.is_empty());
    for (inlet, k) in [(0, 0.0), (1, 0.3)] {
        let v = q
            .edges
            .iter()
            .find(|e| e.dst_node == NodeId::new(0) && e.dst_inlet == InletIdx::new(inlet))
            .unwrap_or_else(|| panic!("no var on inlet {}", inlet));
        assert_eq!(sig_arg(&q, v.src_node.untyped()), Some(vec![Arg::Num(k)]));
    }
}

/// CY11 CY16 (BF-2 ids 17 18 20 21): a `symbol x` / `set 0.9` message box into a comparison's var (the control-only
/// LEFT inlet, or the `fc` right inlet) is ignored by sVarf: its edge and the box are dropped; a float box into the
/// same var is kept.
#[test]
fn symbol_led_messages_into_a_comparison_var_are_dropped() {
    for o in CMPS {
        for (args, inlet) in [("0.3", 0), ("0.3", 1)] {
            // inlet 1: the left inlet carries a signal; inlet 0: the right inlet is left unconnected (the argument)
            let src = if inlet == 1 {
                "#X connect 1 0 0 0;\n"
            } else {
                ""
            };
            let p = pp(&format!(
                "#X obj 0 0 {} {};\n#X obj 0 0 osc~ 300;\n#X obj 0 0 loadbang;\n#X msg 0 0 2;\n\
                 #X msg 0 0 symbol x;\n#X msg 0 0 set 3;\n#X obj 0 0 dac~;\n{}\
                 #X connect 2 0 3 0;\n#X connect 2 0 4 0;\n#X connect 2 0 5 0;\n\
                 #X connect 3 0 0 {};\n#X connect 4 0 0 {};\n#X connect 5 0 0 {};\n#X connect 0 0 6 0;\n",
                o, args, src, inlet, inlet, inlet
            ));
            let q = rewrite(&p);
            assert!(
                q.node(NodeId::new(3)).is_some(),
                "{}: the float box stays",
                o
            );
            assert!(
                q.node(NodeId::new(4)).is_none() && q.node(NodeId::new(5)).is_none(),
                "{} inlet {}: symbol boxes dropped",
                o,
                inlet
            );
            assert!(
                !q.edges
                    .iter()
                    .any(|e| e.src_node == NodeId::new(4) || e.src_node == NodeId::new(5)),
                "{}",
                o
            );
            // the float box still reaches a var
            let e = q
                .edges
                .iter()
                .find(|e| e.src_node == NodeId::new(3))
                .unwrap();
            assert_eq!(q.node(e.dst_node).map(|n| n.name.as_str()), Some("sig~"));
        }
    }
}

/// CY09 (batch 19 ids 11 12): a message into a comparison (or vanilla binop) inlet that also has a signal connection is
/// a shape hvcc REJECTS; the refusal says so, not that the object is "signal-only".
#[test]
fn a_message_into_a_mixed_binop_inlet_names_the_hvcc_rejection() {
    for (o, inlet) in [
        ("lessthan~", 0),
        ("lessthan~", 1),
        ("notequals~", 0),
        ("-~", 1),
    ] {
        // node 1 = osc~ (signal), node 2 = phasor~ (signal), node 3 = msg (control)
        let p = pp(&format!(
            "#X obj 0 0 {};\n#X obj 0 0 osc~ 300;\n#X obj 0 0 phasor~ 100;\n#X msg 0 0 0.5;\n#X obj 0 0 loadbang;\n\
             #X obj 0 0 dac~;\n#X connect 1 0 0 {};\n#X connect 2 0 0 {};\n#X connect 3 0 0 {};\n#X connect 4 0 3 0;\n\
             #X connect 0 0 5 0;\n",
            o, inlet, inlet, inlet
        ));
        let e = ControlPlan::build(&p).unwrap_err();
        assert!(
            e.text().contains(MIXED_INLET_REFUSAL),
            "{} inlet {}: {}",
            o,
            inlet,
            e
        );
        assert!(!e.text().contains("signal-only"), "{}", e);
    }
}

/// CY02 (id 06) and CY09 (ids 11 12) stay as they were: hvcc rejects an argument with a SIGNAL into the right inlet
/// and a mixed signal + control inlet, and pdlang keeps refusing them (nothing is rewritten for them).
#[test]
fn shapes_hvcc_rejects_are_not_rewritten() {
    // lt06: an argument and a signal into the right inlet.
    let p = pp(
        "#X obj 0 0 lessthan~ 0.3;\n#X obj 0 0 osc~ 300;\n#X obj 0 0 phasor~ 100;\n#X obj 0 0 dac~;\n\
         #X connect 1 0 0 0;\n#X connect 2 0 0 1;\n#X connect 0 0 3 0;\n",
    );
    assert_eq!(rewrite(&p), p);
    // lt12: a signal and a control connection into the right inlet.
    let p = pp(
        "#X obj 0 0 lessthan~;\n#X obj 0 0 osc~ 300;\n#X obj 0 0 phasor~ 100;\n#X msg 0 0 0.5;\n#X obj 0 0 loadbang;\n\
         #X obj 0 0 dac~;\n#X connect 1 0 0 0;\n#X connect 2 0 0 1;\n#X connect 3 0 0 1;\n#X connect 4 0 3 0;\n\
         #X connect 0 0 5 0;\n",
    );
    assert_eq!(rewrite(&p), p);
}
