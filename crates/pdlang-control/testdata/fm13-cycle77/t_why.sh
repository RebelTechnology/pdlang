#!/bin/bash
# MEASUREMENT ONLY. Why Rule T refuses (or admits) a delay, through the diagnostic t_why.patch (never
# committed to the source; applied to a DETACHED scratch worktree):
# Rule T's first failing condition per call, and every target-0 `If` around a delay write / Sched with its operand's
# pass-2 interval and the walk's decision.
# Run INSIDE the image from this worktree root:
#   bash crates/pdlang-control/testdata/fm13-cycle77/t_why.sh <WHY_BIN> <SCRATCH>
# Output: stdout.
set -u
B=$1; S=$2
E=crates/pdlang-control/testdata/fm13-cycle77
FM=${PDLANG_FM_SRC:-/work/crew/workspace/owl-patch-repos/FascinationMachine}
mkdir -p "$S"
for pd in "$FM/FascinationMachineII.pd" "$E"/probes/*.pd; do
  st=$(basename "$pd" .pd)
  PDLANG_ASSUME_PARAM_RANGE=1 PDLANG_T_WHY=1 "$B" render-emit-ctx "$pd" "$S/why_$st.o" > "$S/why_$st.log" 2>&1
  echo "== $st (switch ON) rc=$?"
  grep '^TWHY' "$S/why_$st.log"
done
