#!/bin/sh
# Print LLVM's default<O1|O2|O3> pipelines and the -Os one (the text `opt -print-pipeline-passes` writes;
# the same for x86-64, wasm32 and thumbv7em on LLVM 23.1.4) with pdlang's two simplifycfg changes, one per
# line, in the order O1, O2, O3, Os:
#   * keep-loops for every simplifycfg (LLVM's late one has no-keep-loops: it merged the run-time control queue's
#     outer loop header into its scan loop, FascinationMachineI 64 -> 95 ns/sample);
#   * no-speculate-blocks for every simplifycfg (it turns the queue scan's rarely-taken "earliest event so far"
#     branch into selects: a loop-carried compare + cmov chain, FascinationMachineIII libpd mode 106 -> 212).
# LLVM 23 has no default<Os> (opt: "The optimization level "Os" is no longer supported. Use O2 in conjunction
# with the optsize attribute instead"): clang's -Os runs default<O2>'s text and marks every function optsize,
# so the Os line is default<O2>'s.
# Run inside the pinned image (needs opt). Each of crates/pdlang-codegen/src/midend.rs's PIPELINE_O1..O3 /
# PIPELINE_OS is its line of this output with `slp-vectorizer,` removed (pipelines.txt holds the output; a unit
# test checks both); update them (and re-run the bench) on an LLVM change.
#   sh crates/pdlang-codegen/testdata/midend-cycle113/gen_pipelines.sh <any.ll>
I=$1
for n in 1 2 3 2; do
  opt -passes="default<O$n>" -print-pipeline-passes -disable-output "$I" |
    sed -e 's/,verify$//' -e 's/no-keep-loops/keep-loops/g' -e 's/;speculate-blocks;/;no-speculate-blocks;/g'
done
