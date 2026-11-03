#!/usr/bin/env python3
"""Compare two DevX suite reports (devx/reports/DEVX-*.json): the parity-floor view of PLAN D108.

    python3 devx/compare_reports.py devx/reports/DEVX-baseline.json <run-dir>/report.json devx/reports/DEVX-c97 \
        [--reasons devx/reports/c97-reasons.json]

Reads the baseline report and a later one; writes `<out>.json` (the later report plus a `comparison` object)
and `<out>.md` (the later run's markdown report, taken from `report.md` beside the later report.json, plus a
"Parity floor against the baseline" section). Nothing here judges: every number is a count of deterministic
check results that the two reports hold.

The section lists

1. D108 (1), the parity floor: the checks hvcc passed and pdlang failed in the BASELINE (17 in cycle 96),
   one by one with their result now, and the checks hvcc passes and pdlang fails in the later run;
2. the pass / fail / n/a totals per scenario group (A, C, D), both runs, pdlang and hvcc;
3. every check that is WORSE for pdlang than in the baseline (pass -> fail), each with the reason from the
   `--reasons` file ({"<scenario>/<check>": "<why>"}); a check without a reason is printed as `NO REASON GIVEN`;
4. D108 (2), the fundamentals, as the checks they are made of.
"""
import argparse
import json
import sys
from pathlib import Path

# D108 (2): fundamental -> the (scenario, check) results that must all pass for pdlang.
FUNDAMENTALS = [
    ("`--help` exits 0 and prints on stdout",
     [("A01-first-contact", "help_exits_zero"), ("A01-first-contact", "help_on_stdout")]),
    ("every refusal in C01-C06 names the input file (`names_the_file`)",
     [(s, "names_the_file") for s in ("C01-truncated-record", "C02-unknown-object", "C03-unsupported-object",
                                      "C04-bad-argument", "C05-bad-connection", "C06-signal-control-mismatch")]),
    ("every refusal in C01-C06 gives a line (`gives_file_line_location`)",
     [(s, "gives_file_line_location") for s in ("C01-truncated-record", "C02-unknown-object",
                                                "C03-unsupported-object", "C04-bad-argument",
                                                "C05-bad-connection", "C06-signal-control-mismatch")]),
    ("no file the user did not name (A07, A08)",
     [("A07-options", "no_file_named_after_a_flag"), ("A08-makefile", "no_unexpected_files")]),
    ("a truncated file (C01) is refused, not accepted with exit 0",
     [("C01-truncated-record", "rejects_the_damaged_file")]),
    ("a signal outlet into `[print]` (C06) is refused, not accepted with exit 0",
     [("C06-signal-control-mismatch", "rejects_the_invalid_patch")]),
]


def results(report):
    """{(scenario, tool): {check id: (result, detail)}}"""
    out = {}
    for row in report["rows"]:
        out[(row["scenario"], row["tool"])] = {c["id"]: (c["result"], c.get("detail", "")) for c in row["checks"]}
    return out


def group(scenario):
    return scenario[0]


def totals(res, tool):
    t = {}
    for (scn, tl), checks in res.items():
        if tl != tool:
            continue
        g = t.setdefault(group(scn), {"pass": 0, "fail": 0, "n/a": 0})
        for r, _ in checks.values():
            if r in g:
                g[r] += 1
    return t


def parity_floor(res):
    """[(scenario, check)] where hvcc passes and pdlang fails."""
    out = []
    for (scn, tool), checks in sorted(res.items()):
        if tool != "pdlang":
            continue
        h = res.get((scn, "hvcc"), {})
        for cid, (r, _) in checks.items():
            if r == "fail" and h.get(cid, ("", ""))[0] == "pass":
                out.append((scn, cid))
    return out


def compare(base, new, reasons=None):
    reasons = reasons or {}
    rb, rn = results(base), results(new)
    floor_base = parity_floor(rb)
    floor_new = parity_floor(rn)

    def now(scn, cid, tool="pdlang"):
        return rn.get((scn, tool), {}).get(cid, ("-", ""))

    one_by_one = []
    for scn, cid in floor_base:
        r, d = now(scn, cid)
        one_by_one.append({"scenario": scn, "check": cid, "baseline_pdlang": rb[(scn, "pdlang")][cid][0],
                           "baseline_hvcc": rb[(scn, "hvcc")][cid][0], "now_pdlang": r, "now_hvcc": now(scn, cid, "hvcc")[0],
                           "detail": d})
    worse = []
    for (scn, tool), checks in sorted(rn.items()):
        if tool != "pdlang":
            continue
        for cid, (r, d) in checks.items():
            b = rb.get((scn, "pdlang"), {}).get(cid, ("-", ""))[0]
            if b == "pass" and r != "pass":
                worse.append({"scenario": scn, "check": cid, "baseline": b, "now": r, "detail": d,
                              "hvcc_now": now(scn, cid, "hvcc")[0],
                              "reason": reasons.get(f"{scn}/{cid}", "NO REASON GIVEN")})
    better = sum(1 for (scn, tool), checks in rn.items() if tool == "pdlang" for cid, (r, _) in checks.items()
                 if r == "pass" and rb.get((scn, "pdlang"), {}).get(cid, ("-", ""))[0] == "fail")
    fund = []
    for text, cks in FUNDAMENTALS:
        parts = [(s, c, now(s, c)[0]) for s, c in cks]
        fund.append({"fundamental": text, "pass": all(r == "pass" for _, _, r in parts),
                     "checks": [{"scenario": s, "check": c, "result": r} for s, c, r in parts]})
    return {
        "parity_floor_baseline": one_by_one,
        "parity_floor_now": [{"scenario": s, "check": c, "detail": now(s, c)[1]} for s, c in floor_new],
        "totals": {"baseline": {t: totals(rb, t) for t in ("pdlang", "hvcc")},
                   "now": {t: totals(rn, t) for t in ("pdlang", "hvcc")}},
        "worse_than_baseline": worse,
        "better_than_baseline": better,
        "fundamentals": fund,
    }


def _fmt_totals(t):
    return " / ".join(f"{t.get(k, 0)}" for k in ("pass", "fail", "n/a"))


def render(cmp, base_id, new_id):
    L = ["", "## Parity floor against the baseline (PLAN D108)", "",
         f"Baseline run `{base_id}`, this run `{new_id}`. Results are the deterministic checks only; the judged half is pending (E1).", "",
         "### D108 (1): the checks hvcc passed and pdlang failed in the baseline", "",
         "| # | Scenario | Check | Baseline pdlang | hvcc (baseline) | pdlang now | hvcc now |", "|---|---|---|---|---|---|---|"]
    for i, r in enumerate(cmp["parity_floor_baseline"], 1):
        L.append(f"| {i} | {r['scenario']} | {r['check']} | {r['baseline_pdlang']} | {r['baseline_hvcc']} | {r['now_pdlang']} | {r['now_hvcc']} |")
    still = [r for r in cmp["parity_floor_baseline"] if r["now_pdlang"] != "pass"]
    L += ["", f"{len(cmp['parity_floor_baseline']) - len(still)} of {len(cmp['parity_floor_baseline'])} now pass; "
          f"{len(still)} still fail." + ("" if not still else " Each one left failing:")]
    for r in still:
        L.append(f"- {r['scenario']} / {r['check']}: {r['now_pdlang']}: {r['detail']}")
    L += ["", f"In this run pdlang fails {len(cmp['parity_floor_now'])} check(s) that hvcc passes in the same run"
          + ("." if not cmp["parity_floor_now"] else ":")]
    for r in cmp["parity_floor_now"]:
        L.append(f"- {r['scenario']} / {r['check']}: {r['detail']}")
    L += ["", "### Totals per group (pass / fail / n/a)", "",
          "| Group | pdlang baseline | pdlang now | hvcc baseline | hvcc now |", "|---|---|---|---|---|"]
    names = {"A": "A build", "C": "C diagnostics", "D": "D runtime"}
    tb, tn = cmp["totals"]["baseline"], cmp["totals"]["now"]
    for g in sorted(set(tb["pdlang"]) | set(tn["pdlang"])):
        L.append(f"| {names.get(g, g)} | {_fmt_totals(tb['pdlang'].get(g, {}))} | {_fmt_totals(tn['pdlang'].get(g, {}))} | "
                 f"{_fmt_totals(tb['hvcc'].get(g, {}))} | {_fmt_totals(tn['hvcc'].get(g, {}))} |")
    sums = {k: {t: {s: sum(v.get(s, 0) for v in tot[t].values()) for s in ("pass", "fail", "n/a")}
                for t in ("pdlang", "hvcc")} for k, tot in (("b", tb), ("n", tn))}
    L.append(f"| all | {_fmt_totals(sums['b']['pdlang'])} | {_fmt_totals(sums['n']['pdlang'])} | "
             f"{_fmt_totals(sums['b']['hvcc'])} | {_fmt_totals(sums['n']['hvcc'])} |")
    L += ["", f"### Checks that are worse for pdlang than in the baseline ({len(cmp['worse_than_baseline'])}); "
          f"better: {cmp['better_than_baseline']}", ""]
    if cmp["worse_than_baseline"]:
        L += ["| Scenario | Check | Baseline | Now | hvcc now | Reason |", "|---|---|---|---|---|---|"]
        for r in cmp["worse_than_baseline"]:
            L.append(f"| {r['scenario']} | {r['check']} | {r['baseline']} | {r['now']} | {r['hvcc_now']} | {r['reason']} |")
    else:
        L.append("None.")
    L += ["", "### D108 (2): the fundamentals", "", "| Fundamental | Result | Checks |", "|---|---|---|"]
    for f in cmp["fundamentals"]:
        bad = [f"{c['scenario']}/{c['check']}={c['result']}" for c in f["checks"] if c["result"] != "pass"]
        L.append(f"| {f['fundamental']} | {'pass' if f['pass'] else 'FAIL'} | "
                 f"{'all ' + str(len(f['checks'])) + ' pass' if not bad else '; '.join(bad)} |")
    return "\n".join(L) + "\n"


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("baseline")
    ap.add_argument("new")
    ap.add_argument("out", help="output stem, e.g. devx/reports/DEVX-c97")
    ap.add_argument("--reasons", help="JSON {\"<scenario>/<check>\": \"<why>\"} for the checks that got worse")
    a = ap.parse_args(argv)
    base = json.loads(Path(a.baseline).read_text())
    newp = Path(a.new)
    new = json.loads(newp.read_text())
    reasons = json.loads(Path(a.reasons).read_text()) if a.reasons else {}
    cmp = compare(base, new, reasons)
    new["comparison"] = cmp
    Path(f"{a.out}.json").write_text(json.dumps(new, indent=1) + "\n")
    md_src = newp.with_suffix(".md")
    md = md_src.read_text().rstrip("\n") if md_src.is_file() else f"# DevX suite v0: run {new['meta']['run_id']}"
    section = render(cmp, base["meta"]["run_id"], new["meta"]["run_id"])
    Path(f"{a.out}.md").write_text(md + "\n" + section)
    print(f"wrote {a.out}.json and {a.out}.md")
    missing = [w for w in cmp["worse_than_baseline"] if w["reason"] == "NO REASON GIVEN"]
    if missing:
        print(f"{len(missing)} check(s) are worse than the baseline and have no reason: "
              + ", ".join(f"{w['scenario']}/{w['check']}" for w in missing), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
