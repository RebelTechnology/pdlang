#!/usr/bin/env python3
"""probes91.py -- cycle 91's OWN probes for the four cyclone bitwise objects (w1-cycbit, BACKLOG B78 BF-7 / BF-24 / BF-25).

Batch 19's 32 / 32 / 32 / 24 forms per object (harness/forms/forms19.py, rendered against hvcc in cycle 88) are re-run by
phaseA.sh / phaseB.sh. This script adds shapes the batch did not have, each with an expected signal written from the quoted
hvcc code (hvcc_quotes91.txt BTxx, forms19's f32 kernels) and checked against hvcc native (gcc) AND hvcc emcc BEFORE any
pdlang run (phase A); then pdlang through harness/sweep.py --patches (phase B: native mul/ctx, wasm mul/ctx vs hvcc native +
emcc, ARM link). It reuses run_forms19.py's phase A / phase B (not edited) with this cycle's probe and evidence dirs.

  python3 crates/pdlang-codegen/testdata/cycbit-cycle91/probes91.py --gen
  python3 crates/pdlang-codegen/testdata/cycbit-cycle91/probes91.py --phase-a --scratch S         # inside the container
  python3 crates/pdlang-codegen/testdata/cycbit-cycle91/probes91.py --phase-b BIN --scratch S     # inside the container
  python3 crates/pdlang-codegen/testdata/cycbit-cycle91/probes91.py --list

Probe stems are `f91_<id>`. Geometry = the sweep's 48000 Hz / 480 / 100 blocks. Stdlib only (plus the harness).
"""
from __future__ import annotations

import argparse
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
sys.path.insert(0, str(ROOT / "harness" / "forms"))
sys.path.insert(0, str(ROOT / "harness"))
import forms19 as F  # noqa: E402

PROBES = HERE / "probes"
EVID = HERE / "own"
FORMS91: list = []
BAND, BOR, BXOR = (F.BITF[o] for o in ("bitand~", "bitor~", "bitxor~"))
GT, LT, NE, EQ = (F.CMPF[o] for o in ("greaterthan~", "lessthan~", "notequals~", "equals~"))
bnot = F.bnot
f32 = F.f32


def add(fid, obj, inlet, shape, hvcc, cite, build, expect):
    F.form(fid, obj, inlet, shape, hvcc, cite, build, expect)
    f = F.FORMS.pop()
    f["stem"] = f"f91_{fid}"
    f["kind"] = "sig"
    FORMS91.append(f)


def chain(g, left_kind, objs, tap=True):
    """left source -> objs[0] (inlet 0) -> objs[1] (inlet 0) ... -> dac~ left; the source tapped to the right channel."""
    s = F.src(g, left_kind)
    prev = s
    ids = []
    for t in objs:
        x = g.add(f"obj {t}")
        g.conn(prev, 0, x, 0)
        prev = x
        ids.append(x)
    g.dac2(prev, s if tap else None)
    return s, ids


# --------------------------------------------------------------------------- the probes
def build_all() -> None:
    FORMS91.clear()
    q = "BT04-BT10,BT13-BT16"
    # ---- (1) a creation argument AND a signal into both inlets (BF-7), each object, other argument shapes
    add("cb01", "bitor~", "arg", "`bitor~ 7`, [osc~ 300] * 1000 (tapped) left, [sig~ 1024] right (an argument AND a "
        "signal into both inlets)", "bitor~.pd reads no argument (BT05, BT08, BT09): (int) a | 1024", q + ",BT19",
        F.probe("bitor~ 7", left=("k1000",), right=("sig:1024",), tap="L0"), lambda i, r: BOR(r, 1024.0))
    add("cb02", "bitxor~", "arg", "`bitxor~ 2 9` (two arguments), [osc~ 300] * 1000 (tapped) left, [sig~ -3] right",
        "extra arguments are as unused as one (BT09): (int) a ^ -3", q + ",BT21",
        F.probe("bitxor~ 2 9", left=("k1000",), right=("sig:-3",), tap="L0"), lambda i, r: BXOR(r, -3.0))
    add("cb03", "bitnot~", "arg", "`bitnot~ foo` (a symbol argument), [osc~ 300] * 1000 tapped",
        "bitnot~.pd reads no argument (BT07, BT09): ~(int) x", "BT07-BT10,BT20,BT22",
        F.probe("bitnot~ foo", left=("k1000",), tap="L0"), lambda i, r: bnot(r))
    add("cb04", "cyclone/bitand~", "arg", "`cyclone/bitand~ 0.5` (the prefixed spelling, a fractional argument), "
        "[osc~ 300] * 1000 (tapped) left, [sig~ 255] right", "the same abstraction through the libs/<sub> lookup "
        "(BT02); the argument is unused", q + ",BT02,BT18",
        F.probe("cyclone/bitand~ 0.5", left=("k1000",), right=("sig:255",), tap="L0"), lambda i, r: BAND(r, 255.0))

    # ---- (2) a bitwise output feeding a comparison, and a comparison feeding a bitwise object
    def b5():
        g = F.G19()
        s = F.src(g, "k1000")
        a = g.add("obj bitand~ 3")
        k = g.add("obj sig~ 255")
        c = g.add("obj greaterthan~ 100")
        g.conn(s, 0, a, 0)
        g.conn(k, 0, a, 1)
        g.conn(a, 0, c, 0)
        g.dac2(c, s)
        return g
    add("cb05", "bitand~ -> greaterthan~", "arg", "`bitand~ 3` of [osc~ 300] * 1000 (tapped) and [sig~ 255], into "
        "`greaterthan~ 100`", "the bitwise output (BT18) is the comparison's left signal: (((int) a & 255) > 100)",
        q + ",BT18", b5, lambda i, r: GT(BAND(r, 255.0), 100.0))

    def b6():
        g = F.G19()
        s, ids = chain(g, "k1000", ["bitor~", "lessthan~ 0"])
        return g
    add("cb06", "bitor~ -> lessthan~", "1", "`bitor~` with its right inlet UNCONNECTED (x | 0) into `lessthan~ 0`, "
        "[osc~ 300] * 1000 tapped", "the right inlet reads ZERO (BT13-BT16, BT19): (float) (int) x, then (that < 0)",
        "BT05,BT13-BT16,BT19", b6, lambda i, r: LT(BOR(r, 0.0), 0.0))

    def b7():
        g = F.G19()
        o = F.src(g, "osc")
        c = g.add("obj greaterthan~ 0")
        x = g.add("obj bitxor~ 4")
        g.conn(o, 0, c, 0)
        g.conn(c, 0, x, 1)
        g.dac2(x, o)
        return g
    add("cb07", "greaterthan~ -> bitxor~", "0", "`greaterthan~ 0` of [osc~ 300] (tapped) into the RIGHT inlet of `bitxor~ 4`, "
        "the left inlet UNCONNECTED", "the left inlet reads ZERO, the argument is unused: 0 ^ (int) cmp",
        q + ",BT21", b7, lambda i, r: BXOR(0.0, GT(r, 0.0)))

    # ---- (3) an unconnected inlet inside a [pd sub]
    add("cb08", "bitor~", "1", "`bitor~` inside a [pd sub] (two [inlet~]) whose second inlet~ has NOTHING connected "
        "outside; [osc~ 300] * 1000 (tapped) into the first", "the pruning recurses into the nested graph (BT13): the "
        "abstraction's right inlet reads ZERO: x | 0", "BT05,BT13-BT16,BT19",
        F.in_sub("bitor~", 2, "k1000"), lambda i, r: BOR(r, 0.0))

    def b9():
        g = F.G19()
        sub = g.raw(F.F15.sub("sub", ["obj inlet~", "obj bitnot~", "obj outlet~"], [(0, 0, 1, 0), (1, 0, 2, 0)]))
        g.dac2(sub, None)
        return g
    add("cb09", "bitnot~", "0", "`bitnot~` inside a [pd sub] ([inlet~] -> bitnot~ -> [outlet~]) with NOTHING connected "
        "outside", "the sub's inlet~ is pruned (BT13), bitnot~'s inlet reads ZERO: ~0 = -1 in every sample",
        "BT07,BT13-BT16,BT20", b9, lambda i, r: bnot(0.0))

    def b10():
        g = F.G19()
        sub = g.raw(F.F15.sub("sub", ["obj inlet~", "obj inlet", "obj bitand~", "obj outlet~"],
                              [(0, 0, 2, 0), (1, 0, 2, 1), (2, 0, 3, 0)]))
        o = F.src(g, "k1000")
        g.conn(o, 0, sub, 0)
        g.send(50, "255", sub, 1)
        g.dac2(sub, o)
        return g
    add("cb10", "bitand~", "1", "`bitand~` inside a [pd sub] whose right inlet is a CONTROL [inlet] (255 at 50 ms), "
        "[osc~ 300] * 1000 (tapped) into the first", "a control message into the abstraction's plain [inlet~] is not "
        "forwarded (BT17): the right inlet reads ZERO: x & 0", "BT04,BT11,BT17,BT18",
        b10, lambda i, r: BAND(r, 0.0))

    # ---- (4) two instances, nothing connected, fan-in, an argument with an unconnected LEFT inlet
    add("cb11", "bitor~ + bitxor~", "1", "two instances (`bitor~` and `bitxor~`) with their right inlets UNCONNECTED, "
        "both fed by [osc~ 300] * 1000 (tapped), summed at the dac~", "each instance has its own zero inlet; the dac~ "
        "inlet sums them (Z34): 2 * (float) (int) x", "BT05,BT06,BT13-BT16,BT19,BT21",
        F.two_of("bitor~", "bitxor~", "k1000", None, "L"), lambda i, r: f32(BOR(r, 0.0) + BXOR(r, 0.0)))

    def b12():
        g = F.G19()
        n = g.add("obj bitnot~")
        a = g.add("obj bitand~")
        k = g.add("obj sig~ 255")
        g.conn(n, 0, a, 0)
        g.conn(k, 0, a, 1)
        g.dac2(a, None)
        return g
    add("cb12", "bitnot~ -> bitand~", "0", "`bitnot~` with NOTHING connected into the LEFT inlet of `bitand~` with "
        "[sig~ 255] right", "~0 = -1, then -1 & 255 = 255", "BT07,BT13-BT16,BT18,BT20", b12,
        lambda i, r: BAND(bnot(0.0), 255.0))
    add("cb13", "bitxor~", "0", "`bitxor~ 5` with its LEFT inlet unconnected, [osc~ 300] * 1000 (tapped) right",
        "the left inlet reads ZERO, the argument is unused: 0 ^ (int) y", q + ",BT21",
        F.probe("bitxor~ 5", right=("k1000",), tap="R0"), lambda i, r: BXOR(0.0, r))
    add("cb14", "bitor~", "1", "`bitor~` with the LEFT inlet unconnected and TWO signals (x and x * -0.5) into the right "
        "inlet (fan-in)", "the fan-in is summed before the kernel (Z34); the left reads ZERO: 0 | (int) (y + y * -0.5)",
        "BT05,BT13-BT16,BT19,Z34", F.probe("bitor~", right=("k1000", "neg:R0"), tap="R0"),
        lambda i, r: BOR(0.0, f32(r + f32(r * -0.5))))
    add("cb15", "bitand~", "1", "`bitand~ 3` with the right inlet fed ONLY by a message (7 at 50 ms) and a signal "
        "([osc~ 300] * 1000, tapped) on the left", "the message is dropped (BT17), the right inlet reads ZERO, the "
        "argument is unused: x & 0", q + ",BT18",
        F.probe("bitand~ 3", left=("k1000",), sends=[(50, "7", 1)], tap="L0"), lambda i, r: BAND(r, 0.0))
    add("cb16", "bitor~", "0", "`bitor~ 3` with the left inlet fed ONLY by a message (7 at 50 ms), [sig~ 255] right",
        "the message is dropped (BT17), the left reads ZERO: 0 | 255", q + ",BT19",
        F.probe("bitor~ 3", right=("sig:255",), sends=[(50, "7", 0)]), lambda i, r: BOR(0.0, 255.0))


def gen() -> int:
    build_all()
    PROBES.mkdir(exist_ok=True)
    stems = [f["stem"] for f in FORMS91]
    assert len(stems) == len(set(stems)), "duplicate stem"
    for f in FORMS91:
        (PROBES / f"{f['stem']}.pd").write_text(f["build"]().text())
    print(f"own probes={len(FORMS91)}")
    return 0


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--gen", action="store_true")
    ap.add_argument("--list", action="store_true")
    ap.add_argument("--phase-a", action="store_true")
    ap.add_argument("--phase-b", metavar="BIN")
    ap.add_argument("--jobs", type=int, default=8)
    ap.add_argument("--scratch", default="/tmp/probes91")
    a = ap.parse_args()
    build_all()
    if a.list:
        for f in FORMS91:
            print(f["stem"], f["obj"], f["shape"])
        return 0
    if a.gen:
        return gen()
    import run_forms19 as R  # noqa: E402  (needs the container's python: harness, emcc_oracle, control_vectors)
    R.PROBES = PROBES
    F.FORMS[:] = FORMS91
    EVID.mkdir(exist_ok=True)
    ns = argparse.Namespace(evidence=str(EVID), scratch=a.scratch, jobs=a.jobs, pdlang=a.phase_b)
    if a.phase_a:
        return R.phase_a(ns)
    if a.phase_b:
        return R.phase_b(ns)
    ap.error("give --gen, --list, --phase-a or --phase-b BIN")
    return 2


if __name__ == "__main__":
    sys.exit(main())
