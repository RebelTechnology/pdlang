//! `-fhost-gui`'s control part (docs/DESIGN-host-gui.md sections 2 and 4): the listed boxes of the patch being
//! lowered, the keep-set of `desugar_gui`'s drop passes, and each listed box's display entry on the run-time queue.
//!
//! The lowering computes the box table from the patch's files (`lower/abi/hostgui.rs`) and hands it to this layer
//! through the build's [`super::HostOpts::gui_boxes`], each entry with its node in the loaded patch. Without the flag
//! the list is empty, so every function here returns nothing and no plan, pass or layout changes.

use crate::control::queue::QGui;
use crate::control::vu::VU_START;
use crate::control::CellId;
use crate::control::{float_obj_value, host_opts, HashSet, Patch, QSim};
use pdlang_front::compat::HostRules;
use pdlang_front::diag;
use pdlang_front::diag::{Code, Diag};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;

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
/// are kept (an atom box only where [`lower_listed_atom_boxes`] lowers it). A listed `msg` reports nothing.
const DISPLAYED: &[&str] = &[
    "bng",
    "hsl",
    "vsl",
    "nbx",
    "hradio",
    "vradio",
    "hdl",
    "vdl",
    "knob",
    "floatatom",
    "symbolatom",
    "listbox",
    "tgl",
    "vu",
];

/// The classes whose user action the queue lowers ([`QSim::gui_input_targets`]).
const INPUT: &[&str] = &[
    "bng",
    "hsl",
    "vsl",
    "nbx",
    "hradio",
    "vradio",
    "hdl",
    "vdl",
    "knob",
    "floatatom",
    "symbolatom",
    "listbox",
    "tgl",
    "msg",
];

/// The name of a listed `listbox` on the run-time queue ([`lower_listed_atom_boxes`], [`with_gui_sources`]): a name
/// no library or Pd class has, so the queue's expansion leaves the box as it is; [`QSim::gui_listbox_q`] lowers what
/// reaches it.
pub(crate) const GUI_LISTBOX: &str = "@gui listbox";

/// The body tag of the `[t a]` that `desugar::lower_pd_list_atoms` makes of a fed pd-mode `listbox`: the class check
/// and the drop passes see a box that takes any message and outputs a list; the static schedule runs it as Pd's list
/// box (`Sim::pd_listbox`), the run-time queue as [`PD_LISTBOX`].
pub(crate) const PD_LISTBOX_TAG: &str = "@pd listbox";

/// The name of a fed pd-mode `listbox` on the run-time queue ([`with_gui_sources`]): a name no library or Pd class
/// has, so the queue's expansion leaves the box as it is; [`QSim::pd_listbox_q`] lowers what reaches it.
pub(crate) const PD_LISTBOX: &str = "@pd listbox q";

/// The most atoms a fed pd-mode `listbox` holds on the run-time queue ([`QSim::pd_listbox_q`]): the most a host
/// message holds (`--max-host-atoms`, so every list a host receive sends it fits), at least 4. A bang into the box
/// has one arm per count of floats.
fn pd_listbox_cap() -> usize {
    host_opts().max_atoms.max(4) as usize
}

/// The pd modes' refusal of a connected or named `listbox` that `desugar::lower_pd_list_atoms` leaves as it is (the
/// class check, `classes::check_node_class`).
pub(crate) const PD_LISTBOX_REFUSAL: &str = "a `listbox` whose send name is its receive name or is not a plain \
     symbol, with a connection to a port vanilla Pd does not give it (an outlet beside a send name, an inlet beside \
     a receive name), or that nothing feeds while its output is used, is not lowered by pdlang";

/// The pd modes' refusal of a message into a fed `listbox` that its lowering does not take (`Sim::pd_listbox`,
/// [`QSim::pd_listbox_q`]).
pub(crate) const PD_LISTBOX_MSG_REFUSAL: &str = "a message into a `listbox` other than a bang, a float, a `symbol` \
     message of one symbol, a list or `set` (vanilla Pd posts \"gatom: no method for ...\" for another selector) is \
     not lowered by pdlang";

/// The prefix of a fed pd-mode `listbox`'s refusal on the run-time queue ([`QSim::pd_listbox_q`]); the cause follows.
pub(crate) const PD_LISTBOX_QUEUE_REFUSAL: &str =
    "the run-time queue lowers a `listbox` holding lists of one shape, floats in its cells and constant symbols";

/// Is `n` the `[t a]` of a fed pd-mode `listbox` ([`PD_LISTBOX_TAG`])?
pub(crate) fn is_pd_listbox(n: &crate::control::Node) -> bool {
    n.kind == crate::control::NodeKind::Object
        && n.name == "t"
        && n.body.first().is_some_and(|s| s == PD_LISTBOX_TAG)
}

/// The most atoms a listed `listbox` holds on the run-time queue: `--max-host-atoms` up to 4. Its input target has
/// one arm per count and kinds of atoms (30 at 4), and its header's f32 value stays exact.
const LISTBOX_MAX: u32 = 4;

/// The atoms a listed `listbox` holds in this build ([`LISTBOX_MAX`], at most `--max-host-atoms`).
fn listbox_cap() -> u32 {
    host_opts().max_atoms.min(LISTBOX_MAX)
}

/// Does an atom box's record (`n.body`: its atoms after the position) name no receive or send? They are its 6th and
/// 7th atoms, `-` for none (src/g_text.c `gatom_new`); a missing one is none too, an empty body unknown (`false`).
fn atom_box_unnamed(n: &crate::control::Node) -> bool {
    !n.body.is_empty()
        && [5, 6]
            .iter()
            .all(|&i| n.body.get(i).is_none_or(|s| s == "-"))
}

/// Does [`lower_listed_atom_boxes`] lower node `node` of `p` (the desugared patch before that pass), a listed box's
/// node? Libpd / pdlang mode: a `symbolatom` without names, a `listbox` without names and with no incoming
/// connection (only the host fills it). Every other node: `true`.
pub(crate) fn atom_box_lowered(p: &Patch, node: usize) -> bool {
    use crate::control::NodeKind;
    let Some(n) = p.node(NodeId::from_untyped(node)) else {
        return true;
    };
    if n.kind != NodeKind::Placeholder {
        return true;
    }
    match n.name.as_str() {
        "symbolatom" => p.compat.rules().host_rules() == HostRules::Pd && atom_box_unnamed(n),
        "listbox" => {
            p.compat.rules().host_rules() == HostRules::Pd
                && atom_box_unnamed(n)
                && !p
                    .edges
                    .iter()
                    .any(|e| e.dst_node == NodeId::from_untyped(node))
        }
        _ => true,
    }
}

/// The body tag of a listed `listbox` that [`lower_listed_atom_boxes`] lowered: a `[t a]` until the queue's
/// expansion, where [`with_gui_sources`] names it [`GUI_LISTBOX`].
const LISTBOX_TAG: &str = "@gui listbox tag";

/// Is `n` a listed `listbox` that [`lower_listed_atom_boxes`] lowered?
fn is_tagged_listbox(n: &crate::control::Node) -> bool {
    n.body.first().is_some_and(|s| s == LISTBOX_TAG)
}

/// libpd / pdlang mode under `-fhost-gui`: each listed atom box [`atom_box_lowered`] takes, rewritten for the queue
/// (docs/DESIGN-host-gui.md section 3): a `symbolatom` becomes Pd's `[symbol]`, which stores the symbol it is sent
/// and outputs it (`gatom_symbol`; a float is the symbol `float`, as `atom_getsymbol` reads it in `gatom_set`) and
/// outputs it on a bang (`gatom_bang`), starting at the empty symbol; a `listbox` becomes a `[t a]` tagged
/// [`LISTBOX_TAG`] (the class check and the drop passes see a box that passes its input on), which the queue lowers
/// as [`GUI_LISTBOX`]. A patch without such a box is returned unchanged.
pub(crate) fn lower_listed_atom_boxes(patch: Patch) -> Patch {
    use crate::control::{Arg, NodeKind};
    if patch.compat.rules().host_rules() == HostRules::Hvcc {
        return patch;
    }
    let boxes = listed_gui_boxes();
    let atoms: Vec<(usize, &'static str)> = boxes
        .iter()
        .filter(|b| matches!(b.cls, "symbolatom" | "listbox"))
        .filter_map(|b| b.node.map(|n| (n, b.cls)))
        .filter(|&(n, cls)| {
            patch
                .node(NodeId::from_untyped(n))
                .is_some_and(|x| x.kind == NodeKind::Placeholder && x.name == cls)
                && atom_box_lowered(&patch, n)
        })
        .collect();
    if atoms.is_empty() {
        return patch;
    }
    let mut p = patch;
    for (i, cls) in atoms {
        let n = p
            .nodes
            .iter_mut()
            .find(|n| n.index == NodeId::from_untyped(i))
            .expect("atom box");
        n.kind = NodeKind::Object;
        if cls == "symbolatom" {
            n.name = "symbol".to_string();
            n.args.clear();
            n.body.clear();
        } else {
            n.name = "t".to_string();
            n.args = vec![Arg::Sym("a".into())];
            n.body = vec![LISTBOX_TAG.to_string()];
        }
    }
    p
}

/// The first edge of `p` out of outlet `o` of node `s`: its destination node.
fn out_of(p: &Patch, s: usize, o: OutletIdx) -> Option<usize> {
    p.edges
        .iter()
        .find(|e| e.src_node == NodeId::from_untyped(s) && e.src_outlet == o)
        .map(|e| e.dst_node.untyped())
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
    let n = p.node(NodeId::from_untyped(node))?;
    if !(is_obj(n, "route", ROUTE) || is_obj(n, "loadbang", &[])) {
        return None;
    }
    let t = out_of(p, node, OutletIdx::new(0)).filter(|&t| {
        p.node(NodeId::from_untyped(t))
            .is_some_and(|x| is_obj(x, "t", &["b", "b"]))
    })?;
    let on = out_of(p, t, OutletIdx::new(0)).filter(|&o| {
        p.node(NodeId::from_untyped(o))
            .is_some_and(|x| x.name == "f")
    })?;
    let route = p
        .edges
        .iter()
        .filter(|e| {
            e.dst_node == NodeId::from_untyped(t)
                && e.dst_inlet == InletIdx::new(0)
                && e.src_outlet == OutletIdx::new(0)
        })
        .map(|e| e.src_node)
        .find(|&r| p.node(r).is_some_and(|x| is_obj(x, "route", ROUTE)))?;
    Some((route.untyped(), on))
}

/// The node of `p` (the desugared patch, before the queue's expansion) whose cell is listed box `b`'s displayed
/// value, where the lowering moved it off the box's node: a `bng`'s bang counter ([`lower_listed_bngs`]: the `[f]`
/// its `[t b b]`'s right outlet steps), an old dial's `ON` ([`dial_parts`]), a `tgl` with its init flag
/// ([`lower_listed_tgls`]: the box's node is its `loadbang`, which sends the mirror into the `[t f f]` that sets
/// the value), and a slider, `nbx` or radio with its init flag (`desugar::lower_iemgui_init`: the box's node is a
/// new `loadbang` whose one connection bangs the box's body, a `float` moved to a new node). Every other box: its own
/// node. `None` when `p` holds no such node.
pub(crate) fn gui_value_node(p: &Patch, b: &GuiBox) -> Option<usize> {
    let node = b.node?;
    let n = p.node(NodeId::from_untyped(node))?;
    match b.cls {
        "bng" => is_obj(n, "t", &["b", "b"])
            .then(|| out_of(p, node, OutletIdx::new(1)))
            .flatten()
            .filter(|&c| {
                p.node(NodeId::from_untyped(c))
                    .is_some_and(|x| x.name == "f")
            }),
        "hdl" | "vdl" => dial_parts(p, node).map(|(_, on)| on),
        "hsl" | "vsl" | "nbx" | "hradio" | "vradio" if is_obj(n, "loadbang", &[]) => {
            out_of(p, node, OutletIdx::new(0)).filter(|&v| {
                p.node(NodeId::from_untyped(v))
                    .is_some_and(|x| x.name == "float")
            })
        }
        "tgl" if is_obj(n, "loadbang", &[]) => {
            let mirror = out_of(p, node, OutletIdx::new(0))?;
            let tf = out_of(p, mirror, OutletIdx::new(0))?;
            out_of(p, tf, OutletIdx::new(1)).filter(|&v| {
                p.node(NodeId::from_untyped(v))
                    .is_some_and(|x| x.name == "f")
            })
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
/// ([`displayed_gui_nodes`]) and every node a chain from one reaches. A `bng`, old dial or atom box is kept only once
/// its lowering for the flag took it ([`gui_value_node`]: a counted `bng`, a dial's graph; [`lower_listed_atom_boxes`]:
/// a `symbolatom`'s `[symbol]`, a `listbox`'s tagged box); one it did not take (a `bng` with its names, a dial with no
/// outgoing connection, an atom box with a name) is dropped or refused as without the flag. Empty without the flag.
pub(crate) fn gui_keep_set(p: &Patch) -> HashSet<usize> {
    let mut keep: HashSet<usize> = HashSet::new();
    let mut todo: Vec<usize> = listed_gui_boxes()
        .iter()
        .filter(|b| b.flags & BOX_OUT != 0 && DISPLAYED.contains(&b.cls))
        .filter(|b| !matches!(b.cls, "bng" | "hdl" | "vdl") || gui_value_node(p, b).is_some())
        .filter(|b| {
            !matches!(b.cls, "symbolatom" | "listbox")
                || b.node
                    .and_then(|n| p.node(NodeId::from_untyped(n)))
                    .is_some_and(|n| {
                        n.kind == crate::control::NodeKind::Object
                            && (n.name == "symbol" || is_tagged_listbox(n))
                    })
        })
        .filter_map(|b| b.node)
        .filter(|n| p.node(NodeId::from_untyped(*n)).is_some())
        .collect();
    while let Some(n) = todo.pop() {
        if keep.insert(n) {
            todo.extend(
                p.edges
                    .iter()
                    .filter(|e| e.src_node == NodeId::from_untyped(n))
                    .map(|e| e.dst_node.untyped()),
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
    if patch.compat.rules().host_rules() == HostRules::Hvcc {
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
            patch.node(NodeId::from_untyped(i)).is_some_and(|n| {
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
    let mut next = p
        .nodes
        .iter()
        .map(|n| n.index.untyped() + 1)
        .max()
        .unwrap_or(0);
    let obj = |index: usize, name: &str, args: Vec<Arg>| Node {
        index: NodeId::from_untyped(index),
        kind: NodeKind::Object,
        name: name.to_string(),
        args,
        body: Vec::new(),
    };
    let wire = |s: usize, o: OutletIdx, d: usize, i: usize| Edge {
        src_node: NodeId::from_untyped(s),
        src_outlet: o,
        dst_node: NodeId::from_untyped(d),
        dst_inlet: InletIdx::new(i),
    };
    for t in tgls {
        let at = p
            .nodes
            .iter()
            .position(|n| n.index == NodeId::from_untyped(t))
            .expect("tgl node");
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
                index: NodeId::new(0),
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
                index: NodeId::from_untyped(r),
                ..tag("receive")
            });
            p.nodes.push(Node {
                index: NodeId::from_untyped(snd),
                ..tag("send")
            });
            p.nodes
                .push(obj(act, "route", vec![Arg::Sym("bang".into())]));
            p.edges.push(wire(r, OutletIdx::new(0), t, 0));
            p.edges.push(wire(t, OutletIdx::new(0), snd, 0));
            p.edges.push(wire(act, OutletIdx::new(0), t, 0));
            p.edges.push(wire(act, OutletIdx::new(1), tf, 0));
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
            if e.dst_node == NodeId::from_untyped(t) {
                edges.push(wire(e.src_node.untyped(), e.src_outlet, route, 0));
            } else if e.src_node == NodeId::from_untyped(t) {
                edges.push(wire(
                    tb,
                    OutletIdx::new(0),
                    e.dst_node.untyped(),
                    e.dst_inlet.index(),
                ));
                edges.push(wire(
                    tf,
                    OutletIdx::new(0),
                    e.dst_node.untyped(),
                    e.dst_inlet.index(),
                ));
            } else {
                edges.push(e.clone());
            }
        }
        // a float into the box: `toggle_float`, set and output, or only set with `x_put_in2out` cleared
        let float_in = if same.is_some() {
            wire(route, OutletIdx::new(2), v, 1)
        } else {
            wire(route, OutletIdx::new(2), tf, 0)
        };
        edges.extend([
            wire(route, OutletIdx::new(0), v, 0),
            wire(route, OutletIdx::new(1), v, 1),
            float_in,
            wire(v, OutletIdx::new(0), eq, 0),
            wire(eq, OutletIdx::new(0), mul, 0),
            wire(mul, OutletIdx::new(0), tb, 0),
            wire(tb, OutletIdx::new(1), v, 1),
            wire(tf, OutletIdx::new(1), v, 1),
        ]);
        if init {
            // `toggle_loadbang`: `toggle_fout` of the value the box holds at load (an earlier `loadbang` may have set
            // it): a mirror `[f]` set wherever the value is, sent into `[t f f]` by the box's `loadbang`.
            let mirror = next;
            next += 1;
            p.nodes.push(obj(mirror, "f", vec![Arg::Num(on as f64)]));
            let sets: Vec<Edge> = edges
                .iter()
                .filter(|e| {
                    e.dst_node == NodeId::from_untyped(v) && e.dst_inlet == InletIdx::new(1)
                })
                .map(|e| wire(e.src_node.untyped(), e.src_outlet, mirror, 1))
                .collect();
            edges.extend(sets);
            edges.extend([
                wire(t, OutletIdx::new(0), mirror, 0),
                wire(mirror, OutletIdx::new(0), tf, 0),
            ]);
            added.extend([v, mirror]);
        }
        p.edges = edges;
        if let Some(m) = p.nesting.get(&NodeId::from_untyped(t)).cloned() {
            for k in added {
                p.nesting.insert(NodeId::from_untyped(k), m);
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
        "knob" => (
            knob_range(n).map(|(lo, hi)| (lo.min(hi) as f32, lo.max(hi) as f32)),
            false,
        ),
        _ => (None, false),
    }
}

/// An ELSE `knob` record's range as `knob_new` reads it (ELSE `Source/Control/knob.c:2283-2700`): its positional
/// min and max (arguments 2 and 3, 0 when absent; the defaults 0 and 127 of a record of no arguments), `None` where a
/// host float is not clipped: the infinite mode (`x_circular` 2, argument 12, `knob_set` 1093-1098), a range of equal
/// ends (`knob_range` refuses it, 1415-1428) and a record of flags (`-range`, ...), which this reading does not take.
fn knob_range(n: &crate::control::Node) -> Option<(f64, f64)> {
    use crate::control::Arg;
    let num = |i: usize| match n.args.get(i) {
        Some(Arg::Num(v)) => Some(*v),
        None => Some(0.0),
        Some(Arg::Sym(_)) => None,
    };
    let (min, max) = match n.args.first() {
        None => (0.0, 127.0),
        Some(Arg::Num(_)) => (num(1)?, num(2)?),
        Some(Arg::Sym(_)) => return None,
    };
    let circular = num(11).unwrap_or(0.0) as i32;
    (min != max && circular != 2).then_some((min, max))
}

/// The class of a listed IN box's input source ([`with_gui_sources`]): a name no library or Pd class has, so the
/// queue's expansion leaves the box as it is and no class check, receiver or send reads it.
pub(crate) const GUI_SOURCE: &str = "@gui input";

/// `-fhost-gui`, before the queue's expansion (`build_queue.rs` `bq_graph`): `p` with one source box per listed IN
/// box whose user action the queue lowers ([`input_gui_boxes`]), a [`GUI_SOURCE`] box of the box's table index wired
/// into the box's inlet, so the expansion connects it to whatever takes that inlet (a slider's or knob's value object,
/// a `floatatom`'s `f`, a `symbolatom`'s `[symbol]`; a listed `tgl`'s `[route bang set]`, [`lower_listed_tgls`]) and
/// the box's input target sends out of it ([`QSim::gui_input_targets`]). A lowered `listbox`'s tagged box is named
/// [`GUI_LISTBOX`] here, its table index its argument. Nothing sends into a source. `None` when there is no such box
/// (every build without the flag).
///
/// Before that, in every build, each fed pd-mode `listbox` the desugaring lowered (a `[t a]` tagged
/// [`PD_LISTBOX_TAG`]) is named [`PD_LISTBOX`] for the queue ([`QSim::pd_listbox_q`]); `None` when there is neither.
pub(crate) fn with_gui_sources(p: &Patch) -> Option<Patch> {
    let named = with_pd_listboxes(p);
    match with_listed_gui_sources(named.as_ref().unwrap_or(p)) {
        Some(x) => Some(x),
        None => named,
    }
}

/// `p` with each [`is_pd_listbox`] box named [`PD_LISTBOX`] (its arguments and body cleared); `None` when it has none.
fn with_pd_listboxes(p: &Patch) -> Option<Patch> {
    if !p.nodes.iter().any(is_pd_listbox) {
        return None;
    }
    let mut out = p.clone();
    for n in out.nodes.iter_mut().filter(|n| is_pd_listbox(n)) {
        n.name = PD_LISTBOX.to_string();
        n.args.clear();
        n.body.clear();
    }
    Some(out)
}

/// The listed IN boxes' sources of [`with_gui_sources`].
fn with_listed_gui_sources(p: &Patch) -> Option<Patch> {
    use crate::control::{Arg, Edge, Node, NodeKind};
    let boxes: Vec<GuiBox> = input_gui_boxes()
        .into_iter()
        .filter(|b| {
            b.node
                .is_some_and(|n| p.node(NodeId::from_untyped(n)).is_some())
        })
        .collect();
    if boxes.is_empty() {
        return None;
    }
    let mut out = p.clone();
    let mut next = p
        .nodes
        .iter()
        .map(|n| n.index.untyped() + 1)
        .max()
        .unwrap_or(0);
    for b in boxes {
        let node = b.node.expect("a node");
        // A listed `tgl` lowered as Pd's toggle takes its inlet's messages at the generated `[route bang set]` that
        // feeds its `[f]` ([`lower_listed_tgls`]); every other box at its own inlet, while its node is the box's
        // value object (`desugar_gui`: `float` for an IEM GUI or `knob`, `f` for a `floatatom`, `[symbol]` for a
        // `symbolatom`), the `msg` box, a listed `bng`'s `[t b b]` ([`lower_listed_bngs`]), an old dial's route
        // ([`dial_parts`]) or a `listbox`'s tagged box ([`lower_listed_atom_boxes`]). A float GUI with its init
        // flag set enters at its body, the `float` the init lowering moved off the box's node ([`gui_value_node`]).
        let entry = if b.cls == "tgl" {
            let Some(v) = gui_value_node(p, &b) else {
                continue;
            };
            p.edges
                .iter()
                .find(|e| {
                    e.dst_node == NodeId::from_untyped(v)
                        && e.dst_inlet == InletIdx::new(0)
                        && e.src_outlet == OutletIdx::new(0)
                        && e.src_node > NodeId::from_untyped(v)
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
                                && e.dst_inlet == InletIdx::new(0)
                                && e.src_outlet == OutletIdx::new(0)
                                && p.node(e.src_node).is_some_and(|r| {
                                    r.name == "route"
                                        && matches!(r.args.as_slice(), [Arg::Sym(x)] if x == "bang")
                                })
                        })
                        .map_or(main, |e| e.src_node)
                        .untyped()
                })
        } else if b.cls == "bng" {
            gui_value_node(p, &b).map(|_| node)
        } else if matches!(b.cls, "hdl" | "vdl") {
            dial_parts(p, node).map(|(route, _)| route)
        } else if b.cls == "listbox" {
            // the tagged box of [`lower_listed_atom_boxes`], named for the queue (its table index its argument)
            let Some(n) = p
                .node(NodeId::from_untyped(node))
                .filter(|n| is_tagged_listbox(n))
            else {
                continue;
            };
            let at = out
                .nodes
                .iter()
                .position(|x| x.index == n.index)
                .expect("listbox");
            out.nodes[at].name = GUI_LISTBOX.to_string();
            out.nodes[at].args = vec![Arg::Num(b.index as f64)];
            out.nodes[at].body.clear();
            Some(node)
        } else {
            let value = if b.cls == "msg" {
                "msg"
            } else if b.cls == "floatatom" {
                "f"
            } else if b.cls == "symbolatom" {
                "symbol"
            } else {
                "float"
            };
            // A `msg` box with `;` parts is the `[t a ...]` fan-out `desugar::lower_pd_sends` made of it, which runs
            // its parts in order.
            let at = gui_value_node(p, &b).unwrap_or(node);
            p.node(NodeId::from_untyped(at))
                .filter(|n| n.name == value || (b.cls == "msg" && n.name == "t"))
                .map(|n| n.index.untyped())
        };
        let Some(entry) = entry else {
            continue;
        };
        out.nodes.push(Node {
            index: NodeId::from_untyped(next),
            kind: NodeKind::Object,
            name: GUI_SOURCE.to_string(),
            args: vec![Arg::Num(b.index as f64)],
            body: Vec::new(),
        });
        out.edges.push(Edge {
            src_node: NodeId::from_untyped(next),
            src_outlet: OutletIdx::new(0),
            dst_node: NodeId::from_untyped(entry),
            dst_inlet: InletIdx::new(0),
        });
        if let Some(m) = p.nesting.get(&NodeId::from_untyped(entry)).cloned() {
            out.nesting.insert(NodeId::from_untyped(next), m);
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
/// (src/g_slider.c:345-360; a slider of range 100..0 starts at 100), a radio's `x_fval`, its saved value (argument 14
/// of a 15-argument record, unclipped and whatever its init flag; `x_on`, the cell drawn, is another field:
/// src/g_radio.c:619-656), and an ELSE `knob`'s load value (argument 5) clipped to its range (`knob_new`'s
/// `knob_set`, ELSE `Source/Control/knob.c:2690`; [`knob_range`]). A slider, `nbx` or radio with its init flag set
/// starts at the value its load sends ([`iemgui_init_value`](crate::control::desugar::iemgui_init_value)), which the
/// init lowering also sets where it rewrites the box: one with no outgoing connection it leaves at `float 0`.
/// `None` for every other class.
pub(crate) fn gui_start_value(cls: &str, n: &crate::control::Node) -> Option<f32> {
    if matches!(cls, "hsl" | "vsl" | "nbx" | "hradio" | "vradio") {
        if let Some(v) = crate::control::desugar::iemgui_init_value(n) {
            return Some(v);
        }
    }
    match cls {
        "hsl" | "vsl" => Some(slider_min_max(n).0 as f32),
        "hradio" | "vradio" => match n.args.get(14) {
            Some(crate::control::Arg::Num(v)) if n.args.len() == 15 => Some(*v as f32),
            _ => None,
        },
        "knob" => {
            let (lo, hi) = knob_range(n)?;
            let load = match n.args.get(4) {
                Some(crate::control::Arg::Num(v)) => *v,
                _ => 0.0,
            };
            Some(load.clamp(lo.min(hi), lo.max(hi)) as f32)
        }
        _ => None,
    }
}

/// libpd / pdlang mode under `-fhost-gui`: each listed slider, radio, `nbx` or `knob` whose body is still
/// `desugar_gui`'s `float 0` starts at its creation value ([`GuiBox::start`]: a slider's `x_min`, a radio's saved
/// value, a knob's clipped load value, the init value of a box with its init flag set), the value it
/// outputs on a bang and the host is shown first. A patch without such a box is returned unchanged.
pub(crate) fn start_listed_sliders(patch: Patch) -> Patch {
    use crate::control::{Arg, NodeKind};
    if patch.compat.rules().host_rules() == HostRules::Hvcc {
        return patch;
    }
    let mut p = patch;
    for b in listed_gui_boxes().iter() {
        let (Some(node), Some(v)) = (b.node, b.start) else {
            continue;
        };
        if let Some(n) = p.nodes.iter_mut().find(|n| {
            n.index == NodeId::from_untyped(node)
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
    if patch.compat.rules().host_rules() == HostRules::Hvcc {
        return patch;
    }
    let bngs: Vec<usize> = listed_gui_boxes()
        .iter()
        .filter(|b| b.cls == "bng")
        .filter_map(|b| b.node)
        .filter(|&i| {
            patch.node(NodeId::from_untyped(i)).is_some_and(|n| {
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
    let mut next = p
        .nodes
        .iter()
        .map(|n| n.index.untyped() + 1)
        .max()
        .unwrap_or(0);
    let obj = |index: usize, name: &str, args: Vec<Arg>| Node {
        index: NodeId::from_untyped(index),
        kind: NodeKind::Object,
        name: name.to_string(),
        args,
        body: Vec::new(),
    };
    let wire = |s: usize, o: OutletIdx, d: usize, i: usize| Edge {
        src_node: NodeId::from_untyped(s),
        src_outlet: o,
        dst_node: NodeId::from_untyped(d),
        dst_inlet: InletIdx::new(i),
    };
    for g in bngs {
        let (count, plus, wrap) = (next, next + 1, next + 2);
        next += 3;
        let at = p
            .nodes
            .iter()
            .position(|n| n.index == NodeId::from_untyped(g))
            .expect("bng node");
        let b = || Arg::Sym("b".into());
        p.nodes[at] = obj(g, "t", vec![b(), b()]);
        p.nodes.push(obj(count, "f", vec![Arg::Num(0.0)]));
        p.nodes.push(obj(plus, "+", vec![Arg::Num(1.0)]));
        p.nodes
            .push(obj(wrap, "mod", vec![Arg::Num(BNG_COUNT_WRAP)]));
        p.edges.extend([
            wire(g, OutletIdx::new(1), count, 0),
            wire(count, OutletIdx::new(0), plus, 0),
            wire(plus, OutletIdx::new(0), wrap, 0),
            wire(wrap, OutletIdx::new(0), count, 1),
        ]);
        if let Some(m) = p.nesting.get(&NodeId::from_untyped(g)).cloned() {
            for k in [count, plus, wrap] {
                p.nesting.insert(NodeId::from_untyped(k), m);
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
/// atoms and the kinds of atom its arms take (bit 0 a float, bit 1 a symbol, from the arms' headers), and its clip
/// ([`GuiBox::clip`]).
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
            let counts = t.host_hdrs.iter().map(|h| h & 0xff).filter(|n| *n <= na);
            let mask = counts.fold(0u32, |m, n| m | 1 << n);
            let kinds = t.host_hdrs.iter().fold(0u32, |m, h| {
                (0..(h & 0xff)).fold(m, |m, i| m | (h >> (8 + 2 * i)) & 3)
            });
            Some(crate::control::queue::QGuiIn {
                index,
                target: k as u32,
                mask,
                kinds,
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
    /// A `symbolatom`'s takes one symbol (its id in payload word 0), sent as `symbol <id>` into its `[symbol]`
    /// (`gatom_symbol`); a `listbox`'s one list per count (1..=[`listbox_cap`]) and kinds of atoms (`gatom_list`,
    /// [`QSim::gui_listbox_q`]); an ELSE `knob`'s a float, as a slider's.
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
            let built = (|| -> Result<Vec<(u32, Vec<QStmt>)>, Diag> {
                let mut arms = Vec::new();
                if b.cls == "symbolatom" {
                    // `gatom_symbol`: a symbol, its id in payload word 0
                    let l = self.nloc;
                    self.nloc += 1;
                    let mut a = vec![QStmt::Let(l, QE::Pay(0))];
                    let m = [QAtom::Sym("symbol".into()), QAtom::Id(QV::L(l))];
                    self.emit(entry.untyped(), OutletIdx::new(0), &m, &mut a, 0)?;
                    arms.push((QTarget::host_sym_header(&[2], 0), a));
                    return Ok(arms);
                }
                if b.cls == "listbox" {
                    // `gatom_list`: one arm per count (1..=the cap) and kinds of atoms, a symbol's id in its word
                    for n in 1..=listbox_cap() {
                        for bits in 0..1u32 << n {
                            let kinds: Vec<u32> = (0..n).map(|i| 1 + (bits >> i & 1)).collect();
                            let mut a = Vec::new();
                            let mut m = Vec::new();
                            for (i, k) in kinds.iter().enumerate() {
                                let l = self.nloc;
                                self.nloc += 1;
                                a.push(QStmt::Let(l, QE::Pay(i as u32)));
                                m.push(if *k == 1 {
                                    QAtom::F(QV::L(l))
                                } else {
                                    QAtom::Id(QV::L(l))
                                });
                            }
                            if kinds[0] == 2 {
                                m.insert(0, QAtom::Sym("list".into()));
                            }
                            self.emit(entry.untyped(), OutletIdx::new(0), &m, &mut a, 0)?;
                            arms.push((QTarget::host_sym_header(&kinds, 0), a));
                        }
                    }
                    return Ok(arms);
                }
                if !matches!(b.cls, "msg" | "bng") {
                    let l = self.nloc;
                    self.nloc += 1;
                    let mut a = vec![QStmt::Let(l, QE::Pay(0))];
                    self.emit(
                        entry.untyped(),
                        OutletIdx::new(0),
                        &[QAtom::F(QV::L(l))],
                        &mut a,
                        0,
                    )?;
                    arms.push((QTarget::host_header(1), a));
                }
                if bang {
                    let mut a = Vec::new();
                    let msg = if b.cls == "msg" {
                        QAtom::F(QV::K(0.0))
                    } else {
                        QAtom::Bang
                    };
                    self.emit(entry.untyped(), OutletIdx::new(0), &[msg], &mut a, 0)?;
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
    fn gui_value_cell(&mut self, node: usize) -> Option<CellId> {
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
            if let Some(v) = self.p.node(NodeId::from_untyped(k)).and_then(init) {
                return Some(self.cell(k, v));
            }
        }
        None
    }

    /// `-fhost-gui`: the display entries of the listed OUT boxes the queue lowers a value of (docs/DESIGN-host-gui.md
    /// section 4), in table order, and the first-call cell; their cells are allocated after every other. A box the
    /// queue reached keeps its value cell; one it never reached (nothing feeds it) gets a cell of its creation value,
    /// which nothing stores into. A listed `bng`'s entry is its bang counter ([`lower_listed_bngs`], [`QGui::bang`]).
    /// A `symbolatom`'s entry is its `[symbol]`'s cell ([`QGui::sym`]), a `listbox`'s its header and atoms
    /// ([`QGui::list`]); an atom box [`lower_listed_atom_boxes`] did not lower, and a `msg`, have none. `patch`
    /// is the desugared patch the queue expanded ([`gui_value_node`] reads it). Without the flag: no entry, no cell.
    pub(in crate::control) fn gui_cells(&mut self, patch: &Patch) -> (Vec<QGui>, CellId) {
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
                        let c = CellId::new(self.cells.len() as u32);
                        self.cells.push(VU_START);
                        self.cells.push(VU_START);
                        self.pd_vu_cell.insert(node, c);
                        (c, 2)
                    }
                },
                // A float GUI's value object (with its init flag: the body the init lowering moved), a listed
                // `tgl`'s `x_on` ([`lower_listed_tgls`]), an old dial's `x_on`, a `bng`'s counter
                // ([`gui_value_node`]).
                "bng" | "hsl" | "vsl" | "nbx" | "hradio" | "vradio" | "hdl" | "vdl" | "knob"
                | "floatatom" | "tgl" => {
                    match gui_value_node(patch, b).and_then(|v| self.gui_value_cell(v)) {
                        Some(c) => (c, 1),
                        None => continue,
                    }
                }
                // A `symbolatom`'s `[symbol]` ([`lower_listed_atom_boxes`]): the cell of its expansion's
                // `PD_SYMBOL`, the empty symbol (id 0) where nothing reached it.
                "symbolatom" => {
                    if !patch
                        .node(NodeId::from_untyped(node))
                        .is_some_and(|n| n.name == "symbol")
                    {
                        continue;
                    }
                    let mut ks: Vec<usize> = self
                        .origin
                        .iter()
                        .filter(|(_, (o, _))| *o == node)
                        .map(|(k, _)| *k)
                        .collect();
                    ks.sort_unstable();
                    let Some(k) = ks.into_iter().find(|k| {
                        self.p
                            .node(NodeId::from_untyped(*k))
                            .is_some_and(|n| n.name == crate::control::PD_SYMBOL)
                    }) else {
                        continue;
                    };
                    self.syms.intern("");
                    (self.cell(k, 0.0), 1)
                }
                // A `listbox`'s header and atoms ([`QSim::gui_listbox_q`]), no atoms where nothing reached it.
                "listbox" => match self.gui_list_node(b.index) {
                    Some(k) => (self.gui_list_base(k), 1 + listbox_cap()),
                    None => continue,
                },
                _ => continue,
            };
            let shown = CellId::new(self.cells.len() as u32);
            for k in 0..nv {
                let v = self.cells[(cell.get() + k) as usize];
                self.cells.push(v);
            }
            let ts = CellId::new(self.cells.len() as u32);
            self.cells.push(0.0);
            out.push(QGui {
                index: b.index,
                cell,
                n: nv,
                shown: shown.untyped(),
                ts: ts.untyped(),
                bang: b.cls == "bng",
                sym: b.cls == "symbolatom",
                list: b.cls == "listbox",
            });
        }
        if out.is_empty() {
            return (out, CellId::new(0));
        }
        let first = CellId::new(self.cells.len() as u32);
        self.cells.push(0.0);
        (out, first)
    }

    /// The queue's node of listed `listbox` `index` ([`GUI_LISTBOX`], its argument the index), if any.
    fn gui_list_node(&self, index: u32) -> Option<usize> {
        self.p
            .nodes
            .iter()
            .find(|n| {
                n.name == GUI_LISTBOX
                    && n.args.first().and_then(|a| a.as_num()) == Some(index as f64)
            })
            .map(|n| n.index.untyped())
    }

    /// The first value cell of the listed `listbox` at `node`: its header, then [`listbox_cap`] atom cells, all 0 at
    /// creation (no atoms, `gui <id>:` on the first report).
    fn gui_list_base(&mut self, node: usize) -> CellId {
        if let Some(c) = self.gui_list_cell.get(&node) {
            return *c;
        }
        let c = CellId::new(self.cells.len() as u32);
        for _ in 0..=listbox_cap() {
            self.cells.push(0.0);
        }
        self.gui_list_cell.insert(node, c);
        c
    }

    /// A message into a listed `listbox` ([`GUI_LISTBOX`]): `gatom_list` / `gatom_float` / `gatom_symbol`
    /// (src/g_text.c:767-805), which set its atoms (`gatom_set`, 665-713) and output them (`gatom_bang`, 717-765): a
    /// list (a leading `list` dropped), a float or a `symbol` message of 1..=[`listbox_cap`] floats and symbols.
    /// Its header and atoms are stored, the cells past the count zeroed (so the report's compare sees the atoms
    /// only), and the atoms leave as Pd's `outlet_list` sends them: one float a float, one symbol a `symbol`
    /// message, a list led by a symbol with its `list` selector. A bang (its stored list, of a kind known only at run
    /// time), `set`, any other selector and a list past the cap are refused.
    pub(in crate::control) fn gui_listbox_q(
        &mut self,
        node: usize,
        n: &crate::control::Node,
        inlet: InletIdx,
        msg: &[crate::control::QAtom],
        out: &mut Vec<crate::control::QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        use crate::control::{cerr, QAtom, QStmt, QTarget, QV};
        let refuse = || {
            cerr::<Diag>(
                n,
                "a message into a `listbox` other than a list, float or symbol of at most 4 atoms is not lowered \
                 by pdlang",
            )
            .code(Code::ClassNotLowered)
        };
        if inlet != InletIdx::new(0) {
            return Err(refuse());
        }
        let atoms = match msg {
            [QAtom::Sym(s), rest @ ..] if s == "list" => rest,
            [QAtom::Sym(s), x] if s == "symbol" => std::slice::from_ref(x),
            [QAtom::Sym(_) | QAtom::Id(_) | QAtom::Bang, ..] => return Err(refuse()),
            m => m,
        };
        let cap = listbox_cap();
        if atoms.is_empty() || atoms.len() > cap as usize {
            return Err(refuse());
        }
        let mut kinds = Vec::with_capacity(atoms.len());
        let mut vals = Vec::with_capacity(atoms.len());
        for a in atoms {
            match a {
                QAtom::F(v) => {
                    kinds.push(1);
                    vals.push(v.clone());
                }
                QAtom::Id(v) => {
                    kinds.push(2);
                    vals.push(v.clone());
                }
                QAtom::Sym(s) => {
                    kinds.push(2);
                    vals.push(QV::K(self.syms.intern(s) as f32));
                }
                QAtom::Bang => return Err(refuse()),
            }
        }
        let base = self.gui_list_base(node);
        let hdr = QTarget::host_sym_header(&kinds, 0);
        self.push(out, QStmt::Store(base, QV::K(hdr as f32)))?;
        for k in 0..cap as usize {
            let v = vals.get(k).cloned().unwrap_or(QV::K(0.0));
            self.push(out, QStmt::Store(CellId::new(base.get() + 1 + k as u32), v))?;
        }
        let mut m: Vec<QAtom> = atoms.to_vec();
        match (m.len(), kinds[0]) {
            (1, 1) => {}
            (1, _) => m.insert(0, QAtom::Sym("symbol".into())),
            (_, 2) => m.insert(0, QAtom::Sym("list".into())),
            _ => {}
        }
        self.emit(node, OutletIdx::new(0), &m, out, depth)
    }

    /// A message into a fed pd-mode `listbox` ([`PD_LISTBOX`]), Pd's methods as `Sim::pd_listbox` runs them
    /// (src/g_text.c `gatom_*` at f009fd8d), on cells: [`pd_listbox_cap`] value cells, atom `i` of the stored list in
    /// cell `i`, and a code cell: 0 while the box holds nothing (at load and after an empty `set`), `k` while it holds
    /// `k` floats, -1 while it holds its one list shape with a symbol (the symbols constants, kept as the lowering's
    /// [`LPrep`] of the box, set by the first such list it stores). A bang or an empty list outputs the stored list,
    /// one arm per code, a bang while it holds nothing; a float, a `symbol` message or a non-empty list stores and
    /// outputs; `set` stores (or empties) without output. Refused ([`PD_LISTBOX_QUEUE_REFUSAL`]): a list past the cap,
    /// a run-time symbol, a second list shape with a symbol, and a first one after a bang was lowered (that bang's arms
    /// do not read it); another message, as on the static schedule ([`PD_LISTBOX_MSG_REFUSAL`]).
    pub(in crate::control) fn pd_listbox_q(
        &mut self,
        node: usize,
        n: &crate::control::Node,
        inlet: InletIdx,
        msg: &[crate::control::QAtom],
        out: &mut Vec<crate::control::QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        use crate::control::qsim::{q_list_untrim, LPrep, LSlot, LStore};
        use crate::control::{QAtom, QCond, QStmt, QE, QV};
        let refuse = |what: &str| {
            Err(listbox_err(
                n,
                &format!("{}: {}", PD_LISTBOX_QUEUE_REFUSAL, what),
            ))
        };
        if inlet != InletIdx::new(0) {
            return Err(
                listbox_err::<Diag>(n, &format!("`listbox` has no inlet {}", inlet))
                    .code(Code::HvccPort),
            );
        }
        // (the atoms stored, output?), as `Sim::pd_listbox` reads the message
        let (store, output): (Option<&[QAtom]>, bool) = match msg {
            [QAtom::Bang] => (None, true),
            [QAtom::Sym(s)] if s == "bang" || s == "list" => (None, true),
            [QAtom::Sym(s), rest @ ..] if s == "set" => (Some(rest), false),
            [QAtom::Sym(s), rest @ ..] if s == "list" => (Some(rest), true),
            [QAtom::Sym(s), a @ (QAtom::Sym(_) | QAtom::Id(_))] if s == "symbol" => {
                (Some(std::slice::from_ref(a)), true)
            }
            [QAtom::Sym(s), a @ QAtom::F(_)] if s == "float" => {
                (Some(std::slice::from_ref(a)), true)
            }
            [QAtom::F(_), ..] => (Some(msg), true),
            _ => return Err(listbox_err::<Diag>(n, PD_LISTBOX_MSG_REFUSAL).code(Code::NoMethod)),
        };
        let code = self.cell(node, 0.0);
        let cap = pd_listbox_cap();
        let base = self.pd_listbox_base(node, cap);
        match store {
            Some([]) if !output => self.push(out, QStmt::Store(code, QV::K(0.0)))?,
            Some(atoms) if !atoms.is_empty() => {
                if atoms.len() > cap {
                    return refuse(&format!("a list of more than {} atoms", cap));
                }
                if atoms
                    .iter()
                    .any(|a| matches!(a, QAtom::Id(_) | QAtom::Bang))
                {
                    return refuse("a run-time symbol");
                }
                let slots: Vec<LSlot> = atoms
                    .iter()
                    .enumerate()
                    .map(|(i, a)| match a {
                        QAtom::F(_) => LSlot::Cell(base + i as u32),
                        a => LSlot::K(a.clone()),
                    })
                    .collect();
                let k = if slots.iter().all(|s| matches!(s, LSlot::Cell(_))) {
                    atoms.len() as f32
                } else {
                    match self.lprep.get(&node).map(|l| &l.store) {
                        Some(LStore::Cells(s)) if *s == slots => {}
                        Some(_) => return refuse("a second list shape holding a symbol"),
                        None if self.lprep_used.contains(&node) => {
                            return refuse(
                                "a list holding a symbol stored after a bang was lowered",
                            )
                        }
                        None => {
                            let store = LStore::Cells(slots.clone());
                            self.lprep.insert(node, LPrep { store, later: 0 });
                        }
                    }
                    -1.0
                };
                for (s, a) in slots.iter().zip(atoms) {
                    if let (LSlot::Cell(c), QAtom::F(v)) = (s, a) {
                        self.push(out, QStmt::Store(CellId::new(*c), v.clone()))?;
                    }
                }
                self.push(out, QStmt::Store(code, QV::K(k)))?;
                if output {
                    return self.emit(node, OutletIdx::new(0), &q_list_untrim(atoms), out, depth);
                }
            }
            _ => {}
        }
        if !output {
            return Ok(());
        }
        // A bang: one arm per code, built from the last back (`if c == 0 {bang} else if c == 1 {..} ...`).
        self.lprep_used.insert(node);
        let sym = match self.lprep.get(&node).map(|l| l.store.clone()) {
            Some(LStore::Cells(s)) => Some(s),
            _ => None,
        };
        let c = self.let_(out, QE::Load(code))?;
        let held = |s: &mut Self, slots: &[LSlot], a: &mut Vec<QStmt>| -> Result<(), Diag> {
            let mut m = Vec::with_capacity(slots.len());
            for slot in slots {
                m.push(match slot {
                    LSlot::Cell(c) => QAtom::F(s.let_(a, QE::Load(CellId::from_untyped(*c)))?),
                    LSlot::K(k) => k.clone(),
                });
            }
            s.emit(node, OutletIdx::new(0), &q_list_untrim(&m), a, depth)
        };
        let mut tail = match &sym {
            Some(slots) => self.arm(out, |s, a| held(s, slots, a))?,
            None => Vec::new(),
        };
        for k in (0..=cap).rev() {
            let a = if k == 0 {
                self.arm(out, |s, a| {
                    s.emit(node, OutletIdx::new(0), &[QAtom::Bang], a, depth)
                })?
            } else {
                let slots: Vec<LSlot> = (0..k).map(|i| LSlot::Cell(base + i as u32)).collect();
                self.arm(out, |s, a| held(s, &slots, a))?
            };
            tail = vec![QStmt::If(
                QCond::BitsEq(c.clone(), (k as f32).to_bits()),
                a,
                tail,
            )];
        }
        for st in tail {
            self.push(out, st)?;
        }
        Ok(())
    }

    /// The first of the [`pd_listbox_cap`] value cells of the fed `listbox` at `node` ([`Self::pd_listbox_q`]), all
    /// 0 at load. Held in the map of the listed boxes' cells: a node is one or the other.
    fn pd_listbox_base(&mut self, node: usize, cap: usize) -> u32 {
        if let Some(c) = self.gui_list_cell.get(&node) {
            return (*c).untyped();
        }
        let c = CellId::new(self.cells.len() as u32);
        self.cells.extend(std::iter::repeat_n(0.0, cap));
        self.gui_list_cell.insert(node, c);
        c.untyped()
    }
}

/// A fed pd-mode `listbox`'s diagnostic, named by its class (its node is a `[t a]` on the static schedule and
/// [`PD_LISTBOX`] on the queue).
pub(crate) fn listbox_err<T: From<Diag>>(n: &crate::control::Node, what: &str) -> T {
    T::from(diag!("control: `listbox` (node {}): {}", n.index, what).at_node(n.index, "listbox"))
}
