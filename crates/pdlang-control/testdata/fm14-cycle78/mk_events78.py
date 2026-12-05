#!/usr/bin/env python3
"""mk_events78.py (cycle 78, w1-fm14): MEASUREMENT ONLY -- an ADVERSARIAL but IN-RANGE host event file for
FascinationMachine II (hvII78.py), 30 s = 2813 blocks of 512 at 48 kHz. Every value is inside the declared OWL range
[0, 1] (ESCALATE E1's assumption). It is fm11-cycle75/mk_events_abort.py's in-range shape (Tempo 1 at ts 0, then per
250 ms: Tempo 0 at +10 ms and 1 at +240 ms, so the swing metro keeps its shortest period, 250 ms, while swinger4 #2's
`pipe` gets its LONGEST delay, 137.5 ms, between the ticks) PLUS Intensity = 1 at ts 0 (phoreo's `repetitions` input
= int(1 * 6 + 8) = 14, the largest in range: the longest bursts).
Usage (stdout is the documented output):
  python3 crates/pdlang-control/testdata/fm14-cycle78/mk_events78.py > crates/pdlang-control/testdata/fm14-cycle78/II.adv78.events.txt
"""

BLOCK = 512
SR = 48000.0
NBLOCKS = 2813


def main() -> None:
    ev = {}  # block -> [(delay_ms, name, value)]

    def at(ms: float, name: str, val: float) -> None:
        b = int(ms * SR / 1000.0) // BLOCK
        ev.setdefault(b, []).append((ms - b * BLOCK * 1000.0 / SR, name, val))

    at(0.0, "Intensity", 1.0)
    at(0.0, "Tempo", 1.0)
    k = 0
    while (k + 1) * 250.0 < NBLOCKS * BLOCK * 1000.0 / SR:
        at(k * 250.0 + 10.0, "Tempo", 0.0)
        at(k * 250.0 + 240.0, "Tempo", 1.0)
        k += 1
    print("# cycle 78 (w1-fm14): FascinationMachine II adversarial in-range host events, mk_events78.py -- do not edit")
    print(f"# {NBLOCKS} x {BLOCK} samples; Intensity 1 and Tempo 1 at ts 0, then per 250 ms: Tempo 0 at +10 ms, 1 at"
          " +240 ms.")
    for b in range(NBLOCKS):
        for d, name, val in ev.get(b, []):
            print(f"send {name} {d:.4f} {val:g}")
        print(f"process {BLOCK}")


if __name__ == "__main__":
    main()
