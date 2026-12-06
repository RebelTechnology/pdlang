#!/bin/bash
# cycle 75 (w1-fm11): MEASUREMENT ONLY. What the run-time queue's pending proof sees for FascinationMachine II's two
# `pipe`s and for pi22, on a given source tree (master 3ae8fe1 = the cycle-75 base, or this branch), through the
# diagnostic qproof.patch (never committed to Project/src): per delay its Sched / SetMs / SetSamples / Flush / Clear
# per target, the If-tree that leads to each Sched of the listed delays, the gate cells of those Ifs with every Store
# into them, and the Let chain of every delay write.
# Run INSIDE the image from this worktree root (SCRATCH_DIR = own scratch):
#   bash crates/pdlang-control/testdata/fm11-cycle75/baseline.sh <SRC_TREE> <SCRATCH> <TAG>
# <SRC_TREE> is a DETACHED worktree under <SCRATCH> with qproof.patch applied (git apply), built here into
# <SCRATCH>/diag_target_<TAG>. Logs: 35ea9b65:harness/evidence/fm11-cycle75/logs/qproof_<TAG>_*.log
set -u
SRC=$1; S=$2; TAG=$3
E=crates/pdlang-control/testdata/fm11-cycle75
FM=${PDLANG_FM_SRC:-/work/crew/workspace/owl-patch-repos/FascinationMachine}
( cd "$SRC/Project" && CARGO_TARGET_DIR="$S/diag_target_$TAG" cargo build 2>&1 | tail -1 ) || { echo "diag build FAILED"; exit 3; }
B="$S/diag_target_$TAG/debug/pdlang"
echo "src $(git -C "$SRC" rev-parse HEAD) + qproof.patch"
# II: the delays of both pipes (d1 = swinger4 #1's pipe, d2 = #2's) and the del feeding pipe #2 (d7).
PDLANG_QPROOF=1,2,7 "$B" dev queue-diag "$FM/FascinationMachineII.pd" > "$E/logs/qproof_${TAG}_II.log" 2>&1
echo "II rc=$? :: $(grep '^queue:' "$E/logs/qproof_${TAG}_II.log" | cut -c1-200)"
# pi22 (B82): its queue-path view (the real compile takes the TIMED static path, see design.txt).
PDLANG_QPROOF=0 "$B" dev queue-diag crates/pdlang-control/testdata/forms-probes/probes/f72_pi22.pd > "$E/logs/qproof_${TAG}_pi22.log" 2>&1
echo "pi22 queue-diag rc=$? :: $(grep '^queue:' "$E/logs/qproof_${TAG}_pi22.log" | cut -c1-200)"
"$B" render-emit-ctx crates/pdlang-control/testdata/forms-probes/probes/f72_pi22.pd "$S/pi22_$TAG.o" > "$E/logs/emit_${TAG}_pi22.log" 2>&1
echo "pi22 render-emit-ctx rc=$? :: $(tail -1 "$E/logs/emit_${TAG}_pi22.log" | cut -c1-300)"
