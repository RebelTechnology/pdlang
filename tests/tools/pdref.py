#!/usr/bin/env python3
"""pdlang three-way reference report: vanilla Pd (libpd) vs hvcc vs pdlang.

REPORT-ONLY: this script gates nothing. `ci/run.sh pdref` runs it (a report-only tier, NOT in `full`;
default rows: tests/corpus/corpus.txt, the gated sweep corpus). For each row it renders

  pd     tests/tools/pd_render_driver.c linked against libpd ($PDLANG_LIBPD, the c31 image's /opt/libpd),
         --n-pd N times (default 2), each a SEPARATE driver process
  hvcc   harness.render_n (the hvcc reference store applies), native, ONE build. hvcc's own build-to-build
         spread (N-build clustering) is the sweep's job (tests/tools/sweep.py), not this report's
  pdlang the native `render-emit-mul` candidate linked with tests/tools/pdlang_render_shim.c (as sweep.py)

at the sweep's geometry set (row_geoms(): the default 48000:480:100 plus the line's own
`@geom sr:bs:nblk` list; 250 renders on tests/corpus/corpus.txt, as tests/tools/sweep.py) and prints, per output channel,
snr(pd,pdlang), snr(pd,hvcc), snr(hvcc,pdlang) in dB (the first-named render is the reference;
sweep.snr_x, i.e. harness.snr_db under sweep's non-finite rule), using pd render 1. It also prints the
row's intra-pd SNR: the minimum over channels and k = 2..N of snr(pd_1, pd_k) (inf when every render is
bit-identical). A row whose intra-pd SNR is below 90 dB is flagged `pd-unstable`. Rows use
tests/corpus/corpus.txt's line format (sweep.parse_corpus). A row whose patch Pd cannot fully create
(`couldn't create` on Pd's console) is flagged `pd-create-err` and still printed.

At the end (and under "summary" in --json) `summarize()` bands the rows by snr(pd,pdlang) on the worst
channel (inf, >= 90, 60-90, < 60 dB); error, pd-create-err, noise~ and pd-unstable rows are counted
separately (first match in that order) and NOT banded. For every row with all three SNRs where hvcc and
pdlang differ (worst-channel snr(hvcc,pdlang) < 90 dB), it says which of the two is closer to pd. Rows where
Pd printed an `error:` / `warning:` on its console (e.g. `delread4~: name: no such delwrite~`) are noted
`pd-console` and listed (informational: they are still banded).

Noise rows: hvcc and pdlang use sweep.py's pinned seed path (hvcc seed 1, pdlang --noise-seed= the seeds
hvcc baked in). Vanilla Pd's noise~ has its own generator and seeding, so a pd SNR on a noise~ row
measures a different random stream, not a defect.
In a pd mode (the last --pdlang-arg=-fcompat= is libpd or pdlang, or there is no -fcompat= at all: the
driver's default is pdlang; pd_compat()) pdlang's noise~ is
Pd's generator seeded in Pd's creation order, so a noise~ row's pdlang render gets NO --noise-seed= and the row
(flag "noise_pd") is banded by sample-wise SNR like any other; one whose Pd renders differ is pd-unstable.
hvcc-mode rows keep the noise~ category.

`--pdlang-arg ARG` (repeatable) appends ARG to pdlang's render-emit-mul argv after the
row's own --noise-seed= (pdlang_argv(); e.g. --pdlang-arg=-fcompat=libpd); `--bin` defaults to
$CARGO_TARGET_DIR/debug/pdlang (default_bin()); every row keeps its float32 renders in its work dir
(pd.f32, pd_<k>.f32, hvcc.f32 -- written also when the hvcc reference store supplied the samples --, and
pdlang.f32); and every row below 90 dB gets a lag / first-difference report (lag_report(): the best
integer lag of pdlang vs pd within +/-128 samples and its SNR, and the first index where
|pd - pdlang| > 1e-3), on the worst channel, in the row line, the summary and --json.

`--spectrum` (OFF by default; without it the output and --json fields are those above): a spectral view for
rows that sample-wise SNR cannot judge (noise~ rows: Pd's generator is not
hvcc's, so the SNR of two unrelated streams says nothing about the filter or delay behind them; oscillator
rows: where an error sits). Per row, channel and engine (pd render 1, hvcc, pdlang) it takes the averaged
power spectrum (welch_psd(): periodic Hann window, 50% overlap, --spectrum-nfft points, default 4096, via a
pure-Python radix-2 FFT -- the image has no numpy), sums it into third-octave bands (band_edges(): DC
excluded, bands under 3 bins merged upward) and, per engine pair pd,hvcc / pd,pdlang / hvcc,pdlang (first
named = reference), reports the per-band level difference in dB, its max |difference| (and which band) and
its RMS over the bands not quiet in both renders (quiet = below -100 dB re the louder render's total), and
"loud" = the max over the reference's bands within 40 dB of its loudest (where the signal is, not an error
floor in an otherwise empty band). When
pd's channel (else hvcc's) has a clear fundamental (on a second Welch spectrum with a 7-term Blackman-Harris
window, whose sidelobes stay below -160 dB where Hann's are near -56 dBc 9 bins out: the peak's +/-8-bin lobe
holds >= half of the power above bin 8 and stands >= 30 dB above its neighbourhood), it also reports, for
every engine at that f0, the fundamental's frequency and level and harmonics 2..10 and the
largest spur, in dB re the fundamental (harmonics()). It prints one indented `spectrum:` line under each row
(the worst channel per pair) and a summary split noise~ / other; --json gets the full per-channel data under
each row's "spectrum" (plus "noise_closure": noise~ in the patch or an abstraction it uses, "spectrum_s":
the spectral wall time) and a top-level "spectrum_summary". No bar is applied. The
Welch estimate of a noise spectrum has variance: with a 48000-sample render about 22 segments are averaged,
so the low bands (few bins) of two noise streams differ by a dB or more even when the filters agree.

`--phase` (OFF by default; without it the output and --json are those above): pdlang's phase against pd render 1,
per row and channel (phase_report()). After the integer lag alignment (rows below 90 dB without a clear
fundamental only: a tone's whole-period lag is ambiguous), the cross-spectrum
of the two renders over --spectrum-nfft-point Welch frames (7-term Blackman-Harris window, 50% overlap) gives: the
sub-sample lag (the cross-spectrum's phase slope, samples, > 0 = pdlang late); where pd has a clear fundamental,
the phase difference (rad) and level difference (dB) of the fundamental and of harmonics 2..10; and the drift, the
fundamental's phase difference (else the lag) in PHASE_SEGS equal segments, as a least-squares slope per second.
Each number comes with its floor, the largest of the same measure between two copies of pd's render moved by
independent random half-ulp (binary32) errors over PHASE_FLOOR_DRAWS draws: a number at or below its floor is not
resolved. A bit-identical channel is
`identical`. It prints one indented `phase:` line under each row (the measured channel with the lowest SNR)
and a summary; --json gets "phase" (per channel), "phase_s" per row and a top-level "phase_summary" (numbers in
full precision). No bar is applied.

Host events (docs/RESEARCH-pd-host-timing.md): --pd-events FILE gives the pd driver
an events file (lines `<sample> float <recv> <value>`, `<sample> bang <recv>`, `<sample> note <ch> <pitch>
<vel>`, `<sample> ctl <ch> <cc> <val>`; checked by parse_events() before any render) and --pd-host-block N
makes it call libpd per host block of N frames, sending a block's events before it (N not a multiple of 64:
a buffering host that computes only the whole 64-frame ticks a block still needs). hvcc renders the patch
without events, so the pd,hvcc and hvcc,pdlang SNRs of such a row compare different inputs and are
informational.

With --pd-events, pdlang gets the SAME events: it is rendered through the ctx
ABI (`render-emit-ctx` + tests/tools/pdlang_param_shim.c, as tests/tools/param_vectors.py; render_pdlang_ctx()) instead
of the render ABI. ctx_script() turns the events into the shim's stdin: per host block of --pd-host-block N
frames (default 64, the pd driver's default) a `send <hvcc hash> 0 <floats>` for each event in the block, then
`process <n>`; float -> [x], bang -> no atoms, note ch pitch vel -> `__hv_notein` [pitch, vel, ch], ctl ch cc val ->
`__hv_ctlin` [val, cc, ch] (hvcc's libs/pd notein / ctlin; event_message()). --pdlang-arg still selects the mode,
so snr(pd,pdlang) compares two renders of the same input. The row line notes `pdlang=ctx hb=N`; --json gets
"pdlang_abi" / "pdlang_host_block" (+ "pdlang_prints": the shim's print-hook lines with their time stamps, and
"pdlang_events_dropped" for events past the render end) per row, and a top-level "pdlang_events". --pd-host-block
alone (no events) changes only the pd render.

Usage (inside the c31 image, from the repo root):
  python3 tests/tools/pdref.py [--bin $CARGO_TARGET_DIR/debug/pdlang] [--rows ROWS.txt] [--n-pd N] [--jobs J]
                           [--out DIR] [--json OUT.json] [--pdlang-arg ARG ...] [--spectrum [--spectrum-nfft N]]
                           [--phase] [--pd-events FILE] [--pd-host-block N]
"""
import argparse
import json
from array import array
import math
import os
import random
import re
import sys
import time
import traceback
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

HARNESS = Path(__file__).resolve().parent
sys.path.insert(0, str(HARNESS))

BAR_DB = 90.0          # the parity bar (also the pd-stability bar)
BANDS = ("inf", ">=90", "60-90", "<60")
UNBANDED = ("error", "pd-create-err", "noise~", "pd-unstable")
INF = float("inf")


# ---------------------------------------------------------------- pure functions (tests/tools/test_pdref.py)

def worst(xs):
    """Worst (minimum) channel SNR, or None when there is none."""
    return min(xs) if xs else None


def band(x):
    """Band of a worst-channel SNR in dB."""
    if x == INF:
        return "inf"
    if x >= BAR_DB:
        return ">=90"
    if x >= 60.0:
        return "60-90"
    return "<60"


def snr_num(x):
    """An SNR as a float, for a row in memory or decoded from --json (enc() writes non-finite floats as
    'inf' / '-inf' / 'nan' and None as '-'). None when absent; nan when unparseable."""
    if x is None or x == "-":
        return None
    try:
        return float(x)
    except (TypeError, ValueError):
        return float("nan")


def category(r):
    """The row's summary category: one of UNBANDED (first match, in that order) or a band. Takes a row in
    memory or decoded from --json (tests/tools/pdref_baseline.py uses it on both reports). A channel whose SNR
    is missing or nan is an error (min() would band a nan by its argument order)."""
    sn = r.get("snr") or {}
    chans = sn.get("pd,pdlang")
    if r.get("errors") or not chans:
        return "error"
    if r.get("pd_create_errors"):
        return "pd-create-err"
    if r.get("noise") and not r.get("noise_pd"):
        return "noise~"
    intra = snr_num(r.get("pd_intra"))
    if intra is not None and intra < BAR_DB:
        return "pd-unstable"
    vals = [snr_num(v) for v in chans]
    if any(v is None or v != v for v in vals):
        return "error"
    return band(worst(vals))


def closer(r):
    """For a row whose hvcc and pdlang renders differ (worst snr(hvcc,pdlang) < 90 dB): 'pdlang', 'hvcc' or
    'tie' -- whichever has the higher worst-channel SNR against pd. None when they agree or an SNR is missing."""
    sn = r.get("snr", {})
    if not all(sn.get(k) for k in ("pd,pdlang", "pd,hvcc", "hvcc,pdlang")):
        return None
    if worst(sn["hvcc,pdlang"]) >= BAR_DB:
        return None
    a, b = worst(sn["pd,pdlang"]), worst(sn["pd,hvcc"])
    return "pdlang" if a > b else "hvcc" if b > a else "tie"


def segser_record(snr, split, sr):
    """REPORT-ONLY: for each pair of the row's `snr` record, harness.segment_snr_db over
    its channels -> {pair: [worst dB, channel, segment, the segment's start in s]} (channel / segment / start
    None when every segment is exact). A pair whose computation fails is left out: never an error row."""
    H, _ = _mods()
    out = {}
    for pair in snr:
        a, b = pair.split(",")
        try:
            db, ch, k = H.segment_snr_db(split[a], split[b])
        except Exception:  # noqa: BLE001
            continue
        out[pair] = [db, ch, k, None if k is None else round(k * H.SEG_LEN / sr, 4)]
    return out


def segser_summary(results, pair="pd,pdlang"):
    """REPORT-ONLY: over the banded rows (category() is a band), the band counts of the worst-channel global SNR
    and of the worst-segment SER of `pair`, and every row whose global SNR is >= 90 dB with its worst segment
    below 90 dB. Rows without a segser record of `pair` are counted under 'missing'."""
    glob = {k: 0 for k in BANDS}
    seg = {k: 0 for k in BANDS + ("missing",)}
    hidden = []
    for r in results:
        c = category(r)
        if c not in BANDS:
            continue
        glob[c] += 1
        rec = (r.get("segser") or {}).get(pair)
        v = snr_num(rec[0]) if rec else None
        if v is None or v != v:
            seg["missing"] += 1
            continue
        seg[band(v)] += 1
        if c in ("inf", ">=90") and v < BAR_DB:
            hidden.append({"row": r["row"], "global": worst([snr_num(x) for x in r["snr"][pair]]), "seg": v,
                           "channel": rec[1], "segment": rec[2], "t": rec[3]})
    return {"pair": pair, "global": glob, "segment": seg, "hidden": hidden}


def segser_summary_text(s):
    """The summary lines; each starts 'pdref segser' (never a gate parser's shape)."""
    H, _ = _mods()
    out = [f"pdref segser (report-only, no verdict): {s['pair']} worst {H.SEG_LEN}-sample segment SER, "
           f"near-silent floor {H.SEG_FLOOR:g} of the channel's mean power",
           "pdref segser global:        " + " ".join(f"{k}={v}" for k, v in s["global"].items()),
           "pdref segser worst-segment: " + " ".join(f"{k}={v}" for k, v in s["segment"].items()),
           f"pdref segser hidden (global >= {BAR_DB:g} dB, worst segment below): {len(s['hidden'])}"]
    for h in s["hidden"]:
        out.append(f"pdref segser hidden {h['row']} global={fmt(h['global'])} seg={fmt(h['seg'])} "
                   f"ch={h['channel']} segment={h['segment']} t={h['t']}s")
    return out


def summarize(results):
    """Band table + unbanded counts + the hvcc-vs-pdlang 'closer to pd' rows. Pure; no renders."""
    counts = {k: 0 for k in BANDS + UNBANDED}
    rows = {k: [] for k in BANDS + UNBANDED}
    diff = []
    for r in results:
        c = category(r)
        counts[c] += 1
        rows[c].append(r["row"])
        w = closer(r)
        if w is not None:
            sn = r["snr"]
            diff.append({"row": r["row"], "category": c, "closer": w,
                         "pd,pdlang": worst(sn["pd,pdlang"]), "pd,hvcc": worst(sn["pd,hvcc"]),
                         "hvcc,pdlang": worst(sn["hvcc,pdlang"])})
    intra = [r["pd_intra"] for r in results if r.get("pd_intra") is not None]
    # informational: rows (banded as usual) where Pd printed an error/warning on its console
    console = [{"row": r["row"], "category": category(r), "pd_console": r["pd_console"]}
               for r in results if r.get("pd_console")]
    return {"total": len(results), "counts": counts, "rows": rows, "hvcc_pdlang_differ": diff,
            "pd_console": console,
            "closer_counts": {k: sum(1 for d in diff if d["closer"] == k) for k in ("pdlang", "hvcc", "tie")},
            "noise_pd_rows": sum(1 for r in results if r.get("noise_pd")),
            "pd_intra_rows": len(intra), "pd_intra_identical": sum(1 for x in intra if x == INF),
            "pd_intra_min": min(intra) if intra else None, "lag": lag_summary(results)}


def lag_summary(results):
    """The lag report over the deterministic banded rows (category a band, so no noise~ / error /
    pd-unstable rows) that carry one (worst snr(pd,pdlang) < 90 dB), worst lag-0 SNR first."""
    ls = [dict(r["lag"], row=r["row"], category=category(r)) for r in results
          if r.get("lag") and category(r) in BANDS]
    ls.sort(key=lambda d: (d["snr0"], d["row"]))
    nz = [d for d in ls if d["lag"] != 0]
    return {"rows": len(ls), "nonzero_lag": len(nz),
            "nonzero_lag_ge90": sum(1 for d in nz if d["lag_snr"] >= BAR_DB), "list": ls}


def row_geoms(entry_geoms, default_geom):
    """The geometries the sweep renders a row at (tests/tools/sweep.py main()): the default geometry
    (sweep's CLI default, no --geom), then the line's own `@geom` list, de-duplicated in that order.
    sweep.py has no reusable function for this (the rule is inline in its main(), which is gate code this
    report may not edit), so it is restated here once, with sweep's own constants as the input."""
    gs = []
    for g in [tuple(default_geom)] + [tuple(g) for g in (entry_geoms or [])]:
        if g not in gs:
            gs.append(g)
    return gs


def host_receive_args(pd, has_events):
    """The receive rule a row's pdlang build takes: `--host-receive-all` (every receive a host entry point) for a probe
    under tests/corpus/ (one may hold an idle `[r pin]` only to stay on the run-time queue) and for a row with host
    events (they may address plain receives); else nothing, the render commands' default, the public driver's rule
    (a real patch with no host message)."""
    probe = (HARNESS.parent / "corpus") in Path(pd).resolve().parents
    return ["--host-receive-all"] if probe or has_events else []


def pdlang_argv(binp, pd, o, ll, extra, pdlang_args):
    """pdlang's `render-emit-mul` argv: the patch, the object and IR outputs, the row's own extras (the
    pinned --noise-seed=), then every --pdlang-arg in command-line order (e.g. -fcompat=libpd)."""
    return [str(binp), "render-emit-mul", str(pd), str(o), str(ll)] + list(extra) + list(pdlang_args or [])


def pd_compat(pdlang_args):
    """True when pdlang renders in a vanilla-Pd mode (the last -fcompat= among the --pdlang-arg values is libpd,
    or pdlang: libpd plus listed deviations), so noise~ uses Pd's generator. No -fcompat= is the driver's
    default, pdlang, so it is a vanilla-Pd mode too."""
    modes = [a.split("=", 1)[1] for a in (pdlang_args or []) if a.startswith("-fcompat=")]
    return (modes[-1] if modes else "pdlang") in ("libpd", "pdlang")


def default_bin(env):
    """--bin's default: the debug binary `ci/run.sh pdref` builds ($CARGO_TARGET_DIR/debug/pdlang).
    Returns (path, None), or (None, a one-line reason) when it cannot be found."""
    t = env.get("CARGO_TARGET_DIR")
    if not t:
        return None, "--bin not given and $CARGO_TARGET_DIR is unset (run inside the image, or pass --bin)"
    p = Path(t) / "debug" / "pdlang"
    if not (p.is_file() and os.access(p, os.X_OK)):
        return None, f"--bin not given and {p} is not an executable (run `cargo build`, or pass --bin)"
    return p, None


LAG_MAX = 128          # the lag scan: pdlang shifted against pd by -LAG_MAX..+LAG_MAX samples
DIFF_THR = 1e-3        # the first-difference threshold |pd - pdlang|


def _db(s, e):
    """10 log10(s / e) for sums of squares, total over overflow / underflow: e == 0 -> inf; a zero,
    NaN or otherwise unusable ratio -> -inf; an infinite one -> inf."""
    if e == 0:
        return INF
    q = s / e if math.isfinite(e) or math.isfinite(s) else math.nan
    if q != q or q <= 0:
        return -INF
    return INF if q == INF else 10 * math.log10(q)


def _snr_exact(r, c):
    return _db(sum(x * x for x in r), sum((x - y) * (x - y) for x, y in zip(r, c)))  # not **: it raises on overflow


def _overlap(r, c, lag):
    """lag > 0: pdlang is LATE by `lag` samples (c[i + lag] lines up with r[i]); lag < 0: early."""
    if lag >= 0:
        return r[: len(r) - lag], c[lag:]
    return r[-lag:], c[: len(c) + lag]


def lag_report(pd, pl, max_lag=LAG_MAX, thr=DIFF_THR):
    """Per-channel lag / first-difference report of a pdlang render `pl` against a pd render `pd`. Pure,
    stdlib only.

    Returns {"snr0": snr at lag 0, "lag": the best integer lag in [-max_lag, max_lag] (> 0 = pdlang late),
    "lag_snr": the SNR at that lag over the overlap, "first_diff": the first index with |pd - pl| > thr
    (None when there is none)}. The scan ranks lags by sum((r - c)^2) / sum(r^2) from prefix sums and one
    dot product per lag; the two reported SNRs are then recomputed exactly. Ties go to the smaller |lag|."""
    from operator import mul
    n = min(len(pd), len(pl))
    pd, pl = list(pd[:n]), list(pl[:n])
    # a non-finite sample counts as a difference unless both renders hold the same bits there
    first = next((i for i in range(n) if not abs(pd[i] - pl[i]) <= thr
                  and array("f", [pd[i]]).tobytes() != array("f", [pl[i]]).tobytes()), None)
    if not (math.isfinite(sum(pd)) and math.isfinite(sum(pl))):
        # non-finite samples: no lag scan; snr0 = inf when bit-identical, else -inf
        snr0 = INF if array("f", pd).tobytes() == array("f", pl).tobytes() else -INF
        return {"snr0": snr0, "lag": 0, "lag_snr": snr0, "first_diff": first, "nonfinite": True}
    snr0 = _snr_exact(pd, pl)
    out = {"snr0": snr0, "lag": 0, "lag_snr": snr0, "first_diff": first}
    if n == 0 or snr0 == INF:
        return out
    p2, q2 = [0.0], [0.0]  # prefix sums of squares
    for x in pd:
        p2.append(p2[-1] + x * x)
    for x in pl:
        q2.append(q2[-1] + x * x)
    best = None
    for lag in sorted(range(-max_lag, max_lag + 1), key=lambda k: (abs(k), k)):
        if abs(lag) >= n:
            continue
        if lag >= 0:
            s, q = p2[n - lag], q2[n] - q2[lag]
            x = sum(map(mul, pd[: n - lag], pl[lag:]))
        else:
            s, q = p2[n] - p2[-lag], q2[n + lag]
            x = sum(map(mul, pd[-lag:], pl[: n + lag]))
        if s <= 0:
            continue
        rel = max(s + q - 2 * x, 0.0) / s
        if best is None or rel < best[0]:
            best = (rel, lag)
    if best is not None and best[1] != 0:
        ls = _snr_exact(*_overlap(pd, pl, best[1]))
        if ls > snr0:
            out["lag"], out["lag_snr"] = best[1], ls
    return out


def worst_lag(per_channel):
    """The row's lag entry: the channel whose lag-0 SNR is worst (its index added as "ch")."""
    if not per_channel:
        return None
    ch = min(range(len(per_channel)), key=lambda i: per_channel[i]["snr0"])
    return dict(per_channel[ch], ch=ch)


def lag_text(lg):
    if not lg:
        return ""
    fd = "none" if lg["first_diff"] is None else str(lg["first_diff"])
    return f"lag[ch{lg['ch']}]={lg['lag']:+d} ({fmt(lg['lag_snr'])} dB) first|d|>{DIFF_THR:g}@{fd}"


# ---------------------------------------------------------------- spectral view (pure, stdlib only)

SPEC_NFFT = 4096       # Welch segment length (reduced to the largest power of two <= the render when shorter)
SPEC_MIN_BINS = 3      # a third-octave band narrower than this many bins is merged into the next band up
SPEC_FLOOR_DB = -100.0  # a band below this (dB re the louder render's total power) in BOTH renders is "quiet"
SPEC_LOUD_DB = 40.0    # band_diff()'s loud_max: bands within this of the reference's loudest band
# The tone view (harmonics()) uses its own Welch spectrum with a 7-term Blackman-Harris window: Hann's
# sidelobes fall only as ~1/(pi d^3) (about -56 dBc 9 bins from a tone, measured), which would hide every
# harmonic or spur below that; the 7-term window's sidelobes are below -160 dB, its main lobe +/-7 bins.
BH7 = (0.27105140069342, 0.43329793923448, 0.21812299954311, 0.06592544638803, 0.01081174209837,
       0.00077658482522, 0.00001388721735)
HARM_LOBE = 8          # a tone's level = the power in +/-HARM_LOBE bins around its bin (BH7 main lobe + 1)
SPUR_GUARD = 12        # the spur search skips +/-SPUR_GUARD bins around DC and around f0 .. HARM_N*f0
HARM_N = 10            # harmonics 2..HARM_N
CLEAR_FRAC = 0.5       # a "clear fundamental": the peak's lobe holds >= this fraction of the non-DC power

_FFT_PLANS = {}


def _fft_plan(n):
    p = _FFT_PLANS.get(n)
    if p is None:
        if n < 2 or n & (n - 1):
            raise ValueError(f"fft size {n} is not a power of two >= 2")
        bits = n.bit_length() - 1
        rev = [int(format(i, f"0{bits}b")[::-1], 2) for i in range(n)]
        p = (rev, [math.cos(2 * math.pi * k / n) for k in range(n // 2)],
             [-math.sin(2 * math.pi * k / n) for k in range(n // 2)])
        _FFT_PLANS[n] = p
    return p


def fft(re, im):
    """Iterative radix-2 decimation-in-time FFT, X_k = sum_n x_n exp(-2 pi i k n / N). Returns new (re, im)
    lists; len(re) == len(im) must be a power of two."""
    n = len(re)
    rev, ct, st = _fft_plan(n)
    xr, xi = [re[i] for i in rev], [im[i] for i in rev]
    size = 2
    while size <= n:
        half, step = size // 2, n // size
        for s in range(0, n, size):
            k = 0
            for j in range(s, s + half):
                l = j + half
                wr, wi = ct[k], st[k]
                tr = wr * xr[l] - wi * xi[l]
                ti = wr * xi[l] + wi * xr[l]
                xr[l], xi[l] = xr[j] - tr, xi[j] - ti
                xr[j] += tr
                xi[j] += ti
                k += step
        size *= 2
    return xr, xi


def window(kind, n):
    """Periodic window of length n: "hann" or "bh7" (7-term Blackman-Harris, BH7)."""
    c = (0.5, 0.5) if kind == "hann" else BH7 if kind == "bh7" else None
    if c is None:
        raise ValueError(f"unknown window {kind!r}")
    return [sum(((-1) ** j) * a * math.cos(2 * math.pi * j * i / n) for j, a in enumerate(c)) for i in range(n)]


def welch_psd(x, nfft=SPEC_NFFT, win="hann"):
    """Averaged one-sided power spectrum of x (Welch: periodic `win` window (window()), 50% overlap). Returns (psd, nfft):
    psd[k], k = 0..nfft/2, at frequency k * sr / nfft, scaled so sum(psd) is x's mean square (Parseval; a
    sine of amplitude A holds A^2 / 2 in its lobe). nfft drops to the largest power of two <= len(x).
    ([], 0) for fewer than 16 samples; (None, 0) when x holds a non-finite sample. Two real segments go
    through one complex FFT (x + i y), so a 48000-sample render costs 11 FFTs of 4096 points."""
    n = len(x)
    if not all(map(math.isfinite, x)):
        return None, 0
    if n < 16:
        return [], 0
    while nfft > n:
        nfft //= 2
    hop, m = nfft // 2, nfft // 2
    w = window(win, nfft)
    u = sum(v * v for v in w)
    starts = list(range(0, n - nfft + 1, hop))
    acc = [0.0] * (m + 1)
    zero = [0.0] * nfft
    for i in range(0, len(starts), 2):
        a = starts[i]
        fa = [x[a + j] * w[j] for j in range(nfft)]
        if i + 1 < len(starts):
            b = starts[i + 1]
            fb = [x[b + j] * w[j] for j in range(nfft)]
        else:
            fb = zero
        zr, zi = fft(fa, fb)
        for k in range(m + 1):
            q = -k % nfft
            # X_k = (Z_k + conj Z_{N-k}) / 2,  Y_k = (Z_k - conj Z_{N-k}) / 2i
            xr, xim = zr[k] + zr[q], zi[k] - zi[q]
            yr, yim = zi[k] + zi[q], zr[k] - zr[q]
            acc[k] += 0.25 * (xr * xr + xim * xim + yr * yr + yim * yim)
    scale = 1.0 / (len(starts) * nfft * u)
    return [acc[k] * scale * (1.0 if k in (0, m) else 2.0) for k in range(m + 1)], nfft


def band_edges(sr, nfft, min_bins=SPEC_MIN_BINS):
    """Third-octave bands (base 2, centres 1000 * 2^(j/3) Hz) as bin ranges [lo, hi) over bins 1..nfft/2 (DC,
    bin 0, is excluded). A bin belongs to the band its centre frequency falls in; a band with fewer than
    min_bins bins is merged into the next band up (so the low end is one wider band), and a short top band
    into the one below. Returns [(lo, hi, f_lo_hz, f_hi_hz)]."""
    m, df = nfft // 2, sr / nfft
    bounds = []
    j = -40
    while True:
        hi_f = 1000.0 * 2 ** (j / 3 + 1 / 6)
        hb = min(m + 1, math.ceil(hi_f / df - 1e-9))
        if hb >= 1:
            bounds.append(hb)
        if hb >= m + 1:
            break
        j += 1
    out, lo = [], 1
    for hb in bounds:
        if hb - lo >= min_bins:
            out.append([lo, hb])
            lo = hb
    if lo < m + 1:
        if out:
            out[-1][1] = m + 1
        else:
            out.append([1, m + 1])
    return [(lo, hi, lo * df - df / 2, (hi - 1) * df + df / 2) for lo, hi in out]


def band_powers(psd, edges):
    return [sum(psd[lo:hi]) for lo, hi, _, _ in edges]


def _ratio_db(a, b):
    """10 log10(b / a): 0 when both are 0, +inf when only a is, -inf when only b is."""
    if a == 0 and b == 0:
        return 0.0
    if a == 0:
        return INF
    if b == 0:
        return -INF
    return 10 * math.log10(b / a)


def band_diff(pa, pb, floor_db=SPEC_FLOOR_DB):
    """Per-band level difference of band powers pb against pa in dB (b - a; a is the reference). A band that
    is below floor_db re the louder render's total power in BOTH renders is quiet (None) and left out of
    "max" (the largest |difference|), "rms" and "n" (bands compared). "worst" is the index of the max band
    (None when max is 0); "loud_max" the largest |difference| over the bands within SPEC_LOUD_DB of pa's
    loudest band. Two silent renders give silent=True and 0 dB."""
    ta, tb = sum(pa), sum(pb)
    ref = max(ta, tb)
    if ref == 0:
        return {"diff": [0.0] * len(pa), "max": 0.0, "rms": 0.0, "n": 0, "worst": None, "silent": True}
    fl = ref * 10 ** (floor_db / 10)
    d = [None if (x <= fl and y <= fl) else _ratio_db(x, y) for x, y in zip(pa, pb)]
    live = [(abs(v), i) for i, v in enumerate(d) if v is not None]
    if not live:
        return {"diff": d, "max": 0.0, "rms": 0.0, "n": 0, "worst": None, "loud_max": 0.0}
    mx, wi = max(live)
    rmsd = math.sqrt(sum(v * v for v, _ in live) / len(live)) if mx != INF else INF
    # the same max over the reference's loud bands only (within SPEC_LOUD_DB of its loudest band): where the
    # signal is, as opposed to bands holding only an error floor
    top = max(pa)
    loud = [v for v, i in live if top > 0 and pa[i] >= top * 10 ** (-SPEC_LOUD_DB / 10)]
    return {"diff": d, "max": mx, "rms": rmsd, "n": len(live), "worst": wi if mx > 0 else None,
            "loud_max": max(loud) if loud else None}


def _lobe(psd, kc, half, skip=None):
    lo, hi = max(0, kc - half), min(len(psd) - 1, kc + half)
    return sum(psd[k] for k in range(lo, hi + 1) if skip is None or k not in skip)


def harmonics(psd, sr, nfft, f0=None, nh=HARM_N):
    """Tone view of one spectrum. f0=None: the fundamental is the largest bin above the DC guard, refined by
    a parabola through the log powers of its neighbours. Its level f0_db is 10 log10 of the power in
    +/-HARM_LOBE bins (dB re a mean square of 1: a full-scale sine is -3.01 dB); "frac" is that power's share
    of all power above bin HARM_LOBE, and clear = frac >= CLEAR_FRAC and the peak bin is >= 30 dB above the
    mean bin within 3*SPUR_GUARD outside its lobe (so a low-pass noise slope is not a tone). Pass a "bh7"
    welch_psd() spectrum (Hann's sidelobes would mask everything below about -56 dBc). "h" lists harmonics 2..nh (None above
    Nyquist) in dB re the fundamental, "h_max" the largest; "spur_hz" / "spur_db" the largest remaining
    lobe outside +/-SPUR_GUARD bins of DC and of f0..nh*f0, re the fundamental. Pass f0 to measure another
    engine at the reference's fundamental. None when the spectrum holds no power above DC."""
    m, df = len(psd) - 1, sr / nfft
    if m < 2 * SPUR_GUARD:
        return None
    total = sum(psd[HARM_LOBE + 1:])
    if total <= 0:
        return None
    if f0 is None:
        k = max(range(HARM_LOBE + 1, m), key=lambda i: psd[i])
        l, c, r = (math.log(max(psd[k + o], 1e-300)) for o in (-1, 0, 1))
        den = l - 2 * c + r
        p = 0.5 * (l - r) / den if den < 0 else 0.0
        f0 = (k + max(-0.5, min(0.5, p))) * df
    k0 = round(f0 / df)
    p1 = _lobe(psd, k0, HARM_LOBE)
    # a peak, not a coloured-noise slope: the peak bin stands >= 30 dB above the mean bin just outside its lobe
    nb = [psd[k] for k in range(max(SPUR_GUARD + 1, k0 - 3 * SPUR_GUARD), min(m, k0 + 3 * SPUR_GUARD) + 1)
          if abs(k - k0) > HARM_LOBE]
    peaky = not nb or psd[min(m, max(0, k0))] >= 1000.0 * (sum(nb) / len(nb))
    out = {"f0": f0, "f0_db": 10 * math.log10(p1) if p1 > 0 else -INF, "frac": p1 / total,
           "clear": p1 / total >= CLEAR_FRAC and peaky}
    hs, guard = [], set(range(0, SPUR_GUARD + 1))
    for h in range(1, nh + 1):
        kh = round(h * f0 / df)
        if kh <= m:
            guard.update(range(max(0, kh - SPUR_GUARD), min(m, kh + SPUR_GUARD) + 1))
        if h == 1:
            continue
        hs.append(_ratio_db(p1, _lobe(psd, kh, HARM_LOBE)) if kh + HARM_LOBE <= m and p1 > 0 else None)
    out["h"] = hs
    live = [v for v in hs if v is not None]
    out["h_max"] = max(live) if live else None
    rest = [k for k in range(m + 1) if k not in guard]
    if rest and p1 > 0:
        ks = max(rest, key=lambda i: psd[i])
        out["spur_hz"], out["spur_db"] = ks * df, _ratio_db(p1, _lobe(psd, ks, HARM_LOBE, guard))
    else:
        out["spur_hz"], out["spur_db"] = None, None
    return out


SPEC_PAIRS = (("pd", "hvcc"), ("pd", "pdlang"), ("hvcc", "pdlang"))


def spectrum_report(split, sr, nfft=SPEC_NFFT):
    """The spectral comparison of one row (report-only). split: {engine: [channel vectors]}
    for any of pd / hvcc / pdlang. Per channel: each engine's Welch spectrum summed into third-octave bands;
    per pair (first named = reference) band_diff(); and, when pd's channel has a clear fundamental (else
    hvcc's), harmonics() of every engine at that f0. Returns {"nfft", "bands": [[f_lo, f_hi]], "pairs":
    {"a,b": [per-channel band_diff or None]}, "harm": [per-channel {"ref", engine: harmonics} or None],
    "nonfinite": [engines with a non-finite sample]}."""
    engines = [e for e in ("pd", "hvcc", "pdlang") if e in split]
    nch = min(len(split[e]) for e in engines) if engines else 0
    psd, used, bad = {}, None, []
    for e in engines:
        psd[e] = []
        for ch in range(nch):
            p, nf = welch_psd(split[e][ch], nfft)
            if p is None:
                bad.append(e)
            elif p:
                used = nf
            psd[e].append(p)
    out = {"nfft": used, "bands": [], "pairs": {}, "harm": [], "nonfinite": sorted(set(bad))}
    if not used:
        return out
    edges = band_edges(sr, used)
    out["bands"] = [[round(a, 1), round(b, 1)] for _, _, a, b in edges]
    bp = {e: [band_powers(p, edges) if p and len(p) == used // 2 + 1 else None for p in psd[e]] for e in engines}
    for a, b in SPEC_PAIRS:
        if a in bp and b in bp:
            out["pairs"][f"{a},{b}"] = [band_diff(x, y) if x is not None and y is not None else None
                                        for x, y in zip(bp[a], bp[b])]
    def tone_psd(e, ch):  # the BH7 spectrum for the tone view, only for usable channels
        p = psd.get(e, [None] * nch)[ch]
        if not p or len(p) != used // 2 + 1:
            return None
        q, nf = welch_psd(split[e][ch], used, "bh7")
        return q if nf == used else None

    for ch in range(nch):
        h = None
        for ref in ("pd", "hvcc"):
            p = tone_psd(ref, ch)
            hr = harmonics(p, sr, used) if p else None
            if hr and hr["clear"]:
                h = {"ref": ref, ref: hr}
                for e in engines:
                    q = tone_psd(e, ch) if e != ref else None
                    if q:
                        h[e] = harmonics(q, sr, used, f0=hr["f0"])
                break
        out["harm"].append(h)
    return out


def spec_worst(pair_list):
    """The row's entry for one pair: the channel with the largest max band difference (index as "ch")."""
    xs = [(d["max"], ch) for ch, d in enumerate(pair_list or []) if d is not None]
    if not xs:
        return None
    _, ch = max(xs)
    d = pair_list[ch]
    return {"ch": ch, "max": d["max"], "rms": d["rms"], "n": d["n"], "worst": d["worst"],
            "loud_max": d.get("loud_max")}


def spectrum_text(r):
    """One indented report line for a row with a spectrum (printed under the row's SNR line)."""
    sp = r.get("spectrum")
    if not sp:
        return "    spectrum: " + (r.get("spectrum_error") or "-")
    if not sp.get("nfft"):
        return "    spectrum: no usable render" + (f" (non-finite: {','.join(sp['nonfinite'])})"
                                                    if sp.get("nonfinite") else "")
    parts = []
    for k in (f"{a},{b}" for a, b in SPEC_PAIRS):
        w = spec_worst(sp["pairs"].get(k))
        if w is not None:
            band_s = ""
            if w["worst"] is not None:
                fl, fh = sp["bands"][w["worst"]]
                band_s = f"@{fl:.0f}-{fh:.0f}Hz"
            parts.append(f"{k} max/rms={fmt(w['max'])}/{fmt(w['rms'])}{band_s} loud={fmt(w['loud_max'])}")
    hs = [(ch, h) for ch, h in enumerate(sp.get("harm") or []) if h]
    if hs:
        ch, h = hs[0]
        ref = h[h["ref"]]
        eng = "/".join(e for e in ("pd", "hvcc", "pdlang") if h.get(e))
        hm = "/".join(fmt(h[e]["h_max"]) for e in ("pd", "hvcc", "pdlang") if h.get(e))
        sm = "/".join(fmt(h[e]["spur_db"]) for e in ("pd", "hvcc", "pdlang") if h.get(e))
        parts.append(f"f0[ch{ch}]={ref['f0']:.2f}Hz ({h['ref']}, {fmt(ref['f0_db'])} dB) H2-{HARM_N} max {eng}="
                     f"{hm} spur={sm} dBc")
    tail = f" nfft={sp['nfft']} {len(sp['bands'])} bands, {r.get('spectrum_s', 0):.2f} s"
    if sp.get("nonfinite"):
        tail += f" (non-finite, not compared: {','.join(sp['nonfinite'])})"
    if r.get("noise_closure") and not r.get("noise"):
        tail += " (noise~ in an abstraction)"
    return "    spectrum: " + ("; ".join(parts) or "-") + ";" + tail


def spectrum_summary(results):
    """Rows with a spectrum, split noise~ (by the patch closure) vs other; per pair the largest and the median
    worst-channel max band difference; rows with a clear fundamental; total spectral wall time."""
    sp = [r for r in results if r.get("spectrum") and r["spectrum"].get("nfft")]
    out = {"rows": len(sp), "errors": sum(1 for r in results if r.get("spectrum_error")),
           "wall_s": round(sum(r.get("spectrum_s", 0) for r in results), 2), "groups": {}}
    for g, sel in (("noise~", lambda r: r.get("noise_closure")), ("other", lambda r: not r.get("noise_closure"))):
        rs = [r for r in sp if sel(r)]
        gd = {"rows": len(rs), "tonal": sum(1 for r in rs if any(r["spectrum"].get("harm") or []))}
        for a, b in SPEC_PAIRS:
            k = f"{a},{b}"
            xs = sorted(w["max"] for w in (spec_worst(r["spectrum"]["pairs"].get(k)) for r in rs) if w)
            gd[k] = {"n": len(xs), "max": xs[-1] if xs else None, "median": xs[len(xs) // 2] if xs else None}
        out["groups"][g] = gd
    return out


def spectrum_summary_text(s):
    out = [f"  spectrum (--spectrum; report-only, no bar): {s['rows']} renders, {s['errors']} errors, "
           f"{s['wall_s']} s spectral time (summed over rows)"]
    for g, gd in s["groups"].items():
        out.append(f"    {g:7} {gd['rows']} renders ({gd['tonal']} with a clear fundamental); worst-channel max "
                   "band difference (median / max): " +
                   "  ".join(f"{k} {fmt(gd[k]['median'])}/{fmt(gd[k]['max'])}" for k in (f"{a},{b}" for a, b in SPEC_PAIRS)))
    return "\n".join(out)


# ---------------------------------------------------------------- phase view (--phase; pure, stdlib only)

PHASE_SEGS = 8           # the drift: the aligned render split into this many equal segments
PHASE_HARM_DBC = -60.0   # "h_dphi_max": harmonics at least this loud (dB re the fundamental) in the reference
PHASE_LAG_DB = 60.0      # the lag fit's bins: cross power within this of the loudest bin's
PHASE_FLOOR_SEED = 1     # the floor's pseudo-random perturbations
PHASE_FLOOR_DRAWS = 3    # the floor is the largest over this many independent draws


class Exact(float):
    """A float enc() writes unrounded: phase numbers go down to 1e-12 rad, and enc() rounds other floats to
    4 decimals."""


def _ex(x):
    return None if x is None else Exact(x)


def _ulp32(x):
    """The binary32 ulp at |x| (the smallest subnormal's spacing below the normal range)."""
    m, e = math.frexp(abs(x))
    return 2.0 ** -149 if m == 0 or e < -125 else 2.0 ** (e - 24)


def _wrap(p):
    """p reduced to [-pi, pi)."""
    return (p + math.pi) % (2 * math.pi) - math.pi


def _cross_frames(a, b, nfft, w):
    """Welch frames (window w, 50% overlap) of two equal-length real signals, one complex FFT per frame
    (a + i b). Returns ([(centre sample, [conj(A_k) * B_k for k = 0..nfft/2])], sum |A_k|^2, sum |B_k|^2)."""
    m = nfft // 2
    frames, pa, pb = [], [0.0] * (m + 1), [0.0] * (m + 1)
    for s in range(0, len(a) - nfft + 1, m):
        zr, zi = fft([a[s + j] * w[j] for j in range(nfft)], [b[s + j] * w[j] for j in range(nfft)])
        c = []
        for k in range(m + 1):
            q = -k % nfft
            # A_k = (Z_k + conj Z_{N-k}) / 2,  B_k = (Z_k - conj Z_{N-k}) / 2i
            ar, ai = 0.5 * (zr[k] + zr[q]), 0.5 * (zi[k] - zi[q])
            br, bi = 0.5 * (zi[k] + zi[q]), 0.5 * (zr[q] - zr[k])
            c.append(complex(ar * br + ai * bi, ar * bi - ai * br))
            pa[k] += ar * ar + ai * ai
            pb[k] += br * br + bi * bi
        frames.append((s + m, c))
    return frames, pa, pb


def _csum(frames):
    return [sum(col, 0j) for col in zip(*(c for _, c in frames))]


def _lobe_c(c, kc, half):
    return sum(c[max(0, kc - half): kc + half + 1], 0j)


def _lag_fit(c, nfft):
    """The sub-sample lag in samples (> 0: b late) from the cross-spectrum's phase slope, a weighted least squares
    line through the origin: tau = -sum(|C_k| w_k phi_k) / sum(|C_k| w_k^2), w_k = 2 pi k / nfft rad/sample,
    phi_k = arg C_k, over bins 1 .. nfft/2 - 1 whose |C_k| is within PHASE_LAG_DB of the largest. None when no
    bin qualifies. Unambiguous for |tau| < 1/2 sample (|phi_k| < pi / 2 at every bin). On a pure tone every bin of
    its lobe holds the tone's one phase, so the fit reads it at the lobe's weighted frequency: about 1e-3 of tau
    off (a phase lead and a lag are one thing there)."""
    mags = [abs(v) for v in c]
    top = max(mags[1:-1], default=0.0)
    if top <= 0:
        return None
    th = top * 10 ** (-PHASE_LAG_DB / 10)
    num = den = 0.0
    for k in range(1, len(c) - 1):
        if mags[k] >= th:
            om = 2 * math.pi * k / nfft
            num += mags[k] * om * math.atan2(c[k].imag, c[k].real)
            den += mags[k] * om * om
    return -num / den if den > 0 else None


def _slope(pts):
    """Least-squares slope of [(t, v)]; None for fewer than two points."""
    if len(pts) < 2:
        return None
    mt = sum(t for t, _ in pts) / len(pts)
    mv = sum(v for _, v in pts) / len(pts)
    den = sum((t - mt) ** 2 for t, _ in pts)
    return sum((t - mt) * (v - mv) for t, v in pts) / den if den > 0 else None


def phase_report(a, b, sr, nfft=SPEC_NFFT, segs=PHASE_SEGS, floor=True):
    """The phase of render b against reference a (one channel; report-only). Pure, stdlib only.

    b is first aligned by the best integer lag (lag_report(), only when the lag-0 SNR is below BAR_DB and a has no
    clear fundamental: a tone's integer lag is ambiguous by whole periods, its phase is not). On the
    aligned pair, Welch frames with the 7-term Blackman-Harris window (BH7, nfft points, 50% overlap) give the
    cross-spectrum C_k = sum over frames of conj(A_k) B_k, whose argument is b's phase minus a's at bin k:
    - "lag": the integer lag plus _lag_fit()'s sub-sample lag over the whole render, in samples (> 0: b late);
    - when a has a clear fundamental (harmonics() on a's BH7 spectrum), "tones": per harmonic h = 1 .. HARM_N
      below Nyquist, "dphi" = arg of C summed over the +/-HARM_LOBE bins of the tone (rad, b - a, in [-pi, pi]),
      "gain_db" = b's level re a's in that lobe, "dbc" = a's level re its fundamental; "dphi" = the
      fundamental's, "h_dphi_max" = the largest |dphi| over harmonics at least PHASE_HARM_DBC loud;
    - "drift": the render split into `segs` equal segments (each frame in the segment holding its centre), per
      segment the fundamental's dphi (unwrapped from segment to segment; rad) or, with no clear fundamental, the
      segment's lag (samples); "slope" its least-squares slope per second (rad/s or samples/s), "max" the
      largest |value|, "unit", "points" [[t_s, value]];
    - "floor" (floor=True): the same numbers between two copies of a, each moved by an independent pseudo-random
      error uniform in +/- half a binary32 ulp of each sample (seeded, PHASE_FLOOR_SEED), the largest |value|
      over PHASE_FLOOR_DRAWS draws: what two binary32 renders of one exact signal differ by. A number at or
      below its floor is not resolved.
    Returns {"identical": True} for bit-equal renders, {"nonfinite": True} with a non-finite sample, {"short":
    True} below 64 aligned samples, {"silent": True} when a holds no power above DC."""
    n = min(len(a), len(b))
    a, b = list(a[:n]), list(b[:n])
    if not (all(map(math.isfinite, a)) and all(map(math.isfinite, b))):
        return {"nonfinite": True}
    if a == b:
        return {"identical": True}
    nf = nfft
    while nf > n:
        nf //= 2
    if nf < 64:
        return {"short": True}
    snr0 = _snr_exact(a, b)
    # a tone's integer lag is ambiguous by whole periods (lag_report() may pick one): a tonal reference is not shifted
    psd0 = welch_psd(a, nf, "bh7")[0]
    if sum(psd0[1:]) <= 0:
        return {"silent": True}
    h0 = harmonics(psd0, sr, nf)
    ilag = lag_report(a, b)["lag"] if snr0 < BAR_DB and not (h0 and h0["clear"]) else 0
    ra, rb = _overlap(a, b, ilag)
    while nf > len(ra):
        nf //= 2
    if nf < 64:
        return {"short": True}
    m, df = nf // 2, sr / nf
    w = window("bh7", nf)
    frames, pa, pb = _cross_frames(ra, rb, nf, w)
    scale = 1.0 / (len(frames) * nf * sum(v * v for v in w))
    psd = [pa[k] * scale * (1.0 if k in (0, m) else 2.0) for k in range(m + 1)]
    if sum(psd[1:]) <= 0:
        return {"silent": True}
    c = _csum(frames)
    frac = _lag_fit(c, nf)
    out = {"snr0": _ex(snr0), "int_lag": ilag, "nfft": nf, "frames": len(frames),
           "lag": _ex(None if frac is None else ilag + frac), "f0": None, "tones": [], "dphi": None,
           "h_dphi_max": None}
    hr = harmonics(psd, sr, nf)
    k0 = None
    if hr and hr["clear"]:
        out["f0"] = _ex(hr["f0"])
        for h in range(1, HARM_N + 1):
            kh = round(h * hr["f0"] / df)
            if kh + HARM_LOBE > m:
                break
            s = _lobe_c(c, kh, HARM_LOBE)
            lo, hi = max(0, kh - HARM_LOBE), kh + HARM_LOBE + 1
            out["tones"].append({"h": h, "hz": _ex(h * hr["f0"]), "dbc": _ex(0.0 if h == 1 else hr["h"][h - 2]),
                                 "dphi": _ex(math.atan2(s.imag, s.real)),
                                 "gain_db": _ex(_ratio_db(sum(pa[lo:hi]), sum(pb[lo:hi])))})
        if out["tones"]:
            k0 = round(hr["f0"] / df)
            out["dphi"] = out["tones"][0]["dphi"]
            hx = [abs(t["dphi"]) for t in out["tones"][1:] if t["dbc"] is not None and t["dbc"] >= PHASE_HARM_DBC]
            out["h_dphi_max"] = _ex(max(hx)) if hx else None
    seg_len, groups = len(ra) / segs, {}
    for fr in frames:
        groups.setdefault(min(segs - 1, int(fr[0] // seg_len)), []).append(fr)
    pts = []
    for g in sorted(groups):
        fr = groups[g]
        t = sum(x for x, _ in fr) / len(fr) / sr
        cs = _csum(fr)
        if k0 is not None:
            s = _lobe_c(cs, k0, HARM_LOBE)
            v = math.atan2(s.imag, s.real)
            if pts:  # unwrap: the step from the previous segment taken in [-pi, pi)
                v = pts[-1][1] + _wrap(v - pts[-1][1])
        else:
            v = _lag_fit(cs, nf)
            v = None if v is None else ilag + v
        if v is not None:
            pts.append((t, v))
    sl = _slope(pts)
    out["drift"] = {"unit": "rad/s" if k0 is not None else "samples/s", "slope": _ex(sl), "segs": len(pts),
                    "max": _ex(max(abs(v) for _, v in pts)) if pts else None,
                    "points": [[_ex(t), _ex(v)] for t, v in pts]}
    if floor:
        rnd = random.Random(PHASE_FLOOR_SEED)
        fls = []
        for _ in range(PHASE_FLOOR_DRAWS):
            fa = [x + (rnd.random() - 0.5) * _ulp32(x) for x in ra]
            fb = [x + (rnd.random() - 0.5) * _ulp32(x) for x in ra]
            fls.append(phase_report(fa, fb, sr, nf, segs, floor=False))

        def fmax(get):
            xs = [abs(v) for v in (get(f) for f in fls) if v is not None]
            return _ex(max(xs)) if xs else None
        out["floor"] = {"lag": fmax(lambda f: f.get("lag")), "dphi": fmax(lambda f: f.get("dphi")),
                        "h_dphi_max": fmax(lambda f: f.get("h_dphi_max")),
                        "drift": fmax(lambda f: (f.get("drift") or {}).get("slope"))}
    return out


def phase_worst(chs):
    """The row's entry for one pair: the measured channel with the lowest lag-0 SNR (the first on a tie), its
    index added as "ch". None when no channel was measured."""
    xs = [(p["snr0"], ch) for ch, p in enumerate(chs or []) if p and "nfft" in p]
    if not xs:
        return None
    ch = min(xs)[1]
    return dict(chs[ch], ch=ch)


def _g(x, signed=False):
    if x is None:
        return "-"
    return f"{x:+.3g}" if signed else f"{x:.3g}"


def phase_text(r):
    """One indented report line for a row measured by --phase (printed under the row's SNR line)."""
    ph = r.get("phase")
    if not ph:
        return "    phase: " + (r.get("phase_error") or "-")
    parts = []
    for k, chs in ph.items():
        w = phase_worst(chs)
        if w is None:
            st = sorted({s for p in chs for s in ("identical", "nonfinite", "short", "silent") if p and p.get(s)})
            parts.append(f"{k} {'/'.join(st) or '-'} on every channel")
            continue
        fl = w.get("floor") or {}
        s = f"{k} ch{w['ch']}"
        if w.get("f0") is not None:
            g0 = w["tones"][0]["gain_db"]
            s += (f" f0={w['f0']:.2f}Hz dphi={_g(w['dphi'], True)} rad (floor {_g(fl.get('dphi'))})"
                  f" H2-{HARM_N}>={PHASE_HARM_DBC:.0f}dBc max {_g(w['h_dphi_max'])} (floor {_g(fl.get('h_dphi_max'))})"
                  f" gain={_g(g0, True)} dB;")
        s += f" lag={_g(w['lag'], True)} smp (floor {_g(fl.get('lag'))});"
        d = w["drift"]
        s += (f" drift={_g(d['slope'], True)} {d['unit']} over {d['segs']} segs (|max| {_g(d['max'])},"
              f" floor {_g(fl.get('drift'))}); snr0={fmt(w['snr0'])} dB")
        parts.append(s)
    return "    phase: " + "; ".join(parts) + f"; {r.get('phase_s', 0):.2f} s"


def phase_summary(results):
    """Rows measured by --phase: per pair the rows identical / measured / tonal, and the largest |dphi|,
    |h_dphi_max|, |lag| and |drift slope| (tonal channels, rad/s) over every measured channel, each with its row."""
    out = {"rows": sum(1 for r in results if r.get("phase")),
           "errors": sum(1 for r in results if r.get("phase_error")),
           "wall_s": round(sum(r.get("phase_s", 0) for r in results), 2), "pairs": {}}
    for r in results:
        for k, chs in (r.get("phase") or {}).items():
            pd_ = out["pairs"].setdefault(k, {"identical": 0, "measured": 0, "tonal": 0})
            ms = [p for p in chs if p and "nfft" in p]
            if not ms:
                pd_["identical"] += all(p and p.get("identical") for p in chs)
                continue
            pd_["measured"] += 1
            pd_["tonal"] += any(p.get("f0") is not None for p in ms)
            for key, get in (("dphi", lambda p: p.get("dphi")), ("h_dphi_max", lambda p: p.get("h_dphi_max")),
                             ("lag", lambda p: p.get("lag")),
                             ("drift", lambda p: p["drift"]["slope"] if p.get("f0") is not None else None)):
                for p in ms:
                    v = get(p)
                    if v is not None and (key not in pd_ or abs(v) > pd_[key][0]):
                        pd_[key] = [_ex(abs(v)), r["row"]]
    return out


def phase_summary_text(s):
    out = [f"  phase (--phase; report-only, no bar): {s['rows']} renders, {s['errors']} errors, "
           f"{s['wall_s']} s phase time (summed over rows)"]
    for k, p in s["pairs"].items():
        mx = "  ".join(f"|{key}| {_g(p[key][0])} ({p[key][1]})" if key in p else f"|{key}| -"
                       for key in ("dphi", "h_dphi_max", "lag", "drift"))
        out.append(f"    {k}: {p['identical']} identical, {p['measured']} measured ({p['tonal']} tonal); max {mx}")
    return "\n".join(out)


def patch_closure_text(pd, _seen=None):
    """The patch's text plus that of every abstraction it instantiates (an object `name` with a `name.pd` in
    the patch's directory), recursively; each file read once."""
    pd = Path(pd).resolve()
    seen = set() if _seen is None else _seen
    if pd in seen or not pd.is_file():
        return ""
    seen.add(pd)
    t = pd.read_text(errors="replace")
    parts = [t]
    for mo in re.finditer(r"#X obj -?\d+ -?\d+ ([^\s;,]+)", t):
        ab = pd.parent / (mo.group(1) + ".pd")
        if ab.is_file():
            parts.append(patch_closure_text(ab, seen))
    return "\n".join(parts)


def fmt(x):
    if x is None:
        return "-"
    if x == INF:
        return "inf"
    if x == -INF:
        return "-inf"
    return f"{x:.2f}"


def summary_text(s):
    c = s["counts"]
    out = [f"pdref summary: {s['total']} renders (row x geometry, the sweep's set; report-only, no verdict)",
           "  banded by worst-channel snr(pd,pdlang): " + "  ".join(f"{k}: {c[k]}" for k in BANDS),
           "  not banded: " + "  ".join(f"{k}: {c[k]}" for k in UNBANDED),
           f"  intra-pd: {s['pd_intra_rows']} rows rendered N>=2 times, {s['pd_intra_identical']} bit-identical, "
           f"min {fmt(s['pd_intra_min'])} dB; pd-unstable (< {BAR_DB:.0f} dB): {c['pd-unstable']}",
           f"  hvcc != pdlang (worst snr(hvcc,pdlang) < {BAR_DB:.0f}): {len(s['hvcc_pdlang_differ'])} rows; "
           "closer to pd: " + "  ".join(f"{k}: {v}" for k, v in s["closer_counts"].items())]
    for d in s["hvcc_pdlang_differ"]:
        out.append(f"    {d['row'][:44]:44} closer={d['closer']:6} pd,pdlang={fmt(d['pd,pdlang'])} "
                   f"pd,hvcc={fmt(d['pd,hvcc'])} hvcc,pdlang={fmt(d['hvcc,pdlang'])} [{d['category']}]")
    if s.get("noise_pd_rows"):  # pd mode only: hvcc mode has no such rows
        out.append(f"  noise~ rows compared sample-wise (pd mode, Pd's generator): {s['noise_pd_rows']} "
                   "(banded above, or pd-unstable)")
    lg = s.get("lag")
    if lg is not None:
        out.append(f"  lag report (deterministic rows < {BAR_DB:.0f} dB; best integer lag of pdlang vs pd within "
                   f"+/-{LAG_MAX}, > 0 = pdlang late): {lg['rows']} rows, nonzero lag {lg['nonzero_lag']}, "
                   f"of which >= {BAR_DB:.0f} dB at that lag {lg['nonzero_lag_ge90']}; worst {min(15, lg['rows'])}:")
        for d in lg["list"][:15]:
            out.append(f"    {d['row'][:44]:44} snr0={fmt(d['snr0'])} {lag_text(d)} [{d['category']}]")
    out.append(f"  pd console errors/warnings (informational, still banded): {len(s['pd_console'])} rows")
    for d in s["pd_console"]:
        out.append(f"    {d['row'][:44]:44} [{d['category']}] " + " | ".join(d["pd_console"])[:140])
    return "\n".join(out)


# ---------------------------------------------------------------- renders

def _mods():
    import harness as H  # noqa: E402
    import sweep as S  # noqa: E402
    return H, S


PD_DRIVER_C = HARNESS / "pd_render_driver.c"


def build_pd_driver(out: Path):
    """Compile pd_render_driver.c against the static libpd under $PDLANG_LIBPD."""
    H, S = _mods()
    libpd = Path(os.environ.get("PDLANG_LIBPD", "/opt/libpd"))
    lib, inc = libpd / "lib" / "libpd.a", libpd / "include" / "libpd"
    if not lib.is_file():
        raise SystemExit(f"pdref: {lib} not found (run inside the pdlang-ci image or set PDLANG_LIBPD)")
    exe = out / "pd_render_driver"
    p = S.sh([H.CC, "-O2", "-Wall", "-I", str(inc), "-o", str(exe), str(PD_DRIVER_C), str(lib),
              "-lm", "-lpthread", "-ldl"])
    if p.returncode:
        raise SystemExit(f"pdref: pd driver build failed:\n{p.stderr[-2000:]}")
    return exe


def channels(v, nch, bs, blocks):
    """Channel-major-per-block render -> list of per-channel vectors."""
    out = [[] for _ in range(nch)]
    for b in range(blocks):
        base = b * nch * bs
        for ch in range(nch):
            out[ch].extend(v[base + ch * bs: base + (ch + 1) * bs])
    return out


def rms(v):
    return (sum(x * x for x in v) / len(v)) ** 0.5 if v else 0.0


EVENT_ARITY = {"float": 2, "bang": 1, "note": 3, "ctl": 3}


def parse_events(text):
    """Check a pd driver events file (pd_render_driver.c's format); returns [(sample, kind, args)] in file
    order. Raises ValueError("line N: ...") on a bad line. `#` starts a comment; blank lines are skipped."""
    out = []
    for n, ln in enumerate(text.splitlines(), 1):
        f = ln.split("#", 1)[0].split()
        if not f:
            continue
        if len(f) < 2 or f[1] not in EVENT_ARITY:
            raise ValueError(f"line {n}: expected `<sample> float|bang|note|ctl ...`: {ln.strip()!r}")
        if not re.fullmatch(r"\d+", f[0]):
            raise ValueError(f"line {n}: sample must be an integer >= 0: {f[0]!r}")
        kind, args = f[1], f[2:]
        if len(args) != EVENT_ARITY[kind]:
            raise ValueError(f"line {n}: {kind} takes {EVENT_ARITY[kind]} argument(s), got {len(args)}")
        try:
            if kind == "float":
                args = [args[0], float(args[1])]
            elif kind in ("note", "ctl"):
                args = [int(a) for a in args]
        except ValueError:
            raise ValueError(f"line {n}: bad number in {ln.strip()!r}") from None
        out.append((int(f[0]), kind, args))
    return out


def pd_driver_opts(events=None, host_block=None):
    """The pd driver's trailing argv for --pd-events / --pd-host-block (empty without them)."""
    o = []
    if events is not None:
        o += ["--events", str(events)]
    if host_block is not None:
        if host_block <= 0:
            raise ValueError(f"host block {host_block}: must be positive")
        o += ["--host-block", str(host_block)]
    return o


def render_pd(drv, pd, d, sr, bs, blocks, nch, k=1, pd_opts=()):
    """One pd driver process; render k goes to pd.f32 (k=1) or pd_<k>.f32. pd_opts: pd_driver_opts()."""
    H, S = _mods()
    tag = "pd" if k == 1 else f"pd_{k}"
    f = d / f"{tag}.f32"
    if f.exists():
        f.unlink()
    p = S.sh([str(drv), str(pd), str(f), str(sr), str(bs), str(blocks), str(nch)] + list(pd_opts))
    (d / f"{tag}.stderr.txt").write_text(p.stderr)
    if p.returncode:
        raise RuntimeError(f"pd driver rc={p.returncode}: {S.first_line(p.stderr)}")
    m = re.search(r"samples=(\d+) ticks=(\d+) create_errors=(\d+)", p.stdout)
    if not m:
        raise RuntimeError(f"pd driver gave no OK line: {p.stdout[:200]}")
    samples, ticks, cerr = (int(x) for x in m.groups())
    v = H.read_f32(f)
    if samples != nch * bs * blocks or len(v) != samples:  # equal-work assertion (R5)
        raise RuntimeError(f"pd render geometry: {len(v)} samples, expected {nch * bs * blocks}")
    return v, ticks, cerr, console_errors(p.stderr)


def console_errors(text):
    """Distinct `error:` / `warning:` lines Pd printed (other than `couldn't create`, counted by the driver)."""
    return sorted({ln.split("pd_print: ", 1)[-1].strip() for ln in text.splitlines()
                   if re.search(r"\b(error|warning): ", ln) and "couldn't create" not in ln})


def write_f32(path, v):
    """Write samples as little-endian float32 (the renders' on-disk format)."""
    a = array("f", v)
    if sys.byteorder != "little":
        a.byteswap()
    Path(path).write_bytes(a.tobytes())


def render_pdlang(binp, pd, d, sr, bs, blocks, extra, hv_len, pdlang_args=()):
    H, S = _mods()
    o, ll, exe, f = d / "natM.o", d / "natM.ll", d / "natM", d / "natM.f32"
    e = S.sh(pdlang_argv(binp, pd, o, ll, extra, pdlang_args))
    if e.returncode:
        raise RuntimeError(f"pdlang emit rc={e.returncode}: {S.first_line(e.stderr)}")
    lk = S.sh(["gcc", "-O2", "-o", str(exe), str(S.shim_path("pdlang_render_shim.c")), str(o), "-lm"])
    if lk.returncode:
        raise RuntimeError(f"pdlang link: {lk.stderr.strip()[-200:]}")
    if f.exists():
        f.unlink()
    rr = S.sh([str(exe), str(f), str(sr), str(bs), str(blocks)])
    if rr.returncode:
        raise RuntimeError(f"pdlang run rc={rr.returncode}")
    c, _ = S.fit_to_oracle(hv_len, H.read_f32(f), bs, blocks)
    return c


# ---------------------------------------------------------------- pdlang host events

CTX_SHIM = "pdlang_param_shim.c"   # the ctx ABI driver (stdin `send` / `process` lines), reused unchanged
PD_DRIVER_HOST_BLOCK = 64          # pd_render_driver.c's --host-block default (one libpd tick)
# hvcc's MIDI receivers (libs/pd/notein.pd / ctlin.pd: `r __hv_notein` -> `unpack f f f` = pitch velocity channel,
# `r __hv_ctlin` -> value cc channel; channel 0-based, the abstraction adds 1, as libpd's notein does)
MIDI_RECV = {"note": "__hv_notein", "ctl": "__hv_ctlin"}


def hv_hash(name):
    """hvcc's hash of a receiver name (`param_vectors.hv_hash`, imported on first use)."""
    import param_vectors  # noqa: E402  (lazy: its imports are heavier than this report needs)
    return param_vectors.hv_hash(name)


def event_message(kind, args):
    """(receiver name, floats) a host of hvcc's API sends for one parse_events() event: float -> [x], bang -> []
    (n = 0 is a bang, docs/STATE-ABI.md "Host parameters"), note ch pitch vel -> __hv_notein [pitch, vel, ch],
    ctl ch cc val -> __hv_ctlin [val, cc, ch]."""
    if kind == "float":
        return args[0], [float(args[1])]
    if kind == "bang":
        return args[0], []
    if kind == "note":
        ch, pitch, vel = args
        return MIDI_RECV["note"], [float(pitch), float(vel), float(ch)]
    if kind == "ctl":
        ch, cc, val = args
        return MIDI_RECV["ctl"], [float(val), float(cc), float(ch)]
    raise ValueError(f"unknown event kind {kind!r}")


def ctx_script(events, total, host_block, hashf=hv_hash):
    """pdlang_param_shim.c's stdin for a render of `total` frames by a host with blocks of `host_block` frames:
    per block [n0, n0 + n) (the last one may be shorter), a `send <hash> 0 <floats>` for each event whose sample is
    in the block (stable by sample, file order on ties: what pd_render_driver.c sends before that block), then
    `process <n>`. Returns (lines, block sizes, events past the end, which are not sent, as the pd driver)."""
    if host_block <= 0:
        raise ValueError(f"host block {host_block}: must be positive")
    evs = sorted(events, key=lambda e: e[0])
    lines, sizes, k = [], [], 0
    for n0 in range(0, total, host_block):
        n = min(host_block, total - n0)
        while k < len(evs) and evs[k][0] < n0 + n:
            name, fs = event_message(evs[k][1], evs[k][2])
            lines.append(f"send {hashf(name):08x} 0" + "".join(f" {x:.9g}" for x in fs))
            k += 1
        lines.append(f"process {n}")
        sizes.append(n)
    return lines, sizes, len(evs) - k


def ctx_to_render(v, sizes, nch, bs, blocks):
    """The ctx shim's audio stream (per `process n`: n samples of L, then n of R) -> the render format (per
    block of bs frames, channel-major, nch = 1 or 2 channels: a mono row keeps L, as sweep.fit_to_oracle)."""
    if nch not in (1, 2):
        raise ValueError(f"the ctx ABI has 2 output channels, the row has {nch}")
    if len(v) != 2 * sum(sizes):
        raise ValueError(f"ctx stream of {len(v)} samples, expected {2 * sum(sizes)}")
    chans, pos = ([], []), 0
    for n in sizes:
        chans[0].extend(v[pos:pos + n])
        chans[1].extend(v[pos + n:pos + 2 * n])
        pos += 2 * n
    out = []
    for b in range(blocks):
        for ch in range(nch):
            out.extend(chans[ch][b * bs:(b + 1) * bs])
    return out


PRINT_LINE = re.compile(r"\[@ ([-\d.]+)\] (.*)$")


def ctx_prints(text, sr):
    """The ctx shim's print-hook lines `[@ <ms>] <label>: <atoms>` -> [{"ms", "samples", "text"}]."""
    out = []
    for ln in text.splitlines():
        m = PRINT_LINE.match(ln)
        if m:
            ms = float(m.group(1))
            out.append({"ms": ms, "samples": round(ms * sr / 1000, 4), "text": m.group(2)})
    return out


def render_pdlang_ctx(binp, pd, d, sr, bs, blocks, nch, extra, events, host_block, pdlang_args=()):
    """pdlang through the ctx ABI (`render-emit-ctx` + tests/tools/pdlang_param_shim.c, as tests/tools/param_vectors.py)
    with the host events, fed per host block as pd_render_driver.c feeds them. Returns (render in the render
    format, print lines (ctx_prints), events not sent). Writes ctx_events.txt (the shim's stdin), ctx.f32
    (the raw stream) and ctx_print.txt (the shim's text run: the print / host-send hooks) under d."""
    import subprocess
    H, S = _mods()
    o, exe = d / "ctx.o", d / "ctx"
    e = S.sh([str(binp), "render-emit-ctx", str(pd), str(o)] + list(extra) + list(pdlang_args or []))
    if e.returncode:
        raise RuntimeError(f"pdlang ctx emit rc={e.returncode}: {S.first_line(e.stderr)}")
    lk = S.sh(["gcc", "-O2", "-o", str(exe), str(S.shim_path(CTX_SHIM)), str(o), "-lm"])
    if lk.returncode:
        raise RuntimeError(f"pdlang ctx link: {lk.stderr.strip()[-200:]}")
    lines, sizes, dropped = ctx_script(events, bs * blocks, host_block)
    script = ("\n".join(lines) + "\n").encode()
    (d / "ctx_events.txt").write_bytes(script)
    # `audio <sr>` renders at sr (the shim's bare `audio` is 48 kHz, kept for param_vectors.py)
    a = subprocess.run([str(exe), "audio", str(sr)], input=script, capture_output=True)
    if a.returncode:
        raise RuntimeError(f"pdlang ctx run rc={a.returncode}")
    (d / "ctx.f32").write_bytes(a.stdout)
    t = subprocess.run([str(exe), str(sr)], input=script, capture_output=True)
    if t.returncode:
        raise RuntimeError(f"pdlang ctx print run rc={t.returncode}")
    txt = t.stdout.decode(errors="replace")
    (d / "ctx_print.txt").write_text(txt)
    v = H.read_f32(d / "ctx.f32")
    return ctx_to_render(v, sizes, nch, bs, blocks), ctx_prints(txt, sr), dropped


def row(entry, geom, binp, drv, out, n_pd=2, pdlang_args=(), spectrum=False, nfft=SPEC_NFFT, pd_opts=(),
        pdl_events=None, phase=False):
    """One (entry, geometry) render. pdl_events (--pd-events only): (events, host block or None);
    pdlang is then rendered through the ctx ABI with those events (render_pdlang_ctx), host block None = the
    pd driver's default, 64 (PD_DRIVER_HOST_BLOCK), so both renders see the same host. phase (--phase):
    phase_report() of pdlang against pd per channel, at nfft points."""
    H, S = _mods()
    sr, bs, blocks = geom
    name = S.geom_name(entry["name"], geom)
    r = {"row": name, "pd": entry["pd"], "geom": f"{sr}:{bs}:{blocks}", "errors": []}
    if entry.get("error"):
        r["errors"].append(entry["error"])
        return r
    pd = Path(entry["pd"])
    if not pd.is_file():
        r["errors"].append(f"MISSING {pd}")
        return r
    d = out / re.sub(r"[^\w.=@-]", "_", name)
    d.mkdir(parents=True, exist_ok=True)
    noisy = "noise~" in pd.read_text()
    r["noise"] = noisy
    # In pd mode pdlang's noise~ is Pd's generator with Pd's creation-order
    # seeding (docs/DESIGN-compat.md "Step 5"), so it gets no --noise-seed= and the row is banded by
    # sample-wise SNR like any other (a Pd render that is not reproducible still lands in pd-unstable).
    pdm = noisy and pd_compat(pdlang_args)
    if pdm:
        r["noise_pd"] = True
    seed, extra = (1 if noisy else None), []
    try:
        if noisy and not pdm:
            seeds = S.gen_facts(pd, d / "seedc", 1)["seeds"]
            extra = ["--noise-seed=" + ",".join(str(s) for s in seeds)]
        hv = H.render_n(pd, 1, sr, bs, blocks, d / "hv", seed, None)[0]
    except Exception as ex:
        r["errors"].append("HVCC_ERR: " + (str(ex).strip().splitlines() or ["?"])[0][:300])
        return r
    nch = S.oracle_channels(len(hv), bs, blocks)
    if not nch:
        r["errors"].append(f"hvcc render of {len(hv)} samples is not whole blocks")
        return r
    r["channels"] = nch
    renders = {"hvcc": hv}
    # kept renders: hvcc.f32 always, also when the reference store supplied hvcc's samples
    # (then hv/build0/out.f32 is never written); pdlang.f32 = natM.f32 fitted to hvcc's length; pd.f32 +
    # pd_<k>.f32 are written by the driver. All float32, channel-major per block (channels()).
    write_f32(d / "hvcc.f32", hv)
    extra = extra + host_receive_args(pd, pdl_events is not None)
    try:
        if pdl_events is None:
            renders["pdlang"] = render_pdlang(binp, pd, d, sr, bs, blocks, extra, len(hv), pdlang_args)
        else:  # the same host events through the ctx ABI
            evs, hb = pdl_events
            hb = hb or PD_DRIVER_HOST_BLOCK
            r["pdlang_abi"], r["pdlang_host_block"] = "ctx", hb
            renders["pdlang"], prints, dropped = render_pdlang_ctx(binp, pd, d, sr, bs, blocks, nch, extra, evs,
                                                                   hb, pdlang_args)
            if prints:
                r["pdlang_prints"] = prints
            if dropped:
                r["pdlang_events_dropped"] = dropped
        write_f32(d / "pdlang.f32", renders["pdlang"])
    except Exception as ex:
        r["errors"].append("PDLANG_ERR: " + str(ex)[:300])
    pds = []
    try:
        for k in range(1, n_pd + 1):
            v, ticks, cerr, cons = render_pd(drv, pd, d, sr, bs, blocks, nch, k, pd_opts)
            pds.append(v)
            if k == 1:
                renders["pd"] = v
                r["pd_ticks"], r["pd_create_errors"] = ticks, cerr
                if cons:
                    r["pd_console"] = cons
    except Exception as ex:
        r["errors"].append("PD_ERR: " + str(ex)[:300])
    split = {k: channels(v, nch, bs, blocks) for k, v in renders.items() if len(v) == nch * bs * blocks}
    for k, v in renders.items():
        if k not in split:
            r["errors"].append(f"{k}: {len(v)} samples, expected {nch * bs * blocks}")
    r["rms"] = {k: [round(rms(c), 6) for c in chs] for k, chs in split.items()}
    r["snr"] = {}
    for a, b in (("pd", "pdlang"), ("pd", "hvcc"), ("hvcc", "pdlang")):
        if a in split and b in split:
            r["snr"][f"{a},{b}"] = [S.snr_x(split[a][ch], split[b][ch])[0] for ch in range(nch)]
    r["segser"] = segser_record(r["snr"], split, sr)  # report-only, never an error
    w = worst(r["snr"].get("pd,pdlang"))
    if w is not None and w < BAR_DB and "pd" in split and "pdlang" in split:
        try:  # informational: a failure here never turns the row into an error row
            r["lag"] = worst_lag([lag_report(split["pd"][ch], split["pdlang"][ch]) for ch in range(nch)])
        except Exception as ex:
            r["lag_error"] = f"{type(ex).__name__}: {ex}"[:200]
    r["n_pd"] = len(pds)
    if len(pds) >= 2:
        p1 = channels(pds[0], nch, bs, blocks)
        r["pd_intra"] = min(S.snr_x(p1[ch], channels(pk, nch, bs, blocks)[ch])[0]
                            for pk in pds[1:] for ch in range(nch))
    if spectrum:  # --spectrum only: extra keys, never an error row
        t1 = time.time()
        try:
            r["noise_closure"] = "noise~" in patch_closure_text(pd)
            r["spectrum"] = spectrum_report(split, sr, nfft)
        except Exception as ex:
            r["spectrum_error"] = f"{type(ex).__name__}: {ex}"[:200]
        r["spectrum_s"] = round(time.time() - t1, 3)
    if phase and "pd" in split and "pdlang" in split:  # --phase only: extra keys, never an error row
        t1 = time.time()
        try:
            r["phase"] = {"pd,pdlang": [phase_report(split["pd"][ch], split["pdlang"][ch], sr, nfft)
                                        for ch in range(nch)]}
        except Exception as ex:
            r["phase_error"] = f"{type(ex).__name__}: {ex}"[:200]
        r["phase_s"] = round(time.time() - t1, 3)
    return r


def _job(args):
    """One (entry, geom) row in a worker process; a crash becomes an error row."""
    entry, geom, binp, drv, out, n_pd, pdlang_args = args[:7]
    spec = args[7] if len(args) > 7 else (False, SPEC_NFFT)
    pd_opts = args[8] if len(args) > 8 else ()
    pdl_events = args[9] if len(args) > 9 else None
    phase = args[10] if len(args) > 10 else False
    t0 = time.time()
    try:
        r = row(entry, geom, binp, drv, out, n_pd, pdlang_args, *spec, pd_opts, pdl_events, phase)
    except Exception as ex:  # record and go on (task 103.1)
        _, S = _mods()
        r = {"row": S.geom_name(entry["name"], geom), "pd": entry.get("pd"),
             "geom": "%d:%d:%d" % tuple(geom),
             "errors": ["CRASH: " + f"{type(ex).__name__}: {ex}"[:300]],
             "traceback": traceback.format_exc()[-1500:]}
    r["wall_s"] = round(time.time() - t0, 2)
    return r


def fmt_list(xs):
    return "/".join(fmt(x) for x in xs)


def line(r):
    sn = r.get("snr", {})
    notes = []
    if r.get("noise"):
        notes.append("noise~")
    if r.get("pd_create_errors"):
        notes.append(f"pd-create-err={r['pd_create_errors']}")
    if r.get("pd_intra") is not None and r["pd_intra"] < BAR_DB:
        notes.append("pd-unstable")
    if r.get("pd_console"):
        notes.append("pd-console: " + " | ".join(r["pd_console"])[:120])
    if r.get("lag"):
        notes.append(lag_text(r["lag"]) + (" (non-finite)" if r["lag"].get("nonfinite") else ""))
    if r.get("lag_error"):
        notes.append("lag-report error: " + r["lag_error"])
    if r.get("pdlang_abi"):  # --pd-events only
        notes.append(f"pdlang=ctx hb={r['pdlang_host_block']}"
                     + (f" dropped={r['pdlang_events_dropped']}" if r.get("pdlang_events_dropped") else ""))
    notes += r["errors"]
    col = lambda k: fmt_list(sn[k]) if k in sn else "-"  # noqa: E731
    return (f"{r['row'][:44]:44} {r.get('channels', '-'):>2} {col('pd,pdlang'):>16} {col('pd,hvcc'):>16} "
            f"{col('hvcc,pdlang'):>18} {fmt(r.get('pd_intra')):>9}  {'; '.join(notes)}")


def enc(x):
    if isinstance(x, float) and not math.isfinite(x):
        return fmt(x)
    if isinstance(x, Exact):
        return float(x)
    if isinstance(x, float):
        return round(x, 4)
    if isinstance(x, dict):
        return {k: enc(v) for k, v in x.items()}
    if isinstance(x, list):
        return [enc(v) for v in x]
    return x


def main():
    ap = argparse.ArgumentParser(description="report-only three-way SNR: vanilla Pd (libpd) vs hvcc vs pdlang")
    ap.add_argument("--bin", default=None,
                    help="the pdlang binary (default: $CARGO_TARGET_DIR/debug/pdlang, what `ci/run.sh pdref` builds)")
    ap.add_argument("--pdlang-arg", action="append", default=[], metavar="ARG",
                    help="append ARG to pdlang's render-emit-mul argv (repeatable, in order; e.g. "
                         "--pdlang-arg=-fcompat=libpd)")
    ap.add_argument("--rows", default=str(HARNESS.parent / "corpus" / "corpus.txt"),
                    help="rows file in tests/corpus/corpus.txt's line format (default: tests/corpus/corpus.txt)")
    ap.add_argument("--n-pd", type=int, default=2, help="pd renders per row, separate processes (default 2)")
    ap.add_argument("--jobs", type=int, default=4, help="rows rendered in parallel (default 4)")
    ap.add_argument("--out", default=None, help="work dir (default $SCRATCH_DIR/pdref)")
    ap.add_argument("--json", default=None, help="also write the per-row results + summary as JSON here")
    ap.add_argument("--spectrum", action="store_true",
                    help="also print a spectral comparison per row (third-octave band differences, harmonics; "
                         "report-only)")
    ap.add_argument("--spectrum-nfft", type=int, default=SPEC_NFFT, metavar="N",
                    help=f"--spectrum's and --phase's Welch segment length, a power of two >= 64 (default {SPEC_NFFT})")
    ap.add_argument("--phase", action="store_true",
                    help="also print pdlang's phase against pd per row (tone phase, sub-sample lag, drift, each "
                         "with its binary32 floor; report-only)")
    ap.add_argument("--pd-events", default=None, metavar="FILE",
                    help="send these host events to the pd render only (pd_render_driver.c's events format)")
    ap.add_argument("--pd-host-block", type=int, default=None, metavar="N",
                    help="the pd driver calls libpd per host block of N frames, sending the block's events first "
                         "(N not a multiple of 64: a buffering host)")
    a = ap.parse_args()
    if a.n_pd < 1:
        ap.error("--n-pd must be >= 1")
    pd_opts, pdl_events = (), None
    if a.pd_events is not None or a.pd_host_block is not None:
        try:
            if a.pd_events is not None:  # pdlang gets the same events through the ctx ABI
                pdl_events = (tuple(parse_events(Path(a.pd_events).read_text())), a.pd_host_block)
            pd_opts = tuple(pd_driver_opts(a.pd_events and Path(a.pd_events).resolve(), a.pd_host_block))
        except (OSError, ValueError) as ex:
            ap.error(f"--pd-events / --pd-host-block: {ex}")
    if a.spectrum_nfft < 64 or a.spectrum_nfft & (a.spectrum_nfft - 1):
        ap.error("--spectrum-nfft must be a power of two >= 64")
    _, S = _mods()
    t0 = time.time()
    out = Path(a.out or Path(os.environ.get("SCRATCH_DIR", "/tmp")) / "pdref")
    out.mkdir(parents=True, exist_ok=True)
    if a.bin is None:
        b, why = default_bin(os.environ)
        if b is None:
            ap.error(why)
        a.bin = str(b)
    elif not Path(a.bin).is_file():
        ap.error(f"--bin {a.bin}: no such file")
    binp = str(Path(a.bin).resolve())
    drv = build_pd_driver(out)
    entries = S.parse_corpus(Path(a.rows), out / "anchors")
    # the sweep's geometry set: the default geometry plus each line's @geom (row_geoms)
    jobs = [(e, g, binp, drv, out, a.n_pd, tuple(a.pdlang_arg))
            + (((a.spectrum, a.spectrum_nfft), pd_opts, pdl_events, True) if a.phase else
               ((a.spectrum, a.spectrum_nfft), pd_opts, pdl_events) if pd_opts else
               ((True, a.spectrum_nfft),) if a.spectrum else ())
            for e in entries for g in row_geoms(e.get("geoms"), (S.SR, S.BS, S.BLOCKS))]
    names = [S.geom_name(j[0]["name"], j[1]) for j in jobs]
    dups = sorted({n for n in names if names.count(n) > 1})
    if dups:  # as sweep.py: two renders of one name would share a work dir
        ap.error(f"duplicate row names: {dups}")
    print(f"pdref: bin={binp}\n       pd driver={drv} libpd={os.environ.get('PDLANG_LIBPD', '/opt/libpd')}\n"
          f"       rows={a.rows} ({len(entries)} rows, {len(jobs)} renders = row x geometry, the sweep's set) "
          f"n_pd={a.n_pd} jobs={a.jobs}; hvcc: one build\n"
          f"       pdlang render-emit-mul extra args (--pdlang-arg): {' '.join(a.pdlang_arg) or '(none)'}\n"
          + (f"       pd driver host options (pd render only; pd,* SNRs informational): {' '.join(pd_opts)}\n"
             if pd_opts and pdl_events is None else
             f"       host events: pd driver {' '.join(pd_opts)}; pdlang through the ctx ABI (render-emit-ctx + "
             f"{CTX_SHIM}), host block {a.pd_host_block or PD_DRIVER_HOST_BLOCK}; hvcc without events "
             f"(pd,hvcc / hvcc,pdlang informational)\n" if pd_opts else "") +
          f"       renders kept under {out}/<row>/: pd.f32 pd_<k>.f32 hvcc.f32 pdlang.f32 (float32 LE)")
    print(f"{'row':44} {'ch':>2} {'snr(pd,pdlang)':>16} {'snr(pd,hvcc)':>16} {'snr(hvcc,pdlang)':>18} "
          f"{'intra-pd':>9}  notes")
    results = []
    with ProcessPoolExecutor(max_workers=max(1, a.jobs)) as ex:
        for r in ex.map(_job, jobs):  # input order, printed as each completes in order
            results.append(r)
            print(line(r), flush=True)
            if a.spectrum:
                print(spectrum_text(r), flush=True)
            if a.phase:
                print(phase_text(r), flush=True)
    s = summarize(results)
    wall = round(time.time() - t0, 1)
    print(summary_text(s))
    ss = spectrum_summary(results) if a.spectrum else None
    if ss is not None:
        print(spectrum_summary_text(ss))
    ps = phase_summary(results) if a.phase else None
    if ps is not None:
        print(phase_summary_text(ps))
    print(f"pdref wall time: {wall} s")
    sgs = segser_summary(results)  # report-only lines, after every other line but the last
    print("\n".join(segser_summary_text(sgs)))
    if a.json:
        doc = {"rows_file": a.rows, "n_pd": a.n_pd, "wall_s": wall, "bin": binp, "pdlang_args": a.pdlang_arg,
               "renders": len(jobs), "summary": enc(s), "rows": enc(results), "segser_summary": enc(sgs)}
        if pd_opts:  # --pd-events / --pd-host-block only
            doc["pd_driver_opts"] = list(pd_opts)
        if pdl_events is not None:  # --pd-events only
            doc["pdlang_events"] = {"abi": "ctx", "shim": CTX_SHIM,
                                    "host_block": a.pd_host_block or PD_DRIVER_HOST_BLOCK}
        if ss is not None:  # --spectrum only: new top-level keys
            doc.update(spectrum_summary=enc(ss), spectrum_nfft=a.spectrum_nfft)
        if ps is not None:  # --phase only: new top-level keys
            doc.update(phase_summary=enc(ps), phase_nfft=a.spectrum_nfft)
        Path(a.json).write_text(json.dumps(doc, indent=1) + "\n")
    print(f"pdref: {len(results)} renders (report-only, no verdict)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
