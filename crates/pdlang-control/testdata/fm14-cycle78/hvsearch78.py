#!/usr/bin/env python3
"""hvsearch78.py (cycle 78, w1-fm14): MEASUREMENT ONLY -- a seeded RANDOM SEARCH for an in-range host input that drives
swinger4 #2's `pipe` in mainline hvcc's OWN FascinationMachine II above 8 pending (a counter-example to T4), or as close
to it as the search gets. hvcc's build has no NDEBUG, so a 9th pending message on ANY __delay aborts it (hv_assert,
HvControlDelay.c:61; rc -6); an instrumented HvControlDelay.c copy (scratch only, hvII77.py's DELAYPEAK probe) also prints
every __delay's peak occupancy and its smallest / largest delay at exit.
Each trial is a 6 s render (563 blocks of 512) whose three @owl parameters (Tempo, Transposition, Intensity, each declared
0..1) are set at ts 0 and then moved to random IN-RANGE values (values drawn from {0, 0.05, ..., 1} -- the patch rounds
Tempo and Intensity to 1/20 anyway -- with both ends over-weighted) at random times, 2..40 moves per trial, some at the
same ms. Python's `random` is seeded per trial (seed = trial index), so every trial is reproducible.
Run INSIDE the image from the worktree root:
  python3 crates/pdlang-control/testdata/fm14-cycle78/hvsearch78.py <SCRATCH> <sr> <first trial> <n trials>
Its stdout is the committed log logs/hvsearch78_<sr>.log.
"""
import os
import random
import shutil
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[3] / "harness"))
import param_vectors as pv  # noqa: E402
import midi_vectors as mv  # noqa: E402

S = Path(sys.argv[1])
sr = float(sys.argv[2])
first, n = int(sys.argv[3]), int(sys.argv[4])
FM = Path(os.environ.get("PDLANG_FM_SRC", "/work/crew/workspace/owl-patch-repos/FascinationMachine"))
pd = FM / "FascinationMachineII.pd"
work = S / "hvsearch78"
c_dir, _ = pv.hvcc_build(pd, work, "gcc")
ci = work / "c_instr"
if ci.exists():
    shutil.rmtree(ci)
shutil.copytree(c_dir, ci)
src = (ci / "HvControlDelay.c").read_text()
anchor = "        msg_setTimestamp((HvMessage *) m, ts); // return to the original timestamp\n"
assert src.count(anchor) == 1, "HvControlDelay.c anchor"
probe = (
    "        { int used = 0; for (int q = 0; q < __HV_DELAY_MAX_MESSAGES; q++) used += (o->msgs[q] != NULL);\n"
    "          int k; for (k = 0; k < pk_n && pk_o[k] != o; k++) {}\n"
    "          if (k == pk_n && pk_n < 64) { pk_o[pk_n] = o; pk_max[pk_n] = 0; pk_dmin[pk_n] = 0xffffffffu; pk_n++; }\n"
    "          if (k < 64) { if (used > pk_max[k]) pk_max[k] = used;\n"
    "            if (o->delay > pk_d[k]) pk_d[k] = o->delay; if (o->delay < pk_dmin[k]) pk_dmin[k] = o->delay; } }\n")
head = ("#include <stdio.h>\n#include <stdlib.h>\nstatic void *pk_o[64]; static int pk_max[64];"
        " static unsigned pk_d[64]; static unsigned pk_dmin[64]; static int pk_n = 0;\n"
        "static void pk_dump(void) { for (int k = 0; k < pk_n; k++) fprintf(stderr, \"DELAYPEAK %d %d %u %u\\n\", k,"
        " pk_max[k], pk_dmin[k], pk_d[k]); }\n"
        "__attribute__((constructor)) static void pk_init(void) { atexit(pk_dump); }\n")
(ci / "HvControlDelay.c").write_text(head + src.replace(anchor, probe + anchor))
drv = pv.HV_MAIN.read_text()
key = "HeavyContextInterface *c = hv_heavy_new_with_options(48000.0, "
assert drv.count(key) == 1, "param_hv_main.c sample-rate anchor"
d = work / f"drv_{int(sr)}"
d.mkdir(parents=True, exist_ok=True)
main = d / "param_hv_main.c"
main.write_text(drv.replace(key, f"HeavyContextInterface *c = hv_heavy_new_with_options({sr!r}, "))
exe = mv.hvcc_native(ci, work, main, tag=f"SEARCH78_{int(sr)}")

BLOCK, NB = 512, 563
VALS = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0] + [i / 20.0 for i in range(21)]


def trial_events(seed: int) -> str:
    rng = random.Random(seed)
    blk_ms = BLOCK * 1000.0 / sr
    ev = {}

    def at(ms: float, name: str, v: float) -> None:
        b = int(ms / blk_ms)
        ev.setdefault(b, []).append((ms - b * blk_ms, name, v))
    for name in ("Tempo", "Transposition", "Intensity"):
        at(0.0, name, rng.choice(VALS))
    end = NB * blk_ms
    for _ in range(rng.randint(2, 40)):
        ms = rng.uniform(0.0, end - 1.0)
        if rng.random() < 0.3:
            ms = round(ms / 50.0) * 50.0  # on a coarse grid (coinciding with ticks more often)
        at(min(ms, end - 1.0), rng.choice(("Tempo", "Tempo", "Intensity", "Intensity", "Transposition")),
           rng.choice(VALS))
    out = [f"# hvsearch78 trial {seed}"]
    for b in range(NB):
        for dm, name, v in sorted(ev.get(b, [])):
            out.append(f"send {name} {dm:.4f} {v:g}")
        out.append(f"process {BLOCK}")
    return "\n".join(out) + "\n"


best = (-1, None)
aborts = []
hist = {}
for t in range(first, first + n):
    p = work / "trial.events.txt"
    p.write_text(trial_events(t))
    ev = pv.resolve_events(p)
    r = mv.run([str(exe), "audio"], work, stdin=ev)
    err = r.stderr.decode(errors="replace").splitlines()
    peaks = [ln.split() for ln in err if ln.startswith("DELAYPEAK")]
    r_ms = sr / 1000.0
    # swinger4 #2's pipe: every delay used in [62.5, 137.5] ms (the delay register's whole declared-range interval)
    cand = [int(x[2]) for x in peaks if int(x[3]) >= int(62.5 * r_ms) - 1 and int(x[4]) <= int(137.5 * r_ms) + 1]
    allmax = max((int(x[2]) for x in peaks), default=-1)
    pk = max(cand, default=-1)
    hist[pk] = hist.get(pk, 0) + 1
    if r.returncode != 0:
        aborts.append((t, r.returncode, (err[-1] if err else "")[:160]))
    if pk > best[0]:
        best = (pk, t)
    print(f"trial {t}: rc={r.returncode} pipe2_peak={pk} max_peak_any_delay={allmax}")
print(f"== sr={sr:g} trials {first}..{first + n - 1}: pipe2 peak histogram {dict(sorted(hist.items()))}; best "
      f"{best[0]} (trial {best[1]}); aborts {len(aborts)} {aborts[:5]}")
