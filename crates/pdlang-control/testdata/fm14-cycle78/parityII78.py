#!/usr/bin/env python3
"""parityII78.py (cycle 78, w1-fm14): MEASUREMENT ONLY -- FascinationMachine II's parity row with the internal switch ON
(T4 admits its pipe #2), run exactly as harness/fm_report.py's `parity` runs a patch (param_vectors' functions,
unchanged: hvcc native gcc HV_SIMD_NONE + emcc, pdlang native + wasm + ARM link, the same event list, every hook silent;
aN / aW = snr_cluster, natH / wasmE = the print + send trace, descN = the parameter descriptor) EXCEPT for the noise
seeds, which fm_report cannot map for II (param_vectors.hvcc_seeds maps an abstraction's `noise~` only when its (kind,
range) class has ONE box; II has two `fmperc~` instances, each with one `noise~`, so it returns [] and pdlang refuses
"no seed was supplied").
Here the two seeds are mapped STRUCTURALLY from hvcc's own generated C (each build draws fresh seeds): hvcc's
constructor initialises each abstraction instance's objects as one contiguous block, so each `cRandom_init` is assigned
to the instance whose distinguishing creation arguments (`cVar_init_f` of 0.038 / 0.102 = `fmperc~ 0 0.038 0.102 0.015`,
the FIRST in II's file; 0.034 / 0.07 = `fmperc~ 0 0.034 0.07 0.015`, the second) are initialised in the same block
(between the previous cRandom_init and it); the seeds are passed in FILE order (pdlang's --noise-seed contract). The
mapping is checked (each block holds exactly one instance's pair of constants) and a CONTROL run passes them SWAPPED
(expected to MISMATCH: the mapping is not vacuous).
The pdlang binary runs with PDLANG_ASSUME_PARAM_RANGE=1 (set by the caller). Run INSIDE the image from the worktree root:
  PDLANG_ASSUME_PARAM_RANGE=1 python3 crates/pdlang-control/testdata/fm14-cycle78/parityII78.py <pdlang bin> <SCRATCH> <events file>...
Its stdout is the committed log logs/parityII78.log.
"""
import os
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[3] / "harness"))
import control_vectors as cv  # noqa: E402
import midi_vectors as mv  # noqa: E402
import param_vectors as pv  # noqa: E402

BIN = Path(sys.argv[1])
S = Path(sys.argv[2])
evs = sys.argv[3:]
FM = Path(os.environ.get("PDLANG_FM_SRC", "/work/crew/workspace/owl-patch-repos/FascinationMachine"))
pd = FM / "FascinationMachineII.pd"
INST = [("fmperc~ 0 0.038 0.102 0.015", {"0.038f", "0.102f"}), ("fmperc~ 0 0.034 0.07 0.015", {"0.034f", "0.07f"})]


def map_seeds(c_dir: Path):
    cpp = (c_dir / "Heavy_heavy.cpp").read_text().splitlines()
    blocks, cur = [], set()
    for ln in cpp:
        m = re.search(r"cVar_init_f\(&cVar_\w+, (-?[0-9.e+-]+f)\);", ln)
        if m:
            cur.add(m.group(1))
        m = re.search(r"cRandom_init\(&cRandom_(\w+), (-?\d+)\);", ln)
        if m:
            blocks.append((m.group(1), m.group(2), cur))
            cur = set()
    if len(blocks) != 2:
        raise RuntimeError(f"{len(blocks)} cRandom_init in hvcc's C (expected 2)")
    seeds = [None, None]
    for oid, seed, consts in blocks:
        owners = [i for i, (_, k) in enumerate(INST) if k <= consts]
        if len(owners) != 1:
            raise RuntimeError(f"cRandom_{oid}: its block holds {sorted(consts & set().union(*[k for _, k in INST]))}")
        if seeds[owners[0]] is not None:
            raise RuntimeError(f"two cRandoms map to {INST[owners[0]][0]}")
        seeds[owners[0]] = seed
        print(f"  cRandom_{oid} seed {seed} -> {INST[owners[0]][0]} (file position {owners[0] + 1})")
    return seeds


def row(ev_path: Path, tag: str, swap: bool) -> None:
    work = S / f"parII78_{tag}_{'swap' if swap else 'file'}"
    ev = pv.resolve_events(ev_path)
    blocks = pv.blocks_of(ev)
    c_dir, exe = pv.hvcc_build(pd, work, "gcc")
    seeds = map_seeds(c_dir)
    if swap:
        seeds = seeds[::-1]
    opt = ["--noise-seed", ",".join(seeds)]
    hvN = mv.lines(mv.run([str(exe)], work, stdin=ev), "hvcc NONE run")
    info = mv.lines(mv.run([str(exe), "info"], work), "hvcc info")
    pdl, arm = pv.pdlang_build(BIN, pd, work / "pdlang", ev, opt)
    cols = {"natH": "MATCH" if cv.compare_lines(pdl["nat"], hvN)[0] else "DIFF",
            "descN": "MATCH" if cv.compare_lines(pdl["nat_info"], info)[0] else "DIFF", "arm": arm}
    hvA = pv.audio_run([str(exe), "audio"], work, ev, blocks, "hvcc NONE audio")
    pw = work / "pdlang"
    nat = pv.audio_run([str(pw / "p_nat"), "audio"], pw, ev, blocks, "pdlang native audio")
    cols["aN"] = pv.snr_col(hvA, nat)[0]
    hvE, _infoE, hv_wasm = pv.hvcc_emcc(c_dir, work, ev)
    cols["wasmE"] = "MATCH" if cv.compare_lines(pdl["wasm"], hvE)[0] else "DIFF"
    hvEA = pv.audio_run([cv.WASMTIME, "run", str(hv_wasm), "audio"], work, ev, blocks, "hvcc emcc audio")
    wa = pv.audio_run([cv.WASMTIME, "run", str(pw / "p.wasm"), "audio"], pw, ev, blocks, "pdlang wasm audio")
    cols["aW"] = pv.snr_col(hvEA, wa)[0]
    cols["hvNE"] = pv.snr_col(hvA, hvEA)[0]

    def ok_db(v):
        try:
            return v == "inf" or float(v) >= pv.hz.SNR_PASS_DB
        except ValueError:
            return False
    ok = cols["natH"] == "MATCH" and cols["descN"] == "MATCH" and arm == "OK" and cols["wasmE"] == "MATCH" and \
        ok_db(cols["aN"]) and ok_db(cols["aW"])
    lvl = " ".join(f"{c}peak={max((abs(x) for x in ch), default=0.0):.4g} {c}nz={sum(1 for x in ch if x != 0.0)}"
                   for c, ch in zip("LR", hvA))
    print(f"{tag} seeds={'SWAPPED' if swap else 'file-order'} {opt[1]}: "
          + ("PARITY MATCH " if ok else "PARITY MISMATCH ") + " ".join(f"{k}={v}" for k, v in cols.items())
          + f" samples={sum(blocks)} hvcc {lvl}")


for evf in evs:
    p = Path(evf)
    for swap in (False, True):
        print(f"== {p.name} ({'control: seeds swapped' if swap else 'seeds in file order'})")
        row(p, p.stem, swap)
