#!/usr/bin/env python3
"""probes92.py -- cycle 92's OWN probes for `+~` and `*~` (w1-binop, BACKLOG B78 BF-2 / BF-5).

Batch 1's 20 + 20 forms (harness/forms/forms.py, harness/forms/probes/f70_add*.pd / f70_mul*.pd) are re-run by sweep.py --patches
(run_batch1_92.sh). This script adds shapes batch 1 did not have, each with an expected signal written from the quoted hvcc code
(hvcc_quotes92.txt BNxx, forms19's f32 kernels, the var / message timing BN10 BN13 BN14) and checked against hvcc native (gcc) AND
hvcc emcc BEFORE any pdlang run (phase A); then pdlang through harness/sweep.py --patches (phase B: native mul/ctx, wasm mul/ctx vs
hvcc native + emcc, ARM link). A probe whose expected value is REJ predicts that hvcc rejects it (BN02: an argument plus a signal
into the right inlet); phase B then shows pdlang refusing it.

It reuses run_forms19.py's phase A / phase B (not edited) with this cycle's probe dir and evidence dir.

  python3 crates/pdlang-codegen/testdata/binop-cycle92/probes92.py --gen
  python3 crates/pdlang-codegen/testdata/binop-cycle92/probes92.py --phase-a --scratch S         # inside the container
  python3 crates/pdlang-codegen/testdata/binop-cycle92/probes92.py --phase-b BIN --scratch S     # inside the container
  python3 crates/pdlang-codegen/testdata/binop-cycle92/probes92.py --list

Probe stems are `f92_<id>`. Geometry = the sweep's 48000 Hz / 480 / 100 blocks. Stdlib only (plus the harness).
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
FORMS92: list = []
var_fn = F.var_fn
f32 = F.f32
REJ = F.REJ


def add(fid, obj, inlet, shape, hvcc, cite, build, expect):
    F.form(fid, obj, inlet, shape, hvcc, cite, build, expect)
    f = F.FORMS.pop()
    f["stem"] = f"f92_{fid}"
    f["kind"] = "sig"
    FORMS92.append(f)


def ss(msgs, inlet):
    return [(ms, m, inlet) for ms, m in msgs]


def sends_probe(obj_text, left=None, right=None, right_sends=(), left_sends=(), tap_left=True, tap_right=False):
    """obj_text with `left` / `right` source kinds (None = unconnected) into inlet 0 / 1, messages (ms, text) into the right /
    left inlet; the left source is tapped to the dac~'s right channel when `tap_left`, the right one when `tap_right`."""
    def bb():
        g = F.G19()
        x = g.add(f"obj {obj_text}")
        lo = ro = None
        if left is not None:
            lo = F.src(g, left)
            g.conn(lo, 0, x, 0)
        if right is not None:
            ro = F.src(g, right)
            g.conn(ro, 0, x, 1)
        for ms, m in right_sends:
            g.send(ms, m, x, 1)
        for ms, m in left_sends:
            g.send(ms, m, x, 0)
        tap = lo if tap_left and lo is not None else (ro if tap_right else None)
        g.dac2(x, tap)
        return g
    return bb


def in_sub_right_only(inner, outer_src="osc"):
    """[outer_src] -> a [pd sub] whose [inlet~] feeds ONLY the right inlet of `inner`; the left inlet is unconnected."""
    def bb():
        g = F.G19()
        sub = g.raw(F.F15.sub("sub", ["obj inlet~", f"obj {inner}", "obj outlet~"], [(0, 0, 1, 1), (1, 0, 2, 0)]))
        o = F.src(g, outer_src)
        g.conn(o, 0, sub, 0)
        g.dac2(sub, o)
        return g
    return bb


# --------------------------------------------------------------------------- the probes
def build_all() -> None:
    FORMS92.clear()
    q = "BN02,BN03,BN05,BN08"
    # ---- (1) the task's three probes
    add("bs01", "*~", "1", "`*~` with no argument fed ONLY from the right inlet inside a [pd sub] ([inlet~] -> `*~` right, "
        "left unconnected); [osc~ 300] outside (tapped)", "the left inlet gets a var 0 (BN02) in the nested graph; `*~` is "
        "`0 * y` (ff, BN06) = 0 in every sample", q + ",BN06",
        in_sub_right_only("*~"), lambda i, r: 0.0 * r)
    add("bs02", "+~", "1", "`+~` with no argument fed ONLY from the right inlet inside a [pd sub] (left unconnected); "
        "[osc~ 300] outside (tapped)", "var 0 on the left (BN02), `0 + y` (ff, BN06) = y: a NON-silent check of the same shape",
        q + ",BN06", in_sub_right_only("+~"), lambda i, r: f32(0.0 + r))
    s3 = [(50, "set 3"), (100, "0.5")]
    add("bs03", "*~", "1", "`*~` (no argument), [osc~ 300] left (tapped); `set 3` at 50 ms, then 0.5 at 100 ms into the right "
        "inlet", "no argument + control right inlet: pd2hv inserts a var 0 (BN02); the var ignores `set 3` (element 0 a symbol, "
        "BN10 BN13 BN14), then takes 0.5: x * 0 until sample 4800, x * 0.5 after", q + ",BN10,BN13,BN14",
        sends_probe("*~", left="osc", right_sends=s3),
        (lambda v: lambda i, r: f32(r * v(i)))(var_fn("0", ss(s3, 1), 1)))
    add("bs04", "+~ foo", "0+1", "`+~ foo` with a signal on BOTH inlets ([osc~ 300] left, [phasor~ 100] right)",
        "an argument (any text) plus a signal into the right inlet = ERROR `signal outlet connected to nonsignal inlet` (BN02): "
        "hvcc rejects it, so pdlang must refuse it", "BN02",
        sends_probe("+~ foo", left="osc", right="ph", tap_left=True), REJ)
    add("bs05", "*~ foo", "0+1", "`*~ foo` with a signal on BOTH inlets ([osc~ 300] left, [phasor~ 100] right)",
        "the same rule for `*~`: hvcc rejects it", "BN02",
        sends_probe("*~ foo", left="osc", right="ph", tap_left=True), REJ)

    # ---- (2) the unconnected left inlet with control messages into the right (`+~` and `*~`)
    s4 = [(50, "0.5"), (90, "symbol x"), (120, "bang"), (150, "-0.25")]
    add("bs06", "+~", "1", "`+~` (no argument), NOTHING into the left inlet; 0.5 at 50 ms, `symbol x` at 90, `bang` at 120, "
        "-0.25 at 150 into the right inlet", "left var 0 (BN02 BN05), right var 0 (BN02): `0 + v`; the var ignores the symbol and "
        "the bang (BN10)", q + ",BN10,BN13,BN14",
        sends_probe("+~", right_sends=s4, tap_left=False),
        (lambda v: lambda i, r: f32(0.0 + v(i)))(var_fn("0", ss(s4, 1), 1)))
    s5 = [(100, "0.25")]
    add("bs07", "+~ foo", "1", "`+~ foo` (a symbol argument), NOTHING into the left inlet, 0.25 at 100 ms into the right inlet",
        "WARNING `foo` cannot be resolved to a number, k = 0 (BN02); the argument makes the right inlet control: `fc` (BN07) with "
        "the var starting at k = 0; the left var 0 (BN02)", q + ",BN07",
        sends_probe("+~ foo", right_sends=s5, tap_left=False),
        (lambda v: lambda i, r: f32(0.0 + v(i)))(var_fn("0", ss(s5, 1), 1)))
    add("bs08", "*~ foo", "1", "`*~ foo`, [osc~ 300] left (tapped), 0.25 at 100 ms into the right inlet",
        "k = 0 (BN02) with a control right inlet: `fc` (BN07), the var starts at 0 and takes 0.25: x * 0, then x * 0.25",
        q + ",BN07", sends_probe("*~ foo", left="osc", right_sends=s5),
        (lambda v: lambda i, r: f32(r * v(i)))(var_fn("0", ss(s5, 1), 1)))
    add("bs09", "+~ 0.5", "1", "`+~ 0.5`, NOTHING into the left inlet, 0.25 at 100 ms into the right inlet",
        "left var 0 (BN02 BN05); the argument 0.5 with a control right inlet is `fc` (BN07): the var starts at 0.5, then 0.25",
        q + ",BN07", sends_probe("+~ 0.5", right_sends=s5, tap_left=False),
        (lambda v: lambda i, r: f32(0.0 + v(i)))(var_fn("0.5", ss(s5, 1), 1)))
    add("bs10", "+~ + *~", "0+1", "`+~` and `*~` (no argument) with NOTHING connected to either inlet, both into the dac~ "
        "(left: `+~`, right: `*~`)", "both left inlets get a var 0 (BN02); `+~` with no right connection is `+ 0` (identity, "
        "BN08) = the var = 0, `*~` is `* 0` = removed (BN08): silence", q,
        lambda: _both_unconnected(), lambda i, r: 0.0)

    # ---- (3) the BF-5 `foo` argument, a fan-in into the right inlet, a symbol-only message
    add("bs11", "+~", "1", "`+~` with the LEFT inlet unconnected and TWO signals (x and x * -0.5) into the right inlet (fan-in)",
        "the fan-in is summed before the kernel (Z34); the left var 0 (BN02): 0 + (y + y * -0.5)", q + ",BN06,Z34",
        F.probe("+~", right=("k1000", "neg:R0"), tap="R0"), lambda i, r: f32(0.0 + f32(r + f32(r * -0.5))))
    add("bs12", "+~", "0", "`+~` with only a `symbol x` message into the (control-only) left inlet and [osc~ 300] on the right",
        "the left var 0 never changes (BN10): `0 + y`; the symbol-led message box is dropped (BF-2)", q + ",BN10,BN13",
        sends_probe("+~", right="osc", left_sends=[(50, "symbol x")], tap_right=True), lambda i, r: f32(0.0 + r))
    add("bs13", "*~", "1", "`*~` (no argument), [osc~ 300] left (tapped), only a `symbol x` message into the right inlet",
        "the right var 0 never changes (BN10): `x * 0` = 0", q + ",BN10,BN13",
        sends_probe("*~", left="osc", right_sends=[(50, "symbol x")]), lambda i, r: f32(r * 0.0))
    add("bs14", "+~ foo -> *~ 3", "0+1", "`+~ foo` (right unconnected, k = 0: a pass-through) of [osc~ 300] into `*~ 3`, tapped",
        "WARNING + k = 0 (BN02), `+ 0` = identity (BN08), then `*~ 3` (constant k): 3 * x", q + ",BN08", _chain_foo(),
        lambda i, r: f32(r * 3.0))
    add("bs16", "+~ 0.5", "-", "`+~ 0.5` with NOTHING connected to either inlet, into the dac~ (both channels)",
        "left var 0 (BN02 BN05), right unconnected with k = 0.5: `f_` -> `__add~f` + `__var_k~f` 0.5 (BN08): 0 + 0.5 = 0.5",
        q + ",BN08", lambda: _bare("+~ 0.5"), lambda i, r: f32(0.0 + 0.5))
    add("bs17", "*~ 2", "-", "`*~ 2` with NOTHING connected to either inlet, into the dac~ (both channels)",
        "left var 0, k = 2: `__mul~f` + `__var_k~f` 2 (BN08): 0 * 2 = 0", q + ",BN08", lambda: _bare("*~ 2"),
        lambda i, r: f32(0.0 * 2.0))
    add("bs18", "+~ 0", "-", "`+~ 0` with NOTHING connected to either inlet, into the dac~ (both channels)",
        "left var 0, k = 0 and nothing on the right: the identity case (BN08) with one left connection passes the var through: 0",
        q + ",BN08", lambda: _bare("+~ 0"), lambda i, r: 0.0)
    add("bs19", "*~ 1", "-", "`*~ 1` with NOTHING connected to either inlet, into the dac~ (both channels)",
        "left var 0, k = 1: the identity case passes the var through: 0", q + ",BN08", lambda: _bare("*~ 1"), lambda i, r: 0.0)

    def mul_into_add(mul_text):
        def bb():
            g = F.G19()
            o = g.add("obj osc~ 300")
            p = g.add("obj phasor~ 100")
            m = g.add(f"obj {mul_text}")
            a = g.add("obj +~")
            g.conn(o, 0, m, 0)
            if mul_text == "*~":
                g.conn(p, 0, m, 1)
            g.conn(m, 0, a, 1)
            g.dac2(a, None)
            return g
        return bb

    add("bs20", "*~ -> +~ (fma)", "1", "[osc~ 300] x [phasor~ 100] (a two-signal `*~`) into the RIGHT inlet of a `+~` whose left "
        "inlet is unconnected", "the `+~` is `__add~f` (var 0 on the left, BN06) fed by a `__mul~f` with one outlet connection: "
        "hvcc's fma_replacement fuses them (plans.rs FmaPlan); the value is `fmaf(x, y, 0)`", q + ",BN06",
        mul_into_add("*~"), None)
    add("bs21", "*~ 0.5 -> +~ (fma)", "1", "[osc~ 300] -> `*~ 0.5` into the RIGHT inlet of a `+~` whose left inlet is unconnected",
        "the same fusion with a constant multiplier (`__mul~f` with a `__var_k~f` connection)", q + ",BN06",
        mul_into_add("*~ 0.5"), None)
    # ---- (4) the right inlet set at run time by [metro 100] -> counter -> [- 3] (the run-time message queue)
    mk = F.F10.metro_k
    add("bm01", "+~", "1", "`+~` (no argument), NOTHING into the left inlet, the right inlet set by [metro 100] -> counter -> "
        "[- 3] (-3 until tick 1, then n - 3)", "left var 0 (BN02 BN05), right var 0 set by every tick (BN10): `0 + (n - 3)`",
        q + ",BN10", F.probe("+~", metro_to=1), lambda i, r: f32(0.0 + mk(i)))
    add("bm02", "*~", "1", "`*~` (no argument), [osc~ 300] left (tapped), the right inlet set by [metro 100] -> counter -> "
        "[- 3]", "the right var 0 set by every tick: x * (n - 3)", q + ",BN10",
        F.probe("*~", left=("osc",), metro_to=1, tap="L0"), lambda i, r: f32(r * mk(i)))
    build_b84()
    build_removed()
    add("bs15", "*~ -> +~", "0+1", "`*~` (no argument, left from [osc~ 300], right unconnected: removed) feeding the "
        "RIGHT inlet of `+~` whose left inlet is unconnected", "`*~ 0` is removed (BN08), so the `+~` right inlet has no "
        "connection: `0 + 0` = 0; the removal does not leave a dangling connection", q + ",BN06,BN08", _removed_into_add(),
        lambda i, r: 0.0)


def build_b84() -> None:
    """B84 (f): connections into an inlet / from an outlet the cyclone bitwise abstraction does not have. Every probe predicts
    that hvcc REJECTS it (BN17-BN22: a graph has exactly the inlets / outlets its [inlet~] / [outlet~] objects declare, and
    add_connection raises on any index beyond them, for a signal or a control connection, reachable or not)."""
    q = "BN17,BN18,BN19,BN20,BN22"

    def mk(obj, n_in, msg_inlet=None, sig_inlet=None, out_inlet=None, reachable=True, out_outlet=0):
        def bb():
            g = F.G19()
            x = g.add(f"obj {obj}")
            o = g.add("obj osc~ 300")
            g.conn(o, 0, x, 0)
            if n_in == 2:
                k = g.add("obj sig~ 255")
                g.conn(k, 0, x, 1)
            if msg_inlet is not None:
                g.send(50, "0.5", x, msg_inlet)
            if sig_inlet is not None:
                p = g.add("obj phasor~ 100")
                g.conn(p, 0, x, sig_inlet)
            d = g.add("obj dac~")
            if reachable:
                g.conn(x, out_outlet, d, 0)
                g.conn(o, 0, d, 1)
            else:
                g.conn(o, 0, d, 0)
            return g
        return bb

    add("bw01", "bitand~", "2", "a CONTROL message (0.5 at 50 ms) into inlet 2 of `bitand~` (two inlets)",
        "the connection from the message box is added to a graph with two inlet slots: out-of-range let (BN22)", q,
        mk("bitand~", 2, msg_inlet=2), REJ)
    add("bw02", "bitand~", "outlet 1", "outlet 1 of `bitand~` (one outlet) connected to the dac~",
        "the graph has one outlet slot: add_connection raises on outlet_connections[1] (BN22)", q,
        mk("bitand~", 2, out_outlet=1), REJ)
    add("bw03", "bitor~", "2", "a signal ([phasor~ 100]) into inlet 2 of `bitor~` whose OUTPUT is connected to nothing "
        "(unreachable from the dac~)", "the check is made when the graph is built, whether or not the object reaches the "
        "output (BN21 BN22)", q, mk("bitor~", 2, sig_inlet=2, reachable=False), REJ)
    add("bw04", "cyclone/bitxor~", "2", "a signal into inlet 2 of `cyclone/bitxor~` (the prefixed spelling)",
        "the same libs/cyclone abstraction through the sub-directory lookup (quotes91 BT02): out-of-range let (BN22)", q,
        mk("cyclone/bitxor~", 2, sig_inlet=2), REJ)
    add("bw05", "bitnot~", "1", "a CONTROL message (0.5 at 50 ms) into inlet 1 of `bitnot~` (one inlet)",
        "bitnot~ has one inlet slot (BN18 BN20): out-of-range let (BN22)", q, mk("bitnot~", 1, msg_inlet=1), REJ)
    add("bw06", "bitnot~", "outlet 1", "outlet 1 of `bitnot~` connected to the dac~",
        "bitnot~ has one outlet slot: out-of-range let (BN22)", q, mk("bitnot~", 1, out_outlet=1), REJ)
    add("bw07", "bitand~", "2", "a signal into inlet 2 of `bitand~` where inlets 0 and 1 are ALSO fed (the 4 batch-19 shape "
        "ba29, rebuilt)", "out-of-range let (BN22)", q, mk("bitand~", 2, sig_inlet=2), REJ)


def build_removed() -> None:
    """A `*~` whose k is 0 is REMOVED by hv2ir together with its connections (BN08): what its neighbours do then is hvcc's
    (BN05: a binop left with nothing on its left inlet is removed in turn). No golden is derived from the quotes: phase A
    renders hvcc (native and emcc) and phase B compares pdlang with it (expect None)."""
    q = "BN05,BN08"

    def chain(first, second, src_kind="osc", second_inlet=0):
        def bb():
            g = F.G19()
            o = F.src(g, src_kind)
            a = g.add(f"obj {first}")
            b = g.add(f"obj {second}")
            g.conn(o, 0, a, 0)
            g.conn(a, 0, b, second_inlet)
            if second_inlet == 1:
                o2 = g.add("obj osc~ 300")
                g.conn(o2, 0, b, 0)
            g.dac2(b, o)
            return g
        return bb

    add("bz01", "*~ -> +~ 3", "0", "[osc~ 300] -> `*~` (no argument, right unconnected: removed) -> `+~ 3` -> dac~",
        "the removed `*~` takes its connections with it; `+~ 3` is left with nothing on its left inlet (BN05)", q,
        chain("*~", "+~ 3"), None)
    add("bz02", "*~ 0 -> +~ 3", "0", "[osc~ 300] -> `*~ 0` (explicit) -> `+~ 3` -> dac~", "the same removal for an explicit "
        "zero (the shape master already compiled)", q, chain("*~ 0", "+~ 3"), None)
    add("bz03", "*~ -> *~ 2", "0", "[osc~ 300] -> `*~` (removed) -> `*~ 2` -> dac~", "BN05 on a `*~ 2` successor", q,
        chain("*~", "*~ 2"), None)
    add("bz04", "*~ -> -~ (right)", "1", "[osc~ 300] -> `*~` (removed) -> the RIGHT inlet of `-~` whose left inlet is "
        "[osc~ 300]", "the removed `*~` leaves the `-~` right inlet unconnected: `-~ 0` (identity)", q,
        chain("*~", "-~", second_inlet=1), None)
    add("bz07", "*~ -> /~ (right)", "1", "[osc~ 300] -> `*~` (removed) -> the RIGHT inlet of `/~` whose left inlet is [osc~ 300]",
        "the removed `*~` leaves the `/~` right inlet unconnected: `/~ 0` (hvcc's guarded divide: 0)", q,
        chain("*~", "/~", second_inlet=1), None)
    add("bz08", "*~ -> max~ (right)", "1", "[osc~ 300] -> `*~` (removed) -> the RIGHT inlet of `max~` whose left inlet is "
        "[osc~ 300]", "the removed `*~` leaves the `max~` right inlet unconnected: `max~ 0`", q,
        chain("*~", "max~", second_inlet=1), None)
    add("bz09", "*~ -> min~ (right)", "1", "[osc~ 300] -> `*~` (removed) -> the RIGHT inlet of `min~` whose left inlet is "
        "[osc~ 300]", "the removed `*~` leaves the `min~` right inlet unconnected: `min~ 0`", q,
        chain("*~", "min~", second_inlet=1), None)
    add("bz10", "*~ -> *~ (right)", "1", "[osc~ 300] -> `*~` (removed) -> the RIGHT inlet of `*~` whose left inlet is [osc~ 300]",
        "the removed `*~` leaves the second `*~` with k = 0 and nothing on its right inlet: it is removed in turn (silence)", q,
        chain("*~", "*~", second_inlet=1), None)

    def inf_direct():
        g = F.G19()
        s = g.add("obj sig~ 3e38")
        a = g.add("obj +~ 3e38")
        m = g.add("obj *~")
        g.conn(s, 0, a, 0)
        g.conn(a, 0, m, 0)
        g.dac2(m, None)
        return g

    add("bz05", "*~ (inf in)", "0", "[sig~ 3e38] -> [+~ 3e38] (= +inf) -> `*~` (removed) -> dac~", "hvcc removes the `*~` "
        "(0 out); a pdlang `x * 0` of +inf is NaN", q, inf_direct, None)

    def inf_explicit():
        g = F.G19()
        s = g.add("obj sig~ 3e38")
        a = g.add("obj +~ 3e38")
        m = g.add("obj *~ 0")
        g.conn(s, 0, a, 0)
        g.conn(a, 0, m, 0)
        g.dac2(m, None)
        return g

    add("bz06", "*~ 0 (inf in)", "0", "[sig~ 3e38] -> [+~ 3e38] (= +inf) -> `*~ 0` (explicit) -> dac~", "the same removal for the "
        "explicit zero master already compiled: hvcc outputs 0, master computed `inf * 0` = NaN in every sample (-inf dB)", q,
        inf_explicit, None)


def _bare(obj):
    g = F.G19()
    a = g.add(f"obj {obj}")
    g.dac2(a, a)
    return g


def _both_unconnected():
    g = F.G19()
    a = g.add("obj +~")
    m = g.add("obj *~")
    g.dac2(a, m)
    return g


def _chain_foo():
    def bb():
        g = F.G19()
        o = g.add("obj osc~ 300")
        a = g.add("obj +~ foo")
        m = g.add("obj *~ 3")
        g.conn(o, 0, a, 0)
        g.conn(a, 0, m, 0)
        g.dac2(m, o)
        return g
    return bb


def _removed_into_add():
    def bb():
        g = F.G19()
        o = F.src(g, "osc")
        m = g.add("obj *~")
        a = g.add("obj +~")
        g.conn(o, 0, m, 0)
        g.conn(m, 0, a, 1)
        g.dac2(a, o)
        return g
    return bb


def gen() -> int:
    build_all()
    PROBES.mkdir(exist_ok=True)
    stems = [f["stem"] for f in FORMS92]
    assert len(stems) == len(set(stems)), "duplicate stem"
    for f in FORMS92:
        b = f["build"]
        (PROBES / f"{f['stem']}.pd").write_text(b().text())
    print(f"own probes={len(FORMS92)}")
    return 0


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--gen", action="store_true")
    ap.add_argument("--list", action="store_true")
    ap.add_argument("--phase-a", action="store_true")
    ap.add_argument("--phase-b", metavar="BIN")
    ap.add_argument("--jobs", type=int, default=8)
    ap.add_argument("--scratch", default="/tmp/probes92")
    a = ap.parse_args()
    build_all()
    if a.list:
        for f in FORMS92:
            print(f["stem"], f["obj"], f["shape"])
        return 0
    if a.gen:
        return gen()
    import run_forms19 as R  # noqa: E402  (needs the container's python: harness, emcc_oracle, control_vectors)
    R.PROBES = PROBES
    F.FORMS[:] = FORMS92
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
