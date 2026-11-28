"""Shared code of the check scripts: reading outputs, writing a result, and the signal maths.

Standard library only. A check is a pure function of its files and arguments: no clock, no randomness.

Command line of every check:  <check> <row> <output.out> [<golden.out>] [args ...]
It writes results/<row>.<check> (or, with RESULTS=-, stdout) with one line, "PASS|FAIL <measured> <op> <threshold>[ <detail>]",
and exits 0 whether the check passed or failed. Exit 2 is a usage error (a suite error).
"""
import cmath
import math
import os
import struct
import sys


def usage(msg):
    sys.stderr.write(f"{os.path.basename(sys.argv[0])}: {msg}\n")
    sys.exit(2)


def args(min_files, nparams):
    """-> (check name, row, [files], [params]). Files are the arguments ending in .out, the row's own output
    (<row>.out) first: make's $^ lists the golden first, since a target's prerequisites from the rule with the
    recipe (the row's rule in cases/) come before those of its other rules (rules.mk's <row>: <row>.out)."""
    name = os.path.basename(sys.argv[0]).removesuffix(".py")
    a = sys.argv[1:]
    if not a:
        usage("missing row name")
    row, rest = a[0], a[1:]
    files = [x for x in rest if x.endswith(".out")]
    files.sort(key=lambda f: os.path.basename(f) != f"{row}.out")
    params = [x for x in rest if not x.endswith(".out")]
    if len(files) < min_files:
        usage(f"needs {min_files} .out file(s), got {len(files)}")
    if len(params) != nparams:
        usage(f"needs {nparams} parameter(s), got {len(params)}: {params}")
    return name, row, files, params


def num(s):
    """For a check whose argument is a number: anything else is a usage error (exit 2). Each check parses its
    own arguments; a check may take text (refused does) or any other form it documents."""
    try:
        return float(s)
    except ValueError:
        usage(f"not a number: {s!r}")


def result(name, row, passed, text):
    """Write results/<row>.<check>; with RESULTS=- (make try) print the line instead."""
    line = ("PASS " if passed else "FAIL ") + text
    where = os.environ.get("RESULTS", "results")
    if where == "-":
        print(f"{row} {name}: {line}")
    else:
        os.makedirs(where, exist_ok=True)
        with open(os.path.join(where, f"{row}.{name}"), "w") as f:
            f.write(line + "\n")
    sys.exit(0)


def audio(path):
    """Stereo interleaved float32 -> [left, right]."""
    with open(path, "rb") as f:
        b = f.read()
    v = struct.unpack(f"<{len(b) // 4}f", b)
    return [list(v[0::2]), list(v[1::2])]


def trace(path):
    """-> [(ms, text)]."""
    path = path[:-len(".out")] + ".trace"
    lines = []
    with open(path) as f:
        for line in f:
            ms, _, text = line.rstrip("\n").partition("\t")
            lines.append((float(ms), text))
    return lines


def energy(x):
    return sum(s * s for s in x)


def db(x):
    return math.inf if x == math.inf else (-math.inf if x <= 0 else 10 * math.log10(x))


def fmt(x, digits=2):
    return "inf" if x == math.inf else ("-inf" if x == -math.inf else f"{x:.{digits}f}")


def fft(x):
    """Radix-2 FFT of a real list (length a power of two)."""
    n = len(x)
    a = [complex(s) for s in x]
    j = 0
    for i in range(1, n):
        bit = n >> 1
        while j & bit:
            j ^= bit
            bit >>= 1
        j |= bit
        if i < j:
            a[i], a[j] = a[j], a[i]
    size = 2
    while size <= n:
        w = cmath.exp(-2j * math.pi / size)
        for start in range(0, n, size):
            wk = 1
            for k in range(size // 2):
                t = wk * a[start + k + size // 2]
                a[start + k + size // 2] = a[start + k] - t
                a[start + k] += t
                wk *= w
        size *= 2
    return a


def spectrum_db(x):
    """Hann-windowed power spectrum in dB over the largest power-of-two prefix of x."""
    n = 1 << (len(x).bit_length() - 1)
    w = [0.5 - 0.5 * math.cos(2 * math.pi * i / (n - 1)) for i in range(n)]
    f = fft([x[i] * w[i] for i in range(n)])
    return [db(abs(c) ** 2) for c in f[: n // 2 + 1]]
