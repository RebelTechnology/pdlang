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
use inkwell::values::InstructionOpcode;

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
///
/// Before the pipeline (any level but `0`), [`split_tick_runs`], then for a thumbv7em object
/// [`no_runtime_unroll`].
pub fn run(module: &Module, tm: &TargetMachine, level: u8) -> Result<(), String> {
    run_with(module, tm, level, true)
}

/// [`run`], with [`no_runtime_unroll`] skipped when `unroll_hint` is false (the unit tests' reference).
fn run_with(
    module: &Module,
    tm: &TargetMachine,
    level: u8,
    unroll_hint: bool,
) -> Result<(), String> {
    if tm.get_triple() != TargetMachine::get_default_triple() {
        mark_nounwind(module);
    }
    let Some(passes) = pipeline(level) else {
        return Ok(());
    };
    split_tick_runs(module);
    if unroll_hint
        && tm
            .get_triple()
            .as_str()
            .to_string_lossy()
            .starts_with("thumb")
    {
        no_runtime_unroll(module);
    }
    module
        .run_passes(passes, tm, PassBuilderOptions::create())
        .map_err(|e| format!("could not run the optimisation pipeline: {}", e))
}

/// Mark the lowering's per-sample loops in `module` `llvm.loop.unroll.runtime.disable`; returns how many branches
/// it marked. On an M-class Arm core LLVM's cost model asks the loop unroller for runtime unrolling of a small loop
/// (Arm's `getUnrollingPreferences`: count 4, the remainder unrolled too), so a sample loop of the host's trip count
/// `n` is in the object 7 times, a 4-sample body and 3 straight-line remainder samples: hvcc's test-osc in hvcc mode
/// had a 1132-byte `pdlang_process`, 204 bytes without it, and more `.text` than hvcc's own build. A loop the cost
/// model leaves alone (a body with a libm call or over its size limit, every gated OWL patch's) does not change.
///
/// A sample loop is found by its header's name: the lowering's `i.check` (the plain `i < n` loop) or `i.body` (a
/// tick run's or block loop's body, and its `.part` copy, [`split_tick_runs`]), with LLVM's numeric suffix. Every
/// branch to such a block gets a loop id of its own; LLVM reads the id on a loop's latch only. A loop of a constant
/// trip count (a full tick run's 64 samples) is still unrolled: the hint stops only the runtime unroll. Nothing but
/// the branches' metadata changes, so the output does not move. [`run`] calls it for thumbv7em objects only.
pub fn no_runtime_unroll(module: &Module) -> usize {
    use inkwell::llvm_sys::{core, debuginfo};
    use inkwell::values::{AsValueRef, Operand};
    let header = |name: &str| {
        let base = name.strip_suffix(".part").unwrap_or(name);
        tick_run::numbered(base, "i.check") || tick_run::numbered(base, "i.body")
    };
    let ctx = module.get_context().raw();
    const KIND: &str = "llvm.loop";
    const HINT: &str = "llvm.loop.unroll.runtime.disable";
    // SAFETY: two metadata nodes of this module's context.
    let (kind, hint) = unsafe {
        let kind = core::LLVMGetMDKindIDInContext(ctx, KIND.as_ptr().cast(), KIND.len() as u32);
        let s = core::LLVMMDStringInContext2(ctx, HINT.as_ptr().cast(), HINT.len());
        (kind, core::LLVMMDNodeInContext2(ctx, [s].as_mut_ptr(), 1))
    };
    let mut n = 0;
    for f in module.get_functions() {
        for b in f.get_basic_block_iter() {
            let Some(t) = b.get_terminator() else {
                continue;
            };
            let into_loop = t.get_operands().flatten().any(|o| match o {
                Operand::Block(s) => header(&s.get_name().to_string_lossy()),
                _ => false,
            });
            if !into_loop {
                continue;
            }
            // SAFETY: a self-referential loop id `!L = distinct !{!L, !{!"..runtime.disable"}}`, made through a
            // temporary first operand (replaced, and freed, before the id is used), set on a live branch of this
            // module.
            unsafe {
                let tmp = debuginfo::LLVMTemporaryMDNode(ctx, std::ptr::null_mut(), 0);
                let id = core::LLVMMDNodeInContext2(ctx, [tmp, hint].as_mut_ptr(), 2);
                debuginfo::LLVMMetadataReplaceAllUsesWith(tmp, id);
                core::LLVMSetMetadata(t.as_value_ref(), kind, core::LLVMMetadataAsValue(ctx, id));
            }
            n += 1;
        }
    }
    n
}

/// A tick-run body larger than this (instructions, as the lowering emits them) is not split ([`split_tick_runs`]):
/// the optimiser's partial unroll leaves a body this large whole on a Cortex-M, so the full path saves little more
/// than the loop's own overhead, a small part of such a sample, and the copy doubles the body's code. Measured on the
/// loop census probes (`harness/loop_census.py --receives device`, M7 and M4): bodies of 20-102 instructions ran
/// 4-55% fewer instructions a sample, the 137 of a `vcf~` 1-2% more.
pub const TICK_RUN_SPLIT_MAX_INSTS: usize = 120;

/// The full-tick path of each tick run in `module`; returns how many runs it split. The pd modes' loop around a pd
/// filter with a tick-end step, an exact `osc~` or a `tabosc4~` (`lower::abi::emit_block_loop`) runs in runs that
/// never cross a tick: a run's samples loop to `umin(first + 64 - pos, n)`, the tick's end or the host call's, a
/// trip count the optimiser cannot know, so it neither unrolls the per-sample body nor folds its address
/// inductions (a Cortex-M7 `lop~` run took 13 instructions a sample, hvcc mode's plain `i < n` loop 7.75). A run
/// that starts at a tick start with a whole tick left in the call holds exactly 64 samples; on the OWL's 128-frame
/// blocks every run does. Here such a run loops over the body itself until its next sample is `first + 64`, a
/// constant trip count the optimiser unrolls (`lop~`: 8 samples an iteration, 6.88 instructions a sample), and every
/// other run (a call's part tick, a pdlang-mode run a host message cuts short) loops over a copy of the body
/// (`<block>.part`, `<value>.part`) to the run's own end, as before. Both compute the same samples in the same order
/// with the same instructions: the output does not move.
///
/// A run is the lowering's loop as it emits it, found by its names: a latch `br i1 %tr.more | %blk.more, label
/// %i.body.., label %<after>` in a function with a `tr.end` block (a tick run's end), the latch's compare `icmp ult
/// (add (load i32, ptr %<counter>), 1), <end>`, the end a value from before the run or a load of a slot the run
/// does not write (the block loop's `blk.jend`), and the body entered once, by an unconditional branch from the
/// run's header. A loop of another shape, or a body over [`TICK_RUN_SPLIT_MAX_INSTS`] instructions, is left as it
/// is. The lowering's own IR (`-O0`, the unit tests' modules) is never split.
pub fn split_tick_runs(module: &Module) -> usize {
    let ctx = module.get_context();
    let builder = ctx.create_builder();
    let mut n = 0;
    for f in module.get_functions() {
        if !f
            .get_basic_block_iter()
            .any(|b| tick_run::numbered(&b.get_name().to_string_lossy(), "tr.end"))
        {
            continue;
        }
        let latches: Vec<_> = f
            .get_basic_block_iter()
            .flat_map(|b| b.get_instructions())
            .filter(|i| {
                let nm = i.get_name().map(|s| s.to_string_lossy().into_owned());
                i.get_opcode() == InstructionOpcode::ICmp
                    && nm.is_some_and(|s| {
                        tick_run::numbered(&s, "tr.more") || tick_run::numbered(&s, "blk.more")
                    })
            })
            .collect();
        for more in latches {
            if tick_run::split(&ctx, &builder, f, more) {
                n += 1;
            }
        }
    }
    n
}

/// [`split_tick_runs`]'s parts.
mod tick_run {
    use super::TICK_RUN_SPLIT_MAX_INSTS;
    use inkwell::basic_block::BasicBlock;
    use inkwell::builder::Builder;
    use inkwell::context::ContextRef;
    use inkwell::llvm_sys::core;
    use inkwell::llvm_sys::prelude::{LLVMBasicBlockRef, LLVMValueRef};
    use inkwell::values::{
        AsValueRef, BasicValue, BasicValueEnum, FunctionValue, InstructionOpcode, InstructionValue,
        Operand, PhiValue,
    };
    use inkwell::IntPredicate;
    use std::collections::{HashMap, HashSet};

    /// `name` is `base` or `base` with LLVM's numeric suffix (`tr.more`, `tr.more12`).
    pub(super) fn numbered(name: &str, base: &str) -> bool {
        name.strip_prefix(base)
            .is_some_and(|r| r.chars().all(|c| c.is_ascii_digit()))
    }

    fn succs(bb: BasicBlock<'_>) -> Vec<BasicBlock<'_>> {
        let Some(t) = bb.get_terminator() else {
            return Vec::new();
        };
        t.get_operands()
            .flatten()
            .filter_map(|o| match o {
                Operand::Block(b) => Some(b),
                _ => None,
            })
            .collect()
    }

    /// The users of `v`.
    fn users(v: LLVMValueRef) -> Vec<LLVMValueRef> {
        let mut out = Vec::new();
        // SAFETY: walks the use list of a live value.
        unsafe {
            let mut u = core::LLVMGetFirstUse(v);
            while !u.is_null() {
                out.push(core::LLVMGetUser(u));
                u = core::LLVMGetNextUse(u);
            }
        }
        out
    }

    /// The block holding the instruction `u`, `None` for a user that is no instruction.
    fn parent(u: LLVMValueRef) -> Option<LLVMBasicBlockRef> {
        // SAFETY: `u` is a live value.
        unsafe {
            (!core::LLVMIsAInstruction(u).is_null()).then(|| core::LLVMGetInstructionParent(u))
        }
    }

    fn name_of(v: LLVMValueRef) -> String {
        let mut len = 0usize;
        // SAFETY: a live value's name, `len` bytes.
        unsafe {
            let p = core::LLVMGetValueName2(v, &mut len);
            if p.is_null() || len == 0 {
                return String::new();
            }
            String::from_utf8_lossy(std::slice::from_raw_parts(p as *const u8, len)).into_owned()
        }
    }

    fn operand<'ctx>(i: InstructionValue<'ctx>, k: u32) -> Option<BasicValueEnum<'ctx>> {
        match i.get_operand(k) {
            Some(Operand::Value(v)) => Some(v),
            _ => None,
        }
    }

    /// The run's body (every block the body block reaches before the latch leaves it for `after`), in function
    /// order, and the run's header (the one block outside the body that enters it, by an unconditional branch); `None`
    /// when the body is not closed but for that exit and that entry, a value of it is used outside it, or it is over
    /// the size limit.
    fn body_and_header<'ctx>(
        func: FunctionValue<'ctx>,
        body: BasicBlock<'ctx>,
        after: BasicBlock<'ctx>,
    ) -> Option<(Vec<BasicBlock<'ctx>>, BasicBlock<'ctx>)> {
        let first = func.get_first_basic_block()?;
        let mut seen: HashSet<BasicBlock> = HashSet::new();
        let mut work = vec![body];
        while let Some(b) = work.pop() {
            if b == after || !seen.insert(b) {
                continue;
            }
            if b == first {
                return None;
            }
            work.extend(succs(b));
        }
        let blocks: Vec<BasicBlock> = func
            .get_basic_block_iter()
            .filter(|b| seen.contains(b))
            .collect();
        let n: usize = blocks.iter().map(|b| b.get_instructions().count()).sum();
        if n > TICK_RUN_SPLIT_MAX_INSTS {
            return None;
        }
        let inside = |p: Option<LLVMBasicBlockRef>| {
            p.is_some_and(|p| blocks.iter().any(|b| b.as_mut_ptr() == p))
        };
        // SAFETY: a block of this function as a value.
        let entries: Vec<LLVMBasicBlockRef> =
            users(unsafe { core::LLVMBasicBlockAsValue(body.as_mut_ptr()) })
                .into_iter()
                .map(parent)
                .filter(|p| !inside(*p))
                .collect::<Option<_>>()?;
        let [hdr] = entries[..] else {
            return None;
        };
        let hdr = func
            .get_basic_block_iter()
            .find(|b| b.as_mut_ptr() == hdr)?;
        let t = hdr.get_terminator()?;
        if t.get_opcode() != InstructionOpcode::UncondBr {
            return None;
        }
        for b in &blocks {
            if *b != body {
                // SAFETY: as above.
                let bv = unsafe { core::LLVMBasicBlockAsValue(b.as_mut_ptr()) };
                if !users(bv).into_iter().all(|u| inside(parent(u))) {
                    return None;
                }
            }
            for i in b.get_instructions() {
                if !users(i.as_value_ref())
                    .into_iter()
                    .all(|u| inside(parent(u)))
                {
                    return None;
                }
            }
        }
        Some((blocks, hdr))
    }

    /// Splits the run whose latch compare is `more` ([`super::split_tick_runs`]); whether it did.
    pub(super) fn split<'ctx>(
        ctx: &ContextRef<'ctx>,
        builder: &Builder<'ctx>,
        func: FunctionValue<'ctx>,
        more: InstructionValue<'ctx>,
    ) -> bool {
        let i32t = ctx.i32_type();
        let Some(lb) = more.get_parent() else {
            return false;
        };
        let Some(br) = lb.get_terminator() else {
            return false;
        };
        if br.get_opcode() != InstructionOpcode::CondBr
            || operand(br, 0).map(|v| v.as_value_ref()) != Some(more.as_value_ref())
            || users(more.as_value_ref()).len() != 1
        {
            return false;
        }
        // SAFETY: the two successors of a live conditional branch.
        let (body, after) = unsafe {
            (
                core::LLVMGetSuccessor(br.as_value_ref(), 0),
                core::LLVMGetSuccessor(br.as_value_ref(), 1),
            )
        };
        let find = |p: LLVMBasicBlockRef| func.get_basic_block_iter().find(|b| b.as_mut_ptr() == p);
        let (Some(body), Some(after)) = (find(body), find(after)) else {
            return false;
        };
        if !body.get_name().to_string_lossy().starts_with("i.body") {
            return false;
        }
        // The compare: `icmp ult %next, %end`, `%next = add %cur, 1`, `%cur = load i32, ptr %counter`.
        if more.get_icmp_predicate() != Some(IntPredicate::ULT) {
            return false;
        }
        let (Some(next), Some(end)) = (operand(more, 0), operand(more, 1)) else {
            return false;
        };
        let Some(next_i) = next.as_instruction_value() else {
            return false;
        };
        let one = operand(next_i, 1).and_then(|v| v.into_int_value().get_zero_extended_constant())
            == Some(1);
        let cur = operand(next_i, 0).and_then(|v| v.as_instruction_value());
        let counter = cur
            .filter(|c| c.get_opcode() == InstructionOpcode::Load)
            .and_then(|c| operand(c, 0));
        let (true, InstructionOpcode::Add, Some(counter)) = (one, next_i.get_opcode(), counter)
        else {
            return false;
        };
        let Some((blocks, hdr)) = body_and_header(func, body, after) else {
            return false;
        };
        let in_body =
            |v: LLVMValueRef| parent(v).is_some_and(|p| blocks.iter().any(|b| b.as_mut_ptr() == p));
        if in_body(counter.as_value_ref()) {
            return false;
        }
        // The run's end as the header sees it: the value itself, or a load of its slot there.
        let end_slot = match end.as_instruction_value() {
            Some(e) if in_body(e.as_value_ref()) => {
                let slot = (e.get_opcode() == InstructionOpcode::Load)
                    .then(|| operand(e, 0))
                    .flatten();
                match slot {
                    Some(s) if !in_body(s.as_value_ref()) => Some(s),
                    _ => return false,
                }
            }
            _ => None,
        };
        // The part path: a copy of every body block, its values and branches remapped to the copy's.
        let mut bmap: HashMap<LLVMBasicBlockRef, LLVMBasicBlockRef> = HashMap::new();
        let mut vmap: HashMap<LLVMValueRef, LLVMValueRef> = HashMap::new();
        let mut copies: Vec<(BasicBlock, BasicBlock)> = Vec::new();
        for b in &blocks {
            let c =
                ctx.append_basic_block(func, &format!("{}.part", b.get_name().to_string_lossy()));
            bmap.insert(b.as_mut_ptr(), c.as_mut_ptr());
            copies.push((*b, c));
        }
        let mut phis: Vec<(PhiValue, PhiValue)> = Vec::new();
        let mut insts: Vec<InstructionValue> = Vec::new();
        for (b, c) in &copies {
            builder.position_at_end(*c);
            for i in b.get_instructions() {
                let nm = name_of(i.as_value_ref());
                let nm = (!nm.is_empty()).then(|| format!("{}.part", nm));
                if let Ok(p) = PhiValue::try_from(i) {
                    let ty = p.as_basic_value().get_type();
                    let q = builder.build_phi(ty, nm.as_deref().unwrap_or("")).unwrap();
                    vmap.insert(i.as_value_ref(), q.as_value_ref());
                    phis.push((p, q));
                } else {
                    let k = i.explicit_clone();
                    builder.insert_instruction(&k, nm.as_deref());
                    vmap.insert(i.as_value_ref(), k.as_value_ref());
                    insts.push(k);
                }
            }
        }
        for k in &insts {
            for n in 0..k.get_num_operands() {
                // SAFETY: an operand of a live instruction of this function, replaced by one of the same type (the
                // copy of a body value or block).
                unsafe {
                    let o = core::LLVMGetOperand(k.as_value_ref(), n);
                    if o.is_null() {
                        continue;
                    }
                    if core::LLVMValueIsBasicBlock(o) != 0 {
                        if let Some(c) = bmap.get(&core::LLVMValueAsBasicBlock(o)) {
                            core::LLVMSetOperand(
                                k.as_value_ref(),
                                n,
                                core::LLVMBasicBlockAsValue(*c),
                            );
                        }
                    } else if let Some(c) = vmap.get(&o) {
                        core::LLVMSetOperand(k.as_value_ref(), n, *c);
                    }
                }
            }
        }
        for (p, q) in &phis {
            for (v, b) in p.get_incomings() {
                let v = vmap
                    .get(&v.as_value_ref())
                    .copied()
                    .unwrap_or(v.as_value_ref());
                let b = bmap.get(&b.as_mut_ptr()).copied().unwrap_or(b.as_mut_ptr());
                // SAFETY: one incoming (a value of the phi's type, a block of this function) of a live phi.
                unsafe {
                    let (mut vs, mut bs) = ([v], [b]);
                    core::LLVMAddIncoming(q.as_value_ref(), vs.as_mut_ptr(), bs.as_mut_ptr(), 1);
                }
            }
        }
        // The header: the run's first sample and end, and the full path when the run is a whole tick.
        let Some(t) = hdr.get_terminator() else {
            return false;
        };
        builder.position_before(&t);
        let first = builder
            .build_load(i32t, counter.into_pointer_value(), "tr.ffirst")
            .unwrap()
            .into_int_value();
        let end = match end_slot {
            Some(s) => builder
                .build_load(i32t, s.into_pointer_value(), "tr.fendl")
                .unwrap()
                .into_int_value(),
            None => end.into_int_value(),
        };
        let len = builder.build_int_sub(end, first, "tr.flen").unwrap();
        let full = builder
            .build_int_compare(IntPredicate::EQ, len, i32t.const_int(64, false), "tr.full")
            .unwrap();
        // An `ne` exit at `first + 64`: its trip count is exact (64) with no proof that the bound does not wrap,
        // which an `ult` exit needs and the pipeline drops (the bound merges with the run end's own `first + 64`).
        let fend = builder
            .build_int_add(first, i32t.const_int(64, false), "tr.fend")
            .unwrap();
        let Some(part) = copies.iter().find(|(b, _)| *b == body).map(|(_, c)| *c) else {
            unreachable!("the body block is one of the run's blocks");
        };
        builder.build_conditional_branch(full, body, part).unwrap();
        t.erase_from_basic_block();
        builder.position_before(&br);
        let fmore = builder
            .build_int_compare(IntPredicate::NE, next.into_int_value(), fend, "tr.fmore")
            .unwrap();
        br.set_operand(0, fmore);
        more.erase_from_basic_block();
        true
    }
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

    /// test-osc.pd's ctx-ABI module in hvcc mode, as `pdlang -c -fcompat=hvcc` builds it.
    fn osc_ctx_module<'c>(ctx: &'c Context) -> Module<'c> {
        let patch = pdparse::parse_patch_hvcc(lower::TEST_OSC_PD).unwrap();
        lower::build_ctx_module_from_graph_opts(ctx, "m", &patch, None, lower::DEFAULT_MAX_SR_ARM)
            .unwrap()
    }

    /// test-osc's object for `tm` at -O2, through [`run`] or, `unroll_hint` false, without [`no_runtime_unroll`];
    /// with its -O2 IR.
    fn osc_object(tm: &TargetMachine, unroll_hint: bool) -> (Vec<u8>, String) {
        let ctx = Context::create();
        let m = osc_ctx_module(&ctx);
        m.set_triple(&tm.get_triple());
        m.set_data_layout(&tm.get_target_data().get_data_layout());
        run_with(&m, tm, 2, unroll_hint).unwrap();
        assert!(m.verify().is_ok());
        let obj = tm
            .write_to_memory_buffer(&m, inkwell::targets::FileType::Object)
            .unwrap();
        (obj.as_slice().to_vec(), m.print_to_string().to_string())
    }

    /// The summed size of every `.text*` section of an object (as harness/bench_pd.py sums `size -A`).
    fn text_bytes(obj: &[u8]) -> u64 {
        let buf = inkwell::memory_buffer::MemoryBuffer::create_from_memory_range_copy(obj, "o");
        let bin = buf.create_binary_file(None).unwrap();
        let mut secs = bin.get_sections().unwrap();
        let mut n = 0;
        while let Some(s) = secs.next_section() {
            if s.get_name()
                .is_some_and(|nm| nm.to_string_lossy().starts_with(".text"))
            {
                n += s.get_size();
            }
        }
        n
    }

    /// The `store float` lines of `pdlang_process` in -O2 IR: one per `dac~` channel when the sample loop is in the
    /// object once.
    fn process_stores(ir: &str) -> usize {
        let f = ir
            .split("\ndefine ")
            .find(|d| d.contains("@pdlang_process("))
            .expect("pdlang_process");
        let f = &f[..f.find("\n}\n").unwrap_or(f.len())];
        f.lines().filter(|l| l.contains("store float")).count()
    }

    /// hvcc's test-osc in hvcc mode on thumbv7em (cortex-m4 and cortex-m7): the sample loop is not runtime-unrolled
    /// (its two `dac~` stores once, 14 without the hint: a body of 4 samples and 3 remainder samples) and the object's
    /// `.text` is at most the 1056 bytes of hvcc's own patch code (docs/BENCH.md, G4); without the hint it is larger.
    #[test]
    fn thumbv7em_sample_loop_is_not_runtime_unrolled() {
        for tm in [
            tm_for(crate::ARM_TRIPLE, crate::ARM_CPU, crate::ARM_FEATURES),
            m7_tm(),
        ] {
            let (obj, ir) = osc_object(&tm, true);
            let (obj0, ir0) = osc_object(&tm, false);
            assert_eq!(process_stores(&ir), 2, "{}", ir);
            assert!(ir.contains("llvm.loop.unroll.runtime.disable"));
            assert_eq!(
                process_stores(&ir0),
                14,
                "the reference is unrolled\n{}",
                ir0
            );
            let (t, t0) = (text_bytes(&obj), text_bytes(&obj0));
            assert!(t <= 1056, ".text {} > hvcc's 1056", t);
            assert!(
                t0 > 1056,
                "without the hint .text {} (else this test proves nothing)",
                t0
            );
        }
    }

    /// A native (the host's) and a wasm32 object of test-osc are byte-identical with and without
    /// [`no_runtime_unroll`]: [`run`] does not call it for them.
    #[test]
    fn host_and_wasm32_objects_do_not_move() {
        for tm in [host_tm(), tm_for("wasm32-unknown-unknown", "generic", "")] {
            let (obj, ir) = osc_object(&tm, true);
            let (obj0, ir0) = osc_object(&tm, false);
            assert_eq!(ir, ir0, "{:?}", tm.get_triple());
            assert_eq!(obj, obj0, "{:?}", tm.get_triple());
        }
    }

    /// [`no_runtime_unroll`] marks the three branches into the plain loop's blocks (the entry's and the latch's
    /// into `i.check`, `i.check`'s into `i.body`), and changes nothing but their metadata: the module stays valid
    /// and prints the same without it.
    #[test]
    fn no_runtime_unroll_marks_the_sample_loop_branches() {
        let ctx = Context::create();
        let m = osc_ctx_module(&ctx);
        let before = m.print_to_string().to_string();
        assert_eq!(no_runtime_unroll(&m), 3);
        assert!(m.verify().is_ok());
        let after = m.print_to_string().to_string();
        assert_eq!(after.matches(", !llvm.loop !").count(), 3, "{}", after);
        let strip = |s: &str| -> String {
            s.lines()
                .filter(|l| !l.starts_with('!'))
                .map(|l| l.split(", !llvm.loop ").next().unwrap())
                .collect::<Vec<_>>()
                .join("\n")
        };
        assert_eq!(strip(&after), strip(&before));
        assert!(after.contains("!{!\"llvm.loop.unroll.runtime.disable\"}"));
    }
}
