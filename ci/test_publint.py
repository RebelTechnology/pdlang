#!/usr/bin/env python3
"""Self-test of ci/publint.py.

Builds a small tree in a temporary directory (under $SCRATCH_DIR when set, never in the worktree), checks that the
clean tree passes, then plants one text at a time in a copy: each FAIL case must fail on that file with the
expected category and token, each PASS case must pass. Then the rules and the KNOWN file: a listed rule skips its
finding, a rule that skips nothing exits 2, a matching KNOWN line is counted and passes, a stale one prints its
information line and exits 0, and `--print-known` prints the findings as KNOWN lines. Exit 0 when every case holds,
1 otherwise.
"""

import contextlib
import io
import os
import shutil
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import publint  # noqa: E402

TREE = {
    "AGENTS.md": "# Agents\n",
    "README.md": "# The project\n",
    "docs/a.md": "# A design\n",
    "ci/README.md": "# The gates\n",
    "ci/tool.py": '#!/usr/bin/env python3\n"""A tool."""\nX = "ok"\n',
    "ci/run.sh": "#!/bin/sh\n# Runs the tiers.\necho ok\n",
    "crates/c/src/a.rs": "//! A module.\npub fn a() -> u32 { 1 }\n",
    "crates/c/src/data_tests.rs": "// The filter's inputs.\nconst A: &str = \"ok\";\n",
    "harness/tool.py": '"""A harness tool."""\nX = "ok"\n',
    "harness/testdata/keep/y.txt": "# A kept input.\n1 2 3\n",
    "harness/testdata/keep/p.pd": "#N canvas 0 0 100 100 12;\n",
}

LOOP_TERMS = ["cycle 12", "Worker 2", "issue123", ".10km/evidence", "pdlang-tools/"]

# (file, appended text, category, token): each must fail with exactly that finding.
FAIL = [
    ("docs/a.md", "Built at 1a2b3c4d.\n", "hash", "1a2b3c4d"),
    ("crates/c/src/a.rs", "// measured at 1a2b3c4d\n", "hash", "1a2b3c4d"),
    ("docs/a.md", "The input `harness/testdata/gone/y.txt`.\n", "rmpath", "harness/testdata/gone/y.txt"),
    ("crates/c/src/a.rs", "// reads harness/testdata/gone/y.txt\n", "rmpath", "harness/testdata/gone/y.txt"),
    ("harness/testdata/keep/y.txt", "# made in cycle 12\n", "loop", "cycle 12"),
]
for t in LOOP_TERMS:
    tok = ".10km" if t.startswith(".10km") else t
    FAIL += [
        ("docs/a.md", f"Written by {t} here.\n", "loop", tok),
        ("crates/c/src/a.rs", f"// see {t} here\n", "loop", tok),
        ("harness/tool.py", f'Y = "see {t} here"\n', "loop", tok),
    ]

# (file, appended text): each must pass.
PASS = [
    ("docs/a.md", "Pd's source at f009fd8d.\n"),
    ("crates/c/src/a.rs", "// Pd's src/d_osc.c at f009fd8d\n"),
    ("docs/a.md", "The input `harness/testdata/keep/y.txt`.\n"),
    ("docs/a.md", "The rows `harness/baselines/plibpd-<mode>.json`.\n"),
    ("docs/a.md", "A 50% duty cycle, 12 cycles per sample.\n"),
    ("crates/c/src/a.rs", "// the seed 0xDD21C0EB, a 50% duty cycle\n"),
    ("docs/a.md", "The abstraction d84dacab.pd and the golden `hvcc-f1024000-info`.\n"),
    ("harness/testdata/keep/y.txt", "cycle 12 is a data row\n"),
    ("harness/testdata/keep/p.pd", "#X obj 20 20 print w0-hit;\n"),
    ("crates/c/src/a.rs", "pub fn hash() -> &'static str { \"1a2b3c4d\" }\n"),
]
for t in LOOP_TERMS:
    PASS += [
        ("ci/README.md", f"Written by {t} here.\n"),
        ("ci/tool.py", f'Y = "see {t} here"  # {t}\n'),
        ("AGENTS.md", f"Written by {t} here.\n"),
    ]

RULE = ("crates/c/src/data_tests.rs", "loop", r"cycle \d+", "the filter's test inputs")


def build(base, edits=()):
    root = tempfile.mkdtemp(dir=base)
    for rel, text in TREE.items():
        os.makedirs(os.path.join(root, os.path.dirname(rel)), exist_ok=True)
        with open(os.path.join(root, rel), "w", encoding="utf-8") as fh:
            fh.write(text)
    for rel, text in edits:
        with open(os.path.join(root, rel), "a", encoding="utf-8") as fh:
            fh.write(text)
    return root


def lint(root, rules=(), args=()):
    publint.RULES = list(rules)
    buf = io.StringIO()
    with contextlib.redirect_stdout(buf), contextlib.redirect_stderr(buf):
        rc = publint.main(["--root", root, *args])
    return rc, buf.getvalue()


def main():
    base = tempfile.mkdtemp(prefix="test_publint_", dir=os.environ.get("SCRATCH_DIR") or None)
    bad = []

    def check(name, ok, out):
        if not ok:
            bad.append(f"{name}\n{out}")

    try:
        rc, out = lint(build(base))
        check("clean tree passes", rc == 0 and "hits=0" in out, out)
        for rel, text, cat, tok in FAIL:
            rc, out = lint(build(base, [(rel, text)]))
            lines = [ln for ln in out.splitlines() if not ln.startswith("publint:")]
            want = f": {cat}: {tok}: "
            check(f"FAIL {rel} {text!r}", rc == 1 and len(lines) == 1 and lines[0].startswith(rel + ":")
                  and want in lines[0], out)
        for rel, text in PASS:
            rc, out = lint(build(base, [(rel, text)]))
            check(f"PASS {rel} {text!r}", rc == 0 and "hits=0" in out, out)

        planted = build(base, [("crates/c/src/data_tests.rs", 'const B: &str = "x (cycle 53) y";\n')])
        rc, out = lint(planted)
        check("an unlisted data token fails", rc == 1 and ": loop: cycle 53: " in out, out)
        rc, out = lint(planted, [RULE])
        check("a listed rule skips its finding", rc == 0 and "hits=0" in out, out)
        rc, out = lint(build(base), [RULE])
        check("a rule that skips nothing exits 2", rc == 2 and "stale rule" in out, out)

        tree = build(base, [("docs/a.md", "Written in cycle 12.\n")])
        rc, out = lint(tree, args=["--print-known"])
        check("--print-known prints the KNOWN line", rc == 0 and out == "docs/a.md\tloop\tcycle 12\n", out)
        known = os.path.join(tree, "ci", "publint-known.txt")
        with open(known, "w", encoding="utf-8") as fh:
            fh.write(out)
        rc, out = lint(tree)
        check("a matching KNOWN line passes", rc == 0 and "hits=0 known=1 stale=0" in out, out)
        shutil.copy(known, os.path.join(base, "known.txt"))
        clean = build(base)
        os.makedirs(os.path.join(clean, "ci"), exist_ok=True)
        shutil.copy(os.path.join(base, "known.txt"), os.path.join(clean, "ci", "publint-known.txt"))
        rc, out = lint(clean)
        check("a stale KNOWN line informs and exits 0", rc == 0 and "stale known" in out
              and "hits=0 known=0 stale=1" in out, out)
        rc, out = lint(clean, args=["--known", os.path.join(base, "none.txt")])
        check("--known names another file", rc == 0 and "stale=0" in out, out)
    finally:
        shutil.rmtree(base, ignore_errors=True)
    for b in bad:
        print(f"test_publint: FAILED: {b}")
    n = len(FAIL) + len(PASS) + 8
    print(f"test_publint: {n - len(bad)}/{n} cases hold")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
