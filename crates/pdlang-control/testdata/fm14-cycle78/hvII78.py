#!/usr/bin/env python3
"""hvII78.py (cycle 78, w1-fm14): MEASUREMENT ONLY -- mainline hvcc's OWN FascinationMachine II (native gcc, HV_SIMD_NONE,
param_vectors.py's hvcc build, no NDEBUG) on IN-RANGE host events at several SAMPLE RATES, with an instrumented copy of
hvcc's static HvControlDelay.c and HvControlIf.c (scratch only; the reference build is untouched; the driver copy with
its one `hv_heavy_new_with_options(48000.0, ...)` sample rate replaced lives in scratch, as fm12-cycle76/hvII76.py).
It re-uses fm13-cycle77/hvII77.py's probe point (after a schedule, `o->msgs` occupancy) and adds a TRACE FILE:
  S <delay#> <ts> <delay samples> <occupancy after the schedule>   every __delay schedule (inlet 0, not clear / flush)
  I <if#> <ts> <k>                                                 every `__if` (spigot) inlet-0 message (k = open)
(delay# / if# = order of first use.) From it, per sample rate and events file:
  * every __delay's schedules / min / max delay / peak occupancy, to identify phoreo's `del` (d7: init 1000 ms, the one
    scheduled with 0 samples, largest one-ts run) and swinger4 #2's `pipe` (pipe2: every delay in [62.5, 137.5] ms);
  * swinger4 #2's gate: the `__if` whose inlet-0 message directly precedes every pipe2 schedule (its "pipe spigot");
  * per BURST (a timestamp with >= 2 d7 schedules): its length (d7 schedules at that ts), how many of its members
    reached the pipe spigot and how many passed it (opened), the pipe2 schedules at that ts, pipe2's occupancy peak at
    that ts, and the member pattern (D = a d7 schedule, g = the pipe spigot closed, G = open -> a pipe2 schedule);
  * over the whole run: d7 schedules, pipe2 schedules, pipe2 peak, the largest number of pipe2 schedules inside any
    closed window [t - 137.5 ms, t] (an upper bound of what can be pending at once) and of d7 schedules in that window.
Run INSIDE the image from the worktree root:
  python3 crates/pdlang-control/testdata/fm14-cycle78/hvII78.py <SCRATCH> <sr,sr,...> <events file> [<events file> ...]
Its stdout is the committed log logs/hvII78.log.
"""
import collections
import os
import shutil
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[3] / "harness"))
import param_vectors as pv  # noqa: E402
import midi_vectors as mv  # noqa: E402

S = Path(sys.argv[1])
srs = [s for s in sys.argv[2].split(",") if s]
evs = sys.argv[3:]
FM = Path(os.environ.get("PDLANG_FM_SRC", "/work/crew/workspace/owl-patch-repos/FascinationMachine"))
pd = FM / "FascinationMachineII.pd"
work = S / "hvII78"
c_dir, _ = pv.hvcc_build(pd, work, "gcc")
ci = work / "c_instr"
if ci.exists():
    shutil.rmtree(ci)
shutil.copytree(c_dir, ci)

TRACE_HEAD = (
    "#include <stdio.h>\n#include <stdlib.h>\n"
    "FILE *hv78_f = NULL; static void *hv78_o[256]; static int hv78_n = 0;\n"
    "int hv78_id(void *o) { int k; for (k = 0; k < hv78_n && hv78_o[k] != o; k++) {}\n"
    "  if (k == hv78_n && hv78_n < 256) hv78_o[hv78_n++] = o; return k; }\n"
    "__attribute__((constructor)) static void hv78_open(void) { const char *p = getenv(\"HV78_TRACE\");\n"
    "  if (p) hv78_f = fopen(p, \"w\"); }\n")
EXT_HEAD = "#include <stdio.h>\nextern FILE *hv78_f;\nstatic void *hv78i_o[256]; static int hv78i_n = 0;\n" \
    "static int hv78i_id(void *o) { int k; for (k = 0; k < hv78i_n && hv78i_o[k] != o; k++) {}\n" \
    "  if (k == hv78i_n && hv78i_n < 256) hv78i_o[hv78i_n++] = o; return k; }\n"

src = (ci / "HvControlDelay.c").read_text()
anchor = "        msg_setTimestamp((HvMessage *) m, ts); // return to the original timestamp\n"
assert src.count(anchor) == 1, "HvControlDelay.c anchor"
probe = ("        if (hv78_f) { int used = 0; for (int q = 0; q < __HV_DELAY_MAX_MESSAGES; q++) used += (o->msgs[q] != NULL);\n"
         "          fprintf(hv78_f, \"S %d %u %u %d\\n\", hv78_id(o), (unsigned) ts, (unsigned) o->delay, used); }\n")
(ci / "HvControlDelay.c").write_text(TRACE_HEAD + src.replace(anchor, probe + anchor))

src = (ci / "HvControlIf.c").read_text()
anchor = "      sendMessage(_c, o->k ? 1 : 0, m);\n"
assert src.count(anchor) == 1, "HvControlIf.c anchor"
probe = ("      if (hv78_f) fprintf(hv78_f, \"I %d %u %d\\n\", hv78i_id(o), (unsigned) msg_getTimestamp(m), o->k ? 1 : 0);\n")
(ci / "HvControlIf.c").write_text(EXT_HEAD + src.replace(anchor, probe + anchor))

drv = pv.HV_MAIN.read_text()
key = "HeavyContextInterface *c = hv_heavy_new_with_options(48000.0, "
assert drv.count(key) == 1, "param_hv_main.c sample-rate anchor"


def analyse(trace: Path, sr: float) -> None:
    r = sr / 1000.0
    dsum = collections.defaultdict(lambda: [0, None, None, 0, collections.Counter()])  # n, min, max, peak, per-ts
    events = []
    with trace.open() as f:
        for ln in f:
            t = ln.split()
            if t[0] == "S":
                k, ts, d, used = int(t[1]), int(t[2]), int(t[3]), int(t[4])
                e = dsum[k]
                e[0] += 1
                e[1] = d if e[1] is None else min(e[1], d)
                e[2] = d if e[2] is None else max(e[2], d)
                e[3] = max(e[3], used)
                e[4][ts] += 1
                events.append(("S", k, ts, d, used))
            else:
                events.append(("I", int(t[1]), int(t[2]), int(t[3])))
    for k in sorted(dsum):
        n, mn, mx, pk, per = dsum[k]
        print(f"    delay#{k}: scheds={n} min={mn} ({mn / r:.3f} ms) max={mx} ({mx / r:.3f} ms) peak={pk} "
              f"largest_one_ts_run={max(per.values())}")
    d1000 = int(1000.0 * r)
    d7c = [k for k in dsum if dsum[k][1] == 0 and abs(dsum[k][2] - d1000) <= 1]
    d7 = max(d7c, key=lambda k: max(dsum[k][4].values())) if d7c else None
    lo, hi = int(62.5 * r) - 1, int(137.5 * r) + 1
    p2c = [k for k in dsum if lo <= dsum[k][1] and dsum[k][2] <= hi and k != d7]
    d7ts = set(dsum[d7][4]) if d7 is not None else set()
    co = {k: sum(n for ts, n in dsum[k][4].items() if ts in d7ts) for k in p2c}
    p2 = max(p2c, key=lambda k: (co[k], dsum[k][1])) if p2c else None
    print(f"    identified: d7 = delay#{d7} (candidates {d7c}: min 0, max 1000 ms); pipe2 = delay#{p2} (candidates "
          f"{p2c}: every delay in [62.5, 137.5] ms; the one with the most schedules at a d7-schedule ts: {co})")
    if d7 is None or p2 is None:
        print("    UNIDENTIFIED -- no burst analysis")
        return
    # the pipe spigot: the __if event directly before each pipe2 schedule
    spig = collections.Counter()
    last_i = None
    for e in events:
        if e[0] == "I":
            last_i = e[1]
        elif e[1] == p2:
            spig[last_i] += 1
        elif e[0] == "S":
            pass
    sp = spig.most_common(1)[0][0] if spig else None
    print(f"    pipe spigot = if#{sp} (the __if event before each pipe2 schedule: {dict(spig)})")
    # bursts
    by_ts = collections.OrderedDict()
    for e in events:
        by_ts.setdefault(e[2], []).append(e)
    bursts = []
    for ts, es in by_ts.items():
        nd = sum(1 for e in es if e[0] == "S" and e[1] == d7)
        if nd < 2:
            continue
        pat = []
        reach = opened = np2 = pk2 = 0
        for e in es:
            if e[0] == "S" and e[1] == d7:
                pat.append("D")
            elif e[0] == "I" and e[1] == sp:
                reach += 1
                opened += e[3]
                pat.append("G" if e[3] else "g")
            elif e[0] == "S" and e[1] == p2:
                np2 += 1
                pk2 = max(pk2, e[4])
        bursts.append((ts, nd, reach, opened, np2, pk2, "".join(pat)))
    print(f"    bursts (ts with >= 2 d7 schedules): {len(bursts)}")
    for ts, nd, reach, opened, np2, pk2, pat in bursts[:40]:
        print(f"      ts={ts} ({ts / r:.3f} ms) len={nd} reached_spigot={reach} opened={opened} pipe2_scheds={np2} "
              f"pipe2_peak_at_ts={pk2} pattern={pat[:80]}")
    if len(bursts) > 40:
        print(f"      ... {len(bursts) - 40} more")
    if bursts:
        print(f"    burst summary: max len={max(b[1] for b in bursts)} max opened={max(b[3] for b in bursts)} "
              f"max pipe2_scheds={max(b[4] for b in bursts)} max pipe2_peak_at_ts={max(b[5] for b in bursts)}")
    # windows: closed [t - W, t], W = 137.5 ms in samples
    w = int(137.5 * r) + 1
    s2 = [e[2] for e in events if e[0] == "S" and e[1] == p2]
    s7 = [e[2] for e in events if e[0] == "S" and e[1] == d7]
    sp_ev = [e for e in events if e[0] == "I" and e[1] == sp]

    def win_max(ts_list):
        best, j = 0, 0
        for i in range(len(ts_list)):
            while ts_list[i] - ts_list[j] > w:
                j += 1
            best = max(best, i - j + 1)
        return best
    print(f"    whole run: d7 scheds={len(s7)} pipe2 scheds={len(s2)} pipe2 peak={dsum[p2][3]} pipe-spigot msgs="
          f"{len(sp_ev)} opened={sum(e[3] for e in sp_ev)} | max in a closed {w}-sample (137.5 ms) window: pipe2 "
          f"scheds={win_max(s2)} d7 scheds={win_max(s7)} pipe-spigot msgs={win_max([e[2] for e in sp_ev])}")


for sr in srs:
    d = work / f"drv_{sr}"
    d.mkdir(parents=True, exist_ok=True)
    main = d / "param_hv_main.c"
    main.write_text(drv.replace(key, f"HeavyContextInterface *c = hv_heavy_new_with_options({float(sr)!r}, "))
    exe = mv.hvcc_native(ci, work, main, tag=f"INSTR78_{sr}")
    for evf in evs:
        ev = pv.resolve_events(Path(evf))
        blocks = pv.blocks_of(ev)
        trace = work / f"trace_{sr}_{Path(evf).stem}.txt"
        os.environ["HV78_TRACE"] = str(trace)
        r = mv.run([str(exe), "audio"], work, stdin=ev)
        del os.environ["HV78_TRACE"]
        err = r.stderr.decode(errors="replace").strip().splitlines()
        print(f"sr={sr} {Path(evf).name}: blocks={len(blocks)} samples={sum(blocks)} rc={r.returncode} "
              f"stdout_bytes={len(r.stdout)} expected_bytes={sum(blocks) * 8}"
              + (f" | stderr: {err[-1][:200]}" if err else ""))
        analyse(trace, float(sr))
