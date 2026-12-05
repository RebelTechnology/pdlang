#!/bin/bash
# cycle 71 (w1-fm7): compare-bin (debug master 614d017 = cycle-71 base, a DETACHED worktree under scratch) vs this
# branch's debug build on the three corpora (corpus-errors = master's byte copy corpus-errors.master71.txt, sha256
# 1faea297..) + the rc scan. Run INSIDE the image from the worktree root:
#   bash crates/pdlang-codegen/testdata/fm7-cycle71/compare_bin.sh <BASE_SRC_DIR> <NEW_BIN> <SCRATCH> <TAG>
BASE_SRC=$1; NEW=$2; S=$3; TAG=${4:-1}
E=crates/pdlang-codegen/testdata/fm7-cycle71
mkdir -p "$E/logs" "$S"
( cd "$BASE_SRC/Project" && CARGO_TARGET_DIR="$S/base_target" cargo build >/dev/null 2>&1 ) || { echo "base build FAILED"; exit 3; }
BASE="$S/base_target/debug/pdlang"
for c in harness/corpus.txt $E/corpus-errors.master71.txt harness/corpus-negative.txt; do
  b=$(basename "$c")
  python3 harness/sweep.py --bin "$NEW" --compare-bin "$BASE" --corpus "$c" --jobs 8 --out "$S/cmp${TAG}_$b" \
    > "$E/logs/compare_bin${TAG}_$b.log" 2>&1
  echo "$b rc=$? :: $(grep -E '^patches=' "$E/logs/compare_bin${TAG}_$b.log")"
done
python3 harness/testdata/paramsig-cycle59/rcscan.py "$BASE" "$NEW" "$S" > "$E/logs/rcscan${TAG}.log" 2>&1
echo "rcscan rc=$? :: $(tail -1 "$E/logs/rcscan${TAG}.log")"
