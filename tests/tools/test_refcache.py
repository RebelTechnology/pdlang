#!/usr/bin/env python3
"""Self-test of tests/tools/refcache.py and its wiring.

Runs anywhere python3 can import the harness (the container via `ci/run.sh quick`, or the host):
    python3 tests/tools/test_refcache.py -v
No hvcc, gcc or emcc is run: hvcc's own steps are replaced by fakes, so the tests check the CACHE
(key, atomic write, modes, verify, damaged entries) and that the wired functions return the same
thing on `off`, on a miss and on a hit. The real equivalence proof is the `ci/run.sh full` triple
and the `PDLANG_REFCACHE=verify` runs (docs/TOOLCHAIN.md).
"""
import hashlib
import io
import json
import multiprocessing
import os
import shutil
import struct
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from unittest import mock

HERE = Path(__file__).resolve().parent
sys.dont_write_bytecode = True
sys.path.insert(0, str(HERE))
import refcache as RC  # noqa: E402
import harness as H  # noqa: E402
import emcc_oracle as E  # noqa: E402
import control_vectors as CV  # noqa: E402
import param_vectors as PV  # noqa: E402
import midi_vectors as MV  # noqa: E402
import fm_report as FM  # noqa: E402


def f32(*xs):
    return struct.pack("<%df" % len(xs), *xs)


class Base(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        t = Path(self.tmp.name)
        self.store = t / "store"
        self.store.mkdir()
        self.stats = t / "stats.txt"
        self.hvcc = t / "hvcc"
        (self.hvcc / "hvcc").mkdir(parents=True)
        (self.hvcc / "hvcc" / "core.py").write_text("print('hvcc')\n")
        self.pds = t / "pds"
        self.pds.mkdir()
        self.env = mock.patch.dict(os.environ, {
            "PDLANG_REFCACHE": "on", "PDLANG_REFCACHE_DIR": str(self.store),
            "PDLANG_IMAGE_ID": "sha256:image-A", "PDLANG_REFCACHE_STATS": str(self.stats)})
        self.env.start()
        self.root = mock.patch.object(RC, "hvcc_root", lambda: str(self.hvcc))
        self.root.start()
        RC.reset_for_tests()

    def tearDown(self):
        self.root.stop()
        self.env.stop()
        self.tmp.cleanup()
        RC.reset_for_tests()

    def pd(self, name="main.pd", text="#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 440;\n"):
        p = self.pds / name
        p.write_text(text)
        return p

    def events(self):
        if not self.stats.exists():
            return []
        return [ln.split()[0] for ln in self.stats.read_text().splitlines()]

    def entries(self):
        d = self.store / "entries"
        return sorted(p.name for p in d.iterdir()) if d.is_dir() else []


def simple_build(counter, payload=b"payload", cacheable=True):
    def build():
        counter.append(1)
        return {"a.bin": payload, "b.txt": b"second"}, cacheable
    return build


class StoreTests(Base):
    def test_miss_then_hit(self):
        n = []
        a = RC.lookup_or_build("k", {"x": 1}, simple_build(n))
        b = RC.lookup_or_build("k", {"x": 1}, simple_build(n))
        self.assertEqual(a, b)
        self.assertEqual(len(n), 1)
        self.assertEqual(self.events(), ["miss", "write", "hit"])
        self.assertEqual(len(self.entries()), 1)

    def test_manifest_records_inputs_sizes_hashes_time(self):
        RC.lookup_or_build("k", {"x": 1}, simple_build([]))
        e = self.store / "entries" / self.entries()[0]
        man = json.loads((e / "manifest.json").read_text())
        self.assertEqual(man["inputs"]["inputs"], {"x": 1})
        self.assertEqual(man["inputs"]["kind"], "k")
        self.assertEqual(man["inputs"]["base"]["image_id"], "sha256:image-A")
        self.assertEqual(man["artifacts"]["a.bin"]["size"], len(b"payload"))
        self.assertEqual(man["artifacts"]["a.bin"]["sha256"], hashlib.sha256(b"payload").hexdigest())
        self.assertIn("created", man)
        self.assertEqual(man["key"], self.entries()[0])

    def test_different_inputs_are_different_entries(self):
        RC.lookup_or_build("k", {"x": 1}, simple_build([]))
        RC.lookup_or_build("k", {"x": 2}, simple_build([]))
        RC.lookup_or_build("j", {"x": 1}, simple_build([]))
        self.assertEqual(len(self.entries()), 3)

    def test_off_never_touches_the_store(self):
        with mock.patch.dict(os.environ, {"PDLANG_REFCACHE": "off"}):
            n = []
            RC.lookup_or_build("k", {"x": 1}, simple_build(n))
            RC.lookup_or_build("k", {"x": 1}, simple_build(n))
        self.assertEqual(len(n), 2)
        self.assertEqual(list(self.store.iterdir()), [])
        self.assertEqual(self.events(), [])

    def test_off_ignores_an_existing_entry(self):
        RC.lookup_or_build("k", {"x": 1}, simple_build([]))
        with mock.patch.dict(os.environ, {"PDLANG_REFCACHE": "off"}):
            n = []
            out = RC.lookup_or_build("k", {"x": 1}, simple_build(n, payload=b"fresh"))
        self.assertEqual(len(n), 1)
        self.assertEqual(out["a.bin"], b"fresh")

    def test_missing_dir_is_off_with_one_warning(self):
        gone = Path(self.tmp.name) / "nope"
        n = []
        err = io.StringIO()
        with mock.patch.dict(os.environ, {"PDLANG_REFCACHE_DIR": str(gone)}), redirect_stderr(err):
            for _ in range(3):
                RC.lookup_or_build("k", {"x": 1}, simple_build(n))
        self.assertEqual(len(n), 3)
        self.assertFalse(gone.exists())
        warn = [ln for ln in err.getvalue().splitlines() if "refcache: warning" in ln]
        self.assertEqual(len(warn), 1, err.getvalue())
        self.assertIn("behaving as off", warn[0])

    def test_no_image_id_is_off_with_one_warning(self):
        env = dict(os.environ)
        env.pop("PDLANG_IMAGE_ID")
        n = []
        err = io.StringIO()
        with mock.patch.dict(os.environ, env, clear=True), redirect_stderr(err):
            RC.lookup_or_build("k", {"x": 1}, simple_build(n))
            RC.lookup_or_build("k", {"x": 1}, simple_build(n))
        self.assertEqual(len(n), 2)
        self.assertEqual(self.entries(), [])
        self.assertEqual(err.getvalue().count("PDLANG_IMAGE_ID is not set"), 1)

    def test_invalid_mode_is_off(self):
        n = []
        with mock.patch.dict(os.environ, {"PDLANG_REFCACHE": "verfy"}), redirect_stderr(io.StringIO()):
            RC.lookup_or_build("k", {"x": 1}, simple_build(n))
        self.assertEqual(self.entries(), [])

    def test_uncacheable_build_is_returned_not_stored(self):
        n = []
        out = RC.lookup_or_build("k", {"x": 1}, simple_build(n, cacheable=False))
        self.assertEqual(out["a.bin"], b"payload")
        self.assertEqual(self.entries(), [])
        self.assertEqual(self.events(), ["miss", "bypass"])

    def test_failed_build_stores_nothing(self):
        def boom():
            raise RuntimeError("hvcc generation failed")
        with self.assertRaises(RuntimeError):
            RC.lookup_or_build("k", {"x": 1}, boom)
        self.assertEqual(self.entries(), [])
        self.assertEqual(list((self.store / "tmp").iterdir()) if (self.store / "tmp").exists() else [], [])

    def test_gc_drops_unused_entries_and_a_hit_keeps_one_alive(self):
        RC.lookup_or_build("k", {"x": 1}, simple_build([]))
        RC.lookup_or_build("k", {"x": 2}, simple_build([]))
        old = __import__("time").time() - 40 * 86400
        for e in (self.store / "entries").iterdir():
            os.utime(e / "manifest.json", (old, old))
        RC.lookup_or_build("k", {"x": 1}, simple_build([]))  # a hit marks entry x=1 as used
        stale = self.store / "tmp" / "dead.1.x"
        stale.mkdir(parents=True)
        os.utime(stale, (old, old))
        ntmp, nent = RC.gc(30, root=self.store)
        self.assertEqual((ntmp, nent), (1, 1))
        self.assertEqual(len(self.entries()), 1)
        n = []
        RC.lookup_or_build("k", {"x": 1}, simple_build(n))
        self.assertEqual(n, [], "the used entry survived")
        self.assertEqual(RC.gc(None, root=self.store), (0, 0), "no age = temp leftovers only")

    # --- build index, callable inputs, retention plan
    def test_build_index_ge_1_is_never_read_or_stored_in_any_mode(self):
        n = []
        RC.lookup_or_build("k", {"x": 1, "build": 0}, simple_build(n))   # index 0 is stored
        self.assertEqual(len(self.entries()), 1)
        for mode in ("on", "verify", "on"):
            with mock.patch.dict(os.environ, {"PDLANG_REFCACHE": mode}):
                out = RC.lookup_or_build("k", {"x": 1, "build": 1}, simple_build(n, payload=b"fresh%d" % len(n)))
                self.assertTrue(out["a.bin"].startswith(b"fresh"), "a repeated build is always fresh")
        self.assertEqual(len(self.entries()), 1, "no entry for build index 1")
        self.assertEqual(self.events(), ["miss", "write", "bypass", "bypass", "bypass"])
        RC.lookup_or_build("k", {"x": 1, "build": 7}, simple_build(n))
        self.assertEqual(len(self.entries()), 1)
        self.assertEqual(RC.build_index_of({"build": 0}), 0)
        self.assertEqual(RC.build_index_of({"build": True}), 0, "a bool is not an index")
        self.assertEqual(RC.build_index_of({"x": 1}), 0)
        self.assertEqual(RC.build_index_of("not a dict"), 0)

    def test_inputs_may_be_a_function_and_off_never_calls_it(self):
        called = []

        def inputs():
            called.append(1)
            return {"x": 1}
        n = []
        with mock.patch.dict(os.environ, {"PDLANG_REFCACHE": "off"}):
            RC.lookup_or_build("k", inputs, simple_build(n))
        self.assertEqual((called, len(n), self.entries()), ([], 1, []))
        RC.lookup_or_build("k", inputs, simple_build(n))
        RC.lookup_or_build("k", inputs, simple_build(n))
        self.assertEqual((len(called), len(n), len(self.entries())), (2, 2, 1))
        self.assertEqual(RC.key_of({"kind": "k", "inputs": {"x": 1}, "base": RC.base_inputs()}), self.entries()[0],
                         "a function and its value make the same key")

    def test_inputs_function_that_raises_builds_fresh_with_one_warning(self):
        def inputs():
            raise OSError("no such pd")
        n = []
        err = io.StringIO()
        with redirect_stderr(err):
            RC.lookup_or_build("k", inputs, simple_build(n))
            RC.lookup_or_build("k", inputs, simple_build(n))
        self.assertEqual((len(n), self.entries()), (2, []))
        self.assertIn("cannot compute the cache key inputs", err.getvalue())

    def test_code_key_follows_function_source_files_and_constants(self):
        def f1():
            return 1

        def f2():
            return 2
        d = Path(self.tmp.name) / "drv.c"
        d.write_text("int main(){return 0;}")
        base = RC.code_key([f1], [d], ["-O2"])
        self.assertEqual(RC.code_key([f1], [d], ["-O2"]), base)
        self.assertNotEqual(RC.code_key([f2], [d], ["-O2"]), base)
        self.assertNotEqual(RC.code_key([f1, f2], [d], ["-O2"]), base)
        self.assertNotEqual(RC.code_key([f1], [d], ["-O3"]), base)
        d.write_text("int main(){return 1;}")
        self.assertNotEqual(RC.code_key([f1], [d], ["-O2"]), base)

    def test_c_has_random(self):
        c = Path(self.tmp.name) / "c"
        c.mkdir()
        self.assertFalse(RC.c_has_random(c), "no Heavy_heavy.cpp")
        (c / "Heavy_heavy.cpp").write_text("// plain\n")
        self.assertFalse(RC.c_has_random(c))
        (c / "Heavy_heavy.cpp").write_text("cRandom_init(&cRandom_x, 7);\n")
        self.assertTrue(RC.c_has_random(c))

    def fill_aged(self):
        """Three entries with known sizes and ages: x=1 (used 5 days ago), x=2 (40 days), x=3 (10 days)."""
        for i, (x, age) in enumerate(((1, 5), (2, 40), (3, 10))):
            RC.lookup_or_build("k", {"x": x}, simple_build([], payload=b"p" * (100 * (i + 1))))
        now = 1_800_000_000
        for e in (self.store / "entries").iterdir():
            man = json.loads((e / "manifest.json").read_text())
            age = {1: 5, 2: 40, 3: 10}[man["inputs"]["inputs"]["x"]]
            os.utime(e / "manifest.json", (now - age * 86400, now - age * 86400))
        return now

    def snapshot(self):
        out = {}
        for p in sorted(self.store.rglob("*")):
            st = p.stat()
            out[str(p.relative_to(self.store))] = (st.st_mtime_ns, st.st_size)
        return out

    def test_gc_dry_run_changes_nothing_and_matches_the_real_run(self):
        now = self.fill_aged()
        stale = self.store / "tmp" / "dead.1.x"
        stale.mkdir(parents=True)
        os.utime(stale, (now - 3 * 86400, now - 3 * 86400))
        before = self.snapshot()
        plan = RC.plan_gc(self.store, now, older_than_days=30)
        self.assertEqual([r for _, r, _ in plan["entries"]], ["old"])
        self.assertEqual(len(plan["tmp"]), 1)
        self.assertEqual((plan["total"], plan["kept"]), (3, 2))
        self.assertEqual(RC.gc(30, root=self.store, now=now, dry_run=True), (1, 1))
        self.assertEqual(self.snapshot(), before, "a dry run touches nothing, not even a last-used time")
        self.assertEqual(RC.gc(30, root=self.store, now=now), (1, 1))
        self.assertEqual(len(self.entries()), 2)
        self.assertFalse(stale.exists())

    def test_gc_size_cap_drops_least_recently_used_first(self):
        now = self.fill_aged()
        sizes = {e.name: sum(f.stat().st_size for f in e.iterdir()) for e in (self.store / "entries").iterdir()}
        total = sum(sizes.values())
        plan = RC.plan_gc(self.store, now, max_bytes=total - 1)
        self.assertEqual([r for _, r, _ in plan["entries"]], ["size"])
        man = json.loads((self.store / "entries" / plan["entries"][0][0] / "manifest.json").read_text())
        self.assertEqual(man["inputs"]["inputs"]["x"], 2, "x=2 was used longest ago")
        self.assertLessEqual(plan["kept_bytes"], total - 1)
        self.assertEqual(RC.plan_gc(self.store, now, max_bytes=total)["entries"], [])
        self.assertEqual(len(RC.plan_gc(self.store, now, max_bytes=0)["entries"]), 3)

    def test_gc_orphans_are_entries_of_another_base(self):
        RC.lookup_or_build("k", {"x": 1}, simple_build([]))
        RC.lookup_or_build("k", {"x": 2}, simple_build([]))
        self.assertEqual(RC.plan_gc(self.store, orphans=True)["entries"], [], "all current")
        with mock.patch.dict(os.environ, {"PDLANG_IMAGE_ID": "sha256:image-B"}):
            RC.reset_for_tests()
            plan = RC.plan_gc(self.store, orphans=True)
            self.assertEqual([r for _, r, _ in plan["entries"]], ["orphan", "orphan"])
            rep = RC.bases_report(self.store)
            self.assertEqual([(cur, n) for _, cur, n, _, _ in rep], [(False, 2)])
        RC.reset_for_tests()
        (self.hvcc / "hvcc" / "core.py").write_text("print('changed')\n")
        self.assertEqual(len(RC.plan_gc(self.store, orphans=True)["entries"]), 2, "another hvcc tree orphans them")
        # a damaged manifest is an orphan too: no run can hit it
        e = next((self.store / "entries").iterdir())
        (e / "manifest.json").write_text("{")
        (self.hvcc / "hvcc" / "core.py").write_text("print('hvcc')\n")
        RC.reset_for_tests()
        plan = RC.plan_gc(self.store, orphans=True)
        self.assertEqual([k for k, _, _ in plan["entries"]], [e.name])

    def test_gc_and_bases_command_line(self):
        self.fill_aged()
        real = __import__("time").time()
        for e in (self.store / "entries").iterdir():       # the command line works on the real clock
            x = json.loads((e / "manifest.json").read_text())["inputs"]["inputs"]["x"]
            age = 40 if x == 2 else 5
            os.utime(e / "manifest.json", (real - age * 86400, real - age * 86400))
        before = self.snapshot()
        out = io.StringIO()
        with redirect_stdout(out):
            self.assertEqual(RC.main(["refcache.py", "gc", "--dry-run", "--orphans", "--older-than-days", "30"]), 0)
            self.assertEqual(RC.main(["refcache.py", "bases"]), 0)
        text = out.getvalue()
        self.assertIn("gc DRY RUN (nothing is touched)", text)
        self.assertIn("would remove 1 old entry", text)     # x=2 is 40 days old only for `now`; real time is later
        self.assertIn("CURRENT", text)
        self.assertEqual(self.snapshot(), before, "neither command touches the store")
        err = io.StringIO()
        with redirect_stderr(err):
            self.assertEqual(RC.main(["refcache.py", "gc", "--max-bytes", "lots"]), 2)
        self.assertIn("usage", err.getvalue())
        with redirect_stdout(io.StringIO()):
            self.assertEqual(RC.main(["refcache.py", "gc", "--max-bytes", "0"]), 0)
        self.assertEqual(self.entries(), [], "without --dry-run the plan is executed")

    def test_gc_orphans_refuses_without_an_image_id(self):
        RC.lookup_or_build("k", {"x": 1}, simple_build([]))
        with mock.patch.dict(os.environ, {"PDLANG_IMAGE_ID": ""}):
            RC.reset_for_tests()
            with self.assertRaises(RuntimeError):
                RC.plan_gc(self.store, orphans=True)
            self.assertEqual(RC.plan_gc(self.store)["entries"], [], "without --orphans nothing needs the image")

    def test_stats_summary_line(self):
        RC.lookup_or_build("k", {"x": 1}, simple_build([]))
        RC.lookup_or_build("k", {"x": 1}, simple_build([]))
        line = RC.summary_line(str(self.stats))
        for part in ("mode=on", "hits=1", "misses=1", "writes=1", "verify_mismatches=0", "corrupt=0"):
            self.assertIn(part, line)


class AtomicTests(Base):
    def test_crash_before_rename_leaves_no_entry_and_no_temp(self):
        real = os.rename

        def bad(src, dst):
            if "entries" in str(dst):
                raise OSError(5, "simulated crash")
            return real(src, dst)
        err = io.StringIO()
        with mock.patch("refcache.os.rename", bad), redirect_stderr(err):
            out = RC.lookup_or_build("k", {"x": 1}, simple_build([]))
        self.assertEqual(out["a.bin"], b"payload")
        self.assertEqual(self.entries(), [])
        self.assertEqual(list((self.store / "tmp").iterdir()), [])
        self.assertIn("cannot write cache entry", err.getvalue())

    def test_a_half_written_temp_dir_is_invisible_to_readers(self):
        # what a killed writer leaves: a temp dir with a partial file and no manifest
        tmp = self.store / "tmp" / "deadbeef.1.x"
        tmp.mkdir(parents=True)
        (tmp / "a.bin").write_bytes(b"pay")
        n = []
        RC.lookup_or_build("k", {"x": 1}, simple_build(n))
        RC.lookup_or_build("k", {"x": 1}, simple_build(n))
        self.assertEqual(len(n), 1)
        self.assertEqual(len(self.entries()), 1)

    def test_two_writers_one_entry(self):
        key_inputs = {"x": 7}
        ctx = multiprocessing.get_context("fork")
        with ctx.Pool(6) as pool:
            res = pool.map(_race_worker, [(str(self.store), str(self.stats), key_inputs)] * 6)
        self.assertTrue(all(r == b"payload" for r in res))
        self.assertEqual(len(self.entries()), 1)
        self.assertEqual(self.events().count("write"), 1, self.events())
        self.assertEqual(self.events().count("miss"), 6 - self.events().count("hit"))
        tmp = self.store / "tmp"
        self.assertEqual(list(tmp.iterdir()) if tmp.exists() else [], [])
        key = self.entries()[0]
        arts, bad = RC._read_entry(self.store / "entries" / key, key)
        self.assertEqual(bad, "")
        self.assertEqual(arts["a.bin"], b"payload")


def _race_worker(args):
    store, stats, key_inputs = args
    os.environ.update({"PDLANG_REFCACHE": "on", "PDLANG_REFCACHE_DIR": store, "PDLANG_IMAGE_ID": "sha256:image-A",
                       "PDLANG_REFCACHE_STATS": stats})
    RC.reset_for_tests()

    def build():
        import time
        time.sleep(0.3)
        return {"a.bin": b"payload", "b.txt": b"second"}, True
    with mock.patch.object(RC, "hvcc_root", lambda: os.path.dirname(store) + "/hvcc"):
        return RC.lookup_or_build("k", key_inputs, build)["a.bin"]


class DamagedEntryTests(Base):
    def make(self):
        RC.lookup_or_build("k", {"x": 1}, simple_build([]))
        return self.entries()[0]

    def check_regenerates(self, damage):
        key = self.make()
        entry = self.store / "entries" / key
        damage(entry)
        n = []
        err = io.StringIO()
        with redirect_stderr(err):
            out = RC.lookup_or_build("k", {"x": 1}, simple_build(n, payload=b"payload"))
        self.assertEqual(len(n), 1, "a damaged entry must be rebuilt")
        self.assertEqual(out["a.bin"], b"payload")
        self.assertIn("CORRUPT", err.getvalue())
        self.assertIn(key, err.getvalue())
        self.assertIn("corrupt", self.events())
        arts, bad = RC._read_entry(self.store / "entries" / key, key)
        self.assertEqual(bad, "", "the rebuilt entry is valid again")
        # and the next read is a clean hit
        m = []
        RC.lookup_or_build("k", {"x": 1}, simple_build(m))
        self.assertEqual(m, [])

    def test_flipped_byte(self):
        def damage(entry):
            p = entry / "a.bin"
            b = bytearray(p.read_bytes())
            b[0] ^= 0xFF
            p.write_bytes(bytes(b))
        self.check_regenerates(damage)

    def test_truncated_artifact(self):
        self.check_regenerates(lambda e: (e / "b.txt").write_bytes(b"sec"))

    def test_missing_artifact(self):
        self.check_regenerates(lambda e: (e / "a.bin").unlink())

    def test_truncated_manifest(self):
        self.check_regenerates(lambda e: (e / "manifest.json").write_text("{"))

    def test_manifest_of_another_key(self):
        def damage(e):
            m = json.loads((e / "manifest.json").read_text())
            m["key"] = "0" * 64
            (e / "manifest.json").write_text(json.dumps(m))
        self.check_regenerates(damage)


class VerifyTests(Base):
    def test_verify_equal_is_ok_and_counted(self):
        RC.lookup_or_build("k", {"x": 1}, simple_build([]))
        with mock.patch.dict(os.environ, {"PDLANG_REFCACHE": "verify"}):
            n = []
            out = RC.lookup_or_build("k", {"x": 1}, simple_build(n))
        self.assertEqual(len(n), 1, "verify always rebuilds")
        self.assertEqual(out["a.bin"], b"payload")
        self.assertEqual(self.events(), ["miss", "write", "verified"])

    def test_verify_difference_fails_names_the_key_and_keeps_the_entry(self):
        RC.lookup_or_build("k", {"x": 1}, simple_build([]))
        key = self.entries()[0]
        before = (self.store / "entries" / key / "a.bin").read_bytes()
        with mock.patch.dict(os.environ, {"PDLANG_REFCACHE": "verify"}):
            with self.assertRaises(RC.RefCacheMismatch) as cm:
                RC.lookup_or_build("k", {"x": 1}, simple_build([], payload=b"payloaD"))
        msg = str(cm.exception)
        self.assertTrue(msg.startswith("REFCACHE VERIFY MISMATCH key=" + key), msg)
        self.assertIn("a.bin", msg)
        self.assertEqual((self.store / "entries" / key / "a.bin").read_bytes(), before, "never a silent overwrite")
        self.assertIn("mismatch", self.events())
        self.assertIn("verify_mismatches=1", RC.summary_line(str(self.stats)))

    def test_verify_artifact_set_difference_fails(self):
        RC.lookup_or_build("k", {"x": 1}, simple_build([]))
        with mock.patch.dict(os.environ, {"PDLANG_REFCACHE": "verify"}):
            with self.assertRaises(RC.RefCacheMismatch):
                RC.lookup_or_build("k", {"x": 1}, lambda: ({"a.bin": b"payload"}, True))

    def test_verify_without_entry_writes_one(self):
        with mock.patch.dict(os.environ, {"PDLANG_REFCACHE": "verify"}):
            RC.lookup_or_build("k", {"x": 1}, simple_build([]))
        self.assertEqual(len(self.entries()), 1)
        self.assertEqual(self.events(), ["miss", "write"])

    def test_verify_of_a_damaged_entry_is_a_failure_not_an_overwrite(self):
        RC.lookup_or_build("k", {"x": 1}, simple_build([]))
        key = self.entries()[0]
        (self.store / "entries" / key / "a.bin").write_bytes(b"xxxxxxx")
        with mock.patch.dict(os.environ, {"PDLANG_REFCACHE": "verify"}):
            with self.assertRaises(RC.RefCacheMismatch) as cm:
                RC.lookup_or_build("k", {"x": 1}, simple_build([]))
        self.assertIn(key, str(cm.exception))
        self.assertEqual((self.store / "entries" / key / "a.bin").read_bytes(), b"xxxxxxx")


class PdClosureTests(Base):
    def test_unrelated_siblings_do_not_enter_the_key(self):
        p = self.pd("main.pd", "#X obj 1 1 osc~ 440;\n")
        before = RC.pd_inputs(p)
        (self.pds / "other.pd").write_text("#X obj 1 1 noise~;\n")
        (self.pds / "notes.txt").write_text("hello")
        self.assertEqual(RC.pd_inputs(p), before)

    def test_abstraction_named_by_a_token_is_in_the_key_and_edits_change_it(self):
        p = self.pd("main.pd", "#X obj 1 1 myabs 3;\n")
        (self.pds / "myabs.pd").write_text("#X obj 1 1 +;\n")
        a = RC.pd_inputs(p)
        self.assertEqual([f[0] for f in a["files"]], ["main.pd", "myabs.pd"])
        (self.pds / "myabs.pd").write_text("#X obj 1 1 -;\n")
        self.assertNotEqual(RC.pd_inputs(p), a)

    def test_abstraction_appearing_later_changes_the_key(self):
        p = self.pd("main.pd", "#X obj 1 1 later;\n")
        a = RC.pd_inputs(p)
        (self.pds / "later.pd").write_text("#X obj 1 1 +;\n")
        self.assertNotEqual(RC.pd_inputs(p), a)

    def test_nested_abstractions_and_declared_paths(self):
        sub = self.pds / "lib"
        sub.mkdir()
        p = self.pd("main.pd", "#X declare -path lib;\n#X obj 1 1 outer;\n")
        (self.pds / "outer.pd").write_text("#X obj 1 1 inner;\n")
        (sub / "inner.pd").write_text("#X obj 1 1 +;\n")
        a = RC.pd_inputs(p)
        self.assertEqual([f[0] for f in a["files"]], ["lib/inner.pd", "main.pd", "outer.pd"])
        (sub / "inner.pd").write_text("#X obj 1 1 *;\n")
        self.assertNotEqual(RC.pd_inputs(p), a)

    def test_key_does_not_depend_on_the_absolute_location(self):
        p1 = self.pd("main.pd", "#X obj 1 1 myabs;\n")
        (self.pds / "myabs.pd").write_text("#X obj 1 1 +;\n")
        other = Path(self.tmp.name) / "elsewhere"
        other.mkdir()
        (other / "main.pd").write_text(p1.read_text())
        (other / "myabs.pd").write_text((self.pds / "myabs.pd").read_text())
        self.assertEqual(RC.pd_inputs(p1), RC.pd_inputs(other / "main.pd"))


def key_of_call(kind_inputs):
    kind, inputs = kind_inputs
    return RC.key_of({"kind": kind, "inputs": inputs, "base": RC.base_inputs()})


class KeyTests(Base):
    """Every key input changes the key; an unrelated file does not. The keys are the REAL ones built by
    the wired functions (the store is replaced by a recorder, hvcc by nothing)."""

    def native_key(self, p, sr=48000, bs=480, blocks=100, seed=None, build=0):
        got = []

        def rec(kind, inputs, b):
            got.append((kind, inputs))
            return {"out.f32": f32(0.0), "seeds.json": b"[]"}
        with mock.patch.object(RC, "lookup_or_build", rec):
            H.render_once_cached(p, Path(self.tmp.name) / "w", sr, bs, blocks, seed, None, build)
        return key_of_call(got[0])

    def emcc_key(self, p, sr=48000, bs=480, blocks=100, seed=None, build=0):
        got = []

        def rec(kind, inputs, b):
            got.append((kind, inputs))
            return {"out.f32": f32(0.0), "seeds.json": b"[]", "status.txt": b"OK"}
        with mock.patch.object(RC, "lookup_or_build", rec):
            E.render_once_emcc_cached(p, Path(self.tmp.name) / "w", Path(self.tmp.name), sr, bs, blocks, seed, None, build)
        return key_of_call(got[0])

    def ctl_key(self, p, iters=3, sr=None, cc="gcc", emcc=True, policy="ok-run"):
        got = []

        def rec(kind, inputs, b):
            got.append((kind, inputs))
            return {"ref.json": b'{"hv":{"stages":[],"enum":{}},"nat":[],"em":[]}'}
        with mock.patch.object(RC, "lookup_or_build", rec):
            CV.hvcc_ctl_ref(p, Path(self.tmp.name) / "w", iters, sr, cc, emcc, policy)
        return key_of_call(got[0])

    def gen_key(self, p, seed=None, src="analysis-v1"):
        got = []

        def rec(kind, inputs, b):
            got.append((kind, inputs))
            return {"info.json": b'{"seeds":[],"fma_calls":0,"analysis":[0,"ok"]}'}
        with mock.patch.object(RC, "lookup_or_build", rec):
            H.gen_info(p, Path(self.tmp.name) / "w", seed, lambda cpp: (0, "ok"), src)
        return key_of_call(got[0])

    def test_native_key_inputs(self):
        p = self.pd("main.pd", "#X obj 1 1 myabs;\n")
        (self.pds / "myabs.pd").write_text("#X obj 1 1 +;\n")
        base = self.native_key(p)
        self.assertEqual(self.native_key(p), base, "deterministic")
        changed = {
            "sr": self.native_key(p, sr=44100), "bs": self.native_key(p, bs=64),
            "blocks": self.native_key(p, blocks=7), "seed": self.native_key(p, seed=1),
            "seed2": self.native_key(p, seed=2), "build index": self.native_key(p, build=1),
        }
        self.assertEqual(len(set(changed.values()) | {base}), 7, changed)
        # unrelated files
        (self.pds / "unrelated.pd").write_text("#X obj 1 1 noise~;\n")
        (self.pds / "x.txt").write_text("y")
        self.assertEqual(self.native_key(p), base)
        # the .pd, then an abstraction it loads
        p.write_text("#X obj 1 1 myabs 2;\n")
        k_pd = self.native_key(p)
        self.assertNotEqual(k_pd, base)
        (self.pds / "myabs.pd").write_text("#X obj 1 1 -;\n")
        self.assertNotEqual(self.native_key(p), k_pd)

    def test_image_id_and_hvcc_tree_are_in_the_key(self):
        p = self.pd()
        base = self.native_key(p)
        with mock.patch.dict(os.environ, {"PDLANG_IMAGE_ID": "sha256:image-B"}):
            RC.reset_for_tests()
            self.assertNotEqual(self.native_key(p), base)
        RC.reset_for_tests()
        self.assertEqual(self.native_key(p), base)
        (self.hvcc / "hvcc" / "core.py").write_text("print('hvcc changed')\n")
        RC.reset_for_tests()
        self.assertNotEqual(self.native_key(p), base)
        (self.hvcc / "hvcc" / "core.py").write_text("print('hvcc')\n")
        (self.hvcc / "hvcc" / "__pycache__").mkdir()
        (self.hvcc / "hvcc" / "__pycache__" / "core.cpython-312.pyc").write_bytes(b"\0")
        RC.reset_for_tests()
        self.assertEqual(self.native_key(p), base, "bytecode caches are not part of the tree hash")
        # the checkout's commit (read from .git without the git binary) is part of the key as well
        (self.hvcc / ".git").mkdir()
        (self.hvcc / ".git" / "HEAD").write_text("1" * 40 + "\n")
        RC.reset_for_tests()
        self.assertNotEqual(self.native_key(p), base)
        self.assertEqual(RC._git_head(self.hvcc), "1" * 40)

    def test_code_files_are_in_the_key(self):
        p = self.pd()
        base = self.native_key(p)
        real = RC.file_sha
        for target in (H.DRIVER_C.name, "harness.py", "refcache.py"):
            def patched(path, target=target):
                v = real(path)
                return v + "x" if Path(path).name == target else v
            with mock.patch.object(RC, "file_sha", patched):
                RC.reset_for_tests()
                self.assertNotEqual(self.native_key(p), base, target)
        RC.reset_for_tests()
        self.assertEqual(self.native_key(p), base)

    def test_emcc_key_inputs(self):
        p = self.pd()
        base = self.emcc_key(p)
        self.assertNotEqual(base, self.native_key(p), "native and emcc entries never collide")
        self.assertNotEqual(self.emcc_key(p, sr=44100), base)
        self.assertNotEqual(self.emcc_key(p, seed=1), base)
        self.assertNotEqual(self.emcc_key(p, build=1), base)
        real = RC.file_sha

        def patched(path):
            v = real(path)
            return v + "x" if Path(path).name == "emcc_oracle.py" else v
        with mock.patch.object(RC, "file_sha", patched):
            self.assertNotEqual(self.emcc_key(p), base, "emcc_oracle.py is in the emcc key")
            self.assertEqual(self.native_key(p), self.native_key(p))
        with mock.patch.object(E, "EMCC", "/other/emcc"):
            self.assertNotEqual(self.emcc_key(p), base)

    def test_gen_info_key_inputs(self):
        p = self.pd("main.pd", "#X obj 1 1 noise~;\n")
        base = self.gen_key(p)
        self.assertNotEqual(self.gen_key(p, seed=1), base)
        self.assertNotEqual(self.gen_key(p, src="analysis-v2"), base, "the analysis code is in the key")
        p.write_text("#X obj 1 1 noise~ 2;\n")
        self.assertNotEqual(self.gen_key(p), base)

    def test_sweep_gen_facts_key_follows_the_b31_analysis(self):
        import sweep as SW
        p = self.pd("main.pd", "#X obj 1 1 noise~;\n")
        got = []

        def rec(kind, inputs, b):
            got.append(RC.key_of({"kind": kind, "inputs": inputs, "base": RC.base_inputs()}))
            return {"info.json": b'{"seeds":[],"fma_calls":0,"analysis":[0,"ok"]}'}
        with mock.patch.object(RC, "lookup_or_build", rec):
            SW.gen_facts(p, Path(self.tmp.name) / "w", None)
            SW.gen_facts(p, Path(self.tmp.name) / "w", None)
            with mock.patch.object(SW, "SIG_STMT_RE", __import__("re").compile(r"^(__hv_\w+)\((.*)\);\s*$")):
                SW.gen_facts(p, Path(self.tmp.name) / "w", None)
        self.assertEqual(got[0], got[1])
        self.assertNotEqual(got[0], got[2], "a changed pattern of the dead-fma pass changes the key")

    def test_ctl_key_inputs(self):
        p = self.pd("main.pd", "#X obj 1 1 print;\n")
        base = self.ctl_key(p)
        self.assertEqual(len({base, self.ctl_key(p, iters=4), self.ctl_key(p, sr="44100"), self.ctl_key(p, cc="clang"),
                              self.ctl_key(p, emcc=False), self.ctl_key(p, policy="never"),
                              self.ctl_key(p, policy="always")}), 7)
        p.write_text("#X obj 1 1 print x;\n")
        self.assertNotEqual(self.ctl_key(p), base)

    def test_ctl_key_follows_the_control_route_code(self):
        p = self.pd("main.pd", "#X obj 1 1 print;\n")
        base = self.ctl_key(p)
        with mock.patch.object(CV, "HVCC_SCRIPT", CV.HVCC_SCRIPT + "# changed\n"):
            self.assertNotEqual(self.ctl_key(p), base, "the hvcc driver script is in the key")
        with mock.patch.object(CV, "C_FLAGS", ["-std=gnu11"]):
            self.assertNotEqual(self.ctl_key(p), base, "the compile flags are in the key")
        tm = Path(self.tmp.name) / "template.c"
        tm.write_text("int main(){return 0;}")
        with mock.patch.object(CV, "TEMPLATE_MAIN", tm):
            k1 = self.ctl_key(p)
            tm.write_text("int main(){return 1;}")
            self.assertNotEqual(self.ctl_key(p), k1, "the template main is in the key")
        self.assertEqual(self.ctl_key(p), base)


class WiredEquivalenceTests(Base):
    """off == miss == hit for each wired function, with hvcc replaced by a fake."""

    def run_modes(self, fn):
        with mock.patch.dict(os.environ, {"PDLANG_REFCACHE": "off"}):
            off = fn()
        miss = fn()
        hit = fn()
        with mock.patch.dict(os.environ, {"PDLANG_REFCACHE": "verify"}):
            ver = fn()
        return off, miss, hit, ver

    def test_native_render(self):
        p = self.pd()
        calls = []

        def fake_render_once(pd, work, sr, bs, blocks, seed=None, seeds_out=None):
            calls.append(1)
            work.mkdir(parents=True, exist_ok=True)
            (work / "out.f32").write_bytes(f32(0.5, -0.25, 1e-30, float("nan")))
            if seeds_out is not None:
                seeds_out.append([] if seed is None else [11, 22])
            return H.read_f32(work / "out.f32")
        with mock.patch.object(H, "render_once", fake_render_once):
            def go():
                so = []
                v = H.render_n(p, 1, 48000, 480, 1, Path(self.tmp.name) / "s", 3, so)
                return f32(*v[0]), so
            off, miss, hit, ver = self.run_modes(go)
        self.assertEqual(off, miss)
        self.assertEqual(miss, hit)
        self.assertEqual(hit, ver)
        self.assertEqual(off[1], [[11, 22]])
        self.assertEqual(len(calls), 3, "off + miss + verify build; the hit does not")

    def test_repeated_builds_are_always_fresh_native_and_emcc(self):
        """Build index >= 1 (harness.py --n K, emcc_oracle.py --n K) is never read or stored; index 0 is."""
        p = self.pd()
        counter = []

        def fake_render_once(pd, work, sr, bs, blocks, seed=None, seeds_out=None):
            counter.append(1)
            work.mkdir(parents=True, exist_ok=True)
            (work / "out.f32").write_bytes(f32(float(len(counter))))
            if seeds_out is not None:
                seeds_out.append([7])
            return [float(len(counter))]

        def fake_emcc(pd, work, scratch, sr, bs, blocks, seed=None, seeds_out=None):
            counter.append(1)
            work.mkdir(parents=True, exist_ok=True)
            (work / "out.f32").write_bytes(f32(float(len(counter))))
            if seeds_out is not None:
                seeds_out.append([7])
            return [float(len(counter))], "OK"
        s = Path(self.tmp.name) / "s"
        with mock.patch.object(H, "render_once", fake_render_once), mock.patch.object(E, "render_once_emcc", fake_emcc):
            for fn in (lambda: H.render_n(p, 3, 48000, 480, 1, s, 3, None),
                       lambda: E.render_n_emcc(p, 3, 48000, 480, 1, s, 3, None)[0]):
                self.store_reset()
                a = fn()
                b = fn()
                self.assertEqual(a[0], b[0], "build 0 is stored")
                self.assertEqual(len({a[1][0], b[1][0], a[2][0], b[2][0]}), 4, "builds 1 and 2 are always fresh")
                self.assertEqual(len(self.entries()), 1)
                self.assertEqual(self.events(), ["miss", "write", "bypass", "bypass", "hit", "bypass", "bypass"])

    def store_reset(self):
        for e in list((self.store / "entries").iterdir()) if (self.store / "entries").is_dir() else []:
            shutil.rmtree(e)
        if self.stats.exists():
            self.stats.unlink()

    def test_native_render_random_draw_is_never_stored(self):
        p = self.pd()

        def fake_render_once(pd, work, sr, bs, blocks, seed=None, seeds_out=None):
            work.mkdir(parents=True, exist_ok=True)
            (work / "out.f32").write_bytes(f32(1.0))
            if seeds_out is not None:
                seeds_out.append([5])  # a cRandom_init and no pinned seed
            return [1.0]
        with mock.patch.object(H, "render_once", fake_render_once):
            H.render_n(p, 1, 48000, 480, 1, Path(self.tmp.name) / "s", None, None)
            H.render_n(p, 1, 48000, 480, 1, Path(self.tmp.name) / "s", None, None)
        self.assertEqual(self.entries(), [])
        self.assertEqual(self.events(), ["miss", "bypass", "miss", "bypass"])

    def test_emcc_render_and_status(self):
        p = self.pd()

        def fake(pd, work, scratch, sr, bs, blocks, seed=None, seeds_out=None):
            work.mkdir(parents=True, exist_ok=True)
            (work / "out.f32").write_bytes(f32(0.125, 2.0))
            if seeds_out is not None:
                seeds_out.append([9])
            return [0.125, 2.0], "OK channels=2 frames=1"
        with mock.patch.object(E, "render_once_emcc", fake):
            def go():
                so = []
                r, st = E.render_n_emcc(p, 1, 48000, 480, 1, Path(self.tmp.name) / "s", 1, so)
                return r, st, so
            off, miss, hit, ver = self.run_modes(go)
        self.assertEqual(off, miss)
        self.assertEqual(miss, hit)
        self.assertEqual(hit, ver)
        self.assertEqual(off[1], "OK channels=2 frames=1")

    def test_gen_info(self):
        p = self.pd()
        n = []

        def fake_gen(pd, out_dir, seed=None):
            n.append(1)
            c = out_dir / "c"
            c.mkdir(parents=True)
            # hvcc names objects with a fresh random id per build: the text differs, the analysis must not
            ident = "X%d" % len(n)
            (c / "Heavy_heavy.cpp").write_text("cRandom_init(&cRandom_%s, 42);\n__hv_fma_f(a,b,c);\n__hv_fma_f(d,e,f);\n" % ident)
            (c / "Heavy_heavy.hpp").write_text("__hv_fma_f(x);\n")
            return c
        with mock.patch.object(H, "hvcc_generate_c", fake_gen):
            def go():
                return H.gen_info(p, Path(self.tmp.name) / "g", 1, lambda cpp: (cpp.count("__hv_fma_f"), "ok"), "src-v1")
            off, miss, hit, ver = self.run_modes(go)
        self.assertEqual(off, {"seeds": [42], "fma_calls": 2, "analysis": [2, "ok"]})
        self.assertEqual(off, miss)
        self.assertEqual(miss, hit)
        self.assertEqual(hit, ver)

    def test_ctl_ref_policies(self):
        p = self.pd("main.pd", "#X obj 1 1 print;\n")
        tm = Path(self.tmp.name) / "template.c"
        tm.write_text("hv_heavy_new(48000.0);\n")
        log = []
        HV_OK = {"stages": [{"stage": "pd2hv", "has_error": False, "errors": [], "warnings": [["W", "w", 1]]}], "enum": {"W": 1}}
        HV_BAD = {"stages": [{"stage": "pd2hv", "has_error": True, "errors": [["E", "boom", 2]], "warnings": []}], "enum": {"E": 2}}
        state = {"hv": HV_OK}

        def fake_run_hvcc(pd, out):
            log.append("hvcc")
            if out.exists():
                shutil.rmtree(out)
            (out / "c").mkdir(parents=True)
            (out / "c" / "Heavy_heavy.cpp").write_text("// no random\n")
            return json.loads(json.dumps(state["hv"]))

        def fake_build_heavy(c_dir, exe, flavour, cc):
            log.append("build")

        def fake_run(cmd, cwd, timeout=600):
            return cmd

        def fake_lines(r, what):
            return ["line é", "iters=" + r[-1]]

        def fake_emcc_trace(c_dir, work, iters):
            return ["em", str(iters)]

        with mock.patch.object(CV, "run_hvcc", fake_run_hvcc), \
                mock.patch.object(CV, "TEMPLATE_MAIN", tm), \
                mock.patch.object(CV, "build_heavy", fake_build_heavy), \
                mock.patch.object(CV, "_run", fake_run), \
                mock.patch.object(CV, "_lines", fake_lines), \
                mock.patch.object(CV, "hvcc_emcc_trace", fake_emcc_trace):
            def go(policy="ok-run", sr=None, emcc=True):
                return lambda: CV.hvcc_ctl_ref(p, Path(self.tmp.name) / "w", 4, sr, "gcc", emcc, policy)
            for policy in ("ok-run", "always", "never"):
                off, miss, hit, ver = self.run_modes(go(policy))
                self.assertEqual(off, miss, policy)
                self.assertEqual(miss, hit, policy)
                self.assertEqual(hit, ver, policy)
                if policy == "never":
                    self.assertEqual(off[1:], (None, None))
                else:
                    self.assertEqual(off[1], ["line é", "iters=4"])
                    self.assertEqual(off[2], ["em", "4"])
            off, miss, hit, ver = self.run_modes(go("ok-run", sr="44100", emcc=False))
            self.assertEqual((off, miss, hit, ver), (off,) * 4)
            self.assertEqual(off[2], None)
            self.assertIn("44100.0", (Path(self.tmp.name) / "w" / "build" / "c" / "template.c").read_text())
            # a hvcc REJECT is a result: cached, and ok-run does not build
            state["hv"] = HV_BAD
            log.clear()
            p = self.pd("bad.pd", "#X obj 1 1 notanobject;\n")  # another patch = another key
            off, miss, hit, ver = self.run_modes(go("ok-run"))
            self.assertEqual(off, miss)
            self.assertEqual(miss, hit)
            self.assertEqual(off[1:], (None, None))
            self.assertNotIn("build", log)
            self.assertEqual(off[0]["stages"][0]["errors"][0], ["E", "boom", 2])


def resolve_inputs(inputs):
    return inputs() if callable(inputs) else inputs


EV = b"send 0000002a 0 1.0\nprocess 4\n"          # one 4-sample block: an audio render is 4 * 2 f32 = 8 floats
AUD = f32(*[0.25 * i for i in range(8)])
AUD2 = f32(*[-0.5 * i for i in range(8)])


class StepTwoBase(Base):
    """The param / desc / midi / fm-probe cached functions, hvcc replaced by fakes."""

    def setUp(self):
        super().setUp()
        self.c_dir = Path(self.tmp.name) / "hvcc_c"
        self.c_dir.mkdir()
        self.write_cpp("// no random here\n")
        self.work = Path(self.tmp.name) / "work"

    def write_cpp(self, text):
        (self.c_dir / "Heavy_heavy.cpp").write_text(text)

    def key_of_route(self, fn, arts):
        """The real key a wired function builds (the store is replaced by a recorder returning `arts`)."""
        got = []

        def rec(kind, inputs, b):
            got.append((kind, resolve_inputs(inputs)))
            return arts
        with mock.patch.object(RC, "lookup_or_build", rec):
            fn()
        return key_of_call(got[0])

    def run_modes(self, fn):
        with mock.patch.dict(os.environ, {"PDLANG_REFCACHE": "off"}):
            off = fn()
        miss = fn()
        hit = fn()
        with mock.patch.dict(os.environ, {"PDLANG_REFCACHE": "verify"}):
            ver = fn()
        return off, miss, hit, ver


class ParamRouteTests(StepTwoBase):
    VALS = {"hvN": ["a é", "b"], "info": ["i1"], "hvE": ["a é", "b"], "infoE": ["i1"], "seeds": ["--random-seed", "5"]}

    def fake_fresh(self, calls, vals=None, audio=True, emcc=True):
        def fresh(pd, work, cc, emc, ev, aud, seeds):
            calls.append((cc, emc, aud, seeds))
            v = dict(vals or self.VALS)
            if not emc:
                v["hvE"] = v["infoE"] = None
            if not seeds:
                v["seeds"] = []
            return v, (AUD if aud else None), (AUD2 if aud and emc else None), self.c_dir
        return fresh

    def ref(self, p, ev=EV, audio=True, emcc=True, seeds=True, cc="gcc"):
        return PV.hvcc_param_ref(p, self.work, cc, emcc, ev, audio, seeds)

    def arts(self, audio=True, emcc=True):
        a = {"ref.json": json.dumps(dict(self.VALS, hvE=self.VALS["hvE"] if emcc else None,
                                         infoE=self.VALS["infoE"] if emcc else None)).encode()}
        if audio:
            a["audio_n.f32"] = AUD
            if emcc:
                a["audio_e.f32"] = AUD
        return a

    def key(self, p, **kw):
        return self.key_of_route(lambda: self.ref(p, **kw), self.arts(kw.get("audio", True), kw.get("emcc", True)))

    def test_every_key_input_changes_the_key(self):
        p = self.pd("probe.pd", "#X obj 1 1 myabs;\n")
        (self.pds / "myabs.pd").write_text("#X obj 1 1 +;\n")
        base = self.key(p)
        self.assertEqual(self.key(p), base, "deterministic")
        changed = {"events": self.key(p, ev=b"send 0000002b 0 1.0\nprocess 4\n"), "cc": self.key(p, cc="clang"),
                   "emcc": self.key(p, emcc=False), "audio": self.key(p, audio=False),
                   "seeds": self.key(p, seeds=False)}
        self.assertEqual(len(set(changed.values()) | {base}), 6, changed)
        (self.pds / "unrelated.pd").write_text("#X obj 1 1 noise~;\n")
        (self.pds / "x.txt").write_text("y")
        self.assertEqual(self.key(p), base, "an unrelated sibling is not in the key")
        (self.pds / "myabs.pd").write_text("#X obj 1 1 -;\n")
        k_abs = self.key(p)
        self.assertNotEqual(k_abs, base, "an abstraction the patch loads is")
        p.write_text("#X obj 1 1 myabs 2;\n")
        self.assertNotEqual(self.key(p), k_abs, "the patch itself is")

    def test_the_seed_pin_is_in_the_key(self):
        p = self.pd("probe.pd", "#X obj 1 1 random 4;\n")
        base = self.key(p)
        pin = self.pds / "probe.hvseed.txt"
        pin.write_text("7\n")
        k7 = self.key(p)
        pin.write_text("8\n")
        k8 = self.key(p)
        self.assertEqual(len({base, k7, k8}), 3)
        pin.write_text("8 # a comment\n")
        self.assertEqual(self.key(p), k8, "only the seed counts")

    def test_driver_functions_flags_and_tools_are_in_the_key(self):
        p = self.pd("probe.pd")
        base = self.key(p)
        real = RC.file_sha

        def patched(path):
            v = real(path)
            return v + "x" if Path(path).name == "param_hv_main.c" else v
        with mock.patch.object(RC, "file_sha", patched):
            self.assertNotEqual(self.key(p), base, "param_hv_main.c")
        for name, repl in (("write_meta", lambda out, c_dir: 0), ("hvcc_seeds", lambda pd, c_dir: []),
                           ("hvcc_emcc", lambda c_dir, work, events: None),
                           ("decode_audio", lambda raw, blocks: None), ("run_hvcc_pinned", lambda a, b, c: {}),
                           ("hvcc_build", lambda pd, work, cc: None), ("_param_fresh", lambda *a: None)):
            with mock.patch.object(PV, name, repl):
                self.assertNotEqual(self.key(p), base, f"the source of PV.{name} is in the key")
        with mock.patch.object(CV, "run_hvcc", lambda a, b: {}):
            self.assertNotEqual(self.key(p), base, "cv.run_hvcc")
        with mock.patch.object(MV, "hvcc_native", lambda *a, **k: None):
            self.assertNotEqual(self.key(p), base, "mv.hvcc_native")
        with mock.patch.object(CV, "C_FLAGS", ["-std=gnu11"]):
            self.assertNotEqual(self.key(p), base, "compile flags")
        with mock.patch.object(CV, "HVCC_SCRIPT", CV.HVCC_SCRIPT + "# x\n"):
            self.assertNotEqual(self.key(p), base, "the hvcc driver script")
        with mock.patch.object(CV, "EMCC", "/other/emcc"):
            self.assertNotEqual(self.key(p), base, "emcc")
        self.assertEqual(self.key(p), base)
        self.assertNotEqual(self.key(p), self.key_of_route(lambda: PV.hvcc_desc_ref(p, self.work, "gcc"),
                                                          {"ref.json": b'{"info": []}'}), "param and desc never collide")

    def test_off_miss_hit_verify_are_the_same_and_off_never_opens_the_store(self):
        p = self.pd("probe.pd")
        for audio, emcc, seeds in ((True, True, True), (False, True, False), (False, False, True), (True, False, True)):
            calls = []
            with mock.patch.object(PV, "_param_fresh", self.fake_fresh(calls)):
                off, miss, hit, ver = self.run_modes(lambda: self.ref(p, audio=audio, emcc=emcc, seeds=seeds,
                                                                      cc="gcc" if audio else "clang"))
            self.assertEqual(off, miss)
            self.assertEqual(miss, hit)
            self.assertEqual(hit, ver)
            self.assertEqual(len(calls), 3, "off + miss + verify build; the hit does not")
            self.assertEqual(off.hvN, ["a é", "b"])
            self.assertEqual(off.seeds, ["--random-seed", "5"] if seeds else [])
            self.assertEqual(off.hvE, ["a é", "b"] if emcc else None)
            self.assertEqual(off.audio_n, PV.decode_audio(AUD, [4]) if audio else None)
            self.assertEqual(off.audio_e, PV.decode_audio(AUD2, [4]) if audio and emcc else None)
        with mock.patch.dict(os.environ, {"PDLANG_REFCACHE": "off"}), \
                mock.patch.object(PV, "_param_fresh", self.fake_fresh([])):
            before = self.snapshot_store()
            self.ref(p)
            self.assertEqual(self.snapshot_store(), before)

    def snapshot_store(self):
        return sorted(str(q.relative_to(self.store)) for q in self.store.rglob("*"))

    def test_random_draw_is_never_stored_but_a_pinned_one_is(self):
        p = self.pd("probe.pd")
        self.write_cpp("cRandom_init(&cRandom_ab12, 99);\n")
        calls = []
        with mock.patch.object(PV, "_param_fresh", self.fake_fresh(calls)):
            self.ref(p)
            self.ref(p)
            self.assertEqual((len(calls), self.entries()), (2, []))
            self.assertEqual(self.events(), ["miss", "bypass", "miss", "bypass"])
            (self.pds / "probe.hvseed.txt").write_text("3\n")
            self.ref(p)
            self.ref(p)
            self.assertEqual(len(calls), 3)
            self.assertEqual(len(self.entries()), 1, "pinned: a function of the key, stored")

    def test_a_failed_build_is_never_stored(self):
        p = self.pd("probe.pd")

        def boom(*a):
            raise RuntimeError("hvcc: hvcc-error pd2hv: boom")
        with mock.patch.object(PV, "_param_fresh", boom):
            with self.assertRaises(RuntimeError):
                self.ref(p)
        self.assertEqual(self.entries(), [])

    def test_verify_catches_a_changed_render(self):
        p = self.pd("probe.pd")
        with mock.patch.object(PV, "_param_fresh", self.fake_fresh([])):
            self.ref(p)
        changed = dict(self.VALS, hvN=["different"])
        with mock.patch.object(PV, "_param_fresh", self.fake_fresh([], vals=changed)), \
                mock.patch.dict(os.environ, {"PDLANG_REFCACHE": "verify"}):
            with self.assertRaises(RC.RefCacheMismatch):
                self.ref(p)

    def test_fresh_runs_the_hvcc_side_in_the_rows_order_with_the_same_commands(self):
        p = self.pd("probe.pd")
        log = []
        exe = Path(self.tmp.name) / "heavy_N"

        def fake_build(pd, work, cc):
            log.append(("build", cc))
            return self.c_dir, exe

        def fake_run(cmd, cwd, stdin=None, timeout=600):
            log.append(("run", [Path(c).name if c == str(exe) else c for c in cmd], stdin))
            return type("R", (), {"returncode": 0, "stdout": AUD if "audio" in cmd else b"x", "stderr": b""})()

        def fake_lines(r, what):
            log.append(("lines", what))
            return [what]

        def fake_emcc(c_dir, work, events):
            log.append(("emcc", events))
            return ["E-run"], ["E-info"], Path("/w/heavy_emcc.wasm")

        def fake_seeds(pd, c_dir):
            log.append(("seeds",))
            return ["--noise-seed", "1"]
        with mock.patch.object(PV, "hvcc_build", fake_build), mock.patch.object(PV.mv, "run", fake_run), \
                mock.patch.object(PV.mv, "lines", fake_lines), mock.patch.object(PV, "hvcc_emcc", fake_emcc), \
                mock.patch.object(PV, "hvcc_seeds", fake_seeds):
            vals, raw_n, raw_e, c_dir = PV._param_fresh(p, self.work, "gcc", True, EV, True, True)
        self.assertEqual([e[0] for e in log if e[0] != "lines"],
                         ["build", "run", "run", "emcc", "seeds", "run", "run"])
        self.assertEqual(vals, {"hvN": ["hvcc NONE run"], "info": ["hvcc info"], "hvE": ["E-run"],
                                "infoE": ["E-info"], "seeds": ["--noise-seed", "1"]})
        self.assertEqual((raw_n, raw_e, c_dir), (AUD, AUD, self.c_dir))
        runs = [e for e in log if e[0] == "run"]
        self.assertEqual(runs[0][1:], (["heavy_N"], EV))
        self.assertEqual(runs[1][1:], (["heavy_N", "info"], None))
        self.assertEqual(runs[2][1:], (["heavy_N", "audio"], EV))
        self.assertEqual(runs[3][1][1:], ["run", "/w/heavy_emcc.wasm", "audio"])
        log.clear()
        with mock.patch.object(PV, "hvcc_build", fake_build), mock.patch.object(PV.mv, "run", fake_run), \
                mock.patch.object(PV.mv, "lines", fake_lines), mock.patch.object(PV, "hvcc_emcc", fake_emcc), \
                mock.patch.object(PV, "hvcc_seeds", fake_seeds):
            vals, raw_n, raw_e, _ = PV._param_fresh(p, self.work, "clang", False, EV, False, False)
        self.assertEqual([e[0] for e in log if e[0] != "lines"], ["build", "run", "run"])
        self.assertEqual((vals["hvE"], vals["infoE"], vals["seeds"], raw_n, raw_e), (None, None, [], None, None))

    def test_a_malformed_audio_stream_is_an_error_and_never_stored(self):
        p = self.pd("probe.pd")
        exe = Path(self.tmp.name) / "heavy_N"

        def fake_run(cmd, cwd, stdin=None, timeout=600):
            return type("R", (), {"returncode": 0, "stdout": b"\0" * 12 if "audio" in cmd else b"x", "stderr": b""})()
        with mock.patch.object(PV, "hvcc_build", lambda pd, work, cc: (self.c_dir, exe)), \
                mock.patch.object(PV.mv, "run", fake_run), mock.patch.object(PV.mv, "lines", lambda r, w: [w]):
            with self.assertRaises(RuntimeError):
                self.ref(p, emcc=False)
        self.assertEqual(self.entries(), [])

    def test_audio_cols_reads_hvcc_audio_from_the_ref(self):
        p = self.pd("probe.pd")
        ref = PV.ParamRef(hvN=[], info=[], hvE=[], infoE=[], audio_n=PV.decode_audio(AUD, [4]),
                          audio_e=PV.decode_audio(AUD, [4]))
        row = PV.Row(name="probe", pd=str(p), kind="audio")
        PV.audio_cols(row, p, self.work, EV, ref, None)
        self.assertEqual((row.cols["hvG"], row.cols["hvNE"]), ("MATCH", "inf"))
        ref = PV.ParamRef(hvN=[], info=[], audio_n=PV.decode_audio(AUD, [4]))
        row = PV.Row(name="probe", pd=str(p), kind="audio")
        PV.audio_cols(row, p, self.work, EV, ref, None)
        self.assertNotIn("hvNE", row.cols, "no emcc render: no hvcc native-vs-emcc column")

    def test_desc_ref(self):
        p = self.pd("owl.pd")
        calls = []

        def fresh(pd, work, cc):
            calls.append(1)
            return ["info é", "i2"], self.c_dir
        with mock.patch.object(PV, "_desc_fresh", fresh):
            off, miss, hit, ver = self.run_modes(lambda: PV.hvcc_desc_ref(p, self.work, "gcc"))
            self.assertEqual((off, miss, hit, ver), (["info é", "i2"],) * 4)
            self.assertEqual(len(calls), 3)
            self.assertEqual(len(self.entries()), 1)
            self.write_cpp("cRandom_init(&cRandom_zz, 1);\n")
            p2 = self.pd("owl2.pd")
            PV.hvcc_desc_ref(p2, self.work, "gcc")
            PV.hvcc_desc_ref(p2, self.work, "gcc")
            self.assertEqual(len(self.entries()), 1, "a random draw is not stored")
        base = self.key_of_route(lambda: PV.hvcc_desc_ref(p, self.work, "gcc"), {"ref.json": b'{"info": []}'})
        self.assertNotEqual(base, self.key_of_route(lambda: PV.hvcc_desc_ref(p, self.work, "clang"),
                                                    {"ref.json": b'{"info": []}'}))
        with mock.patch.object(PV, "write_meta", lambda out, c_dir: 0):
            self.assertNotEqual(base, self.key_of_route(lambda: PV.hvcc_desc_ref(p, self.work, "gcc"),
                                                        {"ref.json": b'{"info": []}'}))


class MidiRouteTests(StepTwoBase):
    def setUp(self):
        super().setUp()
        self.main = Path(self.tmp.name) / "midi_hv_main.c"
        self.main.write_text("int main(){return 0;}")

    def fake_fresh(self, calls, hvn=("send é", "x")):
        def fresh(pd, work, hv_main, ev, cc, emcc):
            calls.append((hv_main.name, cc, emcc))
            return list(hvn), (["e1"] if emcc else None), self.c_dir
        return fresh

    def ref(self, p, ev=EV, cc="gcc", emcc=True, main=None):
        return MV.hvcc_midi_ref(p, self.work, main or self.main, ev, cc, emcc)

    def key(self, p, **kw):
        return self.key_of_route(lambda: self.ref(p, **kw), {"ref.json": b'{"hvN": [], "hvE": []}'})

    def test_every_key_input_changes_the_key(self):
        p = self.pd("m.pd", "#X obj 1 1 notein;\n")
        base = self.key(p)
        self.assertEqual(self.key(p), base)
        self.assertEqual(len({base, self.key(p, ev=EV + EV), self.key(p, cc="clang"), self.key(p, emcc=False)}), 4)
        self.main.write_text("int main(){return 1;}")
        self.assertNotEqual(self.key(p), base, "the driver .c is in the key")
        self.main.write_text("int main(){return 0;}")
        self.assertEqual(self.key(p), base)
        elsewhere = Path(self.tmp.name) / "elsewhere"
        elsewhere.mkdir()
        (elsewhere / "midi_hv_main.c").write_text("int main(){return 0;}")
        self.assertEqual(self.key(p, main=elsewhere / "midi_hv_main.c"), base, "the driver's bytes, not its location")
        out = Path(self.tmp.name) / "midi_out_hv_main.c"
        out.write_text("int main(){return 0;}")
        self.assertNotEqual(self.key(p, main=out), base, "the midi and midi_out drivers never share an entry")
        for name, repl in (("hvcc_c", lambda pd, work: work), ("hvcc_native", lambda *a, **k: None),
                           ("hvcc_emcc", lambda *a, **k: None), ("_midi_fresh", lambda *a: None),
                           ("run", lambda *a, **k: None), ("lines", lambda r, w: [])):
            with mock.patch.object(MV, name, repl):
                self.assertNotEqual(self.key(p), base, f"the source of MV.{name} is in the key")
        with mock.patch.object(CV, "judge_notifs", lambda c, h: ("ok", "")):
            self.assertNotEqual(self.key(p), base)
        with mock.patch.object(CV, "CXX_FLAGS", ["-std=c++17"]):
            self.assertNotEqual(self.key(p), base)
        p.write_text("#X obj 1 1 noteout;\n")
        self.assertNotEqual(self.key(p), base)

    def test_off_miss_hit_verify_are_the_same(self):
        p = self.pd("m.pd")
        for emcc in (True, False):
            calls = []
            with mock.patch.object(MV, "_midi_fresh", self.fake_fresh(calls)):
                off, miss, hit, ver = self.run_modes(lambda: self.ref(p, emcc=emcc))
            self.assertEqual((off, miss, hit, ver), ((["send é", "x"], ["e1"] if emcc else None),) * 4)
            self.assertEqual(len(calls), 3)
        self.assertEqual(len(self.entries()), 2)
        with mock.patch.dict(os.environ, {"PDLANG_REFCACHE": "off"}), \
                mock.patch.object(MV, "_midi_fresh", self.fake_fresh([])):
            before = sorted(str(q) for q in self.store.rglob("*"))
            self.ref(p)
            self.assertEqual(sorted(str(q) for q in self.store.rglob("*")), before)

    def test_random_draw_is_never_stored_and_a_failure_neither(self):
        p = self.pd("m.pd")
        self.write_cpp("cRandom_init(&cRandom_q, 4);\n")
        with mock.patch.object(MV, "_midi_fresh", self.fake_fresh([])):
            self.ref(p)
        self.assertEqual((self.entries(), self.events()), ([], ["miss", "bypass"]))

        def boom(*a):
            raise RuntimeError("hvcc: hvcc-error")
        with mock.patch.object(MV, "_midi_fresh", boom), self.assertRaises(RuntimeError):
            self.ref(p)
        self.assertEqual(self.entries(), [])

    def test_fresh_order_and_arguments(self):
        p = self.pd("m.pd")
        log = []
        exe = Path(self.tmp.name) / "heavy_N"
        with mock.patch.object(MV, "hvcc_c", lambda pd, work: log.append("c") or self.c_dir), \
                mock.patch.object(MV, "hvcc_native", lambda c, w, m, cc: log.append(("native", m.name, cc)) or exe), \
                mock.patch.object(MV, "run", lambda cmd, cwd, stdin=None: log.append(("run", stdin)) or "R"), \
                mock.patch.object(MV, "lines", lambda r, w: log.append(("lines", w)) or ["n"]), \
                mock.patch.object(MV, "hvcc_emcc", lambda c, w, ev, m: log.append(("emcc", m.name)) or ["e"]):
            self.assertEqual(MV._midi_fresh(p, self.work, self.main, EV, "clang", True), (["n"], ["e"], self.c_dir))
        self.assertEqual(log, ["c", ("native", "midi_hv_main.c", "clang"), ("run", EV), ("lines", "hvcc NONE run"),
                               ("emcc", "midi_hv_main.c")])

    def test_run_row_uses_the_store_except_for_verbatim(self):
        p = self.pd("m.pd")
        (self.pds / "m.golden.txt").write_text("send é\nx\n")
        ev = self.pds / "ev.txt"
        ev.write_bytes(EV)
        seen = []
        with mock.patch.object(MV, "_midi_fresh", self.fake_fresh(seen)):
            row = MV.run_row(MV.Row(name="m", pd=str(p)), None, ev, Path(self.tmp.name) / "s", "gcc", False, None)
            self.assertEqual((row.status, row.cols["hvN=G"]), ("HVCC-OK", "MATCH"))
            row = MV.run_row(MV.Row(name="m", pd=str(p)), None, ev, Path(self.tmp.name) / "s", "gcc", False, None)
            self.assertEqual((row.status, len(seen), len(self.entries())), ("HVCC-OK", 1, 1), "the second row is a hit")
            row = MV.run_row(MV.Row(name="mo", pd=str(p), suite="midi_out"), None, ev, Path(self.tmp.name) / "s",
                             "gcc", True, None)
            self.assertEqual((seen[-1][0], row.traces["hvcc_emcc"]), ("midi_out_hv_main.c", ["e1"]))
            # --verbatim: the C dir is needed, so the store is not used (the fake is called directly, no new entry)
            n = len(self.entries())
            with mock.patch.object(MV, "make_mid", lambda mf, w: ev), \
                    mock.patch.object(MV, "hvcc_native", lambda *a, **k: Path("/bin/true")), \
                    mock.patch.object(MV, "run", lambda *a, **k: None), \
                    mock.patch.object(MV, "lines", lambda r, w: ["send é", "x"]):
                row = MV.run_row(MV.Row(name="mv", pd=str(p)), None, ev, Path(self.tmp.name) / "s", "gcc", False,
                                 Path(self.tmp.name))
            self.assertEqual(len(self.entries()), n)
            self.assertEqual(row.cols.get("hvT=N"), "MATCH")


class FmProbeTests(StepTwoBase):
    def setUp(self):
        super().setUp()
        self.p = self.pd("FM.pd")

    def patched(self, hv="compiles", seeds=("--noise-seed", "3"), exc=None, cpp="// plain\n"):
        calls = []

        def result(pd, work):
            calls.append("hvcc")
            c = work / "hvcc_probe" / "c"
            c.mkdir(parents=True, exist_ok=True)
            (c / "Heavy_heavy.cpp").write_text(cpp)
            return hv

        def seeds_fn(pd, c_dir):
            calls.append("seeds")
            if exc is not None:
                raise exc
            return list(seeds)
        self.calls = calls
        return mock.patch.object(FM, "hvcc_result", result), mock.patch.object(PV, "hvcc_seeds", seeds_fn)

    def go(self):
        return FM.hvcc_probe_ref(self.p, self.work)

    def test_off_miss_hit_verify_are_the_same(self):
        a, b = self.patched()
        with a, b:
            off, miss, hit, ver = self.run_modes(self.go)
        self.assertEqual((off, miss, hit, ver), (("compiles", ["--noise-seed", "3"], None, None),) * 4)
        self.assertEqual(self.calls.count("hvcc"), 3)
        self.assertEqual(len(self.entries()), 1)

    def test_only_a_compiling_deterministic_patch_with_a_clean_mapping_is_stored(self):
        for kw, want in (({"hv": "hvcc-error pd2hv: boom"}, ("hvcc-error pd2hv: boom", [], None, None)),
                         ({"exc": RuntimeError("seed mapping: cRandom_ab12 ...")},
                          ("compiles", [], "seed mapping: cRandom_ab12 ...", None)),
                         ({"exc": KeyError("odd")}, ("compiles", [], None, "'odd'")),
                         ({"cpp": "cRandom_init(&cRandom_k, 5);\n"}, ("compiles", ["--noise-seed", "3"], None, None))):
            a, b = self.patched(**kw)
            with a, b:
                self.assertEqual(self.go(), want)
                self.assertEqual(self.go(), want)
            self.assertEqual(self.entries(), [], kw)
            self.assertEqual(self.calls.count("hvcc"), 2, "rebuilt every time")

    def test_key(self):
        a, b = self.patched()
        inputs = {"ref.json": b'{"hv": "compiles", "seeds": [], "seed_err": null, "seed_exc": null}'}
        with a, b:
            base = self.key_of_route(self.go, inputs)
            self.assertEqual(self.key_of_route(self.go, inputs), base)
            self.p.write_text("#X obj 1 1 +;\n")
            self.assertNotEqual(self.key_of_route(self.go, inputs), base)
            self.p.write_text("#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 440;\n")
            self.assertEqual(self.key_of_route(self.go, inputs), base)
            with mock.patch.object(PV, "structural_seed_order", lambda d, c: None):
                self.assertNotEqual(self.key_of_route(self.go, inputs), base)
            with mock.patch.object(FM, "_probe_fresh", lambda pd, work: None):
                self.assertNotEqual(self.key_of_route(self.go, inputs), base)


class FmParityTests(StepTwoBase):
    def test_parity_takes_every_hvcc_value_from_the_param_ref(self):
        p = self.pd("FM.pd")
        asked = []
        L = [0.5, -0.25, 0.0, 0.125]
        ref = PV.ParamRef(hvN=["x"], info=["i"], hvE=["x"], infoE=["i"], seeds=["--noise-seed", "9"],
                          audio_n=(L, [0.0] * 4), audio_e=(L, [0.0] * 4))
        pdl = {"nat": ["x"], "nat_info": ["i"], "wasm": ["x"]}

        def fake_ref(pd, work, cc, emcc, ev, audio, seeds):
            asked.append((cc, emcc, audio, seeds))
            return ref
        seeds_seen = []

        def fake_build(bin_path, pd, work, ev, seeds=()):
            seeds_seen.append(list(seeds))
            return pdl, "OK"
        aud = lambda cmd, work, ev, blocks, what: (L, [0.0] * 4)  # noqa: E731 -- pdlang's own renders
        with mock.patch.object(PV, "hvcc_param_ref", fake_ref), mock.patch.object(PV, "pdlang_build", fake_build), \
                mock.patch.object(PV, "audio_run", aud):
            line = FM.parity(Path("/bin/true"), p, self.work, True)
        self.assertEqual(asked, [("gcc", True, True, True)])
        self.assertEqual(seeds_seen, [["--noise-seed", "9"]], "pdlang gets the seeds that came with the hvcc render")
        self.assertTrue(line.startswith("PARITY MATCH natH=MATCH descN=MATCH arm=OK aN=inf wasmE=MATCH aW=inf"), line)
        self.assertIn("Lpeak=0.5 Lnz=3", line)


if __name__ == "__main__":
    unittest.main()
