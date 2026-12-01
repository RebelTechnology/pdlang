#!/usr/bin/env python3
"""Where a Pd object lives in pdlang, in one screen.

    python3 ci/where.py <object> [<object> ...]     e.g.  lop~   tabwrite~   pipe   +~

For each object it prints:
  * status     its row in docs/STATUS.md and docs/OBJECTS.md (support level, parity);
  * source     the non-test Rust files that name it as a string ("lop~"), with the
               line numbers of the first matches (a `"lop~" =>` match arm first);
  * tests      the unit-test modules that mention it, with counts;
  * harness    its form inventory (harness/forms/<name>.md / .tsv), and how many
               rows of corpus.txt / corpus-negative.txt use a patch that contains
               the object, and how many patches of hvcc mode's expected refusals
               (tests/patches/hvrefused/) contain it;
  * docs       the docs/DESIGN-*.md and other docs that mention it, with counts.
It reads only; nothing is built. Use it before opening a module: it tells you
which file and which lines to `sed -n`.
"""
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
SRC = ROOT / "src"


def rel(p):
    return str(p.relative_to(ROOT))


def table_rows(path, obj):
    if not path.exists():
        return []
    pat = re.compile(r"`" + re.escape(obj) + r"`")
    return [ln.strip()[:170] for ln in path.read_text(errors="replace").splitlines()
            if ln.startswith("|") and pat.search(ln.split("|")[1] if ln.count("|") > 2 else "")]


def source_hits(obj):
    quoted = f'"{obj}"'
    arm = re.compile(re.escape(quoted) + r"\s*(\||=>)")
    src, tests = [], []
    for p in sorted(SRC.rglob("*.rs")):
        lines = p.read_text(errors="replace").splitlines()
        nums = [i + 1 for i, ln in enumerate(lines) if quoted in ln]
        if not nums:
            continue
        if p.name.endswith("_tests.rs") or p.name == "tests.rs":
            tests.append((len(nums), rel(p)))
            continue
        arms = [i + 1 for i, ln in enumerate(lines) if arm.search(ln)]
        first = arms[:3] + [n for n in nums if n not in arms][:max(0, 4 - len(arms[:3]))]
        src.append((len(nums), rel(p), sorted(first), bool(arms)))
    src.sort(key=lambda x: (not x[3], -x[0]))
    tests.sort(reverse=True)
    return src, tests


_pd_cache = {}


def patch_has(path, obj):
    if path not in _pd_cache:
        try:
            _pd_cache[path] = path.read_text(errors="replace")
        except OSError:
            _pd_cache[path] = ""
    return re.search(r"#X obj \d+ \d+ " + re.escape(obj) + r"[ ;\\,]", _pd_cache[path]) is not None


def corpus_counts(obj):
    out = []
    for name in ("corpus.txt", "corpus-negative.txt"):
        f = ROOT / "harness" / name
        if not f.exists():
            continue
        n = total = 0
        for ln in f.read_text(errors="replace").splitlines():
            ln = ln.strip()
            if not ln or ln.startswith("#"):
                continue
            total += 1
            first = ln.split()[0]
            p = pathlib.Path(first) if first.startswith("/") else ROOT / first
            if p.suffix == ".pd" and patch_has(p, obj):
                n += 1
        out.append(f"{name} {n}/{total}")
    # hvcc mode's expected refusals: the compliance suite's `refused` rows, one patch each (tests/cases/hvrefused.mk).
    refused = sorted((ROOT / "tests" / "patches" / "hvrefused").glob("*.pd"))
    if refused:
        n = sum(1 for p in refused if patch_has(p, obj))
        out.append(f"tests/patches/hvrefused {n}/{len(refused)}")
    return out


def doc_hits(obj):
    pat = re.compile(r"`" + re.escape(obj) + r"`|\[" + re.escape(obj) + r"\]")
    hits = []
    for p in sorted((ROOT / "docs").glob("*.md")):
        if p.name in ("BACKLOG-ARCHIVE.md",):
            continue
        n = len(pat.findall(p.read_text(errors="replace")))
        if n:
            hits.append((n, p.name))
    hits.sort(reverse=True)
    return hits


def forms_files(obj):
    base = obj.rstrip("~")
    names = {base, base.replace("~", "")}
    found = []
    for p in sorted((ROOT / "harness" / "forms").glob("*.md")):
        if p.stem in names:
            found.append(rel(p))
            tsv = p.with_suffix(".tsv")
            if tsv.exists():
                found.append(rel(tsv))
    if not found:  # e.g. `+~` -> binop_add.md: find it by its title line
        for p in sorted((ROOT / "harness" / "forms").glob("*.md")):
            head = p.read_text(errors="replace").split("\n", 1)[0]
            if f"`{obj}`" in head:
                found.append(rel(p))
    return found


def report(obj):
    print(f"== {obj}")
    rows = table_rows(ROOT / "docs" / "STATUS.md", obj) + table_rows(ROOT / "docs" / "OBJECTS.md", obj)
    for r in rows[:3] or ["(no docs/STATUS.md / OBJECTS.md row: not lowered, or listed under another name)"]:
        print(f"status   {r}")
    src, tests = source_hits(obj)
    for n, path, first, has_arm in src[:8]:
        print(f"source   {path}  {n}x  lines {','.join(map(str, first))}{'  (match arm)' if has_arm else ''}")
    if len(src) > 8:
        print(f"source   ... {len(src) - 8} more files")
    if not src:
        print(f'source   (no "{obj}" string in src)')
    if tests:
        shown = ", ".join(f"{p.rsplit('/', 1)[-1]} {n}" for n, p in tests[:6])
        print(f"tests    {shown}{f', +{len(tests) - 6} more' if len(tests) > 6 else ''}")
    ff = forms_files(obj)
    print(f"forms    {' '.join(ff) if ff else '(no form inventory)'}")
    print(f"corpus   {'; '.join(corpus_counts(obj))}  (rows whose patch contains [{obj}])")
    dh = doc_hits(obj)
    if dh:
        print(f"docs     {', '.join(f'{name} {n}' for n, name in dh[:6])}")


def main(argv):
    if not argv or argv[0] in ("-h", "--help"):
        sys.exit(__doc__)
    for obj in argv:
        report(obj)


if __name__ == "__main__":
    main(sys.argv[1:])
