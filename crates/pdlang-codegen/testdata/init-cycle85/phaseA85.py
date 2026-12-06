#!/usr/bin/env python3
"""phaseA85.py -- phase A of cycle 85 w1-init: hvcc ALONE (native gcc HV_SIMD_NONE + emcc/wasmtime) on every
control probe of run_ctl85.sh, line-exact vs its golden (hvN=G, hvE=G), BEFORE any pdlang result is used. The same
harness functions as harness/forms/run_forms15.py's phase A (control_vectors.run_hvcc / build_heavy / the oracle
main / hvcc_emcc_trace / compare_lines); every subprocess has a timeout. A probe with no golden prints hvcc's trace
(native vs emcc only).

Inside the image, from the worktree root (with `ulimit -c 0`):
  python3 crates/pdlang-codegen/testdata/init-cycle85/phaseA85.py <SCRATCH>   -> stdout (cp'd to logs/phaseA85.log)
"""
from __future__ import annotations

import shutil
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
sys.path.insert(0, str(ROOT / "harness"))
import control_vectors as cv  # noqa: E402

P = "crates/pdlang-codegen/testdata/init-cycle85/ctl"
F = "harness/forms/probes"
C = "harness/testdata/forms15-cycle84/char"
ROWS = ([f"{P}/p85_{s}.pd" for s in
         "hv02 hv03 hv04 hv05 hv06 hv07 hv08 hv09 hv10 hv11 hv12 hv13 hv14 hv15 hv16 hv17 hv18 hv19 hv20 "
         "lb20 lb21 lb22 lb23 lb24 lb25 lb26 lb27 lb28 lb29 lb30".split()]
        + [f"{F}/f84_{s}.pd" for s in "lb04 lb05 lb06 lb07 lb08 lb09 lb13 lb14 lb15 lb16 un13".split()]
        + [f"{C}/c84_hvinit_alone.pd", f"{C}/c84_hvinit_prio.pd"])
_RUN = subprocess.run


def run_t(*a, **k):
    k.setdefault("timeout", 120)
    return _RUN(*a, **k)


subprocess.run = run_t


def one(rel: str, scratch: Path) -> str:
    pd = ROOT / rel
    stem = pd.stem
    gp = pd.with_name(stem + ".golden.txt")
    gold = gp.read_text().splitlines() if gp.exists() else None
    work = scratch / "phaseA" / stem
    try:
        hv = cv.run_hvcc(pd, work / "build")
    except Exception as e:  # noqa: BLE001
        return f"{stem:<18} hvcc raised: {str(e).strip().splitlines()[-1][:200] if str(e).strip() else e!r}"
    errs = [f"{s['stage']}: {e[1]}" for s in hv["stages"] for e in s["errors"]]
    warns = [f"{s['stage']}: {w[1]}" for s in hv["stages"] for w in s["warnings"]]
    if errs:
        return f"{stem:<18} hvcc rejects: {'; '.join(errs)[:220]}"
    c_dir = work / "build" / "c"
    try:
        shutil.copy2(cv.TEMPLATE_MAIN, c_dir)
        cv.build_heavy(c_dir, work / "heavy_NONE", "HV_SIMD_NONE", "gcc")
    except Exception as e:  # noqa: BLE001
        return f"{stem:<18} native build failed: {str(e)[:200]}"
    r = cv._run([str(work / "heavy_NONE"), "1"], work, timeout=120)
    if r.returncode != 0:
        return f"{stem:<18} native run exit {r.returncode}"
    nat = r.stdout.decode("utf-8").splitlines()
    try:
        em = cv.hvcc_emcc_trace(c_dir, work, 1)
    except Exception as e:  # noqa: BLE001
        return f"{stem:<18} emcc failed: {str(e)[:200]}"
    ne, _ = cv.compare_lines(nat, em)
    w = (" WARN " + "; ".join(warns)[:160]) if warns else ""
    if gold is None:
        return f"{stem:<18} no golden: nat=em {'MATCH' if ne else 'DIFF'} | hvcc: {' / '.join(nat)[:220]}{w}"
    gn, whyn = cv.compare_lines(nat, gold)
    ge, whye = cv.compare_lines(em, gold)
    s = f"{stem:<18} hvN=G {'MATCH' if gn else 'DIFF'} hvE=G {'MATCH' if ge else 'DIFF'} ({len(nat)} lines)"
    if not (gn and ge):
        s += f" {whyn[:120]} {whye[:120]} | hvcc: {' / '.join(nat)[:220]}"
    return s + w


def main(argv) -> int:
    scratch = Path(argv[0])
    with ThreadPoolExecutor(max_workers=6) as ex:
        out = list(ex.map(lambda r: one(r, scratch), ROWS))
    print("# phase A (hvcc alone, 1 x 1024 samples) on cycle 85 w1-init's control probes")
    for line in out:
        print(line)
    n = sum(1 for x in out if "hvN=G MATCH hvE=G MATCH" in x)
    g = sum(1 for x in out if "hvN=G" in x)
    print(f"# rows={len(out)} golden_rows={g} golden_match_both={n} golden_diff={g - n}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
