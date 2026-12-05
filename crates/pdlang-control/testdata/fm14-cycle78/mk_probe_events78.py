#!/usr/bin/env python3
"""cycle 78 (w1-fm14): writes the probes' event lists (probes/<stem>.events.txt). 48 kHz, one block = 480 samples
= 10 ms. Every host value is INSIDE its receiver's declared range [0, 1].
Usage: python3 crates/pdlang-control/testdata/fm14-cycle78/mk_probe_events78.py"""
from pathlib import Path

P = Path(__file__).resolve().parent / "probes"
ROWS = {
    "p78a_burst_sel_pipe": (
        "# p78a: `metro 200` resets a counter and restarts `del 0`, which re-arms itself while the counter <= 5 (a 5-message\n"
        "# 0-sample burst per tick); every 4th del dispatch (a `% 4` / `sel 3` gate) sends into `pipe 50`. T = 0 (period\n"
        "# 200 ms, in range [0, 1]) at ts 0. 130 x 480 samples (1.3 s).",
        "send T 0 0",
        130,
    ),
    "p78b_burst_spigot_pipe": (
        "# p78b: swinger4's gate shape: `metro 250` resets a counter and restarts `del 0`, which re-arms itself while the\n"
        "# counter <= R (R = int(N * 6 + 2), N in [0, 1]: R <= 8; an 8-message 0-sample burst per tick); every dispatch goes\n"
        "# through a `% 4` / `sel 3` counter that opens a `spigot` into `pipe 80` on every 4th message. N = 1 at ts 0.\n"
        "# 110 x 480 samples (1.1 s).",
        "send N 0 1",
        110,
    ),
    "n78_burst_gate_overflow": (
        "# n78 (NEGATIVE): p78a's shape with `<= 40` (a 40-message burst at ts 0) and `pipe 100`: 10 of the burst pass the\n"
        "# `% 4` gate at ONE ts, so hvcc's 9th Sched on the pipe trips hv_assert at ts 0. T = 0 (period 250 ms). 20 x 480\n"
        "# samples.",
        "send T 0 0",
        20,
    ),
}
for stem, (head, send, n) in ROWS.items():
    lines = [head, send] + ["process 480"] * n
    (P / f"{stem}.events.txt").write_text("\n".join(lines) + "\n")
    print(stem, n)
