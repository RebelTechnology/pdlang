//! libpd / pdlang mode: vanilla Pd's old dials `hdl` / `vdl`, lowered to a graph of vanilla boxes.
//!
//! `hdl` / `vdl` are `dial_new` (src/g_radio.c at f009fd8d, :742-743, :677) = `radio_donew(.., old = 1)`: a radio with
//! `x_compat` set. Its state is the selected cell `x_on`, the cell last sent `x_on_old` and the change flag
//! `x_change`; a name starting with `v` only draws it vertically. In the compat branches:
//! * `radio_float` (:446-492) clips `(int)f` to 0..number-1 into `i`; when `x_change` and `i != x_on_old` it sends the
//!   list `(x_on_old, 0)`; then `x_on = x_on_old = i` and it sends `(i, 1)`. That is `set f` followed by a bang.
//! * `radio_bang` (:371-399): when `x_change` and `x_on != x_on_old` it sends `(x_on_old, 0)`; then `x_on_old = x_on`
//!   and it sends `(x_on, 1)`.
//! * `radio_set` (:347-368) moves `x_on` to the clipped index and sends nothing (`x_on_old` is kept).
//! * `single_change` / `double_change` (:592-605) set `x_change` to 0 / 1.
//! * `radio_loadbang` (:524-528) bangs at load when the init flag is set; `radio_donew` (:606-670) starts `x_on` and
//!   `x_on_old` at the saved index (clipped) with the init flag, at 0 without it.
//!
//! Each list goes out of the outlet (`outlet_list`) and to the send name; [`super::desugar_gui`]'s name pass has
//! already turned the send and receive names into `send` / `receive` boxes on the dial's outlet and inlet, under
//! `hradio`'s rules, so the box this pass sees has none. The graph, for N cells, change flag C and start index S:
//!
//! ```text
//! inlet -> [route bang float set single_change double_change list]
//!   bang -> T          float -> [t b f]: f -> I, then b -> T          set -> [list split 1]: its first atom -> I
//!   single_change -> [0( -> AND:1                                      double_change -> [1( -> AND:1
//!   list -> [list split 1]: its first atom -> [t b f]
//! A list of two or more atoms is `radio_float` of its first atom (`pd_defaultlist`, `obj_list`); a `set` with no
//! argument is refused by Pd's argument check (`bad arguments for message 'set'`) and changes nothing.
//!
//! A message Pd rejects (a `set` with a symbol or with nothing, a selector with no method) from a message box wired
//! straight into the dial never reaches this graph: [`super::iemmeth`] reads the dial as the radio it is and turns
//! the part into a print of Pd's post (`... to object 'hradio'`, `hradio: no method for '...'`). One that arrives
//! otherwise at run time does: a symbol `set` argument reaches `[i]`, and an unknown selector leaves by the route's
//! unconnected reject outlet with no post.
//! I = [i] -> [+ 0] -> [clip 0 N-1] -> ON:1           ON = [f S], OLD = [f S], HOLD = [f]
//! T = [t b b]: first OLD (-> NE:1, HOLD:1), then ON -> [t f f f]: NE:0, then OLD:1, then [pack 0 1]
//! NE = [!=] -> AND = [&& C] -> [sel 1] -> HOLD -> [pack 0 0]
//! [pack 0 0], [pack 0 1] -> [t a] -> every connection of the dial's outlet
//! ```
//!
//! With the init flag a new `[loadbang]` takes the dial's index and nesting (the init receivers' order places it where
//! the dial is, as [`super::lower_iemgui_init`] does) and bangs T; the route moves to a new index. A dial with no
//! outgoing connection is left as it is (an unconnected one is dropped by [`super::drop_inert_boxes`]; a fed one with
//! no output became a comment in the name pass), and so is every dial [`dial_record`] does not read or whose names
//! the name pass left: it keeps the refusal by name ([`super::HDL_VDL_REFUSAL`]).
//!
//! The `[+ 0]` after `[i]` turns a `-0` into `0`: Pd's radio takes `(int)f` (0 for -0.5), and pdlang's `[i]` sends
//! `-0` for a negative fraction where Pd's `pdint_float` (src/x_connective.c:43-46) sends `0`.

use super::{Arg, Edge, Node, NodeKind, Patch};
use pdlang_front::compat::ClassModel;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;

/// The old dial classes.
pub(crate) const PD_DIALS: &[&str] = &["hdl", "vdl"];

/// `IEM_RADIO_MAX` (src/g_all_guis.h:74): `clamp_radio` (src/g_radio.c:24-34) posts an error outside 1..=this.
const RADIO_MAX: i32 = 2048;

/// A dial's state at creation, read from its record.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Dial {
    /// `x_change`.
    pub change: bool,
    /// `x_number`.
    pub cells: i32,
    /// The init flag (`x_loadinit`).
    pub init: bool,
    /// `x_on` = `x_on_old` at creation.
    pub start: i32,
}

fn num(a: &[Arg], i: usize) -> f32 {
    match a.get(i) {
        Some(Arg::Num(v)) => *v as f32,
        _ => 0.0,
    }
}

/// The dial's state at creation (`radio_donew` :606-670), or `None` for a record pdlang does not lower: anything but
/// the saved 15-atom record (a bare box has taken Pd's default record in [`super::pd_class_aliases`]), or a number of
/// cells `clamp_radio` posts about.
pub(crate) fn dial_record(n: &Node) -> Option<Dial> {
    let a = &n.args;
    let float = |i: usize| matches!(a.get(i), Some(Arg::Num(_)));
    // `radio_donew`'s test of the saved record (:617-623): 15 atoms, these ones floats, the names a symbol or a float.
    if n.kind != NodeKind::Object
        || !PD_DIALS.contains(&n.name.as_str())
        || a.len() != 15
        || ![0, 1, 2, 3, 7, 8, 9, 10, 14].iter().all(|&i| float(i))
    {
        return None;
    }
    let cells = num(a, 3) as i32;
    if !(1..=RADIO_MAX).contains(&cells) {
        return None;
    }
    let init = (num(a, 2) as i32) & 1 == 1;
    // `on = fval`, an int, clipped to the cells; kept only with the init flag.
    let start = if init {
        (num(a, 14) as i32).clamp(0, cells - 1)
    } else {
        0
    };
    Some(Dial {
        change: num(a, 1) as i32 != 0,
        cells,
        init,
        start,
    })
}

fn has_name(n: &Node, i: usize) -> bool {
    !matches!(n.args.get(i), Some(Arg::Sym(s)) if s == "empty")
}

/// libpd / pdlang mode: every dial with an outgoing connection, no send / receive name left and a record
/// [`dial_record`] reads becomes the graph of this module's head. Every other patch is returned unchanged.
pub(crate) fn lower_pd_dials(patch: &Patch) -> Patch {
    if patch.compat.rules().class_model() == ClassModel::Hvcc {
        return patch.clone();
    }
    let todo: Vec<(usize, Dial)> = patch
        .nodes
        .iter()
        .filter(|n| !has_name(n, 4) && !has_name(n, 5))
        .filter(|n| patch.edges.iter().any(|e| e.src_node == n.index))
        .filter_map(|n| dial_record(n).map(|d| (n.index.untyped(), d)))
        .collect();
    if todo.is_empty() {
        return patch.clone();
    }
    let mut p = patch.clone();
    let mut next = p
        .nodes
        .iter()
        .map(|n| n.index.untyped() + 1)
        .max()
        .unwrap_or(0);
    for (g, d) in todo {
        let nesting = p.nesting.get(&NodeId::from_untyped(g)).cloned();
        let mut nodes: Vec<Node> = Vec::new();
        // Without the init flag the route keeps the dial's index (a diagnostic on it names the dial's box); with it
        // the dial's index is the new `loadbang`'s.
        let mut entry = if d.init { None } else { Some(g) };
        let mut add = |kind: NodeKind, name: &str, args: Vec<Arg>, body: &[&str]| -> usize {
            let i = entry.take().unwrap_or_else(|| {
                next += 1;
                next - 1
            });
            nodes.push(Node {
                index: NodeId::from_untyped(i),
                kind,
                name: name.to_string(),
                args,
                body: body.iter().map(|s| s.to_string()).collect(),
            });
            i
        };
        let sym = |s: &str| Arg::Sym(s.to_string());
        let f = |v: f64| Arg::Num(v);
        let obj = NodeKind::Object;
        let route_args = [
            "bang",
            "float",
            "set",
            "single_change",
            "double_change",
            "list",
        ];
        let route = add(
            obj,
            "route",
            route_args.iter().map(|s| sym(s)).collect(),
            &[],
        );
        let tf = add(obj, "t", vec![sym("b"), sym("f")], &[]);
        let set_args = add(obj, "list", vec![sym("split"), f(1.0)], &[]);
        let head = add(obj, "list", vec![sym("split"), f(1.0)], &[]);
        let int = add(obj, "i", Vec::new(), &[]);
        let plus0 = add(obj, "+", vec![f(0.0)], &[]);
        let clip = add(obj, "clip", vec![f(0.0), f((d.cells - 1) as f64)], &[]);
        let on = add(obj, "f", vec![f(d.start as f64)], &[]);
        let old = add(obj, "f", vec![f(d.start as f64)], &[]);
        let hold = add(obj, "f", Vec::new(), &[]);
        let ne = add(obj, "!=", Vec::new(), &[]);
        let and = add(obj, "&&", vec![f(if d.change { 1.0 } else { 0.0 })], &[]);
        let sel = add(obj, "sel", vec![f(1.0)], &[]);
        let t = add(obj, "t", vec![sym("b"), sym("b")], &[]);
        let t3 = add(obj, "t", vec![sym("f"), sym("f"), sym("f")], &[]);
        let p0 = add(obj, "pack", vec![f(0.0), f(0.0)], &[]);
        let p1 = add(obj, "pack", vec![f(0.0), f(1.0)], &[]);
        let exit = add(obj, "t", vec![sym("a")], &[]);
        let m0 = add(NodeKind::Placeholder, "msg", Vec::new(), &["0"]);
        let m1 = add(NodeKind::Placeholder, "msg", Vec::new(), &["1"]);
        // The dial's own connections: into the route, out of the exit (each in its place, so fan-out order is kept).
        for e in p.edges.iter_mut() {
            if e.dst_node == NodeId::from_untyped(g) {
                e.dst_node = NodeId::from_untyped(route);
            }
            if e.src_node == NodeId::from_untyped(g) {
                e.src_node = NodeId::from_untyped(exit);
            }
        }
        let wires = [
            (route, 0, t, 0),
            (route, 1, tf, 0),
            (route, 2, set_args, 0),
            (set_args, 0, int, 0),
            (route, 3, m0, 0),
            (route, 4, m1, 0),
            (route, 5, head, 0),
            (head, 0, tf, 0),
            (m0, 0, and, 1),
            (m1, 0, and, 1),
            (tf, 1, int, 0),
            (tf, 0, t, 0),
            (int, 0, plus0, 0),
            (plus0, 0, clip, 0),
            (clip, 0, on, 1),
            (t, 1, old, 0),
            (t, 0, on, 0),
            (old, 0, ne, 1),
            (old, 0, hold, 1),
            (on, 0, t3, 0),
            (t3, 2, ne, 0),
            (t3, 1, old, 1),
            (t3, 0, p1, 0),
            (ne, 0, and, 0),
            (and, 0, sel, 0),
            (sel, 0, hold, 0),
            (hold, 0, p0, 0),
            (p0, 0, exit, 0),
            (p1, 0, exit, 0),
        ];
        p.edges.extend(wires.iter().map(|&(s, so, dn, di)| Edge {
            src_node: NodeId::from_untyped(s),
            src_outlet: OutletIdx::new(so),
            dst_node: NodeId::from_untyped(dn),
            dst_inlet: InletIdx::new(di),
        }));
        if d.init {
            nodes.push(Node {
                index: NodeId::from_untyped(g),
                kind: NodeKind::Object,
                name: "loadbang".to_string(),
                args: Vec::new(),
                body: Vec::new(),
            });
            p.edges.push(Edge {
                src_node: NodeId::from_untyped(g),
                src_outlet: OutletIdx::new(0),
                dst_node: NodeId::from_untyped(t),
                dst_inlet: InletIdx::new(0),
            });
        }
        if let Some(m) = nesting {
            for n in &nodes {
                p.nesting.insert(n.index, m);
            }
        }
        // The node at the dial's index (the route or the `loadbang`) takes the dial's place; the others go last.
        let at = p
            .nodes
            .iter()
            .position(|n| n.index == NodeId::from_untyped(g))
            .expect("dial node");
        let own = nodes
            .iter()
            .position(|n| n.index == NodeId::from_untyped(g))
            .expect("node at the dial's index");
        p.nodes[at] = nodes.remove(own);
        p.nodes.extend(nodes);
    }
    p
}
