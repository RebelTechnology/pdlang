#!/bin/bash
# cycle 78 (w1-fm14): the hvcc source lines design.txt cites ([Q1]..[Q8]), printed with file:line from mainline hvcc
# (read-only). Run on the host or in the image from the worktree root:
#   bash crates/pdlang-control/testdata/fm14-cycle78/quotes78.sh
# Output: stdout (committed as logs/hvcc_quotes78.txt).
set -u
H=${PDLANG_HVCC_SRC:-/work/crew/workspace/owl-hvcc-migration/upstream/hvcc}
q() { # tag file first last
  echo "[$1] ${2#$H/}:$3-$4"
  awk -v a="$3" -v b="$4" 'NR >= a && NR <= b { printf "  %d: %s\n", NR, $0 }' "$2"
}
S=$H/hvcc/generators/ir2c/static
L=$H/hvcc/interpreters/pd2hv/libs/pd
q Q1 "$S/HvControlDelay.c" 51 64
q Q2 "$S/HvControlDelay.c" 67 73
q Q3 "$S/HvControlDelay.c" 85 92
q Q4 "$S/HvControlIf.c" 24 41
q Q5 "$S/HvControlBinop.c" 34 37
q Q6 "$L/delay.pd" 1 24
q Q7 "$L/spigot.pd" 1 13
q Q8 "$L/metro.pd" 1 40
