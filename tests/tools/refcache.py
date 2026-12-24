#!/usr/bin/env python3
"""Content-addressed store of hvcc reference artifacts.

hvcc's references (hvcc codegen, gcc build + render, emcc build + wasmtime render) depend only on pinned
inputs: hvcc, gcc, emcc and the harness. This module stores what the harness READS from an hvcc build
under a key that holds everything the build depends on, so a later run with an identical key reuses it.
A hit must hand a caller byte-identical inputs to a miss.

Routes through the store: the sweep route (`harness.render_n`, `emcc_oracle.render_n_emcc`, `harness.gen_info`),
the control route (`control_vectors.hvcc_ctl_ref`), the param route (`param_vectors.hvcc_param_ref`,
`hvcc_desc_ref`), the midi route (`midi_vectors.hvcc_midi_ref`), the FascinationMachine report
(`fm_report.hvcc_probe_ref`, plus the param route for its parity row) and the OWL patch library report
(`plib/plib_report.probe_ref`). `midi_vectors.py --verbatim` builds fresh: it needs hvcc's C directory.

MODES (one internal env var, no public flag):
    PDLANG_REFCACHE=on      (default) read; a miss builds and writes the entry
    PDLANG_REFCACHE=off     never touch the store: every build runs fresh
    PDLANG_REFCACHE=verify  always rebuild and require the result to equal the stored entry byte for
                            byte; a difference is a FAILURE (RefCacheMismatch, names the key), never an
                            overwrite. A key with no entry yet is built and written like `on`.
The store is `$PDLANG_REFCACHE_DIR` (no default), mounted read-write into the build container by
ci/container.sh. An unset PDLANG_REFCACHE_DIR, a missing / unwritable dir, or no `$PDLANG_IMAGE_ID` (the run did
not go through ci/container.sh, so the toolchain identity is unknown), behaves as `off` with ONE warning.

KEY: sha256 of the canonical JSON of {kind, caller inputs, base}. `base` = schema, container image ID,
hvcc checkout tree sha256 (+ commit when readable), this file's sha256. Callers add the `.pd` closure
(`pd_inputs`), geometry, seed pin, build index, and the sha of every harness / driver file or function
that generates, builds or runs hvcc for their route.

ENTRY: `<dir>/entries/<key>/` = the artifact files + `manifest.json` (key inputs, size and sha256 of each
artifact, creation time), written under `<dir>/tmp/` and renamed into place (atomic: concurrent runs
share the store). Reading re-checks every size and sha256; a damaged entry is reported
(`corrupt`), discarded and rebuilt in `on`, and a failure in `verify`.

NOT CACHED: failures (an hvcc / gcc / emcc / wasmtime error raises to the caller), a build whose result
is a random draw (hvcc `random` with no pinned seed: `cRandom_init` in the generated C) -> `bypass`, and
every build whose caller's inputs say `"build": N` with N >= 1: a stored build is ONE sample, a
repeated build (a stability run, `harness.py --n K`, `emcc_oracle.py --n K`) must be fresh -> `bypass`, never
read, never written, in every mode.

STATS: when `$PDLANG_REFCACHE_STATS` names a file, every event appends one line `<event> <kind>` (O_APPEND,
atomic per line, safe across the sweep's worker processes); `python3 tests/tools/refcache.py summary <file>`
prints the one summary line ci/run.sh shows at the end of a run.
"""

import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import threading
import time
import uuid
from pathlib import Path

sys.dont_write_bytecode = True

HARNESS_DIR = Path(__file__).resolve().parent
SCHEMA = 1
MODES = ("on", "off", "verify")
EVENTS = ("hit", "miss", "write", "verified", "mismatch", "corrupt", "bypass")
SKIP_DIRS = {".git", "__pycache__", ".tox", ".mypy_cache", ".pytest_cache"}
ARTIFACT_RE = re.compile(r"^[A-Za-z0-9_.+-]+$")


class RefCacheMismatch(RuntimeError):
    """verify mode: a regenerated reference differs from the stored entry (names the key)."""


_lock = threading.Lock()
_counts = {}
_warned = set()
_memo = {}


# --- environment ------------------------------------------------------------------
def _warn(msg):
    with _lock:
        if msg in _warned:
            return
        _warned.add(msg)
    print(f"refcache: warning: {msg}", file=sys.stderr, flush=True)


def requested_mode():
    m = os.environ.get("PDLANG_REFCACHE", "on").strip().lower() or "on"
    if m not in MODES:
        _warn(f"PDLANG_REFCACHE={m!r} is not one of on|off|verify: behaving as off")
        return "off"
    return m


def cache_dir():
    """$PDLANG_REFCACHE_DIR as a Path, or None when it is unset (status() then behaves as off)."""
    d = os.environ.get("PDLANG_REFCACHE_DIR", "")
    return Path(d) if d else None


def store_dir():
    """cache_dir(), exiting with a message naming PDLANG_REFCACHE_DIR when it is unset."""
    return cache_dir() or sys.exit("refcache: set PDLANG_REFCACHE_DIR (the hvcc reference store)")


def image_id():
    return os.environ.get("PDLANG_IMAGE_ID", "").strip()


def status(warn=True):
    """(effective mode, reason). `reason` is "" when the requested mode is in force."""
    m = requested_mode() if warn else (os.environ.get("PDLANG_REFCACHE", "on").strip().lower() or "on")
    if m not in MODES:
        return "off", f"invalid PDLANG_REFCACHE={m!r}"
    if m == "off":
        return "off", ""
    d = cache_dir()
    if d is None:
        why = "PDLANG_REFCACHE_DIR is not set"
        if warn:
            _warn(why + ": behaving as off")
        return "off", why
    if not (d.is_dir() and os.access(d, os.W_OK | os.X_OK)):
        why = f"cache dir {d} is missing or not writable (not mounted?)"
        if warn:
            _warn(why + ": behaving as off")
        return "off", why
    if not image_id():
        why = "PDLANG_IMAGE_ID is not set (the run did not go through ci/container.sh): toolchain identity unknown"
        if warn:
            _warn(why + ": behaving as off")
        return "off", why
    return m, ""


def active():
    return status()[0]


# --- stats ------------------------------------------------------------------------
def event(name, kind):
    assert name in EVENTS, name
    with _lock:
        _counts[name] = _counts.get(name, 0) + 1
        _counts[(name, kind)] = _counts.get((name, kind), 0) + 1
    path = os.environ.get("PDLANG_REFCACHE_STATS", "")
    if path:
        try:
            fd = os.open(path, os.O_WRONLY | os.O_APPEND | os.O_CREAT, 0o644)
            try:
                os.write(fd, f"{name} {kind}\n".encode())
            finally:
                os.close(fd)
        except OSError:
            pass


def counts():
    """In-process counters (tests)."""
    with _lock:
        return {k: v for k, v in _counts.items() if isinstance(k, str)}


def reset_for_tests():
    with _lock:
        _counts.clear()
        _warned.clear()
        _memo.clear()


def summarise_stats(path):
    tot = {e: 0 for e in EVENTS}
    kinds = {}
    try:
        for ln in Path(path).read_text().splitlines():
            parts = ln.split()
            if len(parts) == 2 and parts[0] in tot:
                tot[parts[0]] += 1
                kinds.setdefault(parts[1], {e: 0 for e in EVENTS})[parts[0]] += 1
    except OSError:
        pass
    return tot, kinds


def summary_line(path):
    tot, _ = summarise_stats(path)
    m, why = status(warn=False)
    req = (os.environ.get("PDLANG_REFCACHE", "on").strip().lower() or "on")
    shown = req if m == req else f"{req}->off"
    line = (f"refcache: mode={shown} dir={cache_dir() or '(unset)'} hits={tot['hit']} misses={tot['miss']} "
            f"writes={tot['write']} verified={tot['verified']} verify_mismatches={tot['mismatch']} "
            f"corrupt={tot['corrupt']} bypass={tot['bypass']}")
    if why and req != "off":
        line += f" ({why})"
    return line


# --- hashing ----------------------------------------------------------------------
def sha_bytes(b):
    return hashlib.sha256(b).hexdigest()


def sha_text(s):
    return sha_bytes(s.encode("utf-8"))


def file_sha(path):
    """sha256 of a file's bytes, read every time (no stat-keyed memo: a same-size rewrite inside one
    timestamp tick would go unseen; these are small files)."""
    return sha_bytes(Path(path).read_bytes())


def tree_sha(root):
    """sha256 over (relative path, content) of every file under `root`, in sorted order, skipping VCS
    metadata and bytecode caches. A symlink hashes its target text."""
    root = str(root)
    h = hashlib.sha256()
    for dirpath, dirnames, filenames in os.walk(root):
        dirnames[:] = sorted(d for d in dirnames if d not in SKIP_DIRS)
        for fn in sorted(filenames):
            if fn.endswith(".pyc"):
                continue
            p = os.path.join(dirpath, fn)
            rel = os.path.relpath(p, root)
            if os.path.islink(p):
                body = ("L:" + os.readlink(p)).encode()
            else:
                with open(p, "rb") as f:
                    body = f.read()
            h.update(sha_text(rel).encode() + b" " + sha_bytes(body).encode() + b"\n")
    return h.hexdigest()


def _git_head(root):
    """Best-effort commit of a git checkout without the git binary ('' when unreadable)."""
    try:
        head = (Path(root) / ".git" / "HEAD").read_text().strip()
        if not head.startswith("ref:"):
            return head
        ref = head.split(None, 1)[1]
        rp = Path(root) / ".git" / ref
        if rp.is_file():
            return rp.read_text().strip()
        for ln in (Path(root) / ".git" / "packed-refs").read_text().splitlines():
            if ln.endswith(" " + ref):
                return ln.split()[0]
    except OSError:
        pass
    return ""


def code_key(fns=(), files=(), consts=None):
    """Key part for the CODE of a route: the source text of every function that generates, builds
    or runs hvcc for it (a docstring edit changes the key too: over-keying costs a rebuild, never a wrong
    hit), the sha256 of every driver / data file it reads, and a digest of its constants (flags, tool paths,
    the hvcc driver script). `files` are keyed by file name."""
    import inspect
    return {"src": [sha_text(inspect.getsource(f)) for f in fns],
            "files": [[Path(p).name, file_sha(p)] for p in files],
            "consts": sha_text(repr(consts))}


def c_has_random(c_dir):
    """True iff hvcc's generated C under `c_dir` bakes a `cRandom_init` (an hvcc `random` / `noise~` object):
    with no pinned Python `random` seed such a build is a random draw, not a function of the key."""
    cpp = Path(c_dir) / "Heavy_heavy.cpp"
    return cpp.is_file() and "cRandom_init" in cpp.read_text(errors="replace")


def hvcc_root():
    """The checkout the hvcc venv python really imports (the authority: the key must follow what runs)."""
    py = os.environ.get("PDLANG_HVCC_PY")
    if not py:
        raise RuntimeError("cannot locate hvcc: PDLANG_HVCC_PY is not set")
    r = subprocess.run([py, "-c", "import hvcc,os;print(os.path.dirname(os.path.dirname(os.path.realpath(hvcc.__file__))))"],
                       capture_output=True, text=True, timeout=120)
    out = r.stdout.strip().splitlines()
    if r.returncode != 0 or not out:
        raise RuntimeError(f"cannot locate hvcc with {py}: {r.stderr.strip()[-300:]}")
    return out[-1]


def base_inputs():
    """The key part shared by every entry (memoised per process)."""
    with _lock:
        v = _memo.get("base")
    if v is None:
        root = hvcc_root()
        v = {"schema": SCHEMA, "image_id": image_id(), "hvcc_tree": tree_sha(root),
             "hvcc_commit": _git_head(root), "refcache_py": file_sha(Path(__file__).resolve())}
        with _lock:
            _memo["base"] = v
    return v


_TOKEN = re.compile(r"[^\s;]+")
_DECLARE = re.compile(r"#X\s+declare\b([^;]*);")


def pd_inputs(pd_path):
    """The .pd and every file hvcc could load for it, as [(path relative to the .pd's directory, sha256)].

    hvcc (pd2hv PdParser) resolves an object name `X` that is not a built-in to `<dir>/X.pd` in the
    directory of the loading file, then in the search directories: the root file's directory and every
    `#X declare -path <rel>` of the root. So: start from the file, take every whitespace / `;` token of
    every loaded file, and load `<dir>/<token>.pd` for each search directory `dir`, until nothing new is
    found (declared paths are resolved against the declaring file AND the root, a harmless widening).
    A token with a `/` is tried as a relative path. Files hvcc ships (libs/) are covered by the hvcc tree
    hash; a sibling .pd that no token names is not part of the key."""
    root = Path(pd_path).resolve()
    base = root.parent
    loaded = {}
    toks = set()
    dirs = [base]

    def load(p):
        data = p.read_bytes()
        loaded[p] = sha_bytes(data)
        s = data.decode("utf-8", "replace")
        toks.update(t for t in _TOKEN.findall(s) if "\0" not in t and len(t) < 200)
        for m in _DECLARE.finditer(s):
            parts = m.group(1).split()
            for i, a in enumerate(parts[:-1]):
                if a == "-path":
                    for d in ((p.parent / parts[i + 1]).resolve(), (base / parts[i + 1]).resolve()):
                        if d.is_dir() and d not in dirs:
                            dirs.append(d)

    load(root)
    changed = True
    while changed:
        changed = False
        for d in list(dirs):
            try:
                names = set(os.listdir(d))
            except OSError:
                continue
            for t in list(toks):
                cand = None
                if "/" in t or ".." in t:
                    try:
                        c = (d / (t + ".pd"))
                        cand = c if c.is_file() else None
                    except OSError:
                        cand = None
                elif (t + ".pd") in names:
                    cand = d / (t + ".pd")
                if cand is not None:
                    cr = cand.resolve()
                    if cr not in loaded and cr.is_file():
                        load(cr)
                        changed = True
    return {"name": root.name,
            "files": sorted([os.path.relpath(p, base), h] for p, h in loaded.items())}


# --- the store --------------------------------------------------------------------
def key_of(inputs):
    return sha_text(json.dumps(inputs, sort_keys=True, separators=(",", ":"), ensure_ascii=True))


def entry_path(key, root=None):
    return Path(root or store_dir()) / "entries" / key


def _read_entry(entry, key):
    """(artifacts {name: bytes}, "") for a valid entry, (None, why) for a damaged one."""
    try:
        man = json.loads((entry / "manifest.json").read_bytes())
        if man.get("schema") != SCHEMA or man.get("key") != key:
            return None, "manifest schema / key does not match"
        arts = {}
        for name, meta in man["artifacts"].items():
            if not ARTIFACT_RE.match(name) or name == "manifest.json":
                return None, f"bad artifact name {name!r}"
            data = (entry / name).read_bytes()
            if len(data) != meta["size"]:
                return None, f"{name}: size {len(data)} != manifest {meta['size']}"
            if sha_bytes(data) != meta["sha256"]:
                return None, f"{name}: sha256 differs from the manifest"
            arts[name] = data
        return arts, ""
    except (OSError, ValueError, KeyError, TypeError, AttributeError) as ex:
        return None, f"unreadable entry: {type(ex).__name__}: {ex}"


def _write_entry(root, key, kind, inputs, arts):
    """Write `arts` to a temp dir and rename it to entries/<key>. True iff THIS call created the entry."""
    root = Path(root)
    tmp_root = root / "tmp"
    tmp_root.mkdir(exist_ok=True)
    (root / "entries").mkdir(exist_ok=True)
    tmp = tmp_root / f"{key}.{os.getpid()}.{uuid.uuid4().hex[:8]}"
    tmp.mkdir()
    try:
        man = {"schema": SCHEMA, "key": key, "kind": kind, "inputs": inputs,
               "created": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
               "created_epoch": int(time.time()), "artifacts": {}}
        for name, data in arts.items():
            if not ARTIFACT_RE.match(name) or name == "manifest.json":
                raise ValueError(f"bad artifact name {name!r}")
            (tmp / name).write_bytes(data)
            man["artifacts"][name] = {"size": len(data), "sha256": sha_bytes(data)}
        (tmp / "manifest.json").write_text(json.dumps(man, indent=1, sort_keys=True))  # last
        try:
            os.rename(tmp, entry_path(key, root))
            return True
        except OSError:
            if entry_path(key, root).is_dir():  # another worker won the race: its entry stays
                shutil.rmtree(tmp, ignore_errors=True)
                return False
            raise
    except BaseException:
        shutil.rmtree(tmp, ignore_errors=True)
        raise


def _discard(root, key):
    entry = entry_path(key, root)
    tmp_root = Path(root) / "tmp"
    tmp_root.mkdir(exist_ok=True)
    try:
        dead = tmp_root / f"dead.{key}.{os.getpid()}.{uuid.uuid4().hex[:8]}"
        os.rename(entry, dead)
        shutil.rmtree(dead, ignore_errors=True)
    except OSError:
        pass  # another worker already replaced or removed it


def _touch(entry):
    """Mark an entry as used (its manifest's mtime), so `gc --older-than-days N` can drop unused ones."""
    try:
        os.utime(entry / "manifest.json", None)
    except OSError:
        pass


BASE_FIELDS = ("schema", "image_id", "hvcc_tree", "hvcc_commit", "refcache_py")


def _entry_info(p):
    """What retention needs to know of one entry directory (reads only): key, kind, the `base` its key was
    made with, last use (the manifest's mtime: written or hit) and size in bytes. A manifest that cannot be
    read gives base None."""
    try:
        used = (p / "manifest.json").stat().st_mtime
    except OSError:
        used = p.stat().st_mtime
    try:
        nbytes = sum(f.stat().st_size for f in p.iterdir() if f.is_file())
    except OSError:
        nbytes = 0
    try:
        man = json.loads((p / "manifest.json").read_bytes())
        base = man["inputs"]["base"]
        if not isinstance(base, dict):
            raise TypeError("base")
        return {"key": p.name, "kind": str(man.get("kind", "?")), "base": base, "used": used, "bytes": nbytes}
    except (OSError, ValueError, KeyError, TypeError, AttributeError):
        return {"key": p.name, "kind": "?", "base": None, "used": used, "bytes": nbytes}


def _same_base(a, b):
    return isinstance(a, dict) and all(a.get(k) == b.get(k) for k in BASE_FIELDS)


def plan_gc(root=None, now=None, older_than_days=None, orphans=False, max_bytes=None, current=None):
    """READ-ONLY retention plan for a store. Returns {"tmp": [dirs], "entries": [(key, reason,
    bytes)], "kept": n, "kept_bytes": b, "total": n, "total_bytes": b}. Reasons, in this order:
      * `orphan`   (with `orphans`): the entry's `base` differs from `current` (default: this process's
                   `base_inputs()`: image, hvcc tree + commit, refcache.py), or its manifest is unreadable.
                   No run with the current toolchain and code can ever hit it.
      * `old`      (with `older_than_days`): not written or hit for that long.
      * `size`     (with `max_bytes`): the least recently used of the rest, until the store fits.
    Temp leftovers of killed writers (older than a day) are always listed."""
    root = Path(root or store_dir())
    now = time.time() if now is None else now
    plan = {"tmp": [], "entries": [], "kept": 0, "kept_bytes": 0, "total": 0, "total_bytes": 0}
    tmp = root / "tmp"
    if tmp.is_dir():
        for p in sorted(tmp.iterdir()):
            try:
                if now - p.stat().st_mtime > 86400:
                    plan["tmp"].append(p)
            except OSError:
                pass
    ent = root / "entries"
    infos = []
    if ent.is_dir():
        for p in sorted(ent.iterdir()):
            try:
                infos.append(_entry_info(p))
            except OSError:
                pass
    if orphans:
        current = current if current is not None else base_inputs()
        if not current.get("image_id"):
            raise RuntimeError("gc --orphans compares with the current toolchain: set PDLANG_IMAGE_ID "
                               "(bash ci/container.sh image-id), or run it through ci/container.sh")
    rest = []
    for e in infos:
        plan["total"] += 1
        plan["total_bytes"] += e["bytes"]
        if orphans and not _same_base(e["base"], current):
            plan["entries"].append((e["key"], "orphan", e["bytes"]))
        elif older_than_days is not None and now - e["used"] > older_than_days * 86400:
            plan["entries"].append((e["key"], "old", e["bytes"]))
        else:
            rest.append(e)
    if max_bytes is not None:
        total = sum(e["bytes"] for e in rest)
        for e in sorted(rest, key=lambda e: (e["used"], e["key"])):
            if total <= max_bytes:
                break
            plan["entries"].append((e["key"], "size", e["bytes"]))
            total -= e["bytes"]
    gone = {k for k, _, _ in plan["entries"]}
    plan["kept"] = sum(1 for e in infos if e["key"] not in gone)
    plan["kept_bytes"] = sum(e["bytes"] for e in infos if e["key"] not in gone)
    return plan


def gc(older_than_days=None, root=None, now=None, orphans=False, max_bytes=None, dry_run=False):
    """Remove temp leftovers of killed writers (older than a day) and, per `plan_gc`, entries that are
    orphaned (`orphans`), unused for `older_than_days`, or over `max_bytes` (least recently used first).
    With `dry_run` nothing is touched (not even a last-used time). -> (temp dirs, entries) removed, or that
    would be removed. Nothing runs this automatically."""
    root = Path(root or store_dir())
    plan = plan_gc(root, now, older_than_days, orphans, max_bytes)
    if not dry_run:
        for p in plan["tmp"]:
            shutil.rmtree(p, ignore_errors=True)
        for key, _, _ in plan["entries"]:
            _discard(root, key)
    return len(plan["tmp"]), len(plan["entries"])


def bases_report(root=None):
    """Entries of the store grouped by the `base` their keys were made with: [(base, current?, entries,
    bytes, {kind: n})], largest first. Read-only. `current` compares with this process's base (needs
    `$PDLANG_IMAGE_ID` and the hvcc venv; None when it cannot be computed)."""
    root = Path(root or store_dir())
    try:
        cur = base_inputs()
    except Exception:  # noqa: BLE001
        cur = None
    groups = {}
    ent = root / "entries"
    for p in (sorted(ent.iterdir()) if ent.is_dir() else []):
        try:
            e = _entry_info(p)
        except OSError:
            continue
        sig = json.dumps(e["base"], sort_keys=True) if e["base"] is not None else "null"
        g = groups.setdefault(sig, {"base": e["base"], "n": 0, "bytes": 0, "kinds": {}})
        g["n"] += 1
        g["bytes"] += e["bytes"]
        g["kinds"][e["kind"]] = g["kinds"].get(e["kind"], 0) + 1
    out = [(g["base"], (None if cur is None else _same_base(g["base"], cur)), g["n"], g["bytes"], g["kinds"])
           for g in groups.values()]
    return sorted(out, key=lambda t: -t[3])


def _first_diff(a, b):
    n = min(len(a), len(b))
    for i in range(n):
        if a[i] != b[i]:
            return i
    return n if len(a) != len(b) else -1


def build_index_of(inputs):
    """The build index a caller put in its inputs (`"build": N`), 0 when it has none."""
    b = inputs.get("build") if isinstance(inputs, dict) else None
    return b if isinstance(b, int) and not isinstance(b, bool) else 0


def lookup_or_build(kind, inputs, build):
    """-> {artifact name: bytes}. `build()` -> (artifacts, cacheable): it runs the real hvcc build (and
    raises on failure; nothing is stored then). `inputs` = the caller's key part (JSON-serialisable), or a
    zero-argument function returning it (not called in `off`, which therefore costs nothing). A build with
    `inputs["build"] >= 1` is never read or stored (`bypass`, every mode): a stored build is one sample."""
    m = active()
    if m == "off":
        return build()[0]
    if callable(inputs):
        try:
            inputs = inputs()
        except Exception as ex:  # noqa: BLE001 -- an unusable key must not fail the row: build fresh
            _warn(f"cannot compute the cache key inputs ({type(ex).__name__}: {ex}): building without the cache")
            return build()[0]
    if build_index_of(inputs) >= 1:
        event("bypass", kind)
        return build()[0]
    try:
        full = {"kind": kind, "inputs": inputs, "base": base_inputs()}
        key = key_of(full)
    except Exception as ex:  # noqa: BLE001 -- an unusable key must not fail the row: build fresh
        _warn(f"cannot compute a cache key ({type(ex).__name__}: {ex}): building without the cache")
        return build()[0]
    root = store_dir()
    entry = entry_path(key, root)
    stored, bad = (None, "")
    if entry.is_dir():
        stored, bad = _read_entry(entry, key)
    if m == "on":
        if stored is not None:
            _touch(entry)
            event("hit", kind)
            return stored
        if bad:
            event("corrupt", kind)
            print(f"refcache: CORRUPT entry {key} ({kind}): {bad}; discarding and regenerating",
                  file=sys.stderr, flush=True)
            _discard(root, key)
        event("miss", kind)
        arts, cacheable = build()
        if not cacheable:
            event("bypass", kind)
        else:
            try:
                if _write_entry(root, key, kind, full, arts):
                    event("write", kind)
            except OSError as ex:
                _warn(f"cannot write cache entry {key}: {ex}")
        return arts
    # verify
    arts, cacheable = build()
    if not cacheable:
        event("bypass", kind)
        return arts
    if bad:
        event("corrupt", kind)
        event("mismatch", kind)
        raise RefCacheMismatch(f"REFCACHE VERIFY MISMATCH key={key} kind={kind}: stored entry is damaged ({bad}); "
                               f"pd={inputs.get('pd', {}).get('name', '?') if isinstance(inputs, dict) else '?'}")
    if stored is None:
        event("miss", kind)
        try:
            if _write_entry(root, key, kind, full, arts):
                event("write", kind)
        except OSError as ex:
            _warn(f"cannot write cache entry {key}: {ex}")
        return arts
    diffs = []
    if set(stored) != set(arts):
        diffs.append(f"artifact set {sorted(stored)} != fresh {sorted(arts)}")
    for name in sorted(set(stored) & set(arts)):
        if stored[name] != arts[name]:
            diffs.append(f"{name}: stored {len(stored[name])} B vs fresh {len(arts[name])} B, "
                         f"first differing byte {_first_diff(stored[name], arts[name])}")
    if diffs:
        event("mismatch", kind)
        raise RefCacheMismatch(f"REFCACHE VERIFY MISMATCH key={key} kind={kind} "
                               f"pd={inputs.get('pd', {}).get('name', '?') if isinstance(inputs, dict) else '?'}: "
                               + "; ".join(diffs))
    _touch(entry)
    event("verified", kind)
    return arts


# --- CLI --------------------------------------------------------------------------
def main(argv):
    if len(argv) >= 2 and argv[1] == "summary":
        print(summary_line(argv[2] if len(argv) > 2 else os.environ.get("PDLANG_REFCACHE_STATS", "")))
        if len(argv) > 3 and argv[3] == "--by-kind":
            _, kinds = summarise_stats(argv[2])
            for k, v in sorted(kinds.items()):
                print(f"  {k}: " + " ".join(f"{e}={n}" for e, n in v.items() if n))
        return 0
    if len(argv) >= 2 and argv[1] == "info":
        m, why = status(warn=False)
        print(f"requested={os.environ.get('PDLANG_REFCACHE', 'on')} effective={m} dir={cache_dir() or '(unset)'} "
              f"image_id={image_id() or '-'}" + (f" ({why})" if why else ""))
        d = store_dir() / "entries"
        n = size = 0
        if d.is_dir():
            for e in d.iterdir():
                n += 1
                size += sum(f.stat().st_size for f in e.iterdir() if f.is_file())
        print(f"entries={n} bytes={size}")
        return 0
    if len(argv) >= 2 and argv[1] == "bases":
        rows = bases_report()
        print(f"dir={cache_dir()} image_id={image_id() or '-'}")
        for base, cur, n, nbytes, kinds in rows:
            b = base or {}
            tag = {True: "CURRENT", False: "other", None: "?"}[cur]
            print(f"{tag:<8} entries={n:<6} bytes={nbytes:<11} image={str(b.get('image_id', '-'))[:19]} "
                  f"hvcc_tree={str(b.get('hvcc_tree', '-'))[:10]} refcache_py={str(b.get('refcache_py', '-'))[:10]} "
                  f"kinds=" + ",".join(f"{k}:{v}" for k, v in sorted(kinds.items())))
        return 0
    if len(argv) >= 2 and argv[1] == "gc":
        def opt(name, conv):
            return conv(argv[argv.index(name) + 1]) if name in argv else None
        try:
            days, cap = opt("--older-than-days", float), opt("--max-bytes", int)
        except (ValueError, IndexError):
            print("usage: refcache.py gc [--dry-run] [--orphans] [--older-than-days N] [--max-bytes B]", file=sys.stderr)
            return 2
        dry, orph = "--dry-run" in argv, "--orphans" in argv
        try:
            plan = plan_gc(older_than_days=days, orphans=orph, max_bytes=cap)
        except RuntimeError as ex:
            print(f"refcache.py gc: {ex}", file=sys.stderr)
            return 2
        by = {}
        for _, why, nbytes in plan["entries"]:
            n, b = by.get(why, (0, 0))
            by[why] = (n + 1, b + nbytes)
        verb = "would remove" if dry else "removing"
        print(f"gc {'DRY RUN (nothing is touched)' if dry else ''}: store {cache_dir()}: {plan['total']} entries, "
              f"{plan['total_bytes']} bytes")
        for why, (n, b) in sorted(by.items()):
            print(f"  {verb} {n} {why} entr{'y' if n == 1 else 'ies'} ({b} bytes)")
        print(f"  {verb} {len(plan['tmp'])} stale temp dir(s)")
        print(f"  kept {plan['kept']} entries ({plan['kept_bytes']} bytes)")
        if not dry:
            ntmp, nent = gc(days, orphans=orph, max_bytes=cap)
            print(f"removed {ntmp} stale temp dir(s), {nent} entr{'y' if nent == 1 else 'ies'}")
        return 0
    print("usage: refcache.py {summary <stats-file> [--by-kind] | info | bases | "
          "gc [--dry-run] [--orphans] [--older-than-days N] [--max-bytes B]}", file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv))
