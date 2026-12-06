#!/bin/bash
# cycle 77 (w1-fm13): hvcc source quotes used by design.txt and probes/GOLDENS.md (verbatim, with line numbers).
# Earlier quotes kept by reference: crates/pdlang-control/testdata/fm11-cycle75/hvcc_quotes.txt [D1]-[D7] [M1] [P1].
# Usage (host or image, any cwd): bash crates/pdlang-control/testdata/fm13-cycle77/quotes.sh > crates/pdlang-control/testdata/fm13-cycle77/hvcc_quotes.txt
set -u
H=${PDLANG_HVCC_SRC:-/work/crew/workspace/owl-hvcc-migration/upstream/hvcc}
q () {  # tag file from to title
  echo "[$1] ${2#$H/}:$3-$4 -- $5"
  sed -n "$3,$4p" "$2" | awk -v n="$3" '{ printf "  %4d: %s\n", n + NR - 1, $0 }'
  echo
}
S=$H/hvcc/generators/ir2c/static
L=$H/hvcc/interpreters/pd2hv/libs/pd
echo "# hvcc commit: $(git -C "$H" rev-parse HEAD 2>/dev/null || echo unknown)"
echo
q T1 "$L/timer.pd" 1 31 "timer: inlet 0 (reset) -> currentTime -> the RIGHT inlet (k) of [-]; inlet 1 [t a a]: samplerate -> [/ 1000] -> the right inlet of [/] FIRST, then currentTime -> [-] (now - k) -> [/] -> outlet: (now - reset ts) / (sr / 1000) ms"
q T2 "$L/delay.pd" 1 18 "del: inlet 0 [__switchcase stop]: stop -> clear; anything else -> [t b a a]: right to left: clear, inlet 1 of __delay, then the bang (schedule); inlet 1 -> __delay inlet 1 (ms)"
q T3 "$S/HvControlSystem.c" 19 31 "system: samplerate = (float) hv_getSampleRate; currentTime = (float) msg_getTimestamp(m) (a hv_uint32_t, below)"
q T4 "$S/HvMessage.h" 43 43 "the timestamp is a hv_uint32_t sample index"
q T5 "$S/HvControlBinop.c" 25 29 "binop: subtract f - k; divide (k != 0.0f) ? f / k : 0.0f (in float)"
q T6 "$S/HeavyContext.hpp" 35 39 "getSampleRate is a double; millisecondsToSamples = (hv_uint32_t)(hv_max_f(0.0f, ms) * sampleRate / 1000.0), the product in double"
