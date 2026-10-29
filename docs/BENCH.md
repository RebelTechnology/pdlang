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
  hot loop emitted by `pdlang render-emit-mul test-osc.pd` (`harness/pdlang_render.o`; the
  patch-less `render-emit` was deleted in cycle 43, same bytes). This is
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

---

## Cycle 6b — native backend `OptimizationLevel` Default → Aggressive (D24 option c)

> **Honest scope first (C6, R12).** Cycle 6 as originally authored (in-process IR
> `-O2` + per-kernel fast-math via inkwell) is **not implementable on the pinned
> LLVM 11 toolchain** (R12: emit path runs no `PassManager`; the legacy-PM C-API
> is a no-op through llvm-sys-110; `LLVMSetFastMathFlags` landed in LLVM 15). That
> IR-mid-end / fast-math fork is **escalated to the operator as APPROVALS A4** and
> was NOT touched this cycle — no `opt` shell-out, no LLVM bump, no fast-math.
>
> **The IR mid-end is STILL absent.** This cycle changed only the **backend**
> `OptimizationLevel` on the native emit path (`emit_native_object` in
> `Project/src/lib.rs`), which governs SelectionDAG / instruction selection — **not**
> the IR mid-end. So the number below is a **backend-codegen-only observation on
> this one patch and host. It is NOT a G4 verdict** and does not close the
> R9(d)/R12 baseline asymmetry.

**Backend opt level now in force (native emit path):** `OptimizationLevel::Aggressive`
(was `Default`). The wasm/ARM emit path (`emit_object_for_triple`) and the probe
path (`probe_triple`) stay at `Default`.

**The knob is live (not a no-op):** the emitted native render object changes —
Default `2016 bytes` (md5 `aca41851…`) vs Aggressive `2032 bytes` (md5
`db7c07a6…`) — so instruction selection genuinely changed.

**Parity held (G1).** `ci/run.sh full` on the Aggressive tree: **PASS, exit 0** —
native `inf dB` and wasm `inf dB` (threshold 90 dB), `slice0_has_no_fast_math`
(C2 guard) still green. Aggressive did **not** perturb osc~ parity, so the change
is **kept** (not reverted).

**Bench (native, N=200, warmup=50 discarded), Default → Aggressive:**

| engine | opt level | ns/sample (median) | ns/sample (spread) | ref-TSC cyc/sample (median) |
|---|---|---|---|---|
| pdlang | Default    | 1.0003 | 0.1406 | 2.5992 |
| pdlang | Aggressive | 0.9929 / 0.9969 / 0.9972 (3 reps) | 0.13–0.17 | 2.5800 / 2.5903 / 2.5911 |
| hvcc   | (ref -O2)  | 6.1455–6.4313 | 0.48–0.76 | 15.98–16.72 |

**Delta: none measurable.** The apparent pdlang shift (~0.005 ns/sample, ~0.5%)
is **smaller than the per-run intra-sample spread (0.13–0.17 ns)** and inside
run-to-run jitter (hvcc's own median wandered 6.43 → 6.15 the same way). Reported
as **noise, not a speedup**. Full evidence:
`harness/evidence/bench-cycle6b-native.txt`.

> **Not a "faster" claim.** Backend `Aggressive` changed the emitted code and held
> parity, but produced **no measurable ns/sample movement** on the osc~ slice at
> this resolution. The real G4 lever — the IR mid-end `-O2` pipeline — remains
> **A4-blocked**; this cycle only confirms the one in-process knob is exhausted
> without it.

---

## Cycle 7 — bench opt-level methodology, diagnosed and made explicit (A4-independent)

**What this cycle is (and is not).** Cycle 6b exhausted the in-process optimizer
(backend `Aggressive` = noise on osc~), so the real G4 lever — the IR mid-end — is
blocked on operator decision **APPROVALS A4**. Rather than idle, cycle 7 does the
one A4-*independent* half of the R9(d) "debug-vs-`-O2`" cleanup: pin down, with
evidence, the exact build/opt posture of every piece of the native bench, so the
only residual asymmetry is the named, A4-blocked IR mid-end. **No perf claim, no
G4 verdict** (C6). No `opt` shell-out, no LLVM bump, no fast-math (A4-gated).

**Per-piece opt-level posture (read from `ci/run.sh` + `harness/bench.sh`):**

| piece | built by | opt level |
|---|---|---|
| pdlang DSP object `pdlang_render.o` | pdlang's OWN inkwell `TargetMachine.write_to_file`; **no IR mid-end** (`emit_native_object`, `Project/src/lib.rs`) | backend `Aggressive` (native, cycle 6b) |
| hvcc DSP objects (C/C++) | `gcc -c -O2` / `g++ -c -O2` | `-O2` (incl. IR mid-end) |
| bench timing driver `bench_driver.o` → `bench` | `gcc -c -O2 bench_driver.c`, linked `g++ -O2` | `-O2` |
| geometry self-check `bench_shim` | `gcc -O2 bench_shim.c` | `-O2` |
| native parity shim | `gcc -O2 pdlang_render_shim.c` | `-O2` |

**The timing harness is already symmetric.** `harness/bench_driver.c` is a single
`-O2` compilation unit that times BOTH engines in the same binary — pdlang via
`pdlang_render(...)` and hvcc via a per-block `hv_processInline(...)` loop — with
the same `rdtscp`+`CLOCK_MONOTONIC` instrumentation and the same median/spread
code. So loop overhead is identical by construction; **there is no shim/driver
opt-level asymmetry left to align.**

**The "debug" label does NOT concern the DSP kernel — proven.** pdlang's DSP is
LLVM IR emitted by pdlang's own `TargetMachine`, not rustc-compiled code. Emitting
the object from a **debug**-built CLI and a **release**-built CLI yields a
**byte-identical** object (md5 `db7c07a6…` both ways) and byte-identical IR. The
cycle-5 "debug pdlang" label was only ever about the rustc build of the *CLI
wrapper*, which does not affect the measured object. (Evidence commands:
`harness/evidence/method-cycle7-native.txt`.)

**What was aligned:** nothing runnable — everything a worker controls is already
like-for-like. `Project/src/lib.rs` is unchanged; no `ci/run.sh`/`harness/*.sh` edit
was needed (none proposed). The deliverable is the diagnosis above.

**Residual asymmetry (the one named knob):** hvcc's `-O2` runs a full LLVM IR
mid-end pipeline; pdlang's emit path runs **no IR mid-end** (F1/R12). Closing that
is exactly **APPROVALS A4** (`opt -O2` shell-out vs LLVM ≥15 bump), an operator
decision. **So the bench is now like-for-like EXCEPT for that single A4-blocked
knob — and it remains NOT a G4 verdict.**

**Re-measured under the clarified posture** (`ci/run.sh bench`, N=200, warmup=50,
both clocks; `ci/run.sh full` = exit 0, native + wasm `inf dB`, C2 guard 4/4):

| engine | ns/sample (median \| min \| spread) | ref-TSC cyc/sample (median \| spread) |
|---|---|---|
| pdlang | 0.9946 \| 0.9925 \| 0.1081 | 2.5843 \| 0.2809 |
| hvcc   | 6.3564 \| 6.1259 \| 0.7676 | 16.5250 \| 1.9939 |
| ratio pdlang/hvcc | 0.1565 (ns) / 0.1564 (ref-TSC) | |

No runnable change → "before" == "after"; vs the cycle-6b accepted baseline
(0.9916 ns, ratio 0.1605) the ~0.003 ns / 0.004-ratio difference is well inside
the 0.11 intra-run spread and hvcc's own 0.77 drift — **run-to-run jitter, not a
methodology effect.** Carried as-is, no "faster/slower" wording (C6).
