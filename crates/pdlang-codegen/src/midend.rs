//! The LLVM IR mid-end (cycle 113, backlog B114): one new-pass-manager pipeline, run in-process
//! on a module just before it is emitted (object, assembly, bitcode or textual IR) for any target.
//!
//! Levels follow clang: `0` runs nothing, `1`..`3` run LLVM's `default<O1>`..`default<O3>`, with loop
//! vectorisation at `2` and `3` only, as clang sets it. Unlike clang, no level runs the SLP vectoriser
//! (cycle 142, B126): in a per-sample body with feedback it packs unrelated scalars into vector lanes
//! that wait on their slowest lane across samples (FascinationMachineIV in pdlang mode, x86-64: 60.55
//! vs 57.86 ns/sample, 35ea9b65:harness/evidence/fmivprof/ and noslp-cycle142/); Faust's LLVM backend leaves it
//! off too. No fast-math flag is added (charter C4): without one LLVM keeps every float result
//! IEEE-exact, so the output does not move.
//!
//! The pipelines are LLVM 23.1.4's `default<On>` written out (`opt -print-pipeline-passes`, the same
//! text for x86-64, wasm32 and thumbv7em) with `slp-vectorizer` removed from `O2` / `O3` (by hand
//! after a regeneration; the test below fails if it comes back) and two changes to every
//! `simplifycfg`, both measured on the run-time control queue's scan loop (`pdlang_q_run`,
//! harness/testdata/midend-cycle113/):
//! `keep-loops` (LLVM's late `no-keep-loops` merged the scan's outer loop header into its inner one:
//! FascinationMachineI 64 -> 95 ns/sample) and `no-speculate-blocks` (it turned the scan's rarely
//! taken "earliest event so far" branch into selects, a loop-carried compare + cmov chain:
//! FascinationMachineIII in libpd mode 106 -> 212 ns/sample). Regenerate them with
//! `gen_pipelines.sh` + `splice_pipelines.py` there when LLVM changes.
//!
//! The `TargetMachine` passed in must be the one the module is then emitted with, so the pipeline
//! sees the target's data layout and cost model (the module is stamped for it first).

use inkwell::attributes::{Attribute, AttributeLoc};
use inkwell::module::Module;
use inkwell::passes::PassBuilderOptions;
use inkwell::targets::TargetMachine;

/// The optimisation level the `render-emit-*` commands use, and the driver's level without `-O`.
pub const DEFAULT_LEVEL: u8 = 2;

// BEGIN GENERATED PIPELINES (harness/testdata/midend-cycle113/gen_pipelines.sh)
const PIPELINE_O1: &str = "memprof-remove-attributes,annotation2metadata,forceattrs,inferattrs,coro-early,function<eager-inv>(ee-instrument<>,lower-expect,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;no-switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,sroa<modify-cfg>,early-cse<>),openmp-opt,ipsccp,called-value-propagation,globalopt,function<eager-inv>(mem2reg,instcombine<max-iterations=1;no-verify-fixpoint>,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>),always-inline,require<globals-aa>,function(invalidate<aa>),require<profile-summary>,cgscc(devirt<4>(inline,function-attrs<skip-non-recursive-function-attrs>,function<eager-inv;no-rerun>(sroa<modify-cfg>,early-cse<memssa>,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,instcombine<max-iterations=1;no-verify-fixpoint>,libcalls-shrinkwrap,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,reassociate,loop-mssa(loop-instsimplify,loop-simplifycfg,licm<no-allowspeculation>,loop-rotate<header-duplication;no-prepare-for-lto;no-check-exit-count>,licm<allowspeculation>,simple-loop-unswitch<no-nontrivial;trivial>),simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,instcombine<max-iterations=1;no-verify-fixpoint>,loop(loop-idiom,indvars,loop-deletion,loop-unroll-full),sroa<modify-cfg>,memcpyopt,sccp,bdce,instcombine<max-iterations=1;no-verify-fixpoint>,coro-elide,adce,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,instcombine<max-iterations=1;no-verify-fixpoint>),function-attrs,function(require<should-not-run-function-passes>),coro-split,coro-annotation-elide)),deadargelim,coro-cleanup,globalopt,globaldce,elim-avail-extern,rpo-function-attrs,recompute-globalsaa,function<eager-inv>(drop-unnecessary-assumes,float2int,lower-constant-intrinsics,loop(loop-rotate<header-duplication;no-prepare-for-lto;check-exit-count>,loop-deletion,loop-interchange),loop-distribute,inject-tli-mappings,loop-vectorize<no-interleave-forced-only;vectorize-forced-only;>,drop-unnecessary-assumes,infer-alignment,loop-load-elim,instcombine<max-iterations=1;no-verify-fixpoint>,simplifycfg<bonus-inst-threshold=1;forward-switch-cond;switch-range-to-icmp;switch-to-arithmetic;switch-to-lookup;keep-loops;hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,vector-combine,instcombine<max-iterations=1;no-verify-fixpoint>,loop-unroll<O1>,transform-warning,sroa<preserve-cfg;aggregate-to-vector>,infer-alignment,instcombine<max-iterations=1;no-verify-fixpoint>,loop-mssa(licm<allowspeculation>),alignment-from-assumptions,loop-sink,instsimplify,div-rem-pairs,mergeicmps,expand-memcmp,tailcallelim,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;speculate-unpredictables>),alloc-token,globaldce,constmerge,cg-profile,rel-lookup-table-converter,lower-comment-string,function(annotation-remarks)";
const PIPELINE_O2: &str = "memprof-remove-attributes,annotation2metadata,forceattrs,inferattrs,coro-early,function<eager-inv>(ee-instrument<>,lower-expect,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;no-switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,sroa<modify-cfg>,early-cse<>),openmp-opt,ipsccp,called-value-propagation,globalopt,function<eager-inv>(mem2reg,instcombine<max-iterations=1;no-verify-fixpoint>,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>),always-inline,require<globals-aa>,function(invalidate<aa>),require<profile-summary>,cgscc(devirt<4>(inline,function-attrs<skip-non-recursive-function-attrs>,openmp-opt-cgscc,function<eager-inv;no-rerun>(sroa<modify-cfg>,early-cse<memssa>,speculative-execution<only-if-divergent-target>,jump-threading,correlated-propagation,jump-table-to-switch,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,instcombine<max-iterations=1;no-verify-fixpoint>,aggressive-instcombine,libcalls-shrinkwrap,tailcallelim,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,reassociate,constraint-elimination,loop-mssa(loop-instsimplify,loop-simplifycfg,licm<no-allowspeculation>,loop-rotate<header-duplication;no-prepare-for-lto;no-check-exit-count>,licm<allowspeculation>,simple-loop-unswitch<no-nontrivial;trivial>),simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,instcombine<max-iterations=1;no-verify-fixpoint>,loop(loop-idiom,indvars,extra-simple-loop-unswitch-passes,loop-deletion,loop-unroll-full),sroa<modify-cfg>,vector-combine,mldst-motion<no-split-footer-bb>,gvn<>,sccp,bdce,instcombine<max-iterations=1;no-verify-fixpoint>,dfa-jump-threading,jump-threading,correlated-propagation,adce,memcpyopt,dse,move-auto-init,loop-mssa(licm<allowspeculation>),coro-elide,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;switch-to-arithmetic;no-switch-to-lookup;keep-loops;hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,instcombine<max-iterations=1;no-verify-fixpoint>),function-attrs,function(require<should-not-run-function-passes>),coro-split,coro-annotation-elide)),deadargelim,coro-cleanup,globalopt,globaldce,elim-avail-extern,rpo-function-attrs,recompute-globalsaa,function<eager-inv>(drop-unnecessary-assumes,float2int,lower-constant-intrinsics,loop(loop-rotate<header-duplication;no-prepare-for-lto;check-exit-count>,loop-deletion,loop-interchange),loop-distribute,inject-tli-mappings,loop-vectorize<no-interleave-forced-only;no-vectorize-forced-only;>,drop-unnecessary-assumes,infer-alignment,loop-load-elim,instcombine<max-iterations=1;no-verify-fixpoint>,simplifycfg<bonus-inst-threshold=1;forward-switch-cond;switch-range-to-icmp;switch-to-arithmetic;switch-to-lookup;keep-loops;hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,vector-combine,instcombine<max-iterations=1;no-verify-fixpoint>,loop-unroll<O2>,transform-warning,sroa<preserve-cfg;aggregate-to-vector>,infer-alignment,instcombine<max-iterations=1;no-verify-fixpoint>,loop-mssa(licm<allowspeculation>),alignment-from-assumptions,loop-sink,instsimplify,div-rem-pairs,mergeicmps,expand-memcmp,tailcallelim,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;speculate-unpredictables>),alloc-token,globaldce,constmerge,cg-profile,rel-lookup-table-converter,lower-comment-string,function(annotation-remarks)";
const PIPELINE_O3: &str = "memprof-remove-attributes,annotation2metadata,forceattrs,inferattrs,coro-early,function<eager-inv>(ee-instrument<>,lower-expect,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;no-switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,sroa<modify-cfg>,early-cse<>,callsite-splitting),openmp-opt,ipsccp,called-value-propagation,globalopt,function<eager-inv>(mem2reg,instcombine<max-iterations=1;no-verify-fixpoint>,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>),always-inline,require<globals-aa>,function(invalidate<aa>),require<profile-summary>,cgscc(devirt<4>(inline,function-attrs<skip-non-recursive-function-attrs>,argpromotion,openmp-opt-cgscc,function<eager-inv;no-rerun>(sroa<modify-cfg>,early-cse<memssa>,speculative-execution<only-if-divergent-target>,jump-threading,correlated-propagation,jump-table-to-switch,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,instcombine<max-iterations=1;no-verify-fixpoint>,aggressive-instcombine,libcalls-shrinkwrap,tailcallelim,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,reassociate,constraint-elimination,loop-mssa(loop-instsimplify,loop-simplifycfg,licm<no-allowspeculation>,loop-rotate<header-duplication;no-prepare-for-lto;no-check-exit-count>,licm<allowspeculation>,simple-loop-unswitch<nontrivial;trivial>),simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,instcombine<max-iterations=1;no-verify-fixpoint>,loop(loop-idiom,indvars,extra-simple-loop-unswitch-passes,loop-deletion,loop-unroll-full),sroa<modify-cfg>,vector-combine,mldst-motion<no-split-footer-bb>,gvn<>,sccp,bdce,instcombine<max-iterations=1;no-verify-fixpoint>,dfa-jump-threading,jump-threading,correlated-propagation,adce,memcpyopt,dse,move-auto-init,loop-mssa(licm<allowspeculation>),coro-elide,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;switch-to-arithmetic;no-switch-to-lookup;keep-loops;hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,instcombine<max-iterations=1;no-verify-fixpoint>),function-attrs,function(require<should-not-run-function-passes>),coro-split,coro-annotation-elide)),deadargelim,coro-cleanup,globalopt,globaldce,elim-avail-extern,rpo-function-attrs,recompute-globalsaa,function<eager-inv>(drop-unnecessary-assumes,float2int,lower-constant-intrinsics,chr,loop(loop-rotate<header-duplication;no-prepare-for-lto;check-exit-count>,loop-deletion,loop-interchange),loop-distribute,inject-tli-mappings,loop-vectorize<no-interleave-forced-only;no-vectorize-forced-only;>,drop-unnecessary-assumes,infer-alignment,loop-load-elim,instcombine<max-iterations=1;no-verify-fixpoint>,simplifycfg<bonus-inst-threshold=1;forward-switch-cond;switch-range-to-icmp;switch-to-arithmetic;switch-to-lookup;keep-loops;hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,vector-combine,instcombine<max-iterations=1;no-verify-fixpoint>,loop-unroll<O3>,transform-warning,sroa<preserve-cfg;aggregate-to-vector>,infer-alignment,instcombine<max-iterations=1;no-verify-fixpoint>,loop-mssa(licm<allowspeculation>),alignment-from-assumptions,loop-sink,instsimplify,div-rem-pairs,mergeicmps,expand-memcmp,tailcallelim,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;speculate-unpredictables>),alloc-token,globaldce,constmerge,cg-profile,rel-lookup-table-converter,lower-comment-string,function(annotation-remarks)";
// END GENERATED PIPELINES

/// The new-pass-manager pipeline text for `level` (above 3 means 3), or `None` for `0` (no pipeline).
pub(crate) fn pipeline(level: u8) -> Option<&'static str> {
    match level {
        0 => None,
        1 => Some(PIPELINE_O1),
        2 => Some(PIPELINE_O2),
        _ => Some(PIPELINE_O3),
    }
}

/// Mark every function `module` defines or declares `nounwind`, keeping the attribute where a
/// function already has it; returns how many functions were marked. pdlang's code never unwinds
/// (no exceptions, no `invoke`), and its imports are C functions. Without the attribute LLVM must
/// assume a function may throw: on thumbv7em its ARM EHABI unwind entry then names a personality
/// routine (`__aeabi_unwind_cpp_pr0` / `pr1`), an undefined symbol that pulls libgcc's unwinder
/// and `abort` into a bare-metal link; with it the entry is `EXIDX_CANTUNWIND`. The wasm32 object
/// does not change. Nothing but the function attributes changes.
pub fn mark_nounwind(module: &Module) -> usize {
    let kind = Attribute::get_named_enum_kind_id("nounwind");
    let attr = module.get_context().create_enum_attribute(kind, 0);
    let mut marked = 0;
    for f in module.get_functions() {
        if f.get_enum_attribute(AttributeLoc::Function, kind).is_none() {
            f.add_attribute(AttributeLoc::Function, attr);
            marked += 1;
        }
    }
    marked
}

/// Run the mid-end on `module` for `tm` at `level`. Every output of every target (object,
/// assembly, bitcode, textual IR) passes here just before its code generator, so the one
/// module-level step they share runs first, at every level: for a device target (any triple but
/// the host's: wasm32, thumbv7em), [`mark_nounwind`], so what `-S -emit-llvm` prints is what the
/// object is built from. A host object keeps LLVM's default, its `.eh_frame` entries: a C++ host
/// may throw from a hook the object calls (`pdlang_host_print`, ...) through it. Then `0` runs no
/// pipeline and the other levels the same pipeline on every target ([`pipeline`]).
///
/// Cycle 122 (B115 part 2a): the 32-bit Arm search re-roll of cycle 116 (`reroll_searches`, which
/// turned the run-time queue's straight-line first-free node searches into a loop) is gone: since
/// cycle 121 (hvcc mode) and 122 (libpd / pdlang mode) every mode takes a node from a free list, so no
/// search of 16 or more nodes (its threshold) is left to re-roll; the 8-slot per-delay searches it
/// skipped stay straight-line.
pub fn run(module: &Module, tm: &TargetMachine, level: u8) -> Result<(), String> {
    if tm.get_triple() != TargetMachine::get_default_triple() {
        mark_nounwind(module);
    }
    let Some(passes) = pipeline(level) else {
        return Ok(());
    };
    module
        .run_passes(passes, tm, PassBuilderOptions::create())
        .map_err(|e| format!("could not run the optimisation pipeline: {}", e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{init_all_targets, lower};
    use inkwell::context::Context;
    use inkwell::targets::{CodeModel, RelocMode, Target, TargetTriple};
    use inkwell::OptimizationLevel;
    use pdlang_front::pdparse;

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

    /// The thumbv7em TargetMachine of `-mcpu=cortex-m7`.
    fn m7_tm() -> TargetMachine {
        let (cpu, features) = crate::arm_cpu_features(Some("cortex-m7")).unwrap();
        tm_for(crate::ARM_TRIPLE, cpu, features)
    }

    /// test-osc.pd (osc~ 440 / osc~ 880 -> dac~): the module `render-emit-mul` emits.
    fn osc_module<'c>(ctx: &'c Context) -> Module<'c> {
        let patch = pdparse::parse_patch_hvcc(lower::TEST_OSC_PD).unwrap();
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

    /// -O0 has no pipeline; O1 has no vectoriser, O2 / O3 loop vectorisation (clang's levels); no
    /// level has the SLP vectoriser (B126); every simplifycfg keeps loops and does not speculate
    /// blocks (the module doc).
    #[test]
    fn pipeline_text_follows_clang_levels() {
        assert_eq!(pipeline(0), None);
        let p: Vec<&str> = (1..=3).map(|n| pipeline(n).unwrap()).collect();
        assert_eq!(pipeline(4), Some(p[2]));
        assert!(p[0].contains("loop-vectorize<no-interleave-forced-only;vectorize-forced-only;>"));
        for t in &p[1..] {
            assert!(
                t.contains("loop-vectorize<no-interleave-forced-only;no-vectorize-forced-only;>")
            );
        }
        for t in &p {
            assert!(!t.contains("slp-vectorizer"), "B126: no level runs SLP");
            assert!(t.contains("simplifycfg<"));
            assert!(!t.contains("no-keep-loops"));
            assert!(!t.contains(";speculate-blocks;"));
        }
    }

    /// Every level's pipeline text parses and runs on every target.
    #[test]
    fn every_level_runs_on_every_target() {
        let ctx = Context::create();
        for tm in [
            host_tm(),
            tm_for("wasm32-unknown-unknown", "generic", ""),
            tm_for(crate::ARM_TRIPLE, crate::ARM_CPU, crate::ARM_FEATURES),
            m7_tm(),
        ] {
            for n in 1..=3 {
                let m = osc_module(&ctx);
                m.set_triple(&tm.get_triple());
                m.set_data_layout(&tm.get_target_data().get_data_layout());
                run(&m, &tm, n).unwrap();
                assert!(m.verify().is_ok());
            }
        }
    }
    /// -O0 runs no pass: for the host the IR is the IR master emits; for wasm32 and thumbv7em it is
    /// the lowering's with only `nounwind` added to the one function that lacked it (the
    /// intrinsics have it already).
    #[test]
    fn o0_leaves_ir_unchanged_but_nounwind_on_a_device() {
        let ctx = Context::create();
        let m = osc_module(&ctx);
        let before = m.print_to_string().to_string();
        run(&m, &host_tm(), 0).unwrap();
        assert_eq!(m.print_to_string().to_string(), before);
        let want = before
            .replace(
                "define void @pdlang_render(ptr %0, double %1, i32 %2, i32 %3) {",
                "; Function Attrs: nounwind\ndefine void @pdlang_render(ptr %0, double %1, i32 %2, i32 %3) #1 {",
            )
            .replace(
                "speculatable willreturn memory(none) }\n",
                "speculatable willreturn memory(none) }\nattributes #1 = { nounwind }\n",
            );
        assert_ne!(want, before, "the expected edit applies");
        for tm in [
            tm_for("wasm32-unknown-unknown", "generic", ""),
            tm_for(crate::ARM_TRIPLE, crate::ARM_CPU, crate::ARM_FEATURES),
            m7_tm(),
        ] {
            let m = osc_module(&ctx);
            run(&m, &tm, 0).unwrap();
            assert_eq!(
                m.print_to_string().to_string(),
                want,
                "{:?}",
                tm.get_triple()
            );
            assert_eq!(mark_nounwind(&m), 0, "every function is nounwind");
        }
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
            m7_tm(),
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
