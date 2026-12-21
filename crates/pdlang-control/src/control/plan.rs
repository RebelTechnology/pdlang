//! Building the `ControlPlan` (static, timed, sig->ctl and queue paths) and its shared helpers.

use super::hvinit::{order_init_code, pd_init_order};
use super::pdctlline::LINE_TICKS_REFUSAL;
#[cfg(test)]
use super::range::RANGE_SWITCH_TEST;
use super::sim::MAX_LINE_DISPATCHES;
use super::symvals::text::{text_line_cap, with_text_line_cap};
use super::{
    augment_remote, binop_always_stateful, binop_arg, binop_arg_mode, binop_arg_warning,
    binop_inlet_is_mixed, binop_mix_refusal, binop_of_mode, bng_names_empty, build_queue, bus_name,
    bus_name_in, c63_queue_entry, c63_vcf_only_entry, c64_queue_entry, c_float_literal, cerr,
    check_expr_boxes, check_hvcc_rejects, check_lowered_classes_env, check_lowered_classes_opts,
    check_self_rearming, check_sig_subpatch, coded_as, coupled_queue_eligible_c62, del_args,
    expand_values, explore_timed, extern_decl, first_coupling_failure, has_host_param, has_sigctl,
    host_params, host_send_of, iemgui_init_value, init_class, init_priority, is_ctl_supported_m,
    is_engaging, is_hv_init_recv, is_list_store, is_midi_in_obj, is_midi_in_recv, is_midi_out_obj,
    is_new_queue_refusal, is_new_timed_refusal, is_pd_array_box, is_pd_value_box, is_recv_obj,
    is_send_obj, is_signal_obj, is_table_obj, is_value_obj, list_fed_inlets, lower_hv_init,
    midi_decoupled, mixed_binop_inlet, observable_values, order_init, param_coupling_ok_c62,
    param_coupling_ok_c67, param_signal_refusal_with, pd_array_shape_refusal, pd_ctl_edge,
    pd_ctl_outlet, pd_tgl_nonzero, pd_value_shape_refusal, pipe_arg_ms, plain_host_recvs_all,
    print_label, print_only_nodes, q_bang_node, q_biquad_target, q_bp_target, q_delread_target,
    q_hv_tabw_target, q_line_target, q_lop_target, q_osc_phase_target, q_phasor_target,
    q_print_class, q_sig_target, q_snap_node, q_tabosc_target, q_tabplay_target, q_tabsel_target,
    q_tabw_target, q_vcf_target, q_vsnap_class, queue_plan_with_signal_cells, queue_refuses,
    random_seed_map, raw_reaches_signal, reaches_signal, recv_bound, recv_label, refused_reason_m,
    snapshot_signal_order, static_ls_artifact, symhash_rewrite, table_defs, tabplay_done_outlet,
    thr_args, timed_eligible, timed_ms_ok_m, trigger_casts, trigger_casts_s, trigger_s_to_print,
    unop_of_mode, uses_control_tables, Arg, ControlPlan, CtlOp, Dispatch, Edge, HashMap, HashSet,
    HostLess, InitRx, MAtom, Node, NodeKind, Patch, PdTicks, PhasorMode, SigCtl, Sim, TState,
    TableDef, ThrPlan, C52_NEW, CTL_STACK_BYTES, GUI_GEN_TAG, HOST_RECV_SIGNAL_REFUSAL,
    HVCC_REJECTS, HV_CAST_B, HV_TABREAD_REFUSAL, LIB_LOADBANG_TIE_REFUSAL, LOADBANG_1000_REFUSAL,
    MAX_DEPTH, MAX_DISPATCHES, MIDI_OUT_SIGNAL_REFUSAL, MIDI_RECV_SIGNAL_REFUSAL,
    MIDI_SEND_SIGNAL_REFUSAL, MIDI_SIGNAL_REFUSAL, NESTED_INDEX_BASE, PD_TABLIST_INDEX_REFUSAL,
    PD_TABLIST_ORDER_REFUSAL, PD_TABLIST_READ_REFUSAL, PD_TABLIST_RUNTIME_REFUSAL, PD_VCOMMON,
    SEQ_REFUSAL, SIGCTL_ARGS_REFUSAL, SIGCTL_INLET_REFUSAL, SIGCTL_LET_ORDER_REFUSAL,
    SIGCTL_LET_ORDER_REFUSAL_PD, SIGCTL_MANY_REFUSAL, SIGCTL_MANY_REFUSAL_PD,
    SIGCTL_THR_OUT_REFUSAL, STATIC_RUNTIME_TIMED_REFUSAL, TIMED_INLET_REFUSAL, TIMED_QUEUE_REFUSAL,
    TIMED_TIMER_ARGS, VCF_Q_STATIC_REFUSAL,
};
use pdlang_front::compat::{
    ArithRules, ClassModel, Clock, GraphRules, MessageRules, OrderRules, RefusalText, RouteRules,
    TableModel,
};
use pdlang_front::diag;
use pdlang_front::diag::{Code, Diag};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;

/// What `build_mode_core`'s prescan (the engagement gate, the class
/// refusals and the value-object expansion) hands to the later phases. `exp` is the expanded patch
/// the rest of the build reads (the original `patch` is not read after this).
struct BmcPre {
    exp: Patch,
    origin: HashMap<usize, usize>,
    syn_origin: HashMap<usize, (usize, String)>,
    rand_init: HashMap<usize, u32>,
    defs: Vec<TableDef>,
    sigctl: bool,
    init_bound0: usize,
    /// The user's value objects `observable_values` kept only because they reach a signal object.
    lifted: HashSet<usize>,
    /// The static schedule models a pd-mode control `line` (`Sim::line_static`).
    line_static: bool,
}

/// The `-Wunsent-receive` warning's parenthesis for a receive the static schedule keeps inert: the receive has no
/// outgoing connection (hvcc removes it), or a box that can send to a run-time-chosen name keeps "no sender"
/// unproven. Where the run-time queue refused the patch, [`unsent_queue_refuses`] replaces it.
const UNSENT_QUEUE_NOT_TAKEN: &str = "(the run-time control queue does not take it)";

/// The `-Wunsent-receive` parenthesis naming the queue's refusal `cause` (its box first, its `control: ` stage
/// prefix dropped).
fn unsent_queue_refuses(cause: &str) -> String {
    format!(
        "(the run-time control queue refuses this patch: {})",
        cause.strip_prefix("control: ").unwrap_or(cause)
    )
}

/// The `-Wunsent-receive` warning for receive `i` of `name` that never fires, `why` its parenthesis. A GUI's
/// generated receive names the GUI box (desugar_gui's body tag).
fn unsent_receive_warning(patch: &Patch, i: usize, name: &str, why: &str) -> super::Warning {
    let (cls, at) = recv_label(patch, i);
    super::Warning::new(
        super::warn::UNSENT_RECEIVE,
        at.parse().ok().map(NodeId::from_untyped),
        format!(
            "control: `{}` (node {}): receive `{}` has no in-patch sender and is not lowered as a host receiver in \
             this patch {}, so it never fires",
            cls, at, name, why
        ),
    )
    .about(&cls)
}

/// The `-Wunsent-receive` warnings, naming the queue's refusal `cause`, for the host receivers of `hostless`
/// ([`plain_host_recvs_all`]) nothing sends to that `have` holds no such warning for: the run-time queue refused the
/// patch, so a plan of the static family keeps them inert.
fn unsent_recv_warnings(
    patch: &Patch,
    hostless: &[(usize, String, bool)],
    have: &[super::Warning],
    cause: &str,
) -> Vec<super::Warning> {
    let why = unsent_queue_refuses(cause);
    hostless
        .iter()
        .filter(|(_, _, sent)| !*sent)
        .filter_map(|(i, name, _)| {
            let w = unsent_receive_warning(patch, *i, name, &why);
            let said = format!("receive `{}` ", name);
            let had = have.iter().any(|h| {
                h.name == super::warn::UNSENT_RECEIVE && h.node == w.node && h.text.contains(&said)
            });
            (!had).then_some(w)
        })
        .collect()
}

thread_local! {
    /// The warnings of a build that returns no plan (`Ok(None)`), which has no `warnings` to carry them: set on the
    /// control-plan thread, emitted by [`ControlPlan::build`] on the caller's.
    static INERT_RECV_WARNINGS: std::cell::RefCell<Vec<super::Warning>> = const { std::cell::RefCell::new(Vec::new()) };
    /// The verdict of the second build `build_on_stack` runs (the one modelling the lifted classes) after the first
    /// refused: `Some(Ok(()))` when it built the patch, `Some(Err(text))` with its own refusal, `None` when it did
    /// not run. Set on the control-plan thread, then on the caller's by [`ControlPlan::build`], where
    /// [`ControlPlan::take_lift_verdict`] reads it.
    static LIFT_VERDICT: std::cell::RefCell<Option<Result<(), Diag>>> = const { std::cell::RefCell::new(None) };
    /// Set while [`ControlPlan::pd_value_static_plan`] runs its trial build of a libpd / pdlang-mode `value` patch:
    /// the trial takes the routes a patch with no `value` box takes.
    static VALUE_STATIC_TRIAL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

impl ControlPlan {
    /// Build the static schedule for `patch`. `Ok(None)`: the patch has no
    /// control at all (no msg / loadbang / t / del / bng / line~ and no edge into
    /// a phasor~) — every such patch is lowered exactly as before. A warning about such a patch is emitted
    /// ([`super::warn::emit`]) here.
    pub fn build(patch: &Patch) -> Result<Option<ControlPlan>, Diag> {
        // Deep (finite) synchronous message recursion is simulated on a thread with
        // a large stack (MAX_DEPTH_SIM); the result is the same as on the caller's thread.
        // A unit test's per-thread Rule I switch follows the build onto that thread.
        // The synchronous-loop override follows the same way (`None` = the real default, loop on).
        #[cfg(test)]
        let sw = RANGE_SWITCH_TEST.with(|c| c.get());
        #[cfg(test)]
        let loops = super::build_queue::LOOPS_TEST.with(|c| c.get());
        #[cfg(test)]
        let bang_fail = super::build_queue::HOST_BANG_FAIL_TEST.with(|c| c.borrow().clone());
        // The written-text line capacity (`--text-line-cap`) and the pd-mode delay pool cap (`--max-pending-messages`)
        // are per-thread settings too: they follow the build.
        // So are the set of receives exposed to the host (`--host-receive`) and the host message kinds
        // (`--host-atoms`), and the host ABI's sizes (`--max-host-pending`, ...).
        let cap = text_line_cap();
        let pool_cap = super::pd_delay_slots_max();
        // The pd modes' limit on nested outlet calls (`--max-message-depth`) follows the build the same way.
        let depth = super::qsim::pd_stackiter();
        let exposed = super::host_receives();
        let atoms = super::host_atoms();
        let host_opts = super::host_opts();
        // The compile's loaded external descriptors (`--ext-path`) are the caller thread's too.
        let ext = super::ext::ext_registry();
        let body = move || {
            #[cfg(test)]
            RANGE_SWITCH_TEST.with(|c| c.set(sw));
            #[cfg(test)]
            super::build_queue::LOOPS_TEST.with(|c| c.set(loops));
            #[cfg(test)]
            super::build_queue::HOST_BANG_FAIL_TEST.with(|c| *c.borrow_mut() = bang_fail);
            INERT_RECV_WARNINGS.with(|c| c.take());
            LIFT_VERDICT.with(|c| c.take());
            let r = with_text_line_cap(cap, || {
                super::with_max_pending_messages(pool_cap, || {
                    super::with_host_receives(exposed, || {
                        super::with_host_atoms(atoms, || {
                            super::with_host_opts(host_opts, || {
                                super::with_max_message_depth(depth, || {
                                    super::ext::with_ext_registry(ext, || {
                                        Self::build_on_stack(patch)
                                            .map_err(|e| Self::pd_garray_method_err(patch, e))
                                            .and_then(|p| Self::check_pd_table_lists(patch, p))
                                            .or_else(|e| Self::queue_fallback(patch, e))
                                    })
                                })
                            })
                        })
                    })
                })
            });
            let lift = LIFT_VERDICT.with(|c| c.take());
            (r, INERT_RECV_WARNINGS.with(|c| c.take()), lift)
        };
        // A wasm host built without threads cannot spawn one: there the build runs on the main stack, which the
        // wasm link sizes (`-sSTACK_SIZE`, research/wasm-compiler/build.sh). Every other target spawns the thread.
        #[cfg(target_family = "wasm")]
        let started: Result<
            (
                Result<Option<ControlPlan>, Diag>,
                Vec<super::Warning>,
                Option<Result<(), Diag>>,
            ),
            Diag,
        > = Ok(body());
        #[cfg(not(target_family = "wasm"))]
        let started = std::thread::scope(|s| {
            match std::thread::Builder::new()
                .stack_size(CTL_STACK_BYTES)
                .spawn_scoped(s, body)
            {
                Ok(h) => Ok(h.join().unwrap_or_else(|p| std::panic::resume_unwind(p))),
                Err(e) => Err(diag!(
                    "control: could not start the control-plan thread: {}",
                    e
                )),
            }
        });
        LIFT_VERDICT.with(|c| c.take());
        started.and_then(|(r, inert, lift)| {
            LIFT_VERDICT.with(|c| *c.borrow_mut() = lift);
            // The warnings of a build with no plan to carry them go out on the caller's thread, where the driver
            // collects its warnings.
            if matches!(r, Ok(None)) {
                inert.into_iter().for_each(super::warn::emit);
            }
            r.map_err(|e| with_send_parts(patch, e)).map(|p| {
                // hvcc's warning for each non-number binop arg
                // (lowered with k = 0), first, in node order.
                p.map(|mut p| {
                    let mut w: Vec<super::Warning> =
                        patch.nodes.iter().filter_map(binop_arg_warning).collect();
                    w.append(&mut p.warnings);
                    p.warnings = w;
                    p
                })
            })
        })
    }

    /// Under libpd / pdlang a list sent to a table's name is Pd's
    /// `garray_list`. The run-time queue folds a list of constants at load and refuses every other form
    /// (PD_TABLIST_*), but several entries fall back to another path when the queue refuses (a host receiver
    /// then never fires, with a warning that does not name the cause). So a patch that sends to a table's name
    /// gets the queue's table-list refusal as ITS diagnostic, whatever path built it. Every other patch, and hvcc
    /// mode, is unchanged.
    fn check_pd_table_lists(
        patch: &Patch,
        plan: Option<ControlPlan>,
    ) -> Result<Option<ControlPlan>, Diag> {
        if patch.compat.rules().table_model() == TableModel::Hvcc || !uses_control_tables(patch) {
            return Ok(plan);
        }
        if !pd_sends_to_table(patch) {
            return Ok(plan);
        }
        match build_queue(patch) {
            Err(e)
                if [
                    PD_TABLIST_RUNTIME_REFUSAL,
                    PD_TABLIST_ORDER_REFUSAL,
                    PD_TABLIST_INDEX_REFUSAL,
                    PD_TABLIST_READ_REFUSAL,
                    // Pd's other `garray` methods (prims.rs): `const` and the refused selectors.
                    super::PD_GARRAY_METHOD_WHY,
                    super::PD_TABCONST_ARG_REFUSAL,
                    super::PD_TABCONST_RUNTIME_WHY,
                ]
                .iter()
                .any(|w| e.text().contains(w)) =>
            {
                Err(e)
            }
            _ => Ok(plan),
        }
    }

    /// libpd / pdlang mode, the last step of [`Self::build`]: a refusal `e` that is a box's class-level refusal
    /// ([`class_level_refusal`]) is built on the run-time control queue, with a [`super::warn::QUEUE_FALLBACK`]
    /// warning at that box, when the build modelling the lifted classes did not run or refused with a class-level
    /// text too. A refusal of its own cause, about a message the queue handles otherwise than Pd, keeps the patch
    /// refused, unless its box is on the way of a message Pd's `sig~` has no method for ([`pd_sig_posts`]): there the
    /// queue drops the message where Pd posts the error, and the warning names Pd's post, as it does for every such
    /// message the patch sends. The class check runs first, as at the other queue entries, and its refusal keeps
    /// `e`; the queue's refusal is appended to `e`. hvcc mode and every other refusal are unchanged.
    fn queue_fallback(patch: &Patch, e: Diag) -> Result<Option<ControlPlan>, Diag> {
        if patch.compat.rules().route_rules() != RouteRules::Pd {
            return Err(e);
        }
        let Some(reason) = class_level_refusal(e.text()) else {
            return Err(e);
        };
        let lift_ok = LIFT_VERDICT.with(|c| match &*c.borrow() {
            None | Some(Ok(())) => true,
            Some(Err(le)) => class_level_refusal(le.text()).is_some(),
        });
        let sig_posts = pd_sig_posts(patch);
        let lift_ok = lift_ok
            || LIFT_VERDICT.with(|c| match &*c.borrow() {
                Some(Err(le)) => sig_posts
                    .iter()
                    .any(|p| p.explains(patch, lift_refused_node(le))),
                _ => false,
            });
        if !lift_ok || check_lowered_classes_opts(patch, true).is_err() {
            return Err(e);
        }
        let q = match build_queue(patch) {
            Ok(q) => q,
            Err(qe) => return Err(queue_refuses(e, qe)),
        };
        let head = &e.text()[..e.text().len() - reason.len()];
        let node = head
            .rsplit_once("(node ")
            .and_then(|(_, n)| n.split_once(')'))
            .and_then(|(n, _)| n.parse().ok())
            .map(NodeId::from_untyped);
        let mut posts: Vec<&str> = Vec::new();
        for p in sig_posts.iter().flat_map(|p| p.posts.iter()) {
            if !posts.contains(&p.as_str()) {
                posts.push(p);
            }
        }
        let posted = if posts.is_empty() {
            String::new()
        } else {
            let each: Vec<String> = posts
                .iter()
                .map(|s| format!("`sig~: no method for '{}'`", s))
                .collect();
            format!(
                "; Pd posts {} here; the queue drops the message",
                each.join(" and ")
            )
        };
        let mut plan = queue_plan_with_signal_cells(patch, q);
        // The refusal's box and the expansion it may be a node of are the warning's: its text keeps the
        // refusal's head and its `(inside ...)` note.
        plan.warnings.push(super::Warning {
            class: e.class.clone(),
            inside: e.inside().map(|(m, x)| (m, x.into())),
            ..super::Warning::new(
                super::warn::QUEUE_FALLBACK,
                node,
                format!(
                    "{}built on the run-time control queue: {}{}",
                    head, reason, posted
                ),
            )
        });
        Ok(Some(plan))
    }

    /// A patch that no route builds and that sends a `garray` method message to a table's name: the queue's refusal
    /// of that message (prims.rs, "Pd's `garray` method messages") when it has one, so the diagnostic names the
    /// selector rather than the first refusal of the route the patch took; else the route's refusal `e`.
    fn pd_garray_method_err(patch: &Patch, e: Diag) -> Diag {
        if patch.compat.rules().table_model() == TableModel::Hvcc
            || !uses_control_tables(patch)
            || !pd_sends_to_table(patch)
        {
            return e;
        }
        match build_queue(patch) {
            Err(q)
                if [
                    super::PD_GARRAY_METHOD_WHY,
                    super::PD_TABCONST_ARG_REFUSAL,
                    super::PD_TABCONST_RUNTIME_WHY,
                ]
                .iter()
                .any(|w| q.text().contains(w)) =>
            {
                q
            }
            _ => e,
        }
    }

    /// The plan of every route. A patch no route takes is built once more with the static schedule modelling the
    /// `SIGNAL_LIFTED_VALUE_CLASSES` objects that reach a signal object: what builds that way is lifted, and every
    /// patch that still fails reports the refusal of the first build, so no refusal's text moves and no patch a route
    /// took before takes another. The one exception is a modelled control `line` ramp past the schedule's dispatch
    /// bound ([`LINE_TICKS_REFUSAL`]): the second build's refusal names that limit, so it is reported.
    /// The second build's own verdict is kept for [`Self::take_lift_verdict`] (set after each build, so a nested
    /// `build` of a desugaring trial leaves no verdict of its own).
    fn build_on_stack(patch: &Patch) -> Result<Option<ControlPlan>, Diag> {
        let first = Self::build_on_stack_lift(patch, false);
        if first.is_ok() {
            LIFT_VERDICT.with(|c| c.take());
        }
        first.or_else(|e| {
            let r = Self::build_on_stack_lift(patch, true);
            let verdict = r.as_ref().map(|_| ()).map_err(|le| le.clone());
            LIFT_VERDICT.with(|c| *c.borrow_mut() = Some(verdict));
            r.map_err(|le| if le.is("LINE_TICKS_REFUSAL") { le } else { e })
        })
    }

    /// Measurement only (`pdlang dev route`): the verdict of the second build of the last [`Self::build`] on this
    /// thread, the one modelling the `SIGNAL_LIFTED_VALUE_CLASSES` objects, which runs only when the first build
    /// refused the patch: `None` when it did not run, `Some(Ok(()))` when it built the patch (its plan is the one
    /// `build` returned), else `Some(Err(text))`, its own refusal in the words `build` reports a refusal in, which
    /// `build` does not report unless it names [`LINE_TICKS_REFUSAL`]. Taking it clears it.
    pub fn take_lift_verdict() -> Option<Result<(), Diag>> {
        LIFT_VERDICT.with(|c| c.take())
    }

    /// The static-schedule plan of a libpd / pdlang-mode patch with a `value` box, or `None` when the patch takes the
    /// run-time queue: [`Self::build_on_stack_lift`] once more, on the build modelling the lifted classes (each
    /// `value` name's float among them, `Sim`'s `pd_values`), taking the routes a patch with no `value` box takes.
    /// Only a plan of the static loadbang schedule is taken: a patch that trial refuses, builds with no plan, or
    /// sends to another route (a run-time input into the chain: a `metro`, a host receive, ...) keeps the queue
    /// and its texts. The warnings the trial left for a plan-less build are dropped with it.
    fn pd_value_static_plan(patch: &Patch) -> Option<ControlPlan> {
        let inert = INERT_RECV_WARNINGS.with(|c| c.borrow().clone());
        VALUE_STATIC_TRIAL.with(|c| c.set(true));
        let r = Self::build_on_stack_lift(patch, true);
        VALUE_STATIC_TRIAL.with(|c| c.set(false));
        match r {
            Ok(Some(p)) if p.queue.is_none() && p.timed.is_none() => Some(p),
            _ => {
                INERT_RECV_WARNINGS.with(|c| *c.borrow_mut() = inert);
                None
            }
        }
    }

    fn build_on_stack_lift(patch: &Patch, lift: bool) -> Result<Option<ControlPlan>, Diag> {
        // A user `[r __hv_init]` is an init receiver. This rewrite into a marked
        // loadbang node (hvinit::lower_hv_init) is load-bearing here, NOT a no-op: `ControlPlan::build`
        // is also called on a raw parsed patch (control::tests, driver::diag), which has not been
        // through lower's `front_end_passes`; without this the receiver never fires (the
        // hvinit_tests fail: a `[r __hv_init]` gives [] instead of its bang).
        // On the graph path the patch has had it applied once already, and lower_hv_init is
        // idempotent (lower_hv_init_is_idempotent_on_corpus), so the re-run is a safe second pass.
        let lowered = lower_hv_init(patch)?;
        let patch = &lowered;
        // A `--random-seed` list longer than the patch's `random` boxes is a user error on every route, so
        // its count error is reported before any route's own refusal. Only run it when the patch has a
        // `random` box, so a patch with none keeps building as before. The map is rebuilt later where a route
        // needs it; a valid or absent list makes this a no-op.
        if patch
            .nodes
            .iter()
            .any(|n| n.kind == NodeKind::Object && n.name == "random")
        {
            random_seed_map(patch)?;
        }
        // Shapes hvcc itself rejects at generation (its expect-error
        // vectors) are refused first, naming hvcc's cause.
        check_hvcc_rejects(patch)?;
        // Every control `expr` box parses, type-checks and is connected
        // within its inlets / outlets (its diagnostics come first, whatever path takes the patch).
        check_expr_boxes(patch)?;
        // libpd / pdlang mode refuses the Pd clock units it does not model (a
        // creation tempo / unit other than 1 ms, a `tempo` message) on every path, before any path drops them.
        check_pd_clock_units(patch)?;
        // The signal sub-patch shapes S5 does not lower, each with its cause.
        check_sig_subpatch(patch)?;
        // A sub-patch `inlet~` the front end kept (pdparse::splice_child): a message into
        // one with no signal connection and a connected left outlet.
        if let Some(n) = patch.nodes.iter().find(|n| {
            n.kind == NodeKind::Object && n.name == "inlet~" && patch.nesting.contains_key(&n.index)
        }) {
            let (why, id) = if patch.compat.rules().refusal_text() == RefusalText::PdMode {
                (SIGCTL_LET_ORDER_REFUSAL_PD, "SIGCTL_LET_ORDER_REFUSAL_PD")
            } else {
                (SIGCTL_LET_ORDER_REFUSAL, "SIGCTL_LET_ORDER_REFUSAL")
            };
            return Err(cerr::<Diag>(n, why).code(Code::HvccGraph).id(id));
        }
        // In a patch that uses control tables, every table declaration is checked as
        // hvcc builds it (a second table of one name, an `@hv_table` name that is not
        // [A-Za-z0-9_]+, a non-finite `#A` value are refused even where nothing reads that
        // table). A patch without a `tabread` / `tabwrite` / `#X array` is unchanged (its
        // `table` objects keep their earlier checks: every box lowered, neutral or refused, a bare vd~ table's).
        if uses_control_tables(patch) {
            table_defs(patch)?;
        }
        // A pd-mode `tabplay~`'s connected right outlet (Pd's done bang) is refused by name
        // before any route reads its edge as a signal edge. The right outlet is lowered
        // (a control outlet, `pd_ctl_outlet`); a connection from an outlet past it is refused.
        if patch.compat.rules().graph_rules() == GraphRules::Pd {
            if let Some(e) = patch.edges.iter().find(|e| {
                e.src_outlet > OutletIdx::new(1)
                    && patch
                        .node(e.src_node)
                        .map(|s| s.kind == NodeKind::Object && s.name == "tabplay~")
                        .unwrap_or(false)
            }) {
                let s = patch.node(e.src_node).expect("the edge's source");
                return Err(cerr(
                    s,
                    &format!(
                        "outlet {} into node {}: out of its range (Pd's tabplay~ has two outlets)",
                        e.src_outlet, e.dst_node
                    ),
                ));
            }
            // A pd-mode `makefilename` whose argument or format is refused, before any route.
            if let Some((n, why)) =
                super::symvals::makefilename::pd_mkfn_shape_refusal(&patch.nodes)
            {
                return Err(cerr(n, why));
            }
            // And an ELSE `format` whose argument or format is refused.
            if let Some((n, why)) = super::elseformat::pd_format_shape_refusal(&patch.nodes) {
                return Err(cerr(n, why));
            }
        }
        // A libpd / pdlang-mode patch whose `tabwrite~` takes messages goes to the
        // run-time queue on every control route (a loadbang chain is folded at load there, a `metro` / host receive
        // runs at run time): the static schedule has no `tabwrite~` target.
        // A message-driven `tabplay~` too.
        // And a `tabosc4~` whose phase inlet takes messages.
        // And a `delread~` whose delay-time inlet takes messages (its delay and pending flag live in queue cells).
        if patch.compat.rules().route_rules() == RouteRules::Pd
            && patch.nodes.iter().any(|n| {
                q_tabw_target(patch, n)
                    || q_tabplay_target(patch, n)
                    || q_tabosc_target(patch, n)
                    || q_delread_target(patch, n)
                    || q_tabsel_target(patch, n)
            })
        {
            return tabw_queue_plan(patch);
        }
        // An hvcc-mode patch whose `tabwrite~` takes messages goes to the
        // run-time queue on every control route too (hvcc's libs/pd/tabwrite~.pd is control objects, a `__delay` and
        // `__tabwrite_stoppable~f`, all run from hvcc's one message queue): no earlier hvcc-mode plan had one (the
        // class was refused).
        if patch.compat.rules().route_rules() == RouteRules::Hvcc
            && patch
                .nodes
                .iter()
                .any(|n| q_hv_tabw_target(patch, n) || q_tabplay_target(patch, n))
        {
            return hv_tabw_queue_plan(patch);
        }
        // A libpd / pdlang-mode patch with a `value` / `v` box (or its generated `vcommon`) builds on the static
        // loadbang schedule when the build modelling the lifted classes, which models each name's float, takes it on
        // the route a patch with no `value` box takes ([`Self::pd_value_static_plan`]); otherwise it goes to the
        // run-time queue on every control route (its shared per-name cell lives there). A box's shape refusal (no
        // name, its arguments, inlet 1) comes first, naming `value`.
        if patch.compat.rules().route_rules() == RouteRules::Pd
            && !VALUE_STATIC_TRIAL.with(|c| c.get())
            && patch
                .nodes
                .iter()
                .any(|n| is_pd_value_box(n) || (n.kind == NodeKind::Object && n.name == PD_VCOMMON))
        {
            if let Some((n, why)) = patch
                .nodes
                .iter()
                .filter(|n| !super::symvals::is_pd_value_switch(patch, n))
                .find_map(|n| pd_value_shape_refusal(patch, n).map(|w| (n, w)))
            {
                return Err(cerr(n, why));
            }
            if let Some(p) = Self::pd_value_static_plan(patch) {
                return Ok(Some(p));
            }
            return tabw_queue_plan(patch);
        }
        // A libpd / pdlang-mode patch with an `array` box goes to the run-time queue on
        // every control route too (its range operations keep `x_onset` / `x_n` there); each box's shape refusal (its
        // subcommand, arguments, table and connections) comes first, naming `array <subcommand>`.
        if patch.compat.rules().route_rules() == RouteRules::Pd
            && patch.nodes.iter().any(is_pd_array_box)
        {
            if let Some((n, why)) = pd_array_shape_refusal(patch) {
                return Err(coded_as(cerr(n, why.text()), &why));
            }
            return tabw_queue_plan(patch);
        }
        // A libpd / pdlang-mode patch with a `text` box goes to the run-time queue too (its readers' lookups are
        // queue dispatches, symvals/text.rs); each box's shape refusal comes first.
        if patch.compat.rules().route_rules() == RouteRules::Pd
            && patch.nodes.iter().any(super::symvals::text::is_pd_text_box)
        {
            if let Some((n, why)) = super::symvals::text::pd_text_shape_refusal(patch) {
                return Err(coded_as(cerr(n, why.text()), &why));
            }
            return tabw_queue_plan(patch);
        }
        // A libpd / pdlang-mode patch with a `vu` goes to the run-time queue too: its two state cells live there
        // (vu.rs).
        if patch.compat.rules().route_rules() == RouteRules::Pd
            && patch.nodes.iter().any(super::vu::is_pd_vu_box)
        {
            return tabw_queue_plan(patch);
        }
        // A libpd / pdlang-mode patch with a `bag` goes to the run-time queue too (its list lives in queue cells); a
        // box's creation-argument refusal comes first, naming `bag`.
        if patch.compat.rules().route_rules() == RouteRules::Pd
            && patch.nodes.iter().any(super::bag::is_pd_bag_box)
        {
            if let Some((n, why)) = patch
                .nodes
                .iter()
                .find_map(|n| super::bag::pd_bag_shape_refusal(n).map(|w| (n, w)))
            {
                return Err(cerr(n, why));
            }
            return tabw_queue_plan(patch);
        }
        // And one with a `poly` (its voices live in queue cells); a box's creation-argument refusal comes first.
        if patch.compat.rules().route_rules() == RouteRules::Pd
            && patch.nodes.iter().any(super::poly::is_pd_poly_box)
        {
            if let Some((n, why)) = patch
                .nodes
                .iter()
                .find_map(|n| super::poly::pd_poly_shape_refusal(n).map(|w| (n, w)))
            {
                return Err(cerr(n, why));
            }
            return tabw_queue_plan(patch);
        }
        // A libpd / pdlang-mode patch with a C external a message can call (`choice`, or an `avg~` a message edge
        // reaches) goes to the run-time queue too: a message into it is a method call of C code run by the externals runtime, and no
        // static schedule holds that (ext_q.rs). A box's creation arguments are checked first, naming the class.
        if patch.compat.rules().route_rules() == RouteRules::Pd
            && patch
                .nodes
                .iter()
                .any(|n| super::ext_q::is_pd_ext_target(patch, n))
        {
            super::ext_q::ext_boxes(patch)?;
            return tabw_queue_plan(patch);
        }
        // And a `samplerate~`: its output is the queue's run-time `(float) sr` (samplerate.rs).
        if patch.compat.rules().route_rules() == RouteRules::Pd
            && patch
                .nodes
                .iter()
                .any(super::samplerate::is_pd_samplerate_box)
        {
            return tabw_queue_plan(patch);
        }
        // And a host-loaded `soundfiler read` (soundfiler.rs `host_reads`): its outlets send what the host returns in
        // `pdlang_init`, values the static schedule (constants only) does not hold (docs/DESIGN-soundfiler.md 4).
        if patch.compat.rules().route_rules() == RouteRules::Pd
            && patch
                .nodes
                .iter()
                .any(|n| n.kind == NodeKind::Object && n.name == super::soundfiler::SF_HOST)
        {
            return tabw_queue_plan(patch);
        }
        // And a `bang~`: its per-tick clock is a queue kernel (`QueuePlan::bangs`), and no other route builds it.
        if patch.compat.rules().route_rules() == RouteRules::Pd
            && patch.nodes.iter().any(|n| q_bang_node(patch, n))
        {
            return tabw_queue_plan(patch);
        }
        // And a `vsnapshot~`: its block, its publish time and its bang are queue cells and a queue entry, and the static
        // schedule has none of them (the timed path lowers `snapshot~` only).
        if patch.compat.rules().route_rules() == RouteRules::Pd
            && patch.nodes.iter().any(|n| q_vsnap_class(patch, n))
        {
            return tabw_queue_plan(patch);
        }
        // And a `print~`: its count, stage and text are queue cells, and it posts from a signal-side kernel.
        if patch.compat.rules().route_rules() == RouteRules::Pd
            && patch.nodes.iter().any(|n| q_print_class(patch, n))
        {
            return tabw_queue_plan(patch);
        }
        // So does a libpd / pdlang-mode patch with a `makefilename`, even one fed only by constant loadbang messages:
        // the static schedule carries floats and constant symbols only, a made symbol is an id of the queue's table
        // (symvals/makefilename.rs).
        if patch.compat.rules().route_rules() == RouteRules::Pd
            && patch
                .nodes
                .iter()
                .any(super::symvals::makefilename::is_pd_mkfn_box)
        {
            return tabw_queue_plan(patch);
        }
        // And one with an ELSE `format`, for the same reason (elseformat.rs).
        if patch.compat.rules().route_rules() == RouteRules::Pd
            && patch.nodes.iter().any(super::elseformat::is_else_format)
        {
            return tabw_queue_plan(patch);
        }
        // And one with an ELSE `receiver` the loader kept (a box wired into it): its bound name is a queue cell the
        // queue's load pass sets (elsereceiver.rs).
        if patch.compat.rules().route_rules() == RouteRules::Pd
            && patch
                .nodes
                .iter()
                .any(super::elsereceiver::is_else_receiver)
        {
            return tabw_queue_plan(patch);
        }
        // So does one with a send-name switch (a nameless `send` with a connected right inlet, a `;` target `$k`, a
        // nameless `value`, an `array` name inlet): the queue switches on the name's id (symvals.rs). This fallthrough
        // comes AFTER the `array` / `text` / `makefilename` branches above: a name-switch patch that also has one of
        // those boxes must still run that box's own shape refusal, so its refusal names the box and not the switch.
        // The queue path is the same (`tabw_queue_plan`); only the branch a combined patch takes, and so the refusal
        // it reports, changes.
        if patch.compat.rules().route_rules() == RouteRules::Pd
            && super::symvals::pd_name_switches(patch)
        {
            return tabw_queue_plan(patch);
        }
        // So does one with a `line~` in a reblocked canvas (`pdline::line_block`): its ramp counts runs of the canvas
        // and steps in the region's run, which only the queue's cells (`QueuePlan::line_blocks`) carry.
        if patch.nodes.iter().any(|n| {
            n.kind == NodeKind::Object
                && n.name == "line~"
                && super::line_block(patch, n.index.untyped()).is_some()
        }) {
            return tabw_queue_plan(patch);
        }
        // So does a libpd / pdlang-mode patch with a control `tabwrite` (`QSim::pd_tab_q`:
        // a table written at run time lives in queue cells), or with a control `tabread` (Pd's index clamp,
        // `tabread_float`) in a patch that sends no list to a table's name: the static schedule has no table targets
        // ("tables are outside the static loadbang schedule"). A patch that does keeps its route (the loadbang
        // `garray_list` fold).
        // A control `tabread4` always goes to the queue (`QSim::pd_tab_q`; no other
        // route builds it).
        // So does one that sends `const` to a table something reads (`pd_const_tables`: the table is queue cells the
        // `const` fills at message time).
        if patch.compat.rules().route_rules() == RouteRules::Pd
            && (patch.nodes.iter().any(|n| {
                n.kind == NodeKind::Object
                    && (n.name == "tabwrite"
                        || n.name == "tabread4"
                        || (n.name == "tabread" && !pd_sends_to_table(patch)))
            }) || !super::pd_const_tables(patch).is_empty())
        {
            return tabw_queue_plan(patch);
        }
        // A patch with a MIDI input object is lowered on the run-time queue
        // path (its receives are host receivers), when its control part is decoupled from the
        // signal graph; every other patch keeps its path (no such object in any earlier row).
        // So is a patch with a MIDI OUTPUT object (its extern sends are
        // host output calls); no earlier row has one but r54_04.
        // So is a patch whose only MIDI input is a user receive of a MIDI input receiver name (hvcc's
        // receiver set keys on the names): on the static path the receive would be inert, which drops the host's
        // MIDI input.
        let m_in = patch.nodes.iter().find(|n| is_midi_in_obj(n));
        let r_in = patch.nodes.iter().find(|n| is_midi_in_recv(n));
        // So is a patch holding only a USER `[s __hv_<x>out @hv_param]` (no MIDI output object):
        // hvcc's generated function for that extern send calls the host's send hook first, whoever wrote the send
        // (quotes89 MO10), so it is the same host output call as an object's.
        let o_in = patch.nodes.iter().find(|n| is_midi_out_obj(n));
        let s_in = patch.nodes.iter().find(|n| host_send_of(n).is_some());
        if let Some(m) = m_in.or(r_in).or(o_in).or(s_in) {
            if !midi_decoupled(patch) {
                // A patch with a MIDI input object keeps the MIDI refusal text.
                let why = if m_in.is_some() {
                    (MIDI_SIGNAL_REFUSAL, "MIDI_SIGNAL_REFUSAL")
                } else if r_in.is_some() {
                    (MIDI_RECV_SIGNAL_REFUSAL, "MIDI_RECV_SIGNAL_REFUSAL")
                } else if o_in.is_some() {
                    (MIDI_OUT_SIGNAL_REFUSAL, "MIDI_OUT_SIGNAL_REFUSAL")
                } else {
                    (MIDI_SEND_SIGNAL_REFUSAL, "MIDI_SEND_SIGNAL_REFUSAL")
                };
                // Host MIDI messages are run-time queue messages like host parameters (hvcc has one scheduler
                // queue, dispatched per sample before that sample's signal
                // functions), so a MIDI patch whose control part meets the signal graph takes the host-parameter
                // path's signal coupling; a coupling that path does not lower is refused with its cause.
                return midi_signal_plan(patch, m, why, false);
            }
            return build_queue(patch).map(|q| {
                Some(ControlPlan {
                    queue: Some(q),
                    ..ControlPlan::default()
                })
            });
        }
        // A patch with a host parameter (an extern receive / send: `@hv_param`
        // / `@hv_event` / `@raw` / `@owl`) goes to the run-time queue path too, when its control part
        // is decoupled from the signal graph. hvcc's own errors on the declarations come first.
        if has_host_param(patch) {
            host_params(patch)?;
            // A parameter (or any run-time queue value) may drive the
            // signal graph through a message-driven `sig~` (pd2hv's binop var, [P1]) or an `osc~`'s
            // frequency inlet; every other coupling keeps the host-parameter coupling refusal.
            if !param_coupling_ok_c67(patch) {
                // hvcc's own error first: a signal binop inlet fed by a signal AND a control edge is
                // HLangBinop's 'm' format (an ERROR).
                if let Some(n) = mixed_binop_inlet(patch) {
                    return Err(binop_mix_refusal(patch, n));
                }
                let n = host_param_node(patch);
                // The text names the first extern, not the cause; append the first
                // coupling the queue does not lower (the prefix is unchanged).
                return Err(param_signal_refusal_with(n, &first_coupling_failure(patch)));
            }
            // A coupling only the queue targets (`line~`, `bp~`'s centre frequency) allow:
            // a queue refusal reports the host-parameter coupling text unchanged.
            if !param_coupling_ok_c62(patch) {
                // `adc~` is lowered on the ctx ABI, the only ABI with host parameters, as in the plain-host
                // receiver flow; lower runs the class check again with the ABI's own answer, so the render ABI
                // still refuses an `adc~` with its text. It was `false` here: a host-parameter patch with an `adc~` was refused.
                let q = match check_lowered_classes_opts(patch, true) {
                    Ok(()) => build_queue(patch),
                    Err(ce) => Err(ce),
                };
                return match q {
                    Ok(q) => Ok(Some(queue_plan_with_signal_cells(patch, q))),
                    Err(qe) => {
                        if let Some(n) = mixed_binop_inlet(patch) {
                            return Err(binop_mix_refusal(patch, n));
                        }
                        let n = host_param_node(patch);
                        // Append the class check's / queue's own refusal (the prefix is kept).
                        Err(param_signal_refusal_with(n, &qe))
                    }
                };
            }
            return build_queue(patch).map(|q| Some(queue_plan_with_signal_cells(patch, q)));
        }
        // A patch holding a plain `r NAME` that NOTHING in it sends to (docs/DESIGN-control-runtime.md section 20,
        // `plain_host_recvs`) goes to the run-time queue FIRST, like a MIDI or a host-parameter patch: hvcc keeps every
        // connected receiver and the host addresses it by the hash of its name, extern or not (quotes hostr HR03-HR10),
        // so the receive is a HOST receiver (`pdlang_send`), not one that never fires. A patch the queue does not take
        // keeps the flow below unchanged (its inert lowering, or its refusal) and, if that is a refusal, names the
        // queue's cause after it (the receive alone is not the whole story).
        let hostless = plain_host_recvs_all(patch);
        if let Some((first, _, _)) = hostless.first() {
            let attempt = if midi_decoupled(patch) {
                build_queue(patch).map(|q| {
                    Some(ControlPlan {
                        queue: Some(q),
                        ..ControlPlan::default()
                    })
                })
            } else {
                match patch.node(NodeId::from_untyped(*first)) {
                    Some(m) => midi_signal_plan(
                        patch,
                        m,
                        (HOST_RECV_SIGNAL_REFUSAL, "HOST_RECV_SIGNAL_REFUSAL"),
                        true,
                    ),
                    None => Err("(no receive node)".into()),
                }
            };
            match attempt {
                Ok(p) => return Ok(p),
                Err(qe) => {
                    // The queue's own cause: the innermost of a refusal that joins one, else the refusal.
                    let mut cause_d = qe;
                    while let Some(inner) = cause_d.cause.take() {
                        cause_d = *inner;
                    }
                    let cause = cause_d.text().to_string();
                    let until_unstopped = cause_d.is("PD_UNTIL_UNSTOPPED_REFUSAL");
                    // Only a receive nothing sends to makes the old text say the queue's cause; a
                    // patch whose host receivers all HAVE a sender keeps its refusal text exactly, and a plan it still gets
                    // from the static family has no host input: the receives are named in `no_host_input`.
                    let unsent = hostless.iter().any(|(_, _, sent)| !*sent);
                    return match Self::build_static_family(patch, lift) {
                        Err(e) if unsent && !e.text().contains(&cause) && e.cause.is_none() => {
                            Err(queue_refuses(e, cause_d))
                        }
                        Ok(Some(mut plan)) if plan.queue.is_none() => {
                            // The receives this plan keeps inert are so because the queue refused the patch: their
                            // warning names its refusal.
                            for w in plan.warnings.iter_mut() {
                                if w.name == super::warn::UNSENT_RECEIVE {
                                    w.text = w.text.replace(
                                        UNSENT_QUEUE_NOT_TAKEN,
                                        &unsent_queue_refuses(&cause),
                                    );
                                }
                            }
                            // An exposed receive nothing sends to that the static schedule keeps inert without
                            // its own warning gets one too.
                            let missing =
                                unsent_recv_warnings(patch, &hostless, &plan.warnings, &cause);
                            plan.warnings.extend(missing);
                            plan.no_host_input = hostless
                                .iter()
                                .filter(|(_, _, sent)| *sent)
                                .map(|(i, nm, _)| (*i, nm.clone(), cause_d.clone()))
                                .collect();
                            Ok(Some(plan))
                        }
                        // An unstopped pd-mode `until` the queue refuses, in a patch with no control the static
                        // schedule builds: the receives nothing sends to are inert all the same (the loop never
                        // starts), and a plan holding only their warnings says why.
                        Ok(None) if unsent && until_unstopped => Ok(Some(ControlPlan {
                            warnings: unsent_recv_warnings(patch, &hostless, &[], &cause),
                            ..ControlPlan::default()
                        })),
                        // Any other refusal there (a timer chain only the queue builds, such as `r pin -> metro ->
                        // f` with a control self-connection in hvcc mode) keeps the patch's lowering with no plan;
                        // its receives nothing sends to get the same warning, emitted by `build`.
                        Ok(None) if unsent => {
                            let w = unsent_recv_warnings(patch, &hostless, &[], &cause);
                            INERT_RECV_WARNINGS.with(|c| c.borrow_mut().extend(w));
                            Ok(None)
                        }
                        other => other,
                    };
                }
            }
        }
        Self::build_static_family(patch, lift)
    }

    /// The paths a patch takes when it has no MIDI, host-parameter or host-receiver entry (the host-receiver entry
    /// falls back to it).
    fn build_static_family(patch: &Patch, lift: bool) -> Result<Option<ControlPlan>, Diag> {
        // `-fhost-gui` (libpd / pdlang mode): a patch with a listed box builds on the run-time queue first, whose cells
        // hold the values the host is shown and whose host targets take its user actions (docs/DESIGN-host-gui.md
        // section 4); one the queue does not take keeps the flow below (its listed boxes then report nothing and take
        // no input). Without the flag no box is listed.
        if patch.compat.rules().route_rules() == RouteRules::Pd
            && (!super::host::displayed_gui_nodes().is_empty()
                || !super::host::input_gui_boxes().is_empty())
            && check_lowered_classes_env(patch, true, true).is_ok()
        {
            if let Ok(q) = build_queue(patch) {
                if !q.gui.is_empty() || !q.gui_in.is_empty() {
                    return Ok(Some(queue_plan_with_signal_cells(patch, q)));
                }
            }
        }
        // hvcc mode: `samplerate~` is hvcc's control abstraction libs/pd/samplerate~.pd (`[samplerate(` ->
        // `[pd @hv_obj system]`, the run-time `(float) sr`), and only the run-time queue builds `system`: its
        // expansion (`queue_libs::expand_queue`, the verbatim `LIB_SAMPLERATE`) replaces the box before any edge is
        // classified, so its `~` never makes it a signal object there. A patch the queue does not take keeps the flow
        // below and its text unchanged. The pd modes keep the class refused (Pd's `samplerate~` is not
        // measured against libpd here).
        // libpd / pdlang mode: a patch with a `vline~` the run-time queue drives builds on the queue (vline.rs), its
        // load-time messages at logical time 0 as Pd's; the static schedule does not model `vline~`. A queue refusal
        // that names `vline~` is the patch's; any other refusal keeps the flow below and its text.
        if patch
            .nodes
            .iter()
            .any(|n| super::vline::q_vline_target(patch, n))
            && check_lowered_classes_env(patch, true, true).is_ok()
        {
            match build_queue(patch) {
                Ok(q) => return Ok(Some(queue_plan_with_signal_cells(patch, q))),
                Err(qe) if qe.text().contains("vline~") => return Err(qe),
                Err(_) => {}
            }
        }
        if hv_samplerate_entry(patch) {
            if let Ok(q) = build_queue(patch) {
                return Ok(Some(queue_plan_with_signal_cells(patch, q)));
            }
        }
        // hvcc mode: `bang~` is hvcc's control abstraction libs/pd/bang~.pd (`[loadbang]` and `[r __hv_bang~]` into
        // its outlet; hvcc's process() sends `__hv_bang~` a bang after each call's inbound drain, so it is delivered
        // at the start of the next call with the earlier call's timestamp). Only the run-time queue builds it: the
        // expansion (the verbatim `LIB_BANG`) replaces the box before any edge is classified, and the queue posts the
        // per-call bang (`QueuePlan::hv_bang`). The static schedule holds no `bang~`, so a queue refusal is the
        // patch's: its text is the error, never a static plan that drops the `bang~`.
        if hv_bang_entry(patch) {
            return build_queue(patch).map(|q| Some(queue_plan_with_signal_cells(patch, q)));
        }
        // hvcc mode: a `delread~` whose delay-time inlet takes messages (a loadbang message, a metro chain, a host
        // parameter) re-seeks at the message's own sample, from the queue's cells (`q_delread_target`); the static
        // schedule has no such target. A patch the queue does not take keeps the flow below and its text.
        if hv_delread_entry(patch) {
            if let Ok(q) = build_queue(patch) {
                return Ok(Some(queue_plan_with_signal_cells(patch, q)));
            }
        }
        // A patch whose every `env~` is connected and whose couplings the run-time queue lowers
        // (c64_queue_entry) goes to the queue FIRST: no such patch had a plan before (the static path refused
        // its env~, or engaged nothing and the class check refused it). If the queue refuses it, the flow below
        // runs unchanged and keeps its text, with the queue's cause appended where the static path
        // names env~.
        // `adc~` is lowered on the ctx ABI, the only ABI with a run-time
        // queue input (as in the plain-host-receiver and the host-parameter flows), and has no control side
        // at all, so the queue cannot change what it is. `adc_ok` was `false` here: jrp-encrypter and jrp-harm-reso (an `adc~` and a
        // control `env~`) were refused for the `adc~`. lower runs the class check again with the ABI's own answer, so the render ABI
        // still refuses an `adc~` with its text.
        if c64_queue_entry(patch) && check_lowered_classes_env(patch, true, true).is_ok() {
            if let Ok(q) = build_queue(patch) {
                return Ok(Some(queue_plan_with_signal_cells(patch, q)));
            }
        }
        // The static path first. Only a patch it
        // refuses AND whose control part is timed and decoupled from the signal
        // graph tries the timed path; the static diagnostic is kept unless the
        // timed path refuses with one of its own diagnostics (`is_new_timed_refusal`).
        match Self::build_mode_lift(patch, false, lift) {
            Ok(p) => Ok(p),
            Err(e) => {
                // hvcc mode: the static schedule refused a `tabread~` / `tabread4~` / `tabosc4~` whose table only
                // control `tabwrite` boxes write (a loadbang write, or one a `delay` defers): only the run-time queue
                // holds such a table in cells (`bq_hv_mtab_init`), which the reader then reads. A queue refusal
                // keeps the static text.
                // The ids are written by `stringify!`: an `HV_` word in a string literal is an hvcc C name to the
                // driver's scan of diagnostic texts.
                if e.is_any(&[
                    stringify!(HV_TABREAD_REFUSAL),
                    stringify!(HV_TABOSC_REFUSAL),
                ]) && hv_mtab_entry(patch)
                {
                    if let Ok(q) = build_queue(patch) {
                        return Ok(Some(queue_plan_with_signal_cells(patch, q)));
                    }
                }
                if !timed_eligible(patch) {
                    // A patch with NO host parameter whose run-time control (a `metro`, `del`,
                    // control `line`, ...) reaches the signal graph only through the queue targets is lowered
                    // on the run-time queue exactly as a host-parameter patch is (hvcc lowers both the same: quotes
                    // queueops [X1], hvcc_gen_C.txt j44 vs j44b). Only a patch the STATIC path refused for its
                    // run-time timing; every other refusal keeps its text.
                    if e.is("STATIC_TIMED_CLASS") && coupled_queue_eligible_c62(patch) {
                        return match build_queue(patch) {
                            Ok(q) => Ok(Some(queue_plan_with_signal_cells(patch, q))),
                            Err(qe) if queue_names_cause(&qe) => Err(queue_refuses(e, qe)),
                            Err(_) => Err(e),
                        };
                    }
                    // A coupled patch the static path refused that the queue may
                    // lower (a queue-driven `line~` / `bp~` centre frequency, or `random` with the build's
                    // seeds); any queue error keeps the static text unchanged.
                    if c63_queue_entry(patch) {
                        // A patch that enters ONLY for a queue-driven `vcf~` q (j69b) has the
                        // static text VCF_Q_STATIC_REFUSAL, which names no cause of its own: the
                        // class check's / queue's true cause is appended. Every other entry keeps its static text.
                        // A pd-mode queue-driven `biquad~` too (its static text names no
                        // cause of its own either; e.g. a `set` message's refusal is the queue's).
                        let vcf_only = c63_vcf_only_entry(patch)
                            || patch.nodes.iter().any(|n| q_biquad_target(patch, n));
                        // A plan whose patch the class check (run after the plan by lower) would refuse is
                        // not taken either: the static text stays (an unconnected `env~` / `tabread` / named
                        // `bng` beside a queue-driven line~). `adc~` counts as LOWERED here, as at the
                        // other queue entries (it was conservative: the render ABI refuses it with its own text, because
                        // lower runs the class check again with the ABI's answer; the ctx ABI lowers it, quotes QI01-QI03;
                        // row q100h: an `adc~` beside a host-less `metro` counter driving a `lop~` cutoff).
                        if let Err(ce) = check_lowered_classes_opts(patch, true) {
                            return Err(if vcf_only { queue_refuses(e, ce) } else { e });
                        }
                        return match build_queue(patch) {
                            Ok(q) => Ok(Some(queue_plan_with_signal_cells(patch, q))),
                            Err(qe) if vcf_only => Err(queue_refuses(e, qe)),
                            Err(_) => Err(e),
                        };
                    }
                    // `env~` (signal -> control) on the run-time queue. Only a patch with a
                    // connected env~ whose every coupling the queue lowers reaches it; the static text stays the
                    // prefix and the queue's / class check's true cause is appended (the static text names env~,
                    // which is not the cause).
                    if c64_queue_entry(patch) {
                        if let Err(ce) = check_lowered_classes_env(patch, true, true) {
                            return Err(queue_refuses(e, ce));
                        }
                        return match build_queue(patch) {
                            Ok(q) => Ok(Some(queue_plan_with_signal_cells(patch, q))),
                            Err(qe) => Err(queue_refuses(e, qe)),
                        };
                    }
                    // The vcf~ q text names no cause of its own; name why the queue does not
                    // take the patch (the first coupling it does not lower).
                    if e.is("VCF_Q_STATIC_REFUSAL") {
                        let cause = if midi_decoupled(patch) {
                            Diag::from("a MIDI object decouples the patch from the queue")
                        } else if let Some(n) = mixed_binop_inlet(patch) {
                            binop_mix_refusal(patch, n)
                        } else {
                            first_coupling_failure(patch)
                        };
                        return Err(coded_as(
                            diag!(
                                "{}; the run-time control queue does not take this patch: {}",
                                e,
                                cause.text()
                            ),
                            &cause,
                        ));
                    }
                    return Err(e);
                }
                // The lifted classes are modelled on the loadbang schedule only: a patch with a timing class keeps
                // them refused (no row measures the timed path with one).
                // The timed path's class check refuses the first box of a class it does not model, so a box it
                // hands to the queue (`metro`, a control `line`) saved after another such box (a `metro` counter's
                // `f` saved before its `metro`) is read from the patch: the queue takes the patch as it does when
                // that box comes first, and a queue refusal gives the refusal the patch gave without this.
                let queue_later = |te: &Diag| {
                    !te.is("TIMED_QUEUE_REFUSAL")
                        && class_level_refusal(te.text()).is_some()
                        && patch.nodes.iter().any(|n| {
                            n.kind == NodeKind::Object
                                && refused_reason_m(n, true) == Some(TIMED_QUEUE_REFUSAL)
                        })
                };
                match Self::build_mode_lift(patch, true, false) {
                    Ok(p) => Ok(p),
                    Err(te) if queue_later(&te) => match build_queue(patch) {
                        Ok(q) => Ok(Some(queue_only_plan(patch, q))),
                        Err(_) if is_new_timed_refusal(&te) || static_ls_artifact(patch, &e) => {
                            Err(te)
                        }
                        Err(_) => Err(e),
                    },
                    // The run-time queue for what needs it. Its own refusals
                    // keep the static text as the prefix (no corpus-errors row moves)
                    // and name the new reason after it.
                    Err(te) if te.is("TIMED_QUEUE_REFUSAL") => match build_queue(patch) {
                        Ok(q) => Ok(Some(queue_only_plan(patch, q))),
                        Err(qe) if queue_names_cause(&qe) => Err(queue_refuses(te, qe)),
                        Err(_) => Err(te),
                    },
                    Err(te) if is_new_timed_refusal(&te) => Err(te),
                    // A static refusal that only says the static path cannot run a
                    // `list store` `send` (or its hash name) defers to the timed path's verdict.
                    Err(te) if static_ls_artifact(patch, &e) => Err(te),
                    Err(_) => Err(e),
                }
            }
        }
    }

    /// One mode (static / timed) of the plan. A control receive with no
    /// in-patch sender is lowered as one that never fires (see [`HostLess`]); if the patch is
    /// refused anyway after such a receive was accepted, the receive's own refusal is
    /// reported instead (no corpus-errors row moves), unless the refusal is one of the
    /// diagnostics in [`C52_NEW`].
    #[cfg(test)]
    pub(super) fn build_mode(patch: &Patch, timed: bool) -> Result<Option<ControlPlan>, Diag> {
        Self::build_mode_lift(patch, timed, false)
    }

    /// [`Self::build_mode`]; `lift` also models the `SIGNAL_LIFTED_VALUE_CLASSES` objects that reach a signal
    /// object (`observable_values`).
    pub(super) fn build_mode_lift(
        patch: &Patch,
        timed: bool,
        lift: bool,
    ) -> Result<Option<ControlPlan>, Diag> {
        let mut hl = HostLess::default();
        match Self::build_mode_core(patch, timed, &mut hl, lift) {
            Ok(p) => Ok(p),
            Err(e) if e.is_any(&C52_NEW) => Err(e),
            // A `list store` may feed the receive (its `send`): the real cause is reported.
            Err(e) if patch.nodes.iter().any(is_list_store) => Err(e),
            Err(e) => Err(hl.legacy.unwrap_or(e)),
        }
    }

    /// Measurement only (`pdlang dev route`): the static schedule's own verdict on `patch`, the step [`Self::build`]
    /// runs before it hands a refused patch to the timed path or the run-time queue: `Ok(true)` when the static
    /// schedule builds a plan for the patch, `Ok(false)` when it builds the patch with no plan (e.g. an exposed
    /// receive nothing sends to kept inert, and nothing else engaged), else its refusal, the text the public build
    /// reports when no other route takes the patch. It runs [`Self::build_mode_lift`] without the lifted classes and, on a refusal, once more with them, as
    /// `build_on_stack` does (the first refusal is reported unless the second names [`LINE_TICKS_REFUSAL`]), on a
    /// thread of [`CTL_STACK_BYTES`] carrying the caller's build settings as [`Self::build`] does. The checks the
    /// build runs before any route (`check_hvcc_rejects`, ...) are not run: a patch they refuse has no route.
    pub fn static_refusal(patch: &Patch) -> Result<bool, Diag> {
        let cap = text_line_cap();
        let pool_cap = super::pd_delay_slots_max();
        let depth = super::qsim::pd_stackiter();
        let exposed = super::host_receives();
        let atoms = super::host_atoms();
        let host_opts = super::host_opts();
        let ext = super::ext::ext_registry();
        let body = move || {
            super::ext::with_ext_registry(ext, || {
                with_text_line_cap(cap, || {
                    super::with_max_pending_messages(pool_cap, || {
                        super::with_host_receives(exposed, || {
                            super::with_host_atoms(atoms, || {
                                super::with_host_opts(host_opts, || {
                                    super::with_max_message_depth(depth, || {
                                        let lowered = lower_hv_init(patch)?;
                                        let one = |lift| {
                                            Self::build_mode_lift(&lowered, false, lift)
                                                .map(|p| p.is_some())
                                        };
                                        one(false).or_else(|e| {
                                            one(true).map_err(|le| {
                                                if le.is("LINE_TICKS_REFUSAL") {
                                                    le
                                                } else {
                                                    e
                                                }
                                            })
                                        })
                                    })
                                })
                            })
                        })
                    })
                })
            })
        };
        #[cfg(target_family = "wasm")]
        let r = body();
        #[cfg(not(target_family = "wasm"))]
        let r = std::thread::scope(|s| {
            match std::thread::Builder::new()
                .stack_size(CTL_STACK_BYTES)
                .spawn_scoped(s, body)
            {
                Ok(h) => h.join().unwrap_or_else(|p| std::panic::resume_unwind(p)),
                Err(e) => Err(diag!(
                    "control: could not start the control-plan thread: {}",
                    e
                )),
            }
        });
        r
    }

    fn build_mode_core(
        patch: &Patch,
        timed: bool,
        hl: &mut HostLess,
        lift: bool,
    ) -> Result<Option<ControlPlan>, Diag> {
        // A dispatcher over the phase functions below. The prescan
        // works on the original `patch` and returns the expanded patch; every later phase reads it.
        let pre = match Self::bmc_prescan(patch, timed, hl, lift)? {
            Some(pre) => pre,
            None => return Ok(None),
        };
        let BmcPre {
            exp,
            origin,
            syn_origin,
            rand_init,
            defs,
            sigctl,
            init_bound0,
            lifted,
            line_static,
        } = pre;
        let patch = &exp;
        let (out, phasor_mode) = Self::bmc_edges(patch, timed, sigctl)?;
        let loadbangs = Self::bmc_loadbangs(patch, &syn_origin, init_bound0)?;
        Self::bmc_node_checks(patch, &out, timed, sigctl)?;
        let (send_name, bus) = Self::bmc_buses(patch)?;
        let (seq_origin, print_only) =
            Self::bmc_seq_checks(patch, &out, &send_name, &bus, &origin, timed, line_static)?;
        let (binop_stateful, list_fed, sigctl_plan) =
            Self::bmc_binop_sigctl(patch, &out, &send_name, &bus, sigctl)?;
        Self::bmc_assemble(
            patch,
            timed,
            sigctl,
            hl,
            out,
            send_name,
            bus,
            seq_origin,
            binop_stateful,
            list_fed,
            rand_init,
            phasor_mode,
            print_only,
            syn_origin,
            (lifted, line_static),
            sigctl_plan,
            defs,
            loadbangs,
        )
    }

    // `build_mode_core` split into the phase functions below, each
    // moved verbatim, called by `build_mode_core` in the order it ran them. `BmcPre` carries the
    // locals the expansion produces that the later phases read; the other phases pass their results
    // on directly. The `node` closure (`patch.node(i).ok_or_else(..)`) is recreated in each phase
    // that used it, unchanged.

    /// The engagement gate, the class refusals and the value-object expansion: everything on the
    /// ORIGINAL `patch`. `Ok(None)` means the patch is not engaged (`build_mode_core` returns it).
    #[allow(clippy::type_complexity)]
    fn bmc_prescan(
        patch: &Patch,
        timed: bool,
        hl: &mut HostLess,
        lift: bool,
    ) -> Result<Option<BmcPre>, Diag> {
        let phasor_has_edge = |i: usize| {
            patch
                .edges
                .iter()
                .any(|e| e.dst_node == NodeId::from_untyped(i))
        };
        let engaged = patch.nodes.iter().any(|n| {
            is_engaging(n)
                || (n.kind == NodeKind::Object
                    && n.name == "phasor~"
                    && phasor_has_edge(n.index.untyped()))
        });
        if !engaged {
            return Ok(None);
        }
        // hvcc's `;` remote parts become new message boxes + sends
        // (`augment_remote`); its error, if any, is reported after the class
        // refusals below so no pre-existing diagnostic moves.
        let aug_res = augment_remote(patch);
        // A pd-mode message box's constant `send NAME` message (into `f` / `float` / `int`, ...) is a sender of NAME
        // too (`host::pd_send_msg_names`).
        let senders: HashSet<String> = {
            let p = aug_res.as_ref().map(|(a, _)| a).unwrap_or(patch);
            let mut s: HashSet<String> = p
                .nodes
                .iter()
                .filter(|n| is_send_obj(n))
                .filter(|n| p.edges.iter().any(|e| e.dst_node == n.index))
                .filter_map(|n| bus_name(n).ok())
                .collect();
            s.extend(super::host::pd_send_msg_names(p));
            s
        };
        // Value objects observed only through `print` are lowered; the
        // rest keep their refusal text.
        let defs = if uses_control_tables(patch) {
            table_defs(patch)?
        } else {
            Vec::new()
        };
        // On the timed path a patch with a signal -> control object lowers the messages
        // into `sig~` / `snapshot~` / `threshold~` (timed_eligible admitted only those couplings).
        let sigctl = timed && has_sigctl(patch);
        let (observable, lifted) = observable_values(
            aug_res.as_ref().map(|(a, _)| a).unwrap_or(patch),
            &defs,
            sigctl,
            lift,
        );
        // Refused classes anywhere in a control patch (section 5). An
        // `r` / `receive` whose name has an internal sender is an internal control
        // bus (hvcc `group_control_receivers`); without one it stays host input.
        // The build that models the lifted classes also models, in the pd modes, a control `line` with Pd's creation
        // arguments on the static schedule (`pdctlline.rs`): a deterministic value class whose grain ticks are
        // scheduled dispatches. Only that build, which runs once every route refused, so no patch changes route.
        let line_static = lift && !timed && patch.compat.rules().route_rules() == RouteRules::Pd;
        let static_line = |n: &Node| {
            line_static
                && n.kind == NodeKind::Object
                && n.name == "line"
                && n.args.len() <= 2
                && super::pd_line_creation(n).is_some()
        };
        for n in &patch.nodes {
            if static_line(n) {
                continue;
            }
            Self::bmc_class_refusal(patch, n, timed, &senders, &observable, &aug_res, hl)?;
        }
        let (aug, origin) = aug_res?;
        // `symbol <word>` feeding only `list store` messages (the hash names a
        // `send` receiver, test_list_store2) is hvcc's hash-valued `__var` (see symhash_ok).
        // In every mode: the pd modes' `symbol` (Pd's object, `expansion_mode`) is used everywhere else.
        let aug = symhash_rewrite(aug);
        // Splice in every lowered value object's expansion; the others
        // (and every fed `bng` not observed through `print`) stay as they are, so
        // their diagnostics fire below unchanged.
        let skip: HashSet<usize> = aug
            .nodes
            .iter()
            .filter(|n| {
                (is_value_obj(n)
                    || is_table_obj(n)
                    || (n.kind == NodeKind::Object && (n.name == "bng" || n.name == "tgl")))
                    && !observable.contains(&n.index.untyped())
            })
            .map(|n| n.index.untyped())
            .collect();
        // The receive-instance bound of the patch as pd2hv sees it (before the expansion).
        let init_bound0 = recv_bound(patch);
        let (exp, syn_origin) = expand_values(&aug, &skip)?;
        // The build seeds belong to the user `random` boxes, which the expansion replaces.
        let rand_init = random_seed_map(patch)?;
        Ok(Some(BmcPre {
            exp,
            origin,
            syn_origin,
            rand_init,
            defs,
            sigctl,
            init_bound0,
            lifted,
            line_static,
        }))
    }

    /// One node's class-refusal check (the body of `bmc_prescan`'s refusal scan; a `continue` in
    /// the original is a `return Ok(())` here). `aug_res`'s error is reported for an unmatched
    /// receive, and `hl` records the receives lowered as never-firing.
    fn bmc_class_refusal(
        patch: &Patch,
        n: &Node,
        timed: bool,
        senders: &HashSet<String>,
        observable: &HashSet<usize>,
        aug_res: &Result<(Patch, HashMap<usize, usize>), Diag>,
        hl: &mut HostLess,
    ) -> Result<(), Diag> {
        let unconnected = |i: usize| {
            !patch.edges.iter().any(|e| {
                e.src_node == NodeId::from_untyped(i) || e.dst_node == NodeId::from_untyped(i)
            })
        };
        if (is_value_obj(n) || is_table_obj(n)) && observable.contains(&n.index.untyped()) {
            return Ok(());
        }
        // A `value` box or `vcommon` the pd modes' lifted build models (`observable_values`).
        if super::desugar::pd_value_or_vcommon_name(n).is_some()
            && observable.contains(&n.index.untyped())
        {
            return Ok(());
        }
        // A named, unconnected `table` is a declaration (table_defs).
        if n.kind == NodeKind::Object
            && n.name == "table"
            && !n.args.is_empty()
            && unconnected(n.index.untyped())
        {
            return Ok(());
        }
        // A `tabread` / `tabwrite` with no arg names hvcc's own verdict
        // (hvcc's expect-error vector test_tabread_no_args).
        if is_table_obj(n) && n.args.is_empty() {
            return Err(cerr::<Diag>(
                n,
                &format!(
                    "`{}` needs a table name (pd2hv: \"There is a missing required argument \
                     named \\\"table\\\"\", ERROR_MISSING_REQUIRED_ARGUMENT); {}",
                    n.name, HVCC_REJECTS
                ),
            )
            .code(Code::NoTableName));
        }
        // A fed `tgl` without names, observed through `print`, is
        // libs/pd/tgl.pd (an input-less one keeps the host-input refusal).
        if n.name == "tgl" && observable.contains(&n.index.untyped()) {
            return Ok(());
        }
        if is_recv_obj(n) && Self::bmc_recv_refusal(patch, n, timed, senders, aug_res, hl)? {
            return Ok(());
        }
        // In libpd / pdlang mode a `tabread~` / `tabread4~` is a signal object
        // lower lowers (or refuses with its cause, lower/eval/tabsig.rs); hvcc mode keeps its text.
        // `tabosc4~` too. `tabplay~` too.
        if patch.compat.rules().class_model() == ClassModel::Pd
            && n.kind == NodeKind::Object
            && matches!(
                n.name.as_str(),
                "tabread~"
                    | "tabread4~"
                    | "tabwrite~"
                    | "tabosc4~"
                    | "tabplay~"
                    | "tabreceive~"
                    | "tabsend~"
            )
        {
            return Ok(());
        }
        // hvcc mode lowers `tabread~` / `tabread4~` in lower (or refuses them
        // with their cause, lower/eval/tabsig.rs `hv_table`).
        // A `tabwrite~` no message reaches never writes (libs/pd/tabwrite~.pd starts
        // stopped): lower checks it (`hv_tabw_table`) and its table is read-only; a message-driven one takes the
        // queue above.
        if n.kind == NodeKind::Object && n.name == "tabwrite~" {
            return Ok(());
        }
        // An hvcc-mode `tabosc4~` reaches here as lower's front end splits it (lower/eval/tabsig.rs
        // `expand_hv_tabosc`): its `phasor~` takes the inlets, the `tabosc4~` node reads the table.
        if n.kind == NodeKind::Object
            && matches!(n.name.as_str(), "tabread~" | "tabread4~" | "tabosc4~")
        {
            // A table the control layer writes at run time is refused here, naming the reader: this route holds no
            // cells for it. Only the run-time queue does, for a table control `tabwrite` boxes alone write
            // (`bq_hv_mtab_init`), which lower's `tabread~` / `tabread4~` / `tabosc4~` then read: when another box of
            // the patch needs the queue (a run-time-timed class this route refuses), that box's refusal is the route's, so
            // the patch reaches the queue whatever the boxes' order (lower refuses the reader if no cells hold it).
            // When no box needs it, this refusal is the static route's, and `build_static_family` takes the patch to
            // the queue for the table alone (`hv_mtab_entry`); a patch the queue does not take keeps this text.
            let (prefix, id) = if n.name == "tabosc4~" {
                (super::msg::HV_TABOSC_REFUSAL, stringify!(HV_TABOSC_REFUSAL))
            } else {
                (HV_TABREAD_REFUSAL, stringify!(HV_TABREAD_REFUSAL))
            };
            if let Some(Arg::Sym(t)) = n.args.first() {
                let names_t = |w: &Node| w.args.iter().any(|a| matches!(a, Arg::Sym(s) if s == t));
                let tabwrite_only = patch.nodes.iter().all(|w| {
                    w.kind != NodeKind::Object
                        || !matches!(w.name.as_str(), "tabwrite" | "array" | "soundfiler")
                        || !names_t(w)
                        || w.name == "tabwrite"
                });
                let needs_queue = patch.nodes.iter().any(|m| {
                    matches!(refused_reason_m(m, timed), Some(r)
                        if r == STATIC_RUNTIME_TIMED_REFUSAL || r == TIMED_QUEUE_REFUSAL)
                });
                if tabwrite_only && needs_queue {
                    return Ok(());
                }
                if let Some(w) = patch.nodes.iter().find(|w| {
                    w.kind == NodeKind::Object
                        && matches!(w.name.as_str(), "tabwrite" | "array" | "soundfiler")
                        && w.args.iter().any(|a| matches!(a, Arg::Sym(s) if s == t))
                }) {
                    return Err(cerr::<Diag>(
                        n,
                        &format!(
                            "{}: table `{}`: a control `{}` writes it (node {})",
                            prefix, t, w.name, w.index
                        ),
                    )
                    .code(Code::TableAccess)
                    .id(id));
                }
            }
            return Ok(());
        }
        if let Some(why) = super::msg::pd_placeholder_reason(patch, n) {
            return Err(cerr::<Diag>(n, why).code(Code::ClassNotLowered));
        }
        if let Some(why) = refused_reason_m(n, timed) {
            return Err(super::msg::class_reason_refusal(patch, n, why));
        }
        Ok(())
    }

    /// The `receive` branch of `bmc_class_refusal`. `Ok(true)` means the node is handled (the
    /// caller skips it): either an in-patch sender exists, or the receive is lowered as
    /// never-firing (recorded in `hl`). `Ok(false)` falls through to the remaining checks.
    fn bmc_recv_refusal(
        patch: &Patch,
        n: &Node,
        timed: bool,
        senders: &HashSet<String>,
        aug_res: &Result<(Patch, HashMap<usize, usize>), Diag>,
        hl: &mut HostLess,
    ) -> Result<bool, Diag> {
        let name = bus_name_in(
            n,
            patch.compat.rules().refusal_text() == RefusalText::PdMode,
        )?;
        if senders.contains(&name) {
            return Ok(true);
        }
        // A `;` remote part that could not be built may be its sender.
        if let Err(e) = &aug_res {
            return Err(e.clone());
        }
        // No in-patch `s` sender. hvcc keeps it as a receiver the host
        // may address by hash (scheduleMessageForReceiver); the only run-time-named
        // in-patch send is `list store`'s `send` (HvControlList.c cList_store_send),
        // whose names the compile-time simulation knows exactly (static path: a `send`
        // refuses; timed path: every name sent is recorded). So it never fires in any
        // run pdlang can make (no host message input). A receive whose output can
        // reach a signal object keeps its refusal (not measured).
        if !raw_reaches_signal(patch, n.index.untyped()) {
            if hl.legacy.is_none() {
                if let Some(why) = refused_reason_m(n, timed) {
                    hl.legacy = Some(super::msg::class_reason_refusal(patch, n, why));
                }
            }
            if !hl.recv.iter().any(|(_, m)| *m == name) {
                hl.recv.push((n.index.untyped(), name));
            }
            return Ok(true);
        }
        Ok(false)
    }

    /// Edge classification + section-5 checks, then the `phasor~` modes.
    #[allow(clippy::type_complexity)]
    fn bmc_edges(
        patch: &Patch,
        timed: bool,
        sigctl: bool,
    ) -> Result<
        (
            HashMap<(usize, OutletIdx), Vec<(usize, InletIdx)>>,
            HashMap<usize, PhasorMode>,
        ),
        Diag,
    > {
        let node = |i: usize| {
            patch
                .node(NodeId::from_untyped(i))
                .ok_or_else(|| format!("control: edge endpoint node {} not found", i))
        };
        // Edge classification + section-5 checks.
        let mut out: HashMap<(usize, OutletIdx), Vec<(usize, InletIdx)>> = HashMap::new();
        let mut phasor_mode: HashMap<usize, PhasorMode> = HashMap::new();
        for e in &patch.edges {
            let s = node(e.src_node.untyped())?;
            let d = node(e.dst_node.untyped())?;
            Self::bmc_classify_edge(patch, e, s, d, timed, sigctl, &mut out, &mut phasor_mode)?;
        }
        // phasor~ modes; message edges into a signal-rate phasor~'s inlet 0.
        for e in &patch.edges {
            let s = node(e.src_node.untyped())?;
            let d = node(e.dst_node.untyped())?;
            if d.name != "phasor~" || is_signal_obj(s) || s.name == "bng" {
                continue;
            }
            match phasor_mode.get(&d.index.untyped()) {
                Some(PhasorMode::Signal) if e.dst_inlet == InletIdx::new(0) => {
                    return Err(cerr::<Diag>(
                        d,
                        "messages into the frequency inlet of a signal-rate phasor~ are not \
                         supported",
                    )
                    .code(Code::MessageIntoSignal))
                }
                Some(_) => {}
                None => {
                    phasor_mode.insert(d.index.untyped(), PhasorMode::Control);
                }
            }
        }
        Ok((out, phasor_mode))
    }

    /// One edge's classification + section-5 checks (the body of `bmc_edges`'s first loop; a
    /// `continue` in the original is a `return Ok(())` here, so the loop moves to the next edge).
    #[allow(clippy::too_many_arguments)]
    fn bmc_classify_edge(
        patch: &Patch,
        e: &Edge,
        s: &Node,
        d: &Node,
        timed: bool,
        sigctl: bool,
        out: &mut HashMap<(usize, OutletIdx), Vec<(usize, InletIdx)>>,
        phasor_mode: &mut HashMap<usize, PhasorMode>,
    ) -> Result<(), Diag> {
        // A `tabplay~` no message drives (a driven one takes the run-time queue plan, never this static schedule)
        // never plays, so its done outlet never sends (Pd: no clock is set while `npoints <= phase`): its
        // connections are dropped, in every compat mode.
        if (patch.compat.rules().graph_rules() == GraphRules::Pd && pd_ctl_outlet(s, e.src_outlet))
            || tabplay_done_outlet(s, e.src_outlet)
        {
            return Ok(());
        }
        if patch.compat.rules().graph_rules() == GraphRules::Hvcc
            && !is_signal_obj(s)
            && e.src_node == e.dst_node
            && !(s.name == "del" || s.name == "delay")
        {
            // hvcc fails at generation on a control object
            // connected to its own inlet (hv2ir `HeavyLangObject.py`
            // `replace_connection`: ValueError ... is not in list). A `del`
            // feeding itself keeps its self-retrigger refusal
            // (row h10_self_retrigger-hvcc). The pd modes take the edge as Pd
            // does: the outlet sends along it in connection order (m_obj.c
            // `obj_connect` appends), so a message into a cold inlet only
            // stores and one into the hot inlet runs the object again (a loop
            // that never ends is the simulation's message-loop refusal).
            return Err(cerr::<Diag>(
                s,
                &format!(
                    "is connected to its own inlet (outlet {} -> inlet {}): hvcc fails at \
                     generation on a control self-connection, so it is not supported",
                    e.src_outlet, e.dst_inlet
                ),
            )
            .code(Code::BadConnection));
        }
        if is_send_obj(s) {
            return Err(cerr(s, "a control send has no outlet"));
        }
        if is_recv_obj(d) {
            return Err(cerr::<Diag>(
                d,
                "a connection into a control receive (setting its name) is not supported",
            )
            .code(Code::SendReceive));
        }
        if is_send_obj(d) && e.dst_inlet != InletIdx::new(0) {
            // pd2hv PdSendObject.validate_configuration: "Connections to the
            // right inlet of a send object are not supported."
            return Err(cerr::<Diag>(
                d,
                "a connection into the right inlet of a control send is not supported \
                 (hvcc: a name should be given)",
            )
            .code(Code::SendReceive));
        }
        // A signal -> control object's outlets are MESSAGE outlets; its left inlet
        // takes a signal and messages, `threshold~`'s right inlet messages only.
        let s_sigctl = sigctl && crate::pdparse::is_sigctl_class(&s.name);
        let d_sigctl = sigctl && crate::pdparse::is_sigctl_class(&d.name);
        if is_signal_obj(s) && !s_sigctl {
            if d_sigctl && e.dst_inlet != InletIdx::new(0) {
                return Err(cerr::<Diag>(d, SIGCTL_INLET_REFUSAL)
                    .id("SIGCTL_INLET_REFUSAL")
                    .code(Code::SignalIntoControl));
            }
            if !is_signal_obj(d) {
                return Err(diag!(
                    "control: signal edge from `{}` (node {}) into the control object `{}` \
                     (node {}) inlet {}: control that reads a signal is outside the static \
                     loadbang schedule",
                    s.name,
                    s.index,
                    d.name,
                    d.index,
                    e.dst_inlet
                )
                .code(Code::SignalIntoControl)
                .at_edge(e.into())
                .asks_queue());
            }
            if d.name == "line~" {
                return Err(diag!(
                    "control: signal edge from `{}` (node {}) into `line~` (node {}) inlet \
                     {}: line~ takes only control messages",
                    s.name,
                    s.index,
                    d.index,
                    e.dst_inlet
                )
                .code(Code::MessageIntoSignal)
                .at_edge(e.into()));
            }
            if d.name == "phasor~" && e.dst_inlet == InletIdx::new(0) {
                phasor_mode.insert(d.index.untyped(), PhasorMode::Signal);
            }
            return Ok(());
        }
        // A control (message) edge. A pd-mode control `line` reaches here on the static schedule only where the
        // class refusal let it through (the build that models it, `bmc_prescan`).
        let static_line = |n: &Node| {
            !timed
                && patch.compat.rules().class_model() == ClassModel::Pd
                && n.kind == NodeKind::Object
                && n.name == "line"
        };
        // So does a named `value` box or a `vcommon` (`observable_values` kept it on that build only).
        let static_value = |n: &Node| {
            !timed
                && patch.compat.rules().class_model() == ClassModel::Pd
                && super::desugar::pd_value_or_vcommon_name(n).is_some()
        };
        // Pd's `fudiformat` / `fudiparse` and `oscformat` / `oscparse`, which the simulation runs in the pd modes
        // (`Sim::pd_fudi`, `Sim::pd_osc`).
        let pd_fudi = |n: &Node| {
            patch.compat.rules().class_model() == ClassModel::Pd
                && (super::sim::fudi::is_pd_fudi(n) || super::sim::oscpkt::is_pd_osc(n))
        };
        // A pd-mode `trace` left by `desugar::trace::lower_pd_traces` (its count inlet connected in a patch that can
        // turn Pd's tracing on): its own refusal.
        let pd_trace = |n: &Node| {
            patch.compat.rules().class_model() == ClassModel::Pd
                && n.kind == NodeKind::Object
                && n.name == "trace"
                && super::desugar::trace::trace_args_ok(n)
        };
        for n in [s, d] {
            if pd_trace(n) {
                return Err(cerr(n, super::desugar::trace::TRACE_TRACING_REFUSAL));
            }
        }
        // ELSE's `dollsym` as the loader rewrites it, which the simulation runs in the pd modes
        // (`Sim::pd_else_dollsym`).
        let pd_dollsym = |n: &Node| {
            patch.compat.rules().class_model() == ClassModel::Pd
                && super::dollsym::is_else_dollsym(n)
        };
        if !is_ctl_supported_m(s, timed)
            && !static_line(s)
            && !static_value(s)
            && !pd_fudi(s)
            && !pd_dollsym(s)
        {
            return Err(cerr::<Diag>(
                s,
                "is not a supported control source (loadbang, msg, t, del, bng)",
            )
            .code(Code::ControlSource));
        }
        if s.name == "bng" {
            // an input-less bng never fires: its edges carry nothing.
            return Ok(());
        }
        if d.name == "sig~" || d.name == "osc~" {
            // sig~ (`__var~f`, one inlet) and osc~ (inlet 0 =
            // frequency, inlet 1 = phase of its `__phasor_k~f`).
            // A `bp~` method carrier (`desugar::pd_sigmeth_inlets`) takes the left inlet's methods on inlet 1.
            let bp_carrier = d.name == "sig~"
                && super::desugar::sigmeth_role(patch, d.index.untyped())
                    .is_some_and(|r| r.takes_floats());
            let n_in = if d.name == "sig~" && !bp_carrier {
                1
            } else {
                2
            };
            if e.dst_inlet >= InletIdx::new(n_in) {
                return Err(diag!(
                    "control: message edge from `{}` (node {}) into `{}` (node {}) inlet {}: \
                     {} has {} inlet(s) in hvcc",
                    s.name,
                    s.index,
                    d.name,
                    d.index,
                    e.dst_inlet,
                    d.name,
                    n_in
                )
                .code(Code::HvccPort)
                .at_edge(e.into()));
            }
        } else if d_sigctl {
            let n_in = if d.name == "snapshot~" { 1 } else { 2 };
            if e.dst_inlet >= InletIdx::new(n_in) {
                return Err(cerr::<Diag>(d, TIMED_INLET_REFUSAL).id("TIMED_INLET_REFUSAL"));
            }
        } else if d.name == "vcf~" && e.dst_inlet == InletIdx::new(2) {
            // vcf~ inlet 2 is libs/pd vcf~.pd's CONTROL `inlet q` ([C1]-[C3]), not a
            // signal inlet: say so (the generic text below would call vcf~ "signal-only").
            return Err(diag!(
                "control: message edge from `{}` (node {}) into `vcf~` (node {}) inlet 2: {}",
                s.name,
                s.index,
                d.index,
                VCF_Q_STATIC_REFUSAL
            )
            .id("VCF_Q_STATIC_REFUSAL")
            .at_edge(e.into()));
        } else if d.name == "tabosc4~" && patch.compat.rules().class_model() == ClassModel::Pd {
            // In libpd / pdlang mode lower names why a message into `tabosc4~` (a `set`)
            // is not lowered (eval/tabsig.rs `pd_tabosc`); a float frequency arrives here through its inserted
            // `sig~` (`tabosc_scalar_inlets`; over a written table too, a queue signal target then).
            // A message into its phase inlet makes
            // the patch take the run-time queue (`tabw_queue_plan`), so none reaches this schedule.
            return Ok(());
        } else if d.name == "tabreceive~" && patch.compat.rules().class_model() == ClassModel::Pd {
            return Err(diag!(
                "control: message edge from `{}` (node {}) into `tabreceive~` (node {}) inlet {}: {}",
                s.name, s.index, d.index, e.dst_inlet, PD_TABRECV_MSG_REFUSAL
            )
            .at_edge(e.into()));
        } else if d.name == "tabsend~" && patch.compat.rules().class_model() == ClassModel::Pd {
            return Err(diag!(
                "control: message edge from `{}` (node {}) into `tabsend~` (node {}) inlet {}: {}",
                s.name,
                s.index,
                d.index,
                e.dst_inlet,
                PD_TABSEND_MSG_REFUSAL
            )
            .at_edge(e.into()));
        } else if is_signal_obj(d) && d.name != "line~" && d.name != "phasor~" {
            // hvcc mode drops a symbol-only message into a constant-argument
            // `biquad~` inlet 0 (hilbert~'s internal `[msg clear]` into its four `biquad~`). hvcc builds biquad~ from
            // libs/pd/biquad~.pd, where that message fans through `__slice`s into the coefficient inlets, but every
            // receiver (`cBinop_k_onMessage`, `sBiquad_k_onMessage`) acts only on a float, so a non-float leaves the
            // loadbang-seeded creation-arg coefficients unchanged — the same filter pdlang already folds statically.
            // The edge is a run-time no-op: accept it with NO fan-out cell (nothing dispatches to biquad~, matching
            // hvcc's drop), and `resolve.rs` drops it from the biquad~ inlet-0 signal fold. A float / list message
            // would change a coefficient at run time and stays refused below; pd modes keep PD_BIQUAD_SET_REFUSAL.
            if super::msg::hv_biquad_drops_ctl_msg(patch, s, d, e.dst_inlet) {
                return Ok(());
            }
            // A message into a signal binop inlet that ALSO has a signal connection is the
            // shape hvcc rejects ("A binary operator cannot have both a signal and control connection to the same
            // inlet"); the generic text below ("signal-only object") named the wrong cause.
            if binop_inlet_is_mixed(patch, d, e.dst_inlet) {
                return Err(binop_mix_refusal(patch, d));
            }
            // libpd / pdlang mode: `delwrite~`'s `clear` (`sigdelwrite_clear`) is a method pdlang does not lower.
            if patch.compat.rules().class_model() == ClassModel::Pd
                && d.name == "delwrite~"
                && e.dst_inlet == InletIdx::new(0)
                && super::desugar::names_meth(patch, s.index.untyped(), "clear")
            {
                return Err(diag!(
                    "control: message edge from `{}` (node {}) into `delwrite~` (node {}) inlet 0: {}",
                    s.name, s.index, d.index, PD_DELWRITE_CLEAR_REFUSAL
                )
                .code(Code::DelayLine)
                .at_edge(e.into()));
            }
            // libpd / pdlang mode: a list into a `log~`'s value inlet that the desugar does not spread over its inlets
            // (`desugar::spread_main_lists`: a box that may send a symbol atom, a signal on the value inlet).
            if patch.compat.rules().class_model() == ClassModel::Pd
                && d.name == "log~"
                && e.dst_inlet == InletIdx::new(0)
                && super::desugar::msg_sends_multi_list(patch, s.index.untyped())
            {
                return Err(diag!(
                    "control: message edge from `{}` (node {}) into `log~` (node {}) inlet 0: a list of two or \
                     more atoms into `log~`'s value inlet is not lowered in libpd / pdlang mode: Pd's `obj_list` \
                     (src/m_obj.c) sends its second atom to the base inlet and its first to the value",
                    s.name, s.index, d.index
                )
                .at_edge(e.into()));
            }
            return Err(diag!(
                "control: message edge from `{}` (node {}) into the signal-only object `{}` \
                 (node {}) inlet {}: a message edge into a signal-only object is not \
                 supported",
                s.name,
                s.index,
                d.name,
                d.index,
                e.dst_inlet
            )
            .code(Code::MessageIntoSignal)
            .at_edge(e.into()));
        }
        if !is_signal_obj(d)
            && !is_ctl_supported_m(d, timed)
            && !static_line(d)
            && !static_value(d)
            && !pd_fudi(d)
            && !pd_dollsym(d)
        {
            return Err(
                cerr::<Diag>(d, "is not a supported control target").code(Code::ControlTarget)
            );
        }
        if d.name == "loadbang" || d.name == "bng" {
            return Err(cerr::<Diag>(
                d,
                "a loadbang / bng with an input (runtime input) is not supported",
            )
            .code(Code::StaticSchedule));
        }
        // Control fan-out in hvcc's order = `#X connect` file order
        // (pd2hv `PdGraph` appends each connection; hv2ir
        // `HeavyLangObject.add_connection` appends and `replace_connection`
        // keeps the outlet order through every reduction; ir2c emits one call
        // per outlet connection in that order — DESIGN-control-runtime sec. 6).
        out.entry((e.src_node.untyped(), e.src_outlet))
            .or_default()
            .push((e.dst_node.untyped(), e.dst_inlet));
        Ok(())
    }

    /// The `loadbang` ordering: hvcc's `__hv_init` priority in hvcc mode, Pd's load-time walk in the pd modes.
    fn bmc_loadbangs<'a>(
        patch: &'a Patch,
        syn_origin: &HashMap<usize, (usize, String)>,
        init_bound0: usize,
    ) -> Result<Vec<&'a Node>, Diag> {
        let loadbangs: Vec<&Node> = patch
            .nodes
            .iter()
            .filter(|n| n.kind == NodeKind::Object && n.name == "loadbang")
            .collect();
        // A loadbang of a libs/pd expansion (makenote.pd's own) is not the
        // user's: the "more than one loadbang" rule counts the user's only, as before.
        let user_lbs: Vec<&Node> = loadbangs
            .iter()
            .copied()
            .filter(|n| !syn_origin.contains_key(&n.index.untyped()))
            .collect();
        if patch.compat.rules().order_rules() == OrderRules::Pd {
            // The pd modes fire the loadbangs in Pd's load-time walk (hvinit::pd_init_order, shared with the queue's
            // `bq_inits`). Pd's loadbang takes no priority, so hvcc's priority rule and its refusals do not apply.
            let idx: Vec<usize> = loadbangs.iter().map(|n| n.index.untyped()).collect();
            let order = pd_init_order(&patch.pd_canvases, &idx, |i| {
                syn_origin.get(&i).map(|o| o.0)
            });
            let at: HashMap<usize, usize> =
                order.iter().enumerate().map(|(k, i)| (*i, k)).collect();
            let mut loadbangs = loadbangs;
            loadbangs.sort_by_key(|n| at[&n.index.untyped()]);
            return Ok(loadbangs);
        }
        // Several user loadbangs (sub-canvases, abstraction
        // instances) are lowered in hvcc's order. Each loadbang is libs/pd/loadbang.pd =
        // `r __hv_init \$1` (+ `@hv_arg \$1 priority int 0`). A creation arg
        // SETS the receiver's priority (int of its text, quotes init J02 / J06) and is
        // ordered by hvinit::order_init below; a user `r __hv_init` is one more init
        // receiver (rewritten into a marked loadbang node by hvinit::lower_hv_init).
        if loadbangs.len() > 1 {
            // priority `depth * 1000 - instance` orders by depth first ONLY while two
            // instance numbers differ by < 1000. pd2hv counts one instance per
            // receive-family object, and every such object is (or is expanded from) one
            // node here (the only libs/pd class with more is poly.pd, whose instances are counted the same way), so
            // fewer than 1000 nodes keeps every difference < 1000.
            if patch.nodes.len() >= 1000 {
                return Err(cerr::<Diag>(
                    user_lbs.first().unwrap_or(&loadbangs[0]),
                    LOADBANG_1000_REFUSAL,
                )
                .code(Code::SendReceive));
            }
        }
        // hvcc fires every `__hv_init` receiver by priority `depth * 1000 - instance`,
        // DESCENDING (PdReceiveObject.to_hv: "deeper receivers fire first. Receivers on
        // the same level fire in the order of instantiation"; HeavyGraph
        // `receivers.sort(key=priority, reverse=True)`). A library's loadbang is one
        // canvas deeper than the object that instantiated it. `instance` = pd2hv's global
        // PdReceiveObject construction counter, i.e. TEXT order with every sub-canvas and
        // every inlined abstraction instance read at its own position (PdParser builds a
        // sub-canvas / abstraction when it reaches it) = the nesting serial here. A
        // library loadbang at the user loadbang's depth stays refused.
        let depth_of = |i: usize| {
            patch
                .nesting
                .get(&NodeId::from_untyped(i))
                .map(|d| d.0)
                .unwrap_or(1)
        };
        let serial_of = |i: usize| {
            patch
                .nesting
                .get(&NodeId::from_untyped(i))
                .map(|d| d.1)
                .unwrap_or(i)
        };
        let lb_depth = |n: &Node| match syn_origin.get(&n.index.untyped()) {
            Some((org, _)) => depth_of(*org) + 1,
            None => depth_of(n.index.untyped()),
        };
        let lb_serial = |n: &Node| match syn_origin.get(&n.index.untyped()) {
            Some((org, _)) => serial_of(*org),
            None => serial_of(n.index.untyped()),
        };
        // The depth of the canvas HOLDING each init receiver's `r` (J03 / J04): a
        // loadbang's is one deeper than the loadbang (inside loadbang.pd), a user `r __hv_init`'s
        // is its own canvas. For loadbangs this is lb_depth + 1 everywhere (the loadbang order
        // comparisons below are unchanged).
        let rdepth = |n: &Node| {
            if is_hv_init_recv(n) {
                lb_depth(n)
            } else {
                lb_depth(n) + 1
            }
        };
        for u in &user_lbs {
            if let Some(l) = loadbangs
                .iter()
                .find(|l| syn_origin.contains_key(&l.index.untyped()) && rdepth(l) == rdepth(u))
            {
                let (org, on) = syn_origin[&l.index.untyped()].clone();
                return Err(diag!(
                    "control: `{}` (node {}): {}",
                    on,
                    org,
                    LIB_LOADBANG_TIE_REFUSAL
                )
                .at_node(NodeId::from_untyped(org), &on)
                .code(Code::HvccGraph)
                .id("LIB_LOADBANG_TIE_REFUSAL"));
            }
        }
        let init_err = |n: &Node, why: &str| match syn_origin.get(&n.index.untyped()) {
            Some((org, on)) => diag!("control: `{}` (node {}): {}", on, org, why)
                .at_node(NodeId::from_untyped(*org), on),
            None => diag!("control: `{}` (node {}): {}", init_class(n), n.index, why)
                .at_node(n.index, init_class(n)),
        };
        let mut loadbangs = loadbangs;
        if loadbangs.len() > 1 {
            // hvcc's order (hvinit::order_init: descending priority).
            let mut rx = Vec::new();
            for n in &loadbangs {
                rx.push(InitRx {
                    idx: n.index.untyped(),
                    explicit: init_priority(n).map_err(|why| init_err(n, why))?,
                    rdepth: rdepth(n),
                    serial: lb_serial(n),
                });
            }
            let bound = init_bound0.max(recv_bound(patch)).max(loadbangs.len());
            let order = order_init(&rx, bound).map_err(|(i, why)| {
                let n = loadbangs
                    .iter()
                    .find(|n| n.index == NodeId::from_untyped(i))
                    .expect("an init receiver");
                let d = init_err(n, why);
                match order_init_code(why) {
                    Some(c) => d.code(c),
                    None => d,
                }
            })?;
            let at: HashMap<usize, usize> =
                order.iter().enumerate().map(|(k, i)| (*i, k)).collect();
            loadbangs.sort_by_key(|n| at[&n.index.untyped()]);
        }
        Ok(loadbangs)
    }

    /// The per-node creation-argument checks (refusals only).
    fn bmc_node_checks(
        patch: &Patch,
        out: &HashMap<(usize, OutletIdx), Vec<(usize, InletIdx)>>,
        timed: bool,
        sigctl: bool,
    ) -> Result<(), Diag> {
        let pd_arith = patch.compat.rules().arith_rules() == ArithRules::PdArithmetic;
        for n in &patch.nodes {
            if n.kind != NodeKind::Object {
                continue;
            }
            match n.name.as_str() {
                "bng" if !bng_names_empty(n) => {
                    return Err(cerr::<Diag>(
                        n,
                        "a bng with a send/receive name is runtime host input / control output",
                    )
                    .code(Code::SendReceive))
                }
                "line~" if !n.args.is_empty() => {
                    return Err(cerr(n, "line~ creation arguments are not supported"))
                }
                "t" | "trigger" => {
                    // The pd modes read Pd's casts (`l` included) on every path; on their static schedule an `s`
                    // outlet is Pd's (`Sim::pd_trigger`), wherever it leads.
                    if patch.compat.rules().message_rules() == MessageRules::Pd {
                        super::msg::trigger_casts_pd(
                            n,
                            !timed || trigger_s_to_print(patch, out, n),
                        )?;
                    } else if trigger_s_to_print(patch, out, n) {
                        trigger_casts_s(n)?;
                    } else {
                        trigger_casts(n)?;
                    }
                }
                "del" | "delay" => {
                    let (ms, _) = del_args(patch, n)?;
                    if timed {
                        timed_ms_ok_m(patch, n, ms)?;
                    }
                }
                "pipe" if timed => {
                    let ms = pipe_arg_ms(patch, n)?;
                    timed_ms_ok_m(patch, n, ms)?;
                }
                // A pd-mode timer's args are its tempo and unit, read by `check_pd_clock_units` (hvcc drops them).
                "timer"
                    if timed
                        && !n.args.is_empty()
                        && patch.compat.rules().class_model() == ClassModel::Hvcc =>
                {
                    return Err(cerr::<Diag>(n, TIMED_TIMER_ARGS)
                        .id("TIMED_TIMER_ARGS")
                        .code(Code::BadArgument));
                }
                // Pd's `snapshot_tilde_new` takes no creation args and ignores any given (d_ctl.c);
                // hvcc's abstraction takes none.
                "snapshot~"
                    if sigctl
                        && !n.args.is_empty()
                        && patch.compat.rules().class_model() == ClassModel::Hvcc =>
                {
                    return Err(cerr::<Diag>(n, SIGCTL_ARGS_REFUSAL)
                        .id("SIGCTL_ARGS_REFUSAL")
                        .code(Code::BadArgument));
                }
                "threshold~" if sigctl => {
                    thr_args(n)?;
                }
                // Every box, fed or not: in the pd modes a symbol creation arg fails the box's
                // creation in Pd (`binop_arg_mode`); hvcc reads it as 0 with a warning.
                nm if binop_of_mode(nm, pd_arith).is_some() => {
                    let op = binop_of_mode(nm, pd_arith).expect("binop");
                    if pd_arith {
                        binop_arg_mode(n, op, true)?;
                    } else {
                        binop_arg(n, op)?;
                    }
                }
                // hvcc's unop abstractions (`libs/pd/abs.pd`...) have no
                // `\$1`, so an arg would be dropped silently: not verified, refused.
                nm if unop_of_mode(nm, pd_arith).is_some() && !n.args.is_empty() => {
                    return Err(cerr::<Diag>(
                        n,
                        "a control unop takes no creation arg in hvcc (its libs/pd abstraction \
                         has no `$1`), so one is not supported",
                    )
                    .code(Code::BadArgument));
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// The internal control buses: every `s`/`send` name and its receivers in hvcc's call order.
    #[allow(clippy::type_complexity)]
    fn bmc_buses(
        patch: &Patch,
    ) -> Result<(HashMap<usize, String>, HashMap<String, Vec<usize>>), Diag> {
        let mut send_name: HashMap<usize, String> = HashMap::new();
        let mut bus: HashMap<String, Vec<usize>> = HashMap::new();
        let pd = patch.compat.rules().refusal_text() == RefusalText::PdMode;
        for n in &patch.nodes {
            if is_send_obj(n) {
                send_name.insert(n.index.untyped(), bus_name_in(n, pd)?);
            } else if is_recv_obj(n) {
                bus.entry(bus_name_in(n, pd)?)
                    .or_default()
                    .push(n.index.untyped());
            }
        }
        // Deeper canvases first, then file (instantiation) order; a flat patch
        // has no nesting entries and keeps node-index = file order.
        let rank = |i: usize| match patch.nesting.get(&NodeId::from_untyped(i)) {
            Some((d, s)) => (std::cmp::Reverse(*d), *s),
            None => (std::cmp::Reverse(1), i),
        };
        for v in bus.values_mut() {
            if patch.compat.rules().order_rules() == OrderRules::Pd {
                // Pd's bus order, newest-created receiver first.
                v.sort_by_key(|i| std::cmp::Reverse(pd_bind_serial(patch, *i)));
            } else {
                v.sort_by_key(|i| rank(*i));
            }
        }
        Ok((send_name, bus))
    }

    /// The self-rearming check, the `,` / `;` sequence origins and their signal-reach refusal, the
    /// print-only set, and the message-box / print parse checks.
    fn bmc_seq_checks(
        patch: &Patch,
        out: &HashMap<(usize, OutletIdx), Vec<(usize, InletIdx)>>,
        send_name: &HashMap<usize, String>,
        bus: &HashMap<String, Vec<usize>>,
        origin: &HashMap<usize, usize>,
        timed: bool,
        line_static: bool,
    ) -> Result<(HashMap<usize, usize>, HashSet<usize>), Diag> {
        let node = |i: usize| {
            patch
                .node(NodeId::from_untyped(i))
                .ok_or_else(|| format!("control: edge endpoint node {} not found", i))
        };
        // An unbounded (self-rearming) timed stream is refused first.
        if timed {
            check_self_rearming(patch, out, send_name, bus)?;
        }
        // Message boxes with `,` / `;` (and the boxes their `;` parts became),
        // each mapped to the original box (named in diagnostics).
        let mut seq_origin: HashMap<usize, usize> = origin.clone();
        for n in &patch.nodes {
            if super::msg::is_seq_msg_in(patch.compat, n) {
                seq_origin.insert(n.index.untyped(), n.index.untyped());
            }
        }
        // A `,` / `;` message whose output can reach a signal object (line~,
        // phasor~, sig~, osc~) keeps its refusal. A path through a control `line`
        // the static schedule models (the pd modes; any `line` here is one, `bmc_prescan`) does not count: the line
        // takes the parts in order at the loadbang instant, as Pd's. On the build that models the lifted classes
        // (`line_static`) a message into a scalar input does not count either: a `sig~`, or an `osc~` / `phasor~`
        // frequency, whose every part sets the one value the signal reads, the last part's when they share an instant
        // (Pd's `sig_tilde_float`, the scalar inlet's float), on the loadbang instant and on a dispatch alike.
        {
            let line_out;
            let out_seq = if !timed && patch.compat.rules().order_rules() == OrderRules::Pd {
                let is_line = |i: usize| {
                    patch
                        .node(NodeId::from_untyped(i))
                        .is_some_and(|n| n.kind == NodeKind::Object && n.name == "line")
                };
                let scalar_set = |(d, di): &(usize, InletIdx)| {
                    line_static
                        && *di == InletIdx::new(0)
                        && patch.node(NodeId::from_untyped(*d)).is_some_and(|n| {
                            n.kind == NodeKind::Object
                                && matches!(n.name.as_str(), "sig~" | "osc~" | "phasor~")
                        })
                };
                line_out = out
                    .iter()
                    .filter(|((s, _), _)| !is_line(*s))
                    .map(|(k, v)| (*k, v.iter().filter(|d| !scalar_set(d)).copied().collect()))
                    .collect::<HashMap<_, Vec<(usize, InletIdx)>>>();
                &line_out
            } else {
                out
            };
            let mut seqs: Vec<(usize, usize)> = seq_origin.iter().map(|(a, b)| (*b, *a)).collect();
            seqs.sort_unstable();
            for (org, start) in seqs {
                if reaches_signal(patch, out_seq, send_name, bus, start) {
                    return Err(cerr::<Diag>(node(org)?, SEQ_REFUSAL).code(Code::StaticSchedule));
                }
            }
        }
        let mut print_only = print_only_nodes(patch, out, send_name, bus, &seq_origin, timed);
        // A `msg` box every one of whose edges is a dropped symbol-message edge into a
        // constant-argument hvcc-mode `biquad~` (`hv_biquad_drops_ctl_msg`) carries only the symbols hvcc's filter
        // receivers drop; nothing it sends reaches a real target, so it is print-only like a box every path of which
        // reaches a `print`. The edge is not in `out` (dropped in `bmc_edge`), so `print_only_nodes` cannot see it:
        // add such boxes here, so both this parse check and the run-time `Sim` (which reads this set) allow the symbol.
        // hilbert~'s `[msg clear]` fans to four such biquad~.
        let biquad_drop: HashSet<usize> = patch
            .nodes
            .iter()
            .filter(|n| {
                n.kind == NodeKind::Placeholder
                    && n.name == "msg"
                    && patch.edges.iter().any(|e| e.src_node == n.index)
                    && patch
                        .edges
                        .iter()
                        .filter(|e| e.src_node == n.index)
                        .all(|e| {
                            patch
                                .node(e.dst_node)
                                .map(|d| {
                                    super::msg::hv_biquad_drops_ctl_msg(patch, n, d, e.dst_inlet)
                                })
                                .unwrap_or(false)
                        })
            })
            .map(|n| n.index.untyped())
            .collect();
        print_only.extend(&biquad_drop);
        for n in &patch.nodes {
            if n.kind == NodeKind::Placeholder && n.name == "msg" {
                // On the pd modes' static schedule a symbol atom is a value of the simulation in a box whose targets
                // take one (`pd_box_targets_ready`); the simulation refuses it at a later box that cannot.
                let allow = (patch.compat.rules().route_rules() == RouteRules::Pd
                    && !timed
                    && super::sim::pd_box_targets_ready(patch, out, n))
                    || print_only.contains(&n.index.untyped())
                    || super::msg::pd_list_float_box(patch, out, n);
                // A dollar symbol (`$1-x`) is a symbol the simulation realises from the message: read where symbols are.
                let dollsym =
                    allow && patch.compat.rules().route_rules() == RouteRules::Pd && !timed;
                match seq_origin.get(&n.index.untyped()) {
                    Some(org) => {
                        let on = node(*org)?;
                        for part in super::msg::split_msg_in(patch.compat, n)?.local {
                            super::msg::parse_msg_tokens_pd(
                                patch.compat,
                                on,
                                &part,
                                allow,
                                dollsym,
                            )?;
                        }
                    }
                    None => {
                        super::msg::parse_msg_body_pd(patch.compat, n, allow, dollsym)?;
                    }
                }
            }
            if n.kind == NodeKind::Object && n.name == "print" {
                print_label(n)?;
            }
        }
        Ok((seq_origin, print_only))
    }

    /// The stateful-binop set, the list-fed inlets and the `snapshot~` / `threshold~` plan.
    #[allow(clippy::type_complexity)]
    fn bmc_binop_sigctl(
        patch: &Patch,
        out: &HashMap<(usize, OutletIdx), Vec<(usize, InletIdx)>>,
        send_name: &HashMap<usize, String>,
        bus: &HashMap<String, Vec<usize>>,
        sigctl: bool,
    ) -> Result<(HashSet<usize>, HashSet<(usize, InletIdx)>, Option<SigCtl>), Diag> {
        // hvcc's `HLangBinop.reduce`: `has_inlet_connection_format("cc")` (a
        // control connection on BOTH inlets) -> the stateful `__add`; `"c_"` ->
        // the constant `__add_k`. `div` is `libs/pd/div.pd`, whose `__intdiv` is
        // always the stateful form (its two abstraction inlets are wired).
        let binop_stateful: HashSet<usize> = patch
            .nodes
            .iter()
            .filter(|n| n.kind == NodeKind::Object)
            .filter_map(|n| {
                binop_of_mode(
                    &n.name,
                    patch.compat.rules().arith_rules() == ArithRules::PdArithmetic,
                )
                .map(|op| (n, op))
            })
            .filter(|(n, op)| {
                binop_always_stateful(*op)
                    || patch
                        .edges
                        .iter()
                        .any(|e| e.dst_node == n.index && e.dst_inlet == InletIdx::new(1))
            })
            .map(|(n, _)| n.index.untyped())
            .collect();
        let list_fed = list_fed_inlets(patch, out, send_name, bus);
        // At most one `snapshot~` and one `threshold~`; a `threshold~` bang reaches only
        // prints (directly or through bng's `__cast_b`), collected in hvcc's call order.
        let sigctl_plan = if sigctl {
            Self::bmc_sigctl_plan(patch, out)?
        } else {
            None
        };
        Ok((binop_stateful, list_fed, sigctl_plan))
    }

    /// The `snapshot~` / `threshold~` plan (the body of `bmc_binop_sigctl`'s `if sigctl` branch).
    fn bmc_sigctl_plan(
        patch: &Patch,
        out: &HashMap<(usize, OutletIdx), Vec<(usize, InletIdx)>>,
    ) -> Result<Option<SigCtl>, Diag> {
        let of = |c: &str| -> Vec<&Node> {
            patch
                .nodes
                .iter()
                .filter(|n| n.kind == NodeKind::Object && n.name == c)
                .collect()
        };
        let (snaps, thrs) = (of("snapshot~"), of("threshold~"));
        // Several `snapshot~`s on the root canvas are ordered as hvcc's signal
        // functions (`snapshot_signal_order`); a nested one next to another, or a second
        // `threshold~`, keeps its refusal.
        let nested = |n: &&Node| n.index >= NodeId::from_untyped(NESTED_INDEX_BASE);
        if (snaps.len() > 1 && snaps.iter().any(nested)) || thrs.len() > 1 {
            let (why, id) = if patch.compat.rules().refusal_text() == RefusalText::PdMode {
                (SIGCTL_MANY_REFUSAL_PD, "SIGCTL_MANY_REFUSAL_PD")
            } else {
                (SIGCTL_MANY_REFUSAL, "SIGCTL_MANY_REFUSAL")
            };
            return Err(cerr::<Diag>(
                if thrs.len() > 1 {
                    thrs[1]
                } else {
                    snaps.iter().copied().find(nested).unwrap_or(snaps[1])
                },
                why,
            )
            .code(Code::HvccGraph)
            .id(id));
        }
        let snaps = snapshot_signal_order(patch, &snaps);
        let thr = match thrs.first() {
            None => None,
            Some(t) => {
                let (t_val, t_deb, r_val, r_deb) = thr_args(t)?;
                let mut outs: [Vec<String>; 2] = [Vec::new(), Vec::new()];
                for (k, labels) in outs.iter_mut().enumerate() {
                    fn walk(
                        patch: &Patch,
                        out: &HashMap<(usize, OutletIdx), Vec<(usize, InletIdx)>>,
                        from: (usize, OutletIdx),
                        t: &Node,
                        labels: &mut Vec<String>,
                        depth: usize,
                    ) -> Result<(), Diag> {
                        let refusal = || {
                            cerr::<Diag>(t, SIGCTL_THR_OUT_REFUSAL)
                                .id("SIGCTL_THR_OUT_REFUSAL")
                                .code(Code::RuntimeValue)
                        };
                        if depth > MAX_DEPTH {
                            return Err(refusal());
                        }
                        for (d, di) in out.get(&from).cloned().unwrap_or_default() {
                            let dn = patch.node(NodeId::from_untyped(d)).ok_or_else(refusal)?;
                            if dn.kind == NodeKind::Object
                                && dn.name == "print"
                                && di == InletIdx::new(0)
                            {
                                labels.push(print_label(dn)?);
                            } else if dn.name == HV_CAST_B && di == InletIdx::new(0) {
                                walk(patch, out, (d, OutletIdx::new(0)), t, labels, depth + 1)?;
                            } else {
                                return Err(refusal());
                            }
                        }
                        Ok(())
                    }
                    walk(
                        patch,
                        out,
                        (t.index.untyped(), OutletIdx::new(k)),
                        t,
                        labels,
                        0,
                    )?;
                }
                Some(ThrPlan {
                    node: t.index.untyped(),
                    t_val,
                    t_deb,
                    r_val,
                    r_deb,
                    outs,
                    pd: patch.compat.rules().clock().is_pd(),
                })
            }
        };
        Ok(Some(SigCtl {
            snaps,
            thr,
            pd: patch.compat.rules().clock().is_pd(),
        }))
    }

    /// The runtime simulation and the finished `ControlPlan` (the timed path, the dispatch
    /// compaction, the line~ / phasor~ / osc~ / sig~ lists, the pd-mode ticks, the warnings).
    #[allow(clippy::too_many_arguments)]
    fn bmc_assemble(
        patch: &Patch,
        timed: bool,
        sigctl: bool,
        hl: &HostLess,
        out: HashMap<(usize, OutletIdx), Vec<(usize, InletIdx)>>,
        send_name: HashMap<usize, String>,
        bus: HashMap<String, Vec<usize>>,
        seq_origin: HashMap<usize, usize>,
        binop_stateful: HashSet<usize>,
        list_fed: HashSet<(usize, InletIdx)>,
        rand_init: HashMap<usize, u32>,
        phasor_mode: HashMap<usize, PhasorMode>,
        print_only: HashSet<usize>,
        syn_origin: HashMap<usize, (usize, String)>,
        (lifted, line_static): (HashSet<usize>, bool),
        sigctl_plan: Option<SigCtl>,
        defs: Vec<TableDef>,
        loadbangs: Vec<&Node>,
    ) -> Result<Option<ControlPlan>, Diag> {
        let mut sim = Sim {
            patch,
            out,
            send_name,
            bus,
            seq_origin,
            binop_k: HashMap::new(),
            binop_stateful,
            pd_binop_f1: HashMap::new(),
            var_val: HashMap::new(),
            pd_values: HashMap::new(),
            if_k: HashMap::new(),
            pack_vals: HashMap::new(),
            lists: HashMap::new(),
            rand_state: HashMap::new(),
            rand_init,
            pd_rand_f: HashMap::new(),
            list_deep: HashMap::new(),
            list_active: HashSet::new(),
            ls_sent_static: Default::default(),
            list_fed,
            syn_origin,
            lifted,
            sends: 0,
            print_only,
            phasor_mode: phasor_mode.clone(),
            dels: HashMap::new(),
            disp: Vec::new(),
            next_dfs: HashMap::new(),
            tq: if timed { Some(TState::default()) } else { None },
            tables: defs
                .iter()
                .map(|d| (d.name.clone(), d.init.clone()))
                .collect(),
            tab_cur: HashMap::new(),
            tab_x: HashMap::new(),
            sigctl,
            snap_k: sigctl_plan
                .as_ref()
                .map(|s| s.snaps.iter().enumerate().map(|(k, n)| (*n, k)).collect())
                .unwrap_or_default(),
            expr_args: HashMap::new(),
            meth_gen: HashMap::new(),
            msg_set: HashMap::new(),
            line_static,
            pd_lines: HashMap::new(),
            pd_line_in: HashMap::new(),
            disp_now: Vec::new(),
        };
        let mut root_ops = Vec::new();
        for lb in &loadbangs {
            sim.emit(
                lb.index.untyped(),
                OutletIdx::new(0),
                &[MAtom::Bang],
                None,
                &mut root_ops,
                0,
            )?;
        }
        let mut ls_sent: std::collections::BTreeSet<String> = Default::default();
        let timed_plan = if timed {
            if !root_ops.is_empty() {
                return Err("control: the timed path produced a signal update (internal)".into());
            }
            let (tp, sent) = explore_timed(sim.clone())?;
            ls_sent = sent;
            Some(tp)
        } else {
            None
        };
        // Every dispatch, in creation order (parents first). A del's state is
        // touched from one dispatch only, so this order cannot change any value.
        let dispatches = Self::bmc_dispatches(&mut sim)?;
        // A pd-mode `list store` `send` on the static schedule is an in-patch sender of the names it reached.
        ls_sent.extend(sim.ls_sent_static.iter().cloned());
        let lines: Vec<usize> = patch
            .nodes
            .iter()
            .filter(|n| n.kind == NodeKind::Object && n.name == "line~")
            .map(|n| n.index.untyped())
            .collect();
        let mut phasors: Vec<(usize, PhasorMode)> = phasor_mode.into_iter().collect();
        phasors.sort_unstable_by_key(|p| p.0);
        let (oscs, sigs) = Self::bmc_osc_sigs(patch)?;
        // pd mode delivers the static schedule on Pd's tick (only a plan
        // with no timed part: its prints and timers keep hvcc's timing).
        // Also a plan with no dispatch (loadbang only), whose line~ takes rule L;
        // with no dispatch there is no table and no A / TPT (lower/rt.rs `pd_tbl`).
        // In pdlang mode (`sample-clock`) on the sample clock. Each
        // dispatch at the start of the tick that holds its time (it was its own sample).
        let clock = patch.compat.rules().clock();
        let pd_ticks = (clock.is_pd() && timed_plan.is_none()).then(|| PdTicks {
            sclock: clock == Clock::SampleClock,
            ..pd_order(&dispatches)
        });
        Ok(Some(ControlPlan {
            pd_ticks,
            root_ops,
            dispatches,
            lines,
            phasors,
            oscs,
            sigs,
            timed: timed_plan,
            queue: None,
            no_host_input: Vec::new(),
            sigctl: sigctl_plan,
            warnings: hl
                .recv
                .iter()
                .filter(|(_, name)| !ls_sent.contains(name))
                .map(|(i, name)| {
                    // A receive that is lowered as a HOST receiver never gets here (the run-time queue
                    // takes the patch). This plan keeps the receive inert only where the queue does not take it: the receive
                    // has no outgoing connection (hvcc removes it), or an object that can send to a run-time-chosen name keeps
                    // "no sender" unproven, or the queue refuses the patch for another reason (`pdlang dev queue-diag` lists it).
                    // Where the queue refused the patch, `build_on_stack_lift` puts its refusal in the parenthesis.
                    unsent_receive_warning(patch, *i, name, UNSENT_QUEUE_NOT_TAKEN)
                })
                .collect(),
        }))
    }

    /// Every dispatch in creation order (parents first), the cancelled ones compacted away (the
    /// dispatch emit loop and compaction of `bmc_assemble`).
    fn bmc_dispatches(sim: &mut Sim) -> Result<Vec<Dispatch>, Diag> {
        // A plan of the build that models the lifted classes in the pd modes (`Sim::line_static`, where a dispatch
        // folds value computation, `Sim::folds_at`) fires its dispatches in Pd's order (`pd_order`'s key: time, the
        // parent's rank, the insertion rank), as Pd's scheduler does: a line's ticks and the dels interleave in time,
        // an object two of them reach (an `f`, a counter, a `pack`) sees their messages in that order, and a `del`
        // bang into a line finds every earlier tick fired and cancels the one pending. Every other plan fires them in
        // creation order, where no dispatch folds a value and a del's state is touched from one dispatch only.
        // In Pd's order the eligible dispatches (the root's and those of a fired parent, not cancelled) are kept in
        // a min-heap of that key: each one is pushed as it becomes eligible (when its parent fires, with the
        // parent's rank) and a cancelled one is dropped as it is popped, so a long ramp's tick chain is ordered in
        // O(D log D).
        let pd_timed = sim.line_static;
        let mut heap: std::collections::BinaryHeap<std::cmp::Reverse<(u64, u32, u32, usize)>> =
            Default::default();
        let mut pushed = 0;
        let mut k = 0;
        loop {
            let next = if pd_timed {
                if k == 0 {
                    // The loadbang instant's dispatches, before anything fired.
                    while pushed < sim.disp.len() {
                        let dfs = sim.disp[pushed].0.dfs;
                        let key = pd_order_key(sim.pd_now(Some(pushed)));
                        heap.push(std::cmp::Reverse((key, 0, dfs, pushed)));
                        pushed += 1;
                    }
                }
                let mut b = None;
                while let Some(std::cmp::Reverse(e)) = heap.pop() {
                    if !sim.disp[e.3].1 {
                        b = Some(e.3);
                        break;
                    }
                }
                b
            } else {
                (k < sim.disp.len()).then_some(k)
            };
            let Some(k1) = next else {
                break;
            };
            k += 1;
            if !sim.disp[k1].1 {
                let dn = sim.disp[k1].0.del_node;
                let mut ops = Vec::new();
                if sim.is_pd_line(dn) {
                    sim.pd_line_tick(dn, k1, &mut ops)?;
                } else {
                    if let Some(st) = sim.dels.get_mut(&dn) {
                        if st.pending == Some(k1) {
                            st.pending = None; // cDelay_clearExecutingMessage
                        }
                    }
                    sim.emit(dn, OutletIdx::new(0), &[MAtom::Bang], Some(k1), &mut ops, 0)?;
                }
                sim.disp[k1].0.ops = ops;
            }
            if pd_timed {
                // The dispatches `k1`'s propagation scheduled: eligible now, after the parent's rank `k`.
                while pushed < sim.disp.len() {
                    debug_assert_eq!(sim.disp[pushed].0.parent, Some(k1));
                    let dfs = sim.disp[pushed].0.dfs;
                    let key = pd_order_key(sim.pd_now(Some(pushed)));
                    heap.push(std::cmp::Reverse((key, k as u32, dfs, pushed)));
                    pushed += 1;
                }
            }
        }
        // Compact the cancelled entries away.
        let mut remap: Vec<Option<usize>> = vec![None; sim.disp.len()];
        let mut dispatches = Vec::new();
        for (i, (d, cancelled)) in sim.disp.iter().enumerate() {
            if *cancelled {
                continue;
            }
            let mut d = d.clone();
            d.parent = d
                .parent
                .map(|p| remap[p].expect("a live dispatch's parent is live"));
            remap[i] = Some(dispatches.len());
            dispatches.push(d);
        }
        // The bound is the line plan's once a message reached a line (the loadbang's or a del bang's).
        let line_plan = !sim.pd_lines.is_empty();
        if line_plan && dispatches.len() > MAX_LINE_DISPATCHES {
            return Err(diag!(
                "control: {} scheduled dispatches: {}",
                dispatches.len(),
                LINE_TICKS_REFUSAL
            )
            .id("LINE_TICKS_REFUSAL"));
        }
        if !line_plan && dispatches.len() > MAX_DISPATCHES {
            return Err(diag!(
                "control: {} scheduled del bangs: more than the {} supported",
                dispatches.len(),
                MAX_DISPATCHES
            ));
        }
        Ok(dispatches)
    }

    /// The message-driven `osc~` / `sig~` lists (the oscs / sigs loop of `bmc_assemble`).
    #[allow(clippy::type_complexity)]
    fn bmc_osc_sigs(patch: &Patch) -> Result<(Vec<usize>, Vec<(usize, f32)>), Diag> {
        // Message-driven sig~ / osc~ (a message edge from a firing
        // control source; an input-less bng carries nothing).
        let msg_driven = |i: usize| {
            patch.edges.iter().any(|e| {
                e.dst_node == NodeId::from_untyped(i)
                    && patch
                        .node(e.src_node)
                        .map(|s| !is_signal_obj(s) && s.name != "bng")
                        .unwrap_or(false)
            })
        };
        let mut oscs: Vec<usize> = Vec::new();
        let mut sigs: Vec<(usize, f32)> = Vec::new();
        for n in &patch.nodes {
            if n.kind != NodeKind::Object || !msg_driven(n.index.untyped()) {
                continue;
            }
            match n.name.as_str() {
                "osc~" => oscs.push(n.index.untyped()),
                "sig~" => {
                    let k = match n.args.as_slice() {
                        [] => 0.0,
                        [Arg::Num(v)] => c_float_literal(*v),
                        _ => {
                            return Err(cerr::<Diag>(
                                n,
                                "a message-driven sig~ needs no creation arg or one number",
                            )
                            .code(Code::BadArgument))
                        }
                    };
                    sigs.push((n.index.untyped(), k));
                }
                _ => {}
            }
        }
        Ok((oscs, sigs))
    }

    /// The drive mode of a `phasor~` node (`None`: no incoming edge).
    pub fn phasor_mode(&self, node: usize) -> Option<PhasorMode> {
        self.phasors.iter().find(|p| p.0 == node).map(|p| p.1)
    }

    /// Every op of the plan (root first, then dispatches in order).
    pub fn all_ops(&self) -> impl Iterator<Item = &CtlOp> {
        self.root_ops
            .iter()
            .chain(self.dispatches.iter().flat_map(|d| d.ops.iter()))
    }

    /// Reference implementation of the runtime order for one sample rate
    /// (unit tests + docs): per dispatch its timestamp, then the dispatch
    /// indices in delivery order. Mirrors the IR emitted by `lower`.
    #[cfg(test)]
    pub(crate) fn order_at(&self, sr: f64) -> (Vec<u32>, Vec<usize>) {
        let ts: Vec<u32> = {
            let mut ts = vec![0u32; self.dispatches.len()];
            for (i, d) in self.dispatches.iter().enumerate() {
                let p = d.parent.map(|p| ts[p]).unwrap_or(0);
                ts[i] = p.wrapping_add(ms2samples(d.ms, sr));
            }
            ts
        };
        let mut rank: Vec<Option<u32>> = vec![None; self.dispatches.len()];
        let mut order = Vec::new();
        for r in 0..self.dispatches.len() {
            let mut best: Option<(u32, u32, u32, usize)> = None;
            for (i, d) in self.dispatches.iter().enumerate() {
                if rank[i].is_some() {
                    continue;
                }
                let pr = match d.parent {
                    None => 0,
                    Some(p) => match rank[p] {
                        Some(x) => x,
                        None => continue,
                    },
                };
                let key = (ts[i], pr, d.dfs, i);
                if best
                    .map(|b| (key.0, key.1, key.2) < (b.0, b.1, b.2))
                    .unwrap_or(true)
                {
                    best = Some(key);
                }
            }
            let b = best.expect("a dispatch is always eligible");
            rank[b.3] = Some(r as u32 + 1);
            order.push(b.3);
        }
        (ts, order)
    }
}

/// One `cRandom_onMessage` inlet-0 step (HvControlRandom.c:32-33):
/// `state = (hv_uint32_t)(((unsigned long long) state * 279470273UL) % 4294967291UL)`,
/// output `((float)(state >> 9)) * 0.00000011920929f` (the C literal rounded to
/// binary32, one f32 multiply). Returns (new state, output).
pub(crate) fn random_step(state: u32) -> (u32, f32) {
    let s = ((state as u64 * 279_470_273u64) % 4_294_967_291u64) as u32;
    let f = ((s >> 9) as f32) * c_float_literal(0.000_000_119_209_29);
    (s, f)
}

/// `(hv_uint32_t) msg_getFloat(m, 0)` (HvControlRandom.c:40): truncation
/// toward zero; `None` where C leaves it undefined (NaN, integral part outside u32).
pub(crate) fn random_seed_of(f: f32) -> Option<u32> {
    if f.is_nan() || f <= -1.0 || f >= 4_294_967_296.0 {
        return None;
    }
    Some(f.trunc() as u32)
}

/// The node a host-parameter patch's signal-coupling refusal names: its first extern receive / send, or, in a patch
/// that is on this route only through `--host-send`, its first plain send or message box that sends to a listed name.
/// Does the run-time queue's refusal `qe` name its own cause, so that a patch the static path refused for its run-time
/// timing reports it after the static text: a queue refusal of [`is_new_queue_refusal`]'s list, or the queue's
/// refusal of a pd-mode `list fromsymbol` / `list tosymbol`, `fudiformat` / `fudiparse` or `oscformat` / `oscparse`.
fn queue_names_cause(qe: &Diag) -> bool {
    is_new_queue_refusal(qe)
        || qe.is_any(&[
            "PD_LIST_SYM_QUEUE_REFUSAL",
            "PD_FUDI_QUEUE_REFUSAL",
            "PD_OSC_QUEUE_REFUSAL",
        ])
}

/// The class-level text of a box's refusal `e`: the text after its `control: `X` (node N): ` prefix when it is
/// exactly one of [`super::warn::STATIC_CLASS_REFUSALS`], else `None` (a message-level cause, an appended cause).
fn class_level_refusal(e: &str) -> Option<&'static str> {
    let rest = e.strip_prefix("control: `")?;
    let (_, rest) = rest.split_once("` (node ")?;
    let (n, reason) = rest.split_once("): ")?;
    if n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    super::warn::STATIC_CLASS_REFUSALS
        .iter()
        .find(|t| **t == reason)
        .copied()
}

/// An atom of a message [`pd_sent`] follows.
#[derive(Clone, Debug, PartialEq)]
enum PostAtom {
    F(f64),
    S(String),
}

/// A message as Pd sends it: its selector (`float`, `bang`, `symbol`, `list` or another symbol) and its atoms.
type PostMsg = (String, Vec<PostAtom>);

/// A connection into a `sig~`'s inlet whose every message is one `sig~` has no method for ([`pd_sig_posts`]).
struct SigPost {
    /// The box sending it.
    src: usize,
    /// Each selector Pd's post names (`sig~: no method for '<selector>'`), in the order first sent.
    posts: Vec<String>,
    /// Whether the messages were followed from the boxes before `src` (else `src`'s class only ever sends a bang).
    followed: bool,
}

impl SigPost {
    /// Is the lift build's refusal at box `node` one this connection accounts for: `node` is a box the messages
    /// were followed through (the sending box, or a message box wired into it)?
    fn explains(&self, patch: &Patch, node: Option<usize>) -> bool {
        let Some(m) = node else { return false };
        self.followed
            && (m == self.src
                || patch.edges.iter().any(|e| {
                    e.src_node == NodeId::from_untyped(m)
                        && e.dst_node == NodeId::from_untyped(self.src)
                        && patch
                            .node(NodeId::from_untyped(m))
                            .is_some_and(|n| n.name == "msg")
                }))
    }
}

/// The refusal `e` of `patch` with the box it is about (`node`, its own and each joined cause's) listed with its
/// message box ([`Diag::send_part_of`]) when the desugaring made that box of a message box's `;` part
/// ([`Patch::pd_send_parts`]): the box the user wrote, which the text cannot name.
fn with_send_parts(patch: &Patch, mut e: Diag) -> Diag {
    if patch.pd_send_parts.is_empty() {
        return e;
    }
    if let Some(c) = e.cause.take() {
        e.cause = Some(Box::new(with_send_parts(patch, *c)));
    }
    match e
        .node
        .and_then(|n| Some((n, *patch.pd_send_parts.get(&n)?)))
    {
        Some((n, m)) => e.send_part_of(n, m),
        None => e,
    }
}

/// The box a refusal of the lift build names: the user's box of the library expansion it is in when set
/// ([`Diag::inside_any`]: the box of the patch a hidden box stands in), else its text's first `(node N)`.
fn lift_refused_node(le: &Diag) -> Option<usize> {
    if let Some((m, _)) = le.inside_any() {
        return Some(m.untyped());
    }
    let num = |s: &str| -> Option<usize> { s.split_once(')')?.0.parse().ok() };
    num(le.text().split_once("(node ")?.1)
}

/// Pd's messages, at the `sig~` inlets, that `sig~` has no method for: a bang or an empty list (`no method for
/// 'bang'`), a symbol (`'symbol'`) or a message of another selector (that selector). Pd posts `sig~: no method for
/// '...'` for each; the run-time queue drops them without a post and is Pd otherwise (measured against libpd in
/// both pd modes). A connection counts when every message it carries is one of them: an outlet that only ever sends
/// a bang (`until`, `bng`, `loadbang`, `metro`, `delay`, a `trigger` `b` outlet, a `select` match outlet), or a
/// constant message followed from message boxes through `list split`, `list append`, `unpack`, an open `spigot`
/// and a float `route` ([`pd_sent`]).
fn pd_sig_posts(patch: &Patch) -> Vec<SigPost> {
    let bangs = |n: &Node, outlet: OutletIdx| match n.name.as_str() {
        "until" | "bng" | "loadbang" | "metro" | "del" | "delay" => outlet == OutletIdx::new(0),
        "t" | "trigger" => {
            matches!(n.args.get(outlet.index()), Some(Arg::Sym(s)) if s == "b" || s == "bang")
        }
        // The match outlets (one for no or one argument), not the reject outlet.
        "sel" | "select" => outlet < OutletIdx::new(n.args.len().max(1)),
        _ => false,
    };
    let post = |m: &PostMsg| -> Option<String> {
        match (m.0.as_str(), m.1.as_slice()) {
            ("float", _) => None,
            ("list", []) | ("bang", _) => Some("bang".to_string()),
            ("list", _) => None,
            (sel, _) => Some(sel.to_string()),
        }
    };
    let mut out = Vec::new();
    for e in &patch.edges {
        let (Some(s), Some(d)) = (patch.node(e.src_node), patch.node(e.dst_node)) else {
            continue;
        };
        if d.kind != NodeKind::Object || d.name != "sig~" || e.dst_inlet != InletIdx::new(0) {
            continue;
        }
        if s.kind == NodeKind::Object && bangs(s, e.src_outlet) {
            out.push(SigPost {
                src: s.index.untyped(),
                posts: vec!["bang".to_string()],
                followed: false,
            });
            continue;
        }
        let mut seen = HashSet::new();
        let Some(msgs) = pd_sent(patch, s, e.src_outlet, &mut seen) else {
            continue;
        };
        let posts: Option<Vec<String>> = msgs.iter().map(post).collect();
        if let Some(posts) = posts.filter(|p| !p.is_empty()) {
            out.push(SigPost {
                src: s.index.untyped(),
                posts,
                followed: true,
            });
        }
    }
    out
}

/// The messages box `n`'s outlet sends in Pd, when they are known: the constant messages of message boxes (no
/// `$`, no `;` part, no message into the box that would change it) followed through the classes whose output is a
/// function of their left inlet's messages alone: `list split` and `list append` (nothing into the right inlet),
/// `unpack` (each atom of its outlet's type), `spigot` (open, nothing into the right inlet) and `route` with float
/// cases (nothing into a right inlet but lists of two atoms or more, which Pd's float inlet refuses with a post,
/// keeping the case, as the queue does). `None` for any other box, an unknown input or a loop.
fn pd_sent(
    patch: &Patch,
    n: &Node,
    outlet: OutletIdx,
    seen: &mut HashSet<usize>,
) -> Option<Vec<PostMsg>> {
    const MAX_MSGS: usize = 64;
    if !seen.insert(n.index.untyped()) {
        return None;
    }
    let into = |inlet: InletIdx| {
        patch
            .edges
            .iter()
            .filter(move |e| e.dst_node == n.index && e.dst_inlet == inlet)
    };
    let inputs = |inlet: InletIdx, seen: &mut HashSet<usize>| -> Option<Vec<PostMsg>> {
        let mut all = Vec::new();
        for e in into(inlet) {
            let src = patch.node(e.src_node)?;
            all.extend(pd_sent(patch, src, e.src_outlet, &mut seen.clone())?);
            if all.len() > MAX_MSGS {
                return None;
            }
        }
        Some(all)
    };
    let as_list = |m: &PostMsg| -> Vec<PostAtom> {
        match m.0.as_str() {
            "float" | "list" | "symbol" => m.1.clone(),
            "bang" => Vec::new(),
            sel => std::iter::once(PostAtom::S(sel.to_string()))
                .chain(m.1.iter().cloned())
                .collect(),
        }
    };
    let list = |a: Vec<PostAtom>| ("list".to_string(), a);
    let num = |i: usize| match n.args.get(i) {
        Some(Arg::Num(v)) => Some(*v),
        _ => None,
    };
    let r = if n.kind == NodeKind::Placeholder && n.name == "msg" {
        if outlet != OutletIdx::new(0) || n.body.iter().any(|t| t.contains('$')) {
            return None;
        }
        let changes = |m: &PostMsg| m.0.starts_with("set") || m.0.starts_with("add");
        if inputs(InletIdx::new(0), seen)?.iter().any(changes) {
            return None;
        }
        let sp = super::msg::split_msg_in(patch.compat, n).ok()?;
        if !sp.remote.is_empty() {
            return None;
        }
        let atom = |t: &String| match t.parse::<f64>() {
            Ok(v) if v.is_finite() => PostAtom::F(v),
            _ => PostAtom::S(t.clone()),
        };
        let mut msgs = Vec::new();
        for toks in &sp.local {
            let atoms: Vec<PostAtom> = toks.iter().map(atom).collect();
            msgs.push(match atoms.as_slice() {
                [] => continue,
                [PostAtom::F(_)] => ("float".to_string(), atoms),
                [PostAtom::F(_), ..] => list(atoms),
                [PostAtom::S(s)] if s == "bang" => ("bang".to_string(), Vec::new()),
                [PostAtom::S(s), PostAtom::S(_)] if s == "symbol" => {
                    ("symbol".to_string(), atoms[1..].to_vec())
                }
                [PostAtom::S(s), rest @ ..] if s == "list" => list(rest.to_vec()),
                [PostAtom::S(s), ..] if matches!(s.as_str(), "bang" | "float" | "symbol") => {
                    return None
                }
                [PostAtom::S(s), rest @ ..] => (s.clone(), rest.to_vec()),
            });
        }
        msgs
    } else if n.kind != NodeKind::Object {
        return None;
    } else {
        let no_right = |inlet: InletIdx| into(inlet).next().is_none();
        match (n.name.as_str(), n.args.first()) {
            ("list", Some(Arg::Sym(s)))
                if s == "split" && n.args.len() <= 2 && no_right(InletIdx::new(1)) =>
            {
                let k = match n.args.get(1) {
                    None => 0,
                    Some(Arg::Num(v)) if *v >= 0.0 && v.fract() == 0.0 => *v as usize,
                    _ => return None,
                };
                let mut out = Vec::new();
                for m in inputs(InletIdx::new(0), seen)? {
                    let a = as_list(&m);
                    match outlet.index() {
                        0 if a.len() >= k => out.push(list(a[..k].to_vec())),
                        1 if a.len() >= k => out.push(list(a[k..].to_vec())),
                        2 if a.len() < k => out.push(list(a)),
                        _ => {}
                    }
                }
                out
            }
            ("list", Some(Arg::Sym(s)))
                if s == "append" && outlet == OutletIdx::new(0) && no_right(InletIdx::new(1)) =>
            {
                let tail: Option<Vec<PostAtom>> = n.args[1..]
                    .iter()
                    .map(|a| match a {
                        Arg::Num(v) => Some(PostAtom::F(*v)),
                        Arg::Sym(s) if !s.contains('$') => Some(PostAtom::S(s.clone())),
                        Arg::Sym(_) => None,
                    })
                    .collect();
                let tail = tail?;
                inputs(InletIdx::new(0), seen)?
                    .iter()
                    .map(|m| list(as_list(m).into_iter().chain(tail.iter().cloned()).collect()))
                    .collect()
            }
            ("unpack", _) => {
                let ty = match n.args.get(outlet.index()) {
                    None if n.args.is_empty() && outlet < OutletIdx::new(2) => "f",
                    Some(Arg::Num(_)) => "f",
                    Some(Arg::Sym(t)) if matches!(t.as_str(), "f" | "float") => "f",
                    Some(Arg::Sym(t)) if matches!(t.as_str(), "s" | "symbol") => "s",
                    _ => return None,
                };
                let mut out = Vec::new();
                for m in inputs(InletIdx::new(0), seen)? {
                    match (ty, as_list(&m).get(outlet.index())) {
                        (_, None) => {}
                        ("f", Some(PostAtom::F(v))) => {
                            out.push(("float".to_string(), vec![PostAtom::F(*v)]))
                        }
                        ("s", Some(PostAtom::S(s))) => {
                            out.push(("symbol".to_string(), vec![PostAtom::S(s.clone())]))
                        }
                        // Pd posts `unpack: type mismatch`.
                        _ => return None,
                    }
                }
                out
            }
            ("spigot", _)
                if outlet == OutletIdx::new(0)
                    && no_right(InletIdx::new(1))
                    && num(0).is_some_and(|v| v != 0.0) =>
            {
                inputs(InletIdx::new(0), seen)?
            }
            ("route", Some(Arg::Num(_)))
                if outlet < OutletIdx::new(n.args.len())
                    && n.args.iter().all(|a| matches!(a, Arg::Num(_))) =>
            {
                // One case: its right inlet is Pd's float inlet, which refuses a list of two atoms or more.
                if !no_right(InletIdx::new(1))
                    && !inputs(InletIdx::new(1), seen)?
                        .iter()
                        .all(|m| m.0 == "list" && m.1.len() >= 2)
                {
                    return None;
                }
                let case = num(outlet.index())?;
                let mut out = Vec::new();
                for m in inputs(InletIdx::new(0), seen)? {
                    let a = match m.0.as_str() {
                        "float" | "list" => m.1,
                        _ => continue,
                    };
                    if !matches!(a.first(), Some(PostAtom::F(f)) if *f as f32 == case as f32) {
                        continue;
                    }
                    out.push(match a.get(1) {
                        Some(PostAtom::S(s)) => (s.clone(), a[2..].to_vec()),
                        _ => list(a[1..].to_vec()),
                    });
                }
                out
            }
            ("loadbang", _) if outlet == OutletIdx::new(0) => {
                vec![("bang".to_string(), Vec::new())]
            }
            ("t" | "trigger", _) if matches!(n.args.get(outlet.index()), Some(Arg::Sym(s)) if s == "b" || s == "bang") =>
            {
                vec![("bang".to_string(), Vec::new())]
            }
            _ => return None,
        }
    };
    (r.len() <= MAX_MSGS).then_some(r)
}

fn host_param_node(patch: &Patch) -> &Node {
    if let Some(n) = patch
        .nodes
        .iter()
        .find(|n| matches!(extern_decl(n), Ok(Some(_))))
    {
        return n;
    }
    let named = super::named_host_sends(patch);
    let sends_named = |n: &Node| {
        if is_send_obj(n) {
            matches!(n.args.first(), Some(Arg::Sym(s)) if named.contains_key(s))
        } else {
            super::msg::is_seq_msg_in(patch.compat, n)
        }
    };
    patch
        .nodes
        .iter()
        .find(|n| sends_named(n))
        .or(patch.nodes.first())
        .expect("a host-parameter patch has a node")
}

/// The plan of a run-time queue entry that takes the patch as decoupled from the signal graph. In libpd / pdlang mode
/// a decoupled patch can still hold a message-driven `sig~` the queue gives a cell: one the lowering synthesizes for a
/// message-fed `clip~` bound (`expand_clip_controls`), which the entry's coupling test reads as part of the signal
/// graph. Its cell is the plan's `sigs` entry, as on the coupled entries (`queue_plan_with_signal_cells`), so the
/// lowering reads that `sig~` from its cell. hvcc mode, and a queue with no such cell, give the plan with no `sigs`
/// (the lowering refuses a connected `sig~` it does not list).
pub(super) fn queue_only_plan(patch: &Patch, q: super::QueuePlan) -> ControlPlan {
    let sigs = if patch.compat.rules().route_rules() == RouteRules::Pd {
        q.sig_cells
            .iter()
            .map(|(node, c)| (*node, q.cells[(*c).index()]))
            .collect()
    } else {
        Vec::new()
    };
    ControlPlan {
        queue: Some(q),
        sigs,
        ..ControlPlan::default()
    }
}

/// hvcc's `(hv_uint32_t)(hv_max_f(0.0f, ms) * sampleRate / 1000.0)`
/// (HeavyContext.hpp:39) — the reference for the IR's init arithmetic.
pub fn ms2samples(ms: f32, sr: f64) -> u32 {
    let m = if ms > 0.0 { ms } else { 0.0 }; // fmaxf(0, ms): NaN -> 0
    (m as f64 * sr / 1000.0) as u32
}

/// Pd's `TIMEUNITPERMSEC`
/// (`m_sched.c:21`: 32 * 441 Pd time units per ms).
pub const PD_UNITS_PER_MS: f64 = 32.0 * 441.0;

/// Pd's `SYSTIMEPERTICK` at sample rate `sr`, as `m_sched.c:21-24` computes it:
/// `(double)((float)64 / (float)sr) * 14112000` (the tick length is rounded to binary32 first).
pub fn pd_tpt(sr: f64) -> f64 {
    (64.0f32 / sr as f32) as f64 * (PD_UNITS_PER_MS * 1000.0)
}

/// The Pd time of a `clock_delay(ms)` set at Pd time `parent`:
/// `parent + 14112 * (double) ms` (`m_sched.c:113-119`), with a negative / NaN delay as 0 (`x_time.c`
/// `delay_ft` clamps at 0; pdlang's `ms2samples` maps NaN to 0 alike).
pub fn pd_time(parent: f64, ms: f32) -> f64 {
    pd_time_u(parent, ms, 1.0)
}

/// [`pd_time`] of a clock with a creation time unit `unit` (ms, `parsetimeunits`; 1.0 = no unit): `clock_delay`
/// (`m_sched.c:113-122`) adds `c_unit * delaytime` with `c_unit = (double) unit * TIMEUNITPERMSEC`, so the unit
/// multiplies the 14112 first. With `unit == 1.0` this is `pd_time` bit for bit.
pub fn pd_time_u(parent: f64, ms: f32, unit: f32) -> f64 {
    let m = if ms > 0.0 { ms } else { 0.0 };
    parent + (unit as f64 * PD_UNITS_PER_MS) * m as f64
}

/// The slack added before the floor of
/// [`pd_print_ts`], in samples (2^-7, below the `%.3f` ms rounding of the print shims, 0.024 samples at 48 kHz).
pub const PD_PRINT_EPS: f64 = 1.0 / 128.0;

/// The sample a pd-mode `print` reports for a message of Pd time `s` at sample rate `sr`:
/// `floor(s * 64 / TPT + PD_PRINT_EPS)`, saturated to u32. Pd's logical time while the print runs
/// (`clock_getlogicaltime`, `m_sched.c:147-150`) is `s` (the clock's own `c_settime`, `m_sched.c:365-390`, or `A`
/// for a host message); Pd computes 64 samples per `TPT` ([`pd_tpt`]), so `s * 64 / TPT` is the sample index that
/// time falls on in Pd's own audio stream. The slack absorbs the f64 rounding of `A`'s accumulation and of the
/// binary32 tick: a tick start reports `64 k`, not `64 k - 1`. The IR computes the same expression.
pub fn pd_print_ts(s: f64, sr: f64) -> u32 {
    let x = s * 64.0 / pd_tpt(sr) + PD_PRINT_EPS;
    // `as` saturates (NaN -> 0), as the IR's `fptoui.sat`.
    x.floor() as u32
}

/// The sample at which a message of Pd time `s` takes effect at sample rate `sr`:
/// `64 * k` for the tick k with `A_k <= s < A_(k+1)`, `A_0 = 0`, `A_(k+1) = A_k + TPT` accumulated in
/// f64 exactly as `sched_tick` does (`m_sched.c:365-390`). A reference model (unit tests); the IR does
/// the same accumulation at run time. Panics past 2^26 ticks (a test bound, never reached by a case).
pub fn pd_effect(s: f64, sr: f64) -> u32 {
    let p = pd_tpt(sr);
    let mut a = 0.0f64;
    for k in 0..(1u32 << 26) {
        let next = a + p;
        if s < next {
            return 64 * k;
        }
        a = next;
    }
    panic!("pd_effect: Pd time {} beyond the model's bound", s)
}

/// The pd-mode delivery order of a static schedule. Every dispatch's Pd time is
/// `pd_time(parent's, ms)` (the root at 0); dispatches run in `(s, set order)`, set order being the
/// parent's own rank (the root first) and then the insertion rank `dfs` within the parent's propagation
/// (`clock_set` inserts after every clock with the same or an earlier time, `m_sched.c:88-111`). The same
/// selection as [`ControlPlan::order_at`] with hvcc's truncated sample replaced by `s`, so it does not
/// depend on the sample rate and is done here, at compile time.
pub(super) fn pd_order(dispatches: &[Dispatch]) -> PdTicks {
    let mut s = vec![0.0f64; dispatches.len()];
    for (i, d) in dispatches.iter().enumerate() {
        let p = d.parent.map(|p| s[p]).unwrap_or(0.0);
        s[i] = pd_time_u(p, d.ms, d.unit);
    }
    let keys: Vec<u64> = s.iter().map(|v| pd_order_key(*v)).collect();
    let ord = sched_order(dispatches, &keys);
    PdTicks {
        s: ord.iter().map(|i| s[*i]).collect(),
        ord,
        ..PdTicks::default()
    }
}

/// A Pd time as a `u64` that sorts as the time does (`f64::total_cmp`'s order: a time here is never NaN, and
/// never below zero, where `-0.0 < 0.0` would differ from `<`).
pub(super) fn pd_order_key(s: f64) -> u64 {
    let b = s.to_bits();
    if b >> 63 == 1 {
        !b
    } else {
        b | (1 << 63)
    }
}

/// The delivery order of `dispatches` by `key` (one per dispatch, its time): repeatedly the smallest `(key,
/// rank(parent), dfs, index)` among the not-yet-ranked dispatches whose parent is ranked, the root's rank 0 and the
/// first chosen rank 1 (as [`ControlPlan::order_at`] selects). A min-heap holds the eligible ones, each pushed
/// when its parent is ranked: O(D log D).
fn sched_order(dispatches: &[Dispatch], key: &[u64]) -> Vec<usize> {
    use std::cmp::Reverse;
    let mut kids: Vec<Vec<usize>> = vec![Vec::new(); dispatches.len()];
    let mut heap = std::collections::BinaryHeap::new();
    for (i, d) in dispatches.iter().enumerate() {
        match d.parent {
            None => heap.push(Reverse((key[i], 0u32, d.dfs, i))),
            Some(p) => kids[p].push(i),
        }
    }
    let mut ord = Vec::with_capacity(dispatches.len());
    while let Some(Reverse((_, _, _, i))) = heap.pop() {
        ord.push(i);
        let r = ord.len() as u32;
        for &c in &kids[i] {
            heap.push(Reverse((key[c], r, dispatches[c].dfs, c)));
        }
    }
    assert_eq!(ord.len(), dispatches.len(), "a dispatch is always eligible");
    ord
}

impl ControlPlan {
    /// pdlang mode's (`sample-clock`) dispatch order, sorted at compile time: per dispatch its sample-clock time
    /// (`s(parent) + sclock_units_u(pd_ms(ms), unit)`, exact constants, so the order does not depend on the sample
    /// rate), then the dispatch indices in delivery order (`sched_order`, the key compared unsigned as the IR's
    /// unrolled selection compares it). `lower/rt.rs` takes it past [`MAX_DISPATCHES`] dispatches, where the
    /// unrolled O(D^2) selection at init would grow too large.
    pub fn sclock_order(&self) -> (Vec<i64>, Vec<usize>) {
        let c = super::sclock_rule();
        let mut ts = vec![0i64; self.dispatches.len()];
        for (i, d) in self.dispatches.iter().enumerate() {
            let p = d.parent.map_or(0, |p| ts[p]);
            ts[i] = p.wrapping_add(super::sclock_units_u(super::pd_ms(d.ms), d.unit, c));
        }
        let keys: Vec<u64> = ts.iter().map(|t| *t as u64).collect();
        let ord = sched_order(&self.dispatches, &keys);
        (ts, ord)
    }
}

/// The plan of a MIDI patch (a MIDI input object, a user `[r __hv_<x>in]` or a MIDI output
/// object; `m` is that node, `why` its refusal text) whose control part has an edge to or from a signal object. hvcc
/// puts a host MIDI message on the one scheduler queue every control message uses and dispatches it per sample before
/// that sample's signal functions, exactly as a host parameter's message, and
/// an extern MIDI output send calls the send hook inside that dispatch. So the patch takes the host-parameter
/// path's coupling rules (plan.rs `has_host_param` branch): a coupling that path does not lower is
/// refused with `why` and the first failing coupling (or the queue's own refusal) appended.
pub(super) fn midi_signal_plan(
    patch: &Patch,
    m: &Node,
    (why, id): (&str, &'static str),
    adc_ok: bool,
) -> Result<Option<ControlPlan>, Diag> {
    let refuse = |cause: &Diag| {
        coded_as(
            queue_refuses(cerr::<Diag>(m, why).id(id), cause.clone()),
            cause,
        )
    };
    if !param_coupling_ok_c67(patch) {
        // hvcc's own error first (HLangBinop's 'm' format).
        if let Some(n) = mixed_binop_inlet(patch) {
            return Err(binop_mix_refusal(patch, n));
        }
        return Err(refuse(&first_coupling_failure(patch)));
    }
    if !param_coupling_ok_c62(patch) {
        // A coupling only the queue targets allow: the class check first, as the host-parameter path.
        // `adc_ok` is true for a plain host receiver (it only exists on the ctx ABI, which lowers `adc~`; lower runs
        // the class check again with the ABI's own answer, so the render ABI still refuses an `adc~` with its text).
        return match check_lowered_classes_opts(patch, adc_ok).and_then(|_| build_queue(patch)) {
            Ok(q) => Ok(Some(queue_plan_with_signal_cells(patch, q))),
            Err(qe) => Err(refuse(&qe)),
        };
    }
    build_queue(patch).map(|q| Some(queue_plan_with_signal_cells(patch, q)))
}

/// A receive's place in Pd's creation order, for the libpd / pdlang bus order. Pd's
/// `pd_bind` puts a new binding at the HEAD of the name's bind list, so a send, a `;` message or a host message calls
/// the receivers newest-created first: the REVERSE of creation order, whatever the canvas depth (probes r1-r4,
/// `crates/pdlang-control/testdata/pdrecvorder/`). Pd creates the objects in the file's text order, a sub-patch's and an
/// inlined abstraction instance's contents at their place in it, which is `Patch::nesting`'s serial (a flat patch has
/// none and its node index is the file order). A GUI's generated receive (desugar_gui's body tag) binds where its GUI
/// is created.
pub(super) fn pd_bind_serial(patch: &Patch, i: usize) -> usize {
    // A load / run serial (`pd_load_bind_serial`, `pd_run_bind_serial`) is past every node index: no node, no entry.
    let node = |i: usize| u32::try_from(i).ok().map(|_| NodeId::from_untyped(i));
    let i = match node(i).and_then(|n| patch.node(n)) {
        Some(n) if n.body.len() == 3 && n.body[0] == GUI_GEN_TAG => n.body[2].parse().unwrap_or(i),
        _ => i,
    };
    node(i)
        .and_then(|n| patch.nesting.get(&n))
        .map(|(_, s)| *s)
        .unwrap_or(i)
}

/// The [`pd_bind_serial`] of the `k`-th binding made at load rather than at creation (a name a nameless `value` takes
/// once at load, symvals.rs `pd_value_folds`): after every box's creation, so first in its name's bus. A generated
/// node carries it as its body's serial (the `GUI_GEN_TAG` form [`pd_bind_serial`] reads).
pub(super) fn pd_load_bind_serial(k: usize) -> usize {
    (usize::MAX >> 2) + k
}

/// The [`pd_bind_serial`] of the `k`-th binding made while the patch runs (an ELSE `receiver` re-bound by a `symbol`,
/// elsereceiver.rs): after every creation-time and load-time binding ([`pd_load_bind_serial`]), so first in its
/// name's bus, as `pd_bind` puts the newest binding.
pub(super) fn pd_run_bind_serial(k: usize) -> usize {
    (usize::MAX >> 1) + k
}

/// The place in Pd's creation order (as [`pd_bind_serial`]) where table `name` binds its name, for the libpd /
/// pdlang bus order of a message sent to a name that a table and `receive` boxes share (docs/DESIGN-control-runtime.md,
/// "A name bound by a table and receives"). A `table NAME` / `array define NAME` box binds when it is created
/// (`table_new` / `table_donew`, g_array.c): its own serial. An `#X array` binds when its record is read
/// (`graph_array`, g_array.c), inside its graph canvas, whose box takes its serial at the canvas's `#X restore`, just
/// after the array; a graph holds no other box, so the graph box's serial orders the array against every receive. The
/// patch keeps no record position for an `#X array` (`Patch::arrays` is in file order, without its canvas), so the
/// array is matched to its graph by order: the root file's sub-canvases that created no box (no node and no
/// `Patch::nesting` entry in their index range: a later pass that drops a box keeps its `nesting` entry), in
/// canvas-id (header) order, one array each. `None` when that match is not one to one (a graph of two arrays, an
/// empty `[pd]` sub-patch, an unflattened patch) or no table of the name is found: the caller refuses the shared name.
pub(super) fn pd_table_bind_serial(patch: &Patch, name: &str) -> Option<usize> {
    if let Some(t) = patch.nodes.iter().find(|t| {
        t.kind == NodeKind::Object
            && ((t.name == "table" && matches!(t.args.first(), Some(Arg::Sym(s)) if s == name))
                || (super::prims::is_pd_array_box(t)
                    && matches!(
                        super::prims::pd_array_args(t),
                        Ok((super::prims::PdArrayOp::Define, tn, _, _)) if tn == name
                    )))
    }) {
        return Some(pd_bind_serial(patch, t.index.untyped()));
    }
    let k = patch
        .arrays
        .iter()
        .position(|a| a.name.split(' ').next() == Some(name))?;
    let sub = crate::pdparse::SUB_BASE;
    let in_root_file = |mut c: usize| loop {
        match patch.pd_canvases.get(&c) {
            Some(pc) if pc.abstraction => return false,
            Some(pc) => c = pc.parent,
            None => return c == 0,
        }
    };
    let graphs: Vec<usize> = patch
        .pd_canvases
        .iter()
        .filter(|(c, _)| {
            in_root_file(**c)
                && !patch.nodes.iter().any(|n| n.index.untyped() / sub == **c)
                && patch
                    .nesting
                    .range(NodeId::from_untyped(**c * sub)..NodeId::from_untyped((**c + 1) * sub))
                    .next()
                    .is_none()
        })
        .map(|(_, pc)| pc.parent * sub + pc.ordinal)
        .collect();
    if graphs.len() != patch.arrays.len() {
        return None;
    }
    patch
        .nesting
        .get(&NodeId::from_untyped(graphs[k]))
        .map(|(_, s)| *s)
}

/// How many of `rs` (a name's receivers in Pd's bus order, newest-created first; `key` gives each one's creation
/// serial) Pd calls before the write of table `name` that shares the name: those created after the table
/// ([`pd_table_bind_serial`]). `None` when the table's place is not known.
pub(super) fn pd_table_bind_split(
    patch: &Patch,
    name: &str,
    rs: &[usize],
    key: impl Fn(usize) -> usize,
) -> Option<usize> {
    let ts = pd_table_bind_serial(patch, name)?;
    Some(rs.iter().take_while(|r| key(**r) > ts).count())
}

/// A libpd / pdlang-mode `delay` / `metro` / `timer` whose creation tempo and unit are not a fixed multiple of a
/// millisecond: a sample unit (`samp`, `persamp`: Pd's `clock_setunit` makes the clock count samples, which depend on
/// the run-time sample rate). Pd's `delay_new` /
/// `metro_new` / `timer_new` call `parsetimeunits` and `clock_setunit` when the tempo arg is not 0 (libpd.a x_time.o).
/// The units that are a ms multiple are [`pd_creation_unit`].
pub(crate) const PD_CLOCK_UNIT_REFUSAL: &str =
    "a creation tempo / time unit other than 1 millisecond (Pd's time units, \
     `parsetimeunits` / `clock_setunit`) is not supported in libpd / pdlang mode";

/// A libpd / pdlang-mode `tempo` message (Pd's `delay_tempo` / `metro_tempo` /
/// `timer_tempo`: a run-time clock unit, `clock_setunit`, which rescales a pending timeout). pdlang's clocks have no
/// unit, so the message would act as a bang (delay.pd's / the pd metro's default arm).
pub(crate) const PD_TEMPO_METHOD_REFUSAL: &str =
    "a `tempo` message (Pd's run-time time units, `clock_setunit`) is not \
     supported in libpd / pdlang mode";

/// A fed libpd / pdlang-mode `tgl` with the init flag, saved on, and a nonzero value
/// other than 1. `lower_iemgui_init` (desugar.rs) inlines such a tgl as tgl.pd's `[f 0]` -> `[== 0]`, which toggles
/// between 0 and 1, not Pd's nonzero.
pub(crate) const PD_TGL_INIT_NONZERO_REFUSAL: &str =
    "a fed `tgl` with the init flag, saved on, and a nonzero value other \
     than 1 is not supported in libpd / pdlang mode (the init lowering toggles 0 / 1)";

/// The Pd classes with a clock unit (`tempo` method or creation units) or, for `pipe`, a clock fed by messages:
/// a `tempo` message into any of them is refused in the pd modes (Pd's `pipe` has no `tempo` method: an error,
/// the message is dropped; pdlang's pipe_list would read it as a list).
const PD_CLOCK_CLASSES: [&str; 5] = ["delay", "del", "metro", "timer", "pipe"];

/// The libpd / pdlang-mode plan-time checks of Pd's clock units and tgl's init
/// nonzero (every control path passes `build_on_stack`). hvcc mode: no check.
pub(super) fn check_pd_clock_units(patch: &Patch) -> Result<(), Diag> {
    if !patch.compat.rules().clock().is_pd() {
        return Ok(());
    }
    // (A) creation units: `delay T tempo unit`, `metro T tempo unit`, `timer tempo unit`.
    for n in patch.nodes.iter().filter(|n| n.kind == NodeKind::Object) {
        let at = match n.name.as_str() {
            "delay" | "del" | "metro" => 1,
            "timer" => 0,
            _ => continue,
        };
        pd_creation_unit(n, at)?;
    }
    // (B) a `tempo` message box.
    let clocks: Vec<&Node> = patch
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Object && PD_CLOCK_CLASSES.contains(&n.name.as_str()))
        .collect();
    if let Some(first) = clocks.first() {
        for n in patch
            .nodes
            .iter()
            .filter(|n| n.kind == NodeKind::Placeholder && n.name == "msg")
        {
            if !msg_sends_tempo(n) {
                continue;
            }
            let direct = patch.edges.iter().find_map(|e| {
                (e.src_node == n.index)
                    .then(|| clocks.iter().find(|c| c.index == e.dst_node))
                    .flatten()
            });
            let why = match direct {
                Some(c) => format!("{}: this message box sends it to `{}`", PD_TEMPO_METHOD_REFUSAL, c.name),
                None => format!(
                    "{}: this message box sends it and the patch holds a `{}` (where the message goes is not \
                     traced: every `tempo` message box is refused in a patch with a delay / metro / timer / pipe)",
                    PD_TEMPO_METHOD_REFUSAL, first.name
                ),
            };
            return Err(cerr::<Diag>(n, &why).code(Code::TimeUnit));
        }
    }
    // (C) a fed init-on tgl with a nonzero other than 1.
    for n in patch
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Object && n.name == "tgl")
    {
        let on = matches!(iemgui_init_value(n), Some(v) if v != 0.0);
        if on && pd_tgl_nonzero(n) != 1.0 && patch.edges.iter().any(|e| e.dst_node == n.index) {
            return Err(cerr(n, PD_TGL_INIT_NONZERO_REFUSAL));
        }
    }
    Ok(())
}

/// `parsetimeunits` (`src/x_time.c:17-56`, Pd 0.56-5) for the units that are a fixed multiple of a millisecond: the
/// unit in ms as Pd stores it, a `t_float` of the double quotient or product. `amount <= 0` is 1; a name starting
/// `per` divides (`permillisecond`, `permsec`, `persec*`, `permin*`), a plain one multiplies (`millisecond`, `msec`,
/// `sec*`, `min*`). `None`: a sample unit (`sam*`, `persam*`: it depends on the run-time sample rate), the empty
/// name and any other name (Pd posts an error and uses 1 ms: [`pd_creation_unit`] reads those as 1 ms).
fn pd_parse_time_unit(amount: f32, name: &str) -> Option<f32> {
    let amount = if amount <= 0.0 { 1.0 } else { amount } as f64;
    if let Some(s) = name.strip_prefix("per") {
        if s == "millisecond" || s == "msec" {
            Some((1.0 / amount) as f32)
        } else if s.starts_with("sec") {
            Some((1000.0 / amount) as f32)
        } else if s.starts_with("min") {
            Some((60000.0 / amount) as f32)
        } else {
            None
        }
    } else if name == "millisecond" || name == "msec" {
        Some(amount as f32)
    } else if name.starts_with("sec") {
        Some((1000.0 * amount) as f32)
    } else if name.starts_with("min") {
        Some((60000.0 * amount) as f32)
    } else {
        None
    }
}

/// `delay_new` / `metro_new` / `timer_new` + `parsetimeunits` (x_time.o): the clock unit in ms (1.0 = the base, no
/// `clock_setunit`) of the creation tempo and unit args (index `at`, `at + 1`). It is 1 when the tempo is missing or
/// 0 (Pd reads no unit then), when the unit is `msec` / `millisecond` and the amount is 1 (or <= 0), for a missing
/// unit or a float 0 unit (Pd's empty unit: it posts "tempo setting needs time unit" and uses 1 ms) and for any
/// unknown name, `ms` among them (Pd posts `<name>: unknown time unit` and uses 1 ms). Any other fixed multiple of
/// a millisecond (`sec`, `min`, `per...`, `msec` with another amount) is that multiple; a sample unit is refused. A
/// symbol tempo or a nonzero float unit is Pd's "bad arguments" (the object is not created).
pub(super) fn pd_creation_unit(n: &Node, at: usize) -> Result<f32, Diag> {
    let tempo = match n.args.get(at) {
        None => return Ok(1.0),
        Some(Arg::Num(t)) => *t as f32,
        Some(Arg::Sym(_)) => {
            return Err(cerr::<Diag>(
                n,
                &format!(
                    "`{}` creation arg {} (the tempo) is not a number: vanilla Pd does not create the object \
                     (bad arguments)",
                    n.name,
                    at + 1
                ),
            ).code(Code::BadArgument))
        }
    };
    if tempo == 0.0 {
        return Ok(1.0);
    }
    let unit = match n.args.get(at + 1) {
        Some(Arg::Sym(s)) => s.as_str(),
        // `pd_typedmess` passes a float 0 in the `A_DEFSYM` slot as the empty symbol (m_class.c), which
        // `parsetimeunits` posts as a missing unit and reads as 1 ms.
        Some(Arg::Num(u)) if *u == 0.0 => return Ok(1.0),
        Some(Arg::Num(_)) => {
            return Err(cerr::<Diag>(
                n,
                &format!(
                    "`{}` creation arg {} (the time unit) is not a symbol: vanilla Pd does not create the object \
                     (bad arguments)",
                    n.name,
                    at + 2
                ),
            )
            .code(Code::TimeUnit))
        }
        None => "",
    };
    if let Some(u) = pd_parse_time_unit(tempo, unit) {
        return Ok(u);
    }
    // `parsetimeunits`' fail branch: a missing unit ("tempo setting needs time unit") or an unknown name
    // (`<name>: unknown time unit`, `ms` among them) is posted and read as 1 ms.
    if !pd_is_sample_unit(unit) {
        return Ok(1.0);
    }
    Err(cerr::<Diag>(
        n,
        &format!(
            "{}: `{} {}{} {}`",
            PD_CLOCK_UNIT_REFUSAL,
            n.name,
            n.args
                .iter()
                .take(at)
                .map(|a| format!("{} ", arg_text(a)))
                .collect::<String>(),
            arg_text(&Arg::Num(tempo as f64)),
            unit
        ),
    )
    .code(Code::TimeUnit))
}

/// A sample unit of `parsetimeunits`: a name starting `sam` or `persam` (`*samps = 1`: the clock counts samples).
fn pd_is_sample_unit(name: &str) -> bool {
    name.strip_prefix("per").unwrap_or(name).starts_with("sam")
}

fn arg_text(a: &Arg) -> String {
    match a {
        Arg::Num(v) => format!("{}", *v as f32),
        Arg::Sym(s) => s.clone(),
    }
}

/// A message box one of whose messages (at the start of the box, after a `\,`, or after a `\;` and its receiver
/// name) starts with `tempo`. The box's raw tokens are read (split_msg reads a leading `\;` part as local).
fn msg_sends_tempo(n: &Node) -> bool {
    let mut start = true;
    let mut recv = false;
    for t in &n.body {
        match t.as_str() {
            "\\," => start = true,
            "\\;" => recv = true,
            _ if recv => {
                recv = false;
                start = true;
            }
            "tempo" if start => return true,
            _ => start = false,
        }
    }
    false
}

/// Why a message into a libpd / pdlang-mode `tabreceive~` is not lowered: its only method is `set`, which renames the
/// table it copies at run time (a `set` message box wired in, or a float / bang / list, which Pd rejects).
pub(crate) const PD_TABRECV_MSG_REFUSAL: &str =
    "a message into `tabreceive~` is not lowered: its only method is `set`, which re-targets it at run time (a float, \
     bang or list into it is a Pd error)";

/// Why a message into a libpd / pdlang-mode `tabsend~` is not lowered: its only method is `set`, which renames the
/// table it writes at run time, and a float into its main signal inlet is the scalar it writes when no signal is
/// connected (neither is built).
/// Why a pd-mode `clear` into `delwrite~` is refused on the static schedule.
pub(crate) const PD_DELWRITE_CLEAR_REFUSAL: &str =
    "the `clear` message is not lowered (Pd's `clear` zeroes the delay line)";

pub(crate) const PD_TABSEND_MSG_REFUSAL: &str =
    "a message into `tabsend~` is not lowered: a `set` re-targets it at run time, and a float into its signal inlet \
     is the scalar it writes when no signal is connected";

/// Why a pd-mode `tabwrite~` patch's message into a signal object is not lowered (the queue
/// path it takes lowers the run-time queue's signal targets and `tabwrite~` commands only).
pub(crate) const PD_TABW_COUPLING_REFUSAL: &str =
    "a patch with a message-driven `tabwrite~` is lowered on the run-time queue, which does not lower this message \
     into a signal object";

/// [`PD_TABW_COUPLING_REFUSAL`] for a patch whose message-driven table object is a `tabplay~`.
pub(crate) const PD_TABP_COUPLING_REFUSAL: &str =
    "a patch with a message-driven `tabplay~` is lowered on the run-time queue, which does not lower this message \
     into a signal object";

/// [`PD_TABW_COUPLING_REFUSAL`] for a patch whose message-driven table object is a
/// `tabosc4~`'s phase inlet.
pub(crate) const PD_TABO_COUPLING_REFUSAL: &str =
    "a patch with a message-driven `tabosc4~` phase inlet is lowered on the run-time queue, which does not lower \
     this message into a signal object";

/// [`PD_TABW_COUPLING_REFUSAL`] for a patch with a `value` / `v` box.
pub(crate) const PD_VALUE_COUPLING_REFUSAL: &str =
    "a patch with a `value` is lowered on the run-time queue in libpd / pdlang mode, which does not lower this \
     message into a signal object";

/// [`PD_TABW_COUPLING_REFUSAL`] for a patch with none of those boxes: a control table box or a
/// message-driven signal reader puts the patch on the run-time queue, and a message into a signal object that is not a
/// queue target (a `set` or a float into a signal table reader, say) is not lowered there.
pub(crate) const PD_SIGOBJ_COUPLING_REFUSAL: &str =
    "a message into this signal object (a `set` or a float into a signal table reader, say) is not lowered in a patch \
     the run-time queue lowers in libpd / pdlang mode";

/// [`PD_TABW_COUPLING_REFUSAL`] for a patch with an `array` box.
pub(crate) const PD_ARRAY_COUPLING_REFUSAL: &str =
    "a patch with an `array` box is lowered on the run-time queue in libpd / pdlang mode, which does not lower this \
     message into a signal object";

/// Does `patch` send to a table's name (a `send` or a message box's `; NAME...`), the loadbang
/// `garray_list` form?
fn pd_sends_to_table(patch: &Patch) -> bool {
    let names: HashSet<String> = match table_defs(patch) {
        Ok(d) => d.into_iter().map(|d| d.name).collect(),
        Err(_) => return false,
    };
    patch.nodes.iter().any(|n| match n.kind {
        NodeKind::Object if matches!(n.name.as_str(), "s" | "send") => {
            matches!(n.args.first(), Some(Arg::Sym(s)) if names.contains(s))
        }
        NodeKind::Placeholder if n.name == "msg" => super::msg::split_msg_in(patch.compat, n)
            .map(|sp| sp.remote.iter().any(|(r, _)| names.contains(r)))
            .unwrap_or(false),
        _ => false,
    })
}

/// The plan of a libpd / pdlang-mode patch with a message-driven `tabwrite~`:
/// the run-time queue (its host parameters checked first, as the host-parameter entry does), when every message into
/// a signal object reaches a queue signal target or a `tabwrite~`'s inlet 0.
fn tabw_queue_plan(patch: &Patch) -> Result<Option<ControlPlan>, Diag> {
    if has_host_param(patch) {
        host_params(patch)?;
    }
    for e in &patch.edges {
        let (Some(s), Some(d)) = (patch.node(e.src_node), patch.node(e.dst_node)) else {
            continue;
        };
        if !pd_ctl_edge(patch, e) || !is_signal_obj(d) {
            continue;
        }
        let ok = (q_tabw_target(patch, d) && e.dst_inlet == InletIdx::new(0))
            || (q_tabplay_target(patch, d) && e.dst_inlet == InletIdx::new(0))
            || (q_tabosc_target(patch, d) && e.dst_inlet == InletIdx::new(1))
            || (q_tabsel_target(patch, d) && e.dst_inlet == InletIdx::new(0))
            || (q_delread_target(patch, d) && e.dst_inlet == InletIdx::new(0))
            // a message into a C external's main inlet is a call of its method (ext_q.rs, `avg~`'s `bang`)
            || super::ext_q::is_ext_call_inlet(d, e.dst_inlet)
            || q_sig_target(patch, d)
            || q_snap_node(patch, d);
        if !ok {
            let why = if patch.nodes.iter().any(|n| q_tabw_target(patch, n)) {
                PD_TABW_COUPLING_REFUSAL
            } else if patch.nodes.iter().any(|n| q_tabplay_target(patch, n)) {
                PD_TABP_COUPLING_REFUSAL
            } else if patch.nodes.iter().any(|n| q_tabosc_target(patch, n)) {
                PD_TABO_COUPLING_REFUSAL
            } else if patch.nodes.iter().any(is_pd_array_box) {
                PD_ARRAY_COUPLING_REFUSAL
            } else if patch
                .nodes
                .iter()
                .any(|n| n.kind == NodeKind::Object && matches!(n.name.as_str(), "value" | "v"))
            {
                PD_VALUE_COUPLING_REFUSAL
            } else {
                PD_SIGOBJ_COUPLING_REFUSAL
            };
            let refusal = cerr::<Diag>(
                d,
                &format!("{} (from node {} into inlet {})", why, s.index, e.dst_inlet),
            );
            return Err(if why == PD_SIGOBJ_COUPLING_REFUSAL {
                refusal.code(Code::MessageIntoSignal)
            } else {
                refusal
            });
        }
    }
    // Every patch of this plan admits `env~`: the queue runs each one's output as Pd does, from the 0-delay clock its
    // perform routine sets when a period ends (src/d_ctl.c `env_tilde_perform`, `env_tilde_tick`), so the output
    // comes in the next scheduler pass, among that pass's other clocks (a `metro`'s, a `bang~`'s), before the pass's
    // DSP applies the `tabwrite~` / `tabplay~` / `tabosc4~` / `delread~` commands it and they sent
    // (src/m_sched.c `sched_tick`). That holds whether or not an output reaches one of those objects: the suite's
    // envtabw family measures both (an `env~` that starts or stops a writer or starts a player, exact vs libpd).
    check_lowered_classes_env(patch, true, true)?;
    build_queue(patch).map(|q| Some(queue_plan_with_signal_cells(patch, q)))
}

/// Why an hvcc-mode `tabwrite~` patch's coupling between control and signal is not lowered
/// (the queue path it takes lowers the run-time queue's signal targets and `tabwrite~` messages only).
pub(crate) const HV_TABW_COUPLING_REFUSAL: &str =
    "a patch with a message-driven `tabwrite~` is lowered on the run-time queue in hvcc mode, which does not lower \
     this coupling between control and signal";

/// The plan of an hvcc-mode patch with a message-driven `tabwrite~`: the run-time
/// queue (its host parameters checked first), when every control edge into a signal object reaches a `tabwrite~`'s
/// inlet 0 or one of the queue's hvcc-mode signal targets, and every signal edge into a control object leaves a
/// queue-lowered `snapshot~` (the couplings the host-parameter and coupled-queue routes lower).
fn hv_tabw_queue_plan(patch: &Patch) -> Result<Option<ControlPlan>, Diag> {
    if has_host_param(patch) {
        host_params(patch)?;
    }
    if let Some(n) = mixed_binop_inlet(patch) {
        return Err(binop_mix_refusal(patch, n));
    }
    for e in &patch.edges {
        let (Some(s), Some(d)) = (patch.node(e.src_node), patch.node(e.dst_node)) else {
            continue;
        };
        // A `tabplay~`'s done outlet carries messages, as Pd's does.
        let s_sig = is_signal_obj(s) && !tabplay_done_outlet(s, e.src_outlet);
        let ok = if s_sig == is_signal_obj(d) {
            true
        } else if s_sig {
            q_snap_node(patch, s)
        } else {
            (q_hv_tabw_target(patch, d) && e.dst_inlet == InletIdx::new(0))
                || (q_tabplay_target(patch, d) && e.dst_inlet == InletIdx::new(0))
                || (q_delread_target(patch, d) && e.dst_inlet == InletIdx::new(0))
                || q_sig_target(patch, d)
                || q_snap_node(patch, d)
                || q_line_target(patch, d)
                || q_bp_target(patch, d)
                || q_vcf_target(patch, d)
                || q_lop_target(patch, d)
                || q_phasor_target(patch, d)
                || q_osc_phase_target(patch, d)
        };
        if !ok {
            return Err(cerr(
                d,
                &format!(
                    "{} (from node {} outlet {} into inlet {})",
                    HV_TABW_COUPLING_REFUSAL, s.index, e.src_outlet, e.dst_inlet
                ),
            ));
        }
    }
    check_lowered_classes_opts(patch, true)?;
    build_queue(patch).map(|q| Some(queue_plan_with_signal_cells(patch, q)))
}

/// hvcc mode, a patch holding a `samplerate~` box whose every class pdlang lowers on the ctx ABI: the
/// run-time-queue entry of [`ControlPlan::build_static_family`].
fn hv_samplerate_entry(patch: &Patch) -> bool {
    patch.compat.rules().route_rules() == RouteRules::Hvcc
        && patch
            .nodes
            .iter()
            .any(|n| n.kind == NodeKind::Object && n.name == "samplerate~")
        && check_lowered_classes_opts(patch, true).is_ok()
}

/// hvcc mode, a patch with a queue-driven `delread~` ([`q_delread_target`]) whose every class pdlang lowers on the
/// ctx ABI: a run-time-queue entry of [`ControlPlan::build_static_family`].
fn hv_delread_entry(patch: &Patch) -> bool {
    patch.compat.rules().route_rules() == RouteRules::Hvcc
        && patch.nodes.iter().any(|n| q_delread_target(patch, n))
        && check_lowered_classes_opts(patch, true).is_ok()
}

/// hvcc mode, a patch holding a `bang~` box whose every class pdlang lowers on the ctx ABI: the other run-time-queue
/// entry of [`ControlPlan::build_static_family`].
fn hv_bang_entry(patch: &Patch) -> bool {
    patch.compat.rules().route_rules() == RouteRules::Hvcc
        && patch
            .nodes
            .iter()
            .any(|n| n.kind == NodeKind::Object && n.name == "bang~")
        && check_lowered_classes_opts(patch, true).is_ok()
}

/// hvcc mode, a patch with a `tabread~` / `tabread4~` / `tabosc4~` whose table at least one control `tabwrite` writes
/// and no other writer (`array`, `soundfiler`) names, and whose every class pdlang lowers on the ctx ABI: the
/// run-time-queue entry of [`ControlPlan::build_static_family`] for a table the static schedule holds no cells for.
fn hv_mtab_entry(patch: &Patch) -> bool {
    let tabwrite_only = |t: &str| {
        let writers: Vec<&Node> = patch
            .nodes
            .iter()
            .filter(|w| {
                w.kind == NodeKind::Object
                    && matches!(w.name.as_str(), "tabwrite" | "array" | "soundfiler")
                    && w.args.iter().any(|a| matches!(a, Arg::Sym(s) if s == t))
            })
            .collect();
        !writers.is_empty() && writers.iter().all(|w| w.name == "tabwrite")
    };
    patch.compat.rules().route_rules() == RouteRules::Hvcc
        && patch.nodes.iter().any(|n| {
            n.kind == NodeKind::Object
                && matches!(n.name.as_str(), "tabread~" | "tabread4~" | "tabosc4~")
                && matches!(n.args.first(), Some(Arg::Sym(t)) if tabwrite_only(t))
        })
        && check_lowered_classes_opts(patch, true).is_ok()
}

#[cfg(test)]
#[path = "tabplay_hv_tests.rs"]
mod tabplay_hv_tests;

#[cfg(test)]
#[path = "qfallback_tests.rs"]
pub(super) mod qfallback_tests;
