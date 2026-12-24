#!/usr/bin/env python3
"""midi_vectors.py -- the hvcc `tests/test_midi.py` vector oracle with HOST input.

hvcc's MIDI tests drive a patch through HOST messages: `tests/src/test_midi.cpp` reads
`tests/src/test_midi.mid` (made by `tests/src/create_test_midi.cpp`) and, for every event of track 0,
calls `context->sendMessageToReceiverV(HV_HASH_<X>IN, 0, "fff"/"ff", ...)` BEFORE one
`hv_processInline` of 1024 samples at 48 kHz (quotes: crates/pdlang-codegen/testdata/midiin/hvcc_quotes.txt
[D1]-[D6]). This runner feeds the SAME message list to hvcc's own build and to pdlang:

  * the EVENT LIST `crates/pdlang-codegen/testdata/midiin/midi_test_events.txt` (committed; `--make-events`
    regenerates it) is the exact sequence of calls test_midi.cpp makes, extracted by compiling
    test_midi.cpp VERBATIM against a stub `Heavy_heavy.h` that prints each `sendMessageToReceiverV` /
    `hv_processInline` call (`send <hash> <delay_ms> <floats>` / `process <n>`), over the .mid that
    create_test_midi.cpp writes. hvcc's checkout does not hold its `tests/src/midifile` submodule (empty dir),
    so `--make-events` / `--verbatim` need a midifile checkout at the pinned commit 78a85f5 (`--midifile DIR`);
  * hvN / hvE: hvcc's generated C + `tests/tools/midi_hv_main.c` (the event list on stdin ->
    `hv_sendMessageToReceiver` / `hv_processInline`, test_midi.cpp's printHook), gcc HV_SIMD_NONE (the
    template Makefile's flags) and emcc (-sSTANDALONE_WASM, wasmtime), each vs the golden;
  * hvT (only with `--verbatim DIR`): hvcc's C + test_midi.cpp VERBATIM + midifile + the .mid, gcc
    HV_SIMD_NONE -- proves the event list reproduces hvcc's own main (hvT must equal hvN);
  * natG / natH / wasmG / wasmE / wasmH: pdlang's ctx object (`render-emit-ctx[-wasm]`) +
    `tests/tools/pdlang_midi_shim.c` (the event list on stdin -> `pdlang_send` / `pdlang_process`);
    arm: `render-emit-ctx-arm` + the shim links for thumbv7em hard-float.

A row PASSES iff hvN=G, hvE=G (unless --no-emcc), natG, natH, wasmG, wasmE, wasmH are MATCH and arm is OK
(control_vectors.py's 7-column + ARM contract). If hvcc's own build disagrees with the golden (hvN != G or
hvE != G) the row is ORACLE-BLOCKED: reported with hvcc's output, neither a pass nor a failure.
A `--probe-fail` row (deliberately wrong golden) is `EXPECTED-FAIL ok` iff natG and wasmG both DIFF.
A probe's event list is `<stem>.events.txt` beside it (else the test_midi list); its golden `<stem>.golden.txt`.

`--midi-out` adds hvcc's `tests/test_midi_out.py` vectors (the SAME event list:
test_midi_out.cpp's main is test_midi.cpp's except for its hook), and `--out-probe` / `--out-probe-fail` add probes of that
suite. A midi_out row's hvcc side is `tests/tools/midi_out_hv_main.c` (test_midi_out.cpp's sendHook VERBATIM, +
test_midi.cpp's print hook so a probe's print lines show), its pdlang side the same shim, whose
`pdlang_host_send` prints what that hook prints. Same 7-column + ARM contract.

Exit 0 iff no row is bad (bad = not PASS / EXPECTED-FAIL ok / ORACLE-BLOCKED). `--gate` (the `midi-gate` leg of
`ci/run.sh full`) also counts an ORACLE-BLOCKED or HVCC-OK row as bad: every row the gate runs matches hvcc's
golden, so hvcc's build (or a stored reference of it) disagreeing with the golden fails the gate instead of
hiding a row, and a run without `--pdlang` judges nothing. Stdlib only; reuses control_vectors.py's hvcc driver,
compare and build helpers.

`--audio-probe <pd>` / `--audio-probe-fail <pd>` add rows whose host MIDI input (or
output) shares a patch with a signal path, observed on the AUDIO as well as the trace. They run through
param_vectors.py's `--probe-audio` route UNCHANGED (its C drivers param_hv_main.c / pdlang_param_shim.c send any
receiver hash and print hvcc's send hook, so a `__hv_<x>in` message and an `s __hv_<x>out @hv_param` send work there as
a host parameter's do): the trace columns (hvN=G ... wasmH, descN descW descD, arm) plus aN aW aG (snr_cluster vs hvcc
native / emcc, C1: >= harness.SNR_PASS_DB or inf; the optional `<stem>.audio.txt` spot golden). Such a row's
`<stem>.events.txt` is in param_vectors.py's format (`send <receiver NAME | 0xHASH> <delay_ms> [floats]`, `process
<n>`). Its table is printed after the MIDI table, with its own `# midi audio rows=` line; the `# midi rows=` summary
counts it too. Without these flags the run is unchanged, row for row and line for line.
`--audio-out-probe <pd>` (host MIDI OUTPUT beside a signal path) judges the trace on the midi_out suite instead (the
same event list, names hashed; `<stem>.golden.txt` in test_midi_out.cpp's hook format) and takes only the audio
columns from that route; see `run_audio_out_row` for why its trace / descriptor columns cannot judge a MIDI send.
"""
from __future__ import annotations

import argparse
import ast
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass, field
from pathlib import Path
from typing import Dict, List, Optional, Sequence, Tuple

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.dont_write_bytecode = True  # importing refcache must not leave __pycache__ in the tree
import control_vectors as cv  # noqa: E402
import refcache  # noqa: E402  (the hvcc reference store; PDLANG_REFCACHE=off = never used)

TESTS = cv.TESTS
MIDI_DIR = TESTS / "pd" / "midi"
TEST_MIDI_PY = TESTS / "test_midi.py"
MIDI_OUT_DIR = TESTS / "pd" / "midi_out"
TEST_MIDI_OUT_PY = TESTS / "test_midi_out.py"
TEST_MIDI_CPP = TESTS / "src" / "test_midi.cpp"
CREATE_MIDI_CPP = TESTS / "src" / "create_test_midi.cpp"
EVENTS = HERE.parent.parent / "crates/pdlang-codegen/testdata/midiin/midi_test_events.txt"
HV_MAIN = HERE / "midi_hv_main.c"
HV_OUT_MAIN = HERE / "midi_out_hv_main.c"
SHIM = HERE / "pdlang_midi_shim.c"
MIDIFILE_COMMIT = "78a85f51f92b7f57904c2d14f1813f5a6f7e7318"
MIDIFILE_SRCS = ["MidiFile.cpp", "MidiEventList.cpp", "MidiMessage.cpp", "MidiEvent.cpp", "Binasc.cpp"]
MIDIREALTIMEIN = 0x6FFF0BCF

COLS = ["hvN=G", "hvE=G", "natG", "natH", "wasmG", "wasmE", "wasmH", "arm"]

# A stub Heavy API: test_midi.cpp compiled against it prints the calls it makes (the event list).
STUB_H = r"""
#pragma once
#include <cstdio>
#include <cstdarg>
#include <cstdint>
#include <cstring>
typedef uint32_t hv_uint32_t;
typedef struct HvMessage { hv_uint32_t ts; } HvMessage;
class HeavyContextInterface {
 public:
  // test_midi.cpp's only send: one line per call, its float varargs as sent (%.9g of the float).
  bool sendMessageToReceiverV(hv_uint32_t hash, double delayMs, const char *format, ...) {
    va_list ap;
    va_start(ap, format);
    printf("send %08x %.17g", (unsigned) hash, delayMs);
    const int n = (int) strlen(format);
    for (int i = 0; i < n; ++i) {
      if (format[i] != 'f') { printf(" !"); continue; }
      // test_midi.cpp passes ONE vararg to the MIDIREALTIMEIN "ff" send: the 2nd is undefined
      // there (never read here: `?`).
      if (hash == 0x%(rt)08X && i >= 1) { printf(" ?"); continue; }
      printf(" %%.9g", (double) (float) va_arg(ap, double));
    }
    va_end(ap);
    printf("\n");
    return true;
  }
};
typedef void (HvPrintHook_t)(HeavyContextInterface *, const char *, const char *, const HvMessage *);
static inline HeavyContextInterface *hv_heavy_new_with_options(double, int, int, int) {
  return new HeavyContextInterface();
}
static inline void hv_setPrintHook(HeavyContextInterface *, HvPrintHook_t *) {}
static inline float hv_samplesToMilliseconds(HeavyContextInterface *, hv_uint32_t n) { return (float) n; }
static inline hv_uint32_t hv_msg_getTimestamp(const HvMessage *m) { return m->ts; }
static inline int hv_processInline(HeavyContextInterface *, float *, float *, int n) {
  printf("process %d\n", n);
  return n;
}
static inline void hv_delete(HeavyContextInterface *c) { delete c; }
""".replace("%(rt)08X", f"{MIDIREALTIMEIN:08X}").replace("%%", "%")


@dataclass
class Row:
    name: str
    pd: str
    expect_fail: bool = False
    upstream: bool = False
    suite: str = "midi"   # "midi_out" = hvcc's side is midi_out_hv_main.c (the send hook)
    cols: Dict[str, str] = field(default_factory=dict)
    status: str = "?"
    detail: str = ""
    wall_s: float = 0.0
    traces: Dict[str, List[str]] = field(default_factory=dict)


def parse_test_midi(path: Path = TEST_MIDI_PY) -> List[Tuple[str, str, bool]]:
    """(method, pd file, skipped) for every test method of hvcc's tests/test_midi.py."""
    tree = ast.parse(path.read_text())
    out = []
    for node in ast.walk(tree):
        if isinstance(node, ast.ClassDef):
            for f in node.body:
                if isinstance(f, ast.FunctionDef) and f.name.startswith("test_"):
                    skipped = any((isinstance(d, ast.Attribute) and d.attr == "SkipTest")
                                  or (isinstance(d, ast.Name) and d.id == "SkipTest") for d in f.decorator_list)
                    pd = None
                    for c in ast.walk(f):
                        if isinstance(c, ast.Call) and getattr(c.func, "attr", "") == "_test_midi_patch":
                            pd = c.args[0].value
                    if pd:
                        out.append((f.name, pd, skipped))
    return out


def run(cmd: List[str], cwd: Path, stdin: Optional[bytes] = None, timeout: int = 600) -> subprocess.CompletedProcess:
    return subprocess.run(cmd, capture_output=True, cwd=str(cwd), input=stdin, timeout=timeout,
                          preexec_fn=cv._no_core)


def lines(r: subprocess.CompletedProcess, what: str) -> List[str]:
    return cv._lines(r, what)


def cxx() -> str:
    return "clang++" if shutil.which("clang++") else "g++"


# --------------------------------------------------------------------------- the event list
def make_mid(midifile: Path, work: Path) -> Path:
    """create_test_midi.cpp (verbatim, built as setUpClass builds it) -> work/test_midi.mid."""
    work.mkdir(parents=True, exist_ok=True)
    srcs = [str(midifile / "src" / s) for s in MIDIFILE_SRCS]
    # create_test_midi.cpp uses uint8_t without <cstdint>; the image's libstdc++ does not
    # include it transitively (upstream's setUpClass ignores the build failure). The ONLY
    # deviation: `-include cstdint`.
    lines(run([cxx(), "-include", "cstdint", str(CREATE_MIDI_CPP)] + srcs + ["-I", str(midifile / "include"), "-o",
               str(work / "create_test_midi")], work), "build create_test_midi")
    lines(run([str(work / "create_test_midi")], work), "run create_test_midi")
    return work / "test_midi.mid"


def make_events(midifile: Path, work: Path) -> str:
    """The calls test_midi.cpp (VERBATIM) makes on test_midi.mid, as an event-list text."""
    work.mkdir(parents=True, exist_ok=True)
    # The checkout's commit, read from .git/HEAD (detached at the pin; no git in the image).
    head = (midifile / ".git" / "HEAD").read_text().strip() if (midifile / ".git" / "HEAD").exists() else ""
    sha = head if not head.startswith("ref:") else (midifile / ".git" / head[5:].strip()).read_text().strip()
    if sha != MIDIFILE_COMMIT:
        raise SystemExit(f"--midifile {midifile}: HEAD {sha!r} is not hvcc's pinned submodule {MIDIFILE_COMMIT}")
    mid = make_mid(midifile, work / "mid")
    stub = work / "stub"
    stub.mkdir(parents=True, exist_ok=True)
    (stub / "Heavy_heavy.h").write_text(STUB_H)
    (stub / "Heavy_heavy.hpp").write_text("#pragma once\n")
    srcs = [str(midifile / "src" / s) for s in MIDIFILE_SRCS]
    lines(run([cxx(), "-std=c++11", str(TEST_MIDI_CPP)] + srcs + ["-I", str(stub), "-I",
               str(midifile / "include"), "-o", str(work / "dump")], work), "build the event dumper")
    calls = lines(run([str(work / "dump"), str(mid)], work), "run the event dumper")
    digest = hashlib.sha256(mid.read_bytes()).hexdigest()
    hdr = [
        "# The host calls hvcc's tests/src/test_midi.cpp makes, in order.",
        "# Regenerate: python3 tests/tools/midi_vectors.py --make-events --midifile <midifile checkout @ "
        f"{MIDIFILE_COMMIT[:7]}>",
        f"# test_midi.mid (create_test_midi.cpp, built with {cxx()}): sha256 {digest}, {mid.stat().st_size} bytes",
        "# `send <hash> <delay_ms> <floats>` = context->sendMessageToReceiverV(hash, delay, \"f..\", ...);",
        "# `process <n>` = hv_processInline(context, NULL, out, n). `?` = undefined in hvcc's main (the 2nd",
        f"# float of its one-vararg MIDIREALTIMEIN 0x{MIDIREALTIMEIN:08x} \"ff\" send): both drivers send 0.0f.",
    ]
    return "\n".join(hdr + calls) + "\n"


def events_for(pd: Path, default: Path) -> Path:
    own = pd.parent / f"{pd.stem}.events.txt"
    return own if own.exists() else default


# --------------------------------------------------------------------------- hvcc builds
def hvcc_c(pd: Path, work: Path) -> Path:
    hv = cv.run_hvcc(pd, work / "build")
    st, why = cv.judge_notifs(cv.TestCall(method=pd.stem, kind="run", pd=pd.name), hv)
    if st != "ok":
        raise RuntimeError(f"hvcc: {st} {why}")
    return work / "build" / "c"


def hvcc_native(c_dir: Path, work: Path, main: Path, extra: Sequence[Path] = (), inc: Sequence[Path] = (),
                cc: str = "gcc", tag: str = "N") -> Path:
    """hvcc's C + `main` (+ extra sources) with the template Makefile's flags, HV_SIMD_NONE."""
    cxxc = {"gcc": "g++", "clang": "clang++"}[cc]
    obj = work / f"obj_{tag}"
    obj.mkdir(parents=True, exist_ok=True)
    objs = []
    srcs = sorted(p for p in c_dir.iterdir() if p.suffix in (".c", ".cpp")) + [main] + list(extra)
    incs = sum((["-I", str(i)] for i in [c_dir] + list(inc)), [])
    for k, src in enumerate(srcs):
        o = obj / f"{k}_{src.stem}.o"
        if src.suffix == ".c":
            cmd = [cc, "-c", "-o", str(o), str(src)] + cv.C_FLAGS + cv.COMMON_FLAGS + cv.SIMD_FLAGS["HV_SIMD_NONE"]
        else:
            cmd = [cxxc, "-c", "-o", str(o), str(src)] + cv.CXX_FLAGS + cv.COMMON_FLAGS + cv.SIMD_FLAGS["HV_SIMD_NONE"]
        lines(run(cmd + incs, work), f"compile {src.name}")
        objs.append(str(o))
    exe = work / f"heavy_{tag}"
    lines(run([cxxc, "-o", str(exe)] + objs, work), "link hvcc")
    return exe


def hvcc_emcc(c_dir: Path, work: Path, events: bytes, main: Path = HV_MAIN) -> List[str]:
    obj = work / "obj_emcc"
    obj.mkdir(parents=True, exist_ok=True)
    objs = []
    for k, src in enumerate(sorted(p for p in c_dir.iterdir() if p.suffix in (".c", ".cpp")) + [main]):
        comp, std = (cv.EMXX, cv.CXX_FLAGS) if src.suffix == ".cpp" else (cv.EMCC, cv.C_FLAGS)
        o = obj / f"{k}_{src.stem}.o"
        lines(run([comp, "-c", "-o", str(o), str(src), "-I", str(c_dir)] + std
                  + ["-Wno-unused-function", "-DHV_SIMD_NONE"], work), f"emcc {src.name}")
        objs.append(str(o))
    wasm = work / "heavy_emcc.wasm"
    lines(run([cv.EMXX, "-sSTANDALONE_WASM", "-o", str(wasm)] + objs, work), "emcc link")
    return lines(run([cv.WASMTIME, "run", str(wasm)], work, stdin=events), "wasmtime run (hvcc)")


# --------------------------------------------------------------------------- the hvcc reference store
# What a midi row READS from an hvcc build: the native and the emcc `run` lines for one event list.
# hvcc's C is never stored (random object ids per build).
def _midi_fresh(pd: Path, work: Path, hv_main: Path, ev: bytes, cc: str, emcc: bool):
    """The hvcc side of a midi row. -> (hvN lines, hvE lines or None, C dir)."""
    c_dir = hvcc_c(pd, work)
    hvN = lines(run([str(hvcc_native(c_dir, work, hv_main, cc=cc))], work, stdin=ev), "hvcc NONE run")
    hvE = hvcc_emcc(c_dir, work, ev, hv_main) if emcc else None
    return hvN, hvE, c_dir


def midi_code_inputs(hv_main: Path) -> dict:
    fns = [cv.run_hvcc, cv.judge_notifs, cv.TestCall, cv._lines, cv._no_core, run, lines, hvcc_c, hvcc_native,
           hvcc_emcc, _midi_fresh, hvcc_midi_ref]
    consts = [cv.HVCC_SCRIPT, cv.SIMD_FLAGS, cv.COMMON_FLAGS, cv.C_FLAGS, cv.CXX_FLAGS, str(cv.EMCC), str(cv.EMXX),
              str(cv.WASMTIME), str(cv.HVCC_PY)]
    return refcache.code_key(fns, [hv_main], consts)


def hvcc_midi_ref(pd: Path, work: Path, hv_main: Path, ev: bytes, cc: str, emcc: bool):
    """`_midi_fresh` through the reference store. `hv_main` = midi_hv_main.c (suite midi) or midi_out_hv_main.c
    (suite midi_out): the driver file is in the key. A hit and a miss decode the same stored bytes; `off` runs
    `_midi_fresh` and decodes the same way. A build with a `cRandom_init` (hvcc's midi rows are never pinned) is
    a random draw: returned, never stored. -> (hvN lines, hvE lines or None)."""
    def build():
        hvN, hvE, c_dir = _midi_fresh(pd, work, hv_main, ev, cc, emcc)
        blob = json.dumps({"hvN": hvN, "hvE": hvE}, sort_keys=True, ensure_ascii=True)
        return {"ref.json": blob.encode("ascii")}, not refcache.c_has_random(c_dir)

    def inputs():
        return {"route": "midi-ref", "pd": refcache.pd_inputs(pd), "events": refcache.sha_bytes(ev), "cc": cc,
                "emcc": emcc, "code": midi_code_inputs(hv_main)}

    d = json.loads(refcache.lookup_or_build("midi-ref", inputs, build)["ref.json"])
    return d["hvN"], d["hvE"]


# --------------------------------------------------------------------------- pdlang builds
def pdlang_traces(bin_path: Path, pd: Path, work: Path, events: bytes) -> Tuple[Dict[str, List[str]], str]:
    work.mkdir(parents=True, exist_ok=True)
    out: Dict[str, List[str]] = {}
    r = run([str(bin_path), "render-emit-ctx", str(pd), str(work / "p.o")] + cv.HVCC_MODE, work)
    if r.returncode != 0:
        raise RuntimeError(f"pdlang render-emit-ctx rc {r.returncode}: {r.stderr.decode(errors='replace')[-400:]}")
    lines(run(["gcc", "-O2", "-o", str(work / "p_nat"), str(SHIM), str(work / "p.o"), "-lm"], work),
          "native shim link")
    out["nat"] = lines(run([str(work / "p_nat")], work, stdin=events), "native run")
    r = run([str(bin_path), "render-emit-ctx-wasm", str(pd), str(work / "p_w.o")] + cv.HVCC_MODE, work)
    if r.returncode != 0:
        raise RuntimeError(f"pdlang render-emit-ctx-wasm rc {r.returncode}")
    clang = str(cv.WASI_SDK / "bin" / "clang")
    lines(run([clang, "--target=wasm32-wasip1", f"--sysroot={cv.WASI_SDK / 'share' / 'wasi-sysroot'}", "-O2",
               "-o", str(work / "p.wasm"), str(SHIM), str(work / "p_w.o")], work), "wasm shim link")
    out["wasm"] = lines(run([cv.WASMTIME, "run", str(work / "p.wasm")], work, stdin=events), "wasmtime run")
    r = run([str(bin_path), "render-emit-ctx-arm", str(pd), str(work / "p_a.o")] + cv.HVCC_MODE, work)
    if r.returncode != 0:
        arm = f"emit-rc{r.returncode}"
    else:
        r = run([cv.ARM_GCC] + cv.ARM_FLAGS + ["-o", str(work / "p.elf"), str(SHIM), str(work / "p_a.o"), "-lm"],
                work)
        arm = "OK" if r.returncode == 0 else "LINK-FAIL"
    return out, arm


# --------------------------------------------------------------------------- one row
def run_row(row: Row, bin_path: Optional[Path], events: Path, scratch: Path, cc: str, emcc: bool,
            verbatim: Optional[Path]) -> Row:
    t0 = time.time()
    pd = Path(row.pd)
    work = scratch / f"midi_{row.name}"
    ev = events.read_bytes()
    golden = cv.read_golden(pd)
    try:
        if golden is None:
            raise RuntimeError(f"{cv.golden_path(pd).name} missing")
        hv_main = HV_OUT_MAIN if row.suite == "midi_out" else HV_MAIN
        if verbatim is not None and row.suite == "midi":
            hvN, hvE, c_dir = _midi_fresh(pd, work, hv_main, ev, cc, emcc)  # --verbatim needs the C dir: never cached
        else:
            hvN, hvE = hvcc_midi_ref(pd, work, hv_main, ev, cc, emcc)  # through the reference store
        row.traces["golden"], row.traces["hvcc_none"] = golden, hvN
        pairs = {"hvN=G": (hvN, golden)}
        if emcc:
            row.traces["hvcc_emcc"] = hvE
            pairs["hvE=G"] = (hvE, golden)
        if verbatim is not None and row.suite == "midi":
            mid = make_mid(verbatim, work / "mid")
            exe = hvcc_native(c_dir, work, TEST_MIDI_CPP, [verbatim / "src" / s for s in MIDIFILE_SRCS],
                              [verbatim / "include"], cc=cc, tag="T")
            hvT = lines(run([str(exe), str(mid)], work), "hvcc verbatim test_midi.cpp run")
            row.traces["hvcc_verbatim"] = hvT
            pairs["hvT=N"] = (hvT, hvN)
        if bin_path is not None:
            pdl, arm = pdlang_traces(bin_path, pd, work / "pdlang", ev)
            row.traces["pdlang_nat"], row.traces["pdlang_wasm"] = pdl["nat"], pdl["wasm"]
            pairs.update({"natG": (pdl["nat"], golden), "natH": (pdl["nat"], hvN),
                          "wasmG": (pdl["wasm"], golden), "wasmH": (pdl["wasm"], hvN)})
            if emcc:
                pairs["wasmE"] = (pdl["wasm"], row.traces["hvcc_emcc"])
            row.cols["arm"] = arm
    except Exception as e:  # noqa: BLE001 -- a failure is a reported row
        row.status, row.detail = "ERROR", str(e).replace("\n", " | ")[:400]
        row.wall_s = time.time() - t0
        return row
    first = ""
    for col, (a, b) in pairs.items():
        eq, why = cv.compare_lines(a, b)
        row.cols[col] = "MATCH" if eq else "DIFF"
        if not eq and not first:
            first = f"[{col}] {why}"
    row.detail = (f"lines G={len(golden)} hvN={len(row.traces['hvcc_none'])} " + first).strip()
    row.status = row_status(row, emcc, bin_path is not None)
    row.wall_s = time.time() - t0
    return row


def row_status(row: Row, emcc: bool, pdlang: bool) -> str:
    c = row.cols
    if c.get("hvT=N", "MATCH") != "MATCH":
        return "EVENTS-MISMATCH"   # the event list does not reproduce hvcc's own main
    if row.expect_fail:
        return "EXPECTED-FAIL ok" if (c.get("natG") == "DIFF" and c.get("wasmG") == "DIFF") else "UNEXPECTED PASS"
    if c.get("hvN=G") != "MATCH" or (emcc and c.get("hvE=G") != "MATCH"):
        return "ORACLE-BLOCKED"
    if not pdlang:
        return "HVCC-OK"
    must = ["natG", "natH", "wasmG", "wasmH"] + (["wasmE"] if emcc else [])
    ok = all(c.get(k) == "MATCH" for k in must) and c.get("arm") == "OK"
    return "PASS" if ok else "FAIL"


def render(rows: Sequence[Row], extra: bool) -> str:
    cols = COLS + (["hvT=N"] if extra else [])
    out = [f"{'row':<34} {'exp':<4} " + " ".join(f"{c:<6}" for c in cols) + f" {'result':<17} {'wall_s':>6}  detail"]
    for r in rows:
        out.append(f"{r.name:<34} {'fail' if r.expect_fail else 'pass':<4} "
                   + " ".join(f"{r.cols.get(c, '-')[:6]:<6}" for c in cols)
                   + f" {r.status:<17} {r.wall_s:>6.1f}  {r.detail[:200]}")
    return "\n".join(out)


# --------------------------------------------------------------------------- the audio route
def audio_rows(probes: Sequence[str], fails: Sequence[str]) -> list:
    """param_vectors.py rows of kind `audio` / `audiofail` for `--audio-probe(-fail)`."""
    if not probes and not fails:
        return []
    import param_vectors as pv  # noqa: E402 -- only when an audio row runs (pv imports this module)
    return ([pv.Row(name=Path(p).stem, pd=str(Path(p).resolve()), kind="audio") for p in probes]
            + [pv.Row(name=Path(p).stem, pd=str(Path(p).resolve()), kind="audiofail") for p in fails])


def run_audio_row(row, bin_path: Optional[Path], scratch: Path, cc: str, emcc: bool):
    """One audio row through param_vectors.run_row, unchanged (its shared adc~ input is written once per scratch)."""
    import param_vectors as pv  # noqa: E402
    return pv.run_row(row, bin_path, scratch, cc, emcc)


OUT_AUDIO_COLS = ["hvG", "hvNE", "aN", "aW", "aG"]


def run_audio_out_row(stem_pd: str, bin_path: Optional[Path], scratch: Path, cc: str, emcc: bool) -> Row:
    """`--audio-out-probe <pd>`, a patch with host MIDI OUTPUT and a signal path. Two runs of
    the same param-format event list `<stem>.events.txt`:
      * the TRACE: a midi_out-suite row (hvcc side midi_out_hv_main.c = test_midi_out.cpp's send hook, pdlang side
        pdlang_midi_shim.c's pdlang_host_send) on the list with every receiver name hashed (param_vectors.resolve_events
        gives exactly this file's `send <hash> ...` format), vs `<stem>.golden.txt` in that hook's format;
      * the AUDIO: param_vectors.py's --probe-audio route, of which ONLY the audio columns are used (hvG hvNE aN aW aG).
        Its trace / descriptor columns cannot judge a MIDI output send: its hvcc metadata lists `__hv_<x>out` as an
        out parameter, which hvcc's own extern info filters out (compiler.py filter_midi_from_out_parameters, quotes
        hvparam [C2]) and pdlang's descriptor therefore omits, and its shim names a host send by that
        descriptor.
    PASS iff the trace row is PASS (7 columns + ARM) and hvG, aG MATCH and aN (and aW with emcc) >= SNR_PASS_DB."""
    import harness as hz  # noqa: E402
    import param_vectors as pv  # noqa: E402
    pd = Path(stem_pd).resolve()
    row = Row(name=pd.stem, pd=str(pd), suite="midi_out")
    t0 = time.time()
    try:
        ev = pv.resolve_events(pd.parent / f"{pd.stem}.events.txt")
        scratch.mkdir(parents=True, exist_ok=True)
        evf = scratch / f"{pd.stem}.events.resolved.txt"
        evf.write_bytes(ev)
        run_row(row, bin_path, evf, scratch, cc, emcc, None)
        arow = pv.run_row(pv.Row(name=pd.stem, pd=str(pd), kind="audio"), bin_path, scratch / "audio", cc, emcc)
    except Exception as e:  # noqa: BLE001 -- a failure is a reported row
        row.status, row.detail = "ERROR", str(e).replace("\n", " | ")[:400]
        row.wall_s = time.time() - t0
        return row
    for c in OUT_AUDIO_COLS:
        if c in arow.cols:
            row.cols[c] = arow.cols[c]
    if arow.status == "ERROR":
        row.status, row.detail = "ERROR", f"[audio] {arow.detail}"
    elif row.status == "PASS" or (row.status == "HVCC-OK" and bin_path is None):
        aok = row.cols.get("hvG") == "MATCH"
        if bin_path is not None:
            bar = hz.SNR_PASS_DB
            aok = (aok and row.cols.get("aG") == "MATCH" and arow.audio_db.get("aN", float("-inf")) >= bar
                   and (not emcc or arow.audio_db.get("aW", float("-inf")) >= bar))
        if not aok:
            row.status = "FAIL" if bin_path is not None and row.cols.get("hvG") == "MATCH" else "ORACLE-BLOCKED"
            row.detail = (row.detail + " [audio] " + " ".join(f"{c}={row.cols.get(c, '-')}" for c in OUT_AUDIO_COLS)
                          + " " + arow.detail).strip()
    row.wall_s = time.time() - t0
    return row


def render_audio_out(rows: Sequence[Row]) -> str:
    cols = COLS + OUT_AUDIO_COLS
    out = [f"{'row':<34} {'exp':<4} " + " ".join(f"{c:<6}" for c in cols) + f" {'result':<17} {'wall_s':>6}  detail"]
    for r in rows:
        out.append(f"{r.name:<34} {'pass':<4} " + " ".join(f"{r.cols.get(c, '-')[:6]:<6}" for c in cols)
                   + f" {r.status:<17} {r.wall_s:>6.1f}  {r.detail[:240]}")
    return "\n".join(out)


def render_audio(rows: Sequence) -> str:
    """param_vectors.py's table plus its two hvcc-only audio columns (hvG: the spot golden on hvcc native; hvNE:
    snr_cluster(hvcc native, hvcc emcc)), which its own table does not print."""
    import param_vectors as pv  # noqa: E402
    cols = pv.COLS + ["hvG", "hvNE"] + pv.AUDIO_COLS
    out = [f"{'row':<34} {'kind':<9} " + " ".join(f"{c:<6}" for c in cols) + f" {'result':<17} {'wall_s':>6}  detail"]
    for r in rows:
        out.append(f"{r.name:<34} {r.kind:<9} " + " ".join(f"{r.cols.get(c, '-')[:6]:<6}" for c in cols)
                   + f" {r.status:<17} {r.wall_s:>6.1f}  {r.detail[:240]}")
    return "\n".join(out)


def main(argv: Optional[Sequence[str]] = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--pdlang", metavar="BIN", help="pdlang binary (omit: hvcc columns only)")
    ap.add_argument("--only", action="append", default=[], help="test method of tests/test_midi.py")
    ap.add_argument("--all", action="store_true", help="include @SkipTest methods (test_midiin)")
    ap.add_argument("--probe", action="append", default=[], help="probe .pd (+ .golden.txt, [.events.txt])")
    ap.add_argument("--probe-fail", action="append", default=[], help="negative probe (golden deliberately wrong)")
    ap.add_argument("--no-upstream", action="store_true", help="probes only")
    ap.add_argument("--midi-out", action="store_true",
                    help="also the vectors of hvcc's tests/test_midi_out.py (host output)")
    ap.add_argument("--out-probe", action="append", default=[], help="a midi_out-suite probe")
    ap.add_argument("--out-probe-fail", action="append", default=[], help="a midi_out-suite negative probe")
    ap.add_argument("--audio-probe", action="append", default=[],
                    help="a probe whose MIDI I/O shares the patch with a signal path: trace + AUDIO columns "
                         "(param_vectors.py's --probe-audio route; events in its format)")
    ap.add_argument("--audio-probe-fail", action="append", default=[],
                    help="an AUDIO negative of that route (its <stem>.audio.txt deliberately wrong)")
    ap.add_argument("--audio-out-probe", action="append", default=[],
                    help="a probe with host MIDI OUTPUT beside a signal path: the midi_out-suite trace + "
                         "the AUDIO columns of the --probe-audio route (events in param_vectors.py's format)")
    ap.add_argument("--events", default=str(EVENTS), help="the default event list")
    ap.add_argument("--cc", choices=["gcc", "clang"], default="gcc")
    ap.add_argument("--no-emcc", action="store_true")
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--scratch", default=os.path.join(os.environ.get("SCRATCH_DIR", "/tmp"), "pdlang_midivec"))
    ap.add_argument("--midifile", help="a midifile checkout at hvcc's pinned submodule commit")
    ap.add_argument("--make-events", action="store_true", help="regenerate --events from test_midi.cpp + .mid")
    ap.add_argument("--check-events", action="store_true",
                    help="regenerate the event list into scratch and require it == --events")
    ap.add_argument("--verbatim", action="store_true",
                    help="also build hvcc's test_midi.cpp VERBATIM (+ --midifile): column hvT=N")
    ap.add_argument("--gate", action="store_true",
                    help="an ORACLE-BLOCKED or HVCC-OK row is bad too (ci/run.sh midi-gate)")
    a = ap.parse_args(argv)
    scratch = Path(a.scratch)
    scratch.mkdir(parents=True, exist_ok=True)
    mf = Path(a.midifile).resolve() if a.midifile else None
    if a.make_events or a.check_events:
        if mf is None:
            raise SystemExit("--make-events / --check-events need --midifile")
        text = make_events(mf, scratch / "events")
        if a.make_events:
            Path(a.events).write_text(text)
            print(f"wrote {a.events}: {sum(1 for l in text.splitlines() if l.startswith('send'))} sends, "
                  f"{sum(1 for l in text.splitlines() if l.startswith('process'))} process call(s)")
            return 0
        same = text == Path(a.events).read_text()
        print(f"check-events: regenerated == {a.events}: {same}")
        if not same:
            return 1
    if a.verbatim and mf is None:
        raise SystemExit("--verbatim needs --midifile")
    tests = parse_test_midi()
    names = {m: (pd, sk, "midi") for m, pd, sk in tests}
    out_tests = parse_test_midi(TEST_MIDI_OUT_PY) if a.midi_out else []
    names.update({m: (pd, sk, "midi_out") for m, pd, sk in out_tests})
    rows: List[Row] = []
    if not a.no_upstream:
        want = a.only or [m for m, _, sk in tests + out_tests if a.all or not sk]
        for m in want:
            if m not in names:
                print(f"midi_vectors: {m} is not a test of {TEST_MIDI_PY}"
                      + (f" or {TEST_MIDI_OUT_PY}" if a.midi_out else ""), file=sys.stderr)
                return 2
            pd, _, suite = names[m]
            rows.append(Row(name=m, pd=str((MIDI_OUT_DIR if suite == "midi_out" else MIDI_DIR) / pd), upstream=True,
                            suite=suite))
    for p in a.probe:
        rows.append(Row(name=Path(p).stem, pd=str(Path(p).resolve())))
    for p in a.probe_fail:
        rows.append(Row(name=Path(p).stem, pd=str(Path(p).resolve()), expect_fail=True))
    for p in a.out_probe:
        rows.append(Row(name=Path(p).stem, pd=str(Path(p).resolve()), suite="midi_out"))
    for p in a.out_probe_fail:
        rows.append(Row(name=Path(p).stem, pd=str(Path(p).resolve()), expect_fail=True, suite="midi_out"))
    bin_path = Path(a.pdlang).resolve() if a.pdlang else None
    ev_default = Path(a.events).resolve()
    print(f"midi_vectors: {len(rows)} row(s); pdlang={bin_path}; events={ev_default}; cc={a.cc}; "
          f"emcc={not a.no_emcc}; verbatim={a.verbatim}", flush=True)
    # The audio rows (param_vectors.py's --probe-audio route, run unchanged).
    arows = audio_rows(a.audio_probe, a.audio_probe_fail)
    if arows or a.audio_out_probe:
        import param_vectors as pv  # noqa: E402
        for d in (scratch / "audio", scratch / "audio_out" / "audio"):
            d.mkdir(parents=True, exist_ok=True)
            pv.write_adc_input(d)  # the ONE shared adc~ input of that route, written once per run
        print(f"midi_vectors: {len(arows)} audio row(s), {len(a.audio_out_probe)} audio-out row(s) "
              f"(param_vectors.py --probe-audio route)", flush=True)
    t0 = time.time()
    with ThreadPoolExecutor(max_workers=max(1, a.jobs)) as ex:
        afut = [ex.submit(run_audio_row, r, bin_path, scratch / "audio", a.cc, not a.no_emcc) for r in arows]
        ofut = [ex.submit(run_audio_out_row, p, bin_path, scratch / "audio_out", a.cc, not a.no_emcc)
                for p in a.audio_out_probe]
        rows = list(ex.map(lambda r: run_row(r, bin_path, events_for(Path(r.pd), ev_default), scratch, a.cc,
                                             not a.no_emcc, mf if a.verbatim else None), rows))
        arows = [f.result() for f in afut]
        orows = [f.result() for f in ofut]
    print(render(rows, a.verbatim))
    ok = ("PASS", "EXPECTED-FAIL ok") if a.gate else ("PASS", "EXPECTED-FAIL ok", "ORACLE-BLOCKED", "HVCC-OK")
    if orows:
        print(render_audio_out(orows))
        print(f"# midi audio-out rows={len(orows)} pass={sum(r.status == 'PASS' for r in orows)} "
              f"oracle_blocked={sum(r.status == 'ORACLE-BLOCKED' for r in orows)} "
              f"bad={sum(1 for r in orows if r.status not in ok)}")
    if arows:
        print(render_audio(arows))
        print(f"# midi audio rows={len(arows)} pass={sum(r.status == 'PASS' for r in arows)} "
              f"expected_fail_ok={sum(r.status == 'EXPECTED-FAIL ok' for r in arows)} "
              f"oracle_blocked={sum(r.status == 'ORACLE-BLOCKED' for r in arows)} "
              f"bad={sum(1 for r in arows if r.status not in ok)}")
    allr = list(rows) + list(arows) + list(orows)
    bad = sum(1 for r in allr if r.status not in ok)
    print(f"# midi rows={len(allr)} pass={sum(r.status == 'PASS' for r in allr)} "
          f"expected_fail_ok={sum(r.status == 'EXPECTED-FAIL ok' for r in allr)} "
          f"oracle_blocked={sum(r.status == 'ORACLE-BLOCKED' for r in allr)} "
          f"hvcc_ok={sum(r.status == 'HVCC-OK' for r in allr)} bad={bad} wall={time.time() - t0:.1f}s")
    for r in rows:
        if r.status == "ORACLE-BLOCKED":
            print(f"## ORACLE-BLOCKED {r.name}: hvcc native ({len(r.traces.get('hvcc_none', []))} lines):")
            for ln in r.traces.get("hvcc_none", [])[:12]:
                print(f"##   {ln}")
    return 0 if bad == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
