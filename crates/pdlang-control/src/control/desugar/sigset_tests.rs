//! The messages a message box sends into `r~` / `receive~`, `s~` / `send~`, `throw~` and `catch~` in libpd / pdlang
//! mode ([`sigset::pd_sig_bus_messages`], through [`drop_plain_inlet_messages_named`]): a load-time `set NAME` of an
//! `r~` / `throw~` is the box's name, a message the class has no method for is dropped with its warning and Pd's
//! post, and the other shapes keep their edges (and their refusal). The rows vs libpd: the compliance suite's
//! `tests/cases/sigset.mk`.

use super::*;
use crate::pdparse::CompatMode;
use pdlang_front::ids::NodeId;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// A patch of `boxes` (an `msg ...` text is a message box, any other an object) and `wires` (src, outlet, dst, inlet).
fn pm(boxes: &[&str], wires: &[(usize, usize, usize, usize)], mode: CompatMode) -> Patch {
    let mut text = String::from("#N canvas 0 0 400 300 10;\n");
    for b in boxes {
        match b.strip_prefix("msg ") {
            Some(m) => text.push_str(&format!("#X msg 0 0 {m};\n")),
            None => text.push_str(&format!("#X obj 0 0 {b};\n")),
        }
    }
    for (s, o, d, i) in wires {
        text.push_str(&format!("#X connect {s} {o} {d} {i};\n"));
    }
    let mut p = crate::pdtree::parse_patch_file("t.pd", &text).expect("parses");
    p.compat = mode;
    p
}

fn has_edge(p: &Patch, s: usize, d: usize) -> bool {
    p.edges
        .iter()
        .any(|e| e.src_node == NodeId::from_untyped(s) && e.dst_node == NodeId::from_untyped(d))
}

fn arg0(p: &Patch, i: usize) -> Option<String> {
    match p.node(NodeId::from_untyped(i))?.args.first() {
        Some(Arg::Sym(s)) => Some(s.clone()),
        _ => None,
    }
}

/// The hidden post bodies the pass added (`[print error]`'s message boxes).
fn posts(p: &Patch) -> Vec<String> {
    p.edges
        .iter()
        .filter(|e| p.node(e.dst_node).is_some_and(|n| n.name == "print"))
        .filter_map(|e| p.node(e.src_node))
        .map(|n| n.body.join(" "))
        .collect()
}

#[test]
fn a_load_time_set_is_the_receive_and_throw_name() {
    for mode in PD_MODES {
        for obj in ["r~ bar", "receive~ bar", "throw~ bar"] {
            // loadbang (0) -> [set foo( (1) -> obj (2); a second loadbang (3) -> another [set foo( (4) -> obj.
            let p = pm(
                &["loadbang", "msg set foo", obj, "loadbang", "msg set foo"],
                &[(0, 0, 1, 0), (1, 0, 2, 0), (3, 0, 4, 0), (4, 0, 2, 0)],
                mode,
            );
            let (q, w) = drop_plain_inlet_messages_named(&p);
            assert!(w.is_empty(), "{:?} {}: {:?}", mode, obj, w);
            assert_eq!(arg0(&q, 2).as_deref(), Some("foo"), "{:?} {}", mode, obj);
            assert!(
                !has_edge(&q, 1, 2) && !has_edge(&q, 4, 2),
                "{:?} {}",
                mode,
                obj
            );
            assert!(posts(&q).is_empty());
        }
    }
}

#[test]
fn a_throw_keeps_its_signal_and_float_edges_when_re_targeted() {
    for mode in PD_MODES {
        // loadbang (0) -> [set foo( (1) -> [throw~ bar] (2); [osc~ 440] (3) -> throw~; [catch~ foo] (4).
        let p = pm(
            &[
                "loadbang",
                "msg set foo",
                "throw~ bar",
                "osc~ 440",
                "catch~ foo",
            ],
            &[(0, 0, 1, 0), (1, 0, 2, 0), (3, 0, 2, 0)],
            mode,
        );
        let (q, _) = drop_plain_inlet_messages_named(&p);
        assert_eq!(arg0(&q, 2).as_deref(), Some("foo"));
        assert!(has_edge(&q, 3, 2) && !has_edge(&q, 1, 2));
    }
}

/// Pd's class has no method for the message: the edge goes to a hidden post of Pd's line, with one warning.
#[test]
fn a_message_the_class_has_no_method_for_is_pds_post() {
    for mode in PD_MODES {
        for (obj, m, line) in [
            ("r~ foo", "1", "receive~: no method for 'float'"),
            ("receive~ foo", "1 \\, 2", "receive~: no method for 'float'"),
            ("catch~ foo", "1", "catch~: no method for 'float'"),
            ("catch~ foo", "set bar", "catch~: no method for 'set'"),
            ("s~ foo", "set bar", "send~: no method for 'set'"),
            ("send~ foo", "set", "send~: no method for 'set'"),
        ] {
            // [r pin] (0) -> [m( (1) -> obj (2).
            let p = pm(
                &["r pin", &format!("msg {m}"), obj],
                &[(0, 0, 1, 0), (1, 0, 2, 0)],
                mode,
            );
            let (q, w) = drop_plain_inlet_messages_named(&p);
            assert_eq!(w.len(), 1, "{:?} {} {}: {:?}", mode, obj, m, w);
            assert_eq!(w[0].name, crate::control::warn::IGNORED_SIGNAL_MESSAGE);
            assert!(w[0].text.contains(line), "{}", w[0].text);
            assert!(!has_edge(&q, 1, 2), "{:?} {} {}", mode, obj, m);
            assert_eq!(
                posts(&q),
                vec![line.to_string()],
                "{:?} {} {}",
                mode,
                obj,
                m
            );
            assert_eq!(arg0(&q, 2).as_deref(), Some("foo"));
        }
    }
}

/// A float into `s~` / `throw~` is the inlet's scalar: not touched here.
#[test]
fn a_float_into_a_send_is_its_scalar() {
    for mode in PD_MODES {
        for obj in ["s~ foo", "throw~ foo"] {
            let p = pm(
                &["loadbang", "msg 2", obj],
                &[(0, 0, 1, 0), (1, 0, 2, 0)],
                mode,
            );
            let (q, w) = sigset::pd_sig_bus_messages(&p);
            assert!(w.is_empty(), "{:?} {}: {:?}", mode, obj, w);
            assert_eq!(q.edges, p.edges, "{:?} {}", mode, obj);
        }
    }
}

/// A patch's boxes and wires, as [`pm`] takes them.
type Shape<'a> = (&'a [&'a str], &'a [(usize, usize, usize, usize)]);

/// Shapes whose result Pd decides at run time or by order, or that the class takes, keep their edges and name.
#[test]
fn the_other_shapes_keep_their_edges() {
    let cases: &[Shape] = &[
        // A run-time re-target: [r pin] -> [set foo( -> [r~ bar].
        (
            &["r pin", "msg set foo", "r~ bar"],
            &[(0, 0, 1, 0), (1, 0, 2, 0)],
        ),
        // Two names at load.
        (
            &["loadbang", "msg set foo", "r~ bar", "msg set baz"],
            &[(0, 0, 1, 0), (1, 0, 2, 0), (0, 0, 3, 0), (3, 0, 2, 0)],
        ),
        // A load-time set box another source also reaches.
        (
            &["loadbang", "msg set foo", "throw~ bar", "r pin"],
            &[(0, 0, 1, 0), (1, 0, 2, 0), (3, 0, 1, 0)],
        ),
        // A receive may send anything into the `r~`.
        (&["r pin", "loadbang", "r~ bar"], &[(0, 0, 2, 0)]),
        // A `$` word, a `set` with no name, a `set` of a number, a `;` part.
        (
            &["loadbang", "msg set \\$1", "r~ bar"],
            &[(0, 0, 1, 0), (1, 0, 2, 0)],
        ),
        (
            &["loadbang", "msg set", "r~ bar"],
            &[(0, 0, 1, 0), (1, 0, 2, 0)],
        ),
        (
            &["loadbang", "msg set 3", "r~ bar"],
            &[(0, 0, 1, 0), (1, 0, 2, 0)],
        ),
        (
            &["loadbang", "msg set foo \\; x 1", "r~ bar"],
            &[(0, 0, 1, 0), (1, 0, 2, 0)],
        ),
        // A float and a `set` from one box into `catch~`, a bang into `r~`.
        (
            &["loadbang", "msg 1 \\, set foo", "catch~ bar"],
            &[(0, 0, 1, 0), (1, 0, 2, 0)],
        ),
        (
            &["loadbang", "msg bang", "r~ bar"],
            &[(0, 0, 1, 0), (1, 0, 2, 0)],
        ),
    ];
    for mode in PD_MODES {
        for (boxes, wires) in cases {
            let p = pm(boxes, wires, mode);
            let (q, w) = sigset::pd_sig_bus_messages(&p);
            assert!(w.is_empty(), "{:?} {:?}: {:?}", mode, boxes, w);
            assert_eq!(q.edges, p.edges, "{:?} {:?}", mode, boxes);
            assert_eq!(
                arg0(&q, 2).as_deref(),
                Some("bar"),
                "{:?} {:?}",
                mode,
                boxes
            );
        }
    }
}

#[test]
fn hvcc_mode_is_unchanged() {
    let p = pm(
        &["loadbang", "msg set foo", "r~ bar", "msg 1", "catch~ x"],
        &[(0, 0, 1, 0), (1, 0, 2, 0), (0, 0, 3, 0), (3, 0, 4, 0)],
        CompatMode::Hvcc,
    );
    let (q, w) = sigset::pd_sig_bus_messages(&p);
    assert!(w.is_empty());
    assert_eq!(q.edges, p.edges);
    assert_eq!(arg0(&q, 2).as_deref(), Some("bar"));
}
