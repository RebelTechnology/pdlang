#!/usr/bin/env python3
"""hvcc's own print trace for one patch (cycle 45, w1-ctltimed evidence helper).

Builds the patch with mainline hvcc exactly as harness/control_vectors.py does (the
upstream template main tests/src/test_control.c, HV_SIMD_NONE, gcc native and
emcc/wasmtime) and prints both traces. Used to take goldens for the retired
corpus-errors rows and to record whether hvcc ACCEPTS each new refusal shape.

    python3 hvcc_trace.py PATCH.pd [--iters N] [--sr SR] [--scratch DIR] [--no-emcc]

`--sr` replaces the template main's `hv_heavy_new(48000.0)` constant (the only
change; checked to occur exactly once) for a sample-rate row.
Exit 0 and print `HVCC_OK` iff hvcc generates C, it compiles, and it runs.
"""
import argparse
import os
import shutil
import sys
from pathlib import Path

HARNESS = Path(__file__).resolve().parents[4] / "harness"
sys.path.insert(0, str(HARNESS))
import control_vectors as cv  # noqa: E402


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("pd")
    ap.add_argument("--iters", type=int, default=1)
    ap.add_argument("--sr", default=None)
    ap.add_argument("--scratch", default=os.path.join(os.environ.get("SCRATCH_DIR", "/tmp"), "hvcc_trace"))
    ap.add_argument("--no-emcc", action="store_true")
    a = ap.parse_args()
    pd = Path(a.pd).resolve()
    work = Path(a.scratch) / pd.stem
    if work.exists():
        shutil.rmtree(work)
    work.mkdir(parents=True)
    hv = cv.run_hvcc(pd, work / "build")
    notifs = hv.get("notifs") or hv
    print("HVCC_GEN", "ok" if (work / "build" / "c").is_dir() else "NO-C", str(notifs)[:400])
    c_dir = work / "build" / "c"
    if not c_dir.is_dir():
        print("HVCC_REJECTED (no C generated)")
        return 1
    main_c = (cv.TEMPLATE_MAIN).read_text()
    if a.sr:
        assert main_c.count("48000.0") == 1, "template main sample-rate constant not unique"
        main_c = main_c.replace("48000.0", a.sr)
    (c_dir / cv.TEMPLATE_MAIN.name).write_text(main_c)
    try:
        cv.build_heavy(c_dir, work / "heavy_NONE", "HV_SIMD_NONE", "gcc")
        r = cv._run([str(work / "heavy_NONE"), str(a.iters)], work)
        print(f"-- native rc={r.returncode}")
        sys.stdout.write(r.stdout.decode(errors="replace"))
        if r.returncode != 0:
            print("stderr:", r.stderr.decode(errors="replace")[-400:])
        if not a.no_emcc:
            em = cv.hvcc_emcc_trace(c_dir, work, a.iters)
            print("-- emcc")
            print("\n".join(em))
    except Exception as e:  # noqa: BLE001
        print("HVCC_BUILD_OR_RUN_FAILED", str(e)[:600])
        return 1
    print("HVCC_OK")
    return 0


if __name__ == "__main__":
    sys.exit(main())
