#!/usr/bin/env python3
"""Self-test of ci/hostpathlint.py.

Builds a small tree in a temporary directory (under $SCRATCH_DIR when set, never in the worktree): the docs'
placeholders, a binary file and a linked worktree's `.git` file holding a home path, and a pruned folder holding
one, must pass; then each planted home path (in a text file, in a symbolic link's target) must fail, naming its file
and line. The planted paths are built from parts so this file holds none. Exit 0 when every case holds, 1 otherwise.
"""

import contextlib
import io
import os
import shutil
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import hostpathlint  # noqa: E402

HOME = "/" + "home"
LOCAL = "/" + "local" + HOME
USERS = "/" + "Users"

CLEAN = {
    "docs/a.md": (
        f"a path such as {HOME}/u, {'/a' + HOME}/u/x or {HOME}/... works\n"
        f"cd \"{HOME}/u\" '{HOME}/u' `{HOME}/u` {HOME}/... {USERS}/u\t{HOME}/u\n"
    ),
    "ci/run.sh": "#!/bin/sh\necho /inputs/hvcc\n",
    ".git": f"gitdir: {LOCAL}/someone/repo/.git/worktrees/x\n",
    "target/debug/x.txt": f"{HOME}/someone/x\n",
    "tests/golden/g.txt": f"{HOME}/someone/x\n",
}
BINARY = ("tests/data.bin", f"\0{HOME}/someone/x".encode())

# (file, text appended, the line the finding names, the path printed)
PLANTED = [
    ("docs/a.md", f"see {HOME}/user/x\n", 3, f"{HOME}/user/"),
    ("ci/run.sh", f"W={LOCAL}/a/b\n", 3, f"{LOCAL}/a"),
    ("tests/tools/h.py", f"P = '{USERS}/someone/x'\n", 1, f"{USERS}/someone/"),
    # A name with no slash after it: at the line end, before a quote, a backquote or whitespace.
    ("ci/run.sh", f"cd {HOME}/somebody\n", 3, f"{HOME}/somebody"),
    ("tests/tools/h.py", f'P = "{HOME}/somebody"\n', 1, f"{HOME}/somebody"),
    ("tests/tools/h.py", f"P = '{USERS}/somebody'\n", 1, f"{USERS}/somebody"),
    ("docs/b.md", f"run `ls {HOME}/somebody`\n", 1, f"{HOME}/somebody"),
    ("docs/b.md", f"in {USERS}/somebody now\n", 1, f"{USERS}/somebody"),
    ("docs/b.md", f"in {HOME}/somebody\tnow\n", 1, f"{HOME}/somebody"),
    ("docs/b.md", f"from {USERS}/somebody\n", 1, f"{USERS}/somebody"),
]


def make_tree(base):
    for rel, text in CLEAN.items():
        path = os.path.join(base, rel)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8") as fh:
            fh.write(text)
    path = os.path.join(base, BINARY[0])
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as fh:
        fh.write(BINARY[1])


def lint(root):
    out = io.StringIO()
    hits = hostpathlint.run(root, out)
    return hits, out.getvalue()


def exit_code(argv):
    """hostpathlint's exit code on argv, its output dropped."""
    with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
        return hostpathlint.main(argv)


def main():
    base = os.environ.get("SCRATCH_DIR") or None
    if base:
        os.makedirs(base, exist_ok=True)
    work = tempfile.mkdtemp(prefix="hostpathlint_test_", dir=base)
    bad = 0
    try:
        root = os.path.join(work, "clean")
        make_tree(root)
        hits, out = lint(root)
        if hits != 0 or "hits=0" not in out:
            print(f"test_hostpathlint: the clean tree fails:\n{out}", file=sys.stderr)
            bad += 1
        if exit_code(["--root", root]) != 0:
            print("test_hostpathlint: main exits non-zero on the clean tree", file=sys.stderr)
            bad += 1
        for rel, text, ln, found in PLANTED:
            root = os.path.join(work, "case")
            shutil.rmtree(root, ignore_errors=True)
            make_tree(root)
            path = os.path.join(root, rel)
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path, "a", encoding="utf-8") as fh:
                fh.write(text)
            hits, out = lint(root)
            want = f"{rel}:{ln}: {found}"
            if hits != 1 or want not in out.splitlines():
                print(f"test_hostpathlint: {rel}: want one finding `{want}`, got:\n{out}", file=sys.stderr)
                bad += 1
        root = os.path.join(work, "link")
        make_tree(root)
        os.symlink(f"{HOME}/someone/cache/g.wav", os.path.join(root, "tests/l.wav"))
        hits, out = lint(root)
        if hits != 1 or f"tests/l.wav:1: {HOME}/someone/" not in out.splitlines():
            print(f"test_hostpathlint: a link to a home path: want one finding, got:\n{out}", file=sys.stderr)
            bad += 1
        if exit_code(["--root", root]) != 1:
            print("test_hostpathlint: main does not exit 1 on a finding", file=sys.stderr)
            bad += 1
        if exit_code(["--bogus"]) != 2:
            print("test_hostpathlint: a bad argument does not exit 2", file=sys.stderr)
            bad += 1
    finally:
        shutil.rmtree(work, ignore_errors=True)
    if bad:
        print(f"test_hostpathlint: {bad} case(s) failed", file=sys.stderr)
        return 1
    print("test_hostpathlint: OK")
    return 0


if __name__ == "__main__":
    sys.exit(main())
