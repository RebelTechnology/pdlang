"""Cycle 52 (w1-hostrecv): rc scan over hvcc tests/pd/** (render-emit-mul + render-emit-ctx), base binary vs new binary (judge-probes-cycle50/rcscan.py, verbatim otherwise).
Run inside the image from the repo root:  python3 rcscan.py <SCRATCH>   (expects <SCRATCH>/{base,new}_target/debug/pdlang)
Shape copied from harness/testdata/parsefront-cycle47/rcscan.py (labels base/new)."""
import subprocess, sys
from pathlib import Path

S = sys.argv[1]
H = Path('/work/crew/workspace/owl-hvcc-migration/upstream/hvcc')
files = sorted(H.glob('tests/pd/**/*.pd'))


def rc(b, f, sub):
    r = subprocess.run([f'{S}/{b}_target/debug/pdlang', sub, str(f), f'{S}/rc_{b}.o'], capture_output=True, text=True)
    return r.returncode


chg = 0
for f in files:
    for sub in ('render-emit-mul', 'render-emit-ctx'):
        a, b = rc('base', f, sub), rc('new', f, sub)
        if a != b:
            chg += 1
            print(f'RC CHANGE {sub} {f.relative_to(H)}: base {a} -> new {b}')
print(f'files={len(files)} rc_changes={chg}')
