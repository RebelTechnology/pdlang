//! A list into a main signal inlet ([`spread_main_lists`]), and what each source may send ([`Walk`]).

use super::*;
use pdlang_front::compat::CompatMode;
use pdlang_front::pdparse::parse_patch;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// The boxes `boxes` (each the text after `#X `, node k the k-th) wired by `wires` (source, outlet, target, inlet).
fn patch(mode: CompatMode, boxes: &[&str], wires: &[(usize, usize, usize, usize)]) -> Patch {
    let mut s = String::from("#N canvas 0 0 100 100 10;\n");
    for b in boxes {
        let (kind, text) = b.split_once(' ').expect("a kind and a text");
        s += &format!("#X {kind} 0 0 {text};\n");
    }
    for (a, o, b, i) in wires {
        s += &format!("#X connect {a} {o} {b} {i};\n");
    }
    let mut p = parse_patch(&s).expect("parses");
    p.compat = mode;
    p
}

fn text(n: &Node) -> String {
    let args = n.args.iter().map(|a| match a {
        Arg::Sym(s) => s.clone(),
        Arg::Num(v) => v.to_string(),
    });
    std::iter::once(n.name.clone())
        .chain(args)
        .collect::<Vec<_>>()
        .join(" ")
}

/// The box fed by the source's outlet that leads to the signal object, and per outlet of the hidden `unpack` the inlet
/// it feeds.
fn unpack_of(q: &Patch) -> Option<(String, Vec<(usize, usize)>)> {
    let u = q
        .nodes
        .iter()
        .find(|n| n.name == "unpack" && n.body.is_empty())?;
    let outs = q
        .edges
        .iter()
        .filter(|e| e.src_node == u.index)
        .map(|e| (e.src_outlet.index(), e.dst_inlet.index()))
        .collect();
    Some((text(u), outs))
}

#[test]
fn each_class_gets_an_unpack_of_its_inlets() {
    for (class, k) in [
        ("osc~ 440", 2),
        ("phasor~ 440", 2),
        ("tabosc4~ t", 2),
        ("lop~ 100", 2),
        ("hip~ 100", 2),
        ("samphold~", 2),
        ("tabread4~ t", 2),
        ("rpole~ 0.5", 2),
        ("rzero~ 0.5", 2),
        ("rzero_rev~ 0.5", 2),
        ("fft~", 2),
        ("ifft~", 2),
        ("rifft~", 2),
        ("framp~", 2),
        ("log~", 2),
        ("+~ 1", 2),
        ("bp~ 100 2", 3),
        ("vcf~ 2", 3),
        ("clip~ -1 1", 3),
        ("cpole~ 0.5 0.1", 4),
        ("czero~ 0.5 0.1", 4),
        ("czero_rev~ 0.5 0.1", 4),
        ("slop~ 100", 6),
        ("dac~ 1 2 3", 3),
    ] {
        let obj = format!("obj {class}");
        for mode in PD_MODES {
            let p = patch(
                mode,
                &["obj loadbang", "msg 1 2 3 4 5 6 7", &obj],
                &[(0, 0, 1, 0), (1, 0, 2, 0)],
            );
            let q = spread_main_lists(&p);
            let want = format!("unpack{}", " f".repeat(k));
            let outs = (0..k).map(|i| (i, i)).collect();
            assert_eq!(unpack_of(&q), Some((want, outs)), "{mode:?} {class}");
            assert!(
                !q.edges
                    .iter()
                    .any(|e| e.src_node == NodeId::new(1) && e.dst_node == NodeId::new(2)),
                "{mode:?} {class}: the unpack takes the edge's place"
            );
            assert_eq!(spread_main_lists(&q), q, "{mode:?} {class}: once");
        }
        let hv = patch(
            CompatMode::Hvcc,
            &["obj loadbang", "msg 1 2 3 4 5 6 7", &obj],
            &[(0, 0, 1, 0), (1, 0, 2, 0)],
        );
        assert_eq!(spread_main_lists(&hv), hv, "hvcc {class}");
    }
}

#[test]
fn a_list_method_and_a_single_inlet_are_left_alone() {
    for class in ["biquad~ 0 0 1 0 0", "cos~", "sig~", "dac~ 1", "wrap~"] {
        for mode in PD_MODES {
            let obj = format!("obj {class}");
            let p = patch(mode, &["msg 1 2 3 4 5", &obj], &[(0, 0, 1, 0)]);
            assert_eq!(spread_main_lists(&p), p, "{mode:?} {class}");
        }
    }
}

#[test]
fn no_outlet_goes_to_an_inlet_a_signal_feeds() {
    for mode in PD_MODES {
        let boxes = ["msg 0 2000 5", "obj bp~ 100 2", "obj osc~ 9"];
        let p = patch(mode, &boxes, &[(0, 0, 1, 0), (2, 0, 1, 0)]);
        let q = spread_main_lists(&p);
        assert_eq!(
            unpack_of(&q),
            Some(("unpack f f f".into(), vec![(1, 1), (2, 2)])),
            "{mode:?}"
        );
        // An argument-less `log~` with a signal there keeps its refusal by name.
        let log = patch(
            mode,
            &["msg 8 2", "obj log~", "obj osc~ 9"],
            &[(0, 0, 1, 0), (2, 0, 1, 0)],
        );
        assert_eq!(spread_main_lists(&log), log, "{mode:?}");
    }
}

/// The boxes of a source, its wires, and its (node, outlet) into the signal object.
type Source<'a> = (
    &'a [&'a str],
    &'a [(usize, usize, usize, usize)],
    (usize, usize),
);

/// `source` into `osc~`'s inlet 0.
fn into_osc(mode: CompatMode, (boxes, wires, (s, o)): Source) -> Patch {
    let mut b = boxes.to_vec();
    b.push("obj osc~ 440");
    let mut w = wires.to_vec();
    w.push((s, o, boxes.len(), 0));
    patch(mode, &b, &w)
}

#[test]
fn a_list_is_followed_through_the_boxes_that_pass_it_on() {
    const L: &str = "msg 300 0.25";
    let sources: [Source; 27] = [
        (&[L, "listbox 20 0 0 0 - - - 0"], &[(0, 0, 1, 0)], (1, 0)),
        (
            &[L, "obj s lr", "listbox 20 0 0 0 - lr ls 0", "obj r ls"],
            &[(0, 0, 1, 0)],
            (3, 0),
        ),
        // The wait times of `-w 2`.
        (&["obj text sequence t -w 2"], &[], (0, 1)),
        (&["obj pack f 0.25"], &[], (0, 0)),
        (&["obj pack"], &[], (0, 0)),
        (&["msg list 300 0.25"], &[], (0, 0)),
        (&["msg 300 \\$1"], &[], (0, 0)),
        (&["msg 200 \\, 300 0.25"], &[], (0, 0)),
        (&[L, "obj t l"], &[(0, 0, 1, 0)], (1, 0)),
        (&[L, "obj t b a"], &[(0, 0, 1, 0)], (1, 1)),
        (&[L, "obj spigot 1"], &[(0, 0, 1, 0)], (1, 0)),
        (&[L, "obj s x", "obj r x"], &[(0, 0, 1, 0)], (2, 0)),
        (&[L, "obj s", "obj r x"], &[(0, 0, 1, 0)], (2, 0)),
        (&["msg \\; x 300 0.25", "obj r x"], &[], (1, 0)),
        (&["msg 1 \\; y 1 \\; x 300 0.25", "obj r x"], &[], (1, 0)),
        (&["msg \\; \\$1 300 0.25", "obj r x"], &[], (1, 0)),
        (&[L, "obj list"], &[(0, 0, 1, 0)], (1, 0)),
        (
            &["msg 300", "obj list append 0.25"],
            &[(0, 0, 1, 0)],
            (1, 0),
        ),
        (
            &["msg 0.25", "obj list prepend 300"],
            &[(0, 0, 1, 0)],
            (1, 0),
        ),
        (&[L, "obj list trim"], &[(0, 0, 1, 0)], (1, 0)),
        (
            &["msg 9 300 0.25", "obj list split 1"],
            &[(0, 0, 1, 0)],
            (1, 1),
        ),
        (
            &[L, "obj list store", "msg bang"],
            &[(0, 0, 1, 1), (2, 0, 1, 0)],
            (1, 0),
        ),
        (&["msg 1 300 0.25", "obj route 1"], &[(0, 0, 1, 0)], (1, 0)),
        (
            &["msg hz 300 0.25", "obj route hz"],
            &[(0, 0, 1, 0)],
            (1, 0),
        ),
        (&[L, "obj route hz"], &[(0, 0, 1, 0)], (1, 1)),
        (&["obj array get t"], &[], (0, 0)),
        (&["obj text get t"], &[], (0, 0)),
    ];
    for s in sources {
        for mode in PD_MODES {
            let q = spread_main_lists(&into_osc(mode, s));
            let want = Some(("unpack f f".to_string(), vec![(0, 0), (1, 1)]));
            assert_eq!(unpack_of(&q), want, "{mode:?} {:?}", s.0);
        }
        let hv = into_osc(CompatMode::Hvcc, s);
        assert_eq!(spread_main_lists(&hv), hv, "hvcc {:?}", s.0);
    }
}

#[test]
fn a_source_of_single_floats_is_left_alone() {
    const L: &str = "msg 300 0.25";
    let sources: [Source; 18] = [
        (
            &["msg 300", "listbox 20 0 0 0 - - - 0"],
            &[(0, 0, 1, 0)],
            (1, 0),
        ),
        (&["obj text sequence t -w 2"], &[], (0, 2)),
        (&["msg 300"], &[], (0, 0)),
        (&["msg 300 \\, 200"], &[], (0, 0)),
        (&["msg bang"], &[], (0, 0)),
        (&["obj pack 1"], &[], (0, 0)),
        (&[L, "obj unpack f f"], &[(0, 0, 1, 0)], (1, 0)),
        (&[L, "obj t f"], &[(0, 0, 1, 0)], (1, 0)),
        (&[L, "obj f"], &[(0, 0, 1, 0)], (1, 0)),
        (&[L, "obj + 1"], &[(0, 0, 1, 0)], (1, 0)),
        (&[L, "obj s y", "obj r x"], &[(0, 0, 1, 0)], (2, 0)),
        (&["msg \\; y 300 0.25", "obj r x"], &[], (1, 0)),
        (&["obj r x"], &[], (0, 0)),
        (&["msg 300", "obj spigot 1"], &[(0, 0, 1, 0)], (1, 0)),
        (
            &["msg 9 300 0.25", "obj list split 1"],
            &[(0, 0, 1, 0)],
            (1, 0),
        ),
        (&[L, "obj list length"], &[(0, 0, 1, 0)], (1, 0)),
        (&["msg 1 300", "obj route 1"], &[(0, 0, 1, 0)], (1, 0)),
        (&["obj text get t"], &[], (0, 1)),
    ];
    for s in sources {
        for mode in PD_MODES {
            let p = into_osc(mode, s);
            assert_eq!(spread_main_lists(&p), p, "{mode:?} {:?}", s.0);
        }
    }
}

/// `[spigot]` -> `[t l l]` -> back into the `spigot`: the walk ends, with the list that enters the cycle.
#[test]
fn a_cycle_of_boxes_sends_what_enters_it() {
    for mode in PD_MODES {
        let boxes = [
            "msg 300 0.25",
            "obj spigot 0",
            "obj t l l",
            "obj list append 1",
        ];
        let wires = [(0, 0, 2, 0), (2, 1, 1, 0), (1, 0, 3, 0), (3, 0, 2, 0)];
        let q = spread_main_lists(&into_osc(mode, (&boxes, &wires, (2, 0))));
        assert!(unpack_of(&q).is_some(), "{mode:?}");
        let floats = ["msg 300", "obj spigot 0", "obj t l l"];
        let wires = [(0, 0, 2, 0), (2, 1, 1, 0), (1, 0, 2, 0)];
        let p = into_osc(mode, (&floats, &wires, (2, 0)));
        assert_eq!(spread_main_lists(&p), p, "{mode:?}");
    }
}

/// What feeds node `d`'s inlet `k`, by box text.
fn feeds(q: &Patch, d: usize, k: usize) -> Vec<String> {
    q.edges
        .iter()
        .filter(|e| e.dst_node == NodeId::new(d) && e.dst_inlet == InletIdx::new(k))
        .map(|e| {
            let n = q.node(e.src_node).expect("a source");
            match n.name.as_str() {
                "msg" => format!("[{}(", n.body.join(" ")),
                _ => format!("{}:{}", text(n), e.src_outlet),
            }
        })
        .collect()
}

#[test]
fn a_method_beside_a_list_leaves_by_a_route() {
    for mode in PD_MODES {
        // `clear` through a box of its own, which the filter's lowering names; the list spread.
        let boxes = [
            "msg clear \\, 0 2000",
            "obj t a",
            "obj hip~ 100",
            "obj osc~ 9",
        ];
        let p = patch(mode, &boxes, &[(0, 0, 1, 0), (1, 0, 2, 0), (3, 0, 2, 0)]);
        let q = spread_main_lists(&p);
        assert_eq!(feeds(&q, 2, 0), ["osc~ 9:0", "[clear("], "{mode:?}");
        assert_eq!(feeds(&q, 2, 1), ["unpack f f:1"], "{mode:?}");
        assert!(q.nodes.iter().any(|n| text(n) == "route clear"), "{mode:?}");
        assert_eq!(spread_main_lists(&q), q, "{mode:?}: once");
        // `ft1` is the method inlet 1 calls.
        let p = patch(
            mode,
            &["msg ft1 0.5 \\, 300 0.25", "obj osc~ 440"],
            &[(0, 0, 1, 0)],
        );
        let q = spread_main_lists(&p);
        assert_eq!(feeds(&q, 1, 0), ["unpack f f:0"], "{mode:?}");
        assert_eq!(feeds(&q, 1, 1), ["unpack f f:1", "route ft1:0"], "{mode:?}");
        // A raw filter's `set` is read off the source's own edge, which stays, with atom 1.
        let p = patch(
            mode,
            &["msg set 0.5 \\, 0 0.9", "obj rpole~ 0.5"],
            &[(0, 0, 1, 0)],
        );
        let q = spread_main_lists(&p);
        assert_eq!(feeds(&q, 1, 0), ["[set 0.5 \\, 0 0.9("], "{mode:?}");
        assert_eq!(feeds(&q, 1, 1), ["unpack f f:1"], "{mode:?}");
        assert_eq!(spread_main_lists(&q), q, "{mode:?}: once");
    }
}

/// The bodies of the hidden boxes that post a console line, each with what feeds its `[t b]`.
fn posts(q: &Patch) -> Vec<(String, String)> {
    q.nodes
        .iter()
        .filter(|n| text(n) == "t b")
        .map(|t| {
            let m = q
                .edges
                .iter()
                .find(|e| e.src_node == t.index)
                .and_then(|e| q.node(e.dst_node))
                .expect("a message box");
            (feeds(q, t.index.untyped(), 0).join(" "), m.body.join(" "))
        })
        .collect()
}

#[test]
fn a_symbol_atom_and_an_unknown_selector_post_pds_line() {
    let post = |a: &str, b: &str| vec![(a.to_string(), b.to_string())];
    for mode in PD_MODES {
        let one = |msg: &str, obj: &str| {
            let boxes = [format!("msg {msg}"), format!("obj {obj}")];
            let q = spread_main_lists(&patch(mode, &[&boxes[0], &boxes[1]], &[(0, 0, 1, 0)]));
            (posts(&q), unpack_of(&q).expect("an unpack").0)
        };
        assert_eq!(
            one("0 foo 5", "bp~ 100 2"),
            (
                post("unpack f s f:1", "inlet: expected 'float' but got 'symbol'"),
                "unpack f s f".into()
            ),
            "{mode:?}"
        );
        assert_eq!(
            one("list foo 0.25", "osc~ 440"),
            (
                post("unpack s f:0", "osc~: no method for 'symbol'"),
                "unpack s f".into()
            ),
            "{mode:?}"
        );
        assert_eq!(
            one("foo 1 \\, 300 0.25", "osc~ 440"),
            (
                post("route foo:0", "osc~: no method for 'foo'"),
                "unpack f f".into()
            ),
            "{mode:?}"
        );
    }
}
