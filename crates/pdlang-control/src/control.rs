//! pdlang's static loadbang event schedule (cycle 35, task 35.1, R26).
//!
//! Spec: `docs/DESIGN-control.md` (hvcc file:line refs). For the control subset {`loadbang`, `msg`,
//! `t`/`trigger`, `del`/`delay`, an input-less `bng`} driving `line~` and the
//! `phasor~` frequency / phase inlets, NO control object reads a signal and
//! nothing enters at runtime, so the whole control layer is a pure function of
//! (patch, sample rate). This module runs it at COMPILE time, symbolically, and
//! produces a [`ControlPlan`]:
//!
//! * the **root dispatch** (the loadbang bang at timestamp 0, delivered before
//!   sample 0) and every **`del` dispatch** (a scheduled `del` bang), each with
//!   the ordered list of state updates ([`CtlOp`]) its synchronous depth-first
//!   propagation applies to `line~` / `phasor~` cells;
//! * per `del` dispatch its parent dispatch, its insertion rank within the
//!   parent (`dfs`), and the `del` time in ms (f32) in effect when it was
//!   scheduled. Its timestamp is `ts(parent) + ms2samples(ms)` (u32), which
//!   depends on the RUNTIME sample rate and is computed by `pdlang_init`.
//!
//! Every message value is a compile-time constant (message-box literals, `$N`
//! of compile-time messages, loadbang bangs), so only the TIMING and the
//! `line~` slope arithmetic are runtime work; there is no runtime message queue.
//!
//! hvcc semantics reproduced (all from DESIGN-control.md section 1):
//! * `[t ...]` fires its outlets RIGHT to LEFT; `a` passes, `b` bangs, `f`
//!   forwards a float and drops anything else (`HLangSequence.py:61`,
//!   `HvControlCast.c:19-36`). Numeric casts are `f` (`PdTriggerObject.py`).
//! * a message box replaces its input by its literals (`{float(e)}f` C literal,
//!   rounded here exactly as the C compiler rounds it), `$N` copying element
//!   N-1 of the incoming message (`ControlMessage.py:57-66`).
//! * `del` = `libs/pd/delay.pd`: `stop` clears; anything else clears all pending
//!   bangs, sets the delay if it is a float, then schedules a bang at
//!   `ts + delay`; a float into the right inlet sets the delay (`HvControlDelay.c`).
//! * queue order: by timestamp, FIFO by insertion on equal timestamps
//!   (`HvMessageQueue.c:82-122`). A dispatch's children are inserted during
//!   the parent's dispatch in depth-first order, so the global dispatch order
//!   is: smallest `ts`, then the earliest-dispatched parent, then `dfs`. That
//!   order is sr-dependent for deep chains, so `pdlang_init` computes it from
//!   the runtime timestamps (`lower`'s selection, a direct queue simulation).
//!
//! Shapes this static schedule does not cover are HARD errors (DESIGN-control
//! section 5): runtime / host input, control reading a signal, control out,
//! tables, `metro` and self-retriggering `del`, value objects, symbols other
//! than `stop`, control fan-out, more than one `loadbang`, a `del` touched from
//! more than one dispatch (its pending-bang bookkeeping would depend on the
//! runtime order), message boxes with `,` / `;` or `$0`.

use crate::pdparse::{Arg, Edge, Node, NodeKind, Patch};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

pub mod warn;
pub use warn::Warning;
mod ops;
#[cfg(test)]
pub(crate) use ops::is_pd_acoustic;
pub(in crate::control) use ops::{
    binop_always_stateful, binop_eval_raw, binop_nan_insensitive, binop_nan_text, c_int,
    is_bang_obj,
};
pub(crate) use ops::{
    binop_arg, binop_arg_mode, binop_arg_warning, binop_eval, binop_of, binop_of_mode, exp_clamp,
    float_obj_value, pd_acoustic, pd_binop, pd_intdiv_i, pd_log2, pd_logexp, pd_mod_i,
    pd_pow_takes, pd_unop, unop_eval, unop_of, unop_of_mode, x86_cvtt,
};
pub use ops::{
    pd_acoustic_k, unop_k_log10, unop_k_log2, BinOp, UnOp, PD_EXP_MAX_BITS, PD_MAXLOG_BITS,
};
mod prims;
pub use prims::pd_array_quantile;
pub use prims::pd_tab_set_names_rt;
pub use prims::TableDef;
pub(crate) use prims::{
    atom_hash, is_pd_array_box, is_value_obj, pd_array_count_dyn, pd_array_name_inlet,
    pd_array_onset_dyn, pd_array_random_boxes, pd_array_refusal, pd_array_shape_refusal,
    pd_array_specs, pd_cvtt_i32, pd_reader_refusal, pd_resize_len, pd_resize_lens,
    pd_table_contents, pd_table_defined, pd_table_list_written_only, PdArrayOp, PdArraySpec,
    PdResize, PD_ARRAY_DEFINE_MSG_REFUSAL, PD_ARRAY_RANGE_MAX_LEN, PD_ARRAY_RESIZE_REFUSAL,
    PD_ARRAY_WALK_MSG_REFUSAL, PD_TABLIST_INDEX_REFUSAL, PD_TABLIST_ORDER_REFUSAL,
    PD_TABLIST_READ_REFUSAL, PD_TABLIST_RUNTIME_REFUSAL,
};
pub(in crate::control) use prims::{
    case_hash, del_is_stop, hash_atom, hash_refusal, is_hv_prim, is_table_obj, list_combine,
    list_i32, list_int_at, list_slice, list_trim, list_untrim, pd_garray_list, pd_table_list_atoms,
    sym_of, symhash_ok, symhash_rewrite, table_ref, table_resolves, HASH_TAG, HV_CAST_B, HV_CEIL,
    HV_FLOOR, HV_IF, HV_LIST, HV_PACK, HV_RANDOM, HV_SLICE, HV_SWITCH, HV_SYMHASH, HV_TABLEN,
    HV_TABREAD, HV_TABWRITE, HV_UNUSED_INLET, HV_VAR, LIST_TYPES, PD_DBTOPOW, PD_DBTORMS, PD_FTOM,
    PD_LINE, PD_MTOF, PD_POWTODB, PD_RANDOM, PD_RMSTODB, PD_TIMER, TABLE_REFUSAL,
};
pub use prims::{
    hv_hash_str, pd_const_sender, pd_const_tables, pd_garray_normalize, pd_loadfill_of,
    pd_mtab_init, pd_mtab_len_key, pd_mtab_send_key, pd_sendtab_init, pd_sendtab_sender,
    pd_sigset_box, pd_tab_set_names, pd_table_send_writes_cells, table_defs, uses_control_tables,
    MAX_TABLE_LEN,
};
pub use prims::{pd_array_extreme, pd_array_range, pd_array_sum};
pub(crate) use prims::{
    pd_garray_method_refusal, pd_garray_refusal_of, pd_normalize_arg_refusal,
    pd_tabconst_runtime_refusal, pd_table_read, PD_GARRAY_METHOD_WHY, PD_TABCONST_ARG_REFUSAL,
    PD_TABCONST_RUNTIME_WHY,
};
#[cfg(test)]
pub(crate) use prims::{
    switchcase_key, DEL_LONE_SYMBOL_REFUSAL, PD_ARRAY_KEEP_REFUSAL, PD_ARRAY_POINTER_REFUSAL,
    PD_ARRAY_SET_REFUSAL, PD_RESIZE_SIG_CLASSES, PD_RESIZE_TABOSC_DSP_WHY,
    PD_RESIZE_TABOSC_LEN_WHY,
};
mod expand;
use expand::*;
mod desugar;
pub use desugar::{
    binop_arg_warnings, binop_arg_warnings_named, check_cyclone_bitwise_lets, check_pow_lets,
    cyclone_prefixed_external, desugar_gui, drop_cyclone_bitwise_messages, drop_extra_bus_words,
    drop_plain_inlet_messages, drop_plain_inlet_messages_named, else_knob_as_knob,
    expand_clip_controls, expand_clip_main_controls, expand_lop_controls, insert_binop_vars,
    insert_cyclone_cmp_vars,
};
pub(in crate::control) use desugar::{expand_values, observable_values};
pub(crate) use desugar::{
    iemgui_init_value, is_pd_value_box, lower_midi_remote_sends, pd_value_cell_node,
    pd_value_shape_refusal, PD_VALUE_ARGS_REFUSAL, PD_VALUE_INLET_REFUSAL, PD_VALUE_SEND_REFUSAL,
    PD_VALUE_SYMBOL_REFUSAL, PD_VCOMMON, VANILLA_SIG_BINOPS,
};
#[cfg(test)]
pub(crate) use desugar::{lower_pd_sends, symbol_led_msg, BF5_SIG_BINOPS, PD_VALUE_RENAME_REFUSAL};
mod dollsym;
pub use dollsym::{dollsym_atom, pd_dollsym_matches, pd_realize_dollsym};
mod msg;
pub(in crate::control) use msg::{
    augment_remote, bng_names_empty, cast_s, cerr, ctl_succ, del_args, is_list_store, is_recv_obj,
    is_send_obj, parse_msg_tokens, plain_symbol, raw_reaches_signal, reaches_signal,
    refused_reason, static_ls_artifact, substitute, trigger_casts, trigger_casts_s,
    trigger_s_to_print, Cast, HostLess, SynOrigin, C52_NEW, GUI_GEN_TAG, LIST_DEL_REFUSAL,
    TRIGGER_S_REFUSAL, VALUE_DEL_REFUSAL,
};
pub(crate) use msg::{
    bus_name, is_seq_msg, phasor_phase_bits, phasor_phase_defined, print_label, split_msg,
    LS_SEND_NAME_REFUSAL, LS_SEND_RECV_REFUSAL, SEQ_REFUSAL, SYMBOLATOM_REFUSAL,
};
pub use msg::{c_float_literal, HV_TABREAD_REFUSAL, MULTI_ARG_BUS_REFUSAL};
mod sim;
pub mod soundfiler;
pub(crate) use sim::MAX_DISPATCHES;
pub use sim::PD_LS_SEND_SYNC;
pub(in crate::control) use sim::{
    list_fed_inlets, print_only_nodes, Sim, CTL_STACK_BYTES, MAX_DEPTH,
};
mod classes;
mod ext;
mod ext_q;
pub use classes::check_lowered_classes;
pub use classes::B50_NOT_LOWERED;
pub(crate) use classes::{check_hvcc_rejects, check_lowered_classes_opts};
pub use classes::{
    check_lowered_classes_env, check_sig_subpatch, is_lowered_external,
    is_signal_only_outlet_class, HVCC_REJECTS, SIGSUB_DELAY_CLASSES, SIGSUB_SENDRECV_CLASSES,
};
#[cfg(test)]
pub(crate) use classes::{
    hvcc_class_source, HVCC_CLASSES_LIBS, SIGSUB_EMPTY_OUTLET_REFUSAL, SIGSUB_INNER_INLET_REFUSAL,
    SIGSUB_MESSAGE_REFUSAL, SIGSUB_PD_MIXED_MESSAGE_REFUSAL, SIGSUB_ZERO_REFUSAL,
};
pub use ext::{ext_class, ext_class_names, ExtClass, Let, MethodSends, SendCount};
pub use ext_q::ext_boxes;
mod plan;
pub(in crate::control) use plan::pd_bind_serial;
pub(in crate::control) use plan::pd_creation_unit;
pub(crate) use plan::random_step;
#[cfg(test)]
pub(crate) use plan::PD_VALUE_COUPLING_REFUSAL;
pub use plan::{ms2samples, pd_effect, pd_print_ts, pd_tpt};
pub use plan::{pd_time, pd_time_u, PD_PRINT_EPS, PD_UNITS_PER_MS};
pub(crate) use plan::{random_seed_of, PD_SIGOBJ_COUPLING_REFUSAL};
mod timed;
pub use timed::TEvent;
pub use timed::TVal;
pub use timed::ThrPlan;
pub(in crate::control) use timed::{
    check_self_rearming, explore_timed, has_sigctl, is_ctl_supported_m, is_new_timed_refusal,
    pipe_arg_ms, refused_reason_m, snapshot_signal_order, thr_args, timed_eligible, timed_ms_ok_m,
    RawAtom, RawEv, TState, NESTED_INDEX_BASE,
};
pub use timed::{timer_value, ts_eval};
pub use timed::{SigCtl, TAct, TAtom, TTree, TimedPlan, SIGCTL_THR_OUT_REFUSAL, TS_ONE_SAMPLE};
#[cfg(test)]
pub(crate) use timed::{
    TsExpr, MAX_TIMED_LEAVES, SIGCTL_DEB_REFUSAL, SIGCTL_SNAP_OUT_REFUSAL, TIMED_PIPE_ARGS,
    TIMED_TIMER_OUT, TIMED_TS_REFUSAL,
};
pub(crate) use timed::{
    HV_DELAY_SLOTS, LIB_LOADBANG_TIE_REFUSAL, LOADBANG_1000_REFUSAL, RANDOM_SEED_RANGE_REFUSAL,
    RANDOM_SEED_REFUSAL, SIGCTL_ARGS_REFUSAL, SIGCTL_INLET_REFUSAL, SIGCTL_LET_ORDER_REFUSAL,
    SIGCTL_MANY_REFUSAL, SYMBOL_HASH_ARG_REFUSAL, TIMED_INLET_REFUSAL, TIMED_MS_REFUSAL,
    TIMED_QUEUE_REFUSAL, TIMED_SR_FLOOR_HZ, TIMED_TIMER_ARGS, VCF_Q_STATIC_REFUSAL,
};
mod libs;
use libs::*;
mod host;
#[cfg(test)]
pub(in crate::control) use host::plain_host_recvs;
pub use host::{
    has_midi_out_send, host_atoms, host_opts, host_receives, is_midi_obj, name_exposed, recv_label,
    recv_names, unused_host_sends, with_host_atoms, with_host_opts, with_host_receives,
    without_unexposed_recvs, HostAtoms, HostOpts, HOST_ATOMS_FLAG_MAX, HOST_MAX_FLOATS, HOST_NODES,
    HOST_PENDING_FLAG_MAX, HOST_SEL_ID_MAX,
};
pub(in crate::control) use host::{
    host_send_of, named_host_sends, plain_host_recvs_all, runtime_named_sender, split_sent_host,
    QUEUE_REFUSES_IT,
};
pub(crate) use host::{
    is_midi_in_obj, is_midi_in_recv, is_midi_out_obj, HOST_RECV_SIGNAL_REFUSAL, HOST_SEND_ANY,
    HOST_SEND_ANY_SHAPE_REFUSAL, HOST_SEND_SHAPE_REFUSAL, MIDI_IN_RECEIVERS,
    MIDI_OUT_SIGNAL_REFUSAL, MIDI_RECV_SIGNAL_REFUSAL, MIDI_SEND_SIGNAL_REFUSAL,
    MIDI_SIGNAL_REFUSAL, QUEUE_ARGS_REFUSAL, QUEUE_BINOP_REFUSAL, QUEUE_FLUSH_REFUSAL,
    QUEUE_HOST_REFUSAL, QUEUE_OBJ_REFUSAL, QUEUE_PD_SLOTS_REFUSAL, QUEUE_PERIOD_REFUSAL,
    QUEUE_REMOTE_REFUSAL, QUEUE_SLOTS_REFUSAL, QUEUE_UNOP_REFUSAL, QUEUE_VALUE_REFUSAL,
};
pub use host::{HostEvent, HOST_SEND_LABEL};
#[cfg(test)]
pub(crate) use host::{
    MIDI_OUT_CLASSES, MIDI_OUT_SENDS, SENT_HOST_GLOBAL_CAUSE, SENT_HOST_GLOBAL_MAX,
    SENT_HOST_LOCAL_CAUSE,
};
mod params;
pub use params::pd_biquad_stable;
pub use params::pd_env_args;
pub(in crate::control) use params::{
    binop_inlet_is_mixed, binop_mix_refusal, c63_queue_entry, c63_vcf_only_entry, c64_queue_entry,
    coupled_queue_eligible_c62, is_new_queue_refusal, midi_decoupled, midi_lib, mixed_binop_inlet,
    param_coupling_ok_c62, param_coupling_ok_c67, param_signal_refusal_with, q_biquad_target,
    q_bp_target, q_has_phase_edge, q_line_target, q_lop_target, q_osc_phase_target,
    q_phasor_target, q_print_class, q_print_label, q_sig_target, q_snap_node, q_thr_source,
    q_vcf_target, q_vsnap_class, qbus_name, queue_plan_with_signal_cells,
    STATIC_RUNTIME_TIMED_REFUSAL,
};
pub use params::{env_args, has_host_param, pd_biquad_list, queue_census, vcf_q_values};
pub(crate) use params::{
    extern_decl, param_coupling_failures, random_seed_map, HOST_SEND_NAMED_SHAPE_REFUSAL,
    MAX_QUEUE_FLAT_STMTS, MAX_QUEUE_STMTS, MAX_QUEUE_TARGETS, PARAM_SEND_SHAPE_REFUSAL,
    PD_BIQUAD_SET_REFUSAL, QUEUE_OSC_PHASE_REFUSAL, QUEUE_SNAP_ENV_REFUSAL,
};
pub use params::{host_params, param_info_lines, ExternKind, HostParam, CTL_EDGE_UNDRIVEN};
#[cfg(test)]
pub(crate) use params::{ExternAttrs, MIXED_INLET_REFUSAL, PARAM_SIGNAL_REFUSAL};
mod queue;
pub use queue::cell_range_value;
pub use queue::pd_tabread4;
pub(in crate::control) use queue::rt_binop_ok;
pub(crate) use queue::{line_words, pd_tab_index, rt_binop, rt_unop, QShape, THR_CELLS};
pub use queue::{
    pd_ms, samples_of, sclock_ms_unit, sclock_rule, sclock_units, sclock_units_u, CellOp, QAtom,
    QCond, QEnv, QStmt, QueuePlan, SClock, PD_UNITS_PER_SEC, QE, QV, THR_ACTIVE, THR_FIRED, THR_HI,
    THR_HIDEAD, THR_LO, THR_LODEAD, THR_STATE, THR_WAIT,
};
pub use queue::{pd_vsnap_index, pd_vsnap_index_sc, VSNAP_CELLS, VSNAP_HELD, VSNAP_N, VSNAP_XT};
pub use queue::{
    print_cells, print_text_bytes, PrintLines, PrintPosts, PRINT_LABEL_MAX, PRINT_N, PRINT_ROW,
    PRINT_ROW_BYTES, PRINT_STAGE, PRINT_TEXT,
};
pub use queue::{
    sclock_print_eps, sclock_sample, sclock_tick, sclock_timer_ms, sclock_timer_ms_u, sclock_us,
};
pub use queue::{ExtHost, QClockOp, QExt, QExtArm, QExtClock, EXT_CLOCK_METHOD, EXT_INLET_METHOD};
pub use queue::{QBang, QDelay, QProc, QSnap, QTabDone, QTarget, QThr};
pub use queue::{QHostLoad, HOST_LOAD_CELLS};
mod queue_libs;
use queue_libs::*;
mod qsim;
pub(in crate::control) use qsim::{pend_walk_cap, QMemo, QSim};
pub use qsim::{with_max_message_depth, PD_STACKITER, PD_STACKITER_ARM};
/// Run-time symbol values on the pd-mode queue (docs/DESIGN-symbols.md step S1).
mod symvals;
pub(crate) use qsim::{PD_PIPE_FLUSH_REFUSAL, PD_PIPE_MSG_REFUSAL, QUEUE_TABSET_REFUSAL};
pub(in crate::control) use symvals::pd_symbol_tmpl;
pub use symvals::text::{with_text_line_cap, TEXT_LINE_CAP, TEXT_LINE_CAP_MAX};
pub use symvals::SymTab;
pub(crate) use symvals::{PD_SYMBOL, QUEUE_SYMID_REFUSAL, QUEUE_SYMID_ROUTE_REFUSAL};
mod bounds;
use bounds::*;
mod range;
#[cfg(test)]
pub(crate) use range::ASSUME_PARAM_RANGE_ENV;
#[cfg(test)]
pub(in crate::control) use range::RANGE_SWITCH_TEST;
pub(crate) use range::{assume_param_range, Iv, RangeFacts};
pub(in crate::control) use range::{range_walk, range_wild_cells};
mod rule_t;
pub(crate) use rule_t::range_facts;
pub(in crate::control) use rule_t::{
    decide_cond, meet_paths, range_writes, restartable, sr_cells, stmt_scheds, timing_bound_feeder,
    timing_bound_range, PathSets, RWrite, TWalk,
};
mod t4;
use t4::*;
// Cycle 125 (w2-pipebound, B77): the pd-mode pending bound and pool size.
mod pipebound;
pub use pipebound::delay_slot_base;
pub(in crate::control) use pipebound::pd_windows;
pub(crate) use pipebound::{
    delay_slot_count, pd_delay_slots_max, pend_walk_cap_pd, queue_pd_slots_refusal,
};
pub use pipebound::{with_max_pending_messages, PD_DELAY_SLOTS_FLAG_MAX, PD_DELAY_SLOTS_MAX};
pub(crate) mod build_queue;
#[cfg(test)]
mod pipebound_cycle125_tests;
// The pd-mode capped delay pool (`delay-pool-cap`): a delay no rule bounds keeps the pool cap
// (`pd_delay_slots_max`, `--max-pending-messages`) and drops.
#[cfg(test)]
mod sprayloops_cycle287_tests;
pub use build_queue::q_tabsel_target;
pub use build_queue::{
    build_queue, pd_ctl_edge, q_hv_tabw_target, q_tabosc_target, q_tabplay_target, q_tabw_target,
    tabw_ctl_src, HV_TABW_CMD, HV_TABW_SET_REFUSAL, HV_TABW_START_REFUSAL, HV_TABW_VAL,
    PD_TABO_MSG_REFUSAL, PD_TABPLAY_MSG_REFUSAL, PD_TABPLAY_SET_REFUSAL,
};
pub(crate) use build_queue::{
    pd_ctl_outlet, q_bang_node, tabplay_done_outlet, HV_TABW_IN_SIZE, HV_TABW_IN_SR,
    HV_TABW_IN_STOP, HV_TABW_MSPS, HV_TABW_SIZE, PD_TABW_FLOAT_REFUSAL, PD_TABW_MSG_REFUSAL,
    PD_TABW_SET_REFUSAL,
};
pub use build_queue::{q_delread_target, PD_DELREAD_MSG_REFUSAL};
pub(in crate::control) use build_queue::{qsize, queue_tabread, queue_tabwrite};
mod hvinit;
pub use hvinit::lower_hv_init;
pub(in crate::control) use hvinit::{init_class, init_priority, order_init, InitRx};
pub(crate) use hvinit::{is_hv_init_recv, recv_bound};
#[cfg(test)]
pub(crate) use hvinit::{
    HV_INIT_BOUND_REFUSAL, HV_INIT_EXTERN_REFUSAL, HV_INIT_GUI_REFUSAL, HV_INIT_PRIO_RANGE_REFUSAL,
    HV_INIT_PRIO_TEXT_REFUSAL, HV_INIT_SEND_REFUSAL,
};
/// Vanilla Pd's `bag` in libpd / pdlang mode (x_midi.c), on the run-time queue.
mod bag;
/// Cycle 136 (w1-ctlexpr, D4 step 1): control `expr` on the static schedule.
mod ctlexpr;
/// Vanilla Pd's `poly` in libpd / pdlang mode (x_midi.c), on the run-time queue.
mod poly;
/// Vanilla Pd's `samplerate~` in libpd / pdlang mode (d_ugen.c), on the run-time queue.
mod samplerate;
/// Vanilla Pd's `vu` in libpd / pdlang mode (g_vumeter.c), on the run-time queue.
mod vu;
pub(in crate::control) use ctlexpr::{check_expr_boxes, expr_connected_in, is_expr_obj};
pub(crate) use ctlexpr::{expr_box_in, EXPR_QUEUE_REFUSAL};
/// Cycle 107 (w1-linel): Pd's `line~` (rule L) for `-fcompat=libpd`.
mod pdline;
pub mod vline;
pub use pdline::pd_line_is_ramp;
pub use pdline::{line_block, pd_line_dtm_at, pd_line_nticks_at, LineBlock};
pub use pdline::{pd_bigorsmall, pd_line_nticks, PdLine};
/// Cycle 116 (w1-pdrandom, D2): Pd's `random` for `-fcompat=libpd` / `pdlang`.
mod pdrandom;
pub use pdrandom::pd_array_random_init_state;
pub use pdrandom::pd_array_random_step;
pub(crate) use pdrandom::pd_random_step;
pub(crate) use pdrandom::{
    pd_atom_of, pd_random_init_state, pd_random_msg, pd_random_seed_of, PdAtom, PdRandomMsg,
};
/// Cycle 117 (w2-pdmetro, D2): Pd's `metro` and `timer` for `-fcompat=libpd` / `pdlang`.
mod pdmetro;
#[cfg(test)]
pub(crate) use pdmetro::pd_metro_period;
#[cfg(test)]
pub(crate) use pdmetro::pd_timer_value;
pub(crate) use pdmetro::pd_timer_value_u;
pub(in crate::control) use pdmetro::{
    pd_clock_creation_unit, pd_metro_creation_ms, pd_metro_text, PD_TIMER_TEXT,
};
/// Cycle 137 (w1-pdline, D2): Pd's control `line` for `-fcompat=libpd` / `pdlang`.
mod pdctlline;
#[cfg(test)]
pub(in crate::control) use classes::{LOWERED_CONTROL, LOWERED_SIGNAL};
#[cfg(test)]
pub(in crate::control) use msg::c_literal_label;
#[cfg(test)]
pub(in crate::control) use ops::py_float_accepts;
#[cfg(test)]
pub(in crate::control) use params::{
    c97_snap_sig_entry, flat_subpatch_let, param_coupling_ok, q_lop_input_var, q_sig_target_c62,
    q_snap_sig_target, queue_signal_phasors,
};
pub(in crate::control) use pdctlline::{pd_line_creation, pd_line_text};
pub(crate) use pdctlline::{pd_line_done, pd_line_go, pd_line_value};
pub(crate) use pdctlline::{pd_line_init, PD_LINE_CELLS, PL_GOT, PL_GRAIN};
pub use pdctlline::{PD_LINE_DONE_SINCE, PL_IN1, PL_INV, PL_PREV, PL_SET, PL_TARGET, PL_TTIME};
#[cfg(test)]
pub(in crate::control) use pipebound::{cmp_iv, pd_dispatches};
#[cfg(test)]
pub(in crate::control) use qsim::list_operand;
#[cfg(test)]
pub(in crate::control) use queue::QMachine;
#[cfg(test)]
pub(in crate::control) use range::range_switch_from;
#[cfg(test)]
pub(in crate::control) use rule_t::{fold_points, restart_walk};
#[cfg(test)]
pub(in crate::control) use timed::{decide_le, dominated, le_constraint, R_FLOOR, SIGCTL_NEW};
#[cfg(test)]
mod delreadtime_cycle286_tests;
/// Cycle 85 (w1-init): B95 / B58, the symbolatom text, `until <arg>`.
#[cfg(test)]
mod hvinit_cycle85_tests;
#[cfg(test)]
mod pdbinop_cycle131_tests;
#[cfg(test)]
mod pdbinop_cycle133_tests;
#[cfg(test)]
mod pdline_cycle137_tests;
#[cfg(test)]
mod pdmetro_cycle117_tests;
#[cfg(test)]
mod pdrandom_cycle116_tests;
#[cfg(test)]
mod pdrecvorder_cycle132_tests;

/// One compile-time message atom.
#[derive(Clone, Debug, PartialEq)]
pub enum MAtom {
    /// A float (already rounded to binary32 the way hvcc's C literal is).
    F(f32),
    /// `bang`.
    Bang,
    /// The symbol `stop` (the only symbol line~ / del react to).
    Stop,
    /// Cycle 39: any other symbol (`symbol`, `dog`, a naked `$`). Only accepted in
    /// a message box whose every path reaches a `print` (see `print_only_nodes`),
    /// so no other control target ever receives one.
    Sym(String),
}

/// One message-box atom before `$N` substitution.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum BoxAtom {
    Lit(MAtom),
    /// `$N` (N >= 1): element N-1 of the incoming message.
    Dollar(usize),
    /// libpd / pdlang mode: a dollar symbol (Pd's `A_DOLLSYM`, e.g. `$1-tbl`), its text with `$` unescaped: the
    /// symbol with each `$N` realised from the incoming message ([`msg::pd_realize_dollsym`]).
    DollSym(String),
}

/// A state update applied to a `line~` / `phasor~` cell (DESIGN-control 4.4-4.5),
/// or (cycle 39) a `print` call.
#[derive(Clone, Debug, PartialEq)]
pub enum CtlOp {
    /// `line~` `<v> <ms>`: x = (n > 0) ? x + m : t; n = (int) ms2samples(ms);
    /// m = (v - x) / (float) n; t = v. `node` is the line~ node index.
    LineRamp { node: usize, v: f32, ms: f32 },
    /// `line~` `<v>`: n = 0; x = v; m = 0; t = v.
    LineJump { node: usize, v: f32 },
    /// `line~` `stop`: x = (n > 0) ? x + m : t; n = 0; m = 0; t = x.
    LineStop { node: usize },
    /// control-rate `phasor~` frequency: inc = (int32)(f * (2^32 / sr)).
    PhasorFreq { node: usize, f: f32 },
    /// `phasor~` phase inlet: phase = (u32)(wrap01(p) * 2^32), folded here.
    PhasorPhase { node: usize, phase: u32 },
    /// Cycle 36: a float into a message-driven `sig~` (`__var~f`,
    /// HvSignalVar.c:41-45 / 21-33 HV_SIMD_NONE): `v = msg_getFloat(m, 0)`.
    SigSet { node: usize, v: f32 },
    /// Cycle 39: hvcc's `print` (`HLangPrint.py` -> `__print`, `ControlPrint.py:46-47`
    /// `cPrint_onMessage(_c, m, "<label>")`): the host hook receives the label and
    /// the message atoms (compile-time constants). Emitted as a call to the
    /// imported `pdlang_host_print` (docs/STATE-ABI.md). At the loadbang instant
    /// the timestamp is 0; in libpd / pdlang mode an op of a scheduled dispatch (a
    /// `del` bang, a control `line`'s grain tick) is stamped with the dispatch's
    /// Pd time on the sample clock (`pd_print_ts`). hvcc mode refuses a print a
    /// dispatch reaches.
    Print { label: String, atoms: Vec<MAtom> },
}

/// One scheduled `del` bang (a queue entry that is not cancelled).
#[derive(Clone, Debug, PartialEq)]
pub struct Dispatch {
    /// The dispatch whose propagation scheduled this one (`None` = the root
    /// loadbang dispatch).
    pub parent: Option<usize>,
    /// Insertion rank within the parent's propagation (0, 1, ...; gaps where a
    /// scheduled bang was cancelled again in the same propagation).
    pub dfs: u32,
    /// The `del` node that fires.
    pub(crate) del_node: usize,
    /// The del time (ms, f32) in effect when it was scheduled.
    pub ms: f32,
    /// The del's creation time unit ([`pd_time_u`]; 1.0 = none, always in hvcc mode): the delay is `unit * ms`.
    pub unit: f32,
    /// The updates its propagation applies, in order.
    pub ops: Vec<CtlOp>,
}

/// How a `phasor~` node is driven.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhasorMode {
    /// A signal on inlet 0: hvcc's `__phasor~f` (control only on inlet 1).
    Signal,
    /// No signal on inlet 0 but message edges: `__phasor_k~f` with a mutable
    /// increment cell.
    Control,
}

/// The compile-time result: everything `lower` needs to emit the schedule.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ControlPlan {
    /// Updates of the loadbang instant (ts 0), applied by init.
    pub root_ops: Vec<CtlOp>,
    /// Every `del` dispatch (parents precede children).
    pub dispatches: Vec<Dispatch>,
    /// Every `line~` node index, file order (one cell group each).
    pub lines: Vec<usize>,
    /// Every `phasor~` node with an incoming edge, and how it is driven.
    pub phasors: Vec<(usize, PhasorMode)>,
    /// Cycle 36: every `osc~` with an incoming message edge (file order). Its
    /// inner phasor is `__phasor_k~f` (`libs/pd/osc~.pd`), driven by
    /// [`CtlOp::PhasorFreq`] / [`CtlOp::PhasorPhase`] exactly like a
    /// message-driven `phasor~`.
    pub oscs: Vec<usize>,
    /// Cycle 36: every `sig~` with an incoming message edge (file order) and
    /// its initial value (the creation arg, default 0), driven by
    /// [`CtlOp::SigSet`].
    pub sigs: Vec<(usize, f32)>,
    /// Cycle 45: the timed class (`del` / `pipe` / `timer` dispatches reaching
    /// `print`), docs/DESIGN-control-timed.md section 6 step 1. `None` on every
    /// patch the static schedule lowers (their plan, IR and bytes are unchanged).
    pub timed: Option<TimedPlan>,
    /// Cycle 46: the run-time control queue (self-rearming delays: `metro`, control
    /// `line`), docs/DESIGN-control-timed.md section 6 step 2. `None` on every patch
    /// an earlier path lowers (their plan, IR and bytes are unchanged).
    pub queue: Option<QueuePlan>,
    /// One warning per receive name with no in-patch sender (lowered as never firing, `unsent-receive`), after one
    /// per signal binop whose argument is not a number (`binop-argument`). Reported by the lowering; never part of
    /// the emitted module.
    pub warnings: Vec<Warning>,
    /// Cycle 94 (B102): the connected plain receives that HAVE an in-patch sender in a plan WITHOUT host input (the static or
    /// timed schedule: the run-time queue refused the patch): (first receive node of the name, name, the queue's cause). hvcc
    /// delivers a host message to such a receive; this plan exports no `pdlang_send`. One `warning:` per entry on the
    /// ctx ABI (printed by the lowering, stderr only; the emitted module is unaffected). Empty on every queue plan.
    pub no_host_input: Vec<(usize, String, String)>,
    /// Cycle 53 (w1-sigctl): the signal -> control objects of a timed plan (`snapshot~`,
    /// `threshold~`); `None` on every other plan (unchanged IR).
    pub sigctl: Option<SigCtl>,
    /// Cycle 105 (B105 step 3 part 1, docs/DESIGN-pd-ticks.md section 3 item 1): under `-fcompat=libpd`, the
    /// static schedule's dispatches in Pd's delivery order with their Pd times (rules X + O), delivered at
    /// 64-sample tick starts (rule T). `None` in hvcc mode and on every plan with a timed or queue part
    /// (unchanged IR). Cycle 107: `Some` (empty) on a pd-mode plan with no dispatch too; its `line~`s
    /// take rule L (Pd's block ramp) whenever this is `Some`.
    pub pd_ticks: Option<PdTicks>,
}

/// Cycle 105: the pd-mode static schedule (docs/DESIGN-pd-ticks.md section 3 item 1). Per delivery rank:
/// the dispatch's Pd time `s` (Pd units, 14112 per ms; sample-rate independent) and the dispatch index.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct PdTicks {
    /// Per rank: Pd time `s` (ascending; ties in set order).
    pub s: Vec<f64>,
    /// Per rank: the dispatch index into [`ControlPlan::dispatches`].
    pub ord: Vec<usize>,
    /// Cycle 124 (B115 part 2b-ii, the `sample-clock` deviation, `-fcompat=pdlang`): the times are the sample clock's
    /// ([`SClock`]: each child `s(parent) + units(max((float)ms, 0) * per)`, computed at init from the run-time sr),
    /// sorted at init by `(s, parent rank, dfs)` as `s` / `ord` above sort Pd's times, and each dispatch is delivered at
    /// the start of the tick that holds its time (cycle 129, B122, operator decision K4: Pd's tick rule; cycle 124
    /// delivered it at its own sample). `s` / `ord` then only fix the plan's Pd order for the tests.
    pub sclock: bool,
}

/// Classes that make a patch "have control" (engage this module).
fn is_engaging(n: &Node) -> bool {
    // Cycle 53: a signal -> control object engages the plan (its outlets are messages).
    if n.kind == NodeKind::Object && crate::pdparse::is_sigctl_class(&n.name) {
        return true;
    }
    match n.kind {
        NodeKind::Placeholder => n.name == "msg",
        NodeKind::Object => matches!(
            n.name.as_str(),
            "loadbang" | "t" | "trigger" | "del" | "delay" | "line~" | "bng"
        ),
    }
}

/// Is this node a signal-domain object (its outlets carry signals)?
fn is_signal_obj(n: &Node) -> bool {
    n.kind == NodeKind::Object && n.name.ends_with('~')
}

/// The supported control classes (message domain).
fn is_ctl_supported(n: &Node) -> bool {
    match n.kind {
        NodeKind::Placeholder => n.name == "msg",
        NodeKind::Object => {
            matches!(
                n.name.as_str(),
                "loadbang"
                    | "t"
                    | "trigger"
                    | "del"
                    | "delay"
                    | "bng"
                    | "print"
                    | "s"
                    | "send"
                    | "r"
                    | "receive"
            ) || binop_of(&n.name).is_some()
                || n.name == "expr"
                || is_hv_prim(n)
                || unop_of(&n.name).is_some()
                || is_bang_obj(n)
                || float_obj_value(n).is_some()
        }
    }
}

/// A patch made only of lowered control objects (and comments): no signal object,
/// no `dac~`, nothing hvcc would compute audio for (hvcc's test-empty_patch,
/// test-hanging_binop). The lowering no longer needs it: every `dac~`-less patch
/// nothing refuses renders silent stereo.
pub fn is_control_only(patch: &Patch) -> bool {
    let defs = table_defs(patch).unwrap_or_default();
    patch.nodes.iter().all(|n| match n.kind {
        NodeKind::Placeholder => {
            n.name == "msg"
                || n.name == "text"
                || (n.name == "restore" && !patch.nesting.is_empty())
                // Cycle 50: an `#X array` graph's box (`#X restore x y graph`), in a file
                // parsed flat (D3): its canvas holds only the array records.
                || (n.name == "restore" && !patch.arrays.is_empty())
        }
        // Cycle 47: an empty object box (`#X obj 110 77;`) with no connection is
        // pd2hv's "null object placeholder" comment (PdParser.py, WARNING_EMPTY_OBJECT;
        // hvcc's test-null_object).
        NodeKind::Object if is_null_object(patch, n) => true,
        // Cycle 50: a named, unconnected `table` declaration (hvcc's test-table) and a
        // `tabread` / `tabwrite` of a declared table.
        NodeKind::Object if n.name == "table" => {
            !n.args.is_empty()
                && !patch
                    .edges
                    .iter()
                    .any(|e| e.src_node == n.index || e.dst_node == n.index)
        }
        NodeKind::Object if is_table_obj(n) => table_resolves(n, &defs),
        NodeKind::Object => is_ctl_supported(n) || is_value_obj(n),
    })
}

/// Cycle 47: an object record with no class name and no connection (pd2hv turns it
/// into a comment with a WARNING_EMPTY_OBJECT; pdlang prints no warning).
pub(crate) fn is_null_object(patch: &Patch, n: &Node) -> bool {
    n.kind == NodeKind::Object
        && n.name.is_empty()
        && n.args.is_empty()
        && !patch
            .edges
            .iter()
            .any(|e| e.src_node == n.index || e.dst_node == n.index)
}

/// Cycle 114 (w2-sends, rule D112): the front ends the control unit tests use, pinned to `-fcompat=hvcc`. Every
/// test here that checks an hvcc golden loads its patch through these (or `pdparse::parse_patch_hvcc`), never
/// through the driver default (pdlang since D1).
#[cfg(test)]
mod hvcc_test {
    use crate::pdparse::{hvcc_mode, ParseError, Patch};

    pub(super) fn parse_patch_file(path: &str, text: &str) -> Result<Patch, ParseError> {
        crate::pdtree::parse_patch_file(path, text).map(hvcc_mode)
    }

    pub(super) fn load_patch_file(
        path: &str,
        text: &str,
    ) -> Result<Patch, crate::pdtree::LoadError> {
        crate::pdtree::load_patch_file(path, text).map(hvcc_mode)
    }
}

#[cfg(test)]
mod tests;

/// Cycle 181 (w1-fecrate, O23 crate-split prerequisite): the two S5 signal-subpatch refusal tests, moved here
/// from `crates/pdlang-front/src/pdtree.rs` so the front end names no `crate::control` item even in test code.
#[cfg(test)]
mod sigsub_cycle181_tests;

/// Cycle 114 (w2-sends, D2): `lower_pd_sends` (Pd's synchronous `;` / `list store` sends in libpd / pdlang mode).
#[cfg(test)]
mod pdsends_cycle114_tests;

/// Cycle 154 (w1-value, D5): vanilla Pd's `value` / `v` in libpd / pdlang mode (`lower_pd_values`, the queue's cell).
#[cfg(test)]
mod value_cycle154_tests;

/// The fed-name ordering trap in the pd-mode plan routing (a name switch together with a
/// `text` client or a `makefilename` in one patch).
#[cfg(test)]
mod nametrap_tests;

/// Cycle 157 (w1-arrayread, D5): vanilla Pd's reading `array` subcommands in libpd / pdlang mode (`QSim::pd_array_q`).
#[cfg(test)]
mod array_cycle157_tests;

/// Cycle 158 (w1-mtab, D5 / B88): tables written at run time in libpd / pdlang mode (`QSim::pd_tab_q`).
#[cfg(test)]
mod mtab_cycle158_tests;

/// Cycle 159 (w1-mtabrange, D5 / B88): `array sum` / `get` / `max` / `min` over a table written at run time
/// (`QSim::pd_array_cells_q`, `QE::CellRange`).
#[cfg(test)]
mod mtabrange_cycle159_tests;

/// Cycle 120 (w2-iemguiinit, D2): an iemgui's init output at load in libpd / pdlang mode (`lower_iemgui_init`).
#[cfg(test)]
mod iemguiinit_cycle120_tests;

/// Cycle 45: the timed static class (DESIGN-control-timed section 6 step 1).
#[cfg(test)]
mod timed_tests;

#[cfg(test)]
mod queue_tests;

// Cycle 225 (w1-poly-loop-plan, B131 shape A step A1): the run-time queue's bounded loop statement at the plan level.
#[cfg(test)]
mod qloop_tests;

// The loop path on real patches (the poly counting-loop probes), built with the test-only loop switch.
#[cfg(test)]
mod qloop_real_tests;

/// Cycle 47 (w2-ctlmisc): libs/pd `tgl` / `stripnote` / `random` / `makenote` from their
/// verbatim text, the empty object box, the shapes hvcc rejects (DESIGN-control-runtime
/// section 15).
#[cfg(test)]
mod misc_tests;

/// Cycle 48 (w2-ctlstrict): B50 (no silent drop of a box pdlang does not lower).
#[cfg(test)]
mod strict_tests;

/// Cycle 50 (w1-tables): control tables (B19 step 13), quotes
/// 844c83ab:harness/testdata/tables-cycle50/hvcc_quotes.txt.
#[cfg(test)]
mod tables_tests;
#[cfg(test)]
mod tabw_cycle101_tests;

/// Cycle 51 (B19 step 14): `desugar_gui`, rule by rule (5d0d5ee1:harness/testdata/gui-cycle51/hvcc_quotes.txt [G1]-[G18]).
#[cfg(test)]
mod gui_tests;

/// Cycle 52 (w1-hostrecv): D102 host-less receives, `list store` `send`, the `symbol` hash name.
#[cfg(test)]
mod hostrecv_tests;
// Cycle 93 (w1-hostr, B-OP7 (c)): a plain `r NAME` nothing sends to is a host receiver on the run-time queue.
#[cfg(test)]
mod hostall_cycle94_tests;
#[cfg(test)]
mod hostr_cycle93_tests;

/// Cycle 53 (w1-sigctl): signal -> control (`snapshot~`, `threshold~`) on the timed path.
#[cfg(test)]
mod sigctl_tests;

#[cfg(test)]
mod midiin_tests;

/// Cycle 55 (w1-midiout, B60 step 2): the MIDI output objects and the host output call.
#[cfg(test)]
mod midiout_tests;

#[cfg(test)]
mod cyclone_var_tests;

/// Cycle 58 (w1-hvparam, B60 step 3): pd2hv's extern declaration rules (quotes [P1] [P3] [P5] [V1]-[V7]
/// [C1] [C2] [G4] of crates/pdlang-codegen/testdata/hvparam-cycle58/hvcc_quotes.txt).
#[cfg(test)]
mod host_param_decl_tests;

#[cfg(test)]
mod binop_var_tests;
#[cfg(test)]
mod pdmtof_cycle127_tests;

/// Cycle 63 (w1-fire1, B54 / B70): `random` seeded from the build, queue -> `line~`, queue -> `bp~` centre frequency, the
/// new queue entry's guards (quotes 844c83ab:harness/testdata/fire1-cycle63/hvcc_quotes.txt).
#[cfg(test)]
mod fire1_cycle63_tests;

#[cfg(test)]
mod fire2_cycle64_tests;

#[cfg(test)]
mod fm6_cycle70_tests;

/// Cycle 72 (w1-fm8, BF-10 / BF-11): `t s` (hvcc's `__cast_s`) and a symbol into `pack`'s left inlet (a stored
/// HASH, printed `0x%X`) on the static schedule, quotes fm8-cycle72 [C2] [C4] [P1]-[P4]; probes p72d-f.
#[cfg(test)]
mod fm8_cycle72_tests;

/// Cycle 73 (w1-fm9, B-OP5 step 9): read-only `tabread` on the run-time queue
/// (`harness/testdata/fm9-cycle73/hvcc_quotes.txt` [A1] [B1] [C3]-[C5] [S1]-[S4]).
#[cfg(test)]
mod queue_tabread_tests;

/// A control `tabwrite` and `tabread` over a patch table on the hvcc-mode run-time queue (the table's points in queue
/// cells, hvcc's cTabwrite / cTabread rules).
#[cfg(test)]
mod hvtabq_tests;

/// Cycle 81 (w1-ctlbin, B78 BF-5 / BF-7 / BF-19): control binop creation args and a compile-time NaN into a
/// comparison (`5d0d5ee1:harness/testdata/ctlbin-cycle81/hvcc_quotes81.txt`).
#[cfg(test)]
mod binfull_cycle81_tests;

/// Cycle 82 (w1-bp, B90): a list into bp~'s fc (element 1 = the cBinop_k's operand), hip~'s fc, and the refused
/// lop~ / vcf~ lists (`5d0d5ee1:harness/testdata/bp-cycle82/hvcc_quotes82.txt` P01-P22).
#[cfg(test)]
mod bp_list_cycle82_tests;

/// Cycle 82 (w1-bp, B78 BF-24): a control message into a plain-PdGraph [inlet~] is dropped with a warning, and an
/// unconnected inlet 0 of rpole~ rzero~ rzero_rev~ bp~ lowers (quotes82 P23-P28, quotes12 F19-F22 F41).
#[cfg(test)]
mod bf24_cycle82_tests;

/// Cycle 83 (w1-lists, B91): a list into lop~'s cutoff / vcf~'s q (the stored cBinop k / moses threshold), and the
/// static / `[metro]` routes into lop~ / hip~ (`5d0d5ee1:harness/testdata/lists-cycle83/hvcc_quotes83.txt` L01-L21).
#[cfg(test)]
mod lop_vcf_list_cycle83_tests;

/// Cycle 83 (w1-lists, B78 BF-2 / BF-5): `-~` `/~` `max~` `min~`: an unconnected left inlet, a missing / non-number
/// argument, a symbol-led message into the var (quotes83 L22-L27).
#[cfg(test)]
mod sigbinop_bf_cycle83_tests;

/// Cycle 90 (w2-cyccmp, B78 BF-2 / BF-5 / BF-31): the same three families for the six cyclone comparisons
/// (`lessthan~` ... `notequals~`): an unconnected left inlet, a missing / non-number argument, an argument plus
/// messages into the right inlet (hv2ir's `fc`), a symbol-led message into the var (quotes90 CY01-CY19).
#[cfg(test)]
mod cyccmp_cycle90_tests;

/// Cycle 87 (w1-midirecv): B98 (a `[r __hv_<midi>]` is a host receiver without a MIDI object), BF-29 (the MIDI input
/// objects' extra creation args), B39's MIDI half (a `;` remote send to a MIDI input receiver name).
#[cfg(test)]
mod midirecv_cycle87_tests;

/// Cycle 88 (w1-midisig): B99 (b), host MIDI I/O in a patch whose control part touches the signal graph.
#[cfg(test)]
mod midisig_cycle88_tests;

/// Cycle 89 (w2-midiout): B99 (a) `midiout` and B99 (c) a user `[s __hv_<x>out @hv_param]` of a list.
#[cfg(test)]
mod midiout_cycle89_tests;

/// Cycle 95 (w1-ctlsig): B70, a control `phasor~` on the run-time queue with control edges into its phase inlet 1.
#[cfg(test)]
mod ctlsig_cycle95_tests;

/// Cycle 97 (w2-hpsig): B70 / B-OP7, control edges into a `lop~` inlet 0, a `sig~` var set by a `snapshot~`, and `line`'s surplus args.
#[cfg(test)]
mod hpsig_cycle97_tests;

/// libpd / pdlang mode: a float into `clip~`'s main inlet 0 (`expand_clip_main_controls`).
#[cfg(test)]
mod clip_main_tests;

/// libpd / pdlang mode: a queue `snapshot~` reading a `clip~` whose bound a message sets.
#[cfg(test)]
mod clipsnap_tests;

/// Cycle 99 (w2-binsc): B-OP7 (e), a signal binop inlet fed by a signal AND a control edge where hvcc compiles the patch.
#[cfg(test)]
mod binsc_cycle99_tests;

/// Cycle 100 (w2-qin): B-OP7, `adc~`, an IEM value GUI with a receive name and extra `delay` creation arguments on the run-time queue path
/// (quotes `35ea9b65:harness/evidence/qin-cycle100/hvcc_quotes100b.txt` QI01-QI13; rows `hvfpar-q100*-hvcc` of `tests/cases/hvfpar.mk`).
#[cfg(test)]
mod qin_cycle100_tests;
// Cycle 105 (w2-ticks1, B105 step 3 part 1): Pd's message tick on the static schedule in pd mode.
#[cfg(test)]
mod pdticks_cycle105_tests;
// Cycle 106 (w1-qticks, B105 step 3 part 2): Pd's message tick on the run-time queue in pd mode.
#[cfg(test)]
mod pdqticks_cycle106_tests;
// Cycle 108 (w2-pipebang, B105 (n)): `pipe` answers a bang with its stored float in pd mode.
#[cfg(test)]
mod pdpipe_cycle108_tests;
// Cycle 122 (w3-tablelist, D2 library cause 4): a list sent to a table's name writes it in libpd / pdlang mode.
/// Pd's `garray` method messages to a table's name (`const`, the refused selectors) and the `[$0] -> [; $1-NAME(` box.
#[cfg(test)]
mod constmsg_tests;
/// Every warning's name, the `collect` / `emit` sink, and the extra words of a send / receive.
#[cfg(test)]
mod named_warnings_tests;
#[cfg(test)]
mod pdtablelist_cycle122_tests;
/// Value computation a scheduled `del` bang reaches, folded at the dispatch (libpd / pdlang mode).
#[cfg(test)]
mod simdeldval_tests;
/// `f` / `float` / `i` / `int` whose output reaches a signal object, on the static loadbang schedule.
#[cfg(test)]
mod simvalue_cycle285_tests;
/// The pd-mode run-time queue: a `snapshot~` beside an `env~`, and `until`.
#[cfg(test)]
mod snapenv_until_tests;
/// The control chain only an unexposed receive feeds is commented out with it.
#[cfg(test)]
mod unexposed_chain_tests;
