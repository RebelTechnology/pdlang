//! libpd / pdlang mode: a canvas of a larger block inside a canvas below one tick (docs/DESIGN-block-unit.md, the
//! nest paragraph). Pd's rule is `ugen_done_graph` (`src/d_ugen.c` 1141-1168 at f009fd8d) with the `inlet~` /
//! `outlet~` reblocking of `src/g_io.c` (`vinlet_dspprolog`, `voutlet_dspepilog`).
//!
//! A `block~ M` canvas whose parent runs at `N < M` samples a run (a canvas below one tick, `block~ N`, or a plain
//! sub-patch of one) gets `period = M / N`: Pd runs it once every `M / N` runs of its parent, on the first of them
//! (its phase counts from the start of DSP), over `M` samples. Each signal `inlet~` collects the parent's samples in a
//! buffer of `M` and hands the run the newest `M`, of which only the first `N` of the run's window have arrived: the
//! window starts `M - N` samples back, so the canvas reads its input `M - N` samples late. Each `outlet~` emits the
//! run's `M` samples `N` at a time from the run on, with no delay. With `M <= 64` every run lies inside one tick, after
//! the tick's messages, so the canvas's objects, which are per-sample classes ([`super::region::check_sub_tick`]),
//! compute what Pd computes when they run sample by sample in the parent's loop on an input `M - N` samples late. So
//! each signal `inlet~` of such a canvas lowers as a block unit that delays the tick's input vector by `M - N` samples
//! ([`lag_inlets`], [`emit_lag`]), and the canvas is otherwise a plain sub-patch whose delay lines see its own block
//! (`super::region::sub_tick_of_canvas`; 64 for `M = 64`).
//!
//! A block above 64 runs ahead of the ticks whose messages it should see, so it stays refused.

use super::super::switch::args_ok;
use super::super::{Patch, CTX_SLOT_BYTES};
use super::region::{blocks_of, canvas_of, sub_tick_n, sub_tick_of_canvas};
use super::{UnitCall, TICK};
use pdlang_front::compat::GraphRules;
use pdlang_front::ids::InletIdx;
use pdlang_front::pdparse::{self, Arg, NodeKind};

/// The internal class of a lagged `inlet~` ([`lag_inlets`]): a block unit of one inlet, the delayed input, and two
/// outlets, the delayed vector and the last tick's input, which the next tick's first `M - N` samples come from. A
/// refusal that names the unit shows this name; no patch box has it (a class name holds no space).
pub(in crate::lower) const NEST_LAG: &str = "lagged inlet~";

/// The block `M` of the `block~` box `o` of a canvas inside a canvas below one tick, when Pd runs that canvas over `M`
/// samples in step with the ticks: a block below one tick ([`sub_tick_n`]) or `block~ 64` (overlap 1, no resampling,
/// no offset).
pub(in crate::lower) fn nest_block_n(o: &pdparse::Node) -> Option<usize> {
    sub_tick_n(o).or_else(|| {
        (o.kind == NodeKind::Object
            && o.name == "block~"
            && matches!(o.args.first(), Some(Arg::Num(x)) if *x == 64.0)
            && args_ok(o))
        .then_some(64)
    })
}

/// `(M, N)` for canvas `c` when its own `block~ M` ([`nest_block_n`]) is larger than the block `N < 64` its parent
/// runs at: the canvas's `inlet~`s read `M - N` samples late.
pub(in crate::lower) fn canvas_nest(p: &Patch, c: usize) -> Option<(usize, usize)> {
    if c == 0 {
        return None;
    }
    let m = match blocks_of(p, c).as_slice() {
        [o] => nest_block_n(o)?,
        _ => return None,
    };
    let parent = match p.canvases.get(&c) {
        Some((parent, _)) if *parent != c => *parent,
        _ => return None,
    };
    let n = sub_tick_of_canvas(p, parent)?;
    (m > n).then_some((m, n))
}

/// Whether Pd reblocks canvas `c` below one tick or inside a canvas below one tick: its own `block~ M`
/// ([`nest_block_n`]) differs from the block its parent runs at ([`sub_tick_of_canvas`], 64 outside every canvas below
/// one tick; `src/d_ugen.c` `ugen_done_graph` sets `reblock` when the two differ). Pd's `outlet~` of such a canvas adds
/// its input into a buffer it zeroes after each copy to the parent (`voutlet_perform`, `voutlet_doepilog`,
/// `src/g_io.c`), so the parent reads `+0 + x`: a -0 leaves as +0. Every other such `outlet~` (a plain sub-patch,
/// `block~ N` inside `block~ N`, `block~ 64` in a canvas at 64) is borrowed: the parent reads the inner signal itself.
pub(in crate::lower) fn reblocks_below_tick(p: &Patch, c: usize) -> bool {
    if c == 0 {
        return false;
    }
    let m = match blocks_of(p, c).as_slice() {
        [o] => match nest_block_n(o) {
            Some(m) => m,
            None => return false,
        },
        _ => return false,
    };
    let parent = match p.canvases.get(&c) {
        Some((parent, _)) if *parent != c => *parent,
        _ => return false,
    };
    m != sub_tick_of_canvas(p, parent).unwrap_or(64)
}

/// libpd / pdlang mode: the patch the signal lowering reads for a patch with canvases below one tick, `None` when it is
/// `p` itself: each signal `inlet~` of a canvas [`canvas_nest`] names renamed [`NEST_LAG`] ([`rename_lagged`]), then a
/// window unit in front of each `tabsend~` of a canvas below one tick (`subtab::window_tabsends`). The control plans
/// and the class check keep the patch as written.
pub(in crate::lower) fn lag_inlets(p: &Patch) -> Option<Patch> {
    let lagged = rename_lagged(p);
    let q = lagged.as_ref().unwrap_or(p);
    let points = |s: &pdparse::Node| {
        super::super::eval::tabsig::pd_tabsend(p, s, &[])
            .ok()
            .flatten()
            .map(|d| d.to_vec())
    };
    super::subtab::window_tabsends(q, &points).or(lagged)
}

/// `p` with each signal `inlet~` of a canvas [`canvas_nest`] names renamed [`NEST_LAG`], its argument the lag `M - N`;
/// `None` when there is none.
fn rename_lagged(p: &Patch) -> Option<Patch> {
    if p.compat.rules().graph_rules() == GraphRules::Hvcc {
        return None;
    }
    let lags: Vec<(usize, usize)> = p
        .nodes
        .iter()
        .filter(|n| n.name == pdparse::SIG_LET_IN)
        .filter_map(|n| {
            canvas_nest(p, canvas_of(n.index.untyped())).map(|(m, k)| (n.index.untyped(), m - k))
        })
        .collect();
    if lags.is_empty() {
        return None;
    }
    let mut q = p.clone();
    for n in &mut q.nodes {
        if let Some((_, d)) = lags.iter().find(|(i, _)| *i == n.index.untyped()) {
            n.name = NEST_LAG.to_string();
            n.args = vec![Arg::Num(*d as f64)];
        }
    }
    Some(q)
}

/// The lag of a [`NEST_LAG`] box: its argument.
pub(in crate::lower) fn lag_of(n: &pdparse::Node) -> usize {
    match n.args.first() {
        Some(Arg::Num(d)) if *d >= 1.0 && *d < TICK as f64 => *d as usize,
        _ => unreachable!("a lagged inlet~ carries a lag of 1 to 63 samples"),
    }
}

/// The refusal, if any, of an `inlet~` of a canvas [`canvas_nest`] names inside canvas `c`: Pd's `inlet~` forwards a
/// message to the canvas's boxes, which the lagged input does not build; its only input is the parent's signal. With
/// the text, the `inlet~`'s node.
pub(in crate::lower) fn inlet_refusal(
    p: &Patch,
    within: &dyn Fn(usize) -> bool,
    is_signal: &dyn Fn(&pdparse::Node) -> bool,
) -> Option<(String, usize)> {
    for n in p
        .nodes
        .iter()
        .filter(|n| n.name == pdparse::SIG_LET_IN && within(canvas_of(n.index.untyped())))
    {
        let Some((m, k)) = canvas_nest(p, canvas_of(n.index.untyped())) else {
            continue;
        };
        let message = p.edges.iter().any(|e| {
            e.dst_node == n.index
                && (e.dst_inlet != InletIdx::new(0)
                    || p.node(e.src_node).is_none_or(|s| !is_signal(s)))
        });
        if message {
            return Some((
                format!(
                    "the `inlet~` (node {}) of a `block~ {}` canvas inside a canvas of a smaller block (`block~ {}`) \
                     takes a message: Pd delays its signal by {} samples, and a message into it is not built",
                    n.index,
                    m,
                    k,
                    m - k
                ),
                n.index.untyped(),
            ));
        }
    }
    None
}

/// The refusal, if any, of a delay line in a canvas below one tick that holds (or is) a canvas [`canvas_nest`] names:
/// the lagged `inlet~` is a block unit, which cuts the tick into segments that read every delay line before any is
/// written, so a line's read within the same tick is not built there. `within` says which canvases are the one checked
/// or below it; `delay_box` names the delay classes. With the text, the delay line's node.
pub(in crate::lower) fn delay_refusal(
    p: &Patch,
    within: &dyn Fn(usize) -> bool,
    delay_box: &dyn Fn(&pdparse::Node) -> bool,
) -> Option<(String, usize)> {
    let (m, n) = p
        .nodes
        .iter()
        .filter(|i| i.name == pdparse::SIG_LET_IN && within(canvas_of(i.index.untyped())))
        .find_map(|i| canvas_nest(p, canvas_of(i.index.untyped())))?;
    let d = p
        .nodes
        .iter()
        .filter(|d| delay_box(d) && within(canvas_of(d.index.untyped())))
        .min_by_key(|d| d.index)?;
    Some((
        format!(
            "`{}` (node {}) is a delay line beside a `block~ {}` canvas inside a canvas of a smaller block (`block~ {}`): \
             that canvas's `inlet~` reads {} samples late through a block unit, which cuts the tick, and a delay line \
             in a cut tick below one tick is not built",
            d.name,
            d.index,
            m,
            n,
            m - n
        ),
        d.index.untyped(),
    ))
}

/// The body of a [`NEST_LAG`] unit of lag `d`: `out0[i] = in[i - d]`, the first `d` samples from the last tick's input
/// (`out1`, zeros before the first tick), then `out1 = in`.
pub(in crate::lower) fn emit_lag(call: &UnitCall<'_, '_>, d: usize) {
    let (b, i64t, f32t) = (call.builder, call.ctx.i64_type(), call.ctx.f32_type());
    let at = |p, k: usize| {
        // SAFETY: every unit vector is TICK words and `k < TICK`.
        unsafe { b.build_in_bounds_gep(f32t, p, &[i64t.const_int(k as u64, false)], "nest.lag") }
            .unwrap()
    };
    let bytes = |k: usize| {
        call.ctx
            .i32_type()
            .const_int(k as u64 * CTX_SLOT_BYTES, false)
    };
    let t = TICK as usize;
    let (inp, out, last) = (call.ins[0], call.outs[0], call.outs[1]);
    b.build_memcpy(out, 4, at(last, t - d), 4, bytes(d))
        .unwrap();
    b.build_memcpy(at(out, d), 4, inp, 4, bytes(t - d)).unwrap();
    b.build_memcpy(last, 4, inp, 4, bytes(t)).unwrap();
}

#[cfg(test)]
#[path = "nest_tests.rs"]
mod nest_tests;
