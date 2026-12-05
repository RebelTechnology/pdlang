#!/bin/sh
# Cycle 130 (w3-plibpin): one probe group vs vanilla Pd (libpd), both pd modes. From the repo root:
#   ci/container.sh run sh crates/pdlang-control/testdata/plibpin-cycle130/probes.sh <pdlang bin> <outdir> <nblk> <events|-> PROBE.pd...
# Log per mode on stdout; JSON in <outdir>/<mode>.json.
set -u
BIN=$1
OUT=$2
NBLK=$3
EV=$4
shift 4
mkdir -p "$OUT"
for mode in libpd pdlang; do
  if [ "$EV" = "-" ]; then
    python3 harness/testdata/fmpd-cycle116/probe.py "$@" --bin "$BIN" --nch 2 --nblk "$NBLK" --mode "$mode" \
      --jobs 4 --work "$OUT/work-$mode" --json "$OUT/$mode.json"
  else
    python3 harness/testdata/fmpd-cycle116/probe.py "$@" --bin "$BIN" --nch 2 --nblk "$NBLK" --mode "$mode" \
      --jobs 4 --events "$EV" --work "$OUT/work-$mode" --json "$OUT/$mode.json"
  fi
done
