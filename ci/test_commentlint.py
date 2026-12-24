#!/usr/bin/env python3
"""Self-test of ci/commentlint.py.

Builds a small tree in a temporary directory (under $SCRATCH_DIR when set, never in the worktree), checks that the
clean tree passes, then plants one rejected comment at a time in a copy and checks that the lint fails on that
file and line with the expected category; and plants accepted text (a CPU name, a bracketed quote label, a string
literal, a label the LABELS table gives the file, a rejected comment in a skipped file or inside a FUNC_SKIP
definition) and checks that it passes. The fake tree has its own FUNC_SKIP list (the real one is empty); with it, a rejected comment in an unlisted function of a listed file fails, and a listed name or file
missing from the tree exits 2. Exit 0 when every case holds, 1 otherwise.
"""

import io
import os
import shutil
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import commentlint  # noqa: E402

TREE = {
    "crates/pdlang-front/src/pdtree.rs": (
        "//! The tree builder.\n"
        "/// Builds the tree.\n"
        "pub fn tree(s: &str) -> usize { s.len() }\n"
    ),
    "crates/pdlang-codegen/src/lower/osc.rs": "// An oscillator.\npub fn osc() -> f32 { 0.0 }\n",
    "src/lib.rs": "pub mod a;\n",
    "ci/run.sh": "#!/bin/sh\n# Runs the tiers.\necho ok\n",
    "ci/tool.py": '#!/usr/bin/env python3\n"""A tool."""\n\n\ndef f():\n    """Returns one."""\n    return 1\n',
    "examples/host.c": "/* A host. */\nint main(void) { return 0; }\n",
    "tests/rules.mk": "# The suite's rules.\nall:\n",
    "tests/oracle/render.c": "/* The oracle. */\n",
    "tests/cases/osc.mk": "# The osc rows.\n",
    "tests/tools/keyed.py": (
        '"""Keyed helpers."""\n'
        "import functools\n"
        "\n"
        "\n"
        "@functools.lru_cache\n"
        "def kept(x):\n"
        '    """Returns x."""\n'
        "    return x\n"
        "\n"
        "\n"
        "def free(x):\n"
        "    return x\n"
        "\n"
        "\n"
        "class Kept:\n"
        "    pass\n"
    ),
}

# The fake tree's FUNC_SKIP: `kept` and `Kept` of tests/tools/keyed.py, never `free`.
FUNC_SKIP = [("tests/tools/keyed.py", ["kept", "Kept"], "keyed in the fake tree")]

# (file, old text, new text, line of the finding or None): the old text replaced once; each must give exactly that
# finding (None: no finding).
EDITS = [
    ("tests/tools/keyed.py", "@functools.lru_cache\n", "@functools.lru_cache  # cycle 12\n", None),
    ("tests/tools/keyed.py", "    return x\n\n\ndef free", "    # Worker 3 wrote this\n    return x\n\n\ndef free", None),
    ("tests/tools/keyed.py", "    pass\n", "    # see PLAN.md\n    pass\n", None),
    ("tests/tools/keyed.py", "def free(x):\n", "def free(x):\n    # Worker 3 wrote this\n", 12),
    ("tests/tools/keyed.py", "import functools\n", "import functools  # Worker 3 wrote this\n", 2),
]

# (file, appended text, line of the finding, category): each must fail.
FAIL = [
    ("crates/pdlang-codegen/src/lower/osc.rs", "// cycle 12 added this\n", 3, "cycle"),
    ("ci/tool.py", 'def g():\n    """Worker 3 wrote this."""\n    return 2\n', 9, "task"),
    ("ci/run.sh", "# see PLAN.md\n", 4, "doc"),
    ("examples/host.c", "/* the D105 rule */\n", 3, "id"),
    ("tests/oracle/render.c", "/* cycle 12 */\n", 2, "cycle"),
    ("tests/cases/osc.mk", "# cycle 12\n", 2, "cycle"),
]

# (file, appended text): each must pass.
PASS = [
    ("crates/pdlang-codegen/src/lower/osc.rs", "// Cortex-M4 has a single-precision FPU.\n"),
    ("crates/pdlang-codegen/src/lower/osc.rs", "// hvcc's rule [D2] as quoted.\n"),
    ("crates/pdlang-codegen/src/lower/osc.rs", 'pub fn s() -> &\'static str { "cycle 3" }\n'),
    ("crates/pdlang-front/src/pdtree.rs", "// Defect D2 of the parser design.\n"),
]


def make_tree(base):
    for rel, text in TREE.items():
        path = os.path.join(base, rel)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8") as fh:
            fh.write(text)


def lint(root):
    out = io.StringIO()
    hard = commentlint.run(root, commentlint.SCOPE, out)
    return hard, out.getvalue()


def planted(work, rel, text):
    """A fresh copy of the clean tree with text appended to rel; returns its root."""
    root = os.path.join(work, "case")
    shutil.rmtree(root, ignore_errors=True)
    make_tree(root)
    with open(os.path.join(root, rel), "a", encoding="utf-8") as fh:
        fh.write(text)
    return root


def edited(work, rel, old, new):
    """A fresh copy of the clean tree with the first `old` of rel replaced by `new`; returns its root."""
    root = planted(work, rel, "")
    path = os.path.join(root, rel)
    with open(path, encoding="utf-8") as fh:
        src = fh.read()
    if old not in src:
        raise SystemExit(f"test_commentlint: {old!r} not in {rel}")
    with open(path, "w", encoding="utf-8") as fh:
        fh.write(src.replace(old, new, 1))
    return root


def exit_code(root):
    """commentlint's exit code on root's default scope, its stderr dropped."""
    err, sys.stderr = sys.stderr, io.StringIO()
    try:
        return commentlint.main(["--root", root])
    finally:
        sys.stderr = err


def main():
    commentlint.FUNC_SKIP = FUNC_SKIP
    work = tempfile.mkdtemp(prefix="test_commentlint_", dir=os.environ.get("SCRATCH_DIR") or None)
    bad = 0
    ncases = 1 + len(FAIL) + len(PASS) + len(EDITS) + 2
    try:
        clean = os.path.join(work, "clean")
        make_tree(clean)
        hard, out = lint(clean)
        if hard:
            print(f"FAIL clean tree: hard={hard}\n{out}")
            bad += 1
        for rel, text, line, cat in FAIL:
            hard, out = lint(planted(work, rel, text))
            want = f"{rel}:{line}: {cat}: "
            if hard != 1 or want not in out:
                print(f"FAIL planted {text.strip()!r} in {rel}: want one `{want}` finding, got hard={hard}\n{out}")
                bad += 1
            else:
                print(f"ok   fails: {rel}: {text.strip()!r} -> {cat}")
        for rel, text in PASS:
            hard, out = lint(planted(work, rel, text))
            if hard:
                print(f"FAIL planted {text.strip()!r} in {rel}: want no finding, got hard={hard}\n{out}")
                bad += 1
            else:
                print(f"ok   passes: {rel}: {text.strip()!r}")
        for rel, old, new, line in EDITS:
            hard, out = lint(edited(work, rel, old, new))
            what = "no finding" if line is None else f"one `{rel}:{line}: ` finding"
            if (line is None and hard) or (line is not None and (hard != 1 or f"{rel}:{line}: " not in out)):
                print(f"FAIL edited {new.strip()!r} in {rel}: want {what}, got hard={hard}\n{out}")
                bad += 1
            else:
                print(f"ok   {what}: {rel}: {new.strip()!r}")
        for what, gone in (("a listed name gone", False), ("a listed file gone", True)):
            root = edited(work, "tests/tools/keyed.py", "class Kept:", "class Renamed:")
            if gone:
                os.remove(os.path.join(root, "tests/tools/keyed.py"))
            rc = exit_code(root)
            if rc != 2:
                print(f"FAIL {what}: want exit 2, got {rc}")
                bad += 1
            else:
                print(f"ok   exit 2: {what}")
    finally:
        shutil.rmtree(work, ignore_errors=True)
    print(f"test_commentlint: cases={ncases} failed={bad}")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
