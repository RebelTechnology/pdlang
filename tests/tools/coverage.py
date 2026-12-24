#!/usr/bin/env python3
"""coverage.py: the suite's two coverage measures (make coverage).

  coverage.py behaviour --target P --tsv T --scope S --pd-src D --patches DIR <cases/*.mk ...>
  coverage.py code --target P <llvm-cov export -summary-only JSON>

behaviour: the share of the cells of the in-scope vanilla objects that a test row exercises. The objects are the
rows of the inventory T (crates/pdlang-front/data/vanilla-0.56-5.tsv) that Pd creates, less the Excluded and Deferred
tables of S (docs/VANILLA-SCOPE.md); an alias counts as its target. A cell is one method of the object's first
inlet, read from Pd's source D (class_addmethod / class_addfloat / ... and CLASS_MAINSIGNALIN on every class
the object's name creates, A_CANT methods left out), or one further inlet (the inventory's inlet count). Pd
names a two-word object's class by both words (`class_new(gensym("list append")`), so a box is the object
`<atom0> <atom1>` when the in-scope objects hold that name (`list append 1`, `text get t`), else `<atom0>`. The
object `pd` has no cells: its name's class is m_glob.c's receiver of Pd's own messages (`dsp`, `quit`, `menunew`,
...), which no patch box is, and a `[pd ...]` box's inlets are its sub-patch's `inlet` boxes, objects with cells of
their own. A row covers a cell when its patch has a connection into that inlet that delivers that method: from a message box, its first atom (a number
is `float`, a word the method of that name, else `anything`); from a signal outlet, `signal`; from another object,
`float` into a float or signal inlet, else `anything`. Only rows in libpd or pdlang mode with a check other than
`refused` and `compiles` count: those two judge whether the patch builds, not what it does. This is a static
reading of the patches, not a trace of Pd's calls.

code: the line coverage of pdlang's own sources (crates/ and src/, test files left out) over the suite's compiles.

Each prints its percentage and exits 1 below the target.

  coverage.py covdiff A.lcov B.lcov [--only REGEX]
  coverage.py --self-test

covdiff: the lines that run A covers and run B does not, for checking a migration step (A: the old leg's compiles
with an instrumented pdlang, B: the suite's, `make coverage-code`'s pdlang.lcov; tests/README.md "Coverage, and
moving a gate leg into the suite"). Each file is named from its first `crates/` component on (else from its last
`src/`), so two worktrees' runs compare;
--only keeps the files whose name matches REGEX (re.search). Prints one `<file>:<line>` per such line and a
`covdiff:` total; exits 1 when there is any. Line numbers compare only when the two builds had the same sources.

  coverage.py unit SUMMARY.json --log TEST.log
  coverage.py covsets A.lcov B.lcov [--names A,B] [--label L] [--neither FILE] [--top N]

unit: the unit tests' coverage (ci/run.sh unitcov): from `cargo test`'s log TEST.log the passed and failed counts
(its `test result:` lines summed) and each failing test (`test <name> ... FAILED`), from an `llvm-cov export
-summary-only` JSON the lines, functions and regions covered per crate (a file's crate is its `crates/pdlang-<name>/`
component, `root` for `src/`) and in total. Prints one `unitcov crate <name>:` line per crate, a `unitcov: FAILED
<test>` line per failing test and the `unitcov: tests=<passed> failed=<f> lines=...` total; exits 1 when a test failed
or the log holds no `test result:` line (the tests did not build or run), never on a percentage.

covsets: per line of the files both A and B name (keyed as covdiff keys them), whether A covers it, B does, both or
neither (a line one side does not list counts as not covered there), with A and B named by --names (default `a,b`):
`<L>: <a>-only=<n> <b>-only=<m> neither=<k> both=<j> ...` (L: --label, default `covsets`), a line for the files only
one of them names (their lines and covered lines), and the --top N (default 10) files with the most `neither`
lines. --neither FILE writes every such file's `neither` lines, one file a line (count, name, line ranges), most
first, then the files only one side names. Exits 0.
"""
import contextlib
import io
import json
import os
import re
import sys
import tempfile

sys.path.insert(0, os.path.dirname(__file__))
import cases  # noqa: E402

ADDS = {"class_addfloat": "float", "class_addbang": "bang", "class_addsymbol": "symbol", "class_addlist": "list",
        "class_addanything": "anything", "class_addpointer": "pointer"}
# The objects with no cells (the docstring: `pd`'s class is Pd's own message receiver, not the sub-patch box).
NO_CELLS = {"pd"}
# The checks that judge only whether a row's patch builds: a row with no other check exercises no behaviour.
BUILD_ONLY = {"refused", "compiles"}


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
        # every #X record Pd makes a box for takes the next index (docs/DESIGN-parser.md 2.22; the restore above):
        # a scalar has no position, its atoms follow the selector
        if a[1] in ("obj", "msg", "floatatom", "symbolatom", "listbox", "text"):
            boxes.append((a[1], a[4:]))
        elif a[1] == "scalar":
            boxes.append((a[1], a[2:]))
        elif a[1] == "connect":
            conns.append(tuple(int(x) for x in a[2:6]))
    return boxes, conns


def box_object(atoms, objs):
    """The in-scope object a box's atoms name, an alias resolved to its target, or None: `<atom0> <atom1>` when
    objs holds that two-word name, else `<atom0>`."""
    name = None
    if len(atoms) > 1 and f"{atoms[0]} {atoms[1]}" in objs:
        name = f"{atoms[0]} {atoms[1]}"
    elif atoms and atoms[0] in objs:
        name = atoms[0]
    if name is None:
        return None
    return objs[name]["alias"] or name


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
        name = box_object(atoms, objs) or atoms[0]
        # outlet kinds are not kept per object here: a name ending in ~ is a signal source
        return "signal" if name.endswith("~") else "float"
    return "anything"


def cells_of(objs, meth):
    """-> {(object, inlet, method)}: inlet 0's methods from meth, '*' for each further inlet."""
    cells = set()
    for name, o in objs.items():
        if o["alias"] or name in NO_CELLS:
            continue
        for m in meth.get(name, set()):
            cells.add((name, 0, m))
        for k in range(1, o["inlets"]):
            cells.add((name, k, "*"))
    return cells


def behaviour_patches(rows):
    """The patches of the libpd / pdlang rows with a check outside BUILD_ONLY."""
    used = set()
    for row, _, checks in rows:
        patch, mode = row.rsplit("-", 1)
        if mode in ("libpd", "pdlang") and any(c not in BUILD_ONLY for c, _, _ in checks):
            used.add(patch)
    return used


def patch_paths(patches):
    """patch file name -> path. The patches are in one folder per row family (tests/patches/<family>/); a patch's
    name is unique across them."""
    return {f: os.path.join(patches, d, f) for d in os.listdir(patches) if os.path.isdir(os.path.join(patches, d))
            for f in os.listdir(os.path.join(patches, d))}


def covered_cells(cells, objs, paths):
    """-> the cells the connections of the patches at paths deliver to."""
    covered = set()
    for path in paths:
        boxes, conns = patch_boxes(path)
        for s, so, d, di in conns:
            kind, atoms = boxes[d]
            if kind != "obj":
                continue
            name = box_object(atoms, objs)
            if name is None:
                continue
            sel = delivered(boxes[s], so, objs)
            if di > 0:
                covered.add((name, di, "*"))
            elif (name, 0, sel) in cells:
                covered.add((name, 0, sel))
            elif (name, 0, "anything") in cells:
                covered.add((name, 0, "anything"))
    return cells & covered


def behaviour(argv):
    target = float(opt(argv, "--target"))
    objs = scope_names(opt(argv, "--tsv"), opt(argv, "--scope"))
    cells = cells_of(objs, pd_methods(opt(argv, "--pd-src")))
    path_of = patch_paths(opt(argv, "--patches"))
    rows, _ = cases.read(argv)
    # A SOURCE patch is a file outside patches/ (cases.sources); one whose folder is not there is left out.
    outside = {p + ".pd": path for p, (path, _) in cases.sources(argv).items()}
    paths = [outside[p + ".pd"] if p + ".pd" in outside else path_of[p + ".pd"]
             for p in sorted(behaviour_patches(rows))]
    if None in paths:
        print(f"coverage behaviour: {paths.count(None)} patches outside the repository left out (SOURCE: their folder "
              "is not there)")
    hit = covered_cells(cells, objs, [p for p in paths if p])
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


def source_key(path):
    """A source file's name independent of the worktree: from its first crates/ component, else its last src/."""
    p = path.replace("\\", "/")
    i = p.find("/crates/")
    if i >= 0:
        return p[i + 1:]
    if p.startswith("crates/"):
        return p
    i = p.rfind("/src/")
    return p[i + 1:] if i >= 0 else p


def lcov_lines(path):
    """-> {file key: {line: hit count}} from an lcov tracefile (SF: / DA:line,count / end_of_record); a line
    listed twice for one file (two instantiations) keeps its largest count."""
    out, cur = {}, None
    for ln in open(path, errors="replace"):
        ln = ln.strip()
        if ln.startswith("SF:"):
            cur = out.setdefault(source_key(ln[3:]), {})
        elif ln.startswith("DA:") and cur is not None:
            f = ln[3:].split(",")
            line, n = int(f[0]), int(float(f[1]))
            cur[line] = max(cur.get(line, 0), n)
        elif ln == "end_of_record":
            cur = None
    return out


def covdiff_lines(a, b, only=None):
    """-> sorted [(file, line)] that a covers (count > 0) and b does not (count 0 or not listed), and the number of
    lines a covers, both over the files matching only."""
    rx = re.compile(only) if only else None
    miss, na = [], 0
    for f, lines in a.items():
        if rx and not rx.search(f):
            continue
        bl = b.get(f, {})
        for line, n in lines.items():
            if n > 0:
                na += 1
                if bl.get(line, 0) == 0:
                    miss.append((f, line))
    return sorted(miss), na


def covdiff(argv):
    only = opt(argv, "--only") if "--only" in argv else None
    if len(argv) != 2:
        sys.exit("usage: coverage.py covdiff A.lcov B.lcov [--only REGEX]")
    miss, na = covdiff_lines(lcov_lines(argv[0]), lcov_lines(argv[1]), only)
    for f, line in miss:
        print(f"{f}:{line}")
    files = len({f for f, _ in miss})
    scope = f" of the files matching {only!r}" if only else ""
    print(f"covdiff: {len(miss)} lines{scope} that {argv[0]} covers and {argv[1]} does not, in {files} files "
          f"({na} lines covered by the first)")
    return not miss


TEST_RESULT = re.compile(r"^test result: \S+\. (\d+) passed; (\d+) failed;")
TEST_FAILED = re.compile(r"^test (\S+) \.\.\. FAILED")


def test_counts(lines):
    """-> (passed, failed, [failing test], number of `test result:` lines) from a `cargo test` log."""
    passed = failed = results = 0
    names = []
    for ln in lines:
        m = TEST_RESULT.match(ln)
        if m:
            passed, failed, results = passed + int(m.group(1)), failed + int(m.group(2)), results + 1
        m = TEST_FAILED.match(ln)
        if m and m.group(1) not in names:
            names.append(m.group(1))
    return passed, failed, names, results


def crate_of(key):
    """A source key's crate: `crates/pdlang-<name>/...` is <name>, anything else (the root crate's src/) `root`."""
    m = re.match(r"crates/(?:pdlang-)?([^/]+)/", key)
    return m.group(1) if m else "root"


KINDS = ("lines", "functions", "regions")


def crate_totals(summary):
    """-> ({crate: {kind: [covered, count]}}, {kind: [covered, count]}) from an llvm-cov summary JSON."""
    per = {}
    for f in summary["data"][0]["files"]:
        c = per.setdefault(crate_of(source_key(f["filename"])), {k: [0, 0] for k in KINDS})
        for k in KINDS:
            c[k][0] += f["summary"][k]["covered"]
            c[k][1] += f["summary"][k]["count"]
    t = summary["data"][0]["totals"]
    return per, {k: [t[k]["covered"], t[k]["count"]] for k in KINDS}


def frac(c, n):
    return f"{c}/{n} ({100.0 * c / n:.2f}%)" if n else f"{c}/{n} (-)"


CRATE_ORDER = ("front", "control", "codegen", "driver", "root")


def unit(argv):
    log = opt(argv, "--log")
    if len(argv) != 1:
        sys.exit("usage: coverage.py unit SUMMARY.json --log TEST.log")
    with open(log, errors="replace") as f:
        passed, failed, names, results = test_counts(f.read().splitlines())
    per, tot = crate_totals(json.load(open(argv[0])))
    w = max(len(c) for c in per) if per else 4
    for c in sorted(per, key=lambda c: (CRATE_ORDER.index(c) if c in CRATE_ORDER else len(CRATE_ORDER), c)):
        print(f"unitcov crate {c + ':':<{w + 1}} " + " ".join(f"{k}={frac(*per[c][k]):>22}" for k in KINDS))
    for n in names:
        print(f"unitcov: FAILED {n}")
    print(f"unitcov: tests={passed} failed={failed} " + " ".join(f"{k}={frac(*tot[k])}" for k in KINDS))
    if not results:
        print(f"unitcov: no `test result:` line in {log}: the tests did not build or run")
    return results > 0 and failed == 0 and not names


def ranges(lines):
    """[3, 4, 5, 9] -> '3-5,9'."""
    out, lo = [], None
    for i, n in enumerate(lines):
        if lo is None:
            lo = n
        if i + 1 == len(lines) or lines[i + 1] != n + 1:
            out.append(f"{lo}" if lo == n else f"{lo}-{n}")
            lo = None
    return ",".join(out)


def covsets_count(a, b):
    """-> ({'a': n, 'b': n, 'neither': n, 'both': n}, {file: [neither lines]}, files only in a, files only in b)
    over the files both a and b name; a line one side does not list is not covered there."""
    counts = {"a": 0, "b": 0, "neither": 0, "both": 0}
    neither = {}
    for f in sorted(set(a) & set(b)):
        al, bl = a[f], b[f]
        for line in sorted(set(al) | set(bl)):
            ka, kb = al.get(line, 0) > 0, bl.get(line, 0) > 0
            k = "both" if ka and kb else "a" if ka else "b" if kb else "neither"
            counts[k] += 1
            if k == "neither":
                neither.setdefault(f, []).append(line)
    return counts, neither, sorted(set(a) - set(b)), sorted(set(b) - set(a))


def covsets(argv):
    names = opt(argv, "--names").split(",") if "--names" in argv else ["a", "b"]
    label = opt(argv, "--label") if "--label" in argv else "covsets"
    out = opt(argv, "--neither") if "--neither" in argv else None
    top = int(opt(argv, "--top")) if "--top" in argv else 10
    if len(argv) != 2 or len(names) != 2:
        sys.exit("usage: coverage.py covsets A.lcov B.lcov [--names A,B] [--label L] [--neither FILE] [--top N]")
    a, b = lcov_lines(argv[0]), lcov_lines(argv[1])
    counts, neither, only_a, only_b = covsets_count(a, b)
    both_files = len(set(a) & set(b))
    print(f"{label}: {names[0]}-only={counts['a']} {names[1]}-only={counts['b']} neither={counts['neither']} "
          f"both={counts['both']} (lines of the {both_files} files both name)")

    def side(files, d):
        n = sum(len(d[f]) for f in files)
        c = sum(1 for f in files for v in d[f].values() if v > 0)
        return f"{len(files)} ({n} lines, {c} covered)"
    print(f"{label}: files only {names[0]} names={side(only_a, a)} only {names[1]} names={side(only_b, b)}")
    worst = sorted(neither.items(), key=lambda kv: (-len(kv[1]), kv[0]))
    for f, lines in worst[:top]:
        print(f"{label}: neither {len(lines):6d} {f}")
    if out:
        with open(out, "w") as fh:
            for f, lines in worst:
                fh.write(f"{len(lines)}\t{f}\t{ranges(lines)}\n")
            for nm, files, d in ((names[0], only_a, a), (names[1], only_b, b)):
                for f in files:
                    fh.write(f"# only {nm} names {f}: {len(d[f])} lines, "
                             f"{sum(1 for v in d[f].values() if v > 0)} covered\n")
        print(f"{label}: the neither lines per file: {out}")
    return True


def behaviour_reading(d, objects, c_src, patches, mk):
    """Runs `behaviour` on a made-up tree under d and returns its counts line from `coverage behaviour:` on.
    objects: [(name, alias, inlets)] (all created, none excluded); c_src: Pd's src/x.c; patches: {name: .pd text},
    all in one family folder; mk: the cases file's text."""
    tsv, scope, mkf = os.path.join(d, "v.tsv"), os.path.join(d, "scope.md"), os.path.join(d, "c.mk")
    pdsrc, fam = os.path.join(d, "pdsrc"), os.path.join(d, "patches", "fam")
    os.makedirs(os.path.join(pdsrc, "src"))
    os.makedirs(fam)
    with open(tsv, "w") as f:
        f.write("name\tpd\talias of\tinlets\tinlet kinds\n")
        f.writelines(f"{n}\tcreated\t{a}\t{k}\t\n" for n, a, k in objects)
    with open(scope, "w") as f:
        f.write("# scope\n")
    with open(os.path.join(pdsrc, "src", "x.c"), "w") as f:
        f.write(c_src)
    for name, text in patches.items():
        with open(os.path.join(fam, name + ".pd"), "w") as f:
            f.write(text)
    with open(mkf, "w") as f:
        f.write(mk)
    out = io.StringIO()
    with contextlib.redirect_stdout(out):
        behaviour(["--target", "0", "--tsv", tsv, "--scope", scope, "--pd-src", pdsrc,
                   "--patches", os.path.join(d, "patches"), mkf])
    line = out.getvalue().strip()
    return line[len("coverage behaviour: "):line.find(" in-scope")]


def self_test():
    a = ("SF:/w/one/crates/pdlang-front/src/x.rs\nDA:1,3\nDA:2,1\nDA:3,0\nDA:4,2\nend_of_record\n"
         "SF:/w/one/crates/pdlang-driver/src/d.rs\nDA:7,1\nend_of_record\n"
         "SF:/w/one/src/main.rs\nDA:5,1\nend_of_record\n")
    b = ("SF:/other/tree/crates/pdlang-front/src/x.rs\nDA:1,1\nDA:2,0\nDA:2,4\nDA:3,0\nend_of_record\n"
         "SF:/other/tree/src/main.rs\nDA:5,0\nend_of_record\n")
    checks = []
    with tempfile.TemporaryDirectory() as d:
        pa, pb = os.path.join(d, "a.lcov"), os.path.join(d, "b.lcov")
        with open(pa, "w") as f:
            f.write(a)
        with open(pb, "w") as f:
            f.write(b)
        la, lb = lcov_lines(pa), lcov_lines(pb)
        checks.append(("files keyed from crates/ or src/, whatever the worktree",
                       sorted(la) == ["crates/pdlang-driver/src/d.rs", "crates/pdlang-front/src/x.rs", "src/main.rs"]))
        checks.append(("a line listed twice keeps its largest count", lb["crates/pdlang-front/src/x.rs"][2] == 4))
        miss, na = covdiff_lines(la, lb)
        checks.append(("lines A covers and B does not: B's count 0, or the line or file absent from B",
                       miss == [("crates/pdlang-driver/src/d.rs", 7), ("crates/pdlang-front/src/x.rs", 4),
                                ("src/main.rs", 5)] and na == 5))
        miss, na = covdiff_lines(la, lb, r"^crates/pdlang-(front|control|codegen)/")
        checks.append(("--only keeps the matching files", miss == [("crates/pdlang-front/src/x.rs", 4)] and na == 3))
        checks.append(("B covering all of A's lines gives none", covdiff_lines(lb, lb)[0] == []))
        counts, neither, only_a, only_b = covsets_count(la, lb)
        # x.rs: 1 and 2 both, 3 neither, 4 a-only (absent from B); main.rs: 5 a-only (B's count 0)
        checks.append(("covsets over the files both name: a line absent from one side is not covered there",
                       counts == {"a": 2, "b": 0, "neither": 1, "both": 2}
                       and neither == {"crates/pdlang-front/src/x.rs": [3]}
                       and only_a == ["crates/pdlang-driver/src/d.rs"] and only_b == []))
        counts, _, only_a, only_b = covsets_count(lb, la)
        checks.append(("covsets with the sides swapped",
                       counts == {"a": 0, "b": 2, "neither": 1, "both": 2}
                       and only_a == [] and only_b == ["crates/pdlang-driver/src/d.rs"]))
        nf = os.path.join(d, "neither.txt")
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            covsets([pa, pb, "--names", "unit,suite", "--label", "unitcov", "--neither", nf])
        text = out.getvalue()
        checks.append(("covsets' lines: the counts named, the one-sided files, the neither list written",
                       "unitcov: unit-only=2 suite-only=0 neither=1 both=2 (lines of the 2 files both name)" in text
                       and "files only unit names=1 (1 lines, 1 covered) only suite names=0 (0 lines, 0 covered)"
                       in text and open(nf).read() == "1\tcrates/pdlang-front/src/x.rs\t3\n"
                       "# only unit names crates/pdlang-driver/src/d.rs: 1 lines, 1 covered\n"))
        checks.append(("line ranges", ranges([1, 2, 3, 7, 9, 10]) == "1-3,7,9-10" and ranges([4]) == "4"))
        log = ["running 2 tests", "test a::ok ... ok", "test a::bad ... FAILED",
               "test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.1s",
               "test result: ok. 7 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 1s",
               "error: test failed, to rerun pass `-p pdlang-front --lib`"]
        checks.append(("cargo's test counts summed, a failing test named",
                       test_counts(log) == (8, 1, ["a::bad"], 2)))
        checks.append(("crates by their crates/pdlang-<name>/ component, src/ the root crate",
                       [crate_of(k) for k in ("crates/pdlang-front/src/a.rs", "crates/pdlang-codegen/src/lower/b.rs",
                                              "src/main.rs")] == ["front", "codegen", "root"]))

        def summ(name, l, fn, r):
            return {"filename": name, "summary": {"lines": {"covered": l[0], "count": l[1]},
                                                  "functions": {"covered": fn[0], "count": fn[1]},
                                                  "regions": {"covered": r[0], "count": r[1]}}}
        sj = {"data": [{"files": [summ("/w/crates/pdlang-front/src/a.rs", (8, 10), (1, 2), (3, 4)),
                                  summ("/w/crates/pdlang-front/src/b.rs", (2, 10), (1, 1), (1, 4)),
                                  summ("/w/src/main.rs", (3, 3), (1, 1), (2, 2))],
                        "totals": {"lines": {"covered": 13, "count": 23}, "functions": {"covered": 3, "count": 4},
                                   "regions": {"covered": 6, "count": 10}}}]}
        per, tot = crate_totals(sj)
        checks.append(("per-crate sums and the totals",
                       per == {"front": {"lines": [10, 20], "functions": [2, 3], "regions": [4, 8]},
                               "root": {"lines": [3, 3], "functions": [1, 1], "regions": [2, 2]}}
                       and tot == {"lines": [13, 23], "functions": [3, 4], "regions": [6, 10]}))
        sp, lp = os.path.join(d, "s.json"), os.path.join(d, "t.log")
        with open(sp, "w") as f:
            json.dump(sj, f)
        for name, text, want, rc in (
                ("a failing test: named, the total line, exit 1", "\n".join(log),
                 ["unitcov crate front: lines=", "unitcov: FAILED a::bad",
                  "unitcov: tests=8 failed=1 lines=13/23 (56.52%) functions=3/4 (75.00%) regions=6/10 (60.00%)"],
                 False),
                ("all passing: exit 0 whatever the percentage", log[4], ["unitcov: tests=7 failed=0 lines=13/23"],
                 True),
                ("no test result line: exit 1", "error: could not compile `pdlang-front`",
                 ["unitcov: tests=0 failed=0", "no `test result:` line"], False)):
            with open(lp, "w") as f:
                f.write(text + "\n")
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                ok = unit([sp, "--log", lp])
            checks.append((f"unit: {name}", ok == rc and all(w in out.getvalue() for w in want)))
        pp = os.path.join(d, "p.pd")
        with open(pp, "w") as f:
            f.write("#N canvas 0 0 400 300 12;\n#X listbox 10 10 20 0 0 0 - - - 0;\n#X obj 10 40 print L;\n"
                    "#X connect 0 0 1 0;\n")
        checks.append(("a listbox is a box (the connection's ordinals count it)",
                       patch_boxes(pp) == ([("listbox", ["20", "0", "0", "0", "-", "-", "-", "0"]),
                                            ("obj", ["print", "L"])], [(0, 0, 1, 0)])))
        with open(pp, "w") as f:
            f.write("#N canvas 0 0 400 300 12;\n#X scalar float 3 \\;;\n#X declare -path x;\n#X obj 10 10 loadbang;\n"
                    "#X f 20;\n#X coords 0 0 1 1 100 100 0;\n#X obj 10 40 print S;\n#X connect 1 0 2 0;\n")
        checks.append(("a scalar is a box, a declare, #X f and #X coords are not (DESIGN-parser 2.22)",
                       patch_boxes(pp) == ([("scalar", ["float", "3", "\x00"]), ("obj", ["loadbang"]),
                                            ("obj", ["print", "S"])], [(1, 0, 2, 0)])))
    row = "{p}-libpd {p}-pdlang: golden/libpd/{p}.out\n\t{c} $@ $^\n"
    with tempfile.TemporaryDirectory() as d:
        # `list append`'s cells: its list and anything methods and its right inlet; the box reads `list append 1`
        c_src = ('c = class_new(gensym("list append"), 0, 0, 0, 0, 0);\nclass_addlist(c, f);\n'
                 'class_addanything(c, g);\n')
        pd = ("#N canvas 0 0 400 300 12;\n#X msg 10 10 list 3;\n#X msg 60 10 foo;\n#X msg 110 10 5;\n"
              "#X obj 10 40 list append 1;\n#X connect 0 0 3 0;\n#X connect 1 0 3 0;\n#X connect 2 0 3 1;\n")
        got = behaviour_reading(d, [("list append", "", 2)], c_src, {"pla": pd}, row.format(p="pla", c="exact"))
        checks.append((f"a two-word box (`list append 1`) is that object: its 3 cells covered (got {got!r})",
                       got == "3 of 3 cells of 1"))
    with tempfile.TemporaryDirectory() as d:
        # m_glob.c's `pd` receiver has methods; a `[pd sub]` box fed by a message covers none of them
        c_src = ('glob_pdobject = class_new(gensym("pd"), 0, 0, 0, 0, 0);\n'
                 'class_addmethod(glob_pdobject, (t_method)glob_dsp, gensym("dsp"), A_GIMME, 0);\n'
                 'class_addmethod(glob_pdobject, (t_method)glob_quit, gensym("quit"), A_DEFFLOAT, 0);\n'
                 'p = class_new(gensym("print"), 0, 0, 0, 0, 0);\nclass_addanything(p, h);\n')
        pd = ("#N canvas 0 0 400 300 12;\n#X msg 10 10 dsp 1;\n#N canvas 0 0 200 200 sub 0;\n"
              "#X obj 10 10 inlet;\n#X restore 10 40 pd sub;\n#X obj 10 70 print P;\n"
              "#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n")
        got = behaviour_reading(d, [("pd", "", 0), ("print", "", 1)], c_src, {"ppd": pd},
                                row.format(p="ppd", c="exact"))
        checks.append((f"`pd` contributes no cell (got {got!r})", got == "1 of 1 cells of 1"))
    with tempfile.TemporaryDirectory() as d:
        # a row whose only check is `compiles` covers nothing; an `exact` row's patch still counts
        c_src = ('p = class_new(gensym("print"), 0, 0, 0, 0, 0);\nclass_addanything(p, h);\n'
                 'b = class_new(gensym("bang"), 0, 0, 0, 0, 0);\nclass_addbang(b, h);\n')
        pc = "#N canvas 0 0 400 300 12;\n#X msg 10 10 foo;\n#X obj 10 40 print C;\n#X connect 0 0 1 0;\n"
        pe = "#N canvas 0 0 400 300 12;\n#X msg 10 10 bang;\n#X obj 10 40 bang;\n#X connect 0 0 1 0;\n"
        got = behaviour_reading(d, [("print", "", 1), ("bang", "", 1)], c_src, {"pco": pc, "pex": pe},
                                row.format(p="pco", c="compiles") + row.format(p="pex", c="exact"))
        checks.append((f"a row with only `compiles` checks covers nothing (got {got!r})",
                       got == "1 of 2 cells of 2"))
    bad = 0
    for name, ok in checks:
        print(("ok   " if ok else "FAIL ") + name)
        bad += not ok
    print(f"coverage self-test: {len(checks) - bad}/{len(checks)} passed")
    return not bad


if __name__ == "__main__":
    what, argv = sys.argv[1], sys.argv[2:]
    if what == "--self-test":
        sys.exit(0 if self_test() else 1)
    sys.exit(0 if {"behaviour": behaviour, "code": code, "covdiff": covdiff, "unit": unit,
                     "covsets": covsets}[what](argv) else 1)
