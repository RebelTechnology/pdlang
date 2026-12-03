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

/// `PDLANG_BOX_OUT`: the box reports its displayed value to the host.
const BOX_OUT: u32 = 2;

/// One entry of the `-fhost-gui` box table, as the control layer sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuiBox {
    /// The entry's index in the table (`pdlang_box_info`).
    pub index: u32,
    /// The box's node in the loaded patch (the indices `desugar_gui` keeps); `None` when the lowering has none.
    pub node: Option<usize>,
    /// The class's canonical name (`tgl` for a `toggle`).
    pub cls: &'static str,
    /// `PDLANG_BOX_IN` (1) | `PDLANG_BOX_OUT` (2).
    pub flags: u32,
}

/// The listed boxes of the build on this thread: [`super::HostOpts::gui_boxes`] under `-fhost-gui`, none otherwise.
pub(crate) fn listed_gui_boxes() -> std::sync::Arc<Vec<GuiBox>> {
    let o = host_opts();
    if o.host_gui {
        o.gui_boxes
    } else {
        Default::default()
    }
}

/// The classes whose displayed value the queue reports ([`QSim::gui_cells`]): their listed boxes are kept. Every
/// other listed box (`bng`, `msg`, `symbolatom`, `listbox`, the old dials, `knob`) is lowered, refused or dropped as
/// without the flag.
const DISPLAYED: &[&str] = &[
    "hsl",
    "vsl",
    "nbx",
    "hradio",
    "vradio",
    "floatatom",
    "tgl",
    "vu",
];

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
/// ([`displayed_gui_nodes`]) and every node a chain from one reaches. Empty without the flag.
pub(crate) fn gui_keep_set(p: &Patch) -> HashSet<usize> {
    let mut keep: HashSet<usize> = HashSet::new();
    let mut todo: Vec<usize> = displayed_gui_nodes()
        .into_iter()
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
/// are generated boxes) and that the init lowering left in place, rewritten as Pd's toggle (src/g_toggle.c) built of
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
/// `x_nonzero` (the record's, 1 when absent or 0). `set f` is `toggle_set` (the value, no output). A patch without a
/// listed `tgl` is returned unchanged.
pub(crate) fn lower_listed_tgls(patch: Patch) -> Patch {
    use crate::control::{Arg, Edge, Node, NodeKind};
    if !patch.compat.follows_pd() {
        return patch;
    }
    let boxes = listed_gui_boxes();
    let tgls: Vec<usize> = boxes
        .iter()
        .filter(|b| b.cls == "tgl")
        .filter_map(|b| b.node)
        .filter(|&i| {
            patch.node(i).is_some_and(|n| {
                n.kind == NodeKind::Object
                    && n.name == "tgl"
                    && matches!(n.args.get(2), Some(Arg::Sym(s)) if s == "empty")
                    && matches!(n.args.get(3), Some(Arg::Sym(s)) if s == "empty")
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
        let (route, eq, mul, tb, tf) = (next, next + 1, next + 2, next + 3, next + 4);
        next += 5;
        p.nodes[at] = obj(t, "f", vec![Arg::Num(on as f64)]);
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
        edges.extend([
            wire(route, 0, t, 0),
            wire(route, 1, t, 1),
            wire(route, 2, tf, 0),
            wire(t, 0, eq, 0),
            wire(eq, 0, mul, 0),
            wire(mul, 0, tb, 0),
            wire(tb, 1, t, 1),
            wire(tf, 1, t, 1),
        ]);
        p.edges = edges;
        if let Some(m) = p.nesting.get(&t).cloned() {
            for k in [route, eq, mul, tb, tf] {
                p.nesting.insert(k, m);
            }
        }
    }
    p
}

impl<'a> QSim<'a> {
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
    /// which nothing stores into. A listed box of a class whose value is not reported yet (`bng`, `symbolatom`,
    /// `listbox`, the old dials, `knob`) is left out. Without the flag: no entry, no cell.
    pub(in crate::control) fn gui_cells(&mut self) -> (Vec<QGui>, u32) {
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
                // A float GUI's value object, a listed `tgl`'s `x_on` ([`lower_listed_tgls`]; a `tgl` the init
                // lowering moved has none and is left out).
                "hsl" | "vsl" | "nbx" | "hradio" | "vradio" | "floatatom" | "tgl" => {
                    match self.gui_value_cell(node) {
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
