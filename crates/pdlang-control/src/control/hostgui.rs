//! `-fhost-gui`'s control part (docs/DESIGN-host-gui.md sections 2 and 4): the listed boxes of the patch being
//! lowered, the keep-set of `desugar_gui`'s drop passes, and each listed box's display entry on the run-time queue.
//!
//! The lowering computes the box table from the patch's files (`lower/abi/hostgui.rs`) and hands it to this layer
//! through the build's [`super::HostOpts::gui_boxes`], each entry with its node in the loaded patch. Without the flag
//! the list is empty, so every function here returns nothing and no plan, pass or layout changes.

use crate::control::queue::QGui;
use crate::control::vu::VU_START;
use crate::control::{float_obj_value, host_opts, HashSet, Patch, QSim};

#[cfg(test)]
#[path = "hostgui/hostgui_tests.rs"]
mod hostgui_tests;

/// `PDLANG_BOX_IN`: the box takes a user action from the host.
const BOX_IN: u32 = 1;
/// `PDLANG_BOX_OUT`: the box reports its displayed value to the host.
const BOX_OUT: u32 = 2;

/// One entry of the `-fhost-gui` box table, as the control layer sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct GuiBox {
    /// The entry's index in the table (`pdlang_box_info`).
    pub index: u32,
    /// The box's node in the loaded patch (the indices `desugar_gui` keeps); `None` when the lowering has none.
    pub node: Option<usize>,
    /// The class's canonical name (`tgl` for a `toggle`).
    pub cls: &'static str,
    /// `PDLANG_BOX_IN` (1) | `PDLANG_BOX_OUT` (2).
    pub flags: u32,
    /// The clip of a host float, from the box's record ([`gui_input_clip`], `HostOpts::set_gui_record`): `lo..=hi`,
    /// or `None` (not clipped, or no record given).
    pub clip: Option<(f32, f32)>,
    /// A host float is truncated to an integer before the clip (a radio).
    pub trunc: bool,
    /// The value the box's value object starts at, from its record ([`gui_start_value`]); `None`: the lowering's.
    pub start: Option<f32>,
}

/// A clip's bounds are finite ([`gui_input_clip`] makes them from finite record values), never NaN.
impl Eq for GuiBox {}

/// The listed boxes of the build on this thread: [`super::HostOpts::gui_boxes`] under `-fhost-gui`, none otherwise.
pub(crate) fn listed_gui_boxes() -> std::sync::Arc<Vec<GuiBox>> {
    let o = host_opts();
    if o.host_gui {
        o.gui_boxes
    } else {
        Default::default()
    }
}

/// The classes whose displayed value the queue reports ([`QSim::gui_cells`]; a `bng`'s bangs): their listed boxes
/// are kept. Every other listed box (`msg`, `symbolatom`, `listbox`, `knob`) is lowered, refused or dropped as
/// without the flag.
const DISPLAYED: &[&str] = &[
    "bng",
    "hsl",
    "vsl",
    "nbx",
    "hradio",
    "vradio",
    "hdl",
    "vdl",
    "floatatom",
    "tgl",
    "vu",
];

/// The classes whose user action the queue lowers ([`QSim::gui_input_targets`]). Every other listed IN box
/// (`symbolatom`, `listbox`, `knob`) has no input target: `pdlang_gui_input` answers 0 for it.
const INPUT: &[&str] = &[
    "bng",
    "hsl",
    "vsl",
    "nbx",
    "hradio",
    "vradio",
    "hdl",
    "vdl",
    "floatatom",
    "tgl",
    "msg",
];

/// The first edge of `p` out of outlet `o` of node `s`: its destination node.
fn out_of(p: &Patch, s: usize, o: usize) -> Option<usize> {
    p.edges
        .iter()
        .find(|e| e.src_node == s && e.src_outlet == o)
        .map(|e| e.dst_node)
}

/// Is `n` the object `name` with exactly the symbol arguments `args`?
fn is_obj(n: &crate::control::Node, name: &str, args: &[&str]) -> bool {
    use crate::control::{Arg, NodeKind};
    n.kind == NodeKind::Object
        && n.name == name
        && n.args.len() == args.len()
        && n.args
            .iter()
            .zip(args)
            .all(|(a, s)| matches!(a, Arg::Sym(x) if x == s))
}

/// An old dial's graph in `p` (`desugar/dial.rs` `lower_pd_dials`) whose entry node (the box's node) is `node`: the
/// dial's `[route bang float ...]`, which takes its inlet's messages, and its `ON` `[f]`, Pd's `x_on`. Without the
/// init flag the route is at the box's node, with it a `loadbang`; either bangs the dial's `[t b b]` `T` from its
/// outlet 0, whose outlet 0 bangs `ON`.
fn dial_parts(p: &Patch, node: usize) -> Option<(usize, usize)> {
    const ROUTE: &[&str] = &[
        "bang",
        "float",
        "set",
        "single_change",
        "double_change",
        "list",
    ];
    let n = p.node(node)?;
    if !(is_obj(n, "route", ROUTE) || is_obj(n, "loadbang", &[])) {
        return None;
    }
    let t =
        out_of(p, node, 0).filter(|&t| p.node(t).is_some_and(|x| is_obj(x, "t", &["b", "b"])))?;
    let on = out_of(p, t, 0).filter(|&o| p.node(o).is_some_and(|x| x.name == "f"))?;
    let route = p
        .edges
        .iter()
        .filter(|e| e.dst_node == t && e.dst_inlet == 0 && e.src_outlet == 0)
        .map(|e| e.src_node)
        .find(|&r| p.node(r).is_some_and(|x| is_obj(x, "route", ROUTE)))?;
    Some((route, on))
}

/// The node of `p` (the desugared patch, before the queue's expansion) whose cell is listed box `b`'s displayed
/// value, where the lowering moved it off the box's node: a `bng`'s bang counter ([`lower_listed_bngs`]: the `[f]`
/// its `[t b b]`'s right outlet steps), an old dial's `ON` ([`dial_parts`]), and a `tgl` with its init flag
/// ([`lower_listed_tgls`]: the box's node is its `loadbang`, which sends the mirror into the `[t f f]` that sets
/// the value). Every other box: its own node. `None` when `p` holds no such node.
pub(crate) fn gui_value_node(p: &Patch, b: &GuiBox) -> Option<usize> {
    let node = b.node?;
    let n = p.node(node)?;
    match b.cls {
        "bng" => is_obj(n, "t", &["b", "b"])
            .then(|| out_of(p, node, 1))
            .flatten()
            .filter(|&c| p.node(c).is_some_and(|x| x.name == "f")),
        "hdl" | "vdl" => dial_parts(p, node).map(|(_, on)| on),
        "tgl" if is_obj(n, "loadbang", &[]) => {
            let mirror = out_of(p, node, 0)?;
            let tf = out_of(p, mirror, 0)?;
            out_of(p, tf, 1).filter(|&v| p.node(v).is_some_and(|x| x.name == "f"))
        }
        _ => Some(node),
    }
}

/// The listed boxes whose user action the queue lowers ([`INPUT`], with a node); empty without the flag.
pub(crate) fn input_gui_boxes() -> Vec<GuiBox> {
    listed_gui_boxes()
        .iter()
        .filter(|b| b.flags & BOX_IN != 0 && INPUT.contains(&b.cls) && b.node.is_some())
        .cloned()
        .collect()
}

/// The nodes of the listed boxes whose value is reported ([`DISPLAYED`]); empty without the flag.
pub(crate) fn displayed_gui_nodes() -> HashSet<usize> {
    listed_gui_boxes()
        .iter()
        .filter(|b| b.flags & BOX_OUT != 0 && DISPLAYED.contains(&b.cls))
        .filter_map(|b| b.node)
        .collect()
}

/// The nodes of `p` that `desugar_gui`'s drop passes keep under `-fhost-gui` (docs/DESIGN-host-gui.md section 4,
/// "-Wdropped-box and -Wnever-fires under the flag"): every listed box whose value is reported
/// ([`displayed_gui_nodes`]) and every node a chain from one reaches. A `bng` or old dial is kept only once its
/// lowering for the flag took it ([`gui_value_node`]: a counted `bng`, a dial's graph); one it did not take (a `bng`
/// with its names, a dial with no outgoing connection) is dropped or refused as without the flag. Empty without the
/// flag.
pub(crate) fn gui_keep_set(p: &Patch) -> HashSet<usize> {
    let mut keep: HashSet<usize> = HashSet::new();
    let mut todo: Vec<usize> = listed_gui_boxes()
        .iter()
        .filter(|b| b.flags & BOX_OUT != 0 && DISPLAYED.contains(&b.cls))
        .filter(|b| !matches!(b.cls, "bng" | "hdl" | "vdl") || gui_value_node(p, b).is_some())
        .filter_map(|b| b.node)
        .filter(|n| p.node(*n).is_some())
        .collect();
    while let Some(n) = todo.pop() {
        if keep.insert(n) {
            todo.extend(
                p.edges
                    .iter()
                    .filter(|e| e.src_node == n)
                    .map(|e| e.dst_node),
            );
        }
    }
    keep
}

/// libpd / pdlang mode under `-fhost-gui`: each listed `tgl` whose names `desugar_gui` cleared (its sends and receives
/// are generated boxes; the init lowering leaves a listed `tgl` to this pass), rewritten as Pd's toggle (src/g_toggle.c) built of
/// queue boxes, so its value cell is Pd's `x_on` (tgl.pd's `[f 1]`, the lowering without the flag, holds the value
/// the next bang sends, not the one shown, and has no `set`):
///
/// ```text
/// in -> [route bang set]  0 -> [f on] (the box's index) -> [== 0] -> [* nonzero] -> [t f f]  1 -> [f] inlet 1, 0 -> out
///                         1 -> [f] inlet 1                                   (toggle_bang)
///                         2 -> [t f f]  1 -> [f] inlet 1, 0 -> out           (toggle_float / toggle_fout)
/// ```
///
/// `on` is the creation value (`toggle_new`: the record's value when its init flag is set, else 0) and `nonzero`
/// `x_nonzero` (the record's, 1 when absent or 0). `set f` is `toggle_set` (the value, no output).
///
/// With the init flag (`toggle_loadbang`: `toggle_fout` of the current value at load) the box's node becomes a
/// `loadbang` (keeping the box's place in Pd's load order, as `lower_iemgui_init`'s does) that sends a mirror `[f on]`,
/// set wherever `[f on]` is, into the `[t f f]`; `[f on]` moves to a new node ([`gui_value_node`] finds it).
///
/// A listed `tgl` whose send name is its receive name (`desugar_gui` leaves its names to it) gets them here: a
/// generated `[receive NAME]` into the route and a `[send NAME]` after the outlet, both tagged with the box as
/// `desugar_gui`'s are (so the receive binds at the box's place). `iemgui_verify_snd_ne_rcv` has cleared its
/// `x_put_in2out` (src/g_all_guis.c:201-209), so a float into it only sets (route outlet 2 -> `[f]` inlet 1), and the
/// user action enters at its own `[route bang]` (bang: the click; a float: `toggle_fout`, set and output), which
/// [`with_gui_sources`] wires the host to. A patch without a listed `tgl` is returned unchanged.
pub(crate) fn lower_listed_tgls(patch: Patch) -> Patch {
    use crate::control::{Arg, Edge, Node, NodeKind};
    if !patch.compat.follows_pd() {
        return patch;
    }
    let boxes = listed_gui_boxes();
    let name = |n: &Node, i: usize| match n.args.get(i) {
        Some(Arg::Sym(s)) => Some(s.clone()),
        _ => None,
    };
    let tgls: Vec<usize> = boxes
        .iter()
        .filter(|b| b.cls == "tgl")
        .filter_map(|b| b.node)
        .filter(|&i| {
            patch.node(i).is_some_and(|n| {
                n.kind == NodeKind::Object
                    && n.name == "tgl"
                    && name(n, 2).is_some()
                    && name(n, 2) == name(n, 3)
                    && !name(n, 2).is_some_and(|s| s.contains(['$', '\\', ' ']))
            })
        })
        .collect();
    if tgls.is_empty() {
        return patch;
    }
    let mut p = patch;
    let mut next = p.nodes.iter().map(|n| n.index + 1).max().unwrap_or(0);
    let obj = |index: usize, name: &str, args: Vec<Arg>| Node {
        index,
        kind: NodeKind::Object,
        name: name.to_string(),
        args,
        body: Vec::new(),
    };
    let wire = |s: usize, o: usize, d: usize, i: usize| Edge {
        src_node: s,
        src_outlet: o,
        dst_node: d,
        dst_inlet: i,
    };
    for t in tgls {
        let at = p.nodes.iter().position(|n| n.index == t).expect("tgl node");
        let a = p.nodes[at].args.clone();
        let num = |i: usize| match a.get(i) {
            Some(Arg::Num(v)) => *v as f32,
            _ => 0.0,
        };
        let nonzero_arg = if a.len() >= 14 { num(13) } else { 1.0 };
        let nonzero = if nonzero_arg != 0.0 { nonzero_arg } else { 1.0 };
        let init = (num(1) as i32) & 1 != 0;
        let on = if init && num(12) != 0.0 {
            nonzero_arg
        } else {
            0.0
        };
        // With the init flag the box's node is the `loadbang` that sends its value at load (it keeps the box's place
        // in Pd's load order, as `lower_iemgui_init`'s does) and the value moves to a new node; without it the value
        // stays at the box's node.
        let v = if init {
            next += 1;
            next - 1
        } else {
            t
        };
        let (route, eq, mul, tb, tf) = (next, next + 1, next + 2, next + 3, next + 4);
        next += 5;
        // send == receive: the box's names as generated boxes, wired as `desugar_gui` wires a GUI's (rewired below
        // with the box's other wires), and the user action's own entry
        let same = name(&p.nodes[at], 2).filter(|s| s != "empty");
        let mut added = vec![route, eq, mul, tb, tf];
        if let Some(s) = &same {
            let (r, snd, act) = (next, next + 1, next + 2);
            next += 3;
            let tag = |class: &str| Node {
                index: 0,
                kind: NodeKind::Object,
                name: class.to_string(),
                args: vec![Arg::Sym(s.clone())],
                body: vec![
                    crate::control::GUI_GEN_TAG.to_string(),
                    "tgl".to_string(),
                    t.to_string(),
                ],
            };
            p.nodes.push(Node {
                index: r,
                ..tag("receive")
            });
            p.nodes.push(Node {
                index: snd,
                ..tag("send")
            });
            p.nodes
                .push(obj(act, "route", vec![Arg::Sym("bang".into())]));
            p.edges.push(wire(r, 0, t, 0));
            p.edges.push(wire(t, 0, snd, 0));
            p.edges.push(wire(act, 0, t, 0));
            p.edges.push(wire(act, 1, tf, 0));
            added.extend([r, snd, act]);
        }
        if init {
            p.nodes[at] = obj(t, "loadbang", Vec::new());
            p.nodes.push(obj(v, "f", vec![Arg::Num(on as f64)]));
        } else {
            p.nodes[at] = obj(t, "f", vec![Arg::Num(on as f64)]);
        }
        p.nodes.push(obj(
            route,
            "route",
            vec![Arg::Sym("bang".into()), Arg::Sym("set".into())],
        ));
        p.nodes.push(obj(eq, "==", vec![Arg::Num(0.0)]));
        p.nodes.push(obj(mul, "*", vec![Arg::Num(nonzero as f64)]));
        let ff = || vec![Arg::Sym("f".into()), Arg::Sym("f".into())];
        p.nodes.push(obj(tb, "t", ff()));
        p.nodes.push(obj(tf, "t", ff()));
        // The box's wires: what fed it now feeds the route; what it fed is fed from both triggers' left outlets.
        let mut edges = Vec::with_capacity(p.edges.len() + 12);
        for e in &p.edges {
            if e.dst_node == t {
                edges.push(wire(e.src_node, e.src_outlet, route, 0));
            } else if e.src_node == t {
                edges.push(wire(tb, 0, e.dst_node, e.dst_inlet));
                edges.push(wire(tf, 0, e.dst_node, e.dst_inlet));
            } else {
                edges.push(e.clone());
            }
        }
        // a float into the box: `toggle_float`, set and output, or only set with `x_put_in2out` cleared
        let float_in = if same.is_some() {
            wire(route, 2, v, 1)
        } else {
            wire(route, 2, tf, 0)
        };
        edges.extend([
            wire(route, 0, v, 0),
            wire(route, 1, v, 1),
            float_in,
            wire(v, 0, eq, 0),
            wire(eq, 0, mul, 0),
            wire(mul, 0, tb, 0),
            wire(tb, 1, v, 1),
            wire(tf, 1, v, 1),
        ]);
        if init {
            // `toggle_loadbang`: `toggle_fout` of the value the box holds at load (an earlier `loadbang` may have set
            // it): a mirror `[f]` set wherever the value is, sent into `[t f f]` by the box's `loadbang`.
            let mirror = next;
            next += 1;
            p.nodes.push(obj(mirror, "f", vec![Arg::Num(on as f64)]));
            let sets: Vec<Edge> = edges
                .iter()
                .filter(|e| e.dst_node == v && e.dst_inlet == 1)
                .map(|e| wire(e.src_node, e.src_outlet, mirror, 1))
                .collect();
            edges.extend(sets);
            edges.extend([wire(t, 0, mirror, 0), wire(mirror, 0, tf, 0)]);
            added.extend([v, mirror]);
        }
        p.edges = edges;
        if let Some(m) = p.nesting.get(&t).cloned() {
            for k in added {
                p.nesting.insert(k, m);
            }
        }
    }
    p
}

/// The clip of a listed box's host float (docs/DESIGN-host-gui.md section 3, "Clipping"), from its record `n` as Pd's
/// creator reads it: a slider's range, min..max in either order after `slider_check_minmax`'s fix of a log range
/// (src/g_slider.c:292-315; the defaults 0..127 of a record `slider_new` does not read, 672-760), and a radio's
/// cells 0..number-1 (`radio_donew`'s number, 1..=128, default 8, src/g_radio.c:606-670) or an old dial's, truncated
/// first (`true`). `None` for the classes a host float is not clipped in (`nbx`, `floatatom`, `tgl`, `msg`) and the
/// `bng`, which takes none.
pub(crate) fn gui_input_clip(cls: &str, n: &crate::control::Node) -> (Option<(f32, f32)>, bool) {
    use crate::control::Arg;
    let num = |i: usize| match n.args.get(i) {
        Some(Arg::Num(v)) => *v,
        _ => 0.0,
    };
    match cls {
        "hsl" | "vsl" => {
            let (min, max) = slider_min_max(n);
            // `x_min` / `x_max` are doubles; the value the knob reaches is their t_float
            let (lo, hi) = (min.min(max) as f32, min.max(max) as f32);
            (Some((lo, hi)), false)
        }
        "hradio" | "vradio" => {
            let number = if n.args.len() == 15 {
                (num(3) as i32).clamp(1, 128)
            } else {
                8
            };
            (Some((0.0, (number - 1) as f32)), true)
        }
        // an old dial's cells as its lowering reads them (`dial_record`; a record it does not read is not lowered)
        "hdl" | "vdl" => match crate::control::desugar::dial::dial_record(n) {
            Some(d) => (Some((0.0, (d.cells - 1) as f32)), true),
            None => (None, false),
        },
        _ => (None, false),
    }
}

/// The class of a listed IN box's input source ([`with_gui_sources`]): a name no library or Pd class has, so the
/// queue's expansion leaves the box as it is and no class check, receiver or send reads it.
pub(crate) const GUI_SOURCE: &str = "@gui input";

/// `-fhost-gui`, before the queue's expansion (`build_queue.rs` `bq_graph`): `p` with one source box per listed IN
/// box whose user action the queue lowers ([`input_gui_boxes`]), a [`GUI_SOURCE`] box of the box's table index wired
/// into the box's inlet, so the expansion connects it to whatever takes that inlet (a slider's value object, a
/// `floatatom`'s `f`; a listed `tgl`'s `[route bang set]`, [`lower_listed_tgls`]) and the box's input target sends
/// out of it ([`QSim::gui_input_targets`]). Nothing sends into a source. `None` when there is no such box (every
/// build without the flag).
pub(crate) fn with_gui_sources(p: &Patch) -> Option<Patch> {
    use crate::control::{Arg, Edge, Node, NodeKind};
    let boxes: Vec<GuiBox> = input_gui_boxes()
        .into_iter()
        .filter(|b| b.node.is_some_and(|n| p.node(n).is_some()))
        .collect();
    if boxes.is_empty() {
        return None;
    }
    let mut out = p.clone();
    let mut next = p.nodes.iter().map(|n| n.index + 1).max().unwrap_or(0);
    for b in boxes {
        let node = b.node.expect("a node");
        // A listed `tgl` lowered as Pd's toggle takes its inlet's messages at the generated `[route bang set]` that
        // feeds its `[f]` ([`lower_listed_tgls`]); every other box at its own inlet, while its node is the box's
        // value object (`desugar_gui`: `float` for an IEM GUI, `f` for a `floatatom`), the `msg` box, a listed
        // `bng`'s `[t b b]` ([`lower_listed_bngs`]) or an old dial's route ([`dial_parts`]). A float GUI with its init
        // flag set is moved to other nodes by the init lowering (`lower_iemgui_init`) and takes no input yet.
        let entry = if b.cls == "tgl" {
            let Some(v) = gui_value_node(p, &b) else {
                continue;
            };
            p.edges
                .iter()
                .find(|e| {
                    e.dst_node == v
                        && e.dst_inlet == 0
                        && e.src_outlet == 0
                        && e.src_node > v
                        && p.node(e.src_node).is_some_and(|r| {
                            r.name == "route"
                                && matches!(r.args.as_slice(), [Arg::Sym(x), Arg::Sym(y)] if x == "bang" && y == "set")
                        })
                })
                .map(|e| e.src_node)
                .map(|main| {
                    // a tgl with send == receive: the user action's own `[route bang]` into the route
                    p.edges
                        .iter()
                        .find(|e| {
                            e.dst_node == main
                                && e.dst_inlet == 0
                                && e.src_outlet == 0
                                && p.node(e.src_node).is_some_and(|r| {
                                    r.name == "route"
                                        && matches!(r.args.as_slice(), [Arg::Sym(x)] if x == "bang")
                                })
                        })
                        .map_or(main, |e| e.src_node)
                })
        } else if b.cls == "bng" {
            gui_value_node(p, &b).map(|_| node)
        } else if matches!(b.cls, "hdl" | "vdl") {
            dial_parts(p, node).map(|(route, _)| route)
        } else {
            let value = if b.cls == "msg" {
                "msg"
            } else if b.cls == "floatatom" {
                "f"
            } else {
                "float"
            };
            p.node(node).filter(|n| n.name == value).map(|n| n.index)
        };
        let Some(entry) = entry else {
            continue;
        };
        out.nodes.push(Node {
            index: next,
            kind: NodeKind::Object,
            name: GUI_SOURCE.to_string(),
            args: vec![Arg::Num(b.index as f64)],
            body: Vec::new(),
        });
        out.edges.push(Edge {
            src_node: next,
            src_outlet: 0,
            dst_node: entry,
            dst_inlet: 0,
        });
        if let Some(m) = p.nesting.get(&entry).cloned() {
            out.nesting.insert(next, m);
        }
        next += 1;
    }
    (out.nodes.len() > p.nodes.len()).then_some(out)
}

/// A slider record's `x_min` / `x_max` as `slider_new` sets them (src/g_slider.c:672-760): the record's min and max
/// (the defaults 0 and 127 for a record it does not read), after `slider_check_minmax`'s fix of a log range
/// (292-315).
fn slider_min_max(n: &crate::control::Node) -> (f64, f64) {
    use crate::control::Arg;
    let num = |i: usize| match n.args.get(i) {
        Some(Arg::Num(v)) => *v,
        _ => 0.0,
    };
    let (mut min, mut max, log) = if matches!(n.args.len(), 17 | 18) {
        (num(2), num(3), num(4) as i32 != 0)
    } else {
        (0.0, 127.0, false)
    };
    if log {
        if min == 0.0 && max == 0.0 {
            max = 1.0;
        }
        if max > 0.0 {
            if min <= 0.0 {
                min = 0.01 * max;
            }
        } else if min > 0.0 {
            max = 0.01 * min;
        }
    }
    (min, max)
}

/// The value a listed box's value object starts at under `-fhost-gui`, where it differs from the body `desugar_gui`
/// makes (`float 0`): a slider's `x_fval` at creation, `slider_getfval` of `x_val` 0, which is `x_min`
/// (src/g_slider.c:345-360; a slider of range 100..0 starts at 100). `None` for every other class. (A slider with its
/// init flag set starts at its saved value, which the init lowering sets.)
pub(crate) fn gui_start_value(cls: &str, n: &crate::control::Node) -> Option<f32> {
    matches!(cls, "hsl" | "vsl").then(|| slider_min_max(n).0 as f32)
}

/// libpd / pdlang mode under `-fhost-gui`: each listed slider whose body is still `desugar_gui`'s `float 0` starts at
/// its creation value ([`GuiBox::start`], `x_min`), the value Pd outputs on a bang and the host is shown first. A
/// patch without such a box is returned unchanged.
pub(crate) fn start_listed_sliders(patch: Patch) -> Patch {
    use crate::control::{Arg, NodeKind};
    if !patch.compat.follows_pd() {
        return patch;
    }
    let mut p = patch;
    for b in listed_gui_boxes().iter() {
        let (Some(node), Some(v)) = (b.node, b.start) else {
            continue;
        };
        if let Some(n) = p.nodes.iter_mut().find(|n| {
            n.index == node
                && n.kind == NodeKind::Object
                && n.name == "float"
                && n.args == [Arg::Num(0.0)]
        }) {
            n.args = vec![Arg::Num(v as f64)];
        }
    }
    p
}

/// The bang counter of a listed `bng` wraps at this count (an exact float), so it always moves on a bang.
const BNG_COUNT_WRAP: f64 = 8388608.0;

/// libpd / pdlang mode under `-fhost-gui`: each listed `bng` with no send / receive name left (`desugar_gui`'s name
/// pass turned them into generated boxes) rewritten so its bangs are counted (docs/DESIGN-host-gui.md section 4, a
/// `bng`'s bang counter): the box becomes `[t b b]`, a bang out of its left outlet for every message as the `bng`'s
/// expansion without the flag sends (`bng_bang2`, src/g_bang.c:230-237, 277-290), whose right outlet first steps a
/// counter `[f 0] x [+ 1] -> [mod 8388608]`, the box's value cell. The report calls the host when the count moved.
/// A patch without such a box is returned unchanged.
pub(crate) fn lower_listed_bngs(patch: Patch) -> Patch {
    use crate::control::{Arg, Edge, Node, NodeKind};
    if !patch.compat.follows_pd() {
        return patch;
    }
    let bngs: Vec<usize> = listed_gui_boxes()
        .iter()
        .filter(|b| b.cls == "bng")
        .filter_map(|b| b.node)
        .filter(|&i| {
            patch.node(i).is_some_and(|n| {
                n.kind == NodeKind::Object
                    && n.name == "bng"
                    && crate::control::msg::bng_names_empty(n)
            })
        })
        .collect();
    if bngs.is_empty() {
        return patch;
    }
    let mut p = patch;
    let mut next = p.nodes.iter().map(|n| n.index + 1).max().unwrap_or(0);
    let obj = |index: usize, name: &str, args: Vec<Arg>| Node {
        index,
        kind: NodeKind::Object,
        name: name.to_string(),
        args,
        body: Vec::new(),
    };
    let wire = |s: usize, o: usize, d: usize, i: usize| Edge {
        src_node: s,
        src_outlet: o,
        dst_node: d,
        dst_inlet: i,
    };
    for g in bngs {
        let (count, plus, wrap) = (next, next + 1, next + 2);
        next += 3;
        let at = p.nodes.iter().position(|n| n.index == g).expect("bng node");
        let b = || Arg::Sym("b".into());
        p.nodes[at] = obj(g, "t", vec![b(), b()]);
        p.nodes.push(obj(count, "f", vec![Arg::Num(0.0)]));
        p.nodes.push(obj(plus, "+", vec![Arg::Num(1.0)]));
        p.nodes
            .push(obj(wrap, "mod", vec![Arg::Num(BNG_COUNT_WRAP)]));
        p.edges.extend([
            wire(g, 1, count, 0),
            wire(count, 0, plus, 0),
            wire(plus, 0, wrap, 0),
            wire(wrap, 0, count, 1),
        ]);
        if let Some(m) = p.nesting.get(&g).cloned() {
            for k in [count, plus, wrap] {
                p.nesting.insert(k, m);
            }
        }
    }
    p
}

/// The hash of listed box `index`'s input target ([`crate::control::QTarget::host`]): a name no `[r]` can have (it
/// holds spaces), so no receiver's descriptor entry finds the target.
fn gui_input_hash(index: u32) -> u32 {
    crate::control::hv_hash_str(&format!(" gui {} ", index))
}

/// `-fhost-gui`: the input entries of the plan whose targets are `targets` (docs/DESIGN-host-gui.md section 4, "Index
/// addressing"), one per input target ([`QSim::gui_input_targets`]) in box-index order: its kind mask over 0..=`na`
/// floats and its clip ([`GuiBox::clip`]).
pub(crate) fn gui_inputs(
    targets: &[crate::control::QTarget],
    na: u32,
) -> Vec<crate::control::queue::QGuiIn> {
    let boxes = listed_gui_boxes();
    let mut out: Vec<crate::control::queue::QGuiIn> = targets
        .iter()
        .enumerate()
        .filter_map(|(k, t)| {
            let index = t.gui_in?;
            let b = boxes.iter().find(|b| b.index == index)?;
            let mask = (0..=na)
                .filter(|n| t.host_takes(*n))
                .fold(0u32, |m, n| m | 1 << n);
            Some(crate::control::queue::QGuiIn {
                index,
                target: k as u32,
                mask,
                range: b.clip,
                trunc: b.trunc,
                click: b.cls == "msg",
            })
        })
        .collect();
    out.sort_by_key(|g| g.index);
    out
}

impl<'a> QSim<'a> {
    /// `-fhost-gui`: one input target per listed IN box whose user action the queue lowers ([`input_gui_boxes`];
    /// docs/DESIGN-host-gui.md section 4, "A GUI input is a host node"), a host target whose arms are the box's
    /// set-and-output: a float into the box (a slider, `nbx`, radio, `floatatom`: their float method sets the value
    /// and outputs it through the outlet and the send name; a listed `tgl`'s `toggle_float` / `toggle_fout`,
    /// [`lower_listed_tgls`]; an old dial's `radio_float`, its `<old> 0` / `<new> 1` pairs), and for a `tgl` a bang
    /// (the click, `toggle_bang`'s flip). A `bng` takes only a bang, its click (`bng_click`: a bang out, counted,
    /// [`lower_listed_bngs`]), so a float into it is refused. A `msg` box's target takes a
    /// bang, `pdlang_box_click`'s message, and runs it as `message_click`'s float 0 into the box (src/g_text.c:487-505).
    /// A box whose arms do not build (a class the queue refuses here), or past the target budget, has no target and
    /// `pdlang_gui_input` answers 0 for it; no box refuses the plan. Without the flag: no target.
    pub(in crate::control) fn gui_input_targets(&mut self) {
        use crate::control::{QAtom, QCond, QShape, QStmt, QTarget, QE, QV};
        let na = host_opts().max_atoms;
        for b in input_gui_boxes() {
            // the box's source ([`with_gui_sources`]): what it sends reaches the box's inlet, wherever the queue's
            // expansion put it
            let Some(entry) = self
                .p
                .nodes
                .iter()
                .find(|n| {
                    n.name == GUI_SOURCE
                        && n.args.first().and_then(|a| a.as_num()) == Some(b.index as f64)
                })
                .map(|n| n.index)
            else {
                continue;
            };
            let bang = matches!(b.cls, "tgl" | "msg" | "bng");
            if self.targets_used() + na as usize + usize::from(bang)
                > crate::control::MAX_QUEUE_TARGETS
            {
                continue;
            }
            let saved = self.clone();
            self.nloc = 0;
            let hdr = self.nloc;
            self.nloc += 1;
            let built = (|| -> Result<Vec<(u32, Vec<QStmt>)>, String> {
                let mut arms = Vec::new();
                if !matches!(b.cls, "msg" | "bng") {
                    let l = self.nloc;
                    self.nloc += 1;
                    let mut a = vec![QStmt::Let(l, QE::Pay(0))];
                    self.emit(entry, 0, &[QAtom::F(QV::L(l))], &mut a, 0)?;
                    arms.push((QTarget::host_header(1), a));
                }
                if bang {
                    let mut a = Vec::new();
                    let msg = if b.cls == "msg" {
                        QAtom::F(QV::K(0.0))
                    } else {
                        QAtom::Bang
                    };
                    self.emit(entry, 0, &[msg], &mut a, 0)?;
                    arms.push((QTarget::host_header(0), a));
                }
                Ok(arms)
            })();
            let mut arms = match built {
                Ok(a) => a,
                Err(_) => {
                    *self = saved;
                    continue;
                }
            };
            let host_hdrs: Vec<u32> = arms.iter().map(|(k, _)| *k).collect();
            let mut chain = arms.pop().map(|(_, a)| a).unwrap_or_default();
            while let Some((k, a)) = arms.pop() {
                chain = vec![QStmt::If(QCond::BitsEq(QV::L(hdr), k), a, chain)];
            }
            let mut body = vec![QStmt::Let(hdr, QE::Pay(na))];
            body.extend(chain);
            self.targets.push(QTarget {
                host: Some(gui_input_hash(b.index)),
                gui_in: Some(b.index),
                shape: vec![QShape::F; na as usize],
                npay: na,
                host_bang: bang,
                host_hdrs,
                nlocals: self.nloc,
                body,
                ..QTarget::default()
            });
        }
    }

    /// The value cell of listed node `node`: the cell of the value object it is (a GUI `desugar_gui` made a `float` /
    /// `f`) or that the queue expanded it into (`__var`, whose origin is the box), allocated at the object's creation
    /// value when nothing reached it; `None` when the patch holds no such object.
    fn gui_value_cell(&mut self, node: usize) -> Option<u32> {
        if let Some(c) = self.cell_of.get(&node) {
            return Some(*c);
        }
        let init = |n: &crate::control::Node| {
            if n.name == crate::control::prims::HV_VAR {
                let v = n.args.first().and_then(|a| a.as_num()).unwrap_or(0.0);
                Some(crate::control::c_float_literal(v))
            } else {
                float_obj_value(n)
            }
        };
        let mut ks: Vec<usize> = self
            .origin
            .iter()
            .filter(|(_, (o, _))| *o == node)
            .map(|(k, _)| *k)
            .collect();
        ks.sort_unstable();
        ks.insert(0, node);
        for k in ks {
            if let Some(c) = self.cell_of.get(&k) {
                return Some(*c);
            }
            if let Some(v) = self.p.node(k).and_then(init) {
                return Some(self.cell(k, v));
            }
        }
        None
    }

    /// `-fhost-gui`: the display entries of the listed OUT boxes the queue lowers a value of (docs/DESIGN-host-gui.md
    /// section 4), in table order, and the first-call cell; their cells are allocated after every other. A box the
    /// queue reached keeps its value cell; one it never reached (nothing feeds it) gets a cell of its creation value,
    /// which nothing stores into. A listed `bng`'s entry is its bang counter ([`lower_listed_bngs`], [`QGui::bang`]).
    /// A listed box of a class whose value is not reported yet (`symbolatom`, `listbox`, `knob`) is left out. `patch`
    /// is the desugared patch the queue expanded ([`gui_value_node`] reads it). Without the flag: no entry, no cell.
    pub(in crate::control) fn gui_cells(&mut self, patch: &Patch) -> (Vec<QGui>, u32) {
        let boxes = listed_gui_boxes();
        let mut out = Vec::new();
        for b in boxes.iter().filter(|b| b.flags & BOX_OUT != 0) {
            let Some(node) = b.node else {
                continue;
            };
            let (cell, nv) = match b.cls {
                "vu" => match self.pd_vu_cell.get(&node) {
                    Some(c) => (*c, 2),
                    None => {
                        let c = self.cells.len() as u32;
                        self.cells.push(VU_START);
                        self.cells.push(VU_START);
                        self.pd_vu_cell.insert(node, c);
                        (c, 2)
                    }
                },
                // A float GUI's value object, a listed `tgl`'s `x_on` ([`lower_listed_tgls`]), an old dial's `x_on`,
                // a `bng`'s counter ([`gui_value_node`]; a float GUI the init lowering moved has none and is left
                // out).
                "bng" | "hsl" | "vsl" | "nbx" | "hradio" | "vradio" | "hdl" | "vdl"
                | "floatatom" | "tgl" => {
                    match gui_value_node(patch, b).and_then(|v| self.gui_value_cell(v)) {
                        Some(c) => (c, 1),
                        None => continue,
                    }
                }
                _ => continue,
            };
            let shown = self.cells.len() as u32;
            for k in 0..nv {
                let v = self.cells[(cell + k) as usize];
                self.cells.push(v);
            }
            let ts = self.cells.len() as u32;
            self.cells.push(0.0);
            out.push(QGui {
                index: b.index,
                cell,
                n: nv,
                shown,
                ts,
                bang: b.cls == "bng",
            });
        }
        if out.is_empty() {
            return (out, 0);
        }
        let first = self.cells.len() as u32;
        self.cells.push(0.0);
        (out, first)
    }
}
