#!/usr/bin/env python3
"""Regenerate hvcc_quotes.txt (the host OUTPUT hook + MIDI output objects, hvcc `tests/test_midi_out.py`).

Usage: python3 quotes.py [HVCC_ROOT] > hvcc_quotes.txt
Prints the hvcc source lines the MIDI output lowering relies on, verbatim with line numbers.
Each block is (tag, file, first, last, why, anchor). A block whose first line no longer contains
its anchor text is reported as STALE (a moved hvcc pin is caught); exit 1 then.
(midiin/quotes.py shape.) The GENERATED C of three vectors is in hvcc_gen_C.txt
(gen_c.py, which runs hvcc itself).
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
S = "hvcc/generators/ir2c/static/"
G = "hvcc/generators/ir2c/"
L = P + "libs/pd/"

BLOCKS = [
    # --- the test driver --------------------------------------------------------------------
    ("D1", "tests/test_midi_out.py", 24, 81,
     "the 14 vectors: same base class (TestPdMIDIBase) and the same create_test_midi setUpClass as "
     "test_midi.py; MIDI_RUNNER_SOURCE = test_midi_out.cpp; test_midiout is @unittest.SkipTest",
     "class TestPdMIDIOutPatches(TestPdMIDIBase):"),
    ("D2", "tests/framework/base_midi.py", 85, 164,
     "_test_midi_patch: hvcc's C + MIDI_RUNNER_SOURCE + the midifile sources; result == golden line for "
     "line, HV_SIMD_NONE always (+ SSE / SSE_FMA / AVX on x86)",
     "def _test_midi_patch("),
    ("D3", "tests/src/test_midi_out.cpp", 27, 45,
     "the OUT hashes the send hook switches on: HV_HASH_NOTEOUT 0xD1D4AC2 (= hash('__hv_noteout')), "
     "CTLOUT 0xE5E2A040, POLYTOUCHOUT 0xD5ACA9D1, PGMOUT 0x8753E39E, TOUCHOUT 0x476D4387, BENDOUT "
     "0xE8458013, MIDIOUT 0x6511DE55, MIDIOUTPORT 0x165707E4 (no case: ignored)",
     "#define BLOCK_SIZE 1024"),
    ("D4", "tests/src/test_midi_out.cpp", 66, 117,
     "sendHook: ts = hv_samplesToMilliseconds(msg ts) printed '%.3f'; each case reads FIXED float "
     "indices: noteout (0 note, 1 velocity, 2 channel), ctlout (0 value, 1 cc, 2 channel), polytouchout "
     "(0 value, 1 note, 2 channel), pgmout (0 pgm, 1 channel), touchout (0 value, 1 channel), bendout "
     "(0 value, 1 channel), midiout (0 byte); every value printed '%.0f'; any other hash: nothing",
     "void sendHook("),
    ("D5", "tests/src/test_midi_out.cpp", 119, 209,
     "main: IDENTICAL to test_midi.cpp's main (same 48 kHz context, same event loop over track 0, same "
     "sendMessageToReceiverV calls, one hv_processInline of 1024) except hv_setSendHook instead of "
     "hv_setPrintHook (NO print hook: a print in the patch prints nothing). Diffed by gen_c.py",
     "int main(int argc, const char *argv[]) {"),
    ("D6", "tests/src/test_midi.cpp", 66, 78,
     "test_midi.cpp's printHook and the one line its main differs in (hv_setPrintHook)",
     "void printHook("),
    # --- the MIDI output abstractions --------------------------------------------------------
    ("L1", L + "noteout.pd", 1, 22,
     "noteout: inlet note -> unpack f f f (outlet 0 -> pack 0 HOT, 1 -> pack 1, 2 -> f \\$1); inlet vel "
     "-> pack 1; inlet channel -> f \\$1; loadbang -> f \\$1; f -> - 1 -> max (k 0) -> pack 2; pack f f f "
     "-> s __hv_noteout @hv_param",
     "#N canvas"),
    ("L2", L + "ctlout.pd", 1, 27,
     "ctlout: inlet value -> unpack f f f (0 -> pack 0, 1 -> f \\$1 (cc), 2 -> f \\$2 (channel)); inlet "
     "cc -> f \\$1 -> pack 1; inlet channel -> f \\$2 -> - 1 -> max -> pack 2; loadbang -> t b b (right "
     "f \\$2, left f \\$1); -> s __hv_ctlout @hv_param",
     "#N canvas"),
    ("L3", L + "bendout.pd", 1, 21,
     "bendout: inlet bend -> unpack f f (0 -> + 8192 -> pack 0, 1 -> f \\$1); inlet channel -> f \\$1; "
     "loadbang -> f \\$1; f -> - 1 -> max -> pack 1; pack f f -> s __hv_bendout @hv_param",
     "#N canvas"),
    ("L4", L + "pgmout.pd", 1, 23,
     "pgmout: inlet program -> unpack f f (0 -> - 1 -> max -> pack 0, 1 -> f \\$1); channel as bendout; "
     "pack f f -> s __hv_pgmout @hv_param",
     "#N canvas"),
    ("L5", L + "touchout.pd", 1, 19,
     "touchout: inlet touch -> unpack f f (0 -> pack 0, 1 -> f \\$1); channel as bendout; -> s "
     "__hv_touchout @hv_param",
     "#N canvas"),
    ("L6", L + "polytouchout.pd", 1, 22,
     "polytouchout: inlet touch -> unpack f f f (0 -> pack 0, 1 -> pack 1, 2 -> f \\$1); inlet note -> "
     "pack 1; channel as noteout; -> s __hv_polytouchout @hv_param",
     "#N canvas"),
    ("L7", L + "midiout.pd", 1, 13,
     "midiout: inlet data -> s __hv_midiout @hv_param (ANY message, unconverted); loadbang -> f \\$1 -> "
     "s __hv_midioutport @hv_param at the loadbang instant (test-midiout is @SkipTest upstream)",
     "#N canvas"),
    # --- how `s __hv_<x>out @hv_param` reaches the hook -------------------------------------
    ("P1", P + "PdSendObject.py", 37, 52,
     "a control `s NAME @hv_param` is an EXTERN send (extern_type 'param'); `@hv_event` = 'event'",
     "self.__send_name = \"\""),
    ("P2", P + "PdSendObject.py", 54, 65,
     "@hv_param attributes default min 0 / max 1 / default 0.5 (only read when given; the libs give none)",
     "if self.__extern_type == \"param\":"),
    ("P3", P + "PdSendObject.py", 110, 131,
     "to_hv: heavy `send` with args name (unchanged for s/send) and extern",
     "def to_hv(self) -> Heavy:"),
    ("P4", P + "PdUnpackObject.py", 40, 80,
     "unpack f f f = one __slice i 1 per argument: a 1-element message reaches only slice 0's outlet 0 "
     "(the others take their failure outlet, unconnected)",
     "def to_hv(self) -> Heavy:"),
    ("G1", G + "ControlSend.py", 29, 63,
     "an extern send's generated function: FIRST `if (_c->getSendHook() != nullptr) "
     "_c->getSendHook()(_c, \"<name>\", <hash>, m);` (synchronously, with the message as it arrives), "
     "THEN the in-patch receivers of the name",
     "@classmethod"),
    ("G2", S + "HvControlPack.c", 39, 67,
     "cPack_onMessage: inlet 0 stores the floats and sends o->msg with the INCOMING message's timestamp "
     "(so the hook sees the dispatch's ts); other inlets store only",
     "void cPack_onMessage("),
    ("G3", S + "HvControlPrint.c", 19, 25,
     "cPrint_onMessage: the print hook is called synchronously too (same dispatch order as the send hook)",
     "void cPrint_onMessage("),
    ("G4", S + "HvHeavy.h", 53, 53,
     "the send hook's signature: (context, sendName, sendHash, msg)",
     "typedef void (HvSendHook_t)"),
    ("G5", S + "HvHeavy.cpp", 160, 163,
     "hv_setSendHook stores the hook (test_midi_out.cpp sets it after construction)",
     "HV_EXPORT void hv_setSendHook("),
    ("G6", S + "HeavyContext.cpp", 48, 50,
     "outQueueKb 0 (test_midi_out.cpp's hv_heavy_new_with_options(48000.0, 10, 11, 0)): no default send "
     "hook / out queue -> the user's hook is called directly from the dispatch",
     "// if outQueueKb is positive"),
]


def main() -> int:
    stale = 0
    print("# hvcc quotes for cycle 55 (w1-midiout), generated by quotes.py -- do not edit by hand")
    print(f"# hvcc root: {H_SHOWN}")
    for tag, rel, a, b, why, anchor in BLOCKS:
        p = H / rel
        try:
            text = p.read_text().splitlines()
        except OSError as e:
            print(f"\n[{tag}] {rel}:{a}-{b}  MISSING ({e})")
            stale += 1
            continue
        first = text[a - 1] if a - 1 < len(text) else ""
        ok = anchor in first
        if not ok:
            stale += 1
        print(f"\n[{tag}] {rel}:{a}-{b}{'' if ok else '  STALE (anchor ' + repr(anchor) + ' not on line ' + str(a) + ')'}")
        print(f"# why: {why}")
        for i in range(a, min(b, len(text)) + 1):
            print(f"{i:5d}  {text[i - 1]}")
    print(f"\n# blocks={len(BLOCKS)} stale={stale}")
    return 1 if stale else 0


if __name__ == "__main__":
    sys.exit(main())
