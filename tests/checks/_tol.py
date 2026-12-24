"""The tolerance measures of the `tol` check: how far an inexact build's render (`-fprecision=single`) is from the
row's own render, per channel. Standard library only, a pure function of the two renders.

The measures and their rules are tests/tools/inexact/tolerance.py's (its `compare` and `verdict`), copied here because
the checks import nothing outside tests/checks/; tests/tools/test_inexact.py holds the two to one value on synthetic
renders. Per channel, of the candidate `cand` against the reference `ref`:

  ser_min_db   the sample-wise SNR in dB, ser(): +inf for equal channels; a NaN equals any NaN and an infinity only
               itself, and any other non-finite position makes it -inf (the suite's non-finite rule, _dsp.finite_pairs)
  max_abs      the largest |ref - cand| (inf when a non-finite sample does not match)
  max_rel      the largest |ref - cand| / |ref| over the finite samples with |ref| >= FLOOR (1e-3, -60 dB) times the
               channel's peak |ref|, so a zero crossing does not make a huge ratio; None for a silent reference
  max_cents    the largest pitch difference, 1200 log2(f_cand / f_ref), over the windows of PITCH_WIN (4096) samples,
               hop the same, where the reference holds a clear fundamental (tone()); each render's frequency is the
               phase advance per sample of the reference's peak bin (bin_freq()), a 7-term Blackman-Harris window
               (BH7) keeping other partials out; a window whose reference frequency is more than a bin from the
               spectrum's peak estimate holds no stationary partial and is dropped; None without a tonal window
  spec_max_db  the largest third-octave band level difference in dB over the reference's loud bands (within 40 dB
               of its loudest band; Welch spectra of 4096 points, Hann, 50% overlap: band_diff()'s loud_max)
  mag_min_db   the worst window's magnitude-spectrum SER (mag_report()): per window, the BH7 magnitude spectra's
               SER with the phase dropped

ser_min_db and mag_min_db are lower bounds, the others upper bounds (LOWER_BOUNDS). A measure that cannot be taken
(None: no tonal window, a silent reference, a non-finite sample in a spectral measure) is reported `not measured`.
"""
import cmath
import math

INF = float("inf")
FLOOR = 1e-3            # max_rel's floor, a fraction of the channel's peak |ref|
PITCH_WIN = 4096        # the pitch and magnitude window (a power of two: fft)
MEASURES = ("ser_min_db", "max_abs", "max_rel", "max_cents", "spec_max_db", "mag_min_db")
LOWER_BOUNDS = ("ser_min_db", "mag_min_db")  # the measures whose limit is a minimum (the others are maxima)


# ---------------------------------------------------------------- the FFT and windows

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
    """Iterative radix-2 decimation-in-time FFT, X_k = sum_n x_n exp(-2 pi i k n / N) -> new (re, im) lists."""
    n = len(re)
    rev, ct, st = _fft_plan(n)
    xr, xi = [re[i] for i in rev], [im[i] for i in rev]
    size = 2
    while size <= n:
        half, step = size // 2, n // size
        for s in range(0, n, size):
            k = 0
            for j in range(s, s + half):
                m = j + half
                wr, wi = ct[k], st[k]
                tr = wr * xr[m] - wi * xi[m]
                ti = wr * xi[m] + wi * xr[m]
                xr[m], xi[m] = xr[j] - tr, xi[j] - ti
                xr[j] += tr
                xi[j] += ti
                k += step
        size *= 2
    return xr, xi


# The 7-term Blackman-Harris window: sidelobes below -160 dB, main lobe +/-7 bins.
BH7 = (0.27105140069342, 0.43329793923448, 0.21812299954311, 0.06592544638803, 0.01081174209837,
       0.00077658482522, 0.00001388721735)
_WINS = {}


def window(kind, n):
    """Periodic window of length n: "hann" or "bh7"."""
    key = (kind, n)
    w = _WINS.get(key)
    if w is None:
        c = (0.5, 0.5) if kind == "hann" else BH7 if kind == "bh7" else None
        if c is None:
            raise ValueError(f"unknown window {kind!r}")
        w = _WINS[key] = [sum(((-1) ** j) * a * math.cos(2 * math.pi * j * i / n) for j, a in enumerate(c))
                          for i in range(n)]
    return w


# ---------------------------------------------------------------- sample-wise measures

def ser(ref, cand):
    """The SNR of cand against ref in dB over the positions finite on both sides: +inf when they are equal (bit for
    bit where non-finite), -inf when a non-finite position does not match (a NaN equals any NaN, an infinity only
    itself) or the reference is silent and the candidate not."""
    if len(ref) != len(cand):
        raise ValueError(f"length mismatch {len(ref)} != {len(cand)}")
    sig = noise = 0.0
    for r, c in zip(ref, cand):
        if math.isfinite(r) and math.isfinite(c):
            sig += r * r
            noise += (r - c) * (r - c)
        elif not (r == c or (r != r and c != c)):
            return -INF
    if noise == 0.0:
        return INF
    if sig == 0.0:
        return -INF
    return 10.0 * math.log10(sig / noise)


def max_abs(ref, cand):
    """The largest |ref - cand|; a position where both are NaN or the same infinity is skipped, any other
    non-finite position makes it inf."""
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


# ---------------------------------------------------------------- the tone view of one spectrum

HARM_LOBE = 8          # a tone's level = the power in +/-HARM_LOBE bins around its bin (BH7 main lobe + 1)
SPUR_GUARD = 12        # the peak test looks within 3 * SPUR_GUARD bins of the fundamental, outside its lobe
CLEAR_FRAC = 0.5       # a "clear fundamental": the peak's lobe holds >= this fraction of the non-DC power


def _lobe(psd, kc, half):
    lo, hi = max(0, kc - half), min(len(psd) - 1, kc + half)
    return sum(psd[k] for k in range(lo, hi + 1))


def fundamental(psd, sr, nfft):
    """(f0 in Hz, clear) of one power spectrum, or None when it holds no power above bin HARM_LOBE: the fundamental is
    the largest bin above that guard, refined by a parabola through the log powers of its neighbours; clear when its
    lobe holds at least CLEAR_FRAC of that power and its bin is at least 30 dB above the mean bin within
    3 * SPUR_GUARD bins outside its lobe (a peak, not a coloured-noise slope)."""
    m, df = len(psd) - 1, sr / nfft
    if m < 2 * SPUR_GUARD:
        return None
    total = sum(psd[HARM_LOBE + 1:])
    if total <= 0:
        return None
    k = max(range(HARM_LOBE + 1, m), key=lambda i: psd[i])
    lo, c, hi = (math.log(max(psd[k + o], 1e-300)) for o in (-1, 0, 1))
    den = lo - 2 * c + hi
    p = 0.5 * (lo - hi) / den if den < 0 else 0.0
    f0 = (k + max(-0.5, min(0.5, p))) * df
    k0 = round(f0 / df)
    p1 = _lobe(psd, k0, HARM_LOBE)
    nb = [psd[i] for i in range(max(SPUR_GUARD + 1, k0 - 3 * SPUR_GUARD), min(m, k0 + 3 * SPUR_GUARD) + 1)
          if abs(i - k0) > HARM_LOBE]
    peaky = not nb or psd[min(m, max(0, k0))] >= 1000.0 * (sum(nb) / len(nb))
    return f0, p1 / total >= CLEAR_FRAC and peaky


# ---------------------------------------------------------------- pitch

TONE_MIN = 1e-6  # tone(): the fundamental's bin power at least this share of the window's strongest bin, DC included


def _bin(x, start, n, k, w):
    """The windowed DFT of x[start:start + n] at bin k (one bin, O(n))."""
    acc = 0j
    step = cmath.exp(-2j * math.pi * k / n)
    z = 1 + 0j
    for i in range(n):
        acc += w[i] * x[start + i] * z
        z *= step
    return acc


def tone(x, start, n, sr):
    """The reference's tone in x[start:start + n]: (peak bin, f0 estimate in Hz) when its single-window BH7 power
    spectrum has a clear fundamental (fundamental()) whose bin holds at least TONE_MIN (-60 dB) of the window's
    strongest bin, DC included, else None (a window that is mostly a DC level or a slow ramp)."""
    w = window("bh7", n)
    re, im = fft([w[i] * x[start + i] for i in range(n)], [0.0] * n)
    psd = [re[k] * re[k] + im[k] * im[k] for k in range(n // 2 + 1)]
    h = fundamental(psd, sr, n)
    if not h or not h[1]:
        return None
    k = round(h[0] * n / sr)
    if not 0 < k < len(psd) or psd[k] < TONE_MIN * max(psd):
        return None
    return k, h[0]


def bin_freq(x, start, n, k, sr):
    """(frequency in Hz, the bin's complex value) of the partial in bin k of the window at `start`, from the bin's
    phase advance between the windows at start and start + 1; None when the window runs past x."""
    if start + n + 1 > len(x):
        return None
    w = window("bh7", n)
    a, b = _bin(x, start, n, k, w), _bin(x, start + 1, n, k, w)
    if a == 0 or b == 0:
        return None
    return cmath.phase(b / a) * sr / (2 * math.pi), a


def max_cents(ref, cand, sr, win=PITCH_WIN):
    """(the largest |cents| of cand against ref over the tonal windows or None, tonal windows measured)."""
    if not (all(map(math.isfinite, ref)) and all(map(math.isfinite, cand))):
        return None, 0
    worst, n = None, 0
    for start in range(0, len(ref) - win, win):
        t = tone(ref, start, win, sr)
        if t is None:
            continue
        fr, fc = bin_freq(ref, start, win, t[0], sr), bin_freq(cand, start, win, t[0], sr)
        if fr is None or fc is None or fr[0] <= 0 or fc[0] <= 0:
            continue
        if abs(fr[0] - t[1]) > sr / win:
            continue  # a sweep or a beat within the window: the bin's frequency is not the tone's pitch
        cents = abs(1200 * math.log2(fc[0] / fr[0]))
        n += 1
        if worst is None or cents > worst:
            worst = cents
    return worst, n


# ---------------------------------------------------------------- the magnitude spectrum per window

MAG_FLOOR = 1e-6  # a window's power floor, a share of the reference's loudest window (-60 dB)


def _mag(x, start, n):
    w = window("bh7", n)
    re, im = fft([w[i] * x[start + i] for i in range(n)], [0.0] * n)
    return [math.hypot(re[k], im[k]) for k in range(n // 2 + 1)]


def mag_min_db(ref, cand, win=PITCH_WIN, floor=MAG_FLOOR):
    """The worst window's 10 log10(max(sum R^2, P) / sum (R - C)^2), R and C the BH7 magnitude spectra of the two
    renders' window, P `floor` times the reference's loudest window's sum R^2; inf when they are equal, None without
    a window or on a non-finite sample."""
    if not (all(map(math.isfinite, ref)) and all(map(math.isfinite, cand))):
        return None
    pw = []
    for start in range(0, len(ref) - win + 1, win):
        r, c = _mag(ref, start, win), _mag(cand, start, win)
        pw.append((sum(x * x for x in r), sum((x - y) ** 2 for x, y in zip(r, c))))
    if not pw:
        return None
    p = floor * max(s for s, _ in pw)
    return min(INF if e == 0 else 10 * math.log10(max(s, p) / e) if max(s, p) > 0 else -INF for s, e in pw)


# ---------------------------------------------------------------- third-octave bands

SPEC_NFFT = 4096       # Welch segment length (reduced to the largest power of two <= the render when shorter)
SPEC_MIN_BINS = 3      # a band narrower than this many bins is merged into the next band up
SPEC_FLOOR_DB = -100.0  # a band below this (dB re the louder render's total power) in BOTH renders is quiet
SPEC_LOUD_DB = 40.0    # the loud bands: within this of the reference's loudest band


def welch_psd(x, nfft=SPEC_NFFT):
    """The averaged one-sided power spectrum of x (Welch: periodic Hann window, 50% overlap) -> (psd, nfft), nfft
    dropped to the largest power of two <= len(x); ([], 0) under 16 samples, (None, 0) on a non-finite sample."""
    n = len(x)
    if not all(map(math.isfinite, x)):
        return None, 0
    if n < 16:
        return [], 0
    while nfft > n:
        nfft //= 2
    hop, m = nfft // 2, nfft // 2
    w = window("hann", nfft)
    u = sum(v * v for v in w)
    starts = list(range(0, n - nfft + 1, hop))
    acc = [0.0] * (m + 1)
    zero = [0.0] * nfft
    for i in range(0, len(starts), 2):
        a = starts[i]
        fa = [x[a + j] * w[j] for j in range(nfft)]
        fb = [x[starts[i + 1] + j] * w[j] for j in range(nfft)] if i + 1 < len(starts) else zero
        zr, zi = fft(fa, fb)  # two real segments through one complex FFT
        for k in range(m + 1):
            q = -k % nfft
            xr, xim = zr[k] + zr[q], zi[k] - zi[q]
            yr, yim = zi[k] + zi[q], zr[k] - zr[q]
            acc[k] += 0.25 * (xr * xr + xim * xim + yr * yr + yim * yim)
    scale = 1.0 / (len(starts) * nfft * u)
    return [acc[k] * scale * (1.0 if k in (0, m) else 2.0) for k in range(m + 1)], nfft


def band_edges(sr, nfft, min_bins=SPEC_MIN_BINS):
    """Third-octave bands (centres 1000 * 2^(j/3) Hz) as bin ranges [lo, hi) over bins 1..nfft/2; a band of fewer
    than min_bins bins is merged into the next one up, a short top band into the one below."""
    m, df = nfft // 2, sr / nfft
    bounds = []
    j = -40
    while True:
        hb = min(m + 1, math.ceil(1000.0 * 2 ** (j / 3 + 1 / 6) / df - 1e-9))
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
    return out


def _ratio_db(a, b):
    """10 log10(b / a): 0 when both are 0, +inf when only a is, -inf when only b is."""
    if a == 0 and b == 0:
        return 0.0
    if a == 0:
        return INF
    if b == 0:
        return -INF
    return 10 * math.log10(b / a)


def spec_max_db(ref, cand, sr, nfft=SPEC_NFFT):
    """The largest |band level difference| over the reference's loud bands; 0.0 for two silent renders or when no
    band is above the floor, None on a non-finite sample or when no band is loud."""
    (pr, nr), (pc, nc) = welch_psd(ref, nfft), welch_psd(cand, nfft)
    if pr is None or pc is None or not pr or nr != nc:
        return None
    edges = band_edges(sr, nr)
    pa, pb = [sum(pr[lo:hi]) for lo, hi in edges], [sum(pc[lo:hi]) for lo, hi in edges]
    top = max(sum(pa), sum(pb))
    if top == 0:
        return 0.0
    fl = top * 10 ** (SPEC_FLOOR_DB / 10)
    live = [(abs(_ratio_db(x, y)), i) for i, (x, y) in enumerate(zip(pa, pb)) if not (x <= fl and y <= fl)]
    if not live:
        return 0.0
    peak = max(pa)
    loud = [v for v, i in live if peak > 0 and pa[i] >= peak * 10 ** (-SPEC_LOUD_DB / 10)]
    return max(loud) if loud else None


# ---------------------------------------------------------------- one measure

def measure(name, ref, cand, sr):
    """The value of one of MEASURES on one channel (None: not measured)."""
    if name == "ser_min_db":
        return ser(ref, cand)
    if name == "max_abs":
        return max_abs(ref, cand)
    if name == "max_rel":
        return max_rel(ref, cand)
    if name == "max_cents":
        return max_cents(ref, cand, sr)[0]
    if name == "spec_max_db":
        return spec_max_db(ref, cand, sr)
    if name == "mag_min_db":
        return mag_min_db(ref, cand)
    raise ValueError(f"unknown measure {name!r} (one of {', '.join(MEASURES)})")


def holds(name, value, limit):
    """A measured value within its limit (a lower bound for LOWER_BOUNDS, an upper bound otherwise)."""
    return value >= limit if name in LOWER_BOUNDS else value <= limit
