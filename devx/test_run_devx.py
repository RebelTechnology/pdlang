#!/usr/bin/env python3
"""Unit tests for devx/run_devx.py (suite v0). Run inside the pinned container:

    bash ci/container.sh run python3 -m unittest discover -s devx -p 'test_run_devx.py' -v

No tool (pdlang, hvcc, clang) is needed: every check is exercised on hand-made transcripts, the runner's
mechanics on a synthetic scenario that only uses echo / false / cc-free shell commands.
"""
import json
import os
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import run_devx as rd  # noqa: E402

SCENARIOS = Path(__file__).resolve().parent / "scenarios"
ELF_X86 = b"\x7fELF" + b"\x02\x01\x01\x00" + b"\x00" * 8 + b"\x01\x00" + (62).to_bytes(2, "little") + b"\x00" * 40
ELF_ARM = b"\x7fELF" + b"\x01\x01\x01\x00" + b"\x00" * 8 + b"\x01\x00" + (40).to_bytes(2, "little") + b"\x00" * 40
WASM = b"\x00asm\x01\x00\x00\x00" + b"\x00" * 40


def step(sid, code=0, out="", err="", role="user", wall=0.1, decisive=False):
    return {"id": sid, "cmd": f"cmd-{sid}", "role": role, "decisive": decisive, "exit_code": code,
            "wall_s": wall, "stdout": out, "stderr": err}


def make_tr(tool="pdlang", steps=None, **kw):
    t = {"scenario": "X-test", "tool": tool, "persona": "P1", "task": "t", "docs_allowed": "d",
         "diag_streams": rd.DEFAULT_DIAG_STREAMS.get(tool, ["stdout", "stderr"]), "artifact_globs": [],
         "status": "ran", "na_reason": None, "steps": steps or [], "artifacts": [], "first_artifact": None,
         "files_after": [], "inputs": [], "checks": []}
    t.update(kw)
    return t


def chk(kind, **kw):
    return dict({"id": "c", "kind": kind}, **kw)


def res(c, t):
    return rd.eval_check(c, t)["result"]


class LoaderTests(unittest.TestCase):
    def write(self, text):
        d = tempfile.mkdtemp()
        (Path(d) / "scenario.toml").write_text(text)
        return Path(d)

    MIN = """
id = "T01"
persona = "P1"
task = "do it"
compare = ["pdlang", "pd-vanilla"]
judged = ["localisation"]
[tools.pdlang]
docs_allowed = "pdlang --help"
[[tools.pdlang.steps]]
id = "build"
cmd = "pdlang x"
[[checks]]
id = "c1"
kind = "exit_code"
expect = "zero"
"""

    def test_loads_minimal_scenario(self):
        s = rd.load_scenario(self.write(self.MIN))
        self.assertEqual(s["id"], "T01")
        self.assertEqual(s["tools"]["pdlang"]["steps"][0]["cmd"], "pdlang x")
        self.assertEqual(s["checks"][0]["kind"], "exit_code")

    def test_missing_key_is_an_error(self):
        with self.assertRaises(rd.ScenarioError) as cm:
            rd.load_scenario(self.write(self.MIN.replace('persona = "P1"\n', "")))
        self.assertIn("persona", str(cm.exception))

    def test_unknown_check_kind_is_an_error(self):
        with self.assertRaises(rd.ScenarioError) as cm:
            rd.load_scenario(self.write(self.MIN.replace('"exit_code"', '"vibes"')))
        self.assertIn("unknown kind", str(cm.exception))

    def test_duplicate_step_id_is_an_error(self):
        dup = self.MIN + '[[tools.pdlang.steps]]\nid = "build"\ncmd = "again"\n'
        with self.assertRaises(rd.ScenarioError) as cm:
            rd.load_scenario(self.write(dup))
        self.assertIn("duplicate step id", str(cm.exception))

    def test_unknown_judged_dimension_is_an_error(self):
        with self.assertRaises(rd.ScenarioError):
            rd.load_scenario(self.write(self.MIN.replace('"localisation"', '"charm"')))

    def test_compare_tool_without_table_is_an_error(self):
        with self.assertRaises(rd.ScenarioError) as cm:
            rd.load_scenario(self.write(self.MIN.replace('["pdlang", "pd-vanilla"]', '["pdlang", "hvcc"]')))
        self.assertIn("hvcc", str(cm.exception))

    def test_bad_toml_is_a_scenario_error(self):
        with self.assertRaises(rd.ScenarioError):
            rd.load_scenario(self.write("id = [unterminated"))

    def test_pd_vanilla_is_always_na(self):
        s = rd.load_scenario(self.write(self.MIN))
        cfg = rd.tool_config(s, "pd-vanilla")
        self.assertIn("N/A", cfg["na"])
        self.assertIn("not installed", cfg["na"])
        t = rd.new_transcript(s, "pd-vanilla")
        self.assertEqual(t["status"], "n/a")
        self.assertEqual(rd.eval_check(s["checks"][0], t)["result"], "n/a")

    def test_all_real_scenarios_load(self):
        found = rd.discover(SCENARIOS)
        ids = [s["id"] for s in found]
        self.assertEqual(ids, sorted(ids))
        want = ["A01", "A02", "A07", "A08", "C01", "C02", "C03", "C04", "C05", "C06", "D01", "D05"]
        self.assertEqual([i[:3] for i in ids], want)
        for s in found:
            self.assertTrue(s["task"].strip())
            self.assertIn(s["persona"], ("P1", "P2"))
            for t in ("pdlang", "hvcc"):
                self.assertIn(t, s["compare"], s["id"])
                self.assertTrue(s["tools"][t]["docs_allowed"], f"{s['id']} {t}: docs_allowed")
            self.assertIn("pd-vanilla", s["compare"])
            self.assertTrue(s.get("judged"), s["id"])
            self.assertTrue(s.get("checks"), s["id"])
            for t, cfg in s["tools"].items():
                for st in cfg["steps"]:
                    for f in cfg.get("files", []):
                        self.assertTrue((Path(s["_dir"]) / f).is_file(), f"{s['id']}: missing input {f}")

    def test_ground_truth_keys_name_no_tool(self):
        # the judge packet redacts values, not keys: a key such as `clang_reference` would leak an identity
        for s in rd.discover(SCENARIOS):
            for key in s.get("ground_truth", {}):
                for name in ("pdlang", "hvcc", "clang", "heavy"):
                    self.assertNotIn(name, key.lower(), f"{s['id']}: ground_truth key {key}")

    def test_discover_filters_by_prefix(self):
        self.assertEqual([s["id"][:3] for s in rd.discover(SCENARIOS, ["C0"])], ["C01", "C02", "C03", "C04", "C05", "C06"])
        self.assertEqual([s["id"][:3] for s in rd.discover(SCENARIOS, ["D01", "A02"])], ["A02", "D01"])

    def test_scenario_patch_stems_are_unique(self):
        stems = {}
        for p in SCENARIOS.rglob("*.pd"):
            stems.setdefault(p.stem, []).append(str(p))
        dups = {k: v for k, v in stems.items() if len(v) > 1}
        self.assertEqual(dups, {})


class CheckTests(unittest.TestCase):
    def test_exit_code_variants(self):
        t = make_tr(steps=[step("b", 15, decisive=True)])
        self.assertEqual(res(chk("exit_code", expect="nonzero"), t), "pass")
        self.assertEqual(res(chk("exit_code", expect="zero"), t), "fail")
        self.assertEqual(res(chk("exit_code", expect=15), t), "pass")
        self.assertEqual(res(chk("exit_code", expect=1), t), "fail")
        self.assertEqual(res(chk("exit_code", expect=[1, 15]), t), "pass")
        self.assertEqual(res(chk("exit_code", not_in=[134, 139]), t), "pass")
        t2 = make_tr(steps=[step("b", 139, decisive=True)])
        self.assertEqual(res(chk("exit_code", not_in=[134, 139]), t2), "fail")

    def test_step_exit_names_the_step_and_is_na_when_missing(self):
        t = make_tr(steps=[step("help", 2), step("build", 0, decisive=True)])
        self.assertEqual(res(chk("step_exit", step="help", expect="zero"), t), "fail")
        self.assertEqual(res(chk("step_exit", step="build", expect="zero"), t), "pass")
        self.assertEqual(res(chk("step_exit", step="nope", expect="zero"), t), "n/a")

    def test_decisive_step_defaults_to_the_last_user_step(self):
        t = make_tr(steps=[step("a", 0), step("b", 7), step("s", 0, role="suite")])
        self.assertEqual(rd.decisive_step(t)["id"], "b")
        t2 = make_tr(steps=[step("a", 3, decisive=True), step("b", 0)])
        self.assertEqual(rd.decisive_step(t2)["id"], "a")

    def test_mentions_uses_the_tools_diagnostic_streams(self):
        # pdlang: diagnostics are stderr only; an object text in the stdout parse dump must not count.
        t = make_tr("pdlang", [step("b", 15, out="[0] <obj> oscc~ 440", err="FAILED: node 1", decisive=True)])
        self.assertEqual(res(chk("mentions", pattern="oscc~"), t), "fail")
        self.assertEqual(res(chk("mentions", pattern="node 1"), t), "pass")
        # hvcc: errors are printed on stdout.
        h = make_tr("hvcc", [step("b", 1, out="1) Error: Don't know how to parse object \"oscc~\"", decisive=True)])
        self.assertEqual(res(chk("mentions", pattern="oscc~"), h), "pass")
        # stream override
        self.assertEqual(res(chk("mentions", pattern="oscc~", stream="stdout"), t), "pass")
        self.assertEqual(res(chk("mentions", pattern="oscc~", stream="all"), t), "pass")

    def test_mentions_flags_ansi_and_if_exit(self):
        h = make_tr("hvcc", [step("b", 1, out="\x1b[91mError\x1b[0m pd2hv: DID YOU MEAN osc~", decisive=True)])
        self.assertEqual(res(chk("mentions", pattern="Error pd2hv"), h), "pass")      # colour codes stripped
        self.assertEqual(res(chk("mentions", pattern="did you mean"), h), "fail")
        self.assertEqual(res(chk("mentions", pattern="did you mean", flags="i"), h), "pass")
        ok = make_tr("pdlang", [step("b", 0, decisive=True)])
        self.assertEqual(res(chk("mentions", pattern="x", if_exit="nonzero"), ok), "n/a")

    def test_mentions_over_several_steps(self):
        t = make_tr("pdlang", [step("run", 3, out="host: nonfinite=625", decisive=True),
                               step("dbg", 1, out="", err="")])
        c = chk("mentions", steps=["run", "dbg", "missing"], stream="all", pattern="nonfinite=\\d+")
        self.assertEqual(res(c, t), "pass")
        self.assertEqual(res(chk("mentions", steps=["missing"], stream="all", pattern="x"), t), "n/a")

    def test_absent(self):
        t = make_tr("hvcc", [step("b", 1, out="Traceback (most recent call last)", decisive=True)])
        self.assertEqual(res(chk("absent", pattern="Traceback|panicked"), t), "fail")
        self.assertEqual(res(chk("absent", pattern="LLVM ERROR"), t), "pass")

    def test_line_limits_and_counts(self):
        err = "error: a\n\n  caret\nerror: b\n" + "x" * 300 + "\n"
        t = make_tr("clang", [step("b", 1, err=err, decisive=True)])
        self.assertEqual(res(chk("max_lines", n=4), t), "pass")        # 4 non-empty lines
        self.assertEqual(res(chk("max_lines", n=3), t), "fail")
        self.assertEqual(res(chk("max_line_length", n=200), t), "fail")
        self.assertEqual(res(chk("max_line_length", n=300), t), "pass")
        self.assertEqual(res(chk("count_lines", pattern="^error:", max=2), t), "pass")
        self.assertEqual(res(chk("count_lines", pattern="^error:", max=1), t), "fail")

    def test_stdout_max_bytes(self):
        t = make_tr(steps=[step("b", 0, out="x" * 3000, decisive=True)])
        self.assertEqual(res(chk("stdout_max_bytes", n=2000), t), "fail")
        self.assertEqual(res(chk("stdout_max_bytes", n=3000), t), "pass")

    def test_json_output_from_stream_and_from_file(self):
        t = make_tr("clang", [step("d", 1, err='noise\n{"version": "2.1.0"}\n', decisive=True)])
        self.assertEqual(res(chk("json_output"), t), "pass")
        bad = make_tr("clang", [step("d", 1, err="error: not json", decisive=True)])
        self.assertEqual(res(chk("json_output"), bad), "fail")
        with tempfile.TemporaryDirectory() as d:
            (Path(d) / "res.json").write_text('{"a": 1}')
            (Path(d) / "bad.json").write_text('{"a": ')
            h = make_tr("hvcc", [step("d", 1, decisive=True)], _work=d)
            self.assertEqual(res(chk("json_output", file="res.json"), h), "pass")
            self.assertEqual(res(chk("json_output", file="bad.json"), h), "fail")
            self.assertEqual(res(chk("json_output", file="absent.json"), h), "fail")

    def test_artifact_checks(self):
        arts = [{"path": "a.o", "bytes": 10, "sha256": "x", "format": "elf-x86-64"},
                {"path": "w.o", "bytes": 10, "sha256": "y", "format": "wasm"}]
        t = make_tr(steps=[step("b")], artifacts=arts, files_info=arts)
        self.assertEqual(res(chk("artifact_exists"), t), "pass")
        self.assertEqual(res(chk("artifact_absent"), t), "fail")
        self.assertEqual(res(chk("artifact_exists", glob="w.o"), t), "pass")
        self.assertEqual(res(chk("artifact_exists", glob="*.h"), t), "fail")
        self.assertEqual(res(chk("artifact_format", glob="a.o", format="elf-x86-64"), t), "pass")
        self.assertEqual(res(chk("artifact_format", glob="w.o", format="elf-arm"), t), "fail")
        self.assertEqual(res(chk("artifact_format", glob="*.h", format="wasm"), t), "fail")   # nothing to inspect
        none = make_tr(steps=[step("b")])
        self.assertEqual(res(chk("artifact_absent"), none), "pass")
        self.assertEqual(res(chk("artifact_exists"), none), "fail")

    def test_magic_format_detection(self):
        self.assertEqual(rd._magic_format("a.o", ELF_X86), "elf-x86-64")
        self.assertEqual(rd._magic_format("a.o", ELF_ARM), "elf-arm")
        self.assertEqual(rd._magic_format("a.o", WASM), "wasm")
        self.assertEqual(rd._magic_format("a.o", b"hello"), "unknown")

    def test_command_and_time_checks_count_only_user_steps(self):
        steps = [step("help", 0, wall=0.5), step("build", 0, wall=1.5, decisive=True), step("link", 0, role="suite", wall=9)]
        t = make_tr(steps=steps, first_artifact={"step_id": "build", "commands": 2, "wall_s": 2.0, "artifact": "a.o"})
        self.assertEqual(res(chk("commands_max", n=2), t), "pass")
        self.assertEqual(res(chk("commands_max", n=1), t), "fail")
        self.assertEqual(res(chk("commands_total_max", n=2), t), "pass")
        self.assertEqual(res(chk("commands_total_max", n=1), t), "fail")
        self.assertEqual(res(chk("time_to_artifact_max_s", n=2.0), t), "pass")
        self.assertEqual(res(chk("time_to_artifact_max_s", n=1.9), t), "fail")
        none = make_tr(steps=steps)
        self.assertEqual(res(chk("commands_max", n=9), none), "fail")
        self.assertEqual(res(chk("time_to_artifact_max_s", n=9), none), "fail")

    def test_no_unexpected_files(self):
        t = make_tr(steps=[step("b")], inputs=["p.pd"], files_after=["p.pd", "a.o", "-O2", "out/c/x.c"])
        self.assertEqual(res(chk("no_unexpected_files", allowed=["a.o", "out/*"]), t), "fail")
        d = rd.eval_check(chk("no_unexpected_files", allowed=["a.o", "out/*"]), t)["detail"]
        self.assertIn("-O2", d)
        self.assertNotIn("p.pd", d)
        self.assertEqual(res(chk("no_unexpected_files", allowed=["a.o", "out/*", "-*"]), t), "pass")

    def test_keyed_parameters_resolve_per_tool_and_are_na_without_an_entry(self):
        c = chk("mentions", pattern={"pdlang": "oscc~", "clang": "ccount"})
        p = make_tr("pdlang", [step("b", 1, err="x oscc~ y", decisive=True)])
        k = make_tr("clang", [step("b", 1, err="x ccount y", decisive=True)])
        h = make_tr("hvcc", [step("b", 1, out="whatever", decisive=True)])
        self.assertEqual(res(c, p), "pass")
        self.assertEqual(res(c, k), "pass")
        self.assertEqual(res(c, h), "n/a")
        s = chk("step_exit", step={"pdlang": "a", "hvcc": "b"}, expect="zero")
        self.assertEqual(res(s, make_tr("pdlang", [step("a", 0)])), "pass")
        self.assertEqual(res(s, make_tr("hvcc", [step("a", 0)])), "n/a")      # hvcc is judged on step b, which is absent

    def test_tools_restriction_and_na_tool(self):
        c = chk("exit_code", expect="zero", tools=["pdlang"])
        self.assertEqual(res(c, make_tr("hvcc", [step("b", 0, decisive=True)])), "n/a")
        na = make_tr("pd-vanilla", status="n/a", na_reason=rd.PD_VANILLA_NA)
        r = rd.eval_check(chk("exit_code", expect="zero"), na)
        self.assertEqual(r["result"], "n/a")
        self.assertIn("not installed", r["detail"])

    def test_informational_checks_are_recorded_but_not_counted(self):
        t = make_tr(steps=[step("b", 0, decisive=True)])
        r = rd.eval_check(chk("exit_code", expect="nonzero", informational=True), t)
        self.assertEqual(r["result"], "info")
        self.assertIn("(fail)", r["detail"])
        r2 = rd.eval_check(chk("exit_code", expect="zero", informational=True), t)
        self.assertEqual((r2["result"], r2["detail"].startswith("(pass)")), ("info", True))
        t["checks"] = [r, r2]
        counts = rd.summarise_tool(t)["checks"]
        self.assertEqual((counts["pass"], counts["fail"]), (0, 0))

    def test_evaluate_checks_runs_every_check_of_a_scenario(self):
        scn = {"checks": [chk("exit_code", expect="nonzero"), dict(chk("absent", pattern="zzz"), id="d")]}
        out = rd.evaluate_checks(scn, make_tr(steps=[step("b", 1, decisive=True)]))
        self.assertEqual([c["result"] for c in out], ["pass", "pass"])


class RedactionTests(unittest.TestCase):
    def test_labels_are_deterministic_distinct_and_seed_dependent(self):
        a = rd.assign_labels("C02", ["pdlang", "hvcc", "clang"], "s1")
        self.assertEqual(a, rd.assign_labels("C02", ["pdlang", "hvcc", "clang"], "s1"))
        self.assertEqual(sorted(a.values()), ["tool-A", "tool-B", "tool-C"])
        self.assertEqual(set(a), {"pdlang", "hvcc", "clang"})
        orders = {tuple(rd.assign_labels(f"S{i}", ["pdlang", "hvcc", "clang"], "s1").items()) for i in range(30)}
        self.assertGreater(len(orders), 1)           # not always the same tool A
        self.assertNotEqual(rd.assign_labels("C02", ["pdlang", "hvcc", "clang"], "s1"),
                            rd.assign_labels("C02", ["pdlang", "hvcc", "clang"], "other-seed-xyz"))

    def test_redact_replaces_every_tool_identity(self):
        labels = {"pdlang": "tool-A", "hvcc": "tool-B", "clang": "tool-C"}
        text = ("$ pdlang render-emit-ctx a.pd a.o\npdlang: error\nHeavy_a01.h hv_a01_new heavy\n"
                "hvcc --help\nclang-23: error: x\nclang version 23.1.4\nPDLANG_HOST")
        out = rd.redact(text, labels)
        for name in ("pdlang", "hvcc", "clang", "Heavy", "heavy", "PDLANG"):
            self.assertNotIn(name, out, name)
        self.assertIn("tool-A render-emit-ctx a.pd a.o", out)
        self.assertIn("tool-B_a01.h", out)
        self.assertIn("tool-C: error: x", out)

    def test_redact_normalises_paths_longest_first(self):
        pm = {"/scratch/run": "$RUN", "/scratch/run/C02/pdlang/work": "$WORK", "": "never"}
        out = rd.redact("error in /scratch/run/C02/pdlang/work/a.pd and /scratch/run/x", {"pdlang": "tool-A"}, pm)
        self.assertEqual(out, "error in $WORK/a.pd and $RUN/x")

    def test_judge_packet_has_no_tool_names_and_skips_na_tools(self):
        scn = {"id": "C02-x", "persona": "P1", "task": "Compile it with pdlang or hvcc.", "judged": ["localisation"],
               "ground_truth": {"object": "oscc~", "note": "pdlang prints node 1; hvcc says Heavy; clang is the reference"}}
        trs = {
            "pdlang": make_tr("pdlang", [step("b", 15, out="", err="GRAPH LOWERING FAILED in /w/pdlang/work/c.pd", decisive=True)]),
            "hvcc": make_tr("hvcc", [step("b", 1, out="  1) Error pd2hv: Heavy cannot parse", decisive=True)]),
            "clang": make_tr("clang", [step("b", 1, err="c.c:1:1: error: clang says no", decisive=True)]),
            "pd-vanilla": make_tr("pd-vanilla", status="n/a", na_reason=rd.PD_VANILLA_NA),
        }
        labels = rd.assign_labels(scn["id"], ["pdlang", "hvcc", "clang"], "seed")
        pk = rd.judge_packet(trs, scn, labels, {"/w/pdlang/work": "$WORK"})
        blob = json.dumps(pk)
        self.assertEqual(set(pk["tools"]), set(labels.values()))
        for name in ("pdlang", "hvcc", "Heavy", "clang"):
            self.assertNotIn(name, blob, name)
        self.assertIn("$WORK/c.pd", blob)
        self.assertEqual(pk["judged_dimensions"], ["localisation"])
        self.assertEqual(pk["ground_truth"]["object"], "oscc~")
        a, b, c = labels["pdlang"], labels["hvcc"], labels["clang"]
        self.assertEqual(pk["ground_truth"]["note"], f"{a} prints node 1; {b} says {b}; {c} is the reference")
        self.assertEqual(pk["task"], f"Compile it with {a} or {b}.")
        self.assertNotIn("pd-vanilla", blob)

    def test_render_text_strips_ansi_clips_lines_and_marks_suite_steps(self):
        out = "\n".join(f"line {i}" for i in range(100))
        t = make_tr("hvcc", [step("b", 1, out="\x1b[91mred\x1b[0m\n" + out, decisive=True),
                             step("link", 0, role="suite")])
        txt = rd.render_text(t, head=5, tail=2)
        self.assertNotIn("\x1b", txt)
        self.assertIn("[... 94 lines omitted ...]", txt)
        self.assertIn("line 99", txt)
        self.assertIn("[suite check, not a user command]", txt)
        self.assertIn("# no usable artifact was produced", txt)

    def test_serialise_clips_long_output_but_keeps_size_and_hash(self):
        big = "A" * (rd.KEEP_HEAD + rd.KEEP_TAIL + 5000)
        t = make_tr(steps=[step("b", 0, out=big, err="short")])
        s = rd.serialise(t)["steps"][0]
        self.assertTrue(s["stdout_clipped"])
        self.assertFalse(s["stderr_clipped"])
        self.assertEqual(s["stdout_bytes"], len(big))
        self.assertEqual(s["stdout_sha256"], rd.sha256_bytes(big.encode()))
        self.assertIn("bytes omitted", s["stdout"])
        self.assertLess(len(s["stdout"]), len(big))
        self.assertEqual(t["steps"][0]["stdout"], big)       # the in-memory transcript is untouched


class JudgeAggregationTests(unittest.TestCase):
    def sample(self, n, scores, cal=None):
        return {"scenario_id": "C02-x", "sample": n,
                "calibration": cal or {c: {"localisation": 3} for c in rd.CAL_IDS},
                "tools": {"tool-A": {"scores": {d: {"score": s, "evidence": ["q"]} for d, s in scores.items()},
                                     "overall": 3, "suggestions": []}}}

    def test_median_spread_and_flag(self):
        samples = [self.sample(1, {"localisation": 2, "verbosity": 4}),
                   self.sample(2, {"localisation": 3, "verbosity": 2}),
                   self.sample(3, {"localisation": 3, "verbosity": 5})]
        agg = rd.aggregate_samples(samples)["tool-A"]
        self.assertEqual(agg["localisation"]["median"], 3)
        self.assertEqual(agg["localisation"]["spread"], 1)
        self.assertFalse(agg["localisation"]["flag"])           # spread 1 is allowed
        self.assertEqual(agg["verbosity"]["median"], 4)
        self.assertEqual(agg["verbosity"]["spread"], 3)
        self.assertTrue(agg["verbosity"]["flag"])               # spread above 1

    def test_null_scores_are_ignored(self):
        samples = [self.sample(1, {"localisation": None}), self.sample(2, {"localisation": 4})]
        self.assertEqual(rd.aggregate_samples(samples)["tool-A"]["localisation"]["scores"], [4])

    def test_calibration_deviation_flags_more_than_one_point(self):
        ref = {"CAL-1": {"localisation": 5, "verbosity": 5}, "CAL-2": {"localisation": 3}}
        judge = {"CAL-1": {"localisation": 4, "verbosity": 3}, "CAL-2": {}}
        flags = rd.calibration_deviation(judge, ref)
        self.assertEqual({(f["cal"], f["dim"]) for f in flags}, {("CAL-1", "verbosity"), ("CAL-2", "localisation")})
        self.assertEqual(rd.calibration_deviation({"CAL-1": {"localisation": 4, "verbosity": 4},
                                                   "CAL-2": {"localisation": 3}}, ref), [])

    def packet(self):
        return {"scenario_id": "C02-x", "judged_dimensions": ["localisation"],
                "tools": {"tool-A": "$ tool-A build\n[stderr]\nGRAPH   LOWERING FAILED: node 1\n"}}

    def test_validate_sample_rules(self):
        good = self.sample(1, {"localisation": 2})
        good["tools"]["tool-A"]["scores"]["localisation"]["evidence"] = ["GRAPH LOWERING FAILED: node 1"]
        self.assertEqual(rd.validate_sample(good, self.packet()), [])
        # no evidence
        bad = json.loads(json.dumps(good))
        bad["tools"]["tool-A"]["scores"]["localisation"]["evidence"] = []
        self.assertTrue(any("evidence" in e for e in rd.validate_sample(bad, self.packet())))
        # evidence not in the transcript
        bad = json.loads(json.dumps(good))
        bad["tools"]["tool-A"]["scores"]["localisation"]["evidence"] = ["a made-up quote"]
        self.assertTrue(any("verbatim" in e for e in rd.validate_sample(bad, self.packet())))
        # out-of-range score, wrong dimensions, missing calibration, too many suggestions
        bad = json.loads(json.dumps(good))
        bad["tools"]["tool-A"]["scores"]["localisation"]["score"] = 6
        self.assertTrue(any("1..5" in e for e in rd.validate_sample(bad, self.packet())))
        bad = json.loads(json.dumps(good))
        bad["tools"]["tool-A"]["scores"]["verbosity"] = {"score": None, "evidence": []}
        self.assertTrue(any("dimensions" in e for e in rd.validate_sample(bad, self.packet())))
        bad = json.loads(json.dumps(good))
        del bad["calibration"]["CAL-3"]
        self.assertTrue(any("CAL-3" in e for e in rd.validate_sample(bad, self.packet())))
        bad = json.loads(json.dumps(good))
        bad["tools"]["tool-A"]["suggestions"] = [{"text": "t", "impact": "high", "effort": "low"}] * 4
        self.assertTrue(any("three" in e for e in rd.validate_sample(bad, self.packet())))
        bad = json.loads(json.dumps(good))
        bad["tools"]["tool-A"]["suggestions"] = [{"text": "t", "impact": "huge", "effort": "low"}]
        self.assertTrue(any("impact" in e for e in rd.validate_sample(bad, self.packet())))
        # a null score needs no evidence
        nul = json.loads(json.dumps(good))
        nul["tools"]["tool-A"]["scores"]["localisation"] = {"score": None, "evidence": [], "note": "n/a"}
        self.assertEqual(rd.validate_sample(nul, self.packet()), [])


class RunnerMechanicsTests(unittest.TestCase):
    """The runner on a synthetic scenario: only shell builtins and coreutils, no compiler."""

    SCN = """
id = "T99-mech"
persona = "P2"
task = "make a thing"
compare = ["pdlang", "pd-vanilla"]
judged = ["effort"]
[tools.pdlang]
docs_allowed = "none"
files = ["in.txt"]
artifacts = ["out.bin"]
[[tools.pdlang.steps]]
id = "help"
cmd = "echo usage >&2; exit 2"
[[tools.pdlang.steps]]
id = "build"
cmd = "cp in.txt out.bin && echo built"
decisive = true
[[tools.pdlang.steps]]
id = "verify"
suite = true
cmd = "cmp in.txt out.bin"
[[tools.pdlang.steps]]
id = "crash"
cmd = "sh -c 'kill -SEGV $$'"
[[checks]]
id = "help_ok"
kind = "step_exit"
step = "help"
expect = "zero"
[[checks]]
id = "built"
kind = "exit_code"
expect = "zero"
[[checks]]
id = "verified"
kind = "step_exit"
step = "verify"
expect = "zero"
[[checks]]
id = "artifact"
kind = "artifact_exists"
[[checks]]
id = "two_commands"
kind = "commands_max"
n = 2
[[checks]]
id = "crash_is_signal_139"
kind = "step_exit"
step = "crash"
expect = 139
"""

    def test_run_tool_end_to_end(self):
        with tempfile.TemporaryDirectory() as d:
            sd = Path(d) / "scn"
            sd.mkdir()
            (sd / "scenario.toml").write_text(self.SCN)
            (sd / "in.txt").write_text("hello")
            scn = rd.load_scenario(sd)
            bin_dir = Path(d) / "bin"
            bin_dir.mkdir()
            out = Path(d) / "out"
            tr = rd.run_tool(scn, "pdlang", out, bin_dir)
            by = {c["id"]: c["result"] for c in tr["checks"]}
            self.assertEqual(by, {"help_ok": "fail", "built": "pass", "verified": "pass", "artifact": "pass",
                                  "two_commands": "pass", "crash_is_signal_139": "pass"})
            self.assertEqual([s["exit_code"] for s in tr["steps"]], [2, 0, 0, 139])
            self.assertEqual(tr["first_artifact"]["commands"], 2)       # help + build; the suite step is not counted
            self.assertEqual(tr["first_artifact"]["step_id"], "build")
            self.assertEqual(tr["inputs"], ["in.txt"])
            self.assertIn("out.bin", tr["files_after"])
            self.assertEqual(len(rd.counted_steps(tr)), 3)
            saved = json.loads((out / "T99-mech" / "pdlang" / "transcript.json").read_text())
            self.assertEqual(saved["steps"][1]["stdout"].strip(), "built")
            self.assertIn("$ cp in.txt out.bin", (out / "T99-mech" / "pdlang" / "transcript.txt").read_text())
            na = rd.run_tool(scn, "pd-vanilla", out, bin_dir)
            self.assertEqual(na["status"], "n/a")
            self.assertTrue((out / "T99-mech" / "pd-vanilla" / "transcript.json").is_file())

    def test_report_marks_judged_dimensions_pending_and_pd_vanilla_na(self):
        with tempfile.TemporaryDirectory() as d:
            sd = Path(d) / "scn"
            sd.mkdir()
            (sd / "scenario.toml").write_text(self.SCN)
            (sd / "in.txt").write_text("hello")
            scn = rd.load_scenario(sd)
            bin_dir = Path(d) / "bin"
            bin_dir.mkdir()
            out = Path(d) / "out"
            trs = [json.loads(json.dumps(rd.serialise(rd.run_tool(scn, t, out, bin_dir)))) for t in ("pdlang", "pd-vanilla")]
            rep = rd.build_report({"run_id": "r", "versions": {}}, trs, {scn["id"]: scn})
            rows = {r["tool"]: r for r in rep["rows"]}
            self.assertEqual(rows["pdlang"]["judged"], {"effort": "pending (judge)"})
            self.assertEqual(rows["pd-vanilla"]["judged"], {"effort": "N/A"})
            self.assertEqual(rows["pd-vanilla"]["summary"]["status"], "n/a")
            self.assertIn("pending (judge)", rep["judged_status"])
            md = rd.render_markdown(rep, {scn["id"]: scn})
            self.assertIn("effort = pending (judge)", md)
            self.assertIn("N/A", md)
            self.assertNotRegex(md, r"effort = [1-5]")

    def test_run_command_reports_signals_like_a_shell(self):
        with tempfile.TemporaryDirectory() as d:
            r = rd.run_command("sh -c 'kill -SEGV $$'", Path(d), dict(os.environ))
            self.assertEqual(r["exit_code"], 139)
            r = rd.run_command("echo out; echo err >&2; exit 3", Path(d), dict(os.environ))
            self.assertEqual((r["exit_code"], r["stdout"].strip(), r["stderr"].strip()), (3, "out", "err"))
            self.assertGreaterEqual(r["wall_s"], 0)

    def test_command_template_expands_hosts_dir(self):
        self.assertIn("/hosts/host_pdlang.c", rd.expand("cc {hosts}/host_pdlang.c"))
        self.assertTrue((Path(rd.DEVX_DIR) / "hosts" / "host_pdlang.c").is_file())
        self.assertTrue((Path(rd.DEVX_DIR) / "hosts" / "host_hvcc.c").is_file())


if __name__ == "__main__":
    unittest.main()
