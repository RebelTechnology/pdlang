#!/usr/bin/env python3
"""Self-test for tests/tools/pdref_baseline.py (plain python3, no pytest): python3 tests/tools/test_pdref_baseline.py"""
import json
import os
import subprocess
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import pdref_baseline as P  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))


def row(name, *snr, **kw):
    r = {"row": name, "errors": [], "snr": {"pd,pdlang": list(snr)}}
    r.update(kw)
    return r


def doc(*rows):
    return {"rows": list(rows)}


BASE = doc(row("held", "inf", "inf"), row("falls", 120.0), row("falls_listed", 95.0),
           row("missing", "inf"), row("improves", 40.0), row("stays_low", 70.0), row("errs", 100.0),
           row("unstable_base", 100.0, pd_intra=50.0))
CUR = doc(row("held", 91.0, "inf"), row("falls", 89.9), row("falls_listed", 30.0),
          row("improves", "inf"), row("stays_low", 65.0), row("errs", 100.0, errors=["boom"]),
          row("unstable_base", 40.0), row("new_row", 10.0))
DEVS = "# rows allowed to fall\nfalls_listed osc~ 1-word phase accumulator  # trailing comment\n\n"


def names(res, k):
    return [i["row"] for i in res[k]]


def check(cond, msg):
    if not cond:
        raise AssertionError(msg)


def test_compare():
    res = P.compare(BASE, CUR, P.parse_deviations(DEVS))
    check(names(res, "held") == ["held"], res["held"])
    check(names(res, "fell") == ["errs", "falls"], res["fell"])  # sorted by row name
    check(names(res, "listed") == ["falls_listed"], res["listed"])
    check(res["listed"][0]["deviation"] == "osc~", res["listed"])
    check(names(res, "improved") == ["improves"], res["improved"])
    check(names(res, "still_low") == ["stays_low", "unstable_base"], res["still_low"])
    check(names(res, "new") == ["new_row"], res["new"])
    check(names(res, "missing") == ["missing"], res["missing"])  # its own outcome, a failure
    check(res["missing"][0]["current"] == "missing", res["missing"])
    check(P.failed(res), res)


def test_category_is_pdrefs():
    # the comparator bands rows with pdref.py's own category(), not a copy
    import pdref
    check(P.category is pdref.category, "pdref_baseline.category must be pdref.category")


def test_fabricated_fell_and_missing_rows_fail():
    # a row the baseline had >= 90 dB that renders below the bar in the current report, and a baseline row
    # (even a still-low one) absent from the current report, each fail the check and are named
    base = doc(row("ok", "inf"), row("drops", 99.0), row("low_gone", 20.0))
    cur = doc(row("ok", "inf"), row("drops", 89.0))
    res = P.compare(base, cur)
    check(names(res, "fell") == ["drops"] and names(res, "missing") == ["low_gone"] and P.failed(res), res)
    txt = P.report_text(res, "libpd")
    check("FELL   drops: >=90 (99.00 dB) -> 60-90 (89.00 dB)" in txt, txt)
    check("MISSING low_gone:" in txt, txt)
    check("pdref-baseline mode=libpd: held=1 improved=0 fell=1 listed=0 still-low=0 new=0 missing=1" in txt, txt)
    check("RESULT: FAIL (1 row(s) at >= 90 dB in the baseline fell below the bar: drops; "
          "1 baseline row(s) missing from the current report: low_gone)" in txt, txt)
    devs = P.parse_deviations("low_gone osc~ listed rows still fail when missing\n")
    check(names(P.compare(base, doc(row("ok", "inf"), row("drops", 99.0)), devs), "missing") == ["low_gone"], devs)
    rc, out = run_cli(base, cur)
    check(rc == 1 and "MISSING low_gone" in out, (rc, out))
    rc, out = run_cli(base, doc(row("ok", "inf"), row("drops", 99.0), row("low_gone", 20.0)))
    check(rc == 0 and "RESULT: PASS" in out, (rc, out))


def test_falls_unlisted_without_deviations():
    res = P.compare(BASE, CUR)
    check("falls_listed" in names(res, "fell"), res["fell"])
    check(not res["listed"], res["listed"])


def test_category():
    check(P.category(row("a", "inf")) == "inf", "inf")
    check(P.category(row("a", 90.0)) == ">=90", "90 is on the bar")
    check(P.category(row("a", 89.99, "inf")) == "60-90", "worst channel")
    check(P.category(row("a", 10.0)) == "<60", "<60")
    check(P.category(row("a")) == "error", "no snr")
    check(P.category(row("a", "nan")) == "error", "nan")
    check(P.category(row("a", "inf", noise=True)) == "noise~", "noise~")
    check(P.category(row("a", "inf", noise=True, noise_pd=True)) == "inf", "noise~ in pd too")
    check(P.category(row("a", "inf", pd_create_errors=["x"])) == "pd-create-err", "pd-create-err")
    check(P.category(row("a", "inf", pd_intra="inf")) == "inf", "pd stable")


def test_parse_deviations_rejects_short_line():
    try:
        P.parse_deviations("row-only osc~\n")
    except ValueError:
        return
    raise AssertionError("a line without a reason must be rejected")


def test_duplicate_row_rejected():
    try:
        P.compare(doc(row("a", 1.0), row("a", 2.0)), doc())
    except ValueError:
        return
    raise AssertionError("duplicate rows must be rejected")


def run_cli(base, cur, devs=None, extra=()):
    with tempfile.TemporaryDirectory() as d:
        b, c = os.path.join(d, "b.json"), os.path.join(d, "c.json")
        with open(b, "w") as f:
            json.dump(base, f)
        with open(c, "w") as f:
            json.dump(cur, f)
        argv = [sys.executable, os.path.join(HERE, "pdref_baseline.py"), "--baseline", b, "--current", c]
        if devs is not None:
            dv = os.path.join(d, "devs.txt")
            with open(dv, "w") as f:
                f.write(devs)
            argv += ["--deviations", dv]
        argv += list(extra)
        p = subprocess.run(argv, stdout=subprocess.PIPE, stderr=subprocess.PIPE, universal_newlines=True)
        return p.returncode, p.stdout


def test_cli_exit_codes():
    rc, out = run_cli(BASE, CUR, DEVS)
    check(rc == 1 and "FELL   falls:" in out and "LISTED falls_listed:" in out, (rc, out))
    ok_base = doc(row("held", "inf"), row("falls_listed", 95.0), row("stays_low", 70.0), row("improves", 1.0))
    ok_cur = doc(row("held", "inf"), row("falls_listed", 30.0), row("stays_low", 20.0), row("improves", 99.0))
    rc, out = run_cli(ok_base, ok_cur, DEVS)
    check(rc == 0 and "RESULT: PASS" in out
          and "held=1 improved=1 fell=0 listed=1 still-low=1 new=0 missing=0" in out,
          (rc, out))
    rc, _ = run_cli(ok_base, ok_cur)  # the listed row is a failure without the deviations file
    check(rc == 1, rc)


def test_list_still_low():
    # --list-still-low prints every channel of each still-low and listed row after the summary and
    # RESULT lines; without it those lines are not printed, and the exit code never changes
    base = doc(row("held", "inf"), row("low2", 70.0, 50.0), row("listed2", 95.0, 99.0), row("errlow", 10.0))
    cur = doc(row("held", "inf"), row("low2", 65.0, "inf"), row("listed2", "inf", 85.5), row("errlow", "nan"))
    devs = "listed2 osc-1word reason text\n"
    res = P.compare(base, cur, P.parse_deviations(devs))
    txt = P.still_low_text(res)
    check(txt.splitlines() == ["STILL-LOW errlow: error snr(pd,pdlang) ch0=-",
                               "STILL-LOW low2: 60-90 snr(pd,pdlang) ch0=65.00 ch1=inf",
                               "LISTED-CH listed2: 60-90 snr(pd,pdlang) ch0=inf ch1=85.50",
                               "pdref-baseline still-low list: 2 still-low, 1 listed"], txt)
    rc0, out0 = run_cli(base, cur, devs)
    rc1, out1 = run_cli(base, cur, devs, ["--list-still-low"])
    check(rc0 == rc1 == 0, (rc0, rc1))
    check(out1.startswith(out0) and out1[len(out0):] == txt + "\n", (out0, out1))
    check("STILL-LOW" not in out0, out0)
    # a failing run keeps exit 1 with the list
    rc2, out2 = run_cli(base, doc(row("held", 50.0), row("low2", 1.0), row("listed2", 1.0), row("errlow", 1.0)),
                        devs, ["--list-still-low"])
    check(rc2 == 1 and "RESULT: FAIL" in out2 and "STILL-LOW low2: <60 snr(pd,pdlang) ch0=1.00" in out2, (rc2, out2))


def test_hold_inf():
    # --hold-inf holds an inf baseline row at inf; a >= 90 baseline row keeps the 90 dB bar; a listed
    # row is LISTED; without the option an inf row at 95 dB is held
    base = doc(row("exact", "inf", "inf"), row("drifts", "inf"), row("drifts_listed", "inf"), row("near", 95.0),
               row("low", 40.0))
    cur = doc(row("exact", "inf", "inf"), row("drifts", 120.0), row("drifts_listed", 99.0), row("near", 91.0),
              row("low", "inf"))
    devs = P.parse_deviations("drifts_listed osc-1word listed\n")
    res = P.compare(base, cur, devs, hold_inf=True)
    check(names(res, "held") == ["exact", "near"], res["held"])
    check(names(res, "fell") == ["drifts"] and names(res, "listed") == ["drifts_listed"], res)
    check(names(res, "improved") == ["low"] and P.failed(res), res)
    txt = P.report_text(res, "libpd", hold_inf=True)
    check("FELL   drifts: inf (inf dB) -> >=90 (120.00 dB)" in txt, txt)
    check("fell below the bar (inf rows held at inf): drifts" in txt, txt)
    plain = P.compare(base, cur, devs)
    check(names(plain, "held") == ["drifts", "drifts_listed", "exact", "near"] and not P.failed(plain), plain)
    rc, out = run_cli(base, cur, "drifts_listed osc-1word listed\n", ["--hold-inf"])
    check(rc == 1 and "FELL   drifts:" in out and "LISTED drifts_listed:" in out, (rc, out))
    rc, out = run_cli(base, cur, "drifts_listed osc-1word listed\n")
    check(rc == 0 and "RESULT: PASS" in out, (rc, out))


def test_summary_names_baseline():
    # the summary line ends with ` baseline=<basename of --baseline>`, so the gate's two lines per
    # mode (pdref-pd.json, pdref-held-<mode>.json) say which baseline they count against; prefix and fields unchanged
    base = doc(row("ok", "inf"), row("low", 20.0))
    with tempfile.TemporaryDirectory() as d:
        sub = os.path.join(d, "baselines")
        os.mkdir(sub)
        lines = {}
        for fname in ("pdref-pd.json", "pdref-held-libpd.json"):
            b, c = os.path.join(sub, fname), os.path.join(d, "cur.json")
            for path, data in ((b, base), (c, base)):
                with open(path, "w") as f:
                    json.dump(data, f)
            argv = [sys.executable, os.path.join(HERE, "pdref_baseline.py"), "--baseline", b, "--current", c,
                    "--mode", "libpd"]
            p = subprocess.run(argv, stdout=subprocess.PIPE, stderr=subprocess.PIPE, universal_newlines=True)
            summ = [ln for ln in p.stdout.splitlines() if ln.startswith("pdref-baseline mode=")]
            check(p.returncode == 0 and len(summ) == 1, (p.returncode, p.stdout))
            lines[fname] = summ[0]
    for fname, ln in lines.items():
        check(ln == "pdref-baseline mode=libpd: held=1 improved=0 fell=0 listed=0 still-low=1 new=0 missing=0 "
              f"baseline={fname}", ln)
    res = P.compare(base, base)
    check(" baseline=" not in P.report_text(res, "libpd"), "no baseline given: no baseline field")


def main():
    tests = [v for k, v in sorted(globals().items()) if k.startswith("test_") and callable(v)]
    for t in tests:
        t()
        print(f"ok {t.__name__}")
    print(f"test_pdref_baseline: {len(tests)} tests passed")


if __name__ == "__main__":
    main()
