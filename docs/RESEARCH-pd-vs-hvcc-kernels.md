# pd vs hvcc kernels: why vanilla Pd differs (cycle 103, B105 step 1)

Research only; no compiler change. On every row below, hvcc == pdlang (inf dB), so each gap is between
hvcc's kernel (which pdlang copies) and Pd's. Sources: Pd 0.56-5 (pure-data `f009fd8d`, archive sha256
`29ad07f1…` checked), hvcc at `../owl-hvcc-migration/upstream/hvcc/hvcc/` (`generators/ir2c/static/`, abbreviated
`static/`, and `interpreters/pd2hv/libs/pd/`, abbreviated `libs/`). Evidence: `35ea9b65:harness/evidence/pdkernels-cycle103/`
(`RESULTS.md` has the commands). Each cause was confirmed by a standalone C model of both kernels. Where the model
is marked "bit for bit", its output equals the real libpd and hvcc renders sample for sample (inf dB, `models.txt`).

Classes: **A** = a behaviour difference (an hvcc choice, approximation or defect) that B105's pd / hvcc switch must
cover; **B** = float rounding or evaluation order, not a behaviour; **C** = unknown.

## Summary

| measured gap (cycle 102) | cause | status | class |
|---|---|---|---|
| `phasor~ 300` @48 kHz 17.24 dB (138 @44.1 kHz) | the phase step is rounded differently: Pd float32 rounded to nearest, hvcc truncated toward zero | confirmed, bit for bit; sweep 52 / 52 | A |
| `osc~` 66.28-67.99 dB | hvcc's 5th-order polynomial (66.55 dB from a true cosine) vs Pd's 2048-point table (121.3 dB from it) | confirmed (to 0.01 dB) | A |
| `line~` (test-line @44.1 kHz) 80.57 dB | Pd ramps over whole 64-sample blocks (88192 samples), hvcc per sample (88200) | confirmed, bit for bit | A |
| `j17_twolines` ch0 49.32 dB | `delread~ b 19.99` = 959.52 samples: Pd rounds to 960, hvcc truncates to 959 | confirmed (19.98 ms: 66.66 dB) | A |
| `cos~` (k_cos110) 117.42 dB | table vs 9th-order series, plus the phasor's output rounding | confirmed (to 0.01 dB) | A (small) |
| `hip~` (k_hip110) 117.15 dB | only the phasor's output rounding; the filters are bit-identical on the same input | confirmed, bit for bit | B |

Also found: a control message takes effect at Pd's 64-sample tick, not on its exact sample (A, affects every
control-to-signal object). A delay equal to the `delwrite~` length gives zero delay in hvcc and the full delay in
Pd (A, an hvcc defect). The minimum delay differs: Pd 0 or 64 samples, hvcc 1 (A). Not one gap comes from libpd's
build: all models are plain `cc -O2` without `-ffast-math`, and they reproduce libpd (built with `-O3 -ffast-math`)
sample for sample.

## phasor~ (A)

- **Pd** `src/d_osc.c:87-112`: the phase is a double offset by `UNITBIT32` = 3·2^19 (`:16`). At that magnitude a
  double's ULP is 2^-32, so the phase is in effect a 32-bit fixed-point fraction. Each sample adds
  `*in++ * conv` (`:105`), a **float32** product with `conv = 1./sr` stored as a `t_float` (`:116`). The output
  `tf.tf_d - UNITBIT32` (`:106`) is the double fraction **rounded to the nearest** float.
- **hvcc** `static/HvSignalPhasor.c:75`: `step.s = (hv_int32_t)(f*(2^32/r))`, a step **truncated toward zero**,
  added to a `uint32` phase (`HvSignalPhasor.h:133`). The output is the top 23 bits, **truncated**:
  `(phase >> 9) | 0x3F800000` minus 1 (`:131`).
- The judge's hypothesis (Pd's double accumulator vs hvcc's float one) is **not** the cause. Both accumulate on the
  same 2^-32 grid. What differs is the step: at 300 Hz / 48 kHz, Pd adds 26843546 units of 2^-32 and hvcc adds
  26843545, while the exact step is 26843545.6. Three variants isolate this (`phasor_model.c`). With Pd's step,
  hvcc's kernel is 138.15 dB from Pd: that residue is the output rounding (B). With its own step, hvcc's kernel is
  17.24 dB from Pd: that is the step.
- **Which frequencies:** sweep of 26 frequencies (50-2000 Hz) × 48 / 44.1 kHz (`sweep-table.txt`). Model ==
  libpd measurement to 0.01 dB on all 52 rows. 12 rows at 48 kHz and 13 at 44.1 kHz fall below 90 dB, for example
  2000 Hz @48k 8.76 dB, 1000 @48k 11.91, 300 @48k 17.24, 100 @44.1k 21.66, 50 @44.1k 24.75.
  - Rule: let f/sr = p/q in lowest terms. If q fits in the render, the exact sawtooth reaches 1.0 on every q-th
    sample. If Pd's step rounds up and hvcc's truncates down, the two wrap on opposite sides of that sample. That
    is a full-scale error once per q samples, so SNR ≈ 10·log10(q/3): q=160 → 17.3, q=48 → 12.0, q=2205
    (160 Hz @44.1k) → 28.66, all as measured.
  - When both steps truncate the same way (300 Hz @44.1k, 100 Hz @48k), only the output rounding remains (~138 dB).
  - Otherwise the step difference is a slow phase drift: 81-112 dB over 1 s, growing with frequency.
- **libpd mode sketch:** keep a double phase (or a uint32 phase with Pd's step: `nearbyint((float)(f*(float)(1/sr))
  * 2^32)` per sample). Output the phase rounded to nearest float, which can be 1.0f exactly, as Pd does. State:
  8 B instead of 4. Cost: one float multiply and one double add per sample. On Cortex-M4 (no double FPU) use the
  uint32 form. That form is exact when f/sr >= 2^-9; below that, ties may round differently (C, unmeasured).

## osc~ and cos~ (A)

- **Pd** `src/d_osc.c:182-193`: a table of 2048+1 floats `cos(2π i/2048)` (`COSTABLESIZE` `:51`), with exact
  1 / 0 / -1 at the quarter points. `osc~` (`src/d_osc.h:73-129`) keeps a double phase in table units with
  `x_conv = 2048/sr` as a `t_float` (`d_osc.c:254`), so its step is rounded like `phasor~`'s, and reads the table
  with linear interpolation. `cos~` (`d_osc.h:22-71`) uses `(double)(in * 2048.f)`.
- **hvcc** `libs/osc~.pd`: hvcc's phasor, then x = 2π(|p-0.5|-0.25) and
  y = (x - x³·0.166666666666667) + x⁵·0.007833333333333 (a "-5% adjusted" Taylor term, `osc~.pd:19`).
  `libs/cos~.pd`: `wrap~`, the same x with 2π = 6.28319, and a 9th-order series (0.166667, 0.00833333,
  0.000198413, 2.75573e-06).
- Measured against a true cosine (`osc_model.c`): Pd's table is 121.3 dB from it, hvcc's `osc~` polynomial
  66.55 dB, hvcc's `cos~` series 122.6 dB. The model gives `osc~` 440 / 880 / 731 = 66.53 / 66.28 / 66.56 dB vs
  Pd, which are the libpd numbers, and `cos~` 117.42 dB (= k_cos110). With Pd's own phase driving hvcc's polynomial
  the result is still 66.56 dB, so the `osc~` gap is the polynomial alone; the phase is negligible next to it.
- **libpd mode sketch:** Pd's table plus linear interpolation for both objects: 8.2 KB of floats (built at init into
  RAM, or as rodata; on OWL flash it counts against G4's `.text`). Per sample: an index, two loads and one
  multiply-add, about what the polynomial costs. This replaces the polynomial that D-OP1 says to keep. B105 asks for
  exactly that under the pd switch, but the operator should confirm that the hvcc mode keeps the polynomial.

## line~ (A) and message timing (A)

- **Pd** `src/d_ctl.c:92-124`: a new ramp starts at the next DSP block. Its length is
  `nticks = (int)(ms * sr/(1000*64))` whole blocks (`:103`, `x_dspticktomsec` `:193`). It steps
  `x_value += biginc` per block and `inc = biginc/64` inside a block (`:107-115`), then snaps to the target.
- **hvcc** `static/HvSignalLine.c:49,77-79`: `n = hv_millisecondsToSamples(ms)` (truncated,
  `HeavyContext.hpp:39`) and a per-sample slope. `HvSignalLine.h:75-77`: `out = x; x += m`.
- test-line @44.1 kHz: 2000 ms is 1378.125 Pd blocks, so Pd's ramp is 88192 samples and hvcc's 88200. The model
  (`line_model.c`) reproduces both renders bit for bit and gives 80.57 dB. With equal lengths it would give
  83.90 dB: that residue is Pd's per-block restart vs hvcc's per-sample accumulation (B).
- **Message timing** (new probe `k_line48`, the same patch at 48 kHz, 35.20 dB): the `del 750` jump is due at
  sample 36000 (562.5 Pd ticks). Pd applies it at **35968**, the start of the 64-sample tick that holds it; hvcc
  applies it at 36000. All 32 samples with error > 1e-3 are in 35968..35999. This is Pd's scheduler (messages run
  between DSP ticks), not `line~`. Every control-to-signal path (`sig~`, `line~`, frequency and phase inlets) sees
  messages at 64-sample granularity in Pd.
- **libpd mode sketch:** round a message's effect time down to a multiple of 64 samples from time 0 (independent of
  the host block size), and give `line~` Pd's whole-block ramp. No run-time state; a plan-time rule.

## delread~ / delwrite~ (A)

- **Pd** `src/d_delay.c:243-247`: `delsamps = (int)(0.5 + sr_ms * ms) + n - zerodel`, so **round half up**,
  clamped to [n, buffer]. The buffer is `ms·sr·0.001` rounded up to a multiple of 4, plus one block (`:41-44`).
  `zerodel` is 0 or 64 depending on whether the writer was already sorted in the DSP chain (`:284-285`).
- **hvcc** `libs/delread~.pd`: `samples = sr/1000·ms`, `max` with `HV_N_SIMD` (`:46-48`, "add minimum delay of
  HV_N_SIMD"), and `tabhead - samples` into `__tabread~f`. That index is **truncated**:
  `(hv_uint32_t)hv_abs_f(x)`, and a negative index wraps to `size - h` (`static/HvSignalTabread.c:41-44`).
- Delays read off the real renders (`models.txt`, best lag against the same renderer's undelayed `osc~ 3`):

| delread~ ms | Pd | hvcc |
|---|---|---|
| 19 (912.0 samples) | 912 | 912 |
| 19.99 (959.52), either creation order | 960 | 959 |
| 20 = the `delwrite~ b 20` length | 960 | **0** |
| 0, delwrite~ created first | 64 | 1 (pdlang refuses 0 ms) |
| 0, delread~ created first | 0 | 1 (pdlang refuses 0 ms) |

- j17 ch0 is the 959 / 960 case. The same patch with 19.98 ms (959.04 samples: both 959) gives 66.66 dB, the
  `osc~` level (`k_j17_1998`). So the 49.32 dB = the one-sample offset (mostly at the onset) plus the polynomial.
- The full-length row (7.32 dB) is an hvcc defect, which pdlang inherits. Its mechanism (`head - size` wraps to
  `head`) is a hypothesis; the zero delay itself is measured.
- **libpd mode sketch:** round half up; a buffer of round4(len) + 64 so the full length is reachable; a minimum delay
  of 0 or 64 by Pd's DSP order. Which order gives which minimum is measured on two probes only, and the rule is not
  derived (C). No run-time cost beyond up to 68 more floats per line.

## Not covered

- `noise~`: a different generator (cycle 102, -3 dB). A for the switch, not studied here.
- The full j2 chain (`phasor~ → cos~ → hip~`, 111.14 dB) was not modelled as one chain; its two parts were.

## What B105 needs (the A list)

1. `phasor~` (and `osc~`'s phase): Pd's step rounding and output rounding. This is the largest effect: down to
   ~9 dB at common frequencies.
2. `osc~` / `cos~`: Pd's 2048-point table with linear interpolation instead of hvcc's polynomials. Ask the operator
   about D-OP1 for the hvcc mode.
3. Message timing: control messages take effect at 64-sample tick starts. `line~` ramps over whole 64-sample blocks
   from the next tick.
4. `delread~`: round-half-up delays, a full-length delay reachable, Pd's minimum delay (0 / 64). libpd mode should
   also accept 0 ms, which pdlang refuses today.
5. `noise~`: Pd's generator (from cycle 102).

Plan impact: none of the gaps is in libpd's build, so the pd reference stands as built. Item 3 is not a kernel
choice: it is a scheduler rule for the control plan, and the largest structural part of B105.
