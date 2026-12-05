#!/usr/bin/env python3
"""Cycle 130 (w3-plibpin): is a variant's Pd render byte-identical to the original's (so the edit kept Pd's behaviour)?

  python3 crates/pdlang-control/testdata/plibpin-cycle130/cmp_pd.py BASEWORK VARWORK MODE ROW
Prints `pd identical` / `pd DIFFERS (snr X dB)` for <work>/<mode>/<row>/pd.f32, and the same for pd.trace.txt.
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from firstdiff import f32s, snr  # noqa: E402


def main():
    base, var, mode, row = sys.argv[1:5]
    a, b = Path(base) / mode / row, Path(var) / mode / row
    if (a / "pd.f32").read_bytes() == (b / "pd.f32").read_bytes():
        print(f"{row}: pd identical", end="")
    else:
        print(f"{row}: pd DIFFERS (snr {snr(f32s(a / 'pd.f32'), f32s(b / 'pd.f32')):.2f} dB)", end="")
    same = (a / "pd.trace.txt").read_text() == (b / "pd.trace.txt").read_text()
    print("; trace identical" if same else "; trace DIFFERS")


if __name__ == "__main__":
    main()
