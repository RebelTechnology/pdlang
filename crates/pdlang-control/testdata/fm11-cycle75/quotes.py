#!/usr/bin/env python3
"""Regenerate hvcc_quotes.txt (cycle 75, w1-fm11, B77 (a) + B82): the hvcc facts the pending-slot proof rests on
(design.txt [D1]-[D3], [M1]). Quoted BEFORE any implementation commit of this cycle (DoD a).

Usage: python3 quotes.py [HVCC_ROOT] > hvcc_quotes.txt
Blocks (tag, file, first, last, why, anchor): a block whose first line no longer holds its anchor is STALE (exit 1).
"""
import sys
from pathlib import Path

H = Path(sys.argv[1] if len(sys.argv) > 1 else
         "/work/crew/workspace/owl-hvcc-migration/upstream/hvcc")
G = "hvcc/generators/ir2c/"
S = G + "static/"
L = "hvcc/interpreters/pd2hv/libs/pd/"

BLOCKS = [
    ("D1", S + "HvControlDelay.c", 25, 64,
     "inlet 0: flush / clear / schedule at ts + o->delay into the FIRST FREE of __HV_DELAY_MAX_MESSAGES (8) slots; "
     "hv_assert on a 9th", "void cDelay_onMessage("),
    ("D2", S + "HvControlDelay.c", 67, 81,
     "inlet 1: delay = hv_millisecondsToSamples(ms); inlet 2: delay = (hv_uint32_t) hv_max_f(0.0f, v); a new delay "
     "applies to LATER messages only", "    case 1: {"),
    ("D3", S + "HvControlDelay.c", 85, 92,
     "a delivered message's slot is freed (called first in the delay's sendMessage, D4)",
     "void cDelay_clearExecutingMessage("),
    ("D4", G + "ControlDelay.py", 70, 77,
     "the generated cDelay_<id>_sendMessage clears the executing message BEFORE its outlet's receivers run",
     "        send_message_list = ["),
    ("D5", S + "HeavyContext.hpp", 39, 39,
     "millisecondsToSamples = (hv_uint32_t)(hv_max_f(0.0f, ms) * sampleRate / 1000.0), the product in double",
     "  hv_uint32_t millisecondsToSamples"),
    ("D6", S + "HvUtils.h", 201, 201, "hv_assert = assert: no NDEBUG in the harness -> a 9th message ABORTS",
     "#define hv_assert(e) assert(e)"),
    ("D7", S + "HvUtils.h", 234, 234, "hv_max_f = fmaxf (fmaxf(0, NaN) = 0)", "#define hv_max_f(a, b) fmaxf(a, b)"),
    ("M1", L + "metro.pd", 1, 41,
     "metro: a tick [t a a] re-arms the __delay (right outlet) BEFORE the bang goes out; the period inlet -> [f] -> "
     "[*] (samplerate~ / 1000 stored by the loadbang) -> [max 1] -> __delay inlet 2 (samples)", "#N canvas"),
    ("P1", L + "pipe.pd", 1, 12, "pipe = one __delay $1: inlet 0 -> schedule, inlet 1 -> ms", "#N canvas"),
]


def main() -> int:
    stale = 0
    print(f"# hvcc quotes (cycle 75, w1-fm11) from {H}")
    for tag, f, a, b, why, anchor in BLOCKS:
        lines = (H / f).read_text().splitlines()
        ok = lines[a - 1].startswith(anchor)
        stale += 0 if ok else 1
        print(f"\n[{tag}] {f}:{a}-{b}{'' if ok else '  STALE'} -- {why}")
        for i in range(a, b + 1):
            print(f"{i:5}: {lines[i - 1]}")
    return 1 if stale else 0


if __name__ == "__main__":
    sys.exit(main())
