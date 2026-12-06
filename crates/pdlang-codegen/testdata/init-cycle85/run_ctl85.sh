#!/bin/bash
# cycle 85 (w1-init): the B95 / B58 / un13 control rows (control_vectors.py --pdlang: hvcc native + emcc vs the golden,
# pdlang native + wasm vs the golden and vs hvcc, ARM link). Goldens: ctl/gen85.py (ctl/PREDICTED.txt), batch 15's
# f84_* probes, cycle 84's char/c84_hvinit_* probes. Inside the image, from the worktree root:
#   bash crates/pdlang-codegen/testdata/init-cycle85/run_ctl85.sh <PDLANG_BIN> <SCRATCH> <TAG>
set -u
BIN=$1; S=$2; TAG=${3:-run}
F=harness/forms/probes
C=harness/testdata/forms15-cycle84/char
P=crates/pdlang-codegen/testdata/init-cycle85/ctl
ulimit -c 0
args=()
for st in hv02 hv03 hv04 hv05 hv06 hv07 hv08 hv09 hv10 hv11 hv13 hv18 lb20 lb21 lb22 lb23 lb24 lb25 lb26 lb27 lb28 \
          lb29 lb30; do
  args+=(--probe-it "1:$P/p85_$st.pd")
done
args+=(--probe-hvcc "1:$P/p85_hv12.pd" --probe-hvcc "1:$P/p85_hv17.pd" --probe-hvcc "2:$P/p85_hv17.pd")
args+=(--probe-hvcc "1:$P/p85_hv15.pd")
for st in lb04 lb05 lb06 lb07 lb08 lb09 lb13 lb14 lb16 un13; do
  args+=(--probe-it "1:$F/f84_$st.pd")
done
args+=(--probe-hvcc "1:$F/f84_lb15.pd")
args+=(--probe-it "1:$C/c84_hvinit_alone.pd" --probe-it "1:$C/c84_hvinit_prio.pd")
python3 harness/control_vectors.py --pdlang "$BIN" --scratch "$S/ctl85_$TAG" --jobs 6 --only test_print "${args[@]}"
echo "CTL_EXIT=$?"
