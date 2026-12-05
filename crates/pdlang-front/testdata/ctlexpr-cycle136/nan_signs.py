#!/usr/bin/env python3
"""cycle 136 (w1-ctlexpr): the NaN lines hvcc prints for the 7 control_expr vectors pdlang leaves
out, per build: hvcc native (gcc, HV_SIMD_NONE, glibc), hvcc emcc (wasm, musl) and the goldens
(x86 and, where hvcc ships one, `-arm`). Run in the container from the worktree root:

    ci/container.sh run python3 crates/pdlang-front/testdata/ctlexpr-cycle136/nan_signs.py > crates/pdlang-front/testdata/ctlexpr-cycle136/nan_signs.txt
"""
import os
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
sys.path.insert(0, str(ROOT / "harness"))
import control_vectors as cv  # noqa: E402

CONTROL_EXPR_DIR = cv.TESTS / "pd" / "control_expr"
PATCHES = ["test-sqrt", "test-ln-log", "test-log10", "test-log1p", "test-sin-asin-sinh-asinh",
           "test-cos-acos-cosh-acosh", "test-tan-atan-tanh-atanh"]


def nan_lines(lines):
    return [f"{i + 1}:{l.split(': ', 1)[1]}" for i, l in enumerate(lines or []) if "nan" in l]


def main():
    work = Path(os.environ["SCRATCH_DIR"]) / "ctlexpr_nan_signs"
    differ = 0
    for p in PATCHES:
        pd = CONTROL_EXPR_DIR / f"{p}.pd"
        _, nat, em = cv.hvcc_ctl_ref(pd, work / p, 1, None, "gcc", True, "ok-run")
        g = (CONTROL_EXPR_DIR / f"{p}.golden.txt").read_text().splitlines()
        arm = CONTROL_EXPR_DIR / f"{p}-arm.golden.txt"
        ga = arm.read_text().splitlines() if arm.exists() else None
        row = {"hvcc-native": nan_lines(nat), "hvcc-emcc": nan_lines(em), "golden": nan_lines(g),
               "golden-arm": nan_lines(ga) if ga is not None else "-"}
        same = row["hvcc-native"] == row["hvcc-emcc"]
        differ += not same
        print(f"{p}: native/emcc {'agree' if same else 'DIFFER'}")
        for k, v in row.items():
            print(f"  {k:12s} {' '.join(v) if isinstance(v, list) else v}")
    print(f"# {differ} of {len(PATCHES)} patches: hvcc's native and emcc builds print a different NaN sign "
          f"(line:text of each NaN line)")


if __name__ == "__main__":
    main()
