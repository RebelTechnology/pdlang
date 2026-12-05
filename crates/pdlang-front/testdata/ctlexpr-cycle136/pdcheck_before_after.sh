#!/bin/sh
# cycle 136 (w1-ctlexpr), DoD 4: pdcheck's refused / ok counts (libpd mode, the tier's default) on master e3cf53b7 and on
# this branch. Run on the host from the branch worktree, the master worktree beside it; each build in its own target.
#   sh crates/pdlang-front/testdata/ctlexpr-cycle136/pdcheck_before_after.sh
WT=/work/pdlang-loop-worktrees
cd $WT/cycle136-w1-ctlexpr-master || exit 2
CARGO_TARGET_DIR=$SCRATCH_DIR/master_target bash ci/gate.sh pdcheck > $SCRATCH_DIR/pdcheck-master.txt 2>&1
echo "master rc=$?"
cd $WT/cycle136-w1-ctlexpr || exit 2
CARGO_TARGET_DIR=$SCRATCH_DIR/t_branch bash ci/gate.sh pdcheck > $SCRATCH_DIR/pdcheck-branch.txt 2>&1
echo "branch rc=$?"
