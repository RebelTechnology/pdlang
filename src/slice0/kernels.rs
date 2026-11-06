//! Parameter info, `osc~` / `phasor~` kernels and the scalar maths helpers the lowering emits.

use super::*;

/// Cycle 58 (B60 step 3): the descriptor function. hvcc's `getParameterInfo(index, info)`
/// (quotes [G4] [H1]) with the same field prefix {name, hash, type, min, max, default} and two
/// more strings {raw, type}; entries 0..k = hvcc's extern receivers in its order, then the out
/// parameters, then the out events (hvcc lists those only in its header enums, [G5]). Returns
/// the number of entries; `info == NULL` only counts; an index out of range fills hvcc's
/// "invalid parameter index" entry.
pub(super) fn build_param_info<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    ps: &[crate::control::HostParam],
) {
    let c = module.get_context();
    let i32t = c.i32_type();
    let f32t = c.f32_type();
    let ptrt = c.ptr_type(AddressSpace::default());
    let st = c.struct_type(
        &[
            ptrt.into(),
            i32t.into(),
            i32t.into(),
            f32t.into(),
            f32t.into(),
            f32t.into(),
            ptrt.into(),
            ptrt.into(),
        ],
        false,
    );
    let fty = i32t.fn_type(&[i32t.into(), ptrt.into()], false);
    let f = module.add_function("pdlang_param_info", fty, Some(Linkage::External));
    let idx = f.get_nth_param(0).unwrap().into_int_value();
    let info = f.get_nth_param(1).unwrap().into_pointer_value();
    let count = i32t.const_int(ps.len() as u64, false);
    let entry = c.append_basic_block(f, "entry");
    let bfill = c.append_basic_block(f, "fill");
    let bnull = c.append_basic_block(f, "null");
    builder.position_at_end(entry);
    let isnull = builder.build_is_null(info, "isnull").unwrap();
    builder
        .build_conditional_branch(isnull, bnull, bfill)
        .unwrap();
    builder.position_at_end(bnull);
    builder.build_return(Some(&count)).unwrap();
    builder.position_at_end(bfill);
    let bdef = c.append_basic_block(f, "invalid");
    let cases: Vec<_> = (0..ps.len())
        .map(|i| {
            (
                i32t.const_int(i as u64, false),
                c.append_basic_block(f, "p"),
            )
        })
        .collect();
    builder.build_switch(idx, bdef, &cases).unwrap();
    let store = |name: &str, hash: u32, ty: u32, v: [f32; 3], raw: &str, vt: &str, tag: &str| {
        let s = |s: &str, nm: &str| {
            builder
                .build_global_string_ptr(s, nm)
                .unwrap()
                .as_pointer_value()
        };
        let fields: [inkwell::values::BasicValueEnum; 8] = [
            s(name, &format!("pi.{}.name", tag)).into(),
            i32t.const_int(hash as u64, false).into(),
            i32t.const_int(ty as u64, false).into(),
            f32t.const_float(v[0] as f64).into(),
            f32t.const_float(v[1] as f64).into(),
            f32t.const_float(v[2] as f64).into(),
            s(raw, &format!("pi.{}.raw", tag)).into(),
            s(vt, &format!("pi.{}.type", tag)).into(),
        ];
        for (k, x) in fields.iter().enumerate() {
            let p = builder
                .build_struct_gep(st, info, k as u32, "pi.f")
                .unwrap();
            builder.build_store(p, *x).unwrap();
        }
        builder.build_return(Some(&count)).unwrap();
    };
    for (i, (_, bb)) in cases.iter().enumerate() {
        builder.position_at_end(*bb);
        let p = &ps[i];
        store(
            &p.name,
            p.hash,
            p.ptype,
            [p.min, p.max, p.def],
            &p.raw,
            &p.vtype,
            &i.to_string(),
        );
    }
    builder.position_at_end(bdef);
    store("invalid parameter index", 0, 0, [0.0; 3], "", "", "x");
}

/// Build the `pdlang_render` module for a patch given as TEXT, by parsing it and
/// driving the single graph-walking pass (`build_module_from_graph`). Panics on a
/// parse/resolve error — callers pass a known-good in-scope patch (the gate / CLI
/// validate real input before this). This is the one entry the `*~` CLI
/// subcommands use.
pub fn build_module_from_text<'ctx>(ctx: &'ctx Context, name: &str, text: &str) -> Module<'ctx> {
    let patch =
        pdparse::parse_patch(text).unwrap_or_else(|e| panic!("patch failed to parse: {}", e));
    build_module_from_graph(ctx, name, &patch)
        .unwrap_or_else(|e| panic!("graph lowering failed: {}", e))
}

/// A numeric creation arg / message float as hvcc's C sees it (B27,
/// docs/DESIGN-args.md): hvcc prints `f"{float(text)}f"` (Python's shortest
/// repr) and the C compiler rounds that DECIMAL once to binary32. Every site that
/// turns an `Arg::Num` into f32 math goes through this, never `as f32` on the f64.
pub(super) fn arg_f32(v: f64) -> f32 {
    crate::control::c_float_literal(v)
}

/// Cycle 42 (B38): does `osc~` node `node` have a SIGNAL edge into its
/// frequency inlet 0 (hvcc's `__phasor~f` form, HLangPhasor.reduce)? A source
/// whose class name ends in `~` carries a signal (the same test the osc~
/// refusal used since cycle 36).
pub(super) fn osc_signal_driven(patch: &pdparse::Patch, node: usize) -> bool {
    patch.node(node).map(|n| n.name == "osc~").unwrap_or(false)
        && patch.edges.iter().any(|e| {
            e.dst_node == node
                && e.dst_inlet == 0
                && patch
                    .node(e.src_node)
                    .map(|n| n.name.ends_with('~'))
                    .unwrap_or(false)
        })
}

/// inc = (i32)(freq * (2^32 / sr)), computed in f64 then truncated — matches
/// hvcc `o->step.s = (hv_int32_t)(f*(HV_PHASOR_2_32/r))`.
pub(super) fn freq_to_inc<'ctx>(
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
pub(super) fn osc_sample<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    fma_fn: inkwell::values::FunctionValue<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    phase_ptr: PointerValue<'ctx>,
    inc: IntValue<'ctx>,
) -> FloatValue<'ctx> {
    // Cycle 105 (B105 step 2): under -fcompat=pd the module carries Pd's table (`PD_COSTAB`) and
    // every osc~ reads it: out = Pd's lerp at the phase, then phase += inc (Pd's d_osc.h order).
    if module.get_global(PD_COSTAB).is_some() {
        let phase = builder
            .build_load(i32t, phase_ptr, "pdosc_phase")
            .unwrap()
            .into_int_value();
        let out = pd_osc_out(module, builder, f32t, i32t, phase);
        let next = builder.build_int_add(phase, inc, "pdosc_next").unwrap();
        builder.build_store(phase_ptr, next).unwrap();
        return out;
    }
    // phasor: p = bitcast<f32>((phase>>9)|0x3F800000) - 1.0
    let phase = builder
        .build_load(i32t, phase_ptr, "phase")
        .unwrap()
        .into_int_value();
    let shifted = builder
        .build_right_shift(phase, i32t.const_int(9, false), false, "phase_sh")
        .unwrap();
    let ored = builder
        .build_or(shifted, i32t.const_int(0x3F80_0000, false), "phase_or")
        .unwrap();
    let as_f32 = builder
        .build_bit_cast(ored, f32t, "phase_f")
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
        .basic()
        .unwrap()
        .into_float_value();
    let s2 = builder
        .build_call(fma_fn, &[x5.into(), c5.into(), s1.into()], "s2")
        .unwrap()
        .try_as_basic_value()
        .basic()
        .unwrap()
        .into_float_value();
    s2
}

/// Emit one sample of a standalone `phasor~` (hvcc `__hv_phasor_k_f`,
/// `HV_SIMD_NONE`): `out = bitcast<f32>((phase>>9)|0x3F800000) - 1.0f;
/// phase += inc;` — output BEFORE advance, i32 add wrapping mod 2^32 like the
/// C `hv_uint32_t += hv_int32_t`. Deliberately a SEPARATE emitter from
/// `osc_sample` (same bit-trick, but factoring it out would rename/reorder
/// osc~'s SSA values and break test-osc.pd byte-identity — D41). The value
/// names carry a `ph_` prefix so a phasor~ ramp is distinguishable in the IR.
/// No polynomial, no fma, 0 fast-math (C2).
pub(super) fn phasor_sample<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    phase_ptr: PointerValue<'ctx>,
    inc: IntValue<'ctx>,
) -> FloatValue<'ctx> {
    let phase = builder
        .build_load(i32t, phase_ptr, "ph_phase")
        .unwrap()
        .into_int_value();
    let shifted = builder
        .build_right_shift(phase, i32t.const_int(9, false), false, "ph_sh")
        .unwrap();
    let ored = builder
        .build_or(shifted, i32t.const_int(0x3F80_0000, false), "ph_or")
        .unwrap();
    let as_f32 = builder
        .build_bit_cast(ored, f32t, "ph_f")
        .unwrap()
        .into_float_value();
    let out = builder
        .build_float_sub(as_f32, f32t.const_float(1.0), "ph_out")
        .unwrap();
    let next = builder.build_int_add(phase, inc, "ph_next").unwrap();
    builder.build_store(phase_ptr, next).unwrap();
    out
}

/// Cycle 104 (B105 step 1, docs/DESIGN-compat.md): one sample of a `phasor~` with Pd 0.56's
/// output rounding (`d_osc.c:106`, `tf.tf_d - UNITBIT32` stored to a float): the uint32 phase
/// is a fraction on the 2^-32 grid, and `out = (float)phase * 2^-32` is that fraction rounded to
/// the NEAREST float (uitofp, ties to even; the scale is exact), which can be 1.0f. Output
/// before the advance, `phase += inc` wrapping mod 2^32, as hvcc's form. `pd == false` is
/// exactly [`phasor_sample`] (hvcc's truncated top 23 bits).
pub(super) fn phasor_sample_mode<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    phase_ptr: PointerValue<'ctx>,
    inc: IntValue<'ctx>,
    pd: bool,
) -> FloatValue<'ctx> {
    if !pd {
        return phasor_sample(builder, f32t, i32t, phase_ptr, inc);
    }
    let phase = builder
        .build_load(i32t, phase_ptr, "pdph_phase")
        .unwrap()
        .into_int_value();
    let out = pd_phase_out(builder, f32t, phase);
    let next = builder.build_int_add(phase, inc, "pdph_next").unwrap();
    builder.build_store(phase_ptr, next).unwrap();
    out
}

/// Cycle 104: Pd's phasor~ output from a uint32 phase: `(float)phase * 2^-32` (round to nearest).
pub(super) fn pd_phase_out<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    phase: IntValue<'ctx>,
) -> FloatValue<'ctx> {
    let pf = builder
        .build_unsigned_int_to_float(phase, f32t, "pdph_uf")
        .unwrap();
    builder
        .build_float_mul(pf, f32t.const_float(2.0f64.powi(-32)), "pdph_out")
        .unwrap()
}

/// Cycle 105 (B105 step 2, docs/DESIGN-compat.md "Step 2"): the name of Pd's cosine table
/// global. It is emitted only under `-fcompat=pd` in a module whose patch has an `osc~` or a
/// `cos~` (`build.rs`), so its presence in the module is what selects Pd's table kernels in
/// [`osc_sample`] and the `cos~` lowering; an hvcc-mode module never declares it.
pub(super) const PD_COSTAB: &str = "pdlang.pd_costab";

/// Pd 0.56's `COSTABLESIZE` (`d_osc.c:51`).
pub(super) const PD_COSTABSIZE: usize = 2048;

/// Pd 0.56's cosine table (`d_osc.c:182-193`): `COSTABLESIZE + 1` floats
/// `cos(2*M_PI*i / (double)COSTABLESIZE)` computed in double and stored to float, then exact
/// 1 / 0 / -1 at the quarter points (indices 0, 512, 1024, 1536, 2048).
pub(super) fn pd_cos_table_values() -> Vec<f32> {
    let n = PD_COSTABSIZE;
    let mut t: Vec<f32> = (0..=n)
        .map(|i| (2.0 * std::f64::consts::PI * i as f64 / n as f64).cos() as f32)
        .collect();
    t[0] = 1.0;
    t[n] = 1.0;
    t[n / 4] = 0.0;
    t[3 * n / 4] = 0.0;
    t[n / 2] = -1.0;
    t
}

/// Cycle 105: add Pd's table to `module` once (a private constant `[2049 x float]`, rodata).
pub(super) fn emit_pd_cos_table(module: &Module<'_>) {
    if module.get_global(PD_COSTAB).is_some() {
        return;
    }
    let f32t = module.get_context().f32_type();
    let vals: Vec<FloatValue> = pd_cos_table_values()
        .iter()
        .map(|v| f32t.const_float(*v as f64))
        .collect();
    let arr = f32t.array_type(vals.len() as u32);
    let g = module.add_global(arr, Some(AddressSpace::default()), PD_COSTAB);
    g.set_initializer(&f32t.const_array(&vals));
    g.set_constant(true);
    g.set_linkage(Linkage::Private);
    g.set_unnamed_addr(true);
    g.set_alignment(4);
}

/// Cycle 105: Pd's linear interpolation in its cosine table at integer index `idx` (0..2047)
/// and fraction `frac` in [0, 1): `f1 + frac * (f2 - f1)` in float, unfused, as `d_osc.h`
/// (`*out++ = f1 + frac * (f2 - f1)`). No fast-math (C2).
fn pd_tab_lerp<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    idx: IntValue<'ctx>,
    frac: FloatValue<'ctx>,
) -> FloatValue<'ctx> {
    let g = module
        .get_global(PD_COSTAB)
        .expect("pd cos table is emitted before its readers");
    let arr = f32t.array_type((PD_COSTABSIZE + 1) as u32);
    let base = g.as_pointer_value();
    let load = |ix: IntValue<'ctx>, nm: &str| -> FloatValue<'ctx> {
        let p = unsafe {
            builder
                .build_in_bounds_gep(arr, base, &[i32t.const_zero(), ix], &format!("{}p", nm))
                .unwrap()
        };
        builder.build_load(f32t, p, nm).unwrap().into_float_value()
    };
    let f1 = load(idx, "pdtab_f1");
    let idx1 = builder
        .build_int_add(idx, i32t.const_int(1, false), "pdtab_i1")
        .unwrap();
    let f2 = load(idx1, "pdtab_f2");
    let d = builder.build_float_sub(f2, f1, "pdtab_d").unwrap();
    let m = builder.build_float_mul(frac, d, "pdtab_m").unwrap();
    builder.build_float_add(f1, m, "pdtab_out").unwrap()
}

/// Cycle 105: Pd's `osc~` output for pdlang's uint32 phase (a fraction of a cycle on the 2^-32
/// grid): table index = the top 11 bits, fraction = the low 21 bits * 2^-21 (exact in float).
/// Pd keeps a finer phase (2^-32 table units); the difference is below 2^-21 table units.
pub(super) fn pd_osc_out<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    phase: IntValue<'ctx>,
) -> FloatValue<'ctx> {
    let idx = builder
        .build_right_shift(phase, i32t.const_int(21, false), false, "pdosc_idx")
        .unwrap();
    let lo = builder
        .build_and(phase, i32t.const_int(0x1F_FFFF, false), "pdosc_lo")
        .unwrap();
    let lof = builder
        .build_unsigned_int_to_float(lo, f32t, "pdosc_lof")
        .unwrap();
    let frac = builder
        .build_float_mul(lof, f32t.const_float(2.0f64.powi(-21)), "pdosc_frac")
        .unwrap();
    pd_tab_lerp(module, builder, f32t, i32t, idx, frac)
}

/// Cycle 105: Pd's `cos~` of one input sample (`d_osc.h` COSPERF): `t = in * 2048.f`, index =
/// floor(t) mod 2048, fraction = t - floor(t), then the table lerp. floor without a libm call:
/// `i = fptosi.sat(t)`, minus one when `(float)i > t`. Pd's own index is only defined while
/// |t| < 2^19 (its 3*2^19 offset); pdlang's while |t| < 2^24.
pub(super) fn pd_cos_out<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    x: FloatValue<'ctx>,
) -> FloatValue<'ctx> {
    let t = builder
        .build_float_mul(x, f32t.const_float(PD_COSTABSIZE as f64), "pdcos_t")
        .unwrap();
    let sat = module
        .get_function("llvm.fptosi.sat.i32.f32")
        .unwrap_or_else(|| {
            let ty = i32t.fn_type(&[f32t.into()], false);
            module.add_function("llvm.fptosi.sat.i32.f32", ty, None)
        });
    let i0 = builder
        .build_call(sat, &[t.into()], "pdcos_i0")
        .unwrap()
        .try_as_basic_value()
        .basic()
        .unwrap()
        .into_int_value();
    let f0 = builder
        .build_signed_int_to_float(i0, f32t, "pdcos_f0")
        .unwrap();
    let above = builder
        .build_float_compare(inkwell::FloatPredicate::OGT, f0, t, "pdcos_above")
        .unwrap();
    let im1 = builder
        .build_int_sub(i0, i32t.const_int(1, false), "pdcos_im1")
        .unwrap();
    let i = builder
        .build_select(above, im1, i0, "pdcos_i")
        .unwrap()
        .into_int_value();
    let fi = builder
        .build_signed_int_to_float(i, f32t, "pdcos_fi")
        .unwrap();
    let frac = builder.build_float_sub(t, fi, "pdcos_frac").unwrap();
    let idx = builder
        .build_and(i, i32t.const_int((PD_COSTABSIZE - 1) as u64, false), "pdcos_idx")
        .unwrap();
    pd_tab_lerp(module, builder, f32t, i32t, idx, frac)
}

/// Cycle 104: `llvm.rint.f32` (round to nearest, ties to even, in the default rounding mode),
/// declared lazily so a module without a pd-mode phasor~ declares nothing new.
pub(super) fn rint_f32<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    v: FloatValue<'ctx>,
    name: &str,
) -> FloatValue<'ctx> {
    let func = module.get_function("llvm.rint.f32").unwrap_or_else(|| {
        let ty = f32t.fn_type(&[f32t.into()], false);
        module.add_function("llvm.rint.f32", ty, None)
    });
    builder
        .build_call(func, &[v.into()], name)
        .unwrap()
        .try_as_basic_value()
        .basic()
        .unwrap()
        .into_float_value()
}

/// Cycle 104: Pd's per-sample phase step `conv = (float)(1./sr)` scaled to the 2^-32 grid:
/// `(float)(1/sr) * 2^32` as an f32 (exact: a power-of-two scale), so `in * c` is exactly Pd's
/// float32 product `in * conv` times 2^32 (`d_osc.c:105,116`).
pub(super) fn pd_conv32<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    sr: FloatValue<'ctx>,
) -> FloatValue<'ctx> {
    let one_over = builder
        .build_float_div(sr.get_type().const_float(1.0), sr, "pd_inv_sr")
        .unwrap();
    let conv = builder
        .build_float_trunc(one_over, f32t, "pd_conv")
        .unwrap();
    builder
        .build_float_mul(conv, f32t.const_float(4294967296.0), "pd_conv32")
        .unwrap()
}

/// Cycle 104: a step on the 2^-32 grid from `x = in * conv * 2^32` (f32), as Pd's double add
/// `dphase += in * conv` rounds it: to the NEAREST unit, ties to even (`llvm.rint.f32`). A tie
/// (only when |in * conv| < 2^-9) rounds the SUM to even in Pd; with the phase even (it starts at
/// 0 and an even phase plus an even step stays even) that is the same; docs/DESIGN-compat.md.
/// `wide`: convert through i64 and wrap mod 2^32 (any frequency; init / message time), else a
/// direct i32 conversion (the per-sample signal-rate form, defined for |f| < sr/2 as hvcc's).
pub(super) fn pd_step<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    x: FloatValue<'ctx>,
    wide: bool,
) -> IntValue<'ctx> {
    let r = rint_f32(module, builder, f32t, x, "pd_step_r");
    if wide {
        let i64t = i32t.get_context().i64_type();
        let w = builder
            .build_float_to_signed_int(r, i64t, "pd_step_w")
            .unwrap();
        builder.build_int_truncate(w, i32t, "pd_inc").unwrap()
    } else {
        builder
            .build_float_to_signed_int(r, i32t, "pd_step")
            .unwrap()
    }
}

/// Cycle 104: the pd-mode increment of a constant or message-driven `phasor~` at frequency `f`
/// (f32, as Pd stores it): `rint((float)(f * (float)(1/sr)) * 2^32)` mod 2^32.
pub(super) fn freq_to_inc_pd<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    sr: FloatValue<'ctx>,
    f: FloatValue<'ctx>,
) -> IntValue<'ctx> {
    let c = pd_conv32(builder, f32t, sr);
    let x = builder.build_float_mul(f, c, "pd_fx").unwrap();
    pd_step(module, builder, f32t, i32t, x, true)
}

/// Emit a call to a two-operand f32 LLVM intrinsic (`llvm.maxnum.f32` /
/// `llvm.minnum.f32`), declaring it lazily the same way `llvm.fma.f32` /
/// `llvm.fabs.f32` are declared. Used to lower `max~`/`min~` to the exact LLVM
/// equivalent of hvcc's `fmaxf`/`fminf` (C1) — a real intrinsic call, NOT an
/// `fcmp`+`select`. No fast-math flags (C2).
pub(super) fn build_fp_binop_intrinsic<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    intrinsic: &str,
    a: FloatValue<'ctx>,
    b: FloatValue<'ctx>,
    name: &str,
) -> FloatValue<'ctx> {
    let func = module.get_function(intrinsic).unwrap_or_else(|| {
        let ty = f32t.fn_type(&[f32t.into(), f32t.into()], false);
        module.add_function(intrinsic, ty, None)
    });
    builder
        .build_call(func, &[a.into(), b.into()], name)
        .unwrap()
        .try_as_basic_value()
        .basic()
        .unwrap()
        .into_float_value()
}

/// floorf via llvm.floor.f32 — matches hvcc's `__hv_floor_f` → `hv_floor_f` →
/// `floorf` (HV_SIMD_NONE). Declared lazily, exactly like `llvm.fabs.f32`, so a
/// module with no wrap~ declares nothing new (test-osc.pd IR byte-identical).
pub(super) fn floor_f32<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    v: FloatValue<'ctx>,
) -> FloatValue<'ctx> {
    let floor_fn = module.get_function("llvm.floor.f32").unwrap_or_else(|| {
        let ty = f32t.fn_type(&[f32t.into()], false);
        module.add_function("llvm.floor.f32", ty, None)
    });
    builder
        .build_call(floor_fn, &[v.into()], "floor")
        .unwrap()
        .try_as_basic_value()
        .basic()
        .unwrap()
        .into_float_value()
}

/// fabsf via llvm.fabs.f32 — matches hvcc's `fabsf` (SLICE0-OSC-NOTES §2).
pub(super) fn fabs_f32<'ctx>(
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
        .basic()
        .unwrap()
        .into_float_value()
}

/// A unary f32 intrinsic call (cycle 27, `Signal::Unary`): `llvm.fabs.f32` /
/// `llvm.exp.f32` / `llvm.sqrt.f32`, declared lazily (a module without the
/// object declares nothing new, so existing IR is byte-identical). No flags.
pub(super) fn unary_f32<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    intrinsic: &str,
    v: FloatValue<'ctx>,
) -> FloatValue<'ctx> {
    let func = module.get_function(intrinsic).unwrap_or_else(|| {
        let ty = f32t.fn_type(&[f32t.into()], false);
        module.add_function(intrinsic, ty, None)
    });
    builder
        .build_call(func, &[v.into()], "unop")
        .unwrap()
        .try_as_basic_value()
        .basic()
        .unwrap()
        .into_float_value()
}

/// hvcc's C literal `1.442695040888963f` (HvMath.h:101) rounded once to
/// binary32 = 0x3FB8AA3B (the `log2_family_ir_shape` test parses the literal).
pub(super) const LOG2_K: f32 = f32::from_bits(0x3FB8_AA3B);

/// hvcc's `__log2~f` HV_SIMD_NONE (cycle 41, B33, docs/DESIGN-log2.md §3):
/// `1.442695040888963f * logf(x)`. A call to the external libm `logf` (the
/// target libc resolves it at link time: glibc native, wasi-libc wasm, newlib
/// thumbv7em), marked `nobuiltin` at the call site so LLVM neither constant-
/// folds it with the host's math, nor vectorises it through a veclib, nor
/// rewrites it to `llvm.log.f32`; then ONE plain `fmul` by the binary32
/// constant 0x3FB8AA3B, constant first as in the C. No fast-math flag (C2).
pub(super) fn log2_f32<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    v: FloatValue<'ctx>,
) -> FloatValue<'ctx> {
    let func = module.get_function("logf").unwrap_or_else(|| {
        let ty = f32t.fn_type(&[f32t.into()], false);
        module.add_function("logf", ty, Some(Linkage::External))
    });
    let call = builder.build_call(func, &[v.into()], "logf").unwrap();
    let nb = module.get_context().create_enum_attribute(
        inkwell::attributes::Attribute::get_named_enum_kind_id("nobuiltin"),
        0,
    );
    call.add_attribute(inkwell::attributes::AttributeLoc::Function, nb);
    let l = call
        .try_as_basic_value()
        .basic()
        .unwrap()
        .into_float_value();
    builder
        .build_float_mul(f32t.const_float(LOG2_K.into()), l, "log2")
        .unwrap()
}

/// Cycle 57 (w1-cyclone2, D-OP1): a call to the external libm float function `name`
/// (`sinf` .. `atanhf`, `atan2f`) with `args`, resolved by the target libc at link time
/// (glibc native, wasi-libc wasm, newlib thumbv7em) — the same functions hvcc's
/// HV_SIMD_NONE C calls (HvUtils.h:238-250). Marked `nobuiltin` at the call site (as
/// `log2_f32`'s `logf`) so LLVM neither constant-folds it with the host's maths nor
/// rewrites it; declared lazily (a module without these objects declares nothing new).
pub(super) fn libm_call_f32<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    name: &str,
    args: &[FloatValue<'ctx>],
) -> FloatValue<'ctx> {
    let func = module.get_function(name).unwrap_or_else(|| {
        let params: Vec<inkwell::types::BasicMetadataTypeEnum> =
            args.iter().map(|_| f32t.into()).collect();
        let ty = f32t.fn_type(&params, false);
        module.add_function(name, ty, Some(Linkage::External))
    });
    let argv: Vec<inkwell::values::BasicMetadataValueEnum> =
        args.iter().map(|a| (*a).into()).collect();
    let call = builder.build_call(func, &argv, name).unwrap();
    let nb = module.get_context().create_enum_attribute(
        inkwell::attributes::Attribute::get_named_enum_kind_id("nobuiltin"),
        0,
    );
    call.add_attribute(inkwell::attributes::AttributeLoc::Function, nb);
    call.try_as_basic_value()
        .basic()
        .unwrap()
        .into_float_value()
}

/// store `val` to `base[idx]` (f32).
pub(super) fn store_at<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    base: PointerValue<'ctx>,
    idx: IntValue<'ctx>,
    val: FloatValue<'ctx>,
) {
    let gep = unsafe { builder.build_gep(f32t, base, &[idx], "gep").unwrap() };
    builder.build_store(gep, val).unwrap();
}

/// hvcc's `dac~` output accumulation for ONE connected channel (R27, cycle 34):
/// `O = 0.0f; O = s + O` (`__hv_zero_f(VOf(O))` then `__hv_add_f(VIf(s),
/// VIf(O), VOf(O))`, HvMath.h:27-37 / 385-395, HV_SIMD_NONE `bIn0 + bIn1`), i.e.
/// `fadd s, +0.0` with `s` the cascade-summed fan-in as operand 0. A plain
/// `fadd` with NO fast-math flag: without `nsz` LLVM may not fold `x + +0.0`,
/// so a `-0.0` sample is stored as `+0.0`, exactly as hvcc's.
pub(super) fn dac_accumulate<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    s: FloatValue<'ctx>,
    name: &str,
) -> FloatValue<'ctx> {
    builder
        .build_float_add(s, f32t.const_float(0.0), name)
        .unwrap()
}

/// A STATIC stack slot (B3 / R23, cycle 34): an `alloca` of `ty` inserted in
/// the ENTRY block of the function the builder is in, right after the entry's
/// last `alloca` (at the very top of `entry` if there is none yet), wherever the
/// builder itself currently is. Every render-ABI slot is created through this,
/// so all allocas form one contiguous run at the top of `entry`: never inside a
/// loop (no per-block stack growth), and never behind an entry-block `select`
/// that codegen-prepare expands into blocks (an alloca after the split is a
/// DYNAMIC alloca to ISel). The builder's own position is unchanged.
pub(super) fn entry_alloca<'ctx, T: inkwell::types::BasicType<'ctx>>(
    builder: &Builder<'ctx>,
    ty: T,
    name: &str,
) -> PointerValue<'ctx> {
    let entry = builder
        .get_insert_block()
        .and_then(|b| b.get_parent())
        .and_then(|f| f.get_first_basic_block())
        .expect("builder is inside a function with an entry block");
    let eb = entry.get_context().create_builder();
    let mut last_alloca = None;
    let mut cur = entry.get_first_instruction();
    while let Some(ins) = cur {
        if ins.get_opcode() == inkwell::values::InstructionOpcode::Alloca {
            last_alloca = Some(ins);
        }
        cur = ins.get_next_instruction();
    }
    let at = match last_alloca {
        Some(a) => a.get_next_instruction(),
        None => entry.get_first_instruction(),
    };
    match at {
        Some(i) => eb.position_before(&i),
        None => eb.position_at_end(entry),
    }
    eb.build_alloca(ty, name).unwrap()
}
