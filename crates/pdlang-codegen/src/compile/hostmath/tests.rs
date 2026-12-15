//! `import_host_maths` on a hand-built module holding every name it rewrites and calls it must
//! leave alone, and through `compile::build` on a patch of each mode.

use super::*;
use crate::compile::{build, Abi, Precision, Request};
use inkwell::context::Context;
use inkwell::values::{BasicMetadataValueEnum, CallSiteValue, InstructionOpcode};
use pdlang_front::pdparse::CompatMode;

/// The exact operations that stay (name, arity, double).
const KEPT: [(&str, usize, bool); 14] = [
    ("sqrtf", 1, false),
    ("llvm.sqrt.f32", 1, false),
    ("llvm.sqrt.f64", 1, true),
    ("llvm.fabs.f32", 1, false),
    ("llvm.floor.f32", 1, false),
    ("llvm.ceil.f64", 1, true),
    ("llvm.trunc.f32", 1, false),
    ("llvm.round.f32", 1, false),
    ("llvm.rint.f64", 1, true),
    ("llvm.copysign.f32", 2, false),
    ("llvm.maxnum.f32", 2, false),
    ("llvm.minnum.f32", 2, false),
    ("fmodf", 2, false),
    ("fmod", 2, true),
];

/// Every renamed callee: (from, to, arity, double).
fn renamed() -> Vec<(String, String, usize, bool)> {
    let arity = |b: &str| if BINARY.contains(&b) { 2 } else { 1 };
    let mut v = Vec::new();
    for b in HOST_MATHS {
        v.push((format!("{b}f"), format!("pdlang_{b}f"), arity(b), false));
        v.push((b.to_string(), format!("pdlang_{b}"), arity(b), true));
    }
    for b in HOST_INTRINSICS {
        v.push((
            format!("llvm.{b}.f32"),
            format!("pdlang_{b}f"),
            arity(b),
            false,
        ));
        v.push((
            format!("llvm.{b}.f64"),
            format!("pdlang_{b}"),
            arity(b),
            true,
        ));
    }
    v
}

/// A module whose function `f(float x) -> float` calls each renamed and each kept function once
/// (libm names external with a `nobuiltin` call site, as the lowering emits them; intrinsics
/// plain) and returns the sum of the results.
fn all_calls(ctx: &Context) -> Module<'_> {
    let m = ctx.create_module("hostmath");
    let b = ctx.create_builder();
    let f32t = ctx.f32_type();
    let f64t = ctx.f64_type();
    let f = m.add_function("f", f32t.fn_type(&[f32t.into()], false), None);
    b.position_at_end(ctx.append_basic_block(f, "entry"));
    let x = f.get_nth_param(0).unwrap().into_float_value();
    let xd = b.build_float_ext(x, f64t, "xd").unwrap();
    let nb = ctx.create_enum_attribute(Attribute::get_named_enum_kind_id("nobuiltin"), 0);
    let mut sum = f32t.const_float(0.0);
    let mut call = |name: &str, arity: usize, double: bool| {
        let t = if double { f64t } else { f32t };
        let callee = m.get_function(name).unwrap_or_else(|| {
            let params = vec![t.into(); arity];
            let link = (!name.starts_with("llvm.")).then_some(Linkage::External);
            m.add_function(name, t.fn_type(&params, false), link)
        });
        let arg: BasicMetadataValueEnum = if double { xd.into() } else { x.into() };
        let c = b.build_call(callee, &vec![arg; arity], "r").unwrap();
        if !name.starts_with("llvm.") {
            c.add_attribute(AttributeLoc::Function, nb);
        }
        let mut v = c.try_as_basic_value().basic().unwrap().into_float_value();
        if double {
            v = b.build_float_trunc(v, f32t, "t").unwrap();
        }
        sum = b.build_float_add(sum, v, "sum").unwrap();
    };
    for (name, _, arity, double) in renamed() {
        call(&name, arity, double);
    }
    for (name, arity, double) in KEPT {
        call(name, arity, double);
    }
    b.build_return(Some(&sum)).unwrap();
    m.verify().expect("the hand-built module verifies");
    m
}

/// The callee names of every call in `m`, in order.
fn callees(m: &Module) -> Vec<String> {
    let mut out = Vec::new();
    for f in m.get_functions() {
        for bb in f.get_basic_blocks() {
            for inst in bb.get_instructions() {
                if inst.get_opcode() != InstructionOpcode::Call {
                    continue;
                }
                let Ok(c) = CallSiteValue::try_from(inst) else {
                    continue;
                };
                if let Some(callee) = c.get_called_fn_value() {
                    out.push(callee.get_name().to_str().unwrap().to_string());
                }
            }
        }
    }
    out
}

/// Each transcendental libm name and intrinsic, in both widths, becomes its `pdlang_*` import; its
/// declaration is gone; the exact operations keep their callees; the module still verifies; each
/// import is declared with the promised attributes; a call keeps its call-site attributes.
#[test]
fn renames_each_transcendental_name_and_nothing_else() {
    let ctx = Context::create();
    let m = all_calls(&ctx);
    let ren = renamed();
    assert_eq!(import_host_maths(&m), ren.len());
    m.verify().expect("the retargeted module verifies");
    let want: Vec<String> = ren
        .iter()
        .map(|(_, to, _, _)| to.clone())
        .chain(KEPT.iter().map(|(n, _, _)| n.to_string()))
        .collect();
    assert_eq!(callees(&m), want);
    let ir = m.print_to_string().to_string();
    for (from, to, arity, double) in &ren {
        assert!(m.get_function(from).is_none(), "{} still declared", from);
        let k = m.get_function(to).expect("import declared");
        assert_eq!(k.count_basic_blocks(), 0, "{} is a declaration", to);
        assert_eq!(k.get_linkage(), Linkage::External);
        let t = if *double { "double" } else { "float" };
        let params = vec![t; *arity].join(", ");
        let decl = ir
            .lines()
            .find(|l| l.starts_with(&format!("declare {t} @{to}({params}) #")))
            .unwrap_or_else(|| panic!("{} declared\n{}", to, ir));
        let id = decl.rsplit_once(" #").expect("an attribute group").1;
        let head = format!("attributes #{} = {{ ", id);
        let group = ir
            .lines()
            .find_map(|l| l.strip_prefix(head.as_str()))
            .unwrap_or_else(|| panic!("group {}\n{}", id, ir));
        assert_eq!(
            group, "nofree nosync nounwind willreturn memory(inaccessiblemem: read) }",
            "{}",
            to
        );
        // The C prototype the header prints.
        let proto = format!("{t} {to}({params})");
        assert_eq!(host_prototype(to).as_deref(), Some(proto.as_str()));
    }
    // A libm call's `nobuiltin` call-site attribute stays (the first `pdlang_expf` call was
    // `expf`'s); an intrinsic's call had none (the second was `llvm.exp.f32`'s).
    let calls: Vec<&str> = ir
        .lines()
        .filter(|l| l.contains("call float @pdlang_expf("))
        .collect();
    assert_eq!(calls.len(), 2, "{}", ir);
    let id = calls[0].rsplit_once(" #").expect("call-site attributes").1;
    assert!(
        ir.contains(&format!("attributes #{} = {{ nobuiltin }}", id)),
        "{}",
        ir
    );
    assert!(calls[1].ends_with(')'), "{}", calls[1]);
    for (name, _, _) in KEPT {
        assert!(m.get_function(name).is_some(), "{} kept", name);
        assert_eq!(host_name(name), None, "{}", name);
    }
}

/// The names that are not maths stay; a declaration with another type is left alone.
#[test]
fn host_name_and_prototype_refuse_other_names() {
    for n in [
        "expf2",
        "llvm.exp.v4f32",
        "llvm.exp.f16",
        "pdlang_render",
        "fexp",
        "llvm.fma.f32",
    ] {
        assert_eq!(host_name(n), None, "{}", n);
    }
    assert_eq!(host_name("llvm.pow.f32").as_deref(), Some("pdlang_powf"));
    assert_eq!(host_name("log1p").as_deref(), Some("pdlang_log1p"));
    for n in ["pdlang_sqrtf", "pdlang_llvm.exp.f32", "expf", "pdlang_"] {
        assert_eq!(host_prototype(n), None, "{}", n);
    }
    assert_eq!(
        host_prototype("pdlang_atan2").as_deref(),
        Some("double pdlang_atan2(double, double)")
    );
    let ctx = Context::create();
    let m = ctx.create_module("odd");
    let i32t = ctx.i32_type();
    m.add_function("exp", i32t.fn_type(&[i32t.into()], false), None);
    assert_eq!(import_host_maths(&m), 0);
    assert!(m.get_function("exp").is_some() && m.get_function("pdlang_exp").is_none());
}

/// One patch of every maths object the task names: mtof~, ftom~, dbtorms~, exp~, `expr~` with
/// pow / sin / cos / atan2 / log, control `mtof` / `expr`, `osc~`, `vcf~`.
const MATHS: &str = "#N canvas 0 0 450 300 12;\n\
#X obj 30 30 osc~ 220;\n\
#X obj 30 60 mtof~;\n\
#X obj 30 90 ftom~;\n\
#X obj 30 120 dbtorms~;\n\
#X obj 30 150 exp~;\n\
#X obj 30 180 expr~ pow($v1 \\, 1.5) + sin($v1) + cos($v1) + atan2($v1 \\, 2) + log($v1 + 2);\n\
#X obj 230 30 r pin;\n\
#X obj 230 60 mtof;\n\
#X obj 230 90 expr exp($f1) + log($f1 + 1) + pow($f1 \\, 2);\n\
#X obj 230 120 sig~;\n\
#X obj 330 150 vcf~ 4;\n\
#X obj 30 240 *~ 0.5;\n\
#X obj 30 270 dac~;\n\
#X obj 230 0 loadbang;\n\
#X msg 300 0 60;\n\
#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
#X connect 4 0 5 0;\n#X connect 5 0 11 0;\n#X connect 6 0 7 0;\n#X connect 7 0 8 0;\n\
#X connect 8 0 9 0;\n#X connect 9 0 10 0;\n#X connect 0 0 10 1;\n#X connect 10 0 11 0;\n\
#X connect 11 0 12 0;\n#X connect 13 0 14 0;\n#X connect 14 0 7 0;\n";

/// The module `compile::build` makes of `text` in `compat`, as text, with `-fmath=host` or not.
fn ir_of(text: &str, compat: CompatMode, math_host: bool) -> String {
    ir_of_precision(text, compat, math_host, Precision::Double)
}

/// [`ir_of`] with `-fprecision=` as well.
fn ir_of_precision(
    text: &str,
    compat: CompatMode,
    math_host: bool,
    precision: Precision,
) -> String {
    let ctx = Context::create();
    let req = Request {
        path: "phostmath_test.pd",
        text,
        compat,
        random_seeds: None,
        noise_seeds: None,
        max_sr: 48000,
        abi: Abi::Ctx,
        include: &[],
        finite_math_only: false,
        math_host,
        precision,
        sym_prefix: "",
        text_line_cap: 64,
        max_pending_messages: 64,
        host_atoms: pdlang_control::control::HostAtoms::All,
        host_receives: None,
        host_block_multiple: 1,
    };
    let (m, _) = build(&ctx, &req, |_, _| -> Result<(), ()> { Ok(()) })
        .unwrap_or_else(|_| panic!("the maths patch builds in {:?}", compat));
    m.print_to_string().to_string()
}

/// The callee of every `call` line of `ir` (`@name(`), in order.
fn called(ir: &str) -> Vec<String> {
    ir.lines()
        .filter(|l| !l.starts_with("declare") && l.contains("call "))
        .filter_map(|l| {
            let at = l.find(" @")? + 2;
            let end = at + l[at..].find('(')?;
            Some(l[at..end].to_string())
        })
        .collect()
}

/// In each mode, the module with `-fmath=host` calls the import of every maths call the module
/// without it makes, one for one in order, and no transcendental libm function or intrinsic is
/// left (called or declared); the module without the flag calls no import.
#[test]
fn each_mode_calls_an_import_for_each_maths_call() {
    for mode in [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang] {
        let off = ir_of(MATHS, mode, false);
        let on = ir_of(MATHS, mode, true);
        let before = called(&off);
        assert!(
            before.iter().all(|c| host_prototype(c).is_none()),
            "{:?}",
            mode
        );
        let maths: Vec<String> = before.iter().filter_map(|c| host_name(c)).collect();
        assert!(maths.len() >= 8, "{:?}: {:?}", mode, before);
        let after: Vec<String> = called(&on)
            .into_iter()
            .filter(|c| c.starts_with(HOST_PREFIX) && host_prototype(c).is_some())
            .collect();
        assert_eq!(after, maths, "{:?}", mode);
        // Every other call is unchanged, in order.
        let rest = |v: Vec<String>| -> Vec<String> {
            v.into_iter()
                .filter(|c| host_name(c).is_none() && host_prototype(c).is_none())
                .collect()
        };
        assert_eq!(rest(called(&on)), rest(before.clone()), "{:?}", mode);
        for line in on.lines().filter(|l| l.starts_with("declare")) {
            let at = line.find(" @").unwrap() + 2;
            let name = &line[at..at + line[at..].find('(').unwrap()];
            assert_eq!(host_name(name), None, "{:?}: {} left", mode, line);
        }
        // Each width the mode uses is there: the pd modes' double maths, hvcc mode's float.
        let has = |n: &str| after.iter().any(|c| c == n);
        let want: &[&str] = match mode {
            CompatMode::Hvcc => &[
                "pdlang_expf",
                "pdlang_logf",
                "pdlang_powf",
                "pdlang_sinf",
                "pdlang_cosf",
                "pdlang_atan2f",
            ],
            _ => &[
                "pdlang_exp",
                "pdlang_log",
                "pdlang_pow",
                "pdlang_atan2",
                "pdlang_expf",
                "pdlang_logf",
                "pdlang_sinf",
                "pdlang_cosf",
            ],
        };
        for n in want {
            assert!(has(n), "{:?}: {} in {:?}", mode, n, after);
        }
    }
}
