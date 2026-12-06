#!/bin/bash
# cycle 84 (w1-dac): the B92 ctx-ABI rows (param_vectors.py --probe-audio). Phase A = hvcc columns only (no
# --pdlang: the goldens are checked on hvcc native + emcc first), phase B = with pdlang. Inside the image, from the
# worktree root:  bash crates/pdlang-codegen/testdata/dac-cycle84/run_par.sh <A|B> <PDLANG_BIN> <SCRATCH>
set -u
PH=$1; BIN=$2; S=$3
P=crates/pdlang-codegen/testdata/dac-cycle84/par
ulimit -c 0
if [ "$PH" = A ]; then
  python3 harness/param_vectors.py --scratch "$S/paramA" --jobs 2 \
    --probe-audio $P/d84_par_adc2.pd --probe-audio $P/d84_par_three.pd
else
  python3 harness/param_vectors.py --pdlang "$BIN" --scratch "$S/paramB" --jobs 2 \
    --probe-audio $P/d84_par_adc2.pd --probe-audio $P/d84_par_three.pd
fi
echo "PARAM_EXIT=$?"
