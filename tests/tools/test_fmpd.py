#!/usr/bin/env python3
"""Self-test for tests/tools/fmpd.py's pure functions and its gate comparator (plain python3, no
pytest): python3 tests/tools/test_fmpd.py. The comparator must fail on an unlisted row below its baseline (unless both are
>= 90 dB: held as MOVED) or below 90 dB, a listed row below 80 dB, an error, a missing row and a row not in
the baseline, and report a listed fall and an improvement; both sides' print stamps follow one rule;
summarize() must class rows as audible / silent / error; the shipped deviations file must parse and name gate rows."""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fmpd as F  # noqa: E402
import plibpd as L  # noqa: E402

INF = float("inf")
NAN = float("nan")


def check(cond, msg):
    if not cond:
        raise AssertionError(msg)


def rec(row, state="audible", db=None, error=None):
    return {"row": row, "state": state, "db": db, "error": error}


def full(row, pd_rms, l_rms, snr=None, errors=(), pd=True):
    r = {"row": row, "errors": list(errors)}
    if pd:
        r["pd"] = {"rms": pd_rms}
    if l_rms is not None:
        r["pdlang"] = {"rms": l_rms}
        if snr is not None:
            r["pdlang"]["snr"] = snr
    return r


def kinds(texts):
    return sorted(t.split()[0] + " " + t.split()[1].rstrip(":") for t in texts)


def test_summarize():
    s = F.summarize(full("a", [0.1, 0.2], [0.1, 0.2], [INF, 98.22]))
    check(s["state"] == "audible" and s["db"] == 98.22, f"audible: {s}")
    s = F.summarize(full("s", [0.0, 0.0], [0.0, 0.0], [0.0, 0.0]))
    check(s["state"] == "silent" and s["db"] is None, f"silent: {s}")
    s = F.summarize(full("h", [0.0, 0.0], [0.1, 0.0], [-INF, INF]))
    check(s["state"] == "audible" and s["db"] == -INF, f"pd silent, pdlang not: audible: {s}")
    s = F.summarize(full("e", [0.1, 0.1], None, errors=["PDLANG: RuntimeError: rc=15\nGRAPH"]))
    check(s["state"] == "error" and s["error"] == "PDLANG: RuntimeError: rc=15", f"pdlang error: {s}")
    s = F.summarize(full("p", None, [0.1, 0.1], [1.0, 1.0], errors=["PD: rc=4"], pd=False))
    check(s["state"] == "error", f"pd error: {s}")
    s = F.summarize(full("n", [0.1, 0.1], [0.1, 0.1], [NAN, 100.0]))
    check(s["state"] == "error" and s["error"] == "snr is nan", f"nan snr: {s}")


def test_compare():
    devs = {"listed_ok": ("osc-1word", "r"), "listed_low": ("osc-1word", "r"), "listed_fine": ("osc-1word", "r"),
            "listed_fell": ("osc-1word", "r"), "ghost": ("osc-1word", "r")}
    base = [rec("inf_held", db=INF), rec("inf_lost", db=INF), rec("held", db=98.22), rec("noise", db=98.22),
            rec("fell", db=98.22), rec("low_unlisted", db=89.10), rec("listed_ok", db=89.10),
            rec("listed_low", db=89.10), rec("listed_fine", db=95.0), rec("listed_fell", db=95.0),
            rec("improved", db=92.78), rec("err", db=INF), rec("missing", db=INF), rec("silent", "silent"),
            rec("silent_lost", "silent")]
    cur = [rec("inf_held", db=INF), rec("inf_lost", db=146.53), rec("held", db=98.22), rec("noise", db=98.15),
           rec("fell", db=97.0), rec("low_unlisted", db=89.10), rec("listed_ok", db=89.10),
           rec("listed_low", db=79.99), rec("listed_fine", db=95.0), rec("listed_fell", db=85.0),
           rec("improved", db=INF), rec("err", "error", error="PDLANG: boom"), rec("silent", "silent"),
           rec("silent_lost", db=40.0), rec("extra", db=INF)]
    fails, better, other = F.compare(base, cur, devs)
    check(kinds(fails) == sorted(["BELOW90 low_unlisted", "BELOW80 listed_low",
                                  "ERROR err", "MISSING missing", "FELL silent_lost", "NEW extra"]),
          f"failures: {kinds(fails)}")
    check(kinds(other) == sorted(["LISTED listed_ok", "LISTED listed_fell", "STALE ghost", "MOVED inf_lost",
                                  "MOVED fell"]), f"other: {kinds(other)}")
    check(kinds(better) == sorted(["UNNEEDED listed_fine", "IMPROVED improved"]), f"better: {kinds(better)}")
    f2, _, o2 = F.compare(base[:3], cur[:3])
    check(f2 == [] and kinds(o2) == ["MOVED inf_lost"], f"inf -> 146.53 is held (band rule), inf -> inf is not moved: "
          f"{f2} {o2}")


def test_band():
    """The band rule: an unlisted row >= 90 dB that stays >= 90 dB is held as MOVED (both values shown); an
    unlisted row that ends below 90 dB fails; a listed row keeps the LISTED / 80 dB rules."""
    base = [rec("FascinationMachineII@4s", db=INF), rec("a120", db=120.0), rec("a95", db=95.0),
            rec("l85", db=85.0), rec("b89", db=89.5)]
    cur = [rec("FascinationMachineII@4s", db=194.22), rec("a120", db=95.0), rec("a95", db=89.0),
           rec("l85", db=84.0), rec("b89", db=89.0)]
    devs = {"l85": ("osc-1word", "r")}
    fails, better, other = F.compare(base, cur, devs)
    check(kinds(fails) == sorted(["FELL a95", "BELOW90 a95", "FELL b89", "BELOW90 b89"]), f"band failures: {fails}")
    check(kinds(other) == sorted(["MOVED FascinationMachineII@4s", "MOVED a120", "LISTED l85"]), f"band other: {other}")
    check(better == [], f"band better: {better}")
    mv = {t.split()[1].rstrip(":"): t for t in other}
    check(mv["FascinationMachineII@4s"].startswith("MOVED FascinationMachineII@4s: inf dB -> 194.22 dB"),
          f"MOVED shows both values: {mv['FascinationMachineII@4s']}")
    check(mv["a120"].startswith("MOVED a120: 120.00 dB -> 95.00 dB"), f"MOVED a120: {mv['a120']}")
    f1, _, _ = F.compare([rec("l85", db=85.0)], [rec("l85", db=79.0)], devs)
    check(kinds(f1) == ["BELOW80 l85"], f"listed row below 80 dB still fails: {f1}")
    f3, _, _ = F.compare([rec("s", "silent")], [rec("s", db=120.0)])
    check(kinds(f3) == ["FELL s"], f"silent -> audible still fails: {f3}")


def test_planted():
    """The DoD-3 shape: one row raised, one listed row removed from the list, one row deleted from the baseline."""
    base = [rec("FascinationMachineI@1s", db=98.22), rec("FascinationMachineII@1s", db=95.12),
            rec("FascinationMachineIII@1s", db=89.10), rec("FascinationMachineII@4s", db=82.58)]
    devs = {"FascinationMachineIII@1s": ("osc-1word", "r"), "FascinationMachineII@4s": ("osc-1word", "r")}
    cur = [dict(r) for r in base]
    f0, _, _ = F.compare(base, cur, devs)
    check(f0 == [], f"the true baseline passes: {f0}")
    raised = [dict(r) for r in base]
    raised[0]["db"] = 108.22
    f1, _, o1 = F.compare(raised, cur, devs)
    check(f1 == [] and [t for t in o1 if t.startswith("MOVED")] ==
          ["MOVED FascinationMachineI@1s: 108.22 dB -> 98.22 dB (unlisted; held: both >= 90 dB)"],
          f"raised row, both >= 90 dB, held: {f1} {o1}")
    lowered = [dict(r) for r in cur]
    lowered[0]["db"] = 89.0
    f1b, _, _ = F.compare(base, lowered, devs)
    check(kinds(f1b) == ["BELOW90 FascinationMachineI@1s", "FELL FascinationMachineI@1s"], f"lowered row: {f1b}")
    f2, _, _ = F.compare(base, cur, {"FascinationMachineII@4s": devs["FascinationMachineII@4s"]})
    check(kinds(f2) == ["BELOW90 FascinationMachineIII@1s"], f"unlisted row: {f2}")
    f3, _, _ = F.compare(base[:-1], cur, devs)
    check(kinds(f3) == ["NEW FascinationMachineII@4s"], f"deleted baseline row: {f3}")


def test_moved():
    base = [rec("a", db=INF), rec("b", db=95.0), rec("c", db=90.0), rec("d", "silent")]
    cur = [rec("a", db=INF), rec("b", db=95.05), rec("c", db=91.0), rec("e", db=1.0)]
    mv = F.moved(base, cur)
    check(mv == ["c: 90.00 dB -> 91.00 dB", "d: silent -> absent", "e: absent -> 1.00 dB"], f"moved: {mv}")


def test_rows_and_prints():
    rows = F.rows_of([], 750)
    check([r for r, _, _ in rows] == [r for r, _, _ in F.GATE_ROWS] and len(rows) == 7, f"gate rows: {rows}")
    check(dict((r, n) for r, _, n in rows)["FascinationMachineII@4s"] == 3000, "FM II 4 s is 3000 ticks")
    check(dict((r, n) for r, _, n in rows)["FascinationMachineIII@3s"] == 2250, "FM III 3 s is 2250 ticks")
    rows = F.rows_of(["/x/A.pd"], 100)
    check(rows == [("A@100t", "/x/A.pd", 100)], f"positional rows: {rows}")
    err = "pd_time: ms=0\npd_print: pd 0.56.5\npd_time: ms=1.3333333\npd_print: x: 1\npd_print: stray\n"
    check(F.pd_prints(err) == ["@64 x: 1"], f"pd prints: {F.pd_prints(err)}")
    check(F.first_print_diff(["a", "b"], ["a", "b"]) is None, "same prints")
    check(F.first_print_diff(["a"], ["a", "b"]) == {"line": 1, "pd": None, "pdlang": "b"}, "longer pdlang")


def test_stamps():
    """One stamp rule on both sides, the whole sample at or before the print's time. The values are raw
    recorded ones (delays 0.7, 1.3, 20.99 ms at 48 kHz)."""
    err = ("pd_time: ms=0.699999988\npd_print: st: a\npd_time: ms=1.299999952\npd_print: st: b\n"
           "pd_time: ms=20.989999771\npd_print: st: c\npd_time: ms=1.3333333\npd_print: st: e\n")
    pp = F.pd_prints(err)
    check(pp == ["@33 st: a", "@62 st: b", "@1007 st: c", "@64 st: e"], f"pd stamps: {pp}")
    ctx = "[@ 0.688] st: a\n[@ 1.292] st: b\n[@ 20.979] st: c\n[@ 1.333] st: e\n[@ 3999.979] st: f\n"
    lp = F.pdlang_prints([{"samples": round(float(ms) * 48000 / 1000, 4), "text": t}
                          for ms, t in (ln[3:].split("] ", 1) for ln in ctx.splitlines())])
    check(lp == ["@33 st: a", "@62 st: b", "@1007 st: c", "@64 st: e", "@191999 st: f"], f"pdlang stamps: {lp}")
    check(F.first_print_diff(pp, lp[:4]) is None, "identical prints at mid-sample times compare equal")
    check(F.stamp(191998.98) == "@191999" and F.stamp(33.6) == "@33", "stamp: binary32 ms slack, floor")


def test_shipped_files():
    names = {r for r, _, _ in F.GATE_ROWS}
    for mode in ("libpd", "pdlang"):
        p = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "baselines", f"fmpd-{mode}.json")
        if os.path.isfile(p):
            import json
            b = json.load(open(p))
            check(b["mode"] == mode and {r["row"] for r in b["rows"]} == names, f"{p}: mode / rows")
    d = F.deviations_path("pdlang")
    if d.is_file():
        devs = L.parse_deviations(d.read_text())
        check(set(devs) <= names, f"{d}: rows {sorted(set(devs) - names)} are not gate rows")


def main():
    for t in (test_summarize, test_compare, test_band, test_planted, test_moved, test_rows_and_prints, test_stamps,
              test_shipped_files):
        t()
        print(f"ok {t.__name__}")
    print("test_fmpd: PASS")


if __name__ == "__main__":
    main()
