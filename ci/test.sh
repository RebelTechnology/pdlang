#!/usr/bin/env bash
# ci/test.sh [cargo test args...]  -- run `cargo test` inside the pinned container
# and print only what matters: compile errors, each failing test with its panic
# message and location, and the `test result:` lines. The full log is kept under
# $SCRATCH_DIR/logs/. Run it from the root of your worktree.
#   ci/test.sh                          # the whole unit-test suite
#   ci/test.sh qin_cycle100             # tests whose name contains the filter
#   ci/test.sh qin_cycle100 pdtree      # tests whose name contains either filter, in one cargo run
#   ci/test.sh --lib control::queue     # the library's tests under a path
#   ci/test.sh -p pdlang-front pdtree   # cargo options keep their values; the rest are filters
#   ci/test.sh -- --ignored pdtree      # args after -- go to the test binary
# cargo takes one test-name filter, so the filters (each word before `--` that is not a cargo
# option or an option's value) go after `--`, where the test binary takes any number and runs
# the tests matching any of them: `cargo test [options] -- <filters> [args after your --]`.
# The words after your `--` that are not libtest options or their values are filters too.
# Exit code = cargo's, except that a filter matching no test prints `error: no test matched
# '<filter>' ...` (one line per such filter) and exits 4 when cargo itself exited 0: a filter
# matches when the log has a `test <name> ... ok|FAILED` line whose name holds it (a run with no
# such lines whose `test result:` lines passed a test, `--quiet` or `--format terse`, is a pass);
# with no filter, a run of 0 tests prints `error: no test matched '<args>'` and exits 4.
# Much faster than `ci/gate.sh quick` (no fmt, clippy or harness self-tests); run
# `ci/gate.sh quick` before you report done.
set -u
# 10km's gate sets SCRATCH_DIR, the session's scratch directory.
: "${SCRATCH_DIR:?set SCRATCH_DIR (this session scratch dir)}"
export SCRATCH_DIR
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$SCRATCH_DIR/pdlang_cargo_target}"
here="$(cd "$(dirname "$0")" && pwd)"

# Split the arguments: cargo's options (with the value of each one that takes one), the filters,
# and the test binary's own arguments after `--`.
args="$*"
opts=()
filters=()
binargs=()
while [ $# -gt 0 ]; do
  case "$1" in
    --) shift; break ;;
    -p|--package|--exclude|-F|--features|--test|--bench|--bin|--example|-j|--jobs|--target|\
    --target-dir|--manifest-path|--profile|--color|--message-format|-Z|--config|--lockfile-path)
      opts+=("$1"); [ $# -gt 1 ] && opts+=("$2") && shift ;;
    -*) opts+=("$1") ;;
    *) filters+=("$1") ;;
  esac
  shift
done
while [ $# -gt 0 ]; do
  case "$1" in
    --skip|--test-threads|--format|--color|--logfile|-Z|--shuffle-seed)
      binargs+=("$1"); [ $# -gt 1 ] && binargs+=("$2") && shift ;;
    -*) binargs+=("$1") ;;
    *) filters+=("$1") ;;
  esac
  shift
done

mkdir -p "$SCRATCH_DIR/logs"
# The worktree's name and this shell's PID make the log name unique per run, so two runs
# started in the same second in one scratch do not share a log.
log="$SCRATCH_DIR/logs/test-$(date -u +%Y%m%dT%H%M%S)-$(basename "$(cd "$here/.." && pwd)")-$$.log"
bash "$here/container.sh" run bash -c 'cargo test "$@"' cargo-test \
  ${opts[@]+"${opts[@]}"} -- ${filters[@]+"${filters[@]}"} ${binargs[@]+"${binargs[@]}"} > "$log" 2>&1
rc=$?
python3 "$here/logsum.py" "$log" --max 40 --drop-empty-results
# the names of the tests that ran, one per line
ran="$log.ran"
sed -n 's/^test \(.*\) \.\.\. \(ok\|FAILED\)$/\1/p' "$log" > "$ran"
passed=0
grep -qE "test result: .* [1-9][0-9]* passed" "$log" && passed=1
if [ $rc -eq 0 ] && [ ${#filters[@]} -gt 0 ] && { [ -s "$ran" ] || [ $passed -eq 0 ]; }; then
  # each filter must have run a test: a filter that matches nothing is a typo, not a pass
  for f in "${filters[@]}"; do
    if ! grep -qF -- "$f" "$ran"; then
      echo "error: no test matched '$f' (0 run): check the filter"
      rc=4
    fi
  done
elif [ $rc -eq 0 ] && [ -n "$args" ] && [ $passed -eq 0 ]; then
  # a run of 0 tests is not a pass
  echo "error: no test matched '$args' (0 run): check the filter"
  rc=4
fi
echo "EXIT=$rc  full log: $log"
exit $rc
