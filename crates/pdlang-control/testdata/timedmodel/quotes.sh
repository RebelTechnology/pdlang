#!/usr/bin/env bash
# Regenerates hvcc_C_quotes.txt beside this script: verbatim file:line quotes of every
# hvcc source rule harness/control_timed_model.py models,
# plus excerpts of the C hvcc generated for test-loadbang / test-metro (from a scratch
# build dir given as $1, e.g. $SCRATCH_DIR/tm/run1, produced by
# `control_timed_model.py --hvcc --scratch DIR`). Read-only on the hvcc checkout.
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
if [ -z "${PDLANG_HVCC_SRC:-}" ]; then
  echo "quotes.sh: PDLANG_HVCC_SRC (the hvcc checkout) is not set" >&2
  exit 2
fi
H="$PDLANG_HVCC_SRC"
GEN="${1:-}"
OUT="$HERE/hvcc_C_quotes.txt"
q () {  # q FILE FROM TO [note]; a file under the scratch dir is named $SCRATCH_DIR/...
  local f="$1" a="$2" b="$3" s="${1#"$H"/}"
  if [ -n "${SCRATCH_DIR:-}" ]; then s="${s/#"$SCRATCH_DIR"\//\$SCRATCH_DIR/}"; fi
  printf '\n=== %s:%s-%s%s\n' "$s" "$a" "$b" "${4:+   ($4)}"
  awk -v a="$a" -v b="$b" 'NR>=a && NR<=b { printf "%5d  %s\n", NR, $0 }' "$f"
}
L="$H/hvcc/interpreters/pd2hv/libs/pd"
S="$H/hvcc/generators/ir2c/static"
G="$H/hvcc/generators/ir2c"
P="$H/hvcc/interpreters/pd2hv"
C="$H/hvcc/core/hv2ir"
T="$H/tests"
{
echo "hvcc sources quoted by harness/control_timed_model.py (cycle 44, w2-timedmodel)."
echo "Checkout: \$PDLANG_HVCC_SRC  (git $(git -C "$H" rev-parse --short HEAD 2>/dev/null || echo '?'))"
echo
echo "##### 1. the libs/pd abstractions of the six timed targets"
for f in delay del pipe metro timer line loadbang samplerate~ bang f print; do
  q "$L/$f.pd" 1 "$(wc -l < "$L/$f.pd")"
done
echo
echo "##### 2. the primitives they end in"
q "$S/HvControlDelay.h" 20 31 "8 slots"
q "$S/HvControlDelay.c" 19 92 "__delay: flush (slot order, ts := now), clear, schedule ts+delay; inlet 1 ms, inlet 2 samples"
q "$G/ControlDelay.py" 38 77 "init {float(delay)}f; the scheduled message's sendMessage clears its slot first"
q "$S/HvControlSystem.c" 19 46 "system: samplerate, currentTime = (float) ts"
q "$S/HvControlVar.c" 35 83 "__var (f / float / number box)"
q "$S/HvControlCast.c" 19 60 "__cast_b / __cast_f / __cast_s"
q "$S/HvControlSlice.c" 25 62 "__slice (route / unpack)"
q "$S/HvControlBinop.c" 24 111 "binop ops (f32), stateful vs _k"
q "$G/ControlSwitchcase.py" 48 104 "__switchcase (sel / route / metro)"
q "$S/HvControlPrint.c" 17 27 "print hook"
q "$S/HvMessage.c" 161 201 "msg_toString"
echo
echo "##### 3. the queue and the process loop"
q "$S/HvMessageQueue.h" 68 70 "dispatch iff head.ts < nextBlock"
q "$S/HvMessageQueue.c" 82 170 "FIFO on equal ts; pop; remove (cancel)"
q "$S/HeavyContext.hpp" 38 39 "ms <-> samples"
q "$S/HeavyContext.cpp" 139 148 "cancel / schedule"
q "$G/templates/Heavy_NAME.cpp" 61 70 "ctor: loadbang = bang @ ts 0 to __hv_init"
q "$G/templates/Heavy_NAME.cpp" 178 266 "process(): per HV_N_SIMD chunk dispatch, then signal; nodsp variant"
echo
echo "##### 4. pd2hv / hv2ir graph rules (order, priorities, args)"
q "$P/PdReceiveObject.py" 26 63 "instance counter, explicit priority"
q "$P/PdReceiveObject.py" 109 127 "priority = depth*1000 - instance (deeper first)"
q "$C/HeavyGraph.py" 743 790 "group_control_receivers: sort by priority desc"
q "$P/PdGraph.py" 80 92 "inlets / outlets sorted by x"
q "$P/PdGraph.py" 213 222 "depth: root = 1"
q "$P/PdParser.py" 59 67 "RE_DOLLAR / RE_WIDTH"
q "$P/PdParser.py" 151 169 "abstraction search: local, then declared paths (last first)"
q "$P/PdParser.py" 283 330 "#N canvas / @hv_obj restore"
q "$P/PdParser.py" 385 418 "abstraction lookup (local / declared) before libs/pd, then the Python classes"
q "$P/PdParser.py" 683 699 "declare -path"
q "$P/PdParser.py" 740 795 "__resolve_object_args"
q "$C/HLangSequence.py" 41 80 "trigger: right to left, casts"
q "$C/HLangBinop.py" 71 78 "binop removed without a left inlet / outlet"
q "$C/HLangBinop.py" 183 197 "cc -> stateful, c_ -> _k"
q "$P/PdUnpackObject.py" 40 90 "unpack = slices, reversed"
echo
echo "##### 5. the test framework: how render time becomes [@ <ms>]"
q "$T/src/test_control.c" 18 45 "48000 Hz, BLOCK_SIZE 1024, print hook: the MESSAGE timestamp"
q "$T/framework/base_control.py" 30 50 "heavy <num_iterations>"
for t in test_delay test_line test_loadbang test_metro test_pipe test_timer; do
  n=$(grep -n "def $t(self)" "$T/test_control.py" | cut -d: -f1)
  q "$T/test_control.py" "$n" $((n + 1))
done
if [ -n "$GEN" ] && [ -d "$GEN" ]; then
  echo
  echo "##### 6. generated C (hvcc compile_dataflow, this checkout)"
  f="$GEN/test_loadbang/build/c/Heavy_heavy.cpp"
  n=$(grep -n "cReceive_.*_sendMessage(HeavyContextInterface \*_c, int letIn, const HvMessage \*m) {" "$f" | head -1 | cut -d: -f1)
  q "$f" "$n" $((n + 3)) "test-loadbang: the grouped __hv_init receiver, abstraction (deeper) first"
  f="$GEN/test_metro/build/c/Heavy_heavy.cpp"
  n=$(grep -n "cDelay_.*_sendMessage(HeavyContextInterface" "$f" | head -1 | cut -d: -f1)
  q "$f" "$n" $((n + 5)) "test-metro: a scheduled __delay message clears its slot, then fans out"
  n=$(grep -n "^int Heavy_heavy::process(float" "$f" | cut -d: -f1)
  q "$f" "$n" $((n + 30)) "test-metro: a control-only patch still runs the per-sample (n4) loop (nodsp=False)"
fi
} > "$OUT"
echo "wrote $OUT ($(wc -l < "$OUT") lines)"
