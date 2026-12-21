//! libpd / pdlang mode: a `tabsend~` in a canvas below one tick (`block~ N`, `N < 64`; docs/DESIGN-block-unit.md, the
//! sub-tick `tabsend~` paragraph). Pd runs such a canvas `64 / N` times a tick, one after another at the canvas's place
//! in its parent's DSP chain, and `tabsend_perform` (`src/d_array.c` 646-670 at f009fd8d) stores `min(N, points)`
//! samples of its input from point 0 at each run: after the tick, point `j < min(N, points)` holds the input's sample
//! `64 - N + j` of the tick (the last run's), and the points from `N` on keep what they held (the table's load-time
//! points: the sender is the table's one writer, `tabsig::pd_tabsend`).
//!
//! That table is the tick's input vector shifted by `64 - N` samples, so the lowering puts a block unit ([`SUB_TAB`])
//! between the sender and its input: its output vector is the table's first 64 points after the tick, `out[j] = in[64 -
//! N + j]` for `j < N` and the load-time point `j` after that ([`emit_tail`]), and the sender stores it as a sender of a
//! canvas of 64 does. A `tabreceive~` that Pd runs after the sender's canvas reads the vector at its own sample (a later
//! segment than the unit's); one that Pd runs before it reads the vector stored a tick ago, from the sender's ring
//! (`tabsig::tabsend_runs_first`).
//!
//! The unit is put in two steps, because the control plans and the resolver's fan-in order are built from the patch
//! before the signal lowering's rewrites and know each connection by its place in the patch: the front end puts an
//! identity `*~ 1` in front of the sender ([`carry`]), which every plan reads as the Pd object it is, and the patch the
//! signal lowering reads has that box renamed [`SUB_TAB`] ([`window_tabsends`]), its connections unchanged.

use super::super::Patch;
use super::region::{canvas_of, sub_tick_of_canvas};
use super::{UnitCall, TICK};
use pdlang_front::compat::TableModel;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;
use pdlang_front::pdparse::{self, Arg, NodeKind};

/// The internal class of the unit in front of a sub-tick `tabsend~` ([`window_tabsends`]): one inlet, the sender's
/// input, and one outlet, the table's first 64 points after the tick. Its arguments are the canvas's block `N` and then
/// the table's load-time points `N .. min(points, 64)`. No patch box has the name (a class name holds no space).
pub(in crate::lower) const SUB_TAB: &str = "sub-tick tabsend~";

/// The block `N` of a [`SUB_TAB`] box: its first argument.
pub(in crate::lower) fn tail_n(n: &pdparse::Node) -> usize {
    match n.args.first() {
        Some(Arg::Num(d)) if *d >= 1.0 && *d < TICK as f64 => *d as usize,
        _ => unreachable!("a sub-tick tabsend~ window carries a block of 1 to 32 samples"),
    }
}

/// The load-time points `N ..` of the table a [`SUB_TAB`] box feeds: its arguments after the first.
pub(in crate::lower) fn tail_points(n: &pdparse::Node) -> Vec<f32> {
    n.args
        .iter()
        .skip(1)
        .map(|a| match a {
            Arg::Num(v) => *v as f32,
            Arg::Sym(_) => 0.0,
        })
        .collect()
}

/// The block length `N` of the canvas below one tick that runs the `tabsend~` `s` ([`sub_tick_of_canvas`]), `None` for
/// a sender of any other canvas.
pub(in crate::lower) fn sender_sub_tick(p: &Patch, s: &pdparse::Node) -> Option<usize> {
    if s.kind != NodeKind::Object || s.name != "tabsend~" {
        return None;
    }
    sub_tick_of_canvas(p, canvas_of(s.index.untyped()))
}

/// Is `m` an identity carrier of the `tabsend~` `s` ([`carry`]): a `*~ 1` of `s`'s canvas whose only connections out go
/// into `s`, with nothing into its right inlet?
fn is_carrier(p: &Patch, m: &pdparse::Node, s: usize) -> bool {
    m.kind == NodeKind::Object
        && m.name == "*~"
        && matches!(m.args.as_slice(), [Arg::Num(v)] if *v == 1.0)
        && canvas_of(m.index.untyped()) == canvas_of(s)
        && p.edges
            .iter()
            .filter(|e| e.src_node == m.index)
            .all(|e| e.dst_node == NodeId::from_untyped(s) && e.dst_inlet == InletIdx::new(0))
        && !p
            .edges
            .iter()
            .any(|e| e.dst_node == m.index && e.dst_inlet != InletIdx::new(0))
}

/// The node whose output alone is the input of the sub-tick `tabsend~` `s`: the source of every connection into it,
/// when they all come from one node's outlet 0 (`None` for a sender with no input or several sources).
pub(in crate::lower) fn sole_source(p: &Patch, s: usize) -> Option<usize> {
    let mut srcs = p
        .edges
        .iter()
        .filter(|e| e.dst_node == NodeId::from_untyped(s))
        .map(|e| (e.src_node, e.src_outlet));
    let first = srcs.next()?;
    (first.1 == OutletIdx::new(0) && srcs.all(|x| x == first)).then_some(first.0.untyped())
}

/// Is the input of the sub-tick `tabsend~` `s` its window: a [`SUB_TAB`] box or the carrier [`carry`] put there?
pub(in crate::lower) fn windowed(p: &Patch, s: usize) -> bool {
    sole_source(p, s)
        .and_then(|m| p.node(NodeId::from_untyped(m)))
        .is_some_and(|m| m.name == SUB_TAB || is_carrier(p, m, s))
}

/// libpd / pdlang mode, in the front end: `p` with an identity `*~ 1` between each connected `tabsend~` of a canvas
/// below one tick and its input (every connection into the sender goes into the `*~`'s left inlet, its outlet into the
/// sender), in the sender's canvas at an ordinal past every box and sub-canvas there. A sender already fed by such a
/// box alone keeps it. Every other patch is returned as it is.
pub(in crate::lower) fn carry(p: &Patch) -> Patch {
    if p.compat.rules().table_model() == TableModel::Hvcc {
        return p.clone();
    }
    let senders: Vec<usize> = p
        .nodes
        .iter()
        .filter(|s| sender_sub_tick(p, s).is_some())
        .filter(|s| p.edges.iter().any(|e| e.dst_node == s.index))
        .filter(|s| {
            // Only signals into the inlet: `tabsig::pd_tabsend`'s refusals name every other connection.
            p.edges.iter().filter(|e| e.dst_node == s.index).all(|e| {
                e.dst_inlet == InletIdx::new(0)
                    && p.node(e.src_node).is_some_and(|m| {
                        m.kind == NodeKind::Object
                            && (m.name.ends_with('~') || pdparse::is_sig_let(&m.name))
                    })
            })
        })
        .filter(|s| !windowed(p, s.index.untyped()))
        .map(|s| s.index.untyped())
        .collect();
    if senders.is_empty() {
        return p.clone();
    }
    let mut q = p.clone();
    for s in senders {
        let c = canvas_of(s);
        let base = c * pdparse::SUB_BASE;
        let past_nodes = q
            .nodes
            .iter()
            .filter(|m| canvas_of(m.index.untyped()) == c)
            .map(|m| m.index.untyped() - base + 1)
            .max()
            .unwrap_or(0);
        let past_boxes = q
            .canvases
            .values()
            .filter(|(parent, _)| *parent == c)
            .map(|(_, ord)| ord + 1)
            .max()
            .unwrap_or(0);
        let u = base + past_nodes.max(past_boxes);
        q.nodes.push(pdparse::Node {
            index: NodeId::from_untyped(u),
            kind: NodeKind::Object,
            name: "*~".to_string(),
            args: vec![Arg::Num(1.0)],
            body: Vec::new(),
        });
        for e in q
            .edges
            .iter_mut()
            .filter(|e| e.dst_node == NodeId::from_untyped(s))
        {
            e.dst_node = NodeId::from_untyped(u);
        }
        q.edges.push(pdparse::Edge {
            src_node: NodeId::from_untyped(u),
            src_outlet: OutletIdx::new(0),
            dst_node: NodeId::from_untyped(s),
            dst_inlet: InletIdx::new(0),
        });
    }
    q
}

/// libpd / pdlang mode: `p` with the carrier of each sub-tick `tabsend~` ([`carry`]) renamed [`SUB_TAB`], its arguments
/// the canvas's block and the table's load-time points past it (`points` gives a sender's table, `None` for a sender the
/// lowering refuses, whose carrier stays); `None` when nothing is renamed.
pub(in crate::lower) fn window_tabsends(
    p: &Patch,
    points: &dyn Fn(&pdparse::Node) -> Option<Vec<f32>>,
) -> Option<Patch> {
    if p.compat.rules().table_model() == TableModel::Hvcc {
        return None;
    }
    let windows: Vec<(usize, Vec<Arg>)> = p
        .nodes
        .iter()
        .filter_map(|s| {
            let n = sender_sub_tick(p, s)?;
            let m = sole_source(p, s.index.untyped())?;
            if !p
                .node(NodeId::from_untyped(m))
                .is_some_and(|m| is_carrier(p, m, s.index.untyped()))
            {
                return None;
            }
            let data = points(s)?;
            let mut args = vec![Arg::Num(n as f64)];
            args.extend(
                data.iter()
                    .take(TICK as usize)
                    .skip(n)
                    .map(|v| Arg::Num(*v as f64)),
            );
            Some((m, args))
        })
        .collect();
    if windows.is_empty() {
        return None;
    }
    let mut q = p.clone();
    for n in &mut q.nodes {
        if let Some((_, args)) = windows.iter().find(|(m, _)| *m == n.index.untyped()) {
            n.name = SUB_TAB.to_string();
            n.args = args.clone();
        }
    }
    Some(q)
}

/// The body of a [`SUB_TAB`] unit of block `n` and load-time points `tail` (`N ..`): `out[j] = in[64 - n + j]` for
/// `j < n`, then `tail`, then zeros (points past the table's end, which the sender does not store).
pub(in crate::lower) fn emit_tail(call: &UnitCall<'_, '_>, n: usize, tail: &[f32]) {
    let (b, i64t, f32t) = (call.builder, call.ctx.i64_type(), call.ctx.f32_type());
    let at = |p, k: usize| {
        // SAFETY: every unit vector is TICK words and `k < TICK`.
        unsafe { b.build_in_bounds_gep(f32t, p, &[i64t.const_int(k as u64, false)], "subtab") }
            .unwrap()
    };
    let t = TICK as usize;
    let (inp, out) = (call.ins[0], call.outs[0]);
    let bytes = call.ctx.i32_type().const_int((n * 4) as u64, false);
    b.build_memcpy(out, 4, at(inp, t - n), 4, bytes).unwrap();
    for k in n..t {
        let v = tail.get(k - n).copied().unwrap_or(0.0);
        b.build_store(at(out, k), f32t.const_float(v as f64))
            .unwrap();
    }
}

#[cfg(test)]
#[path = "subtab_tests.rs"]
mod subtab_tests;
