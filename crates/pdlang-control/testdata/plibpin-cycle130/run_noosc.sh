#!/bin/sh
# Cycle 130 (w3-plibpin): pdlang mode without osc-1word (35ea9b65:harness/evidence/pdfmasplit-cycle129/no-osc-1word.patch
# applied to master 3ca24bf2 in a detached scratch worktree NOOSC), on the variant rows that leave a pdlang-mode
# residual. Run from this worktree's root:
#   SCRATCH_DIR=... sh crates/pdlang-control/testdata/plibpin-cycle130/run_noosc.sh NOOSC
# Needs the variants written (run_var.sh). Log: logs/noosc_<variant>.txt.
set -u
E=$(pwd)/crates/pdlang-control/testdata/plibpin-cycle130
NOOSC=$1
V=$SCRATCH_DIR/plibpin/var
cd "$NOOSC" || exit 1
for name in tglinit robb_Fascination_I robb_5_oscillator binbang; do
  W=$SCRATCH_DIR/plibpin/noosc_$name
  CARGO_TARGET_DIR=$SCRATCH_DIR/tgt-noosc bash ci/run.sh plibpd --mode pdlang --rows "$V/$name.rows" \
    --work "$W" > "$W.log" 2>&1
  echo "$name rc=$?" > "$E/logs/noosc_$name.txt"
  grep -E "^[A-Za-z0-9_]+ +[-0-9.inf]+ (audible|silent)" "$W.log" >> "$E/logs/noosc_$name.txt"
done
