#!/bin/bash
# cycle 78 (w1-fm14): the cycle-76 / cycle-77 / judge-76 / judge-77 probe rows with THIS branch's pdlang, switch ON and
# OFF, through their own committed runners (fm13-cycle77/run_probes.sh covers cycle 77 + cycle 76 + judge 76;
# judge-probes-cycle77/run_j77.sh covers judge 77). Their scratch dirs are under OUR scratch; their stdout is ours.
# Run on the HOST from this worktree root, SCRATCH_DIR = own scratch:
#   bash crates/pdlang-control/testdata/fm14-cycle78/run_old_probes78.sh on|off <pdlang bin>
# Output: stdout (committed as logs/old_probes78_<on|off>.log).
set -u
PH=$1; BIN=$2
echo "== fm13-cycle77/run_probes.sh $PH (p77a p77b n77, p76a p76b p76c n76, j76a j76b nj76)"
bash crates/pdlang-control/testdata/fm13-cycle77/run_probes.sh "$PH" "$BIN"
echo "== judge-probes-cycle77/run_j77.sh $PH (j77a nj77)"
bash crates/pdlang-control/testdata/judge-probes-cycle77/run_j77.sh "$PH" "$BIN"
