#!/usr/bin/env python3
"""golden_calc.py (cycle 60, w1-queueops): the CALCULATOR used to hand-write the probe goldens, from the quoted hvcc C
(hvcc_quotes.txt B1 / U1 / H1): every value is computed with the host glibc's own f32 libm functions (the functions
hvcc's HV_SIMD_NONE C calls, H1) through ctypes, the binops in C int / f32 semantics, then printed with C's `%g`
(HvMessage.c msg_toString) for traces and `%.9g` (f32 round-trip) for audio spot values. Run on the host:
  python3 crates/pdlang-codegen/testdata/queueops-cycle60/golden_calc.py
It prints nothing the harness reads; the goldens are the committed *.golden.txt / *.audio.txt files.
"""
import ctypes
import struct

m = ctypes.CDLL("libm.so.6")
for fn in ("sinf", "cosf", "logf", "expf", "sqrtf", "atanf", "fabsf", "floorf"):
    getattr(m, fn).restype = ctypes.c_float
    getattr(m, fn).argtypes = [ctypes.c_float]
m.atan2f.restype = ctypes.c_float
m.atan2f.argtypes = [ctypes.c_float, ctypes.c_float]


def f32(x):
    return struct.unpack("<f", struct.pack("<f", x))[0]


def g(x):
    return "%g" % x


def cint(f):  # C (int) f, in range here
    return int(f)


def cmod_bi(f, k):  # HV_BINOP_MOD_BIPOLAR, B1 34-37: C `%` truncates (sign of the dividend)
    ik = cint(k)
    if ik == 0:
        return 0.0
    a = cint(f)
    r = abs(a) % abs(ik)
    return float(-r if a < 0 else r)


def cmod_uni(f, k):  # HV_BINOP_MOD_UNIPOLAR, B1 38-41
    f = 0.0 if k == 0.0 else cmod_bi(f, k)
    return f32(f + abs(k)) if f < 0.0 else f


def cdiv(f, k):  # HV_BINOP_INT_DIV, B1 30-33: C `/` truncates toward zero
    ik = cint(k)
    if ik == 0:
        return 0.0
    a = cint(f)
    q = abs(a) // abs(ik)
    return float(q if (a < 0) == (ik < 0) else -q)


def main():
    print("== p60b: x = c - 3, c = 0..5")
    for c in range(6):
        x = f32(c - 3.0)
        print(f"x={g(x)}: mod2={g(cmod_uni(x, 2.0))} %2={g(cmod_bi(x, 2.0))} %0={g(cmod_bi(x, 0.0))} "
              f"mod0={g(cmod_uni(x, 0.0))} div2={g(cdiv(x, 2.0))}")
    print("== p60c: x = c - 2.5, c = 0..5; and 0 * x into log")
    for c in range(6):
        x = f32(c - 2.5)
        sq = m.sqrtf(x) if x > 0 else 0.0
        lg = m.logf(x) if x > 0 else 0.0
        e = m.expf(min(x, f32(87.3365)))
        print(f"x={g(x)}: abs={g(m.fabsf(x))} wrap={g(f32(x - m.floorf(x)))} sqrt={g(sq)} log={g(lg)} "
              f"exp={g(e)} sin={g(m.sinf(x))} log0={g(0.0)}")
    print("== p60d: x = c - 2, c = 0..5")
    for c in range(6):
        x = cint(c - 2.0)
        at = 0.0 if (x == 0 and 1.0 == 0.0) else m.atan2f(float(x), 1.0)
        land = 0.0 if (x == 0 or 1.0 == 0.0) else 1.0
        lor = 0.0 if (x == 0 and 0.0 == 0.0) else 1.0
        print(f"x={x}: <<2={g(float(x << 2))} >>1={g(float(x >> 1))} &3={g(float(x & 3))} |1={g(float(x | 1))} "
              f"&&1={g(land)} ||0={g(lor)} atan2={g(at)}")
    print("== p60e: s = sinf(f32(f32(m / 4) * 6.283)), m = c mod 4, c = 0..5")
    for c in range(6):
        mm = float(c % 4)
        a = f32(f32(mm / 4.0) * f32(6.283))
        print(f"m={g(mm)}: arg={a!r} sin=%.9g" % m.sinf(a))
    print("== q46_r05: sqrt(c), c = 0..4")
    for c in range(5):
        print(f"c={c}: {g(m.sqrtf(float(c)) if c > 0 else 0.0)}")


if __name__ == "__main__":
    main()
