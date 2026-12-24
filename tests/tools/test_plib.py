#!/usr/bin/env python3
"""Self-test of the OWL patch library report: no hvcc, no pdlang binary, no corpus.

    python3 tests/tools/test_plib.py -v

Covers the pieces of tests/tools/plib/ that decide what a report line says: the main-file rule of inventory.py on a
synthetic library, a probe corpus's own map and events, the event generator, the tolerant seed mapping (both shapes
hvcc writes `random`'s multiplier in, `random \\$1`, a wrong multiplier, a wrong count) and the refusal-cause
normalisation; the row-verdict choice (plib_report.early_verdict); the OWL wrapper's parameter list
(param_vectors.owl_params_h) and the OWL host drive
(tests/tools/owl/pdlang_owl_shim.c on a fake module; needs gcc).
"""
import json
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE / "plib"))
sys.dont_write_bytecode = True
import inventory as inv  # noqa: E402
import plib_report as pr  # noqa: E402


def make_lib(root: Path, entries) -> None:
    """entries = {seoName: {file: text}}; the INDEX file list is the dict order."""
    idx = []
    for seo, files in entries.items():
        d = root / seo
        d.mkdir(parents=True)
        (d / "patch.json").write_text(json.dumps({"parameters": []}))
        for f, t in files.items():
            (d / f).write_text(t)
        idx.append({"seoName": seo, "files": [{"file": f} for f in files] or [{"skipped": "not a patch-library upload"}]})
    (root / "INDEX.json").write_text(json.dumps(idx))


class MainFile(unittest.TestCase):
    def test_rule(self):
        with tempfile.TemporaryDirectory() as t:
            root = Path(t)
            make_lib(root, {
                "single": {"a.pd": "#N canvas 0 0 1 1 10;\n#X obj 1 1 dac~;\n"},
                "abs_first": {"helper.pd": "#N canvas 0 0 1 1 10;\n#X obj 1 1 inlet~;\n",
                              "main.pd": "#N canvas 0 0 1 1 10;\n#X obj 1 1 helper;\n"},
                "versions": {"v2.pd": "#N canvas 0 0 1 1 10;\n", "v1.pd": "#N canvas 0 0 1 1 10;\n"},
                "nofile": {},
            })
            m = inv.plib_main_files(root)
            self.assertEqual(sorted(m), ["abs_first", "single", "versions"])  # `nofile` has no source file
            self.assertEqual(m["single"][0], "a.pd")
            self.assertEqual(m["abs_first"][0], "main.pd")
            self.assertIn("abstraction of a sibling", m["abs_first"][1])
            self.assertEqual(m["versions"][0], "v2.pd")
            self.assertIn("another version", m["versions"][1])
            self.assertIn("v1.pd", m["versions"][1])


class ProbeCorpus(unittest.TestCase):
    """`--corpus <dir>`: a probe corpus's own map and the event list beside each probe."""

    def test_map_and_events_lookup(self):
        with tempfile.TemporaryDirectory() as t:
            root = Path(t)
            make_lib(root, {"p1": {"p1.pd": "#N canvas 0 0 1 1 10;\n"}})
            self.assertEqual(pr.corpus_map(root), inv.MAP_FILE)       # no own map: the library's
            (root / "main-files.txt").write_text("p1\tp1.pd\tsingle file\n")
            self.assertEqual(pr.corpus_map(root), root / "main-files.txt")
            pd = root / "p1" / "p1.pd"
            self.assertEqual(pr.events_override(pd), pr.HERE / "events" / "p1.events.txt")
            (root / "p1" / "p1.events.txt").write_text("process 512\n")
            self.assertEqual(pr.events_override(pd), root / "p1" / "p1.events.txt")


class Events(unittest.TestCase):
    RECV = [{"name": "__hv_init", "extern": None, "min": None, "max": None},
            {"name": "Pot_A", "extern": "param", "min": 0.0, "max": 1.0},
            {"name": "Freq", "extern": "param", "min": 20.0, "max": 220.0},
            {"name": "Button_1", "extern": "param", "min": 0.0, "max": 1.0},
            {"name": "Channel-A", "extern": None, "min": None, "max": None},
            {"name": "internal", "extern": None, "min": None, "max": None},
            {"name": "Go", "extern": "event", "min": None, "max": None},
            {"name": "__hv_notein", "extern": None, "min": None, "max": None},
            {"name": "__hv_sysexin", "extern": None, "min": None, "max": None}]

    def test_lines(self):
        text, c = pr.gen_events(self.RECV)
        self.assertEqual((c["params"], c["buttons"], c["events"], c["midi"], c["midi_not_driven"]), (3, 1, 1, 1, 1))
        lines = text.splitlines()
        self.assertEqual(sum(1 for ln in lines if ln.startswith("process ")), pr.NBLOCKS)
        sends = [ln for ln in lines if ln.startswith("send ")]
        self.assertNotIn("send internal", " ".join(sends))
        self.assertNotIn("__hv_init", " ".join(sends))
        # parameter order is the receivers' order among the float ones: Pot_A, Freq, Channel-A -> 0.25 / 0.75 / 0.5 in phase 0
        self.assertEqual(sends[:3], ["send Pot_A 0 0.25", "send Freq 0 " + f"{20 + 200 * 0.75:g}", "send Channel-A 0 0.5"])
        self.assertIn("send Button_1 0 1", sends)
        self.assertIn("send Button_1 0 0", sends)
        self.assertIn("send Go 0", sends)
        self.assertIn("send __hv_notein 0 48 100 0", sends)
        self.assertIn("send __hv_notein 0 48 0 0", sends)
        # an event sits before the `process` of its block: phase 1 starts at block 24
        first24 = [i for i, ln in enumerate(lines) if ln.startswith("process ")][23]
        self.assertTrue(any(ln.startswith("send Pot_A 0 0.75") for ln in lines[first24:first24 + 3]))

    def test_deterministic(self):
        self.assertEqual(pr.gen_events(self.RECV), pr.gen_events(list(self.RECV)))


class Seeds(unittest.TestCase):
    def cpp(self, init_lines, funcs):
        return "\n".join(init_lines + funcs)

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name)

    def tearDown(self):
        self.tmp.cleanup()

    def write(self, pd_text, cpp):
        pd = self.dir / "p.pd"
        pd.write_text(pd_text)
        c = self.dir / "c"
        c.mkdir()
        (c / "Heavy_heavy.cpp").write_text(cpp)
        return pd, c

    @staticmethod
    def inline(oid, v):
        return (f"void Heavy_heavy::cRandom_{oid}_sendMessage(HeavyContextInterface *_c, int letIn, const HvMessage *m) {{\n"
                f"  cBinop_k_onMessage(_c, NULL, HV_BINOP_MULTIPLY, {v}f, 0, m, &x);\n}}\n")

    @staticmethod
    def held(oid, bid, v):
        return (f"  numBytes += cBinop_init(&cBinop_{bid}, {v}f); // __mul\n"
                f"void Heavy_heavy::cRandom_{oid}_sendMessage(HeavyContextInterface *_c, int letIn, const HvMessage *m) {{\n"
                f"  cBinop_onMessage(_c, &Context(_c)->cBinop_{bid}, HV_BINOP_MULTIPLY, 0, m, &x);\n}}\n")

    def test_held_multiplier_and_dollar_arg(self):
        pd, c = self.write("#N canvas 0 0 1 1 10;\n#X obj 1 1 random 5500;\n#X obj 1 2 random \\$1;\n#X obj 1 3 noise~;\n",
                           "cRandom_init(&cRandom_aaaa, 11);\ncRandom_init(&cRandom_bbbb, 22);\ncRandom_init(&cRandom_cccc, 33);\n"
                           + self.held("aaaa", "AAAA", "5500.0") + self.held("bbbb", "BBBB", "0.0")
                           + self.inline("cccc", "8.38861e+06"))
        opts, note = pr.plib_seeds(pd, c)
        self.assertEqual(opts, ["--noise-seed", "33", "--random-seed", "11,22"])
        self.assertIn("tolerant", note)
        self.assertIn("0 range(s) unverified", note)

    def test_wrong_multiplier_and_count(self):
        pd, c = self.write("#N canvas 0 0 1 1 10;\n#X obj 1 1 random 5500;\n#X obj 1 2 random \\$1;\n",
                           "cRandom_init(&cRandom_aaaa, 11);\ncRandom_init(&cRandom_bbbb, 22);\n"
                           + self.held("aaaa", "AAAA", "100.0") + self.held("bbbb", "BBBB", "0.0"))
        with self.assertRaises(pr.SeedMapError) as e:
            pr.plib_seeds(pd, c)
        self.assertIn("multiplies by 100.0", str(e.exception))
        pd2 = self.dir / "q.pd"
        pd2.write_text("#N canvas 0 0 1 1 10;\n#X obj 1 1 random 5500;\n")
        with self.assertRaises(pr.SeedMapError) as e:
            pr.plib_seeds(pd2, c)
        self.assertIn("2 cRandom_init", str(e.exception))

    def test_hv_obj_random_is_unverified(self):
        pd, c = self.write("#N canvas 0 0 1 1 10;\n#N canvas 0 22 450 300 @hv_obj 0;\n#X restore 5 5 pd @hv_obj random;\n",
                           "cRandom_init(&cRandom_aaaa, 11);\n" + self.inline("aaaa", "0.6"))
        opts, note = pr.plib_seeds(pd, c)
        self.assertEqual(opts, ["--random-seed", "11"])
        self.assertIn("1 range(s) unverified", note)

    def test_strict_mapping_still_wins(self):
        pd, c = self.write("#N canvas 0 0 1 1 10;\n#X obj 1 1 random 10;\n",
                           "cRandom_init(&cRandom_aaaa, 7);\n" + self.inline("aaaa", "10.0"))
        self.assertEqual(pr.plib_seeds(pd, c), (["--random-seed", "7"], ""))


class Causes(unittest.TestCase):
    A = ("render-emit-ctx rc 15: GRAPH LOWERING FAILED: control: `float` (node 3): value computation is not modelled by "
         "the static loadbang schedule; the run-time control queue refuses it: control: `adc~` (node 0): class `adc~` is "
         "not lowered by pdlang")
    B = "render-emit-ctx rc 15: lfo-lich.pd:110:1: error: `multi-osc` (user abstraction `multi-osc.pd`): pdlang inlines"

    def test_keys(self):
        self.assertEqual(pr.first_cause(self.A),
                         "control: `_` (node N): value computation is not modelled by the static loadbang schedule")
        self.assertEqual(pr.root_cause(self.A), "control: `_` (node N): class `adc~` is not lowered by pdlang")
        self.assertTrue(pr.first_cause(self.B).startswith("error: `_` (user abstraction `_`)"))
        # no `refuses it:` -> the root cause is the first one
        self.assertEqual(pr.root_cause(self.B), pr.first_cause(self.B))

    def test_diag_keys(self):
        self.assertEqual(pr.diag_key("coupling", "a signal -> control edge: `dac~` (node 0) outlet 0 -> `r` (node 3) inlet 0"),
                         "coupling: a signal -> control edge")
        self.assertEqual(pr.diag_key("coupling", "a control edge into a signal object the queue does not drive: `t` (node 29) "
                                                 "outlet 0 -> `phasor~` (node 28) inlet 1"),
                         "coupling: a control edge into a signal object the queue does not drive")
        self.assertEqual(pr.diag_key("refusal", "control: `r` (node 5): host / runtime input is outside the run-time "
                                                "control queue (depth 46)"),
                         "refusal: host / runtime input is outside the run-time control queue (depth N)")
        self.assertEqual(pr.diag_key("refusal", "control: `inlet` (node 7): class `inlet` is not lowered by pdlang (an "
                                                "unconnected or unreachable box is not dropped silently); hvcc knows it"),
                         "refusal: class `inlet` is not lowered by pdlang")
        self.assertEqual(pr.diag_key("refusal", "control: `phasor~` (node 1048580): is not lowered by the run-time control "
                                                "queue (depth 46)"),
                         "refusal: `phasor~` is not lowered by the run-time control queue (depth N)")
        self.assertEqual(pr.diag_key("refusal", "control: `notein` (node 35): has no inlet 0 in hvcc"),
                         "refusal: `notein` has no inlet N in hvcc")
        self.assertEqual(pr.diag_key("refusal", "control: `line` (node 98): creation args of a libs/pd abstraction that "
                                                "pdlang does not verify on the run-time queue path: `line` takes at most 2"),
                         "refusal: creation args of the libs/pd abstraction `line` are not verified on the run-time queue path")


class Gate(unittest.TestCase):
    """The plib-gate list: parsing and the verdict check. No hvcc, no pdlang."""

    def row(self, seo, verdict, detail=""):
        return pr.Result(1, seo, "x.pd", verdict=verdict, detail=detail)

    def test_parse(self):
        g = pr.parse_gate("# c\n\nA MATCH\nB MATCH-SILENT  # trailing\n  C   MATCH  \n")
        self.assertEqual(g, [("A", "MATCH"), ("B", "MATCH-SILENT"), ("C", "MATCH")])
        self.assertEqual(pr.parse_gate("A MATCH", {"A": 1}), [("A", "MATCH")])

    def test_parse_errors(self):
        for text, why in (("A\n", "expected"), ("A MATCH extra\n", "expected"), ("A REFUSED\n", "expected"),
                          ("A match\n", "expected"), ("A MATCH\nA MATCH-SILENT\n", "twice"), ("# only a comment\n", "no patch")):
            with self.assertRaises(pr.GateListError, msg=text) as e:
                pr.parse_gate(text)
            self.assertIn(why, str(e.exception))
        with self.assertRaises(pr.GateListError) as e:
            pr.parse_gate("Nope MATCH\n", {"A": 1})
        self.assertIn("not a library patch", str(e.exception))

    def test_committed_list_parses(self):
        text = (HERE / "plib" / "gate-patches.txt").read_text()
        g = pr.parse_gate(text)
        self.assertEqual(len(g), 61)   # every patch gate-patches.txt lists
        known = set(inv.read_map())
        self.assertEqual(pr.parse_gate(text, known), g)   # every listed patch is in main-files.txt
        self.assertEqual(sorted(v for _, v in g).count("MATCH"), 52)

    def test_check_pass_and_fail(self):
        gate = [("A", "MATCH"), ("B", "MATCH-SILENT"), ("C", "MATCH-SILENT")]
        rows = [self.row("A", "MATCH"), self.row("B", "MATCH-SILENT"), self.row("C", "MATCH")]
        lines, fails = pr.check_gate(gate, rows)
        self.assertEqual(fails, [])
        self.assertIn("stronger than pinned", lines[2])
        # a pinned MATCH that turns silent has lost its audio check: a failure; a REFUSED / MISMATCH / LIMIT one too
        for bad in ("MATCH-SILENT", "REFUSED", "MISMATCH", "LIMIT", "HVCC-FAIL"):
            lines, fails = pr.check_gate(gate, [self.row("A", bad, "why"), rows[1], rows[2]])
            self.assertEqual(fails, ["A"], bad)
            self.assertTrue(lines[0].startswith("plib gate: FAIL A: " + bad), lines[0])
        _, fails = pr.check_gate(gate, [rows[0], self.row("B", "REFUSED"), self.row("C", "MISMATCH")])
        self.assertEqual(fails, ["B", "C"])

    def test_check_not_run_and_new(self):
        gate = [("A", "MATCH")]
        lines, fails = pr.check_gate(gate, [self.row("Z", "MATCH-SILENT"), self.row("Y", "REFUSED")])
        self.assertEqual(fails, ["A"])
        self.assertIn("no result", lines[0])
        lines, fails = pr.check_gate(gate, [self.row("A", "MATCH"), self.row("Z", "MATCH-SILENT"), self.row("Y", "REFUSED")])
        self.assertEqual(fails, [])           # a newly matching patch is reported, never a failure
        self.assertEqual(len([ln for ln in lines if ln.startswith("plib gate: NEW  Z")]), 1)
        self.assertFalse(any("Y" in ln for ln in lines[1:]))   # a still-refused unlisted patch is not mentioned


class Verdict(unittest.TestCase):
    """early_verdict: the row's verdict for a patch that never reaches the parity compare. As hvcc mode seeds an
    unseeded noise~ / random with its default, a seed-mapping failure (`seed_blocked`) does not show in the emit
    text, so `seed_blocked` alone, not the text of the refusal, decides LIMIT."""

    def test_seed_blocked_non_seed_refusal_is_limit(self):
        # the emit is a refusal that says nothing about seeds; the harness could still not map the seeds
        v = pr.early_verdict("render-emit-ctx rc 15: GRAPH LOWERING FAILED: `adc~` is not lowered by pdlang",
                             compiles=True, seed_blocked=True, seed_err="2 cRandom_init, 1 box")
        self.assertEqual(v, ("LIMIT", "seed mapping: 2 cRandom_init, 1 box"))

    def test_seed_blocked_no_emit_is_limit(self):
        v = pr.early_verdict(None, compiles=True, seed_blocked=True, seed_err="2 cRandom_init, 1 box")
        self.assertEqual(v, ("LIMIT", "seed mapping: 2 cRandom_init, 1 box"))

    def test_refusal_without_seed_block_is_refused(self):
        v = pr.early_verdict("render-emit-ctx rc 15: `adc~` is not lowered by pdlang",
                             compiles=True, seed_blocked=False, seed_err=None)
        self.assertEqual(v, ("REFUSED", "render-emit-ctx rc 15: `adc~` is not lowered by pdlang"))

    def test_hvcc_fail(self):
        self.assertEqual(pr.early_verdict("refused", compiles=False, seed_blocked=False, seed_err=None),
                         ("HVCC-FAIL", "pdlang also refuses: refused"))
        self.assertEqual(pr.early_verdict(None, compiles=False, seed_blocked=False, seed_err=None),
                         ("HVCC-FAIL", "pdlang's 3 emits succeed"))

    def test_compiles_and_emits_proceeds_to_parity(self):
        self.assertIsNone(pr.early_verdict(None, compiles=True, seed_blocked=False, seed_err=None))


class Subnormals(unittest.TestCase):
    """No subnormal flush (the drivers clear their output block); `subnormals` only counts."""

    def test_count_only(self):
        junk = 5.605e-44  # the bits of the integer 40 read as a float: what an emcc driver prints for an unwritten buffer
        audio = ([0.0, junk, 0.5, -1e-40], [1e-30, -0.0, 2.0, junk])
        self.assertEqual(pr.subnormals(audio), 3)
        self.assertEqual(audio[0][1], junk)      # nothing is rewritten: the bar sees the raw samples
        self.assertFalse(hasattr(pr, "flush"))   # the flush is gone
        self.assertEqual(pr.subnormals(([0.0, -0.0, 1.0], [])), 0)

    def test_level(self):
        self.assertTrue(pr.level(([0.0, 0.0], [0.0]))[0])
        self.assertFalse(pr.level(([0.0, 1e-30], [0.0]))[0])
        self.assertFalse(pr.level(([0.0, 1e-40], [0.0]))[0])   # a subnormal sample is NOT silence any more


class OwlParams(unittest.TestCase):
    """param_vectors.owl_params_h: the OWL wrapper's parameter list from a Heavy IR's receivers."""

    def test_owl_params_h(self):
        ir = {"control": {"receivers": {
            "__hv_init": {"attributes": {}},
            "Channel-A": {"attributes": {}},
            "Channel-Push": {"attributes": {}},
            "Cutoff": {"attributes": {"owl": "B", "min": 20.0, "max": 220.0, "default": 70.0}},
            "other": {"attributes": {}}}}}
        h = pr.pv.owl_params_h(ir)
        self.assertIn("#define OP_N 3", h)
        self.assertIn(f"{{0x{pr.pv.hv_hash('Channel-A'):08X}u, 0.0f, 1.0f, 0.0f, 0}}", h)
        self.assertIn(f"{{0x{pr.pv.hv_hash('Channel-Push'):08X}u, 0.0f, 1.0f, 0.0f, 1}}", h)   # a button
        self.assertIn(f"{{0x{pr.pv.hv_hash('Cutoff'):08X}u, 20.0f, 220.0f, 0.25f, 0}}", h)     # normalised default
        self.assertNotIn("__hv_init", h)
        self.assertNotIn("other", h)


class OwlDrive(unittest.TestCase):
    """tests/tools/owl/pdlang_owl_shim.c, the OWL host drive of a pdlang module, on a fake module (needs gcc):
    the parameter list of param_vectors.owl_params_h is re-sent, scaled, before every 32-frame block; a send to a
    parameter only moves its position; a button and any other receiver get the message; the trace prints floats with
    the two-decimal msg_ftoa."""

    FAKE = r"""
#include <stdint.h>
#include <stdio.h>
#include <string.h>
typedef struct { uint32_t type; float f; const char *s; } pdlang_atom;
typedef struct { const char *name; uint32_t size; uint32_t align; int32_t access; uint32_t per_sample; uint32_t offset; } pdlang_block_info_t;
void pdlang_host_print(void *ctx, const char *label, uint32_t ts, const pdlang_atom *a, int32_t n);
static int32_t frames;
int32_t pdlang_ctx_size(void) { return 16; }
void pdlang_init(void *ctx, double sr) { (void)ctx; (void)sr; }
/* one hot block of 16 bytes: the block-placing shim path drives this fake exactly as the flat pdlang_init path did */
int32_t pdlang_block_info(int32_t index, pdlang_block_info_t *info) {
  if (info && index == 0) { info->name = "hot"; info->size = 16; info->align = 16; info->access = 0; info->per_sample = 0; info->offset = 0; }
  return 1;
}
/* no C externals: no heap */
uint32_t pdlang_heap_size(void) { return 0; }
void pdlang_init_blocks(void *const *blocks, double sr, void *heap, uint32_t heap_bytes) {
  (void)blocks; (void)sr; (void)heap; (void)heap_bytes;
}
void pdlang_process(void *ctx, float *const *out, int32_t n) {
  (void)ctx;
  for (int32_t i = 0; i < n; ++i) { out[0][i] = (float)(frames + i); out[1][i] = -(float)(frames + i); }
  fprintf(stderr, "P %d\n", (int)n);
  frames += n;
}
/* every module defines every entry point: a module without an adc~ has no inputs, and its pdlang_process_in
   forwards to pdlang_process */
int32_t pdlang_num_inputs(void) { return 0; }
void pdlang_process_in(void *ctx, const float *const *in, float *const *out, int32_t n) {
  (void)in;
  pdlang_process(ctx, out, n);
}
typedef struct { const char *name; int32_t type; float min, max, def; const char *raw, *vtype; } pdlang_param_info_t;
/* the descriptor's input entries, by index: the shim sends to the index of the entry whose name has a `send` line's
   hash; HASH is hvcc's hash of each name, which the log prints */
static const pdlang_param_info_t ENT[] = {{"Freq", 0, 100, 300, 150, "A", "float"},
                                          {"Channel-B", 4, 0, 0, 0, "", ""},
                                          {"Channel-Push", 4, 0, 0, 0, "", ""},
                                          {"p", 4, 0, 0, 0, "", ""}};
static const uint32_t HASH[] = {0x@FH@u, 0x@BH@u, 0x@PH@u, 0x@QH@u};
int32_t pdlang_param_info(int32_t i, pdlang_param_info_t *info) {
  if (info && i >= 0 && i < 4) *info = ENT[i];
  return 4;
}
int32_t pdlang_send(void *ctx, int32_t i, double d, const pdlang_atom *a, int32_t n) {
  if (i < 0 || i >= 4) return 0;
  fprintf(stderr, "S %08X %d %g\n", (unsigned)HASH[i], (int)n, n ? (double)a[0].f : 0.0);
  if (i == 3 && n) pdlang_host_print(ctx, "p", 0, &a[0], 1);
  (void)d; return 0;
}
void fast_log_set_table(const float *t, int s) { (void)t; (void)s; }
void fast_pow_set_table(const uint32_t *t, int s) { (void)t; (void)s; }
const float fast_log_table[1] = {0};
const uint32_t fast_log_table_size = 1, fast_pow_table[1] = {0}, fast_pow_table_size = 1;
char *msg_ftoa(float v, int base) { static char b[32]; (void)base; snprintf(b, sizeof b, "<%.2f>", (double)v); return b; }
"""

    def test_drive(self):
        import shutil
        import struct
        import subprocess
        if not shutil.which("gcc"):
            self.skipTest("no gcc")
        ir = {"control": {"receivers": {
            "Freq": {"attributes": {"owl": "A", "min": 100.0, "max": 300.0, "default": 150.0}},
            "Channel-B": {"attributes": {}},
            "Channel-Push": {"attributes": {}}}}}
        with tempfile.TemporaryDirectory() as t:
            d = Path(t)
            (d / "owl_params.h").write_text(pr.pv.owl_params_h(ir))
            fh, bh, ph, qh = (f"{pr.pv.hv_hash(n):08X}" for n in ("Freq", "Channel-B", "Channel-Push", "p"))
            (d / "fake.c").write_text(
                self.FAKE.replace("@FH@", fh).replace("@BH@", bh).replace("@PH@", ph).replace("@QH@", qh))
            exe = d / "drive"
            r = subprocess.run(["gcc", "-O1", "-std=gnu11", "-o", str(exe), str(pr.pv.OWL_SHIM), str(d / "fake.c"),
                                "-I", str(d), "-lm"], capture_output=True, text=True)
            self.assertEqual(r.returncode, 0, r.stderr)
            ev = (f"send {fh} 0 250\nsend {ph} 0 1\nsend {qh} 0 0.5\nprocess 70\n").encode()
            r = subprocess.run([str(exe)], input=ev, capture_output=True)
            log = r.stderr.decode().splitlines()
            # the button and the plain receiver are messages, sent at once; Freq's send only moved its position. Then
            # 70 frames = blocks of 32, 32, 6, each after the parameters in the list's order: Channel-B (no default:
            # 0, range 0..1) and Freq (250); the button is never re-sent
            blk = [f"S {bh} 1 0", f"S {fh} 1 250"]
            self.assertEqual(log, [f"S {ph} 1 1", f"S {qh} 1 0.5"] + blk + ["P 32"] + blk + ["P 32"] + blk + ["P 6"])
            self.assertEqual(r.stdout.decode().splitlines(), ["[@ 0.000] p: <0.50>"])
            # the audio: the 70 frames of L, then of R, in order across the three blocks
            r = subprocess.run([str(exe), "audio"], input=ev, capture_output=True)
            out = struct.unpack("<140f", r.stdout)
            self.assertEqual(list(out[:70]), [float(i) for i in range(70)])
            self.assertEqual(list(out[70:]), [-float(i) for i in range(70)])


if __name__ == "__main__":
    unittest.main()
