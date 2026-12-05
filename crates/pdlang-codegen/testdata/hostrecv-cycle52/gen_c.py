#!/usr/bin/env python3
"""Regenerate hvcc_gen_C.txt (cycle 52, w1-hostrecv): the lines of the C hvcc GENERATES for the
cycle-52 target vectors test-gui-send-receive, test-list_store2, test-poly (hvcc run through
harness/control_vectors.run_hvcc).

Usage (from the worktree root, inside the pinned container):
  python3 crates/pdlang-codegen/testdata/hostrecv-cycle52/gen_c.py <scratch_dir> > crates/pdlang-codegen/testdata/hostrecv-cycle52/hvcc_gen_C.txt
Per patch: hvcc's error / warning counts and warning texts, every cList_init of the constructor,
every receiver-hash case (scheduleMessageForReceiver), and every generated function that calls
cList_onMessage / cReceive_* / cPrint / cSwitchcase / cVar (verbatim, with Heavy_heavy.cpp line numbers). Object ids are hvcc's
random ids (they vary per run); everything else is deterministic.
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
sys.path.insert(0, str(ROOT / "harness"))
import control_vectors as cv  # noqa: E402

PATCHES = [cv.CONTROL_DIR / f"{v}.pd" for v in ("test-gui-send-receive", "test-list_store2", "test-poly")]
INIT = re.compile(r"cList_init|case 0x[0-9A-F]+:|hv_sendMessageToReceiver")
CALLS = re.compile(r"cList_onMessage|cReceive_|cPrint_onMessage|cSwitchcase|cVar_onMessage")


def functions(lines):
    out, start = [], None
    for i, ln in enumerate(lines):
        if start is None and re.match(r"^void Heavy_heavy::\w+\(", ln):
            start = i
        elif start is not None and ln == "}":
            out.append((start, i))
            start = None
    return out


def main() -> int:
    scratch = Path(sys.argv[1])
    print("# hvcc GENERATED C for the cycle-52 target vectors (D102, list store send, poly) (gen_c.py); hvcc root:", cv.HVCC_ROOT)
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
            if CALLS.search(body):
                print(f"  --- Heavy_heavy.cpp:{a + 1}-{b + 1}")
                for i in range(a, b + 1):
                    print(f"{i + 1:5d}| {lines[i][:220]}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
