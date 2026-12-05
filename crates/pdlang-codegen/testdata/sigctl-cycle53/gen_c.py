#!/usr/bin/env python3
"""Regenerate hvcc_gen_C.txt (cycle 53, w1-sigctl): the lines of the C hvcc GENERATES for the
cycle-53 target vectors test-inlet and test-threshold (hvcc run through
harness/control_vectors.run_hvcc).

Usage (from the worktree root, inside the pinned container):
  python3 crates/pdlang-codegen/testdata/sigctl-cycle53/gen_c.py <scratch_dir> > crates/pdlang-codegen/testdata/sigctl-cycle53/hvcc_gen_C.txt
Per patch: hvcc's error / warning counts, the constructor (every *_init call: the snapshot / schmitt /
slice / sig~ / delay initial values), every generated function that calls sSample_ / sSchmitt_ /
sVarf_ / cSlice_ / cPrint_ / cDelay_ (verbatim, with Heavy_heavy.cpp line numbers), and the whole
process() loop (where the signal functions run relative to the message dispatch). Object ids are
hvcc's random ids (they vary per run); everything else is deterministic.
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
sys.path.insert(0, str(ROOT / "harness"))
import control_vectors as cv  # noqa: E402

PATCHES = [cv.CONTROL_DIR / f"{v}.pd" for v in ("test-inlet", "test-threshold")]
INIT = re.compile(r"_init\(|scheduleMessageForReceiver\(0x")
CALLS = re.compile(r"sSample_|sSchmitt_|sVarf_|cSlice_|cPrint_onMessage|cDelay_onMessage|cVar_")


def functions(lines):
    out, start = [], None
    for i, ln in enumerate(lines):
        if start is None and re.match(r"^(void|int) Heavy_heavy::\w+\(", ln):
            start = i
        elif start is not None and ln == "}":
            out.append((start, i))
            start = None
    return out


def main() -> int:
    scratch = Path(sys.argv[1])
    print("# hvcc GENERATED C for the cycle-53 target vectors (snapshot~, inlet~, threshold~) (gen_c.py); hvcc root:",
          cv.HVCC_ROOT)
    for pd in PATCHES:
        hv = cv.run_hvcc(pd, scratch / pd.stem)
        errs = [e for st in hv.get("stages", []) for e in st.get("errors", [])]
        warns = [w for st in hv.get("stages", []) for w in st.get("warnings", [])]
        print()
        print(f"######## {pd.name}   hvcc errors={len(errs)} warnings={len(warns)}")
        for w in warns:
            print(f"#   warning: {str(w)[:240]}")
        lines = (scratch / pd.stem / "c" / "Heavy_heavy.cpp").read_text().splitlines()
        for i, ln in enumerate(lines):
            if INIT.search(ln):
                print(f"{i + 1:5d}| {ln[:220]}")
        for a, b in functions(lines):
            body = "\n".join(lines[a:b + 1])
            if CALLS.search(body) or lines[a].startswith("int Heavy_heavy::process("):
                print(f"  --- Heavy_heavy.cpp:{a + 1}-{b + 1}")
                for i in range(a, b + 1):
                    print(f"{i + 1:5d}| {lines[i][:220]}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
