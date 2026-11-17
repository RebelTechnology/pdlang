//! `-fcompat=owl`'s maths kernels O1-O3 (docs/DESIGN-owl-mode.md section 4): every libm call and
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
use inkwell::values::{CallSiteValue, FunctionValue, InstructionOpcode, InstructionValue};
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

#[cfg(test)]
mod retarget_tests;
