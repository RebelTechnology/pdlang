#!/bin/bash
# cycle 98 (w2-fma; hpsig-cycle97/paramrun97h.sh with the names changed): run probe .pd files (each with its .events.txt / .golden.txt next
# to it) through harness/param_vectors.py (read-only use). --probe-audio = trace + audio. With BIN = "none" only the hvcc columns are
# produced. From the worktree root:
#   bash crates/pdlang-codegen/testdata/fma-cycle98/paramrun98.sh <scratch> <pdlang binary | none> <label> <extra param_vectors.py args...>
S="$1"; BIN="$2"; L="$3"; shift 3
PD="--pdlang $BIN"
[ "$BIN" = "none" ] && PD=""
SCRATCH_DIR="$S" bash ci/container.sh run bash -c "ulimit -c 0; python3 harness/param_vectors.py $PD --jobs 2 --traces --scratch $S/param_$L $*" > "$S/param_$L.log" 2>&1
echo "EXIT=$?" >> "$S/param_$L.log"
