//! `retarget_owl_maths` (docs/DESIGN-owl-mode.md O1-O3): on a hand-built module holding every
//! name it rewrites and calls it must leave alone, and through the lowering on patches whose hvcc
//! C reaches each kernel.

use super::{retarget_owl_maths, OWL_LOG10_K, OWL_LOG2_K};
use crate::lower::build_module_from_graph;
use inkwell::context::Context;
use inkwell::module::{Linkage, Module};
use inkwell::values::{BasicMetadataValueEnum, CallSiteValue, InstructionOpcode};
use pdlang_front::pdparse::{CompatMode, Patch};

/// Every rewritten name, the name it becomes and its arity.
const RENAMED: [(&str, &str, usize); 13] = [
    ("sinf", "arm_sin_f32", 1),
    ("llvm.sin.f32", "arm_sin_f32", 1),
    ("cosf", "arm_cos_f32", 1),
    ("llvm.cos.f32", "arm_cos_f32", 1),
    ("expf", "fast_expf", 1),
    ("llvm.exp.f32", "fast_expf", 1),
    ("powf", "fast_powf", 2),
    ("llvm.pow.f32", "fast_powf", 2),
    ("logf", "fast_logf", 1),
    ("log2f", "fast_logf", 1),
    ("log10f", "fast_logf", 1),
    ("sqrtf", "arm_sqrtf", 1),
    ("llvm.sqrt.f32", "arm_sqrtf", 1),
];

/// f32 calls that stay: libm functions OwlProgram's build leaves to libm or that the rule does
/// not name, and LLVM intrinsics outside O1-O3.
const KEPT_F32: [(&str, usize); 8] = [
    ("tanf", 1),
    ("atan2f", 2),
    ("exp2f", 1),
    ("llvm.fabs.f32", 1),
    ("llvm.floor.f32", 1),
    ("llvm.maxnum.f32", 2),
    ("llvm.minnum.f32", 2),
    ("llvm.log.f32", 1),
];

/// f64 calls that stay (the pd modes' libm; never in an owl module, never renamed).
const KEPT_F64: [&str; 5] = ["sin", "cos", "exp", "log", "llvm.sqrt.f64"];

/// A module whose function `f(float x) -> float` calls each function of `RENAMED`, `KEPT_F32`
/// and `KEPT_F64` once (libm names external with a `nobuiltin` call site, as
/// `kernels::libm_call_f32` emits them; intrinsics plain) and returns the sum of the results.
fn all_calls(ctx: &Context) -> Module<'_> {
    let m = ctx.create_module("owl");
    let b = ctx.create_builder();
    let f32t = ctx.f32_type();
    let f64t = ctx.f64_type();
    let f = m.add_function("f", f32t.fn_type(&[f32t.into()], false), None);
    b.position_at_end(ctx.append_basic_block(f, "entry"));
    let x = f.get_nth_param(0).unwrap().into_float_value();
    let xd = b.build_float_ext(x, f64t, "xd").unwrap();
    let nb = ctx.create_enum_attribute(
        inkwell::attributes::Attribute::get_named_enum_kind_id("nobuiltin"),
        0,
    );
    let mut sum = f32t.const_float(0.0);
    let mut call = |name: &str, arity: usize, double: bool| {
        let t = if double { f64t } else { f32t };
        let callee = m.get_function(name).unwrap_or_else(|| {
            let params = vec![t.into(); arity];
            let link = (!name.starts_with("llvm.")).then_some(Linkage::External);
            m.add_function(name, t.fn_type(&params, false), link)
        });
        let arg: BasicMetadataValueEnum = if double { xd.into() } else { x.into() };
        let args = vec![arg; arity];
        let c = b.build_call(callee, &args, name).unwrap();
        if !name.starts_with("llvm.") {
            c.add_attribute(inkwell::attributes::AttributeLoc::Function, nb);
        }
        let mut v = c.try_as_basic_value().basic().unwrap().into_float_value();
        if double {
            v = b.build_float_trunc(v, f32t, "t").unwrap();
        }
        sum = b.build_float_add(sum, v, "sum").unwrap();
    };
    for (name, _, arity) in RENAMED {
        call(name, arity, false);
    }
    for (name, arity) in KEPT_F32 {
        call(name, arity, false);
    }
    for name in KEPT_F64 {
        call(name, 1, true);
    }
    b.build_return(Some(&sum)).unwrap();
    m.verify().expect("the hand-built module verifies");
    m
}

/// The callee names of `f`'s calls, in order.
fn callees(m: &Module) -> Vec<String> {
    let f = m.get_function("f").unwrap();
    let mut out = Vec::new();
    for bb in f.get_basic_blocks() {
        for inst in bb.get_instructions() {
            if inst.get_opcode() == InstructionOpcode::Call {
                let c = CallSiteValue::try_from(inst).unwrap();
                let callee = c.get_called_fn_value().unwrap();
                out.push(callee.get_name().to_str().unwrap().to_string());
            }
        }
    }
    out
}

/// In owl mode each name and intrinsic of O1-O3 becomes its OwlProgram kernel, its declaration is
/// gone, and every other call (f32 and f64) keeps its callee; the module still verifies.
#[test]
fn owl_mode_renames_each_libm_name_and_intrinsic_and_nothing_else() {
    let ctx = Context::create();
    let m = all_calls(&ctx);
    let n = retarget_owl_maths(&m, CompatMode::Owl);
    assert_eq!(n, RENAMED.len());
    m.verify().expect("the retargeted module verifies");
    let want: Vec<String> = RENAMED
        .iter()
        .map(|(_, to, _)| to.to_string())
        .chain(KEPT_F32.iter().map(|(name, _)| name.to_string()))
        .chain(KEPT_F64.iter().map(|name| name.to_string()))
        .collect();
    assert_eq!(callees(&m), want);
    for (from, to, _) in RENAMED {
        assert!(m.get_function(from).is_none(), "{} still declared", from);
        let k = m.get_function(to).expect("kernel declared");
        assert_eq!(k.count_basic_blocks(), 0, "{} is a declaration", to);
        assert_eq!(k.get_linkage(), Linkage::External);
    }
    let ir = m.print_to_string().to_string();
    // Each kernel's declaration and its attribute group: memory(none) for the CMSIS kernels,
    // memory(read) for the table kernels.
    let group = |n: &str| {
        let decl = ir
            .lines()
            .find(|l| l.starts_with(&format!("declare float @{}(", n)))
            .unwrap_or_else(|| panic!("{} declared\n{}", n, ir));
        let id = decl.rsplit_once(" #").expect("an attribute group").1;
        let head = format!("attributes #{} = {{ ", id);
        ir.lines()
            .find_map(|l| l.strip_prefix(head.as_str()))
            .unwrap_or_else(|| panic!("group {}\n{}", id, ir))
            .trim_end_matches(" }")
            .to_string()
    };
    for (to, memory) in [
        ("arm_sin_f32", "memory(none)"),
        ("arm_cos_f32", "memory(none)"),
        ("arm_sqrtf", "memory(none)"),
        ("fast_expf", "memory(read)"),
        ("fast_powf", "memory(read)"),
        ("fast_logf", "memory(read)"),
    ] {
        assert_eq!(
            group(to),
            format!("nofree nosync nounwind willreturn {}", memory),
            "{}",
            to
        );
    }
    assert!(
        ir.contains("declare float @fast_powf(float, float) #"),
        "{}",
        ir
    );
    // Calls keep their call-site attributes: a libm call's `nobuiltin` stays, an intrinsic's
    // call had none.
    let line = |pat: &str| {
        ir.lines()
            .find(|l| l.contains(pat))
            .unwrap_or_else(|| panic!("{} in\n{}", pat, ir))
            .to_string()
    };
    assert!(line("%sinf = call float @arm_sin_f32(").contains(") #"));
    assert!(!line("%llvm.sin.f32 = call float @arm_sin_f32(").contains(" #"));
    assert!(ir.contains(" = { nobuiltin }"), "{}", ir);
}

/// `log2f` and `log10f` become hvcc's constant times `fast_logf`, constant first as in the C, and
/// the product replaces the call's value; `logf` gets no multiply.
#[test]
fn owl_mode_scales_log2f_and_log10f_by_hvccs_constants() {
    let ctx = Context::create();
    let m = all_calls(&ctx);
    retarget_owl_maths(&m, CompatMode::Owl);
    let ir = m.print_to_string().to_string();
    // LLVM prints a binary32 constant that has no short decimal form as `f0x<bits>`.
    let k = |v: f32| format!("f0x{:08X}", v.to_bits());
    // hvcc's C literals, rounded once to binary32 as a C compiler rounds them.
    assert_eq!(Ok(OWL_LOG2_K), "1.442695040888963".parse::<f32>());
    assert_eq!(Ok(OWL_LOG10_K), "0.434294481903252".parse::<f32>());
    let lines: Vec<&str> = ir.lines().collect();
    for (name, kk) in [("log2f", OWL_LOG2_K), ("log10f", OWL_LOG10_K)] {
        let i = lines
            .iter()
            .position(|l| l.contains(&format!("%{} = call float @fast_logf(float %0)", name)))
            .unwrap_or_else(|| panic!("{} call in\n{}", name, ir));
        let want = format!("  %{}.k = fmul float {}, %{}", name, k(kk), name);
        assert_eq!(lines[i + 1], want, "{} after the call\n{}", name, ir);
        // The next add reads the product, not the call.
        assert!(
            lines[i + 2].ends_with(&format!(", %{}.k", name)),
            "{}: {}\n{}",
            name,
            lines[i + 2],
            ir
        );
    }
    let i = lines
        .iter()
        .position(|l| l.contains("%logf = call float @fast_logf(float %0)"))
        .unwrap();
    assert!(lines[i + 1].contains("fadd float"), "{}", lines[i + 1]);
    assert_eq!(ir.matches(" fmul ").count(), 2, "{}", ir);
}

/// The sqrt rule: every f32 sqrt (both forms; each is an `hv_sqrt_f` in hvcc's C) becomes
/// `arm_sqrtf`; the f64 intrinsic stays.
#[test]
fn owl_mode_sqrt_rule_takes_f32_sqrt_only() {
    let ctx = Context::create();
    let m = all_calls(&ctx);
    retarget_owl_maths(&m, CompatMode::Owl);
    let cs = callees(&m);
    assert_eq!(cs.iter().filter(|c| *c == "arm_sqrtf").count(), 2);
    assert!(cs.iter().any(|c| c == "llvm.sqrt.f64"));
    assert!(!cs.iter().any(|c| c == "sqrtf" || c == "llvm.sqrt.f32"));
}

/// No other mode changes anything.
#[test]
fn other_modes_change_nothing() {
    for mode in [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang] {
        let ctx = Context::create();
        let m = all_calls(&ctx);
        let before = m.print_to_string().to_string();
        assert_eq!(retarget_owl_maths(&m, mode), 0, "{:?}", mode);
        assert_eq!(m.print_to_string().to_string(), before, "{:?}", mode);
    }
}

// ---- through the lowering --------------------------------------------------------------------

/// Signal maths: `sqrt~`, `rsqrt~`, `pow~`, `exp~`, and `expr~` with sin / cos / exp / log / log10
/// / pow / sqrt.
const SIGNAL: &str = "#N canvas 0 0 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 60 sqrt~;\n\
     #X obj 130 60 rsqrt~;\n#X obj 230 60 pow~ 2;\n#X obj 330 60 exp~;\n\
     #X obj 30 90 expr~ sin($v1) + cos($v1) + exp($v1) + log($v1) + log10($v1) + pow($v1 \\, 2) + sqrt($v1);\n\
     #X obj 30 130 dac~;\n\
     #X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 0 0 3 0;\n#X connect 0 0 4 0;\n\
     #X connect 0 0 5 0;\n#X connect 1 0 6 0;\n#X connect 2 0 6 1;\n#X connect 3 0 6 0;\n\
     #X connect 4 0 6 1;\n#X connect 5 0 6 0;\n";

fn patch(text: &str, mode: CompatMode) -> Patch {
    let mut p = pdlang_front::pdtree::load_patch_file("p_owl.pd", text).expect("loads");
    p.compat = mode;
    p
}

fn ir(text: &str, mode: CompatMode) -> String {
    let ctx = Context::create();
    let m = build_module_from_graph(&ctx, "m", &patch(text, mode))
        .unwrap_or_else(|e| panic!("{:?} lowers: {}", mode, e));
    m.verify().expect("verifies");
    m.print_to_string().to_string()
}

/// The non-empty lines of an IR text that are neither declarations, comments nor attribute
/// groups, each with a trailing `#N` attribute-group reference removed (the groups renumber when
/// an intrinsic's declaration goes) and with `renames` applied.
fn body(ir: &str, renames: &[(&str, &str)]) -> Vec<String> {
    ir.lines()
        .filter(|l| {
            !l.is_empty()
                && !l.starts_with("declare ")
                && !l.starts_with(';')
                && !l.starts_with("attributes #")
        })
        .map(|l| {
            let mut s = match l.rsplit_once(" #") {
                Some((head, n)) if !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()) => {
                    head.to_string()
                }
                _ => l.to_string(),
            };
            for (from, to) in renames {
                s = s.replace(&format!("@{}(", from), &format!("@{}(", to));
            }
            s
        })
        .collect()
}

/// Owl mode's IR of the signal patch is hvcc mode's with exactly the O1-O3 callees renamed
/// (`log10f`'s multiply aside) and `osc~`'s fused terms split (O4, [`split_fma_line`]), and hvcc
/// mode's IR names no OwlProgram kernel.
#[test]
fn lowered_signal_maths_call_owlprograms_kernels_in_owl_mode_only() {
    let hv = ir(SIGNAL, CompatMode::Hvcc);
    let owl = ir(SIGNAL, CompatMode::Owl);
    for kernel in [
        "arm_sin_f32",
        "arm_cos_f32",
        "fast_expf",
        "fast_powf",
        "fast_logf",
        "arm_sqrtf",
    ] {
        assert!(!hv.contains(kernel), "hvcc mode calls {}", kernel);
        assert!(
            owl.contains(&format!("call float @{}(", kernel)),
            "owl mode calls {}\n{}",
            kernel,
            owl
        );
    }
    for from in ["sinf", "cosf", "expf", "powf", "logf", "log10f", "sqrtf"] {
        assert!(
            !owl.contains(&format!("@{}(", from)),
            "owl still calls {}",
            from
        );
    }
    for from in ["llvm.exp.f32", "llvm.pow.f32", "llvm.sqrt.f32"] {
        assert!(
            hv.contains(&format!("@{}(", from)),
            "hvcc mode calls {}",
            from
        );
        assert!(
            !owl.contains(&format!("@{}(", from)),
            "owl still calls {}",
            from
        );
    }
    let renames: Vec<(&str, &str)> = RENAMED.iter().map(|(from, to, _)| (*from, *to)).collect();
    // hvcc mode's body, renamed, with each log10f call followed by its multiply and its users
    // reading the product.
    let k = format!("f0x{:08X}", OWL_LOG10_K.to_bits());
    let logs: Vec<String> = hv
        .lines()
        .filter(|l| l.contains("@log10f("))
        .filter_map(|l| l.split_whitespace().next().map(str::to_string))
        .collect();
    assert!(
        !logs.is_empty(),
        "the expr~ calls log10f in hvcc mode\n{}",
        hv
    );
    let mut want = Vec::new();
    for l in body(&hv, &renames) {
        let def = l.split_whitespace().next().unwrap_or("").to_string();
        if logs.contains(&def) {
            want.push(l);
            want.push(format!("  {}.k = fmul float {}, {}", def, k, def));
        } else if let Some(split) = split_fma_line(&l) {
            want.extend(split);
        } else {
            want.push(logs.iter().fold(l, |l, v| rename_value(&l, v)));
        }
    }
    let got = body(&owl, &[]);
    assert_eq!(got.len(), want.len(), "owl:\n{}\nhvcc:\n{}", owl, hv);
    for (g, w) in got.iter().zip(&want) {
        assert_eq!(g, w, "owl:\n{}\nhvcc:\n{}", owl, hv);
    }
}

/// An hvcc-mode `%v = call float @llvm.fma.f32(float a, float b, float c)` as owl mode's fma split
/// writes it (`split_owl_fma`): `%v.m = fmul contract float a, b` and
/// `%v = fadd contract float %v.m, c`. `None` for every other line.
fn split_fma_line(line: &str) -> Option<[String; 2]> {
    let (def, rest) = line
        .trim_start()
        .split_once(" = call float @llvm.fma.f32(")?;
    let args: Vec<&str> = rest
        .strip_suffix(')')?
        .split(", ")
        .map(|a| a.strip_prefix("float ").expect("a float operand"))
        .collect();
    let [a, b, c] = args[..] else {
        panic!("three operands: {}", line);
    };
    Some([
        format!("  {}.m = fmul contract float {}, {}", def, a, b),
        format!("  {} = fadd contract float {}.m, {}", def, def, c),
    ])
}

/// `line` with every whole-token use of the value `v` (e.g. `%log10f3`) read as `v.k`.
fn rename_value(line: &str, v: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(i) = rest.find(v) {
        let after = &rest[i + v.len()..];
        let whole = after.is_empty() || after.starts_with([',', ')', ' ', ']']);
        out.push_str(&rest[..i + v.len()]);
        if whole {
            out.push_str(".k");
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// `sqrt~` keeps hvcc's guard around the kernel in owl mode: `x > 0 && s != 0 ? s : 0` with
/// `s = arm_sqrtf(x)`.
#[test]
fn lowered_sqrt_keeps_its_guard_around_arm_sqrtf() {
    const SQRT: &str = "#N canvas 0 0 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 60 sqrt~;\n\
                        #X obj 30 90 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    let owl = ir(SQRT, CompatMode::Owl);
    assert_eq!(owl.matches("call float @arm_sqrtf(").count(), 1, "{}", owl);
    assert!(owl.contains("%sqrt_gt = fcmp ogt float"), "{}", owl);
    assert!(owl.contains("select i1 %sqrt_keep"), "{}", owl);
}
