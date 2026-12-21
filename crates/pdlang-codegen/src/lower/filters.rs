//! Filter / unop creation args, inner state keys, `cos~` expansion and the binop right operand.

use super::memo::*;
use super::pdparse;
use super::{
    arg_f32, build_fp_binop_intrinsic, build_libm_fminmax, resolve_signal, BinRight, Builder,
    FilterKind, FloatValue, Module, Patch, SendRecvPlan, Signal, UnOp, HV_BP_Q_MIN, HV_LOP_TWO_PI,
};
use pdlang_front::compat::{GraphRules, Kernels};
use pdlang_front::diag;
use pdlang_front::diag::{Code, Diag};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use std::rc::Rc;

/// `bp~`'s creation args: `$1` = fc (default 22050, hvcc `@hv_arg $1
/// fc float 22050`), `$2` = q (default 1, `@hv_arg $2 q float 1`). hvcc's values
/// are C `float`s (`cVar_init_f(.., 440.0f)`), so both round through f32. A
/// non-numeric arg is an honest hard error. Extra args are ignored, as
/// hvcc's abstraction declares only `$1`/`$2`.
pub(super) fn bp_args(node: &pdparse::Node) -> Result<(f32, f32), Diag> {
    let arg = |i: usize, name: &str, default: f32| -> Result<f32, Diag> {
        match node.args.get(i) {
            None => Ok(default),
            Some(a) => a.as_num().map(arg_f32).ok_or_else(|| {
                diag!("bp~ (node {}) {} arg is not a number", node.index, name)
                    .at_node(node.index, "bp~")
                    .code(Code::BadArgument)
                    .arg_not_a_number()
            }),
        }
    };
    Ok((arg(0, "fc", 22050.0)?, arg(1, "q", 1.0)?))
}

/// hvcc's composite `lop~` / `hip~` / `bp~` built with a symbol creation argument, as hvcc builds it: the
/// abstraction's `[f $N]` holds the symbol (`cVar_init_s`), and the first float binop it reaches drops a message
/// whose first atom is not a float (`HvControlBinop.c` `cBinop_k_onMessage` / `cBinop_onMessage`), so the
/// loadbang chain behind that argument never fires and its coefficient cells keep their init values:
/// - `lop~ <sym>`: `[*~]`'s gain and `__rpole~f`'s coefficient stay 0 (`sVarf_init(.., 0.0f, ..)`): silence.
/// - `hip~ <sym>`: the output `[*~]`'s gain stays 0: silence.
/// - `bp~ <sym> [q]`: no coefficient reaches the biquad, which keeps `sBiquad_k_init(.., 1, 0, 0, 0, 0)`: the
///   input passes unchanged.
/// - `bp~ <fc> <sym>`: q's `[max 0.001]` drops the symbol, so oneminusr's `[/]` divides by its init 0, which
///   hvcc's divide gives as 0; the gain b0 = `(0 * 2) * (..)` = 0 on a zeroed state: silence.
///
/// Returns the input's scale (0 or 1), `None` for a form with no symbol argument. Lowered as `input * scale`, which equals hvcc's filter for every finite input; a
/// non-finite input sample, which hvcc's filter state would carry on, is out of this model.
pub(super) fn hv_sym_filter_scale(node: &pdparse::Node) -> Option<f64> {
    let sym = |i: usize| matches!(node.args.get(i), Some(pdparse::Arg::Sym(_)));
    match node.name.as_str() {
        "lop~" | "hip~" if sym(0) => Some(0.0),
        "bp~" if sym(0) => Some(1.0),
        "bp~" if sym(1) => Some(0.0),
        _ => None,
    }
}

/// [`hv_sym_filter_scale`]'s lowering in hvcc mode: `input * scale` for a symbol-argument `lop~` / `hip~` /
/// `bp~` with nothing connected into its control inlets (a cutoff message would fire the chain), `None`
/// otherwise (the caller's numeric reading, which refuses the symbol). An unconnected signal inlet reads hvcc's
/// zero buffer.
pub(super) fn resolve_hv_sym_filter(
    patch: &Patch,
    src: &pdparse::Node,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Option<Signal>, Diag> {
    if patch.compat.rules().kernels() == Kernels::Pd {
        return Ok(None);
    }
    let Some(scale) = hv_sym_filter_scale(src) else {
        return Ok(None);
    };
    let into = |inlet: Option<InletIdx>| {
        patch.edges.iter().any(|e| {
            e.dst_node == src.index
                && inlet.map_or(e.dst_inlet != InletIdx::new(0), |i| e.dst_inlet == i)
        })
    };
    if into(None) {
        return Ok(None);
    }
    let input = if into(Some(InletIdx::new(0))) {
        resolve_signal(
            patch,
            src.index,
            InletIdx::new(0),
            oscs_order,
            lops_order,
            noises_order,
            srp,
        )?
    } else {
        Signal::Sig(zero_inlet_key(src.index.untyped()), 0.0)
    };
    Ok(Some(Signal::Mul(
        node_key(src.index.untyped()),
        Rc::new(input),
        BinRight::Scalar(scale),
    )))
}

/// [`bp_args`] for a compatibility mode: in libpd / pdlang mode a missing fc or q is 0, as Pd's `sigbp_new` takes
/// both as `A_DEFFLOAT` (`src/d_filter.c`); [`pd_bp_coefs_ir`] then gives fc 0 Pd's 10 Hz and q 0 its
/// `oneminusr = 1`. hvcc mode keeps hvcc's defaults (22050, 1). Validation is the same.
pub(super) fn bp_args_mode(node: &pdparse::Node, follows_pd: bool) -> Result<(f32, f32), Diag> {
    let (fc, q) = bp_args(node)?;
    if !follows_pd {
        return Ok((fc, q));
    }
    Ok((
        if node.args.is_empty() { 0.0 } else { fc },
        if node.args.len() < 2 { 0.0 } else { q },
    ))
}

/// The bits of `2.0f * 3.14159f` in Pd's `sigbp_docoef` (`src/d_filter.c`), folded by the reference to one f32.
pub(super) const PD_BP_TWOPI_BITS: u32 = 0x40c9_0fd0;
/// The bits of `0.5f * 3.14159f`, `sigbp_qcos`'s range bound (the reference tests `-bound <= omega <= bound`).
pub(super) const PD_BP_QCOS_BOUND_BITS: u32 = 0x3fc9_0fd0;
/// The bits of `-1.0f / 720.0f` and `1.0f / 24.0f` in `sigbp_qcos`.
pub(super) const PD_BP_C720_BITS: u32 = 0xbab6_0b61;
pub(super) const PD_BP_C24_BITS: u32 = 0x3d2a_aaab;

/// Pd 0.56-5's `bp~` coefficients (`sigbp_docoef` with `sigbp_qcos` inlined, `src/d_filter.c`) as the `-ffast-math`
/// reference libpd.a computes them (its `sigbp_ft1` / `sigbp_dsp`, which agree op for op), from the centre frequency
/// `fc` (a constant, or a queue cell read at run time), the creation q and the DSP rate `sr_f`:
///   f = (double) fc < 0.001 ? 10 : fc;  q' = max(q, 0)
///   omega = (f * 6.28318f) / sr_f
///   (double) q' < 0.001:  oneminusr = 1, r = 0, coef2 = 0, gain = 2
///   else:  oneminusr = min(omega / q', 1);  r = 1 - oneminusr;  coef2 = (oneminusr - 1) * r;
///          gain = (omega * r + oneminusr) * (oneminusr + oneminusr)
///   coef1 = -bound <= omega <= bound ? qcos * (r + r) : 0, where g = omega * omega and
///          qcos = (float) ((double) ((g * (-1/720f) + 1/24f) * (g * g)) + (1.0 - (double) g * 0.5))
/// (the reference factors qcos's f32 polynomial as written here and keeps its last two steps in double). q is a
/// creation constant, so its tests are folded here. Returns `(gain, coef1, coef2)`, the slot's `(b0, a1, a2)`.
pub(super) fn pd_bp_coefs_ir<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    fc: FloatValue<'ctx>,
    q: f32,
    sr_f: FloatValue<'ctx>,
    p: &str,
) -> (FloatValue<'ctx>, FloatValue<'ctx>, FloatValue<'ctx>) {
    use inkwell::FloatPredicate as P;
    let f64t = f32t.get_context().f64_type();
    let k = |bits: u32| f32t.const_float(f32::from_bits(bits) as f64);
    let one = f32t.const_float(1.0);
    let zero = f32t.const_zero();
    let n = |s: &str| format!("{}_{}", p, s);
    let mul = |a, b, s: &str| builder.build_float_mul(a, b, &n(s)).unwrap();
    let add = |a, b, s: &str| builder.build_float_add(a, b, &n(s)).unwrap();
    let sel = |c, a: FloatValue<'ctx>, b: FloatValue<'ctx>, s: &str| {
        builder
            .build_select(c, a, b, &n(s))
            .unwrap()
            .into_float_value()
    };
    let fcd = builder.build_float_ext(fc, f64t, &n("fcd")).unwrap();
    let low = builder
        .build_float_compare(P::OLT, fcd, f64t.const_float(0.001), &n("flow"))
        .unwrap();
    let f = sel(low, f32t.const_float(10.0), fc, "f");
    let fx = mul(f, k(PD_BP_TWOPI_BITS), "fx");
    let omega = builder.build_float_div(fx, sr_f, &n("omega")).unwrap();
    let qq = q.max(0.0);
    let (gain, r2, coef2) = if (qq as f64) < 0.001 {
        (f32t.const_float(2.0), zero, zero)
    } else {
        let od = builder
            .build_float_div(omega, f32t.const_float(qq as f64), &n("od"))
            .unwrap();
        let lt = builder
            .build_float_compare(P::OLT, od, one, &n("odlt"))
            .unwrap();
        let om = sel(lt, od, one, "om");
        let r = builder.build_float_sub(one, om, &n("r")).unwrap();
        let omm1 = builder.build_float_sub(om, one, &n("omm1")).unwrap();
        let coef2 = mul(omm1, r, "coef2");
        let rw = add(mul(omega, r, "rw"), om, "rwo");
        let gain = mul(rw, add(om, om, "om2"), "gain");
        (gain, add(r, r, "r2"), coef2)
    };
    let bound = f32::from_bits(PD_BP_QCOS_BOUND_BITS) as f64;
    let ge = builder
        .build_float_compare(P::OGE, omega, f32t.const_float(-bound), &n("ge"))
        .unwrap();
    let le = builder
        .build_float_compare(P::OLE, omega, f32t.const_float(bound), &n("le"))
        .unwrap();
    let inr = builder.build_and(ge, le, &n("inr")).unwrap();
    let g = mul(omega, omega, "g");
    let poly = add(mul(g, k(PD_BP_C720_BITS), "g720"), k(PD_BP_C24_BITS), "p24");
    let pg = mul(poly, mul(g, g, "gg"), "pg");
    let gd = builder.build_float_ext(g, f64t, &n("gd")).unwrap();
    let half = builder
        .build_float_mul(gd, f64t.const_float(0.5), &n("gh"))
        .unwrap();
    let t = builder
        .build_float_sub(f64t.const_float(1.0), half, &n("t"))
        .unwrap();
    let pgd = builder.build_float_ext(pg, f64t, &n("pgd")).unwrap();
    let sd = builder.build_float_add(pgd, t, &n("sd")).unwrap();
    let qc = builder.build_float_trunc(sd, f32t, &n("qcos")).unwrap();
    let coef1 = sel(inr, mul(qc, r2, "c1"), zero, "coef1");
    (gain, coef1, coef2)
}

/// `biquad~ <fb1> <fb2> <ff1> <ff2> <ff3>` creation args folded to
/// hvcc's `SignalBiquad_k` coefficients `(b0, b1, b2, a1, a2)`, each an f32:
/// `b0 = $3` (default 1, `@hv_arg $3 x0 float 1`), `b1 = $4`, `b2 = $5`
/// (default 0), and the loadbang chain's `a1 = $1 * -1.0f`, `a2 = $2 * -1.0f`
/// (`__var $N` default 0, `cBinop_k_onMessage(.., HV_BINOP_MULTIPLY, -1.0f, ..)`,
/// so a missing `$1` gives a1 = -0.0, a symbol `$1` a1 = +0.0: [`biquad_args_mode`]).
/// Any other non-numeric arg, or more than five args (unverified), is a hard error.
// `fb * -1.0` deliberately mirrors hvcc's control `* -1` (f32 multiply).
#[allow(clippy::neg_multiply)]
#[cfg(test)]
pub(super) fn biquad_args(node: &pdparse::Node) -> Result<(f32, f32, f32, f32, f32), Diag> {
    biquad_args_mode(node, false)
}

/// [`biquad_args`] for a compatibility mode. In hvcc
/// mode (`follows_pd == false`) a missing ff1 (`$3`) is hvcc's `@hv_arg`
/// default 1. In libpd / pdlang mode it is 0: Pd's `sigbiquad_list` reads every
/// coefficient with `atom_getfloatarg`, which gives 0 for a missing atom and for
/// a symbol. The other defaults are 0 in every mode; more than five args is an
/// error in every mode, and a symbol other than hvcc's `$1` / `$2` one in hvcc mode.
#[allow(clippy::neg_multiply)]
pub(super) fn biquad_args_mode(
    node: &pdparse::Node,
    follows_pd: bool,
) -> Result<(f32, f32, f32, f32, f32), Diag> {
    if node.args.len() > 5 {
        return Err(diag!(
            "biquad~ (node {}) has {} creation args; hvcc's biquad~ takes five (fb1 fb2 ff1 ff2 \
             ff3) and more is not verified",
            node.index,
            node.args.len()
        )
        .at_node(node.index, "biquad~")
        .code(Code::BadArgument));
    }
    let arg = |i: usize, default: f32| -> Result<f32, Diag> {
        match node.args.get(i) {
            None => Ok(default),
            // Pd's `atom_getfloatarg` reads a symbol coefficient as 0.
            Some(pdparse::Arg::Sym(_)) if follows_pd => Ok(0.0),
            Some(a) => a.as_num().map(arg_f32).ok_or_else(|| {
                diag!(
                    "biquad~ (node {}) arg {} is not a number (runtime coefficient lists are out \
                     of scope)",
                    node.index,
                    i + 1
                )
                .at_node(node.index, "biquad~")
                .code(Code::BadArgument)
            }),
        }
    };
    // hvcc mode, a symbol `$1` / `$2`: the abstraction's `__var $N` holds a symbol, which its `* -1`
    // (`cBinop_k_onMessage`) drops, so that feedback coefficient keeps the biquad's init 0 (`sBiquad_k_init(..,
    // $3, $4, $5, 0, 0)`), a +0 where a missing argument's `0 * -1` gives -0.
    let hv_sym = |i: usize| !follows_pd && matches!(node.args.get(i), Some(pdparse::Arg::Sym(_)));
    let (hv_sym1, hv_sym2) = (hv_sym(0), hv_sym(1));
    let fb1 = if hv_sym1 { 0.0 } else { arg(0, 0.0)? };
    let fb2 = if hv_sym2 { 0.0 } else { arg(1, 0.0)? };
    let ff1_default = if follows_pd { 0.0 } else { 1.0 };
    let (ff1, ff2, ff3) = (arg(2, ff1_default)?, arg(3, 0.0)?, arg(4, 0.0)?);
    if hv_sym1 || hv_sym2 {
        let a1 = if hv_sym1 { 0.0 } else { fb1 * -1.0 };
        let a2 = if hv_sym2 { 0.0 } else { fb2 * -1.0 };
        return Ok((ff1, ff2, ff3, a1, a2));
    }
    // Pd's sigbiquad_new runs sigbiquad_list on the args, whose stability test zeroes all
    // five coefficients of an unstable pole pair (libpd.a d_filter.o).
    let [fb1, fb2, ff1, ff2, ff3] = if follows_pd {
        pdlang_control::control::pd_biquad_list([fb1, fb2, ff1, ff2, ff3])
    } else {
        [fb1, fb2, ff1, ff2, ff3]
    };
    Ok((ff1, ff2, ff3, fb1 * -1.0, fb2 * -1.0))
}

/// hvcc's `bp~` loadbang control chain, emitted at init in hvcc's f32 order from
/// the RUNTIME sample rate. Transcribed from hvcc's generated C
/// for verbatim test-bp.pd (evidence section 1); every op is a C `float`
/// control binop/unop (`HvControlBinop.c` `cBinop_perform_op`,
/// `HvControlUnop.c`, `HvUtils.h`):
///   qq    = fmaxf(q, 0.001f)                    f $2 -> max 0.001
///   fcx   = fc * 6.28319f                       f $1 -> * 6.28319
///   omega = (sr_f != 0) ? fcx / sr_f : 0        `/` (right = samplerate~)
///   c2    = cosf(omega) * 2.0f                  cos -> * 2 (coef1 right inlet)
///   onemr = fminf(omega / qq, 1.0f)             `/` (qq >= 0.001f, never 0) -> min 1
///   r     = (onemr * -1.0f) + 1.0f              * -1 -> + 1
///   a2    = ((r > 0 ? powf(r, 2) : 0) * -1) * -1   pow 2 -> * -1 -> * -1 -> inlet 5
///   a1    = (r * c2) * -1.0f                    * (coef1) -> * -1 -> inlet 4
///   b0    = (onemr * 2.0f) * (onemr + r*omega)  gain chain -> inlet 1
/// `cosf` is `llvm.cos.f32` (a libm `cosf` call; native = the same glibc cosf
/// hvcc's C calls). `powf(r, 2.0f)` is emitted as the f32 product `r * r`:
/// MEASURED bit-equal to this host's glibc `powf(r, 2.0f)` for EVERY positive
/// float r <= 1 (exhaustive, 1065353216 values, evidence section 2), and r is
/// always in [0, 1] here; the hvcc `f > 0 ? .. : 0` guard is kept as a select.
/// The `/ qq` divide-by-zero guard is omitted: qq >= 0.001f by construction.
/// Returns `(b0, a1, a2)`; b1 = b2 = 0 (biquad inlets 2/3 unconnected).
#[allow(clippy::too_many_arguments)]
pub(super) fn bp_coeffs_ir<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    sr_f: FloatValue<'ctx>,
    sr_nz: inkwell::values::IntValue<'ctx>,
    fc: f32,
    q: f32,
    i: usize,
) -> (FloatValue<'ctx>, FloatValue<'ctx>, FloatValue<'ctx>) {
    let zero = f32t.const_float(0.0);
    let one = f32t.const_float(1.0);
    let two = f32t.const_float(2.0);
    let neg1 = f32t.const_float(-1.0);
    let n = |s: &str| format!("bp{}_{}", i, s);
    let qq = build_fp_binop_intrinsic(
        module,
        builder,
        f32t,
        "llvm.maxnum.f32",
        f32t.const_float(q as f64),
        f32t.const_float(HV_BP_Q_MIN as f64),
        &n("qq"),
    );
    let fcx = builder
        .build_float_mul(
            f32t.const_float(fc as f64),
            f32t.const_float(HV_LOP_TWO_PI),
            &n("fcx"),
        )
        .unwrap();
    let wdiv = builder.build_float_div(fcx, sr_f, &n("wdiv")).unwrap();
    let omega = builder
        .build_select(sr_nz, wdiv, zero, &n("w"))
        .unwrap()
        .into_float_value();
    let cos_fn = module.get_function("llvm.cos.f32").unwrap_or_else(|| {
        let ty = f32t.fn_type(&[f32t.into()], false);
        module.add_function("llvm.cos.f32", ty, None)
    });
    let c = builder
        .build_call(cos_fn, &[omega.into()], &n("cos"))
        .unwrap()
        .try_as_basic_value()
        .basic()
        .unwrap()
        .into_float_value();
    let c2 = builder.build_float_mul(c, two, &n("c2")).unwrap();
    let odiv = builder.build_float_div(omega, qq, &n("odiv")).unwrap();
    let onemr = build_libm_fminmax(builder, false, odiv, one, &n("onemr"));
    let rneg = builder.build_float_mul(onemr, neg1, &n("rneg")).unwrap();
    let r = builder.build_float_add(rneg, one, &n("r")).unwrap();
    // pow 2 (guarded exactly like hvcc's HV_BINOP_POW: f > 0 ? powf(f, k) : 0).
    let rsq = builder.build_float_mul(r, r, &n("rsq")).unwrap();
    let rpos = builder
        .build_float_compare(inkwell::FloatPredicate::OGT, r, zero, &n("rpos"))
        .unwrap();
    let pw = builder
        .build_select(rpos, rsq, zero, &n("pow"))
        .unwrap()
        .into_float_value();
    let coef2 = builder.build_float_mul(pw, neg1, &n("coef2")).unwrap();
    let a2 = builder.build_float_mul(coef2, neg1, &n("a2")).unwrap();
    let coef1 = builder.build_float_mul(r, c2, &n("coef1")).unwrap();
    let a1 = builder.build_float_mul(coef1, neg1, &n("a1")).unwrap();
    let rw = builder.build_float_mul(r, omega, &n("rw")).unwrap();
    let s = builder.build_float_add(onemr, rw, &n("s")).unwrap();
    let g2 = builder.build_float_mul(onemr, two, &n("g2")).unwrap();
    let b0 = builder.build_float_mul(g2, s, &n("b0")).unwrap();
    (b0, a1, a2)
}

/// Shapes of `ftom~` / `powtodb~` / `rmstodb~` that pdlang still
/// refuses, each under its own diagnostic (the compliance suite's `tests/cases/hvrefused.mk` rows check this text).
/// The three bodies have ONE `inlet~` and read no `$N`; pdlang lowers only the
/// bare object with a connected signal inlet 0:
///   * an edge into an inlet other than 0;
///   * creation arguments (hvcc's body ignores them; pdlang does not verify that);
///   * hvcc mode only: nothing connected to inlet 0 (hvcc feeds its zero buffer, `max~ 0` of
///     which is +0 and `logf(+0)` = -inf; that path is not verified in pdlang). In libpd / pdlang
///     mode an unconnected inlet 0 is Pd's main-inlet scalar, 0 (`CLASS_MAINSIGNALIN`), which the
///     resolve reads as a zero signal.
pub(super) fn log2_family_checks(patch: &Patch, src: &pdparse::Node) -> Result<(), Diag> {
    if let Some(e) = patch
        .edges
        .iter()
        .find(|e| e.dst_node == src.index && e.dst_inlet != InletIdx::new(0))
    {
        return Err(diag!(
            "{} (node {}) inlet {} is connected (from node {}): hvcc's libs/pd/{}.pd has one \
             `inlet~` (the `__log2~f` chain's input) and no inlet {}",
            src.name,
            src.index,
            e.dst_inlet,
            e.src_node,
            src.name,
            e.dst_inlet
        )
        .at_node(src.index, &src.name)
        .code(Code::HvccPort));
    }
    if !src.args.is_empty() {
        return Err(diag!(
            "{} (node {}) has {} creation argument(s): hvcc's libs/pd/{}.pd reads no `$N`; \
             pdlang lowers only the bare `{}` (argument handling not verified)",
            src.name,
            src.index,
            src.args.len(),
            src.name,
            src.name
        )
        .at_node(src.index, &src.name)
        .code(Code::BadArgument));
    }
    if patch.compat.rules().graph_rules() == GraphRules::Hvcc
        && !patch
            .edges
            .iter()
            .any(|e| e.dst_node == src.index && e.dst_inlet == InletIdx::new(0))
    {
        return Err(diag!(
            "{} (node {}) has no signal into inlet 0: hvcc's zero-buffer input to its \
             `__log2~f` chain (logf(+0) = -inf) is not verified in pdlang",
            src.name,
            src.index
        )
        .at_node(src.index, &src.name)
        .code(Code::HvccGraph));
    }
    Ok(())
}

/// abs~ / exp~ / q8_sqrt~ / cos~ have exactly ONE signal inlet (`inlet~`); an
/// edge into any other inlet is a hard error.
pub(super) fn unop_inlet_check(patch: &Patch, src: &pdparse::Node) -> Result<(), Diag> {
    if let Some(e) = patch
        .edges
        .iter()
        .find(|e| e.dst_node == src.index && e.dst_inlet != InletIdx::new(0))
    {
        return Err(diag!(
            "{} (node {}) inlet {} is connected (from node {}); hvcc's {} has a single \
             signal inlet (0)",
            src.name,
            src.index,
            e.dst_inlet,
            e.src_node,
            src.name
        )
        .at_node(src.index, &src.name)
        .code(Code::HvccPort));
    }
    Ok(())
}

/// hvcc's `cos~` (pd2hv `libs/pd/cos~.pd`), VERIFIED against the .pd
/// AND hvcc's generated `process()`. Body (object index:
/// class): 6 `wrap~` -> 4 `-~ 0.5` -> 5 `abs~` -> 3 `-~ 0.25` -> 0 `*~ 6.28319`
/// = x; 9 `*~` x*x = x2; 7 x*x2 = x3; 8 x3*x2 = x5; 17 x5*x2 = x7; 20 x7*x2 = x9;
/// 15 `*~ 0.166667` (x3); 14 `-~` x - that; 16 `*~ 0.00833333` (x5) -> 13 `+~`;
/// 18 `*~ 0.000198413` (x7) -> 19 `-~`; 22 `*~ 2.75573e-06` (x9) -> 21 `+~` ->
/// outlet. hvcc's `fma_replacement` (HeavyGraph.py:693-741, recursing into the
/// abstraction's subgraph) fuses exactly the two muls whose single outlet edge
/// lands on an `__add~f` (16 -> 13, 22 -> 21): the generated C has exactly two
/// `__hv_fma_f`; 15 and 18 feed a `-~` RIGHT inlet (no fms), 0/7/8/9/17 fan out.
/// The body is fixed and internal, so the fusion is independent of the outer
/// patch and emitted directly here (the outer `FmaPlan` still governs a `*~`
/// feeding cos~'s inlet: only a fan-in cascade add there fuses). Constants are
/// hvcc's C `float` literals, parsed as f32 (`6.28319f`, ..) - exact in f64.
/// Every mode builds this tree (libpd mode lowers its root as Pd's table, [`cos_expansion_input`]).
// 6.28319 is hvcc's literal (cos~.pd:2), deliberately NOT f32::consts::TAU.
#[allow(clippy::approx_constant)]
pub(super) fn cos_expansion(cos_index: NodeId, input: Signal) -> Signal {
    let k = |j: usize| cos_inner_key(cos_index.untyped(), j);
    // Each node is built once and every use shares it (`Rc`): the series reads `x` and `x2` many times, and a tree
    // copy per use would multiply the input's size by about 60 per chained `cos~`.
    let b = Rc::new;
    let sig = |s: &Rc<Signal>| BinRight::Signal(s.clone());
    let sc = |v: f32| BinRight::Scalar(v as f64);
    let input = b(input);
    // wrap~ (wrap~.pd): x - floor(x).
    let floor = b(Signal::Floor(k(0), input.clone()));
    let w = b(Signal::Sub(k(1), input, sig(&floor)));
    let a = b(Signal::Sub(k(2), w, sc(0.5)));
    let ab = b(Signal::Unary(k(3), UnOp::Abs, a));
    let c = b(Signal::Sub(k(4), ab, sc(0.25)));
    let x = b(Signal::Mul(k(5), c, sc(6.28319_f32)));
    let x2 = b(Signal::Mul(k(6), x.clone(), sig(&x)));
    let x3 = b(Signal::Mul(k(7), x.clone(), sig(&x2)));
    let x5 = b(Signal::Mul(k(8), x3.clone(), sig(&x2)));
    let x7 = b(Signal::Mul(k(9), x5.clone(), sig(&x2)));
    let x9 = b(Signal::Mul(k(10), x7.clone(), sig(&x2)));
    let t3 = b(Signal::Mul(k(11), x3, sc(0.166667_f32)));
    let s1 = b(Signal::Sub(k(12), x, sig(&t3)));
    let s2 = b(Signal::Fma(k(13), x5, sc(0.00833333_f32), sig(&s1)));
    let t7 = b(Signal::Mul(k(14), x7, sc(0.000198413_f32)));
    let s3 = b(Signal::Sub(k(15), s2, sig(&t7)));
    Signal::Fma(
        node_key(cos_index.untyped()),
        x9,
        sc(2.75573e-06_f32),
        sig(&s3),
    )
}

/// If `sig` is the root of a [`cos_expansion`] (its last `Fma`, keyed by
/// the cos~ node, whose `x9` operand carries that cos~'s inner key), the cos~'s own input: the
/// left operand of the `wrap~` subtraction. `None` for every other node. `-fcompat=libpd` lowers
/// such a root as Pd's table lookup of that input (`eval.rs`); the series nodes are not emitted.
pub(super) fn cos_expansion_input<'a>(sig: &'a Signal) -> Option<&'a Signal> {
    let Signal::Fma(ci, x9, _, _) = sig else {
        return None;
    };
    // An Fma keyed by anything but a node (a fan-in add, an expansion's inner node) is never a cos~ root: a cos~
    // root keeps the cos~ node's own key.
    let ci = ci.as_node()?;
    if x9.memo_key() != cos_inner_key(ci, 10) {
        return None;
    }
    // x9 = x7 * x2, x7 = x5 * x2, x5 = x3 * x2, x3 = x * x2, x = c * 6.28319,
    // c = |a| - 0.25, |a| = abs(a), a = w - 0.5, w = input - floor(input).
    fn left(s: &Signal, key: MemoKey) -> Option<&Signal> {
        if s.memo_key() != key {
            return None;
        }
        match s {
            Signal::Mul(_, l, _) | Signal::Sub(_, l, _) | Signal::Unary(_, _, l) => Some(&**l),
            _ => None,
        }
    }
    let left = |s: &'a Signal, j: usize| left(s, cos_inner_key(ci, j));
    let walk = || -> Option<&Signal> {
        let x7 = left(x9, 10)?;
        let x5 = left(x7, 9)?;
        let x3 = left(x5, 8)?;
        let x = left(x3, 7)?;
        let c = left(x, 5)?;
        let ab = left(c, 4)?;
        let a = left(ab, 3)?;
        let w = left(a, 2)?;
        left(w, 1)
    };
    // The keys are cos_expansion's own: a root whose body no longer has this shape is a
    // lowering bug, never a silent fall-back to the series.
    Some(walk().unwrap_or_else(|| panic!("cos~ node {}: cos_expansion shape changed", ci)))
}

/// Resolve the right operand of a signal binop (`*~` / `+~` / `-~` / `/~` /
/// `max~` / `min~`) from the parse: a scalar creation-arg if the node carries
/// one (`*~ 0.5`, `-~ 0.5`, `/~ 2.0`, `max~ 0`), else a second signal on inlet 1
/// (the two-signal form). A binop with neither is a hard error, never a silent
/// guess. `class` names the object for the error message. Shared by all six
/// binops — their operand resolution is identical; only the emitted LLVM op
/// differs.
pub(super) fn resolve_binop_right(
    patch: &Patch,
    src: &pdparse::Node,
    class: &str,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<BinRight, Diag> {
    match src.args.first().and_then(|a| a.as_num()) {
        Some(scalar) => {
            // A signal into the RIGHT inlet of a scalar-arg binop (`*~ 0.5`):
            // Pd makes that inlet control-rate, while hvcc's HLangBinop (`ff`
            // format) silently drops the arg and multiplies two signals. Unverified
            // against Pd semantics -> honest hard error, never a silent drop.
            if let Some(e) = patch
                .edges
                .iter()
                .find(|e| e.dst_node == src.index && e.dst_inlet == InletIdx::new(1))
            {
                return Err(diag!(
                    "{} (node {}) has a scalar arg {} AND a connection into inlet 1 (from node \
                     {}): a signal into the right inlet of a scalar-arg binop is not supported \
                     (hvcc rejects it too: `signal outlet connected to nonsignal inlet`; a \
                     non-number argument counts as 0)",
                    class,
                    src.index,
                    scalar,
                    e.src_node
                )
                .at_node(src.index, class)
                .code(Code::MixedInlet));
            }
            // The value is hvcc's `__hv_var_k_f(.., <repr>f, ..)` literal; the
            // identity reductions above stay on the f64 (HLangBinop.py:102-135).
            Ok(BinRight::Scalar(arg_f32(scalar) as f64))
        }
        None => {
            let sig = resolve_signal(
                patch,
                src.index,
                InletIdx::new(1),
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )
            .map_err(|e| {
                // An `is driven by` refusal (its class set with no box) keeps its class: the error is placed at that
                // class's box, not at this one.
                let driven = e.node.is_none() && e.class.is_some();
                let e = e
                    .map_text(|e| {
                        format!(
                            "{} (node {}) has no scalar arg and no signal on inlet 1: {}",
                            class, src.index, e
                        )
                    })
                    .id("NO_SIGNAL_ON_INLET");
                if driven {
                    e
                } else {
                    e.at_node(src.index, class)
                }
            })?;
            Ok(BinRight::Signal(Rc::new(sig)))
        }
    }
}

// Pd's bp~ in libpd / pdlang mode (sigbp): the JIT against a model of the reference, bit for bit.
#[cfg(test)]
mod pdbp_tests;

// hvcc mode's fed filters and `clip~` with a symbol creation argument.
#[cfg(test)]
mod hvfed_tests;
