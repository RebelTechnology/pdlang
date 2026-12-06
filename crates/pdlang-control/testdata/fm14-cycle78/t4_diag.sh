#!/bin/bash
# MEASUREMENT ONLY. The FULL flat bodies of every queue target that schedules FascinationMachine II's
# refused delay (pipe #2) or its feeder (phoreo's `del`, d7), or that d7 dispatches, through the diagnostic t4_diag.patch
# (never committed to the source; applied to a DETACHED scratch worktree), plus every target that stores a cell d7's
# bodies load. Switch ON (Rule T is where it is).
# Run INSIDE the image from this worktree root:
#   bash crates/pdlang-control/testdata/fm14-cycle78/t4_diag.sh <DIAG_BIN> <SCRATCH>
# Output: stdout.
set -u
B=$1; S=$2
FM=${PDLANG_FM_SRC:-/work/crew/workspace/owl-patch-repos/FascinationMachine}
mkdir -p "$S"
PDLANG_ASSUME_PARAM_RANGE=1 PDLANG_T4_DIAG=1 "$B" render-emit-ctx "$FM/FascinationMachineII.pd" "$S/t4diag_II.o" > "$S/t4diag_II.log" 2>&1
echo "== FascinationMachineII (switch ON, diagnostic build) rc=$?"
grep -E '^T4DIAG' "$S/t4diag_II.log"
tail -1 "$S/t4diag_II.log" | grep -o 'queue refuses it: .*' | cut -c1-220
