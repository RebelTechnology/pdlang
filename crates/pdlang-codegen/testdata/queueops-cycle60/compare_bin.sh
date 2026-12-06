#!/bin/bash
# Cycle 60 (w1-queueops): compare-bin (master f2a3ad7 debug, built in a temporary detached worktree, vs this branch's
# debug) on the three corpora (corpus-errors = master's version, copied as corpus-errors.master60.txt) + the rc scan
# over hvcc tests/pd/** (paramsig-cycle59/rcscan.py, unchanged).
# Run INSIDE the image from the repo root: bash crates/pdlang-codegen/testdata/queueops-cycle60/compare_bin.sh <BASE> <NEW> <SCRATCH>
BASE=$1; NEW=$2; S=$3
E=crates/pdlang-codegen/testdata/queueops-cycle60
mkdir -p "$E/logs"
for c in harness/corpus.txt $E/corpus-errors.master60.txt harness/corpus-negative.txt; do
  b=$(basename "$c")
  python3 harness/sweep.py --bin "$NEW" --compare-bin "$BASE" --corpus "$c" --jobs 8 --out "$S/cmp_$b" \
    > "$E/logs/compare_bin_vs_f2a3ad7_$b.log" 2>&1
  echo "$b rc=$? :: $(grep -E '^patches=' "$E/logs/compare_bin_vs_f2a3ad7_$b.log")"
done
python3 harness/testdata/paramsig-cycle59/rcscan.py "$BASE" "$NEW" "$S" > "$E/logs/rcscan.log" 2>&1
echo "rcscan rc=$? :: $(tail -1 "$E/logs/rcscan.log")"
