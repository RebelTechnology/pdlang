//! Per-patch lowering plans: binop right operands, inlet order, send / receive and FMA plans.

use super::memo::*;
use super::pdparse;
use super::signal::TabFeed;
use super::{
    adc_channels, sendrecv_class, sendrecv_ns, ControlPlan, DelayPlan, GateSpec, Patch, Signal,
};
use pdlang_front::compat::OrderRules;
use pdlang_front::diag;
use pdlang_front::diag::{Code, Diag};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;
use std::rc::Rc;

/// The right operand of a signal binop (`*~` or `+~`): a scalar creation-arg,
/// or a second signal. Shared by `Mul` and `Add` — both have the identical
/// two-signal / signal×scalar shape, differing only in the LLVM op emitted.
#[derive(Clone)]
pub(super) enum BinRight {
    Scalar(f64),
    Signal(Rc<Signal>),
}

/// Which of vanilla Pd's three `log~` perform routines a `Signal::LogBin` is (`src/d_arithmetic.c`): the class follows
/// the inlets' shapes, not their values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum LogClass {
    /// `log_tilde_perform_scalar`: the base is a float that is constant over the block, the creation argument
    /// (`BinRight::Scalar`) or the float last sent to the right inlet (`BinRight::Signal` of a message-driven `sig~`).
    /// The multiplier `1 / log(base)` (or 1) is taken once per block and multiplies `log(value)`.
    Scalar,
    /// `log_tilde_perform`: a signal is connected to the right inlet, the base is read per sample and the result is
    /// `log(value) / log(base)`, or `log(value)` for a base that is 1 or at most 0.
    Vector,
    /// `log_tilde_perform_reversescalar`: an argument-less `log~` whose value is its main inlet's scalar (nothing
    /// connected, or the float last sent there, a message-driven `sig~`) over a signal base read per sample: -1000 for
    /// a base at most 1 or a value below 0, else `log(value) / log(base)` (a value 0 gives -inf).
    Reverse,
}

/// How one signal `r~`/`receive~` node resolves.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum ReadKind {
    /// hvcc's `__varread~f` runs AFTER the var's `__varwrite~f` in the same
    /// sample: the `r~` output IS the `s~` input (pure alias, no state). The
    /// payload is the `s~` node whose inlet-0 signal is aliased.
    Alias(usize),
    /// Exactly two connected `s~` with this name and the `r~` reached only after
    /// every write: hvcc's per-receive `__add~f(read(var0), read(var1))`
    /// (generated C verified). Payload: the two `s~` nodes in
    /// file order.
    Sum2(usize, usize),
    /// hvcc's `__varread~f` runs BEFORE the var's write in the same sample, so
    /// the `r~` sees the PREVIOUS sample (var zero-initialised by
    /// `sVarf_init(.., 0.0f, ..)`). Payload: the `s~` node that writes the var.
    Delayed(usize),
    /// A `catch~` with >= 2 connected `throw~`. hvcc's
    /// `remap_send_receive` (HeavyGraph.py:573-598) gives the receive ONE
    /// `__add~f`: read(var0) on inlet 0, every other read on inlet 1, which
    /// `cascade_expansion` folds left: `r0 + ((r1 + r2) + r3) ..` (hvcc's generated C for a
    /// `throw~` / `catch~` probe). Each element is
    /// `(throw~ node, delayed)`: `delayed` iff the read of that throw's var is
    /// scheduled before its write (same rule as `Delayed`, per var).
    Mix(Vec<(usize, bool)>),
    /// libpd / pdlang mode only, `SendRecvPlan::pd_reads`: Pd's DSP sort reaches the `r~` / `catch~`
    /// before its writer, so it reads the writer's input of 64 samples earlier (the previous block; zero in the
    /// first block). Payload: the `s~` / `throw~` node. Lowered as a 64-sample ring per writer (`blocks`).
    Block(usize),
    /// libpd / pdlang mode only: a `catch~` with >= 2 connected `throw~`: Pd's catch~ buffer, the left
    /// fold `(t0 + t1) + ..` of the throws in the order they add into it (those Pd sorts after the catch~, from
    /// the previous block, then those sorted before it). Each element is `(throw~ node, previous block)`.
    PdSum(Vec<(usize, bool)>),
    /// libpd / pdlang mode only, `SendRecvPlan::pd_reads`: Pd binds a duplicate `s~` / `catch~` name to
    /// the first-created object (`pd_findbyclass`, m_pd.c, "multiply defined"). A `catch~` that is not the first
    /// of its name gets no `throw~` and outputs zero; an `r~` whose first-created `s~` has no input reads zero.
    Zero,
    /// Not lowerable (honest hard error when the `r~` is reached).
    Error(Diag),
}

/// Signal `s~`/`r~` resolution plan, built ONCE per patch
/// before the graph walk. It reproduces hvcc's semantics exactly as read from
/// its sources AND its generated C:
///
/// * `PdSendObject`/`PdReceiveObject` give every `s~ N`/`r~ N` (and the
///   `send~`/`receive~` spellings) the registered name `sndrcv_sig_N`;
///   `HeavyGraph.add_object` registers objects in FILE order, so the name dict
///   (`LocalVars`) lists names in the order of their FIRST `s~`/`r~` object.
/// * `HeavyGraph.remap_send_receive` walks names in that order and, per name,
///   appends one `__var~f` + one `__varwrite~f` per connected `s~` (file
///   order); each `r~` gets its own `__varread~f` (several sends: one read per
///   send summed by an `__add~f`). All s~/r~ objects are then removed.
/// * `order_signal_objects` iterates the graph's LEAVES in insertion order and
///   emits each leaf's not-yet-ordered parents depth-first. The `__varwrite~f`
///   leaves are the first IR objects in the graph (every other object is
///   re-added by `reduce`, which runs after the remap), so ALL writes are
///   scheduled first, in remap order, each preceded by its not-yet-scheduled
///   input chain; a `__varread~f` is a root (no inlets). Hence a read is
///   scheduled the first time a write's input chain reaches it, or after every
///   write if no write's chain contains it.
///
/// So an `r~` of name N sees the CURRENT sample unless the earliest write whose
/// input chain contains it is at or before N's own write in that order (a
/// chain `s~ b <- .. <- r~ a` with `b` registered before `a`, or a feedback loop
/// `r~ N -> .. -> s~ N`): then it reads the previous sample. Both cases were
/// confirmed in hvcc's generated `process()`.
#[derive(Debug, Default)]
pub(super) struct SendRecvPlan {
    /// Per `r~` node index: how it resolves.
    pub(super) reads: std::collections::HashMap<usize, ReadKind>,
    /// Interned one-sample var slots, first-encounter order: the `s~` node index
    /// whose input is stored into the slot at the end of every sample. Interned
    /// lazily during resolution so an unreachable delayed `r~` costs nothing.
    pub(super) vars: std::cell::RefCell<Vec<usize>>,
    /// libpd / pdlang mode: interned 64-sample block rings, first-encounter order: the `s~` / `throw~`
    /// node whose input is stored into the ring at the end of every sample (read 64 samples later). Empty in hvcc
    /// mode and for every patch without a previous-block read, so no other IR changes.
    pub(super) blocks: std::cell::RefCell<Vec<usize>>,
    /// libpd / pdlang mode: each `tabreceive~` that runs before the `tabsend~` writing its table, `(receiver node,
    /// sender node)`, in resolution order. The sender's input is interned in `blocks` (its ring is read one tick
    /// later: the sample start seeds the receiver's memo key, `eval::tabsig::tabrecv_ring_key`).
    pub(super) tab_rings: std::cell::RefCell<Vec<(usize, usize)>>,
    /// The points each interned `tabsend~` ring holds at load, `(sender node, the table's points)`: the ring is seeded
    /// with the first `min(points, 64)` of them, so a receiver that runs before the first write sees Pd's table.
    pub(super) tab_seeds: std::cell::RefCell<Vec<(usize, std::rc::Rc<[f32]>)>>,
    /// hvcc's effective per-inlet signal-connection order: the
    /// order `cascade_expansion` folds a fan-in in. Built with the plan because
    /// hvcc's `remap_send_receive` is one of the steps that permutes it.
    pub(super) inlet_order: InletOrder,
    /// Fixed-delay `delwrite~` / `delread~` plan. Empty for every
    /// patch without delay lines.
    pub(super) delay: DelayPlan,
    /// The static loadbang event schedule (`pdlang_control::control`).
    /// `None` for every patch without control.
    pub(super) ctl: Option<ControlPlan>,
    /// `adc~` is lowered (ctx ABI only; the render ABI keeps its refusal text).
    pub(super) adc_ok: bool,
    /// Every reached `adc~` outlet `(memo key, input buffer index)`, first-encounter
    /// order; each is loaded at the start of every sample (`emit_block_loop`).
    pub(super) adc_used: std::cell::RefCell<Vec<(MemoKey, usize)>>,
    /// hvcc's numInputBuffers (`adc_num_inputs`); 0 = no `adc~` (or the render ABI).
    pub(super) num_inputs: usize,
    /// libpd / pdlang mode only: each `~` object's position in Pd's DSP chain (`delay::pd_dsp_order`), the
    /// order Pd adds the sources of a signal fan-in in. `None` in hvcc mode and where the sort model gives none.
    pub(super) pd_pos: Option<std::collections::HashMap<usize, usize>>,
    /// libpd / pdlang mode: each signal connection's (index in `Patch::edges`) position in the order Pd's DSP sort
    /// walks it (`delay::pd_dsp_walk`), the order the connections of one fan-in add in. `None` where `pd_pos` is.
    pub(super) pd_walk: Option<std::collections::HashMap<usize, usize>>,
    /// libpd / pdlang mode: the block units a resolved tree reached (`lower/unit.rs`), first-encounter order. Each
    /// unit's input is resolved after the output trees, as the `s~` vars' are.
    pub(super) units: std::cell::RefCell<Vec<usize>>,
    /// The value of every `(source node, outlet)` the graph walk resolved (`resolve::resolve_edge`).
    pub(super) resolved: ResolvedEdges,
}

/// `resolve::resolve_edge`'s memo: per `(source node, outlet)`, the signal it carries. A node's value does not depend
/// on which consumer reads it, so every consumer of a fanned-out outlet gets the one resolved tree, whose operands
/// (`Rc`) it shares: a patch whose signal graph fans out and reconverges resolves in time and memory linear in its
/// edges, not in the number of paths through it.
#[derive(Default)]
pub(super) struct ResolvedEdges(
    pub(super) std::cell::RefCell<std::collections::HashMap<(usize, OutletIdx), Signal>>,
);

impl std::fmt::Debug for ResolvedEdges {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ResolvedEdges({} outlets)", self.0.borrow().len())
    }
}

/// Pseudo-inlet holding the REST of an identity binop's split left-inlet list
/// (`+~ 0` / `-~ 0` / `*~ 1` / `/~ 1` with >1 left connections, see
/// `InletOrder`). No supported object has an inlet this high.
pub(super) const IDENT_REST_INLET: InletIdx = InletIdx::from_u32(7);

/// hvcc's effective order of the signal connections into every inlet. Pd sums every signal connection into one inlet; hvcc makes that sum
/// explicit in `HeavyGraph.cascade_expansion` (HeavyGraph.py:646-688) as a
/// LEFT FOLD of `__add~f` over `o.inlet_connections[i]`: `((c0 + c1) + c2) + ..`.
/// f32 addition is commutative but NOT associative, so the ORDER of that list
/// decides the bits. It is NOT the `#X connect` order: it is the connect order
/// as permuted by the graph rewrites that run BEFORE `cascade_expansion`
/// (`HeavyGraph.prepare`, HeavyGraph.py:441-455), which this struct replays:
///
/// 1. `connect_objects` appends in `#X connect` (file) order.
/// 2. `remap_send_receive` (HeavyGraph.py:528-604): for each send name with a
///    connected `s~` (registration order = first `s~`/`r~` object of the name),
///    every `r~` of that name (file order) has its outlet connections re-sourced
///    from a new `__varread~f`/`__add~f`. A re-sourced connection is removed from
///    its destination inlet list and APPENDED at the end
///    (`HeavyLangObject.replace_connection`, HeavyLangObject.py:264-267:
///    "connection order doesn't matter at the inlet").
/// 3. `reduce` (HeavyGraph.py:606-644) iterates the original objects in file
///    order. Abstractions (`osc~ phasor~ sig~ noise~ lop~ hip~ bp~ clip~ wrap~`,
///    all `pd2hv/libs/pd/*.pd` graphs) reduce to themselves: their connections
///    never move. An `HLangBinop` (`*~ +~ -~ /~ max~ min~`) is replaced by an IR
///    object, so each of its OUTLET connections is appended at the end of its
///    destination's list at that moment, while its own INLET lists move
///    order-preserving. `dac~` (`HLangDac`) only moves its inlet lists
///    order-preserving. An identity binop (`+~ 0`, `-~ 0`, `*~ 1`, `/~ 1`, right
///    inlet unconnected, HLangBinop.py:100-125) with >1 left connections becomes
///    ONE `__add~f` with the current first connection on inlet 0 and the rest
///    on inlet 1 (`IDENT_REST_INLET` here), so its value is `c0 + fold(rest)`.
///
/// Verified in hvcc's GENERATED C for 3- and 4-edge fan-in in non-sorted
/// connect order with mixed-magnitude sources and by inf dB renders.
#[derive(Debug, Default)]
pub(super) struct InletOrder {
    /// (dst node, inlet) -> indices into `patch.edges`, in hvcc's order.
    lists: std::collections::HashMap<(usize, InletIdx), Vec<usize>>,
    /// Identity binops hvcc split into `c0 + fold(rest)` (see above).
    pub(super) ident_split: std::collections::HashSet<usize>,
    /// `*~ 0` nodes: hvcc removes them AND their connections (HLangBinop.py:
    /// "this object does nothing at all"). Feeding a fan-in is a hard error in hvcc mode; the pd modes, where Pd keeps
    /// the box, read it as hvcc's +0 only for a lone connection into a `dac~` or a binop's right inlet and as `x * 0`
    /// everywhere else (`resolve_edge`).
    pub(super) dropped: std::collections::HashSet<usize>,
}

/// `Some(k)` if `node` is a signal binop whose right operand is the creation-arg
/// scalar `k` with NOTHING connected to inlet 1 (hvcc's `f_` connection format).
fn binop_scalar_arg(patch: &Patch, node: &pdparse::Node) -> Option<f64> {
    if !matches!(
        node.name.as_str(),
        "*~" | "+~" | "-~" | "/~" | "max~" | "min~"
    ) {
        return None;
    }
    let k = node.args.first().and_then(|a| a.as_num())?;
    if patch
        .edges
        .iter()
        .any(|e| e.dst_node == node.index && e.dst_inlet == InletIdx::new(1))
    {
        return None;
    }
    Some(k)
}

impl InletOrder {
    pub(super) fn build(patch: &Patch) -> InletOrder {
        let mut io = InletOrder::default();
        for (i, e) in patch.edges.iter().enumerate() {
            io.lists
                .entry((e.dst_node.untyped(), e.dst_inlet))
                .or_default()
                .push(i);
        }
        let mut nodes: Vec<&pdparse::Node> = patch.nodes.iter().collect();
        nodes.sort_by_key(|n| n.index);
        let out_edges = |src: usize| -> Vec<usize> {
            (0..patch.edges.len())
                .filter(|&i| patch.edges[i].src_node == NodeId::from_untyped(src))
                .collect()
        };

        // 2. remap_send_receive: r~ outlet connections re-sourced (appended).
        let sr_name = |n: &pdparse::Node| -> Option<String> {
            sendrecv_class(&n.name)?;
            match n.args.as_slice() {
                [pdparse::Arg::Sym(s)] => Some(format!("{}{}", sendrecv_ns(&n.name), s)),
                _ => None,
            }
        };
        let mut names: Vec<String> = Vec::new();
        for n in &nodes {
            if let Some(nm) = sr_name(n) {
                if !names.contains(&nm) {
                    names.push(nm);
                }
            }
        }
        for nm in &names {
            let connected_send = nodes.iter().any(|n| {
                sendrecv_class(&n.name) == Some(true)
                    && sr_name(n).as_deref() == Some(nm.as_str())
                    && patch.edges.iter().any(|e| e.dst_node == n.index)
            });
            if !connected_send {
                continue;
            }
            for r in nodes.iter().filter(|n| {
                sendrecv_class(&n.name) == Some(false) && sr_name(n).as_deref() == Some(nm.as_str())
            }) {
                for i in out_edges(r.index.untyped()) {
                    io.move_to_end(i);
                }
            }
        }

        // 3. reduce: binops in file order (dac~ and abstractions never permute).
        for n in &nodes {
            // HLangAdc.reduce replaces the adc by `__inlet` objects, appending
            // each connection at its destination inlet's end, outlet by outlet (measured
            // on a fan-in in hvcc's generated C).
            if n.name == "adc~" {
                let outlets = adc_channels(n).map(|c| c.len()).unwrap_or(0);
                for o in 0..outlets {
                    let es: Vec<usize> = out_edges(n.index.untyped())
                        .into_iter()
                        .filter(|&i| patch.edges[i].src_outlet == OutletIdx::new(o))
                        .collect();
                    for i in es {
                        io.move_to_end(i);
                    }
                }
                continue;
            }
            // + `pow~` (the same HLangBinop; never an identity: PW07).
            if !matches!(
                n.name.as_str(),
                "*~" | "+~" | "-~" | "/~" | "max~" | "min~" | "pow~"
            ) {
                continue;
            }
            if let Some(k) = binop_scalar_arg(patch, n) {
                let identity = match n.name.as_str() {
                    "+~" | "-~" => k == 0.0,
                    "*~" | "/~" => k == 1.0,
                    _ => false,
                };
                if identity {
                    let left = io
                        .lists
                        .entry((n.index.untyped(), InletIdx::new(0)))
                        .or_default();
                    if left.len() > 1 {
                        let rest = left.split_off(1);
                        io.lists.insert((n.index.untyped(), IDENT_REST_INLET), rest);
                        io.ident_split.insert(n.index.untyped());
                    }
                } else if n.name == "*~" && k == 0.0 {
                    io.dropped.insert(n.index.untyped());
                }
            }
            for i in out_edges(n.index.untyped()) {
                io.move_to_end(i);
            }
        }
        io
    }

    /// Remove edge `i` from whichever inlet list holds it and append it there.
    fn move_to_end(&mut self, i: usize) {
        for list in self.lists.values_mut() {
            if let Some(p) = list.iter().position(|x| *x == i) {
                list.remove(p);
                list.push(i);
                return;
            }
        }
    }

    /// The edges into `(dst, inlet)`, in hvcc's fold order.
    pub(super) fn edges(&self, dst: usize, inlet: InletIdx) -> &[usize] {
        self.lists
            .get(&(dst, inlet))
            .map(|v| v.as_slice())
            .unwrap_or(&[])
    }
}

/// hvcc's `HeavyGraph.fma_replacement` (HeavyGraph.py:693-741; run by `prepare` at :459 AFTER `remap_send_receive` :444; `reduce` :451 and `cascade_expansion` :455). For every `__mul~f`, in the graph's object-dict
/// order, with exactly one connection on each inlet and exactly ONE outlet
/// connection whose destination is an `__add~f` (either inlet) or an `__sub~f`
/// at inlet 0, that destination itself having one connection per inlet and >= 1
/// outlet connection, hvcc builds `__fma~f` / `__fms~f` (inlets: mul-in0,
/// mul-in1, the add's OTHER input) and deletes the mul and the add. Verified
/// against hvcc's GENERATED C:
///
/// * `__hv_fma_f` HV_SIMD_NONE = `hv_fma_f(a, b, c)` = `fmaf(a, b, c)`
///   (HvMath.h:738-761, HvUtils.h:259-263): ONE rounding. pdlang lowers it to
///   the `llvm.fma.f32` intrinsic (the one osc~ already uses; NOT a fast-math /   `contract` flag). `fmaf(a,b,c) == fmaf(a,b,c')` for `c` on either add
///   inlet (f32 addition commutes), so the inlet the mul fed is irrelevant.
/// * `__hv_fms_f` HV_SIMD_NONE = `(bIn0 * bIn1) - bIn2` (HvMath.h:763-787):
///   TWO roundings, i.e. exactly today's `fmul` + `fsub` - so an fms rewrites
///   nothing here (it is recorded only so the classification is complete).
/// * Mul candidates (HLangBinop.py:79-146): a two-signal `*~` (`ff`) and a
///   `*~ k` (`f_`) with `k` not in {0, 1, -1} are `__mul~f` (the scalar is a
///   `__var_k~f` CONNECTION on inlet 1, so it fuses). `*~ 0` is deleted, `*~ 1`
///   is a pass-through (or an `__add~f` with >1 left edges), `*~ -1` is
///   `__neg~f`: none is a mul. After `cascade_expansion` every signal inlet has
///   at most one connection, so the inlet conditions always hold.
/// * Add targets: a two-signal `+~`, `+~ k` (k != 0, `__var_k~f` on inlet 1), an
///   identity split (`+~ 0` / `-~ 0` / `*~ 1` / `/~ 1` with >1 left edges), and
///   every cascade `__add~f` of a fan-in (dac~, s~, binop, abstraction inlet).
///   NOT targets: the dac~ `__add~f` (inlet 1 is the output buffer, zero
///   connections, HLangDac.py:45-56), an `s~` (`__varwrite~f`), a `-~` right
///   inlet, an abstraction (`__graph`) inlet without fan-in.
/// * Order: the object dict holds the reduced `__mul~f`s in the FILE order of
///   their `*~` (reduce iterates objects in insertion order and appends), and an
///   add consumed by an earlier mul is gone, so when two fusable muls feed one
///   add the LOWER node index fuses and the other stays a plain `fmul` feeding
///   the fma's third input. A mul fed by an fma, and an fma feeding a later add,
///   fuse independently (chains).
#[derive(Default)]
pub(super) struct FmaPlan {
    /// add memo key (`+~` node index, identity-split node index, or
    /// `fanin_add_key`) -> the `*~` node fused into it.
    fused: std::collections::HashMap<MemoKey, usize>,
    /// `*~` nodes whose hvcc behaviour on THIS shape is unverified: lowering one
    /// is a hard error, never a silent mismatch.
    errors: std::collections::HashMap<usize, Diag>,
    /// Identity binops (`+~ 0`, `-~ 0`, `*~ 1`, `/~ 1`, one left connection) that hvcc replaces by a
    /// pass-through of a `*~`'s connection (HP52, FM07, FM08). `apply` removes them from the tree, as hvcc removes
    /// them from the graph; only identities fed by a `*~` are listed, so no other patch's IR moves.
    unwrap: std::collections::HashSet<usize>,
    /// Every operand `apply` rewrote, over all the trees it was given: an operand two roots share stays shared.
    memo: ApplyMemo,
}

/// What a `*~`'s single hvcc outlet connection lands on.
enum FmaTarget {
    /// An `__add~f` with this memo key: hvcc builds `__fma~f`. The second field is the node (a `+~` or an identity
    /// split) whose own outlet connections must be >= 1 when fma_replacement runs (FM07); `None` for a cascade add of
    /// a fan-in, which always feeds its inlet.
    Add(MemoKey, Option<usize>),
    /// `__sub~f` inlet 0: hvcc builds `__fms~f` = `(a*b)-c`, value-identical to
    /// pdlang's `fmul`+`fsub` (no rewrite).
    Fms,
    /// Anything else: no replacement.
    None,
}

/// One hvcc connection while [`HvReduce`] replays `HeavyGraph.reduce` on the signal binops.
#[derive(Clone, Debug)]
struct HvConn {
    src: usize,
    dst: usize,
    dst_inlet: InletIdx,
    /// The patch edge that stands for the connection in `InletOrder`: its own edge or, for a connection re-routed
    /// through an identity binop, the identity's own outlet edge to the same destination.
    edge: usize,
    /// The identity binops the connection was re-routed through.
    via: Vec<usize>,
    alive: bool,
}

/// hvcc's C measured in `hvcc_c98.txt`: the connections a `*~` has when `fma_replacement` counts them. hvcc's `reduce` walks the object dict in
/// insertion order (pd2hv's ordinal order, per graph) and, for each signal binop (`*~ +~ -~ /~ max~ min~`):
///
/// * no outlet connection at that moment -> the object is removed with its connections (FM01-FM03), so the binop's feeders
///   lose that outlet. A dead chain keeps every member reduced before its consumer was removed (fb02 fb06 fb07);
/// * an identity (`+~ 0`, `-~ 0`, `*~ 1`, `/~ 1`; a bare `+~` is `+~ 0`) with exactly one left connection -> the object is
///   removed and its feeder's connection is replaced by one copy per outlet connection of the identity (HP52, FM08).
///
/// Everything else keeps its connections: a lib graph such as `snapshot~` (`__sample~f`, FM04, FM05) is kept and scheduled
/// even when its outlet is unconnected (FM06), so a connection into it is a live outlet connection. A connection between two
/// canvases ends in a kept `__outlet` / `__inlet` let, so the removal of the node behind it never takes the connection away
/// (a mul in the parent that feeds a sub-patch's `inlet~` fan-in still fuses into the cascade add, which lives in the parent:
/// s62d_sub_filter). A `*~ 0` (`dropped`) is left to the callers, which refuse a `*~` that feeds one.
struct HvReduce {
    conns: Vec<HvConn>,
}

fn canvas_of_node(n: usize) -> usize {
    n / pdparse::SUB_BASE
}

impl HvReduce {
    fn build(patch: &Patch, io: &InletOrder) -> HvReduce {
        let mut conns: Vec<HvConn> = patch
            .edges
            .iter()
            .enumerate()
            .map(|(i, e)| HvConn {
                src: e.src_node.untyped(),
                dst: e.dst_node.untyped(),
                dst_inlet: e.dst_inlet,
                edge: i,
                via: Vec::new(),
                alive: true,
            })
            .collect();
        let cross = |c: &HvConn| canvas_of_node(c.src) != canvas_of_node(c.dst);
        let mut order: Vec<&pdparse::Node> = patch
            .nodes
            .iter()
            .filter(|n| {
                matches!(
                    n.name.as_str(),
                    "*~" | "+~" | "-~" | "/~" | "max~" | "min~" | "pow~"
                )
            })
            .collect();
        order.sort_by_key(|n| n.index);
        for n in order {
            if io.dropped.contains(&n.index.untyped()) {
                continue;
            }
            let outs: Vec<usize> = (0..conns.len())
                .filter(|&c| conns[c].alive && conns[c].src == n.index.untyped())
                .collect();
            if outs.is_empty() {
                // FM01: no outlet connection when its turn comes -> removed with its connections.
                for c in conns.iter_mut() {
                    if c.alive
                        && c.dst == n.index.untyped()
                        && canvas_of_node(c.src) == canvas_of_node(c.dst)
                    {
                        c.alive = false;
                    }
                }
                continue;
            }
            let identity = match binop_scalar_arg(patch, n) {
                Some(k) => match n.name.as_str() {
                    "+~" | "-~" => k == 0.0,
                    "*~" | "/~" => k == 1.0,
                    _ => false,
                },
                None => false,
            };
            if !identity || io.ident_split.contains(&n.index.untyped()) {
                continue;
            }
            let left: Vec<usize> = (0..conns.len())
                .filter(|&c| {
                    conns[c].alive
                        && conns[c].dst == n.index.untyped()
                        && conns[c].dst_inlet == InletIdx::new(0)
                })
                .collect();
            if left.len() != 1 || cross(&conns[left[0]]) {
                continue;
            }
            // HP52 / FM08: the feeder's connection is replaced by one copy per outlet connection of the identity.
            let c = conns[left[0]].clone();
            conns[left[0]].alive = false;
            for &o in &outs {
                let v = conns[o].clone();
                conns[o].alive = false;
                let mut via = c.via.clone();
                via.push(n.index.untyped());
                via.extend(v.via.iter().copied());
                conns.push(HvConn {
                    src: c.src,
                    dst: v.dst,
                    dst_inlet: v.dst_inlet,
                    edge: v.edge,
                    via,
                    alive: true,
                });
            }
        }
        HvReduce { conns }
    }

    /// The outlet connections `src` has once `reduce` is done.
    fn outs(&self, src: usize) -> Vec<&HvConn> {
        self.conns
            .iter()
            .filter(|c| c.alive && c.src == src)
            .collect()
    }
}

/// [`FmaPlan::apply`]'s memo: per input operand's address, the operand (kept alive) and its rewrite.
type ApplyMemo =
    std::cell::RefCell<std::collections::HashMap<*const Signal, (Rc<Signal>, Rc<Signal>)>>;

impl FmaPlan {
    pub(super) fn build(patch: &Patch, srp: &SendRecvPlan) -> FmaPlan {
        let mut plan = FmaPlan::default();
        // Vanilla Pd has no fma_replacement, no reduce of identity binops and none of the
        // unverified-hvcc-shape errors: `*~` then `+~` round twice. Only hvcc mode replays hvcc here.
        // `+~ 0` / `*~ 1` are exact, so leaving them is output-safe.
        // The split is faster on Cortex-M4 (llvm-mca 3.0 vs 5.0 cycles per pair), so pdlang mode
        // splits too.
        if patch.compat.rules().order_rules() == OrderRules::Pd {
            return plan;
        }
        let io = &srp.inlet_order;
        let sim = HvReduce::build(patch, io);
        let mut nodes: Vec<&pdparse::Node> = patch.nodes.iter().collect();
        nodes.sort_by_key(|n| n.index);
        // An hvcc-mode `tabwrite~` is a sink too (libs/pd/tabwrite~.pd, a graph pd2hv keeps
        // like delwrite~.pd, its `__tabwrite_stoppable~f` writing the table; the p165 probes' fma counts match hvcc's).
        let is_sink = |n: &pdparse::Node| {
            n.name == "dac~"
                || n.name == "delwrite~"
                || n.name == "tabwrite~"
                || sendrecv_class(&n.name) == Some(true)
        };
        for m in &nodes {
            if m.name != "*~" {
                continue;
            }
            let is_mul = match binop_scalar_arg(patch, m) {
                Some(k) => k != 0.0 && k != 1.0 && k != -1.0,
                // No scalar arg: the two-signal form (an arg AND an inlet-1 edge
                // is a hard error in resolve_binop_right before we get here).
                None => m.args.first().and_then(|a| a.as_num()).is_none(),
            };
            if !is_mul {
                continue;
            }
            // The connections hvcc has AFTER its reduce (dead binops removed, identities passed through).
            let outs = sim.outs(m.index.untyped());
            let mut unverified: Option<Diag> = None;
            for c in &outs {
                let d = match patch.node(NodeId::from_untyped(c.dst)) {
                    Some(d) => d,
                    None => continue,
                };
                let dangling = !is_sink(d) && !patch.edges.iter().any(|x| x.src_node == d.index);
                if io.dropped.contains(&d.index.untyped()) {
                    unverified = Some(
                        diag!(
                            "*~ (node {}) feeds `*~ 0` (node {}), which hvcc deletes with its \
                             connections: the resulting fma_replacement is not verified",
                            m.index,
                            d.index
                        )
                        .at_node(m.index, "*~")
                        .code(Code::HvccGraph),
                    );
                } else if Self::fanin_reroute_unproven(patch, io, m, c) {
                    unverified = Some(
                        diag!(
                        "*~ (node {}) reaches a fan-in at {} (node {}) through the identity {} \
                         reduced {} it: hvcc appends the re-routed connection at that moment, and \
                         the order of that sum is not verified",
                        m.index,
                        d.name,
                        d.index,
                        c.via
                            .iter()
                            .map(|v| format!("node {}", v))
                            .collect::<Vec<_>>()
                            .join(" and "),
                        if c.via.len() == 1 { "before" } else { "around" }
                    )
                        .at_node(m.index, "*~")
                        .code(Code::HvccGraph),
                    );
                } else if dangling && d.name != "snapshot~" {
                    // A binop with no outlet is removed (its connection is gone), a `snapshot~` is kept (FM04-FM06).
                    // hvcc's treatment of any other dead object is not verified.
                    unverified = Some(
                        diag!(
                            "*~ (node {}) feeds {} (node {}) which has no outgoing edge: whether hvcc \
                             keeps that dead object before fma_replacement is not verified (only a \
                             `snapshot~` and a binop are)",
                            m.index,
                            d.name,
                            d.index
                        ).at_node(m.index, "*~")
                        .code(Code::HvccGraph),
                    );
                }
            }
            if let Some(msg) = unverified {
                plan.errors.insert(m.index.untyped(), msg);
                continue;
            }
            for c in &outs {
                plan.unwrap.extend(c.via.iter().copied());
            }
            if outs.len() != 1 {
                continue; // fan-out (or no outlet): hvcc does not fuse.
            }
            let c = outs[0];
            let target = Self::target(patch, io, c.edge, &patch.edges[c.edge]);
            if let FmaTarget::Add(key, node) = target {
                // The add needs an outlet connection of its own when fma_replacement runs (FM07, fb10).
                if node.map(|n| !sim.outs(n).is_empty()).unwrap_or(true) {
                    // An add already consumed by a lower-index mul is gone.
                    plan.fused.entry(key).or_insert(m.index.untyped());
                }
            }
        }
        plan
    }

    /// A `*~` connection re-routed through identity binops into a signal fan-in. hvcc appends the new connection to the
    /// destination's list when the identity is reduced (FM09), and again when the `*~` itself is reduced if that comes
    /// later; `InletOrder` models the first only. The one case it covers is a single identity reduced AFTER the `*~`.
    fn fanin_reroute_unproven(
        patch: &Patch,
        io: &InletOrder,
        m: &pdparse::Node,
        c: &HvConn,
    ) -> bool {
        if c.via.is_empty() {
            return false;
        }
        let list = |inlet: InletIdx| Self::signal_edges(patch, io, c.dst, inlet).len();
        let n = list(c.dst_inlet).max(list(IDENT_REST_INLET));
        n > 1 && !(c.via.len() == 1 && c.via[0] > m.index.untyped())
    }

    /// The signal connections into `(dst, inlet)` in hvcc's order (see `InletOrder`): what `cascade_expansion` sums.
    fn signal_edges(patch: &Patch, io: &InletOrder, dst: usize, inlet: InletIdx) -> Vec<usize> {
        io.edges(dst, inlet)
            .iter()
            .copied()
            .filter(|&x| {
                patch
                    .node(patch.edges[x].src_node)
                    .map(pdparse::sig_src_node)
                    .unwrap_or(false)
            })
            .collect()
    }

    /// Classify the destination of the `*~` outlet edge `i` (= `e`).
    fn target(patch: &Patch, io: &InletOrder, i: usize, e: &pdparse::Edge) -> FmaTarget {
        // Which hvcc inlet list holds the edge (a real inlet, or the rest list
        // of an identity split).
        let li = if io.edges(e.dst_node.untyped(), e.dst_inlet).contains(&i) {
            e.dst_inlet
        } else {
            if io
                .edges(e.dst_node.untyped(), IDENT_REST_INLET)
                .contains(&i)
            {
                IDENT_REST_INLET
            } else {
                return FmaTarget::None;
            }
        };
        // Only the SIGNAL connections of the inlet are summed by cascade_expansion (`cc = [c ... if c.is_signal]`, hvcc
        // HeavyGraph.py:655): a `snapshot~` inlet 0 also takes the control bang.
        let list = Self::signal_edges(patch, io, e.dst_node.untyped(), li);
        if list.len() > 1 {
            // A cascade `__add~f`: c0 and c1 share the first add (key j = 1).
            let j = list.iter().position(|x| *x == i).unwrap_or(0).max(1);
            return FmaTarget::Add(fanin_add_key(e.dst_node.untyped(), li, j), None);
        }
        if io.ident_split.contains(&e.dst_node.untyped()) {
            return FmaTarget::Add(node_key(e.dst_node.untyped()), Some(e.dst_node.untyped()));
        }
        let d = match patch.node(e.dst_node) {
            Some(d) => d,
            None => return FmaTarget::None,
        };
        let k = binop_scalar_arg(patch, d);
        match d.name.as_str() {
            "+~" => match k {
                Some(k) if k != 0.0 => {
                    FmaTarget::Add(node_key(d.index.untyped()), Some(d.index.untyped()))
                }
                // An identity `+~ 0`: the connection never lands here, `HvReduce` re-routed it past the node.
                Some(_) => FmaTarget::None,
                None if d.args.is_empty() => {
                    FmaTarget::Add(node_key(d.index.untyped()), Some(d.index.untyped()))
                }
                None => FmaTarget::None,
            },
            "-~" if e.dst_inlet == InletIdx::new(0) => FmaTarget::Fms,
            _ => FmaTarget::None,
        }
    }

    /// Rewrite a resolved tree: every planned `Add(key, Mul(m, a, b), c)` (mul
    /// on either side) becomes `Fma(key, a, b, c)`; a `*~` with an unverified
    /// shape is a hard error.
    /// Remove the identity binops hvcc passes a `*~`'s connection through (`unwrap`): `x + 0`, `x - 0`,
    /// `x * 1`, `x / 1` with a creation-arg scalar become `x`. Anything that is not exactly that shape is left alone.
    fn strip(&self, mut sig: Signal) -> Signal {
        loop {
            sig = match sig {
                Signal::Add(ni, l, BinRight::Scalar(_))
                | Signal::Sub(ni, l, BinRight::Scalar(_))
                | Signal::Mul(ni, l, BinRight::Scalar(_))
                | Signal::Div(ni, l, BinRight::Scalar(_))
                    if ni.as_node().is_some_and(|n| self.unwrap.contains(&n)) =>
                {
                    Rc::unwrap_or_clone(l)
                }
                other => return other,
            };
        }
    }

    /// Rewrite the resolved tree `sig` (see [`FmaPlan::strip`] and the fused adds above). A sub-tree shared by several
    /// consumers is rewritten once and stays shared in the result.
    pub(super) fn apply(&self, sig: Signal) -> Result<Signal, Diag> {
        self.apply_in(sig, &self.memo)
    }

    /// [`FmaPlan::apply`] of a shared operand, memoised by its address: the memo keeps the input alive, so no other
    /// operand can take its address while the rewrite runs.
    fn apply_rc(&self, s: Rc<Signal>, memo: &ApplyMemo) -> Result<Rc<Signal>, Diag> {
        let p = Rc::as_ptr(&s);
        if let Some((_, r)) = memo.borrow().get(&p) {
            return Ok(r.clone());
        }
        let r = Rc::new(self.apply_in((*s).clone(), memo)?);
        memo.borrow_mut().insert(p, (s, r.clone()));
        Ok(r)
    }

    fn apply_br(&self, r: BinRight, memo: &ApplyMemo) -> Result<BinRight, Diag> {
        Ok(match r {
            BinRight::Scalar(k) => BinRight::Scalar(k),
            BinRight::Signal(s) => BinRight::Signal(self.apply_rc(s, memo)?),
        })
    }

    fn apply_in(&self, sig: Signal, memo: &ApplyMemo) -> Result<Signal, Diag> {
        let sig = self.strip(sig);
        let bx = |s: Rc<Signal>| self.apply_rc(s, memo);
        let br = |r: BinRight| self.apply_br(r, memo);
        Ok(match sig {
            Signal::Mul(ni, l, r) => {
                if let Some(msg) = ni.as_node().and_then(|n| self.errors.get(&n)) {
                    return Err(msg.clone());
                }
                Signal::Mul(ni, bx(l)?, br(r)?)
            }
            Signal::Add(key, l, r) => match self.fused.get(&key) {
                None => Signal::Add(key, bx(l)?, br(r)?),
                Some(&m) => {
                    // The `*~` may reach the add through identity binops hvcc removed: look through them.
                    let l = self.strip(Rc::unwrap_or_clone(l));
                    let r = match r {
                        BinRight::Signal(rs) => {
                            BinRight::Signal(Rc::new(self.strip(Rc::unwrap_or_clone(rs))))
                        }
                        scalar => scalar,
                    };
                    let (a, b, c) =
                        match (l, r) {
                            (Signal::Mul(mi, a, b), c) if mi == node_key(m) => (a, b, c),
                            (l, BinRight::Signal(rs)) => match Rc::unwrap_or_clone(rs) {
                                Signal::Mul(mi, a, b) if mi == node_key(m) => {
                                    (a, b, BinRight::Signal(Rc::new(l)))
                                }
                                _ => {
                                    return Err(diag!(
                                    "internal: fma plan fuses *~ (node {}) into add {} but the \
                                     tree does not have it as an operand",
                                    m, key
                                ))
                                }
                            },
                            _ => {
                                return Err(diag!(
                                "internal: fma plan fuses *~ (node {}) into add {} but the tree \
                                 does not have it as an operand",
                                m, key
                            ))
                            }
                        };
                    Signal::Fma(key, bx(a)?, br(b)?, br(c)?)
                }
            },
            Signal::Fma(key, a, b, c) => Signal::Fma(key, bx(a)?, br(b)?, br(c)?),
            Signal::PdClip(ni, x, lo, hi, nm) => Signal::PdClip(ni, bx(x)?, br(lo)?, br(hi)?, nm),
            Signal::Sub(ni, l, r) => Signal::Sub(ni, bx(l)?, br(r)?),
            Signal::Div(ni, l, r) => Signal::Div(ni, bx(l)?, br(r)?),
            Signal::Max(ni, l, r) => Signal::Max(ni, bx(l)?, br(r)?),
            Signal::Min(ni, l, r) => Signal::Min(ni, bx(l)?, br(r)?),
            Signal::PdMax(ni, l, r, nm, cell) => Signal::PdMax(ni, bx(l)?, br(r)?, nm, cell),
            Signal::PdMin(ni, l, r, nm, cell) => Signal::PdMin(ni, bx(l)?, br(r)?, nm, cell),
            Signal::Pow(ni, l, r) => Signal::Pow(ni, bx(l)?, br(r)?),
            Signal::LogBin(ni, l, r, class) => Signal::LogBin(ni, bx(l)?, br(r)?, class),
            Signal::PdPow(ni, l, r) => Signal::PdPow(ni, bx(l)?, br(r)?),
            Signal::Cmp(ni, op, l, r) => Signal::Cmp(ni, op, bx(l)?, br(r)?),
            Signal::BitNot(ni, s) => Signal::BitNot(ni, bx(s)?),
            Signal::Atan2(ni, l, r) => Signal::Atan2(ni, bx(l)?, bx(r)?),
            Signal::Floor(ni, s) => Signal::Floor(ni, bx(s)?),
            Signal::Unary(ni, op, s) => Signal::Unary(ni, op, bx(s)?),
            Signal::SqrtPos(ni, s) => Signal::SqrtPos(ni, bx(s)?),
            Signal::RSqrtRaw(ni, s) => Signal::RSqrtRaw(ni, bx(s)?),
            Signal::RSqrtPos(ni, s) => Signal::RSqrtPos(ni, bx(s)?),
            Signal::RSqrtPd(ni, s) => Signal::RSqrtPd(ni, bx(s)?),
            Signal::RPoleSig(ni, k, x, a) => {
                Signal::RPoleSig(ni, k, bx(x)?, a.map(bx).transpose()?)
            }
            Signal::RZeroSig(ni, k, x, a, rev) => {
                Signal::RZeroSig(ni, k, bx(x)?, a.map(bx).transpose()?, rev)
            }
            Signal::RPole(ni, k, s) => Signal::RPole(ni, k, bx(s)?),
            Signal::RZero(ni, k, s) => Signal::RZero(ni, k, bx(s)?),
            Signal::HipGain(ni, k, s) => Signal::HipGain(ni, k, bx(s)?),
            Signal::Biquad(ni, k, s) => Signal::Biquad(ni, k, bx(s)?),
            Signal::VdRead(ni, k, s) => Signal::VdRead(ni, k, bx(s)?),
            Signal::PhasorSig(ni, k, s) => Signal::PhasorSig(ni, k, bx(s)?),
            Signal::OscSig(ni, k, s) => Signal::OscSig(ni, k, bx(s)?),
            Signal::Samphold(ni, k, x, c) => Signal::Samphold(ni, k, bx(x)?, bx(c)?),
            Signal::CFilt(key, ni, k, kind, outlet, ins) => Signal::CFilt(
                key,
                ni,
                k,
                kind,
                outlet,
                ins.into_iter()
                    .map(|s| s.map(|s| self.apply_in(s, memo)).transpose())
                    .collect::<Result<Vec<_>, Diag>>()?,
            ),
            Signal::Expr(key, e, ins, sem) => Signal::Expr(
                key,
                e,
                ins.into_iter()
                    .map(|s| self.apply_in(s, memo))
                    .collect::<Result<Vec<_>, Diag>>()?,
                sem,
            ),
            Signal::Fexpr(key, ni, k, outlet, b, ins) => Signal::Fexpr(
                key,
                ni,
                k,
                outlet,
                b,
                ins.into_iter()
                    .map(|s| self.apply_in(s, memo))
                    .collect::<Result<Vec<_>, Diag>>()?,
            ),
            Signal::TabRead(ni, t, x, o) => Signal::TabRead(ni, t, bx(x)?, o.map(bx).transpose()?),
            Signal::TabOsc(ni, s, t, f) => Signal::TabOsc(ni, s, t, bx(f)?),
            Signal::TabRecv(ni, t, TabFeed::Direct(s), cap) => {
                Signal::TabRecv(ni, t, TabFeed::Direct(bx(s)?), cap)
            }
            Signal::Gate(key, g) => {
                let g = *g;
                Signal::Gate(
                    key,
                    Box::new(GateSpec {
                        canvas: g.canvas,
                        flag: self.apply_in(g.flag, memo)?,
                        exits: g
                            .exits
                            .into_iter()
                            .map(|(k, s)| Ok((k, self.apply_in(s, memo)?)))
                            .collect::<Result<_, Diag>>()?,
                        inputs: g
                            .inputs
                            .into_iter()
                            .map(|s| self.apply_in(s, memo))
                            .collect::<Result<_, Diag>>()?,
                    }),
                )
            }
            leaf @ (Signal::Osc(..)
            | Signal::Sig(..)
            | Signal::Phasor(..)
            | Signal::Noise(..)
            | Signal::VarRead(..)
            | Signal::UnitOut(..)
            | Signal::DelRead(..)
            | Signal::Adc(..)
            | Signal::TabPlay(..)
            | Signal::TabRecv(..)
            | Signal::VcfCoef(..)
            | Signal::Ctl(..)) => leaf,
        })
    }
}
