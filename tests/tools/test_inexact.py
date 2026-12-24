#!/usr/bin/env python3
"""Self-test of tests/tools/inexact/tolerance.py (stdlib only, any host; no OwlProgram, no image; ci/run.sh quick runs it).

Synthetic float32 renders, built here: SER and max error against hand-computed values, the pitch estimate on a
pure tone and on two tones a known number of cents apart, a silent channel with no tonal window, the verdict
(PASS, FAIL, unchecked), the limits parser on tests/fixtures/inexact/ (and on tests/tools/inexact/limits.tsv, the
real limits), the command line end to end on renders written to a temporary directory, and the suite's copy of the
measures (tests/checks/_tol.py, the `tol` check) giving tolerance.compare's values, and the limits of the inexact
probes' suite rows (tests/cases/inexact.mk's INEXACT arguments) being limits.tsv's kernel limits under each spec.
  python3 tests/tools/test_inexact.py
"""
import contextlib
import io
import math
import sys
import tempfile
import unittest
from array import array
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE / "inexact"))
import tolerance as T  # noqa: E402

DATA = HERE.parent / "fixtures" / "inexact"
SR = 48000


def f32(xs):
    """Round to binary32, as a render holds its samples."""
    return list(array("f", xs))


def tone(f, n, amp=0.5, phase=0.0, sr=SR):
    return f32(amp * math.sin(2 * math.pi * f * i / sr + phase) for i in range(n))


def render(chans, bs):
    """Per-channel vectors -> the render format (channel-major per block of bs frames)."""
    out = []
    for b in range(len(chans[0]) // bs):
        for c in chans:
            out.extend(c[b * bs:(b + 1) * bs])
    return out


class SampleWise(unittest.TestCase):
    def test_ser_of_a_scaled_copy(self):
        # cand = ref * (1 + 1e-3) exactly (in double): SER = -20 log10(1e-3) = 60 dB
        ref = [math.sin(0.01 * i) for i in range(1000)]
        cand = [r * (1 + 1e-3) for r in ref]
        self.assertAlmostEqual(T.ser(ref, cand), 60.0, places=6)
        self.assertEqual(T.ser(ref, ref), math.inf)

    def test_ser_non_finite_rule(self):
        ref = [0.5, math.inf, 0.25]
        self.assertEqual(T.ser(ref, [0.5, math.inf, 0.25]), math.inf)
        self.assertEqual(T.ser(ref, [0.5, 1.0, 0.25]), -math.inf)

    def test_max_abs(self):
        ref = [0.0, 0.5, -0.5, 0.25]
        self.assertEqual(T.max_abs(ref, [0.0, 0.5, -0.5 + 2 ** -10, 0.25]), 2 ** -10)
        self.assertEqual(T.max_abs([math.nan, 1.0], [math.nan, 1.0]), 0.0)   # both NaN: skipped
        self.assertEqual(T.max_abs([math.inf, 1.0], [-math.inf, 1.0]), math.inf)

    def test_max_rel_floor(self):
        # the sample at 1e-5 (below 1e-3 of the peak 1.0) is left out, though its relative error is 1
        ref = [1.0, 0.5, 1e-5]
        cand = [1.0, 0.5 * (1 + 1e-4), 2e-5]
        self.assertAlmostEqual(T.max_rel(ref, cand), 1e-4, delta=1e-12)
        self.assertAlmostEqual(T.max_rel(ref, cand, floor=1e-6), 1.0, delta=1e-12)
        self.assertIsNone(T.max_rel([0.0, 0.0], [0.0, 1.0]))


class Pitch(unittest.TestCase):
    N = 4 * 4096 + 1   # four pitch windows (and the one-sample-later window of the last)

    def test_pure_tone_estimate(self):
        # the estimator's resolution: a float32 440 Hz tone is measured within 1e-4 cents of 440 Hz
        x = tone(440.0, self.N)
        k, f0 = T.tone(x, 0, 4096, SR)
        self.assertEqual(k, round(440.0 * 4096 / SR))
        f, _ = T.bin_freq(x, 0, 4096, k, SR)
        self.assertLess(abs(1200 * math.log2(f / 440.0)), 1e-4)

    def test_two_tones_a_known_interval_apart(self):
        for cents in (0.3, 5.0, 50.0):
            ref = tone(440.0, self.N)
            cand = tone(440.0 * 2 ** (cents / 1200), self.N)
            p = T.pitch_report(ref, cand, SR)
            self.assertEqual((p["windows"], p["total"]), (4, 4))
            self.assertAlmostEqual(p["max_cents"], cents, delta=1e-3 * max(1.0, cents), msg=f"{cents} cents")
            self.assertAlmostEqual(p["f0_min"], 440.0, delta=1e-3)

    def test_phase_difference(self):
        ref = tone(1000.0, self.N)
        cand = tone(1000.0, self.N, phase=math.radians(10.0))
        p = T.pitch_report(ref, cand, SR)
        self.assertAlmostEqual(p["max_phase_deg"], 10.0, delta=1e-3)
        self.assertLess(p["max_cents"], 1e-4)

    def test_no_tonal_window(self):
        p = T.pitch_report([0.0] * self.N, [0.0] * self.N, SR)
        self.assertEqual((p["windows"], p["max_cents"]), (0, None))


class Verdict(unittest.TestCase):
    def setUp(self):
        self.limits = T.parse_limits((DATA / "limits.tsv").read_text())
        n = 2 * 4096 + 1
        self.ref = [tone(440.0, n), [0.0] * n]                      # ch1 silent: no tonal window
        self.cand = [tone(440.0 * 2 ** (1 / 1200), n), [0.0] * n]   # 1 cent sharp

    def test_parse(self):
        self.assertEqual(sorted(self.limits), ["cents-only", "loose", "tight"])
        self.assertEqual(self.limits["tight"]["max_abs"], 1e-6)
        self.assertIsNone(self.limits["cents-only"]["ser_min_db"])
        real = T.parse_limits((HERE / "inexact" / "limits.tsv").read_text())
        self.assertIn("host:mtof~", real)
        self.assertIn("single:mtof~", real)

    def test_parse_errors(self):
        with self.assertRaisesRegex(ValueError, r"line 4: max_rel 'lots'"):
            T.parse_limits((DATA / "limits_bad.tsv").read_text())
        with self.assertRaisesRegex(ValueError, r"line 1: 3 fields"):
            T.parse_limits("a\t1\t2\n")
        with self.assertRaisesRegex(ValueError, r"line 2: kernel 'a' named twice"):
            T.parse_limits("a\t-\t-\t-\t-\t-\na\t-\t-\t-\t-\t-\n")

    def test_combine_takes_the_loosest(self):
        c = T.combine(self.limits, ["tight", "cents-only"])
        self.assertEqual((c["ser_min_db"], c["max_cents"], c["max_abs"]), (100.0, 2.0, 1e-6))
        with self.assertRaisesRegex(KeyError, "'nope'"):
            T.combine(self.limits, ["nope"])

    def test_pass_fail_unchecked(self):
        rep = T.compare(self.ref, self.cand, SR, spectrum=False)
        v, fails, unchecked = T.verdict(rep, T.combine(self.limits, ["cents-only"]))
        self.assertEqual((v, fails), ("PASS", []))
        self.assertEqual(unchecked, ["ch1 max_cents: not measured"])
        v, fails, _ = T.verdict(rep, T.combine(self.limits, ["tight"]))
        self.assertEqual(v, "FAIL")
        self.assertTrue(any(f.startswith("ch0 max_cents: 1.00 vs limit 0.01") for f in fails), fails)
        self.assertTrue(any(f.startswith("ch0 ser_min_db:") for f in fails), fails)

    def test_spectrum_limit(self):
        # a 1e-3 gain error: 60 dB SER, every band 20 log10(1.001) = 0.0087 dB louder; two silent channels compare
        # equal (loud 0)
        ref = self.ref
        cand = [[x * (1 + 1e-3) for x in ref[0]], ref[1]]
        rep = T.compare(ref, cand, SR)
        self.assertAlmostEqual(rep["channels"][0]["spec"]["loud"], 20 * math.log10(1.001), delta=1e-4)
        self.assertEqual(rep["channels"][1]["spec"]["loud"], 0.0)
        self.assertEqual(T.verdict(rep, T.combine(self.limits, ["loose"])),
                         ("PASS", [], ["ch1 max_rel: not measured", "ch1 max_cents: not measured"]))
        v, fails, _ = T.verdict(rep, T.combine(self.limits, ["tight"]))
        self.assertIn("ch0 spec_max_db: 0.00868 vs limit 0.001", fails)
        self.assertIn("ch0 ser_min_db: 60.00 vs limit 100", fails)

    def test_pitch_moves_sample_wise_measures(self):
        # 1 cent over 8192 samples drifts the phase by ~0.27 rad: the sample-wise measures fail where cents pass
        rep = T.compare(self.ref, self.cand, SR, spectrum=False)
        v, fails, _ = T.verdict(rep, T.combine(self.limits, ["loose"]))
        self.assertEqual(v, "FAIL")
        self.assertFalse(any("max_cents" in f for f in fails), fails)


class Magnitude(unittest.TestCase):
    N = 4 * 4096

    def test_holds_over_a_phase_drift(self):
        # a tone 0.3 cents sharp drifts in phase: its per-window SER falls window after window (25, 17, 13, 10 dB),
        # its magnitude-spectrum SER is the same in every window (43 dB)
        ref = tone(1000.0, self.N)
        cand = tone(1000.0 * 2 ** (0.3 / 1200), self.N)
        sers = [T.ser(ref[s:s + 4096], cand[s:s + 4096]) for s in range(0, self.N, 4096)]
        self.assertGreater(sers[0] - sers[-1], 10.0)
        m = T.mag_report(ref, cand)
        self.assertEqual(m["windows"], 4)
        self.assertLess(max(m["per"]) - min(m["per"]), 0.5)
        self.assertGreater(m["min_db"], sers[0] + 10.0)

    def test_linear_in_the_frequency_error(self):
        # 30 times the frequency error lowers it by 20 log10(30) = 29.5 dB
        ref = tone(1000.0, self.N)
        a = T.mag_report(ref, tone(1000.0 * 2 ** (0.3 / 1200), self.N))["min_db"]
        b = T.mag_report(ref, tone(1000.0 * 2 ** (9.0 / 1200), self.N))["min_db"]
        self.assertAlmostEqual(a - b, 20 * math.log10(30), delta=0.5)

    def test_amplitude_identity_and_silence(self):
        ref = tone(1000.0, self.N)
        self.assertAlmostEqual(T.mag_report(ref, [r * (1 + 1e-3) for r in ref])["min_db"], 60.0, delta=0.01)
        self.assertEqual(T.mag_report(ref, ref)["min_db"], math.inf)
        self.assertEqual(T.mag_report([0.0] * self.N, [0.0] * self.N)["min_db"], math.inf)
        self.assertIsNone(T.mag_report(ref[:100], ref[:100])["min_db"])  # no whole window

    def test_quiet_window_floor(self):
        # a silent reference window is judged against the loudest window's level: the candidate's -80 dB tone
        # there is 20 dB under the -60 dB floor
        ref = tone(1000.0, 4096) + [0.0] * 4096
        cand = ref[:4096] + tone(1000.0, 4096, amp=0.5e-4)
        m = T.mag_report(ref, cand)
        self.assertEqual(m["per"][0], math.inf)
        self.assertAlmostEqual(m["per"][1], 20.0, delta=0.1)
        self.assertEqual(m["at"], 4096)

    def test_verdict(self):
        ref = tone(1000.0, self.N)
        rep = T.compare([ref], [tone(1000.0 * 2 ** (0.3 / 1200), self.N)], SR, spectrum=False)
        lim = {m: None for m in T.MEASURES}
        self.assertEqual(T.verdict(rep, dict(lim, mag_min_db=40.0))[0], "PASS")
        v, fails, _ = T.verdict(rep, dict(lim, mag_min_db=50.0))
        self.assertEqual((v, len(fails)), ("FAIL", 1))
        self.assertTrue(fails[0].startswith("ch0 mag_min_db"), fails)
        # a lower bound: the loosest of two kernels is the lower one
        self.assertEqual(T.combine({"a": dict(lim, mag_min_db=40.0), "b": dict(lim, mag_min_db=30.0)},
                                   ["a", "b"])["mag_min_db"], 30.0)


class SuiteCopy(unittest.TestCase):
    """tests/checks/_tol.py, the suite's `tol` check, holds a copy of these measures (the checks import nothing
    outside tests/checks/): each of its measures equals tolerance.compare's on the same channels."""

    def test_the_suite_copy_measures_the_same(self):
        sys.path.insert(0, str(HERE.parent / "checks"))
        import _tol  # noqa: E402
        self.assertEqual(_tol.MEASURES, T.MEASURES)
        self.assertEqual(_tol.LOWER_BOUNDS, T.LOWER_BOUNDS)
        n = 4 * T.PITCH_WIN + 512
        pairs = [
            (tone(440.0, n), tone(440.0 * (1 + 2e-6), n, amp=0.5 * (1 + 1e-5))),          # a pitch and level error
            (f32(math.exp(-10 + 20 * i / n) / 30000 for i in range(n)),                    # a ramp, a relative error
             f32(math.exp(-10 + 20 * i / n) / 30000 * (1 + 3e-7 * math.sin(i)) for i in range(n))),
            ([0.0] * n, [0.0] * n),                                                        # silence
            (tone(1000.0, n), [math.nan] + tone(1000.0, n)[1:]),                           # a non-finite sample
        ]
        for k, (r, c) in enumerate(pairs):
            ch = T.compare([r], [c], SR)["channels"][0]
            want = {"ser_min_db": ch["ser"], "max_abs": ch["max_abs"], "max_rel": ch["max_rel"],
                    "max_cents": ch["pitch"]["max_cents"], "spec_max_db": (ch.get("spec") or {}).get("loud"),
                    "mag_min_db": ch["mag"]["min_db"]}
            for m in T.MEASURES:
                self.assertEqual(_tol.measure(m, r, c, SR), want[m], f"pair {k} {m}")
        self.assertIsNotNone(_tol.measure("max_cents", *pairs[0], SR))
        self.assertTrue(_tol.holds("max_rel", 1e-7, 1.2e-7) and not _tol.holds("max_rel", 1.3e-7, 1.2e-7))
        self.assertTrue(_tol.holds("ser_min_db", 120.0, 100.0) and not _tol.holds("ser_min_db", 90.0, 100.0))

    def test_the_suite_limits_are_the_kernel_limits(self):
        # The inexact probes are suite rows (tests/cases/inexact.mk): each INEXACT argument's limits are the
        # limits.tsv values of each channel's kernels, combined over the spec's families (host: for fmath=host,
        # single: for fprecision=single, the loosest of each) and restricted to the channel's measures. The pinx_
        # probes run under every spec, the -fprecision=single probes (ppreccl_*, pprecds_*) under that one only; a
        # control object's kernel is its signal object's (dbtopow: dbtopow~).
        sys.path.insert(0, str(HERE.parent / "tools"))
        import cases  # noqa: E402
        real = T.parse_limits((HERE / "inexact" / "limits.tsv").read_text())
        objs = {"pinx_mtof": (["mtof~"], ["mtof~"]), "pinx_ftom": (["ftom~", "mtof~"], ["ftom~"]),
                "pinx_dbtorms": (["dbtorms~"],) * 2, "pinx_rmstodb": (["rmstodb~"],) * 2, "pinx_exp": (["exp~"],) * 2,
                "pinx_pow": (["pow"],) * 2, "pinx_sin": (["sin"],) * 2,
                "ppreccl_arrquant": (["array-quantile"],) * 2, "ppreccl_arrsum": (["array-sum"],) * 2,
                "ppreccl_dbtopow": (["dbtopow~"],) * 2, "ppreccl_dbtorms": (["dbtorms~"],) * 2,
                "ppreccl_env": (["env~"],) * 2, "ppreccl_ftom": (["ftom~"],) * 2, "ppreccl_line": (["line"],) * 2,
                "ppreccl_mtof": (["mtof~"],) * 2, "ppreccl_powtodb": (["powtodb~"],) * 2,
                "ppreccl_rmstodb": (["rmstodb~"],) * 2, "ppreccl_tabread4": (["tabread4"],) * 2,
                "pprecds_hip": (["hip~"],) * 2, "pprecds_tabosc": (["tabosc4~"],) * 2,
                "pprecds_tr4": (["tabread4~"],) * 2, "pprecds_vcf": (["vcf~"],) * 2}
        family = {"fprecision=single": ["single:"], "fmath=host": ["host:"],
                  "fprecision=single+fmath=host": ["host:", "single:"]}
        specs = cases.inexact_specs([str(HERE.parent / "cases" / "inexact.mk")])
        self.assertEqual(sorted(specs), sorted(objs))
        for patch, (_, got) in specs.items():
            want_specs = list(family) if patch.startswith("pinx_") else ["fprecision=single"]
            self.assertEqual([s for s, _ in got], want_specs, patch)
            for spec, lims in got:
                by_ch = {}
                for w in lims:
                    m = cases.TOL_LIMIT.match(w)
                    by_ch.setdefault(int(m.group(1)), {})[m.group(2)] = float(m.group(3))
                for ch, have in by_ch.items():
                    want = T.combine(real, [f + o for f in family[spec] for o in objs[patch][ch]])
                    self.assertEqual(have, {k: want[k] for k in have}, f"{patch} {spec} ch{ch}")


class CommandLine(unittest.TestCase):
    def test_end_to_end(self):
        bs, blocks = 64, 130   # 8320 frames: two pitch windows
        n = bs * blocks
        ref = render([tone(440.0, n), tone(220.0, n, amp=0.25)], bs)
        cand = render([tone(440.0 * 2 ** (1 / 1200), n), tone(220.0, n, amp=0.25)], bs)
        with tempfile.TemporaryDirectory() as d:
            rp, cp, jp = Path(d) / "ref.f32", Path(d) / "cand.f32", Path(d) / "out.json"
            rp.write_bytes(array("f", ref).tobytes())
            cp.write_bytes(array("f", cand).tobytes())
            args = [str(rp), str(cp), f"--geom={SR}:{bs}:{blocks}", "--no-spectrum",
                    "--limits", str(DATA / "limits.tsv")]
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                self.assertEqual(T.main(args + ["--kernel", "cents-only", "--json", str(jp)]), 0)
            text = out.getvalue()
            self.assertIn("channels=2", text)
            self.assertIn("verdict: PASS", text)
            self.assertIn('"verdict": "PASS"', jp.read_text())
            with contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(T.main(args + ["--kernel", "tight"]), 1)
            err = io.StringIO()
            with contextlib.redirect_stderr(err):
                self.assertEqual(T.main([str(rp), str(cp), "--geom=48000:100:7"]), 2)
            self.assertIn("not whole blocks", err.getvalue())
            with contextlib.redirect_stderr(io.StringIO()):
                self.assertEqual(T.main([str(rp), str(cp), "--limits", str(DATA / "limits.tsv")]), 2)


if __name__ == "__main__":
    unittest.main()
