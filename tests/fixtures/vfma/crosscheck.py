#!/usr/bin/env python3
"""Cross-check: which IR-side fma count predicts the ARM object's vfma.f32?

Runs INSIDE the pdlang-ci image (needs opt, llvm-objdump on PATH).  Input: a tests/tools/sweep.py --out directory
(rows/<row>/armM.{ll,o} and armC.{ll,o}).  For every ARM candidate it prints

    raw      = `call float @llvm.fma.f32(` in the .ll the emit step wrote (the PRE-codegen IR)
    lit      = raw minus the all-literal fmas (the all-literal rule, master's sweep.py)
    <pipeline> = fmas left after `opt -S -passes=<pipeline>` on that .ll
    vfma     = `vfma.f32` in `llvm-objdump -d` of the .o

and reports, per rule, how many candidates it predicts exactly (rule == vfma) and lists the ones it does not.

usage: python3 crosscheck.py <sweep-out-dir> [--rows-from-file F]
"""
import re
import subprocess
import sys
from pathlib import Path

PIPELINES = {
    "dce": "function(dce)",
    "simp+dce": "function(instsimplify,dce)",
    "cse+simp+dce": "function(early-cse,instsimplify,dce)",
    "cse+simp+dce x2": "function(early-cse,instsimplify,dce,early-cse,instsimplify,dce)",
}
FMA = "call float @llvm.fma.f32("
LIT = re.compile(r"^float\s+(-?\d+(\.\d*)?([eE][+-]?\d+)?|0x[0-9A-Fa-f]+)$")
CALL = re.compile(r"call float @llvm\.fma\.f32\(([^)]*)\)")


def lit_rule(ll):
    n = ll.count(FMA)
    c = 0
    for m in CALL.finditer(ll):
        ops = [o.strip() for o in m.group(1).split(",")]
        if len(ops) == 3 and all(LIT.match(o) for o in ops):
            c += 1
    return n - c


def opt_count(ll, passes):
    r = subprocess.run(["opt", "-S", f"-passes={passes}", "-"], input=ll, text=True, capture_output=True)
    if r.returncode:
        raise SystemExit(f"opt failed: {r.stderr[:300]}")
    return r.stdout.count(FMA)


def b89_rule(ll):
    """sweep.py's own rule (ir_surviving_fmas), when the sweep.py of tests/tools/ has it."""
    sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "tools"))
    import sweep
    return sweep.ir_surviving_fmas(ll) if hasattr(sweep, "ir_surviving_fmas") else None


def main():
    out = Path(sys.argv[1])
    cands = sorted(out.glob("rows/*/arm[MC].ll"))
    bad = {k: [] for k in ["lit"] + list(PIPELINES) + ["surviving (sweep.py)"]}
    for ll_path in cands:
        o = ll_path.with_suffix(".o")
        if not o.exists():
            continue
        ll = ll_path.read_text()
        dis = subprocess.run(["llvm-objdump", "-d", str(o)], text=True, capture_output=True).stdout
        vf = dis.count("vfma.f32")
        row = {"raw": ll.count(FMA), "lit": lit_rule(ll), "vfma": vf}
        for k, p in PIPELINES.items():
            row[k] = opt_count(ll, p)
        row["surviving (sweep.py)"] = b89_rule(ll)
        name = f"{ll_path.parent.name}/{ll_path.stem}"
        for k in bad:
            if row[k] != vf:
                bad[k].append((name, row))
    print(f"candidates compared: {len(cands)}")
    for k, v in bad.items():
        print(f"rule {k:18s}: exact on {len(cands) - len(v)}/{len(cands)}; wrong on {len(v)}")
        for name, row in v[:40]:
            print(f"    {name:44s} raw={row['raw']} lit={row['lit']} {k}={row.get(k)} vfma={row['vfma']}")


if __name__ == "__main__":
    main()
