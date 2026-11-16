#!/usr/bin/env bash
# ci/gate.sh <tier> [args...]  -- run `ci/run.sh <tier> [args...]` with its full
# log under $KIROCREW_SCRATCH and print only a summary (ci/logsum.py).
# Run it from the root of the tree you are gating (your worktree), like ci/run.sh.
#   ci/gate.sh quick
#   ci/gate.sh full
#   ci/gate.sh plib --only <patch-name>
#   ci/gate.sh sweep-err
#   ci/gate.sh pdcheck            (pd-mode crash check; its crashes are listed in the summary)
# Exit code = ci/run.sh's. Read more of the log only when the summary points at
# something: `grep -n <pattern> <log> | head` or `sed -n A,Bp <log>`, never `cat`.
set -u
# 10km's gate sets SCRATCH_DIR, the session's scratch directory.
: "${KIROCREW_SCRATCH:=${SCRATCH_DIR:?set SCRATCH_DIR (this session scratch dir)}}"
export KIROCREW_SCRATCH
[ $# -ge 1 ] || { sed -n 2,11p "$0"; exit 2; }
here="$(cd "$(dirname "$0")" && pwd)"
tier="$1"
mkdir -p "$KIROCREW_SCRATCH/logs"
# Cycle 157: the worktree's name and this shell's PID make the name unique per run, as in ci/test.sh
# (two runs of one tier started in the same second in one scratch overwrote each other's log).
log="$KIROCREW_SCRATCH/logs/gate-$tier-$(date -u +%Y%m%dT%H%M%S)-$(basename "$(cd "$here/.." && pwd)")-$$.log"
bash "$here/run.sh" "$@" > "$log" 2>&1
rc=$?
python3 "$here/logsum.py" "$log"
echo "EXIT=$rc  full log: $log"
exit $rc
