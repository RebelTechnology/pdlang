#!/usr/bin/env python3
"""Self-test of sweep.py's ARM `vfma.f32` check against the fmas that survive codegen.

Runs inside the pdlang-ci image (needs `opt`; the object tests also need `llc` and `llvm-objdump`):
    python3 tests/tools/test_sweep_fma.py -v

Three layers:
  * the REAL IR / disassembly of three rows (tests/fixtures/vfma/inventory-master/): a cos~ of a
    constant sig~ (constant-folded fmas), a czero~ outlet-0 row (an fma with an unused result) and the j86b vd~ row (two
    fmas that compute one value). The literal-operand rule fails all three; the surviving-fma rule passes them.
  * hand-made modules compiled by the REAL ARM backend (llc, thumbv7em, Cortex-M4F): each cause of a missing vfma, as
    the backend actually treats it, is predicted exactly by the rule.
  * MUTATION checks, which must FAIL: an object that really lost a fusion (one fma emitted as fmul + fadd), an object
    with one vfma removed, an object with an extra vfma, and an IR whose dead / constant / duplicate fma was made live
    against the unchanged object.
"""
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import sweep as S  # noqa: E402

INV = Path(__file__).resolve().parent.parent / "fixtures" / "vfma" / "inventory-master"
HAVE_OPT = shutil.which("opt") is not None
HAVE_ARM = all(shutil.which(t) for t in ("opt", "llc", "llvm-objdump"))


def row(name):
    return (INV / f"{name}_armM.ll").read_text(), (INV / f"{name}_armM.dis.txt").read_text()


def surviving_check(ll, dis):
    return S.arm_fma_check(ll, dis, S.ir_surviving_fmas(ll))


def drop_one_vfma(dis):
    lines = dis.splitlines()
    i = next(k for k, ln in enumerate(lines) if "vfma.f32" in ln)
    return "\n".join(lines[:i] + lines[i + 1:]) + "\n"


def replace_once(text, old, new):
    assert text.count(old) == 1, (old, text.count(old))
    return text.replace(old, new)


@unittest.skipUnless(HAVE_OPT, "opt not on PATH (run inside the pdlang-ci image)")
class RealRows(unittest.TestCase):
    """The inventory rows: the literal-operand rule fails them, the surviving-fma rule passes them, mutations of
    them fail."""

    # row, IR fma, survive, vfma. cr08 is czero_rev~ with outlet 1 tapped: its third fma is fma(1.0, 0.3, p), a plain fadd
    CASES = (("f80_cs18", 2, 0, 0), ("f81_cz01", 3, 2, 2), ("f81_cr08", 3, 2, 2), ("j86b", 5, 4, 4))

    def test_counts(self):
        for name, ir, surv, vf in self.CASES:
            ll, dis = row(name)
            self.assertEqual(S.ir_fma_counts(ll)[0], ir, name)
            self.assertEqual(S.ir_surviving_fmas(ll), surv, name)
            self.assertEqual(dis.count("vfma.f32"), vf, name)

    def test_old_rule_fails_new_rule_passes(self):
        for name, ir, surv, vf in self.CASES:
            ll, dis = row(name)
            self.assertIsNotNone(S.arm_fma_check(ll, dis)[3], name + ": the literal-constant rule failed these rows (the surviving-fma rule passes them)")
            self.assertEqual(surviving_check(ll, dis), (vf, ir, ir - surv, None), name)

    def test_object_lost_a_fusion_fails(self):  # an object with one vfma removed
        for name in ("f81_cz01", "j86b"):
            ll, dis = row(name)
            err = surviving_check(ll, drop_one_vfma(dis))[3]
            self.assertIsNotNone(err, name)
            self.assertIn("(surviving fmas:", err)

    def test_object_with_an_extra_vfma_fails(self):
        for name in ("f80_cs18", "f81_cz01", "j86b"):
            ll, dis = row(name)
            self.assertIsNotNone(surviving_check(ll, dis + "  10: eea0 0a01  vfma.f32  s0, s0, s2\n")[3], name)

    def test_dead_fma_made_live_fails(self):  # czero~: the outlet-1 value is used again -> 3 fmas must reach the object
        ll, dis = row("f81_cz01")
        live = replace_once(ll, "  %czero_q = fmul float",
                            "  store float %czero_im, ptr %czero0_xb, align 4\n  %czero_q = fmul float")
        self.assertEqual(S.ir_surviving_fmas(live), 3)
        err = surviving_check(live, dis)[3]
        self.assertIn("vfma.f32 2 != IR fma 3", err)

    def test_constant_chain_made_variable_fails(self):  # cos~ of a runtime phase: the fmas must be emitted
        ll, dis = row("f80_cs18")
        var = replace_once(ll, "  %floor = call float @llvm.floor.f32(float 2.500000e-01)",
                           "  %arg = uitofp i32 %2 to float\n  %floor = call float @llvm.floor.f32(float %arg)")
        var = replace_once(var, "  %sub = fsub float 2.500000e-01, %floor", "  %sub = fsub float %arg, %floor")
        self.assertEqual(S.ir_surviving_fmas(var), 2)
        self.assertIn("vfma.f32 0 != IR fma 2", surviving_check(var, dis)[3])

    def test_duplicate_made_distinct_fails(self):  # vd~: the two equal delay reads made to differ -> 5 fmas, the object has 4
        ll, dis = row("j86b")
        two = replace_once(ll, "  %vd0_d = fmul float 0.000000e+00, %del_sr1k", "  %vd0_d = fmul float 1.000000e+00, %del_sr1k")
        self.assertEqual(S.ir_surviving_fmas(two), 5)
        self.assertIn("vfma.f32 4 != IR fma 5", surviving_check(two, dis)[3])


@unittest.skipUnless(HAVE_OPT, "opt not on PATH (run inside the pdlang-ci image)")
class OptErrors(unittest.TestCase):
    def test_garbage_ir_raises(self):
        with self.assertRaises(RuntimeError):
            S.ir_surviving_fmas("this is not LLVM IR\n")

    def test_no_fma_is_zero(self):
        self.assertEqual(S.ir_surviving_fmas("define float @f(float %a) {\n  ret float %a\n}\n"), 0)

    def test_unit_literal(self):
        for tok in ("1.000000e+00", "-1.000000e+00", "1.0", "-1", "f0x3F800000", "f0xBF800000",
                    "0x3FF0000000000000", "0xBFF0000000000000"):
            self.assertTrue(S.is_unit_literal(tok), tok)
        for tok in ("2.000000e+00", "0.000000e+00", "%x", "f0x3F800001", "1.000001", "0x3FF0000000000001", "f0xZZ", ""):
            self.assertFalse(S.is_unit_literal(tok), tok)

    def test_unit_multiplicand_is_not_counted(self):  # either multiplicand, either sign; the addend does not count
        ir = "define float @f(float %x, float %y) {\n"
        for a, b, c, n in (("%x", "1.0", "%y", 0), ("1.0", "%x", "%y", 0), ("%x", "-1.0", "%y", 0),
                           ("-1.0", "%x", "%y", 0), ("%x", "%y", "1.0", 1), ("%x", "2.0", "%y", 1)):
            text = DECL + ir + f"  %r = call float @llvm.fma.f32(float {a}, float {b}, float {c})\n  ret float %r\n}}\n"
            self.assertEqual(S.ir_surviving_fmas(text), n, (a, b, c))

    def test_text_default_is_the_b21_rule(self):  # arm_fma_check without `surviving` is unchanged (test_sweep.py)
        ll = "  %f = call float @llvm.fma.f32(float %x, float %y, float %z)\n"
        self.assertEqual(S.arm_fma_check(ll, "vfma.f32 s0, s0, s1\n"), (1, 1, 0, None))
        self.assertIsNotNone(S.arm_fma_check(ll, "")[3])


DECL = "declare float @llvm.fma.f32(float, float, float)\n"


def module(body, ret):
    return DECL + "define float @f(float %a, float %b, float %c) {\n" + body + f"  ret float {ret}\n}}\n"


LIVE2 = module("  %s1 = call float @llvm.fma.f32(float %a, float %b, float %c)\n"
               "  %s2 = call float @llvm.fma.f32(float %s1, float %b, float %c)\n", "%s2")
LIVE1 = module("  %s1 = call float @llvm.fma.f32(float %a, float %b, float %c)\n", "%s1")
DEAD = module("  %s1 = call float @llvm.fma.f32(float %a, float %b, float %c)\n"
              "  %s2 = call float @llvm.fma.f32(float %s1, float %b, float %c)\n"
              "  %d = call float @llvm.fma.f32(float %a, float %a, float %c)\n"
              "  %d2 = fsub float 0.000000e+00, %d\n", "%s2")
CONST = module("  %s1 = call float @llvm.fma.f32(float %a, float %b, float %c)\n"
               "  %s2 = call float @llvm.fma.f32(float %s1, float %b, float %c)\n"
               "  %m = fmul float 2.000000e+00, 3.000000e+00\n"
               "  %k = call float @llvm.fma.f32(float %m, float 4.000000e+00, float 5.000000e+00)\n"
               "  %r = fadd float %s2, %k\n", "%r")
DUP = module("  %s1 = call float @llvm.fma.f32(float %a, float %b, float %c)\n"
             "  %s2 = call float @llvm.fma.f32(float %s1, float %b, float %c)\n"
             "  %s3 = call float @llvm.fma.f32(float %a, float %b, float %c)\n"
             "  %r = fadd float %s2, %s3\n", "%r")
UNIT = module("  %s1 = call float @llvm.fma.f32(float %a, float %b, float %c)\n"
              "  %s2 = call float @llvm.fma.f32(float %s1, float %b, float %c)\n"
              "  %u1 = call float @llvm.fma.f32(float %s2, float 1.000000e+00, float %c)\n"
              "  %u2 = call float @llvm.fma.f32(float -1.000000e+00, float %u1, float %c)\n", "%u2")
# the second fma is spelled fmul + fadd (strict FP: the backend must not fuse it): one fusion really lost
LOST = module("  %s1 = call float @llvm.fma.f32(float %a, float %b, float %c)\n"
              "  %m = fmul float %s1, %b\n"
              "  %s2 = fadd float %m, %c\n", "%s2")


def arm_object_vfma(ll):
    """vfma.f32 count of the Cortex-M4F object llc makes of `ll` (the backend the sweep's ARM leg uses)."""
    with tempfile.TemporaryDirectory() as d:
        src, obj = Path(d, "m.ll"), Path(d, "m.o")
        src.write_text(ll)
        c = subprocess.run(["llc", "-mtriple=thumbv7em-none-eabihf", "-mcpu=cortex-m4", "-O2", "-filetype=obj",
                            "-o", str(obj), str(src)], capture_output=True, text=True)
        assert c.returncode == 0, c.stderr
        return subprocess.run(["llvm-objdump", "-d", str(obj)], capture_output=True, text=True).stdout


@unittest.skipUnless(HAVE_ARM, "opt / llc / llvm-objdump not on PATH (run inside the pdlang-ci image)")
class RealBackend(unittest.TestCase):
    """Each cause of a missing vfma, as the real ARM backend treats it, is predicted exactly by the rule."""

    def check(self, ll, ir, surv, vfma):
        dis = arm_object_vfma(ll)
        self.assertEqual(dis.count("vfma.f32"), vfma, "the backend itself")
        self.assertEqual(surviving_check(ll, dis), (vfma, ir, ir - surv, None))

    def test_two_live_fmas(self):
        self.check(LIVE2, 2, 2, 2)

    def test_unused_result(self):
        self.check(DEAD, 3, 2, 2)

    def test_constant_operands_through_arithmetic(self):
        self.check(CONST, 3, 2, 2)

    def test_two_fmas_one_value(self):
        self.check(DUP, 3, 2, 2)

    def test_unit_multiplicand_is_a_plain_add(self):  # fma(x, 1, y) and fma(-1, x, y): the backend emits fadd / fsub
        self.check(UNIT, 4, 2, 2)

    # --- mutations: each must FAIL ---
    def test_mutant_unit_multiplicand_made_two(self):  # fma(x, 2, y) IS fused: 4 vfma expected, the UNIT object has 2
        two = UNIT.replace("float %s2, float 1.000000e+00", "float %s2, float 2.000000e+00")
        self.assertNotEqual(two, UNIT)
        self.assertIn("vfma.f32 2 != IR fma 4", surviving_check(two, arm_object_vfma(UNIT))[3])

    def test_mutant_lost_fusion(self):  # object of LOST (1 vfma) against the IR with 2 live fmas
        dis = arm_object_vfma(LOST)
        self.assertEqual(dis.count("vfma.f32"), 1)
        err = surviving_check(LIVE2, dis)[3]
        self.assertIn("vfma.f32 1 != IR fma 2", err)

    def test_mutant_extra_vfma(self):  # object of LIVE2 (2 vfma) against the IR with one fma
        err = surviving_check(LIVE1, arm_object_vfma(LIVE2))[3]
        self.assertIn("vfma.f32 2 != IR fma 1", err)

    def test_mutant_dead_fma_made_live(self):  # the unused result is used: 3 fmas against DEAD's object (2 vfma)
        used = module("  %s1 = call float @llvm.fma.f32(float %a, float %b, float %c)\n"
                      "  %s2 = call float @llvm.fma.f32(float %s1, float %b, float %c)\n"
                      "  %d = call float @llvm.fma.f32(float %a, float %a, float %c)\n"
                      "  %r = fsub float %s2, %d\n", "%r")
        err = surviving_check(used, arm_object_vfma(DEAD))[3]
        self.assertIn("vfma.f32 2 != IR fma 3", err)

    def test_mutant_duplicate_made_distinct(self):  # %s3 reads other operands: 3 distinct fmas against DUP's object
        distinct = DUP.replace("%s3 = call float @llvm.fma.f32(float %a, float %b, float %c)",
                               "%s3 = call float @llvm.fma.f32(float %a, float %c, float %b)")
        self.assertNotEqual(distinct, DUP)
        err = surviving_check(distinct, arm_object_vfma(DUP))[3]
        self.assertIn("vfma.f32 2 != IR fma 3", err)


if __name__ == "__main__":
    unittest.main()
