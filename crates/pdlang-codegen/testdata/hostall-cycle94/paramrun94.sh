#!/bin/bash
# cycle 94 (w1-hostall; hostr-cycle93/paramrun93.sh adapted): run a set of probe .pd files (each with its .events.txt / .golden.txt
# next to it; --probe = trace golden, --probe-audio = trace + audio) through harness/param_vectors.py (read-only use) with one
# pdlang binary. The hvN=G / hvE=G columns say whether hvcc's own build (native gcc, emcc) equals the hand-written golden.
# From the worktree root:
#   bash crates/pdlang-codegen/testdata/hostall-cycle94/paramrun94.sh <scratch> <pdlang binary> <label> <extra param_vectors.py args...>
# e.g. extra args: --probe crates/pdlang-codegen/testdata/hostall-cycle94/probes/h94a.pd  --probe-audio ...   or the rows of a rows file
S="$1"; BIN="$2"; L="$3"; shift 3
SCRATCH_DIR="$S" bash ci/container.sh run bash -c "ulimit -c 0; python3 harness/param_vectors.py --pdlang $BIN --jobs 2 --traces --scratch $S/param_$L $*" > "$S/param_$L.log" 2>&1
echo "EXIT=$?" >> "$S/param_$L.log"
