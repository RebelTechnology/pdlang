#!/usr/bin/env python3
"""quotes84.py -- the hvcc source quotes behind cycle 84's w1-dac work (BACKLOG B92: several [dac~] objects summed
into the shared output buffers; B93: threshold~'s bang made at a process() call's last sample; B76 (e): env~'s plain
[inlet~] with a message and with no signal).

Same method as harness/forms/quotes.py and harness/testdata/lists-cycle83/quotes83.py: each quote is a (file, first
line, last line) range of mainline hvcc plus a substring that MUST occur inside the range (a shifted line number fails
loudly instead of quoting the wrong code). Ids Mxx (no other quote script uses M).

  python3 crates/pdlang-codegen/testdata/dac-cycle84/quotes84.py           # print the quotes (the committed hvcc_quotes84.txt
                                                             # is this stdout, redirected)
  python3 crates/pdlang-codegen/testdata/dac-cycle84/quotes84.py --check   # compare with the committed file: `stale=N`

Stdlib only. hvcc root: $PDLANG_HVCC_SRC or the default migration checkout (harness/forms/quotes.HVCC_ROOT).
"""
from __future__ import annotations

import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
FORMS = HERE.parents[3] / "harness" / "forms"
sys.path.insert(0, str(FORMS))
import quotes as q1  # noqa: E402

OUT = HERE / "hvcc_quotes84.txt"
PD, LIB, ST, HV2IR, IR2C = q1.PD, q1.LIB, q1.ST, q1.HV2IR, q1.IR2C
TPL = f"{IR2C}/templates"

QUOTES = [
    # ---- several dac~ / adc~: pd2hv -> hv2ir -> ir2c ----
    ("M01", f"{PD}/PdAudioIoObject.py", 36, 53, "else [int(a) for a in self.obj_args]",
     "pd2hv: every [dac~] / [adc~] is its OWN heavy `dac` / `adc` object with `channels` = [1, 2] (no args) or the "
     "int() of each arg; a control connection into it is an ERROR"),
    ("M02", f"{HV2IR}/HLangDac.py", 41, 56, "x.inlet_buffers[1] = (\"output\", channel_index - 1)",
     "hv2ir reduce: per dac, for every inlet i WITH a connection, ONE __add~f whose inlet 1 AND outlet are the output "
     "buffer `channels[i] - 1` and whose inlet 0 takes the inlet's connections; an unconnected inlet (or a dac with "
     "nothing connected) makes no object. The objects of ONE dac are a Python set (their order among themselves is "
     "not fixed: two inlets of one dac on one channel)"),
    ("M03", f"{HV2IR}/HLangAdc.py", 46, 62, "\"index\": 127 + channel_index",
     "hv2ir reduce: per adc, for every outlet WITH a connection, an __inlet object reading the input buffer "
     "`channel - 1`: two adc~ read the same input buffer"),
    ("M04", f"{HV2IR}/HeavyGraph.py", 197, 202, "self.output_channel_set.update(obj.args[\"channels\"])",
     "add_object: EVERY dac's channels (connected or not) join the graph's output channel set"),
    ("M05", f"{HV2IR}/HeavyGraph.py", 891, 894, "numOutputBuffers=max(output_channel_set) if len(output_channel_set) > 0 else 0,",
     "the render has max(channel set) output buffers (one buffer set shared by every dac)"),
    ("M06", f"{HV2IR}/HeavyGraph.py", 441, 459, "self.cascade_expansion()",
     "prepare: remap_send_receive, THEN reduce (dac -> __add~f), then cascade_expansion (fan-in), then fma_replacement"),
    ("M07", f"{HV2IR}/HeavyGraph.py", 606, 644, "self.add_object(x)",
     "reduce: a dac is REPLACED: its __add~f objects are add_object()ed at the END of the graph's dict, dac by dac in "
     "the dict (file) order of the dacs; a sub-graph reduces to itself and keeps its place"),
    ("M08", f"{HV2IR}/HeavyGraph.py", 646, 688, "oL = HeavyIrObject(\"__add~f\")",
     "cascade_expansion: several signal connections into ONE inlet (also a dac inlet, i.e. its __add~f inlet 0) are a "
     "left fold of __add~f in connection order; each dac's own __add~f then adds the fold into the buffer"),
    ("M09", f"{HV2IR}/HeavyGraph.py", 693, 709, "and len(o.outlet_connections[0][0].to_object.outlet_connections[0]) > 0:",
     "fma_replacement needs an __add~f whose inlet 1 has ONE connection and whose outlet has a connection: a dac's "
     "__add~f (inlet 1 and outlet are the output BUFFER, no connection) never becomes an __fma~f"),
    ("M10", f"{HV2IR}/HeavyGraph.py", 795, 805, "for o in [o for o in self.objs.values() if o.is_leaf()]:",
     "order_signal_objects: for every LEAF in dict order, its depth-first parent order: the dacs' __add~f objects "
     "(leaves, appended last by reduce) run in the dacs' dict order, after every kept leaf (a sub-graph that is a "
     "leaf, e.g. a [pd sub] holding a dac~)"),
    ("M11", f"{HV2IR}/HeavyIrObject.py", 131, 146, "order_list.extend(c.from_object.get_parent_order())",
     "get_parent_order: depth-first over the inlet connections, each object once, the object itself last: a sub-graph "
     "feeding a root dac runs (with its own dac~ adds) before that dac's __add~f"),
    ("M12", f"{HV2IR}/HeavyLangObject.py", 316, 324, "return all(len(c) == 0 for c in self.outlet_connections)",
     "is_leaf: no outlet connection at all; a dac's __add~f writes a buffer, it has no outlet connection"),
    ("M13", f"{HV2IR}/HeavyGraph.py", 977, 978, "return [x for o in self.signal_order for x in o.get_ir_signal_list()]",
     "the process list is the nested concatenation: a sub-graph's body runs contiguously at its place"),
    ("M14", f"{IR2C}/SignalMath.py", 30, 30, "\"__add~f\": \"__hv_add_f\",",
     "ir2c: __add~f -> __hv_add_f(in0, in1, out)"),
    ("M15", f"{ST}/HvMath.h", 385, 394, "*bOut = bIn0 + bIn1;",
     "__hv_add_f, HV_SIMD_NONE: out = in0 + in1 (the dac's signal + the buffer so far)"),
    ("M16", f"{TPL}/Heavy_NAME.cpp", 229, 239, "__hv_zero_f(VOf(O{{i}}));",
     "process(): every output buffer is ZEROED each sample step, then the process list runs: channel c's value is "
     "s_k + (... + (s_2 + (s_1 + 0))) over its __add~f objects in signal order"),
    ("M17", f"{TPL}/Heavy_NAME.cpp", 241, 251, "blockStartTimestamp = nextBlock;",
     "the output buffers are stored after the process list; blockStartTimestamp advances only at the END of the "
     "process() call"),
    # ---- threshold~: the bang's path from the signal pass to the control queue ----
    ("M18", f"{LIB}/threshold~.pd", 1, 33, "#X restore 27 158 pd @hv_obj __schmitt~f \\$1 \\$2 \\$3 \\$4;",
     "threshold~ = __schmitt~f $1 $2 $3 $4; inlet~ -~> (obj 11) -> __schmitt~f inlet 0; outlets 0 / 1 = the "
     "trigger / rest bangs; the right inlet -> slice / __switchcase set -> __schmitt~f inlets 1 / 2"),
    ("M19", f"{ST}/HvSignalSchmitt.h", 39, 77, "hv_uint32_t currentSample = blockStart + o->processedSamples;",
     "__hv_schmitt_f: blockStart = hv_getCurrentSample (the process() call's start), processedSamples counts the "
     "samples of THIS call; a trigger / rest bang is stamped currentSample (the sample it was computed at) and "
     "SCHEDULED (hv_scheduleMessageForObject), not sent"),
    ("M20", f"{ST}/HeavyContext.hpp", 37, 37, "hv_uint32_t getCurrentSample() override { return blockStartTimestamp; }",
     "hv_getCurrentSample = blockStartTimestamp (the call's first sample)"),
    ("M21", f"{ST}/HeavyContext.cpp", 143, 148, "HvMessage *n = mq_addMessageByTimestamp(&mq, m, letIndex, sendMessage);",
     "scheduleMessageForObject: the message goes into the queue by timestamp"),
    ("M22", f"{ST}/HvMessageQueue.c", 82, 114, "} else if (msg_getTimestamp(m) >= msg_getTimestamp(q->tail->m)) {",
     "mq_addMessageByTimestamp: ordered by timestamp; a message equal to existing ones goes AFTER them"),
    ("M23", f"{TPL}/Heavy_NAME.cpp", 211, 220, "while (mq_hasMessageBefore(&mq, nextBlock)) {",
     "the process loop: BEFORE each sample n (HV_N_SIMD = 1) every queued message with ts < start + n + 1 is sent; "
     "a bang stamped at sample n (scheduled during sample n's signal pass) is sent before sample n + 1 -- in the "
     "SAME call when n + 1 < n4, at the start of the NEXT process() call when n is the call's last sample, and "
     "never when no further call is made"),
    ("M24", f"{ST}/HvMessageQueue.h", 68, 70, "(msg_getTimestamp(mq_node_getMessage(q->head)) < timestamp)",
     "mq_hasMessageBefore: strictly less than the bound"),
    ("M25", "tests/src/test_control.c", 23, 40, "hv_processInline(context, NULL, outBuffers, BLOCK_SIZE);",
     "the control oracle main: `numIterations` process() calls of 1024 samples; the print hook prints the message's "
     "own timestamp: a bang made at the LAST sample of the LAST call is never printed"),
    # ---- env~: its plain inlet~ with a message and with no signal ----
    ("M26", f"{LIB}/env~.pd", 1, 11, "#X restore 20 42 pd @hv_obj __env~f \\$1 \\$2;",
     "env~: a PLAIN [inlet~] (obj 0, no type argument) -> __env~f inlet 0 (signal); __env~f -> the control outlet"),
    ("M27", f"{PD}/PdObject.py", 122, 134, "return \"~f>\" if self.obj_type.endswith(\"~\") else \"-->\"",
     "a plain [inlet~]'s connections are SIGNAL (~f>) connections"),
    ("M28", f"{HV2IR}/HIrInlet.py", 39, 73, "signal_types = {c.type for c in connections if c.is_signal}",
     "a graph inlet forwards an incoming MESSAGE only along its CONTROL outlet connections: a float into env~'s "
     "plain inlet~ reaches nothing (no output, no state change)"),
    ("M29", f"{HV2IR}/HeavyIrObject.py", 150, 166, "cc = [c for c in cc if c.is_signal]  # only need to deal with signal connections",
     "buffer assignment looks only at SIGNAL connections: an inlet with none keeps the ZERO buffer"),
    ("M30", f"{TPL}/Heavy_NAME.cpp", 208, 209, "hv_bufferf_t ZERO; __hv_zero_f(VOf(ZERO));",
     "the ZERO buffer is all 0.0f"),
    ("M31", f"{ST}/HvSignalEnvelope.c", 137, 147, "o->buffer[o->numSamplesInBuffer] = (bIn*bIn);",
     "sEnv_process, HV_SIMD_NONE: squares the input; a full window sums weights * squares (all 0 with the ZERO "
     "buffer)"),
    ("M32", f"{ST}/HvSignalEnvelope.c", 65, 79, "msg_initWithFloat(m, hv_getCurrentSample(_c) + HV_N_SIMD, (rms < 0.0f) ? 0.0f : rms);",
     "sEnv_sendMessage: rms = 4.3429 * log(sum) + 100 (log(0) = -inf -> -inf), sent as 0 when < 0: an unconnected "
     "env~ prints 0 every period, stamped the call's start + 1"),
]


def render() -> str:
    head = ["# hvcc source quotes for cycle 84 w1-dac (generated by crates/pdlang-codegen/testdata/dac-cycle84/quotes84.py; "
            "do not edit)",
            f"# hvcc root {q1.HVCC_ROOT} commit {q1.hvcc_commit()}", f"# {len(QUOTES)} quotes", ""]
    return "\n".join(head) + "\n".join(q1.block(q) for q in QUOTES)


def main(argv) -> int:
    ids = [q[0] for q in QUOTES]
    if len(ids) != len(set(ids)):
        raise SystemExit("duplicate quote id")
    text = render()
    if "--check" not in argv:
        sys.stdout.write(text)
        return 0
    want = {b.split("\n", 1)[0]: b for b in text.split("=== ")[1:]}
    have = {b.split("\n", 1)[0]: b for b in OUT.read_text().split("=== ")[1:]} if OUT.exists() else {}
    stale = sum(1 for k, v in want.items() if have.get(k) != v) + sum(1 for k in have if k not in want)
    print(f"quotes={len(QUOTES)} stale={stale}")
    return 1 if stale else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
