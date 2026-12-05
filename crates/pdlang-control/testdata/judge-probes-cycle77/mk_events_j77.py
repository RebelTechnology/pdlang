#!/usr/bin/env python3
"""judge 77: write the judge probes' event files (send T 0 0 at ts 0, then N blocks of 480 samples)."""
import sys
from pathlib import Path

P = Path(sys.argv[1])
ROWS = {
    "j77a_timer_pipe_delay": ("# j77a (judge 77): T = 0 -> metro 100; timer / 2 sets pipe 40's delay. 100 x 480 = 1.0 s.", 100),
    "nj77_ts0_timer_zero_del_burst": ("# nj77 (judge 77, NEGATIVE): timer measured at ts 0 -> del 0 ms burst of 12 into pipe 100; "
                                      "hvcc aborts at ts 0. 20 x 480.", 20),
}
for stem, (head, n) in ROWS.items():
    lines = [head, "send T 0 0"] + ["process 480"] * n
    (P / f"{stem}.events.txt").write_text("\n".join(lines) + "\n")
    print(stem, n)
