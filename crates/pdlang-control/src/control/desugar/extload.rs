//! libpd / pdlang mode: the `loadbang` method of a C external, called when the patch loads.
//!
//! Pd sends `loadbang` with the argument `LB_LOAD` (0) to every object of a canvas that has the method, after the
//! canvas's sub-patches, in the canvas's object order (`canvas_loadbangsubpatches`, src/g_canvas.c:1157-1173 at
//! f009fd8d): a vanilla `[loadbang]` and an external's method share one walk, so ELSE's `lb`, `loadbanger` and
//! `initmess` fire among the patch's `[loadbang]`s in creation order. [`lower_ext_loadbang`] gives every lowered C
//! external whose descriptor lists the method its call: the box's node index becomes a `[loadbang]` that sends the
//! message `loadbang 0` into the external, which moves to a new index with every edge and its nesting. The new
//! `[loadbang]` keeps the box's place, so the init order (`hvinit::pd_init_order`, Pd's load-time walk) fires it where
//! Pd sends the box its `loadbang`, and the message reaches the external as a call of its method.
//!
//! `LB_INIT` (`canvas_initbang`, sent when a file has been read, before any `LB_LOAD`) is not sent: the classes
//! described so far act on it only with a symbol creation argument (`lb -init`), which pdlang refuses for a C
//! external.
use super::{Arg, Edge, Node, NodeKind, Patch};

/// The message the new `[loadbang]` sends into the external: its `loadbang` method with Pd's `LB_LOAD`.
pub(crate) const LOADBANG_CALL: [&str; 2] = ["loadbang", "0"];

/// Does the box `n` stand for a lowered C external with a `loadbang` method?
fn has_loadbang_method(n: &Node) -> bool {
    n.kind == NodeKind::Object
        && super::super::is_lowered_external(&n.name)
        && super::super::ext::ext_class(&n.name)
            .is_some_and(|c| c.methods.iter().any(|m| m == "loadbang"))
}

/// libpd / pdlang mode: each lowered C external with a `loadbang` method gets its load-time call (module doc). A
/// patch with none, and hvcc mode (which loads no descriptor), is returned unchanged.
pub(crate) fn lower_ext_loadbang(p: &Patch) -> Patch {
    if p.compat.follows_hvcc() || !p.nodes.iter().any(has_loadbang_method) {
        return p.clone();
    }
    let mut out = p.clone();
    let mut next = out.nodes.iter().map(|n| n.index + 1).max().unwrap_or(0);
    let todo: Vec<usize> = p
        .nodes
        .iter()
        .filter(|n| has_loadbang_method(n))
        .map(|n| n.index)
        .collect();
    for g in todo {
        let body = next;
        let msg = next + 1;
        next += 2;
        let at = out
            .nodes
            .iter()
            .position(|n| n.index == g)
            .expect("external node");
        let mut ext = out.nodes[at].clone();
        ext.index = body;
        out.nodes[at] = Node {
            index: g,
            kind: NodeKind::Object,
            name: "loadbang".to_string(),
            args: Vec::<Arg>::new(),
            body: Vec::new(),
        };
        for e in out.edges.iter_mut() {
            if e.src_node == g {
                e.src_node = body;
            }
            if e.dst_node == g {
                e.dst_node = body;
            }
        }
        for t in out.nonfinite_args.iter_mut() {
            if t.0 == g {
                t.0 = body;
            }
        }
        out.nodes.push(ext);
        out.nodes.push(Node {
            index: msg,
            kind: NodeKind::Placeholder,
            name: "msg".to_string(),
            args: Vec::new(),
            body: LOADBANG_CALL.iter().map(|s| s.to_string()).collect(),
        });
        out.edges.push(Edge {
            src_node: g,
            src_outlet: 0,
            dst_node: msg,
            dst_inlet: 0,
        });
        out.edges.push(Edge {
            src_node: msg,
            src_outlet: 0,
            dst_node: body,
            dst_inlet: 0,
        });
        if let Some(m) = out.nesting.get(&g).cloned() {
            out.nesting.insert(body, m);
            out.nesting.insert(msg, m);
        }
    }
    out
}

#[cfg(test)]
#[path = "extload_tests.rs"]
mod extload_tests;
