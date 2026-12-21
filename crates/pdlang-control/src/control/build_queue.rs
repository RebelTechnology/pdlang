//! Shared dispatch bodies and `build_queue`, the run-time queue path's entry point.

use super::host::{QUEUE_STMTS_REFUSAL, QUEUE_TARGETS_REFUSAL};
use super::hvinit::{order_init_code, pd_init_order};
use super::symvals::makefilename::{
    is_pd_mkfn_box, mkfn_domains, MkDoms, MkKind, MkSim, MKFN_ROUNDS,
};
use super::{
    assume_param_range, binop_always_stateful, binop_of, binop_of_mode, c_float_literal, cerr,
    delay_slot_count, env_args, exclusive_pairs, expand_queue, host_params, host_send_of,
    hv_hash_str, init_class, init_priority, is_hv_init_recv, is_midi_in_obj, is_midi_in_recv,
    is_pd_array_box, is_recv_obj, is_send_obj, is_signal_obj, line_words, lower_midi_remote_sends,
    order_init, pd_array_count_dyn, pd_array_onset_dyn, pd_array_specs, pd_bind_serial,
    pd_biquad_list, pd_delay_slots_max, pd_mtab_init, pd_sigset_box, pd_tab_set_names_rt,
    pend_walk_cap, pend_walk_cap_pd, plain_host_recvs_all, q_biquad_target, q_bp_target,
    q_has_phase_edge, q_line_target, q_lop_target, q_osc_phase_target, q_phasor_phase_target,
    q_print_class, q_print_label, q_sig_target, q_snap_node, q_thr_source, q_vcf_target,
    q_vsnap_class, qbus_name_in, queue_pd_slots_refusal, random_seed_map, recv_bound,
    refused_reason, runtime_named_sender, snapshot_signal_order, split_sent_host, table_defs,
    table_resolves, timing_bound, timing_bound_count, timing_bound_feeder, timing_bound_range,
    timing_bound_rel, touches_delay, unop_of, uses_control_tables, vcf_q_values, Arg, Edge,
    ExternKind, HashMap, HashSet, HostParam, InitRx, Node, NodeKind, Patch, PdArraySpec, QAtom,
    QCond, QDelay, QEnv, QMemo, QProc, QShape, QSim, QSnap, QStmt, QTarget, QueuePlan, SynOrigin,
    TableDef, HOST_MAX_FLOATS, HOST_SEL_ID_MAX, HV_DELAY_SLOTS, HV_IF, MAX_QUEUE_FLAT_STMTS,
    MAX_QUEUE_STMTS, MAX_QUEUE_TARGETS, MIDI_IN_RECEIVERS, PD_LINE_CELLS, QE, QUEUE_FLUSH_REFUSAL,
    QUEUE_FLUSH_REFUSAL_PD, QUEUE_HOST_REFUSAL, QUEUE_PERIOD_REFUSAL, QUEUE_SLOTS_REFUSAL,
    QUEUE_SNAP_ENV_REFUSAL, QV, TIMED_MS_REFUSAL, TIMED_SR_FLOOR_HZ,
};
use crate::control::CellId;
use pdlang_front::compat::{
    ArithRules, ClassModel, Clock, GraphRules, HostRules, Kernels, MessageRules, OrderRules,
    RefusalText, SignalInletRule, TableModel,
};
use pdlang_front::diag;
use pdlang_front::diag::{Code, Diag};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;
use pdlang_front::pdlex::{atom_float, pd_float_text};

#[cfg(test)]
#[path = "qsize_causes_tests.rs"]
mod qsize_causes_tests;

#[cfg(test)]
#[path = "hostarm_tests.rs"]
mod hostarm_tests;

/// A unit-test switch: a host target's optional arm saves a copy of the whole sim ([`HostSave`]). Process-wide, not
/// per thread, as `ControlPlan::build` builds on a thread of its own; both ways give the same plan, so another
/// test's build that sees it is unchanged.
#[cfg(test)]
static HOST_ARM_WHOLE_TEST: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

// ---- shared dispatch bodies --------------------------------------------------------
//
// docs/DESIGN-control-runtime.md section 39. Pass 1 of build_queue (MEMO
// mode) generated every (node, inlet, message) send once, as a proc, and a `Call` at each site. `share_plan` keeps a
// proc as a function (OUTLINED) iff it has >= 2 call sites and its flat size is >= OUTLINE_MIN_STMTS, inlines every other
// call back (locals renamed into the caller), and CHECKS that expanding every call gives pass 0's flat bodies (up to
// local renaming) and that both passes allocated the same cells, targets, delays and tables.

#[cfg(test)]
thread_local! {
    /// A unit-test override of the synchronous-loop path ([`QSim::allow_loops`]), set on the test's thread;
    /// `ControlPlan::build` carries it onto its build thread. `None` (the default) is the real-build behaviour: the
    /// loop path is ON, and [`QSim::send_loop`] forms a loop for the widened poly counting-loop shape only. A test
    /// forces it off with `Some(false)` (the `pc223*` refusal tests) or on with `Some(true)`.
    pub(in crate::control) static LOOPS_TEST: std::cell::Cell<Option<bool>> =
        const { std::cell::Cell::new(None) };
    /// A unit-test fault: the pd modes' added bang arm of the host receiver of this name fails after it was generated,
    /// as an arm that does not compile ([`bq_host_targets`]); `ControlPlan::build` carries it onto its build thread.
    pub(in crate::control) static HOST_BANG_FAIL_TEST: std::cell::RefCell<Option<String>> =
        const { std::cell::RefCell::new(None) };
}

/// May this build emit a [`QStmt::Loop`]? On for every real build; a unit test may force it off (or on) with
/// [`LOOPS_TEST`]. `send_loop` further gates a loop to the widened poly counting-loop shape.
fn loops_on() -> bool {
    #[cfg(test)]
    if let Some(b) = LOOPS_TEST.with(|c| c.get()) {
        return b;
    }
    true
}

/// The smallest flat body (statements, every call expanded) kept as a function when it is reached from >= 2 places.
/// A smaller one is inlined at each site: `metro`'s own tick (libs/pd/metro.pd: a `Sched` + its outlet, reached from
/// the start bang and from every tick) would otherwise turn every metro patch's 2-statement tail into a call.
const OUTLINE_MIN_STMTS: u64 = 4;

/// The shared form of a plan: per target its `sbody` and local count (None = run the flat body), the outlined procs.
struct SharedPlan {
    sbodies: Vec<Option<(Vec<QStmt>, u32)>>,
    procs: Vec<QProc>,
}

type PassSide<'r> = (
    &'r Vec<(usize, CellId)>,
    &'r Vec<(usize, CellId)>,
    &'r Vec<QEnv>,
    &'r Vec<QSnap>,
);

fn map_qv(v: &QV, f: &dyn Fn(u32) -> QV) -> QV {
    match v {
        QV::K(k) => QV::K(*k),
        QV::L(l) => f(*l),
    }
}

fn map_qe(e: &QE, f: &dyn Fn(u32) -> QV) -> QE {
    match e {
        QE::Load(c) => QE::Load(*c),
        QE::Bin(op, a, b) => QE::Bin(*op, map_qv(a, f), map_qv(b, f)),
        QE::Sr => QE::Sr,
        QE::Now => QE::Now,
        QE::Pay(j) => QE::Pay(*j),
        QE::Floor(a) => QE::Floor(map_qv(a, f)),
        QE::Ceil(a) => QE::Ceil(map_qv(a, f)),
        QE::Un(op, a) => QE::Un(*op, map_qv(a, f)),
        QE::Rand(c) => QE::Rand(*c),
        QE::PdRand(c) => QE::PdRand(*c),
        QE::TabRead(t, a) => QE::TabRead(*t, map_qv(a, f)),
        QE::PdTimer(c) => QE::PdTimer(*c),
        QE::PdVSnap(c) => QE::PdVSnap(*c),
        QE::PdLineVal(c) => QE::PdLineVal(*c),
        QE::PdLineDone(c) => QE::PdLineDone(*c),
        QE::PdLineGo(c) => QE::PdLineGo(*c),
        QE::Expr(e, xs) => QE::Expr(e.clone(), xs.iter().map(|x| map_qv(x, f)).collect()),
        QE::PdExpr(e, xs) => QE::PdExpr(e.clone(), xs.iter().map(|x| map_qv(x, f)).collect()),
        QE::PdIdx(n, a) => QE::PdIdx(*n, map_qv(a, f)),
        QE::CellAt(c, n, a) => QE::CellAt(*c, *n, map_qv(a, f)),
        QE::CellRange(op, c, n, o, k) => QE::CellRange(*op, *c, *n, map_qv(o, f), map_qv(k, f)),
        QE::PdTab4(t, a) => QE::PdTab4(*t, map_qv(a, f)),
        QE::Cell4(c, n, a) => QE::Cell4(*c, *n, map_qv(a, f)),
        QE::CellQuant(c, n, o, k, x) => {
            QE::CellQuant(*c, *n, map_qv(o, f), map_qv(k, f), map_qv(x, f))
        }
        QE::PdArrRand(c) => QE::PdArrRand(*c),
        QE::CellAtL(c, n, a) => QE::CellAtL(*c, map_qv(n, f), map_qv(a, f)),
        QE::CellRangeL(op, c, n, o, k) => {
            QE::CellRangeL(*op, *c, map_qv(n, f), map_qv(o, f), map_qv(k, f))
        }
        QE::Cell4L(c, n, a) => QE::Cell4L(*c, map_qv(n, f), map_qv(a, f)),
    }
}

fn map_cond(c: &QCond, f: &dyn Fn(u32) -> QV) -> QCond {
    match c {
        QCond::BitsEq(v, h) => QCond::BitsEq(map_qv(v, f), *h),
        QCond::NonZero(v) => QCond::NonZero(map_qv(v, f)),
        QCond::TabIn(v, n) => QCond::TabIn(map_qv(v, f), *n),
    }
}

/// `s` with every local USE mapped by `f` and every local DEFINITION (a `Let`) by `def`; `If` arms recursively.
fn map_stmt(s: &QStmt, f: &dyn Fn(u32) -> QV, def: &dyn Fn(u32) -> u32) -> QStmt {
    let vs = |v: &[QV]| v.iter().map(|x| map_qv(x, f)).collect::<Vec<_>>();
    match s {
        QStmt::Let(i, e) => QStmt::Let(def(*i), map_qe(e, f)),
        QStmt::Store(c, v) => QStmt::Store(*c, map_qv(v, f)),
        QStmt::If(c, a, b) => QStmt::If(
            map_cond(c, f),
            a.iter().map(|x| map_stmt(x, f, def)).collect(),
            b.iter().map(|x| map_stmt(x, f, def)).collect(),
        ),
        QStmt::Print { label, atoms } => QStmt::Print {
            label: label.clone(),
            atoms: atoms
                .iter()
                .map(|a| match a {
                    QAtom::F(v) => QAtom::F(map_qv(v, f)),
                    QAtom::Id(v) => QAtom::Id(map_qv(v, f)),
                    a => a.clone(),
                })
                .collect(),
        },
        QStmt::HostSend { hash, atoms } => QStmt::HostSend {
            hash: *hash,
            atoms: vs(atoms),
        },
        QStmt::Sched { delay, target, pay } => QStmt::Sched {
            delay: *delay,
            target: *target,
            pay: vs(pay),
        },
        QStmt::Clear(d) => QStmt::Clear(*d),
        QStmt::Flush(d) => QStmt::Flush(*d),
        QStmt::SetMs { delay, ms } => QStmt::SetMs {
            delay: *delay,
            ms: map_qv(ms, f),
        },
        QStmt::SetSamples { delay, v } => QStmt::SetSamples {
            delay: *delay,
            v: map_qv(v, f),
        },
        QStmt::SetInc { cell, f: x } => QStmt::SetInc {
            cell: *cell,
            f: map_qv(x, f),
        },
        QStmt::PdSeed { cell, f: x } => QStmt::PdSeed {
            cell: *cell,
            f: map_qv(x, f),
        },
        QStmt::HvPhase { cell, f: x } => QStmt::HvPhase {
            cell: *cell,
            f: map_qv(x, f),
        },
        QStmt::LineSet { cell, v, ms } => QStmt::LineSet {
            cell: *cell,
            v: map_qv(v, f),
            ms: ms.as_ref().map(|m| map_qv(m, f)),
        },
        QStmt::LineStop(c) => QStmt::LineStop(*c),
        QStmt::SetBits { cell, bits } => QStmt::SetBits {
            cell: *cell,
            bits: *bits,
        },
        QStmt::PdTimerSet(c) => QStmt::PdTimerSet(*c),
        QStmt::PdLineRamp { cell, f: x } => QStmt::PdLineRamp {
            cell: *cell,
            f: map_qv(x, f),
        },
        QStmt::PdLineInv(c) => QStmt::PdLineInv(*c),
        QStmt::PdLineStop(c) => QStmt::PdLineStop(*c),
        QStmt::PdVline { cell, cap, f: x } => QStmt::PdVline {
            cell: *cell,
            cap: *cap,
            f: x.as_ref().map(|v| map_qv(v, f)),
        },
        QStmt::Call { proc, args } => QStmt::Call {
            proc: *proc,
            args: vs(args),
        },
        QStmt::StoreAt { base, len, idx, v } => QStmt::StoreAt {
            base: *base,
            len: *len,
            idx: map_qv(idx, f),
            v: map_qv(v, f),
        },
        QStmt::Fill { base, len, v } => QStmt::Fill {
            base: *base,
            len: *len,
            v: map_qv(v, f),
        },
        QStmt::Normalize { base, len, f: g } => QStmt::Normalize {
            base: *base,
            len: *len,
            f: map_qv(g, f),
        },
        // The carried locals are mapped through `f` (which handles both a body-local
        // and a proc parameter) and the `QV::L` is extracted; the body recurses, a `Recur`'s values read locals
        // (mapped by `f`). Reasons soundly: a structural rename of the loop. Using `f` (not `def`, which assumes a
        // body-local >= nparams) is correct when a carried local is a parameter of a poly counting loop: `splice`'s
        // `f` maps a parameter `i < nparams` to the call's argument and a body-local to `QV::L(def(i))`, so for a
        // body-local `f(c) == QV::L(def(c))` -- this stays equivalent for body-locals and additionally correct for a
        // parameter-carrying loop (where `def(c) = base + (c - nparams)` would underflow). A carried local that `f`
        // maps to a constant is a bug (a loop cannot carry a constant): panic with a clear message.
        QStmt::Loop { carried, body } => QStmt::Loop {
            carried: carried
                .iter()
                .map(|c| match map_qv(&QV::L(*c), f) {
                    QV::L(l) => l,
                    QV::K(_) => panic!(
                        "a QStmt::Loop carried local {} maps to a constant (build_queue::map_stmt)",
                        c
                    ),
                })
                .collect(),
            body: body.iter().map(|x| map_stmt(x, f, def)).collect(),
        },
        QStmt::Recur(vs2) => QStmt::Recur(vs(vs2)),
        // A procedure's parameters as a loop's carried locals.
        QStmt::Reentrant { params, body } => QStmt::Reentrant {
            params: params
                .iter()
                .map(|c| match map_qv(&QV::L(*c), f) {
                    QV::L(l) => l,
                    QV::K(_) => panic!(
                        "a QStmt::Reentrant parameter {} maps to a constant (build_queue::map_stmt)",
                        c
                    ),
                })
                .collect(),
            body: body.iter().map(|x| map_stmt(x, f, def)).collect(),
        },
        QStmt::CallSelf { proc, args } => QStmt::CallSelf {
            proc: *proc,
            args: vs(args),
        },
        // An outlet arm's float parameter is a definition, like a `Let`'s local.
        QStmt::ExtCall {
            inst,
            method,
            args,
            syms,
            arms,
        } => QStmt::ExtCall {
            inst: *inst,
            method: *method,
            args: vs(args),
            syms: syms.clone(),
            arms: arms
                .iter()
                .map(|a| super::QExtArm {
                    outlet: a.outlet,
                    nfloats: a.nfloats,
                    param: def(a.param),
                    body: a.body.iter().map(|x| map_stmt(x, f, def)).collect(),
                })
                .collect(),
        },
    }
}

/// The statements of `b` with `If` = 1 + its arms (a `Call` counts 1).
pub(super) fn qsize(b: &[QStmt]) -> usize {
    b.iter()
        .map(|s| match s {
            QStmt::If(_, a, c) => 1 + qsize(a) + qsize(c),
            // A `Loop` = 1 + its body ([`QStmt::Recur`] counts 1).
            QStmt::Loop { body, .. } | QStmt::Reentrant { body, .. } => 1 + qsize(body),
            QStmt::ExtCall { arms, .. } => 1 + arms.iter().map(|a| qsize(&a.body)).sum::<usize>(),
            _ => 1,
        })
        .sum()
}

/// [`QUEUE_STMTS_REFUSAL`] for a program of `total` statements whose target `k` has `sizes[k]` and whose shared body
/// `j` (of the node `procs[j].0`) has `procs[j].1` (empty for a program with no shared body). It names the box of
/// the largest body (a target's delay object, else the target's kind; a shared body's node), its size, the count and
/// the limit.
fn stmts_refusal(
    sim: &QSim,
    sizes: &[usize],
    procs: &[(Option<usize>, usize)],
    total: usize,
) -> Diag {
    let (k, big) = sizes
        .iter()
        .copied()
        .enumerate()
        .max_by_key(|(k, n)| (*n, std::cmp::Reverse(*k)))
        .unwrap_or((0, 0));
    let pbig = procs
        .iter()
        .copied()
        .enumerate()
        .max_by_key(|(j, (_, n))| (*n, std::cmp::Reverse(*j)));
    let counted = if procs.is_empty() {
        format!("{}", total)
    } else {
        format!("{} after sharing repeated bodies", total)
    };
    if let Some((_, (node, n))) = pbig.filter(|(_, (_, n))| *n > big) {
        let what = format!(
            "{} ({}; the largest is a body shared by its callers, {} statements, at this box)",
            QUEUE_STMTS_REFUSAL, counted, n
        );
        return match node {
            Some(node) => sim.box_err(node, &what),
            None => diag!("control: {}", what),
        };
    }
    let what = format!(
        "{} ({}; the largest dispatch target has {}",
        QUEUE_STMTS_REFUSAL, counted, big
    );
    let t = sim.targets.get(k);
    let origin = t
        .and_then(|t| t.delay)
        .and_then(|d| sim.delays.get(d as usize));
    match (origin, t) {
        (Some(d), _) => sim.box_err(d.origin, &format!("{}, this box's timer)", what)),
        (None, Some(t)) if t.host.is_some() => {
            diag!("control: {}, a host receiver's)", what)
        }
        (None, Some(t)) if t.env.is_some() => diag!("control: {}, an `env~` outlet's)", what),
        _ => diag!("control: {})", what),
    }
}

/// [`QUEUE_TARGETS_REFUSAL`] at the box whose dispatch target would pass `MAX_QUEUE_TARGETS`.
pub(super) fn targets_refusal<T: From<Diag>>(n: Option<&Node>) -> T {
    match n {
        Some(n) => T::from(cerr::<Diag>(n, QUEUE_TARGETS_REFUSAL).id("QUEUE_TARGETS_REFUSAL")),
        None => T::from(diag!("control: {}", QUEUE_TARGETS_REFUSAL).id("QUEUE_TARGETS_REFUSAL")),
    }
}

fn count_calls(b: &[QStmt], sites: &mut [u32]) {
    for s in b {
        match s {
            QStmt::Call { proc, .. } => sites[*proc as usize] += 1,
            QStmt::If(_, a, c) => {
                count_calls(a, sites);
                count_calls(c, sites);
            }
            // A loop body may hold Calls; count them (sound, structural).
            QStmt::Loop { body, .. } | QStmt::Reentrant { body, .. } => count_calls(body, sites),
            QStmt::ExtCall { arms, .. } => {
                for a in arms {
                    count_calls(&a.body, sites);
                }
            }
            _ => {}
        }
    }
}

/// The flat size of proc `p` (every call expanded), memoised; saturating.
fn proc_flat_size(p: usize, procs: &[QProc], memo: &mut Vec<Option<u64>>) -> u64 {
    if let Some(v) = memo[p] {
        return v;
    }
    let v = body_flat_size(&procs[p].body, procs, memo);
    memo[p] = Some(v);
    v
}

fn body_flat_size(b: &[QStmt], procs: &[QProc], memo: &mut Vec<Option<u64>>) -> u64 {
    let mut n: u64 = 0;
    for s in b {
        let k = match s {
            QStmt::Call { proc, .. } => proc_flat_size(*proc as usize, procs, memo),
            QStmt::If(_, a, c) => 1u64
                .saturating_add(body_flat_size(a, procs, memo))
                .saturating_add(body_flat_size(c, procs, memo)),
            // A loop counts 1 + its body's flat size: the trip count is a run-time
            // value, so it multiplies no code (the body is emitted once, A2 lowers it as a counted loop in IR).
            QStmt::Loop { body, .. } | QStmt::Reentrant { body, .. } => {
                1u64.saturating_add(body_flat_size(body, procs, memo))
            }
            QStmt::ExtCall { arms, .. } => arms.iter().fold(1u64, |n, a| {
                n.saturating_add(body_flat_size(&a.body, procs, memo))
            }),
            _ => 1,
        };
        n = n.saturating_add(k);
    }
    n
}

/// `b` with every call to a proc `keep` rejects spliced in (its final form, `fin`), the callee's locals renamed to
/// fresh caller locals from `next` and its parameters replaced by the call's arguments.
fn splice(
    b: &[QStmt],
    procs: &[QProc],
    keep: &dyn Fn(usize) -> bool,
    fin: &mut Vec<Option<QProc>>,
    next: &mut u32,
) -> Vec<QStmt> {
    let mut out = Vec::with_capacity(b.len());
    for s in b {
        match s {
            QStmt::Call { proc, args } if !keep(*proc as usize) => {
                let q = final_proc(*proc as usize, procs, keep, fin);
                let base = *next;
                let np = q.nparams;
                let a = args.clone();
                let f = move |i: u32| {
                    if i < np {
                        a[i as usize].clone()
                    } else {
                        QV::L(base + (i - np))
                    }
                };
                let def = move |i: u32| base + (i - np);
                for x in &q.body {
                    out.push(map_stmt(x, &f, &def));
                }
                *next += q.nlocals - np;
            }
            QStmt::If(c, x, y) => {
                let x2 = splice(x, procs, keep, fin, next);
                let y2 = splice(y, procs, keep, fin, next);
                out.push(QStmt::If(c.clone(), x2, y2));
            }
            // Splice the Calls in a loop body too (sound, structural: the carried
            // locals and the `Recur` values are untouched).
            QStmt::Loop { carried, body } => {
                let body2 = splice(body, procs, keep, fin, next);
                out.push(QStmt::Loop {
                    carried: carried.clone(),
                    body: body2,
                });
            }
            QStmt::Reentrant { params, body } => {
                let body2 = splice(body, procs, keep, fin, next);
                out.push(QStmt::Reentrant {
                    params: params.clone(),
                    body: body2,
                });
            }
            // The Calls in an external's outlet arms are spliced too; the arm's parameter stays the caller's local.
            QStmt::ExtCall {
                inst,
                method,
                args,
                syms,
                arms,
            } => {
                let arms2 = arms
                    .iter()
                    .map(|a| super::QExtArm {
                        body: splice(&a.body, procs, keep, fin, next),
                        ..a.clone()
                    })
                    .collect();
                out.push(QStmt::ExtCall {
                    inst: *inst,
                    method: *method,
                    args: args.clone(),
                    syms: syms.clone(),
                    arms: arms2,
                });
            }
            s => out.push(s.clone()),
        }
    }
    out
}

/// Proc `p` with every call `keep` rejects spliced in (memoised in `fin`).
fn final_proc(
    p: usize,
    procs: &[QProc],
    keep: &dyn Fn(usize) -> bool,
    fin: &mut Vec<Option<QProc>>,
) -> QProc {
    if let Some(q) = &fin[p] {
        return q.clone();
    }
    let mut next = procs[p].nlocals;
    let body = splice(&procs[p].body, procs, keep, fin, &mut next);
    let q = QProc {
        nparams: procs[p].nparams,
        nlocals: next,
        body,
    };
    fin[p] = Some(q.clone());
    q
}

/// Locals renumbered in definition order (the form two bodies are compared in), as text (bit-exact for every
/// float a statement carries, NaN included).
fn canon_text(b: &[QStmt]) -> String {
    fn walk(b: &[QStmt], m: &mut HashMap<u32, u32>, out: &mut Vec<QStmt>) {
        for s in b {
            match s {
                QStmt::Let(i, e) => {
                    let e2 = {
                        let mr = &*m;
                        map_qe(e, &|l| QV::L(*mr.get(&l).unwrap_or(&u32::MAX)))
                    };
                    let n = m.len() as u32;
                    m.insert(*i, n);
                    out.push(QStmt::Let(n, e2));
                }
                QStmt::If(c, x, y) => {
                    let c2 = {
                        let mr = &*m;
                        map_cond(c, &|l| QV::L(*mr.get(&l).unwrap_or(&u32::MAX)))
                    };
                    let mut x2 = Vec::new();
                    walk(x, m, &mut x2);
                    let mut y2 = Vec::new();
                    walk(y, m, &mut y2);
                    out.push(QStmt::If(c2, x2, y2));
                }
                // The carried locals are loop-entry definitions (numbered in order,
                // as a `Let` is), then the body is walked with the same local map; the `Recur` values inside it read
                // existing locals. Canonicalises soundly (two bit-identical loops give the same text).
                QStmt::Loop { carried, body } => {
                    let carried2: Vec<u32> = carried
                        .iter()
                        .map(|c| {
                            let n = m.len() as u32;
                            m.insert(*c, n);
                            n
                        })
                        .collect();
                    let mut body2 = Vec::new();
                    walk(body, m, &mut body2);
                    out.push(QStmt::Loop {
                        carried: carried2,
                        body: body2,
                    });
                }
                // A procedure's parameters are defined before it (read here as uses); its body is walked with
                // the same map, and a `CallSelf`'s arguments read locals.
                QStmt::Reentrant { params, body } => {
                    let params2 = params
                        .iter()
                        .map(|c| *m.get(c).unwrap_or(&u32::MAX))
                        .collect();
                    let mut body2 = Vec::new();
                    walk(body, m, &mut body2);
                    out.push(QStmt::Reentrant {
                        params: params2,
                        body: body2,
                    });
                }
                // An arm's parameter is a definition, numbered in order like a `Let`'s local.
                QStmt::ExtCall {
                    inst,
                    method,
                    args,
                    syms,
                    arms,
                } => {
                    let args2 = {
                        let mr = &*m;
                        args.iter()
                            .map(|a| map_qv(a, &|l| QV::L(*mr.get(&l).unwrap_or(&u32::MAX))))
                            .collect()
                    };
                    let mut arms2 = Vec::new();
                    for a in arms {
                        let n = m.len() as u32;
                        m.insert(a.param, n);
                        let mut b2 = Vec::new();
                        walk(&a.body, m, &mut b2);
                        arms2.push(super::QExtArm {
                            param: n,
                            body: b2,
                            ..a.clone()
                        });
                    }
                    out.push(QStmt::ExtCall {
                        inst: *inst,
                        method: *method,
                        args: args2,
                        syms: syms.clone(),
                        arms: arms2,
                    });
                }
                s => {
                    let mr = &*m;
                    out.push(map_stmt(
                        s,
                        &|l| QV::L(*mr.get(&l).unwrap_or(&u32::MAX)),
                        &|i| i,
                    ));
                }
            }
        }
    }
    let mut m = HashMap::new();
    let mut out = Vec::new();
    walk(b, &mut m, &mut out);
    format!("{:?}", out)
}

/// The shared form of a plan from pass 0 (`s0`, flat) and pass 1 (`s1`, memo).
fn share_plan(s0: &QSim, s1: &QSim, o0: PassSide, o1: PassSide) -> Result<SharedPlan, Diag> {
    let internal = |w: &str| {
        diag!(
            "control: internal: the shared run-time queue dispatch program {}",
            w
        )
    };
    let fbits = |v: &[f32]| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
    let tmeta = |t: &QTarget| (t.delay, t.host, t.shape.clone(), t.npay, t.env);
    if fbits(&s0.cells) != fbits(&s1.cells)
        || format!("{:?}", s0.delays) != format!("{:?}", s1.delays)
        || s0.tables.iter().map(|t| fbits(t)).collect::<Vec<_>>()
            != s1.tables.iter().map(|t| fbits(t)).collect::<Vec<_>>()
        || s0.rand_cells != s1.rand_cells
        || o0 != o1
        || s0.targets.len() != s1.targets.len()
        || s0
            .targets
            .iter()
            .zip(&s1.targets)
            .any(|(a, b)| tmeta(a) != tmeta(b))
    {
        return Err(internal(
            "allocated other cells / targets / delays than the flat one",
        ));
    }
    let procs = &s1.memo.as_ref().expect("memo").procs;
    let np = procs.len();
    let mut sites = vec![0u32; np];
    for t in &s1.targets {
        count_calls(&t.body, &mut sites);
    }
    for p in procs {
        count_calls(&p.body, &mut sites);
    }
    let mut fs = vec![None; np];
    let outlined: Vec<bool> = (0..np)
        .map(|p| sites[p] >= 2 && proc_flat_size(p, procs, &mut fs) >= OUTLINE_MIN_STMTS)
        .collect();
    let none = |_: usize| false;
    if !outlined.iter().any(|x| *x) {
        // No shared body: the flat program, bounded as the flat pass bounds it.
        if s0.nstmt > MAX_QUEUE_STMTS {
            let sizes: Vec<usize> = s0.targets.iter().map(|t| qsize(&t.body)).collect();
            return Err(stmts_refusal(s0, &sizes, &[], s0.nstmt).id("QUEUE_STMTS_REFUSAL"));
        }
        // the check below still runs: every call inlined must give the flat body
        let mut fin = vec![None; np];
        for (t0, t1) in s0.targets.iter().zip(&s1.targets) {
            let mut next = t1.nlocals;
            let e = splice(&t1.body, procs, &none, &mut fin, &mut next);
            if canon_text(&e) != canon_text(&t0.body) {
                return Err(internal("differs from the flat one"));
            }
        }
        return Ok(SharedPlan {
            sbodies: vec![None; s0.targets.len()],
            procs: Vec::new(),
        });
    }
    let keep = |p: usize| outlined[p];
    let mut fin = vec![None; np];
    let mut sb: Vec<(Vec<QStmt>, u32)> = Vec::new();
    for t in &s1.targets {
        let mut next = t.nlocals;
        let b = splice(&t.body, procs, &keep, &mut fin, &mut next);
        sb.push((b, next));
    }
    let ids: Vec<usize> = (0..np).filter(|p| outlined[*p]).collect();
    let newid: HashMap<usize, u32> = ids
        .iter()
        .enumerate()
        .map(|(k, p)| (*p, k as u32))
        .collect();
    let mut out_procs: Vec<QProc> = ids
        .iter()
        .map(|p| final_proc(*p, procs, &keep, &mut fin))
        .collect();
    // Self-check: every call expanded gives pass 0's flat body (before the ids are renumbered).
    {
        let mut fin2 = vec![None; np];
        for (k, t0) in s0.targets.iter().enumerate() {
            let mut next = sb[k].1;
            let e = splice(&sb[k].0, procs, &none, &mut fin2, &mut next);
            if canon_text(&e) != canon_text(&t0.body) {
                return Err(internal("differs from the flat one"));
            }
        }
    }
    fn renum(b: &mut [QStmt], newid: &HashMap<usize, u32>) {
        for s in b.iter_mut() {
            match s {
                QStmt::Call { proc, .. } => *proc = newid[&(*proc as usize)],
                QStmt::If(_, a, c) => {
                    renum(a, newid);
                    renum(c, newid);
                }
                // Renumber Calls in a loop body too (sound, structural).
                QStmt::Loop { body, .. } | QStmt::Reentrant { body, .. } => renum(body, newid),
                QStmt::ExtCall { arms, .. } => {
                    for a in arms.iter_mut() {
                        renum(&mut a.body, newid);
                    }
                }
                _ => {}
            }
        }
    }
    for (b, _) in sb.iter_mut() {
        renum(b, &newid);
    }
    for q in out_procs.iter_mut() {
        renum(&mut q.body, &newid);
    }
    let size: usize = sb.iter().map(|(b, _)| qsize(b)).sum::<usize>()
        + out_procs.iter().map(|q| qsize(&q.body)).sum::<usize>();
    if size > MAX_QUEUE_STMTS {
        let sizes: Vec<usize> = sb.iter().map(|(b, _)| qsize(b)).collect();
        let memo = s1.memo.as_ref().expect("memo");
        let psizes: Vec<(Option<usize>, usize)> = ids
            .iter()
            .zip(&out_procs)
            .map(|(p, q)| (memo.proc_node(*p), qsize(&q.body)))
            .collect();
        return Err(stmts_refusal(s1, &sizes, &psizes, size).id("QUEUE_STMTS_REFUSAL"));
    }
    Ok(SharedPlan {
        sbodies: sb.into_iter().map(Some).collect(),
        procs: out_procs,
    })
}

/// Build the run-time queue plan of a control-only timed patch that the
/// static timed path refused with TIMED_QUEUE_REFUSAL.
pub fn build_queue(patch: &Patch) -> Result<QueuePlan, Diag> {
    // A control `expr` is lowered on the queue (QE::Expr).
    // The receives that HAVE an in-patch sender are host receivers too. If that makes the build fail (more
    // dispatch targets or statements than the queue bounds allow, a refusal in the larger dispatch program), the plan is built
    // without them -- such a patch is not refused -- and the receives left out are recorded
    // (`QueuePlan::no_host_input`): the compiler warns, and the send function answers 0 for their hashes, never 1.
    // A host target costs code (five dispatch targets per name, ~700 B each name), so only `split_sent_host`'s share of these names
    // is admitted per patch under `--host-receive-all` (SENT_HOST_GLOBAL_MAX global names, SENT_HOST_LOCAL_MAX `$0`-derived ones, in
    // file order); the others are left out the same way (named, answered 0). A name exposed by `--host-receive=NAME` is not capped. Measured: FascinationMachine V grows by 29 % on ARM with every one of its 18
    // internal `$0` buses admitted (crates/pdlang-codegen/testdata/hostall/).
    //
    // The capped delay pool (`delay-pool-cap`: the pool cap in the pd modes, hvcc's 8 in hvcc mode) is the last
    // resort: the plan is first built with every delay's pool proven, as above, so no patch that built without a
    // capped pool gets one (its receivers, pools and code are unchanged); only a patch both of those builds refuse is
    // built again with the cap, the same two ways, and then reports that build's refusal (the cap took the first
    // build's delay, so its refusal is the next one).
    //
    // The control plan builds one patch up to four times on its thread (`plan.rs`: the build without and with the
    // lifted classes, each with the `value` trial first), each time with the same settings, so the last build on the
    // thread is kept ([`BqMemo`]) and a build of an equal patch with equal [`BqInputs`] gives its result again, and
    // emits its warnings again, as building again would.
    let inputs = BqInputs::now();
    let kept = BQ_LAST.with(|m| {
        m.borrow()
            .as_ref()
            .filter(|m| {
                m.inputs == inputs
                    && (m.warnings.is_empty() || super::warn::collecting())
                    && m.patch == *patch
            })
            .map(|m| (m.r.clone(), m.warnings.clone()))
    });
    if let Some((r, warnings)) = kept {
        warnings.into_iter().for_each(super::warn::emit);
        return r;
    }
    // Run under a collect of its own to learn the warnings to keep. A build that emits a warning where nothing
    // collects them prints each emit, repeats too, which a replay of the kept ones would not: that build is not kept,
    // and is run once more as it was.
    let (r, warnings) = super::warn::collect(|| build_queue_capped(patch, true));
    if !warnings.is_empty() && !super::warn::collecting() {
        BQ_LAST.with(|m| *m.borrow_mut() = None);
        return build_queue_capped(patch, false);
    }
    warnings.iter().cloned().for_each(super::warn::emit);
    BQ_LAST.with(|m| {
        *m.borrow_mut() = Some(BqMemo {
            patch: patch.clone(),
            inputs,
            r: r.clone(),
            warnings,
        })
    });
    r
}

/// [`build_queue`]'s builds without and then with the capped delay pool. The pool's cap is read at one point only, a
/// delay whose pending bound no rule proves ([`bq_delay_bounds`], [`CAP_DECIDES`]): when the builds without it never
/// reach that point, the builds with it run the same steps and refuse the same way, so with `skip` they are not run
/// and the first refusal is returned.
fn build_queue_capped(patch: &Patch, skip: bool) -> Result<QueuePlan, Diag> {
    let outer = CAP_DECIDES.with(|c| c.replace(false));
    let first = build_queue_hosts(patch, false);
    let decided = CAP_DECIDES.with(|c| c.replace(outer));
    match first {
        Err(e) if skip && !decided => Err(e),
        Err(_) => build_queue_hosts(patch, true),
        r => r,
    }
}

thread_local! {
    /// Set when a build reaches a delay the capped pool would take ([`build_queue_capped`]).
    static CAP_DECIDES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The last [`build_queue`] on this thread.
    static BQ_LAST: std::cell::RefCell<Option<BqMemo>> = const { std::cell::RefCell::new(None) };
}

/// A [`build_queue`] that was run: its patch, the settings it read, its result and the warnings it emitted.
struct BqMemo {
    patch: Patch,
    inputs: BqInputs,
    r: Result<QueuePlan, Diag>,
    warnings: Vec<super::Warning>,
}

/// What a [`build_queue`] reads besides its patch: the per-thread settings `ControlPlan::build` carries onto its
/// thread (`plan.rs`), the timed plans' sample-rate floor and the unit tests' overrides.
#[derive(PartialEq)]
struct BqInputs {
    text_line_cap: usize,
    pool_cap: u32,
    depth: u32,
    exposed: Option<Vec<String>>,
    atoms: super::HostAtoms,
    host_opts: super::HostOpts,
    /// The loaded descriptors, by address (each is interned once).
    ext: Option<Vec<usize>>,
    r_floor: u64,
    #[cfg(test)]
    tests: (Option<bool>, Option<bool>, Option<String>),
}

impl BqInputs {
    fn now() -> Self {
        BqInputs {
            text_line_cap: super::symvals::text::text_line_cap(),
            pool_cap: super::pd_delay_slots_max(),
            depth: super::qsim::pd_stackiter(),
            exposed: super::host_receives(),
            atoms: super::host_atoms(),
            host_opts: super::host_opts(),
            ext: super::ext::ext_registry()
                .map(|v| v.into_iter().map(|c| c as *const _ as usize).collect()),
            r_floor: super::timed::R_FLOOR.with(|f| f.get().to_bits()),
            #[cfg(test)]
            tests: (
                super::range::RANGE_SWITCH_TEST.with(|c| c.get()),
                LOOPS_TEST.with(|c| c.get()),
                HOST_BANG_FAIL_TEST.with(|c| c.borrow().clone()),
            ),
        }
    }
}

/// [`build_queue`]'s two builds (with the receives that have an in-patch sender as host receivers, else without them),
/// with the capped delay pool allowed (`cap`) or not.
fn build_queue_hosts(patch: &Patch, cap: bool) -> Result<QueuePlan, Diag> {
    let mut sent: Vec<(usize, String)> = Vec::new();
    match build_queue_with(patch, true, &mut sent, cap) {
        Ok(mut q) => {
            q.no_host_input = split_sent_host(&sent)
                .1
                .into_iter()
                .map(|(i, nm, why)| (i, nm, Diag::from(why)))
                .collect();
            Ok(q)
        }
        Err(e) if !sent.is_empty() => {
            let mut q = build_queue_with(patch, false, &mut Vec::new(), cap)?;
            q.no_host_input = sent.into_iter().map(|(i, nm)| (i, nm, e.clone())).collect();
            Ok(q)
        }
        Err(e) => Err(e),
    }
}

// ---- build_queue_with's phases ---------------------------------------------------------
//
// `build_queue_with` is the sequence of its phases, each a function below in the order it runs (docs/ARCHITECTURE.md
// O7). The order of the statements within and across the phases is the order every refusal is tried and every cell,
// target and table is allocated in.

/// The expansion's per-node meta (`queue_libs::expand_queue`: canvas depth, serial key).
type BqMeta = HashMap<usize, (u32, Vec<usize>)>;

/// One pass's sim and the per-pass lists `share_plan` compares (sig~ / osc~ cells, env~ and snapshot~ targets).
type BqPass<'q> = (
    QSim<'q>,
    Vec<(usize, CellId)>,
    Vec<(usize, CellId)>,
    Vec<QEnv>,
    Vec<QSnap>,
);

/// The expanded patch ([`bq_graph`]) and its edge index, read by every later phase.
struct BqGraph {
    p: Patch,
    meta: BqMeta,
    origin: SynOrigin,
    pos: HashMap<usize, usize>,
    out: HashMap<(usize, OutletIdx), Vec<(usize, InletIdx)>>,
    /// The same edges by destination, shared by every pass's sim.
    wires_in: super::qsim::WiresIn,
}

/// The sends, buses and extern parameters of the expanded patch ([`bq_buses`]).
struct BqBuses {
    send_name: HashMap<usize, String>,
    bus: HashMap<String, Vec<usize>>,
    host_send: HashMap<usize, (u32, u32)>,
    param_recv: Vec<(String, ExternKind)>,
    param_send: HashMap<usize, u32>,
    /// The `--host-send` names a plain send uses -> hvcc hash (`host.rs` `named_host_sends`): their messages also go
    /// to the host output hook, each name a type-5 entry.
    named_send: std::collections::BTreeMap<String, u32>,
    senders: HashSet<String>,
}

/// Everything the two passes of the generation ([`bq_passes`]) start from, built once.
struct BqCtx {
    g: BqGraph,
    b: BqBuses,
    host_names: Vec<String>,
    host_events: HashSet<String>,
    stateful: HashSet<usize>,
    pd_f1: HashSet<usize>,
    delays: Vec<QDelay>,
    delay_of: HashMap<usize, u32>,
    pd_pipe: HashSet<u32>,
    inits: Vec<NodeId>,
    rand_init: HashMap<usize, u32>,
    tab_defs: HashMap<String, Vec<f32>>,
    arr_spec: HashMap<usize, (Vec<PdArraySpec>, bool, bool)>,
    mtab_init: HashMap<String, Vec<f32>>,
    /// The pd-mode `makefilename` domains the generation reads ([`bq_mkfn_domains`]), probe or final.
    mkfn: MkSim,
    /// The line shapes of the pd-mode texts written at run time ([`bq_text_shapes`]), probe or final.
    txt: super::symvals::text::TxSim,
    /// A delay no rule bounds may take the capped pool ([`bq_delay_bounds`]); [`build_queue`] sets it only after the
    /// builds without it refuse.
    cap: bool,
    /// The host message kinds past floats ([`bq_host_targets`]; Pd's in the pd modes, hvcc's typed elements in hvcc
    /// mode), at `--host-atoms=all` only;
    /// [`build_queue_with`] clears it when the build with them fails.
    host_kinds: bool,
}

/// [`build_queue`] with the host receivers that have an in-patch sender (`sent_host`) or without them; `sent` collects the
/// (user node, name) of ALL such receives in file order (filled whether or not the build then succeeds); `split_sent_host` says
/// which of them are admitted as host receivers.
fn build_queue_with(
    patch: &Patch,
    sent_host: bool,
    sent: &mut Vec<(usize, String)>,
    cap: bool,
) -> Result<QueuePlan, Diag> {
    // A `;` remote send to a MIDI input receiver name is pd2hv's [msg] -> [s <name>]; every other `;` shape is
    // unchanged.
    let lowered = lower_midi_remote_sends(patch);
    // The load-time fold of computed names (libpd / pdlang mode): the probe generations name the send and `value`
    // switches whose names the load sets once ([`bq_mkfn_domains`]); the build starts again with them tagged
    // (`symvals::pd_mark_name_folds`), each a constant name from its load point. A tagged switch the next probes no
    // longer show fixed is untagged and never tagged again, so the restarts end. ELSE's re-bound `receiver`s are
    // tagged with their candidate names the same way (`elsereceiver::er_mark_cands`), each restart adding the names
    // the probes found with the last ones' receives in the graph; a set still growing after
    // `MKFN_ROUNDS` restarts is open.
    let n0 = sent.len();
    let mut folds: Vec<(usize, String)> = Vec::new();
    let mut rejected: HashSet<usize> = HashSet::new();
    let mut cands: Vec<(NodeId, super::elsereceiver::ErSlots)> = Vec::new();
    let mut grown = 0;
    loop {
        let marked;
        let p = if folds.is_empty() && cands.is_empty() {
            &lowered
        } else {
            let f = super::symvals::pd_mark_name_folds(&lowered, &folds);
            marked = super::elsereceiver::er_mark_cands(&f, &cands);
            &marked
        };
        sent.truncate(n0);
        match build_queue_marked(p, sent_host, sent, cap, (&folds, &rejected))? {
            Ok(q) => return Ok(q),
            Err(BqRestart::Folds(next)) => {
                rejected.extend(
                    folds
                        .iter()
                        .filter(|(i, _)| !next.iter().any(|(j, _)| j == i))
                        .map(|(i, _)| *i),
                );
                folds = next;
            }
            Err(BqRestart::Cands(next)) => {
                grown += 1;
                if grown > MKFN_ROUNDS {
                    let n = next
                        .first()
                        .and_then(|(i, _)| lowered.node(*i))
                        .expect("a receiver box");
                    return Err(cerr(n, super::elsereceiver::ELSE_RECEIVER_OPEN_REFUSAL));
                }
                cands = next;
            }
        }
    }
}

/// What a build's probe generations found that the build starts again with ([`build_queue_with`]).
enum BqRestart {
    /// Another set of load-time folds (none of the `rejected` boxes).
    Folds(Vec<(usize, String)>),
    /// ELSE `receiver`s' candidate symbols that their tags lack (`elsereceiver::er_probe_cands`).
    Cands(Vec<(NodeId, super::elsereceiver::ErSlots)>),
}

/// [`build_queue_with`] on `patch` with the switches of `folds` tagged; `Ok(Err(restart))`: the probe generations
/// found what to build again with ([`BqRestart`]).
fn build_queue_marked(
    patch: &Patch,
    sent_host: bool,
    sent: &mut Vec<(usize, String)>,
    cap: bool,
    folds: (&[(usize, String)], &HashSet<usize>),
) -> Result<Result<QueuePlan, BqRestart>, Diag> {
    bq_prechecks(patch)?;
    let g = bq_graph(patch)?;
    let (mut b, params) = bq_buses(&g)?;
    // A pd-mode `list store`'s `[send NAME(` is an in-patch sender of NAME (`QSim::pd_list_store_q`).
    b.senders
        .extend(super::host::pd_list_store_sends_known_q(patch).unwrap_or_default());
    let (host_names, host_events, plain_host) = bq_host_recvs(patch, &g, &b, sent_host, sent);
    bq_recv_refusals(&g, &b.senders, &host_names)?;
    let (stateful, pd_f1) = bq_stateful(&g);
    let (delays, delay_of, pd_pipe) = bq_delays(patch, &g)?;
    let inits = bq_inits(patch, &g)?;
    let (rand_init, tab_defs, arr_spec, mtab_init) = bq_tables(patch)?;
    let mut c = BqCtx {
        g,
        b,
        host_names,
        host_events,
        stateful,
        pd_f1,
        delays,
        delay_of,
        pd_pipe,
        inits,
        rand_init,
        tab_defs,
        arr_spec,
        mtab_init,
        mkfn: MkSim::default(),
        txt: super::symvals::text::TxSim::default(),
        cap,
        host_kinds: super::host_atoms() == super::HostAtoms::All,
    };
    bq_text_shapes(patch, &mut c)?;
    let syms = match bq_mkfn_domains(patch, &mut c, &params, folds)? {
        Ok(s) => s,
        Err(next) => return Ok(Err(next)),
    };
    // The host bang, symbol, selector and typed-element arms are each left out where they do not compile
    // (`bq_host_targets`); were the plan then to fail later (a budget the arms spent), it is built without any of
    // them, so no plan that builds with floats only is refused for them.
    let build =
        |c: &BqCtx, syms: super::SymTab, params: Vec<HostParam>, plain: Vec<(usize, String)>| {
            let (pass0, shared) = bq_passes(patch, c, syms)?;
            bq_finish(patch, c, pass0, shared, params, plain)
        };
    if c.host_kinds && !c.host_names.is_empty() {
        if let Ok(q) = build(&c, syms.clone(), params.clone(), plain_host.clone()) {
            return Ok(Ok(q));
        }
        c.host_kinds = false;
    }
    build(&c, syms, params, plain_host).map(Ok)
}

/// The rank of node `i` in the expansion: deeper canvases first, then the serial key.
fn bq_rank(meta: &BqMeta, i: usize) -> (std::cmp::Reverse<u32>, Vec<usize>) {
    let (d, k) = meta.get(&i).cloned().unwrap_or((1, vec![i]));
    (std::cmp::Reverse(d), k)
}

/// Phase 1: the refusals read on the patch as written (metro periods, number / symbol atoms).
fn bq_prechecks(patch: &Patch) -> Result<(), Diag> {
    // metro periods: `max(1, period * (sr / 1000))` must be a hv_uint32_t for every
    // sr <= 192 kHz (a creation arg; a run-time period is characterised, not checked).
    for n in &patch.nodes {
        if n.kind == NodeKind::Object && n.name == "metro" {
            if let Some(Arg::Num(v)) = n.args.first() {
                if v.is_finite() && v * 192.0 >= 4294967296.0 {
                    return Err(cerr::<Diag>(n, QUEUE_PERIOD_REFUSAL)
                        .id("QUEUE_PERIOD_REFUSAL")
                        .code(Code::HvccUndefined));
                }
            }
        }
        if n.kind == NodeKind::Placeholder && n.name == "floatatom" {
            return Err(cerr::<Diag>(n, QUEUE_HOST_REFUSAL).id("QUEUE_HOST_REFUSAL"));
        }
        // A `symbolatom` left as a placeholder is one the pd modes' lowering does not take
        // (`desugar::lower_pd_symbol_atoms`; hvcc mode rewrites every one).
        if n.kind == NodeKind::Placeholder && n.name == "symbolatom" {
            return Err(cerr(n, super::symvals::PD_SYMBOLATOM_REFUSAL));
        }
    }
    Ok(())
}

/// hvcc mode: a control box the expansion kept as it is, connected to its own inlet, is refused as the static
/// schedule refuses it: hvcc fails at generation on a control self-connection (hv2ir's `HeavyLangObject.py`
/// `remove_connection` / `replace_connection`: ValueError ... not in list). An expanded box's self-connection is
/// the expansion's refusal, and a `del` feeding itself keeps its own.
fn bq_hv_self_connection(p: &Patch, origin: &SynOrigin) -> Result<(), Diag> {
    for e in p.edges.iter().filter(|e| e.src_node == e.dst_node) {
        if origin.contains_key(&e.src_node.untyped()) {
            continue;
        }
        let Some(n) = p.nodes.iter().find(|n| n.index == e.src_node) else {
            continue;
        };
        if n.kind != NodeKind::Object || is_signal_obj(n) || n.name == "del" || n.name == "delay" {
            continue;
        }
        return Err(cerr::<Diag>(
            n,
            &format!(
                "is connected to its own inlet (outlet {} -> inlet {}): hvcc fails at generation on a control \
                 self-connection, so it is not supported",
                e.src_outlet, e.dst_inlet
            ),
        )
        .code(Code::BadConnection));
    }
    Ok(())
}

/// Phase 2: the queue expansion (libs/pd spliced in) and its edge index.
fn bq_graph(patch: &Patch) -> Result<BqGraph, Diag> {
    // libpd / pdlang mode: a `bang~` is Pd's own clock kernel ([`q_bang_node`]), not hvcc's libs/pd/bang~.pd, which
    // the expansion would splice in (a loadbang and a receive of `__hv_bang~`). The box is held out of the expansion
    // under a name no library has and takes its own back.
    let held;
    let src = if patch.nodes.iter().any(|n| q_bang_node(patch, n)) {
        held = bq_hold_bang(patch, "bang~", BANG_HELD);
        &held
    } else {
        patch
    };
    // `-fhost-gui`: each listed IN box's input source, wired into the box before the expansion splices it
    // (`host::with_gui_sources`; none without the flag).
    let sourced;
    let src = match super::host::with_gui_sources(src) {
        Some(p) => {
            sourced = p;
            &sourced
        }
        None => src,
    };
    let (mut p, mut meta, mut origin) = expand_queue(src)?;
    if src.nodes.iter().any(|n| n.name == BANG_HELD) {
        for n in p.nodes.iter_mut().filter(|n| n.name == BANG_HELD) {
            n.name = "bang~".to_string();
        }
    }
    // An hvcc-mode tabwrite~'s loadbangs and `__delay` (none in any earlier plan).
    bq_hv_tabw_nodes(&mut p, &mut meta, &mut origin);
    if p.compat.rules().graph_rules() == GraphRules::Hvcc {
        bq_hv_self_connection(&p, &origin)?;
    } else {
        let k = bq_pd_vfold_nodes(&mut p);
        if p.nodes.iter().any(super::elsereceiver::is_else_receiver) {
            // a send-name switch may send to every name (`bq_buses`)
            let sent = (!super::symvals::pd_name_switches(&p)).then(|| bq_pd_sent_names(&p));
            super::elsereceiver::bq_pd_receiver_nodes(&mut p, sent.as_ref(), k)?;
        }
    }
    let pos: HashMap<usize, usize> = p
        .nodes
        .iter()
        .enumerate()
        .map(|(k, n)| (n.index.untyped(), k))
        .collect();
    let mut out: HashMap<(usize, OutletIdx), Vec<(usize, InletIdx)>> = HashMap::new();
    for e in &p.edges {
        out.entry((e.src_node.untyped(), e.src_outlet))
            .or_default()
            .push((e.dst_node.untyped(), e.dst_inlet));
    }
    let wires_in = super::qsim::wires_in(p.edges.iter().map(|e| {
        (
            e.src_node.untyped(),
            e.src_outlet,
            e.dst_node.untyped(),
            e.dst_inlet,
        )
    }));
    Ok(BqGraph {
        p,
        meta,
        origin,
        pos,
        out,
        wires_in,
    })
}

/// libpd / pdlang mode: per name the nameless `value`s take once at load (`symvals::pd_value_folds`) that no named
/// `value` binds and an in-patch `send` (a `send` folded at load included, `symvals::pd_send_fold_name`, or a `;`
/// part) names, a generated `[r <name>]` into a
/// [`super::symvals::PD_VFOLD`] node, the receive's bind serial the load-time bind's (`plan.rs`
/// `pd_load_bind_serial`), so [`bq_buses`] puts it first in the name's bus. Returns the load-time binds it made.
fn bq_pd_vfold_nodes(p: &mut Patch) -> usize {
    let Some(folds) = super::symvals::pd_value_folds(p) else {
        return 0;
    };
    let named: HashSet<String> = p
        .nodes
        .iter()
        .filter_map(super::desugar::pd_value_name)
        .collect();
    let sent = bq_pd_sent_names(p);
    let mut names: Vec<String> = folds
        .into_iter()
        .map(|(_, s)| s)
        .filter(|s| !s.is_empty() && !named.contains(s) && sent.contains(s))
        .collect();
    names.sort();
    names.dedup();
    let mut next = p
        .nodes
        .iter()
        .map(|n| n.index.untyped() + 1)
        .max()
        .unwrap_or(0);
    let made = names.len();
    for (k, name) in names.into_iter().enumerate() {
        let (r, c) = (next, next + 1);
        next += 2;
        p.nodes.push(Node {
            index: NodeId::from_untyped(r),
            kind: NodeKind::Object,
            name: "r".to_string(),
            args: vec![Arg::Sym(name.clone())],
            body: vec![
                super::msg::GUI_GEN_TAG.to_string(),
                "vfold".to_string(),
                super::plan::pd_load_bind_serial(k).to_string(),
            ],
        });
        p.nodes.push(Node {
            index: NodeId::from_untyped(c),
            kind: NodeKind::Object,
            name: super::symvals::PD_VFOLD.to_string(),
            args: vec![Arg::Sym(name)],
            body: Vec::new(),
        });
        p.edges.push(Edge {
            src_node: NodeId::from_untyped(r),
            src_outlet: OutletIdx::new(0),
            dst_node: NodeId::from_untyped(c),
            dst_inlet: InletIdx::new(0),
        });
    }
    made
}

/// libpd / pdlang mode: the names an in-patch `send` (a `send` folded at load included,
/// `symvals::pd_send_fold_name`) or a `;` part of `p` names.
fn bq_pd_sent_names(p: &Patch) -> HashSet<String> {
    let mut sent: HashSet<String> = HashSet::new();
    for n in &p.nodes {
        if let Some(s) = super::symvals::pd_send_fold_name(p, n) {
            sent.insert(s);
        } else if is_send_obj(n) {
            if let Some(Arg::Sym(s)) = n.args.first() {
                sent.insert(s.clone());
            }
        } else if super::msg::is_seq_msg_in(p.compat, n) {
            if let Ok(sp) = super::msg::split_msg_in(p.compat, n) {
                sent.extend(sp.remote.into_iter().map(|(r, _)| r));
            }
        }
    }
    sent
}

/// The class name a pd-mode `bang~` has while the queue expansion runs.
const BANG_HELD: &str = "@pd bang~";

/// `patch` with every box named `from` renamed to `to`.
fn bq_hold_bang(patch: &Patch, from: &str, to: &str) -> Patch {
    let mut p = patch.clone();
    for n in p.nodes.iter_mut().filter(|n| n.name == from) {
        n.name = to.to_string();
    }
    p
}

/// Phase 3: the sends (in-patch, MIDI output, extern parameters), each bus's receivers in delivery order, and every
/// name something sends to; the host parameters are returned beside them (the plan keeps them).
fn bq_buses(g: &BqGraph) -> Result<(BqBuses, Vec<HostParam>), Diag> {
    let BqGraph {
        p, meta, origin, ..
    } = g;
    let rank = |i: usize| bq_rank(meta, i);
    let mut send_name: HashMap<usize, String> = HashMap::new();
    let mut bus: HashMap<String, Vec<usize>> = HashMap::new();
    // Every `s __hv_<x>out @hv_param` (the MIDI output abstractions' extern sends) is a host output call. `midiout`
    // (expanded above from its libs/pd text) is one of
    // those abstractions, and `__hv_midiout` / `__hv_midioutport` are two more such sends.
    let mut host_send: HashMap<usize, (u32, u32)> = HashMap::new();
    // The host parameters (extern receives / sends) of the expanded patch.
    let (params, param_recv, param_send) = host_params(p)?.unwrap_or_default();
    let pd = p.compat.rules().refusal_text() == RefusalText::PdMode;
    for n in &p.nodes {
        if let Some(h) = host_send_of(n) {
            host_send.insert(n.index.untyped(), h);
            if let Some(Arg::Sym(s)) = n.args.first() {
                send_name.insert(n.index.untyped(), s.clone());
            }
        } else if is_send_obj(n) {
            send_name.insert(n.index.untyped(), qbus_name_in(n, pd)?);
        } else if is_recv_obj(n) {
            bus.entry(qbus_name_in(n, pd)?)
                .or_default()
                .push(n.index.untyped());
        }
    }
    for v in bus.values_mut() {
        if p.compat.rules().order_rules() == OrderRules::Pd {
            // Pd's bus order, newest-created receiver first (plan.rs `pd_bind_serial`); a
            // receive inside an expansion binds at its user object's place, and keeps `rank` within it.
            v.sort_by_key(|i| {
                let u = origin.get(i).map(|o| o.0).unwrap_or(*i);
                (std::cmp::Reverse(pd_bind_serial(p, u)), rank(*i))
            });
        } else {
            v.sort_by_key(|i| rank(*i));
        }
    }
    let mut senders: HashSet<String> = send_name.values().cloned().collect();
    // `;` remote parts are senders too (their refusal is the dispatch's).
    for n in &p.nodes {
        if super::msg::is_seq_msg_in(p.compat, n) {
            if let Ok(sp) = super::msg::split_msg_in(p.compat, n) {
                senders.extend(sp.remote.into_iter().map(|(r, _)| r));
            }
        }
    }
    // A pd-mode send-name switch (symvals.rs) may send to every name a receive binds.
    if p.compat.rules().message_rules() == MessageRules::Pd && super::symvals::pd_name_switches(p) {
        senders.extend(bus.keys().cloned());
    }
    // So may a pd-mode `text sequence -g` line, to the names its text can start a line with, and a `;` target `$k`
    // (host.rs `RtReach`; none in hvcc mode).
    let reach = super::host::RtReach::of(p);
    senders.extend(bus.keys().filter(|k| reach.reaches(k)).cloned());
    Ok((
        BqBuses {
            send_name,
            bus,
            host_send,
            param_recv,
            param_send,
            named_send: super::named_host_sends(p),
            senders,
        },
        params,
    ))
}

/// Phase 4: the host receivers (MIDI input names, extern receives, plain receives no one sends to and, with
/// `sent_host`, the admitted sent ones), sorted, which of them take a bang, and the plain ones for the render ABI.
fn bq_host_recvs(
    patch: &Patch,
    g: &BqGraph,
    b: &BqBuses,
    sent_host: bool,
    sent: &mut Vec<(usize, String)>,
) -> (Vec<String>, HashSet<String>, Vec<(usize, String)>) {
    let BqGraph { p, origin, .. } = g;
    let BqBuses {
        bus, param_recv, ..
    } = b;
    // In a patch with a MIDI input object, every receive of one of hvcc's
    // MIDI input receiver names is a HOST receiver (a type-4 descriptor entry, addressed by its index, `pdlang_send`).
    // With or without a MIDI input object (hvcc's receiver set keys on the receiver names).
    let midi = patch
        .nodes
        .iter()
        .any(|n| is_midi_in_obj(n) || is_midi_in_recv(n));
    let mut host_names: Vec<String> = if midi {
        bus.keys()
            .filter(|k| MIDI_IN_RECEIVERS.contains(&k.as_str()))
            .cloned()
            .collect()
    } else {
        Vec::new()
    };
    // Every extern receive name is a HOST receiver too (hvcc's hash of the name).
    for (nm, _) in param_recv {
        if !host_names.contains(nm) {
            host_names.push(nm.clone());
        }
    }
    let mut host_events: HashSet<String> = param_recv
        .iter()
        .filter(|(_, k)| *k == ExternKind::Event)
        .map(|(nm, _)| nm.clone())
        .collect();
    // A plain `r NAME` that nothing in the patch sends to (the no-sender proof rule, `plain_host_recvs`) is a
    // HOST receiver too: hvcc keeps every connected receiver and a host addresses it by the hash of its name,
    // whether or not it is an extern. It takes the floats (1..=4) and a bang, as an `@hv_event` does.
    let mut plain_host: Vec<(usize, String)> = Vec::new();
    // The no-sender proof rule runs on the patch BEFORE the libs are expanded (`runtime_named_sender`). A pd-mode
    // `list store` whose `send` names are known before the run proves nothing away (`pd_list_store_sends_known_q`).
    let unproven = runtime_named_sender(patch)
        && (super::host::send_right_inlet(patch)
            || super::host::pd_list_store_sends_known_q(patch).is_none());
    // A receive WITH an in-patch sender is a host receiver too (hvcc's switch ignores senders, HR04 HR10 HR13;
    // the host target runs the receive's connections as the in-patch `s` does, at the message's timestamp, HA01-HA03). It is
    // no entry of `plain_host` (that list feeds the render ABI's "never fires" warning, which is false for a sent receive).
    let all_recvs = plain_host_recvs_all(p);
    for (i, nm, is_sent) in &all_recvs {
        if *is_sent {
            // Only a receive the USER wrote: a lib expansion's own internal `r $0-...` (poly, ...) is no entry point a host
            // knows. `origin` holds the nodes the expansion synthesized.
            if !origin.contains_key(i) && !host_names.contains(nm) {
                sent.push((*i, nm.clone()));
            }
        } else if !unproven && !host_names.contains(nm) {
            host_names.push(nm.clone());
            host_events.insert(nm.clone());
            plain_host.push((origin.get(i).map(|o| o.0).unwrap_or(*i), nm.clone()));
        }
    }
    if sent_host {
        for (_, nm) in split_sent_host(sent).0 {
            host_names.push(nm.clone());
            host_events.insert(nm);
        }
    }
    host_names.sort();
    (host_names, host_events, plain_host)
}

/// Phase 5: a receive no one sends to that is no host receiver, and any other run-time / host input, is refused.
fn bq_recv_refusals(
    g: &BqGraph,
    senders: &HashSet<String>,
    host_names: &[String],
) -> Result<(), Diag> {
    let p = &g.p;
    let pd = p.compat.rules().refusal_text() == RefusalText::PdMode;
    for n in &p.nodes {
        if is_recv_obj(n) {
            let nm = qbus_name_in(n, pd)?;
            // A receive that no `s` / `;` sends to and that is no host receiver is refused: a host or run-time input pdlang
            // cannot prove away. One with NO outgoing connection is no receiver in hvcc at all (quotes HR03: removed), so
            // it cannot do anything, whoever sends to it: it is accepted as inert. A receive the build does not expose to
            // the host never comes here: `without_unexposed_recvs` makes it a comment box.
            if !senders.contains(&nm)
                && !host_names.contains(&nm)
                && p.edges.iter().any(|e| e.src_node == n.index)
            {
                return Err(cerr::<Diag>(n, QUEUE_HOST_REFUSAL).id("QUEUE_HOST_REFUSAL"));
            }
        }
        if n.kind == NodeKind::Object && !is_signal_obj(n) {
            if let Some(why) = refused_reason(n) {
                if why.contains("runtime / host input") && !is_recv_obj(n) {
                    return Err(cerr::<Diag>(n, QUEUE_HOST_REFUSAL).id("QUEUE_HOST_REFUSAL"));
                }
            }
        }
    }
    Ok(())
}

/// Phase 6: the binops that keep their right operand in a cell (`stateful`) and, in libpd / pdlang mode, the ones
/// whose left inlet may get a bang (`pd_f1`).
fn bq_stateful(g: &BqGraph) -> (HashSet<usize>, HashSet<usize>) {
    let BqGraph { p, out, pos, .. } = g;
    let node = |i: NodeId| pos.get(&i.untyped()).map(|k| &p.nodes[*k]);
    let stateful: HashSet<usize> = p
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Object)
        .filter_map(|n| {
            binop_of_mode(
                &n.name,
                p.compat.rules().arith_rules() == ArithRules::PdArithmetic,
            )
            .map(|op| (n, op))
        })
        .filter(|(n, op)| {
            binop_always_stateful(*op)
                || p.edges
                    .iter()
                    .any(|e| e.dst_node == n.index && e.dst_inlet == InletIdx::new(1))
        })
        .map(|(n, _)| n.index.untyped())
        .collect();
    // libpd / pdlang mode, the binops whose left inlet may get a bang (Pd's
    // `binop1_bang` sends `f1 op f2`): a control edge into inlet 0 from anything but a binop or unop outlet (which
    // only send floats). Only these keep an `x_f1` cell; hvcc mode has none (a bang is ignored).
    let pd_f1: HashSet<usize> = if p.compat.rules().arith_rules() == ArithRules::PdArithmetic {
        out.iter()
            .filter(|((src, _), _)| {
                node(NodeId::from_untyped(*src))
                    .map(|s| {
                        s.kind != NodeKind::Object
                            || (binop_of(&s.name).is_none() && unop_of(&s.name).is_none())
                    })
                    .unwrap_or(true)
            })
            .flat_map(|(_, d)| d.iter())
            .filter(|(d, di)| {
                *di == InletIdx::new(0)
                    && node(NodeId::from_untyped(*d))
                        .map(|x| {
                            x.kind == NodeKind::Object && binop_of_mode(&x.name, true).is_some()
                        })
                        .unwrap_or(false)
            })
            .map(|(d, _)| *d)
            .collect()
    } else {
        HashSet::new()
    };
    (stateful, pd_f1)
}

/// Phase 7: the `__delay`s (each one's period checked) and, in libpd / pdlang mode, the ones that are a user `pipe`.
#[allow(clippy::type_complexity)]
fn bq_delays(
    patch: &Patch,
    g: &BqGraph,
) -> Result<(Vec<QDelay>, HashMap<usize, u32>, HashSet<u32>), Diag> {
    let BqGraph { p, origin, .. } = g;
    let mut delays = Vec::new();
    let mut delay_of: HashMap<usize, u32> = HashMap::new();
    for n in &p.nodes {
        if n.kind == NodeKind::Object && n.name == "@hv __delay" {
            let ms = n.args.first().and_then(|a| a.as_num()).unwrap_or(0.0);
            let ms = c_float_literal(ms);
            let unit = n.args.get(1).and_then(|a| a.as_num()).unwrap_or(1.0);
            let unit = c_float_literal(unit);
            let org = origin
                .get(&n.index.untyped())
                .map(|o| o.0)
                .unwrap_or(n.index.untyped());
            if !ms.is_finite() {
                return Err(cerr::<Diag>(
                    patch.node(NodeId::from_untyped(org)).unwrap_or(n),
                    TIMED_MS_REFUSAL,
                )
                .id("TIMED_MS_REFUSAL")
                .code(Code::HvccUndefined));
            }
            // The period in ms is `unit * ms` (a unit past hvcc's sample bound is refused by the same bound).
            if (ms.max(0.0) as f64) * (unit as f64) * 192.0 >= 4294967296.0 {
                return Err(cerr::<Diag>(
                    patch.node(NodeId::from_untyped(org)).unwrap_or(n),
                    QUEUE_PERIOD_REFUSAL,
                )
                .id("QUEUE_PERIOD_REFUSAL")
                .code(Code::HvccUndefined));
            }
            delay_of.insert(n.index.untyped(), delays.len() as u32);
            delays.push(QDelay {
                origin: org,
                init_ms: ms,
                unit,
                bound: 0,
                slots: HV_DELAY_SLOTS as u32,
                flushed: false,
                newest_first: false,
                capped: None,
                silent_cap: None,
            });
        }
    }
    // Under -fcompat=libpd, the delays of a user `pipe` take Pd's `pipe_list`
    // (a bang sends the stored float; qsim.rs `pd_pipe_msg`). A `pipe` inside an expanded abstraction (makenote's)
    // has another origin and keeps hvcc's `__delay`; a pd-mode `makenote`'s `stop` (`msg::pd_makenote_method`, a `flush`)
    // sends its note-offs newest first as a flushed `pipe` does (`QDelay::newest_first`, set with the bounds).
    let pd_pipe: HashSet<u32> = if patch.compat.rules().clock().is_pd() {
        delays
            .iter()
            .enumerate()
            .filter(|(_, dl)| {
                patch
                    .node(NodeId::from_untyped(dl.origin))
                    .map(|o| o.kind == NodeKind::Object && o.name == "pipe")
                    .unwrap_or(false)
            })
            .map(|(i, _)| i as u32)
            .collect()
    } else {
        HashSet::new()
    };
    Ok((delays, delay_of, pd_pipe))
}

/// Phase 8: the loadbangs in the mode's init order, hvcc's or (the pd modes) Pd's load-time walk (a loadbang with an
/// input refused).
fn bq_inits(patch: &Patch, g: &BqGraph) -> Result<Vec<NodeId>, Diag> {
    let BqGraph {
        p, meta, origin, ..
    } = g;
    let rank = |i: usize| bq_rank(meta, i);
    let mut inits: Vec<NodeId> = p
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Object && n.name == "loadbang")
        .map(|n| n.index)
        .collect();
    inits.sort_by_key(|i| rank((*i).untyped()));
    if patch.compat.rules().order_rules() == OrderRules::Pd {
        // The pd modes: Pd's load-time walk, as the static schedule's `bmc_loadbangs` (no hvcc priorities).
        inits = pd_init_order(&p.pd_canvases, &inits, |i| {
            origin.get(&i.untyped()).map(|o| NodeId::from_untyped(o.0))
        });
    } else if inits.len() > 1 {
        // hvcc's init order (hvinit::order_init: descending priority; a loadbang's receive is
        // one canvas deeper than the loadbang, a user `r __hv_init`'s is its own canvas; equal keys keep `rank`).
        let ierr = |i: usize, why: &str| -> Diag {
            let org = origin.get(&i).map(|o| o.0).unwrap_or(i);
            match patch.node(NodeId::from_untyped(org)) {
                Some(n) if n.index != NodeId::from_untyped(i) || !is_hv_init_recv(n) => {
                    cerr(n, why)
                }
                Some(n) => diag!("control: `{}` (node {}): {}", init_class(n), n.index, why)
                    .at_node(n.index, init_class(n)),
                None => diag!("control: `loadbang` (node {}): {}", i, why)
                    .at_node(NodeId::from_untyped(i), "loadbang"),
            }
        };
        let mut rx = Vec::new();
        for i in &inits {
            let n = p.node(*i).expect("loadbang");
            let (d, k) = meta
                .get(&i.untyped())
                .cloned()
                .unwrap_or((1, vec![(*i).untyped()]));
            rx.push(InitRx {
                idx: (*i),
                explicit: init_priority(n).map_err(|why| ierr((*i).untyped(), why))?,
                rdepth: if is_hv_init_recv(n) { d } else { d + 1 },
                serial: k,
            });
        }
        let bound = recv_bound(patch).max(recv_bound(p)).max(inits.len());
        inits = order_init(&rx, bound).map_err(|(i, why)| {
            let d = ierr(i.untyped(), why);
            match order_init_code(why) {
                Some(c) => d.code(c),
                None => d,
            }
        })?;
    }
    for i in &inits {
        if p.edges.iter().any(|e| e.dst_node == (*i)) {
            let n = p.node(*i).expect("loadbang");
            return Err(cerr::<Diag>(
                n,
                "a loadbang with an input (runtime input) is not supported",
            )
            .code(Code::StaticSchedule));
        }
    }
    Ok(inits)
}

/// Phase 9: the `random` seeds, the control tables, the libpd / pdlang-mode `array` specs and the run-time-written
/// tables (`mtab_init`).
#[allow(clippy::type_complexity)]
fn bq_tables(
    patch: &Patch,
) -> Result<
    (
        HashMap<usize, u32>,
        HashMap<String, Vec<f32>>,
        HashMap<usize, (Vec<PdArraySpec>, bool, bool)>,
        HashMap<String, Vec<f32>>,
    ),
    Diag,
> {
    let rand_init = random_seed_map(patch)?;
    let tab_defs = queue_table_defs(patch)?;
    // Each libpd / pdlang-mode `array` box resolved on the patch as written (the expansion
    // below rewrites the objects that feed it), with whether a float may reach its onset and its count: one spec per
    // table it can be pointed at (its own first, `pd_array_specs`).
    let mut arr_spec: HashMap<usize, (Vec<PdArraySpec>, bool, bool)> = HashMap::new();
    if patch.compat.rules().table_model() == TableModel::Pd {
        for n in patch.nodes.iter().filter(|n| is_pd_array_box(n)) {
            let s = pd_array_specs(patch, n).map_err(|w| super::coded_as(cerr(n, w.text()), &w))?;
            arr_spec.insert(
                n.index.untyped(),
                (
                    s,
                    pd_array_onset_dyn(patch, n),
                    pd_array_count_dyn(patch, n),
                ),
            );
        }
    }
    // The tables a control `tabwrite` / `array set` writes at run time (libpd / pdlang
    // mode), each with Pd's load-time contents; every shape not built is refused here (`pd_mtab_init`).
    // hvcc mode: the tables a control `tabwrite` writes (`bq_hv_mtab_init`), in cells too.
    // A table one `tabsend~` writes and a control `tabread` reads is cells too, the sender storing into them
    // (`pd_sendtab_init`; a control writer beside the sender was refused by `pd_mtab_init`).
    let mtab_init: HashMap<String, Vec<f32>> =
        if patch.compat.rules().table_model() == TableModel::Pd {
            let mut m = pd_mtab_init(patch)?;
            for (t, d) in super::pd_sendtab_init(patch)? {
                m.entry(t).or_insert(d);
            }
            m
        } else {
            bq_hv_mtab_init(patch)?
        };
    Ok((rand_init, tab_defs, arr_spec, mtab_init))
}

/// Rule I's declared ranges: receiver hash -> [min, max] of every PARAMETER_IN entry with a finite range (empty
/// under the internal opt-out PDLANG_ASSUME_PARAM_RANGE=0).
fn bq_param_ranges(params: &[HostParam]) -> HashMap<u32, (f32, f32)> {
    if !assume_param_range() {
        return HashMap::new();
    }
    params
        .iter()
        .filter(|p| p.ptype == 0 && p.min.is_finite() && p.max.is_finite() && p.min <= p.max)
        .map(|p| (p.hash, (p.min, p.max)))
        .collect()
}

/// Phase 9a (libpd / pdlang mode, a patch that writes a `text` at run time): the shape fixpoint
/// (symvals/text.rs [`super::symvals::text::TxSim`]): probe generations of pass 0 from the shapes of each written
/// text's `-k` lines, each adding the shapes its writers make (a probe's `makefilename` boxes in their probe form),
/// until one adds none. A text with more than `TEXT_SHAPE_CAP` shapes is refused at its `text define`. Any other
/// patch: nothing is run.
fn bq_text_shapes(patch: &Patch, c: &mut BqCtx) -> Result<(), Diag> {
    use super::symvals::text::{
        text_shape_seed, TextBox, TxSim, PD_TEXT_SHAPE_CAP_REFUSAL, TEXT_SHAPE_CAP,
    };
    if patch.compat.rules().class_model() == ClassModel::Hvcc {
        return Ok(());
    }
    let mut shapes = text_shape_seed(&c.g.p).shapes;
    if shapes.is_empty() {
        return Ok(());
    }
    let mkfn = c.g.p.nodes.iter().any(is_pd_mkfn_box) || super::symvals::pd_name_ids(&c.g.p);
    // Every round but the last adds a shape: at most the cap per text before one is over it.
    for _ in 0..TEXT_SHAPE_CAP * shapes.len() + 2 {
        if let Some((name, _)) = shapes.iter().find(|(_, v)| v.len() > TEXT_SHAPE_CAP) {
            let d = c.g.p.nodes.iter().find(|n| {
                super::symvals::text::is_pd_text_box(n)
                    && matches!(super::symvals::text::text_box(n), Ok(TextBox::Define(Some(m))) if m == *name)
            });
            return Err(match d {
                Some(d) => cerr(d, PD_TEXT_SHAPE_CAP_REFUSAL),
                None => diag!("control: {}", PD_TEXT_SHAPE_CAP_REFUSAL),
            });
        }
        c.txt = TxSim {
            probe: true,
            shapes: shapes.clone(),
            ..TxSim::default()
        };
        c.mkfn = MkSim {
            probe: mkfn,
            ..MkSim::default()
        };
        let sim = bq_pass(patch, c, 0, super::SymTab::default())?.0;
        let grew = sim.txt.grew;
        shapes = sim.txt.shapes;
        if !grew {
            c.txt = TxSim {
                shapes,
                ..TxSim::default()
            };
            c.mkfn = MkSim::default();
            return Ok(());
        }
    }
    Err(diag!("control: {}", PD_TEXT_SHAPE_CAP_REFUSAL))
}

/// Phase 9b (libpd / pdlang mode, a patch with a `makefilename`): the domains of each box's run-time inputs
/// (symvals/makefilename.rs), from probe generations of pass 0 and Rule I's interval analysis over each, until
/// they are stable; the symbol table the last probe made, which the generation starts from (every id keeps its
/// value). Any other patch: nothing is run, the default table. Each probe also names the switches whose names the
/// load sets once (`symvals::pd_load_name_folds`): when they are not the tagged `folds` (less the `rejected` boxes
/// and the `value`s folded by their message box), `Err` with them, to build again with those tagged. Last, the
/// settled domains' candidates of ELSE's re-bound `receiver`s (`elsereceiver::er_probe_cands`): `Err` with them
/// when a box's tag lacks one.
fn bq_mkfn_domains(
    patch: &Patch,
    c: &mut BqCtx,
    params: &[HostParam],
    folds: (&[(usize, String)], &HashSet<usize>),
) -> Result<Result<super::SymTab, BqRestart>, Diag> {
    let mut syms = super::SymTab::default();
    if patch.compat.rules().class_model() == ClassModel::Hvcc
        || !(c.g.p.nodes.iter().any(is_pd_mkfn_box) || super::symvals::pd_name_ids(&c.g.p))
    {
        return Ok(Ok(syms));
    }
    let (tagged, rejected) = folds;
    let ranges = bq_param_ranges(params);
    let mut doms = MkDoms::default();
    let mut stable = false;
    for round in 0..MKFN_ROUNDS {
        c.mkfn = MkSim {
            probe: true,
            doms: doms.clone(),
            probe_tabs: HashMap::new(),
        };
        let (sim, sig_cells, osc_cells, _envs, snaps) = bq_pass(patch, c, 0, syms.clone())?;
        let mut ext = bq_ext_cells(patch, &sim, &sig_cells, &osc_cells, &snaps);
        // A cell a loop writes is unknown to the interval facts (bounds.rs `loop_cells_unknown`); a loop body with a
        // timed statement (a schedule's payload reaches its target's facts) is not reasoned over. A cell a C
        // external's outlet arm writes is unknown too (the facts do not walk the arms, whose locals are unknown
        // there); an arm that enqueues is not reasoned over, nor a box whose recorded input an arm reaches (the
        // domains read only the recordings outside the arms).
        let rule_i = format!(
            "{} of the `makefilename` names",
            super::range::RANGE_ANALYSIS
        );
        let rule_i = rule_i.as_str();
        let lw = super::bounds::loop_writes(&sim.targets);
        if lw.timed {
            return Err(super::sim::loop_analysis_refusal(rule_i));
        }
        let (arm_cells, arm_timed) = super::bounds::ext_arm_effects(&sim.targets);
        let ext_box = |i: NodeId| c.g.p.node(i).or_else(|| patch.node(i));
        if let Some(inst) = arm_timed {
            let what = super::bounds::EXT_ARM_TIMED_REFUSAL.replace("{}", rule_i);
            let node = super::ext_q::ext_numbers(&c.g.p)
                .into_iter()
                .find(|(_, k)| *k == inst)
                .and_then(|(i, _)| ext_box(NodeId::from_untyped(i)));
            return Err(match node {
                Some(n) => cerr(n, &what),
                None => diag!("control: {}", what),
            });
        }
        let probe = |t: u32| sim.mkfn.probe_tabs.get(&t).map(|(b, _)| *b);
        if let Some(n) = super::bounds::ext_arm_tab_read(&sim.targets, &probe).and_then(ext_box) {
            return Err(cerr(
                n,
                &super::bounds::EXT_ARM_NAME_REFUSAL.replace("{}", rule_i),
            ));
        }
        ext.extend(arm_cells);
        let w = lw.cells();
        let facts = if w.is_empty() {
            super::range_facts(&sim.targets, &sim.cells, &ext, &ranges)
        } else {
            let fresh = CellId::new(sim.cells.len() as u32);
            let ut = super::bounds::loop_cells_unknown(&sim.targets, &w, fresh);
            let mut uext = ext.clone();
            uext.insert(fresh);
            super::range_facts(&ut, &sim.cells, &uext, &ranges)
        };
        let nd = mkfn_domains(&sim.targets, &sim.mkfn.probe_tabs, facts.as_ref());
        let found: Vec<(usize, Option<String>)> = super::symvals::pd_load_name_folds(
            &sim.targets,
            &sim.mkfn.probe_tabs,
            facts.as_ref(),
            &sim.syms,
        )
        .into_iter()
        .filter(|(i, _)| {
            !rejected.contains(i)
                && patch.node(NodeId::from_untyped(*i)).is_some_and(|n| {
                    tagged.iter().any(|(t, _)| t == i)
                        || super::symvals::pd_value_fold_name(patch, n).is_none()
                })
        })
        .collect();
        let last = nd == doms || round + 1 == MKFN_ROUNDS;
        if let Some(next) = bq_fold_next(&found, tagged, last) {
            return Ok(Err(BqRestart::Folds(next)));
        }
        syms = sim.syms.clone();
        if nd == doms {
            stable = true;
            break;
        }
        doms = nd;
    }
    if !stable {
        // A chain that never settles: its run-time symbols are open.
        doms.retain(|(_, k), _| *k == MkKind::F);
    }
    if let Some(next) = super::elsereceiver::er_probe_cands(patch, &doms, &syms) {
        return Ok(Err(BqRestart::Cands(next)));
    }
    c.mkfn = MkSim {
        probe: false,
        doms,
        probe_tabs: HashMap::new(),
    };
    Ok(Ok(syms))
}

/// The switches to build again with after a probe ([`bq_mkfn_domains`]), or `None` to go on with the `tagged` ones.
/// `found` is the probe's `symvals::pd_load_name_folds`; a tagged empty name stands for a switch set once at load
/// whose id the probes have not yet bounded to one (it sends to no name meanwhile). A tagged switch keeps its tag
/// while a probe shows it set once at load with its name, or with an id not yet bounded, except in the `last`
/// probe, which must show its name; any other switch so shown is added. A tagged switch left out of the result is
/// one the build rejects for good ([`build_queue_with`]).
fn bq_fold_next(
    found: &[(usize, Option<String>)],
    tagged: &[(usize, String)],
    last: bool,
) -> Option<Vec<(usize, String)>> {
    let mut next = Vec::new();
    let mut changed = false;
    for (i, s) in tagged {
        match found.iter().find(|(j, _)| j == i).map(|(_, f)| f) {
            Some(Some(t)) if t == s => next.push((*i, s.clone())),
            Some(Some(t)) if s.is_empty() => {
                changed = true;
                next.push((*i, t.clone()));
            }
            Some(None) if !last => next.push((*i, s.clone())),
            _ => changed = true,
        }
    }
    for (i, f) in found {
        if tagged.iter().any(|(t, _)| t == i) || (last && f.is_none()) {
            continue;
        }
        changed = true;
        next.push((*i, f.clone().unwrap_or_default()));
    }
    next.sort();
    changed.then_some(next)
}

/// Phase 10: the generation, run twice ([`bq_pass`]) from the symbol table `syms0`; pass 1's shared program is
/// checked against pass 0's.
fn bq_passes<'q>(
    patch: &Patch,
    c: &'q BqCtx,
    syms0: super::SymTab,
) -> Result<(BqPass<'q>, SharedPlan), Diag> {
    // Two passes of the SAME generation. Pass 0 = the flat program (as before, bounded
    // by MAX_QUEUE_FLAT_STMTS): every analysis below reads it, every refusal is its own. Pass 1 = MEMO mode: each
    // (node, inlet, message) send generated once as a proc; `share_plan` then outlines the procs reached from two
    // places, checks the shared program against the flat one and bounds it by MAX_QUEUE_STMTS
    // (docs/DESIGN-control-runtime.md section 39).
    let mut pass0: Option<BqPass> = None;
    let mut shared: Option<SharedPlan> = None;
    for pass in 0..2 {
        // Pass 1 gives every symbol pass 0's id (the shared bodies hold the same constants).
        let syms = pass0
            .as_ref()
            .map(|p| p.0.syms.clone())
            .unwrap_or_else(|| syms0.clone());
        let (sim, sig_cells, osc_cells, envs, snaps) = bq_pass(patch, c, pass, syms)?;
        if pass == 0 {
            pass0 = Some((sim, sig_cells, osc_cells, envs, snaps));
        } else {
            let p0 = pass0.as_ref().expect("pass 0");
            shared = Some(share_plan(
                &p0.0,
                &sim,
                (&p0.1, &p0.2, &p0.3, &p0.4),
                (&sig_cells, &osc_cells, &envs, &snaps),
            )?);
        }
    }
    Ok((pass0.expect("pass 0"), shared.expect("pass 1")))
}

/// Phase 10a: one pass's sim, every table and map filled from `c`, nothing allocated yet.
fn bq_sim(c: &BqCtx, pass: u32) -> QSim<'_> {
    let BqCtx {
        g,
        b,
        stateful,
        pd_f1,
        delays,
        delay_of,
        pd_pipe,
        rand_init,
        tab_defs,
        arr_spec,
        mtab_init,
        ..
    } = c;
    let BqGraph {
        p,
        origin,
        pos,
        out,
        wires_in,
        ..
    } = g;
    let BqBuses {
        send_name,
        host_send,
        param_send,
        named_send,
        bus,
        ..
    } = b;
    QSim {
        p,
        pos: pos.clone(),
        out: out.clone(),
        wires_in: wires_in.clone(),
        send_name: send_name.clone(),
        host_send: host_send.clone(),
        param_send: param_send.clone(),
        named_send: named_send.clone(),
        bus: bus.clone(),
        stateful: stateful.clone(),
        pd_f1: pd_f1.clone(),
        pd_f1_cell: HashMap::new(),
        er_cells: HashMap::new(),
        er_sets: None,
        er_learner: None,
        er_in_ping: false,
        origin: origin.clone(),
        cells: Vec::new(),
        cell_of: HashMap::new(),
        pack_cells: HashMap::new(),
        lprep: HashMap::new(),
        lprep_used: HashSet::new(),
        msg_cells: HashMap::new(),
        expr_cells: HashMap::new(),
        pd_vu_cell: HashMap::new(),
        gui_list_cell: HashMap::new(),
        delays: delays.clone(),
        delay_of: delay_of.clone(),
        targets: vec![QTarget::default()],
        tkey: HashMap::new(),
        todo: Vec::new(),
        nloc: 0,
        nstmt: 0,
        sig_cell: HashMap::new(),
        osc_cell: HashMap::new(),
        rand_init: rand_init.clone(),
        rand_cells: Vec::new(),
        pdtimer_cells: Vec::new(),
        pdtimer_units: Vec::new(),
        pdline_cells: Vec::new(),
        line_cell: HashMap::new(),
        line_in_cell: HashMap::new(),
        vline_cell: HashMap::new(),
        bp_cell: HashMap::new(),
        snap_cell: HashMap::new(),
        thr_cell: HashMap::new(),
        thr_plan: Vec::new(),
        tabpd_plan: Vec::new(),
        bangs_plan: Vec::new(),
        ext_clock_plan: Vec::new(),
        lop_cell: HashMap::new(),
        phase_cell: HashMap::new(),
        vcf_cell: HashMap::new(),
        biquad_cell: HashMap::new(),
        tabw_cell: HashMap::new(),
        tabp_cell: HashMap::new(),
        tabo_cell: HashMap::new(),
        delr_cell: HashMap::new(),
        tabsel_cell: HashMap::new(),
        tabsel_names: HashMap::new(),
        arr_cell: HashMap::new(),
        arr_spec: arr_spec.clone(),
        tab_defs: tab_defs.clone(),
        tab_idx: HashMap::new(),
        tables: Vec::new(),
        mtab_init: mtab_init.clone(),
        mtab_of: HashMap::new(),
        mtabs: Vec::new(),
        mtab_ix: HashMap::new(),
        host_tab_v: HashMap::new(),
        mtab_rsz: None,
        mtab_lc: HashMap::new(),
        mtab_ovr: HashMap::new(),
        tab_sel: HashMap::new(),
        tab_rt: HashMap::new(),
        arr_rand: HashMap::new(),
        arr_copy: HashMap::new(),
        arr_sel: HashMap::new(),
        arr_rt: HashMap::new(),
        txt_rt: HashMap::new(),
        stmt_max: MAX_QUEUE_FLAT_STMTS,
        memo: if pass == 1 {
            Some(QMemo::default())
        } else {
            None
        },
        pd_pipe: pd_pipe.clone(),
        init_gen: false,
        host_loads: Vec::new(),
        host_hits: HashMap::new(),
        syms: super::SymTab::default(),
        text_cells: HashMap::new(),
        mkfn: c.mkfn.clone(),
        txt: c.txt.clone(),
        name_cells: HashMap::new(),
        fold_cells: HashMap::new(),
        // On by every real build; a unit test can force it off ([`loops_on`] / [`LOOPS_TEST`]). `send_loop` forms a
        // loop only for the widened poly counting-loop shape, never for an exactly-unrollable recursion.
        allow_loops: loops_on(),
        active: Vec::new(),
        hdr_gid: 0,
        ext_inst: super::ext_q::ext_numbers(p),
    }
}

/// Phase 10b: one pass of the generation: the state cells in their fixed order, then the targets (init, host, env~,
/// snapshot~, threshold~, tabplay~ done) and the bodies of the delay targets reached.
fn bq_pass<'q>(
    patch: &Patch,
    c: &'q BqCtx,
    pass: u32,
    syms: super::SymTab,
) -> Result<BqPass<'q>, Diag> {
    let mut sim = bq_sim(c, pass);
    sim.syms = syms;
    bq_table_cells(&mut sim);
    let (sig_cells, osc_cells) = bq_sig_cells(patch, &mut sim)?;
    let (snap_nodes, thr_nodes, tabpd_nodes) = bq_probe_cells(&mut sim)?;
    bq_init_target(&mut sim, &c.inits)?;
    bq_host_targets(&mut sim, patch, &c.host_names, &c.host_events, c.host_kinds)?;
    // `-fhost-gui`: the listed boxes' input targets, host targets after the receivers' (none without the flag).
    sim.gui_input_targets();
    let envs = bq_env_targets(&mut sim)?;
    let snaps = bq_snap_targets(&mut sim, &snap_nodes)?;
    bq_thr_targets(&mut sim, &thr_nodes)?;
    bq_tabpd_targets(&mut sim, &tabpd_nodes)?;
    bq_bang_targets(&mut sim)?;
    sim.ext_clock_targets()?;
    bq_delay_bodies(&mut sim)?;
    // The narrowed candidate list of every `set`-re-targeted signal table object, the
    // single source of truth codegen's `alts` read ([`QueuePlan::tabsel_names`]). Computed after the targets so the id
    // analysis's domains (`c.mkfn.doms`) are available; a `send_sig_tabsel` of a `set` into it fills the same entry.
    for n in &patch.nodes {
        if q_tabsel_target(patch, n) {
            sim.pd_sig_tab_names(n.index.untyped(), n)?;
        }
    }
    Ok((sim, sig_cells, osc_cells, envs, snaps))
}

/// Cells 1: each queue-driven pd-mode `tabwrite~`'s, each queue-driven `tabplay~`'s and each pd-mode `tabosc4~`'s
/// cells, in that order.
fn bq_table_cells(sim: &mut QSim) {
    let p = sim.p;
    // Each queue-driven pd-mode `tabwrite~`'s two cells (onset, pending command), 0: no
    // command, so the writer starts as Pd's does, not recording (`d_phase = MAX_PHASE`).
    for n in &p.nodes {
        if q_tabw_target(p, n) {
            let c = CellId::new(sim.cells.len() as u32);
            sim.cells.extend([0.0f32, 0.0]);
            sim.tabw_cell.insert(n.index.untyped(), c);
        }
        // An hvcc-mode one's HV_TABW_CELLS cells, all 0 (no command; the size and
        // samplerate operands are 0 until their loadbangs, as the abstraction's `-` and `/` are).
        if q_hv_tabw_target(p, n) {
            let c = CellId::new(sim.cells.len() as u32);
            sim.cells.extend([0.0f32; HV_TABW_CELLS as usize]);
            sim.tabw_cell.insert(n.index.untyped(), c);
        }
    }
    // Each queue-driven `tabplay~`'s three cells (onset, length, pending
    // command), 0: no command, so the player starts as Pd's does, not playing (`d_phase = 0x7fffffff`).
    for n in &p.nodes {
        if q_tabplay_target(p, n) {
            let c = CellId::new(sim.cells.len() as u32);
            sim.cells.extend([0.0f32, 0.0, 0.0]);
            sim.tabp_cell.insert(n.index.untyped(), c);
        }
    }
    // Each queue-driven pd-mode `tabosc4~`'s two cells (the phase Pd's ft1 sets, a
    // pending flag), 0: none pending, so the oscillator keeps Pd's initial `x_phase = 0`.
    for n in &p.nodes {
        if q_tabosc_target(p, n) {
            let c = CellId::new(sim.cells.len() as u32);
            sim.cells.extend([0.0f32, 0.0]);
            sim.tabo_cell.insert(n.index.untyped(), c);
        }
    }
    // Each queue-driven `delread~`'s two cells (the delay in ms, a pending flag), 0: none pending, so the reader keeps
    // the delay of its creation argument, which the signal side sets at init. hvcc mode's ms cell starts at that
    // argument: a message whose first atom is no float re-seeks with the stored ms.
    for n in &p.nodes {
        if q_delread_target(p, n) {
            let c = CellId::new(sim.cells.len() as u32);
            let ms0 = if p.compat.rules().clock().is_pd() {
                0.0
            } else {
                hv_delread_ms0(n)
            };
            sim.cells.extend([ms0, 0.0]);
            sim.delr_cell.insert(n.index.untyped(), c);
        }
    }
    // Each `set`-re-targeted pd-mode `tabread~` / `tabread4~`'s one selector cell, 0: its own
    // table, as Pd's reader starts.
    for n in &p.nodes {
        if q_tabsel_target(p, n) {
            let c = CellId::new(sim.cells.len() as u32);
            sim.cells.push(0.0);
            sim.tabsel_cell.insert(n.index.untyped(), c);
        }
    }
}

/// Cells 2: each queue-driven signal object's state cells in node order (`line~`, `bp~`, `lop~` / `hip~`, `vcf~`,
/// `biquad~`, a signal-frequency `osc~`'s phase, `sig~`, a k-rate `osc~` / `phasor~`); returns the sig~ and osc~ cells.
#[allow(clippy::type_complexity)]
fn bq_sig_cells(
    patch: &Patch,
    sim: &mut QSim,
) -> Result<(Vec<(usize, CellId)>, Vec<(usize, CellId)>), Diag> {
    let p = sim.p;
    // Every message-driven `sig~` / frequency-driven `osc~` (a control edge into it) gets
    // its state cell FIRST, in node order, so it exists even if no dispatch reaches it. Its init value:
    // the sig~'s arg; an osc~'s cell is a placeholder (its i32 increment is written by init).
    let mut sig_cells: Vec<(usize, CellId)> = Vec::new();
    let mut osc_cells: Vec<(usize, CellId)> = Vec::new();
    let pd_osc_lo = pd_osc_lo_mode(patch);
    for n in &p.nodes {
        if !q_sig_target(p, n) {
            continue;
        }
        if q_line_target(p, n) {
            // sLine_init: n = 0, x = m = t = 0.
            let c = CellId::new(sim.cells.len() as u32);
            // Rule L: a pd-mode line~ has seven cells (crate::control::PdLine), all zero.
            let w = line_words(patch.compat.rules().clock().is_pd());
            sim.cells.extend(std::iter::repeat_n(0.0f32, w as usize));
            sim.line_cell.insert(n.index.untyped(), c);
            // A pd-mode one with an edge into its right inlet: its `x_inletvalue` (`line_tilde_new`: 0).
            if patch.compat.rules().signal_inlet_rule() == SignalInletRule::Pd
                && p.edges
                    .iter()
                    .any(|e| e.dst_node == n.index && e.dst_inlet == InletIdx::new(1))
            {
                sim.line_in_cell.insert(n.index.untyped(), c.offset(w));
                sim.cells.push(0.0);
            }
            continue;
        }
        if crate::control::vline::q_vline_target(p, n) {
            // vline_tilde_new: all zero but `x_targettime = 1e20`.
            let c = CellId::new(sim.cells.len() as u32);
            let cap = crate::control::vline::vline_cap(p, n);
            sim.cells
                .extend(crate::control::vline::vline_init_cells(cap));
            sim.vline_cell.insert(n.index.untyped(), (c, cap));
            continue;
        }
        if bq_filter_cells(sim, n)? {
            continue;
        }
        if q_osc_phase_target(p, n) || q_phasor_phase_target(p, n) {
            // Rule E: a signal-frequency osc~'s or (the pd modes) phasor~'s phase cells (value, pending flag), both 0.
            let c = CellId::new(sim.cells.len() as u32);
            sim.cells.extend([0.0f32, 0.0]);
            sim.phase_cell.insert(n.index.untyped(), c);
            continue;
        }
        if n.name == "sig~" {
            let k = n.args.first().and_then(|a| a.as_num()).unwrap_or(0.0);
            let c = sim.cell(n.index.untyped(), c_float_literal(k));
            sim.sig_cell.insert(n.index.untyped(), c);
            sig_cells.push((n.index.untyped(), c));
        } else {
            let c = sim.cell(n.index.untyped(), 0.0);
            sim.osc_cell.insert(n.index.untyped(), c);
            osc_cells.push((n.index.untyped(), c));
            if pd_osc_lo && n.name == "osc~" {
                // libpd mode's osc~ step has 11 bits below the i32
                // increment (Pd's 2^-43-cycle grid): their cell follows (init writes it).
                sim.cells.push(0.0);
            }
            if q_has_phase_edge(p, n) {
                // Rule E (b): a k-rate osc~'s phase cells (bits, pending flag), both 0.
                let pc = CellId::new(sim.cells.len() as u32);
                sim.cells.extend([0.0f32, 0.0]);
                sim.phase_cell.insert(n.index.untyped(), pc);
            }
        }
    }
    Ok((sig_cells, osc_cells))
}

/// Cells 2a: a queue-driven `bp~`'s or `lop~` / `hip~`'s cells, else [`bq_coef_cells`]'s (`vcf~`, `biquad~`), tried
/// in that order; false if `n` is none of them.
fn bq_filter_cells(sim: &mut QSim, n: &Node) -> Result<bool, Diag> {
    let p = sim.p;
    if q_bp_target(p, n) {
        // b0 a1 a2 placeholders (init writes the loadbang chain's values); q is the
        // creation arg (default 1, `@hv_arg $2 q float 1`) through `[max 0.001]`. In libpd / pdlang mode
        // Pd's bp~ reads only the stored centre frequency (cell 3; sigbp_new's A_DEFFLOAT default 0) and the
        // lowering keeps the creation q.
        let pd = p.compat.rules().kernels() == Kernels::Pd;
        let q = match n.args.get(1) {
            None if pd => 0.0f32,
            None => 1.0f32,
            Some(a) => match a.as_num() {
                Some(v) => c_float_literal(v),
                None => {
                    return Err(
                        cerr::<Diag>(n, "a `bp~` q that is not a number is not supported")
                            .code(Code::BadArgument),
                    )
                }
            },
        };
        let fc = match n.args.first() {
            None if pd => 0.0f32,
            None => 22050.0f32,
            Some(a) => match a.as_num() {
                Some(v) => c_float_literal(v),
                None => {
                    return Err(
                        cerr::<Diag>(n, "a `bp~` fc that is not a number is not supported")
                            .code(Code::BadArgument),
                    )
                }
            },
        };
        let c = CellId::new(sim.cells.len() as u32);
        sim.cells.extend([0.0f32, 0.0, 0.0, fc]);
        sim.bp_cell
            .insert(n.index.untyped(), (c, q.max(c_float_literal(0.001))));
        return Ok(true);
    }
    if q_lop_target(p, n) {
        // Rule D: gain / b placeholders (init writes the loadbang chain's values) and the
        // stored cutoff: `[f $1]` holds the creation fc (`@hv_arg $1 fc float 22050`, `... fc float 0`).
        let dflt = if n.name == "lop~" { 22050.0 } else { 0.0 };
        let fc = match n.args.first() {
            None => dflt,
            Some(a) => match a.as_num() {
                Some(v) => c_float_literal(v),
                None => {
                    return Err(cerr::<Diag>(
                        n,
                        &format!(
                            "a `{}` cutoff that is not a number is not supported",
                            n.name
                        ),
                    )
                    .code(Code::BadArgument))
                }
            },
        };
        let c = CellId::new(sim.cells.len() as u32);
        sim.cells.extend([0.0f32, 0.0, fc]);
        if n.name == "lop~" {
            // hz2rad's stored cBinop k (a placeholder: init writes the
            // loadbang chain's 6.28319 / sr; a list's float element 1 replaces it).
            sim.cells.push(0.0);
        }
        sim.lop_cell.insert(n.index.untyped(), c);
        return Ok(true);
    }
    bq_coef_cells(sim, n)
}

/// Cells 2b: a queue-driven `vcf~`'s or pd-mode `biquad~`'s cells (tried after `bq_filter_cells`'s); false if `n` is
/// neither.
fn bq_coef_cells(sim: &mut QSim, n: &Node) -> Result<bool, Diag> {
    let p = sim.p;
    if q_vcf_target(p, n) {
        // The vcf~'s three k-rate values, initialised to the creation q's folded loadbang
        // chain (`f $1` = $1, default 0), then the stored q of its `[f $1]`.
        let q = match n.args.first() {
            None => 0.0,
            Some(a) => match a.as_num() {
                Some(v) => c_float_literal(v),
                None => {
                    return Err(
                        cerr::<Diag>(n, "a `vcf~` q that is not a number is not supported")
                            .code(Code::BadArgument),
                    )
                }
            },
        };
        // Under -fcompat=libpd / pdlang cell 0 is Pd's `c_q` (the creation q,
        // unclamped, d_osc.c:308-321); lower's PdVcf kernel derives qinv / ampcorrect from it.
        let v = if p.compat.rules().kernels() == Kernels::Pd {
            [q, 0.0, 0.0]
        } else {
            vcf_q_values(q)
        };
        let c = CellId::new(sim.cells.len() as u32);
        sim.cells.extend([v[0], v[1], v[2], q]);
        sim.vcf_cell.insert(n.index.untyped(), c);
        return Ok(true);
    }
    if q_biquad_target(p, n) {
        // Pd's sigbiquad_new calls sigbiquad_list on its creation args (missing: 0).
        let mut v = [0.0f32; 5];
        for (j, a) in n.args.iter().take(5).enumerate() {
            v[j] = match a.as_num() {
                Some(x) => c_float_literal(x),
                None => {
                    return Err(cerr::<Diag>(
                        n,
                        "a `biquad~` coefficient arg that is not a number is not supported",
                    )
                    .code(Code::BadArgument))
                }
            };
        }
        let c = CellId::new(sim.cells.len() as u32);
        sim.cells.extend(pd_biquad_list(v));
        sim.biquad_cell.insert(n.index.untyped(), c);
        return Ok(true);
    }
    Ok(false)
}

/// Cells 3: each queue-lowered `snapshot~`'s armed cell (refused beside an `env~`), each pd-mode `threshold~`'s
/// cells, each done-connected `tabplay~`'s fired cell; returns those nodes for their targets.
#[allow(clippy::type_complexity)]
fn bq_probe_cells<'q>(
    sim: &mut QSim<'q>,
) -> Result<(Vec<&'q Node>, Vec<&'q Node>, Vec<(usize, CellId)>), Diag> {
    let p = sim.p;
    // Rule C: each queue-lowered snapshot~'s armed cell (0 = __HV_SAMPLE_NULL, sSample_init),
    // appended after every earlier cell. A snapshot~ the queue does not lower keeps its refusal.
    let snap_nodes: Vec<&Node> = p.nodes.iter().filter(|n| q_snap_node(p, n)).collect();
    // (A `vsnapshot~` queues nothing, so no order against an `env~` is in question.) Only hvcc mode refuses: a pd-mode
    // `snapshot~` has no armed store (a message loads its value cell and outputs in the same body, Pd's
    // `d_ctl.c:480-483`), and `env~`'s output is a zero-delay clock (`d_ctl.c:687`) the pd-mode queue already orders
    // among the clocks due, so nothing joint remains to model.
    if let Some(n) = snap_nodes
        .iter()
        .find(|n| n.name == "snapshot~" && p.compat.rules().class_model() == ClassModel::Hvcc)
    {
        if p.nodes
            .iter()
            .any(|n| n.kind == NodeKind::Object && n.name == "env~")
        {
            return Err(cerr(n, QUEUE_SNAP_ENV_REFUSAL));
        }
    }
    for n in &snap_nodes {
        let c = CellId::new(sim.cells.len() as u32);
        if q_vsnap_class(p, n) {
            // The stage, the held block and the publish time start at zero: a bang before the first publish reads 0
            // (Pd's `x_gotone` is 0 until a tick has run).
            sim.cells.extend(std::iter::repeat_n(
                0.0,
                crate::control::VSNAP_CELLS as usize,
            ));
        } else if q_print_class(p, n) {
            // The count (0: unarmed), the stage and the text the kernel posts from; a `print~` with no signal posts
            // the zero stage.
            let label = q_print_label(n).map_err(|why| cerr::<Diag>(n, why.text()))?;
            sim.cells.extend(std::iter::repeat_n(
                0.0,
                crate::control::print_cells(label.len()).index(),
            ));
        } else {
            sim.cells.push(0.0);
        }
        sim.snap_cell.insert(n.index.untyped(), c);
    }
    // Each pd-mode threshold~'s eight cells (threshold_tilde_new, d_ctl.c:759-775:
    // state low, no dead time, `set` of the creation args with lo clamped to hi), appended after every earlier cell.
    let thr_nodes: Vec<&Node> = p.nodes.iter().filter(|n| q_thr_source(p, n)).collect();
    for n in &thr_nodes {
        let a = crate::control::params::pd_thr_args(n)?;
        let c = CellId::new(sim.cells.len() as u32);
        sim.cells
            .extend([0.0, a[0], a[2], a[1], a[3], 0.0, 0.0, 0.0]);
        debug_assert_eq!(sim.cells.len() as u32 - c.get(), crate::control::THR_CELLS);
        sim.thr_cell.insert(n.index.untyped(), c);
    }
    // Each queue-driven `tabplay~` with a connected done outlet gets one fired
    // cell (0: no clock set), appended after every earlier cell.
    let tabpd_nodes: Vec<(usize, CellId)> = p
        .nodes
        .iter()
        .filter(|n| q_tabplay_done(p, n))
        .map(|n| {
            let c = CellId::new(sim.cells.len() as u32);
            sim.cells.push(0.0);
            (n.index.untyped(), c)
        })
        .collect();
    Ok((snap_nodes, thr_nodes, tabpd_nodes))
}

/// Target 0: the init target, every loadbang's bang in init order.
fn bq_init_target(sim: &mut QSim, inits: &[NodeId]) -> Result<(), Diag> {
    let mut body = Vec::new();
    // A list of constants sent to a table's name here is folded into the table.
    sim.init_gen = true;
    for i in inits {
        sim.emit(
            (*i).untyped(),
            OutletIdx::new(0),
            &[QAtom::Bang],
            &mut body,
            0,
        )?;
    }
    sim.init_gen = false;
    sim.targets[0].body = body;
    sim.targets[0].nlocals = sim.nloc;
    Ok(())
}

/// One atom of a host arm's message: a payload word read as a float or as a symbol id, or a constant.
enum HostAtom {
    /// Payload word `j` as a float.
    F(u32),
    /// Payload word `j` as a run-time symbol id ([`QAtom::Id`]).
    Id(u32),
    /// A constant selector.
    Sym(String),
    Bang,
}

/// The most arms of a host target's `flat` arms ([`bq_host_targets`]) one chain nests: past it they are a sequence of
/// chains, so the dispatch nests no deeper than its other arms and this many.
const HOST_ARM_GROUP: usize = 16;

/// An optional arm of a host target ([`bq_host_targets`]).
enum HostOpt {
    /// The bang.
    Bang,
    /// A constant selector, then the kinds of the payload words after it (1 a float, 2 a symbol id).
    Sel(String, Vec<u32>),
    /// A message of these kinds from payload word 0 (0 a bang element, hvcc mode only; 1 a float; 2 a symbol id).
    List(Vec<u32>),
}

/// Every sequence of `len` kinds drawn from `of`, in lexicographic order of `of`'s positions.
fn host_kind_seqs(len: usize, of: &[u32]) -> Vec<Vec<u32>> {
    let mut seqs = vec![Vec::new()];
    for _ in 0..len {
        seqs = seqs
            .into_iter()
            .flat_map(|s| {
                of.iter().map(move |k| {
                    let mut t = s.clone();
                    t.push(*k);
                    t
                })
            })
            .collect();
    }
    seqs
}

/// hvcc mode: are the first-hop boxes of the receives `rs` all `[print]`s? Only such a receiver gets the typed-element
/// arms: each is one print. Into any other box an arm compiles the box's continuation once more per element list
/// (a `route` or a message box into a `trigger`, ...): on the 54 gated OWL patches the summed hvcc-mode thumbv7em `.text`
/// grew by 47.6% with arms for every receiver whose boxes take a run-time symbol, and by 21.4% with them for
/// `[print]`, `route` / `select` and message-box receivers (docs/OWL-PROFILING.md section 26, "H3b").
fn bq_hv_reads_whole(sim: &QSim, rs: &[usize]) -> bool {
    rs.iter().all(|r| {
        sim.out.get(&(*r, OutletIdx::new(0))).is_none_or(|v| {
            v.iter().all(|(d, i)| {
                *i == InletIdx::new(0)
                    && sim
                        .p
                        .node(NodeId::from_untyped(*d))
                        .is_some_and(|n| n.name == "print")
            })
        })
    })
}

/// hvcc mode's host symbols (docs/DESIGN-host-abi.md section 5): every symbol atom of the patch's message boxes is
/// given an id in the plan's table, so `pdlang_send` finds it; any other string is refused until the run-time pool
/// (DESIGN-symbols.md S6).
fn bq_hv_host_syms(sim: &mut QSim, user: &Patch) {
    for n in &user.nodes {
        if n.kind != NodeKind::Placeholder || n.name != "msg" {
            continue;
        }
        // the box's raw tokens: a number, a `$` argument and an escaped `,` / `;` name no symbol
        for t in &n.body {
            if t.parse::<f64>().is_err() && !t.contains(['$', '\\', ',', ';']) {
                sim.syms.intern(t);
            }
        }
    }
}

/// One arm of a host target: the message of `atoms` sent into every receive `rs` of the name, its `Let`s of the
/// payload words first.
fn bq_host_arm(sim: &mut QSim, rs: &[usize], atoms: &[HostAtom]) -> Result<Vec<QStmt>, Diag> {
    let mut arm = Vec::new();
    let mut msg = Vec::new();
    for a in atoms {
        msg.push(match a {
            HostAtom::F(j) | HostAtom::Id(j) => {
                let l = sim.nloc;
                sim.nloc += 1;
                arm.push(QStmt::Let(l, QE::Pay(*j)));
                if matches!(a, HostAtom::F(_)) {
                    QAtom::F(QV::L(l))
                } else {
                    QAtom::Id(QV::L(l))
                }
            }
            HostAtom::Sym(s) => QAtom::Sym(s.clone()),
            HostAtom::Bang => QAtom::Bang,
        });
    }
    for r in rs {
        sim.emit(*r, OutletIdx::new(0), &msg, &mut arm, 0)?;
    }
    Ok(arm)
}

/// The selectors a pd-mode host receiver gets an arm for (docs/DESIGN-host-abi.md section 2): each symbol case of a
/// `route` its receives feed (`route_anything` matches the message's selector), in the boxes' order, once each; the
/// message kinds Pd dispatches by name (`bang`, `float`, `symbol`, `list`, `pointer`) are not selectors here.
fn bq_host_selectors(sim: &QSim, user: &Patch, rs: &[usize]) -> Vec<String> {
    let mut sels: Vec<String> = Vec::new();
    for r in rs {
        for (d, inlet) in sim
            .out
            .get(&(*r, OutletIdx::new(0)))
            .cloned()
            .unwrap_or_default()
        {
            let u = sim.origin.get(&d).map(|o| o.0).unwrap_or(d);
            let Some(n) = user
                .node(NodeId::from_untyped(u))
                .filter(|n| n.name == "route" && inlet == InletIdx::new(0))
            else {
                continue;
            };
            for a in &n.args {
                if let Arg::Sym(s) = a {
                    let kind =
                        matches!(s.as_str(), "bang" | "float" | "symbol" | "list" | "pointer");
                    if !kind && !sels.contains(s) {
                        sels.push(s.clone());
                    }
                }
            }
        }
    }
    sels
}

/// Past `--max-host-atoms` 4, the symbol-led arms of one header ([`bq_host_targets`]): the header, whether any of
/// them holds a symbol after its first atom, and each arm with atom 0's symbol id.
type WideSelGroup = (u32, bool, Vec<(u32, Vec<QStmt>)>);

/// What every host receiver's target is built with ([`bq_host_targets`]).
struct HostCfg {
    /// The pd modes at `--host-atoms=all`: Pd's other host messages.
    pd: bool,
    /// hvcc mode at `--host-atoms=all`: the typed element lists.
    hv: bool,
    /// `--max-host-atoms=N`.
    na: u32,
    /// Past 4 atoms: a symbol-led message's header holds no id.
    wide: bool,
    /// The most atoms of a message with a symbol after its first atom, and of a typed element list.
    mixed: usize,
    /// `-fhost-gui`: a receiver's bang arm that does not build is left out ([`bq_host_count_arms`]).
    gui: bool,
}

/// One host receiver ([`bq_host_target`]): its name and the receives of the name in the bus order.
struct HostRecv<'a> {
    name: &'a str,
    rs: Vec<usize>,
}

/// One host receiver's arms as they are built ([`bq_host_target`]).
#[derive(Default)]
struct HostArms {
    /// The arms of the header chain ([`bq_host_chain`]), in the order they are tested.
    arms: Vec<(u32, Vec<QStmt>)>,
    /// The arms of a message holding a symbol after a float or after a selector's float, or (hvcc mode) a typed
    /// element list: tested one after another after the chain, so a receiver with many of them does not nest its
    /// dispatch as deep.
    flat: Vec<(u32, Vec<QStmt>)>,
    /// Past 4 atoms (`wide`): the symbol-led arms by header ([`bq_host_wide_arms`]).
    wsel: Vec<WideSelGroup>,
}

/// An optional arm that built ([`bq_host_opt_arm`]).
enum HostOptArm {
    /// The arm of this header.
    Arm(u32, Vec<QStmt>),
    /// Past 4 atoms, a selector's arm: its header, atom 0's symbol id and the arm.
    Wide(u32, u32, Vec<QStmt>),
}

/// Targets 1: one HOST target per host receiver. `kinds` (the pd modes at `--host-atoms=all` only): each receiver also takes a bang, a
/// `symbol S` and its selectors where they compile ([`build_queue_with`] builds without them if the plan then fails).
fn bq_host_targets(
    sim: &mut QSim,
    user: &Patch,
    host_names: &[String],
    host_events: &HashSet<String>,
    kinds: bool,
) -> Result<(), Diag> {
    // One HOST target per host receiver (docs/DESIGN-host-abi.md section 2): the message goes out of every receiver
    // of the name, in the bus order (as an in-patch `s`), at the message's own ts (Heavy_NAME.cpp
    // scheduleMessageForReceiver). The body reads the message header (payload word `QTarget::host_hdr_word`)
    // and branches on it to one arm per message the receiver takes: 1 float first (the common message), then lists
    // of 2..=N floats, then a bang for an `@hv_event` receiver (hv_sendBangToReceiver).
    // Each arm is the message sent into the receives, so a list reaches each first-hop box as that class's own list
    // method (the queue's per-class model, `QSim::emit`); a continuation two arms share is outlined by the
    // shared-body pass like any other.
    //
    // The pd modes at `--host-atoms=all` (`kinds`) add Pd's other host messages, each as `[r NAME]` passes it on (`receive_bang`,
    // `receive_symbol`, `receive_anything`, src/x_connective.c): a bang for every receiver, `symbol S` (atom 1 a
    // run-time symbol id), and each selector of `bq_host_selectors` alone and with 1..=N-1 floats. Such
    // an arm is built only when it compiles: it is tried on a copy of the sim and left out when it fails (a box that
    // cannot take a run-time symbol, `QUEUE_SYMID_REFUSAL`), so the receiver does not take that message and
    // `pdlang_send` answers 0 for it; no arm of these refuses the plan. A symbol after the first atom (a list led by
    // a float, a selector's arguments) is a run-time symbol id in its own payload word, as `symbol S`'s is.
    //
    // hvcc mode at `--host-atoms=all` has no selector: a message is its element list (HvMessage), so a receiver
    // gets a bang arm and, where its first-hop boxes take a run-time symbol, one arm per typed element list (a bang,
    // a float or a symbol per element), each built only when it compiles, as above.
    //
    // `--max-host-atoms=N` (`na`, docs/DESIGN-host-abi.md section 3) sets the float lists (1..=N) and a selector's
    // floats (0..N-1); a message with a symbol after its first atom, and hvcc mode's typed element lists, stay at
    // most min(N, HOST_MAX_FLOATS) atoms (their arms grow as 2^n and 3^n). Past 4 (`wide`) a symbol-led message's
    // header holds no id: the arms sharing a header are one arm of it, an `If` chain on payload word 0, atom 0's id
    // (`QTarget::host_sels`).
    let na = super::host_opts().max_atoms;
    let cfg = HostCfg {
        pd: kinds && sim.p.compat.rules().host_rules() == HostRules::Pd,
        hv: kinds && sim.p.compat.rules().host_rules() == HostRules::Hvcc,
        na,
        wide: na > HOST_MAX_FLOATS,
        mixed: na.min(HOST_MAX_FLOATS) as usize,
        gui: !super::host::displayed_gui_nodes().is_empty(),
    };
    for name in host_names {
        bq_host_target(sim, user, &cfg, name, host_events.contains(name))?;
    }
    Ok(())
}

/// One host receiver's HOST target ([`bq_host_targets`]): its arms per count, then its optional arms, then past 4
/// atoms its selector groups, dispatched on the header ([`bq_host_chain`]). `bang`: an `@hv_event` receiver.
fn bq_host_target(
    sim: &mut QSim,
    user: &Patch,
    cfg: &HostCfg,
    name: &str,
    bang: bool,
) -> Result<(), Diag> {
    // the receiver's budget charge (`QSim::targets_full`): one slot per count it takes
    if sim.targets_used() + cfg.na as usize + usize::from(bang) > MAX_QUEUE_TARGETS {
        return Err(diag!(
            "control: host receiver `{}`: {}",
            name,
            QUEUE_TARGETS_REFUSAL
        )
        .id("QUEUE_TARGETS_REFUSAL"));
    }
    let recv = HostRecv {
        name,
        rs: sim.bus.get(name).cloned().unwrap_or_default(),
    };
    let h = hv_hash_str(recv.name);
    sim.nloc = 0;
    let hdr = sim.nloc;
    sim.nloc += 1;
    let mut ha = HostArms::default();
    let bang = bang && !bq_feeds_region_flag(sim, &recv.rs);
    let bang = bq_host_count_arms(sim, cfg, &recv.rs, bang, &mut ha.arms)?;
    if cfg.pd || cfg.hv {
        for o in bq_host_opts(sim, user, cfg, &recv.rs, bang) {
            bq_host_opt_arm(sim, cfg, &recv, o, &mut ha);
        }
    }
    let host_sels = bq_host_wide_arms(sim, &mut ha);
    let host_hdrs: Vec<u32> = ha.arms.iter().chain(&ha.flat).map(|(k, _)| *k).collect();
    let chain = bq_host_chain(hdr, ha.arms, ha.flat);
    // the header after the N atom words (`QTarget::host_hdr_word`)
    let mut body = vec![QStmt::Let(hdr, QE::Pay(cfg.na))];
    body.extend(chain);
    sim.targets.push(QTarget {
        delay: None,
        host: Some(h),
        shape: vec![QShape::F; cfg.na as usize],
        npay: cfg.na,
        host_bang: bang,
        host_hdrs,
        host_sels,
        nlocals: sim.nloc,
        body,
        env: None,
        ..QTarget::default()
    });
    Ok(())
}

/// A host receiver's arm per count ([`bq_host_target`]): 1 float, then lists of 2..=N floats, then the bang of an
/// `@hv_event` receiver (`bang`). Returns whether the receiver takes the bang: with `-fhost-gui` a bang arm that does
/// not build is left out, as an optional arm is (`pdlang_send` answers 0 for the bang), so a display patch whose
/// receives feed boxes that refuse a bang still builds; without the flag it refuses the plan.
fn bq_host_count_arms(
    sim: &mut QSim,
    cfg: &HostCfg,
    rs: &[usize],
    mut bang: bool,
    arms: &mut Vec<(u32, Vec<QStmt>)>,
) -> Result<bool, Diag> {
    let mut counts: Vec<u32> = (1..=cfg.na).collect();
    if bang {
        counts.push(0);
    }
    for k in counts {
        let atoms: Vec<HostAtom> = if k == 0 {
            vec![HostAtom::Bang]
        } else {
            (0..k).map(HostAtom::F).collect()
        };
        if k == 0 && cfg.gui {
            let saved = HostSave::new(sim);
            match bq_host_arm(sim, rs, &atoms) {
                Ok(a) => arms.push((QTarget::host_header(k), a)),
                Err(_) => {
                    saved.restore(sim);
                    bang = false;
                }
            }
            continue;
        }
        arms.push((QTarget::host_header(k), bq_host_arm(sim, rs, &atoms)?));
    }
    Ok(bang)
}

/// The optional arms a host receiver is tried with ([`bq_host_opt_arm`]), in the order they are built: the bang
/// where it takes none, then the pd modes' ([`bq_host_pd_opts`]) or hvcc mode's typed element lists.
fn bq_host_opts(
    sim: &mut QSim,
    user: &Patch,
    cfg: &HostCfg,
    rs: &[usize],
    bang: bool,
) -> Vec<HostOpt> {
    let mut opt: Vec<HostOpt> = Vec::new();
    if !bang {
        opt.push(HostOpt::Bang);
    }
    // A symbol atom reaches the first-hop boxes as a run-time symbol: only boxes that lower one may take it
    // (the dispatcher's own first test, `QSim::send_inner`), so no copy is made for a receiver whose boxes
    // cannot.
    let takes_id = rs.iter().all(|r| {
        sim.out.get(&(*r, OutletIdx::new(0))).is_none_or(|v| {
            v.iter().all(|(d, i)| {
                sim.p
                    .node(NodeId::from_untyped(*d))
                    .is_some_and(|n| sim.takes_sym_id(n, *i))
            })
        })
    });
    if cfg.pd {
        bq_host_pd_opts(sim, user, cfg, rs, takes_id, &mut opt);
    } else if takes_id && bq_hv_reads_whole(sim, rs) {
        // hvcc mode: every typed element list of 1..=min(N, 4) elements that is not floats only or
        // the bang, as `cReceive` passes it on (docs/DESIGN-host-abi.md section 2), for a receiver whose
        // first-hop boxes all read the whole message. The symbols a host may send are the ones the patch's
        // message boxes name.
        bq_hv_host_syms(sim, user);
        for len in 1..=cfg.mixed {
            for kinds in host_kind_seqs(len, &[0, 1, 2]) {
                if kinds.iter().any(|k| *k != 1) && kinds != [0] {
                    opt.push(HostOpt::List(kinds));
                }
            }
        }
    }
    opt
}

/// The pd modes' optional arms of a host receiver ([`bq_host_opts`]): `symbol S` and each selector of
/// [`bq_host_selectors`] alone and with 1..=N-1 floats, then, where its first-hop boxes take a run-time symbol
/// (`takes_id`), the messages with a symbol after the first atom.
fn bq_host_pd_opts(
    sim: &QSim,
    user: &Patch,
    cfg: &HostCfg,
    rs: &[usize],
    takes_id: bool,
    opt: &mut Vec<HostOpt>,
) {
    if takes_id && cfg.na >= 2 {
        opt.push(HostOpt::Sel("symbol".to_string(), vec![2]));
    }
    let sels = bq_host_selectors(sim, user, rs);
    for s in &sels {
        for k in 0..cfg.na {
            opt.push(HostOpt::Sel(s.clone(), vec![1; k as usize]));
        }
    }
    if !takes_id {
        return;
    }
    // A symbol after the first atom: a list led by a float (`1 x 2`), and a selector's arguments
    // (`foo 1 bar`); its id travels in its own payload word.
    for len in 2..=cfg.mixed {
        for rest in host_kind_seqs(len - 1, &[1, 2]) {
            if rest.contains(&2) {
                opt.push(HostOpt::List(std::iter::once(1).chain(rest).collect()));
            }
        }
    }
    for s in &sels {
        for k in 1..cfg.mixed {
            for rest in host_kind_seqs(k, &[1, 2]) {
                if rest.contains(&2) {
                    opt.push(HostOpt::Sel(s.clone(), rest));
                }
            }
        }
    }
}

/// One optional arm of a host receiver ([`bq_host_opts`]), tried on a copy of the sim: filed in `ha` when it builds
/// (a message with a symbol after its first atom among the `flat` arms, past 4 atoms a selector's arm in its
/// header's group), left out with the sim restored when it fails.
fn bq_host_opt_arm(sim: &mut QSim, cfg: &HostCfg, recv: &HostRecv, o: HostOpt, ha: &mut HostArms) {
    let saved = HostSave::new(sim);
    let late = match &o {
        HostOpt::Bang => false,
        HostOpt::Sel(s, rest) => s != "symbol" && rest.contains(&2),
        HostOpt::List(_) => true,
    };
    let r = match o {
        HostOpt::List(kinds) => bq_host_list_arm(sim, &recv.rs, &kinds),
        HostOpt::Bang => bq_host_bang_arm(sim, recv),
        HostOpt::Sel(s, rest) => bq_host_sel_arm(sim, cfg, &recv.rs, s, &rest),
    };
    match r {
        Ok(HostOptArm::Wide(hk, id, a)) => match ha.wsel.iter_mut().find(|g| g.0 == hk) {
            Some(g) => {
                g.1 |= late;
                g.2.push((id, a));
            }
            None => ha.wsel.push((hk, late, vec![(id, a)])),
        },
        Ok(HostOptArm::Arm(k, a)) if late => ha.flat.push((k, a)),
        Ok(HostOptArm::Arm(k, a)) => ha.arms.push((k, a)),
        Err(_) => saved.restore(sim),
    }
}

/// The sim before an arm that is left out when it fails ([`bq_host_opt_arm`], `-fhost-gui`'s bang): a copy of every
/// field but those the arm only appends to or never writes ([`QSim::arm_save`]). A copy of the whole sim per arm
/// would make the build quadratic in the host receivers (hvcc mode tries about 115 arms per receiver). A unit test
/// may take the whole copy instead ([`HOST_ARM_WHOLE_TEST`]) to check both give the same plan.
enum HostSave<'a> {
    Arm(super::qsim::ArmSave<'a>),
    #[cfg(test)]
    Whole(Box<QSim<'a>>),
}

impl<'a> HostSave<'a> {
    fn new(sim: &mut QSim<'a>) -> Self {
        #[cfg(test)]
        if HOST_ARM_WHOLE_TEST.load(std::sync::atomic::Ordering::SeqCst) {
            return HostSave::Whole(Box::new(sim.clone()));
        }
        HostSave::Arm(sim.arm_save())
    }

    fn restore(self, sim: &mut QSim<'a>) {
        match self {
            HostSave::Arm(s) => sim.arm_restore(s),
            #[cfg(test)]
            HostSave::Whole(s) => *sim = *s,
        }
    }
}

/// A message of these kinds from payload word 0 ([`HostOpt::List`]).
fn bq_host_list_arm(sim: &mut QSim, rs: &[usize], kinds: &[u32]) -> Result<HostOptArm, Diag> {
    let atoms: Vec<HostAtom> = kinds
        .iter()
        .zip(0u32..)
        .map(|(k, j)| match k {
            0 => HostAtom::Bang,
            1 => HostAtom::F(j),
            _ => HostAtom::Id(j),
        })
        .collect();
    bq_host_arm(sim, rs, &atoms).map(|a| HostOptArm::Arm(QTarget::host_sym_header(kinds, 0), a))
}

/// The first body word of the `block~` box a region `switch~` becomes (the codegen's `lower_switches`); the second is
/// the node of its hidden flag, the `sig~` its float sources set ([`region_switch_flag`]).
pub const REGION_SWITCH_MARK: &str = "@switch~";

/// The flag node of a `block~` box that a reblocking `switch~` became (the hidden `sig~` the switch~'s floats set: a
/// region runs only on a due tick on which it is non-zero, a canvas below one tick's exits are gated by it); `None`
/// for every other box.
pub fn region_switch_flag(b: &Node) -> Option<usize> {
    match b.body.as_slice() {
        [m, f] if m == REGION_SWITCH_MARK => f.parse().ok(),
        _ => None,
    }
}

/// Whether a receiver of `rs` drives the flag of a reblocking `switch~` (a region, or a canvas below one tick). Its
/// bang is refused at the call (`pdlang_send` answers 0): Pd runs the switched canvas once at a bang (`block_bang`,
/// src/d_ugen.c:276-296 at f009fd8d), off the tick grid (below one tick, off the grid of the canvas's runs), which
/// neither models; on the flag a bang would run nothing.
fn bq_feeds_region_flag(sim: &QSim, rs: &[usize]) -> bool {
    let flags: Vec<usize> = sim.p.nodes.iter().filter_map(region_switch_flag).collect();
    sim.p
        .edges
        .iter()
        .any(|e| rs.contains(&e.src_node.untyped()) && flags.contains(&e.dst_node.untyped()))
}

/// The bang of a receiver that has no `@hv_event` bang ([`HostOpt::Bang`]); none for a receiver that drives a region
/// `switch~` ([`bq_feeds_region_flag`]).
fn bq_host_bang_arm(sim: &mut QSim, recv: &HostRecv) -> Result<HostOptArm, Diag> {
    if bq_feeds_region_flag(sim, &recv.rs) {
        return Err("a bang into a region `switch~`".into());
    }
    let r = bq_host_arm(sim, &recv.rs, &[HostAtom::Bang]);
    #[cfg(test)]
    let r = r.and_then(|a| {
        let fail = HOST_BANG_FAIL_TEST.with(|c| c.borrow().as_deref() == Some(recv.name));
        if fail {
            Err("a test fault".into())
        } else {
            Ok(a)
        }
    });
    r.map(|a| HostOptArm::Arm(QTarget::host_header(0), a))
}

/// A constant selector `s`, then payload words of the kinds `rest` ([`HostOpt::Sel`]). Its id is interned first;
/// below 4 atoms it is in the header, and an id at or past `HOST_SEL_ID_MAX` fails the arm.
fn bq_host_sel_arm(
    sim: &mut QSim,
    cfg: &HostCfg,
    rs: &[usize],
    s: String,
    rest: &[u32],
) -> Result<HostOptArm, Diag> {
    let id = sim.syms.intern(&s);
    let kinds: Vec<u32> = std::iter::once(2).chain(rest.iter().copied()).collect();
    let mut atoms = vec![HostAtom::Sym(s)];
    atoms.extend(rest.iter().zip(1u32..).map(|(k, j)| {
        if *k == 2 {
            HostAtom::Id(j)
        } else {
            HostAtom::F(j)
        }
    }));
    if cfg.wide {
        // the id in word 0, the arm in its header's group ([`bq_host_wide_arms`])
        bq_host_arm(sim, rs, &atoms)
            .map(|a| HostOptArm::Wide(QTarget::host_sym_header(&kinds, 0), id, a))
    } else if id >= HOST_SEL_ID_MAX {
        Err(Diag::from(""))
    } else {
        bq_host_arm(sim, rs, &atoms)
            .map(|a| HostOptArm::Arm(QTarget::host_sym_header(&kinds, id), a))
    }
}

/// Past 4 atoms: each header's symbol-led arms as one arm of it, an `If` chain on atom 0's id (word 0), the
/// last arm its final `else` (`QTarget::host_arm_sel`); with a symbol after the first atom in any of them, the
/// group is tested after the chain as `flat` arms are. Returns the target's `host_sels`.
fn bq_host_wide_arms(sim: &mut QSim, ha: &mut HostArms) -> Vec<(u32, u32)> {
    let mut host_sels: Vec<(u32, u32)> = Vec::new();
    if ha.wsel.is_empty() {
        return host_sels;
    }
    let w0 = sim.nloc;
    sim.nloc += 1;
    for (hk, late, mut grp) in std::mem::take(&mut ha.wsel) {
        host_sels.extend(grp.iter().map(|(id, _)| (hk, *id)));
        let (_, mut c) = grp.pop().expect("a group's arm");
        while let Some((id, a)) = grp.pop() {
            c = vec![QStmt::If(
                QCond::BitsEq(QV::L(w0), (id as f32).to_bits()),
                a,
                c,
            )];
        }
        let mut a = vec![QStmt::Let(w0, QE::Pay(0))];
        a.extend(c);
        if late {
            ha.flat.push((hk, a));
        } else {
            ha.arms.push((hk, a));
        }
    }
    host_sels
}

/// The arms as an `If` chain on the header's bits (local `hdr`); the last arm is the chain's final `else` (the send
/// queues only a message the target takes, `QTarget::host_takes_hdr`). With `flat` arms the last chain arm is
/// tested too, and its `else` is the `flat` arms in groups ([`bq_host_flat_tail`], `QTarget::host_arm_hdr`).
fn bq_host_chain(
    hdr: u32,
    mut arms: Vec<(u32, Vec<QStmt>)>,
    flat: Vec<(u32, Vec<QStmt>)>,
) -> Vec<QStmt> {
    let mut chain = match arms.pop() {
        Some((k, a)) if !flat.is_empty() => {
            vec![QStmt::If(
                QCond::BitsEq(QV::L(hdr), k),
                a,
                bq_host_flat_tail(hdr, flat),
            )]
        }
        Some((_, a)) => a,
        None => Vec::new(),
    };
    while let Some((k, a)) = arms.pop() {
        chain = vec![QStmt::If(QCond::BitsEq(QV::L(hdr), k), a, chain)];
    }
    chain
}

/// The `flat` arms ([`bq_host_chain`]) in groups of HOST_ARM_GROUP arms, each its own chain run one after another:
/// with one group its last arm is the final `else`; with more, every group's last arm is tested with an empty `else`
/// (the statements after a group run whichever arm it took).
fn bq_host_flat_tail(hdr: u32, flat: Vec<(u32, Vec<QStmt>)>) -> Vec<QStmt> {
    let ng = flat.len().div_ceil(HOST_ARM_GROUP);
    let mut tail = Vec::new();
    let mut it = flat.into_iter();
    for _ in 0..ng {
        let mut grp: Vec<(u32, Vec<QStmt>)> = it.by_ref().take(HOST_ARM_GROUP).collect();
        let (kl, al) = grp.pop().expect("a group's arm");
        let mut c = if ng == 1 {
            al
        } else {
            vec![QStmt::If(QCond::BitsEq(QV::L(hdr), kl), al, Vec::new())]
        };
        while let Some((f, b)) = grp.pop() {
            c = vec![QStmt::If(QCond::BitsEq(QV::L(hdr), f), b, c)];
        }
        tail.extend(c);
    }
    tail
}

/// Targets 2: one target per `env~`, in hvcc's signal order; returns the plan's env~ entries.
fn bq_env_targets(sim: &mut QSim) -> Result<Vec<QEnv>, Diag> {
    let p = sim.p;
    // One target per `env~`: the scheduled float leaves
    // the env~'s outlet synchronously into every receiver (its `sEnv_<id>_sendMessage`), with the message's
    // own ts. Ordered as hvcc's signal functions, so equal-stamp messages queue in that order.
    let env_nodes: Vec<&Node> = p
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Object && n.name == "env~")
        .collect();
    let mut envs: Vec<QEnv> = Vec::new();
    if !env_nodes.is_empty() {
        for node in snapshot_signal_order(p, &env_nodes) {
            let n = p.node(NodeId::from_untyped(node)).expect("env~ node");
            // libpd / pdlang mode take Pd's window / period (env_tilde_new).
            let (window, period) = if p.compat.rules().clock().is_pd() {
                crate::control::params::pd_env_args(n)?
            } else {
                env_args(n)?
            };
            if sim.targets_full() {
                return Err(targets_refusal(Some(n)));
            }
            sim.nloc = 0;
            let mut body = Vec::new();
            let l = sim.nloc;
            sim.nloc += 1;
            body.push(QStmt::Let(l, QE::Pay(0)));
            sim.emit(node, OutletIdx::new(0), &[QAtom::F(QV::L(l))], &mut body, 0)?;
            let t = sim.targets.len() as u32;
            sim.targets.push(QTarget {
                shape: vec![QShape::F],
                npay: 1,
                nlocals: sim.nloc,
                body,
                env: Some(envs.len() as u32),
                ..QTarget::default()
            });
            let block = crate::control::line_block(p, node)
                .filter(|b| b.n < 64)
                .map_or(64, |b| b.n);
            envs.push(QEnv {
                node,
                window,
                period,
                target: t,
                block,
            });
        }
    }
    Ok(envs)
}

/// Targets 3: one target per queue-lowered `snapshot~`, in hvcc's signal order; returns the plan's snapshot~ entries.
fn bq_snap_targets(sim: &mut QSim, snap_nodes: &[&Node]) -> Result<Vec<QSnap>, Diag> {
    let p = sim.p;
    // Rule C: one target per queue-lowered snapshot~ (its float leaves the outlet into
    // every receiver), in hvcc's signal order (snapshot_signal_order; equal-stamp FIFO). Nested patches: the
    // order across sub-graphs is checked by lower (HvGraphs) or refused there.
    let mut snaps: Vec<QSnap> = Vec::new();
    for node in snapshot_signal_order(p, snap_nodes) {
        if sim.targets_full() {
            return Err(targets_refusal(p.node(NodeId::from_untyped(node))));
        }
        sim.nloc = 0;
        let mut body = Vec::new();
        // A `vsnapshot~` queues nothing (its bang outputs at once, `pd_vsnap_msg`), so its target is never run and
        // holds no body: a body would be a source of messages for the pending-message bounds.
        // A `print~` queues nothing either: it posts from the signal side.
        if let Some(n) = p
            .node(NodeId::from_untyped(node))
            .filter(|n| q_vsnap_class(p, n))
        {
            if p.nodes.iter().any(|m| pd_dsp_sender(p, m)) {
                return Err(cerr(n, VSNAP_DSP_REFUSAL));
            }
        } else if let Some(n) = p
            .node(NodeId::from_untyped(node))
            .filter(|n| q_print_class(p, n))
        {
            if p.nodes.iter().any(|m| pd_dsp_sender(p, m)) {
                return Err(cerr(n, PRINT_DSP_REFUSAL));
            }
        } else {
            let l = sim.nloc;
            sim.nloc += 1;
            body.push(QStmt::Let(l, QE::Pay(0)));
            sim.emit(node, OutletIdx::new(0), &[QAtom::F(QV::L(l))], &mut body, 0)?;
        }
        let t = sim.targets.len() as u32;
        sim.targets.push(QTarget {
            shape: vec![QShape::F],
            npay: 1,
            nlocals: sim.nloc,
            body,
            ..QTarget::default()
        });
        let cell = *sim.snap_cell.get(&node).expect("snapshot~ cell");
        snaps.push(QSnap {
            node,
            cell,
            target: t,
            vsnap: p
                .node(NodeId::from_untyped(node))
                .is_some_and(|n| q_vsnap_class(p, n)),
            print: match p
                .node(NodeId::from_untyped(node))
                .filter(|n| q_print_class(p, n))
            {
                Some(n) => Some(q_print_label(n).map_err(|why| cerr::<Diag>(n, why.text()))?),
                None => None,
            },
        });
    }
    Ok(snaps)
}

/// Targets 4: one target per pd-mode `threshold~` (its clock's tick), in hvcc's signal order (`sim.thr_plan`).
fn bq_thr_targets(sim: &mut QSim, thr_nodes: &[&Node]) -> Result<(), Diag> {
    let p = sim.p;
    // One target per pd-mode threshold~, its clock's `threshold_tilde_tick`
    // (d_ctl.c:797-802): the state read when it runs, a bang out of outlet 0 (high) or outlet 1 (low).
    let mut thrs: Vec<crate::control::QThr> = Vec::new();
    for node in snapshot_signal_order(p, thr_nodes) {
        if sim.targets_full() {
            return Err(targets_refusal(p.node(NodeId::from_untyped(node))));
        }
        let cell = *sim.thr_cell.get(&node).expect("threshold~ cell");
        sim.nloc = 0;
        let mut body = Vec::new();
        let l = sim.nloc;
        sim.nloc += 1;
        body.push(QStmt::Let(
            l,
            QE::Load(CellId::new(cell.get() + crate::control::THR_STATE)),
        ));
        let (mut hi, mut lo) = (Vec::new(), Vec::new());
        sim.emit(node, OutletIdx::new(0), &[QAtom::Bang], &mut hi, 0)?;
        sim.emit(node, OutletIdx::new(1), &[QAtom::Bang], &mut lo, 0)?;
        body.push(QStmt::If(QCond::NonZero(QV::L(l)), hi, lo));
        let t = sim.targets.len() as u32;
        sim.targets.push(QTarget {
            shape: vec![QShape::B],
            npay: 0,
            nlocals: sim.nloc,
            body,
            ..QTarget::default()
        });
        thrs.push(crate::control::QThr {
            node,
            cell,
            target: t,
        });
    }
    sim.thr_plan = thrs;
    Ok(())
}

/// Targets 5: one target per done-connected `tabplay~` (its clock's tick, `sim.tabpd_plan`).
fn bq_tabpd_targets(sim: &mut QSim, tabpd_nodes: &[(usize, CellId)]) -> Result<(), Diag> {
    // One target per done-connected `tabplay~`, its clock's
    // `tabplay_tilde_tick` (d_array.c): a bang out of outlet 1.
    let mut tabpd: Vec<crate::control::QTabDone> = Vec::new();
    for &(node, cell) in tabpd_nodes {
        if sim.targets_full() {
            return Err(targets_refusal(sim.p.node(NodeId::from_untyped(node))));
        }
        sim.nloc = 0;
        let mut body = Vec::new();
        sim.emit(node, OutletIdx::new(1), &[QAtom::Bang], &mut body, 0)?;
        let t = sim.targets.len() as u32;
        sim.targets.push(QTarget {
            shape: vec![QShape::B],
            npay: 0,
            nlocals: sim.nloc,
            body,
            ..QTarget::default()
        });
        tabpd.push(crate::control::QTabDone {
            node,
            cell,
            target: t,
        });
    }
    sim.tabpd_plan = tabpd;
    Ok(())
}

/// Targets 6: one target per connected libpd / pdlang-mode `bang~` (its clock's `bang_tilde_tick`, `sim.bangs_plan`).
fn bq_bang_targets(sim: &mut QSim) -> Result<(), Diag> {
    let p = sim.p;
    // `bang_tilde_tick` (d_misc.c:109-112) is `outlet_bang(x_obj.ob_outlet)`: a bang out of outlet 0. The class has
    // no inlet that takes a message (its one inlet is the signal inlet), so a connection into it is refused.
    let mut bangs: Vec<crate::control::QBang> = Vec::new();
    for node in p.nodes.iter().filter(|n| q_bang_node(p, n)) {
        if p.edges.iter().any(|e| e.dst_node == node.index) {
            return Err(cerr(node, BANG_TILDE_INLET_REFUSAL));
        }
        if p.nodes.iter().any(|m| pd_dsp_sender(p, m)) {
            return Err(cerr(node, BANG_TILDE_DSP_REFUSAL));
        }
        if !p.edges.iter().any(|e| e.src_node == node.index) {
            continue;
        }
        if sim.targets_full() {
            return Err(targets_refusal(Some(node)));
        }
        sim.nloc = 0;
        let mut body = Vec::new();
        sim.emit(
            node.index.untyped(),
            OutletIdx::new(0),
            &[QAtom::Bang],
            &mut body,
            0,
        )?;
        let t = sim.targets.len() as u32;
        sim.targets.push(QTarget {
            shape: vec![QShape::B],
            npay: 0,
            nlocals: sim.nloc,
            body,
            ..QTarget::default()
        });
        bangs.push(crate::control::QBang {
            node: node.index.untyped(),
            target: t,
        });
    }
    sim.bangs_plan = bangs;
    Ok(())
}

/// libpd / pdlang mode: a `bang~` box (hvcc mode expands it to its abstraction before the queue sees it).
pub(crate) fn q_bang_node(p: &Patch, n: &Node) -> bool {
    p.compat.rules().class_model() == ClassModel::Pd
        && n.kind == NodeKind::Object
        && n.name == "bang~"
}

/// A box that sends to Pd's own receiver `pd` (`; pd dsp 0` in a message box, `[s pd]`), where a `dsp` message turns
/// the audio computation on and off. A box that can send `pd` nothing but `dsp N` with a number `N` whose integer part
/// is not 0 is none: `glob_dsp` (src/g_canvas.c:1530, `int newstate = atom_getfloat(argv)`) starts the computation only
/// when it is off, and a compiled patch's computation is on from its first block with nothing to turn it off, so such a
/// message changes nothing. That is a message box whose every `pd` part is such a message, or an `[s pd]` (the queue's
/// form of a message box's `; pd ...` part) fed only on its left inlet, only by message boxes that are exactly one.
fn pd_dsp_sender(p: &Patch, n: &Node) -> bool {
    let dsp_on = |m: &[String]| {
        matches!(m, [d, v] if d == "dsp"
            && atom_float(p.compat, v).is_some_and(|x| x.abs() >= 1.0 && x.abs() < 2147483648.0))
    };
    match n.kind {
        NodeKind::Placeholder => {
            n.name == "msg"
                && n.body
                    .split(|t| matches!(t.as_str(), ";" | "\\;"))
                    .skip(1)
                    .filter(|m| m.first().is_some_and(|t| t == "pd"))
                    .any(|m| !dsp_on(&m[1..]))
        }
        NodeKind::Object => {
            let ins: Vec<&Edge> = p.edges.iter().filter(|e| e.dst_node == n.index).collect();
            matches!(n.name.as_str(), "s" | "send")
                && matches!(n.args.first(), Some(Arg::Sym(s)) if s == "pd")
                && (ins.is_empty()
                    || ins.iter().any(|e| {
                        e.dst_inlet != InletIdx::new(0)
                            || !p.node(e.src_node).is_some_and(|m| {
                                m.kind == NodeKind::Placeholder
                                    && m.name == "msg"
                                    && dsp_on(&m.body)
                            })
                    }))
        }
    }
}

/// The refusal of a pd-mode `bang~` in a patch that sends to `pd`.
pub(crate) const BANG_TILDE_DSP_REFUSAL: &str = "`bang~` in a patch with a message to Pd's `pd` receiver (`; pd dsp 0` \
     stops the clock `bang~` sets every tick, `; pd dsp 1` starts it again) is not supported: pdlang handles no `dsp` message";

/// The refusal of a pd-mode `vsnapshot~` in a patch that sends to `pd`.
pub(crate) const VSNAP_DSP_REFUSAL: &str = "`vsnapshot~` in a patch with a message to Pd's `pd` receiver (`; pd dsp 0` \
     stops the block `vsnapshot~` copies every tick, and a bang then reads the last block that ran) is not supported: \
     pdlang handles no `dsp` message";

/// The refusal of a pd-mode `print~` in a patch that sends to `pd`.
pub(crate) const PRINT_DSP_REFUSAL: &str = "`print~` in a patch with a message to Pd's `pd` receiver (`; pd dsp 0` \
     stops the block `print~` posts every tick, and `; pd dsp 1` starts it again) is not supported: pdlang handles no \
     `dsp` message";

/// The refusal of a connection into a pd-mode `bang~`.
pub(crate) const BANG_TILDE_INLET_REFUSAL: &str =
    "a connection into `bang~`'s inlet is not supported \
     (its only inlet is a signal inlet that nothing in the patch can usefully feed)";

/// Targets 7: the body of every delay target the earlier targets reached (`sim.todo`, newest first).
fn bq_delay_bodies(sim: &mut QSim) -> Result<(), Diag> {
    let p = sim.p;
    while let Some(t) = sim.todo.pop() {
        sim.nloc = 0;
        let tg = sim.targets[t as usize].clone();
        let d = tg.delay.expect("delay target") as usize;
        let dnode = p
            .nodes
            .iter()
            .find(|n| sim.delay_of.get(&n.index.untyped()) == Some(&(d as u32)))
            .expect("delay node")
            .index;
        let mut body = Vec::new();
        let mut msg = Vec::new();
        let mut j = 0u32;
        for s in &tg.shape {
            match s {
                QShape::B => msg.push(QAtom::Bang),
                QShape::S(x) => msg.push(QAtom::Sym(x.clone())),
                QShape::F | QShape::I => {
                    let l = sim.nloc;
                    sim.nloc += 1;
                    body.push(QStmt::Let(l, QE::Pay(j)));
                    msg.push(if *s == QShape::I {
                        QAtom::Id(QV::L(l))
                    } else {
                        QAtom::F(QV::L(l))
                    });
                    j += 1;
                }
            }
        }
        sim.emit(dnode.untyped(), OutletIdx::new(0), &msg, &mut body, 0)?;
        sim.targets[t as usize].body = body;
        sim.targets[t as usize].nlocals = sim.nloc;
    }
    Ok(())
}

/// The descriptor type of a "receive in" entry: a plain receive the host may send to (pdlang's extension to hvcc's 0..=3).
const PARAM_RECV_IN: u32 = 4;

/// The descriptor type of a "send out" entry: a MIDI output send (`__hv_noteout`, ...) that calls the host output hook
/// (pdlang's extension to hvcc's 0..=3; hvcc's metadata lists none of them).
const PARAM_SEND_OUT: u32 = 5;

/// pdlang's own descriptor entries, appended after hvcc's (which keep their indices): first the "receive in" entries
/// (type 4), every host receiver that is no extern, the MIDI input names (`__hv_notein`, ...) among them, one per
/// name in byte order of the name (the MIDI names merged with the plain ones); then the "send out" entries (type 5),
/// one per MIDI output send name of the expanded patch (`s __hv_<x>out @hv_param`, a `noteout`'s or a user's), in
/// byte order of the name. A type-4 entry's hash is the one the reference machine's host events address its
/// receiver by, a type-5 entry's the one it labels its host send with; min / max / def are 0 and `raw` / `vtype` are empty.
fn bq_recv_in_params(c: &BqCtx, mut params: Vec<HostParam>) -> Vec<HostParam> {
    let own = |name: &str, ptype: u32| HostParam {
        name: name.to_string(),
        hash: hv_hash_str(name),
        ptype,
        min: 0.0,
        max: 0.0,
        def: 0.0,
        raw: String::new(),
        vtype: String::new(),
    };
    for nm in &c.host_names {
        if c.b.param_recv.iter().any(|(n, _)| n == nm) {
            continue;
        }
        params.push(own(nm, PARAM_RECV_IN));
    }
    // The MIDI output sends' names and the `--host-send` names a plain send uses, merged in byte order.
    let outs: std::collections::BTreeSet<&String> =
        c.b.host_send
            .keys()
            .filter_map(|i| c.b.send_name.get(i))
            .chain(c.b.named_send.keys())
            .collect();
    for nm in outs {
        params.push(own(nm, PARAM_SEND_OUT));
    }
    params
}

/// Phase 11: the plan from pass 0's sim and pass 1's shared bodies: the flush refusal, the delay bounds and slots,
/// the queue capacity and every cell list in node order.
fn bq_finish(
    patch: &Patch,
    c: &BqCtx,
    pass0: BqPass,
    shared: SharedPlan,
    params: Vec<HostParam>,
    plain_host: Vec<(usize, String)>,
) -> Result<QueuePlan, Diag> {
    let p = &c.g.p;
    let (mut sim, sig_cells, osc_cells, envs, snaps) = pass0;
    let mut targets = std::mem::take(&mut sim.targets);
    for (t, sb) in targets.iter_mut().zip(shared.sbodies) {
        if let Some((b, nl)) = sb {
            t.sbody = Some(b);
            t.snlocals = nl;
        }
    }
    let targets = targets;
    let mut delays = std::mem::take(&mut sim.delays);
    // A flushed message must not reach its own delay (HvControlDelay.c:37-41).
    for (di, dl) in delays.iter().enumerate() {
        if dl.flushed
            && targets
                .iter()
                .filter(|t| t.delay == Some(di as u32))
                .any(|t| touches_delay(&targets, &t.body, di as u32, 0))
        {
            let n = patch
                .node(NodeId::from_untyped(dl.origin))
                .expect("delay origin");
            let why = match patch.compat.rules().refusal_text() {
                RefusalText::Hvcc => QUEUE_FLUSH_REFUSAL,
                RefusalText::PdMode => QUEUE_FLUSH_REFUSAL_PD,
            };
            return Err(cerr::<Diag>(n, why).id("QUEUE_FLUSH_REFUSAL"));
        }
    }
    let ext = bq_ext_cells(patch, &sim, &sig_cells, &osc_cells, &snaps);
    let (sr_floor, capped) = bq_delay_bounds(
        patch,
        &sim,
        &targets,
        &mut delays,
        &ext,
        &params,
        &c.pd_pipe,
        c.cap,
    )?;
    // Each capped delay's "posted" flag (pd modes): a cell after every other, 0 at creation. hvcc mode's capped pool
    // drops silently and needs none.
    for d in capped {
        let class = patch
            .node(NodeId::from_untyped(delays[d].origin))
            .map(|n| n.name.clone())
            .unwrap_or_default();
        if patch.compat.rules().clock().is_pd() {
            delays[d].capped = Some((sim.cells.len() as u32, class));
            sim.cells.push(0.0);
        } else {
            delays[d].silent_cap = Some(class);
        }
    }
    let params = bq_recv_in_params(c, params);
    // `-fhost-gui`: the listed boxes' display cells, after every other (none without the flag).
    let (gui, gui_first) = sim.gui_cells(patch);
    let gui_in = super::host::gui_inputs(&targets, super::host_opts().max_atoms);
    bq_plan(
        patch,
        p,
        (sim, sig_cells, osc_cells, envs, snaps),
        targets,
        delays,
        shared.procs,
        params,
        plain_host,
        sr_floor,
    )
    .map(|q| QueuePlan {
        gui,
        gui_first: gui_first.untyped(),
        gui_in,
        ..q
    })
}

/// The cells the signal side writes or initialises (Rule P's `ext`, DESIGN-control-runtime section 40).
fn bq_ext_cells(
    patch: &Patch,
    sim: &QSim,
    sig_cells: &[(usize, CellId)],
    osc_cells: &[(usize, CellId)],
    snaps: &[QSnap],
) -> HashSet<CellId> {
    let p = sim.p;
    // Rule P's exclusive `__if` gate pairs and the cells the signal side writes or initialises
    // (DESIGN-control-runtime section 40).
    let mut ext: HashSet<CellId> = HashSet::new();
    let span = |out: &mut HashSet<CellId>, c: CellId, w: u32| {
        for i in 0..w {
            out.insert(c.offset(i));
        }
    };
    for (_, c) in sig_cells.iter() {
        span(&mut ext, *c, 1);
    }
    for (n, c) in osc_cells.iter() {
        // A libpd-mode osc~'s step has a second cell (its low 11 bits).
        let osc = p
            .node(NodeId::from_untyped(*n))
            .map(|x| x.name == "osc~")
            .unwrap_or(false);
        span(
            &mut ext,
            *c,
            if osc && pd_osc_lo_mode(patch) { 2 } else { 1 },
        );
    }
    for c in sim.line_cell.values() {
        span(
            &mut ext,
            *c,
            line_words(patch.compat.rules().clock().is_pd()),
        );
    }
    for (c, cap) in sim.vline_cell.values() {
        span(&mut ext, *c, crate::control::vline::vline_words(*cap));
    }
    for c in sim.bp_cell.values() {
        span(&mut ext, c.0, 3);
    }
    for (node, c) in sim.lop_cell.iter() {
        // A lop~ has a 4th cell (hz2rad's stored k).
        let lop = sim
            .p
            .node(NodeId::from_untyped(*node))
            .map(|n| n.name == "lop~")
            .unwrap_or(false);
        span(&mut ext, *c, if lop { 4 } else { 3 });
    }
    for c in sim.phase_cell.values() {
        span(&mut ext, *c, 2);
    }
    for c in sim.vcf_cell.values() {
        span(&mut ext, *c, 4);
    }
    for c in sim.biquad_cell.values() {
        span(&mut ext, *c, 5);
    }
    for c in &sim.rand_cells {
        // A pd-mode `random` has its `x_f` cell after the state.
        span(
            &mut ext,
            *c,
            if patch.compat.rules().clock().is_pd() {
                2
            } else {
                1
            },
        );
    }
    for c in &sim.pdtimer_cells {
        // A pd-mode `timer`'s start, an f64 in two cells.
        span(&mut ext, *c, 2);
    }
    for c in &sim.pdline_cells {
        // A pd-mode control `line`'s cells.
        span(&mut ext, *c, PD_LINE_CELLS);
    }
    for s in snaps {
        span(
            &mut ext,
            s.cell,
            if s.vsnap {
                crate::control::VSNAP_CELLS
            } else if let Some(label) = &s.print {
                crate::control::print_cells(label.len()).get()
            } else {
                1
            },
        );
    }
    ext
}

/// The pending bound of every delay (a fixed point over every body, with the timing rules where the count cannot
/// bound one) and each delay's slots; returns the sample-rate floor a timing rule's bound needs and the capped
/// delays (pd modes: a pool of the cap, `pd_delay_slots_max`, that drops when full), in delay order.
#[allow(clippy::too_many_arguments)]
fn bq_delay_bounds(
    patch: &Patch,
    sim: &QSim,
    targets: &[QTarget],
    delays: &mut [QDelay],
    ext: &HashSet<CellId>,
    params: &[HostParam],
    pd_pipe: &HashSet<u32>,
    cap: bool,
) -> Result<(Option<f64>, Vec<usize>), Diag> {
    let nd = delays.len();
    // A `QStmt::Loop` (a run-time-counted synchronous loop) is accepted by the pending-slot fixed point below only
    // when each iteration leaves at most one message of each delay it schedules (bounds.rs `bounds_loop_refusal`,
    // the one-slot rule, which names the rule). Where a timing rule is consulted, the cells the loops write are
    // unknown to it and a delay whose bound reads one is refused (`bq_loop_cell_refusal`); a loop body with a timed
    // statement is not reasoned over.
    for t in targets.iter() {
        if let Some(e) = super::bounds::bounds_loop_refusal(&t.body) {
            return Err(e);
        }
    }
    // The pending bound per delay: a fixed point over every body. A
    // delay the count cannot bound may get a TIMING bound (`timing_bound`: a delay fed
    // only by one constant-period self-rearming delay); it then holds that value.
    let mut timed: HashMap<usize, u32> = HashMap::new();
    let gates: HashSet<u32> = sim
        .cell_of
        .iter()
        .filter(|(n, c)| {
            !ext.contains(c)
                && sim
                    .p
                    .node(NodeId::from_untyped(**n))
                    .map(|x| x.name == HV_IF)
                    .unwrap_or(false)
        })
        .map(|(_, c)| (*c).untyped())
        .collect();
    let pairs = exclusive_pairs(targets, &sim.cells, &gates);
    // The timing rules run on a copy of the plan in which the cells the loops write are unknown (bounds.rs
    // `loop_cells_unknown`), with its own gate pairs; a plan whose loops write no cell is its own copy.
    let lw = super::bounds::loop_writes(targets);
    let unknown = BqUnknown::new(targets, &sim.cells, ext, &gates, &lw.cells());
    // Rule I's declared ranges (receiver hash -> [min, max] of every PARAMETER_IN entry with a
    // finite range); the default (the host contract), None only under the internal opt-out
    // PDLANG_ASSUME_PARAM_RANGE=0 (Rule I is not called).
    let ranges: Option<HashMap<u32, (f32, f32)>> = if assume_param_range() {
        Some(bq_param_ranges(params))
    } else {
        None
    };
    let mut bound;
    let mut converged;
    // Some(TIMED_SR_FLOOR_HZ) iff Rule T admitted a delay (its bound holds for sr >= the floor).
    let mut sr_floor: Option<f64> = None;
    // In libpd / pdlang mode a delay's pool is sized to its proven bound, up to
    // the pool cap (`pool_cap`: PD_DELAY_SLOTS_MAX, or `--max-pending-messages`; pipebound.rs): Rule I and T4 read
    // Pd's ms periods; a delay no timing rule bounds keeps its counting bound if that is at most the cap (`wide`).
    // hvcc mode keeps the 8-slot rule exactly, and its pool cap is hvcc's own 8 slots (`--max-pending-messages` is
    // ignored there).
    let clock = patch.compat.rules().clock();
    let pd_mode = clock.is_pd();
    let pool_cap = if pd_mode {
        pd_delay_slots_max()
    } else {
        HV_DELAY_SLOTS as u32
    };
    let pdc: Option<bool> = if pd_mode {
        Some(clock == Clock::SampleClock)
    } else {
        None
    };
    let mut wide: HashSet<usize> = HashSet::new();
    // A delay no rule bounds by the cap (no bound, or one above it) keeps a pool of exactly `pool_cap` slots that
    // drops a schedule when full (`delay-pool-cap`, docs/DESIGN-compat.md; in hvcc mode hvcc's own `__delay`, which
    // drops silently): its count is that cap by construction. A count the walk proves at most 8 is never capped
    // (hvcc's 8-slot rule, below any cap's drop). A flushed delay is not capped (a flush dispatches every pending
    // message, which the drop would change), nor one the walk cannot follow (`u32::MAX`).
    let mut capped: Vec<usize> = Vec::new();
    let (slots_refusal, slots_id) = if pd_mode {
        (queue_pd_slots_refusal(), "QUEUE_PD_SLOTS_REFUSAL")
    } else {
        (QUEUE_SLOTS_REFUSAL.to_string(), "QUEUE_SLOTS_REFUSAL")
    };
    'proof: loop {
        // Each round that does not converge raises a delay's count by at least one (or admits a delay to `wide`), and
        // a count past its limit stops the proof; a capped delay's count is the cap by construction, so only the
        // other delays add rounds (a delay's limit is the larger of the cap and 8).
        let iters = if pd_mode {
            (pool_cap.max(HV_DELAY_SLOTS as u32) as usize + 1) * (nd - capped.len()) + 2
        } else {
            9 * nd + 2
        };
        bound = vec![0u32; nd];
        converged = false;
        for (d, b) in &timed {
            bound[*d] = *b;
        }
        for d in &capped {
            bound[*d] = pool_cap;
        }
        for _ in 0..iters {
            let mut hi = bound.clone();
            for (ti, t) in targets.iter().enumerate() {
                let mut st = if ti == 0 { vec![0; nd] } else { bound.clone() };
                if let Some(d) = t.delay {
                    st[d as usize] = st[d as usize].saturating_sub(1);
                }
                // A capped delay's own count is the cap whatever the walk adds (it is not flushed, so no other
                // delay's count reads it).
                for d in &capped {
                    st[*d] = 0;
                }
                let cap = if pd_mode { pend_walk_cap_pd() } else { 64 };
                if pend_walk_cap(targets, &t.body, &mut st, &mut hi, 0, cap).is_err() {
                    hi = vec![u32::MAX; nd];
                    break;
                }
            }
            for (d, b) in &timed {
                if hi[*d] != u32::MAX {
                    hi[*d] = *b;
                }
            }
            for d in &capped {
                if hi[*d] != u32::MAX {
                    hi[*d] = pool_cap;
                }
            }
            let lim = |d: usize| -> u32 {
                if pd_mode && (timed.contains_key(&d) || wide.contains(&d) || capped.contains(&d)) {
                    pool_cap
                } else {
                    HV_DELAY_SLOTS as u32
                }
            };
            if let Some(d) = (0..nd).find(|d| hi[*d] > lim(*d)) {
                if hi[d] != u32::MAX && !timed.contains_key(&d) && !wide.contains(&d) {
                    if lw.timed {
                        return Err(super::sim::loop_analysis_refusal(
                            super::bounds::TIMING_RULES,
                        ));
                    }
                    if let Some(e) =
                        super::bounds::ext_arm_refusal(targets, super::bounds::TIMING_RULES)
                    {
                        return Err(e);
                    }
                    let (tt, te, tp) = match &unknown {
                        Some(u) => (u.targets.as_slice(), &u.ext, &u.pairs),
                        None => (targets, ext, &pairs),
                    };
                    if let Some(b) = bq_timing_bound(
                        tt,
                        &sim.cells,
                        delays,
                        d,
                        tp,
                        te,
                        &ranges,
                        pdc,
                        &mut sr_floor,
                    ) {
                        timed.insert(d, b);
                        continue 'proof;
                    }
                    // pd modes: a flushed delay fed a finite number of times in a whole run holds at most that many
                    // (bounds.rs `feed_total_bound`), within the 8 a flush walk covers (below).
                    if pd_mode && delays[d].flushed {
                        if let Some(b) = super::bounds::feed_total_bound(targets, d as u32)
                            .filter(|b| *b <= HV_DELAY_SLOTS as u32)
                        {
                            timed.insert(d, b);
                            continue 'proof;
                        }
                        // ... or fed both by such bodies and by one periodic feeder: the finite total plus the
                        // periodic feeder's timing bound (bounds.rs `split_feed`), within the same 8.
                        if let Some(b) = bq_split_feed_bound(
                            tt,
                            &sim.cells,
                            delays,
                            d,
                            tp,
                            te,
                            &ranges,
                            pdc,
                            &mut sr_floor,
                        ) {
                            timed.insert(d, b);
                            continue 'proof;
                        }
                    }
                    if unknown.is_some() {
                        // Does a rule bound `d` with only the cells `w` unknown (None: the loops stepped over)?
                        let dl: &[QDelay] = delays;
                        let bound_with = |w: Option<&HashSet<CellId>>| -> bool {
                            let mut f = sr_floor;
                            match w
                                .and_then(|w| BqUnknown::new(targets, &sim.cells, ext, &gates, w))
                            {
                                Some(u) => bq_timing_bound(
                                    &u.targets, &sim.cells, dl, d, &u.pairs, &u.ext, &ranges, pdc,
                                    &mut f,
                                ),
                                None => bq_timing_bound(
                                    targets, &sim.cells, dl, d, &pairs, ext, &ranges, pdc, &mut f,
                                ),
                            }
                            .is_some()
                        };
                        if let Some(e) = bq_loop_cell_refusal(patch, sim, &dl[d], &lw, &bound_with)
                        {
                            return Err(e);
                        }
                    }
                    // Pd mode keeps a counting bound up to the cap (a larger pool, as Pd has no limit).
                    if pd_mode && hi[d] <= pool_cap {
                        wide.insert(d);
                        continue;
                    }
                }
                let cappable = hi[d] != u32::MAX && !delays[d].flushed && !capped.contains(&d);
                if cappable {
                    CAP_DECIDES.with(|c| c.set(true));
                }
                if cap && cappable {
                    capped.push(d);
                    continue 'proof;
                }
                let n = patch
                    .node(NodeId::from_untyped(delays[d].origin))
                    .expect("delay origin");
                return Err(cerr::<Diag>(n, &slots_refusal).id(slots_id));
            }
            if hi == bound {
                converged = true;
                break;
            }
            bound = hi;
        }
        break;
    }
    if !converged {
        return Err(diag!("control: {}", slots_refusal).id(slots_id));
    }
    for (d, b) in bound.iter().enumerate() {
        delays[d].bound = *b;
        // A capped pool holds exactly the cap, so a cap below 8 drops the (cap + 1)-th pending message.
        delays[d].slots = if capped.contains(&d) {
            pool_cap
        } else {
            delay_slot_count(*b, pd_mode) as u32
        };
        // Pd flushes a pipe (`pipe_flush`, `x_time.c:618-621`) and stops a makenote (`makenote_stop`,
        // `x_midi.c:910-921`) newest first, over a LIFO hang list; the slot walk is that order only while at most one
        // message is pending, so a pool that may hold more flushes by its slots' schedule numbers.
        delays[d].newest_first = delays[d].flushed
            && *b > 1
            && (pd_pipe.contains(&(d as u32))
                || (pd_mode
                    && patch
                        .node(NodeId::from_untyped(delays[d].origin))
                        .is_some_and(|o| o.kind == NodeKind::Object && o.name == "makenote")));
        // The counting walk dispatches a flush 8 times (pend_walk), so a flushed delay keeps 8 slots.
        if delays[d].flushed && *b > HV_DELAY_SLOTS as u32 {
            let n = patch
                .node(NodeId::from_untyped(delays[d].origin))
                .expect("delay origin");
            return Err(cerr::<Diag>(n, &slots_refusal).id(slots_id));
        }
    }
    capped.sort_unstable();
    Ok((sr_floor, capped))
}

/// The plan the timing rules read when loops write cells: `targets` with the reads of those cells unknown
/// (bounds.rs `loop_cells_unknown`), the externally written cells with the unknown cell added, and the copy's own
/// exclusive gate pairs.
struct BqUnknown {
    targets: Vec<QTarget>,
    ext: HashSet<CellId>,
    pairs: HashMap<u32, Vec<u32>>,
}

impl BqUnknown {
    /// None when `w` is empty: the plan is its own copy.
    fn new(
        targets: &[QTarget],
        cells: &[f32],
        ext: &HashSet<CellId>,
        gates: &HashSet<u32>,
        w: &HashSet<CellId>,
    ) -> Option<BqUnknown> {
        if w.is_empty() {
            return None;
        }
        let fresh = cells.len() as u32;
        let targets = super::bounds::loop_cells_unknown(targets, w, CellId::new(fresh));
        let mut ext = ext.clone();
        ext.insert(CellId::new(fresh));
        let pairs = exclusive_pairs(&targets, cells, gates);
        Some(BqUnknown {
            targets,
            ext,
            pairs,
        })
    }
}

/// The most cells of one loop [`bq_loop_cell_refusal`] tries one at a time to name the one a rule reads.
const LOOP_CELL_TRIES: usize = 64;

/// The refusal of delay `dl`, which no timing rule bounds with the cells the loops write unknown: None when no rule
/// bounds it with the loops stepped over either (no loop is the cause: the count's own refusal follows), else the
/// refusal naming the box whose state a loop changes and a rule reads (bounds.rs `LOOP_CELL_REFUSAL`). `bound_with(w)`
/// is whether a rule bounds the delay with only the cells `w` unknown (None: none unknown). The cause is narrowed to
/// the first loop whose cells alone defeat the rules, then to its first cell that alone does, preferring one a box
/// owns; a table's points have no box, and the text then names only the delay.
fn bq_loop_cell_refusal(
    patch: &Patch,
    sim: &QSim,
    dl: &QDelay,
    lw: &super::bounds::LoopWrites,
    bound_with: &dyn Fn(Option<&HashSet<CellId>>) -> bool,
) -> Option<Diag> {
    if !bound_with(None) {
        return None;
    }
    // The user's box owning cell `c`: its node's, or that of the box a value-object expansion replaced.
    let owner = |c: u32| -> Option<(String, usize)> {
        let n = sim
            .cell_of
            .iter()
            .filter(|(_, k)| **k == CellId::from_untyped(c))
            .map(|(n, _)| *n)
            .min()?;
        match sim.origin.get(&n) {
            Some((org, name)) => Some((name.clone(), *org)),
            None => sim
                .node(n)
                .ok()
                .map(|m| (m.name.clone(), m.index.untyped())),
        }
    };
    let cause = lw
        .loops
        .iter()
        .find(|l| !l.is_empty() && !bound_with(Some(&l.iter().copied().collect())))
        .and_then(|l| {
            let read: Vec<CellId> = l
                .iter()
                .take(LOOP_CELL_TRIES)
                .copied()
                .filter(|c| !bound_with(Some(&[*c].into_iter().collect())))
                .collect();
            read.iter()
                .find_map(|c| owner((*c).untyped()))
                .or_else(|| l.iter().find_map(|c| owner((*c).untyped())))
        });
    let dn = patch
        .node(NodeId::from_untyped(dl.origin))
        .expect("delay origin");
    Some(match cause {
        Some((name, idx)) => diag!(
            "control: `{}` (node {}): {}",
            name,
            idx,
            super::bounds::LOOP_CELL_REFUSAL
                .replace("{}", &format!("`{}` (node {})", dn.name, dn.index))
        )
        .at_node(NodeId::from_untyped(idx), &name),
        None => cerr(dn, super::bounds::LOOP_TABLE_REFUSAL),
    })
}

/// The timing rules tried, in order, for a delay `d` the count cannot bound: the constant-period self-rearming
/// delay, the relative one, then (with the declared parameter ranges) Rule I, Rule T and T4; `sr_floor` is set when
/// the rule that holds needs sr >= TIMED_SR_FLOOR_HZ.
#[allow(clippy::too_many_arguments)]
fn bq_timing_bound(
    targets: &[QTarget],
    cells: &[f32],
    delays: &[QDelay],
    d: usize,
    pairs: &HashMap<u32, Vec<u32>>,
    ext: &HashSet<CellId>,
    ranges: &Option<HashMap<u32, (f32, f32)>>,
    pdc: Option<bool>,
    sr_floor: &mut Option<f64>,
) -> Option<u32> {
    // pd modes: a flushed delay whose flush only drops its pending count is bounded as if unflushed.
    let stripped = match pdc {
        Some(_) if delays[d].flushed => flush_dropped(targets, d as u32),
        _ => None,
    };
    let targets = stripped.as_deref().unwrap_or(targets);
    let (b, floor) = (0..BQ_TIMING_RULES)
        .find_map(|i| bq_timing_rule(i, targets, cells, delays, d, pairs, ext, ranges, pdc))?;
    if floor {
        *sr_floor = Some(TIMED_SR_FLOOR_HZ);
    }
    Some(b)
}

/// The number of timing rules [`bq_timing_rule`] tries.
const BQ_TIMING_RULES: usize = 5;

/// Timing rule `i` of [`bq_timing_bound`]'s order on delay `d` of `targets`: its bound, and whether that bound needs
/// sr >= TIMED_SR_FLOOR_HZ (recorded in QueuePlan::sr_floor).
#[allow(clippy::too_many_arguments)]
fn bq_timing_rule(
    i: usize,
    targets: &[QTarget],
    cells: &[f32],
    delays: &[QDelay],
    d: usize,
    pairs: &HashMap<u32, Vec<u32>>,
    ext: &HashSet<CellId>,
    ranges: &Option<HashMap<u32, (f32, f32)>>,
    pdc: Option<bool>,
) -> Option<(u32, bool)> {
    match (i, ranges) {
        (0, _) => timing_bound(targets, cells, delays, d, pairs).map(|b| (b, false)),
        (1, _) => timing_bound_rel(targets, cells, delays, d, pairs, ext).map(|b| (b, false)),
        // Rule I, only with the internal switch ON.
        (2, Some(r)) => timing_bound_range(targets, cells, delays, d, pairs, ext, r, pdc)
            .map(|b| (b, pdc == Some(true))),
        // Rule T, only with the internal switch ON; its bound holds for sr >= TIMED_SR_FLOOR_HZ.
        (3, Some(r)) => {
            timing_bound_feeder(targets, cells, delays, d, pairs, ext, r).map(|b| (b, true))
        }
        // T4, only with the internal switch ON; its bound holds for sr >= TIMED_SR_FLOOR_HZ when a metro spaces
        // the resets.
        (4, Some(r)) => timing_bound_count(targets, cells, delays, d, pairs, ext, r, pdc),
        _ => None,
    }
}

/// pd modes: the bound of a flushed delay `d` fed both by finitely-run bodies and by a periodic feeder (bounds.rs
/// `split_feed`): the finite feed total plus the smallest bound a timing rule proves on the plan holding only the
/// periodic feeder's schedules on `d` (read without the flushes, as [`bq_timing_bound`] reads it), when the sum is
/// at most 8 (the flush walk dispatches a flush 8 times); `sr_floor` is set when that rule needs sr >=
/// TIMED_SR_FLOOR_HZ.
#[allow(clippy::too_many_arguments)]
fn bq_split_feed_bound(
    targets: &[QTarget],
    cells: &[f32],
    delays: &[QDelay],
    d: usize,
    pairs: &HashMap<u32, Vec<u32>>,
    ext: &HashSet<CellId>,
    ranges: &Option<HashMap<u32, (f32, f32)>>,
    pdc: Option<bool>,
    sr_floor: &mut Option<f64>,
) -> Option<u32> {
    let (finite, split) = super::bounds::split_feed(targets, d as u32)?;
    let stripped = flush_dropped(&split, d as u32)?;
    let (periodic, floor) = (0..BQ_TIMING_RULES)
        .filter_map(|i| bq_timing_rule(i, &stripped, cells, delays, d, pairs, ext, ranges, pdc))
        .min_by_key(|(b, floor)| (*b, *floor))?;
    let b = finite.checked_add(periodic)?;
    if b > HV_DELAY_SLOTS as u32 {
        return None;
    }
    if floor {
        *sr_floor = Some(TIMED_SR_FLOOR_HZ);
    }
    Some(b)
}

/// The plan with every `Flush(d)` removed, when a flush of `d` only lowers `d`'s pending count, so a timing rule's
/// bound on `d` without the flushes bounds it with them (libpd / pdlang mode); `None` when it may do more, or when a
/// `Flush(d)` sits where this does not remove it (a loop, a procedure, an external's arm: the rules then see it and
/// refuse as before).
///
/// A flush sends `d`'s pending messages now (each then leaves the pool) and runs their targets' bodies early.
/// The rules bound `d` by the schedules on it within its delay's window, which a flush never adds, provided the early
/// bodies change nothing they read about those schedules: no body of a target of `d` schedules on, flushes or sets
/// the period of `d` or of a delay that schedules on `d` (a feeder), directly or through a flush. Their other effects
/// (stores to cells) the rules take from every body whenever it runs.
pub(super) fn flush_dropped(targets: &[QTarget], d: u32) -> Option<Vec<QTarget>> {
    let feeders: HashSet<u32> = targets
        .iter()
        .filter(|t| super::bounds::sched_count(&t.body, d) > 0)
        .filter_map(|t| t.delay)
        .collect();
    let early_ok = |t: &QTarget| {
        let mut all = Vec::new();
        super::bounds::walk_stmts(&t.body, true, &mut all);
        let sets = all.iter().any(|(s, _)| match s {
            QStmt::SetMs { delay, .. } | QStmt::SetSamples { delay, .. } => {
                *delay == d || feeders.contains(delay)
            }
            _ => false,
        });
        !sets
            && !touches_delay(targets, &t.body, d, 0)
            && feeders
                .iter()
                .all(|m| !touches_delay(targets, &t.body, *m, 0))
    };
    if !targets.iter().filter(|t| t.delay == Some(d)).all(early_ok) {
        return None;
    }
    fn strip(body: &[QStmt], d: u32) -> Vec<QStmt> {
        body.iter()
            .filter(|s| !matches!(s, QStmt::Flush(e) if *e == d))
            .map(|s| match s {
                QStmt::If(c, a, b) => QStmt::If(c.clone(), strip(a, d), strip(b, d)),
                s => s.clone(),
            })
            .collect()
    }
    let out: Vec<QTarget> = targets
        .iter()
        .map(|t| QTarget {
            body: strip(&t.body, d),
            ..t.clone()
        })
        .collect();
    let left = out.iter().any(|t| {
        let mut all = Vec::new();
        super::bounds::walk_stmts(&t.body, true, &mut all);
        all.iter()
            .any(|(s, _)| matches!(s, QStmt::Flush(e) if *e == d))
    });
    (!left).then_some(out)
}

/// The plan itself: the queue capacity, the cell lists in node order and every table pass 0 built.
#[allow(clippy::too_many_arguments)]
fn bq_plan(
    patch: &Patch,
    p: &Patch,
    pass0: BqPass,
    targets: Vec<QTarget>,
    delays: Vec<QDelay>,
    procs: Vec<QProc>,
    params: Vec<HostParam>,
    plain_host: Vec<(usize, String)>,
    sr_floor: Option<f64>,
) -> Result<QueuePlan, Diag> {
    let (sim, sig_cells, osc_cells, envs, snaps) = pass0;
    let nflush = delays.iter().filter(|d| d.flushed).count();
    // The nodes reserved for pending host messages: `--max-host-pending` (`HOST_NODES` by default).
    let host_nodes = if targets.iter().any(|t| t.host.is_some()) {
        super::host_opts().max_pending
    } else {
        0
    };
    // One node per env~ (at most one of its messages is pending: it is stamped at or before the next
    // frame and dispatched before that frame's signal,, so the next window cannot complete first).
    // One node per slot (8 per delay in hvcc mode; a pd-mode pool sized to its bound).
    let nslots: usize = delays.iter().map(|d| d.slots as usize).sum();
    let capacity = (nslots + 1 + nflush) as u32
        + host_nodes
        + envs.len() as u32
        + snaps.len() as u32
        + sim.thr_plan.len() as u32
        + sim.tabpd_plan.len() as u32
        + sim.bangs_plan.len() as u32
        + 2 * sim.ext_clock_plan.len() as u32;
    // A host target's node also holds the message header, after its atoms (`QTarget::host_hdr_word`).
    let max_pay = targets
        .iter()
        .map(|t| {
            if t.host.is_some() {
                t.host_hdr_word() + 1
            } else {
                t.npay
            }
        })
        .max()
        .unwrap_or(0);
    let mut line_cells: Vec<(usize, CellId)> =
        sim.line_cell.iter().map(|(n, c)| (*n, *c)).collect();
    line_cells.sort_unstable();
    let line_blocks: Vec<(CellId, crate::control::LineBlock)> = line_cells
        .iter()
        .filter_map(|(n, c)| crate::control::line_block(p, *n).map(|b| ((*c), b)))
        .collect();
    let mut vline_cells: Vec<(usize, CellId, u32)> = sim
        .vline_cell
        .iter()
        .map(|(n, (c, cap))| (*n, *c, *cap))
        .collect();
    vline_cells.sort_unstable();
    let mut bp_cells: Vec<(usize, CellId)> = sim.bp_cell.iter().map(|(n, c)| (*n, c.0)).collect();
    bp_cells.sort_unstable();
    let mut rand_cells = sim.rand_cells.clone();
    rand_cells.sort_unstable();
    let mut lop_cells: Vec<(usize, CellId)> = sim.lop_cell.iter().map(|(n, c)| (*n, *c)).collect();
    lop_cells.sort_unstable();
    let mut phase_cells: Vec<(usize, CellId)> =
        sim.phase_cell.iter().map(|(n, c)| (*n, *c)).collect();
    phase_cells.sort_unstable();
    let mut vcf_cells: Vec<(usize, CellId)> = sim.vcf_cell.iter().map(|(n, c)| (*n, *c)).collect();
    vcf_cells.sort_unstable();
    let mut biquad_cells: Vec<(usize, CellId)> =
        sim.biquad_cell.iter().map(|(n, c)| (*n, *c)).collect();
    biquad_cells.sort_unstable();
    let mut tabw_cells: Vec<(usize, CellId)> =
        sim.tabw_cell.iter().map(|(n, c)| (*n, *c)).collect();
    tabw_cells.sort_unstable();
    let mut tabp_cells: Vec<(usize, CellId)> =
        sim.tabp_cell.iter().map(|(n, c)| (*n, *c)).collect();
    tabp_cells.sort_unstable();
    let mut tabo_cells: Vec<(usize, CellId)> = sim
        .tabo_cell
        .iter()
        .chain(sim.tabsel_cell.iter())
        .map(|(n, c)| (*n, *c))
        .collect();
    tabo_cells.sort_unstable();
    let mut delr_cells: Vec<(usize, CellId)> =
        sim.delr_cell.iter().map(|(n, c)| (*n, *c)).collect();
    delr_cells.sort_unstable();
    let mtabs = sim.mtabs.clone();
    // The narrowed candidate list per `set`-re-targeted signal table object, in node
    // order, the single source of truth codegen's reader / writer `alts` read instead of recomputing the id range.
    let mut tabsel_names: Vec<(usize, Vec<String>)> = sim
        .tabsel_names
        .iter()
        .map(|(n, v)| (*n, v.clone()))
        .collect();
    tabsel_names.sort_by_key(|(n, _)| *n);
    let phasor_nodes: Vec<usize> = osc_cells
        .iter()
        .map(|(n, _)| *n)
        .filter(|n| {
            p.node(NodeId::from_untyped(*n))
                .map(|x| x.name == "phasor~")
                .unwrap_or(false)
        })
        .collect();
    Ok(QueuePlan {
        cells: sim.cells,
        delays,
        targets,
        capacity,
        max_pay,
        host_nodes,
        params,
        plain_host,
        no_host_input: Vec::new(),
        sig_cells,
        osc_cells,
        phasor_nodes,
        rand_cells,
        line_cells,
        line_blocks,
        vline_cells,
        bp_cells,
        envs,
        snaps,
        thrs: sim.thr_plan,
        lop_cells,
        phase_cells,
        vcf_cells,
        biquad_cells,
        tabw_cells,
        tabp_cells,
        tabo_cells,
        delr_cells,
        tabsel_names,
        tabp_dones: sim.tabpd_plan,
        bangs: sim.bangs_plan,
        tables: sim.tables,
        mtabs,
        host_loads: sim.host_loads,
        procs,
        sr_floor,
        // Pd mode's tick delivery on the run-time queue.
        pd: patch.compat.rules().clock().is_pd(),
        // pdlang mode's integer sample clock: the listed deviation
        // `sample-clock`. Pd's tick delivery on that clock, a host message at its own sample.
        sclock: patch.compat.rules().clock() == Clock::SampleClock,
        pd_osc_lo: pd_osc_lo_mode(patch),
        syms: sim.syms.names().to_vec(),
        exts: super::ext_q::ext_boxes(p)?,
        ext_clocks: sim.ext_clock_plan,
        timer_units: sim.pdtimer_units,
        // `-fhost-gui`'s display entries are set by `bq_finish`.
        gui: Vec::new(),
        gui_first: 0,
        gui_in: Vec::new(),
    })
}

/// Whether a queue-driven `osc~` carries Pd's whole 2^-43-cycle step: libpd
/// mode and (a message-driven `osc~` is exact) pdlang mode; hvcc mode has no low bits.
fn pd_osc_lo_mode(patch: &Patch) -> bool {
    patch.compat.rules().host_rules() == HostRules::Pd
}

/// The control tables of a queue patch by name ([`table_defs`]; only when the patch uses
/// control tables, so every earlier queue patch builds nothing new). A table shape [`table_defs`] refuses keeps
/// its refusal.
fn queue_table_defs(patch: &Patch) -> Result<HashMap<String, Vec<f32>>, Diag> {
    if !uses_control_tables(patch) {
        return Ok(HashMap::new());
    }
    Ok(table_defs(patch)?
        .into_iter()
        .map(|d| (d.name, d.init))
        .collect())
}

/// Does the queue expansion splice libs/pd/tabread.pd for `n`? A `tabread` whose single creation-arg table is
/// declared ([`table_resolves`]); every other `tabread` keeps QUEUE_OBJ_REFUSAL unexpanded.
pub(super) fn queue_tabread(p: &Patch, n: &Node, defs: &[TableDef]) -> bool {
    // libpd / pdlang mode lower `tabread` themselves (Pd's clamp, `QSim::pd_tab_q`).
    if p.compat.rules().table_model() == TableModel::Pd {
        return false;
    }
    // hvcc mode: a `tabread` of a declared table is spliced whether or not a control `tabwrite` writes it
    // ([`queue_tabwrite`] splices the writer; `QSim::send_hv_tabread` then reads the table's cells).
    n.kind == NodeKind::Object && n.name == "tabread" && table_resolves(n, defs)
}

/// The queue expansion splices libs/pd/tabwrite.pd for `n`: an hvcc-mode control `tabwrite` of a declared table
/// (`bq_hv_mtab_init` checks the shapes it lowers and refuses the others by name). libpd / pdlang mode lower
/// `tabwrite` themselves (`QSim::pd_tab_q`).
pub(super) fn queue_tabwrite(p: &Patch, n: &Node, defs: &[TableDef]) -> bool {
    p.compat.rules().table_model() == TableModel::Hvcc
        && n.kind == NodeKind::Object
        && n.name == "tabwrite"
        && table_resolves(n, defs)
}

/// The diagnostic prefix of every hvcc-mode control `tabwrite` the run-time queue refuses.
pub(crate) const HV_TABWRITE_Q_REFUSAL: &str = "pdlang lowers a control `tabwrite` in hvcc mode on the run-time queue only for a \
     table declared once (`table NAME N`, N >= 1, no `@hv_table`; its `tabwrite` and `tabread` boxes may sit in any \
     canvas: the top patch, a sub-patch or an abstraction instance, whose `$0-` names are per instance), written by a \
     float into its inlet 0 and indexed by a float into its inlet 1";

/// hvcc mode: the tables control `tabwrite` boxes write at run time, with their load-time contents (hvcc's
/// `table` / `#X array` data, [`table_defs`]). They live in queue cells ([`QSim::mtab`]) like the libpd / pdlang
/// mode tables; every shape not lowered is refused here with [`HV_TABWRITE_Q_REFUSAL`] and its cause.
pub(super) fn bq_hv_mtab_init(patch: &Patch) -> Result<HashMap<String, Vec<f32>>, Diag> {
    let mut out: HashMap<String, Vec<f32>> = HashMap::new();
    let writers: Vec<&Node> = patch
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Object && n.name == "tabwrite")
        .collect();
    if writers.is_empty() {
        return Ok(out);
    }
    let defs = table_defs(patch)?;
    for n in writers {
        let refuse = |why: &str| {
            Err(
                cerr::<Diag>(n, &format!("{}: {}", HV_TABWRITE_Q_REFUSAL, why))
                    .code(Code::TableAccess),
            )
        };
        let name = match n.args.as_slice() {
            [Arg::Sym(s)] if !s.contains(' ') && !s.is_empty() => s.clone(),
            [] => return refuse("it names no table"),
            _ => return refuse("its argument is not one plain table name"),
        };
        let d = match defs.iter().find(|d| d.name == name) {
            Some(d) => d,
            None => return refuse(&format!("`{}` is not a table of the patch", name)),
        };
        if d.is_extern {
            return refuse(&format!(
                "`{}` is an `@hv_table`, which the host can also write",
                name
            ));
        }
        if d.len == 0 {
            return refuse(&format!("`{}` has no points", name));
        }
        if name.contains('$') {
            return refuse("the table name holds a `$` the load did not resolve");
        }
        // The canvas of the declaration, of the writers and of the readers does not matter: the loader has
        // resolved every `$0` per abstraction instance (a sub-patch keeps its parent's), so the resolved NAME
        // is the one key the table, its accessors and the queue's cells (`QSim::mtab`) share, as in hvcc, where
        // a table is one public name whichever canvas holds the box. `table_defs` has already refused a second
        // declaration of the name.
        if patch
            .nodes
            .iter()
            .any(|m| m.kind == NodeKind::Object && m.name == "tabwrite~")
        {
            return refuse(
                "the patch also has a `tabwrite~`, which writes a table through the signal path",
            );
        }
        out.insert(name, d.init.clone());
    }
    Ok(out)
}

/// Is the edge source `s` a control outlet (a message, not a signal)?
pub fn tabw_ctl_src(s: &Node) -> bool {
    !is_signal_obj(s)
        || matches!(
            s.name.as_str(),
            "snapshot~" | "env~" | "threshold~" | "bang~" | "sig2float~"
        )
}

/// A libpd / pdlang-mode `tabwrite~` with at least one control edge into its
/// inlet 0 (`bang` / `start` / `stop`): the queue stores each command in its two cells (`QueuePlan::tabw_cells`) and
/// the signal side applies it to the writer's phase. hvcc mode: never (`tabwrite~` keeps its refusal there).
pub fn q_tabw_target(p: &Patch, n: &Node) -> bool {
    p.compat.rules().table_model() == TableModel::Pd
        && n.kind == NodeKind::Object
        && n.name == "tabwrite~"
        && p.edges
            .iter()
            .any(|e| e.dst_node == n.index && e.dst_inlet == InletIdx::new(0) && pd_ctl_edge(p, e))
}

/// An hvcc-mode `tabwrite~` with at least one control edge into its inlet 0
/// (hvcc's libs/pd/tabwrite~.pd: an `inlet~ -~>` whose messages reach a `__switchcase start stop set`). The queue runs
/// the abstraction's control part ([`QSim`]'s `send_hv_tabw`, with the synthetic loadbangs and `__delay` of
/// [`bq_hv_tabw_nodes`]) and stores the write head's pending command in the writer's cells (`QueuePlan::tabw_cells`,
/// [`HV_TABW_CELLS`] of them); the signal side applies it (lower/eval/tabsig.rs `hv_tabw_sample`).
pub fn q_hv_tabw_target(p: &Patch, n: &Node) -> bool {
    p.compat.rules().table_model() == TableModel::Hvcc
        && n.kind == NodeKind::Object
        && n.name == "tabwrite~"
        && p.edges
            .iter()
            .any(|e| e.dst_node == n.index && e.dst_inlet == InletIdx::new(0) && pd_ctl_edge(p, e))
}

/// The cells of an hvcc-mode queue-driven `tabwrite~` (offsets from its first cell): the value a float
/// into `__tabwrite_stoppable~f`'s inlet 1 sets the head from, the pending command (0 none, 1 set the head from the
/// value, 2 stop), the abstraction's `-` right operand (the table's size, set by the size loadbang; 0 before it) and
/// its `/` right operand (`samplerate / 1000`, set by the samplerate loadbang; 0 before it).
pub const HV_TABW_VAL: u32 = 0;
pub const HV_TABW_CMD: u32 = 1;
pub(crate) const HV_TABW_SIZE: u32 = 2;
pub(crate) const HV_TABW_MSPS: u32 = 3;
pub(crate) const HV_TABW_CELLS: u32 = 4;

/// The inlets of the synthetic edges [`bq_hv_tabw_nodes`] adds into an hvcc-mode `tabwrite~` (the user's
/// patch has only inlet 0): any message stops the head (the `stop` loadbang and the `__delay` both reach
/// `[stop(`), a bang sets the size cell, a bang sets the `samplerate / 1000` cell.
pub(crate) const HV_TABW_IN_STOP: InletIdx = InletIdx::from_u32(11);
pub(crate) const HV_TABW_IN_SIZE: InletIdx = InletIdx::from_u32(12);
pub(crate) const HV_TABW_IN_SR: InletIdx = InletIdx::from_u32(13);

/// The object numbers of libs/pd/tabwrite~.pd's three loadbangs (size, samplerate, stop) and its
/// `__delay`, which give the synthetic nodes their place in hvcc's init order (the key a spliced abstraction's object
/// gets, `queue_libs::expand_queue`).
const HV_TABW_TMPL_LB_SIZE: usize = 25;
const HV_TABW_TMPL_LB_SR: usize = 26;
const HV_TABW_TMPL_LB_STOP: usize = 27;
const HV_TABW_TMPL_DELAY: usize = 19;

/// An hvcc-mode `set` into `tabwrite~` (libs/pd/tabwrite~.pd's `set` case: a table hash
/// into `__tabwrite_stoppable~f`'s inlet 2 and a new size query) is not lowered.
pub const HV_TABW_SET_REFUSAL: &str =
    "a `set` message into `tabwrite~` (hvcc re-targets `__tabwrite_stoppable~f` and re-reads the table's size at run \
     time) is not supported in hvcc mode";

/// A `start` whose argument is not a float (hvcc's `slice 1 1` passes it to `__tabwrite_stoppable~f` and
/// to a control `-`) is not lowered.
pub const HV_TABW_START_REFUSAL: &str =
    "a `start` message into `tabwrite~` whose argument is not a float is not supported in hvcc mode";

/// The synthetic nodes of each hvcc-mode queue-driven `tabwrite~` in the expanded patch:
/// libs/pd/tabwrite~.pd's loadbangs (`table $1 size` into the `-`, `samplerate` / 1000 into the `/`, `[stop(` into
/// `__tabwrite_stoppable~f`) and its `__delay`, whose output reaches `[stop(` (quotes in
///  section 1). They take the abstraction's places in hvcc's init order
/// (one canvas below the writer, keyed by their object numbers); the rest of the abstraction is `send_hv_tabw`.
fn bq_hv_tabw_nodes(p: &mut Patch, meta: &mut BqMeta, origin: &mut SynOrigin) {
    let ws: Vec<Node> = p
        .nodes
        .iter()
        .filter(|n| q_hv_tabw_target(p, n))
        .cloned()
        .collect();
    let mut next = p
        .nodes
        .iter()
        .map(|n| n.index.untyped() + 1)
        .max()
        .unwrap_or(0);
    for w in ws {
        let (wd, wk) = meta
            .get(&w.index.untyped())
            .cloned()
            .unwrap_or((1, vec![w.index.untyped()]));
        let org = origin
            .get(&w.index.untyped())
            .cloned()
            .unwrap_or((w.index.untyped(), w.name.clone()));
        let parts = [
            (HV_TABW_TMPL_LB_SIZE, "loadbang", None, HV_TABW_IN_SIZE),
            (HV_TABW_TMPL_LB_SR, "loadbang", None, HV_TABW_IN_SR),
            (HV_TABW_TMPL_LB_STOP, "loadbang", None, HV_TABW_IN_STOP),
            (
                HV_TABW_TMPL_DELAY,
                "@hv __delay",
                Some(Arg::Num(0.0)),
                HV_TABW_IN_STOP,
            ),
        ];
        for (ti, name, arg, inlet) in parts {
            p.nodes.push(Node {
                index: NodeId::from_untyped(next),
                kind: NodeKind::Object,
                name: name.to_string(),
                args: arg.into_iter().collect(),
                body: Vec::new(),
            });
            p.edges.push(Edge {
                src_node: NodeId::from_untyped(next),
                src_outlet: OutletIdx::new(0),
                dst_node: w.index,
                dst_inlet: inlet,
            });
            let mut k = wk.clone();
            k.push(ti);
            meta.insert(next, (wd + 1, k));
            origin.insert(next, org.clone());
            next += 1;
        }
    }
}

/// Is the edge `e` a control connection (a message)? Its source is a control outlet
/// ([`tabw_ctl_src`]), a `tabplay~`'s right (done) outlet (Pd's `outlet_new(&s_bang)`) or, in libpd / pdlang mode, a
/// [`pd_ctl_outlet`].
pub fn pd_ctl_edge(p: &Patch, e: &Edge) -> bool {
    p.node(e.src_node)
        .map(|s| {
            tabw_ctl_src(s)
                || (p.compat.rules().graph_rules() == GraphRules::Pd
                    && pd_ctl_outlet(s, e.src_outlet))
                || tabplay_done_outlet(s, e.src_outlet)
        })
        .unwrap_or(false)
}

/// Is outlet `o` of `s` a `tabplay~`'s right (done) outlet? It carries messages in every compat mode: hvcc mode
/// lowers `tabplay~` as vanilla Pd's class too (a vanilla row of `docs/DESIGN-compat.md`), so its done bang is
/// Pd's `outlet_new(&s_bang)` there as well.
pub(crate) fn tabplay_done_outlet(s: &Node, o: OutletIdx) -> bool {
    s.kind == NodeKind::Object && s.name == "tabplay~" && o == OutletIdx::new(1)
}

/// Outlet `o` of the `~` object `s` that carries messages in libpd / pdlang mode although
/// the class has a signal outlet: `tabplay~`'s right (done) outlet, and the only outlet of the mixed C external `avg~`
/// (a `~` object whose outlet is a float message), and `vsnapshot~`'s outlet (a float message; hvcc mode lowers no
/// `vsnapshot~`). (Every outlet of `snapshot~` / `env~` / `threshold~` is a control outlet: [`tabw_ctl_src`].)
pub(crate) fn pd_ctl_outlet(s: &Node, o: OutletIdx) -> bool {
    s.kind == NodeKind::Object
        && ((s.name == "tabplay~" && o == OutletIdx::new(1))
            || s.name == "vsnapshot~"
            || super::ext::is_ext_mixed(&s.name))
}

/// A `tabplay~` that the queue drives ([`q_tabplay_target`]) and whose
/// right (done) outlet is connected: the queue runs its done clock ([`crate::control::QTabDone`]).
pub(crate) fn q_tabplay_done(p: &Patch, n: &Node) -> bool {
    q_tabplay_target(p, n)
        && p.edges
            .iter()
            .any(|e| e.src_node == n.index && e.src_outlet == OutletIdx::new(1))
}

/// A `tabplay~` (any compat mode) with at least one control edge into its inlet
/// (`bang` / a float / a list `onset length` / `stop`): the queue stores each command in its three cells
/// (`QueuePlan::tabp_cells`) and the signal side applies it to the player's phase and limit. hvcc mode lowers Pd's
/// class here too (a vanilla row of `docs/DESIGN-compat.md`). Its own done outlet is a control edge too (a
/// loop).
pub fn q_tabplay_target(p: &Patch, n: &Node) -> bool {
    n.kind == NodeKind::Object
        && n.name == "tabplay~"
        && p.edges
            .iter()
            .any(|e| e.dst_node == n.index && e.dst_inlet == InletIdx::new(0) && pd_ctl_edge(p, e))
}

/// A libpd / pdlang-mode `tabosc4~` with at least one control edge into its
/// phase inlet (inlet 1, Pd's float inlet `ft1`): the queue stores a float's phase and a pending flag in its two cells
/// (`QueuePlan::tabo_cells`) and the signal side sets Pd's `x_phase` at the next 64-sample tick start
/// (lower/eval/tabsig.rs `tabosc_apply`). hvcc mode: never (`tabosc4~` keeps its refusal there).
pub fn q_tabosc_target(p: &Patch, n: &Node) -> bool {
    p.compat.rules().table_model() == TableModel::Pd
        && n.kind == NodeKind::Object
        && n.name == "tabosc4~"
        && p.edges
            .iter()
            .any(|e| e.dst_node == n.index && e.dst_inlet == InletIdx::new(1) && pd_ctl_edge(p, e))
}

/// A `delread~` with at least one control edge into its delay-time inlet 0: the queue stores the delay in ms and a
/// pending flag in its two cells (`QueuePlan::delr_cells`) and the signal side re-seeks the reader.
///
/// libpd / pdlang mode: Pd's float method (d_delay.c `sigdelread_float`), re-seeked at the next 64-sample tick start
/// (lower/delay.rs `pd_delread_apply`). A message box wired to inlet 0 whose constant message is no float (a symbol,
/// `set ...`, a bang, which Pd answers with a console error) makes it no target: the patch keeps the static
/// schedule's refusal of a message into a signal-only object.
///
/// hvcc mode: hvcc's libs/pd/delread~.pd, whose `[t b a]` stores a float's ms in `[* $2]` (any other first atom
/// leaves the stored ms, the creation argument until a float came) and re-seeks from the table's write head at the
/// message's own sample (lower/delay.rs `hv_delread_apply`): every message is taken, so every control edge makes
/// it a target.
pub fn q_delread_target(p: &Patch, n: &Node) -> bool {
    let ins = || {
        p.edges.iter().filter(|e| {
            e.dst_node == n.index && e.dst_inlet == InletIdx::new(0) && pd_ctl_edge(p, e)
        })
    };
    n.kind == NodeKind::Object
        && n.name == "delread~"
        && ins().next().is_some()
        && (p.compat.rules().signal_inlet_rule() == SignalInletRule::Hvcc
            || ins().all(|e| {
                p.node(e.src_node)
                    .map(|s| delread_msg_ok(p, s))
                    .unwrap_or(true)
            }))
}

/// hvcc mode: the delay in ms a queue-driven `delread~`'s cell holds before any float, its `[* $2]`'s creation
/// argument (the lowering refuses a `delread~` without a positive one, lower/delay.rs `delay_args`).
fn hv_delread_ms0(n: &Node) -> f32 {
    match n.args.get(1) {
        Some(super::Arg::Num(x)) => *x as f32,
        _ => 0.0,
    }
}

/// A box a queue-driven `delread~` may take messages from: anything but a message box with a constant part that is
/// no float (a number, `float` / `list` then a number, or a `$k` are taken). Read in the pd modes only, so a number is
/// Pd's float atom ([`pd_float_text`]: `inf` and `+5` are symbols).
fn delread_msg_ok(p: &Patch, s: &Node) -> bool {
    if s.kind != NodeKind::Placeholder || s.name != "msg" {
        return true;
    }
    let Ok(sp) = super::msg::split_msg_in(p.compat, s) else {
        return true;
    };
    sp.local.iter().all(|part| {
        let atom_ok = |t: &str| t.starts_with('$') || pd_float_text(t).is_some();
        match part.first().map(String::as_str) {
            None | Some("bang") => false,
            Some("float") | Some("list") => part.get(1).map(|t| atom_ok(t)).unwrap_or(false),
            Some(t) => atom_ok(t),
        }
    })
}

/// Why a message into a queue-driven `delread~` is not lowered: Pd's `delread~` has a float method only (a symbol or
/// a message whose first atom is not a float posts an error in Pd).
pub const PD_DELREAD_MSG_REFUSAL: &str =
    "a message other than a float into `delread~`'s delay-time inlet is not supported in libpd / pdlang mode \
     (Pd's delread~ has a float method only)";

/// A libpd / pdlang-mode signal table object that a
/// constant `set NAME` re-targets — a `tabread~` / `tabread4~` reader or a `tabwrite~` writer — i.e. a `set` message
/// box ([`pd_sigset_box`]) is wired to its inlet 0. For a reader every control edge into it must be such a box (a
/// reader takes nothing else into inlet 0); a writer also takes `bang` / `start` / `stop`, so it needs only one such
/// box. The queue gives it one selector cell (0 its own table, `k + 1` its candidate `k`, [`pd_tab_set_names_rt`]' order
/// without its own table), stored with the `tabosc4~` phase cells in `QueuePlan::tabo_cells` (a node is one class: no
/// node has both); the signal side uses it every sample (lower/eval/tabsig.rs `tabsig_read_sel` / `tabw_sample`).
/// hvcc mode: never.
pub fn q_tabsel_target(p: &Patch, n: &Node) -> bool {
    if !(p.compat.rules().table_model() == TableModel::Pd && n.kind == NodeKind::Object) {
        return false;
    }
    let is_set_box = |e: &Edge| {
        e.dst_inlet == InletIdx::new(0)
            && p.node(e.src_node)
                .map(|s| pd_sigset_box(p, s))
                .unwrap_or(false)
    };
    if n.name == "tabwrite~" {
        // A `tabwrite~` re-targeted by at least one `set` box on inlet 0 (its other edges are its
        // commands, checked by the writer path). A `set` box naming no real alternative table (an invalid or own-only
        // name) is not a re-target: it falls through to the writer path's existing `set` refusal.
        // A run-time `set $k` re-targets it too (`pd_tab_set_names_rt`: `rt` true, or more than one
        // name).
        let has_box = p
            .edges
            .iter()
            .any(|e| e.dst_node == n.index && pd_ctl_edge(p, e) && is_set_box(e));
        return has_box
            && pd_tab_set_names_rt(p, n, &|_| true, false)
                .map(|(v, rt)| rt || v.len() > 1)
                .unwrap_or(false);
    }
    if matches!(n.name.as_str(), "tabread~" | "tabread4~") {
        let mut saw = false;
        for e in p
            .edges
            .iter()
            .filter(|e| e.dst_node == n.index && pd_ctl_edge(p, e))
        {
            saw = true;
            if !is_set_box(e) {
                return false;
            }
        }
        return saw;
    }
    false
}

/// A message whose first atom is a symbol into a pd-mode `tabosc4~`'s phase inlet (Pd's
/// float inlet: "inlet: expected 'float'" / bad arguments for ft1).
pub const PD_TABO_MSG_REFUSAL: &str =
    "`tabosc4~`'s phase inlet takes a float in libpd / pdlang mode (Pd's tabosc4_tilde_ft1; a symbol message is not \
     supported)";

/// A `set` message into a pd-mode `tabplay~` (Pd's tabplay_tilde_set, a table named at run
/// time) is not lowered.
pub const PD_TABPLAY_SET_REFUSAL: &str =
    "a `set` message into `tabplay~` (Pd's tabplay_tilde_set, a table named at run time) is not supported in \
     libpd / pdlang mode";

/// Any other message into a pd-mode `tabplay~` (Pd answers "no method").
pub const PD_TABPLAY_MSG_REFUSAL: &str =
    "`tabplay~` takes `bang`, a float, a list `ONSET LENGTH` and `stop` in libpd / pdlang mode (other messages are \
     not supported)";

/// A `set` message into a pd-mode `tabwrite~` (Pd's `tabwrite_tilde_set`: a table named at
/// run time) is not lowered.
pub(crate) const PD_TABW_SET_REFUSAL: &str =
    "a `set` message into `tabwrite~` (Pd's tabwrite_tilde_set, a table named at run time) is not supported in \
     libpd / pdlang mode";

/// A float into a pd-mode `tabwrite~`'s signal inlet (Pd's scalar input, `x_f`, which the
/// writer records while no signal is connected) is not lowered.
pub(crate) const PD_TABW_FLOAT_REFUSAL: &str =
    "a float into `tabwrite~`'s signal inlet (Pd's scalar input) is not supported in libpd / pdlang mode";

/// Any other message into a pd-mode `tabwrite~` (Pd answers "no method").
pub(crate) const PD_TABW_MSG_REFUSAL: &str =
    "`tabwrite~` takes `bang`, `start [ONSET]` and `stop` in libpd / pdlang mode (other messages are not supported)";
