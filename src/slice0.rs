//! pdlang Slice 0 — native `osc~ -> dac~` renderer, emitted as real LLVM IR.
//!
//! This is the first actual *compilation* in pdlang: it builds the graph for
//! `test-osc.pd` (two phasor+polynomial oscillators into a stereo dac~) and
//! emits the DSP hot loop as LLVM IR via inkwell. No generated C, no Python
//! (charter G3).
//!
//! **Cycle 8 (Phase 3):** the two oscillator frequencies and their L/R routing
//! are no longer hard-coded literals — `build_slice0_module` now PARSES
//! `test-osc.pd` with pdlang's own native parser (`crate::pdparse`) and derives
//! the frequencies (440 Hz, 880 Hz here) and the dac~ channel mapping (osc~
//! connected to dac~ inlet 0 → left, inlet 1 → right) FROM THE PARSE, via
//! `build_module_from_patch`. The osc~ kernel math (phasor bit-trick +
//! 5th-order polynomial, two true FMAs) is byte-identical to before (C2) —
//! only the *source* of the two frequencies changed (literal → parsed).
//!
//! The recipe is a faithful reproduction of hvcc's generated C for this patch
//! (see `docs/SLICE0-OSC-NOTES.md` for the cited derivation): an integer-phase
//! phasor bit-trick + a 5th-order polynomial sine evaluated with two true FMAs.
//! Fast-math is OFF (charter C2) — parity first.
//!
//! Emitted C signature of the render entry (called by the thin Rust/C shim):
//!   void pdlang_render(float *out, double sr, int blockSize, int numBlocks);
//! `out` layout matches `harness/render_driver.c`: block-major, and within each
//! block channel-major `[bs L][bs R]`. Total = 2 * blockSize * numBlocks f32.

use inkwell::builder::Builder;
use inkwell::context::Context;
use inkwell::module::{Linkage, Module};
use inkwell::values::{FloatValue, IntValue, PointerValue};
use inkwell::AddressSpace;
use inkwell::IntPredicate;

use crate::pdparse::{self, Patch};

/// hvcc's exact literal constants for the osc~ sine polynomial
/// (docs/SLICE0-OSC-NOTES.md §2). These MUST match hvcc bit-for-bit as f32.
/// NB: this literal is INTENTIONALLY written as hvcc's own constant, not
/// `std::f64::consts::TAU`, to preserve provenance against the parity oracle
/// (it is bit-identical to TAU anyway: 0x401921fb54442d18). Hence the allow.
#[allow(clippy::approx_constant)]
const TWO_PI: f64 = 6.283185307179586;
const C3: f64 = -0.166666666666667; // -1/6
const C5: f64 = 0.007833333333333; // tuned minimax-ish x^5 coeff

/// The canonical `test-osc.pd` patch (the authoritative copy lives at
/// `../owl-hvcc-migration/upstream/hvcc/tests/pd/signal/test-osc.pd`). Embedded
/// here so the Slice-0 build is self-contained and the parser is exercised on
/// the real patch text without a file dependency at codegen time. Kept
/// byte-faithful to the upstream patch.
pub const TEST_OSC_PD: &str = "#N canvas 643 316 211 81 10;\n\
    #X obj 23 47 dac~;\n\
    #X obj 23 21 osc~ 440;\n\
    #X obj 78 21 osc~ 880;\n\
    #X connect 1 0 0 0;\n\
    #X connect 2 0 0 1;\n";

/// Given a parsed patch, resolve the frequency feeding each `dac~` inlet by
/// following the connection list back to the driving `osc~`'s parsed freq arg.
/// Returns `(freq_for_dac_inlet_0_left, freq_for_dac_inlet_1_right)`.
///
/// This is the proof the parse DRIVES codegen (C6): the two numbers handed to
/// the IR builder come from `patch`, not from literals. It is scoped to the
/// Slice-0 shape (`osc~ … → dac~` L/R); a dac~ inlet with no osc~ feeding it, or
/// an osc~ with no numeric freq arg, is a hard error rather than a silent
/// fallback to a default.
pub fn routing_from_patch(patch: &Patch) -> Result<(f64, f64), String> {
    // Locate the single dac~ node (Slice-0 has exactly one).
    let dac = patch
        .nodes
        .iter()
        .find(|n| n.name == "dac~")
        .ok_or_else(|| "patch has no dac~ node".to_string())?;

    // For a given dac~ inlet, find the osc~ whose outlet connects to it and
    // return that osc~'s first (frequency) arg as a number.
    let freq_for_inlet = |inlet: usize| -> Result<f64, String> {
        let edge = patch
            .edges
            .iter()
            .find(|e| e.dst_node == dac.index && e.dst_inlet == inlet)
            .ok_or_else(|| format!("no connection into dac~ inlet {}", inlet))?;
        let src = patch
            .node(edge.src_node)
            .ok_or_else(|| format!("edge src node {} not found", edge.src_node))?;
        if src.name != "osc~" {
            return Err(format!(
                "dac~ inlet {} is driven by `{}`, expected `osc~` (Slice-0 scope)",
                inlet, src.name
            ));
        }
        src.args
            .first()
            .and_then(|a| a.as_num())
            .ok_or_else(|| format!("osc~ (node {}) has no numeric freq arg", edge.src_node))
    };

    let freq_l = freq_for_inlet(0)?; // dac~ inlet 0 = left
    let freq_r = freq_for_inlet(1)?; // dac~ inlet 1 = right
    Ok((freq_l, freq_r))
}

/// Build the Slice-0 module (`pdlang_render`) by PARSING `test-osc.pd` with
/// pdlang's own native parser and deriving the two oscillator frequencies and
/// their L/R routing from the parse — then delegating to
/// `build_module_from_patch`. This is the cycle-8 (G3 parser-half) wiring: the
/// frequencies are no longer the literals `440.0`/`880.0` but the parsed values.
///
/// Panics only on a parse/routing error for the embedded, known-good patch (a
/// programming error, not runtime input) — the gate parses this exact text.
pub fn build_slice0_module<'ctx>(ctx: &'ctx Context, name: &str) -> Module<'ctx> {
    let patch = pdparse::parse_patch(TEST_OSC_PD)
        .unwrap_or_else(|e| panic!("embedded test-osc.pd failed to parse: {}", e));
    let (freq_l, freq_r) =
        routing_from_patch(&patch).unwrap_or_else(|e| panic!("test-osc.pd routing: {}", e));
    build_module_from_patch(ctx, name, freq_l, freq_r)
}

/// Build the Slice-0 `pdlang_render` module for a stereo `osc~ → dac~` graph
/// with the two oscillator frequencies supplied (L = dac~ inlet 0, R = inlet 1).
/// The osc~ kernel math is byte-identical regardless of frequency — only the
/// phase-increment constant differs. Returns the module.
pub fn build_module_from_patch<'ctx>(
    ctx: &'ctx Context,
    name: &str,
    freq_l: f64,
    freq_r: f64,
) -> Module<'ctx> {
    let module = ctx.create_module(name);
    let builder = ctx.create_builder();

    let f32t = ctx.f32_type();
    let f64t = ctx.f64_type();
    let i32t = ctx.i32_type();
    let i64t = ctx.i64_type();
    let f32ptr = f32t.ptr_type(AddressSpace::default());
    let voidt = ctx.void_type();

    // llvm.fma.f32 intrinsic declaration — true fused multiply-add, matching
    // hvcc's fmaf (SLICE0-OSC-NOTES §2). Not an fmul+fadd.
    let fma_ty = f32t.fn_type(&[f32t.into(), f32t.into(), f32t.into()], false);
    let fma_fn = module.add_function("llvm.fma.f32", fma_ty, None);

    // void pdlang_render(float* out, double sr, i32 blockSize, i32 numBlocks)
    let fn_ty = voidt.fn_type(
        &[f32ptr.into(), f64t.into(), i32t.into(), i32t.into()],
        false,
    );
    let func = module.add_function("pdlang_render", fn_ty, Some(Linkage::External));

    let entry = ctx.append_basic_block(func, "entry");
    builder.position_at_end(entry);

    let out = func.get_nth_param(0).unwrap().into_pointer_value();
    let sr = func.get_nth_param(1).unwrap().into_float_value();
    let bs = func.get_nth_param(2).unwrap().into_int_value(); // i32
    let nblk = func.get_nth_param(3).unwrap().into_int_value(); // i32

    // --- phase increments: inc = (i32)(freq * 2^32 / sr), as uint32 ----------
    // Computed once in f64 then truncated to i32 (hvcc: (hv_int32_t)(f*(2^32/r))).
    // The frequencies come FROM THE PARSED PATCH (L = dac~ inlet 0, R = inlet 1).
    let two32 = f64t.const_float(4294967296.0);
    let inc440 = freq_to_inc(&builder, f64t, i32t, sr, two32, freq_l);
    let inc880 = freq_to_inc(&builder, f64t, i32t, sr, two32, freq_r);

    // --- mutable state: phase accumulators (uint32) in stack slots -----------
    let phase_l = builder.build_alloca(i32t, "phase_l").unwrap();
    let phase_r = builder.build_alloca(i32t, "phase_r").unwrap();
    builder.build_store(phase_l, i32t.const_zero()).unwrap();
    builder.build_store(phase_r, i32t.const_zero()).unwrap();

    // loop induction: sample-pair index is per (block, i-in-block). We iterate
    // block b in [0,nblk), and i in [0,bs); L sample at out[b*2*bs + i],
    // R sample at out[b*2*bs + bs + i]  (block-major, channel-major within block).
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
    let b_slot = builder.build_alloca(i64t, "b").unwrap();
    builder.build_store(b_slot, i64t.const_zero()).unwrap();
    builder.build_unconditional_branch(bcheck).unwrap();

    builder.position_at_end(bcheck);
    let b_cur = builder
        .build_load(b_slot, "b.cur")
        .unwrap()
        .into_int_value();
    let b_lt = builder
        .build_int_compare(IntPredicate::ULT, b_cur, nblk64, "b.lt")
        .unwrap();
    builder.build_conditional_branch(b_lt, bbody, bend).unwrap();

    builder.position_at_end(bbody);
    let block_base = builder.build_int_mul(b_cur, two_bs, "block_base").unwrap();

    // inner: for (i=0; i<bs; ++i)
    let icheck = ctx.append_basic_block(func, "i.check");
    let ibody = ctx.append_basic_block(func, "i.body");
    let iinc = ctx.append_basic_block(func, "i.inc");
    let iend = ctx.append_basic_block(func, "i.end");
    let i_slot = builder.build_alloca(i64t, "i").unwrap();
    builder.build_store(i_slot, i64t.const_zero()).unwrap();
    builder.build_unconditional_branch(icheck).unwrap();

    builder.position_at_end(icheck);
    let i_cur = builder
        .build_load(i_slot, "i.cur")
        .unwrap()
        .into_int_value();
    let i_lt = builder
        .build_int_compare(IntPredicate::ULT, i_cur, bs64, "i.lt")
        .unwrap();
    builder.build_conditional_branch(i_lt, ibody, iend).unwrap();

    builder.position_at_end(ibody);
    // L sample
    let sample_l = osc_sample(&module, &builder, fma_fn, f32t, i32t, phase_l, inc440);
    let idx_l = builder.build_int_add(block_base, i_cur, "idx_l").unwrap();
    store_at(&builder, f32t, out, idx_l, sample_l);
    // R sample
    let sample_r = osc_sample(&module, &builder, fma_fn, f32t, i32t, phase_r, inc880);
    let idx_r0 = builder.build_int_add(block_base, bs64, "idx_r0").unwrap();
    let idx_r = builder.build_int_add(idx_r0, i_cur, "idx_r").unwrap();
    store_at(&builder, f32t, out, idx_r, sample_r);
    builder.build_unconditional_branch(iinc).unwrap();

    builder.position_at_end(iinc);
    let i_next = builder
        .build_int_add(i_cur, i64t.const_int(1, false), "i.next")
        .unwrap();
    builder.build_store(i_slot, i_next).unwrap();
    builder.build_unconditional_branch(icheck).unwrap();

    builder.position_at_end(iend);
    builder.build_unconditional_branch(binc).unwrap();

    builder.position_at_end(binc);
    let b_next = builder
        .build_int_add(b_cur, i64t.const_int(1, false), "b.next")
        .unwrap();
    builder.build_store(b_slot, b_next).unwrap();
    builder.build_unconditional_branch(bcheck).unwrap();

    builder.position_at_end(bend);
    builder.build_return(None).unwrap();

    module
}

// ===========================================================================
// Cycle 10 (Phase 3 BREADTH) — the FIRST signal object beyond the osc~/dac~
// slice: `*~` (signal multiply). This is a SEPARATE lowering path from the
// osc~→dac~ one above; the osc~/dac~ codegen (`build_module_from_patch`) is
// untouched, so `test-osc.pd` stays byte-identical (C2). `*~` reuses the EXISTING
// osc~ kernel (`osc_sample`, byte-identical phasor+poly math) and the EXISTING
// plain `build_float_mul` (0 fast-math, the same multiply the osc~ kernel and
// `scale` already use) — NO new DSP kernel is invented.
// ===========================================================================

/// A resolved `osc~ → *~ scalar → dac~` chain, derived entirely from a parse.
/// `osc_freq` is the oscillator's frequency arg; `mul_scalar` is the `*~`
/// creation-arg (the scalar factor, e.g. `*~ 0.5`). This is the Phase-3 breadth
/// shape: one oscillator through one scalar signal-multiply into a (mono-source)
/// `dac~`. The resolver follows the parsed edges — it does not read literals
/// (C6): the two numbers come from `patch`.
#[derive(Debug, Clone, PartialEq)]
pub struct MulChain {
    pub osc_freq: f64,
    pub mul_scalar: f64,
}

/// Resolve an `osc~ → *~ <scalar> → dac~` chain from a parsed patch.
///
/// Walks the edges: find the `dac~`, find the `*~` object feeding any dac~
/// inlet, confirm that `*~` is fed by an `osc~`, and read the osc~'s numeric
/// frequency arg and the `*~`'s numeric scalar creation-arg. Scoped to the
/// cycle-10 breadth shape (a scalar-form `*~`, i.e. the `*~ 0.5` arg form a real
/// hvcc vector uses); a `*~` with no numeric creation arg (the two-signal-inlet
/// form) is a hard error here rather than a silent guess — that form is a later
/// step. Any missing/surprising endpoint is a hard error, never a silent default
/// (matches `routing_from_patch`'s honesty discipline).
pub fn mul_chain_from_patch(patch: &Patch) -> Result<MulChain, String> {
    let dac = patch
        .nodes
        .iter()
        .find(|n| n.name == "dac~")
        .ok_or_else(|| "patch has no dac~ node".to_string())?;

    // The object feeding dac~ (any inlet). For this shape it must be a `*~`.
    let into_dac = patch
        .edges
        .iter()
        .find(|e| e.dst_node == dac.index)
        .ok_or_else(|| "no connection into dac~".to_string())?;
    let mul = patch
        .node(into_dac.src_node)
        .ok_or_else(|| format!("edge src node {} not found", into_dac.src_node))?;
    if mul.name != "*~" {
        return Err(format!(
            "dac~ is driven by `{}`, expected `*~` (cycle-10 breadth scope)",
            mul.name
        ));
    }
    let mul_scalar = mul.args.first().and_then(|a| a.as_num()).ok_or_else(|| {
        format!(
            "*~ (node {}) has no numeric scalar creation arg (two-signal-inlet \
                 form is out of cycle-10 scope)",
            mul.index
        )
    })?;

    // The signal feeding the `*~`'s left (signal) inlet 0 must be an `osc~`.
    let into_mul = patch
        .edges
        .iter()
        .find(|e| e.dst_node == mul.index && e.dst_inlet == 0)
        .ok_or_else(|| format!("no connection into *~ (node {}) signal inlet 0", mul.index))?;
    let osc = patch
        .node(into_mul.src_node)
        .ok_or_else(|| format!("edge src node {} not found", into_mul.src_node))?;
    if osc.name != "osc~" {
        return Err(format!(
            "*~ inlet 0 is driven by `{}`, expected `osc~` (cycle-10 breadth scope)",
            osc.name
        ));
    }
    let osc_freq = osc
        .args
        .first()
        .and_then(|a| a.as_num())
        .ok_or_else(|| format!("osc~ (node {}) has no numeric freq arg", osc.index))?;

    Ok(MulChain {
        osc_freq,
        mul_scalar,
    })
}

/// Build the `pdlang_render` module for an `osc~ → *~ <scalar> → dac~` patch by
/// PARSING `text` and deriving the osc~ frequency and `*~` scalar from the parse
/// (`mul_chain_from_patch`), then delegating to `build_mul_module_from_chain`.
/// Panics on a parse/resolve error — callers pass the known-good breadth patch
/// (the gate / CLI validate real input before this).
pub fn build_mul_module_from_text<'ctx>(
    ctx: &'ctx Context,
    name: &str,
    text: &str,
) -> Module<'ctx> {
    let patch =
        pdparse::parse_patch(text).unwrap_or_else(|e| panic!("mul patch failed to parse: {}", e));
    let chain = mul_chain_from_patch(&patch).unwrap_or_else(|e| panic!("mul chain resolve: {}", e));
    build_mul_module_from_chain(ctx, name, chain.osc_freq, chain.mul_scalar)
}

/// Build the `pdlang_render` module for a stereo-out `osc~(freq) → *~ scalar →
/// dac~` graph. The oscillator is the EXISTING `osc_sample` kernel (byte-identical
/// phasor+poly math, two true FMAs, 0 fast-math); the `*~` is lowered as the
/// EXISTING plain `build_float_mul` of the osc~ sample by the scalar constant —
/// no fast-math flags (C2), no new kernel. Both dac~ inlets receive the SAME
/// multiplied signal (the hand-written breadth patch wires `*~` to dac~ inlets 0
/// and 1), so L and R are identical — matching hvcc's render of the same patch.
///
/// Output geometry is identical to the osc~/dac~ slice: stereo, block-major,
/// `[bs L][bs R]` within each block (see the module header + `render_driver.c`).
pub fn build_mul_module_from_chain<'ctx>(
    ctx: &'ctx Context,
    name: &str,
    osc_freq: f64,
    mul_scalar: f64,
) -> Module<'ctx> {
    let module = ctx.create_module(name);
    let builder = ctx.create_builder();

    let f32t = ctx.f32_type();
    let f64t = ctx.f64_type();
    let i32t = ctx.i32_type();
    let i64t = ctx.i64_type();
    let f32ptr = f32t.ptr_type(AddressSpace::default());
    let voidt = ctx.void_type();

    // llvm.fma.f32 — same true FMA the osc~ kernel uses (SLICE0-OSC-NOTES §2).
    let fma_ty = f32t.fn_type(&[f32t.into(), f32t.into(), f32t.into()], false);
    let fma_fn = module.add_function("llvm.fma.f32", fma_ty, None);

    // void pdlang_render(float* out, double sr, i32 blockSize, i32 numBlocks)
    let fn_ty = voidt.fn_type(
        &[f32ptr.into(), f64t.into(), i32t.into(), i32t.into()],
        false,
    );
    let func = module.add_function("pdlang_render", fn_ty, Some(Linkage::External));

    let entry = ctx.append_basic_block(func, "entry");
    builder.position_at_end(entry);

    let out = func.get_nth_param(0).unwrap().into_pointer_value();
    let sr = func.get_nth_param(1).unwrap().into_float_value();
    let bs = func.get_nth_param(2).unwrap().into_int_value();
    let nblk = func.get_nth_param(3).unwrap().into_int_value();

    // phase increment for the single oscillator (freq FROM THE PARSE).
    let two32 = f64t.const_float(4294967296.0);
    let inc = freq_to_inc(&builder, f64t, i32t, sr, two32, osc_freq);

    // the `*~` scalar factor, as an f32 constant (FROM THE PARSE).
    let scalar = f32t.const_float(mul_scalar);

    // one phase accumulator (single osc~).
    let phase = builder.build_alloca(i32t, "phase").unwrap();
    builder.build_store(phase, i32t.const_zero()).unwrap();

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
    let b_slot = builder.build_alloca(i64t, "b").unwrap();
    builder.build_store(b_slot, i64t.const_zero()).unwrap();
    builder.build_unconditional_branch(bcheck).unwrap();

    builder.position_at_end(bcheck);
    let b_cur = builder
        .build_load(b_slot, "b.cur")
        .unwrap()
        .into_int_value();
    let b_lt = builder
        .build_int_compare(IntPredicate::ULT, b_cur, nblk64, "b.lt")
        .unwrap();
    builder.build_conditional_branch(b_lt, bbody, bend).unwrap();

    builder.position_at_end(bbody);
    let block_base = builder.build_int_mul(b_cur, two_bs, "block_base").unwrap();

    // inner: for (i=0; i<bs; ++i)
    let icheck = ctx.append_basic_block(func, "i.check");
    let ibody = ctx.append_basic_block(func, "i.body");
    let iinc = ctx.append_basic_block(func, "i.inc");
    let iend = ctx.append_basic_block(func, "i.end");
    let i_slot = builder.build_alloca(i64t, "i").unwrap();
    builder.build_store(i_slot, i64t.const_zero()).unwrap();
    builder.build_unconditional_branch(icheck).unwrap();

    builder.position_at_end(icheck);
    let i_cur = builder
        .build_load(i_slot, "i.cur")
        .unwrap()
        .into_int_value();
    let i_lt = builder
        .build_int_compare(IntPredicate::ULT, i_cur, bs64, "i.lt")
        .unwrap();
    builder.build_conditional_branch(i_lt, ibody, iend).unwrap();

    builder.position_at_end(ibody);
    // osc~ sample (EXISTING kernel), then `*~`: multiply by the scalar via the
    // EXISTING plain float mul (0 fast-math, C2). The same multiplied value is
    // written to both dac~ inlets (L and R), as the patch wires it.
    let osc = osc_sample(&module, &builder, fma_fn, f32t, i32t, phase, inc);
    let prod = builder.build_float_mul(osc, scalar, "mul").unwrap();
    let idx_l = builder.build_int_add(block_base, i_cur, "idx_l").unwrap();
    store_at(&builder, f32t, out, idx_l, prod);
    let idx_r0 = builder.build_int_add(block_base, bs64, "idx_r0").unwrap();
    let idx_r = builder.build_int_add(idx_r0, i_cur, "idx_r").unwrap();
    store_at(&builder, f32t, out, idx_r, prod);
    builder.build_unconditional_branch(iinc).unwrap();

    builder.position_at_end(iinc);
    let i_next = builder
        .build_int_add(i_cur, i64t.const_int(1, false), "i.next")
        .unwrap();
    builder.build_store(i_slot, i_next).unwrap();
    builder.build_unconditional_branch(icheck).unwrap();

    builder.position_at_end(iend);
    builder.build_unconditional_branch(binc).unwrap();

    builder.position_at_end(binc);
    let b_next = builder
        .build_int_add(b_cur, i64t.const_int(1, false), "b.next")
        .unwrap();
    builder.build_store(b_slot, b_next).unwrap();
    builder.build_unconditional_branch(bcheck).unwrap();

    builder.position_at_end(bend);
    builder.build_return(None).unwrap();

    module
}

/// inc = (i32)(freq * (2^32 / sr)), computed in f64 then truncated — matches
/// hvcc `o->step.s = (hv_int32_t)(f*(HV_PHASOR_2_32/r))`.
fn freq_to_inc<'ctx>(
    builder: &Builder<'ctx>,
    f64t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    sr: FloatValue<'ctx>,
    two32: FloatValue<'ctx>,
    freq: f64,
) -> IntValue<'ctx> {
    let scale = builder.build_float_div(two32, sr, "two32_over_sr").unwrap();
    let f = f64t.const_float(freq);
    let prod = builder.build_float_mul(f, scale, "freq_scaled").unwrap();
    // C cast double->int32 is truncation toward zero (fptosi).
    builder
        .build_float_to_signed_int(prod, i32t, "inc")
        .unwrap()
}

/// Emit one sample of a phasor+polynomial oscillator, advancing `phase_ptr`.
/// Returns the f32 sample value. Reproduces hvcc exactly (SLICE0-OSC-NOTES §1-2).
fn osc_sample<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    fma_fn: inkwell::values::FunctionValue<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    phase_ptr: PointerValue<'ctx>,
    inc: IntValue<'ctx>,
) -> FloatValue<'ctx> {
    // phasor: p = bitcast<f32>((phase>>9)|0x3F800000) - 1.0
    let phase = builder
        .build_load(phase_ptr, "phase")
        .unwrap()
        .into_int_value();
    let shifted = builder
        .build_right_shift(phase, i32t.const_int(9, false), false, "phase_sh")
        .unwrap();
    let ored = builder
        .build_or(shifted, i32t.const_int(0x3F80_0000, false), "phase_or")
        .unwrap();
    let as_f32 = builder
        .build_bitcast(ored, f32t, "phase_f")
        .unwrap()
        .into_float_value();
    let p = builder
        .build_float_sub(as_f32, f32t.const_float(1.0), "p")
        .unwrap();
    // advance: phase += inc (i32 add, wraps mod 2^32 == uint32 wrap)
    let phase_next = builder.build_int_add(phase, inc, "phase_next").unwrap();
    builder.build_store(phase_ptr, phase_next).unwrap();

    // y = |p - 0.5| - 0.25
    let pm = builder
        .build_float_sub(p, f32t.const_float(0.5), "pm")
        .unwrap();
    let absf = fabs_f32(module, builder, f32t, pm);
    let y = builder
        .build_float_sub(absf, f32t.const_float(0.25), "y")
        .unwrap();
    // x = y * 2*pi
    let x = builder
        .build_float_mul(y, f32t.const_float(TWO_PI), "x")
        .unwrap();
    // x2 = x*x ; x3 = x*x2 ; x5 = x3*x2
    let x2 = builder.build_float_mul(x, x, "x2").unwrap();
    let x3 = builder.build_float_mul(x, x2, "x3").unwrap();
    let x5 = builder.build_float_mul(x3, x2, "x5").unwrap();
    // s = fma(x3, c3, x) ; s = fma(x5, c5, s)   -- true FMAs (llvm.fma.f32)
    let c3 = f32t.const_float(C3);
    let c5 = f32t.const_float(C5);
    let s1 = builder
        .build_call(fma_fn, &[x3.into(), c3.into(), x.into()], "s1")
        .unwrap()
        .try_as_basic_value()
        .left()
        .unwrap()
        .into_float_value();
    let s2 = builder
        .build_call(fma_fn, &[x5.into(), c5.into(), s1.into()], "s2")
        .unwrap()
        .try_as_basic_value()
        .left()
        .unwrap()
        .into_float_value();
    s2
}

/// fabsf via llvm.fabs.f32 — matches hvcc's `fabsf` (SLICE0-OSC-NOTES §2).
fn fabs_f32<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    v: FloatValue<'ctx>,
) -> FloatValue<'ctx> {
    let fabs_fn = module.get_function("llvm.fabs.f32").unwrap_or_else(|| {
        let ty = f32t.fn_type(&[f32t.into()], false);
        module.add_function("llvm.fabs.f32", ty, None)
    });
    builder
        .build_call(fabs_fn, &[v.into()], "absf")
        .unwrap()
        .try_as_basic_value()
        .left()
        .unwrap()
        .into_float_value()
}

/// store `val` to `base[idx]` (f32).
fn store_at<'ctx>(
    builder: &Builder<'ctx>,
    _f32t: inkwell::types::FloatType<'ctx>,
    base: PointerValue<'ctx>,
    idx: IntValue<'ctx>,
    val: FloatValue<'ctx>,
) {
    let gep = unsafe { builder.build_gep(base, &[idx], "gep").unwrap() };
    builder.build_store(gep, val).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cycle-10 breadth patch: a minimal hand-written `osc~ 440 → *~ 0.5 →
    /// dac~` (both dac~ inlets fed by the `*~`). hvcc compiles the SAME patch as
    /// the parity reference (see the fragment / evidence). The authoritative copy
    /// is written to `$KIROCREW_SCRATCH` by the harness; embedded here so the unit
    /// test needs no external file and the parser is exercised on the real text.
    const TEST_MUL_PD: &str = "#N canvas 0 0 300 200 10;\n\
        #X obj 23 21 osc~ 440;\n\
        #X obj 23 51 *~ 0.5;\n\
        #X obj 23 81 dac~;\n\
        #X connect 0 0 1 0;\n\
        #X connect 1 0 2 0;\n\
        #X connect 1 0 2 1;\n";

    /// `*~` is recognised by the parser as a lowerable `NodeKind::Object` with
    /// its scalar creation arg — not a placeholder — and the chain resolver
    /// derives both the osc~ freq and the `*~` scalar FROM THE PARSE (C6: the two
    /// numbers come from the patch, not literals).
    #[test]
    fn mul_chain_resolves_from_parse() {
        let patch = pdparse::parse_patch(TEST_MUL_PD).expect("mul patch must parse");
        // the `*~` node is a lowerable Object carrying its scalar arg.
        let mul = patch
            .nodes
            .iter()
            .find(|n| n.name == "*~")
            .expect("*~ node");
        assert_eq!(
            mul.kind,
            pdparse::NodeKind::Object,
            "*~ is a lowerable Object"
        );
        assert_eq!(
            mul.args,
            vec![pdparse::Arg::Num(0.5)],
            "*~ carries its scalar"
        );

        let chain = mul_chain_from_patch(&patch).expect("chain must resolve");
        assert_eq!(chain.osc_freq, 440.0);
        assert_eq!(chain.mul_scalar, 0.5);
    }

    /// The `*~` module builds valid LLVM IR (verifier-clean) and defines the
    /// `pdlang_render` entry the shims call (void(float*, double, i32, i32)).
    #[test]
    fn mul_module_verifies_and_defines_render() {
        let ctx = Context::create();
        let module = build_mul_module_from_text(&ctx, "test_mul", TEST_MUL_PD);
        assert!(
            module.verify().is_ok(),
            "mul module invalid IR: {:?}",
            module.verify().err().map(|e| e.to_string())
        );
        let f = module
            .get_function("pdlang_render")
            .expect("pdlang_render must be defined");
        assert_eq!(f.count_params(), 4);
    }

    /// C2: the `*~` path carries ZERO fast-math flags — the multiply is the plain
    /// `build_float_mul`, and the osc~ kernel is the existing one (true FMA, no
    /// fast-math). Mirrors `slice0_has_no_fast_math` for the new breadth object.
    #[test]
    fn mul_module_has_no_fast_math() {
        let ctx = Context::create();
        let module = build_mul_module_from_text(&ctx, "test_mul_c2", TEST_MUL_PD);
        let ir = module.print_to_string().to_string();
        for flag in ["fast", "reassoc", "contract", "afn", "nnan", "ninf"] {
            assert!(
                !ir.contains(flag),
                "C2 violation: fast-math flag `{}` in *~ IR",
                flag
            );
        }
        // the osc~ kernel inside the chain still uses a true FMA, and the `*~`
        // lowers to a plain fmul (no fast-math).
        assert!(
            ir.contains("llvm.fma.f32"),
            "osc~ must use true llvm.fma.f32"
        );
        assert!(ir.contains("fmul float"), "*~ must lower to a plain fmul");
    }

    /// The scalar is LIVE in codegen (C6 negative control): changing the `*~`
    /// scalar MUST change the emitted IR. If the scalar were ignored this would
    /// wrongly stay identical.
    #[test]
    fn mul_scalar_is_live_in_codegen() {
        let ctx = Context::create();
        let half = build_mul_module_from_chain(&ctx, "m", 440.0, 0.5)
            .print_to_string()
            .to_string();
        let quarter = build_mul_module_from_chain(&ctx, "m", 440.0, 0.25)
            .print_to_string()
            .to_string();
        assert_ne!(
            half, quarter,
            "changing the *~ scalar must change the IR (scalar is live)"
        );
    }

    /// A `*~` with no numeric scalar arg (the two-signal-inlet form) is an honest
    /// hard error in cycle-10 scope, never a silent guess (C6).
    #[test]
    fn mul_two_signal_form_is_out_of_scope_error() {
        // osc~ 440 -> *~ (no arg), second inlet left unfed.
        let pd = "#N canvas 0 0 300 200 10;\n\
            #X obj 23 21 osc~ 440;\n\
            #X obj 23 51 *~;\n\
            #X obj 23 81 dac~;\n\
            #X connect 0 0 1 0;\n\
            #X connect 1 0 2 0;\n";
        let patch = pdparse::parse_patch(pd).expect("parses");
        let err = mul_chain_from_patch(&patch).unwrap_err();
        assert!(err.contains("no numeric scalar"), "{}", err);
    }

    /// Regression anchor (C2): the osc~/dac~ `test-osc.pd` path is UNTOUCHED by
    /// the `*~` addition, so its emitted IR stays byte-identical to the hand-built
    /// 440/880 graph — exactly as before cycle 10.
    #[test]
    fn test_osc_ir_unchanged_by_mul_addition() {
        let ctx = Context::create();
        let parsed = build_slice0_module(&ctx, "m").print_to_string().to_string();
        let direct = build_module_from_patch(&ctx, "m", 440.0, 880.0)
            .print_to_string()
            .to_string();
        assert_eq!(parsed, direct, "test-osc.pd IR must stay byte-identical");
    }
}
