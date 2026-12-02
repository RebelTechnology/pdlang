#!/usr/bin/env python3
"""validate.py <deviations.tsv> <checks dir> <cases/*.mk ...>: the suite is consistent.

Fails (exit 1) when
- a line of a row file is not a row or a check line, or a row has no check;
- a target is not <patch>-<mode> with mode libpd, pdlang or hvcc, or appears in two rules;
- a check line names a script that is not in tests/checks/;
- a check below exact (anything but `exact`, `trace` and the negative `trace-differs`) has no line in
  deviations.tsv;
- a line of deviations.tsv matches no check line (stale), or is malformed;
- a line of tests/PROVENANCE is malformed, or its file is missing or has another sha256;
- a file is directly in tests/patches/, or a folder there is neither a row family's (tests/cases/<family>.mk) nor
  shared/, or a link is not one to ../shared/<its name>;
- a file's name is in two folders of tests/patches/, or a row's patch is not in its family's folder;
- tests/tools/relocate.py's check (relocate.problems(), the placement half of `relocate.py --check`) finds a file of
  no kind it knows (a stray file, a marker with no patch of its stem), a file outside its folder, or a missing or bad
  link;
- a tests/patches/<family>/<patch>.events file has no patch beside it, is empty, or has a line not in the form of
  tests/events.h;
- a tests/patches/<family>/<patch>.host-sends marker has no patch beside it, is not empty, or its patch has a row
  that is not a -hvcc row against the patch's hvcc golden;
- a tests/patches/<family>/<patch>.receive-all marker has no patch beside it, is not empty, or sits beside a .events
  file;
- a tests/patches/<family>/<patch>.param-info marker has no patch beside it, is not empty, or its patch has a row
  that is not a -hvcc row against the patch's hvcc golden with a `param-info` check; or a row has a `param-info`
  check and its patch no marker;
- a tests/patches/<family>/<patch>.ext-path marker has no patch beside it, or is not one line naming a folder of the
  repository by a path relative to its root;
- a tests/patches/<family>/<patch>.sr marker has no patch beside it, or is not one line holding a positive integer;
- a tests/patches/<family>/<patch>.frames marker has no patch beside it, or is not one line holding a positive
  integer;
- a tests/patches/<family>/<patch>.wasm-golden marker has no patch beside it, is not empty, or its patch has no -hvcc
  row against its hvcc golden;
- a tests/patches/hostblock/<name>.host-blocks marker is not one line of distinct positive integers, or `name` is
  neither a row family nor a patch with a libpd or pdlang row; or tests/patches/hostblock/ holds another file;
- a tests/patches/<family>/<patch>.fmath-host marker has no patch beside it, is not empty, or its patch has no row;
- a row names an hvcc golden (golden/hvcc/...) but is not a -hvcc row, or the golden is not its own patch's;
- a check argument names a golden (cases.arg_goldens) that is not the row's own patch's libpd or hvcc golden, or is
  the row's prerequisite already;
- cases/hvscope.mk's `# supported.md <row>, <section>: <name>` lines are not the rows of mainline hvcc's
  supported.md ($PDLANG_HVCC_SRC) in its order, one names no -hvcc row, or a rule of the family is not mapped;
- a row's patch, or an abstraction it loads, instantiates a class that resolves to no file of the suite and is no
  class pdlang knows (tests/tools/absdeps.py problems(): a missing abstraction), unless a row of the patch has a
  `refused` or `warned` check.

The rows the suite derives from the hvcc-golden rows (cases.derived_rows: `<patch>-hvcc-wasm32`, the row's checks,
and `<patch>-hvcc-thumbv7em`, the check `link`) are counted in the summary line, and their check scripts must exist;
a check below exact in a derived row is covered by its row's deviations.tsv line. So are the host-block rows
(cases.host_block_rows, each with its row's checks) and the -fmath=host rows (cases.fmath_host_rows, `exact`,
`trace` and `nolibm` against the row's own render), counted apart.
"""
import hashlib
import os
import re
import sys

import cases

# tests/events.h's TEST_EVENT_MAX: the most values a list event holds, or atoms a msg event.
EVENT_MAX = 16


def is_number(s):
    """A value C's strtof reads whole: a decimal or exponent form (not NaN, which a host event never holds)."""
    try:
        v = float(s)
    except ValueError:
        return False
    return v == v


# tests/events.h's TEST_EVENT_SYM: a msg event's symbol atom holds fewer bytes.
EVENT_SYM = 128


def is_atom(s):
    """A msg event's atom (tests/events.h): `b`, `f:<value>` or `s:<symbol>`."""
    if s == "b":
        return True
    if s.startswith("f:"):
        return is_number(s[2:])
    return s.startswith("s:") and 1 <= len(s[2:].encode()) < EVENT_SYM

# The checks that need no deviations.tsv line: the exact ones (`param-info`: the descriptor line for line), and
# `trace-differs` (a negative row's check, which holds that a row does not give another oracle's trace; no bar below
# exact).
EXACT = {"exact", "trace", "trace-differs", "param-info"}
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
    for g in pre[1:]:
        if g.startswith("golden/hvcc/") and (not row.endswith("-hvcc") or g != f"golden/hvcc/{row[:-5]}.out"):
            errors.append(f"{row}: an hvcc golden is golden/hvcc/<patch>.out of a -hvcc row's own patch, not {g}")
    patch = row.rsplit("-", 1)[0]
    for g in cases.arg_goldens(checks):
        if g not in (f"golden/libpd/{patch}.out", f"golden/hvcc/{patch}.out") or g in pre[1:]:
            errors.append(f"{row}: a check's golden is the other oracle's golden of the row's own patch "
                          f"(golden/libpd/ or golden/hvcc/{patch}.out, not the row's prerequisite), not {g}")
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

# tests/patches/: one folder per row family, tests/patches/<family>/ for tests/cases/<family>.mk, plus
# tests/patches/shared/ for an abstraction several families load, with a link ../shared/<name> to it in each of their
# folders (tools/relocate.py moves a file to its folder). A name is in one folder only, and a row's patch is in its
# own family's folder.
patches = os.path.join(os.path.dirname(os.path.abspath(dev_tsv)), "patches")
SHARED = "shared"
family_of = {os.path.splitext(os.path.basename(mk))[0]: mk for mk in sys.argv[3:]}
located = {}
files = []
for folder in sorted(os.listdir(patches)) if os.path.isdir(patches) else []:
    fpath = os.path.join(patches, folder)
    if not os.path.isdir(fpath) or os.path.islink(fpath):
        errors.append(f"{fpath}: directly in tests/patches/, not in its family's folder (tests/tools/relocate.py moves it)")
        continue
    if folder not in family_of and folder != SHARED:
        errors.append(f"{fpath}/: a folder of no row family (no tests/cases/{folder}.mk)")
    for name in sorted(os.listdir(fpath)):
        path = os.path.join(fpath, name)
        if os.path.islink(path):
            if folder == SHARED or os.readlink(path) != f"../{SHARED}/{name}" or not os.path.isfile(path):
                errors.append(f"{path}: a link, but not one to an abstraction ../{SHARED}/{name}")
            continue
        located.setdefault(name, []).append(folder)
        files.append((folder, name, path))
for name, folders in sorted(located.items()):
    if len(folders) > 1:
        errors.append(f"{name}: in {len(folders)} folders, "
                      + ", ".join(f"tests/patches/{f}/" for f in folders) + " (a name is unique in the suite)")
for fam, mk in sorted(family_of.items()):
    done = set()
    for row, _, _ in cases.read([mk])[0]:
        patch = row.rsplit("-", 1)[0]
        folders = located.get(patch + ".pd", [])
        if fam in folders or patch in done:
            continue
        done.add(patch)
        where = ", ".join(f"tests/patches/{f}/" for f in folders) or "no folder"
        errors.append(f"{row}: its patch {patch}.pd is in {where}, not in its family's folder tests/patches/{fam}/ ({mk})")
# tools/relocate.py's placement check reads the whole tree beside this script (every family, not only the row files
# given), as `relocate.py --check` does.
if os.path.isdir(patches):
    import relocate

    for p in relocate.problems():
        errors.append(f"relocate: {p} (tests/tools/relocate.py --check)")

# tests/patches/<family>/<patch>.events (tests/events.h): beside its patch, one event per line, `<frame> float
# <receive> <value>`, `<frame> bang <receive>`, `<frame> list <receive | 0xHASH> <value>...` or `<frame> msg
# <receive | 0xHASH> <atom>...` (each atom `f:<value>`, `s:<symbol>` or `b`), each frame with an optional
# `+<delay ms>`, the frame a multiple of 64, the lines in order of frame.
nevents = 0
for _, name, path in files:
    if not name.endswith(".events"):
        continue
    nevents += 1
    if not os.path.isfile(path[: -len(".events")] + ".pd"):
        errors.append(f"{path}: no patch {name[: -len('.events')]}.pd beside it")
    last = 0
    for n, line in enumerate(open(path), 1):
        f = line.split()
        at, _, delay = (f[0] if f else "").partition("+")
        ok = len(f) >= 3 and at.isdigit() and int(at) % 64 == 0 and int(at) >= last
        if ok and delay:
            ok = re.fullmatch(r"[0-9]+(\.[0-9]*)?|\.[0-9]+", delay) is not None
        if ok and f[1] == "bang":
            ok = len(f) == 3
        elif ok and f[1] == "float":
            ok = len(f) == 4 and is_number(f[3])
        elif ok and f[1] in ("list", "msg"):
            atom = is_number if f[1] == "list" else is_atom
            ok = (4 <= len(f) <= 3 + EVENT_MAX and all(atom(v) for v in f[3:])
                  and (not f[2].startswith("0x") or re.fullmatch(r"0x[0-9a-fA-F]{1,8}", f[2]) is not None))
        else:
            ok = False
        if not ok:
            errors.append(f"{path}:{n}: not '<frame>[+<delay ms>] float <receive> <value>', '<frame>[+<delay ms>] "
                          f"bang <receive>', '<frame>[+<delay ms>] list <receive | 0xHASH> <value>...' or "
                          f"'<frame>[+<delay ms>] msg <receive | 0xHASH> <f:value | s:symbol | b>...' (1 to "
                          f"{EVENT_MAX} values or atoms, a symbol 1 to {EVENT_SYM - 1} bytes), the frame a multiple "
                          f"of 64 and not before the line above: {line.rstrip()!r}")
            continue
        last = int(at)
    if last == 0 and os.path.getsize(path) == 0:
        errors.append(f"{path}: empty (a patch without host events has no .events file)")

# tests/patches/<family>/<patch>.receive-all (rules.mk): an empty marker beside its patch, which has no .events file
# (a patch with events is built with --host-receive-all already).
nmarkers = 0
for _, name, path in files:
    if not name.endswith(".receive-all"):
        continue
    stem = path[: -len(".receive-all")]
    nmarkers += 1
    if not os.path.isfile(stem + ".pd"):
        errors.append(f"{path}: no patch {os.path.basename(stem)}.pd beside it")
    if os.path.getsize(path) != 0:
        errors.append(f"{path}: not empty (the marker holds nothing)")
    if os.path.isfile(stem + ".events"):
        errors.append(f"{path}: the patch has a .events file, which builds it with --host-receive-all already")

# tests/patches/<family>/<patch>.host-sends (rules.mk): an empty marker beside its patch, every row of which is a -hvcc
# row against the patch's hvcc golden (Pd's side has no host send to trace, so a libpd golden cannot judge one).
nsends = 0
hvcc_judged = {}
for row, pre, _ in rows:
    patch = row.rsplit("-", 1)[0]
    ok = row.endswith("-hvcc") and f"golden/hvcc/{patch}.out" in pre[1:]
    hvcc_judged[patch] = hvcc_judged.get(patch, True) and ok
for _, name, path in files:
    if not name.endswith(".host-sends"):
        continue
    stem = path[: -len(".host-sends")]
    nsends += 1
    patch = os.path.basename(stem)
    if not os.path.isfile(stem + ".pd"):
        errors.append(f"{path}: no patch {patch}.pd beside it")
    if os.path.getsize(path) != 0:
        errors.append(f"{path}: not empty (the marker holds nothing)")
    if not hvcc_judged.get(patch, False):
        errors.append(f"{path}: the patch has a row that is not a -hvcc row against its hvcc golden "
                      f"(golden/hvcc/{patch}.out), or no row")

# tests/patches/<family>/<patch>.param-info (rules.mk): an empty marker beside its patch, every row of which is a
# -hvcc row against the patch's hvcc golden with a `param-info` check (the descriptor files only such a row's renders
# write); and every row with a `param-info` check has the marker.
ninfo = 0
info_rows = {}
for row, pre, checks in rows:
    patch = row.rsplit("-", 1)[0]
    ok = hvcc_judged.get(patch, False) and any(c == "param-info" for c, _, _ in checks)
    info_rows[patch] = info_rows.get(patch, True) and ok
marked = {os.path.basename(path[: -len(".param-info")]) for _, name, path in files if name.endswith(".param-info")}
for _, name, path in files:
    if not name.endswith(".param-info"):
        continue
    stem = path[: -len(".param-info")]
    ninfo += 1
    patch = os.path.basename(stem)
    if not os.path.isfile(stem + ".pd"):
        errors.append(f"{path}: no patch {patch}.pd beside it")
    if os.path.getsize(path) != 0:
        errors.append(f"{path}: not empty (the marker holds nothing)")
    if not info_rows.get(patch, False):
        errors.append(f"{path}: the patch has a row that is not a -hvcc row against its hvcc golden "
                      f"(golden/hvcc/{patch}.out) with a param-info check, or no row")
for row, _, checks in rows:
    for check, _, n in checks:
        if check == "param-info" and row.rsplit("-", 1)[0] not in marked:
            errors.append(f"{n}: {row}: a param-info check, but its patch has no .param-info marker")

# tests/patches/<family>/<patch>.ext-path (rules.mk): beside its patch, one line naming a folder of the repository
# (relative to its root), which tools/render.sh passes as --ext-path.
nextpath = 0
for _, name, path in files:
    if not name.endswith(".ext-path"):
        continue
    stem = path[: -len(".ext-path")]
    nextpath += 1
    if not os.path.isfile(stem + ".pd"):
        errors.append(f"{path}: no patch {os.path.basename(stem)}.pd beside it")
    lines = open(path).read().split("\n")
    if lines[-1] == "":
        lines.pop()
    if len(lines) != 1 or not lines[0] or lines[0] != lines[0].strip() or os.path.isabs(lines[0]):
        errors.append(f"{path}: not one line naming a descriptor folder relative to the repository root")
    elif not os.path.isdir(os.path.join(root, lines[0])):
        errors.append(f"{path}: {lines[0]}: no such folder in the repository")

# tests/patches/<family>/<patch>.sr (rules.mk): beside its patch, one line, the sample rate in Hz every render of the
# patch uses (a positive integer).
nsr = 0
for _, name, path in files:
    if not name.endswith(".sr"):
        continue
    stem = path[: -len(".sr")]
    nsr += 1
    if not os.path.isfile(stem + ".pd"):
        errors.append(f"{path}: no patch {os.path.basename(stem)}.pd beside it")
    lines = open(path).read().split("\n")
    if lines[-1] == "":
        lines.pop()
    if len(lines) != 1 or not lines[0].isdigit() or int(lines[0]) <= 0:
        errors.append(f"{path}: not one line holding the sample rate in Hz, a positive integer")

# tests/patches/<family>/<patch>.frames (rules.mk): beside its patch, one line, the number of frames every render of
# the patch takes in place of FRAMES (a positive integer).
nframes = 0
for _, name, path in files:
    if not name.endswith(".frames"):
        continue
    stem = path[: -len(".frames")]
    nframes += 1
    if not os.path.isfile(stem + ".pd"):
        errors.append(f"{path}: no patch {os.path.basename(stem)}.pd beside it")
    lines = open(path).read().split("\n")
    if lines[-1] == "":
        lines.pop()
    if len(lines) != 1 or not lines[0].isdigit() or int(lines[0]) <= 0:
        errors.append(f"{path}: not one line holding the render's length in frames, a positive integer")

# tests/patches/<family>/<patch>.wasm-golden (rules.mk, cases.wasm_golden_patches): an empty marker beside its patch,
# which has a -hvcc row against its hvcc golden (the row whose wasm32 row the marker judges by hvcc's emcc build).
nwasmg = 0
for _, name, path in files:
    if not name.endswith(".wasm-golden"):
        continue
    stem = path[: -len(".wasm-golden")]
    nwasmg += 1
    patch = os.path.basename(stem)
    if not os.path.isfile(stem + ".pd"):
        errors.append(f"{path}: no patch {patch}.pd beside it")
    if os.path.getsize(path) != 0:
        errors.append(f"{path}: not empty (the marker holds nothing)")
    if not any(r == f"{patch}-hvcc" and f"golden/hvcc/{patch}.out" in pre[1:] for r, pre, _ in rows):
        errors.append(f"{path}: the patch has no -hvcc row against its hvcc golden (golden/hvcc/{patch}.out)")

# tests/patches/hostblock/<name>.host-blocks (cases.host_block_rows): one line of host blocks (positive integers, none
# twice), `name` a row family (tests/cases/<name>.mk) or a patch with a libpd or pdlang row; every other file in
# tests/patches/hostblock/ is an error (the family reuses the other families' patches by name).
nhb = 0
hb_dir = os.path.join(patches, cases.HOSTBLOCK)
pd_rows = {row.rsplit("-", 1)[0] for row, _, _ in rows if row.rsplit("-", 1)[-1] in ("libpd", "pdlang")}
markers = cases.host_block_markers(sys.argv[3:])
for name, (path, blocks) in markers.items():
    nhb += 1
    if blocks is None or len(set(blocks)) != len(blocks):
        errors.append(f"{path}: not one line of host blocks, distinct positive integers")
    if name not in family_of and name not in pd_rows:
        errors.append(f"{path}: {name} is neither a row family (tests/cases/{name}.mk) nor a patch with a libpd or "
                      f"pdlang row")
for _, name, path in files:
    if os.path.dirname(path) == hb_dir and not name.endswith(".host-blocks"):
        errors.append(f"{path}: tests/patches/{cases.HOSTBLOCK}/ holds only .host-blocks markers")

# tests/patches/<family>/<patch>.fmath-host (cases.fmath_host_rows): an empty marker beside its patch, which has a
# libpd, pdlang or hvcc row (each of which then runs as `<row>-fmathhost`).
nfmath = 0
for _, name, path in files:
    if not name.endswith(cases.FMATH_MARKER):
        continue
    stem = path[: -len(cases.FMATH_MARKER)]
    nfmath += 1
    patch = os.path.basename(stem)
    if not os.path.isfile(stem + ".pd"):
        errors.append(f"{path}: no patch {patch}.pd beside it")
    if os.path.getsize(path) != 0:
        errors.append(f"{path}: not empty (the marker holds nothing)")
    if not any(r.rsplit("-", 1)[0] == patch for r, _, _ in rows):
        errors.append(f"{path}: the patch has no libpd, pdlang or hvcc row")

# cases/hvscope.mk (harness/hvcc_scope.py --write): its `# supported.md <row>, <section>: <name>` lines map each row
# of mainline hvcc's docs/reference/objects/supported.md (the hvcc checkout at $PDLANG_HVCC_SRC) to a -hvcc row of the
# suite, in supported.md's order; every rule of the family is mapped. A supported.md row added, removed or renamed
# fails here until the generator writes the family again. The table is read as hvcc_scope.py's supported_rows reads it.
nscope = 0
scope_mk = next((mk for fam, mk in family_of.items() if fam == "hvscope"), None)
if scope_mk is not None:
    md = os.path.join(os.environ.get("PDLANG_HVCC_SRC", ""), "docs", "reference", "objects", "supported.md")
    if not os.environ.get("PDLANG_HVCC_SRC") or not os.path.isfile(md):
        errors.append(f"{scope_mk}: its rows are checked against hvcc's supported.md: set PDLANG_HVCC_SRC to the hvcc "
                      f"checkout (no file {md})")
    else:
        want, sec = [], None
        for ln in open(md).read().splitlines():
            if ln.startswith("## "):
                sec = ln[3:].strip()
                continue
            m = re.match(r"\| (.+?) \| (.*)\|\s*$", ln)
            if sec in ("Message Objects", "Signal Objects", "Cyclone", "Other externals", "Supported Abstractions") \
                    and m and m.group(1).strip() not in ("object", "---"):
                want.append((sec, m.group(1).replace("\\|", "|").strip()))
        mapped, mapped_rows = [], set()
        for n, ln in enumerate(open(scope_mk), 1):
            m = re.match(r"# supported\.md (\S+), ([^:]+): (.+)$", ln.rstrip("\n"))
            if not m:
                continue
            mapped.append((m.group(2), m.group(3)))
            mapped_rows.add(m.group(1))
            if m.group(1) not in seen or not m.group(1).endswith("-hvcc"):
                errors.append(f"{scope_mk}:{n}: {m.group(3)}: mapped to {m.group(1)}, which is no -hvcc row of cases/")
        for s, name in [w for w in want if w not in mapped]:
            errors.append(f"{scope_mk}: supported.md row {s}: {name} has no suite row (harness/hvcc_scope.py --write)")
        for s, name in [w for w in mapped if w not in want]:
            errors.append(f"{scope_mk}: {s}: {name} is mapped but is no row of supported.md")
        if not [w for w in want if w not in mapped] and mapped != want:
            errors.append(f"{scope_mk}: the mapped rows are not in supported.md's order (or one is mapped twice)")
        for row, _, _ in cases.read([scope_mk])[0]:
            if row not in mapped_rows:
                errors.append(f"{scope_mk}: {row}: no `# supported.md {row}, <section>: <name>` line maps it")
        nscope = len(want)

# A missing abstraction (tools/absdeps.py problems): a class that a row's patch, or an abstraction it loads,
# instantiates, that resolves to no file of the suite and that is no class pdlang knows (Pd vanilla's, a built-in or
# the patch's .ext-path descriptor, hvcc's libs/ abstractions and front-end classes). A row whose checks expect a
# refusal or a dropped box (`refused`, `warned`) names an unknown class on purpose and is not judged.
import absdeps

nabs = len(absdeps.make_text(sys.argv[3:]).splitlines()) - 1
for p in absdeps.problems(sys.argv[3:]):
    errors.append(f"missing abstraction: {p}")

derived = cases.derived_rows(rows, cases.wasm_golden_patches(sys.argv[3:]))
hb_rows = cases.host_block_rows(rows, sys.argv[3:])
fm_rows = cases.fmath_host_rows(rows, sys.argv[3:])
derived += hb_rows + fm_rows
for row, _, checks in derived:
    for check, _, n in checks:
        if not os.path.isfile(os.path.join(checks_dir, check)):
            errors.append(f"{n}: {row} (derived): no check script tests/checks/{check}")

nhvcc = len({p for _, pre, _ in rows for p in pre[1:] if p.startswith("golden/hvcc/")})
for e in errors:
    print("validate:", e)
nwasm = sum(r.endswith(cases.WASM32) for r, _, _ in derived)
nchecks = sum(len(c) for _, _, c in rows + derived)
print(f"validate: {len(rows) + len(derived)} rows ({nwasm} wasm32 renders and "
      f"{len(derived) - nwasm - len(hb_rows) - len(fm_rows)} thumbv7em links derived from the hvcc-golden rows, "
      f"{len(hb_rows)} host-block rows from {nhb} markers, {len(fm_rows)} -fmath=host rows from {nfmath} markers), "
      f"{nchecks} checks, {len(devs)} deviations, {nprov} vendored patches, "
      f"{nevents} event files, {nmarkers} receive-all markers, {nsends} host-sends markers, {ninfo} param-info "
      f"markers, {nextpath} ext-path "
      f"markers, {nsr} rate markers, "
      f"{nframes} frames markers, {nhvcc} hvcc goldens ({nwasmg} with an emcc golden), {nscope} hvcc supported.md "
      f"rows mapped, {nabs} patches loading abstractions, {len(errors)} errors")
sys.exit(1 if errors else 0)
