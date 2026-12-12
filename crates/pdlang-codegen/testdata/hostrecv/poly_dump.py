#!/usr/bin/env python3
"""Regenerate hvcc_poly_pd.txt — hvcc's libs/pd/poly.pd quoted WHOLE
(verbatim, line numbers) with an inventory: its canvases (nesting), its object classes and
counts, and the shapes the pdlang lowering would need. Usage: python3 poly_dump.py [HVCC_ROOT]
"""
import os
import re
import sys
from collections import Counter
from pathlib import Path

if len(sys.argv) > 1:
    H, H_SHOWN = Path(sys.argv[1]), sys.argv[1]
elif os.environ.get("PDLANG_HVCC_SRC"):
    H, H_SHOWN = Path(os.environ["PDLANG_HVCC_SRC"]), "$PDLANG_HVCC_SRC"
else:
    sys.stderr.write("poly_dump.py: PDLANG_HVCC_SRC (the hvcc checkout) is not set and no HVCC_ROOT given\n")
    sys.exit(2)
F = H / "hvcc/interpreters/pd2hv/libs/pd/poly.pd"


def main() -> int:
    lines = F.read_text().splitlines()
    print(f"# hvcc libs/pd/poly.pd ({len(lines)} lines), quoted by poly_dump.py; hvcc root: {H_SHOWN}")
    print("\n## canvases (line: depth name)")
    depth = 0
    for i, ln in enumerate(lines, 1):
        if ln.startswith("#N canvas"):
            depth += 1
            print(f"  {i:4d}: depth {depth} open  {' '.join(ln.split()[6:])}")
        elif ln.startswith("#X restore"):
            print(f"  {i:4d}: depth {depth} close {' '.join(ln.split()[4:])}")
            depth -= 1
    cls = Counter(m.group(1) for ln in lines for m in [re.match(r"#X obj -?\d+ -?\d+ ([^ ;]+)", ln)] if m)
    print("\n## object classes (count)")
    print("  " + ", ".join(f"{k} {v}" for k, v in cls.most_common()))
    print("\n## the shapes the lowering needs (grep of the text above)")
    for pat, why in [(r"^#N canvas .* (?!@hv_obj)\w+ 0;$", "a REGULAR (non-@hv_obj) sub-canvas"),
                     (r"table \\\$0-\w+ \\\$1", "a `table $0-<name> $1`: a table sized by the creation arg"),
                     (r"#X obj -?\d+ -?\d+ \\\$\d;", "an object whose CLASS is `\\$N` (a number box from the arg)"),
                     (r"tabread|tabwrite", "control tables read / written at run time"),
                     (r" [sr] \\\$0-", "a `$0` bus inside the abstraction")]:
        hits = [i for i, ln in enumerate(lines, 1) if re.search(pat, ln)]
        print(f"  {why}: {len(hits)} lines {hits[:12]}{' ...' if len(hits) > 12 else ''}")
    print("\n## poly.pd verbatim")
    for i, ln in enumerate(lines, 1):
        print(f"{i:4d}| {ln}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
