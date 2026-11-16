# FascinationMachine I-IV in `libpd` mode vs the libpd library: causes and fix order

Cycle 116 diagnosis (w2-fmpd) at master 656fd7de; evidence, commands and Pd 0.56-5 source lines:
`35ea9b65:harness/evidence/fmpd-cycle116/RESULTS.md`. Bench (1 s): I / II / III / IV = 6.0 / 0.0 / 22.0 / 15.0 dB. The four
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
   messages on swinger4's `pipe 0` and refuses the patch. **Fixed in cycle 125** (w2-pipebound,
   DESIGN-control-runtime section 46): pd modes size each pool to its proven bound (3 and 14 here); Pd holds at
   most 4 (measured).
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

1. Pd's `vd~` in libpd / pdlang mode: `sigvd_perform` exactly (1.00001 clamp, `x_zerodel` from Pd's DSP sort order of
   the `vd~` against its `delwrite~`, the `fn` offset, 4-point interpolation), on every path including abstractions
   and feedback. Gate: probes `v1`-`v4`, `p1`, `p2`; FM I / III / IV then >= 90 dB at 1 s is the expected result.
2. Pd's `metro` period rule (missing or <= 0 -> 1 ms; `tempo` units if used) in pd modes, hvcc mode unchanged.
   Probe `m1`.
3. Pd's `timer`: elapsed logical time of the triggering clock (sub-block), in pd modes. Probe `t1`.
4. iemgui init: emit the saved value of `hsl` / `vsl` (and check `tgl`, `nbx`, `hradio`, `vradio`) at load, in Pd's
   load order (before `[loadbang]`s of the same canvas). Probe `h1`.
5. The `pipe` bound for FM II's swinger4 (a `pipe 0` behind a 1 ms metro): prove it or lift the 8-slot limit in pd
   modes (B77). Then re-measure FM II end to end. Done in cycle 125 (below).
6. Pd's control `line` arithmetic (double, from the segment start) in pd modes, then re-measure FM I / III over
   4 s and pin what is left (I after 2.0 s, the one-pole kernel rounding). Done in cycle 137 (below).

Order: 1 first (largest, unblocks three patches); 2-5 together unblock FM II (2 and 3 are small, 4 and 5 medium);
6 only matters for renders past 1 s.

## FascinationMachine II end to end (cycle 125)

Measured at cycle125/w2-pipebound (master 83be8a6a + the pipe bound); evidence and commands:
`35ea9b65:harness/evidence/pipebound-cycle125/RESULTS.md`. FM II now compiles in libpd and pdlang mode.

- **libpd mode:** 94.26 / 94.20 dB at 1 s, 81.58 / 81.53 dB at 4 s (bench, no host events). With host Tempo
  events that make the pipes hold messages (4 s): 65.0 dB (Tempo 0) and 64.0 dB (cycle 78's adversarial
  schedule). The pipe is not the gap: the swinger4 pipes' in / out print trace equals Pd's line for line in all
  cases. The first difference is at sample 111 (2.3 ms, |d| > 1e-7; > 1e-5 at 362 ms; never > 1e-3), and the
  SNR falls smoothly (105 dB in the first 0.25 s, 77 dB at 4 s): the shape of a precision drift, not of an event.
- **Next cause (not pinned):** a drift that grows with time, most likely in fmperc~'s FM pair (an `osc~` into
  `*~` x 5000 into the carrier `osc~`, with `line~` envelopes), where a small phase error grows with the modulation
  index; FM I and IV show a similar ~100 dB at 1 s. Candidates from the causes above: the one-pole kernel rounding
  and the control `line` arithmetic (cause 6) feed it. Pin it with a probe of fmperc~ alone.
- **pdlang mode:** 1.13 / 1.37 dB at 1 and 4 s: pdlang mode renders silence for the first 64 samples where Pd
  starts at sample 0, and stays apart. The same numbers come from master with both swinger4s replaced by `spigot 1`
  (no `pipe`), so it is not this change; the probable cause is the `sample-clock` deviation (open with the operator,
  E2), which delivers FM II's 1 ms clock at its own sample. Not pinned.

### Cycle 126: both gaps pinned (w2-fm2diag)

Measured at master 86bfa228; evidence and commands: `35ea9b65:harness/evidence/fm2diag-cycle126/RESULTS.md`.

- **libpd mode: fmperc~'s modulator `osc~`.** One fmperc~ per channel under FM II's own triggers is the same gap
  (92.88 / 93.94 dB at 1 s, 81.13 / 82.06 at 4 s); a stand-alone fmperc~ with notes >= 48 is not (113 dB, no
  drift). Inside fmperc~ the note, both `line~` envelopes and the noise click are inf; the first differing object
  is the modulator `osc~` (about 16 Hz: FM II's notes are near MIDI 0), 92.87 / 93.76 dB. Two causes:
  (A) `mtof` is hvcc's `440 * pow(2, (m - 69) / 12)` in float (`src/control/expand.rs`), 1 ulp from Pd's
  `8.17579891564 * exp(0.0577622650 * m)` in double (the reference libpd.a's `mtof`); (B) the run-time queue's
  `osc~` step keeps the init frequency's low 11 bits (`src/lower/queue_gen.rs`, `freq_to_inc_pd_osc`), cycle 126
  w1-pdoscmsg's task. A `sig~` before the `osc~` (Pd's output unchanged, byte-identical) gives B's fix: FM II
  109.09 / 109.00 dB at 1 s, 96.62 / 96.51 at 4 s; with `mtof` equalised as well, 136.84 / 142.82 dB at 4 s, flat,
  the modulator inf. The flat rest (137-147 dB) is in the carrier path and not pinned.
- **pdlang mode: `sample-clock`, and `line~` rule L under it.** The first fmperc~ note is an in-patch clock message
  at sample 48 (logical 1 ms). Pd lets it move audio from sample 0 (tick-start delivery); pdlang mode delivers it at
  48 (`emit_queue_delivery_pd`, `src/lower/queue_init.rs`: the carrier's Hz and phase change at 48), but the
  envelope `line~` starts at the next tick start, 64 (rule L, `emit_pd_line_sample`, `src/lower/rt.rs`), so the
  first block is silent. Not a host message and not a one-block delivery delay. Master with `sample-clock` removed
  is libpd mode to the printed digit (94.26 / 94.20 dB at 1 s); with `osc-1word` removed it is unchanged (1.13 /
  1.37). `osc-1word` costs nothing today (the queue-driven `osc~` already drops the same bits) but will once B is
  fixed: with `mtof` equalised, the 1-word step gives 92.07 / 91.99 dB at 1 s and 79.32 / 79.26 at 4 s.

Proposed fixes (one engineer task each; files in RESULTS.md section 3): A, Pd's `mtof` (and a check of `ftom`,
`dbtopow`, `dbtorms`, `powtodb`, `rmstodb`) in libpd / pdlang mode; B, w1-pdoscmsg (this cycle); C, only on the
operator's answer to E2, a pdlang-mode `line~` that starts at its message's own sample; D, after B, list FM II under
`osc-1word` in `docs/DESIGN-compat.md` with its measured numbers. Order: B, A, then D; C if asked.

## FascinationMachine V

Cycle 118 diagnosis (w3-fmv) at master f61fa87e, and at master + Pd's `metro` / `timer` (cycle117/w2-pdmetro with
its queue-timer patch); evidence and commands: `35ea9b65:harness/evidence/fmv-cycle118/RESULTS.md`. Bench (1 s):
11.44 / 11.19 dB in libpd and pdlang mode, 4.94 / 4.76 dB at 4 s, the same on both builds. The whole gap is in
birds.pd's outer `vcf~ 1 1` (q 0.1 by loadbang, centre `sqrt~` * 1000), whose inputs are bit-exact or ~87 dB.

### Causes, by cost

1. **`vcf~` keeps hvcc's centre clamp (new).** hvcc's vcf~.pd clamps the normalised centre to >= 1e-05; Pd's
   `sigvcf_perform` clamps only below 0, so at 0 Hz `r = 1`, `1 - r = 0`: the input stops entering and the
   state is held. pdlang leaks the input in (`1 - r = 1e-04` at q 0.1) and decays the state. FM V's outer vcf~
   is at 0 Hz for 89% of the bench second. Evidence: variant `vclamp` (the clamp given to both renders):
   11.2 -> 68.5 dB; probes `c2_vcf_zero` (Pd 0, pdlang not), `c3_vcf_ramp0` (25.0 dB).
2. **`vcf~` kernel arithmetic (new).** Pd takes the pole's cos / sin from its 2048-point cosine table (linear
   interpolation; sin a quarter turn back), `isr = 6.28318f / sr`; pdlang (hvcc) uses libm `cosf`,
   `sqrt(1 - c*c)` and 6.28319. Near 0 Hz with a low q this is the 66-68 dB residue (`vclamp+tw_noq` 66.3 dB:
   the outer vcf~ alone with exact inputs; probe `c6_vcf_ramp_lo` 77.4 / 29.7 dB); in tweetypie's two vcf~s
   (q 2..22) it gives the ~85 dB error of the outer vcf~'s input (`tw_vcfa`).
3. **Unknown:** what is left once Pd's vcf~ is used exactly (needs the fix to measure). Not causes (measured): the
   ignored `line~ -> delread~` edge Pd reports in pingpong5~ (pdlang drops it too; pingpong5~ adds no gap),
   `metro` / `timer`, `random`, `hsl` init.

### Proposed fixes (one engineer task each)

1. Pd's `vcf~` in libpd / pdlang mode: `sigvcf_perform` exactly (`cf < 0 -> 0`, no 1e-05 clamp,
   `r = qinv > 0 ? max(0, 1 - cf * qinv) : 0`, coefr / coefi from Pd's cosine table `PD_COSTAB` with its
   interpolation, `isr = 6.28318f / sr`, `ampcorrect = 2 - 2 / (q + 2)`, `sigvcf_ft1`'s q clamp to [0, 1e19],
   PD_BIGORSMALL flush of the state per block), hvcc mode unchanged (C3). Files likely touched:
   `src/lower/resolve.rs` (`"vcf~"` arm), `src/lower/build.rs` (`FilterKind::Vcf`), `src/lower/eval.rs`,
   `src/lower/kernels.rs`, `src/control/params.rs` (`vcf_q_values`), `docs/STATUS.md`. Gate: probes
   `c1`-`c4`, `c6` >= 120 dB or inf; FM V >= 90 dB at 1 s is the expected result (causes 1 and 2 are both in
   this one kernel). If `pdlang` mode later wants hvcc's libm kernel as a faster deviation, it needs its own
   `docs/DESIGN-compat.md` row; cause 1 alone already costs 57 dB, so it cannot be a deviation.
2. Re-measure FM V at 1 s and 4 s after fix 1 and pin any residue (cause 3).

Order: 1, then 2. FM V needs nothing from the FM I-IV fixes above (its `metro` has an argument and it has no
`vd~`, `timer` or `pipe`).

### Cycle 120: fix 1 done, re-measured (w1-pdvcf)

Fix 1 and 2 done in cycle 120 (evidence and commands: `35ea9b65:harness/evidence/pdvcf-cycle120/RESULTS.md`). `vcf~` in
libpd / pdlang mode is Pd's `sigvcf_perform` as the reference libpd.a computes it: libpd's Makefile builds Pd
with gcc `-O3 -ffast-math`, which reorders `ampcorrect * oneminusr * f1` to `(f1 * ampcorrect) * oneminusr`,
turns both clamps into `maxss` and splits a q <= 0 loop off (`out1 = in * ampcorrect`, `out2 = 0`); the
source order alone left 125-146 dB. Probes `c1`-`c4`, `c6` and the four new ones: inf in both modes.

FM V vs the libpd library (dB, ch0 / ch1; was 11.44 / 11.19 at 1 s):

| mode | 1 s | 4 s |
|---|---|---|
| libpd | 124.77 / 130.63 | 126.09 / 131.94 |
| pdlang | 122.41 / 124.56 | 123.64 / 125.79 |

Residue (cause 3), located at 1 s in libpd mode (`35ea9b65:harness/evidence/fmv-cycle118/run.sh` variants): it is NOT in
any `vcf~`. Outer vcf~ input `t_vcfin` 118.51 dB, the same with tweetypie's two vcf~s bypassed (`t_vcfin+tw_noq`
118.63) and with only the first (`t_vcfin+tw_vcfa` 118.64); its output `t_vcfout` 124.77 dB = the bench. It is
in the `line~` ramps that drive tweetypie: tap `t_line1` (birds.pd's top-level `line~`, node 1, after
`[$1 300(`) 143.74 / 149.91 dB, first |d| > 1e-3 at sample 10692; taps `t_in0`, `t_in1`, `t_in3`-`t_in5`,
`t_line45` 136-144 dB; `t_in2` (no line~) inf. Master c961f6a3 gives the same numbers (`t_line1`,
`t_vcfin+tw_ring`, `t_vcfin+tw_noq`), so it predates this fix; cycle 118 measured these taps inf at f61fa87e,
before Pd's `metro` (cycle 118 w1-pdmetro) merged, so the messages into those `line~`s are the next place to
look (not measured here). pdlang mode's extra 2-6 dB is osc-1word (tweetypie's osc~s; not measured here).

## Cycle 137: cause 6 fixed (w1-pdline)

Proposed fix 6 is built: in libpd and pdlang mode a control `line` is Pd's object (`src/control/pdctlline.rs`, the
`__pd_line` queue primitive and a `__delay` clock); hvcc mode keeps hvcc's line.pd. Evidence and commands:
`35ea9b65:harness/evidence/pdline-cycle137/RESULTS.md`.

- FascinationMachine III over 2.2 s, both pd modes: **inf at 22.05, 44.1, 48 and 96 kHz** (master: 14.67, 15.66,
  25.23, 18.84 dB). The gate now has a 3 s FM III row (`FascinationMachineIII@3s`, inf in both baselines).
- FascinationMachine I over 3 s (cause 7): inf at 48 and 44.1 kHz in both pd modes, on master and on the branch, so
  the divergence after 2.0 s that cause 7 reports is not seen in today's fmpd.py renders (bench, no host events).
  Not pinned further.
- The driven OWL library rows move up: `Fascination_III` 114.45 dB -> inf and `messydelay` 145.40 -> 195.64 dB in
  both pd modes; in pdlang mode the traces of `_Lich_Dual_sample_and_hold`, `addi_seq` and `FlynnsFrontier` become
  line-exact.
