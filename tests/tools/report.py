#!/usr/bin/env python3
"""report.py <results dir> [--match PATTERNS] <cases/*.mk ...>: one line per FAIL with its margin, then totals. Exit 1
on a FAIL or a missing result. Only the checks the row files list now are read, so results of removed checks are
ignored. With --match (make check ROWS=...) only the rows matching PATTERNS (cases.matching) are reported."""
import os
import sys

import cases

AUDIO_BELOW_EXACT = {"snr", "xcorr", "spectral", "level"}

res = sys.argv[1]
args = sys.argv[2:]
match = None
if args[:1] == ["--match"]:
    match, args = args[1], args[2:]
rows, errors = cases.read(args)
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
print(f"check: {npass} passed, {len(fails)} failed, {len(missing)} missing")
sys.exit(1 if fails or missing or errors else 0)
