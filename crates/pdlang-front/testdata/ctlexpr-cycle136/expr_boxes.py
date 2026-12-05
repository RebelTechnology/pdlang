#!/usr/bin/env python3
"""cycle 136 (w1-ctlexpr): every `expr` / `expr~` / `fexpr~` box of cycle 45's corpus manifest
(crates/pdlang-front/testdata/parser-cycle45/manifest.tsv, the files expr_inventory.txt counted) that still
exists, plus every .pd under hvcc's tests/pd/control_expr and tests/pd/signal_expr, written as
`class<TAB>file<TAB>raw atoms joined by single spaces` (the box's argument atoms as the file holds
them, `\\,` / `\\;` / `\\$` escapes kept, a trailing `, f N` width dropped). src/expr/tests.rs parses
every line (the `corpus_boxes_parse` test).

Usage: python3 expr_boxes.py > expr_boxes.txt   (the summary goes to stderr)
"""
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
P45 = HERE.parent / "parser-cycle45"
sys.path.insert(0, str(P45))
from inventory import pd_lex, records_of  # noqa: E402

HVCC_TESTS = Path("/work/crew/workspace/owl-hvcc-migration/upstream/hvcc/tests/pd")


def main():
    files = [l.split("\t")[0] for l in (P45 / "manifest.tsv").read_text().splitlines()
             if l and not l.startswith("#")]
    for d in ("control_expr", "signal_expr"):
        files += [str(p) for p in sorted((HVCC_TESTS / d).glob("*.pd"))]
    seen, missing, n = set(), 0, 0
    for f in files:
        if f in seen:
            continue
        seen.add(f)
        p = Path(f)
        if not p.is_file():
            missing += 1
            continue
        for r, _ in records_of(pd_lex(p.read_text(errors="replace"))):
            v = [a[2] for a in r]
            if len(v) > 4 and v[0] == "#X" and v[1] == "obj" and v[4] in ("expr", "expr~", "fexpr~"):
                raw = [a[1] for a in r[5:]]
                # Pd's box width: a trailing (unescaped) `,` `f` `N`.
                if len(r) >= 8 and r[-3][0] == "COMMA" and r[-2][2] == "f":
                    raw = raw[:-3]
                print(f"{v[4]}\t{f}\t{' '.join(raw)}")
                n += 1
    print(f"expr_boxes: {n} boxes from {len(seen) - missing} files ({missing} manifest files gone)",
          file=sys.stderr)


if __name__ == "__main__":
    main()
