#!/usr/bin/env python3
"""pdlang DevX suite runner (docs/PROPOSAL-DEVX-SUITE.md, suite v0).

What it does
  run          run scenarios for pdlang / hvcc / clang inside the pinned build container (re-executes itself
               through ci/container.sh, which it never edits), capture a full transcript per (scenario, tool)
               and apply the scenario's DETERMINISTIC checks. Pd vanilla is recorded as N/A (not installed).
  report       build <out>/DEVX-<name>.json + .md from a run directory. Judged dimensions are
               written as "pending (judge)": the runner never scores them.
  judge-packet write blinded per-scenario packets (Tool A/B/C labels, paths and tool names redacted) for the
               separate DevX judge, plus the label key (which the judge must not see).
  aggregate    median of the judge's samples per dimension, spread flag (> 1), calibration-deviation flag.

Standard library only (Python 3.12, tomllib). See devx/README.md.
"""
from __future__ import annotations

import argparse
import fnmatch
import glob as globmod
import hashlib
import json
import os
import re
import shutil
import statistics
import subprocess
import sys
import time
from pathlib import Path

# The host stage of `run` only re-executes itself through ci/container.sh, and the host's python3 is old
# (3.7): everything that needs Python >= 3.11 (tomllib) is imported lazily, inside the container.

DEVX_DIR = Path(__file__).resolve().parent
REPO_ROOT = DEVX_DIR.parent

# Tools the runner knows. pd-vanilla is always N/A in v0 (no Pd executable in the image).
KNOWN_TOOLS = ("pdlang", "hvcc", "clang", "pd-vanilla")
PD_VANILLA_NA = "N/A (not installed)"
# Which streams carry a tool's DIAGNOSTICS. pdlang prints a parse dump (and the .ll) on stdout, which is
# not a diagnostic; hvcc prints its errors on stdout and Python tracebacks on stderr; clang uses stderr.
DEFAULT_DIAG_STREAMS = {
    "pdlang": ["stderr"],
    "hvcc": ["stdout", "stderr"],
    "clang": ["stderr"],
}
JUDGED_DIMENSIONS = (
    "discoverability", "effort", "localisation", "cause_fix", "verbosity",
    "patcher_vocabulary", "runtime_traceability", "scriptability",
)
CHECK_KINDS = (
    "exit_code", "mentions", "absent", "max_lines", "max_line_length", "count_lines", "artifact_exists",
    "artifact_absent", "artifact_format", "step_exit", "commands_max", "commands_total_max",
    "time_to_artifact_max_s", "json_output", "no_unexpected_files", "stdout_max_bytes",
)
STEP_TIMEOUT_S = 300
KEEP_HEAD, KEEP_TAIL = 10_000, 4_000        # bytes kept per stream in a serialized transcript
ANSI_RE = re.compile(r"\x1b\[[0-9;?]*[A-Za-z]")


# --------------------------------------------------------------------------------------------------------
# scenario loading
# --------------------------------------------------------------------------------------------------------
class ScenarioError(Exception):
    pass


def load_scenario(path: Path | str) -> dict:
    """Load `scenario.toml` (or a directory containing it) and validate it. Raises ScenarioError."""
    import tomllib

    p = Path(path)
    if p.is_dir():
        p = p / "scenario.toml"
    try:
        with open(p, "rb") as f:
            scn = tomllib.load(f)
    except (OSError, tomllib.TOMLDecodeError) as e:
        raise ScenarioError(f"{p}: cannot load: {e}") from e
    scn["_dir"] = str(p.parent)
    errs = validate_scenario(scn)
    if errs:
        raise ScenarioError(f"{p}: " + "; ".join(errs))
    return scn


def validate_scenario(scn: dict) -> list[str]:
    errs: list[str] = []
    for key in ("id", "persona", "task", "compare", "tools"):
        if key not in scn:
            errs.append(f"missing key '{key}'")
    if errs:
        return errs
    if scn["persona"] not in ("P1", "P2"):
        errs.append("persona must be P1 or P2")
    for d in scn.get("judged", []):
        if d not in JUDGED_DIMENSIONS:
            errs.append(f"unknown judged dimension '{d}'")
    for t in scn["compare"]:
        if t not in KNOWN_TOOLS:
            errs.append(f"unknown tool '{t}' in compare")
        elif t != "pd-vanilla" and t not in scn["tools"]:
            errs.append(f"tool '{t}' is in compare but has no [tools.{t}] table")
    for t, cfg in scn["tools"].items():
        if t not in KNOWN_TOOLS:
            errs.append(f"unknown tool '{t}' in [tools]")
            continue
        if cfg.get("na"):
            continue
        steps = cfg.get("steps", [])
        if not steps:
            errs.append(f"tool '{t}' has no steps and no 'na'")
        seen: set[str] = set()
        for s in steps:
            if "id" not in s or "cmd" not in s:
                errs.append(f"tool '{t}': a step needs 'id' and 'cmd'")
                continue
            if s["id"] in seen:
                errs.append(f"tool '{t}': duplicate step id '{s['id']}'")
            seen.add(s["id"])
        if "docs_allowed" not in cfg:
            errs.append(f"tool '{t}' lacks 'docs_allowed'")
    ids: set[str] = set()
    for c in scn.get("checks", []):
        if c.get("kind") not in CHECK_KINDS:
            errs.append(f"check '{c.get('id')}': unknown kind '{c.get('kind')}'")
        if "id" not in c:
            errs.append("a check needs an 'id'")
        elif c["id"] in ids:
            errs.append(f"duplicate check id '{c['id']}'")
        else:
            ids.add(c["id"])
        for t in c.get("tools", []):
            if t not in KNOWN_TOOLS:
                errs.append(f"check '{c.get('id')}': unknown tool '{t}'")
    return errs


def discover(root: Path | str, only: list[str] | None = None) -> list[dict]:
    """All scenarios under `root` (scenarios/<group>/<id>/scenario.toml), sorted by id."""
    out = []
    for p in sorted(Path(root).glob("*/*/scenario.toml")):
        scn = load_scenario(p)
        if only and not any(scn["id"] == o or scn["id"].startswith(o) for o in only):
            continue
        out.append(scn)
    return sorted(out, key=lambda s: s["id"])


def tool_config(scn: dict, tool: str) -> dict:
    cfg = dict(scn["tools"].get(tool, {}))
    if tool == "pd-vanilla" and not cfg.get("na"):
        cfg["na"] = PD_VANILLA_NA
    cfg.setdefault("diag_streams", DEFAULT_DIAG_STREAMS.get(tool, ["stdout", "stderr"]))
    return cfg


# --------------------------------------------------------------------------------------------------------
# transcripts
# --------------------------------------------------------------------------------------------------------
def sha256_bytes(b: bytes) -> str:
    return hashlib.sha256(b).hexdigest()


def new_transcript(scn: dict, tool: str) -> dict:
    cfg = tool_config(scn, tool)
    tr = {
        "scenario": scn["id"], "tool": tool, "persona": scn["persona"], "task": scn["task"].strip(),
        "docs_allowed": cfg.get("docs_allowed", ""), "diag_streams": cfg["diag_streams"],
        "artifact_globs": cfg.get("artifacts", []), "status": "ran", "na_reason": None,
        "steps": [], "artifacts": [], "first_artifact": None, "files_after": [], "inputs": [], "checks": [],
    }
    if cfg.get("na"):
        tr["status"], tr["na_reason"] = "n/a", cfg["na"]
    return tr


def counted_steps(tr: dict) -> list[dict]:
    return [s for s in tr["steps"] if s.get("role", "user") == "user"]


def find_step(tr: dict, step_id: str | None) -> dict | None:
    if step_id is None:
        return decisive_step(tr)
    for s in tr["steps"]:
        if s["id"] == step_id:
            return s
    return None


def decisive_step(tr: dict) -> dict | None:
    user = counted_steps(tr)
    for s in user:
        if s.get("decisive"):
            return s
    return user[-1] if user else None


def diag_text(tr: dict, step: dict, stream: str = "diagnostic") -> str:
    if stream == "diagnostic":
        streams = tr.get("diag_streams", ["stderr"])
    elif stream == "all":
        streams = ["stdout", "stderr"]
    else:
        streams = [stream]
    return "\n".join(step.get(s, "") for s in streams)


def strip_ansi(text: str) -> str:
    return ANSI_RE.sub("", text)


def _clip(text: str) -> tuple[str, bool]:
    raw = text.encode("utf-8", "replace")
    if len(raw) <= KEEP_HEAD + KEEP_TAIL:
        return text, False
    head = raw[:KEEP_HEAD].decode("utf-8", "replace")
    tail = raw[-KEEP_TAIL:].decode("utf-8", "replace")
    return f"{head}\n[... {len(raw) - KEEP_HEAD - KEEP_TAIL} bytes omitted ...]\n{tail}", True


def serialise(tr: dict) -> dict:
    """The committed form: full outputs clipped (head + tail) with byte counts and hashes of the full text."""
    out = json.loads(json.dumps(tr))
    for s in out["steps"]:
        for stream in ("stdout", "stderr"):
            full = s.get(stream, "")
            s[f"{stream}_bytes"] = len(full.encode("utf-8", "replace"))
            s[f"{stream}_sha256"] = sha256_bytes(full.encode("utf-8", "replace"))
            s[stream], clipped = _clip(full)
            s[f"{stream}_clipped"] = clipped
    return out


def _clip_lines(text: str, head: int, tail: int) -> str:
    lines = text.splitlines()
    if len(lines) <= head + tail:
        return text.rstrip("\n")
    omitted = len(lines) - head - tail
    return "\n".join(lines[:head] + [f"[... {omitted} lines omitted ...]"] + lines[-tail:])


def render_text(tr: dict, head: int = 40, tail: int = 10, ansi: bool = False) -> str:
    """Human / judge readable transcript of one (scenario, tool): what a user would have seen."""
    lines = [f"# scenario: {tr['scenario']}    tool: {tr['tool']}    persona: {tr['persona']}",
             f"# task: {tr['task']}", f"# docs the user may consult: {tr['docs_allowed']}"]
    if tr["status"] != "ran":
        lines.append(f"# {tr['na_reason']}")
        return "\n".join(lines) + "\n"
    for s in tr["steps"]:
        tag = "" if s.get("role", "user") == "user" else "   [suite check, not a user command]"
        lines.append("")
        lines.append(f"$ {s['cmd']}{tag}")
        for stream in ("stdout", "stderr"):
            body = s.get(stream, "")
            if not ansi:
                body = strip_ansi(body)
            if body.strip():
                lines.append(f"[{stream}]")
                lines.append(_clip_lines(body, head, tail))
        lines.append(f"[exit {s['exit_code']} | {s['wall_s']:.2f}s]")
    fa = tr.get("first_artifact")
    lines.append("")
    if fa:
        lines.append(f"# first usable artifact after command {fa['commands']} ({fa['step_id']}), "
                     f"{fa['wall_s']:.2f}s of command time")
    else:
        lines.append("# no usable artifact was produced")
    return "\n".join(lines) + "\n"


# --------------------------------------------------------------------------------------------------------
# deterministic checks
# --------------------------------------------------------------------------------------------------------
def _result(chk: dict, tool: str, result: str, detail: str) -> dict:
    return {"id": chk["id"], "kind": chk["kind"], "tool": tool, "result": result, "detail": detail}


def _exit_matches(code: int, expect) -> bool:
    if expect == "zero":
        return code == 0
    if expect == "nonzero":
        return code != 0
    if isinstance(expect, list):
        return code in expect
    return code == int(expect)


def _flags(chk: dict) -> int:
    return re.IGNORECASE if "i" in chk.get("flags", "") else 0


def _artifact_files(tr: dict) -> list[dict]:
    return tr.get("artifacts", [])


def _magic_format(path: str, data: bytes) -> str:
    if data[:4] == b"\x00asm":
        return "wasm"
    if data[:4] == b"\x7fELF":
        e_machine = int.from_bytes(data[18:20], "little")
        return {62: "elf-x86-64", 40: "elf-arm", 183: "elf-aarch64"}.get(e_machine, f"elf-machine-{e_machine}")
    return "unknown"


_NO_STEP_KINDS = ("artifact_exists", "artifact_absent", "artifact_format", "commands_max", "commands_total_max",
                  "time_to_artifact_max_s", "no_unexpected_files")


def resolve_params(chk: dict, tool: str) -> dict | None:
    """A check parameter may be a table keyed by tool (`pattern = { pdlang = "..", hvcc = ".." }`). Returns the
    check with the entries for `tool` substituted, or None when a keyed parameter has no entry for the tool."""
    out = dict(chk)
    for key, val in chk.items():
        if isinstance(val, dict):
            if tool not in val:
                return None
            out[key] = val[tool]
    return out


def _text_for(chk: dict, tr: dict, step: dict | None) -> str | None:
    """The text a mentions / absent / count check searches: one step's streams, or several steps' (`steps`)."""
    stream = chk.get("stream", "diagnostic")
    if chk.get("steps"):
        found = [s for s in (find_step(tr, i) for i in chk["steps"]) if s]
        if not found:
            return None
        text = "\n".join(diag_text(tr, s, stream) for s in found)
    else:
        text = diag_text(tr, step, stream)
    return text if chk.get("ansi") else strip_ansi(text)


def eval_check(chk: dict, tr: dict) -> dict:
    """One deterministic check against one transcript -> {id, kind, tool, result: pass|fail|n/a|info, detail}.
    `informational = true` turns pass / fail into `info`: recorded, not counted."""
    res = _eval_check_raw(chk, tr)
    if chk.get("informational") and res["result"] in ("pass", "fail"):
        res["detail"] = f"({res['result']}) {res['detail']}"
        res["result"] = "info"
    return res


def _eval_check_raw(chk: dict, tr: dict) -> dict:
    tool, kind = tr["tool"], chk["kind"]
    if tr["status"] != "ran":
        return _result(chk, tool, "n/a", tr.get("na_reason") or "tool not run")
    if chk.get("tools") and tool not in chk["tools"]:
        return _result(chk, tool, "n/a", "check does not apply to this tool")
    orig = chk
    chk = resolve_params(chk, tool)
    if chk is None:
        return _result(orig, tool, "n/a", "no entry for this tool")
    needs_step = kind not in _NO_STEP_KINDS
    step = find_step(tr, chk.get("step")) if needs_step and not chk.get("steps") else None
    if needs_step and not chk.get("steps") and step is None:
        return _result(chk, tool, "n/a", f"step '{chk.get('step', 'decisive')}' not run")
    if needs_step and chk.get("if_exit") and step is not None:
        if not _exit_matches(step["exit_code"], chk["if_exit"]):
            return _result(chk, tool, "n/a", f"condition if_exit={chk['if_exit']} not met (exit {step['exit_code']})")

    if kind in ("exit_code", "step_exit"):
        code = step["exit_code"]
        if "not_in" in chk:
            ok, want = code not in chk["not_in"], f"not in {chk['not_in']}"
        else:
            ok, want = _exit_matches(code, chk["expect"]), str(chk["expect"])
        label = "exit" if kind == "exit_code" else f"step '{step['id']}' exit"
        return _result(chk, tool, "pass" if ok else "fail", f"{label} {code}, expected {want}")
    if kind in ("mentions", "absent"):
        text = _text_for(chk, tr, step)
        if text is None:
            return _result(chk, tool, "n/a", "none of the named steps ran")
        m = re.search(chk["pattern"], text, re.MULTILINE | _flags(chk))
        if kind == "mentions":
            return _result(chk, tool, "pass" if m else "fail",
                           f"matched {m.group(0)[:80]!r}" if m else f"no match for /{chk['pattern']}/")
        return _result(chk, tool, "fail" if m else "pass",
                       f"found {m.group(0)[:80]!r}" if m else f"/{chk['pattern']}/ absent")
    if kind == "max_lines":
        text = _text_for(chk, tr, step) or ""
        n = len([ln for ln in text.splitlines() if ln.strip()])
        return _result(chk, tool, "pass" if n <= chk["n"] else "fail", f"{n} diagnostic lines, limit {chk['n']}")
    if kind == "max_line_length":
        text = _text_for(chk, tr, step) or ""
        n = max((len(ln) for ln in text.splitlines()), default=0)
        return _result(chk, tool, "pass" if n <= chk["n"] else "fail", f"longest diagnostic line {n} chars, limit {chk['n']}")
    if kind == "count_lines":
        text = _text_for(chk, tr, step) or ""
        n = len([ln for ln in text.splitlines() if re.search(chk["pattern"], ln, _flags(chk))])
        return _result(chk, tool, "pass" if n <= chk["max"] else "fail",
                       f"{n} lines match /{chk['pattern']}/, limit {chk['max']}")
    if kind == "commands_total_max":
        n = len(counted_steps(tr))
        return _result(chk, tool, "pass" if n <= chk["n"] else "fail", f"{n} commands, limit {chk['n']}")
    if kind == "stdout_max_bytes":
        n = len(step.get("stdout", "").encode("utf-8", "replace"))
        return _result(chk, tool, "pass" if n <= chk["n"] else "fail", f"{n} stdout bytes, limit {chk['n']}")
    if kind == "json_output":
        if chk.get("file"):
            fp = tr.get("_work")
            try:
                data = (Path(fp) / chk["file"]).read_text() if fp else ""
            except OSError:
                return _result(chk, tool, "fail", f"file {chk['file']} not written")
            return _json_result(chk, tool, data)
        return _json_result(chk, tool, diag_text(tr, step))
    if kind in ("artifact_exists", "artifact_absent", "artifact_format"):
        pat = chk.get("glob")
        arts = [a for a in _artifact_files(tr)] if not pat else [
            a for a in tr.get("files_info", []) if fnmatch.fnmatch(a["path"], pat)]
        if kind == "artifact_exists":
            return _result(chk, tool, "pass" if arts else "fail",
                           f"{len(arts)} artifact(s): " + ", ".join(a["path"] for a in arts[:4]) if arts
                           else "no artifact produced")
        if kind == "artifact_absent":
            return _result(chk, tool, "fail" if arts else "pass",
                           f"{len(arts)} artifact(s) left behind" if arts else "no artifact left behind")
        fmts = sorted({a.get("format", "unknown") for a in arts})
        if not arts:
            return _result(chk, tool, "fail", "no artifact to inspect")
        return _result(chk, tool, "pass" if fmts == [chk["format"]] else "fail",
                       f"format {','.join(fmts)}, expected {chk['format']}")
    if kind == "commands_max":
        fa = tr.get("first_artifact")
        if not fa:
            return _result(chk, tool, "fail", "no artifact produced")
        return _result(chk, tool, "pass" if fa["commands"] <= chk["n"] else "fail",
                       f"{fa['commands']} commands to first artifact, limit {chk['n']}")
    if kind == "time_to_artifact_max_s":
        fa = tr.get("first_artifact")
        if not fa:
            return _result(chk, tool, "fail", "no artifact produced")
        return _result(chk, tool, "pass" if fa["wall_s"] <= chk["n"] else "fail",
                       f"{fa['wall_s']:.2f}s to first artifact, limit {chk['n']}s")
    if kind == "no_unexpected_files":
        allowed = chk.get("allowed", [])
        extra = [f for f in tr.get("files_after", []) if f not in tr.get("inputs", [])
                 and not any(fnmatch.fnmatch(f, g) for g in allowed)]
        return _result(chk, tool, "pass" if not extra else "fail",
                       "no unexpected files" if not extra else "unexpected: " + ", ".join(extra[:6]))
    raise ScenarioError(f"unhandled check kind {kind}")


def _json_result(chk: dict, tool: str, text: str) -> dict:
    text = strip_ansi(text).strip()
    if not text:
        return _result(chk, tool, "fail", "no output to parse")
    try:
        json.loads(text)
        return _result(chk, tool, "pass", "whole output parses as JSON")
    except ValueError:
        pass
    for ln in text.splitlines():
        try:
            json.loads(ln)
            return _result(chk, tool, "pass", "a line parses as JSON")
        except ValueError:
            continue
    return _result(chk, tool, "fail", "output is not JSON")


def evaluate_checks(scn: dict, tr: dict) -> list[dict]:
    return [eval_check(c, tr) for c in scn.get("checks", [])]


# --------------------------------------------------------------------------------------------------------
# execution
# --------------------------------------------------------------------------------------------------------
def tool_env(bin_dir: Path, work: Path) -> dict:
    env = dict(os.environ)
    path = [str(bin_dir)] + [p for p in env.get("PATH", "").split(":") if p]
    emcc = "/opt/emsdk/upstream/emscripten"
    if os.path.isdir(emcc) and emcc not in path:
        path.append(emcc)
    env["PATH"] = ":".join(path)
    env["LC_ALL"] = "C"
    env["TERM"] = "dumb"
    env["PYTHONDONTWRITEBYTECODE"] = "1"
    env.pop("NO_COLOR", None)
    return env


def expand(cmd: str) -> str:
    return cmd.replace("{hosts}", str(DEVX_DIR / "hosts"))


def run_command(cmd: str, cwd: Path, env: dict) -> dict:
    t0 = time.monotonic()
    try:
        p = subprocess.run(["bash", "-c", "ulimit -c 0; " + expand(cmd)], cwd=cwd, env=env,
                           capture_output=True, timeout=STEP_TIMEOUT_S)
        code, out, err = p.returncode, p.stdout, p.stderr
    except subprocess.TimeoutExpired as e:
        code, out, err = 124, e.stdout or b"", (e.stderr or b"") + b"\n[suite: step timed out]"
    wall = time.monotonic() - t0
    if code < 0:                  # bash exec'd the last command and it died on a signal: report as a shell does
        code = 128 - code
    return {"cmd": cmd, "exit_code": code, "wall_s": round(wall, 3),
            "stdout": out.decode("utf-8", "replace"), "stderr": err.decode("utf-8", "replace")}


def list_files(work: Path) -> list[str]:
    out = []
    for p in sorted(work.rglob("*")):
        if p.is_file():
            out.append(str(p.relative_to(work)))
    return out


def artifact_info(work: Path, globs: list[str]) -> list[dict]:
    seen, out = set(), []
    for g in globs:
        for p in sorted(globmod.glob(str(work / g), recursive=True)):
            rel = str(Path(p).relative_to(work))
            if rel in seen or not Path(p).is_file() or Path(p).stat().st_size == 0:
                continue
            seen.add(rel)
            data = Path(p).read_bytes()
            out.append({"path": rel, "bytes": len(data), "sha256": sha256_bytes(data),
                        "format": _magic_format(rel, data[:64])})
    return out


def run_tool(scn: dict, tool: str, out_dir: Path, bin_dir: Path) -> dict:
    """Run every step of one (scenario, tool) in a fresh work dir; apply the checks; write the transcript."""
    tr = new_transcript(scn, tool)
    cfg = tool_config(scn, tool)
    base = out_dir / scn["id"] / tool
    work = base / "work"
    if base.exists():
        shutil.rmtree(base)
    work.mkdir(parents=True)
    if tr["status"] == "ran":
        for f in cfg.get("files", []):
            shutil.copy2(Path(scn["_dir"]) / f, work / Path(f).name)
            tr["inputs"].append(Path(f).name)
        env = tool_env(bin_dir, work)
        elapsed = 0.0
        for s in cfg.get("steps", []):
            role = "suite" if s.get("suite") else "user"     # suite steps are not user commands: never counted
            r = run_command(s["cmd"], work, env)
            r.update({"id": s["id"], "role": role, "decisive": bool(s.get("decisive", False))})
            tr["steps"].append(r)
            if role == "user":
                elapsed += r["wall_s"]
                if tr["first_artifact"] is None:
                    arts = artifact_info(work, cfg.get("artifacts", []))
                    if arts:
                        tr["first_artifact"] = {
                            "step_id": s["id"], "commands": len(counted_steps(tr)), "wall_s": round(elapsed, 3),
                            "artifact": arts[0]["path"]}
        tr["artifacts"] = artifact_info(work, cfg.get("artifacts", []))
        tr["files_after"] = list_files(work)
        tr["files_info"] = artifact_info(work, ["**/*"])
        tr["_work"] = str(work)
    tr["checks"] = evaluate_checks(scn, tr)
    tr.pop("files_info", None)
    work_path = tr.pop("_work", None)
    ser = serialise(tr)
    (base / "transcript.json").write_text(json.dumps(ser, indent=1) + "\n")
    (base / "transcript.txt").write_text(render_text(tr))
    if work_path:
        tr["_work"] = work_path
    return tr


def build_pdlang(scratch: Path) -> Path:
    target = Path(os.environ.get("CARGO_TARGET_DIR") or scratch / "target")
    env = dict(os.environ, CARGO_TARGET_DIR=str(target))
    r = subprocess.run(["cargo", "build", "--manifest-path", str(REPO_ROOT / "Cargo.toml")],
                       env=env, capture_output=True, text=True)
    if r.returncode != 0:
        raise SystemExit("cargo build failed:\n" + r.stdout[-2000:] + r.stderr[-4000:])
    return target / "debug" / "pdlang"


def probe_versions(bin_dir: Path) -> dict:
    env = tool_env(bin_dir, bin_dir)
    out = {}
    for name, cmd in (("pdlang", "pdlang --version"), ("hvcc", "echo hvcc $(hvcc --version)"),
                      ("clang", "clang --version | head -1"), ("cc", "cc --version | head -1")):
        r = run_command(cmd, bin_dir, env)
        text = (r["stdout"] + r["stderr"]).strip()
        out[name] = text.splitlines()[0] if text else "?"
    out["git_head"] = "unknown"
    out["image"] = os.environ.get("PDLANG_IMAGE", "unknown")
    return out


def cmd_run(args) -> int:
    scratch = Path(os.environ.get("SCRATCH_DIR", "/tmp/pdlang_ci_scratch"))
    if os.environ.get("PDLANG_CONTAINER") != "1":
        # Host stage: the worktree's .git points outside the container's mounts, so git facts are read here
        # and handed in as arguments.
        argv = list(sys.argv[1:])
        if "--git-head" not in argv:
            head = subprocess.run(["git", "-C", str(REPO_ROOT), "rev-parse", "HEAD"], stdout=subprocess.PIPE,
                                  universal_newlines=True).stdout.strip() or "unknown"
            dirty = subprocess.run(["git", "-C", str(REPO_ROOT), "status", "--porcelain", "--", "devx", "src", "Cargo.toml", "Cargo.lock"],
                                   stdout=subprocess.PIPE, universal_newlines=True).stdout.strip()
            argv += ["--git-head", head, "--git-dirty", "1" if dirty else "0"]
        script = REPO_ROOT / "ci" / "container.sh"
        os.execvp("bash", ["bash", str(script), "run", "python3", str(Path(__file__).resolve())] + argv)
    run_id = args.run_id or time.strftime("%Y%m%d-%H%M%S")
    out_dir = Path(args.out) if args.out else scratch / "devx-run" / run_id
    out_dir.mkdir(parents=True, exist_ok=True)
    bin_dir = out_dir / "bin"
    bin_dir.mkdir(exist_ok=True)
    pdlang = Path(args.pdlang) if args.pdlang else (None if args.no_build else build_pdlang(scratch))
    if pdlang is None:
        pdlang = Path(os.environ.get("CARGO_TARGET_DIR") or scratch / "target") / "debug" / "pdlang"
    for name, src in (("pdlang", pdlang),):
        link = bin_dir / name
        if link.exists() or link.is_symlink():
            link.unlink()
        link.symlink_to(src)
    shim = bin_dir / "hvcc"
    shutil.copy2(DEVX_DIR / "tools" / "hvcc", shim)
    shim.chmod(0o755)
    scenarios = discover(DEVX_DIR / "scenarios", args.only)
    if not scenarios:
        print("no scenarios matched", file=sys.stderr)
        return 2
    tools = args.tools.split(",") if args.tools else None
    results = []
    for scn in scenarios:
        for tool in scn["compare"]:
            if tools and tool not in tools:
                continue
            print(f"[devx] {scn['id']} / {tool}", flush=True)
            results.append(run_tool(scn, tool, out_dir, bin_dir))
    versions = probe_versions(bin_dir)
    versions["git_head"] = args.git_head or versions.get("git_head", "unknown")
    versions["devx_or_project_dirty"] = args.git_dirty == "1"
    meta = {"run_id": run_id, "versions": versions, "scenarios": [s["id"] for s in scenarios],
            "started": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())}
    (out_dir / "run.json").write_text(json.dumps(meta, indent=1) + "\n")
    print(f"[devx] wrote {out_dir}")
    if not args.no_report:
        write_report(out_dir, out_dir / "report")
    return 0


# --------------------------------------------------------------------------------------------------------
# report
# --------------------------------------------------------------------------------------------------------
def load_run(out_dir: Path) -> tuple[dict, list[dict]]:
    meta = json.loads((out_dir / "run.json").read_text())
    trs = []
    for p in sorted(out_dir.glob("*/*/transcript.json")):
        trs.append(json.loads(p.read_text()))
    return meta, trs


def summarise_tool(tr: dict) -> dict:
    checks = tr["checks"]
    counts = {k: sum(1 for c in checks if c["result"] == k) for k in ("pass", "fail", "n/a")}
    steps = [s for s in tr["steps"] if s.get("role", "user") == "user"]
    return {
        "status": tr["status"], "na_reason": tr.get("na_reason"), "checks": counts,
        "commands": len(steps), "exit_codes": {s["id"]: s["exit_code"] for s in tr["steps"]},
        "command_time_s": round(sum(s["wall_s"] for s in steps), 2),
        "first_artifact": tr.get("first_artifact"),
    }


def first_diag_line(tr: dict) -> str:
    from_step = decisive_step(tr)
    if not from_step:
        return ""
    text = strip_ansi(diag_text(tr, from_step))
    for ln in text.splitlines():
        if ln.strip():
            return ln.strip()[:220]
    return ""


def build_report(meta: dict, trs: list[dict], scenarios: dict[str, dict]) -> dict:
    rows = []
    for tr in trs:
        scn = scenarios.get(tr["scenario"], {})
        entry = {
            "scenario": tr["scenario"], "tool": tr["tool"], "summary": summarise_tool(tr),
            "checks": tr["checks"],
            "judged": {d: "pending (judge)" for d in scn.get("judged", [])} if tr["status"] == "ran"
            else {d: "N/A" for d in scn.get("judged", [])},
        }
        if tr["status"] == "ran":
            entry["decisive_first_line"] = first_diag_line(tr)
        rows.append(entry)
    return {"suite": "devx-v0", "meta": meta, "judged_status": "pending (judge): scored by the separate DevX judge",
            "rows": rows}


def _tool_cell(row: dict) -> str:
    s = row["summary"]
    if s["status"] != "ran":
        return "N/A"
    c = s["checks"]
    return f"{c['pass']} pass / {c['fail']} fail" + (f" / {c['n/a']} n/a" if c["n/a"] else "")


def render_markdown(report: dict, scenarios: dict[str, dict], observed: str = "") -> str:
    m = report["meta"]
    v = m.get("versions", {})
    L = ["# DevX suite v0: deterministic baseline" if m["run_id"] == "baseline"
         else f"# DevX suite v0: deterministic results (run `{m['run_id']}`)", "",
         f"Run `{m['run_id']}`; pdlang tip `{v.get('git_head', '?')}`; {v.get('pdlang', '?')}; {v.get('hvcc', '?')}; "
         f"{v.get('clang', '?')}; image `{v.get('image', '?')}`.", "",
         "Judged dimensions are **pending (judge)**: the separate DevX judge scores them. Nothing below is a judged score. "
         "Pd vanilla is **N/A (not installed)**. clang is a convention reference run on an analogous "
         "C task, not a patch compiler.", "",
         "## Deterministic results per scenario and tool", "",
         "| Scenario | pdlang | hvcc | clang (reference) | Pd vanilla |", "|---|---|---|---|---|"]
    by_scn: dict[str, dict[str, dict]] = {}
    for r in report["rows"]:
        by_scn.setdefault(r["scenario"], {})[r["tool"]] = r
    for sid in sorted(by_scn):
        cells = []
        for t in ("pdlang", "hvcc", "clang", "pd-vanilla"):
            r = by_scn[sid].get(t)
            cells.append(_tool_cell(r) if r else "-")
        L.append(f"| {sid} | " + " | ".join(cells) + " |")
    L += ["", "Cell = deterministic checks passed / failed (/ not applicable). A failed check is a finding, not a test failure.", ""]
    for sid in sorted(by_scn):
        scn = scenarios.get(sid, {})
        L += [f"### {sid}", "", f"Persona {scn.get('persona', '?')}. {scn.get('title', '')}", ""]
        L += ["| Check | " + " | ".join(t for t in ("pdlang", "hvcc", "clang") if t in by_scn[sid]) + " |",
              "|---|" + "---|" * len([t for t in ("pdlang", "hvcc", "clang") if t in by_scn[sid]])]
        ids = []
        for r in by_scn[sid].values():
            for c in r["checks"]:
                if c["id"] not in ids:
                    ids.append(c["id"])
        for cid in ids:
            cells = []
            for t in ("pdlang", "hvcc", "clang"):
                if t not in by_scn[sid]:
                    continue
                c = next((x for x in by_scn[sid][t]["checks"] if x["id"] == cid), None)
                cells.append(c["result"] if c else "-")
            L.append(f"| {cid} | " + " | ".join(cells) + " |")
        L.append("")
        s_line = []
        for t in ("pdlang", "hvcc", "clang"):
            r = by_scn[sid].get(t)
            if r and r["summary"]["status"] == "ran":
                fa = r["summary"]["first_artifact"]
                s_line.append(f"{t}: {r['summary']['commands']} commands, " + (
                    f"first artifact after command {fa['commands']} ({fa['wall_s']:.2f}s)" if fa else "no artifact"))
        L += ["; ".join(s_line), ""]
        judged = scn.get("judged", [])
        if judged:
            L += ["Judged dimensions: " + ", ".join(f"{d} = pending (judge)" for d in judged), ""]
    if observed:
        L += [observed.rstrip(), ""]
    return "\n".join(L) + "\n"


def write_report(out_dir: Path, dest: Path, observed_file: Path | None = None) -> None:
    meta, trs = load_run(out_dir)
    scenarios = {s["id"]: s for s in discover(DEVX_DIR / "scenarios")}
    report = build_report(meta, trs, scenarios)
    dest.parent.mkdir(parents=True, exist_ok=True)
    stem = dest
    Path(f"{stem}.json").write_text(json.dumps(report, indent=1) + "\n")
    observed = observed_file.read_text() if observed_file and observed_file.exists() else ""
    Path(f"{stem}.md").write_text(render_markdown(report, scenarios, observed))
    print(f"[devx] wrote {stem}.json and {stem}.md")


def cmd_report(args) -> int:
    write_report(Path(args.run_dir), Path(args.dest),
                 Path(args.observed) if args.observed else None)
    if args.publish:
        pub = Path(args.publish)
        for p in sorted(Path(args.run_dir).glob("*/*/transcript.*")):
            rel = p.relative_to(args.run_dir)
            dst = pub / rel
            dst.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(p, dst)
        print(f"[devx] published transcripts to {pub}")
    return 0


# --------------------------------------------------------------------------------------------------------
# blind labels, redaction, judge packets, aggregation
# --------------------------------------------------------------------------------------------------------
# What identifies a tool in its own output. The name is redacted; the comparison itself is not.
IDENTITY_PATTERNS = {
    "pdlang": [r"pdlang", r"PDLANG"],
    "hvcc": [r"hvcc", r"HVCC", r"Heavy", r"heavy"],
    "clang": [r"clang(?:-\d+)?", r"Clang"],
    "pd-vanilla": [r"Pure Data", r"puredata"],
}
LABELS = "ABCDEFGH"


def assign_labels(scenario_id: str, tools: list[str], seed: str = "devx") -> dict[str, str]:
    """Blind labels: a deterministic, seed-dependent order, so a tool is not always 'Tool A'."""
    order = sorted(tools, key=lambda t: hashlib.sha256(f"{seed}:{scenario_id}:{t}".encode()).hexdigest())
    return {t: f"tool-{LABELS[i]}" for i, t in enumerate(order)}


def normalise_paths(text: str, mapping: dict[str, str]) -> str:
    for src in sorted(mapping, key=len, reverse=True):
        if src:
            text = text.replace(src, mapping[src])
    return text


def host_path_map(env_names: dict[str, str]) -> dict[str, str]:
    """Each named environment variable's path, and its symlink-resolved spelling, -> its placeholder (unset: none)."""
    out = {}
    for var, placeholder in env_names.items():
        v = os.environ.get(var, "").rstrip("/")
        if v:
            out[v] = placeholder
            out[os.path.realpath(v)] = placeholder
    return out


def redact(text: str, labels: dict[str, str], path_map: dict[str, str] | None = None) -> str:
    """Replace every tool's identifying names by its blind label, and machine-specific paths by placeholders."""
    if path_map:
        text = normalise_paths(text, path_map)
    for tool, label in labels.items():
        for pat in IDENTITY_PATTERNS.get(tool, [re.escape(tool)]):
            text = re.sub(pat, label, text)
    return text


def judge_packet(tr_by_tool: dict[str, dict], scn: dict, labels: dict[str, str], path_map: dict[str, str]) -> dict:
    """What the judge sees for one scenario: task, persona, ground truth, blinded transcripts. No tool names."""
    tools = {}
    for tool, tr in tr_by_tool.items():
        if tr["status"] != "ran":
            continue
        tools[labels[tool]] = redact(render_text(tr), labels, path_map)
    truth = {k: redact(v, labels, path_map) if isinstance(v, str) else v for k, v in scn.get("ground_truth", {}).items()}
    return {"scenario_id": scn["id"], "persona": scn["persona"], "task": redact(scn["task"].strip(), labels, path_map),
            "ground_truth": truth, "judged_dimensions": scn.get("judged", []), "tools": tools}


def cmd_judge_packet(args) -> int:
    run_dir, out = Path(args.run_dir), Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    scenarios = {s["id"]: s for s in discover(DEVX_DIR / "scenarios")}
    _, trs = load_run(run_dir)
    by_scn: dict[str, dict[str, dict]] = {}
    for tr in trs:
        by_scn.setdefault(tr["scenario"], {})[tr["tool"]] = tr
    path_map = {**host_path_map({"HOME": "$HOME", "PDLANG_HVCC_SRC": "$TOOLSRC"}),
                str(REPO_ROOT): "$REPO", str(run_dir): "$RUN", os.environ.get("SCRATCH_DIR", ""): "$SCRATCH",
                "/opt/hvcc-venv": "$VENV"}
    key = {}
    for sid, tr_by_tool in sorted(by_scn.items()):
        scn = scenarios[sid]
        labels = assign_labels(sid, [t for t, tr in tr_by_tool.items() if tr["status"] == "ran"], args.seed)
        path_map_s = dict(path_map)
        for tool in tr_by_tool:
            path_map_s[str(run_dir / sid / tool / "work")] = "$WORK"
        pk = judge_packet(tr_by_tool, scn, labels, path_map_s)
        (out / f"{sid}.json").write_text(json.dumps(pk, indent=1) + "\n")
        key[sid] = labels
    (out / "LABEL-KEY.json").write_text(json.dumps(key, indent=1) + "\n")
    print(f"[devx] wrote {len(by_scn)} packets and LABEL-KEY.json (do NOT give the key to the judge) to {out}")
    return 0


def aggregate_samples(samples: list[dict], spread_limit: int = 1) -> dict:
    """samples: [{"tools": {label: {"scores": {dim: {"score": int}}}}}, ...] (one per judge sample, same scenario).
    -> {label: {dim: {"median": m, "spread": s, "flag": bool, "scores": [..]}}}"""
    out: dict[str, dict] = {}
    for smp in samples:
        for label, body in smp.get("tools", {}).items():
            for dim, val in body.get("scores", {}).items():
                score = val["score"] if isinstance(val, dict) else val
                if score is None:
                    continue
                out.setdefault(label, {}).setdefault(dim, {"scores": []})["scores"].append(score)
    for label, dims in out.items():
        for dim, d in dims.items():
            d["median"] = statistics.median(d["scores"])
            d["spread"] = max(d["scores"]) - min(d["scores"])
            d["flag"] = d["spread"] > spread_limit
    return out


def calibration_deviation(judge: dict, reference: dict, limit: int = 1) -> list[dict]:
    """judge / reference: {cal_id: {dim: score}}. Every dimension where |judge - reference| > limit."""
    flags = []
    for cal_id, dims in reference.items():
        for dim, ref in dims.items():
            got = judge.get(cal_id, {}).get(dim)
            if got is None:
                flags.append({"cal": cal_id, "dim": dim, "reason": "not scored"})
            elif abs(got - ref) > limit:
                flags.append({"cal": cal_id, "dim": dim, "judge": got, "reference": ref})
    return flags


CAL_IDS = ("CAL-1", "CAL-2", "CAL-3")
IMPACT_LEVELS = ("high", "medium", "low")


def _squash(text: str) -> str:
    return " ".join(text.split())


def validate_sample(sample: dict, packet: dict | None = None) -> list[str]:
    """Structural rules of judge_prompt.md. With the scenario packet, also: the dimensions are exactly the packet's
    judged_dimensions and every evidence quote occurs verbatim (whitespace collapsed) in that tool's transcript."""
    errs: list[str] = []
    for key in ("scenario_id", "tools", "calibration"):
        if key not in sample:
            errs.append(f"missing '{key}'")
    if errs:
        return errs
    for cid in CAL_IDS:
        if cid not in sample["calibration"]:
            errs.append(f"calibration lacks {cid}")
    if not sample["tools"]:
        errs.append("no tools scored")
    for label, body in sample["tools"].items():
        scores = body.get("scores", {})
        if packet is not None and set(scores) != set(packet["judged_dimensions"]):
            errs.append(f"{label}: dimensions {sorted(scores)} != judged {sorted(packet['judged_dimensions'])}")
        transcript = _squash(packet["tools"].get(label, "")) if packet is not None else None
        if packet is not None and label not in packet["tools"]:
            errs.append(f"{label}: not a tool of this packet")
        for dim, val in scores.items():
            score = val.get("score") if isinstance(val, dict) else None
            if score is None:
                continue
            if not isinstance(score, int) or isinstance(score, bool) or not 1 <= score <= 5:
                errs.append(f"{label}/{dim}: score {score!r} is not an integer 1..5")
                continue
            quotes = [q for q in val.get("evidence", []) if isinstance(q, str) and q.strip()]
            if not quotes:
                errs.append(f"{label}/{dim}: a score needs at least one evidence quote")
            elif transcript is not None:
                for q in quotes:
                    if _squash(q) not in transcript:
                        errs.append(f"{label}/{dim}: evidence not verbatim in the transcript: {q[:60]!r}")
        ov = body.get("overall")
        if not isinstance(ov, int) or isinstance(ov, bool) or not 1 <= ov <= 5:
            errs.append(f"{label}: overall {ov!r} is not an integer 1..5")
        sug = body.get("suggestions", [])
        if len(sug) > 3:
            errs.append(f"{label}: more than three suggestions")
        for s in sug:
            if s.get("impact") not in IMPACT_LEVELS or s.get("effort") not in IMPACT_LEVELS:
                errs.append(f"{label}: suggestion impact / effort must be high|medium|low")
    return errs


def cmd_aggregate(args) -> int:
    files = sorted(Path(args.samples).glob("*.json"))
    packets: dict[str, dict] = {}
    if args.packets:
        for p in Path(args.packets).glob("*.json"):
            if p.name != "LABEL-KEY.json":
                packets[p.stem] = json.loads(p.read_text())
    samples, rejected = [], []
    for p in files:
        s = json.loads(p.read_text())
        errs = validate_sample(s, packets.get(s.get("scenario_id", "")))
        if errs:
            rejected.append({"file": p.name, "errors": errs})
        else:
            samples.append(s)
    by_scn: dict[str, list[dict]] = {}
    for s in samples:
        by_scn.setdefault(s["scenario_id"], []).append(s)
    result = {sid: aggregate_samples(v) for sid, v in by_scn.items()}
    cal_flags = []
    ref_path = DEVX_DIR / "judge" / "calibration" / "reference-scores.json"
    if ref_path.exists():
        ref = json.loads(ref_path.read_text())["scores"]
        for s in samples:
            for f in calibration_deviation(s["calibration"], ref):
                cal_flags.append(dict(f, scenario=s["scenario_id"], sample=s.get("sample")))
    out = {"scenarios": result, "calibration_flags": cal_flags, "rejected_samples": rejected,
           "samples_per_scenario": {k: len(v) for k, v in by_scn.items()},
           "calibration_reference": "provisional: maintainer to confirm"}
    print(json.dumps(out, indent=1))
    return 0


def cmd_calibration(args) -> int:
    """Write devx/judge/calibration/CAL-N.txt: the blinded transcripts named in sources.json, with the task and ground truth."""
    run_dir, out = Path(args.run_dir), Path(args.out)
    srcs = json.loads((DEVX_DIR / "judge" / "calibration" / "sources.json").read_text())["sources"]
    scenarios = {s["id"]: s for s in discover(DEVX_DIR / "scenarios")}
    out.mkdir(parents=True, exist_ok=True)
    for cid, src in sorted(srcs.items()):
        tr = json.loads((run_dir / src["scenario"] / src["tool"] / "transcript.json").read_text())
        scn = scenarios[src["scenario"]]
        if src.get("steps"):                       # keep only the named steps (a calibration shows one task)
            tr["steps"] = [s for s in tr["steps"] if s["id"] in src["steps"]]
            if tr.get("first_artifact") and tr["first_artifact"]["step_id"] not in src["steps"]:
                tr["first_artifact"] = None
        if src.get("task"):
            tr["task"] = src["task"]
        labels = {src["tool"]: "tool-X"}
        path_map = {**host_path_map({"HOME": "$HOME"}),
                    str(run_dir / src["scenario"] / src["tool"] / "work"): "$WORK", str(run_dir): "$RUN"}
        body = redact(render_text(tr), labels, path_map)
        head = [f"# CALIBRATION {cid}", f"# persona: {scn['persona']}", f"# judged dimensions: {', '.join(src['dims'])}",
                "# ground truth:"] + [f"#   {k}: {v}" for k, v in scn.get("ground_truth", {}).items()
                                      if k in ("file", "object", "pd_location", "location", "cause", "fix")]
        (out / f"{cid}.txt").write_text("\n".join(head) + "\n\n" + body)
    print(f"[devx] wrote {len(srcs)} calibration transcripts to {out}")
    return 0


# --------------------------------------------------------------------------------------------------------
def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("run", help="run scenarios (re-executes inside the pinned container)")
    r.add_argument("--only", nargs="*", help="scenario ids or id prefixes (A01 C02 ...)")
    r.add_argument("--tools", help="comma list, e.g. pdlang,hvcc")
    r.add_argument("--out", help="output dir (default $SCRATCH_DIR/devx-run/<run-id>)")
    r.add_argument("--run-id")
    r.add_argument("--pdlang", help="use this pdlang binary instead of building one")
    r.add_argument("--no-build", action="store_true", help="do not cargo build; use $CARGO_TARGET_DIR/debug/pdlang")
    r.add_argument("--no-report", action="store_true")
    r.add_argument("--git-head", help=argparse.SUPPRESS)
    r.add_argument("--git-dirty", default="0", help=argparse.SUPPRESS)
    r.set_defaults(fn=cmd_run)
    rp = sub.add_parser("report", help="build DEVX-<name>.json/.md from a run dir")
    rp.add_argument("run_dir")
    rp.add_argument("dest", help="path stem, e.g. <out>/DEVX-baseline")
    rp.add_argument("--observed", help="markdown file appended as the 'Observed today' section")
    rp.add_argument("--publish", help="copy transcript.json/.txt of every (scenario, tool) here")
    rp.set_defaults(fn=cmd_report)
    jp = sub.add_parser("judge-packet", help="blinded packets for the DevX judge")
    jp.add_argument("run_dir")
    jp.add_argument("out")
    jp.add_argument("--seed", default="devx")
    jp.set_defaults(fn=cmd_judge_packet)
    ag = sub.add_parser("aggregate", help="median / spread over the judge's samples")
    ag.add_argument("samples", help="dir of judge sample JSON files")
    ag.add_argument("--packets", help="dir of the packets the judge saw (enables the verbatim-evidence check)")
    ag.set_defaults(fn=cmd_aggregate)
    cp = sub.add_parser("calibration", help="(re)write devx/judge/calibration/CAL-*.txt from a run dir")
    cp.add_argument("run_dir")
    cp.add_argument("out")
    cp.set_defaults(fn=cmd_calibration)
    args = ap.parse_args(argv)
    return args.fn(args)


if __name__ == "__main__":
    sys.exit(main())
