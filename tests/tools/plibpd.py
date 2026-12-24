#!/usr/bin/env python3
"""plibpd.py: the gated OWL library patches, vanilla Pd (libpd) vs pdlang, both DRIVEN with plib's stimulus.

tests/tools/pdref.py cannot do this: its drivers take no audio input and send no host events, and patches without a dac~
(host sends only) have nothing to render. Here, the same stimulus on both sides, 94 host blocks of 512 frames at 48 kHz
(tests/tools/plib/plib_report.py's geometry):
  * events: the first of (events_file) the row folder's own <row folder>/<stem>.events.txt (a probe's
    hand-written host events), the hand-written tests/tools/plib/events/<stem>.events.txt, or plib_report.gen_events() on
    hvcc's receivers (probe_ref, the plib route's cached hvcc probe, run only for a generated list, so a patch hvcc
    cannot build still runs with an events file), i.e. exactly plib's events; the row's json
    records which (`events_source`: probe | plib | generated);
  * audio input: tests/tools/param_vectors.py adc_input.f32 (4096 frames of each of 2 channels, then 0), as plib.
  pd      tests/tools/pd_io_driver.c: the events at the start of their 512-frame host block, the input interleaved, every
          `s NAME @owl|@hv_param` name of the patch bound (libpd_bind) so its messages are recorded.
  pdlang  render-emit-ctx -fcompat=<mode> + tests/tools/pdlang_param_shim.c (plib's own pdlang driver): the same resolved
          event list with the `in` lines; print + host-send lines from its text run.
Per row and channel: snr(pd, pdlang) (sweep.snr_x) and each side's peak. A row is
  silent   both renders all zero on both channels (C6: proves nothing about audio; its trace is still compared),
  audible  otherwise; its dB is the worst channel's snr,
  error    pd, the stimulus or pdlang failed; `refused` when pdlang's render-emit-ctx refused it (rc 15);
           `pd-timeout` when the Pd driver did not return within `--pd-timeout` seconds (default 300: a patch Pd never
           returns from, e.g. a bang into an `until` nothing stops) and `pdlang-timeout` when a run of pdlang's
           compiled patch did not return within PDLANG_RUN_TIMEOUT; both are failures of the row, as `error` is.
trace = pd's print and host-send lines vs pdlang's, "@<ms to 0.001> <text>": `exact` or `differs` (first difference kept).
A differing trace is also compared by value (value_compare): Pd's console posts (CONSOLE) dropped and
reported, the rest the same lines in the same order, each numeric atom's dB 20*log10(|ref| / |pdlang - ref|), the
row's value dB its worst atom; a trace list's `value` row must be >= 90 dB by value.
Pd's console posts are in the trace too: pd_io_driver.c's print hook writes a post() / pd_error() as `pd_print:` text,
like a [print] line, and pd_trace keeps every such line but libpd's banner. So a probe whose Pd side posts an error
is never line-exact (`differs`); only value_compare drops the post (CONSOLE).

Rows: by default the patches of tests/tools/plib/gate-patches.txt (MATCH and MATCH-SILENT, 45), main file from
tests/tools/plib/main-files.txt, under $PDLANG_PLIB_SRC; `--rows FILE` (one .pd path per line) replaces them. A row is
named by its .pd's folder (`seo`: the work dir and the baseline key), so a probe needs a folder of its own: a row list
where two rows share a name exits 2 before anything renders, one stderr line `plibpd: rows collide: <name>: <path>,
<path>` per shared name. The report line prints a row's name whole (padded to 34 characters; a longer name pushes the
other columns right, so a gate leg that reads the first field still finds it). `--only ROW` (repeatable) renders only
the rows of the list (the default or `--rows`) of that name, in the list's order, and gates them against the
baseline's and the trace list's rows of those names only; a name no row of the list has exits 2 before anything
renders, one stderr line `plibpd: --only <name>: no row of that name in <list>` per name.

Gate (`--baseline FILE`, `ci/run.sh full` per mode of PDREF_GATE_MODES against tests/baselines/plibpd-<mode>.json):
fails (exit 1) when a row that passed at baseline (silent, or audible >= 90 dB) no longer does (FELL), a line-exact trace
is no longer line-exact (TRACE), a row that was not an error becomes one (NEWERR), a baseline row is missing (MISSING),
or an audible row passing in both moves to or from inf dB: ROSE when it is now inf (bit-identical to Pd) and the
baseline holds a finite dB, a stale baseline the change must retake (`--write-baseline`); LEFT_INF when the baseline's
inf is now a finite dB, still >= 90 (an exact row stopped being exact). Other moves of a passing row stay MOVED.
Deviations (`--deviations`, `<row> <deviation-name> <reason>` lines) excuse a listed row's fall below the bar and its
LEFT_INF, each reported as LISTED, never a ROSE (a rise is no deviation), a new error, a broken trace or an absence.
Improved rows (error -> not, < 90 -> passing, trace now exact) and new rows are reported, never failures.
Before the tallies, `--baseline` prints one `plibpd moved (<mode>): <row>: <old> -> <new>` line per row whose state, dB
(by more than TOL_DB, the MOVED tolerance) or trace verdict changed, or that is in only one of the two.
`--write-baseline FILE` writes the compact per-row records the gate compares (`records()`).
Exit 2 on a runner error (no binary, no library, driver build failure, a row's worker raising).

Run inside the build container after `cargo build` (ci/run.sh plibpd [args] does both):
  python3 tests/tools/plibpd.py --mode libpd [--json FULL.json] [--baseline tests/baselines/plibpd-libpd.json]

Render files: a row's work dir `<work>/<mode>/<row>/` is emptied when the row starts (nothing an earlier run left is
read back), then keeps both renders as raw little-endian f32, 2 channels, in two layouts (neither is interleaved frame
by frame):
  pd.f32           Pd's, one block per BS-sample (64) DSP tick, channel-major: 64 of L, then 64 of R, then the next
                   tick (NBLK ticks; sample s of channel c in tick k is at index k*128 + c*64 + s).
  <mode>.ctx.f32   pdlang's, one block per host block of `<mode>.ctx_in.txt`'s `process <n>` lines (n = HOST, 512):
                   n of L, then n of R, then the next block.
`read_pd_render` / `read_ctx_render` read them into whole channels. The first frame where they differ, per channel:
  python3 tests/tools/plibpd.py --first-diff ROW [--mode MODE] [--work DIR] [--first-diff-tol T]
ROW is a row's work dir or its name under `<work>/<mode>/`; it prints, per channel, the frame, Pd's and pdlang's
values, the tick and host block it falls in and its index in each file (`first_diff_lines`), or that the channel is
equal (within T; default 0, exact). Any host, no binary needed; exit 2 when the row's files are missing.
"""
import argparse
import json
import math
import os
import re
import shutil
import struct
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
HARNESS = HERE
sys.path.insert(0, str(HARNESS))
sys.path.insert(0, str(HARNESS / "plib"))

SR, BS = 48000, 64
HOST = 512
NBLK = 94 * HOST // BS  # 752 ticks of 64 = 48128 frames
BAR = 90.0
SEND_OWL = re.compile(r"#X obj -?\d+ -?\d+ (?:s|send) (\S+?) @(?:owl|hv_param)\b")
BANNER = re.compile(r"version|^pd \d")  # libpd's start-up lines
MIDI = {"__hv_notein": "note", "__hv_ctlin": "ctl", "__hv_bendin": "bend", "__hv_pgmin": "pgm",
        "__hv_touchin": "touch", "__hv_polytouchin": "polytouch"}
GATE_LIST = HARNESS / "plib" / "gate-patches.txt"
DRIVER_C = HARNESS / "pd_io_driver.c"
PD_TIMEOUT = 300.0  # seconds the Pd driver may run (`--pd-timeout`)
PDLANG_RUN_TIMEOUT = 300.0  # seconds each run of pdlang's compiled patch may take
TIMEOUT_STATES = ("pd-timeout", "pdlang-timeout")


def _heavy():
    """The modules that need the container's toolchain paths (imported lazily so the pure functions test anywhere)."""
    import pdref as P  # noqa: E402
    import param_vectors as pv  # noqa: E402
    import plib_report as PR  # noqa: E402
    import sweep as S  # noqa: E402
    return P, pv, PR, S


# --------------------------------------------------------------------------- stimulus and traces (pure)
def pd_events(ev_text):
    """plib's event list (`send NAME 0 v..` / `process 512`) -> pd_io_driver.c lines, and what was not mapped."""
    out, skipped, blk = [], [], 0
    for ln in ev_text.splitlines():
        t = ln.split()
        if not t or t[0].startswith("#"):
            continue
        if t[0] == "process":
            blk += 1
            continue
        if t[0] != "send" or len(t) < 3:
            skipped.append(ln)
            continue
        smp, name, v = blk * HOST, t[1], t[3:]
        if name in MIDI:
            k = MIDI[name]
            if k == "note":      # pitch vel ch
                out.append(f"{smp} note {int(float(v[2]))} {int(float(v[0]))} {int(float(v[1]))}")
            elif k == "ctl":     # val cc ch
                out.append(f"{smp} ctl {int(float(v[2]))} {int(float(v[1]))} {int(float(v[0]))}")
            elif k == "polytouch":  # val pitch ch
                out.append(f"{smp} polytouch {int(float(v[2]))} {int(float(v[1]))} {int(float(v[0]))}")
            else:                # val ch
                out.append(f"{smp} {k} {int(float(v[1]))} {int(float(v[0]))}")
        elif len(v) == 0:
            out.append(f"{smp} bang {name}")
        elif len(v) == 1:
            out.append(f"{smp} float {name} {v[0]}")
        else:
            skipped.append(ln)
    return "\n".join(out) + "\n", skipped


def events_length_error(ev_text, name):
    """None when the events text has one `process` line per host block of the render (NBLK * BS // HOST), else the
    error text naming the events file `name` (its path, or "generated"), the count found and the count expected: a
    render of the wrong length otherwise surfaces only as a `length mismatch` of the audio."""
    want = NBLK * BS // HOST
    have = sum(1 for ln in ev_text.splitlines() if ln.split()[:1] == ["process"])
    if have == want:
        return None
    return f"{name}: {have} `process` line(s), {want} expected ({NBLK * BS} frames at {HOST} per host block)"


def host_sends(pd):
    """`s NAME @owl` / `@hv_param` names of the patch's directory (its abstractions included)."""
    names = set()
    for f in Path(pd).parent.rglob("*.pd"):
        names.update(SEND_OWL.findall(f.read_text(errors="replace").replace("\n", " ")))
    return sorted(names)


# An object that can be one of hvcc's receivers (a `r` / `receive`, or a MIDI input's
# `__hv_<x>in`), any line of a .pd file.
RECV_OBJ = re.compile(r"#X obj -?\d+ -?\d+ (?:r|receive|notein|ctlin|bendin|pgmin|touchin|polytouchin|midiin)\b")


def no_receivers(pd):
    """True when no .pd file of the patch's directory (the patch and its abstractions) has an object that
    can be one of hvcc's receivers: its event list is then plib_report.gen_events([]) (what the probe's empty receiver
    list gives), without hvcc's receiver probe, which fails on a patch hvcc cannot build (e.g. one with fexpr~)."""
    texts = [f.read_text(errors="replace") for f in sorted(Path(pd).parent.rglob("*.pd"))]
    return not any(RECV_OBJ.search(t.replace("\n", " ")) for t in texts)


def pdlang_argv(binp, pd, o, mode, pdlang_args=()):
    """pdlang's `render-emit-ctx` argv for a row. Every row's event list addresses the patch's receives (hand-written,
    or plib_report.gen_events() on every hvcc receiver), plain ones too, so the build exposes every receive
    (`--host-receive-all`) where the render commands' default (the public driver's rule) would not; then the
    --pdlang-arg values, in order. A row whose folder holds `<stem>.default-receive` (an empty marker) is built under
    the default receive rule, without `--host-receive-all`: its host events address only the receives that rule
    exposes."""
    recv = [] if default_receive(pd) else ["--host-receive-all"]
    return [str(binp), "render-emit-ctx", str(pd), str(o), f"-fcompat={mode}", *recv, *pdlang_args]


def default_receive(pd):
    """Is row `pd` built under the default receive rule (its folder's `<stem>.default-receive` marker)?"""
    pd = Path(pd)
    return (pd.parent / f"{pd.stem}.default-receive").is_file()


def events_file(pd, plib_here):
    """The hand-written host event list of row `pd`, -> (source, path | None): the
    row folder's own <folder>/<stem>.events.txt ("probe"), else plib's <plib_here>/events/<stem>.events.txt ("plib"),
    else (generated, None): plib_report.gen_events() on hvcc's receivers."""
    pd = Path(pd)
    for src, f in (("probe", pd.parent / f"{pd.stem}.events.txt"),
                   ("plib", Path(plib_here) / "events" / f"{pd.stem}.events.txt")):
        if f.is_file():
            return src, f
    return "generated", None


# pd_io_driver.c's print_hook writes every chunk libpd's print hook passes as PRINT_MARK + chunk, with no newline:
# Pd's `print xy` of `0 0` reaches stderr as one line `pd_print: xy:pd_print:  0pd_print:  0pd_print: ` + "\n".
PRINT_MARK = "pd_print: "


def pd_trace(stderr):
    """pd_io_driver.c's stderr -> ["@<ms> <print text>" | "@<ms> send <recv>: <args>"], libpd's banner dropped.
    A print line is its chunks joined exactly as libpd passed them, each PRINT_MARK removed with its own separator
    space only (dropping only `pd_print:` would turn `xy: 0 0` into `xy:  0  0`)."""
    res, t = [], None
    for ln in stderr.splitlines():
        m = re.match(r"pd_time: ms=([-\d.]+)", ln)
        if m:
            t = float(m.group(1))
            continue
        m = re.match(r"pd_send: ms=([-\d.]+) (.*)$", ln)
        if m:
            res.append(f"@{float(m.group(1)):.3f} send {m.group(2).strip()}")
            continue
        if ln.startswith(PRINT_MARK) and t is not None:
            txt = "".join(ln.split(PRINT_MARK)).strip()  # a line may hold several chunks
            if txt and not BANNER.search(txt):
                res.append(f"@{t:.3f} {txt}")
            t = None
    return res


def pdlang_trace(prints):
    """The compiled patch's prints ([{"ms", "text"}], `pdref.ctx_prints`) -> ["@<ms> <print text>"], each line's
    trailing space removed as `pd_trace` removes Pd's: a printed empty symbol is `s: symbol ` on both sides."""
    return [f"@{x['ms']:.3f} {_post_text(x['text'])}".rstrip() for x in prints]


# A C external's `post` reaches the pdlang host as a print labelled `pdlang_post` whose one atom is the line
# (lower/queue_gen/ext.rs EXT_POST_LABEL); Pd's trace holds the same line as text, stripped by `pd_trace`.
EXT_POST_LABEL = "pdlang_post: "


def _post_text(text):
    """A print's text; an external's post as the console line Pd's trace holds."""
    return text[len(EXT_POST_LABEL):].strip() if text.startswith(EXT_POST_LABEL) else text


_NAN = re.compile(r"(?<![\w.])-nan\b")


def c1(line):
    """C1's NaN rule (a NaN equals any NaN): a printed `-nan` reads as `nan`."""
    return _NAN.sub("nan", line)


def trace_diff(ptr, ltr):
    """None when the two traces are line-exact, else {"line", "pd", "pdlang"} at the first difference. A
    printed `nan` and `-nan` are equal (C1)."""
    k = next((i for i, (x, y) in enumerate(zip(ptr, ltr)) if c1(x) != c1(y)), None)
    if k is None and len(ptr) != len(ltr):
        k = min(len(ptr), len(ltr))
    if k is None:
        return None
    return {"line": k, "pd": ptr[k] if k < len(ptr) else None, "pdlang": ltr[k] if k < len(ltr) else None}


# Pd's console posts. libpd's print hook gets a [print]'s line and a post() /
# pd_error() alike as `pd_print:` text (tests/tools/pd_io_driver.c), so a console post is told by its text: Pd's
# `error: ` / `warning: ` prefixes and the expr family's posts (x_vexp*.c: ex_dzdetect's divide-by-zero post,
# cal_sigidx's out-of-bound vector / output index posts and their follow-up lines). Matched on a trace line's text
# after its "@<ms> ".
CONSOLE = re.compile(r"^(?:error|warning): "
                     r"|^expr~? divide by zero detected - "
                     r"|^(?:expr|expr~|fexpr~): (?:'.*' - (?:input vector index|bad output index)"
                     r"|index assumed to be = |no error report till next reset)"
                     # canvas_connect's refusal of a bad or repeated `#X connect`
                     # (src/g_editor.c: "%s %d %d %d %d (%s->%s) connection failed") and the debug-level
                     # logpost before it (libpd prints it as "verbose(3): ...").
                     r"|^.+ -?\d+ -?\d+ -?\d+ -?\d+ \(.+->.+\) connection failed$"
                     r"|^verbose\(\d+\): (?:io pair already connected|cannot connect (?:to )?non-existing object"
                     r"|cannot connect unpatchable object)$")
NUM = re.compile(r"[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?|[-+]?(?:nan|inf)")


def is_console(line):
    """A trace line ("@<ms> <text>") that is one of Pd's console posts (CONSOLE), not a print."""
    return bool(CONSOLE.search(line.split(" ", 1)[1] if " " in line else ""))


def atom_db(ref, x):
    """One numeric atom's error in dB, 20*log10(|ref| / |x - ref|), ref = Pd's value. inf when equal (a NaN
    equals any NaN, C1); a zero or non-finite ref must be equal, else -inf."""
    if math.isnan(ref) or math.isnan(x):
        return math.inf if math.isnan(ref) and math.isnan(x) else -math.inf
    if x == ref:
        return math.inf
    if ref == 0.0 or math.isinf(ref) or math.isinf(x):
        return -math.inf
    return 20.0 * math.log10(abs(ref) / abs(x - ref))


def line_db(pl, ll):
    """Two trace lines -> the worst atom's dB; -inf when the lines differ in a label, a non-numeric atom, the
    time stamp or the atom count."""
    pa, la = pl.split(), ll.split()
    if len(pa) != len(la):
        return -math.inf
    worst = math.inf
    for p, q in zip(pa, la):
        if NUM.fullmatch(p) and NUM.fullmatch(q):
            worst = min(worst, atom_db(float(p), float(q)))
        elif c1(p) != c1(q):
            return -math.inf
    return worst


def value_compare(ptr, ltr):
    """The by-value trace compare. Console posts (is_console) are dropped from both traces and
    reported, never compared; the rest must be the same lines in the same order (labels and non-numeric atoms equal),
    each numeric atom scored by atom_db. -> {"db": the worst atom's dB (inf when equal, -inf on a structural
    difference), "line": index of the worst line in the compared trace (None when inf), "pd" / "pdlang": that line,
    "pd_console" / "pdlang_console": the dropped lines}."""
    pc, lc = [x for x in ptr if is_console(x)], [x for x in ltr if is_console(x)]
    pp, lp = [x for x in ptr if not is_console(x)], [x for x in ltr if not is_console(x)]
    res = {"db": math.inf, "line": None, "pd": None, "pdlang": None, "pd_console": pc, "pdlang_console": lc}
    for i in range(max(len(pp), len(lp))):
        a, b = (pp[i] if i < len(pp) else None), (lp[i] if i < len(lp) else None)
        d = -math.inf if a is None or b is None else line_db(a, b)
        if d < res["db"]:
            res.update(db=d, line=i, pd=a, pdlang=b)
        if d == -math.inf:
            break
    return res


def peak(x):
    return max((abs(v) for v in x), default=0.0)


# --------------------------------------------------------------------------- rows
def default_rows(corpus=None, gate=GATE_LIST):
    """The gate list's patches (file order) -> their main .pd paths under the library."""
    _, _, PR, _ = _heavy()
    import inventory as inv  # noqa: E402
    corpus = Path(corpus) if corpus else inv.corpus_dir()
    have = inv.read_map()
    return [str(corpus / s / have[s][0]) for s, _ in PR.parse_gate(Path(gate).read_text(), have)]


ROOT = HERE.parent.parent
EXT_SRC_DIR = ROOT / "externals" / "src"
EXT_RT = ROOT / "externals" / "extrt" / "extrt.c"
EXT_INCLUDE = ROOT / "externals" / "include"

LIBPD_BUILD_FLAGS = ["-O3", "-ffast-math"]  # the flags the image builds libpd.a with (ci/Dockerfile)
# The flags of a class libpd.a lacks, on the pdlang side (`ext_link_objects`), as externals/build.sh builds every class:
# IEEE (no `-ffast-math`), because a fast-math build may fold a NaN away.
EXT_LINKED_FLAGS = ["-O2"]
EXT_BUILD_SH = ROOT / "externals" / "build.sh"
# A `getbytes-header` class of externals/build.sh (`CORE_HDR`) reallocs or frees a block it took with getbytes: it is
# built as build.sh builds it, its allocator the runtime's and its getbytes the one that writes malloc's header (extrt.c
# `pdlang_ext_hdr_getbytes`), as tests/tools/render.sh does
EXT_HDR_FLAGS = ["-Dmalloc=pdlang_ext_malloc", "-Dcalloc=pdlang_ext_calloc", "-Drealloc=pdlang_ext_realloc",
                 "-Dfree=pdlang_ext_free", "-Dgetbytes=pdlang_ext_hdr_getbytes", "-Dgetzbytes=pdlang_ext_hdr_getzbytes",
                 "-Dfreebytes=pdlang_ext_hdr_freebytes", "-Dresizebytes=pdlang_ext_hdr_resizebytes"]


def ext_build_query(S, what):
    """externals/build.sh's `classes` / `sources` / `shared` / `getbytes-header` query -> its lines."""
    p = S.sh(["sh", str(EXT_BUILD_SH), what])
    if p.returncode:
        raise RuntimeError(f"externals/build.sh {what}: {p.stderr.strip()}")
    return [ln.strip() for ln in p.stdout.splitlines() if ln.strip()]


def setup_name(cls):
    """A class name -> its `<class>_setup` (`sigmund~` -> `sigmund_tilde_setup`)."""
    return (cls[:-1] + "_tilde" if cls.endswith("~") else cls) + "_setup"


def libpd_defined_setups(S):
    """The `<class>_setup` symbols the image's libpd.a defines (its own externals: `lrshift~`, `bob~`, ...)."""
    libpd = Path(os.environ.get("PDLANG_LIBPD", "/opt/libpd"))
    nm = S.sh(["nm", "-g", "--defined-only", str(libpd / "lib" / "libpd.a")])
    return {ln.split()[-1] for ln in nm.stdout.splitlines() if ln.strip().endswith("_setup")}


HOST_LOAD_SRC = ROOT / "examples" / "host-c" / "pdlang_soundfile.c"


def host_load_objects(obj, work, S):
    """The reference `pdlang_host_load` (examples/host-c/pdlang_soundfile.c) when the compiled patch `obj` imports it
    (a load-time `soundfiler read` it does not embed), built into `work`; else []. It reads
    `$PDLANG_FILE_DIR/<dir><name>`: the caller sets PDLANG_FILE_DIR to the row's folder, the patch's own, as Pd
    resolves a relative name from the soundfiler's canvas (docs/DESIGN-soundfiler.md 7)."""
    nm = S.sh(["nm", "-u", str(obj)])
    if not any(ln.split()[-1] == "pdlang_host_load" for ln in nm.stdout.splitlines() if ln.strip()):
        return []
    o = Path(work) / "pdlang_soundfile.o"
    c = S.sh(["gcc", "-O2", "-std=c99", "-D_POSIX_C_SOURCE=200809L", "-I", str(ROOT / "include"), "-c", "-o",
              str(o), str(HOST_LOAD_SRC)])
    if c.returncode:
        raise RuntimeError(f"pdlang_soundfile.c:\n{c.stderr.strip()}")
    return [str(o)]


def ext_link_objects(obj, work, S, cc):
    """The objects a compiled patch `obj` needs besides the param shim when it hosts C externals: for each undefined
    `<class>_setup` symbol, the external's own C under externals/src/*/. A class libpd.a also defines is built with
    the flags libpd.a was built with: libpd runs the same C as the reference, and a double-precision filter like
    `bob~` differs in the last bits between a `-ffast-math` and an IEEE build of one source (the difference stays
    below 1e-7 of the output, but a loop near instability amplifies it). A class libpd.a lacks is built with
    EXT_LINKED_FLAGS. Each class is built as externals/build.sh builds it into libpdlang_ext.a: a `getbytes-header`
    class with EXT_HDR_FLAGS, and its shared sources (`shared`: Pd's FFT) beside the classes, with libpd.a's flags
    when a class built with them is linked (libpd.a holds Pd's FFT too). The object carries the externals runtime (it
    defines `pdlang_extrt_abi_<N>`), so nothing else is linked; only an object that imports `pdlang_ext_*` and defines no runtime, one of a pdlang built
    without it (no clang at its build), also gets the runtime (externals/extrt/extrt.c) compiled here.
    A patch with no `pdlang_ext_*` import and no runtime of its own (every row that has no external) -> []."""
    nm = S.sh(["nm", "-u", str(obj)])
    syms = [ln.split()[-1] for ln in nm.stdout.splitlines() if ln.strip()]
    defined = S.sh(["nm", "--defined-only", str(obj)])
    embedded = any(ln.split()[-1].startswith("pdlang_extrt_abi_") for ln in defined.stdout.splitlines() if ln.strip())
    if not embedded and not any(s.startswith("pdlang_ext_") for s in syms):
        return []
    work = Path(work)
    objs = []
    libpd_setups = libpd_defined_setups(S)
    hdr_setups = {setup_name(c) for c in ext_build_query(S, "getbytes-header")}
    # a core class's source is build.sh's: the file that defines its setup may be one the class is built through
    # (bonk~.c, included by its wrapper bonk~_nofile.c)
    core_srcs = {setup_name(e.split(":", 1)[0]): EXT_SRC_DIR / e.split(":", 1)[1] for e in ext_build_query(S, "sources")}
    jobs = [] if embedded else [(EXT_RT, work / "extrt.o", ["-std=c99", "-O2"])]
    shared_flags = None
    for s in sorted(s for s in syms if s.endswith("_setup") and not s.startswith("pdlang_ext_")):
        # the definition may carry a leading export macro (cyclone's `CYCLONE_OBJ_API void x_setup(void)`)
        pat = re.compile(rf"^\s*(?:\w+\s+)*void\s+{re.escape(s)}\s*\(\s*void\s*\)", re.M)
        # externals/src/<library>/<class>.c and the control classes of a library under <library>/control/
        srcs = sorted(EXT_SRC_DIR.glob("*/*.c")) + sorted(EXT_SRC_DIR.glob("*/control/*.c"))
        src = core_srcs.get(s) or next((f for f in srcs if pat.search(f.read_text(errors="replace"))), None)
        if src is None:
            raise RuntimeError(f"no C source under {EXT_SRC_DIR} defines {s}")
        flags = LIBPD_BUILD_FLAGS if s in libpd_setups else EXT_LINKED_FLAGS
        # build.sh's shared sources (Pd's FFT) take libpd.a's flags when a class built with them calls them
        if shared_flags is None or flags == LIBPD_BUILD_FLAGS:
            shared_flags = flags
        hdr = EXT_HDR_FLAGS if s in hdr_setups else []
        # -DPD as Pd's own build passes it (extra/makefile.subdir): Pd's loop~.c defines its class only under it
        jobs.append((src, work / f"ext_{s}.o", ["-w", "-DPD", *flags, *hdr]))
    if shared_flags is not None:
        # their table calls are the runtime's (the object's own, or extrt.o's above)
        for rel in ext_build_query(S, "shared"):
            o = work / f"shared_{rel[:-2].replace('/', '_')}.o"
            jobs.append((EXT_SRC_DIR / rel, o, ["-w", "-std=c99", *shared_flags, "-ffunction-sections",
                                                "-fdata-sections"]))
    for src, o, flags in jobs:
        p = S.sh([cc, *flags, "-I", str(EXT_INCLUDE), "-c", str(src), "-o", str(o)])
        if p.returncode:
            raise RuntimeError(f"build of {src} failed:\n{p.stderr[-1500:]}")
        objs.append(str(o))
    return objs


def build_driver(out):
    """Build pd_io_driver against the image's libpd."""
    P, _, _, S = _heavy()
    H, _ = P._mods()
    libpd = Path(os.environ.get("PDLANG_LIBPD", "/opt/libpd"))
    if not (libpd / "lib" / "libpd.a").is_file():
        raise RuntimeError(f"{libpd}/lib/libpd.a not found (run inside the pdlang-ci image or set PDLANG_LIBPD)")
    exe = out / "pd_io_driver"
    inc = ["-I", str(libpd / "include" / "libpd")]
    p = S.sh([H.CC, "-O2", "-Wall", *inc, "-o", str(exe), str(DRIVER_C),
              str(libpd / "lib" / "libpd.a"), "-lm", "-lpthread", "-ldl"])
    if p.returncode:
        raise RuntimeError(f"pd_io_driver build failed:\n{p.stderr[-2000:]}")
    return exe


def one(args):
    """Render one row in pd and pdlang; -> the full per-row record (errors as text, never raised). args: (pdlang, driver,
    work dir, .pd, mode[, pdlang args[, Pd timeout in s]]). A run that times out is killed and named in r["timeouts"]
    ("pd" / "pdlang", summarize's `pd-timeout` / `pdlang-timeout`)."""
    binp, drv, out, pd, mode, *rest = args
    pdlang_args = rest[0] if rest else []
    pd_timeout = rest[1] if len(rest) > 1 else PD_TIMEOUT
    P, pv, PR, S = _heavy()
    pd = Path(pd)
    seo = row_name(pd)
    d = out / seo
    # The row's dir starts empty: every file below is written by this run, so a render, trace or object an earlier run
    # left (a driver or a compile that exits 0 without writing its file) can never be read back as this run's.
    if d.exists():
        shutil.rmtree(d)
    d.mkdir(parents=True)
    r = {"seo": seo, "patch": str(pd), "mode": mode, "errors": []}
    try:
        # A hand-written events file first: hvcc's receiver probe only feeds the generated list, and a patch that
        # crashes hvcc (its hv2ir) still runs with its own events.
        src, over = events_file(pd, PR.HERE)
        if over is not None:
            ev_text = over.read_text()
            r["probe_skipped"] = True
        elif no_receivers(pd):
            # No receiver: the probe's empty receiver list without running hvcc (no_receivers).
            ev_text = PR.gen_events([])[0]
            r["probe_skipped"] = True
        else:
            ev_text = PR.gen_events(PR.probe_ref(pd, d / "probe")["recv"])[0]
        r["events_source"] = src
        r["events_override"] = over is not None
    except Exception as ex:  # noqa: BLE001
        r["errors"].append(f"events: {type(ex).__name__}: {ex}")
        return r
    bad = events_length_error(ev_text, str(over) if over is not None else "generated")
    if bad:
        r["errors"].append(f"events: {bad}")
        return r
    (d / "plib_events.txt").write_text(ev_text)
    pde, skipped = pd_events(ev_text)
    (d / "pd_events.txt").write_text(pde)
    r["events"] = sum(1 for ln in ev_text.splitlines() if ln.startswith("send "))
    r["events_unmapped"] = skipped
    adc = pv.write_adc_input(d)
    sends = host_sends(pd)
    r["host_sends"] = sends
    # --- pd
    pch = ptr = None
    try:
        # pd.f32's layout: the header's "Render files"; the HOST-frame block only times event delivery.
        f = d / "pd.f32"
        p = S.sh([str(drv), str(pd), str(f), str(SR), str(BS), str(NBLK), "2", "2", str(adc), str(d / "pd_events.txt"),
                  str(HOST)] + sends, timeout=pd_timeout)
        (d / "pd.stderr.txt").write_text(p.stderr)
        if p.returncode:
            raise RuntimeError(f"pd driver rc={p.returncode}: {p.stderr.strip()[-600:]}")
        m = re.search(r"create_errors=(\d+)", p.stdout)
        H, _ = P._mods()
        pch = P.channels(H.read_f32(f), 2, BS, NBLK)
        r["pd"] = {"create_errors": int(m.group(1)) if m else None, "console": P.console_errors(p.stderr),
                   "peak": [peak(c) for c in pch], "send_fail": len(re.findall(r"libpd send failed", p.stderr))}
        ptr = pd_trace(p.stderr)
        (d / "pd.trace.txt").write_text("\n".join(ptr) + "\n")
    except subprocess.TimeoutExpired:
        r.setdefault("timeouts", []).append("pd")
        r["errors"].append(f"PD: pd-timeout: the Pd driver did not return within {pd_timeout:g} s (killed)")
    except Exception as ex:  # noqa: BLE001
        r["errors"].append(f"PD: {type(ex).__name__}: {ex}")
    # --- pdlang
    try:
        o, exe = d / f"{mode}.o", d / f"{mode}.ctx"
        e = S.sh(pdlang_argv(binp, pd, o, mode, pdlang_args))
        if e.returncode:
            r["pdlang_rc"] = e.returncode
            raise RuntimeError(f"pdlang render-emit-ctx rc={e.returncode}:\n{e.stderr.strip()}")
        H, _ = P._mods()
        ext_objs = ext_link_objects(o, d, S, H.CC) + host_load_objects(o, d, S)
        lk = S.sh(["gcc", "-O2", "-o", str(exe), str(HARNESS / "pdlang_param_shim.c"), str(o), *ext_objs, "-lm"])
        if lk.returncode:
            raise RuntimeError(f"pdlang link:\n{lk.stderr.strip()}")
        ev = pv.add_input(pv.resolve_events(d / "plib_events.txt"), adc.read_bytes())
        (d / f"{mode}.ctx_in.txt").write_bytes(ev)
        # A host-loaded read finds its file from the row's folder, as Pd's canvas does (host_load_objects).
        fenv = {**os.environ, "PDLANG_FILE_DIR": str(Path(pd).resolve().parent)}
        a = subprocess.run([str(exe), "audio"], input=ev, capture_output=True, timeout=PDLANG_RUN_TIMEOUT,
                           env=fenv)
        if a.returncode:
            raise RuntimeError(f"pdlang ctx run rc={a.returncode}: {a.stderr.decode(errors='replace')[-400:]}")
        (d / f"{mode}.ctx.f32").write_bytes(a.stdout)  # layout: the header's "Render files"
        lch = list(pv.decode_audio(a.stdout, pv.blocks_of(ev)))
        t = subprocess.run([str(exe), str(SR)], input=ev, capture_output=True, timeout=PDLANG_RUN_TIMEOUT,
                           env=fenv)
        ltr = pdlang_trace(P.ctx_prints(t.stdout.decode(errors="replace"), SR))
        (d / f"{mode}.trace.txt").write_text("\n".join(ltr) + "\n")
        m = {"peak": [peak(c) for c in lch], "trace_lines": len(ltr)}
        if pch is not None:
            m["snr"] = [S.snr_x(pch[c], lch[c])[0] for c in range(2)]
            m["segser"] = segser_record(pch, lch)  # report-only
            m["first_diff"] = [next((i for i, (x, y) in enumerate(zip(pch[c], lch[c])) if abs(x - y) > 1e-3), -1)
                               for c in range(2)]
            m["pd_trace_lines"] = len(ptr)
            m["trace_diff"] = trace_diff(ptr, ltr)
            if m["trace_diff"] is not None:
                m["trace_value"] = value_compare(ptr, ltr)
        r["pdlang"] = m
    except subprocess.TimeoutExpired as ex:
        r.setdefault("timeouts", []).append("pdlang")
        r["errors"].append(f"PDLANG: pdlang-timeout: `{Path(ex.cmd[0]).name} {ex.cmd[1]}` did not return within "
                           f"{ex.timeout:g} s (killed)")
    except Exception as ex:  # noqa: BLE001
        r["errors"].append(f"PDLANG: {ex}")
    return r


# --------------------------------------------------------------------------- verdicts and the gate (pure)
def summarize(r):
    """A full row -> the compact record the gate compares:
    {"seo", "state": audible|silent|error|refused|pd-timeout|pdlang-timeout, "db": worst-channel dB (audible only),
     "trace": exact|differs|None, "error": first error line (error / refused / a timeout's own line)}; a
     differing trace adds "vdb", its by-value dB (value_compare). A row with a timed-out run takes the first
     timeout's state whatever else failed: the hang is what to fix first."""
    pdr, m = r.get("pd") or {}, r.get("pdlang") or {}
    rec = {"seo": r["seo"], "state": None, "db": None, "trace": None, "error": None}
    if r.get("timeouts"):
        rec["state"] = f"{r['timeouts'][0]}-timeout"
        rec["error"] = next(e for e in r["errors"] if rec["state"] in e).splitlines()[0][:300]
        return rec
    if r.get("errors") or not pdr or "snr" not in m:
        rec["state"] = "refused" if r.get("pdlang_rc") == 15 and pdr and len(r["errors"]) == 1 else "error"
        rec["error"] = (r.get("errors") or ["no result"])[0].splitlines()[0][:300]
        return rec
    rec["trace"] = "exact" if m.get("trace_diff") is None else "differs"
    if rec["trace"] == "differs" and "trace_value" in m:
        rec["vdb"] = m["trace_value"]["db"]  # the by-value compare's dB, a differing trace only
    if max(pdr["peak"]) == 0.0 and max(m["peak"]) == 0.0:
        rec["state"] = "silent"
    else:
        rec["state"] = "audible"
        rec["db"] = min(m["snr"])
    return rec


def segser_record(pch, lch):
    """REPORT-ONLY: harness.segment_snr_db of pdlang's channels vs pd's -> [worst dB,
    channel, segment, the segment's start in s] (channel / segment / start None when every segment is exact),
    or None when the computation fails (never an error row)."""
    try:
        import harness as H  # noqa: E402
        db, ch, k = H.segment_snr_db(pch, lch)
    except Exception:  # noqa: BLE001
        return None
    return [db, ch, k, None if k is None else round(k * H.SEG_LEN / SR, 4)]


def segser_lines(rows, mode):
    """REPORT-ONLY: over the audible rows (summarize's state), the band counts of the worst-channel global SNR
    and of the worst-segment SER, and every row >= 90 dB globally with a worst segment below 90 dB. Each line
    starts 'plibpd segser' (never a gate parser's shape)."""
    import harness as H  # noqa: E402

    def bnd(x):
        if x != x:
            return "nan"
        return "inf" if x == math.inf else ">=90" if x >= BAR else "60-90" if x >= 60.0 else "<60"

    names = ("inf", ">=90", "60-90", "<60", "nan")
    glob, seg, hidden, missing = {k: 0 for k in names}, {k: 0 for k in names}, [], 0
    for r in rows:
        rec = summarize(r)
        if rec["state"] != "audible":
            continue
        g = rec["db"]
        glob[bnd(g)] += 1
        sg = (r.get("pdlang") or {}).get("segser")
        if not sg:
            missing += 1
            continue
        seg[bnd(sg[0])] += 1
        if (g == math.inf or g >= BAR) and not sg[0] >= BAR:
            hidden.append(f"plibpd segser ({mode}) hidden {r['seo']} global={g:.2f} seg={sg[0]:.2f} ch={sg[1]} "
                          f"segment={sg[2]} t={sg[3]}s")
    return ([f"plibpd segser ({mode}) (report-only, no verdict): worst {H.SEG_LEN}-sample segment SER, "
             f"near-silent floor {H.SEG_FLOOR:g} of the channel's mean power, audible rows",
             f"plibpd segser ({mode}) global:        " + " ".join(f"{k}={v}" for k, v in glob.items()),
             f"plibpd segser ({mode}) worst-segment: " + " ".join(f"{k}={v}" for k, v in seg.items())
             + f" missing={missing}",
             f"plibpd segser ({mode}) hidden (global >= {BAR:g} dB, worst segment below): {len(hidden)}"] + hidden)


def records(rows):
    return [summarize(r) for r in rows]


def baseline_text(mode, note, recs):
    """The text `--write-baseline` writes and `--baseline` reads (json; an inf dB as `Infinity`)."""
    return json.dumps({"mode": mode, "note": note, "rows": recs}, indent=1) + "\n"


def passing(rec):
    """Silent on both sides, or audible at >= 90 dB."""
    return rec["state"] == "silent" or (rec["state"] == "audible" and rec["db"] is not None and rec["db"] >= BAR)


def is_error(rec):
    return rec["state"] in ("error", "refused") + TIMEOUT_STATES


def deviations_path(mode):
    """The mode's exception list, read by default when it exists."""
    return HARNESS.parent / "baselines" / f"plibpd-deviations-{mode}.txt"


def parse_deviations(text):
    """{seo: (deviation-name, reason)} from an exception list's text: `<row> <deviation-name> <reason>` per line,
    `#` starts a comment (the format of tests/baselines/deviations-pdlang.txt, row = plibpd's `seo`)."""
    out = {}
    for n, ln in enumerate(text.splitlines(), 1):
        ln = ln.split("#", 1)[0].strip()
        if not ln:
            continue
        parts = ln.split(None, 2)
        if len(parts) < 3:
            raise ValueError(f"deviations line {n}: want '<row> <deviation-name> <reason>', got {ln!r}")
        out[parts[0]] = (parts[1], parts[2])
    return out


def compare(base, cur, deviations=None):
    """base, cur: lists of compact records; deviations: {seo: (name, reason)}, rows allowed to fall.
    -> (failures, improved, other) lists of one-line texts. A listed row that falls is reported in `other` as LISTED,
    not as a failure; a listed row's new error, broken trace, absence or rise to inf (ROSE) still fails. A row passing
    in both whose dB went from finite to +inf is ROSE (the baseline is stale: retake it), from +inf to finite LEFT_INF
    (an exact row is no longer exact); a listed row may leave inf (LISTED, as a listed fall)."""
    deviations = deviations or {}
    bm, cm = {r["seo"]: r for r in base}, {r["seo"]: r for r in cur}
    fails, better, other = [], [], []
    for seo, b in bm.items():
        c = cm.get(seo)
        if c is None:
            fails.append(f"MISSING {seo}: in the baseline, not in the current report")
            continue
        if not is_error(b) and is_error(c):
            fails.append(f"NEWERR {seo}: was {b['state']}, now {c['state']}: {c['error']}")
        elif passing(b) and not passing(c):
            if seo in deviations:
                name, why = deviations[seo]
                other.append(f"LISTED {seo}: was {fmt_rec(b)}, now {fmt_rec(c)} (deviation {name}: {why})")
            else:
                fails.append(f"FELL {seo}: was {fmt_rec(b)}, now {fmt_rec(c)} (bar {BAR:g} dB)")
        if b["trace"] == "exact" and c["trace"] != "exact" and not is_error(c):
            fails.append(f"TRACE {seo}: the print / host-send trace was line-exact, now {c['trace']}")
        if is_error(b) and not is_error(c):
            better.append(f"IMPROVED {seo}: was {b['state']}, now {fmt_rec(c)}")
        elif not passing(b) and passing(c):
            better.append(f"IMPROVED {seo}: was {fmt_rec(b)}, now {fmt_rec(c)}")
        if b["trace"] == "differs" and c["trace"] == "exact":
            better.append(f"IMPROVED {seo}: trace now line-exact")
        if not (b["state"] == c["state"] == "audible" and b["db"] is not None and c["db"] is not None):
            continue
        both_pass = passing(b) and passing(c)
        if both_pass and b["db"] != math.inf and c["db"] == math.inf:
            fails.append(f"ROSE {seo}: was {fmt(b['db'])}, now inf dB: retake the baseline (--write-baseline) "
                         "with this change")
        elif both_pass and b["db"] == math.inf and c["db"] != math.inf:
            if seo in deviations:
                name, why = deviations[seo]
                other.append(f"LISTED {seo}: was inf dB, now {fmt(c['db'])} dB (deviation {name}: {why})")
            else:
                fails.append(f"LEFT_INF {seo}: was inf, now {fmt(c['db'])} dB: the row is no longer exact")
        elif db_moved(b["db"], c["db"]):
            other.append(f"MOVED {seo}: {fmt(b['db'])} -> {fmt(c['db'])} dB")
    for seo in cm:
        if seo not in bm:
            other.append(f"NEW {seo}: {fmt_rec(cm[seo])} (not in the baseline)")
    return fails, better, other


TOL_DB = 0.1  # compare()'s MOVED tolerance: an audible row's dB moves when it changes by more than this


def db_moved(a, b):
    """Two dB values (None for a non-audible row) differ beyond TOL_DB; +-inf only equals itself, nan only nan."""
    if a is None or b is None:
        return a is not b
    if math.isnan(a) or math.isnan(b):
        return not (math.isnan(a) and math.isnan(b))
    if math.isinf(a) or math.isinf(b):
        return a != b
    return abs(a - b) > TOL_DB


def desc(rec):
    """A compact record -> "audible 95.12 dB, trace exact" / "silent, trace differs" / "refused, trace -"."""
    if rec is None:
        return "absent"
    v = f"audible {fmt(rec['db'])} dB" if rec["state"] == "audible" else rec["state"]
    return f"{v}, trace {rec['trace'] or '-'}"


def moved(base, cur):
    """base, cur: lists of compact records -> one "seo: old -> new" text per row (baseline order, then new rows) whose
    state, dB (beyond TOL_DB) or trace verdict changed, or which is in only one of the two."""
    bm, cm = {r["seo"]: r for r in base}, {r["seo"]: r for r in cur}
    out = []
    for seo in list(bm) + [s for s in cm if s not in bm]:
        b, c = bm.get(seo), cm.get(seo)
        if (b is None or c is None or b["state"] != c["state"] or b["trace"] != c["trace"]
                or db_moved(b["db"], c["db"])):
            out.append(f"{seo}: {desc(b)} -> {desc(c)}")
    return out


def tally(recs):
    n = {"audible": 0, "pass90": 0, "silent": 0, "error": 0, "refused": 0, "pd-timeout": 0, "pdlang-timeout": 0,
         "trace_exact": 0, "trace_differs": 0}
    for r in recs:
        n[r["state"]] += 1
        if r["state"] == "audible" and passing(r):
            n["pass90"] += 1
        if r["trace"]:
            n[f"trace_{r['trace']}"] += 1
    return n


def tally_text(recs):
    n = tally(recs)
    # a timeout count only when there is one, so a report with none reads as before the timeout states
    tmo = "".join(f", {n[s]} {s}" for s in TIMEOUT_STATES if n[s])
    return (f"{len(recs)} rows: {n['audible']} audible ({n['pass90']} >= {BAR:g} dB), "
            f"{n['silent']} silent on both sides, {n['refused']} refused, {n['error']} error{tmo}; traces "
            f"{n['trace_exact']} line-exact, {n['trace_differs']} differ")


def fmt(x):
    if x is None:
        return "-"
    if isinstance(x, float) and math.isinf(x):
        return "inf" if x > 0 else "-inf"
    if isinstance(x, float) and math.isnan(x):
        return "nan"
    return f"{x:.2f}"


def fmt_rec(rec):
    return f"{fmt(rec['db'])} dB" if rec["state"] == "audible" else rec["state"]


def line(r):
    pdr, m = r.get("pd") or {}, r.get("pdlang") or {}
    rec = summarize(r)
    td = m.get("trace_diff")
    tr = ("-" if "trace_lines" not in m else
          f"{m.get('pd_trace_lines', '?')}/{m['trace_lines']} " + ("same" if td is None else f"differs@{td['line']}"))
    # the name whole (a gate leg finds its row by the first field), padded to 34 so shorter names keep the columns
    cols = [r["seo"].ljust(34), (fmt(rec["db"]) if rec["state"] == "audible" else "-").rjust(8),
            ("silent" if pdr and max(pdr["peak"]) == 0.0 else ("-" if not pdr else "audible")).ljust(8), tr.ljust(18)]
    note = []
    if pdr.get("create_errors"):
        note.append(f"pd create_errors={pdr['create_errors']}")
    if pdr.get("send_fail"):
        note.append(f"pd send_fail={pdr['send_fail']}")
    if pdr.get("console"):
        note.append("pd-console: " + "; ".join(pdr["console"][:2]))
    if m.get("snr"):
        note.append("ch=" + "/".join(fmt(s) for s in m["snr"]))
    tv = m.get("trace_value")
    if tv is not None:  # a differing trace's by-value dB, its worst line and Pd's console posts
        note.append(f"value={fmt(tv['db'])}dB{'>=' if tv['db'] >= BAR else '<'}{BAR:g}")
        if tv["line"] is not None:
            note.append(f"value worst@{tv['line']}: pd {tv['pd']!r} pdlang {tv['pdlang']!r}")
        for side in ("pd", "pdlang"):
            if tv[f"{side}_console"]:
                note.append(f"{side} console ({len(tv[side + '_console'])}): " + "; ".join(tv[side + "_console"][:3]))
    note += r["errors"]
    return " ".join(cols) + " " + " | ".join(note)


def parse_trace_list(text):
    """{row: (verdict, cause)} from a trace list's text, `<row> exact` or `<row> differs|refused <cause>` per line, `#`
    starts a comment (the --trace-list file); or `<row> value <cause>`, a trace that is not
    line-exact but must be >= BAR dB by value (value_compare)."""
    out = {}
    for n, ln in enumerate(text.splitlines(), 1):
        ln = ln.split("#", 1)[0].strip()
        if not ln:
            continue
        parts = ln.split(None, 2)
        if parts[1:2] == ["exact"] and len(parts) == 2:
            out[parts[0]] = ("exact", "")
        elif len(parts) == 3 and parts[1] in ("differs", "refused", "value"):
            out[parts[0]] = (parts[1], parts[2])
        else:
            raise ValueError(f"trace list line {n}: want '<row> exact' or '<row> differs|refused|value <cause>', "
                             f"got {ln!r}")
    return out


def value_db(rec):
    """A compact record's by-value trace dB: inf for a line-exact trace, its "vdb" for a differing one."""
    if rec["trace"] == "exact":
        return math.inf
    v = rec.get("vdb")
    return -math.inf if v is None else v


def trace_gate(listed, recs):
    """(fails, notes) of the trace-list gate. A row listed `exact` fails unless its trace is line-exact; any
    row in error fails, a `refused` one unless it is listed refused; an unlisted or a missing row fails. A listed
    non-exact row that is now line-exact (or no longer refused) is a note, never a failure. A row
    listed `value` fails when its by-value dB (value_db) is below BAR."""
    fails, notes = [], []
    cur = {r["seo"]: r for r in recs}
    for seo, r in cur.items():
        if seo not in listed:
            fails.append(f"UNLISTED {seo}: {desc(r)} (every row is listed with its verdict)")
            continue
        v, cause = listed[seo]
        if r["state"] in ("error",) + TIMEOUT_STATES:
            fails.append(f"ERROR {seo}: {r['error']}")
        elif r["state"] == "refused" and v != "refused":
            fails.append(f"REFUSED {seo}: listed {v}, now refused: {r['error']}")
        elif v == "exact" and r["trace"] != "exact":
            fails.append(f"TRACE {seo}: listed line-exact, now {desc(r)}")
        elif v == "value" and value_db(r) < BAR:
            fails.append(f"VALUE {seo}: listed >= {BAR:g} dB by value ({cause}), now {fmt(value_db(r))} dB")
        elif v != "exact" and r["trace"] == "exact" and r["state"] != "refused":
            notes.append(f"IMPROVED {seo}: listed {v} ({cause}), now line-exact")
        elif v == "refused" and r["state"] != "refused":
            notes.append(f"IMPROVED {seo}: listed refused ({cause}), now {desc(r)}")
    for seo in listed:
        if seo not in cur:
            fails.append(f"MISSING {seo}: listed, not run")
    return fails, notes


# --------------------------------------------------------------------------- render files and their first difference
def _f32(path):
    data = Path(path).read_bytes()
    return struct.unpack(f"<{len(data) // 4}f", data[:len(data) // 4 * 4])


def read_pd_render(path, nch=2, bs=BS):
    """pd.f32 (per BS-sample tick: bs of channel 0, then bs of channel 1, ...) -> one list per channel."""
    v = _f32(path)
    out = [[] for _ in range(nch)]
    for base in range(0, len(v) - len(v) % (nch * bs), nch * bs):
        for c in range(nch):
            out[c].extend(v[base + c * bs: base + (c + 1) * bs])
    return out


def ctx_blocks(d, mode):
    """The host block sizes of a row's pdlang run: `<mode>.ctx_in.txt`'s `process <n>` lines (94 x HOST without it)."""
    p = Path(d) / f"{mode}.ctx_in.txt"
    if not p.is_file():
        return [HOST] * (NBLK * BS // HOST)
    return [int(t[1]) for t in (ln.split() for ln in p.read_text(errors="replace").splitlines())
            if len(t) == 2 and t[0] == "process"]


def read_ctx_render(path, blocks, nch=2):
    """<mode>.ctx.f32 (per host block of n frames: n of channel 0, then n of channel 1, ...) -> one list per channel.
    A short file gives the whole blocks it holds."""
    v = _f32(path)
    out, pos = [[] for _ in range(nch)], 0
    for n in blocks:
        if pos + nch * n > len(v):
            break
        for c in range(nch):
            out[c].extend(v[pos + c * n: pos + (c + 1) * n])
        pos += nch * n
    return out


def first_diff(a, b, tol=0.0):
    """The first index where a and b differ by more than tol (NaN differs from a number, not from NaN), or None."""
    for i, (x, y) in enumerate(zip(a, b)):
        if (x != x) != (y != y) or (x == x and y == y and abs(x - y) > tol):
            return i
    return None


def first_diff_lines(pch, lch, blocks, mode, tol=0.0, nch=2, bs=BS):
    """Per channel, where Pd's render (pch) and pdlang's (lch, in host blocks `blocks`) first differ: the frame,
    both values, its tick and host block (each with the frame's offset in it) and its index in each file."""
    out = []
    starts, s = [], 0
    for n in blocks:
        starts.append(s)
        s += n
    for c in range(nch):
        p, q = pch[c], lch[c]
        size = ("" if len(p) == len(q)
                else f" (lengths differ: pd {len(p)} frames, pdlang {len(q)}; compared {min(len(p), len(q))})")
        i = first_diff(p, q, tol)
        if i is None:
            within = "exactly" if tol == 0 else f"within {tol:g}"
            out.append(f"ch{c}: equal {within} over {min(len(p), len(q))} frames{size}")
            continue
        k = next(j for j in range(len(starts) - 1, -1, -1) if starts[j] <= i)
        n = blocks[k]
        tick = i // bs
        pd_at = tick * nch * bs + c * bs + i % bs
        ctx_at = nch * starts[k] + c * n + (i - starts[k])
        out.append(f"ch{c}: first difference at frame {i} ({i / SR:.6f} s; tick {tick} +{i % bs}, host block {k} "
                   f"+{i - starts[k]}): pd {p[i]!r} pdlang {q[i]!r} (diff {q[i] - p[i]:.3g}); pd.f32 sample {pd_at}, "
                   f"{mode}.ctx.f32 sample {ctx_at}{size}")
    return out


def first_diff_main(row, mode, work, tol):
    """`--first-diff ROW`: print first_diff_lines for a row's work dir; 0, or 2 when its files are missing."""
    d = Path(row) if Path(row).is_dir() else Path(work) / mode / row
    pf, lf = d / "pd.f32", d / f"{mode}.ctx.f32"
    miss = [str(f) for f in (pf, lf) if not f.is_file()]
    if miss:
        print(f"plibpd: --first-diff {row}: no {' / '.join(miss)} (a row's work dir is <work>/<mode>/<row>/; "
              f"--mode {mode}, --work {work})", file=sys.stderr)
        return 2
    blocks = ctx_blocks(d, mode)
    print(f"# plibpd first difference ({mode}) in {d}: pd.f32 per {BS}-sample tick, {mode}.ctx.f32 per host block "
          f"({len(blocks)} blocks), each channel-major")
    for t in first_diff_lines(read_pd_render(pf), read_ctx_render(lf, blocks), blocks, mode, tol):
        print(t)
    return 0


def row_name(path):
    """A row's name: its .pd's folder (`seo`, the row's work dir and baseline key)."""
    return Path(path).parent.name


def collisions(rows):
    """rows: .pd paths -> one text per name two or more rows share, `<name>: <path>, <path>...` (first-seen order)."""
    by = {}
    for p in rows:
        by.setdefault(row_name(p), []).append(p)
    return [f"{n}: {', '.join(ps)}" for n, ps in by.items() if len(ps) > 1]


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--rows", default=None,
                    help="one .pd path per line (default: tests/tools/plib/gate-patches.txt's). A row is named by its .pd's "
                         "folder (its work dir and baseline key), so put each probe in a folder of its own: a list "
                         "where two rows share a folder name (or a path) exits 2 before any render, "
                         "`plibpd: rows collide: <name>: <path>, <path>`")
    ap.add_argument("--only", action="append", default=[], metavar="ROW",
                    help="render only the row of this name (its .pd's folder) from the rows list (repeatable); the "
                         "baseline and trace list are read for these rows only; an unknown name exits 2")
    ap.add_argument("--mode", default="libpd")
    ap.add_argument("--bin", default=None)
    ap.add_argument("--pdlang-arg", action="append", default=[], metavar="ARG",
                    help="appended to pdlang's render-emit-ctx argv after -fcompat= (repeatable; e.g. "
                         "--pdlang-arg=--text-line-cap=128); default: none")
    ap.add_argument("--work", default=str(Path(os.environ.get("SCRATCH_DIR", "/tmp")) / "plibpd"))
    ap.add_argument("--jobs", type=int, default=8 if (os.cpu_count() or 1) >= 16 else 4)
    ap.add_argument("--pd-timeout", type=float, default=PD_TIMEOUT, metavar="SECONDS",
                    help=f"kill a Pd driver run past SECONDS and report its row `pd-timeout`, a failure of the row "
                         f"(default {PD_TIMEOUT:g})")
    ap.add_argument("--json", default=None, help="write the full per-row report here")
    ap.add_argument("--write-baseline", default=None, metavar="FILE", help="write the compact records (a baseline)")
    ap.add_argument("--baseline", default=None, metavar="FILE", help="gate against this baseline (exit 1 on a failure)")
    ap.add_argument("--note", default="", help="free text stored in --write-baseline's file (e.g. the master commit)")
    ap.add_argument("--deviations", default=None, metavar="FILE",
                    help="rows allowed to fall, '<row> <deviation-name> <reason>' (default: "
                         "tests/baselines/plibpd-deviations-<mode>.txt when it exists; 'none' reads no file)")
    ap.add_argument("--trace-list", default=None, metavar="FILE",
                    help="gate the print traces against FILE ('<row> exact' / '<row> differs|refused|value "
                         "<cause>'; exit 1 when an exact row differs, a value row is below 90 dB by value, "
                         "a row errors or a row is unlisted / missing)")
    ap.add_argument("--first-diff", default=None, metavar="ROW",
                    help="print, per channel, the first frame where a rendered row's pd.f32 and <mode>.ctx.f32 differ "
                         "(ROW: its work dir, or its name under <work>/<mode>/); renders nothing")
    ap.add_argument("--first-diff-tol", type=float, default=0.0, metavar="T",
                    help="--first-diff: a difference is |pdlang - pd| > T (default 0: exact)")
    a = ap.parse_args(argv)
    if a.first_diff:
        return first_diff_main(a.first_diff, a.mode, a.work, a.first_diff_tol)
    tlist = None
    if a.trace_list:
        try:
            tlist = parse_trace_list(Path(a.trace_list).read_text())
        except (OSError, ValueError, IndexError) as ex:
            print(f"plibpd: trace list {a.trace_list}: {ex}", file=sys.stderr)
            return 2
    devs = {}
    dpath = None if a.deviations == "none" else (Path(a.deviations) if a.deviations else deviations_path(a.mode))
    if a.baseline and dpath is not None and (a.deviations or dpath.is_file()):
        try:
            devs = parse_deviations(dpath.read_text())
        except (OSError, ValueError) as ex:
            print(f"plibpd: deviations {dpath}: {ex}", file=sys.stderr)
            return 2
    binp = a.bin
    if not binp:
        binp, why = _heavy()[0].default_bin(os.environ)
        if not binp:
            print(f"plibpd: {why}", file=sys.stderr)
            return 2
    base = None
    if a.baseline:
        try:
            base = json.loads(Path(a.baseline).read_text())
            if base.get("mode") != a.mode:
                print(f"plibpd: baseline {a.baseline} is for mode {base.get('mode')}, not {a.mode}", file=sys.stderr)
                return 2
        except (OSError, ValueError) as ex:
            print(f"plibpd: baseline {a.baseline}: {ex}", file=sys.stderr)
            return 2
    try:
        rows = ([ln.strip() for ln in Path(a.rows).read_text().splitlines() if ln.strip() and not ln.startswith("#")]
                if a.rows else default_rows())
    except Exception as ex:  # noqa: BLE001
        print(f"plibpd: runner error: {type(ex).__name__}: {ex}", file=sys.stderr)
        return 2
    # two rows of one name would share a work dir and a baseline key: refuse the list before anything renders
    clash = collisions(rows)
    if clash:
        for t in clash:
            print(f"plibpd: rows collide: {t}", file=sys.stderr)
        print(f"plibpd: {len(clash)} row name(s) shared; a row is named by its .pd's folder: give each its own folder",
              file=sys.stderr)
        return 2
    if a.only:
        names = {row_name(p) for p in rows}
        unknown = [n for n in dict.fromkeys(a.only) if n not in names]
        if unknown:
            src = a.rows or "the default rows (tests/tools/plib/gate-patches.txt)"
            for n in unknown:
                print(f"plibpd: --only {n}: no row of that name in {src}", file=sys.stderr)
            return 2
        keep = set(a.only)
        rows = [p for p in rows if row_name(p) in keep]
        if base is not None:
            base["rows"] = [r for r in base["rows"] if r["seo"] in keep]
        if tlist is not None:
            tlist = {k: v for k, v in tlist.items() if k in keep}
    try:
        missing = [p for p in rows if not Path(p).is_file()]
        if missing:
            raise RuntimeError(f"{len(missing)} row file(s) missing, e.g. {missing[0]} (PDLANG_PLIB_SRC; "
                               "ci/container.sh mounts the library)")
        out = Path(a.work) / a.mode
        out.mkdir(parents=True, exist_ok=True)
        drv = build_driver(out)
        with ThreadPoolExecutor(max_workers=max(1, a.jobs)) as ex:
            res = list(ex.map(one, [(str(binp), drv, out, p, a.mode, list(a.pdlang_arg), a.pd_timeout) for p in rows]))
    except Exception as ex:  # noqa: BLE001
        print(f"plibpd: runner error: {type(ex).__name__}: {ex}", file=sys.stderr)
        return 2
    print(f"# plibpd.py --mode {a.mode}: {len(res)} rows, 94 x 512 frames at 48 kHz, plib events + adc input on both sides")
    print("# patch                               worst-dB  pd       trace(pd/pdlang)   notes")
    for r in res:
        print(line(r))
        for e in r["errors"]:
            if "\n" in e:
                print("    " + e.replace("\n", "\n    "))
    recs = records(res)
    if base is not None:
        mv = moved(base["rows"], recs)
        for t in mv:
            print(f"plibpd moved ({a.mode}): {t}")
        print(f"plibpd moved ({a.mode}): {len(mv)} row(s) changed vs {a.baseline}")
        print(f"plibpd baseline ({a.mode}): {tally_text(base['rows'])}")
    print(f"plibpd ({a.mode}): {tally_text(recs)}")
    for t in segser_lines(res, a.mode):  # report-only
        print(t)
    if a.json:
        Path(a.json).write_text(json.dumps(res, indent=1, default=str))
    if a.write_baseline:
        Path(a.write_baseline).write_text(baseline_text(a.mode, a.note, recs))
    if tlist is not None:
        tf, tn = trace_gate(tlist, recs)
        for t in tn + tf:
            print(f"plibpd trace list ({a.mode}): {t}")
        nx = sum(1 for v, _ in tlist.values() if v == "exact")
        nv = sum(1 for v, _ in tlist.values() if v == "value")
        print(f"plibpd trace list ({a.mode}): {len(tf)} failure(s), {len(tn)} improvement(s); {nx} of {len(tlist)} "
              f"rows listed line-exact, {nv} listed >= {BAR:g} dB by value in {a.trace_list}")
        if tf:
            return 1
    if base is None:
        return 0
    fails, better, other = compare(base["rows"], recs, devs)
    for t in other + better + fails:
        print(f"plibpd gate ({a.mode}): {t}")
    nl = sum(1 for t in other if t.startswith("LISTED "))
    dtxt = f" ({len(devs)} listed in {dpath})" if devs else ""
    print(f"plibpd gate ({a.mode}): {len(fails)} failure(s), {len(better)} improvement(s), {nl} listed fall(s) "
          f"vs {a.baseline}{dtxt}")
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
