#!/bin/bash
# cycle 77 (w1-fm13): this cycle's probes + cycle 76's and judge 76's rows through harness/param_vectors.py.
# Run on the HOST from this worktree root (it calls ci/container.sh), SCRATCH_DIR = own scratch:
#   bash crates/pdlang-control/testdata/fm13-cycle77/run_probes.sh A                 # hvcc only (phase A: goldens vs hvcc native + emcc)
#   bash crates/pdlang-control/testdata/fm13-cycle77/run_probes.sh on  <pdlang bin>  # switch ON  (PDLANG_ASSUME_PARAM_RANGE=1)
#   bash crates/pdlang-control/testdata/fm13-cycle77/run_probes.sh off <pdlang bin>  # switch OFF (the default)
# Output: stdout (committed as logs/probes_<phase>.log).
set -u
E=crates/pdlang-control/testdata/fm13-cycle77
P=$E/probes
P76=harness/testdata/fm12-cycle76/probes
J76=harness/testdata/judge-probes-cycle76/probes
PH=$1; BIN=${2:-}
case "$PH" in
  A)   bash ci/container.sh run python3 harness/param_vectors.py --scratch "$SCRATCH_DIR/pv77A" \
         --probe $P/p77a_restart_del_pipe.pd --probe $P/p77b_timer_del_pipe.pd --probe $P/n77_pipe_feeder_no_clear.pd ;;
  on)  bash ci/container.sh run env PDLANG_ASSUME_PARAM_RANGE=1 python3 harness/param_vectors.py --pdlang "$BIN" \
         --scratch "$SCRATCH_DIR/pv77ON" \
         --probe $P/p77a_restart_del_pipe.pd --probe $P/p77b_timer_del_pipe.pd --desc $P/n77_pipe_feeder_no_clear.pd \
         --probe $P76/p76a_param_pipe_delay.pd --probe $P76/p76b_param_metro_period.pd \
         --probe $P76/p76c_two_params_pipe_metro.pd --desc $P76/n76_param_pipe_twenty_periods.pd \
         --desc $J76/j76a_negrange_pipe_delay.pd --probe $J76/j76b_negrange_small_delay.pd \
         --desc $J76/nj76_negscale_pipe_overflow.pd ;;
  off) bash ci/container.sh run python3 harness/param_vectors.py --pdlang "$BIN" --scratch "$SCRATCH_DIR/pv77OFF" \
         --desc $P/p77a_restart_del_pipe.pd --desc $P/p77b_timer_del_pipe.pd --desc $P/n77_pipe_feeder_no_clear.pd \
         --desc $P76/p76a_param_pipe_delay.pd --desc $P76/p76b_param_metro_period.pd \
         --desc $P76/p76c_two_params_pipe_metro.pd --desc $P76/n76_param_pipe_twenty_periods.pd \
         --desc $J76/j76a_negrange_pipe_delay.pd --desc $J76/j76b_negrange_small_delay.pd \
         --desc $J76/nj76_negscale_pipe_overflow.pd ;;
esac
