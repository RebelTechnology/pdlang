#!/usr/bin/env python3
"""validate.py <deviations.tsv> <checks dir> <cases/*.mk ...>: the suite is consistent.

Fails (exit 1) when
- a line of a row file is not a row or a check line, or a row has no check;
- a target is not <patch>-<mode> with mode libpd, pdlang or hvcc, or appears in two rules;
- a check line names a script that is not in tests/checks/;
- a check below exact (anything but `exact` and `trace`) has no line in deviations.tsv;
- a line of deviations.tsv matches no check line (stale), or is malformed;
- a line of tests/PROVENANCE is malformed, or its file is missing or has another sha256;
- a tests/patches/<patch>.events file has no patch beside it, is empty, or has a line not in the form of
  tests/events.h;
- a tests/patches/<patch>.receive-all marker has no patch beside it, is not empty, or sits beside a .events file.
"""
import hashlib
import os
import sys

import cases

EXACT = {"exact", "trace"}
MODES = ("libpd", "pdlang", "hvcc")

dev_tsv, checks_dir = sys.argv[1:3]
rows, errors = cases.read(sys.argv[3:])
used = set()
seen = {}
for row, _, checks in rows:
    if row in seen:
        errors.append(f"{row}: in two rules ({seen[row]}, {checks[0][2] if checks else '?'})")
    seen[row] = checks[0][2] if checks else "?"
for row, pre, checks in rows:
    if not row.rsplit("-", 1)[-1] in MODES:
        errors.append(f"{row}: the name must end in -libpd, -pdlang or -hvcc")
    if len(pre) > 2:
        errors.append(f"{row}: at most one prerequisite, the golden")
    if not checks:
        errors.append(f"{row}: no check")
    for check, args, n in checks:
        if check.startswith("_") or not os.path.isfile(os.path.join(checks_dir, check)):
            errors.append(f"{n}: {row}: no check script tests/checks/{check}")
        if check not in EXACT:
            used.add((row, check))

devs = {}
for n, line in enumerate(open(dev_tsv), 1):
    if not line.strip() or line.startswith("#"):
        continue
    f = line.rstrip("\n").split("\t")
    if len(f) != 4 or not all(f):
        errors.append(f"{dev_tsv}:{n}: needs 4 tab-separated fields: row, check, reason, reference")
        continue
    devs[(f[0], f[1])] = n
for key in sorted(used - devs.keys()):
    errors.append(f"{key[0]} {key[1]}: below exact, but not in deviations.tsv")
for key in sorted(devs.keys() - used):
    errors.append(f"{dev_tsv}:{devs[key]}: {key[0]} {key[1]}: matches no check in cases/")

# tests/PROVENANCE (beside deviations.tsv): each vendored patch's line names a file of the tree, its sha256 and a licence.
prov = os.path.join(os.path.dirname(os.path.abspath(dev_tsv)), "PROVENANCE")
root = os.path.dirname(os.path.dirname(os.path.abspath(dev_tsv)))
nprov = 0
for n, line in enumerate(open(prov) if os.path.isfile(prov) else [], 1):
    if not line.strip() or line.startswith("#"):
        continue
    f = [c.strip() for c in line.split(" | ")]
    path = os.path.join(root, f[0])
    if len(f) != 5 or not all(f):
        errors.append(f"{prov}:{n}: needs 5 fields: path | upstream path | upstream commit | sha256 | licence")
    elif not os.path.isfile(path):
        errors.append(f"{prov}:{n}: {f[0]}: no such file")
    elif hashlib.sha256(open(path, "rb").read()).hexdigest() != f[3]:
        errors.append(f"{prov}:{n}: {f[0]}: sha256 differs (a vendored patch is a verbatim copy)")
    nprov += 1

# tests/patches/<patch>.events (tests/events.h): beside its patch, one event per line, `<frame> float <receive>
# <value>` or `<frame> bang <receive>`, the frame a multiple of 64, the lines in order of frame.
patches = os.path.join(os.path.dirname(os.path.abspath(dev_tsv)), "patches")
nevents = 0
for name in sorted(os.listdir(patches)) if os.path.isdir(patches) else []:
    if not name.endswith(".events"):
        continue
    path = os.path.join(patches, name)
    nevents += 1
    if not os.path.isfile(path[: -len(".events")] + ".pd"):
        errors.append(f"{path}: no patch {name[: -len('.events')]}.pd beside it")
    last = 0
    for n, line in enumerate(open(path), 1):
        f = line.split()
        ok = len(f) in (3, 4) and f[0].isdigit() and int(f[0]) % 64 == 0 and int(f[0]) >= last
        if ok and f[1] == "bang":
            ok = len(f) == 3
        elif ok and f[1] == "float":
            try:
                ok = len(f) == 4 and float(f[3]) == float(f[3])
            except ValueError:
                ok = False
        else:
            ok = False
        if not ok:
            errors.append(f"{path}:{n}: not '<frame> float <receive> <value>' or '<frame> bang <receive>', the frame a "
                          f"multiple of 64 and not before the line above: {line.rstrip()!r}")
            continue
        last = int(f[0])
    if last == 0 and os.path.getsize(path) == 0:
        errors.append(f"{path}: empty (a patch without host events has no .events file)")

# tests/patches/<patch>.receive-all (rules.mk): an empty marker beside its patch, which has no .events file (a patch
# with events is built with --host-receive-all already).
nmarkers = 0
for name in sorted(os.listdir(patches)) if os.path.isdir(patches) else []:
    if not name.endswith(".receive-all"):
        continue
    path = os.path.join(patches, name)
    stem = path[: -len(".receive-all")]
    nmarkers += 1
    if not os.path.isfile(stem + ".pd"):
        errors.append(f"{path}: no patch {os.path.basename(stem)}.pd beside it")
    if os.path.getsize(path) != 0:
        errors.append(f"{path}: not empty (the marker holds nothing)")
    if os.path.isfile(stem + ".events"):
        errors.append(f"{path}: the patch has a .events file, which builds it with --host-receive-all already")

for e in errors:
    print("validate:", e)
nchecks = sum(len(c) for _, _, c in rows)
print(f"validate: {len(rows)} rows, {nchecks} checks, {len(devs)} deviations, {nprov} vendored patches, "
      f"{nevents} event files, {nmarkers} receive-all markers, {len(errors)} errors")
sys.exit(1 if errors else 0)
