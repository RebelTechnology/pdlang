"""Cycle 60 (w1-queueops): hvcc's verdict on each new refusal shape (herr/r60_*.pd) (paramsig-cycle59/refusals_hvcc.py
shape). Run inside the image from the repo root:  python3 crates/pdlang-codegen/testdata/queueops-cycle60/refusals_hvcc.py <SCRATCH>"""
import sys
from pathlib import Path
sys.path.insert(0, "harness")
import control_vectors as cv
S = Path(sys.argv[1])
for f in sorted(Path("crates/pdlang-codegen/testdata/queueops-cycle60/herr").glob("r60_*.pd")):
    out = S / "hverr" / f.stem
    hv = cv.run_hvcc(f, out)
    errs = [e for s in hv["stages"] for e in s["errors"]]
    warns = [w for s in hv["stages"] for w in s["warnings"]]
    v = f"hvcc {'REJECTS ' + str(errs[0][:2]) if errs else 'ACCEPTS (no error)'}" + \
        (f"; warnings {[w[:2] for w in warns]}" if warns else "")
    print(f"{f.stem}: {v}")
