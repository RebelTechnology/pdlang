#!/usr/bin/env python3
"""Cycle 130 (w3-plibpin): first difference of each row of a plibpd.py work dir (pd.f32 vs <mode>.ctx.f32).

  python3 crates/pdlang-control/testdata/plibpin-cycle130/firstdiff.py WORKDIR MODE [ROW...]
WORKDIR is plibpd.py's --work (rows under WORKDIR/<mode>/<seo>/). Per row and channel: the first sample where
|pd - pdlang| > 1e-6 (and > 1e-3), the two values there, each side's first non-zero sample, and the SNR of
successive 4096-frame windows (where the error grows). Pure Python, any host.
"""
import math
import struct
import sys
from pathlib import Path

BS, HOST, NCH = 64, 512, 2


def f32s(p):
    b = Path(p).read_bytes()
    return struct.unpack(f"<{len(b) // 4}f", b)


def split(v, bs):
    out = [[] for _ in range(NCH)]
    for base in range(0, len(v), NCH * bs):
        for c in range(NCH):
            out[c].extend(v[base + c * bs: base + (c + 1) * bs])
    return out


def snr(a, b):
    s = sum(x * x for x in a)
    e = sum((x - y) ** 2 for x, y in zip(a, b))
    if e == 0:
        return math.inf
    if s == 0:
        return -math.inf
    return 10 * math.log10(s / e)


def first(a, b, tol):
    return next((i for i, (x, y) in enumerate(zip(a, b)) if abs(x - y) > tol), -1)


def nz(a):
    return next((i for i, x in enumerate(a) if x != 0.0), -1)


def main():
    work, mode = Path(sys.argv[1]), sys.argv[2]
    rows = sys.argv[3:] or sorted(p.name for p in (work / mode).iterdir() if (p / "pd.f32").is_file())
    for seo in rows:
        d = work / mode / seo
        pd = split(f32s(d / "pd.f32"), BS)
        pl = split(f32s(d / f"{mode}.ctx.f32"), HOST)
        n = min(len(pd[0]), len(pl[0]))
        print(f"== {seo} ({mode}) frames={n}")
        for c in range(NCH):
            a, b = pd[c][:n], pl[c][:n]
            i6, i3 = first(a, b, 1e-6), first(a, b, 1e-3)
            at = f"pd={a[i6]:.9g} pdlang={b[i6]:.9g}" if i6 >= 0 else ""
            win = " ".join(f"{snr(a[k:k + 4096], b[k:k + 4096]):.1f}" for k in range(0, n, 4096))
            print(f"  ch{c}: first>1e-6 {i6} (tick {i6 // BS if i6 >= 0 else -1}) {at}; first>1e-3 {i3}; "
                  f"nonzero pd {nz(a)} pdlang {nz(b)}; snr {snr(a, b):.2f}")
            print(f"       4096-windows: {win}")


if __name__ == "__main__":
    main()
