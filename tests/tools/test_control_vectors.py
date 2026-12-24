#!/usr/bin/env python3
"""Self-tests for tests/tools/control_vectors.py.

Pure-Python, no hvcc / compiler needed (runs in `ci/run.sh quick` and on any
python3 >= 3.7). Covers: the `[@ t] name: value` trace parser, DIFF detection,
the missing-golden report (never a pass), the test_control.py call parser
(num_iterations, skip, expect-error/-warning, multi-call methods), the .pd
object inventory (operators like `>`/`>=` kept, abstraction resolution through
`declare -path`), classification priority, and the enum-by-value rule.
"""
import re
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import control_vectors as cv  # noqa: E402


class TraceParser(unittest.TestCase):
    def test_parses_template_lines(self):
        lines = ["[@ 0.000] print: 3", "[@ 2.000] out: list 1 2 3", "[@ 1000.000] a:b: c: d"]
        parsed, bad = cv.parse_trace(lines)
        self.assertEqual(bad, [])
        self.assertEqual([(p.t_ms, p.name, p.value) for p in parsed],
                         [(0.0, "print", "3"), (2.0, "out", "list 1 2 3"), (1000.0, "a:b", "c: d")])  # split at the FIRST ": "

    def test_bad_lines_are_reported(self):
        parsed, bad = cv.parse_trace(["[@ 0.000] print: 1", "garbage", "[@ 0.00] print: 1"])
        self.assertEqual(len(parsed), 1)
        self.assertEqual(bad, [1, 2])  # wrong precision is not the template's %.3f


class Compare(unittest.TestCase):
    def test_match(self):
        self.assertEqual(cv.compare_lines(["a", "b"], ["a", "b"]), (True, ""))

    def test_diff_value(self):
        eq, why = cv.compare_lines(["[@ 0.000] print: 1"], ["[@ 0.000] print: 2"])
        self.assertFalse(eq)
        self.assertIn("line 1", why)

    def test_diff_length_both_ways(self):
        self.assertFalse(cv.compare_lines(["a"], ["a", "b"])[0])
        self.assertIn("first missing", cv.compare_lines(["a"], ["a", "b"])[1])
        self.assertIn("first extra", cv.compare_lines(["a", "b"], ["a"])[1])

    def test_empty_result_vs_nonempty_golden_is_diff(self):
        self.assertFalse(cv.compare_lines([], ["[@ 0.000] print: bang"])[0])

    def test_c1_nan_rule(self):
        # C1's NaN rule: a printed `nan` equals `-nan`, in a float, a
        # list and every position; a non-NaN token is compared as it is.
        for a, b in [("nan", "-nan"), ("-nan", "nan"), ("-nan", "-nan")]:
            self.assertEqual(cv.compare_lines([f"[@ 0.000] print: {a}"], [f"[@ 0.000] print: {b}"]), (True, ""))
        self.assertTrue(cv.compare_lines(["[@ 1.000] out: list 1 -nan 3", "[@ 1.000] p: 2"],
                                         ["[@ 1.000] out: list 1 nan 3", "[@ 1.000] p: 2"])[0])
        # Not a NaN: still a difference (the first differing line is named).
        for a, b in [("1", "-1"), ("nan", "0"), ("-nan", "0"), ("nan", "inf"), ("-nan", "-inf"), ("-0", "0"),
                     ("nan", "nana"), ("-nan", "-nanx")]:
            eq, why = cv.compare_lines([f"[@ 0.000] print: {a}"], [f"[@ 0.000] print: {b}"])
            self.assertFalse(eq, (a, b))
            self.assertIn("line 1", why)
        eq, why = cv.compare_lines(["[@ 0.000] p: -nan", "[@ 0.000] p: 1"], ["[@ 0.000] p: nan", "[@ 0.000] p: -1"])
        self.assertFalse(eq)
        self.assertIn("line 2", why)
        # A symbol holding `-nan` inside a word is not a NaN token.
        self.assertFalse(cv.compare_lines(["[@ 0.000] p: x-nan"], ["[@ 0.000] p: xnan"])[0])
        self.assertFalse(cv.compare_lines(["[@ 0.000] p: nan"], ["[@ 0.000] p: nan", "[@ 0.000] p: nan"])[0])


class MissingGolden(unittest.TestCase):
    def test_missing_golden_is_reported_not_passed(self):
        with tempfile.TemporaryDirectory() as d:
            pd = Path(d) / "test-nogolden.pd"
            pd.write_text("#N canvas 0 0 100 100 10;\n#X obj 10 10 loadbang;\n")
            self.assertIsNone(cv.read_golden(pd))
            old = cv.CONTROL_DIR
            cv.CONTROL_DIR = Path(d)
            orig_run = cv.run_hvcc
            cv.run_hvcc = lambda p, o: (o.joinpath("c").mkdir(parents=True, exist_ok=True)
                                        or {"stages": [{"stage": "pd2hv", "has_error": False,
                                                        "errors": [], "warnings": []}], "enum": {}})
            try:
                r = cv.run_one(cv.TestCall("test_nogolden", "run", pd.name), Path(d) / "scratch",
                               ["HV_SIMD_NONE"], "gcc")
            finally:
                cv.CONTROL_DIR = old
                cv.run_hvcc = orig_run
            self.assertEqual(r.status, "no-golden")
            self.assertNotIn(r.status, cv.OK_STATUSES)


class TestControlParser(unittest.TestCase):
    SRC = '''
import unittest
class T(Base):
    def test_a(self):
        self._test_control_patch("test-a.pd")
    def test_m(self):
        self._test_control_patch("test-metro.pd", num_iterations=100)
    def test_w(self):
        self._test_control_patch("test-w.pd", allow_warnings=False)
    @unittest.skip("currently does not support right inlet")
    def test_s(self):
        self._test_control_patch("test-select.pd")
    def test_e(self):
        self._test_control_patch_expect_error("test-e.pd", NotificationEnum.ERROR_PACK_FLOAT_ARGUMENTS)
    def test_wn(self):
        self._test_control_patch_expect_warning("test-wn.pd", NotificationEnum.WARNING_EMPTY_MESSAGE)
    def test_two(self):
        self._test_control_patch("test-x.pd")
        self._test_control_patch("test-y.pd")
    def helper(self):
        self._test_control_patch("not-a-test.pd")
'''

    def test_calls(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "test_control.py"
            p.write_text(self.SRC)
            calls = cv.parse_test_control(p)
        by = {(c.method, c.call_index): c for c in calls}
        self.assertEqual(len(calls), 8)
        self.assertEqual(by[("test_m", 0)].num_iterations, 100)
        self.assertEqual(by[("test_a", 0)].num_iterations, 1)
        self.assertFalse(by[("test_w", 0)].allow_warnings)
        self.assertEqual(by[("test_s", 0)].skipped, "currently does not support right inlet")
        self.assertEqual((by[("test_e", 0)].kind, by[("test_e", 0)].enum),
                         ("expect_error", "ERROR_PACK_FLOAT_ARGUMENTS"))
        self.assertEqual(by[("test_wn", 0)].kind, "expect_warning")
        self.assertEqual([by[("test_two", i)].pd for i in (0, 1)], ["test-x.pd", "test-y.pd"])
        self.assertNotIn("not-a-test.pd", [c.pd for c in calls])

    def test_real_file(self):
        if not cv.TEST_CONTROL_PY.exists():
            self.skipTest("hvcc checkout not present")
        calls = cv.parse_test_control()
        self.assertEqual(len({c.method for c in calls}), 108)
        m = {c.method: c for c in calls}
        self.assertEqual(m["test_metro"].num_iterations, 100)
        self.assertEqual(m["test_threshold"].num_iterations, 120)
        self.assertTrue(m["test_select"].skipped)


class EnumByValue(unittest.TestCase):
    def test_alias_counts_as_expected(self):
        hv = {"stages": [{"stage": "pd2hv", "has_error": True,
                          "errors": [["ERROR_TRIGGER_ABFS", "pack wants floats", 2003]], "warnings": []}],
              "enum": {"ERROR_TRIGGER_ABFS": 2003, "ERROR_PACK_FLOAT_ARGUMENTS": 2003}}
        st, why = cv.judge_notifs(cv.TestCall("t", "expect_error", "x.pd", enum="ERROR_PACK_FLOAT_ARGUMENTS"), hv)
        self.assertEqual(st, "expect-error ok")
        self.assertIn("alias", why)

    def test_no_error_is_missing_not_ok(self):
        hv = {"stages": [{"stage": "pd2hv", "has_error": False, "errors": [], "warnings": []}],
              "enum": {"EMPTY": -1}}
        st, _ = cv.judge_notifs(cv.TestCall("t", "expect_error", "x.pd", enum="EMPTY"), hv)
        self.assertEqual(st, "expect-error MISSING")

    def test_run_with_error_is_hvcc_error(self):
        hv = {"stages": [{"stage": "pd2hv", "has_error": True, "errors": [["ERROR_UNKNOWN_OBJECT", "x", 2001]],
                          "warnings": []}], "enum": {}}
        self.assertEqual(cv.judge_notifs(cv.TestCall("t", "run", "x.pd"), hv)[0], "hvcc-error")


class Inventory(unittest.TestCase):
    def test_operator_names_survive_and_abstractions_resolve(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            (root / "sub").mkdir()
            (root / "sub" / "myabs.pd").write_text("#N canvas 0 0 10 10 10;\n#X obj 1 1 inlet;\n"
                                                   "#X obj 1 1 metro 10;\n")
            pd = root / "test-x.pd"
            pd.write_text("#N canvas 0 0 10 10 10;\n#X declare -path sub;\n#X obj 1 1 > 3;\n"
                          "#X obj 1 1 >= 3;\n#X obj 1 1 myabs;\n#X msg 1 1 1 2 \\; foo 3;\n"
                          "#X obj 1 1;\n#X floatatom 1 1 5 0 0 0 - - -;\n")
            objs = cv.pd_objects(pd)
        self.assertEqual(objs, [">", ">=", "myabs@abs", "^inlet", "^metro@lib", "msg", "(empty-obj)",
                                "floatatom"])
        self.assertEqual(cv.base_name("^metro@lib"), "metro")

    def test_classify_priority(self):
        t0 = [cv.TraceLine(0.0, "print", "1")]
        late = [cv.TraceLine(0.0, "print", "1"), cv.TraceLine(5.0, "print", "2")]
        self.assertEqual(cv.classify(["loadbang@lib", "msg", "+", "print@lib"], t0)[0], "S")
        self.assertEqual(cv.classify(["loadbang@lib", "msg", "print@lib"], late)[0], "T")
        self.assertEqual(cv.classify(["metro@lib"], t0)[0], "T")
        self.assertEqual(cv.classify(["pack"], t0)[0], "V")
        self.assertEqual(cv.classify(["pack", "metro@lib", "tabread@lib"], late)[0], "X")
        self.assertEqual(cv.classify(["bng@lib", "+"], t0)[0], "X")
        self.assertEqual(cv.classify(["bng@lib", "+"], t0, frozenset(cv.GUI_OBJECTS))[0], "S")


class PdlangLeg(unittest.TestCase):
    """The --pdlang leg's row verdict (pure; the leg itself runs in ci)."""
    ALL = {c: "MATCH" for c in cv.PDL_COLS if c != "arm"}

    def cols(self, **kw):
        d = dict(self.ALL, arm="OK")
        d.update({k.replace("_eq_", "=") : v for k, v in kw.items()})
        return d

    def test_all_match_passes(self):
        self.assertEqual(cv.pdlang_row_status(self.cols(), False), "PASS")

    def test_any_diff_fails(self):
        for c in ("natG", "natH", "wasmG", "wasmH", "wasmE"):
            d = self.cols()
            d[c] = "DIFF"
            self.assertEqual(cv.pdlang_row_status(d, False), "FAIL", c)
        d = self.cols()
        d["hvN=G"] = "DIFF"  # hvcc disagreeing with the golden is a failing row too
        self.assertEqual(cv.pdlang_row_status(d, False), "FAIL")

    def test_arm_link_failure_fails(self):
        d = self.cols()
        d["arm"] = "LINK-FAIL"
        self.assertEqual(cv.pdlang_row_status(d, False), "FAIL")

    def test_missing_required_column_fails(self):
        d = self.cols()
        d["natH"] = "-"
        self.assertEqual(cv.pdlang_row_status(d, False), "FAIL")

    def test_no_emcc_columns_allowed_absent(self):
        d = self.cols()
        d["hvE=G"] = d["wasmE"] = "-"
        self.assertEqual(cv.pdlang_row_status(d, False), "PASS")

    def test_expect_fail_needs_both_targets_to_diff(self):
        d = self.cols()
        self.assertEqual(cv.pdlang_row_status(d, True), "UNEXPECTED PASS")
        d["natG"] = "DIFF"
        self.assertEqual(cv.pdlang_row_status(d, True), "UNEXPECTED PASS")
        d["wasmG"] = "DIFF"
        self.assertEqual(cv.pdlang_row_status(d, True), "EXPECTED-FAIL ok")

    def test_reversed_trace_is_a_diff(self):
        g = ["[@ 0.000] A: 1", "[@ 0.000] B: 2"]
        self.assertFalse(cv.compare_lines(list(reversed(g)), g)[0])

    def test_long_render_rule(self):
        # a long-render row (no golden) needs natH / wasmH / wasmE MATCH and the ARM link only
        d = {"natH": "MATCH", "wasmH": "MATCH", "wasmE": "MATCH", "arm": "OK"}
        self.assertEqual(cv.pdlang_row_status(d, False, True), "PASS")
        for c in ("natH", "wasmH", "wasmE"):
            e = dict(d)
            e[c] = "DIFF"
            self.assertEqual(cv.pdlang_row_status(e, False, True), "FAIL", c)
        e = dict(d)
        e["natH"] = "EMPTY"  # an empty hvcc trace proves nothing
        self.assertEqual(cv.pdlang_row_status(e, False, True), "FAIL")
        e = dict(d)
        e["arm"] = "LINK-FAIL"
        self.assertEqual(cv.pdlang_row_status(e, False, True), "FAIL")
        e = dict(d)
        e["wasmE"] = "-"  # --no-emcc
        self.assertEqual(cv.pdlang_row_status(e, False, True), "PASS")

    def test_sample_rate_golden_path(self):
        pd = Path("/x/c6.pd")
        self.assertEqual(cv.golden_path(pd).name, "c6.golden.txt")
        self.assertEqual(cv.golden_path(pd, "44100").name, "c6.sr44100.golden.txt")
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "a.pd"
            p.write_text("")
            (Path(d) / "a.golden.txt").write_text("[@ 0.000] print: 1\n")
            self.assertEqual(cv.read_golden(p), ["[@ 0.000] print: 1"])
            self.assertIsNone(cv.read_golden(p, "44100"), "a sample-rate row never falls back")


class SuiteRows(unittest.TestCase):
    """hvcc's tests/test_control.py vectors are the compliance suite's tests/cases/ctlvec.mk rows, not the leg's."""

    def test_control_vectors_are_suite_rows(self):
        # `--pdlang` runs no upstream row without --only (pdlang's hvcc-mode probes are ctlprobe.mk's rows). Every call
        # of tests/test_control.py but test_select (@unittest.skip upstream: hvcc does not match its own golden) and
        # test_list_store2 (hvcc's own emcc build prints garbage for it, docs/HVCC-SCOPE.md) is a `-hvcc` row of
        # ctlvec.mk, its patch vendored as tests/patches/ctlvec/ctlvec-<hvcc's patch>: a run vector (and the
        # expect-warning test_empty_message, which both compile) against its hvcc golden, an expect-error vector a
        # `refused` row (or `warned`: test_tabread_no_args, whose box pdlang drops) with no golden.
        if not cv.TEST_CONTROL_PY.exists():
            self.skipTest("hvcc checkout not present")
        calls = [c for c in cv.parse_test_control()
                 if not c.skipped and c.method != "test_list_store2"]
        self.assertEqual(len(calls), 106)
        suite = Path(__file__).resolve().parent.parent
        rows = (suite / "cases" / "ctlvec.mk").read_text()
        for c in calls:
            stem = "ctlvec-" + Path(c.pd).stem
            self.assertTrue((suite / "patches" / "ctlvec" / f"{stem}.pd").exists(), c.method)
            if c.kind == "expect_error":
                self.assertRegex(rows, rf"\n{re.escape(stem)}-hvcc:\n\t(refused|warned) ", c.method)
            else:
                # A vector hvcc renders longer than the suite's FRAMES takes the golden's -f<N> qualifier.
                self.assertRegex(rows, rf"\n{re.escape(stem)}-hvcc: golden/hvcc(-f\d+)?/{re.escape(stem)}\.out\n",
                                 c.method)
        self.assertTrue(any(c.skipped for c in cv.parse_test_control() if c.method == "test_select"))

    def test_signal_cyclone_vectors_are_suite_rows(self):
        # hvcc's tests/test_signal_cyclone.py (tests/test_control.py's base): 14 calls, test_bit_shift @skip upstream;
        # every other one a run call of 1 block of 1024 (the sinx / cosx / tanx families 2), each a `-hvcc` row of the
        # compliance suite's tests/cases/hvcyclone.mk vs its hvcc golden, its patch vendored as
        # tests/patches/hvcyclone/hvcyclone-<hvcc's patch>, all within the suite's FRAMES.
        test_py = cv.TESTS / "test_signal_cyclone.py"
        if not test_py.exists():
            self.skipTest("hvcc checkout not present")
        calls = {c.method: c for c in cv.parse_test_control(test_py)}
        self.assertEqual(len(calls), 14)
        self.assertTrue(calls["test_bit_shift"].skipped)
        two = {"test_sinx_asin_sinh_asinh", "test_cosx_acos_cosh_acosh", "test_tanx_atan_tanh_atanh"}
        suite = Path(__file__).resolve().parent.parent
        rows = (suite / "cases" / "hvcyclone.mk").read_text()
        run = [c for c in calls.values() if not c.skipped]
        self.assertEqual(len(run), 13)
        for c in run:
            self.assertEqual((c.kind, c.num_iterations), ("run", 2 if c.method in two else 1), c.method)
            stem = f"hvcyclone-{c.pd[:-3]}"
            self.assertTrue((suite / "patches" / "hvcyclone" / f"{stem}.pd").exists(), c.method)
            self.assertIn(f"\n{stem}-hvcc: golden/hvcc/{stem}.out\n", rows, c.method)

    def test_expr_vectors_are_suite_rows(self):
        # hvcc's control expr and expr~ test files are no suites here (control_expr, signal_expr): each method of
        # tests/test_signal_expr.py that hvcc runs (48: test_var_types is @unittest.skip, test_complex_expr2
        # commented out) is a `-hvcc` row of the compliance suite's tests/cases/sigexpr.mk, its patch vendored as
        # tests/patches/sigexpr/sigexpr-<hvcc's patch>.
        test_py = cv.TESTS / "test_signal_expr.py"
        if not test_py.exists():
            self.skipTest("hvcc checkout not present")
        calls = [c for c in cv.parse_test_control(test_py) if c.kind == "run" and not c.skipped]
        self.assertEqual(len(calls), 48)
        suite = Path(__file__).resolve().parent.parent
        rows = (suite / "cases" / "sigexpr.mk").read_text()
        for c in calls:
            stem = "sigexpr-" + Path(c.pd).stem
            self.assertIn(f"\n{stem}-hvcc: golden/hvcc/{stem}.out\n", rows, c.method)
            self.assertTrue((suite / "patches" / "sigexpr" / f"{stem}.pd").exists(), c.method)


class AdcInput(unittest.TestCase):
    """param_vectors.py's ONE shared input and its `in` lines."""

    def test_input_values_exact_and_shaped(self):
        import struct
        import param_vectors as pv
        left, right = pv.adc_input_values()
        self.assertEqual(len(left), pv.ADC_N)
        self.assertEqual((left[0], left[128], left[255], left[256], left[512], left[514]), (-1.0, 0.0, 127 / 128, 0.25,
                                                                                             1.0, -1.0))
        self.assertEqual(struct.pack("<f", left[513]), struct.pack("<f", -0.0))
        self.assertEqual((right[0], right[300], right[301]), (0.5, 1.0, -0.125))
        for v in left + right:  # every value is exact in binary32
            self.assertEqual(struct.unpack("<f", struct.pack("<f", v))[0], v)

    def test_in_lines_only_before_process_and_byte_exact(self):
        import struct
        import param_vectors as pv
        with tempfile.TemporaryDirectory() as d:
            data = pv.write_adc_input(Path(d)).read_bytes()
        ev = pv.add_input(b"process 3\nsend 0a 0 1\nprocess 70\n", data).decode().splitlines()
        self.assertEqual(ev[0], "in 0 bf800000 bf7e0000 bf7c0000")
        self.assertTrue(ev[1].startswith("in 1 3f000000 "))
        self.assertEqual(ev[2], "process 3")
        self.assertEqual(ev[3], "send 0a 0 1")
        self.assertEqual([len(x.split()) - 2 for x in ev[4:8]], [64, 6, 64, 6])  # 70 = 64 + 6 per channel
        self.assertEqual(ev[4].split()[2], f"{struct.unpack('<I', data[12:16])[0]:08x}")
        self.assertEqual(ev[8], "process 70")

    def test_has_adc(self):
        import param_vectors as pv
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "a.pd"
            p.write_text("#N canvas 0 0 1 1 10;\n#X obj 0 0 adc~ 2;\n#X obj 1 1 dac~;\n")
            self.assertTrue(pv.has_adc(p))
            p.write_text("#N canvas 0 0 1 1 10;\n#X text 0 0 adc~;\n#X obj 1 1 dac~;\n")
            self.assertFalse(pv.has_adc(p))


if __name__ == "__main__":
    unittest.main(verbosity=2)
