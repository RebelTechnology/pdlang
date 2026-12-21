//! The signal send / receive plan (`s~` / `r~` / `throw~` / `catch~`).

use super::memo::*;
use super::pdparse;
use super::{
    pd_writer_first, sendrecv_class, sendrecv_ns, DelayPlan, HvGraphs, InletOrder, Patch, ReadKind,
    SendRecvPlan,
};
use pdlang_front::compat::{GraphRules, HostRules, OrderRules, RefusalText};
use pdlang_front::diag;
use pdlang_front::diag::{Code, Diag};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;

#[cfg(test)]
#[path = "sendrecv_tests.rs"]
mod sendrecv_tests;

impl SendRecvPlan {
    pub(super) fn build(patch: &Patch) -> Result<SendRecvPlan, Diag> {
        use std::collections::{HashMap, HashSet};
        let mut plan = SendRecvPlan {
            inlet_order: InletOrder::build(patch),
            delay: DelayPlan::build(patch)?,
            ..SendRecvPlan::default()
        };
        // Pd's DSP chain positions, and the order its sort walks the signal connections in (a fan-in's add order).
        if patch.compat.rules().order_rules() == OrderRules::Pd {
            if let Some(w) = super::delay::pd_dsp_walk(patch) {
                plan.pd_pos = Some(
                    w.order
                        .into_iter()
                        .enumerate()
                        .map(|(i, n)| (n, i))
                        .collect(),
                );
                plan.pd_walk = Some(
                    w.edges
                        .into_iter()
                        .enumerate()
                        .map(|(i, e)| (e, i))
                        .collect(),
                );
            }
        }
        // (node index, is_send, name), file order.
        let mut objs: Vec<(usize, bool, String)> = Vec::new();
        let mut nodes: Vec<&pdparse::Node> = patch.nodes.iter().collect();
        nodes.sort_by_key(|n| n.index);
        for n in nodes {
            let is_send = match sendrecv_class(&n.name) {
                Some(s) => s,
                None => continue,
            };
            // hvcc mode: pd2hv's signal send and receive objects read their first argument only (`PdSendObject` /
            // `PdReceiveObject`: `obj_args[0]`; the second is read only for the control `s` / `r`), so the
            // arguments after the name are not read; an `@`-led one (`@raw` makes a send a host parameter) is not
            // modelled and keeps the refusal below.
            let hv_extra_ok = |rest: &[pdparse::Arg]| {
                patch.compat.rules().host_rules() == HostRules::Hvcc
                    && rest
                        .iter()
                        .all(|a| !matches!(a, pdparse::Arg::Sym(t) if t.starts_with('@')))
            };
            let name = match n.args.as_slice() {
                [pdparse::Arg::Sym(s)] if !s.contains('$') => s.clone(),
                [pdparse::Arg::Sym(s), rest @ ..] if !s.contains('$') && hv_extra_ok(rest) => {
                    s.clone()
                }
                [] => {
                    return Err(diag!(
                        "{} (node {}) has no name: an unnamed signal send/receive is not \
                         supported",
                        n.name,
                        n.index
                    )
                    .at_node(n.index, &n.name)
                    .code(Code::SignalBus))
                }
                [pdparse::Arg::Num(x)] => {
                    let why = match patch.compat.rules().refusal_text() {
                        RefusalText::Hvcc => "hvcc's handling of numeric names is unverified",
                        RefusalText::PdMode => {
                            "vanilla Pd does not create a signal send / receive whose name is a \
                             nonzero number: its name argument is a symbol, src/d_global.c"
                        }
                    };
                    return Err(diag!(
                        "{} (node {}) has a numeric name `{}`: not supported ({})",
                        n.name,
                        n.index,
                        x,
                        why
                    )
                    .at_node(n.index, &n.name));
                }
                [pdparse::Arg::Sym(s)] => {
                    return Err(diag!(
                        "{} (node {}) name `{}` contains `$`: dollar-argument names are not \
                         supported",
                        n.name,
                        n.index,
                        s
                    )
                    .at_node(n.index, &n.name)
                    .code(Code::DelayLine))
                }
                _ => {
                    return Err(diag!(
                        "{} (node {}) takes exactly one name argument, got {}",
                        n.name,
                        n.index,
                        n.args.len()
                    )
                    .at_node(n.index, &n.name)
                    .code(Code::SignalBus))
                }
            };
            // Structural checks (hard errors). The pd modes have dropped a signal edge into an `r~` / `catch~`
            // before this (Pd ignores it: `desugar::pd_drop_sig_into_bus_receives`), so an incoming edge left here
            // is hvcc mode's or carries messages.
            for e in &patch.edges {
                if e.src_node == n.index && is_send {
                    return Err(diag!(
                        "{} (node {}) has an outgoing edge (outlet {} -> node {}): a signal send has no \
                         outlet",
                        n.name, n.index, e.src_outlet, e.dst_node
                    ).at_node(n.index, &n.name));
                }
                if e.dst_node == n.index && !is_send && n.name == "catch~" {
                    return Err(diag!(
                        "catch~ (node {}) has an incoming edge (from node {}): hvcc's catch~ \
                         receive has no inlet (hv2ir: connects to out-of-range let)",
                        n.index,
                        e.src_node
                    )
                    .at_node(n.index, "catch~")
                    .code(Code::HvccPort));
                }
                if e.dst_node == n.index && !is_send {
                    return Err(diag!(
                        "{} (node {}) has an incoming edge (from node {}): hvcc rejects inlet \
                         connections to [receive~]",
                        n.name,
                        n.index,
                        e.src_node
                    )
                    .at_node(n.index, &n.name)
                    .code(Code::MessageIntoSignal));
                }
                if e.dst_node == n.index && is_send && e.dst_inlet != InletIdx::new(0) {
                    return Err(diag!(
                        "{} (node {}) inlet {} is connected: signal sends have one inlet",
                        n.name,
                        n.index,
                        e.dst_inlet
                    )
                    .at_node(n.index, &n.name)
                    .code(Code::SignalBus));
                }
            }
            // Several connections into a signal send: hvcc moves
            // them all onto the `__varwrite~f` (remap_send_receive, order
            // preserved) and `cascade_expansion` sums them; the sum is lowered
            // by `resolve_signal(s~, 0)` like any other fan-in.
            objs.push((
                n.index.untyped(),
                is_send,
                format!("{}{}", sendrecv_ns(&n.name), name),
            ));
        }
        if objs.is_empty() {
            return Ok(plan);
        }
        // An s~ / r~ inside a signal sub-patch takes hvcc's per-graph order
        // (`sub_graph_reads`); every other patch keeps the historical rules below unchanged.
        // In libpd / pdlang mode the reference is Pd, not hvcc's per-graph order: `pd_reads` decides every read with a
        // connected writer by Pd's DSP sort, so a shape the hvcc model refuses takes the rules below instead (each read
        // it cannot place is that read's own error), and `pd_reads` then replaces them.
        if objs.iter().any(|(ni, _, _)| ni / pdparse::SUB_BASE != 0) {
            let saved = plan.reads.clone();
            match Self::sub_graph_reads(patch, &mut plan, &objs) {
                Ok(()) => {
                    Self::pd_reads(patch, &mut plan, &objs);
                    let links = plan.this_block_links();
                    plan.delay.pd_link_reads(patch, &links)?;
                    return Ok(plan);
                }
                Err(e) if patch.compat.rules().graph_rules() == GraphRules::Hvcc => return Err(e),
                Err(_) => plan.reads = saved,
            }
        }
        // A patch with delay lines AND signal sends / receives at its root is
        // lowered. In hvcc's root dict the kept graphs (every `delwrite~` / `delread~` / `vd~` instance) come first, then
        // the var objects `remap_send_receive` appends, then the objects reduce re-adds (dac~, binops): the delay-line
        // WRITES (kept leaves) run before every `__varwrite~f`, so a read reached by a kept leaf is the previous
        // sample's, and a delay-line READ whose only leaf is a var write (or a dac~) runs after its table's write, which
        // is exactly the order `DelayPlan` already gives a reader outside its own writer's input chain. The var order
        // therefore only needs the extra leaf class (`HvGraphs::var_reach`); the delay model itself is unchanged.
        let delay_on = !plan.delay.is_empty();

        // Name registration order: first s~/r~ object of each name (file order).
        let mut names: Vec<String> = Vec::new();
        for (_, _, nm) in &objs {
            if !names.contains(nm) {
                names.push(nm.clone());
            }
        }
        // Connected sends per name (hvcc's s_list), file order.
        let s_list = |nm: &str| -> Vec<usize> {
            objs.iter()
                .filter(|(ni, s, n)| {
                    *s && n == nm
                        && patch
                            .edges
                            .iter()
                            .any(|e| e.dst_node == NodeId::from_untyped(*ni))
                })
                .map(|(ni, _, _)| *ni)
                .collect()
        };
        // hvcc's write order (remap order).
        let mut writes: Vec<usize> = Vec::new();
        for nm in &names {
            writes.extend(s_list(nm));
        }
        // Backward reachability (all edges) from each write's s~ node.
        let ancestors = |start: usize| -> HashSet<usize> {
            let mut seen: HashSet<usize> = HashSet::new();
            let mut stack = vec![start];
            while let Some(x) = stack.pop() {
                for e in patch
                    .edges
                    .iter()
                    .filter(|e| e.dst_node == NodeId::from_untyped(x))
                {
                    if seen.insert(e.src_node.untyped()) {
                        stack.push(e.src_node.untyped());
                    }
                }
            }
            seen
        };
        let anc: Vec<HashSet<usize>> = writes.iter().map(|w| ancestors(*w)).collect();
        let write_pos: HashMap<usize, usize> =
            writes.iter().enumerate().map(|(i, w)| (*w, i)).collect();

        // The user-facing name (without hvcc's namespace prefix) for messages.
        let disp = |nm: &str| -> String {
            nm.strip_prefix("sndrcv_sig_")
                .or_else(|| nm.strip_prefix("thrwctch_sig_"))
                .unwrap_or(nm)
                .to_string()
        };
        // The leaves that reach a read: `(a kept leaf reaches it, position in `writes` of the first var write whose
        // chain does)`. Without delay lines: the historical rule (var writes only). With delay lines: the leaf classes
        // of `HvGraphs::var_reach`; an unmodelled leaf is the read's own error.
        let hg = HvGraphs::delay(patch);
        let reach = |ri: usize| -> Result<(bool, Option<usize>), Diag> {
            if !delay_on {
                return Ok((false, anc.iter().position(|a| a.contains(&ri))));
            }
            let r = hg.var_reach(ri, &writes)?;
            Ok((
                r.kept,
                r.vars
                    .iter()
                    .filter_map(|s| write_pos.get(s))
                    .min()
                    .copied(),
            ))
        };
        for (ri, is_send, nm) in &objs {
            if *is_send {
                continue;
            }
            let sends = s_list(nm);
            let is_catch = patch
                .node(NodeId::from_untyped(*ri))
                .map(|n| n.name == "catch~")
                .unwrap_or(false);
            let (kept, first) = if sends.is_empty() {
                (false, None)
            } else {
                match reach(*ri) {
                    Ok(x) => x,
                    Err(cause) => {
                        plan.reads.insert(
                            *ri,
                            ReadKind::Error(
                                diag!(
                                    "{} (node {}) `{}` in a patch with delwrite~/delread~: {}",
                                    if is_catch { "catch~" } else { "r~" },
                                    ri,
                                    disp(nm),
                                    cause
                                )
                                .at_node(
                                    NodeId::from_untyped(*ri),
                                    if is_catch { "catch~" } else { "r~" },
                                ),
                            ),
                        );
                        continue;
                    }
                }
            };
            // The read runs before the var write of send `s` iff a kept leaf reaches it, or the first var leaf that
            // does is `s`'s own or an earlier one.
            let delayed = |s: usize| kept || matches!(first, Some(j) if write_pos[&s] >= j);
            if is_catch {
                // catch~ = hvcc's receive in the `thrwctch_sig_`
                // namespace. 1 throw: exactly the r~ rule. >= 2 throws: one
                // `__add~f` per catch~ over per-throw reads, each read delayed iff
                // the earliest write whose chain contains the catch~ is at or
                // before that throw's own write (all reads of one catch~ feed one
                // add tree, so they are scheduled together).
                let kind = match sends.len() {
                    0 => ReadKind::Error(
                        diag!(
                            "catch~ (node {}) `{}` has no connected throw~ with that name: hvcc drops \
                             it and its connections (not reproduced in pdlang)",
                            ri,
                            disp(nm)
                        ).at_node(NodeId::from_untyped(*ri), "catch~")
                        .code(Code::SignalBus),
                    ),
                    1 => {
                        let s = sends[0];
                        if delayed(s) {
                            ReadKind::Delayed(s)
                        } else {
                            ReadKind::Alias(s)
                        }
                    }
                    _ => ReadKind::Mix(sends.iter().map(|s| (*s, delayed(*s))).collect()),
                };
                plan.reads.insert(*ri, kind);
                continue;
            }
            let nm = &disp(nm);
            let kind = match sends.len() {
                0 => ReadKind::Error(
                    diag!(
                        "r~ (node {}) `{}` has no connected s~ with that name: hvcc drops it and its \
                         connections (unconnected-inlet semantics not reproduced in pdlang)",
                        ri,
                        nm
                    ).at_node(NodeId::from_untyped(*ri), "r~")
                    .code(Code::SignalBus),
                ),
                1 => {
                    let s = sends[0];
                    if delayed(s) {
                        ReadKind::Delayed(s)
                    } else {
                        ReadKind::Alias(s)
                    }
                }
                2 if kept => ReadKind::Error(diag!(
                    "r~ (node {}) `{}` with 2 sends lies inside the input chain of a delay-line writer: hvcc's \
                     per-send read order for that shape is not verified",
                    ri, nm
                ).at_node(NodeId::from_untyped(*ri), "r~")),
                2 => match first {
                    None => ReadKind::Sum2(sends[0], sends[1]),
                    Some(_) => ReadKind::Error(diag!(
                        "r~ (node {}) `{}` with 2 sends lies inside a s~ input chain: hvcc's \
                         per-send read order for that shape is not verified",
                        ri, nm
                    ).at_node(NodeId::from_untyped(*ri), "r~")),
                },
                k => ReadKind::Error(
                    diag!(
                        "r~ (node {}) `{}` has {} connected s~: only 1 or 2 sends are verified \
                         against hvcc",
                        ri,
                        nm,
                        k
                    ).at_node(NodeId::from_untyped(*ri), "r~")
                    .code(Code::SignalBus),
                ),
            };
            plan.reads.insert(*ri, kind);
        }
        Self::pd_reads(patch, &mut plan, &objs);
        let links = plan.this_block_links();
        plan.delay.pd_link_reads(patch, &links)?;
        Ok(plan)
    }

    /// Every read that takes its writer's value of the same sample, as `(writer node, read node)`: an alias, each
    /// writer of a `Sum2`, and each element of a `Mix` / `PdSum` that is not delayed. Sorted, for a stable order.
    fn this_block_links(&self) -> Vec<(NodeId, NodeId)> {
        let mut out: Vec<(NodeId, NodeId)> = Vec::new();
        for (r, k) in &self.reads {
            match k {
                ReadKind::Alias(s) => {
                    out.push((NodeId::from_untyped(*s), NodeId::from_untyped(*r)))
                }
                ReadKind::Sum2(a, b) => out.extend(
                    [(*a, *r), (*b, *r)]
                        .map(|(s, d)| (NodeId::from_untyped(s), NodeId::from_untyped(d))),
                ),
                ReadKind::Mix(e) | ReadKind::PdSum(e) => out.extend(
                    e.iter()
                        .filter(|(_, d)| !*d)
                        .map(|(s, _)| (NodeId::from_untyped(*s), NodeId::from_untyped(*r))),
                ),
                ReadKind::Delayed(_) | ReadKind::Block(_) | ReadKind::Zero | ReadKind::Error(_) => {
                }
            }
        }
        out.sort_unstable();
        out
    }

    /// Under `-fcompat=libpd` / `pdlang`, an `r~` / `receive~` with ONE
    /// connected `s~` and every `catch~` with a connected `throw~` follow Pd 0.56-5 instead of hvcc. Pd's `s~` copies
    /// its input into a per-name block buffer (`sigsend_perform`, d_global.c) and `r~` copies that buffer out
    /// (`sigreceive_perform`); `throw~` adds its input into the `catch~` buffer (`sigthrow_perform`) and `catch~` outputs
    /// and clears it (`sigcatch_perform`). The `r~` / `catch~` has no signal inlet, so it is a source of Pd's DSP sort
    /// (`pd_writer_first`, delay.rs): when the sort reaches it before the writer, it reads the writer's PREVIOUS
    /// 64-sample block (zero in the first one, `ReadKind::Block`), otherwise the current block. A shape the sort model
    /// cannot decide becomes that read's own error, never a guessed order. A name with 2+ `s~` or 2+
    /// `catch~` binds the first-created one, as Pd does (`ReadKind::Zero` for the reads that get nothing). A read with
    /// no connected writer of its name reads zero, as in Pd (`sigreceive_perform` with no sender, or an `s~` /
    /// `throw~` whose input is zero; `catch~`'s buffer with nothing added), with an `unsent-receive` warning
    /// (`unmatched_warning`) when its outlet is connected; every other read keeps the plan built above, and hvcc mode is untouched (there such a
    /// read stays refused: hvcc drops the box and its connections).
    fn pd_reads(patch: &Patch, plan: &mut SendRecvPlan, objs: &[(usize, bool, String)]) {
        if patch.compat.rules().graph_rules() == GraphRules::Hvcc {
            return;
        }
        let connected = |ni: usize| {
            patch
                .edges
                .iter()
                .any(|e| e.dst_node == NodeId::from_untyped(ni))
        };
        let undecided = |cls: &str, ri: usize, nm: &str, cause: String| {
            ReadKind::Error(diag!(
                "{} (node {}) `{}`: under -fcompat=libpd or pdlang it reads its writer's current or previous block by \
                 Pd's DSP sort order, which pdlang cannot decide here: {}",
                cls, ri, nm, cause
            ).at_node(NodeId::from_untyped(ri), cls))
        };
        for (ri, is_send, nm) in objs {
            if *is_send {
                continue;
            }
            let cls = patch
                .node(NodeId::from_untyped(*ri))
                .map(|n| n.name.clone())
                .unwrap_or_default();
            let disp = nm
                .strip_prefix("sndrcv_sig_")
                .or_else(|| nm.strip_prefix("thrwctch_sig_"))
                .unwrap_or(nm);
            let is_catch = cls == "catch~";
            // A name with 2+ `s~` (for an `r~`) or 2+ `catch~` is "multiply
            // defined" in Pd, and `pd_findbyclass` (m_pd.c) binds the first-created object: the bind list runs newest
            // first and the last match wins. Creation order is node order inside one canvas.
            let dups: Vec<usize> = objs
                .iter()
                .filter(|(ni, s, n)| {
                    n == nm
                        && if is_catch {
                            !*s && patch
                                .node(NodeId::from_untyped(*ni))
                                .map(|x| x.name == "catch~")
                                .unwrap_or(false)
                        } else {
                            *s
                        }
                })
                .map(|(ni, _, _)| *ni)
                .collect();
            let bound: Option<usize> = if dups.len() >= 2 {
                let cv = |ni: usize| ni / pdparse::SUB_BASE;
                if dups.iter().any(|d| cv(*d) != cv(dups[0])) {
                    plan.reads.insert(
                        *ri,
                        undecided(
                            &cls,
                            *ri,
                            disp,
                            format!(
                                "its name has {} {} in different canvases, and which one Pd creates first is not \
                                 modelled",
                                dups.len(),
                                if is_catch { "catch~" } else { "s~" }
                            ),
                        ),
                    );
                    continue;
                }
                dups.iter().min().copied()
            } else {
                None
            };
            if is_catch && matches!(bound, Some(b) if b != *ri) {
                plan.reads.insert(*ri, ReadKind::Zero);
                continue;
            }
            let sends: Vec<usize> = match bound {
                Some(b) if !is_catch => {
                    if !connected(b) {
                        plan.reads.insert(*ri, ReadKind::Zero);
                        continue;
                    }
                    vec![b]
                }
                _ => objs
                    .iter()
                    .filter(|(ni, s, n)| *s && n == nm && connected(*ni))
                    .map(|(ni, _, _)| *ni)
                    .collect(),
            };
            if sends.is_empty() {
                plan.reads.insert(*ri, ReadKind::Zero);
                // A read whose outlet feeds nothing has no effect, and warns nothing.
                if patch
                    .edges
                    .iter()
                    .any(|e| e.src_node == NodeId::from_untyped(*ri))
                {
                    pdlang_control::control::warn::emit(unmatched_warning(
                        objs, *ri, &cls, nm, disp,
                    ));
                }
                continue;
            }
            if !is_catch && sends.len() != 1 {
                continue;
            }
            // Per writer: does Pd's sort run it before this read?
            let mut first: Vec<(usize, bool)> = Vec::new();
            let mut err: Option<String> = None;
            for s in &sends {
                match pd_writer_first(patch, NodeId::from_untyped(*s), NodeId::from_untyped(*ri)) {
                    Ok(wf) => first.push((*s, wf)),
                    Err(cause) => {
                        err = Some(cause.into_text());
                        break;
                    }
                }
            }
            if let Some(cause) = err {
                plan.reads.insert(*ri, undecided(&cls, *ri, disp, cause));
                continue;
            }
            let kind = if let [(s, wf)] = first.as_slice() {
                if *wf {
                    ReadKind::Alias(*s)
                } else {
                    ReadKind::Block(*s)
                }
            } else {
                // 2+ throw~: the catch~ buffer is the sum, in Pd's DSP order, of the throws sorted after the catch~
                // (added the block before) and then of those sorted before it (added this block).
                let mut order: Vec<usize> = sends.clone();
                let mut bad: Option<String> = None;
                // Insertion sort by Pd's chain order (a pair the model cannot order is the read's error).
                let mut sorted: Vec<usize> = Vec::new();
                for s in order.drain(..) {
                    let mut at = sorted.len();
                    for (k, t) in sorted.iter().enumerate() {
                        match pd_writer_first(
                            patch,
                            NodeId::from_untyped(s),
                            NodeId::from_untyped(*t),
                        ) {
                            Ok(true) => {
                                at = k;
                                break;
                            }
                            Ok(false) => {}
                            Err(cause) => {
                                bad = Some(cause.into_text());
                                break;
                            }
                        }
                    }
                    if bad.is_some() {
                        break;
                    }
                    sorted.insert(at, s);
                }
                if let Some(cause) = bad {
                    plan.reads.insert(*ri, undecided(&cls, *ri, disp, cause));
                    continue;
                }
                let wf = |s: usize| first.iter().any(|(t, w)| *t == s && *w);
                let mut elems: Vec<(usize, bool)> = sorted
                    .iter()
                    .filter(|s| !wf(**s))
                    .map(|s| (*s, true))
                    .collect();
                elems.extend(sorted.iter().filter(|s| wf(**s)).map(|s| (*s, false)));
                ReadKind::PdSum(elems)
            };
            plan.reads.insert(*ri, kind);
        }
    }

    /// Resolve every `r~` of a patch with an `s~` / `r~` inside a signal
    /// sub-patch by hvcc's per-graph order (`HvGraphs::var_read_first`, quotes fm7 [R1]-[R13]). A read and
    /// its one connected `s~` in one canvas: `var_read_first` (several names in a canvas take hvcc's remap order as
    /// modelled, with an `unproven-signal-order` warning in hvcc mode). hvcc mode also orders a read whose sends are in
    /// another graph (the root among them), and a `catch~` of several throws, by `cross_graph_read`, and a send whose
    /// input chain holds a delay-line object by the same leaf model the delay plan uses (`HvGraphs::before`). The pd
    /// modes refuse those shapes here (every send / receive inside sub-canvases, every object of a name in ONE canvas,
    /// no delay-line object in an `s~`'s input chain) and take the root rules and Pd's sort instead (`pd_reads`).
    /// Anything else: refused with its cause.
    fn sub_graph_reads(
        patch: &Patch,
        plan: &mut SendRecvPlan,
        objs: &[(usize, bool, String)],
    ) -> Result<(), Diag> {
        use std::collections::{HashMap, HashSet};
        let cv = |ni: usize| ni / pdparse::SUB_BASE;
        let nm_of = |ni: usize| {
            patch
                .node(NodeId::from_untyped(ni))
                .map(|n| n.name.clone())
                .unwrap_or_default()
        };
        // hvcc mode orders a read against a send in another graph by hvcc's per-graph order (`HvGraphs::before`,
        // below); the pd modes take Pd's sort (`pd_reads`) from the root rules, so these shapes stay refused here.
        let pd = patch.compat.rules().graph_rules() == GraphRules::Pd;
        if let Some((ni, _, _)) = objs.iter().find(|(ni, _, _)| pd && cv(*ni) == 0) {
            return Err(diag!(
                "{} (node {}): a signal send / receive at the root of a patch that has one inside a signal \
                 sub-patch: their order across graphs is not modelled",
                nm_of(*ni),
                ni
            ).at_node(NodeId::from_untyped(*ni), &nm_of(*ni)));
        }
        let mut canvas_of_name: HashMap<&str, usize> = HashMap::new();
        for (ni, _, nm) in objs {
            if let Some(c) = canvas_of_name.insert(nm.as_str(), cv(*ni)) {
                if pd && c != cv(*ni) {
                    return Err(diag!(
                        "{} (node {}): the signal send / receive name is used in two graphs (sub-canvases {} and \
                         {}): hvcc's order of its var across graphs is not modelled",
                        nm_of(*ni),
                        ni,
                        c,
                        cv(*ni)
                    ).at_node(NodeId::from_untyped(*ni), &nm_of(*ni)));
                }
            }
        }
        let connected = |ni: usize| {
            patch
                .edges
                .iter()
                .any(|e| e.dst_node == NodeId::from_untyped(ni))
        };
        let mut send_names: HashMap<usize, HashSet<&str>> = HashMap::new();
        for (ni, is_send, nm) in objs {
            if *is_send && connected(*ni) {
                send_names.entry(cv(*ni)).or_default().insert(nm.as_str());
            }
        }
        // The connected sends of each canvas in hvcc's remap order. `remap_send_receive` (hv2ir HeavyGraph.py) walks
        // the names of `local_vars` in the order each name was FIRST registered (a dict keyed by name, filled as the
        // objects are built: file order, and every object of a name is in one canvas here, so the name's first
        // object in node order) and, per name, `add_object`s its `__varwrite~f` at the end of the send's graph. So
        // inside one graph the var writes follow the kept objects in that name order, and reduce re-adds the replaced
        // objects after them (`HvGraphs::var_read_first`). One name per canvas is proven (the quotes of the hvcc
        // order model); several names take this order as modelled, with an `unproven-signal-order` warning naming it
        // (hvcc mode only, once the plan is built).
        let name_of = |ni: usize| -> &str {
            objs.iter()
                .find(|(x, _, _)| *x == ni)
                .map(|(_, _, n)| n.as_str())
                .unwrap_or("")
        };
        let first_of = |nm: &str| {
            objs.iter()
                .filter(|(_, _, n)| n == nm)
                .map(|(ni, _, _)| *ni)
                .min()
                .unwrap_or(usize::MAX)
        };
        let mut vars_of: HashMap<usize, Vec<usize>> = HashMap::new();
        for (ni, is_send, _) in objs {
            if *is_send && connected(*ni) {
                vars_of.entry(cv(*ni)).or_default().push(*ni);
            }
        }
        for v in vars_of.values_mut() {
            v.sort_by_key(|ni| (first_of(name_of(*ni)), *ni));
        }
        let mut multi: Vec<usize> = send_names
            .iter()
            .filter(|(_, v)| v.len() > 1)
            .map(|(c, _)| *c)
            .collect();
        multi.sort();
        let mut warnings: Vec<pdlang_control::control::warn::Warning> = Vec::new();
        for c in multi {
            let order = &vars_of[&c];
            let named: Vec<String> = order
                .iter()
                .map(|ni| {
                    let nm = name_of(*ni);
                    let nm = nm
                        .strip_prefix("sndrcv_sig_")
                        .or_else(|| nm.strip_prefix("thrwctch_sig_"))
                        .unwrap_or(nm);
                    format!("`{}` (node {})", nm, ni)
                })
                .collect();
            warnings.push(pdlang_control::control::warn::Warning::new(
                pdlang_control::control::warn::UNPROVEN_SIGNAL_ORDER,
                order.first().copied().map(NodeId::from_untyped),
                format!(
                    "{} (node {}): a sub-patch holds connected signal sends of {} names, whose order in hvcc's \
                     schedule is not proven; pdlang assumes hvcc writes them in the order their names first appear \
                     ({}), so a signal receive's value may differ from hvcc's by one block",
                    nm_of(order[0]),
                    order[0],
                    send_names[&c].len(),
                    named.join(", then ")
                ),
            )
            .about(&nm_of(order[0])));
        }
        let ancestors = |start: usize| -> HashSet<usize> {
            let mut seen: HashSet<usize> = HashSet::new();
            let mut stack = vec![start];
            while let Some(x) = stack.pop() {
                for e in patch
                    .edges
                    .iter()
                    .filter(|e| e.dst_node == NodeId::from_untyped(x))
                {
                    if seen.insert(e.src_node.untyped()) {
                        stack.push(e.src_node.untyped());
                    }
                }
            }
            seen
        };
        let hg = HvGraphs::delay(patch);
        for (ri, is_send, nm) in objs {
            if *is_send {
                // hvcc mode: the send's var write is a leaf of its graph, ordered against the delay-line reads and
                // writes by `HvGraphs::before` (the delay plan) and against its reads below, from one model.
                if pd && !plan.delay.is_empty() && connected(*ri) {
                    if let Some(d) = ancestors(*ri).into_iter().find(|x| {
                        patch
                            .node(NodeId::from_untyped(*x))
                            .map(|n| {
                                pdlang_control::control::SIGSUB_DELAY_CLASSES
                                    .contains(&n.name.as_str())
                            })
                            .unwrap_or(false)
                    }) {
                        return Err(diag!(
                            "{} (node {}): its input chain holds the delay-line object node {}: the order of a \
                             signal send against the delay line's reads and writes is not modelled",
                            nm_of(*ri),
                            ri,
                            d
                        ).at_node(NodeId::from_untyped(*ri), &nm_of(*ri)));
                    }
                }
                continue;
            }
            let disp = nm
                .strip_prefix("sndrcv_sig_")
                .or_else(|| nm.strip_prefix("thrwctch_sig_"))
                .unwrap_or(nm);
            let sends: Vec<usize> = objs
                .iter()
                .filter(|(ni, s, n)| *s && n == nm && connected(*ni))
                .map(|(ni, _, _)| *ni)
                .collect();
            let is_catch = nm_of(*ri) == "catch~";
            if sends.iter().any(|s| cv(*s) != cv(*ri)) || (is_catch && sends.len() >= 2) {
                plan.reads
                    .insert(*ri, Self::cross_graph_read(patch, *ri, disp, &sends)?);
                continue;
            }
            let kind = match sends.as_slice() {
                [] if is_catch => ReadKind::Error(
                    diag!(
                        "catch~ (node {}) `{}` has no connected throw~ with that name: hvcc drops it and its \
                         connections (not reproduced in pdlang)",
                        ri,
                        disp
                    ).at_node(NodeId::from_untyped(*ri), "catch~")
                    .code(Code::SignalBus),
                ),
                [] => ReadKind::Error(
                    diag!(
                        "r~ (node {}) `{}` has no connected s~ with that name: hvcc drops it and its \
                         connections (unconnected-inlet semantics not reproduced in pdlang)",
                        ri,
                        disp
                    ).at_node(NodeId::from_untyped(*ri), "r~")
                    .code(Code::SignalBus),
                ),
                [s] if !patch.edges.iter().any(|e| e.src_node == NodeId::from_untyped(*ri)) => ReadKind::Alias(*s), // value unused
                [s] => {
                    let vars = vars_of.get(&cv(*s)).map(Vec::as_slice).unwrap_or(&[]);
                    let first = hg.var_read_first(*s, *ri, vars).map_err(|cause| {
                        cause.map_text(|cause| {
                            format!(
                                "{} (node {}) `{}` inside a signal sub-patch: {}",
                                nm_of(*ri),
                                ri,
                                disp,
                                cause
                            )
                        })
                        .at_node(NodeId::from_untyped(*ri), &nm_of(*ri))
                    })?;
                    if first {
                        ReadKind::Delayed(*s)
                    } else {
                        ReadKind::Alias(*s)
                    }
                }
                _ => {
                    return Err(diag!(
                        "{} (node {}) `{}` inside a signal sub-patch has {} connected s~: only one is modelled",
                        nm_of(*ri),
                        ri,
                        disp,
                        sends.len()
                    ).at_node(NodeId::from_untyped(*ri), &nm_of(*ri))
                    .code(Code::SignalBus))
                }
            };
            plan.reads.insert(*ri, kind);
        }
        if patch.compat.rules().refusal_text() == RefusalText::Hvcc {
            warnings
                .into_iter()
                .for_each(pdlang_control::control::warn::emit);
        }
        Ok(())
    }

    /// hvcc mode: the read kind of signal receive / catch node `ri` (`disp` its name) whose connected sends `sends`
    /// include one in another graph, or of a `catch~` with several throws. `remap_send_receive` gives each send a `__varwrite~f`, a leaf of the send's
    /// graph, and the receive a `__varread~f`, a root of its own graph placed at the first leaf that reaches it; a
    /// sub-patch is one object of its parent whose body runs at its place. `HvGraphs::before(ri, s)` is that order in
    /// the two objects' nearest common graph: the read runs before the write (the previous sample, `Delayed`) or
    /// after it (the current one, `Alias`). An `r~` with two sends sums their current samples (`Sum2`, hvcc's
    /// `__add~f`), a `catch~` mixes its throws (`Mix`); any other shape, or an order the model does not prove, is
    /// refused with its cause.
    fn cross_graph_read(
        patch: &Patch,
        ri: usize,
        disp: &str,
        sends: &[usize],
    ) -> Result<ReadKind, Diag> {
        let hg = HvGraphs::bus(patch);
        let cls = patch
            .node(NodeId::from_untyped(ri))
            .map(|n| n.name.clone())
            .unwrap_or_default();
        if !patch
            .edges
            .iter()
            .any(|e| e.src_node == NodeId::from_untyped(ri))
        {
            return Ok(ReadKind::Alias(sends[0])); // value unused
        }
        let mut delayed: Vec<(usize, bool)> = Vec::new();
        for s in sends {
            let first = hg.before(ri, *s).map_err(|cause| {
                cause.map_text(|cause| {
                    format!(
                        "{} (node {}) `{}`: its signal send `{}` (node {}) is in another graph, and hvcc's order of \
                         the two is not proven: {}",
                        cls,
                        ri,
                        disp,
                        patch.node(NodeId::from_untyped(*s)).map(|n| n.name.as_str()).unwrap_or(""),
                        s,
                        cause
                    )
                })
                .at_node(NodeId::from_untyped(ri), &cls)
            })?;
            delayed.push((*s, first));
        }
        let one = |(s, d): (usize, bool)| {
            if d {
                ReadKind::Delayed(s)
            } else {
                ReadKind::Alias(s)
            }
        };
        match (cls == "catch~", delayed.as_slice()) {
            (_, [x]) => Ok(one(*x)),
            (true, _) => Ok(ReadKind::Mix(delayed)),
            (false, [(a, false), (b, false)]) => Ok(ReadKind::Sum2(*a, *b)),
            (false, _) => Err(diag!(
                "{} (node {}) `{}` has {} connected signal sends, one in another graph: only one, or two whose \
                 current samples it sums, is modelled",
                cls,
                ri,
                disp,
                sends.len()
            ).at_node(NodeId::from_untyped(ri), &cls)),
        }
    }

    /// Intern the 64-sample block ring written by `s~` / `throw~` node `s`.
    pub(super) fn block_slot(&self, s: usize) -> usize {
        let mut v = self.blocks.borrow_mut();
        match v.iter().position(|x| *x == s) {
            Some(i) => i,
            None => {
                v.push(s);
                v.len() - 1
            }
        }
    }

    /// A `tabreceive~` (`recv`) that runs before the `tabsend~` `sender` of its table: intern the sender's 64-sample ring
    /// (seeded with the table's first points, `data`) and note the receiver's read of it.
    pub(super) fn tab_ring(&self, recv: usize, sender: usize, data: &std::rc::Rc<[f32]>) {
        self.block_slot(sender);
        let mut rings = self.tab_rings.borrow_mut();
        if !rings.iter().any(|(r, _)| *r == recv) {
            rings.push((recv, sender));
        }
        let mut seeds = self.tab_seeds.borrow_mut();
        if !seeds.iter().any(|(s, _)| *s == sender) {
            seeds.push((sender, data.clone()));
        }
    }

    /// Intern the one-sample var slot written by `s~` node `s`.
    pub(super) fn var_slot(&self, s: usize) -> usize {
        let mut v = self.vars.borrow_mut();
        match v.iter().position(|x| *x == s) {
            Some(i) => i,
            None => {
                v.push(s);
                v.len() - 1
            }
        }
    }

    /// Every delayed read the sample start seeds into the memo, as `(memo key, block ring, slot)`: the read's node (or
    /// its per-throw element key, for a `catch~` sum) and the slot of its writer in `var_sends` (a one-sample var) or
    /// `blk_sends` (a block ring, `block`). A read whose writer is in neither list has no entry, so nothing seeds it.
    /// Ordered by read node, and by element within a `catch~` sum.
    pub(super) fn seeded_reads(
        &self,
        var_sends: &[usize],
        blk_sends: &[usize],
    ) -> Vec<(MemoKey, bool, usize)> {
        let mut reads: Vec<(&usize, &ReadKind)> = self.reads.iter().collect();
        reads.sort_by_key(|x| *x.0);
        let mut out: Vec<(MemoKey, bool, usize)> = Vec::new();
        let slot_of = |sends: &[usize], s: usize| sends.iter().position(|x| *x == s);
        for (r, kind) in reads {
            match kind {
                ReadKind::Delayed(s) => {
                    if let Some(slot) = slot_of(var_sends, *s) {
                        out.push((node_key(*r), false, slot));
                    }
                }
                // The delayed per-throw reads of a catch~ sum.
                ReadKind::Mix(elems) => {
                    for (i, (s, delayed)) in elems.iter().enumerate() {
                        if let (true, Some(slot)) = (*delayed, slot_of(var_sends, *s)) {
                            out.push((catch_elem_key(*r, 2 * i), false, slot));
                        }
                    }
                }
                ReadKind::Block(s) => {
                    if let Some(slot) = slot_of(blk_sends, *s) {
                        out.push((node_key(*r), true, slot));
                    }
                }
                ReadKind::PdSum(elems) => {
                    for (i, (s, prev)) in elems.iter().enumerate() {
                        if let (true, Some(slot)) = (*prev, slot_of(blk_sends, *s)) {
                            out.push((catch_elem_key(*r, 2 * i), true, slot));
                        }
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// Refuses a resolved tree that holds a delayed read nothing seeds (`seeded_reads`): its `r~` / `catch~` has a
    /// writer whose var or block ring was interned after the lists were taken, so the memo would lack the read's value
    /// and evaluating it would fail. `trees` are every resolved tree the per-sample body evaluates.
    pub(super) fn check_seeded<'a>(
        &self,
        patch: &Patch,
        var_sends: &[usize],
        blk_sends: &[usize],
        trees: impl IntoIterator<Item = &'a super::Signal>,
    ) -> Result<(), Diag> {
        use std::collections::HashSet;
        let seeded: HashSet<MemoKey> = self
            .seeded_reads(var_sends, blk_sends)
            .into_iter()
            .map(|(key, _, _)| key)
            .collect();
        // A `VarRead`'s memo key is its read node or one of that read's element keys (`resolve_receive_delay`). The
        // check order: the read nodes' own keys by ascending node, then the element keys by node and element,
        // descending.
        let mut nodes: Vec<usize> = Vec::new();
        let mut elems: Vec<(usize, usize)> = Vec::new();
        for (r, kind) in &self.reads {
            match kind {
                ReadKind::Delayed(_) | ReadKind::Block(_) => nodes.push(*r),
                ReadKind::Mix(e) | ReadKind::PdSum(e) => {
                    elems.extend((0..e.len()).map(|i| (*r, 2 * i)))
                }
                _ => {}
            }
        }
        nodes.sort_unstable();
        elems.sort_unstable_by(|a, b| b.cmp(a));
        let keys: Vec<(MemoKey, usize)> = (nodes.into_iter().map(|r| (node_key(r), r)))
            .chain(elems.into_iter().map(|(r, j)| (catch_elem_key(r, j), r)))
            .collect();
        for t in trees {
            for (key, r) in &keys {
                if let Some(super::Signal::VarRead(_, _)) = t.find(*key) {
                    if !seeded.contains(key) {
                        let name = patch
                            .node(NodeId::from_untyped(*r))
                            .map(|n| n.name.clone())
                            .unwrap_or_else(|| "r~".to_string());
                        return Err(diag!(
                            "{} (node {}): a delayed read whose writer's var or block ring is not seeded at the \
                             sample start (internal error: the signal's value would be unavailable)",
                            name, r
                        ).at_node(NodeId::from_untyped(*r), &name));
                    }
                }
            }
        }
        Ok(())
    }
}

/// The `unsent-receive` warning of a pd-mode signal read `ri` (class `cls`, namespaced name `nm`, shown as `disp`) that
/// no connected writer feeds, so it reads zero. With no writer of the name at all Pd says so: `receive~` posts
/// "receive~ NAME: no matching send" (`sigreceive_set`, d_global.c), `catch~` posts nothing; with writers of the name
/// whose inputs are all unconnected, each writes its zero input.
fn unmatched_warning(
    objs: &[(usize, bool, String)],
    ri: usize,
    cls: &str,
    nm: &str,
    disp: &str,
) -> pdlang_control::control::warn::Warning {
    let is_catch = cls == "catch~";
    let writer = if is_catch { "throw~" } else { "s~" };
    let any_writer = objs.iter().any(|(_, s, n)| *s && n == nm);
    let text = match (any_writer, is_catch) {
        (false, false) => format!(
            "`{}` (node {}): no s~ is named `{}`: it reads zero, as in Pd (which posts \"receive~ {}: no matching \
             send\")",
            cls, ri, disp, disp
        ),
        (false, true) => format!(
            "`catch~` (node {}): no throw~ is named `{}`: it outputs zero, as in Pd",
            ri, disp
        ),
        (true, _) => format!(
            "`{}` (node {}): no {} named `{}` has a connected input: it {} zero, as in Pd",
            cls,
            ri,
            writer,
            disp,
            if is_catch { "outputs" } else { "reads" }
        ),
    };
    pdlang_control::control::warn::Warning::new(
        pdlang_control::control::warn::UNSENT_RECEIVE,
        Some(NodeId::from_untyped(ri)),
        text,
    )
    .about(cls)
}
