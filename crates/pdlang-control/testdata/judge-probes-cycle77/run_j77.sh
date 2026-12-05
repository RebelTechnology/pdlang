#!/bin/bash
# judge 77: run the judge probes. Usage (host, central worktree root = the tree under test):
#   SCRATCH_DIR=<own scratch> bash crates/pdlang-control/testdata/judge-probes-cycle77/run_j77.sh <phase> [<pdlang bin under scratch>]
# phase: A (hvcc only) | on (PDLANG_ASSUME_PARAM_RANGE=1) | off (default)
# The logs in logs/ were made from a byte-identical copy of probes/ under the judge's scratch (paths in them say so);
# goldens were written and stamped (GOLDENS_STAMPED.txt) before phase A. Event files: `python3 mk_events_j77.py probes`.
set -u
E=crates/pdlang-control/testdata/judge-probes-cycle77
P=$E/probes
PH=$1; BIN=${2:-}
case "$PH" in
  A)   bash ci/container.sh run python3 harness/param_vectors.py --scratch "$SCRATCH_DIR/pvA" \
         --probe $P/j77a_timer_pipe_delay.pd --probe $P/nj77_ts0_timer_zero_del_burst.pd ;;
  on)  bash ci/container.sh run env PDLANG_ASSUME_PARAM_RANGE=1 python3 harness/param_vectors.py --pdlang "$BIN" \
         --scratch "$SCRATCH_DIR/pvON" --probe $P/j77a_timer_pipe_delay.pd --desc $P/nj77_ts0_timer_zero_del_burst.pd ;;
  off) bash ci/container.sh run python3 harness/param_vectors.py --pdlang "$BIN" \
         --scratch "$SCRATCH_DIR/pvOFF" --desc $P/j77a_timer_pipe_delay.pd --desc $P/nj77_ts0_timer_zero_del_burst.pd ;;
esac
