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
//! `LB_INIT` (`canvas_initbang`, sent when a file has been read, before any `LB_LOAD`) is not sent to a C external:
//! the one class described so far that acts on it, ELSE's `lb` / `loadbanger` with `-init`, is lowered here to
//! vanilla boxes before the externals are (`lower_else_lb`, which also takes its outlet count and `-fin`), and its
//! C is not called. So are ELSE's `initmess` (on `LB_LOAD`) and `sr~` / `nyquist~` (on `LB_INIT`, which have no
//! descriptor), first ([`elseinit`]), and before them ELSE's `message` (no descriptor, a message box) and `click`
//! (dropped: nothing headless sends it). A connection from an outlet a C external does not have is dropped with a
//! warning, as Pd drops it.
mod elseinit;

use super::super::ext_q::{else_lb_form, else_lb_refusal, is_else_lb, LOADBANG_CALL};
use super::super::hvinit::INIT_CANVAS_PARENT;
use super::super::warn::DROPPED_CONNECTION;
use super::{cerr, Arg, Diag, Edge, Node, NodeKind, Patch, Warning};
use crate::pdparse::{PdCanvas, SUB_BASE};
use pdlang_front::compat::ClassModel;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;

/// The C external whose outlet edge `e` leaves when the box has no outlet of that number: the box's outlets, as its
/// creation atoms give them (`ExtClass::box_outlets`).
fn missing_ext_outlet(p: &Patch, e: &Edge) -> Option<usize> {
    let n = p.node(e.src_node)?;
    if n.kind != NodeKind::Object || !super::super::is_lowered_external(&n.name) {
        return None;
    }
    let outs = super::super::ext::ext_class(&n.name)?
        .box_outlets(&n.args)
        .len();
    (e.src_outlet.index() >= outs).then_some(outs)
}

/// The `dropped-connection` warning of the edge `e` from outlet `e.src_outlet` of `n`, which has `outs` outlets.
fn dropped_warning(p: &Patch, n: &Node, e: &Edge, outs: usize) -> Warning {
    let to = p.node(e.dst_node).map(|d| d.name.as_str()).unwrap_or("");
    Warning::of(DROPPED_CONNECTION, cerr::<Diag>(n,
            &format!(
                "the connection from outlet {} into `{}` (node {}) inlet {} is dropped, as vanilla Pd drops it \
                 (\"connection failed\"): the box has {} outlet{}",
                e.src_outlet,
                to,
                e.dst_node,
                e.dst_inlet,
                outs,
                if outs == 1 { "" } else { "s" }
            ),
        ),
    )
}

/// libpd / pdlang mode: every connection from an outlet a lowered C external does not have (the outlets its
/// descriptor and its creation atoms give) is dropped with a `dropped-connection` warning. Pd's `canvas_connect` finds no such outlet, posts
/// "connection failed" and loads the patch without it (src/g_editor.c at f009fd8d).
fn drop_missing_ext_outlets(p: &Patch) -> Patch {
    let mut out = p.clone();
    out.edges.retain(|e| match missing_ext_outlet(p, e) {
        Some(outs) => {
            let n = p.node(e.src_node).expect("edge source");
            super::super::warn::emit(dropped_warning(p, n, e, outs));
            false
        }
        None => true,
    });
    out
}

/// libpd / pdlang mode: each ELSE `lb` / `loadbanger` box ([`is_else_lb`]) that [`else_lb_refusal`] lets through
/// becomes vanilla boxes that send what it sends, when it sends it (ELSE `Source/Control/loadbanger.c`):
///
/// * a `[t b ... b]` of its N outlets takes its edges: `loadbanger_bang` bangs the outlets from the last to the
///   first, as the trigger does, and every message into the box (its `bang`, `anything` and `click` methods) bangs
///   them all, as any message into the trigger does. A connection from an outlet past the N-th is dropped with a
///   `dropped-connection` warning, as Pd's `canvas_connect` fails it;
/// * without a flag a `[loadbang]` at the box's index feeds the trigger: Pd sends `LB_LOAD` to the box in the
///   load-time walk among the canvas's other boxes (`canvas_loadbangsubpatches`), where that `[loadbang]` fires;
/// * `-fin`: the `[loadbang]` feeds a `[del 0]` into the trigger: `clock_delay(x_clock, 0)` set in the same walk,
///   firing at time 0 after it, in the order the clocks were set (Pd's clock list keeps equal times in that order);
/// * `-init`: a `[loadbang]` of an init canvas ([`INIT_CANVAS_PARENT`]) feeds the trigger. Pd sends `LB_INIT`
///   when it has read a file (`canvas_initbang` from `binbuf_evalfile`): an abstraction instance's when the
///   instance is created, the root file's last, each before every `LB_LOAD`. Each file's own walk goes into its
///   `[pd]` sub-patches first, then its boxes in order, and an instance's file is read (and its `LB_INIT` sent)
///   before the box after it is created: the instances' order is the load-time walk's ([`super::super::hvinit::
///   pd_canvas_ranks`]: an instance whole before its parent's sub-patches and boxes), so the init loadbangs are
///   numbered in that rank and the box index. An `-init` inside an abstraction reaches only its instance, where
///   the walk ends at an inlet that only stores ([`super::super::ext_q::else_lb_init_escape`]).
///
/// The `loadbang` method sent as a message (`[loadbang(` into the box, which acts as the flag says) is taken as any
/// other message. A refused box stays as it is and is refused with its reason (`ext_q::ext_boxes`).
///
/// The boxes `inits` (the `sr~` / `nyquist~` boxes [`elseinit::lower_else_sr`] has given their value boxes, and the
/// nodes that stand for vanilla `savestate`'s replays, [`super::savestate`]) are lowered as `lb -init` boxes of one
/// outlet.
fn lower_else_lb(p: &Patch, inits: &[usize]) -> Patch {
    let mut out = p.clone();
    let mut next = out
        .nodes
        .iter()
        .map(|n| n.index.untyped() + 1)
        .max()
        .unwrap_or(0);
    let ranks = super::super::hvinit::pd_canvas_ranks(&p.pd_canvases);
    let root = ranks.get(&0).copied().unwrap_or(0);
    let one_init = super::super::ext_q::ElseLb {
        outs: 1,
        init: true,
        fin: false,
    };
    let mut todo: Vec<(&Node, super::super::ext_q::ElseLb)> = p
        .nodes
        .iter()
        .filter(|n| is_else_lb(n) && else_lb_refusal(p, n).is_none())
        .filter_map(|n| else_lb_form(n).ok().map(|f| (n, f)))
        .chain(
            p.nodes
                .iter()
                .filter(|n| inits.contains(&n.index.untyped()))
                .map(|n| (n, one_init)),
        )
        .collect();
    // the init boxes in Pd's init order first, so their loadbangs are numbered in it
    todo.sort_by_key(|(n, f)| {
        let c = n.index.untyped() / SUB_BASE;
        (!f.init, ranks.get(&c).copied().unwrap_or(root), n.index)
    });
    let canvas_max = p
        .pd_canvases
        .keys()
        .copied()
        .chain(p.nodes.iter().map(|n| n.index.untyped() / SUB_BASE))
        .max()
        .unwrap_or(0);
    let init_canvas = canvas_max + 1;
    let mut inits = 0usize;
    for (n, f) in todo {
        let g = n.index;
        let nest = out.nesting.get(&g).cloned();
        let trig = next;
        next += 1;
        out.nodes.retain(|m| m.index != g);
        let obj = |index: usize, name: &str, args: Vec<Arg>| Node {
            index: NodeId::from_untyped(index),
            kind: NodeKind::Object,
            name: name.to_string(),
            args,
            body: Vec::new(),
        };
        out.nodes.push(obj(
            trig,
            "t",
            (0..f.outs).map(|_| Arg::Sym("b".to_string())).collect(),
        ));
        let mut kept = Vec::with_capacity(out.edges.len());
        for e in std::mem::take(&mut out.edges) {
            if e.src_node == g && e.src_outlet >= OutletIdx::new(f.outs) {
                super::super::warn::emit(dropped_warning(p, n, &e, f.outs));
                continue;
            }
            let mut e = e;
            if e.src_node == g {
                e.src_node = NodeId::from_untyped(trig);
            }
            if e.dst_node == g {
                e.dst_node = NodeId::from_untyped(trig);
            }
            kept.push(e);
        }
        out.edges = kept;
        let lb = if f.init {
            let i = init_canvas * SUB_BASE + inits;
            inits += 1;
            i
        } else {
            g.untyped()
        };
        out.nodes.push(obj(lb, "loadbang", Vec::new()));
        let mut news = vec![trig, lb];
        if f.fin {
            let del = next;
            next += 1;
            out.nodes.push(obj(del, "del", vec![Arg::Num(0.0)]));
            for (s, d) in [(lb, del), (del, trig)] {
                out.edges.push(Edge {
                    src_node: NodeId::from_untyped(s),
                    src_outlet: OutletIdx::new(0),
                    dst_node: NodeId::from_untyped(d),
                    dst_inlet: InletIdx::new(0),
                });
            }
            news.push(del);
        } else {
            out.edges.push(Edge {
                src_node: NodeId::from_untyped(lb),
                src_outlet: OutletIdx::new(0),
                dst_node: NodeId::from_untyped(trig),
                dst_inlet: InletIdx::new(0),
            });
        }
        for t in out.nonfinite_args.iter_mut() {
            if t.0 == g {
                t.0 = NodeId::from_untyped(trig);
            }
        }
        if let Some(m) = nest {
            for i in news {
                out.nesting.insert(NodeId::from_untyped(i), m);
            }
        }
    }
    if inits > 0 {
        out.pd_canvases.insert(
            init_canvas,
            PdCanvas {
                parent: INIT_CANVAS_PARENT,
                ordinal: 0,
                abstraction: false,
            },
        );
    }
    out
}

/// Does the box `n` stand for a lowered C external with a `loadbang` method? An ELSE `lb` / `loadbanger` left as it
/// is ([`lower_else_lb`] refused it) keeps its index, so its refusal names its box.
fn has_loadbang_method(n: &Node) -> bool {
    n.kind == NodeKind::Object
        && !is_else_lb(n)
        && !super::super::ext_q::is_else_initmess(n)
        && super::super::is_lowered_external(&n.name)
        && super::super::ext::ext_class(&n.name)
            .is_some_and(|c| c.methods.iter().any(|m| m == "loadbang"))
}

/// libpd / pdlang mode: ELSE's `click` dropped and its `message`, `initmess`, `sr~` / `nyquist~` ([`elseinit`]) and
/// `lb` / `loadbanger` lowered to vanilla boxes ([`lower_else_lb`]), with vanilla `savestate`
/// ([`super::savestate`], whose replays fire among the `-init` bangs), a connection from
/// an outlet a C external lacks dropped ([`drop_missing_ext_outlets`]), then each lowered C external with a
/// `loadbang` method gets its load-time call (module doc). A patch with none of these, and hvcc mode (which loads
/// no descriptor), is returned unchanged.
pub(crate) fn lower_ext_loadbang(p: &Patch) -> Patch {
    if p.compat.rules().class_model() == ClassModel::Hvcc {
        return p.clone();
    }
    let clicked;
    let p = if p.nodes.iter().any(super::super::ext_q::is_else_click) {
        clicked = elseinit::lower_else_click(p);
        &clicked
    } else {
        p
    };
    let messaged;
    let p = if p.nodes.iter().any(super::super::ext_q::is_else_message) {
        messaged = elseinit::lower_else_message(p);
        &messaged
    } else {
        p
    };
    let initmess;
    let p = if p.nodes.iter().any(super::super::ext_q::is_else_initmess) {
        initmess = elseinit::lower_else_initmess(p);
        &initmess
    } else {
        p
    };
    let (saved, replays) = super::savestate::lower_pd_savestate(p);
    let p = &saved;
    let lowered;
    let p = if !replays.is_empty()
        || p.nodes
            .iter()
            .any(|n| is_else_lb(n) || super::super::ext_q::else_sr_class(n).is_some())
    {
        let (with_sr, mut inits) = elseinit::lower_else_sr(p);
        inits.extend(replays);
        lowered = lower_else_lb(&with_sr, &inits);
        &lowered
    } else {
        p
    };
    let dropped;
    let p = if p.edges.iter().any(|e| missing_ext_outlet(p, e).is_some()) {
        dropped = drop_missing_ext_outlets(p);
        &dropped
    } else {
        p
    };
    if !p.nodes.iter().any(has_loadbang_method) {
        return p.clone();
    }
    let mut out = p.clone();
    let mut next = out
        .nodes
        .iter()
        .map(|n| n.index.untyped() + 1)
        .max()
        .unwrap_or(0);
    let todo: Vec<usize> = p
        .nodes
        .iter()
        .filter(|n| has_loadbang_method(n))
        .map(|n| n.index.untyped())
        .collect();
    for g in todo {
        let body = next;
        // just past the box: `ext_q::is_load_call_edge` tells the call from a connection by it
        let msg = next + 1;
        next += 2;
        let at = out
            .nodes
            .iter()
            .position(|n| n.index == NodeId::from_untyped(g))
            .expect("external node");
        let mut ext = out.nodes[at].clone();
        ext.index = NodeId::from_untyped(body);
        out.nodes[at] = Node {
            index: NodeId::from_untyped(g),
            kind: NodeKind::Object,
            name: "loadbang".to_string(),
            args: Vec::<Arg>::new(),
            body: Vec::new(),
        };
        for e in out.edges.iter_mut() {
            if e.src_node == NodeId::from_untyped(g) {
                e.src_node = NodeId::from_untyped(body);
            }
            if e.dst_node == NodeId::from_untyped(g) {
                e.dst_node = NodeId::from_untyped(body);
            }
        }
        for t in out.nonfinite_args.iter_mut() {
            if t.0 == NodeId::from_untyped(g) {
                t.0 = NodeId::from_untyped(body);
            }
        }
        out.nodes.push(ext);
        out.nodes.push(Node {
            index: NodeId::from_untyped(msg),
            kind: NodeKind::Placeholder,
            name: "msg".to_string(),
            args: Vec::new(),
            body: LOADBANG_CALL.iter().map(|s| s.to_string()).collect(),
        });
        out.edges.push(Edge {
            src_node: NodeId::from_untyped(g),
            src_outlet: OutletIdx::new(0),
            dst_node: NodeId::from_untyped(msg),
            dst_inlet: InletIdx::new(0),
        });
        out.edges.push(Edge {
            src_node: NodeId::from_untyped(msg),
            src_outlet: OutletIdx::new(0),
            dst_node: NodeId::from_untyped(body),
            dst_inlet: InletIdx::new(0),
        });
        if let Some(m) = out.nesting.get(&NodeId::from_untyped(g)).cloned() {
            out.nesting.insert(NodeId::from_untyped(body), m);
            out.nesting.insert(NodeId::from_untyped(msg), m);
        }
    }
    out
}

#[cfg(test)]
#[path = "extload_tests.rs"]
mod extload_tests;

#[cfg(test)]
#[path = "extload/elseinit_tests.rs"]
mod elseinit_tests;
