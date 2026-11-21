//! C externals as block units (docs/DESIGN-externals.md sections 2.4 and 2.5): the signal seam.
//!
//! A class in [`LOWERED`] with a descriptor (`externals/descriptors/<class>.desc`, read through
//! `pdlang_control::control::ext_class`) is a unit like `fft~`: the cut, the levels, the taps and the signal-loop check
//! are `unit.rs`'s. Its body is not emitted IR but the external's own `perform` routine, run by the shim
//! (`externals/shim/pdshim.c`) over the unit's `unit<K>_in<E>` / `unit<K>_out<P>` vectors. The module only calls the
//! shim's host entries and the external's `setup` function, none of them defined in it: the host links
//! `pdshim.c` and the external's C. The `pdlang_ext_*` names belong to the shim, so `--symbol-prefix` does not touch
//! them.
//!
//! `pdlang_init` makes the instances, in the order of their boxes' node indices (the shim numbers them as they are
//! created, and [`UnitInst::ext_inst`](super::UnitInst) is that number):
//!
//! ```text
//! pdlang_ext_start(sr)                       a fresh shim at the ctx's sample rate, 64-sample blocks
//! pdlang_ext_setup(<class>_setup)            once per class, in the order the instances first use them
//! pdlang_ext_new_floats(class, n, args, in_lets, out_lets)   per instance: the box's constant creation arguments
//! pdlang_ext_dsp(inst, vecs, nvecs)          per instance: its signal vectors (inputs first, then outputs)
//! ```
//!
//! and `pdlang_process` calls `pdlang_ext_perform(inst)` once per tick where an emitted body would run. The let kinds
//! passed to `pdlang_ext_new_floats` are the descriptor's: an external whose lets differ is inert (its outputs stay
//! zero). The shim keeps the vector addresses `pdlang_ext_dsp` was given, so the ctx must not move after
//! `pdlang_init`, and it keeps one global state: a process holds one ctx with externals.

use super::UnitPlan;
use crate::lower::{entry_alloca, Builder, Context, DelayRt, Module, Patch};
use inkwell::module::Linkage;
use inkwell::values::{BasicMetadataValueEnum, FloatValue, FunctionValue};
use inkwell::AddressSpace;
use pdlang_control::control::{ext_class, ExtClass};
use pdlang_front::pdparse::Arg;

/// The externals the lowering builds a unit for: every one has all signal lets (the unit's inlets and outlets are the
/// signal inlets and outlets in order) and no clock, message method or outlet emission from `perform`.
const LOWERED: [&str; 1] = ["lrshift~"];

/// The descriptor of the external class `name`, when `patch`'s mode follows Pd (hvcc mode has no externals) and the
/// lowering builds the class.
pub(in crate::lower) fn lowered_class(patch: &Patch, name: &str) -> Option<&'static ExtClass> {
    if !patch.compat.follows_pd() || !LOWERED.contains(&name) {
        return None;
    }
    ext_class(name)
}

/// The shim's host entry `name`, declared on first use.
fn host_fn<'ctx>(
    module: &Module<'ctx>,
    name: &str,
    make: impl FnOnce() -> inkwell::types::FunctionType<'ctx>,
) -> FunctionValue<'ctx> {
    module
        .get_function(name)
        .unwrap_or_else(|| module.add_function(name, make(), Some(Linkage::External)))
}

/// `pdlang_process`: one `pdlang_ext_perform(inst)`.
pub(in crate::lower) fn emit_perform<'ctx>(
    ctx: &'ctx Context,
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    inst: usize,
) {
    let (i32t, voidt) = (ctx.i32_type(), ctx.void_type());
    let f = host_fn(module, "pdlang_ext_perform", || {
        voidt.fn_type(&[i32t.into()], false)
    });
    builder
        .build_call(
            f,
            &[i32t.const_int(inst as u64, false).into()],
            "ext.perform",
        )
        .unwrap();
}

/// `pdlang_init`'s external sequence (the module doc), emitted at the builder's position after the unit buffers are
/// allocated. A box whose creation arguments Pd would not accept, or that the shim cannot take as floats, is refused.
pub(in crate::lower) fn emit_init<'ctx>(
    ctx: &'ctx Context,
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    sr: FloatValue<'ctx>,
    patch: &Patch,
    plan: &UnitPlan,
    dl: &DelayRt<'ctx>,
) -> Result<(), String> {
    let mut exts: Vec<(usize, &super::UnitInst)> = plan
        .units
        .iter()
        .filter_map(|u| u.ext_inst.map(|k| (k, u)))
        .collect();
    if exts.is_empty() {
        return Ok(());
    }
    exts.sort_by_key(|(k, _)| *k);
    let (i32t, f64t, voidt) = (ctx.i32_type(), ctx.f64_type(), ctx.void_type());
    let ptr = ctx.ptr_type(AddressSpace::default());
    let host = |name: &str, ty: inkwell::types::FunctionType<'ctx>| host_fn(module, name, || ty);

    let start = host("pdlang_ext_start", voidt.fn_type(&[f64t.into()], false));
    builder
        .build_call(start, &[sr.into()], "ext.start")
        .unwrap();

    let setup = host("pdlang_ext_setup", i32t.fn_type(&[ptr.into()], false));
    let mut done: Vec<&str> = Vec::new();
    let mut classes: Vec<(&'static ExtClass, &pdlang_front::pdparse::Node)> = Vec::new();
    for (_, u) in &exts {
        let node = patch
            .node(u.node)
            .ok_or_else(|| format!("node {} is not a box", u.node))?;
        let cls = lowered_class(patch, &node.name)
            .ok_or_else(|| format!("{} (node {}) is not a lowered external", node.name, u.node))?;
        classes.push((cls, node));
        if !done.contains(&cls.name.as_str()) {
            done.push(cls.name.as_str());
            let f = host_fn(module, &cls.setup, || voidt.fn_type(&[], false));
            builder
                .build_call(
                    setup,
                    &[f.as_global_value().as_pointer_value().into()],
                    "ext.setup",
                )
                .unwrap();
        }
    }

    let new_floats = host(
        "pdlang_ext_new_floats",
        i32t.fn_type(
            &[ptr.into(), i32t.into(), ptr.into(), ptr.into(), ptr.into()],
            false,
        ),
    );
    let dsp = host(
        "pdlang_ext_dsp",
        i32t.fn_type(&[i32t.into(), ptr.into(), i32t.into()], false),
    );
    for ((k, u), (cls, node)) in exts.iter().zip(&classes) {
        cls.check_creation(&node.args)?;
        cls.heap_ctor_bytes(&node.args)?;
        let mut floats: Vec<f64> = Vec::new();
        for a in &node.args {
            match a {
                Arg::Num(v) => floats.push(*v),
                Arg::Sym(s) => {
                    return Err(format!(
                    "`{}` (node {}): the symbol argument `{}` is not lowered for a C external yet",
                    cls.name, u.node, s
                ))
                }
            }
        }
        let str_ptr = |text: &str, what: &str| {
            builder
                .build_global_string_ptr(text, &format!("ext{}.{}", k, what))
                .unwrap()
                .as_pointer_value()
        };
        let args_ptr = if floats.is_empty() {
            ptr.const_null()
        } else {
            let arr = entry_alloca(
                builder,
                f64t.array_type(floats.len() as u32),
                &format!("ext{}.args", k),
            );
            for (i, v) in floats.iter().enumerate() {
                let slot = unsafe {
                    builder.build_in_bounds_gep(
                        f64t,
                        arr,
                        &[i32t.const_int(i as u64, false)],
                        "ext.arg",
                    )
                }
                .unwrap();
                builder.build_store(slot, f64t.const_float(*v)).unwrap();
            }
            arr
        };
        let call_args: [BasicMetadataValueEnum<'ctx>; 5] = [
            str_ptr(&cls.name, "class").into(),
            i32t.const_int(floats.len() as u64, false).into(),
            args_ptr.into(),
            str_ptr(&ExtClass::let_kinds(&cls.inlets), "in").into(),
            str_ptr(&ExtClass::let_kinds(&cls.outlets), "out").into(),
        ];
        builder
            .build_call(new_floats, &call_args, "ext.new")
            .unwrap();
    }
    for (k, u) in &exts {
        let n_vecs = u.class.n_in + u.class.n_out;
        let vecs = entry_alloca(
            builder,
            ptr.array_type(n_vecs as u32),
            &format!("ext{}.vecs", k),
        );
        let bufs = dl.unit_in[u.in_base..u.in_base + u.class.n_in]
            .iter()
            .chain(&dl.unit_out[u.out_base..u.out_base + u.class.n_out]);
        for (i, b) in bufs.enumerate() {
            let slot = unsafe {
                builder.build_in_bounds_gep(
                    ptr,
                    vecs,
                    &[i32t.const_int(i as u64, false)],
                    "ext.vec",
                )
            }
            .unwrap();
            builder.build_store(slot, *b).unwrap();
        }
        builder
            .build_call(
                dsp,
                &[
                    i32t.const_int(*k as u64, false).into(),
                    vecs.into(),
                    i32t.const_int(n_vecs as u64, false).into(),
                ],
                "ext.dsp",
            )
            .unwrap();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::UnitBody;
    use super::*;
    use pdlang_front::pdparse::{self, CompatMode};

    fn patch(mode: CompatMode) -> Patch {
        let mut p = pdparse::parse_patch(
            "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X obj 0 30 lrshift~ 1;\n#X obj 0 60 bob~;\n#X obj 0 90 dac~;\n",
        )
        .expect("parses");
        p.compat = mode;
        p
    }

    #[test]
    fn only_the_lowered_externals_are_units_and_only_in_the_pd_modes() {
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let p = patch(mode);
            let c = super::super::unit_class(&p, "lrshift~").expect("a unit");
            assert_eq!((c.n_in, c.n_out), (1, 1));
            assert!(matches!(c.body, UnitBody::External));
            assert!(super::super::unit_class(&p, "bob~").is_none());
            assert!(super::super::unit_class(&p, "avg~").is_none());
        }
        let hv = patch(CompatMode::Hvcc);
        assert!(super::super::unit_class(&hv, "lrshift~").is_none());
        assert!(super::super::unit_class(&hv, "fft~").is_some());
    }

    const CHAIN: &str = "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X obj 0 30 lrshift~ 16;\n#X obj 0 60 lrshift~ -5;\n#X obj 0 90 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n";

    fn module_text(src: &str, mode: CompatMode) -> Result<String, String> {
        let ctx = Context::create();
        let mut p = pdparse::parse_patch(src).expect("parses");
        p.compat = mode;
        crate::lower::build_ctx_module_from_graph_opts(
            &ctx,
            "t",
            &p,
            None,
            crate::lower::DEFAULT_MAX_SR,
        )
        .map(|m| m.print_to_string().to_string())
    }

    /// The text of the function `name` in a printed module.
    fn function<'a>(ir: &'a str, name: &str) -> &'a str {
        let at = ir
            .find(&format!("define void @{}(", name))
            .unwrap_or_else(|| panic!("no {} in the module", name));
        let rest = &ir[at..];
        &rest[..rest.find("\n}\n").expect("function end")]
    }

    #[test]
    fn init_makes_the_instances_in_order_and_process_performs_each_once() {
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let ir = module_text(CHAIN, mode).expect("lowers");
            let init = function(&ir, "pdlang_init_blocks");
            let at = |s: &str| {
                init.find(s)
                    .unwrap_or_else(|| panic!("`{}` not in pdlang_init_blocks", s))
            };
            // reset, one setup (both boxes are one class), both instances created, then both `dsp`
            assert_eq!(init.matches("@pdlang_ext_setup(").count(), 1);
            assert_eq!(init.matches("@pdlang_ext_new_floats(").count(), 2);
            assert_eq!(init.matches("@pdlang_ext_dsp(").count(), 2);
            let new0 = at("@pdlang_ext_new_floats(");
            assert!(at("@pdlang_ext_start(") < at("@pdlang_ext_setup("));
            assert!(at("@pdlang_ext_setup(") < new0);
            assert!(init.rfind("@pdlang_ext_new_floats(").unwrap() < at("@pdlang_ext_dsp("));
            assert!(init.contains("%ext0.vecs") && init.contains("%ext1.vecs"));
            let process = function(&ir, "pdlang_process");
            let performs: Vec<&str> = process
                .lines()
                .filter(|l| l.contains("@pdlang_ext_perform("))
                .collect();
            assert_eq!(performs.len(), 2, "{:?}", performs);
            assert!(performs[0].contains("i32 0") && performs[1].contains("i32 1"));
        }
    }

    #[test]
    fn a_patch_without_an_external_names_no_shim_entry() {
        let src = "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X obj 0 30 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n";
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            assert!(!module_text(src, mode)
                .expect("lowers")
                .contains("pdlang_ext_"));
        }
    }

    #[test]
    fn a_creation_argument_pd_would_not_accept_is_refused() {
        let src = CHAIN.replace("lrshift~ 16", "lrshift~ foo");
        let e = module_text(&src, CompatMode::Libpd).expect_err("refused");
        assert!(
            e.contains("bad arguments for object `lrshift~ foo`"),
            "{}",
            e
        );
    }

    #[test]
    fn every_lowered_external_has_only_signal_lets_and_no_run_time_machinery() {
        for name in LOWERED {
            let c = ext_class(name).expect("has a descriptor");
            assert!(!c.inlets.is_empty() && !c.outlets.is_empty(), "{}", name);
            assert_eq!(ExtClass::signal_lets(&c.inlets), c.inlets.len(), "{}", name);
            assert_eq!(
                ExtClass::signal_lets(&c.outlets),
                c.outlets.len(),
                "{}",
                name
            );
            assert_eq!((c.clocks, c.emits_from_perform), (0, false), "{}", name);
        }
    }
}
