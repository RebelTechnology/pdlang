#!/usr/bin/env python3
"""Self-test of tests/tools/inexact/leg.py's pure parts (stdlib only, any host; no pdlang, no image; ci/run.sh quick runs
it): the spec rule of docs/DESIGN-inexact.md section 1 (the function the leg itself calls), the reference spec and the
driver flags, the `nm -u` row selection on a fixture, the rows file (library and FM rows only), the probes as
compliance-suite rows under every gated spec (the leg runs none), `--only`'s row selection, the committed
patch-level limits file, the per-channel verdict, the proposed patch limit, and the per-row and per-spec times.
  python3 tests/tools/inexact/test_leg.py
"""
import math
import sys
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import leg as G  # noqa: E402
import tolerance as T  # noqa: E402

DATA = HERE.parent.parent / "fixtures" / "inexact"


def chan(ser=math.inf, max_abs=0.0, max_rel=0.0, cents=None, loud=0.0, windows=0, mag=math.inf):
    return {"ser": ser, "max_abs": max_abs, "max_rel": max_rel, "spec": {"max": loud, "rms": 0.0, "loud": loud},
            "pitch": {"max_cents": cents, "windows": windows, "total": 11, "rejected": 0},
            "mag": {"min_db": mag, "windows": 11, "per": [mag] * 11}}


class SpecRule(unittest.TestCase):
    def test_inexact_specs(self):
        for s in ("pdlang+fmath=host", "libpd+fmath=host", "hvcc+fmath=host", "libpd+fprecision=single",
                  "pdlang+fprecision=single", "pdlang+fprecision=single+fmath=host", "hvcc+fprecision=single+fmath=host",
                  "pdlang+fast-math+fmath=host"):
            self.assertTrue(G.inexact(s), s)

    def test_exact_specs(self):
        # hvcc mode is single precision already: hvcc+fprecision=single is hvcc mode itself, an exact spec
        for s in ("hvcc+fprecision=single", "pdlang", "libpd", "hvcc", "hvcc+fast-math", "pdlang+fast-math",
                  "libpd+fprecision=double", "pdlang+fmath=libm"):
            self.assertFalse(G.inexact(s), s)

    def test_bad_specs(self):
        # owl is not a mode (the driver refuses -fcompat=owl)
        for s in ("", "pdlang+", "PDLANG", "pdlang fmath=host", "vanilla+fmath=host", "+fmath=host",
                  "owl+fmath=host", "owl"):
            with self.assertRaises(ValueError, msg=s):
                G.inexact(s)
        self.assertEqual(G.MODES, ("hvcc", "libpd", "pdlang"))

    def test_single_and_double_spec(self):
        self.assertTrue(G.single("libpd+fprecision=single+fmath=host"))
        self.assertTrue(G.single("pdlang+precision=single"))
        self.assertFalse(G.single("hvcc+fprecision=single+fmath=host"))
        self.assertFalse(G.single("pdlang+fmath=host"))
        self.assertEqual(G.double_spec("libpd+fprecision=single+fmath=host"), "libpd+fmath=host")
        self.assertEqual(G.double_spec("pdlang+fprecision=single"), G.ref_spec("pdlang+fprecision=single"))

    def test_reference_spec_drops_only_the_inexact_flags(self):
        self.assertEqual(G.ref_spec("pdlang+fmath=host"), "pdlang")
        self.assertEqual(G.ref_spec("libpd+fprecision=single+fmath=host"), "libpd")
        self.assertEqual(G.ref_spec("hvcc+fast-math+fmath=host"), "hvcc+fast-math")
        self.assertFalse(G.inexact(G.ref_spec("pdlang+fprecision=single")))

    def test_driver_flags(self):
        self.assertEqual(G.driver_args("pdlang+fmath=host"), ["-fcompat=pdlang", "-fmath=host"])
        self.assertEqual(G.driver_args("libpd+fprecision=single"), ["-fcompat=libpd", "-fprecision=single"])
        self.assertEqual(G.driver_args("hvcc+fast-math"), ["-fcompat=hvcc", "-ffast-math"])

    def test_inexact_flag_f_optional(self):
        # irdiff_mode.sh's spec form: the inexact flags' leading `f` optional
        self.assertEqual(G.canon_spec("pdlang+math=host"), "pdlang+fmath=host")
        self.assertEqual(G.canon_spec("libpd+precision=single+fast-math"), "libpd+fprecision=single+fast-math")
        self.assertTrue(G.inexact("pdlang+math=host"))
        self.assertEqual(G.ref_spec("libpd+precision=single+math=host"), "libpd")
        self.assertEqual(G.driver_args("pdlang+precision=single"), ["-fcompat=pdlang", "-fprecision=single"])

    def test_unsupported_flag(self):
        err = "pdlang: error: unknown argument: '-fprecision=single'\n"
        self.assertEqual(G.unsupported(err, "libpd+fprecision=single"), err.strip())
        self.assertIsNone(G.unsupported("pdlang: error: unknown object 'foo~'\n", "libpd+fprecision=single"))


class Selection(unittest.TestCase):
    def test_nm_fixture(self):
        nm = (DATA / "nm_u_fixture.txt").read_text()
        # the maths imports, each once; the host hooks and the exact libm functions are not imports
        self.assertEqual(G.imports(nm), ["pdlang_exp", "pdlang_powf"])
        self.assertEqual(G.libm_left(nm), [])

    def test_no_import_and_libm_left(self):
        nm = "                 U pdlang_host_print\n                 U expf\n                 U sqrt\n                 U cosh\n"
        self.assertEqual(G.imports(nm), [])
        self.assertEqual(G.libm_left(nm), ["cosh", "expf"])
        self.assertEqual(G.imports(""), [])


# A rows file of library and FM rows, each judged by its patch-level limit.
ROWS = ("# a comment line\n"
        "Harmonic_Sweep\tplib\tlib/Harmonic_Sweep/Harmonic_Sweep.pd\n"
        "quadsine\tplib\tlib/quadsine/quadsine.pd  # a trailing comment\n"
        "FmPerc\tfm\t/abs/fm/FascinationMachineI.pd\n")


class Rows(unittest.TestCase):
    def test_rows(self):
        rows = G.parse_rows(ROWS, "/base")
        self.assertEqual([r["row"] for r in rows], ["Harmonic_Sweep", "quadsine", "FmPerc"])
        self.assertEqual([r["kind"] for r in rows], ["plib", "plib", "fm"])
        self.assertEqual([r["patch"] for r in rows], ["/base/lib/Harmonic_Sweep/Harmonic_Sweep.pd",
                                                      "/base/lib/quadsine/quadsine.pd", "/abs/fm/FascinationMachineI.pd"])
        self.assertEqual(set(rows[0]), {"row", "kind", "patch"})

    def test_probes_are_suite_rows_under_every_gated_spec(self):
        # the leg's default rows hold no probe and it has no probes file: the compliance suite derives, from each
        # probe's row of tests/cases/inexact.mk, a row per gated spec of its mode (tests/tools/cases.py inexact_rows)
        self.assertFalse(hasattr(G, "PROBES"))
        self.assertFalse((DATA / "probes.tsv").exists())
        tests = HERE.parent.parent
        sys.path.insert(0, str(tests / "tools"))
        import cases as C
        rows = {r for r, _, _ in C.read([str(tests / "cases" / "inexact.mk")], derived=True)[0]}
        probes = ("pinx_mtof", "pinx_ftom", "pinx_dbtorms", "pinx_rmstodb", "pinx_exp", "pinx_pow", "pinx_sin")
        for spec in G.GATED_SPECS:
            mode, flags = G.parse_spec(spec)
            suffix = C.INEXACT_SPECS["+".join(flags)]
            self.assertIn(mode, C.INEXACT_MODES["+".join(flags)], spec)
            for p in probes:
                self.assertIn(f"{p}-{mode}{suffix}", rows, spec)
                self.assertIn(f"{p}-{mode}", rows, spec)

    def test_row_errors(self):
        # a fourth field is the checks column of the removed kernel-probe rows; `probe` is no kind of this leg
        for text, msg in (("a\tplib\n", "2 fields"), ("a\tplib\tx.pd\tpatch\n", "4 fields"),
                          ("a\tprobe\tx.pd\n", "kind 'probe' is not plib or fm"), ("a\tvideo\tx.pd\n", "kind"),
                          ("a\tplib\tx.pd\na\tfm\ty.pd\n", "twice")):
            with self.assertRaises(ValueError, msg=text) as cm:
                G.parse_rows(text, "/")
            self.assertIn(msg, str(cm.exception))

    def test_only(self):
        # --only keeps the named rows in the rows' own order (a name given twice is one row).
        rows = G.parse_rows(ROWS, "/base")
        got = G.only_rows(rows, ["FmPerc", "quadsine", "FmPerc"], "rows.tsv")
        self.assertEqual([r["row"] for r in got], ["quadsine", "FmPerc"])
        self.assertEqual(got[0], rows[1])
        with self.assertRaises(ValueError) as cm:
            G.only_rows(rows, ["FmPerc", "nope", "nope2"], "rows.tsv")
        self.assertEqual(str(cm.exception), "--only: no row 'nope', 'nope2' in rows.tsv (3 rows)")

    def test_only_unknown_row_is_a_usage_error(self):
        import contextlib
        import io
        import tempfile
        with tempfile.TemporaryDirectory() as tmp, tempfile.TemporaryDirectory() as src:
            rows = Path(src) / "rows.tsv"
            rows.write_text(ROWS)
            err = io.StringIO()
            with contextlib.redirect_stderr(err):
                rc = G.main(["--bin", "/nonexistent", "--spec", "libpd+fprecision=single", "--work", tmp,
                             "--rows", str(rows), "--only", "FmPerc", "--only", "pinx_nope"])
            self.assertEqual(rc, 2)
            self.assertEqual(err.getvalue(), f"leg.py: --only: no row 'pinx_nope' in {rows} (3 rows)\n")
            self.assertEqual(list(Path(tmp).iterdir()), [])  # refused before any render


class PatchLimits(unittest.TestCase):
    def test_committed_file(self):
        lim = T.parse_limits(G.PATCH_LIMITS.read_text())
        self.assertGreater(len(lim), 0)
        for key, v in lim.items():
            spec, row = key.split("/", 1)
            self.assertTrue(G.inexact(spec), key)
            self.assertTrue(row and "\t" not in row, key)
            self.assertIsNone(v["max_abs"], key)  # a patch row is bounded by SER / cents / spectrum only
            self.assertIsNone(v["max_rel"], key)
        self.assertEqual(lim["pdlang+fmath=host/Fascination_I"]["ser_min_db"], 26.0)
        self.assertEqual(lim["pdlang+fmath=host/FmPerc"]["max_cents"], 0.59)

    def test_unset_and_set(self):
        plim = T.parse_limits("pdlang+fmath=host/X\t30\t-\t-\t0.6\t0.1\n")
        self.assertIsNone(G.channel_limits("pdlang+fmath=host", plim,"Y", 2))
        chl = G.channel_limits("pdlang+fmath=host", plim,"X", 2)
        self.assertEqual(sorted(chl), [0, 1])
        rep = {"channels": [chan(ser=31.0, cents=0.5, windows=3, loud=0.05), chan(ser=29.5, loud=0.2)]}
        v, fails, unc = G.judge(rep, chl)
        self.assertEqual(v, "FAIL")
        self.assertEqual(len(fails), 2)
        self.assertTrue(fails[0].startswith("ch1 ser_min_db"), fails)
        self.assertTrue(fails[1].startswith("ch1 spec_max_db"), fails)
        self.assertEqual(unc, ["ch1 max_cents: not measured"])

    def test_propose(self):
        rep = {"channels": [chan(ser=32.71, cents=0.0976, windows=6, loud=0.0946, mag=27.6),
                            chan(ser=32.8, loud=0.0962, mag=30.0)]}
        p = G.propose(rep)
        self.assertEqual(p["ser_min_db"], 26)       # floor(32.71 - 6.02)
        self.assertEqual(p["mag_min_db"], 21)       # floor(27.6 - 6.02)
        self.assertAlmostEqual(p["max_cents"], 0.2)  # 2 x 0.0976, two digits up
        self.assertAlmostEqual(p["spec_max_db"], 0.2)  # 2 x 0.0962 = 0.1924 -> 0.2 (two digits up: 0.20)
        self.assertIsNone(p["max_abs"])
        same = G.propose({"channels": [chan(), chan()]})
        self.assertEqual((same["ser_min_db"], same["spec_max_db"], same["max_cents"], same["mag_min_db"]),
                         (G.SER_CAP, 0.001, None, G.SER_CAP))
        self.assertEqual(G.limit_line("s/r", p), "s/r\t26\t-\t-\t0.2\t0.2\t21")
        # a proposed line parses back as a limits line
        self.assertEqual(T.parse_limits(G.limit_line("s/r", p))["s/r"]["ser_min_db"], 26.0)
        # a line in the format without mag_min_db still parses, that measure unchecked
        self.assertIsNone(T.parse_limits("s/r\t26\t-\t-\t0.2\t0.2\n")["s/r"]["mag_min_db"])

    def test_mag_judges_a_drifting_row(self):
        # FmPerc's case: a near-0 dB SER that any output passes, the magnitude-spectrum SER that the negative
        # control breaks
        plim = T.parse_limits(G.PATCH_LIMITS.read_text())
        chl = G.channel_limits("pdlang+fmath=host", plim,"FmPerc", 2)
        good = chan(ser=3.42, cents=0.293, windows=3, loud=2.91, mag=20.2)
        bad = chan(ser=3.42, cents=0.293, windows=3, loud=2.91, mag=7.1)
        self.assertEqual(G.judge({"channels": [good, good]}, chl)[0], "PASS")
        v, fails, _ = G.judge({"channels": [good, bad]}, chl)
        self.assertEqual((v, fails), ("FAIL", ["ch1 mag_min_db: 7.10 vs limit 14"]))

    def test_quadsine_has_no_tonal_window(self):
        # quadsine's four osc~ (52, 330, 2093 and 13290 Hz) leave no tonal window, so its phase-free measures are
        # the magnitude-spectrum SER and the loud bands: the device's map passes, the err-scale 10 control fails
        # both on ch0 (the measured values of each run)
        plim = T.parse_limits(G.PATCH_LIMITS.read_text())
        self.assertIsNone(plim["pdlang+fmath=host/quadsine"]["max_cents"])
        chl = G.channel_limits("pdlang+fmath=host", plim,"quadsine", 2)
        dev = [chan(ser=1.42, windows=0, loud=1.15, mag=21.4), chan(ser=0.393, windows=0, loud=1.06, mag=35.1)]
        x10 = [chan(ser=-1.05, windows=0, loud=3.53, mag=10.3), chan(ser=-1.26, windows=0, loud=1.39, mag=15.5)]
        self.assertEqual(G.judge({"channels": dev}, chl)[0], "PASS")
        v, fails, _ = G.judge({"channels": x10}, chl)
        self.assertEqual((v, fails), ("FAIL", ["ch0 spec_max_db: 3.53 vs limit 2.4", "ch0 mag_min_db: 10.30 vs limit 15"]))

    def test_gated_rows(self):
        # every library / FM row of the gated specs has a line, but the report-only ones; a single spec also
        # selects the rows whose object the flag moves without a maths call (in libpd mode three more than in
        # pdlang mode); of gamAray and modulAtron, hvcc+fmath=host selects only gamAray (its cosf import)
        plim = T.parse_limits(G.PATCH_LIMITS.read_text())
        rows = ("5_oscillator", "Fascination_I", "Fascination_III", "Fascination_IV", "Fascination_V",
                "Jet_Engine", "ACID_Groovebox", "sawcv8stamp", "sawcvstnoamp", "Filtremolo", "FmPerc", "Kick_Drum",
                "FmDroneDelay", "Encrypter", "Harmonic_Sweep", "Liches_Brew_v1", "quadsine", "Fascination_II",
                "TralfamadorianDelay", "Pluck", "FmDronePoly", "Karl_bird_generator") + \
            tuple(f"FascinationMachine{n}@1s" for n in ("I", "II", "III", "IV", "V"))
        moved = {"_Lich_Dual_sample_and_hold", "grstlzr", "addi_seq", "_Lich_tuplet_trigger_sequencer", "Lich_DMTF",
                 "_Lich_Polysequencer", "_Lich_Randelope",
                 "messydelay", "Cloud_Delay", "_LICH_Margot_Chorus", "FlynnsFrontier"}
        for spec in G.GATED_SPECS:
            want = set(rows) | ({"grstlzr", "gamAray"} if spec.startswith("hvcc") else set())
            if G.single(spec):
                want |= moved | {"gamAray", "modulAtron"} | ({"Flanjoe", "PD_Phaser", "Granular_Delay"} if spec.startswith("libpd") else set())
            want -= {r for s, r in G.REPORT_ONLY if s == spec}
            got = {k.split("/", 1)[1] for k in plim if k.split("/", 1)[0] == spec}
            self.assertEqual(got, want, spec)
            for k in plim:
                if k.startswith(spec + "/"):
                    self.assertIsNotNone(plim[k]["mag_min_db"], k)
        self.assertIn(("hvcc+fmath=host", "Harmonic_Sweep"), G.REPORT_ONLY)
        self.assertIn(("pdlang+fmath=host", "Liches_Brew_v1"), G.REPORT_ONLY)
        self.assertIn(("libpd+fprecision=single+fmath=host", "Liches_Brew_v1"), G.REPORT_ONLY)
        self.assertNotIn(("libpd+fprecision=single", "Liches_Brew_v1"), G.REPORT_ONLY)  # identical renders: gated
        self.assertEqual(plim["libpd+fprecision=single/Liches_Brew_v1"]["ser_min_db"], G.SER_CAP)
        # every gated spec judges these two rows (no spec holds them report-only)
        for spec in G.GATED_SPECS:
            for row in ("Fascination_II", "TralfamadorianDelay"):
                self.assertNotIn((spec, row), G.REPORT_ONLY)
                self.assertIn(G.patch_key(spec, row), plim)


class Perturb(unittest.TestCase):
    def test_plain_map(self):
        self.assertIsNone(G.perturb_source("firmware", [], 1.0))

    def test_fallback_tables(self):
        src = G.perturb_source("fallback", [])
        self.assertIn("owl_hostmath_tables(OWL_TABLES_FALLBACK)", src)
        self.assertNotIn("pdlang_", src.split("owl_hostmath_tables")[-1])  # no import redefined

    def test_libm_and_scale(self):
        src = G.perturb_source("firmware", ["powf", "cos"], 10.0)
        self.assertIn("float pdlang_powf(float x, float y) { return powf(x, y); }", src)
        self.assertIn("double pdlang_cos(double x) { return cos(x); }", src)
        # the others scaled at their own width; a libm-mapped import is not scaled
        self.assertIn("double pdlang_pow(double x, double y) { double l = pow(x, y); "
                      "return l + (double)10.0 * ((double)fast_powf((float)x, (float)y) - l); }", src)
        self.assertIn("float pdlang_sinf(float x) { float l = sinf(x); "
                      "return l + (float)10.0 * ((float)arm_sin_f32(x) - l); }", src)
        self.assertEqual(src.count("pdlang_powf("), 1)
        self.assertIn("owl_hostmath_tables(OWL_TABLES_FIRMWARE)", src)

    def test_bad(self):
        for args in (("onboard", []), ("firmware", [], 0.0), ("firmware", [], math.nan)):
            with self.assertRaises(ValueError, msg=args):
                G.perturb_source(*args)
        self.assertEqual(G.parse_libm("powf,cos"), ["powf", "cos"])
        for bad in ("atan2f", "expm1", "powff", "sqrt"):
            with self.assertRaises(ValueError, msg=bad):
                G.parse_libm(bad)


class Gate(unittest.TestCase):
    def test_unset_is_no_limit_unless_report_only(self):
        res = [{"row": "Liches_Brew_v1", "verdict": "UNSET"}, {"row": "NewRow", "verdict": "UNSET"},
               {"row": "FmPerc", "verdict": "PASS"}]
        got = [r["verdict"] for r in G.gate_verdicts(res, "pdlang+fmath=host")]
        self.assertEqual(got, ["UNSET", "NO-LIMIT", "PASS"])
        self.assertEqual(res[1]["verdict"], "UNSET")  # the input is not changed
        # hvcc's Harmonic_Sweep is report-only, pdlang's is gated
        self.assertEqual(G.gate_verdicts([{"row": "Harmonic_Sweep", "verdict": "UNSET"}], "hvcc+fmath=host")[0]
                         ["verdict"], "UNSET")
        self.assertEqual(G.gate_verdicts([{"row": "Harmonic_Sweep", "verdict": "UNSET"}], "libpd+fmath=host")[0]
                         ["verdict"], "NO-LIMIT")

    def test_gate_arguments(self):
        import contextlib
        import io
        for args in (["--spec", "hvcc+fprecision=single+fmath=host"], ["--owl-tables", "fallback"],
                     ["--err-scale", "10"], ["--rows", str(G.PATCH_LIMITS)], ["--only", "pinx_sin"]):
            err = io.StringIO()
            with contextlib.redirect_stderr(err):
                self.assertEqual(G.main(["--bin", "/nonexistent", "--gate"] + args), 2, args)
            self.assertIn("--gate takes", err.getvalue())

    def test_gated_specs(self):
        for s in ("pdlang+fprecision=single", "libpd+fprecision=single", "pdlang+fprecision=single+fmath=host",
                  "libpd+fprecision=single+fmath=host"):
            self.assertIn(s, G.GATED_SPECS)
        for s in G.GATED_SPECS:
            self.assertTrue(G.inexact(s))
            self.assertEqual(G.canon_spec(s), s)

    def test_unwritable_output_refused_before_any_render(self):
        import contextlib
        import io
        import tempfile
        with tempfile.TemporaryDirectory() as tmp:
            self.assertIsNone(G.unwritable(None))
            self.assertIsNone(G.unwritable(str(Path(tmp) / "out.json")))
            self.assertEqual(G.unwritable(tmp), "is a directory")
            self.assertIn("no directory", G.unwritable(str(Path(tmp) / "missing" / "out.json")))
            for opt in ("--json", "--write-patch-limits"):
                err = io.StringIO()
                with contextlib.redirect_stderr(err):
                    rc = G.main(["--bin", "/nonexistent", "--spec", "libpd+fprecision=single", "--work", tmp,
                                 opt, str(Path(tmp) / "missing" / "out")])
                self.assertEqual(rc, 2, opt)
                self.assertIn(f"{opt} ", err.getvalue())
                self.assertIn("no directory", err.getvalue())
                self.assertEqual(list(Path(tmp).iterdir()), [], opt)  # no work dir: nothing rendered


class MathsCalls(unittest.TestCase):
    def test_selection_and_libm_rule_by_spec(self):
        nm = "                 U pdlang_host_print\n                 U expf\n                 U logf\n                 U sqrt\n"
        self.assertEqual(G.maths_calls(nm, "pdlang+fmath=host"), [])          # no import: not selected
        self.assertEqual(G.maths_calls(nm, "libpd+fprecision=single"), ["expf", "logf"])  # its libm calls
        self.assertEqual(G.maths_calls((DATA / "nm_u_fixture.txt").read_text(), "hvcc+fmath=host"),
                         ["pdlang_exp", "pdlang_powf"])

    def test_selected_by(self):
        import tempfile
        with tempfile.TemporaryDirectory() as tmp:
            cand, same, other = (Path(tmp) / n for n in ("cand.o", "same.o", "other.o"))
            cand.write_bytes(b"obj A")
            same.write_bytes(b"obj A")
            other.write_bytes(b"obj B")
            libm = "                 U expf\n"
            calls = []

            def obj(p):
                return lambda: calls.append(p) or p
            self.assertEqual(G.selected_by(libm, "libpd+fprecision=single", cand, obj(same)), "maths")
            self.assertEqual(calls, [])  # a maths call selects without a second build
            self.assertEqual(G.selected_by("", "libpd+fprecision=single", cand, obj(other)), "precision")
            self.assertIsNone(G.selected_by("", "libpd+fprecision=single", cand, obj(same)))
            self.assertIsNone(G.selected_by("", "libpd+fprecision=single", cand, lambda: None))  # refused
            self.assertEqual(G.selected_by("", "pdlang+fprecision=single+fmath=host", cand, obj(other)), "precision")
            # without fprecision=single (or in hvcc mode) only the maths calls select
            self.assertIsNone(G.selected_by(libm, "pdlang+fmath=host", cand, obj(other)))
            self.assertIsNone(G.selected_by("", "hvcc+fprecision=single+fmath=host", cand, obj(other)))


class Times(unittest.TestCase):
    def test_row_line_ends_with_its_times(self):
        t = {"compile": 12.34, "render": 4.06, "compare": 0.5}
        err = {"row": "Karl_bird_generator", "kind": "plib", "verdict": "ERROR", "error": "boom", "times": t}
        self.assertEqual(G.row_line(err), f"{'Karl_bird_generator':<30} plib  {'ERROR':<11} boom "
                                          "(compile 12.3 s, render 4.1 s, compare 0.5 s)")
        ok = {"row": "FmPerc", "kind": "fm", "verdict": "PASS", "imports": ["pdlang_powf"],
              "report": {"channels": [chan()]}, "trace_lines": [3, 3], "trace_diff": None, "times": t}
        self.assertTrue(G.row_line(ok).endswith(" | trace 3/3 exact (compile 12.3 s, render 4.1 s, compare 0.5 s)"),
                        G.row_line(ok))
        del ok["times"]  # a record without times (an older --json) keeps the old line
        self.assertTrue(G.row_line(ok).endswith(" | trace 3/3 exact"))

    def test_time_summary(self):
        res = [{"verdict": "PASS", "times": {"compile": 2.0, "render": 3.0, "compare": 1.0}},
               {"verdict": "UNSELECTED", "times": {"compile": 1.25, "render": 0.0, "compare": 0.0}},
               {"verdict": "ERROR"}]
        self.assertEqual(G.time_summary("pdlang+fmath=host", res, 7.4, 8),
                         "inexact (pdlang+fmath=host): leg 7 s for 3 rows at --jobs 8; summed over the rows: "
                         "compile 3.2 s, render 3.0 s, compare 1.0 s (compile of the UNSELECTED rows 1.2 s)")
        self.assertNotIn("wall time", G.time_summary("x", res, 1, 1))  # ci/logsum.py lists every `wall time` line

    def test_clock_and_one_record_times(self):
        c = G.Clock()
        with c("render"):
            pass
        with self.assertRaises(KeyError):
            with c("compile"):
                raise KeyError("x")  # an exception still adds the block's time
        self.assertEqual(sorted(c.s), sorted(G.PHASES))
        self.assertTrue(all(v >= 0.0 for v in c.s.values()))
        import tempfile
        with tempfile.TemporaryDirectory() as tmp:
            row = {"row": "r", "kind": "plib", "patch": str(Path(tmp) / "r.pd")}
            r = G.one((row, "/nonexistent/pdlang", None, "libpd+fprecision=single", tmp, False, {}, None))
        self.assertEqual(r["verdict"], "ERROR")  # no binary: the error is the record's, never raised
        self.assertEqual(sorted(r["times"]), sorted(G.PHASES))


if __name__ == "__main__":
    unittest.main(verbosity=1)
