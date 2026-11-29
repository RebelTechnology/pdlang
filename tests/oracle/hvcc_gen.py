"""hvcc_gen.py <patch.pd> <out dir>: run mainline hvcc on a patch and write its C / C++ into <out dir>/c.

Run with the hvcc venv's Python (the CI image's $PDLANG_HVCC_PY, which imports hvcc from the checkout at
$PDLANG_HVCC_SRC), as harness/harness.py's hvcc_generate_c does; standard library otherwise. Exits 1 when hvcc
reports an error notification for any of its generators, printing them. hvcc gives every object a fresh random id
on each run, so two runs' C differ in names; tests/oracle/hvcc_render.sh renders each and rules.mk keeps a golden
only when the two renders are identical.
"""
import sys
from pathlib import Path

import hvcc

pd, out = Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve()
res = hvcc.compile_dataflow(pd, out, verbose=False)
errs = [(k, [str(e) for e in r.notifs.errors]) for k, r in res.root.items() if r.notifs.has_error]
if errs:
    print(f"hvcc_gen: {pd}: hvcc reports errors: {errs}", file=sys.stderr)
    sys.exit(1)
if not (out / "c" / "Heavy_heavy.h").is_file():
    print(f"hvcc_gen: {pd}: hvcc wrote no {out / 'c' / 'Heavy_heavy.h'}", file=sys.stderr)
    sys.exit(1)
