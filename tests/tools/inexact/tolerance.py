#!/usr/bin/env python3
"""Tolerance comparison of two renders of one patch, for the inexact build flags (`-fmath=host`,
`-fprecision=single`; docs/DESIGN-inexact.md). Report and verdict; stdlib only, any host.

An inexact build cannot match its reference bit for bit, so it is judged by how far it is from it. For each
output channel of a candidate render against a reference render (the harness's render format: float32 LE,
channel-major per block of BS frames, as pdref.py keeps them) this prints

  ser       C1's sample-wise SNR in dB (sweep.snr_x: harness.snr_db under sweep's non-finite rule)
  max_abs   the largest |ref - cand| (inf when a non-finite sample does not match)
  max_rel   the largest |ref - cand| / |ref| over the samples with |ref| >= FLOOR * the channel's peak |ref|
            (--floor, default 1e-3: -60 dB under the peak, so a zero crossing does not make a huge ratio)
  cents     the largest pitch difference over the tonal windows (pitch_report(): per window of --pitch-win
            samples, default 4096, hop the same, where the reference has a clear fundamental by pdref.harmonics
            within 60 dB of the window's strongest bin, DC included (tone()); both renders' frequency at the
            reference's peak bin, from the phase advance of that bin between the window and the window one
            sample later; 1200 log2(f_cand / f_ref)), with the windows counted; a window whose reference
            frequency is more than a bin from the peak estimate holds no stationary partial and is dropped
            (counted `rejected`)
  phase     the largest phase difference of the fundamental in those windows, in degrees, and pdref's lag
            report (pdref.lag_report: the best integer lag within +/-128 samples, its SNR, the first index
            where |ref - cand| > 1e-3)
  spectrum  pdref.spectrum_report's third-octave band difference (max, RMS, and the max over the reference's
            loud bands) and, on a tonal channel, the largest harmonic and spur levels re the fundamental
  mag       the magnitude-spectrum SER of the worst window (mag_report(): per window of --pitch-win samples, the
            BH7 magnitude spectra's SER, the phase dropped): an oscillator that drifts in phase by a small
            frequency error keeps it over the render, where the sample-wise SER falls window after window

The pitch estimate is exact for a stationary sinusoid apart from leakage: a 7-term Blackman-Harris window
(pdref.BH7, sidelobes below -160 dB) keeps other partials and the negative-frequency image out, and the
frequency is the bin's phase advance per sample, not a bin centre, so its resolution is not the bin width
(sr / win = 11.7 Hz at 48 kHz) but the float32 rounding of the samples: on synthetic float32 tones in one 4096
window at 48 kHz the estimate is within 3e-6 cents of the true pitch from 110 Hz to 15 kHz (the self-test holds
440 Hz to 1e-4 cents, tests/tools/test_inexact.py). Below about 8 bins (94 Hz at 4096 / 48 kHz), inside the window's
main lobe, the negative-frequency image leaks in: 0.007 cents at 30 Hz; a longer --pitch-win moves that edge
down. The bias is the same on both renders of one tone, so their difference is finer still. A frequency that
changes within a window (a sweep, vibrato) is measured as the window's mean, the same way on both renders; the
phase is the bin's, i.e. the fundamental's phase at the window's centre.

A verdict needs --limits FILE --kernel NAME (repeatable): FILE is a TSV whose lines are
`kernel ser_min_db max_abs max_rel max_cents spec_max_db mag_min_db`, tab-separated, `-` for a measure not checked
(a line may end before mag_min_db), `#` comments (parse_limits()); a header line starting `kernel` is skipped. Several --kernel names take the loosest
limit of each measure. The verdict is PASS when every checked measure holds on every channel; a cents limit on a
channel with no tonal window is listed as unchecked, never as a pass or a failure. spec_max_db bounds the loud
bands' max (`loud`): quiet bands hold only an error floor.

Usage:
  python3 tests/tools/inexact/tolerance.py REF.f32 CAND.f32 [--geom SR:BS:NBLK] [--channels N] [--floor F]
                                       [--pitch-win N] [--no-spectrum] [--limits FILE --kernel NAME ...]
                                       [--json OUT]
Exit status: 0 (no verdict asked, or PASS), 1 (FAIL), 2 (bad input).
"""
import argparse
import cmath
import json
import math
import sys
from pathlib import Path

HARNESS = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(HARNESS))
import harness as H  # noqa: E402
import pdref  # noqa: E402
import sweep as S  # noqa: E402

INF = float("inf")
FLOOR = 1e-3            # max_rel's floor, a fraction of the channel's peak |ref|
PITCH_WIN = 4096        # the pitch window (a power of two: pdref.fft)
MEASURES = ("ser_min_db", "max_abs", "max_rel", "max_cents", "spec_max_db", "mag_min_db")
LOWER_BOUNDS = ("ser_min_db", "mag_min_db")  # the measures whose limit is a minimum (the others are maxima)


# ---------------------------------------------------------------- render input

def split_render(v, nch, bs, blocks):
    """A render in the harness format -> per-channel vectors (pdref.channels); ValueError on a length that is not
    nch * bs * blocks."""
    if len(v) != nch * bs * blocks:
        raise ValueError(f"render of {len(v)} samples, expected {nch} x {bs} x {blocks} = {nch * bs * blocks}")
    return pdref.channels(v, nch, bs, blocks)


def parse_geom(text):
    try:
        sr, bs, nb = (int(x) for x in text.split(":"))
    except ValueError:
        raise ValueError(f"geometry {text!r}: expected SR:BS:NBLK") from None
    if min(sr, bs, nb) <= 0:
        raise ValueError(f"geometry {text!r}: every field must be positive")
    return sr, bs, nb


# ---------------------------------------------------------------- sample-wise measures

def ser(ref, cand):
    """C1's SNR (sweep.snr_x)."""
    return S.snr_x(ref, cand)[0]


def max_abs(ref, cand):
    """The largest |ref - cand|; a position where both are NaN or the same infinity is skipped, any other
    non-finite position makes it inf (sweep's non-finite rule)."""
    m = 0.0
    for r, c in zip(ref, cand):
        if math.isfinite(r) and math.isfinite(c):
            d = abs(r - c)
            if d > m:
                m = d
        elif not (r == c or (r != r and c != c)):
            return INF
    return m


def max_rel(ref, cand, floor=FLOOR):
    """The largest |ref - cand| / |ref| over the finite samples with |ref| >= floor * max |ref| (None when the
    reference is silent)."""
    peak = max((abs(r) for r in ref if math.isfinite(r)), default=0.0)
    if peak == 0:
        return None
    lim, m = floor * peak, 0.0
    for r, c in zip(ref, cand):
        if math.isfinite(r) and math.isfinite(c) and abs(r) >= lim:
            q = abs(r - c) / abs(r)
            if q > m:
                m = q
    return m


# ---------------------------------------------------------------- pitch and phase

_WINS = {}


def _bh7(n):
    w = _WINS.get(n)
    if w is None:
        w = _WINS[n] = pdref.window("bh7", n)
    return w


def _bin(x, start, n, k, w):
    """The windowed DFT of x[start:start + n] at bin k (one bin, O(n))."""
    acc = 0j
    step = cmath.exp(-2j * math.pi * k / n)
    z = 1 + 0j
    for i in range(n):
        acc += w[i] * x[start + i] * z
        z *= step
    return acc


TONE_MIN = 1e-6  # tone(): the fundamental's bin power at least this share of the window's strongest bin, DC included


def tone(x, start, n, sr):
    """The reference's tone in x[start:start + n]: (peak bin, f0 estimate in Hz) when pdref.harmonics finds a clear
    fundamental in its single-window BH7 power spectrum and that bin's power is at least TONE_MIN (-60 dB) of the
    window's strongest bin, DC and the guard bins included, else None. pdref.harmonics looks above its DC guard
    only, so a window that is mostly a DC level or a slow ramp can have a "clear" fundamental hundreds of dB down:
    its phase advance is the rounding noise's, not a tone's."""
    w = _bh7(n)
    seg = [w[i] * x[start + i] for i in range(n)]
    re, im = pdref.fft(seg, [0.0] * n)
    psd = [re[k] * re[k] + im[k] * im[k] for k in range(n // 2 + 1)]
    h = pdref.harmonics(psd, sr, n)
    if not h or not h["clear"]:
        return None
    k = round(h["f0"] * n / sr)
    if not 0 < k < len(psd) or psd[k] < TONE_MIN * max(psd):
        return None
    return k, h["f0"]


def bin_freq(x, start, n, k, sr):
    """(frequency in Hz, the bin's complex value) of the partial in bin k of the window at `start`: the phase
    advance of bin k from the window at start to the one at start + 1 is the partial's angular frequency per
    sample (cmath.phase in (-pi, pi]: frequencies below Nyquist). None when the window runs past x."""
    if start + n + 1 > len(x):
        return None
    w = _bh7(n)
    a, b = _bin(x, start, n, k, w), _bin(x, start + 1, n, k, w)
    if a == 0 or b == 0:
        return None
    return cmath.phase(b / a) * sr / (2 * math.pi), a


def pitch_report(ref, cand, sr, win=PITCH_WIN):
    """Per-window pitch and phase difference of cand against ref over the windows where ref is tonal (tone()) and
    the reference's frequency at the peak bin is within one bin (sr / win) of the spectrum's peak estimate.
    Returns {"windows": tonal windows measured, "total": windows, "rejected": tonal windows dropped by the
    one-bin rule, "max_cents", "max_phase_deg" (None when no window is measured), "f0_min", "f0_max" (the
    reference's estimates), "at": the start sample of the max-cents window}."""
    out = {"windows": 0, "total": 0, "rejected": 0, "max_cents": None, "max_phase_deg": None, "f0_min": None,
           "f0_max": None, "at": None, "win": win}
    if not (all(map(math.isfinite, ref)) and all(map(math.isfinite, cand))):
        out["nonfinite"] = True
        return out
    for start in range(0, len(ref) - win, win):
        out["total"] += 1
        t = tone(ref, start, win, sr)
        if t is None:
            continue
        k = t[0]
        fr, fc = bin_freq(ref, start, win, k, sr), bin_freq(cand, start, win, k, sr)
        if fr is None or fc is None or fr[0] <= 0 or fc[0] <= 0:
            continue
        if abs(fr[0] - t[1]) > sr / win:
            # the bin's phase advance is more than a bin from the spectrum's peak: no stationary partial there (a
            # sweep or a beat within the window), so its frequency is not the tone's pitch
            out["rejected"] += 1
            continue
        cents = abs(1200 * math.log2(fc[0] / fr[0]))
        ph = abs(math.degrees(cmath.phase(fc[1] / fr[1])))
        out["windows"] += 1
        if out["max_cents"] is None or cents > out["max_cents"]:
            out["max_cents"], out["at"] = cents, start
        out["max_phase_deg"] = ph if out["max_phase_deg"] is None else max(out["max_phase_deg"], ph)
        out["f0_min"] = fr[0] if out["f0_min"] is None else min(out["f0_min"], fr[0])
        out["f0_max"] = fr[0] if out["f0_max"] is None else max(out["f0_max"], fr[0])
    return out


# ---------------------------------------------------------------- the magnitude spectrum per window

MAG_FLOOR = 1e-6  # mag_report(): a window's power floor, a share of the reference's loudest window (-60 dB)


def _mag(x, start, n):
    w = _bh7(n)
    re, im = pdref.fft([w[i] * x[start + i] for i in range(n)], [0.0] * n)
    return [math.hypot(re[k], im[k]) for k in range(n // 2 + 1)]


def mag_report(ref, cand, win=PITCH_WIN, floor=MAG_FLOOR):
    """The magnitude-spectrum SER per window: per window of `win` samples (hop the same), the BH7 magnitude
    spectra R, C of the two renders, and 10 log10(max(sum R^2, P) / sum (R - C)^2) where P is `floor` times the
    reference's loudest window's sum R^2 (so a near-silent window is judged against the render's level, not its
    own). The magnitudes drop the phase: an oscillator that drifts in phase against the reference (a small
    frequency error integrated over the render) keeps its spectrum, so this measure holds over the render where the
    sample-wise SER falls window after window; a frequency error still moves the spectrum (a partial's lobe shifts
    by the error, linearly in it), as does an amplitude error. Partials closer than the window's main lobe (8 bins
    of BH7) interfere in the magnitude by their phase difference, so a patch of beating partials holds a lower
    value. Returns {"min_db": the worst window (inf when the renders' magnitudes are equal; None without a window
    or on a non-finite sample), "at": its start sample, "windows": windows measured, "per": each window's value}."""
    out = {"min_db": None, "at": None, "windows": 0, "per": [], "win": win}
    if not (all(map(math.isfinite, ref)) and all(map(math.isfinite, cand))):
        out["nonfinite"] = True
        return out
    pw = []
    for start in range(0, len(ref) - win + 1, win):
        r, c = _mag(ref, start, win), _mag(cand, start, win)
        pw.append((start, sum(x * x for x in r), sum((x - y) ** 2 for x, y in zip(r, c))))
    if not pw:
        return out
    p = floor * max(s for _, s, _ in pw)
    for start, s, e in pw:
        v = INF if e == 0 else 10 * math.log10(max(s, p) / e) if max(s, p) > 0 else -INF
        out["per"].append(v)
        out["windows"] += 1
        if out["min_db"] is None or v < out["min_db"]:
            out["min_db"], out["at"] = v, start
    return out


# ---------------------------------------------------------------- the report

def compare(ref_chs, cand_chs, sr, floor=FLOOR, win=PITCH_WIN, spectrum=True):
    """The report of cand against ref, per channel: {"channels": [{ser, max_abs, max_rel, pitch, lag}],
    "spectrum": pdref.spectrum_report (engines pd = ref, pdlang = cand) or None}."""
    if len(ref_chs) != len(cand_chs):
        raise ValueError(f"channel mismatch {len(ref_chs)} != {len(cand_chs)}")
    chans = []
    for r, c in zip(ref_chs, cand_chs):
        if len(r) != len(c):
            raise ValueError(f"length mismatch {len(r)} != {len(c)}")
        s = ser(r, c)
        chans.append({"ser": s, "max_abs": max_abs(r, c), "max_rel": max_rel(r, c, floor),
                      "pitch": pitch_report(r, c, sr, win), "mag": mag_report(r, c, win),
                      "lag": pdref.lag_report(r, c),
                      # the phase bound the SNR implies (docs/DESIGN-compat.md's vd-float row): 10^(-SER/20) rad
                      "phase_bound_deg": math.degrees(10 ** (-s / 20)) if math.isfinite(s) else (0.0 if s > 0 else None)})
    sp = pdref.spectrum_report({"pd": ref_chs, "pdlang": cand_chs}, sr) if spectrum else None
    if sp is not None:
        for ch, d in enumerate(sp["pairs"].get("pd,pdlang") or []):
            if ch < len(chans) and d is not None:
                # band_diff gives no loud_max for two silent renders or when every band is quiet: nothing differs
                chans[ch]["spec"] = {"max": d["max"], "rms": d["rms"], "loud": d.get("loud_max", 0.0)}
        for ch, h in enumerate(sp.get("harm") or []):
            if ch < len(chans) and h:
                chans[ch]["harm"] = {e: {"f0": h[e]["f0"], "h_max": h[e]["h_max"], "spur_db": h[e]["spur_db"]}
                                     for e in ("pd", "pdlang") if h.get(e)}
    return {"channels": chans, "spectrum": sp}


# ---------------------------------------------------------------- limits and verdict

def parse_limits(text):
    """A limits TSV -> {kernel: {measure: float or None}} (MEASURES order). A line may stop before the last
    measure, mag_min_db (the format before it existed): that measure is then not checked. ValueError("line N:
    ...") on a line with the wrong field count, a value that is neither `-` nor a number, or a kernel named twice."""
    out = {}
    for n, raw in enumerate(text.splitlines(), 1):
        line = raw.split("#", 1)[0].strip()
        if not line:
            continue
        f = line.split("\t")
        if f[0] == "kernel":
            continue
        if len(f) not in (len(MEASURES), 1 + len(MEASURES)):
            raise ValueError(f"line {n}: {len(f)} fields, expected {1 + len(MEASURES)} (kernel + {', '.join(MEASURES)})"
                             f" or {len(MEASURES)} (without {MEASURES[-1]})")
        name = f[0].strip()
        if name in out:
            raise ValueError(f"line {n}: kernel {name!r} named twice")
        lim = {m: None for m in MEASURES}
        for m, v in zip(MEASURES, f[1:]):
            v = v.strip()
            if v == "-":
                lim[m] = None
                continue
            try:
                lim[m] = float(v)
            except ValueError:
                raise ValueError(f"line {n}: {m} {v!r} is neither '-' nor a number") from None
        out[name] = lim
    return out


def combine(limits, kernels):
    """The loosest limit of each measure over the named kernels (a LOWER_BOUNDS measure: the lowest; the others:
    the highest; None where no named kernel checks it). KeyError naming an unknown kernel."""
    out = {}
    for k in kernels:
        if k not in limits:
            raise KeyError(f"kernel {k!r} is not in the limits file (known: {', '.join(sorted(limits))})")
    for m in MEASURES:
        vs = [limits[k][m] for k in kernels if limits[k][m] is not None]
        out[m] = None if not vs else min(vs) if m in LOWER_BOUNDS else max(vs)
    return out


def verdict(report, lim):
    """(verdict "PASS" / "FAIL", failures, unchecked) of a compare() report against combined limits; each failure
    and unchecked entry names its channel and measure."""
    fails, unchecked = [], []
    for ch, c in enumerate(report["channels"]):
        def check(measure, value, ok):
            if lim[measure] is None:
                return
            if value is None:
                unchecked.append(f"ch{ch} {measure}: not measured")
            elif not ok(value, lim[measure]):
                fails.append(f"ch{ch} {measure}: {pdref.fmt(value) if abs(value) >= 0.01 else f'{value:.3g}'} "
                             f"vs limit {lim[measure]:g}")
        check("ser_min_db", c["ser"], lambda v, l: v >= l)
        check("max_abs", c["max_abs"], lambda v, l: v <= l)
        check("max_rel", c["max_rel"], lambda v, l: v <= l)
        check("max_cents", c["pitch"]["max_cents"], lambda v, l: v <= l)
        check("spec_max_db", (c.get("spec") or {}).get("loud"), lambda v, l: v <= l)
        check("mag_min_db", (c.get("mag") or {}).get("min_db"), lambda v, l: v >= l)
    return ("FAIL" if fails else "PASS"), fails, unchecked


# ---------------------------------------------------------------- text

def _g(x):
    if x is None:
        return "-"
    if isinstance(x, float) and not math.isfinite(x):
        return pdref.fmt(x)
    return f"{x:.4g}"


def report_lines(report):
    out = []
    for ch, c in enumerate(report["channels"]):
        p, lg = c["pitch"], c["lag"]
        out.append(f"ch{ch} ser={pdref.fmt(c['ser'])} dB max_abs={_g(c['max_abs'])} max_rel={_g(c['max_rel'])} "
                   f"cents={_g(p['max_cents'])} ({p['windows']}/{p['total']} tonal windows of {p['win']}"
                   + (f", {p['rejected']} rejected" if p.get("rejected") else "")
                   + (f", f0 {p['f0_min']:.2f}-{p['f0_max']:.2f} Hz" if p["f0_min"] is not None else "") + ") "
                   f"phase={_g(p['max_phase_deg'])} deg (SER bound {_g(c['phase_bound_deg'])} deg) "
                   f"lag={lg['lag']:+d} ({pdref.fmt(lg['lag_snr'])} dB) first|d|>{pdref.DIFF_THR:g}@"
                   f"{'none' if lg['first_diff'] is None else lg['first_diff']}")
        mg = c.get("mag") or {}
        if mg.get("per"):
            out.append(f"    magnitude-spectrum SER: worst {pdref.fmt(mg['min_db'])} dB @{mg['at']} (per window of "
                       f"{mg['win']}: {' '.join(pdref.fmt(v) for v in mg['per'])})")
        if c.get("spec"):
            s = c["spec"]
            hm = c.get("harm") or {}
            out.append(f"    spectrum: band diff max/rms={pdref.fmt(s['max'])}/{pdref.fmt(s['rms'])} "
                       f"loud={pdref.fmt(s['loud'])} dB"
                       + (" H2-10 max ref/cand=" + "/".join(pdref.fmt(hm[e]["h_max"]) for e in ("pd", "pdlang") if e in hm)
                          + " spur=" + "/".join(pdref.fmt(hm[e]["spur_db"]) for e in ("pd", "pdlang") if e in hm)
                          + " dBc" if hm else ""))
    return out


def _enc(x):
    if isinstance(x, float) and not math.isfinite(x):
        return pdref.fmt(x)
    if isinstance(x, dict):
        return {k: _enc(v) for k, v in x.items()}
    if isinstance(x, (list, tuple)):
        return [_enc(v) for v in x]
    return x


def main(argv=None):
    ap = argparse.ArgumentParser(description="tolerance comparison of two renders (inexact build flags)")
    ap.add_argument("ref", help="the reference render (float32 LE, channel-major per block)")
    ap.add_argument("cand", help="the candidate render, same format and geometry")
    ap.add_argument("--geom", default=f"{S.SR}:{S.BS}:{S.BLOCKS}", help="SR:BS:NBLK (default the sweep's)")
    ap.add_argument("--channels", type=int, default=None, help="channel count (default: from the length)")
    ap.add_argument("--floor", type=float, default=FLOOR, help=f"max_rel's floor re the peak (default {FLOOR:g})")
    ap.add_argument("--pitch-win", type=int, default=PITCH_WIN, help=f"pitch window, a power of two (default {PITCH_WIN})")
    ap.add_argument("--no-spectrum", action="store_true", help="skip the spectrum (pure Python, ~1 s per 48000 samples)")
    ap.add_argument("--limits", default=None, help="limits TSV (needs --kernel)")
    ap.add_argument("--kernel", action="append", default=[], help="a kernel / row of the limits file (repeatable)")
    ap.add_argument("--json", default=None, help="also write the report here")
    a = ap.parse_args(argv)
    try:
        sr, bs, nb = parse_geom(a.geom)
        if a.pitch_win < 64 or a.pitch_win & (a.pitch_win - 1):
            raise ValueError("--pitch-win must be a power of two >= 64")
        if bool(a.limits) != bool(a.kernel):
            raise ValueError("--limits and --kernel go together")
        rv, cv = H.read_f32(Path(a.ref)), H.read_f32(Path(a.cand))
        nch = a.channels or S.oracle_channels(len(rv), bs, nb)
        if not nch:
            raise ValueError(f"{a.ref}: {len(rv)} samples are not whole blocks of {bs} x {nb}")
        rc, cc = split_render(rv, nch, bs, nb), split_render(cv, nch, bs, nb)
        lim = combine(parse_limits(Path(a.limits).read_text()), a.kernel) if a.limits else None
    except (OSError, ValueError, KeyError) as ex:
        print(f"tolerance.py: {ex}", file=sys.stderr)
        return 2
    rep = compare(rc, cc, sr, a.floor, a.pitch_win, not a.no_spectrum)
    print(f"tolerance: ref={a.ref} cand={a.cand} geom={sr}:{bs}:{nb} channels={nch}")
    print("\n".join(report_lines(rep)))
    rc_ = 0
    doc = {"ref": a.ref, "cand": a.cand, "geom": [sr, bs, nb], "channels": rep["channels"]}
    if lim is not None:
        v, fails, unchecked = verdict(rep, lim)
        print(f"verdict: {v} (kernel {'+'.join(a.kernel)}: "
              + " ".join(f"{m}={'-' if lim[m] is None else format(lim[m], 'g')}" for m in MEASURES) + ")")
        for f in fails:
            print(f"  FAIL {f}")
        for u in unchecked:
            print(f"  unchecked {u}")
        doc.update(verdict=v, failures=fails, unchecked=unchecked, limits=lim, kernels=a.kernel)
        rc_ = 1 if v == "FAIL" else 0
    if a.json:
        Path(a.json).write_text(json.dumps(_enc(doc), indent=1) + "\n")
    return rc_


if __name__ == "__main__":
    sys.exit(main())
