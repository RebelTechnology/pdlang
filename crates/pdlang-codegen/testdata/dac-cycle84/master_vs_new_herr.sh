#!/bin/bash
# cycle 84 (w1-dac): what master's and this branch's pdlang say about the 3 new corpus-errors rows (the only
# compare-bin differences): rc + stderr of render-emit-ctx. Inside the image, from the worktree root:
#   bash crates/pdlang-codegen/testdata/dac-cycle84/master_vs_new_herr.sh <BASE_BIN> <NEW_BIN> <SCRATCH>
set -u
BASE=$1; NEW=$2; S=$3
mkdir -p "$S/mvn"
for p in crates/pdlang-codegen/testdata/dac-cycle84/herr/*.pd; do
  for side in master:$BASE new:$NEW; do
    n=${side%%:*}; b=${side#*:}
    "$b" render-emit-ctx "$p" "$S/mvn/x.o" > "$S/mvn/out.txt" 2>&1
    rc=$?
    echo "$(basename "$p") $n rc=$rc :: $(grep -E 'GRAPH LOWERING|error|wrote|emitted' "$S/mvn/out.txt" | head -3 | tr '\n' ' ')"
  done
done
