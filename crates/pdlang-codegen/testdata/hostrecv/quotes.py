#!/usr/bin/env python3
"""Regenerate hvcc_quotes.txt (receives with no in-patch sender, `list store` `send`, `poly`).

Usage: python3 quotes.py [HVCC_ROOT] > hvcc_quotes.txt
Prints the hvcc source lines these probes rely on, verbatim with line numbers.
Each block is (tag, file, first, last, why, anchor). A block whose first line no longer contains
its anchor text is reported as STALE (a moved hvcc pin is caught); exit 1 then.
(gui-cycle51/quotes.py shape.) The GENERATED C of the target vectors is in hvcc_gen_C.txt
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
R = "hvcc/core/hv2ir/"
C = "hvcc/generators/ir2c/"
L = P + "libs/pd/"

BLOCKS = [
    # --- a receive, with or without an in-patch sender ---------------------------------
    ("R1", P + "PdReceiveObject.py", 47, 62,
     "a control `r` / `receive`: arg 0 = name; arg 1 = `@hv_param` / `@hv_event` (extern) or an int "
     "priority. Nothing here looks for a sender: every receive is built the same way",
     "try:"),
    ("R2", P + "PdReceiveObject.py", 108, 136,
     "to_hv: a `receive` heavy object, name verbatim, extern None unless @hv_param / @hv_event, priority "
     "depth*1000 - instance, scope PUBLIC",
     "def to_hv(self) -> Heavy:"),
    ("R3", R + "HeavyGraph.py", 743, 786,
     "group_control_receivers: EVERY registered `__receive` of a name (sender or not) is grouped under "
     "one new receiver of the top graph; connections sorted by priority (descending)",
     "def group_control_receivers(self) -> None:"),
    ("R4", R + "HeavyGraph.py", 964, 975,
     "get_ir_receiver_dict: every grouped receiver becomes an IR receiver (hash = hv string hash of the "
     "name), with or without a sender",
     "def get_ir_receiver_dict(self)"),
    ("R5", C + "ir2c.py", 321, 322,
     "ir2c: send_receive = ALL IR receivers, sorted by name",
     "# ensure that send_receive dictionary is alphabetised"),
    ("R6", C + "templates/Heavy_NAME.cpp", 95, 107,
     "scheduleMessageForReceiver: a switch over every receiver hash (the only run-time entry by name); "
     "an unknown hash returns. A receive with no in-patch sender is reached ONLY through this switch",
     "void Heavy_{{name}}::scheduleMessageForReceiver"),
    ("R7", R + "HIrSend.py", 45, 61,
     "a `send` NAME resolves its receivers by NAME at COMPILE time (resolve_objects_for_name): an "
     "in-patch `s` calls the receiver's sendMessage directly, never through the hash switch",
     "def get_ir_control_list(self)"),
    # --- every way a message reaches a receiver by a name chosen at RUN time ------------------
    ("S1", P + "PdSendObject.py", 93, 108,
     "`s` with no name: only a WARNING (name ''); a connection into the RIGHT inlet of `s` is an hvcc "
     "ERROR (ERROR_MISSING_REQUIRED_ARGUMENT): hvcc has no run-time-named `s`",
     "def validate_configuration(self) -> None:"),
    ("S2", P + "PdSendObject.py", 110, 131,
     "to_hv: the send name is the creation arg verbatim (a literal; `$0` / `$N` are resolved by pd2hv's "
     "graph args before this)",
     "def to_hv(self) -> Heavy:"),
    ("S3", P + "PdMessageObject.py", 69, 76,
     "`;` remote parts: receiver = the first token of the part (text, fixed at parse time)",
     "# parse remote messages"),
    ("S4", P + "PdParser.py", 853, 860,
     "each remote part becomes a NEW message box + a `send <receiver>` object with that literal name: "
     "a compile-time name like any `s`",
     "for remote in msg_send[index]:"),
    ("S5", C + "static/HvControlList.c", 376, 386,
     "cList_store_send: the ONLY run-time-named send in hvcc's C (grep of static/ and templates/ for "
     "hv_sendMessageToReceiver / scheduleMessageForReceiver: this line, the __hv_init bang, the inQueue "
     "drain). Element 1: a symbol -> hv_string_to_hash, a hash -> itself, else h = 0 (no receiver). "
     "Sends cList_untrim(o->list) with delay 0",
     "static void cList_store_send"),
    ("S6", C + "static/HvControlList.c", 448, 458,
     "`list store` inlet 0, a message whose element 0 is the symbol `send` (after cList_trim): fewer "
     "than 2 elements -> nothing; else cList_store_send. No outlet fires",
     "} else if (!hv_strcmp(s, \"send\")) {"),
    ("S7", C + "static/HeavyContext.cpp", 114, 136,
     "sendMessageToReceiver: timestamp = blockStartTimestamp + delay (delay 0: the START OF THE CURRENT "
     "process() CALL), copied into the INPUT queue (inQueue), not the message queue",
     "bool HeavyContext::sendMessageToReceiver(hv_uint32_t receiverHash, double delayMs"),
    ("S8", C + "templates/Heavy_NAME.cpp", 178, 187,
     "process(): FIRST drain the whole inQueue through scheduleMessageForReceiver (so a list-store send "
     "made during call k reaches its receivers at the start of call k+1), then __hv_bang~",
     "int Heavy_{{name}}::process(float **inputBuffers"),
    ("S9", C + "templates/Heavy_NAME.cpp", 211, 219,
     "then every message with ts < nextBlock is dispatched, chunk by chunk (HV_N_SIMD)",
     "hv_uint32_t nextBlock = blockStartTimestamp;"),
    ("S10", C + "templates/Heavy_NAME.cpp", 251, 263,
     "blockStartTimestamp advances only at the END of process() (dsp and control-only forms alike): it "
     "is the call's first sample for the whole call",
     "blockStartTimestamp = nextBlock;"),
    ("S11", C + "static/HvMessageQueue.c", 82, 101,
     "mq_addMessageByTimestamp: an older timestamp goes BEFORE the head; equal timestamps keep FIFO "
     "order: the drained messages (all stamped with the previous call's start) run first, in send order",
     "HvMessage *mq_addMessageByTimestamp"),
    ("S12", "tests/src/test_control.c", 23, 40,
     "the oracle harness: 48 kHz, BLOCK_SIZE 1024 per hv_processInline call; the print hook prints the "
     "MESSAGE's timestamp (so a drained send prints the start of the call it was made in)",
     "#define BLOCK_SIZE 1024"),
    ("S13", L + "list.pd", 1, 19,
     "`list <op>` = `pd @hv_obj __list $1` (the HvControlList.c object above, type from $1)",
     "#N canvas"),
    # --- poly ------------------------------------------------------------------------------
    ("P1", L + "poly.pd", 1, 40,
     "libs/pd/poly.pd (head): the abstraction pdlang would have to expand (whole file in "
     "hvcc_poly_pd.txt, by gen_c.py's sibling poly_dump.py)",
     "#N canvas"),
]


def main() -> int:
    stale = 0
    print("# hvcc quotes for cycle 52 (w1-hostrecv), regenerated by quotes.py; hvcc root:", H_SHOWN)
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
