#!/usr/bin/env python3
"""Self-test of tests/tools/pdref.py's pure summary functions. No renders, stdlib only."""
import json
import math
import sys
import unittest
from array import array
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import pdref as P  # noqa: E402

INF = float("inf")


def R(name, pdl=None, pdh=None, hvl=None, **kw):
    snr = {}
    for k, v in (("pd,pdlang", pdl), ("pd,hvcc", pdh), ("hvcc,pdlang", hvl)):
        if v is not None:
            snr[k] = v
    r = {"row": name, "errors": [], "snr": snr}
    r.update(kw)
    return r


class Bands(unittest.TestCase):
    def test_band_edges(self):
        self.assertEqual(P.band(INF), "inf")
        self.assertEqual(P.band(90.0), ">=90")
        self.assertEqual(P.band(500.0), ">=90")
        self.assertEqual(P.band(89.99), "60-90")
        self.assertEqual(P.band(60.0), "60-90")
        self.assertEqual(P.band(59.99), "<60")
        self.assertEqual(P.band(-3.0), "<60")
        self.assertEqual(P.band(-INF), "<60")

    def test_worst_channel_bands(self):
        # one good channel, one bad: banded on the worst
        self.assertEqual(P.category(R("a", [111.14, 66.56], [1, 1], [INF, INF], pd_intra=INF)), "60-90")
        self.assertEqual(P.category(R("b", [INF, INF], [INF, INF], [INF, INF], pd_intra=INF)), "inf")

    def test_unbanded_precedence(self):
        self.assertEqual(P.category(R("e", errors=["PD_ERR: x"])), "error")
        self.assertEqual(P.category(R("e2", None, [1.0], [INF])), "error")  # no pd,pdlang
        self.assertEqual(P.category(R("c", [INF], [INF], [INF], pd_create_errors=2, noise=True)), "pd-create-err")
        self.assertEqual(P.category(R("n", [-3.0], [-3.0], [INF], noise=True, pd_intra=10.0)), "noise~")
        self.assertEqual(P.category(R("u", [100.0], [100.0], [INF], pd_intra=89.0)), "pd-unstable")
        self.assertEqual(P.category(R("s", [100.0], [100.0], [INF], pd_intra=90.0)), ">=90")

    def test_pd_mode_noise_rows_are_banded(self):
        # a pd-mode noise~ row (noise_pd) is banded like any other row, or pd-unstable
        self.assertEqual(P.category(R("n", [INF], [-3.0], [INF], noise=True, noise_pd=True, pd_intra=INF)), "inf")
        self.assertEqual(P.category(R("n", [INF], [-3.0], [INF], noise=True, noise_pd=True, pd_intra=10.0)),
                         "pd-unstable")
        s = P.summarize([R("n", [INF], [-3.0], [INF], noise=True, noise_pd=True, pd_intra=INF)])
        self.assertEqual((s["counts"]["inf"], s["counts"]["noise~"], s["noise_pd_rows"]), (1, 0, 1))
        self.assertIn("compared sample-wise", P.summary_text(s))
        self.assertNotIn("compared sample-wise", P.summary_text(P.summarize([R("x", [INF], [INF], [INF])])))

    def test_pd_compat(self):
        self.assertTrue(P.pd_compat([]))  # no -fcompat= is the default, pdlang
        self.assertTrue(P.pd_compat(["-O2"]))
        self.assertTrue(P.pd_compat(["-fcompat=libpd"]))
        self.assertFalse(P.pd_compat(["-fcompat=libpd", "-fcompat=hvcc"]))  # the last one wins, as a CLI flag
        self.assertTrue(P.pd_compat(("-fcompat=hvcc", "-fcompat=libpd")))
        self.assertFalse(P.pd_compat(["-fcompat=hvcc"]))
        self.assertTrue(P.pd_compat(["-fcompat=pdlang"]))  # libpd plus listed deviations
        self.assertFalse(P.pd_compat(["-fcompat=pdlang", "-fcompat=hvcc"]))
        self.assertEqual(P.category(R("one", [100.0], [100.0], [INF])), ">=90")  # n_pd=1: no intra

    def test_category_of_decoded_json_rows(self):
        # pdref_baseline.py bands --json rows with this same function (enc() writes inf as 'inf')
        dec = lambda r: json.loads(json.dumps(P.enc(r)))  # noqa: E731
        for r in (R("a", [INF, INF], pd_intra=INF), R("b", [95.5, INF]), R("c", [89.99, INF]), R("d", [-INF]),
                  R("e", [100.0], pd_intra=50.0), R("f", [INF], noise=True), R("g", [INF], pd_create_errors=1)):
            self.assertEqual(P.category(dec(r)), P.category(r), r["row"])
        self.assertEqual(P.category(R("n", ["nan", 100.0])), "error")  # nan, either channel order
        self.assertEqual(P.category(R("n", [100.0, float("nan")])), "error")
        self.assertEqual(P.category(R("n", ["-", 100.0])), "error")
        self.assertEqual(P.category(R("x", ["junk"])), "error")
        self.assertEqual(P.category(R("i", ["inf"], pd_intra="inf")), "inf")

    def test_errors_with_snr_are_errors(self):
        r = R("x", [INF], [INF], [INF], pd_intra=INF)
        r["errors"].append("PDLANG_ERR: boom")
        self.assertEqual(P.category(r), "error")


class Closer(unittest.TestCase):
    def test_agreeing_rows_are_skipped(self):
        self.assertIsNone(P.closer(R("a", [66.5], [66.5], [INF])))
        self.assertIsNone(P.closer(R("b", [66.5], [66.5], [90.0])))
        self.assertIsNone(P.closer(R("c", [66.5], None, [10.0])))

    def test_which_is_closer(self):
        self.assertEqual(P.closer(R("j98d", [66.53, 66.53], [6.99, 6.99], [6.02, 6.02])), "pdlang")
        self.assertEqual(P.closer(R("h", [20.0, 80.0], [50.0, 50.0], [30.0, 30.0])), "hvcc")
        self.assertEqual(P.closer(R("t", [50.0], [50.0], [30.0])), "tie")


class Summary(unittest.TestCase):
    def test_summary_counts(self):
        rs = [R("inf", [INF], [INF], [INF], pd_intra=INF),
              R("hi", [120.0], [120.0], [INF], pd_intra=INF),
              R("mid", [66.5, 70.0], [66.5, 70.0], [INF, INF], pd_intra=INF),
              R("lo", [17.24], [17.24], [INF], pd_intra=INF),
              R("noise", [-3.0], [-3.0], [INF], noise=True, pd_intra=INF),
              R("unst", [100.0], [100.0], [INF], pd_intra=40.0),
              R("cre", [100.0], [100.0], [INF], pd_create_errors=1, pd_intra=INF),
              R("err", errors=["HVCC_ERR: x"]),
              R("j98d", [66.53], [6.99], [6.02], pd_intra=INF)]
        s = P.summarize(rs)
        self.assertEqual(s["total"], 9)
        self.assertEqual(s["counts"], {"inf": 1, ">=90": 1, "60-90": 2, "<60": 1,
                                       "error": 1, "pd-create-err": 1, "noise~": 1, "pd-unstable": 1})
        self.assertEqual(sum(s["counts"].values()), s["total"])
        self.assertEqual([d["row"] for d in s["hvcc_pdlang_differ"]], ["j98d"])
        self.assertEqual(s["closer_counts"], {"pdlang": 1, "hvcc": 0, "tie": 0})
        self.assertEqual(s["pd_intra_rows"], 8)
        self.assertEqual(s["pd_intra_identical"], 7)
        self.assertEqual(s["pd_intra_min"], 40.0)
        txt = P.summary_text(s)
        self.assertIn("inf: 1", txt)
        self.assertIn("pd-unstable (< 90 dB): 1", txt)
        self.assertIn("j98d", txt)

    def test_console_rows_are_listed_and_still_banded(self):
        rs = [R("vd", [20.0], [20.0], [INF], pd_intra=INF, pd_console=["error: delread4~: name: no such delwrite~"])]
        s = P.summarize(rs)
        self.assertEqual(s["counts"]["<60"], 1)
        self.assertEqual(s["pd_console"], [{"row": "vd", "category": "<60",
                                            "pd_console": ["error: delread4~: name: no such delwrite~"]}])
        self.assertIn("no such delwrite~", P.summary_text(s))

    def test_console_errors_parser(self):
        txt = ("pd_print: pd 0.56.5\npd_print: error: tabread: no method for 'bang'\n"
               "pd_print: error: tabread: no method for 'bang'\npd_print: warning: m: multiply defined\n"
               "pd_print: error: ... couldn't create\n")
        self.assertEqual(P.console_errors(txt), ["error: tabread: no method for 'bang'",
                                                 "warning: m: multiply defined"])

    def test_empty(self):
        s = P.summarize([])
        self.assertEqual(s["total"], 0)
        self.assertIsNone(s["pd_intra_min"])
        P.summary_text(s)

    def test_summary_lag_rows(self):
        lg = {"snr0": 20.0, "lag": 3, "lag_snr": 120.0, "first_diff": 5, "ch": 0}
        rs = [R("a", [20.0], [20.0], [INF], pd_intra=INF, lag=lg),
              R("n", [5.0], [5.0], [INF], pd_intra=INF, noise=True, lag=dict(lg, snr0=5.0)),  # not banded
              R("b", [10.0], [10.0], [INF], pd_intra=INF, lag=dict(lg, snr0=10.0, lag=0, lag_snr=10.0))]
        s = P.summarize(rs)["lag"]
        self.assertEqual((s["rows"], s["nonzero_lag"], s["nonzero_lag_ge90"]), (2, 1, 1))
        self.assertEqual([d["row"] for d in s["list"]], ["b", "a"])  # worst lag-0 SNR first
        self.assertIn("lag[ch0]=+3", P.summary_text(P.summarize(rs)))

    def test_json_encoding(self):
        self.assertEqual(P.enc({"a": [INF, -INF, 1.234567]}), {"a": ["inf", "-inf", 1.2346]})


class PdrefRowOptions(unittest.TestCase):
    """Geometry set, --pdlang-arg argv, --bin default, lag / first-difference report."""

    D = (48000, 480, 100)

    def test_row_geoms_sweep_set(self):
        self.assertEqual(P.row_geoms([], self.D), [self.D])
        self.assertEqual(P.row_geoms(None, self.D), [self.D])
        # the default comes first and is added to a row that only names other geometries
        self.assertEqual(P.row_geoms([(44100, 37, 300), (96000, 64, 500)], self.D),
                         [self.D, (44100, 37, 300), (96000, 64, 500)])
        # de-duplicated: a line that names the default too renders it once
        self.assertEqual(P.row_geoms([[48000, 480, 100], (48000, 1, 3000)], self.D), [self.D, (48000, 1, 3000)])

    def test_pdlang_argv(self):
        base = ["/b/pdlang", "render-emit-mul", "p.pd", "o.o", "o.ll"]
        self.assertEqual(P.pdlang_argv("/b/pdlang", "p.pd", "o.o", "o.ll", [], []), base)
        self.assertEqual(P.pdlang_argv("/b/pdlang", Path("p.pd"), Path("o.o"), Path("o.ll"),
                                       ["--noise-seed=1,2"], ("-fcompat=libpd", "-O2")),
                         base + ["--noise-seed=1,2", "-fcompat=libpd", "-O2"])  # after the seed, in order

    def test_host_receive_args(self):
        probe = P.HARNESS.parent / "corpus" / "t" / "p.pd"
        self.assertEqual(P.host_receive_args(probe, False), ["--host-receive-all"])  # a probe: every receive
        self.assertEqual(P.host_receive_args("/x/real.pd", True), ["--host-receive-all"])  # host events
        self.assertEqual(P.host_receive_args("/x/real.pd", False), [])  # a real patch: the public rule
        self.assertEqual(P.host_receive_args(P.HARNESS.parent / "cases" / "p.pd", False), [])

    def test_default_bin(self):
        import os
        import tempfile
        p, why = P.default_bin({})
        self.assertIsNone(p)
        self.assertIn("CARGO_TARGET_DIR", why)
        with tempfile.TemporaryDirectory() as t:
            p, why = P.default_bin({"CARGO_TARGET_DIR": t})
            self.assertIsNone(p)
            self.assertIn("debug/pdlang", why)
            (Path(t) / "debug").mkdir()
            exe = Path(t) / "debug" / "pdlang"
            exe.write_text("#!/bin/sh\n")
            self.assertIsNone(P.default_bin({"CARGO_TARGET_DIR": t})[0])  # not executable
            os.chmod(exe, 0o755)
            self.assertEqual(P.default_bin({"CARGO_TARGET_DIR": t}), (exe, None))

    @staticmethod
    def sig(n, f=0.013):
        import math
        return [math.sin(2 * math.pi * f * i) * (0.5 + 0.4 * math.sin(0.0007 * i)) for i in range(n)]

    def test_lag_identical(self):
        x = self.sig(2000)
        r = P.lag_report(x, list(x))
        self.assertEqual(r, {"snr0": INF, "lag": 0, "lag_snr": INF, "first_diff": None})

    def test_lag_pdlang_late_and_early(self):
        x = self.sig(4000)
        late = [0.0] * 7 + x[:-7]         # pdlang late by 7 samples
        r = P.lag_report(x, late)
        self.assertEqual(r["lag"], 7)
        self.assertEqual(r["lag_snr"], INF)
        self.assertLess(r["snr0"], 30)
        early = x[5:] + [0.0] * 5         # pdlang early by 5 samples
        r = P.lag_report(x, early)
        self.assertEqual(r["lag"], -5)
        self.assertEqual(r["lag_snr"], INF)

    def test_lag_out_of_range_and_first_diff(self):
        x = self.sig(3000)
        far = [0.0] * 200 + x[:-200]      # beyond +/-128: the scan does not reach it
        r = P.lag_report(x, far, max_lag=128)
        self.assertLess(r["lag_snr"], 90)
        y = list(x)
        y[1234] += 2e-3                   # one sample off by more than 1e-3
        y[1500] += 5e-4                   # below the threshold
        r = P.lag_report(x, y)
        self.assertEqual(r["first_diff"], 1234)
        self.assertEqual(r["lag"], 0)    # a lag does not beat lag 0 here
        self.assertGreater(r["snr0"], 60)

    def test_lag_nonfinite_and_overflow(self):
        # rows that crashed the lag report (math domain error): NaN / inf samples and huge values
        nan = float("nan")
        x = [0.1, nan, 0.3, INF]
        self.assertEqual(P.lag_report(x, list(x))["snr0"], INF)            # same bits: inf
        r = P.lag_report(x, [0.1, 0.2, 0.3, INF])
        self.assertEqual((r["snr0"], r["first_diff"], r["nonfinite"]), (-INF, 1, True))
        big = [1e200, -1e200, 3.0]                                          # squares overflow to inf
        P.lag_report(big, [0.0, 0.0, 0.0])
        P.lag_report([1.0, 2.0, 3.0], [1e200, -1e200, 3.0])
        self.assertEqual(P._db(1.0, INF), -INF)
        self.assertEqual(P._db(INF, INF), -INF)
        self.assertEqual(P._db(0.0, 1.0), -INF)
        self.assertEqual(P._db(1.0, 0.0), INF)
        self.assertAlmostEqual(P._db(100.0, 1.0), 20.0)

    def test_worst_lag_picks_worst_channel(self):
        a = {"snr0": 80.0, "lag": 0, "lag_snr": 80.0, "first_diff": 3}
        b = {"snr0": 12.0, "lag": 2, "lag_snr": 99.0, "first_diff": 0}
        self.assertEqual(P.worst_lag([a, b]), dict(b, ch=1))
        self.assertIsNone(P.worst_lag([]))
        self.assertIn("first|d|>0.001@0", P.lag_text(P.worst_lag([a, b])))

    def test_write_f32_roundtrip(self):
        import struct
        import tempfile
        with tempfile.TemporaryDirectory() as t:
            f = Path(t) / "x.f32"
            P.write_f32(f, [0.5, -1.25, 3.0])
            self.assertEqual(struct.unpack("<3f", f.read_bytes()), (0.5, -1.25, 3.0))


class Spectrum(unittest.TestCase):
    """The --spectrum view on synthetic signals."""
    SR = 48000.0

    @staticmethod
    def tone(f, amp, n, sr=48000.0):
        import math
        return [amp * math.sin(2 * math.pi * f * i / sr) for i in range(n)]

    @staticmethod
    def onepole(x, a):
        y, out = 0.0, []
        for v in x:
            y = a * y + (1 - a) * v
            out.append(y)
        return out

    @staticmethod
    def white(n, seed):
        import random
        g = random.Random(seed)
        return [g.gauss(0.0, 0.3) for _ in range(n)]

    def test_fft_matches_dft(self):
        import cmath
        import random
        g = random.Random(7)
        re = [g.uniform(-1, 1) for _ in range(16)]
        im = [g.uniform(-1, 1) for _ in range(16)]
        xr, xi = P.fft(re, im)
        for k in range(16):
            d = sum(complex(re[n], im[n]) * cmath.exp(-2j * cmath.pi * k * n / 16) for n in range(16))
            self.assertAlmostEqual(xr[k], d.real, places=9)
            self.assertAlmostEqual(xi[k], d.imag, places=9)
        with self.assertRaises(ValueError):
            P.fft([0.0] * 12, [0.0] * 12)

    def test_parseval_and_short_and_nonfinite(self):
        x = self.tone(1000.0, 0.5, 48000)
        psd, nf = P.welch_psd(x)
        self.assertEqual((nf, len(psd)), (4096, 2049))
        self.assertAlmostEqual(sum(psd), 0.125, delta=0.125 * 0.01)  # A^2/2
        psd, nf = P.welch_psd(x[:1000])
        self.assertEqual(nf, 512)
        self.assertEqual(P.welch_psd([0.0] * 8), ([], 0))
        self.assertEqual(P.welch_psd([0.0, float("nan")] * 100), (None, 0))

    def test_band_edges_cover_spectrum(self):
        for nfft in (4096, 1024, 64):
            e = P.band_edges(self.SR, nfft)
            self.assertEqual(e[0][0], 1)
            self.assertEqual(e[-1][1], nfft // 2 + 1)
            for (lo, hi, fl, fh), nxt in zip(e, e[1:] + [None]):
                self.assertGreaterEqual(hi - lo, P.SPEC_MIN_BINS)
                self.assertLess(fl, fh)
                if nxt:
                    self.assertEqual(hi, nxt[0])
        self.assertGreater(len(P.band_edges(self.SR, 4096)), 20)

    def test_pure_tone_one_fundamental_no_harmonics(self):
        import math
        x = self.tone(1000.0, 0.5, 48000)
        psd, nf = P.welch_psd(x, 4096, "bh7")
        h = P.harmonics(psd, self.SR, nf)
        self.assertTrue(h["clear"])
        self.assertAlmostEqual(h["f0"], 1000.0, delta=0.5 * self.SR / nf)
        self.assertAlmostEqual(h["f0_db"], 10 * math.log10(0.125), delta=0.1)
        self.assertEqual(len(h["h"]), 9)
        self.assertLess(h["h_max"], -140.0)
        self.assertLess(h["spur_db"], -140.0)
        # Hann (the band view's window) would leak: why the tone view has its own window
        hh = P.harmonics(P.welch_psd(x)[0], self.SR, nf)
        self.assertGreater(hh["spur_db"], -80.0)

    def test_lowpass_noise_is_not_a_tone(self):
        for a in (0.9, 0.99, 0.999):
            y = self.onepole(self.white(48000, 5), a)
            h = P.harmonics(P.welch_psd(y, 4096, "bh7")[0], self.SR, 4096)
            self.assertFalse(h["clear"], a)

    def test_tone_with_known_harmonic_and_spur(self):
        x = [a + b + c for a, b, c in zip(self.tone(1000.0, 0.5, 48000), self.tone(3000.0, 0.005, 48000),
                                          self.tone(7777.0, 0.0005, 48000))]
        psd, nf = P.welch_psd(x, 4096, "bh7")
        h = P.harmonics(psd, self.SR, nf)
        self.assertLess(h["h"][0], -140.0)  # no H2
        self.assertAlmostEqual(h["h"][1], -40.0, delta=0.2)  # H3 = 0.005 / 0.5
        self.assertAlmostEqual(h["h_max"], -40.0, delta=0.2)
        self.assertAlmostEqual(h["spur_db"], -60.0, delta=0.5)
        self.assertAlmostEqual(h["spur_hz"], 7777.0, delta=self.SR / nf)
        # another engine measured at the reference's f0
        h2 = P.harmonics(P.welch_psd(self.tone(1000.0, 0.25, 48000), 4096, "bh7")[0], self.SR, nf, f0=h["f0"])
        self.assertAlmostEqual(h2["f0_db"] - h["f0_db"], -6.02, delta=0.1)
        self.assertLess(h2["h_max"], -140.0)

    def test_noise_through_onepole_band_shape(self):
        import math
        a, nfft = 0.9, 1024
        y = self.onepole(self.white(1 << 16, 1), a)
        psd, nf = P.welch_psd(y, nfft)
        e = P.band_edges(self.SR, nf)
        got = P.band_powers(psd, e)
        var = 0.3 ** 2
        want = []
        for lo, hi, _, _ in e:
            s = 0.0
            for k in range(lo, hi):
                w = 2 * math.pi * k / nf
                hk = (1 - a) ** 2 / (1 - 2 * a * math.cos(w) + a * a)
                s += (1.0 if k == nf // 2 else 2.0) * var * hk / nf
            want.append(s)
        d = P.band_diff(want, got)
        self.assertEqual(d["n"], len(e))
        self.assertLess(d["max"], 1.0, d["diff"])
        # the shape itself: a low-pass, so the top band's power per bin is ~25 dB below the bottom band's
        dens = [g / (hi - lo) for g, (lo, hi, _, _) in zip(got, e)]
        self.assertLess(10 * math.log10(dens[-1] / dens[0]), -20.0)

    def test_noise_streams_same_filter_close_different_filter_far(self):
        nfft = 1024
        b = lambda a, seed: P.band_powers(P.welch_psd(self.onepole(self.white(1 << 15, seed), a), nfft)[0],
                                          P.band_edges(self.SR, nfft))  # noqa: E731
        same = P.band_diff(b(0.9, 1), b(0.9, 2))
        self.assertLess(same["max"], 1.5)
        other = P.band_diff(b(0.9, 1), b(0.7, 2))
        self.assertGreater(other["max"], 3.0)

    def test_same_signal_zero_everywhere(self):
        x = self.onepole(self.white(12000, 3), 0.5)
        t = self.tone(440.0, 0.8, 12000)
        split = {"pd": [x, t], "hvcc": [list(x), list(t)], "pdlang": [list(x), list(t)]}
        sp = P.spectrum_report(split, self.SR, 4096)
        self.assertEqual(sp["nfft"], 4096)
        for k, chs in sp["pairs"].items():
            for d in chs:
                self.assertEqual(d["max"], 0.0, k)
                self.assertEqual(d["rms"], 0.0, k)
                self.assertTrue(all(v == 0.0 for v in d["diff"] if v is not None))
        self.assertIsNone(sp["harm"][0])  # noise: no clear fundamental
        h = sp["harm"][1]
        self.assertEqual(h["ref"], "pd")
        self.assertEqual(h["pd"]["h"], h["pdlang"]["h"])
        r = {"row": "x", "spectrum": sp, "spectrum_s": 0.1, "noise_closure": True}
        self.assertIn("pd,hvcc max/rms=0.00/0.00", P.spectrum_text(r))
        self.assertIn("f0[ch1]=", P.spectrum_text(r))
        s = P.spectrum_summary([r, {"row": "y", "spectrum_error": "E"}])
        self.assertEqual((s["rows"], s["errors"], s["groups"]["noise~"]["rows"]), (1, 1, 1))
        self.assertEqual(s["groups"]["noise~"]["pd,pdlang"]["max"], 0.0)
        self.assertIn("noise~", P.spectrum_summary_text(s))

    def test_band_diff_edge_cases(self):
        self.assertTrue(P.band_diff([0.0, 0.0], [0.0, 0.0])["silent"])
        d = P.band_diff([1.0, 0.0], [1.0, 1e-30])  # the second band is quiet in both
        self.assertEqual((d["diff"][1], d["n"], d["max"]), (None, 1, 0.0))
        d = P.band_diff([1.0, 1.0], [10.0, 0.0])
        self.assertEqual(d["diff"][1], -INF)
        self.assertEqual((d["max"], d["rms"]), (INF, INF))
        d = P.band_diff([1.0, 1.0], [10.0, 0.1])
        self.assertAlmostEqual(d["max"], 10.0)
        self.assertAlmostEqual(d["rms"], 10.0)
        self.assertAlmostEqual(d["loud_max"], 10.0)
        # an error floor in a band far below the signal: max sees it, loud_max does not
        d = P.band_diff([1.0, 1e-8], [1.0, 1e-6])
        self.assertAlmostEqual(d["max"], 20.0)
        self.assertEqual((d["worst"], d["loud_max"]), (1, 0.0))
        self.assertIsNone(P.band_diff([1.0], [1.0])["worst"])

    def test_nonfinite_render_reported(self):
        sp = P.spectrum_report({"pd": [[float("inf")] * 100], "hvcc": [[0.1] * 100]}, self.SR)
        self.assertEqual(sp["nonfinite"], ["pd"])
        self.assertEqual(sp["pairs"]["pd,hvcc"], [None])

    def test_closure_finds_noise_in_abstraction(self):
        import tempfile
        with tempfile.TemporaryDirectory() as t:
            top, ab = Path(t) / "top.pd", Path(t) / "gen.pd"
            top.write_text("#N canvas 0 0 100 100 12;\n#X obj 10 10 gen 3;\n#X obj 10 40 dac~;\n")
            ab.write_text("#N canvas 0 0 100 100 12;\n#X obj 10 10 noise~;\n#X obj 1 1 gen;\n")  # self-reference
            self.assertNotIn("noise~", top.read_text())
            self.assertIn("noise~", P.patch_closure_text(top))


class HostEvents(unittest.TestCase):
    """The pd driver's events file and host block."""

    def test_parse_events(self):
        ev = P.parse_events("# comment\n\n100 float p 0.5\n0 bang go  # trailing\n37 note 0 60 100\n5 ctl 1 7 64\n")
        self.assertEqual(ev, [(100, "float", ["p", 0.5]), (0, "bang", ["go"]), (37, "note", [0, 60, 100]),
                              (5, "ctl", [1, 7, 64])])

    def test_parse_events_errors(self):
        for bad in ("x float p 1", "-1 bang p", "10 symbol p a", "10 float p", "10 float p one", "10 note 0 60",
                    "10 bang p q", "10"):
            with self.assertRaises(ValueError, msg=bad):
                P.parse_events(bad)
        with self.assertRaisesRegex(ValueError, "line 2"):
            P.parse_events("0 bang p\n1 nope p\n")

    def test_driver_opts(self):
        self.assertEqual(P.pd_driver_opts(), [])
        self.assertEqual(P.pd_driver_opts("e.txt", 512), ["--events", "e.txt", "--host-block", "512"])
        self.assertEqual(P.pd_driver_opts(host_block=64), ["--host-block", "64"])
        self.assertEqual(P.pd_driver_opts(host_block=37), ["--host-block", "37"])
        for hb in (0, -64):
            with self.assertRaises(ValueError):
                P.pd_driver_opts(host_block=hb)


def fake_hash(name):
    return {"p": 0x11, "go": 0x22, "__hv_notein": 0x33, "__hv_ctlin": 0x44}[name]


class PdlangEvents(unittest.TestCase):
    """The pd events -> pdlang ctx shim translation (sample -> host block)."""

    def test_event_message(self):
        self.assertEqual(P.event_message("float", ["p", 0.5]), ("p", [0.5]))
        self.assertEqual(P.event_message("bang", ["go"]), ("go", []))
        # hvcc's notein.pd: unpack pitch velocity channel; ctlin.pd: value cc channel (channel 0-based)
        self.assertEqual(P.event_message("note", [0, 60, 100]), ("__hv_notein", [60.0, 100.0, 0.0]))
        self.assertEqual(P.event_message("ctl", [1, 7, 64]), ("__hv_ctlin", [64.0, 7.0, 1.0]))
        with self.assertRaises(ValueError):
            P.event_message("symbol", ["p", "a"])

    def test_hvcc_hashes(self):
        # docs/STATE-ABI.md: HV_HASH_NOTEIN 0x67E37CA3 (test_midi.cpp)
        self.assertEqual(P.hv_hash("__hv_notein"), 0x67E37CA3)

    def test_block_64(self):
        ev = P.parse_events("0 float p 1\n63 bang go\n64 float p 2\n100 note 0 60 100\n")
        lines, sizes, dropped = P.ctx_script(ev, 256, 64, fake_hash)
        self.assertEqual(lines, ["send 00000011 0 1", "send 00000022 0", "process 64",
                                 "send 00000011 0 2", "send 00000033 0 60 100 0", "process 64",
                                 "process 64", "process 64"])
        self.assertEqual((sizes, dropped), ([64] * 4, 0))

    def test_block_edge(self):
        # sample 512 is the first frame of the second 512-block, 511 the last of the first
        ev = P.parse_events("511 float p 1\n512 float p 2\n")
        lines, sizes, _ = P.ctx_script(ev, 1024, 512, fake_hash)
        self.assertEqual(lines, ["send 00000011 0 1", "process 512", "send 00000011 0 2", "process 512"])

    def test_block_37(self):
        # blocks [0,37) [37,74) [74,111) ...; 4096 = 110 * 37 + 26: the last block is 26 frames
        ev = P.parse_events("73 float p 1\n74 ctl 0 7 64\n1061 float p 2\n")
        lines, sizes, dropped = P.ctx_script(ev, 4096, 37, fake_hash)
        self.assertEqual(len(sizes), 111)
        self.assertEqual((sizes[0], sizes[-1], sum(sizes), dropped), (37, 26, 4096, 0))
        self.assertEqual(lines[:5], ["process 37", "send 00000011 0 1", "process 37", "send 00000044 0 64 7 0",
                                     "process 37"])
        # 1061 is in [1036, 1073): block 28, sent after 28 process lines
        i = lines.index("send 00000011 0 2")
        self.assertEqual(lines[:i].count("process 37"), 28)

    def test_order_and_dropped(self):
        # stable by sample: file order on ties, out-of-order lines sorted; an event past the end is not sent
        ev = P.parse_events("70 float p 2\n5 float p 1\n70 bang go\n999 bang go\n")
        lines, sizes, dropped = P.ctx_script(ev, 128, 64, fake_hash)
        self.assertEqual(lines, ["send 00000011 0 1", "process 64", "send 00000011 0 2", "send 00000022 0",
                                 "process 64"])
        self.assertEqual(dropped, 1)
        with self.assertRaises(ValueError):
            P.ctx_script(ev, 128, 0, fake_hash)

    def test_float_text_round_trips(self):
        # %.9g round-trips every float32 (the shim parses with atof, then casts to float)
        f32 = lambda x: P.array("f", [x])[0]  # noqa: E731
        for x in (0.1, 1.0 / 3.0, 1e-30, 123456.789):
            lines, _, _ = P.ctx_script([(0, "float", ["p", f32(x)])], 64, 64, fake_hash)
            self.assertEqual(f32(float(lines[0].split()[3])), f32(x))

    def test_ctx_to_render(self):
        # two process calls of 3 and 1 frames: L then R each; rendered as 2 blocks of 2 frames
        v = [1, 2, 3, -1, -2, -3, 4, -4]
        self.assertEqual(P.ctx_to_render(v, [3, 1], 2, 2, 2), [1, 2, -1, -2, 3, 4, -3, -4])
        self.assertEqual(P.ctx_to_render(v, [3, 1], 1, 2, 2), [1, 2, 3, 4])
        with self.assertRaises(ValueError):
            P.ctx_to_render(v, [3, 1], 3, 2, 2)
        with self.assertRaises(ValueError):
            P.ctx_to_render(v[:-1], [3, 1], 2, 2, 2)

    def test_ctx_prints(self):
        txt = "[@ 22.083] print: 1\n[@ 0.000] send x: bang\nnoise\n"
        self.assertEqual(P.ctx_prints(txt, 48000),
                         [{"ms": 22.083, "samples": 1059.984, "text": "print: 1"},
                          {"ms": 0.0, "samples": 0.0, "text": "send x: bang"}])


LIBPD = Path(P.os.environ.get("PDLANG_LIBPD", "/opt/libpd")) / "lib" / "libpd.a"
PDLANG_BIN, _ = P.default_bin(P.os.environ)


@unittest.skipUnless(PDLANG_BIN is not None, "no pdlang debug binary ($CARGO_TARGET_DIR/debug/pdlang)")
class PdlangEventsRender(unittest.TestCase):
    """A host float into [r p] -> [sig~] through pdlang's ctx ABI shows at its host block's start."""

    def test_ctx_render(self):
        import tempfile
        with tempfile.TemporaryDirectory() as t:
            d = Path(t)
            pd = d / "rsig.pd"
            pd.write_text("#N canvas 0 0 100 100 12;\n#X obj 10 10 r p;\n#X obj 10 40 sig~;\n#X obj 10 70 dac~;\n"
                          "#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n")
            ev = P.parse_events("100 float p 1\n700 float p 2\n")
            hr = P.host_receive_args(pd, True)  # the events address the plain [r p], as row() passes them
            for hb, want in ((64, (64, 640)), (512, (0, 512))):
                v, prints, dropped = P.render_pdlang_ctx(PDLANG_BIN, pd, d, 48000, 64, 16, 1, hr, ev, hb)
                self.assertEqual((len(v), dropped), (1024, 0))
                first = lambda x: next(i for i, y in enumerate(v) if y == x)  # noqa: E731
                self.assertEqual((first(1.0), first(2.0)), want, msg=f"host block {hb}")

    def test_ctx_render_sr(self):
        """The audio pass renders at the sr asked for (the shim's `audio <sr>`), not 48 kHz.
        [phasor~ 441] steps by 441 / sr per sample: 0.01 at 44.1 kHz, 0.0045938 at 96 kHz (0.0091875 at 48 kHz)."""
        import tempfile
        with tempfile.TemporaryDirectory() as t:
            d = Path(t)
            pd = d / "ph.pd"
            pd.write_text("#N canvas 0 0 100 100 12;\n#X obj 10 10 phasor~ 441;\n#X obj 10 40 dac~;\n"
                          "#X connect 0 0 1 0;\n")
            for sr in (44100, 48000, 96000):
                v, _, _ = P.render_pdlang_ctx(PDLANG_BIN, pd, d, sr, 64, 4, 1, [], [], 64)
                steps = [b - a for a, b in zip(v[1:], v[2:]) if b > a]
                self.assertAlmostEqual(sum(steps) / len(steps), 441 / sr, places=6, msg=f"sr {sr}")


@unittest.skipUnless(LIBPD.is_file(), "libpd not installed (run inside the c31 image)")
class HostEventsRender(unittest.TestCase):
    """Renders through libpd: a host float into [r p] -> [sig~] shows at the host block that holds its sample."""

    @classmethod
    def setUpClass(cls):
        import tempfile
        cls.tmp = tempfile.TemporaryDirectory()
        cls.d = Path(cls.tmp.name)
        cls.drv = P.build_pd_driver(cls.d)
        cls.pd = cls.d / "rsig.pd"
        cls.pd.write_text("#N canvas 0 0 100 100 12;\n#X obj 10 10 r p;\n#X obj 10 40 sig~;\n#X obj 10 70 dac~;\n"
                          "#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n")
        (cls.d / "ev.txt").write_text("100 float p 1\n700 float p 2\n")

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def first(self, v, x):
        return next(i for i, y in enumerate(v) if y == x)

    def test_host_block(self):
        ev = self.d / "ev.txt"
        # 37: a buffering host; sample 100 is in block [74, 111), sent after ceil(74/64) = 2 ticks -> 128;
        # 700 in [666, 703), after ceil(666/64) = 11 ticks -> 704
        for hb, want in ((64, (64, 640)), (512, (0, 512)), (128, (0, 640)), (37, (128, 704))):
            v, ticks, cerr, _ = P.render_pd(self.drv, self.pd, self.d, 48000, 64, 16, 1, 1,
                                            P.pd_driver_opts(ev, hb))
            self.assertEqual((ticks, cerr, len(v)), (16, 0, 1024))
            self.assertEqual((self.first(v, 1.0), self.first(v, 2.0)), want, msg=f"host block {hb}")

    def test_no_options_unchanged(self):
        v, ticks, _, _ = P.render_pd(self.drv, self.pd, self.d, 48000, 64, 4, 1)
        self.assertEqual((ticks, set(v)), (4, {0.0}))
        self.assertNotIn("pd_time:", (self.d / "pd.stderr.txt").read_text())


class SegSer(unittest.TestCase):
    """The report-only worst-segment SER of each row's snr record."""

    def test_record_hidden_error_identical_and_nan(self):
        import math
        import struct
        n = 48128
        pd_l = [0.5 * math.sin(2 * math.pi * 441.0 * i / 48000.0) for i in range(n)]
        pd_r = [0.5 * math.cos(2 * math.pi * 331.0 * i / 48000.0) for i in range(n)]
        pdl_r = list(pd_r)
        for i in range(20 * 1024, 21 * 1024):
            pdl_r[i] += 3.5e-5  # global ~99.7 dB, segment 20 ~80 dB
        nan_a = struct.unpack("<f", struct.pack("<I", 0xffc00000))[0]
        hv_l = list(pd_l)
        hv_l[5], pd_l2 = nan_a, list(pd_l)
        pd_l2[5] = float("nan")
        split = {"pd": [pd_l2, pd_r], "pdlang": [list(pd_l2), pdl_r], "hvcc": [hv_l, list(pd_r)]}
        _, S = P._mods()
        snr = {f"{a},{b}": [S.snr_x(split[a][c], split[b][c])[0] for c in range(2)]
               for a, b in (("pd", "pdlang"), ("pd", "hvcc"), ("hvcc", "pdlang"))}
        self.assertGreaterEqual(min(snr["pd,pdlang"]), 90.0)
        rec = P.segser_record(snr, split, 48000)
        db, ch, k, t = rec["pd,pdlang"]
        self.assertEqual((ch, k, t), (1, 20, round(20 * 1024 / 48000, 4)))
        self.assertTrue(79.0 < db < 81.0, db)
        self.assertEqual(rec["pd,hvcc"], [INF, None, None, None])  # NaN vs NaN (payloads differ): C1 matches
        self.assertEqual(P.segser_record({"pd,x": [1.0]}, split, 48000), {})  # a failing pair is left out

    def test_summary_bands_hidden_and_json_round_trip(self):
        rows = [R("hid", [99.7, INF], segser={"pd,pdlang": [80.0, 1, 20, 0.4267]}),
                R("ok", [INF, INF], segser={"pd,pdlang": [INF, None, None, None]}),
                R("low", [70.0, 95.0], segser={"pd,pdlang": [50.0, 0, 3, 0.064]}),
                R("old", [95.0, 95.0]),  # no segser record (an older report)
                R("err", [95.0], errors=["x"], segser={"pd,pdlang": [10.0, 0, 0, 0.0]})]
        for rs in (rows, json.loads(json.dumps(P.enc(rows)))):
            s = P.segser_summary(rs)
            self.assertEqual(s["global"], {"inf": 1, ">=90": 2, "60-90": 1, "<60": 0})
            self.assertEqual(s["segment"], {"inf": 1, ">=90": 0, "60-90": 1, "<60": 1, "missing": 1})
            self.assertEqual([(h["row"], h["segment"]) for h in s["hidden"]], [("hid", 20)])
            txt = P.segser_summary_text(s)
            self.assertIn("pdref segser hidden hid global=99.70 seg=80.00 ch=1 segment=20 t=0.4267s", txt)
            self.assertTrue(all(t.startswith("pdref segser") for t in txt))
        self.assertNotIn("segser", P.line(rows[0]))  # the row line is unchanged
        self.assertEqual(P.summarize(rows), P.summarize([{k: v for k, v in r.items() if k != "segser"}
                                                         for r in rows]))  # the band summary ignores it


SR = 48000


def tone(n, f, amp=0.5, ph=0.0, delay=0.0, df=0.0):
    w = 2 * math.pi * (f + df) / SR
    return [amp * math.sin(w * (i - delay) + ph) for i in range(n)]


def tones(n, delay=0.0):
    """Four tones of equal level, no clear fundamental (none holds half the power)."""
    return [sum(0.1 * math.sin(2 * math.pi * f * (i - delay) / SR + k)
                for k, f in enumerate((97.0, 1234.5, 5000.0, 11111.0))) for i in range(n)]


class Phase(unittest.TestCase):
    """phase_report() on synthetic signals of known phase, lag, gain and frequency offset (float64 samples, so
    the measure's own floor is far below every tolerance)."""

    def test_fundamental_phase_and_its_lag(self):
        a = tone(16384, 440.0)
        for d in (1e-3, -2e-5, 1e-7):
            r = P.phase_report(a, tone(16384, 440.0, ph=d), SR, floor=False)
            self.assertAlmostEqual(r["f0"], 440.0, delta=0.05)
            self.assertAlmostEqual(r["dphi"], d, delta=abs(d) * 1e-3 + 1e-12)
            # a pure tone's phase lead is a lag of -dphi / omega samples (read at the lobe's mean frequency)
            want = -d * SR / (2 * math.pi * 440.0)
            self.assertAlmostEqual(r["lag"], want, delta=abs(want) * 2e-3)
            self.assertLess(abs(r["drift"]["slope"]), 1e-9)
            self.assertEqual((r["drift"]["unit"], r["int_lag"]), ("rad/s", 0))

    def test_tone_is_not_shifted_by_whole_periods(self):
        # 0.25 samples at 440 Hz is 37 dB: lag_report() would pick -109 samples (a whole period), not done here
        r = P.phase_report(tone(16384, 440.0), tone(16384, 440.0, delay=0.25), SR, floor=False)
        self.assertEqual(r["int_lag"], 0)
        self.assertAlmostEqual(r["lag"], 0.25, delta=5e-4)
        self.assertAlmostEqual(r["dphi"], -2 * math.pi * 440.0 * 0.25 / SR, delta=1e-6)

    def test_broadband_sub_sample_and_integer_lag(self):
        a = tones(16384)
        for d, il in ((0.3, 0), (-0.05, 0), (5.25, 5), (-3.4, -3)):
            r = P.phase_report(a, tones(16384, delay=d), SR, floor=False)
            self.assertIsNone(r["f0"])
            self.assertEqual(r["int_lag"], il)
            self.assertAlmostEqual(r["lag"], d, delta=1e-4)
            self.assertEqual(r["drift"]["unit"], "samples/s")
            self.assertLess(abs(r["drift"]["slope"]), 1e-3)

    def test_frequency_offset_is_a_drift(self):
        a = tone(32768, 440.0)
        for df in (1e-3, -1e-5):
            r = P.phase_report(a, tone(32768, 440.0, df=df), SR, floor=False)
            self.assertEqual(r["drift"]["segs"], P.PHASE_SEGS)
            self.assertAlmostEqual(r["drift"]["slope"], 2 * math.pi * df, delta=abs(2 * math.pi * df) * 0.02)
            pts = r["drift"]["points"]
            self.assertTrue(all(b[0] > a_[0] for a_, b in zip(pts, pts[1:])))

    def test_gain_is_not_phase(self):
        a = tone(16384, 1000.0)
        r = P.phase_report(a, [x * 1.001 for x in a], SR, floor=False)
        self.assertLess(abs(r["dphi"]), 1e-12)
        self.assertLess(abs(r["lag"]), 1e-9)
        self.assertAlmostEqual(r["tones"][0]["gain_db"], 20 * math.log10(1.001), delta=1e-6)

    def test_harmonic_phase(self):
        n = 16384
        a = [x + y for x, y in zip(tone(n, 500.0), tone(n, 1000.0, amp=0.05))]
        b = [x + y for x, y in zip(tone(n, 500.0), tone(n, 1000.0, amp=0.05, ph=1e-3))]
        r = P.phase_report(a, b, SR, floor=False)
        self.assertAlmostEqual(r["dphi"], 0.0, delta=1e-9)
        h2 = r["tones"][1]
        self.assertEqual(h2["h"], 2)
        self.assertAlmostEqual(h2["dbc"], -20.0, delta=0.01)
        self.assertAlmostEqual(h2["dphi"], 1e-3, delta=1e-6)
        self.assertAlmostEqual(r["h_dphi_max"], 1e-3, delta=1e-6)  # -20 dBc counts (>= PHASE_HARM_DBC)

    def test_floor_is_binary32_rounding(self):
        a = list(array("f", tone(16384, 440.0)))
        b = list(array("f", tone(16384, 440.0, ph=1e-6)))
        r = P.phase_report(a, b, SR)
        fl = r["floor"]
        self.assertAlmostEqual(r["dphi"], 1e-6, delta=1e-8)
        self.assertTrue(0 < fl["dphi"] < 1e-8, fl)       # a half-ulp error on a 0.5 sine moves its phase by ~1e-10
        self.assertTrue(0 < fl["lag"] < 1e-7, fl)
        self.assertTrue(0 < fl["drift"] < 1e-7, fl)
        self.assertEqual(P.phase_report(a, b, SR)["floor"], fl)  # seeded: the same floor every run

    def test_special_cases(self):
        a = tone(4096, 440.0)
        self.assertEqual(P.phase_report(a, list(a), SR), {"identical": True})
        self.assertEqual(P.phase_report(a, a[:-1] + [math.nan], SR), {"nonfinite": True})
        self.assertEqual(P.phase_report(a[:40], [x * 2 for x in a[:40]], SR), {"short": True})
        z = [0.0] * 4096
        self.assertEqual(P.phase_report(z, [1e-3] * 4096, SR), {"silent": True})  # DC only

    def test_json_keeps_precision_and_report_text(self):
        a = tone(16384, 440.0)
        p = P.phase_report(a, tone(16384, 440.0, ph=1.234567e-9), SR)
        e = json.loads(json.dumps(P.enc(p)))
        self.assertEqual(e["dphi"], float(p["dphi"]))  # enc() writes the Exact values unrounded
        self.assertNotEqual(P.enc(1.234567e-9), e["dphi"])  # a plain float is rounded to 4 decimals
        r = R("t", [150.0, INF], phase={"pd,pdlang": [p, {"identical": True}]}, phase_s=0.5)
        for rr in (r, json.loads(json.dumps(P.enc(r)))):
            txt = P.phase_text(rr)
            self.assertTrue(txt.startswith("    phase: pd,pdlang ch0 f0=440.00Hz dphi=+1.23e-09 rad (floor "), txt)
            self.assertIn("drift=", txt)
            s = P.phase_summary([rr, R("i", [INF], phase={"pd,pdlang": [{"identical": True}]})])
            self.assertEqual(s["pairs"]["pd,pdlang"]["identical"], 1)
            self.assertEqual(s["pairs"]["pd,pdlang"]["measured"], 1)
            self.assertEqual(s["pairs"]["pd,pdlang"]["dphi"][1], "t")
            self.assertIn("pd,pdlang: 1 identical, 1 measured (1 tonal); max |dphi| 1.23e-09 (t)",
                          P.phase_summary_text(s))
        self.assertEqual(P.phase_text(R("i", [INF], phase={"pd,pdlang": [{"identical": True}]})),
                         "    phase: pd,pdlang identical on every channel; 0.00 s")
        self.assertNotIn("phase", P.line(r))  # the row line is unchanged
        self.assertEqual(P.summarize([r]), P.summarize([R("t", [150.0, INF])]))


if __name__ == "__main__":
    unittest.main(verbosity=1)
