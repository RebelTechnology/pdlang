#!/usr/bin/env python3
"""phaseA.py (cycle 75, w1-fm11): check this cycle's probe goldens on hvcc ALONE (native gcc HV_SIMD_NONE + emcc /
wasmtime), BEFORE any pdlang run (DoD d). Uses harness/control_vectors.py's own hvcc build helpers unchanged (the
UNMODIFIED template main, the same flags). A negative row `n75_*` has no golden: hvcc is built and run for its
iteration count and its exit status + stderr tail are printed (the expected result is an hv_assert abort).

Run INSIDE the image from the worktree root:  python3 crates/pdlang-control/testdata/fm11-cycle75/phaseA.py <SCRATCH>
Its stdout is the committed log 35ea9b65:harness/evidence/fm11-cycle75/logs/phaseA_ctl.log.
"""
import shutil
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[3] / "harness"))
import control_vectors as cv  # noqa: E402

S = Path(sys.argv[1])
P = HERE / "probes"
ROWS = [(3, "p75a_metro_pipe_burst3_period_changed"), (1, "p75b_pair_gated_pipe"),
        (3, "p75c_runtime_tempo_pipe_metro"), (4, "n75_tempo_pipe_ten_periods"),
        (1, "p75d_s48_r11_metro_period_changed")]

bad = 0
for iters, stem in ROWS:
    pd = P / f"{stem}.pd"
    work = S / f"phaseA_{stem}"
    hv = cv.run_hvcc(pd, work / "build")
    st, why = cv.judge_notifs(cv.TestCall(method=stem, kind="run", pd=pd.name), hv)
    if st != "ok":
        print(f"{stem:<40} it={iters} hvcc {st} {why}")
        bad += 1
        continue
    c_dir = work / "build" / "c"
    shutil.copy2(cv.TEMPLATE_MAIN, c_dir)
    cv.build_heavy(c_dir, work / "heavy_NONE", "HV_SIMD_NONE", "gcc")
    if stem.startswith("n75"):
        r = cv._run([str(work / "heavy_NONE"), str(iters)], work)
        out = r.stdout.decode(errors="replace").splitlines()
        err = r.stderr.decode(errors="replace").strip().splitlines()
        print(f"{stem:<40} it={iters} hvN rc={r.returncode} lines={len(out)} | stderr: {(err[-1] if err else '')[:240]}")
        print(f"{'':<40} hvN trace: {' / '.join(out)}")
        if r.returncode == 0:
            bad += 1
        continue
    golden = cv.read_golden(pd)
    nat = cv._lines(cv._run([str(work / "heavy_NONE"), str(iters)], work), "hvcc NONE run")
    em = cv.hvcc_emcc_trace(c_dir, work, iters)
    a, wa = cv.compare_lines(nat, golden)
    b, wb = cv.compare_lines(em, golden)
    ok = a and b
    bad += 0 if ok else 1
    print(f"{stem:<40} it={iters} hvN=G={'MATCH' if a else 'DIFF'} hvE=G={'MATCH' if b else 'DIFF'} "
          f"{'ok' if ok else 'BAD'} {wa or wb} | hvN: {' / '.join(nat)}")
print(f"# probes={len(ROWS)} bad={bad}")
sys.exit(1 if bad else 0)
