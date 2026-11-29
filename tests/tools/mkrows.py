#!/usr/bin/env python3
"""Prints cases/*.mk rows for the patches of a rows file, for moving a pd probe leg's rows into the suite.

    python3 tests/tools/mkrows.py ROWS COMMENTS [--after FILE] > OUT

ROWS lists one patch per line, as a path (`.../<patch>.pd` or `.../<patch>/<patch>.pd`) or a bare name; the rows come
out sorted by name. Each patch gets a row `<patch>-libpd <patch>-pdlang: golden/libpd/<patch>.out` with an `exact`
and a `trace` check (the pd legs' bar: inf dB and a line-exact trace in both pd modes). COMMENTS has one line per
prefix (the patch name's leading `p<digits>`), `<prefix><TAB><text>`; the text is printed before the prefix's first
row as `# <prefix>: <text>`, wrapped at 120 columns. A prefix with no comment line is an error (exit 2), as is a
comment line for a prefix no patch has. With --after, FILE is printed first, verbatim, then a blank line: the output
is then a whole `cases/<family>.mk` to copy over FILE.
"""
import argparse
import os
import re
import sys
import textwrap

WIDTH = 120


def patch_name(line):
    base = os.path.basename(line.strip())
    return base[:-3] if base.endswith(".pd") else base


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("rows")
    ap.add_argument("comments")
    ap.add_argument("--after")
    a = ap.parse_args()
    names = sorted({patch_name(l) for l in open(a.rows) if l.strip()})
    comments = {}
    for n, line in enumerate(open(a.comments), 1):
        line = line.rstrip("\n")
        if not line.strip():
            continue
        pre, sep, text = line.partition("\t")
        if not sep or not re.fullmatch(r"p\d+", pre) or not text.strip():
            sys.exit(f"mkrows: {a.comments}:{n}: want <prefix><TAB><text>")
        comments[pre] = text.strip()
    groups = {}
    for name in names:
        m = re.match(r"p\d+", name)
        if not m:
            sys.exit(f"mkrows: {name}: no p<digits> prefix")
        groups.setdefault(m.group(0), []).append(name)
    missing = sorted(set(groups) - set(comments))
    extra = sorted(set(comments) - set(groups))
    if missing or extra:
        print(f"mkrows: prefixes without a comment: {missing}; comments without a patch: {extra}", file=sys.stderr)
        sys.exit(2)
    out = []
    if a.after:
        with open(a.after) as f:
            out.append(f.read().rstrip("\n") + "\n\n")
    blocks = []
    for pre in sorted(groups, key=lambda p: int(p[1:])):
        lines = textwrap.wrap(f"{pre}: {comments[pre]}", WIDTH - 2, break_on_hyphens=False, break_long_words=False)
        rows = [
            f"{name}-libpd {name}-pdlang: golden/libpd/{name}.out\n\texact $@ $^\n\ttrace $@ $^\n" for name in groups[pre]
        ]
        blocks.append("".join(f"# {l}\n" for l in lines) + "\n".join(rows))
    out.append("\n".join(blocks))
    sys.stdout.write("".join(out))


if __name__ == "__main__":
    main()
