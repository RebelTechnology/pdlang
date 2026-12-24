#!/usr/bin/env python3
"""Self-test for tests/tools/plibpd.py's pure functions and its gate comparator (plain python3, no
pytest): python3 tests/tools/test_plibpd.py. The comparator must fail on a fallen row, a broken trace, a new error, a
missing row and a passing row's move to or from inf dB, and pass an improved row; summarize() must class rows as
audible / silent / refused / error."""
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import plibpd as L  # noqa: E402

INF = float("inf")
FULL = "process 512\n" * 94  # one `process` line per host block of the 48128-frame render


def check(cond, msg):
    if not cond:
        raise AssertionError(msg)


def rec(seo, state, db=None, trace="exact", error=None):
    return {"seo": seo, "state": state, "db": db, "trace": trace, "error": error}


def full(seo, pd_peak, l_peak, snr=None, td=None, errors=(), rc=None, pd=True):
    r = {"seo": seo, "errors": list(errors)}
    if pd:
        r["pd"] = {"peak": pd_peak}
    if l_peak is not None:
        r["pdlang"] = {"peak": l_peak, "trace_lines": 1}
        if snr is not None:
            r["pdlang"].update({"snr": snr, "trace_diff": td, "pd_trace_lines": 1})
    if rc is not None:
        r["pdlang_rc"] = rc
    return r


def test_summarize():
    s = L.summarize(full("a", [1.0, 0.5], [1.0, 0.5], [120.0, 95.5]))
    check(s["state"] == "audible" and s["db"] == 95.5 and s["trace"] == "exact", f"audible: {s}")
    s = L.summarize(full("s", [0.0, 0.0], [0.0, 0.0], [0.0, 0.0], td={"line": 3}))
    check(s["state"] == "silent" and s["db"] is None and s["trace"] == "differs", f"silent: {s}")
    s = L.summarize(full("half", [0.0, 0.0], [0.1, 0.0], [-INF, INF]))
    check(s["state"] == "audible" and s["db"] == -INF, f"pd silent, pdlang not: audible, not silent: {s}")
    s = L.summarize(full("r", [1.0, 1.0], None, errors=["PDLANG: pdlang render-emit-ctx rc=15:\nGRAPH ..."], rc=15))
    check(s["state"] == "refused" and s["error"].startswith("PDLANG: pdlang render-emit-ctx rc=15"), f"refused: {s}")
    s = L.summarize(full("e", [1.0, 1.0], None, errors=["PDLANG: pdlang link:\nundefined"]))
    check(s["state"] == "error", f"link error: {s}")
    s = L.summarize(full("p", None, None, errors=["PD: RuntimeError: rc=4"], pd=False))
    check(s["state"] == "error", f"pd error: {s}")
    s = L.summarize(full("p2", None, None, errors=["PD: x", "PDLANG: render-emit-ctx rc=15"], rc=15, pd=False))
    check(s["state"] == "error", f"pd error + refusal is an error, not a refusal: {s}")


def test_compare():
    base = [rec("held", "audible", INF), rec("fell", "audible", 95.0), rec("trace", "audible", 120.0),
            rec("newerr", "audible", 40.0, trace="differs"), rec("missing", "silent"),
            rec("improved", "audible", 51.55), rec("fixed", "refused", trace=None, error="R1"),
            rec("trace_fixed", "silent", trace="differs"), rec("still_low", "audible", 5.0),
            rec("silent_held", "silent"), rec("silent_lost", "silent"), rec("refused_held", "refused", trace=None),
            rec("moved", "audible", 147.0), rec("rose", "audible", 147.03), rec("left_inf", "audible", INF),
            rec("low_to_inf", "audible", 60.0), rec("inf_fell", "audible", INF)]
    cur = [rec("held", "audible", INF), rec("fell", "audible", 89.99), rec("trace", "audible", 120.0, trace="differs"),
           rec("newerr", "error", trace=None, error="PDLANG: boom"),
           rec("improved", "audible", 142.48), rec("fixed", "audible", 30.0, trace="differs"),
           rec("trace_fixed", "silent"), rec("still_low", "audible", 4.0), rec("silent_held", "silent"),
           rec("silent_lost", "audible", 3.0), rec("refused_held", "refused", trace=None), rec("brand_new", "silent"),
           rec("moved", "audible", 152.0), rec("rose", "audible", INF), rec("left_inf", "audible", 150.0),
           rec("low_to_inf", "audible", INF), rec("inf_fell", "audible", 80.0)]
    fails, better, other = L.compare(base, cur)
    kinds = sorted(f.split(":")[0] for f in fails)
    check(kinds == ["FELL fell", "FELL inf_fell", "FELL silent_lost", "LEFT_INF left_inf", "MISSING missing",
                    "NEWERR newerr", "ROSE rose", "TRACE trace"], f"failures: {fails}")
    check("ROSE rose: was 147.03, now inf dB: retake the baseline (--write-baseline) with this change" in fails
          and "LEFT_INF left_inf: was inf, now 150.00 dB: the row is no longer exact" in fails, f"texts: {fails}")
    bk = sorted(b.split(":")[0] for b in better)
    check(bk == ["IMPROVED fixed", "IMPROVED improved", "IMPROVED low_to_inf", "IMPROVED trace_fixed"],
          f"improvements: {better}")
    check(any(o.startswith("NEW brand_new") for o in other), f"new row reported: {other}")
    check("MOVED moved: 147.00 -> 152.00 dB" in other and any(o.startswith("MOVED still_low") for o in other)
          and not any("still_low" in f for f in fails) and not any(o.startswith("MOVED held") for o in other),
          f"moves reported, a low row staying low is no failure, inf held is no move: {other}")
    # a rise to inf fails until the baseline is retaken: the report written as --write-baseline writes it then passes
    retaken = json.loads(L.baseline_text("pdlang", "", cur))["rows"]
    check(retaken[cur.index(rec("rose", "audible", INF))]["db"] == INF, f"inf survives the baseline file: {retaken}")
    f4, b4, o4 = L.compare(retaken, cur)
    check(f4 == [] and b4 == [] and o4 == [], f"against the retaken baseline: {f4} {b4} {o4}")
    # the plain improved-row case on its own passes
    f2, b2, _ = L.compare([rec("x", "audible", 51.55, trace="differs")], [rec("x", "audible", 152.5)])
    check(f2 == [] and len(b2) == 2, f"an improved row passes: {f2} {b2}")
    # identical reports pass
    f3, b3, o3 = L.compare(base, base)
    check(f3 == [] and b3 == [] and o3 == [], f"identical: {f3} {b3} {o3}")


def test_moved():
    base = [rec("same", "audible", 95.0), rec("tiny", "audible", 95.0), rec("db", "audible", 95.0),
            rec("inf", "audible", INF), rec("inf_held", "audible", INF), rec("state", "silent"),
            rec("trace", "silent"), rec("err", "error", trace=None, error="a"), rec("gone", "silent")]
    cur = [rec("same", "audible", 95.0), rec("tiny", "audible", 95.05), rec("db", "audible", 94.8),
           rec("inf", "audible", 150.0), rec("inf_held", "audible", INF), rec("state", "audible", 3.0),
           rec("trace", "silent", trace="differs"), rec("err", "error", trace=None, error="b"), rec("new", "silent")]
    mv = L.moved(base, cur)
    check(mv == ["db: audible 95.00 dB, trace exact -> audible 94.80 dB, trace exact",
                 "inf: audible inf dB, trace exact -> audible 150.00 dB, trace exact",
                 "state: silent, trace exact -> audible 3.00 dB, trace exact",
                 "trace: silent, trace exact -> silent, trace differs",
                 "gone: silent, trace exact -> absent",
                 "new: absent -> silent, trace exact"], f"moved: {mv}")
    check(L.moved(base, base) == [], "identical: no moved row")
    check(not L.db_moved(float("nan"), float("nan")) and L.db_moved(float("nan"), 1.0), "nan")
    check("rows: 1 audible (1 >= 90 dB)" in L.tally_text([rec("a", "audible", 95.0)]), "tally_text")


def test_tally_and_events():
    n = L.tally([rec("a", "audible", INF), rec("b", "audible", 80.0, trace="differs"), rec("c", "silent"),
                 rec("d", "refused", trace=None)])
    check(n["audible"] == 2 and n["pass90"] == 1 and n["silent"] == 1 and n["refused"] == 1
          and n["trace_exact"] == 2 and n["trace_differs"] == 1, f"tally: {n}")
    ev, skipped = L.pd_events("process 512\nsend Channel-A 0 0.25\nsend __hv_notein 0 60 100 1\nprocess 512\n"
                              "send Button_1 0\nsend x 0 1 2\n")
    check(ev == "512 float Channel-A 0.25\n512 note 1 60 100\n1024 bang Button_1\n", f"pd_events: {ev!r}")
    check(skipped == ["send x 0 1 2"], f"unmapped: {skipped}")
    tr = L.pd_trace("pd_time: ms=0.000000\npd_print: Pd version 0.56\npd_time: ms=10.6666\npd_print: x: 1\n"
                    "pd_send: ms=21.3333 GATE_OUT: 0\n")
    check(tr == ["@10.667 x: 1", "@21.333 send GATE_OUT: 0"], f"pd_trace: {tr}")
    check(L.trace_diff(["a", "b"], ["a", "b"]) is None, "same trace")
    check(L.trace_diff(["a", "b"], ["a", "c"])["line"] == 1, "differs at 1")
    check(L.trace_diff(["a"], ["a", "b"]) == {"line": 1, "pd": None, "pdlang": "b"}, "longer pdlang trace")


def test_c1_nan():
    # C1: a printed `nan` and `-nan` are equal; nothing else is folded.
    check(L.trace_diff(["@5.000 o14: -nan"], ["@5.000 o14: nan"]) is None, "-nan == nan")
    check(L.trace_diff(["@5.000 x: nan -nan"], ["@5.000 x: -nan nan"]) is None, "list of NaNs")
    check(L.trace_diff(["@5.000 x: -nan"], ["@5.000 x: -inf"])["line"] == 0, "-nan != -inf")
    check(L.trace_diff(["@5.000 x: -1"], ["@5.000 x: 1"])["line"] == 0, "-1 != 1")
    check(L.trace_diff(["@5.000 s: x-nan"], ["@5.000 s: xnan"])["line"] == 0, "a symbol ending in -nan")
    check(L.parse_trace_list(TRACE_LIST)["test-isnan"] == ("exact", ""), "a NaN row of a trace list")


# A trace list as a --trace-list file holds one: a comment header, `exact` rows and `value` rows whose causes hold
# quotes, colons, `<...>` and parentheses.
TRACE_LIST = """# trace list, libpd mode: every row of the run.
# `<row> exact` must stay line-exact; `<row> value <cause>` must stay >= 90 dB by value.
test-abs exact
test-cbrt value libpd's vector loop calls glibc libmvec _ZGVbN4v_cbrtf: cbrt(0.5) prints 0.7937, pdlang's cbrtf 0.793701 (1 ulp)
test-div value Pd posts "expr~ divide by zero detected - '<box>'" to its console (ex_dzdetect, a post, not a print)
test-isnan exact
p141f_dz value Pd posts "expr~ divide by zero detected - '<box>'" to its console
"""

def test_deviations():
    """A fallen row listed in the exception list is LISTED, not a failure; an unlisted fallen row, a listed
    row's new error, broken trace or absence still fail; the shipped files parse."""
    devs = L.parse_deviations("# header\n\nlisted osc-1word FM modulator below sr/512  # trailing comment\n"
                              "listed_err osc-1word x\nlisted_trace osc-1word x\nlisted_gone osc-1word x\n")
    check(devs["listed"] == ("osc-1word", "FM modulator below sr/512") and len(devs) == 4, f"parse: {devs}")
    try:
        L.parse_deviations("row-without-reason osc-1word\n")
        check(False, "a line without a reason must be refused")
    except ValueError:
        pass
    base = [rec("listed", "audible", 90.83), rec("unlisted", "audible", 91.0), rec("listed_err", "audible", 95.0),
            rec("listed_trace", "audible", 95.0), rec("listed_gone", "silent")]
    cur = [rec("listed", "audible", 84.58), rec("unlisted", "audible", 84.0),
           rec("listed_err", "error", trace=None, error="PDLANG: boom"),
           rec("listed_trace", "audible", 95.0, trace="differs")]
    fails, _, other = L.compare(base, cur, devs)
    kinds = sorted(f.split(":")[0] for f in fails)
    check(kinds == ["FELL unlisted", "MISSING listed_gone", "NEWERR listed_err", "TRACE listed_trace"],
          f"failures with a list: {fails}")
    check(any(o.startswith("LISTED listed:") and "osc-1word" in o for o in other), f"listed fall: {other}")
    # a listed row's rise to inf still fails (a rise is never a deviation); a listed row may leave inf
    ldevs = {"lrose": ("osc-1word", "x"), "lleft": ("osc-1word", "y")}
    f5, _, o5 = L.compare([rec("lrose", "audible", 147.03), rec("lleft", "audible", INF)],
                          [rec("lrose", "audible", INF), rec("lleft", "audible", 150.0)], ldevs)
    check([f.split(":")[0] for f in f5] == ["ROSE lrose"]
          and o5 == ["LISTED lleft: was inf dB, now 150.00 dB (deviation osc-1word: y)"], f"listed inf: {f5} {o5}")
    # without the list, the same fall fails
    f0, _, o0 = L.compare(base[:1], cur[:1])
    check([f.split(":")[0] for f in f0] == ["FELL listed"] and not any(o.startswith("LISTED") for o in o0),
          f"no list: {f0}")
    for mode in ("libpd", "pdlang"):
        p = L.deviations_path(mode)
        if p.is_file():
            d = L.parse_deviations(p.read_text())
            check(all(v[0] in ("osc-1word", "sample-clock") for v in d.values()), f"{p}: unknown deviation: {d}")


def test_trace_list():
    # the trace-list gate (plibpd.py --trace-list)
    lst = L.parse_trace_list("# c\nok exact\nbad exact\ndz differs Pd's console post\nrf refused cause\n"
                             "gone exact\nfix differs x\nerr exact\nref exact\n")
    check(lst["dz"] == ("differs", "Pd's console post") and lst["ok"] == ("exact", ""), f"parse: {lst}")
    for bad in ("a", "a nope x", "a exact extra"):
        try:
            L.parse_trace_list(bad)
            check(False, f"accepted {bad!r}")
        except ValueError:
            pass
    cur = [rec("ok", "silent"), rec("bad", "silent", trace="differs"), rec("dz", "silent", trace="differs"),
           rec("rf", "refused", trace=None, error="R"), rec("fix", "silent"), rec("new", "silent"),
           rec("err", "error", trace=None, error="E"), rec("ref", "refused", trace=None, error="R2")]
    fails, notes = L.trace_gate(lst, cur)
    kinds = sorted(f.split(":")[0] for f in fails)
    check(kinds == ["ERROR err", "MISSING gone", "REFUSED ref", "TRACE bad", "UNLISTED new"], f"fails: {fails}")
    check([n.split(":")[0] for n in notes] == ["IMPROVED fix"], f"notes: {notes}")


def test_no_receivers_skips_the_probe():
    # a patch with no receiver gets the empty event list without hvcc's probe (which fails on
    # a patch hvcc cannot build); one with a receiver, in the patch or an abstraction of its folder, keeps the probe.
    import tempfile
    import types
    from pathlib import Path
    head = "#N canvas 0 0 900 700 10;\n"
    with tempfile.TemporaryDirectory() as t:
        t = Path(t)
        for name, files, want in [
            ("none", {"p.pd": head + "#X obj 20 20 fexpr~ \\$y1 + 1;\n#X obj 20 80 dac~;\n"}, True),
            ("recv", {"p.pd": head + "#X obj 20 20 r gain @hv_param;\n"}, False),
            ("long", {"p.pd": head + "#X obj 20 20 receive x;\n"}, False),
            ("midi", {"p.pd": head + "#X obj 20 20 notein;\n"}, False),
            ("abs", {"p.pd": head + "#X obj 20 20 sub;\n", "sub.pd": head + "#X obj 1 2 r\nx;\n"}, False),
            ("named", {"p.pd": head + "#X obj 20 20 rpole~ 0.5;\n#X obj 20 40 random 4;\n"}, True),
        ]:
            d = t / name
            d.mkdir()
            for f, text in files.items():
                (d / f).write_text(text)
            check(L.no_receivers(d / "p.pd") == want, f"no_receivers {name}: want {want}")
        # one(): the probe is not run for the receiver-free patch (a probe here raises).
        def boom(*a, **k):
            raise RuntimeError("hvcc probe ran")
        fake_pr = types.SimpleNamespace(probe_ref=boom, gen_events=lambda recv: (FULL, {}), HERE=t / "nowhere")
        fake_pv = types.SimpleNamespace(write_adc_input=lambda d: d / "adc.f32")
        fake_s = types.SimpleNamespace(sh=boom)
        old = L._heavy
        L._heavy = lambda: (None, fake_pv, fake_pr, fake_s)
        try:
            r = L.one(("bin", "drv", t / "out", str(t / "none" / "p.pd"), "libpd"))
            check(r.get("probe_skipped") and not any(e.startswith("events") for e in r["errors"]), f"skip: {r}")
            r = L.one(("bin", "drv", t / "out", str(t / "recv" / "p.pd"), "libpd"))
            check(any("hvcc probe ran" in e for e in r["errors"]) and "probe_skipped" not in r, f"probe: {r}")
        finally:
            L._heavy = old


def test_value_compare():
    # the by-value trace compare and the `value` trace-list verdict.
    vc = L.value_compare
    check(vc(["@1.000 x: 0.5 a"], ["@1.000 x: 0.5 a"])["db"] == INF, "equal")
    r = vc(["@10.000 print: 0.7937"], ["@10.000 print: 0.793701"])  # libmvec cbrtf, 1 ulp as printed
    check(r["db"] >= 90.0 and r["line"] == 0, f"1-ulp float: {r}")
    r = vc(["@1.333 expr~ divide by zero detected - '$v1/$v2'", "@1.333 print: 0"], ["@1.333 print: 0"])
    check(r["db"] == INF and r["pd_console"] == ["@1.333 expr~ divide by zero detected - '$v1/$v2'"]
          and r["pdlang_console"] == [], f"console line ignored: {r}")
    for post in ("@1.333 expr: '$x1[-64]' - input vector index <  -VectorSize, (vector x1[-64.000000])",
                 "@1.333 fexpr~: index assumed to be = -64", "@1.333 fexpr~: no error report till next reset",
                 "@1.333 fexpr~: '$x1 + $y1[-64]' - bad output index, (-64.000000)",
                 "@0.000 expr divide by zero detected - '$i1/0'", "@2.000 error: x: no method"):
        check(L.is_console(post), f"console post: {post}")
    check(not L.is_console("@1.000 print: 0.5") and not L.is_console("@1.000 expr: 1"), "a print is not a post")
    # canvas_connect's `connection failed` post (bad or repeated `#X connect`) of real probe rows
    for post in ("@0.000 e04_send_right_inlet.pd 1 0 2 1 (message->send) connection failed",
                 "@0.000 f73_sr13.pd 5 0 0 1 (message->send) connection failed",
                 "@0.000 pdc_sig.pd 0 0 1 0 (osc~->*~) connection failed",
                 "@0.000 my sub 9 0 2 0 (???->dac~) connection failed",
                 "@0.000 verbose(3): io pair already connected",
                 "@0.000 verbose(3): cannot connect to non-existing object",
                 "@0.000 verbose(3): cannot connect non-existing object",
                 "@0.000 verbose(3): cannot connect unpatchable object"):
        check(L.is_console(post), f"connect post: {post}")
    check(not L.is_console("@1.000 print: connection failed")
          and not L.is_console("@1.000 verbose(3): 1")
          and not L.is_console("@1.000 x: 1 0 2 1 (a->b) connection failed later"), "a print is not a connect post")
    r = vc(["@0.000 verbose(3): io pair already connected",
            "@0.000 pdc_sig.pd 0 0 1 0 (osc~->*~) connection failed", "@0.000 dup: 0.1"], ["@0.000 dup: 0.1"])
    check(r["db"] == INF and len(r["pd_console"]) == 2, f"repeat posts ignored by value: {r}")
    r = vc(["@0.000 e08_edge_into_receive.pd 1 0 3 0 (message->receive) connection failed", "@0.000 print: 1"],
           ["@0.000 print: 1"])
    check(r["db"] == INF and r["pdlang_console"] == [], f"connect post ignored by value: {r}")
    r = vc(["@1.000 x: 1"], ["@1.000 x: 1.001"])
    check(r["db"] < 90.0 and abs(r["db"] - 60.0) < 0.01, f"off by 1e-3 relative: {r}")
    check(vc(["@1.000 x: nan 1"], ["@1.000 x: -nan 1"])["db"] == INF, "NaN vs -nan equal (C1)")
    check(vc(["@1.000 x: 0"], ["@1.000 x: 1e-09"])["db"] == -INF, "ref 0 vs 1e-9 fails")
    check(vc(["@1.000 x: inf"], ["@1.000 x: 1e+38"])["db"] == -INF, "non-finite ref must be equal")
    check(vc(["@1.000 x: 1"], ["@1.000 y: 1"])["db"] == -INF, "a label differs")
    check(vc(["@1.000 x: 1"], ["@2.000 x: 1"])["db"] == -INF, "the time differs")
    check(vc(["@1.000 x: 1", "@1.000 x: 2"], ["@1.000 x: 1"])["db"] == -INF, "a line missing")
    check(vc(["@1.000 x: 1 2"], ["@1.000 x: 1"])["db"] == -INF, "an atom missing")
    # summarize() keeps the dB; the `value` verdict passes >= 90, fails below, on a refusal and on an error
    s = L.summarize(full("v", [0.0, 0.0], [0.0, 0.0], [0.0, 0.0], td={"line": 0}))
    check("vdb" not in s, f"no value without trace_value: {s}")
    f = full("v", [0.0, 0.0], [0.0, 0.0], [0.0, 0.0], td={"line": 0})
    f["pdlang"]["trace_value"] = {"db": 118.0}
    check(L.summarize(f)["vdb"] == 118.0, "vdb kept")
    lst = L.parse_trace_list("ok value 1 ulp\nlow value 1e-3\nrf value x\ner value x\nfix value x\nnov value x\n")
    check(lst["ok"] == ("value", "1 ulp"), f"parse value: {lst}")
    vr = dict(rec("ok", "silent", trace="differs"), vdb=118.0)
    lo = dict(rec("low", "silent", trace="differs"), vdb=60.0)
    cur = [vr, lo, rec("rf", "refused", trace=None, error="R"), rec("er", "error", trace=None, error="E"),
           rec("fix", "silent"), rec("nov", "silent", trace="differs")]
    fails, notes = L.trace_gate(lst, cur)
    kinds = sorted(x.split(":")[0] for x in fails)
    check(kinds == ["ERROR er", "REFUSED rf", "VALUE low", "VALUE nov"], f"value fails: {fails}")
    check([n.split(":")[0] for n in notes] == ["IMPROVED fix"], f"value notes: {notes}")
    lst = L.parse_trace_list(TRACE_LIST)
    check(sorted(lst) == ["p141f_dz", "test-abs", "test-cbrt", "test-div", "test-isnan"], f"fixture rows: {lst}")
    check(lst["test-abs"] == ("exact", "") and lst["test-cbrt"][0] == "value"
          and lst["test-div"][1].startswith("Pd posts \"expr~ divide by zero detected - '<box>'\""),
          f"fixture verdicts and causes: {lst}")


def test_pd_trace_chunks():
    # real pd_io_driver.c stderr of multi-atom prints (captured by a probe script kept outside this
    # repository), every chunk joined as libpd passed it.
    cap = L.HARNESS.parent / "fixtures" / "plibtrace" / "captured"
    tr = L.pd_trace((cap / "t155a_packprint.pd.stderr.txt").read_text())
    check(tr[:3] == ["@0.000 xy: 0 0 0", "@35.000 xy: 1 1 1", "@70.000 xy: 2 2 2"] and len(tr) == 29,
          f"pack f f f -> print: {tr[:3]} ({len(tr)} lines)")
    check(not any("  " in x or "pd_print" in x for x in tr), f"no double space, no marker: {tr}")
    tr = L.pd_trace((cap / "t155b_listsym.pd.stderr.txt").read_text())
    check(tr[:3] == ["@0.000 l: list foo\\ bar 1 x", "@0.000 s: symbol a\\ b", "@0.000 lst: 0.3 0.9"],
          f"lists and escaped-space symbols: {tr[:3]}")
    # a chunk boundary inside an atom, an empty chunk, a chunk that is only spaces: nothing added or removed inside
    tr = L.pd_trace("pd_time: ms=1.0\npd_print: x: abpd_print: cdpd_print: pd_print:  \\ epd_print: \n")
    check(tr == ["@1.000 x: abcd \\ e"], f"chunks: {tr}")


def test_empty_symbol_trace():
    # a printed empty symbol ends Pd's line and pdlang's with the separator space: both sides drop it
    ptr = L.pd_trace("pd_time: ms=2.0\npd_print: s: symbol \n")
    ltr = L.pdlang_trace([{"ms": 2.0, "text": "s: symbol "}, {"ms": 3.0, "text": "x: a b"}])
    check(ptr == ["@2.000 s: symbol"], f"pd side: {ptr}")
    check(ltr == ["@2.000 s: symbol", "@3.000 x: a b"], f"pdlang side: {ltr}")
    check(L.trace_diff(ptr, ltr[:1]) is None, f"empty symbol differs: {ptr} vs {ltr}")


def test_events_file():
    # a row folder's own events file first, then plib's, then generated.
    import tempfile
    from pathlib import Path
    with tempfile.TemporaryDirectory() as t:
        t = Path(t)
        row, plib = t / "p1_x", t / "plib"
        row.mkdir()
        (plib / "events").mkdir(parents=True)
        pd = row / "p1_x.pd"
        pd.write_text("#N canvas 0 0 900 700 10;\n")
        check(L.events_file(pd, plib) == ("generated", None), "none: generated")
        (plib / "events" / "p1_x.events.txt").write_text("process 512\n")
        check(L.events_file(pd, plib) == ("plib", plib / "events" / "p1_x.events.txt"), "plib override")
        (row / "p1_x.events.txt").write_text("process 512\n")
        check(L.events_file(pd, plib) == ("probe", row / "p1_x.events.txt"), "the row folder's file first")
        # a row's own list of floats and bangs into a plain receive, with comment lines, reads without a skip
        (row / "p1_x.events.txt").write_text("# floats and bangs into r Channel-A\nprocess 512\n"
                                             "send Channel-A 0 0.25\nprocess 512\nsend Channel-A 0\n" + FULL[24:])
        src, f = L.events_file(pd, plib)
        ev, skipped = L.pd_events(f.read_text()) if f else ("", ["no file"])
        check(src == "probe" and not skipped and "float Channel-A" in ev and "bang Channel-A" in ev,
              f"float and bang row: {src} {skipped} {ev!r}")


def test_one_reads_row_events():
    # one() sends a row folder's own events file (with only plib's events dir, this row would get the generated,
    # empty list).
    import tempfile
    import types
    from pathlib import Path
    with tempfile.TemporaryDirectory() as t:
        t = Path(t)
        row, plib = t / "p1_x", t / "plib"
        row.mkdir()
        (plib / "events").mkdir(parents=True)
        pd = row / "p1_x.pd"
        pd.write_text("#N canvas 0 0 900 700 10;\n")
        (row / "p1_x.events.txt").write_text("send Channel-A 0 0.5\nprocess 512\nsend Channel-A 0\n" + FULL[12:])

        def boom(*a, **k):
            raise RuntimeError("not run in this test")
        fake_pr = types.SimpleNamespace(probe_ref=boom, gen_events=lambda recv: (FULL, {}), HERE=plib)
        fake_pv = types.SimpleNamespace(write_adc_input=lambda d: d / "adc.f32")
        old = L._heavy
        L._heavy = lambda: (None, fake_pv, fake_pr, types.SimpleNamespace(sh=boom))
        try:
            r = L.one(("bin", "drv", t / "out", str(pd), "libpd"))
        finally:
            L._heavy = old
        check(r.get("events") == 2 and r.get("events_source") == "probe" and r.get("events_override")
              and (t / "out" / "p1_x" / "pd_events.txt").read_text() == "0 float Channel-A 0.5\n512 bang Channel-A\n",
              f"one() with a row events file: {r}")


def test_events_file_before_probe():
    # A patch with a receiver whose hvcc build crashes (the probe raises, as hv2ir does) runs with its own events
    # file: the file is looked for before hvcc's receiver probe, which only feeds the generated list.
    import tempfile
    import types
    from pathlib import Path
    with tempfile.TemporaryDirectory() as t:
        t = Path(t)
        row, plib = t / "p1_r", t / "plib"
        row.mkdir()
        (plib / "events").mkdir(parents=True)
        pd = row / "p1_r.pd"
        pd.write_text("#N canvas 0 0 900 700 10;\n#X obj 20 20 r gain @hv_param;\n")
        (row / "p1_r.events.txt").write_text("send gain 0 0.5\n" + FULL)

        def boom(*a, **k):
            raise RuntimeError("hvcc probe ran")

        def no_render(*a, **k):
            raise RuntimeError("not run in this test")
        fake_pr = types.SimpleNamespace(probe_ref=boom, gen_events=lambda recv: (FULL, {}), HERE=plib)
        fake_pv = types.SimpleNamespace(write_adc_input=lambda d: d / "adc.f32")
        old = L._heavy
        L._heavy = lambda: (None, fake_pv, fake_pr, types.SimpleNamespace(sh=no_render))
        try:
            check(not L.no_receivers(pd), "the patch has a receiver")
            r = L.one(("bin", "drv", t / "out", str(pd), "libpd"))
        finally:
            L._heavy = old
        check(r.get("events_source") == "probe" and r.get("probe_skipped") and r.get("events") == 1
              and not any("hvcc probe ran" in e or e.startswith("events") for e in r["errors"]),
              f"one() with a row events file and a crashing probe: {r}")


def test_events_length_checked_before_render():
    # An events text with another number of `process` lines than the render's host blocks fails before any render, naming
    # the file (or "generated"), the count found and the count expected; the exact count passes untouched.
    import tempfile
    import types
    from pathlib import Path
    want = "`process` line(s), 94 expected (48128 frames at 512 per host block)"
    check(L.events_length_error(FULL, "f") is None, "94 process lines pass")
    check(L.events_length_error("send a 0 1\n# process 512\n" + FULL, "f") is None, "comments and sends are not counted")
    check(L.events_length_error("process 512\n", "f") == f"f: 1 {want}", f"one: {L.events_length_error('process 512', 'f')}")
    check(L.events_length_error(FULL + "process 512\n", "g") == f"g: 95 {want}", "too many")
    check(L.events_length_error("", "generated") == f"generated: 0 {want}", "none")
    calls = []

    def render(*a, **k):
        calls.append(a)
        raise RuntimeError("rendered")
    with tempfile.TemporaryDirectory() as t:
        t = Path(t)
        row, plib = t / "p1_n", t / "plib"
        row.mkdir()
        (plib / "events").mkdir(parents=True)
        pd = row / "p1_n.pd"
        pd.write_text("#N canvas 0 0 900 700 10;\n")
        fake_pv = types.SimpleNamespace(write_adc_input=lambda d: d / "adc.f32")
        old = L._heavy
        gen = [FULL]
        fake_pr = types.SimpleNamespace(probe_ref=render, gen_events=lambda recv: (gen[0], {}), HERE=plib)
        L._heavy = lambda: (None, fake_pv, fake_pr, types.SimpleNamespace(sh=render))
        try:
            ev = row / "p1_n.events.txt"
            for name, text, n in [("too few", "send a 0 1\nprocess 512\n", 1), ("too many", FULL + "process 512\n", 95)]:
                ev.write_text(text)
                r = L.one(("bin", "drv", t / "out", str(pd), "libpd"))
                check(r["errors"] == [f"events: {ev}: {n} {want}"] and not calls, f"{name}: {r['errors']} {calls}")
                s = L.summarize(r)
                check(s["state"] == "error" and s["error"] == r["errors"][0], f"{name}: summarize {s}")
                check(r["errors"][0] in L.line(r), f"{name}: the table's notes column")
            ev.write_text(FULL)  # exact: the render starts (the fake driver fails there, past the check)
            r = L.one(("bin", "drv", t / "out", str(pd), "libpd"))
            check(calls and not any(e.startswith("events") for e in r["errors"]), f"exact: {r['errors']} {calls}")
            ev.unlink()
            gen[0] = "process 512\n" * 3  # generated list of the wrong length
            calls.clear()
            r = L.one(("bin", "drv", t / "out", str(pd), "libpd"))
            check(r["errors"] == [f"events: generated: 3 {want}"] and not calls, f"generated: {r['errors']}")
        finally:
            L._heavy = old


def test_segser():
    # the report-only worst-segment SER of the per-channel m["snr"].
    import math
    import struct
    n = L.NBLK * L.BS
    pl = [0.5 * math.sin(2 * math.pi * 441.0 * i / 48000.0) for i in range(n)]
    pr = [0.5 * math.cos(2 * math.pi * 331.0 * i / 48000.0) for i in range(n)]
    lr = list(pr)
    for i in range(20 * 1024, 21 * 1024):
        lr[i] += 3.5e-5  # global ~99.7 dB, segment 20 ~80 dB
    db, ch, k, t = L.segser_record([pl, pr], [list(pl), lr])
    check((ch, k, t) == (1, 20, round(20 * 1024 / 48000, 4)) and 79.0 < db < 81.0, f"hidden error {db} {ch} {k}")
    check(L.segser_record([pl, pr], [list(pl), list(pr)]) == [math.inf, None, None, None], "identical -> inf")
    nan_a = struct.unpack("<f", struct.pack("<I", 0xffc00000))[0]
    a, b = list(pl), list(pl)
    a[9], b[9] = nan_a, float("nan")
    check(L.segser_record([a], [b])[0] == math.inf, "NaN vs NaN (payloads differ) matches, as C1")
    b[10] = 1.0
    s = L.segser_record([a], [b])
    check(s[1:3] == [0, 0] and math.isfinite(s[0]) and s[0] < 60.0, f"a finite difference is scored {s}")
    b[10], b[11] = a[10], math.inf
    check(L.segser_record([a], [b])[:3] == [-math.inf, 0, 0], "finite vs inf -> -inf")
    check(L.segser_record([pl], [pl[:-1]]) is None, "length mismatch -> None, never an error")

    def row(seo, snr, seg, peak=0.5):
        return {"seo": seo, "errors": [], "pd": {"peak": [peak, peak]},
                "pdlang": {"peak": [peak, peak], "snr": snr, "trace_diff": None, "segser": seg}}
    rows = [row("hid", [99.7, math.inf], [80.0, 1, 20, 0.4267]), row("ok", [math.inf] * 2, [math.inf, None, None, None]),
            row("sil", [math.inf] * 2, [math.inf, None, None, None], 0.0), row("old", [95.0, 95.0], None)]
    out = L.segser_lines(rows, "libpd")
    check(all(x.startswith("plibpd segser (libpd)") for x in out), f"prefix {out}")
    check("plibpd segser (libpd) global:        inf=1 >=90=2 60-90=0 <60=0 nan=0" in out, f"global {out}")
    check("plibpd segser (libpd) worst-segment: inf=1 >=90=0 60-90=1 <60=0 nan=0 missing=1" in out, f"seg {out}")
    check("plibpd segser (libpd) hidden hid global=99.70 seg=80.00 ch=1 segment=20 t=0.4267s" in out, f"hidden {out}")
    check(L.records(rows) == L.records([dict(r, pdlang={k: v for k, v in r["pdlang"].items() if k != "segser"})
                                        for r in rows]), "the gate's records ignore segser")


def test_pdlang_argv_exposes_every_receive():
    # The row's events address plain receives too, so the build keeps every receive a host entry point.
    a = L.pdlang_argv("/b/pdlang", "r/r.pd", "w/libpd.o", "libpd", ["-O1"])
    check(a == ["/b/pdlang", "render-emit-ctx", "r/r.pd", "w/libpd.o", "-fcompat=libpd", "--host-receive-all", "-O1"],
          f"argv {a}")


def test_pdlang_argv_default_receive_marker():
    # A row folder holding `<stem>.default-receive` builds under the default receive rule: no --host-receive-all.
    import tempfile
    from pathlib import Path
    with tempfile.TemporaryDirectory() as t:
        pd = Path(t) / "r" / "r.pd"
        pd.parent.mkdir()
        pd.write_text("#N canvas 0 0 450 300 12;\n")
        want = ["/b/pdlang", "render-emit-ctx", str(pd), "w/o.o", "-fcompat=pdlang"]
        a = L.pdlang_argv("/b/pdlang", pd, "w/o.o", "pdlang", ["-O1"])
        check(a == want[:5] + ["--host-receive-all", "-O1"], f"argv without the marker {a}")
        (pd.parent / "other.default-receive").write_text("")
        a = L.pdlang_argv("/b/pdlang", pd, "w/o.o", "pdlang", ["-O1"])
        check(a == want + ["--host-receive-all", "-O1"], f"another stem's marker {a}")
        (pd.parent / "r.default-receive").write_text("")
        a = L.pdlang_argv("/b/pdlang", pd, "w/o.o", "pdlang", ["-O1"])
        check(a == want + ["-O1"], f"argv with the marker {a}")


def test_rows_collide():
    # A rows file whose rows share a folder name (two .pd files in one folder, two folders of one name, or one path twice)
    # exits 2 before anything renders: one `plibpd: rows collide:` line per shared name with every path, no report.
    # The fake pdlang writes a marker and fails, and the driver build and the toolchain modules fail too, if reached.
    import contextlib
    import io
    import tempfile
    from pathlib import Path
    check(L.collisions(["a/x/x.pd", "b/y/y.pd"]) == [], "distinct names")
    check(L.collisions(["a/probes/p1.pd", "a/probes/p2.pd", "b/z/z.pd", "c/probes/p3.pd"])
          == ["probes: a/probes/p1.pd, a/probes/p2.pd, c/probes/p3.pd"], f"{L.collisions(['a/probes/p1.pd'] * 2)}")
    check(L.collisions(["a/x/x.pd", "a/x/x.pd"]) == ["x: a/x/x.pd, a/x/x.pd"], "one path twice")
    with tempfile.TemporaryDirectory() as t:
        t = Path(t)
        marker = t / "called"
        fake = t / "pdlang"
        fake.write_text(f"#!/bin/sh\ntouch '{marker}'\nexit 1\n")
        fake.chmod(0o755)
        paths = [t / "a" / "probes" / "p1_a.pd", t / "a" / "probes" / "p1_b.pd", t / "b" / "p1_c" / "p1_c.pd",
                 t / "c" / "p1_c" / "p1_c.pd", t / "d" / "p1_d" / "p1_d.pd"]
        for p in paths:
            p.parent.mkdir(parents=True, exist_ok=True)
            p.write_text("#N canvas 0 0 450 300 12;\n")
        rows = t / "rows.txt"
        rows.write_text("".join(f"{p}\n" for p in paths))

        def boom(*a, **k):
            marker.write_text("reached")
            raise RuntimeError("a render was started")
        old = L._heavy, L.build_driver
        L._heavy, L.build_driver = boom, boom
        out, err = io.StringIO(), io.StringIO()
        try:
            with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
                rc = L.main(["--rows", str(rows), "--bin", str(fake), "--work", str(t / "work")])
        finally:
            L._heavy, L.build_driver = old
        e = err.getvalue().splitlines()
        check(rc == 2, f"rc {rc}: {e}")
        check(e[:2] == [f"plibpd: rows collide: probes: {paths[0]}, {paths[1]}",
                        f"plibpd: rows collide: p1_c: {paths[2]}, {paths[3]}"], f"stderr {e}")
        check(len(e) == 3 and "2 row name(s) shared" in e[2], f"stderr summary {e}")
        check(out.getvalue() == "", f"a report was printed: {out.getvalue()!r}")
        check(not marker.exists() and not (t / "work").exists(), "something rendered or a work dir was made")


def test_long_row_name_whole():
    # A row's name is never cut in the report line; names up to 34 characters keep the columns aligned.
    long = "p305_" + "x" * 35
    check(len(long) == 40, "a 40-character name")
    r = full(long, [0.5, 0.5], [0.5, 0.5], snr=[INF, INF])
    ln = L.line(r)
    check(ln.split()[0] == long and ln.startswith(long + " "), f"the name cut: {ln!r}")
    check(ln.split()[1:3] == ["inf", "audible"], f"columns after a long name: {ln!r}")
    a, b = L.line(full("p1", [0.5, 0.5], [0.5, 0.5], snr=[INF, INF])), L.line(full("q" * 34, [0.5], [0.5], snr=[INF]))
    check(a.index(" inf ") == b.index(" inf ") == 34 + 5, f"aligned dB column: {a!r} {b!r}")


def _timeout_row(t):
    """A row folder with its own events file (no hvcc probe) under t, and a driver script that sleeps 30 s."""
    from pathlib import Path
    row = Path(t) / "p306_hang"
    row.mkdir()
    pd = row / "p306_hang.pd"
    pd.write_text("#N canvas 0 0 450 300 12;\n")
    (row / "p306_hang.events.txt").write_text(FULL)
    drv = Path(t) / "sleepy_driver"
    drv.write_text("#!/bin/sh\nsleep 30\n")
    drv.chmod(0o755)
    return pd, drv


def test_pd_timeout():
    # A Pd driver run that does not return within the timeout is killed; the row is `pd-timeout` (not `error`), its
    # error line names the timeout, and one() returns well before the driver's own 30 s.
    import subprocess
    import tempfile
    import time
    import types
    from pathlib import Path

    def sh(cmd, **kw):
        if Path(cmd[0]).name == "sleepy_driver":
            return subprocess.run(cmd, capture_output=True, text=True, **kw)
        return types.SimpleNamespace(returncode=1, stdout="", stderr="no pdlang here")  # pdlang fails at once
    with tempfile.TemporaryDirectory() as t:
        pd, drv = _timeout_row(t)
        fake_pr = types.SimpleNamespace(probe_ref=None, gen_events=None, HERE=Path(t) / "nowhere")
        fake_pv = types.SimpleNamespace(write_adc_input=lambda d: d / "adc.f32")
        old = L._heavy
        L._heavy = lambda: (None, fake_pv, fake_pr, types.SimpleNamespace(sh=sh))
        try:
            t0 = time.monotonic()
            r = L.one(("bin", str(drv), Path(t) / "out", str(pd), "libpd", [], 1))
            dt = time.monotonic() - t0
        finally:
            L._heavy = old
        check(dt < 10, f"one() waited {dt:.1f} s for a 1 s timeout")
        check(r.get("timeouts") == ["pd"], f"timeouts {r}")
        check(r["errors"][0] == "PD: pd-timeout: the Pd driver did not return within 1 s (killed)", f"{r['errors']}")
        s = L.summarize(r)
        check(s["state"] == "pd-timeout" and s["error"] == r["errors"][0] and s["db"] is None, f"summarize {s}")
        check("PD: pd-timeout" in L.line(r), f"report line {L.line(r)!r}")


def test_pdlang_timeout():
    # A run of pdlang's compiled patch past PDLANG_RUN_TIMEOUT: the row is `pdlang-timeout`, even beside a Pd error.
    import tempfile
    import time
    import types
    from pathlib import Path

    def sh(cmd, **kw):
        if Path(cmd[0]).name == "sleepy_driver":
            return types.SimpleNamespace(returncode=4, stdout="", stderr="pd failed")
        if cmd[0] == "gcc":  # the link: the "compiled patch" is a script that sleeps
            exe = Path(cmd[cmd.index("-o") + 1])
            exe.write_text("#!/bin/sh\nsleep 30\n")
            exe.chmod(0o755)
        return types.SimpleNamespace(returncode=0, stdout="", stderr="")  # render-emit-ctx, nm
    with tempfile.TemporaryDirectory() as t:
        pd, drv = _timeout_row(t)

        def adc(d):
            (d / "adc.f32").write_bytes(b"")
            return d / "adc.f32"
        fake_p = types.SimpleNamespace(_mods=lambda: (types.SimpleNamespace(CC="cc"), None))
        fake_pr = types.SimpleNamespace(probe_ref=None, gen_events=None, HERE=Path(t) / "nowhere")
        fake_pv = types.SimpleNamespace(write_adc_input=adc, add_input=lambda ev, a: b"", resolve_events=lambda p: [])
        old = L._heavy, L.PDLANG_RUN_TIMEOUT
        L._heavy, L.PDLANG_RUN_TIMEOUT = (lambda: (fake_p, fake_pv, fake_pr, types.SimpleNamespace(sh=sh))), 1
        try:
            t0 = time.monotonic()
            r = L.one(("bin", str(drv), Path(t) / "out", str(pd), "pdlang"))
            dt = time.monotonic() - t0
        finally:
            L._heavy, L.PDLANG_RUN_TIMEOUT = old
        check(dt < 10, f"one() waited {dt:.1f} s for a 1 s timeout")
        check(r.get("timeouts") == ["pdlang"] and len(r["errors"]) == 2, f"timeouts {r}")
        check(r["errors"][1] == "PDLANG: pdlang-timeout: `pdlang.ctx audio` did not return within 1 s (killed)",
              f"{r['errors']}")
        s = L.summarize(r)
        check(s["state"] == "pdlang-timeout" and s["error"] == r["errors"][1], f"summarize {s}")


def test_stale_work_dir():
    # A row's work dir holding an earlier run's files: a Pd driver that exits 0 without writing pd.f32 makes the row
    # an error naming pd.f32, never a verdict on the stale render; the stale files are gone after the run.
    import struct
    import tempfile
    import types
    from pathlib import Path

    def sh(cmd, **kw):
        if Path(cmd[0]).name == "sleepy_driver":
            return types.SimpleNamespace(returncode=0, stdout="create_errors=0\n", stderr="")  # writes nothing
        return types.SimpleNamespace(returncode=1, stdout="", stderr="no pdlang here")
    with tempfile.TemporaryDirectory() as t:
        pd, drv = _timeout_row(t)
        d = Path(t) / "out" / "p306_hang"
        d.mkdir(parents=True)
        stale = struct.pack("<128f", *([0.5] * 128))
        for f in ("pd.f32", "libpd.ctx.f32", "pd.trace.txt", "libpd.trace.txt", "libpd.o"):
            (d / f).write_bytes(stale)

        def read_f32(f):
            data = Path(f).read_bytes()
            return list(struct.unpack(f"<{len(data) // 4}f", data))
        fake_h = types.SimpleNamespace(CC="cc", read_f32=read_f32)
        fake_p = types.SimpleNamespace(_mods=lambda: (fake_h, None), channels=lambda v, n, bs, nb: [v[:64], v[64:]],
                                       console_errors=lambda s: [])
        fake_pr = types.SimpleNamespace(probe_ref=None, gen_events=None, HERE=Path(t) / "nowhere")
        fake_pv = types.SimpleNamespace(write_adc_input=lambda d: d / "adc.f32")
        old = L._heavy
        L._heavy = lambda: (fake_p, fake_pv, fake_pr, types.SimpleNamespace(sh=sh))
        try:
            r = L.one(("bin", str(drv), Path(t) / "out", str(pd), "libpd"))
        finally:
            L._heavy = old
        check(r.get("pd") is None, f"a verdict on the stale pd.f32: {r.get('pd')}")
        check(r["errors"][0].startswith("PD: FileNotFoundError") and "pd.f32" in r["errors"][0], f"{r['errors']}")
        left = sorted(f for f in ("pd.f32", "libpd.ctx.f32", "pd.trace.txt", "libpd.trace.txt", "libpd.o")
                      if (d / f).exists())
        check(not left, f"stale files kept: {left}")


def test_timeout_verdicts():
    # A timeout state is a failure of the row everywhere a verdict is made: never passing, a NEWERR against a baseline,
    # an ERROR in the trace list, counted in the tally (and only then named in its text).
    for st in ("pd-timeout", "pdlang-timeout"):
        c = rec("h", st, trace=None, error=f"PD: {st}: x")
        check(not L.passing(c) and L.is_error(c), f"{st}: passing / is_error")
        fails, _, _ = L.compare([rec("h", "audible", INF)], [c])
        check(fails == [f"NEWERR h: was audible, now {st}: PD: {st}: x"], f"{st}: compare {fails}")
        fails, _, _ = L.compare([rec("h", "silent")], [c])
        check([f.split(":")[0] for f in fails] == ["NEWERR h"], f"{st}: silent -> {st} {fails}")
        tf, _ = L.trace_gate({"h": ("exact", "")}, [c])
        check(tf == [f"ERROR h: PD: {st}: x"], f"{st}: trace gate {tf}")
        tf, _ = L.trace_gate({"h": ("refused", "why")}, [c])
        check(tf == [f"ERROR h: PD: {st}: x"], f"{st}: listed refused {tf}")
        n = L.tally([c, rec("a", "audible", INF)])
        check(n[st] == 1 and n["error"] == 0, f"{st}: tally {n}")
        check(f"0 error, 1 {st}; traces" in L.tally_text([c]), f"{st}: tally_text {L.tally_text([c])}")
        check(L.moved([rec("h", "error", trace=None)], [c]) == [f"h: error, trace - -> {st}, trace -"], f"{st}: moved")
    check("0 refused, 0 error; traces" in L.tally_text([rec("a", "audible", INF)]), "no timeout: the text unchanged")


def test_pd_timeout_option():
    # --pd-timeout reaches one() (default PD_TIMEOUT), and a timed-out row's report line and tally name the state.
    import contextlib
    import io
    import tempfile
    from pathlib import Path
    with tempfile.TemporaryDirectory() as t:
        t = Path(t)
        pd = t / "p306_o" / "p306_o.pd"
        pd.parent.mkdir()
        pd.write_text("#N canvas 0 0 450 300 12;\n")
        rows = t / "rows.txt"
        rows.write_text(f"{pd}\n")
        seen = []

        def fake_one(args):
            seen.append(args)
            return {"seo": "p306_o", "errors": ["PD: pd-timeout: the Pd driver did not return within 20 s (killed)"],
                    "timeouts": ["pd"]}
        old = L.one, L.build_driver
        L.one, L.build_driver = fake_one, (lambda out: "drv")
        try:
            for extra, want in [([], L.PD_TIMEOUT), (["--pd-timeout", "20"], 20.0)]:
                out = io.StringIO()
                with contextlib.redirect_stdout(out):
                    rc = L.main(["--rows", str(rows), "--bin", "pdlang", "--work", str(t / "work"), "--deviations",
                                 "none"] + extra)
                check(rc == 0 and seen[-1][6] == want, f"{extra}: rc {rc}, args {seen[-1]}")
            txt = out.getvalue()
            check(any(ln.startswith("p306_o ") and "PD: pd-timeout" in ln for ln in txt.splitlines()), txt)
            check("0 error, 1 pd-timeout; traces" in txt, txt)
        finally:
            L.one, L.build_driver = old


def test_only():
    # `--only ROW` (repeatable) renders only the named rows of the list, in the list's order, and gates them against
    # the baseline's and the trace list's rows of those names only; an unknown name exits 2 before anything renders.
    import contextlib
    import io
    import tempfile
    from pathlib import Path
    with tempfile.TemporaryDirectory() as t:
        t = Path(t)
        names = ["p311_a", "p311_b", "p311_c"]
        rows = t / "rows.txt"
        rows.write_text("".join(f"{t / n / n}.pd\n" for n in names))
        for n in names:
            (t / n).mkdir()
            (t / n / f"{n}.pd").write_text("#N canvas 0 0 450 300 12;\n")
        seen = []

        def fake_one(args):
            seo = L.row_name(args[3])
            seen.append(seo)
            return {"seo": seo, "errors": ["PD: pd-timeout: the Pd driver did not return within 20 s (killed)"],
                    "timeouts": ["pd"]}
        old = L.one, L.build_driver
        L.one, L.build_driver = fake_one, (lambda out: "drv")
        base, tl = t / "base.json", t / "traces.txt"
        args = ["--rows", str(rows), "--bin", "pdlang", "--work", str(t / "work"), "--deviations", "none"]
        try:
            with contextlib.redirect_stdout(io.StringIO()):
                rc = L.main(args + ["--write-baseline", str(base)])
            check(rc == 0 and sorted(seen) == names, f"the whole list: rc {rc}, {seen}")
            seen.clear()
            tl.write_text("".join(f"{n} refused cause\n" for n in names))
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                rc = L.main(args + ["--only", "p311_c", "--only", "p311_a", "--baseline", str(base)])
            txt = out.getvalue()
            # The renders run in parallel: the report lines, not the calls, are in the list's order.
            check(rc == 0 and sorted(seen) == ["p311_a", "p311_c"], f"--only: rc {rc}, rendered {seen}\n{txt}")
            check("MISSING" not in txt and ": 2 rows" in txt.splitlines()[0], txt)
            order = [ln.split()[0] for ln in txt.splitlines() if ln.startswith("p311_")]
            check(order == ["p311_a", "p311_c"], f"report order {order}")
            # The trace list is read for the named rows only (the other listed rows are not missing).
            seen.clear()
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                rc = L.main(args + ["--only", "p311_b", "--trace-list", str(tl)])
            check(seen == ["p311_b"] and "of 1 rows listed" in out.getvalue(), f"{seen}\n{out.getvalue()}")
            # An unknown name: exit 2, one stderr line per unknown name, nothing rendered or reported.
            seen.clear()
            out, err = io.StringIO(), io.StringIO()
            with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
                rc = L.main(args + ["--only", "p311_a", "--only", "nope", "--only", "p311_x"])
            check(rc == 2 and seen == [] and out.getvalue() == "", f"rc {rc}, {seen}, {out.getvalue()!r}")
            check(err.getvalue().splitlines() == [f"plibpd: --only nope: no row of that name in {rows}",
                                                  f"plibpd: --only p311_x: no row of that name in {rows}"],
                  err.getvalue())
        finally:
            L.one, L.build_driver = old


def test_first_diff():
    # Synthetic renders of one signal pair in each file's own layout: pd.f32 per 64-sample tick, <mode>.ctx.f32 per
    # host block (here 512, 256, 512 frames), each channel-major; channel 1 differs first at frame 700.
    import contextlib
    import io
    import struct
    import tempfile
    from pathlib import Path
    blocks = [512, 256, 512]
    n = sum(blocks)
    left = [float(i) for i in range(n)]
    right = [float(-i) for i in range(n)]
    right2 = list(right)
    right2[700] = 0.5
    right2[900] = 0.25
    left2 = list(left)
    left2[1000] += 1 / 1024  # exact in f32; within --first-diff-tol 1e-3, not exact

    def pack(v):
        return struct.pack(f"<{len(v)}f", *v)
    pd = b"".join(pack(left[k:k + 64]) + pack(right[k:k + 64]) for k in range(0, n, 64))
    ctx, s = b"", 0
    for b in blocks:
        ctx += pack(left2[s:s + b]) + pack(right2[s:s + b])
        s += b
    with tempfile.TemporaryDirectory() as t:
        d = Path(t) / "work" / "libpd" / "p310_row"
        d.mkdir(parents=True)
        (d / "pd.f32").write_bytes(pd)
        (d / "libpd.ctx.f32").write_bytes(ctx)
        (d / "libpd.ctx_in.txt").write_text("".join(f"in 0\nprocess {b}\n" for b in blocks))
        check(L.ctx_blocks(d, "libpd") == blocks, L.ctx_blocks(d, "libpd"))
        check(L.read_pd_render(d / "pd.f32") == [left, right], "pd.f32 read back channel by channel")
        check(L.read_ctx_render(d / "libpd.ctx.f32", blocks) == [left2, right2], "ctx.f32 read back")
        # A missing ctx_in.txt: 94 host blocks of HOST frames.
        check(L.ctx_blocks(Path(t), "libpd") == [L.HOST] * 94, "default blocks")
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            rc = L.main(["--first-diff", "p310_row", "--work", str(Path(t) / "work"), "--mode", "libpd"])
        lines = out.getvalue().splitlines()
        check(rc == 0 and len(lines) == 3, out.getvalue())
        check(lines[1].startswith("ch0: first difference at frame 1000 ") and "tick 15 +40, host block 2 +232" in lines[1]
              and "pd.f32 sample 1960, libpd.ctx.f32 sample 1768" in lines[1], lines[1])
        # Frame 700: tick 10 +60 (pd.f32 10*128 + 64 + 60), host block 1 +188 (ctx: 2*512 + 256 + 188).
        want = ("ch1: first difference at frame 700 (0.014583 s; tick 10 +60, host block 1 +188): pd -700.0 pdlang 0.5 "
                "(diff 700); pd.f32 sample 1404, libpd.ctx.f32 sample 1468")
        check(lines[2] == want, f"{lines[2]!r}\n{want!r}")
        # Named by its work dir; a tolerance hides channel 0's 1e-4.
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            rc = L.main(["--first-diff", str(d), "--mode", "libpd", "--first-diff-tol", "1e-3"])
        lines = out.getvalue().splitlines()
        check(rc == 0 and lines[1] == f"ch0: equal within 0.001 over {n} frames", out.getvalue())
        check(L.first_diff([1.0, float("nan")], [1.0, float("nan")]) is None, "NaN equals NaN")
        check(L.first_diff([1.0, float("nan")], [1.0, 2.0]) == 1, "NaN differs from a number")
        # A short pdlang file: its whole blocks are compared and the lengths named.
        (d / "libpd.ctx.f32").write_bytes(ctx[:8 * 512])
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            L.main(["--first-diff", str(d), "--mode", "libpd"])
        check("ch0: equal exactly over 512 frames (lengths differ: pd 1280 frames, pdlang 512; compared 512)"
              in out.getvalue(), out.getvalue())
        # A row with no render: exit 2, one stderr line.
        err = io.StringIO()
        with contextlib.redirect_stderr(err):
            rc = L.main(["--first-diff", "nope", "--work", str(Path(t) / "work")])
        check(rc == 2 and err.getvalue().startswith("plibpd: --first-diff nope: no "), err.getvalue())


def main():
    tests = [test_summarize, test_compare, test_moved, test_tally_and_events, test_deviations, test_trace_list,
             test_c1_nan, test_no_receivers_skips_the_probe, test_value_compare, test_pd_trace_chunks,
             test_empty_symbol_trace, test_events_file, test_one_reads_row_events, test_events_file_before_probe,
             test_events_length_checked_before_render, test_segser, test_pdlang_argv_exposes_every_receive,
             test_pdlang_argv_default_receive_marker, test_rows_collide, test_long_row_name_whole, test_pd_timeout,
             test_pdlang_timeout, test_stale_work_dir, test_timeout_verdicts, test_pd_timeout_option, test_only,
             test_first_diff]
    for t in tests:
        t()
        print(f"ok   {t.__name__}")
    print(f"test_plibpd: {len(tests)}/{len(tests)} passed")


if __name__ == "__main__":
    main()
