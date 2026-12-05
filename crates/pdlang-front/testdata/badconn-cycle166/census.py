#!/usr/bin/env python3
"""Cycle 166 (B57): a census of bad `#X connect` records (a box, outlet or inlet that does not exist).

For every root patch of harness/corpus.txt, the OWL library (harness/plib/main-files.txt under $PDLANG_PLIB_SRC),
FascinationMachine I-V ($PDLANG_FM_SRC) and hvcc's tests/pd/** ($PDLANG_HVCC_SRC), it records
  * vanilla Pd 0.56-5's verdict: every "... connection failed" console line libpd posts while opening the patch
    (harness/pd_render_driver.c, one 64-frame block; `canvas_connect` posts it and drops the connection);
  * pdlang's: the `pdlang: warning: ... the connection is dropped` lines of `-fcompat=libpd` and the
    `hvcc refuses the patch` errors of `-fcompat=hvcc` (the binary given with --bin).
A row agrees when Pd's count equals pdlang's libpd-mode count and hvcc mode refuses exactly as many.

Run in the image (paths in the worktree or $SCRATCH_DIR):
  ci/container.sh run python3 crates/pdlang-front/testdata/badconn-cycle166/census.py --bin <pdlang> --out <dir>
Writes <dir>/census.tsv (one row per patch) and prints the rows with a bad connect and every disagreement.
"""
import argparse
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
sys.path.insert(0, str(ROOT / "harness"))
sys.path.insert(0, str(ROOT / "harness" / "plib"))

FM_DEFAULT = "/work/crew/workspace/owl-patch-repos/FascinationMachine"
HVCC_DEFAULT = "/work/crew/workspace/owl-hvcc-migration/upstream/hvcc"


def corpus_rows():
    """The .pd paths of harness/corpus.txt (an `orig => variant` entry gives both; `@anchors` is skipped)."""
    out = []
    for line in (ROOT / "harness" / "corpus.txt").read_text().splitlines():
        line = line.split("#", 1)[0].strip()
        if not line or line.startswith("@"):
            continue
        for part in line.split("=>"):
            tok = part.split()
            if tok and tok[0].endswith(".pd"):
                p = Path(tok[0])
                out.append(p if p.is_absolute() else ROOT / p)
    return out


def plib_rows():
    import inventory as inv
    corpus = inv.corpus_dir()
    return [corpus / s / f for s, (f, _) in inv.read_map().items()]


def fm_rows():
    fm = Path(os.environ.get("PDLANG_FM_SRC", FM_DEFAULT))
    return [fm / f"FascinationMachine{n}.pd" for n in ("I", "II", "III", "IV", "V")]


def hvcc_rows():
    hv = Path(os.environ.get("PDLANG_HVCC_SRC", HVCC_DEFAULT))
    return sorted((hv / "tests" / "pd").rglob("*.pd"))


def dup_connects(p):
    """Duplicate `#X connect` records (Pd: "io pair already connected", the second is dropped) in `p` and in each
    `.pd` of its directory whose stem is a box class of `p` (its abstractions), per canvas."""
    files = [p]
    text = p.read_text(errors="replace")
    for q in p.parent.glob("*.pd"):
        if q != p and re.search(r"#X obj \S+ \S+ " + re.escape(q.stem) + r"[ ;]", text):
            files.append(q)
    n = 0
    for f in files:
        stack = [set()]
        for rec in f.read_text(errors="replace").split(";\n"):
            r = " ".join(rec.split())
            if r.startswith("#N canvas"):
                stack.append(set())
            elif r.startswith("#X restore") and len(stack) > 1:
                stack.pop()
            elif r.startswith("#X connect"):
                if r in stack[-1]:
                    n += 1
                stack[-1].add(r)
    return n


def run(cmd, timeout=60):
    try:
        p = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout)
        return p.returncode, p.stdout + p.stderr
    except subprocess.TimeoutExpired:
        return "timeout", ""


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", required=True)
    ap.add_argument("--out", required=True)
    a = ap.parse_args()
    out = Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    import pdref
    drv = pdref.build_pd_driver(out)
    sets = [("corpus", corpus_rows()), ("plib", plib_rows()), ("fm", fm_rows()), ("hvcc-tests", hvcc_rows())]
    rows, seen = [], set()
    for name, paths in sets:
        for p in paths:
            key = (name, str(p))
            if key in seen:
                continue
            seen.add(key)
            if not p.is_file():
                rows.append((name, str(p), "missing", "", "", "", "", "", ""))
                continue
            rc, txt = run([str(drv), str(p), str(out / "x.f32"), "48000", "64", "1", "2"])
            pd_lines = [l.replace("pd_print: ", "").strip() for l in txt.splitlines() if "connection failed" in l]
            rc1, t1 = run([a.bin, str(p), "-fcompat=libpd", "-o", str(out / "x.o")])
            w = [l for l in t1.splitlines() if l.startswith("pdlang: warning:") and "connection is dropped" in l]
            rc2, t2 = run([a.bin, str(p), "-fcompat=hvcc", "-o", str(out / "y.o")])
            h = [l for l in t2.splitlines() if "hvcc refuses the patch" in l]
            dups = dup_connects(p)
            hvobj = "@hv_obj" in p.read_text(errors="replace")
            hv_lines = sum(1 for l in pd_lines if hvobj and "canvas" in l.rsplit("(", 1)[-1])
            # Pd's lines that are a missing box / outlet / inlet: not a duplicate pair, not an `@hv_obj` box (an
            # hvcc-only sub-patch Pd gives no lets; pdlang reads it as hvcc in every mode)
            expect = len(pd_lines) - dups - hv_lines
            agree = "yes" if expect == len(w) == len(h) else "NO"
            rows.append((name, str(p), str(len(pd_lines)), str(dups), str(hv_lines), str(len(w)), str(len(h)),
                         agree, " | ".join(pd_lines + [re.sub(r"^pdlang: warning: \S+?:", ":", x) for x in w])))
    with open(out / "census.tsv", "w") as f:
        f.write("set\tpatch\tpd_failed\tpd_duplicate\tpd_hv_obj\tpdlang_libpd_dropped\tpdlang_hvcc_refused\tagree"
                "\tlines\n")
        for r in rows:
            f.write("\t".join(r) + "\n")
    n = {k: sum(1 for r in rows if r[0] == k) for k, _ in sets}
    print("census:", ", ".join(f"{k} {v} patches" for k, v in n.items()))
    print("set\tpatch\tpd_failed\tpd_duplicate\tpd_hv_obj\tpdlang_libpd_dropped\tpdlang_hvcc_refused\tagree")
    for r in rows:
        if r[2] == "missing" or r[7] == "NO" or r[2] != "0" or r[5] != "0":
            print("\t".join(r[:8]), "\t", r[8][:600])
    print("rows with a Pd 'connection failed':", sum(1 for r in rows if r[2] not in ("0", "missing")))
    print("disagreements:", sum(1 for r in rows if r[7] == "NO"))
    print("missing:", sum(1 for r in rows if r[2] == "missing"))


if __name__ == "__main__":
    main()
