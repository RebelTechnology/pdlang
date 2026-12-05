#!/bin/bash
# cycle 78 (w1-fm14): MEASUREMENT ONLY -- n77's refusal diagnostic (the 6 files compare-bin `on` reports as differing)
# from master and from this branch, switch OFF and ON. Run INSIDE the image from this worktree root:
#   bash crates/pdlang-control/testdata/fm14-cycle78/diag_n77.sh <BASE_BIN> <NEW_BIN> <SCRATCH>   (stdout committed as logs/diag_n77.log)
set -u
B=$1; N=$2; S=$3
mkdir -p "$S"
pd=crates/pdlang-control/testdata/fm13-cycle77/probes/n77_pipe_feeder_no_clear.pd
for bin in "$B" "$N"; do
  for mode in off on; do
    if [ $mode = on ]; then export PDLANG_ASSUME_PARAM_RANGE=1; else unset PDLANG_ASSUME_PARAM_RANGE; fi
    "$bin" render-emit-ctx "$pd" "$S/n77.o" > "$S/n77.log" 2>&1
    rc=$?
    echo "[$bin $mode] rc=$rc :: $(grep -o 'control: .*' "$S/n77.log" | head -1 | cut -c1-300)"
  done
done
unset PDLANG_ASSUME_PARAM_RANGE
