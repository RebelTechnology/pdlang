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

/// Cycle 105 (B105 step 4): true once `build.rs` lowers a pd-mode table with `pd_cap_at` / `pd_size_ir` /
/// `pd_head_ir` (`harness/evidence/pddelay-cycle105/build-rs-hook.patch`, which also sets this; `build.rs` was
/// another worker's file in cycle 105). While false, `-fcompat=pdlib` keeps hvcc's delay rules (no half-on mode).
pub(super) const PD_DELAY_LOWERED: bool = true;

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
    /// Cycle 105 (B105 step 4): `-fcompat=pdlib` and no `vd~` / `delread4~` reads this table: Pd's buffer
    /// (`pd_cn_at` + 1 samples, `pd_size_ir`) instead of hvcc's. Always false in hvcc mode.
    pub(super) pd: bool,
}

/// Cycle 105 (B105 step 4): what a `delread~` on a pd-mode table (`DelayTable::pd`) needs at init.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct PdRead {
    /// The creation-argument delay in ms (f32, as Pd's `t_float`); 0 when the argument is missing.
    #[allow(dead_code)] // read by `pd_head_ir`
    pub(super) ms: f32,
    /// Pd's DSP chain runs the table's `delwrite~` before this reader (`zerodel` 0, minimum delay 0);
    /// false: after it (`zerodel` 64, minimum delay 64). `pd_writer_first`.
    pub(super) writer_first: bool,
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
    /// Cycle 105: `Some` iff the table is a pd-mode table (`DelayTable::pd`); then `rms` is unused.
    pub(super) pd: Option<PdRead>,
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

/// Cycle 105 (B105 step 4): the `(name, ms)` of a `delread~` on a pd-mode table. Pd's `delread~ <sym> <float>`
/// (`A_DEFSYM, A_DEFFLOAT`, d_delay.c): a missing delay is 0, and every finite delay is accepted (0, negative and
/// longer than the line clamp, `pd_delay_samples`). The name checks are `delay_args`'s.
pub(super) fn delread_args_pd(n: &pdparse::Node) -> Result<(String, f32), String> {
    let ms = match n.args.get(1) {
        None => 0.0f32,
        Some(pdparse::Arg::Num(x)) => arg_f32(*x),
        Some(pdparse::Arg::Sym(s)) => {
            return Err(format!(
                "{} (node {}) delay time `{}` is not a number",
                n.name, n.index, s
            ))
        }
    };
    if n.args.len() > 2 {
        return Err(format!(
            "{} (node {}) takes at most two args (<name> <ms>), got {}",
            n.name,
            n.index,
            n.args.len()
        ));
    }
    if !ms.is_finite() {
        return Err(format!(
            "{} (node {}) delay time {} ms is not finite",
            n.name, n.index, ms
        ));
    }
    // the name: `delay_args` on the name alone (its own error texts), with a stand-in delay.
    let mut probe = n.clone();
    probe.args.truncate(1);
    probe.args.push(pdparse::Arg::Num(1.0));
    let (name, _) = delay_args(&probe)?;
    Ok((name, ms))
}

/// Cycle 105 (B105 step 4): does Pd's DSP chain run `delwrite~` node `writer` before `delread~` node `reader`?
/// That decides `zerodel` (d_delay.c:284-285: 0 when the writer's `dsp` method already ran in this sort, else the
/// block size). Pd's sort (d_ugen.c `ugen_done_graph`, `canvas_dodsp` g_canvas.c:1443-1455): every object with a
/// `dsp` method is prepended to a list in creation order, so the list runs from the LAST created; each object with
/// no connected signal inlet (a source) is visited in list order and a depth-first walk schedules every object whose
/// signal inlets are all filled. So an object runs during the walk from the last-visited source among its signal
/// ancestors, the one created FIRST; `delread~` (no signal inlet) is a source. Hence: the writer runs first iff the
/// lowest-index source among its signal ancestors has a higher index than the reader. Modelled for a flat patch
/// (no sub-patch or abstraction: a sub-canvas sorts its own list when its `dsp` runs) whose signal edges pdlang
/// knows; every other shape is refused with its cause.
pub(super) fn pd_writer_first(patch: &Patch, writer: usize, reader: usize) -> Result<bool, String> {
    use std::collections::HashSet;
    let flat = patch.nesting.is_empty()
        && patch.canvases.is_empty()
        && patch.nodes.iter().all(|n| n.index < pdparse::SUB_BASE);
    if !flat {
        return Err(format!(
            "delread~ (node {}): under -fcompat=pdlib or pdlang its minimum delay follows Pd's DSP sort order, which is \
             modelled for a patch without sub-patches or abstractions only (B105 step 4, cycle 105)",
            reader
        ));
    }
    let name_of = |i: usize| patch.node(i).map(|n| n.name.as_str()).unwrap_or("");
    // The signal edges into `x` (an edge into delread~ is dropped by Pd at load, `delread_dropped_signal_edge`).
    let sig_in = |x: usize| -> Result<Vec<usize>, String> {
        let mut v = Vec::new();
        if name_of(x) == "delread~" {
            return Ok(v);
        }
        for e in patch.edges.iter().filter(|e| e.dst_node == x) {
            let s = name_of(e.src_node);
            if !s.ends_with('~') || matches!(s, "snapshot~" | "threshold~" | "env~") {
                continue; // a control outlet: not a DSP connection
            }
            if !crate::control::is_signal_only_outlet_class(s) {
                return Err(format!(
                    "delread~ (node {}): under -fcompat=pdlib or pdlang its minimum delay follows Pd's DSP sort order; the \
                     connection from {} (node {}) into node {} is not modelled (B105 step 4, cycle 105)",
                    reader, s, e.src_node, x
                ));
            }
            v.push(e.src_node);
        }
        Ok(v)
    };
    let mut seen: HashSet<usize> = HashSet::new();
    let mut stack = vec![writer];
    let mut first_src: Option<usize> = None;
    while let Some(x) = stack.pop() {
        let ins = sig_in(x)?;
        if ins.is_empty() && x != writer {
            first_src = Some(first_src.map_or(x, |m| m.min(x)));
        }
        for s in ins {
            if s == writer {
                return Err(format!(
                    "delwrite~ (node {}) is in a signal loop: Pd does not schedule it (DSP loop)",
                    writer
                ));
            }
            if seen.insert(s) {
                stack.push(s);
            }
        }
    }
    match first_src {
        Some(m) => Ok(m > reader),
        None => Err(format!(
            "delread~ (node {}): under -fcompat=pdlib or pdlang, delwrite~ (node {}) has no signal source (internal error)",
            reader, writer
        )),
    }
}

/// Cycle 115 (w1-envthr, D2): Pd 0.56-5's DSP chain order of a flat patch's `~` objects (d_ugen.c `ugen_done_graph` /
/// `ugen_doit`, `canvas_dodsp`): the sort list runs from the LAST created object; each one with no signal connection
/// in (a source) starts a depth-first walk; an object is scheduled when its last signal connection in is walked, and
/// an outlet's connections are walked newest first (`ugen_connect` prepends each to `o_connections`, and
/// `canvas_dodsp` adds them in file order). Control outlets (`env~`, `threshold~`, `snapshot~`) are no DSP
/// connections. `None` for a patch with sub-patches or abstractions, or a signal edge from a class whose outlets
/// pdlang does not know as signal-only (the caller keeps its own order then).
pub(super) fn pd_dsp_order(patch: &Patch) -> Option<Vec<usize>> {
    use std::collections::HashMap;
    let flat = patch.nesting.is_empty()
        && patch.canvases.is_empty()
        && patch.nodes.iter().all(|n| n.index < pdparse::SUB_BASE);
    if !flat {
        return None;
    }
    let name_of = |i: usize| patch.node(i).map(|n| n.name.as_str()).unwrap_or("");
    let is_dsp = |i: usize| name_of(i).ends_with('~');
    // signal edges, in file order
    let mut sig_edges = Vec::new();
    for e in &patch.edges {
        let s = name_of(e.src_node);
        if !s.ends_with('~') || matches!(s, "snapshot~" | "threshold~" | "env~") {
            continue;
        }
        if !crate::control::is_signal_only_outlet_class(s) || !is_dsp(e.dst_node) {
            return None;
        }
        if name_of(e.dst_node) == "delread~" {
            continue; // Pd drops it at load (delread~ has no signal inlet)
        }
        sig_edges.push(e);
    }
    let mut nin: HashMap<usize, usize> = HashMap::new();
    for e in &sig_edges {
        *nin.entry(e.dst_node).or_insert(0) += 1;
    }
    let mut order = Vec::new();
    let mut done: std::collections::HashSet<usize> = std::collections::HashSet::new();
    let mut objs: Vec<usize> = patch
        .nodes
        .iter()
        .filter(|n| n.kind == pdparse::NodeKind::Object && n.name.ends_with('~'))
        .map(|n| n.index)
        .collect();
    objs.sort_unstable();
    for &u in objs.iter().rev() {
        if done.contains(&u) || nin.get(&u).copied().unwrap_or(0) != 0 {
            continue;
        }
        doit(u, &sig_edges, &mut nin, &mut done, &mut order);
    }
    Some(order)
}

/// `ugen_doit`: schedule `x`, then walk its outlets in order, each outlet's connections newest first, recursing into
/// a child as soon as its last signal connection in is walked.
fn doit(
    x: usize,
    sig_edges: &[&pdparse::Edge],
    nin: &mut std::collections::HashMap<usize, usize>,
    done: &mut std::collections::HashSet<usize>,
    order: &mut Vec<usize>,
) {
    if !done.insert(x) {
        return;
    }
    order.push(x);
    let kids: Vec<(usize, usize)> = sig_edges
        .iter()
        .filter(|e| e.src_node == x)
        .map(|e| (e.src_outlet, e.dst_node))
        .collect();
    let mut outs: Vec<usize> = kids.iter().map(|k| k.0).collect();
    outs.sort_unstable();
    outs.dedup();
    for o in outs {
        for &(_, d) in kids.iter().filter(|k| k.0 == o).rev() {
            let c = nin.get_mut(&d).expect("counted");
            *c -= 1;
            if *c == 0 {
                doit(d, sig_edges, nin, done, order);
            }
        }
    }
}

/// Cycle 105 (B105 step 4): Pd's `delwrite~` length `c_n` at sample rate `sr` (d_delay.c:41-44,
/// `sigdelwrite_update`): `(int)(ms * sr * 0.001f)` in float32, at least 1, rounded up to a multiple of 4
/// (`SAMPBLK`), plus the block size 64.
#[allow(dead_code)] // read by build.rs once build-rs-hook.patch is applied (and by the tests)
pub(super) fn pd_cn_at(sr: f32, wms: f32) -> u64 {
    let n = ((wms * sr * 0.001f32) as i64).max(1);
    let n = n + ((-n) & 3);
    (n + 64) as u64
}

/// pd mode's table capacity at the compile-time max sample rate: `c_n + 1` samples, so a delay of the full
/// `c_n` (a reader Pd runs before its writer) fits the per-sample ring.
#[allow(dead_code)] // read by build.rs once build-rs-hook.patch is applied (and by the tests)
pub(super) fn pd_cap_at(sr: u32, wms: f32) -> u64 {
    pd_cn_at(sr as f32, wms) + 1
}

/// Pd's rounded delay `(int)(0.5 + sr_ms * ms)` (d_delay.c:243-244): `sr_ms` is `(t_float)(sr * 0.001)` (double
/// product, d_delay.c:276), the product with `ms` is float32, the add of 0.5 double, then C truncation.
#[allow(dead_code)] // read by build.rs once build-rs-hook.patch is applied (and by the tests)
pub(super) fn pd_round_ms(sr: f32, ms: f32) -> i64 {
    let srms = (sr as f64 * 0.001) as f32;
    (0.5f64 + (srms * ms) as f64) as i64
}

/// Pd's effective `delread~` delay in samples (the lag of its output behind the `delwrite~` input): `delsamps =
/// clamp(R + n - zerodel, n, c_n)` (d_delay.c:243-247) read `delsamps` behind the write phase, which already holds
/// this block (`zerodel` 0, writer first) or not yet (`zerodel` n). So `clamp(R, 0, c_n - 64)` when the writer runs
/// first and `clamp(R, 64, c_n)` when it runs after (n = 64, the root block).
#[allow(dead_code)] // read by build.rs once build-rs-hook.patch is applied (and by the tests)
pub(super) fn pd_delay_samples(sr: f32, ms: f32, wms: f32, writer_first: bool) -> u64 {
    let cn = pd_cn_at(sr, wms) as i64;
    let zerodel = if writer_first { 0 } else { 64 };
    let del = (pd_round_ms(sr, ms) + 64 - zerodel).clamp(64, cn);
    (del - (64 - zerodel)) as u64
}

/// Cycle 105 (B105 step 4): the init IR of a pd-mode table's ring size `S = min(c_n + 1, cap)` (`pd_cn_at`), as
/// `(S, (float) S)`. `srf` is `(float) sr`.
#[allow(clippy::too_many_arguments)]
#[allow(dead_code)] // read by build.rs once build-rs-hook.patch is applied (and by the tests)
pub(super) fn pd_size_ir<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    srf: FloatValue<'ctx>,
    wms: f32,
    cap: u32,
    ti: usize,
) -> (IntValue<'ctx>, FloatValue<'ctx>) {
    let b = builder;
    let m = b
        .build_float_mul(
            f32t.const_float(wms as f64),
            srf,
            &format!("pdel{}_msr", ti),
        )
        .unwrap();
    let n = b
        .build_float_mul(
            m,
            f32t.const_float(0.001f32 as f64),
            &format!("pdel{}_n", ti),
        )
        .unwrap();
    let ni = b
        .build_float_to_signed_int(n, i32t, &format!("pdel{}_ni", ti))
        .unwrap();
    let one = i32t.const_int(1, false);
    let gt = b
        .build_int_compare(IntPredicate::SGT, ni, one, &format!("pdel{}_gt1", ti))
        .unwrap();
    let n1 = b
        .build_select(gt, ni, one, &format!("pdel{}_n1", ti))
        .unwrap()
        .into_int_value();
    let n3 = b
        .build_int_add(n1, i32t.const_int(3, false), &format!("pdel{}_n3", ti))
        .unwrap();
    let n4 = b
        .build_and(
            n3,
            i32t.const_int((-4i32) as u32 as u64, false),
            &format!("pdel{}_n4", ti),
        )
        .unwrap();
    let s = b
        .build_int_add(n4, i32t.const_int(65, false), &format!("pdel{}_s", ti))
        .unwrap();
    let capv = i32t.const_int(cap as u64, false);
    let le = b
        .build_int_compare(IntPredicate::ULE, s, capv, &format!("pdel{}_lecap", ti))
        .unwrap();
    let size = b
        .build_select(le, s, capv, &format!("pdel{}_size", ti))
        .unwrap()
        .into_int_value();
    let sizef = b
        .build_unsigned_int_to_float(size, f32t, &format!("pdel{}_sizef", ti))
        .unwrap();
    (size, sizef)
}

/// Cycle 105 (B105 step 4): the init IR of a pd-mode reader's start head `r0` on a ring of `size` samples: `D =
/// pd_delay_samples` (bounded by `size - 1`, which is `c_n` unless the ring was capped by a sample rate above the
/// compile-time maximum), `r0 = D == 0 ? 0 : size - D`. Pd's round half up is computed exactly in float32:
/// `trunc(y) + (y - trunc(y) >= 0.5)` for `y = max(sr_ms * ms, 0)` (a negative `y` clamps to the minimum either way).
#[allow(clippy::too_many_arguments)]
#[allow(dead_code)] // read by build.rs once build-rs-hook.patch is applied (and by the tests)
pub(super) fn pd_head_ir<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    srf: FloatValue<'ctx>,
    rd: PdRead,
    size: IntValue<'ctx>,
    k: usize,
) -> IntValue<'ctx> {
    let b = builder;
    let f64t = f32t.get_context().f64_type();
    let sr64 = b
        .build_float_ext(srf, f64t, &format!("pdelr{}_sr64", k))
        .unwrap();
    let srms64 = b
        .build_float_mul(sr64, f64t.const_float(0.001), &format!("pdelr{}_srms64", k))
        .unwrap();
    let srms = b
        .build_float_trunc(srms64, f32t, &format!("pdelr{}_srms", k))
        .unwrap();
    let y = b
        .build_float_mul(
            srms,
            f32t.const_float(rd.ms as f64),
            &format!("pdelr{}_y", k),
        )
        .unwrap();
    let y0 = build_fp_binop_intrinsic(
        module,
        b,
        f32t,
        "llvm.maxnum.f32",
        y,
        f32t.const_float(0.0),
        &format!("pdelr{}_y0", k),
    );
    let yc = build_fp_binop_intrinsic(
        module,
        b,
        f32t,
        "llvm.minnum.f32",
        y0,
        f32t.const_float(DELAY_MAX_CAP as f64),
        &format!("pdelr{}_yc", k),
    );
    let t = unary_f32(module, b, f32t, "llvm.trunc.f32", yc);
    let fr = b.build_float_sub(yc, t, &format!("pdelr{}_fr", k)).unwrap();
    let up = b
        .build_float_compare(
            inkwell::FloatPredicate::OGE,
            fr,
            f32t.const_float(0.5),
            &format!("pdelr{}_up", k),
        )
        .unwrap();
    let ti = b
        .build_float_to_unsigned_int(t, i32t, &format!("pdelr{}_ti", k))
        .unwrap();
    let upi = b
        .build_int_z_extend(up, i32t, &format!("pdelr{}_upi", k))
        .unwrap();
    let r = b.build_int_add(ti, upi, &format!("pdelr{}_r", k)).unwrap();
    let cn = b
        .build_int_sub(size, i32t.const_int(1, false), &format!("pdelr{}_cn", k))
        .unwrap();
    let (lo, hi) = if rd.writer_first {
        (
            i32t.const_zero(),
            b.build_int_sub(cn, i32t.const_int(64, false), &format!("pdelr{}_hi", k))
                .unwrap(),
        )
    } else {
        (i32t.const_int(64, false), cn)
    };
    let ge = b
        .build_int_compare(IntPredicate::UGE, r, lo, &format!("pdelr{}_ge", k))
        .unwrap();
    let d1 = b
        .build_select(ge, r, lo, &format!("pdelr{}_d1", k))
        .unwrap()
        .into_int_value();
    let le = b
        .build_int_compare(IntPredicate::ULE, d1, hi, &format!("pdelr{}_le", k))
        .unwrap();
    let d = b
        .build_select(le, d1, hi, &format!("pdelr{}_d", k))
        .unwrap()
        .into_int_value();
    let z = b
        .build_int_compare(
            IntPredicate::EQ,
            d,
            i32t.const_zero(),
            &format!("pdelr{}_z", k),
        )
        .unwrap();
    let sd = b.build_int_sub(size, d, &format!("pdelr{}_sd", k)).unwrap();
    b.build_select(z, i32t.const_zero(), sd, &format!("pdelr{}_r0", k))
        .unwrap()
        .into_int_value()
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
                        pd: false,
                    });
                }
                _ => {}
            }
        }
        // Cycle 105 (B105 step 4): under `-fcompat=pdlib` a table no vd~ / delread4~ reads takes Pd's buffer and its
        // delread~ Pd's delay rule (`pd_delay_samples`). A table a vd~ also reads keeps hvcc's layout (vd~ in pd mode
        // is a later step). Pd's DSP sort is modelled for a flat patch only (`pd_writer_first`).
        let pd_mode = PD_DELAY_LOWERED && patch.compat.follows_pd();
        if pd_mode {
            let vd_names: HashSet<String> = nodes
                .iter()
                .filter(|n| n.name == "vd~" || n.name == "delread4~")
                .filter_map(|n| vd_name(n).ok())
                .collect();
            for t in plan.tables.iter_mut() {
                t.pd = !vd_names.contains(&t.name);
            }
        }
        for n in &nodes {
            if n.name != "delread~" {
                continue;
            }
            let pd_table = pd_mode
                && n.args
                    .first()
                    .and_then(|a| match a {
                        pdparse::Arg::Sym(s) => plan.tables.iter().find(|t| t.name == *s),
                        _ => None,
                    })
                    .map(|t| t.pd)
                    .unwrap_or(false);
            let (name, rms) = if pd_table {
                delread_args_pd(n)?
            } else {
                delay_args(n)?
            };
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
            // Cycle 105: pd mode clamps a delay longer than the line to the line (d_delay.c:246-247).
            if rms > wms && !pd_table {
                return Err(format!(
                    "delread~ (node {}) delay {} ms is longer than its delwrite~ `{}` ({} ms): \
                     not supported (hvcc's head wraps the u32 and asserts)",
                    n.index, rms, name, wms
                ));
            }
            let pd = if pd_table {
                Some(PdRead {
                    ms: rms,
                    writer_first: pd_writer_first(patch, plan.tables[table].writer, n.index)?,
                })
            } else {
                None
            };
            plan.readers.push(DelayReader {
                node: n.index,
                table,
                rms,
                read_first: false,
                pd,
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
                                        pd: false,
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
            plan.check_pd_order()?;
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
        plan.check_pd_order()?;
        Ok(plan)
    }

    /// Cycle 105: a pd-mode reader whose writer Pd runs first may have a zero delay, which the per-sample body
    /// produces only when it reads after the write. pdlang's order puts a reader first only when it feeds its own
    /// writer, which Pd also sorts first, so this refusal guards the model rather than a known patch.
    fn check_pd_order(&self) -> Result<(), String> {
        for r in self.readers.iter() {
            if let Some(p) = r.pd {
                if p.writer_first && r.read_first {
                    return Err(format!(
                        "delread~ (node {}): under -fcompat=pdlib or pdlang Pd runs its delwrite~ `{}` first but pdlang reads \
                         the line before the write: that order is not modelled (B105 step 4, cycle 105)",
                        r.node, self.tables[r.table].name
                    ));
                }
            }
        }
        Ok(())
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
#[cfg(test)]
mod pddelay_cycle105_tests;
