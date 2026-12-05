#!/usr/bin/env python3
"""Cycle 130 (w3-plibpin): print pd vs pdlang samples of one row of a plibpd.py work dir.

  python3 crates/pdlang-control/testdata/plibpin-cycle130/dump.py WORKDIR MODE ROW CH START COUNT [STEP]
One line per sample: index, pd, pdlang, pdlang - pd.
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from firstdiff import f32s, split, BS, HOST  # noqa: E402


def main():
    work, mode, seo, ch, start, count = sys.argv[1:7]
    step = int(sys.argv[7]) if len(sys.argv) > 7 else 1
    d = Path(work) / mode / seo
    pd = split(f32s(d / "pd.f32"), BS)[int(ch)]
    pl = split(f32s(d / f"{mode}.ctx.f32"), HOST)[int(ch)]
    for i in range(int(start), min(int(start) + int(count) * step, len(pd), len(pl)), step):
        print(f"{i:6d} {pd[i]: .9g} {pl[i]: .9g} {pl[i] - pd[i]: .3g}")


if __name__ == "__main__":
    main()
