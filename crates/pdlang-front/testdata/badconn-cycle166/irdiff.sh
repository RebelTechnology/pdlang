# Cycle 166 (B57): release irdiff master 97237c00 vs the branch, default rows, two modes at once (both finish before
# this script returns). Run from the worktree root, outside the image (each run is its own container):
#   sh crates/pdlang-front/testdata/badconn-cycle166/irdiff.sh <master pdlang> <branch pdlang> <mode> [<mode>]
# Logs: $SCRATCH_DIR/badconn_irdiff/irdiff-<mode>.log (the committed run: 35ea9b65:harness/evidence/badconn-cycle166/irdiff/)
M=$1
B=$2
shift 2
E=$SCRATCH_DIR/badconn_irdiff
mkdir -p "$E"
for mode in "$@"; do
  ci/container.sh run bash harness/irdiff_mode.sh "$mode" "$M" "$B" "$SCRATCH_DIR/ird2-$mode" > "$E/irdiff-$mode.log" 2>&1 &
done
wait
for mode in "$@"; do
  grep "^mode=" "$E/irdiff-$mode.log"
done
