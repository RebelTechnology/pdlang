# FascinationMachine I-IV in pdlib mode vs libpd: causes and fix order

Cycle 116 diagnosis (w2-fmpd) at master 656fd7de; evidence, commands and Pd 0.56-5 source lines:
`harness/evidence/fmpd-cycle116/RESULTS.md`. Bench (1 s): I / II / III / IV = 6.0 / 0.0 / 22.0 / 15.0 dB. The four
patches have no `random` object (only `noise~`, already Pd's), so Pd's `random` (w1-pdrandom) does not affect them.

## Causes, by cost

1. **`vd~` keeps hvcc's rule (B105).** Pd clamps the delay to >= 1.00001 samples and, when the `vd~` sorts before
   its `delwrite~`, reads from the previous block (`x_zerodel`): a 0 ms `vd~` echoes after 65 samples. pdlang reads
   0 samples back, and in that order puts a fixed delay one sample late. All four patches run their ping-pong
   delays (`pingpong2vd~` / `pingpong2vdhp~`) at 0 ms in the bench (no host Tempo). This alone is the whole 1 s
   gap of I, III and IV: with pdlang given Pd's effective delay, IV is 100 dB and I / III >= 107 dB after a short
   start-up transient. A moving delay (`line~` into `vd~`) is a further 45-82 dB gap, off the bench path.
2. **`metro` keeps hvcc's metro.pd (new).** No argument means 1000 ms in pdlang and 1 ms in Pd; a period <= 0 is one
   sample in pdlang and 1 ms in Pd (`metro_ft1`). FM II's sequencer runs on a bare `metro`, so pdlang plays nothing.
3. **`pipe` pending bound (B77 / B105).** Once FM II's clock is 1 ms, the run-time queue cannot prove <= 8 pending
   messages on swinger4's `pipe 0` and refuses the patch.
4. **`timer` has block resolution (new).** hvcc's timer.pd reads the block time; Pd's reads the logical time of the
   clock. FM II's phoreo divides a measured interval into repeats, so its notes drift (32 vs 36 samples).
5. **iemgui init (new).** A slider (likely any iemgui) with the init flag outputs its saved value at load in Pd;
   pdlang drops it. In `pingpong2vdhp~` (FM II) this sets the dry gain (0.651 in Pd, 1.0 in pdlang).
6. **Control `line` precision (new; past 1 s only).** pdlang's `line` adds a float slope per grain (hvcc's line.pd);
   Pd computes each value in double from the start. FM III feeds it x 300 into an FM ratio, where 1-ulp steps
   become phase drift after ~1.3 s. random_source's 1 ms noise control into FM depth adds a smaller drift
   (lop~ / hip~ are 118-119 dB vs libpd, not bit-exact; not pinned).
7. **Unknown:** FM I diverges after 2.0 s (not pinned); FM II's residual near 90 dB after causes 1-5 are worked
   around.

## Proposed fixes (one engineer task each)

1. Pd's `vd~` in pdlib / pdlang mode: `sigvd_perform` exactly (1.00001 clamp, `x_zerodel` from Pd's DSP sort order of
   the `vd~` against its `delwrite~`, the `fn` offset, 4-point interpolation), on every path including abstractions
   and feedback. Gate: probes `v1`-`v4`, `p1`, `p2`; FM I / III / IV then >= 90 dB at 1 s is the expected result.
2. Pd's `metro` period rule (missing or <= 0 -> 1 ms; `tempo` units if used) in pd modes, hvcc mode unchanged.
   Probe `m1`.
3. Pd's `timer`: elapsed logical time of the triggering clock (sub-block), in pd modes. Probe `t1`.
4. iemgui init: emit the saved value of `hsl` / `vsl` (and check `tgl`, `nbx`, `hradio`, `vradio`) at load, in Pd's
   load order (before `[loadbang]`s of the same canvas). Probe `h1`.
5. The `pipe` bound for FM II's swinger4 (a `pipe 0` behind a 1 ms metro): prove it or lift the 8-slot limit in pd
   modes (B77). Then re-measure FM II end to end.
6. Pd's control `line` arithmetic (double, from the segment start) in pd modes, then re-measure FM I / III over
   4 s and pin what is left (I after 2.0 s, the one-pole kernel rounding).

Order: 1 first (largest, unblocks three patches); 2-5 together unblock FM II (2 and 3 are small, 4 and 5 medium);
6 only matters for renders past 1 s.
