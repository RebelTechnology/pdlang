//! The block-unit seam (docs/DESIGN-block-unit.md section 2): the cut of the fused per-sample loop at a block unit.
//!
//! A **unit** is a node whose body is a function over 64-sample vectors (`fft~`, `ifft~`, `rfft~` and `rifft~`,
//! `unit/fft.rs`; `framp~`, `unit/framp.rs`; the tests add the identity `block_unit_copy~`; a C external such as
//! `lrshift~` is one whose body is the external's own `perform` run by the externals runtime, `unit/ext.rs`, except inside a
//! reblocked canvas, where its body is emitted over the canvas's block length, `unit/lrshift.rs`; one with no signal
//! outlet, `avg~`, is a sink no tree reaches, which the resolver adds to the units itself). Its inputs are whole
//! tick vectors, so a tick that holds a unit runs as segments: segment 0 is
//! the per-sample loop over the nodes the level-0 units read, then those units run, then segment 1, and so on; the last
//! segment holds every sink (`dac~`, `s~` / `throw~` rings, delay writers). Each segment is one [`emit_block_loop`]
//! call over the tick's 64 samples.
//!
//! - A unit's level is the number of units on its deepest input path ([`build_plan`]); the loop that feeds it is
//!   segment `level`.
//! - A node evaluated in one segment whose value a later segment also reads is evaluated once, stored in a 64-float
//!   `tap<K>` buffer at the end of its sample and seeded into the later segment's memo at the sample start, so a
//!   stateful node still advances once per sample. The message-driven kernels and the delay / ring reads are seeded
//!   by the first segment alone; a later segment takes them through a tap.
//! - A unit input is the 64-word buffer `unit<K>_in<E>`, an output `unit<K>_out<P>`; a later segment seeds
//!   [`Signal::UnitOut`] from it.
//! - Message delivery and the loading of message-written cells run in the first segment; the sample clock and the
//!   tick cells advance in the last (`abi.rs`, [`SegRole`]).
//!
//! A patch without a unit has the single segment [`SegRole::Only`], which `emit_block_loop` lowers as it always did.

pub(in crate::lower) mod dead;
pub(in crate::lower) mod ext;
mod fft;
mod framp;
mod garrfold;
pub(in crate::lower) mod loadfix;
mod lrshift;
pub(in crate::lower) mod nest;
pub(in crate::lower) mod region;
pub(in crate::lower) mod subtab;

use super::abi::{emit_block_loop, OutBufs, SampleGraph, SegRole};
use super::eval::TabW;
use super::memo::*;
use super::{
    entry_alloca, Builder, Context, CtlRt, DelayRt, FilterInstance, FunctionValue, IntPredicate,
    IntValue, Module, OscInstance, Patch, PointerValue, Signal, StateAlloc, CTX_SLOT_BYTES,
};
use pdlang_front::compat::{FasterKernel, GraphRules};
use pdlang_front::diag;
use pdlang_front::diag::Diag;
use pdlang_front::ids::NodeId;
use std::collections::{HashMap, HashSet};

/// The Pd tick: a unit's vectors are this long.
const TICK: u64 = 64;

/// The class name of the identity unit the tests register.
#[cfg(test)]
pub(in crate::lower) const COPY_UNIT: &str = "block_unit_copy~";

/// The float type a unit's kernel computes in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::lower) enum KernelFloat {
    /// binary32: the pdlang-mode kernel (deviation `fft-float`) of a patch without `framp~`, and any kernel under
    /// `-fprecision=single`.
    F32,
    /// binary64: what Pd computes in: libpd mode, and pdlang mode in a patch that holds `framp~`.
    F64,
}

/// What a unit body is called with: the module and builder it emits into, the kernel's float type, and the input and
/// output vectors (each `n` binary32 floats: `TICK` for a unit of the patch's own tick, the canvas's block length for a
/// unit inside a reblocked canvas).
pub(in crate::lower) struct UnitCall<'a, 'ctx> {
    pub(in crate::lower) ctx: &'ctx Context,
    pub(in crate::lower) module: &'a Module<'ctx>,
    pub(in crate::lower) builder: &'a Builder<'ctx>,
    pub(in crate::lower) float: KernelFloat,
    /// The number of samples of the vectors.
    pub(in crate::lower) n: usize,
    /// ctx words the body may use as work vectors ([`fft::scratch_words`]), `None` for a stack array.
    pub(in crate::lower) scratch: Option<PointerValue<'ctx>>,
    pub(in crate::lower) ins: &'a [PointerValue<'ctx>],
    pub(in crate::lower) outs: &'a [PointerValue<'ctx>],
}

/// A unit body: emits the block-rate function of the tick's input vectors into its output vectors.
type UnitBodyFn = for<'a, 'ctx> fn(&UnitCall<'a, 'ctx>);

/// What runs a unit each tick: IR the compiler emits, or the `perform` routine of a C external through the runtime.
#[derive(Clone, Copy)]
pub(in crate::lower) enum UnitBody {
    /// A body emitted into the tick function ([`UnitBodyFn`]).
    Emitted(UnitBodyFn),
    /// A transform of a canvas below one tick (`region::is_sub_tick_transform`), with that canvas's block length `N`:
    /// Pd runs the canvas `64 / N` times a tick back to back, each run transforming its own `N` samples, so the body
    /// runs `64 / N` times over the vectors' consecutive `N`-sample chunks.
    Chunked(UnitBodyFn, usize),
    /// A C external (`unit/ext.rs`): one `pdlang_ext_perform(instance)` call.
    External,
    /// A reblocked canvas (`unit/region.rs`): the rings and the inner loop of [`UnitInst::region`].
    Region,
    /// A `lrshift~` inside a reblocked canvas, with its creation argument (`unit/lrshift.rs`): Pd's kernel over the
    /// canvas's block length.
    Shift(i64),
    /// The signal `inlet~` of a canvas of a larger block inside a canvas below one tick, with its lag in samples
    /// (`unit/nest.rs`).
    Lag(usize),
    /// The window in front of a `tabsend~` of a canvas below one tick, with that canvas's block length
    /// (`unit/subtab.rs`).
    Tail(usize),
}

/// What a unit class is: its signal inlets and outlets and its body.
#[derive(Clone, Copy)]
pub(in crate::lower) struct UnitClass {
    pub(in crate::lower) n_in: usize,
    pub(in crate::lower) n_out: usize,
    pub(in crate::lower) body: UnitBody,
}

/// The unit class `name` names in `patch`, if any: the FFT family (`fft~` / `ifft~` / `framp~`: two signal inlets,
/// two outlets; `rfft~`: one inlet, two outlets; `rifft~`: two inlets, one outlet), in the tests the identity unit,
/// and, when the patch's mode follows Pd, the C externals the lowering builds ([`ext::lowered_class`]), with the
/// lets of their `inlets` / `outlets` lines (a box's own are [`unit_class_at`]'s).
pub(in crate::lower) fn unit_class(patch: &Patch, name: &str) -> Option<UnitClass> {
    let emitted = |n_in, n_out, body| {
        Some(UnitClass {
            n_in,
            n_out,
            body: UnitBody::Emitted(body),
        })
    };
    match name {
        "fft~" => emitted(2, 2, fft::fft_body),
        "ifft~" => emitted(2, 2, fft::ifft_body),
        "rfft~" => emitted(1, 2, fft::rfft_body),
        "rifft~" => emitted(2, 1, fft::rifft_body),
        "framp~" => emitted(2, 2, framp::framp_body),
        #[cfg(test)]
        COPY_UNIT => emitted(1, 1, copy_body),
        // The lag itself is the box's argument ([`unit_class_at`]).
        nest::NEST_LAG => Some(UnitClass {
            n_in: 1,
            n_out: 2,
            body: UnitBody::Lag(0),
        }),
        // The block length is the box's argument ([`unit_class_at`]).
        subtab::SUB_TAB => Some(UnitClass {
            n_in: 1,
            n_out: 1,
            body: UnitBody::Tail(0),
        }),
        _ => ext::lowered_class(patch, name).map(|c| UnitClass {
            n_in: pdlang_control::control::ExtClass::signal_lets(&c.inlets),
            n_out: pdlang_control::control::ExtClass::signal_lets(&c.outlets),
            body: UnitBody::External,
        }),
    }
}

/// The unit class the box `node` is: a region (`block~ N` over a sub-patch canvas) or the class its name names.
pub(in crate::lower) fn unit_class_at(
    patch: &Patch,
    node: &pdlang_front::pdparse::Node,
) -> Option<UnitClass> {
    if patch.compat.rules().graph_rules() == GraphRules::Pd && region::is_region_block(node) {
        return region::class_of(patch, node);
    }
    if node.name == nest::NEST_LAG {
        return Some(UnitClass {
            n_in: 1,
            n_out: 2,
            body: UnitBody::Lag(nest::lag_of(node)),
        });
    }
    if node.name == subtab::SUB_TAB {
        return Some(UnitClass {
            n_in: 1,
            n_out: 1,
            body: UnitBody::Tail(subtab::tail_n(node)),
        });
    }
    let class = unit_class(patch, &node.name)?;
    match class.body {
        UnitBody::Emitted(body)
            if patch.compat.rules().graph_rules() == GraphRules::Pd
                && region::is_sub_tick_transform(&node.name) =>
        {
            match region::sub_tick_of_canvas(patch, region::canvas_of(node.index.untyped())) {
                Some(n) => Some(UnitClass {
                    body: UnitBody::Chunked(body, n),
                    ..class
                }),
                None => Some(class),
            }
        }
        // a C external's signal lets are its box's: a `letshapes` row's at a value of the row (`xfade~ 2`: five
        // inlets, two outlets)
        UnitBody::External => ext::lowered_class(patch, &node.name).map(|c| {
            let lets = c.box_lets(&node.args);
            UnitClass {
                n_in: pdlang_control::control::ExtClass::signal_lets(lets.inlets),
                n_out: pdlang_control::control::ExtClass::signal_lets(lets.outlets),
                ..class
            }
        }),
        _ => Some(class),
    }
}

/// The identity unit: the output vector is the input vector.
#[cfg(test)]
fn copy_body(call: &UnitCall<'_, '_>) {
    let bytes = call.ctx.i32_type().const_int(TICK * CTX_SLOT_BYTES, false);
    call.builder
        .build_memcpy(call.outs[0], 4, call.ins[0], 4, bytes)
        .unwrap();
}

/// `patch` with the test-only identity unit renamed to `+~`, a class the control crate's table knows.
#[cfg(test)]
pub(in crate::lower) fn as_known_class(patch: &Patch) -> Patch {
    let mut p = patch.clone();
    for n in &mut p.nodes {
        if n.name == COPY_UNIT {
            n.name = "+~".to_string();
        }
    }
    p
}

/// A leaf the first segment's sample start seeds into the memo (its value is not computed from a tree).
fn is_seeded_leaf(s: &Signal) -> bool {
    matches!(
        s,
        Signal::Ctl(_)
            | Signal::DelRead(..)
            | Signal::VarRead(..)
            | Signal::Adc(..)
            | Signal::VcfCoef(..)
    )
}

/// A `tabreceive~` that Pd runs before its table's `tabsend~`: it copies the point the sender stored a tick ago. In the
/// patch's own cut tick it is a leaf like [`is_seeded_leaf`]'s: the first segment's sample start loads it from the
/// sender's ring (`abi.rs`), before the last segment stores this tick's point there. A region's inner cut seeds its
/// rings in every segment of its run (`unit/region.rs` `tab_rings`), so there it is read where it is evaluated.
fn is_ring_read(s: &Signal) -> bool {
    matches!(s, Signal::TabRecv(_, _, super::signal::TabFeed::Ring, _))
}

/// One unit of the patch, in the order the resolver reached them.
pub(in crate::lower) struct UnitInst {
    pub(in crate::lower) node: usize,
    pub(in crate::lower) level: usize,
    pub(in crate::lower) class: UnitClass,
    /// The float type of the unit's kernel: binary32 under the pdlang-mode deviation `fft-float` and under
    /// `-fprecision=single`, else binary64 as Pd computes.
    pub(in crate::lower) float: KernelFloat,
    /// The first `unit<K>_in<E>` / `unit<K>_out<P>` buffer of this unit in [`DelayRt::unit_in`] / `unit_out`.
    pub(in crate::lower) in_base: usize,
    pub(in crate::lower) out_base: usize,
    /// The runtime's instance number of a C external's unit (`unit/ext.rs`), `None` for an emitted body: the instances are
    /// numbered by the position of their box among all the patch's external boxes in node order, the order
    /// `pdlang_init` creates them in and the number a queue `ExtCall` of the same box carries.
    pub(in crate::lower) ext_inst: Option<usize>,
    /// Per output of a C external's unit, the input (of its own) whose buffer is the output's, as Pd's DSP sort hands
    /// vectors out ([`ext::out_vecs`]); `None` for a buffer of its own. Empty for every other unit.
    pub(in crate::lower) out_vecs: Vec<Option<usize>>,
    /// The inner graph of a reblocked canvas ([`UnitBody::Region`]), `None` for every other unit.
    pub(in crate::lower) region: Option<region::Body>,
    /// A [`UnitBody::Tail`] unit's table points past the block (`subtab::tail_points`), empty for every other unit.
    pub(in crate::lower) tail: Vec<f32>,
    /// The tap the first segment stores the flag of a C external's switched canvas into (`switch::switched_unit`):
    /// its `perform` runs only on a tick whose flag is non-zero. `None` for every other unit.
    pub(in crate::lower) gate_tap: Option<usize>,
}

/// What one segment's loop does beyond the roots every segment shares.
#[derive(Default)]
pub(in crate::lower) struct SegPlan {
    /// The unit inputs this segment feeds: `(flat input buffer, signal)`.
    pub(in crate::lower) feeds: Vec<(usize, Signal)>,
    /// The nodes this segment evaluates (or finds seeded) that a later segment reads: `(signal, tap)`.
    pub(in crate::lower) tap_stores: Vec<(Signal, usize)>,
    /// The memo keys this segment seeds from a tap at the sample start: `(key, tap)`.
    pub(in crate::lower) tap_seeds: Vec<(MemoKey, usize)>,
    /// The unit outputs this segment reads: `(memo key, flat output buffer)`.
    pub(in crate::lower) unit_seeds: Vec<(MemoKey, usize)>,
    /// The units that run after this segment (their level is its index).
    pub(in crate::lower) calls: Vec<usize>,
    /// The `vd~` boxes this segment evaluates: `(node, index of its Signal::VdRead)`, in node order.
    pub(in crate::lower) vds: Vec<(usize, usize)>,
    /// The `tabwrite~` boxes Pd runs before every reader of their table whose input this segment evaluates and whose
    /// stores it commits at its loop's last sample ([`build_plan`]), by node.
    pub(in crate::lower) tabws: Vec<usize>,
    /// The tests' view of the `tabreceive~` reads this segment evaluates (a ring read: the one the first segment seeds):
    /// `(memo key's node, whether it reads its sender's ring)`, by node. A root `tabsend~` that stores into queue cells
    /// is one too, keyed by the sender (`build.rs` `root_tabsend_store`).
    #[cfg(test)]
    pub(in crate::lower) tab_recvs: Vec<(usize, bool)>,
    /// The tests' view of every memo key this segment evaluates (a seeded leaf's: the first segment), with whether
    /// it is the read of an `s~` / `throw~` block ring (`Signal::VarRead`, seeded from the sender's ring).
    #[cfg(test)]
    pub(in crate::lower) keys: Vec<(MemoKey, bool)>,
}

/// The tests' view of the last cut tick `bgm_units` planned, by memo key: per segment, the keys it evaluates and the
/// ones it takes from an earlier segment's tap, and the keys of the block-ring reads ([`SegPlan::keys`]).
#[cfg(test)]
#[derive(Clone, Debug, Default)]
pub(in crate::lower) struct KeyPlanView {
    pub(in crate::lower) evals: Vec<HashSet<MemoKey>>,
    pub(in crate::lower) tapped: Vec<HashSet<MemoKey>>,
    pub(in crate::lower) rings: HashSet<MemoKey>,
}

#[cfg(test)]
thread_local! {
    pub(in crate::lower) static KEY_PLAN: std::cell::RefCell<Option<KeyPlanView>> =
        const { std::cell::RefCell::new(None) };
}

/// The tests' view of the last cut tick `bgm_units` planned: per segment, its `tabreceive~` reads
/// ([`SegPlan::tab_recvs`]) and the nodes of the ones it takes from an earlier segment's tap.
#[cfg(test)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::lower) struct TabPlanView {
    pub(in crate::lower) evals: Vec<Vec<(usize, bool)>>,
    pub(in crate::lower) tapped: Vec<Vec<usize>>,
}

#[cfg(test)]
thread_local! {
    pub(in crate::lower) static TAB_PLAN: std::cell::RefCell<Option<TabPlanView>> =
        const { std::cell::RefCell::new(None) };
}

/// Records `plan`'s [`TabPlanView`] and [`KeyPlanView`] for the tests.
#[cfg(test)]
pub(in crate::lower) fn record_tab_plan(plan: &UnitPlan) {
    let keys = KeyPlanView {
        evals: plan
            .segs
            .iter()
            .map(|s| s.keys.iter().map(|(k, _)| *k).collect())
            .collect(),
        tapped: plan
            .segs
            .iter()
            .map(|s| s.tap_seeds.iter().map(|(k, _)| *k).collect())
            .collect(),
        rings: plan
            .segs
            .iter()
            .flat_map(|s| s.keys.iter().filter(|(_, r)| *r).map(|(k, _)| *k))
            .collect(),
    };
    KEY_PLAN.with(|p| *p.borrow_mut() = Some(keys));
    let recvs: HashSet<usize> = plan
        .segs
        .iter()
        .flat_map(|s| s.tab_recvs.iter().map(|(n, _)| *n))
        .collect();
    let view = TabPlanView {
        evals: plan.segs.iter().map(|s| s.tab_recvs.clone()).collect(),
        tapped: plan
            .segs
            .iter()
            .map(|s| {
                let mut v: Vec<usize> = s
                    .tap_seeds
                    .iter()
                    .filter_map(|(k, _)| k.as_node())
                    .filter(|n| recvs.contains(n))
                    .collect();
                v.sort_unstable();
                v
            })
            .collect(),
    };
    TAB_PLAN.with(|p| *p.borrow_mut() = Some(view));
}

/// The cut of one patch: its units and its segments (one more than the deepest unit level, plus the sink segment).
pub(in crate::lower) struct UnitPlan {
    pub(in crate::lower) units: Vec<UnitInst>,
    pub(in crate::lower) segs: Vec<SegPlan>,
    pub(in crate::lower) n_taps: usize,
    /// The ctx words the units' work vectors share (`fft::scratch_words`, the largest of the units'): `0` for the patch's
    /// own cut, whose units keep theirs on the stack, and for a canvas without a transform.
    pub(in crate::lower) scratch_words: usize,
    /// Per delay line (`DelayRt::tables` index; empty when none is): true for a line the cut tick writes in its first
    /// segment, beside the `vd~`s that read it there ([`plan_lines`]); every other line is written in the last.
    pub(in crate::lower) del_first: Vec<bool>,
}

/// The state of [`build_plan`]'s walk over the segments' trees.
struct Walk {
    segs: Vec<SegPlan>,
    /// Per memo key: the segment that evaluates it (0 for a seeded leaf) and its signal.
    evaluated: HashMap<MemoKey, (usize, Signal)>,
    taps: HashMap<MemoKey, usize>,
    /// The flat output buffer of each unit output key.
    outs: HashMap<MemoKey, usize>,
    visited: HashSet<MemoKey>,
    /// The patch's own cut tick, whose first segment alone seeds the `tabsend~` rings ([`is_ring_read`]).
    ring_leaf: bool,
}

impl Walk {
    fn tap_use(&mut self, key: MemoKey, seg: usize) {
        let ti = match self.taps.get(&key) {
            Some(t) => *t,
            None => {
                let (e, sig) = self.evaluated[&key].clone();
                let t = self.taps.len();
                self.taps.insert(key, t);
                self.segs[e].tap_stores.push((sig, t));
                t
            }
        };
        self.segs[seg].tap_seeds.push((key, ti));
    }

    /// Visit the tree `sig` as a root of segment `seg`.
    fn visit(&mut self, sig: &Signal, seg: usize) {
        let key = sig.memo_key();
        if let Signal::UnitOut(..) = sig {
            if self.visited.insert(key) {
                if let Some(o) = self.outs.get(&key) {
                    self.segs[seg].unit_seeds.push((key, *o));
                }
            }
            return;
        }
        if !self.visited.insert(key) {
            return;
        }
        let earlier = self.evaluated.get(&key).map(|(e, _)| *e);
        if matches!(earlier, Some(e) if e < seg) {
            self.tap_use(key, seg);
            return;
        }
        if (is_seeded_leaf(sig) || (self.ring_leaf && is_ring_read(sig))) && seg >= 1 {
            self.evaluated.insert(key, (0, sig.clone()));
            self.tap_use(key, seg);
            return;
        }
        self.evaluated.insert(key, (seg, sig.clone()));
        for k in sig.kids() {
            self.visit(k, seg);
        }
    }
}

/// Every unit the tree `sig` reads, by node.
pub(in crate::lower) fn unit_reads(sig: &Signal, out: &mut Vec<usize>) {
    sig.visit_once(&mut |s| {
        if let Signal::UnitOut(node, _) = s {
            out.push(*node);
        }
        true
    });
}

/// The cut of a patch whose resolved trees reach the units `nodes` (inputs `inputs`, one tree per signal inlet),
/// with `sinks` the roots of the last segment and `early` the `(writer node, input)` of each `tabwrite~` Pd runs before
/// all its table's readers: each input is a root of the segment after the deepest unit it reads (segment 0 when it
/// reads none), where the writer's stores run and commit at the loop's last sample, so the readers of the last segment
/// see the whole tick's writes ([`segment`]; `nodes` may then be empty: a cut tick of two segments and no unit).
/// `lines` are the inputs of the delay lines the tick writes in segment 0 ([`plan_lines`]), roots of segment 0 too.
/// `unsupported` names what the patch holds that a cut tick does not carry yet: the first is the refusal's cause.
pub(in crate::lower) fn build_plan(
    patch: &Patch,
    nodes: &[usize],
    inputs: Vec<Vec<Signal>>,
    sinks: &[&Signal],
    early: &[(usize, &Signal)],
    lines: &[&Signal],
    unsupported: &[&str],
) -> Result<UnitPlan, Diag> {
    let label = |node: usize| {
        patch
            .node(NodeId::from_untyped(node))
            .map(|n| n.name.clone())
            .unwrap_or_else(|| "block unit".to_string())
    };
    if let Some(what) = unsupported.first() {
        return Err(match (nodes.first(), early.first()) {
            (Some(first), _) => diag!(
                "{} (node {}) is a block unit, and a patch with a block unit does not build {} yet",
                label(*first),
                first,
                what
            ).at_node(NodeId::from_untyped(*first), &label(*first)),
            (None, Some((w, _))) => diag!(
                "{} (node {}) runs before the readers of its table in Pd's DSP order, which is built as a cut tick, and \
                 a cut tick does not build {} yet",
                label(*w),
                w,
                what
            ).at_node(NodeId::from_untyped(*w), &label(*w)),
            (None, None) => diag!("a cut tick does not build {} yet", what),
        });
    }
    // `framp~` zeroes a bin on a threshold of its inputs, so a binary32 spectrum moves bins across it: a patch that holds
    // one keeps Pd's binary64 transforms in pdlang mode.
    let has_framp = nodes.iter().any(|&n| {
        patch
            .node(NodeId::from_untyped(n))
            .is_some_and(|x| x.name == "framp~")
    });
    let float = if super::delay::single_precision()
        || (patch.compat.rules().faster_kernel(FasterKernel::FftFloat) && !has_framp)
    {
        KernelFloat::F32
    } else {
        KernelFloat::F64
    };
    let classes: Vec<Option<UnitClass>> = nodes
        .iter()
        .map(|&node| {
            patch
                .node(NodeId::from_untyped(node))
                .and_then(|n| unit_class_at(patch, n))
        })
        .collect();
    // A unit inside a reblocked canvas belongs to that region's own cut (over the canvas's block length), not to the
    // patch's: `owner(i)` is the region unit `nodes[i]` is inside, if any.
    let region_canvases: Vec<(usize, usize)> = classes
        .iter()
        .enumerate()
        .filter(|(_, c)| matches!(c, Some(c) if matches!(c.body, UnitBody::Region)))
        .map(|(i, _)| (i, region::canvas_of(nodes[i])))
        .collect();
    let owner = |i: usize| -> Option<usize> {
        if matches!(classes[i], Some(c) if matches!(c.body, UnitBody::Region)) {
            return None;
        }
        region_canvases
            .iter()
            .find(|(_, c)| region::strictly_within(patch, region::canvas_of(nodes[i]), *c))
            .map(|(r, _)| *r)
    };
    let outer: Vec<usize> = (0..nodes.len()).filter(|&i| owner(i).is_none()).collect();
    let mut units: Vec<UnitInst> = Vec::new();
    let (mut n_in, mut n_out) = (0, 0);
    for &ui in &outer {
        let node = nodes[ui];
        let nd = patch.node(NodeId::from_untyped(node));
        let name = nd.map(|n| n.name.as_str()).unwrap_or("");
        let class =
            classes[ui].ok_or_else(|| format!("{} (node {}) is not a block unit", name, node))?;
        // A region's resolved inputs are its inlets' signals followed by its outlets' inner trees.
        let region = match (class.body, nd) {
            (UnitBody::Region, Some(b)) => {
                let sh = region::shape_of(patch, b).ok_or_else(|| {
                    diag!("`block~` (node {}) is not a region", node)
                        .at_node(NodeId::from_untyped(node), "block~")
                })?;
                let trees = inputs[ui][class.n_in..class.n_in + class.n_out].to_vec();
                // After the outlets' trees, the sender's input of each ring of the canvas (the resolver's extra inputs).
                let rings: Vec<(region::TabRing, Signal)> =
                    region::tab_rings(patch, region::canvas_of(b.index.untyped()))
                        .into_iter()
                        .zip(inputs[ui][class.n_in + class.n_out..].iter().cloned())
                        .collect();
                // Then the input of each `tabsend~` that stores into its table's queue cells.
                let stores: Vec<(region::TabStore, Signal)> =
                    region::tab_stores(patch, region::canvas_of(b.index.untyped()))
                        .into_iter()
                        .zip(
                            inputs[ui][class.n_in + class.n_out + rings.len()..]
                                .iter()
                                .cloned(),
                        )
                        .collect();
                // A `lrshift~` of the canvas runs Pd's kernel over the canvas's block length, not the external's
                // perform over the tick.
                let members: Vec<(usize, Option<UnitClass>, &[Signal])> = (0..nodes.len())
                    .filter(|&j| owner(j) == Some(ui))
                    .map(|j| {
                        let class = match patch.node(NodeId::from_untyped(nodes[j])) {
                            Some(m) if m.name == lrshift::LRSHIFT => lrshift::region_class(m),
                            _ => classes[j],
                        };
                        (nodes[j], class, inputs[j].as_slice())
                    })
                    .collect();
                // The rings' stores are roots of the inner cut's last segment beside the outlets' trees.
                let sinks: Vec<&Signal> = trees
                    .iter()
                    .chain(rings.iter().map(|r| &r.1))
                    .chain(stores.iter().map(|s| &s.1))
                    .collect();
                let plan = inner_plan(patch, &members, &sinks, (float, sh.n))?;
                Some(region::Body::new(patch, &sh, trees, plan, rings, stores)?)
            }
            _ => None,
        };
        units.push(UnitInst {
            node,
            level: 0,
            class,
            float,
            in_base: n_in,
            out_base: n_out,
            ext_inst: None,
            out_vecs: Vec::new(),
            region,
            tail: match (class.body, nd) {
                (UnitBody::Tail(_), Some(b)) => subtab::tail_points(b),
                _ => Vec::new(),
            },
            gate_tap: None,
        });
        n_in += class.n_in;
        n_out += class.n_out;
    }
    // A C external's instance is its box's position among every external box of the patch, units and control classes
    // alike (the control crate's `ext_boxes`, the numbering of `ExtCall` and of the init sequence).
    if units
        .iter()
        .any(|u| matches!(u.class.body, UnitBody::External))
    {
        let boxes = pdlang_control::control::ext_boxes(patch)?;
        for u in units.iter_mut() {
            if matches!(u.class.body, UnitBody::External) {
                u.ext_inst = Some(
                    boxes
                        .iter()
                        .position(|b| b.node == u.node)
                        .ok_or_else(|| format!("node {} is not an external box", u.node))?,
                );
                u.out_vecs = ext::out_vecs(patch, u.node, u.class.n_in, u.class.n_out);
            }
        }
    }
    let outer_inputs: Vec<&[Signal]> = outer.iter().map(|&i| inputs[i].as_slice()).collect();
    let (mut segs, mut n_taps) =
        segment(patch, &mut units, &outer_inputs, sinks, early, lines, true)?;
    // A C external in a switched canvas: the first segment stores the canvas's flag (its input past the unit's inlets,
    // `switch::unit_gate`) in a tap of its own, which the tick reads before the unit's `perform` (`emit_tick_loop`).
    // Messages into the flag land at the tick start in a patch with a unit, so every sample of the tap holds the same
    // value.
    for (u, ins) in units.iter_mut().zip(&outer_inputs) {
        if let Some(flag) =
            super::switch::unit_gate_flag(patch, NodeId::from_untyped(u.node), ins, u.class.n_in)
        {
            segs[0].tap_stores.push((flag, n_taps));
            u.gate_tap = Some(n_taps);
            n_taps += 1;
        }
    }
    // Units of one level run in Pd's DSP order (d_ugen.c's chain), where the patch's order is modelled: a segment that
    // holds a C external, whose sink units no tree orders. (The order of independent emitted units is unobservable and
    // stays the resolver's, which keeps every patch without an external as it was.)
    if let Some(order) = super::delay::pd_dsp_order(patch) {
        let pos: HashMap<usize, usize> = order.iter().enumerate().map(|(i, n)| (*n, i)).collect();
        for seg in segs.iter_mut() {
            let has_ext = seg
                .calls
                .iter()
                .any(|c| matches!(units[*c].class.body, UnitBody::External));
            if has_ext && seg.calls.iter().all(|c| pos.contains_key(&units[*c].node)) {
                seg.calls.sort_by_key(|c| pos[&units[*c].node]);
            }
        }
    }
    Ok(UnitPlan {
        units,
        segs,
        n_taps,
        scratch_words: 0,
        del_first: Vec::new(),
    })
}

/// Why a cut tick writes a delay line in its last segment although a `vd~` of it that segment 0 evaluates reads the
/// tick's own samples ([`plan_lines`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::lower) enum LastWrite {
    /// The line's `delwrite~` input reads this unit's output (node), which exists only after segment 0.
    UnitInput(usize),
    /// This `vd~` of the line (node) is evaluated in a later segment, which would read after all the tick's writes.
    LaterVd(usize),
}

/// The cut tick's plan with each delay line written in segment 0 that can be: `build(lines)` builds the plan with the
/// inputs of the lines `lines` (`DelayRt::tables` indices) among segment 0's roots, `inputs[t]` is line `t`'s
/// `delwrite~` input, `vds[k]` the line of `vd~` `k` and `same_tick(k)` whether that `vd~` can read the tick's own
/// samples (Pd sorts it after its writer, or it runs in a canvas below a tick: `m < 65`, [`early_vds`]).
///
/// A line one of whose same-tick `vd~`s segment 0 evaluates is written there, beside that read, when its writer's input
/// reads no unit output (segment 0 runs before every unit) and every `vd~` of it stays in segment 0 once its input is
/// a root there (a `vd~` of a later segment would read after the whole tick's writes). The `vd~`s then read as on a
/// patch without a unit. Moving a line's input into segment 0 can bring another line's `vd~` there, so the walk repeats
/// until no line moves. The lines `want` are written there on the same condition: a `delread~` of each reads the
/// tick's own samples (Pd sorts it after its writer and its delay is below a tick, `delay::same_tick_tables`), and a cut
/// tick loads every `delread~` in segment 0. Returns the plan (its `del_first` set) and, per line, why it stays in the
/// last segment.
pub(in crate::lower) fn plan_lines(
    build: impl Fn(&[usize]) -> Result<UnitPlan, Diag>,
    inputs: &[Option<Signal>],
    vds: &[usize],
    same_tick: impl Fn(usize) -> bool,
    want: &[usize],
) -> Result<(UnitPlan, Vec<Option<LastWrite>>), Diag> {
    let mut plan = build(&[])?;
    let mut first: Vec<usize> = Vec::new();
    let mut kept: Vec<Option<LastWrite>> = vec![None; inputs.len()];
    while plan.segs.len() > 1 {
        let mut grew = false;
        let lines: Vec<usize> = want
            .iter()
            .copied()
            .chain(
                plan.segs[0]
                    .vds
                    .iter()
                    .filter(|(_, k)| same_tick(*k))
                    .map(|&(_, k)| vds[k]),
            )
            .collect();
        for t in lines {
            if first.contains(&t) || kept[t].is_some() {
                continue;
            }
            let Some(Some(input)) = inputs.get(t) else {
                continue;
            };
            let mut reads = Vec::new();
            unit_reads(input, &mut reads);
            match reads.first() {
                Some(&u) => kept[t] = Some(LastWrite::UnitInput(u)),
                None => {
                    first.push(t);
                    grew = true;
                }
            }
        }
        if !grew {
            break;
        }
        loop {
            let next = build(&first)?;
            let late: Vec<(usize, usize)> = next
                .segs
                .iter()
                .skip(1)
                .flat_map(|s| s.vds.iter())
                .filter(|(_, k)| first.contains(&vds[*k]))
                .map(|&(node, k)| (vds[k], node))
                .collect();
            if late.is_empty() {
                plan = next;
                break;
            }
            for (t, node) in late {
                if let Some(i) = first.iter().position(|f| *f == t) {
                    first.remove(i);
                    kept[t] = Some(LastWrite::LaterVd(node));
                }
            }
        }
    }
    if !first.is_empty() {
        plan.del_first = (0..inputs.len()).map(|t| first.contains(&t)).collect();
    }
    Ok((plan, kept))
}

/// Per pd-mode `vd~` (`n` of them, by their `Signal::VdRead` index), whether the cut tick `plan` evaluates it in a
/// segment before the last and reads its line as it stood at the tick's start; `order(k)` is `(Pd runs its delwrite~
/// first, the block length it runs at)`, `vds[k]` its line and `kept[t]` why line `t` is written in the last segment
/// ([`plan_lines`]).
///
/// A line [`plan_lines`] writes in segment 0 (`UnitPlan::del_first`) is read there as on a patch without a unit: its
/// `vd~`s are not early. Every other line is written in the last segment, so an earlier segment reads it as it stood
/// at the tick's start. That is Pd's read when every sample the vd~ can reach was written before the tick: Pd's
/// `sigvd_perform` (`src/d_delay.c`) reads `b` `m = idel - fn + zerodel` samples behind its input's sample and `a` one
/// sample newer, with `idel >= fn + 1`, so `m >= 1 + zerodel`. A vd~ Pd sorts after its writer (`zerodel` 0) or that
/// runs in a canvas of block `N < 64` (`zerodel` at most `N`) can read this tick's samples (a lag of 1 sample), which
/// the cut has not written yet: refused by name. A vd~ Pd sorts before its writer at block 64 reads 65 samples back at
/// least: built. A vd~ the last segment evaluates runs beside its writer as on a patch without a unit.
///
/// The refusal names how the vd~'s signal reaches the earlier segment: a unit's input, or the input of a `tabwrite~` of
/// `writers` (`(writer node, input)`, the writers Pd runs before all their table's readers), which a cut tick records
/// in the segment [`SegPlan::tabws`] names so that the later readers see the tick's writes; then why its line is
/// written in the last segment (docs/DESIGN-block-unit.md "`vd~` in a cut tick").
pub(in crate::lower) fn early_vds(
    patch: &Patch,
    plan: &UnitPlan,
    n: usize,
    writers: &[(usize, &Signal)],
    order: impl Fn(usize) -> Option<(bool, u32)>,
    vds: &[usize],
    kept: &[Option<LastWrite>],
) -> Result<Vec<bool>, Diag> {
    let unit_name = |u: usize| {
        let name = patch
            .node(NodeId::from_untyped(u))
            .map_or("block unit", |b| b.name.as_str());
        format!("the block unit {} (node {})", name, u)
    };
    let mut early = vec![false; n];
    let nseg = plan.segs.len();
    for (s, seg) in plan.segs.iter().enumerate().take(nseg.saturating_sub(1)) {
        for &(node, k) in &seg.vds {
            let Some((writer_first, bs)) = order(k) else {
                continue;
            };
            let line = vds.get(k).copied();
            if s == 0 && line.is_some_and(|t| plan.del_first.get(t).copied().unwrap_or(false)) {
                continue;
            }
            let text = patch.node(NodeId::from_untyped(node)).map_or_else(
                || "vd~".to_string(),
                |b| match b.args.first() {
                    Some(pdlang_front::pdparse::Arg::Sym(s)) => format!("{} {}", b.name, s),
                    _ => b.name.clone(),
                },
            );
            let unit = seg
                .calls
                .first()
                .and_then(|&u| plan.units.get(u))
                .map(|u| unit_name(u.node))
                .unwrap_or_else(|| "a block unit".to_string());
            let why = if writer_first {
                "Pd runs its `delwrite~` first, so it reads from 1 sample back".to_string()
            } else if bs < TICK as u32 {
                format!(
                    "it runs in a canvas of block {}, where Pd reads it from {} samples back",
                    bs,
                    bs + 1
                )
            } else {
                early[k] = true;
                continue;
            };
            // Why the line is not written beside this read.
            let last = match (s, line.and_then(|t| kept.get(t).copied().flatten())) {
                (0, Some(LastWrite::UnitInput(u))) => format!(
                    "its `delwrite~` reads {}, so pdlang writes the line in the tick's last segment",
                    unit_name(u)
                ),
                (0, Some(LastWrite::LaterVd(v))) => format!(
                    "its `vd~` (node {}) is evaluated in a later segment, so pdlang writes the line in the tick's last \
                     segment",
                    v
                ),
                (0, None) => "pdlang writes the line in the tick's last segment".to_string(),
                _ => format!(
                    "it is evaluated in segment {} of the tick's {}, and pdlang writes a delay line before the last \
                     segment only in the first",
                    s + 1,
                    nseg
                ),
            };
            // Reached through no unit input of this segment: an early table writer of this segment whose input holds it.
            let via_unit = seg
                .feeds
                .iter()
                .any(|(_, f)| f.find(node_key(node)).is_some());
            let writer = writers.iter().find(|(w, i)| {
                seg.tabws.contains(w) && !via_unit && i.find(node_key(node)).is_some()
            });
            if let Some((w, _)) = writer {
                let wname = patch
                    .node(NodeId::from_untyped(*w))
                    .map_or("tabwrite~", |b| b.name.as_str());
                // A cut tick with no unit (an early writer alone) has its readers in the last segment.
                let (readers, after) = if seg.calls.is_empty() {
                    (String::new(), "its readers")
                } else {
                    (format!(" in {}", unit), "the unit")
                };
                let at = if s == 0 {
                    "its first segment".to_string()
                } else {
                    format!("segment {} of {}", s + 1, nseg)
                };
                return Err(diag!(
                    "`{}` (node {}) reads its delay line in the same tick: {}, and its signal reaches the `{}` (node {}) \
                     that Pd runs before its table's readers{}, so a cut tick records that writer in {}, before {}: \
                     {}; that read is not modelled",
                    text, node, why, wname, w, readers, at, after, last
                ).at_node(NodeId::from_untyped(node), &text));
            }
            return Err(diag!(
                "`{}` (node {}) reads its delay line in the same tick: {}, and its signal reaches {}, which a cut tick \
                 runs before its line's writes: {}; that read is not modelled",
                text, node, why, unit, last
            ).at_node(NodeId::from_untyped(node), &text));
        }
    }
    Ok(early)
}

/// The cut of the units `units` (each with its inputs, `inputs[i]` the signals feeding unit `i`) and the sink trees
/// `sinks` into segments: sets every unit's level and returns the segments and the number of taps.
///
/// `writers` are the `(node, input)` of the `tabwrite~` boxes Pd runs before every reader of their table. Pd runs a
/// unit a writer's input reads before the writer, and the writer before the readers, so the writer's input is a root
/// of the segment after the deepest unit it reads (`1 + level`, segment 0 when it reads none): that segment's loop
/// records it and commits the tick's stores at its last sample, before the units of its level run and before every
/// later segment. There are one more segments than the deepest unit level, plus the sink segment, and at least one
/// past every writer's, so the readers of the last segment run after every writer's commit. `lines` are the inputs of
/// the delay lines written in segment 0, roots there. `ring_leaf` is set for the patch's own cut, not a region's
/// ([`is_ring_read`]).
fn segment(
    patch: &Patch,
    units: &mut [UnitInst],
    inputs: &[&[Signal]],
    sinks: &[&Signal],
    writers: &[(usize, &Signal)],
    lines: &[&Signal],
    ring_leaf: bool,
) -> Result<(Vec<SegPlan>, usize), Diag> {
    let label = |node: usize| {
        patch
            .node(NodeId::from_untyped(node))
            .map(|n| n.name.clone())
            .unwrap_or_else(|| "block unit".to_string())
    };
    let index_of: HashMap<usize, usize> =
        units.iter().enumerate().map(|(i, u)| (u.node, i)).collect();
    // The level of a unit is one more than the deepest unit its inputs read.
    let reads: Vec<Vec<usize>> = inputs
        .iter()
        .zip(units.iter())
        .map(|(ins, u)| {
            let mut v = Vec::new();
            for s in ins.iter().take(u.class.n_in) {
                unit_reads(s, &mut v);
            }
            v
        })
        .collect();
    for _ in 0..=units.len() {
        let mut changed = false;
        for (i, rs) in reads.iter().enumerate() {
            let lvl = rs
                .iter()
                .filter_map(|r| index_of.get(r))
                .map(|j| units[*j].level + 1)
                .max()
                .unwrap_or(0);
            if lvl != units[i].level {
                units[i].level = lvl;
                changed = true;
            }
        }
        if !changed {
            break;
        }
        if units.iter().any(|u| u.level > units.len()) {
            return Err(diag!(
                "{} (node {}) is in a signal loop: Pd does not schedule it (DSP loop)",
                label(units[0].node),
                units[0].node
            )
            .at_node(NodeId::from_untyped(units[0].node), &label(units[0].node)));
        }
    }
    // The segment each writer records in: after the deepest unit its input reads.
    let writer_seg: Vec<usize> = writers
        .iter()
        .map(|(_, s)| {
            let mut v = Vec::new();
            unit_reads(s, &mut v);
            v.iter()
                .filter_map(|r| index_of.get(r))
                .map(|j| units[*j].level + 1)
                .max()
                .unwrap_or(0)
        })
        .collect();
    let nseg = (units.iter().map(|u| u.level).max().unwrap_or(0) + 2)
        .max(writer_seg.iter().max().map_or(0, |s| s + 2));
    let mut w = Walk {
        segs: (0..nseg).map(|_| SegPlan::default()).collect(),
        evaluated: HashMap::new(),
        taps: HashMap::new(),
        outs: HashMap::new(),
        visited: HashSet::new(),
        ring_leaf,
    };
    for u in units.iter() {
        for p in 0..u.class.n_out {
            w.outs.insert(unit_out_key(u.node, p), u.out_base + p);
        }
    }
    for s in 0..nseg {
        w.visited.clear();
        if s + 1 == nseg {
            for sink in sinks {
                w.visit(sink, s);
            }
        } else {
            for (i, u) in units.iter().enumerate().filter(|(_, u)| u.level == s) {
                for (e, sig) in inputs[i].iter().take(u.class.n_in).enumerate() {
                    w.segs[s].feeds.push((u.in_base + e, sig.clone()));
                    w.visit(sig, s);
                }
            }
            // The inputs of the writers Pd runs before their readers, in their own segment (never the last), then the
            // delay lines of segment 0.
            for (k, (node, sig)) in writers.iter().enumerate() {
                if writer_seg[k] == s {
                    w.segs[s].tabws.push(*node);
                    w.visit(sig, s);
                }
            }
            if s == 0 {
                for sig in lines {
                    w.visit(sig, 0);
                }
            }
        }
    }
    for (i, u) in units.iter().enumerate() {
        w.segs[u.level].calls.push(i);
    }
    for (e, sig) in w.evaluated.values() {
        if let Signal::VdRead(node, k, _) = sig {
            w.segs[*e].vds.push((node.expect_node(), *k));
        }
        #[cfg(test)]
        if let Signal::TabRecv(key, _, feed, _) = sig {
            if let Some(n) = key.as_node() {
                let ring = matches!(feed, super::signal::TabFeed::Ring);
                w.segs[*e].tab_recvs.push((n, ring));
            }
        }
        #[cfg(test)]
        w.segs[*e]
            .keys
            .push((sig.memo_key(), matches!(sig, Signal::VarRead(..))));
    }
    for s in w.segs.iter_mut() {
        s.vds.sort_unstable();
        #[cfg(test)]
        s.tab_recvs.sort_unstable();
    }
    let n_taps = w.taps.len();
    Ok((w.segs, n_taps))
}

/// The cut of the units inside one reblocked canvas (`members`: each unit's node, class and input signals), whose sinks
/// are the canvas's `outlet~` trees and its rings' stores (`sinks`, in that order), over `n` samples with kernels of
/// `float`: `None` for a canvas without a unit, which its own per-sample loop evaluates whole.
fn inner_plan(
    patch: &Patch,
    members: &[(usize, Option<UnitClass>, &[Signal])],
    sinks: &[&Signal],
    (float, n): (KernelFloat, usize),
) -> Result<Option<UnitPlan>, Diag> {
    if members.is_empty() {
        return Ok(None);
    }
    let (mut n_in, mut n_out) = (0, 0);
    let mut units = Vec::new();
    for &(node, class, _) in members {
        let class = class.ok_or_else(|| format!("node {} is not a block unit", node))?;
        units.push(UnitInst {
            node,
            level: 0,
            class,
            float,
            in_base: n_in,
            out_base: n_out,
            ext_inst: None,
            out_vecs: Vec::new(),
            region: None,
            tail: Vec::new(),
            gate_tap: None,
        });
        n_in += class.n_in;
        n_out += class.n_out;
    }
    let ins: Vec<&[Signal]> = members.iter().map(|m| m.2).collect();
    let (segs, n_taps) = segment(patch, &mut units, &ins, sinks, &[], &[], false)?;
    let scratch_words = units
        .iter()
        .map(|u| {
            let name = patch
                .node(NodeId::from_untyped(u.node))
                .map_or("", |n| n.name.as_str());
            fft::scratch_words(name, float, n)
        })
        .max()
        .unwrap_or(0);
    Ok(Some(UnitPlan {
        units,
        segs,
        n_taps,
        scratch_words,
        del_first: Vec::new(),
    }))
}

/// Allocate the unit and tap buffers (ctx slots of 64 words, zeroed) and the call staging ([`Stage`], `n_inputs` the
/// patch's `adc~` channels) into `dl`.
pub(in crate::lower) fn alloc_bufs<'ctx>(
    ctx: &'ctx Context,
    builder: &Builder<'ctx>,
    st: &StateAlloc<'ctx>,
    plan: &UnitPlan,
    n_inputs: usize,
    dl: &mut DelayRt<'ctx>,
) -> Result<(), Diag> {
    let c = st.ctxp.ok_or_else(|| {
        "a block unit needs the ctx ABI: the render ABI does not carry one".to_string()
    })?;
    let f32t = ctx.f32_type();
    let one = |name: String| {
        let p = st.alloc_words(builder, c, f32t.into(), &name, TICK as usize);
        builder
            .build_memset(
                p,
                4,
                ctx.i8_type().const_zero(),
                ctx.i32_type().const_int(TICK * CTX_SLOT_BYTES, false),
            )
            .unwrap();
        p
    };
    for (k, u) in plan.units.iter().enumerate() {
        for e in 0..u.class.n_in {
            dl.unit_in.push(one(format!("unit{}_in{}", k, e)));
        }
        for p in 0..u.class.n_out {
            let buf = match u.out_vecs.get(p).copied().flatten() {
                Some(e) => dl.unit_in[u.in_base + e],
                None => one(format!("unit{}_out{}", k, p)),
            };
            dl.unit_out.push(buf);
        }
    }
    for t in 0..plan.n_taps {
        dl.taps.push(one(format!("tap{}", t)));
    }
    for u in &plan.units {
        if let Some(b) = &u.region {
            let r = dl.regions.len();
            dl.regions.push(region::alloc(
                ctx,
                builder,
                st,
                r,
                (u.class.n_in, u.class.n_out),
                b,
            )?);
        }
    }
    let i32t = ctx.i32_type();
    let cell = |name: &str| {
        let p = st.alloc(builder, i32t.into(), name);
        builder.build_store(p, i32t.const_zero()).unwrap();
        p
    };
    dl.stage = Some(Stage {
        out: [one("unit_stage_l".into()), one("unit_stage_r".into())],
        ins: (0..n_inputs)
            .map(|c| one(format!("unit_stage_in{}", c)))
            .collect(),
        n: cell("unit_stage_n"),
        on: (n_inputs > 0).then(|| cell("unit_stage_on")),
    });
    Ok(())
}

/// The staging of a unit patch's `pdlang_process` (ctx slots, zeroed by `pdlang_init`), which lets a host call with any
/// `n` while every tick still runs over 64 whole samples ([`emit_tick_loop`]).
pub(in crate::lower) struct Stage<'ctx> {
    /// `unit_stage_l` / `unit_stage_r`, 64 words each: the output of the last tick computed into the staging.
    pub(in crate::lower) out: [PointerValue<'ctx>; 2],
    /// `unit_stage_in<C>`, 64 words per `adc~` input channel: the input frames collected for the next tick.
    pub(in crate::lower) ins: Vec<PointerValue<'ctx>>,
    /// `unit_stage_n` (i32): without `adc~`, the staged output frames not yet handed to the host (0..63, the last ones of
    /// `out`); with `adc~`, the input frames collected in `ins` (0..63).
    pub(in crate::lower) n: PointerValue<'ctx>,
    /// `unit_stage_on` (i32, with `adc~` only): 1 from the first call whose `n` is not a multiple of 64 on, when every
    /// call runs through the staging and the output is 64 frames late.
    pub(in crate::lower) on: Option<PointerValue<'ctx>>,
}

/// What [`emit_tick_loop`] lowers with: the function being built and the per-sample body's handles.
pub(in crate::lower) struct TickEnv<'a, 'ctx> {
    pub(in crate::lower) ctx: &'ctx Context,
    pub(in crate::lower) module: &'a Module<'ctx>,
    pub(in crate::lower) builder: &'a Builder<'ctx>,
    pub(in crate::lower) func: FunctionValue<'ctx>,
    pub(in crate::lower) fma_fn: FunctionValue<'ctx>,
    pub(in crate::lower) oscs: &'a [OscInstance<'ctx>],
    pub(in crate::lower) lops: &'a [FilterInstance<'ctx>],
    pub(in crate::lower) noises: &'a [PointerValue<'ctx>],
    pub(in crate::lower) var_ptrs: &'a [PointerValue<'ctx>],
    pub(in crate::lower) dl: &'a DelayRt<'ctx>,
    pub(in crate::lower) ctl: Option<&'a CtlRt<'ctx>>,
    /// The ctx ABI's input channel pointers (`in[c]`; empty without an `adc~`), read by the first segment only.
    pub(in crate::lower) inp: &'a [PointerValue<'ctx>],
}

/// `dst[doff + i] = src[soff + i]` for `i` in `0..count` (i32 offsets and count, `count` may be 0): the staging's copies.
#[allow(clippy::too_many_arguments)]
fn emit_copy<'ctx>(
    ctx: &'ctx Context,
    builder: &Builder<'ctx>,
    func: FunctionValue<'ctx>,
    dst: PointerValue<'ctx>,
    doff: IntValue<'ctx>,
    src: PointerValue<'ctx>,
    soff: IntValue<'ctx>,
    count: IntValue<'ctx>,
    name: &str,
) {
    let (i32t, i64t, f32t) = (ctx.i32_type(), ctx.i64_type(), ctx.f32_type());
    let slot = entry_alloca(builder, i32t, &format!("{}.i", name));
    builder.build_store(slot, i32t.const_zero()).unwrap();
    let check = ctx.append_basic_block(func, &format!("{}.check", name));
    let body = ctx.append_basic_block(func, &format!("{}.body", name));
    let end = ctx.append_basic_block(func, &format!("{}.end", name));
    builder.build_unconditional_branch(check).unwrap();
    builder.position_at_end(check);
    let i = builder
        .build_load(i32t, slot, &format!("{}.cur", name))
        .unwrap()
        .into_int_value();
    let more = builder
        .build_int_compare(IntPredicate::ULT, i, count, &format!("{}.lt", name))
        .unwrap();
    builder.build_conditional_branch(more, body, end).unwrap();
    builder.position_at_end(body);
    let at = |p: PointerValue<'ctx>, off: IntValue<'ctx>, what: &str| {
        let k = builder.build_int_add(off, i, "").unwrap();
        let k = builder.build_int_z_extend(k, i64t, "").unwrap();
        // SAFETY: the callers keep `off + count` inside a 64-word staging slot or the host's `n`-frame channel.
        unsafe { builder.build_in_bounds_gep(f32t, p, &[k], &format!("{}.{}", name, what)) }
            .unwrap()
    };
    let v = builder
        .build_load(f32t, at(src, soff, "src"), &format!("{}.v", name))
        .unwrap();
    builder.build_store(at(dst, doff, "dst"), v).unwrap();
    let next = builder
        .build_int_add(i, i32t.const_int(1, false), &format!("{}.next", name))
        .unwrap();
    builder.build_store(slot, next).unwrap();
    builder.build_unconditional_branch(check).unwrap();
    builder.position_at_end(end);
}

/// The ctx ABI's `pdlang_process` body of a patch with units: per 64-sample tick, segment 0, the units of level 0,
/// segment 1, ..., the last segment. A tick always runs over 64 whole samples; the staging ([`Stage`]) lets a call
/// take any `n`:
///
/// - Without `adc~` the patch computes ahead. A call first hands the host the staged frames of the last tick computed
///   (`unit_stage_n` of them), then runs each whole tick that fits the call straight into the host's buffers, then, for
///   a remainder of `r` frames, one more tick into the staging, of which it hands over the first `r` and keeps the
///   other `64 - r`. The output is the 64-frame host's sample for sample, whatever the calls' lengths, and a call whose
///   `n` is a multiple of 64 on an empty staging (every call of such a host) is the tick loop alone.
/// - With `adc~` a tick needs its 64 input frames first. While every call's `n` is a multiple of 64 the ticks run
///   straight on the host's buffers, without latency. From the first call of another `n` on (`unit_stage_on`), every
///   call collects its input into `unit_stage_in<C>` and outputs from the staging, and a tick runs as soon as its 64
///   input frames are in: the output is 64 frames late (64 frames of silence where the staging starts).
///
/// A host message is delivered at the start of the next tick the call computes, as a buffering libpd host does. A call
/// of `n <= 0` does nothing. Leaves the builder at the end of the loop; the caller returns.
pub(in crate::lower) fn emit_tick_loop<'ctx>(
    env: &TickEnv<'_, 'ctx>,
    g: &SampleGraph,
    plan: &UnitPlan,
    out: OutBufs<'ctx>,
    n: IntValue<'ctx>,
) {
    let (ctx, builder, func) = (env.ctx, env.builder, env.func);
    let i32t = ctx.i32_type();
    let i64t = ctx.i64_type();
    let boolt = ctx.bool_type();
    let stage = env.dl.stage.as_ref().expect("a unit patch has its staging");
    let (out_l, out_r) = match out {
        OutBufs::Split(l, r) => (l, r),
        OutBufs::Planar(_) => unreachable!("a unit patch has the ctx ABI"),
    };
    let tick = i32t.const_int(TICK, false);
    let zero = i32t.const_zero();
    let adc = !env.inp.is_empty();
    let pos_slot = entry_alloca(builder, i32t, "unit.pos");
    let direct_slot = entry_alloca(builder, boolt, "unit.direct");
    let ld = |p: PointerValue<'ctx>, name: &str| {
        builder.build_load(i32t, p, name).unwrap().into_int_value()
    };
    let umin = |a: IntValue<'ctx>, b: IntValue<'ctx>, name: &str| {
        let lt = builder
            .build_int_compare(IntPredicate::ULT, a, b, "")
            .unwrap();
        builder
            .build_select(lt, a, b, name)
            .unwrap()
            .into_int_value()
    };
    // With `adc~`: whether this call runs through the staging (sticky from the first call of an `n` not a multiple of 64).
    let staged = stage.on.map(|on| {
        let low = builder
            .build_and(n, i32t.const_int(TICK - 1, false), "unit.nlow")
            .unwrap();
        let odd = builder
            .build_int_compare(IntPredicate::NE, low, zero, "unit.odd")
            .unwrap();
        let was = builder
            .build_int_compare(IntPredicate::NE, ld(on, "unit.on.v"), zero, "unit.was")
            .unwrap();
        let s = builder.build_or(odd, was, "unit.staged").unwrap();
        let s32 = builder.build_int_z_extend(s, i32t, "unit.on.new").unwrap();
        builder.build_store(on, s32).unwrap();
        s
    });
    if adc {
        builder.build_store(pos_slot, zero).unwrap();
    } else {
        // Hand over what the last call left staged: `have` frames from word `64 - have`.
        let pos0 = ctx.append_basic_block(func, "unit.pos0");
        let drain = ctx.append_basic_block(func, "unit.drain");
        let have = ld(stage.n, "unit.have");
        builder.build_store(pos_slot, zero).unwrap();
        let pos_n = builder
            .build_int_compare(IntPredicate::SGT, n, zero, "unit.npos")
            .unwrap();
        builder
            .build_conditional_branch(pos_n, drain, pos0)
            .unwrap();
        builder.position_at_end(drain);
        let k = umin(have, n, "unit.drain.k");
        let from = builder
            .build_int_sub(tick, have, "unit.drain.from")
            .unwrap();
        emit_copy(
            ctx,
            builder,
            func,
            out_l,
            zero,
            stage.out[0],
            from,
            k,
            "unit.drain.l",
        );
        emit_copy(
            ctx,
            builder,
            func,
            out_r,
            zero,
            stage.out[1],
            from,
            k,
            "unit.drain.r",
        );
        let left = builder.build_int_sub(have, k, "unit.have.left").unwrap();
        builder.build_store(stage.n, left).unwrap();
        builder.build_store(pos_slot, k).unwrap();
        builder.build_unconditional_branch(pos0).unwrap();
        builder.position_at_end(pos0);
    }
    let tcheck = ctx.append_basic_block(func, "unit.t.check");
    let tstep = ctx.append_basic_block(func, "unit.t.step");
    let tbody = ctx.append_basic_block(func, "unit.t.body");
    let tend = ctx.append_basic_block(func, "unit.t.end");
    builder.build_unconditional_branch(tcheck).unwrap();
    builder.position_at_end(tcheck);
    let pos = ld(pos_slot, "unit.pos.v");
    let more = builder
        .build_int_compare(IntPredicate::SLT, pos, n, "unit.t.lt")
        .unwrap();
    builder.build_conditional_branch(more, tstep, tend).unwrap();
    builder.position_at_end(tstep);
    let rem = builder.build_int_sub(n, pos, "unit.rem").unwrap();
    match staged {
        None => {
            // A whole tick left in the call runs on the host's buffers, a remainder into the staging.
            let direct = builder
                .build_int_compare(IntPredicate::UGE, rem, tick, "unit.whole")
                .unwrap();
            builder.build_store(direct_slot, direct).unwrap();
            builder.build_unconditional_branch(tbody).unwrap();
        }
        Some(staged) => {
            let chunk = ctx.append_basic_block(func, "unit.chunk");
            let straight = ctx.append_basic_block(func, "unit.straight");
            builder
                .build_conditional_branch(staged, chunk, straight)
                .unwrap();
            builder.position_at_end(straight);
            builder
                .build_store(direct_slot, boolt.const_int(1, false))
                .unwrap();
            builder.build_unconditional_branch(tbody).unwrap();
            // Collect up to the tick's end: the input frames into the staging, then (an in-place host's input read
            // first) the same number of the last tick's staged output frames to the host.
            builder.position_at_end(chunk);
            let fill = ld(stage.n, "unit.fill");
            let room = builder.build_int_sub(tick, fill, "unit.room").unwrap();
            let m = umin(room, rem, "unit.chunk.m");
            for (c, (&dst, &src)) in stage.ins.iter().zip(env.inp).enumerate() {
                emit_copy(
                    ctx,
                    builder,
                    func,
                    dst,
                    fill,
                    src,
                    pos,
                    m,
                    &format!("unit.in{}", c),
                );
            }
            emit_copy(
                ctx,
                builder,
                func,
                out_l,
                pos,
                stage.out[0],
                fill,
                m,
                "unit.out.l",
            );
            emit_copy(
                ctx,
                builder,
                func,
                out_r,
                pos,
                stage.out[1],
                fill,
                m,
                "unit.out.r",
            );
            let fill2 = builder.build_int_add(fill, m, "unit.fill.next").unwrap();
            builder.build_store(stage.n, fill2).unwrap();
            let pos2 = builder.build_int_add(pos, m, "unit.pos.next").unwrap();
            builder.build_store(pos_slot, pos2).unwrap();
            builder
                .build_store(direct_slot, boolt.const_zero())
                .unwrap();
            let full = builder
                .build_int_compare(IntPredicate::EQ, fill2, tick, "unit.full")
                .unwrap();
            builder
                .build_conditional_branch(full, tbody, tcheck)
                .unwrap();
        }
    }
    builder.position_at_end(tbody);
    // The tick's buffers: the host's at the call's frame `pos`, or the staging at word 0.
    let direct = builder
        .build_load(boolt, direct_slot, "unit.direct.v")
        .unwrap()
        .into_int_value();
    let pos = ld(pos_slot, "unit.tick.pos");
    let base32 = builder
        .build_select(direct, pos, zero, "unit.base32")
        .unwrap()
        .into_int_value();
    let base = builder
        .build_int_z_extend(base32, i64t, "unit.base")
        .unwrap();
    let pick = |host: PointerValue<'ctx>, staged: PointerValue<'ctx>, name: &str| {
        builder
            .build_select(direct, host, staged, name)
            .unwrap()
            .into_pointer_value()
    };
    let tout = OutBufs::Split(
        pick(out_l, stage.out[0], "unit.dst.l"),
        pick(out_r, stage.out[1], "unit.dst.r"),
    );
    let tinp: Vec<PointerValue<'ctx>> = env
        .inp
        .iter()
        .zip(&stage.ins)
        .enumerate()
        .map(|(c, (&h, &s))| pick(h, s, &format!("unit.src{}", c)))
        .collect();
    let n64 = builder.build_int_z_extend(n, i64t, "unit.n64").unwrap();
    let no_sig: Option<Signal> = None;
    let nseg = plan.segs.len();
    // The writers Pd runs before all their table's readers store in their own segment (`SegPlan::tabws`), which commits
    // the tick's writes at its last sample; every other writer is a sink of the last segment.
    let (early_ws, late_ws): (Vec<TabW>, Vec<TabW>) =
        g.tab_ws.iter().cloned().partition(|t| t.early);
    for (s, sp) in plan.segs.iter().enumerate() {
        let last = s + 1 == nseg;
        let seg_ws: Vec<TabW> = early_ws
            .iter()
            .filter(|t| sp.tabws.contains(&t.node.untyped()))
            .cloned()
            .collect();
        let gs = SampleGraph {
            seg: match (s, last) {
                (0, _) => SegRole::First,
                (_, true) => SegRole::Last,
                _ => SegRole::Middle,
            },
            sig_l: if last { g.sig_l } else { &no_sig },
            sig_r: if last { g.sig_r } else { &no_sig },
            var_inputs: if last { g.var_inputs } else { &[] },
            // The signal -> control kernels (`env~`, `threshold~`, `snapshot~`, a `tabplay~`'s done test) are sinks:
            // they run at their sample's own time, which the last segment's clock gives, after every unit of the tick.
            sig_env: if last { g.sig_env } else { &[] },
            sig_qthr: if last { g.sig_qthr } else { &[] },
            sig_qsnap: if last { g.sig_qsnap } else { &[] },
            // A done-connected `tabplay~` steps in the last segment, which reads its phase before each sample's step.
            sig_tabpd: if last { g.sig_tabpd } else { &[] },
            qsnap_order: if last { g.qsnap_order } else { &[] },
            pd_sigctl_order: if last { g.pd_sigctl_order } else { &[] },
            blk_inputs: if last { g.blk_inputs } else { &[] },
            tab_ws: if last { &late_ws } else { &seg_ws },
            unit_feeds: &sp.feeds,
            tap_stores: &sp.tap_stores,
            tap_seeds: &sp.tap_seeds,
            unit_seeds: &sp.unit_seeds,
            ..*g
        };
        emit_block_loop(
            ctx,
            env.module,
            builder,
            func,
            env.fma_fn,
            env.oscs,
            env.lops,
            env.noises,
            env.var_ptrs,
            env.dl,
            env.ctl,
            &gs,
            tout,
            base,
            n64,
            // The `adc~` outlets are leaves the first segment seeds at its sample start ([`is_seeded_leaf`]); a later
            // segment reads them from its taps.
            if s == 0 { &tinp } else { &[] },
        );
        for &u in &sp.calls {
            let inst = &plan.units[u];
            let ins = &env.dl.unit_in[inst.in_base..inst.in_base + inst.class.n_in];
            let outs = &env.dl.unit_out[inst.out_base..inst.out_base + inst.class.n_out];
            // A switched C external runs only on a tick its canvas is on ([`UnitInst::gate_tap`]); while off its
            // vectors keep the last tick on's, which only the canvas's gates read, as zeros.
            let skip = inst.gate_tap.map(|t| {
                let f32t = ctx.f32_type();
                // SAFETY: a tap is 64 words; word 63 is the tick's last sample.
                let at = unsafe {
                    builder.build_in_bounds_gep(
                        f32t,
                        env.dl.taps[t],
                        &[i64t.const_int(TICK - 1, false)],
                        "unit.sw.at",
                    )
                }
                .unwrap();
                let fl = builder
                    .build_load(f32t, at, "unit.sw.flag")
                    .unwrap()
                    .into_float_value();
                let on = builder
                    .build_float_compare(
                        inkwell::FloatPredicate::UNE,
                        fl,
                        f32t.const_zero(),
                        "unit.sw.on",
                    )
                    .unwrap();
                let run = ctx.append_basic_block(func, "unit.sw.run");
                let skip = ctx.append_basic_block(func, "unit.sw.skip");
                builder.build_conditional_branch(on, run, skip).unwrap();
                builder.position_at_end(run);
                skip
            });
            match (inst.class.body, inst.ext_inst) {
                (UnitBody::Region, _) => {
                    let r = plan.units[..u]
                        .iter()
                        .filter(|x| x.region.is_some())
                        .count();
                    let body = inst
                        .region
                        .as_ref()
                        .expect("a region unit has its inner graph");
                    region::emit(env, body, &env.dl.regions[r], ins, outs);
                }
                (UnitBody::Emitted(body), _) => body(&UnitCall {
                    ctx,
                    module: env.module,
                    builder,
                    float: inst.float,
                    n: TICK as usize,
                    scratch: None,
                    ins,
                    outs,
                }),
                (UnitBody::Chunked(body, n), _) => {
                    let i32t = ctx.i32_type();
                    let f32t = ctx.f32_type();
                    let chunks = i32t.const_int(TICK / n as u64, false);
                    fft::for_range(
                        ctx,
                        builder,
                        func,
                        "unit.chunk",
                        i32t.const_zero(),
                        chunks,
                        &mut |k| {
                            let off = builder
                                .build_int_mul(k, i32t.const_int(n as u64, false), "unit.chunk.off")
                                .unwrap();
                            let at = |v: &PointerValue<'ctx>| {
                                fft::elem(builder, f32t, *v, off, "unit.chunk.at")
                            };
                            let (ins, outs): (Vec<_>, Vec<_>) =
                                (ins.iter().map(at).collect(), outs.iter().map(at).collect());
                            body(&UnitCall {
                                ctx,
                                module: env.module,
                                builder,
                                float: inst.float,
                                n,
                                scratch: None,
                                ins: &ins,
                                outs: &outs,
                            })
                        },
                    );
                }
                (UnitBody::External, Some(k)) => ext::emit_perform(
                    ctx,
                    env.module,
                    builder,
                    func,
                    k,
                    env.ctl.and_then(|c| c.queue.as_ref()),
                ),
                (UnitBody::External, None) => unreachable!("an external unit has an instance"),
                (UnitBody::Shift(_), _) => unreachable!("a `lrshift~` of the root is the external"),
                (UnitBody::Lag(d), _) => nest::emit_lag(
                    &UnitCall {
                        ctx,
                        module: env.module,
                        builder,
                        float: inst.float,
                        n: TICK as usize,
                        scratch: None,
                        ins,
                        outs,
                    },
                    d,
                ),
                (UnitBody::Tail(n), _) => subtab::emit_tail(
                    &UnitCall {
                        ctx,
                        module: env.module,
                        builder,
                        float: inst.float,
                        n: TICK as usize,
                        scratch: None,
                        ins,
                        outs,
                    },
                    n,
                    &inst.tail,
                ),
            }
            if let Some(skip) = skip {
                builder.build_unconditional_branch(skip).unwrap();
                builder.position_at_end(skip);
            }
        }
    }
    // After the tick: a tick on the host's buffers moves the call on by 64 frames. One into the staging either hands
    // the call's last `r` frames over and keeps the other `64 - r` (no `adc~`), or empties the input staging (`adc~`).
    let advance = ctx.append_basic_block(func, "unit.advance");
    let kept = ctx.append_basic_block(func, "unit.kept");
    builder
        .build_conditional_branch(direct, advance, kept)
        .unwrap();
    builder.position_at_end(advance);
    let pos_a = builder.build_int_add(pos, tick, "unit.pos.tick").unwrap();
    builder.build_store(pos_slot, pos_a).unwrap();
    builder.build_unconditional_branch(tcheck).unwrap();
    builder.position_at_end(kept);
    if adc {
        builder.build_store(stage.n, zero).unwrap();
    } else {
        let r = builder.build_int_sub(n, pos, "unit.rest").unwrap();
        emit_copy(
            ctx,
            builder,
            func,
            out_l,
            pos,
            stage.out[0],
            zero,
            r,
            "unit.rest.l",
        );
        emit_copy(
            ctx,
            builder,
            func,
            out_r,
            pos,
            stage.out[1],
            zero,
            r,
            "unit.rest.r",
        );
        let left = builder.build_int_sub(tick, r, "unit.rest.left").unwrap();
        builder.build_store(stage.n, left).unwrap();
        builder.build_store(pos_slot, n).unwrap();
    }
    builder.build_unconditional_branch(tcheck).unwrap();
    builder.position_at_end(tend);
}

#[cfg(test)]
mod dead_tests;
#[cfg(test)]
mod fft_tests;
#[cfg(test)]
mod hostblock_tests;
#[cfg(test)]
mod letshape_tests;
#[cfg(test)]
mod loadfix_tests;
#[cfg(test)]
mod movedline_tests;
#[cfg(test)]
mod region_tests;
#[cfg(test)]
mod sigctl_tests;
#[cfg(test)]
mod srunit_tests;
#[cfg(test)]
mod subenv_tests;
#[cfg(test)]
mod subfft_tests;
#[cfg(test)]
mod subframp_tests;
#[cfg(test)]
mod subtick_tests;
#[cfg(test)]
mod tsunit_tests;
#[cfg(test)]
mod unit_tests;
#[cfg(test)]
mod vdline_tests;
