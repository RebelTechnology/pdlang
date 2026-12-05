#!/bin/bash
# cycle 77 (w1-fm13): compare-bin -- debug master e39e987 (built from a DETACHED worktree under scratch) vs this
# branch's debug build, on the three corpora (corpus-errors = master's byte copy corpus-errors.master77.txt, sha256
# 7edafa1c...) + the rc scan over hvcc tests/pd/** (fm12-cycle76/compare_bin.sh's shape, paramsig-cycle59/rcscan.py).
# Run INSIDE the image from the worktree root:
#   bash crates/pdlang-control/testdata/fm13-cycle77/compare_bin.sh <BASE_BIN> <NEW_BIN> <SCRATCH> <TAG> [on]
# `on` = run the NEW binary with the internal switch PDLANG_ASSUME_PARAM_RANGE=1 (through pdlang_on.sh; the base is
# master, which has Rule I but not Rule T, run WITHOUT the switch -- as cycle 76's compare-bin 2). `onon` = run BOTH with
# the switch ON (isolates Rule T: master ON has Rule I). Logs: 35ea9b65:harness/evidence/fm13-cycle77/logs/compare_bin<TAG>_*.log,
# rcscan<TAG>.log.
BASE=$1; NEW=$2; S=$3; TAG=${4:-1}; MODE=${5:-off}
E=crates/pdlang-control/testdata/fm13-cycle77
mkdir -p "$E/logs" "$S"
if [ "$MODE" = on ] || [ "$MODE" = onon ]; then
  export PDLANG_REAL_BIN="$NEW"
  NEW="$PWD/$E/pdlang_on.sh"
fi
if [ "$MODE" = onon ]; then
  export PDLANG_REAL_BASE="$BASE"
  BASE="$PWD/$E/pdlang_on_base.sh"
fi
echo "base $BASE | new $NEW | mode $MODE"
for c in harness/corpus.txt $E/corpus-errors.master77.txt harness/corpus-negative.txt; do
  b=$(basename "$c")
  python3 harness/sweep.py --bin "$NEW" --compare-bin "$BASE" --corpus "$c" --jobs 8 --out "$S/cmp${TAG}_$b" \
    > "$E/logs/compare_bin${TAG}_$b.log" 2>&1
  echo "$b rc=$? :: $(grep -E '^patches=' "$E/logs/compare_bin${TAG}_$b.log")"
done
python3 harness/testdata/paramsig-cycle59/rcscan.py "$BASE" "$NEW" "$S" > "$E/logs/rcscan${TAG}.log" 2>&1
echo "rcscan rc=$? :: $(tail -1 "$E/logs/rcscan${TAG}.log")"
