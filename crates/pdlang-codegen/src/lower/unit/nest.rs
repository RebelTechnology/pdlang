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
//! A block `M > 64` (a power of two, overlap 1, [`nest_region_m`]) spans several ticks, so its canvas lowers as a
//! region (`super::region`, a block unit at its place in the tick) whose owner runs at `N` ([`region_owner`]). Pd runs
//! it at the first run of its owner on a tick `t` with `t mod (M / 64) = 0`, after that tick's messages, so its value
//! cells are read at the region's call as at the root; its `inlet~` rings hold the owner's first `N` samples of that
//! tick before the run and the rest after it, so the input is `M - N` samples late (`super::region::emit`). A
//! `block~ M O` with an overlap `O` of 2 or 4 and a hop `H = M / O` of at least `N` is a nested region too: Pd runs it
//! once every `H / N` runs of its owner, which below one tick (`H < 64`) is several times a tick, at the owner's runs
//! whose piece of the tick is a multiple of `H` ([`region_owner_hop`]).
//!
//! A `switch~ M` with `M > N` is a nested region at every such `M`, `M <= 64` too, with the `switch~`'s flag. When it
//! turns on, Pd sets the canvas's phase, which counts the owner's runs modulo `P = M / N`, to the tick count modulo
//! `P` (`block_float`, `src/d_ugen.c` 263-274), so the run it is due at may be any run of the owner, and then its window
//! is Pd's `inlet~` ring in storage order, not oldest first (`super::region::emit`).

use super::super::switch::{args_ok, region_switch_flag};
use super::super::{Patch, CTX_SLOT_BYTES};
use super::region::{blocks_of, canvas_of, sub_tick_n, sub_tick_of_canvas};
use super::{UnitCall, TICK};
use pdlang_front::compat::GraphRules;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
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

/// The overlap argument of the `block~` box a `switch~ M` that makes a nested region becomes
/// (`switch::lower_switches`). Pd reads an overlap below 1 as 1 (`block_set`, `src/d_ugen.c` 177-178), and no other box
/// carries one the tests of a canvas below one tick ([`sub_tick_n`]) or of `block~ 64` ([`args_ok`]) take, so the
/// marked box reads as a region's at every `M`.
pub(in crate::lower) const NEST_SWITCH_OVERLAP: f64 = -1.0;

/// The block `M` of the `block~` or `switch~` box `o` of a canvas inside a canvas below one tick, when the canvas lowers
/// as a nested region: a power of two, no resampling, no offset, and overlap 1 with `M > 64` (Pd runs it once every
/// `M / N` runs of its owner) or an overlap `O` of 2 or 4 ([`nest_region_overlap`]; Pd runs it once every `M / (O N)`
/// runs, which [`region_owner_hop`] holds to at least 1). A `switch~`'s (or the `block~`'s it became,
/// [`region_switch_flag`]) is one at overlap 1 and every `M` above its owner's `N`: a lagged `inlet~` cannot skip the
/// runs Pd skips while it is off.
pub(in crate::lower) fn nest_region_m(p: &Patch, o: &pdparse::Node) -> Option<usize> {
    let (m, ov) = nest_region_args(o)?;
    if o.name == "switch~" || region_switch_flag(o).is_some() {
        let n = region_owner(p, canvas_of(o.index))?;
        return (ov == 1 && m > n).then_some(m);
    }
    (ov > 1 || m > TICK as usize).then_some(m)
}

/// The overlap `O` of a nested region's `block~` box `o` ([`nest_region_m`]): 1, 2 or 4.
pub(in crate::lower) fn nest_region_overlap(o: &pdparse::Node) -> usize {
    nest_region_args(o).map_or(1, |(_, ov)| ov)
}

/// The block and overlap of a `block~` or `switch~` box whose arguments are a power-of-two block, an overlap of 0, 1, 2
/// or 4 (0 is 1, as [`NEST_SWITCH_OVERLAP`] of a marked box is), no resampling and no offset.
fn nest_region_args(o: &pdparse::Node) -> Option<(usize, usize)> {
    if o.kind != NodeKind::Object
        || !matches!(o.name.as_str(), "block~" | "switch~")
        || o.args.is_empty()
        || o.args.len() > 4
    {
        return None;
    }
    let mut v = [0f64; 4];
    for (i, a) in o.args.iter().enumerate() {
        match a {
            Arg::Num(x) => v[i] = *x,
            Arg::Sym(_) => return None,
        }
    }
    let m = v[0];
    let ov = match v[1] {
        x if x == 0.0 || x == 1.0 => 1,
        x if x == NEST_SWITCH_OVERLAP && region_switch_flag(o).is_some() => 1,
        x if x == 2.0 || x == 4.0 => x as usize,
        _ => return None,
    };
    let plain = (v[2] == 0.0 || v[2] == 1.0) && v[3] == 0.0;
    (plain && m.fract() == 0.0 && m >= 1.0 && (m as u64).is_power_of_two())
        .then_some((m as usize, ov))
}

/// The hop `H = M / O` of the nested region canvas `c` and its owner's block `N`, when `H >= N`: Pd runs the canvas
/// once every `H / N` runs of its owner. `None` when `c` is no nested region or its hop is below its owner's block
/// (Pd's `frequency` above 1 there runs it several times within one run of its owner).
pub(in crate::lower) fn region_owner_hop(p: &Patch, c: usize) -> Option<(usize, usize)> {
    let o = match blocks_of(p, c).as_slice() {
        [o] => *o,
        _ => return None,
    };
    let m = nest_region_m(p, o)?;
    let n = region_owner(p, c)?;
    let h = m / nest_region_overlap(o);
    (h >= n).then_some((h, n))
}

/// The block `N < 64` of the owner of region canvas `c` ([`nest_region_m`]): the block its parent runs at
/// ([`sub_tick_of_canvas`]); `None` for a region whose parent runs at 64.
pub(in crate::lower) fn region_owner(p: &Patch, c: usize) -> Option<usize> {
    if c == 0 {
        return None;
    }
    match p.canvases.get(&c) {
        Some((parent, _)) if *parent != c => sub_tick_of_canvas(p, *parent),
        _ => None,
    }
}

/// The class a refusal names the block box of canvas `k` by: `switch~` or `block~`.
pub(in crate::lower) fn block_class(p: &Patch, k: usize) -> &'static str {
    match blocks_of(p, k).first() {
        Some(o) if o.name == "switch~" => "switch~",
        _ => "block~",
    }
}

/// `(M, N)` for canvas `c` when its own `block~ M` is a nested region's ([`nest_region_m`]) inside a canvas of block
/// `N` below one tick ([`region_owner`]).
pub(in crate::lower) fn canvas_region_nest(p: &Patch, c: usize) -> Option<(usize, usize)> {
    let m = match blocks_of(p, c).as_slice() {
        [o] => nest_region_m(p, o)?,
        _ => return None,
    };
    region_owner(p, c).map(|n| (m, n))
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
    let lags: Vec<(NodeId, usize)> = p
        .nodes
        .iter()
        .filter(|n| n.name == pdparse::SIG_LET_IN)
        .filter_map(|n| canvas_nest(p, canvas_of(n.index)).map(|(m, k)| (n.index, m - k)))
        .collect();
    if lags.is_empty() {
        return None;
    }
    let mut q = p.clone();
    for n in &mut q.nodes {
        if let Some((_, d)) = lags.iter().find(|(i, _)| *i == n.index) {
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
) -> Option<(String, NodeId)> {
    for n in p
        .nodes
        .iter()
        .filter(|n| n.name == pdparse::SIG_LET_IN && within(canvas_of(n.index)))
    {
        let Some((m, k)) = canvas_nest(p, canvas_of(n.index)) else {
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
                n.index,
            ));
        }
    }
    None
}

/// The refusal, if any, of a delay line in a canvas below one tick that holds (or is) a canvas [`canvas_nest`] or
/// [`canvas_region_nest`] names: the lagged `inlet~` and the nested region are block units, which cut the tick into
/// segments that read every delay line before any is written, so a line's read within the same tick is not built there.
/// `within` says which canvases are the one checked or below it; `delay_box` names the delay classes. With the text,
/// the delay line's node.
pub(in crate::lower) fn delay_refusal(
    p: &Patch,
    within: &dyn Fn(usize) -> bool,
    delay_box: &dyn Fn(&pdparse::Node) -> bool,
) -> Option<(String, NodeId)> {
    let lagged = p
        .nodes
        .iter()
        .filter(|i| i.name == pdparse::SIG_LET_IN && within(canvas_of(i.index)))
        .find_map(|i| canvas_nest(p, canvas_of(i.index)));
    // A nested region runs once every `H / N` runs of its owner (`H = M` at overlap 1), at each one when `H = N`.
    let (m, n, region) = match lagged {
        Some((m, n)) => (m, n, None),
        None => {
            let (m, n, h, k) = p
                .nodes
                .iter()
                .filter(|b| within(canvas_of(b.index)))
                .find_map(|b| {
                    let k = canvas_of(b.index);
                    let (m, n) = canvas_region_nest(p, k)?;
                    Some((m, n, region_owner_hop(p, k).map_or(m, |(h, _)| h), k))
                })?;
            (m, n, Some((h / n, block_class(p, k))))
        }
    };
    let d = p
        .nodes
        .iter()
        .filter(|d| delay_box(d) && within(canvas_of(d.index)))
        .min_by_key(|d| d.index)?;
    if let Some((period, shown)) = region {
        let runs = match period {
            1 => "at every run of its owner".to_string(),
            k => format!("once every {} runs of its owner", k),
        };
        return Some((
            format!(
                "`{}` (node {}) is a delay line beside a `{} {}` canvas inside a canvas of a smaller block \
                 (`block~ {}`): that canvas runs {} as a block unit, which cuts the tick, and a delay line in a cut \
                 tick below one tick is not built",
                d.name, d.index, shown, m, n, runs
            ),
            d.index,
        ));
    }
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
        d.index,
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
