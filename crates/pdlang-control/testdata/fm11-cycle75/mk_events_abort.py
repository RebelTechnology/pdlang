#!/usr/bin/env python3
"""mk_events_abort.py (cycle 75, w1-fm11): MEASUREMENT ONLY -- two host event files for FascinationMachine II (hvII.py),
10 s = 938 blocks of 512 at 48 kHz. The metro starts at ts 0 and, once Tempo = 1 is set, its period is
t = 250 + 300 * (int(20 * (1 - Tempo)) / 20) = 250 ms, so its ticks stay on multiples of 250 ms as long as every tick sees
t = 250. In every 250 ms interval Tempo is set to V at +10 ms and back to 1 at +240 ms: the metro ticks (at +0) always
re-arm with 250 ms, while everything phoreo's `del` schedules in between (its ticks at +62.5, +125, +187.5 ms) reaches
swinger4 #2's `pipe` with delay t(V) / 4.
  II.abort.events.txt    V = -1000 (outside the declared OWL range [0, 1]): t = 300550 ms, pipe #2 delay 75 s: a pipe
                         message every 4th phoreo tick accumulates, so hvcc's 9th Sched should trip hv_assert
                         (design.txt, pipe #2).
  II.inrange.events.txt  V = 0 (inside the range): t = 550 ms, pipe #2 delay 137.5 ms: never more than a few pending.
Usage (stdout = the documented outputs; one file per run; an optional 2nd argument = the block count):
  python3 crates/pdlang-control/testdata/fm11-cycle75/mk_events_abort.py -1000 > crates/pdlang-control/testdata/fm11-cycle75/II.abort.events.txt
  python3 crates/pdlang-control/testdata/fm11-cycle75/mk_events_abort.py 0 > crates/pdlang-control/testdata/fm11-cycle75/II.inrange.events.txt
  python3 crates/pdlang-control/testdata/fm11-cycle75/mk_events_abort.py -1000 2813 > crates/pdlang-control/testdata/fm11-cycle75/II.abort30s.events.txt
  python3 crates/pdlang-control/testdata/fm11-cycle75/mk_events_abort.py 0 2813 > crates/pdlang-control/testdata/fm11-cycle75/II.inrange30s.events.txt
"""
import sys

BLOCK = 512
SR = 48000.0
NBLOCKS = 938


def main() -> None:
    global NBLOCKS
    v = float(sys.argv[1])
    if len(sys.argv) > 2:
        NBLOCKS = int(sys.argv[2])
    ev = {}  # block -> [(delay_ms, value)]

    def at(ms: float, val: float) -> None:
        b = int(ms * SR / 1000.0) // BLOCK
        ev.setdefault(b, []).append((ms - b * BLOCK * 1000.0 / SR, val))

    at(0.0, 1.0)
    k = 0
    while (k + 1) * 250.0 < NBLOCKS * BLOCK * 1000.0 / SR:
        at(k * 250.0 + 10.0, v)
        at(k * 250.0 + 240.0, 1.0)
        k += 1
    print(f"# cycle 75 (w1-fm11): FascinationMachine II host events, mk_events_abort.py {sys.argv[1]} -- do not edit")
    print(f"# {NBLOCKS} x {BLOCK} samples; Tempo 1, then per 250 ms: {v:g} at +10 ms, 1 at +240 ms.")
    for b in range(NBLOCKS):
        for d, val in sorted(ev.get(b, [])):
            print(f"send Tempo {d:.4f} {val:g}")
        print(f"process {BLOCK}")


if __name__ == "__main__":
    main()
