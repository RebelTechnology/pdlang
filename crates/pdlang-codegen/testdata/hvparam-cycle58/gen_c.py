#!/usr/bin/env python3
"""gen_c.py (cycle 58, w1-hvparam): run MAINLINE hvcc on the cycle's target patches and two small
probes, and print what hvcc itself makes of their host parameters. Run INSIDE the pinned image:

  SCRATCH_DIR=$SCRATCH_DIR/w1-hvparam bash ci/container.sh run \
      python3 crates/pdlang-codegen/testdata/hvparam-cycle58/gen_c.py > crates/pdlang-codegen/testdata/hvparam-cycle58/hvcc_gen_C.txt

For each patch: hvcc's notifications per stage (control_vectors.run_hvcc = hvcc.compile_dataflow, the
oracle's own driver); then, when hvcc generated C: the extern receivers / sends of the IR json
(control.receivers / control.sendMessage: extern, attributes, hash), the header's parameter enums
(Heavy_heavy.h) and the generated getParameterInfo (Heavy_heavy.cpp). For the two probes the whole
generated message functions of their receive / send are printed too (the C a host drives).
pd2hv's parse_pd_raw_args iterates a Python SET of keys (quotes [P5]), so each patch is compiled under
PYTHONHASHSEED 0, 1 and 2 and the attribute dicts compared (`seed-stable: True/False`).
Stdlib + control_vectors only.
"""
from __future__ import annotations

import json
import os
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
sys.path.insert(0, str(ROOT / "harness"))
import control_vectors as cv  # noqa: E402

SCR = Path(os.environ.get("SCRATCH_DIR", "/tmp")) / "hvparam_gen_c"
TARGETS = [
    ("test-extern_names_capitals", cv.TESTS / "pd" / "control" / "test-extern_names_capitals.pd"),
    ("HeavyTest", HERE / "owl" / "HeavyTest.pd"),
    ("witch-template", HERE / "owl" / "witch-template.pd"),
    ("g58_recv", HERE / "gen" / "g58_recv.pd"),
    ("g58_send", HERE / "gen" / "g58_send.pd"),
]
FULL_C = {"g58_recv", "g58_send"}


def externs(out: Path) -> dict:
    irs = sorted((out / "ir").glob("*.heavy.ir.json")) if (out / "ir").exists() else []
    if not irs:
        return {}
    ir = json.loads(irs[0].read_text())
    ctl = ir.get("control", {})
    rec = {k: {"display": v.get("display"), "hash": v.get("hash"), "extern": v.get("extern"),
               "attributes": v.get("attributes")}
           for k, v in sorted(ctl.get("receivers", {}).items()) if v.get("extern")}
    snd = [{"name": m.get("name"), "display": m.get("display"), "hash": m.get("hash"),
            "extern": m.get("extern"), "attributes": m.get("attributes")}
           for m in ctl.get("sendMessage", []) if m.get("extern")]
    return {"receivers": rec, "sends": sorted(snd, key=lambda d: (d["name"], json.dumps(d, sort_keys=True)))}


def c_fun(text: str, head: str) -> list:
    """The lines of the first C function whose header line contains `head` (brace matched)."""
    ls = text.splitlines()
    for i, ln in enumerate(ls):
        if head in ln:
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
    print("# hvcc's own result on the cycle-58 targets + probes (gen_c.py; do not edit by hand)")
    print(f"# hvcc: {cv.HVCC_PY}  tests: {cv.TESTS}")
    for name, pd in TARGETS:
        print(f"\n==== {name}: {pd}")
        ext_by_seed = []
        hv0 = None
        for seed in ("0", "1", "2"):
            os.environ["PYTHONHASHSEED"] = seed
            out = SCR / f"{name}_s{seed}"
            hv = cv.run_hvcc(pd, out)
            hv0 = hv0 or (hv, out)
            ext_by_seed.append(json.dumps(externs(out), sort_keys=True))
        os.environ.pop("PYTHONHASHSEED", None)
        hv, out = hv0
        for s in hv["stages"]:
            print(f"stage {s['stage']}: has_error={s['has_error']}")
            for e in s["errors"]:
                print(f"  ERROR {e[0]}: {e[1]}")
            for w in s["warnings"]:
                print(f"  WARNING {w[0]}: {w[1]}")
        print(f"seed-stable (PYTHONHASHSEED 0/1/2 give the same externs): {len(set(ext_by_seed)) == 1}")
        ex = externs(out)
        if not ex:
            print("(no IR json: hvcc stopped before hv2ir)")
            continue
        print("IR extern receivers:")
        for k, v in ex["receivers"].items():
            print(f"  {k}: {json.dumps(v, sort_keys=True)}")
        print("IR extern sends:")
        for v in ex["sends"]:
            print(f"  {json.dumps(v, sort_keys=True)}")
        c = out / "c"
        h = c / "Heavy_heavy.h"
        cpp = c / "Heavy_heavy.cpp"
        if h.exists():
            print("Heavy_heavy.h parameter enums:")
            for ln in h.read_text().splitlines():
                if re.search(r"HV_HEAVY_(PARAM|EVENT)_(IN|OUT)_|} Hv_heavy_(Parameter|Event)", ln):
                    print(f"  {ln}")
        else:
            print("(no generated C)")
        if cpp.exists():
            text = cpp.read_text()
            print("Heavy_heavy.cpp getParameterInfo:")
            for ln in c_fun(text, "::getParameterInfo("):
                print(f"  {ln}")
            if name in FULL_C:
                for fn in sorted(set(re.findall(r"void Heavy_heavy::(c(?:Receive|Send)_\w+_sendMessage)\(", text))):
                    print(f"Heavy_heavy.cpp {fn}:")
                    for ln in c_fun(text, f"Heavy_heavy::{fn}("):
                        print(f"  {ln}")
                print("Heavy_heavy.cpp constructor:")
                for ln in c_fun(text, "Heavy_heavy::Heavy_heavy("):
                    print(f"  {ln}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
