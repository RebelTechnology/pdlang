#!/bin/bash
# cycle 78 (w1-fm14): this cycle's probes through harness/param_vectors.py.
# Run on the HOST from this worktree root (it calls ci/container.sh), SCRATCH_DIR = own scratch:
#   bash crates/pdlang-control/testdata/fm14-cycle78/run_probes78.sh A                 # hvcc only (phase A: goldens vs hvcc native + emcc)
#   bash crates/pdlang-control/testdata/fm14-cycle78/run_probes78.sh on  <pdlang bin>  # switch ON  (PDLANG_ASSUME_PARAM_RANGE=1)
#   bash crates/pdlang-control/testdata/fm14-cycle78/run_probes78.sh off <pdlang bin>  # switch OFF (the default)
# Output: stdout (committed as logs/probes78_<phase>.log).
set -u
P=crates/pdlang-control/testdata/fm14-cycle78/probes
PH=$1; BIN=${2:-}
case "$PH" in
  A)   bash ci/container.sh run python3 harness/param_vectors.py --scratch "$SCRATCH_DIR/pv78A" \
         --probe $P/p78a_burst_sel_pipe.pd --probe $P/p78b_burst_spigot_pipe.pd --probe $P/n78_burst_gate_overflow.pd ;;
  on)  bash ci/container.sh run env PDLANG_ASSUME_PARAM_RANGE=1 python3 harness/param_vectors.py --pdlang "$BIN" \
         --scratch "$SCRATCH_DIR/pv78ON" \
         --probe $P/p78a_burst_sel_pipe.pd --probe $P/p78b_burst_spigot_pipe.pd --desc $P/n78_burst_gate_overflow.pd ;;
  off) bash ci/container.sh run python3 harness/param_vectors.py --pdlang "$BIN" --scratch "$SCRATCH_DIR/pv78OFF" \
         --desc $P/p78a_burst_sel_pipe.pd --desc $P/p78b_burst_spigot_pipe.pd --desc $P/n78_burst_gate_overflow.pd ;;
esac
