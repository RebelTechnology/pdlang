#!/usr/bin/env bash
# ci/test.sh [cargo test args...]  -- run `cargo test` inside the pinned container
# and print only what matters: compile errors, each failing test with its panic
# message and location, and the `test result:` lines. The full log is kept under
# $KIROCREW_SCRATCH/logs/. Run it from the root of your worktree.
#   ci/test.sh                          # the whole unit-test suite
#   ci/test.sh qin_cycle100             # tests whose name contains the filter
#   ci/test.sh --lib control::queue     # the library's tests under a path
#   ci/test.sh -- --ignored pdtree      # args after -- go to the test binary
# Exit code = cargo's, except that a filter matching no test (no `test result:`
# line with a non-zero `passed` count) prints `error: no test matched ...` and
# exits 4 (cycle 157) when cargo itself exited 0. Much faster than `ci/gate.sh quick` (no fmt, clippy or
# harness self-tests); run `ci/gate.sh quick` before you report done.
set -u
# 10km's gate sets SCRATCH_DIR, the session's scratch directory.
: "${KIROCREW_SCRATCH:=${SCRATCH_DIR:?set SCRATCH_DIR (this session scratch dir)}}"
export KIROCREW_SCRATCH
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$KIROCREW_SCRATCH/pdlang_cargo_target}"
here="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$KIROCREW_SCRATCH/logs"
# Cycle 144: the worktree's name and this shell's PID make the name unique per run (two runs started in
# the same second in one scratch overwrote each other's log in cycle 143).
log="$KIROCREW_SCRATCH/logs/test-$(date -u +%Y%m%dT%H%M%S)-$(basename "$(cd "$here/.." && pwd)")-$$.log"
bash "$here/container.sh" run bash -c 'cargo test "$@"' cargo-test "$@" > "$log" 2>&1
rc=$?
python3 "$here/logsum.py" "$log" --max 40
if [ $rc -eq 0 ] && [ $# -gt 0 ] && ! grep -qE "test result: .* [1-9][0-9]* passed" "$log"; then
  # Cycle 157: a 0-test run is not a pass (cycle 156 read the old note as one).
  echo "error: no test matched '$*' (0 run): check the filter"
  rc=4
fi
echo "EXIT=$rc  full log: $log"
exit $rc
