#!/usr/bin/env bash
# Regenerates hvcc_C_quotes.txt beside this script:
# verbatim file:line quotes of the hvcc rules the timed lowering relies on that are NOT
# already in crates/pdlang-control/testdata/timedmodel/hvcc_C_quotes.txt (which quotes delay.pd,
# pipe.pd, timer.pd, metro.pd, line.pd, HvControlDelay.c:19-92, HvControlSystem.c,
# HvControlBinop.c, HvMessageQueue.c, HeavyContext.hpp:38-39 and the process loop).
# Read-only on the hvcc checkout.
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
if [ -z "${PDLANG_HVCC_SRC:-}" ]; then
  echo "quotes.sh: PDLANG_HVCC_SRC (the hvcc checkout) is not set" >&2
  exit 2
fi
H="$PDLANG_HVCC_SRC"
OUT="$HERE/hvcc_C_quotes.txt"
q () {  # q FILE FROM TO [note]
  local f="$1" a="$2" b="$3"
  printf '\n=== %s:%s-%s%s\n' "${f#"$H"/}" "$a" "$b" "${4:+   ($4)}"
  awk -v a="$a" -v b="$b" 'NR>=a && NR<=b { printf "%5d  %s\n", NR, $0 }' "$f"
}
S="$H/hvcc/generators/ir2c/static"
G="$H/hvcc/generators/ir2c"
P="$H/hvcc/interpreters/pd2hv"
C="$H/hvcc/core/hv2ir"
{
echo "hvcc sources the cycle-45 timed lowering relies on, beyond timedmodel/hvcc_C_quotes.txt."
echo "Checkout: \$PDLANG_HVCC_SRC  (git $(git -C "$H" rev-parse --short HEAD 2>/dev/null || echo '?'))"
q "$S/HvControlDelay.c" 85 92 "the dispatched message's slot is cleared BEFORE its outlets run"
q "$G/ControlDelay.py" 60 77 "generated sendMessage: cDelay_clearExecutingMessage, then the outlets"
q "$S/HvControlDelay.c" 51 64 "schedule: a COPY of the whole message (pipe lists), first free of 8 slots, hv_assert on a 9th"
q "$S/HvControlSystem.c" 22 32 "samplerate = (float) hv_getSampleRate; currentTime = (float) ts (timer)"
q "$S/HvHeavy.cpp" 135 138 "hv_getSampleRate is the double the host passed"
q "$S/HvControlBinop.c" 24 30 "timer's [-] f - k and [/] (k != 0) ? f/k : 0, f32"
q "$C/HLangBinop.py" 71 100 "both inlets connected -> stateful form (timer's [-] and [/])"
q "$P/PdParser.py" 90 108 "@hv_arg lists: only declared args are resolved (pipe keeps \$1; timer has none)"
q "$H/tests/src/test_control.c" 23 45 "template main: 48000.0, BLOCK_SIZE 1024, num_iterations x hv_processInline"
} > "$OUT"
echo "wrote $OUT ($(wc -l < "$OUT") lines)"
