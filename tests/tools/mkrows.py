#!/usr/bin/env python3
"""Prints cases/*.mk rows for the patches of a rows file, for moving a pd probe leg's rows into the suite.

    python3 tests/tools/mkrows.py ROWS COMMENTS [--after FILE]
        [--held libpd=LIST --held pdlang=LIST [--reasons FILE --deviations TSV --deviations-after ROW]] > OUT

ROWS lists one patch per line, as a path (`.../<patch>.pd` or `.../<patch>/<patch>.pd`) or a bare name; the rows come
out sorted by name. Each patch gets a row `<patch>-libpd <patch>-pdlang: golden/libpd/<patch>.out` with an `exact`
and a `trace` check (the pd legs' bar: inf dB and a line-exact trace in both pd modes). COMMENTS has one line per
prefix (the patch name's leading `p<digits>`), `<prefix><TAB><text>`; the text is printed before the prefix's first
row as `# <prefix>: <text>`, wrapped at 120 columns. A prefix with no comment line is an error (exit 2), as is a
comment line for a prefix no patch has. With --after, FILE is printed first, verbatim, then a blank line: the output
is then a whole `cases/<family>.mk` to copy over FILE.

With --held (both pd modes), a leg whose rows hold a dB per mode (`<patch> inf|<dB>` per line, `#` comments, as a
plibpd leg's baseline list): a patch held `inf` in a mode keeps `exact` there; one held at a finite dB gets `snr
<bar>`, the bar its dB rounded down to 0.01 (below --floor, 120 by default, is an error: the leg's floor). Every
row keeps `trace`. The two modes share one rule when their checks are equal, else each has its own. A patch missing
from a list is an error. With --reasons, the script also writes one `tests/deviations.tsv` line per `snr` target
into TSV, after the line of row --deviations-after (in place; the rest of TSV unchanged): `<patch>-<mode> snr
<reason> <reference>`, from the first line of FILE, `<mode or *><TAB><fnmatch glob of the patch><TAB><reason><TAB>
<reference>`, that matches the target; a target no line matches is an error.
"""
import argparse
import decimal
import fnmatch
import os
import re
import sys
import textwrap

WIDTH = 120
MODES = ("libpd", "pdlang")


def patch_name(line):
    base = os.path.basename(line.strip())
    return base[:-3] if base.endswith(".pd") else base


def read_held(path):
    held = {}
    for line in open(path):
        f = line.split("#", 1)[0].split()
        if len(f) >= 2:
            held[f[0]] = f[1]
    return held


def bar(db, floor):
    b = decimal.Decimal(db).quantize(decimal.Decimal("0.01"), rounding=decimal.ROUND_FLOOR)
    if b < floor:
        sys.exit(f"mkrows: held {db} dB is below the floor {floor}")
    return f"{b}"


def checks(name, mode, held, floor):
    if held is None:
        return ("exact $@ $^", "trace $@ $^")
    h = held[mode].get(name)
    if h is None:
        sys.exit(f"mkrows: {name}: not in the {mode} held list")
    first = "exact $@ $^" if h == "inf" else f"snr $@ $^ {bar(h, floor)}"
    return (first, "trace $@ $^")


def rules(name, held, floor):
    per = {m: checks(name, m, held, floor) for m in MODES}
    if per["libpd"] == per["pdlang"]:
        groups = [(MODES, per["libpd"])]
    else:
        groups = [((m,), per[m]) for m in MODES]
    text = []
    for modes, cs in groups:
        targets = " ".join(f"{name}-{m}" for m in modes)
        text.append(f"{targets}: golden/libpd/{name}.out\n" + "".join(f"\t{c}\n" for c in cs))
    snr = [m for m in MODES if per[m][0].startswith("snr ")]
    return "\n".join(text), snr


def read_reasons(path):
    out = []
    for n, line in enumerate(open(path), 1):
        line = line.rstrip("\n")
        if not line.strip():
            continue
        f = line.split("\t")
        if len(f) != 4 or f[0] not in MODES + ("*",) or not all(x.strip() for x in f):
            sys.exit(f"mkrows: {path}:{n}: want <mode or *><TAB><glob><TAB><reason><TAB><reference>")
        out.append(f)
    return out


def reason(reasons, name, mode):
    for m, glob, why, ref in reasons:
        if m in (mode, "*") and fnmatch.fnmatchcase(name, glob):
            return why, ref
    sys.exit(f"mkrows: {name}-{mode}: no reasons line matches")


def write_deviations(path, after, lines):
    with open(path) as f:
        old = f.read().splitlines(keepends=True)
    at = [i for i, l in enumerate(old) if l.split("\t", 1)[0] == after]
    if len(at) != 1:
        sys.exit(f"mkrows: {path}: want one line of row {after}, found {len(at)}")
    have = {tuple(l.split("\t")[:2]) for l in old}
    dup = [l for l in lines if tuple(l.split("\t")[:2]) in have]
    if dup:
        sys.exit(f"mkrows: {path} already has {dup[0].split(chr(9))[0]}")
    new = old[: at[0] + 1] + [l + "\n" for l in lines] + old[at[0] + 1 :]
    with open(path, "w") as f:
        f.write("".join(new))


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("rows")
    ap.add_argument("comments")
    ap.add_argument("--after")
    ap.add_argument("--held", action="append", default=[], metavar="MODE=LIST")
    ap.add_argument("--floor", default="120")
    ap.add_argument("--reasons")
    ap.add_argument("--deviations")
    ap.add_argument("--deviations-after")
    a = ap.parse_args()
    held = None
    if a.held:
        held = {}
        for h in a.held:
            m, sep, path = h.partition("=")
            if not sep or m not in MODES:
                sys.exit(f"mkrows: --held {h}: want libpd=LIST or pdlang=LIST")
            held[m] = read_held(path)
        if set(held) != set(MODES):
            sys.exit("mkrows: --held wants a list for both libpd and pdlang")
    if bool(a.reasons) != bool(a.deviations) or bool(a.deviations) != bool(a.deviations_after):
        sys.exit("mkrows: --reasons, --deviations and --deviations-after go together")
    if a.reasons and held is None:
        sys.exit("mkrows: --reasons needs --held")
    floor = decimal.Decimal(a.floor)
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
    reasons = read_reasons(a.reasons) if a.reasons else None
    out = []
    if a.after:
        with open(a.after) as f:
            out.append(f.read().rstrip("\n") + "\n\n")
    blocks = []
    devs = []
    for pre in sorted(groups, key=lambda p: int(p[1:])):
        lines = textwrap.wrap(f"{pre}: {comments[pre]}", WIDTH - 2, break_on_hyphens=False, break_long_words=False)
        rows = []
        for name in groups[pre]:
            text, snr = rules(name, held, floor)
            rows.append(text)
            for m in snr:
                if reasons is not None:
                    why, ref = reason(reasons, name, m)
                    devs.append(f"{name}-{m}\tsnr\t{why}\t{ref}")
        blocks.append("".join(f"# {l}\n" for l in lines) + "\n".join(rows))
    out.append("\n".join(blocks))
    if reasons is not None:
        write_deviations(a.deviations, a.deviations_after, devs)
    sys.stdout.write("".join(out))


if __name__ == "__main__":
    main()
