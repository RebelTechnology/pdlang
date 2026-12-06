#!/usr/bin/env bash
# cycle 92 (w1-binop; harness/testdata/cyccmp-cycle90/paramrun.sh with the names changed): the two host-parameter rows of
# crates/pdlang-codegen/testdata/binop-cycle92/param/ through harness/param_vectors.py (read-only use; audio columns vs hvcc native + emcc)
# with one pdlang binary. From the worktree root:
#   bash crates/pdlang-codegen/testdata/binop-cycle92/paramrun92.sh <scratch> <pdlang binary> <label>
S="$1"; BIN="$2"; L="$3"
SCRATCH_DIR="$S" bash ci/container.sh run bash -c "ulimit -c 0; python3 harness/param_vectors.py --pdlang $BIN --jobs 2 --scratch $S/param_$L --probe-audio crates/pdlang-codegen/testdata/binop-cycle92/param/p92_a_addmul_param.pd --probe-audio crates/pdlang-codegen/testdata/binop-cycle92/param/p92_b_mulfoo_param.pd" > "$S/param_$L.log" 2>&1
echo "EXIT=$?" >> "$S/param_$L.log"
