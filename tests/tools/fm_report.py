#!/usr/bin/env python3
"""fm_report.py -- the FascinationMachine report. REPORT-ONLY.

The FascinationMachine corpus (owl-patch-repos/FascinationMachine, used IN PLACE, read-only: ci/container.sh mounts
it at its host path, env knob PDLANG_FM_SRC) holds 5 top-level patches FascinationMachineI..V.pd and 25
abstractions. For each top-level patch this prints ONE line:

  <patch>  hvcc: compiles | hvcc: <its first error>  pdlang: <first refusal, first line> | pdlang: <parity result>

* hvcc = mainline hvcc through control_vectors.run_hvcc + judge_notifs (the same driver every runner uses).
* pdlang = the three internal emits `render-emit-ctx`, `render-emit-ctx-wasm`, `render-emit-ctx-arm` (the ctx ABI
  the parameter / audio runner drives). The FIRST failing emit's first `error:` line is printed (clang form).
* once all three emits succeed, the patch's PARITY row is run as param_vectors.py runs an audio row (its functions,
  unchanged): hvcc native gcc HV_SIMD_NONE + emcc, pdlang native + wasm, the same event list, every hook silent;
  aN = snr_cluster(hvcc native, pdlang native), aW = snr_cluster(hvcc emcc, pdlang wasm) (C1: >= 90 dB or inf),
  plus the trace (print + send hooks) and the parameter descriptor vs hvcc. Its event list is
  `<events dir>/<stem>.events.txt` with `--events-dir` (the corpus is read-only; the fm gate leg's dirs are
  `ci/run.sh`'s `FM_GATE_ROWS`), else a default of `process 512` x 94 (~1 s at 48 kHz), the same default for both
  sides.

Extra patches can be reported with `--patch P` (repeatable; a self-test of the parity path on a patch that
compiles). Exit 0 whatever the per-patch result; non-zero only on a runner error (missing corpus / binary, a crash
of this script) -- or when a `--gate NAME` patch's result is not `PARITY MATCH` (exit 1): a
FascinationMachine patch is gated once it matches (`ci/run.sh full` runs `--top FascinationMachineIII.pd --gate
FascinationMachineIII.pd`); `--top NAME` restricts the report to the named top-level patches.
"""
from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import traceback
from pathlib import Path
from typing import List, Optional

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.dont_write_bytecode = True  # importing refcache must not leave __pycache__ in the tree
import control_vectors as cv  # noqa: E402
import param_vectors as pv  # noqa: E402
import refcache  # noqa: E402  (the hvcc reference store; PDLANG_REFCACHE=off = never used)

TOP = [f"FascinationMachine{n}.pd" for n in ("I", "II", "III", "IV", "V")]
DEFAULT_EVENTS = "\n".join(["process 512"] * 94) + "\n"
EVENTS_DIR: Optional[Path] = None  # --events-dir; None: DEFAULT_EVENTS for every patch


def first_error(stderr: str) -> str:
    lines = [ln.strip() for ln in stderr.splitlines() if ln.strip()]
    for ln in lines:
        if "error:" in ln:
            return ln
    return lines[0] if lines else "(no diagnostic)"


def hvcc_result(pd: Path, work: Path) -> str:
    hv = cv.run_hvcc(pd, work / "hvcc_probe")
    st, why = cv.judge_notifs(cv.TestCall(method=pd.stem, kind="run", pd=pd.name), hv)
    return "compiles" if st == "ok" else f"{st} {why}"


def _probe_fresh(pd: Path, work: Path):
    """hvcc's verdict for a patch and, once it compiles, the seed options pdlang's emits need, from the same build.
    -> (hv string, seeds, seed-mapping error text or None, other seed exception text or None, hvcc's C dir).
    `hvcc_result` may raise (runner error)."""
    hv = hvcc_result(pd, work)
    seeds: List[str] = []
    err = exc = None
    if hv == "compiles":
        try:
            seeds = pv.hvcc_seeds(pd, work / "hvcc_probe" / "c")
        except RuntimeError as e:  # a seed mapping that disagrees with hvcc's C: reported, patch skipped
            err = str(e)
        except Exception as e:  # noqa: BLE001 -- any other failure of the seed derivation, reported apart
            exc = str(e)
    return hv, seeds, err, exc, work / "hvcc_probe" / "c"


def hvcc_probe_ref(pd: Path, work: Path):
    """`_probe_fresh` through the reference store: -> (hv string, seeds, seed-mapping error or None,
    other seed exception text or None). Only a patch that COMPILES, whose seed derivation succeeded and whose C
    bakes no `cRandom_init` is stored: an hvcc rejection text, a mapping error (it names random object ids) and
    a random draw (the seeds change per build; FascinationMachine has no pin) are returned and rebuilt every
    run (`bypass`)."""
    def build():
        hv, seeds, err, exc, c_dir = _probe_fresh(pd, work)
        blob = json.dumps({"hv": hv, "seeds": seeds, "seed_err": err, "seed_exc": exc}, sort_keys=True,
                          ensure_ascii=True)
        ok = hv == "compiles" and err is None and exc is None and not refcache.c_has_random(c_dir)
        return {"ref.json": blob.encode("ascii")}, ok

    def inputs():
        fns = [cv.run_hvcc, cv.judge_notifs, cv.TestCall, hvcc_result, _probe_fresh, hvcc_probe_ref, pv.hvcc_seeds,
               pv.seed_boxes_deep, pv.structural_seed_order, pv.pd_records, pv._f32_nums, pv.f32]
        return {"route": "fm-probe", "pd": refcache.pd_inputs(pd),
                "code": refcache.code_key(fns, [], [cv.HVCC_SCRIPT, str(cv.HVCC_PY)])}

    d = json.loads(refcache.lookup_or_build("fm-probe", inputs, build)["ref.json"])
    return d["hv"], d["seeds"], d["seed_err"], d["seed_exc"]


def pdlang_emits(bin_path: Path, pd: Path, work: Path, seeds: List[str]) -> Optional[str]:
    """None when all three emits succeed, else '<emit> rc N: <first error line>'. `seeds` = hvcc's own cRandom
    seeds for the patch's `random` / `noise~` boxes (param_vectors.hvcc_seeds; [] when it has none)."""
    work.mkdir(parents=True, exist_ok=True)
    for sub, out in (("render-emit-ctx", "p.o"), ("render-emit-ctx-wasm", "p_w.o"), ("render-emit-ctx-arm", "p_a.o")):
        # Compared with hvcc: hvcc mode and every receive exposed, as hvcc (control_vectors.HVCC_MODE).
        r = subprocess.run([str(bin_path), sub, str(pd), str(work / out)] + seeds + cv.HVCC_MODE,
                           capture_output=True, text=True,
                           timeout=600, cwd=str(work))
        if r.returncode != 0:
            # 900 chars, so the appended true cause of PARAM_SIGNAL_REFUSAL is visible
            return f"{sub} rc {r.returncode}: {first_error(r.stderr)[:900]}"
    return None


def parity(bin_path: Path, pd: Path, work: Path, emcc: bool) -> str:
    """The audio row of param_vectors.py for a patch without a golden: hvcc vs pdlang (aN / aW + trace + desc)."""
    work.mkdir(parents=True, exist_ok=True)  # the adc input file below is written here
    ev_file = EVENTS_DIR / f"{pd.stem}.events.txt" if EVENTS_DIR is not None else None
    from_file = ev_file is not None and ev_file.exists()
    ev = pv.resolve_events(ev_file) if from_file else DEFAULT_EVENTS.encode()
    if pv.has_adc(pd):
        ev = pv.add_input(ev, pv.write_adc_input(work).read_bytes())
    blocks = pv.blocks_of(ev)
    # everything read from hvcc's build (run, info, emcc run, seeds, both audio renders) through the store
    ref = pv.hvcc_param_ref(pd, work, "gcc", emcc, ev, True, True)
    hvN, info = ref.hvN, ref.info
    pdl, arm = pv.pdlang_build(bin_path, pd, work / "pdlang", ev, ref.seeds)
    cols = {}
    cols["natH"] = "MATCH" if cv.compare_lines(pdl["nat"], hvN)[0] else "DIFF"
    cols["descN"] = "MATCH" if cv.compare_lines(pdl["nat_info"], info)[0] else "DIFF"
    cols["arm"] = arm
    hvA = ref.audio_n
    pw = work / "pdlang"
    nat = pv.audio_run([str(pw / "p_nat"), "audio"], pw, ev, blocks, "pdlang native audio")
    cols["aN"] = pv.snr_col(hvA, nat)[0]
    if emcc:
        hvE = ref.hvE
        cols["wasmE"] = "MATCH" if cv.compare_lines(pdl["wasm"], hvE)[0] else "DIFF"
        hvEA = ref.audio_e
        wa = pv.audio_run([cv.WASMTIME, "run", str(pw / "p.wasm"), "audio"], pw, ev, blocks, "pdlang wasm audio")
        cols["aW"] = pv.snr_col(hvEA, wa)[0]
    ok = all(cols.get(k) == "MATCH" for k in ("natH", "descN")) and arm == "OK" and \
        all(cols.get(k) in ("inf",) or _db_ok(cols.get(k)) for k in (["aN", "aW"] if emcc else ["aN"]))
    # hvcc native's level, so a MATCH of two silent renders cannot pass unseen (C6)
    lvl = " ".join(f"{c}peak={max((abs(x) for x in ch), default=0.0):.4g} {c}nz={sum(1 for x in ch if x != 0.0)}"
                   for c, ch in zip("LR", hvA))
    return ("PARITY MATCH " if ok else "PARITY MISMATCH ") + " ".join(f"{k}={v}" for k, v in cols.items()) + \
        f" samples={sum(blocks)} events={'file' if from_file else 'default'} hvcc {lvl}"


def _db_ok(v: Optional[str]) -> bool:
    try:
        return v is not None and float(v) >= pv.hz.SNR_PASS_DB
    except ValueError:
        return False


def main(argv: Optional[List[str]] = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--pdlang", metavar="BIN", required=True)
    ap.add_argument("--corpus", default=os.environ.get("PDLANG_FM_SRC"), help="default: $PDLANG_FM_SRC")
    ap.add_argument("--patch", action="append", default=[], help="an extra patch to report (self-test)")
    ap.add_argument("--only-extra", action="store_true", help="report only the --patch patches")
    ap.add_argument("--no-emcc", action="store_true")
    ap.add_argument("--scratch", default=os.path.join(os.environ.get("SCRATCH_DIR", "/tmp"), "pdlang_fm"))
    ap.add_argument("--events-dir", default=None, metavar="DIR",
                    help="where <stem>.events.txt is looked up (default: none, `process 512` x 94 for every patch)")
    # a passing patch is gated: `ci/run.sh full` runs `--top X --gate X`
    ap.add_argument("--top", action="append", default=[], metavar="NAME",
                    help="report only these top-level patches (e.g. FascinationMachineIII.pd; repeatable)")
    ap.add_argument("--gate", action="append", default=[], metavar="NAME",
                    help="exit 1 unless this reported patch's result is `PARITY MATCH` (repeatable)")
    a = ap.parse_args(argv)
    for t in a.top + a.gate:
        if t not in TOP:
            print(f"fm_report: --top / --gate {t}: not one of {TOP}", file=sys.stderr)
            return 2
    global EVENTS_DIR
    EVENTS_DIR = Path(a.events_dir) if a.events_dir is not None else None
    bin_path = Path(a.pdlang)
    if not bin_path.is_file():
        print(f"fm_report: pdlang binary {bin_path} missing", file=sys.stderr)
        return 2
    corpus = Path(a.corpus or "")
    pds: List[Path] = []
    if not a.only_extra:
        if not a.corpus:
            print("fm_report: set PDLANG_FM_SRC (the FascinationMachine corpus) or pass --corpus", file=sys.stderr)
            return 2
        if not corpus.is_dir():
            print(f"fm_report: FascinationMachine corpus {corpus} missing (PDLANG_FM_SRC)", file=sys.stderr)
            return 2
        head = subprocess.run(["git", "-C", str(corpus), "rev-parse", "--short", "HEAD"], capture_output=True,
                              text=True)
        print(f"# FascinationMachine corpus {corpus} @ {head.stdout.strip() or 'unknown'} (read-only, in place)")
        pds = [corpus / t for t in TOP if not a.top or t in a.top]
    pds += [Path(p).resolve() for p in a.patch]
    scratch = Path(a.scratch)
    scratch.mkdir(parents=True, exist_ok=True)
    results = {}
    for pd in pds:
        work = scratch / f"fm_{pd.stem}"
        work.mkdir(parents=True, exist_ok=True)
        seeds: List[str] = []
        seed_err = seed_exc = None
        try:
            hv, seeds, seed_err, seed_exc = hvcc_probe_ref(pd, work)  # through the reference store
        except Exception as e:  # noqa: BLE001 -- reported, not fatal (report-only)
            hv = f"runner-error {str(e).splitlines()[0][:200]}"
        try:
            if seed_err is not None:
                print(f"{pd.name:<26} hvcc: {hv}  |  pdlang: not run ({seed_err})")
                continue
            if seed_exc is not None:
                raise RuntimeError(seed_exc)
            ref = pdlang_emits(bin_path, pd, work / "emit", seeds)
            if ref is None:
                if hv != "compiles":
                    pl = "all 3 emits OK; no parity (hvcc does not compile it)"
                else:
                    pl = parity(bin_path, pd, work / "parity", not a.no_emcc)
            else:
                pl = ref
        except Exception as e:  # noqa: BLE001
            pl = f"runner-error {str(e).replace(chr(10), ' | ')[:300]}"
            traceback.print_exc(file=sys.stderr)
        print(f"{pd.name:<26} hvcc: {hv[:160]}  |  pdlang: {pl.replace(str(pd.parent) + '/', '')}")
        results[pd.name] = pl
    failed = [g for g in a.gate if not results.get(g, "").startswith("PARITY MATCH ")]
    for g in a.gate:
        print(f"# gate {g}: {'FAIL' if g in failed else 'PASS'}")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
