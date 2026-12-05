#!/bin/sh
# cycle 136 (w1-ctlexpr), DoD 4 (report only): hvcc's 47 control_expr vector patches, vanilla Pd (libpd 0.56-5) vs
# pdlang in one pd mode, print traces compared line by line. harness/pdref.py compares audio only (these patches have no
# dac~), so this runs harness/plibpd.py (pd_io_driver.c vs render-emit-ctx -fcompat=<mode>, its `trace` column compares
# Pd's print lines with pdlang's). plibpd names a row by its folder, so each patch is copied into a folder of its own
# under $SCRATCH_DIR. Run in the container from the worktree root, after a debug cargo build:
#   ci/container.sh run sh crates/pdlang-front/testdata/ctlexpr-cycle136/pdmode_report.sh <libpd|pdlang> <pdlang binary>
MODE=${1:-libpd}
BIN=$2
D=/work/crew/workspace/owl-hvcc-migration/upstream/hvcc/tests/pd/control_expr
W=$SCRATCH_DIR/ctlexpr136_pdmode
mkdir -p $W/rows
R=$W/rows-$MODE.txt
: > $R
for f in $D/*.pd; do
  s=$(basename $f .pd)
  mkdir -p $W/rows/$s
  cp $f $W/rows/$s/$s.pd
  echo $W/rows/$s/$s.pd >> $R
done
python3 harness/plibpd.py --mode $MODE --bin $BIN --rows $R --work $W/work-$MODE --jobs 8 --json $W/plibpd-$MODE.json
echo "pdmode_report rc=$?"
