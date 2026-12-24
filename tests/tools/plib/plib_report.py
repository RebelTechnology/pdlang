#!/usr/bin/env python3
"""plib_report.py -- the OWL patch library report. REPORT-ONLY.

The corpus is the OWL patch library (`../owl-patch-repos/PatchLibrary`, PDLANG_PLIB_SRC; `ci/container.sh` mounts it
read-only, it is used in place and never copied: the authors' licences are unstated). tests/tools/plib/main-files.txt names
the main file of each of the 70 patches that have a source file (tests/tools/plib/inventory.py derives it and `--check`
keeps it honest; this script re-checks it on every run). For each patch ONE line:

  <n> <patch> <main file>  hvcc: <compiles | its first error>  |  pdlang: <verdict ...>  |  render: <silent|peak ...>  |  events: ...

pdlang verdicts (first word):
  MATCH         all three emits succeed and the parity row of fm_report.py (the fm route's own: hvcc native gcc + emcc vs
                pdlang native + wasm, same events, trace + descriptor + audio >= 90 dB or inf, ARM links) is MATCH and
                hvcc's render is not silent
  MATCH-SILENT  the same, but hvcc's own render is all zero under these events: a weak check, counted apart (C6)
  MISMATCH      all emits succeed and the parity row is not a MATCH: a WRONG OUTPUT, printed first and loudly
  REFUSED       an emit fails: `<emit> rc N: <first diagnostic>` (clang form where pdlang has it)
  LIMIT         the harness could not decide (a seed mapping hvcc's C does not confirm, a runner error, hvcc's own
                generated C failing to build or run) with the reason
  HVCC-FAIL     hvcc itself does not compile the patch (pdlang's own emit result is appended)

EVENTS (realistic stimulus, derived from hvcc's own IR of the patch, written to <evidence>/events/<patch>.events.txt):
  * every receiver hvcc exposes as a host parameter (`@hv_param` / `@owl`: Pot_A.., Button_N..) and every OWL-legacy
    receiver `Channel-A..H` / `Channel-Push` is driven: 94 blocks of 512 samples (~1 s at 48 kHz, fm_report's default)
    in 4 phases of 24 blocks; in phase j parameter i gets min + (max - min) * (0.25, 0.75, 0.5, 1.0)[(i + j) % 4], so
    every parameter visits four different positions of its range and no two parameters move together (library
    parameters are 0..1 knobs; hvcc's declared range is used when the patch declares one). A button (`Button_N`,
    `Channel-Push`) is pressed (1) two blocks into a phase and released (0) eight blocks later; an `@hv_event` receiver
    gets a bang. Why not only the default value: most library patches are silent at 0 or with nothing playing.
  * `__hv_notein` (note on at block +4 of each phase, pitches 48 60 67 72 velocity 100, off 12 blocks later),
    `__hv_ctlin` (cc 1 values 32 96 64 127 and cc 7 value 100), `__hv_bendin` / `__hv_pgmin` / `__hv_touchin` /
    `__hv_polytouchin` (one message per phase): a few notes so a MIDI-driven patch sounds.
  * audio input: the shared deterministic input of param_vectors.py (`in` lines) is fed to every patch; a patch without
    an `adc~` ignores it (both drivers drop a channel the module does not have), so it only matters where hvcc has inputs.
  * a hand-written `tests/tools/plib/events/<patch>.events.txt` (param_vectors format) replaces the generated list; so
    does a `<patch>.events.txt` beside the patch (a probe corpus, below).

A PROBE CORPUS: `--corpus <dir>` runs a directory laid out as the library is (`INDEX.json`, `<seoName>/<main>.pd`)
that holds its own `main-files.txt` (read in place of tests/tools/plib/main-files.txt) and an event list beside each
probe.

HARNESS LIMITS handled here: (1) seed mapping -- fm_report/param_vectors map hvcc's `cRandom_init` seeds
to the file's `random` / `noise~` boxes by checking the `* N` multiplier in one inline shape only; the tolerant mapping
here also reads the multiplier hvcc keeps in a `cBinop_init` constant and accepts `random \\$1` (unset argument = 0) and
`pd @hv_obj random` boxes (range unchecked, counted and reported as unverified); (2) a `\\$1` argument does not abort
the run (no "could not convert string to float"); (3) the run directory `adc_input.f32` is written into is created.
A patch pdlang refuses never needs seeds, so a seed mapping that fails is only a LIMIT when pdlang would otherwise compile.
Both param drivers clear the output block before every `process <n>` (else a patch with no `dac~` leaves the output
buffer of tests/tools/param_hv_main.c unwritten, and its emcc build prints heap junk such as `5.6e-44`, a subnormal, once
per block), so the audio compared is what the patch produced and 0.0 where it has no channel, and the bar sees the raw
samples: no subnormal flush. The one patch that has subnormal samples (grstlzr, 23 in each of the four renders)
produces them itself. `subnormals=` in the
row counts them per render (information only, never changes a verdict). `trace=<n>lines` says how many print / send-hook
lines hvcc printed: a silent patch whose trace is non-empty is still checked (the CV and gate patches' `s GATE_OUT`).

Exit 0 whatever the per-patch results; non-zero only when the harness itself breaks (missing corpus / binary).

GATE MODE: `--gate [FILE]` (default tests/tools/plib/gate-patches.txt, format in that file) runs only the
listed patches through the same route (same events, same comparisons), prints the report and one `plib gate:` line per
patch, and exits 1 when a listed patch does not keep its pinned verdict (MATCH stays MATCH; MATCH-SILENT may be
MATCH-SILENT or MATCH) or did not run, 2 on a harness error (missing corpus / binary, stale main-files.txt, malformed list).
An unlisted patch that matches is reported (`NEW`, with `--gate-all`, which runs all 70), never a failure. Determinism: the
events are generated from hvcc's IR (no randomness); a `random` / `noise~` patch is not kept by the reference store and is
rebuilt by hvcc on every run, but pdlang is then seeded from THAT build's own `cRandom_init` values, so both sides draw the
same stream whatever seed the build baked.

`--show-diff` appends a section after the report: for each row whose `descN` or `natH` is DIFF, the differing
descriptor lines and the first differing trace lines (`diff_lines`); the report above it is unchanged.
"""
from __future__ import annotations

import argparse
import collections
import json
import os
import re
import shutil
import subprocess
import sys
import time
import traceback
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass, field
from pathlib import Path
from typing import Dict, List, Optional, Tuple

HERE = Path(__file__).resolve().parent
HARNESS = HERE.parent
sys.path.insert(0, str(HARNESS))
sys.path.insert(0, str(HERE))
sys.dont_write_bytecode = True  # importing refcache must not leave __pycache__ in the tree
import control_vectors as cv  # noqa: E402
import param_vectors as pv  # noqa: E402
import refcache  # noqa: E402
import fm_report as fm  # noqa: E402
import inventory as inv  # noqa: E402

NBLOCKS = 94
BLOCK = 512
PHASES = (0, 24, 48, 72)
FRACTIONS = (0.25, 0.75, 0.5, 1.0)
BUTTON = re.compile(r"^(Button_\d+|Channel-Push\d*)$")
OWL_CHANNEL = re.compile(r"^Channel-([A-H]|Push\d*)$")
NOTES = (48, 60, 67, 72)
CC1 = (32, 96, 64, 127)


# --------------------------------------------------------------------------- seeds (harness limits 1 and 2)
class SeedMapError(RuntimeError):
    """hvcc's cRandom_init seeds cannot be tied to the file's random / noise~ boxes."""


def _num(tok: str) -> Optional[float]:
    """A box argument as a float; an unset creation argument (`\\$1`, `$1`) is 0 in a top-level patch (hvcc)."""
    if re.fullmatch(r"\\?\$\d+", tok):
        return 0.0
    try:
        return float(tok)
    except ValueError:
        return None


def root_boxes(pd: Path) -> Tuple[List[Tuple[str, Optional[float]]], bool]:
    """-> (the random / noise~ boxes of the root FILE in record order as (kind, range or None), True iff a user
    abstraction file next to the patch also holds one). `pd @hv_obj random` is a random box of unchecked range."""
    boxes: List[Tuple[str, Optional[float]]] = []
    for r in pv.pd_records(pd.read_text(errors="replace")):
        if r[:2] == ["#X", "obj"] and len(r) > 4 and r[4] == "random":
            boxes.append(("random", _num(r[5]) if len(r) > 5 else 2.0))
        elif r[:2] == ["#X", "obj"] and len(r) > 4 and r[4] == "noise~":
            boxes.append(("noise", 8.38861e+06))
        elif r[:2] == ["#X", "restore"] and r[4:7] == ["pd", "@hv_obj", "random"]:
            boxes.append(("random", None))
    return boxes, _deep(pd)


def _deep(pd: Path) -> bool:
    """True iff a user abstraction (`<name>.pd` beside the patch) used by it holds a random / noise~ box."""
    seen = set()
    stack = [pd]
    while stack:
        f = stack.pop()
        if f in seen:
            continue
        seen.add(f)
        for r in pv.pd_records(f.read_text(errors="replace")):
            if r[:2] == ["#X", "obj"] and len(r) > 4:
                ab = pd.parent / f"{r[4]}.pd"
                if ab.is_file() and ab.resolve() != pd.resolve():
                    for q in pv.pd_records(ab.read_text(errors="replace")):
                        if q[:2] == ["#X", "obj"] and len(q) > 4 and q[4] in ("random", "noise~"):
                            return True
                    stack.append(ab)
    return False


def _multiplier(cpp: str, oid: str) -> Optional[float]:
    """The constant `random` multiplies by, from hvcc's C, in either shape: inline (`cBinop_k_onMessage(..., HV_BINOP_
    MULTIPLY, V`) or held by a binop object (`cBinop_onMessage(_c, &Context(_c)->cBinop_X, HV_BINOP_MULTIPLY` and
    `cBinop_init(&cBinop_X, V)`). None = neither (the box feeds something else)."""
    m = re.search(r"cRandom_" + oid + r"_sendMessage\(HeavyContextInterface \*_c, int letIn, const HvMessage \*m\) \{\s*"
                  r"(cBinop_k_onMessage\(_c, NULL, HV_BINOP_MULTIPLY, ([-0-9.e+]+)f|"
                  r"cBinop_onMessage\(_c, &Context\(_c\)->(cBinop_\w+), HV_BINOP_MULTIPLY)", cpp)
    if not m:
        return None
    if m.group(2) is not None:
        return float(m.group(2))
    k = re.search(r"cBinop_init\(&" + re.escape(m.group(3)) + r", ([-0-9.e+]+)f\)", cpp)
    return float(k.group(1)) if k else None


def plib_seeds(pd: Path, c_dir: Path) -> Tuple[List[str], str]:
    """-> (pdlang seed options, note). Tries param_vectors.hvcc_seeds first (the validated mapping, unchanged); when that
    cannot map the patch, the tolerant mapping of the module docstring. SeedMapError when neither can."""
    try:
        opts = pv.hvcc_seeds(pd, c_dir)
        if not opts and "cRandom_init" in (c_dir / "Heavy_heavy.cpp").read_text(errors="replace"):
            raise RuntimeError("hvcc's C seeds a random object, but no `random` / `noise~` box of the file maps to it")
        return opts, ""
    except Exception as first:  # noqa: BLE001 -- RuntimeError (mapping) or ValueError (`\$1`): try the tolerant mapping
        why = str(first).splitlines()[0][:200]
    boxes, deep = root_boxes(pd)
    if deep:
        raise SeedMapError(f"{why}; a random / noise~ box inside a user abstraction is not mapped")
    cpp = (c_dir / "Heavy_heavy.cpp").read_text(errors="replace")
    inits = re.findall(r"cRandom_init\(&cRandom_(\w+), (-?\d+)\);", cpp)
    if len(inits) != len(boxes):
        raise SeedMapError(f"{len(inits)} cRandom_init in hvcc's C, {len(boxes)} random / noise~ boxes in the file")
    noise, rnd, unverified = [], [], 0
    for (kind, rng), (oid, seed) in zip(boxes, inits):
        mul = _multiplier(cpp, oid)
        if rng is None or mul is None:
            unverified += 1
        elif pv.f32(mul) != pv.f32(rng):
            raise SeedMapError(f"cRandom_{oid} multiplies by {mul}, the box in file order is a {kind} with range {rng}")
        (noise if kind == "noise" else rnd).append(seed)
    out: List[str] = []
    if noise:
        out += ["--noise-seed", ",".join(noise)]
    if rnd:
        out += ["--random-seed", ",".join(rnd)]
    return out, f"seeds: tolerant mapping ({len(boxes)} boxes, {unverified} range(s) unverified; strict: {why[:70]})"


# --------------------------------------------------------------------------- hvcc probe (through the store)
def _probe_fresh(pd: Path, work: Path):
    """hvcc's verdict, the receivers of its IR (name, extern kind, range) and, when the build bakes a cRandom_init,
    the seed options. -> (JSON-able dict, cacheable)."""
    pw = work / "hvcc_probe"
    hv = cv.run_hvcc(pd, pw)
    st, why = cv.judge_notifs(cv.TestCall(method=pd.stem, kind="run", pd=pd.name), hv)
    res: Dict[str, object] = {"hv": "compiles" if st == "ok" else f"{st} {why}", "recv": [], "seeds": [],
                              "seed_note": "", "seed_err": None}
    random_c = False
    if st == "ok":
        irs = sorted((pw / "ir").glob("*.heavy.ir.json"))
        ctl = json.loads(irs[0].read_text()).get("control", {}) if irs else {}
        for name, v in sorted(ctl.get("receivers", {}).items()):
            a = v.get("attributes") or {}
            res["recv"].append({"name": name, "extern": v.get("extern"), "min": a.get("min"), "max": a.get("max"),
                                "default": a.get("default"), "raw": a.get("raw")})
        random_c = refcache.c_has_random(pw / "c")
        if random_c:
            try:
                res["seeds"], res["seed_note"] = plib_seeds(pd, pw / "c")
            except SeedMapError as e:
                res["seed_err"] = str(e)
            except Exception as e:  # noqa: BLE001
                res["seed_err"] = f"{type(e).__name__}: {str(e)[:200]}"
    return res, (st == "ok" and not random_c)


def probe_ref(pd: Path, work: Path) -> dict:
    def build():
        res, ok = _probe_fresh(pd, work)
        return {"ref.json": json.dumps(res, sort_keys=True, ensure_ascii=True).encode("ascii")}, ok

    def inputs():
        fns = [cv.run_hvcc, cv.judge_notifs, cv.TestCall, _probe_fresh, probe_ref]
        return {"route": "plib-probe", "pd": refcache.pd_inputs(pd),
                "code": refcache.code_key(fns, [], [cv.HVCC_SCRIPT, str(cv.HVCC_PY)])}

    return json.loads(refcache.lookup_or_build("plib-probe", inputs, build)["ref.json"])


# --------------------------------------------------------------------------- events
def gen_events(recv: List[dict]) -> Tuple[str, Dict[str, int]]:
    """The event list of one patch from its hvcc receivers (module docstring) -> (text, counts)."""
    ev: Dict[int, List[str]] = collections.defaultdict(list)
    floats: List[dict] = []
    buttons: List[dict] = []
    events: List[dict] = []
    midi: List[str] = []
    for r in recv:
        n, x = r["name"], r["extern"]
        if n.startswith("__hv_") and n.endswith("in"):
            midi.append(n)
        elif x == "event":
            events.append(r)
        elif x == "param" or OWL_CHANNEL.match(n):
            (buttons if BUTTON.match(n) else floats).append(r)
    for i, r in enumerate(floats):
        lo = 0.0 if r["min"] is None else float(r["min"])
        hi = 1.0 if r["max"] is None else float(r["max"])
        for j, b in enumerate(PHASES):
            ev[b].append(f"send {r['name']} 0 {lo + (hi - lo) * FRACTIONS[(i + j) % 4]:.6g}")
    for r in buttons:
        for b in PHASES:
            ev[b + 2].append(f"send {r['name']} 0 1")
            ev[b + 10].append(f"send {r['name']} 0 0")
    for r in events:
        for b in PHASES:
            ev[b + 1].append(f"send {r['name']} 0")
    for m in midi:
        for j, b in enumerate(PHASES):
            if m == "__hv_notein":
                ev[b + 4].append(f"send __hv_notein 0 {NOTES[j]} 100 0")
                ev[b + 16].append(f"send __hv_notein 0 {NOTES[j]} 0 0")
            elif m == "__hv_ctlin":
                ev[b + 3].append(f"send __hv_ctlin 0 {CC1[j]} 1 0")
                if j == 0:
                    ev[b + 3].append("send __hv_ctlin 0 100 7 0")
            elif m == "__hv_bendin":
                ev[b + 4].append(f"send __hv_bendin 0 {(4096, 12288, 8192, 16383)[j]} 0")
            elif m == "__hv_pgmin":
                ev[b + 4].append(f"send __hv_pgmin 0 {j} 0")
            elif m == "__hv_touchin":
                ev[b + 4].append(f"send __hv_touchin 0 {(32, 96, 64, 127)[j]} 0")
            elif m == "__hv_polytouchin":
                ev[b + 4].append(f"send __hv_polytouchin 0 {(32, 96, 64, 127)[j]} {NOTES[j]} 0")
    driven_midi = [m for m in midi if m in ("__hv_notein", "__hv_ctlin", "__hv_bendin", "__hv_pgmin", "__hv_touchin",
                                            "__hv_polytouchin")]
    lines = ["# plib events: generated by tests/tools/plib/plib_report.py from hvcc's IR; do not edit (module docstring)",
             f"# {NBLOCKS} x {BLOCK} = {NBLOCKS * BLOCK} samples; params {len(floats)} buttons {len(buttons)} "
             f"events {len(events)} midi {' '.join(driven_midi) or '-'}"]
    for blk in range(NBLOCKS):
        lines += ev.get(blk, [])
        lines.append(f"process {BLOCK}")
    counts = {"params": len(floats), "buttons": len(buttons), "events": len(events), "midi": len(driven_midi),
              "midi_not_driven": len(midi) - len(driven_midi)}
    return "\n".join(lines) + "\n", counts


def events_override(pd: Path) -> Path:
    """The hand-written event list that replaces a patch's generated one: `<patch>.events.txt` beside the patch (a probe
    corpus, `--corpus`), else `tests/tools/plib/events/<patch>.events.txt`. The path need not exist."""
    beside = pd.parent / f"{pd.stem}.events.txt"
    return beside if beside.is_file() else HERE / "events" / f"{pd.stem}.events.txt"


def corpus_map(corpus: Path) -> Path:
    """The main-files map of `corpus`: its own `main-files.txt` (a probe corpus laid out as the library is), else the
    library's `tests/tools/plib/main-files.txt`."""
    own = corpus / "main-files.txt"
    return own if own.is_file() else inv.MAP_FILE


# --------------------------------------------------------------------------- one patch
@dataclass
class Result:
    n: int
    seo: str
    main: str
    hv: str = "?"
    verdict: str = "?"          # MATCH MATCH-SILENT MISMATCH REFUSED LIMIT HVCC-FAIL
    detail: str = ""
    render: str = "?"           # hvcc's render under the events: silent | peak=.. | not rendered | failed: ..
    silent: Optional[bool] = None
    events: str = ""
    note: str = ""
    blockers: Optional[List[str]] = None   # a REFUSED row: every `dev queue-diag --all` blocker key (None = no output)
    wall_s: float = 0.0
    cols: Dict[str, str] = field(default_factory=dict)
    diff: Optional[List[str]] = None       # --show-diff: the differing descriptor / trace lines (parity_cols `diff`)


F32_MIN_NORMAL = 1.1754943508222875e-38


def subnormals(audio: Tuple[List[float], List[float]]) -> int:
    """How many samples are subnormal (non-zero, |x| below the smallest normal f32). INFORMATION ONLY: nothing
    flushes them before the 90 dB bar. tests/tools/param_hv_main.c and pdlang_param_shim.c clear the output block before
    every process call, so no heap junk shows for an output channel the patch does not write, and a subnormal that
    is counted is the patch's own output."""
    return sum(1 for ch in audio for x in ch if x != 0.0 and abs(x) < F32_MIN_NORMAL)


def level(audio: Tuple[List[float], List[float]]) -> Tuple[bool, str]:
    nz = sum(1 for ch in audio for x in ch if x != 0.0)
    peak = max((abs(x) for ch in audio for x in ch), default=0.0)
    return nz == 0, f"peak={peak:.4g} nonzero={nz}/{sum(len(c) for c in audio)}"


DIFF_DESC_MAX = 40    # --show-diff: at most this many differing descriptor lines per row
DIFF_TRACE_MAX = 20   # --show-diff: the first this many differing trace lines per row


def diff_lines(ref: List[str], cand: List[str], limit: int) -> List[str]:
    """The lines where `cand` differs from `ref` (difflib's unified diff with no context: `@@` hunk headers, `-` a
    reference line, `+` a candidate line), at most `limit` `-` / `+` lines, then `... N more` when cut. Empty when
    the two are equal."""
    import difflib
    out: List[str] = []
    shown = more = 0
    for ln in list(difflib.unified_diff(ref, cand, n=0, lineterm=""))[2:]:
        if ln.startswith("@@"):
            if shown < limit:
                out.append(ln)
        elif shown < limit:
            out.append(ln)
            shown += 1
        else:
            more += 1
    if more:
        out.append(f"... {more} more differing line(s)")
    return out


def parity_cols(bin_path: Path, pd: Path, work: Path, ref: "pv.ParamRef", ev: bytes, seeds: List[str],
                emcc: bool, trace_dir: Optional[Path] = None,
                diff: Optional[List[str]] = None) -> Tuple[bool, Dict[str, str]]:
    """fm_report.parity's comparison, on a reference already read from hvcc (same columns, same pass rule), with the
    raw samples (no subnormal flush, see `subnormals`); the trace column reports how many hook lines hvcc
    printed. `trace_dir`: the native traces compared are written there, `ref.txt` (the reference's) and `pdlang.txt`.
    `diff` (`--show-diff`): a list the differing lines of a DIFF `descN` / `natH` are appended to (`diff_lines`, `-` =
    the reference's, `+` = pdlang's)."""
    blocks = pv.blocks_of(ev)
    pdl, arm = pv.pdlang_build(bin_path, pd, work / "pdlang", ev, seeds)
    if trace_dir is not None:
        trace_dir.mkdir(parents=True, exist_ok=True)
        (trace_dir / "ref.txt").write_text("".join(ln + "\n" for ln in ref.hvN))
        (trace_dir / "pdlang.txt").write_text("".join(ln + "\n" for ln in pdl["nat"]))
    cols = {"natH": "MATCH" if cv.compare_lines(pdl["nat"], ref.hvN)[0] else "DIFF",
            "descN": "MATCH" if cv.compare_lines(pdl["nat_info"], ref.info)[0] else "DIFF", "arm": arm}
    if diff is not None:
        for col, a, b, limit in (("descN", ref.info, pdl["nat_info"], DIFF_DESC_MAX),
                                 ("natH", ref.hvN, pdl["nat"], DIFF_TRACE_MAX)):
            if cols[col] == "DIFF":
                diff.append(f"{col}=DIFF: reference {len(a)} lines, pdlang {len(b)} lines")
                diff += diff_lines(a, b, limit)
    pw = work / "pdlang"
    subs = []
    nat = pv.audio_run([str(pw / "p_nat"), "audio"], pw, ev, blocks, "pdlang native audio")
    cols["aN"] = pv.snr_col(ref.audio_n, nat)[0]
    subs += [("hvcc-native", subnormals(ref.audio_n)), ("pdlang-native", subnormals(nat))]
    if emcc:
        cols["wasmE"] = "MATCH" if cv.compare_lines(pdl["wasm"], ref.hvE)[0] else "DIFF"
        wa = pv.audio_run([cv.WASMTIME, "run", str(pw / "p.wasm"), "audio"], pw, ev, blocks, "pdlang wasm audio")
        cols["aW"] = pv.snr_col(ref.audio_e, wa)[0]
        subs += [("hvcc-emcc", subnormals(ref.audio_e)), ("pdlang-wasm", subnormals(wa))]
    ok = all(cols.get(k) == "MATCH" for k in ("natH", "descN")) and arm == "OK" and \
        all(cols.get(k) == "inf" or fm._db_ok(cols.get(k)) for k in (["aN", "aW"] if emcc else ["aN"]))
    cols["trace"] = f"{len(ref.hvN)}lines"
    if any(n for _, n in subs):
        cols["subnormals"] = ",".join(f"{k}:{n}" for k, n in subs if n)
    return ok, cols


def emits(bin_path: Path, pd: Path, work: Path, seeds: List[str], corpus: Path) -> Optional[str]:
    """fm_report.pdlang_emits with a better first diagnostic: a `pdlang: warning:` line does not hide the refusal
    after it, and the corpus path is dropped from the text. None = all three emits succeed. Emitted in hvcc mode
    explicitly (compared with hvcc; the driver's default is pdlang)."""
    work.mkdir(parents=True, exist_ok=True)
    for sub, out in (("render-emit-ctx", "p.o"), ("render-emit-ctx-wasm", "p_w.o"), ("render-emit-ctx-arm", "p_a.o")):
        r = subprocess.run([str(bin_path), sub, str(pd), str(work / out)] + seeds + cv.HVCC_MODE,
                           capture_output=True, text=True,
                           timeout=600, cwd=str(work))
        if r.returncode != 0:
            lines = [ln.strip() for ln in r.stderr.splitlines() if ln.strip()]
            first = next((ln for ln in lines if "error:" in ln),
                         next((ln for ln in lines if not ln.startswith(("pdlang: warning:", "warning:"))),
                              lines[0] if lines else "(no diagnostic)"))
            first = first.replace(str(pd.parent) + "/", "").replace(str(corpus) + "/", "")
            return f"{sub} rc {r.returncode}: {first[:900]}"
    return None


def diag_key(kind: str, text: str) -> str:
    """One `dev queue-diag --all` line (`coupling: ...` / `refusal: ...`) without per-patch detail."""
    m = re.match(r"control: `([^`]*)` \(node \d+\): (.*)$", text)
    if m:   # a refusal names an object class: it is part of the cause where the cause is about that class
        obj, cause = m.groups()
        if re.match(r"(is not lowered by the run-time|has no (in|out)let)", cause):
            return f"{kind}: `{obj}` {norm_cause(cause)[:100]}"
        if cause.startswith("creation args of a libs/pd abstraction"):
            return f"{kind}: creation args of the libs/pd abstraction `{obj}` are not verified on the run-time queue path"
        text = cause
    t = norm_cause(text)
    t = re.sub(r" \(an unconnected or unreachable.*$", "", t)   # the class stays: "class `inlet` is not lowered by pdlang"
    t = re.sub(r"(: `_` \(node N\) outlet N -> `_` \(node N\) inlet N)$", "", t)
    return f"{kind}: {t.split(';')[0].strip()[:110]}"


def queue_diag(bin_path: Path, pd: Path, work: Path, seeds: List[str]) -> Optional[List[str]]:
    """Every blocker `pdlang dev queue-diag --all` lists for a patch (not only the first the emit stops at) as
    normalised keys, one per line; None when the command fails (a refusal earlier than the run-time queue)."""
    r = subprocess.run([str(bin_path), "dev", "queue-diag", str(pd), "--all"] + seeds + cv.HVCC_MODE,
                       capture_output=True,
                       text=True, timeout=300, cwd=str(work))
    if r.returncode != 0:
        return None
    out = []
    for ln in r.stdout.splitlines():
        if ln.startswith(("coupling: ", "refusal: ")):
            kind, _, text = ln.partition(": ")
            out.append(diag_key(kind, text))
    return out


def early_verdict(emit: Optional[str], compiles: bool, seed_blocked: bool,
                  seed_err) -> Optional[Tuple[str, str]]:
    """The verdict for a patch that does not reach the parity compare, or None to proceed to it. `seed_blocked`
    (hvcc compiles but the harness could not map its seeds) alone marks LIMIT: pdlang compiles an unseeded
    `noise~` / `random` with a default seed instead of refusing, so a seed-mapping failure never shows in the
    emit text, and the harness's own `seed_blocked` signal is what decides it."""
    if emit is not None:
        if seed_blocked:
            return "LIMIT", f"seed mapping: {seed_err}"
        if not compiles:
            return "HVCC-FAIL", f"pdlang also refuses: {emit}"
        return "REFUSED", emit
    if not compiles:
        return "HVCC-FAIL", "pdlang's 3 emits succeed"
    if seed_blocked:
        return "LIMIT", f"seed mapping: {seed_err}"
    return None


def run_patch(n: int, seo: str, main: str, a, bin_path: Path, corpus: Path, scratch: Path, evid: Path) -> Result:
    t0 = time.time()
    rec = Result(n, seo, main)
    pd = corpus / seo / main
    work = scratch / seo
    if work.exists():
        shutil.rmtree(work)
    work.mkdir(parents=True)  # limit 3: the directory the adc input file is written into exists
    try:
        probe = probe_ref(pd, work)
        rec.hv = probe["hv"]
        compiles = rec.hv == "compiles"
        seeds = probe["seeds"] if compiles and not probe["seed_err"] else []
        emit = emits(bin_path, pd, work / "emit", seeds, corpus)
        ev_text, counts = gen_events(probe["recv"]) if compiles else ("", {})
        over = events_override(pd)
        if compiles and over.is_file():
            ev_text = over.read_text()
        if compiles:
            (evid / "events").mkdir(parents=True, exist_ok=True)
            (evid / "events" / f"{seo}.events.txt").write_text(ev_text)
            rec.events = (f"{counts['params']}p {counts['buttons']}b {counts['events']}e "
                          f"midi={counts['midi']}" + (f"(+{counts['midi_not_driven']} not driven)"
                                                     if counts["midi_not_driven"] else "")
                          + (" override" if over.is_file() else ""))
        rec.note = probe["seed_note"] if compiles else ""
        seed_blocked = compiles and probe["seed_err"] is not None
        # hvcc's render under the events: always (silence of the reference), emcc only where a parity row follows
        want_parity = compiles and emit is None and not seed_blocked
        ref = None
        emcc_on = want_parity and not a.no_emcc
        if compiles:
            evf = work / "events.txt"
            evf.write_text(ev_text)
            ev = pv.add_input(pv.resolve_events(evf), pv.write_adc_input(work).read_bytes())
            try:
                ref = pv.hvcc_param_ref(pd, work / "hvcc", "gcc", emcc_on, ev, True, False)
                rec.silent, lv = level(ref.audio_n)
                rec.render = "silent" if rec.silent else lv
                if "# inputs" in " ".join(ref.info):
                    rec.events += " adc-in"
            except Exception as e:  # noqa: BLE001 -- hvcc's own C failing to build / run is a harness-visible fact
                rec.render = f"failed: {str(e).splitlines()[0][:160]}"
                ref = None
        decided = early_verdict(emit, compiles, seed_blocked, probe["seed_err"])
        if decided is not None:
            rec.verdict, rec.detail = decided
            if rec.verdict == "REFUSED" and not a.no_diag:
                rec.blockers = queue_diag(bin_path, pd, work / "emit", seeds)
        elif ref is None:
            rec.verdict, rec.detail = "LIMIT", f"hvcc render {rec.render}"
        else:
            sd = list(seeds)
            if refcache.c_has_random(work / "hvcc" / "build" / "c"):  # a random draw: its own build's seeds
                sd, note = plib_seeds(pd, work / "hvcc" / "build" / "c")
                rec.note = note or rec.note
            rec.diff = [] if getattr(a, "show_diff", False) else None
            ok, rec.cols = parity_cols(bin_path, pd, work, ref, ev, sd, emcc_on, trace_dir=evid / "traces" / seo,
                                       diff=rec.diff)
            cols = " ".join(f"{k}={v}" for k, v in rec.cols.items())
            if ok:
                rec.verdict = "MATCH-SILENT" if rec.silent else "MATCH"
                rec.detail = cols
            else:
                rec.verdict, rec.detail = "MISMATCH", cols
    except SeedMapError as e:
        rec.verdict, rec.detail = "LIMIT", f"seed mapping: {e}"
    except Exception as e:  # noqa: BLE001 -- a runner error is a LIMIT row, never a crash of the report
        rec.verdict, rec.detail = "LIMIT", f"runner-error {str(e).replace(chr(10), ' | ')[:300]}"
        traceback.print_exc(file=sys.stderr)
    rec.wall_s = time.time() - t0
    return rec


# --------------------------------------------------------------------------- report
def norm_cause(text: str) -> str:
    """A refusal text without its per-patch detail: emit name + rc, file:line:col, object names, node numbers, digits."""
    t = re.sub(r"^render-emit-\S+ rc \d+: ", "", text)
    t = re.sub(r"^GRAPH LOWERING FAILED: ", "", t)
    t = re.sub(r"^\S+\.pd:\d+:\d+: error: ", "error: ", t)
    t = re.sub(r"(?<!class )`[^`]*`", "`_`", t)  # object names go; the class a "not lowered" refusal names stays
    t = re.sub(r"\(node \d+\)", "(node N)", t)
    t = re.sub(r"\d+", "N", t)
    return t


def first_cause(text: str) -> str:
    return norm_cause(text).split(";")[0].strip()[:150]


def root_cause(text: str) -> str:
    """The deepest clause: what the run-time control queue (or the last stage) says after `refuses it:`."""
    t = norm_cause(text)
    t = t.split("refuses it:")[-1].strip()
    return t.split(";")[0].strip()[:150]


def render_report(rows: List[Result], a, corpus: Path, bin_path: Path) -> str:
    out: List[str] = []
    cnt = collections.Counter(r.verdict for r in rows)
    mism = [r for r in rows if r.verdict == "MISMATCH"]
    head = subprocess.run(["git", "-C", str(corpus), "rev-parse", "--short", "HEAD"], capture_output=True, text=True)
    out.append(f"# plib: OWL patch library {corpus} @ {head.stdout.strip() or 'unknown'} (read-only, in place); "
               f"{len(rows)} patches, main files from tests/tools/plib/main-files.txt")
    out.append(f"# pdlang binary {bin_path}; emcc {'off' if a.no_emcc else 'on'}; events: {NBLOCKS} x {BLOCK} samples, "
               f"{len(PHASES)} phases (module docstring of tests/tools/plib/plib_report.py)")
    if mism:
        out.append("")
        out.append("!" * 100)
        out.append(f"!!! {len(mism)} MISMATCH row(s): pdlang compiles the patch and its OUTPUT DIFFERS from hvcc's (a wrong output)")
        for r in mism:
            out.append(f"!!!   {r.seo} ({r.main}): {r.detail}")
        out.append("!" * 100)
        out.append("")
    out.append("# one line per patch: <n> <patch> <main file> | hvcc | pdlang verdict | hvcc render | events")
    for r in rows:
        hv = r.hv.replace("\n", " ")[:140]
        out.append(f"{r.n:>2} {r.seo:<40} {r.main:<36} | hvcc: {hv} | pdlang: {r.verdict} {r.detail[:420]} | "
                   f"render: {r.render} | events: {r.events or '-'}"
                   + (f" | note: {r.note[:160]}" if r.note else ""))
    total = sum(cnt.values())
    out.append("")
    out.append("# summary: " + " ".join(f"{k}={cnt.get(k, 0)}" for k in
                                         ("MATCH", "MATCH-SILENT", "REFUSED", "MISMATCH", "LIMIT",
                                          "HVCC-FAIL"))
               + f" total={total}")
    ref = [r for r in rows if r.verdict == "REFUSED"]
    for title, fn in (("first diagnostic", first_cause), ("root cause (after the last `refuses it:`)", root_cause)):
        c = collections.Counter(fn(r.detail) for r in ref)
        out.append("")
        out.append(f"# refusals by {title} (top 10 of {len(c)}; {len(ref)} refused):")
        for k, v in c.most_common(10):
            out.append(f"#  {v:>3}  {k}")
    seen = [r for r in ref if r.blockers]
    if seen:
        sets = {r.seo: set(r.blockers) for r in seen}
        every = collections.Counter(k for s in sets.values() for k in s)
        only = collections.Counter(k for s in sets.values() if len(s) == 1 for k in s)
        out.append("")
        out.append(f"# every blocker `pdlang dev queue-diag --all` lists, per refused patch ({len(seen)} of {len(ref)} refused "
                   f"patches have a listing; a patch is unblocked only when ALL its blockers are fixed; a coupling is a "
                   f"control/signal edge the run-time queue does not drive, a refusal an object it does not lower):")
        out.append("#  patches  alone  blocker")
        for k, v in every.most_common(14):
            out.append(f"#  {v:>7}  {only.get(k, 0):>5}  {k}")
        out.append(f"# patches whose listing has exactly one distinct blocker: {sum(1 for s in sets.values() if len(s) == 1)}; "
                   f"two: {sum(1 for s in sets.values() if len(s) == 2)}; three or more: "
                   f"{sum(1 for s in sets.values() if len(s) >= 3)}; no listing (refused before the run-time queue, or "
                   f"queue-diag lists none): {len(ref) - len(seen)}")
    lim = [r for r in rows if r.verdict == "LIMIT"]
    if lim:
        out.append("")
        out.append(f"# harness limits ({len(lim)}):")
        for r in lim:
            out.append(f"#  {r.seo}: {r.detail[:200]}")
    for r in rows:
        if r.seo == "ACID_Groovebox":
            out.append("")
            out.append(f"# ACID_Groovebox: {r.verdict} {r.detail[:500]}")
    silent = [r for r in rows if r.silent]
    out.append("")
    out.append(f"# hvcc render under the generated events: {sum(1 for r in rows if r.silent is False)} audible, "
               f"{len(silent)} silent, {sum(1 for r in rows if r.silent is None)} not rendered")
    out.append(f"# wall time {sum(r.wall_s for r in rows):.0f} s of work")
    if getattr(a, "show_diff", False):
        out.append("")
        out.append(f"# --show-diff: the differing descriptor lines (at most {DIFF_DESC_MAX}) and the first {DIFF_TRACE_MAX} "
                   f"differing trace lines of each row whose descN or natH is DIFF; `-` the reference's, `+` pdlang's")
        for r in rows:
            for ln in r.diff or []:
                out.append(f"#  {r.seo}: {ln}")
    return "\n".join(out) + "\n"


# --------------------------------------------------------------------------- the gate
GATE_DEFAULT = HERE / "gate-patches.txt"
GATE_ACCEPT = {"MATCH": ("MATCH",), "MATCH-SILENT": ("MATCH", "MATCH-SILENT")}


class GateListError(ValueError):
    """gate-patches.txt is malformed."""


def parse_gate(text: str, known=None) -> List[Tuple[str, str]]:
    """-> [(patch, pinned verdict)] in file order. `#` comments and blank lines are ignored. GateListError on a line that
    is not `<seoName> MATCH|MATCH-SILENT`, a repeated patch, an empty list, or (when `known` is given) a patch that is
    not one of the library's patches with a source file."""
    out: List[Tuple[str, str]] = []
    seen = set()
    for no, raw in enumerate(text.splitlines(), 1):
        ln = raw.split("#", 1)[0].strip()
        if not ln:
            continue
        parts = ln.split()
        if len(parts) != 2 or parts[1] not in GATE_ACCEPT:
            raise GateListError(f"line {no}: expected `<seoName> MATCH|MATCH-SILENT`, got `{raw.strip()}`")
        if parts[0] in seen:
            raise GateListError(f"line {no}: `{parts[0]}` is listed twice")
        if known is not None and parts[0] not in known:
            raise GateListError(f"line {no}: `{parts[0]}` is not a library patch with a source file")
        seen.add(parts[0])
        out.append((parts[0], parts[1]))
    if not out:
        raise GateListError("the gate list names no patch")
    return out


def check_gate(gate: List[Tuple[str, str]], rows: List[Result]) -> Tuple[List[str], List[str]]:
    """-> (lines to print, failures). A listed patch passes iff its verdict is one GATE_ACCEPT allows for the pinned one;
    a listed patch that did not run at all fails. An unlisted row that is MATCH / MATCH-SILENT is reported as NEW (never a
    failure); a pinned MATCH-SILENT that reads MATCH is reported as stronger."""
    by = {r.seo: r for r in rows}
    lines: List[str] = []
    fails: List[str] = []
    for seo, pin in gate:
        r = by.get(seo)
        if r is None:
            fails.append(seo)
            lines.append(f"plib gate: FAIL {seo}: pinned {pin}, no result (patch not run)")
        elif r.verdict in GATE_ACCEPT[pin]:
            more = "; stronger than pinned: update gate-patches.txt" if r.verdict != pin else ""
            lines.append(f"plib gate: ok   {seo}: {r.verdict} (pinned {pin}){more}")
        else:
            fails.append(seo)
            lines.append(f"plib gate: FAIL {seo}: {r.verdict} (pinned {pin}) {r.detail[:300]}")
    listed = {s for s, _ in gate}
    for r in rows:
        if r.seo not in listed and r.verdict in ("MATCH", "MATCH-SILENT"):
            lines.append(f"plib gate: NEW  {r.seo}: {r.verdict} -- not gated yet; append `{r.seo} {r.verdict}` to "
                         f"tests/tools/plib/gate-patches.txt")
    return lines, fails


def main(argv: Optional[List[str]] = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--pdlang", metavar="BIN", required=True)
    ap.add_argument("--corpus", default=str(inv.corpus_dir()))
    ap.add_argument("--scratch", default=os.path.join(os.environ.get("SCRATCH_DIR", "/tmp"), "pdlang_plib"))
    ap.add_argument("--evidence", default=None, help="directory the generated events/ and plib.json are written to "
                    "(default: <scratch>/evidence)")
    ap.add_argument("--only", action="append", default=[], metavar="SEONAME", help="report only these patches")
    ap.add_argument("--no-emcc", action="store_true")
    ap.add_argument("--no-diag", action="store_true", help="skip `pdlang dev queue-diag --all` for refused patches")
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--gate", nargs="?", const=str(GATE_DEFAULT), default=None, metavar="FILE",
                    help="GATE mode (default FILE tests/tools/plib/gate-patches.txt): run only the listed patches, print the "
                    "report and one `plib gate:` line each, exit 1 when a listed patch no longer keeps its pinned verdict "
                    "(MATCH / MATCH-SILENT), 2 on a harness error; implies --no-diag")
    ap.add_argument("--gate-all", action="store_true", help="with --gate: run all patches, so unlisted patches that newly "
                    "match are reported (`plib gate: NEW`)")
    ap.add_argument("--show-diff", action="store_true",
                    help="after the report, the differing descriptor lines and the first differing trace lines of each "
                    "row whose descN or natH is DIFF (the row lines are unchanged)")
    a = ap.parse_args(argv)
    gate: List[Tuple[str, str]] = []
    bin_path = Path(a.pdlang)
    if not bin_path.is_file():
        print(f"plib: pdlang binary {bin_path} missing", file=sys.stderr)
        return 2
    corpus = Path(a.corpus)
    if not (corpus / "INDEX.json").is_file():
        print(f"plib: OWL patch library {corpus} missing (PDLANG_PLIB_SRC; ci/container.sh mounts it)", file=sys.stderr)
        return 2
    now = inv.plib_main_files(corpus)
    map_file = corpus_map(corpus)
    have = inv.read_map(map_file)
    if now != have:
        bad = sorted(set(now) ^ set(have)) or sorted(k for k in now if now[k] != have.get(k))
        print(f"plib: {map_file} is stale against the corpus ({', '.join(bad[:6])}); "
              f"regenerate it with tests/tools/plib/inventory.py --map", file=sys.stderr)
        return 2
    unknown = [o for o in a.only if o not in have]
    if unknown:
        print(f"plib: --only {', '.join(unknown)}: not a patch with a source file", file=sys.stderr)
        return 2
    if a.gate is not None:
        if a.only:
            print("plib: --gate and --only cannot be combined", file=sys.stderr)
            return 2
        try:
            gate = parse_gate(Path(a.gate).read_text(), have)
        except (OSError, GateListError) as e:
            print(f"plib: gate list {a.gate}: {e}", file=sys.stderr)
            return 2
        a.no_diag = True
        if not a.gate_all:
            a.only = [s for s, _ in gate]
    elif a.gate_all:
        print("plib: --gate-all needs --gate", file=sys.stderr)
        return 2
    items = [(i, s, f) for i, (s, (f, _)) in enumerate(have.items(), 1) if not a.only or s in a.only]
    scratch = Path(a.scratch)
    scratch.mkdir(parents=True, exist_ok=True)
    evid = Path(a.evidence) if a.evidence else scratch / "testdata"
    evid.mkdir(parents=True, exist_ok=True)

    def one(it):
        r = run_patch(it[0], it[1], it[2], a, bin_path, corpus, scratch, evid)
        print(f"plib [{r.n:>2}/{len(have)}] {r.seo}: {r.verdict} ({r.wall_s:.0f} s)", file=sys.stderr, flush=True)
        return r

    with ThreadPoolExecutor(max_workers=max(1, a.jobs)) as ex:
        rows = list(ex.map(one, items))
    text = render_report(rows, a, corpus, bin_path)
    sys.stdout.write(text)
    (evid / "plib.json").write_text(json.dumps([{k: v for k, v in r.__dict__.items() if k != "diff" or v is not None}
                                                for r in rows], indent=1, sort_keys=True) + "\n")
    if a.gate is not None:
        lines, fails = check_gate(gate, rows)
        sys.stdout.write("\n".join(lines) + "\n")
        mism = [r for r in rows if r.verdict == "MISMATCH"]
        if mism:
            print(f"plib gate: {len(mism)} MISMATCH row(s) (a wrong output): {', '.join(r.seo for r in mism)}")
        print(f"plib gate: {'FAIL' if fails else 'PASS'} -- {len(gate) - len(fails)} of {len(gate)} gated patches keep "
              f"their verdict" + (f"; failing: {', '.join(fails)}" if fails else ""))
        return 1 if fails else 0
    return 0


if __name__ == "__main__":
    sys.exit(main())
