#!/bin/bash
# cycle 78 (w1-fm14): compare-bin -- debug master c0590ae (built from a DETACHED worktree under scratch) vs this
# branch's debug build, on the three corpora (corpus-errors = master's byte copy corpus-errors.master78.txt) + the rc scan
# over hvcc tests/pd/** (fm13-cycle77/compare_bin.sh's shape, paramsig-cycle59/rcscan.py), logs in OUR evidence dir.
# Run INSIDE the image from the worktree root:
#   bash crates/pdlang-control/testdata/fm14-cycle78/compare_bin78.sh <BASE_BIN> <NEW_BIN> <SCRATCH> <TAG> [off|on|onon]
# off  = both without the switch (the default; expected: 0 differences).
# on   = the NEW binary with PDLANG_ASSUME_PARAM_RANGE=1, the base without it.
# onon = BOTH with the switch (master ON has Rules I and T: isolates T4).
# The switch wrappers are fm13-cycle77's pdlang_on.sh / pdlang_on_base.sh (read-only, unchanged).
BASE=$1; NEW=$2; S=$3; TAG=${4:-1}; MODE=${5:-off}
E=crates/pdlang-control/testdata/fm14-cycle78
W=crates/pdlang-control/testdata/fm13-cycle77
mkdir -p "$E/logs" "$S"
if [ "$MODE" = on ] || [ "$MODE" = onon ]; then
  export PDLANG_REAL_BIN="$NEW"
  NEW="$PWD/$W/pdlang_on.sh"
fi
if [ "$MODE" = onon ]; then
  export PDLANG_REAL_BASE="$BASE"
  BASE="$PWD/$W/pdlang_on_base.sh"
fi
echo "base $BASE | new $NEW | mode $MODE"
for c in harness/corpus.txt $E/corpus-errors.master78.txt harness/corpus-negative.txt; do
  b=$(basename "$c")
  python3 harness/sweep.py --bin "$NEW" --compare-bin "$BASE" --corpus "$c" --jobs 8 --out "$S/cmp${TAG}_$b" \
    > "$E/logs/compare_bin${TAG}_$b.log" 2>&1
  echo "$b rc=$? :: $(grep -E '^patches=' "$E/logs/compare_bin${TAG}_$b.log")"
done
python3 harness/testdata/paramsig-cycle59/rcscan.py "$BASE" "$NEW" "$S" > "$E/logs/rcscan${TAG}.log" 2>&1
echo "rcscan rc=$? :: $(tail -1 "$E/logs/rcscan${TAG}.log")"
