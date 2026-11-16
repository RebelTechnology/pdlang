#!/usr/bin/env bash
# ci/gate.sh <tier> [args...]  -- run `ci/run.sh <tier> [args...]` with its full
# log under $SCRATCH_DIR and print only a summary (ci/logsum.py).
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
: "${SCRATCH_DIR:=${SCRATCH_DIR:?set SCRATCH_DIR (this session scratch dir)}}"
export SCRATCH_DIR
[ $# -ge 1 ] || { sed -n 2,11p "$0"; exit 2; }
here="$(cd "$(dirname "$0")" && pwd)"
tier="$1"
mkdir -p "$SCRATCH_DIR/logs"
# The worktree's name and this shell's PID make the log name unique per run, as in ci/test.sh,
# so two runs of one tier started in the same second in one scratch do not share a log.
log="$SCRATCH_DIR/logs/gate-$tier-$(date -u +%Y%m%dT%H%M%S)-$(basename "$(cd "$here/.." && pwd)")-$$.log"
bash "$here/run.sh" "$@" > "$log" 2>&1
rc=$?
python3 "$here/logsum.py" "$log"
echo "EXIT=$rc  full log: $log"
exit $rc
