//! Parameter info, `osc~` / `phasor~` kernels and the scalar maths helpers the lowering emits.

use super::pdparse;
use super::{
    AddressSpace, Builder, FloatValue, IntPredicate, IntValue, Linkage, Module, PointerValue, UnOp,
    C3, C5, TWO_PI,
};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;

/// The descriptor function `pdlang_param_info`, one entry per `ps` in its order (docs/STATE-ABI.md "Host
/// parameters"): hvcc's `getParameterInfo(index, info)` fields {name, type, min, max, default} without the hash,
/// then two strings {raw, type}. Returns the number of entries; `info == NULL` only counts; an index out of range
/// fills hvcc's "invalid parameter index" entry.
pub(super) fn build_param_info<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    ps: &[pdlang_control::control::HostParam],
) {
    let c = module.get_context();
    let i32t = c.i32_type();
    let f32t = c.f32_type();
    let ptrt = c.ptr_type(AddressSpace::default());
    let st = c.struct_type(
        &[
            ptrt.into(),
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
    let f = module.add_function(
        &crate::compile::entry_sym("pdlang_param_info"),
        fty,
        Some(Linkage::External),
    );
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
    let store = |name: &str, ty: u32, v: [f32; 3], raw: &str, vt: &str, tag: &str| {
        let s = |s: &str, nm: &str| {
            builder
                .build_global_string_ptr(s, nm)
                .unwrap()
                .as_pointer_value()
        };
        let fields: [inkwell::values::BasicValueEnum; 7] = [
            s(name, &format!("pi.{}.name", tag)).into(),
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
            p.ptype,
            [p.min, p.max, p.def],
            &p.raw,
            &p.vtype,
            &i.to_string(),
        );
    }
    builder.position_at_end(bdef);
    store("invalid parameter index", 0, [0.0; 3], "", "", "x");
}

/// A numeric creation arg / message float as hvcc's C sees it
/// (docs/DESIGN-args.md): hvcc prints `f"{float(text)}f"` (Python's shortest
/// repr) and the C compiler rounds that DECIMAL once to binary32. Every site that
/// turns an `Arg::Num` into f32 math goes through this, never `as f32` on the f64.
pub(super) fn arg_f32(v: f64) -> f32 {
    pdlang_control::control::c_float_literal(v)
}

/// Does `osc~` node `node` have a SIGNAL edge into its
/// frequency inlet 0 (hvcc's `__phasor~f` form, HLangPhasor.reduce)? A source
/// whose class name ends in `~` carries a signal (the same test the osc~
/// refusal uses).
pub(super) fn osc_signal_driven(patch: &pdparse::Patch, node: usize) -> bool {
    patch
        .node(NodeId::from_untyped(node))
        .map(|n| n.name == "osc~")
        .unwrap_or(false)
        && patch.edges.iter().any(|e| {
            e.dst_node == NodeId::from_untyped(node)
                && e.dst_inlet == InletIdx::new(0)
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
/// `one_word` selects a pd slot's 1-word kernel ([`pd_osc_1word_node`]); `run` is
/// [`pd_osc_step`]'s (an exact pd slot in a tick-run loop rounds at the run's end), and so is `period` (the block of
/// the slot's canvas, [`pd_osc_period`]).
#[allow(clippy::too_many_arguments)]
pub(super) fn osc_sample<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    fma_fn: inkwell::values::FunctionValue<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    phase_ptr: PointerValue<'ctx>,
    inc: IntValue<'ctx>,
    one_word: bool,
    run: bool,
    period: u64,
) -> FloatValue<'ctx> {
    // Under -fcompat=libpd the module carries Pd's table (`PD_COSTAB`) and
    // every osc~ reads it: out = Pd's lerp at the phase, then phase += inc (Pd's d_osc.h order).
    // The slot has PD_OSC_WORDS words (build.rs); `inc` is the step above its low 11 bits.
    if module.get_global(PD_COSTAB).is_some() {
        // `osc-1word`: a 1-word slot ([`pd_osc_1word_node`]) has no low bits.
        if one_word {
            let z = i32t.const_zero();
            return pd_osc_step(
                module, builder, f32t, i32t, phase_ptr, inc, z, true, false, period,
            );
        }
        let slp = pd_osc_word(builder, i32t, phase_ptr, 2, "pdosc_slp");
        let steplo = builder
            .build_load(i32t, slp, "pdosc_steplo.v")
            .unwrap()
            .into_int_value();
        return pd_osc_step(
            module, builder, f32t, i32t, phase_ptr, inc, steplo, false, run, period,
        );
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
/// osc~'s SSA values and break test-osc.pd byte-identity). The value
/// names carry a `ph_` prefix so a phasor~ ramp is distinguishable in the IR.
/// No polynomial, no fma, 0 fast-math.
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

/// One sample of a `phasor~` with Pd 0.56's
/// output rounding (docs/DESIGN-compat.md; `d_osc.c:106`, `tf.tf_d - UNITBIT32` stored to a float): the uint32 phase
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

/// Pd's phasor~ output from a uint32 phase: `(float)phase * 2^-32` (round to nearest).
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

/// The name of Pd's cosine table
/// global (docs/DESIGN-compat.md "Step 2"). It is emitted only under `-fcompat=libpd` in a module whose patch has an `osc~` or a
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

/// Add Pd's table to `module` once (a private constant `[2049 x float]`, rodata).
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

/// Pd's linear interpolation in its cosine table at integer index `idx` (0..2047)
/// and fraction `frac` in [0, 1): `f1 + frac * (f2 - f1)` in float, unfused, as `d_osc.h`
/// (`*out++ = f1 + frac * (f2 - f1)`). No fast-math.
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

/// The words of a pd-mode `vcf~` slot (`FilterKind::PdVcf`): 0 = re, 1 = im (f32,
/// Pd's `c_re` / `c_im`), 2 = the sample count in Pd's 64-sample block (i32, 0..63; in a tick-run loop the run's end
/// sets it, [`pd_vcf_step`]), 3 = the bits of the q the cache below was computed from (i32), 4 = that q's qinv (f32), 5 = its
/// ampcorrect (f32) ([`pd_vcf_qcoefs`]). build.rs starts them at (+0's bits, 0, 1.0f): exactly what q = +0 gives,
/// so the cache is always consistent and any other first q recomputes on the first sample.
pub(super) const PD_VCF_WORDS: usize = 6;

/// Pd's DSP block (libpd's tick) in samples; the vcf~ state flush runs after its last sample.
const PD_VCF_BLOCK: u64 = 64;

/// The `6.28318f` Pd's vcf~ uses for 2 pi (d_osc.c:332, d_osc.h:160), not `TAU`.
#[allow(clippy::approx_constant)]
pub(super) const PD_VCF_TWOPI: f32 = 6.28318;

/// Pd's `UNITBIT32` (d_osc.c:24), 3 * 2^19 (only the double tabfudge the tests keep uses it).
#[cfg(test)]
const PD_UNITBIT32: f64 = 1572864.0;

/// `PD_BIGORSMALL(f)` (m_pd.h:940-945) for an f32: bit 29 of its bits equals bit 30 (the exponent is
/// outside (-64, 64)).
fn pd_bigorsmall_ir<'ctx>(
    builder: &Builder<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    v: FloatValue<'ctx>,
    name: &str,
) -> IntValue<'ctx> {
    let b = builder
        .build_bit_cast(v, i32t, &format!("{}_bits", name))
        .unwrap()
        .into_int_value();
    let m = i32t.const_int(0x2000_0000, false);
    let a = builder.build_and(b, m, &format!("{}_a", name)).unwrap();
    let s = builder
        .build_right_shift(b, i32t.const_int(1, false), false, &format!("{}_s", name))
        .unwrap();
    let c = builder.build_and(s, m, &format!("{}_c", name)).unwrap();
    builder
        .build_int_compare(inkwell::IntPredicate::EQ, a, c, name)
        .unwrap()
}

/// `v` (i64) shifted right by `s` (i64, 0..63), rounded half to even: the bias is
/// `half - 1 + odd` masked to the `s` dropped bits, so `s` = 0 adds nothing.
fn pd_rhe_shr_ir<'ctx>(
    builder: &Builder<'ctx>,
    i64t: inkwell::types::IntType<'ctx>,
    v: IntValue<'ctx>,
    s: IntValue<'ctx>,
    name: &str,
) -> IntValue<'ctx> {
    let one = i64t.const_int(1, false);
    let p = builder
        .build_left_shift(one, s, &format!("{}_p", name))
        .unwrap();
    let half = builder
        .build_right_shift(p, one, false, &format!("{}_h", name))
        .unwrap();
    let q = builder
        .build_right_shift(v, s, false, &format!("{}_q", name))
        .unwrap();
    let odd = builder.build_and(q, one, &format!("{}_o", name)).unwrap();
    let b0 = builder
        .build_int_add(half, odd, &format!("{}_b0", name))
        .unwrap();
    let b1 = builder
        .build_int_sub(b0, one, &format!("{}_b1", name))
        .unwrap();
    let m = builder
        .build_int_sub(p, one, &format!("{}_m", name))
        .unwrap();
    let bias = builder.build_and(b1, m, &format!("{}_b", name)).unwrap();
    let vb = builder
        .build_int_add(v, bias, &format!("{}_vb", name))
        .unwrap();
    builder
        .build_right_shift(vb, s, false, &format!("{}_r", name))
        .unwrap()
}

/// Pd's vcf~ tabfudge (d_osc.h:164-169) in integer maths, bit for bit for every
/// non-negative non-NaN f32 `cfindx` (+inf included; cfindx is never NaN: `cf` is a maxss select):
/// `dphase = (double)cfindx + UNITBIT32` is the exact sum rounded to 53 bits (half to even); `tabindex` is the
/// low 11 bits of its high word = bits 32..42 of the 53-bit significand D, and the fraction is D's low 32 bits
/// times 2^-32, rounded to float. With cfindx = M * 2^E (M the 24-bit significand), the exact sum is built in
/// u64 units of 2^g, g = max(E - 39, -32): T = M << min(E + 32, 39) (shifted right with rounding when
/// E + 32 < 0; then the sum is in UNITBIT32's binade and needs no further rounding), U = 3 * 2^(19 - g) =
/// 3 << min(58 - E, 51), or 0 when E > 58 (it is then below the rounding bit and cannot change D); D = S
/// rounded to 53 bits (a carry to 2^53 gives the same index 0 and fraction 0 as the renormalised double). The
/// fraction is `uitofp(lo) * 2^-32` (round to nearest even = the double's trunc; the scale is exact).
/// Checked against [`pd_vcf_tabfudge_f64`] in the tests. Returns (index 0..2047, fraction).
pub(super) fn pd_vcf_tabfudge_int<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    cfindx: FloatValue<'ctx>,
) -> (IntValue<'ctx>, FloatValue<'ctx>) {
    use inkwell::IntPredicate::{SGT, SLT};
    let c = module.get_context();
    let i64t = c.i64_type();
    let k32 = |v: i64| i32t.const_int(v as u64, true);
    let k64 = |v: u64| i64t.const_int(v, false);
    let sel = |cnd, a: IntValue<'ctx>, b: IntValue<'ctx>, n: &str| {
        builder.build_select(cnd, a, b, n).unwrap().into_int_value()
    };
    let icmp = |p, a, b, n: &str| builder.build_int_compare(p, a, b, n).unwrap();
    let b = builder
        .build_bit_cast(cfindx, i32t, "pdvcf_xb")
        .unwrap()
        .into_int_value();
    let ex = builder
        .build_right_shift(b, k32(23), false, "pdvcf_xe")
        .unwrap();
    let mant = builder.build_and(b, k32(0x7f_ffff), "pdvcf_xm").unwrap();
    let sub = icmp(inkwell::IntPredicate::EQ, ex, k32(0), "pdvcf_xsub");
    let hid = sel(sub, k32(0), k32(0x80_0000), "pdvcf_xh");
    let m32 = builder.build_or(mant, hid, "pdvcf_xM").unwrap();
    let exn = sel(sub, k32(1), ex, "pdvcf_xen");
    // E + 32 = exn - 118: the left shift min(max(.,0),39), the rounded right shift min(max(-.,0),63)
    let l = builder.build_int_sub(exn, k32(118), "pdvcf_l").unwrap();
    let lpos = icmp(SGT, l, k32(0), "pdvcf_lpos");
    let l0 = sel(lpos, l, k32(0), "pdvcf_l0");
    let lbig = icmp(SGT, l0, k32(39), "pdvcf_lbig");
    let lsh = sel(lbig, k32(39), l0, "pdvcf_lsh");
    let nl = builder.build_int_sub(k32(118), exn, "pdvcf_nl").unwrap();
    let npos = icmp(SGT, nl, k32(0), "pdvcf_npos");
    let r0 = sel(npos, nl, k32(0), "pdvcf_r0");
    let rbig = icmp(SGT, r0, k32(63), "pdvcf_rbig");
    let rsh = sel(rbig, k32(63), r0, "pdvcf_rsh");
    let m64 = builder.build_int_z_extend(m32, i64t, "pdvcf_M64").unwrap();
    let lsh64 = builder
        .build_int_z_extend(lsh, i64t, "pdvcf_lsh64")
        .unwrap();
    let rsh64 = builder
        .build_int_z_extend(rsh, i64t, "pdvcf_rsh64")
        .unwrap();
    let t0 = builder.build_left_shift(m64, lsh64, "pdvcf_t0").unwrap();
    let t = pd_rhe_shr_ir(builder, i64t, t0, rsh64, "pdvcf_t");
    // UNITBIT32 in units of 2^g: 3 << min(58 - E, 51) = 3 << min(208 - exn, 51), 0 when E > 58
    let us = builder.build_int_sub(k32(208), exn, "pdvcf_us").unwrap();
    let uneg = icmp(SLT, us, k32(0), "pdvcf_uneg");
    let ubig = icmp(SGT, us, k32(51), "pdvcf_ubig");
    let us1 = sel(ubig, k32(51), us, "pdvcf_us1");
    let us2 = sel(uneg, k32(0), us1, "pdvcf_us2");
    let us64 = builder.build_int_z_extend(us2, i64t, "pdvcf_us64").unwrap();
    let u0 = builder.build_left_shift(k64(3), us64, "pdvcf_u0").unwrap();
    let u = sel(uneg, k64(0), u0, "pdvcf_u");
    let s = builder.build_int_add(t, u, "pdvcf_s").unwrap();
    // round S to 53 significant bits: shift by max(64 - ctlz(S) - 53, 0) = max(11 - ctlz(S), 0)
    let ctlz = module.get_function("llvm.ctlz.i64").unwrap_or_else(|| {
        let ft = i64t.fn_type(&[i64t.into(), c.bool_type().into()], false);
        module.add_function("llvm.ctlz.i64", ft, None)
    });
    let lz = builder
        .build_call(
            ctlz,
            &[s.into(), c.bool_type().const_zero().into()],
            "pdvcf_lz",
        )
        .unwrap()
        .try_as_basic_value()
        .basic()
        .unwrap()
        .into_int_value();
    let sh0 = builder.build_int_sub(k64(11), lz, "pdvcf_sh0").unwrap();
    let shpos = icmp(SGT, sh0, k64(0), "pdvcf_shpos");
    let sh = sel(shpos, sh0, k64(0), "pdvcf_sh");
    let d = pd_rhe_shr_ir(builder, i64t, s, sh, "pdvcf_d");
    let hi = builder
        .build_right_shift(d, k64(32), false, "pdvcf_hi64")
        .unwrap();
    let hi = builder.build_int_truncate(hi, i32t, "pdvcf_hi").unwrap();
    let idx = builder
        .build_and(hi, k32((PD_COSTABSIZE - 1) as i64), "pdvcf_idx")
        .unwrap();
    let lo = builder.build_int_truncate(d, i32t, "pdvcf_lo").unwrap();
    let lof = builder
        .build_unsigned_int_to_float(lo, f32t, "pdvcf_lof")
        .unwrap();
    let frac = builder
        .build_float_mul(lof, f32t.const_float(1.0 / 4294967296.0), "pdvcf_frac")
        .unwrap();
    (idx, frac)
}

/// Pd's double tabfudge (d_osc.h:164-169 as written: `(double)cfindx + UNITBIT32`, the high word & 2047, the
/// low word re-based on UNITBIT32's high word minus UNITBIT32, truncated to float), kept for the tests
/// that check [`pd_vcf_tabfudge_int`] against it.
#[cfg(test)]
pub(super) fn pd_vcf_tabfudge_f64<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    cfindx: FloatValue<'ctx>,
) -> (IntValue<'ctx>, FloatValue<'ctx>) {
    let c = module.get_context();
    let f64t = c.f64_type();
    let i64t = c.i64_type();
    let dph = builder.build_float_ext(cfindx, f64t, "pdvcf_dph0").unwrap();
    let dph = builder
        .build_float_add(dph, f64t.const_float(PD_UNITBIT32), "pdvcf_dph")
        .unwrap();
    let bits = builder
        .build_bit_cast(dph, i64t, "pdvcf_bits")
        .unwrap()
        .into_int_value();
    let hi = builder
        .build_right_shift(bits, i64t.const_int(32, false), false, "pdvcf_hi64")
        .unwrap();
    let hi = builder.build_int_truncate(hi, i32t, "pdvcf_hi").unwrap();
    let mask = i32t.const_int((PD_COSTABSIZE - 1) as u64, false);
    let idx = builder.build_and(hi, mask, "pdvcf_idx").unwrap();
    let normhi = PD_UNITBIT32.to_bits() & 0xffff_ffff_0000_0000;
    let lo = builder
        .build_and(bits, i64t.const_int(0xffff_ffff, false), "pdvcf_lo")
        .unwrap();
    let nb = builder
        .build_or(lo, i64t.const_int(normhi, false), "pdvcf_nb")
        .unwrap();
    let nd = builder
        .build_bit_cast(nb, f64t, "pdvcf_nd")
        .unwrap()
        .into_float_value();
    let fracd = builder
        .build_float_sub(nd, f64t.const_float(PD_UNITBIT32), "pdvcf_fracd")
        .unwrap();
    let frac = builder
        .build_float_trunc(fracd, f32t, "pdvcf_frac")
        .unwrap();
    (idx, frac)
}

#[cfg(test)]
thread_local! {
    /// Tests: emit `vcf~` with the double tabfudge ([`pd_vcf_tabfudge_f64`]) instead of the integer one.
    pub(super) static PD_VCF_TABFUDGE_F64: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The tabfudge `pd_vcf_step` emits: [`pd_vcf_tabfudge_split`] (a test can select the double form).
fn pd_vcf_tabfudge<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    cfindx: FloatValue<'ctx>,
) -> (IntValue<'ctx>, FloatValue<'ctx>) {
    #[cfg(test)]
    if PD_VCF_TABFUDGE_F64.with(|c| c.get()) {
        return pd_vcf_tabfudge_f64(module, builder, f32t, i32t, cfindx);
    }
    pd_vcf_tabfudge_split(module, builder, f32t, i32t, cfindx)
}

/// The tabfudge with a fast path. For cfindx = 0 or 2^-9 <= cfindx < 2^19 (every
/// centre from about sr / 2^20 to 1600 sr) the double sum is exact (cfindx's ulp is >= 2^-32 and the sum stays in
/// UNITBIT32's binade), so the index is `fptoui(cfindx) & 2047` and the fraction `cfindx - uitofp(fptoui(cfindx))`
/// (exact in float: it has fewer significant bits than cfindx; equal to the low word times 2^-32). Every other
/// cfindx branches to [`pd_vcf_tabfudge_int`]. Both arms are integer and float only, no double.
pub(super) fn pd_vcf_tabfudge_split<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    cfindx: FloatValue<'ctx>,
) -> (IntValue<'ctx>, FloatValue<'ctx>) {
    let c = module.get_context();
    let cur = builder
        .get_insert_block()
        .expect("vcf~ is emitted in a block");
    let bfast = c.insert_basic_block_after(cur, "pdvcf.tf_fast");
    let bslow = c.insert_basic_block_after(bfast, "pdvcf.tf_slow");
    let bjoin = c.insert_basic_block_after(bslow, "pdvcf.tf_join");
    let b = builder
        .build_bit_cast(cfindx, i32t, "pdvcf_tb")
        .unwrap()
        .into_int_value();
    // 2^-9 = 0x3b000000, 2^19 = 0x49000000: (b - 0x3b000000) <u 0x0e000000, or b == 0
    let off = builder
        .build_int_sub(b, i32t.const_int(0x3b00_0000, false), "pdvcf_toff")
        .unwrap();
    let inr = builder
        .build_int_compare(
            inkwell::IntPredicate::ULT,
            off,
            i32t.const_int(0x0e00_0000, false),
            "pdvcf_tin",
        )
        .unwrap();
    let isz = builder
        .build_int_compare(inkwell::IntPredicate::EQ, b, i32t.const_zero(), "pdvcf_tz")
        .unwrap();
    let fast = builder.build_or(inr, isz, "pdvcf_tfast").unwrap();
    builder
        .build_conditional_branch(fast, bfast, bslow)
        .unwrap();
    builder.position_at_end(bfast);
    let i = builder
        .build_float_to_unsigned_int(cfindx, i32t, "pdvcf_ti")
        .unwrap();
    let fidx = builder
        .build_and(
            i,
            i32t.const_int((PD_COSTABSIZE - 1) as u64, false),
            "pdvcf_fidx",
        )
        .unwrap();
    let fi = builder
        .build_unsigned_int_to_float(i, f32t, "pdvcf_tif")
        .unwrap();
    let ffrac = builder.build_float_sub(cfindx, fi, "pdvcf_ffrac").unwrap();
    builder.build_unconditional_branch(bjoin).unwrap();
    builder.position_at_end(bslow);
    let (sidx, sfrac) = pd_vcf_tabfudge_int(module, builder, f32t, i32t, cfindx);
    let send = builder.get_insert_block().unwrap();
    builder.build_unconditional_branch(bjoin).unwrap();
    builder.position_at_end(bjoin);
    let pidx = builder.build_phi(i32t, "pdvcf_idxp").unwrap();
    pidx.add_incoming(&[(&fidx, bfast), (&sidx, send)]);
    let pfrac = builder.build_phi(f32t, "pdvcf_fracp").unwrap();
    pfrac.add_incoming(&[(&ffrac, bfast), (&sfrac, send)]);
    (
        pidx.as_basic_value().into_int_value(),
        pfrac.as_basic_value().into_float_value(),
    )
}

#[cfg(test)]
thread_local! {
    /// Tests: emit `vcf~`'s qinv / ampcorrect on every sample instead of cached.
    pub(super) static PD_VCF_Q_PER_SAMPLE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Pd's k-rate `vcf~` coefficients from q (d_osc.h:144-145): qinv = q > 0 ? 1 / q : 0 and
/// ampcorrect = (float)(2. - 2. / ((double)q + 2.)); under `-fprecision=single` ampcorrect is the float
/// `2.0f - 2.0f / (q + 2.0f)`. Returns (qinv, ampcorrect).
pub(super) fn pd_vcf_qcoefs_direct<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    q: FloatValue<'ctx>,
) -> (FloatValue<'ctx>, FloatValue<'ctx>) {
    let f64t = f32t.get_context().f64_type();
    let zero = f32t.const_float(0.0);
    let qpos = builder
        .build_float_compare(inkwell::FloatPredicate::OGT, q, zero, "pdvcf_qpos")
        .unwrap();
    let qdiv = builder
        .build_float_div(f32t.const_float(1.0), q, "pdvcf_qdiv")
        .unwrap();
    let qinv = builder
        .build_select(qpos, qdiv, zero, "pdvcf_qinv")
        .unwrap()
        .into_float_value();
    if crate::compile::lowering_precision() == crate::compile::Precision::Single {
        let two = f32t.const_float(2.0);
        let q2 = builder.build_float_add(q, two, "pdvcf_q2").unwrap();
        let dv = builder.build_float_div(two, q2, "pdvcf_dv").unwrap();
        let amp = builder.build_float_sub(two, dv, "pdvcf_amp").unwrap();
        return (qinv, amp);
    }
    let qd = builder.build_float_ext(q, f64t, "pdvcf_qd").unwrap();
    let q2 = builder
        .build_float_add(qd, f64t.const_float(2.0), "pdvcf_q2")
        .unwrap();
    let dv = builder
        .build_float_div(f64t.const_float(2.0), q2, "pdvcf_dv")
        .unwrap();
    let ampd = builder
        .build_float_sub(f64t.const_float(2.0), dv, "pdvcf_ampd")
        .unwrap();
    let amp = builder.build_float_trunc(ampd, f32t, "pdvcf_amp").unwrap();
    (qinv, amp)
}

/// `vcf~`'s (qinv, ampcorrect) for this sample. A constant (creation) q is folded
/// ([`pd_vcf_qcoefs_direct`]). Otherwise q's bits are compared with the slot's word 3 ([`PD_VCF_WORDS`]): equal
/// bits take words 4 / 5 (computed from the same bits, so the same values, NaN q included); different bits branch
/// to a block that computes them with [`pd_vcf_qcoefs_direct`] and stores q's bits and both values. The double
/// maths runs only in that block, i.e. when q changes (in Pd, between blocks), not per sample.
pub(super) fn pd_vcf_qcoefs<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    q: FloatValue<'ctx>,
    base: PointerValue<'ctx>,
) -> (FloatValue<'ctx>, FloatValue<'ctx>) {
    #[cfg(test)]
    if PD_VCF_Q_PER_SAMPLE.with(|c| c.get()) {
        return pd_vcf_qcoefs_direct(builder, f32t, q);
    }
    if q.is_const() {
        return pd_vcf_qcoefs_direct(builder, f32t, q);
    }
    let c = module.get_context();
    let pqb = pd_osc_word(builder, i32t, base, 3, "pdvcf_qbp");
    let pqi = pd_osc_word(builder, i32t, base, 4, "pdvcf_qip");
    let pam = pd_osc_word(builder, i32t, base, 5, "pdvcf_amp_p");
    let qb = builder
        .build_bit_cast(q, i32t, "pdvcf_qb")
        .unwrap()
        .into_int_value();
    let cqb = builder
        .build_load(i32t, pqb, "pdvcf_cqb")
        .unwrap()
        .into_int_value();
    let cqi = builder
        .build_load(f32t, pqi, "pdvcf_cqi")
        .unwrap()
        .into_float_value();
    let cam = builder
        .build_load(f32t, pam, "pdvcf_cam")
        .unwrap()
        .into_float_value();
    let same = builder
        .build_int_compare(inkwell::IntPredicate::EQ, qb, cqb, "pdvcf_qsame")
        .unwrap();
    let cur = builder
        .get_insert_block()
        .expect("vcf~ is emitted in a block");
    let bnew = c.insert_basic_block_after(cur, "pdvcf.q_new");
    let bjoin = c.insert_basic_block_after(bnew, "pdvcf.q_join");
    builder.build_conditional_branch(same, bjoin, bnew).unwrap();
    builder.position_at_end(bnew);
    let (nqi, nam) = pd_vcf_qcoefs_direct(builder, f32t, q);
    builder.build_store(pqb, qb).unwrap();
    builder.build_store(pqi, nqi).unwrap();
    builder.build_store(pam, nam).unwrap();
    builder.build_unconditional_branch(bjoin).unwrap();
    builder.position_at_end(bjoin);
    let pqinv = builder.build_phi(f32t, "pdvcf_qinv").unwrap();
    pqinv.add_incoming(&[(&cqi, cur), (&nqi, bnew)]);
    let pamp = builder.build_phi(f32t, "pdvcf_amp").unwrap();
    pamp.add_incoming(&[(&cam, cur), (&nam, bnew)]);
    (
        pqinv.as_basic_value().into_float_value(),
        pamp.as_basic_value().into_float_value(),
    )
}

/// One sample of Pd 0.56-5's `vcf~` (`sigvcf_perform`, d_osc.h:131-192, with
/// COSTABLESIZE 2048 and `cos_newtable`), op for op in f32 (no fma, no fast-math in pdlang), in the order the
/// reference libpd.a's code computes it (libpd's Makefile builds Pd with gcc -O3 -ffast-math; its
/// `sigvcf_perform`, `objdump -d` of the image's libpd.a):
///   qinv = 1.0f / q;   ampcorrect = (float)(2. - 2. / ((double)q + 2.))                     (d_osc.h:144-145)
///   cf = in2 * isr, then `cf < 0 -> 0` as maxss (cf > 0 ? cf : 0);   cfindx = cf * (float)(2048 / 6.28318f)
///   r = 1 - cf * qinv as maxss (r > 0 ? r : 0);   oneminusr = 1.0f - r                       (158-163)
///   the tabfudge: dphase = (double)cfindx + UNITBIT32; tabindex = hi word & 2047; frac = the low word on the
///   2^-32 grid (rounded to float), computed bit for bit in integer maths ([`pd_vcf_tabfudge_int`]:
///   no per-sample double op); coefr = r * lerp(tab, tabindex, frac); coefi = r * lerp at
///   (tabindex - 512) & 2047 (a quarter turn back: the sine)                                    (164-177)
///   re = (in1 * ampcorrect) * oneminusr + coefr * re2 - coefi * im;  im = coefi * re2 + coefr * im (179-183)
/// and for q <= 0 (or NaN; qinv = 0 so r = 0) the reference's separate loop: re = in1 * ampcorrect, im = +0.
/// `q` is Pd's `c_q` (read each sample: it changes only between blocks; qinv / ampcorrect come from
/// [`pd_vcf_qcoefs`], recomputed only when q's bits change), `isr` its `c_isr`. `base` is the slot
/// ([`PD_VCF_WORDS`]); after the 64th sample of each block the stored re / im are flushed to 0 when
/// PD_BIGORSMALL (d_osc.h:185-188); the outputs are the unflushed values. In a tick-run loop (`run`,
/// `eval::PD_TICK_RUN_KEY`) the sample stores the unflushed re / im and leaves the block count and the flush to the
/// run's end (`abi::emit_block_loop`), as a pd `cpole~`'s does: word 2 is then the run's place in the tick. Every
/// other loop (a cut tick, a `block~` region) counts and flushes per sample. Returns (out1, out2).
#[allow(clippy::too_many_arguments)]
pub(super) fn pd_vcf_step<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    in1: FloatValue<'ctx>,
    in2: FloatValue<'ctx>,
    q: FloatValue<'ctx>,
    isr: FloatValue<'ctx>,
    base: PointerValue<'ctx>,
    run: bool,
) -> (FloatValue<'ctx>, FloatValue<'ctx>) {
    let zero = f32t.const_float(0.0);
    let one = f32t.const_float(1.0);
    let fcmp = |p, a, b, n: &str| builder.build_float_compare(p, a, b, n).unwrap();
    let sel = |cnd, a: FloatValue<'ctx>, b: FloatValue<'ctx>, n: &str| {
        builder
            .build_select(cnd, a, b, n)
            .unwrap()
            .into_float_value()
    };
    let mul = |a, b, n: &str| builder.build_float_mul(a, b, n).unwrap();
    use inkwell::FloatPredicate::OGT;
    // k-rate (per block in Pd): constant-folded for a creation q, else cached on q's bits
    let qpos = fcmp(OGT, q, zero, "pdvcf_qpos");
    let (qinv, amp) = pd_vcf_qcoefs(module, builder, f32t, i32t, q, base);
    // centre and pole radius
    let cf0 = mul(in2, isr, "pdvcf_cf0");
    // the reference's `maxss`: cf0 > 0 ? cf0 : 0 (a NaN or -0 centre gives +0)
    let cpos = fcmp(OGT, cf0, zero, "pdvcf_cpos");
    let cf = sel(cpos, cf0, zero, "pdvcf_cf");
    let kidx = (PD_COSTABSIZE as f32) / PD_VCF_TWOPI;
    let cfindx = mul(cf, f32t.const_float(kidx as f64), "pdvcf_cfindx");
    let cq = mul(cf, qinv, "pdvcf_cq");
    let r1 = builder.build_float_sub(one, cq, "pdvcf_r1").unwrap();
    let rpos = fcmp(OGT, r1, zero, "pdvcf_rpos");
    let r = sel(rpos, r1, zero, "pdvcf_r");
    let omr = builder.build_float_sub(one, r, "pdvcf_omr").unwrap();
    // the tabfudge index and fraction (bit for bit, d_osc.h:164-169), in integer maths
    let (idx, frac) = pd_vcf_tabfudge(module, builder, f32t, i32t, cfindx);
    let mask = i32t.const_int((PD_COSTABSIZE - 1) as u64, false);
    let lc = pd_tab_lerp(module, builder, f32t, i32t, idx, frac);
    let coefr = mul(r, lc, "pdvcf_coefr");
    let idx2 = builder
        .build_int_sub(
            idx,
            i32t.const_int((PD_COSTABSIZE / 4) as u64, false),
            "pdvcf_i2m",
        )
        .unwrap();
    let idx2 = builder.build_and(idx2, mask, "pdvcf_idx2").unwrap();
    let ls = pd_tab_lerp(module, builder, f32t, i32t, idx2, frac);
    let coefi = mul(r, ls, "pdvcf_coefi");
    // the recurrence
    let pim = pd_osc_word(builder, i32t, base, 1, "pdvcf_imp");
    let pn = pd_osc_word(builder, i32t, base, 2, "pdvcf_np");
    let re2 = builder
        .build_load(f32t, base, "pdvcf_re2")
        .unwrap()
        .into_float_value();
    let im = builder
        .build_load(f32t, pim, "pdvcf_im0")
        .unwrap()
        .into_float_value();
    // the reference's order: (in1 * ampcorrect) * oneminusr (gcc -ffast-math reassociates d_osc.h:181)
    let a0 = mul(in1, amp, "pdvcf_a0");
    let a1 = mul(a0, omr, "pdvcf_a1");
    let a2 = mul(coefr, re2, "pdvcf_a2");
    let a3 = builder.build_float_add(a1, a2, "pdvcf_a3").unwrap();
    let a4 = mul(coefi, im, "pdvcf_a4");
    let fre = builder.build_float_sub(a3, a4, "pdvcf_fre0").unwrap();
    let b0 = mul(coefi, re2, "pdvcf_b0");
    let b1 = mul(coefr, im, "pdvcf_b1");
    let fim = builder.build_float_add(b0, b1, "pdvcf_fim0").unwrap();
    // q <= 0 (or NaN): the reference's second loop, r = 0 folded: out1 = in1 * ampcorrect, out2 = +0
    let ore = sel(qpos, fre, a0, "pdvcf_re");
    let oim = sel(qpos, fim, zero, "pdvcf_imo");
    if run {
        // a tick-run loop counts and flushes at its runs' ends
        builder.build_store(base, ore).unwrap();
        builder.build_store(pim, oim).unwrap();
        return (ore, oim);
    }
    // the block count and the once-per-block flush of the stored state
    let n = builder
        .build_load(i32t, pn, "pdvcf_n")
        .unwrap()
        .into_int_value();
    let n1 = builder
        .build_int_add(n, i32t.const_int(1, false), "pdvcf_n1")
        .unwrap();
    let end = builder
        .build_int_compare(
            inkwell::IntPredicate::EQ,
            n1,
            i32t.const_int(PD_VCF_BLOCK, false),
            "pdvcf_end",
        )
        .unwrap();
    let n2 = builder
        .build_select(end, i32t.const_zero(), n1, "pdvcf_n2")
        .unwrap()
        .into_int_value();
    builder.build_store(pn, n2).unwrap();
    let bre = pd_bigorsmall_ir(builder, i32t, ore, "pdvcf_bre");
    let bim = pd_bigorsmall_ir(builder, i32t, oim, "pdvcf_bim");
    let flre = builder.build_and(end, bre, "pdvcf_flre").unwrap();
    let flim = builder.build_and(end, bim, "pdvcf_flim").unwrap();
    let sre = sel(flre, zero, ore, "pdvcf_sre");
    let sim = sel(flim, zero, oim, "pdvcf_sim");
    builder.build_store(base, sre).unwrap();
    builder.build_store(pim, sim).unwrap();
    (ore, oim)
}

/// The state words of a pd-mode `osc~` slot. Pd's phase (`d_osc.h` OSCPERF) is a
/// double in table units on a 2^-32 grid, i.e. 2^-43 cycles: word 0 is pdlang's usual uint32
/// phase (2^-32 cycles; every other reader and writer of an osc~ phase sees only it), word 1 the
/// 11 bits below it (0..2047), word 2 the low 11 bits of the constant increment (`inc` holds the
/// bits above them), word 3 the sample count in Pd's 64-sample block: at each block end Pd wraps
/// the phase with `dphase + (UNITBIT32 * COSTABLESIZE - UNITBIT32)` (d_osc.h:121-125), a double
/// near 3*2^30 whose ULP is 2^-21 table units, so the phase is rounded (nearest, ties to even) to
/// 2^-32 cycles there. A phase message that writes only word 0 leaves word 1 (< 2^-32 cycles).
/// In a tick-run loop (`abi::emit_block_loop`, `eval::PD_TICK_RUN_KEY`) the samples leave words 1
/// and 3 to the run's end, which sets word 3 to the run's end place in the tick and rounds at a
/// tick's end ([`pd_osc_tick_round`]); every other loop counts and rounds per sample. A slot in a canvas below one
/// tick ([`PD_OSC_SUB_MD`]) counts and rounds per sample in every loop, its block the canvas's `N`.
pub(super) const PD_OSC_WORDS: usize = 4;

/// The pdlang-mode deviation `osc-1word` (docs/DESIGN-compat.md): module named metadata that build.rs adds only to a
/// pdlang-mode module with at least one 1-word `osc~` slot. It holds one node per such slot, the
/// slot's `osc~` node index as a string; [`pd_osc_1word_node`] reads it. A 1-word slot runs a
/// 1-word (32-bit) phase and hvcc's step `(int)(in * f2sc)`, still reading Pd's table with Pd's
/// lerp, and keeps its [`PD_OSC_WORDS`] layout (words 1-3 are left as initialised and never read).
/// build.rs makes a slot 1-word only where that is Pd's step exactly ([`pd_osc_1word_exact`]):
/// every other pd `osc~` runs libpd mode's exact kernel (docs/DESIGN-compat.md "pdlang-mode
/// deviations").
pub(crate) const PD_OSC1_MD: &str = "pdlang.pd_osc_1word";

/// Whether `osc~` node `node` is a 1-word slot ([`PD_OSC1_MD`]).
pub(super) fn pd_osc_1word_node(module: &Module<'_>, node: usize) -> bool {
    if module.get_global_metadata_size(PD_OSC1_MD) == 0 {
        return false;
    }
    let key = node.to_string();
    module.get_global_metadata(PD_OSC1_MD).iter().any(|md| {
        md.get_node_values().unwrap_or_default().iter().any(|v| {
            v.is_metadata_value()
                && v.into_metadata_value().get_string_value() == Some(key.as_bytes())
        })
    })
}

/// Module named metadata that build.rs adds only to a pd-mode module with an exact `osc~` slot in a canvas below one
/// tick (`unit::region::sub_tick_of_canvas`, `block~ N` with N < 64, lowered as a plain sub-patch). One node per such
/// slot: the slot's `osc~` node index and the canvas's `N`, as strings; [`pd_osc_period`] reads it. Pd performs that
/// canvas `64 / N` times a tick, so the phase rounds at the end of each `N` samples (`src/d_osc.h` 121-125).
pub(crate) const PD_OSC_SUB_MD: &str = "pdlang.pd_osc_subtick";

/// The block of `osc~` node `node`'s canvas, after which Pd rounds its phase: the canvas's `N` for a slot in
/// [`PD_OSC_SUB_MD`], else one tick (64).
pub(super) fn pd_osc_period(module: &Module<'_>, node: usize) -> u64 {
    if module.get_global_metadata_size(PD_OSC_SUB_MD) == 0 {
        return 64;
    }
    let key = node.to_string();
    module
        .get_global_metadata(PD_OSC_SUB_MD)
        .iter()
        .find_map(|md| {
            let v = md.get_node_values().unwrap_or_default();
            let s = |i: usize| -> Option<String> {
                let x = v.get(i).filter(|x| x.is_metadata_value())?;
                let m = x.into_metadata_value();
                let b = m.get_string_value()?;
                std::str::from_utf8(b).ok().map(str::to_string)
            };
            if s(0).as_deref() == Some(key.as_str()) {
                s(1).and_then(|n| n.parse().ok())
            } else {
                None
            }
        })
        .unwrap_or(64)
}

/// Whether a constant `osc~` at `freq` Hz takes Pd's step with no bits below
/// 2^-32 cycles at every sample rate up to `max_sr`, so the 1-word kernel is Pd's exactly there.
/// Pd's step in 2^-43-cycle units is the f32 `x43 = f * conv43`, `conv43 = (float)(1/sr) * 2^43`
/// ([`pd_conv43`]); it decreases with sr, so its smallest magnitude for sr <= max_sr is at max_sr.
/// An f32 of magnitude >= 2^34 (|f| >= sr/512) is a multiple of 2^11: no low 11 bits, and hvcc's
/// truncation equals Pd's rounding. Checked with both the f64 and the f32 reciprocal of max_sr
/// (an f32-sr entry point rounds it in f32), and below 2^62 so the init-time i64 conversion is
/// exact. A host running above max_sr may see the 1-word step drift from Pd's on such a slot.
pub(crate) fn pd_osc_1word_exact(freq: f64, max_sr: u32) -> bool {
    let f = freq as f32;
    let two43 = 2.0f32.powi(43);
    let convs = [
        (1.0f64 / max_sr as f64) as f32 * two43,
        (1.0f32 / max_sr as f32) * two43,
    ];
    convs.iter().all(|c| {
        let x = (f * c).abs();
        x.is_finite()
            && x >= 2.0f32.powi(34)
            && x < 2.0f32.powi(62)
            && (x as f64).rem_euclid(2048.0) == 0.0
    })
}

/// Word `k` of a pd-mode osc~ slot (see [`PD_OSC_WORDS`]).
pub(super) fn pd_osc_word<'ctx>(
    builder: &Builder<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    phase_ptr: PointerValue<'ctx>,
    k: u64,
    name: &str,
) -> PointerValue<'ctx> {
    unsafe {
        builder
            .build_in_bounds_gep(i32t, phase_ptr, &[i32t.const_int(k, false)], name)
            .unwrap()
    }
}

/// Pd's osc~ conv on the 2^-43-cycle grid, `(float)(1/sr) * 2^43` (exact scale;
/// Pd's `x_conv = 2048.f/sr` is 2^11 times `(float)(1/sr)`, d_osc.c:254).
pub(super) fn pd_conv43<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    sr: FloatValue<'ctx>,
) -> FloatValue<'ctx> {
    let c32 = pd_conv32(builder, f32t, sr);
    builder
        .build_float_mul(c32, f32t.const_float(2048.0), "pd_conv43")
        .unwrap()
}

/// Split a step `x43 = in * conv` in 2^-43-cycle units (f32) as Pd's double add rounds
/// it (to the nearest unit, ties to even; call-free, [`lrint_f32`]) into (`inc` = the bits above the low
/// 11, mod 2^32; `steplo` = the low 11 bits), at init and message time (any frequency), through
/// i64. The per-sample form is [`pd_osc_split_sig`].
pub(super) fn pd_osc_split<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    x43: FloatValue<'ctx>,
) -> (IntValue<'ctx>, IntValue<'ctx>) {
    let m11 = i32t.const_int(2047, false);
    let i64t = i32t.get_context().i64_type();
    let w = lrint_f32(module, builder, f32t, i64t, x43, "pdosc_w");
    let hi = builder
        .build_right_shift(w, i64t.const_int(11, false), true, "pdosc_wh")
        .unwrap();
    let inc = builder.build_int_truncate(hi, i32t, "pdosc_inc").unwrap();
    let lo = builder.build_int_truncate(w, i32t, "pdosc_wl").unwrap();
    let steplo = builder.build_and(lo, m11, "pdosc_steplo").unwrap();
    (inc, steplo)
}

/// The per-sample [`pd_osc_split`] of a signal frequency, from `q_in = in * f2sc` (2^-32 cycles; Pd's
/// step on the 2^-43-cycle grid is `x43 = q_in * 2^11`, an exact scale wherever the split is defined), in
/// float with no 64-bit conversion, for any finite frequency below about 2^23 * sr (|q_in| < 2^55; above,
/// `q_in / 2^32 + 1/2` rounds and the conversion overflows). Bit for bit the split of `rint(x43)`:
/// - whole cycles off: `q = q_in - 2^32 * floor(q_in / 2^32 + 1/2)`, exact, in [-2^31, 2^31) (Pd's double
///   phase takes any step; a frequency at or above sr/2 would otherwise overflow the i32 conversion), and
///   `q` is `q_in` mod 2^32. One input rounds: `q_in = 2^31 - 128` (sr/2 * (1 - 2^-24)) gives the f32 tie
///   `q_in / 2^32 + 1/2 = 1 - 2^-25`, rounded to 1, and `q = -2^31`, 128 * 2^-32 cycles from Pd's step;
/// - `q0 = trunc(q)` (fptosi), `d = q - q0` exact (Sterbenz for |q| >= 1, `q` itself below), in (-1, 1);
///   `l = rint(d * 2^11)` in [-2048, 2048] ([`lrint_small_i32`]); `rint(q * 2^11) = q0 * 2^11 + l`, as
///   `q0 * 2^11` is an even integer (a tie rounds alike);
/// - `inc = q0 + (l >> 11)` (arithmetic: floor(l / 2^11), -1, 0 or 1) and `steplo = l & 2047`, the split
///   of that sum, whatever the sign of `d`.
pub(super) fn pd_osc_split_sig<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    q_in: FloatValue<'ctx>,
) -> (IntValue<'ctx>, IntValue<'ctx>) {
    let m11 = i32t.const_int(2047, false);
    let cyc = builder
        .build_float_mul(q_in, f32t.const_float(2.0f64.powi(-32)), "pdoss_cyc")
        .unwrap();
    let cyc_h = builder
        .build_float_add(cyc, f32t.const_float(0.5), "pdoss_cych")
        .unwrap();
    let k0 = builder
        .build_float_to_signed_int(cyc_h, i32t, "pdoss_k0")
        .unwrap();
    let k0f = builder
        .build_signed_int_to_float(k0, f32t, "pdoss_k0f")
        .unwrap();
    let k_above = builder
        .build_float_compare(inkwell::FloatPredicate::OGT, k0f, cyc_h, "pdoss_kabove")
        .unwrap();
    let k0m1f = builder
        .build_float_sub(k0f, f32t.const_float(1.0), "pdoss_k0m1f")
        .unwrap();
    let kf = builder
        .build_select(k_above, k0m1f, k0f, "pdoss_kf")
        .unwrap()
        .into_float_value();
    let kq = builder
        .build_float_mul(kf, f32t.const_float(2.0f64.powi(32)), "pdoss_kq")
        .unwrap();
    let q = builder.build_float_sub(q_in, kq, "pdoss_q").unwrap();
    let q0 = builder
        .build_float_to_signed_int(q, i32t, "pdoss_q0")
        .unwrap();
    let q0f = builder
        .build_signed_int_to_float(q0, f32t, "pdoss_q0f")
        .unwrap();
    let d = builder.build_float_sub(q, q0f, "pdoss_d").unwrap();
    let xl = builder
        .build_float_mul(d, f32t.const_float(2048.0), "pdoss_xl")
        .unwrap();
    // xl is in (-2048, 2048), so the three-instruction integer-domain rint applies (NaN only for a
    // non-finite step, where fptosi is poison too).
    let l = lrint_small_i32(builder, f32t, i32t, xl, "pdoss_l");
    // rint(xl) can be -2048 or 2048: the arithmetic shift carries it into the increment.
    let c = builder
        .build_right_shift(l, i32t.const_int(11, false), true, "pdoss_lc")
        .unwrap();
    let inc = builder.build_int_add(q0, c, "pdoss_inc").unwrap();
    let steplo = builder.build_and(l, m11, "pdoss_steplo").unwrap();
    (inc, steplo)
}

/// `osc-1word` ([`PD_OSC1_MD`]): hvcc's osc~ step `(int)(in * f2sc)` in 2^-32 cycles,
/// from `x43 = in * f2sc * 2^11` (exact scales): truncation toward zero of `q = x43 / 2^11`
/// through i64, mod 2^32. Only a constant slot's init calls it
/// ([`freq_to_inc_pd_osc1`]).
fn pd_osc1_inc<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    x43: FloatValue<'ctx>,
) -> IntValue<'ctx> {
    let q_in = builder
        .build_float_mul(x43, f32t.const_float(1.0 / 2048.0), "pdosc1_q")
        .unwrap();
    let i64t = i32t.get_context().i64_type();
    let w = builder
        .build_float_to_signed_int(q_in, i64t, "pdosc1_w")
        .unwrap();
    builder.build_int_truncate(w, i32t, "pdosc1_inc").unwrap()
}

/// The init-time `inc` of a 1-word constant `osc~` slot ([`pd_osc_1word_exact`]),
/// the 1-word step at frequency `f` (its `steplo` is 0).
pub(super) fn freq_to_inc_pd_osc1<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    sr: FloatValue<'ctx>,
    f: FloatValue<'ctx>,
) -> IntValue<'ctx> {
    let c = pd_conv43(builder, f32t, sr);
    let x = builder.build_float_mul(f, c, "pdosc_fx").unwrap();
    pd_osc1_inc(builder, f32t, i32t, x)
}

/// The pd-mode (inc, steplo) of a constant or message-driven osc~ at frequency `f`.
pub(super) fn freq_to_inc_pd_osc<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    sr: FloatValue<'ctx>,
    f: FloatValue<'ctx>,
) -> (IntValue<'ctx>, IntValue<'ctx>) {
    let c = pd_conv43(builder, f32t, sr);
    let x = builder.build_float_mul(f, c, "pdosc_fx").unwrap();
    pd_osc_split(module, builder, f32t, i32t, x)
}

/// One sample of a pd-mode osc~ from its state at `phase_ptr` ([`PD_OSC_WORDS`]):
/// out = Pd's lerp at the current 43-bit phase, then phase += (inc, steplo) (output before the
/// advance, d_osc.h OSCPERF), the low 11 bits carrying into the uint32. With `run` (a tick-run loop,
/// `eval::PD_TICK_RUN_KEY`) the sample stores the unrounded phase and leaves the block count and Pd's
/// block-end rounding to the run's end ([`pd_osc_tick_round`]); else it counts and rounds itself after every
/// `period`th sample, the block of the slot's canvas ([`pd_osc_period`]; a canvas below one tick never runs with `run`).
#[allow(clippy::too_many_arguments)]
pub(super) fn pd_osc_step<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    phase_ptr: PointerValue<'ctx>,
    inc: IntValue<'ctx>,
    steplo: IntValue<'ctx>,
    one_word: bool,
    run: bool,
    period: u64,
) -> FloatValue<'ctx> {
    // `osc-1word` ([`PD_OSC1_MD`]): a 1-word slot runs hvcc's 1-word
    // phase (word 0 only, no block-end rounding): out = Pd's lerp at it, then phase += inc mod 2^32.
    if one_word {
        let _ = steplo;
        let hi = builder
            .build_load(i32t, phase_ptr, "pdosc_phase")
            .unwrap()
            .into_int_value();
        let out = pd_osc_out(module, builder, f32t, i32t, hi, i32t.const_zero());
        let next = builder.build_int_add(hi, inc, "pdosc1_next").unwrap();
        builder.build_store(phase_ptr, next).unwrap();
        return out;
    }
    let lop = pd_osc_word(builder, i32t, phase_ptr, 1, "pdosc_lop");
    let hi = builder
        .build_load(i32t, phase_ptr, "pdosc_phase")
        .unwrap()
        .into_int_value();
    let lo = builder
        .build_load(i32t, lop, "pdosc_plo")
        .unwrap()
        .into_int_value();
    let out = pd_osc_out(module, builder, f32t, i32t, hi, lo);
    let s = builder.build_int_add(lo, steplo, "pdosc_ls").unwrap();
    let carry = builder
        .build_right_shift(s, i32t.const_int(11, false), false, "pdosc_carry")
        .unwrap();
    let lo2 = builder
        .build_and(s, i32t.const_int(2047, false), "pdosc_lo2")
        .unwrap();
    let h1 = builder.build_int_add(hi, inc, "pdosc_h1").unwrap();
    let next = builder.build_int_add(h1, carry, "pdosc_next").unwrap();
    pd_osc_store(builder, i32t, phase_ptr, lop, next, lo2, run, period);
    out
}

/// [`pd_osc_step`] for a signal frequency on a target with a double-precision FPU
/// (`compile::lowering_has_double_fpu`): the same output and state, the step `q_in = in * f2sc` (2^-32 cycles, f32)
/// added as Pd adds it, in double ([`pd_phase_add_f64`]), in place of the 32-bit split ([`pd_osc_split_sig`]) and
/// its carry. The phase as a double is `1.5 * 2^41 + (word 0 * 2^11 + word 1) * 2^-11` in 2^-32 cycles: Pd's
/// `dphase` (`UNITBIT32` plus the phase in table units, `d_osc.h` OSCPERF) times 2^21, so both have the same
/// grid, 2^-43 cycles, and the add rounds the same sum the same way (nearest, ties to even). Its bit pattern is
/// `0x42880000 | word 0 >> 21` over `word 0 << 11 | word 1`, and the sum's low 43 mantissa bits are the next
/// (word 0, word 1). Bit for bit [`pd_osc_step`] of [`pd_osc_split_sig`]'s step while the sum stays in the
/// double's binade, a step below 255 cycles a sample in magnitude (Pd's own `dphase` leaves its binade once a
/// tick's steps pass 256 cycles).
#[allow(clippy::too_many_arguments)]
pub(super) fn pd_osc_step_f64<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    phase_ptr: PointerValue<'ctx>,
    q_in: FloatValue<'ctx>,
    run: bool,
    period: u64,
) -> FloatValue<'ctx> {
    let lop = pd_osc_word(builder, i32t, phase_ptr, 1, "pdosd_lop");
    let hi = builder
        .build_load(i32t, phase_ptr, "pdosd_phase")
        .unwrap()
        .into_int_value();
    let lo = builder
        .build_load(i32t, lop, "pdosd_plo")
        .unwrap()
        .into_int_value();
    let out = pd_osc_out(module, builder, f32t, i32t, hi, lo);
    let top = builder
        .build_right_shift(hi, i32t.const_int(21, false), false, "pdosd_top")
        .unwrap();
    let dhi = builder
        .build_or(top, i32t.const_int(0x4288_0000, false), "pdosd_dhi")
        .unwrap();
    let his = builder
        .build_left_shift(hi, i32t.const_int(11, false), "pdosd_his")
        .unwrap();
    let dlo = builder.build_or(his, lo, "pdosd_dlo").unwrap();
    let (nlo, nhi) = pd_phase_add_f64(builder, i32t, dhi, dlo, q_in, "pdosd");
    let lo2 = builder
        .build_and(nlo, i32t.const_int(2047, false), "pdosd_lo2")
        .unwrap();
    let nl = builder
        .build_right_shift(nlo, i32t.const_int(11, false), false, "pdosd_nl")
        .unwrap();
    let nh = builder
        .build_left_shift(nhi, i32t.const_int(21, false), "pdosd_nh")
        .unwrap();
    let next = builder.build_or(nl, nh, "pdosd_next").unwrap();
    pd_osc_store(builder, i32t, phase_ptr, lop, next, lo2, run, period);
    out
}

/// Pd's double add of a phase step (`d_osc.c` phasor_perform, `d_osc.h` OSCPERF: `dphase += *in * conv`, the
/// product a float, the add a double): the double whose bit pattern is `hi_w` over `lo_w` plus the f32 `step`,
/// extended exactly; returns the sum's (low, high) 32-bit words. The caller picks the double's binade so that its
/// ULP is the phase's grid unit and the step is in that unit (an exact power-of-two scale of Pd's), so the sum
/// rounds as Pd's does, to the nearest unit, ties to even.
pub(super) fn pd_phase_add_f64<'ctx>(
    builder: &Builder<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    hi_w: IntValue<'ctx>,
    lo_w: IntValue<'ctx>,
    step: FloatValue<'ctx>,
    name: &str,
) -> (IntValue<'ctx>, IntValue<'ctx>) {
    let c = i32t.get_context();
    let i64t = c.i64_type();
    let f64t = c.f64_type();
    let h64 = builder
        .build_int_z_extend(hi_w, i64t, &format!("{}_h64", name))
        .unwrap();
    let hs = builder
        .build_left_shift(h64, i64t.const_int(32, false), &format!("{}_hs", name))
        .unwrap();
    let l64 = builder
        .build_int_z_extend(lo_w, i64t, &format!("{}_l64", name))
        .unwrap();
    let bits = builder
        .build_or(hs, l64, &format!("{}_bits", name))
        .unwrap();
    let d = builder
        .build_bit_cast(bits, f64t, &format!("{}_d", name))
        .unwrap()
        .into_float_value();
    let s = builder
        .build_float_ext(step, f64t, &format!("{}_s", name))
        .unwrap();
    let sum = builder
        .build_float_add(d, s, &format!("{}_sum", name))
        .unwrap();
    let nb = builder
        .build_bit_cast(sum, i64t, &format!("{}_nb", name))
        .unwrap()
        .into_int_value();
    let nlo = builder
        .build_int_truncate(nb, i32t, &format!("{}_nlo", name))
        .unwrap();
    let nbh = builder
        .build_right_shift(
            nb,
            i64t.const_int(32, false),
            false,
            &format!("{}_nbh", name),
        )
        .unwrap();
    let nhi = builder
        .build_int_truncate(nbh, i32t, &format!("{}_nhi", name))
        .unwrap();
    (nlo, nhi)
}

/// The double whose bit pattern is `hi` over `lo`.
fn f64_of_words<'ctx>(
    builder: &Builder<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    hi: IntValue<'ctx>,
    lo: IntValue<'ctx>,
    name: &str,
) -> FloatValue<'ctx> {
    let c = i32t.get_context();
    let i64t = c.i64_type();
    let h64 = builder
        .build_int_z_extend(hi, i64t, &format!("{}_h64", name))
        .unwrap();
    let hs = builder
        .build_left_shift(h64, i64t.const_int(32, false), &format!("{}_hs", name))
        .unwrap();
    let l64 = builder
        .build_int_z_extend(lo, i64t, &format!("{}_l64", name))
        .unwrap();
    let bits = builder
        .build_or(hs, l64, &format!("{}_bits", name))
        .unwrap();
    builder
        .build_bit_cast(bits, c.f64_type(), &format!("{}_d", name))
        .unwrap()
        .into_float_value()
}

/// The (low, high) 32-bit words of the double `d`'s bit pattern.
fn words_of_f64<'ctx>(
    builder: &Builder<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    d: FloatValue<'ctx>,
    name: &str,
) -> (IntValue<'ctx>, IntValue<'ctx>) {
    let i64t = i32t.get_context().i64_type();
    let nb = builder
        .build_bit_cast(d, i64t, &format!("{}_nb", name))
        .unwrap()
        .into_int_value();
    let lo = builder
        .build_int_truncate(nb, i32t, &format!("{}_lo", name))
        .unwrap();
    let nbh = builder
        .build_right_shift(
            nb,
            i64t.const_int(32, false),
            false,
            &format!("{}_nbh", name),
        )
        .unwrap();
    let hi = builder
        .build_int_truncate(nbh, i32t, &format!("{}_hi", name))
        .unwrap();
    (lo, hi)
}

/// The double phase a run carries for a pd osc slot at `phase_ptr` on a target with a double-precision FPU
/// (`abi::emit_block_loop`), read from the slot's words at the run's start: for an exact `osc~` (`osc`) the double of
/// [`pd_osc_step_f64`], `0x42880000 | word 0 >> 21` over `word 0 << 11 | word 1` (2^-43 cycles a unit), for a
/// `phasor~` that of its signal step, `0x43380000` over word 0 (2^-32 cycles a unit). Each sample of the run then
/// adds its step to it as Pd adds it to its `dphase` ([`pd_osc_run_sample_f64`], [`pd_phasor_run_sample_f64`]), with
/// no store and no rebuild, and the run's end stores it back ([`pd_phase_run_store`]). Within the double's binade
/// (a run's steps below 255 cycles in all for an `osc~`, 2^19 for a `phasor~`) the sum keeps the unit and each add
/// rounds as the per-sample form's does (the two sums differ by whole cycles, a multiple of an even number of
/// units), so the samples and the stored words are bit for bit the per-sample form's.
pub(super) fn pd_phase_run_load<'ctx>(
    builder: &Builder<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    phase_ptr: PointerValue<'ctx>,
    osc: bool,
    name: &str,
) -> FloatValue<'ctx> {
    let hi0 = builder
        .build_load(i32t, phase_ptr, &format!("{}_w0", name))
        .unwrap()
        .into_int_value();
    if !osc {
        return f64_of_words(builder, i32t, i32t.const_int(0x4338_0000, false), hi0, name);
    }
    let lop = pd_osc_word(builder, i32t, phase_ptr, 1, &format!("{}_w1p", name));
    let lo0 = builder
        .build_load(i32t, lop, &format!("{}_w1", name))
        .unwrap()
        .into_int_value();
    let top = builder
        .build_right_shift(
            hi0,
            i32t.const_int(21, false),
            false,
            &format!("{}_top", name),
        )
        .unwrap();
    let dhi = builder
        .build_or(
            top,
            i32t.const_int(0x4288_0000, false),
            &format!("{}_dhi", name),
        )
        .unwrap();
    let his = builder
        .build_left_shift(hi0, i32t.const_int(11, false), &format!("{}_his", name))
        .unwrap();
    let dlo = builder
        .build_or(his, lo0, &format!("{}_dlo", name))
        .unwrap();
    f64_of_words(builder, i32t, dhi, dlo, name)
}

/// The run's end of [`pd_phase_run_load`]: the slot's words from the run's last double phase `d`, an exact `osc~`'s
/// word 0 and word 1 (as [`pd_osc_step_f64`] splits its sum), a `phasor~`'s word 0 (the low word: Pd's block-end
/// `x_phase`, the phase less its whole cycles). An `osc~`'s tick-end rounding follows where the run ends a tick
/// (`abi::emit_tick_run_end`, [`pd_osc_tick_round`]).
pub(super) fn pd_phase_run_store<'ctx>(
    builder: &Builder<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    phase_ptr: PointerValue<'ctx>,
    d: FloatValue<'ctx>,
    osc: bool,
    name: &str,
) {
    let (nlo, nhi) = words_of_f64(builder, i32t, d, name);
    if !osc {
        builder.build_store(phase_ptr, nlo).unwrap();
        return;
    }
    let lo2 = builder
        .build_and(nlo, i32t.const_int(2047, false), &format!("{}_lo2", name))
        .unwrap();
    let nl = builder
        .build_right_shift(
            nlo,
            i32t.const_int(11, false),
            false,
            &format!("{}_nl", name),
        )
        .unwrap();
    let nh = builder
        .build_left_shift(nhi, i32t.const_int(21, false), &format!("{}_nh", name))
        .unwrap();
    let next = builder.build_or(nl, nh, &format!("{}_next", name)).unwrap();
    let lop = pd_osc_word(builder, i32t, phase_ptr, 1, &format!("{}_w1p", name));
    builder.build_store(phase_ptr, next).unwrap();
    builder.build_store(lop, lo2).unwrap();
}

/// One sample of an exact pd `osc~` of a signal frequency whose run carries its double phase `d`
/// ([`pd_phase_run_load`]): [`pd_osc_out`] at the phase, read off the double's bits (the table index is the high
/// word's low 11 bits, the 32 bits below it the low word), and the next double phase, `d` plus the step `q_in`
/// (2^-32 cycles, f32) extended exactly; returns (output, next).
pub(super) fn pd_osc_run_sample_f64<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    d: FloatValue<'ctx>,
    q_in: FloatValue<'ctx>,
) -> (FloatValue<'ctx>, FloatValue<'ctx>) {
    let (lo, hi) = words_of_f64(builder, i32t, d, "pdosr");
    let idx = builder
        .build_and(hi, i32t.const_int(2047, false), "pdosr_idx")
        .unwrap();
    let frf = builder
        .build_unsigned_int_to_float(lo, f32t, "pdosr_frf")
        .unwrap();
    let frac = builder
        .build_float_mul(frf, f32t.const_float(2.0f64.powi(-32)), "pdosr_frac")
        .unwrap();
    let out = pd_tab_lerp(module, builder, f32t, i32t, idx, frac);
    let s = builder
        .build_float_ext(q_in, d.get_type(), "pdosr_s")
        .unwrap();
    let next = builder.build_float_add(d, s, "pdosr_sum").unwrap();
    (out, next)
}

/// One sample of a pd `phasor~` of a signal frequency whose run carries its double phase `d`
/// ([`pd_phase_run_load`]): [`pd_phase_out`] of the double's low word, and `d` plus the step `q_in` (2^-32 cycles,
/// f32) extended exactly; returns (output, next).
pub(super) fn pd_phasor_run_sample_f64<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    d: FloatValue<'ctx>,
    q_in: FloatValue<'ctx>,
) -> (FloatValue<'ctx>, FloatValue<'ctx>) {
    let (lo, _) = words_of_f64(builder, i32t, d, "pdphr");
    let out = pd_phase_out(builder, f32t, lo);
    let s = builder
        .build_float_ext(q_in, d.get_type(), "pdphr_s")
        .unwrap();
    let next = builder.build_float_add(d, s, "pdphr_sum").unwrap();
    (out, next)
}

/// Store an exact pd `osc~` slot's next phase (`next`, word 0, and `lo2`, word 1; [`PD_OSC_WORDS`]) after a
/// sample: as it is in a tick run (`run`), else with the block count advanced and Pd's block-end wrap after the
/// `period`th sample of a block.
#[allow(clippy::too_many_arguments)]
fn pd_osc_store<'ctx>(
    builder: &Builder<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    phase_ptr: PointerValue<'ctx>,
    lop: PointerValue<'ctx>,
    next: IntValue<'ctx>,
    lo2: IntValue<'ctx>,
    run: bool,
    period: u64,
) {
    if run {
        builder.build_store(phase_ptr, next).unwrap();
        builder.build_store(lop, lo2).unwrap();
        return;
    }
    // Pd's block-end wrap (PD_OSC_WORDS): after the `period`th sample of a block, round the 43-bit
    // phase to 2^-32 cycles, nearest, ties to even (the parity is word 0's low bit).
    let cp = pd_osc_word(builder, i32t, phase_ptr, 3, "pdosc_cntp");
    let cnt = builder
        .build_load(i32t, cp, "pdosc_cnt")
        .unwrap()
        .into_int_value();
    let cnt1 = builder
        .build_int_add(cnt, i32t.const_int(1, false), "pdosc_cnt1")
        .unwrap();
    let wrap = builder
        .build_int_compare(
            IntPredicate::EQ,
            cnt1,
            i32t.const_int(period, false),
            "pdosc_wrap",
        )
        .unwrap();
    let half = i32t.const_int(1024, false);
    let gt = builder
        .build_int_compare(IntPredicate::UGT, lo2, half, "pdosc_gt")
        .unwrap();
    let eq = builder
        .build_int_compare(IntPredicate::EQ, lo2, half, "pdosc_eq")
        .unwrap();
    let odd = builder
        .build_int_truncate(next, i32t.get_context().bool_type(), "pdosc_odd")
        .unwrap();
    let tie_up = builder.build_and(eq, odd, "pdosc_tieup").unwrap();
    let up = builder.build_or(gt, tie_up, "pdosc_up").unwrap();
    let upi = builder.build_int_z_extend(up, i32t, "pdosc_upi").unwrap();
    let rounded = builder.build_int_add(next, upi, "pdosc_rnd").unwrap();
    let hi_out = builder
        .build_select(wrap, rounded, next, "pdosc_hi_out")
        .unwrap()
        .into_int_value();
    let lo_out = builder
        .build_select(wrap, i32t.const_zero(), lo2, "pdosc_lo_out")
        .unwrap()
        .into_int_value();
    let cnt_out = builder
        .build_select(wrap, i32t.const_zero(), cnt1, "pdosc_cnt_out")
        .unwrap()
        .into_int_value();
    builder.build_store(phase_ptr, hi_out).unwrap();
    builder.build_store(lop, lo_out).unwrap();
    builder.build_store(cp, cnt_out).unwrap();
}

/// Pd's block-end wrap of an exact pd `osc~` slot at `phase_ptr` ([`PD_OSC_WORDS`]), for a tick run that
/// ends a tick (`abi::emit_tick_run_end`): the 43-bit phase rounded to 2^-32 cycles, nearest, ties to
/// even (the parity is word 0's low bit), word 1 then 0. The same rounding [`pd_osc_step`] does after a
/// block's 64th sample when it counts per sample.
pub(super) fn pd_osc_tick_round<'ctx>(
    builder: &Builder<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    phase_ptr: PointerValue<'ctx>,
) {
    let lop = pd_osc_word(builder, i32t, phase_ptr, 1, "pdosc_tr_lop");
    let hi = builder
        .build_load(i32t, phase_ptr, "pdosc_tr_hi")
        .unwrap()
        .into_int_value();
    let lo = builder
        .build_load(i32t, lop, "pdosc_tr_lo")
        .unwrap()
        .into_int_value();
    let half = i32t.const_int(1024, false);
    let gt = builder
        .build_int_compare(IntPredicate::UGT, lo, half, "pdosc_tr_gt")
        .unwrap();
    let eq = builder
        .build_int_compare(IntPredicate::EQ, lo, half, "pdosc_tr_eq")
        .unwrap();
    let odd = builder
        .build_int_truncate(hi, i32t.get_context().bool_type(), "pdosc_tr_odd")
        .unwrap();
    let tie_up = builder.build_and(eq, odd, "pdosc_tr_tieup").unwrap();
    let up = builder.build_or(gt, tie_up, "pdosc_tr_up").unwrap();
    let upi = builder
        .build_int_z_extend(up, i32t, "pdosc_tr_upi")
        .unwrap();
    let rounded = builder.build_int_add(hi, upi, "pdosc_tr_rnd").unwrap();
    builder.build_store(phase_ptr, rounded).unwrap();
    builder.build_store(lop, i32t.const_zero()).unwrap();
}

/// Pd's `osc~` output at the phase (`hi` uint32 cycles on 2^-32, `lo` the 11 bits
/// below): table index = the top 11 bits of `hi`; fraction = the 32 bits below the index (2^-32
/// table units, as Pd's double) rounded to float (uitofp, nearest; the scale is exact).
pub(super) fn pd_osc_out<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    hi: IntValue<'ctx>,
    lo: IntValue<'ctx>,
) -> FloatValue<'ctx> {
    let idx = builder
        .build_right_shift(hi, i32t.const_int(21, false), false, "pdosc_idx")
        .unwrap();
    let m = builder
        .build_and(hi, i32t.const_int(0x1F_FFFF, false), "pdosc_m")
        .unwrap();
    let ms = builder
        .build_left_shift(m, i32t.const_int(11, false), "pdosc_ms")
        .unwrap();
    // `osc-1word`: a constant-zero `lo` (the 1-word phase) needs no `or` (no mid-end
    // pass folds it); libpd's `lo` is a load.
    let fr = if lo.is_const() && lo.get_zero_extended_constant() == Some(0) {
        ms
    } else {
        builder.build_or(ms, lo, "pdosc_fr").unwrap()
    };
    let frf = builder
        .build_unsigned_int_to_float(fr, f32t, "pdosc_frf")
        .unwrap();
    let frac = builder
        .build_float_mul(frf, f32t.const_float(2.0f64.powi(-32)), "pdosc_frac")
        .unwrap();
    pd_tab_lerp(module, builder, f32t, i32t, idx, frac)
}

/// Pd's `cos~` of one input sample (`d_osc.h` COSPERF): `t = in * 2048.f`, index =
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
        .build_and(
            i,
            i32t.const_int((PD_COSTABSIZE - 1) as u64, false),
            "pdcos_idx",
        )
        .unwrap();
    pd_tab_lerp(module, builder, f32t, i32t, idx, frac)
}

/// 2^23: the smallest f32 magnitude at which every f32 is an integer (the unit is the ulp).
const RINT_MAGIC: f64 = 8388608.0;

/// A one-argument f32 intrinsic (`llvm.fabs.f32`), declared lazily.
fn intr1_f32<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    iname: &str,
    v: FloatValue<'ctx>,
    name: &str,
) -> FloatValue<'ctx> {
    let func = module.get_function(iname).unwrap_or_else(|| {
        let ty = f32t.fn_type(&[f32t.into()], false);
        module.add_function(iname, ty, None)
    });
    builder
        .build_call(func, &[v.into()], name)
        .unwrap()
        .try_as_basic_value()
        .basic()
        .unwrap()
        .into_float_value()
}

/// `llvm.copysign.f32(mag, sgn)`, declared lazily.
fn copysign_f32<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    mag: FloatValue<'ctx>,
    sgn: FloatValue<'ctx>,
    name: &str,
) -> FloatValue<'ctx> {
    let func = module.get_function("llvm.copysign.f32").unwrap_or_else(|| {
        let ty = f32t.fn_type(&[f32t.into(), f32t.into()], false);
        module.add_function("llvm.copysign.f32", ty, None)
    });
    builder
        .build_call(func, &[mag.into(), sgn.into()], name)
        .unwrap()
        .try_as_basic_value()
        .basic()
        .unwrap()
        .into_float_value()
}

/// `fptosi(rint(v))` to `ity` (i32 or i64) with no libm call; `llvm.rint.f32`
/// is a newlib `rintf` call on thumbv7em (Cortex-M4F has no
/// `vrint`; x86-64 already folds `fptosi(rint)` into one `cvtss2si`, wasm32 has `f32.nearest`).
/// The float part equals `rint(v)` (round to nearest, ties to even, the default mode) for every
/// f32 with a nonzero result: for `|v| < 2^23`, with `c = copysign(2^23, v)`, `v + c` has
/// magnitude in [2^23, 2^24], where the f32 unit is 1, so the add rounds `v` to an integer,
/// nearest, ties to even (2^23 is even, so the parity of `v + c` is that of the result), and
/// `(v + c) - c` is exact (two integers below 2^25 that differ by at most 2^23); `|v| >= 2^23`
/// (already an integer) passes through. A zero result may be +0 where `rint` gives -0
/// (`rint(-0.3)`); the conversion maps both to 0, so the integer equals `fptosi(rint(v))` wherever
/// that is defined (|rint(v)| below 2^31 resp. 2^63). No fast-math flags: LLVM must not
/// reassociate the add and subtract. Proven on every f32 in pdosc_tests.rs.
pub(super) fn lrint_f32<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    ity: inkwell::types::IntType<'ctx>,
    v: FloatValue<'ctx>,
    name: &str,
) -> IntValue<'ctx> {
    let a = intr1_f32(module, builder, f32t, "llvm.fabs.f32", v, "rint_abs");
    let small = builder
        .build_float_compare(
            inkwell::FloatPredicate::OLT,
            a,
            f32t.const_float(RINT_MAGIC),
            "rint_small",
        )
        .unwrap();
    let c = copysign_f32(
        module,
        builder,
        f32t,
        f32t.const_float(RINT_MAGIC),
        v,
        "rint_c",
    );
    let s = builder.build_float_add(v, c, "rint_s").unwrap();
    let d = builder.build_float_sub(s, c, "rint_d").unwrap();
    let r = builder
        .build_select(small, d, v, "rint_r")
        .unwrap()
        .into_float_value();
    builder.build_float_to_signed_int(r, ity, name).unwrap()
}

/// `fptosi(rint(v))` as i32 for a `v` in [-2^22, 2^22], in the integer domain:
/// `bits(v + 1.5 * 2^23) - bits(1.5 * 2^23)`, one add, a move and an integer subtract. In [-2^22, 2^22]
/// the sum is in [2^23, 2^24] (unit 1), so it is `rint(v) + 1.5 * 2^23` exactly (the constant is even,
/// so a tie rounds `v` to even), and in that binade (and at 2^24, the next pattern) an f32's bit
/// pattern is `bits(2^23) + (value - 2^23)`. Outside [-2^22, 2^22] it is NOT rint (NaN gives garbage,
/// as fptosi gives poison). The only caller is the per-sample osc~ split ([`pd_osc_split_sig`]), whose
/// `xl` is in (-2048, 2048).
pub(super) fn lrint_small_i32<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    v: FloatValue<'ctx>,
    name: &str,
) -> IntValue<'ctx> {
    let s = builder
        .build_float_add(v, f32t.const_float(1.5 * RINT_MAGIC), "rintp_s")
        .unwrap();
    let b = builder
        .build_bit_cast(s, i32t, "rintp_b")
        .unwrap()
        .into_int_value();
    builder
        .build_int_sub(b, i32t.const_int(0x4B40_0000, false), name)
        .unwrap()
}

/// Pd's per-sample phase step `conv = (float)(1./sr)` scaled to the 2^-32 grid:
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

/// A step on the 2^-32 grid from `x = in * conv * 2^32` (f32), as Pd's double add
/// `dphase += in * conv` rounds it: to the NEAREST unit, ties to even ([`lrint_f32`]). A tie
/// (only when |in * conv| < 2^-9) rounds the SUM to even in Pd; with the phase even (it starts at
/// 0 and an even phase plus an even step stays even) that is the same; docs/DESIGN-compat.md.
///
/// The step is `rint(x)` mod 2^32 for ANY finite f32 `x` (any
/// frequency; Pd's double phase takes any step, and its low 32 mantissa bits are the step mod
/// 2^32 while the phase stays in UNITBIT32's binade, docs/DESIGN-compat.md "above sr/2"), one form
/// for the per-sample signal-rate step and the init / message-time increment, call-free and with
/// no 64-bit conversion (a straight conversion to i32 overflows at |f| >= sr/2, and one through
/// i64 is a libcall on thumbv7em):
///   m = (x + C) - C, C = 1.5 * 2^55: x rounded to a multiple of 2^32 (nearest, ties to even), exact
///     for |x| <= 2^54 (x + C then lies in [2^55, 2^56], where the f32 unit is 2^32);
///   r = x - m in [-2^31, 2^31], exact (|x| < 2^31 gives m = 0 and r = x; otherwise both are
///     multiples of x's unit, at least 2^8, and r needs at most 24 bits);
///   rint(r) as in [`lrint_f32`] (r is non-integral only when |x| < 2^23);
///   r = +-2^31 (a tie, e.g. exactly sr/2) and any non-finite or |x| > 2^54 input give -2^31
///     (0x80000000, = 2^31 mod 2^32), so the conversion is always in range.
///
/// `odd` (the per-sample form passes the phase's low bit): Pd rounds the SUM `phase + x` to even,
/// which is `phase + rint(x)` only for an even phase. A step at or above 2^23 units (|f| >= sr/512)
/// is an integer and can be odd, so a signal-rate phasor~ reaches odd phases, and a later tie
/// (`x` = k + 1/2, only below 2^23) from an odd phase takes the other neighbour, `rint(x) + 2 * (x -
/// rint(x))` (measured). `None` (init /
/// message time) keeps `rint(x)`: those increments are added to a phase taken as even.
pub(super) fn pd_step<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    x: FloatValue<'ctx>,
    odd: Option<IntValue<'ctx>>,
) -> IntValue<'ctx> {
    let cbig = f32t.const_float(1.5 * 2.0f64.powi(55));
    let s = builder.build_float_add(x, cbig, "pd_step_s").unwrap();
    let m = builder.build_float_sub(s, cbig, "pd_step_m").unwrap();
    let r = builder.build_float_sub(x, m, "pd_step_r").unwrap();
    let a = intr1_f32(module, builder, f32t, "llvm.fabs.f32", r, "pd_step_a");
    let small = builder
        .build_float_compare(
            inkwell::FloatPredicate::OLT,
            a,
            f32t.const_float(RINT_MAGIC),
            "pd_step_small",
        )
        .unwrap();
    let c = copysign_f32(
        module,
        builder,
        f32t,
        f32t.const_float(RINT_MAGIC),
        r,
        "pd_step_c",
    );
    let rs = builder.build_float_add(r, c, "pd_step_rs").unwrap();
    let rd = builder.build_float_sub(rs, c, "pd_step_rd").unwrap();
    let rr = builder
        .build_select(small, rd, r, "pd_step_rr")
        .unwrap()
        .into_float_value();
    let rr = match odd {
        None => rr,
        Some(odd) => {
            // d = r - rint(r) is exact (|d| <= 1/2; 0 at and above 2^23); a tie is |d| = 1/2.
            let d = builder.build_float_sub(r, rr, "pd_step_d").unwrap();
            let ad = intr1_f32(module, builder, f32t, "llvm.fabs.f32", d, "pd_step_ad");
            let tie = builder
                .build_float_compare(
                    inkwell::FloatPredicate::OEQ,
                    ad,
                    f32t.const_float(0.5),
                    "pd_step_tie",
                )
                .unwrap();
            let fix = builder.build_and(tie, odd, "pd_step_fix").unwrap();
            let d2 = builder.build_float_add(d, d, "pd_step_d2").unwrap();
            let alt = builder.build_float_add(rr, d2, "pd_step_alt").unwrap();
            builder
                .build_select(fix, alt, rr, "pd_step_ro")
                .unwrap()
                .into_float_value()
        }
    };
    let in_range = builder
        .build_float_compare(
            inkwell::FloatPredicate::OLT,
            a,
            f32t.const_float(2.0f64.powi(31)),
            "pd_step_ok",
        )
        .unwrap();
    let rf = builder
        .build_select(
            in_range,
            rr,
            f32t.const_float(-(2.0f64.powi(31))),
            "pd_step_rf",
        )
        .unwrap()
        .into_float_value();
    builder
        .build_float_to_signed_int(rf, i32t, "pd_step")
        .unwrap()
}

/// The pd-mode increment of a constant or message-driven `phasor~` at frequency `f`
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
    pd_step(module, builder, f32t, i32t, x, None)
}

/// Emit a call to a two-operand f32 LLVM intrinsic (`llvm.maxnum.f32` /
/// `llvm.minnum.f32`), declaring it lazily the same way `llvm.fma.f32` /
/// `llvm.fabs.f32` are declared. No fast-math flags.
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

/// libm's `fmaxf(x, y)` (`is_max`) or `fminf(x, y)` as compares and selects: a NaN `x` gives `y`,
/// a NaN `y` gives `x`, else `x > y ? x : y` (`<` for min), so equal operands (signed zeros too)
/// give `y`, as newlib's does. A Cortex-M4 (no VMAXNM / VMINNM) lowers `llvm.maxnum` /
/// `llvm.minnum` to a libm call; this needs none. The NaN-`y` select is left out when `y` is a
/// constant that is not NaN.
pub(super) fn build_libm_fminmax<'ctx>(
    builder: &Builder<'ctx>,
    is_max: bool,
    x: FloatValue<'ctx>,
    y: FloatValue<'ctx>,
    name: &str,
) -> FloatValue<'ctx> {
    use inkwell::FloatPredicate as FP;
    let p = if is_max { FP::OGT } else { FP::OLT };
    let y_never_nan = y.get_constant().is_some_and(|(v, _)| !v.is_nan());
    let c = builder
        .build_float_compare(p, x, y, &format!("{name}_c"))
        .unwrap();
    let s_name = if y_never_nan {
        name.to_string()
    } else {
        format!("{name}_s")
    };
    let s = builder
        .build_select(c, x, y, &s_name)
        .unwrap()
        .into_float_value();
    if y_never_nan {
        return s;
    }
    let yn = builder
        .build_float_compare(FP::UNO, y, y, &format!("{name}_yn"))
        .unwrap();
    builder
        .build_select(yn, x, s, name)
        .unwrap()
        .into_float_value()
}

/// hvcc's per-sample `fmaxf(x, y)` (`is_max`) or `fminf(x, y)`: the `llvm.maxnum.f32` / `llvm.minnum.f32` call
/// where the target has a float min / max instruction ([`crate::compile::lowering_has_float_min_max`]), so native,
/// wasm32 and the Cortex-M7 keep one instruction (and `-ffast-math`'s `nnan` marks the call); on the Cortex-M4F
/// [`build_libm_fminmax`]'s compares and selects, the same values without newlib's call per sample.
pub(super) fn build_hv_fminmax<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    is_max: bool,
    x: FloatValue<'ctx>,
    y: FloatValue<'ctx>,
    name: &str,
) -> FloatValue<'ctx> {
    if crate::compile::lowering_has_float_min_max() {
        let intrinsic = if is_max {
            "llvm.maxnum.f32"
        } else {
            "llvm.minnum.f32"
        };
        build_fp_binop_intrinsic(module, builder, f32t, intrinsic, x, y, name)
    } else {
        build_libm_fminmax(builder, is_max, x, y, name)
    }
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

/// A unary f32 intrinsic call (`Signal::Unary`): `llvm.fabs.f32` /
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

/// hvcc's `__log2~f` HV_SIMD_NONE (docs/DESIGN-log2.md §3):
/// `1.442695040888963f * logf(x)`. A call to the external libm `logf` (the
/// target libc resolves it at link time: glibc native, wasi-libc wasm, newlib
/// thumbv7em), marked `nobuiltin` at the call site so LLVM neither constant-
/// folds it with the host's math, nor vectorises it through a veclib, nor
/// rewrites it to `llvm.log.f32`; then ONE plain `fmul` by the binary32
/// constant 0x3FB8AA3B, constant first as in the C. No fast-math flag.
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

/// A call to the external libm float function `name`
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

/// vanilla Pd 0.56-5's signal `mtof~` .. `rmstodb~` (d_math.c) on one sample,
/// the libpd / pdlang mode kernel, as libpd.a's `d_math.o` computes it
/// (`objdump -d d_math.o`): float compares and clamps (`comiss`, `minss`,
/// `maxss`), the arithmetic in double with the target libm's `exp` / `log` (`nobuiltin`), one `fptrunc`.
/// Separate `fmul` / `fadd` / `fsub`, no flags. The double constants are d_math.o's, the same bit patterns
/// as x_acoustics.o's (`control::pd_acoustic_k`, checked by `consts.py`).
/// - mtof~: `x <= -1500` -> 0; else `exp((double)(x < 1499 ? x : 1499) * A) * B`.
/// - ftom~: `x > 0` ? `log((double)x * A) * B` : -1500.
/// - powtodb~ / rmstodb~: `x <= 0` -> 0; else `r = (float)(log((double)x) * K + 100)`, `r > 0 ? r : 0`.
/// - dbtopow~ / dbtorms~: `x <= 0` -> 0; else `exp(((double)(x < M ? x : M) - 100) * K)` (M = 870 / 485).
///
/// A NaN input takes the `comiss` branches (mtof~ / dbtopow~ / dbtorms~ clamp it to M, ftom~ -1500,
/// powtodb~ / rmstodb~ 0). libpd.a's 4-wide main loop calls glibc's libmvec `_ZGVbN2v_exp` / `_ZGVbN2v_log`
/// rather than `exp` / `log`; after the rounding to float the two agree on every probe measured (RESULTS.md).
///
/// Under `-fprecision=single` ([`crate::compile::lowering_precision`]) the kernel is
/// [`pd_acoustic_single_f32`] instead.
pub(super) fn pd_acoustic_f32<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    op: UnOp,
    x: FloatValue<'ctx>,
) -> FloatValue<'ctx> {
    if crate::compile::lowering_precision() == crate::compile::Precision::Single {
        return pd_acoustic_single_f32(module, builder, f32t, op, x);
    }
    use inkwell::FloatPredicate as FP;
    use pdlang_control::control::pd_acoustic_k as K;
    let b = builder;
    let f64t = module.get_context().f64_type();
    let kd = |bits: u64| f64t.const_float(f64::from_bits(bits));
    let kf = |v: f32| f32t.const_float(v.into());
    let sel = |c, p: FloatValue<'ctx>, q: FloatValue<'ctx>| {
        b.build_select(c, p, q, "pdsa_s")
            .unwrap()
            .into_float_value()
    };
    let cmp =
        |p: FP, v: FloatValue<'ctx>, k: f32| b.build_float_compare(p, v, kf(k), "pdsa_c").unwrap();
    // `x < m ? x : m` (`minss x, m`: a NaN gives m).
    let clamp = |m: f32| sel(cmp(FP::OLT, x, m), x, kf(m));
    let ext = |v: FloatValue<'ctx>| b.build_float_ext(v, f64t, "pdsa_d").unwrap();
    let mul = |p, q| b.build_float_mul(p, q, "pdsa_m").unwrap();
    let call = |v: FloatValue<'ctx>| libm_call_f32(module, b, f64t, op.intrinsic(), &[v]);
    let trunc = |v: FloatValue<'ctx>| b.build_float_trunc(v, f32t, "pdsa_f").unwrap();
    match op {
        UnOp::PdMtof => {
            let lo = cmp(FP::OLE, x, -1500.0);
            let e = call(mul(ext(clamp(1499.0)), kd(K::MTOF_A)));
            sel(lo, kf(0.0), trunc(mul(e, kd(K::MTOF_B))))
        }
        UnOp::PdFtom => {
            let pos = cmp(FP::OGT, x, 0.0);
            let l = call(mul(ext(x), kd(K::FTOM_A)));
            sel(pos, trunc(mul(l, kd(K::FTOM_B))), kf(-1500.0))
        }
        UnOp::PdPowtodb | UnOp::PdRmstodb => {
            let kk = if op == UnOp::PdPowtodb {
                K::POWTODB_K
            } else {
                K::RMSTODB_K
            };
            let le = cmp(FP::OLE, x, 0.0);
            let l = mul(call(ext(x)), kd(kk));
            let r = trunc(b.build_float_add(l, kd(K::HUNDRED), "pdsa_a").unwrap());
            sel(le, kf(0.0), sel(cmp(FP::OGT, r, 0.0), r, kf(0.0)))
        }
        UnOp::PdDbtopow | UnOp::PdDbtorms => {
            let (m, kk) = if op == UnOp::PdDbtopow {
                (870.0, K::DBTOPOW_K)
            } else {
                (485.0, K::DBTORMS_K)
            };
            let le = cmp(FP::OLE, x, 0.0);
            let d = b
                .build_float_sub(ext(clamp(m)), kd(K::HUNDRED), "pdsa_b")
                .unwrap();
            sel(le, kf(0.0), trunc(call(mul(d, kd(kk)))))
        }
        _ => unreachable!("pd_acoustic_f32 called with {:?}", op),
    }
}

/// The binary32 constants of [`pd_acoustic_single_f32`]: each double of `control::pd_acoustic_k`
/// rounded to float, as C rounds `.0577622650f` or `(float)(LOGTEN * 0.05)` (the unit tests check
/// the literal ones against their decimal text).
pub(super) fn pd_acoustic_k_f32(bits: u64) -> f32 {
    f64::from_bits(bits) as f32
}

/// `-fprecision=single`: [`pd_acoustic_f32`]'s d_math.c forms in binary32 throughout, Pd's formula with
/// float constants, the float libm function (`expf` / `logf`, `nobuiltin`; `-fmath=host` makes them
/// `pdlang_expf` / `pdlang_logf`) and float arithmetic in Pd's order, no flags; the compares and
/// clamps are the double kernel's:
/// - mtof~: `x <= -1500` -> 0; else `B * expf(A * (x < 1499 ? x : 1499))`.
/// - ftom~: `x > 0` ? `B * logf(A * x)` : -1500.
/// - powtodb~ / rmstodb~: `x <= 0` -> 0; else `r = 100 + K * logf(x)`, `r > 0 ? r : 0`.
/// - dbtopow~ / dbtorms~: `x <= 0` -> 0; else `expf(K * ((x < M ? x : M) - 100))` (M = 870 / 485).
///
/// These are `harness/inexact/kernel_err.c`'s `single` case (docs/DESIGN-inexact.md section 3), whose
/// worst errors set the `single:` limits of `harness/inexact/limits.tsv`.
pub(super) fn pd_acoustic_single_f32<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    op: UnOp,
    x: FloatValue<'ctx>,
) -> FloatValue<'ctx> {
    use inkwell::FloatPredicate as FP;
    use pdlang_control::control::pd_acoustic_k as K;
    let b = builder;
    let kf = |v: f32| f32t.const_float(v.into());
    let kb = |bits: u64| kf(pd_acoustic_k_f32(bits));
    let sel = |c, p: FloatValue<'ctx>, q: FloatValue<'ctx>| {
        b.build_select(c, p, q, "pdsa_s")
            .unwrap()
            .into_float_value()
    };
    let cmp =
        |p: FP, v: FloatValue<'ctx>, k: f32| b.build_float_compare(p, v, kf(k), "pdsa_c").unwrap();
    let clamp = |m: f32| sel(cmp(FP::OLT, x, m), x, kf(m));
    let mul = |p, q| b.build_float_mul(p, q, "pdsa_m").unwrap();
    let name = match op.intrinsic() {
        "exp" => "expf",
        _ => "logf",
    };
    let call = |v: FloatValue<'ctx>| libm_call_f32(module, b, f32t, name, &[v]);
    match op {
        UnOp::PdMtof => {
            let lo = cmp(FP::OLE, x, -1500.0);
            let e = call(mul(kb(K::MTOF_A), clamp(1499.0)));
            sel(lo, kf(0.0), mul(kb(K::MTOF_B), e))
        }
        UnOp::PdFtom => {
            let pos = cmp(FP::OGT, x, 0.0);
            let l = call(mul(kb(K::FTOM_A), x));
            sel(pos, mul(kb(K::FTOM_B), l), kf(-1500.0))
        }
        UnOp::PdPowtodb | UnOp::PdRmstodb => {
            let kk = if op == UnOp::PdPowtodb {
                K::POWTODB_K
            } else {
                K::RMSTODB_K
            };
            let le = cmp(FP::OLE, x, 0.0);
            let l = mul(kb(kk), call(x));
            let r = b.build_float_add(kf(100.0), l, "pdsa_a").unwrap();
            sel(le, kf(0.0), sel(cmp(FP::OGT, r, 0.0), r, kf(0.0)))
        }
        UnOp::PdDbtopow | UnOp::PdDbtorms => {
            let (m, kk) = if op == UnOp::PdDbtopow {
                (870.0, K::DBTOPOW_K)
            } else {
                (485.0, K::DBTORMS_K)
            };
            let le = cmp(FP::OLE, x, 0.0);
            let d = b.build_float_sub(clamp(m), kf(100.0), "pdsa_b").unwrap();
            sel(le, kf(0.0), call(mul(kb(kk), d)))
        }
        _ => unreachable!("pd_acoustic_single_f32 called with {:?}", op),
    }
}

/// The base operand of [`pd_log_tilde_f32`], by the class of `log~` ([`LogClass`]).
pub(super) enum LogBase<'ctx> {
    /// `log~ <k>`: the creation argument, known at lowering.
    Const(f32),
    /// A base that is constant over the block, read as a value: the float last sent to the right inlet.
    Scalar(FloatValue<'ctx>),
    /// A signal on the right inlet, read per sample.
    Vector(FloatValue<'ctx>),
    /// A signal base read per sample under a value that is the main inlet's scalar (`LogClass::Reverse`).
    Reverse(FloatValue<'ctx>),
}

/// The multiplier of Pd's `log_tilde_perform_scalar` for a base known at lowering, `(base > 0 && base != 1) ? 1. /
/// log(base) : 1` stored in a `t_sample` (float); `log` is the host's libm `log` (`ln`), and under
/// `-fprecision=single` (`single`) `logf` with a float division.
fn log_tilde_const_mult(k: f32, single: bool) -> f32 {
    if !(k > 0.0 && k != 1.0) {
        1.0
    } else if single {
        1.0f32 / k.ln()
    } else {
        (1.0f64 / f64::from(k).ln()) as f32
    }
}

/// Vanilla Pd 0.56-5's signal `log~` on one sample (`src/d_arithmetic.c` `log_tilde_perform` /
/// `log_tilde_perform_scalar`), in libpd / pdlang mode. `x <= 0` gives -1000 (a NaN is not `<= 0` and reaches `log`).
/// The arithmetic is in double with the target libm's `log` (a `nobuiltin` call) and one `fptrunc` to float:
/// - [`LogBase::Vector`] (`log_tilde_perform`, `g` the base sample): `g == 1 || g <= 0` -> `logf(x)` (libpd.a's
///   `-ffast-math` build narrows that branch's `log(f)`, stored to a float, to the float function), else
///   `log(x) / log(g)` in double.
/// - [`LogBase::Scalar`] / [`LogBase::Const`] (`log_tilde_perform_scalar`): the multiplier is a float,
///   `(g > 0 && g != 1) ? (float) (1. / log(g)) : 1`; the result is `log(x) * multiplier`.
/// - [`LogBase::Reverse`] (`log_tilde_perform_reversescalar`, `x` the value scalar): `g <= 1` -> -1000, else `x < 0`
///   (Pd's `scalarin <- 0`) -> -1000, else `log(x) / log(g)` in double, so a value 0 gives -inf (a NaN base or value
///   passes both tests and reaches `log`). The `x <= 0` rule of the other classes does not apply.
///
/// A constant base's multiplier is computed at lowering ([`log_tilde_const_mult`]), so the `-fmath=host` import
/// replaces only the per-sample `log`. Under `-fprecision=single` ([`crate::compile::lowering_precision`]) every
/// step is binary32 with `logf` (Pd's formula, float arithmetic): `log(x) * multiplier` with `1.f / logf(g)`, and
/// `logf(x) / logf(g)`. No flags.
pub(super) fn pd_log_tilde_f32<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    x: FloatValue<'ctx>,
    base: LogBase<'ctx>,
) -> FloatValue<'ctx> {
    use inkwell::FloatPredicate as FP;
    let b = builder;
    let single = crate::compile::lowering_precision() == crate::compile::Precision::Single;
    let f64t = module.get_context().f64_type();
    let kf = |v: f32| f32t.const_float(v.into());
    let cmp =
        |p: FP, v: FloatValue<'ctx>, k: f32| b.build_float_compare(p, v, kf(k), "pdlg_c").unwrap();
    let sel = |c, p: FloatValue<'ctx>, q: FloatValue<'ctx>| {
        b.build_select(c, p, q, "pdlg_s")
            .unwrap()
            .into_float_value()
    };
    // `log` of a float value: the double libm function on its extension, or `logf` on the float.
    let log_of = |v: FloatValue<'ctx>| -> FloatValue<'ctx> {
        if single {
            libm_call_f32(module, b, f32t, "logf", &[v])
        } else {
            let d = b.build_float_ext(v, f64t, "pdlg_d").unwrap();
            libm_call_f32(module, b, f64t, "log", &[d])
        }
    };
    // The result of `log` in the working width, back to float.
    let to_f32 = |v: FloatValue<'ctx>| -> FloatValue<'ctx> {
        if single {
            v
        } else {
            b.build_float_trunc(v, f32t, "pdlg_f").unwrap()
        }
    };
    let lx = log_of(x);
    let one = if single {
        f32t.const_float(1.0)
    } else {
        f64t.const_float(1.0)
    };
    // `log(x) * multiplier` with a float multiplier (promoted to double in the double kernel).
    let scaled = |m: FloatValue<'ctx>| -> FloatValue<'ctx> {
        let m = if single {
            m
        } else {
            b.build_float_ext(m, f64t, "pdlg_m").unwrap()
        };
        to_f32(b.build_float_mul(lx, m, "pdlg_p").unwrap())
    };
    let out = match base {
        LogBase::Const(k) => scaled(kf(log_tilde_const_mult(k, single))),
        LogBase::Scalar(g) => {
            let pos = cmp(FP::OGT, g, 0.0);
            let ne1 = cmp(FP::UNE, g, 1.0);
            let ok = b.build_and(pos, ne1, "pdlg_ok").unwrap();
            let inv = to_f32(b.build_float_div(one, log_of(g), "pdlg_inv").unwrap());
            scaled(sel(ok, inv, kf(1.0)))
        }
        LogBase::Vector(g) => {
            let eq1 = cmp(FP::OEQ, g, 1.0);
            let le0 = cmp(FP::OLE, g, 0.0);
            let plain = b.build_or(eq1, le0, "pdlg_pl").unwrap();
            let q = to_f32(b.build_float_div(lx, log_of(g), "pdlg_q").unwrap());
            // libpd.a's `*out = log(f)` branch (`g == 1 || g <= 0`) is `logf(f)`: the `-ffast-math` build narrows a
            // `log` whose double result is stored to float. The `log(f) / log(g)` branch stays double (`divsd`).
            let plain_v = if single {
                lx
            } else {
                libm_call_f32(module, b, f32t, "logf", &[x])
            };
            sel(plain, plain_v, q)
        }
        LogBase::Reverse(g) => {
            let q = to_f32(b.build_float_div(lx, log_of(g), "pdlg_rq").unwrap());
            let low = b
                .build_or(cmp(FP::OLE, g, 1.0), cmp(FP::OLT, x, 0.0), "pdlg_rl")
                .unwrap();
            return sel(low, kf(-1000.0), q);
        }
    };
    sel(cmp(FP::OLE, x, 0.0), kf(-1000.0), out)
}

/// Vanilla Pd 0.56-5's signal `pow~` on one sample (`src/d_arithmetic.c` `pow_tilde_perform` and `_scalar`), in libpd /
/// pdlang mode, as libpd.a's `-ffast-math` `d_arithmetic.o` computes it: `f` the base (inlet 0), `g` the exponent.
/// The result is `pow(f, g)` unless
/// `(f == 0 && g < 0) || (f < 0 && (g - (int) g) != 0)`, which gives +0 (a zero base to a negative power is not
/// infinite, a negative base to a non-integer power is not NaN). The guard is float arithmetic and the vector body's
/// comparison forms: `take = (0 <= f && (0 <= g || f != 0)) || (f < 0 && g - (int) g == 0)`, so a NaN base gives 0.
/// `(int) g` is x86's `cvttss2si`: outside `[-2^31, 2^31)` and for a NaN it is `INT_MIN`, so a negative base to any
/// power of magnitude above 2^31 (or exactly 2^31, or infinite) gives 0. `pow` is the target libm's double function
/// on the operands' extensions (a `nobuiltin` call) rounded once to float; under `-fprecision=single` it is
/// `powf` on the floats. No flags.
pub(super) fn pd_pow_tilde_f32<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    f: FloatValue<'ctx>,
    g: FloatValue<'ctx>,
) -> FloatValue<'ctx> {
    use inkwell::FloatPredicate as FP;
    let b = builder;
    let single = crate::compile::lowering_precision() == crate::compile::Precision::Single;
    let ctx = module.get_context();
    let f64t = ctx.f64_type();
    let i32t = ctx.i32_type();
    let kf = |v: f32| f32t.const_float(v.into());
    let cmp =
        |p: FP, v: FloatValue<'ctx>, k: f32| b.build_float_compare(p, v, kf(k), "pdpw_c").unwrap();
    // `(float) (int) g`: the truncation inside the int range, `INT_MIN` outside it and for a NaN (the select keeps
    // `fptosi` away from a value it would make poison).
    let int_min = -2147483648.0f32;
    let in_lo = cmp(FP::OGE, g, int_min);
    let in_hi = cmp(FP::OLT, g, 2147483648.0);
    let in_range = b.build_and(in_lo, in_hi, "pdpw_in").unwrap();
    let safe = b
        .build_select(in_range, g, kf(0.0), "pdpw_safe")
        .unwrap()
        .into_float_value();
    let gi = b.build_float_to_signed_int(safe, i32t, "pdpw_i").unwrap();
    let gif = b.build_signed_int_to_float(gi, f32t, "pdpw_if").unwrap();
    let gtrunc = b
        .build_select(in_range, gif, kf(int_min), "pdpw_tr")
        .unwrap()
        .into_float_value();
    let frac = b.build_float_sub(g, gtrunc, "pdpw_fr").unwrap();
    let frac_zero = cmp(FP::OEQ, frac, 0.0);
    // The vector body's mask: `(0 <= f) & ((0 <= g) | (f != 0))` or `(f < 0) & (g - (int) g == 0)`.
    let f_nonneg = cmp(FP::OGE, f, 0.0);
    let g_nonneg = cmp(FP::OGE, g, 0.0);
    let f_ne0 = cmp(FP::UNE, f, 0.0);
    let f_neg = cmp(FP::OLT, f, 0.0);
    let not_zero_neg = b.build_or(g_nonneg, f_ne0, "pdpw_nzn").unwrap();
    let pos_ok = b.build_and(f_nonneg, not_zero_neg, "pdpw_pos").unwrap();
    let neg_ok = b.build_and(f_neg, frac_zero, "pdpw_neg").unwrap();
    let take = b.build_or(pos_ok, neg_ok, "pdpw_take").unwrap();
    let p = if single {
        libm_call_f32(module, b, f32t, "powf", &[f, g])
    } else {
        let fd = b.build_float_ext(f, f64t, "pdpw_fd").unwrap();
        let gd = b.build_float_ext(g, f64t, "pdpw_gd").unwrap();
        let pd = libm_call_f32(module, b, f64t, "pow", &[fd, gd]);
        b.build_float_trunc(pd, f32t, "pdpw_p").unwrap()
    };
    b.build_select(take, p, kf(0.0), "pdpw_out")
        .unwrap()
        .into_float_value()
}

/// `-fprecision=single`'s signal acoustic kernels: IR shape, constants, values and the default build unchanged.
#[cfg(test)]
#[path = "kernels/precision_tests.rs"]
mod precision_tests;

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

/// hvcc's `dac~` output accumulation for ONE connected channel:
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

/// A STATIC stack slot: an `alloca` of `ty` inserted in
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

#[cfg(test)]
#[path = "pdvcfint_tests.rs"]
mod pdvcfint_tests;

#[cfg(test)]
#[path = "pdvcfamp_tests.rs"]
mod pdvcfamp_tests;
