#!/bin/bash
# cycle 84 (w1-dac): the B92 signal probes on hvcc native + emcc vs pdlang native + wasm (mul, ctx) + ARM link.
# Inside the image, from the worktree root:  bash crates/pdlang-codegen/testdata/dac-cycle84/run_b92.sh <PDLANG_BIN> <SCRATCH>
set -u
BIN=$1; S=$2
E=crates/pdlang-codegen/testdata/dac-cycle84
P=$E/probes
F=harness/forms/probes
C=harness/testdata/forms14-cycle83/char
mkdir -p "$S"
ulimit -c 0
python3 harness/sweep.py --bin "$BIN" --jobs 6 --out "$S/sweep_b92" --patches \
  $F/f83_da12.pd $F/f83_da13.pd $C/c83_two_dac_lr.pd $C/c83_two_dac_second_only.pd \
  $P/d84_two_one_ch.pd $P/d84_sub_root.pd $P/d84_mixed_args.pd $P/d84_three_assoc.pd $P/d84_three_sub.pd \
  $P/d84_three_subout.pd $P/d84_abs.pd $P/d84_unconn_mid.pd
echo "SWEEP_EXIT=$?"
