#!/bin/bash
# compare-bin (the base's debug build, from a DETACHED worktree under scratch) vs a branch's debug build on the three
# corpora (corpus-errors = the base's byte copy corpus-errors.master75.txt) + the rc scan. Run INSIDE the image from
# the worktree root:
#   bash crates/pdlang-control/testdata/fm11-cycle75/compare_bin.sh <BASE_SRC_DIR> <NEW_BIN> <SCRATCH> <TAG>
# Logs: logs/compare_bin<TAG>_*.log, rcscan<TAG>.log beside this script.
BASE_SRC=$1; NEW=$2; S=$3; TAG=${4:-1}
E=crates/pdlang-control/testdata/fm11-cycle75
mkdir -p "$E/logs" "$S"
( cd "$BASE_SRC/Project" && CARGO_TARGET_DIR="$S/base_target" cargo build >/dev/null 2>&1 ) || { echo "base build FAILED"; exit 3; }
BASE="$S/base_target/debug/pdlang"
echo "base $(git -C "$BASE_SRC" rev-parse HEAD) dirty=$(git -C "$BASE_SRC" status --short | wc -l)"
for c in harness/corpus.txt $E/corpus-errors.master75.txt harness/corpus-negative.txt; do
  b=$(basename "$c")
  python3 harness/sweep.py --bin "$NEW" --compare-bin "$BASE" --corpus "$c" --jobs 8 --out "$S/cmp${TAG}_$b" \
    > "$E/logs/compare_bin${TAG}_$b.log" 2>&1
  echo "$b rc=$? :: $(grep -E '^patches=' "$E/logs/compare_bin${TAG}_$b.log")"
done
python3 harness/testdata/paramsig-cycle59/rcscan.py "$BASE" "$NEW" "$S" > "$E/logs/rcscan${TAG}.log" 2>&1
echo "rcscan rc=$? :: $(tail -1 "$E/logs/rcscan${TAG}.log")"
