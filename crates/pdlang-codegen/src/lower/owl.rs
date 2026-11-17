//! SUPERSEDED (redesign 2026-11-17, ESC13): owl is no longer a compat mode. The OWL build becomes
//! `pdlang`/`hvcc` mode + `--target=thumbv7em-none-eabihf` + `-fmath=host` (host maths imports; backlog
//! 8438fc51) + `-fprecision=single` (a0ed1915) + `-ffast-math`. The fork is dropped (OwlProgram
//! `feature/pdlang` builds with mainline hvcc), so the fork-replication here (cos5/fma, and the O-rules
//! O4/O6/O8/O10/O14) is scheduled for removal — backlog 5c32be16 (delete fork internals) then 0c7c4f04
//! (remove `CompatMode::Owl`). Do NOT extend this file. The text below is the old design.
//!
//! `-fcompat=owl`'s module rewrites (docs/DESIGN-owl-mode.md section 4): the maths kernels O1-O3
//! ([`retarget_owl_maths`]) and the fma split O4 ([`split_owl_fma`]). The owl rows built where
//! the lowering emits them are listed after the table.
//!
//! O1-O3: every libm call and
//! LLVM maths intrinsic the lowering emits for sin, cos, exp, pow, log and sqrt becomes a call to
//! the function OwlProgram's `ARM_CORTEX` build calls in its place (its `HeavySource/HvUtils.h`
//! `hv_*_f` macros and `LibSource/basicmaths.h`'s `#define`s), resolved at link time by
//! OwlProgram's `Libraries/libowlprg.a`:
//!
//! | `OWL_KERNELS` name | Calls the lowering emits | Becomes |
//! |---|---|---|
//! | `owl-sin` | `sinf`, `llvm.sin.f32` | `arm_sin_f32` |
//! | `owl-cos` | `cosf`, `llvm.cos.f32` | `arm_cos_f32` |
//! | `owl-exp` | `expf`, `llvm.exp.f32` | `fast_expf` |
//! | `owl-pow` | `powf`, `llvm.pow.f32` | `fast_powf` |
//! | `owl-log` | `logf`; `log2f`; `log10f` | `fast_logf`; `1.442695040888963f * fast_logf`; `0.434294481903252f * fast_logf` |
//! | `owl-sqrt` | `sqrtf`, `llvm.sqrt.f32` | `arm_sqrtf` |
//! | `owl-fma-split` | `llvm.fma.f32(a, b, c)` | `fmul contract a, b` then `fadd contract` of it and `c` |
//!
//! Two more rows change what the lowering builds, not a call it emitted: `owl-cos5` (O6), the
//! fork's 5th-order `cos~` series (`filters::cos_expansion`), and `owl-pow` also makes `bp~`'s
//! coefficient `pow 2` an `llvm.pow.f32(r, 2.0)` call (`filters::bp_coeffs_ir`; hvcc mode
//! emits `r * r`), which the rule above then retargets.
//!
//! The fma split: OwlProgram's `HeavySource/HvUtils.h:283-284` defines `hv_fma_f(a, b, c)` as
//! `((a*b)+c)` under `ARM_CORTEX`, built with `-ffast-math` (`compile.mk:10`), so a fused
//! multiply-add of hvcc's C is two operations that GCC may contract. Every `llvm.fma.f32` an
//! hvcc-mode module holds stands for one `__hv_fma_f` (`HvMath.h:673`, HV_SIMD_NONE
//! `hv_fma_f`) of hvcc's C: the `__fma~f` that `fma_replacement` (`HeavyGraph.py:634`) makes of a
//! `*~` whose single edge lands on a `+~` (`Signal::Fma`, the two fused terms of `cos~`, the two
//! of `osc~.pd`'s series in `kernels::osc_sample` and the signal-rate `osc~`, the one of
//! `czero~` / `czero_rev~`) and `vd~`'s interpolation (`libs/pd/vd~.pd`); no other lowering
//! emits it. So every one is split, with LLVM's `contract` flag on both halves, which lets LLVM
//! fuse them again where it finds that faster: it does on an x86-64 host CPU with FMA, it does not
//! for thumbv7em (Cortex-M4's `vfma.f32` is marked slow), where GCC under `-ffast-math` does.
//!
//! The log constants are hvcc's (`HvControlUnop.c:40-41`, `HvMath.h:100`), each multiplied in
//! front of the call as the C writes it. hvcc's `__log2~f` is already lowered as
//! `1.442695040888963f * logf(x)` (`kernels::log2_f32`), so it becomes
//! `1.442695040888963f * fast_logf(x)` by the `logf` rule alone.
//!
//! The sqrt rule: OwlProgram maps `hv_sqrt_f` to `arm_sqrtf` (0 for x < 0 or NaN) but leaves a
//! direct `sqrtf` to libm (`basicmaths.h:108` is commented out). Every f32 sqrt an hvcc-mode module
//! holds comes from an `hv_sqrt_f` in hvcc's C (`sqrt~` / `rsqrt~` / `q8_sqrt~` / `q8_rsqrt~` via
//! `__hv_sqrt_f` / `__hv_rsqrt_f`, the control `sqrt` via `HV_UNOP_SQRT`, `expr` / `expr~`'s `sqrt`
//! via `hv_sqrt_f`; hvcc's C calls no `sqrtf` directly), so every one is retargeted.
//!
//! Only f32 calls are named here; the f64 libm calls the pd modes emit are not in an owl module.
//! The new callees are external declarations whose names the mid-end does not know, so it neither
//! folds nor rewrites them (a constant argument stays a run-time call, as in OwlProgram's build). A
//! call keeps its operands, name and call-site attributes; only its callee changes.
//!
//! Each declaration carries what OwlProgram's code does: no unwinding, it returns, frees nothing,
//! does not synchronise; `arm_sin_f32` / `arm_cos_f32` / `arm_sqrtf` read only constant data (CMSIS's
//! `const` sine table; `arm_sqrt_f32`'s local result), so `memory(none)`, as LLVM infers for such a
//! function; `fast_expf` / `fast_powf` / `fast_logf` read the tables `fast_pow_set_table` /
//! `fast_log_set_table` install before the patch runs, so `memory(read)`. Without these the mid-end
//! would treat every kernel call as a store to any memory and reload the patch's state around it.

use inkwell::attributes::{Attribute, AttributeLoc};
use inkwell::module::{Linkage, Module};
use inkwell::values::{
    CallSiteValue, FastMathFlags, FunctionValue, InstructionOpcode, InstructionValue,
};
use pdlang_front::pdparse::CompatMode;

/// hvcc's `1.442695040888963f` (`__hv_log2_f`, `HV_UNOP_LOG2`) as binary32.
pub(super) const OWL_LOG2_K: f32 = f32::from_bits(0x3FB8_AA3B);
/// hvcc's `0.434294481903252f` (`HV_UNOP_LOG10`) as binary32.
pub(super) const OWL_LOG10_K: f32 = f32::from_bits(0x3EDE_5BD9);

/// One retargeting rule: calls to `from` become calls to `to`, multiplied by `scale` when set.
struct Rule {
    kernel: &'static str,
    from: &'static str,
    to: &'static str,
    scale: Option<f32>,
}

const fn rule(kernel: &'static str, from: &'static str, to: &'static str) -> Rule {
    Rule {
        kernel,
        from,
        to,
        scale: None,
    }
}

/// The rules, in the order they run.
const RULES: [Rule; 13] = [
    rule("owl-sin", "sinf", "arm_sin_f32"),
    rule("owl-sin", "llvm.sin.f32", "arm_sin_f32"),
    rule("owl-cos", "cosf", "arm_cos_f32"),
    rule("owl-cos", "llvm.cos.f32", "arm_cos_f32"),
    rule("owl-exp", "expf", "fast_expf"),
    rule("owl-exp", "llvm.exp.f32", "fast_expf"),
    rule("owl-pow", "powf", "fast_powf"),
    rule("owl-pow", "llvm.pow.f32", "fast_powf"),
    rule("owl-log", "logf", "fast_logf"),
    Rule {
        kernel: "owl-log",
        from: "log2f",
        to: "fast_logf",
        scale: Some(OWL_LOG2_K),
    },
    Rule {
        kernel: "owl-log",
        from: "log10f",
        to: "fast_logf",
        scale: Some(OWL_LOG10_K),
    },
    rule("owl-sqrt", "sqrtf", "arm_sqrtf"),
    rule("owl-sqrt", "llvm.sqrt.f32", "arm_sqrtf"),
];

/// LLVM's `memory(read)`: `ModRefInfo::Ref` (1) in each 2-bit location field of `MemoryEffects`
/// (LLVM 23 has six: argument, inaccessible, errno, other and target memory; the unit test pins the
/// printed `memory(read)`). `memory(none)` is 0.
const MEMORY_READ: u64 = 0b0101_0101_0101;

/// Declare the OwlProgram kernel `name` of type `ty` with the attributes of the module doc.
fn declare_kernel<'ctx>(
    module: &Module<'ctx>,
    name: &str,
    ty: inkwell::types::FunctionType<'ctx>,
) -> FunctionValue<'ctx> {
    let f = module.add_function(name, ty, Some(Linkage::External));
    let ctx = module.get_context();
    let memory = if name.starts_with("fast_") {
        MEMORY_READ
    } else {
        0
    };
    for (kind, v) in [
        ("nounwind", 0),
        ("willreturn", 0),
        ("nofree", 0),
        ("nosync", 0),
        ("memory", memory),
    ] {
        let id = Attribute::get_named_enum_kind_id(kind);
        f.add_attribute(AttributeLoc::Function, ctx.create_enum_attribute(id, v));
    }
    f
}

/// Every call instruction in `module` whose callee is `f`.
fn calls_to<'ctx>(module: &Module<'ctx>, f: FunctionValue<'ctx>) -> Vec<InstructionValue<'ctx>> {
    let mut out = Vec::new();
    for g in module.get_functions() {
        for bb in g.get_basic_blocks() {
            for inst in bb.get_instructions() {
                if inst.get_opcode() != InstructionOpcode::Call {
                    continue;
                }
                let Ok(call) = CallSiteValue::try_from(inst) else {
                    continue;
                };
                if call.get_called_fn_value() == Some(f) {
                    out.push(inst);
                }
            }
        }
    }
    out
}

/// Rewrite the maths calls of `module` as the table above says, for each kernel `compat.owl`
/// turns on (all six in owl mode, none in any other mode). Returns how many calls were
/// retargeted. The module's other calls and instructions are untouched.
pub(crate) fn retarget_owl_maths(module: &Module, compat: CompatMode) -> usize {
    let mut n = 0;
    for r in RULES.iter().filter(|r| compat.owl(r.kernel)) {
        let Some(from) = module.get_function(r.from) else {
            continue;
        };
        let ty = from.get_type();
        let to = module
            .get_function(r.to)
            .unwrap_or_else(|| declare_kernel(module, r.to, ty));
        assert_eq!(to.get_type(), ty, "{} and {} differ in type", r.from, r.to);
        let calls = calls_to(module, from);
        if let Some(k) = r.scale {
            let ctx = module.get_context();
            let builder = ctx.create_builder();
            let f32t = ctx.f32_type();
            for &call in &calls {
                let next = call
                    .get_next_instruction()
                    .expect("a call is never a terminator");
                builder.position_before(&next);
                let value = CallSiteValue::try_from(call)
                    .expect("call")
                    .try_as_basic_value()
                    .basic()
                    .expect("a float result")
                    .into_float_value();
                let name = format!(
                    "{}.k",
                    call.get_name().and_then(|s| s.to_str().ok()).unwrap_or("")
                );
                let scaled = builder
                    .build_float_mul(f32t.const_float(k.into()), value, &name)
                    .expect("fmul");
                let scaled = scaled.as_instruction().expect("an fmul instruction");
                // Every user of the call now reads the product; the product reads the call.
                call.replace_all_uses_with(&scaled);
                scaled.set_operand(1, value);
            }
        }
        n += calls.len();
        from.replace_all_uses_with(to);
        // SAFETY: `from` is a declaration whose every use was just replaced by `to`.
        unsafe { from.delete() };
    }
    n
}

/// Split every `llvm.fma.f32(a, b, c)` call of `module` into `fmul contract a, b` and
/// `fadd contract` of the product and `c` (the module doc's fma split), when `compat.owl` turns
/// on `owl-fma-split`. The sum takes the call's name, the product that name with `.m`; the
/// intrinsic's declaration goes with its last call. Returns how many calls were split.
pub(crate) fn split_owl_fma(module: &Module, compat: CompatMode) -> usize {
    if !compat.owl("owl-fma-split") {
        return 0;
    }
    let Some(fma) = module.get_function("llvm.fma.f32") else {
        return 0;
    };
    let calls = calls_to(module, fma);
    let builder = module.get_context().create_builder();
    for &call in &calls {
        let arg = |i: u32| {
            call.get_operand(i)
                .and_then(|o| o.value())
                .expect("llvm.fma.f32 has three float operands")
                .into_float_value()
        };
        let (a, b, c) = (arg(0), arg(1), arg(2));
        let name = call
            .get_name()
            .and_then(|s| s.to_str().ok())
            .unwrap_or("")
            .to_string();
        // The sum takes the call's name, so the call gives it up first.
        call.set_name("").expect("a call's name can be cleared");
        builder.position_before(&call);
        let m = builder
            .build_float_mul(a, b, &format!("{}.m", name))
            .expect("fmul");
        let s = builder.build_float_add(m, c, &name).expect("fadd");
        let (m, s) = (
            m.as_instruction().expect("an fmul instruction"),
            s.as_instruction().expect("an fadd instruction"),
        );
        for inst in [m, s] {
            inst.set_fast_math_flags(FastMathFlags::AllowContract)
                .expect("a float operation takes fast-math flags");
        }
        call.replace_all_uses_with(&s);
        call.erase_from_basic_block();
    }
    // A module with no fused multiply-add keeps the declaration the builder always makes, as in
    // hvcc mode.
    if !calls.is_empty() {
        // SAFETY: every call of the intrinsic was just erased; nothing else refers to it.
        unsafe { fma.delete() };
    }
    calls.len()
}

#[cfg(test)]
mod retarget_tests;

#[cfg(test)]
mod fma_cos5_tests;
