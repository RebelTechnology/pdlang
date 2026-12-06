#!/usr/bin/env python3
"""quotes85.py -- the hvcc source quotes behind cycle 85's w1-init work (BACKLOG B95: a user [r __hv_init] gets the
init bang as hvcc delivers it; B58: loadbang priority arguments; the batch-15 FALSE symbolatom text; `until <arg>`).

Same method as crates/pdlang-codegen/testdata/dac-cycle84/quotes84.py: each quote is a (file, first line, last line) range of
mainline hvcc plus a substring that MUST occur inside the range (a shifted line number fails loudly instead of quoting
the wrong code). Ids Jxx (no other quote script uses J). Batch 15's G15-G22 (harness/forms/hvcc_quotes15.txt) quote
some of the same lines for the form tables; this file re-quotes what the code change rests on, plus what they lack
(the instance counter, the registration order, the argument text hvcc's int() sees, the init message's dispatch).

  python3 crates/pdlang-codegen/testdata/init-cycle85/quotes85.py           # print the quotes (the committed hvcc_quotes85.txt
                                                              # is this stdout, redirected)
  python3 crates/pdlang-codegen/testdata/init-cycle85/quotes85.py --check   # compare with the committed file: `stale=N`

Stdlib only. hvcc root: $PDLANG_HVCC_SRC or the default migration checkout (harness/forms/quotes.HVCC_ROOT).
"""
from __future__ import annotations

import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
FORMS = HERE.parents[3] / "harness" / "forms"
sys.path.insert(0, str(FORMS))
import quotes as q1  # noqa: E402

OUT = HERE / "hvcc_quotes85.txt"
PD, LIB, HV2IR, IR2C, ST = q1.PD, q1.LIB, q1.HV2IR, q1.IR2C, q1.ST
TPL = f"{IR2C}/templates"
RO = f"{PD}/PdReceiveObject.py"

QUOTES = [
    # ---- the receive object: its instance number, its priority argument, its priority ----
    ("J01", RO, 25, 45, "PdReceiveObject.__INSTANCE_COUNTER += 1",
     "ONE global counter for every [r] [r~] [receive] [receive~] [catch~] pd2hv constructs (class attribute, starts at "
     "0): the k-th receive-family object constructed has instance k (1-based). It counts the receives inside libs/pd "
     "abstractions (loadbang.pd's own [r __hv_init $1], lop~.pd's ...) and the GUI receives too (J11)"),
    ("J02", RO, 47, 62, "elif int(self.obj_args[1]):",
     "a control [r]/[receive]: argument 1 is `@hv_param` / `@hv_event` (an extern receiver, then NO priority) or else "
     "int() of the argument STRING: a non-zero int sets the priority; `0` leaves it unset (int('0') is falsy); a "
     "string int() rejects (`foo`, `1.5`, `5.0`, `1e3`) raises and the bare `except` leaves it unset; no argument 1 "
     "(IndexError) leaves it unset"),
    ("J03", RO, 118, 135, "self.__priority = (self.parent_graph.get_depth() * 1000) - self.__instance",
     "to_hv: an unset priority (and `__hv_init` with priority 0) becomes depth * 1000 - instance, depth = the depth of "
     "the canvas HOLDING the receive (J04); an explicit priority is kept as it is; the heavy `receive` carries it"),
    ("J04", f"{PD}/PdGraph.py", 213, 219, "return 1 + self.parent_graph.get_depth()",
     "get_depth: root 1, each sub-patch / abstraction (also a libs/pd one such as loadbang.pd) one deeper: a user "
     "[r __hv_init] in the root has depth 1, a root [loadbang]'s receive (inside loadbang.pd) depth 2"),
    ("J05", f"{LIB}/loadbang.pd", 1, 5, "#X obj 12 11 r __hv_init \\$1;",
     "loadbang = [r __hv_init $1] -> outlet, `@hv_arg $1 priority int 0` (not required, default 0)"),
    # ---- the argument text a loadbang's receive sees ----
    ("J06", f"{PD}/PdParser.py", 755, 780, "a = a.replace(fr\"\\${m}\", str(graph.obj_args[x]))",
     "$n in an abstraction is replaced TEXTUALLY by str() of the instance's argument n (the raw token string of the "
     "parent's line, itself $-resolved); a missing argument by str() of the @hv_arg default; so [loadbang 5] gives "
     "[r __hv_init 5], [loadbang 1.5] [r __hv_init 1.5], [loadbang foo] [r __hv_init foo]"),
    ("J07", f"{PD}/PdParser.py", 269, 280, "default_value = HeavyObject.force_arg_type(line[8], line[7]) if not is_required else None",
     "the @hv_arg default is force_arg_type('0', 'int') (J08) = the int 0: a bare [loadbang] gives [r __hv_init 0] "
     "(unset, J02)"),
    ("J08", f"{PD}/HeavyObject.py", 114, 128, "return int(decimal.Decimal(value))",
     "force_arg_type(value, 'int') = int(Decimal(value)); it is applied to the DEFAULT only (J07), never to the "
     "argument text J06 substitutes"),
    ("J09", f"{PD}/PdParser.py", 346, 358, "obj_args = self.__resolve_object_args(",
     "an object's arguments are line[5:] (the raw tokens after the class), each $-resolved (J06)"),
    ("J10", f"{PD}/PdParser.py", 385, 393, "x = self.graph_from_file(",
     "a user abstraction is parsed (its receives constructed, J01) when its line is reached, with the instance's "
     "arguments as its graph arguments"),
    ("J11", f"{PD}/PdParser.py", 878, 886, "recv = PdReceiveObject('receive', gui_recv[index].split())",
     "the GUI receive names of a canvas become [receive] objects at the END of that canvas (instances counted too)"),
    ("J12", f"{PD}/PdParser.py", 813, 825, "\"catch~\": PdReceiveObject",
     "the five receive-family classes constructed as PdReceiveObject (J01's counter)"),
    # ---- hv2ir: one receiver per name, its connections in descending priority ----
    ("J13", f"{PD}/PdGraph.py", 78, 80, "self.__objs.append(obj)",
     "a canvas keeps its objects in the order they are parsed (file order; a sub-patch / abstraction at its own "
     "position, J10)"),
    ("J14", f"{PD}/PdGraph.py", 224, 235, "objects={o.obj_id: o.to_hv() for o in self.__objs},",
     "the heavy graph lists its objects in that order (a sub-graph nested at its position)"),
    ("J15", f"{HV2IR}/HeavyParser.py", 146, 190, "g.add_object(x, obj_id)",
     "hv2ir instantiates the objects in that order, a sub-graph (`graph`) recursively at its position, and add_object()s "
     "each one: the receives are registered in file order, depth-first"),
    ("J16", f"{HV2IR}/HeavyGraph.py", 203, 204, "self.__register_named_object(obj, obj.name)",
     "add_object registers every receive / send by name"),
    ("J17", f"{HV2IR}/HeavyGraph.py", 239, 240, "self.get_root_graph().local_vars.register_object(obj, name, static, unique)",
     "a public receive (pd2hv's scope, J03 annotations) is registered at the ROOT graph"),
    ("J18", f"{HV2IR}/LocalVars.py", 56, 69, "self.__REGISTERED_OBJ_DICT[name].append(obj)",
     "register_object APPENDS: per name, the receives in registration (= file, depth-first) order"),
    ("J19", f"{HV2IR}/LocalVars.py", 84, 93, "d[k].extend(x)",
     "get_registered_objects_for_type: per name, the receives in that order"),
    ("J20", f"{HV2IR}/HeavyGraph.py", 743, 786, "receivers.sort(key=lambda x: x.args[\"priority\"], reverse=True)",
     "group_control_receivers: ONE new receiver per name; the old ones sorted by priority DESCENDING (Python's sort is "
     "stable, also with reverse=True: equal priorities keep the registration order J18); their outlet connections "
     "moved to the new receiver in that order"),
    # ---- ir2c: the init message and its dispatch ----
    ("J21", f"{IR2C}/ir2c.py", 321, 322, "send_receive = OrderedDict(sorted([(k, v) for k, v in ir.control.receivers.items()], key=lambda x: x[0]))",
     "send_receive = the RECEIVERS by name (a [s __hv_init] alone adds no entry)"),
    ("J22", f"{TPL}/Heavy_NAME.cpp", 66, 69, "scheduleMessageForReceiver({{send_receive[\"__hv_init\"][\"hash\"]}}, msg_initWithBang(HV_MESSAGE_ON_STACK(1), 0));",
     "the constructor schedules ONE bang at timestamp 0 to the receiver `__hv_init` when it exists: a user "
     "[r __hv_init] alone is enough"),
    ("J23", f"{TPL}/Heavy_NAME.cpp", 95, 107, "mq_addMessageByTimestamp(&mq, m, 0, &cReceive_{{obj_id}}_sendMessage);",
     "scheduleMessageForReceiver: the message is queued for the name's receiver"),
    ("J24", f"{IR2C}/ControlReceive.py", 27, 29, "return [f\"cReceive_{obj_id}_sendMessage(_c, 0, m);\"]",
     "the receiver forwards the bang along its outlet connections (in the J20 order): every [r __hv_init] and every "
     "loadbang fires, highest priority first, depth-first through each"),
    ("J25", f"{TPL}/Heavy_NAME.cpp", 95, 100, "case {{v.hash}}: { // {{v.display}}",
     "a host message to the hash of `__hv_init` reaches the same receiver (not modelled by pdlang: no host message "
     "input on the render ABI; the ctx ABI does not expose it)"),
    # ---- symbolatom, until ----
    ("J26", f"{LIB}/symbolatom.pd", 1, 7, "#X obj 16 32 symbol \\$1;",
     "symbolatom = inlet -> [symbol $1] -> outlet ($1 = the class name `symbolatom`, batch-15 G04 / G05): a symbol "
     "`__var` holding hash(symbolatom)"),
    ("J27", f"{PD}/PdParser.py", 589, 611, "if obj_args[9] != \"-\":",
     "a `#X symbolatom` record: libs/pd/symbolatom.pd fed line[1:]; only a FLOATATOM gets a send / receive wired: a "
     "symbolatom has no receive and no send (it is not host input)"),
    ("J28", f"{LIB}/until.pd", 1, 20, "#X obj 39 48 t f b;",
     "until.pd: no `$n` anywhere in the file and no @hv_arg line (its 19 objects, J29): an argument has nothing to "
     "replace"),
    ("J29", f"{LIB}/until.pd", 21, 43, "#X connect 18 1 3 1;",
     "until.pd's connections: none depends on an argument; [until 5] is the same graph as [until]"),
    ("J30", f"{PD}/PdParser.py", 413, 416, "elif Path(self.__PDLIB_DIR, f\"{obj_type}.pd\").is_file():",
     "a libs/pd class is parsed from its file with the instance's arguments as graph arguments (unused when the file "
     "has no $n: no error, no warning)"),
]


def render() -> str:
    head = ["# hvcc source quotes for cycle 85 w1-init (generated by crates/pdlang-codegen/testdata/init-cycle85/quotes85.py; "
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
