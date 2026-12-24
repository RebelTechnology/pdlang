#!/usr/bin/env python3
"""control_vectors.py -- the hvcc `tests/pd/control` vector oracle.

hvcc parity includes passing hvcc's own tests/pd/** signal + control vectors. This
runner reproduces, for every test method in hvcc's `tests/test_control.py`, what
hvcc's own framework does (`tests/framework/base_control.py` + `base_test.py`):

  1. run `hvcc.compile_dataflow(<patch>, <out>)` and apply base_test._run_hvcc's
     notification rules (errors fail a normal test; expect-error / expect-warning
     tests check the NotificationEnum);
  2. copy `tests/src/test_control.c` (the template main: a print hook printing
     `[@ %.3f] %s: %s`, 48000 Hz, BLOCK_SIZE 1024, `num_iterations` calls of
     hv_processInline) next to the generated C;
  3. compile every generated .c/.cpp with the template Makefile's flags
     (`-Werror -Wno-unused-function -gdwarf-4 -Wno-#warnings <simd flags>`,
     C: `-std=c11`, C++: `-std=c++11 -fno-exceptions -fno-rtti`; link with the C++
     driver) -- once per SIMD flavour hvcc tests on this machine (x86:
     HV_SIMD_NONE, HV_SIMD_SSE, HV_SIMD_SSE_FMA, HV_SIMD_AVX);
  4. run `heavy <num_iterations>`, take stdout, and compare it line-for-line with
     `<stem>.golden.txt` (exactly `assertEqual(result, golden)`).

Deviations from the upstream framework (all deliberate, all reported):
  * We compile directly (no `make`/jinja2 template render): the template's
    `f.split(".")[0] + ".o"` object naming breaks on any path containing a dot
    (a scratch dir under a dotted folder, `~/.cache/...`). Same flags, same sources, same link.
  * The compiler is selectable (`--cc gcc|clang`). The template says CC=clang;
    the pdlang oracle compiler is gcc 13.3 (harness.py). Default: gcc. Run both.
  * A test whose golden file is missing is reported as `no-golden` (upstream
    `self.fail`s it too) -- never as a pass.
  * An expect-error test where hvcc reports NO error is reported as
    `expect-error MISSING` (upstream base_test._run_hvcc then returns normally, so
    upstream would silently PASS it -- a framework quirk, recorded as a finding).
  * `allow_warnings` is accepted but UNUSED upstream (`_test_control_patch` never
    reads it); we record the warnings hvcc emitted so the quirk is visible.

Also: an object INVENTORY per patch (every `#X obj` / msg / atom, abstractions
from hvcc's `libs/pd` and local abstractions named) and a class:
  S  loadbang-only, single instant: every golden print at [@ 0.000], no object
     from T/V/X;
  T  needs logical time: an object in TIME_OBJECTS, or any golden print at t > 0;
  V  value / list / symbol objects (VALUE_OBJECTS);
  X  tables, MIDI, GUI, expr, externs, signal (~) objects (EXTRA_OBJECTS / `~`).
Priority X > T > V > S (a test is in the most demanding class it touches).

Exit status: 0 iff every selected test produced a result row (no runner crash).
hvcc-side DIFF / errors are FINDINGS (printed, counted), not runner failures --
the tier is non-gating. `--strict` exits 1 on any row that is not MATCH /
expect-error ok / expect-warning ok / skipped.

Stdlib only (runs with the image's python3; hvcc runs in $PDLANG_HVCC_PY).
"""
from __future__ import annotations

import argparse
import ast
import json
import os
import platform
import re
try:
    import resource
except ImportError:  # pragma: no cover -- non-POSIX
    resource = None
import shutil
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass, field, asdict
from pathlib import Path
from typing import Dict, List, Optional, Sequence, Tuple

sys.dont_write_bytecode = True  # importing refcache must not leave __pycache__ in the tree
sys.path.insert(0, str(Path(__file__).resolve().parent))
import refcache  # noqa: E402  (the hvcc reference store; PDLANG_REFCACHE=off = never used)

# ci/container.sh sets PDLANG_HVCC_SRC; the image sets PDLANG_HVCC_PY.
HVCC_ROOT = Path(os.environ.get("PDLANG_HVCC_SRC") or sys.exit("control_vectors.py: set PDLANG_HVCC_SRC (the hvcc checkout)"))
HVCC_PY = Path(os.environ.get("PDLANG_HVCC_PY") or sys.exit("control_vectors.py: set PDLANG_HVCC_PY (the hvcc venv python)"))
TESTS = HVCC_ROOT / "tests"
CONTROL_DIR = TESTS / "pd" / "control"
TEST_CONTROL_PY = TESTS / "test_control.py"
TEMPLATE_MAIN = TESTS / "src" / "test_control.c"
LIBS_PD = HVCC_ROOT / "hvcc" / "interpreters" / "pd2hv" / "libs" / "pd"

# tests/framework/base_test.py simd_flags (verbatim)
SIMD_FLAGS: Dict[str, List[str]] = {
    "HV_SIMD_NONE": ["-DHV_SIMD_NONE"],
    "HV_SIMD_SSE": ["-msse", "-msse2", "-msse3", "-mssse3", "-msse4.1", "-msse4.2"],
    "HV_SIMD_SSE_FMA": ["-msse", "-msse2", "-msse3", "-mssse3", "-msse4.1", "-msse4.2", "-mfma"],
    "HV_SIMD_AVX": ["-msse", "-msse2", "-msse3", "-mssse3", "-msse4.1", "-msse4.2", "-mavx", "-mfma"],
    "HV_SIMD_NEON": ["-mcpu=cortex-a7", "-mfloat-abi=hard"],
}
# tests/framework/template/Makefile COMMONFLAGS / CFLAGS / CXXFLAGS (verbatim)
COMMON_FLAGS = ["-Werror", "-Wno-unused-function", "-gdwarf-4", "-Wno-#warnings"]
C_FLAGS = ["-std=c11"]
CXX_FLAGS = ["-std=c++11", "-fno-exceptions", "-fno-rtti"]


def default_flavours() -> List[str]:
    """base_control._test_control_patch: NONE always; x86 adds SSE, SSE_FMA, AVX; arm adds NEON."""
    m = platform.machine()
    if m.startswith("x86"):
        return ["HV_SIMD_NONE", "HV_SIMD_SSE", "HV_SIMD_SSE_FMA", "HV_SIMD_AVX"]
    if m.startswith("arm"):
        return ["HV_SIMD_NONE", "HV_SIMD_NEON"]
    return ["HV_SIMD_NONE"]


# --------------------------------------------------------------------------- test list
@dataclass
class TestCall:
    method: str           # test_* method name
    kind: str             # run | expect_error | expect_warning
    pd: str               # patch file name (relative to tests/pd/control)
    num_iterations: int = 1
    allow_warnings: bool = True
    enum: str = ""        # NotificationEnum member for expect_* calls
    skipped: str = ""     # @unittest.skip reason, if any
    call_index: int = 0   # >0 when one method makes several calls (test_empty_patch)


def _const(node: ast.AST):
    if isinstance(node, ast.Attribute):  # NotificationEnum.X
        return node.attr
    try:
        return ast.literal_eval(node)
    except ValueError:
        return None


def parse_test_control(path: Path = TEST_CONTROL_PY) -> List[TestCall]:
    """Every `self._test_control_patch*` call in every `test_*` method, in file order."""
    tree = ast.parse(path.read_text())
    out: List[TestCall] = []
    kinds = {"_test_control_patch": "run",
             "_test_control_patch_expect_error": "expect_error",
             "_test_control_patch_expect_warning": "expect_warning"}
    for cls in [n for n in tree.body if isinstance(n, ast.ClassDef)]:
        for fn in [n for n in cls.body if isinstance(n, ast.FunctionDef) and n.name.startswith("test_")]:
            skipped = ""
            for dec in fn.decorator_list:
                if (isinstance(dec, ast.Call) and isinstance(dec.func, ast.Attribute)
                        and dec.func.attr == "skip"):
                    skipped = str(_const(dec.args[0])) if dec.args else "skip"
            idx = 0
            for node in ast.walk(fn):
                if not (isinstance(node, ast.Call) and isinstance(node.func, ast.Attribute)
                        and node.func.attr in kinds):
                    continue
                kind = kinds[node.func.attr]
                args = [_const(a) for a in node.args]
                kw = {k.arg: _const(k.value) for k in node.keywords}
                tc = TestCall(method=fn.name, kind=kind, pd=str(args[0] if args else kw.get("pd_file")),
                              skipped=skipped, call_index=idx)
                if kind == "run":
                    tc.num_iterations = int(kw.get("num_iterations", args[1] if len(args) > 1 else 1))
                    tc.allow_warnings = bool(kw.get("allow_warnings", True))
                else:
                    tc.enum = str(kw.get("expected_enum", args[1] if len(args) > 1 else ""))
                out.append(tc)
                idx += 1
    # ast.walk is breadth-first; calls inside one method are siblings, so file order holds
    return out


# --------------------------------------------------------------------------- traces
TRACE_RE = re.compile(r"^\[@ (-?\d+\.\d{3})\] (.*?): (.*)$")


@dataclass
class TraceLine:
    t_ms: float
    name: str
    value: str


def parse_trace(lines: Sequence[str]) -> Tuple[List[TraceLine], List[int]]:
    """Parse `[@ <ms>] <name>: <value>` lines (template printHook). Returns
    (parsed, indices of lines that do not match the format)."""
    parsed: List[TraceLine] = []
    bad: List[int] = []
    for i, ln in enumerate(lines):
        m = TRACE_RE.match(ln)
        if m:
            parsed.append(TraceLine(float(m.group(1)), m.group(2), m.group(3)))
        else:
            bad.append(i)
    return parsed, bad


_C1_NAN = re.compile(r"(?<![\w.])-nan\b")


def c1_nan(line: str) -> str:
    """C1's NaN rule (a NaN equals any NaN, whatever its sign or payload): a printed
    `-nan` reads as `nan`. The same token rule as tests/tools/plibpd.py `c1`; every other token is untouched."""
    return _C1_NAN.sub("nan", line)


def compare_lines(result: Sequence[str], golden: Sequence[str]) -> Tuple[bool, str]:
    """assertEqual(result, golden) under C1's NaN rule (a printed `nan` and `-nan` are equal; nothing else
    differs). Returns (equal, a one-line description of the first difference)."""
    if [c1_nan(x) for x in result] == [c1_nan(x) for x in golden]:
        return True, ""
    n = min(len(result), len(golden))
    for i in range(n):
        if c1_nan(result[i]) != c1_nan(golden[i]):
            return False, f"line {i + 1}: got {result[i]!r} want {golden[i]!r}"
    if len(result) < len(golden):
        return False, f"result has {len(result)} lines, golden {len(golden)}; first missing: {golden[n]!r}"
    return False, f"result has {len(result)} lines, golden {len(golden)}; first extra: {result[n]!r}"


# --------------------------------------------------------------------------- inventory
TIME_OBJECTS = {"metro", "delay", "del", "pipe", "timer", "line", "makenote", "vline~", "realtime"}
VALUE_OBJECTS = {"value", "v", "list", "symbol", "pack", "unpack", "makefilename", "route",
                 "select", "sel", "swap", "float", "f", "int", "i", "bang", "b"}
# NOTE: VALUE_OBJECTS is the inventory's V set only for the objects that store or
# dispatch on non-float atoms; float/int/bang/swap/route/select are kept here so the
# per-object counts show them, but they DO NOT by themselves move a test to V -- see
# V_TRIGGER below (the objects that carry lists/symbols or a shared variable).
V_TRIGGER = {"value", "v", "list", "symbol", "pack", "unpack", "makefilename"}
EXTRA_OBJECTS = {"table", "array", "tabread", "tabwrite", "tabread4~", "tabosc4~", "soundfiler",
                 "notein", "noteout", "ctlin", "ctlout", "bendin", "bendout", "pgmin", "pgmout",
                 "touchin", "touchout", "polytouchin", "polytouchout", "midiin", "midiout",
                 "midirealtimein", "sysexin", "midiclkin", "midiclkout",
                 "bng", "tgl", "nbx", "hsl", "vsl", "hradio", "vradio", "cnv", "vu",
                 "floatatom", "symbolatom", "listbox", "expr", "expr~", "_array"}


def _pd_records(text: str) -> List[List[str]]:
    """Split a .pd file into records (`;`-terminated, `\\;` escaped) of atoms."""
    recs: List[List[str]] = []
    buf: List[str] = []
    cur = ""
    i = 0
    while i < len(text):
        c = text[i]
        if c == "\\" and i + 1 < len(text):
            cur += text[i:i + 2]
            i += 2
            continue
        if c == ";":
            if cur.strip():
                buf.extend(cur.split())
            recs.append(buf)
            buf, cur = [], ""
        else:
            cur += c
        i += 1
    return [r for r in recs if r]


NEST = "^"  # prefix for objects inside an expanded local abstraction


def _declare_paths(recs: List[List[str]], here: Path) -> List[Path]:
    out: List[Path] = []
    for rec in recs:
        # `#X declare -path p ...` (the patch header record hvcc reads)
        if rec[:2] == ["#X", "declare"]:
            toks = rec[2:]
            for i, tok in enumerate(toks[:-1]):
                if tok == "-path":
                    out.append((here / toks[i + 1]).resolve())
    return out


def pd_objects(pd_path: Path, _seen: Optional[set] = None, _search: Sequence[Path] = ()) -> List[str]:
    """Object names a patch instantiates, in file order (dups kept). Message boxes
    are `msg`, atoms their GUI name, subpatch canvases `pd`, arrays `array`.
    hvcc libs/pd abstractions are suffixed `@lib` and local abstractions `@abs`
    (searched in the patch dir, then its `declare -path` dirs, then the parent's);
    a LOCAL abstraction is expanded (its objects appended after it, prefixed NEST)."""
    seen = _seen if _seen is not None else set()
    names: List[str] = []
    try:
        text = pd_path.read_text(errors="replace")
    except OSError:
        return names
    recs = _pd_records(text)
    search = [pd_path.parent.resolve()] + _declare_paths(recs, pd_path.parent) + list(_search)
    for rec in recs:
        head = rec[0]
        if head != "#X" or len(rec) < 2:
            continue
        kind = rec[1]
        if kind == "restore":
            names.append("pd")
        elif kind == "obj" and len(rec) > 4:
            n = rec[4]
            if n.endswith(",") and len(n) > 1:
                n = n[:-1]
            local = next((d / f"{n}.pd" for d in search if (d / f"{n}.pd").exists()), None)
            lib = LIBS_PD / f"{n}.pd"
            if local is not None and str(local) not in seen:
                names.append(f"{n}@abs")
                seen.add(str(local))
                names.extend(NEST + x for x in pd_objects(local, seen, search))
                seen.discard(str(local))
            elif lib.exists():
                names.append(f"{n}@lib")
            else:
                names.append(n)
        elif kind == "obj":
            names.append("(empty-obj)")
        elif kind == "msg":
            names.append("msg")
        elif kind in ("floatatom", "symbolatom", "listbox"):
            names.append(kind)
        elif kind == "array":
            names.append("array")
    return names


def base_name(n: str) -> str:
    return n.lstrip(NEST).split("@", 1)[0]


GUI_OBJECTS = {"bng", "tgl", "nbx", "hsl", "vsl", "hradio", "vradio", "cnv", "vu", "knob",
               "floatatom", "symbolatom", "listbox"}


def classify(objects: Sequence[str], trace: Sequence[TraceLine],
             ignore: frozenset = frozenset()) -> Tuple[str, List[str]]:
    """Return (class, reasons). Priority X > T > V > S. `ignore` drops object
    names first (classify(..., ignore=GUI_OBJECTS) = the class a test would have
    if its GUI objects were plain message objects, which is how hvcc lowers them:
    libs/pd/bng.pd etc. are abstractions over core message objects)."""
    names = {base_name(o) for o in objects} - set(ignore)
    x = sorted(n for n in names if n in EXTRA_OBJECTS or n.endswith("~"))
    if x:
        return "X", x
    t = sorted(n for n in names if n in TIME_OBJECTS)
    late = [ln for ln in trace if ln.t_ms != 0.0]
    if t or late:
        return "T", t + ([f"print@{late[0].t_ms:.3f}ms"] if late else [])
    v = sorted(n for n in names if n in V_TRIGGER)
    if v:
        return "V", v
    return "S", []


# --------------------------------------------------------------------------- hvcc
HVCC_SCRIPT = r"""
import json, sys
from pathlib import Path
import hvcc
from hvcc.interpreters.pd2hv.NotificationEnum import NotificationEnum
pd, out = Path(sys.argv[1]), Path(sys.argv[2])
res = hvcc.compile_dataflow(pd, out, verbose=False)
rows = []
for stage, r in res.root.items():
    rows.append({"stage": stage, "has_error": bool(r.notifs.has_error),
                 "errors": [[e.enum.name, e.message, e.enum.value] for e in r.notifs.errors],
                 "warnings": [[w.enum.name, w.message, w.enum.value] for w in r.notifs.warnings]})
# enum aliases share a value (ERROR_TRIGGER_ABFS == ERROR_PACK_FLOAT_ARGUMENTS == 2003);
# upstream compares enum members, i.e. by value -- so ship the full name->value map
enum_map = {k: v.value for k, v in NotificationEnum.__members__.items()}
print("HVCC_JSON " + json.dumps({"stages": rows, "enum": enum_map}))
"""


def run_hvcc(pd_path: Path, out_dir: Path) -> dict:
    if out_dir.exists():
        shutil.rmtree(out_dir)
    out_dir.mkdir(parents=True)
    r = subprocess.run([str(HVCC_PY), "-c", HVCC_SCRIPT, str(pd_path), str(out_dir)],
                       capture_output=True, text=True, timeout=300)
    for ln in r.stdout.splitlines():
        if ln.startswith("HVCC_JSON "):
            return json.loads(ln[len("HVCC_JSON "):])
    raise RuntimeError(f"hvcc driver crashed (rc {r.returncode}):\n{r.stdout[-2000:]}\n{r.stderr[-2000:]}")


def judge_notifs(call: TestCall, hv: dict) -> Tuple[str, str]:
    """base_test._run_hvcc's rules. `hv` = {"stages": [...], "enum": {name: value}}.
    Enums are compared BY VALUE, as upstream's `expected_enum in [e.enum ...]` does
    (aliases). Returns (status, detail): status in {ok, hvcc-error, expect-error ok,
    expect-error WRONG-ENUM, expect-error MISSING, expect-warning ok, expect-warning MISSING}."""
    stages = hv["stages"]
    want = hv.get("enum", {}).get(call.enum)
    if call.kind == "run":
        for s in stages:
            if s["has_error"]:
                msg = s["errors"][0][1] if s["errors"] else "(has_error, no message)"
                return "hvcc-error", f"{s['stage']}: {msg}"
        return "ok", ""
    if call.kind == "expect_warning":
        pd2hv = [s for s in stages if s["stage"] == "pd2hv"]
        warns = [w[0] for s in pd2hv for w in s["warnings"]]
        if want is not None and want in [w[2] for s in pd2hv for w in s["warnings"]]:
            return "expect-warning ok", f"{call.enum}"
        return "expect-warning MISSING", f"pd2hv warnings {warns}"
    # expect_error
    for s in stages:
        if not s["has_error"]:
            continue
        if s["stage"] == "pd2hv":
            enums = [e[0] for e in s["errors"]]
            if want is not None and want in [e[2] for e in s["errors"]]:
                alias = "" if call.enum in enums else f" (reported as alias {enums[0]}, same value {want})"
                return "expect-error ok", f"pd2hv {call.enum}{alias}: {s['errors'][0][1]}"
            return "expect-error WRONG-ENUM", f"pd2hv errors {enums}"
        if s["stage"] == "hvcc" and s["errors"]:
            return "expect-error ok", f"hvcc stage error (no enum checked upstream): {s['errors'][0][1]}"
        return "expect-error WRONG-ENUM", f"{s['stage']} error (upstream self.fail)"
    return "expect-error MISSING", "hvcc reported no error (upstream _run_hvcc returns normally -> would PASS)"


# --------------------------------------------------------------------------- build + run
def build_heavy(c_dir: Path, exe: Path, flavour: str, cc: str) -> None:
    cxx = {"gcc": "g++", "clang": "clang++"}[cc]
    simd = SIMD_FLAGS[flavour]
    obj_dir = exe.parent / f"obj_{flavour}"
    obj_dir.mkdir(parents=True, exist_ok=True)
    objs: List[str] = []
    for src in sorted(c_dir.iterdir()):
        if src.suffix == ".c":
            cmd = [cc, "-c", "-o", str(obj_dir / (src.stem + ".o")), str(src)] + C_FLAGS + COMMON_FLAGS + simd
        elif src.suffix == ".cpp":
            cmd = [cxx, "-c", "-o", str(obj_dir / (src.stem + ".o")), str(src)] + CXX_FLAGS + COMMON_FLAGS + simd
        else:
            continue
        r = subprocess.run(cmd, capture_output=True, text=True, timeout=600)
        if r.returncode != 0:
            raise RuntimeError(f"compile {src.name} [{flavour}] failed:\n{r.stderr[-3000:]}")
        objs.append(cmd[3])
    r = subprocess.run([cxx, "-o", str(exe)] + objs, capture_output=True, text=True, timeout=600)
    if r.returncode != 0:
        raise RuntimeError(f"link [{flavour}] failed:\n{r.stderr[-3000:]}")


@dataclass
class Result:
    method: str
    pd: str
    kind: str
    num_iterations: int
    status: str
    detail: str = ""
    cls: str = ""
    cls_reasons: List[str] = field(default_factory=list)
    cls_sans_gui: str = ""
    objects: List[str] = field(default_factory=list)
    flavours: Dict[str, str] = field(default_factory=dict)
    warnings: List[str] = field(default_factory=list)
    golden_lines: int = 0
    wall_s: float = 0.0


def _no_core() -> None:
    if resource is not None:
        resource.setrlimit(resource.RLIMIT_CORE, (0, 0))


def golden_path(pd: Path, sr: Optional[str] = None) -> Path:
    """A sample-rate row (`--probe-sr SR:PATH`) reads `<stem>.sr<SR>.golden.txt`."""
    return pd.parent / (f"{pd.stem}.sr{sr}.golden.txt" if sr else f"{pd.stem}.golden.txt")


def read_golden(pd: Path, sr: Optional[str] = None) -> Optional[List[str]]:
    g = golden_path(pd, sr)
    if not g.exists():
        return None
    return "".join(g.read_text().splitlines(keepends=True)).splitlines()


def run_one(call: TestCall, scratch: Path, flavours: Sequence[str], cc: str) -> Result:
    t0 = time.time()
    pd = CONTROL_DIR / call.pd
    objs = pd_objects(pd)
    golden = read_golden(pd)
    trace, _ = parse_trace(golden or [])
    cls, reasons = classify(objs, trace)
    res = Result(call.method if not call.call_index else f"{call.method}#{call.call_index}",
                 call.pd, call.kind, call.num_iterations, status="?", cls=cls, cls_reasons=reasons,
                 cls_sans_gui=classify(objs, trace, frozenset(GUI_OBJECTS))[0],
                 objects=objs, golden_lines=len(golden or []))
    if call.skipped:
        res.status, res.detail = "skipped", f"@unittest.skip({call.skipped!r})"
        res.wall_s = time.time() - t0
        return res
    work = scratch / res.method
    out = work / "build"
    try:
        hv = run_hvcc(pd, out)
        stages = hv["stages"]
    except Exception as e:  # noqa: BLE001 -- a crash is a reported row, not a runner crash
        res.status, res.detail = "hvcc-crash", str(e).splitlines()[0][:300]
        res.wall_s = time.time() - t0
        return res
    res.warnings = [f"{s['stage']}:{w[0]}" for s in stages for w in s["warnings"]]
    st, detail = judge_notifs(call, hv)
    if call.kind != "run" or st != "ok":
        res.status, res.detail = st, detail
        res.wall_s = time.time() - t0
        return res
    if golden is None:
        res.status, res.detail = "no-golden", f"{golden_path(pd).name} missing (upstream self.fail)"
        res.wall_s = time.time() - t0
        return res
    c_dir = out / "c"
    shutil.copy2(TEMPLATE_MAIN, c_dir)
    statuses = []
    first_diff = ""
    for fl in flavours:
        exe = work / f"heavy_{fl}"
        try:
            build_heavy(c_dir, exe, fl, cc)
        except Exception as e:  # noqa: BLE001
            res.flavours[fl] = "build-error"
            statuses.append("build-error")
            first_diff = first_diff or f"[{fl}] " + str(e).replace("\n", " | ")[:400]
            continue
        try:
            # cwd = the test's scratch dir and no core file: a crashing hvcc build
            # (test_threshold under AVX) must not drop core.* files into the tree
            r = subprocess.run([str(exe), str(call.num_iterations)], capture_output=True, timeout=300,
                               cwd=str(work), preexec_fn=_no_core)
        except subprocess.TimeoutExpired:
            res.flavours[fl] = "timeout"
            statuses.append("run-error")
            continue
        if r.returncode != 0:
            res.flavours[fl] = f"rc{r.returncode}"
            statuses.append("run-error")
            first_diff = first_diff or f"[{fl}] exit {r.returncode}: {r.stderr.decode(errors='replace')[-300:]}"
            continue
        lines = r.stdout.decode("utf-8").splitlines()
        (work / f"stdout_{fl}.txt").write_text("\n".join(lines) + ("\n" if lines else ""))
        eq, why = compare_lines(lines, golden)
        res.flavours[fl] = "MATCH" if eq else "DIFF"
        statuses.append("MATCH" if eq else "DIFF")
        if not eq:
            first_diff = first_diff or f"[{fl}] {why}"
    if all(s == "MATCH" for s in statuses):
        res.status = "MATCH"
    elif "build-error" in statuses:
        res.status = "build-error"
    elif "run-error" in statuses:
        res.status = "run-error"
    else:
        res.status = "DIFF"
    res.detail = first_diff
    res.wall_s = time.time() - t0
    return res


OK_STATUSES = {"MATCH", "expect-error ok", "expect-warning ok", "skipped"}


def render_table(results: Sequence[Result], flavours: Sequence[str]) -> str:
    short = {"HV_SIMD_NONE": "none", "HV_SIMD_SSE": "sse", "HV_SIMD_SSE_FMA": "fma",
             "HV_SIMD_AVX": "avx", "HV_SIMD_NEON": "neon"}
    lines = [f"{'test':<34} {'patch':<34} {'cls':<3} {'iters':>5} {'result':<24} "
             + " ".join(f"{short[f]:<5}" for f in flavours) + f" {'wall_s':>7}  detail"]
    for r in results:
        fl = " ".join(f"{r.flavours.get(f, '-')[:5]:<5}" for f in flavours)
        lines.append(f"{r.method:<34} {r.pd:<34} {r.cls:<3} {r.num_iterations:>5} {r.status:<24} "
                     f"{fl} {r.wall_s:>7.1f}  {r.detail[:160]}")
    return "\n".join(lines)


def summarise(results: Sequence[Result]) -> str:
    out = []
    by_status: Dict[str, int] = {}
    for r in results:
        by_status[r.status] = by_status.get(r.status, 0) + 1
    out.append("SUMMARY status: " + ", ".join(f"{k}={v}" for k, v in sorted(by_status.items())))
    classes = ["S", "T", "V", "X"]
    statuses = sorted(by_status)
    out.append("SUMMARY per class (rows = class, cols = status):")
    out.append(f"  {'cls':<4}{'total':>6}  " + "  ".join(f"{s}" for s in statuses))
    for c in classes:
        rs = [r for r in results if r.cls == c]
        out.append(f"  {c:<4}{len(rs):>6}  " + "  ".join(f"{sum(1 for r in rs if r.status == s)}"
                                                       for s in statuses))
    return "\n".join(out)


def inventory_report(results: Sequence[Result]) -> str:
    out = ["INVENTORY per test (class: objects in file order, local abstraction bodies prefixed ^)"]
    for r in results:
        out.append(f"  {r.method:<34} {r.cls}/{r.cls_sans_gui} [{', '.join(r.cls_reasons)}]  {' '.join(r.objects)}")
    counts: Dict[str, Dict[str, int]] = {}
    for r in results:
        for n in sorted({o.lstrip(NEST) for o in r.objects}):
            counts.setdefault(n, {"tests": 0, "S": 0, "T": 0, "V": 0, "X": 0})
            counts[n]["tests"] += 1
            counts[n][r.cls] += 1
    out.append("INVENTORY per object (number of test rows that instantiate it, by class)")
    out.append(f"  {'object':<22}{'tests':>6}{'S':>5}{'T':>5}{'V':>5}{'X':>5}")
    for n, c in sorted(counts.items(), key=lambda kv: (-kv[1]["tests"], kv[0])):
        out.append(f"  {n:<22}{c['tests']:>6}{c['S']:>5}{c['T']:>5}{c['V']:>5}{c['X']:>5}")
    cls_n = {c: sum(1 for r in results if r.cls == c) for c in "STVX"}
    out.append("INVENTORY per class: " + ", ".join(f"{c}={n}" for c, n in cls_n.items()))
    sg = {c: sum(1 for r in results if r.cls_sans_gui == c) for c in "STVX"}
    out.append("INVENTORY per class with GUI objects (bng/tgl/nbx/sliders/radios/cnv/atoms) treated as plain "
               "message objects (cls/sans-gui column): " + ", ".join(f"{c}={n}" for c, n in sg.items()))
    return "\n".join(out)


# --------------------------------------------------------------------------- pdlang leg
# `--pdlang BIN` compares pdlang's print trace (the ctx-ABI
# module linked with tests/tools/pdlang_print_shim.c) LINE-EXACT with the golden AND
# with hvcc's HV_SIMD_NONE stdout, on native (gcc) and wasm (wasi-sdk + wasmtime;
# hvcc side = the same hvcc C built with emcc and run under wasmtime), and
# hard-float-links the thumbv7em object (no run). A print trace is text, so
# the SNR oracle does not apply; hvcc's own framework uses assertEqual.
# hvcc's tests/test_control.py vectors themselves are not rows here: their patches are the compliance suite's
# `tests/patches/ctlvec/ctlvec-test-*.pd`, whose `-hvcc` rows (tests/cases/ctlvec.mk: the run vectors against hvcc's
# own C, the expect-error vectors as `refused` rows, test_tabread_no_args as a `warned` row) replace them. The default
# upstream list is empty, so `--pdlang` runs its probes only; `--only METHOD` still runs a vector here.

# Every pdlang emit here is compared with hvcc, so it names hvcc mode explicitly (the driver default is pdlang), and
# exposes every receive to the host as hvcc does (`--host-receive-all`; the render commands' default is the public
# driver's rule, under which a plain receive nothing sends to is not a host entry point). midi_vectors, param_vectors,
# fm_report and plib_report emit with this list too.
HVCC_MODE = ["-fcompat=hvcc", "--host-receive-all"]
PRINT_SHIM = Path(__file__).resolve().parent / "pdlang_print_shim.c"
WASI_SDK = Path(os.environ.get("WASI_SDK", "/opt/wasi-sdk"))
WASMTIME = os.environ.get("WASMTIME", "/opt/wasmtime/wasmtime")
ARM_GCC = str(Path(os.environ.get("ARM_GNU_BIN", "/opt/arm-gnu/bin")) / "arm-none-eabi-gcc")
ARM_FLAGS = ["-mcpu=cortex-m4", "-mthumb", "-mfloat-abi=hard", "-mfpu=fpv4-sp-d16", "--specs=nosys.specs"]
EMCC = os.environ.get("EMCC", "/opt/emsdk/upstream/emscripten/emcc")
EMXX = os.environ.get("EMXX", "/opt/emsdk/upstream/emscripten/em++")
# columns of a pdlang row, in table order
PDL_COLS = ["hvN=G", "hvE=G", "natG", "natH", "wasmG", "wasmE", "wasmH", "arm"]


@dataclass
class PdlRow:
    name: str
    pd: str
    expect_fail: bool
    num_iterations: int
    cols: Dict[str, str] = field(default_factory=dict)
    status: str = "?"
    detail: str = ""
    wall_s: float = 0.0
    traces: Dict[str, List[str]] = field(default_factory=dict)


def _run(cmd: List[str], cwd: Path, timeout: int = 600) -> subprocess.CompletedProcess:
    return subprocess.run(cmd, capture_output=True, cwd=str(cwd), timeout=timeout, preexec_fn=_no_core)


def _lines(r: subprocess.CompletedProcess, what: str) -> List[str]:
    if r.returncode != 0:
        raise RuntimeError(f"{what}: exit {r.returncode}: {r.stderr.decode(errors='replace')[-400:]}")
    return r.stdout.decode("utf-8").splitlines()


def pdlang_traces(bin_path: Path, pd: Path, work: Path, iters: int,
                  sr: Optional[str] = None) -> Tuple[Dict[str, List[str]], str]:
    """(traces {'nat','wasm'}, arm status). Raises on an emit/link/run error. `sr`
    is passed to the shim as argv[2] (pdlang_init's sample rate; default 48000)."""
    sr_arg = [sr] if sr else []
    work.mkdir(parents=True, exist_ok=True)
    out: Dict[str, List[str]] = {}
    r = _run([str(bin_path), "render-emit-ctx", str(pd), str(work / "p.o")] + HVCC_MODE, work)
    if r.returncode != 0:
        raise RuntimeError(f"pdlang render-emit-ctx rc {r.returncode}: {r.stderr.decode(errors='replace')[-400:]}")
    r = _run(["gcc", "-O2", "-o", str(work / "p_nat"), str(PRINT_SHIM), str(work / "p.o"), "-lm"], work)
    _lines(r, "native shim link")
    out["nat"] = _lines(_run([str(work / "p_nat"), str(iters)] + sr_arg, work), "native run")
    r = _run([str(bin_path), "render-emit-ctx-wasm", str(pd), str(work / "p_w.o")] + HVCC_MODE, work)
    if r.returncode != 0:
        raise RuntimeError(f"pdlang render-emit-ctx-wasm rc {r.returncode}")
    clang = str(WASI_SDK / "bin" / "clang")
    r = _run([clang, "--target=wasm32-wasip1", f"--sysroot={WASI_SDK / 'share' / 'wasi-sysroot'}", "-O2",
              "-o", str(work / "p.wasm"), str(PRINT_SHIM), str(work / "p_w.o")], work)
    _lines(r, "wasm shim link")
    out["wasm"] = _lines(_run([WASMTIME, "run", str(work / "p.wasm"), str(iters)] + sr_arg, work),
                         "wasmtime run")
    r = _run([str(bin_path), "render-emit-ctx-arm", str(pd), str(work / "p_a.o")] + HVCC_MODE, work)
    if r.returncode != 0:
        arm = f"emit-rc{r.returncode}"
    else:
        r = _run([ARM_GCC] + ARM_FLAGS + ["-o", str(work / "p.elf"), str(PRINT_SHIM), str(work / "p_a.o"), "-lm"],
                 work)
        arm = "OK" if r.returncode == 0 else "LINK-FAIL"
    return out, arm


def hvcc_emcc_trace(c_dir: Path, work: Path, iters: int) -> List[str]:
    """hvcc's generated C + the UNMODIFIED template main, HV_SIMD_NONE, built with
    emcc (-sSTANDALONE_WASM) and run under wasmtime: the wasm-libc oracle."""
    obj_dir = work / "obj_emcc"
    obj_dir.mkdir(parents=True, exist_ok=True)
    objs: List[str] = []
    for src in sorted(c_dir.iterdir()):
        if src.suffix not in (".c", ".cpp"):
            continue
        comp, std = (EMXX, CXX_FLAGS) if src.suffix == ".cpp" else (EMCC, C_FLAGS)
        o = obj_dir / (src.stem + ".o")
        r = _run([comp, "-c", "-o", str(o), str(src)] + std + ["-Wno-unused-function", "-DHV_SIMD_NONE"], work)
        _lines(r, f"emcc {src.name}")
        objs.append(str(o))
    wasm = work / "heavy_emcc.wasm"
    _lines(_run([EMXX, "-sSTANDALONE_WASM", "-o", str(wasm)] + objs, work), "emcc link")
    return _lines(_run([WASMTIME, "run", str(wasm), str(iters)], work), "wasmtime run (hvcc)")


def refcache_code_inputs() -> Dict[str, object]:
    """Key part: the source of every function and constant that generates, builds or runs hvcc
    for the control route (`hvcc_ctl_ref`), and the template main it links."""
    import inspect
    fns = [run_hvcc, judge_notifs, build_heavy, hvcc_emcc_trace, _run, _lines, _no_core, hvcc_ctl_ref, TestCall]
    consts = [HVCC_SCRIPT, SIMD_FLAGS, COMMON_FLAGS, C_FLAGS, CXX_FLAGS, str(EMCC), str(EMXX),
              str(WASMTIME), str(HVCC_PY), TEMPLATE_MAIN.name]
    return {"src": [refcache.sha_text(inspect.getsource(f)) for f in fns],
            "consts": refcache.sha_text(repr(consts)),
            "template_main": refcache.file_sha(TEMPLATE_MAIN)}


def hvcc_ctl_ref(pd: Path, work: Path, iters: int, sr: Optional[str], cc: str, emcc: bool,
                 policy: str) -> Tuple[dict, Optional[List[str]], Optional[List[str]]]:
    """Everything the pdlang control rows read from hvcc for one patch, through the reference store:
    (hv dict of `run_hvcc`, native HV_SIMD_NONE trace lines, emcc trace lines).
    `policy` says when hvcc's C is built and run: "ok-run" = only when judge_notifs(kind run) says ok
    (run_pdlang_row), "always" (an expect-warning row pdlang compiles), "never" (the hv dict only: an
    expect-error row). Not built = (hv, None, None). `sr` rewrites the template main's one 48000.0
    (a `--probe-sr` row). A hit skips the build; `off` always runs it (`fresh`)."""
    def fresh():
        hv = run_hvcc(pd, work / "build")
        c_dir = work / "build" / "c"
        build = policy == "always" or (policy == "ok-run" and
                                       judge_notifs(TestCall(method=pd.stem, kind="run", pd=pd.name), hv)[0] == "ok")
        nat = em = None
        if build:
            shutil.copy2(TEMPLATE_MAIN, c_dir)
            if sr:
                # A sample-rate row changes ONLY the template main's
                # `hv_heavy_new(48000.0)` constant (checked to occur exactly once).
                main_c = (c_dir / TEMPLATE_MAIN.name).read_text()
                if main_c.count("48000.0") != 1:
                    raise RuntimeError("template main: the 48000.0 sample-rate constant is not unique")
                (c_dir / TEMPLATE_MAIN.name).write_text(main_c.replace("48000.0", repr(float(sr))))
            build_heavy(c_dir, work / "heavy_NONE", "HV_SIMD_NONE", cc)
            nat = _lines(_run([str(work / "heavy_NONE"), str(iters)], work), "hvcc NONE run")
            em = hvcc_emcc_trace(c_dir, work, iters) if emcc else None
        return hv, nat, em

    if refcache.active() == "off":
        return fresh()
    inputs = {"route": "ctl-ref", "pd": refcache.pd_inputs(pd), "iters": iters, "sr": sr, "cc": cc,
              "emcc": emcc, "policy": policy, "code": refcache_code_inputs()}

    def build():
        hv, nat, em = fresh()
        cpp = work / "build" / "c" / "Heavy_heavy.cpp"
        random_draw = cpp.is_file() and "cRandom_init" in cpp.read_text(errors="replace")  # unpinned: a draw
        blob = json.dumps({"hv": hv, "nat": nat, "em": em}, ensure_ascii=True, separators=(",", ":"))
        return {"ref.json": blob.encode("ascii")}, not random_draw

    d = json.loads(refcache.lookup_or_build("ctl-ref", inputs, build)["ref.json"])
    return d["hv"], d["nat"], d["em"]


def run_pdlang_row(bin_path: Path, pd: Path, name: str, iters: int, expect_fail: bool,
                   scratch: Path, cc: str, emcc: bool, sr: Optional[str] = None,
                   no_golden: bool = False) -> PdlRow:
    """`no_golden` = a long-render row (--probe-hvcc): no golden; pdlang native + wasm
    line-exact vs hvcc native (gcc, NONE) and hvcc emcc only, at `iters` x 1024 samples."""
    t0 = time.time()
    row = PdlRow(name=name, pd=str(pd), expect_fail=expect_fail, num_iterations=iters)
    work = scratch / f"pdl_{name}"
    golden = None if no_golden else read_golden(pd, sr)
    try:
        if golden is None and not no_golden:
            raise RuntimeError(f"{golden_path(pd, sr).name} missing")
        # hvcc's side (compile + notifications, native NONE trace, emcc trace) through the
        # reference store; `off` runs the original sequence (see hvcc_ctl_ref).
        hv, hv_nat, hv_em = hvcc_ctl_ref(pd, work, iters, sr, cc, emcc, "ok-run")
        st, why = judge_notifs(TestCall(method=name, kind="run", pd=pd.name), hv)
        if st != "ok":
            raise RuntimeError(f"hvcc: {st} {why}")
        pdl, arm = pdlang_traces(bin_path, pd, work / "pdlang", iters, sr)
    except Exception as e:  # noqa: BLE001 -- a failure is a reported row
        row.status, row.detail = "ERROR", str(e).replace("\n", " | ")[:300]
        row.wall_s = time.time() - t0
        return row
    row.traces = {"golden": golden, "hvcc_none": hv_nat, "pdlang_nat": pdl["nat"], "pdlang_wasm": pdl["wasm"]}
    if hv_em is not None:
        row.traces["hvcc_emcc"] = hv_em
    if no_golden:
        pairs = {"natH": (pdl["nat"], hv_nat), "wasmH": (pdl["wasm"], hv_nat)}
        if hv_em is not None:
            pairs["wasmE"] = (pdl["wasm"], hv_em)
    else:
        pairs = {"hvN=G": (hv_nat, golden), "natG": (pdl["nat"], golden), "natH": (pdl["nat"], hv_nat),
                 "wasmG": (pdl["wasm"], golden), "wasmH": (pdl["wasm"], hv_nat)}
        if hv_em is not None:
            pairs["hvE=G"] = (hv_em, golden)
            pairs["wasmE"] = (pdl["wasm"], hv_em)
    first = ""
    for col in PDL_COLS:
        if col == "arm":
            row.cols[col] = arm
            continue
        if col not in pairs:
            row.cols[col] = "-"
            continue
        eq, why = compare_lines(*pairs[col])
        row.cols[col] = "MATCH" if eq else "DIFF"
        if not eq and not first:
            first = f"[{col}] {why}"
    row.detail = first
    if no_golden:
        counts = (f"lines hvN={len(hv_nat)} hvE={len(hv_em) if hv_em is not None else '-'} "
                  f"nat={len(pdl['nat'])} wasm={len(pdl['wasm'])}")
        row.detail = f"{counts} {first}".strip()
        if not hv_nat:
            row.cols["natH"] = "EMPTY"  # an empty hvcc trace proves nothing
    row.status = pdlang_row_status(row.cols, expect_fail, no_golden)
    row.wall_s = time.time() - t0
    return row


def pdlang_row_status(cols: Dict[str, str], expect_fail: bool, no_golden: bool = False) -> str:
    """A normal row PASSES iff every comparison column is MATCH (a column not run,
    `-`, is only allowed for the two emcc columns under --no-emcc) and the ARM link
    is OK. An expect-fail row (deliberately wrong golden) is `EXPECTED-FAIL ok` iff
    pdlang's native AND wasm traces both DIFF from that golden."""
    if no_golden:
        # A long-render row (--probe-hvcc): pdlang native + wasm vs hvcc native, and wasm
        # vs hvcc emcc (allowed absent only under --no-emcc); ARM links.
        ok = (cols.get("natH") == "MATCH" and cols.get("wasmH") == "MATCH"
              and cols.get("wasmE", "-") in ("MATCH", "-") and cols.get("arm") == "OK")
        return "PASS" if ok else "FAIL"
    if expect_fail:
        vs_golden = [cols.get(c) for c in ("natG", "wasmG")]
        return "EXPECTED-FAIL ok" if all(v == "DIFF" for v in vs_golden) else "UNEXPECTED PASS"
    must = [c for c in PDL_COLS if c not in ("arm", "hvE=G", "wasmE")]
    ok = (all(cols.get(c) == "MATCH" for c in must)
          and all(cols.get(c, "-") in ("MATCH", "-") for c in ("hvE=G", "wasmE"))
          and cols.get("arm") == "OK")
    return "PASS" if ok else "FAIL"


# hvcc's test files that share tests/test_control.py's base (`TestPdControlBase._test_control_patch`: print trace vs
# `.golden.txt`) are no default rows here: tests/test_control.py's vectors are the compliance suite's
# tests/cases/ctlvec.mk rows, tests/test_signal_cyclone.py's its tests/cases/hvcyclone.mk rows, and hvcc's
# `tests/test_control_expr.py` (control `expr`) and `tests/test_signal_expr.py` (`expr~`) its
# `tests/patches/ctlexpr/ctlexpr-test-*.pd` and `tests/patches/sigexpr/sigexpr-test-*.pd` patches, whose `-hvcc` rows
# (tests/cases/ctlexpr.mk, tests/cases/sigexpr.mk) are judged against hvcc's own C (tests/README.md, the hvcc
# goldens). pdlang's own hvcc-mode control probes are tests/cases/ctlprobe.mk's, ctlabs.mk's and hvcyclone.mk's rows;
# `--pdlang --only METHOD` still runs one test_control.py vector, and the `--probe*` options a probe, by hand.


def pdlang_main(a) -> int:
    bin_path = Path(a.pdlang).resolve()
    # read at call time: the self-test may point CONTROL_DIR elsewhere
    test_py, pd_dir = TEST_CONTROL_PY, CONTROL_DIR
    calls = {c.method: c for c in parse_test_control(test_py)}
    want = a.only
    jobs: List[Tuple[Path, str, int, bool, Optional[str], bool]] = []
    for m in want:
        c = calls.get(m)
        if c is None or c.kind != "run":
            print(f"control_vectors --pdlang: {m} is not a (non-skipped) run test of {test_py}", file=sys.stderr)
            return 2
        jobs.append((pd_dir / c.pd, m, c.num_iterations, False, None, False))
    for p in a.probe:
        jobs.append((Path(p).resolve(), Path(p).stem, 1, False, None, False))
    for p in a.probe_fail:
        jobs.append((Path(p).resolve(), Path(p).stem, 1, True, None, False))
    for spec in a.probe_sr:
        sr, _, p = spec.partition(":")
        float(sr)  # a malformed SR fails here, before any build
        jobs.append((Path(p).resolve(), f"{Path(p).stem}@sr{sr}", 1, False, sr, False))
    # A golden probe rendered for ITERS x 1024 samples (a `list store` `send` prints at
    # the start of the NEXT block, so its golden needs more than one block).
    for spec, fail in [(x, False) for x in a.probe_it] + [(x, True) for x in a.probe_it_fail]:
        it, _, p = spec.partition(":")
        if int(it) < 1:  # a malformed ITERS fails here, before any build
            raise SystemExit(f"--probe-it {spec}: ITERS must be >= 1")
        jobs.append((Path(p).resolve(), f"{Path(p).stem}@it{int(it)}", int(it), fail, None, False))
    for spec in a.probe_hvcc:
        it, _, p = spec.partition(":")
        if int(it) < 1:  # a malformed ITERS fails here, before any build
            raise SystemExit(f"--probe-hvcc {spec}: ITERS must be >= 1")
        jobs.append((Path(p).resolve(), f"{Path(p).stem}@it{int(it)}", int(it), False, None, True))
    scratch = Path(a.scratch)
    scratch.mkdir(parents=True, exist_ok=True)
    print(f"control_vectors --pdlang {bin_path}: {len(jobs)} row(s) ({len(want)} upstream, "
          f"{len(a.probe) + len(a.probe_it)} probe(s), {len(a.probe_fail) + len(a.probe_it_fail)} expect-fail, "
          f"{len(a.probe_hvcc)} long-render); "
          f"cc={a.cc}; emcc={not a.no_emcc}; "
          f"jobs={a.jobs}", flush=True)
    t0 = time.time()
    with ThreadPoolExecutor(max_workers=max(1, a.jobs)) as ex:
        rows = list(ex.map(lambda j: run_pdlang_row(bin_path, j[0], j[1], j[2], j[3], scratch, a.cc,
                                                    not a.no_emcc, j[4], j[5]), jobs))
    print(render_pdlang_table(rows))
    n_bad = sum(1 for r in rows if r.status not in ("PASS", "EXPECTED-FAIL ok"))
    print(f"# pdlang rows={len(rows)} pass={sum(r.status == 'PASS' for r in rows)} "
          f"expected_fail_ok={sum(r.status == 'EXPECTED-FAIL ok' for r in rows)} bad={n_bad} "
          f"wall={time.time() - t0:.1f}s")
    if a.json:
        with open(a.json, "w") as f:
            for r in rows:
                f.write(json.dumps(asdict(r)) + "\n")
    return 0 if n_bad == 0 else 1


def render_pdlang_table(rows: Sequence[PdlRow]) -> str:
    out = [f"{'row':<34} {'exp':<4} {'it':>4} " + " ".join(f"{c:<6}" for c in PDL_COLS)
           + f" {'result':<17} {'wall_s':>6}  detail"]
    for r in rows:
        exp = "fail" if r.expect_fail else "pass"
        out.append(f"{r.name:<34} {exp:<4} {r.num_iterations:>4} "
                   + " ".join(f"{r.cols.get(c, '-')[:6]:<6}" for c in PDL_COLS)
                   + f" {r.status:<17} {r.wall_s:>6.1f}  {r.detail[:160]}")
    return "\n".join(out)


def unreferenced_patches(calls: Sequence[TestCall]) -> List[str]:
    used = {c.pd for c in calls}
    return sorted(p.name for p in CONTROL_DIR.glob("*.pd") if p.name not in used)


def main(argv: Optional[Sequence[str]] = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--only", action="append", default=[],
                    help="run only this test method or patch name (repeatable)")
    ap.add_argument("--cc", choices=["gcc", "clang"], default="gcc")
    ap.add_argument("--flavours", default=",".join(default_flavours()),
                    help="comma list of SIMD flavours (default: what hvcc tests on this machine)")
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--scratch", default=os.path.join(os.environ.get("SCRATCH_DIR", "/tmp"),
                                                      "pdlang_ctlvec"))
    ap.add_argument("--json", help="write per-test results as JSON lines here")
    ap.add_argument("--inventory-only", action="store_true", help="parse + classify, no hvcc/build")
    ap.add_argument("--strict", action="store_true", help="exit 1 on any non-OK row")
    ap.add_argument("--pdlang", metavar="BIN",
                    help="the pdlang leg -- compare pdlang's print trace with the golden AND hvcc "
                         "HV_SIMD_NONE (native gcc + wasm emcc/wasmtime), line-exact; ARM link. Upstream "
                         "tests of tests/test_control.py: none by default (its vectors are tests/cases/ctlvec.mk's "
                         "rows); --only METHOD runs one. Exit 1 on any mismatch")
    ap.add_argument("--probe", action="append", default=[],
                    help="(--pdlang) an extra .pd row; its expected trace is <stem>.golden.txt beside it")
    ap.add_argument("--probe-fail", action="append", default=[],
                    help="(--pdlang) a NEGATIVE row: its golden is deliberately wrong; the leg must reject it")
    ap.add_argument("--probe-sr", action="append", default=[], metavar="SR:PATH",
                    help="(--pdlang) a probe row at sample rate SR: hvcc's template main and pdlang's "
                         "shim both use SR; its golden is <stem>.srSR.golden.txt beside it")
    ap.add_argument("--probe-hvcc", action="append", default=[], metavar="ITERS:PATH",
                    help="(--pdlang) a LONG-RENDER row with no golden: pdlang native + wasm line-exact "
                         "vs hvcc native (gcc, NONE) and hvcc emcc at ITERS x 1024 samples (capacity / drift proof)")
    ap.add_argument("--probe-it", action="append", default=[], metavar="ITERS:PATH",
                    help="(--pdlang) a probe row with its <stem>.golden.txt, rendered for ITERS x 1024 "
                         "samples (pdlang and hvcc alike)")
    ap.add_argument("--probe-it-fail", action="append", default=[], metavar="ITERS:PATH",
                    help="(--pdlang) a NEGATIVE --probe-it row (its golden is deliberately wrong)")
    ap.add_argument("--no-emcc", action="store_true", help="(--pdlang) skip the emcc hvcc build")
    a = ap.parse_args(argv)
    if a.pdlang:
        return pdlang_main(a)

    flavours = [f for f in a.flavours.split(",") if f]
    for f in flavours:
        if f not in SIMD_FLAGS:
            ap.error(f"unknown flavour {f}")
    calls = parse_test_control()
    if a.only:
        calls = [c for c in calls if c.method in a.only or c.pd in a.only or c.pd[:-3] in a.only]
    scratch = Path(a.scratch)
    scratch.mkdir(parents=True, exist_ok=True)
    print(f"control_vectors: {len(calls)} test call(s) from {TEST_CONTROL_PY} "
          f"({len({c.method for c in calls})} methods); cc={a.cc}; flavours={','.join(flavours)}; "
          f"jobs={a.jobs}; hvcc={HVCC_ROOT}", flush=True)
    t0 = time.time()
    if a.inventory_only:
        results = []
        for c in calls:
            pd = CONTROL_DIR / c.pd
            objs = pd_objects(pd)
            golden = read_golden(pd)
            trace = parse_trace(golden or [])[0]
            cls, reasons = classify(objs, trace)
            results.append(Result(c.method if not c.call_index else f"{c.method}#{c.call_index}", c.pd,
                                  c.kind, c.num_iterations, "inventory", cls=cls, cls_reasons=reasons,
                                  cls_sans_gui=classify(objs, trace, frozenset(GUI_OBJECTS))[0],
                                  objects=objs, golden_lines=len(golden or [])))
    else:
        with ThreadPoolExecutor(max_workers=max(1, a.jobs)) as ex:
            results = list(ex.map(lambda c: run_one(c, scratch, flavours, a.cc), calls))
    print(render_table(results, flavours))
    print()
    print(summarise(results))
    unref = unreferenced_patches(parse_test_control())
    print(f"UNREFERENCED .pd in tests/pd/control (no test call): {len(unref)}: {' '.join(unref)}")
    print()
    print(inventory_report(results))
    print(f"\ncontrol_vectors wall time: {time.time() - t0:.1f} s")
    if a.json:
        with open(a.json, "w") as f:
            for r in results:
                f.write(json.dumps(asdict(r)) + "\n")
    if len(results) != len(calls):
        print("CONTROL_VECTORS RUNNER ERROR: missing rows", file=sys.stderr)
        return 2
    bad = [r for r in results if r.status not in OK_STATUSES]
    if a.strict and bad and not a.inventory_only:
        print(f"--strict: {len(bad)} non-OK row(s)", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
