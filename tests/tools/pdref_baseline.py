#!/usr/bin/env python3
"""pdref_baseline.py -- compare a pdref.py --json report against a committed baseline (the pd modes' regression check).

    python3 tests/tools/pdref_baseline.py --baseline B.json --current C.json [--deviations FILE] [--mode M]

Rows are keyed by ROW NAME (pdref.py's "row", which includes the geometry suffix), never by a mode string:
the compat mode is renamed between baseline and current (pd -> libpd).

A row PASSES the bar when pdref.py's category() (imported, so the report and this check band a row by one
rule) is "inf" or ">=90": no errors, a pd,pdlang SNR on every channel with the worst channel >= 90 dB, no pd
create errors, not a noise~ row, and pd stable against itself.

A row FELL when it passed in the baseline and in the current report it is below 90 dB or in any other
category (error, ...). A fallen row listed in the deviations file is reported as LISTED, not as a failure.
With --hold-inf a row that is inf in the baseline falls as soon as it is not inf (bit-exact held).
A baseline row MISSING from the current report fails whatever its category and whether or not it is listed
(the corpus or the runner changed). Deviations file: one `<row> <deviation-name> <reason...>` per line; '#'
starts a comment.

Exit 0 when no row fell unlisted and none is missing, 1 otherwise, 2 on a usage or input error. The summary
line (`pdref-baseline mode=M: ...`, M from --mode, default '-') counts: held (passed in both), improved
(failed in the baseline, passes now), fell, listed, missing, still-low (failed in both; not a failure), new
(only in current), then ends with `baseline=<file>`, the basename of --baseline, so the gate's two
lines per mode (against pdref-pd.json and pdref-held-<mode>.json) say which baseline each counts against.
"""
import argparse
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from pdref import BAR_DB, category, snr_num  # noqa: E402,F401  (one category rule for the report and the gate)

PASS = ("inf", ">=90")


def worst(r):
    """Worst pd,pdlang channel SNR as text, for the listing."""
    chans = (r.get("snr") or {}).get("pd,pdlang") or []
    vals = [snr_num(v) for v in chans]
    vals = [v for v in vals if v is not None and v == v]
    if not vals:
        return "-"
    w = min(vals)
    return "inf" if w == float("inf") else f"{w:.2f}"


def chans(r):
    """Every pd,pdlang channel SNR as text ('inf', '97.12', or '-' when absent / nan), for --list-still-low."""
    out = []
    for v in (r.get("snr") or {}).get("pd,pdlang") or []:
        x = snr_num(v)
        out.append("-" if x is None or x != x else "inf" if x == float("inf") else f"{x:.2f}")
    return out


def rows_by_name(doc, what):
    out = {}
    for r in doc.get("rows", []):
        name = r.get("row")
        if name is None:
            raise ValueError(f"{what}: a row has no 'row' key")
        if name in out:
            raise ValueError(f"{what}: duplicate row {name!r}")
        out[name] = r
    return out


def parse_deviations(text):
    """{row: (deviation-name, reason)} from the deviations file's text."""
    out = {}
    for n, line in enumerate(text.splitlines(), 1):
        line = line.split("#", 1)[0].strip()
        if not line:
            continue
        parts = line.split(None, 2)
        if len(parts) < 3:
            raise ValueError(f"deviations line {n}: want '<row> <deviation-name> <reason>', got {line!r}")
        out[parts[0]] = (parts[1], parts[2])
    return out


def compare(base, cur, deviations=None, hold_inf=False):
    """Pure comparison of two decoded pdref --json documents. Returns a dict of row lists per outcome.
    hold_inf (--hold-inf): a row that is inf in the baseline must stay inf (bit-exact against libpd);
    an inf row that is >= 90 dB but finite in the current report is FELL (or LISTED) like a row below the bar."""
    deviations = deviations or {}
    b, c = rows_by_name(base, "baseline"), rows_by_name(cur, "current")
    res = {k: [] for k in ("held", "improved", "fell", "listed", "still_low", "new", "missing")}
    for name in sorted(b):
        bc = category(b[name])
        if name in c:
            cc, cw = category(c[name]), worst(c[name])
        else:
            cc, cw = "missing", "-"
        item = {"row": name, "baseline": bc, "baseline_snr": worst(b[name]), "current": cc, "current_snr": cw,
                "current_chans": chans(c[name]) if name in c else []}
        bar = ("inf",) if hold_inf and bc == "inf" else PASS
        if cc == "missing":
            res["missing"].append(item)
        elif bc in PASS:
            if cc in bar:
                res["held"].append(item)
            elif name in deviations:
                item["deviation"], item["reason"] = deviations[name]
                res["listed"].append(item)
            else:
                res["fell"].append(item)
        else:
            res["improved" if cc in PASS else "still_low"].append(item)
    for name in sorted(set(c) - set(b)):
        res["new"].append({"row": name, "current": category(c[name]), "current_snr": worst(c[name])})
    return res


def failed(res):
    """True when the check fails: a row fell unlisted, or a baseline row is missing from the current report."""
    return bool(res["fell"] or res["missing"])


def report_text(res, mode="-", hold_inf=False, baseline=None):
    """The listing, the summary line and the RESULT line. baseline: the --baseline path; the summary
    line ends with ` baseline=<its basename>` when it is given."""
    out = []
    for item in res["missing"]:
        out.append(f"MISSING {item['row']}: {item['baseline']} ({item['baseline_snr']} dB) in the baseline, "
                   "no row in the current report")
    for item in res["fell"]:
        out.append(f"FELL   {item['row']}: {item['baseline']} ({item['baseline_snr']} dB) -> "
                   f"{item['current']} ({item['current_snr']} dB)")
    for item in res["listed"]:
        out.append(f"LISTED {item['row']}: {item['baseline']} ({item['baseline_snr']} dB) -> "
                   f"{item['current']} ({item['current_snr']} dB) [{item['deviation']}: {item['reason']}]")
    for item in res["improved"]:
        out.append(f"IMPROVED {item['row']}: {item['baseline']} ({item['baseline_snr']} dB) -> "
                   f"{item['current']} ({item['current_snr']} dB)")
    for item in res["new"]:
        out.append(f"NEW    {item['row']}: {item['current']} ({item['current_snr']} dB)")
    out.append(f"pdref-baseline mode={mode}: "
               + " ".join(f"{k.replace('_', '-')}={len(v)}" for k, v in res.items())
               + (f" baseline={os.path.basename(baseline)}" if baseline else ""))
    why = []
    if res["fell"]:
        bar = "the bar (inf rows held at inf)" if hold_inf else "the bar"
        why.append(f"{len(res['fell'])} row(s) at >= 90 dB in the baseline fell below {bar}: "
                   + " ".join(i["row"] for i in res["fell"]))
    if res["missing"]:
        why.append(f"{len(res['missing'])} baseline row(s) missing from the current report: "
                   + " ".join(i["row"] for i in res["missing"]))
    out.append("RESULT: " + (f"FAIL ({'; '.join(why)})" if why else "PASS"))
    return "\n".join(out)


def still_low_text(res):
    """--list-still-low: one line per still-low and listed row, every channel's current
    snr(pd,pdlang), so a row whose worst channel is low can be told from one that is low on every channel."""
    out = []
    for kind, label in (("still_low", "STILL-LOW"), ("listed", "LISTED-CH")):
        for item in res[kind]:
            ch = " ".join(f"ch{k}={v}" for k, v in enumerate(item.get("current_chans") or [])) or "no channels"
            out.append(f"{label} {item['row']}: {item['current']} snr(pd,pdlang) {ch}")
    out.append(f"pdref-baseline still-low list: {len(res['still_low'])} still-low, {len(res['listed'])} listed")
    return "\n".join(out)


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--baseline", required=True, help="the baseline pdref.py --json file")
    ap.add_argument("--current", required=True, help="the current pdref.py --json file")
    ap.add_argument("--deviations", default=None, help="rows allowed to fall: '<row> <deviation-name> <reason>'")
    ap.add_argument("--mode", default="-", help="the compat mode of the current report, for the summary line")
    ap.add_argument("--list-still-low", action="store_true",
                    help="after the summary and RESULT lines, list every still-low and listed row with each "
                         "channel's current snr(pd,pdlang); the exit code is unchanged")
    ap.add_argument("--hold-inf", action="store_true",
                    help="a row inf in the baseline must stay inf: a finite current SNR is FELL (the gate "
                         "passes it in libpd mode against the held baseline, tests/baselines/README.md)")
    a = ap.parse_args(argv)
    try:
        with open(a.baseline) as f:
            base = json.load(f)
        with open(a.current) as f:
            cur = json.load(f)
        devs = {}
        if a.deviations:
            with open(a.deviations) as f:
                devs = parse_deviations(f.read())
        res = compare(base, cur, devs, a.hold_inf)
    except (OSError, ValueError) as e:  # json.JSONDecodeError is a ValueError
        print(f"pdref_baseline: {e}", file=sys.stderr)
        return 2
    print(report_text(res, a.mode, a.hold_inf, a.baseline))
    if a.list_still_low:
        print(still_low_text(res))
    return 1 if failed(res) else 0


if __name__ == "__main__":
    sys.exit(main())
