//! `-fmath=host`: the transcendental maths as host imports.
//!
//! With the flag, every call the lowering emits to a transcendental libm function or its LLVM
//! intrinsic calls a function of the host instead, named `pdlang_<libm name>`: an f32 call
//! (`expf`, `llvm.exp.f32`) becomes `pdlang_expf`, an f64 call (`exp`, `llvm.exp.f64`, the pd
//! modes' double maths) `pdlang_exp`. The import has the libm function's signature, so a host
//! that has nothing better defines it as the libm function (`examples/host-c/hostmath_libm.c`);
//! a device host maps it to its own kernels (OwlProgram's `fast_*` / CMSIS functions, whose
//! tables the firmware loads at run time).
//!
//! The functions ([`HOST_MATHS`]) are every transcendental one the lowering emits; the
//! intrinsics ([`HOST_INTRINSICS`]) are those of the same functions LLVM has. Exact operations
//! stay as they are (`sqrt`, `fabs`, `floor`, `ceil`, `trunc`, `round`, `rint`, `nearbyint`,
//! `copysign`, `fma`, `fmod`, `minnum` / `maxnum`): a host could not compute them better.
//!
//! Each import is declared `nounwind willreturn nofree nosync memory(inaccessiblemem: read)`: it
//! returns, does not unwind, free or synchronise, and reads only memory the module cannot see (a
//! host's tables), so the mid-end keeps the patch's state in registers across a call. The mid-end
//! does not know the names, so it never folds or rewrites a call (a constant argument stays a
//! run-time call). A call keeps its operands, name, flags and call-site attributes; only its
//! callee changes.

use inkwell::attributes::{Attribute, AttributeLoc};
use inkwell::module::{Linkage, Module};
use inkwell::types::{BasicMetadataTypeEnum, BasicTypeEnum, FloatType, FunctionType};
use inkwell::values::{CallSiteValue, FunctionValue, InstructionOpcode};

/// The libm functions (their double names; `<name>f` is the float one) that become imports.
pub const HOST_MATHS: [&str; 24] = [
    "exp", "exp2", "expm1", "log", "log2", "log10", "log1p", "pow", "sin", "cos", "tan", "asin",
    "acos", "atan", "atan2", "sinh", "cosh", "tanh", "asinh", "acosh", "atanh", "cbrt", "erf",
    "erfc",
];

/// The functions of [`HOST_MATHS`] that have an LLVM intrinsic (`llvm.<name>.f32` / `.f64`).
pub const HOST_INTRINSICS: [&str; 16] = [
    "exp", "exp2", "log", "log2", "log10", "pow", "sin", "cos", "tan", "asin", "acos", "atan",
    "atan2", "sinh", "cosh", "tanh",
];

/// The prefix of every import's name.
pub const HOST_PREFIX: &str = "pdlang_";

/// The functions of [`HOST_MATHS`] that take two arguments.
const BINARY: [&str; 2] = ["pow", "atan2"];

/// LLVM's `memory(inaccessiblemem: read)`: `ModRefInfo::Ref` (1) in the 2-bit field of the
/// inaccessible-memory location (the second field of `MemoryEffects`; the unit test pins the
/// printed text).
const MEMORY_INACCESSIBLE_READ: u64 = 0b01 << 2;

/// The libm function a callee name stands for, and whether it is the float one: `expf` and
/// `llvm.exp.f32` give `("exp", true)`, `exp` and `llvm.exp.f64` `("exp", false)`. `None` for
/// every other name.
fn libm_of(name: &str) -> Option<(&'static str, bool)> {
    if let Some(rest) = name.strip_prefix("llvm.") {
        let (base, width) = rest.rsplit_once('.')?;
        let single = match width {
            "f32" => true,
            "f64" => false,
            _ => return None,
        };
        return HOST_INTRINSICS
            .iter()
            .find(|b| **b == base)
            .map(|b| (*b, single));
    }
    HOST_MATHS.iter().find_map(|b| {
        if name == *b {
            Some((*b, false))
        } else if name.strip_suffix('f') == Some(*b) {
            Some((*b, true))
        } else {
            None
        }
    })
}

/// The import a call to `name` becomes (`expf` -> `pdlang_expf`), or `None` when `name` is not
/// a transcendental libm function or intrinsic.
pub fn host_name(name: &str) -> Option<String> {
    let (base, single) = libm_of(name)?;
    Some(format!(
        "{}{}{}",
        HOST_PREFIX,
        base,
        if single { "f" } else { "" }
    ))
}

/// The C prototype of the import `name` (`float pdlang_powf(float, float)`), or `None` when
/// `name` is not one ([`host_name`]'s result).
pub fn host_prototype(name: &str) -> Option<String> {
    let rest = name.strip_prefix(HOST_PREFIX)?;
    let (base, single) = libm_of(rest)?;
    if host_name(rest).as_deref() != Some(name) || rest.starts_with("llvm.") {
        return None;
    }
    let t = if single { "float" } else { "double" };
    let params = if BINARY.contains(&base) {
        format!("{t}, {t}")
    } else {
        t.to_string()
    };
    Some(format!("{t} {name}({params})"))
}

/// Whether `ty` is the libm signature of `base` in the width `single` says.
fn is_libm_type(ty: FunctionType, base: &str, single: bool) -> bool {
    let want = |f: FloatType| f.get_bit_width() == if single { 32 } else { 64 };
    let arity = if BINARY.contains(&base) { 2 } else { 1 };
    let ret_ok = matches!(ty.get_return_type(), Some(BasicTypeEnum::FloatType(f)) if want(f));
    let params = ty.get_param_types();
    ret_ok
        && !ty.is_var_arg()
        && params.len() == arity
        && params
            .iter()
            .all(|p| matches!(p, BasicMetadataTypeEnum::FloatType(f) if want(*f)))
}

/// Declare the import `name` of type `ty` with the attributes of the module doc.
fn declare_import<'ctx>(
    module: &Module<'ctx>,
    name: &str,
    ty: FunctionType<'ctx>,
) -> FunctionValue<'ctx> {
    let f = module.add_function(name, ty, Some(Linkage::External));
    let ctx = module.get_context();
    for (kind, v) in [
        ("nounwind", 0),
        ("willreturn", 0),
        ("nofree", 0),
        ("nosync", 0),
        ("memory", MEMORY_INACCESSIBLE_READ),
    ] {
        let id = Attribute::get_named_enum_kind_id(kind);
        f.add_attribute(AttributeLoc::Function, ctx.create_enum_attribute(id, v));
    }
    f
}

/// How many call instructions in `module` call `f`.
fn calls_to(module: &Module, f: FunctionValue) -> usize {
    let mut n = 0;
    for g in module.get_functions() {
        for bb in g.get_basic_blocks() {
            for inst in bb.get_instructions() {
                if inst.get_opcode() != InstructionOpcode::Call {
                    continue;
                }
                if CallSiteValue::try_from(inst).is_ok_and(|c| c.get_called_fn_value() == Some(f)) {
                    n += 1;
                }
            }
        }
    }
    n
}

/// Make every transcendental maths call of `module` a call to its host import (the module doc);
/// returns how many calls were retargeted. A declaration whose type is not the libm signature is
/// left alone; nothing else in the module changes.
pub fn import_host_maths(module: &Module) -> usize {
    let decls: Vec<_> = module
        .get_functions()
        .filter(|f| f.count_basic_blocks() == 0)
        .collect();
    let mut n = 0;
    for from in decls {
        let Ok(name) = from.get_name().to_str() else {
            continue;
        };
        let Some((base, single)) = libm_of(name) else {
            continue;
        };
        let ty = from.get_type();
        if !is_libm_type(ty, base, single) {
            continue;
        }
        let to_name = host_name(name).expect("a libm name has an import");
        let to = module
            .get_function(&to_name)
            .unwrap_or_else(|| declare_import(module, &to_name, ty));
        assert_eq!(to.get_type(), ty, "{} and {} differ in type", name, to_name);
        n += calls_to(module, from);
        from.replace_all_uses_with(to);
        // SAFETY: `from` is a declaration whose every use was just replaced by `to`.
        unsafe { from.delete() };
    }
    n
}

#[cfg(test)]
mod tests;
