#!/bin/bash
# cycle 78 (w1-fm14): byte-compare the emitted objects of master (BASE) and this branch (NEW) for FascinationMachine I..V
# and the six rows of master's corpus-errors that compile only with the switch ON (p76a / p76b / p76c / j76b: Rule I;
# p77a / p77b: Rule T -- sweep.py's compare-bin of an expect=error corpus reports them as EMIT_ERR instead of comparing
# bytes), three emits each, switch OFF and ON (BOTH binaries in the same mode); fm13-cycle77/cmp_emits.sh's shape.
# Run INSIDE the image from this worktree root:
#   bash crates/pdlang-control/testdata/fm14-cycle78/cmp_emits78.sh <BASE_BIN> <NEW_BIN> <SCRATCH>   (stdout committed as logs/cmp_emits78.log)
set -u
B=$1; N=$2; S=$3
FM=${PDLANG_FM_SRC:-/work/crew/workspace/owl-patch-repos/FascinationMachine}
mkdir -p "$S"
pds=("$FM"/FascinationMachine{I,II,III,IV,V}.pd harness/testdata/fm12-cycle76/probes/p76a_param_pipe_delay.pd
     harness/testdata/fm12-cycle76/probes/p76b_param_metro_period.pd harness/testdata/fm12-cycle76/probes/p76c_two_params_pipe_metro.pd
     harness/testdata/judge-probes-cycle76/probes/j76b_negrange_small_delay.pd
     crates/pdlang-control/testdata/fm13-cycle77/probes/p77a_restart_del_pipe.pd crates/pdlang-control/testdata/fm13-cycle77/probes/p77b_timer_del_pipe.pd)
for mode in off on; do
  if [ $mode = on ]; then export PDLANG_ASSUME_PARAM_RANGE=1; else unset PDLANG_ASSUME_PARAM_RANGE; fi
  for pd in "${pds[@]}"; do
    st=$(basename "$pd" .pd)
    # fixed seeds (judge-probes-cycle76/fm_emit_cmp.sh): equal for both binaries, a byte comparison needs equal inputs only
    case "$st" in
      FascinationMachineII) A=(--noise-seed 11,22) ;;
      FascinationMachineIII|FascinationMachineIV) A=(--noise-seed 11) ;;
      FascinationMachineV) A=(--noise-seed 11 --random-seed 5) ;;
      *) A=() ;;
    esac
    line="[$mode] $st"
    for sub in render-emit-ctx render-emit-ctx-wasm render-emit-ctx-arm; do
      "$B" "$sub" "$pd" "$S/${st}_${mode}_${sub}_base.o" "${A[@]}" > /dev/null 2>&1; rb=$?
      "$N" "$sub" "$pd" "$S/${st}_${mode}_${sub}_new.o" "${A[@]}" > /dev/null 2>&1; rn=$?
      if [ $rb -eq 0 ] && [ $rn -eq 0 ]; then
        if cmp -s "$S/${st}_${mode}_${sub}_base.o" "$S/${st}_${mode}_${sub}_new.o"; then r=IDENTICAL; else r=DIFFER; fi
      else
        r="rc $rb/$rn"
      fi
      line="$line | $sub $r"
    done
    echo "$line"
  done
done
unset PDLANG_ASSUME_PARAM_RANGE
