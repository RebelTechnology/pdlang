#!/bin/bash
# cycle 77 (w1-fm13): MEASUREMENT ONLY. The queue program of FascinationMachine II's refused delay as the pending proof
# sees it, through the diagnostic t_diag.patch (never committed to Project/src; applied to a DETACHED scratch worktree
# of master e39e987): the delays that feed the refused delay (transitively, 3 levels), the cells their delay writes
# load, every statement of every body that touches them (Ifs with their condition's definition chain), and target 0's
# top level up to the first statement that schedules the feeder, with the init of every cell it loads.
# Run INSIDE the image from this worktree root:
#   bash crates/pdlang-control/testdata/fm13-cycle77/t_diag.sh <DIAG_BIN> <SCRATCH>
# Output: stdout (committed as logs/t_diag_II.log).
set -u
B=$1; S=$2
FM=${PDLANG_FM_SRC:-/work/crew/workspace/owl-patch-repos/FascinationMachine}
mkdir -p "$S"
PDLANG_ASSUME_PARAM_RANGE=1 PDLANG_T_DIAG=1 "$B" render-emit-ctx "$FM/FascinationMachineII.pd" "$S/tdiag_II.o" > "$S/tdiag_II.log" 2>&1
echo "== FascinationMachineII (switch ON, diagnostic build) rc=$?"
grep -E '^(TDIAG|T0DIAG)' "$S/tdiag_II.log"
tail -1 "$S/tdiag_II.log" | grep -o 'queue refuses it: .*' | cut -c1-220
