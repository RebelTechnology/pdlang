#!/usr/bin/env python3
"""fmpd.py: FascinationMachine I-V, vanilla Pd (libpd) vs pdlang in a pd mode, gated.

Geometry: 48 kHz (--sr: another rate is a report only), block 64, host block 64, 2 output channels, no host
events, no audio input.
  pd      tests/tools/pd_render_driver.c (pdref.render_pd); print lines from its console
  pdlang  render-emit-ctx -fcompat=<mode> + tests/tools/pdlang_param_shim.c (pdref.render_pdlang_ctx)
Per row and channel: snr(pd, pdlang) (sweep.snr_x), the rms of both; per row the print lines of both (written to
<work>/<row>/{pd,pdlang}.prints.txt, each stamped with the whole sample at or before its time: stamp()) and the first
line where they differ (reported, not gated).

Rows (GATE_ROWS, the default): FascinationMachineI..V at 750 ticks (1 s) and FascinationMachineII at 3000 ticks (4 s),
named `<stem>@1s` / `<stem>@4s`, under $PDLANG_FM_SRC (required for them). Positional PATCH.pd arguments replace
them with one row per patch at --nblk ticks, named `<stem>@<nblk>t` (a report; no default baseline covers them).
A row is
  audible  either render is not all zero; its dB is the worst channel's snr,
  silent   both renders all zero on both channels,
  error    pd or pdlang failed (or an snr is nan).

Gate (`--baseline FILE`; `ci/run.sh full` per mode of PDREF_GATE_MODES against tests/baselines/fmpd-<mode>.json, with
tests/baselines/fmpd-deviations-<mode>.txt when it exists, read by default; `--deviations FILE|none` overrides).
Fails (exit 1) on
  FELL     an unlisted row below its baseline dB by more than TOL_DB, unless both are >= BAR (or a state change:
           silent <-> audible),
  BELOW90  an unlisted audible row below BAR (90 dB),
  BELOW80  a listed row below FLOOR (80 dB, the floor of a row listed under osc-1word),
  ERROR    a row that is an error,
  MISSING  a baseline row not in the current run,
  NEW      a current row not in the baseline (the row set is fixed; a deleted baseline row is caught here).
Band rule (as tests/tools/plibpd.py's MOVED): an unlisted row whose baseline is >= BAR and that is still >= BAR
is held; when it fell by more than TOL_DB it is reported as MOVED with both values, not a failure (e.g. inf -> 194.22 dB).
A listed row below its baseline or 90 dB (and >= 80 dB) is reported as LISTED; a row above its baseline by more than
TOL_DB as IMPROVED; a listed row now >= 90 dB and not below its baseline as UNNEEDED (its listing can go). Before the
verdicts, one `fmpd moved (<mode>): <row>: <old> -> <new>` line per row whose state or dB (beyond TOL_DB) changed.
`--write-baseline FILE` writes the compact records the gate compares (`records()`).
Exit 2 on a runner error (no binary, a missing patch, the pd driver build failing, a bad baseline / deviations file).

Run inside the build container after `cargo build` (ci/run.sh fmpd-gate does both):
  python3 tests/tools/fmpd.py --mode pdlang [--json FULL.json] [--baseline tests/baselines/fmpd-pdlang.json]
"""
import argparse
import json
import math
import os
import re
import sys
import traceback
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
HARNESS = HERE
sys.path.insert(0, str(HARNESS))
import plibpd as L  # noqa: E402  (parse_deviations, fmt: pure, no container paths at import)

# SR is the default rate and the gate's (the baselines are 48 kHz renders). --sr renders both
# pd and pdlang at another rate, a report only: render_pdlang_ctx runs the shim as `<exe> audio <sr>`.
SR, BS = 48000, 64
NCH = 2
BAR = 90.0
FLOOR = 80.0  # a row listed under osc-1word may go down to 80 dB vs libpd
TOL_DB = 0.1
STAMP_EPS = 0.05  # stamp(): samples; pdlang's whole-sample stamps come back through binary32 ms with 3 decimals
GATE_ROWS = [("FascinationMachineI@1s", "FascinationMachineI.pd", 750),
             ("FascinationMachineII@1s", "FascinationMachineII.pd", 750),
             ("FascinationMachineIII@1s", "FascinationMachineIII.pd", 750),
             ("FascinationMachineIV@1s", "FascinationMachineIV.pd", 750),
             ("FascinationMachineV@1s", "FascinationMachineV.pd", 750),
             ("FascinationMachineII@4s", "FascinationMachineII.pd", 3000),
             # FM III past 1 s (its FM depth is 0 until 1000 ms, so the 1 s row cannot
             # see a modulator phase error).
             ("FascinationMachineIII@3s", "FascinationMachineIII.pd", 2250)]
BANNER = re.compile(r"version|^pd \d")  # libpd's start-up lines


def _heavy():
    """pdref (imported lazily: it needs the container's toolchain paths only when rendering)."""
    import pdref as P  # noqa: E402
    return P


# --------------------------------------------------------------------------- render (container)
def rms(x):
    return math.sqrt(sum(v * v for v in x) / max(1, len(x)))


def stamp(samples):
    """A print's time in samples (a float) -> its stamp "@<k>": the whole sample at or before it, on both sides. Pd's raw value is its logical time (sub-sample: a 0.7 ms delay is 33.6 samples at 48 kHz) and pdlang's a whole
    sample (it delivers at floor, 33) printed by the ctx shim as binary32 ms with 3 decimals, so it comes back off by up
    to ~0.03 samples below 8 s: STAMP_EPS absorbs that and Pd's binary32 ms. Rounding Pd's and not pdlang's showed
    identical prints as differ@k."""
    return f"@{math.floor(samples + STAMP_EPS)}"


def pd_prints(stderr, sr=SR):
    """pd_render_driver.c's stderr -> ["@<sample> <text>"] (run_probes.prints + probe.py's norm), samples at sr."""
    res, t = [], None
    for ln in stderr.splitlines():
        m = re.match(r"pd_time: ms=([-\d.]+)", ln)
        if m:
            t = float(m.group(1))
            continue
        if ln.startswith("pd_print: ") and t is not None:
            txt = ln.replace("pd_print: ", "").strip()
            if txt and not BANNER.search(txt):
                res.append(f"{stamp(t * sr / 1000)} {txt}")
            t = None
    return res


def pdlang_prints(prints):
    """pdref.render_pdlang_ctx's prints ({"samples", "text"}) -> ["@<sample> <text>"], stamped as pd_prints."""
    return [f"{stamp(p['samples'])} {p['text']}" for p in prints]


def first_print_diff(pp, lp):
    k = next((i for i, (a, b) in enumerate(zip(pp, lp)) if a != b), None)
    if k is None and len(pp) != len(lp):
        k = min(len(pp), len(lp))
    return None if k is None else {"line": k, "pd": pp[k] if k < len(pp) else None,
                                   "pdlang": lp[k] if k < len(lp) else None}


def one(args):
    """Render one row in pd and pdlang; -> the full record (errors as text, never raised)."""
    binp, drv, out, row, pd, nblk, mode, sr = args
    P = _heavy()
    _, S = P._mods()
    pd = Path(pd)
    d = out / row
    d.mkdir(parents=True, exist_ok=True)
    r = {"row": row, "patch": str(pd), "nblk": nblk, "mode": mode, "errors": []}
    if sr != SR:
        r["sr"] = sr  # only off the default, so 48 kHz records stay as before
    pch = pp = None
    try:
        v, _t, cerr, cons = P.render_pd(drv, pd, d, sr, BS, nblk, NCH, 1, P.pd_driver_opts(None, 64))
        pch = P.channels(v, NCH, BS, nblk)
        pp = pd_prints((d / "pd.stderr.txt").read_text(), sr)
        r["pd"] = {"create_errors": cerr, "console": cons, "rms": [rms(c) for c in pch], "nprints": len(pp)}
        (d / "pd.prints.txt").write_text("\n".join(pp) + "\n")
    except Exception as ex:  # noqa: BLE001
        r["errors"].append(f"PD: {type(ex).__name__}: {ex}"[:300])
    dm = d / mode
    dm.mkdir(exist_ok=True)
    try:
        # No host events, so the build takes the render commands' default receive rule (the public driver's, which a
        # user of these patches gets): a plain receive nothing sends to is not a host entry point.
        v, prints, dropped = P.render_pdlang_ctx(binp, pd, dm, sr, BS, nblk, NCH, [], [], 64, [f"-fcompat={mode}"])
        lch = P.channels(v, NCH, BS, nblk)
        lp = pdlang_prints(prints)
        (d / "pdlang.prints.txt").write_text("\n".join(lp) + "\n")
        m = {"rms": [rms(c) for c in lch], "nprints": len(lp), "dropped": dropped}
        if pch is not None:
            m["snr"] = [S.snr_x(pch[c], lch[c])[0] for c in range(NCH)]
            m["first_diff"] = [next((i for i, (a, b) in enumerate(zip(pch[c], lch[c])) if abs(a - b) > 1e-3), -1)
                               for c in range(NCH)]
            m["print_diff"] = first_print_diff(pp, lp)
        r["pdlang"] = m
    except Exception as ex:  # noqa: BLE001
        r["errors"].append(f"PDLANG: {type(ex).__name__}: {ex}"[:300])
        r["trace"] = traceback.format_exc()[-600:]
    return r


# --------------------------------------------------------------------------- verdicts and the gate (pure)
def summarize(r):
    """A full row -> {"row", "state": audible|silent|error, "db": worst-channel dB (audible only), "error"}."""
    pdr, m = r.get("pd") or {}, r.get("pdlang") or {}
    rec = {"row": r["row"], "state": None, "db": None, "error": None}
    if r.get("errors") or not pdr or "snr" not in m:
        rec["state"] = "error"
        rec["error"] = (r.get("errors") or ["no result"])[0].splitlines()[0][:300]
        return rec
    if any(math.isnan(s) for s in m["snr"]):
        rec["state"] = "error"
        rec["error"] = "snr is nan"
        return rec
    if max(pdr["rms"]) == 0.0 and max(m["rms"]) == 0.0:
        rec["state"] = "silent"
    else:
        rec["state"] = "audible"
        rec["db"] = min(m["snr"])
    return rec


def records(rows):
    return [summarize(r) for r in rows]


def deviations_path(mode):
    return HARNESS.parent / "baselines" / f"fmpd-deviations-{mode}.txt"


def fmt_rec(rec):
    return f"{L.fmt(rec['db'])} dB" if rec["state"] == "audible" else rec["state"]


def below(b, c):
    """c's dB is below b's by more than TOL_DB (+inf only equals itself)."""
    if math.isinf(b) and b > 0:
        return c != b
    return c < b - TOL_DB


def compare(base, cur, deviations=None):
    """base, cur: compact records; deviations: {row: (name, reason)}. -> (failures, improved, other) one-line texts."""
    deviations = deviations or {}
    bm, cm = {r["row"]: r for r in base}, {r["row"]: r for r in cur}
    fails, better, other = [], [], []
    for row, b in bm.items():
        c = cm.get(row)
        if c is None:
            fails.append(f"MISSING {row}: in the baseline, not in the current run")
            continue
        if c["state"] == "error":
            fails.append(f"ERROR {row}: {c['error']}")
            continue
        listed = deviations.get(row)
        if b["state"] != c["state"]:
            fails.append(f"FELL {row}: was {fmt_rec(b)}, now {fmt_rec(c)} (state changed)")
            continue
        if c["state"] != "audible":
            continue
        fell = b["db"] is not None and below(b["db"], c["db"])
        if listed:
            name, why = listed
            if c["db"] < FLOOR:
                fails.append(f"BELOW80 {row}: {fmt_rec(c)}, listed under {name} but below its {FLOOR:g} dB floor")
            elif fell or c["db"] < BAR:
                other.append(f"LISTED {row}: was {fmt_rec(b)}, now {fmt_rec(c)} (deviation {name}: {why})")
            else:
                better.append(f"UNNEEDED {row}: {fmt_rec(c)} >= {BAR:g} dB and not below its baseline; its {name} "
                              "listing can go")
        else:
            if fell and b["db"] >= BAR and c["db"] >= BAR:
                # band rule (as plibpd's MOVED): a row >= 90 dB that stays >= 90 dB is held
                other.append(f"MOVED {row}: {fmt_rec(b)} -> {fmt_rec(c)} (unlisted; held: both >= {BAR:g} dB)")
            elif fell:
                fails.append(f"FELL {row}: was {fmt_rec(b)}, now {fmt_rec(c)} (unlisted; tolerance {TOL_DB:g} dB)")
            if c["db"] < BAR:
                fails.append(f"BELOW90 {row}: {fmt_rec(c)} (unlisted; bar {BAR:g} dB)")
        if b["db"] is not None and below(c["db"], b["db"]):
            better.append(f"IMPROVED {row}: {fmt_rec(b)} -> {fmt_rec(c)}")
    for row in cm:
        if row not in bm:
            fails.append(f"NEW {row}: {fmt_rec(cm[row])}, not in the baseline (the row set is fixed)")
    for row in deviations:
        if row not in cm:
            other.append(f"STALE {row}: listed in the deviations file but not a row of this run")
    return fails, better, other


def moved(base, cur):
    """One "row: old -> new" text per row whose state or dB (beyond TOL_DB) changed, or in only one of the two."""
    bm, cm = {r["row"]: r for r in base}, {r["row"]: r for r in cur}
    out = []
    for row in list(bm) + [s for s in cm if s not in bm]:
        b, c = bm.get(row), cm.get(row)
        if b is None or c is None or b["state"] != c["state"] or L.db_moved(b["db"], c["db"]):
            out.append(f"{row}: {fmt_rec(b) if b else 'absent'} -> {fmt_rec(c) if c else 'absent'}")
    return out


def line(r):
    pdr, m = r.get("pd") or {}, r.get("pdlang") or {}
    rec = summarize(r)
    cols = [r["row"].ljust(26), (L.fmt(rec["db"]) if rec["state"] == "audible" else rec["state"]).rjust(8)]
    note = []
    if m.get("snr"):
        note.append("ch=" + "/".join(L.fmt(s) for s in m["snr"]))
    if pdr.get("rms") and m.get("rms"):
        note.append("rms pd=" + "/".join("%.4g" % x for x in pdr["rms"]) + " pdlang=" + "/".join("%.4g" % x for x in m["rms"]))
    if pdr.get("create_errors"):
        note.append(f"pd create_errors={pdr['create_errors']}")
    if pdr.get("console"):
        note.append("pd-console: " + "; ".join(pdr["console"][:2]))
    if "print_diff" in m:
        note.append(f"prints {pdr.get('nprints')}/{m['nprints']} " +
                    ("same" if m["print_diff"] is None else f"differ@{m['print_diff']['line']}"))
    note += r["errors"]
    return " ".join(cols) + " " + " | ".join(note)


def fm_dir():
    return Path(os.environ.get("PDLANG_FM_SRC") or sys.exit("fmpd.py: set PDLANG_FM_SRC (the FascinationMachine corpus)"))


def rows_of(patches, nblk):
    if patches:
        return [(f"{Path(p).stem}@{nblk}t", p, nblk) for p in patches]
    fm = fm_dir()
    return [(row, str(fm / f), n) for row, f, n in GATE_ROWS]


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("patches", nargs="*", help="replace the gate rows with these patches at --nblk ticks (a report)")
    ap.add_argument("--bin", default=None)
    ap.add_argument("--nblk", type=int, default=750, help="ticks per row for positional patches (750 = 1 s)")
    ap.add_argument("--mode", default="libpd")
    ap.add_argument("--sr", type=int, default=SR,
                    help=f"sample rate of both renders (default {SR}, the gate's); another rate is a report only "
                         "(--baseline / --write-baseline need the default); ticks stay ticks, so '@1s' is 750 ticks")
    ap.add_argument("--work", default=str(Path(os.environ.get("SCRATCH_DIR", "/tmp")) / "fmpd"))
    ap.add_argument("--jobs", type=int, default=6)
    ap.add_argument("--json", default=None, help="write the full per-row report here")
    ap.add_argument("--write-baseline", default=None, metavar="FILE")
    ap.add_argument("--baseline", default=None, metavar="FILE", help="gate against this baseline (exit 1 on a failure)")
    ap.add_argument("--note", default="", help="free text stored in --write-baseline's file (e.g. the master commit)")
    ap.add_argument("--deviations", default=None, metavar="FILE",
                    help="rows allowed below their baseline / 90 dB down to 80 dB, '<row> <deviation-name> <reason>' "
                         "(default: tests/baselines/fmpd-deviations-<mode>.txt when it exists; 'none' reads no file)")
    a = ap.parse_args(argv)
    if a.sr != SR and (a.baseline or a.write_baseline):
        print(f"fmpd: --sr {a.sr} is a report only: the baselines are {SR} Hz renders", file=sys.stderr)
        return 2
    devs, dpath = {}, None
    if a.baseline and a.deviations != "none":
        dpath = Path(a.deviations) if a.deviations else deviations_path(a.mode)
        if a.deviations or dpath.is_file():
            try:
                devs = L.parse_deviations(dpath.read_text())
            except (OSError, ValueError) as ex:
                print(f"fmpd: deviations {dpath}: {ex}", file=sys.stderr)
                return 2
    base = None
    if a.baseline:
        try:
            base = json.loads(Path(a.baseline).read_text())
            if base.get("mode") != a.mode:
                print(f"fmpd: baseline {a.baseline} is for mode {base.get('mode')}, not {a.mode}", file=sys.stderr)
                return 2
        except (OSError, ValueError) as ex:
            print(f"fmpd: baseline {a.baseline}: {ex}", file=sys.stderr)
            return 2
    try:
        P = _heavy()
        binp = a.bin
        if not binp:
            binp, why = P.default_bin(os.environ)
            if not binp:
                raise RuntimeError(why)
        rows = rows_of(a.patches, a.nblk)
        missing = [p for _, p, _ in rows if not Path(p).is_file()]
        if missing:
            raise RuntimeError(f"{len(missing)} patch file(s) missing, e.g. {missing[0]} (PDLANG_FM_SRC; "
                               "ci/container.sh mounts the FascinationMachine corpus)")
        out = Path(a.work) / a.mode
        out.mkdir(parents=True, exist_ok=True)
        drv = P.build_pd_driver(out)
        with ThreadPoolExecutor(max_workers=max(1, a.jobs)) as ex:
            res = list(ex.map(one, [(str(binp), drv, out, row, p, n, a.mode, a.sr) for row, p, n in rows]))
    except (Exception, SystemExit) as ex:  # noqa: BLE001  (pdref.build_pd_driver raises SystemExit)
        print(f"fmpd: runner error: {type(ex).__name__}: {ex}", file=sys.stderr)
        return 2
    print(f"# fmpd.py --mode {a.mode}: {len(res)} rows, {a.sr / 1000:g} kHz, block 64, no events, vanilla Pd (libpd) vs pdlang")
    print("# row                        worst-dB notes")
    for r in res:
        print(line(r))
    recs = records(res)
    if a.json:
        Path(a.json).write_text(json.dumps(res, indent=1, default=str))
    if a.write_baseline:
        Path(a.write_baseline).write_text(json.dumps({"mode": a.mode, "note": a.note, "rows": recs}, indent=1) + "\n")
    if base is None:
        return 0
    mv = moved(base["rows"], recs)
    for t in mv:
        print(f"fmpd moved ({a.mode}): {t}")
    print(f"fmpd moved ({a.mode}): {len(mv)} row(s) changed vs {a.baseline}")
    fails, better, other = compare(base["rows"], recs, devs)
    for t in other + better + fails:
        print(f"fmpd gate ({a.mode}): {t}")
    nl = sum(1 for t in other if t.startswith("LISTED "))
    nm = sum(1 for t in other if t.startswith("MOVED "))
    dtxt = f" ({len(devs)} listed in {dpath})" if devs else ""
    print(f"fmpd gate ({a.mode}): {len(fails)} failure(s), {len(better)} improvement(s), {nl} listed row(s), "
          f"{nm} moved row(s) held >= {BAR:g} dB vs {a.baseline}{dtxt}")
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
