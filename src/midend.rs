//! The LLVM IR mid-end (cycle 113, backlog B114): one new-pass-manager pipeline, run in-process
//! on a module just before it is emitted (object, assembly, bitcode or textual IR) for any target.
//!
//! Levels follow clang: `0` runs nothing, `1`..`3` run `default<O1>`..`default<O3>`. Loop and SLP
//! vectorisation are on at `2` and `3` and off at `1`, as clang sets them. No fast-math flag is added
//! (charter C4): without one LLVM keeps every float result IEEE-exact, so the output does not move.
//! The `TargetMachine` passed in must be the one the module is then emitted with, so the pipeline sees
//! the target's data layout and cost model (the module is stamped for it first).

use inkwell::module::Module;
use inkwell::passes::PassBuilderOptions;
use inkwell::targets::TargetMachine;

/// The optimisation level the `render-emit-*` commands use, and the driver's level without `-O`.
pub const DEFAULT_LEVEL: u8 = 2;

/// The new-pass-manager pipeline text for `level`, or `None` for `0` (no pipeline).
pub fn pipeline(level: u8) -> Option<String> {
    match level {
        0 => None,
        n => Some(format!("default<O{}>", n.min(3))),
    }
}

/// Run the mid-end on `module` for `tm` at `level` (`0` leaves the module untouched).
pub fn run(module: &Module, tm: &TargetMachine, level: u8) -> Result<(), String> {
    let Some(passes) = pipeline(level) else {
        return Ok(());
    };
    let opts = PassBuilderOptions::create();
    let vectorise = level >= 2;
    opts.set_loop_vectorization(vectorise);
    opts.set_loop_slp_vectorization(vectorise);
    opts.set_loop_interleaving(vectorise);
    opts.set_loop_unrolling(true);
    module
        .run_passes(&passes, tm, opts)
        .map_err(|e| format!("could not run the optimisation pipeline: {}", e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{init_all_targets, pdparse, slice0};
    use inkwell::context::Context;
    use inkwell::targets::{CodeModel, RelocMode, Target, TargetTriple};
    use inkwell::OptimizationLevel;

    fn host_tm() -> TargetMachine {
        init_all_targets();
        let triple = TargetMachine::get_default_triple();
        Target::from_triple(&triple)
            .unwrap()
            .create_target_machine(
                &triple,
                &TargetMachine::get_host_cpu_name().to_string(),
                &TargetMachine::get_host_cpu_features().to_string(),
                OptimizationLevel::Aggressive,
                RelocMode::PIC,
                CodeModel::Default,
            )
            .unwrap()
    }

    fn tm_for(triple: &str, cpu: &str, features: &str) -> TargetMachine {
        init_all_targets();
        let t = TargetMachine::normalize_triple(&TargetTriple::create(triple));
        Target::from_triple(&t)
            .unwrap()
            .create_target_machine(
                &t,
                cpu,
                features,
                OptimizationLevel::Default,
                RelocMode::Static,
                CodeModel::Default,
            )
            .unwrap()
    }

    /// test-osc.pd (osc~ 440 / osc~ 880 -> dac~): the module `render-emit-mul` emits.
    fn osc_module<'c>(ctx: &'c Context) -> Module<'c> {
        let patch = pdparse::parse_patch_hvcc(slice0::TEST_OSC_PD).unwrap();
        crate::build_module_from_graph(ctx, "m", &patch).unwrap()
    }

    fn allocas_in(module: &Module, name: &str) -> usize {
        let f = module.get_function(name).expect("function defined");
        f.get_basic_blocks()
            .iter()
            .flat_map(|b| b.get_instructions())
            .filter(|i| i.get_opcode() == inkwell::values::InstructionOpcode::Alloca)
            .count()
    }

    #[test]
    fn pipeline_text_follows_clang_levels() {
        assert_eq!(pipeline(0), None);
        assert_eq!(pipeline(1).as_deref(), Some("default<O1>"));
        assert_eq!(pipeline(2).as_deref(), Some("default<O2>"));
        assert_eq!(pipeline(3).as_deref(), Some("default<O3>"));
    }

    /// -O0 runs no pass: the IR is the IR master emits.
    #[test]
    fn o0_leaves_ir_unchanged() {
        let ctx = Context::create();
        let m = osc_module(&ctx);
        let before = m.print_to_string().to_string();
        run(&m, &host_tm(), 0).unwrap();
        assert_eq!(m.print_to_string().to_string(), before);
    }

    /// -O2 promotes every alloca of the render loop (mem2reg / SROA), on all three targets, keeps the
    /// module valid, keeps the entry point and adds no fast-math flag (C4).
    #[test]
    fn o2_removes_allocas_from_the_render_loop() {
        let ctx = Context::create();
        let raw = osc_module(&ctx);
        assert!(
            allocas_in(&raw, "pdlang_render") > 0,
            "the unoptimised render loop has allocas (else this test proves nothing)"
        );
        let tms = [
            host_tm(),
            tm_for("wasm32-unknown-unknown", "generic", ""),
            tm_for(crate::ARM_TRIPLE, crate::ARM_CPU, crate::ARM_FEATURES),
        ];
        for tm in &tms {
            let m = osc_module(&ctx);
            m.set_triple(&tm.get_triple());
            m.set_data_layout(&tm.get_target_data().get_data_layout());
            run(&m, tm, 2).unwrap();
            assert!(m.verify().is_ok());
            assert_eq!(allocas_in(&m, "pdlang_render"), 0, "{:?}", tm.get_triple());
            let ir = m.print_to_string().to_string();
            for flag in [
                " fast ",
                " reassoc ",
                " contract ",
                " afn ",
                " nnan ",
                " ninf ",
            ] {
                assert!(!ir.contains(flag), "C4: `{}` after -O2", flag);
            }
        }
    }
}
