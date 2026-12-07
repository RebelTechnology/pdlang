//! The memo keys of the per-sample lowering.
//!
//! The graph walk evaluates each signal once per sample and memoises its IR value in a `HashMap<MemoKey, FloatValue>`
//! (`eval::eval_node`), so a fan-out is one computation shared by every consumer. A parsed node's output is keyed by
//! its node; the values a node's lowering adds (the inner nodes of an expansion, a coefficient cell, a second outlet,
//! a per-loop flag) each have a variant of their own that names what it caches. Two keys are equal only when their
//! variant and every field are, so no key of one family can meet a key of another, on any host word size.
//!
//! The type has no `Ord`: nothing emits IR in key order (a cache is a `HashMap`; a caller that needs an order sorts the
//! slot numbers it extracts).

use std::fmt;

/// A parsed node's index (`pdlang_front::pdparse`: the k-th flattened canvas's nodes are `SUB_BASE * k + ordinal`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct NodeId(u32);

impl NodeId {
    /// The id of node `index`. Panics if it does not fit 32 bits (a patch's node index never comes near it).
    pub(crate) fn new(index: usize) -> Self {
        NodeId(
            u32::try_from(index)
                .unwrap_or_else(|_| panic!("node index {index} does not fit a NodeId")),
        )
    }

    /// The node's index in the parse.
    pub(crate) fn index(self) -> usize {
        self.0 as usize
    }
}

impl fmt::Display for NodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// A small index inside a key (an inlet, outlet, port, slot or the position of an inner node in an expansion).
fn small(i: usize) -> u32 {
    u32::try_from(i).unwrap_or_else(|_| panic!("memo key field {i} does not fit 32 bits"))
}

/// What one memo entry caches. See the module doc.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum MemoKey {
    /// The output (outlet 0) of a parsed node.
    Node(NodeId),
    /// The 0 a node reads on an unconnected signal inlet (one per node: every such inlet's value is the same 0).
    ZeroInlet { node: NodeId },
    /// The `j`-th inner node (0 `rzero~`, 1 `rpole~`) of a `hip~`'s expansion (the gain keeps the node).
    HipInner { hip: NodeId, j: u32 },
    /// The inner `floor` of a `clip~`'s expansion.
    ClipInner { clip: NodeId },
    /// The inner `floor` of a `wrap~`'s expansion.
    WrapInner { wrap: NodeId },
    /// The `j`-th inner node of a `cos~`'s series expansion (`filters::cos_expansion`; the root keeps the node).
    CosInner { cos: NodeId, j: u32 },
    /// The `j`-th inner node of a unary operator's expansion (`abs~`, cyclone's unops).
    UnopAbs { node: NodeId, j: u32 },
    /// The `j`-th element of a `catch~`'s sum of its `throw~`s (`2 * i` a read, `2 * i + 1` an add).
    CatchElem { catch: NodeId, j: u32 },
    /// The `j`-th add of the fan-in sum into inlet `inlet` of `dst`.
    FaninAdd { dst: NodeId, inlet: u32, j: u32 },
    /// A queue-driven `bp~`'s coefficient `j`, loaded this sample.
    BpCoef { node: NodeId, j: u32 },
    /// A queue-driven pd `lop~` / `hip~`'s coefficient `j` (filter slot `slot`), loaded this sample.
    LopCoef { slot: u32, j: u32 },
    /// The `j`-th inner node of a `vcf~` composite.
    VcfInner { node: NodeId, j: u32 },
    /// A `vcf~`'s coefficient cell `j` (filter slot `slot`).
    VcfCoef { slot: u32, j: u32 },
    /// A queue-driven `biquad~`'s coefficient `j` (0 fb1, 1 fb2, 2 ff1, 3 ff2, 4 ff3), loaded this sample.
    PdBqCoef { node: NodeId, j: u32 },
    /// The scalar a pd-mode filter reads on an unconnected coefficient inlet `inlet` (its creation argument).
    PdCoef { node: NodeId, inlet: u32 },
    /// The scalar a pd-mode `slop~` reads on an unconnected inlet `inlet`.
    PdSlop { node: NodeId, inlet: u32 },
    /// The `j`-th inner node of an hvcc-mode table reader's expansion (the last op keeps the node).
    HvTab { node: NodeId, j: u32 },
    /// Outlet `outlet` (>= 1) of an `expr~` / `fexpr~`.
    SigexprOut { node: NodeId, outlet: u32 },
    /// Outlet `outlet` of an `adc~`.
    AdcOut { node: NodeId, outlet: u32 },
    /// Outlet 1 of a complex filter (`cpole~` / `czero~` ...).
    CfiltOut1 { node: NodeId },
    /// The root canvas's `switch~` gate of output channel `j`.
    RootGate { j: u32 },
    /// Port `port` of a block unit's output, seeded at the sample start.
    UnitOut { node: NodeId, port: u32 },
    /// The sample's index in Pd's 64-sample tick, seeded for a `tabreceive~`.
    TabrecvTick,
    /// The point a `tabsend~` that runs after the `tabreceive~` `recv` stored one tick ago.
    TabrecvRing { recv: NodeId },
    /// Present when the sample loop runs in runs that never cross a tick (`eval::PD_TICK_RUN_KEY`).
    TickRun,
    /// A pd filter slot stepped in a tick run (flushed at the tick's end).
    TickRunSlot { slot: u32 },
    /// An exact pd `osc~` slot stepped in a tick run.
    TickRunOsc { slot: u32 },
    /// A pd-mode `tabosc4~` slot stepped in a tick run (its value is the table's point count).
    TickRunTabosc { slot: u32 },
    /// Present when a pd-mode `tabosc4~` of a fixed-length table may step in tick runs.
    TaboscRun,
    /// The double phase of a pd osc slot that a run carries (an f64 value: the phase at the sample's start), seeded
    /// by a loop whose runs keep the phase in a register (`abi::emit_block_loop`, `eval::pd_phase_run_slots`).
    PhaseRun { slot: u32 },
    /// The double phase after the sample's step of a slot seeded with [`MemoKey::PhaseRun`] (an f64 value).
    PhaseRunNext { slot: u32 },
    /// Present when a pd `phasor~` slot may carry its double phase over a run ([`MemoKey::PhaseRun`]).
    PhasorRun,
    /// A pd-mode `hip~` slot the sample stepped with its per-sample `coef < 1` test (its value is the slot's `k`).
    HipStep { slot: u32 },
    /// The cutoff in Hz such a `hip~` slot's coefficient was made from this sample (a queue cell's or a carrier's),
    /// absent for a slot whose coefficient is its init-time constant.
    HipCut { slot: u32 },
    /// A pd-mode `hip~` slot's coefficient (`j` 0) and gain (`j` 1) in a run copy that steps it as the filter alone:
    /// the run's header found its coefficient below 1 (`abi::emit_block_loop`'s hip~ copies).
    HipFast { slot: u32, j: u32 },
}

impl MemoKey {
    /// The key of node `index`'s output.
    pub(crate) fn node(index: usize) -> Self {
        MemoKey::Node(NodeId::new(index))
    }

    /// The node index if this is a parsed node's own key.
    pub(crate) fn as_node(self) -> Option<usize> {
        match self {
            MemoKey::Node(n) => Some(n.index()),
            _ => None,
        }
    }

    /// The node index of a parsed node's own key. Panics for any other key: the caller's signal is always a node's.
    pub(crate) fn expect_node(self) -> usize {
        self.as_node()
            .unwrap_or_else(|| panic!("memo key {self:?} is not a parsed node's"))
    }
}

impl fmt::Display for MemoKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MemoKey::Node(n) => write!(f, "{n}"),
            k => write!(f, "{k:?}"),
        }
    }
}

/// [`MemoKey::Node`] of node `index` (the key of a node's own output).
pub(crate) fn node_key(index: usize) -> MemoKey {
    MemoKey::node(index)
}
/// [`MemoKey::ZeroInlet`].
pub(crate) fn zero_inlet_key(node: usize) -> MemoKey {
    MemoKey::ZeroInlet {
        node: NodeId::new(node),
    }
}
/// [`MemoKey::HipInner`].
pub(crate) fn hip_inner_key(hip: usize, j: usize) -> MemoKey {
    MemoKey::HipInner {
        hip: NodeId::new(hip),
        j: small(j),
    }
}
/// [`MemoKey::ClipInner`].
pub(crate) fn clip_inner_key(clip: usize) -> MemoKey {
    MemoKey::ClipInner {
        clip: NodeId::new(clip),
    }
}
/// [`MemoKey::WrapInner`].
pub(crate) fn wrap_inner_key(wrap: usize) -> MemoKey {
    MemoKey::WrapInner {
        wrap: NodeId::new(wrap),
    }
}
/// [`MemoKey::CosInner`].
pub(crate) fn cos_inner_key(cos: usize, j: usize) -> MemoKey {
    MemoKey::CosInner {
        cos: NodeId::new(cos),
        j: small(j),
    }
}
/// [`MemoKey::UnopAbs`].
pub(crate) fn unop_abs_key(node: usize, j: usize) -> MemoKey {
    MemoKey::UnopAbs {
        node: NodeId::new(node),
        j: small(j),
    }
}
/// [`MemoKey::CatchElem`].
pub(crate) fn catch_elem_key(catch: usize, j: usize) -> MemoKey {
    MemoKey::CatchElem {
        catch: NodeId::new(catch),
        j: small(j),
    }
}
/// [`MemoKey::FaninAdd`].
pub(crate) fn fanin_add_key(dst: usize, inlet: usize, j: usize) -> MemoKey {
    MemoKey::FaninAdd {
        dst: NodeId::new(dst),
        inlet: small(inlet),
        j: small(j),
    }
}
/// [`MemoKey::BpCoef`].
pub(crate) fn bp_coef_key(node: usize, j: usize) -> MemoKey {
    MemoKey::BpCoef {
        node: NodeId::new(node),
        j: small(j),
    }
}
/// [`MemoKey::LopCoef`].
pub(crate) fn lop_coef_key(slot: usize, j: usize) -> MemoKey {
    MemoKey::LopCoef {
        slot: small(slot),
        j: small(j),
    }
}
/// [`MemoKey::VcfInner`].
pub(crate) fn vcf_inner_key(node: usize, j: usize) -> MemoKey {
    MemoKey::VcfInner {
        node: NodeId::new(node),
        j: small(j),
    }
}
/// [`MemoKey::VcfCoef`].
pub(crate) fn vcf_coef_key(slot: usize, j: usize) -> MemoKey {
    MemoKey::VcfCoef {
        slot: small(slot),
        j: small(j),
    }
}
/// [`MemoKey::PdBqCoef`].
pub(crate) fn pd_bq_coef_key(node: usize, j: usize) -> MemoKey {
    MemoKey::PdBqCoef {
        node: NodeId::new(node),
        j: small(j),
    }
}
/// [`MemoKey::PdCoef`].
pub(crate) fn pd_coef_key(node: usize, inlet: usize) -> MemoKey {
    MemoKey::PdCoef {
        node: NodeId::new(node),
        inlet: small(inlet),
    }
}
/// [`MemoKey::PdSlop`].
pub(crate) fn pd_slop_key(node: usize, inlet: usize) -> MemoKey {
    MemoKey::PdSlop {
        node: NodeId::new(node),
        inlet: small(inlet),
    }
}
/// [`MemoKey::HvTab`].
pub(crate) fn hv_tab_key(node: usize, j: usize) -> MemoKey {
    MemoKey::HvTab {
        node: NodeId::new(node),
        j: small(j),
    }
}
/// [`MemoKey::SigexprOut`].
pub(crate) fn sigexpr_out_key(node: usize, outlet: usize) -> MemoKey {
    MemoKey::SigexprOut {
        node: NodeId::new(node),
        outlet: small(outlet),
    }
}
/// [`MemoKey::AdcOut`].
pub(crate) fn adc_out_key(node: usize, outlet: usize) -> MemoKey {
    MemoKey::AdcOut {
        node: NodeId::new(node),
        outlet: small(outlet),
    }
}
/// [`MemoKey::CfiltOut1`].
pub(crate) fn cfilt_out1_key(node: usize) -> MemoKey {
    MemoKey::CfiltOut1 {
        node: NodeId::new(node),
    }
}
/// [`MemoKey::RootGate`].
pub(crate) fn root_gate_key(j: usize) -> MemoKey {
    MemoKey::RootGate { j: small(j) }
}
/// [`MemoKey::UnitOut`].
pub(crate) fn unit_out_key(node: usize, port: usize) -> MemoKey {
    MemoKey::UnitOut {
        node: NodeId::new(node),
        port: small(port),
    }
}
/// [`MemoKey::TabrecvRing`].
pub(crate) fn tabrecv_ring_key(recv: usize) -> MemoKey {
    MemoKey::TabrecvRing {
        recv: NodeId::new(recv),
    }
}
/// [`MemoKey::TickRunSlot`].
pub(crate) fn pd_tick_run_slot_key(slot: usize) -> MemoKey {
    MemoKey::TickRunSlot { slot: small(slot) }
}
/// [`MemoKey::TickRunOsc`].
pub(crate) fn pd_tick_run_osc_key(slot: usize) -> MemoKey {
    MemoKey::TickRunOsc { slot: small(slot) }
}
/// [`MemoKey::TickRunTabosc`].
pub(crate) fn pd_tick_run_tabosc_key(slot: usize) -> MemoKey {
    MemoKey::TickRunTabosc { slot: small(slot) }
}
/// [`MemoKey::PhaseRun`].
pub(crate) fn pd_phase_run_key(slot: usize) -> MemoKey {
    MemoKey::PhaseRun { slot: small(slot) }
}
/// [`MemoKey::PhaseRunNext`].
pub(crate) fn pd_phase_run_next_key(slot: usize) -> MemoKey {
    MemoKey::PhaseRunNext { slot: small(slot) }
}
/// [`MemoKey::HipStep`].
pub(crate) fn hip_step_key(slot: usize) -> MemoKey {
    MemoKey::HipStep { slot: small(slot) }
}
/// [`MemoKey::HipCut`].
pub(crate) fn hip_cut_key(slot: usize) -> MemoKey {
    MemoKey::HipCut { slot: small(slot) }
}
/// [`MemoKey::HipFast`].
pub(crate) fn hip_fast_key(slot: usize, j: usize) -> MemoKey {
    MemoKey::HipFast {
        slot: small(slot),
        j: small(j),
    }
}

#[cfg(test)]
mod memo_tests;
