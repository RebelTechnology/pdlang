"""Cycle 54 (w1-midiin): hvcc's verdict on each new refusal shape (herr/r54_*.pd).
Run inside the image from the repo root: python3 crates/pdlang-codegen/testdata/midiin-cycle54/refusals_hvcc.py <SCRATCH>"""
import sys
from pathlib import Path
sys.path.insert(0, "harness")
import control_vectors as cv
S = Path(sys.argv[1])
for f in sorted(Path("crates/pdlang-codegen/testdata/midiin-cycle54/herr").glob("r54_*.pd")):
    hv = cv.run_hvcc(f, S / "hverr" / f.stem)
    errs = [e for s in hv["stages"] for e in s["errors"]]
    print(f"{f.stem}: hvcc {'REJECTS ' + str(errs[0][:2]) if errs else 'ACCEPTS (no error)'}")
