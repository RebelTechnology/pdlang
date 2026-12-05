#!/usr/bin/env python3
"""Cycle 52 (w1-hostrecv): is hvcc's OWN output for a patch trustworthy? (B43 check)

Builds hvcc's C for each patch (harness/control_vectors.run_hvcc), runs it native (gcc,
HV_SIMD_NONE) and through emcc + wasmtime (control_vectors.hvcc_emcc_trace), and compares both
traces with the golden file line by line. Run inside the pinned container from the worktree root:
  python3 crates/pdlang-codegen/testdata/hostrecv-cycle52/hvcc_oracle.py <scratch> <iters>:<patch.pd> ...
Prints one line per patch: `hvN=G MATCH|DIFF  hvE=G MATCH|DIFF  lines ...` (+ the first diff).
"""
import shutil
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
sys.path.insert(0, str(ROOT / "harness"))
import control_vectors as cv  # noqa: E402


def main() -> int:
    scratch = Path(sys.argv[1])
    bad = 0
    for spec in sys.argv[2:]:
        it, _, p = spec.partition(":")
        pd = Path(p).resolve()
        work = scratch / f"oracle_{pd.stem}"
        hv = cv.run_hvcc(pd, work / "build")
        errs = [e for st in hv.get("stages", []) for e in st.get("errors", [])]
        c_dir = work / "build" / "c"
        shutil.copy2(cv.TEMPLATE_MAIN, c_dir)
        cv.build_heavy(c_dir, work / "heavy_NONE", "HV_SIMD_NONE", "gcc")
        nat = cv._lines(cv._run([str(work / "heavy_NONE"), it], work), "hvcc NONE run")
        em = cv.hvcc_emcc_trace(c_dir, work, int(it))
        gold = cv.golden_path(pd).read_text().splitlines()
        out = [f"{pd.name} it={it} hvcc_errors={len(errs)}"]
        for col, tr in (("hvN=G", nat), ("hvE=G", em)):
            eq, w = cv.compare_lines(tr, gold)
            out.append(f"{col} {'MATCH' if eq else 'DIFF'}")
            if not eq:
                bad += 1
                out.append(f"[{col}] {w}")
        out.append(f"lines golden={len(gold)} hvN={len(nat)} hvE={len(em)}")
        print("  ".join(out), flush=True)
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
