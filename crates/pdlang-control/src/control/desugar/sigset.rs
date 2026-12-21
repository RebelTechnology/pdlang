//! libpd / pdlang mode: the messages a message box sends into a signal send or receive (`r~` / `receive~`, `s~` /
//! `send~`, `throw~`, `catch~`), as Pd 0.56-5 takes them (`src/d_global.c` at f009fd8d).
//!
//! * `receive~` and `throw~` have a `set` method (`sigreceive_set`, registered at 228; `sigthrow_set`, 398), which
//!   re-targets the box to the name it is given. Each box's DSP routine (`sigreceive_dsp`, `sigthrow_dsp`) calls it
//!   again with the name the box then holds, so a `set NAME` sent before DSP starts leaves the box as if it were
//!   created with NAME. When every edge into the box's inlet 0 that may carry a `set` comes from a message box whose
//!   one message is `set NAME` (one plain symbol, no `;` part) and that only `loadbang`s feed, all of one NAME, the box
//!   takes NAME as its argument and those edges are dropped ([`pd_sig_bus_messages`]). Several names, or a `set` box
//!   another source reaches (a re-target while the patch runs), keep their edges and their refusal.
//! * `receive~` and `catch~` have no `float` method, and `send~` (`s~`) and `catch~` no `set` (`sigsend_setup` 93-103,
//!   `sigcatch_setup` 313-320): Pd posts `error: <class>: no method for '<selector>'` (`pd_defaultanything`,
//!   `src/m_class.c`, the class's own name, `send~` for an `s~`) and the box is unchanged. An edge into inlet 0 from a
//!   message box all of whose messages are one such selector (a single number for `float`) is dropped with an
//!   `ignored-signal-message` warning, and re-pointed into a hidden `[t b]` -> `[<class>: no method for
//!   '<selector>'(` -> `[print error]`, which posts Pd's line each time a message arrives. A float into `s~` / `throw~`
//!   is the inlet's scalar (`CLASS_MAINSIGNALIN`) and is not touched here.
//!
//! hvcc mode, and every other edge, is unchanged.

use super::{add_post_line, cerr, Arg, Diag, Edge, Node, NodeKind, Patch, Warning};
use pdlang_front::compat::ClassModel;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::pdlex::atom_float;

/// Pd's class name for a signal bus box (an alias's target class), `None` for any other node.
fn bus_class(n: &Node) -> Option<&'static str> {
    if n.kind != NodeKind::Object {
        return None;
    }
    Some(match n.name.as_str() {
        "r~" | "receive~" => "receive~",
        "s~" | "send~" => "send~",
        "throw~" => "throw~",
        "catch~" => "catch~",
        _ => return None,
    })
}

/// The local messages of message box `n` when every one is known at compile time (no `$` word), else `None` (also
/// for any other node).
fn known_msgs(patch: &Patch, n: &Node) -> Option<Vec<Vec<String>>> {
    if n.kind != NodeKind::Placeholder || n.name != "msg" {
        return None;
    }
    let sp = super::super::msg::split_msg_in(patch.compat, n).ok()?;
    if sp.local.is_empty() || sp.local.iter().flatten().any(|t| t.starts_with('$')) {
        return None;
    }
    Some(sp.local)
}

/// The NAME of a message box `src` whose one message is `set NAME` (a plain symbol), with no `;` part, that only
/// `loadbang`s feed: Pd calls the box's target's `set` while the patch loads, before DSP starts.
fn load_set_name(patch: &Patch, src: usize) -> Option<String> {
    let n = patch.node(NodeId::from_untyped(src))?;
    if n.kind != NodeKind::Placeholder || n.name != "msg" {
        return None;
    }
    let sp = super::super::msg::split_msg_in(patch.compat, n).ok()?;
    if !sp.remote.is_empty() {
        return None;
    }
    let [m] = sp.local.as_slice() else {
        return None;
    };
    let [sel, name] = m.as_slice() else {
        return None;
    };
    if sel != "set" || !super::plain_symbol(name) || atom_float(patch.compat, name).is_some() {
        return None;
    }
    let mut ins = patch
        .edges
        .iter()
        .filter(|e| e.dst_node == NodeId::from_untyped(src))
        .peekable();
    ins.peek()?;
    ins.all(|e| {
        patch
            .node(e.src_node)
            .is_some_and(|s| s.kind == NodeKind::Object && s.name == "loadbang")
    })
    .then(|| name.clone())
}

/// The selector Pd's class `class` has no method for that every message of message box `src` has (`float` for a
/// single number each), when there is one: `float` into `receive~` / `catch~`, `set` into `send~` / `catch~`.
fn ignored_selector(patch: &Patch, class: &str, src: usize) -> Option<&'static str> {
    let msgs = known_msgs(patch, patch.node(NodeId::from_untyped(src))?)?;
    let all = |f: &dyn Fn(&[String]) -> bool| msgs.iter().all(|m| f(m));
    let float = all(&|m| matches!(m, [t] if atom_float(patch.compat, t).is_some()));
    let set = all(&|m| m.first().is_some_and(|t| t == "set"));
    match class {
        "receive~" if float => Some("float"),
        "catch~" if float => Some("float"),
        "send~" | "catch~" if set => Some("set"),
        _ => None,
    }
}

/// Whether node `src` may send a `set` (a message box naming it, a `$` word, or a box that passes messages on).
fn may_send_set(patch: &Patch, src: usize) -> bool {
    super::src_sends(patch, NodeId::from_untyped(src), &["set"]).meth
}

/// libpd / pdlang mode: the load-time `set` of `r~` / `receive~` / `throw~` written in as the box's name, and the
/// messages a signal bus box has no method for dropped with Pd's post (the module's head). Returns the rewritten
/// patch and one `ignored-signal-message` warning per dropped edge.
pub(crate) fn pd_sig_bus_messages(patch: &Patch) -> (Patch, Vec<Warning>) {
    if patch.compat.rules().class_model() == ClassModel::Hvcc
        || !patch.nodes.iter().any(|n| bus_class(n).is_some())
    {
        return (patch.clone(), Vec::new());
    }
    let mut p = patch.clone();
    let mut warns = Vec::new();
    // The re-targets: (box, NAME, the `set` edges).
    let mut renames: Vec<(usize, String, Vec<Edge>)> = Vec::new();
    for d in &patch.nodes {
        if !matches!(bus_class(d), Some("receive~" | "throw~")) {
            continue;
        }
        let sets: Vec<&Edge> = patch
            .edges
            .iter()
            .filter(|e| {
                e.dst_node == d.index
                    && e.dst_inlet == InletIdx::new(0)
                    && may_send_set(patch, e.src_node.untyped())
            })
            .filter(|e| !super::is_signal_obj(patch.node(e.src_node).expect("edge source exists")))
            .collect();
        let names: Option<Vec<String>> = sets
            .iter()
            .map(|e| load_set_name(patch, e.src_node.untyped()))
            .collect();
        let Some(mut names) = names.filter(|v| !v.is_empty()) else {
            continue;
        };
        names.sort();
        names.dedup();
        if names.len() != 1 {
            continue;
        }
        renames.push((
            d.index.untyped(),
            names.remove(0),
            sets.into_iter().cloned().collect(),
        ));
    }
    for (i, name, edges) in renames {
        p.edges.retain(|e| !edges.contains(e));
        if let Some(n) = p
            .nodes
            .iter_mut()
            .find(|n| n.index == NodeId::from_untyped(i))
        {
            n.args = vec![Arg::Sym(name.clone())];
            n.body = vec![name];
        }
    }
    // The ignored messages, on the edges the re-targets left.
    let mut next = p
        .nodes
        .iter()
        .map(|n| n.index.untyped() + 1)
        .max()
        .unwrap_or(0);
    let hits: Vec<(Edge, &'static str, &'static str)> = p
        .edges
        .iter()
        .filter(|e| e.dst_inlet == InletIdx::new(0))
        .filter_map(|e| {
            let class = bus_class(p.node(e.dst_node)?)?;
            ignored_selector(&p, class, e.src_node.untyped()).map(|sel| (e.clone(), class, sel))
        })
        .collect();
    for (e, class, sel) in hits {
        let d = p.node(e.dst_node).expect("edge target exists").clone();
        warns.push(Warning::of(super::super::warn::IGNORED_SIGNAL_MESSAGE, cerr::<Diag>(&d,
                &format!(
                    "a `{sel}` message from node {} into `{}` is ignored, as in Pd: `{class}` has no method for \
                     `{sel}` (Pd posts \"{class}: no method for '{sel}'\", and so does this build)",
                    e.src_node, d.name
                ),
            ),
        ));
        let Some(at) = p.edges.iter().position(|x| *x == e) else {
            continue;
        };
        p.edges[at] = Edge {
            src_node: e.src_node,
            src_outlet: e.src_outlet,
            dst_node: NodeId::from_untyped(next),
            dst_inlet: InletIdx::new(0),
        };
        let nest = patch.nesting.get(&e.src_node).cloned();
        add_post_line(
            &mut p,
            nest,
            NodeId::from_untyped(next),
            &format!("{class}: no method for '{sel}'"),
        );
        next += 3;
    }
    (p, warns)
}
