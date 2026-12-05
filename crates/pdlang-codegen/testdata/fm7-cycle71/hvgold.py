#!/usr/bin/env python3
"""cycle 71 (w1-fm7), phase A: check each control probe's hand-written golden against HVCC ONLY (native gcc
HV_SIMD_NONE + emcc/wasmtime), before any pdlang run. Run INSIDE the pinned image from the worktree root:

  python3 crates/pdlang-codegen/testdata/fm7-cycle71/hvgold.py <scratch> ITERS:<probe.pd> ...

A probe whose stem starts with `n` is a NEGATIVE (its golden is deliberately wrong): hvcc must DIFFER from it.
Prints one line per probe; exit 1 on any unexpected result.
"""
import shutil
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
sys.path.insert(0, str(ROOT / "harness"))
import control_vectors as cv  # noqa: E402

scr = Path(sys.argv[1])
bad = 0
for spec in sys.argv[2:]:
    it, p = spec.split(":", 1)
    pd = (ROOT / p).resolve()
    work = scr / f"hvgold_{pd.stem}"
    work.mkdir(parents=True, exist_ok=True)
    hv = cv.run_hvcc(pd, work / "hv")
    errs = [e for s in hv["stages"] for e in s["errors"]]
    if errs:
        print(f"{pd.stem:36s} hvcc ERROR {errs[0]}")
        bad += 1
        continue
    c_dir = work / "hv" / "c"
    shutil.copy2(cv.TEMPLATE_MAIN, c_dir)
    cv.build_heavy(c_dir, work / "heavy_NONE", "HV_SIMD_NONE", "gcc")
    tN = cv._lines(cv._run([str(work / "heavy_NONE"), it], work, timeout=120), "hvcc NONE run")
    tE = cv.hvcc_emcc_trace(c_dir, work, int(it))
    golden = cv.read_golden(pd) or []
    okN, whyN = cv.compare_lines(tN, golden)
    okE, whyE = cv.compare_lines(tE, golden)
    want = not pd.stem.startswith("n")
    good = okN == want and okE == want
    bad += not good
    print(f"{pd.stem:36s} it={it} hvN=G={'MATCH' if okN else 'DIFF'} hvE=G={'MATCH' if okE else 'DIFF'} "
          f"{'ok' if good else 'UNEXPECTED'} {'' if okN else whyN} | hvN: {' / '.join(tN)}")
print(f"# probes={len(sys.argv) - 2} bad={bad}")
sys.exit(1 if bad else 0)
