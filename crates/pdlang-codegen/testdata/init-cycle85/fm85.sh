#!/bin/bash
# cycle 85 (w1-init): FascinationMachine I-V with master's pdlang and this branch's, then a code comparison of the
# emitted objects (the method of crates/pdlang-codegen/testdata/dac-cycle84/fm84.sh: objdump -d without raw bytes, the header lines
# dropped, md5; .text sizes). Inside the image, from the worktree root:
#   bash crates/pdlang-codegen/testdata/init-cycle85/fm85.sh <MASTER_BIN> <NEW_BIN> <SCRATCH>
set -u
MB=$1; NB=$2; S=$3
H=harness
for side in master new; do
  bin=$MB; [ "$side" = new ] && bin=$NB
  for row in "FascinationMachineI.pd:$H/testdata/fm10-cycle74" "FascinationMachineII.pd:$H/testdata/fm12-cycle76" \
             "FascinationMachineIII.pd:$H/testdata/fm6-cycle70" "FascinationMachineIV.pd:$H/testdata/fm9-cycle73" \
             "FascinationMachineV.pd:$H/testdata/fm8-cycle72"; do
    p=${row%%:*}; ev=${row#*:}
    python3 $H/fm_report.py --pdlang "$bin" --top "$p" --gate "$p" --events-dir "$ev" --scratch "$S/fm85_$side" \
      > "$S/fm85_${side}_${p%.pd}.log" 2>&1
    echo "$side rc=$? $p :: $(grep -E 'PARITY|parity' "$S/fm85_${side}_${p%.pd}.log" | tail -1)"
  done
done
for n in I II III IV V; do
  for f in p.o p_a.o; do
    a=$(ls $S/fm85_master/*/fm_FascinationMachine$n/emit/$f $S/fm85_master/fm_FascinationMachine$n/emit/$f 2>/dev/null | head -1)
    b=$(ls $S/fm85_new/*/fm_FascinationMachine$n/emit/$f $S/fm85_new/fm_FascinationMachine$n/emit/$f 2>/dev/null | head -1)
    if [ -z "$a" ] || [ -z "$b" ]; then echo "$n $f: object not found (master '$a' new '$b')"; continue; fi
    if [ "$f" = p_a.o ]; then
      sa=$(arm-none-eabi-size -A "$a" | awk '$1 ~ /^\.text/{s+=$2} END{print s}')
      sb=$(arm-none-eabi-size -A "$b" | awk '$1 ~ /^\.text/{s+=$2} END{print s}')
      ta=$(arm-none-eabi-objdump -d "$a" | tail -n +4 | md5sum | cut -c1-8)
      tb=$(arm-none-eabi-objdump -d "$b" | tail -n +4 | md5sum | cut -c1-8)
    else
      sa=$(size -A "$a" | awk '$1==".text"{s+=$2} END{print s}'); sb=$(size -A "$b" | awk '$1==".text"{s+=$2} END{print s}')
      ta=$(objdump -d --no-show-raw-insn "$a" | tail -n +4 | md5sum | cut -c1-8)
      tb=$(objdump -d --no-show-raw-insn "$b" | tail -n +4 | md5sum | cut -c1-8)
    fi
    same=DIFFER; [ "$ta" = "$tb" ] && same=IDENTICAL
    echo "$n $f text $sa -> $sb disasm $ta $tb $same"
  done
done
