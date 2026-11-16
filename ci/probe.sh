#!/usr/bin/env bash
# ci/probe.sh <rows-file | patch.pd>... [-- sweep.py args...]
# Build pdlang (debug, inside the pinned container) and run harness/sweep.py on
# just these rows: pdlang vs hvcc, native + wasm, N=1 / emcc N=1 (the reference
# store makes repeat runs fast). A rows file uses harness/corpus.txt's line
# format; a .pd argument becomes one row named after its stem.
#   ci/probe.sh harness/testdata/mytask/rows.txt
#   ci/probe.sh my_probe.pd other.pd
#   ci/probe.sh rows.txt -- --no-emcc
# Prints the build errors (if any) and the result rows; the full log and
# sweep's output dir are under $KIROCREW_SCRATCH/probe-<time>.
set -u
# 10km's gate sets SCRATCH_DIR, the session's scratch directory.
: "${KIROCREW_SCRATCH:=${SCRATCH_DIR:?set SCRATCH_DIR (this session scratch dir)}}"
export KIROCREW_SCRATCH
[ $# -ge 1 ] || { sed -n 2,12p "$0"; exit 2; }
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$KIROCREW_SCRATCH/pdlang_cargo_target}"
out="$KIROCREW_SCRATCH/probe-$(date -u +%Y%m%dT%H%M%S)"
mkdir -p "$out"
rows="$out/rows.txt"
extra=()
while [ $# -gt 0 ]; do
  case "$1" in
    --) shift; extra=("$@"); break ;;
    *.pd) echo "$1" >> "$rows" ;;
    *) cat "$1" >> "$rows" ;;
  esac
  shift
done
log="$out/probe.log"
bash ci/container.sh run bash -c '
  ulimit -c 0
  cargo build -q || exit 3
  python3 harness/sweep.py --bin "$CARGO_TARGET_DIR/debug/pdlang" --corpus "$0" \
    --n 1 --emcc-n 1 --jobs 4 --out "$1/sweep" "${@:2}"
' "$rows" "$out" ${extra[@]+"${extra[@]}"} > "$log" 2>&1
rc=$?
if [ $rc -eq 3 ]; then
  python3 ci/logsum.py "$log"
  echo "BUILD FAILED  full log: $log"
  exit 3
fi
# the result table: one line per row (name + verdict + scores), then the verdict lines
grep -E "^[A-Za-z0-9_@./-]+ +(ok|fail|FAIL|ERR|error|mismatch|MISMATCH|crash) " "$log" | cut -c1-160 | head -60
grep -E "SWEEP (PASS|FAIL)|^error|Traceback" "$log" | head -10
echo "EXIT=$rc  full log: $log"
exit $rc
