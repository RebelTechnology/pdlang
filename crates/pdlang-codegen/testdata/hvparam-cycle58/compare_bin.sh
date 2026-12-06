#!/bin/bash
# Cycle 58 (w1-hvparam): compare-bin (master 7d127c4 debug, built in a temporary detached worktree, vs this branch's
# debug) on the three corpora (corpus-errors = master's version) + the rc scan over hvcc tests/pd/**.
# Run INSIDE the image from the repo root: bash crates/pdlang-codegen/testdata/hvparam-cycle58/compare_bin.sh <BASE> <NEW> <SCRATCH>
BASE=$1; NEW=$2; S=$3
E=crates/pdlang-codegen/testdata/hvparam-cycle58
for c in harness/corpus.txt $E/corpus-errors.master58.txt harness/corpus-negative.txt; do
  b=$(basename "$c")
  python3 harness/sweep.py --bin "$NEW" --compare-bin "$BASE" --corpus "$c" --jobs 8 --out "$S/cmp_$b" \
    > "$E/logs/compare_bin_vs_7d127c4_$b.log" 2>&1
  echo "$b rc=$? :: $(grep -E '^patches=' "$E/logs/compare_bin_vs_7d127c4_$b.log")"
done
python3 $E/rcscan.py "$BASE" "$NEW" "$S" > "$E/logs/rcscan.log" 2>&1
echo "rcscan rc=$? :: $(tail -1 "$E/logs/rcscan.log")"
