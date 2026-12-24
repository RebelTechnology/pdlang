#!/usr/bin/env python3
"""libpd-mode crash check: compile every corpus patch with -fcompat=libpd.

    python3 tests/tools/pdcheck.py --bin <pdlang> [--corpus FILE ...] [--compat libpd|pdlang|hvcc|both]
                               [--jobs N] [--timeout S] [--out DIR] [--json FILE]

A pd-mode compile can panic (exit 101) on a patch that no rendering gate runs in that mode. This check compiles
each patch of tests/corpus/corpus.txt (the default corpus; rows parsed by sweep.parse_corpus, `@anchors` included),
and with no --corpus also the patch of each of hvcc mode's expected refusals (the compliance suite's
`refused` rows, tests/cases/hvrefused.mk), through the emits pdref and the driver use:

  drv  `pdlang -c <patch> -o x.o -fcompat=libpd [--noise-seed=..]`         (the public driver, native)
  mul  `pdlang render-emit-mul <patch> x.o x.ll -fcompat=libpd [--noise-seed=..]`  (sweep / pdref)
  ctx  `pdlang render-emit-ctx <patch> x.o x.ll -fcompat=libpd [--noise-seed=..]`

in parallel, each under a timeout. Verdict per emit:
  ok       exit 0
  refused  a clean refusal: exit 1..99 (not 101) with a diagnostic on stderr (driver 1; render 13/14/15)
  crashed  a panic (exit 101), a signal, a timeout, or a non-zero exit with no diagnostic
A missing patch file is reported and fails too (the corpus would be stale). Exit 0 iff nothing crashed and no
patch is missing. `--compat both` runs libpd and hvcc and lists the patches refused in one mode only (report).
"""
import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HARNESS = Path(__file__).resolve().parent
REPO = HARNESS.parent.parent
DEFAULT_CORPORA = [HARNESS.parent / "corpus" / "corpus.txt"]
# hvcc mode's expected refusals: the compliance suite's `refused` rows (tests/cases/hvrefused.mk), whose patches the
# default run also compiles, in every mode it checks.
REFUSED_ROWS = REPO / "tests" / "cases" / "hvrefused.mk"
REFUSED_PATCHES = REPO / "tests" / "patches" / "hvrefused"
ROW_TARGET = re.compile(r"^([\w.-]+)-hvcc:")


def refused_patches(rows=REFUSED_ROWS, folder=REFUSED_PATCHES):
    """The patches of the suite's hvcc-mode `refused` rows, as paths relative to the repository, in row order."""
    if not rows.is_file():
        return []
    names = [m.group(1) for m in map(ROW_TARGET.match, rows.read_text().splitlines()) if m]
    return [str((folder / f"{n}.pd").relative_to(REPO)) for n in names]
EMITS = ("drv", "mul", "ctx")
PANIC_EXIT = 101


def parse_corpora(corpora, anchor_dir):
    """The unique patch paths of the corpora, in first-seen order, parsed the way sweep.py parses rows.
    Returns (patches, errors): errors are the corpus lines sweep.py itself reports as broken."""
    sys.path.insert(0, str(HARNESS))
    import sweep as S  # noqa: E402  (read only; the row grammar lives there)
    patches, seen, errors = [], set(), []
    for c in corpora:
        for e in S.parse_corpus(Path(c), Path(anchor_dir)):
            if e.get("pd") is None:
                errors.append(f"{c}: {e.get('error') or e.get('name')}")
                continue
            if e["pd"] not in seen:
                seen.add(e["pd"])
                patches.append(e["pd"])
    return patches, errors


def emit_argv(binp, emit, patch, work, compat, n_noise):
    """The command line of one emit; `compat` is 'libpd' or 'hvcc' (passed explicitly either way)."""
    flag = [f"-fcompat={compat}"]
    o, ll = str(Path(work) / "x.o"), str(Path(work) / "x.ll")
    # the pinned seeds sweep.py's compare-bin passes (1234+i): without them every emit refuses a noise~ patch
    seed = ["--noise-seed=" + ",".join(str(1234 + i) for i in range(n_noise))] if n_noise else []
    if emit == "drv":
        return [str(binp), "-c", str(patch), "-o", o] + flag + seed
    sub = {"mul": "render-emit-mul", "ctx": "render-emit-ctx"}[emit]
    # The render kinds expose every receive: with `drv` (the public rule) both receive rules are crash-checked.
    return [str(binp), sub, str(patch), o, ll] + flag + seed + ["--host-receive-all"]


def first_panic(stderr):
    """The panic's location line plus its message (Rust prints them on two lines), else the first stderr line."""
    lines = [x for x in stderr.splitlines() if x.strip()]
    for i, x in enumerate(lines):
        if "panicked at" in x:
            msg = lines[i + 1].strip() if i + 1 < len(lines) and "panicked at" not in lines[i + 1] else ""
            return (x.strip() + (" " + msg if msg else ""))[:300]
    return (lines[0].strip() if lines else "")[:300]


def classify(rc, stderr, timed_out):
    """(verdict, detail) of one emit; verdict is ok / refused / crashed."""
    if timed_out:
        return "crashed", "timeout"
    if rc == 0:
        return "ok", ""
    if rc < 0:
        return "crashed", f"signal {-rc}: {first_panic(stderr)}"
    if rc == PANIC_EXIT:
        return "crashed", f"exit 101: {first_panic(stderr)}"
    if 1 <= rc <= 99 and stderr.strip():
        return "refused", first_panic(stderr)
    return "crashed", f"exit {rc} with no diagnostic" if not stderr.strip() else f"exit {rc}: {first_panic(stderr)}"


def _no_core():
    import resource
    resource.setrlimit(resource.RLIMIT_CORE, (0, 0))


def run_emit(binp, emit, patch, compat, timeout, out):
    p = Path(patch).resolve()
    if not p.is_file():
        return {"patch": patch, "emit": emit, "compat": compat, "verdict": "missing", "detail": "no such file"}
    n_noise = p.read_text(errors="replace").count("noise~")
    work = tempfile.mkdtemp(prefix=f"{emit}-", dir=out)
    argv = emit_argv(binp, emit, p, work, compat, n_noise)
    timed_out, rc, err = False, None, ""
    try:
        # cwd = the throw-away work dir and no core files: a crash must not litter the tree being gated
        r = subprocess.run(argv, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE,
                           timeout=timeout, cwd=work, preexec_fn=_no_core)
        rc, err = r.returncode, r.stderr.decode(errors="replace")
    except subprocess.TimeoutExpired as ex:  # subprocess.run kills the child before raising
        timed_out, err = True, (ex.stderr or b"").decode(errors="replace")
    finally:
        shutil.rmtree(work, ignore_errors=True)
    verdict, detail = classify(rc, err, timed_out)
    return {"patch": patch, "emit": emit, "compat": compat, "rc": rc, "verdict": verdict, "detail": detail}


def run_all(binp, patches, compats, jobs, timeout, out):
    tasks = [(c, p, e) for c in compats for p in patches for e in EMITS]
    with ThreadPoolExecutor(max_workers=jobs) as ex:
        return list(ex.map(lambda t: run_emit(binp, t[2], t[1], t[0], timeout, out), tasks))


def tally(results, compat):
    rs = [r for r in results if r["compat"] == compat]
    n = {k: sum(1 for r in rs if r["verdict"] == k) for k in ("ok", "refused", "crashed", "missing")}
    n["patches"] = len({r["patch"] for r in rs})
    n["emits"] = len(rs)
    n["refused_patches"] = sorted({r["patch"] for r in rs if r["verdict"] == "refused"})
    n["crashed_patches"] = sorted({r["patch"] for r in rs if r["verdict"] == "crashed"})
    return n


def refused_only_in(results, a, b):
    """Patches with at least one emit refused in mode `a` that is not refused (ok) in mode `b`."""
    v = {(r["compat"], r["patch"], r["emit"]): r["verdict"] for r in results}
    return sorted({p for (c, p, e), x in v.items() if c == a and x == "refused" and v.get((b, p, e)) == "ok"})


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--bin", default=os.path.join(os.environ.get("CARGO_TARGET_DIR", ""), "debug", "pdlang"))
    ap.add_argument("--corpus", action="append",
                    help="a corpus file (repeatable; default tests/corpus/corpus.txt and the suite's hvcc refused rows)")
    ap.add_argument("--compat", choices=("libpd", "pdlang", "hvcc", "both"), default="libpd")
    ap.add_argument("--jobs", type=int, default=8)
    ap.add_argument("--timeout", type=float, default=120.0, help="seconds per emit (default 120)")
    ap.add_argument("--out", default=os.path.join(os.environ.get("SCRATCH_DIR", tempfile.gettempdir()),
                                                  "pdlang_pdcheck"))
    ap.add_argument("--json", help="write every emit's verdict here")
    a = ap.parse_args(argv)
    t0 = time.time()
    binp = Path(a.bin)
    if not (binp.is_file() and os.access(binp, os.X_OK)):
        print(f"pdcheck: FAIL (no executable pdlang at {binp})")
        return 2
    out = Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    patches, cerr = parse_corpora(a.corpus or DEFAULT_CORPORA, out / "anchors")
    if not a.corpus:
        patches += [p for p in refused_patches() if p not in patches]
    compats = ("libpd", "hvcc") if a.compat == "both" else (a.compat,)
    results = run_all(binp, patches, compats, a.jobs, a.timeout, out)
    bad = False
    for e in cerr:
        print(f"CORPUS-ERROR {e}")
    for r in results:
        if r["verdict"] in ("crashed", "missing"):
            bad = True
            print(f"{r['patch']} crash {r['compat']} {r['emit']}: {r['detail']}" if r["verdict"] == "crashed"
                  else f"{r['patch']} MISSING ({r['compat']} {r['emit']})")
    for c in compats:
        n = tally(results, c)
        print(f"pdcheck compat={c}: patches={n['patches']} emits={n['emits']} ok={n['ok']} refused={n['refused']} "
              f"crashed={n['crashed']} missing={n['missing']} (patches refused={len(n['refused_patches'])} "
              f"crashed={len(n['crashed_patches'])})")
    if a.compat == "both":
        for x, y in (("libpd", "hvcc"), ("hvcc", "libpd")):
            only = refused_only_in(results, x, y)
            print(f"refused only in {x} mode ({len(only)} patches; an emit refused in {x}, ok in {y}):")
            for p in only:
                d = next(r["detail"] for r in results if r["patch"] == p and r["compat"] == x
                         and r["verdict"] == "refused")
                print(f"  {p}: {d[:200]}")
    if a.json:
        Path(a.json).write_text(json.dumps({"bin": str(binp), "compat": a.compat, "wall_s": round(time.time() - t0, 1),
                                            "results": results}, indent=1))
    print(f"pdcheck wall time: {time.time() - t0:.0f} s")
    print("pdcheck: FAIL (a pd-mode emit crashed or a patch is missing; listed above)" if bad else "pdcheck: PASS")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
