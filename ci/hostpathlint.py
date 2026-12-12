#!/usr/bin/env python3
"""Host path lint: no file in the tree names a machine's home directory.

    python3 ci/hostpathlint.py [--root DIR]

Walks the whole tree under DIR (default: the repository root) without git, as ci/commentlint.py does (git inside
the container cannot read a linked worktree's metadata), pruning `.git` (a folder, or a linked worktree's `.git`
file), `target`, `__pycache__` by name and `tests/build`, `tests/golden` by path. Reads each file as text, skipping
one that holds a NUL byte; a symbolic link is not followed, its target text is checked instead. A finding is an
absolute host home path:

  /home/<x> under /local    any name x
  /home/<name>       a name of two or more characters starting with a letter, digit or `_`, followed by a
                     slash, a quote, a backquote, whitespace or the end of the line
  /Users/<name>      the same

so the one-letter and elided placeholders the docs use (`/home/u`, `/a/home/u/...`, `/home/...`) pass. Each finding
prints `<file>:<line>: <path>`; then a summary line `hostpathlint: files=<n> hits=<h>`. Exit 0 iff h=0, 1 otherwise,
2 on a bad argument. Inside the container the inputs are mounted under `/inputs` (ci/container.sh), and every other
path is named relative to the tree or through a variable, so a home path in a file is a leak of one machine's layout.
"""

import os
import re
import sys

PRUNE = {".git", "target", "__pycache__"}
PRUNE_PATHS = {"tests/build", "tests/golden"}

NAME = r"[A-Za-z0-9_][A-Za-z0-9._-]"
# Spelt in two parts so that this file holds no such path itself.
LOCAL = "/local"
END = r"(?:/|(?=[\"'`\s]|$))"
HOST_PATH = re.compile(rf"{LOCAL}/home/{NAME}*|/home/{NAME}+{END}|/Users/{NAME}+{END}")


def files_under(root):
    for dp, dns, fns in os.walk(root):
        rel_dp = os.path.relpath(dp, root).replace(os.sep, "/")
        rel = (lambda n: n) if rel_dp == "." else (lambda n: f"{rel_dp}/{n}")
        dns[:] = sorted(d for d in dns if d not in PRUNE and rel(d) not in PRUNE_PATHS)
        for f in sorted(fns):
            if f not in PRUNE:
                yield rel(f)


def text_of(path):
    """The file's text, a symbolic link's target text, or None for a binary or unreadable file."""
    try:
        if os.path.islink(path):
            return os.readlink(path)
        with open(path, "rb") as fh:
            data = fh.read()
    except OSError:
        return None
    if b"\0" in data:
        return None
    return data.decode("utf-8", errors="replace")


def run(root, out=None):
    """Print each finding under root and the summary to out (default: stdout); return the number of findings."""
    out = out or sys.stdout
    nf = hits = 0
    for rel in files_under(root):
        text = text_of(os.path.join(root, rel))
        if text is None:
            continue
        nf += 1
        for ln, line in enumerate(text.splitlines(), 1):
            for m in HOST_PATH.finditer(line):
                hits += 1
                print(f"{rel}:{ln}: {m.group(0)}", file=out)
    print(f"hostpathlint: files={nf} hits={hits}", file=out)
    return hits


def main(argv):
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    it = iter(argv)
    for a in it:
        if a == "--root":
            root = next(it, None)
            if root is None:
                print("hostpathlint: --root needs a directory", file=sys.stderr)
                return 2
        else:
            print(__doc__, file=sys.stderr)
            return 2
    if not os.path.isdir(root):
        print(f"hostpathlint: {root}: not a directory", file=sys.stderr)
        return 2
    return 0 if run(root) == 0 else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
