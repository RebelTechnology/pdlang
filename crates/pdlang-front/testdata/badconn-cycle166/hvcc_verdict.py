"""Cycle 166 (B57): hvcc's verdict on each probe patch: does hvcc.compile_dataflow report an error, and which
notifications (errors and warnings) does it give. Run in the image with hvcc's interpreter:

    ci/container.sh run sh -c '/opt/hvcc-venv/bin/python crates/pdlang-front/testdata/badconn-cycle166/hvcc_verdict.py \
        "$SCRATCH_DIR/hv" crates/pdlang-front/testdata/badconn-cycle166/probes/pbc_*.pd'

One line per patch: `<patch> hvcc=<ok|error> errors=[...] warnings=[...]`.
"""
import sys
from pathlib import Path

import hvcc


def main() -> int:
    out = Path(sys.argv[1])
    for pd in sys.argv[2:]:
        p = Path(pd)
        o = out / p.stem
        o.mkdir(parents=True, exist_ok=True)
        try:
            res = hvcc.compile_dataflow(p.resolve(), o, verbose=False)
        except Exception as e:  # noqa: BLE001 - report any crash as the verdict
            print(f"{p.name} hvcc=crash {type(e).__name__}: {e}")
            continue
        errs, warns = [], []
        for k, r in res.root.items():
            errs += [f"{k}: {e}" for e in r.notifs.errors]
            warns += [f"{k}: {w}" for w in r.notifs.warnings]
        bad = any(r.notifs.has_error for r in res.root.values())
        print(f"{p.name} hvcc={'error' if bad else 'ok'} errors={errs} warnings={warns}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
