"""Cycle 58 (w1-hvparam): rc scan over hvcc tests/pd/** (render-emit-mul + render-emit-ctx), base binary vs new
binary (cyclone2-cycle57/rcscan.py, copied unchanged but this docstring; the binaries are passed explicitly).
Run inside the image from the repo root:  python3 rcscan.py <BASE_PDLANG> <NEW_PDLANG> <SCRATCH>"""
import subprocess, sys
from pathlib import Path

BASE, NEW, S = sys.argv[1], sys.argv[2], sys.argv[3]
H = Path('/work/crew/workspace/owl-hvcc-migration/upstream/hvcc')
files = sorted(H.glob('tests/pd/**/*.pd'))


def rc(b, f, sub):
    r = subprocess.run([b, sub, str(f), f'{S}/rc_scan.o'], capture_output=True, text=True)
    return r.returncode


chg = 0
for f in files:
    for sub in ('render-emit-mul', 'render-emit-ctx'):
        a, b = rc(BASE, f, sub), rc(NEW, f, sub)
        if a != b:
            chg += 1
            print(f'RC CHANGE {sub} {f.relative_to(H)}: base {a} -> new {b}')
print(f'files={len(files)} rc_changes={chg}')
