#!/usr/bin/env python3
"""owl_blockers.py (cycle 60, w1-queueops): witch-template.pd's remaining blockers, measured in order with a given pdlang
(paramsig-cycle59/owl_blockers.py shape). Variants are written to <SCRATCH> only (never committed):
  v0 = hvparam-cycle58/owl/witch-template.pd verbatim (sha256 = SOURCES.txt);
  v1 = v0 with `adc~` replaced by `sig~ 0` (no signal input: what, if anything, blocks after adc~, B66).
For each: rc + the last diagnostic line of all four ctx emits (native, wasm, arm) and of render-emit-mul.
Run inside the image from the repo root:  python3 crates/pdlang-codegen/testdata/queueops-cycle60/owl_blockers.py <PDLANG> <SCRATCH>
"""
import hashlib
import re
import subprocess
import sys
from pathlib import Path

B, S = sys.argv[1], Path(sys.argv[2])
S.mkdir(parents=True, exist_ok=True)
src_p = Path("crates/pdlang-codegen/testdata/hvparam-cycle58/owl/witch-template.pd")
src = src_p.read_text()
print(f"witch-template.pd sha256 {hashlib.sha256(src_p.read_bytes()).hexdigest()}")
v1 = src.replace("#X obj 218 127 adc~;", "#X obj 218 127 sig~ 0;")
assert v1 != src
for name, text in (("v0_verbatim", src), ("v1_adc_as_sig0", v1)):
    p = S / f"witch_{name}.pd"
    p.write_text(text)
    for sub in ("render-emit-ctx", "render-emit-ctx-wasm", "render-emit-ctx-arm", "render-emit-mul"):
        r = subprocess.run([B, sub, str(p), str(S / "w.o")], capture_output=True, text=True)
        diag = [ln for ln in r.stderr.splitlines() if ln.strip() and not re.match(r"^\s", ln)]
        print(f"{name} {sub}: rc {r.returncode}: {(diag[-1] if diag else '')[:400]}")
