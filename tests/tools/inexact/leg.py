#!/usr/bin/env python3
"""The tolerance leg of the inexact build flags (docs/DESIGN-inexact.md sections 1 and 4): one verdict per row and a
summary; `ci/run.sh inexact [--spec SPEC] [--rows FILE]` runs it in the image, report-only, and `full`'s
inexact-gate leg runs it with `--gate` on GATED_SPECS (a library / FM row without a patch-level limit that is not
REPORT_ONLY is then NO-LIMIT, a failure).

A spec is `mode[+flag...]` (tests/tools/irdiff_mode.sh's form; flag_arg(): `pdlang+fmath=host` is `-fcompat=pdlang
-fmath=host`, `hvcc+fast-math` is `-fcompat=hvcc -ffast-math`).
inexact(spec) is the rule of section 1, the one function this runner and its self-test (tests/tools/inexact/test_leg.py)
share: `fmath=host` among the flags, or `fprecision=single` in a pd mode (libpd, pdlang). An exact spec is refused
here (exit 2): the exact gates judge it.

Per row, with ONE pdlang binary (the public driver, `pdlang -c`, which takes the `-f` flags):
  reference   the default spec of the same mode, ref_spec(): the inexact flags dropped, the others kept
  candidate   the spec; with fmath=host linked with --hostmath (libowl_hostmath.a, tests/tools/inexact/build_owl_hostmath.sh)
              ahead of libm, so its pdlang_* imports are OwlProgram's kernels (the firmware-size tables)
each linked with tests/tools/pdlang_param_shim.c (the ctx ABI) and run twice on the same event script: the audio run and
the print / host-send trace run. The two renders go to tolerance.compare() (tests/tools/inexact/tolerance.py: SER, max
absolute / relative error, cents, phase, spectrum) and each channel is judged by the row's checks; the two traces
are compared line by line (plibpd.trace_diff), reported and never part of the verdict: a print of a maths result
may move, any other trace line must not.

Rows. A rows file (`--rows FILE`) has one row a line, tab-separated: row, kind, patch (`#` starts a comment).
  kind    plib:  plibpd's driven events and audio input, 94 x 512 frames
          fm:    no events, no input, 750 ticks of 64 (FascinationMachine at 1 s, as tests/tools/fmpd.py)
  patch   relative to the rows file's directory, or absolute; each row's patch in a folder of its own (its name)
Every row's channels are judged by its patch-level limit. This leg runs no probe: the inexact probes of the objects
measured on the pedal are compliance-suite rows under every gated spec (tests/cases/inexact.mk: the
`-fsingle`, `-fmathowl` and `-fsingleowl` rows, judged by tests/checks/tol against kernel limits that
tests/tools/test_inexact.py holds equal to tests/tools/inexact/limits.tsv's, the file `tolerance.py --limits --kernel` reads).
Default: the OWL
library rows (tests/tools/plib/gate-patches.txt under $PDLANG_PLIB_SRC) that selected_by() picks: the candidate object
has an undefined pdlang_* maths import (`nm -u`; imports()), or, a spec without fmath=host, a transcendental libm
call; under fprecision=single also a candidate object that differs from the one without the flag (the flag reaches
a kernel with no maths call). Then FascinationMachine I-V and fmpd's longer rows (tests/tools/fmpd.py
GATE_ROWS under $PDLANG_FM_SRC); an input that is not mounted is said so and its rows skipped. `--rows FILE`
replaces the default set; `--only ROW` (repeatable) keeps only the named rows of the chosen set, e.g. one library
row by its name with no rows file (an unknown name: exit 2; not with --gate). A row is judged by its patch-level limit, the `<spec>/<row>` line of
--patch-limits (tests/fixtures/inexact/patch-limits.tsv): UNSET when it has none.

Verdicts: PASS, FAIL (a checked measure out of its limit), UNSET (no patch-level limit: measures only), REFUSED (the
reference build refuses the patch: the mode does not compile it), UNSUPPORTED (the driver refuses the spec's flag:
its error is shown), LIBM-LEFT (fmath=host: a transcendental libm call left in the candidate, a maths call the map does not see),
UNSELECTED (a library row selected_by() does not pick: not run), ERROR. A spec without fmath=host
(`fprecision=single` alone) calls the float libm functions by design: it has no LIBM-LEFT verdict.
Exit 0 when no row is FAIL / ERROR / LIBM-LEFT (and under --gate NO-LIMIT), 1 otherwise, 2 on a usage
or runner error; an output (--json, --write-patch-limits) that cannot be written is a usage error, before any
render.

Times. Each row line ends with the row's wall time per phase, `(compile 12.3 s, render 4.1 s, compare 0.5 s)`
(one(): every `pdlang -c`; the events script, links and runs; the tolerance compare and trace diff), and a
`inexact (<spec>): leg N s for R rows ...` line gives the leg's wall time, each phase summed over the rows, and the
compile time of the UNSELECTED rows (compiled for their selection, never rendered nor printed).

`--write-patch-limits FILE` writes a proposed patch-level limit per library / FM row from this run (propose()); the
committed file is that output, reviewed (docs/DESIGN-inexact.md section 4).

Not the device's map (perturb_source(); the header line says so): `--owl-tables fallback` (OwlProgram's fallback
tables) and `--err-scale K` (each kernel's error times K) are the negative control of the patch-level limits, a run
that must FAIL every row whose import reaches its output; `--libm NAME,...` sends those imports to libm (which
import moves a row). Their work dir is `<spec>+<perturbation>`.

  python3 tests/tools/inexact/leg.py --bin PDLANG --hostmath LIB.a [--spec SPEC] [--rows FILE] [--only ROW]... [--work DIR]
      [--json OUT]
"""
import argparse
import contextlib
import json
import math
import os
import re
import subprocess
import sys
import time
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
HARNESS = HERE.parent
sys.path.insert(0, str(HARNESS))
sys.path.insert(0, str(HARNESS / "plib"))
sys.path.insert(0, str(HERE))
import tolerance as T  # noqa: E402  (stdlib + pdref / sweep / harness by import: no container path at import)

DATA = HARNESS.parent / "fixtures" / "inexact"
PATCH_LIMITS = DATA / "patch-limits.tsv"
SR = 48000
PD_MODES = ("libpd", "pdlang")
MODES = ("hvcc", "libpd", "pdlang")
INEXACT_FLAGS = ("fmath=host", "fprecision=single")
FM_BS, FM_NBLK = 64, 750
# The libm functions -fmath=host turns into imports (pdlang_codegen::compile::hostmath::HOST_MATHS); a candidate
# that still calls one of them (or its float twin) has a maths call the map does not see.
HOST_MATHS = ("exp", "exp2", "expm1", "log", "log2", "log10", "log1p", "pow", "sin", "cos", "tan", "asin", "acos",
              "atan", "atan2", "sinh", "cosh", "tanh", "asinh", "acosh", "atanh", "cbrt", "erf", "erfc")
LIBM_RE = re.compile(r"^(?:%s)f?$" % "|".join(HOST_MATHS))
BAD = ("FAIL", "ERROR", "LIBM-LEFT")
# The specs `full` gates (ci/run.sh inexact_gate_run, `--gate`): every library / FM row of theirs has a patch-level
# limit (docs/DESIGN-inexact.md section 4.3), but the REPORT_ONLY rows. Under the fmath=host specs the negative
# control breaks each row whose import reaches the output; the single-only specs' limits bound the binary32 change.
GATED_SPECS = ("pdlang+fmath=host", "libpd+fmath=host", "hvcc+fmath=host", "pdlang+fprecision=single",
               "libpd+fprecision=single", "pdlang+fprecision=single+fmath=host", "libpd+fprecision=single+fmath=host")
# (spec, row): no patch-level limit, by design: measures that the negative control does not move (Liches_Brew_v1
# diverges from the reference within 0.3 s under any map; it renders identically under the single-only specs, which
# gate it)
REPORT_ONLY = tuple((s, "Liches_Brew_v1") for s in GATED_SPECS if "fmath=host" in s) + \
    (("hvcc+fmath=host", "Harmonic_Sweep"),)


# ---------------------------------------------------------------- the spec (pure)

def parse_spec(spec):
    """`mode[+flag...]` -> (mode, [flag...]); ValueError on an unknown mode or a malformed spec (irdiff_mode.sh's
    spec_ok: flags of letters, digits, `-` and `=`, none empty)."""
    if not re.fullmatch(r"[a-z]+(\+[A-Za-z0-9=-]+)*", spec or ""):
        raise ValueError(f"spec {spec!r}: expected mode[+flag...] (e.g. pdlang+fmath=host)")
    mode, *flags = spec.split("+")
    if mode not in MODES:
        raise ValueError(f"spec {spec!r}: unknown mode {mode!r} (one of {', '.join(MODES)})")
    # an inexact flag's leading `f` is optional, as in irdiff_mode.sh's spec_flags: `math=host` is `fmath=host`
    return mode, [f"f{f}" if re.match(r"(?:math|precision)=", f) else f for f in flags]


def canon_spec(spec):
    """A spec with its inexact flags written in full (`pdlang+math=host` -> `pdlang+fmath=host`)."""
    mode, flags = parse_spec(spec)
    return "+".join([mode] + flags)


def inexact(spec):
    """docs/DESIGN-inexact.md section 1: `fmath=host` in the flags, or `fprecision=single` in a pd mode."""
    return "fmath=host" in parse_spec(spec)[1] or single(spec)


def ref_spec(spec):
    """The default spec of the same mode: the inexact flags (INEXACT_FLAGS) dropped, any other flag kept."""
    mode, flags = parse_spec(spec)
    return "+".join([mode] + [f for f in flags if f not in INEXACT_FLAGS])


def single(spec):
    """`fprecision=single` in a pd mode: the flag changes the build (in hvcc mode it is the mode itself)."""
    mode, flags = parse_spec(spec)
    return "fprecision=single" in flags and mode in PD_MODES


def double_spec(spec):
    """The spec with `fprecision=single` dropped (the library rows' selection under a single spec compares the two
    objects)."""
    mode, flags = parse_spec(spec)
    return "+".join([mode] + [f for f in flags if f != "fprecision=single"])


def flag_arg(flag):
    """One spec flag's driver option, as tests/tools/irdiff_mode.sh's spec_flags writes it. docs/DESIGN-inexact.md names
    the inexact flags by their option without the dash (`fmath=host` is `-fmath=host`, `fprecision=single` is
    `-fprecision=single`; their `f` is optional: `math=host` is `-fmath=host` too); any other flag is `-f<flag>`
    (`fast-math` is `-ffast-math`)."""
    return f"-{flag}" if re.match(r"f(?:math|precision)=", flag) else f"-f{flag}"


def driver_args(spec):
    """The driver's flags of a spec: `-fcompat=<mode>`, then flag_arg() per flag in order."""
    mode, flags = parse_spec(spec)
    return [f"-fcompat={mode}"] + [flag_arg(f) for f in flags]


# ---------------------------------------------------------------- rows (pure)

KINDS = ("plib", "fm")


def parse_rows(text, base):
    """A rows file -> [{"row", "kind", "patch"}]; a relative patch path is taken from `base`. ValueError
    ("line N: ...") on a wrong field count, an unknown kind or a row named twice."""
    out, seen = [], set()
    for n, raw in enumerate(text.splitlines(), 1):
        line = raw.split("#", 1)[0].rstrip()
        if not line.strip():
            continue
        f = line.split("\t")
        if len(f) != 3:
            raise ValueError(f"line {n}: {len(f)} fields, expected 3 (row, kind, patch), tab-separated")
        row, kind, patch = (x.strip() for x in f)
        if kind not in KINDS:
            raise ValueError(f"line {n}: kind {kind!r} is not {' or '.join(KINDS)}")
        if row in seen:
            raise ValueError(f"line {n}: row {row!r} named twice")
        seen.add(row)
        p = Path(patch)
        out.append({"row": row, "kind": kind, "patch": str(p if p.is_absolute() else Path(base) / p)})
    return out


def only_rows(rows, names, source):
    """`--only NAME...`: the rows named, in the rows' own order. ValueError naming each name `rows` lacks (`source`
    says which row set was read)."""
    have = {r["row"] for r in rows}
    unknown = [n for n in names if n not in have]
    if unknown:
        raise ValueError(f"--only: no row {', '.join(repr(n) for n in unknown)} in {source} ({len(rows)} rows)")
    want = set(names)
    return [r for r in rows if r["row"] in want]


def patch_key(spec, row):
    """A row's line name in the patch-level limits file."""
    return f"{spec}/{row}"


def channel_limits(spec, patch_limits, row, nch):
    """{channel: (label, limits)} of a row: every channel held to the row's patch-level limit (tolerance.combine of
    its one line), or None when the patch-level file has no line for (spec, row)."""
    key = patch_key(spec, row)
    if key not in patch_limits:
        return None
    lim = T.combine(patch_limits, [key])
    return {ch: (key, lim) for ch in range(nch)}


def judge(report, chlims):
    """(verdict, failures, unchecked) of a tolerance.compare report against channel_limits(): PASS when every
    checked measure of every checked channel holds."""
    fails, unchecked = [], []
    for ch, (_, lim) in sorted(chlims.items()):
        if ch >= len(report["channels"]):
            fails.append(f"ch{ch}: no such channel")
            continue
        _, f, u = T.verdict({"channels": [report["channels"][ch]]}, lim)
        fails += [re.sub(r"^ch0 ", f"ch{ch} ", x) for x in f]
        unchecked += [re.sub(r"^ch0 ", f"ch{ch} ", x) for x in u]
    return ("FAIL" if fails else "PASS"), fails, unchecked


# ---------------------------------------------------------------- objects (pure)

def undefined(nm_text):
    """`nm -u` output -> the undefined symbol names (the last field of each line)."""
    return sorted({ln.split()[-1] for ln in nm_text.splitlines() if ln.strip()})


def imports(nm_text):
    """The pdlang_* maths imports among an object's undefined symbols: every `pdlang_` name but the host hooks
    (`pdlang_host_*`: print, send). This is the library rows' selection: a row runs when its candidate has one."""
    return [s for s in undefined(nm_text) if s.startswith("pdlang_") and not s.startswith("pdlang_host_")]


def libm_left(nm_text):
    """The transcendental libm functions (HOST_MATHS, double or float) among an object's undefined symbols."""
    return [s for s in undefined(nm_text) if LIBM_RE.match(s)]


def maths_calls(nm_text, spec):
    """The maths calls that select a library row under a spec: the pdlang_* imports with fmath=host, else (a
    `fprecision=single` spec alone, whose float libm calls are by design) the transcendental libm calls."""
    return imports(nm_text) if "fmath=host" in parse_spec(spec)[1] else libm_left(nm_text)


def selected_by(nm_text, spec, cand, double_obj):
    """Why a library row runs under a spec, or None (UNSELECTED): "maths" when its candidate has a maths call
    (maths_calls()); else, under a single spec, "precision" when the candidate object differs from the object of
    double_spec() (`double_obj()`: its path, or None when that build is refused), the flag reaching a kernel that
    calls no maths function (vd~, tabosc4~, control line, ...). Objects are compared byte for byte: the driver's
    output depends only on the patch and the flags."""
    if maths_calls(nm_text, spec):
        return "maths"
    if single(spec):
        other = double_obj()
        if other is not None and Path(cand).read_bytes() != Path(other).read_bytes():
            return "precision"
    return None


def unsupported(stderr, spec):
    """The driver's error when it refuses one of the spec's flags (the flag's text in an `error:` line), else None."""
    _, flags = parse_spec(spec)
    opts = [flag_arg(f).split("=")[0] for f in flags]
    for ln in stderr.splitlines():
        if "error:" in ln and any(o in ln for o in opts):
            return ln.strip()
    return None


# ---------------------------------------------------------------- patch-level limits (pure)

def _up2(x):
    """x rounded up to two significant digits."""
    if x <= 0:
        return 0.0
    e = math.floor(math.log10(x)) - 1
    return math.ceil(x / 10 ** e - 1e-9) * 10 ** e


SER_CAP = 200.0  # a patch-level SER limit never asks for more than this (an inf row: the renders are identical)


def propose(report):
    """A patch-level limit from one measured row: twice the measured error, rounded (SER: the worst channel's dB
    less 6.02 dB, rounded down, at most SER_CAP; spec_max_db: twice the worst loud band difference, rounded up to two
    digits, at least 0.001 dB; max_cents: twice the worst cents over the tonal windows, two digits up, when a channel
    has one). max_abs / max_rel are not set: through filters and feedback a sample-wise bound is the SER."""
    chans = report["channels"]
    lim = {m: None for m in T.MEASURES}
    for m, vals in (("ser_min_db", [c["ser"] for c in chans]),
                    ("mag_min_db", [(c.get("mag") or {}).get("min_db") for c in chans])):
        vals = [v for v in vals if v is not None]
        if not vals:
            continue
        v = min(vals)
        if math.isfinite(v):
            lim[m] = min(SER_CAP, math.floor(v - 20 * math.log10(2)))
        elif v > 0:
            lim[m] = SER_CAP
    loud = [(c.get("spec") or {}).get("loud") for c in chans]
    loud = [x for x in loud if x is not None and math.isfinite(x)]
    if loud:
        lim["spec_max_db"] = max(0.001, _up2(2 * max(loud)))
    cents = [c["pitch"]["max_cents"] for c in chans if c["pitch"]["max_cents"] is not None]
    if cents:
        lim["max_cents"] = max(1e-6, _up2(2 * max(cents)))
    return lim


def gate_verdicts(res, spec):
    """`--gate`: each UNSET row (a library / FM row without a patch-level limit) that is not REPORT_ONLY under the
    spec becomes NO-LIMIT, so a row that newly imports a maths function cannot pass the gate unjudged."""
    out = []
    for r in res:
        if r["verdict"] == "UNSET" and (spec, r["row"]) not in REPORT_ONLY:
            r = dict(r, verdict="NO-LIMIT", error="no patch-level limit (tests/fixtures/inexact/patch-limits.tsv)")
        out.append(r)
    return out


def limit_line(key, lim):
    return "\t".join([key] + ["-" if lim[m] is None else f"{lim[m]:g}" for m in T.MEASURES])


# ---------------------------------------------------------------- perturbations of the map (pure)

OWL_TABLES = ("firmware", "fallback")
# the imports the OWL map sends to an OwlProgram kernel (owl_hostmath.c), and that kernel (binary32)
KERNELS = {"exp": "fast_expf", "pow": "fast_powf", "log": "fast_logf", "log2": "fast_log2f", "log10": "fast_log10f",
           "sin": "arm_sin_f32", "cos": "arm_cos_f32"}
MAPPED = tuple(KERNELS)
TWO_ARGS = ("pow", "atan2")


def parse_libm(text):
    """`--libm` -> the import names (`powf`, `cos`, ...) to send to libm; ValueError on a name the map does not
    send to an OwlProgram kernel (MAPPED, at either width)."""
    out = [x for x in (text or "").split(",") if x]
    for x in out:
        if not (x in MAPPED or (x.endswith("f") and x[:-1] in MAPPED)):
            raise ValueError(f"--libm {x!r}: not an import the OWL map sends to a kernel "
                             f"({', '.join(MAPPED)}, or its float twin with an `f`)")
    return out


def _import(x):
    """An import name (`powf`, `cos`) -> (base name, C type, argument list, call arguments)."""
    t = "float" if x.endswith("f") and x[:-1] in MAPPED else "double"
    base = x[:-1] if t == "float" else x
    if base in TWO_ARGS:
        return base, t, f"{t} x, {t} y", ["x", "y"]
    return base, t, f"{t} x", ["x"]


def perturb_source(tables, libm, scale=1.0):
    """The C source linked ahead of libowl_hostmath.a (with --allow-multiple-definition, so its definitions win)
    for a run that is not the device's map, or None for the plain map:
      tables "fallback"  OwlProgram's committed fallback tables (pow 64, log 256 entries) from start-up: the exp /
                         pow / log kernels' error about 30 times the firmware tables' (docs/DESIGN-inexact.md
                         section 3), the negative control of the patch-level limits (section 4.3)
      scale K != 1       every import with a kernel returns libm + K * (kernel - libm) at its own width, the map's
                         error times K: the negative control for the sin / cos kernels (CMSIS-DSP tables, which no
                         table set changes)
      libm [NAME...]     those imports call the libm function of their width (a diagnosis: which import moves a
                         row); they take no scale."""
    if tables not in OWL_TABLES:
        raise ValueError(f"--owl-tables {tables!r}: one of {', '.join(OWL_TABLES)}")
    if not (math.isfinite(scale) and scale > 0):
        raise ValueError(f"--err-scale {scale!r}: a positive number")
    if tables == "firmware" and not libm and scale == 1.0:
        return None
    out = ["#include <math.h>", '#include "owl_hostmath.h"']
    out += [f"float {k}({'float x, float y' if b in TWO_ARGS else 'float x'});" for b, k in KERNELS.items()]
    which = "OWL_TABLES_FALLBACK" if tables == "fallback" else "OWL_TABLES_FIRMWARE"
    out.append(f"__attribute__((constructor)) static void pdlang_leg_tables(void) {{ owl_hostmath_tables({which}); }}")
    for x in libm:
        _, t, args, call = _import(x)
        out.append(f"{t} pdlang_{x}({args}) {{ return {x}({', '.join(call)}); }}")
    if scale != 1.0:
        for b, k in KERNELS.items():
            for x in (b + "f", b):
                if x in libm:
                    continue
                _, t, args, call = _import(x)
                kc = ", ".join(c if t == "float" else f"(float){c}" for c in call)
                lc = ", ".join(call)
                out.append(f"{t} pdlang_{x}({args}) {{ {t} l = {x}({lc}); "
                           f"return l + ({t}){scale!r} * (({t}){k}({kc}) - l); }}")
    return "\n".join(out) + "\n"


# ---------------------------------------------------------------- rendering (the image)

def _heavy():
    import pdref as P  # noqa: E402
    import param_vectors as pv  # noqa: E402
    import plib_report as PR  # noqa: E402
    import plibpd as L  # noqa: E402
    return P, pv, PR, L


def script_of(row, d):
    """The shim's stdin for a row (bytes) and the events' source."""
    P, pv, PR, L = _heavy()
    if row["kind"] == "fm":
        lines, _, _ = P.ctx_script([], FM_BS * FM_NBLK, FM_BS)
        return ("\n".join(lines) + "\n").encode(), "none"
    pd = Path(row["patch"])
    src, over = L.events_file(pd, PR.HERE)
    if over is not None:
        text = over.read_text()
    elif L.no_receivers(pd):
        text, src = PR.gen_events([])[0], "generated"
    else:
        text = PR.gen_events(PR.probe_ref(pd, d / "probe")["recv"])[0]
    (d / "plib_events.txt").write_text(text)
    adc = pv.write_adc_input(d)
    return pv.add_input(pv.resolve_events(d / "plib_events.txt"), adc.read_bytes()), src


def compile_obj(binp, pd, spec, o):
    # `--host-receive-all`: the row's events address its plain receives, as the reference's render command (which exposes
    # every receive) builds them.
    p = subprocess.run([str(binp), "-c"] + driver_args(spec) + ["--host-receive-all", str(pd), "-o", str(o)],
                       capture_output=True,
                       text=True, timeout=600)
    nm = subprocess.run(["nm", "-u", str(o)], capture_output=True, text=True).stdout if p.returncode == 0 else ""
    return p.returncode, p.stderr, nm


def run_obj(o, d, tag, script, link):
    """Link o with the ctx shim (+ link), run the audio and the trace runs -> (channels, trace lines)."""
    P, pv, _, L = _heavy()
    exe = d / f"{tag}.exe"
    lk = subprocess.run(["gcc", "-O2", "-o", str(exe), str(HARNESS / "pdlang_param_shim.c"), str(o)] + link + ["-lm"],
                        capture_output=True, text=True)
    if lk.returncode:
        raise RuntimeError(f"{tag} link: {lk.stderr.strip()[-400:]}")
    a = subprocess.run([str(exe), "audio"], input=script, capture_output=True, timeout=600)
    if a.returncode:
        raise RuntimeError(f"{tag} audio run rc={a.returncode}: {a.stderr.decode(errors='replace')[-300:]}")
    (d / f"{tag}.f32").write_bytes(a.stdout)
    chs = [list(c) for c in pv.decode_audio(a.stdout, pv.blocks_of(script))]
    t = subprocess.run([str(exe), str(SR)], input=script, capture_output=True, timeout=600)
    if t.returncode:
        raise RuntimeError(f"{tag} trace run rc={t.returncode}")
    tr = L.pdlang_trace(P.ctx_prints(t.stdout.decode(errors="replace"), SR))
    (d / f"{tag}.trace.txt").write_text("\n".join(tr) + "\n")
    return chs, tr


PHASES = ("compile", "render", "compare")


class Clock:
    """A row's wall time per phase (PHASES, seconds): `with clock("render"): ...` adds the block's time."""

    def __init__(self):
        self.s = {p: 0.0 for p in PHASES}

    @contextlib.contextmanager
    def __call__(self, phase):
        t0 = time.monotonic()
        try:
            yield
        finally:
            self.s[phase] += time.monotonic() - t0


def one(job):
    """One row -> its record (errors as text, never raised); `times`: its wall time per phase (PHASES): compile (every
    pdlang -c and its nm), render (the events script, each link and run), compare (tolerance.compare and the trace
    diff)."""
    row, binp, hostmath, spec, work, select, patch_limits, perturb = job
    r = {"row": row["row"], "kind": row["kind"], "patch": row["patch"], "spec": spec, "verdict": None, "errors": []}
    clock = Clock()
    try:
        return _one(r, row, binp, hostmath, spec, work, select, patch_limits, perturb, clock)
    finally:
        r["times"] = dict(clock.s)


def _one(r, row, binp, hostmath, spec, work, select, patch_limits, perturb, clock):
    d = Path(work) / row["row"]
    d.mkdir(parents=True, exist_ok=True)
    pd = Path(row["patch"])

    def cc(s, o):
        with clock("compile"):
            return compile_obj(binp, pd, s, o)
    try:
        rc, err, nm = cc(spec, d / "cand.o")
        if rc:
            why = unsupported(err, spec)
            rrc, rerr, _ = cc(ref_spec(spec), d / "ref.o")
            if why:
                r.update(verdict="UNSUPPORTED", error=why)
            elif rrc:
                r.update(verdict="REFUSED", error=_first_error(rerr))
            else:
                r.update(verdict="ERROR", error=f"candidate refused, reference compiled: {_first_error(err)}")
            return r
        r["imports"], r["libm_left"] = imports(nm), libm_left(nm)
        host = "fmath=host" in parse_spec(spec)[1]
        rrc, rerr, _ = cc(ref_spec(spec), d / "ref.o")
        if select:
            r["selected_by"] = selected_by(nm, spec, d / "cand.o", lambda: _double_obj(cc, spec, d, rrc))
            if r["selected_by"] is None:
                r["verdict"] = "UNSELECTED"
                return r
        if rrc:
            r.update(verdict="ERROR", error=f"reference refused, candidate compiled: {_first_error(rerr)}")
            return r
        if host and r["libm_left"]:
            r.update(verdict="LIBM-LEFT", error=",".join(r["libm_left"]))
            return r
        with clock("render"):
            script, r["events_source"] = script_of(row, d)
            (d / "script.txt").write_bytes(script)
            link = [str(hostmath)] if "fmath=host" in parse_spec(spec)[1] else []
            if link and perturb:
                (d / "perturb.c").write_text(perturb)
                link = [str(d / "perturb.c"), f"-I{HERE}", "-Wl,--allow-multiple-definition"] + link
            rch, rtr = run_obj(d / "ref.o", d, "ref", script, [])
            cch, ctr = run_obj(d / "cand.o", d, "cand", script, link)
        with clock("compare"):
            _, _, _, L = _heavy()
            r["trace_lines"] = [len(rtr), len(ctr)]
            r["trace_diff"] = L.trace_diff(rtr, ctr)
            rep = T.compare(rch, cch, SR)
        r["report"] = {"channels": rep["channels"]}
        chl = channel_limits(spec, patch_limits, row["row"], len(rch))
        r["proposed"] = propose(rep)
        if chl is None:
            r["verdict"] = "UNSET"
            return r
        v, fails, unc = judge(rep, chl)
        r.update(verdict=v, failures=fails, unchecked=unc, limits={ch: lbl for ch, (lbl, _) in chl.items()})
    except Exception as ex:  # noqa: BLE001
        r.update(verdict="ERROR", error=f"{type(ex).__name__}: {ex}"[:600])
    return r


def _double_obj(cc, spec, d, ref_rc):
    """The object of double_spec(spec) (selected_by()): the reference's when the two specs are one, else built into
    `double.o` by `cc(spec, out)` (one()'s timed compile_obj); None when that build is refused."""
    if double_spec(spec) == ref_spec(spec):
        return None if ref_rc else d / "ref.o"
    rc, _, _ = cc(double_spec(spec), d / "double.o")
    return None if rc else d / "double.o"


def _first_error(text):
    return next((ln.strip() for ln in text.splitlines() if "error" in ln), (text.strip().splitlines() or ["?"])[0])


# ---------------------------------------------------------------- default rows (the image)

def library_rows():
    """(rows, note): the plibpd gate rows as `plib` rows judged by their patch limit, or ([], why) when the library
    is not mounted."""
    src = os.environ.get("PDLANG_PLIB_SRC")
    if not src or not Path(src).is_dir():
        return [], f"OWL library rows: not mounted (PDLANG_PLIB_SRC={src or '(unset)'})"
    _, _, _, L = _heavy()
    return [{"row": Path(p).parent.name, "kind": "plib", "patch": p} for p in L.default_rows()], None


def fm_rows():
    """(rows, note): fmpd's GATE_ROWS of FascinationMachine at 1 s, or ([], why) when it is not mounted. Only the
    750-tick rows: the leg renders FM at FM_NBLK ticks."""
    src = os.environ.get("PDLANG_FM_SRC")
    if not src or not Path(src).is_dir():
        return [], f"FascinationMachine rows: not mounted (PDLANG_FM_SRC={src or '(unset)'})"
    import fmpd as F  # noqa: E402
    return [{"row": row, "kind": "fm", "patch": str(Path(src) / f)}
            for row, f, n in F.GATE_ROWS if n == FM_NBLK], None


# ---------------------------------------------------------------- text

def _num(x):
    if x is None:
        return "-"
    if isinstance(x, float) and not math.isfinite(x):
        return "inf" if x > 0 else "-inf" if x < 0 else "nan"
    return f"{x:.3g}"


def times_text(r):
    """A row's wall times, the end of its row line: `(compile 12.3 s, render 4.1 s, compare 0.5 s)`; "" without
    `times`."""
    t = r.get("times")
    if not t:
        return ""
    return "(" + ", ".join(f"{p} {t.get(p, 0.0):.1f} s" for p in PHASES) + ")"


def time_summary(spec, res, wall, jobs):
    """The per-spec total line: the leg's wall time and each phase summed over its rows (CPU-side: the rows run
    `jobs` at a time), with the compile time of the UNSELECTED rows (compiled to be selected, never rendered)."""
    tot = {p: sum((r.get("times") or {}).get(p, 0.0) for r in res) for p in PHASES}
    uns = sum((r.get("times") or {}).get("compile", 0.0) for r in res if r["verdict"] == "UNSELECTED")
    return (f"inexact ({spec}): leg {wall:.0f} s for {len(res)} rows at --jobs {jobs}; summed over the rows: "
            + ", ".join(f"{p} {tot[p]:.1f} s" for p in PHASES)
            + f" (compile of the UNSELECTED rows {uns:.1f} s)")


def row_line(r):
    line = _row_line(r)
    tt = times_text(r)
    return f"{line} {tt}" if tt else line


def _row_line(r):
    head = f"{r['row'][:30]:<30} {r['kind']:<5} {r['verdict']:<11}"
    if "report" not in r:
        return head + " " + (r.get("error") or "")
    parts = [f"imports={','.join(x[len('pdlang_'):] for x in r['imports']) or '-'}"]
    for ch, c in enumerate(r["report"]["channels"]):
        p = c["pitch"]
        parts.append(f"ch{ch} ser={_num(c['ser'])} abs={_num(c['max_abs'])} rel={_num(c['max_rel'])} "
                     f"cents={_num(p['max_cents'])}({p['windows']}/{p['total']}"
                     + (f",-{p['rejected']}" if p.get("rejected") else "") + ") "
                     f"loud={_num((c.get('spec') or {}).get('loud'))} mag={_num((c.get('mag') or {}).get('min_db'))}")
    td = r["trace_diff"]
    parts.append(f"trace {r['trace_lines'][0]}/{r['trace_lines'][1]} "
                 + ("exact" if td is None else f"differs@{td['line']}"))
    return head + " " + " | ".join(parts)


def detail_lines(r):
    out = [f"    FAIL {f}" for f in r.get("failures") or []]
    out += [f"    unchecked {u}" for u in r.get("unchecked") or []]
    if r.get("limits"):
        out.append("    limits " + " ".join(f"ch{ch}={lbl}" for ch, lbl in sorted(r["limits"].items())))
    td = r.get("trace_diff")
    if td is not None:
        out.append(f"    trace differs at line {td['line']}: ref {td['pd']!r} cand {td['pdlang']!r}")
    return out


def _enc(x):
    if isinstance(x, float) and not math.isfinite(x):
        return "inf" if x > 0 else "-inf" if x < 0 else "nan"
    if isinstance(x, dict):
        return {str(k): _enc(v) for k, v in x.items()}
    if isinstance(x, (list, tuple)):
        return [_enc(v) for v in x]
    return x


def unwritable(path):
    """Why an output file cannot be written (checked before any render, so a run never ends without its output),
    or None (also for no path). A container run cannot write outside its mounts: a path there has no directory."""
    if not path:
        return None
    p = Path(path)
    if p.is_dir():
        return "is a directory"
    if not p.parent.is_dir():
        return f"no directory {str(p.parent)!r}"
    if not os.access(p, os.W_OK) if p.exists() else not os.access(p.parent, os.W_OK | os.X_OK):
        return "not writable"
    return None


def main(argv=None):
    ap = argparse.ArgumentParser(description="the tolerance leg of the inexact build flags (report-only)")
    ap.add_argument("--spec", default="pdlang+fmath=host", help="the inexact spec, mode[+flag...] (default %(default)s)")
    ap.add_argument("--rows", default=None, help="a rows file (the docstring's format) in place of the default rows")
    ap.add_argument("--only", action="append", default=[], metavar="ROW",
                    help="run only this row of the chosen rows (--rows FILE's, or the default set's: a library or FM "
                         "row by name); repeatable; an unknown name is a usage error")
    ap.add_argument("--bin", required=True, help="the pdlang binary (both builds)")
    ap.add_argument("--hostmath", default=None, help="libowl_hostmath.a (needed by fmath=host)")
    ap.add_argument("--work", default=str(Path(os.environ.get("SCRATCH_DIR", "/tmp")) / "pdlang_inexact"))
    ap.add_argument("--patch-limits", default=str(PATCH_LIMITS),
                    help="patch-level limits (default tests/fixtures/inexact/patch-limits.tsv; `none`: no file)")
    ap.add_argument("--jobs", type=int, default=8 if (os.cpu_count() or 1) >= 16 else 4)
    ap.add_argument("--json", default=None, help="write the per-row records here")
    ap.add_argument("--write-patch-limits", default=None, metavar="FILE",
                    help="write a proposed patch-level limit per library / FM row of this run (propose())")
    ap.add_argument("--owl-tables", default="firmware", choices=OWL_TABLES,
                    help="the OWL map's table set (default firmware, the device's; fallback: the negative control)")
    ap.add_argument("--libm", default="", metavar="NAME[,NAME...]",
                    help="map these imports (e.g. powf,cos) to libm instead of the OWL kernel (a diagnosis)")
    ap.add_argument("--err-scale", type=float, default=1.0, metavar="K",
                    help="every kernel import returns libm + K (kernel - libm) (a negative control; default 1: the map)")
    ap.add_argument("--gate", action="store_true",
                    help="`full`'s use: a GATED_SPECS spec on the default rows and the device's map; a library / FM "
                         "row without a patch-level limit that is not REPORT_ONLY is NO-LIMIT, a failure")
    a = ap.parse_args(argv)
    try:
        perturb = perturb_source(a.owl_tables, parse_libm(a.libm), a.err_scale)
        a.spec = canon_spec(a.spec)
        if a.gate and (a.spec not in GATED_SPECS or perturb or a.rows or a.only):
            raise ValueError(f"--gate takes one of {', '.join(GATED_SPECS)} on the default rows and the device's map")
        if not inexact(a.spec):
            raise ValueError(f"spec {a.spec!r} is exact (docs/DESIGN-inexact.md section 1): the exact gates judge it")
        if "fmath=host" in parse_spec(a.spec)[1] and not (a.hostmath and Path(a.hostmath).is_file()):
            raise ValueError(f"{a.spec} needs --hostmath libowl_hostmath.a (tests/tools/inexact/build_owl_hostmath.sh)")
        for opt, path in (("--json", a.json), ("--write-patch-limits", a.write_patch_limits)):
            why = unwritable(path)
            if why:
                raise ValueError(f"{opt} {path}: {why}")
        plim = {} if a.patch_limits == "none" or not Path(a.patch_limits).is_file() else \
            T.parse_limits(Path(a.patch_limits).read_text())
        notes = []
        if a.rows:
            rows = parse_rows(Path(a.rows).read_text(), Path(a.rows).resolve().parent)
            select = set()
        else:
            lib, n1 = library_rows()
            fm, n2 = fm_rows()
            n0 = "probe rows: run by the compliance suite (tests/cases/inexact.mk), not here"
            notes = [n for n in (n0, n1, n2) if n]
            rows = lib + fm
            select = {r["row"] for r in lib}
        if a.only:
            rows = only_rows(rows, a.only, a.rows or "the default rows")
    except (OSError, ValueError, KeyError) as ex:
        print(f"leg.py: {ex}", file=sys.stderr)
        return 2
    tag = "".join([f"+tables={a.owl_tables}" if a.owl_tables != "firmware" else "",
                   f"+libm={a.libm.replace(',', '-')}" if a.libm else "",
                   f"+errx{a.err_scale:g}" if a.err_scale != 1.0 else ""])
    work = Path(a.work) / (a.spec + tag)
    work.mkdir(parents=True, exist_ok=True)
    jobs = [(r, a.bin, a.hostmath, a.spec, str(work), r["row"] in select, plim, perturb) for r in rows]
    t0 = time.monotonic()
    with ProcessPoolExecutor(max_workers=max(1, a.jobs)) as ex:
        res = list(ex.map(one, jobs))
    wall = time.monotonic() - t0
    if a.gate:
        res = gate_verdicts(res, a.spec)
    print(f"# inexact leg: spec {a.spec} vs {ref_spec(a.spec)}, one pdlang ({a.bin}); {len(res)} rows")
    if perturb:
        print(f"# NOT the device's map: OWL tables {a.owl_tables}"
              + (f", imports mapped to libm: {a.libm}" if a.libm else "")
              + (f", each kernel's error times {a.err_scale:g}" if a.err_scale != 1.0 else ""))
    for n in notes:
        print(f"# {n}")
    for r in res:
        if r["verdict"] == "UNSELECTED":
            continue
        print(row_line(r))
        for t in detail_lines(r):
            print(t)
    uns = [r["row"] for r in res if r["verdict"] == "UNSELECTED"]
    why = ("a maths call or an object the precision flag moves" if single(a.spec) else
           "a pdlang_* import" if "fmath=host" in parse_spec(a.spec)[1] else "a maths call")
    print(f"inexact ({a.spec}): library rows without {why}, not run: {len(uns)}"
          + (f" ({' '.join(uns)})" if uns else ""))
    sel = {}
    for r in res:
        if r.get("selected_by"):
            sel[r["selected_by"]] = sel.get(r["selected_by"], 0) + 1
    if sel.get("precision"):
        print(f"inexact ({a.spec}): library rows selected by " + ", ".join(f"{k} {v}" for k, v in sorted(sel.items())))
    td = [r["row"] for r in res if r.get("trace_diff") is not None]
    print(f"inexact ({a.spec}): rows whose trace differs from the reference's: {len(td)}"
          + (f" ({' '.join(td)})" if td else ""))
    for kind in KINDS:
        ks = [r for r in res if r["kind"] == kind]
        if ks:
            cnt = {}
            for r in ks:
                cnt[r["verdict"]] = cnt.get(r["verdict"], 0) + 1
            print(f"inexact ({a.spec}): {kind} rows {len(ks)}: " + " ".join(f"{k}={v}" for k, v in sorted(cnt.items())))
    bad_kinds = BAD + (("NO-LIMIT",) if a.gate else ())
    bad = [r for r in res if r["verdict"] in bad_kinds]
    ro = [r["row"] for r in res if r["verdict"] == "UNSET" and (a.spec, r["row"]) in REPORT_ONLY]
    if ro:
        print(f"inexact ({a.spec}): report-only rows (no patch-level limit by design): {' '.join(ro)}")
    print(time_summary(a.spec, res, wall, max(1, a.jobs)))
    print(f"inexact ({a.spec}): {'FAIL' if bad else 'PASS'} ({len(bad)} row(s) {'/'.join(bad_kinds)}; "
          f"{'gated' if a.gate else 'report-only'})")
    if a.json:
        Path(a.json).write_text(json.dumps(_enc(res), indent=1) + "\n")
    if a.write_patch_limits:
        lines = [limit_line(patch_key(a.spec, r["row"]), r["proposed"]) for r in res if r.get("proposed")]
        Path(a.write_patch_limits).write_text("\n".join(lines) + "\n")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
