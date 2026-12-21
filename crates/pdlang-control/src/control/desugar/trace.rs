//! libpd / pdlang mode: vanilla Pd's `trace`, lowered to a graph of vanilla boxes.
//!
//! `trace` (src/x_interface.c at f009fd8d, :148-189): `trace_new` takes an optional name (`A_DEFSYM`: none, a symbol,
//! or Pd's float 0 read as the empty symbol; any other float fails the creation, extra atoms are ignored), starts its
//! count `x_f` at 0, adds a float inlet on `x_f` (the right inlet) and one outlet. `trace_anything` takes every
//! message of the left inlet: with `(int)x_f <= 0` it sends the message on unchanged (`outlet_anything`); with a
//! positive count and Pd's tracing off (`backtracer_cantrace`, src/m_obj.c, set only by a `pd set-tracing 1`
//! message) it posts `pd_error(x, "trace requested but tracing is not enabled")`, sets `x_f = 0` and sends nothing.
//! The name only labels the backtrace, which only tracing prints.
//!
//! A `trace` whose right inlet has no connection keeps its count at 0: it is a `[t a]`. One with a connection becomes,
//! the count read before the message is sent as Pd reads it:
//!
//! ```text
//! inlet -> [t a b]: b -> F = [f] (every connection of trace's right inlet into F:1)
//!   F -> [>= 1] -> [t f f]: first [== 0] -> SP:1, then [sel 1] -> [t b b]:
//!     first [trace requested but tracing is not enabled( -> [print error], then [0( -> F:1
//!   a -> SP = [spigot] -> [t a] -> every connection of trace's outlet
//! ```
//!
//! `(int)x_f > 0` is `x_f >= 1` (the conversion truncates toward 0; a NaN count is neither, and Pd's conversion of it
//! is not positive either). `[print error]` of the message `trace requested ...` prints Pd's `error: trace requested
//! ...` line.
//!
//! With tracing on, Pd sends the message and prints a backtrace (the libpd library honours `pd set-tracing`: measured
//! on the suite's oracle), which pdlang does not model: in a patch that holds a `set-tracing` atom anywhere, a
//! `trace` with its right inlet connected is left as it is and refused ([`TRACE_TRACING_REFUSAL`]); one without
//! keeps a count of 0 and still lowers (Pd passes every message then, tracing or not). hvcc has no `trace`: hvcc
//! mode keeps its refusal.

use super::{Arg, Edge, Node, NodeKind, Patch};
use pdlang_front::compat::ClassModel;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;

/// The refusal of a libpd / pdlang mode `trace` box [`lower_pd_traces`] leaves: its count can be set (its right inlet
/// is connected) in a patch that can turn Pd's tracing on.
pub(crate) const TRACE_TRACING_REFUSAL: &str = "is vanilla Pd's `trace` with its count inlet connected, in a patch \
     with a `set-tracing` message: with tracing on, Pd sends the message and prints a backtrace, which pdlang does \
     not lower";

/// The words of Pd's post for a positive count with tracing off (`trace_anything`).
pub(crate) const TRACE_POST: &[&str] = &[
    "trace",
    "requested",
    "but",
    "tracing",
    "is",
    "not",
    "enabled",
];

/// Does `trace_new` accept this box's arguments (`A_DEFSYM`)? None, a symbol, or the float 0 first.
pub(crate) fn trace_args_ok(n: &Node) -> bool {
    match n.args.first() {
        None | Some(Arg::Sym(_)) => true,
        Some(Arg::Num(v)) => *v == 0.0,
    }
}

/// Does any box of `patch` hold a `set-tracing` atom (a message to `pd` that can turn Pd's tracing on)?
pub(crate) fn may_set_tracing(patch: &Patch) -> bool {
    patch.nodes.iter().any(|n| {
        n.body.iter().any(|t| t == "set-tracing")
            || n.args
                .iter()
                .any(|a| matches!(a, Arg::Sym(s) if s == "set-tracing"))
    })
}

/// libpd / pdlang mode: every `trace` box whose arguments Pd accepts becomes the graph of this module's head (a `[t a]`
/// when its right inlet has no connection), except one with its right inlet connected in a patch
/// [`may_set_tracing`] holds. Every other patch is returned unchanged.
pub(crate) fn lower_pd_traces(patch: &Patch) -> Patch {
    if patch.compat.rules().class_model() == ClassModel::Hvcc {
        return patch.clone();
    }
    let tracing = may_set_tracing(patch);
    let todo: Vec<(usize, bool)> = patch
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Object && n.name == "trace" && trace_args_ok(n))
        .map(|n| {
            let counted = patch
                .edges
                .iter()
                .any(|e| e.dst_node == n.index && e.dst_inlet == InletIdx::new(1));
            (n.index.untyped(), counted)
        })
        .filter(|&(_, counted)| !(counted && tracing))
        .collect();
    if todo.is_empty() {
        return patch.clone();
    }
    let sym = |s: &str| Arg::Sym(s.to_string());
    let mut p = patch.clone();
    let mut next = p
        .nodes
        .iter()
        .map(|n| n.index.untyped() + 1)
        .max()
        .unwrap_or(0);
    for (g, counted) in todo {
        let at = p
            .nodes
            .iter()
            .position(|n| n.index == NodeId::from_untyped(g))
            .expect("trace node");
        if !counted {
            let n = &mut p.nodes[at];
            n.name = "t".to_string();
            n.args = vec![sym("a")];
            continue;
        }
        let nesting = p.nesting.get(&NodeId::from_untyped(g)).cloned();
        let mut nodes: Vec<Node> = Vec::new();
        // The entry `[t a b]` keeps the trace's index (a diagnostic on it names the trace's box).
        let mut entry = Some(g);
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
        let f = |v: f64| Arg::Num(v);
        let obj = NodeKind::Object;
        let t = add(obj, "t", vec![sym("a"), sym("b")], &[]);
        let count = add(obj, "f", Vec::new(), &[]);
        let ge = add(obj, ">=", vec![f(1.0)], &[]);
        let t2 = add(obj, "t", vec![sym("f"), sym("f")], &[]);
        let eq = add(obj, "==", vec![f(0.0)], &[]);
        let sel = add(obj, "sel", vec![f(1.0)], &[]);
        let t3 = add(obj, "t", vec![sym("b"), sym("b")], &[]);
        let post = add(NodeKind::Placeholder, "msg", Vec::new(), TRACE_POST);
        // `print`'s label is read from the box's raw tokens (`msg::print_label`).
        let print = add(obj, "print", vec![sym("error")], &["error"]);
        let zero = add(NodeKind::Placeholder, "msg", Vec::new(), &["0"]);
        let spigot = add(obj, "spigot", Vec::new(), &[]);
        let exit = add(obj, "t", vec![sym("a")], &[]);
        // The trace's own connections: the left inlet's into the entry (kept), the right inlet's into the count, the
        // outlet's out of the exit (each in its place, so fan-out order is kept).
        for e in p.edges.iter_mut() {
            if e.dst_node == NodeId::from_untyped(g) && e.dst_inlet == InletIdx::new(1) {
                e.dst_node = NodeId::from_untyped(count);
            }
            if e.src_node == NodeId::from_untyped(g) {
                e.src_node = NodeId::from_untyped(exit);
            }
        }
        let wires = [
            (t, 1, count, 0),
            (count, 0, ge, 0),
            (ge, 0, t2, 0),
            (t2, 1, eq, 0),
            (eq, 0, spigot, 1),
            (t2, 0, sel, 0),
            (sel, 0, t3, 0),
            (t3, 1, post, 0),
            (post, 0, print, 0),
            (t3, 0, zero, 0),
            (zero, 0, count, 1),
            (t, 0, spigot, 0),
            (spigot, 0, exit, 0),
        ];
        p.edges.extend(wires.iter().map(|&(s, so, dn, di)| Edge {
            src_node: NodeId::from_untyped(s),
            src_outlet: OutletIdx::new(so),
            dst_node: NodeId::from_untyped(dn),
            dst_inlet: InletIdx::new(di),
        }));
        if let Some(m) = nesting {
            for n in &nodes {
                p.nesting.insert(n.index, m);
            }
        }
        let own = nodes
            .iter()
            .position(|n| n.index == NodeId::from_untyped(g))
            .expect("node at the trace's index");
        p.nodes[at] = nodes.remove(own);
        p.nodes.extend(nodes);
    }
    p
}
