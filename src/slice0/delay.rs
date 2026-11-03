//! The delay family (`delwrite~` / `delread~` / `delread4~` / `vd~`): tables, readers, `DelayPlan`.

use super::*;

/// Default compile-time maximum sample rate (Hz) for the delay-line capacity
/// (cycle 32, ctx ABI Option A, Plan D62): native and wasm32. thumbv7em (OWL)
/// uses `DEFAULT_MAX_SR_ARM`. Only patches with `delwrite~` are affected.
pub const DEFAULT_MAX_SR: u32 = 96000;
/// Default compile-time maximum sample rate for thumbv7em-none-eabihf (OWL runs
/// at 48 kHz).
pub const DEFAULT_MAX_SR_ARM: u32 = 48000;
/// Upper bound on one delay table's capacity (floats): 16 Mi samples = 64 MiB.
/// Larger tables are a hard error (and would overflow `pdlang_ctx_size`'s i32).
pub(super) const DELAY_MAX_CAP: u32 = 1 << 24;

/// One `delwrite~ <name> <ms>` table (cycle 32, R25 / Plan D62).
#[derive(Debug, Clone)]
pub(super) struct DelayTable {
    /// The `delwrite~` node index.
    pub(super) writer: usize,
    pub(super) name: String,
    /// The write delay in ms, rounded to f32 (hvcc's `58.6435f` C literal).
    pub(super) wms: f32,
    /// cycle 33: `Some(size)` for a bare `table del-<name> <size>` read only by
    /// vd~ (no delwrite~; `writer` is then the `table` node): hvcc's
    /// `hTable_init(size)` zero buffer, never written, head 0.
    pub(super) bare: Option<u32>,
}

/// One `delread~ <name> <ms>` (cycle 32).
#[derive(Debug, Clone)]
pub(super) struct DelayReader {
    pub(super) node: usize,
    /// Index into `DelayPlan::tables`.
    pub(super) table: usize,
    /// The read delay in ms, rounded to f32.
    pub(super) rms: f32,
    /// hvcc schedules this `__tabread~f` BEFORE its table's `__tabwrite~f` in
    /// the sample (the reader lies in the writer's input chain: feedback).
    pub(super) read_first: bool,
}

/// Fixed-delay `delwrite~` / `delread~` plan (cycle 32, R25, `docs/DESIGN-delay.md`),
/// built once per patch. hvcc's four `__delay` timers form a STATIC schedule
/// (design §2): per table a ring buffer of `size` samples and a write head `w`
/// (reset at k·size), per reader a read head `r` starting at `size - trunc(D)`
/// (reset each time it reaches `size`), all computed at init from sr. So there
/// is NO runtime scheduler: `pdlang_init` computes size and the read heads with
/// hvcc's exact float32 op chain and the per-sample body advances wrapping heads.
///
/// Signal order (the only thing that matters when `trunc(D) mod size == 0`, i.e.
/// the read head equals the write head): hvcc's `order_signal_objects` puts
/// every `__tabwrite~f` (a leaf) with its not-yet-ordered input chain before the
/// readers that are not in that chain. Measured in hvcc's GENERATED `process()`
/// (evidence `harness/evidence/delay-cycle32.txt` §1): write-then-read for the
/// verbatim patch, for a `delread~` placed BEFORE the `delwrite~` in file order,
/// for two readers, and read-then-write when the reader feeds its own writer
/// (feedback). Shapes whose order was NOT verified are hard errors: a reader in
/// the input chain of ANOTHER table's writer (cascaded delays; cycles 95 / 96: `build`
/// retries that in hvcc's per-graph order). Signal `s~` / `r~` / `throw~` / `catch~` in the
/// same patch (cycle 96, `SendRecvPlan`): hvcc puts the var objects after every kept graph in
/// the root dict (quotes96 VS06-VS08), so the delay-line writes run before every var write and
/// a read of a table outside its own writer's chain runs after that write whichever var leaf
/// reaches it; only the var reads' own order needs `HvGraphs::var_reach`.
#[derive(Debug, Default)]
pub(super) struct DelayPlan {
    pub(super) tables: Vec<DelayTable>,
    /// Every `delread~` node, file order.
    pub(super) readers: Vec<DelayReader>,
    /// Indices into `readers` of the readers the graph walk reached, in
    /// first-encounter order (state is allocated only for these).
    pub(super) used: std::cell::RefCell<Vec<usize>>,
    /// Every `vd~` / `delread4~` node, file order (cycle 33).
    pub(super) vds: Vec<VdReader>,
    /// Indices into `vds` of the reached vd~ that read a `delwrite~` table, in
    /// first-encounter order.
    pub(super) used_vd: std::cell::RefCell<Vec<usize>>,
    /// Cycle 66 (B74 (b)): `Some` iff a delay-line object sits inside a signal sub-patch: every
    /// read and write in hvcc's per-graph signal order (`hv_delay_seq`); the emission then runs
    /// them in this order instead of the historical read-first / writes / read-after phases.
    pub(super) hv_seq: Option<Vec<DelOp>>,
}

/// One `vd~ <name>` / `delread4~ <name>` (cycle 33, B14).
#[derive(Debug, Clone)]
pub(super) struct VdReader {
    pub(super) node: usize,
    /// Index into `DelayPlan::tables` (a `delwrite~` table, or a bare
    /// `table del-<name> <size>` — hvcc's verbatim `test-vd.pd` — which is
    /// never written, so every read is 0 and hvcc's output is +0.0).
    pub(super) table: usize,
}

/// The single `<name>` arg of a `vd~` / `delread4~` (hard errors for every
/// unverified form, as `delay_args`).
pub(super) fn vd_name(n: &pdparse::Node) -> Result<String, String> {
    // Cycle 69 (w1-fm5): hvcc's libs/pd/vd~.pd / delread4~.pd read only `$1` (`@hv_arg $1 table string "" true`,
    // quotes fm5-cycle69 [VD1] [VD2]): a creation arg after the name is unused by hvcc, so it is ignored here too
    // (FascinationMachine's pingpong2vd~.pd: `vd~ $0-ping 100`). The name's own checks are unchanged.
    let args = match n.args.as_slice() {
        [first, _, ..] => std::slice::from_ref(first),
        a => a,
    };
    match args {
        [pdparse::Arg::Sym(s)] if s.contains('$') => Err(format!(
            "{} (node {}) table name `{}` contains `$`: dollar-argument names are not supported",
            n.name, n.index, s
        )),
        [pdparse::Arg::Sym(s)] => Ok(s.clone()),
        [pdparse::Arg::Num(x)] => Err(format!(
            "{} (node {}) has a numeric table name `{}`: not supported (unverified)",
            n.name, n.index, x
        )),
        [] => Err(format!(
            "{} (node {}) has no table name: `{} <name>` is required",
            n.name, n.index, n.name
        )),
        _ => Err(format!(
            "{} (node {}) takes exactly one arg (<name>), got {}",
            n.name,
            n.index,
            n.args.len()
        )),
    }
}

/// The `(name, ms)` creation args of a `delwrite~` / `delread~` (hard errors for
/// every unverified form: missing / non-numeric / non-positive ms, `$` names,
/// numeric names, extra args).
pub(super) fn delay_args(n: &pdparse::Node) -> Result<(String, f32), String> {
    let name = match n.args.first() {
        Some(pdparse::Arg::Sym(s)) if s.contains('$') => {
            return Err(format!(
                "{} (node {}) table name `{}` contains `$`: dollar-argument names are not \
                 supported",
                n.name, n.index, s
            ))
        }
        Some(pdparse::Arg::Sym(s)) => s.clone(),
        Some(pdparse::Arg::Num(x)) => {
            return Err(format!(
                "{} (node {}) has a numeric table name `{}`: not supported (unverified)",
                n.name, n.index, x
            ))
        }
        None => {
            return Err(format!(
                "{} (node {}) has no table name: `{} <name> <ms>` is required",
                n.name, n.index, n.name
            ))
        }
    };
    let ms = match n.args.get(1) {
        Some(pdparse::Arg::Num(x)) => *x,
        Some(pdparse::Arg::Sym(s)) => {
            return Err(format!(
                "{} (node {}) delay time `{}` is not a number",
                n.name, n.index, s
            ))
        }
        None => {
            return Err(format!(
                "{} (node {}) has no delay time: `{} <name> <ms>` is required (hvcc's \
                 defaults are not verified)",
                n.name, n.index, n.name
            ))
        }
    };
    if n.args.len() > 2 {
        return Err(format!(
            "{} (node {}) takes exactly two args (<name> <ms>), got {}",
            n.name,
            n.index,
            n.args.len()
        ));
    }
    let ms32 = arg_f32(ms);
    if ms32.is_nan() || ms32 <= 0.0 || ms32.is_infinite() {
        return Err(format!(
            "{} (node {}) delay time {} ms must be a positive finite number (unverified \
             otherwise)",
            n.name, n.index, ms
        ));
    }
    Ok((name, ms32))
}

/// Cycle 72 (w1-fm8, B-OP5 step 8): an edge from a SIGNAL outlet into `delread~`'s inlet 0 (its
/// `inlet delay-ms`, a control inlet in hvcc's libs/pd/delread~.pd) carries nothing in hvcc: the
/// `__inlet` forwards control connections only (HIrInlet.get_ir_on_message, quotes fm8-cycle72 [D3]) and
/// the signal buffer it is given is read by no object (the generated C computes the source and drops the
/// buffer, measured on `d72a`). Vanilla Pd refuses to make a signal -> control connection (the edge is
/// dropped at load), so both leave the delay at its creation argument. True only for a source pdlang knows
/// to have signal outlets only (a lowered signal class other than the signal -> control ones); every other
/// edge into `delread~` keeps its refusal.
pub(super) fn delread_dropped_signal_edge(patch: &Patch, e: &pdparse::Edge) -> bool {
    if e.dst_inlet != 0 {
        return false;
    }
    match patch.nodes.iter().find(|m| m.index == e.src_node) {
        Some(src) => {
            src.kind == pdparse::NodeKind::Object
                && crate::control::is_signal_only_outlet_class(&src.name)
        }
        None => false,
    }
}

impl DelayPlan {
    pub(super) fn build(patch: &Patch) -> Result<DelayPlan, String> {
        match Self::build_in(patch, false) {
            // Cycle 95 (w2-delfan): a cascaded / cross-coupled shape the historical (cycle 32) rules refuse is tried in
            // hvcc's per-graph order (`hv_delay_seq`, the model a delay line inside a sub-patch takes). hvcc orders the
            // ROOT graph with the same `order_signal_objects` it uses for a sub-canvas (quotes95d DF09 DF10); the model
            // refuses with its cause any shape it does not prove. A shape that still fails keeps the historical text.
            Err(e) if e.contains("cascaded delay lines") => {
                // Cycle 96: a refusal of the retry that names its own cause (an `s~` chain holding a delay-line object) is
                // the more specific text; every other failure keeps the historical one.
                Self::build_in(patch, true).map_err(|e2| {
                    if e2.contains("(B15, cycle 96)") {
                        e2
                    } else {
                        e
                    }
                })
            }
            r => r,
        }
    }

    fn build_in(patch: &Patch, force_hv: bool) -> Result<DelayPlan, String> {
        use std::collections::HashSet;
        let mut plan = DelayPlan::default();
        // Cycle 66 (B74 (b)): a delay-line object inside a signal sub-patch takes hvcc's per-graph
        // order (`hv_delay_seq`); every other patch keeps the historical rules below unchanged.
        let hv_mode = force_hv
            || patch.nodes.iter().any(|n| {
                crate::control::SIGSUB_DELAY_CLASSES.contains(&n.name.as_str())
                    && patch
                        .nesting
                        .get(&n.index)
                        .map(|d| d.0 > 1)
                        .unwrap_or(false)
            });
        if hv_mode {
            // Cycle 71 (w1-fm7): when every signal send / receive is inside a sub-canvas,
            // `SendRecvPlan::sub_graph_reads` orders them (or refuses with its cause), and this delay model refuses
            // any delay-line order an `s~` leaf would decide (`s~` is neither kept nor replaced in `before`).
            let sr_all_sub = patch
                .nodes
                .iter()
                .filter(|n| sendrecv_class(&n.name).is_some())
                .all(|n| n.index / pdparse::SUB_BASE != 0);
            // Cycle 96 (w2-delsr, B15): cascaded lines forced into the per-graph order (`force_hv`) with NO delay-line
            // object inside a sub-patch and every signal send / receive at the ROOT: the var leaves sit after every kept
            // leaf of the root dict (quotes96 VS06 VS07 VS08), so they never decide a delay read's order -- unless an
            // `s~`'s input chain holds a delay-line object, which stays refused (below).
            let sub_delay = patch.nodes.iter().any(|n| {
                crate::control::SIGSUB_DELAY_CLASSES.contains(&n.name.as_str())
                    && patch
                        .nesting
                        .get(&n.index)
                        .map(|d| d.0 > 1)
                        .unwrap_or(false)
            });
            let sr_all_root = patch
                .nodes
                .iter()
                .filter(|n| sendrecv_class(&n.name).is_some())
                .all(|n| n.index / pdparse::SUB_BASE == 0);
            let root_vars = force_hv && !sub_delay && sr_all_root;
            if root_vars {
                for s in patch.nodes.iter().filter(|n| {
                    sendrecv_class(&n.name) == Some(true)
                        && patch.edges.iter().any(|e| e.dst_node == n.index)
                }) {
                    // the delay-line objects among the input-chain ancestors of this send
                    let mut seen: HashSet<usize> = HashSet::new();
                    let mut st = vec![s.index];
                    while let Some(x) = st.pop() {
                        for e in patch.edges.iter().filter(|e| e.dst_node == x) {
                            if seen.insert(e.src_node) {
                                st.push(e.src_node);
                            }
                        }
                    }
                    if let Some(d) = patch.nodes.iter().find(|m| {
                        seen.contains(&m.index)
                            && (crate::control::SIGSUB_DELAY_CLASSES.contains(&m.name.as_str()))
                    }) {
                        return Err(format!(
                            "{} (node {}): its input chain holds the delay-line object node {} in a patch with cascaded \
                             delay lines: the order of that read against the signal send's var read is not modelled \
                             (B15, cycle 96)",
                            s.name, s.index, d.index
                        ));
                    }
                }
            }
            if let Some(o) = patch.nodes.iter().find(|n| {
                HV_SEQ_OTHER_ORDER.contains(&n.name.as_str())
                    && !((sr_all_sub || root_vars)
                        && (if root_vars {
                            sendrecv_class(&n.name).is_some()
                        } else {
                            crate::control::SIGSUB_SENDRECV_CLASSES.contains(&n.name.as_str())
                        }))
            }) {
                return Err(format!(
                    "{} (node {}): a patch with a delay line inside a signal sub-patch AND a signal \
                     send / receive / throw / catch / table object is not lowered: their relative order \
                     in hvcc's per-graph schedule is not modelled (B-OP3 S5, cycle 66)",
                    o.name, o.index
                ));
            }
        }
        let mut nodes: Vec<&pdparse::Node> = patch.nodes.iter().collect();
        nodes.sort_by_key(|n| n.index);
        for n in &nodes {
            #[allow(clippy::single_match)]
            match n.name.as_str() {
                "delwrite~" => {
                    let (name, wms) = delay_args(n)?;
                    if let Some(t) = plan.tables.iter().find(|t| t.name == name) {
                        return Err(format!(
                            "delwrite~ (node {}) table `{}` is already written by delwrite~ \
                             (node {}): two delwrite~ with one name are not supported",
                            n.index, name, t.writer
                        ));
                    }
                    for e in patch.edges.iter() {
                        if e.src_node == n.index {
                            return Err(format!(
                                "delwrite~ (node {}) has an outgoing edge (outlet {} -> node {}): \
                                 delwrite~ has no outlet",
                                n.index, e.src_outlet, e.dst_node
                            ));
                        }
                        if e.dst_node == n.index && e.dst_inlet != 0 {
                            return Err(format!(
                                "delwrite~ (node {}) inlet {} is connected: delwrite~ has one \
                                 signal inlet",
                                n.index, e.dst_inlet
                            ));
                        }
                    }
                    // Cycle 95 (w2-delfan, B-OP7 (i)): SEVERAL signal connections into the inlet are summed as
                    // for every other inlet. hvcc's delwrite~ is a `__graph` whose single `inlet~ -~>` feeds
                    // `__tabwrite~f` (quotes95d DF01); `cascade_expansion` folds the inlet's signal connections
                    // left to right into `__add~f`s in list order, descending into graphs (DF04), and the list
                    // order is the connect order as permuted by the reduce of the sources (DF06 DF07 DF08) --
                    // exactly the order `resolve_signal` -> `InletOrder` already replays for every inlet (the
                    // writer's input is resolved through it, build.rs). The sum is evaluated before the write
                    // (DF09 DF10), so a `delread~` / `vd~` among the sources is the "read before write" case
                    // `read_first` already marks. What stays refused: no connection at all, and a connection
                    // repeated from one source outlet (a repeated `#X connect`; hvcc's treatment is not proven).
                    let ins = patch.edges.iter().filter(|e| e.dst_node == n.index).count();
                    if ins == 0 {
                        return Err(format!(
                            "delwrite~ (node {}) has 0 connections into its inlet: an unconnected \
                             delwrite~ is unverified (exactly one connection, or a fan-in of \
                             several, is lowered)",
                            n.index
                        ));
                    }
                    // (hvcc sums a repeated connection twice -- measured, `harness/evidence/delfan-cycle95/logs/dup_check.log`
                    // -- and the hv-mode path below has always lowered it that way; outside it the refusal stays because
                    // `tests::delay_hard_errors` pins the repeated connection as an error.)
                    if let Some((i, e)) = patch
                        .edges
                        .iter()
                        .filter(|e| e.dst_node == n.index)
                        .enumerate()
                        .find(|(i, e)| {
                            !hv_mode
                                && patch
                                    .edges
                                    .iter()
                                    .filter(|f| f.dst_node == n.index)
                                    .take(*i)
                                    .any(|f| {
                                        f.src_node == e.src_node && f.src_outlet == e.src_outlet
                                    })
                        })
                    {
                        return Err(format!(
                            "delwrite~ (node {}) has the connection from node {} outlet {} \
                             repeated (connection {} of {}): a repeated connection is not \
                             lowered (exactly one connection per source outlet is supported)",
                            n.index,
                            e.src_node,
                            e.src_outlet,
                            i + 1,
                            ins
                        ));
                    }
                    plan.tables.push(DelayTable {
                        writer: n.index,
                        name,
                        wms,
                        bare: None,
                    });
                }
                _ => {}
            }
        }
        for n in &nodes {
            if n.name != "delread~" {
                continue;
            }
            let (name, rms) = delay_args(n)?;
            for e in patch.edges.iter() {
                if e.dst_node == n.index && delread_dropped_signal_edge(patch, e) {
                    continue;
                }
                if e.dst_node == n.index {
                    return Err(format!(
                        "delread~ (node {}) has an incoming edge (from node {} into inlet {}): \
                         runtime delay-time messages are not supported (no control scheduler)",
                        n.index, e.src_node, e.dst_inlet
                    ));
                }
                if e.src_node == n.index && e.src_outlet != 0 {
                    return Err(format!(
                        "delread~ (node {}) outlet {} is connected: delread~ has one outlet",
                        n.index, e.src_outlet
                    ));
                }
            }
            let table = plan
                .tables
                .iter()
                .position(|t| t.name == name)
                .ok_or_else(|| {
                    format!(
                        "delread~ (node {}) reads table `{}` but no delwrite~ writes it",
                        n.index, name
                    )
                })?;
            let wms = plan.tables[table].wms;
            if rms > wms {
                return Err(format!(
                    "delread~ (node {}) delay {} ms is longer than its delwrite~ `{}` ({} ms): \
                     not supported (hvcc's head wraps the u32 and asserts)",
                    n.index, rms, name, wms
                ));
            }
            plan.readers.push(DelayReader {
                node: n.index,
                table,
                rms,
                read_first: false,
            });
        }
        // Bare `table <name> <n>` objects (cycle 33): only as the zero table of a
        // vd~ with no delwrite~ (verbatim test-vd.pd). A bare table that shares
        // its name with a delwrite~'s `del-<name>` table is unverified.
        let mut bare: Vec<(String, usize)> = Vec::new();
        for n in &nodes {
            if n.name != "table" {
                continue;
            }
            if let Some(pdparse::Arg::Sym(tn)) = n.args.first() {
                if let Some(t) = plan
                    .tables
                    .iter()
                    .find(|t| format!("del-{}", t.name) == *tn)
                {
                    return Err(format!(
                        "table (node {}) `{}` has the name of delwrite~ (node {})'s table: \
                         two tables with one name are not supported (unverified)",
                        n.index, tn, t.writer
                    ));
                }
                bare.push((tn.clone(), n.index));
            }
        }
        for n in &nodes {
            if n.name != "vd~" && n.name != "delread4~" {
                continue;
            }
            let name = vd_name(n)?;
            for e in patch.edges.iter() {
                if e.dst_node == n.index && e.dst_inlet != 0 {
                    return Err(format!(
                        "{} (node {}) inlet {} is connected: {} has one signal inlet",
                        n.name, n.index, e.dst_inlet, n.name
                    ));
                }
                if e.src_node == n.index && e.src_outlet != 0 {
                    return Err(format!(
                        "{} (node {}) outlet {} is connected: {} has one outlet",
                        n.name, n.index, e.src_outlet, n.name
                    ));
                }
            }
            // Cycle 86 (B78 BF-25): an unconnected delay-time inlet is a zero delay (resolve.rs, quotes86 DL20).
            let ins = patch.edges.iter().filter(|e| e.dst_node == n.index).count();
            if ins > 1 {
                return Err(format!(
                    "{} (node {}) has {} connections into its delay-time inlet: fan-in into \
                     vd~ is not verified",
                    n.name, n.index, ins
                ));
            }
            let table = match plan.tables.iter().position(|t| t.name == name) {
                Some(ti) => ti,
                None => {
                    let tn = format!("del-{}", name);
                    let b = bare.iter().find(|(b, _)| *b == tn).map(|(_, i)| *i);
                    match b.and_then(|bi| patch.node(bi)) {
                        Some(bn) => {
                            let size = match bn.args.as_slice() {
                                [_, pdparse::Arg::Num(x)]
                                    if *x >= 1.0
                                        && x.fract() == 0.0
                                        && *x <= DELAY_MAX_CAP as f64 =>
                                {
                                    *x as u32
                                }
                                _ => {
                                    return Err(format!(
                                        "table (node {}) `{}` read by {} (node {}): only `table \
                                         <name> <size>` with a constant integer size in [1, {}] \
                                         is supported",
                                        bn.index, tn, n.name, n.index, DELAY_MAX_CAP
                                    ))
                                }
                            };
                            if patch
                                .edges
                                .iter()
                                .any(|e| e.src_node == bn.index || e.dst_node == bn.index)
                            {
                                return Err(format!(
                                    "table (node {}) `{}` is connected: messages to tables are \
                                     not supported (no control scheduler)",
                                    bn.index, tn
                                ));
                            }
                            match plan.tables.iter().position(|t| t.writer == bn.index) {
                                Some(ti) => ti,
                                None => {
                                    plan.tables.push(DelayTable {
                                        writer: bn.index,
                                        name: name.clone(),
                                        wms: 0.0,
                                        bare: Some(size),
                                    });
                                    plan.tables.len() - 1
                                }
                            }
                        }
                        None => {
                            return Err(format!(
                                "{} (node {}) reads table `{}` but no delwrite~ writes it (and \
                                 there is no `table del-{} <size>`)",
                                n.name, n.index, name, name
                            ))
                        }
                    }
                }
            };
            plan.vds.push(VdReader {
                node: n.index,
                table,
            });
        }
        if plan.tables.is_empty() {
            return Ok(plan);
        }
        for (ti, t) in plan.tables.iter().enumerate() {
            if !plan.readers.iter().any(|r| r.table == ti)
                && !plan.vds.iter().any(|v| v.table == ti)
            {
                return Err(format!(
                    "delwrite~ (node {}) table `{}` has no delread~ / vd~: not supported \
                     (unverified)",
                    t.writer, t.name
                ));
            }
        }
        // Backward reachability (all edges) from each writer.
        let ancestors = |start: usize| -> HashSet<usize> {
            let mut seen: HashSet<usize> = HashSet::new();
            let mut stack = vec![start];
            while let Some(x) = stack.pop() {
                for e in patch.edges.iter().filter(|e| e.dst_node == x) {
                    if seen.insert(e.src_node) {
                        stack.push(e.src_node);
                    }
                }
            }
            seen
        };
        let anc: Vec<HashSet<usize>> = plan.tables.iter().map(|t| ancestors(t.writer)).collect();
        if hv_mode {
            // Cycle 66: every read / write in hvcc's order (cascades and cross-coupled lines
            // included); only a vd~ whose delay time depends on a delay read stays refused.
            let readers_nodes: HashSet<usize> = plan
                .readers
                .iter()
                .map(|r| r.node)
                .chain(plan.vds.iter().map(|v| v.node))
                .collect();
            for v in plan.vds.iter() {
                if let Some(r) = ancestors(v.node).iter().find(|x| readers_nodes.contains(x)) {
                    return Err(format!(
                        "vd~ (node {}) delay time depends on the delay-line read (node {}): that \
                         schedule is not verified",
                        v.node, r
                    ));
                }
            }
            let seq = hv_delay_seq(patch, &plan, &anc)?;
            for r in plan.readers.iter_mut() {
                let wi = seq.iter().position(|o| *o == DelOp::Write(r.table));
                let ri = seq.iter().position(|o| *o == DelOp::Read(r.node));
                r.read_first = matches!((ri, wi), (Some(a), Some(b)) if a < b);
            }
            plan.hv_seq = Some(seq);
            return Ok(plan);
        }
        for r in plan.readers.iter_mut() {
            for (ti, a) in anc.iter().enumerate() {
                if !a.contains(&r.node) {
                    continue;
                }
                if ti == r.table {
                    r.read_first = true;
                } else {
                    return Err(format!(
                        "delread~ (node {}) of table `{}` feeds delwrite~ (node {}) of table \
                         `{}`: the read/write order of cascaded delay lines in hvcc's schedule \
                         is not verified",
                        r.node,
                        plan.tables[r.table].name,
                        plan.tables[ti].writer,
                        plan.tables[ti].name
                    ));
                }
            }
        }
        // vd~ (cycle 33): hvcc's order verified (generated process(), evidence
        // vd-cycle33.txt) for a vd~ outside every writer's input chain (read
        // after all writes) and for a vd~ in ITS OWN writer's chain (feedback:
        // read before the write). A vd~ in another table's writer chain, or a
        // vd~ whose delay-time chain contains a delay-line read, is unverified.
        let readers_nodes: HashSet<usize> = plan
            .readers
            .iter()
            .map(|r| r.node)
            .chain(plan.vds.iter().map(|v| v.node))
            .collect();
        for v in plan.vds.iter() {
            for (ti, a) in anc.iter().enumerate() {
                if a.contains(&v.node) && v.table != ti {
                    return Err(format!(
                        "vd~ (node {}) feeds delwrite~ (node {}) of table `{}`, not its own \
                         table: the read/write order of cascaded delay lines in hvcc's schedule \
                         is not verified",
                        v.node, plan.tables[ti].writer, plan.tables[ti].name
                    ));
                }
            }
            if let Some(r) = ancestors(v.node).iter().find(|x| readers_nodes.contains(x)) {
                return Err(format!(
                    "vd~ (node {}) delay time depends on the delay-line read (node {}): that \
                     schedule is not verified",
                    v.node, r
                ));
            }
        }
        Ok(plan)
    }

    /// Intern vd~ node `node` (first encounter); index into `used_vd`.
    pub(super) fn use_vd(&self, node: usize) -> Option<usize> {
        let vi = self.vds.iter().position(|v| v.node == node)?;
        let mut u = self.used_vd.borrow_mut();
        Some(match u.iter().position(|x| *x == vi) {
            Some(i) => i,
            None => {
                u.push(vi);
                u.len() - 1
            }
        })
    }

    pub(super) fn is_empty(&self) -> bool {
        self.tables.is_empty()
    }

    /// Intern reader node `node` (first encounter) and return its index into `used`.
    pub(super) fn use_reader(&self, node: usize) -> Option<usize> {
        let ri = self.readers.iter().position(|r| r.node == node)?;
        let mut u = self.used.borrow_mut();
        Some(match u.iter().position(|x| *x == ri) {
            Some(i) => i,
            None => {
                u.push(ri);
                u.len() - 1
            }
        })
    }
}

// Cycle 95 (w2-delfan, B-OP7 (i)): signal fan-in into `delwrite~`.
#[cfg(test)]
mod fanin_cycle95_tests;
