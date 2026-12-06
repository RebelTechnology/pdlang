#!/usr/bin/env python3
"""report.py <results dir> [--match PATTERNS] <cases/*.mk ...>: one line per FAIL with its margin, then totals. Exit 1
on a FAIL or a missing result. Only the checks the row files list now are read, so results of removed checks are
ignored. With --match (make check ROWS=...) only the rows matching PATTERNS (cases.matching) are reported. The rows
the suite derives from the hvcc-golden rows (cases.derived_rows: a wasm32 render and a thumbv7em link of each) are
reported as any row, and the totals line ends with the counts of: the wasm32 renders (`-hvcc-wasm32`,
`-extlib-wasm32`), the thumbv7em links (`-hvcc-thumbv7em`, an ARM_CPU row's `-hvcc-thumbv7em-m7`,
`-extlib-thumbv7em`), the C externals library rows (cases.ext_lib_rows: `-extlib`, `-extlib-wasm32`,
`-extlib-thumbv7em`, so two of its kinds are also in the first two counts), the -fmath=host rows
(cases.fmath_host_rows) and the inexact builds' rows (cases.inexact_rows, judged by `tol`)."""
import os
import sys

import cases

AUDIO_BELOW_EXACT = {"snr", "xcorr", "spectral", "level"}

res = sys.argv[1]
args = sys.argv[2:]
match = None
if args[:1] == ["--match"]:
    match, args = args[1], args[2:]
rows, errors = cases.read(args, derived=True)
if match is not None:
    rows = cases.matching(rows, match)
npass, fails, missing = 0, [], []
for row, _, checks in sorted(rows):
    for check, args, _ in checks:
        p = os.path.join(res, f"{row}.{check}")
        if not os.path.isfile(p):
            missing.append(f"{row} {check}")
            continue
        line = open(p).read().strip()
        if line.startswith("PASS"):
            npass += 1
        else:
            fails.append(f"FAIL {row} {check} {' '.join(args)}: {line[5:]}")
notes = []
for row, pre, checks in sorted(rows):
    if len(pre) == 2 and any(c in AUDIO_BELOW_EXACT for c, _, _ in checks):
        try:
            if open(pre[0], "rb").read() == open(pre[1], "rb").read():
                notes.append(f"NOTE {row}: the audio is bit-identical to {pre[1]}: its audio checks below exact can become exact")
        except OSError:
            pass
for f in fails:
    print(f)
for m in missing:
    print(f"MISSING {m} (the check did not run: see the make output above)")
for e in errors:
    print("ERROR", e)
for n in notes:
    print(n)
WASM_KINDS = ("-hvcc" + cases.WASM32, cases.EXTLIB + cases.WASM32)
ARM_KINDS = (("-hvcc" + cases.THUMBV7EM,) + tuple("-hvcc" + cases.THUMBV7EM + s for s in cases.ARM_CPUS.values())
             + (cases.EXTLIB + cases.THUMBV7EM,))
EXT_KINDS = (cases.EXTLIB, cases.EXTLIB + cases.WASM32, cases.EXTLIB + cases.THUMBV7EM)
nwasm = sum(r.endswith(WASM_KINDS) for r, _, _ in rows)
narm = sum(r.endswith(ARM_KINDS) for r, _, _ in rows)
next_ = sum(r.endswith(EXT_KINDS) for r, _, _ in rows)
nfm = sum(r.endswith(cases.FMATH) for r, _, _ in rows)
nix = sum(any(c == cases.TOL_CHECK for c, _, _ in checks) for _, _, checks in rows)
print(f"check: {npass} passed, {len(fails)} failed, {len(missing)} missing ({len(rows)} rows, of which {nwasm} "
      f"wasm32 renders, {narm} thumbv7em links, {next_} C externals library rows, {nfm} -fmath=host builds and "
      f"{nix} inexact builds)")
sys.exit(1 if fails or missing or errors else 0)
