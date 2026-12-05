#!/bin/sh
# Cycle 130 (w3-plibpin): the five library rows below 90 dB, driven, both pd modes, on this worktree's build.
#   SCRATCH_DIR=... sh crates/pdlang-control/testdata/plibpin-cycle130/run_rows.sh [ROWS] [TAG]
# Logs in 35ea9b65:harness/evidence/plibpin-cycle130/logs/<TAG>_<mode>.txt, JSON beside; work dirs in $SCRATCH_DIR/plibpin/<TAG>_<mode>.
set -u
E=crates/pdlang-control/testdata/plibpin-cycle130
ROWS=${1:-$E/rows-five.txt}
TAG=${2:-base}
mkdir -p "$E/logs"
for mode in libpd pdlang; do
  bash ci/run.sh plibpd --mode "$mode" --rows "$ROWS" --work "$SCRATCH_DIR/plibpin/${TAG}_$mode" \
    --json "$SCRATCH_DIR/plibpin/${TAG}_$mode.json" > "$E/logs/${TAG}_$mode.txt" 2>&1
  echo "$mode rc=$?"
done
