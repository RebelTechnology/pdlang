#!/usr/bin/env python3
"""Regenerate hvcc_quotes.txt (host PARAMETERS -- `@hv_param` / `@hv_event`
receives and sends, the `@raw` / deprecated `@owl` attributes, hvcc's parameter metadata).

Usage: python3 quotes.py [HVCC_ROOT] > hvcc_quotes.txt
Prints the hvcc source lines the host-parameter lowering relies on, verbatim with line numbers.
Each block is (tag, file, first, last, why, anchor). A block whose first line no longer contains
its anchor text is reported as STALE (a moved hvcc pin is caught); exit 1 then.
(midiout/quotes.py shape.) hvcc's GENERATED C of the probes and its own result on the
target patches are in hvcc_gen_C.txt / logs/hvcc_targets.log (gen_c.py, which runs hvcc itself).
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
T = G + "templates/"
V = "hvcc/core/hv2ir/"

BLOCKS = [
    # --- pd2hv: the extern receive / send ---------------------------------------------------
    ("P1", P + "PdReceiveObject.py", 47, 101,
     "r / receive: args[1] == '@hv_param' -> extern 'param', '@hv_event' -> 'event', else an int "
     "priority (so an extern receive has no priority); a param's attributes start at min 0.0 max 1.0 "
     "default 0.5 type 'float' and are overwritten IN ORDER from args[2], [3], [4] (float) and [5] "
     "(str) -- a non-number stops the walk with a WARNING (the values read so far stay), a missing "
     "arg stops it silently; then min <= default <= max else an ERROR ('Receiver will not be "
     "exported') and extern None; then, iff the EXACT element '@raw' or '@owl' is among the args, "
     "parse_pd_raw_args' dict is MERGED into the attributes (update: its min/max/default win) and "
     "extern is forced to 'param' (even after a range error); a PdRawException is an ERROR",
     "try:"),
    ("P2", P + "PdReceiveObject.py", 108, 136,
     "to_hv: the receiver name is unchanged for r / receive; priority = depth * 1000 - instance "
     "when unset; Heavy type 'receive' with args name / extern / attributes / priority",
     "def to_hv(self) -> Heavy:"),
    ("P3", P + "PdSendObject.py", 41, 91,
     "s / send: the SAME extern / attribute / range / @raw rules as the receive ('Send will not be "
     "exported'); no priority",
     "try:"),
    ("P4", P + "PdSendObject.py", 93, 131,
     "validate_configuration: a send with no inlet connection is a WARNING_USELESS_OBJECT 'will be "
     "removed'; a connection into the right inlet is an ERROR; to_hv: type 'send', args name / extern "
     "/ attributes",
     "def validate_configuration(self) -> None:"),
    ("P5", P + "PdRaw.py", 22, 77,
     "replace_owl: EVERY arg's substring 'owl' -> 'raw' (also inside the @raw value: '@owl Bowl' gives "
     "raw 'Braw'); parse_pd_raw_args: min 0.0 max 1.0; for each of '@raw' '@raw_min' '@raw_max' "
     "'@raw_default' '@raw_param' present (a SET: iteration order is Python's string-hash order): "
     "'@raw' / '@raw_param' -> raw = the next arg (missing: PdRawException); '@raw' then tries "
     "min/max/default = float of the 3 args after the value (an IndexError / ValueError on ANY of them "
     "keeps the defaults for the rest, the ones read stay); '@raw_min/max/default' -> float of the next "
     "arg (non-numeric or missing: PdRawException); finally default = (max - min) / 2.0 if never set "
     "(NOT the midpoint); no range check",
     "def replace_owl(args: list) -> list:"),
    # --- hv2ir --------------------------------------------------------------------------------
    ("V1", V + "HIrReceive.py", 38, 43,
     "an extern receive name must match no \\W (only [A-Za-z0-9_]): else an ERROR",
     "if args is not None and args[\"extern\"]:"),
    ("V2", V + "HIrSend.py", 38, 61,
     "the same name rule for an extern send; its IR carries extern / attributes / hash / display and "
     "a code name with a leading '_' when the name starts with a digit",
     "if args is not None and args[\"extern\"]:"),
    ("V3", V + "HeavyGraph.py", 743, 786,
     "group_control_receivers: all receives of one name become ONE receiver; its extern = the one "
     "non-None extern of the group (two different ones: ERROR 'conflicting extern types'); its "
     "attributes = the first non-empty attribute dict (any other non-empty one different: ERROR "
     "'Conflicting min/max/default values'); the receivers fire in priority order",
     "def group_control_receivers(self) -> None:"),
    ("V4", V + "HeavyGraph.py", 964, 975,
     "get_ir_receiver_dict: key = name with a leading '_' if it starts with a digit, display = the "
     "name, hash = 0x%X of get_hash(name), extern, attributes",
     "def get_ir_receiver_dict(self) -> Dict[str, IRReceiver]:"),
    ("V5", V + "HeavyLangObject.py", 378, 405,
     "get_hash: MurmurHash2 of the utf-8 name (= hv_string_to_hash)",
     "def get_hash(cls, x: Union[str, float, int]) -> int:"),
    # V6 / V7 were added AFTER the first oracle run: witch-template's descriptor showed hvcc drops its two
    # unconnected `r ButtonN @owl BN` receives (see the fragment).
    ("V6", V + "HLangReceive.py", 40, 57,
     "reduce: a receive whose outlets have NO connection (format '_') is REMOVED with a warning ('this one is "
     "being removed') -- before group_control_receivers, HIrReceive's name rule and the metadata, so an "
     "unconnected extern receive is never exported",
     "def reduce(self) -> Optional[tuple]:"),
    ("V7", V + "HLangSend.py", 40, 65,
     "reduce: a send whose inlet has NO connection is REMOVED the same way ('doesn't have any inputs'), so an "
     "unconnected extern send is never exported",
     "def reduce(self) -> Optional[tuple]:"),
    # --- the hvcc stage -------------------------------------------------------------------------
    ("C1", "hvcc/compiler.py", 64, 77,
     "check_extern_name_conflicts: two keys of one list (sorted) equal after upper() -> an hvcc-stage "
     "ERROR (test_extern_names_capitals: keys '_1_Test' and '_1_test')",
     "def check_extern_name_conflicts("),
    ("C2", "hvcc/compiler.py", 119, 176,
     "generate_extern_info: inParam = receivers with extern 'param', inEvent = 'event' (sorted by key); "
     "outParam / outEvent = the extern SENDS, deduplicated by name (first wins), sorted, the MIDI "
     "output names filtered from outParam; each list checked for capital conflicts",
     "def filter_midi_from_out_parameters("),
    # --- ir2c: the generated C ------------------------------------------------------------------
    ("G1", G + "ir2c.py", 321, 322,
     "send_receive = the receiver dict sorted by key (the order of getParameterInfo's indices)",
     "# ensure that send_receive dictionary is alphabetised by the receiver key"),
    ("G2", G + "ControlSend.py", 34, 62,
     "an extern send's generated function calls the send hook (name, hash, the message as it arrived) "
     "FIRST, then the in-patch receivers of the name",
     "def get_C_impl("),
    ("G3", T + "Heavy_NAME.cpp", 61, 70,
     "the constructor: numBytes, then ONLY the __hv_init bang (the loadbangs) is scheduled. Nothing "
     "sends a parameter's default to its receiver: the default is metadata only",
     "Heavy_{{name}}::Heavy_{{name}}("),
    ("G4", T + "Heavy_NAME.cpp", 95, 142,
     "scheduleMessageForReceiver (a host message to a hash: every grouped receiver; unknown hash: "
     "dropped) and getParameterInfo: index i = the i-th EXTERN RECEIVER of send_receive (sends are NOT "
     "listed); name = display, hash; param -> PARAMETER_IN with min / max / default; event -> EVENT_IN "
     "with 0 / 0 / 0; any other index -> 'invalid parameter index', hash 0, PARAMETER_IN, 0 / 0 / 0; "
     "returns the number of extern receivers; info == nullptr: just the count",
     "void Heavy_{{name}}::scheduleMessageForReceiver("),
    ("G5", T + "Heavy_NAME.h", 16, 46,
     "the header enums: Hv_<name>_ParameterIn / _ParameterOut / _EventIn / _EventOut, one member "
     "HV_<NAME>_<KIND>_<KEY upper> = hash per extern",
     "{% if externs.parameters.inParam|length > 0 -%}"),
    # --- the host API ---------------------------------------------------------------------------
    ("H1", S + "HvHeavy.h", 37, 54,
     "HvParameterType: PARAMETER_IN 0, PARAMETER_OUT 1, EVENT_IN 2, EVENT_OUT 3; HvParameterInfo "
     "{name, hash, type, minVal, maxVal, defaultVal} -- no raw attribute; HvSendHook_t(context, "
     "sendName, sendHash, msg)",
     "typedef enum {"),
    ("H2", S + "HvHeavy.cpp", 169, 177,
     "hv_sendBangToReceiver / hv_sendFloatToReceiver -> the context's methods",
     "HV_EXPORT bool hv_sendBangToReceiver("),
    ("H3", S + "HeavyContext.cpp", 68, 80,
     "sendBangToReceiver / sendFloatToReceiver: a 1-element message (bang / float) through "
     "sendMessageToReceiver with delay 0.0",
     "bool HeavyContext::sendBangToReceiver("),
    ("H4", S + "HeavyContext.cpp", 114, 137,
     "sendMessageToReceiver: ts = blockStartTimestamp + (hv_uint32_t)(max(0, delayMs) * (sr / 1000)); "
     "the message is copied into the INPUT queue (drained at the next process(), cycle 54 [Q4])",
     "bool HeavyContext::sendMessageToReceiver("),
    ("H5", S + "HvHeavy.cpp", 284, 287,
     "hv_getParameterInfo -> the generated getParameterInfo",
     "HV_EXPORT int hv_getParameterInfo("),
]


def main() -> int:
    stale = 0
    print("# hvcc quotes for cycle 58 (w1-hvparam), generated by quotes.py -- do not edit by hand")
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
