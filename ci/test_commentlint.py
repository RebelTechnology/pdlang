#!/usr/bin/env python3
"""Self-test of ci/commentlint.py.

Builds a small tree in a temporary directory (under $SCRATCH_DIR when set, never in the worktree), checks that the
clean tree passes, then plants one rejected comment at a time in a copy and checks that the lint fails on that
file and line with the expected category; and plants accepted text (a CPU name, a bracketed quote label, a string
literal, a label the LABELS table gives the file, a rejected comment in a skipped file) and checks that it passes.
Exit 0 when every case holds, 1 otherwise.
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
}

# (file, appended text, line of the finding, category): each must fail.
FAIL = [
    ("crates/pdlang-codegen/src/lower/osc.rs", "// cycle 12 added this\n", 3, "cycle"),
    ("ci/tool.py", 'def g():\n    """Worker 3 wrote this."""\n    return 2\n', 9, "task"),
    ("ci/run.sh", "# see PLAN.md\n", 4, "doc"),
    ("examples/host.c", "/* the D105 rule */\n", 3, "id"),
]

# (file, appended text): each must pass.
PASS = [
    ("crates/pdlang-codegen/src/lower/osc.rs", "// Cortex-M4 has a single-precision FPU.\n"),
    ("crates/pdlang-codegen/src/lower/osc.rs", "// hvcc's rule [D2] as quoted.\n"),
    ("crates/pdlang-codegen/src/lower/osc.rs", 'pub fn s() -> &\'static str { "cycle 3" }\n'),
    ("crates/pdlang-front/src/pdtree.rs", "// Defect D2 of the parser design.\n"),
    ("tests/oracle/render.c", "/* cycle 12 */\n"),
    ("tests/cases/osc.mk", "# cycle 12\n"),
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


def main():
    work = tempfile.mkdtemp(prefix="test_commentlint_", dir=os.environ.get("SCRATCH_DIR") or None)
    bad = 0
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
    finally:
        shutil.rmtree(work, ignore_errors=True)
    print(f"test_commentlint: cases={1 + len(FAIL) + len(PASS)} failed={bad}")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
