#!/bin/bash
# cycle 85 (w1-init): compare-bin -- master cbf17b0's debug pdlang (BASE_BIN, built once from a DETACHED scratch
# worktree of master, removed after the comparisons) vs this branch's debug pdlang (built here), on harness/corpus.txt,
# harness/corpus-errors.txt, harness/corpus-negative.txt (sweep.py --compare-bin: .o + .ll byte identity on the emit
# subcommands, refusals by rc + diagnostic text) + the rc scan over hvcc tests/pd/** (paramsig-cycle59/rcscan.py,
# read-only). The method of crates/pdlang-codegen/testdata/dac-cycle84/compare_bin84.sh. Run INSIDE the image from the worktree root:
#   bash crates/pdlang-codegen/testdata/init-cycle85/compare_bin85.sh <BASE_BIN> <SCRATCH>
set -u
BASE=$1; S=$2
E=crates/pdlang-codegen/testdata/init-cycle85
mkdir -p "$E/logs" "$S"
unset PDLANG_ASSUME_PARAM_RANGE
( cd Project && CARGO_TARGET_DIR="$S/target_new" cargo build -q ) || { echo "new build failed"; exit 1; }
NEW="$S/target_new/debug/pdlang"
echo "base $BASE | new $NEW ($(git rev-parse --short HEAD 2>/dev/null || echo '?'))"
sha256sum "$BASE" "$NEW"
for c in harness/corpus.txt harness/corpus-errors.txt harness/corpus-negative.txt; do
  b=$(basename "$c")
  python3 harness/sweep.py --bin "$NEW" --compare-bin "$BASE" --corpus "$c" --jobs 8 --out "$S/cmp_$b" \
    > "$E/logs/compare_bin_$b.log" 2>&1
  echo "$b rc=$? :: $(grep -E '^patches=' "$E/logs/compare_bin_$b.log")"
done
python3 harness/testdata/paramsig-cycle59/rcscan.py "$BASE" "$NEW" "$S/rc" > "$E/logs/rcscan.log" 2>&1
echo "rcscan rc=$? :: $(tail -1 "$E/logs/rcscan.log")"
