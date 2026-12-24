#!/usr/bin/env python3
"""Self-test of tests/tools/pdcheck.py: a fake pdlang that panics, refuses, hangs, dies on a
signal, or compiles; the verdicts, the summary and the exit code. No real compiler, stdlib only."""
import io
import os
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import pdcheck as C  # noqa: E402

# The fake reads the patch named in its argv and acts on a marker in it. It records -fcompat= so a test can see
# the mode reached every emit.
FAKE = r'''#!/usr/bin/env python3
import os, signal, sys, time
a = sys.argv[1:]
patch = next(x for x in a if x.endswith(".pd"))
mode = next((x for x in a if x.startswith("-fcompat=")), "-fcompat=?")[len("-fcompat="):]
t = open(patch).read()
with open(os.environ["FAKE_LOG"], "a") as f:
    f.write(a[0] + " " + mode + "\n")
if "PANIC" in t and mode == "libpd":
    sys.stderr.write("thread 'main' panicked at src/lower/filters.rs:200:9:\nattempt to subtract with overflow\n")
    sys.exit(101)
if "REFUSE" in t or ("PDONLY" in t and mode == "libpd"):
    sys.stderr.write(patch + ":1:1: error: not supported\n")
    sys.exit(1 if a[0] == "-c" else 15)
if "HANG" in t:
    time.sleep(30)
if "SIGNAL" in t:
    os.kill(os.getpid(), signal.SIGSEGV)
if "SILENT" in t:
    sys.exit(3)
sys.exit(0)
'''


class Classify(unittest.TestCase):
    def test_verdicts(self):
        self.assertEqual(C.classify(0, "", False), ("ok", ""))
        self.assertEqual(C.classify(15, "x.pd:1:1: error: no\n", False)[0], "refused")
        self.assertEqual(C.classify(1, "pdlang: error: no\n", False)[0], "refused")
        self.assertEqual(C.classify(101, "thread 'main' panicked at a.rs:1:1:\nboom\n", False),
                         ("crashed", "exit 101: thread 'main' panicked at a.rs:1:1: boom"))
        self.assertEqual(C.classify(-11, "", False)[0], "crashed")
        self.assertEqual(C.classify(None, "", True), ("crashed", "timeout"))
        self.assertEqual(C.classify(3, "", False), ("crashed", "exit 3 with no diagnostic"))
        self.assertEqual(C.classify(134, "abort\n", False)[0], "crashed")

    def test_argv(self):
        a = C.emit_argv("/b/pdlang", "drv", "p.pd", "/w", "libpd", 2)
        self.assertEqual(a, ["/b/pdlang", "-c", "p.pd", "-o", "/w/x.o", "-fcompat=libpd", "--noise-seed=1234,1235"])
        self.assertEqual(C.emit_argv("b", "drv", "p.pd", "/w", "libpd", 0), ["b", "-c", "p.pd", "-o", "/w/x.o",
                                                                          "-fcompat=libpd"])
        a = C.emit_argv("/b/pdlang", "mul", "p.pd", "/w", "libpd", 2)
        self.assertEqual(a, ["/b/pdlang", "render-emit-mul", "p.pd", "/w/x.o", "/w/x.ll", "-fcompat=libpd",
                             "--noise-seed=1234,1235", "--host-receive-all"])
        self.assertEqual(C.emit_argv("b", "ctx", "p.pd", "/w", "hvcc", 0)[1:2], ["render-emit-ctx"])
        self.assertNotIn("--host-receive-all", C.emit_argv("b", "drv", "p.pd", "/w", "libpd", 0))
        self.assertIn("-fcompat=hvcc", C.emit_argv("b", "ctx", "p.pd", "/w", "hvcc", 0))


class EndToEnd(unittest.TestCase):
    def setUp(self):
        self.t = tempfile.TemporaryDirectory()
        d = Path(self.t.name)
        self.d = d
        self.fake = d / "pdlang"
        self.fake.write_text(FAKE.replace("#!/usr/bin/env python3", "#!" + sys.executable, 1))
        self.fake.chmod(0o755)
        os.environ["FAKE_LOG"] = str(d / "log")
        self.p = {}
        for k in ("ok", "PANIC", "REFUSE", "PDONLY", "HANG", "SIGNAL", "SILENT"):
            f = d / f"{k.lower()}.pd"
            f.write_text(f"#N canvas 0 0 100 100 12;\n#X text 1 1 {k};\n")
            self.p[k] = f

    def tearDown(self):
        self.t.cleanup()

    def run_check(self, names, *extra):
        corpus = self.d / "corpus.txt"
        corpus.write_text("# test corpus\n" + "".join(f"{self.p[n]}\n" for n in names))
        buf = io.StringIO()
        with redirect_stdout(buf):
            rc = C.main(["--bin", str(self.fake), "--corpus", str(corpus), "--out", str(self.d / "out"),
                         "--timeout", "2", "--jobs", "4", "--json", str(self.d / "r.json"), *extra])
        return rc, buf.getvalue()

    def test_clean_and_refused_pass(self):
        rc, out = self.run_check(["ok", "REFUSE"])
        self.assertEqual(rc, 0, out)
        self.assertIn("pdcheck compat=libpd: patches=2 emits=6 ok=3 refused=3 crashed=0 missing=0", out)
        self.assertIn("pdcheck: PASS", out)
        modes = (self.d / "log").read_text().split()
        self.assertEqual(sorted(set(modes[1::2])), ["libpd"])  # -fcompat=libpd reached every emit
        self.assertEqual(sorted(set(modes[0::2])), ["-c", "render-emit-ctx", "render-emit-mul"])

    def test_panic_fails_and_is_named(self):
        rc, out = self.run_check(["ok", "PANIC"])
        self.assertEqual(rc, 1, out)
        self.assertIn(f"{self.p['PANIC']} crash libpd drv: exit 101: thread 'main' panicked at "
                      "src/lower/filters.rs:200:9: attempt to subtract with overflow", out)
        self.assertIn("crashed=3", out)
        self.assertIn("pdcheck: FAIL", out)

    def test_hang_signal_silent_fail(self):
        rc, out = self.run_check(["HANG", "SIGNAL", "SILENT"])
        self.assertEqual(rc, 1, out)
        self.assertIn(f"{self.p['HANG']} crash libpd mul: timeout", out)
        self.assertIn(f"{self.p['SIGNAL']} crash libpd ctx: signal 11", out)
        self.assertIn(f"{self.p['SILENT']} crash libpd drv: exit 3 with no diagnostic", out)
        self.assertIn("crashed=9", out)
        self.assertEqual(list(C.REPO.glob("core*")), [], "a crash dumped a core file into the tree")

    def test_hvcc_mode_does_not_see_a_pd_panic(self):
        rc, out = self.run_check(["PANIC"], "--compat", "hvcc")
        self.assertEqual(rc, 0, out)

    def test_pdlang_mode_reaches_every_emit(self):  # the full leg runs once per mode of a list
        rc, out = self.run_check(["ok", "REFUSE"], "--compat", "pdlang")
        self.assertEqual(rc, 0, out)
        self.assertIn("pdcheck compat=pdlang: patches=2", out)
        self.assertEqual(sorted(set((self.d / "log").read_text().split()[1::2])), ["pdlang"])

    def test_both_lists_pd_only_refusal(self):
        rc, out = self.run_check(["ok", "PDONLY", "REFUSE"], "--compat", "both")
        self.assertEqual(rc, 0, out)
        self.assertIn("refused only in libpd mode (1 patches", out)
        self.assertIn(f"  {self.p['PDONLY']}:", out)
        self.assertIn("refused only in hvcc mode (0 patches", out)

    def test_missing_patch_fails(self):
        gone = self.d / "gone.pd"
        corpus = self.d / "c2.txt"
        corpus.write_text(f"{gone}\n")
        buf = io.StringIO()
        with redirect_stdout(buf):
            rc = C.main(["--bin", str(self.fake), "--corpus", str(corpus), "--out", str(self.d / "out")])
        self.assertEqual(rc, 1, buf.getvalue())
        self.assertIn("MISSING", buf.getvalue())

    def test_no_binary(self):
        buf = io.StringIO()
        with redirect_stdout(buf):
            rc = C.main(["--bin", str(self.d / "nope"), "--out", str(self.d / "out")])
        self.assertEqual(rc, 2)
        self.assertIn("pdcheck: FAIL", buf.getvalue())


if __name__ == "__main__":
    unittest.main(verbosity=1)
