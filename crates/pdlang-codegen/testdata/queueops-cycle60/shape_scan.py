#!/usr/bin/env python3
"""shape_scan.py (cycle 60, w1-queueops): the input of predicted.txt. A STATIC flat scan of every .pd a corpus list names
and of hvcc tests/pd/** for the shapes this cycle's change touches, joined with the refusal text the BASE binary
(master f2a3ad7, debug) prints today for `render-emit-ctx` (no new binary is run: this is not a compare-bin).

Shape flags (the file's own records, depth-1 canvas only; abstractions and sub-patches are NOT expanded: approximate):
  C  a control -> signal coupling (an edge from a control object into a signal object) in a patch with NO host parameter
  K  every coupling lands on a cycle-59 queue target: `sig~` inlet 0 (no signal on it), `osc~` (no signal on inlet 0),
     or a vanilla signal binop inlet fed only by control (pd2hv's var / hv2ir's fc); and no signal -> control edge
  T  a run-time control source: metro / del / delay / line (control) / pipe / timer / a MIDI input / a host parameter
  B  a control binop the queue did not evaluate before (mod % div << >> & | && || atan2) next to a T source
  U  a control unop (sin cos tan atan exp log sqrt abs wrap) next to a T source
Prediction rule (written BEFORE the implementation is run):
  * C+K and the base refusal is the static path's -> the patch now takes the run-time queue; it compiles (rc 0) unless
    the queue refuses something else, then the refusal text is the old one + "; the run-time control queue refuses
    it: ..." (the cycle-46 pattern, B26) or the old text unchanged;
  * a base refusal naming QUEUE_BINOP_REFUSAL / QUEUE_UNOP_REFUSAL -> the op is now evaluated: rc 0 or the NEXT refusal;
  * everything else: unchanged.
Run inside the image from the repo root:  python3 crates/pdlang-codegen/testdata/queueops-cycle60/shape_scan.py <BASE_PDLANG> <SCRATCH>
"""
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
HVCC = Path("/work/crew/workspace/owl-hvcc-migration/upstream/hvcc")
VAN = {"+~", "-~", "*~", "/~", "max~", "min~", "pow~"}
CTL_OUT_SIG = {"snapshot~", "threshold~", "env~"}
TIMED = {"metro", "del", "delay", "line", "pipe", "timer", "notein", "ctlin", "bendin", "pgmin", "touchin",
         "polytouchin", "midiin", "midirealtimein"}
NEWBIN = {"mod", "%", "div", "<<", ">>", "&", "|", "&&", "||", "atan2"}
UNOPS = {"sin", "cos", "tan", "atan", "exp", "log", "sqrt", "abs", "wrap"}
QB = "control binop on a run-time value that the run-time control queue does not evaluate"
QU = "control unop on a run-time value is not lowered by the run-time control queue"


def records(text):
    out, cur = [], ""
    for ln in text.splitlines():
        cur = (cur + " " + ln) if cur else ln
        if cur.rstrip().endswith(";") and not cur.rstrip().endswith("\\;"):
            out.append(cur.strip()[:-1])
            cur = ""
    return out


def scan(pd: Path):
    try:
        recs = records(pd.read_text(errors="replace"))
    except OSError:
        return None
    nodes, edges, depth = [], [], 0
    for r in recs:
        t = r.split()
        if not t:
            continue
        if t[0] == "#N" and len(t) > 1 and t[1] == "canvas":
            depth += 1
            continue
        if t[0] == "#X" and len(t) > 1 and t[1] == "restore":
            depth -= 1
            if depth == 1:
                nodes.append(("restore", t[4:]))
            continue
        if depth != 1:
            continue
        if t[0] == "#X" and len(t) > 1 and t[1] == "obj":
            nodes.append((t[4] if len(t) > 4 else "", t[5:]))
        elif t[0] == "#X" and len(t) > 1 and t[1] in ("msg", "floatatom", "symbolatom", "text"):
            nodes.append((t[1], []))
        elif t[0] == "#X" and len(t) > 1 and t[1] == "connect":
            try:
                edges.append(tuple(int(x) for x in t[2:6]))
            except ValueError:
                pass
    nm = lambda i: nodes[i][0] if 0 <= i < len(nodes) else ""
    sig = lambda i: nm(i).endswith("~") and nm(i) not in CTL_OUT_SIG
    param = any(n in ("r", "receive", "s", "send") and any(a in ("@hv_param", "@hv_event") or
                re.fullmatch(r"@(raw|owl)", a) for a in args) for n, args in nodes)
    flags = set()
    coup = [e for e in edges if not sig(e[0]) and sig(e[2])]
    back = [e for e in edges if sig(e[0]) and not sig(e[2])]
    if coup and not param:
        flags.add("C")

        def target_ok(e):
            d, inlet = e[2], e[3]
            ins = [x for x in edges if x[2] == d]
            if nm(d) == "sig~":
                return inlet == 0 and not any(sig(x[0]) for x in ins)
            if nm(d) == "osc~":
                return not any(sig(x[0]) and x[3] == 0 for x in ins)
            if nm(d) in VAN:
                return not any(sig(x[0]) and x[3] == inlet for x in ins)
            return False
        if all(target_ok(e) for e in coup) and not back:
            flags.add("K")
    timed = param or any(n in TIMED for n, _ in nodes)
    if timed:
        flags.add("T")
        if any(n in NEWBIN for n, _ in nodes):
            flags.add("B")
        if any(n in UNOPS for n, _ in nodes):
            flags.add("U")
    return flags


def corpus_files(lst: Path):
    for ln in lst.read_text().splitlines():
        ln = ln.split("#", 1)[0].strip()
        if not ln:
            continue
        p = Path(ln.split()[0])
        p = p if p.is_absolute() else ROOT / p
        if p.suffix == ".pd" and p.exists():
            yield ln.split()[0], p


def base_diag(b, p, s):
    r = subprocess.run([b, "render-emit-ctx", str(p), str(s / "scan.o")], capture_output=True, text=True)
    d = [ln for ln in r.stderr.splitlines() if ln.strip() and not re.match(r"^\s", ln)]
    return r.returncode, (d[-1] if d else "")


def report(name, p, flags, b, s):
    rc, d = base_diag(b, p, s)
    pred = "unchanged"
    if "C" in flags and "K" in flags and rc != 0:
        pred = "CHANGE? (C+K: now the run-time queue path)"
    if rc != 0 and (QB in d or QU in d):
        pred = "CHANGE? (the queue op is now evaluated)"
    if pred != "unchanged" or flags & {"C", "B", "U"}:
        print(f"  {''.join(sorted(flags)) or '-':5s} base rc {rc:2d} -> {pred}  {name}")
        if pred != "unchanged":
            print(f"        base: {d[:300]}")


def main():
    b, s = sys.argv[1], Path(sys.argv[2])
    s.mkdir(parents=True, exist_ok=True)
    for lst in ("harness/corpus.txt", "crates/pdlang-codegen/testdata/queueops-cycle60/corpus-errors.master60.txt",
                "harness/corpus-negative.txt"):
        n = 0
        print(f"== {lst}")
        for name, p in corpus_files(ROOT / lst):
            n += 1
            h = scan(p)
            if h is None:
                continue
            report(name, p, h, b, s)
        print(f"  ({n} files scanned)")
    print("== hvcc tests/pd/**")
    files = sorted(HVCC.glob("tests/pd/**/*.pd"))
    for p in files:
        h = scan(p)
        if h is None:
            continue
        report(str(p.relative_to(HVCC)), p, h, b, s)
    print(f"  ({len(files)} files scanned)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
