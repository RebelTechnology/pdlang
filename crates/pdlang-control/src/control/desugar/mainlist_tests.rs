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
            assert_eq!(unexposed(|| spread_main_lists(&p)), p, "{mode:?} {:?}", s.0);
        }
    }
}

/// `f` in a build that exposes no plain receive to the host.
fn unexposed<R>(f: impl FnOnce() -> R) -> R {
    crate::control::with_host_receives(Some(Vec::new()), f)
}

/// The sources behind which the host's list is one of two or more atoms, at `--host-receive-all`.
const HOST_LISTS: [Source; 10] = [
    (&["obj r x"], &[], (0, 0)),
    (&["obj receive x"], &[], (0, 0)),
    (&["obj r x @hv_param"], &[], (0, 0)),
    (&["msg 300", "obj s x", "obj r x"], &[(0, 0, 1, 0)], (2, 0)),
    (&["obj r x", "obj t a"], &[(0, 0, 1, 0)], (1, 0)),
    (&["obj r x", "obj spigot 1"], &[(0, 0, 1, 0)], (1, 0)),
    (&["obj r x", "obj route 1"], &[(0, 0, 1, 0)], (1, 0)),
    (&["obj r x", "obj route 1"], &[(0, 0, 1, 0)], (1, 1)),
    (&["obj r x", "obj route foo"], &[(0, 0, 1, 0)], (1, 0)),
    (&["obj r x", "obj list split 1"], &[(0, 0, 1, 0)], (1, 1)),
];

#[test]
fn a_list_the_host_sends_is_spread() {
    for s in HOST_LISTS {
        for mode in PD_MODES {
            let q = spread_main_lists(&into_osc(mode, s));
            let want = ("unpack f f".to_string(), vec![(0, 0), (1, 1)]);
            assert_eq!(unpack_of(&q), Some(want), "{mode:?} {:?}", s.0);
            assert_eq!(spread_main_lists(&q), q, "{mode:?} {:?}: once", s.0);
        }
        let hv = into_osc(CompatMode::Hvcc, s);
        assert_eq!(spread_main_lists(&hv), hv, "hvcc {:?}", s.0);
    }
}

/// A receive is the host's by its own name's exposure, an `@hv_param` one always.
#[test]
fn a_receive_the_host_does_not_reach_is_left_alone() {
    use crate::control::with_host_receives;
    let listed = |name: &str| Some(vec![name.to_string()]);
    let sent: Source = (&["msg 300", "obj s x", "obj r x"], &[(0, 0, 1, 0)], (2, 0));
    let tagged: Source = (&["obj r x @hv_param"], &[], (0, 0));
    for mode in PD_MODES {
        for s in [HOST_LISTS[0], sent] {
            let p = into_osc(mode, s);
            let q = with_host_receives(listed("y"), || spread_main_lists(&p));
            assert_eq!(q, p, "{mode:?} {:?}", s.0);
            let q = with_host_receives(listed("x"), || spread_main_lists(&p));
            assert!(unpack_of(&q).is_some(), "{mode:?} {:?}", s.0);
        }
        let q = unexposed(|| spread_main_lists(&into_osc(mode, tagged)));
        assert!(unpack_of(&q).is_some(), "{mode:?}");
    }
}

/// `--host-atoms=float` spreads no host list, nor does a build whose host messages have one atom.
#[test]
fn a_build_for_single_floats_spreads_no_host_list() {
    use crate::control::{with_host_atoms, with_host_opts, HostAtoms, HostOpts};
    for s in HOST_LISTS {
        for mode in PD_MODES {
            let p = into_osc(mode, s);
            let q = with_host_atoms(HostAtoms::Float, || spread_main_lists(&p));
            assert_eq!(q, p, "{mode:?} {:?}", s.0);
            let one = HostOpts {
                max_atoms: 1,
                ..HostOpts::default()
            };
            let q = with_host_opts(one, || spread_main_lists(&p));
            assert_eq!(q, p, "{mode:?} {:?}", s.0);
        }
    }
}

/// A `lop~` that gets `clear` too keeps the host's float alone, with a warning that names the box; without the `clear`,
/// or with a list of the patch's own, its list is spread.
#[test]
fn a_host_list_beside_clear_into_lop_keeps_its_first_float_and_warns() {
    use crate::control::warn::collect;
    let beside: &[&str] = &["obj r x", "msg clear", "obj lop~ 50"];
    let bus: &[&str] = &["obj r x", "msg clear", "obj lop~ 50", "obj s x"];
    for mode in PD_MODES {
        for (boxes, wires) in [
            (beside, vec![(0, 0, 2, 0), (1, 0, 2, 0)]),
            (bus, vec![(0, 0, 2, 0), (1, 0, 3, 0)]),
        ] {
            let p = patch(mode, boxes, &wires);
            let (q, warns) = collect(|| spread_main_lists(&p));
            assert_eq!(q, p, "{mode:?} {boxes:?}");
            let lines: Vec<String> = warns.iter().map(Warning::line).collect();
            assert_eq!(lines.len(), 1, "{mode:?} {boxes:?}: {lines:?}");
            assert!(
                lines[0].contains(
                    "`lop~` (node 2): a list the host sends to inlet 0 sets that inlet alone, its floats after the \
                     first are lost"
                ) && lines[0].contains("not built beside `clear`"),
                "{mode:?}: {lines:?}"
            );
        }
        let p = patch(mode, beside, &[(0, 0, 2, 0)]);
        let (q, warns) = collect(|| spread_main_lists(&p));
        assert!(unpack_of(&q).is_some() && warns.is_empty(), "{mode:?}");
        let own = ["msg 0 300", "msg clear", "obj lop~ 50"];
        let p = patch(mode, &own, &[(0, 0, 2, 0), (1, 0, 2, 0)]);
        let (q, warns) = collect(|| spread_main_lists(&p));
        assert!(unpack_of(&q).is_some() && warns.is_empty(), "{mode:?}");
    }
}

/// A method of `fexpr~` through the receive the host's list enters, which the box's lowering refuses beside a list.
#[test]
fn a_host_list_beside_a_method_into_fexpr_keeps_its_first_float_and_warns() {
    use crate::control::warn::collect;
    let two = |n: &Node| (n.name == "fexpr~").then_some(2);
    let boxes = ["obj r x", "msg clear", "obj fexpr~ $x1+$f2", "obj s x"];
    for mode in PD_MODES {
        let p = patch(mode, &boxes, &[(0, 0, 2, 0), (1, 0, 3, 0)]);
        let (q, warns) = collect(|| spread_lists(&p, &two));
        assert_eq!(q, p, "{mode:?}");
        assert_eq!(warns.len(), 1, "{mode:?}");
        assert!(warns[0]
            .line()
            .contains("`fexpr~` (node 2): a list the host"));
        let p = patch(mode, &boxes, &[(0, 0, 2, 0)]);
        let (q, warns) = collect(|| spread_lists(&p, &two));
        assert!(unpack_of(&q).is_some() && warns.is_empty(), "{mode:?}");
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

/// The control classes without a list method, each with Pd's name for it.
const CTL: [(&str, &str); 6] = [
    ("swap 9", "swap"),
    ("fswap 9", "swap"),
    ("int 7", "int"),
    ("i 7", "int"),
    ("moses 5", "moses"),
    ("metro 100", "metro"),
];

#[test]
fn a_control_class_or_a_comparison_gets_an_unpack_of_two() {
    let cmp = crate::cyclone_classes::COMPARISONS.iter();
    let cmp = cmp.flat_map(|c| [format!("{c} 0"), format!("cyclone/{c} 0")]);
    for class in CTL.iter().map(|c| c.0.to_string()).chain(cmp) {
        let obj = format!("obj {class}");
        let boxes = ["msg 3 0.25 9", "obj t a", &obj];
        let wires = [(0, 0, 1, 0), (1, 0, 2, 0)];
        for mode in PD_MODES {
            let q = spread_main_lists(&patch(mode, &boxes, &wires));
            let want = ("unpack f f".to_string(), vec![(0, 0), (1, 1)]);
            assert_eq!(unpack_of(&q), Some(want), "{mode:?} {class}");
            assert_eq!(feeds(&q, 2, 0), ["unpack f f:0"], "{mode:?} {class}");
            assert_eq!(spread_main_lists(&q), q, "{mode:?} {class}: once");
        }
        let hv = patch(CompatMode::Hvcc, &boxes, &wires);
        assert_eq!(spread_main_lists(&hv), hv, "hvcc {class}");
    }
}

/// A bang beside a list, in one box, through `[t a]`, or from another sender of the receive's name.
#[test]
fn a_bang_goes_around_a_control_class_unpack() {
    let sources: [Source; 3] = [
        (&["msg 1 60 \\, bang"], &[], (0, 0)),
        (&["msg 1 60 \\, bang", "obj t a"], &[(0, 0, 1, 0)], (1, 0)),
        (
            &["msg 1 60", "obj s x", "obj loadbang", "obj s x", "obj r x"],
            &[(0, 0, 1, 0), (2, 0, 3, 0)],
            (4, 0),
        ),
    ];
    for (boxes, wires, (s, o)) in sources {
        for (class, name) in CTL {
            let obj = format!("obj {class}");
            let mut b = boxes.to_vec();
            b.push(&obj);
            let mut w = wires.to_vec();
            w.push((s, o, boxes.len(), 0));
            for mode in PD_MODES {
                let q = spread_main_lists(&patch(mode, &b, &w));
                let into = feeds(&q, boxes.len(), 0);
                if name == "moses" {
                    let line = "moses: no method for 'bang'".to_string();
                    assert_eq!(into, ["unpack f f:0"], "{mode:?} {boxes:?}");
                    assert_eq!(posts(&q), [("route bang:0".to_string(), line)], "{mode:?}");
                } else {
                    let want = ["unpack f f:0", "route bang:0"];
                    assert_eq!(into, want, "{mode:?} {class} {boxes:?}");
                }
                assert_eq!(spread_main_lists(&q), q, "{mode:?} {class}: once");
            }
        }
    }
}

/// The source's own edge would start a `metro` on atom 1 before the new interval, and hand `int` the list again.
#[test]
fn a_control_class_method_beside_a_list_leaves_by_its_own_box() {
    for mode in PD_MODES {
        let one = |msg: &str, obj: &str| {
            let boxes = [format!("msg {msg}"), format!("obj {obj}")];
            let q = spread_main_lists(&patch(mode, &[&boxes[0], &boxes[1]], &[(0, 0, 1, 0)]));
            assert_eq!(spread_main_lists(&q), q, "{mode:?} {msg}: once");
            (feeds(&q, 1, 0), feeds(&q, 1, 1))
        };
        let (main, cold) = one("stop \\, 1 50", "metro 100");
        assert_eq!(main, ["unpack f f:0", "[stop("], "{mode:?}");
        assert_eq!(cold, ["unpack f f:1"], "{mode:?}");
        let (main, cold) = one("ft1 200 \\, 1 50", "metro 100");
        assert_eq!(main, ["unpack f f:0"], "{mode:?}");
        assert_eq!(cold, ["unpack f f:1", "route ft1:0"], "{mode:?}");
        let (main, _) = one("send x \\, 3 5", "i 7");
        assert_eq!(main, ["unpack f f:0", "list trim:0"], "{mode:?}");
    }
}

#[test]
fn a_control_class_posts_pds_line_under_pds_class_name() {
    for mode in PD_MODES {
        for (class, name) in CTL {
            let obj = format!("obj {class}");
            let q = spread_main_lists(&patch(mode, &["msg foo 1 \\, 3 x", &obj], &[(0, 0, 1, 0)]));
            let want = [
                ("route foo:0", format!("{name}: no method for 'foo'")),
                (
                    "unpack f s:1",
                    "inlet: expected 'float' but got 'symbol'".to_string(),
                ),
            ]
            .map(|(a, b)| (a.to_string(), b));
            assert_eq!(posts(&q), want, "{mode:?} {class}");
        }
    }
}

/// `src` with `obj` as its last box, outlet `src.2` wired to inlet `k` of it.
fn into_box(mode: CompatMode, (boxes, wires, (s, o)): Source, obj: &str, k: usize) -> Patch {
    let obj = format!("obj {obj}");
    let mut b = boxes.to_vec();
    b.push(&obj);
    let mut w = wires.to_vec();
    w.push((s, o, boxes.len(), k));
    patch(mode, &b, &w)
}

/// The formats of the hidden `makefilename` boxes, which post a name made at run time.
fn named_posts(q: &Patch) -> Vec<String> {
    let named = q.nodes.iter().filter(|n| n.name == "makefilename");
    named.map(text).filter(|t| t.contains("'%s'")).collect()
}

/// Each source of a word whose name is in the patch: Pd's line names it, and its atoms do not reach the inlet.
#[test]
fn a_word_made_in_the_patch_is_posted_by_name() {
    let through = [(0, 0, 1, 0), (1, 0, 2, 0)];
    let sources: [(Source, &str); 18] = [
        (
            (&["msg a foo 3", "obj route a"], &[(0, 0, 1, 0)], (1, 0)),
            "foo",
        ),
        (
            (&["msg 4 foo 3", "obj route 4"], &[(0, 0, 1, 0)], (1, 0)),
            "foo",
        ),
        (
            (
                &["msg list foo 3", "obj list trim"],
                &[(0, 0, 1, 0)],
                (1, 0),
            ),
            "foo",
        ),
        (
            (
                &["msg list foo 3", "obj route list"],
                &[(0, 0, 1, 0)],
                (1, 0),
            ),
            "foo",
        ),
        (
            (&["msg symbol foo", "msg \\$1 3"], &[(0, 0, 1, 0)], (1, 0)),
            "foo",
        ),
        (
            (&["msg 7 foo", "msg \\$2 3"], &[(0, 0, 1, 0)], (1, 0)),
            "foo",
        ),
        (
            (
                &["msg symbol foo", "obj symbol", "msg \\$1 3"],
                &through,
                (2, 0),
            ),
            "foo",
        ),
        (
            (&["msg foo 3", "obj symbol", "msg \\$1 3"], &through, (2, 0)),
            "foo",
        ),
        (
            (
                &["msg bang", "obj symbol foo", "msg \\$1 3"],
                &through,
                (2, 0),
            ),
            "foo",
        ),
        (
            (
                &["msg symbol foo", "obj t s", "msg \\$1 3"],
                &through,
                (2, 0),
            ),
            "foo",
        ),
        (
            (
                &["msg 1 foo", "obj unpack f s", "msg \\$1 3"],
                &[(0, 0, 1, 0), (1, 1, 2, 0)],
                (2, 0),
            ),
            "foo",
        ),
        (
            (
                &["msg symbol foo", "obj pack s 3", "msg \\$1 \\$2"],
                &through,
                (2, 0),
            ),
            "foo",
        ),
        (
            (
                &["msg 3", "obj list prepend foo", "obj list trim"],
                &through,
                (2, 0),
            ),
            "foo",
        ),
        (
            (
                &["msg bang", "obj list store foo 3", "obj list trim"],
                &through,
                (2, 0),
            ),
            "foo",
        ),
        (
            (
                &["msg 1 foo 3", "obj list split 1", "obj list trim"],
                &[(0, 0, 1, 0), (1, 1, 2, 0)],
                (2, 0),
            ),
            "foo",
        ),
        (
            (&["msg list foo", "obj list trim"], &[(0, 0, 1, 0)], (1, 0)),
            "foo",
        ),
        (
            (&["msg foo 3", "obj route a"], &[(0, 0, 1, 0)], (1, 1)),
            "foo",
        ),
        (
            (
                &["msg a foo 3", "obj route a", "obj s x", "obj r x"],
                &through,
                (3, 0),
            ),
            "foo",
        ),
    ];
    for (src, w) in sources {
        for (obj, class) in [("+ 1", "+"), ("metro 100", "metro"), ("swap 7", "swap")] {
            for (k, line) in [
                (0, format!("{class}: no method for '{w}'")),
                (1, format!("inlet: expected 'float' but got '{w}'")),
            ] {
                for mode in PD_MODES {
                    let spread = |p: &Patch| unexposed(|| spread_main_lists(p));
                    let q = spread(&into_box(mode, src, obj, k));
                    let lines: Vec<String> = posts(&q).into_iter().map(|p| p.1).collect();
                    assert!(
                        lines.contains(&line),
                        "{mode:?} {src:?} {obj} {k}: {lines:?}"
                    );
                    assert!(named_posts(&q).is_empty(), "{mode:?} {src:?} {obj} {k}");
                    let fed = feeds(&q, src.0.len(), k);
                    assert!(
                        fed.iter().all(|f| f.starts_with("route ")),
                        "{mode:?} {src:?} {obj} {k}: {fed:?}"
                    );
                    assert_eq!(spread(&q), q, "{mode:?} {src:?} {obj} {k}: once");
                }
                let hv = into_box(CompatMode::Hvcc, src, obj, k);
                assert_eq!(spread_main_lists(&hv), hv, "hvcc {src:?} {obj} {k}");
            }
        }
    }
}

/// `bang`, `float` and `list` as the word are Pd's own selectors: `symbol list` into `[$1 3 4(` is the list `3 4`. The
/// `$1` of `foo 3` is the number.
#[test]
fn a_word_that_is_pds_own_selector_is_no_post() {
    for mode in PD_MODES {
        for (word, msg) in [("float", "\\$1 3"), ("bang", "\\$1")] {
            let first = format!("msg symbol {word}");
            let second = format!("msg {msg}");
            let p = patch(
                mode,
                &[&first, &second, "obj + 1"],
                &[(0, 0, 1, 0), (1, 0, 2, 0)],
            );
            assert_eq!(spread_main_lists(&p), p, "{mode:?} {word}");
        }
        let number: Source = (&["msg foo 3", "msg \\$1 9"], &[(0, 0, 1, 0)], (1, 0));
        let q = spread_main_lists(&into_box(mode, number, "swap 7", 0));
        assert!(posts(&q).is_empty(), "{mode:?}");
        let src: Source = (
            &["msg symbol list", "msg \\$1 3 4"],
            &[(0, 0, 1, 0)],
            (1, 0),
        );
        let q = spread_main_lists(&into_box(mode, src, "swap 7", 0));
        assert!(posts(&q).is_empty(), "{mode:?}");
        assert_eq!(feeds(&q, 2, 0), ["unpack f f:0"], "{mode:?}");
    }
}

/// A message box's `$k` inside a longer name: Pd's line has the name it makes, from the box's outlet and from a `;`
/// part, whichever of the box's atoms are escaped.
#[test]
fn a_name_with_a_dollar_inside_is_posted_as_it_is_made() {
    let one = [(0, 0, 1, 0)];
    for (first, made, name) in [
        ("symbol op", "st\\$1", "stop"),
        ("symbol foo", "\\$1-a 3", "foo-a"),
        ("a b c", "p\\$2-\\$1 3", "pc-b"),
        ("list a b", "p\\$1-\\$2 3", "pa-b"),
        ("5", "x\\$0 3", "x0"),
        ("symbol op", "\\$0\\$1 3", "0op"),
    ] {
        let first = format!("msg {first}");
        let plain = format!("msg {made}");
        let before = format!("msg {made} \\; other 1");
        let part = format!("msg \\; x {made}");
        for mode in PD_MODES {
            for text in [&plain, &before, &part] {
                let boxes: [&str; 3] = [&first, text, "obj r x"];
                let out = if *text == part { (2, 0) } else { (1, 0) };
                let q = spread_main_lists(&into_box(mode, (&boxes, &one, out), "swap 7", 0));
                let lines: Vec<String> = posts(&q).into_iter().map(|p| p.1).collect();
                assert_eq!(
                    lines,
                    [format!("swap: no method for '{name}'")],
                    "{mode:?} {text}"
                );
                assert!(named_posts(&q).is_empty(), "{mode:?} {text}");
                assert_eq!(spread_main_lists(&q), q, "{mode:?} {text}: once");
            }
        }
        let hv = into_box(
            CompatMode::Hvcc,
            (&[&first, &plain], &one, (1, 0)),
            "+ 1",
            0,
        );
        assert_eq!(spread_main_lists(&hv), hv, "hvcc {made}");
    }
}

/// Where a `$k` inside a name is a number, a name made at run time or past the message, the post reads the name as it
/// comes.
#[test]
fn a_name_with_an_unknown_atom_inside_is_a_run_time_name() {
    for (first, made) in [
        ("5", "x\\$1 3"),
        ("list 7 b", "p\\$1-\\$2 3"),
        ("bang", "x\\$1 3"),
        ("symbol foo", "x\\$2 3"),
    ] {
        let first = format!("msg {first}");
        let made = format!("msg {made}");
        let src: Source = (&[&first, &made], &[(0, 0, 1, 0)], (1, 0));
        for mode in PD_MODES {
            for (k, line) in [
                (0, "swap: no method for '%s'"),
                (1, "inlet: expected 'float' but got '%s'"),
            ] {
                let q = spread_main_lists(&into_box(mode, src, "swap 7", k));
                assert_eq!(
                    named_posts(&q),
                    [format!("makefilename {line}")],
                    "{mode:?} {first} {made} {k}"
                );
            }
        }
    }
}

/// A name made at run time: past the class's methods and Pd's own selectors, the `route` leads to a post that reads it.
#[test]
fn a_name_made_at_run_time_is_posted_as_it_comes() {
    let made: Source = (
        &["msg 7", "obj makefilename w%d", "msg \\$1 3"],
        &[(0, 0, 1, 0), (1, 0, 2, 0)],
        (2, 0),
    );
    for mode in PD_MODES {
        for (obj, k, route, line) in [
            (
                "% 3",
                0,
                "route symbol bang float list",
                "%%: no method for '%s'",
            ),
            (
                "line 0 9",
                0,
                "route stop set ft1 symbol bang float list",
                "line: no method for '%s'",
            ),
            (
                "+ 1",
                1,
                "route float list bang symbol",
                "inlet: expected 'float' but got '%s'",
            ),
            (
                "timer",
                1,
                "route float list bang symbol",
                "inlet: expected 'bang' but got '%s'",
            ),
        ] {
            let q = spread_main_lists(&into_box(mode, made, obj, k));
            assert_eq!(
                named_posts(&q),
                [format!("makefilename {line}")],
                "{mode:?} {obj}"
            );
            assert!(
                q.nodes.iter().any(|n| text(n) == route),
                "{mode:?} {obj} {k}"
            );
            assert_eq!(spread_main_lists(&q), q, "{mode:?} {obj} {k}: once");
        }
        // `spigot` has a method for every word.
        let p = into_box(mode, made, "spigot 1", 0);
        assert_eq!(spread_main_lists(&p), p, "{mode:?}");
    }
    let hv = into_box(CompatMode::Hvcc, made, "+ 1", 0);
    assert_eq!(spread_main_lists(&hv), hv);
}

/// A word made in the patch into a signal object, with no list beside it, is Pd's post; the same word from a plain
/// message box keeps its edge.
#[test]
fn a_word_made_in_the_patch_is_posted_at_a_signal_object() {
    let one = &[(0, 0, 1, 0)];
    let sources: [Source; 3] = [
        (&["msg a bar 2", "obj route a"], one, (1, 0)),
        (&["msg list bar 2", "obj list trim"], one, (1, 0)),
        (&["msg symbol bar", "msg \\$1 2"], one, (1, 0)),
    ];
    for src in sources {
        for (obj, class) in [("+~ 3", "+~"), ("osc~ 330", "osc~"), ("lop~ 100", "lop~")] {
            for mode in PD_MODES {
                let q = spread_main_lists(&into_box(mode, src, obj, 0));
                let lines: Vec<String> = posts(&q).into_iter().map(|p| p.1).collect();
                assert_eq!(
                    lines,
                    [format!("{class}: no method for 'bar'")],
                    "{mode:?} {src:?} {obj}"
                );
                assert_eq!(spread_main_lists(&q), q, "{mode:?} {src:?} {obj}: once");
            }
            let hv = into_box(CompatMode::Hvcc, src, obj, 0);
            assert_eq!(spread_main_lists(&hv), hv, "hvcc {src:?} {obj}");
        }
    }
    for mode in PD_MODES {
        let p = into_box(mode, (&["msg bar 2"], &[], (0, 0)), "+~ 3", 0);
        assert_eq!(spread_main_lists(&p), p, "{mode:?}");
    }
}

/// A source the walk does not follow keeps its edge: what it sends is not known to be a word.
#[test]
fn a_source_not_followed_is_left_as_it_is() {
    let sources: [Source; 3] = [
        (&["symbolatom 0 0 10 0 0 0 - - -"], &[], (0, 0)),
        (
            &["symbolatom 0 0 10 0 0 0 - - -", "obj list trim"],
            &[(0, 0, 1, 0)],
            (1, 0),
        ),
        (
            &["symbolatom 0 0 10 0 0 0 - - -", "msg \\$1 3"],
            &[(0, 0, 1, 0)],
            (1, 0),
        ),
    ];
    for src in sources {
        for mode in PD_MODES {
            let p = into_box(mode, src, "+ 1", 1);
            let q = spread_main_lists(&p);
            assert!(posts(&q).iter().all(|p| p.1.ends_with("'list'")), "{src:?}");
            assert!(named_posts(&q).is_empty(), "{mode:?} {src:?}");
        }
    }
}

/// `pd_defaultlist` on `foo 3`: 3 into inlet 1, then the symbol to the main inlet, a post.
#[test]
fn a_list_headed_by_a_symbol_is_spread_before_its_post() {
    for mode in PD_MODES {
        let (lines, into) = sent_into(mode, "list foo 3", "+ 1", 0);
        assert_eq!(lines, ["+: no method for 'symbol'"], "{mode:?}");
        assert_eq!(into, ["route float list:2", "route float list:0"]);
        let p = patch(
            mode,
            &["msg list foo 3 \\, 4 5", "obj + 1"],
            &[(0, 0, 1, 0)],
        );
        let q = spread_main_lists(&p);
        assert_eq!(feeds(&q, 1, 1), ["unpack s f:1"], "{mode:?}");
        // The number lists go on to the box's own lowering.
        assert!(feeds(&q, 1, 0).contains(&"route list:0".to_string()));
        // An inlet that takes a bang posts the atom; `pipe`'s float slot reads the symbol as 0.
        let (lines, _) = sent_into(mode, "list foo 3", "timer", 0);
        let want = [
            "timer: no method for 'symbol'",
            "inlet: expected 'bang' but got 'float'",
        ];
        assert_eq!(lines, want, "{mode:?}");
        let (lines, into) = sent_into(mode, "list foo 3", "pipe 10", 0);
        assert!(lines.is_empty(), "{mode:?}");
        assert!(into.contains(&"[0(".to_string()), "{mode:?}: {into:?}");
    }
}

/// The lines of a text nothing writes are known; one the patch writes may hold any word.
#[test]
fn a_texts_words_are_read_from_its_lines() {
    let define = "obj text define -k t";
    let patch = |mode, boxes: &[&str], wires: &[(usize, usize, usize, usize)]| {
        let mut p = patch(mode, boxes, wires);
        p.nodes[0].body = ["set", "foo", "3", "\\;", "5", "\\;"]
            .map(String::from)
            .to_vec();
        p
    };
    for mode in PD_MODES {
        let get = [define, "obj text get t", "obj list trim", "obj + 1"];
        let wires = [(1, 0, 2, 0), (2, 0, 3, 0)];
        let q = spread_main_lists(&patch(mode, &get, &wires));
        let foo = "+: no method for 'foo'".to_string();
        assert_eq!(posts(&q), [("route foo:0".to_string(), foo)], "{mode:?}");
        let mut written = get.to_vec();
        written.push("obj text set t");
        let q = spread_main_lists(&patch(mode, &written, &wires));
        assert_eq!(named_posts(&q), ["makefilename +: no method for '%s'"]);
        // `text sequence` sends a line as a list.
        let seq = [define, "obj text sequence t", "obj metro 100"];
        let q = spread_main_lists(&patch(mode, &seq, &[(1, 0, 2, 0)]));
        let lines: Vec<String> = posts(&q).into_iter().map(|p| p.1).collect();
        assert!(
            lines.contains(&"metro: no method for 'symbol'".to_string()),
            "{mode:?}: {lines:?}"
        );
        assert!(feeds(&q, 2, 1).contains(&"unpack s f:1".to_string()));
    }
}

/// Words gathered in a loop make more lists than are told apart: the walk ends, no name kept.
#[test]
fn a_list_of_words_built_in_a_loop_is_bounded() {
    let mut boxes: Vec<String> = ["obj list append", "obj list trim", "obj + 1"]
        .map(String::from)
        .to_vec();
    let mut wires = vec![(0, 0, 0, 1), (0, 0, 1, 0), (1, 0, 2, 0)];
    for k in 0..6 {
        boxes.push(format!("msg list w{k} x{k}"));
        wires.push((3 + k, 0, 0, 0));
    }
    let boxes: Vec<&str> = boxes.iter().map(String::as_str).collect();
    for mode in PD_MODES {
        let q = spread_main_lists(&patch(mode, &boxes, &wires));
        assert_eq!(named_posts(&q), ["makefilename +: no method for '%s'"]);
    }
}

#[test]
fn a_control_class_source_without_a_list_is_left_alone() {
    let sources: [Source; 3] = [
        (&["msg 3 \\, bang"], &[], (0, 0)),
        (&["obj loadbang"], &[], (0, 0)),
        (&["msg 3 5", "obj unpack f f"], &[(0, 0, 1, 0)], (1, 0)),
    ];
    // `list trim` sends the message `gain 0.5`, no list: a post, for `int` in its own lowering.
    let trimmed: Source = (
        &["obj loadbang", "obj list append gain 0.5", "obj list trim"],
        &[(0, 0, 1, 0), (1, 0, 2, 0)],
        (2, 0),
    );
    for (class, name) in CTL {
        for mode in PD_MODES {
            let p = into_box(mode, trimmed, class, 0);
            let q = spread_main_lists(&p);
            if name == "int" {
                assert_eq!(q, p, "{mode:?} {class}");
                continue;
            }
            let line = format!("{name}: no method for 'gain'");
            assert_eq!(posts(&q), [("route gain:0".to_string(), line)], "{mode:?}");
        }
        let hv = into_box(CompatMode::Hvcc, trimmed, class, 0);
        assert_eq!(spread_main_lists(&hv), hv, "hvcc {class}");
    }
    for (boxes, wires, (s, o)) in sources {
        for (class, _) in CTL {
            let obj = format!("obj {class}");
            let mut b = boxes.to_vec();
            b.push(&obj);
            let mut w = wires.to_vec();
            w.push((s, o, boxes.len(), 0));
            for mode in PD_MODES {
                let p = patch(mode, &b, &w);
                assert_eq!(spread_main_lists(&p), p, "{mode:?} {class} {boxes:?}");
            }
        }
    }
    // A word is a post, for `int` in its own lowering.
    for (class, name) in CTL {
        let boxes = ["msg gain 0.5", &format!("obj {class}")];
        for mode in PD_MODES {
            let p = patch(mode, &boxes, &[(0, 0, 1, 0)]);
            let q = spread_main_lists(&p);
            if name == "int" {
                assert_eq!(q, p, "{mode:?} {class}");
                continue;
            }
            let line = format!("{name}: no method for 'gain'");
            assert_eq!(posts(&q), [("route gain:0".to_string(), line)], "{mode:?}");
            assert_eq!(feeds(&q, 1, 0), ["route gain:1"], "{mode:?} {class}");
        }
        let hv = patch(CompatMode::Hvcc, &boxes, &[(0, 0, 1, 0)]);
        assert_eq!(spread_main_lists(&hv), hv, "hvcc {class}");
    }
}

/// `[msg]` into inlet `k` of `obj`: the posts, what feeds the inlet, and that the rewrite is done once and in the pd
/// modes alone.
fn sent_into(mode: CompatMode, msg: &str, obj: &str, k: usize) -> (Vec<String>, Vec<String>) {
    let boxes = [format!("msg {msg}"), format!("obj {obj}")];
    let boxes = [boxes[0].as_str(), boxes[1].as_str()];
    let p = patch(mode, &boxes, &[(0, 0, 1, k)]);
    let q = spread_main_lists(&p);
    assert_eq!(spread_main_lists(&q), q, "{mode:?} {msg} {obj}: once");
    let hv = patch(CompatMode::Hvcc, &boxes, &[(0, 0, 1, k)]);
    assert_eq!(spread_main_lists(&hv), hv, "hvcc {msg} {obj}");
    let lines = posts(&q).into_iter().map(|(_, line)| line).collect();
    (lines, feeds(&q, 1, k))
}

/// The main inlet: a word and a symbol are posts under Pd's class name, a method goes on.
#[test]
fn a_main_inlet_posts_a_selector_its_class_has_no_method_for() {
    for mode in PD_MODES {
        for (obj, class) in [
            ("+ 1", "+"),
            ("mtof", "mtof"),
            ("clip 0 1", "clip"),
            ("change", "change"),
            ("random 10", "random"),
            ("line 0 10", "line"),
            ("timer", "timer"),
            ("makenote 100 50", "makenote"),
            ("poly 2 1", "poly"),
            ("bag", "bag"),
            ("v x", "value"),
            ("tgl 15 0 empty empty empty 17 7 0 10 -1 -1 -1 0 1", "tgl"),
        ] {
            let (lines, into) = sent_into(mode, "foo 3 \\, symbol a \\, 5", obj, 0);
            let want = ["foo", "symbol"].map(|w| format!("{class}: no method for '{w}'"));
            assert_eq!(lines, want, "{mode:?} {obj}");
            assert_eq!(into, ["route foo symbol:2"], "{mode:?} {obj}");
        }
        for (obj, method) in [
            ("change", "set 3"),
            ("random 10", "seed 3"),
            ("del 10", "stop"),
            ("line 0 10", "set 3"),
            ("timer", "tempo 1 msec"),
            ("poly 2 1", "resize 3"),
            ("bag", "flush"),
            ("pipe 10", "flush"),
            ("value x", "symbol2 y"),
            ("spigot 1", "foo 3"),
            ("tgl 15 0 empty empty empty 17 7 0 10 -1 -1 -1 0 1", "set 1"),
        ] {
            let (lines, into) = sent_into(mode, method, obj, 0);
            assert!(lines.is_empty(), "{mode:?} {obj} {method}: {lines:?}");
            assert_eq!(into, [format!("[{method}(")], "{mode:?} {obj}");
        }
    }
}

/// `delay`'s own lowering posts `symbol`, so an edge that brings no other word stays.
#[test]
fn a_delay_is_guarded_from_every_word_but_symbol() {
    for mode in PD_MODES {
        for msg in ["symbol abc", "symbol"] {
            let (lines, into) = sent_into(mode, msg, "del 10", 0);
            assert!(lines.is_empty(), "{mode:?} {msg}");
            assert_eq!(into, [format!("[{msg}(")], "{mode:?}");
        }
        for msg in ["foo", "foo 3"] {
            let (lines, _) = sent_into(mode, msg, "del 10", 0);
            assert_eq!(lines, ["delay: no method for 'foo'"], "{mode:?} {msg}");
        }
    }
}

/// A list method reads the symbol: `pipe`'s float slot as 0, `expr`'s number variable with a post and an output.
#[test]
fn a_symbol_into_pipe_and_expr_runs_their_list_method() {
    for mode in PD_MODES {
        let (lines, into) = sent_into(mode, "symbol abc", "pipe 10", 0);
        assert!(lines.is_empty(), "{mode:?}");
        assert_eq!(into, ["route symbol:1", "[0("], "{mode:?}");
        let (_, into) = sent_into(mode, "symbol abc", "pipe s 10", 0);
        assert_eq!(into, ["[symbol abc("], "{mode:?}");
        let (lines, into) = sent_into(mode, "symbol abc", "expr \\$f1 + \\$f2", 0);
        assert_eq!(lines, ["expr: type mismatch for inlet 1"], "{mode:?}");
        assert_eq!(into, ["route symbol:1", "t b b:0"], "{mode:?}");
        // No variable reads the inlet: the bang alone.
        let (lines, into) = sent_into(mode, "symbol abc", "expr \\$f2", 0);
        assert!(lines.is_empty(), "{mode:?}");
        assert_eq!(into, ["route symbol:1", "[bang("], "{mode:?}");
    }
}

/// The right inlets: a `floatinlet_new` one posts a list, one that calls a method takes its first atom, `timer`'s
/// takes a bang alone.
#[test]
fn a_right_inlet_posts_what_its_type_is_not() {
    let float = |w: &str| format!("inlet: expected 'float' but got '{w}'");
    for mode in PD_MODES {
        for (obj, k) in [
            ("+ 1", 1),
            ("swap 1", 1),
            ("clip 0 1", 2),
            ("line 0 10", 2),
            ("makenote 1 2", 2),
            ("spigot", 1),
            ("pipe 0 0 10", 1),
            ("pipe 0 0 10", 2),
            ("pipe 10", 1),
        ] {
            let msg = "2 60 \\, bang \\, foo 3 \\, symbol a";
            let (lines, into) = sent_into(mode, msg, obj, k);
            let want = ["list", "bang", "foo", "symbol"].map(float);
            assert_eq!(lines, want, "{mode:?} {obj} {k}");
            let route = "route float list bang foo symbol";
            let want = [format!("{route}:5"), format!("{route}:0")];
            assert_eq!(into, want, "{mode:?} {obj} {k}");
        }
        for obj in ["metro 10", "del 10", "line 0 10"] {
            let (lines, into) = sent_into(mode, "2 60 \\, foo 3", obj, 1);
            assert_eq!(lines, ["foo"].map(float), "{mode:?} {obj}");
            let route = "route float list foo";
            let want = [
                format!("{route}:3"),
                format!("{route}:0"),
                "unpack f:0".into(),
            ];
            assert_eq!(into, want, "{mode:?} {obj}");
        }
        // `expr`'s own lowering takes a list's first atom.
        let (lines, into) = sent_into(mode, "2 60 \\, foo 3", "expr \\$f1 + \\$f2", 1);
        assert_eq!(lines, ["foo"].map(float), "{mode:?}");
        assert_eq!(into, ["route foo:1"], "{mode:?}");
        let (lines, _) = sent_into(mode, "2 60 \\, 3 \\, foo", "timer", 1);
        let want =
            ["float", "list", "foo"].map(|w| format!("inlet: expected 'bang' but got '{w}'"));
        assert_eq!(lines, want, "{mode:?}");
        // An inlet of another type is left to the box's lowering.
        for obj in ["pipe s s 10", "expr \\$f1 + \\$s2"] {
            let (lines, into) = sent_into(mode, "foo 3", obj, 1);
            assert!(lines.is_empty(), "{mode:?} {obj}");
            assert_eq!(into, ["[foo 3("], "{mode:?} {obj}");
        }
    }
}

#[test]
fn a_float_inlet_whose_source_sends_floats_is_left_alone() {
    let sources: [Source; 7] = [
        (&["msg 3"], &[], (0, 0)),
        (&["obj f"], &[], (0, 0)),
        (&["obj * 2"], &[], (0, 0)),
        // The host's own bang changes nothing there, so it costs no box.
        (&["obj r x"], &[], (0, 0)),
        (&["msg 3", "obj s x", "obj r x"], &[(0, 0, 1, 0)], (2, 0)),
        (&["msg 3", "obj sel 1"], &[(0, 0, 1, 0)], (1, 1)),
        (&["msg foo 3", "obj route foo"], &[(0, 0, 1, 0)], (1, 0)),
    ];
    for (boxes, wires, (s, o)) in sources {
        let mut b = boxes.to_vec();
        b.push("obj + 1");
        let mut w = wires.to_vec();
        w.push((s, o, boxes.len(), 1));
        for mode in PD_MODES {
            let p = patch(mode, &b, &w);
            assert_eq!(spread_main_lists(&p), p, "{mode:?} {boxes:?}");
        }
    }
    // The patch's own bang is posted: through the receive, and out of `sel`'s match.
    let bangs: [Source; 2] = [
        (&["msg bang", "obj s x", "obj r x"], &[(0, 0, 1, 0)], (2, 0)),
        (&["msg 3", "obj sel 1"], &[(0, 0, 1, 0)], (1, 0)),
    ];
    for (boxes, wires, (s, o)) in bangs {
        let mut b = boxes.to_vec();
        b.push("obj + 1");
        let mut w = wires.to_vec();
        w.push((s, o, boxes.len(), 1));
        for mode in PD_MODES {
            let q = spread_main_lists(&patch(mode, &b, &w));
            let line = "inlet: expected 'float' but got 'bang'".to_string();
            assert_eq!(posts(&q), [("route bang:0".to_string(), line)], "{mode:?}");
        }
    }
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
