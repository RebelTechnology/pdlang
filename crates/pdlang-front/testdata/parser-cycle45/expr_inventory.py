#!/usr/bin/env python3
"""cycle 45 (w2-parser): measured inventory of the `expr` / `expr~` / `fexpr~` boxes in
manifest.tsv (the expression-language half of DESIGN-parser §3), plus the `$N`-prefix
hazard of hvcc's `str.replace` substitution (DESIGN-parser §2.4).

Usage: expr_inventory.py [manifest.tsv]  -> prints the report (committed as expr_inventory.txt)
"""
import re
import sys
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from inventory import pd_lex, records_of  # noqa: E402

FEATURES = [
    ("op ||", r"\|\|"), ("op &&", r"&&"), ("op | (bitor)", r"(?<!\|)\|(?!\|)"),
    ("op ^", r"\^"), ("op & (bitand)", r"(?<!&)&(?!&)"), ("op == !=", r"==|!="),
    ("op <= >=", r"<=|>="), ("op < > (strict)", r"(?<![<>])[<>](?![<>=])"),
    ("op << >>", r"<<|>>"), ("op %", r"%"), ("op ?: (C ternary)", r"\?"),
    ("op = (store)", r"(?<![=!<>])=(?!=)"), ("unary ~", r"~"), ("unary !", r"!(?!=)"),
    ("$f", r"\$f\d"), ("$i", r"\$i\d"), ("$s", r"\$s\d"), ("$v", r"\$v\d"),
    ("$x[] / $y[] (fexpr~ history)", r"\$[xy]\d"), ("table [ ]", r"\["),
    ("number with exponent", r"\d[eE][+-]?\d"), ("hex number", r"0[xX][0-9a-fA-F]"),
    ("multiple expressions (\\;)", r";"), ("quoted string", r"\""),
]


def main():
    man = Path(sys.argv[1]) if len(sys.argv) > 1 else HERE / "manifest.tsv"
    files = [l.split("\t")[0] for l in man.read_text().splitlines() if l and not l.startswith("#")]
    boxes = Counter()
    feat = Counter()
    feat_files = {}
    funcs = Counter()
    prefix_hazard = []
    for f in files:
        text = Path(f).read_text(errors="replace")
        for r, _ in records_of(pd_lex(text)):
            v = [a[2] for a in r]
            # hvcc __resolve_object_args: set(RE_DOLLAR.findall(a)), a.replace(r"\$m", ...)
            for a in r:
                ms = set(re.findall(r"\$(\d+)", a[1]))
                if any(x != y and y.startswith(x) for x in ms for y in ms):
                    prefix_hazard.append(f"{f}: {a[1]}")
            if len(v) > 4 and v[0] == "#X" and v[1] == "obj" and v[4] in ("expr", "expr~", "fexpr~"):
                boxes[v[4]] += 1
                body = " ".join(a[2] for a in r[5:])
                for name, rx in FEATURES:
                    if re.search(rx, body):
                        feat[(v[4], name)] += 1
                        feat_files.setdefault((v[4], name), f)
                for m in re.findall(r"\b([a-zA-Z_][a-zA-Z0-9_]*)\s*\(", body):
                    funcs[m] += 1
    print("# expr inventory (expr_inventory.py over manifest.tsv)")
    print(f"files scanned: {len(files)}")
    print("boxes:", dict(boxes))
    print("features (box class, feature): count  e.g. file")
    for (cls, name), n in sorted(feat.items()):
        print(f"  {cls:7s} {name:32s} {n:4d}  e.g. {feat_files[(cls, name)]}")
    print("function names called:", dict(sorted(funcs.items())))
    print(f"$N-prefix hazard atoms (both $1 and $1x in ONE atom): {len(prefix_hazard)}")
    for h in prefix_hazard:
        print("  ", h)


if __name__ == "__main__":
    main()
