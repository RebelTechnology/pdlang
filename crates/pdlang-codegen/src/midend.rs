//! The LLVM IR mid-end: one new-pass-manager pipeline, run in-process
//! on a module just before it is emitted (object, assembly, bitcode or textual IR) for any target.
//!
//! Levels follow clang: `0` runs nothing, `1`..`3` run LLVM's `default<O1>`..`default<O3>`, with loop
//! vectorisation at `2` and `3` only, as clang sets it. Unlike clang, no level runs the SLP vectoriser:
//! in a per-sample body with feedback it packs unrelated scalars into vector lanes
//! that wait on their slowest lane across samples (FascinationMachineIV in pdlang mode, x86-64: 60.55
//! vs 57.86 ns/sample); Faust's LLVM backend leaves it
//! off too. No fast-math flag is added: without one LLVM keeps every float result
//! IEEE-exact, so the output does not move.
//!
//! The pipelines are LLVM 23.1.4's `default<On>` written out (`opt -print-pipeline-passes`, the same
//! text for x86-64, wasm32 and thumbv7em) with `slp-vectorizer` removed from `O2` / `O3` (by hand
//! after a regeneration; the test below fails if it comes back) and two changes to every
//! `simplifycfg`, both measured on the run-time control queue's scan loop (`pdlang_q_run`,
//! crates/pdlang-codegen/testdata/midend/):
//! `keep-loops` (LLVM's late `no-keep-loops` merged the scan's outer loop header into its inner one:
//! FascinationMachineI 64 -> 95 ns/sample) and `no-speculate-blocks` (it turned the scan's rarely
//! taken "earliest event so far" branch into selects, a loop-carried compare + cmov chain:
//! FascinationMachineIII in libpd mode 106 -> 212 ns/sample). Regenerate them with
//! `gen_pipelines.sh` there when LLVM changes: its output is `pipelines.txt`, one line per pipeline, and
//! each `PIPELINE_*` constant below is its line with `slp-vectorizer,` removed (a test checks both).
//!
//! The size level [`OS_LEVEL`] (`-Os`) is clang's `-Os`: LLVM 23 has no `default<Os>` pipeline (`opt`
//! refuses it: "use O2 in conjunction with the optsize attribute"), and clang's `-Os` runs the text of
//! `default<O2>` with every defined function marked `optsize` ([`mark_optsize`]), which the passes and
//! the code generator read (the Arm cost model then runtime-unrolls no loop). pdlang's `-Os` also skips
//! [`split_tick_runs`] (it copies a tick run's body) and its sample-loop unroll default is 1
//! ([`default_sample_unroll`]).
//!
//! The `TargetMachine` passed in must be the one the module is then emitted with, so the pipeline
//! sees the target's data layout and cost model (the module is stamped for it first).

use inkwell::attributes::{Attribute, AttributeLoc};
use inkwell::llvm_sys::prelude::LLVMMetadataRef;
use inkwell::module::Module;
use inkwell::passes::PassBuilderOptions;
use inkwell::targets::TargetMachine;
use inkwell::values::{InstructionOpcode, InstructionValue};

/// The optimisation level the `render-emit-*` commands use, and the driver's level without `-O`.
pub const DEFAULT_LEVEL: u8 = 2;

// BEGIN GENERATED PIPELINES (crates/pdlang-codegen/testdata/midend/gen_pipelines.sh)
const PIPELINE_O1: &str = "memprof-remove-attributes,annotation2metadata,forceattrs,inferattrs,coro-early,function<eager-inv>(ee-instrument<>,lower-expect,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;no-switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,sroa<modify-cfg>,early-cse<>),openmp-opt,ipsccp,called-value-propagation,globalopt,function<eager-inv>(mem2reg,instcombine<max-iterations=1;no-verify-fixpoint>,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>),always-inline,require<globals-aa>,function(invalidate<aa>),require<profile-summary>,cgscc(devirt<4>(inline,function-attrs<skip-non-recursive-function-attrs>,function<eager-inv;no-rerun>(sroa<modify-cfg>,early-cse<memssa>,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,instcombine<max-iterations=1;no-verify-fixpoint>,libcalls-shrinkwrap,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,reassociate,loop-mssa(loop-instsimplify,loop-simplifycfg,licm<no-allowspeculation>,loop-rotate<header-duplication;no-prepare-for-lto;no-check-exit-count>,licm<allowspeculation>,simple-loop-unswitch<no-nontrivial;trivial>),simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,instcombine<max-iterations=1;no-verify-fixpoint>,loop(loop-idiom,indvars,loop-deletion,loop-unroll-full),sroa<modify-cfg>,memcpyopt,sccp,bdce,instcombine<max-iterations=1;no-verify-fixpoint>,coro-elide,adce,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,instcombine<max-iterations=1;no-verify-fixpoint>),function-attrs,function(require<should-not-run-function-passes>),coro-split,coro-annotation-elide)),deadargelim,coro-cleanup,globalopt,globaldce,elim-avail-extern,rpo-function-attrs,recompute-globalsaa,function<eager-inv>(drop-unnecessary-assumes,float2int,lower-constant-intrinsics,loop(loop-rotate<header-duplication;no-prepare-for-lto;check-exit-count>,loop-deletion,loop-interchange),loop-distribute,inject-tli-mappings,loop-vectorize<no-interleave-forced-only;vectorize-forced-only;>,drop-unnecessary-assumes,infer-alignment,loop-load-elim,instcombine<max-iterations=1;no-verify-fixpoint>,simplifycfg<bonus-inst-threshold=1;forward-switch-cond;switch-range-to-icmp;switch-to-arithmetic;switch-to-lookup;keep-loops;hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,vector-combine,instcombine<max-iterations=1;no-verify-fixpoint>,loop-unroll<O1>,transform-warning,sroa<preserve-cfg;aggregate-to-vector>,infer-alignment,instcombine<max-iterations=1;no-verify-fixpoint>,loop-mssa(licm<allowspeculation>),alignment-from-assumptions,loop-sink,instsimplify,div-rem-pairs,mergeicmps,expand-memcmp,tailcallelim,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;speculate-unpredictables>),alloc-token,globaldce,constmerge,cg-profile,rel-lookup-table-converter,lower-comment-string,function(annotation-remarks)";
const PIPELINE_O2: &str = "memprof-remove-attributes,annotation2metadata,forceattrs,inferattrs,coro-early,function<eager-inv>(ee-instrument<>,lower-expect,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;no-switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,sroa<modify-cfg>,early-cse<>),openmp-opt,ipsccp,called-value-propagation,globalopt,function<eager-inv>(mem2reg,instcombine<max-iterations=1;no-verify-fixpoint>,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>),always-inline,require<globals-aa>,function(invalidate<aa>),require<profile-summary>,cgscc(devirt<4>(inline,function-attrs<skip-non-recursive-function-attrs>,openmp-opt-cgscc,function<eager-inv;no-rerun>(sroa<modify-cfg>,early-cse<memssa>,speculative-execution<only-if-divergent-target>,jump-threading,correlated-propagation,jump-table-to-switch,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,instcombine<max-iterations=1;no-verify-fixpoint>,aggressive-instcombine,libcalls-shrinkwrap,tailcallelim,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,reassociate,constraint-elimination,loop-mssa(loop-instsimplify,loop-simplifycfg,licm<no-allowspeculation>,loop-rotate<header-duplication;no-prepare-for-lto;no-check-exit-count>,licm<allowspeculation>,simple-loop-unswitch<no-nontrivial;trivial>),simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,instcombine<max-iterations=1;no-verify-fixpoint>,loop(loop-idiom,indvars,extra-simple-loop-unswitch-passes,loop-deletion,loop-unroll-full),sroa<modify-cfg>,vector-combine,mldst-motion<no-split-footer-bb>,gvn<>,sccp,bdce,instcombine<max-iterations=1;no-verify-fixpoint>,dfa-jump-threading,jump-threading,correlated-propagation,adce,memcpyopt,dse,move-auto-init,loop-mssa(licm<allowspeculation>),coro-elide,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;switch-to-arithmetic;no-switch-to-lookup;keep-loops;hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,instcombine<max-iterations=1;no-verify-fixpoint>),function-attrs,function(require<should-not-run-function-passes>),coro-split,coro-annotation-elide)),deadargelim,coro-cleanup,globalopt,globaldce,elim-avail-extern,rpo-function-attrs,recompute-globalsaa,function<eager-inv>(drop-unnecessary-assumes,float2int,lower-constant-intrinsics,loop(loop-rotate<header-duplication;no-prepare-for-lto;check-exit-count>,loop-deletion,loop-interchange),loop-distribute,inject-tli-mappings,loop-vectorize<no-interleave-forced-only;no-vectorize-forced-only;>,drop-unnecessary-assumes,infer-alignment,loop-load-elim,instcombine<max-iterations=1;no-verify-fixpoint>,simplifycfg<bonus-inst-threshold=1;forward-switch-cond;switch-range-to-icmp;switch-to-arithmetic;switch-to-lookup;keep-loops;hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,vector-combine,instcombine<max-iterations=1;no-verify-fixpoint>,loop-unroll<O2>,transform-warning,sroa<preserve-cfg;aggregate-to-vector>,infer-alignment,instcombine<max-iterations=1;no-verify-fixpoint>,loop-mssa(licm<allowspeculation>),alignment-from-assumptions,loop-sink,instsimplify,div-rem-pairs,mergeicmps,expand-memcmp,tailcallelim,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;speculate-unpredictables>),alloc-token,globaldce,constmerge,cg-profile,rel-lookup-table-converter,lower-comment-string,function(annotation-remarks)";
const PIPELINE_O3: &str = "memprof-remove-attributes,annotation2metadata,forceattrs,inferattrs,coro-early,function<eager-inv>(ee-instrument<>,lower-expect,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;no-switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,sroa<modify-cfg>,early-cse<>,callsite-splitting),openmp-opt,ipsccp,called-value-propagation,globalopt,function<eager-inv>(mem2reg,instcombine<max-iterations=1;no-verify-fixpoint>,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>),always-inline,require<globals-aa>,function(invalidate<aa>),require<profile-summary>,cgscc(devirt<4>(inline,function-attrs<skip-non-recursive-function-attrs>,argpromotion,openmp-opt-cgscc,function<eager-inv;no-rerun>(sroa<modify-cfg>,early-cse<memssa>,speculative-execution<only-if-divergent-target>,jump-threading,correlated-propagation,jump-table-to-switch,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,instcombine<max-iterations=1;no-verify-fixpoint>,aggressive-instcombine,libcalls-shrinkwrap,tailcallelim,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,reassociate,constraint-elimination,loop-mssa(loop-instsimplify,loop-simplifycfg,licm<no-allowspeculation>,loop-rotate<header-duplication;no-prepare-for-lto;no-check-exit-count>,licm<allowspeculation>,simple-loop-unswitch<nontrivial;trivial>),simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,instcombine<max-iterations=1;no-verify-fixpoint>,loop(loop-idiom,indvars,extra-simple-loop-unswitch-passes,loop-deletion,loop-unroll-full),sroa<modify-cfg>,vector-combine,mldst-motion<no-split-footer-bb>,gvn<>,sccp,bdce,instcombine<max-iterations=1;no-verify-fixpoint>,dfa-jump-threading,jump-threading,correlated-propagation,adce,memcpyopt,dse,move-auto-init,loop-mssa(licm<allowspeculation>),coro-elide,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;switch-to-arithmetic;no-switch-to-lookup;keep-loops;hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,instcombine<max-iterations=1;no-verify-fixpoint>),function-attrs,function(require<should-not-run-function-passes>),coro-split,coro-annotation-elide)),deadargelim,coro-cleanup,globalopt,globaldce,elim-avail-extern,rpo-function-attrs,recompute-globalsaa,function<eager-inv>(drop-unnecessary-assumes,float2int,lower-constant-intrinsics,chr,loop(loop-rotate<header-duplication;no-prepare-for-lto;check-exit-count>,loop-deletion,loop-interchange),loop-distribute,inject-tli-mappings,loop-vectorize<no-interleave-forced-only;no-vectorize-forced-only;>,drop-unnecessary-assumes,infer-alignment,loop-load-elim,instcombine<max-iterations=1;no-verify-fixpoint>,simplifycfg<bonus-inst-threshold=1;forward-switch-cond;switch-range-to-icmp;switch-to-arithmetic;switch-to-lookup;keep-loops;hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,vector-combine,instcombine<max-iterations=1;no-verify-fixpoint>,loop-unroll<O3>,transform-warning,sroa<preserve-cfg;aggregate-to-vector>,infer-alignment,instcombine<max-iterations=1;no-verify-fixpoint>,loop-mssa(licm<allowspeculation>),alignment-from-assumptions,loop-sink,instsimplify,div-rem-pairs,mergeicmps,expand-memcmp,tailcallelim,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;speculate-unpredictables>),alloc-token,globaldce,constmerge,cg-profile,rel-lookup-table-converter,lower-comment-string,function(annotation-remarks)";
// `gen_pipelines.sh`'s `Os` line is `default<O2>`'s text, as clang's `-Os` runs it.
const PIPELINE_OS: &str = PIPELINE_O2;
// END GENERATED PIPELINES

/// The level `-Os` selects (the module doc): [`OS_LEVEL`]'s pipeline is `PIPELINE_OS`, every defined
/// function is marked `optsize`, [`split_tick_runs`] does not run and the sample-loop unroll default is 1.
pub const OS_LEVEL: u8 = b's';

/// The new-pass-manager pipeline text for `level` ([`OS_LEVEL`]'s, or `1`..`3`'s, another level above
/// 3 meaning 3), or `None` for `0` (no pipeline). The driver's `-print-pipeline-passes` prints it:
/// `opt -passes='<text>'` on the module [`prepare`] leaves runs the passes [`run_unroll`] runs.
pub fn pipeline(level: u8) -> Option<&'static str> {
    match level {
        0 => None,
        1 => Some(PIPELINE_O1),
        2 => Some(PIPELINE_O2),
        OS_LEVEL => Some(PIPELINE_OS),
        _ => Some(PIPELINE_O3),
    }
}

/// The sample loops' unroll limit at `level` when none is given (`-fsample-unroll=`): 1 at [`OS_LEVEL`],
/// [`DEFAULT_SAMPLE_UNROLL`] at the others.
pub fn default_sample_unroll(level: u8) -> u8 {
    if level == OS_LEVEL {
        1
    } else {
        DEFAULT_SAMPLE_UNROLL
    }
}

/// Mark every function `module` defines (one with a body) `optsize`, keeping the attribute where a
/// function already has it; returns how many functions were marked. clang's `-Os` sets it on every
/// definition: the passes (the inliner's and unroller's thresholds) and the code generator read it.
pub(crate) fn mark_optsize(module: &Module) -> usize {
    let kind = Attribute::get_named_enum_kind_id("optsize");
    let attr = module.get_context().create_enum_attribute(kind, 0);
    let mut marked = 0;
    for f in module.get_functions() {
        if f.count_basic_blocks() > 0
            && f.get_enum_attribute(AttributeLoc::Function, kind).is_none()
        {
            f.add_attribute(AttributeLoc::Function, attr);
            marked += 1;
        }
    }
    marked
}

/// Mark every function `module` defines or declares `nounwind`, keeping the attribute where a
/// function already has it; returns how many functions were marked. pdlang's code never unwinds
/// (no exceptions, no `invoke`), and its imports are C functions. Without the attribute LLVM must
/// assume a function may throw: on thumbv7em its ARM EHABI unwind entry then names a personality
/// routine (`__aeabi_unwind_cpp_pr0` / `pr1`), an undefined symbol that pulls libgcc's unwinder
/// and `abort` into a bare-metal link; with it the entry is `EXIDX_CANTUNWIND`. The wasm32 object
/// does not change. Nothing but the function attributes changes.
pub(crate) fn mark_nounwind(module: &Module) -> usize {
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
/// No pass re-rolls the run-time queue's straight-line first-free node searches into a loop: every
/// mode takes a node from a free list, so no search of 16 or more nodes is left; the 8-slot
/// per-delay searches stay straight-line.
///
/// Before the pipeline (any level but `0`), [`split_tick_runs`] (not at [`OS_LEVEL`], which marks every
/// function `optsize` instead, [`mark_optsize`]), then for a thumbv7em object the sample loops' unroll
/// limit [`default_sample_unroll`] of `level` ([`run_unroll`]).
pub(crate) fn run(module: &Module, tm: &TargetMachine, level: u8) -> Result<(), String> {
    run_unroll(module, tm, level, default_sample_unroll(level))
}

/// The values of the sample loops' unroll limit (`-fsample-unroll=`, [`run_unroll`]).
pub const SAMPLE_UNROLL_VALUES: [u8; 4] = [1, 2, 4, 8];

/// The sample loops' unroll limit [`run`] uses: the driver's without `-fsample-unroll=` and the `render-emit-*`
/// commands', at `-O1`..`-O3` ([`default_sample_unroll`]; `-Os` keeps 1). 4 is the cost model's own count: on
/// the device measurements it is the best overall on the Cortex-M7 and close to the best on the M4,
/// while 8 adds 416-2,360 bytes per loop for a mixed result. hvcc mode's `.text` bar is read on an `-Os` build, so the
/// default build's larger code is not held to hvcc's size. docs/BENCH.md "Cortex-M runtime unrolling" holds the
/// measurements.
pub const DEFAULT_SAMPLE_UNROLL: u8 = 4;

/// [`run`] with the sample loops' runtime unroll limited to `unroll` (one of [`SAMPLE_UNROLL_VALUES`]) on a
/// thumbv7em object; a native or wasm32 object is the same for every value. On an M-class Arm core LLVM's cost
/// model asks the loop unroller to runtime-unroll a small loop by 4, the remainder unrolled too (Arm's
/// `getUnrollingPreferences`), so a sample loop of the host's trip count `n` is in the object 7 times: faster on the
/// device, and larger (hvcc's test-osc in hvcc mode: a 1132-byte `pdlang_process`, 204 bytes rolled). `1` keeps every
/// sample loop rolled ([`no_runtime_unroll`]); `4` is the cost model's own choice, which never runtime-unrolls by
/// more than 4; `2` and `8` unroll by 2 or 8 the sample loops the cost model runtime-unrolls ([`cap_runtime_unroll`])
/// and leave the others rolled (at 8 the remainder of up to 7 samples is unrolled too, so such a loop's code is
/// about twice its code at 4: test-osc's thumbv7em `.text` 1324 -> 2432 bytes). A loop of a constant trip count (a full tick run's 64 samples) is unrolled as the cost model
/// says at every value. Only branch metadata changes, so the output does not move.
pub fn run_unroll(
    module: &Module,
    tm: &TargetMachine,
    level: u8,
    unroll: u8,
) -> Result<(), String> {
    let Some(passes) = prepare(module, tm, level, unroll)? else {
        return Ok(());
    };
    module
        .run_passes(passes, tm, PassBuilderOptions::create())
        .map_err(|e| format!("could not run the optimisation pipeline: {}", e))
}

/// [`run_unroll`]'s steps before its pipeline, in its order, leaving `module` as the pipeline receives
/// it: [`mark_nounwind`] for a device target; then, at any level but `0`, [`mark_optsize`] at
/// [`OS_LEVEL`] or [`split_tick_runs`] at the others (it finds the lowering's block names, so it runs
/// before any pass), then on thumbv7em the sample-loop unroll limit `unroll` ([`no_runtime_unroll`],
/// or [`cap_runtime_unroll`], which runs the pipeline on a copy of the module). Returns the pipeline
/// text [`run_unroll`] then runs ([`pipeline`]), `None` at `0`. The driver's
/// `-Xclang -disable-llvm-passes` writes the module this leaves.
pub fn prepare(
    module: &Module,
    tm: &TargetMachine,
    level: u8,
    unroll: u8,
) -> Result<Option<&'static str>, String> {
    if !SAMPLE_UNROLL_VALUES.contains(&unroll) {
        return Err(format!("invalid sample-loop unroll count {}", unroll));
    }
    if tm.get_triple() != TargetMachine::get_default_triple() {
        mark_nounwind(module);
    }
    let Some(passes) = pipeline(level) else {
        return Ok(None);
    };
    if level == OS_LEVEL {
        mark_optsize(module);
    } else {
        split_tick_runs(module);
    }
    if tm
        .get_triple()
        .as_str()
        .to_string_lossy()
        .starts_with("thumb")
    {
        match unroll {
            1 => {
                no_runtime_unroll(module);
            }
            4 => {}
            n => {
                cap_runtime_unroll(module, tm, passes, n)?;
            }
        }
    }
    Ok(Some(passes))
}

/// Every branch of `module` into one of the lowering's sample-loop headers, in module order, with its loop's
/// number (0, 1, ... in order of first appearance). A header is found by its name: the lowering's `i.check` (the
/// plain `i < n` loop) or `i.body` (a tick run's or block loop's body, and its `.part` copy, [`split_tick_runs`]),
/// with LLVM's numeric suffix. A branch out of a header block (`i.check`'s into `i.body`) is in the loop of the
/// block it leaves, so the plain loop's three branches share one number.
fn sample_loop_branches<'c>(module: &Module<'c>) -> Vec<(InstructionValue<'c>, usize)> {
    use inkwell::values::Operand;
    use std::collections::HashMap;
    let header = |name: &str| {
        let base = name.strip_suffix(".part").unwrap_or(name);
        tick_run::numbered(base, "i.check") || tick_run::numbered(base, "i.body")
    };
    // Union-find over the header blocks, keyed by their pointers.
    fn root(up: &mut HashMap<usize, usize>, b: usize) -> usize {
        let p = *up.entry(b).or_insert(b);
        if p == b {
            return b;
        }
        let r = root(up, p);
        up.insert(b, r);
        r
    }
    let mut up: HashMap<usize, usize> = HashMap::new();
    let mut found = Vec::new();
    for f in module.get_functions() {
        for b in f.get_basic_block_iter() {
            let Some(t) = b.get_terminator() else {
                continue;
            };
            let into: Vec<usize> = t
                .get_operands()
                .flatten()
                .filter_map(|o| match o {
                    Operand::Block(s) if header(&s.get_name().to_string_lossy()) => {
                        Some(s.as_mut_ptr() as usize)
                    }
                    _ => None,
                })
                .collect();
            let Some(&first) = into.first() else {
                continue;
            };
            let from = header(&b.get_name().to_string_lossy()).then(|| b.as_mut_ptr() as usize);
            for &h in into.iter().skip(1).chain(from.iter()) {
                let (a, c) = (root(&mut up, first), root(&mut up, h));
                up.insert(a, c);
            }
            found.push((t, first));
        }
    }
    let mut number: HashMap<usize, usize> = HashMap::new();
    found
        .into_iter()
        .map(|(t, h)| {
            let r = root(&mut up, h);
            let next = number.len();
            (t, *number.entry(r).or_insert(next))
        })
        .collect()
}

/// Set on the branch `t` a loop id of its own holding the property nodes `props`,
/// `!L = distinct !{!L, props...}`.
fn set_loop_id(module: &Module, t: InstructionValue, props: &[LLVMMetadataRef]) {
    use inkwell::llvm_sys::{core, debuginfo};
    use inkwell::values::AsValueRef;
    let ctx = module.get_context().raw();
    const KIND: &str = "llvm.loop";
    // SAFETY: a self-referential loop id made through a temporary first operand (replaced, and freed, before the id
    // is used), of nodes of this module's context, set on a live branch of this module.
    unsafe {
        let kind = core::LLVMGetMDKindIDInContext(ctx, KIND.as_ptr().cast(), KIND.len() as u32);
        let tmp = debuginfo::LLVMTemporaryMDNode(ctx, std::ptr::null_mut(), 0);
        let mut ops = vec![tmp];
        ops.extend_from_slice(props);
        let id = core::LLVMMDNodeInContext2(ctx, ops.as_mut_ptr(), ops.len());
        debuginfo::LLVMMetadataReplaceAllUsesWith(tmp, id);
        core::LLVMSetMetadata(t.as_value_ref(), kind, core::LLVMMetadataAsValue(ctx, id));
    }
}

/// A property node `!{!"<name>"}`, or `!{!"<name>", i32 <value>}`, of `module`'s context.
fn loop_prop(module: &Module, name: &str, value: Option<u32>) -> LLVMMetadataRef {
    use inkwell::llvm_sys::core;
    let ctx = module.get_context();
    let raw = ctx.raw();
    // SAFETY: metadata nodes of this module's context.
    unsafe {
        let mut ops = vec![core::LLVMMDStringInContext2(
            raw,
            name.as_ptr().cast(),
            name.len(),
        )];
        if let Some(v) = value {
            let c = ctx.i32_type().const_int(v as u64, false);
            ops.push(core::LLVMValueAsMetadata(
                inkwell::values::AsValueRef::as_value_ref(&c),
            ));
        }
        core::LLVMMDNodeInContext2(raw, ops.as_mut_ptr(), ops.len())
    }
}

/// Mark the lowering's sample loops in `module` ([`sample_loop_branches`]) `llvm.loop.unroll.runtime.disable`;
/// returns how many branches it marked. Every branch into a sample-loop header gets a loop id of its own; LLVM reads
/// the id on a loop's latch only. A loop of a constant trip count (a full tick run's 64 samples) is still unrolled:
/// the hint stops only the runtime unroll. A loop the cost model leaves alone (a body with a libm call or over its
/// size limit, every gated OWL patch's) does not change. Nothing but the branches' metadata changes.
pub(crate) fn no_runtime_unroll(module: &Module) -> usize {
    let hint = loop_prop(module, "llvm.loop.unroll.runtime.disable", None);
    let branches = sample_loop_branches(module);
    for (t, _) in &branches {
        set_loop_id(module, *t, &[hint]);
    }
    branches.len()
}

/// The prefix of the marker [`cap_runtime_unroll`] puts on each sample loop of its trial copy, `<prefix><k>`.
const TRIAL_MARK: &str = "pdlang.sample_loop.";

/// Set to `n` the runtime unroll of the sample loops the cost model runtime-unrolls in `module`, and keep the
/// other sample loops rolled; returns how many loops got the count. `llvm.loop.unroll.count` alone would not do:
/// LLVM's unroller takes it as a pragma and unrolls by it whatever the cost model says, also a loop the cost model
/// leaves alone (a body with a libm call: hvcc mode's `speed/test-00-fire` 10702 -> 22914 `.text` bytes,
/// docs/BENCH.md). So the pipeline `passes` first runs for `tm` on a copy of `module` whose sample loops carry a
/// marker each ([`runtime_unrolled`]); in `module` a loop the unroller runtime-unrolled there gets
/// `llvm.loop.unroll.count n`, every other sample loop `llvm.loop.unroll.runtime.disable` ([`no_runtime_unroll`]).
/// The copy's decision is the one the pipeline makes on `module`: the two differ in loop metadata only, which no
/// pass before the unroller reads. [`run_unroll`] calls it for 2 (below the cost model's count, 4) and 8 (above it;
/// still only the loops the cost model chose get the count). It doubles the mid-end's time on the object.
///
/// Under `--host-block-multiple` the copy also runs the call's whole `n` frames ([`unmask_host_block`]): a loop
/// whose trip count is known to be a multiple of the unroll count is unrolled with no remainder, which
/// [`runtime_unrolled`] cannot tell from a loop left rolled. In `module` the mask stays, so a loop that gets the count
/// has no remainder when the multiple is a multiple of `n`.
pub(crate) fn cap_runtime_unroll(
    module: &Module,
    tm: &TargetMachine,
    passes: &str,
    n: u8,
) -> Result<usize, String> {
    let trial = module.clone();
    unmask_host_block(&trial);
    for (t, k) in sample_loop_branches(&trial) {
        let mark = loop_prop(&trial, &format!("{}{}", TRIAL_MARK, k), None);
        set_loop_id(&trial, t, &[mark]);
    }
    trial
        .run_passes(passes, tm, PassBuilderOptions::create())
        .map_err(|e| format!("could not run the optimisation pipeline: {}", e))?;
    let unrolled = runtime_unrolled(&trial);
    let count = loop_prop(module, "llvm.loop.unroll.count", Some(n as u32));
    let rolled = loop_prop(module, "llvm.loop.unroll.runtime.disable", None);
    for (t, k) in sample_loop_branches(module) {
        set_loop_id(
            module,
            t,
            &[if unrolled.contains(&k) { count } else { rolled }],
        );
    }
    Ok(unrolled.len())
}

/// The name of the lowering's `n & -K`, the frames a ctx-ABI process call runs under `--host-block-multiple=<K>`
/// (`lower/abi.rs`: `emit_ctx_process`'s in the body, `guard_host_block`'s in the exported entry).
pub(crate) const HOST_BLOCK_MASK: &str = "n.k";

/// Replace in `module` every [`HOST_BLOCK_MASK`] by the frame count it masks, and remove it; returns how many it
/// removed.
pub(crate) fn unmask_host_block(module: &Module) -> usize {
    use inkwell::llvm_sys::core;
    use inkwell::values::AsValueRef;
    let mut masks = Vec::new();
    for f in module.get_functions() {
        for b in f.get_basic_block_iter() {
            let mut i = b.get_first_instruction();
            while let Some(ins) = i {
                if ins.get_opcode() == InstructionOpcode::And
                    && ins
                        .get_name()
                        .is_some_and(|s| s.to_bytes() == HOST_BLOCK_MASK.as_bytes())
                {
                    masks.push(ins);
                }
                i = ins.get_next_instruction();
            }
        }
    }
    for ins in &masks {
        let Some(inkwell::values::Operand::Value(n)) = ins.get_operand(0) else {
            unreachable!("the mask's frame count is a value")
        };
        // SAFETY: `ins` is a live instruction of `module` and `n` a value of the same type in its function; once its
        // uses are replaced it has none and is erased.
        unsafe {
            core::LLVMReplaceAllUsesWith(ins.as_value_ref(), n.as_value_ref());
            core::LLVMInstructionEraseFromParent(ins.as_value_ref());
        }
    }
    masks.len()
}

/// The numbers of the marked sample loops ([`cap_runtime_unroll`]) that the pipeline runtime-unrolled in `trial`:
/// a loop whose marked branch leads to a block `h` for which the unroller made a remainder, `h.epil...` (or
/// `h.prol...`), in the same function. LLVM 23 keeps the marker on the unrolled loop's latch and adds nothing to its
/// id; a loop of a constant trip count it unrolls whole or by a divisor of the count, with no remainder.
fn runtime_unrolled(trial: &Module) -> std::collections::HashSet<usize> {
    use inkwell::values::Operand;
    let mut out = std::collections::HashSet::new();
    for f in trial.get_functions() {
        let names: Vec<String> = f
            .get_basic_block_iter()
            .map(|b| b.get_name().to_string_lossy().into_owned())
            .collect();
        // A remainder the unroller made for the loop headed by `h`: `h.epil...` (or `h.prol...`).
        let remainder = |h: &str| {
            let (e, p) = (format!("{}.epil", h), format!("{}.prol", h));
            names.iter().any(|n| n.starts_with(&e) || n.starts_with(&p))
        };
        for b in f.get_basic_block_iter() {
            let Some(t) = b.get_terminator() else {
                continue;
            };
            let props = loop_id_strings(trial, t);
            let unrolled = t.get_operands().flatten().any(|o| match o {
                Operand::Block(s) => remainder(&s.get_name().to_string_lossy()),
                _ => false,
            });
            if !unrolled {
                continue;
            }
            out.extend(
                props
                    .iter()
                    .filter_map(|s| s.strip_prefix(TRIAL_MARK)?.parse::<usize>().ok()),
            );
        }
    }
    out
}

/// The first strings of the property nodes of `t`'s loop id (`!llvm.loop`), empty without one.
fn loop_id_strings(module: &Module, t: InstructionValue) -> Vec<String> {
    use inkwell::llvm_sys::core;
    use inkwell::values::AsValueRef;
    let ctx = module.get_context().raw();
    const KIND: &str = "llvm.loop";
    let mut out = Vec::new();
    // SAFETY: reads the operands of a live instruction's metadata node and of its node operands.
    unsafe {
        let kind = core::LLVMGetMDKindIDInContext(ctx, KIND.as_ptr().cast(), KIND.len() as u32);
        let id = core::LLVMGetMetadata(t.as_value_ref(), kind);
        if id.is_null() {
            return out;
        }
        let ops = |v| {
            let n = core::LLVMGetMDNodeNumOperands(v) as usize;
            let mut buf = vec![std::ptr::null_mut(); n];
            core::LLVMGetMDNodeOperands(v, buf.as_mut_ptr());
            buf
        };
        for p in ops(id).into_iter().skip(1) {
            if p.is_null() || core::LLVMIsAMDNode(p).is_null() {
                continue;
            }
            let Some(&s) = ops(p).first() else {
                continue;
            };
            if s.is_null() || core::LLVMIsAMDString(s).is_null() {
                continue;
            }
            let mut len = 0u32;
            let c = core::LLVMGetMDString(s, &mut len);
            if !c.is_null() {
                let bytes = std::slice::from_raw_parts(c as *const u8, len as usize);
                out.push(String::from_utf8_lossy(bytes).into_owned());
            }
        }
    }
    out
}

/// A tick-run body larger than this (instructions, as the lowering emits them) is not split ([`split_tick_runs`]):
/// the optimiser's partial unroll leaves a body this large whole on a Cortex-M, so the full path saves little more
/// than the loop's own overhead, a small part of such a sample, and the copy doubles the body's code. Measured on the
/// loop census probes (the loop census tool, kept outside this repository, with device receives, M7 and M4): bodies of 20-102 instructions ran
/// 4-55% fewer instructions a sample, the 137 of a `vcf~` 1-2% more.
pub(crate) const TICK_RUN_SPLIT_MAX_INSTS: usize = 120;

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
pub(crate) fn split_tick_runs(module: &Module) -> usize {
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
    /// level has the SLP vectoriser; every simplifycfg keeps loops and does not speculate
    /// blocks (the module doc).
    ///
    /// `-Os` runs O2's text, as clang's `-Os` does in LLVM 23 (the module doc).
    #[test]
    fn pipeline_text_follows_clang_levels() {
        assert_eq!(pipeline(0), None);
        let mut p: Vec<&str> = (1..=3).map(|n| pipeline(n).unwrap()).collect();
        assert_eq!(pipeline(4), Some(p[2]));
        assert_eq!(pipeline(OS_LEVEL), Some(p[1]));
        p.push(pipeline(OS_LEVEL).unwrap());
        assert!(p[0].contains("loop-vectorize<no-interleave-forced-only;vectorize-forced-only;>"));
        for t in &p[1..] {
            assert!(
                t.contains("loop-vectorize<no-interleave-forced-only;no-vectorize-forced-only;>")
            );
        }
        for t in &p {
            assert!(!t.contains("slp-vectorizer"), "no level runs SLP");
            assert!(t.contains("simplifycfg<"));
            assert!(!t.contains("no-keep-loops"));
            assert!(!t.contains(";speculate-blocks;"));
        }
    }

    /// Each pipeline is `gen_pipelines.sh`'s line for its level (`pipelines.txt`: O1, O2, O3, Os) with
    /// `slp-vectorizer,` removed, which the generated line has at O2, O3 and Os.
    #[test]
    fn pipelines_are_the_generators_lines() {
        let txt = include_str!("../testdata/midend/pipelines.txt");
        let lines: Vec<&str> = txt.lines().collect();
        let levels = [1, 2, 3, OS_LEVEL];
        assert_eq!(lines.len(), levels.len(), "one line per level");
        for (line, level) in lines.iter().zip(levels) {
            let want = line.replace("slp-vectorizer,", "");
            assert_eq!(pipeline(level), Some(want.as_str()), "level {}", level);
            assert_eq!(
                line.contains("slp-vectorizer,"),
                level != 1,
                "level {}",
                level
            );
        }
    }

    /// [`mark_optsize`] marks every defined function and no declaration, once.
    #[test]
    fn mark_optsize_marks_the_definitions() {
        let ctx = Context::create();
        let m = osc_module(&ctx);
        let defined = m
            .get_functions()
            .filter(|f| f.count_basic_blocks() > 0)
            .count();
        assert!(defined > 0 && defined < m.get_functions().count());
        assert_eq!(mark_optsize(&m), defined);
        assert_eq!(mark_optsize(&m), 0);
        let kind = Attribute::get_named_enum_kind_id("optsize");
        for f in m.get_functions() {
            let has = f.get_enum_attribute(AttributeLoc::Function, kind).is_some();
            assert_eq!(has, f.count_basic_blocks() > 0);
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
            for n in [1, 2, 3, OS_LEVEL] {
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
    /// module valid, keeps the entry point and adds no fast-math flag.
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

    /// `m`'s object for `tm` at -O2 through [`run_unroll`] with the sample-loop unroll `n`; with its -O2 IR.
    fn object_of(m: &Module, tm: &TargetMachine, n: u8) -> (Vec<u8>, String) {
        object_at(m, tm, 2, n)
    }

    /// `m`'s object for `tm` at `level` through [`run_unroll`] with the sample-loop unroll `n`; with its IR.
    fn object_at(m: &Module, tm: &TargetMachine, level: u8, n: u8) -> (Vec<u8>, String) {
        m.set_triple(&tm.get_triple());
        m.set_data_layout(&tm.get_target_data().get_data_layout());
        run_unroll(m, tm, level, n).unwrap();
        assert!(m.verify().is_ok());
        let obj = tm
            .write_to_memory_buffer(m, inkwell::targets::FileType::Object)
            .unwrap();
        (obj.as_slice().to_vec(), m.print_to_string().to_string())
    }

    /// test-osc's object for `tm` at -O2 with the sample-loop unroll `n` ([`object_of`]).
    fn osc_object(tm: &TargetMachine, n: u8) -> (Vec<u8>, String) {
        let ctx = Context::create();
        let m = osc_ctx_module(&ctx);
        object_of(&m, tm, n)
    }

    /// The thumbv7em TargetMachines of the default CPU (cortex-m4) and of `-mcpu=cortex-m7`.
    fn arm_tms() -> [TargetMachine; 2] {
        [
            tm_for(crate::ARM_TRIPLE, crate::ARM_CPU, crate::ARM_FEATURES),
            m7_tm(),
        ]
    }

    /// `[osc~ 440] -> [exp~] -> [dac~]` in hvcc mode: a sample loop with a libm call (`expf`), which Arm's cost
    /// model does not unroll, as the larger bodies of hvcc's `speed/test-00-fire` (docs/BENCH.md).
    const EXP_PD: &str = "#N canvas 0 0 900 700 10;\n#X obj 20 20 osc~ 440;\n#X obj 20 50 exp~;\n\
                          #X obj 20 80 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n";

    fn exp_ctx_module<'c>(ctx: &'c Context) -> Module<'c> {
        let mut patch = pdlang_front::pdtree::parse_patch_file("t.pd", EXP_PD).unwrap();
        patch.compat = pdparse::CompatMode::Hvcc;
        lower::build_ctx_module_from_graph_opts(ctx, "m", &patch, None, lower::DEFAULT_MAX_SR_ARM)
            .unwrap()
    }

    /// `m`'s object for `tm` at -O2 with every sample loop marked `llvm.loop.unroll.count n` (the plain pragma
    /// [`cap_runtime_unroll`] does not use); with its -O2 IR.
    fn pragma_object(m: &Module, tm: &TargetMachine, n: u32) -> (Vec<u8>, String) {
        m.set_triple(&tm.get_triple());
        m.set_data_layout(&tm.get_target_data().get_data_layout());
        split_tick_runs(m);
        let count = loop_prop(m, "llvm.loop.unroll.count", Some(n));
        for (t, _) in sample_loop_branches(m) {
            set_loop_id(m, t, &[count]);
        }
        m.run_passes(pipeline(2).unwrap(), tm, PassBuilderOptions::create())
            .unwrap();
        let obj = tm
            .write_to_memory_buffer(m, inkwell::targets::FileType::Object)
            .unwrap();
        (obj.as_slice().to_vec(), m.print_to_string().to_string())
    }

    /// The summed size of every `.text*` section of an object (as the bench's `size -A` sums it).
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

    /// hvcc's test-osc in hvcc mode on thumbv7em (cortex-m4 and cortex-m7), `-fsample-unroll=1`: the sample loop is
    /// not runtime-unrolled (its two `dac~` stores once, 14 at 4: a body of 4 samples and 3 remainder samples) and
    /// the object's `.text` is at most the 1056 bytes of hvcc's own patch code (docs/BENCH.md); at 4 it is
    /// larger. The object is the one [`no_runtime_unroll`] on every sample loop gives, byte for byte.
    #[test]
    fn thumbv7em_sample_loop_is_not_runtime_unrolled() {
        for tm in arm_tms() {
            let (obj, ir) = osc_object(&tm, 1);
            let (obj0, ir0) = osc_object(&tm, 4);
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
                "unrolled by 4 .text {} (else this test proves nothing)",
                t0
            );
            let ctx = Context::create();
            let m = osc_ctx_module(&ctx);
            m.set_triple(&tm.get_triple());
            m.set_data_layout(&tm.get_target_data().get_data_layout());
            mark_nounwind(&m);
            split_tick_runs(&m);
            assert_eq!(no_runtime_unroll(&m), 3);
            m.run_passes(pipeline(2).unwrap(), &tm, PassBuilderOptions::create())
                .unwrap();
            let want = tm
                .write_to_memory_buffer(&m, inkwell::targets::FileType::Object)
                .unwrap();
            assert_eq!(obj, want.as_slice(), "{:?}", tm.get_triple());
        }
    }

    /// test-osc on thumbv7em (cortex-m4 and cortex-m7), `-fsample-unroll=2`: the sample loop, which the cost model
    /// runtime-unrolls by 4, is unrolled by 2 (6 `dac~` stores: a body of 2 samples and 1 remainder sample) with
    /// `llvm.loop.unroll.count 2`; its `.text` lies between the rolled and the 4-unrolled object's, and within hvcc's
    /// 1056 bytes of patch code.
    #[test]
    fn thumbv7em_sample_loop_unrolls_by_2() {
        for tm in arm_tms() {
            let (obj, ir) = osc_object(&tm, 2);
            assert_eq!(process_stores(&ir), 6, "{}", ir);
            assert!(
                ir.contains("!{!\"llvm.loop.unroll.count\", i32 2}"),
                "{}",
                ir
            );
            let t = text_bytes(&obj);
            let (t1, t4) = (
                text_bytes(&osc_object(&tm, 1).0),
                text_bytes(&osc_object(&tm, 4).0),
            );
            assert!(t1 < t && t < t4, ".text {} / {} / {}", t1, t, t4);
            assert!(t <= 1056, ".text {} > hvcc's 1056", t);
        }
    }

    /// test-osc on thumbv7em (cortex-m4 and cortex-m7), `-fsample-unroll=4`: the cost model's own unroll, by 4 with
    /// the remainder unrolled (14 `dac~` stores), with no unroll metadata on the sample loop: a plain
    /// `llvm.loop.unroll.count 4` gives the same loop.
    #[test]
    fn thumbv7em_sample_loop_unrolls_by_4() {
        for tm in arm_tms() {
            let (obj, ir) = osc_object(&tm, 4);
            assert_eq!(process_stores(&ir), 14, "{}", ir);
            assert!(!ir.contains("llvm.loop.unroll.runtime.disable"), "{}", ir);
            assert!(!ir.contains("llvm.loop.unroll.count"), "{}", ir);
            let ctx = Context::create();
            let (pobj, pir) = pragma_object(&osc_ctx_module(&ctx), &tm, 4);
            assert_eq!(process_stores(&pir), 14, "{}", pir);
            assert_eq!(text_bytes(&obj), text_bytes(&pobj));
        }
    }

    /// test-osc on thumbv7em (cortex-m4 and cortex-m7), `-fsample-unroll=8`: the sample loop, which the cost model
    /// runtime-unrolls by 4, is unrolled by 8 (30 `dac~` stores: a body of 8 samples and 7 remainder samples) with
    /// `llvm.loop.unroll.count 8`; its `.text` is larger than at 4.
    #[test]
    fn thumbv7em_sample_loop_unrolls_by_8() {
        for tm in arm_tms() {
            let (obj, ir) = osc_object(&tm, 8);
            assert_eq!(process_stores(&ir), 30, "{}", ir);
            let t = text_bytes(&obj);
            let t4 = text_bytes(&osc_object(&tm, 4).0);
            assert!(
                ir.contains("!{!\"llvm.loop.unroll.count\", i32 8}"),
                "{}",
                ir
            );
            assert!(t4 < t, ".text {} / {}", t4, t);
        }
    }

    /// A sample loop the cost model does not unroll (`exp~`'s `expf` call in the body) stays rolled at every
    /// `-fsample-unroll=` value, the objects byte-identical, on cortex-m4 and cortex-m7; the plain pragma
    /// `llvm.loop.unroll.count 2` would unroll it (6 stores, a larger `.text`), which is why [`cap_runtime_unroll`]
    /// tries the pipeline first.
    #[test]
    fn thumbv7em_sample_unroll_never_forces_a_loop() {
        for tm in arm_tms() {
            let ctx = Context::create();
            let (obj1, ir1) = object_of(&exp_ctx_module(&ctx), &tm, 1);
            assert_eq!(process_stores(&ir1), 2, "{}", ir1);
            for n in [2, 4, 8] {
                let (obj, ir) = object_of(&exp_ctx_module(&ctx), &tm, n);
                assert_eq!(process_stores(&ir), 2, "{} {}", n, ir);
                assert_eq!(obj, obj1, "{:?} {}", tm.get_triple(), n);
            }
            let (pobj, pir) = pragma_object(&exp_ctx_module(&ctx), &tm, 2);
            assert_eq!(process_stores(&pir), 6, "the pragma forces it\n{}", pir);
            assert!(text_bytes(&pobj) > text_bytes(&obj1));
        }
    }

    /// hvcc's test-osc in hvcc mode on thumbv7em (cortex-m4 and cortex-m7) at `-Os` ([`run`], its default
    /// unroll 1): every defined function `optsize`, the sample loop rolled (two `dac~` stores), and a `.text` at
    /// most hvcc's 1056 bytes of patch code and no larger than `-O2 -fsample-unroll=1`'s (docs/BENCH.md
    /// "Cortex-M runtime unrolling" records the three sizes this prints). An `-Os` object with the unroll 2, 4 or 8
    /// is the same object: the cost model runtime-unrolls no `optsize` loop.
    #[test]
    fn thumbv7em_os_is_no_larger_than_hvcc() {
        for tm in arm_tms() {
            let ctx = Context::create();
            let m = osc_ctx_module(&ctx);
            m.set_triple(&tm.get_triple());
            m.set_data_layout(&tm.get_target_data().get_data_layout());
            run(&m, &tm, OS_LEVEL).unwrap();
            assert!(m.verify().is_ok());
            assert_eq!(mark_optsize(&m), 0, "every definition is optsize");
            let ir = m.print_to_string().to_string();
            assert_eq!(process_stores(&ir), 2, "{}", ir);
            let obj = tm
                .write_to_memory_buffer(&m, inkwell::targets::FileType::Object)
                .unwrap();
            let os = text_bytes(obj.as_slice());
            let (o2, o2u1) = (
                text_bytes(&osc_object(&tm, DEFAULT_SAMPLE_UNROLL).0),
                text_bytes(&osc_object(&tm, 1).0),
            );
            eprintln!(
                "{:?} .text: -O2 {} -O2 -fsample-unroll=1 {} -Os {}",
                tm.get_triple(),
                o2,
                o2u1,
                os
            );
            assert!(os <= 1056, "-Os .text {} > hvcc's 1056", os);
            assert!(
                os <= o2u1,
                "-Os .text {} > -O2 -fsample-unroll=1's {}",
                os,
                o2u1
            );
            // `optsize` stops the Arm cost model's runtime unroll: a larger limit unrolls nothing more.
            for n in [2, 4, 8] {
                let ctx = Context::create();
                let (o, irn) = object_at(&osc_ctx_module(&ctx), &tm, OS_LEVEL, n);
                assert_eq!(process_stores(&irn), 2, "{} {}", n, irn);
                assert_eq!(o, obj.as_slice(), "{:?} {}", tm.get_triple(), n);
            }
        }
    }

    /// [`run_unroll`] takes 1, 2, 4 and 8 only.
    #[test]
    fn run_unroll_refuses_other_counts() {
        let ctx = Context::create();
        let tm = m7_tm();
        for n in [0, 3, 16] {
            let m = osc_ctx_module(&ctx);
            let e = run_unroll(&m, &tm, 2, n).unwrap_err();
            assert_eq!(e, format!("invalid sample-loop unroll count {}", n));
        }
    }

    /// A native (the host's) and a wasm32 object of test-osc are byte-identical for every sample-loop unroll:
    /// [`run_unroll`] marks no loop for them.
    #[test]
    fn host_and_wasm32_objects_do_not_move() {
        for tm in [host_tm(), tm_for("wasm32-unknown-unknown", "generic", "")] {
            let (obj0, ir0) = osc_object(&tm, 1);
            assert!(
                !ir0.contains("llvm.loop.unroll.count"),
                "{:?}",
                tm.get_triple()
            );
            for n in [2, 4, 8] {
                let (obj, ir) = osc_object(&tm, n);
                assert_eq!(ir, ir0, "{:?} {}", tm.get_triple(), n);
                assert_eq!(obj, obj0, "{:?} {}", tm.get_triple(), n);
            }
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

    /// test-osc's object for `tm` with the host's promise `k` (`--host-block-multiple`) at sample unroll `n`.
    fn osc_object_k(tm: &TargetMachine, k: u32, n: u8) -> (Vec<u8>, String) {
        let ctx = Context::create();
        let m = crate::compile::with_lowering_host_block_multiple(k, || osc_ctx_module(&ctx));
        object_of(&m, tm, n)
    }

    /// test-osc on thumbv7em (cortex-m4 and cortex-m7) under `--host-block-multiple=<K>`: where K is a multiple of
    /// the sample loop's unroll count the loop has no remainder (2 `dac~` stores per unrolled sample, no `.epil` /
    /// `.prol` block) and its `.text` is smaller than without the promise: by 4 at K = 4 and 8, by 8 at K = 8, by 2
    /// at K = 2. At K = 4 and `-fsample-unroll=8` the loop is still unrolled by 8, with a remainder.
    #[test]
    fn thumbv7em_host_block_multiple_drops_the_remainder() {
        for tm in arm_tms() {
            for (k, n, stores) in [(4, 4, 8), (8, 4, 8), (8, 8, 16), (2, 2, 4), (4, 2, 4)] {
                let (obj, ir) = osc_object_k(&tm, k, n);
                assert_eq!(process_stores(&ir), stores, "K={} unroll {}\n{}", k, n, ir);
                assert!(
                    !ir.contains(".epil") && !ir.contains(".prol"),
                    "K={} unroll {}\n{}",
                    k,
                    n,
                    ir
                );
                let t1 = text_bytes(&osc_object(&tm, n).0);
                assert!(
                    text_bytes(&obj) < t1,
                    "K={} unroll {}: .text {} >= {}",
                    k,
                    n,
                    text_bytes(&obj),
                    t1
                );
            }
            let (_, ir) = osc_object_k(&tm, 4, 8);
            assert!(process_stores(&ir) > 16, "{}", ir);
            assert!(
                ir.contains("!{!\"llvm.loop.unroll.count\", i32 8}"),
                "{}",
                ir
            );
        }
    }

    /// The lowering's masks under `--host-block-multiple=4` are two `and i32 %n, -4`, one in the exported
    /// `pdlang_process` (the guard, which returns when it is 0) and one in the body it calls, `pdlang_process.hbm`;
    /// without the flag there is neither. [`unmask_host_block`] removes both and leaves a valid module.
    #[test]
    fn unmask_host_block_removes_the_masks() {
        let ctx = Context::create();
        let plain = osc_ctx_module(&ctx).print_to_string().to_string();
        assert!(!plain.contains(HOST_BLOCK_MASK), "{}", plain);
        assert!(!plain.contains("pdlang_process.hbm"), "{}", plain);
        let ctx = Context::create();
        let m = crate::compile::with_lowering_host_block_multiple(4, || osc_ctx_module(&ctx));
        let masked = m.print_to_string().to_string();
        let mask = format!("%{} = and i32 %n, -4", HOST_BLOCK_MASK);
        assert_eq!(masked.matches(&mask).count(), 2, "{}", masked);
        assert!(
            masked.contains("define internal void @pdlang_process.hbm("),
            "{}",
            masked
        );
        assert!(masked.contains("icmp eq i32 %n.k, 0"), "{}", masked);
        assert_eq!(unmask_host_block(&m), 2);
        assert!(!m.print_to_string().to_string().contains(HOST_BLOCK_MASK));
        assert!(m.verify().is_ok());
        assert_eq!(unmask_host_block(&m), 0);
    }
}
