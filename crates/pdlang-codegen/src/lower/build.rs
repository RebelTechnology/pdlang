//! The public module builders and the graph walk (`build_graph_module_inner`).

use super::build_libm_fminmax;
use super::memo::*;
use super::{
    adc_num_inputs, arg_f32, biquad_args_mode, bp_args, bp_args_mode, bp_coeffs_ir, build_ctl_rt,
    build_fp_binop_intrinsic, ctx_slot_ptr_elem, delay_size_at, emit_block_loop, emit_ctx_process,
    emit_hv_bang_post, emit_pd_cos_table, entry_alloca, fanin_add_key, freq_to_inc, freq_to_inc_pd,
    freq_to_inc_pd_osc, freq_to_inc_pd_osc1, hv_dac_order, hv_noise_init_state, hv_snap_order,
    osc_signal_driven, pd_bp_coefs_ir, pd_bq_coef_key, pd_cap_at, pd_conv32, pd_head_ir,
    pd_hip_coef, pd_hip_normal, pd_lop_coef, pd_lop_conv, pd_noise_init_state, pd_osc_1word_exact,
    pd_osc_word, pd_size_ir, q_lop_driven, qwc, resolve_edge, resolve_signal,
    resolve_tabsend_input, unary_f32, zero_inlet_key, AddressSpace, BinRight, Builder, Context,
    ControlPlan, CtlOp, CtlRt, DelayPlan, DelayRt, FilterInstance, FilterKind, FloatValue, FmaPlan,
    FunctionValue, IntPredicate, IntValue, Linkage, Module, OscInstance, Patch, PhasorMode,
    PointerValue, QueueRt, SendRecvPlan, Signal, StateAbi, StateAlloc, TabW, CTX_SLOT_BYTES,
    DEFAULT_MAX_SR, DELAY_MAX_CAP, HV_LOP_TWO_PI, PD_CFILT_WORDS, PD_FILT_WORDS, PD_NOISE_MD,
    PD_OSC1_MD, PD_OSC_SUB_MD, PD_OSC_WORDS, PD_VCF_TWOPI, PD_VCF_WORDS,
};
use super::{pdparse, sigexpr, tabsig};
use super::{BiquadState, OutBufs, SampleGraph, SegRole, TabSig};
use crate::compile::{Abi, BuildSettings};
use inkwell::types::{FloatType, IntType, PointerType, VoidType};
use pdlang_control::control::warn::{self, Warning};
use pdlang_control::control::HostOpts;
use pdlang_front::compat::{
    ClassModel, FasterKernel, GraphRules, HostRules, Kernels, OrderRules, RefusalText,
    SignalInletRule, TableModel,
};
use pdlang_front::diag;
use pdlang_front::diag::{Code, Diag};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use std::rc::Rc;

/// Build the `pdlang_render` module for an arbitrary (in-scope) patch by WALKING
/// THE PARSED GRAPH — the single lowering pass. It finds the `dac~`, resolves the
/// `Signal` feeding each of its inlets (0 = L, 1 = R) from the parsed edges, allocates one phase slot per
/// `osc~` in first-encounter order, and in the inner loop evaluates each inlet's
/// signal and stores it. Scope: `osc~`/`sig~`/`*~`/`+~`/`-~`/`/~`/`dac~` (both
/// scalar and two-signal binops; `sig~` a constant source); any other object or
/// missing endpoint is a hard error. Reuses the existing `osc_sample` +
/// plain `build_float_mul` / `build_float_add` / `build_float_sub` /
/// `build_float_div` and a `sig~` `ConstantFP` — no new kernel, 0 fast-math.
///
/// Output geometry matches the osc~/dac~ slice: stereo, block-major,
/// `[bs L][bs R]` within each block (see the module header + `render_driver.c`).
pub fn build_module_from_graph<'ctx>(
    ctx: &'ctx Context,
    name: &str,
    patch: &Patch,
) -> Result<Module<'ctx>, Diag> {
    build_module_from_graph_seeded(ctx, name, patch, None)
}

/// `build_module_from_graph` with the per-build `noise~` seeds.
///
/// `noise_seeds[k]` is the integer seed of the k-th `noise~` object of the patch
/// in FILE order (ascending parsed node index, counting every `noise~` node,
/// connected or not). hvcc reduces objects in that order and bakes one
/// `cRandom_init(.., <seed>)` per noise~ into its C; the harness prints them
/// (`--print-hvcc-seeds`, cRandom_init order) and the CLI takes them as
/// `--noise-seed s1[,s2..]`. A patch with a reachable noise~ and NO seeds is an
/// honest HARD ERROR: hvcc has no canonical seed — it draws a fresh one per
/// build — so there is no default pdlang could truthfully claim to match. A seed
/// count different from the patch's noise~ count is likewise a hard error.
pub fn build_module_from_graph_seeded<'ctx>(
    ctx: &'ctx Context,
    name: &str,
    patch: &Patch,
    noise_seeds: Option<&[i64]>,
) -> Result<Module<'ctx>, Diag> {
    build_graph_module(
        ctx,
        name,
        patch,
        settings(Abi::Render, noise_seeds, DEFAULT_MAX_SR),
    )
}

/// The settings of a public builder's build.
fn settings(abi: Abi, noise_seeds: Option<&[i64]>, max_sr: u32) -> BuildSettings<'_> {
    BuildSettings {
        abi,
        noise_seeds,
        max_sr,
    }
}

/// `build_module_from_graph_seeded` with an explicit compile-time maximum sample
/// rate: the capacity of every `delwrite~` table
/// is its size at `max_sr`. No effect on patches without delay lines. The compile builds through
/// [`crate::compile::plan_graph`] and [`build_planned_module`], with its request's [`BuildSettings`].
#[cfg(test)]
pub(crate) fn build_module_from_graph_opts<'ctx>(
    ctx: &'ctx Context,
    name: &str,
    patch: &Patch,
    noise_seeds: Option<&[i64]>,
    max_sr: u32,
) -> Result<Module<'ctx>, Diag> {
    build_graph_module(ctx, name, patch, settings(Abi::Render, noise_seeds, max_sr))
}

/// `build_ctx_module_from_graph_seeded` with an explicit compile-time maximum
/// sample rate (see `build_module_from_graph_opts`).
#[cfg(test)]
pub(crate) fn build_ctx_module_from_graph_opts<'ctx>(
    ctx: &'ctx Context,
    name: &str,
    patch: &Patch,
    noise_seeds: Option<&[i64]>,
    max_sr: u32,
) -> Result<Module<'ctx>, Diag> {
    build_graph_module(ctx, name, patch, settings(Abi::Ctx, noise_seeds, max_sr))
}

/// The persistent-state ABI module for the SAME graphs (and the same hard
/// errors) as `build_module_from_graph_seeded`:
/// ```c
/// int32_t pdlang_ctx_size(void);                     /* bytes, 16-aligned */
/// void    pdlang_init(void *ctx, double sr);         /* zero/seed all state */
/// void    pdlang_process(void *ctx, float *const *out, int32_t n); /* one block */
/// ```
/// Every cell that is an `alloca` in `pdlang_render` lives in the host-owned
/// ctx (4-byte slots in allocation order, each slot of 1 KB or more a block after the hot block —
/// docs/STATE-ABI.md "Ctx layout"); `pdlang_init`
/// runs today's exact init instruction sequence and stores the k-rate constants
/// in ctx; `pdlang_process` runs the shared per-sample body for one block
/// (`out[0]` = L, `out[1]` = R, each `n` floats). No arithmetic differs from the render
/// path, so init + per-block process is bit-identical to `pdlang_render`.
pub fn build_ctx_module_from_graph_seeded<'ctx>(
    ctx: &'ctx Context,
    name: &str,
    patch: &Patch,
    noise_seeds: Option<&[i64]>,
) -> Result<Module<'ctx>, Diag> {
    build_graph_module(
        ctx,
        name,
        patch,
        settings(Abi::Ctx, noise_seeds, DEFAULT_MAX_SR),
    )
}

/// hvcc's `dac~` channel map: for pdlang's two output channels
/// (L = 0, R = 1) the dac~ inlet feeding it, if any. hvcc parses each arg with
/// Python's `int()` (PdAudioIoObject.py:50), gives the dac~ one inlet per arg
/// (HLangDac.py:37) and adds inlet i into output buffer `args[i] - 1`
/// (HLangDac.py:46-50); no args = channels `[1, 2]`. hvcc renders
/// `max(channels)` buffers (HeavyGraph.py:894), so a `dac~ 1` patch has ONE
/// channel there and pdlang's R stays `+0.0`. Hard errors (pdlang's shims are
/// fixed stereo; shapes not proven against hvcc): a channel outside 1..2, a
/// non-integer arg, two inlets on one channel (the order of the two `__add~f`
/// into one buffer is not verified), and an edge into an inlet the args do not
/// create.
/// The `warning:` lines for receives that have an in-patch sender (so hvcc delivers host messages to them) but
/// that the plan does not make host receivers: ONE line per distinct cause, naming up to three receives and the count of the
/// rest (an OWL patch can have dozens of internal `$0` buses). `what` says what the module does with a host message to them.
/// `host-unreachable-receive` warnings, about the first receive named and quoting the cause with its fields
/// ([`Warning::quoting`]): the emitted module is unaffected. Causes are told apart by their text.
fn warn_sent_without_host_input(patch: &Patch, items: &[(usize, String, Diag)], what: &str) {
    let mut causes: Vec<&Diag> = Vec::new();
    for (_, _, c) in items {
        if !causes.iter().any(|d| d.text() == c.text()) {
            causes.push(c);
        }
    }
    for cause in causes {
        let group: Vec<&(usize, String, Diag)> = items
            .iter()
            .filter(|x| x.2.text() == cause.text())
            .collect();
        let named: Vec<String> = group
            .iter()
            .take(3)
            .map(|(i, name, _)| {
                let (cls, at) = pdlang_control::control::recv_label(patch, *i);
                format!("`{}` (node {}) `{}`", cls, at, name)
            })
            .collect();
        let more = if group.len() > 3 {
            format!(" and {} more", group.len() - 3)
        } else {
            String::new()
        };
        let (cls, first) = group
            .first()
            .map(|(i, _, _)| pdlang_control::control::recv_label(patch, *i))
            .map_or((String::new(), None), |(c, at)| {
                (c, at.parse().ok().map(NodeId::from_untyped))
            });
        warn::emit(Warning::new(
            warn::HOST_UNREACHABLE_RECEIVE,
            first,
            format!(
                "control: {}{}: receive{} with an in-patch sender, which {} also delivers host messages to; {}: {}",
                named.join(", "),
                more,
                if group.len() > 1 { "s" } else { "" },
                // libpd binds every receive name, so a host may send to any of them (src/m_pd.c `pd_bind`).
                if patch.compat.rules().refusal_text() == RefusalText::PdMode {
                    "libpd"
                } else {
                    "hvcc"
                },
                what,
                cause
            ),
        )
        .about(&cls)
        .quoting(cause.clone()));
    }
}

/// The inlets of `dac` that write each output channel (L = 0, R = 1), in inlet order. hvcc mode reads a channel
/// argument with Python's `int()` (PdAudioIoObject.py:50; a non-integer is refused). libpd / pdlang mode reads it
/// as Pd does ([`super::signal::pd_io_channel`]), and an inlet whose channel is below 1 writes nothing (src/d_dac.c
/// `dac_dsp` skips a channel outside the device's outputs). A channel above 2 is refused in every mode (pdlang
/// renders stereo). Several inlets may write one channel: each adds into it.
fn dac_channel_map(patch: &Patch, dac: &pdparse::Node) -> Result<[Vec<InletIdx>; 2], Diag> {
    if dac.body.is_empty() {
        // A no-arg dac~ has two inlets (channels [1, 2]); hvcc rejects an edge into a third
        // (its connection is out of range: `list index out of range`).
        if let Some(e) = patch
            .edges
            .iter()
            .find(|e| e.dst_node == dac.index && e.dst_inlet >= InletIdx::new(2))
        {
            return Err(diag!(
                "dac~ (node {}) has 2 inlet(s) but node {} connects to inlet {}",
                dac.index,
                e.src_node,
                e.dst_inlet
            )
            .code(Code::BadConnection)
            .at_node(dac.index, "dac~")
            .at_edge(e.into()));
        }
        return Ok([vec![InletIdx::new(0)], vec![InletIdx::new(1)]]);
    }
    let pd = patch.compat.rules().host_rules() == HostRules::Pd;
    let mut chan: [Vec<InletIdx>; 2] = [Vec::new(), Vec::new()];
    for (i, tok) in dac.body.iter().enumerate() {
        let c: i64 = if pd {
            super::signal::pd_io_channel(tok)
        } else {
            let digits = tok.strip_prefix('+').unwrap_or(tok);
            if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                return Err(diag!(
                    "dac~ (node {}) channel argument `{}` is not an integer (hvcc parses it with \
                     int())",
                    dac.index,
                    tok
                )
                .at_node(dac.index, "dac~")
                .code(Code::IoChannel));
            }
            digits.parse().unwrap_or(i64::MAX)
        };
        if pd && c < 1 {
            continue;
        }
        if !(1..=2).contains(&c) {
            return Err(diag!(
                "dac~ (node {}) channel {} is outside 1..2: pdlang renders stereo only",
                dac.index,
                tok
            )
            .at_node(dac.index, "dac~")
            .code(Code::IoChannel));
        }
        chan[(c - 1) as usize].push(InletIdx::new(i));
    }
    if let Some(e) = patch
        .edges
        .iter()
        .find(|e| e.dst_node == dac.index && e.dst_inlet >= InletIdx::new(dac.body.len()))
    {
        return Err(diag!(
            "dac~ (node {}) has {} inlet(s) but node {} connects to inlet {}",
            dac.index,
            dac.body.len(),
            e.src_node,
            e.dst_inlet
        )
        .code(Code::BadConnection)
        .at_node(dac.index, "dac~")
        .at_edge(e.into()));
    }
    Ok(chan)
}

/// The memo-key inlet slots of the sum of several dac~s (`fanin_add_key(first dac~, 5 + c, j)`):
/// a dac~ has inlets 0 / 1 only (pdlang renders 2 channels) and 7 is `IDENT_REST_INLET`, so no key collides.
const DAC_SUM_INLET: usize = 5;

/// Every `(dac~ node, inlet)` WITH a connection, per output channel (L = 0, R = 1), in hvcc's
/// order of their `__add~f` objects (quotes `crates/pdlang-codegen/testdata/dac/hvcc_quotes84.txt`). Two
/// adds into one buffer commute bit for bit (`s2 + (s1 + 0)`), so their order is only decided (`hv_dac_order`, refused when not
/// proven) for a channel with three or more. A dac~ with nothing connected adds nothing.
/// libpd / pdlang mode: Pd's order ([`pd_dac_order`]) instead of hvcc's.
fn dac_adds(patch: &Patch, dacs: &[&pdparse::Node]) -> Result<[Vec<(usize, InletIdx)>; 2], Diag> {
    let mut adds: [Vec<(usize, InletIdx)>; 2] = [Vec::new(), Vec::new()];
    for d in dacs {
        let chan = dac_channel_map(patch, d)?;
        for (c, inlets) in chan.iter().enumerate() {
            for &k in inlets {
                if patch
                    .edges
                    .iter()
                    .any(|e| e.dst_node == d.index && e.dst_inlet == k)
                {
                    adds[c].push((d.index.untyped(), k));
                }
            }
        }
    }
    for (c, list) in adds.iter_mut().enumerate() {
        if list.len() >= 3 {
            *list = if patch.compat.rules().host_rules() == HostRules::Pd {
                pd_dac_order(patch, list, c)?
            } else {
                hv_dac_order(patch, list, c)?
            };
        }
    }
    Ok(adds)
}

/// Vanilla Pd's order of the adds into one output channel (libpd / pdlang mode): each `dac~` adds its inlets in
/// inlet order when its `dsp` method runs (src/d_dac.c `dac_dsp`, one `plus_perform` per inlet onto the channel's
/// buffer, zeroed each tick), and the `dac~`s run in Pd's DSP chain order ([`super::delay::pd_dsp_order`]).
/// `adds` holds each dac~'s inlets in inlet order. Refused where that order is not modelled for the patch.
fn pd_dac_order(
    patch: &Patch,
    adds: &[(usize, InletIdx)],
    channel: usize,
) -> Result<Vec<(usize, InletIdx)>, Diag> {
    let refuse = || {
        diag!(
            "`dac~` (node {}): {} signal connections add into output channel {} and pdlang does not model Pd's \
             DSP order for this patch, which decides the sum's rounding (the sum is not associative)",
            adds[0].0,
            adds.len(),
            channel + 1
        )
        .at_node(NodeId::from_untyped(adds[0].0), "dac~")
    };
    let order = super::delay::pd_dsp_order(patch).ok_or_else(refuse)?;
    let mut pos = Vec::with_capacity(adds.len());
    for &(d, _) in adds {
        pos.push(
            order
                .iter()
                .position(|n| *n == NodeId::from_untyped(d))
                .ok_or_else(refuse)?,
        );
    }
    let mut sorted: Vec<(usize, (usize, InletIdx))> =
        pos.into_iter().zip(adds.iter().copied()).collect();
    sorted.sort_by_key(|(p, _)| *p);
    Ok(sorted.into_iter().map(|(_, a)| a).collect())
}

/// The front-end rewrite chain, written once. Every path that
/// lowers a parsed patch (`build_graph_module`) or reports on its run-time queue (`queue_diag`,
/// `queue_refusal_census`) takes the patch through this list, in this order. `checks` runs between
/// `lower_hv_init` and the first message-edge drop (the graph walk passes [`graph_checks`]; the queue reports
/// pass none); `warn` gets each warning at the point it is found (the graph walk reports it, [`warn::emit`], the
/// queue reports drop it). An `Err` is the first refusal of `lower_switches`, `lower_hv_init`, `checks` or
/// `expand_hv_tabosc`.
pub(super) fn front_end_passes(
    patch: &Patch,
    checks: &dyn Fn(&Patch) -> Result<(), Diag>,
    warn: &mut dyn FnMut(Warning),
) -> Result<Patch, Diag> {
    // hvcc's GUI value objects as pd2hv builds them (a GUI whose
    // reading is not proven is left as it was, so its refusal is unchanged).
    // A message into a cyclone bitwise abstraction goes nowhere in hvcc (dropped, with
    // the message chain that only fed it); every other patch is unchanged.
    // A user `[r __hv_init]` is an init receiver: rewritten into a marked loadbang node
    // (control::lower_hv_init) before every other rewrite, so every path fires it with the init bang. A patch
    // without one is unchanged.
    // `else/knob` is the same libs/else abstraction as `knob` (renamed first).
    // libpd / pdlang mode: the words after a send / receive name, and an `array` / `text` box's creation arguments
    // its constructor ignores, which Pd never reads, are dropped (each box warned about once), before any route reads
    // the box; hvcc mode: the words after a control send / receive name that hvcc ignores.
    let (plain, extra_warns) = pdlang_control::control::drop_extra_bus_words(patch);
    for w in extra_warns {
        warn(w);
    }
    let ek = pdlang_control::control::else_knob_as_knob(&plain);
    // libpd / pdlang mode: a `set` into a sub-canvas's `block~` and a float into a region's signal binop that only load
    // time sends are written in as their arguments, before any check reads them (`unit/loadfix.rs`).
    let ek = super::unit::loadfix::fold(&ek);
    // libpd / pdlang mode: an `expr~` inlet that takes messages only is its Pd scalar, a `sig~` in front of it (a `$f`
    // read only as a vector operator's operand as a `$v`), before the region and `expr~` checks read the box
    // (`sigexpr/inlets.rs`).
    let ek = sigexpr::pd_sig_expr_inlets(&ek);
    // libpd / pdlang mode check every `switch~` and make it a hidden `sig~` (lower::switch).
    // libpd / pdlang mode: the control boxes nothing can fire (and what only they keep alive) are taken out first
    // (`unit/dead.rs`).
    let ek = super::unit::dead::prune(&ek);
    let ek = super::switch::lower_switches(&ek)?;
    let hvi = pdlang_control::control::lower_hv_init(&ek)?;
    checks(&hvi)?;
    // hvcc mode: each `tabosc4~` is split into libs/pd/tabosc4~.pd's `phasor~` and its table reader (or refused).
    let hvi = super::eval::tabsig::expand_hv_tabosc(&hvi)?;
    let cyc = pdlang_control::control::drop_cyclone_bitwise_messages(&hvi);
    // A message into a plain [inlet~] of rpole~ rzero~ rzero_rev~ cpole~ czero~ czero_rev~ (or
    // bp~'s inlet 0) goes nowhere in hvcc: dropped, with one warning per object on stderr.
    let (cyc, plain_warns) = pdlang_control::control::drop_plain_inlet_messages_named(&cyc);
    for w in plain_warns {
        warn(w);
    }
    // pd2hv's warning for a non-number first argument of `-~` `/~` `max~` `min~` (k = 0,
    // set by insert_binop_vars below).
    // + `pow~` (the same PdBinopObject, quotes99 PW02).
    for w in pdlang_control::control::binop_arg_warnings_named(&cyc) {
        warn(w);
    }
    // A control-only inlet of a cyclone comparison gets pd2hv's `var` (sig~).
    let cyc = pdlang_control::control::insert_cyclone_cmp_vars(&cyc);
    // libpd / pdlang mode: a float into a `clip~`'s main inlet 0 (no signal there) is that inlet's scalar, a `sig~`. Before
    // the rewrite below, so control edges into the bounds compose with it.
    let cyc = pdlang_control::control::expand_clip_main_controls(&cyc);
    // A `clip~` with control edges into its threshold inlets is libs/pd/clip~.pd's `min~` -> `max~` pair.
    let cyc = pdlang_control::control::expand_clip_controls(&cyc);
    // A `lop~` whose inlet 0 takes control edges only gets PdLibSignalGraph's `var 0` in front of it.
    let cyc = pdlang_control::control::expand_lop_controls(&cyc);
    // A control-only inlet of a VANILLA signal binop gets pd2hv's `var` too.
    let cyc = pdlang_control::control::insert_binop_vars(&cyc);
    // libpd / pdlang mode: a float into a lowered C external's signal inlet is that inlet's constant (a `sig~`); any
    // other message into one is refused (a method call).
    let cyc = super::unit::ext::ext_unit_inlets(&cyc)?;
    // libpd / pdlang mode: a `log~`'s right inlet is Pd's scalar (argument or message-set) or signal base.
    let cyc = super::pd_log_tilde_inlets(&cyc);
    // libpd / pdlang mode: each of a `slop~`'s six signal inlets is its connected signal or Pd's scalar.
    let cyc = super::pd_slop_inlets(&cyc)?;
    // libpd / pdlang mode: a `lop~` with a signal on its cutoff inlet ignores the messages sent to that inlet.
    let cyc = super::pd_lop_inlets(&cyc);
    // A pd-mode `tabosc4~`'s message-only frequency inlet gets its Pd scalar as a `sig~ 0`.
    let cyc = super::eval::tabsig::tabosc_scalar_inlets(&cyc);
    // libpd / pdlang mode: a `tabread4~`'s message-only onset inlet gets its Pd scalar as a `sig~ 0`.
    let cyc = super::eval::tabsig::tabread4_onset_inlets(&cyc);
    Ok(pdlang_control::control::desugar_gui(&cyc))
}

/// The graph walk's checks in [`front_end_passes`] (after `lower_hv_init`, before the message-edge drops).
pub(super) fn graph_checks(hvi: &Patch) -> Result<(), Diag> {
    // hvcc's hv2ir rejects a connection into / out of a let a cyclone bitwise
    // abstraction does not have; checked before the message-edge drop.
    pdlang_control::control::check_cyclone_bitwise_lets(hvi)?;
    // The same for a `pow~` (two inlets, one outlet).
    pdlang_control::control::check_pow_lets(hvi)?;
    // Every `expr~` box (pd-mode refusal, parse, lets, no message inlet).
    sigexpr::check_sig_expr_boxes(hvi)
}

/// No checks: the queue reports' `checks` for [`front_end_passes`].
pub(super) fn no_checks(_: &Patch) -> Result<(), Diag> {
    Ok(())
}

#[cfg(test)]
#[path = "passes_tests.rs"]
mod passes_tests;

#[cfg(test)]
#[path = "dlayout_tests.rs"]
mod dlayout_tests;

#[cfg(test)]
#[path = "build/hvbang_tests.rs"]
mod hvbang_tests;

#[cfg(test)]
#[path = "build/bangtilde_tests.rs"]
mod bangtilde_tests;

#[cfg(test)]
#[path = "build/vsnaptilde_tests.rs"]
mod vsnaptilde_tests;

#[cfg(test)]
#[path = "build/printtilde_tests.rs"]
mod printtilde_tests;

#[cfg(test)]
#[path = "build/pdtexts_tests.rs"]
mod pdtexts_tests;

/// The one graph-walk lowering behind both ABIs (`set.abi` picks where state lives
/// and which entry points are emitted; the per-sample lowering is shared): the plan stage
/// ([`crate::compile::plan_graph`]), then the lowering of its plan ([`build_planned_module`]).
fn build_graph_module<'ctx>(
    ctx: &'ctx Context,
    name: &str,
    patch: &Patch,
    set: BuildSettings,
) -> Result<Module<'ctx>, Diag> {
    let plan = crate::compile::plan_graph(patch, &set)?;
    build_planned_module(ctx, name, &plan, &set)
}

/// The plan stage up to the control plan ([`plan_front`]): the patch the control plan reads and what the lowering
/// takes from the front end, every refusal that comes before the control plan already tried.
pub(crate) struct PlanFront {
    abi: StateAbi,
    /// `-fhost-gui`'s host options (docs/DESIGN-host-gui.md section 4), set around every stage: the control layer
    /// reads them while it plans, the ctx tail while it lists the boxes.
    host: Option<HostOpts>,
    /// The patch after [`front_end_passes`]: the signal walk's (unless `lagged`), the control plans' and the class
    /// check's.
    desugared: Patch,
    /// `desugared` as the control plans and the class check see it: the control crate's class table does not know
    /// the test-only identity unit, so it stands as the signal class it stands in for.
    #[cfg(test)]
    known: Patch,
    /// libpd / pdlang mode: `desugared` with each signal `inlet~` of a canvas of a larger block inside a canvas below
    /// one tick as the block unit that delays its input (`unit/nest.rs`), when there is one: the signal walk's patch.
    lagged: Option<Patch>,
    /// [`pd_div_scalar_nodes`].
    div_scalar: Vec<usize>,
}

impl PlanFront {
    /// The patch the control plan is built from.
    pub(crate) fn ctl_patch(&self) -> &Patch {
        #[cfg(test)]
        return &self.known;
        #[cfg(not(test))]
        &self.desugared
    }

    /// `f` under the build's `-fhost-gui` host options.
    pub(crate) fn run<R>(&self, f: impl FnOnce() -> Result<R, Diag>) -> Result<R, Diag> {
        with_gui_host(self.host.as_ref(), f)
    }
}

/// The plan stage's result, the lowering's input ([`build_planned_module`]): [`PlanFront`] and the signal s~ / r~
/// plan holding the control plan (`SendRecvPlan::ctl`).
pub(crate) struct GraphPlan {
    front: PlanFront,
    srp: SendRecvPlan,
}

/// `f` under `host` (the host options of `-fhost-gui`, if set).
fn with_gui_host<R>(
    host: Option<&HostOpts>,
    f: impl FnOnce() -> Result<R, Diag>,
) -> Result<R, Diag> {
    match host {
        None => f(),
        Some(o) => pdlang_control::control::with_host_opts(o.clone(), f),
    }
}

/// The plan stage's first part: the front-end rewrites (`front_end_passes`, with the graph walk's three let / box
/// checks and its two warnings at the points they always had), the non-finite argument refusal, Pd's "DSP loop
/// detected" and the tabosc4~ pre-queue refusals, in this order and all before the control plan. The control plan
/// ([`crate::compile::plan_graph`]) reads [`PlanFront::ctl_patch`]; [`plan_finish`] takes it.
pub(crate) fn plan_front(patch: &Patch, abi: Abi) -> Result<PlanFront, Diag> {
    let abi = match abi {
        Abi::Render => StateAbi::Render,
        Abi::Ctx => StateAbi::Ctx,
    };
    let host = super::abi::hostgui::gui_host_opts(patch).transpose()?;
    let front = with_gui_host(host.as_ref(), || {
        let desugared = front_end_passes(patch, &graph_checks, &mut warn::emit)?;
        let div_scalar = pd_div_scalar_nodes(patch, &desugared);
        let lagged = super::unit::nest::lag_inlets(&desugared);
        let sig = lagged.as_ref().unwrap_or(&desugared);
        // `inf` / `nan` creation-arg text is refused first.
        pdlang_front::pdparse::check_nonfinite_args(sig).map_err(|e| e.code(Code::BadArgument))?;
        // Pd's "DSP loop detected": a true signal loop is refused before any tree is walked (it would recurse
        // without end).
        super::delay::signal_loop_check(sig)?;
        #[cfg(test)]
        let known = super::unit::as_known_class(&desugared);
        #[cfg(test)]
        plan_tabosc(&known)?;
        #[cfg(not(test))]
        plan_tabosc(&desugared)?;
        Ok(PlanFront {
            abi,
            host: None,
            desugared,
            #[cfg(test)]
            known,
            lagged,
            div_scalar,
        })
    })?;
    Ok(PlanFront { host, ..front })
}

/// The plan stage's last part: the control plan's warnings on stderr, then the signal s~ / r~ plan holding it
/// ([`bgm_plans`]).
pub(crate) fn plan_finish(
    front: PlanFront,
    ctl_plan: Option<ControlPlan>,
) -> Result<GraphPlan, Diag> {
    let srp = front.run(|| bgm_plans(front.ctl_patch(), front.abi, ctl_plan))?;
    Ok(GraphPlan { front, srp })
}

/// The lowering of a planned patch ([`build_graph_module_inner`]), then — only for a patch it ACCEPTED, so no
/// refused patch changes its diagnostic — `control::check_lowered_classes`: a box of a class pdlang does not lower
/// is refused wherever it sits instead of being dropped because neither the signal walk nor the control plan
/// reached it.
pub(crate) fn build_planned_module<'ctx>(
    ctx: &'ctx Context,
    name: &str,
    plan: &GraphPlan,
    set: &BuildSettings,
) -> Result<Module<'ctx>, Diag> {
    let f = &plan.front;
    f.run(|| {
        let m = build_graph_module_inner(ctx, name, plan, set)?;
        pdlang_control::control::check_lowered_classes_env(
            f.ctl_patch(),
            matches!(f.abi, StateAbi::Ctx),
            // Only a module whose queue lowered the env~s (their kernels exist) admits them.
            m.get_function("pdlang_env_init0").is_some(),
        )?;
        Ok(m)
    })
}

/// libpd / pdlang mode: the `/~` boxes of `original` (the patch before [`front_end_passes`]) that Pd makes its scalar
/// class, those with a creation argument (`over_new`, `src/d_arithmetic.c`), and that are still a `/~` of the same
/// index in `desugared`. Empty in hvcc mode. [`eval::PD_DIV_SCALAR_MD`](super::eval::PD_DIV_SCALAR_MD) carries them to
/// the lowering, since the passes clear the argument of one whose right inlet takes messages.
pub(super) fn pd_div_scalar_nodes(original: &Patch, desugared: &Patch) -> Vec<usize> {
    if original.compat.rules().kernels() == Kernels::Hvcc {
        return Vec::new();
    }
    original
        .nodes
        .iter()
        .filter(|n| n.kind == pdparse::NodeKind::Object && n.name == "/~" && !n.args.is_empty())
        .map(|n| n.index.untyped())
        .filter(|i| {
            desugared
                .node(NodeId::from_untyped(*i))
                .is_some_and(|d| d.name == "/~")
        })
        .collect()
}

/// The lowering of the plan stage's patch (the signal walk's, [`PlanFront`]) with its plans, under `set`'s `noise~`
/// seeds and maximum sample rate (the ABI is the plan's, [`PlanFront`]).
fn build_graph_module_inner<'ctx>(
    ctx: &'ctx Context,
    name: &str,
    plan: &GraphPlan,
    set: &BuildSettings,
) -> Result<Module<'ctx>, Diag> {
    let f = &plan.front;
    let patch = f.lagged.as_ref().unwrap_or(&f.desugared);
    // Pd's DSP order is asked for once per table reader and writer: sort this patch once.
    let _dsp_walk = super::delay::DspWalkScope::new(patch);
    let (srp, abi, div_scalar) = (&plan.srp, f.abi, &f.div_scalar);
    // ---- build_graph_module_inner's phases ----------------------------------------------
    // `build_graph_module_inner` is the sequence of its phases, each a function below in the order it runs
    // (docs/ARCHITECTURE.md O7): every refusal is tried, and every slot, global and instruction emitted, in that order.
    // Resolve the two dac~ inlets to signal trees, interning oscillators in
    // first-encounter order (L inlet first, then R) so phase-slot allocation
    // order matches the hand-built osc~/dac~ builder for test-osc.pd.
    let dac = bgm_dac(patch);
    let mut oscs_order: Vec<(usize, f64)> = Vec::new();
    let mut lops_order: Vec<(usize, f32, FilterKind)> = Vec::new();
    let mut noises_order: Vec<usize> = Vec::new();
    bgm_tabsends(patch, srp)?;
    let has_print = bgm_plan_prints(&srp.ctl);
    let (sig_l, sig_r) = bgm_roots(
        patch,
        dac,
        srp,
        has_print,
        &mut oscs_order,
        &mut lops_order,
        &mut noises_order,
    )?;
    let mut fb = bgm_feedback(
        patch,
        srp,
        &mut oscs_order,
        &mut lops_order,
        &mut noises_order,
    )?;
    let (sc, qthr_nodes) = bgm_sigctl(
        patch,
        srp,
        &mut oscs_order,
        &mut lops_order,
        &mut noises_order,
    )?;
    let pd_sigctl_order = bgm_pd_sigctl_order(patch, srp, &qthr_nodes)?;
    let tabs = bgm_tabs(
        patch,
        srp,
        qthr_nodes,
        &mut oscs_order,
        &mut lops_order,
        &mut noises_order,
    )?;
    bgm_feedback_close(
        patch,
        srp,
        &mut fb,
        &mut oscs_order,
        &mut lops_order,
        &mut noises_order,
    )?;
    let (mut sigs, del) = bgm_fma(
        patch,
        srp,
        &srp.delay,
        set,
        &lops_order,
        sig_l,
        sig_r,
        fb,
        sc,
        pd_sigctl_order,
        tabs,
    )?;
    let (pd_noise, noise_inits) = bgm_noise_inits(patch, set, &noises_order)?;

    let module = ctx.create_module(name);
    // A wasm32 / thumbv7em compile's module has its target's data layout before any instruction
    // takes an alignment from it.
    crate::stamp_lowering_target(&module, crate::compile::lowering_target())?;
    let builder = ctx.create_builder();
    // libpd / pdlang mode: the scalar-class `/~` boxes, before any signal is lowered (eval.rs `PD_DIV_SCALAR_MD`).
    for ni in div_scalar {
        let md = ctx.metadata_node(&[ctx.metadata_string(&ni.to_string()).into()]);
        module
            .add_global_metadata(super::eval::PD_DIV_SCALAR_MD, &md)
            .map_err(|e| format!("pd /~ metadata: {e}"))?;
    }

    let f32t = ctx.f32_type();
    let f64t = ctx.f64_type();
    let i32t = ctx.i32_type();
    let i64t = ctx.i64_type();
    let f32ptr = ctx.ptr_type(AddressSpace::default());
    let i8ptr = ctx.ptr_type(AddressSpace::default());
    let voidt = ctx.void_type();

    // llvm.fma.f32 — the same true FMA the osc~ kernel uses (SLICE0-OSC-NOTES §2).
    let fma_ty = f32t.fn_type(&[f32t.into(), f32t.into(), f32t.into()], false);
    let fma_fn = module.add_function("llvm.fma.f32", fma_ty, None);

    let (func, sr, render_params, st) = bgm_entry(
        ctx, &module, &builder, abi, f32ptr, f64t, i32t, i8ptr, voidt,
    );
    let two32 = f64t.const_float(4294967296.0);
    let ir = BgmIr {
        ctx,
        module: &module,
        builder: &builder,
        st: &st,
        sr,
        two32,
        f32t,
        f64t,
        i32t,
        i64t,
    };
    let steps = bgm_osc_steps(ir, patch, set, &oscs_order)?;
    let oscs = bgm_osc_slots(ir, patch, srp, &oscs_order, steps);
    let lops = bgm_filters(ir, patch, srp, &lops_order, &sigs.tab_ws);
    let noise_meth: Vec<bool> = noises_order
        .iter()
        .map(|n| sigmeth_slot(patch, *n))
        .collect();
    let (noises, var_ptrs) =
        bgm_state_slots(ir, pd_noise, &noise_inits, &noise_meth, &sigs.var_sends)?;
    let mut del_rt = bgm_blk_rings(ir, &sigs.blk_sends, sigs.tabrecv, &sigs.tab_seeds);
    bgm_delay_lines(ir, &srp.delay, del, &mut del_rt);
    // A delay line written inside a `switch~` canvas writes and reads only while that canvas is on.
    super::switch::check_switched_delays(patch, &srp.delay)?;
    del_rt.gates = super::switch::delay_gates(patch, &srp.delay, &del_rt.plan_tables)
        .into_iter()
        .map(|g| g.map(|f| f.untyped()))
        .collect();
    bgm_units(ir, patch, srp, abi, &mut sigs, &mut del_rt)?;
    // A patch with units made its externals with them; one with only control classes makes them here.
    if sigs.unit.is_none() {
        let src = super::unit::ext::ExtSource {
            patch,
            queue: srp.ctl.as_ref().and_then(|c| c.queue.as_ref()),
        };
        super::unit::ext::emit_init(ir.ctx, ir.module, ir.builder, ir.st, ir.sr, src, None)?;
    }
    // A host-loaded `-resize` read swaps its table's block pointer: only the ctx ABI has blocks.
    if ir.st.ctxp.is_none() {
        if let Some(h) = srp
            .ctl
            .as_ref()
            .and_then(|c| c.queue.as_ref())
            .and_then(|q| q.host_loads.iter().find(|h| h.read.resize))
        {
            let n = patch
                .node(NodeId::from_untyped(h.node))
                .expect("the soundfiler node");
            return Err(diag!(
                "control: `soundfiler` (node {}): a host-loaded `read -resize` is built on the ctx ABI only (its \
                 table's points are the host's buffer, a ctx block)",
                n.index
            ).at_node(n.index, "soundfiler"));
        }
    }
    let ctl_rt = bgm_ctl_rt(ir, patch, srp, &oscs_order, &oscs, &lops_order, &lops);
    bgm_ctl_tables(ir, patch, srp)?;
    bgm_finish(
        ir,
        func,
        fma_fn,
        render_params,
        set,
        srp,
        &oscs,
        &lops,
        &noises,
        &var_ptrs,
        &del_rt,
        &ctl_rt,
        sigs,
    );
    Ok(module)
}

/// The module being built and what every IR phase emits with (its builder, the state allocator, the
/// init function's `sr`, hvcc's 2^32 constant and the scalar types).
#[derive(Clone, Copy)]
struct BgmIr<'a, 'ctx> {
    ctx: &'ctx Context,
    module: &'a Module<'ctx>,
    builder: &'a Builder<'ctx>,
    st: &'a StateAlloc<'ctx>,
    sr: FloatValue<'ctx>,
    two32: FloatValue<'ctx>,
    f32t: FloatType<'ctx>,
    f64t: FloatType<'ctx>,
    i32t: IntType<'ctx>,
    i64t: IntType<'ctx>,
}

/// The s~ / r~ var and block-ring inputs and the delay tables ([`bgm_feedback`]).
struct BgmFb {
    var_inputs: Vec<Signal>,
    blk_inputs: Vec<Signal>,
    del_tables: Vec<usize>,
    del_inputs: Vec<Option<Signal>>,
    var_sends: Vec<usize>,
    blk_sends: Vec<usize>,
    del_used: Vec<usize>,
    vd_used: Vec<usize>,
    /// The block units the trees reached (`SendRecvPlan::units`) and each one's resolved signal inlets.
    unit_nodes: Vec<NodeId>,
    unit_inputs: Vec<Vec<Signal>>,
}

/// The signals into the signal -> control objects ([`bgm_sigctl`]).
struct BgmSc {
    sig_snap: Vec<Option<Signal>>,
    sig_thr: Option<Signal>,
    sig_env: Vec<Option<Signal>>,
    qsnap_order: Vec<usize>,
    sig_qsnap: Vec<Option<Signal>>,
}

/// The pd-mode threshold~ inputs and the table writers / players ([`bgm_tabs`]).
struct BgmTabs {
    sig_qthr: Vec<Option<Signal>>,
    tab_ws: Vec<TabW>,
    sig_tabpd: Vec<(Signal, usize, usize)>,
}

/// Every resolved, fma-rewritten signal the per-sample body reads ([`SampleGraph`] but `srp`).
struct BgmSigs {
    var_sends: Vec<usize>,
    var_inputs: Vec<Signal>,
    blk_sends: Vec<usize>,
    blk_inputs: Vec<Signal>,
    sig_l: Option<Signal>,
    sig_r: Option<Signal>,
    sig_snap: Vec<Option<Signal>>,
    sig_thr: Option<Signal>,
    sig_env: Vec<Option<Signal>>,
    sig_qsnap: Vec<Option<Signal>>,
    qsnap_order: Vec<usize>,
    sig_qthr: Vec<Option<Signal>>,
    pd_sigctl_order: Vec<super::abi::SigCtl>,
    sig_tabpd: Vec<(Signal, usize, usize)>,
    tab_ws: Vec<TabW>,
    tab_ps: Vec<(usize, usize)>,
    /// A libpd / pdlang-mode patch with a `tabreceive~`: the sample's index in Pd's tick is kept ([`bgm_blk_rings`]) and
    /// seeded into the memo each sample.
    tabrecv: bool,
    /// Each `tabreceive~` that runs before the `tabsend~` writing its table: `(the memo key its point is seeded under,
    /// the sender's ring in blk_sends)`.
    tab_rings: Vec<(MemoKey, usize)>,
    /// Each such ring's load-time contents: `(its ring in blk_sends, the table's first 64 points, zero-padded)`.
    tab_seeds: Vec<(usize, Vec<f32>)>,
    /// The block units the trees reached and their resolved inlets; `unit` is their cut ([`bgm_units`]).
    unit_nodes: Vec<NodeId>,
    unit_inputs: Vec<Vec<Signal>>,
    unit: Option<super::unit::UnitPlan>,
}

/// The used delay tables, their writers' inputs and capacities, the used readers ([`bgm_delay_lines`]).
struct BgmDel {
    del_tables: Vec<usize>,
    del_inputs: Vec<Option<Signal>>,
    del_caps: Vec<u32>,
    del_used: Vec<usize>,
    vd_used: Vec<usize>,
}

/// Each oscillator slot's pd flags and step ([`bgm_osc_steps`]).
struct BgmOscSteps<'ctx> {
    pd_slot: Vec<bool>,
    pd_osc: Vec<bool>,
    incs: Vec<IntValue<'ctx>>,
    steplos: Vec<Option<IntValue<'ctx>>>,
}

/// What each filter family's init ([`bgm_filters`]) reads.
#[derive(Clone, Copy)]
#[allow(clippy::type_complexity)]
struct BgmFilt<'a, 'ctx> {
    ir: BgmIr<'a, 'ctx>,
    patch: &'a Patch,
    srp: &'a SendRecvPlan,
    lops_order: &'a [(usize, f32, FilterKind)],
    tab_ws: &'a [TabW],
    prefix: Option<(FloatValue<'ctx>, IntValue<'ctx>, Option<FloatValue<'ctx>>)>,
    zero: FloatValue<'ctx>,
    one: FloatValue<'ctx>,
}

/// Whether the control plan has an output of its own (a print, a host send, a displayed GUI value, a `threshold~`
/// bang into a print): a `dac~` with no connected inlet is refused only when it has none.
fn bgm_plan_prints(p: &Option<ControlPlan>) -> bool {
    p.as_ref()
        .map(|c| {
            c.all_ops().any(|o| matches!(o, CtlOp::Print { .. }))
                    // A timed plan's print events.
                    || c.timed.as_ref().map(|t| t.has_print()).unwrap_or(false)
                    // A run-time queue plan's prints.
                    || c.queue.as_ref().map(|q| q.has_print()).unwrap_or(false)
                    // `-fhost-gui`: a queue plan that reports displayed values to the host.
                    || c.queue.as_ref().is_some_and(|q| !q.gui.is_empty())
                    // A run-time queue plan's host output calls (test_midi_out: no dac~, no print).
                    || c.queue.as_ref().map(|q| q.has_host_send()).unwrap_or(false)
                    // A `threshold~` whose bangs reach a print (run-time prints).
                    || c
                        .sigctl
                        .as_ref()
                        .and_then(|s| s.thr.as_ref())
                        .map(|t| t.outs.iter().any(|o| !o.is_empty()))
                        .unwrap_or(false)
        })
        .unwrap_or(false)
}

/// Phase 1: the dac~. A dac~-less patch lowers as Pd runs it: its signal
/// objects reach no output, so both channels render silence, and its control part (prints, host sends, MIDI) runs as
/// usual; whatever refuses it (the control plan, the class check, the signal lowering) reports its own located text
/// later. In hvcc mode too: a dac~-less `bang~` patch holding a box pdlang does not lower there (`v`, a root `outlet`)
/// reports the class check's text for that box (`hvcc-unknown-class` / `class-not-lowered`), which names the root
/// cause, not the run-time queue's `queue-class` refusal of a route the user never chose.
fn bgm_dac(patch: &Patch) -> Option<&pdparse::Node> {
    patch.nodes.iter().find(|n| n.name == "dac~")
}

/// Phase 1b: in libpd / pdlang mode every `tabsend~` is checked (eval/tabsig.rs `pd_tabsend`: its table, its readers, its
/// connections), whether or not a `tabreceive~` reaches it, so each refused shape is named wherever it sits. hvcc mode has
/// no `tabsend~`: the class check refuses it.
fn bgm_tabsends(patch: &Patch, srp: &SendRecvPlan) -> Result<(), Diag> {
    if patch.compat.rules().table_model() == TableModel::Hvcc {
        return Ok(());
    }
    let mtabs: &[(String, u32, u32)] = srp
        .ctl
        .as_ref()
        .and_then(|c| c.queue.as_ref())
        .map(|q| q.mtabs.as_slice())
        .unwrap_or(&[]);
    for n in patch
        .nodes
        .iter()
        .filter(|n| n.kind == pdparse::NodeKind::Object && n.name == "tabsend~")
    {
        tabsig::pd_tabsend(patch, n, mtabs)?;
    }
    Ok(())
}

/// The plan stage's tabosc4~ pre-queue refusals ([`plan_front`]), tried before the control plan.
fn plan_tabosc(patch: &Patch) -> Result<(), Diag> {
    // A pd-mode `tabosc4~` whose phase inlet takes messages goes to the run-time queue;
    // its own refusals (eval/tabsig.rs `pd_tabosc`: `set`, several names, a sub-patch, a signal into inlet 1, ...;
    // A float frequency over a written table lowers, writer first refused by the writer) are named
    // before the queue's. Over a table a control `tabwrite` / `array set` writes at run
    // time (computed as `pd_mtab_init` does: the queue plan does not exist yet).
    let pre_mtabs = if patch
        .nodes
        .iter()
        .any(|n| pdlang_control::control::q_tabosc_target(patch, n))
    {
        super::eval::tabsig::pre_queue_mtabs(patch)
    } else {
        Vec::new()
    };
    for n in patch
        .nodes
        .iter()
        .filter(|n| pdlang_control::control::q_tabosc_target(patch, n))
    {
        super::eval::tabsig::pd_tabosc(patch, n, &pre_mtabs)?;
    }
    Ok(())
}

/// The control plan's warnings on stderr, then the signal s~ / r~ plan (hvcc's var write/read order, computed once
/// from the whole patch; a patch with no s~/r~ gets an empty plan) holding the control plan, built first so its
/// section-5 hard errors name the control cause ([`plan_finish`]).
fn bgm_plans(
    patch: &Patch,
    abi: StateAbi,
    ctl_plan: Option<ControlPlan>,
) -> Result<SendRecvPlan, Diag> {
    // One warning per receive name with no in-patch sender (the emitted module is unaffected).
    if let Some(c) = &ctl_plan {
        c.warnings.iter().cloned().for_each(warn::emit);
        // One warning per delay box whose pool is the static capacity `delay-pool-cap` (the run-time queue's capped
        // pool; on the static timed path, a hvcc-mode `__delay` that drops a schedule when its 8 slots are taken).
        if let Some(q) = &c.queue {
            q.capped_warnings().into_iter().for_each(warn::emit);
        }
        if let Some(t) = &c.timed {
            t.capped_warnings().into_iter().for_each(warn::emit);
        }
        // A receive nothing in the patch sends to is a HOST receiver on the ctx ABI
        // (`pdlang_send`); the render ABI (`pdlang_render`) has no host input, so there it never fires (the
        // warning). Stderr only: the emitted bytes are the same with or without it.
        // A receive that HAS an in-patch sender is host-addressable in hvcc too (it works in-patch here). On the
        // ctx ABI a plan the run-time queue did not take exports no `pdlang_send` at all, so a host message to it cannot
        // be sent: say so, once per name, with the queue's cause.
        if matches!(abi, StateAbi::Ctx) {
            warn_sent_without_host_input(
                patch,
                &c.no_host_input,
                "this module has no host message input (no `pdlang_send`)",
            );
            // The run-time queue took the patch, but not with these receives as host targets (a queue bound): the module
            // exports `pdlang_send` and answers 0 for their entries.
            if let Some(q) = &c.queue {
                warn_sent_without_host_input(
                    patch,
                    &q.no_host_input,
                    "the run-time control queue does not take it as a host receiver in this patch (`pdlang_send` \
                     returns 0 for it)",
                );
            }
        }
        if !matches!(abi, StateAbi::Ctx) {
            if let Some(q) = &c.queue {
                for (i, name) in &q.plain_host {
                    let (cls, at) = pdlang_control::control::recv_label(patch, *i);
                    warn::emit(Warning::new(
                        warn::UNSENT_RECEIVE,
                        at.parse().ok().map(NodeId::from_untyped),
                        format!(
                            "control: `{}` (node {}): receive `{}` has no in-patch sender; the render ABI \
                             (`pdlang_render`) has no host message input (the ctx ABI delivers it through \
                             `pdlang_send`), so it never fires there",
                            cls, at, name
                        ),
                    )
                    .about(&cls));
                }
            }
        }
    }
    let mut srp = SendRecvPlan::build(patch)?;
    srp.ctl = ctl_plan;
    // `adc~` is lowered on the ctx ABI only (an input buffer, `pdlang_process_in`);
    // the render ABI (`pdlang_render`, the sweep oracle path) keeps its refusal text.
    if matches!(abi, StateAbi::Ctx) {
        srp.adc_ok = true;
        srp.num_inputs = adc_num_inputs(patch)?;
    }
    let srp = srp;
    Ok(srp)
}

/// Phase 3: the output channels' signals (several dac~s summed, else one dac~'s mapped inlets), then the root
/// switch~ gate.
#[allow(clippy::needless_borrow)]
fn bgm_roots(
    patch: &Patch,
    dac: Option<&pdparse::Node>,
    srp: &SendRecvPlan,
    has_print: bool,
    mut oscs_order: &mut Vec<(usize, f64)>,
    mut lops_order: &mut Vec<(usize, f32, FilterKind)>,
    mut noises_order: &mut Vec<usize>,
) -> Result<(Option<Signal>, Option<Signal>), Diag> {
    // A dac~ inlet with NO connection renders silence, as hvcc's (its output
    // buffer is zeroed and nothing is added). Needed by hvcc's verbatim
    // test-send_receive.pd (dac~ inlet 1 unconnected).
    // Several `dac~` objects all add into the shared output buffers:
    // channel c is the left fold of every connected dac~ inlet that hvcc routes to it, in hvcc's signal order.
    // A patch with ONE dac~ keeps the path below unchanged (byte-identical IR).
    // One dac~ with several inlets on one channel (`dac~ 1 1`) adds them the same way.
    let dacs: Vec<&pdparse::Node> = patch.nodes.iter().filter(|n| n.name == "dac~").collect();
    let shared_channel = match dacs.as_slice() {
        [d] => dac_channel_map(patch, d)?.iter().any(|c| c.len() > 1),
        _ => false,
    };
    let (sig_l, sig_r) = if dacs.len() > 1 || shared_channel {
        let adds = dac_adds(patch, &dacs)?;
        let mut sigs: [Option<Signal>; 2] = [None, None];
        for (c, list) in adds.iter().enumerate() {
            for (j, &(d, k)) in list.iter().enumerate() {
                let s = resolve_signal(
                    patch,
                    NodeId::from_untyped(d),
                    k,
                    &mut oscs_order,
                    &mut lops_order,
                    &mut noises_order,
                    &srp,
                )?;
                // __hv_add_f(signal, O, O): the next dac~'s signal + the buffer so far.
                sigs[c] = Some(match sigs[c].take() {
                    None => s,
                    Some(acc) => Signal::Add(
                        fanin_add_key(dacs[0].index.untyped(), InletIdx::new(DAC_SUM_INLET + c), j),
                        Rc::new(s),
                        BinRight::Signal(Rc::new(acc)),
                    ),
                });
            }
        }
        let [sig_l, sig_r] = sigs;
        // libpd / pdlang mode: connected inlets whose channels are below 1 write nothing (`dac_channel_map`).
        let writes_nothing = patch.compat.rules().graph_rules() == GraphRules::Pd
            && patch
                .edges
                .iter()
                .any(|e| dacs.iter().any(|d| d.index == e.dst_node));
        if sig_l.is_none() && sig_r.is_none() && !has_print && !writes_nothing {
            return Err(diag!(
                "no `dac~` of the patch (nodes {}) has a connected inlet",
                dacs.iter()
                    .map(|d| d.index.to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
            .code(Code::NoOutput));
        }
        (sig_l, sig_r)
    } else {
        let dac_index = dac.map(|d| d.index);
        let dac_inlet_connected = |k: InletIdx| {
            dac.is_some()
                && patch
                    .edges
                    .iter()
                    .any(|e| Some(e.dst_node) == dac_index && e.dst_inlet == k)
        };
        // hvcc routes dac~ inlet i to output channel args[i] - 1
        // (HLangDac.py:46-50; no args = [1, 2], PdAudioIoObject.py:47-51). `chan[c]`
        // is the dac~ inlet feeding pdlang's output channel c (L = 0, R = 1); the
        // no-arg / `dac~ 1 2` / `dac~ 1` maps are the identity, so their IR is unchanged.
        let chan: [Option<InletIdx>; 2] = match dac {
            Some(d) => dac_channel_map(patch, d)?.map(|c| c.first().copied()),
            None => [None, None],
        };
        let chan_connected = |c: usize| chan[c].map(dac_inlet_connected).unwrap_or(false);
        let sig_l = if chan_connected(0) {
            Some(resolve_signal(
                patch,
                dac_index.expect("a connected channel has a dac~"),
                chan[0].expect("connected channel has an inlet"),
                &mut oscs_order,
                &mut lops_order,
                &mut noises_order,
                &srp,
            )?)
        } else {
            None
        };
        let sig_r = if chan_connected(1) {
            Some(resolve_signal(
                patch,
                dac_index.expect("a connected channel has a dac~"),
                chan[1].expect("connected channel has an inlet"),
                &mut oscs_order,
                &mut lops_order,
                &mut noises_order,
                &srp,
            )?)
        } else {
            None
        };
        // libpd / pdlang mode: a connected inlet whose channel is below 1 writes nothing, and the patch is silent as
        // in Pd (`dac_channel_map`).
        let writes_nothing = patch.compat.rules().graph_rules() == GraphRules::Pd
            && patch.edges.iter().any(|e| Some(e.dst_node) == dac_index);
        if let Some(d) =
            dac.filter(|_| sig_l.is_none() && sig_r.is_none() && !has_print && !writes_nothing)
        {
            return Err(diag!("dac~ (node {}) has no connected inlet", d.index)
                .at_node(d.index, "dac~")
                .code(Code::NoOutput)
                .id("DAC_NO_INLET"));
        }
        (sig_l, sig_r)
    };
    // A root-canvas `switch~` gates both output channels (lower::switch).
    let (sig_l, sig_r) = super::switch::gate_root(
        patch,
        sig_l,
        sig_r,
        &mut oscs_order,
        &mut lops_order,
        &mut noises_order,
        &srp,
    )?;
    Ok((sig_l, sig_r))
}

/// The queue plan's run-time tables (`QueuePlan::mtabs`), empty without a run-time queue.
fn plan_mtabs(srp: &SendRecvPlan) -> &[(String, u32, u32)] {
    srp.ctl
        .as_ref()
        .and_then(|c| c.queue.as_ref())
        .map(|q| q.mtabs.as_slice())
        .unwrap_or(&[])
}

/// The libpd / pdlang-mode `tabsend~` boxes outside every region (a canvas of 64 samples) that store into their table's
/// queue cells, which a control `tabread` reads between ticks (eval/tabsig.rs `tabsend_in_cells`). Pd's
/// `tabsend_perform` stores `min(64, points)` points of its input at each tick, so the cells hold the last tick's.
fn root_tabsend_stores(patch: &Patch, srp: &SendRecvPlan) -> Vec<usize> {
    if patch.compat.rules().table_model() == TableModel::Hvcc {
        return Vec::new();
    }
    let mtabs = plan_mtabs(srp);
    patch
        .nodes
        .iter()
        .filter(|n| {
            n.kind == pdparse::NodeKind::Object
                && n.name == "tabsend~"
                && tabsig::tabsend_in_cells(mtabs, n.index)
                && matches!(tabsig::tabrecv_block(patch, n), Ok(64))
        })
        .map(|n| n.index.untyped())
        .collect()
}

/// A root `tabsend~` `n`'s block ring input `input`, made its store into the table's queue cells when it is one of
/// [`root_tabsend_stores`]: the sender's own `Signal::TabRecv` (keyed by the sender, fed its input), whose evaluation
/// stores the flushed sample at its place in the tick (eval.rs) and yields what a `tabreceive~` that runs after it
/// would copy, which the ring then holds for one that runs before it.
fn root_tabsend_store(
    patch: &Patch,
    srp: &SendRecvPlan,
    n: &pdparse::Node,
    input: Signal,
) -> Result<Signal, Diag> {
    if !root_tabsend_stores(patch, srp).contains(&n.index.untyped()) {
        return Ok(input);
    }
    let Some(data) = tabsig::pd_tabsend(patch, n, plan_mtabs(srp))? else {
        return Ok(input);
    };
    let name = match n.args.first() {
        Some(pdparse::Arg::Sym(s)) => s.clone(),
        _ => String::new(),
    };
    Ok(Signal::TabRecv(
        node_key(n.index.untyped()),
        Box::new(TabSig {
            interp: false,
            name,
            data,
            slot: None,
            alts: Vec::new(),
        }),
        super::signal::TabFeed::Direct(Rc::new(input)),
        64,
    ))
}

/// Phase 4: each interned s~ var's and block ring's input and each used delay table's writer input, repeated until
/// none grows; then the interned lists.
fn bgm_feedback(
    patch: &Patch,
    srp: &SendRecvPlan,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
) -> Result<BgmFb, Diag> {
    let mut fb = BgmFb {
        var_inputs: Vec::new(),
        blk_inputs: Vec::new(),
        del_tables: Vec::new(),
        del_inputs: Vec::new(),
        var_sends: Vec::new(),
        blk_sends: Vec::new(),
        del_used: Vec::new(),
        vd_used: Vec::new(),
        unit_nodes: Vec::new(),
        unit_inputs: Vec::new(),
    };
    bgm_feedback_close(patch, srp, &mut fb, oscs_order, lops_order, noises_order)?;
    Ok(fb)
}

/// Resolves what the vars, block rings and delay tables interned so far still lack (`fb` is extended in place and its
/// interned lists refreshed), repeating until none grows. Phase 4 runs it once after the dac~ trees; it runs again after
/// the last phase that resolves a tree (`bgm_tabs`), because a signal -> control input or a table writer's input can
/// read an `r~` / `catch~` whose var or ring no earlier tree interned: that var's `s~` input and its sample-start seed
/// must exist for the read to evaluate.
#[allow(clippy::needless_borrow)]
fn bgm_feedback_close(
    patch: &Patch,
    srp: &SendRecvPlan,
    fb: &mut BgmFb,
    mut oscs_order: &mut Vec<(usize, f64)>,
    mut lops_order: &mut Vec<(usize, f32, FilterKind)>,
    mut noises_order: &mut Vec<usize>,
) -> Result<(), Diag> {
    // The input of every interned one-sample var's s~ (resolved AFTER the dac~
    // trees, so prior patches' slot order is unchanged; resolving a var input
    // may intern further vars, hence the index loop).
    // Delay lines: the tables of every reached delread~, in
    // first-use order, and each table's writer input (resolved AFTER the dac~
    // trees and s~ vars, so no prior patch's slot order changes; a writer's
    // input may reach more readers of its own table — feedback — hence the loop).
    let dp = &srp.delay;
    // A writer's input can intern a var of its own (`r~` into a `delwrite~`: the previous
    // sample's value, pre-seeded at the sample start), and a var's input can reach more delay reads; the two loops
    // therefore repeat until neither grows (a patch with no `s~` / `r~` or no delay line runs each loop once, as before).
    loop {
        // A unit with no signal outlet (`avg~`, a C external) is read by no tree, so no walk reaches it: it is a sink,
        // instantiated and run each tick whether or not anything reads it, as Pd's DSP chain runs it.
        for n in &patch.nodes {
            let sink = n.kind == pdparse::NodeKind::Object
                && patch.compat.rules().graph_rules() == GraphRules::Pd
                && super::unit::unit_class(patch, &n.name).is_some_and(|c| c.n_out == 0);
            // So is a reblocked canvas whose `tabsend~` stores into a table a control `tabread` reads: Pd runs it
            // whether or not its `outlet~`s are read.
            let stores = n.kind == pdparse::NodeKind::Object
                && super::unit::region::shape_of(patch, n).is_some()
                && !super::unit::region::tab_stores(patch, super::unit::region::canvas_of(n.index))
                    .is_empty();
            if (sink || stores) && !srp.units.borrow().contains(&n.index.untyped()) {
                srp.units.borrow_mut().push(n.index.untyped());
            }
        }
        // A root `tabsend~` that stores into its table's queue cells is a block ring writer: its store is that ring's
        // input ([`root_tabsend_stores`]), evaluated each sample of the tick.
        for s in root_tabsend_stores(patch, srp) {
            srp.block_slot(s);
        }
        while fb.var_inputs.len() < srp.vars.borrow().len() {
            let s = srp.vars.borrow()[fb.var_inputs.len()];
            fb.var_inputs.push(resolve_signal(
                patch,
                NodeId::from_untyped(s),
                InletIdx::new(0),
                &mut oscs_order,
                &mut lops_order,
                &mut noises_order,
                &srp,
            )?);
        }
        // Pd modes: each block ring's writer input (resolving one may intern more rings or vars).
        while fb.blk_inputs.len() < srp.blocks.borrow().len() {
            let s = srp.blocks.borrow()[fb.blk_inputs.len()];
            // A `tabsend~`'s ring (a `tabreceive~` that runs before it reads it): its input, or the zero scalar.
            let input = match patch
                .node(NodeId::from_untyped(s))
                .filter(|n| n.name == "tabsend~")
            {
                Some(n) => {
                    let input = resolve_tabsend_input(
                        patch,
                        n,
                        &mut oscs_order,
                        &mut lops_order,
                        &mut noises_order,
                        &srp,
                    )?;
                    root_tabsend_store(patch, srp, n, input)?
                }
                None => resolve_signal(
                    patch,
                    NodeId::from_untyped(s),
                    InletIdx::new(0),
                    &mut oscs_order,
                    &mut lops_order,
                    &mut noises_order,
                    &srp,
                )?,
            };
            fb.blk_inputs.push(input);
        }
        // Each reached block unit's signal inlets (resolving one may intern more units, vars or rings).
        while fb.unit_inputs.len() < srp.units.borrow().len() {
            let u = srp.units.borrow()[fb.unit_inputs.len()];
            let n_in = patch
                .node(NodeId::from_untyped(u))
                .and_then(|n| super::unit::unit_class_at(patch, n))
                .map_or(0, |c| c.n_in);
            let mut ins = Vec::new();
            // A reblocked canvas (`unit/region.rs`): the parent's signal into each `inlet~` (zero when unconnected, as in
            // Pd), then the inner tree of each `outlet~` (the canvas's own wiring; zero when nothing feeds it).
            if let Some(sh) = patch
                .node(NodeId::from_untyped(u))
                .and_then(|n| super::unit::region::shape_of(patch, n))
            {
                for idx in sh.ins.iter().chain(sh.outs.iter()) {
                    let wired = patch
                        .edges
                        .iter()
                        .any(|e| e.dst_node == (*idx) && e.dst_inlet == InletIdx::new(0));
                    ins.push(if wired {
                        resolve_signal(
                            patch,
                            *idx,
                            InletIdx::new(0),
                            &mut oscs_order,
                            &mut lops_order,
                            &mut noises_order,
                            &srp,
                        )?
                    } else {
                        Signal::Sig(node_key((*idx).untyped()), 0.0)
                    });
                }
                // Then the sender's input of each ring of the canvas (a `tabreceive~` that runs before its `tabsend~`, a
                // `receive~` before its `send~`: `unit/region.rs` `tab_rings`), stored at each sample for the next run.
                for ring in super::unit::region::tab_rings(
                    patch,
                    super::unit::region::canvas_of(NodeId::from_untyped(u)),
                ) {
                    let sender = patch.node(ring.sender).ok_or_else(|| {
                        diag!("`tabsend~` (node {}) is missing", ring.sender)
                            .at_node(ring.sender, "tabsend~")
                    })?;
                    ins.push(resolve_tabsend_input(
                        patch,
                        sender,
                        &mut oscs_order,
                        &mut lops_order,
                        &mut noises_order,
                        &srp,
                    )?);
                }
                // Then the input of each `tabsend~` there that stores into its table's queue cells, which a control
                // `tabread` reads (`unit/region.rs` `tab_stores`), stored at each sample of a run.
                for st in super::unit::region::tab_stores(
                    patch,
                    super::unit::region::canvas_of(NodeId::from_untyped(u)),
                ) {
                    let sender = patch.node(st.sender).ok_or_else(|| {
                        diag!("`tabsend~` (node {}) is missing", st.sender)
                            .at_node(st.sender, "tabsend~")
                    })?;
                    ins.push(resolve_tabsend_input(
                        patch,
                        sender,
                        &mut oscs_order,
                        &mut lops_order,
                        &mut noises_order,
                        &srp,
                    )?);
                }
                fb.unit_inputs.push(ins);
                continue;
            }
            for e in 0..n_in {
                ins.push(resolve_signal(
                    patch,
                    NodeId::from_untyped(u),
                    InletIdx::new(e),
                    &mut oscs_order,
                    &mut lops_order,
                    &mut noises_order,
                    &srp,
                )?);
            }
            // A C external inside a switched canvas reads its inputs through a gate of the canvas (`switch::unit_gate`).
            let ins = super::switch::unit_gate(
                patch,
                NodeId::from_untyped(u),
                ins,
                &mut oscs_order,
                &mut lops_order,
                &mut noises_order,
                &srp,
            )?;
            fb.unit_inputs.push(ins);
        }
        loop {
            for ri in dp.used.borrow().iter() {
                let t = dp.readers[*ri].table;
                if !fb.del_tables.contains(&t) {
                    fb.del_tables.push(t);
                }
            }
            // vd~ tables after every fixed-reader table: a patch without
            // vd~ keeps its table order (and IR) unchanged.
            for vi in dp.used_vd.borrow().iter() {
                let t = dp.vds[*vi].table;
                if !fb.del_tables.contains(&t) {
                    fb.del_tables.push(t);
                }
            }
            if fb.del_inputs.len() == fb.del_tables.len() {
                break;
            }
            let tb = &dp.tables[fb.del_tables[fb.del_inputs.len()]];
            if tb.bare.is_some() {
                // Bare vd~ table: never written, no input.
                fb.del_inputs.push(None);
                continue;
            }
            let w = tb.writer;
            fb.del_inputs.push(Some(resolve_signal(
                patch,
                w,
                InletIdx::new(0),
                &mut oscs_order,
                &mut lops_order,
                &mut noises_order,
                &srp,
            )?));
        }
        if fb.var_inputs.len() == srp.vars.borrow().len()
            && fb.blk_inputs.len() == srp.blocks.borrow().len()
            && fb.unit_inputs.len() == srp.units.borrow().len()
        {
            break;
        }
    }
    fb.unit_nodes = srp
        .units
        .borrow()
        .iter()
        .map(|&u| NodeId::from_untyped(u))
        .collect();
    fb.var_sends = srp.vars.borrow().clone();
    fb.blk_sends = srp.blocks.borrow().clone();
    fb.del_used = dp.used.borrow().clone();
    fb.vd_used = dp.used_vd.borrow().clone();
    Ok(())
}

// The signal into each signal -> control object's inlet 0 (resolved after every
// earlier tree, so no other patch's slot order changes). Only its SIGNAL connections count
// (its messages are the control plan's); none = hvcc's zero buffer; a fan-in is refused.
// HeavyGraph.cascade_expansion sums the SIGNAL connections of ANY inlet (e.g. _LICH_Margot_Chorus's `snapshot~` fed
// by three `*~`): a queue-lowered `snapshot~` (`fanin` = true) sums its signal connections as every other
// signal inlet does, hvcc's left fold of `__add~f` in `InletOrder`'s order (only the signal edges count; the arming
// messages are the control plan's). Every other signal -> control object keeps the fan-in refusal.
#[allow(clippy::needless_borrow)]
pub(super) fn bgm_sc_input(
    patch: &Patch,
    srp: &SendRecvPlan,
    node: Option<usize>,
    fanin: bool,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
) -> Result<Option<Signal>, Diag> {
    let node = match node {
        Some(n) => n,
        None => return Ok(None),
    };
    if fanin {
        let order: Vec<usize> = srp
            .inlet_order
            .edges(node, InletIdx::new(0))
            .iter()
            .copied()
            .filter(|&i| {
                patch
                    .node(patch.edges[i].src_node)
                    .map(pdlang_front::pdparse::sig_src_node)
                    .unwrap_or(false)
            })
            .collect();
        // In pd modes the sum is Pd's DSP chain order, as every other fan-in
        // (`resolve_fanin`); hvcc mode keeps `InletOrder`.
        let order = super::resolve::pd_fanin_order(patch, &srp, order);
        if order.len() > 1 {
            // hvcc mode only: in the pd modes a `*~ 0` source is Pd's `x * 0` (`resolve_edge`).
            if let Some(&i) = order.iter().find(|&&i| {
                patch.compat.rules().order_rules() == OrderRules::Hvcc
                    && srp
                        .inlet_order
                        .dropped
                        .contains(&patch.edges[i].src_node.untyped())
            }) {
                return Err(diag!(
                        "control: node {} inlet 0 has {} signal connections and one comes from `*~ 0` (node {}), which hvcc \
                         deletes with its connections: that fan-in is not verified",
                        node,
                        order.len(),
                        patch.edges[i].src_node
                    )
                    .code(Code::HvccGraph));
            }
            let mut acc = resolve_edge(
                patch,
                &patch.edges[order[0]],
                NodeId::from_untyped(node),
                InletIdx::new(0),
                oscs_order,
                lops_order,
                noises_order,
                &srp,
            )?;
            for (j, &i) in order.iter().enumerate().skip(1) {
                let next = resolve_edge(
                    patch,
                    &patch.edges[i],
                    NodeId::from_untyped(node),
                    InletIdx::new(0),
                    oscs_order,
                    lops_order,
                    noises_order,
                    &srp,
                )?;
                acc = Signal::Add(
                    fanin_add_key(node, InletIdx::new(0), j),
                    Rc::new(acc),
                    BinRight::Signal(Rc::new(next)),
                );
            }
            return Ok(Some(acc));
        }
    }
    let sig: Vec<&pdparse::Edge> = patch
        .edges
        .iter()
        .filter(|e| {
            e.dst_node == NodeId::from_untyped(node)
                && e.dst_inlet == InletIdx::new(0)
                && patch
                    .node(e.src_node)
                    .map(pdlang_front::pdparse::sig_src_node)
                    .unwrap_or(false)
        })
        .collect();
    match sig.as_slice() {
        [] => Ok(None),
        [e] => Ok(Some(resolve_edge(
            patch,
            e,
            NodeId::from_untyped(node),
            InletIdx::new(0),
            oscs_order,
            lops_order,
            noises_order,
            &srp,
        )?)),
        _ => Err(diag!(
            "control: node {} inlet 0 has {} signal connections: a signal fan-in into a \
                 signal -> control object is not verified (Pd sums the signals into its inlet; pdlang lowers \
                 this object from one signal connection only)",
            node,
            sig.len()
        )
        .code(Code::SignalIntoControl)),
    }
}

/// Phase 5: the signal into each snapshot~, the threshold~, each queue-lowered env~ and snapshot~ (with the
/// snapshot~ call order); the pd-mode threshold~ nodes are returned for phases 5b and 6.
#[allow(clippy::needless_borrow)]
fn bgm_sigctl(
    patch: &Patch,
    srp: &SendRecvPlan,
    mut oscs_order: &mut Vec<(usize, f64)>,
    mut lops_order: &mut Vec<(usize, f32, FilterKind)>,
    mut noises_order: &mut Vec<usize>,
) -> Result<(BgmSc, Vec<usize>), Diag> {
    let sc_input = |node: Option<usize>,
                    fanin: bool,
                    oscs_order: &mut Vec<(usize, f64)>,
                    lops_order: &mut Vec<(usize, f32, FilterKind)>,
                    noises_order: &mut Vec<usize>| {
        bgm_sc_input(
            patch,
            srp,
            node,
            fanin,
            oscs_order,
            lops_order,
            noises_order,
        )
    };
    let scp = srp.ctl.as_ref().and_then(|c| c.sigctl.clone());
    // The timed path's signal -> control objects are not gated: one inside a `switch~` canvas is built on the run-time
    // queue only (the hidden `sig~` of its `switch~` couples the patch's control to its signal graph, so the timed path
    // does not take it).
    if let Some(s) = scp.as_ref() {
        for n in s
            .snaps
            .iter()
            .copied()
            .chain(s.thr.as_ref().map(|t| t.node))
        {
            if super::switch::switched_sigctl(patch, NodeId::from_untyped(n)).is_some() {
                let nn = patch
                    .node(NodeId::from_untyped(n))
                    .expect("signal -> control node");
                return Err(diag!(
                    "control: `{}` (node {}): `{}` {}",
                    nn.name,
                    n,
                    nn.name,
                    super::switch::SWITCH_CLASS_REFUSAL
                )
                .at_node(NodeId::from_untyped(n), &nn.name));
            }
        }
    }
    // One input per `snapshot~` (SigCtl::snaps order).
    let mut sig_snap: Vec<Option<Signal>> = Vec::new();
    for sn in scp.as_ref().map(|s| s.snaps.clone()).unwrap_or_default() {
        sig_snap.push(sc_input(
            Some(sn),
            false,
            &mut oscs_order,
            &mut lops_order,
            &mut noises_order,
        )?);
    }
    let sig_thr = sc_input(
        scp.as_ref().and_then(|s| s.thr.as_ref().map(|t| t.node)),
        false,
        &mut oscs_order,
        &mut lops_order,
        &mut noises_order,
    )?;
    // The signal into each queue-lowered env~ (plan order), resolved after every earlier
    // tree (no other patch's slot order changes).
    let env_nodes: Vec<usize> = srp
        .ctl
        .as_ref()
        .and_then(|c| c.queue.as_ref())
        .map(|q| q.envs.iter().map(|e| e.node).collect())
        .unwrap_or_default();
    // In pd modes an env~ fan-in is summed in Pd's DSP chain order, as threshold~'s; hvcc
    // mode refuses it.
    let env_fanin = srp
        .ctl
        .as_ref()
        .and_then(|c| c.queue.as_ref())
        .map(|q| q.pd)
        .unwrap_or(false);
    let mut sig_env: Vec<Option<Signal>> = Vec::new();
    for en in env_nodes {
        // An `env~` in a switched canvas: its input is the canvas's gate, keyed by the box (`abi.rs` calls its kernel
        // only while the gate's flag is on).
        if let Some((c, flag)) = super::switch::switched_sigctl(patch, NodeId::from_untyped(en)) {
            let spec = super::switch::gate_spec(
                patch,
                c,
                flag,
                &mut oscs_order,
                &mut lops_order,
                &mut noises_order,
                srp,
            )?;
            sig_env.push(Some(Signal::Gate(node_key(en), Box::new(spec))));
            continue;
        }
        sig_env.push(sc_input(
            Some(en),
            env_fanin,
            &mut oscs_order,
            &mut lops_order,
            &mut noises_order,
        )?);
    }
    // Rule C: the signal into each queue-lowered snapshot~ (plan order), resolved after
    // every earlier tree (no other patch's slot order changes). A nested patch with >= 2 of them: their plan
    // order must be hvcc's per-graph order (HvGraphs); a pair it does not prove takes an assumed order, warned.
    let qsnap_nodes: Vec<usize> = srp
        .ctl
        .as_ref()
        .and_then(|c| c.queue.as_ref())
        .map(|q| q.snaps.iter().map(|s| s.node).collect())
        .unwrap_or_default();
    // Rule G: in a nested patch with >= 2 of them, the per-sample `__hv_sample_f` calls run in
    // hvcc's per-graph signal order (equal-ts FIFO) whatever the plan order; a pair whose order
    // the model does not prove takes the plan-index tie order with an `unproven-signal-order` warning
    // (`hv_snap_order`). Every other patch: plan order (identity, same IR).
    // (`hv_tree`: S5 or historical flattening -- a sub-patch with snapshot~ and no outlet~ is historical, and its
    // plan order is NOT hvcc's order in general: probes p70a-c, `harness/testdata/fm6/`.)
    let qsnap_order: Vec<usize> = if qsnap_nodes.len() >= 2 && !patch.hv_tree.is_empty() {
        hv_snap_order(patch, &qsnap_nodes)?
    } else {
        let mut ord: Vec<usize> = (0..qsnap_nodes.len()).collect();
        // Several `print~` post their blocks in Pd's DSP order (the last created first), each in the call slot of one
        // of them: the slots keep their places and the `print~`s take them in that order.
        let prints: Vec<usize> = srp
            .ctl
            .as_ref()
            .and_then(|c| c.queue.as_ref())
            .map(|q| {
                (0..q.snaps.len())
                    .filter(|k| q.snaps[*k].print.is_some())
                    .collect()
            })
            .unwrap_or_default();
        if prints.len() >= 2 {
            let Some(dsp) = super::delay::pd_dsp_order_tab(patch) else {
                return Err(diag!(
                    "print~ (node {}): under -fcompat=libpd or pdlang the blocks of {} `print~` are posted in Pd's DSP \
                     sort order, which pdlang does not model for this patch",
                    qsnap_nodes[prints[0]],
                    prints.len()
                ).at_node(NodeId::from_untyped(qsnap_nodes[prints[0]]), "print~"));
            };
            let pos = |k: usize| {
                dsp.iter()
                    .position(|n| *n == NodeId::from_untyped(qsnap_nodes[k]))
                    .unwrap_or(usize::MAX)
            };
            let mut sorted = prints.clone();
            sorted.sort_by_key(|k| pos(*k));
            for (slot, k) in prints.iter().zip(sorted) {
                ord[*slot] = k;
            }
        }
        ord
    };
    let mut sig_qsnap: Vec<Option<Signal>> = Vec::new();
    for sn in qsnap_nodes {
        // A `print~` or `snapshot~` in a switched canvas: its input is the canvas's gate, keyed by the box (`abi.rs`
        // calls its kernel only while the gate's flag is on).
        if let Some((c, flag)) = super::switch::switched_print(patch, NodeId::from_untyped(sn))
            .or_else(|| super::switch::switched_sigctl(patch, NodeId::from_untyped(sn)))
        {
            let spec = super::switch::gate_spec(
                patch,
                c,
                flag,
                &mut oscs_order,
                &mut lops_order,
                &mut noises_order,
                srp,
            )?;
            sig_qsnap.push(Some(Signal::Gate(node_key(sn), Box::new(spec))));
            continue;
        }
        sig_qsnap.push(sc_input(
            Some(sn),
            true,
            &mut oscs_order,
            &mut lops_order,
            &mut noises_order,
        )?);
    }
    // The signal into each pd-mode queue-lowered threshold~ (plan order, fan-in summed as
    // Pd sums it), resolved after every earlier tree (no other patch's slot order changes).
    let qthr_nodes: Vec<usize> = srp
        .ctl
        .as_ref()
        .and_then(|c| c.queue.as_ref())
        .map(|q| q.thrs.iter().map(|t| t.node).collect())
        .unwrap_or_default();
    Ok((
        BgmSc {
            sig_snap,
            sig_thr,
            sig_env,
            qsnap_order,
            sig_qsnap,
        },
        qthr_nodes,
    ))
}

/// Phase 5b: the pd-mode per-sample order of the env~ / threshold~ / tabplay~-done kernels.
fn bgm_pd_sigctl_order(
    patch: &Patch,
    srp: &SendRecvPlan,
    qthr_nodes: &[usize],
) -> Result<Vec<super::abi::SigCtl>, Diag> {
    // The pd-mode per-sample order of the env~ / threshold~ kernels (Pd's DSP order where modelled).
    use super::abi::SigCtl;
    let envn: Vec<usize> = srp
        .ctl
        .as_ref()
        .and_then(|c| c.queue.as_ref())
        .filter(|q| q.pd)
        .map(|q| q.envs.iter().map(|e| e.node).collect())
        .unwrap_or_default();
    // The done-connected tabplay~s' clocks too, in Pd's DSP order (`pd_dsp_order`, which
    // knows the table readers as sources); unmodelled with 2+ clocks: refused.
    let tpdn: Vec<usize> = srp
        .ctl
        .as_ref()
        .and_then(|c| c.queue.as_ref())
        .map(|q| q.tabp_dones.iter().map(|t| t.node).collect())
        .unwrap_or_default();
    // A `bang~` too: it reads no signal, but its clock is queued at the tick's last sample in the same order.
    let bgn: Vec<usize> = srp
        .ctl
        .as_ref()
        .and_then(|c| c.queue.as_ref())
        .map(|q| q.bangs.iter().map(|t| t.node).collect())
        .unwrap_or_default();
    let mut v: Vec<(SigCtl, usize)> = envn
        .iter()
        .enumerate()
        .map(|(k, n)| (SigCtl::Env(k), *n))
        .chain(
            qthr_nodes
                .iter()
                .enumerate()
                .map(|(k, n)| (SigCtl::Thr(k), *n)),
        )
        .chain(
            tpdn.iter()
                .enumerate()
                .map(|(k, n)| (SigCtl::TabDone(k), *n)),
        )
        .chain(bgn.iter().enumerate().map(|(k, n)| (SigCtl::Bang(k), *n)))
        .collect();
    if !v.is_empty() {
        match super::delay::pd_dsp_order(patch) {
            Some(ord) => {
                let pos = |n: usize| {
                    ord.iter()
                        .position(|x| *x == NodeId::from_untyped(n))
                        .unwrap_or(usize::MAX)
                };
                v.sort_by_key(|x| pos(x.1));
            }
            None if !tpdn.is_empty() && v.len() > 1 => {
                return Err(diag!(
                        "tabplay~ (node {}): under -fcompat=libpd or pdlang its done outlet's clock is ordered by Pd's \
                         DSP sort order among the patch's {} signal -> control clocks (env~ / threshold~ / tabplay~), \
                         which pdlang does not model for this patch",
                        tpdn[0],
                        v.len()
                    ).at_node(NodeId::from_untyped(tpdn[0]), "tabplay~"));
            }
            None if !bgn.is_empty() && v.len() > 1 => {
                return Err(diag!(
                    "bang~ (node {}): under -fcompat=libpd or pdlang its clock is ordered by Pd's DSP sort order \
                     among the patch's {} signal -> control clocks (env~ / threshold~ / tabplay~ / bang~), which \
                     pdlang does not model for this patch",
                    bgn[0],
                    v.len()
                ).at_node(NodeId::from_untyped(bgn[0]), "bang~"));
            }
            None => {}
        }
    }
    Ok(v.into_iter().map(|(t, _)| t).collect())
}

/// Phase 6: the signal into each pd-mode queue-lowered threshold~, each message-driven tabwrite~ (its table, slot
/// and input) and each done-connected tabplay~'s signal.
#[allow(clippy::needless_borrow)]
fn bgm_tabs(
    patch: &Patch,
    srp: &SendRecvPlan,
    qthr_nodes: Vec<usize>,
    mut oscs_order: &mut Vec<(usize, f64)>,
    mut lops_order: &mut Vec<(usize, f32, FilterKind)>,
    mut noises_order: &mut Vec<usize>,
) -> Result<BgmTabs, Diag> {
    let sc_input = |node: Option<usize>,
                    fanin: bool,
                    oscs_order: &mut Vec<(usize, f64)>,
                    lops_order: &mut Vec<(usize, f32, FilterKind)>,
                    noises_order: &mut Vec<usize>| {
        bgm_sc_input(
            patch,
            srp,
            node,
            fanin,
            oscs_order,
            lops_order,
            noises_order,
        )
    };
    let mut sig_qthr: Vec<Option<Signal>> = Vec::new();
    for tn in qthr_nodes {
        // A `threshold~` in a switched canvas: its input is the canvas's gate, keyed by the box (`abi.rs` calls its
        // kernel only while the gate's flag is on).
        if let Some((c, flag)) = super::switch::switched_sigctl(patch, NodeId::from_untyped(tn)) {
            let spec = super::switch::gate_spec(
                patch,
                c,
                flag,
                &mut oscs_order,
                &mut lops_order,
                &mut noises_order,
                srp,
            )?;
            sig_qthr.push(Some(Signal::Gate(node_key(tn), Box::new(spec))));
            continue;
        }
        sig_qthr.push(sc_input(
            Some(tn),
            true,
            &mut oscs_order,
            &mut lops_order,
            &mut noises_order,
        )?);
    }
    // Each libpd / pdlang-mode message-driven `tabwrite~` (a sink, resolved after
    // every earlier tree, so no other patch's slot order changes): its table (checked: one writer, readers first in
    // Pd's DSP order), its run-time table slot (shared with its readers) and the signal it records (none connected:
    // Pd's scalar input, 0).
    let mut tab_ws: Vec<TabW> = Vec::new();
    if patch.compat.rules().table_model() == TableModel::Pd {
        for n in &patch.nodes {
            if !pdlang_control::control::q_tabw_target(patch, n) {
                continue;
            }
            let data = tabsig::tabw_table(patch, n)?;
            let slot = match lops_order.iter().position(|(ni, d, k)| {
                *ni == n.index.untyped() && *d == 0.0 && *k == FilterKind::PdTab
            }) {
                Some(i) => i,
                None => {
                    lops_order.push((n.index.untyped(), 0.0, FilterKind::PdTab));
                    lops_order.len() - 1
                }
            };
            // Each table a `set` (constant or run-time) re-targets the writer at gets its own `PdTab` slot,
            // keyed by `(writer node, k + 1 as f32, PdTab)`, initialised to its own data (bgm_filt_tab resolves it by
            // node + discriminator). The writer records into the selected slot (tabw_sample), clamped to its length.
            // The writer's narrowed candidate list from the control plan, so a table
            // outside its id range (one a control `tabwrite` writes, say) is not a candidate and not refused.
            let w_tabsel_names: &[(usize, Vec<String>)] = srp
                .ctl
                .as_ref()
                .and_then(|c| c.queue.as_ref())
                .map(|q| q.tabsel_names.as_slice())
                .unwrap_or(&[]);
            let mut alts = Vec::new();
            for (k, (cand, cd)) in tabsig::tabw_alts(patch, n, w_tabsel_names)?
                .into_iter()
                .enumerate()
            {
                let disc = (k + 1) as f32;
                let aslot = match lops_order.iter().position(|(ni, d, kk)| {
                    *ni == n.index.untyped() && *d == disc && *kk == FilterKind::PdTab
                }) {
                    Some(i) => i,
                    None => {
                        lops_order.push((n.index.untyped(), disc, FilterKind::PdTab));
                        lops_order.len() - 1
                    }
                };
                alts.push(tabsig::TabWAlt {
                    name: cand,
                    slot: aslot,
                    data: cd,
                });
            }
            let has_sig = patch.edges.iter().any(|e| {
                e.dst_node == n.index
                    && patch
                        .node(e.src_node)
                        .map(|s| !pdlang_control::control::tabw_ctl_src(s))
                        .unwrap_or(false)
            });
            let input = if let Some((c, flag)) = super::switch::switched_tabwrite(patch, n.index) {
                // A `tabwrite~` in a switched canvas: its input is the canvas's gate, keyed by the box (`abi.rs`
                // steps the writer only while the gate's flag is on).
                let spec = super::switch::gate_spec(
                    patch,
                    c,
                    flag,
                    &mut oscs_order,
                    &mut lops_order,
                    &mut noises_order,
                    &srp,
                )?;
                Signal::Gate(node_key(n.index.untyped()), Box::new(spec))
            } else if has_sig {
                resolve_signal(
                    patch,
                    n.index,
                    InletIdx::new(0),
                    &mut oscs_order,
                    &mut lops_order,
                    &mut noises_order,
                    &srp,
                )?
            } else {
                Signal::Sig(zero_inlet_key(n.index.untyped()), 0.0)
            };
            tab_ws.push(TabW {
                node: n.index,
                slot,
                data,
                input,
                hv: None,
                early: tabsig::tabw_early(patch, n),
                alts,
            });
        }
    }
    // Each hvcc-mode message-driven `tabwrite~` the same way (its table checked
    // and ordered against its readers, eval/tabsig.rs `hv_tabw_table`), an unconnected signal inlet reading hvcc's
    // zero buffer. One no message reaches is only checked: it never writes.
    if patch.compat.rules().table_model() == TableModel::Hvcc {
        // The readers of the tables whose writers run before their readers (emitted before the outputs).
        let mut written: Vec<usize> = Vec::new();
        for w in patch.nodes.iter().filter(|n| {
            n.kind == pdparse::NodeKind::Object
                && n.name == "tabwrite~"
                && pdlang_control::control::q_hv_tabw_target(patch, n)
        }) {
            if !tabsig::hv_tabw_table(patch, w)?.1 {
                continue;
            }
            written.extend(
                patch
                    .nodes
                    .iter()
                    .filter(|r| {
                        r.kind == pdparse::NodeKind::Object
                            && matches!(r.name.as_str(), "tabread~" | "tabread4~" | "tabosc4~")
                            && !r.args.is_empty()
                            && r.args.first() == w.args.first()
                    })
                    .map(|r| r.index.untyped()),
            );
        }
        for n in &patch.nodes {
            if n.kind != pdparse::NodeKind::Object || n.name != "tabwrite~" {
                continue;
            }
            let (data, early) = tabsig::hv_tabw_table(patch, n)?;
            if !pdlang_control::control::q_hv_tabw_target(patch, n) {
                continue;
            }
            let slot = match lops_order
                .iter()
                .position(|(ni, _, k)| *ni == n.index.untyped() && *k == FilterKind::PdTab)
            {
                Some(i) => i,
                None => {
                    lops_order.push((n.index.untyped(), 0.0, FilterKind::PdTab));
                    lops_order.len() - 1
                }
            };
            let has_sig = patch.edges.iter().any(|e| {
                e.dst_node == n.index
                    && patch
                        .node(e.src_node)
                        .map(|s| !pdlang_control::control::tabw_ctl_src(s))
                        .unwrap_or(false)
            });
            let input = if has_sig {
                resolve_signal(
                    patch,
                    n.index,
                    InletIdx::new(0),
                    &mut oscs_order,
                    &mut lops_order,
                    &mut noises_order,
                    &srp,
                )?
            } else {
                Signal::Sig(zero_inlet_key(n.index.untyped()), 0.0)
            };
            // A writer emitted before the outputs evaluates its input there: a reader in it of a table whose own
            // writer is emitted there too may be read before that write (refused: the two writes are not ordered).
            if early {
                if let Some(r) = written.iter().find(|r| input.find(node_key(**r)).is_some()) {
                    return Err(diag!(
                        "`tabwrite~` (node {}): {}: its input reads a table (reader node {}) whose writer also runs \
                         before its readers (two such writers are not ordered)",
                        n.index,
                        tabsig::HV_TABW_REFUSAL,
                        r
                    ).at_node(n.index, "tabwrite~")
                    .code(Code::TableAccess));
                }
            }
            tab_ws.push(TabW {
                node: n.index,
                slot,
                data,
                input,
                hv: Some(early),
                early: false,
                alts: Vec::new(),
            });
        }
    }
    // Each done-connected queue-driven tabplay~'s signal, slot and point count
    // (`QueuePlan::tabp_dones` order), its slot added after every earlier tree when its signal reaches nothing.
    let mut sig_tabpd: Vec<(Signal, usize, usize)> = Vec::new();
    let tpd_nodes: Vec<usize> = srp
        .ctl
        .as_ref()
        .and_then(|c| c.queue.as_ref())
        .map(|q| q.tabp_dones.iter().map(|t| t.node).collect())
        .unwrap_or_default();
    // Over a table a control object writes at run time, the queue's cells.
    let tpd_mtabs: Vec<(String, u32, u32)> = srp
        .ctl
        .as_ref()
        .and_then(|c| c.queue.as_ref())
        .map(|q| q.mtabs.clone())
        .unwrap_or_default();
    for ni in tpd_nodes {
        let n = patch
            .node(NodeId::from_untyped(ni))
            .ok_or_else(|| format!("tabplay~ node {} not found", ni))?;
        sig_tabpd.push(tabsig::tabplay_signal(
            patch,
            n,
            &mut lops_order,
            &tpd_mtabs,
        )?);
    }
    Ok(BgmTabs {
        sig_qthr,
        tab_ws,
        sig_tabpd,
    })
}

/// Phase 7: hvcc's fma rewrite of every resolved tree, the tabplay~ / tabosc4~ slots and each used delay table's
/// capacity at the settings' `max_sr` (refused above [`DELAY_MAX_CAP`]).
#[allow(clippy::too_many_arguments, clippy::needless_borrow)]
fn bgm_fma(
    patch: &Patch,
    srp: &SendRecvPlan,
    dp: &DelayPlan,
    set: &BuildSettings,
    lops_order: &[(usize, f32, FilterKind)],
    sig_l: Option<Signal>,
    sig_r: Option<Signal>,
    fb: BgmFb,
    sc: BgmSc,
    pd_sigctl_order: Vec<super::abi::SigCtl>,
    tabs: BgmTabs,
) -> Result<(BgmSigs, BgmDel), Diag> {
    let max_sr = set.max_sr;
    let BgmFb {
        var_inputs,
        blk_inputs,
        del_tables,
        del_inputs,
        var_sends,
        blk_sends,
        del_used,
        vd_used,
        unit_nodes,
        unit_inputs,
    } = fb;
    let BgmSc {
        sig_snap,
        sig_thr,
        sig_env,
        qsnap_order,
        sig_qsnap,
    } = sc;
    let BgmTabs {
        sig_qthr,
        tab_ws,
        sig_tabpd,
    } = tabs;

    // Every delayed read in a resolved tree must be seeded at the sample start: refuse here rather than fail when the
    // tree is evaluated.
    srp.check_seeded(
        patch,
        &var_sends,
        &blk_sends,
        sig_l
            .iter()
            .chain(sig_r.iter())
            .chain(sig_snap.iter().flatten())
            .chain(sig_thr.iter())
            .chain(sig_env.iter().flatten())
            .chain(sig_qsnap.iter().flatten())
            .chain(sig_qthr.iter().flatten())
            .chain(var_inputs.iter())
            .chain(blk_inputs.iter())
            .chain(unit_inputs.iter().flatten())
            .chain(del_inputs.iter().flatten())
            .chain(tab_ws.iter().map(|t| &t.input))
            .chain(sig_tabpd.iter().map(|(s, _, _)| s)),
    )?;

    // hvcc's fma_replacement: rewrite the resolved trees AFTER
    // resolution, so slot interning order (and every non-fusing patch's IR) is
    // unchanged.
    let fma_plan = FmaPlan::build(patch, &srp);
    let sig_l = sig_l.map(|s| fma_plan.apply(s)).transpose()?;
    let sig_r = sig_r.map(|s| fma_plan.apply(s)).transpose()?;
    let sig_snap = sig_snap
        .into_iter()
        .map(|s| s.map(|s| fma_plan.apply(s)).transpose())
        .collect::<Result<Vec<Option<Signal>>, Diag>>()?;
    let sig_thr = sig_thr.map(|s| fma_plan.apply(s)).transpose()?;
    let sig_env = sig_env
        .into_iter()
        .map(|s| s.map(|s| fma_plan.apply(s)).transpose())
        .collect::<Result<Vec<Option<Signal>>, Diag>>()?;
    let sig_qsnap = sig_qsnap
        .into_iter()
        .map(|s| s.map(|s| fma_plan.apply(s)).transpose())
        .collect::<Result<Vec<Option<Signal>>, Diag>>()?;
    let sig_qthr = sig_qthr
        .into_iter()
        .map(|s| s.map(|s| fma_plan.apply(s)).transpose())
        .collect::<Result<Vec<Option<Signal>>, Diag>>()?;
    let var_inputs = var_inputs
        .into_iter()
        .map(|s| fma_plan.apply(s))
        .collect::<Result<Vec<Signal>, Diag>>()?;
    let blk_inputs = blk_inputs
        .into_iter()
        .map(|s| fma_plan.apply(s))
        .collect::<Result<Vec<Signal>, Diag>>()?;
    let unit_inputs = unit_inputs
        .into_iter()
        .map(|ins| {
            ins.into_iter()
                .map(|s| fma_plan.apply(s))
                .collect::<Result<Vec<Signal>, Diag>>()
        })
        .collect::<Result<Vec<Vec<Signal>>, Diag>>()?;
    let tab_ws = tab_ws
        .into_iter()
        .map(|mut t| {
            t.input = fma_plan.apply(t.input)?;
            Ok(t)
        })
        .collect::<Result<Vec<TabW>, Diag>>()?;
    // Each resolved pd-mode `tabplay~`'s (node, state slot), its queue command applied at the
    // start of each sample (abi.rs `emit_block_loop`). Each resolved pd-mode
    // `tabosc4~`'s too (its queue phase, applied at a tick start).
    let tab_ps: Vec<(usize, usize)> = lops_order
        .iter()
        .enumerate()
        .filter(|(_, (_, _, k))| *k == FilterKind::PdTabPlay || *k == FilterKind::PdTabOsc)
        .map(|(i, (n, _, _))| (*n, i))
        .collect();
    let del_inputs = del_inputs
        .into_iter()
        .map(|s| s.map(|s| fma_plan.apply(s)).transpose())
        .collect::<Result<Vec<Option<Signal>>, Diag>>()?;
    // Compile-time capacity per used table at `max_sr`.
    let del_caps: Vec<u32> = del_tables
        .iter()
        .map(|t| {
            let tb = &dp.tables[*t];
            let cap = match tb.bare {
                Some(n) => n as u64,
                // A pd-mode table holds Pd's c_n + 2 samples and the vd~ guard words (delay.rs `pd_cap_at`).
                None if tb.pd => pd_cap_at(max_sr, tb.wms, tb.bs),
                None => delay_size_at(max_sr, tb.wms),
            };
            if cap > DELAY_MAX_CAP as u64 {
                Err(diag!(
                    "delwrite~ (node {}) `{}` needs {} samples at the max sample rate {} Hz: \
                     more than the {} supported",
                    tb.writer,
                    tb.name,
                    cap,
                    max_sr,
                    DELAY_MAX_CAP
                )
                .at_node(tb.writer, "delwrite~"))
            } else {
                Ok(cap as u32)
            }
        })
        .collect::<Result<Vec<u32>, Diag>>()?;
    // The `tabsend~` rings (interned in `blk_sends` while the receivers resolved): where each receiver's point is seeded
    // from and what each ring holds at load.
    let ring_of = |sender: usize| blk_sends.iter().position(|x| *x == sender);
    let tab_rings: Vec<(MemoKey, usize)> = srp
        .tab_rings
        .borrow()
        .iter()
        .filter_map(|(r, s)| ring_of(*s).map(|slot| (tabrecv_ring_key(*r), slot)))
        .collect();
    let tab_seeds: Vec<(usize, Vec<f32>)> = srp
        .tab_seeds
        .borrow()
        .iter()
        .filter_map(|(s, pts)| {
            ring_of(*s).map(|slot| {
                let mut v: Vec<f32> = pts.iter().copied().take(64).collect();
                v.resize(64, 0.0);
                (slot, v)
            })
        })
        .collect();
    Ok((
        BgmSigs {
            var_sends,
            var_inputs,
            blk_sends,
            blk_inputs,
            sig_l,
            sig_r,
            sig_snap,
            sig_thr,
            sig_env,
            sig_qsnap,
            qsnap_order,
            sig_qthr,
            pd_sigctl_order,
            sig_tabpd,
            tab_ws,
            tab_ps,
            // A root `tabsend~` that stores into queue cells reads the sample's place in the tick too.
            tabrecv: patch.compat.rules().table_model() == TableModel::Pd
                && (patch
                    .nodes
                    .iter()
                    .any(|n| n.kind == pdparse::NodeKind::Object && n.name == "tabreceive~")
                    || !root_tabsend_stores(patch, srp).is_empty()),
            tab_rings,
            tab_seeds,
            unit_nodes,
            unit_inputs,
            unit: None,
        },
        BgmDel {
            del_tables,
            del_inputs,
            del_caps,
            del_used,
            vd_used,
        },
    ))
}

/// Phase 8: each reached noise~'s initial state from its seed (Pd's creation-order state in the pd modes), the
/// seed count checked.
fn bgm_noise_inits(
    patch: &Patch,
    set: &BuildSettings,
    noises_order: &[usize],
) -> Result<(bool, Vec<i32>), Diag> {
    let noise_seeds = set.noise_seeds;
    // Per-noise~ init state from its seed (file-order rank among ALL noise~).
    let mut all_noise: Vec<usize> = patch
        .nodes
        .iter()
        .filter(|n| n.name == "noise~")
        .map(|n| n.index.untyped())
        .collect();
    all_noise.sort_unstable();
    // docs/DESIGN-compat.md "Step 5": under -fcompat=libpd the rank is Pd's
    // CREATION order (d_osc.c:379-380 seeds from one counter per `noise_new`): the `#X obj` order
    // of the whole file, sub-patch contents where they appear. A flattened sub-patch puts its nodes
    // after its parent's, so the file position (`patch.nesting`) orders them when it is filled.
    let pd_noise = patch.compat.rules().kernels() == Kernels::Pd;
    if pd_noise
        && !patch.nesting.is_empty()
        && all_noise
            .iter()
            .all(|i| patch.nesting.contains_key(&NodeId::from_untyped(*i)))
    {
        all_noise.sort_by_key(|i| patch.nesting[&NodeId::from_untyped(*i)].1);
    }
    // A supplied list longer than the patch's noise~ count is refused even when no noise~ is
    // reachable (a stray seed is a caller mistake, not silently dropped). A shorter list seeds the
    // first noise~ objects; the rest take the default below.
    if let Some(seeds) = noise_seeds {
        if seeds.len() > all_noise.len() {
            return Err(diag!(
                "patch has {} noise~ object(s) but {} noise seed(s) were supplied",
                all_noise.len(),
                seeds.len()
            ));
        }
    }
    // The seed of rank k: the k-th listed one, else the default `pd_noise_init_state(k)`, the state
    // Pd's k-th `noise_new` in a fresh process starts at (307 * 1319^(k+1)).
    let seed_of = |rank: usize| -> i64 {
        noise_seeds
            .and_then(|s| s.get(rank).copied())
            .unwrap_or_else(|| i64::from(pd_noise_init_state(rank)))
    };
    let noise_inits: Vec<i32> = noises_order
        .iter()
        .map(|ni| {
            let rank = all_noise
                .iter()
                .position(|a| a == ni)
                .expect("noise~ node listed");
            if pd_noise {
                // Pd mode: the seed is the noise~'s raw state, as Pd's `seed <n>` message sets it
                // (`x_val = (int)f`, d_osc.c:406-410); the default is Pd's own start state.
                seed_of(rank) as i32
            } else {
                // hvcc mode: hvcc draws a fresh seed per build; the default stands in for that
                // draw and goes through `cRandom_init` like a supplied one.
                hv_noise_init_state(seed_of(rank))
            }
        })
        .collect();
    Ok((pd_noise, noise_inits))
}

/// Phase 9: the init-side function (`pdlang_render` or `pdlang_init`), its entry block and the state allocator.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn bgm_entry<'ctx>(
    ctx: &'ctx Context,
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    abi: StateAbi,
    f32ptr: PointerType<'ctx>,
    f64t: FloatType<'ctx>,
    i32t: IntType<'ctx>,
    i8ptr: PointerType<'ctx>,
    voidt: VoidType<'ctx>,
) -> (
    FunctionValue<'ctx>,
    FloatValue<'ctx>,
    Option<(PointerValue<'ctx>, IntValue<'ctx>, IntValue<'ctx>)>,
    StateAlloc<'ctx>,
) {
    // The init-side function. Render ABI: `void pdlang_render(float* out,
    // double sr, i32 blockSize, i32 numBlocks)` — init AND the block loop in one
    // call (byte-identical to every prior cycle). Ctx ABI:
    // `void pdlang_init(void* ctx, double sr)` — the SAME init instruction
    // sequence, but every state cell lives in the host-owned `ctx` and the
    // k-rate constants are stored there for `pdlang_process` to load.
    let (func, sr, render_params, st) = match abi {
        StateAbi::Render => {
            let fn_ty = voidt.fn_type(
                &[f32ptr.into(), f64t.into(), i32t.into(), i32t.into()],
                false,
            );
            let func = module.add_function(
                &crate::compile::entry_sym("pdlang_render"),
                fn_ty,
                Some(Linkage::External),
            );
            let entry = ctx.append_basic_block(func, "entry");
            builder.position_at_end(entry);
            let out = func.get_nth_param(0).unwrap().into_pointer_value();
            let sr = func.get_nth_param(1).unwrap().into_float_value();
            let bs = func.get_nth_param(2).unwrap().into_int_value();
            let nblk = func.get_nth_param(3).unwrap().into_int_value();
            (func, sr, Some((out, bs, nblk)), StateAlloc::new(None))
        }
        StateAbi::Ctx => {
            // `void pdlang_init_blocks(void *const *blocks, double sr, void *heap, uint32_t heap_bytes)`
            // (docs/DESIGN-memory.md 3.2, docs/STATE-ABI.md "C externals as units"): the real init. The hot
            // block's base is `blocks[0]`; every other block's base is `blocks[i]`, loaded as the block is
            // created (`StateAlloc::new_block_base`); the C externals start on `heap`. `pdlang_init(ctx, sr)`
            // (emitted by `emit_ctx_process` once the layout is final) is the back-to-back wrapper: `blocks[i] =
            // ctx + offset_i` and the heap's minimum after the last block, then a call here.
            let ptrptr = ctx.ptr_type(AddressSpace::default());
            let fn_ty = voidt.fn_type(
                &[ptrptr.into(), f64t.into(), ptrptr.into(), i32t.into()],
                false,
            );
            let func = module.add_function(
                &crate::compile::entry_sym("pdlang_init_blocks"),
                fn_ty,
                Some(Linkage::External),
            );
            let entry = ctx.append_basic_block(func, "entry");
            builder.position_at_end(entry);
            let blocks = func.get_nth_param(0).unwrap().into_pointer_value();
            blocks.set_name("blocks");
            let sr = func.get_nth_param(1).unwrap().into_float_value();
            sr.set_name("sr");
            let heap = func.get_nth_param(2).unwrap().into_pointer_value();
            heap.set_name("heap");
            let heap_bytes = func.get_nth_param(3).unwrap().into_int_value();
            heap_bytes.set_name("heap_bytes");
            // The hot block's base: blocks[0], loaded `align 4`. It is the `ctxp` every hot slot is built on.
            let hot = ctx_slot_ptr_elem(builder, blocks, 0, i8ptr, "block0_p");
            let hot = builder
                .build_load(i8ptr, hot, "ctx")
                .unwrap()
                .into_pointer_value();
            hot.as_instruction().unwrap().set_alignment(4).unwrap();
            let st = StateAlloc::new(Some(hot));
            st.set_blocks_param(blocks);
            st.set_heap_param(heap, heap_bytes);
            (func, sr, None, st)
        }
    };
    (func, sr, render_params, st)
}

/// Phase 10: each oscillator slot's pd flags, the Pd cosine table and osc-1word metadata where needed, and each
/// slot's phase increment.
#[allow(clippy::needless_borrow)]
fn bgm_osc_steps<'ctx>(
    ir: BgmIr<'_, 'ctx>,
    patch: &Patch,
    set: &BuildSettings,
    oscs_order: &[(usize, f64)],
) -> Result<BgmOscSteps<'ctx>, Diag> {
    let max_sr = set.max_sr;
    let BgmIr {
        ctx,
        module,
        builder,
        sr,
        two32,
        f32t,
        f64t,
        i32t,
        ..
    } = ir;
    // --- phase increments: one per oscillator, in first-encounter order ------
    // (Computed up front, exactly as the hand-built osc~/dac~ builder does, so
    // the SSA naming sequence is identical for test-osc.pd → byte-identical IR.)
    // Under `-fcompat=libpd` a phasor~ slot takes Pd's step
    // (docs/DESIGN-compat.md); osc~ slots, and every slot in hvcc mode, are unchanged.
    // An osc~ slot takes the same pd step (Pd's osc~ step in table
    // units is 2048 times phasor~'s, d_osc.c:254), and the module gets Pd's cosine table, whose
    // presence makes every osc~ / cos~ lowering read it (kernels.rs `PD_COSTAB`).
    let pd_slot: Vec<bool> = oscs_order
        .iter()
        .map(|(ni, _)| {
            patch.compat.rules().kernels() == Kernels::Pd
                && patch
                    .node(NodeId::from_untyped(*ni))
                    .map(|n| n.name == "phasor~" || n.name == "osc~")
                    .unwrap_or(false)
        })
        .collect();
    if patch.compat.rules().kernels() == Kernels::Pd
        && patch
            .nodes
            .iter()
            .any(|n| n.name == "osc~" || n.name == "cos~" || n.name == "vcf~")
    {
        // Pd's vcf~ reads the same table (d_osc.h:147).
        emit_pd_cos_table(&module);
    }
    // A pd-mode osc~ slot's step is on Pd's 2^-43-cycle grid: `inc` (the bits above
    // the low 11) plus `steplo` (the low 11, kept in the slot's third state word).
    let pd_osc: Vec<bool> = oscs_order
        .iter()
        .enumerate()
        .map(|(i, (ni, _))| {
            pd_slot[i]
                && patch
                    .node(NodeId::from_untyped(*ni))
                    .map(|n| n.name == "osc~")
                    .unwrap_or(false)
        })
        .collect();
    // A pd slot in a reblocked canvas with an overlap `O` and an up-sampling `U` steps at the canvas's rate, `O U` times
    // the patch's (`unit::region::rate_factor`): its step and the 1-word bound below take `sr * O U`, as Pd's `osc_dsp` /
    // `phasor_dsp` read the canvas's `s_sr` (`src/d_osc.c` 116, 254).
    let rate: Vec<usize> = oscs_order
        .iter()
        .enumerate()
        .map(|(i, (ni, _))| {
            if pd_slot[i] {
                super::unit::region::rate_factor(patch, NodeId::from_untyped(*ni))
            } else {
                1
            }
        })
        .collect();
    let slot_sr = |i: usize| {
        if rate[i] > 1 {
            builder
                .build_float_mul(
                    sr,
                    sr.get_type().const_float(rate[i] as f64),
                    "osc_canvas_sr",
                )
                .unwrap()
        } else {
            sr
        }
    };
    // The pdlang-mode deviation `osc-1word`: in pdlang mode a pd osc~ slot runs the 1-word kernel only when nothing is
    // connected to its frequency inlet and its constant step has no bits below 2^-32 cycles at any
    // sample rate up to `max_sr` (kernels.rs `pd_osc_1word_exact`, |f| >= sr/512): there it is Pd's
    // step exactly. Every other pd osc~ (signal- or message-driven, or a constant below the bound)
    // runs libpd mode's exact kernel. The kernels have no Patch access, so the choice travels as
    // module named metadata listing the 1-word nodes (kernels.rs `PD_OSC1_MD`), added before any
    // osc~ step is lowered and only when one exists: a pdlang module without one is libpd's.
    let pd_osc1: Vec<bool> = oscs_order
        .iter()
        .enumerate()
        .map(|(i, (ni, freq))| {
            pd_osc[i]
                && patch.compat.rules().faster_kernel(FasterKernel::Osc1Word)
                && !patch.edges.iter().any(|e| {
                    e.dst_node == NodeId::from_untyped(*ni) && e.dst_inlet == InletIdx::new(0)
                })
                && pd_osc_1word_exact(*freq, max_sr.saturating_mul(rate[i] as u32))
        })
        .collect();
    if pd_osc1.iter().any(|b| *b) {
        for (i, (ni, _)) in oscs_order.iter().enumerate() {
            if pd_osc1[i] {
                let md = ctx.metadata_node(&[ctx.metadata_string(&ni.to_string()).into()]);
                module
                    .add_global_metadata(PD_OSC1_MD, &md)
                    .map_err(|e| format!("pd osc~ metadata: {e}"))?;
            }
        }
    }
    // An exact pd osc~ in a canvas below one tick (`block~ N`, N < 64, a plain sub-patch:
    // `unit::region::sub_tick_of_canvas`) rounds its phase after every N samples, as Pd performs
    // that canvas 64 / N times a tick (`src/d_osc.h` 121-125). The kernels read N from module named
    // metadata (kernels.rs `PD_OSC_SUB_MD`), added only when such a slot exists.
    for (i, (ni, _)) in oscs_order.iter().enumerate() {
        if !pd_osc[i] || pd_osc1[i] || rate[i] != 1 {
            continue;
        }
        if let Some(n) = super::unit::region::sub_tick_of_canvas(patch, *ni / pdparse::SUB_BASE) {
            let md = ctx.metadata_node(&[
                ctx.metadata_string(&ni.to_string()).into(),
                ctx.metadata_string(&n.to_string()).into(),
            ]);
            module
                .add_global_metadata(PD_OSC_SUB_MD, &md)
                .map_err(|e| format!("pd osc~ metadata: {e}"))?;
        }
    }
    // libpd / pdlang mode: each `lop~`, `rpole~` and `cpole~` of a canvas below one tick flushes its state after each
    // of the canvas's `N`-sample runs (eval.rs `PD_FILT_SUB_MD`), added only when one exists.
    if patch.compat.rules().kernels() == Kernels::Pd {
        for n in patch.nodes.iter().filter(|n| {
            n.kind == pdparse::NodeKind::Object
                && matches!(n.name.as_str(), "lop~" | "rpole~" | "cpole~")
        }) {
            if let Some(b) = super::unit::region::sub_tick_of_canvas(
                patch,
                n.index.untyped() / pdparse::SUB_BASE,
            ) {
                let md = ctx.metadata_node(&[
                    ctx.metadata_string(&n.index.to_string()).into(),
                    ctx.metadata_string(&b.to_string()).into(),
                ]);
                module
                    .add_global_metadata(super::eval::PD_FILT_SUB_MD, &md)
                    .map_err(|e| format!("pd filter metadata: {e}"))?;
            }
        }
    }
    // libpd / pdlang mode: the filters whose left-inlet methods are lowered (`set`, `clear`, `reset`, `ft1`, `ft2`:
    // their carriers), for the kernels (eval.rs `PD_SIGMETH_MD`), added only when one exists.
    if patch.compat.rules().kernels() == Kernels::Pd {
        for n in &patch.nodes {
            if n.kind != pdparse::NodeKind::Object {
                continue;
            }
            let Some((nin, nc)) = super::eval::sigmeth_shape(&n.name) else {
                continue;
            };
            let mut cs = super::resolve::sigmeth_carriers(patch, n.index, nin, nc);
            // A `bp~` without a lowered `clear` lists its fc / q carriers only.
            if n.name == "bp~" && cs.get(2) == Some(&None) {
                cs.truncate(2);
            }
            if cs.iter().all(Option::is_none) {
                continue;
            }
            let mut vals = vec![n.index.to_string()];
            vals.extend(
                cs.iter()
                    .map(|c| c.map_or("-".to_string(), |c| c.to_string())),
            );
            if n.name == "bp~" {
                let (fc, q) = bp_args_mode(n, true)?;
                vals.push(format!("#{}", fc.to_bits()));
                vals.push(format!("#{}", q.to_bits()));
            }
            let md: Vec<_> = vals.iter().map(|v| ctx.metadata_string(v).into()).collect();
            module
                .add_global_metadata(super::eval::PD_SIGMETH_MD, &ctx.metadata_node(&md))
                .map_err(|e| format!("filter method metadata: {e}"))?;
        }
    }
    let mut steplos: Vec<Option<IntValue>> = vec![None; oscs_order.len()];
    let incs: Vec<IntValue> = oscs_order
        .iter()
        .enumerate()
        .map(|(i, (_, freq))| {
            if pd_osc1[i] {
                // The 1-word slot's step (no low bits).
                steplos[i] = Some(i32t.const_zero());
                freq_to_inc_pd_osc1(&builder, f32t, i32t, slot_sr(i), f32t.const_float(*freq))
            } else if pd_osc[i] {
                let (inc, lo) = freq_to_inc_pd_osc(
                    &module,
                    &builder,
                    f32t,
                    i32t,
                    slot_sr(i),
                    f32t.const_float(*freq),
                );
                steplos[i] = Some(lo);
                inc
            } else if pd_slot[i] {
                freq_to_inc_pd(
                    &module,
                    &builder,
                    f32t,
                    i32t,
                    slot_sr(i),
                    f32t.const_float(*freq),
                )
            } else {
                freq_to_inc(&builder, f64t, i32t, sr, two32, *freq)
            }
        })
        .collect();
    Ok(BgmOscSteps {
        pd_slot,
        pd_osc,
        incs,
        steplos,
    })
}

/// Phase 11: one phase slot per oscillator (initialised), the signal-rate phasor~ scales and the instances.
#[allow(clippy::needless_borrow)]
fn bgm_osc_slots<'ctx>(
    ir: BgmIr<'_, 'ctx>,
    patch: &Patch,
    srp: &SendRecvPlan,
    oscs_order: &[(usize, f64)],
    steps: BgmOscSteps<'ctx>,
) -> Vec<OscInstance<'ctx>> {
    let BgmIr {
        builder,
        st,
        sr,
        two32,
        f32t,
        i32t,
        ..
    } = ir;
    let BgmOscSteps {
        pd_slot,
        pd_osc,
        incs,
        steplos,
    } = steps;

    // --- one phase accumulator (uint32) per oscillator -----------------------
    // The first two slots keep the historical names phase_l / phase_r so the
    // two-oscillator osc~/dac~ shape stays byte-identical; a third+ oscillator
    // (not reachable in the osc~/*~/dac~ scope today) would get phaseN.
    let phase_name = |i: usize| -> String {
        match i {
            0 => "phase_l".to_string(),
            1 => "phase_r".to_string(),
            n => format!("phase{}", n),
        }
    };
    let phase_ptrs: Vec<PointerValue> = (0..oscs_order.len())
        .map(|i| {
            if pd_osc[i] {
                st.alloc_array(&builder, i32t, &phase_name(i), PD_OSC_WORDS)
            } else {
                st.alloc(&builder, i32t.into(), &phase_name(i))
            }
        })
        .collect();
    for p in &phase_ptrs {
        builder.build_store(*p, i32t.const_zero()).unwrap();
    }
    for (i, p) in phase_ptrs.iter().enumerate() {
        if pd_osc[i] {
            let lop = pd_osc_word(&builder, i32t, *p, 1, "pdosc_lo0");
            builder.build_store(lop, i32t.const_zero()).unwrap();
            let slp = pd_osc_word(&builder, i32t, *p, 2, "pdosc_steplo0");
            let lo = steplos[i].unwrap_or_else(|| i32t.const_zero());
            builder.build_store(slp, lo).unwrap();
            let cp = pd_osc_word(&builder, i32t, *p, 3, "pdosc_cnt0");
            builder.build_store(cp, i32t.const_zero()).unwrap();
        }
    }

    // Signal-rate phasor~ slots: one `f2sc = (float)(2^32 / sr)`
    // (`sPhasor_init`), emitted ONLY when such a slot exists.
    let mut sig_slots: Vec<usize> = srp
        .ctl
        .as_ref()
        .map(|c| {
            c.phasors
                .iter()
                .filter(|p| p.1 == PhasorMode::Signal)
                .filter_map(|p| oscs_order.iter().position(|(ni, _)| *ni == p.0))
                .collect()
        })
        .unwrap_or_default();
    // A signal-frequency osc~'s inner `__phasor~f` shares the
    // same f2sc (`sPhasor_init`); appended, so the other slots keep their indices.
    for (i, (ni, _)) in oscs_order.iter().enumerate() {
        if osc_signal_driven(patch, *ni) && !sig_slots.contains(&i) {
            sig_slots.push(i);
        }
    }
    let f2sc = if sig_slots.iter().all(|i| pd_slot[*i]) {
        None
    } else {
        let q = builder.build_float_div(two32, sr, "phs_2_32_sr").unwrap();
        Some(builder.build_float_trunc(q, f32t, "phs_f2sc").unwrap())
    };
    // A pd-mode signal-rate phasor~'s scale, `(float)(1/sr) * 2^32` (Pd's conv).
    let f2sc_pd = if sig_slots.iter().any(|i| pd_slot[*i]) {
        Some(pd_conv32(&builder, f32t, sr))
    } else {
        None
    };
    let oscs: Vec<OscInstance> = oscs_order
        .iter()
        .enumerate()
        .map(|(i, (node_index, _))| OscInstance {
            node_index: *node_index,
            phase_ptr: phase_ptrs[i],
            inc: incs[i],
            f2sc: if !sig_slots.contains(&i) {
                None
            } else if pd_slot[i] {
                f2sc_pd
            } else {
                f2sc
            },
            pd: pd_slot[i],
        })
        .collect();
    // node_index is retained for provenance/debuggability of the instance table.
    debug_assert!(oscs
        .iter()
        .all(|o| patch.node(NodeId::from_untyped(o.node_index)).is_some()));
    oscs
}

/// Phase 12: the lop~ / hip~ / bp~ shared sr prefix, then each filter slot's state and init constants, by family
/// ([`bgm_filt_hv`], [`bgm_filt_user`], [`bgm_filt_pd`], [`bgm_filt_tab`]).
fn bgm_filters<'ctx>(
    ir: BgmIr<'_, 'ctx>,
    patch: &Patch,
    srp: &SendRecvPlan,
    lops_order: &[(usize, f32, FilterKind)],
    tab_ws: &[TabW],
) -> Vec<FilterInstance<'ctx>> {
    let BgmIr {
        builder, sr, f32t, ..
    } = ir;

    // --- lop~ / hip~ init: hvcc's loadbang control
    // chains, folded. Emitted ONLY when the patch has a lop~ or hip~ (so every
    // filter-free module, incl. test-osc.pd, emits none of it). The hip~ chain is in the Hip arm below. lop~
    // reproduces hvcc's f32 control math in its order:
    //   sr_f = (float) sr                          cSystem "samplerate"
    //   w    = (sr_f != 0) ? 6.28319f / sr_f : 0   cBinop DIVIDE (msg `6.28319 $1`)
    //   k    = fminf(fc * w, 1.0f)                 cBinop MULTIPLY, then MIN 1
    //   k    = fmaxf(k, 0.0f)                      cBinop MAX 0      (clip 0 1)
    //   b    = k - 1.0f                            cBinop SUBTRACT 1 -> sig~
    // computed once from the RUNTIME sample rate; one zeroed f32 `ym` per lop~.
    if lops_order.is_empty() {
        Vec::new()
    } else {
        // Shared prefix. With any lop~ present it is
        // (srf, wdiv, srnz, w — in this order); a hip~-only module emits just `sr_f` + the sr != 0 test
        // (hip~'s divide is per-instance: `(max(fc,1) * 6.28319f) / sr`).
        let any_lop = lops_order.iter().any(|(_, _, k)| *k == FilterKind::Lop);
        let zero = f32t.const_float(0.0);
        let one = f32t.const_float(1.0);
        // The user filters (rpole~/rzero~/rzero_rev~) need no prefix:
        // a module whose filters are ALL user filters emits none (`None`).
        let prefix = if !lops_order.iter().any(|(_, _, k)| k.is_composite()) {
            None
        } else if any_lop {
            let sr_f = builder.build_float_trunc(sr, f32t, "lop_srf").unwrap();
            let w_div = builder
                .build_float_div(f32t.const_float(HV_LOP_TWO_PI), sr_f, "lop_wdiv")
                .unwrap();
            let sr_nz = builder
                .build_float_compare(inkwell::FloatPredicate::UNE, sr_f, zero, "lop_srnz")
                .unwrap();
            let w = builder
                .build_select(sr_nz, w_div, zero, "lop_w")
                .unwrap()
                .into_float_value();
            Some((sr_f, sr_nz, Some(w)))
        } else if lops_order.iter().any(|(_, _, k)| *k == FilterKind::Hip) {
            let sr_f = builder.build_float_trunc(sr, f32t, "hip_srf").unwrap();
            let sr_nz = builder
                .build_float_compare(inkwell::FloatPredicate::UNE, sr_f, zero, "hip_srnz")
                .unwrap();
            Some((sr_f, sr_nz, None))
        } else {
            // bp~-only module: same `sr_f` + `sr != 0` prefix, own names.
            let sr_f = builder.build_float_trunc(sr, f32t, "bp_srf").unwrap();
            let sr_nz = builder
                .build_float_compare(inkwell::FloatPredicate::UNE, sr_f, zero, "bp_srnz")
                .unwrap();
            Some((sr_f, sr_nz, None))
        };
        let f = BgmFilt {
            ir,
            patch,
            srp,
            lops_order,
            tab_ws,
            prefix,
            zero,
            one,
        };
        lops_order
            .iter()
            .enumerate()
            .map(|(i, (_, fc, kind))| match kind {
                FilterKind::Lop | FilterKind::Hip | FilterKind::Bp => bgm_filt_hv(&f, i, fc, kind),
                FilterKind::RPoleSig
                | FilterKind::RZeroSig
                | FilterKind::RZeroRevSig
                | FilterKind::BiquadArgs
                | FilterKind::PdBiquad
                | FilterKind::PdRPole
                | FilterKind::PdCPole
                | FilterKind::CPole
                | FilterKind::CZero
                | FilterKind::CZeroRev
                | FilterKind::PdCZero
                | FilterKind::PdCZeroRev
                | FilterKind::Vcf => bgm_filt_user(&f, i, fc, kind),
                FilterKind::PdLop
                | FilterKind::PdHip
                | FilterKind::PdBp
                | FilterKind::PdVcf
                | FilterKind::PdSlop
                | FilterKind::PdLopSig
                | FilterKind::Samphold => bgm_filt_pd(&f, i, fc, kind),
                FilterKind::PdFexpr
                | FilterKind::PdTabOsc
                | FilterKind::PdTabPlay
                | FilterKind::PdTab => bgm_filt_tab(&f, i, fc, kind),
            })
            .collect()
    }
}

/// Phase 12a: hvcc's lop~, hip~ and bp~ (their loadbang chains on the shared prefix).
#[allow(clippy::needless_borrow)]
fn bgm_filt_hv<'ctx>(
    f: &BgmFilt<'_, 'ctx>,
    i: usize,
    fc: &f32,
    kind: &FilterKind,
) -> FilterInstance<'ctx> {
    let BgmFilt {
        ir,
        patch,
        lops_order,
        prefix,
        zero,
        one,
        ..
    } = *f;
    let BgmIr {
        module,
        builder,
        st,
        f32t,
        ..
    } = ir;
    let pre = || prefix.expect("composite prefix emitted when a lop~/hip~/bp~ exists");
    // hvcc's `clip 0 1` on a run-time coefficient: fminf(x, 1) then fmaxf(.., 0) as fcmp +
    // select, so a Cortex-M4 (no VMINNM / VMAXNM) needs no libm call. Against a non-NaN bound
    // this gives fminf's / fmaxf's value for every x, a NaN x the bound; only a -0 may come
    // out +0, and no filter output carries that sign.
    let clip01 = |x: FloatValue<'ctx>, min_name: &str, name: &str| {
        let lt = builder
            .build_float_compare(
                inkwell::FloatPredicate::OLT,
                x,
                one,
                &format!("{min_name}_lt"),
            )
            .unwrap();
        let m = builder
            .build_select(lt, x, one, min_name)
            .unwrap()
            .into_float_value();
        let gt = builder
            .build_float_compare(inkwell::FloatPredicate::OGT, m, zero, &format!("{name}_gt"))
            .unwrap();
        builder
            .build_select(gt, m, zero, name)
            .unwrap()
            .into_float_value()
    };
    match kind {
        FilterKind::Lop => {
            let w = pre().2.expect("lop~ prefix emitted when any lop~ exists");
            let kx = builder
                .build_float_mul(f32t.const_float(*fc as f64), w, &format!("lop{}_kx", i))
                .unwrap();
            let k = clip01(kx, &format!("lop{}_kmin", i), &format!("lop{}_k", i));
            let b = builder
                .build_float_sub(k, one, &format!("lop{}_b", i))
                .unwrap();
            let ym_ptr = st.alloc(&builder, f32t.into(), &format!("lop{}_ym", i));
            builder.build_store(ym_ptr, zero).unwrap();
            FilterInstance {
                kind: FilterKind::Lop,
                ym_ptr,
                k: Some(k),
                b,
                x1_ptr: None,
                g: None,
                bq: None,
                vc: None,
                tabw_pts: tabsig::TABW_BUF as u64,
                pts_ptr: None,
            }
        }
        FilterKind::Hip => {
            let (sr_f, sr_nz, _) = pre();
            // hvcc's hip~ loadbang chain (generated C, evidence §1), all f32:
            //   fce = fmaxf(fc, 1.0f)                   cBinop_k MAX 1
            //   wx  = fce * 6.28319f                    cBinop_k MULTIPLY
            //   w   = (sr_f != 0) ? wx / sr_f : 0       cBinop DIVIDE (k = sr)
            //   c0  = 1.0f - w                          msg `1 $1` -> SUBTRACT
            //   c   = fmaxf(fminf(c0, 1.0f), 0.0f)      clip 0 1 (MIN, MAX)
            //   g   = (c + 1.0f) * 0.5f                 t a a right (first)
            //   b   = c * -1.0f                         t a a left -> sig~
            let fce = build_fp_binop_intrinsic(
                &module,
                &builder,
                f32t,
                "llvm.maxnum.f32",
                f32t.const_float(*fc as f64),
                one,
                &format!("hip{}_fce", i),
            );
            let wx = builder
                .build_float_mul(
                    fce,
                    f32t.const_float(HV_LOP_TWO_PI),
                    &format!("hip{}_wx", i),
                )
                .unwrap();
            let wdiv = builder
                .build_float_div(wx, sr_f, &format!("hip{}_wdiv", i))
                .unwrap();
            let w = builder
                .build_select(sr_nz, wdiv, zero, &format!("hip{}_w", i))
                .unwrap()
                .into_float_value();
            let c0 = builder
                .build_float_sub(one, w, &format!("hip{}_c0", i))
                .unwrap();
            let c = clip01(c0, &format!("hip{}_cmin", i), &format!("hip{}_c", i));
            let c1 = builder
                .build_float_add(c, one, &format!("hip{}_c1", i))
                .unwrap();
            let g = builder
                .build_float_mul(c1, f32t.const_float(0.5), &format!("hip{}_g", i))
                .unwrap();
            let b = builder
                .build_float_mul(c, f32t.const_float(-1.0), &format!("hip{}_b", i))
                .unwrap();
            let ym_ptr = st.alloc(&builder, f32t.into(), &format!("hip{}_ym", i));
            builder.build_store(ym_ptr, zero).unwrap();
            let x1_ptr = st.alloc(&builder, f32t.into(), &format!("hip{}_x1", i));
            builder.build_store(x1_ptr, zero).unwrap();
            FilterInstance {
                kind: FilterKind::Hip,
                ym_ptr,
                k: None,
                b,
                x1_ptr: Some(x1_ptr),
                g: Some(g),
                bq: None,
                vc: None,
                tabw_pts: tabsig::TABW_BUF as u64,
                pts_ptr: None,
            }
        }
        FilterKind::Bp => {
            let (sr_f, sr_nz, _) = pre();
            // hvcc's bp~ loadbang chain (bp_coeffs_ir, evidence section 1),
            // then four zeroed f32 cells (sBiquad_k_init), allocated here
            // with every other filter state (centralised).
            let node = patch
                .node(NodeId::from_untyped(lops_order[i].0))
                .expect("bp~ slot node exists (interned by resolve_signal)");
            let (fc_n, q) = bp_args(node).expect("bp~ args validated by resolve_signal");
            debug_assert_eq!(fc_n.to_bits(), fc.to_bits());
            let (b0, a1, a2) = bp_coeffs_ir(&module, &builder, f32t, sr_f, sr_nz, *fc, q, i);
            let cell = |s: &str| {
                let p = st.alloc(&builder, f32t.into(), &format!("bp{}_{}", i, s));
                builder.build_store(p, zero).unwrap();
                p
            };
            let xm1 = cell("xm1");
            let xm2 = cell("xm2");
            let ym1 = cell("ym1");
            let ym2 = cell("ym2");
            FilterInstance {
                kind: FilterKind::Bp,
                ym_ptr: ym1,
                k: None,
                b: a1,
                x1_ptr: None,
                g: None,
                bq: Some(BiquadState {
                    xm1,
                    xm2,
                    ym1,
                    ym2,
                    b0,
                    b1: zero,
                    b2: zero,
                    a1,
                    a2,
                }),
                vc: None,
                tabw_pts: tabsig::TABW_BUF as u64,
                pts_ptr: None,
            }
        }
        _ => unreachable!("bgm_filt_hv: {:?}", kind),
    }
}

/// libpd / pdlang mode: whether filter node `node` has lowered left-inlet methods (its carriers,
/// `resolve::sigmeth_carriers`): its slot then keeps the seen count the kernel compares (eval.rs `sigmeth_apply`).
fn sigmeth_slot(patch: &Patch, node: usize) -> bool {
    patch.compat.rules().signal_inlet_rule() == SignalInletRule::Pd
        && patch
            .node(NodeId::from_untyped(node))
            .and_then(|n| super::eval::sigmeth_shape(&n.name))
            .is_some_and(|(nin, nc)| {
                super::resolve::sigmeth_carriers(patch, NodeId::from_untyped(node), nin, nc)
                    .iter()
                    .any(Option::is_some)
            })
}

/// Whether the control plan writes the filter-method carrier `sig~` `c` (a static cell or a queue cell), so the
/// signal loop seeds its value each sample; a carrier with neither keeps its creation value.
pub(super) fn carrier_driven(srp: &SendRecvPlan, c: usize) -> bool {
    srp.ctl.as_ref().is_some_and(|ctl| {
        ctl.sigs.iter().any(|(n, _)| *n == c)
            || ctl
                .queue
                .as_ref()
                .is_some_and(|q| q.sig_cells.iter().any(|(n, _)| *n == c))
    })
}

/// Whether the `bp~` / `vcf~` filter `node` has a lowered `clear` (its `ClearGen` carrier: `bp~`'s r 2, `vcf~`'s r 0):
/// its slot then has a seen-count word (eval.rs `sigmeth_clear_words`).
fn sigmeth_clear_slot(patch: &Patch, node: usize) -> bool {
    patch.compat.rules().signal_inlet_rule() == SignalInletRule::Pd
        && patch
            .node(NodeId::from_untyped(node))
            .filter(|n| matches!(n.name.as_str(), "bp~" | "vcf~"))
            .and_then(|n| {
                let r = if n.name == "bp~" { 2 } else { 0 };
                super::eval::sigmeth_shape(&n.name).map(|s| (s, r))
            })
            .is_some_and(|((nin, nc), r)| {
                super::resolve::sigmeth_carriers(patch, NodeId::from_untyped(node), nin, nc)
                    .get(r)
                    .is_some_and(Option::is_some)
            })
}

/// Phase 12b: the per-sample-coefficient user filters, biquad~, Pd's rpole~ / cpole~, cpole~ / czero~ /
/// czero_rev~ (both modes) and hvcc's vcf~.
#[allow(clippy::needless_borrow)]
fn bgm_filt_user<'ctx>(
    f: &BgmFilt<'_, 'ctx>,
    i: usize,
    fc: &f32,
    kind: &FilterKind,
) -> FilterInstance<'ctx> {
    let BgmFilt {
        ir,
        patch,
        lops_order,
        zero,
        ..
    } = *f;
    let BgmIr {
        builder,
        st,
        sr,
        f32t,
        i32t,
        ..
    } = ir;
    match kind {
        FilterKind::RPoleSig | FilterKind::RZeroSig | FilterKind::RZeroRevSig => {
            // ONE zeroed f32 cell (`sRPole_init`
            // `ym = 0.0f` / `sDel1_init` `x = 0.0f`), no init constants
            // (the coefficient is a per-sample signal). `b` is unused.
            let nm = match kind {
                FilterKind::RPoleSig => format!("rpole{}_ym", i),
                _ => format!("rzero{}_x1", i),
            };
            // libpd / pdlang mode: a lowered `set` / `clear` keeps its seen count in a second word (eval.rs).
            let ym_ptr = if sigmeth_slot(patch, lops_order[i].0) {
                let p = st.alloc_array(&builder, i32t, &nm, 2);
                builder
                    .build_store(
                        pd_osc_word(&builder, i32t, p, 1, &format!("{}_seen", nm)),
                        zero,
                    )
                    .unwrap();
                p
            } else {
                st.alloc(&builder, f32t.into(), &nm)
            };
            builder.build_store(ym_ptr, zero).unwrap();
            FilterInstance {
                kind: *kind,
                ym_ptr,
                k: None,
                b: zero,
                x1_ptr: None,
                g: None,
                bq: None,
                vc: None,
                tabw_pts: tabsig::TABW_BUF as u64,
                pts_ptr: None,
            }
        }
        FilterKind::BiquadArgs | FilterKind::PdBiquad => {
            // biquad~: sBiquad_k_init with the creation-arg
            // coefficients + the folded loadbang a1/a2 (`biquad_args`):
            // compile-time f32 constants (no sr dependence, no init code),
            // then four zeroed cells, centralised here.
            let node = patch
                .node(NodeId::from_untyped(lops_order[i].0))
                .expect("biquad~ slot node exists (interned by resolve_signal)");
            // In pd modes a missing ff1 is 0, as Pd's
            // sigbiquad_list reads it with atom_getfloatarg; hvcc mode keeps 1.
            let (b0, b1, b2, a1, a2) =
                biquad_args_mode(node, patch.compat.rules().kernels() == Kernels::Pd)
                    .expect("biquad~ args validated by resolve_signal");
            // A PdBiquad slot keeps Pd's own fb1 / fb2 (the negation is exact).
            let (a1, a2) = if *kind == FilterKind::PdBiquad {
                (-a1, -a2)
            } else {
                (a1, a2)
            };
            let k = |v: f32| f32t.const_float(v as f64);
            let cell = |s: &str| {
                let p = st.alloc(&builder, f32t.into(), &format!("biquad{}_{}", i, s));
                builder.build_store(p, zero).unwrap();
                p
            };
            // A lowered `set` / `clear` keeps its seen count in word 1 of the `last` cell (eval.rs).
            let xm1 = if sigmeth_slot(patch, lops_order[i].0) {
                let p = st.alloc_array(&builder, i32t, &format!("biquad{}_xm1", i), 2);
                builder.build_store(p, zero).unwrap();
                builder
                    .build_store(
                        pd_osc_word(&builder, i32t, p, 1, &format!("biquad{}_seen", i)),
                        zero,
                    )
                    .unwrap();
                p
            } else {
                cell("xm1")
            };
            let xm2 = cell("xm2");
            let ym1 = cell("ym1");
            let ym2 = cell("ym2");
            FilterInstance {
                kind: *kind,
                ym_ptr: ym1,
                k: None,
                b: k(a1),
                x1_ptr: None,
                g: None,
                bq: Some(BiquadState {
                    xm1,
                    xm2,
                    ym1,
                    ym2,
                    b0: k(b0),
                    b1: k(b1),
                    b2: k(b2),
                    a1: k(a1),
                    a2: k(a2),
                }),
                vc: None,
                tabw_pts: tabsig::TABW_BUF as u64,
                pts_ptr: None,
            }
        }
        FilterKind::PdRPole => {
            // Pd's rpole~ (sigrpole_new): `x_last = 0` and the block count 0.
            // A lowered `set` / `clear` keeps its seen count in word 2 (eval.rs).
            let meth = sigmeth_slot(patch, lops_order[i].0);
            let words = PD_FILT_WORDS + usize::from(meth);
            let base = st.alloc_array(&builder, i32t, &format!("pdrpole{}_st", i), words);
            builder.build_store(base, zero).unwrap();
            if meth {
                builder
                    .build_store(
                        pd_osc_word(&builder, i32t, base, 2, &format!("pdrpole{}_seen", i)),
                        zero,
                    )
                    .unwrap();
            }
            builder
                .build_store(
                    pd_osc_word(&builder, i32t, base, 1, &format!("pdrpole{}_np", i)),
                    i32t.const_zero(),
                )
                .unwrap();
            FilterInstance {
                kind: FilterKind::PdRPole,
                ym_ptr: base,
                k: None,
                b: zero,
                x1_ptr: None,
                g: None,
                bq: None,
                vc: None,
                tabw_pts: tabsig::TABW_BUF as u64,
                pts_ptr: None,
            }
        }
        FilterKind::PdCPole => {
            // Pd's cpole~ (sigcpole_new): `x_lastre = x_lastim = 0` and the
            // block count 0, one [`PD_CFILT_WORDS`] slot.
            // A lowered `set` / `clear` keeps its seen count in word 3 (eval.rs).
            let meth = sigmeth_slot(patch, lops_order[i].0);
            let words = PD_CFILT_WORDS + usize::from(meth);
            let base = st.alloc_array(&builder, i32t, &format!("pdcpole{}_st", i), words);
            builder.build_store(base, zero).unwrap();
            if meth {
                builder
                    .build_store(
                        pd_osc_word(&builder, i32t, base, 3, &format!("pdcpole{}_seen", i)),
                        zero,
                    )
                    .unwrap();
            }
            // `x1_ptr` is the slot itself (the ctx ABI remaps only allocated slots); eval.rs takes word 1.
            let im = pd_osc_word(&builder, i32t, base, 1, &format!("pdcpole{}_imp", i));
            builder.build_store(im, zero).unwrap();
            builder
                .build_store(
                    pd_osc_word(&builder, i32t, base, 2, &format!("pdcpole{}_np", i)),
                    i32t.const_zero(),
                )
                .unwrap();
            FilterInstance {
                kind: FilterKind::PdCPole,
                ym_ptr: base,
                k: None,
                b: zero,
                x1_ptr: Some(base),
                g: None,
                bq: None,
                vc: None,
                tabw_pts: tabsig::TABW_BUF as u64,
                pts_ptr: None,
            }
        }
        FilterKind::CPole
        | FilterKind::CZero
        | FilterKind::CZeroRev
        | FilterKind::PdCZero
        | FilterKind::PdCZeroRev => {
            // cpole~: `sCPole_init` ymr = ymi = 0.0f; czero~ / czero_rev~:
            // two `sDel1_init` x = 0.0f (of a, then of b). No constants.
            // Pd's czero~ / czero_rev~ (`x_lastre = x_lastim = 0`) use the same two cells.
            let (n0, n1) = match kind {
                FilterKind::CPole => ("ymr", "ymi"),
                _ => ("xa", "xb"),
            };
            let p = match kind {
                FilterKind::CPole => "cpole",
                FilterKind::CZero => "czero",
                FilterKind::PdCZero => "pdczero",
                FilterKind::PdCZeroRev => "pdczrev",
                _ => "czrev",
            };
            let c0 = st.alloc(&builder, f32t.into(), &format!("{}{}_{}", p, i, n0));
            builder.build_store(c0, zero).unwrap();
            // libpd / pdlang mode: a lowered `set` / `clear` keeps its seen count in word 1 of the second cell.
            let c1 = if sigmeth_slot(patch, lops_order[i].0) {
                let c = st.alloc_array(&builder, i32t, &format!("{}{}_{}", p, i, n1), 2);
                builder
                    .build_store(
                        pd_osc_word(&builder, i32t, c, 1, &format!("{}{}_seen", p, i)),
                        zero,
                    )
                    .unwrap();
                c
            } else {
                st.alloc(&builder, f32t.into(), &format!("{}{}_{}", p, i, n1))
            };
            builder.build_store(c1, zero).unwrap();
            FilterInstance {
                kind: *kind,
                ym_ptr: c0,
                k: None,
                b: zero,
                x1_ptr: Some(c1),
                g: None,
                bq: None,
                vc: None,
                tabw_pts: tabsig::TABW_BUF as u64,
                pts_ptr: None,
            }
        }
        FilterKind::Vcf => {
            // vcf~. Its own sr prefix (no other filter's
            // IR moves): kw = (sr_f != 0) ? 6.28319f / sr_f : 0 (the loadbang `/` of msg `6.28319 $1`
            // <- samplerate~, cBinop DIVIDE); the q chain's three values are compile-time
            // constants (`control::vcf_q_values`); then `sCPole_init` ymr = ymi = 0.0f.
            let sr_f = builder
                .build_float_trunc(sr, f32t, &format!("vcf{}_srf", i))
                .unwrap();
            let wdiv = builder
                .build_float_div(
                    f32t.const_float(arg_f32(HV_LOP_TWO_PI) as f64),
                    sr_f,
                    &format!("vcf{}_wdiv", i),
                )
                .unwrap();
            let nz = builder
                .build_float_compare(
                    inkwell::FloatPredicate::UNE,
                    sr_f,
                    zero,
                    &format!("vcf{}_srnz", i),
                )
                .unwrap();
            let kw = builder
                .build_select(nz, wdiv, zero, &format!("vcf{}_kw", i))
                .unwrap()
                .into_float_value();
            let qv = pdlang_control::control::vcf_q_values(*fc);
            let c0 = st.alloc(&builder, f32t.into(), &format!("vcf{}_ymr", i));
            builder.build_store(c0, zero).unwrap();
            let c1 = st.alloc(&builder, f32t.into(), &format!("vcf{}_ymi", i));
            builder.build_store(c1, zero).unwrap();
            FilterInstance {
                kind: FilterKind::Vcf,
                ym_ptr: c0,
                k: Some(kw),
                b: zero,
                x1_ptr: Some(c1),
                g: None,
                bq: None,
                vc: Some([
                    f32t.const_float(qv[0] as f64),
                    f32t.const_float(qv[1] as f64),
                    f32t.const_float(qv[2] as f64),
                ]),
                tabw_pts: tabsig::TABW_BUF as u64,
                pts_ptr: None,
            }
        }
        _ => unreachable!("bgm_filt_user: {:?}", kind),
    }
}

/// Phase 12c: Pd's lop~ / hip~, bp~ and vcf~, and samphold~.
#[allow(clippy::needless_borrow)]
fn bgm_filt_pd<'ctx>(
    f: &BgmFilt<'_, 'ctx>,
    i: usize,
    fc: &f32,
    kind: &FilterKind,
) -> FilterInstance<'ctx> {
    let BgmFilt {
        ir,
        patch,
        srp,
        lops_order,
        zero,
        one,
        ..
    } = *f;
    let BgmIr {
        builder,
        st,
        sr,
        f32t,
        i32t,
        ..
    } = ir;
    // A filter in a reblocked canvas with an overlap `O` and an up-sampling `U` takes its coefficient from the canvas's
    // rate, `O U` times the patch's (`unit::region::rate_factor`), as Pd's `siglop_dsp` / `sighip_dsp` / `sigbp_dsp` /
    // `slop_tilde_dsp` / `sigvcf_dsp` read the canvas's `s_sr`; every per-sample and queue-driven coefficient reads the
    // slot's `k`, made from this rate. `O U` is a power of two, so `sr * O U` is exact.
    let o = super::unit::region::rate_factor(patch, NodeId::from_untyped(lops_order[i].0));
    let sr = if o > 1 && *kind != FilterKind::Samphold {
        builder
            .build_float_mul(
                sr,
                sr.get_type().const_float(o as f64),
                &format!("filt{}_canvas_sr", i),
            )
            .unwrap()
    } else {
        sr
    };
    match kind {
        FilterKind::PdLop | FilterKind::PdHip => {
            // Pd's lop~ / hip~ (d_filter.c): `last = 0` and the block count 0. A
            // constant cutoff's coefficients are computed here once from the runtime sr (lop~: siglop_dsp's
            // x_conversion, then siglop_perf_scalar's coef; hip~: sighip_ft1 and sighip_perform's normal);
            // a queue-driven cutoff keeps only what the per-sample kernel needs (lop~: x_conversion;
            // hip~: x_sr).
            let lop = *kind == FilterKind::PdLop;
            let p = if lop { "pdlop" } else { "pdhip" };
            // A lowered `clear` keeps its seen count in word 2 (eval.rs `sigmeth_clear`).
            let meth = sigmeth_slot(patch, lops_order[i].0);
            let words = PD_FILT_WORDS + usize::from(meth);
            let base = st.alloc_array(&builder, i32t, &format!("{}{}_st", p, i), words);
            builder.build_store(base, zero).unwrap();
            if meth {
                builder
                    .build_store(
                        pd_osc_word(&builder, i32t, base, 2, &format!("{}{}_seen", p, i)),
                        zero,
                    )
                    .unwrap();
            }
            builder
                .build_store(
                    pd_osc_word(&builder, i32t, base, 1, &format!("{}{}_np", p, i)),
                    i32t.const_zero(),
                )
                .unwrap();
            // A hip~ whose cutoff a lowered `ft1` carrier holds (`desugar::SigMethRole::HipFc`, carrier 0) computes its
            // coef per sample from it, as a queue-driven one does from its cell. A carrier no message can reach (its
            // sources never fire, so the control plan gives it no cell) holds the creation cutoff for good: the
            // slot keeps the constant coefficients.
            let fc_carrier = !lop
                && sigmeth_slot(patch, lops_order[i].0)
                && super::resolve::sigmeth_carriers(
                    patch,
                    NodeId::from_untyped(lops_order[i].0),
                    2,
                    2,
                )[0]
                .is_some_and(|c| carrier_driven(srp, c.untyped()));
            let queued = q_lop_driven(&srp, lops_order[i].0) || fc_carrier;
            let hz = f32t.const_float(*fc as f64);
            let (k, g) = if lop {
                let conv = pd_lop_conv(&builder, f32t, sr, &format!("pdlop{}_conv", i));
                if queued {
                    (conv, None)
                } else {
                    let c = pd_lop_coef(&builder, f32t, hz, conv, &format!("pdlop{}_coef", i));
                    let fb = builder
                        .build_float_sub(one, c, &format!("pdlop{}_fb", i))
                        .unwrap();
                    (c, Some(fb))
                }
            } else {
                let srf = builder
                    .build_float_trunc(sr, f32t, &format!("pdhip{}_srf", i))
                    .unwrap();
                if queued {
                    (srf, None)
                } else {
                    let c = pd_hip_coef(&builder, f32t, hz, srf, &format!("pdhip{}_coef", i));
                    let nm = pd_hip_normal(&builder, f32t, c, &format!("pdhip{}_normal", i));
                    (c, Some(nm))
                }
            };
            FilterInstance {
                kind: *kind,
                ym_ptr: base,
                k: Some(k),
                b: zero,
                x1_ptr: None,
                g,
                bq: None,
                vc: None,
                tabw_pts: tabsig::TABW_BUF as u64,
                pts_ptr: None,
            }
        }
        FilterKind::PdBp => {
            // Pd's bp~ (sigbp_new, sigbp_dsp): `c_x1 = c_x2 = 0`, the block count 0, and sigbp_docoef's
            // coefficients from the creation fc / q (Pd's defaults: bp_args_mode) at the DSP rate. A queue-driven
            // bp~ recomputes them from its fc cell (abi.rs) with `k` = x_sr.
            let node = patch
                .node(NodeId::from_untyped(lops_order[i].0))
                .expect("bp~ slot node exists (interned by resolve_signal)");
            let (_, q) = bp_args_mode(node, true).expect("bp~ args validated by resolve_signal");
            let sr_f = builder
                .build_float_trunc(sr, f32t, &format!("pdbp{}_srf", i))
                .unwrap();
            let (gain, coef1, coef2) = pd_bp_coefs_ir(
                &builder,
                f32t,
                f32t.const_float(*fc as f64),
                q,
                sr_f,
                &format!("pdbp{}", i),
            );
            let last = st.alloc(&builder, f32t.into(), &format!("pdbp{}_last", i));
            builder.build_store(last, zero).unwrap();
            let prev = st.alloc(&builder, f32t.into(), &format!("pdbp{}_prev", i));
            builder.build_store(prev, zero).unwrap();
            let count = st.alloc(&builder, i32t.into(), &format!("pdbp{}_np", i));
            builder.build_store(count, i32t.const_zero()).unwrap();
            // A lowered `clear` keeps its seen count in a cell of its own (`ym2`; eval.rs), else `ym2` is the count.
            let seen = if sigmeth_clear_slot(patch, lops_order[i].0) {
                let s = st.alloc(&builder, f32t.into(), &format!("pdbp{}_seen", i));
                builder.build_store(s, zero).unwrap();
                s
            } else {
                count
            };
            FilterInstance {
                kind: FilterKind::PdBp,
                ym_ptr: last,
                k: Some(sr_f),
                b: coef1,
                x1_ptr: None,
                g: None,
                bq: Some(BiquadState {
                    xm1: last,
                    xm2: prev,
                    ym1: count,
                    ym2: seen,
                    b0: gain,
                    b1: zero,
                    b2: zero,
                    a1: coef1,
                    a2: coef2,
                }),
                vc: None,
                tabw_pts: tabsig::TABW_BUF as u64,
                pts_ptr: None,
            }
        }
        FilterKind::PdVcf => {
            // Pd's vcf~ (d_osc.c:308-343): `c_isr = 6.28318f / s_sr` at dsp time,
            // `c_re = c_im = 0` at creation, `c_q` = the creation q unclamped; the block count starts at 0.
            let sr_f = builder
                .build_float_trunc(sr, f32t, &format!("pdvcf{}_srf", i))
                .unwrap();
            let isr = builder
                .build_float_div(
                    f32t.const_float(PD_VCF_TWOPI as f64),
                    sr_f,
                    &format!("pdvcf{}_isr", i),
                )
                .unwrap();
            // A lowered `clear` keeps its seen count in one more word, word `PD_VCF_WORDS` (eval.rs).
            let clear = sigmeth_clear_slot(patch, lops_order[i].0);
            let words = PD_VCF_WORDS + usize::from(clear);
            let base = st.alloc_array(&builder, i32t, &format!("pdvcf{}_st", i), words);
            builder.build_store(base, zero).unwrap();
            if clear {
                builder
                    .build_store(
                        pd_osc_word(
                            &builder,
                            i32t,
                            base,
                            PD_VCF_WORDS as u64,
                            &format!("pdvcf{}_seen", i),
                        ),
                        zero,
                    )
                    .unwrap();
            }
            builder
                .build_store(
                    pd_osc_word(&builder, i32t, base, 1, &format!("pdvcf{}_imp", i)),
                    zero,
                )
                .unwrap();
            builder
                .build_store(
                    pd_osc_word(&builder, i32t, base, 2, &format!("pdvcf{}_np", i)),
                    i32t.const_zero(),
                )
                .unwrap();
            // The q cache (kernels::pd_vcf_qcoefs) starts as q = +0's
            // (bits 0, qinv 0, ampcorrect (float)(2. - 2. / 2.) = 1): consistent, so any other q
            // recomputes on its first sample.
            builder
                .build_store(
                    pd_osc_word(&builder, i32t, base, 3, &format!("pdvcf{}_qbp", i)),
                    i32t.const_zero(),
                )
                .unwrap();
            builder
                .build_store(
                    pd_osc_word(&builder, i32t, base, 4, &format!("pdvcf{}_qip", i)),
                    zero,
                )
                .unwrap();
            builder
                .build_store(
                    pd_osc_word(&builder, i32t, base, 5, &format!("pdvcf{}_amp_p", i)),
                    f32t.const_float(1.0),
                )
                .unwrap();
            FilterInstance {
                kind: FilterKind::PdVcf,
                ym_ptr: base,
                k: Some(isr),
                b: zero,
                x1_ptr: Some(base),
                g: None,
                bq: None,
                vc: Some([f32t.const_float(*fc as f64), zero, zero]),
                tabw_pts: tabsig::TABW_BUF as u64,
                pts_ptr: None,
            }
        }
        FilterKind::PdSlop | FilterKind::PdLopSig => {
            // Pd's slop~ (slop_tilde_new / slop_tilde_dsp, d_filter.c) and a lop~ with a signal cutoff (siglop_new /
            // siglop_dsp): `last = 0` and the block count 0; `x_coef` / `x_conversion = (2 * 3.14159) / s_sr` is
            // taken once from the runtime rate.
            let p = if *kind == FilterKind::PdSlop {
                "pdslop"
            } else {
                "pdlopsig"
            };
            let coef = pd_lop_conv(&builder, f32t, sr, &format!("{}{}_coef", p, i));
            // A lowered `set` keeps its seen count in word 2 (eval.rs).
            let meth = sigmeth_slot(patch, lops_order[i].0);
            let words = PD_FILT_WORDS + usize::from(meth);
            let base = st.alloc_array(&builder, i32t, &format!("{}{}_st", p, i), words);
            builder.build_store(base, zero).unwrap();
            if meth {
                builder
                    .build_store(
                        pd_osc_word(&builder, i32t, base, 2, &format!("{}{}_seen", p, i)),
                        zero,
                    )
                    .unwrap();
            }
            builder
                .build_store(
                    pd_osc_word(&builder, i32t, base, 1, &format!("{}{}_np", p, i)),
                    i32t.const_zero(),
                )
                .unwrap();
            FilterInstance {
                kind: *kind,
                ym_ptr: base,
                k: Some(coef),
                b: zero,
                x1_ptr: Some(base),
                g: None,
                bq: None,
                vc: None,
                tabw_pts: tabsig::TABW_BUF as u64,
                pts_ptr: None,
            }
        }
        FilterKind::Samphold => {
            // samphold~: `sDel1_init` x = 0.0f (the control's
            // delay) then `sSamphold_init` s = 0.0f. No constants.
            // libpd / pdlang mode: a lowered `reset` / `set` keeps its seen count in word 1 of each cell (eval.rs).
            let meth = sigmeth_slot(patch, lops_order[i].0);
            let cell = |nm: String| {
                if meth {
                    let c = st.alloc_array(&builder, i32t, &nm, 2);
                    builder
                        .build_store(
                            pd_osc_word(&builder, i32t, c, 1, &format!("{}_seen", nm)),
                            zero,
                        )
                        .unwrap();
                    c
                } else {
                    st.alloc(&builder, f32t.into(), &nm)
                }
            };
            let c0 = cell(format!("samphold{}_x1", i));
            builder.build_store(c0, zero).unwrap();
            let c1 = cell(format!("samphold{}_s", i));
            builder.build_store(c1, zero).unwrap();
            FilterInstance {
                kind: FilterKind::Samphold,
                ym_ptr: c0,
                k: None,
                b: zero,
                x1_ptr: Some(c1),
                g: None,
                bq: None,
                vc: None,
                tabw_pts: tabsig::TABW_BUF as u64,
                pts_ptr: None,
            }
        }
        _ => unreachable!("bgm_filt_pd: {:?}", kind),
    }
}

/// Phase 12d: Pd's fexpr~, tabosc4~, tabplay~ and the tabwrite~ table slots.
#[allow(clippy::needless_borrow)]
fn bgm_filt_tab<'ctx>(
    f: &BgmFilt<'_, 'ctx>,
    i: usize,
    _fc: &f32,
    kind: &FilterKind,
) -> FilterInstance<'ctx> {
    let BgmFilt {
        ir,
        patch,
        lops_order,
        tab_ws,
        zero,
        ..
    } = *f;
    let BgmIr {
        module,
        builder,
        st,
        sr,
        f32t,
        i32t,
        ..
    } = ir;
    match kind {
        FilterKind::PdFexpr => {
            // Pd's fexpr~ (`expr_dsp` callocs the previous-block buffers): the ring
            // position and the rings, zeroed; then the block position when the box has one
            // (`FexprBox::x1_zero`).
            let node = patch
                .node(NodeId::from_untyped(lops_order[i].0))
                .expect("fexpr~ slot node exists (interned by resolve_pd_fexpr)");
            let fb = sigexpr::pd_fexpr_box(node).expect("fexpr~ box checked by resolve");
            // With a lowered method, one more word: the `clear` count last applied (`sigexpr::FxMeth`).
            let w = sigexpr::pd_fexpr_slot_words(patch, node.index, &fb);
            let base = st.alloc_array(&builder, i32t, &format!("pdfexpr{}_st", i), w);
            builder
                .build_memset(
                    base,
                    4,
                    module.get_context().i8_type().const_zero(),
                    i32t.const_int(w as u64 * CTX_SLOT_BYTES, false),
                )
                .unwrap();
            FilterInstance {
                kind: FilterKind::PdFexpr,
                ym_ptr: base,
                k: None,
                b: zero,
                x1_ptr: None,
                g: None,
                bq: None,
                vc: None,
                tabw_pts: tabsig::TABW_BUF as u64,
                pts_ptr: None,
            }
        }
        FilterKind::PdTabOsc => {
            // Pd's tabosc4~ (eval/tabsig.rs TABOSC_*): `x_phase` 0 (pd_new zeroes the
            // object), tick index 0, then `x_conv = 1.0f / sr` (tabosc4_tilde_dsp's divss).
            let base = st.alloc_array(
                &builder,
                i32t,
                &format!("pdtabosc{}_st", i),
                tabsig::TABOSC_WORDS,
            );
            builder
                .build_memset(
                    base,
                    4,
                    module.get_context().i8_type().const_zero(),
                    i32t.const_int(tabsig::TABOSC_WORDS as u64 * CTX_SLOT_BYTES, false),
                )
                .unwrap();
            let sr_f = builder
                .build_float_trunc(sr, f32t, &format!("pdtabosc{}_srf", i))
                .unwrap();
            let conv = builder
                .build_float_div(f32t.const_float(1.0), sr_f, &format!("pdtabosc{}_conv", i))
                .unwrap();
            let cp = tabsig::tabw_word(
                &builder,
                i32t,
                base,
                i32t.const_int(tabsig::TABOSC_CONV as u64, false),
                &format!("pdtabosc{}_convp", i),
            );
            builder.build_store(cp, conv).unwrap();
            FilterInstance {
                kind: FilterKind::PdTabOsc,
                ym_ptr: base,
                k: None,
                b: zero,
                x1_ptr: None,
                g: None,
                bq: None,
                vc: None,
                tabw_pts: tabsig::TABW_BUF as u64,
                pts_ptr: None,
            }
        }
        FilterKind::PdTabPlay => {
            // Pd's tabplay~ (eval/tabsig.rs TABPLAY_*): `tabplay_tilde_new` sets the
            // phase 0x7fffffff (not playing) and the limit 0.
            let base = st.alloc_array(
                &builder,
                i32t,
                &format!("pdtabplay{}_st", i),
                tabsig::TABPLAY_WORDS,
            );
            let wp = |k: usize, nm: &str| {
                tabsig::tabw_word(&builder, i32t, base, i32t.const_int(k as u64, false), nm)
            };
            builder
                .build_store(
                    wp(tabsig::TABPLAY_PH, &format!("pdtabplay{}_ph0", i)),
                    i32t.const_int(tabsig::TABPLAY_STOPPED as u64, false),
                )
                .unwrap();
            builder
                .build_store(
                    wp(tabsig::TABPLAY_LIM, &format!("pdtabplay{}_lim0", i)),
                    i32t.const_zero(),
                )
                .unwrap();
            FilterInstance {
                kind: FilterKind::PdTabPlay,
                ym_ptr: base,
                k: None,
                b: zero,
                x1_ptr: None,
                g: None,
                bq: None,
                vc: None,
                tabw_pts: tabsig::TABW_BUF as u64,
                pts_ptr: None,
            }
        }
        FilterKind::PdTab => {
            // The written table's slot (eval/tabsig.rs TABW_*): zeroed (no staged
            // write is pending at tick 0, index 0), then the phase Pd's tabwrite~ starts with (MAX_PHASE:
            // not recording), the staged indices -1 and the table's points as Pd loads them. Render ABI: an
            // internal global (up to MAX_TABLE_LEN points), re-initialised at every call; ctx ABI: a slot.
            // A writer `set`-re-targets among candidate tables, each its own slot; the slot's
            // discriminator (lops_order[i].1) is 0 for the writer's own table or `k + 1` for its candidate `k`, so
            // this slot's data and length come from the writer's own table or its `alts[k]`.
            let tw = tab_ws
                .iter()
                .find(|t| t.node == NodeId::from_untyped(lops_order[i].0))
                .expect("a PdTab slot has its tabwrite~ (resolved above)");
            let disc = lops_order[i].1;
            let cdata: &[f32] = if disc == 0.0 {
                &tw.data
            } else {
                &tw.alts[disc as usize - 1].data
            };
            let w = tabsig::TABW_BUF + cdata.len();
            // Ctx ABI: a table of 256 points or more has its points in their own ctx block (`pts`), the
            // header staying a hot slot (`StateAlloc::alloc_tabw`); else header and points are one slot.
            let (base, pts) = match st.ctxp {
                None => {
                    let aty = i32t.array_type(w as u32);
                    let g = module.add_global(aty, None, &format!("pdlang_tabw{}_st", i));
                    g.set_linkage(Linkage::Internal);
                    g.set_initializer(&aty.const_zero());
                    g.set_alignment(16);
                    (g.as_pointer_value(), None)
                }
                Some(c) => st.alloc_tabw(&builder, c, &format!("pdtabw{}_st", i), cdata.len()),
            };
            let zero_words = |p: PointerValue<'ctx>, words: usize| {
                builder
                    .build_memset(
                        p,
                        4,
                        module.get_context().i8_type().const_zero(),
                        i32t.const_int(words as u64 * CTX_SLOT_BYTES, false),
                    )
                    .unwrap();
            };
            match pts {
                None => zero_words(base, w),
                Some(p) => {
                    zero_words(base, tabsig::TABW_BUF);
                    zero_words(p, cdata.len());
                }
            }
            let wp = |k: usize, nm: &str| {
                tabsig::tabw_word(&builder, i32t, base, i32t.const_int(k as u64, false), nm)
            };
            builder
                .build_store(
                    wp(tabsig::TABW_PH, "pdtabw_ph0"),
                    f32t.const_float(tabsig::TABW_STOPPED as f64),
                )
                .unwrap();
            builder
                .build_memset(
                    wp(tabsig::TABW_IDX, "pdtabw_idx0"),
                    4,
                    module.get_context().i8_type().const_all_ones(),
                    i32t.const_int(64 * CTX_SLOT_BYTES, false),
                )
                .unwrap();
            if cdata.iter().any(|v| v.to_bits() != 0) {
                let cname = if disc == 0.0 {
                    match patch.node(tw.node).and_then(|n| n.args.first()) {
                        Some(pdparse::Arg::Sym(s)) => s.clone(),
                        _ => String::new(),
                    }
                } else {
                    tw.alts[disc as usize - 1].name.clone()
                };
                let ts = TabSig {
                    interp: false,
                    name: cname,
                    data: std::rc::Rc::from(cdata),
                    slot: None,
                    alts: Vec::new(),
                };
                let g = tabsig::table_global(&module, f32t, &ts);
                builder
                    .build_memcpy(
                        pts.unwrap_or_else(|| wp(tabsig::TABW_BUF, "pdtabw_buf0")),
                        4,
                        g,
                        4,
                        i32t.const_int(cdata.len() as u64 * CTX_SLOT_BYTES, false),
                    )
                    .unwrap();
            }
            FilterInstance {
                kind: FilterKind::PdTab,
                ym_ptr: base,
                k: None,
                b: zero,
                x1_ptr: None,
                g: None,
                bq: None,
                vc: None,
                tabw_pts: tabsig::TABW_BUF as u64,
                pts_ptr: None,
            }
        }
        _ => unreachable!("bgm_filt_tab: {:?}", kind),
    }
}

/// Phase 13: each reached noise~'s state slot (and the pd noise~ metadata), then one slot per delayed s~ / r~ var.
#[allow(clippy::needless_borrow, clippy::type_complexity)]
fn bgm_state_slots<'ctx>(
    ir: BgmIr<'_, 'ctx>,
    pd_noise: bool,
    noise_inits: &[i32],
    noise_meth: &[bool],
    var_sends: &[usize],
) -> Result<(Vec<PointerValue<'ctx>>, Vec<PointerValue<'ctx>>), Diag> {
    let BgmIr {
        ctx,
        module,
        builder,
        st,
        f32t,
        i32t,
        ..
    } = ir;

    // --- noise~ state: one i32 slot per noise~, allocated here
    // with the other state slots (centralised), initialised to the
    // folded loadbang `random` value. Emitted ONLY when the patch has a noise~, so
    // every noise-free module is byte-identical to before.
    let noises: Vec<PointerValue> = noise_inits
        .iter()
        .enumerate()
        .map(|(i, init)| {
            // A lowered `seed` keeps its seen count in word 1 (eval.rs `sigmeth_seed`).
            let p = if noise_meth.get(i).copied().unwrap_or(false) {
                let p = st.alloc_array(&builder, i32t, &format!("noise{}_x", i), 2);
                builder
                    .build_store(
                        pd_osc_word(&builder, i32t, p, 1, &format!("noise{}_seen", i)),
                        i32t.const_zero(),
                    )
                    .unwrap();
                p
            } else {
                st.alloc(&builder, i32t.into(), &format!("noise{}_x", i))
            };
            builder
                .build_store(p, i32t.const_int(*init as u32 as u64, false))
                .unwrap();
            p
        })
        .collect();
    // Tell eval.rs's `noise~` arm to lower Pd's generator. Named metadata
    // carries no code; it is added only in a pd-mode module with a noise~ slot.
    if pd_noise && !noises.is_empty() {
        let md = ctx.metadata_node(&[ctx.metadata_string("pd").into()]);
        module
            .add_global_metadata(PD_NOISE_MD, &md)
            .map_err(|e| format!("pd noise~ metadata: {e}"))?;
    }

    // One f32 slot per delayed s~/r~ var, zero-initialised like
    // hvcc's `sVarf_init(.., 0.0f, 0.0f, false)`; allocated here with the other
    // per-object state (centralised). Empty for every patch without a
    // delayed r~.
    let var_ptrs: Vec<PointerValue> = (0..var_sends.len())
        .map(|i| {
            let p = st.alloc(&builder, f32t.into(), &format!("srvar{}", i));
            builder.build_store(p, f32t.const_float(0.0)).unwrap();
            p
        })
        .collect();
    Ok((noises, var_ptrs))
}

/// Phase 14: the delay runtime and, in the pd modes, one zeroed 64-word ring per previous-block writer.
#[allow(clippy::needless_borrow)]
fn bgm_blk_rings<'ctx>(
    ir: BgmIr<'_, 'ctx>,
    blk_sends: &[usize],
    tabrecv: bool,
    seeds: &[(usize, Vec<f32>)],
) -> DelayRt<'ctx> {
    let BgmIr {
        ctx,
        module,
        builder,
        st,
        f32t,
        i32t,
        ..
    } = ir;

    // --- delay lines (docs/DESIGN-delay.md §1, §4) -------
    // Emitted ONLY when a delread~ is reached, so every other module is
    // byte-identical. hvcc's loadbang chain, in float32 exactly as it runs:
    //   srf  = (float) sr                        cSystem "samplerate"
    //   sr1k = srf / 1000.0f                     cBinop_k DIVIDE (k != 0)
    //   delwrite~:  n = sr1k * wms; size = (int) ceilf(n)     `resize $1`
    //   delread~:   D = fmaxf(sr1k * rms, 1.0f)  `max @HV_N_SIMD` (HV_N_SIMD = 1)
    //               h = (u32) |0 - D| = trunc(D); r0 = size - h   __tabread~f float
    // plus two guards that are the identity for every sr <= max_sr (capacity is
    // monotone in sr): size is clamped to [1, cap] and h to [1, size], so an
    // `sr > max_sr` (or a non-finite / non-positive sr) can never index outside
    // the buffer (docs/STATE-ABI.md). Heads: w = 0 per table, r = r0 per reader;
    // the buffer (cap + 1 words: hvcc's `size + HV_N_SIMD` mirror slot, never
    // read by a fixed-delay read) is zeroed. Render ABI: the buffer is an
    // internal zero-initialised global (NOT a stack array: up to cap*4 bytes),
    // re-zeroed at every call; ctx ABI: a ctx slot of cap + 1 words.
    let mut del_rt = DelayRt::default();
    // Pd modes: one zeroed 64-word ring per previous-block writer (as a delay buffer: an
    // internal global in the render ABI, a ctx slot in the ctx ABI) and their shared tick. None without one.
    // A patch with a `tabreceive~` keeps the tick too (the sample's index in Pd's 64-sample tick, which a host
    // message that splits a tick does not move); it holds a ring only for a `tabsend~` some `tabreceive~` runs before,
    // seeded with its table's first points (`seeds`).
    if !blk_sends.is_empty() || tabrecv {
        for i in 0..blk_sends.len() {
            let buf = match st.ctxp {
                None => {
                    let aty = f32t.array_type(64);
                    let g = module.add_global(aty, None, &format!("pdlang_srblk{}_buf", i));
                    g.set_linkage(Linkage::Internal);
                    g.set_initializer(&aty.const_zero());
                    g.set_alignment(16);
                    g.as_pointer_value()
                }
                Some(c) => st.alloc_words(&builder, c, f32t.into(), &format!("srblk{}_buf", i), 64),
            };
            builder
                .build_memset(
                    buf,
                    4,
                    ctx.i8_type().const_zero(),
                    i32t.const_int(64 * CTX_SLOT_BYTES, false),
                )
                .unwrap();
            // A `tabsend~`'s ring holds the table's first points until the sender's first store: a `tabreceive~` that
            // runs before it reads them (Pd's table as loaded).
            if let Some((_, pts)) = seeds.iter().find(|(s, _)| *s == i) {
                let vals: Vec<_> = pts.iter().map(|v| f32t.const_float(*v as f64)).collect();
                let arr = f32t.const_array(&vals);
                let g =
                    module.add_global(arr.get_type(), None, &format!("pdlang_tabsend{}_seed", i));
                g.set_linkage(Linkage::Internal);
                g.set_constant(true);
                g.set_initializer(&arr);
                g.set_alignment(4);
                builder
                    .build_memcpy(
                        buf,
                        4,
                        g.as_pointer_value(),
                        4,
                        i32t.const_int(64 * CTX_SLOT_BYTES, false),
                    )
                    .unwrap();
            }
            del_rt.blk_bufs.push(buf);
        }
        let tick = st.alloc(&builder, i32t.into(), "srblk_tick");
        builder.build_store(tick, i32t.const_zero()).unwrap();
        del_rt.blk_tick = Some(tick);
    }
    del_rt
}

/// Phase 14a: each used delay table's size, each fixed reader's head, the heads' and buffers' slots, then the
/// vd~ constants ([`bgm_vd_tables`]).
#[allow(clippy::needless_borrow)]
fn bgm_delay_lines<'ctx>(
    ir: BgmIr<'_, 'ctx>,
    dp: &DelayPlan,
    del: BgmDel,
    del_rt: &mut DelayRt<'ctx>,
) {
    let BgmIr {
        ctx,
        module,
        builder,
        st,
        sr,
        f32t,
        i32t,
        ..
    } = ir;
    let BgmDel {
        del_tables,
        del_inputs,
        del_caps,
        del_used,
        vd_used,
    } = del;
    if !del_tables.is_empty() {
        let srf = builder.build_float_trunc(sr, f32t, "del_srf").unwrap();
        let sr1k = builder
            .build_float_div(srf, f32t.const_float(1000.0), "del_sr1k")
            .unwrap();
        let one = f32t.const_float(1.0);
        let mut sizes: Vec<(IntValue, FloatValue)> = Vec::new();
        for (ti, t) in del_tables.iter().enumerate() {
            let tb = &dp.tables[*t];
            if let Some(n) = tb.bare {
                // Bare vd~ table: `hTable_init(n)`, size n (HV_N_SIMD = 1).
                sizes.push((i32t.const_int(n as u64, false), f32t.const_float(n as f64)));
                continue;
            }
            if tb.pd {
                // Pd's delwrite~ length (delay.rs `pd_size_ir`).
                sizes.push(pd_size_ir(
                    &builder,
                    f32t,
                    i32t,
                    srf,
                    tb.wms,
                    del_caps[ti],
                    tb.bs,
                    ti,
                ));
                continue;
            }
            let n = builder
                .build_float_mul(
                    sr1k,
                    f32t.const_float(tb.wms as f64),
                    &format!("del{}_n", ti),
                )
                .unwrap();
            let c = unary_f32(&module, &builder, f32t, "llvm.ceil.f32", n);
            let ge1 = builder
                .build_float_compare(
                    inkwell::FloatPredicate::OGE,
                    c,
                    one,
                    &format!("del{}_ge1", ti),
                )
                .unwrap();
            let c1 = builder
                .build_select(ge1, c, one, &format!("del{}_c1", ti))
                .unwrap()
                .into_float_value();
            let capf = f32t.const_float(del_caps[ti] as f64);
            let lecap = builder
                .build_float_compare(
                    inkwell::FloatPredicate::OLE,
                    c1,
                    capf,
                    &format!("del{}_lecap", ti),
                )
                .unwrap();
            let c2 = builder
                .build_select(lecap, c1, capf, &format!("del{}_sizef", ti))
                .unwrap()
                .into_float_value();
            let size = builder
                .build_float_to_unsigned_int(c2, i32t, &format!("del{}_size", ti))
                .unwrap();
            sizes.push((size, c2));
        }
        let mut r0s: Vec<IntValue> = Vec::new();
        for (k, ri) in del_used.iter().enumerate() {
            let rd = &dp.readers[*ri];
            let ti = del_tables
                .iter()
                .position(|t| *t == rd.table)
                .expect("table used");
            let (size, sizef) = sizes[ti];
            if let Some(p) = rd.pd {
                // Pd's delay rule (delay.rs `pd_head_ir`).
                r0s.push(pd_head_ir(&module, &builder, f32t, i32t, srf, p, size, k));
                continue;
            }
            let d0 = builder
                .build_float_mul(
                    sr1k,
                    f32t.const_float(rd.rms as f64),
                    &format!("delr{}_d0", k),
                )
                .unwrap();
            let d = build_libm_fminmax(&builder, true, d0, one, &format!("delr{}_d", k));
            let le = builder
                .build_float_compare(
                    inkwell::FloatPredicate::OLE,
                    d,
                    sizef,
                    &format!("delr{}_le", k),
                )
                .unwrap();
            let dc = builder
                .build_select(le, d, sizef, &format!("delr{}_dc", k))
                .unwrap()
                .into_float_value();
            let h = builder
                .build_float_to_unsigned_int(dc, i32t, &format!("delr{}_h", k))
                .unwrap();
            r0s.push(
                builder
                    .build_int_sub(size, h, &format!("delr{}_r0", k))
                    .unwrap(),
            );
        }
        // Heads (state cells, centralised in the one allocator).
        let w_ptrs: Vec<PointerValue> = (0..del_tables.len())
            .map(|ti| {
                let p = st.alloc(&builder, i32t.into(), &format!("del{}_w", ti));
                builder.build_store(p, i32t.const_zero()).unwrap();
                p
            })
            .collect();
        for (k, ri) in del_used.iter().enumerate() {
            let rd = &dp.readers[*ri];
            let ti = del_tables
                .iter()
                .position(|t| *t == rd.table)
                .expect("table used");
            let p = st.alloc(&builder, i32t.into(), &format!("delr{}_r", k));
            builder.build_store(p, r0s[k]).unwrap();
            del_rt
                .readers
                .push((p, ti, rd.read_first, rd.node.untyped()));
            del_rt.pd_qrd.push(rd.pd.filter(|p| p.queued));
        }
        // Buffers: cap + 1 words each, zeroed.
        for (ti, cap) in del_caps.iter().enumerate() {
            let words = *cap as usize + 1;
            let buf = match st.ctxp {
                None => {
                    let aty = f32t.array_type(words as u32);
                    let g = module.add_global(aty, None, &format!("pdlang_del{}_buf", ti));
                    g.set_linkage(Linkage::Internal);
                    g.set_initializer(&aty.const_zero());
                    g.set_alignment(16);
                    g.as_pointer_value()
                }
                Some(c) => {
                    st.alloc_words(&builder, c, f32t.into(), &format!("del{}_buf", ti), words)
                }
            };
            builder
                .build_memset(
                    buf,
                    4,
                    ctx.i8_type().const_zero(),
                    i32t.const_int(words as u64 * CTX_SLOT_BYTES, false),
                )
                .unwrap();
            del_rt.tables.push((w_ptrs[ti], buf, sizes[ti].0));
        }
        bgm_vd_tables(
            ir,
            dp,
            &del_tables,
            &vd_used,
            &sizes,
            srf,
            sr1k,
            one,
            del_rt,
        );
        // A queue-driven hvcc-mode delread~ turns a message's ms into samples with `sr1k` (its `samplerate~` ->
        // `/ 1000`, delay.rs `hv_delread_apply`).
        if del_rt.s1k.is_none() && del_used.iter().any(|ri| dp.readers[*ri].hv_queued) {
            del_rt.s1k = Some(sr1k);
        }
        // A queue-driven pd-mode delread~ turns its delay into samples at a tick start with Pd's `x_sr`.
        if del_rt.pd_srv.is_none() && del_rt.pd_qrd.iter().any(Option::is_some) {
            del_rt.pd_srv = Some(super::delay::pd_srms_ir(
                &builder,
                f32t,
                srf,
                ["pdq_sr64", "pdq_srms64", "pdq_srv"],
            ));
        }
        del_rt.inputs = del_inputs;
        del_rt.plan_tables = del_tables.clone();
    }
}

/// Phase 14b: per table a vd~ reads, hvcc's remote head and k-rate constants or Pd's `x_sr`, `limit` and tick.
#[allow(clippy::too_many_arguments, clippy::needless_borrow)]
fn bgm_vd_tables<'ctx>(
    ir: BgmIr<'_, 'ctx>,
    dp: &DelayPlan,
    del_tables: &[usize],
    vd_used: &[usize],
    sizes: &[(IntValue<'ctx>, FloatValue<'ctx>)],
    srf: FloatValue<'ctx>,
    sr1k: FloatValue<'ctx>,
    one: FloatValue<'ctx>,
    del_rt: &mut DelayRt<'ctx>,
) {
    let BgmIr {
        builder,
        st,
        f32t,
        i32t,
        ..
    } = ir;
    // vd~: per table a vd~ reads, hvcc's remote table head
    // (`HvTable.head`, 0 at `hTable_init`, set to `w + 1` by every
    // `__hv_tabwrite_f`) and the k-rate constants of `vd~.pd`'s loadbang
    // chain (priority -1, so after delwrite~'s `resize`):
    //   SZ   = (float) size        `table del-$1 size` -> `system`
    //   SZm1 = SZ - 1.0f           `- 1` (cBinop_k SUBTRACT)
    //   s1k  = (float) sr / 1000.0f `samplerate~` -> `/ 1000` (== del_sr1k)
    // Emitted ONLY when a vd~ is reached: every other module is unchanged.
    if !vd_used.is_empty() {
        // A pd-mode vd~ (Pd's `sigvd_perform`, eval.rs) needs `x_sr`, its table's
        // `limit` and the tick index instead of hvcc's head / SZ / s1k; emitted only when one is reached.
        let any_pd = vd_used.iter().any(|vi| dp.vds[*vi].pd.is_some());
        let any_hv = vd_used.iter().any(|vi| dp.vds[*vi].pd.is_none());
        if any_hv {
            del_rt.s1k = Some(sr1k);
        }
        if any_pd {
            del_rt.pd_srv = Some(super::delay::pd_srms_ir(
                &builder,
                f32t,
                srf,
                ["pdvd_sr64", "pdvd_srms64", "pdvd_srv"],
            ));
            let tick = st.alloc(&builder, i32t.into(), "pdvd_tick");
            builder.build_store(tick, i32t.const_zero()).unwrap();
            del_rt.pd_tick = Some(tick);
        }
        for vi in vd_used.iter() {
            del_rt.pd_vd.push(dp.vds[*vi].pd);
        }
        for (ti, t) in del_tables.iter().enumerate() {
            let has_vd = vd_used.iter().any(|vi| dp.vds[*vi].table == *t);
            let has_pd_vd = vd_used
                .iter()
                .any(|vi| dp.vds[*vi].table == *t && dp.vds[*vi].pd.is_some());
            if any_pd {
                let bs = dp.tables[*t].bs;
                del_rt.pd_bs.push(bs);
                del_rt.pd_lim.push(if has_pd_vd {
                    // limit = c_n - n = (S - 1) - bs (sigvd_perform's `nsamps - n`, n = the block length, 64 outside a
                    // canvas below one tick)
                    let l = builder
                        .build_int_sub(
                            sizes[ti].0,
                            i32t.const_int(u64::from(bs) + 1, false),
                            &format!("del{}_pdlim", ti),
                        )
                        .unwrap();
                    Some(
                        builder
                            .build_signed_int_to_float(l, f32t, &format!("del{}_pdlimf", ti))
                            .unwrap(),
                    )
                } else {
                    None
                });
            }
            if !has_vd || has_pd_vd {
                del_rt.vt.push(None);
                continue;
            }
            let th = st.alloc(&builder, i32t.into(), &format!("del{}_th", ti));
            builder.build_store(th, i32t.const_zero()).unwrap();
            let szf = builder
                .build_unsigned_int_to_float(sizes[ti].0, f32t, &format!("del{}_szf", ti))
                .unwrap();
            let szm1 = builder
                .build_float_sub(szf, one, &format!("del{}_szm1", ti))
                .unwrap();
            del_rt.vt.push(Some((th, szf, szm1)));
        }
        for vi in vd_used.iter() {
            let t = dp.vds[*vi].table;
            del_rt.vds.push(
                del_tables
                    .iter()
                    .position(|x| *x == t)
                    .expect("vd~ table used"),
            );
        }
    }
}

/// Phase 15: the static loadbang event schedule and the run-time queue's initial cells ([`bgm_queue_cells`]).
#[allow(clippy::needless_borrow)]
fn bgm_ctl_rt<'ctx>(
    ir: BgmIr<'_, 'ctx>,
    patch: &Patch,
    srp: &SendRecvPlan,
    oscs_order: &[(usize, f64)],
    oscs: &[OscInstance<'ctx>],
    lops_order: &[(usize, f32, FilterKind)],
    lops: &[FilterInstance<'ctx>],
) -> Option<CtlRt<'ctx>> {
    let BgmIr {
        module,
        builder,
        st,
        sr,
        two32,
        ..
    } = ir;

    // --- the static loadbang event schedule -------------------
    // Emitted ONLY for a patch with control, so every other module is unchanged.
    let mut ctl_rt: Option<CtlRt> = srp.ctl.as_ref().map(|cp| {
        build_ctl_rt(
            &module,
            &builder,
            &st,
            sr,
            two32,
            &oscs_order,
            &oscs,
            cp,
            patch.compat,
        )
    });
    // A `line~` or `vline~` inside a `switch~` canvas steps only while its canvas's flag is on; a nested canvas's
    // flag, keyed by its hidden `sig~`, is on only while the flag around it is (`abi.rs` `switch_flag_on`).
    if let Some(cl) = ctl_rt.as_mut() {
        cl.line_gates = patch
            .nodes
            .iter()
            .filter_map(|n| {
                super::switch::switched_line(patch, n.index)
                    .map(|f| (n.index.untyped(), f.untyped()))
            })
            .chain(
                super::switch::nest_gates(patch)
                    .into_iter()
                    .map(|(f, g)| (f.untyped(), g.untyped())),
            )
            .collect();
        // A message-driven `osc~` / `phasor~` there steps its phase only while its canvas's flag is on.
        let mut driven: Vec<usize> = cl.kph.iter().chain(cl.kosc.iter()).map(|t| t.0).collect();
        if let Some(q) = cl.queue.as_ref() {
            driven.extend(q.inc_words.iter().map(|t| t.0));
            driven.extend(q.phasor_words.iter().map(|t| t.0));
        }
        cl.osc_gates = driven
            .into_iter()
            .filter_map(|n| {
                super::switch::switched_osc(patch, NodeId::from_untyped(n))
                    .map(|f| (n, f.untyped()))
            })
            .collect();
    }
    // A queue-driven bp~'s coefficient cells start at the loadbang chain's values (the
    // constant bp~'s own init, bp_coeffs_ir); a queue-driven line~'s four cells are zero (sLine_init).
    if let (Some(cl), Some(cp)) = (ctl_rt.as_mut(), srp.ctl.as_ref()) {
        if let (Some(qr), Some(q)) = (cl.queue.as_mut(), cp.queue.as_ref()) {
            bgm_queue_cells(ir, patch, q, qr, lops_order, lops);
        }
    }
    ctl_rt
}

/// Phase 15a: the queue's initial bp~ / lop~ / hip~ coefficient cells and the words each queue-driven signal object
/// reads.
#[allow(clippy::needless_borrow)]
fn bgm_queue_cells<'ctx>(
    ir: BgmIr<'_, 'ctx>,
    patch: &Patch,
    q: &pdlang_control::control::QueuePlan,
    qr: &mut QueueRt<'ctx>,
    lops_order: &[(usize, f32, FilterKind)],
    lops: &[FilterInstance<'ctx>],
) {
    let BgmIr {
        builder, sr, f32t, ..
    } = ir;
    for (node, c) in &q.bp_cells {
        let w = qr.lay.cw((*c).index());
        if let Some(s) = lops_order.iter().position(|(ni, _, _)| ni == node) {
            if lops[s].kind == FilterKind::PdBp {
                // Pd's bp~ keeps only its centre frequency in the queue (cell 3, the creation fc at start); the
                // signal side derives the coefficients from it (QueueRt::bp_pd).
                let n = patch
                    .node(NodeId::from_untyped(*node))
                    .expect("bp~ node exists");
                let (_, q) = bp_args_mode(n, true).expect("bp~ args validated by resolve_signal");
                qr.bp_words.push((*node, w));
                qr.bp_pd.push(Some((s, q)));
            } else if let Some(bq) = lops[s].bq.as_ref() {
                for (j, v) in [bq.b0, bq.a1, bq.a2].iter().enumerate() {
                    builder
                        .build_store(qwc(&builder, qr.base, w + j, "q.bpc"), *v)
                        .unwrap();
                }
                qr.bp_words.push((*node, w));
                qr.bp_pd.push(None);
            }
        }
    }
    for (node, c) in &q.line_cells {
        let w = qr.lay.cw((*c).index());
        // A region's `line~` steps in its region's run, not in the block loop; one of a canvas below one tick in the
        // root loop, at its canvas's block.
        match q.line_blocks.iter().find(|(c0, _)| c0 == c) {
            Some((_, b)) if b.n < 64 => qr.sub_lines.push((*node, w, b.n as usize)),
            Some((_, b)) => qr.region_lines.push((*node, w, b.n as usize)),
            None => qr.line_words.push((*node, w)),
        }
    }
    if patch.compat.rules().kernels() == Kernels::Pd {
        qr.zero_lines = patch
            .nodes
            .iter()
            .filter(|n| {
                n.kind == pdlang_front::pdparse::NodeKind::Object
                    && n.name == "line~"
                    && !q.line_cells.iter().any(|(c, _)| *c == n.index.untyped())
            })
            .map(|n| n.index.untyped())
            .collect();
    }
    // A queue-driven pd-mode biquad~'s five coefficient cells (initialised by the
    // plan to sigbiquad_list of its creation args) are read each sample after its due messages, as a
    // message-driven sig~'s cell, under pd_bq_coef_key (Signal::Biquad's pd kernel looks them up).
    for (node, c) in &q.biquad_cells {
        for j in 0..5 {
            qr.sig_words
                .push((pd_bq_coef_key(*node, j), qr.lay.cw((*c).index()) + j));
        }
    }
    // Rule D: a queue-driven lop~ / hip~'s gain / b cells start at the loadbang
    // chain's values (the constant filter's own init IR above, so the arithmetic is identical).
    for (node, c) in &q.lop_cells {
        let w = qr.lay.cw((*c).index());
        if let Some(s) = lops_order.iter().position(|(ni, _, _)| ni == node) {
            if matches!(lops[s].kind, FilterKind::PdLop | FilterKind::PdHip) {
                // A pd-mode lop~ / hip~ reads only the queue's stored cutoff (cell 2,
                // the scalar inlet's / x_hz value), registered from cell 1 so it is `lop_coef_key(s, 1)`;
                // it starts at Pd's creation cutoff (lop~'s default 0).
                builder
                    .build_store(
                        qwc(&builder, qr.base, w + 2, "q.pdfilt_hz"),
                        f32t.const_float(lops_order[s].1 as f64),
                    )
                    .unwrap();
                qr.lop_words.push((s, w + 1));
                continue;
            }
            let gain = match lops[s].kind {
                FilterKind::Lop => lops[s].k,
                FilterKind::Hip => lops[s].g,
                _ => None,
            };
            if let Some(gain) = gain {
                builder
                    .build_store(qwc(&builder, qr.base, w, "q.lopg"), gain)
                    .unwrap();
                builder
                    .build_store(qwc(&builder, qr.base, w + 1, "q.lopb"), lops[s].b)
                    .unwrap();
                if lops[s].kind == FilterKind::Lop {
                    // hz2rad's stored cBinop k starts at the loadbang's
                    // `6.28319 $1` -> `/`: (sr_f != 0) ? 6.28319f / sr_f : 0 (the queue's own run-time
                    // divide).
                    let f32t = gain.get_type();
                    let zero = f32t.const_float(0.0);
                    let srf = builder.build_float_trunc(sr, f32t, "q.lopk_srf").unwrap();
                    let wdiv = builder
                        .build_float_div(f32t.const_float(HV_LOP_TWO_PI), srf, "q.lopk_div")
                        .unwrap();
                    let nz = builder
                        .build_float_compare(inkwell::FloatPredicate::UNE, srf, zero, "q.lopk_nz")
                        .unwrap();
                    let kw = builder.build_select(nz, wdiv, zero, "q.lopk").unwrap();
                    builder
                        .build_store(qwc(&builder, qr.base, w + 3, "q.lopkw"), kw)
                        .unwrap();
                }
                qr.lop_words.push((s, w));
            }
        }
    }
    // A queue-driven vcf~'s q cells [qv, invq, amp, q]; their init values are the creation
    // q's folded chain (compile-time, in `QueuePlan::cells`), so only the words are registered here.
    for (node, c) in &q.vcf_cells {
        if let Some(s) = lops_order.iter().position(|(ni, _, _)| ni == node) {
            qr.vcf_words.push((s, qr.lay.cw((*c).index())));
        }
    }
}

/// Phase 16: the ctx ABI's control tables (hvcc's construction contents), after every other slot.
#[allow(clippy::needless_borrow)]
fn bgm_ctl_tables(ir: BgmIr<'_, '_>, patch: &Patch, srp: &SendRecvPlan) -> Result<(), Diag> {
    let BgmIr {
        ctx,
        module,
        builder,
        st,
        f32t,
        i32t,
        ..
    } = ir;

    // --- control tables: hvcc's `HvTable` buffers in the ctx --------
    // Ctx ABI only, AFTER every other slot (no existing offset moves) and only for a patch that
    // declares a table: per table with at least one element (declaration order: `#X array`
    // records, then `table` objects) one slot of `len` f32 words, written by `pdlang_init` with
    // hvcc's CONSTRUCTION contents (`hTable_initWithData`: the `#A` values as C literals, the
    // rest 0; `hTable_init`: zeros). Every read / write reachable from the static or timed
    // schedule is folded at compile time on a copy (docs/DESIGN-control-runtime.md section 18),
    // so nothing at run time reads or writes these words yet (docs/STATE-ABI.md 4s).
    if let (Some(c), true) = (st.ctxp, pdlang_control::control::uses_control_tables(patch)) {
        // A `table del-<name>` the delay-line plan owns (a bare vd~ table, hvcc's
        // verbatim test-vd.pd) keeps its delay-line storage only (no second copy, no IR change).
        let delay_owned = |nm: &str| {
            srp.delay
                .tables
                .iter()
                .any(|t| nm == t.name || nm == format!("del-{}", t.name))
        };
        for (ti, d) in pdlang_control::control::table_defs(patch)?
            .iter()
            .enumerate()
        {
            let words = d.len as usize;
            if words == 0 || delay_owned(&d.name) {
                continue;
            }
            let buf = st.alloc_words(&builder, c, f32t.into(), &format!("tab{}_buf", ti), words);
            let bytes = i32t.const_int(words as u64 * CTX_SLOT_BYTES, false);
            if d.init.iter().all(|v| v.to_bits() == 0) {
                builder
                    .build_memset(buf, 4, ctx.i8_type().const_zero(), bytes)
                    .unwrap();
            } else {
                let vals: Vec<FloatValue> =
                    d.init.iter().map(|v| f32t.const_float(*v as f64)).collect();
                let aty = f32t.array_type(words as u32);
                let g = module.add_global(aty, None, &format!("pdlang_tab{}_init", ti));
                g.set_linkage(Linkage::Private);
                g.set_constant(true);
                g.set_initializer(&f32t.const_array(&vals));
                g.set_alignment(4);
                builder
                    .build_memcpy(buf, 4, g.as_pointer_value(), 4, bytes)
                    .map_err(|e| format!("control table init: {}", e))?;
            }
        }
    }
    Ok(())
}

/// Phase 16a: the cut of a patch with block units (`lower/unit.rs`): the plan, and the unit and tap buffers in the
/// ctx. A patch without a unit is untouched. What a cut tick does not carry yet is refused by name.
fn bgm_units<'ctx>(
    ir: BgmIr<'_, 'ctx>,
    patch: &Patch,
    srp: &SendRecvPlan,
    abi: StateAbi,
    sigs: &mut BgmSigs,
    del_rt: &mut DelayRt<'ctx>,
) -> Result<(), Diag> {
    // The `tabwrite~` boxes Pd runs before every reader of their table: their inputs and stores are a segment of a cut
    // tick before the last (segment 0, or the one after the deepest unit the input reads: `unit::build_plan`), also in a
    // patch with no unit.
    let early: Vec<(NodeId, &Signal)> = sigs
        .tab_ws
        .iter()
        .filter(|t| t.early)
        .map(|t| (t.node, &t.input))
        .collect();
    if sigs.unit_nodes.is_empty() && early.is_empty() {
        return Ok(());
    }
    // A reader of an early writer's table is evaluated in the last segment, or inside a region (a unit's call, after a
    // segment's loop), after the writer's stores (checked against the plan below). A reader that an early writer's own
    // input reads would be evaluated in the writer's segment, before them.
    let early_readers: Vec<(usize, usize)> = early
        .iter()
        .filter_map(|(w, _)| Some((*w, patch.node(*w)?.args.first()?)))
        .flat_map(|(w, name)| {
            patch
                .nodes
                .iter()
                .filter(move |r| {
                    r.kind == pdparse::NodeKind::Object
                        && matches!(r.name.as_str(), "tabread~" | "tabread4~" | "tabreceive~")
                        && r.args.first() == Some(name)
                })
                .map(move |r| (w.untyped(), r.index.untyped()))
        })
        .collect();
    for &(w, r) in &early_readers {
        if early.iter().any(|(_, s)| s.find(node_key(r)).is_some()) {
            return Err(diag!(
                "`tabwrite~` (node {}): the signal it records reads the table (reader node {}) of an early writer, which a \
                 cut tick would evaluate before the writer's stores",
                w, r
            ).at_node(NodeId::from_untyped(w), "tabwrite~"));
        }
    }
    // An early writer whose input reads a unit's output records in the segment after that unit (`unit::build_plan`);
    // its readers are checked against that segment below.
    let mut unsupported: Vec<&str> = Vec::new();
    if matches!(abi, StateAbi::Render) {
        unsupported.push("the render ABI (use the ctx ABI)");
    }
    if !sigs.var_sends.is_empty() {
        unsupported.push("a one-sample `s~` / `r~` variable");
    }
    // A `tabreceive~` over a table nothing writes reads constants at the sample's place in the tick, which every segment
    // seeds (`abi.rs`) and a region seeds with its window's index (`unit/region.rs`).
    // A `tabsend~` of a canvas of 64 samples and its `tabreceive~` follow Pd's DSP order (`tabsig::tabsend_runs_first`):
    // a receiver Pd runs after the sender reads the sender's input at the same sample, so the plan evaluates that input
    // in the receiver's segment, after every unit it reads; a receiver Pd runs before it copies the point the sender
    // stored a tick ago, a leaf the first segment seeds from the sender's ring (`unit::is_ring_read`), and the ring's
    // input (with its store into the queue cells a control `tabread` reads, `root_tabsend_stores`) is a sink of the
    // last segment, so each tick's point lands after every segment read the last tick's. A `tabsend~` inside a region
    // is placed by the canvas's own loop (`unit/region.rs` `tab_rings`); one in a canvas below a tick stores the
    // canvas's last run of each tick through a window unit (`unit/subtab.rs`).
    // A root `s~` / `throw~` block ring and its `r~` / `catch~` follow the same order (`sendrecv.rs`: a `ReadKind::Alias` /
    // `Sum2` read, or a `PdSum` element of a throw Pd runs first, is the sender's input, evaluated in the reader's
    // segment; a `ReadKind::Block` read, or a `PdSum` element of a throw Pd runs after the `catch~`, is a
    // `Signal::VarRead`, a seeded leaf the first segment loads from the sender's ring, `abi.rs`), and the ring's input is
    // a sink of the last segment (`blk_inputs`). A ring read and its sender in a canvas of another block size are
    // refused before this (`unit/region.rs`).
    // A message-driven `tabwrite~` is a sink of the last segment: it stages the tick's stores there and commits them
    // at the tick's last sample, after the units ran, so a reader the units' loops evaluate sees the table as it stood
    // at the tick's start (Pd's order for a reader sorted before its writer, which `tabw_writer` checks).
    // A `tabplay~` whose done outlet is connected (`QueuePlan::tabp_dones`) is a sink of the last segment, like the
    // queue's `env~` / `threshold~` kernels: its done test there reads the player's phase at each sample's start and
    // after the sample's step, and queues the done clock at the sample's own time. The player must step in that
    // segment: one an earlier segment evaluates is refused by name (checked against the plan below). A `tabplay~`
    // inside a reblocked canvas is refused before this (the control layer's region check).
    let tpd_nodes: Vec<usize> = sigs
        .sig_tabpd
        .iter()
        .filter_map(|(s, _, _)| s.memo_key().as_node())
        .collect();
    let some = |v: &[Option<Signal>]| v.iter().any(|s| s.is_some());
    // (a `vsnapshot~` and a `print~` are named below, not as a generic signal -> control object)
    let vsnaps: Vec<bool> = srp
        .ctl
        .as_ref()
        .and_then(|c| c.queue.as_ref())
        .map(|q| {
            q.snaps
                .iter()
                .map(|s| s.vsnap || s.print.is_some())
                .collect()
        })
        .unwrap_or_default();
    // The run-time queue's `env~`, `threshold~` and plain `snapshot~` kernels are sinks of the last segment
    // (`unit::emit_tick_loop`): each reads its sample's input there, after the tick's units, and queues its message at
    // the sample's own time, as on a patch without a unit. The static schedule's `snapshot~` / `threshold~` are not
    // carried.
    let pd_queue = patch.compat.rules().class_model() == ClassModel::Pd
        && srp
            .ctl
            .as_ref()
            .and_then(|c| c.queue.as_ref())
            .is_some_and(|q| q.pd);
    let qsnap_plain = sigs
        .sig_qsnap
        .iter()
        .enumerate()
        .any(|(k, s)| s.is_some() && !vsnaps.get(k).copied().unwrap_or(false));
    if some(&sigs.sig_snap) || sigs.sig_thr.is_some() {
        unsupported.push("a `snapshot~` / `threshold~` of the static control schedule");
    } else if !pd_queue && (some(&sigs.sig_env) || qsnap_plain || some(&sigs.sig_qthr)) {
        unsupported.push("a signal -> control object");
    }
    // A `bang~` clock is queued at the tick's last sample, which a cut tick has in its last segment, where
    // `emit_tick_loop` calls the signal -> control clocks (`pd_sigctl_order`) after every unit of the tick; a region's
    // `bang~` there only in a tick its region ran (`abi.rs`).
    // A `vsnapshot~` kernel writes one sample per call and publishes at the tick's last sample, which a cut tick has in
    // its last segment only.
    if srp
        .ctl
        .as_ref()
        .and_then(|c| c.queue.as_ref())
        .is_some_and(|q| q.snaps.iter().any(|s| s.vsnap))
    {
        unsupported.push("`vsnapshot~`");
    }
    // A `print~` kernel likewise stages one sample per call and posts at the tick's last sample.
    if srp
        .ctl
        .as_ref()
        .and_then(|c| c.queue.as_ref())
        .is_some_and(|q| q.snaps.iter().any(|s| s.print.is_some()))
    {
        unsupported.push("`print~`");
    }
    // An `adc~` outlet is a leaf the first segment reads at its sample start (`unit::emit_tick_loop` passes it the
    // input channels) and taps for the later segments.
    // A pd-mode `vd~` is judged on the plan below; hvcc's has no cut tick.
    if (0..del_rt.vds.len()).any(|k| !matches!(del_rt.pd_vd.get(k), Some(Some(_)))) {
        unsupported.push("`vd~`");
    }
    if srp.ctl.as_ref().is_some_and(|c| c.timed.is_some()) {
        unsupported.push("a timed control plan");
    }
    // A `delread~` that reads its line in the same tick (Pd runs the writer first, a delay below a tick) needs the line
    // written beside it in segment 0, which `plan_lines` does when the line's `delwrite~` input reads no unit output:
    // refused here otherwise (`want` holds the others, as `DelayRt` line indices).
    let unit_label = |u: usize| {
        format!(
            "the block unit {} (node {})",
            patch
                .node(NodeId::from_untyped(u))
                .map_or("block unit", |b| b.name.as_str()),
            u
        )
    };
    let line_of = |pt: usize| del_rt.plan_tables.iter().position(|t| *t == pt);
    let line_unit = |t: usize| {
        let mut reads = Vec::new();
        if let Some(Some(input)) = del_rt.inputs.get(t) {
            super::unit::unit_reads(input, &mut reads);
        }
        reads.first().copied()
    };
    super::delay::refuse_split_delay_pairs(&srp.delay, patch, &sigs.unit_nodes, |pt| {
        let u = line_unit(line_of(pt)?)?;
        Some(format!(
            "its `delwrite~` reads {}, so pdlang writes the line in the tick's last segment",
            unit_label(u.untyped())
        ))
    })?;
    let want: Vec<usize> = super::delay::same_tick_tables(&srp.delay)
        .into_iter()
        .filter_map(line_of)
        .collect();
    let unit_inputs = std::mem::take(&mut sigs.unit_inputs);
    // The plan with the delay lines `first` written in segment 0: their inputs are roots there, the other lines' inputs
    // sinks of the last segment.
    let build = |first: &[usize]| {
        let sinks: Vec<&Signal> = sigs
            .sig_l
            .iter()
            .chain(sigs.sig_r.iter())
            .chain(
                del_rt
                    .inputs
                    .iter()
                    .enumerate()
                    .filter(|(t, _)| !first.contains(t))
                    .filter_map(|(_, s)| s.as_ref()),
            )
            .chain(sigs.blk_inputs.iter())
            .chain(sigs.tab_ws.iter().filter(|t| !t.early).map(|t| &t.input))
            .chain(sigs.sig_env.iter().flatten())
            .chain(sigs.sig_qthr.iter().flatten())
            .chain(sigs.sig_qsnap.iter().flatten())
            .chain(sigs.sig_tabpd.iter().map(|(s, _, _)| s))
            .collect();
        let lines: Vec<&Signal> = first
            .iter()
            .filter_map(|t| del_rt.inputs.get(*t).and_then(|s| s.as_ref()))
            .collect();
        super::unit::build_plan(
            patch,
            &sigs.unit_nodes,
            unit_inputs.clone(),
            &sinks,
            &early,
            &lines,
            &unsupported,
        )
    };
    // A pd-mode `vd~` that can read the tick's own samples: Pd sorts it after its writer, or it runs in a canvas below a
    // tick (`unit::early_vds`).
    let same_tick = |k: usize| {
        let Some(mode) = del_rt.pd_vd.get(k).copied().flatten() else {
            return false;
        };
        let bs = del_rt
            .vds
            .get(k)
            .and_then(|t| del_rt.pd_bs.get(*t))
            .copied()
            .unwrap_or(64);
        mode.writer_first || bs < 64
    };
    let (plan, kept) =
        super::unit::plan_lines(build, &del_rt.inputs, &del_rt.vds, same_tick, &want)?;
    #[cfg(test)]
    super::unit::record_tab_plan(&plan);
    // A done-connected `tabplay~` that an earlier segment evaluates (a block unit or an early writer reads it) has
    // stepped through the whole tick before the last segment's done test reads its phase.
    if let Some((_, earlier)) = plan.segs.split_last() {
        if let Some(&p) = tpd_nodes.iter().find(|&&p| {
            earlier.iter().any(|seg| {
                seg.tap_stores
                    .iter()
                    .any(|(s, _)| s.memo_key() == node_key(p))
            })
        }) {
            return Err(diag!(
                "`tabplay~` (node {}) has its done outlet connected and its signal is read before the tick's last \
                 segment (by a block unit's input or an early `tabwrite~`), which steps it through the tick before the \
                 done test there: not built",
                p
            ).at_node(NodeId::from_untyped(p), "tabplay~"));
        }
    }
    // A wanted line `plan_lines` kept in the last segment (a `vd~` of it is evaluated in a later segment).
    super::delay::refuse_split_delay_pairs(&srp.delay, patch, &sigs.unit_nodes, |pt| {
        let t = line_of(pt)?;
        if plan.del_first.get(t).copied().unwrap_or(false) {
            return None;
        }
        Some(match kept.get(t).copied().flatten() {
            Some(super::unit::LastWrite::UnitInput(u)) => format!(
                "its `delwrite~` reads {}, so pdlang writes the line in the tick's last segment",
                unit_label(u.untyped())
            ),
            Some(super::unit::LastWrite::LaterVd(v)) => format!(
                "its `vd~` (node {}) is evaluated in a later segment, so pdlang writes the line in the tick's last \
                 segment",
                v
            ),
            None => String::new(),
        })
    })?;
    // A line written in segment 0 whose input reads an early writer's table would read it before the writer's stores
    // commit at that loop's last sample.
    for (t, _) in plan.del_first.iter().enumerate().filter(|(_, f)| **f) {
        let Some(Some(input)) = del_rt.inputs.get(t) else {
            continue;
        };
        if let Some(&(w, r)) = early_readers
            .iter()
            .find(|(_, r)| input.find(node_key(*r)).is_some())
        {
            return Err(diag!(
                "`tabwrite~` (node {}) runs before the readers of its table in Pd's DSP order, and its reader (node {}) \
                 feeds a delay line a cut tick writes in its first segment, before the writer's stores: not built",
                w, r
            ).at_node(NodeId::from_untyped(w), "tabwrite~"));
        }
    }
    // An early writer records in segment `ws` (after the deepest unit its input reads) and commits at that loop's last
    // sample. A reader of its table that feeds a unit of level `ws` or below is evaluated in that loop or an earlier
    // one, and a reader inside a region of a level below `ws` runs in that region's call, after an earlier loop: both
    // before the stores.
    let regions: Vec<(usize, usize)> = plan
        .units
        .iter()
        .filter(|u| u.region.is_some())
        .map(|u| (u.node.untyped(), u.level))
        .collect();
    for &(w, r) in &early_readers {
        let Some(ws) = plan
            .segs
            .iter()
            .position(|s| s.tabws.contains(&NodeId::from_untyped(w)))
        else {
            continue;
        };
        if plan.segs[..=ws]
            .iter()
            .any(|seg| seg.feeds.iter().any(|(_, s)| s.find(node_key(r)).is_some()))
        {
            return Err(diag!(
                "`tabwrite~` (node {}) runs before the readers of its table in Pd's DSP order, and its reader (node {}) \
                 feeds a block unit, which a cut tick evaluates before the writer's stores: not built",
                w, r
            ).at_node(NodeId::from_untyped(w), "tabwrite~"));
        }
        let canvas = super::unit::region::canvas_of(NodeId::from_untyped(r));
        if let Some((u, _)) = regions.iter().find(|(u, lvl)| {
            *lvl < ws
                && super::unit::region::strictly_within(
                    patch,
                    canvas,
                    super::unit::region::canvas_of(NodeId::from_untyped(*u)),
                )
        }) {
            return Err(diag!(
                "`tabwrite~` (node {}) runs before the readers of its table in Pd's DSP order, and its reader (node {}) \
                 is in the region of `block~` (node {}), which a cut tick runs before the writer's stores: not built",
                w, r, u
            ).at_node(NodeId::from_untyped(w), "tabwrite~"));
        }
    }
    let vd_order = |k: usize| {
        let mode = del_rt.pd_vd.get(k).copied().flatten()?;
        let bs = del_rt
            .vds
            .get(k)
            .and_then(|ti| del_rt.pd_bs.get(*ti))
            .copied()
            .unwrap_or(64);
        Some((mode.writer_first, bs))
    };
    del_rt.vd_early = super::unit::early_vds(
        patch,
        &plan,
        del_rt.vds.len(),
        &early,
        vd_order,
        &del_rt.vds,
        &kept,
    )?;
    super::unit::alloc_bufs(ir.ctx, ir.builder, ir.st, &plan, srp.num_inputs, del_rt)?;
    super::unit::ext::emit_init(
        ir.ctx,
        ir.module,
        ir.builder,
        ir.st,
        ir.sr,
        super::unit::ext::ExtSource {
            patch,
            queue: srp.ctl.as_ref().and_then(|c| c.queue.as_ref()),
        },
        Some((&plan, del_rt)),
    )?;
    sigs.unit = Some(plan);
    Ok(())
}

/// Phase 17: ctx ABI: `pdlang_process` and `ctx_size` (`emit_ctx_process`); render ABI: the block loop around the
/// shared per-sample body, then the return.
#[allow(
    clippy::too_many_arguments,
    clippy::needless_borrow,
    clippy::type_complexity
)]
fn bgm_finish<'ctx>(
    ir: BgmIr<'_, 'ctx>,
    func: FunctionValue<'ctx>,
    fma_fn: FunctionValue<'ctx>,
    render_params: Option<(PointerValue<'ctx>, IntValue<'ctx>, IntValue<'ctx>)>,
    set: &BuildSettings,
    srp: &SendRecvPlan,
    oscs: &[OscInstance<'ctx>],
    lops: &[FilterInstance<'ctx>],
    noises: &[PointerValue<'ctx>],
    var_ptrs: &[PointerValue<'ctx>],
    del_rt: &DelayRt<'ctx>,
    ctl_rt: &Option<CtlRt<'ctx>>,
    sigs: BgmSigs,
) {
    let BgmIr {
        ctx,
        module,
        builder,
        st,
        i64t,
        ..
    } = ir;
    let BgmSigs {
        var_sends,
        var_inputs,
        blk_sends,
        blk_inputs,
        sig_l,
        sig_r,
        sig_snap,
        sig_thr,
        sig_env,
        sig_qsnap,
        qsnap_order,
        sig_qthr,
        pd_sigctl_order,
        sig_tabpd,
        tab_ws,
        tab_ps,
        tabrecv,
        tab_rings,
        tab_seeds: _,
        unit_nodes: _,
        unit_inputs: _,
        unit,
    } = sigs;

    let (out, bs, nblk) = match render_params {
        Some(p) => p,
        None => {
            // Ctx ABI: finish pdlang_init, then emit pdlang_process + ctx_size.
            emit_ctx_process(
                ctx,
                &module,
                &builder,
                &st,
                fma_fn,
                &oscs,
                &lops,
                &noises,
                &var_ptrs,
                &del_rt,
                ctl_rt.as_ref(),
                set.max_sr,
                &SampleGraph {
                    srp: &srp,
                    var_sends: &var_sends,
                    var_inputs: &var_inputs,
                    blk_sends: &blk_sends,
                    blk_inputs: &blk_inputs,
                    sig_l: &sig_l,
                    sig_r: &sig_r,
                    sig_snap: &sig_snap,
                    sig_thr: &sig_thr,
                    sig_env: &sig_env,
                    sig_qsnap: &sig_qsnap,
                    qsnap_order: &qsnap_order,
                    sig_qthr: &sig_qthr,
                    pd_sigctl_order: &pd_sigctl_order,
                    sig_tabpd: &sig_tabpd,
                    tab_ws: &tab_ws,
                    tab_ps: &tab_ps,
                    tabrecv,
                    tab_rings: &tab_rings,
                    unit: unit.as_ref(),
                    seg: SegRole::Only,
                    unit_feeds: &[],
                    tap_stores: &[],
                    tap_seeds: &[],
                    unit_seeds: &[],
                },
            );
            wrap_ctx_process_hv_bang(ctx, &module, &builder, &st, ctl_rt.as_ref());
            super::abi::emit_process_pair(ctx, &module, &builder, srp.num_inputs);
            return;
        }
    };

    let bs64 = builder.build_int_z_extend(bs, i64t, "bs64").unwrap();
    let nblk64 = builder.build_int_z_extend(nblk, i64t, "nblk64").unwrap();
    let two_bs = builder
        .build_int_mul(bs64, i64t.const_int(2, false), "two_bs")
        .unwrap();

    // for (b=0; b<nblk; ++b)
    let bcheck = ctx.append_basic_block(func, "b.check");
    let bbody = ctx.append_basic_block(func, "b.body");
    let binc = ctx.append_basic_block(func, "b.inc");
    let bend = ctx.append_basic_block(func, "b.end");
    let b_slot = entry_alloca(&builder, i64t, "b");
    builder.build_store(b_slot, i64t.const_zero()).unwrap();
    builder.build_unconditional_branch(bcheck).unwrap();

    builder.position_at_end(bcheck);
    let b_cur = builder
        .build_load(i64t, b_slot, "b.cur")
        .unwrap()
        .into_int_value();
    let b_lt = builder
        .build_int_compare(IntPredicate::ULT, b_cur, nblk64, "b.lt")
        .unwrap();
    builder.build_conditional_branch(b_lt, bbody, bend).unwrap();

    builder.position_at_end(bbody);
    let block_base = builder.build_int_mul(b_cur, two_bs, "block_base").unwrap();
    // hvcc mode, a `__hv_bang~` receiver: this block's start, the stamp of the bang posted after it (below).
    let hv_bang = ctl_rt.as_ref().and_then(|cl| {
        let q = cl.queue.as_ref()?;
        let (tg, push) = (q.hv_bang?, q.push?);
        let t0 = builder
            .build_load(ctx.i32_type(), cl.now, "hvbang.t0")
            .unwrap()
            .into_int_value();
        Some((tg, q.base, push, t0))
    });

    // inner: for (i=0; i<bs; ++i) — the per-sample body, shared with the ctx
    // ABI's pdlang_process. Leaves the builder at `i.end`.
    emit_block_loop(
        ctx,
        &module,
        &builder,
        func,
        fma_fn,
        &oscs,
        &lops,
        &noises,
        &var_ptrs,
        &del_rt,
        ctl_rt.as_ref(),
        &SampleGraph {
            srp: &srp,
            var_sends: &var_sends,
            var_inputs: &var_inputs,
            blk_sends: &blk_sends,
            blk_inputs: &blk_inputs,
            sig_l: &sig_l,
            sig_r: &sig_r,
            sig_snap: &sig_snap,
            sig_thr: &sig_thr,
            sig_env: &sig_env,
            sig_qsnap: &sig_qsnap,
            qsnap_order: &qsnap_order,
            sig_qthr: &sig_qthr,
            pd_sigctl_order: &pd_sigctl_order,
            sig_tabpd: &sig_tabpd,
            tab_ws: &tab_ws,
            tab_ps: &tab_ps,
            tabrecv,
            tab_rings: &tab_rings,
            unit: None,
            seg: SegRole::Only,
            unit_feeds: &[],
            tap_stores: &[],
            tap_seeds: &[],
            unit_seeds: &[],
        },
        OutBufs::Planar(out),
        block_base,
        bs64,
        &[],
    );
    if let Some((tg, base, push, t0)) = hv_bang {
        emit_hv_bang_post(ctx, &builder, base, push, t0, tg);
    }
    builder.build_unconditional_branch(binc).unwrap();

    builder.position_at_end(binc);
    let b_next = builder
        .build_int_add(b_cur, i64t.const_int(1, false), "b.next")
        .unwrap();
    builder.build_store(b_slot, b_next).unwrap();
    builder.build_unconditional_branch(bcheck).unwrap();

    builder.position_at_end(bend);
    builder.build_return(None).unwrap();
}

/// Ctx ABI, hvcc mode with a `__hv_bang~` host target (the `[r __hv_bang~]` of libs/pd/bang~.pd, which the queue
/// expands for a `bang~`; `QueueRt::hv_bang`): `pdlang_process` (or `pdlang_process_in`) becomes an internal
/// body, and the exported entry reads the call's first sample `t0`, runs the body, then posts the bang hvcc's
/// process() sends `__hv_bang~` ([`emit_hv_bang_post`]), so it runs at the next call's first sample, stamped `t0`.
fn wrap_ctx_process_hv_bang<'ctx>(
    ctx: &'ctx Context,
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    st: &StateAlloc<'ctx>,
    cl: Option<&CtlRt<'ctx>>,
) {
    let Some(cl) = cl else { return };
    let Some(q) = cl.queue.as_ref() else { return };
    let (Some(target), Some(push)) = (q.hv_bang, q.push) else {
        return;
    };
    let name = ["pdlang_process_in", "pdlang_process"]
        .iter()
        .map(|b| crate::compile::entry_sym(b))
        .find(|s| module.get_function(s).is_some())
        .expect("the ctx ABI's process function");
    let body = module.get_function(&name).unwrap();
    body.as_global_value().set_name(&format!("{}.body", name));
    body.set_linkage(Linkage::Internal);
    let pf = module.add_function(&name, body.get_type(), Some(Linkage::External));
    let entry = ctx.append_basic_block(pf, "entry");
    builder.position_at_end(entry);
    let pctx = pf.get_nth_param(0).unwrap().into_pointer_value();
    pctx.set_name("ctx");
    let nowp = st.slot_ptr_from_ctx(builder, pctx, cl.now, "hvbang.nowp");
    let base = st.slot_ptr_from_ctx(builder, pctx, q.base, "hvbang.q");
    let t0 = builder
        .build_load(ctx.i32_type(), nowp, "hvbang.t0")
        .unwrap()
        .into_int_value();
    let args: Vec<inkwell::values::BasicMetadataValueEnum> =
        pf.get_param_iter().map(|p| p.into()).collect();
    builder.build_call(body, &args, "").unwrap();
    emit_hv_bang_post(ctx, builder, base, push, t0, target);
    builder.build_return(None).unwrap();
}
