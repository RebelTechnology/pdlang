#!/usr/bin/env python3
"""bench71.py (cycle 71, w1-fm7, TASKS 71.1 step 3; the fire2-cycle64/bench64.py method, unchanged, applied to
FascinationMachine III): an informative ns/sample number, pdlang native vs hvcc native, plus the ARM `.text` size of
both sides. REPORT-ONLY (D19): not a gate, not the bench harness.

Inputs: the `parity` work dir of an fm_report.py run of III (`ci/run.sh fm-gate` leaves it at
$SCRATCH_DIR/pdlang_fm_gate/fm_FascinationMachineIII/parity) and III's event file
(harness/testdata/fm6-cycle70/FascinationMachineIII.events.txt, resolved here with param_vectors.resolve_events as
fm_report.py does).
* hvcc: THAT build's generated C (`<work>/build/c`, the seeds pdlang got) + harness/param_hv_main.c compiled HERE with
  gcc/g++ -O2 -DHV_SIMD_NONE.
* pdlang: `<work>/pdlang/p_nat` (render-emit-ctx object + harness/pdlang_param_shim.c, gcc -O2, as param_vectors.py
  links it; the pdlang binary that emitted it is a DEBUG build, which does not change the emitted code's optimisation).
Each runs in `audio` mode on the resolved events (stereo f32 to a pipe, read and dropped), REPS times interleaved;
reported: the MIN wall time / samples (process start-up included), and whether the two outputs are byte-identical.
ARM `.text` (arm-none-eabi-size -A, every `.text*` section): pdlang = `<work>/pdlang/p_a.o` (render-emit-ctx-arm: the
patch + pdlang's ctx runtime); hvcc = every generated .c/.cpp of `<work>/build/c` compiled HERE with
arm-none-eabi-gcc/g++ -O2 -DHV_SIMD_NONE and the ARM_FLAGS of control_vectors.py (Cortex-M4F, hard float): the patch
(Heavy_heavy.cpp) and hvcc's runtime (the rest), listed separately. Neither side includes a host main / shim.
The host is a shared dev box: an informative number, noise included.
Run inside the image from the repo root:  python3 bench71.py REPS <WORKDIR> <EVENTS>
"""
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
sys.path.insert(0, str(ROOT / "harness"))
import control_vectors as cv  # noqa: E402
import param_vectors as pv  # noqa: E402

REPS = int(sys.argv[1])
W = Path(sys.argv[2])
EV = pv.resolve_events(Path(sys.argv[3]))
SIZE = str(Path(cv.ARM_GCC).with_name("arm-none-eabi-size"))


def text_bytes(o: Path) -> int:
    out = subprocess.run([SIZE, "-A", str(o)], capture_output=True, text=True, check=True).stdout
    return sum(int(t.split()[1]) for t in out.splitlines() if t.startswith(".text"))


def main() -> None:
    n = sum(int(t.split()[1]) for t in EV.decode().splitlines() if t.startswith("process "))
    c_dir = W / "build" / "c"
    ob = W / "bench_o2"
    ob.mkdir(exist_ok=True)
    objs = []
    srcs = sorted(p for p in c_dir.iterdir() if p.suffix in (".c", ".cpp")) + [ROOT / "harness" / "param_hv_main.c"]
    for k, src in enumerate(srcs):
        o = ob / f"{k}_{src.stem}.o"
        cc = ["g++", "-std=c++11", "-fno-exceptions", "-fno-rtti"] if src.suffix == ".cpp" else ["gcc", "-std=c11"]
        subprocess.run(cc + ["-O2", "-DHV_SIMD_NONE", "-Wno-unused-function", "-I", str(c_dir), "-c", "-o", str(o),
                             str(src)], check=True)
        objs.append(str(o))
    subprocess.run(["g++", "-O2", "-o", str(ob / "heavy_O2")] + objs + ["-lm"], check=True)
    exes = {"hvcc native, gcc -O2 HV_SIMD_NONE (built here)": [str(ob / "heavy_O2"), "audio"],
            "pdlang native (render-emit-ctx + shim, gcc -O2)": [str(W / "pdlang" / "p_nat"), "audio"]}
    best = {k: float("inf") for k in exes}
    outs = {}
    for _ in range(REPS):
        for k, cmd in exes.items():
            t0 = time.perf_counter()
            r = subprocess.run(cmd, input=EV, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
            dt = time.perf_counter() - t0
            assert r.returncode == 0 and len(r.stdout) == 8 * n, (k, r.returncode, len(r.stdout))
            best[k] = min(best[k], dt)
            outs[k] = r.stdout
    ks = list(exes)
    print(f"== {W.parent.name}: samples {n} ({n / 48000:.2f} s at 48 kHz), reps {REPS}, min wall time per run:")
    for k, v in best.items():
        print(f"  {k:50s} {v * 1000:8.2f} ms  {v / n * 1e9:8.2f} ns/sample")
    print(f"  bytes identical hvcc -O2 vs pdlang: {outs[ks[0]] == outs[ks[1]]}; "
          f"pdlang / hvcc(-O2) time ratio: {best[ks[1]] / best[ks[0]]:.3f} (< 1 = pdlang faster)")
    # ARM .text
    oa = W / "bench_arm"
    oa.mkdir(exist_ok=True)
    flags = [f for f in cv.ARM_FLAGS if not f.startswith("--specs")]
    patch = runtime = 0
    for k, src in enumerate(sorted(p for p in c_dir.iterdir() if p.suffix in (".c", ".cpp"))):
        o = oa / f"{k}_{src.stem}.o"
        if src.suffix == ".cpp":
            cc = [str(Path(cv.ARM_GCC).with_name("arm-none-eabi-g++")), "-std=c++11", "-fno-exceptions", "-fno-rtti"]
        else:
            cc = [cv.ARM_GCC, "-std=c11"]
        subprocess.run(cc + flags + ["-O2", "-DHV_SIMD_NONE", "-Wno-unused-function", "-I", str(c_dir), "-c", "-o",
                                     str(o), str(src)], check=True)
        t = text_bytes(o)
        if src.name.startswith("Heavy_heavy"):
            patch += t
        else:
            runtime += t
    pdl = text_bytes(W / "pdlang" / "p_a.o")
    print(f"  ARM .text (Cortex-M4F, -O2): pdlang p_a.o {pdl} B; hvcc patch (Heavy_heavy*) {patch} B + hvcc runtime "
          f"{runtime} B = {patch + runtime} B; pdlang / hvcc(total) = {pdl / (patch + runtime):.3f}")


main()
