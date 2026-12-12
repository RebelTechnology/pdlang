#!/usr/bin/env python3
"""Regenerate hvcc_quotes.txt: the hvcc code that decides
(a) how hvcc's generated `__switchcase` treats a leading `symbol` selector (`[symbol stop(` into `[delay]`),
    and which libs/pd abstractions route a message through a `__switchcase` (the audit list), with the connections
    into each switchcase computed from the abstraction text (so an unconnected switchcase -- threshold~ -- shows);
(b) step 4: how hvcc orders a signal `s~` / `r~` pair (remap_send_receive's `__varwrite~f` / `__varread~f`) inside a
    sub-graph, against that graph's leaves (HeavyGraph.order_signal_objects).
Quoted BEFORE any implementation commit of this cycle (DoD a).

Usage: python3 quotes.py [HVCC_ROOT] > hvcc_quotes.txt
Blocks (tag, file, first, last, why, anchor): a block whose first line no longer holds its anchor text is STALE
(exit 1), the fm1..fm6 quotes.py shape. Root H = mainline hvcc (the parity oracle).
"""
import os
import re
import sys
from pathlib import Path

if len(sys.argv) > 1:
    H, H_SHOWN = Path(sys.argv[1]), sys.argv[1]
elif os.environ.get("PDLANG_HVCC_SRC"):
    H, H_SHOWN = Path(os.environ["PDLANG_HVCC_SRC"]), "$PDLANG_HVCC_SRC"
else:
    sys.stderr.write("quotes.py: PDLANG_HVCC_SRC (the hvcc checkout) is not set and no HVCC_ROOT given\n")
    sys.exit(2)
V = "hvcc/core/hv2ir/"
P = "hvcc/interpreters/pd2hv/"
L = P + "libs/pd/"
G = "hvcc/generators/ir2c/"
S = G + "static/"

BLOCKS = [
    # --- (a) the generated switchcase -----------------------------------------------------------------------------
    ("W1", G + "ControlSwitchcase.py", 48, 104,
     "get_C_impl: msgIndex = 0; if element 0 hashes to \"symbol\" then msgIndex = 1; (route + first case `float`: a "
     "lone float goes to case 0 wrapped); then switch on msg_getHash(m, msgIndex): the first matching case's outlet "
     "gets the ORIGINAL message m, else the default (last) outlet gets m",
     "def get_C_impl("),
    ("W2", S + "HvMessage.c", 146, 159,
     "msg_getHash: hv_assert(i < numElements) -- a lone `symbol` (1 element) reads index 1: an assert in hvcc's "
     "reference build (no NDEBUG); bang = 0xFFFFFFFF, float = its bits, symbol = hv_string_to_hash",
     "hv_uint32_t msg_getHash(const HvMessage *const m, int i) {"),
    ("W3", P + "HvSwitchcase.py", 25, 52,
     "pd2hv's `@hv_obj __switchcase <cases>`: numeric cases become floats (their bits are the case hash)",
     "def __init__("),
    ("W4", P + "PdParser.py", 302, 320,
     "a `#X restore .. pd @hv_obj __switchcase ..` sub-canvas becomes ONE __switchcase object of the abstraction",
     "if len(line) > 5 and line[5] == \"@hv_obj\":"),
    ("W5", L + "delay.pd", 1, 26,
     "delay.pd: inlet 0 -> `__switchcase stop`: case `stop` (outlet 0) -> [clear( -> __delay inlet 0; default "
     "(outlet 1) -> [t b a a]: right-to-left `a` -> [clear(, `a` -> __delay inlet 1 (a float sets ms), `b` -> "
     "__delay inlet 0 (schedule a bang). Inlet 1 -> __delay inlet 1",
     "#N canvas"),
    ("W6", S + "HvControlDelay.c", 25, 83,
     "cDelay_onMessage: inlet 0 flush / clear (msg_compareSymbol element 0) / else schedule a copy at ts + delay; "
     "inlet 1 a float sets the delay (msg_isFloat element 0)",
     "void cDelay_onMessage(HeavyContextInterface *_c, ControlDelay *o, int letIn, const HvMessage *m,"),
    ("W7", L + "metro.pd", 1, 12,
     "metro.pd: inlet 0 -> `__switchcase 0 stop` (cases float 0 and `stop`)",
     "#N canvas"),
    ("W8", P + "PdSelectObject.py", 60, 153,
     "select: its arguments become a `__switchcase` (a hash per case); the inlet goes into it",
     "def to_hv(self) -> Heavy:"),
    ("W9", P + "PdRouteObject.py", 64, 169,
     "route: its arguments become a `__switchcase` with is_route (a lone float -> `float` case)",
     "def to_hv(self) -> Heavy:"),
    # --- (b) step 4: s~ / r~ inside a sub-graph -------------------------------------------------------------------
    ("R1", P + "PdSendObject.py", 110, 131,
     "s~ / send~ -> a `send` of name `sndrcv_sig_<name>`, annotation scope public",
     "def to_hv(self) -> Heavy:"),
    ("R2", P + "HeavyObject.py", 108, 111,
     "send / receive objects are public scope",
     "# send/receive, table, etc. must have public scope"),
    ("R3", V + "HeavyGraph.py", 220, 241,
     "__register_named_object: a public object is registered in the ROOT graph's local_vars (all graphs share one "
     "name table)",
     "def __register_named_object("),
    ("R4", V + "HeavyGraph.py", 424, 462,
     "prepare (root only): _remove_unused_inlet_connections, THEN remap_send_receive, THEN reduce, cascade, fma",
     "def prepare(self) -> None:"),
    ("R5", V + "HeavyGraph.py", 528, 604,
     "remap_send_receive (root, all names): one connected s~: a __var~f + __varwrite~f add_object'ed to the s~'s "
     "OWN graph (s.graph), the s~'s input connections moved to the varwrite; each r~ gets a __varread~f "
     "add_object'ed to the r~'s own graph (o.graph) taking the r~'s outlet connections; then every s~ / r~ is "
     "removed. So the var objects sit at the END of their graph's dict at this point",
     "def remap_send_receive(self) -> None:"),
    ("R6", V + "HLangSend.py", 40, 65,
     "HLangSend.reduce for a signal send: nothing left (handled by remap)",
     "def reduce(self) -> Optional[tuple]:"),
    ("R7", V + "HLangReceive.py", 40, 57,
     "HLangReceive.reduce for a signal receive: nothing left (handled by remap)",
     "def reduce(self) -> Optional[tuple]:"),
    ("R8", V + "HeavyGraph.py", 171, 196,
     "add_object: insertion into the graph's object dict (Python dict order = insertion order); an `outlet` is an "
     "ordinary object of the dict",
     "def add_object("),
    ("R9", V + "HeavyGraph.py", 606, 645,
     "reduce, AFTER the remap: an object that reduces to itself (graphs, IR objects incl. __var*~f, __outlet) keeps "
     "its dict place; any other is removed and its replacements add_object'ed at the END (after the var objects); a "
     "sub-graph object's reduce reduces its own dict the same way",
     "def reduce(self) -> Tuple[Set, List]:"),
    ("R10", V + "HeavyGraph.py", 795, 805,
     "order_signal_objects: per graph, leaves in dict order, each extended with get_parent_order()",
     "def order_signal_objects(self) -> None:"),
    ("R11", V + "HeavyIrObject.py", 131, 145,
     "get_parent_order: placed once; a root (no inlet connection, e.g. __varread~f) is itself; else its parents over "
     "all inlet connections depth-first, then itself",
     "def get_parent_order(self) -> List:"),
    ("R12", V + "HeavyLangObject.py", 316, 324,
     "is_leaf: no outlet connection (a __varwrite~f is a leaf); is_root: no inlet connection (a __varread~f)",
     "def is_leaf(self) -> bool:"),
    ("R13", V + "HeavyParser.py", 293, 293,
     "an `outlet` (pd2hv's outlet / outlet~) is HIrOutlet, an IR object (kept in place by reduce)",
     "\"outlet\": HIrOutlet,"),
]

SWITCH_LIBS = ["delay", "metro", "random", "swap", "threshold~", "delwrite~", "tabplay~", "tabread~", "tabwrite~",
               "tabosc4~", "tabread4~"]


def lib_switchcase(name: str) -> str:
    """The switchcase of libs/pd/<name>.pd: its ordinal in the abstraction's top canvas, its cases and the
    connections into / out of it (computed from the text, so the audit regenerates)."""
    p = H / L / f"{name}.pd"
    lines = p.read_text().replace("\n", " ").split(";")
    depth, ordinal, sc, conns = 0, -1, None, []
    for raw in lines:
        t = raw.strip().split()
        if not t:
            continue
        if t[0] == "#N" and len(t) > 1 and t[1] == "canvas":
            depth += 1
            continue
        if t[0] != "#X":
            continue
        if t[1] == "restore":
            depth -= 1
            if depth == 1:
                ordinal += 1
                if len(t) > 6 and t[5] == "@hv_obj" and t[6] == "__switchcase":
                    sc = (ordinal, t[7:])
            continue
        if depth != 1:
            continue
        # Pd numbers every box, comments (`#X text`) included, for `#X connect`
        if t[1] in ("obj", "msg", "floatatom", "symbolatom", "text"):
            ordinal += 1
            continue
        if t[1] == "connect":
            conns.append(tuple(int(x) for x in t[2:6]))
    if sc is None:
        return f"{name}: no __switchcase"
    o, cases = sc
    ins = [c for c in conns if c[2] == o]
    outs = [c for c in conns if c[0] == o]
    return (f"{name}.pd: __switchcase ordinal {o} cases {cases}; into it {ins or 'NOTHING (unconnected)'}; "
            f"out of it {outs or 'nothing'}")


def main() -> int:
    stale = 0
    print("# hvcc quotes for cycle 71 (w1-fm7), generated by quotes.py -- do not edit by hand")
    print(f"# H (mainline hvcc, the oracle): {H_SHOWN}")
    for tag, rel, a, b, why, anchor in BLOCKS:
        p = H / rel
        try:
            text = p.read_text().splitlines()
        except OSError as e:
            print(f"\n[{tag}] H:{rel}:{a}-{b}  MISSING ({e})")
            stale += 1
            continue
        first = text[a - 1] if a - 1 < len(text) else ""
        ok = anchor in first
        if not ok:
            stale += 1
        print(f"\n[{tag}] H:{rel}:{a}-{b}{'' if ok else '  STALE (anchor ' + repr(anchor) + ' not on line ' + str(a) + ')'}")
        print(f"# why: {why}")
        for i in range(a, min(b, len(text)) + 1):
            print(f"{i:5d}  {text[i - 1]}")
    print("\n[A1] the libs/pd abstractions with a __switchcase (computed from their text; ordinal = top-canvas "
          "object index; connect = (src, outlet, dst, inlet))")
    listed = sorted(q.stem for q in (H / L).glob("*.pd") if "__switchcase" in q.read_text())
    print(f"# every libs/pd file naming __switchcase: {listed}")
    for name in SWITCH_LIBS:
        try:
            print("  " + lib_switchcase(name))
        except OSError as e:
            print(f"  {name}: MISSING ({e})")
            stale += 1
    missing = sorted(set(listed) - set(SWITCH_LIBS))
    print(f"# in the listing but not audited above: {missing or 'none'}")
    for q in sorted((H / P).glob("*.py")):
        if re.search(r'type="__switchcase"', q.read_text()):
            print(f"# a pd2hv object class building a __switchcase: {q.name}")
    print(f"\n# blocks={len(BLOCKS)} stale={stale}")
    return 1 if stale else 0


if __name__ == "__main__":
    sys.exit(main())
