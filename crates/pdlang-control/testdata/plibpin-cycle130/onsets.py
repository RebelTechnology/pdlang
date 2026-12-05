#!/usr/bin/env python3
"""Cycle 130 (w3-plibpin): note onsets of one row of a plibpd.py work dir: every sample where a channel goes from
a run of >= GAP zeros to non-zero, on each side (pd, pdlang).

  python3 crates/pdlang-control/testdata/plibpin-cycle130/onsets.py WORKDIR MODE ROW [CH] [GAP]
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from firstdiff import f32s, split, BS, HOST  # noqa: E402


def onsets(x, gap):
    out, run = [], gap
    for i, v in enumerate(x):
        if v == 0.0:
            run += 1
        else:
            if run >= gap:
                out.append(i)
            run = 0
    return out


def main():
    work, mode, seo = sys.argv[1:4]
    ch = int(sys.argv[4]) if len(sys.argv) > 4 else 0
    gap = int(sys.argv[5]) if len(sys.argv) > 5 else 64
    d = Path(work) / mode / seo
    print("pd    ", onsets(split(f32s(d / "pd.f32"), BS)[ch], gap))
    print("pdlang", onsets(split(f32s(d / f"{mode}.ctx.f32"), HOST)[ch], gap))


if __name__ == "__main__":
    main()
