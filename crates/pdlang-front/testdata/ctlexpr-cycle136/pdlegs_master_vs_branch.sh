#!/bin/sh
# cycle 136 (w1-ctlexpr): the pd-mode fmpd and plibpd legs on master e3cf53b7's debug pdlang and on this branch's, each
# against the committed baselines, to tell this branch's moves from the ones master prints too. Run in the container
# from the worktree root:  ci/container.sh run sh crates/pdlang-front/testdata/ctlexpr-cycle136/pdlegs_master_vs_branch.sh
M=$SCRATCH_DIR/master_target/debug/pdlang
B=$SCRATCH_DIR/t_branch/debug/pdlang
W=$SCRATCH_DIR/ctlexpr136_pdlegs
for mode in libpd pdlang; do
  for side in master branch; do
    if [ $side = master ]; then bin=$M; else bin=$B; fi
    echo "## fmpd $mode $side"
    python3 harness/fmpd.py --bin $bin --mode $mode --work $W/fmpd-$mode-$side \
      --baseline harness/baselines/fmpd-$mode.json 2>&1 | grep -E "moved|gate \(|failure"
    echo "## plibpd $mode $side"
    python3 harness/plibpd.py --bin $bin --mode $mode --work $W/plibpd-$mode-$side \
      --baseline harness/baselines/plibpd-$mode.json 2>&1 | grep -E "moved|^plibpd \(|FELL|TRACE|NEWERR|MISSING"
  done
done
