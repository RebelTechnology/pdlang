#!/bin/bash
# cycle 84 (w1-dac): the batch-14 dac~ forms that are not MATCH (da05 da06 da07 da08 da09 da10 da11 da14 da16 da19),
# master's vs this branch's pdlang (rc + diagnostic of render-emit-ctx). Inside the image, from the worktree root:
#   bash crates/pdlang-codegen/testdata/dac-cycle84/dac_refused_forms.sh <BASE_BIN> <NEW_BIN> <SCRATCH>
set -u
BASE=$1; NEW=$2; S=$3
mkdir -p "$S/drf"
for f in da05 da06 da07 da08 da09 da10 da11 da14 da16 da19; do
  p=harness/forms/probes/f83_$f.pd
  for side in master:$BASE new:$NEW; do
    n=${side%%:*}; b=${side#*:}
    "$b" render-emit-ctx "$p" "$S/drf/x.o" > "$S/drf/out.txt" 2>&1
    rc=$?
    echo "$f $n rc=$rc :: $(grep -E 'GRAPH LOWERING' "$S/drf/out.txt" | head -1)"
  done
done
