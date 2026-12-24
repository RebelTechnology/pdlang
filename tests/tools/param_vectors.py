#!/usr/bin/env python3
"""param_vectors.py -- the host-PARAMETER oracle.

hvcc exposes a patch's extern receives / sends (`@hv_param` / `@hv_event` / `@raw` / `@owl`) to its host:
the host sends floats / bangs to a receiver's hash (`hv_sendMessageToReceiver`), every extern send calls
the host's send hook, and `hv_getParameterInfo` + the IR metadata describe them (quotes:
crates/pdlang-codegen/testdata/hvparam/hvcc_quotes.txt). This runner feeds ONE event list to hvcc's own build
and to pdlang, the way midi_vectors.py does for MIDI, and compares the descriptors:

  * an event list `<stem>.events.txt` beside each probe: `send <name|0xHASH> <delay_ms> [<f1> ...]`
    (no float = a bang) and `process <n>`; a NAME is hashed here with hvcc's own get_hash (quote [V5],
    MurmurHash2, reimplemented below -- never pdlang's);
  * hvN / hvE: hvcc's generated C + `tests/tools/param_hv_main.c` (print hook + send hook), gcc HV_SIMD_NONE
    and emcc (-sSTANDALONE_WASM, wasmtime), each vs the hand-written golden `<stem>.golden.txt`;
  * natG / natH / wasmG / wasmE / wasmH: pdlang's ctx object + `tests/tools/pdlang_param_shim.c`; arm: the
    thumbv7em object + the shim link;
  * descN / descW / descD: pdlang's descriptor (`pdlang_param_info` of the native module, of the wasm
    module, and `pdlang dev param-info` from the front end) vs hvcc's (param_hv_main `info`:
    hv_getParameterInfo for the extern receivers + the IR json for raw / type and the out entries),
    line-exact, floats as IEEE-754 bits.

A probe row PASSES iff hvN=G, hvE=G (unless --no-emcc), natG natH wasmG wasmE wasmH descN descW descD are
MATCH and arm is OK. hvcc's own build disagreeing with the golden = ORACLE-BLOCKED (reported, neither a pass nor a failure). A
`--probe-fail` row is `EXPECTED-FAIL ok` iff natG and wasmG both DIFF. A `--desc` row (a patch pdlang
does not compile, e.g. the OWL targets) compares descD with hvcc's info only and records pdlang's emit
verdict (`DESC-MATCH` = pass; the emit's first diagnostic line is printed). Exit 0 iff no row is bad.
A `--probe-audio` row is a probe row PLUS the AUDIO columns, run with the same event
list and every hook silent (`audio` argv mode of both C drivers: raw f32 per block, L then R): aN = snr_cluster(hvcc
native gcc HV_SIMD_NONE, pdlang native), aW = snr_cluster(hvcc emcc, pdlang wasm), each >= harness.SNR_PASS_DB (C1)
or inf; aG = the hand-written spot golden `<stem>.audio.txt` holds on hvcc native (else ORACLE-BLOCKED) AND on pdlang
native. The audio columns are rendered only when such a row runs (other rows have only the columns above).
A row whose patch has an `adc~` is fed ONE shared deterministic f32 input (`adc_input_values`,
written once per run to `<scratch>/adc_input.f32`) as `in <c> <hex bits>` lines before each `process <n>`; both C drivers
decode the same bits into hvcc's non-interleaved input layout. Rows without `adc~` get no `in` line. A
`--probe-audio-fail` row is an audio negative (EXPECTED-FAIL ok iff its spot golden fails on hvcc AND pdlang native).
`--write-golden` (a `--probe` row only): a row whose `<stem>.golden.txt` is missing or holds no non-blank line gets
hvcc's own trace as its golden, so no one transcribes `--traces` by hand. The run reads hvcc's native
and emcc traces; when they are equal (with `--no-emcc`: the native one alone, and the printed line says so) it writes
the golden, prints `wrote <path>: <n> lines` and runs the row against it as usual. When the two differ nothing is
written and the row is an ERROR naming both line counts and the first differing line. An existing non-empty golden
is never overwritten (the flag does nothing for it). Without the flag a missing golden is the error it always was.
The golden is hvcc's raw output: read it before committing, it is only as right as hvcc is (a hand-written golden
is the check on hvcc).
Stdlib only; reuses control_vectors.py / midi_vectors.py / harness.py helpers.
"""
from __future__ import annotations

import argparse
import json
import os
import re
import struct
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
import midi_vectors as mv  # noqa: E402
import refcache  # noqa: E402  (the hvcc reference store; PDLANG_REFCACHE=off = never used)

HV_MAIN = HERE / "param_hv_main.c"
SHIM = HERE / "pdlang_param_shim.c"
COLS = ["hvN=G", "hvE=G", "natG", "natH", "wasmG", "wasmE", "wasmH", "arm", "descN", "descW", "descD"]
# The AUDIO columns of a `--probe-audio` row (rendered only when such a row runs):
#   aN = snr_cluster(hvcc native gcc HV_SIMD_NONE, pdlang native)   aW = snr_cluster(hvcc emcc, pdlang wasm)
#   aG = the hand-written audio spot golden `<stem>.audio.txt` holds for hvcc native AND pdlang native.
AUDIO_COLS = ["aN", "aW", "aG"]
import harness as hz  # noqa: E402  (snr_cluster, SNR_PASS_DB: the C1 oracle)


def blocks_of(events: bytes) -> List[int]:
    """The `process <n>` block sizes of a resolved event list, in order."""
    out = []
    for ln in events.decode().splitlines():
        t = ln.split()
        if len(t) == 2 and t[0] == "process":
            out.append(int(t[1]))
    return out


def decode_audio(raw: bytes, blocks: Sequence[int]) -> Tuple[List[float], List[float]]:
    """The audio mode's stdout (per block: n f32 of L, then n of R) -> the whole L and R channels."""
    want = 8 * sum(blocks)
    if len(raw) != want:
        raise RuntimeError(f"audio: {len(raw)} bytes, expected {want}")
    left: List[float] = []
    right: List[float] = []
    pos = 0
    for n in blocks:
        left += list(struct.unpack(f"<{n}f", raw[pos:pos + 4 * n]))
        pos += 4 * n
        right += list(struct.unpack(f"<{n}f", raw[pos:pos + 4 * n]))
        pos += 4 * n
    return left, right


def audio_run(cmd: List[str], work: Path, events: bytes, blocks: Sequence[int], what: str):
    r = mv.run(cmd, work, stdin=events)
    if r.returncode != 0:
        raise RuntimeError(f"{what}: rc {r.returncode}: {r.stderr.decode(errors='replace')[-300:]}")
    return decode_audio(r.stdout, blocks)


def f32(x: float) -> int:
    return struct.unpack("<I", struct.pack("<f", x))[0]


def spot_check(spec: Path, aud: Tuple[List[float], List[float]]) -> Tuple[bool, str]:
    """`<stem>.audio.txt`: `val <L|R> <sample> <value>` (f32-exact), `eq|ne <L|R> <i> <L|R> <j>` (bits)."""
    ch = {"L": aud[0], "R": aud[1]}
    for ln in spec.read_text().splitlines():
        t = ln.split()
        if not t or t[0].startswith("#"):
            continue
        if t[0] == "val":
            got = ch[t[1]][int(t[2])]
            if f32(got) != f32(float(t[3])):
                return False, f"{ln.strip()}: got {got!r}"
        elif t[0] in ("eq", "ne"):
            a = ch[t[1]][int(t[2])]
            b = ch[t[3]][int(t[4])]
            same = f32(a) == f32(b)
            if same != (t[0] == "eq"):
                return False, f"{ln.strip()}: {a!r} vs {b!r}"
        else:
            raise RuntimeError(f"{spec.name}: bad line {ln!r}")
    return True, ""


def snr_col(ref: Tuple[List[float], List[float]], cand: Tuple[List[float], List[float]]) -> Tuple[str, float]:
    s = hz.snr_cluster([ref[0] + ref[1]], cand[0] + cand[1])
    return ("inf" if s == float("inf") else f"{s:.1f}"), s


def hv_hash(x: str) -> int:
    """hvcc's HeavyLangObject.get_hash for a string (quote [V5], line for line)."""
    data = x.encode("utf-8")
    m = 0x5bd1e995
    r = 24
    h = len(data)
    i = 0
    while i <= len(data) - 4:
        k = struct.unpack("@I", data[i:i + 4])[0]
        k = (k * m) & 0xFFFFFFFF
        k ^= k >> r
        k = (k * m) & 0xFFFFFFFF
        h = (h * m) & 0xFFFFFFFF
        h ^= k
        i += 4
    n = len(data) - i
    if n >= 3:
        h ^= (data[i + 2] << 16) & 0xFFFFFFFF
    if n >= 2:
        h ^= (data[i + 1] << 8) & 0xFFFFFFFF
    if n >= 1:
        h ^= data[i]
        h = (h * m) & 0xFFFFFFFF
    h ^= h >> 13
    h = (h * m) & 0xFFFFFFFF
    h ^= h >> 15
    return h


def resolve_events(path: Path) -> bytes:
    """The event list with every receiver NAME replaced by hvcc's hash (hex)."""
    out = []
    for ln in path.read_text().splitlines():
        t = ln.split()
        if len(t) >= 3 and t[0] == "send" and not t[1].lower().startswith("0x"):
            t[1] = f"{hv_hash(t[1]):08x}"
            ln = " ".join(t)
        elif len(t) >= 3 and t[0] == "send":
            t[1] = t[1][2:]
            ln = " ".join(t)
        out.append(ln)
    return ("\n".join(out) + "\n").encode()


# --------------------------------------------------------------------------- audio input (adc~)
# ONE deterministic f32 input, 2 channels x ADC_N samples, generated ONCE per run (exact dyadic values, no libm) into
# `<scratch>/adc_input.f32` (raw little-endian f32: ADC_N samples of channel 0 (L), then ADC_N of channel 1 (R)). A row
# whose patch has an `adc~` gets, before every `process <n>`, `in <c> <hex8> ...` lines carrying the next n samples
# of each channel as the FILE'S BYTES (IEEE-754 bits in hex, 64 per line): param_hv_main.c (hvcc native gcc + emcc)
# and pdlang_param_shim.c (pdlang native + wasm) decode the same bits. A channel beyond the file's two is zero in both
# drivers. A row without `adc~` gets no `in` line: its event list, and so every earlier row, is unchanged.
ADC_N = 4096


def adc_input_values() -> Tuple[List[float], List[float]]:
    """L: a ramp -1 .. 127/128 crossing 0 at 128, a dc 0.25 (256..511), +1.0 at 512, -0.0 at 513, -1.0 at 514, then
    ((37 i) mod 256 - 128) / 256. R: a falling ramp 0.5 .. -127/256 crossing 0 at 128, a dc -0.125 (256..511) with
    +1.0 at 300, then ((53 i + 17) mod 256 - 128) / 128. Every value is exact in binary32."""
    left: List[float] = []
    right: List[float] = []
    for i in range(ADC_N):
        if i < 256:
            lv = (i - 128) / 128.0
        elif i < 512:
            lv = 0.25
        elif i == 512:
            lv = 1.0
        elif i == 513:
            lv = -0.0
        elif i == 514:
            lv = -1.0
        else:
            lv = ((i * 37) % 256 - 128) / 256.0
        if i < 256:
            rv = (128 - i) / 256.0
        elif i < 512:
            rv = 1.0 if i == 300 else -0.125
        else:
            rv = ((i * 53 + 17) % 256 - 128) / 128.0
        left.append(lv)
        right.append(rv)
    return left, right


def write_adc_input(scratch: Path) -> Path:
    path = scratch / "adc_input.f32"
    left, right = adc_input_values()
    path.write_bytes(struct.pack(f"<{ADC_N}f", *left) + struct.pack(f"<{ADC_N}f", *right))
    return path


def has_adc(pd: Path) -> bool:
    """A patch with an `adc~` object box (any canvas)."""
    for ln in pd.read_text(errors="replace").split(";"):
        t = ln.split()
        if len(t) >= 5 and t[0] == "#X" and t[1] == "obj" and t[4].rstrip(",") == "adc~":
            return True
    return False


def add_input(ev: bytes, data: bytes) -> bytes:
    """Insert the `in` lines (the shared input file's next n samples per channel) before every `process <n>`."""
    chans = [data[:4 * ADC_N], data[4 * ADC_N:8 * ADC_N]]
    pos = 0
    out: List[str] = []
    for ln in ev.decode().splitlines():
        t = ln.split()
        if len(t) == 2 and t[0] == "process":
            n = int(t[1])
            for c, raw in enumerate(chans):
                words = [raw[4 * k:4 * k + 4] for k in range(pos, min(pos + n, ADC_N))]
                hx = [f"{struct.unpack('<I', w)[0]:08x}" for w in words]
                for j in range(0, len(hx), 64):
                    out.append(f"in {c} " + " ".join(hx[j:j + 64]))
            pos += n
        out.append(ln)
    return ("\n".join(out) + "\n").encode()


@dataclass
class Row:
    name: str
    pd: str
    kind: str = "probe"          # probe | fail | desc | audio (a probe + the audio columns)
    cols: Dict[str, str] = field(default_factory=dict)
    status: str = "?"
    detail: str = ""
    wall_s: float = 0.0
    traces: Dict[str, List[str]] = field(default_factory=dict)
    audio_db: Dict[str, float] = field(default_factory=dict)


# --------------------------------------------------------------------------- hvcc
def c_lit(v) -> str:
    """ir2c's `{{v}}f`: the attribute's Python str (repr of the float) + `f` ([G4])."""
    return f"{float(v)!r}f".replace("inf", "INFINITY") if v is not None else "0.0f"


def write_meta(out: Path, c_dir: Path) -> int:
    """param_meta.h from the IR json: raw / type strings of the extern receivers in getParameterInfo's
    order (send_receive|extern, sorted by key, [G1] [G4]) and the out parameters / events in key order
    ([C2]: dict(list) of the sends -- the LAST of one name wins -- sorted)."""
    ir = json.loads(next((out / "ir").glob("*.heavy.ir.json")).read_text())
    ctl = ir.get("control", {})
    rec = sorted((k, v) for k, v in ctl.get("receivers", {}).items() if v.get("extern"))
    sends = [s for s in ctl.get("sendMessage", []) if s.get("extern")]
    outs = []
    for kind, ty in (("param", 1), ("event", 3)):
        d = dict((s["name"], s) for s in sends if s["extern"] == kind)
        for k in sorted(d):
            outs.append((ty, d[k]))
    q = lambda s: json.dumps(s if s is not None else "")
    lines = ["/* generated by param_vectors.py from the IR json -- do not edit */",
             f"#define PM_N_IN {len(rec)}",
             "static const char *PM_IN_RAW[] = {" + ", ".join(q(v.get("attributes", {}).get("raw")) for _, v in rec)
             + ("" if rec else "\"\"") + "};",
             "static const char *PM_IN_VTYPE[] = {" + ", ".join(q(v.get("attributes", {}).get("type")) for _, v in rec)
             + ("" if rec else "\"\"") + "};",
             f"#define PM_N_OUT {len(outs)}",
             "static const struct { const char *name; unsigned hash; int type; float mn, mx, d; const char *raw; "
             "const char *vt; } PM_OUT[] = {"]
    for ty, s in outs:
        a = s.get("attributes", {}) or {}
        ev = ty == 3
        lines.append("  {" + ", ".join([q(s["display"]), s["hash"], str(ty),
                                         "0.0f" if ev else c_lit(a.get("min")),
                                         "0.0f" if ev else c_lit(a.get("max")),
                                         "0.0f" if ev else c_lit(a.get("default")),
                                         q(a.get("raw")), q(a.get("type"))]) + "},")
    if not outs:
        lines.append("  {\"\", 0, 0, 0.0f, 0.0f, 0.0f, \"\", \"\"},")
    lines.append("};")
    (c_dir / "param_meta.h").write_text("\n".join(lines) + "\n")
    return len(rec) + len(outs)


def hvcc_build(pd: Path, work: Path, cc: str) -> Tuple[Path, Path]:
    pin = pd.parent / f"{pd.stem}.hvseed.txt"
    hv = run_hvcc_pinned(pd, work / "build", int(pin.read_text().split()[0])) if pin.exists() \
        else cv.run_hvcc(pd, work / "build")
    st, why = cv.judge_notifs(cv.TestCall(method=pd.stem, kind="run", pd=pd.name), hv)
    if st != "ok":
        raise RuntimeError(f"hvcc: {st} {why}")
    c_dir = work / "build" / "c"
    write_meta(work / "build", c_dir)
    return c_dir, mv.hvcc_native(c_dir, work, HV_MAIN, cc=cc)


# --------------------------------------------------------------------------- build-time seeds
def run_hvcc_pinned(pd_path: Path, out_dir: Path, seed: int) -> dict:
    """control_vectors.run_hvcc with Python's `random` pinned (`random.seed(seed)` right before hvcc's
    generation, the harness.py --hvcc-seed shape), for a probe whose GOLDEN depends on its `random` seeds (a
    `<stem>.hvseed.txt` beside it): every build bakes the same cRandom_init seeds.
    Every other row runs hvcc unpinned."""
    import shutil
    if out_dir.exists():
        shutil.rmtree(out_dir)
    out_dir.mkdir(parents=True)
    script = f"import random; random.seed({int(seed)})\n" + cv.HVCC_SCRIPT
    r = subprocess.run([str(cv.HVCC_PY), "-c", script, str(pd_path), str(out_dir)],
                       capture_output=True, text=True, timeout=300)
    for ln in r.stdout.splitlines():
        if ln.startswith("HVCC_JSON "):
            return json.loads(ln[len("HVCC_JSON "):])
    raise RuntimeError(f"hvcc driver crashed (rc {r.returncode}):\n{r.stdout[-2000:]}\n{r.stderr[-2000:]}")


def pd_records(text: str) -> List[List[str]]:
    out, start = [], 0
    for i, c in enumerate(text):
        if c == ";" and not (i > 0 and text[i - 1] == "\\"):
            r = text[start:i].split()
            if r:
                out.append(r)
            start = i + 1
    return out


def seed_boxes(pd: Path) -> List[Tuple[str, float]]:
    """Every box of the patch FILE (every canvas, record order) that bakes one cRandom_init into hvcc's
    C: a `random [N]` (its range, default 2) or a `noise~` (whose own
    libs/pd/noise~.pd `random 8.38861e+06` does)."""
    return [(k, v) for k, v, _ in seed_boxes_deep(pd)]


def seed_boxes_deep(pd: Path, _stack: Tuple[Path, ...] = ()) -> List[Tuple[str, float, bool]]:
    """`seed_boxes` plus every box inside a USER abstraction (`<name>.pd` next to the patch, as
    hvcc's find_path_for_abstraction finds it first, hvcc_quotes.txt [O7]), recursively, each flagged `True` when
    it came from an abstraction file. hvcc_seeds only maps an abstraction box when its (kind, range) class has ONE
    box in the whole tree: the multiplier check cannot tell two boxes of one class apart, so their order is never
    guessed."""
    out: List[Tuple[str, float, bool]] = []
    deep = bool(_stack)
    for r in pd_records(pd.read_text()):
        if r[:2] == ["#X", "obj"] and len(r) > 4 and r[4] == "random":
            out.append(("random", float(r[5]) if len(r) > 5 else 2.0, deep))
        elif r[:2] == ["#X", "obj"] and len(r) > 4 and r[4] == "noise~":
            out.append(("noise", 8.38861e+06, deep))
        elif r[:2] == ["#X", "obj"] and len(r) > 4:
            ab = pd.parent / f"{r[4]}.pd"
            if ab.is_file() and ab.resolve() not in _stack and ab.resolve() != pd.resolve():
                out += [(k, v, True) for k, v, _ in seed_boxes_deep(ab, _stack + (pd.resolve(),))]
    return out


Chain = Tuple[Tuple[str, Tuple[str, ...]], ...]


def _subst_args(args: Sequence[str], parent: Sequence[str]) -> Tuple[str, ...]:
    """An abstraction instance's creation arguments with the PARENT instance's `$N` substituted (pd file form `\\$N`;
    `$0` and an out-of-range `$N` stay literal -- they never distinguish two instances here)."""
    def one(a: str) -> str:
        return re.sub(r"\\?\$(\d+)", lambda m: parent[int(m.group(1)) - 1]
                      if 0 < int(m.group(1)) <= len(parent) else m.group(0), a)
    return tuple(one(a) for a in args)


def seed_boxes_inst(pd: Path, _stack: Tuple[Path, ...] = (), _chain: Chain = (),
                    _args: Tuple[str, ...] = ()) -> List[Tuple[str, float, Chain]]:
    """`seed_boxes_deep` (same boxes, same order) with each box's INSTANCE
    CHAIN -- the (abstraction name, creation arguments with the parents' `$N` substituted) of every user-abstraction
    instance from the root file down to the box. () = a box of the root file."""
    out: List[Tuple[str, float, Chain]] = []
    for r in pd_records(pd.read_text()):
        if r[:2] == ["#X", "obj"] and len(r) > 4 and r[4] == "random":
            out.append(("random", float(r[5]) if len(r) > 5 else 2.0, _chain))
        elif r[:2] == ["#X", "obj"] and len(r) > 4 and r[4] == "noise~":
            out.append(("noise", 8.38861e+06, _chain))
        elif r[:2] == ["#X", "obj"] and len(r) > 4:
            ab = pd.parent / f"{r[4]}.pd"
            if ab.is_file() and ab.resolve() not in _stack and ab.resolve() != pd.resolve():
                a = _subst_args(r[5:], _args)
                out += seed_boxes_inst(ab, _stack + (pd.resolve(),), _chain + ((r[4], a),), a)
    return out


def _f32_nums(tokens: Sequence[str]) -> set:
    out = set()
    for t in tokens:
        try:
            out.add(f32(float(t)))
        except (ValueError, OverflowError):
            pass
    return out


def structural_seed_order(deep: Sequence[Tuple[str, float, Chain]], cpp: str) -> Optional[str]:
    """CHECK the constructor-order mapping (the k-th cRandom_init = the k-th
    box of the deep file order, hvcc's HeavyGraph.get_ir_init_list) for boxes of an abstraction instantiated more than once, STRUCTURALLY:
    hvcc's constructor initialises each instance's objects as one contiguous block, so the init lines between the
    previous cRandom_init (exclusive) and box k's cRandom_init (inclusive) must hold the f32 constants that tell box
    k's instance from every other same-(kind, range) box's instance (its numeric creation arguments at the first chain
    level where the two differ) and none of theirs. None = verified; else the reason (the caller keeps it an ERROR:
    a seed that cannot be tied to its instance is never guessed)."""
    lines = cpp.splitlines()
    starts = [i for i, ln in enumerate(lines) if re.search(r"cRandom_init\(&cRandom_\w+, -?\d+\);", ln)]
    if len(starts) != len(deep):
        return f"{len(starts)} cRandom_init in hvcc's C, {len(deep)} random / noise~ boxes in the file tree"
    lit = re.compile(r"(-?(?:\d+\.?\d*|\.\d+)(?:e[-+]?\d+)?)f\b")
    for k, (kind, rng, chain) in enumerate(deep):
        rivals = [c for j, (kk, rr, c) in enumerate(deep) if j != k and (kk, rr) == (kind, rng)]
        if not rivals or not chain:
            if rivals and not chain:
                return f"box {k + 1} ({kind} {rng}) of the root file shares its class with an abstraction box"
            continue
        own, foreign = set(), set()
        for c in rivals:
            lv = next((i for i in range(min(len(chain), len(c))) if chain[i] != c[i]), None)
            if lv is None:
                return f"box {k + 1} ({kind} {rng}): two boxes with the same instance chain {chain}"
            mine, theirs = _f32_nums(chain[lv][1]), _f32_nums(c[lv][1])
            if chain[lv][0] != c[lv][0] or not (mine - theirs):
                return (f"box {k + 1} ({kind} {rng}): instance {chain[lv][0]} {' '.join(chain[lv][1])} has no numeric "
                        f"creation argument that tells it from {c[lv][0]} {' '.join(c[lv][1])}")
            own |= mine - theirs
            foreign |= theirs - mine
        block = lines[(starts[k - 1] + 1 if k else 0):starts[k] + 1]
        seen = {f32(float(m)) for ln in block if re.search(r"\b\w+_init\w*\(&", ln)
                for m in lit.findall(ln.split(",", 1)[-1])}
        if not own <= seen or seen & foreign:
            return (f"box {k + 1} ({kind} {rng}, instance {' / '.join(n + ' ' + ' '.join(a) for n, a in chain)}): its "
                    f"constructor block does not hold exactly its own distinguishing constants (missing "
                    f"{len(own - seen)}, foreign {len(seen & foreign)})")
    return None


def hvcc_seeds(pd: Path, c_dir: Path) -> List[str]:
    """The pdlang seed options for a patch with `random` / `noise~`: hvcc's cRandom_init seeds in
    the constructor's order (= file order, hvcc's HeavyGraph.get_ir_init_list), split by the box each belongs to;
    each position is CHECKED against hvcc's own C (the multiplier in that cRandom's sendMessage = the box's range,
    f32) so a mapping that disagrees with hvcc is an error, never a silent mis-seed. [] for a patch without either.
    An abstraction box whose (kind, range) class is shared (e.g. two instances of one abstraction,
    each with a `noise~`) is mapped when `structural_seed_order` ties every cRandom_init to its instance; otherwise
    only the root file's boxes are mapped, with the count check."""
    deep = seed_boxes_deep(pd)
    boxes = [(k, v) for k, v, _ in deep]
    cpp = None
    if any(inside and sum(1 for b in boxes if b == (k, v)) > 1 for k, v, inside in deep):
        # an abstraction box shares its (kind, range) class: map it only if the structure proves the order
        cpp = (c_dir / "Heavy_heavy.cpp").read_text()
        why = structural_seed_order(seed_boxes_inst(pd), cpp)
        if why is not None:
            # not mapped -> the root file's boxes only (the count check below
            # reports a mismatch if hvcc has more). No box left maps to [], and the caller then passes no seed; hvcc
            # mode compiles the patch with its default seeds (docs/CLI.md `--noise-seed`), so the row is judged by
            # parity, never an error row.
            boxes = [(k, v) for k, v, inside in deep if not inside]
    if not boxes:
        return []
    cpp = cpp if cpp is not None else (c_dir / "Heavy_heavy.cpp").read_text()
    inits = re.findall(r"cRandom_init\(&cRandom_(\w+), (-?\d+)\);", cpp)
    if len(inits) != len(boxes):
        raise RuntimeError(f"seed mapping: {len(inits)} cRandom_init in hvcc's C, {len(boxes)} random / noise~ boxes "
                           f"in the file (a random inside an abstraction file is not mapped)")
    noise, rnd = [], []
    for (kind, rng), (oid, seed) in zip(boxes, inits):
        m = re.search(r"cRandom_" + oid + r"_sendMessage\(HeavyContextInterface \*_c, int letIn, "
                      r"const HvMessage \*m\) \{\s*cBinop_k_onMessage\(_c, NULL, HV_BINOP_MULTIPLY, ([-0-9.e+]+)f", cpp)
        if not m or f32(float(m.group(1))) != f32(rng):
            raise RuntimeError(f"seed mapping: cRandom_{oid} multiplies by {m.group(1) if m else '?'}, the box in file "
                               f"order is a {kind} with range {rng}")
        (noise if kind == "noise" else rnd).append(seed)
    out = []
    if noise:
        out += ["--noise-seed", ",".join(noise)]
    if rnd:
        out += ["--random-seed", ",".join(rnd)]
    return out


def hvcc_emcc(c_dir: Path, work: Path, events: bytes) -> Tuple[List[str], List[str], Path]:
    obj = work / "obj_emcc"
    obj.mkdir(parents=True, exist_ok=True)
    objs = []
    for k, src in enumerate(sorted(p for p in c_dir.iterdir() if p.suffix in (".c", ".cpp")) + [HV_MAIN]):
        comp, std = (cv.EMXX, cv.CXX_FLAGS) if src.suffix == ".cpp" else (cv.EMCC, cv.C_FLAGS)
        o = obj / f"{k}_{src.stem}.o"
        mv.lines(mv.run([comp, "-c", "-o", str(o), str(src), "-I", str(c_dir)] + std
                        + ["-Wno-unused-function", "-DHV_SIMD_NONE"], work), f"emcc {src.name}")
        objs.append(str(o))
    wasm = work / "heavy_emcc.wasm"
    mv.lines(mv.run([cv.EMXX, "-sSTANDALONE_WASM", "-o", str(wasm)] + objs, work), "emcc link")
    run = mv.lines(mv.run([cv.WASMTIME, "run", str(wasm)], work, stdin=events), "wasmtime run (hvcc)")
    info = mv.lines(mv.run([cv.WASMTIME, "run", str(wasm), "info"], work), "wasmtime run (hvcc info)")
    return run, info, wasm


# --------------------------------------------------------------------------- the hvcc reference store
# Everything a param / audio / fm-parity row READS from an hvcc build, as one cached unit (docs/TOOLCHAIN.md "The hvcc
# reference store"). hvcc's C text is never stored: it is
# not reproducible (random object ids per build); only the values the caller reads are, as the bytes they were read as.
@dataclass
class ParamRef:
    """What one param row reads from hvcc: native / emcc `run` and `info` lines, the pdlang seed options derived
    from hvcc's C, and (audio rows) the decoded native / emcc audio. None = not asked for."""
    hvN: List[str]
    info: List[str]
    hvE: Optional[List[str]] = None
    infoE: Optional[List[str]] = None
    seeds: List[str] = field(default_factory=list)
    audio_n: Optional[Tuple[List[float], List[float]]] = None
    audio_e: Optional[Tuple[List[float], List[float]]] = None


def audio_raw(cmd: List[str], work: Path, events: bytes, blocks: Sequence[int], what: str) -> bytes:
    """`audio_run`'s run and checks, returning the audio mode's stdout BYTES (validated by `decode_audio`, so a
    malformed stream is an error here and is never stored)."""
    r = mv.run(cmd, work, stdin=events)
    if r.returncode != 0:
        raise RuntimeError(f"{what}: rc {r.returncode}: {r.stderr.decode(errors='replace')[-300:]}")
    decode_audio(r.stdout, blocks)
    return r.stdout


def pin_of(pd: Path) -> Optional[int]:
    """The Python `random` seed pinned for the hvcc build of this probe (`<stem>.hvseed.txt`), else None."""
    pin = pd.parent / f"{pd.stem}.hvseed.txt"
    return int(pin.read_text().split()[0]) if pin.exists() else None


def _param_fresh(pd: Path, work: Path, cc: str, emcc: bool, ev: bytes, audio: bool, want_seeds: bool):
    """The hvcc side of one param row, in this order: hvcc_build, run, info, emcc, seeds, audio.
    -> (JSON-able values, native audio bytes, emcc audio bytes, hvcc's C dir)."""
    c_dir, exe = hvcc_build(pd, work, cc)
    hvN = mv.lines(mv.run([str(exe)], work, stdin=ev), "hvcc NONE run")
    info = mv.lines(mv.run([str(exe), "info"], work), "hvcc info")
    hvE = infoE = hv_wasm = None
    if emcc:
        hvE, infoE, hv_wasm = hvcc_emcc(c_dir, work, ev)
    seeds = hvcc_seeds(pd, c_dir) if want_seeds else []
    raw_n = raw_e = None
    if audio:
        blocks = blocks_of(ev)
        raw_n = audio_raw([str(exe), "audio"], work, ev, blocks, "hvcc NONE audio")
        if emcc:
            raw_e = audio_raw([cv.WASMTIME, "run", str(hv_wasm), "audio"], work, ev, blocks, "hvcc emcc audio")
    vals = {"hvN": hvN, "info": info, "hvE": hvE, "infoE": infoE, "seeds": seeds}
    return vals, raw_n, raw_e, c_dir


def param_code_inputs() -> Dict[str, object]:
    """Key part: the source of every function, driver file and constant on the hvcc side of the param route."""
    fns = [cv.run_hvcc, cv.judge_notifs, cv.TestCall, cv._lines, cv._no_core, mv.run, mv.lines, mv.hvcc_native,
           run_hvcc_pinned, hvcc_build, write_meta, c_lit, hvcc_emcc, hvcc_seeds, seed_boxes_deep, structural_seed_order,
           pd_records, _f32_nums, f32, blocks_of, decode_audio, audio_raw, pin_of, _param_fresh, hvcc_param_ref]
    consts = [cv.HVCC_SCRIPT, cv.SIMD_FLAGS, cv.COMMON_FLAGS, cv.C_FLAGS, cv.CXX_FLAGS, str(cv.EMCC), str(cv.EMXX),
              str(cv.WASMTIME), str(cv.HVCC_PY)]
    return refcache.code_key(fns, [HV_MAIN], consts)


def hvcc_param_ref(pd: Path, work: Path, cc: str, emcc: bool, ev: bytes, audio: bool, want_seeds: bool) -> ParamRef:
    """`_param_fresh` through the reference store. `ev` = the resolved event bytes (the `in` lines of an `adc~` row
    included). `audio`: also the native / emcc audio; `want_seeds`: also hvcc's seed options (a pdlang run). A hit
    and a miss decode the same stored bytes; `off` runs `_param_fresh` and decodes the same way. A build whose C
    has a `cRandom_init` and no pinned seed is a random draw: returned, never stored."""
    def build():
        vals, raw_n, raw_e, c_dir = _param_fresh(pd, work, cc, emcc, ev, audio, want_seeds)
        arts = {"ref.json": json.dumps(vals, sort_keys=True, ensure_ascii=True).encode("ascii")}
        if raw_n is not None:
            arts["audio_n.f32"] = raw_n
        if raw_e is not None:
            arts["audio_e.f32"] = raw_e
        return arts, not (pin_of(pd) is None and refcache.c_has_random(c_dir))

    def inputs():
        return {"route": "param-ref", "pd": refcache.pd_inputs(pd), "events": refcache.sha_bytes(ev),
                "pin": pin_of(pd), "cc": cc, "emcc": emcc, "audio": audio, "seeds": want_seeds,
                "code": param_code_inputs()}

    arts = refcache.lookup_or_build("param-ref", inputs, build)
    d = json.loads(arts["ref.json"])
    blocks = blocks_of(ev)
    return ParamRef(hvN=d["hvN"], info=d["info"], hvE=d["hvE"], infoE=d["infoE"], seeds=d["seeds"],
                    audio_n=decode_audio(arts["audio_n.f32"], blocks) if "audio_n.f32" in arts else None,
                    audio_e=decode_audio(arts["audio_e.f32"], blocks) if "audio_e.f32" in arts else None)


def _desc_fresh(pd: Path, work: Path, cc: str):
    """The hvcc side of a `desc` row: hvcc (never pinned) -> write_meta -> native build -> `info`."""
    hv = cv.run_hvcc(pd, work / "build")
    st, why = cv.judge_notifs(cv.TestCall(method=pd.stem, kind="run", pd=pd.name), hv)
    if st != "ok":
        raise RuntimeError(f"hvcc: {st} {why}")
    c_dir = work / "build" / "c"
    write_meta(work / "build", c_dir)
    exe = mv.hvcc_native(c_dir, work, HV_MAIN, cc=cc)
    return mv.lines(mv.run([str(exe), "info"], work), "hvcc info"), c_dir


def hvcc_desc_ref(pd: Path, work: Path, cc: str) -> List[str]:
    """hvcc's `info` lines for a descriptor-only row, through the reference store (same rules as `hvcc_param_ref`)."""
    def build():
        info, c_dir = _desc_fresh(pd, work, cc)
        return {"ref.json": json.dumps({"info": info}, ensure_ascii=True).encode("ascii")}, \
            not refcache.c_has_random(c_dir)

    def inputs():
        fns = [cv.run_hvcc, cv.judge_notifs, cv.TestCall, cv._lines, cv._no_core, mv.run, mv.lines, mv.hvcc_native,
               write_meta, c_lit, _desc_fresh, hvcc_desc_ref]
        consts = [cv.HVCC_SCRIPT, cv.SIMD_FLAGS, cv.COMMON_FLAGS, cv.C_FLAGS, cv.CXX_FLAGS, str(cv.HVCC_PY)]
        return {"route": "param-desc", "pd": refcache.pd_inputs(pd), "cc": cc,
                "code": refcache.code_key(fns, [HV_MAIN], consts)}

    return json.loads(refcache.lookup_or_build("param-desc", inputs, build)["ref.json"])["info"]


# --------------------------------------------------------------------------- the OWL wrapper's parameter list
# tests/tools/owl/pdlang_owl_shim.c drives a pdlang module as OwlProgram's wrapper does: it re-sends the wrapper's
# parameters (owl_params.h, made by owl_params_h from a Heavy IR json) before every 32-frame block.
OWL_SHIM = HERE / "owl" / "pdlang_owl_shim.c"
# The wrapper's buttons (Tools/build_send_receive_constants.py OWL_BUTTONS).
OWL_BUTTONS = ("Push", "B1", "B2", "B3", "B4", "B5", "B6", "B7", "B8")


def owl_params_h(ir: dict) -> str:
    """owl_params.h: the wrapper's parameters and buttons as OwlProgram's Tools/build_send_receive_constants.py lists
    a Heavy IR's receivers (an `owl` attribute, else a `Channel-<X>` name; `__` names skipped), each with its hash,
    range, normalised default ((default - min) / (max - min), 0 without one) and whether it is a button."""
    rows = []
    for name, v in sorted(ir.get("control", {}).get("receivers", {}).items()):
        if name.startswith("__"):
            continue
        a = v.get("attributes") or {}
        if a.get("owl") is not None:
            key, mn, mx, d = a["owl"], a.get("min"), a.get("max"), a.get("default")
        elif name.startswith("Channel-"):
            key, mn, mx, d = name.split("Channel-", 1)[1], 0.0, 1.0, None
        else:
            continue
        mn = 0.0 if mn is None else float(mn)
        mx = 1.0 if mx is None else float(mx)
        nd = 0.0 if d is None or mx == mn else (float(d) - mn) / (mx - mn)
        rows.append(f"  {{0x{hv_hash(name):08X}u, {c_lit(mn)}, {c_lit(mx)}, {c_lit(nd)}, {int(key in OWL_BUTTONS)}}},"
                    f" /* {key} {name} */")
    lines = ["/* generated by param_vectors.py from the fork's IR json -- do not edit */",
             f"#define OP_N {len(rows)}",
             "static const struct { unsigned hash; float mn, mx, def; int button; } OP[] = {"]
    lines += rows or ["  {0u, 0.0f, 1.0f, 0.0f, 0},"]
    lines.append("};")
    return "\n".join(lines) + "\n"


# --------------------------------------------------------------------------- pdlang
# The descriptor types of pdlang's own entries (docs/STATE-ABI.md "Host parameters"): "receive in" (4, a plain receive
# the host may send to) and "send out" (5, a MIDI output send); hvcc's getParameterInfo lists neither.
RECV_IN_TYPE = 4
SEND_OUT_TYPE = 5


def hvcc_view_of_info(lines: List[str]) -> List[str]:
    """The shim's `info` lines as hvcc's getParameterInfo would print them: pdlang's type-4 and type-5 entries are
    dropped (they come after every entry hvcc lists, so the indices of the others are unchanged), and a descriptor
    left with no parameter prints hvcc's "# no host parameters"."""
    own = (f" type={RECV_IN_TYPE} ", f" type={SEND_OUT_TYPE} ")
    kept = [ln for ln in lines if not (ln.startswith("param ") and any(t in ln for t in own))]
    if len(kept) != len(lines) and not any(ln.startswith("param ") for ln in kept):
        kept.append("# no host parameters")
    return kept


def pdlang_dev_info(bin_path: Path, pd: Path, work: Path) -> List[str]:
    return mv.lines(mv.run([str(bin_path), "dev", "param-info", str(pd)], work), "pdlang dev param-info")


def pdlang_build(bin_path: Path, pd: Path, work: Path, events: bytes,
                 seeds: Sequence[str] = ()) -> Tuple[Dict[str, List[str]], str]:
    work.mkdir(parents=True, exist_ok=True)
    out: Dict[str, List[str]] = {}
    sd = list(seeds)  # hvcc's own seeds (hvcc_seeds), [] for a patch without random / noise~
    r = mv.run([str(bin_path), "render-emit-ctx", str(pd), str(work / "p.o")] + sd + cv.HVCC_MODE, work)
    if r.returncode != 0:
        raise RuntimeError(f"pdlang render-emit-ctx rc {r.returncode}: {r.stderr.decode(errors='replace')[-400:]}")
    mv.lines(mv.run(["gcc", "-O2", "-o", str(work / "p_nat"), str(SHIM), str(work / "p.o"), "-lm"], work),
             "native shim link")
    out["nat"] = mv.lines(mv.run([str(work / "p_nat")], work, stdin=events), "native run")
    out["nat_info"] = hvcc_view_of_info(mv.lines(mv.run([str(work / "p_nat"), "info"], work), "native info"))
    r = mv.run([str(bin_path), "render-emit-ctx-wasm", str(pd), str(work / "p_w.o")] + sd + cv.HVCC_MODE, work)
    if r.returncode != 0:
        raise RuntimeError(f"pdlang render-emit-ctx-wasm rc {r.returncode}")
    clang = str(cv.WASI_SDK / "bin" / "clang")
    mv.lines(mv.run([clang, "--target=wasm32-wasip1", f"--sysroot={cv.WASI_SDK / 'share' / 'wasi-sysroot'}", "-O2",
                     "-o", str(work / "p.wasm"), str(SHIM), str(work / "p_w.o")], work), "wasm shim link")
    out["wasm"] = mv.lines(mv.run([cv.WASMTIME, "run", str(work / "p.wasm")], work, stdin=events), "wasmtime run")
    out["wasm_info"] = hvcc_view_of_info(
        mv.lines(mv.run([cv.WASMTIME, "run", str(work / "p.wasm"), "info"], work), "wasm info"))
    r = mv.run([str(bin_path), "render-emit-ctx-arm", str(pd), str(work / "p_a.o")] + sd + cv.HVCC_MODE, work)
    if r.returncode != 0:
        arm = f"emit-rc{r.returncode}"
    else:
        r = mv.run([cv.ARM_GCC] + cv.ARM_FLAGS + ["-o", str(work / "p.elf"), str(SHIM), str(work / "p_a.o"), "-lm"],
                   work)
        arm = "OK" if r.returncode == 0 else "LINK-FAIL"
    return out, arm


# --------------------------------------------------------------------------- one row
def audio_cols(row: Row, pd: Path, work: Path, ev: bytes, ref: ParamRef, bin_path: Optional[Path]) -> None:
    """The AUDIO columns of a `--probe-audio` row: the same event list, every hook silent, the dac~
    output of hvcc (native gcc, emcc) and pdlang (native, wasm) compared by snr_cluster (C1: >= 90 dB or inf)
    + the spot golden on hvcc native and pdlang native.
    hvcc's two audio renders (`ref.audio_n`, `ref.audio_e`) come from the reference store
    (`hvcc_param_ref`, run with the same event bytes); pdlang's are run here."""
    blocks = blocks_of(ev)
    spec = pd.parent / f"{pd.stem}.audio.txt"
    hvN = ref.audio_n
    ok_h, why_h = spot_check(spec, hvN) if spec.exists() else (True, "")
    row.cols["hvG"] = "MATCH" if ok_h else "DIFF"
    hvE = ref.audio_e
    if hvE is not None:
        c, s = snr_col(hvN, hvE)
        row.cols["hvNE"] = c
        row.traces["audio_hvN_vs_hvE_db"] = [c]
    if bin_path is None:
        return
    pw = work / "pdlang"
    nat = audio_run([str(pw / "p_nat"), "audio"], pw, ev, blocks, "pdlang native audio")
    wasm = audio_run([cv.WASMTIME, "run", str(pw / "p.wasm"), "audio"], pw, ev, blocks, "pdlang wasm audio")
    c, s = snr_col(hvN, nat)
    row.cols["aN"] = c
    row.audio_db["aN"] = s
    if hvE is not None:
        c, s = snr_col(hvE, wasm)
        row.cols["aW"] = c
        row.audio_db["aW"] = s
    ok_p, why_p = spot_check(spec, nat) if spec.exists() else (True, "")
    row.cols["aG"] = "MATCH" if ok_p else "DIFF"
    row.traces["audio_db"] = [f"aN={row.cols.get('aN')} aW={row.cols.get('aW', '-')} hvN~hvE={row.cols.get('hvNE', '-')}"
                              f" samples={sum(blocks)} spot={'yes' if spec.exists() else 'no'}"]
    why = why_h or why_p
    if why:
        row.detail = (row.detail + f" [audio spot] {why}").strip()


def golden_missing(golden: Optional[List[str]]) -> bool:
    """A `<stem>.golden.txt` that does not exist (None) or holds no non-blank line."""
    return golden is None or not any(ln.strip() for ln in golden)


def write_trace_golden(pd: Path, hvN: List[str], hvE: Optional[List[str]]) -> List[str]:
    """`--write-golden`: write hvcc's own trace as `<stem>.golden.txt` beside `pd`; returns its lines.

    `hvN` is hvcc's native (gcc) trace, `hvE` its emcc one (None with `--no-emcc`: the native one alone is
    written, and the printed line says so). The two must be equal (C1's NaN rule, as the hvN=G / hvE=G columns
    compare them), else nothing is written and the error names both line counts and the first differing line;
    a trace with no non-blank line is no golden either. Never called for a golden that already has a line."""
    path = cv.golden_path(pd)
    if hvE is not None:
        eq, why = cv.compare_lines(hvN, hvE)
        if not eq:
            raise RuntimeError(f"--write-golden: hvcc native ({len(hvN)} lines) and emcc ({len(hvE)} lines) traces "
                               f"differ, {path.name} not written; first difference, native vs emcc: {why}")
    if golden_missing(hvN):
        raise RuntimeError(f"--write-golden: hvcc's trace has no non-blank line ({len(hvN)} lines), {path.name} not written")
    path.write_text("".join(f"{ln}\n" for ln in hvN))
    note = "" if hvE is not None else " (hvcc native trace only: --no-emcc, emcc not compared)"
    print(f"wrote {path}: {len(hvN)} lines{note}", flush=True)
    return list(hvN)


def run_row(row: Row, bin_path: Optional[Path], scratch: Path, cc: str, emcc: bool, write_golden: bool = False) -> Row:
    t0 = time.time()
    pd = Path(row.pd)
    # keyed by kind too -- the `desc` and `audio` rows of HeavyTest.pd share a stem and, run concurrently
    # (--jobs), would race on one work dir (full gate: "HvMessagePool.c: No such file or directory").
    work = scratch / f"param_{row.kind}_{row.name}"
    work.mkdir(parents=True, exist_ok=True)
    pairs: Dict[str, Tuple[List[str], List[str]]] = {}
    try:
        if row.kind == "desc":
            info = hvcc_desc_ref(pd, work, cc)
            row.traces["hvcc_info"] = info
            if bin_path is not None:
                d = pdlang_dev_info(bin_path, pd, work)
                row.traces["dev_info"] = d
                pairs["descD"] = (d, info)
                r = mv.run([str(bin_path), "render-emit-ctx", str(pd), str(work / "p.o")] + cv.HVCC_MODE, work)
                diag = [ln for ln in r.stderr.decode(errors="replace").splitlines() if ln.strip()]
                row.detail = f"emit rc {r.returncode}: {(diag[-1] if diag else '')[:300]}"
        else:
            golden = cv.read_golden(pd)
            # --write-golden fills a `--probe` row's missing (or blank) golden from hvcc's own trace below.
            fill = write_golden and row.kind == "probe" and golden_missing(golden)
            if golden is None and not fill:
                raise RuntimeError(f"{cv.golden_path(pd).name} missing")
            ev_path = pd.parent / f"{pd.stem}.events.txt"
            ev = resolve_events(ev_path)
            if has_adc(pd):
                # The shared input (written ONCE by main()), read byte-for-byte.
                ev = add_input(ev, (scratch / "adc_input.f32").read_bytes())
            (work / "events.resolved.txt").write_bytes(ev)
            # Everything read from hvcc's build, through the reference store
            ref = hvcc_param_ref(pd, work, cc, emcc, ev, row.kind in ("audio", "audiofail"), bin_path is not None)
            hvN, info = ref.hvN, ref.info
            if fill:
                golden = write_trace_golden(pd, hvN, ref.hvE if emcc else None)
            row.traces.update({"golden": golden, "hvcc_none": hvN, "hvcc_info": info})
            pairs["hvN=G"] = (hvN, golden)
            if emcc:
                hvE, infoE = ref.hvE, ref.infoE
                row.traces["hvcc_emcc"] = hvE
                pairs["hvE=G"] = (hvE, golden)
                pairs["hvcc info native = emcc"] = (infoE, info)
            if bin_path is not None:
                pdl, arm = pdlang_build(bin_path, pd, work / "pdlang", ev, ref.seeds)
                row.traces.update({f"pdlang_{k}": v for k, v in pdl.items()})
                d = pdlang_dev_info(bin_path, pd, work)
                pairs.update({"natG": (pdl["nat"], golden), "natH": (pdl["nat"], hvN),
                              "wasmG": (pdl["wasm"], golden), "wasmH": (pdl["wasm"], hvN),
                              "descN": (pdl["nat_info"], info), "descW": (pdl["wasm_info"], info),
                              "descD": (d, info)})
                if emcc:
                    pairs["wasmE"] = (pdl["wasm"], row.traces["hvcc_emcc"])
                row.cols["arm"] = arm
            if row.kind in ("audio", "audiofail"):
                audio_cols(row, pd, work, ev, ref, bin_path)
    except Exception as e:  # noqa: BLE001 -- a failure is a reported row
        row.status, row.detail = "ERROR", str(e).replace("\n", " | ")[:400]
        row.wall_s = time.time() - t0
        return row
    first = ""
    for col, (a, b) in pairs.items():
        eq, why = cv.compare_lines(a, b)
        if col in COLS:
            row.cols[col] = "MATCH" if eq else "DIFF"
        elif not eq:
            row.cols["hvinfo"] = "DIFF"
        if not eq and not first:
            first = f"[{col}] {why}"
    row.detail = (row.detail + " " + first).strip()
    row.status = row_status(row, emcc, bin_path is not None)
    row.wall_s = time.time() - t0
    return row


def row_status(row: Row, emcc: bool, pdlang: bool) -> str:
    c = row.cols
    if c.get("hvinfo") == "DIFF":
        return "HVCC-INFO-SPLIT"
    if row.kind == "desc":
        if not pdlang:
            return "HVCC-OK"
        return "DESC-MATCH" if c.get("descD") == "MATCH" else "DESC-DIFF"
    if row.kind == "fail":
        return "EXPECTED-FAIL ok" if (c.get("natG") == "DIFF" and c.get("wasmG") == "DIFF") else "UNEXPECTED PASS"
    if row.kind == "audiofail":
        # An AUDIO negative -- its spot golden is deliberately wrong, so it must fail on hvcc's own build
        # AND on pdlang native (the oracle discriminates); the trace golden and descriptors are ordinary.
        return "EXPECTED-FAIL ok" if (c.get("hvG") == "DIFF" and c.get("aG") == "DIFF") else "UNEXPECTED PASS"
    if c.get("hvN=G") != "MATCH" or (emcc and c.get("hvE=G") != "MATCH"):
        return "ORACLE-BLOCKED"
    if row.kind == "audio" and c.get("hvG") == "DIFF":
        return "ORACLE-BLOCKED"
    if not pdlang:
        return "HVCC-OK"
    must = ["natG", "natH", "wasmG", "wasmH", "descN", "descW", "descD"] + (["wasmE"] if emcc else [])
    ok = all(c.get(k) == "MATCH" for k in must) and c.get("arm") == "OK"
    if row.kind == "audio":
        bar = hz.SNR_PASS_DB
        ok = ok and c.get("aG") == "MATCH" and row.audio_db.get("aN", float("-inf")) >= bar
        if emcc:
            ok = ok and row.audio_db.get("aW", float("-inf")) >= bar
    return "PASS" if ok else "FAIL"


def render(rows: Sequence[Row]) -> str:
    cols = COLS + (AUDIO_COLS if any(r.kind in ("audio", "audiofail") for r in rows) else [])
    out = [f"{'row':<34} {'kind':<5} " + " ".join(f"{c:<6}" for c in cols) + f" {'result':<17} {'wall_s':>6}  detail"]
    for r in rows:
        out.append(f"{r.name:<34} {r.kind:<5} " + " ".join(f"{r.cols.get(c, '-')[:6]:<6}" for c in cols)
                   + f" {r.status:<17} {r.wall_s:>6.1f}  {r.detail[:240]}")
    return "\n".join(out)


def main(argv: Optional[Sequence[str]] = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--pdlang", metavar="BIN", help="pdlang binary (omit: hvcc columns only)")
    ap.add_argument("--probe", action="append", default=[], help="probe .pd (+ .golden.txt, .events.txt)")
    ap.add_argument("--probe-fail", action="append", default=[], help="negative probe (golden deliberately wrong)")
    ap.add_argument("--desc", action="append", default=[], help="descriptor-only row (a patch pdlang refuses)")
    ap.add_argument("--probe-audio", action="append", default=[],
                    help="a probe row + the AUDIO columns (snr_cluster vs hvcc native / emcc, "
                         "the optional <stem>.audio.txt spot golden)")
    ap.add_argument("--probe-audio-fail", action="append", default=[],
                    help="an AUDIO negative (an audio row whose <stem>.audio.txt is deliberately wrong: "
                         "EXPECTED-FAIL ok iff it fails on hvcc native AND pdlang native)")
    ap.add_argument("--cc", choices=["gcc", "clang"], default="gcc")
    ap.add_argument("--no-emcc", action="store_true")
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--traces", action="store_true", help="print every row's traces")
    ap.add_argument("--write-golden", action="store_true",
                    help="for a --probe row whose <stem>.golden.txt is missing or has no non-blank line: write hvcc's "
                         "own trace as the golden when its native and emcc traces are equal (with --no-emcc: the "
                         "native one alone), print `wrote <path>: <n> lines`, and run the row against it; differing "
                         "traces write nothing and the row is an ERROR; a non-empty golden is never overwritten")
    ap.add_argument("--scratch", default=os.path.join(os.environ.get("SCRATCH_DIR", "/tmp"), "pdlang_paramvec"))
    a = ap.parse_args(argv)
    scratch = Path(a.scratch)
    scratch.mkdir(parents=True, exist_ok=True)
    rows = [Row(name=Path(p).stem, pd=str(Path(p).resolve())) for p in a.probe]
    rows += [Row(name=Path(p).stem, pd=str(Path(p).resolve()), kind="fail") for p in a.probe_fail]
    rows += [Row(name=Path(p).stem, pd=str(Path(p).resolve()), kind="desc") for p in a.desc]
    rows += [Row(name=Path(p).stem, pd=str(Path(p).resolve()), kind="audio") for p in a.probe_audio]
    rows += [Row(name=Path(p).stem, pd=str(Path(p).resolve()), kind="audiofail") for p in a.probe_audio_fail]
    write_adc_input(scratch)  # the ONE shared input, read by every adc~ row
    bin_path = Path(a.pdlang).resolve() if a.pdlang else None
    print(f"param_vectors: {len(rows)} row(s); pdlang={bin_path}; cc={a.cc}; emcc={not a.no_emcc}", flush=True)
    t0 = time.time()
    with ThreadPoolExecutor(max_workers=max(1, a.jobs)) as ex:
        rows = list(ex.map(lambda r: run_row(r, bin_path, scratch, a.cc, not a.no_emcc, a.write_golden), rows))
    print(render(rows))
    if a.traces:
        for r in rows:
            for k, v in r.traces.items():
                print(f"## {r.name} {k} ({len(v)} lines)")
                for ln in v:
                    print(f"##   {ln}")
    ok = ("PASS", "EXPECTED-FAIL ok", "ORACLE-BLOCKED", "HVCC-OK", "DESC-MATCH")
    bad = sum(1 for r in rows if r.status not in ok)
    print(f"# param rows={len(rows)} pass={sum(r.status == 'PASS' for r in rows)} "
          f"expected_fail_ok={sum(r.status == 'EXPECTED-FAIL ok' for r in rows)} "
          f"desc_match={sum(r.status == 'DESC-MATCH' for r in rows)} "
          f"oracle_blocked={sum(r.status == 'ORACLE-BLOCKED' for r in rows)} bad={bad} wall={time.time() - t0:.1f}s")
    return 0 if bad == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
