//! libpd / pdlang mode: vanilla `savestate` (src/g_readwrite.c:20-88 at f009fd8d) lowered as what it does in a patch
//! that is never saved: its read-time replay.
//!
//! Pd's `savestate` has a list outlet, a bang outlet and one method, `savestate_list`. The bang outlet fires only
//! while the parent patch is saved (`savestate_doit`), which never happens on a headless device: its connections are
//! dropped with a `never-fires` warning. Outside a save the list method posts `savestate: ignoring message sent when
//! not saving parent`, for a list and for what Pd's default methods make a list (a bang, a float, a symbol); any other
//! selector posts `savestate: no method for '<sel>'` (`pd_defaultanything`). The inlet becomes `[route bang float
//! symbol list]`, its four cases a print of the first post into a new `[print error]` (Pd's error posts reach libpd's
//! print hook as `error: ...` lines), its reject outlet, through a `[list]`, a print of the second with the selector.
//!
//! The list outlet sends the `#A saved` records of the instance's parent file as that file is read
//! (`canvas_saved`, :80-88): the loader gives every `savestate` box of the instance's file the records, in file
//! order, as its body (`pdlang_front::pdtree::saved`). Pd sends each record to every `savestate` of the instance's
//! canvas in its list order, going into each sub-patch that is not an abstraction at its place, before the next
//! record. So per record and per box a new node (returned) and a `[list <atoms>(` box into the box's list-outlet
//! connections stand for one `outlet_list`; [`super::extload`] lowers each new node as an `lb -init` box of one
//! outlet. Its init loadbang fires after the instance's own init bangs (Pd sends `LB_INIT` to a file when it has
//! read it, before the parent reads the next record) and before every later instance's and the parent's: the nodes
//! are numbered in the instance's canvas past its boxes, so its canvas rank in the load-time walk orders them, and
//! every init bang fires before every `loadbang`. A `[list <atoms>(` sends what `outlet_list` sends: the atoms as a
//! list, a bang for none.

use super::super::warn::NEVER_FIRES;
use super::{cerr, Arg, Diag, Edge, Node, NodeKind, Patch, Warning};
use crate::pdparse::SUB_BASE;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;
use pdlang_front::pdtree::saved::RECORD_END;

/// Pd's post for a list into `savestate` outside a save.
pub(crate) const SAVESTATE_IGNORED: &str =
    "savestate: ignoring message sent when not saving parent";

/// Is `n` a `savestate` box?
fn is_savestate(n: &Node) -> bool {
    n.kind == NodeKind::Object && n.name == "savestate"
}

/// One past the last node index of canvas `c` in `p`.
fn next_in_canvas(p: &Patch, c: usize) -> usize {
    p.nodes
        .iter()
        .filter(|n| n.index.untyped() / SUB_BASE == c)
        .map(|n| n.index.untyped() + 1)
        .max()
        .unwrap_or(c * SUB_BASE)
}

/// The abstraction instance canvas that holds canvas `c` (itself, or the nearest such parent), `None` in the root
/// file.
fn instance_canvas(p: &Patch, mut c: usize) -> Option<usize> {
    while let Some(pc) = p.pd_canvases.get(&c) {
        if pc.abstraction {
            return Some(c);
        }
        c = pc.parent;
    }
    None
}

/// The `savestate` boxes `canvas_saved` reaches from canvas `c`, in its order: the canvas's list, each sub-patch that
/// is not an abstraction at its place.
fn saved_walk(p: &Patch, c: usize, out: &mut Vec<usize>) {
    // (place in the canvas's list, a box's node or a sub-patch's canvas)
    let mut items: Vec<(usize, Result<usize, usize>)> = p
        .nodes
        .iter()
        .filter(|n| is_savestate(n) && n.index.untyped() / SUB_BASE == c)
        .map(|n| (n.index.untyped() % SUB_BASE, Ok(n.index.untyped())))
        .chain(
            p.pd_canvases
                .iter()
                .filter(|(k, pc)| pc.parent == c && !pc.abstraction && **k != c)
                .map(|(k, pc)| (pc.ordinal, Err(*k))),
        )
        .collect();
    items.sort();
    for (_, it) in items {
        match it {
            Ok(g) => out.push(g),
            Err(k) => saved_walk(p, k, out),
        }
    }
}

/// The records of a `savestate` box's body: the atoms before each [`RECORD_END`].
fn records(n: &Node) -> Vec<Vec<String>> {
    n.body
        .split(|a| a == RECORD_END)
        .take(n.body.iter().filter(|a| *a == RECORD_END).count())
        .map(|r| r.to_vec())
        .collect()
}

fn edge(s: usize, so: OutletIdx, d: usize, di: usize) -> Edge {
    Edge {
        src_node: NodeId::from_untyped(s),
        src_outlet: so,
        dst_node: NodeId::from_untyped(d),
        dst_inlet: InletIdx::new(di),
    }
}

/// Adds a node of canvas `c` to `out` and returns its index.
fn add(
    out: &mut Patch,
    c: usize,
    kind: NodeKind,
    name: &str,
    args: Vec<Arg>,
    body: Vec<String>,
) -> usize {
    let index = next_in_canvas(out, c);
    out.nodes.push(Node {
        index: NodeId::from_untyped(index),
        kind,
        name: name.to_string(),
        args,
        body,
    });
    index
}

fn sym(s: &str) -> Arg {
    Arg::Sym(s.to_string())
}

fn words(s: &str) -> Vec<String> {
    s.split(' ').map(String::from).collect()
}

/// The inlet of the `savestate` box `g` (canvas `c`), fed by `ins`: the route of the module doc, which takes the
/// edges.
fn lower_inlet(out: &mut Patch, g: usize, ins: &[Edge]) {
    let c = g / SUB_BASE;
    let route = add(
        out,
        c,
        NodeKind::Object,
        "route",
        ["bang", "float", "symbol", "list"].map(sym).to_vec(),
        Vec::new(),
    );
    let bang = add(out, c, NodeKind::Object, "t", vec![sym("b")], Vec::new());
    let ignored = add(
        out,
        c,
        NodeKind::Placeholder,
        "msg",
        Vec::new(),
        words(SAVESTATE_IGNORED),
    );
    let list = add(out, c, NodeKind::Object, "list", Vec::new(), Vec::new());
    let nomethod = add(
        out,
        c,
        NodeKind::Placeholder,
        "msg",
        Vec::new(),
        words("savestate: no method for '\\$1'"),
    );
    let print = add(
        out,
        c,
        NodeKind::Object,
        "print",
        vec![sym("error")],
        vec!["error".to_string()],
    );
    for e in ins {
        out.edges
            .push(edge(e.src_node.untyped(), e.src_outlet, route, 0));
    }
    for k in 0..4 {
        out.edges.push(edge(route, OutletIdx::new(k), bang, 0));
    }
    out.edges.extend([
        edge(bang, OutletIdx::new(0), ignored, 0),
        edge(ignored, OutletIdx::new(0), print, 0),
        edge(route, OutletIdx::new(4), list, 0),
        edge(list, OutletIdx::new(0), nomethod, 0),
        edge(nomethod, OutletIdx::new(0), print, 0),
    ]);
    if let Some(m) = out.nesting.get(&NodeId::from_untyped(g)).cloned() {
        for i in [route, bang, ignored, list, nomethod, print] {
            out.nesting.insert(NodeId::from_untyped(i), m);
        }
    }
}

/// libpd / pdlang mode: every `savestate` box lowered as the module doc says. Returns the patch and the new nodes
/// that stand for the replays, in Pd's order, for [`super::extload`] to lower as `lb -init` boxes. A patch with no
/// `savestate` is returned as it is.
pub(crate) fn lower_pd_savestate(p: &Patch) -> (Patch, Vec<usize>) {
    if !p.nodes.iter().any(is_savestate) {
        return (p.clone(), Vec::new());
    }
    let mut out = p.clone();
    let boxes: Vec<&Node> = p.nodes.iter().filter(|n| is_savestate(n)).collect();
    // each box's list-outlet connections, which its replays take
    let mut targets: std::collections::HashMap<usize, Vec<(usize, InletIdx)>> = Default::default();
    for n in &boxes {
        let g = n.index;
        let bangs = out
            .edges
            .iter()
            .filter(|e| e.src_node == g && e.src_outlet == OutletIdx::new(1))
            .count();
        if bangs > 0 {
            super::super::warn::emit(Warning::of(NEVER_FIRES, cerr::<Diag>(n,
                    &format!(
                        "the right outlet bangs only while the parent patch is saved, which never happens on a \
                         headless device: its {} connection{} dropped",
                        bangs,
                        if bangs == 1 { " is" } else { "s are" }
                    ),
                ),
            ));
        }
        let ins: Vec<Edge> = out
            .edges
            .iter()
            .filter(|e| e.dst_node == g)
            .cloned()
            .collect();
        targets.insert(
            g.untyped(),
            out.edges
                .iter()
                .filter(|e| e.src_node == g && e.src_outlet == OutletIdx::new(0))
                .map(|e| (e.dst_node.untyped(), e.dst_inlet))
                .collect(),
        );
        out.edges.retain(|e| e.src_node != g && e.dst_node != g);
        if !ins.is_empty() {
            lower_inlet(&mut out, g.untyped(), &ins);
        }
        if let Some(m) = out.nodes.iter_mut().find(|m| m.index == g) {
            m.kind = NodeKind::Placeholder;
            m.name = "text".to_string();
            m.args.clear();
            m.body.clear();
        }
    }
    // the replays, per instance canvas in canvas order
    let mut instances: Vec<usize> = boxes
        .iter()
        .filter(|n| !n.body.is_empty())
        .filter_map(|n| instance_canvas(p, n.index.untyped() / SUB_BASE))
        .collect();
    instances.sort();
    instances.dedup();
    let mut replays = Vec::new();
    for ci in instances {
        let mut walk = Vec::new();
        saved_walk(p, ci, &mut walk);
        let Some(recs) = walk
            .iter()
            .filter_map(|g| p.node(NodeId::from_untyped(*g)))
            .find(|n| !n.body.is_empty())
            .map(records)
        else {
            continue;
        };
        for rec in &recs {
            for &g in &walk {
                let to = &targets[&g];
                if to.is_empty() {
                    continue;
                }
                let r = add(
                    &mut out,
                    ci,
                    NodeKind::Object,
                    "t",
                    vec![sym("b")],
                    Vec::new(),
                );
                let body = std::iter::once("list".to_string())
                    .chain(rec.iter().cloned())
                    .collect();
                let m = add(
                    &mut out,
                    g / SUB_BASE,
                    NodeKind::Placeholder,
                    "msg",
                    Vec::new(),
                    body,
                );
                out.edges.push(edge(r, OutletIdx::new(0), m, 0));
                out.edges.extend(
                    to.iter()
                        .map(|&(d, di)| edge(m, OutletIdx::new(0), d, di.index())),
                );
                if let Some(nest) = out.nesting.get(&NodeId::from_untyped(g)).cloned() {
                    out.nesting.insert(NodeId::from_untyped(r), nest);
                    out.nesting.insert(NodeId::from_untyped(m), nest);
                }
                replays.push(r);
            }
        }
    }
    (out, replays)
}

#[cfg(test)]
#[path = "savestate_tests.rs"]
mod savestate_tests;
