#!/usr/bin/env python3
"""validate.py <deviations.tsv> <checks dir> <cases/*.mk ...>: the suite is consistent.

The patches' folder is PATCHES_DIR from the environment, else tests/patches/ (tools/cases.py patches_dir), and the
arguments' relative paths and tests/PROVENANCE's are relative to ROOT_DIR, else the repository root (cases.root_dir):
tests/rules.mk exports both, its location variables (tests/README.md "Running another repository's rows"). The tree
names below are the defaults'.

Fails (exit 1) when
- a line of a row file is not a row, a check or an argument line (tools/cases.py), or a row has no check;
- a target is not <patch>-<mode> with mode libpd, pdlang or hvcc, or appears in two rules;
- a check line names a script that is not in tests/checks/;
- a check below exact (anything but `exact`, `trace`, the negative `trace-differs` and EXACT's others) has no line in
  deviations.tsv, nor has a derived row's check weaker than its row's (cases.weakened_rows: an EXT_LIB_TRACE_EXTRA
  patch's `<row>-extlib` `trace-extra`, an EXT_LIB_WASM32_TOL patch's `<row>-extlib-wasm32` `tol`, an
  EXT_LIB_REFUSED patch's refused row's `refused`) a line naming the derived row;
- an EXT_LIB_WASM32_TOL argument is not one or more `tol` limits, or its patch has no EXT_LIB argument;
- an EXT_LIB_REFUSED argument is not a target of cases.EXT_LIB_REFUSE_TARGETS (`wasm32`, `thumbv7em`; never
  `native`, the `-pdlang` row's own build) followed by a text, its text has a `$`, its patch has no EXT_LIB argument,
  or it refuses wasm32 for a patch with an EXT_LIB_WASM32_TOL argument;
- an EXT_LIB_WASM32_STACK argument is not a multiple of 16 past 65536 (wasm-ld's default stack), its patch has no
  EXT_LIB argument, or the patch's wasm32 build is refused (EXT_LIB_REFUSED);
- a line of deviations.tsv matches no check line (stale), or is malformed;
- a line of tests/PROVENANCE is malformed, or its file is missing or has another sha256;
- a file is directly in tests/patches/, or a folder there is neither a row family's (tests/cases/<family>.mk) nor
  shared/, or a link is not one to ../shared/<its name>;
- a file's name is in two folders of tests/patches/, or a row's patch is not in its family's folder;
- tests/tools/relocate.py's check (relocate.problems(), the placement half of `relocate.py --check`) finds a file of
  no kind it knows (a stray file, a file beside a patch other than its .events, an .events file with no patch of its
  stem), a file outside its folder, or a missing or bad link;
- a tests/patches/<family>/<patch>.events file has no patch beside it, is empty, or has a line not in the form of
  tests/events.h;
- an argument of a row file (tools/cases.py ARGS, `<NAME>.<key> := <value>`) names no patch of the file's rows
  (a FAMILY_ARGS one, HOST_BLOCKS, RECEIVE_ALL, WERROR, COMPILE_ONLY: nor the file's own family, which stands for
  every patch of its rows), or its value is not its form: RECEIVE_ALL, WASM_GOLDEN and COMPILE_ONLY `1` (a
  COMPILE_ONLY patch's rows name no golden and have only `compiles` / `refused` checks), WERROR distinct names of
  docs/CLI.md's "Warnings" table, EXT_PATH
  one folder of the repository by a path relative to its root, FMATH_HOST check names of tests/checks/, HOST_BLOCKS
  distinct positive integers (a patch's: one with a libpd or pdlang row), HOST_ATOMS `float` (a patch with a libpd
  or pdlang row), HOST_PENDING an integer 1..65535 other than 256 (a patch with a .events file), HOST_MAX_ATOMS an
  integer 1..12 other than 4 (a patch with a .events file), HOST_MULT one of 2, 4, 8, 16, 32 and 64, HOST_SEND 1..16
  comma-separated names (a patch with a libpd or pdlang row and no -hvcc row), HOST_GUI `1` (a patch with a libpd
  or pdlang row, no -hvcc row and no host-block row; its rows may be `#off` rows, which count here), HOST_MIDI `1` (a
  patch with a libpd or pdlang row, no -hvcc row, no host-block row and no HOST_GUI argument); a RECEIVE_ALL
  patch has a .events file; a
  WASM_GOLDEN patch has no -hvcc row against its hvcc golden; an ARM_CPU value is a CPU of cases.ARM_CPUS
  (`cortex-m7`) and its patch has a -hvcc row against its hvcc golden; an EXT_LIB value is `1`, its patch has a
  pdlang row and no `bob~` box (cases.ext_lib_rows); an INEXACT value is one or more distinct specs of
  cases.INEXACT_SPECS, each followed by at least one limit `ch<0|1>:<measure>=<number>` (a measure of
  tests/checks/_tol.py), and its patch has for each spec a row in one of the spec's modes (cases.INEXACT_MODES:
  libpd or pdlang, for `fmath=host` hvcc too; cases.inexact_rows); an ORACLE_C value is one or
  more `<setup>=<source.c>` items of distinct setups, each source a file by a path relative to the root, its patch
  has a libpd or pdlang row, no HOST_GUI or HOST_MIDI argument and no host-block row (those goldens are other
  oracles'); an ORACLE_INC value is folders by paths relative to the root; an ORACLE_SHARED value is one or more
  distinct files by paths relative to the root, its patch has an ORACLE_C argument; so is an ORACLE_ONLY value, none
  of its files one of the patch's ORACLE_SHARED sources;
- a tests/patches/<family>/<patch>.gui file (tests/gui_events.h) has no patch beside it, is empty, or has a line not
  in its form;
- a row names golden/libpd-gui/<patch>.out but is not a libpd or pdlang row of its own HOST_GUI patch, or a HOST_GUI
  patch's libpd or pdlang row names another golden; the same for golden/libpd-midi/<patch>.out and a HOST_MIDI patch,
  and for golden/libpd-c/<patch>.out and an ORACLE_C patch;
- a golden a row or a check argument names is not golden/libpd[-sr<N>][-f<N>]/<patch>.out nor an hvcc golden
  golden/hvcc[-sr<N>][-f<N>][-sends][-info]/<patch>.out (tools/cases.py golden_dir: the qualifiers in that
  order, N a positive integer, -sr not SR's 48000 nor -f FRAMES' 48128) of the row's own patch, or a patch's
  goldens, libpd's and hvcc's, do not all carry one set of qualifiers; or a qualified libpd golden is of a patch with a
  HOST_SEND argument, with a host-block row against Pd's buffered render, or (-sr) with an INEXACT argument;
- a SOURCE argument is not <variable>/<file.pd> (cases.source_item: the variable one of cases.SOURCE_VARS, the file a
  path inside its folder), or a file of the patch's name or of the source file's is in tests/patches/. Whether the
  variable is set is no matter: only an abstraction missing from its folder is reported when it is;
- a patch with a -sends or -info golden has a row that is not a -hvcc row against its hvcc golden, or a -info
  patch's row has no `param-info` check; or a row has a `param-info` check and its patch's golden no -info;
- a row names an hvcc golden but is not a -hvcc row, or the golden is not its own patch's;
- a check argument names a golden (cases.arg_goldens) that is not the row's own patch's libpd or hvcc golden, or is
  the row's prerequisite already;
- cases/hvscope.mk's `# supported.md <row>, <section>: <name>` lines are not the rows of mainline hvcc's
  supported.md ($PDLANG_HVCC_SRC) in its order, one names no -hvcc row, or a rule of the family is not mapped;
- a row of cases/vanilla.mk is not its cell of the vanilla inventory crates/pdlang-front/data/vanilla-0.56-5.tsv (`compiles`
  for `lowered`, `refused` with a message the cell starts, ...: the section below), or a cell has no row;
- docs/VANILLA-SCOPE.md's Excluded and Deferred tables name a box that is no created row of the tsv, or one twice,
  or its headings' counts (excluded, deferred, in scope) are not the tsv's; or an excluded box has a row that is not
  `refused`, a deferred box a `compiles` row, or either a `refused 'unknown object class'` row;
- a row's patch, or an abstraction it loads, instantiates a class that resolves to no file of the suite and is no
  class pdlang knows (tests/tools/absdeps.py problems(): a missing abstraction), unless a row of the patch has a
  `refused` or `warned` check.

The rows the suite derives from the hvcc-golden rows (cases.derived_rows: `<patch>-hvcc-wasm32`, the row's checks,
and `<patch>-hvcc-thumbv7em`, the check `link`; an ARM_CPU patch's `<patch>-hvcc-thumbv7em-m7`, `link` and
`decode`) are counted in the summary line, and their check scripts must exist;
a check below exact in a derived row is covered by its row's deviations.tsv line. So are the host-block rows
(cases.host_block_rows, each with its row's checks), the -fmath=host rows (cases.fmath_host_rows, the FMATH_HOST
argument's checks against the row's own render), the C externals library rows (cases.ext_lib_rows; but a check
weaker than its row's, cases.weakened_rows, has a line of its own, the derived row's name in its row field) and the
inexact
builds' rows (cases.inexact_rows, the `tol` check with the INEXACT argument's limits: a tolerance, its thresholds
written in the row file, needs no deviations.tsv line), counted apart.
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
# exact), and `fma` (hvcc mode's fused multiply-add and fast-math bars, which hold exactly; a row with it is a -hvcc row
# against its patch's hvcc golden, as the check compares with hvcc's C), and `compiles` (the compile succeeds: no bar to
# fall short of, as a refusal is one).
EXACT = {"exact", "trace", "trace-differs", "param-info", "fma", "compiles"}
MODES = ("libpd", "pdlang", "hvcc")

dev_tsv, checks_dir = sys.argv[1:3]
# The measures of the `tol` check, which an INEXACT argument's limits name (tests/checks/_tol.py).
sys.path.insert(0, checks_dir)
import _tol  # noqa: E402

TOL_MEASURES = _tol.MEASURES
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
        if g.startswith("golden/hvcc") and (not row.endswith("-hvcc") or cases.hvcc_golden(g, row[:-5]) is None):
            errors.append(f"{row}: an hvcc golden is golden/hvcc<qualifiers>/<patch>.out of a -hvcc row's own patch, "
                          f"not {g}")
    patch = row.rsplit("-", 1)[0]
    for g in cases.arg_goldens(checks):
        if (cases.libpd_golden(g, patch) is None and cases.hvcc_golden(g, patch) is None) or g in pre[1:]:
            errors.append(f"{row}: a check's golden is the other oracle's golden of the row's own patch "
                          f"(golden/libpd<qualifiers>/ or golden/hvcc<qualifiers>/{patch}.out, not the row's prerequisite), "
                          f"not {g}")
    if not checks:
        errors.append(f"{row}: no check")
    for check, args, n in checks:
        if check == "fma" and not (row.endswith("-hvcc") and any(cases.hvcc_golden(g, row[:-5]) is not None
                                                                 for g in pre[1:])):
            errors.append(f"{n}: {row}: an fma check is on a -hvcc row against its patch's hvcc golden only")
        if check.startswith("_") or not os.path.isfile(os.path.join(checks_dir, check)):
            errors.append(f"{n}: {row}: no check script tests/checks/{check}")
        if check not in EXACT:
            used.add((row, check))
# A derived row whose check is weaker than its row's needs a line naming the derived row itself.
used |= cases.weakened_rows(rows, sys.argv[3:])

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

# tests/PROVENANCE (beside deviations.tsv): each vendored patch's line names a file of the tree (relative to the root),
# its sha256 and a licence.
prov = os.path.join(os.path.dirname(os.path.abspath(dev_tsv)), "PROVENANCE")
# root: the arguments' relative paths' (ROOT_DIR); repo: this repository's, whose docs and generators the checks read.
root = cases.root_dir()
repo = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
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
patches = cases.patches_dir(sys.argv[3:])
own_patches = os.path.join(repo, "tests", "patches")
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
            # a link to ../shared/<name>, or (another repository's patches folder) a relative link out of the
            # patches folder to a file of the same name: a patch its repository keeps where its other tools read it
            target = os.readlink(path)
            outside = (not os.path.isabs(target) and os.path.basename(target) == name and os.path.isfile(path)
                       and not os.path.realpath(path).startswith(os.path.realpath(patches) + os.sep))
            if folder != SHARED and outside:
                located.setdefault(name, []).append(folder)
                files.append((folder, name, path))
            elif folder == SHARED or target != f"../{SHARED}/{name}" or not os.path.isfile(path):
                errors.append(f"{path}: a link, but not one to an abstraction ../{SHARED}/{name} nor a relative link "
                              f"to a file {name} outside the patches folder")
            continue
        located.setdefault(name, []).append(folder)
        files.append((folder, name, path))
for name, folders in sorted(located.items()):
    if len(folders) > 1:
        errors.append(f"{name}: in {len(folders)} folders, "
                      + ", ".join(f"tests/patches/{f}/" for f in folders) + " (a name is unique in the suite)")
# A SOURCE argument's patch is outside the repository: neither it nor a file of its name is here, only its .events or
# .gui file, in the folder of its row file's family.
source_args = cases.arguments(sys.argv[3:])[0]["SOURCE"]
sources = cases.sources(sys.argv[3:])
source_side = {os.path.join(patches, cases.family_of(where), p) for p, (_, where) in source_args.items()}
for patch, (value, where) in sorted(source_args.items()):
    item = cases.source_item(value)
    if item is None:
        errors.append(f"{where}: {sources[patch][1]}")
    for name in sorted({patch + ".pd"} | ({os.path.basename(item[1])} if item else set())):
        for f in located.get(name, []):
            errors.append(f"{where}: SOURCE.{patch}: tests/patches/{f}/{name}: a copy in the tree of a patch read "
                          f"outside the repository")
for fam, mk in sorted(family_of.items()):
    done = set(source_args)
    for row, _, _ in cases.read([mk])[0]:
        patch = row.rsplit("-", 1)[0]
        folders = located.get(patch + ".pd", [])
        if fam in folders or patch in done:
            continue
        done.add(patch)
        where = ", ".join(f"tests/patches/{f}/" for f in folders) or "no folder"
        errors.append(f"{row}: its patch {patch}.pd is in {where}, not in its family's folder tests/patches/{fam}/ ({mk})")
# tools/relocate.py's placement check reads the whole tree beside this script (every family, not only the row files
# given), as `relocate.py --check` does: so only a run of this tree's patches makes it.
if os.path.isdir(patches) and os.path.realpath(patches) == os.path.realpath(own_patches):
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
    if path[: -len(".events")] not in source_side and not os.path.isfile(path[: -len(".events")] + ".pd"):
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

# tests/patches/<family>/<patch>.gui (tests/gui_events.h): beside its patch, one user action per line, `<frame> gui
# <id> [<atom>...]` (each atom `f:<value>` or `s:<symbol>`, at most EVENT_MAX) or `<frame> click <id>`, the id an
# index path (`12`, `7/3`), `!<id>` or `!#<index>` for an expected refusal, each frame with an optional `+<delay
# ms>`, a multiple of 64, the lines in order of frame.
GUI_ID = re.compile(r"!?[0-9]+(/[0-9]+)*|!#-?[0-9]+")
ngui = 0
for _, name, path in files:
    if not name.endswith(".gui"):
        continue
    ngui += 1
    if path[: -len(".gui")] not in source_side and not os.path.isfile(path[: -len(".gui")] + ".pd"):
        errors.append(f"{path}: no patch {name[: -len('.gui')]}.pd beside it")
    last = 0
    lines = open(path).read().splitlines()
    if not any(ln.strip() for ln in lines):
        errors.append(f"{path}: empty (a patch without user actions has no .gui file)")
    for n, line in enumerate(lines, 1):
        f = line.split()
        if not f:
            continue
        at, _, delay = f[0].partition("+")
        ok = len(f) >= 3 and at.isdigit() and int(at) % 64 == 0 and int(at) >= last
        if ok and delay:
            ok = re.fullmatch(r"[0-9]+(\.[0-9]*)?|\.[0-9]+", delay) is not None
        ok = ok and GUI_ID.fullmatch(f[2]) is not None and len(f[2].lstrip("!")) < 64
        if ok and f[1] == "click":
            ok = len(f) == 3
        elif ok and f[1] == "gui":
            ok = len(f) <= 3 + EVENT_MAX and all(is_atom(a) and a != "b" for a in f[3:])
        else:
            ok = False
        if not ok:
            errors.append(f"{path}:{n}: not '<frame>[+<delay ms>] gui <id> [<f:value | s:symbol>...]' or "
                          f"'<frame>[+<delay ms>] click <id>' (an id `12` or `7/3`, `!<id>` or `!#<index>` expected "
                          f"refused, at most {EVENT_MAX} atoms), the frame a multiple of 64 and not before the line "
                          f"above: {line.rstrip()!r}")
            continue
        last = int(at)

# The arguments of the row files (tools/cases.py ARGS): each names a patch of its file's rows (HOST_BLOCKS: or the
# file's own family) and holds a value of its form.
args = cases.arguments(sys.argv[3:])[0]
row_file = {}
for row, _, checks in rows:
    if checks:
        row_file.setdefault(row.rsplit("-", 1)[0], checks[0][2].rsplit(":", 1)[0])
stem_of = {name[: -len(".pd")]: path[: -len(".pd")] for _, name, path in files if name.endswith(".pd")}
stem_of.update((os.path.basename(s), s) for s in source_side)
pd_rows = {row.rsplit("-", 1)[0] for row, _, _ in rows if row.rsplit("-", 1)[-1] in ("libpd", "pdlang")}
row_modes = {}
for row, _, _ in rows:
    row_modes.setdefault(row.rsplit("-", 1)[0], set()).add(row.rsplit("-", 1)[-1])
narg = {n: len(args[n]) for n in cases.ARGS}
# The rows written but not enabled (`#off<targets>: ...`, tools/relocate.py OFF_ROW), {patch: {(mode, row file)}}:
# a HOST_GUI argument may name a patch whose rows are all off (its rows wait for the step that makes them pass).
OFF_ROW = re.compile(r"^#off([^#\s:][^:]*):")
off_rows = {}
for mk in sys.argv[3:]:
    for line in open(mk):
        m = OFF_ROW.match(line)
        for t in m.group(1).split() if m else []:
            off_rows.setdefault(t.rsplit("-", 1)[0], set()).add((t.rsplit("-", 1)[-1], mk))
hb_patches = {r[: r.rindex(cases.HB)].rsplit("-", 1)[0] for r, _, _ in cases.host_block_rows(rows, sys.argv[3:])}
# The warning names a WERROR argument takes: the first column of docs/CLI.md's "Warnings" table.
cli = open(os.path.join(repo, "docs", "CLI.md")).read()
wsec = re.search(r"^### Warnings$(.*?)(?=^#)", cli, re.M | re.S)
warnings = set(re.findall(r"^\| `([a-z-]+)` \|", wsec.group(1) if wsec else "", re.M))
if not warnings:
    errors.append("docs/CLI.md: no \"### Warnings\" table (the WERROR argument's names)")
# The checks of a COMPILE_ONLY patch's rows: those that judge the compile alone.
COMPILE_CHECKS = {"compiles", "refused"}
for name in cases.ARGS:
    for key, (value, where) in sorted(args[name].items()):
        path = where.rsplit(":", 1)[0]
        fam = os.path.splitext(os.path.basename(path))[0]
        if name == "HOST_GUI":
            modes = {m for m, f in off_rows.get(key, ()) if f == path}
            modes |= {r.rsplit("-", 1)[-1] for r, _, _ in rows if r.rsplit("-", 1)[0] == key}
            if row_file.get(key) not in (None, path) or not modes:
                errors.append(f"{where}: {name}.{key}: names no patch of this file's rows (nor of its #off rows)")
                continue
            if value != "1":
                errors.append(f"{where}: {name}.{key} := {value}: the value is 1")
            if not modes & {"libpd", "pdlang"}:
                errors.append(f"{where}: {name}.{key}: the patch has no libpd or pdlang row")
            if "hvcc" in modes:
                errors.append(f"{where}: {name}.{key}: the patch has a -hvcc row (hvcc mode refuses -fhost-gui)")
            if key in hb_patches:
                errors.append(f"{where}: {name}.{key}: the patch has a host-block row (the GUI oracle renders one "
                              f"tick a call)")
            continue
        family_wide = name in cases.FAMILY_ARGS and key == fam
        if row_file.get(key) != path and not family_wide:
            errors.append(f"{where}: {name}.{key}: names no patch of this file's rows"
                          + (f" nor its family {fam}" if name in cases.FAMILY_ARGS else ""))
            continue
        # the patches the argument applies to: the patch, or every patch of the file's rows for a family's
        targets = sorted(p for p, f in row_file.items() if f == path) if family_wide else [key]
        if name in ("RECEIVE_ALL", "WASM_GOLDEN", "COMPILE_ONLY") and value != "1":
            errors.append(f"{where}: {name}.{key} := {value}: the value is 1")
        for p in targets if name == "RECEIVE_ALL" else []:
            if os.path.isfile(stem_of.get(p, "") + ".events"):
                errors.append(f"{where}: {name}.{key}: the patch {p} has a .events file, which builds it with "
                              f"--host-receive-all already")
        if name == "WERROR":
            words = value.split()
            if not words or len(set(words)) != len(words):
                errors.append(f"{where}: {name}.{key} := {value}: not distinct warning names")
            for w in words:
                if w not in warnings:
                    errors.append(f"{where}: {name}.{key}: {w}: no warning of docs/CLI.md \"Warnings\"")
        if name == "COMPILE_ONLY":
            for r, pre, checks in rows:
                if r.rsplit("-", 1)[0] in targets and (pre[1:] or any(c not in COMPILE_CHECKS for c, _, _ in checks)):
                    errors.append(f"{where}: {name}.{key}: {r} has a golden or a check other than "
                                  f"{' / '.join(sorted(COMPILE_CHECKS))} (nothing renders)")
        if name == "WASM_GOLDEN" and not any(r == f"{key}-hvcc" and any(cases.hvcc_golden(g, key) is not None
                                                                         for g in pre[1:]) for r, pre, _ in rows):
            errors.append(f"{where}: {name}.{key}: the patch has no -hvcc row against its hvcc golden")
        if name == "ARM_CPU":
            if value not in cases.ARM_CPUS:
                errors.append(f"{where}: {name}.{key} := {value}: not a CPU the suite links for "
                              f"({', '.join(sorted(cases.ARM_CPUS))})")
            if not any(r == f"{key}-hvcc" and any(cases.hvcc_golden(g, key) is not None for g in pre[1:])
                       for r, pre, _ in rows):
                errors.append(f"{where}: {name}.{key}: the patch has no -hvcc row against its hvcc golden (only "
                              f"such a row derives thumbv7em rows)")
        if name == "EXT_LIB":
            if value != "1":
                errors.append(f"{where}: {name}.{key} := {value}: the value is 1")
            if not any(r == f"{key}-pdlang" for r, _, _ in rows):
                errors.append(f"{where}: {name}.{key}: the patch has no pdlang row (only such a row derives the C "
                              f"externals library rows)")
            pd = (sources[key][0] or "") if key in sources else stem_of.get(key, "") + ".pd"
            if os.path.isfile(pd) and re.search(r"(^|[ ;])bob~[ ;\n]", open(pd).read()):
                errors.append(f"{where}: {name}.{key}: the patch has a bob~, which libpd.a builds with -O3 -ffast-math "
                              f"and the library at -O2: its `-extlib` row cannot be exact against the row's render")
        if name == "INEXACT":
            specs = cases.inexact_specs(sys.argv[3:])[key][1]
            if specs is None:
                errors.append(f"{where}: {name}.{key} := {value}: not one or more distinct specs "
                              f"({', '.join(cases.INEXACT_SPECS)}), each followed by its limits "
                              f"ch<0|1>:<measure>=<value>")
            for w in value.split():
                m = cases.TOL_LIMIT.match(w)
                if m and (m.group(2) not in TOL_MEASURES or not is_number(m.group(3))):
                    errors.append(f"{where}: {name}.{key}: {w}: not ch<0|1>:<measure>=<number>, the measure one of "
                                  f"{', '.join(TOL_MEASURES)}")
            for spec, _ in specs or []:
                modes = cases.INEXACT_MODES[spec]
                if not row_modes[key] & set(modes):
                    errors.append(f"{where}: {name}.{key}: {spec}: the patch has no {' or '.join(modes)} row (only "
                                  f"such a row derives the spec's row)")
        if name == "EXT_LIB_WASM32_TOL":
            limits = value.split()
            bad = [w for w in limits if not (cases.TOL_LIMIT.match(w) and cases.TOL_LIMIT.match(w).group(2)
                                             in TOL_MEASURES and is_number(cases.TOL_LIMIT.match(w).group(3)))]
            if not limits or bad:
                errors.append(f"{where}: {name}.{key} := {value}: not one or more limits ch<0|1>:<measure>=<number>, "
                              f"the measure one of {', '.join(TOL_MEASURES)}")
            if key not in cases.arguments(sys.argv[3:])[0]["EXT_LIB"]:
                errors.append(f"{where}: {name}.{key}: the patch has no EXT_LIB argument (only its -extlib-wasm32 "
                              f"row takes the limits)")
        if name == "EXT_LIB_REFUSED":
            _, target, text = cases.ext_lib_refusals(sys.argv[3:])[key]
            first = value.split()[0] if value.split() else ""
            if first == "native":
                errors.append(f"{where}: {name}.{key} := {value}: the native build is the patch's -pdlang row's, "
                              f"which renders: not a target its class can be refused on")
            elif first not in cases.EXT_LIB_REFUSE_TARGETS:
                errors.append(f"{where}: {name}.{key} := {value}: not a target "
                              f"({', '.join(cases.EXT_LIB_REFUSE_TARGETS)}) followed by the refusal's text")
            elif text is None:
                errors.append(f"{where}: {name}.{key} := {value}: no refusal text after the target")
            if "$" in value:
                errors.append(f"{where}: {name}.{key}: a `$` in the text (make expands it when it reads the row file)")
            if key not in cases.arguments(sys.argv[3:])[0]["EXT_LIB"]:
                errors.append(f"{where}: {name}.{key}: the patch has no EXT_LIB argument (only its derived rows take "
                              f"the refusal)")
            if target == "wasm32" and key in args["EXT_LIB_WASM32_TOL"]:
                errors.append(f"{where}: {name}.{key}: the patch has an EXT_LIB_WASM32_TOL argument too, for the "
                              f"-extlib-wasm32 row this refuses")
        if name == "EXT_LIB_WASM32_STACK":
            if not (value.isdigit() and int(value) > 65536 and int(value) % 16 == 0):
                errors.append(f"{where}: {name}.{key} := {value}: not a stack in bytes, a multiple of 16 past "
                              f"wasm-ld's default 65536")
            if key not in cases.arguments(sys.argv[3:])[0]["EXT_LIB"]:
                errors.append(f"{where}: {name}.{key}: the patch has no EXT_LIB argument (only its -extlib-wasm32 "
                              f"row is linked with the stack)")
            ref = cases.ext_lib_refusals(sys.argv[3:]).get(key)
            if ref and ref[1] == "wasm32":
                errors.append(f"{where}: {name}.{key}: the patch's -extlib-wasm32 row is refused (EXT_LIB_REFUSED): "
                              f"nothing is linked")
        if name == "EXT_PATH" and (len(value.split()) != 1 or os.path.isabs(value)):
            errors.append(f"{where}: {name}.{key} := {value}: not one descriptor folder relative to the repository "
                          f"root")
        elif name == "EXT_PATH" and not os.path.isdir(os.path.join(root, value)):
            errors.append(f"{where}: {name}.{key}: {value}: no such folder in the repository")
        if name == "ORACLE_C":
            items = cases.oracle_items(value)
            if items is None or len({s for s, _ in items}) != len(items):
                errors.append(f"{where}: {name}.{key} := {value}: not <setup>=<source.c> items of distinct setups")
            for _, src in items or []:
                if os.path.isabs(src) or not os.path.isfile(os.path.join(root, src)):
                    errors.append(f"{where}: {name}.{key}: {src}: no such file by a path relative to the root {root}")
            if key not in pd_rows:
                errors.append(f"{where}: {name}.{key}: the patch has no libpd or pdlang row")
            for other in ("HOST_GUI", "HOST_MIDI"):
                if key in args[other]:
                    errors.append(f"{where}: {name}.{key}: the patch has a {other} argument too (each names the one "
                                  f"oracle its rows are judged against)")
            if key in hb_patches:
                errors.append(f"{where}: {name}.{key}: the patch has a host-block row (its golden has no linked C)")
        if name in ("ORACLE_SHARED", "ORACLE_ONLY"):
            srcs = value.split()
            if not srcs or len(set(srcs)) != len(srcs):
                errors.append(f"{where}: {name}.{key} := {value}: not one or more distinct "
                              f"{'shared' if name == 'ORACLE_SHARED' else 'oracle'} sources")
            for src in srcs:
                if os.path.isabs(src) or not os.path.isfile(os.path.join(root, src)):
                    errors.append(f"{where}: {name}.{key}: {src}: no such file by a path relative to the root {root}")
            if key not in args["ORACLE_C"]:
                why = ("shared sources are linked beside its classes' C" if name == "ORACLE_SHARED" else
                       "its sources are linked into the linked-C oracle")
                errors.append(f"{where}: {name}.{key}: the patch has no ORACLE_C argument ({why})")
            if name == "ORACLE_ONLY":
                for src in sorted(set(srcs) & set(args["ORACLE_SHARED"].get(key, ("",))[0].split())):
                    errors.append(f"{where}: {name}.{key}: {src}: an ORACLE_SHARED source too (an oracle source is "
                                  f"never linked into pdlang's builds)")
        if name == "ORACLE_INC":
            for d in value.split() or [""]:
                if not d or os.path.isabs(d) or not os.path.isdir(os.path.join(root, d)):
                    errors.append(f"{where}: {name}.{key}: {d or '(none)'}: no such folder by a path relative to the "
                                  f"root {root}")
        if name == "FMATH_HOST":
            for c in value.split() or [""]:
                if not c or c.startswith("_") or not os.path.isfile(os.path.join(checks_dir, c)):
                    errors.append(f"{where}: {name}.{key}: {c or '(none)'}: no check script tests/checks/{c}")
        if name == "HOST_BLOCKS":
            blocks = cases.host_blocks(sys.argv[3:])[key][1]
            if blocks is None or len(set(blocks)) != len(blocks):
                errors.append(f"{where}: {name}.{key} := {value}: not host blocks, distinct positive integers")
            if key != fam and key not in pd_rows:
                errors.append(f"{where}: {name}.{key}: the patch has no libpd or pdlang row")
        if name == "HOST_ATOMS":
            if value != "float":
                errors.append(f"{where}: {name}.{key} := {value}: the value is float (all is the default)")
            if key not in pd_rows:
                errors.append(f"{where}: {name}.{key}: the patch has no libpd or pdlang row (hvcc mode builds the "
                              f"same at either value)")
        if name == "HOST_PENDING":
            if not (value.isdigit() and 1 <= int(value) <= 65535) or int(value) == 256:
                errors.append(f"{where}: {name}.{key} := {value}: not an integer 1..65535 other than the default "
                              f"256")
            if not os.path.isfile(stem_of.get(key, "") + ".events"):
                errors.append(f"{where}: {name}.{key}: the patch has no .events file (no host message to bound)")
        if name == "HOST_MULT":
            if value not in ("2", "4", "8", "16", "32", "64"):
                errors.append(f"{where}: {name}.{key} := {value}: not 2, 4, 8, 16, 32 or 64 (1, no promise, is the "
                              f"default)")
        if name == "HOST_MAX_ATOMS":
            if not (value.isdigit() and 1 <= int(value) <= 12) or int(value) == 4:
                errors.append(f"{where}: {name}.{key} := {value}: not an integer 1..12 other than the default 4")
            if not os.path.isfile(stem_of.get(key, "") + ".events"):
                errors.append(f"{where}: {name}.{key}: the patch has no .events file (no host message to bound)")
        if name == "HOST_SEND":
            if not value or any(not s or len(s) > 127 for s in value.split(",")) or len(value.split(",")) > 16:
                errors.append(f"{where}: {name}.{key} := {value}: not 1..16 send names of 1..127 characters, "
                              f"comma-separated")
            if key not in pd_rows:
                errors.append(f"{where}: {name}.{key}: the patch has no libpd or pdlang row")
            if any(r.rsplit("-", 1)[0] == key and r.rsplit("-", 1)[-1] == "hvcc" for r, _, _ in rows):
                errors.append(f"{where}: {name}.{key}: the patch has a -hvcc row (hvcc's oracle has no --host-send; "
                              f"hvcc mode's hook is pinned by a unit test)")
        if name == "HOST_MIDI":
            if value != "1":
                errors.append(f"{where}: {name}.{key} := {value}: the value is 1")
            if key not in pd_rows:
                errors.append(f"{where}: {name}.{key}: the patch has no libpd or pdlang row")
            if any(r.rsplit("-", 1)[0] == key and r.rsplit("-", 1)[-1] == "hvcc" for r, _, _ in rows):
                errors.append(f"{where}: {name}.{key}: the patch has a -hvcc row (hvcc mode's MIDI sends are judged "
                              f"against hvcc's own C: an hvcc golden with -sends)")
            if key in hb_patches:
                errors.append(f"{where}: {name}.{key}: the patch has a host-block row (its golden has no MIDI hooks)")
            if key in args["HOST_GUI"]:
                errors.append(f"{where}: {name}.{key}: the patch has a HOST_GUI argument too (each names the one "
                              f"oracle its rows are judged against)")

# Golden qualifiers (tools/cases.py golden_dir): a golden a row or a check names is a libpd one, with -sr<N> and -f<N>
# at most, or an hvcc one with its qualifiers in order (validated above as the row's own patch's), or a derived row's; N
# a positive integer other than the default. A patch's goldens, libpd's and hvcc's, carry one set of qualifiers. A
# libpd golden that another oracle renders (HOST_SEND, a host block's) takes none. A -sends / -info patch's rows are all -hvcc rows against its hvcc golden (Pd's side has no host send to trace
# nor descriptor, so a libpd golden cannot judge one); a -info patch's rows each have a `param-info` check (the
# descriptor files only such a row's renders write), and a `param-info` check is on a -info patch's row only.
quals = {}
hb_goldens = {p for _, pre, _ in cases.host_block_rows(rows, sys.argv[3:]) for p in pre[1:]}
gui_patches = set(args["HOST_GUI"])
midi_patches = set(args["HOST_MIDI"])
c_patches = set(args["ORACLE_C"])
for row, pre, checks in rows:
    patch, mode = row.rsplit("-", 1)
    if patch in c_patches and mode in ("libpd", "pdlang") and pre[1:] != [f"golden/libpd-c/{patch}.out"]:
        errors.append(f"{row}: an ORACLE_C patch's row is judged against golden/libpd-c/{patch}.out, the linked-C "
                      f"oracle's render, not {' '.join(pre[1:]) or 'no golden'}")
    if patch in gui_patches and mode in ("libpd", "pdlang") and pre[1:] != [f"golden/libpd-gui/{patch}.out"]:
        errors.append(f"{row}: a HOST_GUI patch's row is judged against golden/libpd-gui/{patch}.out, the GUI oracle's "
                      f"render, not {' '.join(pre[1:]) or 'no golden'}")
    if patch in midi_patches and mode in ("libpd", "pdlang") and pre[1:] != [f"golden/libpd-midi/{patch}.out"]:
        errors.append(f"{row}: a HOST_MIDI patch's row is judged against golden/libpd-midi/{patch}.out, the MIDI "
                      f"oracle's render, not {' '.join(pre[1:]) or 'no golden'}")
    for g in pre[1:] + cases.arg_goldens(checks):
        m = cases.GUI_GOLDEN.match(g)
        if m:
            if m.group(1) != patch or patch not in gui_patches or mode not in ("libpd", "pdlang"):
                errors.append(f"{row}: {g}: a GUI oracle golden is that of a libpd or pdlang row of its own HOST_GUI "
                              f"patch")
            continue
        m = cases.MIDI_GOLDEN.match(g)
        if m:
            if m.group(1) != patch or patch not in midi_patches or mode not in ("libpd", "pdlang"):
                errors.append(f"{row}: {g}: a MIDI oracle golden is that of a libpd or pdlang row of its own HOST_MIDI "
                              f"patch")
            continue
        m = cases.C_GOLDEN.match(g)
        if m:
            if m.group(1) != patch or patch not in c_patches or mode not in ("libpd", "pdlang"):
                errors.append(f"{row}: {g}: a linked-C oracle golden is that of a libpd or pdlang row of its own "
                              f"ORACLE_C patch")
            continue
        d = cases.golden_dir(g)
        if d is None and not g.startswith("golden/libpd/"):
            errors.append(f"{row}: {g}: not golden/libpd[-sr<N>][-f<N>]/<patch>.out nor "
                          f"golden/hvcc[-sr<N>][-f<N>][-sends][-info]/<patch>.out (the qualifiers in that order)")
            continue
        q = d[1] if d else ""
        if d and d[0] == "libpd" and q:
            if d[6] != patch:
                errors.append(f"{row}: {g}: a qualified libpd golden is that of the row's own patch")
            if patch in args["HOST_SEND"]:
                errors.append(f"{row}: {g}: a HOST_SEND patch's golden is golden/libpd/{patch}.out, the host-send "
                              f"oracle's render, which takes no qualifier")
            if any(h.startswith("golden/libpd-hb") and h.endswith(f"/{patch}.out") for h in hb_goldens):
                errors.append(f"{row}: {g}: the patch has a host-block row against Pd's buffered render, which takes no "
                              f"qualifier")
            if d[2] is not None and patch in args["INEXACT"]:
                errors.append(f"{row}: {g}: an INEXACT patch's golden has no -sr<N> (the `tol` check measures at SR)")
        if d and (d[2] is not None and (d[2] <= 0 or d[2] == cases.SR)):
            errors.append(f"{row}: {g}: -sr{d[2]}: a positive rate other than SR ({cases.SR})")
        if d and (d[3] is not None and (d[3] <= 0 or d[3] == cases.FRAMES)):
            errors.append(f"{row}: {g}: -f{d[3]}: a positive length other than FRAMES ({cases.FRAMES})")
        quals.setdefault(patch, {}).setdefault(q, g)
for patch, qs in sorted(quals.items()):
    if len(qs) > 1:
        errors.append(f"{patch}: its goldens carry different qualifiers (one set per patch): "
                      + ", ".join(sorted(qs.values())))
hvcc_judged = {}
for row, pre, _ in rows:
    patch = row.rsplit("-", 1)[0]
    ok = row.endswith("-hvcc") and any(cases.hvcc_golden(g, patch) is not None for g in pre[1:])
    hvcc_judged[patch] = hvcc_judged.get(patch, True) and ok
info_patches = set()
nqual = {"sr": 0, "f": 0, "sends": 0, "info": 0}
for patch, qs in sorted(quals.items()):
    d = cases.golden_dir(next(iter(qs.values())))
    if d is None or not d[1]:
        continue
    nqual["sr"] += d[2] is not None
    nqual["f"] += d[3] is not None
    nqual["sends"] += d[4]
    nqual["info"] += d[5]
    if d[5]:
        info_patches.add(patch)
    if (d[4] or d[5]) and not hvcc_judged.get(patch, False):
        errors.append(f"{patch}: a -sends / -info golden, but the patch has a row that is not a -hvcc row against "
                      f"its hvcc golden")
for row, _, checks in rows:
    patch = row.rsplit("-", 1)[0]
    has = any(c == "param-info" for c, _, _ in checks)
    if has and patch not in info_patches:
        errors.append(f"{checks[0][2]}: {row}: a param-info check, but its patch's golden has no -info qualifier")
    if not has and patch in info_patches:
        errors.append(f"{row}: its patch's golden has the -info qualifier, but the row has no param-info check")

# cases/hvscope.mk (tests/tools/hvcc_scope.py --write): its `# supported.md <row>, <section>: <name>` lines map each row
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
            errors.append(f"{scope_mk}: supported.md row {s}: {name} has no suite row (tests/tools/hvcc_scope.py --write)")
        for s, name in [w for w in mapped if w not in want]:
            errors.append(f"{scope_mk}: {s}: {name} is mapped but is no row of supported.md")
        if not [w for w in want if w not in mapped] and mapped != want:
            errors.append(f"{scope_mk}: the mapped rows are not in supported.md's order (or one is mapped twice)")
        for row, _, _ in cases.read([scope_mk])[0]:
            if row not in mapped_rows:
                errors.append(f"{scope_mk}: {row}: no `# supported.md {row}, <section>: <name>` line maps it")
        nscope = len(want)

# cases/vanilla.mk (tests/tools/forms/vanilla.py --rows): each row is its cell of the vanilla inventory
# crates/pdlang-front/data/vanilla-0.56-5.tsv, and each cell has its rows. A box's probe is `<mode> mode`, its args
# probe `args <mode> mode` (vanilla.suite_patch names the patches): `lowered` is a `compiles` row; `unknown` a
# `refused 'unknown object class'` row; `refused: <text>` a `refused` row whose message classify() turns into the
# cell (cut at the driver's line wrap and at 200 characters: the cell is a start of vanilla.cell_text(message)), and
# for an args cell also a `_q` row, `refused` with any message; an args cell lowered on the run-time queue
# route only an args row `refused` with any message and a `_q` row `compiles`. Every row has one check.
nvan = 0
vscope = "no vanilla scope (no cases/vanilla.mk)"
van_mk = family_of.get("vanilla")
if van_mk is not None:
    sys.path.insert(0, os.path.join(repo, "tests", "tools", "forms"))
    import vanilla

    want = {}  # row -> (check, how its message is judged: None any, ("=", text) that text, ("cell", cell) a start)
    for r in vanilla.read_tsv():
        probes = [("box", {m: r[f"{m} mode"] for m in vanilla.MODES})]
        if r["pd"] == "created":
            probes.append(("args", {m: r[f"args {m} mode"] for m in vanilla.MODES}))
        for probe, cells in probes:
            patch, qpatch = vanilla.suite_patch(r["name"], probe), vanilla.suite_patch(r["name"], "q")
            for m, cell in cells.items():
                at = (vanilla.TSV.name, r["name"], f"{'args ' if probe == 'args' else ''}{m} mode", cell)
                if cell == "lowered":
                    want[f"{patch}-{m}"] = ("compiles", None, at)
                elif cell == "unknown":
                    want[f"{patch}-{m}"] = ("refused", ("=", vanilla.UNKNOWN_TEXT), at)
                elif probe == "args" and cell == vanilla.QUEUE_LOWERED:
                    want[f"{patch}-{m}"] = ("refused", None, at)
                    want[f"{qpatch}-{m}"] = ("compiles", None, at)
                elif cell.startswith("refused: "):
                    want[f"{patch}-{m}"] = ("refused", ("cell", cell), at)
                    if probe == "args":
                        want[f"{qpatch}-{m}"] = ("refused", None, at)
                else:
                    errors.append(f"{vanilla.TSV.name}: {r['name']}: {at[2]} {cell!r}: no row form (a crash or a "
                                  f"timeout); measure the inventory again")
    got = {row: checks for row, _, checks in cases.read([van_mk])[0]}
    nvan = len(got)
    for row in sorted(got.keys() - want.keys()):
        errors.append(f"{got[row][0][2] if got[row] else van_mk}: {row}: a row of no cell of {vanilla.TSV.name} "
                      f"(tests/tools/forms/vanilla.py --rows writes the rows)")
    for row in sorted(want.keys() - got.keys()):
        errors.append(f"{van_mk}: {row}: no row for {want[row][2][0]} {want[row][2][1]!r} {want[row][2][2]} "
                      f"{want[row][2][3]!r} (tests/tools/forms/vanilla.py --rows writes the rows)")
    for row in sorted(want.keys() & got.keys()):
        check, how, at = want[row]
        checks = got[row]
        text = checks[0][1][0].replace("$$", "$") if checks and checks[0][1] else None
        ok = len(checks) == 1 and checks[0][0] == check
        if ok and how is not None:
            ok = text == how[1] if how[0] == "=" else text is not None and vanilla.cell_text(text).startswith(how[1])
        if not ok:
            have = " ".join([checks[0][0]] + ([repr(text)] if text is not None else [])) if checks else "no check"
            errors.append(f"{checks[0][2] if checks else van_mk}: {row}: `{have}` (of {len(checks)} checks) is not "
                          f"its cell of {at[0]}, {at[1]!r} {at[2]}: {at[3]!r} (tests/tools/forms/vanilla.py --rows)")

    # docs/VANILLA-SCOPE.md (the vanilla objects' scope) against the inventory and the rows. Its static part: every name of
    # the page's Excluded and Deferred tables (vanilla.scope_excluded reads them) is a created row of the tsv, listed
    # once, and the counts the page's headings state are the tsv's. Its behaviour part, on the rows: an excluded box's
    # rows (box, args and queue probe, every mode) are all `refused`, and a deferred box has no `compiles` row ("built
    # stays in": a box pdlang lowers moves into scope); neither is refused as an unknown class (Pd creates each of
    # them, so pdlang refuses it with a diagnostic of its own).
    scope_md = vanilla.SCOPE
    page = os.path.relpath(scope_md, repo)
    with open(scope_md) as f:
        excluded, deferred, stated = vanilla.scope_excluded(f.read())
    created = [r["name"] for r in vanilla.read_tsv() if r["pd"] == "created"]
    if not excluded:
        errors.append(f"{page}: no excluded names in its \"## Excluded (N rows)\" table")
    listed = set()
    for n in excluded + deferred:
        if n in listed:
            errors.append(f"{page}: {n!r} is listed twice in its Excluded / Deferred tables")
        listed.add(n)
        if n not in created:
            errors.append(f"{page}: {n!r} is not a created row of {vanilla.TSV.name}")
    in_scope = [n for n in created if n not in listed]
    counts = {"excluded": len(set(excluded) & set(created)), "in scope": len(in_scope)}
    if deferred or stated["deferred"] is not None:
        counts["deferred"] = len(set(deferred) & set(created))
    for key, n in counts.items():
        if stated[key] != n:
            errors.append(f"{page}: states {key} {stated[key]} rows, {vanilla.TSV.name} has {n}")

    def probe_rows(name, mode):
        """{probe: the row's checks} of a box's rows in one mode (a probe with no row left out)."""
        out = {}
        for probe in ("box", "args", "q"):
            row = f"{vanilla.suite_patch(name, probe)}-{mode}"
            if row in got:
                out[probe] = (row, got[row])
        return out

    def is_unknown(checks):
        return any(c == "refused" and a and a[0].replace("$$", "$") == vanilla.UNKNOWN_TEXT for c, a, _ in checks)

    nlow = {m: 0 for m in vanilla.MODES}
    for n in created:
        table = "excluded" if n in excluded else "deferred" if n in deferred else None
        for m in vanilla.MODES:
            prows = probe_rows(n, m)
            compiles = [row for row, checks in prows.values() if any(c == "compiles" for c, _, _ in checks)]
            if table is None:
                nlow[m] += bool(compiles)
                continue
            for row in compiles:
                errors.append(f"{van_mk}: {row}: a `compiles` row of {table} box {n!r} ({page}): built stays in, "
                              f"move it into scope")
            for row, checks in prows.values():
                if is_unknown(checks):
                    errors.append(f"{van_mk}: {row}: {table} box {n!r} ({page}) is refused as an unknown class; it "
                                  f"is refused with a diagnostic of its own")
                elif table == "excluded" and row not in compiles and any(c != "refused" for c, _, _ in checks):
                    errors.append(f"{van_mk}: {row}: excluded box {n!r} ({page}) has a row that is not `refused`")
            if table == "excluded":
                for probe in ("box", "args"):
                    if probe not in prows:
                        errors.append(f"{van_mk}: excluded box {n!r} ({page}) has no {probe} probe row in {m} mode")
    vscope = (f"{len(in_scope)} in scope (with a `compiles` row: "
              + ", ".join(f"{m} {nlow[m]}" for m in vanilla.MODES)
              + f"), {counts['excluded']} excluded and {counts.get('deferred', 0)} deferred held to {page}")

# A missing abstraction (tools/absdeps.py problems): a class that a row's patch, or an abstraction it loads,
# instantiates, that resolves to no file of the suite and that is no class pdlang knows (Pd vanilla's, a built-in or
# the patch's EXT_PATH descriptors, hvcc's libs/ abstractions and front-end classes). A row whose checks expect a
# refusal or a dropped box (`refused`, `warned`) names an unknown class on purpose and is not judged.
import absdeps

nabs = len(absdeps.make_text(sys.argv[3:]).splitlines()) - 1
if os.path.realpath(root) == os.path.realpath(repo):
    for p in absdeps.problems(sys.argv[3:]):
        errors.append(f"missing abstraction: {p}")
else:
    # absdeps.problems reads an EXT_PATH folder relative to this repository; another root's (ROOT_DIR) is passed to
    # absdeps.missing whole, as the same check makes it.
    refusing = {r.rsplit("-", 1)[0] for r, _, checks in rows if any(c in absdeps.REFUSAL_CHECKS for c, _, _ in checks)}
    known = absdeps.known_classes()
    for name, path in absdeps.row_patches(sys.argv[3:]).items():
        ext = args["EXT_PATH"].get(name)
        for f, c in [] if name in refusing else absdeps.missing(path, known, ext and os.path.join(root, ext[0])):
            errors.append(f"missing abstraction: {path} instantiates `{c}`, which is no class pdlang knows and no "
                          f"abstraction file: {os.path.join(os.path.dirname(f), c + '.pd')} is missing")

derived = cases.derived_rows(rows, cases.wasm_golden_patches(sys.argv[3:]), cases.arm_cpus(sys.argv[3:]))
hb_rows = cases.host_block_rows(rows, sys.argv[3:])
fm_rows = cases.fmath_host_rows(rows, sys.argv[3:])
el_rows = cases.ext_lib_rows(rows, sys.argv[3:])
ix_rows = cases.inexact_rows(rows, sys.argv[3:])
derived += hb_rows + fm_rows + el_rows + ix_rows
for row, _, checks in derived:
    for check, _, n in checks:
        if not os.path.isfile(os.path.join(checks_dir, check)):
            errors.append(f"{n}: {row} (derived): no check script tests/checks/{check}")

nhvcc = len({p for _, pre, _ in rows for p in pre[1:] if cases.golden_dir(p) and cases.golden_dir(p)[0] == "hvcc"})
for e in errors:
    print("validate:", e)
nwasm = sum(r.endswith("-hvcc" + cases.WASM32) for r, _, _ in derived)
ncpu = sum(any(c == cases.DECODE_CHECK for c, _, _ in checks) for _, _, checks in derived)
nchecks = sum(len(c) for _, _, c in rows + derived)
print(f"validate: {len(rows) + len(derived)} rows ({nwasm} wasm32 renders, "
      f"{len(derived) - nwasm - ncpu - len(hb_rows) - len(fm_rows) - len(el_rows) - len(ix_rows)} thumbv7em links "
      f"and {ncpu} "
      f"thumbv7em links for another CPU from {narg['ARM_CPU']} arguments derived from the hvcc-golden rows, "
      f"{len(hb_rows)} host-block rows from {narg['HOST_BLOCKS']} arguments, {len(fm_rows)} -fmath=host rows from "
      f"{narg['FMATH_HOST']} arguments, {len(el_rows)} C externals library rows from {narg['EXT_LIB']} arguments, "
      f"{len(ix_rows)} inexact-build rows from {narg['INEXACT']} arguments), "
      f"{nchecks} checks, {len(devs)} deviations, {nprov} vendored patches, "
      f"{nevents} event files, {ngui} gui files ({narg['HOST_GUI']} host-gui arguments), "
      f"{narg['HOST_MIDI']} host-midi arguments, "
      f"{narg['RECEIVE_ALL']} receive-all arguments, {narg['EXT_PATH']} ext-path arguments, "
      f"{nhvcc} hvcc goldens ({narg['WASM_GOLDEN']} with an emcc golden; qualified: {nqual['sends']} -sends, "
      f"{nqual['info']} -info, {nqual['sr']} -sr, {nqual['f']} -f), {nscope} hvcc supported.md "
      f"rows mapped, {nvan} vanilla inventory rows held to their tsv cells ({vscope}), {nabs} patches loading "
      f"abstractions, "
      f"{len(errors)} errors")
sys.exit(1 if errors else 0)
