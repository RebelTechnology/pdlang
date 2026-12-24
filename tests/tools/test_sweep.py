#!/usr/bin/env python3
"""Self-test of tests/tools/sweep.py's pure checks (the ARM vfma rules, expect=error, the reports).

Runs anywhere python3 can import sweep.py (the container, via `ci/run.sh quick`):
    python3 tests/tools/test_sweep.py -v
Feeds the ARM vfma check synthetic `.ll` / objdump text -- a constant-folded fma must
PASS, a missing vfma on a non-constant fma must FAIL -- and checks the corpus parser's
`expect=error[:/REGEX/]` marker, the SNR bar on a planted row (SnrBar: sweep_row with fake renders), the
mono-hvcc channel layout, the NON-gating `# inexact rows` report, and the ARM `.f64` count (on a real object
when llc, llvm-objdump and arm-none-eabi-ld are there). No pdlang binary, no oracle.
"""
import math
import os
import shutil
import struct
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import sweep as S  # noqa: E402

# the o5_negzero_fanin shape (outfix): one all-constant fma, which the ARM
# backend folds to a constant -> 0 vfma.f32 in the object.
LL_FOLDED = """
declare float @llvm.fma.f32(float, float, float) #0
define void @pdlang_render(ptr %out) {
entry:
  %fma = call float @llvm.fma.f32(float 0.000000e+00, float -1.000000e+00, float -0.000000e+00)
  %dac_l = fadd float %fma, 0.000000e+00
  ret void
}
"""
# a real fma on SSA values (a signal-rate operand) plus a hex-constant folded one
LL_REAL = """
  %fma = call float @llvm.fma.f32(float %x, float -1.000000e+00, float %acc)
  %fma2 = call float @llvm.fma.f32(float 0x7FF0000000000000, float 2.0, float 1.5e+00)
"""
DIS_NONE = """
00000000 <pdlang_render>:
       0: ee30 0a00     vadd.f32        s0, s0, s0
       4: 4770          bx      lr
"""
DIS_ONE = DIS_NONE + "       8: eea0 0a01     vfma.f32        s0, s0, s2\n"
DIS_TWO = DIS_ONE + "       c: eea0 0a01     vfma.f32        s0, s0, s2\n"


class ArmFmaCheck(unittest.TestCase):
    def test_folded_constant_fma_passes(self):
        vf, ir, cf, err = S.arm_fma_check(LL_FOLDED, DIS_NONE)
        self.assertEqual((vf, ir, cf, err), (0, 1, 1, None))

    def test_vfma_count_differs_from_ir_fma_count(self):
        # a plain vfma == IR fma rule would FAIL this correct row
        self.assertNotEqual(DIS_NONE.count("vfma.f32"), LL_FOLDED.count("call float @llvm.fma.f32("))

    def test_missing_vfma_on_nonconstant_fma_fails(self):
        vf, ir, cf, err = S.arm_fma_check(LL_REAL, DIS_NONE)
        self.assertEqual((vf, ir, cf), (0, 2, 1))
        self.assertIsNotNone(err)
        self.assertIn("vfma.f32 0 != IR fma 2 - 1 all-constant", err)

    def test_nonconstant_fma_with_its_vfma_passes(self):
        self.assertIsNone(S.arm_fma_check(LL_REAL, DIS_ONE)[3])

    def test_extra_vfma_fails(self):
        # the folded fma must NOT be emitted: one too many vfma is a mismatch too
        self.assertIsNotNone(S.arm_fma_check(LL_REAL, DIS_TWO)[3])
        self.assertIsNotNone(S.arm_fma_check(LL_FOLDED, DIS_ONE)[3])

    def test_one_ssa_operand_is_not_constant(self):
        for ops in ("float %a, float 1.0, float 2.0", "float 1.0, float %b, float 2.0",
                    "float 1.0, float 2.0, float %c"):
            ll = f"  %f = call float @llvm.fma.f32({ops})\n"
            self.assertEqual(S.ir_fma_counts(ll), (1, 0), ops)
            self.assertIsNotNone(S.arm_fma_check(ll, DIS_NONE)[3], ops)

    def test_declaration_is_not_a_call(self):
        self.assertEqual(S.ir_fma_counts("declare float @llvm.fma.f32(float, float, float) #0\n"), (0, 0))


F32_LL = ('target triple = "thumbv7em-none-eabihf"\n'
          "define float @g(float %a, float %b) {\n  %s = fadd float %a, %b\n  ret float %s\n}\n")
F64_LL = ('target triple = "thumbv7em-none-eabihf"\n'
          "define double @f(double %a, double %b) {\n  %s = fadd double %a, %b\n  ret double %s\n}\n")
HAVE_ARM_LD = all(shutil.which(t) for t in ("llc", "llvm-objdump")) and \
    os.path.isfile(os.path.join(os.environ.get("ARM_GNU_BIN", "/nonexistent"), "arm-none-eabi-ld"))


class ArmF64Count(unittest.TestCase):
    """The `.f64` bar: no double-precision instruction in an ARM object, whatever its build attributes say."""

    def test_text(self):
        self.assertEqual(S.arm_f64_count(DIS_TWO), 0)
        self.assertEqual(S.arm_f64_count(DIS_NONE + "       8: ee30 0b01     vadd.f64        d0, d0, d1\n"), 1)
        self.assertEqual(S.arm_f64_count(DIS_NONE + "       8: ee30 0b01     <unknown>\n"), 1)

    @unittest.skipUnless(HAVE_ARM_LD, "llc / llvm-objdump / $ARM_GNU_BIN/arm-none-eabi-ld missing (the pdlang-ci image)")
    def test_object_merged_for_two_cpus(self):
        # A Cortex-M4F object `ld -r`-merged with a Cortex-M7 one holding a vadd.f64: the merged attributes make
        # llvm-objdump print every FP instruction as `<unknown>`, so a `.f64` count of its plain disassembly is 0.
        with tempfile.TemporaryDirectory() as d:
            objs = []
            for name, ll, cpu in (("a", F32_LL, "cortex-m4"), ("d", F64_LL, "cortex-m7")):
                Path(d, name + ".ll").write_text(ll)
                c = S.sh(["llc", "-mtriple=thumbv7em-none-eabihf", f"-mcpu={cpu}", "-O2", "-filetype=obj",
                          "-o", str(Path(d, name + ".o")), str(Path(d, name + ".ll"))])
                self.assertEqual(c.returncode, 0, c.stderr)
                objs.append(str(Path(d, name + ".o")))
            ad = Path(d, "ad.o")
            ld = S.sh([os.path.join(os.environ["ARM_GNU_BIN"], "arm-none-eabi-ld"), "-r", "-o", str(ad)] + objs)
            self.assertEqual(ld.returncode, 0, ld.stderr)
            self.assertEqual(S.sh(["llvm-objdump", "-d", str(ad)]).stdout.count(".f64"), 0)  # the plain count's blind spot
            dis = S.arm_disassemble(ad)
            self.assertEqual(dis.returncode, 0, dis.stderr)
            self.assertIn("vadd.f64", dis.stdout)
            self.assertEqual(S.arm_f64_count(dis.stdout), 1)
            single = S.arm_disassemble(objs[0])  # the Cortex-M4F object alone: single precision only
            self.assertIn("vadd.f32", single.stdout)
            self.assertEqual(S.arm_f64_count(single.stdout), 0)


class ExpectErrorParser(unittest.TestCase):
    def parse(self, text):
        with tempfile.TemporaryDirectory() as td:
            c = Path(td) / "c.txt"
            c.write_text(text)
            return S.parse_corpus(c, Path(td) / "anchors")

    def test_plain_marker(self):
        (e,) = self.parse("tests/corpus/x.pd expect=error\n")
        self.assertTrue(e["expect_error"])
        self.assertIsNone(e["error_regex"])
        self.assertNotIn("error", e)

    def test_regex_with_spaces_and_name(self):
        (e,) = self.parse("tests/corpus/x.pd as nm expect=error:/no delwrite~ writes it/\n")
        self.assertEqual(e["name"], "nm")
        self.assertEqual(e["error_regex"], "no delwrite~ writes it")
        self.assertTrue(e["pd"].endswith("tests/corpus/x.pd"))

    def test_bad_regex_is_a_failing_row(self):
        (e,) = self.parse("tests/corpus/x.pd expect=error:/a(/\n")
        self.assertIn("bad expect=error regex", e["error"])

    def test_geom_on_error_row_is_rejected(self):
        (e,) = self.parse("tests/corpus/x.pd @geom 44100:37:300 expect=error\n")
        self.assertIn("take no @geom", e["error"])

    def test_unknown_marker_still_rejected(self):
        (e,) = self.parse("tests/corpus/x.pd expect=boom\n")
        self.assertIn("unknown marker", e["error"])

    def test_expect_fail_is_an_unknown_marker(self):
        (e,) = self.parse("tests/corpus/x.pd expect=fail\n")
        self.assertIn("unknown marker", e["error"])


class CorpusEnvPath(unittest.TestCase):
    """A corpus path's leading `$NAME/` / `${NAME}/` is read from the environment."""

    def parse(self, text, env):
        with tempfile.TemporaryDirectory() as td:
            c = Path(td) / "c.txt"
            c.write_text(text)
            with mock.patch.dict(os.environ, env):
                for k in [k for k in os.environ if k.startswith("PDTEST_") and k not in env]:
                    del os.environ[k]
                return S.parse_corpus(c, Path(td) / "anchors")

    def test_set_variable_is_expanded(self):
        (e,) = self.parse("$PDTEST_SRC/tests/a.pd as nm @geom 44100:37:300\n", {"PDTEST_SRC": "/x/src"})
        self.assertEqual((e["name"], e["pd"], e["geoms"]), ("nm", "/x/src/tests/a.pd", [(44100, 37, 300)]))
        self.assertNotIn("error", e)

    def test_braced_form_and_default_name(self):
        (e,) = self.parse("${PDTEST_SRC}/tests/b.pd\n", {"PDTEST_SRC": "/x/src/"})
        self.assertEqual((e["name"], e["pd"]), ("b", "/x/src/tests/b.pd"))

    def test_unset_variable_is_a_failing_row_naming_it(self):
        (e,) = self.parse("$PDTEST_SRC/tests/a.pd as nm\n", {})
        self.assertEqual((e["name"], e["pd"]), ("nm", None))
        self.assertIn("$PDTEST_SRC is not set", e["error"])

    def test_unset_braced_variable_names_it(self):
        (e,) = self.parse("${PDTEST_SRC}/tests/b.pd\n", {})
        self.assertEqual(e["name"], "b")
        self.assertIn("$PDTEST_SRC is not set", e["error"])

    def test_dollar_inside_a_path_is_not_expanded(self):
        (e,) = self.parse("tests/corpus/$PDTEST_SRC/c.pd\n", {"PDTEST_SRC": "/x/src"})
        self.assertTrue(e["pd"].endswith("tests/corpus/$PDTEST_SRC/c.pd"), e["pd"])


class SnrBar(unittest.TestCase):
    """The sweep's SNR bar on one planted row, run through sweep_row with fakes for hvcc, pdlang and the
    toolchain: hvcc's render is the oracle below, the native candidates render the given samples, and the wasm
    and ARM emits refuse (rc 15), so the native columns are the only ones scored. A candidate 0.1 % louder than
    its oracle (60 dB, a near miss) must fail the bar; the candidate equal to it (the identity control) must not."""
    SR, BS, BLOCKS = 48000, 64, 8
    BIN = "/fake/pdlang"
    REFUSED = "emit rc=15"

    def oracle(self, gain=1.0):
        """[bs L][bs R] per block, as the shims write; every value float32 so that equal means bit-equal."""
        out = []
        for b in range(self.BLOCKS):
            blk = [struct.unpack("<f", struct.pack("<f", gain * math.sin(2 * math.pi * 441 * (b * self.BS + i) / self.SR)))[0]
                   for i in range(self.BS)]
            out += blk + blk
        return out

    def run_row(self, cand):
        def fake_sh(cmd, **kw):
            done = subprocess.CompletedProcess(cmd, 0, "", "")
            if cmd[0] == self.BIN:
                if cmd[1] not in ("render-emit-mul", "render-emit-ctx"):
                    return subprocess.CompletedProcess(cmd, 15, "", "error: refused (fake)")
                Path(cmd[3]).write_bytes(b"")
                Path(cmd[4]).write_text("")
                return done
            if cmd[0] == "gcc":
                return done
            if Path(cmd[0]).name in ("natM", "natC"):  # the linked candidate: writes its render
                Path(cmd[1]).write_bytes(struct.pack(f"<{len(cand)}f", *cand))
                return done
            raise AssertionError(f"unexpected command {cmd}")

        facts = {"fma_calls": 0, "analysis": (0, "ok"), "seeds": []}
        with tempfile.TemporaryDirectory() as td:
            pd = Path(td) / "p.pd"
            pd.write_text("#N canvas 0 0 100 100 12;\n")
            with mock.patch.object(S, "sh", fake_sh), mock.patch.object(S, "gen_facts", lambda *a: facts), \
                    mock.patch.object(S.H, "render_n", lambda *a, **k: [self.oracle()]):
                return S.sweep_row({"name": "planted", "pd": str(pd)}, self.BIN, Path(td) / "rows", 1, 1, False,
                                   (self.SR, self.BS, self.BLOCKS))

    def bar_errors(self, r):
        return [e for e in r["errors"] if "dB vs native hvcc <" in e]

    def test_identity_control_passes_the_bar(self):
        r = self.run_row(self.oracle())
        self.assertEqual((r["natM"], r["natC"]), ("inf", "inf"))
        self.assertEqual(self.bar_errors(r), [])
        self.assertTrue(all(self.REFUSED in e for e in r["errors"]), r["errors"])  # only the fake refusals

    def test_planted_negative_fails_the_bar(self):
        r = self.run_row(self.oracle(gain=1.001))
        self.assertEqual([e.split(":")[0] for e in self.bar_errors(r)], ["natM", "natC"], r["errors"])
        for mode in ("natM", "natC"):
            self.assertTrue(55.0 < float(r[mode]) < 90.0, r[mode])  # a near miss, not a broken render
        self.assertTrue(all(self.REFUSED in e for e in r["errors"] if e not in self.bar_errors(r)), r["errors"])


class MonoLayout(unittest.TestCase):
    """A 1-channel hvcc render vs pdlang's fixed [bs L][bs R] per block."""
    BS, BLOCKS = 4, 3

    def mono_hv(self):
        return [0.25 * (i + 1) for i in range(self.BS * self.BLOCKS)]

    def pdlang(self, hv, right):
        c = []
        for b in range(self.BLOCKS):
            c += hv[b * self.BS:(b + 1) * self.BS] + [right(b, i) for i in range(self.BS)]
        return c

    def check(self, hv, c):
        """the sweep's per-mode scoring: (SNR vs hvcc, extra-channel count, row error)"""
        fit, xnz = S.fit_to_oracle(len(hv), c, self.BS, self.BLOCKS)
        return S.H.snr_cluster([hv], fit), xnz, S.extra_channel_error("natM", xnz)

    def test_channel_count(self):
        self.assertEqual(S.oracle_channels(12, self.BS, self.BLOCKS), 1)
        self.assertEqual(S.oracle_channels(24, self.BS, self.BLOCKS), 2)
        self.assertIsNone(S.oracle_channels(13, self.BS, self.BLOCKS))

    def test_matching_mono_passes(self):
        hv = self.mono_hv()
        snr, xnz, err = self.check(hv, self.pdlang(hv, lambda b, i: 0.0))
        self.assertEqual((snr, xnz, err), (float("inf"), 0, None))

    def test_nonzero_right_channel_fails(self):
        hv = self.mono_hv()
        snr, xnz, err = self.check(hv, self.pdlang(hv, lambda b, i: 1e-30 if (b, i) == (2, 3) else 0.0))
        self.assertEqual((snr, xnz), (float("inf"), 1))  # left channel exact, the row still fails
        self.assertIn("extra (right) channel are not +0.0", err)

    def test_negzero_right_channel_fails(self):
        hv = self.mono_hv()
        snr, xnz, err = self.check(hv, self.pdlang(hv, lambda b, i: -0.0))
        self.assertEqual(xnz, self.BS * self.BLOCKS)  # -0.0 == 0.0 numerically, but not +0.0 bits
        self.assertIsNotNone(err)

    def test_wrong_left_channel_is_scored(self):
        hv = self.mono_hv()
        snr, xnz, _ = self.check(hv, self.pdlang([x + 0.5 for x in hv], lambda b, i: 0.0))
        self.assertLess(snr, S.BAR_DB)
        self.assertEqual(xnz, 0)

    def test_stereo_candidate_untouched(self):
        # a 2-channel hvcc render: the candidate is scored as before (identity), xnz 0
        hv2 = [float(i) for i in range(2 * self.BS * self.BLOCKS)]
        fit, xnz = S.fit_to_oracle(len(hv2), hv2, self.BS, self.BLOCKS)
        self.assertIs(fit, hv2)
        self.assertEqual(xnz, 0)

    def test_length_mismatch_falls_through(self):
        hv = self.mono_hv()
        c = hv[:5]
        fit, xnz = S.fit_to_oracle(len(hv), c, self.BS, self.BLOCKS)
        self.assertIs(fit, c)
        with self.assertRaises(ValueError):  # the sweep's GEOMETRY error, as before
            S.H.snr_cluster([hv], fit)


class InexactReport(unittest.TestCase):
    """The NON-gating `# inexact rows` block + `inexact=N`."""

    @staticmethod
    def row(name, errors=(), **counts):
        r = {"anchor": name, "errors": list(errors), "natM": "inf", "natC": "inf", "wasmM": "inf", "wasmC": "inf",
             "natM_diff_nat": 0, "natC_diff_nat": 0, "wasmM_diff_em": 0, "wasmM_diff_nat": 0,
             "wasmC_diff_em": 0, "wasmC_diff_nat": 0, "em_vs_nat_diff": 0}
        r.update(counts)
        return r

    def test_exact_row_not_listed(self):
        r = self.row("exact")
        self.assertEqual(S.inexact_counts(r), [])
        self.assertEqual(S.inexact_rows([r]), [])
        lines = S.inexact_lines([r])
        self.assertIn("# inexact rows", lines[1])
        self.assertTrue(lines[1].endswith(": 0"))
        self.assertEqual(len(lines), 2)  # header only

    def test_passing_row_with_dN5_listed(self):
        r = self.row("drift", wasmM_diff_nat=5, natM="91.20")
        self.assertEqual(S.inexact_counts(r), [("wasmM.dN", 5)])
        lines = S.inexact_lines([self.row("exact"), r])
        self.assertTrue(lines[1].endswith(": 1"))
        self.assertEqual(len(lines), 3)
        self.assertTrue(lines[2].startswith("drift"))
        self.assertIn("wasmM.dN=5", lines[2])
        self.assertIn("natM=91.20", lines[2])

    def test_native_and_mono_counts_listed(self):
        r = self.row("n", natC_diff_nat=7, natM_xnz=0, wasmC_xnz=0)
        self.assertEqual(S.inexact_counts(r), [("natC.dN", 7)])
        r2 = self.row("m", natM_xnz=3)  # (a passing row cannot have xnz > 0; the report would show it)
        self.assertEqual(S.inexact_counts(r2), [("natM.xnz", 3)])

    def test_failing_row_not_double_reported(self):
        r = self.row("bad", errors=["natM: 12.00 dB vs native hvcc < 90.0"], natM_diff_nat=900, wasmM_diff_em=900)
        self.assertEqual(S.inexact_counts(r), [])
        self.assertEqual(S.inexact_rows([r]), [])

    def test_expect_error_and_hvcc_internal_not_listed(self):
        self.assertEqual(S.inexact_counts({"anchor": "e", "errors": [], "expect_error": True}), [])
        self.assertEqual(S.inexact_counts(self.row("hv", em_vs_nat_diff=40)), [])  # hvcc vs hvcc, not pdlang

    def test_missing_keys_and_non_int_are_ignored(self):
        self.assertEqual(S.inexact_counts({"anchor": "x", "errors": [], "wasmM_diff_em": "-"}), [])

    def test_report_does_not_change_verdict(self):
        # expectation verdict / exit rule read only r["errors"]; the report must not touch them
        r = self.row("drift", wasmC_diff_em=5)
        before = list(r["errors"])
        S.inexact_lines([r])
        self.assertEqual(r["errors"], before)


def _hv_cpp(body, outside=""):
    """A minimal Heavy_heavy.cpp around a signal section (hvcc's generated layout)."""
    return ("Heavy_heavy::Heavy_heavy(double sampleRate) {\n" + outside + "}\n"
            "int Heavy_heavy::process(float **inputBuffers, float **outputBuffers, int n) {\n"
            "      for (int n = 0; n < n4; n += HV_N_SIMD) {\n"
            "        __hv_zero_f(VOf(O0));\n        __hv_zero_f(VOf(O1));\n"
            "        // process all signal functions\n"
            + "".join("        " + line + "\n" for line in body.strip().splitlines())
            + "        // save output vars to output buffer\n"
            "        __hv_store_f(outputBuffers[0]+n, VIf(O0));\n      }\n}\n")


OSC = """__hv_phasor_k_f(&sPhasor_{p}, VOf(Bf0));
__hv_var_k_f(VOf(Bf1), 0.5f, 0.5f, 0.5f, 0.5f, 0.5f, 0.5f, 0.5f, 0.5f);
__hv_mul_f(VIf(Bf0), VIf(Bf1), VOf(Bf1));
__hv_var_k_f(VOf(Bf4), -0.166666666666667f, -0.166666666666667f, 1e-05f, 0.5f, 0.5f, 0.5f, 0.5f, 0.5f);
__hv_fma_f(VIf(Bf0), VIf(Bf4), VIf(Bf1), VOf(Bf1));
__hv_fma_f(VIf(Bf0), VIf(Bf4), VIf(Bf1), VOf(Bf1));
"""
INIT = "  numBytes += sPhasor_k_init(&sPhasor_a, 220.7f, sampleRate);\n" \
       "  numBytes += sPhasor_k_init(&sPhasor_b, 331.3f, sampleRate);\n" \
       "  numBytes += sVarf_init(&sVarf_x, 0.0f, 0.0f, false);\n"
LIVE_TAIL = OSC.format(p="b") + "__hv_add_f(VIf(Bf1), VIf(O0), VOf(O0));\n"


class DeadChainRule(unittest.TestCase):
    """hvcc's dead signal chains are left out of the fma comparison."""

    def test_throw_or_send_without_reader_is_dead(self):  # tc10 / s~ without r~
        cpp = _hv_cpp(OSC.format(p="a") + "__hv_varwrite_f(&sVarf_x, VIf(Bf1));\n" + LIVE_TAIL, INIT)
        self.assertEqual(S.hvcc_dead_fmas(cpp), (2, "ok"))

    def test_unconnected_chain_is_dead(self):  # osc~ whose consumer hvcc pruned
        self.assertEqual(S.hvcc_dead_fmas(_hv_cpp(OSC.format(p="a") + LIVE_TAIL, INIT)), (2, "ok"))

    def test_send_with_reader_is_live(self):  # s~ -> r~ -> dac~: the varwrite feeds a varread
        body = (OSC.format(p="a") + "__hv_varwrite_f(&sVarf_x, VIf(Bf1));\n" + LIVE_TAIL
                + "__hv_varread_f(&sVarf_x, VOf(Bf2));\n__hv_add_f(VIf(Bf2), VIf(O1), VOf(O1));\n")
        self.assertEqual(S.hvcc_dead_fmas(_hv_cpp(body, INIT)), (0, "ok"))

    def test_read_earlier_in_the_loop_is_live(self):  # a feedback read BEFORE the write
        body = ("__hv_varread_f(&sVarf_x, VOf(Bf3));\n__hv_add_f(VIf(Bf3), VIf(O1), VOf(O1));\n"
                + OSC.format(p="a") + "__hv_varwrite_f(&sVarf_x, VIf(Bf1));\n" + LIVE_TAIL)
        self.assertEqual(S.hvcc_dead_fmas(_hv_cpp(body, INIT)), (0, "ok"))

    def test_state_used_outside_process_is_a_root(self):
        body = OSC.format(p="a") + "__hv_varwrite_f(&sVarf_x, VIf(Bf1));\n" + LIVE_TAIL
        outside = INIT + "  cSnapshot_read(&Context(_c)->sVarf_x, m);\n"
        self.assertEqual(S.hvcc_dead_fmas(_hv_cpp(body, outside)), (0, "ok"))

    def test_all_live_patch_is_unchanged(self):
        self.assertEqual(S.hvcc_dead_fmas(_hv_cpp(LIVE_TAIL, INIT)), (0, "ok"))

    def test_fallbacks_never_reduce_the_count(self):
        dead_body = OSC.format(p="a") + LIVE_TAIL
        for body in (dead_body + "if (x) { y(); }\n",                      # not a __hv_ call
                     dead_body + "__hv_foo_f(VIf(Bf1), n + 1);\n",         # unknown argument
                     "__hv_add_f(VIf(Bf3), VIf(O0), VOf(O0));\n" + dead_body):  # Bf3 read before written
            dead, why = S.hvcc_dead_fmas(_hv_cpp(body, INIT))
            self.assertEqual(dead, 0, body)
            self.assertTrue(why.startswith("fallback"), why)
        self.assertEqual(S.hvcc_dead_fmas("no signal section here"), (0, "fallback: no signal section"))

    def test_fallback_status_is_free_of_hvcc_random_ids(self):
        # two builds of one patch name hvcc's objects differently; the stored status must not differ
        # (and number its buffers differently: fa03_snap_read had VIf(Bf2) in one build, VIf(Bf3) in another)
        tails = [OSC.format(p="a") + LIVE_TAIL + f"__hv_sample_f(this, &sSample_{i}, VIf(Bf{b}), &sSample_{i}_sendMessage);\n"
                 for i, b in (("YnCnM9qp", 2), ("R5vUOmzL", 3))]
        whys = [S.hvcc_dead_fmas(_hv_cpp(t, INIT))[1] for t in tails]
        self.assertEqual(whys[0], whys[1])
        self.assertEqual(whys[0], "fallback: unparsed argument 'this' in '__hv_sample_f'")
        dead, why = S.hvcc_dead_fmas(_hv_cpp(OSC.format(p="a") + LIVE_TAIL + "if (x) { y(&sVarf_abcdefgh); }\n", INIT))
        self.assertEqual(why, "fallback: unparsed statement 'if '")
        self.assertEqual(S.hvcc_name_free("__hv_fma_f(VIf(Bf1), &cRandom_ynGG1IpS)"), "__hv_fma_f(VIf(Bf1), &cRandom_<id>)")
        self.assertEqual(S.hvcc_name_free("__hv_sample_f(this, VIf(Bf4))"), "__hv_sample_f(this, VIf(Bf4))")
        self.assertEqual(S.hvcc_name_free("&sSample_YO5KN7x0_sendMessage"), "&sSample_<id>_sendMessage")
        self.assertEqual(S.hvcc_name_free("__hv_varwrite_f(VIf(Bf1), &sVarf_abcdefgh)"), "__hv_varwrite_f(VIf(Bf1), &sVarf_<id>)")

    def test_fma_count_bounds(self):
        self.assertIsNone(S.fma_count_error("native mul", 4, 4, 0))
        self.assertEqual(S.fma_count_error("native mul", 2, 4, 0), "native mul: llvm.fma.f32 2 != hvcc __hv_fma_f 4")
        self.assertIsNotNone(S.fma_count_error("native mul", 5, 4, 0))
        for n in (2, 3, 4):  # tc10 (pdlang drops the dead chain) .. k3 (pdlang keeps it)
            self.assertIsNone(S.fma_count_error("native mul", n, 4, 2), n)
        for n in (0, 1, 5):  # a missing LIVE fma, or an fma hvcc never emitted, still fails
            self.assertIn("outside hvcc __hv_fma_f [live 2, all 4]", S.fma_count_error("native mul", n, 4, 2))

    def test_report_block(self):
        rows = [{"anchor": "tc10", "errors": [], "hvfma": 4, "hvfma_live": 2, "hvfma_dead": 2, "hvfma_rule": "ok",
                 "natM_fma": 2},
                {"anchor": "plain", "errors": [], "hvfma": 2, "hvfma_rule": "ok"},
                {"anchor": "odd", "errors": [], "hvfma": 4, "hvfma_rule": "fallback: unparsed statement 'x'"}]
        lines = S.deadfma_lines(rows)
        self.assertTrue(lines[1].endswith(": 1"))
        self.assertIn("fell back to the plain equality on 1 row(s)", lines[1])
        self.assertIn("hvfma_all=4 dead=2 live=2 pdlang n/w/a=2|-", lines[2])
        self.assertIn("fallback: unparsed statement", lines[3])


class NonFiniteRule(unittest.TestCase):
    """Renders with +-inf / NaN samples."""
    INF, NAN = float("inf"), float("nan")

    @staticmethod
    def f32(bits):
        return struct.unpack("<f", struct.pack("<I", bits))[0]

    def test_identical_with_inf_and_nan_pass(self):
        a = [0.5, self.INF, -self.INF, self.NAN, 0.25, 0.0]
        s, bad, nanpay = S.snr_x(a, list(a))
        self.assertEqual((s, bad, nanpay), (self.INF, 0, 0))
        self.assertEqual(S.snr_cluster_x([a, a], list(a)), (self.INF, 0))
        self.assertEqual(S.intra_cluster_min_snr_x([a, list(a), list(a)]), (self.INF, 3))
        # harness.py's plain helpers get both wrong: the cluster says -inf, the intra says inf
        self.assertEqual(S.H.snr_cluster([a], list(a)), float("-inf"))

    def test_differing_inf_position_fails(self):
        a = [0.5, self.INF, 0.25, 0.75]
        b = [0.5, 0.25, self.INF, 0.75]  # the inf moved by one sample
        s, bad, _ = S.snr_x(a, b)
        self.assertEqual((s, bad), (float("-inf"), 2))
        self.assertFalse(S.passes(S.snr_cluster_x([a], b)[0]))
        self.assertEqual(S.snr_cluster_x([a], b)[1], 2)
        self.assertFalse(S.passes(S.intra_cluster_min_snr_x([a, b])[0]))
        self.assertEqual(S.H.intra_cluster_min_snr([a, b])[0], self.INF)  # the old silent pass

    def test_inf_vs_finite_inf_sign_and_inf_vs_nan_fail(self):
        a = [0.5, self.INF, 0.25]
        for c in ([0.5, 1.0, 0.25], [0.5, -self.INF, 0.25], [0.5, self.NAN, 0.25]):
            self.assertEqual(S.snr_x(a, c)[:2], (float("-inf"), 1), c)
            self.assertEqual(S.snr_x(c, a)[:2], (float("-inf"), 1), c)  # either side non-finite
        self.assertEqual(S.nonfinite_error("natM", 1)[:5], "natM:")
        self.assertIsNone(S.nonfinite_error("natM", 0))

    def test_nan_payload_rule(self):
        qnan, neg_default = self.f32(0x7fc00000), self.f32(0xffc00000)
        a = [0.5, qnan, 0.25]
        s, bad, nanpay = S.snr_x(a, [0.5, neg_default, 0.25])
        self.assertEqual((s, bad, nanpay), (self.INF, 0, 1))  # NaN matches NaN, payload difference counted

    def test_finite_rest_keeps_snr(self):
        a = [0.5, self.INF, 0.25, 0.75]
        b = [0.5, self.INF, 0.25, 0.7501]
        s, bad, _ = S.snr_x(a, b)
        self.assertEqual(bad, 0)
        self.assertEqual(s, S.H.snr_db([0.5, 0.25, 0.75], [0.5, 0.25, 0.7501]))

    def test_finite_renders_unchanged(self):
        a = [0.1 * i for i in range(50)]
        b = [x + (1e-6 if i % 7 == 0 else 0.0) for i, x in enumerate(a)]
        self.assertEqual(S.snr_x(a, b), (S.H.snr_db(a, b), 0, 0))
        self.assertEqual(S.snr_cluster_x([a, b], b)[0], S.H.snr_cluster([a, b], b))
        self.assertEqual(S.snr_cluster_x([a], b)[0], S.H.snr_cluster([a], b))
        self.assertEqual(S.intra_cluster_min_snr_x([a, b, a]), S.H.intra_cluster_min_snr([a, b, a]))
        z = [0.0] * 5
        self.assertEqual(S.snr_x(z, [0.0, 0.0, 1.0, 0.0, 0.0])[0], float("-inf"))  # silent ref, as before
        self.assertEqual(S.snr_x(z, [0.0, -0.0, 0.0, 0.0, 0.0])[0], self.INF)  # -0.0 == 0.0 finite rule kept
        with self.assertRaises(ValueError):  # length mismatch still raises (GEOMETRY)
            S.snr_x(a, b[:-1])

    def test_nonfinite_count_and_report(self):
        self.assertEqual(S.nonfinite_count([1.0, 3.4e38, 3.4e38, -3.4e38]), 0)  # no f64 overflow of the sum
        self.assertEqual(S.nonfinite_count([self.INF, -self.INF, self.NAN, 1.0]), 3)
        r_inf = {"anchor": "k4", "errors": [], "hv_nonfin": 10, "natM_nonfin": 10}
        r_fin = {"anchor": "f", "errors": [], "hv_nonfin": 0, "natM_nonfin": 0}
        self.assertEqual(S.nonfinite_rows([r_fin, r_inf]), [r_inf])
        lines = S.nonfinite_lines([r_fin, r_inf])
        self.assertTrue(lines[1].endswith(": 1"))
        self.assertIn("hv=10", lines[2])
        self.assertTrue(S.nonfinite_lines([r_fin])[1].endswith(": 0"))
        self.assertEqual(r_inf["errors"], [])  # the report never touches a row's verdict


class ShimDirAndPrintHook(unittest.TestCase):
    """--shim-dir relinks against another shim dir; the four signal shims carry the
    print hook (wasm ones only under -DPDLANG_PRINT_HOOK, which the sweep's wasm link passes)."""

    def test_shim_path_default_and_override(self):
        import os
        old = os.environ.pop("PDLANG_SWEEP_SHIM_DIR", None)
        try:
            self.assertEqual(S.shim_path("pdlang_ctx_shim.c"), S.HARNESS / "pdlang_ctx_shim.c")
            os.environ["PDLANG_SWEEP_SHIM_DIR"] = "/x/y"
            self.assertEqual(S.shim_path("pdlang_ctx_shim.c"), Path("/x/y/pdlang_ctx_shim.c"))
        finally:
            os.environ.pop("PDLANG_SWEEP_SHIM_DIR", None)
            if old is not None:
                os.environ["PDLANG_SWEEP_SHIM_DIR"] = old

    def test_shims_define_hook_and_wasm_link_enables_it(self):
        for nm in ("pdlang_render_shim.c", "pdlang_ctx_shim.c",
                   "pdlang_render_shim_wasm.c", "pdlang_ctx_shim_wasm.c"):
            t = (S.HARNESS / nm).read_text()
            self.assertIn("void pdlang_host_print(void *ctx, const char *label, uint32_t ts,", t, nm)
            self.assertIn("stderr", t, nm)          # never stdout: the wasm shims' stdout is audio
            if nm.endswith("_wasm.c"):
                self.assertIn("#ifdef PDLANG_PRINT_HOOK", t, nm)
        self.assertIn('"-DPDLANG_PRINT_HOOK"', (S.HARNESS / "sweep.py").read_text())


class SegSer(unittest.TestCase):
    """harness.segment_snr_db and sweep's report-only worst-segment SER."""
    N = 48000

    @classmethod
    def setUpClass(cls):
        import math
        cls.math = math
        cls.H = S.H
        cls.L = [0.5 * math.sin(2 * math.pi * 441.0 * i / 48000.0) for i in range(cls.N)]
        cls.R = [0.5 * math.cos(2 * math.pi * 331.0 * i / 48000.0) for i in range(cls.N)]

    def hidden_error(self):
        """Channel 1, segment 20 offset by 3.5e-5: segment SER ~80 dB, global SER ~99.7 dB."""
        cand_r = list(self.R)
        for i in range(20 * 1024, 21 * 1024):
            cand_r[i] += 3.5e-5
        return cand_r

    def test_global_passes_but_worst_segment_is_low(self):
        cand_r = self.hidden_error()
        glob = min(S.snr_x(self.L, self.L)[0], S.snr_x(self.R, cand_r)[0])
        self.assertGreaterEqual(glob, 90.0)
        db, ch, k = self.H.segment_snr_db([self.L, self.R], [list(self.L), cand_r])
        self.assertEqual((ch, k), (1, 20))
        self.assertLess(db, 81.0)
        self.assertGreater(db, 79.0)
        self.assertGreater(glob - db, 15.0)

    def test_identical_and_silent_are_inf(self):
        self.assertEqual(self.H.segment_snr_db([self.L, self.R], [list(self.L), list(self.R)]),
                         (float("inf"), None, None))
        z = [0.0] * 3000
        self.assertEqual(self.H.segment_snr_db([z], [list(z)]), (float("inf"), None, None))
        self.assertEqual(self.H.segment_snr_db([z], [[0.0] * 2999 + [1e-9]])[0], float("-inf"))  # as snr_db

    def test_near_silent_segment_is_skipped_unless_its_error_is_loud(self):
        # a loud first half and a -100 dB tail; pdlang's tail is off by 1e-4 relative (80 dB on its own)
        ref = self.L[:24000] + [1e-5 * x for x in self.L[24000:]]
        cand = list(ref)
        for i in range(40 * 1024, 41 * 1024):
            cand[i] = ref[i] * (1.0 + 1e-4)
        own = self.H.segment_snr_db([ref], [cand], floor=0.0)  # no floor: the tail's own energy
        self.assertEqual(own[2], 40)
        self.assertLess(own[0], 81.0)
        self.assertGreater(self.H.segment_snr_db([ref], [cand])[0], 90.0)  # floored: skipped
        click = list(ref)
        click[40 * 1024 + 7] += 1e-3  # a click in the near-silence still shows
        db, _, k = self.H.segment_snr_db([ref], [click])
        self.assertEqual(k, 40)
        self.assertLess(db, 60.0)

    def test_last_partial_segment_and_mismatch(self):
        ref = self.L[:2100]  # 2 whole segments + 52 samples
        cand = list(ref)
        cand[2099] += 1e-2
        self.assertEqual(self.H.segment_snr_db([ref], [cand])[2], 2)
        with self.assertRaises(ValueError):
            self.H.segment_snr_db([ref], [ref[:-1]])
        with self.assertRaises(ValueError):
            self.H.segment_snr_db([ref, ref], [ref])

    def test_nan_rule_is_c1s(self):
        nan_a = struct.unpack("<f", struct.pack("<I", 0xffc00000))[0]
        nan_b = struct.unpack("<f", struct.pack("<I", 0x7fc00000))[0]
        inf = float("inf")
        ref = list(self.L[:4096])
        cand = list(ref)
        ref[100], cand[100] = nan_a, nan_b      # NaN vs NaN, payloads differ: matched
        ref[2000], cand[2000] = inf, inf        # the same infinity: matched
        self.assertEqual(self.H.segment_snr_db([ref], [cand]), (inf, None, None))
        self.assertEqual(S.snr_x(ref, cand)[0], inf)  # agrees with C1's whole-render rule
        for a, b in ((1.0, nan_b), (inf, -inf), (inf, nan_b), (0.25, inf)):
            c2 = list(cand)
            r2 = list(ref)
            r2[3000], c2[3000] = a, b
            self.assertEqual(self.H.segment_snr_db([r2], [c2]), (float("-inf"), 0, 2), msg=(a, b))
            self.assertEqual(S.snr_x(r2, c2)[0], float("-inf"))

    def test_cluster_uses_the_best_member_and_block_layout(self):
        bs, blocks = 480, 100  # [bs L][bs R] per block, the sweep's layout
        def inter(l, r):
            v = []
            for b in range(blocks):
                v.extend(l[b * bs:(b + 1) * bs])
                v.extend(r[b * bs:(b + 1) * bs])
            return v
        cand_r = self.hidden_error()
        good, cand = inter(self.L, self.R), inter(self.L, cand_r)
        bad = inter(self.L, [x * 0.9 for x in self.R])
        self.assertEqual(S.block_channels(good, 2, bs, blocks), [self.L, self.R])
        db, ch, k = S.segser_cluster_x([bad, good], cand, bs, blocks)
        self.assertEqual((ch, k), (1, 20))
        self.assertLess(db, 81.0)
        self.assertIsNone(S.segser_cluster_x([good], cand[:-1], bs, blocks))  # geometry: no value, no error
        r = {"anchor": "a.pd"}
        S.segser_fields(r, "natM_seg", (db, ch, k), 48000)
        self.assertEqual(r["natM_segpos"], [1, 20, round(20 * 1024 / 48000, 4)])
        S.segser_fields(r, "natC_seg", (float("inf"), None, None), 48000)
        self.assertEqual((r["natC_seg"], "natC_segpos" in r), ("inf", False))

    def test_segser_lines_report_hidden_rows_and_match_no_gate_parser(self):
        import importlib.util
        rows = [{"anchor": "hid.pd", "errors": [], "natM": "99.70", "natM_seg": "80.00",
                 "natM_segpos": [1, 20, 0.4267], "natC": "inf", "natC_seg": "inf",
                 "wasmM_nat": "95.00", "wasmM_seg": "70.00", "wasmM_segpos": [0, 3, 0.064]},
                {"anchor": "low.pd", "errors": ["x"], "natM": "50.00", "natM_seg": "40.00"}]
        out = S.segser_lines(rows)
        self.assertTrue(all(t.startswith("# segser") for t in out), out)
        self.assertIn("# segser natM: rows=2 global inf=0 >=90=1 60-90=0 <60=1 nan=0 | worst-segment inf=0 "
                      ">=90=0 60-90=1 <60=1 nan=0", out)
        self.assertIn("# segser hidden natM hid.pd global=99.70 seg=80.00 ch=1 segment=20 t=0.4267s", out)
        self.assertIn("# segser hidden wasmM hid.pd global=95.00 seg=70.00 ch=0 segment=3 t=0.064s", out)
        spec = importlib.util.spec_from_file_location("logsum", S.REPO / "ci" / "logsum.py")
        ls = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(ls)
        for t in out:
            for rx in (ls.VERDICT, ls.ROW, ls.PDREF_ROW, ls.PDCHECK):
                self.assertIsNone(rx.search(t), (t, rx.pattern))


if __name__ == "__main__":
    unittest.main()
