"""Reads the row files tests/cases/*.mk. A row is

    <patch>-<mode> [<patch>-<mode> ...]: [<golden.out>]
    <TAB><check> $@ $^ [args ...]
    ...

and applies its checks to each target. read() -> ([(target, [prerequisites], [(check, [args], file:line)])], errors);
the prerequisites start with <target>.out, which rules.mk adds. A line in no such form is an error.

derived_rows(rows) -> the rows no row file writes, which the suite derives from the hvcc-golden rows: each `<patch>-hvcc`
row judged against golden/hvcc/<patch>.out also runs as `<patch>-hvcc-wasm32` (pdlang's wasm32 build of the patch,
run under wasmtime, with the row's own checks against the same golden) and `<patch>-hvcc-thumbv7em` (pdlang's
thumbv7em build, linked with the suite's host, never run: the one check `link`). Each derived row keeps the file:line
of the row it comes from. read(paths, derived=True) returns them after the rows of the files.

A check argument naming a golden (`golden/libpd/<patch>.out` or `golden/hvcc/<patch>.out`, after `$^`) is a second
golden of its row, the one that check compares with (`trace-differs` on a negative row): goldens() lists it with the
row's own, and the rules derived.mk holds give the row an order-only prerequisite on it (it is made before the
checks run, and stays out of `$^`). arg_goldens(checks) -> those arguments.

matching(rows, patterns) keeps the rows whose target matches one of the space-separated shell patterns in
`patterns` (fnmatch: `*`, `?`, `[...]`; make's `%` is read as `*`, so `p301%` and `p301*` are one pattern).

Command line (for rules.mk): cases.py --rows|--goldens|--derived-mk [--match PATTERNS] FILE...: the rows' targets
(the derived rows' too), the goldens they name, or the make rules of the derived rows (rules.mk includes them), of
the matching rows only with --match.
"""
import fnmatch
import re
import shlex
import sys

ROW = re.compile(r"^([^#\s:][^:]*):((?:\s+\S+)*)\s*$")
CHECK = re.compile(r"^\t(\S+) \$@ \$\^(.*)$")
# The derived rows' suffixes, after the -hvcc of the row they come from.
WASM32, THUMBV7EM = "-wasm32", "-thumbv7em"


def read(paths, derived=False):
    rows, errors = [], []
    for path in paths:
        group = None
        for n, line in enumerate(open(path), 1):
            line = line.rstrip("\n")
            if not line.strip() or line.lstrip().startswith("#"):
                continue
            m = ROW.match(line)
            if m:
                targets, pre = m.group(1).split(), m.group(2).split()
                group = [(t, [f"{t}.out", *pre], []) for t in targets]
                rows.extend(group)
                continue
            m = CHECK.match(line)
            if m and group:
                for _, _, checks in group:
                    checks.append((m.group(1), shlex.split(m.group(2)), f"{path}:{n}"))
                continue
            errors.append(f"{path}:{n}: not a row or a check line: {line!r}")
    if derived:
        rows.extend(derived_rows(rows))
    return rows, errors


def derived_rows(rows):
    out = []
    for row, pre, checks in rows:
        if not row.endswith("-hvcc") or f"golden/hvcc/{row[:-len('-hvcc')]}.out" not in pre[1:]:
            continue
        where = checks[0][2] if checks else "?"
        out.append((row + WASM32, [row + WASM32 + ".out", *pre[1:]], list(checks)))
        out.append((row + THUMBV7EM, [row + THUMBV7EM + ".out"], [("link", [], where)]))
    return out


def arg_goldens(checks):
    return [a for _, args, _ in checks for a in args if a.startswith("golden/") and a.endswith(".out")]


def goldens(rows):
    return sorted({p for _, pre, checks in rows for p in pre[1:] + arg_goldens(checks) if p.startswith("golden/")})


def matching(rows, patterns):
    pats = [p.replace("%", "*") for p in patterns.split()]
    return [r for r in rows if any(fnmatch.fnmatchcase(r[0], p) for p in pats)]


def make_rules(rows, others=()):
    """The derived rows as row-file text: `<row>: [<golden>]` and a `<check> $@ $^ [args]` line per check; then, for
    each row of `rows` and `others` whose checks name a golden (arg_goldens), `<row>: | <golden>...`."""
    lines = []
    for row, pre, checks in rows:
        lines.append(f"{row}:{''.join(' ' + p for p in pre[1:])}")
        lines.extend(f"\t{c} $@ $^{''.join(' ' + shlex.quote(a) for a in args)}" for c, args, _ in checks)
    for row, _, checks in [*others, *rows]:
        if arg_goldens(checks):
            lines.append(f"{row}: | {' '.join(sorted(set(arg_goldens(checks))))}")
    return "\n".join(lines) + "\n"


if __name__ == "__main__":
    args = sys.argv[2:]
    match = None
    if args[:1] == ["--match"]:
        match, args = args[1], args[2:]
    rows, _ = read(args, derived=True)
    written = read(args)[0]
    if sys.argv[1] == "--derived-mk":
        rows = derived_rows(written)
    if match is not None:
        rows = matching(rows, match)
    if sys.argv[1] == "--rows":
        print(" ".join(r for r, _, _ in rows))
    elif sys.argv[1] == "--derived-mk":
        sys.stdout.write(make_rules(rows, written))
    else:
        print(" ".join(goldens(rows)))
