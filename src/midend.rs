//! The LLVM IR mid-end (cycle 113, backlog B114): one new-pass-manager pipeline, run in-process
//! on a module just before it is emitted (object, assembly, bitcode or textual IR) for any target.
//!
//! Levels follow clang: `0` runs nothing, `1`..`3` run LLVM's `default<O1>`..`default<O3>`, with loop
//! and SLP vectorisation at `2` and `3` only, as clang sets them. No fast-math flag is added (charter
//! C4): without one LLVM keeps every float result IEEE-exact, so the output does not move.
//!
//! The pipelines are LLVM 23.1.4's `default<On>` written out (`opt -print-pipeline-passes`, the same
//! text for x86-64, wasm32 and thumbv7em) with two changes to every `simplifycfg`, both measured on
//! the run-time control queue's scan loop (`pdlang_q_run`, harness/evidence/midend-cycle113/):
//! `keep-loops` (LLVM's late `no-keep-loops` merged the scan's outer loop header into its inner one:
//! FascinationMachineI 64 -> 95 ns/sample) and `no-speculate-blocks` (it turned the scan's rarely
//! taken "earliest event so far" branch into selects, a loop-carried compare + cmov chain:
//! FascinationMachineIII in pdlib mode 106 -> 212 ns/sample). Regenerate them with
//! `gen_pipelines.sh` + `splice_pipelines.py` there when LLVM changes.
//!
//! The `TargetMachine` passed in must be the one the module is then emitted with, so the pipeline
//! sees the target's data layout and cost model (the module is stamped for it first).

use inkwell::module::{Linkage, Module};
use inkwell::passes::PassBuilderOptions;
use inkwell::targets::TargetMachine;
use inkwell::values::{AsValueRef, BasicValue, FunctionValue, InstructionOpcode, InstructionValue};
use inkwell::{AddressSpace, IntPredicate};

/// The optimisation level the `render-emit-*` commands use, and the driver's level without `-O`.
pub const DEFAULT_LEVEL: u8 = 2;

// BEGIN GENERATED PIPELINES (harness/evidence/midend-cycle113/gen_pipelines.sh)
const PIPELINE_O1: &str = "memprof-remove-attributes,annotation2metadata,forceattrs,inferattrs,coro-early,function<eager-inv>(ee-instrument<>,lower-expect,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;no-switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,sroa<modify-cfg>,early-cse<>),openmp-opt,ipsccp,called-value-propagation,globalopt,function<eager-inv>(mem2reg,instcombine<max-iterations=1;no-verify-fixpoint>,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>),always-inline,require<globals-aa>,function(invalidate<aa>),require<profile-summary>,cgscc(devirt<4>(inline,function-attrs<skip-non-recursive-function-attrs>,function<eager-inv;no-rerun>(sroa<modify-cfg>,early-cse<memssa>,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,instcombine<max-iterations=1;no-verify-fixpoint>,libcalls-shrinkwrap,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,reassociate,loop-mssa(loop-instsimplify,loop-simplifycfg,licm<no-allowspeculation>,loop-rotate<header-duplication;no-prepare-for-lto;no-check-exit-count>,licm<allowspeculation>,simple-loop-unswitch<no-nontrivial;trivial>),simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,instcombine<max-iterations=1;no-verify-fixpoint>,loop(loop-idiom,indvars,loop-deletion,loop-unroll-full),sroa<modify-cfg>,memcpyopt,sccp,bdce,instcombine<max-iterations=1;no-verify-fixpoint>,coro-elide,adce,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,instcombine<max-iterations=1;no-verify-fixpoint>),function-attrs,function(require<should-not-run-function-passes>),coro-split,coro-annotation-elide)),deadargelim,coro-cleanup,globalopt,globaldce,elim-avail-extern,rpo-function-attrs,recompute-globalsaa,function<eager-inv>(drop-unnecessary-assumes,float2int,lower-constant-intrinsics,loop(loop-rotate<header-duplication;no-prepare-for-lto;check-exit-count>,loop-deletion,loop-interchange),loop-distribute,inject-tli-mappings,loop-vectorize<no-interleave-forced-only;vectorize-forced-only;>,drop-unnecessary-assumes,infer-alignment,loop-load-elim,instcombine<max-iterations=1;no-verify-fixpoint>,simplifycfg<bonus-inst-threshold=1;forward-switch-cond;switch-range-to-icmp;switch-to-arithmetic;switch-to-lookup;keep-loops;hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,vector-combine,instcombine<max-iterations=1;no-verify-fixpoint>,loop-unroll<O1>,transform-warning,sroa<preserve-cfg;aggregate-to-vector>,infer-alignment,instcombine<max-iterations=1;no-verify-fixpoint>,loop-mssa(licm<allowspeculation>),alignment-from-assumptions,loop-sink,instsimplify,div-rem-pairs,mergeicmps,expand-memcmp,tailcallelim,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;speculate-unpredictables>),alloc-token,globaldce,constmerge,cg-profile,rel-lookup-table-converter,lower-comment-string,function(annotation-remarks)";
const PIPELINE_O2: &str = "memprof-remove-attributes,annotation2metadata,forceattrs,inferattrs,coro-early,function<eager-inv>(ee-instrument<>,lower-expect,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;no-switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,sroa<modify-cfg>,early-cse<>),openmp-opt,ipsccp,called-value-propagation,globalopt,function<eager-inv>(mem2reg,instcombine<max-iterations=1;no-verify-fixpoint>,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>),always-inline,require<globals-aa>,function(invalidate<aa>),require<profile-summary>,cgscc(devirt<4>(inline,function-attrs<skip-non-recursive-function-attrs>,openmp-opt-cgscc,function<eager-inv;no-rerun>(sroa<modify-cfg>,early-cse<memssa>,speculative-execution<only-if-divergent-target>,jump-threading,correlated-propagation,jump-table-to-switch,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,instcombine<max-iterations=1;no-verify-fixpoint>,aggressive-instcombine,libcalls-shrinkwrap,tailcallelim,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,reassociate,constraint-elimination,loop-mssa(loop-instsimplify,loop-simplifycfg,licm<no-allowspeculation>,loop-rotate<header-duplication;no-prepare-for-lto;no-check-exit-count>,licm<allowspeculation>,simple-loop-unswitch<no-nontrivial;trivial>),simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,instcombine<max-iterations=1;no-verify-fixpoint>,loop(loop-idiom,indvars,extra-simple-loop-unswitch-passes,loop-deletion,loop-unroll-full),sroa<modify-cfg>,vector-combine,mldst-motion<no-split-footer-bb>,gvn<>,sccp,bdce,instcombine<max-iterations=1;no-verify-fixpoint>,dfa-jump-threading,jump-threading,correlated-propagation,adce,memcpyopt,dse,move-auto-init,loop-mssa(licm<allowspeculation>),coro-elide,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;switch-to-arithmetic;no-switch-to-lookup;keep-loops;hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,instcombine<max-iterations=1;no-verify-fixpoint>),function-attrs,function(require<should-not-run-function-passes>),coro-split,coro-annotation-elide)),deadargelim,coro-cleanup,globalopt,globaldce,elim-avail-extern,rpo-function-attrs,recompute-globalsaa,function<eager-inv>(drop-unnecessary-assumes,float2int,lower-constant-intrinsics,loop(loop-rotate<header-duplication;no-prepare-for-lto;check-exit-count>,loop-deletion,loop-interchange),loop-distribute,inject-tli-mappings,loop-vectorize<no-interleave-forced-only;no-vectorize-forced-only;>,drop-unnecessary-assumes,infer-alignment,loop-load-elim,instcombine<max-iterations=1;no-verify-fixpoint>,simplifycfg<bonus-inst-threshold=1;forward-switch-cond;switch-range-to-icmp;switch-to-arithmetic;switch-to-lookup;keep-loops;hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,slp-vectorizer,vector-combine,instcombine<max-iterations=1;no-verify-fixpoint>,loop-unroll<O2>,transform-warning,sroa<preserve-cfg;aggregate-to-vector>,infer-alignment,instcombine<max-iterations=1;no-verify-fixpoint>,loop-mssa(licm<allowspeculation>),alignment-from-assumptions,loop-sink,instsimplify,div-rem-pairs,mergeicmps,expand-memcmp,tailcallelim,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;speculate-unpredictables>),alloc-token,globaldce,constmerge,cg-profile,rel-lookup-table-converter,lower-comment-string,function(annotation-remarks)";
const PIPELINE_O3: &str = "memprof-remove-attributes,annotation2metadata,forceattrs,inferattrs,coro-early,function<eager-inv>(ee-instrument<>,lower-expect,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;no-switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,sroa<modify-cfg>,early-cse<>,callsite-splitting),openmp-opt,ipsccp,called-value-propagation,globalopt,function<eager-inv>(mem2reg,instcombine<max-iterations=1;no-verify-fixpoint>,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>),always-inline,require<globals-aa>,function(invalidate<aa>),require<profile-summary>,cgscc(devirt<4>(inline,function-attrs<skip-non-recursive-function-attrs>,argpromotion,openmp-opt-cgscc,function<eager-inv;no-rerun>(sroa<modify-cfg>,early-cse<memssa>,speculative-execution<only-if-divergent-target>,jump-threading,correlated-propagation,jump-table-to-switch,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,instcombine<max-iterations=1;no-verify-fixpoint>,aggressive-instcombine,libcalls-shrinkwrap,tailcallelim,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,reassociate,constraint-elimination,loop-mssa(loop-instsimplify,loop-simplifycfg,licm<no-allowspeculation>,loop-rotate<header-duplication;no-prepare-for-lto;no-check-exit-count>,licm<allowspeculation>,simple-loop-unswitch<nontrivial;trivial>),simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;no-switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,instcombine<max-iterations=1;no-verify-fixpoint>,loop(loop-idiom,indvars,extra-simple-loop-unswitch-passes,loop-deletion,loop-unroll-full),sroa<modify-cfg>,vector-combine,mldst-motion<no-split-footer-bb>,gvn<>,sccp,bdce,instcombine<max-iterations=1;no-verify-fixpoint>,dfa-jump-threading,jump-threading,correlated-propagation,adce,memcpyopt,dse,move-auto-init,loop-mssa(licm<allowspeculation>),coro-elide,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;switch-to-arithmetic;no-switch-to-lookup;keep-loops;hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,instcombine<max-iterations=1;no-verify-fixpoint>),function-attrs,function(require<should-not-run-function-passes>),coro-split,coro-annotation-elide)),deadargelim,coro-cleanup,globalopt,globaldce,elim-avail-extern,rpo-function-attrs,recompute-globalsaa,function<eager-inv>(drop-unnecessary-assumes,float2int,lower-constant-intrinsics,chr,loop(loop-rotate<header-duplication;no-prepare-for-lto;check-exit-count>,loop-deletion,loop-interchange),loop-distribute,inject-tli-mappings,loop-vectorize<no-interleave-forced-only;no-vectorize-forced-only;>,drop-unnecessary-assumes,infer-alignment,loop-load-elim,instcombine<max-iterations=1;no-verify-fixpoint>,simplifycfg<bonus-inst-threshold=1;forward-switch-cond;switch-range-to-icmp;switch-to-arithmetic;switch-to-lookup;keep-loops;hoist-common-insts;no-hoist-loads-stores-with-cond-faulting;sink-common-insts;no-speculate-blocks;simplify-cond-branch;no-speculate-unpredictables>,slp-vectorizer,vector-combine,instcombine<max-iterations=1;no-verify-fixpoint>,loop-unroll<O3>,transform-warning,sroa<preserve-cfg;aggregate-to-vector>,infer-alignment,instcombine<max-iterations=1;no-verify-fixpoint>,loop-mssa(licm<allowspeculation>),alignment-from-assumptions,loop-sink,instsimplify,div-rem-pairs,mergeicmps,expand-memcmp,tailcallelim,simplifycfg<bonus-inst-threshold=1;no-forward-switch-cond;switch-range-to-icmp;switch-to-arithmetic;no-switch-to-lookup;keep-loops;no-hoist-common-insts;hoist-loads-stores-with-cond-faulting;no-sink-common-insts;no-speculate-blocks;simplify-cond-branch;speculate-unpredictables>),alloc-token,globaldce,constmerge,cg-profile,rel-lookup-table-converter,lower-comment-string,function(annotation-remarks)";
// END GENERATED PIPELINES

/// The new-pass-manager pipeline text for `level` (above 3 means 3), or `None` for `0` (no pipeline).
pub fn pipeline(level: u8) -> Option<&'static str> {
    match level {
        0 => None,
        1 => Some(PIPELINE_O1),
        2 => Some(PIPELINE_O2),
        _ => Some(PIPELINE_O3),
    }
}

/// What the mid-end runs for one target at one level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plan {
    /// Re-roll the run-time queue's first-free searches into a loop first ([`reroll_searches`]).
    pub reroll: bool,
    /// The new-pass-manager pipeline, `None` at `-O0`.
    pub passes: Option<&'static str>,
}

/// The mid-end plan for target `triple` at `level` (cycle 116, D3). Every target gets the same
/// pipeline ([`pipeline`]); 32-bit Arm (Cortex-M, `thumb*` / `arm*`) also gets the search
/// re-roll at `-O1` and above, where `.text` is the bar (G4). Native and wasm32 IR do not move.
pub fn plan(triple: &str, level: u8) -> Plan {
    let arm32 = triple.starts_with("thumb") || triple.starts_with("arm");
    Plan {
        reroll: arm32 && level > 0,
        passes: pipeline(level),
    }
}

/// Run the mid-end on `module` for `tm` at `level` (`0` leaves the module untouched).
pub fn run(module: &Module, tm: &TargetMachine, level: u8) -> Result<(), String> {
    let triple = tm.get_triple();
    let p = plan(&triple.as_str().to_string_lossy(), level);
    if p.reroll {
        reroll_searches(module, REROLL_MIN);
    }
    let Some(passes) = p.passes else {
        return Ok(());
    };
    module
        .run_passes(passes, tm, PassBuilderOptions::create())
        .map_err(|e| format!("could not run the optimisation pipeline: {}", e))
}

/// The loop that replaces a re-rolled search: `(ptr b, i32 off, i32 n) -> i32`, the lowest `k < n`
/// whose word `b[off + k]` is negative, else `n`.
const FIRST_FREE: &str = "pdlang_first_free";

/// The shortest chain [`run`] re-rolls. The 8-slot searches stay straight-line: re-rolling them
/// made `.text` larger (`r50_07_tabread_in_queue`, chains of 8-9: 2064 -> 2080 bytes in hvcc mode;
/// `speed/test-01-fire` 10734 -> 11446), while every node search of a FascinationMachine patch is
/// 250 or longer (harness/evidence/fmtext-cycle116/RESULTS.md).
pub const REROLL_MIN: u64 = 16;

/// The run-time control queue's render function (src/slice0/queue_gen.rs).
const QUEUE_RUN: &str = "pdlang_q_run";

/// One element of a search chain: `g = gep inbounds i32, ptr B, i32 OFF`, `v = load i32 g`,
/// `c = icmp slt v, 0`, `s = select c, i32 K, PREV`; the four instructions in a row, each of the
/// first three used once (by the next).
struct Elem<'ctx> {
    base: inkwell::values::BasicValueEnum<'ctx>,
    off: u64,
    k: u64,
    prev: inkwell::values::BasicValueEnum<'ctx>,
    insts: [InstructionValue<'ctx>; 4],
}

fn one_use(i: InstructionValue) -> bool {
    i.get_first_use()
        .is_some_and(|u| u.get_next_use().is_none())
}

fn value_op<'ctx>(
    i: InstructionValue<'ctx>,
    n: u32,
) -> Option<inkwell::values::BasicValueEnum<'ctx>> {
    i.get_operand(n).and_then(|o| o.value())
}

fn const_u64(v: inkwell::values::BasicValueEnum) -> Option<u64> {
    match v {
        inkwell::values::BasicValueEnum::IntValue(i) if i.is_const() => {
            i.get_zero_extended_constant()
        }
        _ => None,
    }
}

fn same(a: inkwell::values::BasicValueEnum, b: InstructionValue) -> bool {
    a.as_value_ref() == b.as_value_ref()
}

fn elem<'ctx>(insts: &[InstructionValue<'ctx>], i: usize) -> Option<Elem<'ctx>> {
    let [g, l, c, s] = <[InstructionValue; 4]>::try_from(insts.get(i..i + 4)?).ok()?;
    let i32_of = |x: InstructionValue| matches!(x.get_type(), inkwell::types::AnyTypeEnum::IntType(t) if t.get_bit_width() == 32);
    let ok = g.get_opcode() == InstructionOpcode::GetElementPtr
        && g.get_num_operands() == 2
        && matches!(g.get_gep_source_element_type(), Ok(inkwell::types::BasicTypeEnum::IntType(t)) if t.get_bit_width() == 32)
        && l.get_opcode() == InstructionOpcode::Load
        && l.get_volatile() == Ok(false)
        && i32_of(l)
        && same(value_op(l, 0)?, g)
        && c.get_opcode() == InstructionOpcode::ICmp
        && c.get_icmp_predicate() == Some(IntPredicate::SLT)
        && same(value_op(c, 0)?, l)
        && const_u64(value_op(c, 1)?) == Some(0)
        && s.get_opcode() == InstructionOpcode::Select
        && i32_of(s)
        && same(value_op(s, 0)?, c)
        && one_use(g)
        && one_use(l)
        && one_use(c);
    if !ok {
        return None;
    }
    Some(Elem {
        base: value_op(g, 0)?,
        off: const_u64(value_op(g, 1)?)?,
        k: const_u64(value_op(s, 1)?)?,
        prev: value_op(s, 2)?,
        insts: [g, l, c, s],
    })
}

/// Re-roll the run-time control queue's straight-line first-free searches (cycle 116, D3).
///
/// `QStmt::Sched` (src/slice0/queue_gen.rs) finds the first free slot and the first free node as a
/// chain of [`Elem`]s for `K = N-1 .. 0` at consecutive word offsets, starting from `PREV = N`:
/// about ten Thumb-2 bytes per node, and a FascinationMachine patch has 8-10 such chains of
/// 250-324 nodes (harness/evidence/fmtext-cycle116/). Each whole chain becomes one call of a
/// small loop ([`FIRST_FREE`]) with the same result: the lowest `K` whose word is negative, else
/// `N`. The words are plain, non-volatile loads from the context, so reading only up to the first
/// free one changes nothing. Anything that does not match exactly, or is shorter than `min_len`
/// elements, is left as it is. Returns the number of chains re-rolled.
pub fn reroll_searches(module: &Module, min_len: u64) -> usize {
    let mut chains = Vec::new();
    for f in module.get_functions() {
        for bb in f.get_basic_blocks() {
            let insts: Vec<InstructionValue> = bb.get_instructions().collect();
            let mut i = 0;
            while i < insts.len() {
                let Some(e) = elem(&insts, i).filter(|e| const_u64(e.prev) == Some(e.k + 1)) else {
                    i += 1;
                    continue;
                };
                let n = e.k + 1;
                let (mut off, mut k, mut last, mut j) = (e.off, e.k, e.insts[3], i + 4);
                let mut members = vec![e.insts];
                while k > 0 {
                    let Some(x) = elem(&insts, j) else { break };
                    if x.base != e.base
                        || x.k + 1 != k
                        || x.off + 1 != off
                        || !same(x.prev, last)
                        || !one_use(last)
                    {
                        break;
                    }
                    (off, k, last, j) = (x.off, x.k, x.insts[3], j + 4);
                    members.push(x.insts);
                }
                if k > 0 || n < min_len.max(2) {
                    i += 1;
                    continue;
                }
                chains.push((e.base, off, n, last, members));
                i = j;
            }
        }
    }
    if chains.is_empty() {
        return 0;
    }
    let ctx = module.get_context();
    // The chains kept the queue's render function too big to inline; once they are gone the
    // inliner folds it into `pdlang_process` and the render loop's register allocation gets worse
    // (FascinationMachineIII hvcc mode: llvm-mca +3.6% per iteration). Keep it out of line.
    if let Some(f) = module.get_function(QUEUE_RUN) {
        let kind = inkwell::attributes::Attribute::get_named_enum_kind_id("noinline");
        f.add_attribute(
            inkwell::attributes::AttributeLoc::Function,
            ctx.create_enum_attribute(kind, 0),
        );
    }
    let i32t = ctx.i32_type();
    let helper = module
        .get_function(FIRST_FREE)
        .unwrap_or_else(|| first_free(module));
    let b = ctx.create_builder();
    let count = chains.len();
    for (base, off, n, last, members) in chains {
        b.position_before(&members[0][0]);
        let call = b
            .build_call(
                helper,
                &[
                    base.into(),
                    i32t.const_int(off, false).into(),
                    i32t.const_int(n, false).into(),
                ],
                "first.free",
            )
            .unwrap();
        let v = call
            .try_as_basic_value()
            .basic()
            .and_then(|v| v.as_instruction_value())
            .unwrap();
        last.replace_all_uses_with(&v);
        for m in members.iter().rev() {
            for x in m.iter().rev() {
                x.erase_from_basic_block();
            }
        }
    }
    count
}

/// Define [`FIRST_FREE`] (internal; the inliner decides where it goes).
fn first_free<'ctx>(module: &Module<'ctx>) -> FunctionValue<'ctx> {
    let ctx = module.get_context();
    let (i32t, ptrt) = (ctx.i32_type(), ctx.ptr_type(AddressSpace::default()));
    let f = module.add_function(
        FIRST_FREE,
        i32t.fn_type(&[ptrt.into(), i32t.into(), i32t.into()], false),
        Some(Linkage::Internal),
    );
    let (base, off, n) = (
        f.get_nth_param(0).unwrap().into_pointer_value(),
        f.get_nth_param(1).unwrap().into_int_value(),
        f.get_nth_param(2).unwrap().into_int_value(),
    );
    let [entry, head, body, next, done] =
        ["entry", "loop", "body", "next", "done"].map(|s| ctx.append_basic_block(f, s));
    let b = ctx.create_builder();
    b.position_at_end(entry);
    b.build_unconditional_branch(head).unwrap();
    b.position_at_end(head);
    let k = b.build_phi(i32t, "k").unwrap();
    let more = b
        .build_int_compare(
            IntPredicate::ULT,
            k.as_basic_value().into_int_value(),
            n,
            "more",
        )
        .unwrap();
    b.build_conditional_branch(more, body, done).unwrap();
    b.position_at_end(body);
    let kv = k.as_basic_value().into_int_value();
    let idx = b.build_int_add(off, kv, "i").unwrap();
    // SAFETY: the chain this replaces loaded every word b[off .. off + n).
    let p = unsafe { b.build_in_bounds_gep(i32t, base, &[idx], "p") }.unwrap();
    let w = b.build_load(i32t, p, "w").unwrap().into_int_value();
    let free = b
        .build_int_compare(IntPredicate::SLT, w, i32t.const_zero(), "free")
        .unwrap();
    b.build_conditional_branch(free, done, next).unwrap();
    b.position_at_end(next);
    let k1 = b.build_int_add(kv, i32t.const_int(1, false), "k1").unwrap();
    b.build_unconditional_branch(head).unwrap();
    k.add_incoming(&[(&i32t.const_zero(), entry), (&k1, next)]);
    b.position_at_end(done);
    let r = b.build_phi(i32t, "r").unwrap();
    r.add_incoming(&[(&n, head), (&kv, body)]);
    b.build_return(Some(&r.as_basic_value())).unwrap();
    f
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

    /// -O0 has no pipeline; O1 has no vectoriser, O2 / O3 have both (clang's levels); every
    /// simplifycfg keeps loops and does not speculate blocks (the module doc).
    #[test]
    fn pipeline_text_follows_clang_levels() {
        assert_eq!(pipeline(0), None);
        let p: Vec<&str> = (1..=3).map(|n| pipeline(n).unwrap()).collect();
        assert_eq!(pipeline(4), Some(p[2]));
        assert!(p[0].contains("loop-vectorize<no-interleave-forced-only;vectorize-forced-only;>"));
        assert!(!p[0].contains("slp-vectorizer"));
        for t in &p[1..] {
            assert!(
                t.contains("loop-vectorize<no-interleave-forced-only;no-vectorize-forced-only;>")
            );
            assert!(t.contains("slp-vectorizer"));
        }
        for t in &p {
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

    /// Which plan each target gets (cycle 116, D3): one pipeline for all; the search re-roll on
    /// 32-bit Arm only, and never at -O0.
    #[test]
    fn plan_per_target() {
        let native = TargetMachine::get_default_triple();
        let native = native.as_str().to_string_lossy().to_string();
        for n in 0..=3 {
            for t in [native.as_str(), "wasm32-unknown-unknown"] {
                assert_eq!(
                    plan(t, n),
                    Plan {
                        reroll: false,
                        passes: pipeline(n)
                    },
                    "{} -O{}",
                    t,
                    n
                );
            }
            for t in [crate::ARM_TRIPLE, "thumbv7em-none-unknown-eabihf"] {
                assert_eq!(
                    plan(t, n),
                    Plan {
                        reroll: n > 0,
                        passes: pipeline(n)
                    },
                    "{} -O{}",
                    t,
                    n
                );
            }
        }
        assert!(!plan("x86_64-unknown-linux-gnu", 2).reroll);
        assert!(!plan("aarch64-unknown-linux-gnu", 2).reroll);
    }

    /// A delay (`QStmt::Sched`) in hvcc mode: the module has the first-free search chains.
    fn delay_module<'c>(ctx: &'c Context) -> Module<'c> {
        let pd = "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n\
                  #X obj 0 0 delay 3;\n#X obj 0 0 print S;\n#X obj 0 0 sig~ 1;\n#X obj 0 0 dac~;\n\
                  #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                  #X connect 4 0 5 0;\n";
        let patch = pdparse::parse_patch(pd).unwrap();
        let m = crate::build_ctx_module_from_graph_seeded(ctx, "m", &patch, None).unwrap();
        assert!(m.get_function("pdlang_q_run").is_some(), "a queue plan");
        m
    }

    /// Busy schedules: a 2 ms metro feeding two `pipe`s and a `delay`, so several events wait at
    /// once; four delays, so the node search is 8 * 4 + 1 = 33 long (above [`REROLL_MIN`]).
    const BUSY_PD: &str = "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 metro 2;\n\
                  #X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 pipe 5;\n#X obj 0 0 pipe 3.5;\n\
                  #X obj 0 0 delay 2;\n#X msg 0 0 -1;\n#X obj 0 0 sig~;\n#X obj 0 0 sig~;\n\
                  #X obj 0 0 dac~;\n\
                  #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                  #X connect 3 0 2 1;\n#X connect 2 0 4 0;\n#X connect 2 0 5 0;\n\
                  #X connect 2 0 6 0;\n#X connect 6 0 7 0;\n#X connect 4 0 8 0;\n\
                  #X connect 5 0 9 0;\n#X connect 7 0 9 0;\n#X connect 8 0 10 0;\n\
                  #X connect 9 0 10 1;\n";

    fn busy_module<'c>(ctx: &'c Context) -> Module<'c> {
        let patch = pdparse::parse_patch(BUSY_PD).unwrap();
        crate::build_ctx_module_from_graph_seeded(ctx, "m", &patch, None).unwrap()
    }

    fn selects(m: &Module) -> usize {
        m.get_functions()
            .flat_map(|f| f.get_basic_blocks())
            .flat_map(|b| b.get_instructions())
            .filter(|i| i.get_opcode() == InstructionOpcode::Select)
            .count()
    }

    /// The re-roll replaces every search chain by a call of the loop and keeps the module valid;
    /// running it again finds nothing.
    #[test]
    fn reroll_replaces_search_chains() {
        let ctx = Context::create();
        let m = delay_module(&ctx);
        let before = selects(&m);
        let n = reroll_searches(&m, 2);
        assert!(n >= 2, "a delay's slot and node searches ({} chains)", n);
        assert!(m.verify().is_ok(), "{}", m.verify().unwrap_err());
        assert!(m.get_function(FIRST_FREE).is_some());
        assert!(selects(&m) < before);
        assert_eq!(reroll_searches(&m, 2), 0);
    }

    /// The re-rolled loop returns what the chain did: the lowest index with a negative word, else
    /// `n` (run on the host JIT over every pattern of 4 words).
    #[test]
    fn first_free_matches_the_chain() {
        init_all_targets();
        let ctx = Context::create();
        let m = ctx.create_module("ff");
        let f = first_free(&m);
        assert!(f.verify(true));
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .unwrap();
        type Ff = unsafe extern "C" fn(*const i32, i32, i32) -> i32;
        let ff = unsafe { ee.get_function::<Ff>(FIRST_FREE) }.unwrap();
        for bits in 0..16u32 {
            let words: Vec<i32> = (0..6)
                .map(|i| {
                    if i >= 2 && bits >> (i - 2) & 1 == 1 {
                        -1
                    } else {
                        7
                    }
                })
                .collect();
            let want = (0..4).find(|&k| words[2 + k] < 0).map_or(4, |k| k as i32);
            assert_eq!(
                unsafe { ff.call(words.as_ptr(), 2, 4) },
                want,
                "{:?}",
                words
            );
        }
    }

    /// [`BUSY_PD`]: render the patch on the host JIT at -O2 with and without the re-roll (every
    /// chain, the 8-slot ones too) and compare every output sample and the whole context after
    /// every block.
    #[test]
    fn reroll_keeps_output_and_state() {
        let render = |reroll: bool| -> (Vec<u8>, Vec<f32>) {
            let ctx = Context::create();
            let m = busy_module(&ctx);
            let tm = host_tm();
            m.set_triple(&tm.get_triple());
            m.set_data_layout(&tm.get_target_data().get_data_layout());
            if reroll {
                assert!(reroll_searches(&m, 2) >= 2);
            }
            m.run_passes(pipeline(2).unwrap(), &tm, PassBuilderOptions::create())
                .unwrap();
            assert!(m.verify().is_ok());
            let ee = m
                .create_jit_execution_engine(OptimizationLevel::None)
                .unwrap();
            type SizeFn = unsafe extern "C" fn() -> i32;
            type InitFn = unsafe extern "C" fn(*mut u8, f64);
            type ProcFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);
            let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
            let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
            let proc_ = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.unwrap();
            let sz = unsafe { size.call() } as usize;
            let mut cb = vec![0u128; sz.div_ceil(16)];
            let cp = cb.as_mut_ptr() as *mut u8;
            unsafe { init.call(cp, 48000.0) };
            let (mut states, mut outs) = (Vec::new(), Vec::new());
            for n in [64, 37, 64, 100, 1, 64].iter().cycle().take(300) {
                let mut out = vec![0f32; 2 * n];
                unsafe { proc_.call(cp, out.as_mut_ptr(), *n as i32) };
                outs.extend_from_slice(&out);
                states.extend_from_slice(unsafe { std::slice::from_raw_parts(cp, sz) });
            }
            (states, outs)
        };
        let (a, b) = (render(false), render(true));
        assert!(a == b, "the re-roll moved the output or the context");
        // The events fire: the output takes many values (a constant trace proves nothing).
        let mut seen: Vec<f32> = a.1.clone();
        seen.sort_by(f32::total_cmp);
        seen.dedup();
        assert!(seen.len() > 20, "{} distinct samples", seen.len());
    }

    /// `run` re-rolls only chains of [`REROLL_MIN`] or more: [`BUSY_PD`]'s node searches (33), not
    /// its 8-slot searches.
    #[test]
    fn reroll_skips_short_chains() {
        let ctx = Context::create();
        let (all, long) = (
            reroll_searches(&busy_module(&ctx), 2),
            reroll_searches(&busy_module(&ctx), REROLL_MIN),
        );
        assert!(long > 0 && long < all, "{} of {}", long, all);
        assert_eq!(all, 2 * long, "one slot and one node search per schedule");
    }

    /// On thumbv7em `run` re-rolls the searches (fewer selects after -O2) and keeps the queue's
    /// render function out of line; on the host and wasm32 it leaves the module as the pipeline
    /// alone does (the IR is master's).
    #[test]
    fn reroll_runs_on_arm_only() {
        let ctx = Context::create();
        for (tm, want) in [
            (host_tm(), false),
            (tm_for("wasm32-unknown-unknown", "generic", ""), false),
            (
                tm_for(crate::ARM_TRIPLE, crate::ARM_CPU, crate::ARM_FEATURES),
                true,
            ),
        ] {
            let [m, plain] = [busy_module(&ctx), busy_module(&ctx)];
            for x in [&m, &plain] {
                x.set_triple(&tm.get_triple());
                x.set_data_layout(&tm.get_target_data().get_data_layout());
            }
            run(&m, &tm, 2).unwrap();
            plain
                .run_passes(pipeline(2).unwrap(), &tm, PassBuilderOptions::create())
                .unwrap();
            assert!(m.verify().is_ok());
            let (ir, ir_plain) = (
                m.print_to_string().to_string(),
                plain.print_to_string().to_string(),
            );
            if want {
                assert!(selects(&m) < selects(&plain), "{:?}", tm.get_triple());
                let kind = inkwell::attributes::Attribute::get_named_enum_kind_id("noinline");
                let q = m
                    .get_function(QUEUE_RUN)
                    .expect("the queue's render stays a function");
                assert!(q
                    .get_enum_attribute(inkwell::attributes::AttributeLoc::Function, kind)
                    .is_some());
            } else {
                assert_eq!(ir, ir_plain, "{:?}", tm.get_triple());
            }
        }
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
