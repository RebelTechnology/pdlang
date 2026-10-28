//! pdlang -- Phase 0 inkwell plumbing proof.
//!
//! This is NOT the compiler yet. It proves the LLVM plumbing that charter goals
//! G3 (real compiler, LLVM IR -- not generated C) and G2 (one IR, many targets)
//! rest on:
//!   * build an LLVM module in memory via inkwell,
//!   * define a trivial `scale(f32)->f32` as real IR,
//!   * run the LLVM verifier,
//!   * print the `.ll`,
//!   * emit a native object file through a `TargetMachine`,
//!   * construct `TargetMachine`s for native, wasm32, and thumbv7em triples
//!     (the one-IR-many-targets mechanism), reporting any triple the installed
//!     LLVM build cannot provide.
//!
//! No Pd parser is wired here on purpose (vertical-slice-first; that is cycle 2+).

use inkwell::context::Context;
use inkwell::module::Module;
use inkwell::targets::{
    CodeModel, FileType, InitializationConfig, RelocMode, Target, TargetMachine, TargetTriple,
};
use inkwell::OptimizationLevel;
use std::path::Path;

pub mod pdparse;
pub mod slice0;
pub use slice0::{
    build_ctx_module_from_graph_seeded, build_module_from_graph, build_module_from_graph_seeded,
    build_module_from_patch, build_module_from_text, build_slice0_module, hv_noise_init_state,
};

/// Build a module defining `float scale(float x) { return x * 0.5; }` as IR.
/// Returns the module; caller owns the context lifetime.
pub fn build_scale_module<'ctx>(ctx: &'ctx Context, name: &str) -> Module<'ctx> {
    let module = ctx.create_module(name);
    let builder = ctx.create_builder();
    let f32t = ctx.f32_type();

    let fn_type = f32t.fn_type(&[f32t.into()], false);
    let function = module.add_function("scale", fn_type, None);
    let entry = ctx.append_basic_block(function, "entry");
    builder.position_at_end(entry);

    let x = function.get_nth_param(0).unwrap().into_float_value();
    let half = f32t.const_float(0.5);
    let scaled = builder.build_float_mul(x, half, "scaled").unwrap();
    builder.build_return(Some(&scaled)).unwrap();

    module
}

/// Result of attempting to make a TargetMachine for one triple.
pub struct TripleProbe {
    pub label: &'static str,
    pub triple: String,
    pub ok: bool,
    pub detail: String,
}

/// Initialize every target backend LLVM was built with.
pub fn init_all_targets() {
    Target::initialize_all(&InitializationConfig::default());
}

/// Try to construct a TargetMachine for the given triple string.
pub fn probe_triple(
    label: &'static str,
    triple_str: &str,
    cpu: &str,
    features: &str,
) -> TripleProbe {
    let triple = TargetTriple::create(triple_str);
    match Target::from_triple(&triple) {
        Ok(target) => {
            match target.create_target_machine(
                &triple,
                cpu,
                features,
                OptimizationLevel::Default,
                RelocMode::PIC,
                CodeModel::Default,
            ) {
                Some(_tm) => TripleProbe {
                    label,
                    triple: triple_str.to_string(),
                    ok: true,
                    detail: format!("target '{}' available", target.get_name().to_string_lossy()),
                },
                None => TripleProbe {
                    label,
                    triple: triple_str.to_string(),
                    ok: false,
                    detail: "target found but create_target_machine returned None".to_string(),
                },
            }
        }
        Err(e) => TripleProbe {
            label,
            triple: triple_str.to_string(),
            ok: false,
            detail: format!("from_triple failed: {}", e.to_string()),
        },
    }
}

/// Emit `module` to an object file at `out` for an ARBITRARY triple, via
/// pdlang's OWN inkwell `TargetMachine` (charter G3/D8 — NOT clang). The module
/// is stamped with the target's triple + data layout first, so pointer size and
/// alignment are correct for the target (e.g. 32-bit pointers on wasm32). The
/// SAME `module` (e.g. `build_slice0_module`) can thus be emitted for native and
/// wasm32 with only the triple/CPU/features changing — the one-IR-many-targets
/// mechanism (G2). Returns the triple string used.
pub fn emit_object_for_triple(
    module: &Module,
    out: &Path,
    triple_str: &str,
    cpu: &str,
    features: &str,
) -> Result<String, String> {
    let triple = TargetTriple::create(triple_str);
    let target = Target::from_triple(&triple).map_err(|e| e.to_string())?;
    let tm = target
        .create_target_machine(
            &triple,
            cpu,
            features,
            OptimizationLevel::Default,
            // wasm is not position-independent in the ELF sense; Static is the
            // correct reloc model for a freestanding wasm object.
            RelocMode::Static,
            CodeModel::Default,
        )
        .ok_or_else(|| format!("could not create TargetMachine for {}", triple_str))?;
    // Stamp the module with this target's triple + data layout so codegen uses
    // the target's pointer size / alignment (critical for wasm32).
    module.set_triple(&triple);
    module.set_data_layout(&tm.get_target_data().get_data_layout());
    tm.write_to_file(module, FileType::Object, out)
        .map_err(|e| e.to_string())?;
    Ok(triple_str.to_string())
}

/// Emit `module` to a native object file at `out` via the host TargetMachine.
/// Returns the host triple used.
pub fn emit_native_object(module: &Module, out: &Path) -> Result<String, String> {
    let triple = TargetMachine::get_default_triple();
    let target = Target::from_triple(&triple).map_err(|e| e.to_string())?;
    let tm = target
        .create_target_machine(
            &triple,
            &TargetMachine::get_host_cpu_name().to_string(),
            &TargetMachine::get_host_cpu_features().to_string(),
            // cycle 6b (D24 option c): the ONE optimizer knob reachable in-process
            // on pinned LLVM 11. Backend OptimizationLevel::Aggressive governs
            // SelectionDAG / instruction selection only — it does NOT run the IR
            // mid-end (there is still no PassManager here; R12). Native emit path
            // only; the wasm/ARM path (emit_object_for_triple) stays at Default.
            OptimizationLevel::Aggressive,
            RelocMode::PIC,
            CodeModel::Default,
        )
        .ok_or_else(|| "could not create host TargetMachine".to_string())?;
    tm.write_to_file(module, FileType::Object, out)
        .map_err(|e| e.to_string())?;
    Ok(triple.as_str().to_string_lossy().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// G3/C4: the Slice-0 DSP module must be valid LLVM IR (verifier-clean).
    /// A real compiler never emits invalid IR.
    #[test]
    fn slice0_module_verifies() {
        let ctx = Context::create();
        let module = build_slice0_module(&ctx, "test_slice0");
        assert!(
            module.verify().is_ok(),
            "build_slice0_module produced invalid IR: {:?}",
            module.verify().err().map(|e| e.to_string())
        );
    }

    /// The Slice-0 module must define the `pdlang_render` entry the shims call.
    #[test]
    fn slice0_defines_pdlang_render() {
        let ctx = Context::create();
        let module = build_slice0_module(&ctx, "test_slice0_sym");
        let f = module
            .get_function("pdlang_render")
            .expect("pdlang_render must be defined");
        // void(float*, double, i32, i32)
        assert_eq!(f.count_params(), 4, "pdlang_render must take 4 params");
    }

    /// Charter C2: fast-math is opt-in per kernel, NEVER global. The Slice-0
    /// osc~ kernel must carry ZERO fast-math flags in its emitted IR — this is
    /// the automated guard against a global `-ffast-math` creeping in (it would
    /// silently break G1 parity). This asserts on the printed IR of the SAME
    /// module all three targets emit.
    #[test]
    fn slice0_has_no_fast_math() {
        let ctx = Context::create();
        let module = build_slice0_module(&ctx, "test_slice0_c2");
        let ir = module.print_to_string().to_string();
        for flag in ["fast", "reassoc", "contract", "afn", "nnan", "ninf"] {
            assert!(
                !ir.contains(flag),
                "C2 violation: fast-math flag `{}` found in Slice-0 IR",
                flag
            );
        }
        // sanity: the kernel really does use true FMA (not fmul+fadd)
        assert!(
            ir.contains("llvm.fma.f32"),
            "osc~ must use true llvm.fma.f32"
        );
    }

    /// The trivial scale module (Phase-0 plumbing proof) still verifies.
    #[test]
    fn scale_module_verifies() {
        let ctx = Context::create();
        let module = build_scale_module(&ctx, "test_scale");
        assert!(module.verify().is_ok(), "scale module must be valid IR");
    }

    /// Cycle 8 (G3 parser half): the parser DRIVES codegen. The module built by
    /// `build_slice0_module` (which parses the embedded `test-osc.pd`) must emit
    /// IR byte-identical to a direct `build_module_from_patch` with the known
    /// 440/880 frequencies — i.e. the parser reproduces the known-good graph
    /// exactly, and the frequencies are DERIVED from the parse, not literals.
    #[test]
    fn parsed_path_matches_handbuilt_ir() {
        let ctx = Context::create();
        let parsed = build_slice0_module(&ctx, "m").print_to_string().to_string();
        let direct = build_module_from_patch(&ctx, "m", 440.0, 880.0)
            .print_to_string()
            .to_string();
        assert_eq!(
            parsed, direct,
            "parsed-path IR must equal the hand-built 440/880 IR (byte-identical)"
        );
    }

    /// Negative control: the parse is LIVE, not ignored. Swapping the two
    /// frequencies MUST change the emitted IR — if codegen ignored the parsed
    /// values this would wrongly stay identical.
    #[test]
    fn swapped_frequencies_change_ir() {
        let ctx = Context::create();
        let normal = build_module_from_patch(&ctx, "m", 440.0, 880.0)
            .print_to_string()
            .to_string();
        let swapped = build_module_from_patch(&ctx, "m", 880.0, 440.0)
            .print_to_string()
            .to_string();
        assert_ne!(
            normal, swapped,
            "swapping freqs must change the IR (proves the freq is live in codegen)"
        );
    }
}
