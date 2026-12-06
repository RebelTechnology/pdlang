#!/usr/bin/env python3
"""hvII.py (cycle 75, w1-fm11): MEASUREMENT ONLY -- run mainline hvcc's OWN build of FascinationMachine II (native gcc,
HV_SIMD_NONE, harness/param_hv_main.c, no NDEBUG: exactly param_vectors.py's / fm_report.py's build) on host event
files and report its exit status, the stderr tail (an hv_assert abort shows here) and its audio size. Used to check
design.txt's claim about pipe #2 (swinger4 #2's `pipe`) under a host Tempo outside the declared [0, 1] OWL range.

A second, INSTRUMENTED copy of the same C (scratch only; the reference build is untouched) adds to cDelay_onMessage a
count of the occupied slots after every schedule and prints, at exit, each __delay's PEAK occupancy (the quantity the
pending proof bounds), keyed by its order of first use. `--instr` runs that copy too.

Run INSIDE the image from the worktree root:
  python3 crates/pdlang-control/testdata/fm11-cycle75/hvII.py <SCRATCH> [--instr] <events file> [<events file> ...]
Its stdout for `--instr` and the four II.*.events.txt files is the committed log logs/hvII.log.
"""
import os
import shutil
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[3] / "harness"))
import param_vectors as pv  # noqa: E402
import midi_vectors as mv  # noqa: E402

S = Path(sys.argv[1])
args = sys.argv[2:]
instr = "--instr" in args
args = [a for a in args if a != "--instr"]
FM = Path(os.environ.get("PDLANG_FM_SRC", "/work/crew/workspace/owl-patch-repos/FascinationMachine"))
pd = FM / "FascinationMachineII.pd"
work = S / "hvII"
c_dir, exe = pv.hvcc_build(pd, work, "gcc")
exes = [("hvcc", exe)]
if instr:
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
        "          if (k == pk_n && pk_n < 64) { pk_o[pk_n] = o; pk_max[pk_n] = 0; pk_cnt[pk_n] = 0; pk_n++; }\n"
        "          if (k < 64) { pk_cnt[k]++; if (used > pk_max[k]) pk_max[k] = used;\n"
        "            if (o->delay > pk_d[k]) pk_d[k] = o->delay; } }\n")
    src = src.replace(anchor, probe + anchor)
    head = ("#include <stdio.h>\n#include <stdlib.h>\nstatic void *pk_o[64]; static int pk_max[64]; static long pk_cnt[64];"
            " static unsigned pk_d[64]; static int pk_n = 0;\nstatic void pk_dump(void) { for (int k = 0; k < pk_n; k++) "
            "fprintf(stderr, \"DELAYPEAK %d peak=%d scheds=%ld maxdelay=%u\\n\", k, pk_max[k], pk_cnt[k], pk_d[k]); }\n"
            "__attribute__((constructor)) static void pk_init(void) { atexit(pk_dump); }\n")
    (ci / "HvControlDelay.c").write_text(head + src)
    exes.append(("instr", mv.hvcc_native(ci, work, pv.HV_MAIN, tag="INSTR")))
for evf in args:
    ev = pv.resolve_events(Path(evf))
    blocks = pv.blocks_of(ev)
    for tag, x in exes:
        r = mv.run([str(x), "audio"], work, stdin=ev)
        err = r.stderr.decode(errors="replace").strip().splitlines()
        peaks = " ".join(ln.split(" ", 1)[1] for ln in err if ln.startswith("DELAYPEAK"))
        other = [ln for ln in err if not ln.startswith("DELAYPEAK")]
        print(f"{Path(evf).name} [{tag}]: blocks={len(blocks)} samples={sum(blocks)} rc={r.returncode} "
              f"stdout_bytes={len(r.stdout)} expected_bytes={sum(blocks) * 8} | stderr: {(other[-1] if other else '')[:240]}"
              + (f" | peaks: {peaks}" if peaks else ""))
