//! libpd / pdlang mode: a `tabsend~` in a canvas below one tick (`block~ N`, `N < 64`; docs/DESIGN-block-unit.md, the
//! sub-tick `tabsend~` paragraph). Pd runs such a canvas `64 / N` times a tick, one after another at the canvas's place
//! in its parent's DSP chain, and `tabsend_perform` (`src/d_array.c` 646-670 at f009fd8d) stores `min(N, points)`
//! samples of its input from point 0 at each run: after the tick, point `j < min(N, points)` holds the input's sample
//! `64 - N + j` of the tick (the last run's), and the points from `N` on keep what they held (the table's load-time
//! points: the sender is the table's one writer, `tabsig::pd_tabsend`).
//!
//! That table is the tick's input vector shifted by `64 - N` samples, so the lowering puts a block unit
//! ([`SUB_TAB`], [`window_tabsends`]) between the sender and its input: its output vector is the table's first 64
//! points after the tick, `out[j] = in[64 - N + j]` for `j < N` and the load-time point `j` after that ([`emit_tail`]),
//! and the sender stores it as a sender of a canvas of 64 does. A `tabreceive~` that Pd runs after the sender's canvas
//! reads the vector at its own sample (a later segment than the unit's); one that Pd runs before it reads the vector
//! stored a tick ago, from the sender's ring (`tabsig::tabsend_runs_first`).

use super::super::Patch;
use super::region::{canvas_of, sub_tick_of_canvas};
use super::{UnitCall, TICK};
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
    sub_tick_of_canvas(p, canvas_of(s.index))
}

/// libpd / pdlang mode: `p` with a [`SUB_TAB`] unit between each connected `tabsend~` of a canvas below one tick and
/// its input (every signal edge into the sender goes into the unit, the unit's outlet into the sender), in the sender's
/// canvas at an ordinal past every box and sub-canvas there; `None` when there is none. `points` gives the table's
/// load-time points of a sender (`None`: a sender the lowering refuses, left as it is for that refusal).
pub(in crate::lower) fn window_tabsends(
    p: &Patch,
    points: &dyn Fn(&pdparse::Node) -> Option<Vec<f32>>,
) -> Option<Patch> {
    if !p.compat.follows_pd() {
        return None;
    }
    let senders: Vec<(usize, usize, Vec<f32>)> = p
        .nodes
        .iter()
        .filter(|s| p.edges.iter().any(|e| e.dst_node == s.index))
        .filter_map(|s| {
            let n = sender_sub_tick(p, s)?;
            let data = points(s)?;
            let tail = data.iter().take(TICK as usize).skip(n).copied().collect();
            Some((s.index, n, tail))
        })
        .collect();
    if senders.is_empty() {
        return None;
    }
    let mut q = p.clone();
    for (s, n, tail) in senders {
        let c = canvas_of(s);
        let base = c * pdparse::SUB_BASE;
        let past_nodes = q
            .nodes
            .iter()
            .filter(|m| canvas_of(m.index) == c)
            .map(|m| m.index - base + 1)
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
        let mut args = vec![Arg::Num(n as f64)];
        args.extend(tail.into_iter().map(|v| Arg::Num(v as f64)));
        q.nodes.push(pdparse::Node {
            index: u,
            kind: NodeKind::Object,
            name: SUB_TAB.to_string(),
            args,
            body: Vec::new(),
        });
        for e in q.edges.iter_mut().filter(|e| e.dst_node == s) {
            e.dst_node = u;
        }
        q.edges.push(pdparse::Edge {
            src_node: u,
            src_outlet: 0,
            dst_node: s,
            dst_inlet: 0,
        });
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
