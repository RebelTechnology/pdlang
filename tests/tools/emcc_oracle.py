#!/usr/bin/env python3
"""pdlang wasm parity oracle: hvcc-on-emscripten.

The wasm leg's baseline is hvcc's generated C compiled with **emscripten/emcc**
and RUN as wasm -- not hvcc built natively with gcc/glibc (that is what
harness.py does, and it stays the native/ARM oracle). It is the wasm oracle of
the corpus sweep (tests/tools/sweep.py) and the other harness legs vs hvcc.

TWO MODES (same flags, same sources, same output):
  * in-container (default when PDLANG_CONTAINER=1 and $EMCC is executable, i.e.
    inside the build image): emcc 6.0.13 is called DIRECTLY from the image's
    /opt/emsdk (ci/Dockerfile pins it), using the image's own cache (writable by
    any uid) and the image's wasmtime ($WASMTIME, v50). No docker needed.
  * host docker (default elsewhere, or EMCC_MODE=docker): every emcc/em++ call
    runs in `docker run owlprogram:develop` as below.
  Force one with EMCC_MODE=direct|docker.

Pipeline, per build (N independent builds, like harness.py):
  1. hvcc C generation: harness.hvcc_generate_c (the SAME function harness.py
     uses, imported read-only), incl. the opt-in `--hvcc-seed` pin.
  2. compile with emcc 6.0.13 from the Docker image `owlprogram:develop`
     (`/opt/emsdk/upstream/emscripten/emcc`, `em++` for the .cpp files), run as
     the HOST uid:gid so nothing becomes root-owned. Per-source flags are
     exactly harness.py::compile_renderer's: `-c -O2 -std=c11|-std=c++11
     -DHV_SIMD_NONE -Wno-unused-function -I <c_dir>`; link `em++ -O2
     -sSTANDALONE_WASM`. Sources: every generated .c/.cpp + the UNMODIFIED
     tests/tools/render_driver.c.
  3. run under wasmtime (`wasmtime run render.wasm <out> sr bs blocks`): the
     image's v50 in-container, $WASMTIME / the host v13 in docker mode;
     geometry sr 48000 / bs 480 / 100 blocks by default.

Output-path adaptation (glue only, no DSP): emscripten's STANDALONE_WASM libc
does not implement `open()` (fopen returns NULL, errno 63, measured), so the
driver's `fopen(argv[1])` cannot reach the host filesystem even with a wasmtime
`--dir` preopen. Instead of editing render_driver.c, its compile alone gets
`-include oracle_stdio.h` (generated into the build dir, NOT in the tree):
`fopen` -> stdout, `fclose` -> fflush, `printf` -> stderr. The float32 stream
therefore arrives on stdout (exactly like tests/tools/wasm_candidate.sh's
contract) and the driver's "OK channels=..." line on stderr. The hvcc sources
are compiled without it.

emcc cache (docker mode only): the image's cache (/opt/emsdk/upstream/emscripten/cache) is owned
by another uid and emcc needs to write to it, so it is copied ONCE (inside the
container) to <scratch>/pdlang_emcc_oracle/emcache and passed as EM_CACHE. The
copy is the image's prebuilt sysroot verbatim; nothing is rebuilt.

Candidate contract == harness.py's: `--candidate <exe>` is run as
`<exe> <out.f32> <sr> <bs> <blocks>` (so tests/tools/wasm_candidate.sh with
PDLANG_WASM=<render.wasm> works unchanged). Reported side by side:
  * snr_cluster(emcc_hvcc, candidate)   -- the wasm oracle (governs exit code)
  * snr_cluster(native_hvcc, candidate) -- harness.py's path (render_n), for
                                          comparison only (skip: --no-native)
plus the oracle self-validation: emcc intra-cluster, native intra-cluster,
emcc-vs-native SNR / max|diff| / differing-sample count.

Usage:
    python3 tests/tools/emcc_oracle.py <patch.pd> [--n 4] [--hvcc-seed S]
        [--candidate <exe>] [--no-native] [--json <out.json>]
        [--sr 48000 --bs 480 --blocks 100]
Exit 0 iff (with --candidate) the candidate clusters with the emcc oracle
(>= 90 dB), else iff the emcc oracle is self-consistent. 1 = sub-threshold;
2..6 = usage / blocker / geometry errors (as harness.py).
Env: EMCC_MODE (direct|docker), EMCC / EMXX (direct mode; set by the image),
EMCC_IMAGE (docker mode, default owlprogram:develop), WASMTIME, SCRATCH_DIR, DOCKER.
"""

import argparse
import json
import os
import shutil
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

HARNESS_DIR = Path(__file__).resolve().parent
sys.dont_write_bytecode = True  # importing harness must not leave __pycache__ in the tree
sys.path.insert(0, str(HARNESS_DIR))
import harness  # noqa: E402  (read-only import of the public oracle functions)
import refcache  # noqa: E402  (the hvcc reference store)

EMCC_IMAGE = os.environ.get("EMCC_IMAGE", "owlprogram:develop")
DOCKER = os.environ.get("DOCKER", "docker")
EMCC = os.environ.get("EMCC", "/opt/emsdk/upstream/emscripten/emcc")
EMXX = os.environ.get("EMXX", "/opt/emsdk/upstream/emscripten/em++")
IMAGE_CACHE = "/opt/emsdk/upstream/emscripten/cache"
_IN_IMAGE = os.environ.get("PDLANG_CONTAINER") == "1" and os.access(EMCC, os.X_OK)
MODE = os.environ.get("EMCC_MODE") or ("direct" if _IN_IMAGE else "docker")
if MODE not in ("direct", "docker"):
    raise SystemExit(f"EMCC_MODE must be direct|docker, not {MODE!r}")
WASMTIME = os.environ.get("WASMTIME") or (
    "/opt/wasmtime/wasmtime" if os.access("/opt/wasmtime/wasmtime", os.X_OK) else
    str(Path.home() / ".local/wasm-toolchain/wasmtime-v13.0.0-x86_64-linux/wasmtime"))
COMPILE_FLAGS = ["-O2", "-DHV_SIMD_NONE", "-Wno-unused-function"]
LINK_FLAGS = ["-O2", "-sSTANDALONE_WASM"]

ORACLE_STDIO_H = """\
/* emcc_oracle.py glue (driver compile ONLY): STANDALONE_WASM has no open(),
 * so the driver's output file becomes stdout and its status line stderr. */
#include <stdio.h>
static FILE *oracle_fopen(const char *p, const char *m) { (void)p; (void)m; return stdout; }
static int oracle_fclose(FILE *f) { return fflush(f); }
#define fopen oracle_fopen
#define fclose oracle_fclose
#define printf(...) fprintf(stderr, __VA_ARGS__)
"""


def fmt(x):
    if x == float("inf"):
        return "inf"
    if x == float("-inf"):
        return "-inf"
    return f"{x:.2f}"


def _em_base(scratch: Path, workdir: Path):
    """Command prefix that runs an emcc-side command: nothing (direct) or docker run."""
    if MODE == "direct":
        return []
    return [DOCKER, "run", "--rm", "-u", f"{os.getuid()}:{os.getgid()}",
            "-e", f"EM_CACHE={scratch / 'emcache'}",
            "-v", f"{scratch}:{scratch}", "-w", str(workdir), EMCC_IMAGE]


def toolchain_info(scratch: Path):
    """Image id + emcc + wasmtime versions (recorded with every run)."""
    if MODE == "direct":
        ver = subprocess.run([EMCC, "--version"], capture_output=True, text=True)
        wt = subprocess.run([WASMTIME, "--version"], capture_output=True, text=True)
        return {
            "mode": "direct (in-container)",
            "image": os.environ.get("PDLANG_IMAGE", "?"),
            "image_id": "(inside the image; record it on the host: ci/container.sh image-id)",
            "emcc_version": (ver.stdout.splitlines() or ["?"])[0],
            "wasmtime": wt.stdout.strip() or wt.stderr.strip(),
            "compile_flags": COMPILE_FLAGS + ["-std=c11 (.c) | -std=c++11 (.cpp)"],
            "link_flags": LINK_FLAGS,
        }
    img = subprocess.run([DOCKER, "image", "inspect", EMCC_IMAGE, "--format",
                          "{{.Id}} repo_digests={{json .RepoDigests}} created={{.Created}}"],
                         capture_output=True, text=True)
    if img.returncode != 0:
        raise RuntimeError(f"docker image {EMCC_IMAGE} not available: {img.stderr}")
    ver = subprocess.run(_em_base(scratch, scratch) + [EMCC, "--version"],
                         capture_output=True, text=True)
    wt = subprocess.run([WASMTIME, "--version"], capture_output=True, text=True)
    return {
        "mode": "docker",
        "image": EMCC_IMAGE,
        "image_id": img.stdout.strip(),
        "emcc_version": (ver.stdout.splitlines() or ["?"])[0],
        "wasmtime": wt.stdout.strip() or wt.stderr.strip(),
        "compile_flags": COMPILE_FLAGS + ["-std=c11 (.c) | -std=c++11 (.cpp)"],
        "link_flags": LINK_FLAGS,
    }


def ensure_cache(scratch: Path):
    if MODE == "direct":
        return Path(IMAGE_CACHE)  # the image's own cache (ci/Dockerfile makes it writable)
    cache = scratch / "emcache"
    if (cache / ".oracle_copied").is_file():
        return cache
    if cache.exists():
        shutil.rmtree(cache)
    r = subprocess.run(_em_base(scratch, scratch) +
                       ["sh", "-c", f"cp -r {IMAGE_CACHE} {cache} && touch {cache}/.oracle_copied"],
                       capture_output=True, text=True)
    if r.returncode != 0:
        raise RuntimeError(f"emcc cache copy failed: {r.stderr}")
    return cache


def compile_renderer_emcc(c_dir: Path, wasm_path: Path, scratch: Path):
    """emcc analogue of harness.compile_renderer: same sources, same defines."""
    srcs = sorted([p for p in c_dir.iterdir() if p.suffix in (".c", ".cpp")])
    driver_dst = c_dir / "render_driver.c"
    shutil.copy2(harness.DRIVER_C, driver_dst)
    (c_dir / "oracle_stdio.h").write_text(ORACLE_STDIO_H)
    srcs.append(driver_dst)
    cmds, objs = [], []
    for s in srcs:
        obj = s.with_suffix(".em.o")
        comp = EMXX if s.suffix == ".cpp" else EMCC
        std = "-std=c++11" if s.suffix == ".cpp" else "-std=c11"
        extra = ["-include", str(c_dir / "oracle_stdio.h")] if s == driver_dst else []
        cmds.append([comp, "-c"] + COMPILE_FLAGS[:1] + [std] + COMPILE_FLAGS[1:] +
                    extra + ["-I", str(c_dir), "-o", str(obj), str(s)])
        objs.append(str(obj))
    cmds.append([EMXX] + LINK_FLAGS + ["-o", str(wasm_path)] + objs)
    script = " && ".join(" ".join(c) for c in cmds)
    r = subprocess.run(_em_base(scratch, c_dir) + ["sh", "-c", script],
                       capture_output=True, text=True, cwd=str(c_dir))
    if r.returncode != 0:
        raise RuntimeError(f"emcc build failed:\n{script}\n{r.stdout}\n{r.stderr}")
    return wasm_path, "\n".join(" ".join(c) for c in cmds)


def run_wasm(wasm: Path, out: Path, sr, bs, blocks):
    with open(out, "wb") as f:
        p = subprocess.run([WASMTIME, "run", str(wasm), str(out), str(sr), str(bs), str(blocks)],
                           stdout=f, stderr=subprocess.PIPE, text=False)
    err = p.stderr.decode(errors="replace").strip()
    if p.returncode != 0:
        raise RuntimeError(f"wasmtime run failed (rc={p.returncode}): {err}")
    return err


def render_once_emcc(pd_path: Path, work: Path, scratch: Path, sr, bs, blocks,
                     hvcc_seed=None, seeds_out=None):
    if work.exists():
        shutil.rmtree(work)
    work.mkdir(parents=True)
    c_dir = harness.hvcc_generate_c(pd_path, work, hvcc_seed)
    if seeds_out is not None:
        seeds_out.append(harness.hvcc_random_seeds(c_dir))
    wasm = work / "render.wasm"
    compile_renderer_emcc(c_dir, wasm, scratch)
    status = run_wasm(wasm, work / "out.f32", sr, bs, blocks)
    v = harness.read_f32(work / "out.f32")
    return v, status


def render_once_emcc_cached(pd_path: Path, work: Path, scratch: Path, sr, bs, blocks,
                            hvcc_seed=None, seeds_out=None, build_index=0):
    """render_once_emcc through the hvcc reference store. `off` (or an unusable store) =
    render_once_emcc exactly. Entry artifacts: out.f32 (wasmtime's stdout), status.txt (the driver's
    stderr line, the 2nd return value), seeds.json. A random draw (hvcc `random`, no pinned seed) is
    returned, never stored."""
    if refcache.active() == "off":
        return render_once_emcc(pd_path, work, scratch, sr, bs, blocks, hvcc_seed, seeds_out)
    inputs = {"route": "emcc-render", "pd": refcache.pd_inputs(pd_path), "geom": [sr, bs, blocks],
              "hvcc_seed": hvcc_seed, "build": build_index,
              "code": dict(harness.refcache_code_inputs(),
                           emcc_oracle_py=refcache.file_sha(Path(__file__).resolve()),
                           tools=dict(harness.refcache_code_inputs()["tools"], EMCC_MODE=MODE, EMCC=EMCC,
                                      EMXX=EMXX, WASMTIME=WASMTIME, EMCC_IMAGE=EMCC_IMAGE))}

    def build():
        seeds = []
        _v, status = render_once_emcc(pd_path, work, scratch, sr, bs, blocks, hvcc_seed, seeds)
        random_draw = hvcc_seed is None and bool(seeds[0])
        return ({"out.f32": (work / "out.f32").read_bytes(), "status.txt": status.encode("utf-8"),
                 "seeds.json": json.dumps(seeds[0]).encode()}, not random_draw)

    arts = refcache.lookup_or_build("emcc-render", inputs, build)
    if seeds_out is not None:
        seeds_out.append(json.loads(arts["seeds.json"]))
    return harness.f32_from_bytes(arts["out.f32"]), arts["status.txt"].decode("utf-8")


def render_n_emcc(pd_path, n, sr, bs, blocks, scratch, hvcc_seed=None, seeds_out=None):
    renders, status = [], ""
    for i in range(n):
        v, status = render_once_emcc_cached(pd_path, scratch / f"emcc_build{i}", scratch,
                                            sr, bs, blocks, hvcc_seed, seeds_out, i)
        renders.append(v)
    return renders, status


def diff_stats(a, b):
    """max|a-b| and count of samples whose float32 bit patterns differ."""
    ndiff, maxd = 0, 0.0
    for x, y in zip(a, b):
        if struct.pack("<f", x) != struct.pack("<f", y):
            ndiff += 1
            d = abs(x - y)
            if d > maxd:
                maxd = d
    return maxd, ndiff


def best_ref(refs, cand):
    best_i, best = 0, float("-inf")
    for i, r in enumerate(refs):
        s = harness.snr_db(r, cand)
        if s > best:
            best_i, best = i, s
    return best_i, best


def main():
    ap = argparse.ArgumentParser(description="pdlang wasm oracle: hvcc C built with emcc, run under wasmtime")
    ap.add_argument("pd")
    ap.add_argument("--n", type=int, default=1)  # >= 2 adds the hvcc self-consistency check
    ap.add_argument("--sr", type=int, default=48000)
    ap.add_argument("--bs", type=int, default=480)
    ap.add_argument("--blocks", type=int, default=100)
    ap.add_argument("--candidate", default=None,
                    help="candidate renderer, run as <exe> <out.f32> sr bs blocks (harness.py contract)")
    ap.add_argument("--hvcc-seed", type=int, default=None, help="as harness.py --hvcc-seed")
    ap.add_argument("--no-native", action="store_true", help="skip the native-hvcc comparison")
    ap.add_argument("--json", default=None, help="write all measured numbers to this file")
    args = ap.parse_args()

    pd_path = Path(args.pd).resolve()
    if not pd_path.is_file():
        print(f"no such patch: {pd_path}", file=sys.stderr)
        return 2
    if harness.hvcc_py_blocker():
        print(harness.hvcc_py_blocker(), file=sys.stderr)
        return 3
    scratch = Path(os.environ.get("SCRATCH_DIR", tempfile.gettempdir())).resolve() / "pdlang_emcc_oracle"
    scratch.mkdir(parents=True, exist_ok=True)
    ensure_cache(scratch)
    info = toolchain_info(scratch)
    res = {"patch": str(pd_path), "n": args.n, "geometry": [args.sr, args.bs, args.blocks],
           "hvcc_seed": args.hvcc_seed, "toolchain": info}
    print(f"patch        : {pd_path}")
    print(f"builds (N)   : {args.n}   sr={args.sr} bs={args.bs} blocks={args.blocks}")
    print(f"emcc mode    : {info['mode']}")
    print(f"emcc image   : {info['image']}  id {info['image_id']}")
    print(f"emcc         : {info['emcc_version']}")
    print(f"wasmtime     : {info['wasmtime']}")
    print(f"flags        : compile {' '.join(COMPILE_FLAGS)} -std=c11|c++11 ; link {' '.join(LINK_FLAGS)}")
    print(f"scratch      : {scratch}")

    seeds = [] if args.hvcc_seed is not None else None
    em, status = render_n_emcc(pd_path, args.n, args.sr, args.bs, args.blocks, scratch,
                               args.hvcc_seed, seeds)
    lens = {len(r) for r in em}
    print(f"emcc render  : lens {lens}; driver: {status}")
    if seeds is not None:
        same = all(s == seeds[0] for s in seeds)
        print(f"hvcc seeds   : pin {args.hvcc_seed}; build0 {seeds[0]}; identical across builds: {'YES' if same else 'NO'}")
        res["hvcc_seeds"] = seeds
        res["hvcc_seeds_identical"] = same
    em_intra, pairs = harness.intra_cluster_min_snr(em)
    print(f"emcc intra-cluster min SNR ({pairs} pairs) : {fmt(em_intra)} dB")
    res["emcc_intra"] = em_intra
    em_ok = em_intra >= harness.SNR_PASS_DB

    nat = None
    if not args.no_native:
        nat = harness.render_n(pd_path, args.n, args.sr, args.bs, args.blocks,
                               scratch / "native", args.hvcc_seed, None)
        nat_intra, _ = harness.intra_cluster_min_snr(nat)
        x = harness.snr_cluster(nat, em[0])
        maxd, nd = diff_stats(nat[0], em[0]) if len(nat[0]) == len(em[0]) else (None, None)
        print(f"native intra-cluster min SNR             : {fmt(nat_intra)} dB")
        print(f"snr_cluster(native_hvcc, emcc_hvcc b0)   : {fmt(x)} dB; "
              f"max|diff| {maxd!r}; differing samples {nd}/{len(em[0])}")
        res.update(native_intra=nat_intra, emcc_vs_native=x, emcc_vs_native_maxdiff=maxd,
                   emcc_vs_native_ndiff=nd, nsamples=len(em[0]))

    rc = 0 if em_ok else 1
    if args.candidate:
        cand_path = Path(args.candidate).resolve()
        if not cand_path.is_file():
            print(f"CANDIDATE BLOCKER: no such executable {cand_path}", file=sys.stderr)
            return 4
        cand_out = scratch / "candidate_out.f32"
        if cand_out.exists():
            cand_out.unlink()
        r = subprocess.run([str(cand_path), str(cand_out), str(args.sr), str(args.bs), str(args.blocks)],
                           capture_output=True, text=True)
        if r.returncode != 0:
            print(f"CANDIDATE run failed (rc={r.returncode}): {r.stderr}", file=sys.stderr)
            return 5
        cand = harness.read_f32(cand_out)
        print(f"candidate    : {cand_path} -> {len(cand)} samples (ref {len(em[0])})")
        if len(cand) != len(em[0]):
            print("CANDIDATE GEOMETRY BUG: length mismatch -- not a parity number.", file=sys.stderr)
            return 6
        c_em = harness.snr_cluster(em, cand)
        bi, _ = best_ref(em, cand)
        maxd, nd = diff_stats(em[bi], cand)
        print(f"snr_cluster(emcc_hvcc, candidate)        : {fmt(c_em)} dB; "
              f"max|diff| {maxd!r}; differing samples {nd}")
        res.update(cand_vs_emcc=c_em, cand_vs_emcc_maxdiff=maxd, cand_vs_emcc_ndiff=nd)
        if nat is not None:
            c_nat = harness.snr_cluster(nat, cand)
            bi, _ = best_ref(nat, cand)
            maxd, nd = diff_stats(nat[bi], cand)
            print(f"snr_cluster(native_hvcc, candidate)      : {fmt(c_nat)} dB; "
                  f"max|diff| {maxd!r}; differing samples {nd}  (transition number)")
            res.update(cand_vs_native=c_nat, cand_vs_native_maxdiff=maxd, cand_vs_native_ndiff=nd)
        ok = c_em >= harness.SNR_PASS_DB
        print("CANDIDATE RESULT (emcc oracle):",
              "PASS" if ok else f"SUB-THRESHOLD ({fmt(c_em)} dB < {harness.SNR_PASS_DB} dB)")
        rc = 0 if ok else 1
    else:
        print("RESULT       :", "PASS (emcc hvcc is self-consistent)" if em_ok else "FAIL")
    res["rc"] = rc
    if args.json:
        Path(args.json).write_text(json.dumps(res, indent=1, default=str))
    return rc


if __name__ == "__main__":
    sys.exit(main())
