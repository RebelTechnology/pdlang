#!/bin/bash
# cycle 77 (w1-fm13): n77's hvcc native build (made by `run_probes.sh A` under <PV_SCRATCH>) re-run on its resolved events,
# to show the trace BEFORE the abort and the exit status. Run INSIDE the image from this worktree root:
#   bash crates/pdlang-control/testdata/fm13-cycle77/hv_n77.sh <PV_SCRATCH>      (stdout committed as logs/hv_n77.log)
W=$1/param_probe_n77_pipe_feeder_no_clear
ulimit -c 0   # no core file in the worktree
"$W/heavy_N" < "$W/events.resolved.txt" 2>&1
echo "exit=$?"
