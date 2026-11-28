#!/usr/bin/env python3
"""coverage.py: the suite's two coverage measures (make coverage).

  coverage.py behaviour --target P --tsv T --scope S --pd-src D --patches DIR <cases/*.mk ...>
  coverage.py code --target P <llvm-cov export -summary-only JSON>

behaviour: the share of the cells of the in-scope vanilla objects that a test row exercises. The objects are the
rows of the inventory T (harness/forms/vanilla-0.56-5.tsv) that Pd creates, less the Excluded and Deferred tables of S
(docs/VANILLA-SCOPE.md); an alias counts as its target. A cell is one method of the object's first inlet, read from
Pd's source D (class_addmethod / class_addfloat / ... and CLASS_MAINSIGNALIN on every class the object's name
creates, A_CANT methods left out), or one further inlet (the inventory's inlet count). A row covers a cell when
its patch has a connection into that inlet that delivers that method: from a message box, its first atom (a number
is `float`, a word the method of that name, else `anything`); from a signal outlet, `signal`; from another object,
`float` into a float or signal inlet, else `anything`. Only rows in libpd or pdlang mode with a check other than
`refused` count. This is a static reading of the patches, not a trace of Pd's calls.

code: the line coverage of pdlang's own sources (crates/ and src/, test files left out) over the suite's compiles.

Each prints its percentage and exits 1 below the target.
"""
import json
import os
import re
import sys

sys.path.insert(0, os.path.dirname(__file__))
import cases  # noqa: E402

ADDS = {"class_addfloat": "float", "class_addbang": "bang", "class_addsymbol": "symbol", "class_addlist": "list",
        "class_addanything": "anything", "class_addpointer": "pointer"}


def opt(argv, name):
    i = argv.index(name)
    v = argv[i + 1]
    del argv[i:i + 2]
    return v


def scope_names(tsv, scope_md):
    rows = [l.rstrip("\n").split("\t") for l in open(tsv)]
    head, rows = rows[0], rows[1:]
    col = {h: i for i, h in enumerate(head)}
    text = open(scope_md).read()
    out = set()
    for title in ("Excluded", "Deferred"):
        m = re.search(rf"^## {title} \(\d+ rows\)\n(.*?)(?=^## )", text, re.S | re.M)
        if m:
            for line in m.group(1).splitlines():
                if line.startswith("|"):
                    out |= set(re.findall(r"`([^`]+)`", line.split("|")[-2]))
    objs = {}
    for r in rows:
        name = r[col["name"]]
        if name in out or r[col["pd"]] != "created":
            continue
        objs[name] = {"alias": r[col["alias of"]] or None, "inlets": int(r[col["inlets"]] or 0),
                      "kinds": r[col["inlet kinds"]]}
    return objs


def pd_methods(pd_src):
    """class name -> set of first-inlet methods, over every class_new(gensym("name")) in src/*.c."""
    meth = {}
    for f in sorted(os.listdir(os.path.join(pd_src, "src"))):
        if not f.endswith(".c"):
            continue
        t = open(os.path.join(pd_src, "src", f), errors="replace").read()
        var_name = {}
        for m in re.finditer(r"(\w+)\s*=\s*class_new\(\s*gensym\(\s*\"([^\"]+)\"", t):
            var_name.setdefault(m.group(1), set()).add(m.group(2))
        for var, names in var_name.items():
            ms = set()
            for m in re.finditer(rf"class_addmethod\(\s*{var}\s*,[^;]*?gensym\(\s*\"([^\"]+)\"\s*\)([^;]*);", t):
                if "A_CANT" not in m.group(2):
                    ms.add(m.group(1))
            for fn, sel in ADDS.items():
                if re.search(rf"{fn}\(\s*{var}\s*,", t):
                    ms.add(sel)
            if re.search(rf"CLASS_MAINSIGNALIN\(\s*{var}\s*,", t):
                ms |= {"signal", "float"}
            for n in names:
                meth.setdefault(n, set()).update(ms)
    return meth


def patch_boxes(path):
    """-> ([(kind, atoms)], [(src, outlet, dst, inlet)]) of the top-level canvas."""
    text = open(path).read().replace("\\;", "\x00").replace("\\,", "\x01")
    boxes, conns = [], []
    depth = 0
    for rec in text.split(";"):
        a = rec.split()
        if not a:
            continue
        if a[0] == "#N" and a[1:2] == ["canvas"]:
            depth += 1
            continue
        if a[0] == "#X" and a[1] == "restore":
            depth -= 1
            boxes.append(("obj", ["pd"])) if depth == 1 else None
            continue
        if depth != 1 or a[0] != "#X":
            continue
        if a[1] in ("obj", "msg", "floatatom", "symbolatom", "text"):
            boxes.append((a[1], a[4:]))
        elif a[1] == "connect":
            conns.append(tuple(int(x) for x in a[2:6]))
    return boxes, conns


def delivered(src, outlet, objs):
    kind, atoms = src
    if kind == "msg":
        if not atoms:
            return "bang"
        first = atoms[0]
        try:
            float(first)
            return "float"
        except ValueError:
            return first
    if kind == "floatatom":
        return "float"
    if kind == "obj" and atoms:
        o = objs.get(atoms[0])
        if o:
            o = objs.get(o["alias"], o) if o["alias"] else o
        # outlet kinds are not kept per object here: a name ending in ~ is a signal source
        return "signal" if atoms[0].endswith("~") else "float"
    return "anything"


def behaviour(argv):
    target = float(opt(argv, "--target"))
    objs = scope_names(opt(argv, "--tsv"), opt(argv, "--scope"))
    meth = pd_methods(opt(argv, "--pd-src"))
    patches = opt(argv, "--patches")
    cells = set()
    for name, o in objs.items():
        if o["alias"]:
            continue
        for m in meth.get(name, set()):
            cells.add((name, 0, m))
        for k in range(1, o["inlets"]):
            cells.add((name, k, "*"))
    rows, _ = cases.read(argv)
    used = set()
    for row, _, checks in rows:
        mode = row.rsplit("-", 1)[1]
        if mode in ("libpd", "pdlang") and any(c != "refused" for c, _, _ in checks):
            used.add(row.rsplit("-", 1)[0])
    covered = set()
    for p in sorted(used):
        boxes, conns = patch_boxes(os.path.join(patches, p + ".pd"))
        for s, so, d, di in conns:
            kind, atoms = boxes[d]
            if kind != "obj" or not atoms:
                continue
            name = atoms[0]
            o = objs.get(name)
            if not o:
                continue
            if o["alias"]:
                name = o["alias"]
            sel = delivered(boxes[s], so, objs)
            if di > 0:
                covered.add((name, di, "*"))
            elif (name, 0, sel) in cells:
                covered.add((name, 0, sel))
            elif (name, 0, "anything") in cells:
                covered.add((name, 0, "anything"))
    hit = cells & covered
    pct = 100.0 * len(hit) / len(cells) if cells else 0.0
    nobj = len({c[0] for c in cells})
    print(f"coverage behaviour: {len(hit)} of {len(cells)} cells of {nobj} in-scope objects, {pct:.1f}% "
          f"(target {target:g}%)")
    return pct >= target


def code(argv):
    target = float(opt(argv, "--target"))
    d = json.load(open(argv[0]))
    lines = d["data"][0]["totals"]["lines"]
    pct = lines["percent"]
    print(f"coverage code: {lines['covered']} of {lines['count']} lines of pdlang's sources, {pct:.1f}% "
          f"(target {target:g}%)")
    return pct >= target


if __name__ == "__main__":
    what, argv = sys.argv[1], sys.argv[2:]
    sys.exit(0 if {"behaviour": behaviour, "code": code}[what](argv) else 1)
