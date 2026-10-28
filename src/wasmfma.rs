//! Cycle 27 (risk R20, Plan D51): a correctly-rounded `fmaf` for wasm32.
//!
//! wasm32 MVP has no fused f32 operation, so LLVM lowers every
//! `llvm.fma.f32` in a wasm32 object to a call to the libc `fmaf`. wasi-sdk-12's
//! `fmaf` is musl's double-based one (`src/math/fmaf.c`; disassembled from the
//! sysroot `libc.a` `fmaf.o`, see `harness/evidence/wasmfma-cycle27.txt`): it
//! computes `r = (double)x*y + z` and, when `r` lands exactly on an f32 halfway
//! point and is inexact, tries to fix the double rounding by recomputing under
//! `FE_TOWARDZERO`. wasm32's `<bits/fenv.h>` defines ONLY `FE_TONEAREST`, so the
//! recomputation runs in round-to-nearest, always equals `r`, and the code then
//! unconditionally bumps `|r|` by one f64 ulp — right only when round-to-nearest
//! had rounded TOWARD zero, one f32 ulp too large in magnitude otherwise.
//!
//! [`replace_fma_f32`] removes that dependency: it replaces every use of the
//! `llvm.fma.f32` declaration with a call to [`CR_FMAF`], a PRIVATE function
//! emitted in plain IR that computes the correctly-rounded result itself:
//!
//! 1. `p = (double)x * (double)y` — exact (24 + 24 = 48 significant bits <= 53,
//!    and the exponent range of an f32 product cannot overflow or underflow
//!    f64);
//! 2. `s = p + (double)z` rounded to nearest, with Knuth's TwoSum error term
//!    `err = (p - (s - (s - p))) + (z - (s - p))` — exact because nothing can
//!    overflow (|s| <= 2^257);
//! 3. round-to-odd: if `err != 0` and `s`'s lowest mantissa bit is 0, step `s`
//!    one f64 ulp toward `err` (the odd neighbour of the exact value);
//! 4. ONE `fptrunc` to f32. Round-to-odd at 53 bits followed by
//!    round-to-nearest at <= 24 bits (fewer for f32 subnormals) is a correct
//!    single rounding because 53 >= 24 + 2 (Boldo & Melquiond).
//!
//! Specials: an infinite or NaN `s` gives a NaN `err`, and the `fcmp one`
//! (ordered) test is false, so `s` passes straight to `fptrunc` — inf/NaN
//! propagate as IEEE requires. Zero signs come from the f64 add, which follows
//! the same IEEE sum rule as a fused op. Overflow to ±inf happens in the final
//! `fptrunc`, exactly where a correctly-rounded fmaf overflows. NaN payloads are
//! NOT matched bit-for-bit against glibc (x86 propagates the first NaN operand's
//! payload, wasm's f64 ops may canonicalize): only NaN-ness is guaranteed.
//!
//! No fast-math flags anywhere (charter C2): the TwoSum and the round-to-odd
//! step depend on every operation being an IEEE round-to-nearest op.
//! No libc call. The pass is run only for wasm32 triples, from
//! [`crate::emit_object_for_triple`]; native and ARM modules are never touched.

use inkwell::module::{Linkage, Module};
use inkwell::values::{BasicValue, FunctionValue};
use inkwell::{FloatPredicate, IntPredicate};

/// Name of the private correctly-rounded fmaf helper.
pub const CR_FMAF: &str = "pdlang.fmaf.cr";

/// The LLVM intrinsic this pass replaces.
pub const FMA_F32: &str = "llvm.fma.f32";

/// True for the triples this pass applies to (wasm32 only).
pub fn applies_to_triple(triple: &str) -> bool {
    triple.starts_with("wasm32")
}

/// Count the uses of `f` (call sites, for an intrinsic declaration).
fn count_uses(f: FunctionValue) -> usize {
    let mut n = 0;
    let ptr = f.as_global_value().as_pointer_value();
    let mut u = ptr.get_first_use();
    while let Some(x) = u {
        n += 1;
        u = x.get_next_use();
    }
    n
}

/// Get (or emit, once) the private correctly-rounded `float(float,float,float)`.
pub fn get_or_build_cr_fmaf<'ctx>(module: &Module<'ctx>) -> FunctionValue<'ctx> {
    if let Some(f) = module.get_function(CR_FMAF) {
        return f;
    }
    let ctx = module.get_context();
    let f32t = ctx.f32_type();
    let f64t = ctx.f64_type();
    let i64t = ctx.i64_type();
    let fn_ty = f32t.fn_type(&[f32t.into(), f32t.into(), f32t.into()], false);
    let f = module.add_function(CR_FMAF, fn_ty, Some(Linkage::Private));
    let b = ctx.create_builder();
    b.position_at_end(ctx.append_basic_block(f, "entry"));
    let arg = |i: u32| f.get_nth_param(i).unwrap().into_float_value();
    let (x, y, z) = (arg(0), arg(1), arg(2));
    let xd = b.build_float_ext(x, f64t, "xd").unwrap();
    let yd = b.build_float_ext(y, f64t, "yd").unwrap();
    let zd = b.build_float_ext(z, f64t, "zd").unwrap();
    // 1. exact product
    let p = b.build_float_mul(xd, yd, "p").unwrap();
    // 2. rounded sum + TwoSum error (exact)
    let s = b.build_float_add(p, zd, "s").unwrap();
    let bb = b.build_float_sub(s, p, "bb").unwrap();
    let ab = b.build_float_sub(s, bb, "ab").unwrap();
    let ea = b.build_float_sub(p, ab, "ea").unwrap();
    let eb = b.build_float_sub(zd, bb, "eb").unwrap();
    let err = b.build_float_add(ea, eb, "err").unwrap();
    // 3. round-to-odd on the f64 bits
    let inexact = b
        .build_float_compare(FloatPredicate::ONE, err, f64t.const_zero(), "inexact")
        .unwrap();
    let sbits = b.build_bit_cast(s, i64t, "sbits").unwrap().into_int_value();
    let lsb = b.build_and(sbits, i64t.const_int(1, false), "lsb").unwrap();
    let even = b
        .build_int_compare(IntPredicate::EQ, lsb, i64t.const_zero(), "even")
        .unwrap();
    let adjust = b.build_and(inexact, even, "adjust").unwrap();
    let ebits = b
        .build_bit_cast(err, i64t, "ebits")
        .unwrap()
        .into_int_value();
    let sx = b.build_xor(sbits, ebits, "signx").unwrap();
    let same_sign = b
        .build_int_compare(IntPredicate::SGE, sx, i64t.const_zero(), "same_sign")
        .unwrap();
    // same sign: the exact value is farther from zero -> magnitude +1 ulp
    let step = b
        .build_select(
            same_sign,
            i64t.const_int(1, false),
            i64t.const_all_ones(),
            "step",
        )
        .unwrap()
        .into_int_value();
    let stepped = b.build_int_add(sbits, step, "stepped").unwrap();
    let obits = b
        .build_select(adjust, stepped, sbits, "obits")
        .unwrap()
        .into_int_value();
    let so = b
        .build_bit_cast(obits, f64t, "s_odd")
        .unwrap()
        .into_float_value();
    // 4. one rounding to f32
    let r = b.build_float_trunc(so, f32t, "r").unwrap();
    b.build_return(Some(&r.as_basic_value_enum())).unwrap();
    f
}

/// Replace every use of `llvm.fma.f32` in `module` with a call to the private
/// correctly-rounded helper, and delete the (then unused) declaration. Returns
/// the number of call sites replaced (0 = module untouched, no helper added).
pub fn replace_fma_f32(module: &Module) -> usize {
    let Some(intr) = module.get_function(FMA_F32) else {
        return 0;
    };
    let n = count_uses(intr);
    if n == 0 {
        return 0;
    }
    let helper = get_or_build_cr_fmaf(module);
    intr.replace_all_uses_with(helper);
    // SAFETY: after RAUW the declaration has no uses left.
    unsafe { intr.delete() };
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use inkwell::context::Context;
    use inkwell::execution_engine::JitFunction;
    use inkwell::OptimizationLevel;

    /// Module exporting `t(x,y,z) = llvm.fma.f32(x,y,z)` (as slice0 declares it).
    fn fma_probe(ctx: &Context) -> Module<'_> {
        let m = ctx.create_module("fma_probe");
        let f32t = ctx.f32_type();
        let ty = f32t.fn_type(&[f32t.into(), f32t.into(), f32t.into()], false);
        let intr = m.add_function(FMA_F32, ty, None);
        let t = m.add_function("t", ty, None);
        let b = ctx.create_builder();
        b.position_at_end(ctx.append_basic_block(t, "e"));
        let a: Vec<_> = (0..3).map(|i| t.get_nth_param(i).unwrap().into()).collect();
        let r = b.build_call(intr, &a, "r").unwrap();
        let r2 = b
            .build_call(
                intr,
                &[
                    r.try_as_basic_value().basic().unwrap().into(),
                    f32t.const_float(1.0).into(),
                    f32t.const_float(0.0).into(),
                ],
                "r2",
            )
            .unwrap();
        b.build_return(Some(&r2.try_as_basic_value().basic().unwrap()))
            .unwrap();
        m
    }

    #[test]
    fn pass_removes_intrinsic_and_adds_private_helper() {
        let ctx = Context::create();
        let m = fma_probe(&ctx);
        assert_eq!(replace_fma_f32(&m), 2);
        assert!(m.verify().is_ok(), "{:?}", m.verify().err());
        let ir = m.print_to_string().to_string();
        assert!(!ir.contains(FMA_F32), "llvm.fma.f32 must be gone:\n{ir}");
        assert!(ir.contains("define private float @pdlang.fmaf.cr("), "{ir}");
        assert_eq!(ir.matches("call float @pdlang.fmaf.cr(").count(), 2);
        for flag in [
            "fast", "reassoc", "contract", "afn", "nnan", "ninf", "nsz", "arcp",
        ] {
            assert!(!ir.contains(flag), "C2: fast-math flag `{flag}` in:\n{ir}");
        }
        // idempotent: a second run finds nothing
        assert_eq!(replace_fma_f32(&m), 0);
    }

    #[test]
    fn pass_is_noop_without_fma() {
        let ctx = Context::create();
        let m = crate::build_scale_module(&ctx, "s");
        let before = m.print_to_string().to_string();
        assert_eq!(replace_fma_f32(&m), 0);
        assert_eq!(before, m.print_to_string().to_string());
        assert!(m.get_function(CR_FMAF).is_none());
    }

    #[test]
    fn triple_gate() {
        assert!(applies_to_triple("wasm32-unknown-unknown"));
        assert!(!applies_to_triple("thumbv7em-none-unknown-eabihf"));
        assert!(!applies_to_triple("x86_64-unknown-linux-gnu"));
    }

    fn xs(s: &mut u64) -> u64 {
        *s ^= *s << 13;
        *s ^= *s >> 7;
        *s ^= *s << 17;
        *s
    }

    fn same(a: f32, b: f32) -> bool {
        (a.is_nan() && b.is_nan()) || a.to_bits() == b.to_bits()
    }

    /// JIT the emitted helper natively (it is plain IR) and compare against
    /// `f32::mul_add` (correctly rounded) bit-for-bit on hard triples: values
    /// whose exact result lies within a few f64 ulps of an f32 halfway point,
    /// plus specials and random bit patterns.
    #[test]
    fn jit_helper_bit_exact_vs_mul_add() {
        let ctx = Context::create();
        let m = fma_probe(&ctx);
        replace_fma_f32(&m);
        // call the helper directly through a public trampoline
        let f32t = ctx.f32_type();
        let ty = f32t.fn_type(&[f32t.into(), f32t.into(), f32t.into()], false);
        let tr = m.add_function("tramp", ty, None);
        let b = ctx.create_builder();
        b.position_at_end(ctx.append_basic_block(tr, "e"));
        let a: Vec<_> = (0..3)
            .map(|i| tr.get_nth_param(i).unwrap().into())
            .collect();
        let r = b
            .build_call(m.get_function(CR_FMAF).unwrap(), &a, "r")
            .unwrap();
        b.build_return(Some(&r.try_as_basic_value().basic().unwrap()))
            .unwrap();
        assert!(m.verify().is_ok());
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .unwrap();
        type F = unsafe extern "C" fn(f32, f32, f32) -> f32;
        let f: JitFunction<F> = unsafe { ee.get_function("tramp") }.unwrap();
        let mut st = 0x9E37_79B9_7F4A_7C15u64;
        let mut bad = 0usize;
        let check = |x: f32, y: f32, z: f32, bad: &mut usize| {
            let got = unsafe { f.call(x, y, z) };
            let want = x.mul_add(y, z);
            if !same(got, want) {
                *bad += 1;
                if *bad < 5 {
                    eprintln!("MISMATCH {x:e} {y:e} {z:e}: {got:e} vs {want:e}");
                }
            }
        };
        let sp = [
            0.0f32,
            -0.0,
            1.0,
            -1.0,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NAN,
            f32::MAX,
            -f32::MAX,
            f32::MIN_POSITIVE,
            -f32::MIN_POSITIVE,
            f32::from_bits(1),
            f32::from_bits(0x8000_0001),
            f32::from_bits(0x007f_ffff),
            f32::EPSILON,
            1.5,
            3.0e38,
        ];
        for &x in &sp {
            for &y in &sp {
                for &z in &sp {
                    check(x, y, z, &mut bad);
                }
            }
        }
        for i in 0..300_000u32 {
            let x = f32::from_bits(0x3f80_0000 | (xs(&mut st) >> 41) as u32);
            let y = f32::from_bits(0x3f80_0000 | (xs(&mut st) >> 41) as u32);
            let (x, y) = if i % 3 == 0 { (x, -y) } else { (x, y) };
            let p = x as f64 * y as f64;
            let t = p as f32;
            let u = f32::from_bits(t.to_bits() + 1) - t;
            let half = t as f64 + 0.5 * u as f64;
            let mut z = (half - p) as f32;
            match xs(&mut st) % 3 {
                0 => z = f32::from_bits(z.to_bits().wrapping_add(1)),
                1 => z = f32::from_bits(z.to_bits().wrapping_sub(1)),
                _ => {}
            }
            check(x, y, z, &mut bad);
            // random full-range bit patterns
            let r = |s: &mut u64| f32::from_bits((xs(s) >> 32) as u32);
            let (a, b2, c) = (r(&mut st), r(&mut st), r(&mut st));
            check(a, b2, c, &mut bad);
        }
        assert_eq!(bad, 0, "{bad} mismatches vs f32::mul_add");
    }
}
