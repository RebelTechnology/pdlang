#!/usr/bin/env python3
"""check_example.py -- what `ci/run.sh example` runs.

A user guide nobody ran is not done. This script runs it:

  1. GUIDE COMMANDS.  Every fenced block of docs/USER-GUIDE.md whose info string is

         sh gate          must exit 0
         sh gate-fail     must exit 1 (the driver's error status) and must not write any file named by its -o
         text gate-expect the exact output (stdout, then stderr) of the gate block just above it, with the
                          scratch directory written as $OUT

     is run, in document order, with the repository root as the working directory, `pdlang` (and `wasmtime`) on
     PATH and $OUT set to a fresh scratch directory.  So the commands the guide shows ARE the commands that run.
     A `c from=<file>` block must be a run of consecutive lines of that file (indentation ignored): a code
     snippet in the guide cannot drift from the example host.  Every other block is not run; the fragment of the
     cycle lists which and why.
  2. HARNESS COMPARISON.  The audio files the guide's host programs wrote (native, wasm32 under wasmtime) are
     compared byte for byte with what the harness path renders from the same patch, parameter events and block
     count: `pdlang render-emit-ctx[-wasm]` + tests/tools/pdlang_param_shim.c (the driver of
     tests/tools/param_vectors.py).  The host's printed `[@ ms] Freq: v` lines are compared with the shim's trace.  A discrimination run
     (other parameter values) must differ, so the comparison cannot pass vacuously.
  3. docs/OBJECTS.md.  `tests/tools/gen_objects.py --check` passes on the tree, and fails on a stale copy.

Exit 0 iff every step passes.  Stdlib + tests/tools/param_vectors.py's hv_hash only.
"""
from __future__ import annotations

import argparse
import array
import os
import re
import shlex
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import Dict, List, Optional, Tuple

sys.dont_write_bytecode = True  # importing harness modules must not leave __pycache__ in the tree

# The example's geometry.  The guide must show exactly this host command (checked below).
PARAM = "Freq"
SR, BS, NBLK, FA, FB = 48000, 64, 100, 440, 880
HOST_ARGS = f"{SR} {BS} {NBLK} {FA} {FB}"

FAILED: List[str] = []
RAN: List[Tuple[str, str]] = []


def say(msg: str) -> None:
    print(msg, flush=True)


def bad(msg: str) -> None:
    FAILED.append(msg)
    print(f"FAIL: {msg}", flush=True)


class Block:
    def __init__(self, lang: str, flags: List[str], text: str, line: int):
        self.lang, self.flags, self.text, self.line = lang, flags, text, line

    def has(self, flag: str) -> bool:
        return flag in self.flags


def parse_blocks(md: str) -> List[Block]:
    out: List[Block] = []
    lines = md.splitlines()
    i = 0
    while i < len(lines):
        m = re.match(r"^```(\S*)\s*(.*)$", lines[i])
        if not m:
            i += 1
            continue
        start = i + 1
        j = start
        while j < len(lines) and not lines[j].startswith("```"):
            j += 1
        out.append(Block(m.group(1), m.group(2).split(), "\n".join(lines[start:j]), start))
        i = j + 1
    return out


def norm_lines(text: str) -> List[str]:
    ls = [ln.rstrip() for ln in text.splitlines()]
    while ls and not ls[-1]:
        ls.pop()
    return ls


def run_block(b: Block, env: Dict[str, str], cwd: Path, timeout: int = 600) -> Tuple[int, str]:
    r = subprocess.run(["bash", "-e", "-o", "pipefail", "-c", b.text], cwd=str(cwd), env=env,
                       stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=timeout)
    return r.returncode, r.stdout.decode(errors="replace") + r.stderr.decode(errors="replace")


def check_snippets(blocks: List[Block], repo: Path) -> None:
    for b in blocks:
        src = [f for f in b.flags if f.startswith("from=")]
        if b.lang != "c" or not src:
            continue
        path = repo / src[0][5:]
        file_lines = [ln.strip() for ln in path.read_text().splitlines()]
        want = [ln.strip() for ln in b.text.splitlines() if ln.strip()]
        file_nb = [ln for ln in file_lines if ln]
        ok = any(file_nb[k:k + len(want)] == want for k in range(len(file_nb) - len(want) + 1))
        if ok:
            RAN.append((f"guide:{b.line}", f"snippet from {src[0][5:]} ({len(want)} lines) is verbatim"))
        else:
            bad(f"guide line {b.line}: the `c from=` snippet is not a run of consecutive lines of {src[0][5:]}")


def step_guide(guide: Path, repo: Path, env: Dict[str, str], out: Path) -> None:
    say(f"== guide commands: {guide}")
    blocks = parse_blocks(guide.read_text())
    check_snippets(blocks, repo)
    want_cmd = f'"$OUT/native/host" "$OUT/native/tone.f32" {HOST_ARGS}'
    if not any(want_cmd in b.text for b in blocks if b.has("gate")):
        bad(f"no gate block of the guide contains the native host command {want_cmd!r} "
            "(the comparison below uses these parameters)")
    last: Optional[Tuple[Block, int, str]] = None
    n = 0
    for b in blocks:
        if b.lang == "text" and b.has("gate-expect"):
            if last is None:
                bad(f"guide line {b.line}: gate-expect with no gate block before it")
                continue
            prev, rc, got = last
            got = got.replace(str(out), "$OUT")
            want = norm_lines(b.text)
            have = norm_lines(got)
            if want == have:
                RAN.append((f"guide:{prev.line}", "output equals the documented text"))
            else:
                bad(f"guide line {prev.line}: output differs from the documented text\n--- documented\n"
                    + "\n".join(want) + "\n--- got\n" + "\n".join(have))
            last = None
            continue
        if b.lang != "sh" or not (b.has("gate") or b.has("gate-fail")):
            continue
        n += 1
        rc, text = run_block(b, env, repo)
        first = " ; ".join(ln.strip() for ln in b.text.strip().splitlines() if ln.strip())
        if b.has("gate"):
            if rc == 0:
                RAN.append((f"guide:{b.line}", f"exit 0: {first}"))
            else:
                bad(f"guide line {b.line}: `{first}` exited {rc}, want 0:\n{text[-800:]}")
        else:
            if rc == 1:
                RAN.append((f"guide:{b.line}", f"exit 1 (documented failure): {first}"))
            else:
                bad(f"guide line {b.line}: `{first}` exited {rc}, want 1:\n{text[-800:]}")
            # a failed compile writes no output file
            try:
                toks = shlex.split(b.text.replace("\\\n", " "))
            except ValueError:
                toks = []
            for k, t in enumerate(toks[:-1]):
                if t == "-o":
                    p = os.path.expandvars(toks[k + 1].replace("$OUT", str(out)))
                    if os.path.exists(p):
                        bad(f"guide line {b.line}: the failed command left the file {p}")
                    else:
                        RAN.append((f"guide:{b.line}", f"no output file written: {toks[k + 1]}"))
        last = (b, rc, text)
    say(f"   {n} guide command blocks run")


def mkevents(path: Path, hash_hex: str, fa: float, fb: float) -> bytes:
    """The host's parameter schedule as the harness shim's event list: Freq = fa before block 0, fb before
    block NBLK/2 (delay 0 = at the block's first sample), BS-sample blocks."""
    lines = [f"send {hash_hex} 0 {fa:g}"]
    for b in range(NBLK):
        if b == NBLK // 2 and b != 0:
            lines.append(f"send {hash_hex} 0 {fb:g}")
        lines.append(f"process {BS}")
    data = ("\n".join(lines) + "\n").encode()
    path.write_bytes(data)
    return data


def sh(cmd: List[str], env: Dict[str, str], cwd: Path, stdin: Optional[bytes] = None, timeout: int = 600):
    return subprocess.run(cmd, cwd=str(cwd), env=env, input=stdin, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                          timeout=timeout)


def f32s(b: bytes) -> array.array:
    a = array.array("f")
    a.frombytes(b)
    return a


def step_compare(repo: Path, binp: str, out: Path, env: Dict[str, str], wasmtime: str, wasi_sdk: str) -> None:
    say("== harness comparison: host program output vs render-emit-ctx + tests/tools/pdlang_param_shim.c")
    sys.path.insert(0, str(repo / "tests" / "tools"))
    import param_vectors as pvx  # noqa: E402  (hv_hash: hvcc's MurmurHash2 of a receive name)

    hash_hex = f"{pvx.hv_hash(PARAM):08x}"
    work = out / "harness_ref"
    work.mkdir(parents=True, exist_ok=True)
    pd = repo / "examples" / "host-c" / "tone.pd"
    shim = repo / "tests" / "tools" / "pdlang_param_shim.c"
    events = mkevents(work / "events.txt", hash_hex, FA, FB)
    other = mkevents(work / "events_other.txt", hash_hex, FB, FA)

    # native: render-emit-ctx -> gcc + the shim
    r = sh([binp, "render-emit-ctx", str(pd), str(work / "ref.o")], env, repo)
    if r.returncode != 0:
        return bad(f"render-emit-ctx rc {r.returncode}: {r.stderr.decode(errors='replace')[-400:]}")
    r = sh(["gcc", "-O2", "-o", str(work / "ref_native"), str(shim), str(work / "ref.o"), "-lm"], env, repo)
    if r.returncode != 0:
        return bad(f"native shim link failed: {r.stderr.decode(errors='replace')[-400:]}")
    ref_n = sh([str(work / "ref_native"), "audio"], env, repo, stdin=events)
    ref_n_other = sh([str(work / "ref_native"), "audio"], env, repo, stdin=other)
    trace_n = sh([str(work / "ref_native"), str(SR)], env, repo, stdin=events)
    host_n = (out / "native" / "tone.f32").read_bytes()
    want_size = NBLK * 2 * BS * 4
    if len(ref_n.stdout) != want_size:
        bad(f"harness native render is {len(ref_n.stdout)} bytes, want {want_size}")
    if host_n == ref_n.stdout:
        RAN.append(("compare", f"native host output == harness render: {len(host_n)} bytes, bit-identical"))
        say(f"   native: host-c output == render-emit-ctx + shim: {len(host_n)} bytes, bit-identical")
    else:
        d = next((k for k in range(min(len(host_n), len(ref_n.stdout))) if host_n[k] != ref_n.stdout[k]), -1)
        bad(f"native host output differs from the harness render (sizes {len(host_n)} / {len(ref_n.stdout)}, "
            f"first differing byte {d})")
    if host_n == ref_n_other.stdout:
        bad("discrimination: the host output equals a render with the two parameter values swapped; "
            "the comparison cannot tell them apart")
    else:
        say("   discrimination: a render with the parameter values swapped differs (the comparison is not vacuous)")

    # the one-ctx form of the host (pdlang_ctx_size + pdlang_init) vs the host that places each block
    one = work / "host_one_ctx"
    r = sh(["cc", "-O2", "-Wall", "-Werror", "-DPDLANG_HOST_ONE_CTX", f"-I{out / 'native'}",
            f"-I{repo / 'include'}", "-o", str(one),
            str(repo / "examples" / "host-c" / "main.c"), str(out / "native" / "tone.o"), "-lm"], env, repo)
    if r.returncode != 0:
        bad(f"one-ctx host build failed: {r.stderr.decode(errors='replace')[-400:]}")
    else:
        one_f32 = work / "one_ctx.f32"
        r = sh([str(one), str(one_f32), str(SR), str(BS), str(NBLK), str(FA), str(FB)], env, repo)
        placed_out = (out / "native" / "host.stdout").read_text()
        if r.returncode == 0 and one_f32.read_bytes() == host_n and r.stdout.decode() == placed_out:
            RAN.append(("compare", f"block-placing host == one-ctx host: {len(host_n)} bytes and stdout identical"))
            say(f"   native: block-placing host == one-ctx host (pdlang_init): {len(host_n)} bytes, stdout identical")
        else:
            bad(f"the block-placing host differs from the one-ctx host (rc {r.returncode})")

    # the host's print lines vs the shim's trace
    host_trace = [ln for ln in (out / "native" / "host.stdout").read_text().splitlines() if ln.startswith("[@ ")]
    shim_trace = [ln for ln in trace_n.stdout.decode().splitlines() if ln.startswith("[@ ")]
    if host_trace and host_trace == shim_trace:
        say(f"   native print trace == shim trace: {host_trace}")
        RAN.append(("compare", f"host print lines == harness print trace {host_trace}"))
    else:
        bad(f"host print lines {host_trace} != harness trace {shim_trace}")

    # wasm32: render-emit-ctx-wasm -> wasi-sdk clang + the shim, under wasmtime
    r = sh([binp, "render-emit-ctx-wasm", str(pd), str(work / "ref_w.o")], env, repo)
    if r.returncode != 0:
        return bad(f"render-emit-ctx-wasm rc {r.returncode}")
    clang = os.path.join(wasi_sdk, "bin", "clang")
    r = sh([clang, "--target=wasm32-wasip1", f"--sysroot={wasi_sdk}/share/wasi-sysroot", "-O2", "-o",
            str(work / "ref.wasm"), str(shim), str(work / "ref_w.o")], env, repo)
    if r.returncode != 0:
        return bad(f"wasm shim link failed: {r.stderr.decode(errors='replace')[-400:]}")
    ref_w = sh([wasmtime, "run", str(work / "ref.wasm"), "audio"], env, repo, stdin=events)
    host_w = (out / "wasm32" / "tone.f32").read_bytes()
    if ref_w.returncode == 0 and len(ref_w.stdout) == want_size and host_w == ref_w.stdout:
        RAN.append(("compare", f"wasm32 host output == harness render under wasmtime: {len(host_w)} bytes, bit-identical"))
        say(f"   wasm32: host-c output == render-emit-ctx-wasm + shim under wasmtime: {len(host_w)} bytes, bit-identical")
    else:
        bad(f"wasm32 host output differs from the harness render (rc {ref_w.returncode}, "
            f"sizes {len(host_w)} / {len(ref_w.stdout)})")
    # information only: native vs wasm32 (each target's own libm)
    a, b = f32s(host_n), f32s(host_w)
    if len(a) == len(b):
        say(f"   info: native vs wasm32 host output: bytes equal = {host_n == host_w}, "
            f"max |difference| = {max(abs(x - y) for x, y in zip(a, b)):.3g}")


def step_objects(repo: Path, out: Path) -> None:
    say("== docs/OBJECTS.md: tests/tools/gen_objects.py --check")
    gen = repo / "tests" / "tools" / "gen_objects.py"
    r = subprocess.run([sys.executable, str(gen), "--check"], cwd=str(repo), stdout=subprocess.PIPE,
                       stderr=subprocess.PIPE)
    text = (r.stdout + r.stderr).decode(errors="replace").strip()
    if r.returncode == 0:
        say("   " + text)
        RAN.append(("objects", "gen_objects.py --check: docs/OBJECTS.md is up to date"))
    else:
        bad(f"gen_objects.py --check failed (docs/OBJECTS.md is stale?): {text}")
    stale = out / "OBJECTS.stale.md"
    stale.write_text((repo / "docs" / "OBJECTS.md").read_text() + "\nstale line\n")
    r = subprocess.run([sys.executable, str(gen), "--check", "--objects", str(stale)], cwd=str(repo),
                       stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if r.returncode == 1:
        say("   a stale copy is rejected (exit 1)")
    else:
        bad(f"gen_objects.py --check accepted a stale copy (exit {r.returncode})")


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--repo", required=True, help="repository (worktree) root")
    ap.add_argument("--pdlang", required=True, help="the pdlang binary")
    ap.add_argument("--out", required=True, help="scratch directory (a fresh subdirectory is used)")
    ap.add_argument("--guide", default="docs/USER-GUIDE.md")
    ap.add_argument("--wasmtime", default=os.environ.get("WASMTIME", "wasmtime"))
    ap.add_argument("--wasi-sdk", default=os.environ.get("WASI_SDK", "/opt/wasi-sdk"))
    a = ap.parse_args()
    repo = Path(a.repo).resolve()
    base = Path(a.out).resolve()
    base.mkdir(parents=True, exist_ok=True)
    # A fresh directory per run (a process id repeats across containers, so it cannot name one).
    out = Path(tempfile.mkdtemp(prefix="run.", dir=str(base)))
    (out / "bin").mkdir()
    os.symlink(Path(a.pdlang).resolve(), out / "bin" / "pdlang")
    os.symlink(Path(a.wasmtime).resolve() if os.path.exists(a.wasmtime) else a.wasmtime, out / "bin" / "wasmtime")
    env = dict(os.environ)
    env["PATH"] = f"{out / 'bin'}:{env.get('PATH', '')}"
    env["OUT"] = str(out)
    env["WASI_SDK"] = a.wasi_sdk
    env.pop("PDLANG", None)

    step_guide(repo / a.guide, repo, env, out)
    # the host's stdout is needed for the trace comparison: the guide's native run is repeated once here
    # with the same command, its stdout saved (the gate block above already checked its text).
    host = out / "native" / "host"
    if host.exists():
        r = sh([str(host), str(out / "native" / "tone.f32"), str(SR), str(BS), str(NBLK), str(FA), str(FB)], env, repo)
        (out / "native" / "host.stdout").write_text(r.stdout.decode())
        if r.returncode != 0:
            bad(f"native host exited {r.returncode}")
        step_compare(repo, a.pdlang, out, env, a.wasmtime, a.wasi_sdk)
    else:
        bad("the guide did not build the native host (no $OUT/native/host)")
    step_objects(repo, out)

    say("== summary")
    for k, v in RAN:
        say(f"   ok   {k:12s} {v}")
    if FAILED:
        say(f"example: FAIL ({len(FAILED)} problem(s))")
        return 1
    say(f"example: PASS ({len(RAN)} checks)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
