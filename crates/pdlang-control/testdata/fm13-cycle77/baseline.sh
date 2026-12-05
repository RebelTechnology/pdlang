#!/bin/bash
# cycle 77 (w1-fm13): BASELINE / per-step measurement. What a pdlang binary does with FascinationMachine II (three emits,
# switch OFF and ON) and with this cycle's probes (render-emit-ctx, OFF and ON).
# Run INSIDE the image from this worktree root:
#   bash crates/pdlang-control/testdata/fm13-cycle77/baseline.sh <BIN> <SCRATCH> <TAG>
# Per-emit logs go to <SCRATCH>/base_<TAG>/ (an accepted emit's log is the whole LLVM IR); only stdout is kept
# (committed as logs/baseline_<TAG>.log).
set -u
B=$1; S=$2; TAG=$3
E=crates/pdlang-control/testdata/fm13-cycle77
FM=${PDLANG_FM_SRC:-/work/crew/workspace/owl-patch-repos/FascinationMachine}
L=$S/base_$TAG
mkdir -p "$L"
echo "bin $B"
for mode in off on; do
  if [ $mode = on ]; then export PDLANG_ASSUME_PARAM_RANGE=1; else unset PDLANG_ASSUME_PARAM_RANGE; fi
  for sub in render-emit-ctx render-emit-ctx-wasm render-emit-ctx-arm; do
    "$B" "$sub" "$FM/FascinationMachineII.pd" "$S/II_${TAG}_${mode}_$sub.o" > "$L/II_${mode}_$sub.log" 2>&1
    rc=$?
    echo "[$mode] II $sub rc=$rc :: $(tail -1 "$L/II_${mode}_$sub.log" | grep -o 'queue refuses it: .*' | cut -c1-220)"
  done
  for pd in "$E"/probes/*.pd; do
    [ -f "$pd" ] || continue
    st=$(basename "$pd" .pd)
    "$B" render-emit-ctx "$pd" "$S/${st}_${TAG}_$mode.o" > "$L/${st}_$mode.log" 2>&1
    rc=$?
    echo "[$mode] $st render-emit-ctx rc=$rc :: $(tail -1 "$L/${st}_$mode.log" | grep -o 'control: .*' | sed 's/.*queue refuses it: //' | cut -c1-220)"
  done
done
unset PDLANG_ASSUME_PARAM_RANGE
