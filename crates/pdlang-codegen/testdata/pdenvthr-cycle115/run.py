#!/usr/bin/env python3
"""Cycle 115 (w1-envthr, D2): `env~` / `threshold~` -> control probes (Pd's rule S), vanilla Pd (libpd) vs pdlang in
hvcc / libpd / pdlang mode. A copy of crates/pdlang-codegen/testdata/pdsends-cycle114/run.py (same renders, other probes), with
--out honoured.

Run inside the build container from the repo root, after `cargo build` (CARGO_TARGET_DIR as ci/run.sh sets it):
  python3 crates/pdlang-codegen/testdata/pdenvthr-cycle115/run.py [--bin PDLANG] [--work DIR] [--out DIR] [--jobs J] [--tag T]
--work: the renders (default $SCRATCH_DIR/pdenvthr); --out: results<T>.json / .txt and table<T>.md (default:
this directory).

Each probe is rendered at 48 kHz, 4096 frames (64 x 64), at host blocks 64, 512, 32 and 37, the same way as
cycle 108's harness/testdata/pdlhost-cycle108/run_baseline.py:
  pd      pd_render_driver.c --events / --host-block (pdref.render_pd)
  pdlang  render-emit-ctx -fcompat=<mode> + pdlang_param_shim.c, the same events per host block (pdref.render_pdlang_ctx)
Per channel: the first change points and snr(pd, pdlang) (sweep.snr_x); print lines with their value.
"""
import argparse
import importlib.util
import json
import os
import sys
import traceback
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent.parent
sys.path.insert(0, str(ROOT / "harness"))
import pdref as P  # noqa: E402

C107 = ROOT / "harness" / "testdata" / "pdhost-cycle107"
spec = importlib.util.spec_from_file_location("run_probes", C107 / "run_probes.py")
RP = importlib.util.module_from_spec(spec)
spec.loader.exec_module(RP)

SR, BS, NBLK = 48000, 64, 64
HOST_BLOCKS = (64, 512, 32, 37)
MODES = ("hvcc", "libpd", "pdlang")
C107P = C107 / "probes"
EV = {"none": "", "bang": "1061 bang go\n", "bang3": "1061 bang go\n2112 bang go\n3172 bang go\n"}
# (name, events, channels, probe dir)
FORMS = ROOT / "harness" / "forms" / "probes"
PROBES = [
    ("h07_env", "none", 2, C107P),
    ("h08_threshold", "none", 2, C107P),
    ("f83_ev07", "none", 1, FORMS),
    ("f83_ev08", "none", 1, FORMS),
    ("e1_env1024_print", "none", 1, HERE / "probes"),
    ("e2_env1024_512_ctl", "none", 2, HERE / "probes"),
    ("e3_thr_dead", "none", 2, HERE / "probes"),
    ("e4_env_thr_order", "none", 2, HERE / "probes"),
    ("e5_thr_env_order", "none", 2, HERE / "probes"),
]


def chans(v, nch):
    chs = P.channels(v, nch, BS, NBLK)
    return chs, [RP.changes(c, 8) for c in chs]


def one(args):
    binp, out, name, evk, nch, hb, pdir = args
    _, S = P._mods()
    pd = pdir / f"{name}.pd"
    evf = out / f"ev_{evk}.txt"
    events = P.parse_events(EV[evk])
    r = {"probe": name, "events": EV[evk].strip().splitlines(), "host_block": hb, "pd": None, "pdlang": {}}
    d = out / f"{name}_hb{hb}"
    d.mkdir(parents=True, exist_ok=True)
    pchs = None
    try:
        v, _ticks, cerr, _cons = P.render_pd(out / "pd_render_driver", pd, d, SR, BS, NBLK, nch, 1,
                                             P.pd_driver_opts(evf if EV[evk] else None, hb))
        pchs, ch = chans(v, nch)
        r["pd"] = {"create_errors": cerr, "changes": ch,
                   "prints": [f"@{p['samples']:g} {p['text']}"
                              for p in RP.prints((d / "pd.stderr.txt").read_text())]}
    except Exception as ex:
        r["pd"] = {"error": f"{type(ex).__name__}: {ex}"[:300]}
    for mode in MODES:
        dm = d / mode
        dm.mkdir(exist_ok=True)
        try:
            v, prints, dropped = P.render_pdlang_ctx(binp, pd, dm, SR, BS, NBLK, nch, [], events, hb,
                                                     [f"-fcompat={mode}"])
            lchs, ch = chans(v, nch)
            m = {"changes": ch, "prints": [f"@{p['samples']:g} {p['text']}" for p in prints],
                 "dropped": dropped}
            if pchs is not None:
                m["snr"] = [S.snr_x(pchs[c], lchs[c])[0] for c in range(nch)]
        except Exception as ex:
            m = {"error": f"{type(ex).__name__}: {ex}"[:300], "trace": traceback.format_exc()[-600:]}
        r["pdlang"][mode] = m
    return r


def norm(p):
    """`@<samples> <text>` with the sample rounded to an integer."""
    t, _, rest = p.partition(" ")
    return f"@{round(float(t[1:]))} {rest}"


def pts(chg, k=6):
    return ", ".join(f"{i}:{x:g}" for i, x in chg[:k]) or "-"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", default=None)
    ap.add_argument("--work", default=str(Path(os.environ.get("SCRATCH_DIR", "/tmp")) / "pdenvthr"))
    ap.add_argument("--out", default=str(HERE))
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--tag", default="")
    a = ap.parse_args()
    binp = a.bin or P.default_bin(os.environ)[0]
    if not binp:
        raise SystemExit("no pdlang binary (pass --bin or set CARGO_TARGET_DIR)")
    res = Path(a.out)
    res.mkdir(parents=True, exist_ok=True)
    out = Path(a.work)
    out.mkdir(parents=True, exist_ok=True)
    P.build_pd_driver(out)
    for k, txt in EV.items():
        (out / f"ev_{k}.txt").write_text(txt)
    jobs = [(str(binp), out, name, evk, nch, hb, pdir) for name, evk, nch, pdir in PROBES for hb in HOST_BLOCKS]
    with ThreadPoolExecutor(max_workers=max(1, a.jobs)) as ex:
        results = list(ex.map(one, jobs))
    lines = []
    table = ["| Probe | hb | ch | Pd (first changes, sample:value) | snr hvcc | snr libpd | snr pdlang |",
             "|---|---|---|---|---|---|---|"]
    ptable = ["| Probe | hb | Pd print lines | libpd prints | pdlang prints |", "|---|---|---|---|---|"]
    for r in results:
        lines.append(f"{r['probe']} hb={r['host_block']} events={r['events']}")
        pdr = r["pd"]
        if "error" in pdr:
            lines.append(f"  Pd        ERROR {pdr['error']}")
        else:
            for c, chg in enumerate(pdr["changes"]):
                lines.append(f"  Pd        ch{c}: {pts(chg, 8)}")
            for p in pdr["prints"]:
                lines.append(f"  Pd        print: {p}")
        for mode in MODES:
            m = r["pdlang"][mode]
            if "error" in m:
                lines.append(f"  {mode:9} ERROR {m['error']}")
                continue
            for c, chg in enumerate(m["changes"]):
                sn = P.fmt(m["snr"][c]) if "snr" in m else "-"
                lines.append(f"  {mode:9} ch{c}: {pts(chg, 8)}  snr(pd,pdlang)={sn}")
            for p in m["prints"]:
                lines.append(f"  {mode:9} print: {p}")
        nch = len(pdr.get("changes", [])) or 1
        for c in range(nch):
            sn = [("ERR" if "error" in r["pdlang"][m] else
                   P.fmt(r["pdlang"][m]["snr"][c]) if "snr" in r["pdlang"][m] else "-") for m in MODES]
            pc = "ERR" if "error" in pdr else pts(pdr["changes"][c], 4)
            table.append(f"| {r['probe']} | {r['host_block']} | {c} | {pc} | {sn[0]} | {sn[1]} | {sn[2]} |")
        # Cycle 115: print lines (sample and text) line-exact against Pd's, per pd mode. The shim prints ms with
        # `%.3f` (64 samples at 48 kHz read back as 63.984), so each line's sample is compared rounded to an integer.
        if "error" not in pdr and pdr["prints"]:
            cells = []
            ppd = [norm(p) for p in pdr["prints"]]
            for mode in ("libpd", "pdlang"):
                m = r["pdlang"][mode]
                mp = [norm(p) for p in m.get("prints", [])]
                if "error" in m:
                    cells.append("ERR")
                elif mp == ppd:
                    cells.append(f"line-exact ({len(mp)})")
                else:
                    d = next((k for k, (x, y) in enumerate(zip(ppd, mp)) if x != y), min(len(ppd), len(mp)))
                    cells.append(f"DIFF at line {d} ({len(m['prints'])} lines)")
            ptable.append(f"| {r['probe']} | {r['host_block']} | {len(pdr['prints'])} | {cells[0]} | {cells[1]} |")
    # Cycle 115: hvcc mode prints a NaN every sample for env~ 0 (thousands of lines): keep the first 80 per mode in
    # the committed files (the comparison above used every line), with the count.
    cap = 80
    for r in results:
        for m in [r["pd"]] + list(r["pdlang"].values()):
            if isinstance(m, dict) and len(m.get("prints", [])) > cap:
                m["prints_total"] = len(m["prints"])
                m["prints"] = m["prints"][:cap]
    lines = [ln for k, ln in enumerate(lines) if not (ln.startswith("  hvcc      print:") and k >= cap
                                                      and lines[k - cap].startswith("  hvcc      print:"))]
    (res / f"results{a.tag}.json").write_text(json.dumps(P.enc(results), indent=1) + "\n")
    (res / f"results{a.tag}.txt").write_text("\n".join(lines) + "\n")
    (res / f"table{a.tag}.md").write_text("\n".join(table) + "\n\n" + "\n".join(ptable) + "\n")
    print("\n".join(lines))


if __name__ == "__main__":
    main()
