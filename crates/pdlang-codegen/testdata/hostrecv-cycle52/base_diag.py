#!/usr/bin/env python3
"""PREDICTION input: the BASE binary's own rc + first diagnostic
(render-emit-ctx) for every file the compare-bin / rc scan touches that holds a host receive,
a `list store` or a `symbol` object, by a TEXT scan of each file:
  RECV  a control `r` / `receive` (or a GUI receive name: IEM args / floatatom record) with NO
        `s` / `send` of that name in the same file (not a sub-file of an abstraction: noted);
  LS    a `list store` object;  SYM  a `symbol <word>` object.
No new binary is run here (this is not a compare).
Usage (inside the image, from the worktree root):
  python3 crates/pdlang-codegen/testdata/hostrecv-cycle52/base_diag.py <base pdlang> <scratch> <master corpus-errors copy>
"""
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
H = Path("/work/crew/workspace/owl-hvcc-migration/upstream/hvcc")
GUI = {"nbx": (6, 7), "vsl": (6, 7), "hsl": (6, 7), "vradio": (4, 5), "hradio": (4, 5),
       "bng": (4, 5), "tgl": (2, 3), "knob": (5, 6)}


def corpus_files(lst):
    out = []
    for li in Path(lst).read_text().splitlines():
        li = li.split("#", 1)[0].strip()
        if not li:
            continue
        p = Path(li.split()[0])
        out.append(p if p.is_absolute() else ROOT / p)
    return out


def records(text):
    recs, cur = [], ""
    for li in text.splitlines():
        cur = f"{cur} {li}" if cur else li
        if cur.endswith(";") and not cur.endswith("\\;"):
            recs.append(re.sub(r", f \d+$", "", cur[:-1]).split())
            cur = ""
    return recs


def scan(p):
    try:
        recs = records(p.read_text(errors="replace"))
    except OSError:
        return []
    sends, recvs, tags = set(), [], []
    for t in recs:
        if t[:2] == ["#X", "obj"] and len(t) > 4:
            c, a = t[4], t[5:]
            if c in ("s", "send") and a:
                sends.add(a[0])
            elif c in ("r", "receive") and a:
                recvs.append(a[0])
            elif c == "list" and a[:1] == ["store"]:
                tags.append("LS")
            elif c == "symbol" and a and not re.match(r"^-?[\d.]", a[0]):
                tags.append(f"SYM({a[0]})")
            elif c in GUI:
                si, ri = GUI[c]
                if len(a) > ri:
                    if a[si] != "empty":
                        sends.add(a[si])
                    if a[ri] != "empty":
                        recvs.append(a[ri])
        elif t[:2] == ["#X", "floatatom"] and len(t) > 10:
            if t[10] != "-":
                sends.add(t[10])
            if t[9] != "-":
                recvs.append(t[9])
        elif t[:2] == ["#X", "msg"] and any("\\;" in x for x in t):
            body = " ".join(t[4:]).split("\\;")[1:]
            for part in body:
                w = part.split()
                if w:
                    sends.add(w[0])
    for r in recvs:
        if r not in sends:
            tags.append(f"RECV({r})")
    return tags


def main() -> int:
    bin_, s, master_err = sys.argv[1], sys.argv[2], sys.argv[3]
    groups = [("harness/corpus.txt", corpus_files(ROOT / "harness/corpus.txt")),
              ("corpus-errors (master)", corpus_files(master_err)),
              ("harness/corpus-negative.txt", corpus_files(ROOT / "harness/corpus-negative.txt")),
              ("hvcc tests/pd/**", sorted(H.glob("tests/pd/**/*.pd")))]
    for name, files in groups:
        hits = [(f, scan(f)) for f in files]
        hits = [(f, t) for f, t in hits if t]
        print(f"## {name}: {len(files)} files, {len(hits)} with RECV / LS / SYM")
        for f, t in hits:
            r = subprocess.run([bin_, "render-emit-ctx", str(f), f"{s}/bd.o"], capture_output=True, text=True)
            err = [li for li in r.stderr.splitlines() if li.strip()]
            msg = re.sub(r"\s+", " ", err[0])[:230] if err else ""
            rel = f.relative_to(H) if H in f.parents else f.relative_to(ROOT) if ROOT in f.parents else f
            print(f"  rc {r.returncode:3d} {rel} [{' '.join(t)}] | {msg}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
