//! Control boxes nothing can fire, in libpd / pdlang mode (docs/DESIGN-block-unit.md, BT5b4c).
//!
//! A compiled patch has no GUI: a `bng`, `tgl`, `floatatom` or `symbolatom` with no receive name and nothing wired into it
//! never sends, and neither does a message box nothing is wired into. Whatever only such a box can reach is dead too: a
//! control box of a reactive class (one that sends only when a message reaches it) fires only if one of its sources can.
//! Every box of any other class (`loadbang`, `metro`, `r`, `inlet`, a signal object with a control outlet, ...) is live.
//! Four things are then taken out of the patch before the reblocking check sees it, and only where a refusal would
//! follow from them:
//!
//! - a dead box inside a reblocking `block~` canvas that has a connection, with its connections (the check refuses a
//!   message into a region box, and the message never comes);
//! - a `tabwrite~` whose control connections all come from dead boxes (nothing starts it, so it writes nothing: it is not
//!   a writer of its table), with its connections;
//! - a reblocking `block~` canvas with no `outlet~` whose `tabsend~` tables nothing else names: its work has no effect
//!   anywhere, so the whole canvas is dropped;
//! - in a reblocking canvas the check still refuses, every box inside it that the never-fires drop (the control
//!   layer's `desugar/neverfire.rs`, which runs after the check) takes out, with its connections: such a box is not a
//!   member of its region ([`never_fire_drops`]). A dead chain there (`bng -> samplerate~ -> / 1024 -> osc~ ->
//!   tabwrite~`) would otherwise be refused for its `osc~`.
//!
//! A box that stays is exactly as before: a patch with none of the three shapes comes out unchanged.

use super::region::{canvas_of, is_region_block, region_signal_ok, strictly_within};
use pdlang_front::compat::GraphRules;
use pdlang_front::ids::NodeId;
use pdlang_front::pdparse::{self, Arg, Node, NodeKind, Patch};
use std::collections::{HashMap, HashSet};

/// The classes that send only when a message reaches them: a box of one whose sources are all dead is dead (it must have
/// a source: a bare one is not a root, `loadbang`-like or not).
const REACTIVE: &[&str] = &[
    "f", "float", "i", "int", "t", "trigger", "sel", "select", "route", "spigot", "moses", "+",
    "-", "*", "/", "pack", "unpack", "tabread", "bng", "tgl",
];

/// Is `a` (a GUI's name atom) no name at all?
fn unnamed(a: Option<&Arg>) -> bool {
    match a {
        None => true,
        Some(Arg::Sym(s)) => s == "empty" || s == "-",
        Some(Arg::Num(_)) => false,
    }
}

/// Does a record's atom at `i` read as a nonzero number (an IEM GUI's `init` flag)? Anything else counts as set, so the
/// box is live.
fn init_set(a: Option<&Arg>) -> bool {
    !matches!(a, Some(Arg::Num(v)) if *v == 0.0)
}

/// A box that sends nothing by itself and takes no message: dead whatever the patch wires out of it.
fn dead_root(n: &Node, has_in: bool) -> bool {
    if has_in {
        return false;
    }
    match (n.kind, n.name.as_str()) {
        // `bng size hold interrupt init send receive ...`
        (NodeKind::Object, "bng") => !init_set(n.args.get(3)) && unnamed(n.args.get(5)),
        // `tgl size init send receive ...`
        (NodeKind::Object, "tgl") => !init_set(n.args.get(1)) && unnamed(n.args.get(3)),
        // `floatatom width min max flag label receive send`: the atoms after `x y` (`n.body[5]` is the receive name)
        (NodeKind::Placeholder, "floatatom" | "symbolatom") => {
            matches!(n.body.get(5), Some(t) if t == "-" || t == "empty")
        }
        (NodeKind::Placeholder, "msg") => true,
        _ => false,
    }
}

/// The nodes of `p` that can never send, by index.
pub(in crate::lower) fn dead_nodes(p: &Patch) -> HashSet<usize> {
    let by_index: HashMap<usize, &Node> = p.nodes.iter().map(|n| (n.index.untyped(), n)).collect();
    let mut incoming: HashMap<usize, Vec<usize>> = HashMap::new();
    for e in &p.edges {
        incoming
            .entry(e.dst_node.untyped())
            .or_default()
            .push(e.src_node.untyped());
    }
    let mut dead: HashSet<usize> = HashSet::new();
    for n in &p.nodes {
        if dead_root(n, incoming.contains_key(&n.index.untyped())) {
            dead.insert(n.index.untyped());
        }
    }
    loop {
        let mut grew = false;
        for n in &p.nodes {
            if dead.contains(&n.index.untyped()) || !reactive(n) {
                continue;
            }
            let Some(srcs) = incoming.get(&n.index.untyped()) else {
                continue;
            };
            if srcs
                .iter()
                .all(|s| dead.contains(s) && by_index.contains_key(s))
            {
                dead.insert(n.index.untyped());
                grew = true;
            }
        }
        if !grew {
            return dead;
        }
    }
}

/// Does box `n` send only when a message reaches it (and it is not a source of its own kind)?
fn reactive(n: &Node) -> bool {
    match n.kind {
        NodeKind::Object => REACTIVE.contains(&n.name.as_str()),
        NodeKind::Placeholder => matches!(n.name.as_str(), "msg" | "floatatom" | "symbolatom"),
    }
}

/// Is a connection from `src` a plain signal one (a class whose only outlet is a signal)? Anything else into a
/// `tabwrite~` is a control connection of unknown liveness unless its source is dead.
fn signal_source(src: &Node) -> bool {
    pdparse::is_sig_let(&src.name)
        || region_signal_ok(&src.name)
        || matches!(src.name.as_str(), "cos~" | "sin~" | "phasor~" | "osc~")
}

/// The `tabwrite~` boxes that nothing can start: at least one control connection, every one from a dead box.
fn dead_writers(p: &Patch, dead: &HashSet<usize>) -> Vec<usize> {
    let by_index: HashMap<usize, &Node> = p.nodes.iter().map(|n| (n.index.untyped(), n)).collect();
    let mut out = Vec::new();
    for w in p
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Object && n.name == "tabwrite~")
    {
        let mut from_dead = 0;
        let mut other = false;
        for e in p.edges.iter().filter(|e| e.dst_node == w.index) {
            match by_index.get(&e.src_node.untyped()) {
                Some(s) if dead.contains(&s.index.untyped()) => from_dead += 1,
                Some(s) if signal_source(s) => {}
                _ => other = true,
            }
        }
        if from_dead > 0 && !other {
            out.push(w.index.untyped());
        }
    }
    out
}

/// The tables a node names: a symbol argument or a message-body token.
fn names(n: &Node) -> impl Iterator<Item = &str> {
    n.args
        .iter()
        .filter_map(|a| match a {
            Arg::Sym(s) => Some(s.as_str()),
            Arg::Num(_) => None,
        })
        .chain(n.body.iter().map(|s| s.as_str()))
}

/// The nodes of the reblocking canvas `c` with `outlet~` nowhere and no effect: every object is a class a region takes,
/// and no `tabsend~` of it writes a table another node names. Returns the region's nodes to drop.
fn effectless_region(p: &Patch, b: &Node) -> Option<Vec<usize>> {
    let c = canvas_of(b.index.untyped());
    if c == 0 {
        return None;
    }
    let inside: Vec<&Node> = p
        .nodes
        .iter()
        .filter(|n| strictly_within(p, canvas_of(n.index.untyped()), c))
        .collect();
    if inside.iter().any(|n| n.name == pdparse::SIG_LET_OUT) {
        return None;
    }
    let mut written: Vec<&str> = Vec::new();
    for n in &inside {
        if n.kind != NodeKind::Object {
            continue;
        }
        let ok = n.index == b.index
            || region_signal_ok(&n.name)
            || n.name == pdparse::SIG_LET_IN
            || super::region::REGION_FFT_OK.contains(&n.name.as_str())
            || n.name == "framp~";
        if !ok {
            return None;
        }
        if n.name == "tabsend~" {
            match n.args.first() {
                Some(Arg::Sym(t)) => written.push(t),
                _ => return None,
            }
        }
    }
    let own: HashSet<usize> = inside.iter().map(|n| n.index.untyped()).collect();
    for n in p.nodes.iter().filter(|n| !own.contains(&n.index.untyped())) {
        if names(n).any(|t| written.contains(&t)) {
            return None;
        }
    }
    // A canvas with no `tabsend~` either: nothing is dropped, so its refusal stands.
    if written.is_empty() {
        return None;
    }
    Some(inside.iter().map(|n| n.index.untyped()).collect())
}

/// `p` with the three shapes of the module docs taken out (pd modes); every other patch is returned as it is.
pub(in crate::lower) fn prune(p: &Patch) -> Patch {
    if p.compat.rules().graph_rules() == GraphRules::Hvcc {
        return p.clone();
    }
    let regions: Vec<&Node> = p.nodes.iter().filter(|n| is_region_block(n)).collect();
    let writers_exist = p
        .nodes
        .iter()
        .any(|n| n.kind == NodeKind::Object && n.name == "tabwrite~");
    if regions.is_empty() && !writers_exist {
        return p.clone();
    }
    let dead = dead_nodes(p);
    let touched = |i: usize| {
        p.edges
            .iter()
            .any(|e| e.src_node == NodeId::from_untyped(i) || e.dst_node == NodeId::from_untyped(i))
    };
    let mut drop: HashSet<usize> = HashSet::new();
    for b in &regions {
        let c = canvas_of(b.index.untyped());
        if c == 0 {
            continue;
        }
        for n in &p.nodes {
            if dead.contains(&n.index.untyped())
                && strictly_within(p, canvas_of(n.index.untyped()), c)
                && touched(n.index.untyped())
            {
                drop.insert(n.index.untyped());
            }
        }
    }
    drop.extend(dead_writers(p, &dead));
    if drop.is_empty() && regions.is_empty() {
        return p.clone();
    }
    let mut q = p.clone();
    q.edges
        .retain(|e| !drop.contains(&e.src_node.untyped()) && !drop.contains(&e.dst_node.untyped()));
    q.nodes.retain(|n| !drop.contains(&n.index.untyped()));
    // The region check runs on the pruned patch: a dead box no longer counts as a reader, nor as a message into the canvas.
    for b in &regions {
        if let Some(all) = effectless_region(&q, b) {
            let all: HashSet<usize> = all.into_iter().collect();
            q.edges.retain(|e| {
                !all.contains(&e.src_node.untyped()) && !all.contains(&e.dst_node.untyped())
            });
            q.nodes.retain(|n| !all.contains(&n.index.untyped()));
        }
    }
    let mut never: Option<HashSet<usize>> = None;
    for b in &regions {
        let c = canvas_of(b.index.untyped());
        if c == 0 || super::region::check(&q, b).is_ok() {
            continue;
        }
        let all = never.get_or_insert_with(|| never_fire_drops(p));
        let own: HashSet<usize> = all
            .iter()
            .copied()
            .filter(|&i| strictly_within(p, canvas_of(i), c))
            .collect();
        q.edges.retain(|e| {
            !own.contains(&e.src_node.untyped()) && !own.contains(&e.dst_node.untyped())
        });
        q.nodes.retain(|n| !own.contains(&n.index.untyped()));
    }
    q
}

/// The boxes of `p` that the never-fires drop takes out (`desugar_gui`, the control layer's `desugar/neverfire.rs`):
/// the objects with a connection that it turns into comments (a box with none is `drop_inert_boxes`', not the drop's).
/// The drop runs after the reblocking check, so [`prune`] asks for it here, on its own input (the patch before the
/// dead boxes above are taken out, whose chains the drop's rule starts from), and only for a canvas whose check
/// refuses. Its warnings are not printed here: the compile's own `desugar_gui` prints them.
pub(in crate::lower) fn never_fire_drops(p: &Patch) -> HashSet<usize> {
    let (out, _) =
        pdlang_control::control::warn::collect(|| pdlang_control::control::desugar_gui(p));
    let connected = |i: usize| {
        p.edges
            .iter()
            .any(|e| e.src_node == NodeId::from_untyped(i) || e.dst_node == NodeId::from_untyped(i))
    };
    p.nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Object && connected(n.index.untyped()))
        .filter(|n| {
            out.node(n.index)
                .is_some_and(|m| m.kind == NodeKind::Placeholder && m.name == "text")
        })
        .map(|n| n.index.untyped())
        .collect()
}

#[cfg(test)]
#[path = "monoblur_tests.rs"]
mod monoblur_tests;
