#!/usr/bin/env python3
"""Cycle 52 (w1-hostrecv): what hvcc itself does with each new refusal row (herr/r52_*.pd):
its errors / warnings and whether it generated C (harness/control_vectors.run_hvcc); when it
did, the hvcc native (gcc, HV_SIMD_NONE) trace of 3 blocks. Then pdlang's rc + diagnostic.
Run inside the pinned container from the worktree root:
  python3 crates/pdlang-codegen/testdata/hostrecv-cycle52/refusals_hvcc.py <pdlang> <scratch>
"""
import re
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
sys.path.insert(0, str(ROOT / "harness"))
import control_vectors as cv  # noqa: E402


def main() -> int:
    bin_, scratch = sys.argv[1], Path(sys.argv[2])
    for pd in sorted((Path(__file__).parent / "herr").glob("r52_*.pd")):
        work = scratch / f"ref_{pd.stem}"
        hv = cv.run_hvcc(pd, work / "build")
        errs = [str(e)[:160] for st in hv.get("stages", []) for e in st.get("errors", [])]
        c_dir = work / "build" / "c"
        gen = (c_dir / "Heavy_heavy.cpp").exists()
        trace = []
        if gen:
            shutil.copy2(cv.TEMPLATE_MAIN, c_dir)
            cv.build_heavy(c_dir, work / "heavy_NONE", "HV_SIMD_NONE", "gcc")
            trace = cv._lines(cv._run([str(work / "heavy_NONE"), "3"], work), "hvcc NONE run")
        r = subprocess.run([bin_, "render-emit-ctx", str(pd), str(work / "p.o")], capture_output=True, text=True)
        diag = [ln for ln in r.stderr.splitlines() if ln.strip()]
        print(f"{pd.stem}: hvcc errors={len(errs)} C generated={gen} {errs}")
        print(f"    hvcc trace (3 blocks): {trace}")
        print(f"    pdlang rc {r.returncode}: {re.sub(r'  +', ' ', diag[-1]) if diag else ''}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
