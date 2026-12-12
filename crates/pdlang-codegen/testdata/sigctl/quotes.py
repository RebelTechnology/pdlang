#!/usr/bin/env python3
"""Regenerate hvcc_quotes.txt (signal -> control: `snapshot~`, the control half
of a sub-patch `inlet~`, `threshold~`).

Usage: python3 quotes.py [HVCC_ROOT] > hvcc_quotes.txt
Prints the hvcc source lines the signal -> control lowering relies on, verbatim with line numbers.
Each block is (tag, file, first, last, why, anchor). A block whose first line no longer contains
its anchor text is reported as STALE (a moved hvcc pin is caught); exit 1 then.
(hostrecv/quotes.py shape.) The GENERATED C of the two target vectors is in
hvcc_gen_C.txt (gen_c.py, which runs hvcc itself).
"""
import os
import sys
from pathlib import Path

if len(sys.argv) > 1:
    H, H_SHOWN = Path(sys.argv[1]), sys.argv[1]
elif os.environ.get("PDLANG_HVCC_SRC"):
    H, H_SHOWN = Path(os.environ["PDLANG_HVCC_SRC"]), "$PDLANG_HVCC_SRC"
else:
    sys.stderr.write("quotes.py: PDLANG_HVCC_SRC (the hvcc checkout) is not set and no HVCC_ROOT given\n")
    sys.exit(2)
P = "hvcc/interpreters/pd2hv/"
R = "hvcc/core/hv2ir/"
C = "hvcc/generators/ir2c/"
S = C + "static/"
L = P + "libs/pd/"

BLOCKS = [
    # --- snapshot~ ---------------------------------------------------------------------------
    ("N1", L + "snapshot~.pd", 1, 14,
     "libs/pd/snapshot~.pd: ONE inlet `inlet~ -~>` (mixed) wired to BOTH inlets of `__sample~f`: a signal "
     "connection resolves to inlet 0 (the sampled signal), a message to inlet 1 (PdGraph resolves `-~>` by "
     "the destination inlet, [L2]); outlet 0 = __sample~f's message outlet",
     "#N canvas"),
    ("N2", S + "HvSignalSample.c", 26, 49,
     "sSample_onMessage: ANY message (bang, float, symbol: its content is not read) stores its TIMESTAMP "
     "in o->i. __hv_sample_f, run once per signal chunk (HV_N_SIMD samples) AFTER that chunk's messages: "
     "if o->i is set, read the chunk's input at lane (i & mask) (HV_SIMD_NONE: the one sample), schedule a "
     "float at ts = (i + HV_N_SIMD) & ~mask (NONE: i + 1, 'start of next block'), reset o->i. So several "
     "messages before one chunk give ONE output (the last timestamp)",
     "void sSample_onMessage"),
    ("N3", S + "HvSignalSample.h", 26, 28,
     "SignalSample is ONE timestamp (no queue of pending reads)",
     "typedef struct SignalSample {"),
    # --- threshold~ --------------------------------------------------------------------------
    ("T1", L + "threshold~.pd", 1, 33,
     "libs/pd/threshold~.pd: inlet 0 `inlet~ -~>` (x 27) -> __schmitt~f inlet 0 (signal) AND -> "
     "`__switchcase set` -> `slice 1 1` -> __schmitt~f inlet 1; inlet 1 `inlet` (x 262) -> __schmitt~f "
     "inlet 2; outlets 0 / 1 = __schmitt~f outlets 0 (trigger) / 1 (rest); args $1..$4 = trigValue, "
     "trigDebounce, restValue, restDebounce, @hv_arg default 0",
     "#N canvas"),
    ("T2", S + "HvControlSlice.c", 25, 45,
     "cSlice_onMessage inlet 0: x = min(numElements - i, n) elements from index i (here i = 1, n = 1: at "
     "most ONE element); i >= numElements -> a bang out of outlet 1 (unconnected in threshold~.pd)",
     "void cSlice_onMessage"),
    ("T3", S + "HvSignalSchmitt.c", 19, 52,
     "sSchmitt_init: tDeb / rDeb clamped >= 0, state 0, debounceCounter 0. onMessage inlet 1 needs >= 4 "
     "elements (the `slice 1 1` output has 1, so hvcc's `set` NEVER changes the thresholds); inlet 2: a "
     "float sets state = (f != 0) ? 1 : 0 and debounceCounter = 0; anything else ignored",
     "hv_size_t sSchmitt_init"),
    ("T4", S + "HvSignalSchmitt.h", 39, 77,
     "__hv_schmitt_f, PER SAMPLE inside each chunk: the counter decrements first; triggered + val < rVal + "
     "counter 0 -> state 0, a bang out of outlet 1 at currentSample, counter = (int)(rDeb * sr / 1000.0f) "
     "(float * double -> double); idle + val >= tVal + counter 0 -> state 1, bang out of outlet 0, counter "
     "= (int)(tDeb * sr / 1000.0f). currentSample = blockStart + processedSamples (reset when the block "
     "start moves) = the absolute sample index",
     "static inline void __hv_schmitt_f"),
    ("T5", S + "HvHeavy.cpp", 135, 138,
     "hv_getSampleRate returns a DOUBLE (so the debounce product is computed in double)",
     "HV_EXPORT double hv_getSampleRate"),
    ("T6", S + "HeavyContext.hpp", 35, 37,
     "getCurrentSample() = blockStartTimestamp: the process() call's first sample for the whole call",
     "double getSampleRate()"),
    # --- inlet~ in a sub-patch (the mixed signal + message inlet) --------------------------------
    ("L1", P + "PdLetObject.py", 36, 53,
     "inlet~: outlet 0 has the arg's type or the default signal type; OUTLET 1 IS A CONTROL OUTLET (`-->`); "
     "to_hv: a heavy `inlet` with index = let_index",
     "def get_outlet_connection_type"),
    ("L2", P + "PdGraph.py", 78, 116,
     "add_object: inlet / inlet~ objects share ONE let index sequence sorted by x; add_parsed_connection: a "
     "`-~>` outlet resolves to the DESTINATION inlet's type",
     "def add_object"),
    ("L3", R + "HIrInlet.py", 39, 73,
     "HIrInlet: a MESSAGE into a graph inlet goes to every CONTROL connection of every outlet "
     "(get_ir_on_message); outlet 1 is always `-->`; outlet 0 takes the type of the parent's incident "
     "SIGNAL connection (control `-->` when there is none)",
     "def get_ir_on_message"),
    # --- ordering ------------------------------------------------------------------------------
    ("O1", C + "templates/Heavy_NAME.cpp", 211, 251,
     "process(): per chunk of HV_N_SIMD samples, FIRST every message with ts < chunk end, THEN the signal "
     "functions (so __hv_sample_f / __hv_schmitt_f see the messages of their own chunk; a message they "
     "schedule runs before a later chunk)",
     "hv_uint32_t nextBlock = blockStartTimestamp;"),
    ("O2", S + "HvSignalVar.c", 21, 45,
     "sig~ (`__var~f`): only a float element 0 sets v (HV_SIMD_NONE `o->v = k`)",
     "static void sVarf_update"),
    ("O3", "tests/test_control.py", 336, 337,
     "test_inlet: default num_iterations",
     "def test_inlet(self):"),
    ("O4", "tests/test_control.py", 367, 368,
     "test_threshold: num_iterations=120 (120 x 1024 samples)",
     "def test_threshold(self):"),
]


def main() -> int:
    stale = 0
    print("# hvcc quotes for cycle 53 (w1-sigctl), regenerated by quotes.py; hvcc root:", H_SHOWN)
    for tag, rel, a, b, why, anchor in BLOCKS:
        lines = (H / rel).read_text().splitlines()
        ok = anchor in lines[a - 1]
        if not ok:
            stale += 1
        print()
        print(f"=== [{tag}] {rel}:{a}-{b} — {why}{'' if ok else '   *** STALE: anchor not on first line ***'}")
        for i in range(a, min(b, len(lines)) + 1):
            print(f"{i:5d}| {lines[i - 1]}")
    print()
    print(f"# blocks={len(BLOCKS)} stale={stale}")
    return 1 if stale else 0


if __name__ == "__main__":
    sys.exit(main())
