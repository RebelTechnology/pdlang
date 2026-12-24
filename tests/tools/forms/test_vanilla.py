#!/usr/bin/env python3
"""Self-test of tests/tools/forms/vanilla.py's suite writer (stdlib only, any host, no Pd and no pdlang: ci/run.sh quick
runs it): the keep rules by which a measurement that changes nothing writes no change to tests/cases/vanilla.mk and the
deviations block (keep_old), on a fabricated measurement of one box, and the reader of the row file (read_old_suite)
on the committed tests/cases/vanilla.mk, and the refusal of a `--pdsrc` that is not Pd's source (pdsrc_refusal).
  python3 tests/tools/forms/test_vanilla.py
"""
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import vanilla  # noqa: E402

BOX = "until"
H_BOX = "`until` (object 4): hvcc mode refuses the box"
A_TEXT = ("`until` (object 4): a bang whose loop no bang into the right inlet stops within 100000 control messages "
          "at compile time (round 100000) is not supported by the static loadbang schedule (Pd loops until that "
          "bang; never stopped, Pd hangs)")
Q_TEXT = ("`until` (object 4): a bang starts a loop that nothing in the patch stops (no path reaches its right "
          "inlet); Pd runs it about 4 billion times, which stops the audio; send it a count, or connect a stop to "
          "its right inlet")
Q_PIN = "`until` (object 4): a bang starts a loop that nothing in the patch stops (no path reaches its right inlet)"
HAND = "a hand-written reason"
HAND_REF = "docs/DESIGN-control-runtime.md (100.5)"


def cell(text):
    """The tsv cell classify() makes of a first error (cut at 200 characters)."""
    return vanilla.cell_text(text)[:200]


def measurement(box_libpd="lowered", args_text=A_TEXT, q_text=Q_TEXT, args_queue=False):
    """One created box: its box probe refused in hvcc mode (`box_libpd` in libpd mode, lowered in pdlang mode), its
    args probe refused in every mode (or, with `args_queue`, lowered on the queue route only in the pd modes), its
    queue probe refused with `q_text` (compiles with `args_queue`)."""
    texts = {("box", "hvcc"): H_BOX, ("args", "hvcc"): args_text}
    r = {"pd": "created", "probes": {"box": "#N box\n", "args": "#N args\n", "q": "#N q\n"},
         "hvcc mode": "refused: " + H_BOX, "libpd mode": "lowered", "pdlang mode": "lowered",
         "args hvcc mode": cell(args_text), "q": {"hvcc mode": cell(q_text)}, "texts": texts}
    texts[("q", "hvcc")] = q_text
    if box_libpd != "lowered":
        r["libpd mode"] = cell(box_libpd)
        texts[("box", "libpd")] = box_libpd
    for m in ("libpd", "pdlang"):
        texts[("args", m)] = args_text
        if args_queue:
            r[f"args {m} mode"] = vanilla.QUEUE_LOWERED
            r["q"][f"{m} mode"] = "lowered"
        else:
            r[f"args {m} mode"] = cell(args_text)
            r["q"][f"{m} mode"] = cell(q_text)
            texts[("q", m)] = q_text
    return r


def write(r, old=({}, {}), scope=None):
    """-> (row file text, {row: deviations line}, {row: (check, text)}) of the measurement `r`, with `scope`
    (scope_names()'s map; default: the box is in scope)."""
    files, mk, devs, bad, _ = vanilla.suite_rows([BOX], [r], scope or {}, {}, old)
    assert not bad, bad
    checks, _ = vanilla.read_old_suite(mk, "")
    return mk, {d.split("\t")[0]: d for d in devs}, checks


def old_of(mk, devs):
    """read_old_suite's pair of a row file text and its deviations lines."""
    block = "\n".join([vanilla.DEV_BEGIN] + list(devs.values()) + [vanilla.DEV_END])
    return vanilla.read_old_suite(mk, "x\tcompiles\tother\t-\n" + block + "\nafter\trefused\toutside\t-\n")


def edit(devs, row, reason, ref):
    out = dict(devs)
    out[row] = f"{row}\trefused\t{reason}\t{ref}"
    return out


class KeepTest(unittest.TestCase):
    def setUp(self):
        self.mk, self.devs, self.checks = write(measurement())

    def test_a_fresh_write_has_the_whole_messages_and_the_generic_reasons(self):
        self.assertEqual(self.checks["pvan_until_q-libpd"], ("refused", Q_TEXT))
        self.assertEqual(self.checks["pvan_until_a-pdlang"], ("refused", A_TEXT))
        self.assertEqual(self.checks["pvan_until-libpd"], ("compiles", None))
        self.assertIn("is not lowered yet in libpd mode", self.devs["pvan_until_a-libpd"])
        self.assertNotIn("pvan_until-libpd", self.devs)

    def test_writing_the_same_measurement_again_changes_nothing(self):
        mk, devs, _ = write(measurement(), old_of(self.mk, self.devs))
        self.assertEqual((mk, devs), (self.mk, self.devs))

    def test_a_hand_written_reason_of_a_row_still_refused_stays(self):
        hand = edit(self.devs, "pvan_until_a-libpd", HAND, HAND_REF)
        hand = edit(hand, "pvan_until_q-pdlang", HAND + " (q)", HAND_REF)
        mk, devs, _ = write(measurement(), old_of(self.mk, hand))
        self.assertEqual(devs, hand)
        self.assertEqual(mk, self.mk)

    def test_a_pin_the_new_first_error_still_holds_stays(self):
        old_mk = self.mk.replace(vanilla.mk_quote(Q_TEXT), vanilla.mk_quote(Q_PIN))
        self.assertNotEqual(old_mk, self.mk)
        mk, _, checks = write(measurement(), old_of(old_mk, self.devs))
        self.assertEqual(mk, old_mk)
        for m in vanilla.MODES:
            self.assertEqual(checks[f"pvan_until_q-{m}"], ("refused", Q_PIN))

    def test_a_pin_the_new_first_error_does_not_hold_is_replaced(self):
        old_mk = self.mk.replace(vanilla.mk_quote(Q_TEXT), vanilla.mk_quote("`until` (object 4): another refusal"))
        mk, _, checks = write(measurement(), old_of(old_mk, self.devs))
        self.assertEqual(mk, self.mk)
        self.assertEqual(checks["pvan_until_q-libpd"], ("refused", Q_TEXT))

    def test_a_pin_shorter_than_its_cell_is_replaced(self):
        # validate.py holds a box or args row's pin to start its cell: a prefix of the message shorter than the cell
        # (cut at 200 characters) would fail it, so the whole message is written; a pin as long as the cell stays.
        short, long_ = A_TEXT[:60], A_TEXT[:195]
        mk, _, checks = write(measurement(), old_of(self.mk.replace(vanilla.mk_quote(A_TEXT), vanilla.mk_quote(short)),
                                                     self.devs))
        self.assertEqual(checks["pvan_until_a-libpd"], ("refused", A_TEXT))
        self.assertEqual(mk, self.mk)
        _, _, checks = write(measurement(), old_of(self.mk.replace(vanilla.mk_quote(A_TEXT), vanilla.mk_quote(long_)),
                                                    self.devs))
        self.assertEqual(checks["pvan_until_a-libpd"], ("refused", long_))

    def test_a_row_whose_state_changes_gets_the_generic_line(self):
        # The box probe's libpd row compiled before and is refused now: a new line, whatever the old block held.
        newly = "`until` (object 4): now refused"
        hand = edit(self.devs, "pvan_until-libpd", HAND, HAND_REF)
        _, devs, checks = write(measurement(box_libpd=newly), old_of(self.mk, hand))
        self.assertEqual(checks["pvan_until-libpd"], ("refused", newly))
        self.assertIn("is not lowered yet in libpd mode", devs["pvan_until-libpd"])
        self.assertNotIn(HAND, devs["pvan_until-libpd"])

    def test_a_row_that_now_compiles_loses_its_line(self):
        mk0, devs0, _ = write(measurement(box_libpd="`until` (object 4): refused"))
        hand = edit(devs0, "pvan_until-libpd", HAND, HAND_REF)
        _, devs, checks = write(measurement(), old_of(mk0, hand))
        self.assertEqual(checks["pvan_until-libpd"], ("compiles", None))
        self.assertNotIn("pvan_until-libpd", devs)

    def test_a_change_of_kind_gets_the_generic_line(self):
        # The args probe was refused with its _q row refused; now it lowers on the queue route only: the args row is
        # still refused, but of another kind, so its line is suite_reason()'s `queue` line, not the old one.
        hand = edit(self.devs, "pvan_until_a-libpd", HAND, HAND_REF)
        _, devs, checks = write(measurement(args_queue=True), old_of(self.mk, hand))
        self.assertEqual(checks["pvan_until_q-libpd"], ("compiles", None))
        self.assertIn("on the run-time queue route only", devs["pvan_until_a-libpd"])
        self.assertNotIn("pvan_until_q-libpd", devs)

    def test_the_block_reader_reads_only_the_vanilla_block(self):
        _, devs = old_of(self.mk, self.devs)
        self.assertEqual(set(devs), set(self.devs))
        self.assertNotIn("after", devs)


EXCLUDED = {BOX: ("excluded", "Loops", "a loop outside the scope")}


class ScopeTest(unittest.TestCase):
    """A kept deviations line whose reason names a scope table (suite_reason's excluded / deferred form)."""

    def setUp(self):
        self.mk, self.devs, _ = write(measurement(), scope=EXCLUDED)

    def test_an_excluded_box_writes_the_excluded_reason(self):
        for row in ("pvan_until-hvcc", "pvan_until_a-libpd", "pvan_until_q-pdlang"):
            self.assertIn("`until` is excluded from the vanilla scope (Loops: a loop outside", self.devs[row])

    def test_a_box_moved_out_of_excluded_keeps_no_excluded_reason(self):
        _, devs, _ = write(measurement(), old_of(self.mk, self.devs))
        self.assertEqual(devs, write(measurement())[1])
        for line in devs.values():
            self.assertNotIn("excluded", line)
        self.assertIn("hvcc mode does not lower `until`'s box probe", devs["pvan_until-hvcc"])

    def test_a_box_moved_from_excluded_to_deferred_gets_the_deferred_reason(self):
        deferred = {BOX: ("deferred", "Later", "not yet")}
        _, devs, _ = write(measurement(), old_of(self.mk, self.devs), deferred)
        self.assertEqual(devs, write(measurement(), scope=deferred)[1])
        self.assertIn("`until` is deferred from the vanilla scope (Later: not yet)", devs["pvan_until_a-libpd"])

    def test_a_box_still_excluded_keeps_its_line(self):
        # The page's wording of the box's entry changed, the table did not: the old line stays.
        old = edit(self.devs, "pvan_until_a-libpd",
                   "`until` is excluded from the vanilla scope (Loops: older words); its args probe is refused in "
                   "libpd mode", "docs/VANILLA-SCOPE.md")
        _, devs, _ = write(measurement(), old_of(self.mk, old), EXCLUDED)
        self.assertEqual(devs, old)

    def test_a_hand_written_reason_stays_when_the_box_leaves_excluded(self):
        hand = edit(self.devs, "pvan_until_a-libpd", HAND, HAND_REF)
        _, devs, _ = write(measurement(), old_of(self.mk, hand))
        self.assertEqual(devs["pvan_until_a-libpd"], f"pvan_until_a-libpd\trefused\t{HAND}\t{HAND_REF}")
        self.assertNotIn("excluded", devs["pvan_until_q-libpd"])

    def test_another_boxs_table_does_not_make_a_reason_stale(self):
        self.assertFalse(vanilla.stale_scope_reason("until", "`untilx` is excluded from the vanilla scope (a: b)", {}))
        self.assertTrue(vanilla.stale_scope_reason("until", "`until` is excluded from the vanilla scope (a: b)", {}))
        self.assertFalse(vanilla.stale_scope_reason("until", "`until` is excluded from the vanilla scope (a: b)",
                                                    EXCLUDED))


class ReadTest(unittest.TestCase):
    def test_mk_unquote_inverts_mk_quote(self):
        for t in ("plain", "it's $1 and $$x", "'quoted'", "a'\"'\"'b"):
            self.assertEqual(vanilla.mk_unquote(vanilla.mk_quote(t)), t)

    def test_the_committed_row_file_reads_back_to_its_own_lines(self):
        text = vanilla.SUITE_MK.read_text()
        checks, _ = vanilla.read_old_suite(text, "")
        self.assertTrue(checks)
        for row, (check, pin) in checks.items():
            self.assertIn(check, ("compiles", "refused"), row)
            if pin is not None:
                self.assertIn(f"\t{check} $@ $^ {vanilla.mk_quote(pin)}\n", text, row)


class PdsrcTest(unittest.TestCase):
    """A `--pdsrc` that is not Pd's source (a file, a directory with no src/m_pd.h) is refused naming the path, before
    any write: --build exits non-zero and the tsv is unchanged."""

    def test_pdsrc_refusal_names_the_path(self):
        with tempfile.TemporaryDirectory() as d:
            f = Path(d) / "a-file"
            f.write_text("x")
            for bad, why in ((f, "not a directory"), (Path(d), "no src/m_pd.h")):
                text = vanilla.pdsrc_refusal(str(bad))
                self.assertIn(f"--pdsrc {bad}: {why}", text or "")
            (Path(d) / "src").mkdir()
            (Path(d) / "src" / "m_pd.h").write_text("")
            self.assertIsNone(vanilla.pdsrc_refusal(d))
        self.assertIsNone(vanilla.pdsrc_refusal(None))

    def test_build_with_a_wrong_pdsrc_writes_nothing(self):
        before = vanilla.TSV.read_bytes()
        with tempfile.TemporaryDirectory() as d:
            f = Path(d) / "a-file"
            f.write_text("x")
            r = subprocess.run([sys.executable, "-I", str(HERE / "vanilla.py"), "--build", "--pdsrc", str(f),
                                "--pdlang", str(Path(d) / "pdlang"), "--scratch", str(Path(d) / "s")],
                               stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
            self.assertNotEqual(r.returncode, 0, r.stdout)
            self.assertIn(f"--pdsrc {f}: not a directory", r.stdout)
            self.assertFalse((Path(d) / "s").exists(), r.stdout)
        self.assertEqual(vanilla.TSV.read_bytes(), before)


if __name__ == "__main__":
    unittest.main()
