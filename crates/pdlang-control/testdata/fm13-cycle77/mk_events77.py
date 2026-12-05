#!/usr/bin/env python3
"""cycle 77 (w1-fm13): writes the probes' event lists (probes/<stem>.events.txt). 48 kHz, one block = 480 samples
= 10 ms. Every host value is INSIDE the declared range [0, 1] of `T`. Usage: python3 crates/pdlang-control/testdata/fm13-cycle77/mk_events77.py"""
from pathlib import Path

P = Path(__file__).resolve().parent / "probes"
ROWS = {
    "p77a_restart_del_pipe": (
        "# p77a: `metro 100` restarts a `del 30` that re-arms itself twice (counter < 3); each del dispatch sends into\n"
        "# `pipe 50`. T = 0 (period 100 ms, in range [0, 1]) at ts 0. 30 x 480 samples (300 ms).",
        30,
    ),
    "p77b_timer_del_pipe": (
        "# p77b: `metro 200` restarts a `del 60` whose delay is phoreo's shape: a `timer` (reset on even, measured on odd\n"
        "# ticks) / 4; each del dispatch sends into `pipe 100`. T = 0 (period 200 ms) at ts 0. 120 x 480 samples (1.2 s).",
        120,
    ),
    "n77_pipe_feeder_no_clear": (
        "# n77 (NEGATIVE): `metro 10` -> `pipe 1` (a feeder that never clears) -> `pipe 100`: one message per tick stays\n"
        "# pending 100 ms, the 9th Sched (at 81 ms) trips hvcc's hv_assert. T = 0 (period 10 ms). 20 x 480 samples.",
        20,
    ),
}
for stem, (head, n) in ROWS.items():
    lines = [head, "send T 0 0"] + ["process 480"] * n
    (P / f"{stem}.events.txt").write_text("\n".join(lines) + "\n")
    print(stem, n)
