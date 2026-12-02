#!/usr/bin/env python3
"""relocate.py [--check] [--skip PATH]...: keep tests/patches/ one folder per row family.

Each file of tests/patches/ belongs in a folder: a row's patch in tests/patches/<family>/, the family being the row
file tests/cases/<family>.mk that names it (a row target is <patch>-<mode>, also on a row written but not enabled, a
line `#off<targets>: ...`); each file of its patch's stem with a suffix of MARKERS beside it (its .events, the markers
tests/rules.mk, tests/tools/cases.py and harness/irdiff_mode.sh read, and the .spec harness/mkprobe.py writes it from);
a <name>.host-blocks marker in tests/patches/hostblock/ (`name` a family or a patch); a sub-folder of a family's folder
(an abstraction folder its patches name by path, `a/which48` or `declare -path abs`) where it is, holding .pd files
only, which are not placed; an abstraction in the folder of the one family whose patches load it, or in
tests/patches/shared/ when several families do, with a symbolic link to it in each of those families' folders (Pd and
pdlang look for an abstraction in the patch's own folder). An abstraction is a .pd file no row names; a patch or
abstraction loads it when one of its atoms is the abstraction's name, as a box class or as an argument (`clone N
<name>`), and an abstraction loaded by an abstraction belongs to the families that load the first.

Without --check, moves every file that is not in its folder with `git mv` (a flat file, or an abstraction a second
family now loads), adds the missing links with `git add`, and rewrites each `tests/patches/<file>` reference in the
tracked text files outside tests/patches/ to `tests/patches/<folder>/<file>`. A reference may be a glob
(`tests/patches/p330*`, `tests/patches/p279{a,b}_*.pd`): it is rewritten when every file it matches is in one folder.
A second run changes nothing.

--check changes nothing: it lists each file that is not in its folder, each missing link and each stale reference
(also one it cannot resolve: no file or several folders match it), and exits 1 if there is any. --skip PATH (a file
relative to the repository root, repeatable) leaves that file's references alone: they are listed as `skipped:` and do
not count towards the exit status. A file no row loads, a file of no kind above (a marker with no patch of its stem),
or a patch two families name, is an error (exit 2) in both forms.

`make -C tests validate` (tests/tools/validate.py) runs problems(), the check's placement half: every error, move,
missing link and bad link. The stale references need `git ls-files`, which the CI container cannot run (the worktree's
git dir is outside its mounts), so only `--check` lists them.
"""
import fnmatch
import os
import re
import subprocess
import sys
from collections import defaultdict

import cases

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
TESTS = os.path.join(ROOT, "tests")
PATCHES = os.path.join(TESTS, "patches")
SHARED = "shared"
# This script's own text names references as examples and formats them: it is never rewritten.
SELF = "tests/tools/relocate.py"
# The files that sit beside the patch of their stem: its host events, the markers tests/rules.mk reads
# (`patches/*/$*.<suffix>`), those tests/tools/cases.py reads (.wasm-golden, .fmath-host), the one harness/irdiff_mode.sh
# and harness/plibpd.py read (.default-receive), and the mkprobe spec the patch is written from.
MARKERS = (".events", ".receive-all", ".ext-path", ".default-receive", ".frames", ".host-sends", ".param-info", ".sr",
           ".wasm-golden", cases.FMATH_MARKER, ".spec")
HOST_BLOCKS = ".host-blocks"
# The abstractions named after a vanilla class (cases/ctlabs.mk: one that shadows the built-in): a box of that name in
# another folder's patch is the built-in, so only the patches in the abstraction's own folder load it.
SHADOWS = {"mtof.pd"}
REF = re.compile(r"tests/patches/([A-Za-z0-9_+~*?{},.-]+)")
# A row written but not enabled (tests/cases/hostabi.mk): its rule line behind a `#off` prefix.
OFF_ROW = re.compile(r"^#off([^#\s:][^:]*):")


def families():
    """-> ({patch: family}, [error]), the rows behind a `#off` prefix counted as rows."""
    fam_of, errors = {}, []
    for mk in sorted(os.listdir(os.path.join(TESTS, "cases"))):
        if not mk.endswith(".mk"):
            continue
        fam = mk[: -len(".mk")]
        path = os.path.join(TESTS, "cases", mk)
        rows, _ = cases.read([path])
        targets = [row for row, _, _ in rows]
        for line in open(path):
            m = OFF_ROW.match(line)
            if m:
                targets += m.group(1).split()
        for row in targets:
            patch = row.rsplit("-", 1)[0]
            if fam_of.setdefault(patch, fam) != fam:
                errors.append(f"{patch}: rows in two families, {fam_of[patch]} and {fam}")
    return fam_of, errors


def inventory():
    """-> ({name: folder ('' for a flat file)} of the files (not links), [(folder, name, target)] of the links,
    [error]: a name in two folders, a sub-folder's file that is not a .pd)."""
    where, links, errors = {}, [], []
    for name in sorted(os.listdir(PATCHES)):
        path = os.path.join(PATCHES, name)
        if os.path.isdir(path) and not os.path.islink(path):
            for sub in sorted(os.listdir(path)):
                p = os.path.join(path, sub)
                if os.path.islink(p):
                    links.append((name, sub, os.readlink(p)))
                elif os.path.isdir(p):
                    # A family's abstraction folder: its patches name its files by path, so they stay in it.
                    for f in sorted(os.listdir(p)):
                        if not f.endswith(".pd") or not os.path.isfile(os.path.join(p, f)):
                            errors.append(f"{name}/{sub}/{f}: a sub-folder of a family's folder holds .pd files only")
                elif sub in where:
                    errors.append(f"{sub}: in two folders, {where[sub] or '.'} and {name}")
                else:
                    where[sub] = name
        else:
            if name in where:
                errors.append(f"{name}: in two folders, {where[name]} and .")
                continue
            where[name] = ""
    return where, links, errors


def atoms(path):
    out = set()
    for line in open(path, errors="replace"):
        for a in line.split():
            out.add(a.rstrip(";,"))
    return out


def placement(fam_of, where):
    """-> ({name: folder}, {shared abstraction: [families]}, [error])."""
    want, errors = {}, []
    abstractions, markers = [], []
    row_families = set(fam_of.values())
    for name in where:
        stem, ext = os.path.splitext(name)
        if ext == ".pd" and stem in fam_of:
            want[name] = fam_of[stem]
        elif ext == ".pd":
            abstractions.append(name)
        elif ext == HOST_BLOCKS and (stem in row_families or stem in fam_of):
            want[name] = cases.HOSTBLOCK
        elif ext in MARKERS and stem + ".pd" in where:
            markers.append(name)
        else:
            errors.append(f"{name}: not a row's patch, a marker or spec (relocate.MARKERS) of a patch's stem, a .host-blocks "
                          f"marker of a family or patch, or an abstraction")
    abs_stems = {os.path.splitext(n)[0]: n for n in abstractions}
    loads = {}
    for name in where:
        if name.endswith(".pd"):
            loads[name] = {abs_stems[a] for a in atoms(os.path.join(PATCHES, where[name], name)) if a in abs_stems
                           and (abs_stems[a] not in SHADOWS or where[abs_stems[a]] == where[name])}
    users = defaultdict(set)
    for name, fam in want.items():
        if name.endswith(".pd"):
            for a in loads[name]:
                users[a].add(fam)
    changed = True
    while changed:
        changed = False
        for name in abstractions:
            for a in loads[name]:
                if not users[name] <= users[a]:
                    users[a] |= users[name]
                    changed = True
    shared = {}
    for name in abstractions:
        fams = sorted(users[name])
        if not fams:
            if where[name]:
                want[name] = where[name]
            else:
                errors.append(f"{name}: an abstraction no row's patch loads")
        elif len(fams) == 1:
            want[name] = fams[0]
        else:
            want[name] = SHARED
            shared[name] = fams
    for name in markers:
        pd = os.path.splitext(name)[0] + ".pd"
        if pd in want:
            want[name] = want[pd]
    return want, shared, errors


def resolve(token, want):
    """-> the folder every file the reference matches is in, or None."""
    pats = [token]
    while any("{" in p for p in pats):
        nxt = []
        for p in pats:
            m = re.search(r"\{([^{}]*)\}", p)
            if not m:
                nxt.append(p.replace("{", ""))
                continue
            nxt.extend(p[: m.start()] + alt + p[m.end():] for alt in m.group(1).split(","))
        pats = nxt
    folders = set()
    for p in pats:
        hits = [n for n in want if fnmatch.fnmatchcase(n, p)] if any(c in p for c in "*?") else (
            [p] if p in want else [])
        if not hits:
            return None
        folders |= {want[n] for n in hits}
    return folders.pop() if len(folders) == 1 else None


def references(want, skip):
    """-> [(path, line number, token, folder or None, skipped)] of the stale references."""
    folders = set(want.values()) | {SHARED}
    files = subprocess.run(["git", "ls-files", "-z"], cwd=ROOT, capture_output=True, check=True).stdout
    out = []
    for rel in sorted(files.decode().split("\0")):
        if not rel or rel.startswith("tests/patches/") or rel == SELF:
            continue
        path = os.path.join(ROOT, rel)
        if os.path.islink(path) or not os.path.isfile(path):
            continue
        data = open(path, "rb").read()
        if b"tests/patches/" not in data or b"\0" in data:
            continue
        try:
            text = data.decode()
        except UnicodeDecodeError:
            continue
        for n, line in enumerate(text.split("\n"), 1):
            for m in REF.finditer(line):
                token = m.group(1).rstrip(".,")
                # A token that starts with `{` is a format placeholder (`tests/patches/{folder}/`), not a glob.
                if not token or token.startswith("{") or token.split("/")[0] in folders:
                    continue
                # A path under another root (`$t/su/tests/patches/fam`, a self-test's fabricated tree) or a folder
                # (`tests/patches/fam/`) names no flat file of this tree.
                if line[m.start() - 1: m.start()] == "/" or line[m.end(1): m.end(1) + 1] == "/":
                    continue
                out.append((rel, n, m.start(1), token, resolve(token, want), rel in skip))
    return out


def rewrite(stale):
    by_file = defaultdict(list)
    for rel, n, col, token, folder, skipped in stale:
        if folder and not skipped:
            by_file[rel].append((n, col, token, folder))
    for rel, edits in by_file.items():
        path = os.path.join(ROOT, rel)
        lines = open(path).read().split("\n")
        for n, col, token, folder in sorted(edits, reverse=True):
            line = lines[n - 1]
            assert line[col: col + len(token)] == token, (rel, n, token)
            lines[n - 1] = line[:col] + folder + "/" + line[col:]
        with open(path, "w") as f:
            f.write("\n".join(lines))
    return sum(len(e) for e in by_file.values())


def analyse():
    """-> ([error], {name: folder} wanted, [(name, old folder, new folder)] moves, [(folder, name)] missing links,
    [(folder, name, target)] bad links); with an error, the rest is empty."""
    fam_of, errors = families()
    where, links, errs = inventory()
    errors += errs
    want, shared, errs = placement(fam_of, where)
    errors += errs
    if errors:
        return errors, {}, [], [], []
    moves = [(n, where[n], want[n]) for n in sorted(want) if where[n] != want[n]]
    have = {(folder, name) for folder, name, _ in links}
    missing = [(f, n) for n, fams in sorted(shared.items()) for f in fams if (f, n) not in have]
    bad_links = [(f, n, t) for f, n, t in links if t != f"../{SHARED}/{n}" or f not in shared.get(n, ())]
    return errors, want, moves, missing, bad_links


def placement_lines(moves, missing, bad_links):
    out = [f"tests/patches/{old + '/' if old else ''}{name}: belongs in tests/patches/{new}/" for name, old, new in moves]
    out += [f"tests/patches/{f}/{n}: missing link to ../{SHARED}/{n}" for f, n in missing]
    out += [f"tests/patches/{f}/{n}: a link to {t}, not a shared abstraction its family loads" for f, n, t in bad_links]
    return out


def problems():
    """-> the check's placement half, one line per problem (tests/tools/validate.py): each error, each file not in
    its folder, each missing or bad link. No stale references (they need git)."""
    errors, _, moves, missing, bad_links = analyse()
    return errors + placement_lines(moves, missing, bad_links)


def main(argv):
    check, skip, i = False, set(), 0
    while i < len(argv):
        if argv[i] == "--check":
            check = True
        elif argv[i] == "--skip" and i + 1 < len(argv):
            i += 1
            skip.add(argv[i])
        else:
            # Any other argument (`--help` too) stops before anything moves.
            print(__doc__.strip().splitlines()[0])
            print(f"relocate: unknown argument {argv[i]!r}", file=sys.stderr)
            return 2
        i += 1
    errors, want, moves, missing, bad_links = analyse()
    if errors:
        for e in errors:
            print("relocate:", e)
        return 2
    if check:
        stale = references(want, skip)
        for line in placement_lines(moves, missing, bad_links):
            print("relocate:", line)
        for rel, n, _, token, folder, skipped in stale:
            what = f"tests/patches/{folder}/{token}" if folder else "no single folder matches it"
            print(f"relocate: {'skipped: ' if skipped else ''}{rel}:{n}: tests/patches/{token}: {what}")
        bad = len(moves) + len(missing) + len(bad_links) + sum(1 for s in stale if not s[5])
        print(f"relocate: {len(want)} files, {len(moves)} to move, {len(missing)} links missing, "
              f"{len(bad_links)} bad links, {sum(1 for s in stale if not s[5])} stale references, "
              f"{sum(1 for s in stale if s[5])} skipped")
        return 1 if bad else 0
    if bad_links:
        for f, n, t in bad_links:
            print(f"relocate: tests/patches/{f}/{n}: a link to {t}, not a shared abstraction its family loads (fix by hand)")
        return 2
    for name, old, new in moves:
        os.makedirs(os.path.join(PATCHES, new), exist_ok=True)
        subprocess.run(["git", "mv", os.path.join(PATCHES, old, name), os.path.join(PATCHES, new, name)],
                       cwd=ROOT, check=True)
    for f, n in missing:
        link = os.path.join(PATCHES, f, n)
        os.makedirs(os.path.dirname(link), exist_ok=True)
        os.symlink(f"../{SHARED}/{n}", link)
        subprocess.run(["git", "add", link], cwd=ROOT, check=True)
    stale = references(want, skip)
    nref = rewrite(stale)
    for rel, n, _, token, folder, skipped in stale:
        if not folder and not skipped:
            print(f"relocate: {rel}:{n}: tests/patches/{token}: no single folder matches it (fix by hand)")
    print(f"relocate: moved {len(moves)} files, added {len(missing)} links, rewrote {nref} references")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
