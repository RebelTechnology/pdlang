#!/usr/bin/env python3
"""gen85.py -- writes the `__hv_init` / loadbang-priority control probes (stems p85_*, abstractions p85x_*) and their goldens into
this directory. Every golden is derived BY HAND from the quotes in ../hvcc_quotes85.txt before any run (the
derivation is the `why` text of each row, also written to PREDICTED.txt): the init bang reaches every `__hv_init`
receiver (J22-J24) in DESCENDING priority (J20), priority = an explicit non-zero int() argument (J02) or
depth * 1000 - instance (J03); depth = the canvas holding the receive (J04; a loadbang's receive is inside
loadbang.pd, one deeper than the loadbang, J05); instance = the global receive counter in parse order (J01, J10,
J13), counting loadbang.pd's own [r] and every library receive (librecv85.py). Equal priorities keep the
registration order = parse order (J15-J20).

A row with golden None is compared with hvcc only (--probe-hvcc) or is a refusal probe (pdlang must refuse it).

  python3 crates/pdlang-codegen/testdata/init-cycle85/ctl/gen85.py      # (re)write the probe files, PREDICTED.txt
"""
from __future__ import annotations

from pathlib import Path

HERE = Path(__file__).resolve().parent
HEAD = "#N canvas 0 0 900 700 10;\n"


def obj(x, y, text):
    return f"#X obj {x} {y} {text};\n"


def sub(name, body):
    return f"#N canvas 0 22 450 300 {name} 0;\n" + body + f"#X restore 600 80 pd {name};\n"


def con(a, b, c=0, d=0):
    return f"#X connect {a} {c} {b} {d};\n"


def pr(lines):
    return "".join(f"[@ 0.000] {s}\n" for s in lines)


ABS = {
    # [r __hv_init] -> [print $1]
    "p85x_hvr": HEAD.replace("0 0 900 700", "0 22 300 200") + obj(10, 10, "r __hv_init") + obj(10, 40, "print \\$1")
    + con(0, 1),
    # [loadbang $1] -> [print $2]
    "p85x_lbarg": HEAD.replace("0 0 900 700", "0 22 300 200") + obj(10, 10, "loadbang \\$1") + obj(10, 40, "print \\$2")
    + con(0, 1),
    # an abstraction holding another one: [p85x_lbarg $1 $2]
    "p85x_lbnest": HEAD.replace("0 0 900 700", "0 22 300 200") + obj(10, 10, "p85x_lbarg \\$1 \\$2"),
}

# (stem, patch text, golden lines or None, kind, why)
ROWS = [
    # ---------------- user [r __hv_init] ----------------
    ("p85_hv02", HEAD + obj(20, 20, "r __hv_init") + obj(150, 20, "print oR") + obj(280, 20, "loadbang")
     + obj(410, 20, "print o0") + con(0, 1) + con(2, 3),
     ["o0: bang", "oR: bang"], "it",
     "r first (instance 1, depth 1: 999), loadbang second (its receive: instance 2, depth 2: 1998): o0, oR"),
    ("p85_hv03", HEAD + sub("sub", obj(10, 10, "r __hv_init") + obj(130, 10, "print oS") + con(0, 1))
     + obj(20, 20, "loadbang") + obj(150, 20, "print o0") + con(1, 2),
     ["oS: bang", "o0: bang"], "it",
     "[pd sub] r (instance 1, depth 2: 1999) before a root loadbang (instance 2, depth 2: 1998): oS, o0"),
    ("p85_hv04", HEAD + obj(20, 20, "loadbang") + obj(150, 20, "print o0")
     + sub("sub", obj(10, 10, "r __hv_init") + obj(130, 10, "print oS") + con(0, 1)) + con(0, 1),
     ["o0: bang", "oS: bang"], "it",
     "root loadbang (instance 1, depth 2: 1999) before a [pd sub] r (instance 2, depth 2: 1998): o0, oS"),
    ("p85_hv05", HEAD + obj(20, 20, "r __hv_init") + obj(150, 20, "print oR") + obj(280, 20, "p85x_hvr oA")
     + con(0, 1),
     ["oA: bang", "oR: bang"], "it",
     "root r (instance 1, depth 1: 999), the abstraction's r (instance 2, depth 2: 1998): oA, oR"),
    ("p85_hv06", HEAD + obj(20, 20, "r __hv_init") + obj(150, 20, "print oA") + obj(280, 20, "r __hv_init")
     + obj(410, 20, "print oB") + con(0, 1) + con(2, 3),
     ["oA: bang", "oB: bang"], "it",
     "two root r: same depth, instance 1 (999) before instance 2 (998): oA, oB"),
    ("p85_hv07", HEAD + obj(20, 20, "r __hv_init") + obj(150, 20, "t b b") + obj(280, 20, "f 7")
     + obj(410, 20, "print oF") + obj(540, 20, "print oB") + obj(20, 70, "loadbang") + obj(150, 70, "print o0")
     + con(0, 1) + con(1, 2, 1, 0) + con(2, 3) + con(1, 4, 0, 0) + con(5, 6),
     ["o0: bang", "oF: 7", "oB: bang"], "it",
     "loadbang (instance 2, depth 2: 1998) before r (instance 1, depth 1: 999); r -> [t b b]: right first ([f 7]), "
     "then left: o0, oF: 7, oB"),
    ("p85_hv08", HEAD + obj(20, 20, "loadbang") + obj(150, 20, "print o0") + obj(280, 20, "r __hv_init 0")
     + obj(410, 20, "print oZ") + con(0, 1) + con(2, 3),
     ["o0: bang", "oZ: bang"], "it",
     "`r __hv_init 0`: int('0') = 0 leaves it unset (J02, J03): depth 1, instance 2 = 998 < 1999: o0, oZ"),
    ("p85_hv09", HEAD + obj(20, 20, "r __hv_init -3") + obj(150, 20, "print oN") + obj(280, 20, "r __hv_init")
     + obj(410, 20, "print oR") + obj(540, 20, "loadbang") + obj(670, 20, "print o0") + con(0, 1) + con(2, 3)
     + con(4, 5),
     ["o0: bang", "oR: bang", "oN: bang"], "it",
     "priorities -3 (explicit), 998 (instance 2, depth 1), 1997 (loadbang, instance 3, depth 2): o0, oR, oN"),
    ("p85_hv10", HEAD + obj(20, 20, "receive __hv_init") + obj(150, 20, "print oR") + obj(280, 20, "loadbang")
     + obj(410, 20, "print o0") + con(0, 1) + con(2, 3),
     ["o0: bang", "oR: bang"], "it",
     "[receive __hv_init] = [r __hv_init] (J12): 999 vs the loadbang's 1998: o0, oR"),
    ("p85_hv11", HEAD + obj(20, 20, "r __hv_init") + obj(150, 20, "print oR") + obj(280, 20, "r __hv_init 5")
     + obj(410, 20, "print oP") + con(0, 1) + con(2, 3),
     ["oR: bang", "oP: bang"], "it",
     "999 (instance 1) vs explicit 5: oR, oP"),
    ("p85_hv12", HEAD + obj(20, 20, "r __hv_init") + obj(150, 20, "t b b") + obj(280, 20, "print oA")
     + obj(410, 20, "delay 10") + obj(540, 20, "print oD") + con(0, 1) + con(1, 2, 1, 0) + con(1, 3, 0, 0)
     + con(3, 4),
     None, "hvcc",
     "r -> [t b b]: oA at 0, then [delay 10] -> oD at 10 ms (compared with hvcc, timestamps in the trace)"),
    ("p85_hv13", HEAD + sub("a", obj(10, 10, "loadbang") + obj(130, 10, "print oL")
                            + sub("b", obj(10, 10, "r __hv_init") + obj(130, 10, "print oR2") + con(0, 1))
                            + obj(10, 60, "r __hv_init") + obj(130, 60, "print oR1") + con(0, 1) + con(3, 4))
     + obj(20, 20, "loadbang") + obj(150, 20, "print o0") + con(1, 2),
     ["oL: bang", "oR2: bang", "oR1: bang", "o0: bang"], "it",
     "[pd a] loadbang (instance 1, depth 3: 2999), [pd a]/[pd b] r (instance 2, depth 3: 2998), [pd a] r (instance "
     "3, depth 2: 1997), root loadbang (instance 4, depth 2: 1996): oL, oR2, oR1, o0"),
    # a send to __hv_init re-fires every receiver: pdlang must refuse (no golden)
    ("p85_hv14", HEAD + obj(20, 20, "r __hv_init") + obj(150, 20, "print oR") + obj(280, 20, "loadbang")
     + obj(410, 20, "delay 10") + obj(540, 20, "s __hv_init") + con(0, 1) + con(2, 3) + con(3, 4),
     None, "refuse",
     "loadbang -> [delay 10] -> [s __hv_init]: the init receivers fire again every 10 ms (not modelled: refused)"),
    ("p85_hv15", HEAD + obj(20, 20, "r __hv_init") + obj(150, 20, "print oR") + obj(280, 20, "loadbang")
     + "#X msg 410 20 \\; __hv_init bang;\n" + obj(540, 20, "delay 10") + con(0, 1) + con(2, 4) + con(4, 3),
     None, "hvcc",
     "a message box `\\; __hv_init bang` (a LEADING `\\;`): written as a remote send; phase A measured that hvcc "
     "does NOT re-fire the receivers at 10 ms (only oR at 0): its first, empty part is dropped and `__hv_init bang` "
     "is the box's LOCAL message (its outlet is unconnected). pdlang's split_msg reads it the same way: compared "
     "with hvcc"),
    ("p85_hv19", HEAD + obj(20, 20, "r __hv_init") + obj(150, 20, "print oR") + obj(280, 20, "loadbang")
     + "#X msg 410 20 bang \\; __hv_init bang;\n" + obj(540, 20, "delay 10") + con(0, 1) + con(2, 4) + con(4, 3),
     None, "refuse",
     "a message box `bang \\; __hv_init bang` fed by [delay 10]: a real remote send to __hv_init (refused)"),
    ("p85_hv20", HEAD + obj(20, 20, "tgl 15 0 empty __hv_init empty 17 7 0 10 -262144 -1 -1 0 1")
     + obj(150, 20, "print oT") + con(0, 1),
     None, "refuse",
     "a tgl whose receive name is __hv_init (pd2hv builds its [receive] at the canvas end, J11): refused"),
    ("p85_hv16", HEAD + obj(20, 20, "r __hv_init @hv_param") + obj(150, 20, "print oR") + con(0, 1),
     None, "refuse",
     "an extern (`@hv_param`) __hv_init receiver: not modelled (refused)"),
    # ---------------- loadbang priority arguments ----------------
    ("p85_lb20", HEAD + obj(20, 20, "loadbang") + obj(150, 20, "print o0") + obj(280, 20, "p85x_lbarg 5 oA")
     + con(0, 1),
     ["o0: bang", "oA: bang"], "it",
     "root loadbang (instance 1, depth 2: 1999), the abstraction's `loadbang 5` (J06: [r __hv_init 5]): 5: o0, oA"),
    ("p85_lb21", HEAD + obj(20, 20, "loadbang -100000") + obj(150, 20, "print oN") + obj(280, 20, "loadbang")
     + obj(410, 20, "print o0") + obj(540, 20, "loadbang 100000") + obj(670, 20, "print oP") + con(0, 1)
     + con(2, 3) + con(4, 5),
     ["oP: bang", "o0: bang", "oN: bang"], "it",
     "100000 > 1998 (instance 2, depth 2) > -100000: oP, o0, oN"),
    ("p85_lb22", HEAD + obj(20, 20, "loadbang 7") + obj(150, 20, "print oR1")
     + sub("s", obj(10, 10, "loadbang 7") + obj(130, 10, "print oS") + con(0, 1))
     + obj(280, 20, "loadbang 7") + obj(410, 20, "print oR2") + con(0, 1) + con(3, 4),
     ["oR1: bang", "oS: bang", "oR2: bang"], "it",
     "three explicit 7: equal priorities keep the registration order = parse order, depth-first (J15-J20): oR1, oS, "
     "oR2"),
    ("p85_lb23", HEAD + obj(20, 20, "p85x_lbnest -2 oA") + obj(150, 20, "loadbang") + obj(280, 20, "print o0")
     + con(1, 2),
     ["o0: bang", "oA: bang"], "it",
     "a nested abstraction passes -2 down to [loadbang $1] (J06): -2 < 1998 (root loadbang, instance 2): o0, oA"),
    ("p85_lb24", HEAD + obj(20, 20, "loadbang 3000") + obj(150, 20, "print oA")
     + sub("sub", obj(10, 10, "loadbang") + obj(130, 10, "print oS") + con(0, 1)) + obj(280, 20, "loadbang")
     + obj(410, 20, "print oC") + con(0, 1) + con(3, 4),
     ["oA: bang", "oS: bang", "oC: bang"], "it",
     "3000 > [pd sub] loadbang (instance 2, depth 3: 2998) > root loadbang (instance 3: 1997): oA, oS, oC"),
    ("p85_lb25", HEAD + obj(20, 20, "loadbang 1.5") + obj(150, 20, "print oA") + obj(280, 20, "r __hv_init")
     + obj(410, 20, "print oR") + con(0, 1) + con(2, 3),
     ["oA: bang", "oR: bang"], "it",
     "`loadbang 1.5`: int('1.5') raises: unset: instance 1, depth 2 = 1999 > the root r's 998: oA, oR"),
    # ---------------- added after the first pdlang run (phase A re-run on hvcc for them first) ----------------
    ("p85_hv17", HEAD + obj(20, 20, "r __hv_init") + obj(150, 20, "metro 5") + obj(280, 20, "f")
     + obj(410, 20, "+ 1") + obj(540, 20, "print oC") + obj(20, 70, "loadbang 3") + obj(150, 70, "print oL")
     + con(0, 1) + con(1, 2) + con(2, 3) + con(3, 2, 0, 1) + con(2, 4) + con(5, 6),
     None, "hvcc",
     "the run-time queue path: r (999) starts a [metro 5] counter before `loadbang 3` (3): oC: 0, oL, then oC every "
     "5 ms (compared with hvcc: the metro timestamps)"),
    ("p85_hv18", HEAD + obj(20, 20, "osc~ 440") + obj(150, 20, "lop~ 1000") + obj(280, 20, "dac~")
     + obj(20, 70, "r __hv_init") + obj(150, 70, "f 3") + obj(280, 70, "print oF") + obj(410, 70, "loadbang")
     + obj(540, 70, "print o0") + con(0, 1) + con(1, 2) + con(1, 2, 0, 1) + con(3, 4) + con(4, 5) + con(6, 7),
     ["o0: bang", "oF: 3"], "it",
     "a signal patch with lop~ (lop~.pd has its own loadbang, depth 3: first, unobserved): the loadbang (depth 2) "
     "then r (depth 1) -> [f 3]: o0, oF: 3"),
    ("p85_lb29", HEAD + obj(20, 20, "loadbang 5") + obj(150, 20, "print oL") + con(0, 1),
     ["oL: bang"], "it",
     "a lone `loadbang 5`: one receiver, one bang"),
    ("p85_lb30", HEAD + obj(20, 20, "r __hv_init 5") + obj(150, 20, "print oR") + obj(280, 20, "loadbang 5")
     + obj(410, 20, "print oL") + con(0, 1) + con(2, 3),
     ["oR: bang", "oL: bang"], "it",
     "explicit 5 twice (an r, then a loadbang): equal: registration order: oR, oL"),
    # ---------------- characterisation: the instance model at the edge (pdlang refuses: the zone) ----------------
    ("p85_lb26", HEAD + obj(20, 20, "loadbang") + obj(150, 20, "print oA") + obj(280, 20, "loadbang 1999")
     + obj(410, 20, "print oB") + con(0, 1) + con(2, 3),
     ["oA: bang", "oB: bang"], "edge",
     "plain loadbang (instance 1, depth 2: 1999) vs explicit 1999: EQUAL: registration order: oA, oB (any offset "
     "k >= 1 of the counter would give 1999 - k < 1999: oB, oA)"),
    ("p85_lb27", HEAD + obj(20, 20, "loadbang") + obj(150, 20, "print oA") + obj(280, 20, "loadbang 2000")
     + obj(410, 20, "print oB") + con(0, 1) + con(2, 3),
     ["oB: bang", "oA: bang"], "edge",
     "2000 > 1999 (plain, instance 1): oB, oA"),
    ("p85_lb28", HEAD + obj(20, 20, "loadbang 1998") + obj(150, 20, "print oA") + obj(280, 20, "loadbang")
     + obj(410, 20, "print oB") + con(0, 1) + con(2, 3),
     ["oA: bang", "oB: bang"], "edge",
     "explicit 1998 vs the plain loadbang's 2000 - 2 = 1998: EQUAL: registration order: oA, oB"),
]


def main() -> int:
    for stem, text in ABS.items():
        (HERE / f"{stem}.pd").write_text(text)
    pred = ["# cycle 85 w1-init: the predicted traces (written by gen85.py from ../hvcc_quotes85.txt before any run)",
            ""]
    for stem, text, gold, kind, why in ROWS:
        (HERE / f"{stem}.pd").write_text(text)
        g = HERE / f"{stem}.golden.txt"
        if gold is not None:
            g.write_text(pr(gold))
        pred.append(f"{stem} [{kind}]: {why}")
        pred.append("    golden: " + (" | ".join(gold) if gold is not None else "(none)"))
    (HERE / "PREDICTED.txt").write_text("\n".join(pred) + "\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
