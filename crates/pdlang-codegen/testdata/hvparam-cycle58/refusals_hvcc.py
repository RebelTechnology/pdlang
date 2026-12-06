"""Cycle 58 (w1-hvparam): hvcc's verdict on each new refusal shape (herr/r58_*.pd) (midiout-cycle55/refusals_hvcc.py
shape) + the extern attributes hvcc records, under PYTHONHASHSEED 0..5 (r58_05: parse_pd_raw_args walks a set, [P5]).
Run inside the image from the repo root: python3 crates/pdlang-codegen/testdata/hvparam-cycle58/refusals_hvcc.py <SCRATCH>"""
import json
import os
import sys
from pathlib import Path
sys.path.insert(0, "harness")
import control_vectors as cv
S = Path(sys.argv[1])
for f in sorted(Path("crates/pdlang-codegen/testdata/hvparam-cycle58/herr").glob("r58_*.pd")):
    seen = []
    verdict = None
    for seed in ("0", "1", "2", "3", "4", "5"):
        os.environ["PYTHONHASHSEED"] = seed
        out = S / "hverr" / f"{f.stem}_s{seed}"
        hv = cv.run_hvcc(f, out)
        errs = [e for s in hv["stages"] for e in s["errors"]]
        warns = [w for s in hv["stages"] for w in s["warnings"]]
        v = f"hvcc {'REJECTS ' + str(errs[0][:2]) if errs else 'ACCEPTS (no error)'}" + \
            (f"; warnings {[w[:2] for w in warns]}" if warns else "")
        verdict = verdict or v
        irs = list((out / "ir").glob("*.heavy.ir.json")) if (out / "ir").exists() else []
        if irs:
            ctl = json.loads(irs[0].read_text()).get("control", {})
            seen.append(json.dumps({k: v.get("attributes") for k, v in ctl.get("receivers", {}).items()
                                    if v.get("extern")}, sort_keys=True))
    os.environ.pop("PYTHONHASHSEED", None)
    print(f"{f.stem}: {verdict}")
    if seen:
        print(f"  extern attributes over PYTHONHASHSEED 0..5: {sorted(set(seen))}")
