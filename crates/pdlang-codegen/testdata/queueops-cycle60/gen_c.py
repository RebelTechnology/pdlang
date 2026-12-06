#!/usr/bin/env python3
"""gen_c.py (cycle 60, w1-queueops): run MAINLINE hvcc on witch-template.pd (the verbatim OWL copy of cycle 58), on the
judge's j44 (byte copy in probes/) and on j44b (= j44 + one connected, never-sent `r Dummy @hv_param`), and print what
hvcc itself generates. Run INSIDE the pinned image from the repo root:

  SCRATCH_DIR=$SCRATCH_DIR/w1-queueops bash ci/container.sh run \\
      python3 crates/pdlang-codegen/testdata/queueops-cycle60/gen_c.py > crates/pdlang-codegen/testdata/queueops-cycle60/hvcc_gen_C.txt

For each patch: hvcc's notifications per stage; the constructor; every generated message function that calls
cBinop_onMessage / cBinop_k_onMessage / cUnop_onMessage / cDelay / sVarf / sPhasor (the control part); process().
Then a unified diff of j44's vs j44b's Heavy_heavy.cpp: what the extern receive changes in hvcc's lowering
(expected: only the receiver's own declaration / switch case, nothing on the metro -> signal path).
"""
from __future__ import annotations

import difflib
import os
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
sys.path.insert(0, str(ROOT / "harness"))
import control_vectors as cv  # noqa: E402

SCR = Path(os.environ.get("SCRATCH_DIR", "/tmp")) / "queueops_gen_c"
TARGETS = [
    ("witch-template", ROOT / "harness" / "testdata" / "hvparam-cycle58" / "owl" / "witch-template.pd"),
    ("j44", HERE / "probes" / "j44_metro_counter_into_signal.pd"),
    ("j44b", ROOT / "harness" / "testdata" / "judge-probes-cycle59" / "probes" / "j44b_metro_counter_with_param.pd"),
]
CONTROL_CALLS = ("cBinop_", "cUnop_", "cDelay_", "sVarf_", "sPhasor_", "cVar_")


def c_fun(text: str, head: str) -> list:
    """The lines of the first C function whose header line contains `head` (brace matched)."""
    ls = text.splitlines()
    for i, ln in enumerate(ls):
        if head in ln and not ln.rstrip().endswith(";"):
            depth, out = 0, []
            for x in ls[i:]:
                out.append(x)
                depth += x.count("{") - x.count("}")
                if depth <= 0 and "{" in "".join(out):
                    return out
            return out
    return []


def main() -> int:
    SCR.mkdir(parents=True, exist_ok=True)
    print("# hvcc's own generated C for the cycle-60 targets (gen_c.py; do not edit by hand)")
    print(f"# hvcc: {cv.HVCC_PY}")
    cpps = {}
    for name, pd in TARGETS:
        print(f"\n==== {name}: {pd.relative_to(ROOT)}")
        out = SCR / name
        hv = cv.run_hvcc(pd, out)
        for s in hv["stages"]:
            print(f"stage {s['stage']}: has_error={s['has_error']}")
            for e in s["errors"]:
                print(f"  ERROR {e[0]}: {e[1]}")
            for w in s["warnings"]:
                print(f"  WARNING {w[0]}: {w[1]}")
        cpp = out / "c" / "Heavy_heavy.cpp"
        if not cpp.exists():
            print("(no generated C)")
            continue
        text = cpp.read_text()
        cpps[name] = text
        print("-- Heavy_heavy.cpp constructor:")
        for ln in c_fun(text, "Heavy_heavy::Heavy_heavy("):
            print(f"  {ln}")
        fns = re.findall(r"^void Heavy_heavy::(c\w+_sendMessage)\(", text, flags=re.M)
        for fn in fns:
            body = c_fun(text, f"Heavy_heavy::{fn}(")
            if any(c in ln for ln in body for c in CONTROL_CALLS):
                print(f"-- Heavy_heavy.cpp {fn}:")
                for ln in body:
                    print(f"  {ln}")
        print("-- Heavy_heavy.cpp process():")
        for ln in c_fun(text, "int Heavy_heavy::process(float **inputBuffers"):
            print(f"  {ln}")
    if "j44" in cpps and "j44b" in cpps:
        # hvcc names every object with a fresh random 8-char id per build: rename them in order of first appearance
        # (the same object kind + order = the same name) so the diff shows structure, not ids.
        def norm(t: str) -> list:
            ids: dict = {}

            def sub(m):
                k = m.group(2)
                ids.setdefault(k, f"ID{len(ids):02d}")
                return f"{m.group(1)}_{ids[k]}"
            return re.sub(r"\b([cs][A-Z][A-Za-z]*)_([A-Za-z0-9]{8})(?![A-Za-z0-9])", sub, t).splitlines()
        d = list(difflib.unified_diff(norm(cpps["j44"]), norm(cpps["j44b"]), "j44/Heavy_heavy.cpp",
                                      "j44b/Heavy_heavy.cpp", lineterm="", n=1))
        print(f"\n==== diff j44 -> j44b Heavy_heavy.cpp, object ids normalised ({len(d)} diff lines)")
        for ln in d:
            print(f"  {ln}")
        # Second view: every id collapsed to `ID` and the file's lines SORTED, so a function that only moved (or
        # an id that only renumbered) cancels out; what is left is what j44b's extern receive adds or removes.
        def flat(t: str) -> list:
            return sorted(re.sub(r"\b([cs][A-Z][A-Za-z]*)_([A-Za-z0-9]{8})(?![A-Za-z0-9])", r"\1_ID", t)
                          .splitlines())
        a, b = flat(cpps["j44"]), flat(cpps["j44b"])
        sm = difflib.SequenceMatcher(None, a, b, autojunk=False)
        only = [("-", x) for op, i1, i2, j1, j2 in sm.get_opcodes() if op in ("delete", "replace") for x in a[i1:i2]]
        only += [("+", x) for op, i1, i2, j1, j2 in sm.get_opcodes() if op in ("insert", "replace") for x in b[j1:j2]]
        print(f"\n==== j44 -> j44b, ids collapsed + lines sorted: {len(only)} lines differ (- only in j44, + only in j44b)")
        for s, x in only:
            print(f"  {s} {x}")
        d = []
        for ln in d:
            print(f"  {ln}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
