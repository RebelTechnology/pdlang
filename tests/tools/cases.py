"""Reads tests/cases.mk: rows of the form

    <row>: <output.out> [<golden.out>]
    <TAB><check> $@ $^ [args ...]
    ...

-> [(row, [prerequisites], [(check, [args], line number)])]. A line that is not in this form is an error.
"""
import re

ROW = re.compile(r"^([^#\s:]+):((?:\s+\S+)*)\s*$")
CHECK = re.compile(r"^\t(\S+) \$@ \$\^((?: \S+)*)\s*$")


def read(path):
    rows, errors = [], []
    for n, line in enumerate(open(path), 1):
        line = line.rstrip("\n")
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        m = ROW.match(line)
        if m:
            rows.append((m.group(1), m.group(2).split(), []))
            continue
        m = CHECK.match(line)
        if m and rows:
            rows[-1][2].append((m.group(1), m.group(2).split(), n))
            continue
        errors.append(f"{path}:{n}: not a row or a check line: {line!r}")
    return rows, errors
