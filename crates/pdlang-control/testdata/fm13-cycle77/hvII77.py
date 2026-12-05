#!/usr/bin/env python3
"""hvII77.py (cycle 77, w1-fm13): MEASUREMENT ONLY -- mainline hvcc's OWN FascinationMachine II (native gcc, HV_SIMD_NONE,
param_vectors.py's hvcc build, no NDEBUG) on IN-RANGE host events at 48 kHz, with an instrumented HvControlDelay.c copy
(scratch only; the reference build is untouched). Per __delay (keyed by order of first schedule): its peak occupancy, the
number of schedules, the largest and the SMALLEST delay (samples) used at a schedule, how many schedules used a 0-sample
delay, the largest number of schedules of it at ONE timestamp (a burst), and the first timestamp a 0-sample delay was
used. Checks Rule T's finding (design.txt ADDENDUM 1): phoreo's `del` (d7) measures its `timer` at the loadbang (0 ms),
so its delay is 0 samples until the next measurement and it re-arms at one timestamp.
Run INSIDE the image from the worktree root:
  python3 crates/pdlang-control/testdata/fm13-cycle77/hvII77.py <SCRATCH> <events file> [<events file> ...]
Its stdout is the committed log logs/hvII77.log.
"""
import shutil
import os
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[3] / "harness"))
import param_vectors as pv  # noqa: E402
import midi_vectors as mv  # noqa: E402

S = Path(sys.argv[1])
evs = sys.argv[2:]
FM = Path(os.environ.get("PDLANG_FM_SRC", "/work/crew/workspace/owl-patch-repos/FascinationMachine"))
pd = FM / "FascinationMachineII.pd"
work = S / "hvII77"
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
    "          if (k == pk_n && pk_n < 64) { pk_o[pk_n] = o; pk_max[pk_n] = 0; pk_cnt[pk_n] = 0; pk_dmin[pk_n] = 0xffffffffu;\n"
    "            pk_z[pk_n] = 0; pk_burst[pk_n] = 0; pk_run[pk_n] = 0; pk_last[pk_n] = 0xffffffffu; pk_z0[pk_n] = -1; pk_n++; }\n"
    "          if (k < 64) { pk_cnt[k]++; if (used > pk_max[k]) pk_max[k] = used;\n"
    "            if (o->delay > pk_d[k]) pk_d[k] = o->delay; if (o->delay < pk_dmin[k]) pk_dmin[k] = o->delay;\n"
    "            if (o->delay == 0) { pk_z[k]++; if (pk_z0[k] < 0) pk_z0[k] = (long) ts; }\n"
    "            if (ts == pk_last[k]) pk_run[k]++; else { pk_run[k] = 1; pk_last[k] = ts; }\n"
    "            if (pk_run[k] > pk_burst[k]) pk_burst[k] = pk_run[k]; } }\n")
head = ("#include <stdio.h>\n#include <stdlib.h>\nstatic void *pk_o[64]; static int pk_max[64]; static long pk_cnt[64];"
        " static unsigned pk_d[64]; static unsigned pk_dmin[64]; static long pk_z[64]; static int pk_burst[64];"
        " static int pk_run[64]; static unsigned pk_last[64]; static long pk_z0[64]; static int pk_n = 0;\n"
        "static void pk_dump(void) { for (int k = 0; k < pk_n; k++) fprintf(stderr, \"DELAYPEAK %d peak=%d scheds=%ld "
        "maxdelay=%u mindelay=%u zero_scheds=%ld burst=%d first_zero_ts=%ld\\n\", k, pk_max[k], pk_cnt[k], pk_d[k], "
        "pk_dmin[k], pk_z[k], pk_burst[k], pk_z0[k]); }\n"
        "__attribute__((constructor)) static void pk_init(void) { atexit(pk_dump); }\n")
(ci / "HvControlDelay.c").write_text(head + src.replace(anchor, probe + anchor))
exe = mv.hvcc_native(ci, work, pv.HV_MAIN, tag="INSTR77")
for evf in evs:
    ev = pv.resolve_events(Path(evf))
    blocks = pv.blocks_of(ev)
    r = mv.run([str(exe), "audio"], work, stdin=ev)
    err = r.stderr.decode(errors="replace").strip().splitlines()
    print(f"sr=48000 {Path(evf).name}: blocks={len(blocks)} samples={sum(blocks)} rc={r.returncode}")
    for ln in err:
        print("  " + ln[:240])
