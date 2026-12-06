#!/bin/bash
# cycle 84 (w1-dac): explain fm84.sh's code differences (the method of harness/testdata/lists-cycle83/fmdiff83.sh).
# Per FascinationMachine and object: the line counts of the two disassemblies (master vs this branch, addresses
# stripped), the number of changed lines, and the changed lines themselves (first 12). Inside the image, from the
# worktree root:   bash crates/pdlang-codegen/testdata/dac-cycle84/fmdiff84.sh <SCRATCH>
set -u
S=$1
dis() {
  if [ "$2" = p_a.o ]; then arm-none-eabi-objdump -d --no-show-raw-insn "$1" | tail -n +4
  else objdump -d --no-show-raw-insn "$1" | tail -n +4; fi
}
for n in I II III IV V; do
  for f in p.o p_a.o; do
    a=$(ls $S/fm84_master/*/fm_FascinationMachine$n/emit/$f $S/fm84_master/fm_FascinationMachine$n/emit/$f 2>/dev/null | head -1)
    b=$(ls $S/fm84_new/*/fm_FascinationMachine$n/emit/$f $S/fm84_new/fm_FascinationMachine$n/emit/$f 2>/dev/null | head -1)
    m="$S/dm84_${n}_${f}.txt"; w="$S/dn84_${n}_${f}.txt"
    dis "$a" "$f" | sed -E 's/^ *[0-9a-f]+:[[:space:]]*//' > "$m"
    dis "$b" "$f" | sed -E 's/^ *[0-9a-f]+:[[:space:]]*//' > "$w"
    echo "== $n $f: lines $(grep -c '' "$m") -> $(grep -c '' "$w"), changed lines $(diff "$m" "$w" | grep -c '^[<>]')"
    diff "$m" "$w" | grep '^[<>]' | head -12
  done
done
# the noise seeds each side's fm_report passed to pdlang (hvcc bakes a fresh cRandom seed into every build)
for side in master new; do
  for n in II III IV V; do
    echo "$side $n seeds: $(grep -ohE 'noise-seed[^ ]* [-0-9,]+|--noise-seed [-0-9,]+|seeds?[=:] ?[-0-9, ]+' $S/fm84_${side}_FascinationMachine$n.log | head -2 | tr '\n' ' ')"
  done
done
