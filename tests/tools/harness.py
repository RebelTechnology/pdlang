#!/usr/bin/env python3
"""pdlang parity harness -- the SNR-cluster oracle against hvcc.

hvcc's renders are the reference; `snr_cluster` scores a candidate (pdlang's render) against them,
and `intra_cluster_min_snr` checks that hvcc's own builds agree (hvcc-vs-hvcc clusters >= 90 dB).

  * Render path: hvcc.compile_dataflow(.pd) -> C/C++, compiled with gcc/g++ together with a small
    driver (render_driver.c, in this dir) that writes RAW float32, then run. hvcc's test Makefile and
    tinywav are not used: the harness drives the compiler itself and reads raw float32, so it needs
    no WAV reader.
  * SNR is computed with the Python stdlib only (struct/math): no numpy.
  * SNR cluster, never bitwise: hvcc's random object seeds and FP vary build to build, so N independent
    builds are rendered, their pairwise SNR computed, and the cluster reported.

Usage:
    python3 harness.py <patch.pd> [--n 4] [--sr 48000] [--bs 480] [--blocks 100]
Exit 0 iff the hvcc-vs-hvcc intra-cluster min SNR passes the threshold.
"""

import argparse
import json
import math
import os
import re
import shutil
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

sys.dont_write_bytecode = True  # importing refcache must not leave __pycache__ in the tree
sys.path.insert(0, str(Path(__file__).resolve().parent))
import refcache  # noqa: E402  (the hvcc reference store; PDLANG_REFCACHE=off = no use of it at all)

# --- fixed resources ---------------------------------------------------------
# The hvcc interpreter: $PDLANG_HVCC_PY, which the pinned build image (ci/Dockerfile) sets to
# /opt/hvcc-venv/bin/python (the mounted hvcc checkout via .pth, pinned deps). No default: an unset
# value is reported as a hard blocker (hvcc_py_blocker) before hvcc runs.
HVCC_VENV_PY = Path(os.environ.get("PDLANG_HVCC_PY", ""))


def hvcc_py_blocker():
    """The hard-blocker message when $PDLANG_HVCC_PY is unset or not a file, else None."""
    if os.environ.get("PDLANG_HVCC_PY") and HVCC_VENV_PY.is_file():
        return None
    return f"HARD BLOCKER: hvcc venv python not found at PDLANG_HVCC_PY={os.environ.get('PDLANG_HVCC_PY') or '(unset)'}"
HARNESS_DIR = Path(__file__).resolve().parent
DRIVER_C = HARNESS_DIR / "render_driver.c"

SNR_PASS_DB = 90.0  # the parity bar (AGENTS.md section 2)

CC = os.environ.get("CC", "gcc")
CXX = os.environ.get("CXX", "g++")


# --- float32 raw I/O (stdlib only) ------------------------------------------
def read_f32(path: Path):
    data = path.read_bytes()
    n = len(data) // 4
    return list(struct.unpack("<%df" % n, data[: n * 4]))


# --- SNR ---------------------------------------------------------------------
def snr_db(reference, candidate):
    """Signal-to-noise ratio in dB of `candidate` relative to `reference`.
    Higher = more identical. Returns +inf for an exact match, and is symmetric
    enough for clustering. Vectors must be equal length."""
    if len(reference) != len(candidate):
        raise ValueError(f"length mismatch {len(reference)} != {len(candidate)}")
    sig = 0.0
    noise = 0.0
    for r, c in zip(reference, candidate):
        sig += r * r
        d = r - c
        noise += d * d
    if noise == 0.0:
        return float("inf")
    if sig == 0.0:
        # reference is silent but candidate is not -> worst case
        return float("-inf")
    return 10.0 * math.log10(sig / noise)


# --- worst-segment SER (REPORT-ONLY, nothing gates on it) -----------------------------------
SEG_LEN = 1024      # samples per segment, per channel
SEG_FLOOR = 1e-6    # near-silent floor: -60 dB below the channel's mean power (per sample)


def segment_snr_db(ref_chs, cand_chs, seg=SEG_LEN, floor=SEG_FLOOR):
    """Worst-segment SER of `cand_chs` vs `ref_chs` (lists of per-channel vectors, equal lengths)
    -> (db, channel, segment) of the lowest segment; (inf, None, None) when every segment's error is 0.

    Each channel is cut into `seg`-sample segments (the last one may be shorter); a segment scores
    10 log10(max(Eref, F) / Eerr), Eref / Eerr its reference and error energy and F = floor * P * len,
    P the channel's mean reference power per sample. A near-silent segment (Eref < F) is thus scored
    against the floor, not its own energy: its tiny reference would make rounding-level errors look like
    a loud error (a decay tail at -100 dB), so it drops out of the minimum unless its error is itself loud
    (within 90 dB of the floor, i.e. above -150 dB of the channel's level) -- a click in a silence still shows.
    A reference channel that is all zeros has F = 0, so any error in it is -inf, as in snr_db.

    Non-finite samples follow sweep.snr_x's rule: a position where both sides are NaN, or both the
    same infinity, is dropped (a NaN payload difference is not an error); any other non-finite position
    makes its segment -inf."""
    if len(ref_chs) != len(cand_chs):
        raise ValueError(f"channel mismatch {len(ref_chs)} != {len(cand_chs)}")
    best = (float("inf"), None, None)
    for ch, (ref, cand) in enumerate(zip(ref_chs, cand_chs)):
        if len(ref) != len(cand):
            raise ValueError(f"length mismatch {len(ref)} != {len(cand)}")
        n = len(ref)
        if not n:
            continue
        tot = sum(r * r for r in ref if math.isfinite(r))
        power = tot / n
        for k, i0 in enumerate(range(0, n, seg)):
            sig = noise = 0.0
            bad = False
            for r, c in zip(ref[i0:i0 + seg], cand[i0:i0 + seg]):
                if math.isfinite(r) and math.isfinite(c):
                    sig += r * r
                    d = r - c
                    noise += d * d
                elif not (r == c or (r != r and c != c)):
                    bad = True  # finite vs non-finite, +inf vs -inf, inf vs NaN
                    break
            if bad:
                db = float("-inf")
            elif noise == 0.0:
                continue
            else:
                ref_e = max(sig, floor * power * min(seg, n - i0))
                db = float("-inf") if ref_e == 0.0 else 10.0 * math.log10(ref_e / noise)
            if db < best[0]:
                best = (db, ch, k)
    return best


def snr_cluster(reference_renders, candidate_render):
    """Candidate-vs-reference score.

    `reference_renders`: list of N float vectors (hvcc's N builds).
    `candidate_render`:  one float vector (a pdlang render, or another
                         hvcc render for the self-consistency check).
    Returns the BEST SNR (dB) of the candidate against any reference build --
    i.e. "does the candidate land inside hvcc's cluster?" Cluster membership is
    best-match because hvcc itself is non-deterministic across builds."""
    best = float("-inf")
    for ref in reference_renders:
        s = snr_db(ref, candidate_render)
        if s > best:
            best = s
    return best


def intra_cluster_min_snr(renders):
    """Min pairwise SNR across hvcc's own N builds -- the self-consistency
    measurement. If this is high, the oracle correctly sees hvcc as a tight
    cluster and any real divergence will stand out."""
    worst = float("inf")
    pairs = 0
    for i in range(len(renders)):
        for j in range(i + 1, len(renders)):
            s = snr_db(renders[i], renders[j])
            pairs += 1
            if s < worst:
                worst = s
    return worst, pairs


# --- hvcc render -------------------------------------------------------------
# Opt-in seed pin. hvcc's `random` object
# (hv2ir/HLangRandom.py `reduce`) draws its C seed from PYTHON's global `random`
# module at every build: `int(random.uniform(-2147483647, 2147483648))`. Patches
# using it (via the pd2hv `noise~` abstraction) therefore render differently per
# build. With --hvcc-seed S the generation script runs `random.seed(S)` right
# before `hvcc.compile_dataflow`, so every build draws the SAME seed sequence.
# Without it, SEED_PIN_LINE is not inserted and no extra argv is passed.
SEED_PIN_LINE = "import random; random.seed(int(sys.argv[3]))\n"
CRANDOM_INIT_RE = re.compile(r"cRandom_init\(&\w+, (-?\d+)\)")


def hvcc_random_seeds(c_dir: Path):
    """The integer seeds hvcc baked into its generated C, in the order the
    `cRandom_init(&cRandom_<id>, <seed>)` calls appear in the Heavy_heavy
    constructor. Read from hvcc's OWN output (pdlang never re-implements
    Python's Mersenne Twister); these are what pdlang's --noise-seed takes."""
    text = (c_dir / "Heavy_heavy.cpp").read_text()
    return [int(m) for m in CRANDOM_INIT_RE.findall(text)]


def hvcc_generate_c(pd_path: Path, out_dir: Path, hvcc_seed=None):
    """Run mainline hvcc (in its venv) to emit C/C++ for the patch.
    `hvcc_seed` (int or None): opt-in pin of Python's `random` (see above)."""
    script = (
        "import sys, hvcc\n"
        "from pathlib import Path\n"
        "pd, out = Path(sys.argv[1]), Path(sys.argv[2])\n"
        + (SEED_PIN_LINE if hvcc_seed is not None else "")
        + "res = hvcc.compile_dataflow(pd, out, verbose=False)\n"
        "errs=[]\n"
        "for k,r in res.root.items():\n"
        "    if r.notifs.has_error: errs.append((k,[str(e) for e in r.notifs.errors]))\n"
        "assert not errs, errs\n"
        "print('C_OK')\n"
    )
    argv = [str(HVCC_VENV_PY), "-c", script, str(pd_path), str(out_dir)]
    if hvcc_seed is not None:
        argv.append(str(int(hvcc_seed)))
    r = subprocess.run(argv, capture_output=True, text=True)
    if r.returncode != 0 or "C_OK" not in r.stdout:
        raise RuntimeError(f"hvcc generation failed:\nSTDOUT:{r.stdout}\nSTDERR:{r.stderr}")
    return out_dir / "c"


def compile_renderer(c_dir: Path, exe_path: Path):
    """Compile hvcc-generated sources + our driver into a renderer with gcc/g++.
    Returns (exe_path, compile_log). Raises on failure."""
    srcs = sorted([p for p in c_dir.iterdir() if p.suffix in (".c", ".cpp")])
    # copy the driver in so relative includes ("Heavy_heavy.h") resolve
    driver_dst = c_dir / "render_driver.c"
    shutil.copy2(DRIVER_C, driver_dst)
    srcs.append(driver_dst)

    objs = []
    log = []
    for s in srcs:
        obj = s.with_suffix(".o")
        comp = CXX if s.suffix == ".cpp" else CC
        std = "-std=c++11" if s.suffix == ".cpp" else "-std=c11"
        cmd = [comp, "-c", "-O2", std, "-DHV_SIMD_NONE",
               "-Wno-unused-function", "-I", str(c_dir),
               "-o", str(obj), str(s)]
        p = subprocess.run(cmd, capture_output=True, text=True)
        log.append(" ".join(cmd))
        if p.returncode != 0:
            raise RuntimeError(f"compile failed: {' '.join(cmd)}\n{p.stderr}")
        objs.append(str(obj))
    # link with g++ (C++ runtime present in generated sources)
    link = [CXX, "-O2", "-o", str(exe_path)] + objs + ["-lm"]
    p = subprocess.run(link, capture_output=True, text=True)
    log.append(" ".join(link))
    if p.returncode != 0:
        raise RuntimeError(f"link failed: {' '.join(link)}\n{p.stderr}")
    return exe_path, "\n".join(log)


def render_once(pd_path: Path, work: Path, sr, bs, blocks, hvcc_seed=None, seeds_out=None):
    """One full hvcc build+render. Returns the float32 vector. When pinned
    (`hvcc_seed` not None) the seeds hvcc baked in are appended to `seeds_out`."""
    out_dir = work
    if out_dir.exists():
        shutil.rmtree(out_dir)
    out_dir.mkdir(parents=True)
    c_dir = hvcc_generate_c(pd_path, out_dir, hvcc_seed)
    if seeds_out is not None:
        seeds_out.append(hvcc_random_seeds(c_dir))
    exe = out_dir / "render"
    compile_renderer(c_dir, exe)
    f32 = out_dir / "out.f32"
    p = subprocess.run([str(exe), str(f32), str(sr), str(bs), str(blocks)],
                       capture_output=True, text=True)
    if p.returncode != 0:
        raise RuntimeError(f"render run failed (rc={p.returncode}): {p.stderr}")
    return read_f32(f32)


def f32_from_bytes(data: bytes):
    """read_f32 on bytes already in memory (same decoding)."""
    n = len(data) // 4
    return list(struct.unpack("<%df" % n, data[: n * 4]))


def refcache_code_inputs():
    """Key part: the files that generate, build and run hvcc for the native route."""
    return {"harness_py": refcache.file_sha(Path(__file__).resolve()),
            "render_driver_c": refcache.file_sha(DRIVER_C),
            "tools": {"CC": CC, "CXX": CXX, "PDLANG_HVCC_PY": str(HVCC_VENV_PY)}}


def render_once_cached(pd_path: Path, work: Path, sr, bs, blocks, hvcc_seed=None, seeds_out=None,
                       build_index=0):
    """render_once through the hvcc reference store. `off` (or an unusable store) = render_once exactly.
    Entry artifacts: out.f32 (the raw render) and seeds.json (the cRandom_init seeds of the generated C,
    recorded always so a caller that passes `seeds_out` gets them from a hit). A build whose C has a
    cRandom_init and no pinned seed is a random draw: returned, never stored."""
    if refcache.active() == "off":
        return render_once(pd_path, work, sr, bs, blocks, hvcc_seed, seeds_out)
    inputs = {"route": "native-render", "pd": refcache.pd_inputs(pd_path), "geom": [sr, bs, blocks],
              "hvcc_seed": hvcc_seed, "build": build_index, "code": refcache_code_inputs()}

    def build():
        seeds = []
        render_once(pd_path, work, sr, bs, blocks, hvcc_seed, seeds)
        random_draw = hvcc_seed is None and bool(seeds[0])
        return ({"out.f32": (work / "out.f32").read_bytes(),
                 "seeds.json": json.dumps(seeds[0]).encode()}, not random_draw)

    arts = refcache.lookup_or_build("native-render", inputs, build)
    if seeds_out is not None:
        seeds_out.append(json.loads(arts["seeds.json"]))
    return f32_from_bytes(arts["out.f32"])


def render_n(pd_path: Path, n, sr, bs, blocks, scratch: Path, hvcc_seed=None, seeds_out=None):
    renders = []
    for i in range(n):
        v = render_once_cached(pd_path, scratch / f"build{i}", sr, bs, blocks, hvcc_seed, seeds_out, i)
        renders.append(v)
    return renders


def gen_info(pd_path: Path, work: Path, hvcc_seed=None, analyze=None, analyze_src=""):
    """What `sweep.py sweep_row` reads of hvcc's generated C: {"seeds": the cRandom_init seeds,
    "fma_calls": __hv_fma_f( calls over Heavy_heavy.c*, "analysis": analyze(text of Heavy_heavy.cpp)}.
    Generates into `work` (recreated) unless the hvcc reference store has this key.

    Only VALUES are stored, never hvcc's C text: hvcc names every object with a fresh random id
    (`cRandom_ynGG1IpS` ...) at each build, so the text differs between two builds of the same
    patch and could not be compared byte for byte. `analyze` (JSON-serialisable
    result, name-independent) is the sweep's dead-fma pass (sweep.hvcc_dead_fmas); `analyze_src` is the text of that
    code and everything it uses, which is part of the key."""
    def fresh():
        if work.exists():
            shutil.rmtree(work)
        work.mkdir(parents=True)
        c_dir = hvcc_generate_c(pd_path, work, hvcc_seed)
        fma = sum(q.read_text().count("__hv_fma_f(") for q in Path(c_dir).glob("Heavy_heavy.c*"))
        seeds = hvcc_random_seeds(c_dir)
        cpp = (Path(c_dir) / "Heavy_heavy.cpp").read_bytes().decode("utf-8")
        # through JSON in every mode, so `off`, a miss and a hit hand the caller the same types
        return json.loads(json.dumps({"seeds": seeds, "fma_calls": fma,
                                      "analysis": analyze(cpp) if analyze else None}))

    if refcache.active() == "off":
        return fresh()
    inputs = {"route": "gen-info", "pd": refcache.pd_inputs(pd_path), "hvcc_seed": hvcc_seed,
              "analysis": refcache.sha_text(analyze_src) if analyze else None,
              "code": {"harness_py": refcache.file_sha(Path(__file__).resolve()),
                       "tools": {"PDLANG_HVCC_PY": str(HVCC_VENV_PY)}}}

    def build():
        d = fresh()
        return {"info.json": json.dumps(d, sort_keys=True).encode()}, not (hvcc_seed is None and bool(d["seeds"]))

    return json.loads(refcache.lookup_or_build("gen-info", inputs, build)["info.json"])


def main():
    ap = argparse.ArgumentParser(description="pdlang SNR-cluster parity oracle (hvcc self-check)")
    ap.add_argument("pd", help="path to a .pd patch")
    ap.add_argument("--n", type=int, default=1, help="number of independent hvcc builds (default 1; >= 2 adds the hvcc self-consistency check)")
    ap.add_argument("--sr", type=int, default=48000)
    ap.add_argument("--bs", type=int, default=480)
    ap.add_argument("--blocks", type=int, default=100)
    ap.add_argument("--candidate", default=None,
                    help="path to a candidate renderer executable (e.g. pdlang's). "
                         "If given, runs it with the same <out.f32> sr bs blocks "
                         "contract and reports snr_cluster(hvcc_builds, candidate).")
    ap.add_argument("--hvcc-seed", type=int, default=None,
                    help="OPT-IN: run random.seed(S) before hvcc.compile_dataflow in every "
                         "build, so hvcc's per-build `random` seed (noise~) is reproducible. "
                         "Absent = historical behaviour, byte-for-byte unchanged.")
    ap.add_argument("--print-hvcc-seeds", action="store_true",
                    help="with --hvcc-seed: generate hvcc C ONCE, print "
                         "'HVCC_SEEDS=<s1,s2,...>' (cRandom_init order; pdlang's --noise-seed "
                         "value) and exit 0 without rendering.")
    args = ap.parse_args()
    if args.print_hvcc_seeds and args.hvcc_seed is None:
        print("--print-hvcc-seeds requires --hvcc-seed", file=sys.stderr)
        return 2

    pd_path = Path(args.pd).resolve()
    if not pd_path.is_file():
        print(f"no such patch: {pd_path}", file=sys.stderr)
        return 2
    if hvcc_py_blocker():
        print(hvcc_py_blocker(), file=sys.stderr)
        return 3

    scratch = Path(os.environ.get("SCRATCH_DIR", tempfile.gettempdir())) / "pdlang_harness"
    print(f"patch       : {pd_path}")
    print(f"builds (N)  : {args.n}   sr={args.sr} bs={args.bs} blocks={args.blocks}")
    print(f"compiler    : CC={CC} CXX={CXX}")
    print(f"scratch     : {scratch}")

    if args.print_hvcc_seeds:
        out_dir = scratch / "seeds_only"
        if out_dir.exists():
            shutil.rmtree(out_dir)
        out_dir.mkdir(parents=True)
        seeds = hvcc_random_seeds(hvcc_generate_c(pd_path, out_dir, args.hvcc_seed))
        print(f"hvcc seed pin : {args.hvcc_seed}")
        print("HVCC_SEEDS=" + ",".join(str(s) for s in seeds))
        return 0

    seeds_out = [] if args.hvcc_seed is not None else None
    renders = render_n(pd_path, args.n, args.sr, args.bs, args.blocks, scratch,
                       args.hvcc_seed, seeds_out)
    lens = {len(r) for r in renders}
    print(f"render lens : {lens}  (samples per build)")
    if seeds_out is not None:
        print(f"hvcc seed pin : {args.hvcc_seed}")
        for i, sd in enumerate(seeds_out):
            print(f"hvcc random seeds (build {i}, cRandom_init order): {sd}")
        same = all(sd == seeds_out[0] for sd in seeds_out)
        print("hvcc seeds identical across builds:", "YES" if same else "NO")

    worst, pairs = intra_cluster_min_snr(renders)
    # Also exercise the candidate API: treat build 0 as a 'candidate' vs the rest.
    cand_best = snr_cluster(renders[1:], renders[0]) if args.n > 1 else float("inf")

    def fmt(x):
        return "inf" if x == float("inf") else f"{x:.2f}"

    print(f"intra-cluster min SNR over {pairs} pairs : {fmt(worst)} dB")
    print(f"candidate(build0) vs reference(rest)     : {fmt(cand_best)} dB")
    print(f"threshold                                : {SNR_PASS_DB} dB")

    ok = worst >= SNR_PASS_DB or worst == float("inf")
    print("RESULT      :", "PASS (hvcc is self-consistent)" if ok else "FAIL")

    if args.candidate:
        cand_path = Path(args.candidate).resolve()
        if not cand_path.is_file():
            print(f"CANDIDATE BLOCKER: no such executable {cand_path}", file=sys.stderr)
            return 4
        # The reference store can serve every hvcc render (render_n never runs), so the scratch dir may not exist yet.
        scratch.mkdir(parents=True, exist_ok=True)
        cand_out = scratch / "candidate_out.f32"
        if cand_out.exists():
            cand_out.unlink()
        print()
        print(f"candidate   : {cand_path}")
        r = subprocess.run([str(cand_path), str(cand_out), str(args.sr),
                            str(args.bs), str(args.blocks)],
                           capture_output=True, text=True)
        if r.returncode != 0:
            print(f"CANDIDATE run failed (rc={r.returncode}): {r.stderr}", file=sys.stderr)
            return 5
        print(f"candidate run: {r.stdout.strip()}")
        cand = read_f32(cand_out)
        # Length MUST match hvcc geometry before any SNR: a mismatch is a geometry bug, not a parity number.
        ref_len = len(renders[0])
        print(f"candidate len: {len(cand)}  (hvcc ref len: {ref_len})")
        if len(cand) != ref_len:
            print("CANDIDATE GEOMETRY BUG: length mismatch -- this is a geometry "
                  "error, NOT a parity number. SNR not computed.", file=sys.stderr)
            return 6
        cand_snr = snr_cluster(renders, cand)
        print(f"snr_cluster(hvcc, pdlang)                : {fmt(cand_snr)} dB")
        print(f"parity threshold                         : {SNR_PASS_DB} dB")
        cand_pass = (cand_snr >= SNR_PASS_DB) or (cand_snr == float("inf"))
        print("CANDIDATE RESULT :",
              "PASS (pdlang clusters with hvcc)" if cand_pass
              else f"SUB-THRESHOLD ({fmt(cand_snr)} dB < {SNR_PASS_DB} dB)")
        # candidate result governs exit code when a candidate is supplied
        return 0 if cand_pass else 1

    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
