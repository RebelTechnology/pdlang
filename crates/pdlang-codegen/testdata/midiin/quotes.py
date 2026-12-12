#!/usr/bin/env python3
"""Regenerate hvcc_quotes.txt (host message input + MIDI input objects, hvcc `tests/test_midi.py`).

Usage: python3 quotes.py [HVCC_ROOT] > hvcc_quotes.txt
Prints the hvcc source lines the MIDI input lowering relies on, verbatim with line numbers.
Each block is (tag, file, first, last, why, anchor). A block whose first line no longer contains
its anchor text is reported as STALE (a moved hvcc pin is caught); exit 1 then.
(sigctl/quotes.py shape.) The GENERATED C of three vectors is in hvcc_gen_C.txt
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
T = "hvcc/generators/ir2c/templates/"
L = P + "libs/pd/"

BLOCKS = [
    # --- the test driver --------------------------------------------------------------------
    ("D1", "tests/test_midi.py", 29, 79,
     "the 14 vectors: setUpClass builds create_test_midi with clang++ and runs it in tests/src (-> "
     "tests/src/test_midi.mid); every test is _test_midi_patch(<file>); test_midiin is @unittest.SkipTest",
     "def setUpClass(cls):"),
    ("D2", "tests/framework/base_midi.py", 31, 46,
     "compile_and_run: the executable gets ONE argument, the .mid path (no iteration count)",
     "def compile_and_run("),
    ("D3", "tests/framework/base_midi.py", 85, 164,
     "_test_midi_patch: hvcc's C + test_midi.cpp + the midifile sources; result == golden line for line, "
     "HV_SIMD_NONE always, + SSE / SSE_FMA / AVX on x86",
     "def _test_midi_patch("),
    ("D4", "tests/src/test_midi.cpp", 27, 36,
     "BLOCK_SIZE 1024; the receiver hashes the host addresses (HV_HASH_NOTEIN = hash('__hv_notein') etc.)",
     "#define BLOCK_SIZE 1024"),
    ("D5", "tests/src/test_midi.cpp", 66, 160,
     "printHook prints '[@ %.3f] %s: %s' (ms of the message's timestamp); main: 48 kHz, ONE iteration: every "
     "event of track 0 in file order -> sendMessageToReceiverV(<hash>, delay 0, 'fff'/'ff', ...) BEFORE the "
     "one hv_processInline of 1024 samples. Argument order per status: note off -> NOTEIN (data1, 0, ch); "
     "note on -> NOTEIN (data1, data2, ch); 0xA0 -> POLYTOUCHIN (data2, data1, ch); 0xB0 -> CTLIN (data2, "
     "data1, ch); 0xC0 -> PGMIN (data1, ch); 0xD0 -> TOUCHIN (data1, ch); 0xE0 -> BENDIN ((data2 << 7) | "
     "data1, ch); ch = status & 0x0f (0-based). A status in mrtSet (incl. 0xFF, the end-of-track meta "
     "event) -> MIDIREALTIMEIN 'ff' with ONE vararg (the 2nd float is undefined). HV_HASH_MIDIIN is never "
     "sent",
     "void printHook("),
    ("D6", "tests/src/create_test_midi.cpp", 30, 249,
     "the event list: tpq 120, absolute ticks; melody ch 0 / bass ch 1 note on+off (velocity 64), CC 13 on "
     "ch 0, CC 15 on ch 1, CC 13 on ch 2, pitch bend ch 0 / ch 1, polytouch note 22 ch 0 / ch 1, program "
     "change ch 0 / ch 1, channel pressure ch 0 / ch 1; then sortTracks() (the ORDER hvcc's main sends "
     "them in is the sorted track 0, read back by midifile)",
     "int main(int argc, char** argv) {"),
    # --- the input queue -------------------------------------------------------------------
    ("Q1", S + "HeavyContext.cpp", 90, 137,
     "sendMessageToReceiverV builds the message ('f' = (float) va_arg double) and calls sendMessageToReceiver: "
     "ts = blockStartTimestamp + (hv_uint32_t) (max(0, delayMs) * (sr / 1000.0)) (f64), copied into the "
     "INPUT ring buffer inQueue (inQueueKb); a full queue drops the message (returns false)",
     "bool HeavyContext::sendMessageToReceiverV("),
    ("Q2", T + "Heavy_NAME.cpp", 61, 69,
     "the constructor schedules the __hv_init bang (every loadbang) at ts 0 into the message queue mq",
     "Heavy_{{name}}::Heavy_{{name}}(double sampleRate"),
    ("Q3", T + "Heavy_NAME.cpp", 95, 107,
     "scheduleMessageForReceiver: a switch over the receiver hashes; each receiver object of that name "
     "gets the message via mq_addMessageByTimestamp at the message's own ts; an unknown hash: return "
     "(dropped)",
     "void Heavy_{{name}}::scheduleMessageForReceiver("),
    ("Q4", T + "Heavy_NAME.cpp", 178, 186,
     "process() FIRST drains inQueue into mq (scheduleMessageForReceiver per message, in send order)",
     "int Heavy_{{name}}::process("),
    ("Q5", T + "Heavy_NAME.cpp", 211, 220,
     "then, per HV_N_SIMD chunk, every mq message with ts < chunk end is dispatched before the chunk",
     "hv_uint32_t nextBlock = blockStartTimestamp;"),
    ("Q6", S + "HvMessageQueue.c", 82, 122,
     "mq_addMessageByTimestamp: ordered by ts, FIFO among equal ts (a new message goes after every queued "
     "one with the same ts) -> the loadbang (queued in the ctor) runs before the host messages drained at "
     "ts 0; host messages keep their send order",
     "HvMessage *mq_addMessageByTimestamp("),
    ("Q7", S + "HvUtils.c", 19, 50,
     "hv_string_to_hash: MurmurHash2 (the receiver identity the host addresses)",
     "hv_uint32_t hv_string_to_hash(const char *str) {"),
    # --- pd2hv: the MIDI input objects -------------------------------------------------------
    ("C1", "hvcc/compiler.py", 79, 92,
     "hvcc's list of MIDI input receivers (__hv_bendin ... __hv_touchin): the names the libs/pd objects "
     "receive on",
     "def count_midi_objects("),
    ("A1", P + "PdParser.py", 756, 793,
     "__resolve_object_args: inside an abstraction a `\\$k` with no creation arg and no @hv_arg default is "
     "replaced by \"0\" (so `notein` = `notein 0`); creation args beyond the highest `\\$k` are not read",
     "resolved_obj_args = list(obj_args)"),
    ("L1", L + "notein.pd", 1, 39,
     "notein: r __hv_notein -> unpack f f f (outlets right to left); channel = $3 + 1; loadbang -> i $1 -> "
     "== 0 (no arg: pitch / velocity pass) and -> == (channel filter); outlet 2 = max 1 of channel",
     "#N canvas"),
    ("L2", L + "ctlin.pd", 1, 94,
     "ctlin: r __hv_ctlin -> unpack f f f (value, cc#, channel); the 0 / 1 / 2 arg cases built from "
     "spigots fed by a loadbang (`t a a` -> i $1, i $2)",
     "#N canvas"),
    ("L3", L + "bendin.pd", 1, 39,
     "bendin: r __hv_bendin -> unpack f f (bend, channel), channel + 1, the $1 channel filter",
     "#N canvas"),
    ("L4", L + "pgmin.pd", 1, 41,
     "pgmin: r __hv_pgmin -> unpack f f; outlet 0 = program + 1",
     "#N canvas"),
    ("L5", L + "touchin.pd", 1, 39,
     "touchin: r __hv_touchin -> unpack f f (pressure, channel)",
     "#N canvas"),
    ("L6", L + "polytouchin.pd", 1, 41,
     "polytouchin: r __hv_polytouchin -> unpack f f f (value, note, channel)",
     "#N canvas"),
    ("L7", L + "midiin.pd", 1, 11,
     "midiin: r __hv_midiin -> unpack f f (byte, port + 1); no loadbang, no filter",
     "#N canvas"),
    ("L8", L + "midirealtimein.pd", 1, 9,
     "midirealtimein: r __hv_midirealtimein -> unpack f f (byte, port; NO + 1)",
     "#N canvas"),
]


def main() -> int:
    stale = 0
    print("# hvcc quotes for cycle 54 (w1-midiin), regenerated by quotes.py; hvcc root:", H_SHOWN)
    for tag, f, a, b, why, anchor in BLOCKS:
        path = H / f
        lines = path.read_text(errors="replace").splitlines()
        first = lines[a - 1] if 0 < a <= len(lines) else ""
        ok = anchor in first
        if not ok:
            stale += 1
        print(f"\n## [{tag}] {f}:{a}-{b}{'' if ok else '  *** STALE: anchor not on the first line ***'}")
        print(f"# why: {why}")
        for i in range(a, min(b, len(lines)) + 1):
            print(f"{i:5d}  {lines[i - 1]}")
    print(f"\n# blocks={len(BLOCKS)} stale={stale}")
    return 1 if stale else 0


if __name__ == "__main__":
    sys.exit(main())
