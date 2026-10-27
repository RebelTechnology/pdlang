# pdlang — Benchmark (cycles/sample, native) — cycle 5 baseline

> **Measurement before optimization (Plan R9, D17).** This cycle built a
> reproducible instrument and took the FIRST honest baseline. It makes **no
> "faster/slower" claim** — that is a cycle-6+ conclusion (charter G4) this
> instrument will adjudicate. The numbers below are raw instrumentation output.

## What it measures

`ci/run.sh bench` times the **steady-state render loop** of `test-osc.pd`
(`osc~ -> dac~`) on both engines and reports **ns/sample** and **reference-TSC
cycles/sample**, each as **median + min + spread** over N timed reps:

- **pdlang** — one call to `pdlang_render(buf, sr, bs, nblk)`, the real LLVM-IR
  hot loop emitted by `pdlang render-emit` (`harness/pdlang_render.o`). This is
  the SAME object `ci/run.sh`'s native parity candidate links.
- **hvcc** — `hv_heavy_new(sr)` once, then `hv_processInline(ctx, NULL, out, bs)`
  called `numBlocks` times: exactly what `harness/render_driver.c` does for the
  parity oracle, so we time the SAME hvcc renderer that G1 parity is proven
  against.

Driver: `harness/bench_driver.c` (links both engines, times both). Runner:
`harness/bench.sh` (self-contained). Geometry self-check: `harness/bench_shim.c`.

## What it excludes (steady-state only)

- **Setup/alloc/first-touch** are excluded: buffers are allocated, the hvcc
  context is created, and a **warmup** of discarded reps runs before timing, so
  cold caches / branch-predictor training / first-touch page faults do not enter
  the measurement.
- Only the render call(s) are bracketed by the clock — not file I/O, not argv
  parsing, not context construction/teardown.

## Equal-work guard (Plan R5 / C1)

Before any timing the driver asserts **both engines render exactly the same
work**: `sr=48000, bs=480, nblk=100, 2ch => 96000 samples / 384000 bytes`. It
queries the hvcc context's channel count, compares it to pdlang's stereo
contract, and **aborts with a non-zero exit** (emitting NO number) on any
mismatch. `bench.sh` additionally runs `bench_shim` first to confirm the pdlang
side renders the pinned 96000/384000 geometry. A ratio is never reported on
mismatched work.

## Clock / cycle method (stated so the number is justifiable — C6)

- **Primary clock: `CLOCK_MONOTONIC`** (`clock_gettime`) → **ns/sample**. This is
  the unambiguous wall-time number and the one we trust most.
- **Cycle counter: `rdtscp` bracketed by `lfence`.** `rdtscp` itself waits for
  all prior instructions to retire; the surrounding `lfence`s stop later
  instructions from moving across the stop read. This host (AMD EPYC 9R14)
  exposes `constant_tsc` + `nonstop_tsc` (**invariant TSC**), so the TSC is a
  **fixed-rate reference clock, NOT guaranteed to equal retired core clock
  cycles** under frequency scaling. We therefore label the counter result
  **"reference-TSC cycles/sample"** and print the measured TSC rate (GHz),
  derived against `CLOCK_MONOTONIC` in the same run, so ns and TSC cross-check.
  We do **not** claim retired-uop core cycles.
- **N + warmup + spread:** `ci/run.sh bench` runs `warmup=50` discarded then
  `reps=200` timed (override with `BENCH_WARMUP` / `BENCH_REPS`; the driver
  enforces reps ≥ 10). We report **median + min + spread**, never a single shot.

## Reproduce

From a FRESH shell with nothing exported (it sets its own env):

```bash
ci/run.sh bench
```

or directly (same env), with custom warmup/reps:

```bash
harness/bench.sh 50 200
```

Exit 0 on a clean run; non-zero **only** on a harness error (build/link/geometry/
hvcc failure). A measurement is a number, not a pass/fail this cycle.

## Cycle-5 baseline numbers

Captured in `harness/evidence/bench-cycle5-native.txt` (N=200, warmup=50,
measured TSC rate 2.60 GHz). On `test-osc.pd`, native:

| engine | ns/sample (median) | ns/sample (min) | ns/sample (spread) | ref-TSC cyc/sample (median) |
|---|---|---|---|---|
| pdlang | 1.0057 | 1.0041 | 0.1278 | 2.6131 |
| hvcc   | 6.1367 | 6.0106 | 0.3955 | 15.9538 |

ratio pdlang/hvcc ≈ **0.164** (median ns/sample and median ref-TSC cyc/sample).

> **This is a BASELINE, not a perf claim.** The raw numbers are recorded as
> measured; whether pdlang is "faster" (G4) is left to the judge / cycle 6. The
> single-build osc~ slice is deterministic (native parity is inf dB), but a
> perf verdict needs the cross-category benchmark G4 defines, not one patch.

## Candidate cycle-6 optimization levers (SHORT, NON-binding, parity-gated)

Grounded in `../owl-hvcc-migration/analysis/PERFORMANCE-OPPORTUNITIES.md`. **None
implemented this cycle.** Every lever is **opt-in per kernel (C2)** and MUST
re-pass `ci/run.sh full` (G1 parity) in the same cycle it lands — a perf change
that moves the osc~ output out of hvcc's SNR cluster is rejected.

1. **Per-kernel fast-math on the polynomial sine** (`reassoc`/`contract` on the
   5th-order poly + phasor only, not global `-ffast-math`). Cheapest first step;
   re-check parity — FP is NOT preserved by `reassoc`, so it must still cluster
   (C2/G1).
2. **Vectorize the block loop** (SLP / loop vectorizer; let the target pick
   AVX2/AVX-512 width instead of a frozen macro width). Mostly closes an existing
   gap on pointwise math. Parity-gated (C2/G1).
3. **Fuse phasor + polynomial** into one inlined IR region (kill intermediate
   stores; let GVN/LICM hoist). Biggest on longer signal chains; modest on this
   2-op slice. Parity-gated (C2/G1).
4. *(Later / embedded)* **Vectorized transcendentals** (SLEEF/libmvec as bitcode)
   — the real 2–4× lever on `cos~`/`exp~`/`tanh~`-heavy patches, but osc~ here is
   a polynomial, not a libm call, so it is a Phase-3 breadth lever, not a cycle-6
   osc~ lever.

> Priority for cycle 6 (if the judge opens an optimization cycle): **(1) then (2)**
> on the osc~ slice, each parity-re-checked. Fusion (3) yields little on a 2-op
> slice and is better demonstrated once the chain is longer. (4) waits for
> transcendental-heavy objects (Phase 3).
