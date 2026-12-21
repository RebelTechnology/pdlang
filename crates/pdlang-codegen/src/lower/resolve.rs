//! Resolving a signal edge to the value it carries (`resolve_edge` and friends).

use super::signal::{adc_channels_mode, TabFeed};
use super::{
    adc_out_key, arg_f32, biquad_args_mode, bp_args_mode, catch_elem_key, cfilt_out1_key,
    clip_inner_key, cos_expansion, cyclone_binop, cyclone_unop, fanin_add_key, hip_inner_key,
    hv_tab_key, is_cyclone_bitnot, is_cyclone_trig2, log2_family_checks, node_key,
    osc_signal_driven, pd_coef_key, pd_slop_key, q_lop_driven, q_phase_driven, q_vcf_driven,
    resolve_binop_right, resolve_hv_sym_filter, unop_abs_key, unop_inlet_check, vcf_inner_key,
    wrap_inner_key, zero_inlet_key, BinRight, FilterKind, LogClass, Patch, PhasorMode, ReadKind,
    SendRecvPlan, Signal, UnOp, IDENT_REST_INLET,
};
use super::{pdparse, sigexpr, tabsig};
use pdlang_front::compat::{
    ClassModel, ExprDialect, FasterKernel, GraphRules, HostRules, Kernels, OrderRules, RefusalText,
    SignalInletRule,
};
use pdlang_front::diag;
use pdlang_front::diag::{Code, Diag};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;
use std::rc::Rc;

/// The signal a pd-mode `tabsend~` `sender` stores each sample: its connected signal input, or Pd's zero scalar signal
/// (the main signal inlet's float, 0, which a float message cannot change: such a message is refused) when nothing is
/// connected.
pub(super) fn resolve_tabsend_input(
    patch: &Patch,
    sender: &pdparse::Node,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Signal, Diag> {
    if patch.edges.iter().any(|e| e.dst_node == sender.index) {
        resolve_signal(
            patch,
            sender.index.untyped(),
            InletIdx::new(0),
            oscs_order,
            lops_order,
            noises_order,
            srp,
        )
    } else {
        Ok(Signal::Sig(zero_inlet_key(sender.index.untyped()), 0.0))
    }
}

/// Resolve the `Signal` feeding `(dst_node, dst_inlet)` by walking the parsed
/// edges back to the driving node. Each `osc~` encountered is interned into
/// `oscs_order` (node index, freq) in first-encounter order so the entry-block
/// pre-pass can allocate one phase slot per oscillator in that order. Honesty
/// discipline: every unresolved/surprising endpoint is a hard error, never
/// a silent default — scoped to the proven objects (osc~/sig~/*~/+~/-~//~/dac~).
///
/// The input of a signal writer inside a `switch~` canvas (`switch::switched_sink`: a `tabsend~`, `s~` or `throw~`) is
/// what the writer stores, so it is that canvas's gate ([`Signal::Gate`] keyed by the writer): the input while the
/// canvas is on, and while it is off what Pd's skipped perform leaves (`lower::switch`); a `delwrite~`'s is a gate
/// holding only its own exit (`switch::delwrite_gate`).
pub(super) fn resolve_signal(
    patch: &Patch,
    dst_node: usize,
    dst_inlet: InletIdx,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Signal, Diag> {
    if dst_inlet == InletIdx::new(0) {
        // A `delwrite~` in a switched canvas stores its own gate's exit (`switch::SWITCH_DELWRITES`).
        if let Some(g) = super::switch::delwrite_gate(
            patch,
            dst_node,
            oscs_order,
            lops_order,
            noises_order,
            srp,
        )? {
            return Ok(g);
        }
        if let Some((c, flag)) = super::switch::switched_sink(patch, dst_node) {
            let spec = super::switch::gate_spec(
                patch,
                c,
                flag,
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )?;
            return Ok(Signal::Gate(node_key(dst_node), Box::new(spec)));
        }
        // The bus ring of a `catch~` in a switched canvas stores its gate's bus exit: 0 once the canvas has read it,
        // else the bus with this sample's throws added.
        if let Some((c, flag)) = super::switch::switched_catch(patch, dst_node) {
            let spec = super::switch::gate_spec(
                patch,
                c,
                flag,
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )?;
            return Ok(Signal::Gate(
                catch_elem_key(dst_node, super::switch::CATCH_BUS_EXIT),
                Box::new(spec),
            ));
        }
    }
    resolve_signal_raw(
        patch,
        dst_node,
        dst_inlet,
        oscs_order,
        lops_order,
        noises_order,
        srp,
    )
}

/// [`resolve_signal`] without its `switch~` writer case: the signal wired into `(dst_node, dst_inlet)` (the gate's own
/// exit for such a writer).
pub(super) fn resolve_signal_raw(
    patch: &Patch,
    dst_node: usize,
    dst_inlet: InletIdx,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Signal, Diag> {
    resolve_fanin(
        patch,
        dst_node,
        dst_inlet,
        dst_inlet,
        oscs_order,
        lops_order,
        noises_order,
        srp,
    )
}

/// Signal-inlet FAN-IN: every signal connection into
/// `(dst_node, list_inlet)` (a real inlet, or `IDENT_REST_INLET`), summed as
/// hvcc's `cascade_expansion` left fold of `__add~f` in hvcc's order
/// (`InletOrder`): `((c0 + c1) + c2) + ..`, each add a plain `fadd` (0 fast-math) with a synthetic memo key. A single connection takes the
/// single-connection path unchanged (byte-identical IR). `dst_inlet` is the inlet
/// named in errors.
#[allow(clippy::too_many_arguments)]
fn resolve_fanin(
    patch: &Patch,
    dst_node: usize,
    list_inlet: InletIdx,
    dst_inlet: InletIdx,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Signal, Diag> {
    let order = srp.inlet_order.edges(dst_node, list_inlet).to_vec();
    let mut order = pd_fanin_order(patch, srp, order);
    // A pd-mode biquad~'s left inlet also takes its coefficient lists (the run-time queue's
    // cells); only its signal connections are the input.
    // So does an hvcc-mode tabwrite~'s (its `inlet~ -~>` passes the messages to the
    // abstraction's control part, the queue's).
    // So does an hvcc-mode biquad~'s, for the symbol-only coefficient messages the control
    // layer drops (`control::hv_biquad_drops_ctl_msg`; hilbert~'s `[msg clear]`): hvcc's receivers act only on a
    // float, so the message leaves the creation-arg coefficients unchanged. A float / list message is refused earlier,
    // so only a dropped message edge survives to be retained out here.
    if patch
        .node(NodeId::from_untyped(dst_node))
        .map(|n| {
            n.kind == pdparse::NodeKind::Object && (n.name == "biquad~" || n.name == "tabwrite~")
        })
        .unwrap_or(false)
    {
        order.retain(|&i| {
            patch
                .node(patch.edges[i].src_node)
                .map(|s| s.kind == pdparse::NodeKind::Object && s.name.ends_with('~'))
                .unwrap_or(true)
        });
    }
    // A C external unit also takes messages into its signal inlet, the calls of its methods (the run-time queue's
    // `ExtCall`: `avg~`'s `bang`, `bob~`'s `clear`): only its signal connections are the input.
    if patch.compat.rules().class_model() == ClassModel::Pd
        && patch.node(NodeId::from_untyped(dst_node)).is_some_and(|n| {
            n.kind == pdparse::NodeKind::Object
                && pdlang_control::control::ext_class(&n.name)
                    .is_some_and(pdlang_control::control::ExtClass::is_unit)
        })
    {
        order.retain(|&i| {
            patch
                .node(patch.edges[i].src_node)
                .is_none_or(pdparse::sig_src_node)
        });
    }
    // A pd-mode signal-frequency `phasor~` whose phase the run-time queue sets (`control::q_phasor_phase_target`) also
    // takes message boxes into its frequency inlet (a float there is Pd's unused scalar, an `ft1` the phase): only its
    // signal connections are the frequency.
    if patch.compat.rules().signal_inlet_rule() == SignalInletRule::Pd
        && list_inlet == InletIdx::new(0)
        && q_phase_driven(srp, dst_node)
        && patch
            .node(NodeId::from_untyped(dst_node))
            .is_some_and(|n| n.kind == pdparse::NodeKind::Object && n.name == "phasor~")
    {
        order.retain(|&i| {
            patch
                .node(patch.edges[i].src_node)
                .is_none_or(pdparse::sig_src_node)
        });
    }
    // A pd-mode `tabread~` / `tabread4~` re-targeted by a constant `set` (a message box wired to
    // its inlet 0, `pd_sigset_box`; the run-time queue's) takes only its signal connections as the index.
    if patch.compat.rules().kernels() == Kernels::Pd
        && patch
            .node(NodeId::from_untyped(dst_node))
            .map(|n| {
                n.kind == pdparse::NodeKind::Object
                    && matches!(n.name.as_str(), "tabread~" | "tabread4~")
            })
            .unwrap_or(false)
    {
        order.retain(|&i| {
            patch
                .node(patch.edges[i].src_node)
                .map(|s| !pdlang_control::control::pd_sigset_box(patch, s))
                .unwrap_or(true)
        });
    }
    fold_fanin(
        patch,
        &order,
        dst_node,
        list_inlet,
        dst_inlet,
        oscs_order,
        lops_order,
        noises_order,
        srp,
    )
}

/// The hvcc-mode classes whose signal inlet 0 with no connection at all pdlang builds as hvcc's C runs it. hvcc's
/// abstraction (libs/pd/hip~.pd, lop~.pd) takes that inlet through an `inlet~`, and hv2ir gives a graph inlet with no
/// connection its zero buffer (HeavyGraph.py: an inlet with no connections "already contains the zero buffer"); a
/// one-pole filter of a zero input from a zero state outputs zeros, whatever its cutoff.
pub(super) const HV_ZERO_INLET_CLASSES: &[&str] = &["hip~", "lop~"];

/// Whether `(dst_node, dst_inlet)` is the signal inlet 0, with no connection at all (no message either), of a class of
/// [`HV_ZERO_INLET_CLASSES`].
fn hv_zero_inlet(patch: &Patch, dst_node: usize, dst_inlet: InletIdx) -> bool {
    dst_inlet == InletIdx::new(0)
        && patch.node(NodeId::from_untyped(dst_node)).is_some_and(|n| {
            n.kind == pdparse::NodeKind::Object && HV_ZERO_INLET_CLASSES.contains(&n.name.as_str())
        })
        && !patch
            .edges
            .iter()
            .any(|e| e.dst_node == NodeId::from_untyped(dst_node) && e.dst_inlet == dst_inlet)
}

/// hvcc mode: whether `dst` is an `s~` whose name's every `s~` takes signal only from `*~`s hvcc deletes (k 0, nothing
/// on the right inlet), and whose every `r~` feeds only `dac~`s, or the left inlet of `*~`s that feed only `dac~`s.
/// hv2ir deletes those `*~`s with their connections, so no `s~` of the name has a signal connection and
/// `remap_send_receive` skips the name (HeavyGraph.py: "there are no signals going into this send"); each `r~` is then
/// removed with its connections, and what it fed reads hvcc's zero buffer: a `dac~` adds nothing, and a `*~` of a zero
/// input outputs zeros (or is deleted in turn, adding nothing to its `dac~`). Reading the send as +0 gives those
/// values; any other consumer of the `r~` (an `osc~` whose frequency inlet loses its wire, a nonlinear class, a chain
/// past the `*~`) is not modelled and keeps the refusal.
fn hv_dead_send(patch: &Patch, dst: usize, srp: &SendRecvPlan) -> bool {
    let named = |class: &str, name: &str| {
        patch
            .nodes
            .iter()
            .filter(|n| {
                n.kind == pdparse::NodeKind::Object
                    && n.name == class
                    && matches!(n.args.as_slice(), [pdparse::Arg::Sym(s)] if s == name)
            })
            .map(|n| n.index)
            .collect::<Vec<_>>()
    };
    let Some(d) = patch.node(NodeId::from_untyped(dst)) else {
        return false;
    };
    let name = match (
        d.kind == pdparse::NodeKind::Object && d.name == "s~",
        d.args.as_slice(),
    ) {
        (true, [pdparse::Arg::Sym(s)]) if !s.contains('$') => s.clone(),
        _ => return false,
    };
    let into_dacs = |n: usize| {
        patch
            .edges
            .iter()
            .filter(|e| e.src_node == NodeId::from_untyped(n))
            .all(|e| patch.node(e.dst_node).is_some_and(|d| d.name == "dac~"))
    };
    let sends_dead = named("s~", &name).iter().all(|&s| {
        patch
            .edges
            .iter()
            .filter(|e| e.dst_node == s)
            .all(|e| srp.inlet_order.dropped.contains(&e.src_node.untyped()))
    });
    let reads_ok = named("r~", &name).iter().all(|&r| {
        patch.edges.iter().filter(|e| e.src_node == r).all(|e| {
            patch.node(e.dst_node).is_some_and(|c| {
                c.kind == pdparse::NodeKind::Object
                    && (c.name == "dac~"
                        || (c.name == "*~"
                            && e.dst_inlet == InletIdx::new(0)
                            && into_dacs(c.index.untyped())))
            })
        })
    });
    sends_dead && reads_ok
}

/// The left fold `((c0 + c1) + c2) + ..` of the edges `order` into `(dst_node, list_inlet)` (`resolve_fanin`'s body).
#[allow(clippy::too_many_arguments)]
fn fold_fanin(
    patch: &Patch,
    order: &[usize],
    dst_node: usize,
    list_inlet: InletIdx,
    dst_inlet: InletIdx,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Signal, Diag> {
    if order.is_empty() {
        // Pd's signal inlet with no connection reads zeros (a zero vector, or a main signal inlet's scalar, 0 while
        // no float arrives): in the pd modes an inlet with no edge at all is the constant 0. An inlet fed only by
        // messages (a main signal inlet's floats: its scalar changes) stays refused here, for the run-time queue's
        // cells; a block unit's inlet with no signal reads 0 whatever else feeds it, keyed by its own node. Every other
        // class's 0 is keyed by `zero_inlet_key` (one key per node: every unconnected inlet's value is the same 0).
        // hvcc mode reads it as hvcc does only for the classes of [`HV_ZERO_INLET_CLASSES`]; it refuses the others.
        if patch.compat.rules().signal_inlet_rule() == SignalInletRule::Hvcc
            && hv_zero_inlet(patch, dst_node, dst_inlet)
        {
            return Ok(Signal::Sig(zero_inlet_key(dst_node), 0.0));
        }
        if patch.compat.rules().class_model() == ClassModel::Pd {
            let is_unit = patch
                .node(NodeId::from_untyped(dst_node))
                .is_some_and(|n| super::unit::unit_class(patch, &n.name).is_some());
            if is_unit {
                return Ok(Signal::Sig(node_key(dst_node), 0.0));
            }
            if !patch
                .edges
                .iter()
                .any(|e| e.dst_node == NodeId::from_untyped(dst_node) && e.dst_inlet == dst_inlet)
            {
                return Ok(Signal::Sig(zero_inlet_key(dst_node), 0.0));
            }
        }
        return Err(diag!(
            "no connection into node {} inlet {}",
            dst_node,
            dst_inlet
        ));
    }
    // hvcc mode only: in the pd modes such a source is Pd's `x * 0` (`resolve_edge`).
    if order.len() > 1 && patch.compat.rules().order_rules() == OrderRules::Hvcc {
        for &i in order {
            let s = patch.edges[i].src_node;
            if srp.inlet_order.dropped.contains(&s.untyped()) {
                return Err(diag!(
                    "node {} inlet {} has {} signal connections and one comes from `*~ 0` (node \
                     {}), which hvcc deletes with its connections: that fan-in is not verified",
                    dst_node,
                    dst_inlet,
                    order.len(),
                    s
                )
                .code(Code::HvccGraph));
            }
        }
    }
    let mut acc = resolve_edge(
        patch,
        &patch.edges[order[0]],
        dst_node,
        dst_inlet,
        oscs_order,
        lops_order,
        noises_order,
        srp,
    )?;
    for (j, &i) in order.iter().enumerate().skip(1) {
        let next = resolve_edge(
            patch,
            &patch.edges[i],
            dst_node,
            dst_inlet,
            oscs_order,
            lops_order,
            noises_order,
            srp,
        )?;
        acc = Signal::Add(
            fanin_add_key(dst_node, list_inlet, j),
            Rc::new(acc),
            BinRight::Signal(Rc::new(next)),
        );
    }
    Ok(acc)
}

/// Under `-fcompat=libpd` / `pdlang`, Pd adds each connection into a fanned-in inlet when its DSP sort walks that
/// connection (d_ugen.c `ugen_doit`: the first sets the inlet's signal, each later one is `dsp_add_plus`ed onto it),
/// so the sum is the left fold in the walk order (`SendRecvPlan::pd_walk`, from `delay::pd_dsp_walk`). A source's
/// outlet-0 connections are walked, with everything they schedule, before its outlet-1 connection: the walk, not
/// the sources' chain positions, is the order. `order` is returned unchanged in hvcc mode, for one edge, and when
/// a source has no chain position (the model gives no order).
pub(super) fn pd_fanin_order(patch: &Patch, srp: &SendRecvPlan, order: Vec<usize>) -> Vec<usize> {
    if order.len() < 2 {
        return order;
    }
    pd_fanin_sorted(patch, srp, &order).unwrap_or(order)
}

/// `edges` sorted by Pd's walk order, or `None` (hvcc mode, or a source with no chain position). An edge the walk
/// does not list (none is known) keeps the sources' chain order `(chain position, outlet)` for the whole fan-in.
fn pd_fanin_sorted(patch: &Patch, srp: &SendRecvPlan, edges: &[usize]) -> Option<Vec<usize>> {
    let pos = srp.pd_pos.as_ref()?;
    if let Some(walk) = srp.pd_walk.as_ref() {
        if let Some(mut keyed) = edges
            .iter()
            .map(|&i| walk.get(&i).map(|&w| (w, i)))
            .collect::<Option<Vec<(usize, usize)>>>()
        {
            keyed.sort_unstable();
            return Some(keyed.into_iter().map(|k| k.1).collect());
        }
    }
    let mut keyed: Vec<((usize, usize), usize)> = Vec::with_capacity(edges.len());
    for &i in edges {
        let e = &patch.edges[i];
        keyed.push(((*pos.get(&e.src_node.untyped())?, e.src_outlet.index()), i));
    }
    keyed.sort_by_key(|k| k.0);
    Some(keyed.into_iter().map(|k| k.1).collect())
}

/// hvcc's identity-binop fan-in (HLangBinop.py:100-125): `+~ 0`,
/// `-~ 0`, `*~ 1` or `/~ 1` with >1 left connections is ONE `__add~f` with the
/// first connection on inlet 0 and the rest (cascade-summed) on inlet 1: the
/// node's value is `c0 + fold(rest)` — no `+ 0` / `* 1` op, and a `-~ 0` sums.
#[allow(clippy::too_many_arguments)]
fn resolve_ident_split(
    patch: &Patch,
    src: &pdparse::Node,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Signal, Diag> {
    // pd modes: vanilla Pd has no identity-binop split; the left inlet is one fan-in summed in
    // chain order, and `+ 0` / `- 0` / `* 1` / `/ 1` leave it unchanged.
    let mut all = srp
        .inlet_order
        .edges(src.index.untyped(), InletIdx::new(0))
        .to_vec();
    all.extend_from_slice(srp.inlet_order.edges(src.index.untyped(), IDENT_REST_INLET));
    if let Some(sorted) = pd_fanin_sorted(patch, srp, &all) {
        return fold_fanin(
            patch,
            &sorted,
            src.index.untyped(),
            InletIdx::new(0),
            InletIdx::new(0),
            oscs_order,
            lops_order,
            noises_order,
            srp,
        );
    }
    let c0 = resolve_fanin(
        patch,
        src.index.untyped(),
        InletIdx::new(0),
        InletIdx::new(0),
        oscs_order,
        lops_order,
        noises_order,
        srp,
    )?;
    let rest = resolve_fanin(
        patch,
        src.index.untyped(),
        IDENT_REST_INLET,
        InletIdx::new(0),
        oscs_order,
        lops_order,
        noises_order,
        srp,
    )?;
    Ok(Signal::Add(
        node_key(src.index.untyped()),
        Rc::new(c0),
        BinRight::Signal(Rc::new(rest)),
    ))
}

/// Resolve the `Signal` carried by ONE parsed edge `edge` into
/// `(dst_node, dst_inlet)` (the per-connection body of `resolve_signal`).
#[allow(clippy::too_many_arguments)]
pub(super) fn resolve_edge(
    patch: &Patch,
    edge: &pdparse::Edge,
    dst_node: usize,
    dst_inlet: InletIdx,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Signal, Diag> {
    let src = patch
        .node(edge.src_node)
        .ok_or_else(|| format!("edge src node {} not found", edge.src_node))?;
    if srp.inlet_order.ident_split.contains(&src.index.untyped()) {
        return resolve_ident_split(patch, src, oscs_order, lops_order, noises_order, srp);
    }
    // A `*~` whose k is 0 with nothing on its right inlet (`*~ 0`, `*~`, `*~ foo`)
    // is REMOVED by hv2ir together with its connections: its destination loses the connection. Into a `dac~` that is
    // silence; into the RIGHT inlet of `+~` `-~` `/~` `max~` `min~` `pow~` it leaves a right inlet with no connection, i.e.
    // `<op> 0` (`max~` / `-~` / `+~` with a `+0` operand, `/~` guarded to 0, `pow~` x ^ +0 = 1: hvcc's C has
    // `__hv_zero_f` as the exponent). Into a LEFT inlet it removes the destination in turn,
    // into anything else the effect is not modelled: refused, never a wrong output (`x * 0` there would give
    // 0 * inf = NaN and `+~ 3` = 3 where hvcc outputs 0). The value is +0 whatever the removed node's input is.
    // libpd / pdlang mode: vanilla Pd keeps the box, and its unconnected right inlet reads 0 (d_arithmetic.c `times_new`),
    // so the output is `x * 0` (-0 for a negative x, NaN for a non-finite one). The single connection into a `dac~` or a
    // right inlet above keeps hvcc's +0 (every static probe's `[*~ 0]` carrier is that shape): the same value for every
    // finite x up to the sign of a zero (docs/DESIGN-compat.md "A `*~` whose k is 0"). Every other consumer, and a fan-in,
    // falls through to the product below.
    if srp.inlet_order.dropped.contains(&src.index.untyped()) {
        let dst = patch.node(NodeId::from_untyped(dst_node));
        let ok = dst
            .map(|d| {
                d.name == "dac~"
                    || (dst_inlet == InletIdx::new(1)
                        && matches!(
                            d.name.as_str(),
                            "+~" | "-~" | "/~" | "max~" | "min~" | "pow~"
                        ))
            })
            .unwrap_or(false);
        let pd_product = patch.compat.rules().order_rules() == OrderRules::Pd
            && !(ok && srp.inlet_order.edges(dst_node, dst_inlet).len() == 1);
        if !pd_product {
            if !ok
                && !(patch.compat.rules().graph_rules() == GraphRules::Hvcc
                    && hv_dead_send(patch, dst_node, srp))
            {
                return Err(diag!(
                    "`*~` (node {}) is deleted by hvcc with its connections (its k is 0 and nothing is connected to its \
                     right inlet): the effect on node {} inlet {} ({}) is not modelled",
                    src.index,
                    dst_node,
                    dst_inlet,
                    dst.map(|d| d.name.as_str()).unwrap_or("?")
                ).at_node(src.index, "*~")
                .code(Code::HvccGraph));
            }
            return Ok(Signal::Sig(zero_inlet_key(src.index.untyped()), 0.0));
        }
    }
    // Every consumer of one outlet reads the same value: resolve it once (`SendRecvPlan::resolved`). Only the checks
    // above and the refusals below name the consumer, and a refusal is never memoised.
    let at = (src.index.untyped(), edge.src_outlet);
    if let Some(s) = srp.resolved.0.borrow().get(&at) {
        return Ok(s.clone());
    }
    let _depth = SignalDepth::enter(src)?;
    let s = resolve_edge_class(
        patch,
        edge,
        src,
        dst_node,
        dst_inlet,
        oscs_order,
        lops_order,
        noises_order,
        srp,
    )?;
    srp.resolved.0.borrow_mut().insert(at, s.clone());
    Ok(s)
}

/// The deepest signal chain the resolver follows: a source resolved through more than this many nested
/// [`resolve_edge`] calls (each an object's input resolved before the object, so a chain of `*~` boxes is one call
/// per box) is refused. The resolver, and the code that emits and drops the [`Signal`] tree it builds, recurse once
/// per level, so the limit bounds the stack a compile needs (docs/DESIGN-parser.md "Depth limits").
pub(super) const MAX_SIGNAL_DEPTH: usize = 2048;

thread_local! {
    /// The [`resolve_edge`] calls in progress on this thread (their source is being resolved).
    static SIGNAL_DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// One level of [`SIGNAL_DEPTH`], released when dropped.
struct SignalDepth;

impl SignalDepth {
    /// Enter the resolution of `src`'s output, or refuse it when it would be the `MAX_SIGNAL_DEPTH + 1`-th level.
    fn enter(src: &pdparse::Node) -> Result<SignalDepth, Diag> {
        let d = SIGNAL_DEPTH.with(|c| c.get());
        if d >= MAX_SIGNAL_DEPTH {
            return Err(Self::refusal(src));
        }
        SIGNAL_DEPTH.with(|c| c.set(d + 1));
        Ok(SignalDepth)
    }

    #[cold]
    #[inline(never)]
    fn refusal(src: &pdparse::Node) -> Diag {
        diag!(
            "`{}` (node {}): the signal chain through it is more than {} objects deep, pdlang's limit \
             (MAX_SIGNAL_DEPTH)",
            src.name, src.index, MAX_SIGNAL_DEPTH
        ).at_node(src.index, &src.name)
    }
}

impl Drop for SignalDepth {
    fn drop(&mut self) {
        SIGNAL_DEPTH.with(|c| c.set(c.get() - 1));
    }
}

/// [`resolve_edge`]'s value of `edge` (from `src`) by the source's class.
#[allow(clippy::too_many_arguments)]
fn resolve_edge_class(
    patch: &Patch,
    edge: &pdparse::Edge,
    src: &pdparse::Node,
    dst_node: usize,
    dst_inlet: InletIdx,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Signal, Diag> {
    // The class is matched once, here, in the walk's arm order with every guard; each
    // family function below holds its arms' bodies unchanged (docs/ARCHITECTURE.md section 1.3 lists the families).
    match src.name.as_str() {
        // A pd-mode `vline~` the run-time queue drives: its perform runs on its queue cells each sample
        // (`emit_block_loop`, eval/vline.rs), seeded into the memo as a queue `line~` is.
        "vline~"
            if srp
                .ctl
                .as_ref()
                .and_then(|c| c.queue.as_ref())
                .is_some_and(|q| q.vline_cells.iter().any(|(n, _, _)| *n == src.index.untyped())) =>
        {
            if edge.src_outlet != OutletIdx::new(0) {
                return Err(diag!(
                    "vline~ (node {}) has no outlet {}",
                    src.index, edge.src_outlet
                ).at_node(src.index, "vline~").code(Code::HvccPort));
            }
            Ok(Signal::Ctl(node_key(src.index.untyped())))
        }
        "osc~" | "phasor~" | "line~" => resolve_source(
            patch,
            edge,
            src,
            oscs_order,
            lops_order,
            noises_order,
            srp,
        ),
        "adc~" if srp.adc_ok => resolve_source(
            patch,
            edge,
            src,
            oscs_order,
            lops_order,
            noises_order,
            srp,
        ),
        "sig~" => resolve_source(
            patch,
            edge,
            src,
            oscs_order,
            lops_order,
            noises_order,
            srp,
        ),
        "*~" | "+~" | "-~" | "/~" | "max~" | "min~" => {
            resolve_binop(patch, src, oscs_order, lops_order, noises_order, srp)
        }
        // hvcc's expr~ (sigexpr.rs); refused in the pd modes.
        "expr~" => sigexpr::resolve_sig_expr(
            patch,
            src,
            edge.src_outlet,
            oscs_order,
            lops_order,
            noises_order,
            srp,
        ),
        // Vanilla Pd's fexpr~ in libpd / pdlang mode (sigexpr.rs); hvcc mode keeps
        // the class refused (hvcc has no fexpr~).
        "fexpr~" if patch.compat.rules().expr_dialect() == ExprDialect::PdVexp => sigexpr::resolve_pd_fexpr(
            patch,
            src,
            edge.src_outlet,
            oscs_order,
            lops_order,
            noises_order,
            srp,
        ),
        // libpd / pdlang mode only: hvcc mode keeps the walk's unknown-class refusal below. `tabplay~` is Pd's in
        // hvcc mode too.
        "tabread~" | "tabread4~" | "tabosc4~" | "tabplay~" | "tabreceive~"
            if patch.compat.rules().class_model() == ClassModel::Pd || src.name == "tabplay~" =>
        {
            resolve_table(patch, src, oscs_order, lops_order, noises_order, srp)
        }
        // hvcc mode's readers, as libs/pd/tabread~.pd / tabread4~.pd build them;
        // and libs/pd/tabosc4~.pd's reader, whose `phasor~` the front end split off (eval/tabsig.rs `expand_hv_tabosc`).
        "tabread~" | "tabread4~" | "tabosc4~" => {
            resolve_hv_tabread(patch, src, oscs_order, lops_order, noises_order, srp)
        }
        "pow~" => resolve_binop(patch, src, oscs_order, lops_order, noises_order, srp),
        // libpd / pdlang mode only: hvcc has no `log~`, so hvcc mode keeps the walk's unknown-class refusal below.
        "log~" if patch.compat.rules().class_model() == ClassModel::Pd => {
            resolve_log(patch, src, oscs_order, lops_order, noises_order, srp)
        }
        // libpd / pdlang mode only: hvcc has no `slop~`, so hvcc mode keeps the walk's unknown-class refusal below.
        "slop~" if patch.compat.rules().class_model() == ClassModel::Pd => resolve_slop(
            patch,
            edge,
            src,
            oscs_order,
            lops_order,
            noises_order,
            srp,
        ),
        "clip~" | "wrap~" => resolve_range(
            patch,
            src,
            oscs_order,
            lops_order,
            noises_order,
            srp,
        ),
        "lop~" | "hip~" => resolve_simple_filter(
            patch,
            src,
            oscs_order,
            lops_order,
            noises_order,
            srp,
        ),
        "noise~" => resolve_source(
            patch,
            edge,
            src,
            oscs_order,
            lops_order,
            noises_order,
            srp,
        ),
        "bp~" => resolve_simple_filter(
            patch,
            src,
            oscs_order,
            lops_order,
            noises_order,
            srp,
        ),
        "abs~" | "exp~" | "q8_sqrt~" | "mtof~" | "dbtopow~" | "dbtorms~" | "ftom~" | "powtodb~" | "rmstodb~"
        | "samphold~" | "cos~" | "sqrt~" | "rsqrt~" | "q8_rsqrt~" => resolve_math(
            patch,
            src,
            oscs_order,
            lops_order,
            noises_order,
            srp,
        ),
        "rpole~" | "rzero~" | "rzero_rev~" | "biquad~" | "cpole~" | "czero~" | "czero_rev~" | "vcf~" => {
            resolve_raw_filter(
                patch,
                edge,
                src,
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )
        }
        "r~" | "receive~" | "catch~" | "delread~" | "vd~" | "delread4~" => resolve_receive_delay(
            patch,
            src,
            oscs_order,
            lops_order,
            noises_order,
            srp,
        ),
        name if cyclone_binop(name).is_some() => resolve_cyclone(
            patch,
            edge,
            src,
            oscs_order,
            lops_order,
            noises_order,
            srp,
        ),
        name if is_cyclone_bitnot(name) => resolve_cyclone(
            patch,
            edge,
            src,
            oscs_order,
            lops_order,
            noises_order,
            srp,
        ),
        name if cyclone_un(patch, name).is_some() || is_cyclone_trig2(name) => resolve_cyclone(
            patch,
            edge,
            src,
            oscs_order,
            lops_order,
            noises_order,
            srp,
        ),
        // libpd / pdlang mode: a block unit's output port (`lower/unit.rs`); the unit's own inputs are resolved after
        // the output trees (`bgm_feedback_close`). hvcc mode has no unit class (`fft~` and `ifft~` fall to the
        // refusal below).
        name if patch.compat.rules().class_model() == ClassModel::Pd && super::unit::unit_class(patch, name).is_some() => {
            // the box's outlets: a C external's `letshapes` row's at a value of the row
            let n_out = super::unit::unit_class_at(patch, src).map_or(0, |c| c.n_out);
            if edge.src_outlet >= OutletIdx::new(n_out) {
                return Err(diag!(
                    "`{}` (node {}) has {} outlet(s) but node {} reads outlet {}",
                    name, src.index, n_out, dst_node, edge.src_outlet
                ).at_node(src.index, name));
            }
            let mut units = srp.units.borrow_mut();
            if !units.contains(&src.index.untyped()) {
                units.push(src.index.untyped());
            }
            Ok(Signal::UnitOut(src.index.untyped(), edge.src_outlet.index()))
        }
        // A kept sub-patch `inlet~` / `outlet~` (resolve_sig_let).
        n if (n == pdparse::SIG_LET_IN || n == pdparse::SIG_LET_OUT) && edge.src_outlet == OutletIdx::new(0) => {
            resolve_sig_let(patch, src, oscs_order, lops_order, noises_order, srp)
        }
        other => Err(diag!(
            "node {} inlet {} is driven by `{}`, expected osc~/phasor~/sig~/*~/+~/-~//~/max~/min~/clip~/wrap~/lop~/hip~/noise~/bp~/abs~/exp~/q8_sqrt~/sqrt~/rsqrt~/q8_rsqrt~/cos~/rpole~/rzero~/rzero_rev~/biquad~/cpole~/czero~/czero_rev~/r~ (osc~/phasor~/sig~/*~/+~/-~//~/max~/min~/clip~/wrap~/lop~/hip~/noise~/bp~/abs~/exp~/q8_sqrt~/sqrt~/rsqrt~/q8_rsqrt~/cos~/rpole~/rzero~/rzero_rev~/biquad~/cpole~/czero~/czero_rev~/s~/r~/dac~ scope)",
            dst_node, dst_inlet, other
        )
        .code(Code::UnsupportedClass)
        .about_class(other)),
    }
}

/// The signal sources: `osc~`, `phasor~`, `line~`, `adc~`, `sig~` and `noise~` (`resolve_edge`'s arms).
/// One function per source class, each arm's body moved verbatim.
fn resolve_source(
    patch: &Patch,
    edge: &pdparse::Edge,
    src: &pdparse::Node,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Signal, Diag> {
    match src.name.as_str() {
        "osc~" => resolve_osc(patch, src, oscs_order, lops_order, noises_order, srp),
        "phasor~" => resolve_phasor(patch, src, oscs_order, lops_order, noises_order, srp),
        "line~" => resolve_line(edge, src, srp),
        "adc~" if srp.adc_ok => resolve_adc(patch, edge, src, srp),
        "sig~" => resolve_sig(patch, src, srp),
        "noise~" => resolve_noise(patch, src, noises_order),
        _ => unreachable!("resolve_edge sends only source classes to resolve_source"),
    }
}

/// `osc~` (`resolve_source`'s arm).
fn resolve_osc(
    patch: &Patch,
    src: &pdparse::Node,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Signal, Diag> {
    // With a signal frequency the arg is unused (`sPhasor_init` takes none).
    let sig_freq = osc_signal_driven(patch, src.index.untyped());
    // A bare `osc~` (no creation argument) starts at frequency 0 and phase 0 in every mode,
    // whatever sets it later (the static loadbang schedule, the run-time queue, a host float)
    // or nothing at all: Pd's `osc_new` takes an `A_DEFFLOAT` (default 0, src/d_osc.c), and
    // hvcc's generated C initialises the phasor with `sPhasor_k_init(&.., 0.0f, ..)`.
    // Unconnected it is DC 1 (cos 0).
    // A first argument that is not a number (a symbol) stays refused.
    let freq = match src.args.first().and_then(|a| a.as_num()) {
        Some(f) => f,
        None if src.args.is_empty() => 0.0,
        None => {
            return Err(diag!("osc~ (node {}) has no numeric freq arg", src.index)
                .at_node(src.index, "osc~")
                .code(Code::BadArgument))
        }
    };
    // docs/DESIGN-args.md row osc~: hvcc emits the freq as
    // the C float literal `sPhasor_k_init(&o, 440.1f, sampleRate)`, so the
    // increment `(hv_int32_t)(f*(2^32/r))` starts from that f32, promoted.
    let freq = arg_f32(freq) as f64;
    // hvcc's osc~ (libs/pd/osc~.pd) is `@hv_obj phasor` + the
    // cosine polynomial. A SIGNAL into either inlet (signal-rate
    // `__phasor~f` frequency, or a signal phase) is a hard error, never
    // silently ignored. A message edge is the
    // static schedule's (`pdlang_control::control`), any other incoming edge too.
    let msg_driven = srp
        .ctl
        .as_ref()
        .map(|c| c.oscs.contains(&src.index.untyped()))
        .unwrap_or(false);
    // A SIGNAL on inlet 0 selects hvcc's signal-input
    // `__phasor~f` (HLangPhasor.reduce, format f_ / fc). Message edges into
    // inlet 1 (phase) stay the static loadbang schedule's (`CtlOp::PhasorPhase`,
    // the same `phase = (uint32)(p * 2^32)` as `sPhasor_onMessage`).
    // In libpd / pdlang mode a float beside that signal never gets here: Pd ignores it, and
    // `pdlang_control::control::drop_plain_inlet_messages` drops it with a warning.
    if sig_freq {
        if let Some(e) = patch.edges.iter().find(|e| {
            e.dst_node == src.index
                && e.dst_inlet == InletIdx::new(0)
                && !patch
                    .node(e.src_node)
                    .map(|n| n.name.ends_with('~'))
                    .unwrap_or(false)
        }) {
            return Err(diag!(
                "osc~ (node {}) has a signal on its frequency inlet 0 and also a message \
                         edge into inlet 0 (from node {}): hvcc's signal-rate __phasor~f ignores \
                         frequency messages, a mixed signal + message frequency inlet is not \
                         supported",
                src.index,
                e.src_node
            )
            .at_node(src.index, "osc~")
            .code(Code::MixedInlet));
        }
    }
    // A control edge into the phase inlet of an osc~ whose phase the run-time
    // queue sets (its plan holds the phase cells).
    let q_phase = q_phase_driven(srp, src.index.untyped());
    if let Some(e) = patch.edges.iter().find(|e| {
        e.dst_node == src.index
            && !(sig_freq && e.dst_inlet == InletIdx::new(0))
            && !(q_phase
                && e.dst_inlet == InletIdx::new(1)
                && !patch
                    .node(e.src_node)
                    .map(|n| n.name.ends_with('~'))
                    .unwrap_or(false))
            && (!msg_driven
                || patch
                    .node(e.src_node)
                    .map(|n| n.name.ends_with('~'))
                    .unwrap_or(false))
    }) {
        return Err(diag!(
            "osc~ (node {}) inlet {} is connected (from node {}): only a constant \
                     osc~ <f> or loadbang-schedule messages into its frequency / phase inlets \
                     are supported (a signal-rate osc~ input is not)",
            src.index,
            e.dst_inlet,
            e.src_node
        )
        .at_node(src.index, "osc~")
        .code(Code::MessageIntoSignal));
    }
    // Intern this oscillator in first-encounter order (so phase slots
    // are allocated L-first, matching the hand-built osc~/dac~ order).
    if sig_freq {
        // The frequency signal is resolved BEFORE the slot is interned,
        // exactly like the signal-rate phasor~ (`PhasorMode::Signal`).
        let input = resolve_signal(
            patch,
            src.index.untyped(),
            InletIdx::new(0),
            oscs_order,
            lops_order,
            noises_order,
            srp,
        )?;
        let idx = match oscs_order
            .iter()
            .position(|(ni, _)| *ni == src.index.untyped())
        {
            Some(i) => i,
            None => {
                oscs_order.push((src.index.untyped(), 0.0));
                oscs_order.len() - 1
            }
        };
        return Ok(Signal::OscSig(
            node_key(src.index.untyped()),
            idx,
            Rc::new(input),
        ));
    }
    let idx = match oscs_order
        .iter()
        .position(|(ni, _)| *ni == src.index.untyped())
    {
        Some(i) => i,
        None => {
            oscs_order.push((src.index.untyped(), freq));
            oscs_order.len() - 1
        }
    };
    if msg_driven {
        // Pre-seeded each sample after the due control events, from the
        // slot's phase and a mutable increment cell (emit_block_loop).
        return Ok(Signal::Ctl(node_key(src.index.untyped())));
    }
    Ok(Signal::Osc(node_key(src.index.untyped()), idx))
}

/// `phasor~` (`resolve_source`'s arm).
fn resolve_phasor(
    patch: &Patch,
    src: &pdparse::Node,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Signal, Diag> {
    // Standalone `phasor~ <f>`: hvcc's k-rate
    // `__phasor_k~f`. hvcc's abstraction (pd2hv/libs/pd/phasor~.pd) is
    // `inlet -~> (0) -> @hv_obj phasor $1 (inlet 0)`, `inlet phase (1) ->
    // @hv_obj (inlet 1)`, `@hv_arg $1 frequency float 0`. HLangPhasor.py
    // picks the SIGNAL-rate `__phasor~f` when inlet 0 carries a signal
    // connection, else `__phasor_k~f`. Only the k-rate, constant-frequency
    // form is in scope, so ANY edge into this node is an honest hard error: inlet 0 (signal-rate frequency `__phasor~f`, or a control-rate
    // frequency message) and inlet 1 (phase reset). Never silently ignored.
    //
    // A phasor~ driven by the static loadbang schedule
    // (`pdlang_control::control`) or by a signal on inlet 0 takes the arms below.
    let mode = srp
        .ctl
        .as_ref()
        .and_then(|c| c.phasor_mode(src.index.untyped()));
    // A run-time-queue-driven phasor~ (control into its frequency inlet only,
    // control::q_phasor_target): its slot's inc is the creation arg's (sPhasor_k_init), the queue's cell
    // holds the live increment; pre-seeded each sample after the due messages (emit_block_loop).
    let queue_driven = mode.is_none()
        && srp
            .ctl
            .as_ref()
            .map(|c| c.queue.is_some() && c.oscs.contains(&src.index.untyped()))
            .unwrap_or(false);
    if queue_driven {
        let freq = match src.args.first() {
            None => 0.0,
            Some(a) => a.as_num().ok_or_else(|| {
                diag!("phasor~ (node {}) frequency arg is not a number", src.index)
                    .at_node(src.index, "phasor~")
                    .code(Code::BadArgument)
                    .arg_not_a_number()
            })?,
        };
        if !oscs_order.iter().any(|(ni, _)| *ni == src.index.untyped()) {
            oscs_order.push((src.index.untyped(), arg_f32(freq) as f64));
        }
        return Ok(Signal::Ctl(node_key(src.index.untyped())));
    }
    if let Some(mode) = mode {
        if let Some(e) = patch.edges.iter().find(|e| {
            e.dst_node == src.index
                && e.dst_inlet == InletIdx::new(1)
                && patch
                    .node(e.src_node)
                    .map(|n| n.name.ends_with('~'))
                    .unwrap_or(false)
        }) {
            return Err(diag!(
                        "phasor~ (node {}) inlet 1 (phase reset) is connected to a signal (from                          node {}): only control (message) phase resets are supported",
                        src.index, e.src_node
                    ).at_node(src.index, "phasor~"));
        }
        let intern = |oscs_order: &mut Vec<(usize, f64)>, freq: f64| -> usize {
            match oscs_order
                .iter()
                .position(|(ni, _)| *ni == src.index.untyped())
            {
                Some(i) => i,
                None => {
                    oscs_order.push((src.index.untyped(), freq));
                    oscs_order.len() - 1
                }
            }
        };
        return match mode {
            PhasorMode::Signal => {
                // hvcc's `__phasor~f` (HLangPhasor.py: a signal on inlet 0):
                // phase zeroed, f2sc = (float)(2^32/sr) (`sPhasor_init`); the
                // frequency arg is unused. The slot's `inc` is unused too.
                let input = resolve_signal(
                    patch,
                    src.index.untyped(),
                    InletIdx::new(0),
                    oscs_order,
                    lops_order,
                    noises_order,
                    srp,
                )?;
                let idx = intern(oscs_order, 0.0);
                Ok(Signal::PhasorSig(
                    node_key(src.index.untyped()),
                    idx,
                    Rc::new(input),
                ))
            }
            PhasorMode::Control => {
                // `__phasor_k~f` with message-driven frequency / phase: the
                // slot's inc is the INITIAL increment (from the arg, exactly as
                // the constant phasor~), copied into a mutable cell.
                let freq = match src.args.first() {
                    None => 0.0,
                    Some(a) => a.as_num().ok_or_else(|| {
                        diag!("phasor~ (node {}) frequency arg is not a number", src.index)
                            .at_node(src.index, "phasor~")
                            .code(Code::BadArgument)
                            .arg_not_a_number()
                    })?,
                };
                intern(oscs_order, arg_f32(freq) as f64);
                Ok(Signal::Ctl(node_key(src.index.untyped())))
            }
        };
    }
    if let Some(e) = patch.edges.iter().find(|e| e.dst_node == src.index) {
        let (what, code) = if e.dst_inlet == InletIdx::new(0) {
            (
                "inlet 0 (frequency) is connected: signal-rate __phasor~f / runtime \
                     frequency changes are out of scope (only constant phasor~ <f>)",
                None,
            )
        } else {
            (
                "inlet 1 (phase reset) is connected: control-rate phase reset is out of \
                     scope",
                Some(Code::MessageIntoSignal),
            )
        };
        let d = diag!(
            "phasor~ (node {}) {} (from node {}, edge into inlet {})",
            src.index,
            what,
            e.src_node,
            e.dst_inlet
        )
        .at_node(src.index, "phasor~");
        return Err(match code {
            Some(c) => d.code(c),
            None => d,
        });
    }
    // Default frequency 0 (hvcc `@hv_arg $1 frequency float 0`); a
    // non-numeric arg is a hard error. hvcc's frequency is a C `float`
    // promoted to double in `f*(HV_PHASOR_2_32/r)`, so round the arg
    // through f32 first (a no-op for exactly representable values such
    // as 440/330/220/1).
    let freq = match src.args.first() {
        None => 0.0,
        Some(a) => a.as_num().ok_or_else(|| {
            diag!("phasor~ (node {}) frequency arg is not a number", src.index)
                .at_node(src.index, "phasor~")
                .code(Code::BadArgument)
                .arg_not_a_number()
        })?,
    };
    let freq = arg_f32(freq) as f64;
    // One phase slot per phasor~ node, interned in the shared slot table
    // (first-encounter order) exactly like osc~.
    let idx = match oscs_order
        .iter()
        .position(|(ni, _)| *ni == src.index.untyped())
    {
        Some(i) => i,
        None => {
            oscs_order.push((src.index.untyped(), freq));
            oscs_order.len() - 1
        }
    };
    Ok(Signal::Phasor(node_key(src.index.untyped()), idx))
}

/// `line~` (`resolve_source`'s arm).
fn resolve_line(
    edge: &pdparse::Edge,
    src: &pdparse::Node,
    srp: &SendRecvPlan,
) -> Result<Signal, Diag> {
    // `line~` driven by the static loadbang schedule
    // (`pdlang_control::control`; its creation args / inputs were validated there).
    // Its per-sample kernel runs after the sample's control events and is
    // pre-seeded into the memo (`emit_block_loop`).
    if srp.ctl.is_none() {
        return Err(
            diag!("line~ (node {}) without a control plan", src.index).at_node(src.index, "line~")
        );
    }
    if edge.src_outlet != OutletIdx::new(0) {
        return Err(diag!(
            "line~ (node {}) has no outlet {}",
            src.index,
            edge.src_outlet
        )
        .at_node(src.index, "line~")
        .code(Code::HvccPort));
    }
    Ok(Signal::Ctl(node_key(src.index.untyped())))
}

/// `adc~` (`resolve_source`'s arm, taken only when `srp.adc_ok`).
fn resolve_adc(
    patch: &Patch,
    edge: &pdparse::Edge,
    src: &pdparse::Node,
    srp: &SendRecvPlan,
) -> Result<Signal, Diag> {
    // hvcc's HLangAdc: no inlet, outlet k
    // reads input buffer `channels[k] - 1`. pd2hv refuses a control connection into adc~
    // (PdAudioIoObject.validate_configuration); heavy.lang.json's adc has no inlet at all, so ANY
    // incoming edge is refused here.
    if let Some(e) = patch.edges.iter().find(|e| e.dst_node == src.index) {
        let head = format!(
            "adc~ (node {}) has an incoming connection (from node {}, inlet {})",
            src.index, e.src_node, e.dst_inlet
        );
        return Err(match patch.compat.rules().refusal_text() {
            RefusalText::Hvcc => diag!("{}: hvcc's adc has no inlet", head).code(Code::HvccPort),
            RefusalText::PdMode => diag!(
                "{}: pdlang does not lower a message into `adc~` (Pd's `adc~` takes `set` to choose its \
                 input channels, src/d_dac.c `adc_set`)",
                head
            )
            .code(Code::MessageIntoSignal),
        }
        .at_node(src.index, "adc~"));
    }
    let chans = adc_channels_mode(src, patch.compat.rules().host_rules() == HostRules::Pd)?;
    let c = *chans.get(edge.src_outlet.index()).ok_or_else(|| {
        diag!(
            "adc~ (node {}) has {} outlet(s) but outlet {} is connected",
            src.index,
            chans.len(),
            edge.src_outlet
        )
        .at_node(src.index, "adc~")
    })?;
    let key = adc_out_key(src.index.untyped(), edge.src_outlet);
    if c == 0 {
        // libpd / pdlang mode: a channel below 1 is no input of the device, an outlet Pd zeroes (`adc_channels_mode`).
        return Ok(Signal::Sig(key, 0.0));
    }
    let mut used = srp.adc_used.borrow_mut();
    if !used.iter().any(|(k, _)| *k == key) {
        used.push((key, c - 1));
    }
    Ok(Signal::Adc(key, c - 1))
}

/// `sig~` (`resolve_source`'s arm).
fn resolve_sig(patch: &Patch, src: &pdparse::Node, srp: &SendRecvPlan) -> Result<Signal, Diag> {
    // `sig~` is a constant SOURCE (a `SignalVar`), NOT a binop: it has
    // NO signal inlet, just a creation-arg constant it emits every
    // sample. The no-arg default is 0.0, matching hvcc (`sig~` with no
    // arg → heavy `var`/`__var_k~f` with k=0, which emits `__hv_zero_f`
    // = all zeros). A present arg is the constant. It is NOT routed
    // through `resolve_binop_right` (it has no left operand); it is a
    // leaf like `osc~` but with no phase accumulator. Because it is a
    // first-class source here, it resolves identically whether it feeds
    // a `dac~` inlet or a binop's inlet (the binop's `resolve_binop_right`
    // recurses into `resolve_signal` on inlet 1, reaching this arm).
    //
    // hvcc's sig~ (pd2hv/libs/pd/sig~.pd) has ONE CONTROL `inlet`
    // (runtime value); any connection into it is out of scope: an honest
    // hard error, never silently ignored.
    // A sig~ driven by the static loadbang schedule
    // (`pdlang_control::control`) is hvcc's `__var~f` + `__varread~f`
    // (HLangVar.py:41-52): its value cell is pre-seeded each sample.
    let msg_driven = srp
        .ctl
        .as_ref()
        .map(|c| c.sigs.iter().any(|x| x.0 == src.index.untyped()))
        .unwrap_or(false);
    // _LICH_2LFO_GATER's `snapshot~ -> *~ right` var: a
    // queue-lowered `snapshot~` has a CONTROL outlet -- its float is a message scheduled for the next sample -- so
    // an edge from one into a message-driven `sig~` is the message that sets the var, not a signal connection.
    let q_snap_src = |i: usize| {
        srp.ctl
            .as_ref()
            .and_then(|c| c.queue.as_ref())
            .map(|q| {
                q.snaps.iter().any(|s| s.node == i)
                            // In libpd / pdlang mode a queue-lowered `env~` / `threshold~`
                            // outlet is a message too (Pd's clock, run at the next tick start).
                            || (q.pd
                                && (q.envs.iter().any(|e| e.node == i)
                                    || q.thrs.iter().any(|t| t.node == i)))
            })
            .unwrap_or(false)
    };
    // A mixed C external (`avg~`) has a control outlet too: its float is a message the queue delivers to the var.
    let mixed_ext_src = |i: usize| {
        patch.compat.rules().class_model() == ClassModel::Pd
            && patch.node(NodeId::from_untyped(i)).is_some_and(|n| {
                pdlang_control::control::ext_class(&n.name)
                    .is_some_and(pdlang_control::control::ExtClass::is_mixed)
            })
    };
    if let Some(e) = patch.edges.iter().find(|e| {
        e.dst_node == src.index
            && (!msg_driven
                || (patch
                    .node(e.src_node)
                    .map(|n| n.name.ends_with('~'))
                    .unwrap_or(false)
                    && !q_snap_src(e.src_node.untyped())
                    && !mixed_ext_src(e.src_node.untyped())))
    }) {
        return Err(diag!(
            "sig~ (node {}) inlet {} is connected (from node {}); sig~ has only a \
                     control inlet (runtime value), out of the signal-graph scope",
            src.index,
            e.dst_inlet,
            e.src_node
        )
        .at_node(src.index, "sig~")
        .code(Code::MessageIntoSignal));
    }
    if msg_driven {
        return Ok(Signal::Ctl(node_key(src.index.untyped())));
    }
    let k = arg_f32(src.args.first().and_then(|a| a.as_num()).unwrap_or(0.0));
    Ok(Signal::Sig(node_key(src.index.untyped()), k))
}

/// `noise~` (`resolve_source`'s arm).
fn resolve_noise(
    patch: &Patch,
    src: &pdparse::Node,
    noises_order: &mut Vec<usize>,
) -> Result<Signal, Diag> {
    // `noise~` is hvcc's fifth COMPOSITE abstraction and the
    // first with an INTEGER state. hvcc's real body (pd2hv/libs/pd/noise~.pd),
    // VERIFIED incl. hvcc's generated C:
    //   control: loadbang -> random 8.38861e+06 -> msg `$1 1` -> var x (int)
    //            inlet ("set state") -> the same msg
    //   signal:  var x -> __mul~i (16807) -> __cast~if -> __mul~f
    //            (4.65661e-10) -> outlet~ ; __mul~i -> vario x (write-back)
    // Lowered as the hardcoded source `Noise(node, slot)` — NO general
    // abstraction loader, NO user-facing `random`: the loadbang chain is
    // folded into an init-time int32 constant from the build's seed.
    //
    // The only inlet is the control "set state" inlet — out of scope, so
    // ANY edge into noise~ is an honest hard error, but in libpd / pdlang mode a lowered `seed`'s carriers
    // (eval.rs `sigmeth_seed`).
    if let Some(e) = patch
        .edges
        .iter()
        .find(|e| e.dst_node == src.index && !sigmeth_edge(patch, e))
    {
        return Err(diag!(
            "noise~ (node {}) inlet {} is connected (from node {}); the \"set state\" \
                     control inlet is out of the signal-graph scope",
            src.index,
            e.dst_inlet,
            e.src_node
        )
        .at_node(src.index, "noise~")
        .code(Code::MessageIntoSignal));
    }
    // Creation args are IGNORED, matching hvcc: noise~.pd declares no
    // `@hv_arg` and uses no `$N`; hvcc was MEASURED to emit the identical
    // seed + process body for `noise~ 5` / `noise~ 3 7` as for `noise~`
    // So `src.args` is not read.
    let slot = match noises_order
        .iter()
        .position(|ni| *ni == src.index.untyped())
    {
        Some(i) => i,
        None => {
            noises_order.push(src.index.untyped());
            noises_order.len() - 1
        }
    };
    Ok(Signal::Noise(node_key(src.index.untyped()), slot))
}

/// The vanilla signal binops: `*~`, `+~`, `-~`, `/~`, `max~`, `min~` and `pow~` (`resolve_edge`'s arms).
fn resolve_binop(
    patch: &Patch,
    src: &pdparse::Node,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Signal, Diag> {
    match src.name.as_str() {
        "*~" => {
            // Left (signal) inlet 0 — always a signal; recurse.
            let left = resolve_signal(
                patch,
                src.index.untyped(),
                InletIdx::new(0),
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )?;
            // Right operand: scalar creation-arg if present, else a second
            // signal on inlet 1 (the two-signal form).
            let right =
                resolve_binop_right(patch, src, "*~", oscs_order, lops_order, noises_order, srp)?;
            Ok(Signal::Mul(
                node_key(src.index.untyped()),
                Rc::new(left),
                right,
            ))
        }
        "+~" => {
            // `+~` is the sibling of `*~`: identical two-signal / signal×scalar
            // shape (left inlet 0 is a signal; right is a scalar `+~ <k>` arg or
            // a second signal on inlet 1), lowered to a plain `fadd` in eval_node.
            let left = resolve_signal(
                patch,
                src.index.untyped(),
                InletIdx::new(0),
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )?;
            let right =
                resolve_binop_right(patch, src, "+~", oscs_order, lops_order, noises_order, srp)?;
            Ok(Signal::Add(
                node_key(src.index.untyped()),
                Rc::new(left),
                right,
            ))
        }
        "-~" => {
            // `-~` is the NON-COMMUTATIVE sibling: same operand shape as `*~`/`+~`
            // (left inlet 0 a signal; right a scalar `-~ <k>` arg or a second
            // signal on inlet 1). Lowered to a plain `fsub` (`left - right`) in
            // eval_node — inlet 0 is the LEFT operand (minuend), the arg/inlet 1
            // the RIGHT (subtrahend); order preserved to match hvcc's bIn0-bIn1.
            let left = resolve_signal(
                patch,
                src.index.untyped(),
                InletIdx::new(0),
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )?;
            let right =
                resolve_binop_right(patch, src, "-~", oscs_order, lops_order, noises_order, srp)?;
            Ok(Signal::Sub(
                node_key(src.index.untyped()),
                Rc::new(left),
                right,
            ))
        }
        "/~" => {
            // `/~` is the NON-COMMUTATIVE sibling: same operand shape. Lowered to
            // a plain `fdiv` (`left / right`) WRAPPED in hvcc's divide-by-zero
            // guard (`right == 0 ? 0 : left/right`) in eval_node — inlet 0 the
            // LEFT operand (dividend), the arg/inlet 1 the RIGHT (divisor); order
            // preserved to match hvcc's bIn0/bIn1.
            let left = resolve_signal(
                patch,
                src.index.untyped(),
                InletIdx::new(0),
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )?;
            let right =
                resolve_binop_right(patch, src, "/~", oscs_order, lops_order, noises_order, srp)?;
            Ok(Signal::Div(
                node_key(src.index.untyped()),
                Rc::new(left),
                right,
            ))
        }
        "max~" => {
            // `max~` is a comparison-min/max binop — the SAME operand shape as
            // `*~`/`+~` (left inlet 0 a signal; right a scalar `max~ <k>` arg or a
            // second signal on inlet 1), differing ONLY in how it lowers: in hvcc
            // mode a call to `llvm.maxnum.f32` (= hvcc's `fmaxf`), emitted in eval_node.
            let left = resolve_signal(
                patch,
                src.index.untyped(),
                InletIdx::new(0),
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )?;
            let right = resolve_binop_right(
                patch,
                src,
                "max~",
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )?;
            // The pd modes: libpd's own compare-and-select (`Signal::PdMax`), not hvcc's `fmaxf`; pdlang mode marks it
            // `nnan nsz` (`minmax-nm`).
            if patch.compat.rules().kernels() == Kernels::Pd {
                let nm = patch.compat.rules().faster_kernel(FasterKernel::MinmaxNm);
                let cell = pd_scalar_right(src);
                return Ok(Signal::PdMax(
                    node_key(src.index.untyped()),
                    Rc::new(left),
                    right,
                    nm,
                    cell,
                ));
            }
            Ok(Signal::Max(
                node_key(src.index.untyped()),
                Rc::new(left),
                right,
            ))
        }
        "min~" => {
            // `min~` is the sibling comparison-min/max binop. Same operand shape;
            // lowered to a call to `llvm.minnum.f32` (= hvcc's `fminf`) in hvcc mode, to libpd's compare-and-select
            // (`Signal::PdMin`) in the pd modes.
            let left = resolve_signal(
                patch,
                src.index.untyped(),
                InletIdx::new(0),
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )?;
            let right = resolve_binop_right(
                patch,
                src,
                "min~",
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )?;
            if patch.compat.rules().kernels() == Kernels::Pd {
                let nm = patch.compat.rules().faster_kernel(FasterKernel::MinmaxNm);
                let cell = pd_scalar_right(src);
                return Ok(Signal::PdMin(
                    node_key(src.index.untyped()),
                    Rc::new(left),
                    right,
                    nm,
                    cell,
                ));
            }
            Ok(Signal::Min(
                node_key(src.index.untyped()),
                Rc::new(left),
                right,
            ))
        }
        "pow~" => {
            // The same PdBinopObject as the other vanilla binops, so the same operand shape (left inlet 0 the base, a signal;
            // right a scalar `pow~ <k>` argument or a signal on inlet 1 -- the argument plus a signal there is refused, as
            // hvcc's `signal outlet connected to nonsignal inlet`). hvcc mode lowers `llvm.pow.f32` (= hvcc's libm `powf`),
            // libpd / pdlang mode Pd's guarded double `pow` (`Signal::PdPow`), both emitted in eval_node. A bare `pow~` with
            // nothing on inlet 1 reaches here as `pow~ 0` (control::insert_binop_vars): x ^ 0.
            let left = resolve_signal(
                patch,
                src.index.untyped(),
                InletIdx::new(0),
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )?;
            let right = resolve_binop_right(
                patch,
                src,
                "pow~",
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )?;
            // libpd / pdlang mode computes Pd's guarded `pow~` (`Signal::PdPow`); hvcc mode keeps hvcc's unguarded `powf`.
            if patch.compat.rules().kernels() == Kernels::Pd {
                Ok(Signal::PdPow(
                    node_key(src.index.untyped()),
                    Rc::new(left),
                    right,
                ))
            } else {
                Ok(Signal::Pow(
                    node_key(src.index.untyped()),
                    Rc::new(left),
                    right,
                ))
            }
        }
        _ => unreachable!("resolve_edge sends only vanilla binop classes to resolve_binop"),
    }
}

/// The argument [`pd_log_tilde_inlets`] gives a `log~` whose right inlet takes messages: Pd's float inlet / unconnected
/// signal inlet, whose value is the float last sent to it (the scalar class of `log~`, whatever the `sig~` that carries
/// that float looks like to the walk). A symbol no box can spell, so a user's own argument never matches it.
pub(super) const PD_LOG_MSG_BASE: &str = "@pd log~ msgbase";

/// The argument the pd-mode `insert_binop_vars` (`pdlang-control`'s `desugar.rs`, which spells the same text) gives an
/// argument-less `log~` whose message-only left inlet it re-points into a message-driven `sig~` while a signal is
/// connected to the right inlet: that `sig~` is Pd's main-inlet scalar, the value of `log_tilde_perform_reversescalar`
/// (a user's `sig~` there is a vector: `log_tilde_perform`). A symbol no box can spell.
pub(super) const PD_LOG_MSG_VALUE: &str = "@pd log~ msgvalue";

/// Whether `log~` box `n` carries [`PD_LOG_MSG_VALUE`].
fn log_msg_value(n: &pdparse::Node) -> bool {
    matches!(n.args.first(), Some(pdparse::Arg::Sym(s)) if s == PD_LOG_MSG_VALUE)
}

/// The `body` of a libpd / pdlang-mode `max~` / `min~` whose right inlet takes messages and Pd reads as a scalar
/// ([`tag_pd_scalar_rights`]): the creation argument's float inlet, or with no argument a signal inlet with nothing
/// connected. `any_binop_dsp` (`src/d_arithmetic.c`) runs the scalar routine for both, `l > k ? l : k`
/// (`Signal::PdMax`). The binop rewrite (`control::insert_binop_vars`) gives such an inlet a message-driven `sig~` and
/// clears the argument, the shape of an argument-less box with a user's `sig~` on its right inlet, Pd's two-signal
/// routine; the tag keeps which one the box was. A word no box text can hold.
pub(super) const PD_SCALAR_RIGHT_TAG: &str = "@pd scalar right";

/// Whether `max~` / `min~` box `n` carries [`PD_SCALAR_RIGHT_TAG`].
fn pd_scalar_right(n: &pdparse::Node) -> bool {
    n.body.first().map(String::as_str) == Some(PD_SCALAR_RIGHT_TAG)
}

/// libpd / pdlang mode: tags with [`PD_SCALAR_RIGHT_TAG`] each `max~` / `min~` that takes a message on its right inlet
/// and has an argument or no signal connected there (a signal into an argument's float inlet is dropped, as Pd
/// ignores it). Run before any pass that writes floats into that inlet; hvcc mode and a patch without such a box are
/// returned unchanged.
pub(in crate::lower) fn tag_pd_scalar_rights(p: &Patch) -> Patch {
    let signal_edge = |e: &pdparse::Edge| {
        p.node(e.src_node).is_some_and(|s| {
            (s.name.ends_with('~') || pdparse::is_sig_let(&s.name))
                && !pdlang_control::control::pd_ctl_edge(p, e)
        })
    };
    let tagged = |n: &pdparse::Node| {
        let right: Vec<&pdparse::Edge> = p
            .edges
            .iter()
            .filter(|e| e.dst_node == n.index && e.dst_inlet == InletIdx::new(1))
            .collect();
        n.kind == pdparse::NodeKind::Object
            && matches!(n.name.as_str(), "max~" | "min~")
            && n.body.is_empty()
            && right.iter().any(|e| !signal_edge(e))
            && (!n.args.is_empty() || !right.iter().any(|e| signal_edge(e)))
    };
    if p.compat.rules().signal_inlet_rule() == SignalInletRule::Hvcc || !p.nodes.iter().any(tagged)
    {
        return p.clone();
    }
    let mut q = p.clone();
    for n in q.nodes.iter_mut() {
        if p.node(n.index).is_some_and(tagged) {
            n.body = vec![PD_SCALAR_RIGHT_TAG.to_string()];
        }
    }
    q
}

/// The argument the pd-mode `expand_clip_controls` (`pdlang-control`'s `desugar.rs`, which spells the same text) gives a
/// `clip~` bound whose floats it re-points into a message-driven `sig~` on that bound's inlet: the bound is that
/// `sig~`'s value cell. A symbol no box can spell, so a user's own argument (refused as not a number) never matches it.
pub(super) const PD_CLIP_CELL: &str = "@pd clip~ cell";

/// libpd / pdlang mode: the front-end rewrite that gives every `log~` the shape [`resolve_log`] reads (hvcc mode and a
/// patch without `log~` are returned unchanged).
/// * An argument makes the box Pd's scalar class (`log_tilde_new`, `argc != 0`) with `atom_getfloatarg` of the first
///   one (a symbol is 0, further arguments are ignored).
/// * No argument and nothing on the right inlet: the signal inlet's scalar, 0 -> the argument 0.
/// * The right inlet takes messages only (with or without an argument): a message-driven `sig~` carries the value
///   (the static plan and the run-time queue drive it as any `sig~`, initial value the argument or 0) and the box's
///   argument is [`PD_LOG_MSG_BASE`], which keeps the scalar class (a user's `sig~` into a bare `log~` is a signal:
///   the vector class). The control edges are re-pointed into the `sig~`, in edge order.
/// * A signal on the right inlet is left as it is: bare, the vector class (or, marked [`PD_LOG_MSG_VALUE`] or with
///   nothing on the left inlet, the reverse scalar class); with an argument [`resolve_binop_right`] refuses it as it
///   does for the other binops.
///
/// A message-only left inlet is the control desugar's: a `sig~` in front of it (the main inlet's scalar).
pub(super) fn pd_log_tilde_inlets(patch: &Patch) -> Patch {
    use pdparse::{Arg, Edge, Node, NodeKind};
    let is_log = |n: &Node| n.kind == NodeKind::Object && n.name == "log~";
    if patch.compat.rules().signal_inlet_rule() == SignalInletRule::Hvcc
        || !patch.nodes.iter().any(is_log)
    {
        return patch.clone();
    }
    let ctl = |i: usize| {
        patch
            .node(NodeId::from_untyped(i))
            .map(pdlang_control::control::tabw_ctl_src)
            .unwrap_or(false)
    };
    let mut p = patch.clone();
    let mut next = p
        .nodes
        .iter()
        .map(|n| n.index.untyped() + 1)
        .max()
        .unwrap_or(0);
    for n in patch.nodes.iter().filter(|n| is_log(n)) {
        // The reverse scalar form keeps its marker (a signal base: nothing to rewrite on the right).
        if log_msg_value(n) {
            continue;
        }
        let arg = n.args.first().map(|a| a.as_num().unwrap_or(0.0));
        let right: Vec<Edge> = patch
            .edges
            .iter()
            .filter(|e| e.dst_node == n.index && e.dst_inlet == InletIdx::new(1))
            .cloned()
            .collect();
        let msg_only = !right.is_empty() && right.iter().all(|e| ctl(e.src_node.untyped()));
        let new_args = match (arg, right.is_empty(), msg_only) {
            (_, _, true) => vec![Arg::Sym(PD_LOG_MSG_BASE.to_string())],
            (Some(k), _, false) => vec![Arg::Num(k)],
            (None, true, false) => vec![Arg::Num(0.0)],
            (None, false, false) => Vec::new(),
        };
        if let Some(b) = p.nodes.iter_mut().find(|m| m.index == n.index) {
            b.args = new_args;
        }
        if !msg_only {
            continue;
        }
        p.nodes.push(Node {
            index: NodeId::from_untyped(next),
            kind: NodeKind::Object,
            name: "sig~".to_string(),
            args: vec![Arg::Num(arg.unwrap_or(0.0))],
            body: Vec::new(),
        });
        p.edges
            .retain(|e| !(e.dst_node == n.index && e.dst_inlet == InletIdx::new(1)));
        p.edges.push(Edge {
            src_node: NodeId::from_untyped(next),
            src_outlet: OutletIdx::new(0),
            dst_node: n.index,
            dst_inlet: InletIdx::new(1),
        });
        for e in right {
            p.edges.push(Edge {
                src_node: e.src_node,
                src_outlet: e.src_outlet,
                dst_node: NodeId::from_untyped(next),
                dst_inlet: InletIdx::new(0),
            });
        }
        if let Some(m) = patch.nesting.get(&n.index).cloned() {
            p.nesting.insert(NodeId::from_untyped(next), m);
        }
        next += 1;
    }
    p
}

/// libpd / pdlang mode `log~` (vanilla Pd's `log_tilde_perform`, `log_tilde_perform_scalar` and
/// `log_tilde_perform_reversescalar`, `Signal::LogBin`), after [`pd_log_tilde_inlets`]: inlet 0 is the value; the base
/// is the numeric argument (scalar class), the message-driven right inlet ([`PD_LOG_MSG_BASE`], scalar class) or a
/// signal on the right inlet (vector class).
/// * A left inlet with nothing connected is the main inlet's scalar, 0 at creation: a constant 0 value. Over a signal
///   base of an argument-less box that is the reverse scalar class; over a scalar base the scalar class, which gives
///   -1000 (as Pd's one-sample `log_tilde_perform_scalar` copied over the block, or `scalarlog_tilde`'s promoted 0).
/// * A left inlet the desugar fed with a message-driven `sig~` ([`PD_LOG_MSG_VALUE`]) over a signal base is the
///   reverse scalar class; over a scalar base (no marker) the scalar class, Pd's two-scalar form.
fn resolve_log(
    patch: &Patch,
    src: &pdparse::Node,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Signal, Diag> {
    let into = |inlet: InletIdx| {
        patch
            .edges
            .iter()
            .any(|e| e.dst_node == src.index && e.dst_inlet == inlet)
    };
    let left_none = !into(InletIdx::new(0));
    let left = if left_none {
        Signal::Sig(zero_inlet_key(src.index.untyped()), 0.0)
    } else {
        resolve_signal(
            patch,
            src.index.untyped(),
            InletIdx::new(0),
            oscs_order,
            lops_order,
            noises_order,
            srp,
        )?
    };
    let right = resolve_binop_right(
        patch,
        src,
        "log~",
        oscs_order,
        lops_order,
        noises_order,
        srp,
    )?;
    let msg_base = matches!(src.args.first(), Some(pdparse::Arg::Sym(s)) if s == PD_LOG_MSG_BASE);
    let class = match (&right, msg_base) {
        (BinRight::Signal(_), false) if left_none || log_msg_value(src) => LogClass::Reverse,
        (BinRight::Signal(_), false) => LogClass::Vector,
        _ => LogClass::Scalar,
    };
    Ok(Signal::LogBin(
        node_key(src.index.untyped()),
        Rc::new(left),
        right,
        class,
    ))
}

/// The number of signal inlets of vanilla Pd's `slop~`: the input, then the frequency, the negative limit, the negative
/// frequency, the positive limit and the positive frequency (`slop_tilde_perform`'s `sp[0]`..`sp[5]`).
const SLOP_INLETS: usize = 6;

/// Pd's initial scalar of inlet `k` of a `slop~`: inlet 0 is the main signal inlet's `x_f` (0); inlet `k >= 1` takes
/// creation argument `k - 1` through `signalinlet_new(.., atom_getfloatarg(k - 1, ..))`, so a missing or symbol argument
/// is 0. A t_float: the number rounded once to f32.
fn pd_slop_scalar(n: &pdparse::Node, k: usize) -> f32 {
    match k {
        0 => 0.0,
        _ => n
            .args
            .get(k - 1)
            .and_then(|a| a.as_num())
            .map_or(0.0, |v| v as f32),
    }
}

/// libpd / pdlang mode: the front-end rewrite that gives every `slop~` signal inlet its scalar (hvcc mode and a patch
/// without `slop~` are returned unchanged). A signal inlet's float is the constant the inlet reads while no signal is
/// connected to it (a connected signal replaces the constant), so:
/// * an inlet fed only by control edges gets a message-driven `sig~` (the static plan and the run-time queue drive it
///   as any `sig~`, initial value [`pd_slop_scalar`]) whose signal outlet feeds the inlet, and its control edges are
///   re-pointed into the `sig~` in edge order;
/// * an inlet that also has a signal connection ignores the float in Pd, so its control edges are dropped.
///
/// An inlet with no connection keeps its scalar for [`resolve_slop`].
///
/// Pd's `set <float>` into the left inlet (`slop_tilde_set`, which overwrites the filter's last output) is not
/// lowered: a message box that holds a `set` and feeds a `slop~`'s left inlet is refused by name, here, ahead of the
/// control plan's own text for a `set` symbol, which does not say which object it was for.
pub(super) fn pd_slop_inlets(patch: &Patch) -> Result<Patch, Diag> {
    use pdparse::{Arg, Edge, Node, NodeKind};
    let is_slop = |n: &Node| n.kind == NodeKind::Object && n.name == "slop~";
    if patch.compat.rules().signal_inlet_rule() == SignalInletRule::Hvcc
        || !patch.nodes.iter().any(is_slop)
    {
        return Ok(patch.clone());
    }
    for e in patch
        .edges
        .iter()
        .filter(|e| e.dst_inlet == InletIdx::new(0))
    {
        let sets = patch.node(e.src_node).is_some_and(|m| {
            m.kind == NodeKind::Placeholder && m.name == "msg" && m.body.iter().any(|t| t == "set")
        });
        if sets && patch.node(e.dst_node).is_some_and(is_slop) {
            return Err(diag!(
                "`slop~` (node {}): the `set` message is not lowered (Pd's `set <float>` sets its last output)",
                e.dst_node
            ).at_node(e.dst_node, "slop~"));
        }
    }
    let ctl = |i: usize| {
        patch
            .node(NodeId::from_untyped(i))
            .map(pdlang_control::control::tabw_ctl_src)
            .unwrap_or(false)
    };
    let mut p = patch.clone();
    let mut next = p
        .nodes
        .iter()
        .map(|n| n.index.untyped() + 1)
        .max()
        .unwrap_or(0);
    for n in patch.nodes.iter().filter(|n| is_slop(n)) {
        for k in 0..SLOP_INLETS {
            let into: Vec<Edge> = patch
                .edges
                .iter()
                .filter(|e| e.dst_node == n.index && e.dst_inlet == InletIdx::new(k))
                .cloned()
                .collect();
            let (ctl_in, sig_in): (Vec<Edge>, Vec<Edge>) =
                into.into_iter().partition(|e| ctl(e.src_node.untyped()));
            if ctl_in.is_empty() {
                continue;
            }
            p.edges.retain(|e| {
                !(e.dst_node == n.index
                    && e.dst_inlet == InletIdx::new(k)
                    && ctl(e.src_node.untyped()))
            });
            if !sig_in.is_empty() {
                continue;
            }
            p.nodes.push(Node {
                index: NodeId::from_untyped(next),
                kind: NodeKind::Object,
                name: "sig~".to_string(),
                args: vec![Arg::Num(pd_slop_scalar(n, k) as f64)],
                body: Vec::new(),
            });
            p.edges.push(Edge {
                src_node: NodeId::from_untyped(next),
                src_outlet: OutletIdx::new(0),
                dst_node: n.index,
                dst_inlet: InletIdx::new(k),
            });
            for e in ctl_in {
                p.edges.push(Edge {
                    src_node: e.src_node,
                    src_outlet: e.src_outlet,
                    dst_node: NodeId::from_untyped(next),
                    dst_inlet: InletIdx::new(0),
                });
            }
            if let Some(m) = patch.nesting.get(&n.index).cloned() {
                p.nesting.insert(NodeId::from_untyped(next), m);
            }
            next += 1;
        }
    }
    Ok(p)
}

/// Is `e` an edge from a signal outlet (not a message outlet) into a `lop~`?
fn lop_signal_edge(patch: &Patch, e: &pdparse::Edge) -> bool {
    patch
        .node(e.src_node)
        .is_some_and(|s| !pdlang_control::control::tabw_ctl_src(s))
}

/// Does the libpd / pdlang-mode `lop~` `node` have a signal connection into its cutoff inlet 1 (vanilla Pd's
/// `siglop_perf_vector`, [`resolve_lop_sig`])? Always false in hvcc mode.
fn lop_has_signal_cutoff(patch: &Patch, node: usize) -> bool {
    patch.compat.rules().signal_inlet_rule() == SignalInletRule::Pd
        && patch.edges.iter().any(|e| {
            e.dst_node == NodeId::from_untyped(node)
                && e.dst_inlet == InletIdx::new(1)
                && lop_signal_edge(patch, e)
        })
}

/// libpd / pdlang mode: a `lop~` whose cutoff inlet has a signal connection ignores every float sent to that inlet
/// (the inlet's scalar is used only while nothing is connected), so the message edges into it are dropped. Any other
/// patch is returned unchanged.
pub(super) fn pd_lop_inlets(patch: &Patch) -> Patch {
    use pdparse::NodeKind;
    let todo: Vec<usize> = patch
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Object && n.name == "lop~")
        .filter(|n| lop_has_signal_cutoff(patch, n.index.untyped()))
        .map(|n| n.index.untyped())
        .collect();
    if todo.is_empty() {
        return patch.clone();
    }
    let mut p = patch.clone();
    p.edges.retain(|e| {
        !(todo.contains(&e.dst_node.untyped())
            && e.dst_inlet == InletIdx::new(1)
            && !lop_signal_edge(patch, e))
    });
    p
}

/// The signal-cutoff `lop~` of libpd / pdlang mode (vanilla Pd's `siglop_perf_vector`, `FilterKind::PdLopSig` through
/// `Signal::CFilt`): `ins` = [the input, the cutoff]. An unconnected input inlet reads zeros. One outlet.
fn resolve_lop_sig(
    patch: &Patch,
    src: &pdparse::Node,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Signal, Diag> {
    let mut ins: Vec<Option<Signal>> = Vec::with_capacity(2);
    for k in 0..2 {
        let connected = patch
            .edges
            .iter()
            .any(|e| e.dst_node == src.index && e.dst_inlet == InletIdx::new(k));
        ins.push(Some(if connected {
            resolve_signal(
                patch,
                src.index.untyped(),
                InletIdx::new(k),
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )?
        } else {
            Signal::Sig(pd_slop_key(src.index.untyped(), InletIdx::new(k)), 0.0)
        }));
    }
    let slot = match lops_order
        .iter()
        .position(|(ni, _, _)| *ni == src.index.untyped())
    {
        Some(i) => i,
        None => {
            lops_order.push((src.index.untyped(), 0.0, FilterKind::PdLopSig));
            lops_order.len() - 1
        }
    };
    Ok(Signal::CFilt(
        node_key(src.index.untyped()),
        src.index.untyped(),
        slot,
        FilterKind::PdLopSig,
        OutletIdx::new(0),
        ins,
    ))
}

/// libpd / pdlang mode `slop~` (vanilla Pd's `slop_tilde_perform`, `FilterKind::PdSlop` through `Signal::CFilt`), after
/// [`pd_slop_inlets`]: each of the six signal inlets is its connected signal or its scalar ([`pd_slop_scalar`], a
/// constant for the whole run). One outlet.
fn resolve_slop(
    patch: &Patch,
    edge: &pdparse::Edge,
    src: &pdparse::Node,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Signal, Diag> {
    if let Some(e) = patch.edges.iter().find(|e| {
        e.dst_node == src.index
            && e.dst_inlet >= InletIdx::new(SLOP_INLETS)
            && !sigmeth_edge(patch, e)
    }) {
        return Err(diag!(
            "slop~ (node {}) inlet {} is connected (from node {}); slop~ has {} signal inlets",
            src.index,
            e.dst_inlet,
            e.src_node,
            SLOP_INLETS
        )
        .at_node(src.index, "slop~"));
    }
    if edge.src_outlet != OutletIdx::new(0) {
        return Err(diag!(
            "slop~ (node {}) outlet {} is connected; slop~ has one outlet",
            src.index,
            edge.src_outlet
        )
        .at_node(src.index, "slop~"));
    }
    let mut ins: Vec<Option<Signal>> = Vec::with_capacity(SLOP_INLETS);
    for k in 0..SLOP_INLETS {
        let connected = patch
            .edges
            .iter()
            .any(|e| e.dst_node == src.index && e.dst_inlet == InletIdx::new(k));
        ins.push(Some(if connected {
            resolve_signal(
                patch,
                src.index.untyped(),
                InletIdx::new(k),
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )?
        } else {
            Signal::Sig(
                pd_slop_key(src.index.untyped(), InletIdx::new(k)),
                pd_slop_scalar(src, k),
            )
        }));
    }
    let slot = match lops_order
        .iter()
        .position(|(ni, _, _)| *ni == src.index.untyped())
    {
        Some(i) => i,
        None => {
            lops_order.push((src.index.untyped(), 0.0, FilterKind::PdSlop));
            lops_order.len() - 1
        }
    };
    Ok(Signal::CFilt(
        node_key(src.index.untyped()),
        src.index.untyped(),
        slot,
        FilterKind::PdSlop,
        OutletIdx::new(0),
        ins,
    ))
}

/// hvcc's `tabread~` / `tabread4~` (libs/pd/tabread~.pd, tabread4~.pd) over a table nothing writes, `n` = its hvcc length (the
/// loadbang `table $1 size` query, `hTable_getSize` = the length under HV_SIMD_NONE):
/// * `tabread~`: `min~` (n - 1) -> `max~ 0` -> `__cast~fi` -> `__tabread~if`: `b[(int) fmaxf(fminf(x, n - 1), 0)]`.
/// * `tabread4~`: `min~` (n - 2) -> `max~ 0` = c; `__floor~f` = f; `__cast~fi` = i; `__tabread~if` at i (a) and at
///   `__add~i` 1 of it (b1); out = a + (b1 - a) * (c - f), whose `*~` hvcc's fma_replacement fuses into the `+~`
///   (HeavyGraph.py:693-741, it recurses into the abstraction): `fmaf(b1 - a, c - f, a)`.
///
/// Built from the existing nodes: the clamp is `Signal::Min` / `Max` (`llvm.minnum` / `maxnum` = fminf / fmaxf), the
/// read a pd-mode `Signal::TabRead` of an in-range integral index (Pd's truncation and clamp are the identity there;
/// at `n = 1` it reads `b[0]` where hvcc reads hTable_init's cleared `b[1]`, which `c - f = 0` multiplies away).
///
/// `tabosc4~` (libs/pd/tabosc4~.pd, n >= 2): its `phasor` (the node's inlet 0 here, the `phasor~` the front end split
/// off) -> `*~` (n - 2) (a loadbang `table $1 size` -> `- 2` into the right inlet) = c, then tabread4~'s chain without
/// the clamp: `__floor~f`, `__cast~fi`, `__tabread~if` at i and at `__add~i` of `__var_k~i 1`, the `-~` / `*~` / `+~`
/// interpolation fused into one fmaf (the `*~` has one connection per inlet and feeds only the `+~`). The phasor's
/// output is in [0, 1), so c is in [0, n - 2] and i + 1 <= n - 1: tabread4~'s clamp would be the identity.
fn resolve_hv_tabread(
    patch: &Patch,
    src: &pdparse::Node,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Signal, Diag> {
    // A table control `tabwrite` boxes write at run time is in the hvcc queue's cells (`QueuePlan::mtabs`, keyed by
    // its loader-resolved name): the reader reads them (eval.rs `Signal::TabRead`, `tabsig::mtab_buf`), so a write is
    // seen from the sample after its delivery, as hvcc's `__tabread~if` reads the HvTable `cTabwrite` writes.
    let tname = match src.args.first() {
        Some(pdparse::Arg::Sym(s)) => s.as_str(),
        _ => "",
    };
    let cells = srp
        .ctl
        .as_ref()
        .and_then(|c| c.queue.as_ref())
        .is_some_and(|q| q.mtabs.iter().any(|(t, _, _)| t == tname));
    let (data, writer) = tabsig::hv_table(patch, src, cells)?;
    // A table a message-driven hvcc-mode tabwrite~ writes is read from its run-time slot.
    let slot = writer.map(|w| {
        match lops_order
            .iter()
            .position(|(ni, _, k)| *ni == w && *k == FilterKind::PdTab)
        {
            Some(i) => i,
            None => {
                lops_order.push((w, 0.0, FilterKind::PdTab));
                lops_order.len() - 1
            }
        }
    });
    let n = data.len() as f64;
    let osc = src.name == "tabosc4~";
    let interp = osc || src.name == "tabread4~";
    let x = if srp
        .inlet_order
        .edges(src.index.untyped(), InletIdx::new(0))
        .is_empty()
    {
        // hvcc's unconnected `inlet~` reads its zero buffer.
        Signal::Sig(zero_inlet_key(src.index.untyped()), 0.0)
    } else {
        resolve_signal(
            patch,
            src.index.untyped(),
            InletIdx::new(0),
            oscs_order,
            lops_order,
            noises_order,
            srp,
        )?
    };
    let k = |j| hv_tab_key(src.index.untyped(), j);
    // One constant global per table (`table_global` keys it by name), apart from any pd-mode name; a cell table keeps
    // its own name, the key `mtab_buf` finds its cells by.
    let gname = match src.args.first() {
        Some(pdparse::Arg::Sym(s)) if cells => s.clone(),
        Some(pdparse::Arg::Sym(s)) => format!("hv.{}", s),
        _ => String::new(),
    };
    let ts = || tabsig::TabSig {
        interp: false,
        name: gname.clone(),
        data: data.clone(),
        slot,
        alts: Vec::new(),
    };
    let hi = if interp { n - 2.0 } else { n - 1.0 };
    let c = if osc {
        Signal::Mul(k(0), Rc::new(x), BinRight::Scalar(hi))
    } else {
        let lo = Signal::Min(k(0), Rc::new(x), BinRight::Scalar(hi));
        Signal::Max(k(1), Rc::new(lo), BinRight::Scalar(0.0))
    };
    if !interp {
        return Ok(Signal::TabRead(
            node_key(src.index.untyped()),
            Box::new(ts()),
            Rc::new(c),
            None,
        ));
    }
    let f = Signal::Floor(k(2), Rc::new(c.clone()));
    let a = Signal::TabRead(k(3), Box::new(ts()), Rc::new(f.clone()), None);
    let f1 = Signal::Add(k(4), Rc::new(f.clone()), BinRight::Scalar(1.0));
    let b1 = Signal::TabRead(k(5), Box::new(ts()), Rc::new(f1), None);
    let d = Signal::Sub(k(6), Rc::new(b1), BinRight::Signal(Rc::new(a.clone())));
    let fr = Signal::Sub(k(7), Rc::new(c), BinRight::Signal(Rc::new(f)));
    Ok(Signal::Fma(
        node_key(src.index.untyped()),
        Rc::new(d),
        BinRight::Signal(Rc::new(fr)),
        BinRight::Signal(Rc::new(a)),
    ))
}

/// The pd-mode table readers: `tabread~`, `tabread4~`, `tabosc4~` and `tabplay~` (`resolve_edge`'s arms; libpd /
/// pdlang mode only).
fn resolve_table(
    patch: &Patch,
    src: &pdparse::Node,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Signal, Diag> {
    match src.name.as_str() {
        // libpd / pdlang mode reads a read-only table as vanilla Pd does
        // (eval/tabsig.rs); hvcc mode keeps the walk's unknown-class refusal below.
        "tabread~" | "tabread4~" => {
            // A table a control `tabwrite` / `array set` writes at run time (the queue
            // plan's `mtabs`) is read from its queue cells (eval.rs `Signal::TabRead`, `tabsig::mtab_buf`).
            let mtabs: &[(String, u32, u32)] = srp
                .ctl
                .as_ref()
                .and_then(|c| c.queue.as_ref())
                .map(|q| q.mtabs.as_slice())
                .unwrap_or(&[]);
            // The narrowed `set` candidate list the control layer computed, the single
            // source of truth codegen's reader `alts` read (`QueuePlan::tabsel_names`), so a candidate outside the
            // reader's id range is not resolved (and not refused for a tabwrite~ / resize outside the range).
            let tabsel_names: &[(usize, Vec<String>)] = srp
                .ctl
                .as_ref()
                .and_then(|c| c.queue.as_ref())
                .map(|q| q.tabsel_names.as_slice())
                .unwrap_or(&[]);
            let (data, writer, alts) = tabsig::pd_table_w(patch, src, mtabs, tabsel_names)?;
            // A table a message-driven tabwrite~ writes is read from its run-time slot.
            // `writer` carries the slot discriminator (0: the writer's own table, `k + 1`: a
            // table the writer `set`-re-targets at), so a reader of a `set`-written candidate reads that slot.
            let slot = writer.map(|(w, disc)| {
                match lops_order
                    .iter()
                    .position(|(ni, d, k)| *ni == w && *d == disc && *k == FilterKind::PdTab)
                {
                    Some(i) => i,
                    None => {
                        lops_order.push((w, disc, FilterKind::PdTab));
                        lops_order.len() - 1
                    }
                }
            });
            let interp = src.name == "tabread4~";
            let zero = || Signal::Sig(zero_inlet_key(src.index.untyped()), 0.0);
            let inlet = |k: usize,
                         oscs_order: &mut Vec<(usize, f64)>,
                         lops_order: &mut Vec<(usize, f32, FilterKind)>,
                         noises_order: &mut Vec<usize>| {
                if srp
                    .inlet_order
                    .edges(src.index.untyped(), InletIdx::new(k))
                    .iter()
                    .all(|&i| {
                        patch
                            .node(patch.edges[i].src_node)
                            .map(|s| pdlang_control::control::pd_sigset_box(patch, s))
                            .unwrap_or(false)
                    })
                {
                    Ok(zero())
                } else {
                    resolve_signal(
                        patch,
                        src.index.untyped(),
                        InletIdx::new(k),
                        oscs_order,
                        lops_order,
                        noises_order,
                        srp,
                    )
                }
            };
            let x = inlet(0, oscs_order, lops_order, noises_order)?;
            let onset = if interp {
                Some(Rc::new(inlet(1, oscs_order, lops_order, noises_order)?))
            } else {
                None
            };
            Ok(Signal::TabRead(
                node_key(src.index.untyped()),
                Box::new(tabsig::TabSig {
                    interp,
                    name: match src.args.first() {
                        Some(pdparse::Arg::Sym(s)) => s.clone(),
                        _ => String::new(),
                    },
                    data,
                    slot,
                    alts,
                }),
                Rc::new(x),
                onset,
            ))
        }
        // libpd / pdlang mode's `tabosc4~` as vanilla Pd computes it
        // (eval/tabsig.rs), over a read-only table or one a message-driven tabwrite~ writes (readers first).
        "tabosc4~" => {
            // Over a table a control object writes at run time, the queue's cells.
            let mtabs: &[(String, u32, u32)] = srp
                .ctl
                .as_ref()
                .and_then(|c| c.queue.as_ref())
                .map(|q| q.mtabs.as_slice())
                .unwrap_or(&[]);
            let (data, writer) = tabsig::pd_tabosc(patch, src, mtabs)?;
            let slot_of = |lops_order: &mut Vec<(usize, f32, FilterKind)>,
                           ni: usize,
                           disc: f32,
                           k: FilterKind| {
                match lops_order
                    .iter()
                    .position(|(n, d, kk)| *n == ni && *d == disc && *kk == k)
                {
                    Some(i) => i,
                    None => {
                        lops_order.push((ni, disc, k));
                        lops_order.len() - 1
                    }
                }
            };
            // `writer` carries the candidate slot discriminator.
            let tslot = writer.map(|(w, disc)| slot_of(lops_order, w, disc, FilterKind::PdTab));
            let freq = if srp
                .inlet_order
                .edges(src.index.untyped(), InletIdx::new(0))
                .is_empty()
            {
                Signal::Sig(zero_inlet_key(src.index.untyped()), 0.0)
            } else {
                resolve_signal(
                    patch,
                    src.index.untyped(),
                    InletIdx::new(0),
                    oscs_order,
                    lops_order,
                    noises_order,
                    srp,
                )?
            };
            let slot = slot_of(lops_order, src.index.untyped(), 0.0, FilterKind::PdTabOsc);
            Ok(Signal::TabOsc(
                node_key(src.index.untyped()),
                slot,
                Box::new(tabsig::TabSig {
                    interp: true,
                    name: match src.args.first() {
                        Some(pdparse::Arg::Sym(s)) => s.clone(),
                        _ => String::new(),
                    },
                    data,
                    slot: tslot,
                    alts: Vec::new(),
                }),
                Rc::new(freq),
            ))
        }
        // libpd / pdlang mode's `tabplay~` as vanilla Pd computes it
        // (eval/tabsig.rs), over a read-only table or one a message-driven tabwrite~ writes (readers first).
        "tabplay~" => {
            // Over a table a control object writes at run time, the queue's cells.
            let mtabs: &[(String, u32, u32)] = srp
                .ctl
                .as_ref()
                .and_then(|c| c.queue.as_ref())
                .map(|q| q.mtabs.as_slice())
                .unwrap_or(&[]);
            let (data, writer) = tabsig::pd_tabplay(patch, src, mtabs)?;
            let slot_of = |lops_order: &mut Vec<(usize, f32, FilterKind)>,
                           ni: usize,
                           disc: f32,
                           k: FilterKind| {
                match lops_order
                    .iter()
                    .position(|(n, d, kk)| *n == ni && *d == disc && *kk == k)
                {
                    Some(i) => i,
                    None => {
                        lops_order.push((ni, disc, k));
                        lops_order.len() - 1
                    }
                }
            };
            // `writer` carries the candidate slot discriminator.
            let tslot = writer.map(|(w, disc)| slot_of(lops_order, w, disc, FilterKind::PdTab));
            let slot = slot_of(lops_order, src.index.untyped(), 0.0, FilterKind::PdTabPlay);
            Ok(Signal::TabPlay(
                node_key(src.index.untyped()),
                slot,
                Box::new(tabsig::TabSig {
                    interp: false,
                    name: match src.args.first() {
                        Some(pdparse::Arg::Sym(s)) => s.clone(),
                        _ => String::new(),
                    },
                    data,
                    slot: tslot,
                    alts: Vec::new(),
                }),
            ))
        }
        // libpd / pdlang mode's `tabreceive~` over a read-only patch table or one a control object writes at run time
        // (eval/tabsig.rs `pd_tabrecv`; the latter read from its queue cells, `mtab_buf`): the table's first 64 points
        // (a reblocked canvas's `N`) by the sample's index in Pd's block; with no argument Pd's empty array name
        // outputs zeros.
        "tabreceive~" => {
            let mtabs: &[(String, u32, u32)] = srp
                .ctl
                .as_ref()
                .and_then(|c| c.queue.as_ref())
                .map(|q| q.mtabs.as_slice())
                .unwrap_or(&[]);
            Ok(match tabsig::pd_tabrecv(patch, src, mtabs)? {
                None => Signal::Sig(node_key(src.index.untyped()), 0.0),
                // A message-driven `tabwrite~` writes the table after this receiver in Pd's DSP order (`tabw_writer`
                // checked it), so the receiver copies the table as it stood at the tick's start, which the writer's
                // staged writes leave until the tick's end: the writer's slot read at the sample's place in the tick,
                // `tabread~` at that index (the table has at least a block of points, so no index is clamped).
                Some((data, _, Some((w, disc)))) => {
                    let slot = match lops_order
                        .iter()
                        .position(|(ni, d, k)| *ni == w && *d == disc && *k == FilterKind::PdTab)
                    {
                        Some(i) => i,
                        None => {
                            lops_order.push((w, disc, FilterKind::PdTab));
                            lops_order.len() - 1
                        }
                    };
                    Signal::TabRead(
                        node_key(src.index.untyped()),
                        Box::new(tabsig::TabSig {
                            interp: false,
                            name: match src.args.first() {
                                Some(pdparse::Arg::Sym(s)) => s.clone(),
                                _ => String::new(),
                            },
                            data,
                            slot: Some(slot),
                            alts: Vec::new(),
                        }),
                        Rc::new(Signal::Sig(tabsig::TABRECV_TICK_KEY, 0.0)),
                        None,
                    )
                }
                Some((data, sender, None)) => {
                    // A `tabsend~` writes the table once a tick at its place in Pd's DSP order: before the receiver,
                    // the receiver copies this tick's flushed input; after it, the one stored a tick ago.
                    let feed = match sender.and_then(|s| patch.node(NodeId::from_untyped(s))) {
                        None => TabFeed::Table,
                        Some(s) => {
                            if tabsig::tabsend_runs_first(patch, src, s)? {
                                TabFeed::Direct(Rc::new(resolve_tabsend_input(
                                    patch,
                                    s,
                                    oscs_order,
                                    lops_order,
                                    noises_order,
                                    srp,
                                )?))
                            } else {
                                // A region's receiver reads the window's ring of its own canvas (`unit/region.rs`
                                // `tab_rings`); a canvas of 64 the patch's block ring.
                                match tabsig::tabrecv_block(patch, src) {
                                    Ok(64) | Err(_) => {
                                        srp.tab_ring(src.index.untyped(), s.index.untyped(), &data)
                                    }
                                    Ok(_) => super::unit::region::ring_refusal(patch, src)?,
                                }
                                TabFeed::Ring
                            }
                        }
                    };
                    Signal::TabRecv(
                        node_key(src.index.untyped()),
                        Box::new(tabsig::TabSig {
                            interp: false,
                            name: match src.args.first() {
                                Some(pdparse::Arg::Sym(s)) => s.clone(),
                                _ => String::new(),
                            },
                            data,
                            slot: None,
                            alts: Vec::new(),
                        }),
                        feed,
                        tabsig::tabrecv_block(patch, src).unwrap_or(64),
                    )
                }
            })
        }
        _ => unreachable!("resolve_edge sends only pd-mode table classes to resolve_table"),
    }
}

/// The range maps `clip~` and `wrap~` (`resolve_edge`'s arms).
fn resolve_range(
    patch: &Patch,
    src: &pdparse::Node,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Signal, Diag> {
    match src.name.as_str() {
        "clip~" => {
            // `clip~` is hvcc's first COMPOSITE abstraction. It is
            // NOT a new lowering kind: it EXPANDS to the two proven `min~` / `max~`
            // comparison arms. hvcc's real body (pd2hv/libs/pd/clip~.pd) is
            //     inlet~ -> min~ $2 -> max~ $1 -> outlet~
            // with `@hv_arg $1 lower_threshold float 0` and
            //      `@hv_arg $2 upper_threshold float 1`
            // i.e. clip(x, lo, hi) = max(min(x, hi), lo) — `min~` (UPPER) is applied
            // FIRST, `max~` (LOWER) second. VERIFIED against the real patch:
            // this differs from min(max(x,lo),hi) exactly when lo > hi, where hvcc
            // yields `lo`; hvcc mode matches hvcc's nesting, not the textbook one. The
            // pd modes build Pd's own `CLIP_DO` (`Signal::PdClip`) instead (below).
            //
            // Only the hardcoded clip~ expansion — NO general sub-canvas /
            // abstraction / $N / inlet-outlet loader.
            //
            // The two CONTROL inlets (1 = lower, 2 = upper) retune the bounds at run time. The front end rewrites the
            // shape it can drive (`expand_clip_controls`): in hvcc mode into the `min~` / `max~` pair, in the pd modes
            // into a message-driven `sig~` per bound whose argument here is [`PD_CLIP_CELL`]. Any other connection
            // into them (a signal, a message the rewrite left) is an honest hard error, never silently ignored.
            let pd = patch.compat.rules().signal_inlet_rule() == SignalInletRule::Pd;
            let cell = |i: usize| {
                pd && matches!(src.args.get(i), Some(pdparse::Arg::Sym(s)) if s == PD_CLIP_CELL)
            };
            if let Some(e) = patch.edges.iter().find(|e| {
                e.dst_node == src.index
                    && e.dst_inlet >= InletIdx::new(1)
                    && !(e.dst_inlet <= InletIdx::new(2) && cell(e.dst_inlet.index() - 1))
            }) {
                return Err(diag!(
                    "clip~ (node {}) control inlet {} is connected (from node {}); runtime \
                     bound changes are out of the signal-graph scope",
                    src.index,
                    e.dst_inlet,
                    e.src_node
                )
                .at_node(src.index, "clip~")
                .code(Code::MessageIntoSignal));
            }
            // $1 = lower (default 0), $2 = upper (default 1), per hvcc's @hv_arg
            // defaults; a missing arg takes its default independently (clip~ 0.2
            // -> lower 0.2, upper 1). In hvcc mode a symbol arg makes its `min~` / `max~` a
            // two-signal binop whose unconnected right inlet reads the zero buffer (`__hv_zero_f`
            // in hvcc's generated C), so that bound is 0. In the pd modes a non-numeric arg is a
            // hard error.
            let bound = |i: usize, default: f64, what: &str| -> Result<f64, Diag> {
                match src.args.get(i) {
                    None => Ok(default),
                    Some(pdparse::Arg::Sym(_)) if !pd => Ok(0.0),
                    // hvcc's `__hv_var_k_f(.., <repr>f, ..)` literal.
                    Some(a) => a.as_num().map(|v| arg_f32(v) as f64).ok_or_else(|| {
                        diag!("clip~ (node {}) {} arg is not a number", src.index, what)
                            .at_node(src.index, "clip~")
                            .code(Code::BadArgument)
                            .arg_not_a_number()
                    }),
                }
            };
            // Vanilla Pd's `clip~` takes both bounds from `A_DEFFLOAT` arguments, so a missing one is 0 (`src/d_math.c:26`,
            // `clip_new`): the pd modes follow it, hvcc's abstraction has the upper default 1. A bound whose argument
            // is [`PD_CLIP_CELL`] is the value cell of the `sig~` on its inlet.
            let lo = if cell(0) {
                0.0
            } else {
                bound(0, 0.0, "lower ($1)")?
            };
            let hi = if cell(1) {
                0.0
            } else {
                bound(1, if pd { 0.0 } else { 1.0 }, "upper ($2)")?
            };
            let input = resolve_signal(
                patch,
                src.index.untyped(),
                InletIdx::new(0),
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )?;
            // The pd modes: Pd's `CLIP_DO` (`Signal::PdClip`, libpd's compare-and-select) for every `clip~`. The nest
            // below differs from it where the bounds are out of order (the nest gives `lo`, Pd `hi` for a sample at or
            // over `lo`), for a NaN (Pd gives `lo`, `maxnum` its other operand) and for a zero sample at a zero bound
            // (Pd keeps the sample's sign or takes the bound's, `minnum` / `maxnum` may give either); and on the
            // Cortex-M4F, which has no min / max instruction, the nest is a newlib `fminf` / `fmaxf` call per sample.
            // pdlang mode marks the compares and selects `nnan nsz` (`minmax-nm`), which keeps the out-of-order bounds'
            // value and lets the Cortex-M7 use `vminnm` / `vmaxnm` where LLVM can prove the select is one.
            if pd {
                let mut operand = |i: usize, v: f64| -> Result<BinRight, Diag> {
                    if !cell(i) {
                        return Ok(BinRight::Scalar(v));
                    }
                    let s = resolve_signal(
                        patch,
                        src.index.untyped(),
                        InletIdx::new(i + 1),
                        oscs_order,
                        lops_order,
                        noises_order,
                        srp,
                    )?;
                    Ok(BinRight::Signal(Rc::new(s)))
                };
                let l = operand(0, lo)?;
                let h = operand(1, hi)?;
                let nm = patch.compat.rules().faster_kernel(FasterKernel::MinmaxNm);
                return Ok(Signal::PdClip(
                    node_key(src.index.untyped()),
                    Rc::new(input),
                    l,
                    h,
                    nm,
                ));
            }
            // Inner `min~ $2` gets a SYNTHETIC memo key distinct from the clip~
            // node's own index (which the outer `max~ $1` — the clip~ output —
            // keeps), so eval_node's per-node cache holds the two expanded
            // values separately.
            let inner_min = Signal::Min(
                clip_inner_key(src.index.untyped()),
                Rc::new(input),
                BinRight::Scalar(hi),
            );
            Ok(Signal::Max(
                node_key(src.index.untyped()),
                Rc::new(inner_min),
                BinRight::Scalar(lo),
            ))
        }
        "wrap~" => {
            // `wrap~` is hvcc's second COMPOSITE abstraction. hvcc's
            // real body (pd2hv/libs/pd/wrap~.pd), VERIFIED:
            //     0 inlet~, 1 pd @hv_obj __floor~f, 2 -~ (no arg), 3 outlet~
            //     connect 0->1:0, 0->2:0, 1->2:1, 2->3:0
            // i.e. wrap(x) = x - floor(x): the SAME input fans into the floor AND
            // the LEFT (minuend) inlet of a two-signal `-~`. Lowered as the
            // hardcoded expansion `Sub(wrap, input, Floor(inner, input))` — NO
            // general abstraction loader.
            //
            // The abstraction has exactly ONE inlet (`inlet~`), so an edge into
            // any other wrap~ inlet is an honest hard error.
            if let Some(e) = patch
                .edges
                .iter()
                .find(|e| e.dst_node == src.index && e.dst_inlet != InletIdx::new(0))
            {
                return Err(diag!(
                    "wrap~ (node {}) inlet {} is connected (from node {}); hvcc's wrap~ \
                     has a single signal inlet (0)",
                    src.index,
                    e.dst_inlet,
                    e.src_node
                )
                .at_node(src.index, "wrap~")
                .code(Code::HvccPort));
            }
            // Creation args are IGNORED, matching hvcc: wrap~.pd declares no
            // `@hv_arg` and uses no `$N`, and hvcc was MEASURED to compile
            // `wrap~ 5` / `wrap~ 3 7` and render them identically (inf dB) to a
            // no-arg `wrap~`. So `src.args` is not read.
            //
            // The input is resolved ONCE; the tree is cloned into both uses, but
            // evaluation is memoised by the input's node index, so it is LOWERED
            // once per sample — a phasor~ feeding wrap~ advances once.
            let input = resolve_signal(
                patch,
                src.index.untyped(),
                InletIdx::new(0),
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )?;
            let floor = Signal::Floor(wrap_inner_key(src.index.untyped()), Rc::new(input.clone()));
            Ok(Signal::Sub(
                node_key(src.index.untyped()),
                Rc::new(input),
                BinRight::Signal(Rc::new(floor)),
            ))
        }
        _ => unreachable!("resolve_edge sends only clip~ / wrap~ to resolve_range"),
    }
}

/// hvcc's composite filters `lop~`, `hip~` and `bp~` (`resolve_edge`'s arms).
fn resolve_simple_filter(
    patch: &Patch,
    src: &pdparse::Node,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Signal, Diag> {
    match src.name.as_str() {
        "lop~" => {
            // `lop~ <f>` is hvcc's third COMPOSITE abstraction and
            // the first STATEFUL one. hvcc's real body (pd2hv/libs/pd/lop~.pd),
            // VERIFIED:
            //   @hv_arg $1 fc float 22050
            //   control: loadbang -> t a a -> f $1 -> pd hz2rad -> clip 0 1 -> t a a
            //     hz2rad = fc * (6.28319 / samplerate~)   (all f32 control binops)
            //     clip 0 1 = max(min(x, 1), 0)            (hvcc emits MIN then MAX)
            //     t a a: right (first) -> - 1 -> sig~ -> __rpole~f inlet 1 (b = k-1)
            //            left          -> *~ inlet 1 (k)
            //   signal: inlet~ -> *~ -> pd @hv_obj __rpole~f -> outlet~
            // Lowered as the hardcoded expansion `RPole(lop, slot, input)` whose
            // eval is `y = (x*k) - b*ym` — NO general abstraction loader, NO real
            // control objects: the loadbang/f/hz2rad/clip/t/- chain is folded into
            // the entry-block constants k, b (computed from the runtime sr, in
            // hvcc's f32 order). hvcc schedules the loadbang at timestamp 0 and
            // processes it before the first sample, so k/b are in effect from
            // sample 0 (no first-block transient) — matched by init-time constants.
            //
            // Inlet 1 is a CONTROL inlet (runtime cutoff) — out of scope, so any
            // edge into an inlet other than 0 is an honest hard error.
            // Except cutoff edges into a lop~ the run-time queue
            // drives (its plan holds the gain / b cells).
            let q_lop = q_lop_driven(srp, src.index.untyped());
            // libpd / pdlang mode: a signal connection into the cutoff inlet is Pd's signal-cutoff lop~.
            let sig_cutoff = lop_has_signal_cutoff(patch, src.index.untyped());
            // libpd / pdlang mode: a lowered `clear` (its carrier into inlet 2, read by the constant-cutoff kernel).
            if let Some(e) = patch
                .edges
                .iter()
                .find(|e| e.dst_node == src.index && sigmeth_edge(patch, e))
            {
                if sig_cutoff {
                    return Err(diag!(
                        "lop~ (node {}) `clear` (from node {}) with a signal cutoff is not supported (Pd sets the \
                         filter's state to 0)",
                        src.index, e.src_node
                    ).at_node(src.index, "lop~"));
                }
            }
            if let Some(e) = patch.edges.iter().find(|e| {
                e.dst_node == src.index
                    && e.dst_inlet != InletIdx::new(0)
                    && !((q_lop || sig_cutoff) && e.dst_inlet == InletIdx::new(1))
                    && !sigmeth_edge(patch, e)
            }) {
                return Err(diag!(
                    "lop~ (node {}) inlet {} is connected (from node {}); runtime cutoff \
                     changes (control inlet 1) are out of the signal-graph scope",
                    src.index,
                    e.dst_inlet,
                    e.src_node
                )
                .at_node(src.index, "lop~")
                .code(Code::MessageIntoSignal));
            }
            if sig_cutoff {
                return resolve_lop_sig(patch, src, oscs_order, lops_order, noises_order, srp);
            }
            // hvcc mode, a symbol cutoff: hvcc's never-fired chain (`resolve_hv_sym_filter`).
            if let Some(s) =
                resolve_hv_sym_filter(patch, src, oscs_order, lops_order, noises_order, srp)?
            {
                return Ok(s);
            }
            // $1 = cutoff fc, default 22050 (hvcc `@hv_arg $1 fc float 22050`); any
            // other non-numeric arg is a hard error. hvcc's fc is a C `float`
            // (`cVar_init_f(.., <fc>f)`), so round through f32.
            // Under -fcompat=libpd / pdlang, Pd's own lop~ (`FilterKind::PdLop`): its
            // cutoff is the A_DEFFLOAT creation arg, default 0 (d_filter.c:155-163, 237-238).
            let pd = patch.compat.rules().kernels() == Kernels::Pd;
            let fc = match src.args.first() {
                None if pd => 0.0f32,
                None => 22050.0f32,
                Some(a) => arg_f32(a.as_num().ok_or_else(|| {
                    diag!("lop~ (node {}) cutoff arg is not a number", src.index)
                        .at_node(src.index, "lop~")
                        .code(Code::BadArgument)
                        .arg_not_a_number()
                })?),
            };
            let kind = if pd {
                FilterKind::PdLop
            } else {
                FilterKind::Lop
            };
            let input = resolve_signal(
                patch,
                src.index.untyped(),
                InletIdx::new(0),
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )?;
            // One f32 state slot per lop~ node, interned in first-encounter order.
            let slot = match lops_order
                .iter()
                .position(|(ni, _, _)| *ni == src.index.untyped())
            {
                Some(i) => i,
                None => {
                    lops_order.push((src.index.untyped(), fc, kind));
                    lops_order.len() - 1
                }
            };
            Ok(Signal::RPole(
                node_key(src.index.untyped()),
                slot,
                Rc::new(input),
            ))
        }
        "hip~" => {
            // `hip~ <f>` is hvcc's fourth COMPOSITE abstraction and
            // the second STATEFUL one. hvcc's real body (pd2hv/libs/pd/hip~.pd),
            // VERIFIED incl. hvcc's generated C:
            //   @hv_arg $1 fc float 0
            //   control: loadbang -> t a a: right (first) -> samplerate~ -> `/` right;
            //     left -> f $1 -> max 1 -> * 6.28319 -> `/`  => w = (max(fc,1)*6.28319)/sr
            //     -> msg `1 $1` -> `-` (= 1 - w) -> clip 0 1 (MIN then MAX) = c -> t a a:
            //       right (first) -> + 1 -> * 0.5 -> *~ right (g)
            //       left          -> * -1 -> sig~ -> __rpole~f inlet 1 (b = -c)
            //   signal: inlet~ -> __rpole~f -> rzero~ (a = sig~ 1) -> *~ g -> outlet~
            // Lowered as the hardcoded expansion
            //   HipGain(hip, slot, RZero(k0, slot, RPole(k1, slot, input)))
            // — NO general abstraction loader, NO real control objects: the chain
            // is folded into init-time constants b, g (runtime sr, hvcc's f32 order).
            //
            // Inlet 1 is a CONTROL inlet (runtime cutoff) — out of scope, so any
            // edge into an inlet other than 0 is an honest hard error.
            // Except cutoff edges into a hip~ the run-time queue drives ([L2]).
            let q_hip = q_lop_driven(srp, src.index.untyped());
            if let Some(e) = patch.edges.iter().find(|e| {
                e.dst_node == src.index
                    && e.dst_inlet != InletIdx::new(0)
                    && !(q_hip && e.dst_inlet == InletIdx::new(1))
                    && !sigmeth_edge(patch, e)
            }) {
                return Err(diag!(
                    "hip~ (node {}) inlet {} is connected (from node {}); runtime cutoff \
                     changes (control inlet 1) are out of the signal-graph scope",
                    src.index,
                    e.dst_inlet,
                    e.src_node
                )
                .at_node(src.index, "hip~")
                .code(Code::MessageIntoSignal));
            }
            // hvcc mode, a symbol cutoff: hvcc's never-fired chain (`resolve_hv_sym_filter`).
            if let Some(s) =
                resolve_hv_sym_filter(patch, src, oscs_order, lops_order, noises_order, srp)?
            {
                return Ok(s);
            }
            // $1 = cutoff fc, default 0 (hvcc `@hv_arg $1 fc float 0`; `max 1` then
            // limits it to 1 Hz — NOT a passthrough); any other non-numeric => hard error.
            // hvcc's fc is a C `float` (`cVar_init_f(.., <fc>f)`): round through f32.
            let fc = match src.args.first() {
                None => 0.0f32,
                Some(a) => arg_f32(a.as_num().ok_or_else(|| {
                    diag!("hip~ (node {}) cutoff arg is not a number", src.index)
                        .at_node(src.index, "hip~")
                        .code(Code::BadArgument)
                        .arg_not_a_number()
                })?),
            };
            let input = resolve_signal(
                patch,
                src.index.untyped(),
                InletIdx::new(0),
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )?;
            if patch.compat.rules().kernels() == Kernels::Pd {
                // Under -fcompat=libpd / pdlang, Pd's own hip~ (`FilterKind::PdHip`), one
                // kernel on the input (eval.rs `Signal::HipGain`); the cutoff default is 0 as in hvcc.
                let slot = match lops_order
                    .iter()
                    .position(|(ni, _, _)| *ni == src.index.untyped())
                {
                    Some(i) => i,
                    None => {
                        lops_order.push((src.index.untyped(), fc, FilterKind::PdHip));
                        lops_order.len() - 1
                    }
                };
                return Ok(Signal::HipGain(
                    node_key(src.index.untyped()),
                    slot,
                    Rc::new(input),
                ));
            }
            // One filter slot (RPole ym + Del1 x1) per hip~, first-encounter order,
            // shared with lop~'s slot table (centralised state allocation).
            let slot = match lops_order
                .iter()
                .position(|(ni, _, _)| *ni == src.index.untyped())
            {
                Some(i) => i,
                None => {
                    lops_order.push((src.index.untyped(), fc, FilterKind::Hip));
                    lops_order.len() - 1
                }
            };
            let rpole = Signal::RPole(hip_inner_key(src.index.untyped(), 1), slot, Rc::new(input));
            let rzero = Signal::RZero(hip_inner_key(src.index.untyped(), 0), slot, Rc::new(rpole));
            Ok(Signal::HipGain(
                node_key(src.index.untyped()),
                slot,
                Rc::new(rzero),
            ))
        }
        "bp~" => {
            // `bp~ <fc> <q>` is hvcc's sixth COMPOSITE abstraction.
            // hvcc's real body (pd2hv/libs/pd/bp~.pd) + its generated C for
            // verbatim test-bp.pd, VERIFIED:
            //   @hv_arg $1 fc float 22050 ; @hv_arg $2 q float 1
            //   signal: inlet~ -> pd @hv_obj biquad (inlet 0) -> outlet~
            //   control (loadbang, folded): b0 -> biquad inlet 1, a1 -> inlet 4,
            //   a2 -> inlet 5; inlets 2/3 (b1, b2) unconnected = 0.
            // Lowered as the hardcoded expansion `Biquad(bp, slot, input)` — NO
            // general abstraction loader, NO real control objects, NO user-facing
            // biquad~: the loadbang chain is folded into init-time coefficients
            // computed from the runtime sr in hvcc's f32 order (bp_coeffs_ir).
            //
            // Inlets 1 (fc) and 2 (q) are CONTROL inlets (runtime retune) — out
            // of scope, so any edge into an inlet other than 0 is a hard error.
            // Except fc edges into a bp~ the run-time queue drives (its plan holds the
            // coefficient cells).
            let q_bp = srp
                .ctl
                .as_ref()
                .and_then(|c| c.queue.as_ref())
                .map(|q| q.bp_cells.iter().any(|(n, _)| *n == src.index.untyped()))
                .unwrap_or(false);
            if let Some(e) = patch.edges.iter().find(|e| {
                e.dst_node == src.index
                    && e.dst_inlet != InletIdx::new(0)
                    && !(q_bp && e.dst_inlet == InletIdx::new(1))
                    && !sigmeth_edge(patch, e)
            }) {
                return Err(diag!(
                    "bp~ (node {}) inlet {} is connected (from node {}); runtime fc/q \
                     changes (control inlets 1, 2) are out of the signal-graph scope",
                    src.index,
                    e.dst_inlet,
                    e.src_node
                )
                .at_node(src.index, "bp~")
                .code(Code::MessageIntoSignal));
            }
            // hvcc mode, a symbol fc or q: hvcc's never-fired chain (`resolve_hv_sym_filter`).
            if let Some(s) =
                resolve_hv_sym_filter(patch, src, oscs_order, lops_order, noises_order, srp)?
            {
                return Ok(s);
            }
            // In libpd / pdlang mode bp~ is Pd's own sigbp (`FilterKind::PdBp`, Pd's creation defaults).
            let pd = patch.compat.rules().kernels() == Kernels::Pd;
            let (fc, _q) = bp_args_mode(src, pd)?;
            // Inlet 0 with NO connection (e.g. a dropped control message): the heavy
            // biquad's inlet 0 reads the ZERO buffer (F19 F21 F22), so the kernel runs on x = 0.
            let input = if patch
                .edges
                .iter()
                .any(|e| e.dst_node == src.index && e.dst_inlet == InletIdx::new(0))
            {
                resolve_signal(
                    patch,
                    src.index.untyped(),
                    InletIdx::new(0),
                    oscs_order,
                    lops_order,
                    noises_order,
                    srp,
                )?
            } else {
                Signal::Sig(zero_inlet_key(src.index.untyped()), 0.0)
            };
            // One filter slot (4 biquad cells) per bp~, first-encounter order,
            // shared with lop~/hip~'s slot table (centralised state allocation).
            let slot = match lops_order
                .iter()
                .position(|(ni, _, _)| *ni == src.index.untyped())
            {
                Some(i) => i,
                None => {
                    let kind = if pd { FilterKind::PdBp } else { FilterKind::Bp };
                    lops_order.push((src.index.untyped(), fc, kind));
                    lops_order.len() - 1
                }
            };
            Ok(Signal::Biquad(
                node_key(src.index.untyped()),
                slot,
                Rc::new(input),
            ))
        }
        _ => unreachable!("resolve_edge sends only lop~ / hip~ / bp~ to resolve_simple_filter"),
    }
}

/// The unary maths and `samphold~`: `abs~`, `exp~`, `q8_sqrt~`, `mtof~`, `dbtopow~`, `dbtorms~`, `ftom~`,
/// `powtodb~`, `rmstodb~`, `samphold~`, `cos~`, `sqrt~`, `rsqrt~` and `q8_rsqrt~` (`resolve_edge`'s arms).
fn resolve_math(
    patch: &Patch,
    src: &pdparse::Node,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Signal, Diag> {
    match src.name.as_str() {
        "abs~" | "exp~" | "q8_sqrt~" => {
            // hvcc SignalMath unary abstractions (see `Signal::Unary`):
            // `inlet~ -> pd @hv_obj __abs~f|__exp~f|__sqrt~f -> outlet~`. ONE
            // signal inlet (0); no `@hv_arg` / `$N`, so creation args are ignored
            // (hvcc measured: `abs~ 5` == `abs~`). An edge
            // into any other inlet is a hard error. Fan-in into inlet 0 is
            // the generic cascade (`resolve_signal`).
            unop_inlet_check(patch, src)?;
            let op = match src.name.as_str() {
                "abs~" => UnOp::Abs,
                "exp~" => UnOp::Exp,
                _ => UnOp::Sqrt,
            };
            let input = resolve_signal(
                patch,
                src.index.untyped(),
                InletIdx::new(0),
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )?;
            Ok(Signal::Unary(
                node_key(src.index.untyped()),
                op,
                Rc::new(input),
            ))
        }
        "mtof~" | "dbtopow~" | "dbtorms~" => {
            // hvcc's `libs/pd/<name>.pd` bodies, over primitives
            // already lowered and proven (`*~ k`, `-~ k`, `exp~`):
            //   mtof~:    x *~ 0.057762265046662 -> exp~ -> *~ 8.175798915643707
            //   dbtopow~: x -~ 100 -> *~ 0.230258509299405 -> exp~
            //   dbtorms~: x -~ 100 -> *~ 0.115129254649702 -> exp~
            // hvcc's generated C for a `samphold~` / `mtof~` probe:
            // `__hv_var_k_f(.., 0.057762265046662f ..); __hv_mul_f; __hv_exp_f;
            // __hv_mul_f(.., 8.175798915643707f)` and `__hv_sub_f(x, 100.0f);
            // __hv_mul_f(.., 0.230258509299405f); __hv_exp_f` — no fma inside (no
            // internal mul feeds an add) and none across the abstraction boundary
            // (an `__graph`, not an `__add~f`/`__mul~f`). Constants are the C
            // float literals (`arg_f32`). ONE signal inlet; args unverified.
            unop_inlet_check(patch, src)?;
            if !src.args.is_empty() {
                return Err(diag!(
                    "{} (node {}) has creation arguments: hvcc's {}.pd declares none and \
                     ignoring them is not verified in pdlang",
                    src.name,
                    src.index,
                    src.name
                )
                .at_node(src.index, &src.name)
                .code(Code::BadArgument));
            }
            let x = resolve_signal(
                patch,
                src.index.untyped(),
                InletIdx::new(0),
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )?;
            if patch.compat.rules().kernels() == Kernels::Pd {
                // libpd / pdlang mode is vanilla Pd's d_math.c perform
                // routine, one `UnOp` (`kernels::pd_acoustic_f32`).
                let op = match src.name.as_str() {
                    "mtof~" => UnOp::PdMtof,
                    "dbtopow~" => UnOp::PdDbtopow,
                    _ => UnOp::PdDbtorms,
                };
                return Ok(Signal::Unary(node_key(src.index.untyped()), op, Rc::new(x)));
            }
            let k = |j: usize| unop_abs_key(src.index.untyped(), j);
            let sc = |v: f64| BinRight::Scalar(arg_f32(v) as f64);
            Ok(match src.name.as_str() {
                "mtof~" => {
                    let m = Signal::Mul(k(0), Rc::new(x), sc(0.057762265046662));
                    let e = Signal::Unary(k(1), UnOp::Exp, Rc::new(m));
                    Signal::Mul(
                        node_key(src.index.untyped()),
                        Rc::new(e),
                        sc(8.175798915643707),
                    )
                }
                nm => {
                    let c = if nm == "dbtopow~" {
                        0.230258509299405
                    } else {
                        0.115129254649702
                    };
                    let d = Signal::Sub(k(0), Rc::new(x), sc(100.0));
                    let m = Signal::Mul(k(1), Rc::new(d), sc(c));
                    Signal::Unary(node_key(src.index.untyped()), UnOp::Exp, Rc::new(m))
                }
            })
        }
        "ftom~" | "powtodb~" | "rmstodb~" => {
            // docs/DESIGN-log2.md §2-§3: hvcc's `libs/pd/<name>.pd`
            // bodies over `max~ 0`, `*~ k`, `+~ k` and the `__log2~f` primitive
            // (`UnOp::Log2`, HV_SIMD_NONE `1.442695040888963f * logf(x)`):
            //   ftom~:    max~ 0 -> *~ 0.122312205855086 -> __log2~f -> *~ 12
            //   powtodb~: max~ 0 -> __log2~f -> *~ 3.010299956639812 -> +~ 100 -> max~ 0
            //   rmstodb~: max~ 0 -> __log2~f -> *~ 6.020599913279624 -> +~ 100 -> max~ 0
            // hvcc's generated process()
            // fuses the internal `*~ k` -> `+~ 100` of powtodb~ / rmstodb~ into ONE
            // `__hv_fma_f(log2, k, 100)`; ftom~'s `*~ 12` stays a mul (no add follows
            // inside the body, and none across the `__graph` boundary — as mtof~).
            // `max~ 0` = `__hv_max_f(x, zero)` = fmaxf(x, 0.0f) (llvm.maxnum.f32).
            log2_family_checks(patch, src)?;
            // libpd / pdlang mode: an unconnected inlet 0 reads Pd's main-inlet scalar, 0 (a message-fed one is a
            // `sig~` by now, `insert_binop_vars`); hvcc mode refused it above.
            let x = if patch.compat.rules().signal_inlet_rule() == SignalInletRule::Pd
                && !patch
                    .edges
                    .iter()
                    .any(|e| e.dst_node == src.index && e.dst_inlet == InletIdx::new(0))
            {
                Signal::Sig(zero_inlet_key(src.index.untyped()), 0.0)
            } else {
                resolve_signal(
                    patch,
                    src.index.untyped(),
                    InletIdx::new(0),
                    oscs_order,
                    lops_order,
                    noises_order,
                    srp,
                )?
            };
            if patch.compat.rules().kernels() == Kernels::Pd {
                // libpd / pdlang mode is vanilla Pd's d_math.c perform
                // routine, one `UnOp` (`kernels::pd_acoustic_f32`).
                let op = match src.name.as_str() {
                    "ftom~" => UnOp::PdFtom,
                    "powtodb~" => UnOp::PdPowtodb,
                    _ => UnOp::PdRmstodb,
                };
                return Ok(Signal::Unary(node_key(src.index.untyped()), op, Rc::new(x)));
            }
            let k = |j: usize| unop_abs_key(src.index.untyped(), j);
            let sc = |v: f64| BinRight::Scalar(arg_f32(v) as f64);
            let m0 = Signal::Max(k(0), Rc::new(x), sc(0.0));
            Ok(match src.name.as_str() {
                "ftom~" => {
                    let m = Signal::Mul(k(1), Rc::new(m0), sc(0.122312205855086));
                    let l = Signal::Unary(k(2), UnOp::Log2, Rc::new(m));
                    Signal::Mul(node_key(src.index.untyped()), Rc::new(l), sc(12.0))
                }
                nm => {
                    let c = if nm == "powtodb~" {
                        3.010299956639812
                    } else {
                        6.020599913279624
                    };
                    let l = Signal::Unary(k(1), UnOp::Log2, Rc::new(m0));
                    let f = Signal::Fma(k(2), Rc::new(l), sc(c), sc(100.0));
                    Signal::Max(node_key(src.index.untyped()), Rc::new(f), sc(0.0))
                }
            })
        }
        "samphold~" => {
            // See `Signal::Samphold`: inlet 0 = x, inlet 1 = the
            // control signal. A message into either plain [inlet~] is
            // dropped (with a warning) by `pdlang_control::control::drop_plain_inlet_messages`.
            if let Some(e) = patch.edges.iter().find(|e| {
                e.dst_node == src.index
                    && e.dst_inlet >= InletIdx::new(2)
                    && !sigmeth_edge(patch, e)
            }) {
                return Err(diag!(
                    "samphold~ (node {}) inlet {} is connected (from node {}); hvcc's samphold~ \
                     has two signal inlets (0 = x, 1 = control)",
                    src.index,
                    e.dst_inlet,
                    e.src_node
                )
                .at_node(src.index, "samphold~")
                .code(Code::HvccPort));
            }
            // An inlet with NO connection loses its
            // inner connections in hv2ir; the three inner objects are IR objects (never reduced), so each reads the
            // ZERO buffer: x = 0 or c = 0 through the same kernel (a zero control never falls: y = 0). A control-only
            // inlet arrives here as a `sig~ 0` (control::drop_plain_inlet_messages), the same zero. samphold~.pd
            // has no `$n` and no @hv_arg (DL14): creation arguments are ignored, as hvcc does.
            let has = |inlet: InletIdx| {
                patch
                    .edges
                    .iter()
                    .any(|e| e.dst_node == src.index && e.dst_inlet == inlet)
            };
            let x = if has(InletIdx::new(0)) {
                resolve_signal(
                    patch,
                    src.index.untyped(),
                    InletIdx::new(0),
                    oscs_order,
                    lops_order,
                    noises_order,
                    srp,
                )?
            } else {
                Signal::Sig(zero_inlet_key(src.index.untyped()), 0.0)
            };
            let c = if has(InletIdx::new(1)) {
                resolve_signal(
                    patch,
                    src.index.untyped(),
                    InletIdx::new(1),
                    oscs_order,
                    lops_order,
                    noises_order,
                    srp,
                )?
            } else {
                Signal::Sig(zero_inlet_key(src.index.untyped()), 0.0)
            };
            let slot = match lops_order
                .iter()
                .position(|(ni, _, _)| *ni == src.index.untyped())
            {
                Some(i) => i,
                None => {
                    lops_order.push((src.index.untyped(), 0.0, FilterKind::Samphold));
                    lops_order.len() - 1
                }
            };
            Ok(Signal::Samphold(
                node_key(src.index.untyped()),
                slot,
                Rc::new(x),
                Rc::new(c),
            ))
        }
        "cos~" => {
            unop_inlet_check(patch, src)?;
            let input = resolve_signal(
                patch,
                src.index.untyped(),
                InletIdx::new(0),
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )?;
            Ok(cos_expansion(src.index.untyped(), input))
        }
        "sqrt~" => {
            // hvcc's masked `sqrt~` (see `Signal::SqrtPos`): ONE signal
            // inlet (`libs/pd/sqrt~.pd` has a single `inlet~`; hvcc rejects an
            // edge into inlet 1 as an "out-of-range let"), no `@hv_arg` / `$N`
            // => creation args ignored. Fan-in into inlet 0 is the generic cascade.
            unop_inlet_check(patch, src)?;
            let input = resolve_signal(
                patch,
                src.index.untyped(),
                InletIdx::new(0),
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )?;
            Ok(Signal::SqrtPos(
                node_key(src.index.untyped()),
                Rc::new(input),
            ))
        }
        "rsqrt~" | "q8_rsqrt~" => {
            // Pd's `sigrsqrt` is ONE class (both creator
            // names, d_math.c @ f009fd8d): at compat>=55 `f <= 0 ? 0 : 1/sqrt(f)`.
            // hvcc splits the two: `q8_rsqrt~.pd` is a bare `__rsqrt~f`
            // (unmasked `1/sqrtf(x)`), `rsqrt~.pd` is masked like `sqrt~.pd`
            // (`__gt~f` / `__rsqrt~f` / `__and~f`). ONE signal inlet; hvcc's
            // abstractions carry no `@hv_arg`, so creation args are ignored.
            // An edge into any other inlet is a hard error (`unop_inlet_check`).
            unop_inlet_check(patch, src)?;
            let input = resolve_signal(
                patch,
                src.index.untyped(),
                InletIdx::new(0),
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )?;
            // pd modes: both names are Pd's masked double `f<=0 ? 0 : 1./sqrt(f)`
            // (`RSqrtPd`). hvcc mode: `rsqrt~` masked, `q8_rsqrt~` unmasked.
            if patch.compat.rules().kernels() == Kernels::Pd {
                Ok(Signal::RSqrtPd(
                    node_key(src.index.untyped()),
                    Rc::new(input),
                ))
            } else if src.name == "rsqrt~" {
                Ok(Signal::RSqrtPos(
                    node_key(src.index.untyped()),
                    Rc::new(input),
                ))
            } else {
                Ok(Signal::RSqrtRaw(
                    node_key(src.index.untyped()),
                    Rc::new(input),
                ))
            }
        }
        _ => unreachable!(
            "resolve_edge sends only unary maths classes and samphold~ to resolve_math"
        ),
    }
}

/// Pd's raw filters and `vcf~`: `rpole~`, `rzero~`, `rzero_rev~`, `biquad~`, `cpole~`, `czero~`, `czero_rev~` and
/// `vcf~` (`resolve_edge`'s arms). One function per family, each arm's body moved verbatim.
fn resolve_raw_filter(
    patch: &Patch,
    edge: &pdparse::Edge,
    src: &pdparse::Node,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Signal, Diag> {
    match src.name.as_str() {
        "rpole~" | "rzero~" | "rzero_rev~" => {
            resolve_real_filter(patch, src, oscs_order, lops_order, noises_order, srp)
        }
        "biquad~" => resolve_biquad(patch, edge, src, oscs_order, lops_order, noises_order, srp),
        "cpole~" | "czero~" | "czero_rev~" => {
            resolve_complex_filter(patch, edge, src, oscs_order, lops_order, noises_order, srp)
        }
        "vcf~" => resolve_vcf(patch, edge, src, oscs_order, lops_order, noises_order, srp),
        _ => unreachable!(
            "resolve_edge sends only raw filter classes and vcf~ to resolve_raw_filter"
        ),
    }
}

/// The `body` of a filter method's carrier `sig~`: the control crate's `desugar::SIGMETH_TAG` (`pd_sigmeth_inlets`
/// adds the carriers), which it does not export; the two must agree (`sigmeth_tests`).
pub(super) const SIGMETH_TAG: &str = "__sigmeth";

/// Whether `e` is a carrier's edge into its filter: from a `sig~` tagged [`SIGMETH_TAG`]. The carrier feeds an inlet
/// past the filter's own, which the filter reads as a method's value, never as a signal input.
pub(super) fn sigmeth_edge(patch: &Patch, e: &pdparse::Edge) -> bool {
    patch.node(e.src_node).is_some_and(|n| {
        n.kind == pdparse::NodeKind::Object
            && n.name == "sig~"
            && n.body.first().map(String::as_str) == Some(SIGMETH_TAG)
    })
}

/// The carriers of filter node `node` (libpd / pdlang mode): for each `r` in `0..nc`, the tagged `sig~` feeding its
/// inlet `nin + r`, if one does.
pub(super) fn sigmeth_carriers(
    patch: &Patch,
    node: usize,
    nin: usize,
    nc: usize,
) -> Vec<Option<usize>> {
    (0..nc)
        .map(|r| {
            patch
                .edges
                .iter()
                .find(|e| {
                    e.dst_node == NodeId::from_untyped(node)
                        && e.dst_inlet == InletIdx::new(nin + r)
                        && sigmeth_edge(patch, e)
                })
                .map(|e| e.src_node.untyped())
        })
        .collect()
}

/// `rpole~`, `rzero~` and `rzero_rev~` (`resolve_raw_filter`'s arm).
fn resolve_real_filter(
    patch: &Patch,
    src: &pdparse::Node,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Signal, Diag> {
    // hvcc's raw real filters as USER objects (see `Signal::RPoleSig` / `RZeroSig`): two signal inlets (0 = x, 1 = the
    // per-sample coefficient). No `@hv_arg` / `$N`, so in hvcc mode a creation arg is
    // IGNORED (libpd / pdlang mode: see `pd_coef_key` below) (measured: `rpole~ 0.9` with nothing on inlet 1 renders
    // exactly like `rpole~`, = coefficient 0). An edge into inlet >= 2 is
    // a hard error. Fan-in into either inlet is the generic cascade.
    if let Some(e) = patch.edges.iter().find(|e| {
        e.dst_node == src.index && e.dst_inlet >= InletIdx::new(2) && !sigmeth_edge(patch, e)
    }) {
        return Err(diag!(
            "{} (node {}) inlet {} is connected (from node {}); hvcc's {} has two \
                     signal inlets (0 = x, 1 = coefficient)",
            src.name,
            src.index,
            e.dst_inlet,
            e.src_node,
            src.name
        )
        .at_node(src.index, &src.name)
        .code(Code::HvccPort));
    }
    // Inlet 0 with NO connection (e.g. after a control message into it was dropped,
    // control::drop_plain_inlet_messages): hvcc disconnects the [inlet~]'s inner connections (F19).
    // rpole~: the IR `__rpole~f` reads the ZERO buffer (F21 F22), so x = 0 through the kernel. rzero~ /
    // rzero_rev~: the `[-~]` / `[*~]` fed by x is a binop with an empty left inlet, removed by hv2ir (Q23),
    // and what is left outputs exactly +0 (rzero~: nothing reaches outlet~; rzero_rev~: `[-~]` becomes
    // `- 0` = a pass-through of `__del1~f` of ZERO).
    let has_x = patch
        .edges
        .iter()
        .any(|e| e.dst_node == src.index && e.dst_inlet == InletIdx::new(0));
    if !has_x && src.name != "rpole~" {
        return Ok(Signal::Sig(zero_inlet_key(src.index.untyped()), 0.0));
    }
    let x = if has_x {
        resolve_signal(
            patch,
            src.index.untyped(),
            InletIdx::new(0),
            oscs_order,
            lops_order,
            noises_order,
            srp,
        )?
    } else {
        Signal::Sig(zero_inlet_key(src.index.untyped()), 0.0)
    };
    let coef = if patch
        .edges
        .iter()
        .any(|e| e.dst_node == src.index && e.dst_inlet == InletIdx::new(1))
    {
        Some(Rc::new(resolve_signal(
            patch,
            src.index.untyped(),
            InletIdx::new(1),
            oscs_order,
            lops_order,
            noises_order,
            srp,
        )?))
    } else if patch.compat.rules().kernels() == Kernels::Pd {
        // Under -fcompat=libpd / pdlang, Pd's sigrpole_new / sigrzero_new /
        // sigrzero_rev_new (d_filter.c) `pd_float` the A_DEFFLOAT creation arg (default 0) into the
        // coefficient signal inlet's scalar, used while inlet 1 has no signal connection (a connected
        // signal replaces it). The scalar is a t_float from Pd's `atof`: the f64 rounded once to f32.
        // With no arg the scalar is Pd's default 0, which the kernel still
        // multiplies (`last * 0` is -0 / NaN for a negative / non-finite `last`, as in Pd).
        let v = match src.args.first() {
            None => 0.0,
            Some(a) => a.as_num().ok_or_else(|| {
                diag!(
                    "{} (node {}) coefficient arg is not a number",
                    src.name,
                    src.index
                )
                .at_node(src.index, &src.name)
                .code(Code::BadArgument)
                .arg_not_a_number()
            })?,
        };
        Some(Rc::new(Signal::Sig(
            pd_coef_key(src.index.untyped(), InletIdx::new(1)),
            v as f32,
        )))
    } else {
        None
    };
    let kind = match src.name.as_str() {
        // Pd's sigrpole_perform (its block-end flush) in libpd / pdlang mode;
        // Pd's rzero~ / rzero_rev~ compute as hvcc's (no flush), so they keep their kinds.
        "rpole~" if patch.compat.rules().class_model() == ClassModel::Pd => FilterKind::PdRPole,
        "rpole~" => FilterKind::RPoleSig,
        "rzero~" => FilterKind::RZeroSig,
        _ => FilterKind::RZeroRevSig,
    };
    // One f32 state cell per node, in the shared filter slot table
    // (centralised state allocation).
    let slot = match lops_order
        .iter()
        .position(|(ni, _, _)| *ni == src.index.untyped())
    {
        Some(i) => i,
        None => {
            lops_order.push((src.index.untyped(), 0.0, kind));
            lops_order.len() - 1
        }
    };
    Ok(match kind {
        FilterKind::RPoleSig | FilterKind::PdRPole => {
            Signal::RPoleSig(node_key(src.index.untyped()), slot, Rc::new(x), coef)
        }
        _ => Signal::RZeroSig(
            node_key(src.index.untyped()),
            slot,
            Rc::new(x),
            coef,
            kind == FilterKind::RZeroRevSig,
        ),
    })
}

/// `biquad~` (`resolve_raw_filter`'s arm).
fn resolve_biquad(
    patch: &Patch,
    edge: &pdparse::Edge,
    src: &pdparse::Node,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Signal, Diag> {
    // hvcc's user-facing `biquad~`. `libs/pd/biquad~.pd`:
    //   signal: `inlet~ -~>` -> `pd @hv_obj biquad $3 $4 $5 0 0` inlet 0
    //           -> outlet~   (HLangBiquad.reduce -> `__biquad_k~f`)
    //   control: loadbang -> `__var $1` -> `* -1` -> biquad inlet 4 (a1)
    //            loadbang -> `__var $2` -> `* -1` -> biquad inlet 5 (a2)
    //   (a list on the left inlet -> to_control -> 5 `__slice`s -> the
    //   same five coefficient inlets: a CONTROL message, out of scope.)
    // Generated C: `sBiquad_k_init(.., $3, $4, $5, 0, 0)` and the __hv_init
    // loadbang (timestamp 0, delivered before sample 0) sets a1/a2 =
    // `$1 * -1.0f` / `$2 * -1.0f`; missing args take the @hv_arg defaults
    // ($3 -> 1, the rest -> 0), a symbol $1 / $2 leaves that coefficient at the
    // biquad's init 0. Folded at compile time (`biquad_args_mode`, validated here in
    // the patch's mode).
    // The abstraction has ONE inlet: any edge into inlet >= 1 is a hard
    // error; a control object on inlet 0 fails in its own resolve.
    if let Some(e) = patch.edges.iter().find(|e| {
        e.dst_node == src.index && e.dst_inlet != InletIdx::new(0) && !sigmeth_edge(patch, e)
    }) {
        return Err(diag!(
            "biquad~ (node {}) inlet {} is connected (from node {}); hvcc's biquad~ has \
                     one inlet (signal in / coefficient list)",
            src.index,
            e.dst_inlet,
            e.src_node
        )
        .at_node(src.index, "biquad~")
        .code(Code::HvccPort));
    }
    if edge.src_outlet != OutletIdx::new(0) {
        return Err(diag!(
            "biquad~ (node {}) outlet {} is connected; biquad~ has one outlet",
            src.index,
            edge.src_outlet
        )
        .at_node(src.index, "biquad~"));
    }
    biquad_args_mode(src, patch.compat.rules().kernels() == Kernels::Pd)?;
    let input = resolve_signal(
        patch,
        src.index.untyped(),
        InletIdx::new(0),
        oscs_order,
        lops_order,
        noises_order,
        srp,
    )?;
    // Four biquad cells per biquad~, in the shared filter slot table.
    let slot = match lops_order
        .iter()
        .position(|(ni, _, _)| *ni == src.index.untyped())
    {
        Some(i) => i,
        None => {
            // Pd's own kernel in libpd / pdlang mode.
            let kind = if patch.compat.rules().kernels() == Kernels::Pd {
                FilterKind::PdBiquad
            } else {
                FilterKind::BiquadArgs
            };
            lops_order.push((src.index.untyped(), 0.0, kind));
            lops_order.len() - 1
        }
    };
    Ok(Signal::Biquad(
        node_key(src.index.untyped()),
        slot,
        Rc::new(input),
    ))
}

/// `cpole~`, `czero~` and `czero_rev~` (`resolve_raw_filter`'s arm).
fn resolve_complex_filter(
    patch: &Patch,
    edge: &pdparse::Edge,
    src: &pdparse::Node,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Signal, Diag> {
    // hvcc's complex one-pole / one-zero filters. Four signal
    // inlets, in hvcc's (x-position) order — read from libs/pd/*.pd:
    //   cpole~:     0 = re(x), 1 = im(x), 2 = re(a), 3 = im(a)
    //               (inlets 2/3 pass `*~ -1` = __hv_neg_f into __cpole~f)
    //   czero~ / czero_rev~: 0 = a (re x), 1 = b (im x), 2 = c (re coef),
    //               3 = d (im coef)
    // Two outlets: 0 = real, 1 = imaginary. No @hv_arg / `$N` in any of
    // the three: in hvcc mode creation args are IGNORED (libpd / pdlang mode: below) (cpole~ 0.5 0.3 generates the
    // same C as cpole~). Unconnected inlets: cpole~ inlets 1..3 take
    // hvcc's ZERO buffer (and the neg is dropped, generated C); a
    // czero~ / czero_rev~ with an unconnected inlet, or a cpole~ without
    // inlet 0, is an UNVERIFIED shape (hvcc rewrites the inner graph) and
    // a hard error. Fan-in into an inlet is the generic cascade.
    if let Some(e) = patch.edges.iter().find(|e| {
        e.dst_node == src.index && e.dst_inlet >= InletIdx::new(4) && !sigmeth_edge(patch, e)
    }) {
        return Err(diag!(
            "{} (node {}) inlet {} is connected (from node {}); hvcc's {} has four \
                     signal inlets",
            src.name,
            src.index,
            e.dst_inlet,
            e.src_node,
            src.name
        )
        .at_node(src.index, &src.name)
        .code(Code::HvccPort));
    }
    if edge.src_outlet >= OutletIdx::new(2) {
        return Err(diag!(
            "{} (node {}) outlet {} is connected; {} has two outlets (0 = real, 1 = \
                     imaginary)",
            src.name,
            src.index,
            edge.src_outlet,
            src.name
        )
        .at_node(src.index, &src.name));
    }
    let pd = patch.compat.rules().kernels() == Kernels::Pd;
    // Pd's own kernels in libpd / pdlang mode (sigcpole_perform with its
    // block-end flush, sigczero_perform, sigczero_rev_perform).
    let kind = match (src.name.as_str(), pd) {
        ("cpole~", false) => FilterKind::CPole,
        ("czero~", false) => FilterKind::CZero,
        (_, false) => FilterKind::CZeroRev,
        ("cpole~", true) => FilterKind::PdCPole,
        ("czero~", true) => FilterKind::PdCZero,
        (_, true) => FilterKind::PdCZeroRev,
    };
    // Under -fcompat=libpd / pdlang, Pd's sigcpole_new / sigczero_new /
    // sigczero_rev_new (d_filter.c): every inlet is a signal inlet with a scalar, used while it has no signal
    // connection: inlet 0 x_f (0), inlet 1 0, inlets 2 / 3 the A_DEFFLOAT args re / im (default 0, a t_float
    // from Pd's `atof`). Each unconnected inlet is that scalar as a `Signal::Sig`.
    let mut pd_scalars = [0.0f32; 4];
    if patch.compat.rules().kernels() == Kernels::Pd {
        for (j, a) in src.args.iter().take(2).enumerate() {
            pd_scalars[2 + j] = a.as_num().ok_or_else(|| {
                diag!(
                    "{} (node {}) coefficient arg is not a number",
                    src.name,
                    src.index
                )
                .at_node(src.index, &src.name)
                .code(Code::BadArgument)
                .arg_not_a_number()
            })? as f32;
        }
    }
    let mut ins: Vec<Option<Signal>> = Vec::with_capacity(4);
    for (k, scalar) in pd_scalars.iter().enumerate() {
        let connected = patch
            .edges
            .iter()
            .any(|e| e.dst_node == src.index && e.dst_inlet == InletIdx::new(k));
        if !connected && patch.compat.rules().signal_inlet_rule() == SignalInletRule::Pd {
            ins.push(Some(Signal::Sig(
                pd_coef_key(src.index.untyped(), InletIdx::new(k)),
                *scalar,
            )));
            continue;
        }
        if !connected && (k == 0 || kind != FilterKind::CPole) {
            return Err(diag!(
                "{} (node {}) inlet {} is unconnected: hvcc rewrites the abstraction's \
                         inner graph for that shape and it is not verified (connect {})",
                src.name,
                src.index,
                k,
                if kind == FilterKind::CPole {
                    "inlet 0"
                } else {
                    "all four signal inlets"
                }
            )
            .at_node(src.index, &src.name)
            .code(Code::HvccGraph));
        }
        ins.push(if connected {
            Some(resolve_signal(
                patch,
                src.index.untyped(),
                InletIdx::new(k),
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )?)
        } else {
            None
        });
    }
    // Two f32 state cells per node, in the shared filter slot table.
    let slot = match lops_order
        .iter()
        .position(|(ni, _, _)| *ni == src.index.untyped())
    {
        Some(i) => i,
        None => {
            lops_order.push((src.index.untyped(), 0.0, kind));
            lops_order.len() - 1
        }
    };
    let key = if edge.src_outlet == OutletIdx::new(0) {
        node_key(src.index.untyped())
    } else {
        cfilt_out1_key(src.index.untyped())
    };
    Ok(Signal::CFilt(
        key,
        src.index.untyped(),
        slot,
        kind,
        edge.src_outlet,
        ins,
    ))
}

/// `vcf~` (`resolve_raw_filter`'s arm).
fn resolve_vcf(
    patch: &Patch,
    edge: &pdparse::Edge,
    src: &pdparse::Node,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Signal, Diag> {
    // hvcc's `libs/pd/vcf~.pd`, op for op as
    // its graph computes it (HV_SIMD_NONE; no fma applies inside it):
    //   inlets (x order): 0 = `inlet~ in`, 1 = `inlet~ f` (centre frequency, a SIGNAL), 2 = `inlet q`
    //   w    = f * (6.28319 / sr)            *~ (13), right = the loadbang `/` (k-rate)
    //   cf   = fmaxf(w, 1e-05f)              max~ 1e-05 (45)
    //   m    = fminf(cf, qv)                 min~ (39), right = q (q >= 1e-05) or -1
    //   omr  = m * invq                      *~ (14), right = 1 / q or -1
    //   negr = omr - 1                       -~ (16), right = sig~ 1
    //   re   = (in * omr) * amp              *~ (20), *~ (21), right = ampcorrect
    //   c    = cosf(cf)                      @hv_obj __cos~f (34): libm
    //   s    = sqrt~(1 - c * c)              *~ (24) square, -~ (25), libs/pd sqrt~ (masked)
    //   __cpole~f(re, ZERO, negr * c, negr * s)   NO `*~ -1` (unlike the user cpole~, [V2])
    // outlet 0 = the real output, outlet 1 = the imaginary one. qv / invq / amp come from the creation q
    // (`control::vcf_q_values`, folded) or, when the run-time queue drives inlet 2, from its cells
    // (`vcf_coef_key`, read each sample after the due messages, [Q1]).
    let q_vcf = q_vcf_driven(srp, src.index.untyped());
    if let Some(e) = patch.edges.iter().find(|e| {
        e.dst_node == src.index
            && (e.dst_inlet >= InletIdx::new(3) || (e.dst_inlet == InletIdx::new(2) && !q_vcf))
            && !sigmeth_edge(patch, e)
    }) {
        return Err(diag!(
                    "vcf~ (node {}) inlet {} is connected (from node {}); a q message (control inlet 2) is \
                     lowered only on the run-time control queue, and vcf~ has three inlets",
                    src.index, e.dst_inlet, e.src_node
                ).at_node(src.index, "vcf~")
        .code(Code::MessageIntoSignal));
    }
    if edge.src_outlet >= OutletIdx::new(2) {
        return Err(diag!(
            "vcf~ (node {}) outlet {} is connected; vcf~ has two outlets (0 = real, 1 = imaginary)",
            src.index,
            edge.src_outlet
        )
        .at_node(src.index, "vcf~"));
    }
    // An unconnected inlet 0 (`inlet~ in`) feeds only the two
    // `[*~]` of the input path: hvcc removes them (DL12) and the cpole~ input reads ZERO; pdlang computes
    // (0 * omr) * amp through the same chain: the same 0 for the finite coefficients vcf~ computes. A
    // control-only inlet arrives here as a `sig~ 0` (control::drop_plain_inlet_messages: hvcc's zero
    // buffer). An unconnected inlet 1 (`inlet~ f`) stays refused in hvcc mode: hvcc then removes the
    // centre-frequency chain of binops (DL26), which pdlang does not model. In the pd modes it reads Pd's zeros
    // (a 0 Hz centre: Pd's sigvcf_perform holds its zero state).
    let has_x = patch
        .edges
        .iter()
        .any(|e| e.dst_node == src.index && e.dst_inlet == InletIdx::new(0));
    let has_f = patch
        .edges
        .iter()
        .any(|e| e.dst_node == src.index && e.dst_inlet == InletIdx::new(1));
    if !has_f && patch.compat.rules().graph_rules() == GraphRules::Hvcc {
        return Err(diag!(
            "vcf~ (node {}) signal inlet 1 is unconnected: hvcc reduces the abstraction's inner \
                     graph differently for that shape and it is not verified (connect inlet 1)",
            src.index
        )
        .at_node(src.index, "vcf~")
        .code(Code::HvccGraph));
    }
    // $1 = q, default 0 (`f $1`); hvcc's C float literal of it.
    let q = match src.args.first() {
        None => 0.0f32,
        Some(a) => arg_f32(a.as_num().ok_or_else(|| {
            diag!("vcf~ (node {}) q arg is not a number", src.index)
                .at_node(src.index, "vcf~")
                .code(Code::BadArgument)
                .arg_not_a_number()
        })?),
    };
    let x = if has_x {
        resolve_signal(
            patch,
            src.index.untyped(),
            InletIdx::new(0),
            oscs_order,
            lops_order,
            noises_order,
            srp,
        )?
    } else {
        Signal::Sig(zero_inlet_key(src.index.untyped()), 0.0)
    };
    let f = resolve_signal(
        patch,
        src.index.untyped(),
        InletIdx::new(1),
        oscs_order,
        lops_order,
        noises_order,
        srp,
    )?;
    if patch.compat.rules().kernels() == Kernels::Pd {
        // Under -fcompat=libpd / pdlang, Pd 0.56-5's own vcf~ (d_osc.h:131-192,
        // `FilterKind::PdVcf`): no centre clamp but `cf < 0 -> 0`, Pd's cosine table, Pd's q rule. Its q
        // is the creation q (`VcfCoef(slot, 0)`, unclamped) or, queue-driven, the q sigvcf_ft1 stored.
        let slot = match lops_order
            .iter()
            .position(|(ni, _, _)| *ni == src.index.untyped())
        {
            Some(i) => i,
            None => {
                lops_order.push((src.index.untyped(), q, FilterKind::PdVcf));
                lops_order.len() - 1
            }
        };
        let key = if edge.src_outlet == OutletIdx::new(0) {
            node_key(src.index.untyped())
        } else {
            cfilt_out1_key(src.index.untyped())
        };
        let coef = |j: usize| Some(Signal::VcfCoef(slot, j));
        return Ok(Signal::CFilt(
            key,
            src.index.untyped(),
            slot,
            FilterKind::PdVcf,
            edge.src_outlet,
            vec![Some(x), Some(f), coef(0), coef(3)],
        ));
    }
    let slot = match lops_order
        .iter()
        .position(|(ni, _, _)| *ni == src.index.untyped())
    {
        Some(i) => i,
        None => {
            lops_order.push((src.index.untyped(), q, FilterKind::Vcf));
            lops_order.len() - 1
        }
    };
    let k = |j: usize| vcf_inner_key(src.index.untyped(), j);
    let coef = |j: usize| BinRight::Signal(Rc::new(Signal::VcfCoef(slot, j)));
    let sig = |s: &Signal| BinRight::Signal(Rc::new(s.clone()));
    let w = Signal::Mul(k(0), Rc::new(f), coef(3));
    let cf = Signal::Max(k(1), Rc::new(w), BinRight::Scalar(arg_f32(1e-05) as f64));
    let m = Signal::Min(k(2), Rc::new(cf.clone()), coef(0));
    let omr = Signal::Mul(k(3), Rc::new(m), coef(1));
    let negr = Signal::Sub(k(4), Rc::new(omr.clone()), BinRight::Scalar(1.0));
    let re0 = Signal::Mul(k(5), Rc::new(x), sig(&omr));
    let re = Signal::Mul(k(6), Rc::new(re0), coef(2));
    let c = Signal::Unary(k(7), UnOp::Cos, Rc::new(cf));
    let c2 = Signal::Mul(k(8), Rc::new(c.clone()), sig(&c));
    let om = Signal::Sub(k(9), Rc::new(Signal::Sig(k(10), 1.0)), sig(&c2));
    let s = Signal::SqrtPos(k(11), Rc::new(om));
    let coefr = Signal::Mul(k(12), Rc::new(negr.clone()), sig(&c));
    let coefi = Signal::Mul(k(13), Rc::new(negr), sig(&s));
    let key = if edge.src_outlet == OutletIdx::new(0) {
        node_key(src.index.untyped())
    } else {
        cfilt_out1_key(src.index.untyped())
    };
    Ok(Signal::CFilt(
        key,
        src.index.untyped(),
        slot,
        FilterKind::Vcf,
        edge.src_outlet,
        vec![Some(re), None, Some(coefr), Some(coefi)],
    ))
}

/// The bus of the `catch~` `c` of a switched sub-patch canvas (`switch::SWITCH_CATCHES`): the ring's point of this
/// sample (the bus as the last sample at this place in the tick left it), then each throw in the order Pd adds them.
/// A `throw~` of the catch's own canvas (the innermost switched one, `switch::own_throw`) adds only while the canvas
/// runs: one Pd runs before the `catch~` adds its
/// input of this sample, so with `run` false (the bus the gate evaluates before its branch, and its ring stores while
/// the canvas is off, `switch::gate_spec`) it is left out, and with `run` true (what the `catch~` outputs, evaluated
/// inside the branch) it adds its input; one Pd runs after it is a previous-block read of the throw's gate exit,
/// 0.0 for a block the canvas was off. With no such same-block throw both sums are one signal, keyed
/// `switch::CATCH_BUS_ACC`; otherwise the run sum is keyed `switch::CATCH_RUN_ACC`.
pub(super) fn switched_catch_sum(
    patch: &Patch,
    c: usize,
    run: bool,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Signal, Diag> {
    use super::switch::{CATCH_BUS_ACC, CATCH_RUN_ACC, CATCH_RUN_BASE};
    let zeros: Rc<[f32]> = vec![0.0f32; 64].into();
    srp.tab_ring(c, c, &zeros);
    let old = Signal::VarRead(super::tabrecv_ring_key(c), srp.block_slot(c));
    let elems: Vec<(usize, bool)> = match srp.reads.get(&c) {
        Some(ReadKind::Alias(s)) => vec![(*s, false)],
        Some(ReadKind::Block(s)) => vec![(*s, true)],
        Some(ReadKind::PdSum(e)) => e.clone(),
        Some(ReadKind::Zero) => Vec::new(),
        Some(ReadKind::Error(msg)) => return Err(msg.clone()),
        _ => {
            return Err(diag!(
                "control: `catch~` (node {}): inside a `switch~` canvas its read is not built (internal)",
                c
            ).at_node(NodeId::from_untyped(c), "catch~"))
        }
    };
    let own_now = |s: usize, prev: bool| !prev && super::switch::own_throw(patch, c, s);
    let split = elems.iter().any(|(s, prev)| own_now(*s, *prev));
    let elems: Vec<(usize, (usize, bool))> = elems
        .into_iter()
        .enumerate()
        .filter(|(_, (s, prev))| run || !own_now(*s, *prev))
        .collect();
    let n = elems.len();
    let one_block = n == 1 && matches!(srp.reads.get(&c), Some(ReadKind::Block(_)));
    let mut acc = old;
    for (k, (i, (s, prev))) in elems.into_iter().enumerate() {
        // A previous-block read is seeded under the key the plan's read gives it (`seeded_reads`).
        let v = if prev && one_block {
            Signal::VarRead(node_key(c), srp.block_slot(s))
        } else if prev {
            Signal::VarRead(catch_elem_key(c, 2 * i), srp.block_slot(s))
        } else if own_now(s, prev) {
            resolve_signal_raw(
                patch,
                s,
                InletIdx::new(0),
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )?
        } else {
            resolve_signal(
                patch,
                s,
                InletIdx::new(0),
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )?
        };
        let key = match (k + 1 == n, run && split) {
            (true, false) => catch_elem_key(c, CATCH_BUS_ACC),
            (true, true) => catch_elem_key(c, CATCH_RUN_ACC),
            (false, false) => catch_elem_key(c, 2 * i + 1),
            (false, true) => catch_elem_key(c, CATCH_RUN_BASE + k),
        };
        acc = Signal::Add(key, Rc::new(acc), BinRight::Signal(Rc::new(v)));
    }
    if n == 0 {
        acc = Signal::Add(
            catch_elem_key(c, CATCH_BUS_ACC),
            Rc::new(acc),
            BinRight::Signal(Rc::new(Signal::Sig(zero_inlet_key(c), 0.0))),
        );
    }
    Ok(acc)
}

/// Signal receives and delay reads: `r~`, `receive~`, `catch~`, `delread~`, `vd~` and `delread4~`
/// (`resolve_edge`'s arms).
fn resolve_receive_delay(
    patch: &Patch,
    src: &pdparse::Node,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Signal, Diag> {
    // A `receive~` of a reblocked canvas whose `send~` is in the same region (pd modes; `unit/region.rs`
    // `region_receive`): Pd's `send~` stores the canvas's block, flushed as `tabsend~` stores it, and the `receive~`
    // copies it whole, so the pair is a `tabreceive~` of an `N`-point table its `send~` writes: the sender's input of
    // the same sample when the sender runs first, the ring of the previous run of the canvas otherwise.
    if patch.compat.rules().order_rules() == OrderRules::Pd
        && matches!(src.name.as_str(), "r~" | "receive~")
    {
        if let Some((s, first)) = super::unit::region::region_receive(patch, src)? {
            let n = tabsig::tabrecv_block(patch, src).map_err(|b| {
                diag!(
                    "{} (node {}): the block length of its canvas is not known (`{}`, node {})",
                    src.name,
                    src.index,
                    b.name,
                    b.index
                )
                .at_node(src.index, &src.name)
            })?;
            let sender = patch.node(NodeId::from_untyped(s)).ok_or_else(|| {
                diag!("`send~` (node {}) is missing", s).at_node(NodeId::from_untyped(s), "send~")
            })?;
            let feed = if first {
                TabFeed::Direct(Rc::new(resolve_tabsend_input(
                    patch,
                    sender,
                    oscs_order,
                    lops_order,
                    noises_order,
                    srp,
                )?))
            } else {
                TabFeed::Ring
            };
            return Ok(Signal::TabRecv(
                node_key(src.index.untyped()),
                Box::new(tabsig::TabSig {
                    interp: false,
                    name: String::new(),
                    data: vec![0.0f32; n].into(),
                    slot: None,
                    alts: Vec::new(),
                }),
                feed,
                n,
            ));
        }
    }
    match src.name.as_str() {
        "r~" | "receive~" | "catch~" => {
            // Signal receive: resolved per the hvcc-derived
            // `SendRecvPlan` (read-after-write alias, 2-send sum, or a delayed
            // one-sample var read). Structural errors were raised when the plan
            // was built; per-read errors (no send, 3+ sends, ..) surface here.
            // `catch~` takes the same arms plus `Mix` (>= 2 throw~).
            // A `catch~` in a switched canvas reads its bus, which keeps adding while the canvas is off
            // (`switch::SWITCH_CATCHES`, [`switched_catch_sum`]).
            if src.name == "catch~"
                && super::switch::switched_catch(patch, src.index.untyped()).is_some()
            {
                return switched_catch_sum(
                    patch,
                    src.index.untyped(),
                    true,
                    oscs_order,
                    lops_order,
                    noises_order,
                    srp,
                );
            }
            match srp.reads.get(&src.index.untyped()) {
                Some(ReadKind::Mix(elems)) => {
                    let mut vals: Vec<Signal> = Vec::new();
                    for (i, (s, delayed)) in elems.iter().enumerate() {
                        vals.push(if *delayed {
                            Signal::VarRead(
                                catch_elem_key(src.index.untyped(), 2 * i),
                                srp.var_slot(*s),
                            )
                        } else {
                            resolve_signal(
                                patch,
                                *s,
                                InletIdx::new(0),
                                oscs_order,
                                lops_order,
                                noises_order,
                                srp,
                            )?
                        });
                    }
                    // r0 + ((r1 + r2) + r3) .. (cascade_expansion of inlet 1).
                    let mut it = vals.into_iter();
                    let r0 = it.next().expect("Mix has >= 2 elements");
                    let mut rest = it.next().expect("Mix has >= 2 elements");
                    for (j, v) in it.enumerate() {
                        rest = Signal::Add(
                            catch_elem_key(src.index.untyped(), 2 * (j + 1) + 1),
                            Rc::new(rest),
                            BinRight::Signal(Rc::new(v)),
                        );
                    }
                    Ok(Signal::Add(
                        node_key(src.index.untyped()),
                        Rc::new(r0),
                        BinRight::Signal(Rc::new(rest)),
                    ))
                }
                Some(ReadKind::Alias(s)) => resolve_signal(
                    patch,
                    *s,
                    InletIdx::new(0),
                    oscs_order,
                    lops_order,
                    noises_order,
                    srp,
                ),
                Some(ReadKind::Sum2(s0, s1)) => {
                    let a = resolve_signal(
                        patch,
                        *s0,
                        InletIdx::new(0),
                        oscs_order,
                        lops_order,
                        noises_order,
                        srp,
                    )?;
                    let b = resolve_signal(
                        patch,
                        *s1,
                        InletIdx::new(0),
                        oscs_order,
                        lops_order,
                        noises_order,
                        srp,
                    )?;
                    Ok(Signal::Add(
                        node_key(src.index.untyped()),
                        Rc::new(a),
                        BinRight::Signal(Rc::new(b)),
                    ))
                }
                Some(ReadKind::Delayed(s)) => Ok(Signal::VarRead(
                    node_key(src.index.untyped()),
                    srp.var_slot(*s),
                )),
                // pd modes: the writer's previous block, pre-seeded at the sample start like `Delayed`.
                Some(ReadKind::Block(s)) => Ok(Signal::VarRead(
                    node_key(src.index.untyped()),
                    srp.block_slot(*s),
                )),
                Some(ReadKind::PdSum(elems)) => {
                    // Pd's catch~ buffer: the left fold of the throws in the order they add into it.
                    let mut vals: Vec<Signal> = Vec::new();
                    for (i, (s, prev)) in elems.iter().enumerate() {
                        vals.push(if *prev {
                            Signal::VarRead(
                                catch_elem_key(src.index.untyped(), 2 * i),
                                srp.block_slot(*s),
                            )
                        } else {
                            resolve_signal(
                                patch,
                                *s,
                                InletIdx::new(0),
                                oscs_order,
                                lops_order,
                                noises_order,
                                srp,
                            )?
                        });
                    }
                    let n = vals.len();
                    let mut it = vals.into_iter();
                    let mut acc = it.next().expect("PdSum has >= 2 elements");
                    for (j, v) in it.enumerate() {
                        let key = if j + 2 == n {
                            node_key(src.index.untyped())
                        } else {
                            catch_elem_key(src.index.untyped(), 2 * (j + 1) + 1)
                        };
                        acc = Signal::Add(key, Rc::new(acc), BinRight::Signal(Rc::new(v)));
                    }
                    Ok(acc)
                }
                // pd modes: a duplicate name's unbound catch~, or an r~ bound to an s~ with no input.
                Some(ReadKind::Zero) => Ok(Signal::Sig(node_key(src.index.untyped()), 0.0)),
                Some(ReadKind::Error(msg)) => Err(msg.clone()),
                None => Err(diag!(
                    "{} (node {}) was not planned (internal error)",
                    src.name,
                    src.index
                )
                .at_node(src.index, &src.name)),
            }
        }
        // pd modes: a reader of a line no `delwrite~` writes (Pd's zero vector).
        "delread~" | "vd~" | "delread4~" if srp.delay.zero_reads.contains(&src.index.untyped()) => {
            Ok(Signal::Sig(node_key(src.index.untyped()), 0.0))
        }
        "delread~" => {
            // Fixed delay: validated by `DelayPlan::build` (no inlet
            // edge, outlet 0 only, a matching delwrite~).
            let k = srp.delay.use_reader(src.index.untyped()).ok_or_else(|| {
                diag!(
                    "delread~ (node {}) was not planned (internal error)",
                    src.index
                )
                .at_node(src.index, "delread~")
            })?;
            Ok(Signal::DelRead(node_key(src.index.untyped()), k))
        }
        "vd~" | "delread4~" => {
            // Variable delay: validated by `DelayPlan::build` (one
            // signal into inlet 0, outlet 0 only, a matching delwrite~ or bare
            // zero table).
            let k = srp.delay.use_vd(src.index.untyped()).ok_or_else(|| {
                diag!(
                    "{} (node {}) was not planned (internal error)",
                    src.name,
                    src.index
                )
                .at_node(src.index, &src.name)
            })?;
            // An unconnected delay-time inlet: hvcc removes the [*~] /
            // min~ / max~ chain (DL12) and [-~] passes the head through (DL13): d = 0, the same numbers as a
            // ZERO delay through the chain, which pdlang computes. (A control-only inlet arrives as a `sig~ 0`.)
            let input = if patch.edges.iter().any(|e| e.dst_node == src.index) {
                resolve_signal(
                    patch,
                    src.index.untyped(),
                    InletIdx::new(0),
                    oscs_order,
                    lops_order,
                    noises_order,
                    srp,
                )?
            } else {
                Signal::Sig(zero_inlet_key(src.index.untyped()), 0.0)
            };
            Ok(Signal::VdRead(
                node_key(src.index.untyped()),
                k,
                Rc::new(input),
            ))
        }
        _ => unreachable!(
            "resolve_edge sends only receive and delay-read classes to resolve_receive_delay"
        ),
    }
}

/// The one-inlet cyclone unary op of `name` (`cyclone_unop`: the heavy op and whether `__bitsafe~f` follows it), and
/// in hvcc mode `bitsafe~` / `cyclone/bitsafe~`, whose `libs/cyclone/bitsafe~.pd` body is the `__bitsafe~f` op alone.
fn cyclone_un(patch: &Patch, name: &str) -> Option<(UnOp, bool)> {
    cyclone_unop(name).or_else(|| {
        (patch.compat.rules().class_model() == ClassModel::Hvcc
            && super::signal::is_cyclone_bitsafe(name))
        .then_some((UnOp::Bitsafe, false))
    })
}

/// The cyclone signal objects: comparison and bitwise binops, `bitnot~`, the unary maths and the two-argument trig
/// (`resolve_edge`'s arms, matched by the same predicates in the same order). Never inlined: its locals would
/// grow the frame of `resolve_edge`, which every signal-chain level holds (docs/DESIGN-parser.md "Depth limits").
#[inline(never)]
fn resolve_cyclone(
    patch: &Patch,
    edge: &pdparse::Edge,
    src: &pdparse::Node,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Signal, Diag> {
    match src.name.as_str() {
        // The cyclone comparison binops (HLangBinop `ff` / `f_`
        // forms, as `max~`) and the cyclone bitwise abstractions (`inlet~` x-order = the heavy
        // op's inlets; NO creation arg is read by their body, so an arg is refused rather than
        // guessed; a missing inlet-1 signal is refused by resolve_signal as for any binop).
        name if cyclone_binop(name).is_some() => {
            let (op, bitwise) = cyclone_binop(name).expect("checked");
            // A bitwise abstraction's body has no
            // `$n` and no @hv_arg, so a creation argument of any kind is never read (BT08 BT09): nothing is checked
            // here. An inlet with no signal connection (never connected, or fed only by a message, which
            // `drop_cyclone_bitwise_messages` dropped) is disconnected from the IR object, which then reads the ZERO
            // buffer (BT13 BT14 BT15): `x OP 0`, `0 OP y`, or `0 OP 0`.
            let has = |inlet: InletIdx| {
                patch
                    .edges
                    .iter()
                    .any(|e| e.dst_node == src.index && e.dst_inlet == inlet)
            };
            let left = if !bitwise || has(InletIdx::new(0)) {
                resolve_signal(
                    patch,
                    src.index.untyped(),
                    InletIdx::new(0),
                    oscs_order,
                    lops_order,
                    noises_order,
                    srp,
                )?
            } else {
                Signal::Sig(zero_inlet_key(src.index.untyped()), 0.0)
            };
            let right = if bitwise {
                BinRight::Signal(Rc::new(if has(InletIdx::new(1)) {
                    resolve_signal(
                        patch,
                        src.index.untyped(),
                        InletIdx::new(1),
                        oscs_order,
                        lops_order,
                        noises_order,
                        srp,
                    )?
                } else {
                    Signal::Sig(zero_inlet_key(src.index.untyped()), 0.0)
                }))
            } else {
                resolve_binop_right(patch, src, name, oscs_order, lops_order, noises_order, srp)?
            };
            Ok(Signal::Cmp(
                node_key(src.index.untyped()),
                op,
                Rc::new(left),
                right,
            ))
        }
        name if is_cyclone_bitnot(name) => {
            // bitnot~.pd reads no
            // argument; an inlet 0 with no signal connection reads the ZERO buffer: (float) ~0 = -1.
            let input = if patch
                .edges
                .iter()
                .any(|e| e.dst_node == src.index && e.dst_inlet == InletIdx::new(0))
            {
                resolve_signal(
                    patch,
                    src.index.untyped(),
                    InletIdx::new(0),
                    oscs_order,
                    lops_order,
                    noises_order,
                    srp,
                )?
            } else {
                Signal::Sig(zero_inlet_key(src.index.untyped()), 0.0)
            };
            Ok(Signal::BitNot(
                node_key(src.index.untyped()),
                Rc::new(input),
            ))
        }
        // The cyclone transcendental abstractions (quotes [L1]-[L15]):
        // `inlet~ -> pd @hv_obj __<op>~f [-> pd @hv_obj __bitsafe~f] -> outlet~`, `atan2~`,
        // `poltocar~` and `cartopol~` as their bodies (generated C, hvcc_gen_C.txt); in hvcc mode `bitsafe~`
        // (`inlet~ -> pd @hv_obj __bitsafe~f -> outlet~`, `cyclone_un`). Their bodies
        // read no `$N`, so an arg is refused rather than guessed (as the bitwise objects);
        // an unconnected signal inlet (hvcc's zero buffer) is refused by resolve_signal.
        name if cyclone_un(patch, name).is_some() || is_cyclone_trig2(name) => {
            let base = name.strip_prefix("cyclone/").unwrap_or(name);
            if !src.args.is_empty() {
                return Err(diag!(
                    "`{}` (node {}) has creation args: hvcc's libs/cyclone/{}.pd body reads none, \
                     which pdlang does not model",
                    name,
                    src.index,
                    base
                )
                .at_node(src.index, name)
                .code(Code::BadArgument));
            }
            let two_out = matches!(base, "poltocar~" | "cartopol~");
            if edge.src_outlet
                >= if two_out {
                    OutletIdx::new(2)
                } else {
                    OutletIdx::new(1)
                }
            {
                return Err(diag!(
                    "`{}` (node {}) outlet {} is connected: hvcc's libs/cyclone/{}.pd has {} \
                     outlet~",
                    name,
                    src.index,
                    edge.src_outlet,
                    base,
                    if two_out { 2 } else { 1 }
                )
                .at_node(src.index, name));
            }
            let n_in = if cyclone_un(patch, name).is_some() {
                1
            } else {
                2
            };
            if let Some(e) = patch
                .edges
                .iter()
                .find(|e| e.dst_node == src.index && e.dst_inlet >= InletIdx::new(n_in))
            {
                return Err(diag!(
                    "`{}` (node {}) inlet {} is connected (from node {}): hvcc's \
                     libs/cyclone/{}.pd has {} signal inlet(s)",
                    name,
                    src.index,
                    e.dst_inlet,
                    e.src_node,
                    base,
                    n_in
                )
                .at_node(src.index, name));
            }
            let k = |j: usize| unop_abs_key(src.index.untyped(), j);
            let b = Rc::new;
            for i in 0..n_in {
                if !patch
                    .edges
                    .iter()
                    .any(|e| e.dst_node == src.index && e.dst_inlet == InletIdx::new(i))
                {
                    return Err(diag!(
                        "`{}` (node {}) has no signal into inlet {}: hvcc feeds its zero buffer to \
                         that libs/cyclone/{}.pd inlet~, which pdlang does not model",
                        name,
                        src.index,
                        i,
                        base
                    )
                    .at_node(src.index, name)
                    .code(Code::HvccGraph));
                }
            }
            if let Some((op, safe)) = cyclone_un(patch, name) {
                let x = resolve_signal(
                    patch,
                    src.index.untyped(),
                    InletIdx::new(0),
                    oscs_order,
                    lops_order,
                    noises_order,
                    srp,
                )?;
                return Ok(if safe {
                    Signal::Unary(
                        node_key(src.index.untyped()),
                        UnOp::Bitsafe,
                        b(Signal::Unary(k(0), op, b(x))),
                    )
                } else {
                    Signal::Unary(node_key(src.index.untyped()), op, b(x))
                });
            }
            let in0 = resolve_signal(
                patch,
                src.index.untyped(),
                InletIdx::new(0),
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )?;
            let in1 = resolve_signal(
                patch,
                src.index.untyped(),
                InletIdx::new(1),
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )?;
            // Outlet 1 of a two-outlet object is memoised under its own key (as CFilt).
            let key = if edge.src_outlet == OutletIdx::new(0) {
                node_key(src.index.untyped())
            } else {
                cfilt_out1_key(src.index.untyped())
            };
            Ok(match (base, edge.src_outlet.index()) {
                // atan2~.pd: atan2f(inlet 0, inlet 1).
                ("atan2~", _) => Signal::Atan2(key, b(in0), b(in1)),
                // poltocar~.pd (generated C): x = a * cosf(p), y = a * sinf(p); a = inlet 0.
                ("poltocar~", o) => {
                    let (op, j) = if o == 0 {
                        (UnOp::Cos, 0)
                    } else {
                        (UnOp::Sin, 1)
                    };
                    let t = Signal::Unary(k(j), op, b(in1));
                    Signal::Mul(key, b(in0), BinRight::Signal(b(t)))
                }
                // cartopol~.pd (generated C): `__hv_mul_f(im, im, t); __hv_fma_f(re, re, t, t);
                // __hv_sqrt_f(t)` (hvcc fuses the `*~ re re` on the `+~`'s inlet 0) and
                // `__hv_atan2_f(im, re)`; re = inlet 0, im = inlet 1.
                (_, 0) => {
                    let im2 = Signal::Mul(k(2), b(in1.clone()), BinRight::Signal(b(in1)));
                    let f = Signal::Fma(
                        k(3),
                        b(in0.clone()),
                        BinRight::Signal(b(in0)),
                        BinRight::Signal(b(im2)),
                    );
                    Signal::Unary(key, UnOp::Sqrt, b(f))
                }
                _ => Signal::Atan2(key, b(in1), b(in0)),
            })
        }
        _ => unreachable!("resolve_edge sends only cyclone classes to resolve_cyclone"),
    }
}

/// A kept sub-patch `inlet~` / `outlet~` is a buffer pass-through
/// (hvcc's `__graph` let, quotes sigsub [V12]): its value is its OWN inlet list folded
/// as hvcc's `cascade_expansion` does ([V10]; the parent's connections into a sub-patch inlet,
/// the child's into an outlet), no arithmetic of its own. In hvcc mode every shape hvcc gives its
/// zero buffer, and every message through a let, is refused before lowering
/// (`control::check_sig_subpatch`); the pd modes' messages are rewritten by the front end
/// (`pdparse::pd_sig_let_messages`). `resolve_edge`'s arm for outlet 0 of a let.
fn resolve_sig_let(
    patch: &Patch,
    src: &pdparse::Node,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Signal, Diag> {
    let n = src.name.as_str();
    // An `outlet~` of a `switch~` canvas is that canvas's gate (lower::switch).
    if n == pdparse::SIG_LET_OUT {
        if let Some(flag) = patch
            .switched
            .get(&(src.index.untyped() / pdparse::SUB_BASE))
        {
            let spec = super::switch::gate_spec(
                patch,
                src.index.untyped() / pdparse::SUB_BASE,
                (*flag).untyped(),
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )?;
            return Ok(Signal::Gate(node_key(src.index.untyped()), Box::new(spec)));
        }
    }
    // A reblocked canvas (`unit/region.rs`): its `outlet~` is the unit's output port (the unit's inputs and inner trees are
    // resolved with the other units), and an `inlet~` read from inside is the leaf its inner loop seeds.
    if patch.compat.rules().graph_rules() == GraphRules::Pd
        && (n == pdparse::SIG_LET_OUT || n == pdparse::SIG_LET_IN)
    {
        if let Some((block, sh)) =
            super::unit::region::region_of_canvas(patch, src.index.untyped() / pdparse::SUB_BASE)
        {
            if n == pdparse::SIG_LET_IN {
                return Ok(Signal::UnitOut(src.index.untyped(), 0));
            }
            let port = sh
                .outs
                .iter()
                .position(|o| *o == src.index.untyped())
                .expect("a region's outlet~ is one of its outputs");
            let mut units = srp.units.borrow_mut();
            if !units.contains(&block) {
                units.push(block);
            }
            return Ok(Signal::UnitOut(block, port));
        }
    }
    // libpd / pdlang mode: an `outlet~` with nothing connected inside its canvas gives its parent zeros (measured
    // equal to libpd: row p311h of tests/cases/vanobj.mk).
    if patch.compat.rules().graph_rules() == GraphRules::Pd
        && n == pdparse::SIG_LET_OUT
        && !patch.edges.iter().any(|e| e.dst_node == src.index)
    {
        return Ok(Signal::Sig(node_key(src.index.untyped()), 0.0));
    }
    let sig = resolve_signal(
        patch,
        src.index.untyped(),
        InletIdx::new(0),
        oscs_order,
        lops_order,
        noises_order,
        srp,
    )?;
    // libpd / pdlang mode: the `outlet~` of a canvas Pd reblocks below one tick adds into a zeroed buffer, `+0 + x`
    // (a -0 leaves as +0); a plain `fadd` with no fast-math flag, which LLVM keeps.
    if patch.compat.rules().graph_rules() == GraphRules::Pd
        && n == pdparse::SIG_LET_OUT
        && super::unit::nest::reblocks_below_tick(patch, src.index.untyped() / pdparse::SUB_BASE)
    {
        return Ok(Signal::Add(
            node_key(src.index.untyped()),
            Rc::new(sig),
            BinRight::Scalar(0.0),
        ));
    }
    Ok(sig)
}

#[cfg(test)]
mod pdrpole_tests;

/// The pd modes' `outlet~` of a canvas Pd reblocks below one tick (`resolve_sig_let`).
#[cfg(test)]
mod voutadd_tests;

/// A bare `osc~` (no creation argument) in every mode (`resolve_osc`).
#[cfg(test)]
mod bareosc_tests;

/// libpd / pdlang mode `log~` (`resolve_log`, `Signal::LogBin`, `kernels::pd_log_tilde_f32`).
#[cfg(test)]
#[path = "logsig_tests.rs"]
mod logsig_tests;

/// libpd / pdlang mode `pow~` (`Signal::PdPow`, `kernels::pd_pow_tilde_f32`).
#[cfg(test)]
#[path = "powsig_tests.rs"]
mod powsig_tests;

/// libpd / pdlang mode `slop~` (`resolve_slop`, `pd_slop_inlets`, `eval::pd_slop_step`).
#[cfg(test)]
#[path = "slopsig_tests.rs"]
mod slopsig_tests;

/// libpd / pdlang mode `lop~` with a signal cutoff (`resolve_lop_sig`, `pd_lop_inlets`, `FilterKind::PdLopSig`).
#[cfg(test)]
#[path = "lopsig_tests.rs"]
mod lopsig_tests;

/// libpd / pdlang mode `clip~` with its bounds in either order (`Signal::PdClip`, `expand_clip_controls`).
#[cfg(test)]
mod pdclip_tests;

/// libpd / pdlang mode: a queue `snapshot~` reading a `clip~` whose bound a message sets (`resolve_sig`'s queue cell).
#[cfg(test)]
mod clipsnap_tests;

/// pdlang mode's `minmax-nm`: `nnan nsz` on `max~` / `min~` / `clip~`'s compares and selects, none in libpd mode.
#[cfg(test)]
mod minmax_nm_tests;

/// libpd / pdlang mode: an unconnected signal inlet reads Pd's zeros (`fold_fanin`, `vcf~` inlet 1, `delwrite~`).
#[cfg(test)]
mod zero_inlet_tests;

/// A reconverging fan-out resolves to shared trees (`resolve_edge`'s memo, `cos_expansion`, `FmaPlan::apply`).
#[cfg(test)]
mod sharing_tests;

/// A signal chain compiles up to `MAX_SIGNAL_DEPTH` levels and is refused past it, never overflowing the stack.
#[cfg(test)]
mod depth_tests;

/// hvcc mode: messages to a table's name write no table (`tabsig.rs` `hv_writer_of`); an unconnected `hip~` / `lop~`
/// inlet reads hvcc's zero buffer ([`HV_ZERO_INLET_CLASSES`]).
#[cfg(test)]
#[path = "hvplib_tests.rs"]
mod hvplib_tests;
