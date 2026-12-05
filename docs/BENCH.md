# pdlang — Benchmark (cycles/sample, native) — cycle 5 baseline

> **Measurement before optimization (Plan R9, D17).** This cycle built a
> reproducible instrument and took the FIRST honest baseline. It makes **no
> "faster/slower" claim** — that is a cycle-6+ conclusion (charter G4) this
> instrument will adjudicate. The numbers below are raw instrumentation output.

The bench scripts live in the loop repo, not in this tree: `pdlang-tools/bench/` (`bench_pd.py`, `bench_fm.py`,
`bench_pd_driver.c`, `test_bench_pd.py` and its `README.md`; `../loop/pdlang-tools/bench` beside a session's pdlang
worktree). Every `pdlang-tools/bench/...` path below, and every bare `bench_pd.py` / `bench_fm.py` /
`bench_pd_driver.c`, names that directory; until 8549208c they were `harness/<file>` in this tree
(`git show 8549208c:harness/bench_pd.py`), which is where the commands of the older sections ran them from.
`bash ci/gate.sh bench` runs them with `PDLANG_BENCH_SRC` set to that directory (`ci/README.md` "Inputs"):

    PDLANG_BENCH_SRC="$(realpath ../loop/pdlang-tools/bench)" bash ci/gate.sh bench

## What it measures

This section and the next three describe the first instrument, `harness/bench.sh` with
`harness/bench_driver.c` and `harness/bench_shim.c`, which `ci/run.sh bench` no longer runs (it runs the loop
repo's `pdlang-tools/bench/bench_pd.py` and `bench_fm.py`, below) and which are deleted; they stay readable as
`git show 3539ec72:harness/bench.sh` (and `bench_driver.c`, `bench_shim.c`). It timed the
**steady-state render loop** of `test-osc.pd`
(`osc~ -> dac~`) on both engines and reported **ns/sample** and **reference-TSC
cycles/sample**, each as **median + min + spread** over N timed reps:

- **pdlang** — one call to `pdlang_render(buf, sr, bs, nblk)`, the real LLVM-IR
  hot loop emitted by `pdlang render-emit-mul test-osc.pd` (`harness/pdlang_render.o`; the
  patch-less `render-emit` was deleted in cycle 43, same bytes). This is
  the SAME object `ci/run.sh`'s native parity candidate links.
- **hvcc** — `hv_heavy_new(sr)` once, then `hv_processInline(ctx, NULL, out, bs)`
  called `numBlocks` times: exactly what `harness/render_driver.c` does for the
  parity oracle, so we time the SAME hvcc renderer that G1 parity is proven
  against.

Driver: `bench_driver.c` (linked both engines, timed both). Runner:
`bench.sh` (self-contained). Geometry self-check: `bench_shim.c` (all three at `3539ec72:harness/`).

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
mismatch. `bench.sh` additionally ran `bench_shim` first to confirm the pdlang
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
- **N + warmup + spread:** the instrument ran `warmup=50` discarded then
  `reps=200` timed (override with `BENCH_WARMUP` / `BENCH_REPS`; the driver
  enforces reps ≥ 10). We report **median + min + spread**, never a single shot.

## Reproduce

The instrument ran as `harness/bench.sh 50 200` (warmup, reps) from a worktree of 3539ec72; exit 0 on a
clean run, non-zero **only** on a harness error (build/link/geometry/hvcc failure). Today's
`ci/run.sh bench` runs the loop repo's `pdlang-tools/bench/bench_pd.py` and `bench_fm.py` (the later sections).

## Cycle-5 baseline numbers

Captured in `35ea9b65:harness/evidence/bench-cycle5-native.txt` (N=200, warmup=50,
measured TSC rate 2.60 GHz). On `test-osc.pd`, native:

| engine | ns/sample (median) | ns/sample (min) | ns/sample (spread) | ref-TSC cyc/sample (median) |
|---|---|---|---|---|
| pdlang | 1.0057 | 1.0041 | 0.1278 | 2.6131 |
| hvcc   | 6.1367 | 6.0106 | 0.3955 | 15.9538 |

ratio pdlang/hvcc ≈ **0.164** (median ns/sample and median ref-TSC cyc/sample).

> **This is a BASELINE, not a perf claim.** The raw numbers are recorded as
> measured; whether pdlang is "faster" (G4) is left to the Curator / cycle 6. The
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

> Priority for cycle 6 (if the Curator opens an optimization cycle): **(1) then (2)**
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
> *(2026-11-06: A4 is no longer blocked: LLVM 23.1.4 / inkwell 0.11 run the mid-end in-process. Cycle 113 (B114)
> added it: every emit now runs `default<O2>` first. See "IR mid-end (cycle 113)" below.)*
>
> **The IR mid-end is STILL absent.** This cycle changed only the **backend**
> `OptimizationLevel` on the native emit path (`emit_native_object` in
> `src/lib.rs`), which governs SelectionDAG / instruction selection — **not**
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
`35ea9b65:harness/evidence/bench-cycle6b-native.txt`.

> **Not a "faster" claim.** Backend `Aggressive` changed the emitted code and held
> parity, but produced **no measurable ns/sample movement** on the osc~ slice at
> this resolution. The real G4 lever — the IR mid-end `-O2` pipeline — remained
> **A4-blocked** at the time; this cycle only confirms the one in-process knob is exhausted
> without it. *(Since cycle 113 the mid-end runs: "IR mid-end (cycle 113)" below.)*

---

## Cycle 7 — bench opt-level methodology, diagnosed and made explicit (A4-independent)

**What this cycle is (and is not).** Cycle 6b exhausted the in-process optimizer
(backend `Aggressive` = noise on osc~), so the real G4 lever — the IR mid-end — is
blocked on operator decision **APPROVALS A4**. Rather than idle, cycle 7 does the
one A4-*independent* half of the R9(d) "debug-vs-`-O2`" cleanup: pin down, with
evidence, the exact build/opt posture of every piece of the native bench, so the
only residual asymmetry is the named, A4-blocked IR mid-end. **No perf claim, no
G4 verdict** (C6). No `opt` shell-out, no LLVM bump, no fast-math (A4-gated).

**Per-piece opt-level posture (read from `ci/run.sh` + `bench.sh`, `3539ec72:harness/bench.sh`):**

| piece | built by | opt level |
|---|---|---|
| pdlang DSP object `pdlang_render.o` | pdlang's OWN inkwell `TargetMachine.write_to_file`; **no IR mid-end** (`emit_native_object`, `src/lib.rs`) | backend `Aggressive` (native, cycle 6b) |
| hvcc DSP objects (C/C++) | `gcc -c -O2` / `g++ -c -O2` | `-O2` (incl. IR mid-end) |
| bench timing driver `bench_driver.o` → `bench` | `gcc -c -O2 bench_driver.c`, linked `g++ -O2` | `-O2` |
| geometry self-check `bench_shim` | `gcc -O2 bench_shim.c` | `-O2` |
| native parity shim | `gcc -O2 pdlang_render_shim.c` | `-O2` |

**The timing harness is already symmetric.** `bench_driver.c` (`3539ec72:harness/`) is a single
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
`35ea9b65:harness/evidence/method-cycle7-native.txt`.)

**What was aligned:** nothing runnable — everything a worker controls is already
like-for-like. `src/lib.rs` is unchanged; no `ci/run.sh`/`harness/*.sh` edit
was needed (none proposed). The deliverable is the diagnosis above.

**Residual asymmetry (the one named knob):** hvcc's `-O2` runs a full LLVM IR
mid-end pipeline; pdlang's emit path runs **no IR mid-end** (F1/R12). Closing that
is exactly **APPROVALS A4** (`opt -O2` shell-out vs LLVM ≥15 bump), an operator
decision. *(Operator, 2026-11-06: no longer blocked. The toolchain is now LLVM 23.1.4 with inkwell 0.11, whose
`Module::run_passes` runs the IR mid-end in-process; cycle 113 (B114) added it, see "IR mid-end (cycle 113)"
below.)* **So, until cycle 113, the bench was like-for-like EXCEPT for that single A4-blocked
knob — and it was NOT a G4 verdict.**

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

## libpd-mode columns (cycle 107)

Task 107.3 (B105 (d) and (m), G4): what libpd mode (`-fcompat=libpd`, decision D110) costs before D110 makes it the
default. This is a measurement only (D19: tracked, not blocked). It makes no claim beyond the numbers below (C6).

### Method

`pdlang-tools/bench/bench_pd.py` with one driver, `pdlang-tools/bench/bench_pd_driver.c`, compiled once per engine (`-DBENCH_ENGINE=1|2|3`):

| column | what is timed |
|---|---|
| pdlang-hvcc | `pdlang -c x.pd` (hvcc mode, the default) through the persistent-state ABI (`pdlang_init`, then `pdlang_process`). Noise rows get hvcc's pinned seeds (`--noise-seed=`, hvcc seed 1, as `sweep.py` does). |
| pdlang-pd | `pdlang -c -fcompat=libpd x.pd`, same ABI |
| hvcc-O2 | hvcc's generated C, gcc/g++ `-O2 -DHV_SIMD_NONE` (the parity oracle's flags), `hv_processInline` |
| libpd | vanilla Pd 0.56-5: the static `/opt/libpd/lib/libpd.a`, `libpd_process_float` |

- **Equal geometry.** Every engine renders 64-frame blocks (Pd's tick) at 48 kHz, 750 blocks (48 000 frames) per render, with no input. The driver checks the frame count.
- **Timing.** Setup (context, patch open, buffers) is outside the clock. The first render from a fresh state is written out for the oracle check. Then 2 renders are discarded and 5 are timed one by one with `CLOCK_MONOTONIC`, and the state carries on between renders. The driver reports the minimum.
- **Interleaving.** For each row, 11 rounds each run every column once. A column's number is the minimum over the rounds. Its spread is (max - min) / min of the round minima.
- **ns/sample** means wall ns per output frame (one 48 kHz sample period), for all channels together. The libpd column also de-interleaves libpd's output inside the timed loop: about 128 copies per block, which is small next to these numbers.
- **Oracle check.** Run once per row on the first render: snr(hvcc-O2, pdlang-hvcc) and snr(libpd, pdlang-pd), in dB, worst channel. It is reported, never gated.
- **ARM `.text`.** Bytes from `arm-none-eabi-size -A`, summing every `.text*` section. pdlang uses `pdlang -c --target=thumbv7em-none-eabihf [-fcompat=libpd]` (the patch and pdlang's runtime). hvcc compiles every generated `.c` / `.cpp` with `arm-none-eabi-gcc/g++ -O2 -DHV_SIMD_NONE` and `control_vectors.ARM_FLAGS` (Cortex-M4F, hard float). The table shows hvcc's total, with the patch part (`Heavy_heavy*`) in parentheses. Neither side includes a host main.
- **`rintf` on thumbv7em.** The runner lists the `R_ARM_THM_CALL` relocations per function (`objdump -dr`) of the libpd-mode ARM object and checks for `vrint*` instructions. It also counts newlib's `rintf` in the libm.a the link would use.
- **Host.** A shared 16-core x86-64 dev box, while other loop workers were running. Treat these as informative numbers with that noise included.

### Command

One command from a fresh shell, at the repo root. It re-execs itself in the pinned image through `ci/container.sh` and runs `cargo build`:

```
python3 pdlang-tools/bench/bench_pd.py            # options: --rounds 11 --inner 5 --warmup 2 --nblk 750 --only <row>
```

It wrote `35ea9b65:harness/evidence/pdbench-cycle107/bench_pd.log` (the table below, the failures and the `rintf` lines) and `bench_pd.json` (every round). Run time: 80 s for 18 rows. Since cycle 112 the default `--log` / `--json` are under `35ea9b65:harness/evidence/pdlangbench-cycle112/`, and every pdlang column passes its `-fcompat=` mode explicitly (see the cycle-112 section below).

### Rows

The patch set has 18 rows:

- hvcc's `tests/pd/signal/test-osc.pd`.
- All 10 of hvcc's `tests/pd/speed/*.pd`. None of them takes host input.
- One `harness/corpus.txt` row per libpd-mode kernel: `phasor~` (`verbatim_test-wrap`), `osc~` (`d1_dac2`), `cos~` (`j2_cos_hip`), `noise~` (`verbatim_test-noise`), `delread~` (`p2_tiny`), a static-schedule `del` -> `sig~` (`r4_sig_bp_step`) and a run-time queue `metro` (`r50_07_tabread_in_queue`). The `metro` row is the only `metro` row in `corpus.txt`. Its metro drives a `tabread` -> `print`, not the audio.

`line~` is not in the set as its own row. Rule L lands with w1-linel this cycle, so `line~` rows should be re-run after that merge.

### Results (cycle 107, `cycle107/w3-pdbench` at 451015dc, master's compiler)

| row | kernel | pdlang-hvcc ns/s | pdlang-pd ns/s | hvcc-O2 ns/s | libpd ns/s | pd/hvcc-mode | pdlang-pd/libpd | .text pdlang-hvcc | .text pdlang-pd | .text hvcc (patch) | snr hvcc | snr pd |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| test-osc | hvcc signal test | 2.26 ±0.4% | 4.08 ±0.3% | 10.38 ±0.2% | 6.17 ±3.6% | 1.802 | 0.661 | 328 | 516 | 11016 (1056) | inf | inf |
| speed/test-00-fire | hvcc speed test | FAIL | FAIL | 65.50 ±0.4% | 69.30 ±0.5% | - | - | FAIL | FAIL | 46200 (33196) | - | - |
| speed/test-01-fire | hvcc speed test | FAIL | FAIL | 50.19 ±0.3% | 61.93 ±0.2% | - | - | FAIL | FAIL | 45712 (32920) | - | - |
| speed/test-02-fire | hvcc speed test | FAIL | FAIL | 20.69 ±0.1% | 21.22 ±0.5% | - | - | FAIL | FAIL | 23652 (10796) | - | - |
| speed/test-03-fire | hvcc speed test | 5.48 ±0.3% | 5.53 ±0.2% | 9.56 ±0.1% | 11.56 ±0.7% | 1.010 | 0.478 | 776 | 792 | 16700 (4532) | inf | 65.35 |
| speed/test-10-obj-add | hvcc speed test | 0.81 ±1.2% | 0.81 ±1.2% | 0.87 ±4.2% | 7.50 ±2.8% | 0.999 | 0.109 | 64 | 64 | 10372 (812) | inf | inf |
| speed/test-11-obj-bp | hvcc speed test | 174.21 ±0.7% | 174.28 ±0.2% | 183.11 ±0.3% | 111.35 ±0.7% | 1.000 | 1.565 | 6250 | 6250 | 73804 (62044) | inf | 70.34 |
| speed/test-12-obj-mul | hvcc speed test | 0.81 ±1.0% | 0.82 ±1.0% | 0.88 ±9.0% | 7.50 ±2.9% | 1.001 | 0.109 | 60 | 60 | 10376 (816) | inf | inf |
| speed/test-13-obj-noise | hvcc speed test | 2.50 ±0.5% | 1.08 ±1.0% | 14.35 ±0.3% | 50.52 ±0.4% | 0.434 | 0.021 | 116 | 132 | 29156 (17992) | inf | inf |
| speed/test-14-obj-osc | hvcc speed test | 64.43 ±0.2% | 268.42 ±0.1% | 249.49 ±0.1% | 69.02 ±0.3% | 4.166 | 3.889 | 4118 | 12454 | 15848 (5888) | inf | 206.01 |
| speed/test-15-obj-lop | hvcc speed test | 53.68 ±0.4% | 53.13 ±1.5% | 53.59 ±0.5% | 63.90 ±0.2% | 0.990 | 0.831 | 2658 | 2658 | 39768 (28760) | inf | 89.70 |
| verbatim_test-wrap | phasor~ | 1.08 ±1.3% | 1.09 ±0.6% | 2.37 ±0.9% | 4.88 ±1.0% | 1.001 | 0.223 | 180 | 212 | 10948 (988) | inf | inf |
| d1_dac2 | osc~ | 1.24 ±0.9% | 2.24 ±0.4% | 5.51 ±0.3% | 4.70 ±0.3% | 1.812 | 0.477 | 228 | 332 | 11004 (1044) | inf | inf |
| j2_cos_hip | cos~ | 4.79 ±0.2% | 4.29 ±0.5% | 11.46 ±0.1% | 8.62 ±0.4% | 0.894 | 0.497 | 580 | 624 | 13356 (1948) | inf | inf |
| verbatim_test-noise | noise~ | 2.50 ±0.5% | 1.08 ±1.9% | 2.67 ±3.0% | 4.39 ±1.1% | 0.434 | 0.247 | 116 | 132 | 12452 (1288) | inf | inf |
| p2_tiny | delread~ | 2.84 ±1.2% | 2.99 ±1.1% | 82.59 ±79.7% | 6.59 ±1.0% | 1.050 | 0.453 | 442 | 610 | 16040 (3468) | inf | inf |
| r4_sig_bp_step | static del -> sig~ | 5.01 ±0.2% | 4.91 ±0.4% | 5.58 ±0.6% | 7.18 ±0.8% | 0.980 | 0.684 | 576 | 684 | 15672 (3472) | inf | 102.46 |
| r50_07_tabread_in_queue | queue metro | 1.59 ±0.5% | 2.65 ±0.3% | 6.67 ±0.2% | 15.39 ±2.1% | 1.665 | 0.172 | 1616 | 2226 | 14696 (2372) | inf | inf |

In the ratio columns, pd/hvcc-mode is pdlang-pd / pdlang-hvcc, and pdlang-pd/libpd is pdlang-pd / libpd. A value below 1 means the first is faster.

There was an earlier run at 047a0932, before the `rintf` call-site and `.text`-split reporting was added (`35ea9b65:harness/evidence/pdbench-cycle107/bench_pd.run1.log`). It gave the same ns/sample to within the spreads, with the same 6 pd-slower rows.

**Rows that fail to build.** pdlang refuses `speed/test-00-fire`, `-01-fire` and `-02-fire` in both modes, for native and ARM. hvcc and libpd still run them, and their columns are tabled:

- `test-00-fire`: `` `env~` (node 2097153): control that reads a signal is outside the static loadbang ``
- `test-01-fire`: `` `random` (node 2097153): value computation is not modelled by the static loadbang ``
- `test-02-fire`: `` `moses` (node 24): value computation is not modelled by the static loadbang schedule ``

These are refusals that already exist (control that the static schedule does not model). They are not a libpd-mode issue.

### Readings (measurements only)

- **libpd mode slower than hvcc mode by more than the spread** (pdlang-pd > pdlang-hvcc x (1 + both spreads)), 6 rows:
  - Every row with `osc~`: `test-osc` 1.80x, `speed/test-14-obj-osc` 4.17x, `d1_dac2` 1.81x, `p2_tiny` (`osc~` -> `delread~`) 1.05x, and `r50_07_tabread_in_queue` (`osc~ 440`) 1.67x. The kernel is libpd-mode `osc~`: Pd's 2048-point cosine table and its phase handling, with 4 state words per `osc~` slot (`docs/DESIGN-compat.md`, step 2). This bench does not split the cost between the two.
  - `speed/test-03-fire` (no `osc~`; `noise~`, filters, `clip~`) is 1.010x, just above its 0.3% + 0.2% spread.
  - `cos~` alone (`j2_cos_hip`, `phasor~` -> `cos~`) is 0.89x, so faster in libpd mode. `phasor~`, `delread~` without `osc~`, `del` -> `sig~`, `+~`, `*~`, `lop~` and `bp~` are within the spread. `noise~` is 0.43x (libpd mode faster).
  - On `speed/test-14-obj-osc`, `libpd` mode is also slower than hvcc -O2 (268 vs 249 ns) and than the libpd library (3.89x). hvcc mode is the fastest column there (64 ns).
- **pdlang hvcc mode vs hvcc -O2**: pdlang is at or below hvcc on every row it builds. `speed/test-15-obj-lop` is equal within the spread. `p2_tiny`'s hvcc number has a 79.7% spread and is noisy.
- **pdlang `libpd` mode vs the libpd library**: pdlang-pd is below libpd on 13 of the 15 rows it builds. It is above libpd on `speed/test-11-obj-bp` (1.57x) and `speed/test-14-obj-osc` (3.89x). On `bp~`, hvcc mode costs the same (174 ns), and `docs/DESIGN-compat.md` gives `libpd` mode no `bp~` rule (snr pd 70 dB), so that gap is pdlang's `bp~` against Pd's, not a `libpd`-mode cost.
- **ARM `.text`**: libpd mode is larger than hvcc mode on 11 of the 15 rows that build, and equal on 4 (`+~`, `*~`, `bp~`, `lop~`). The largest difference is `speed/test-14-obj-osc`: 12454 vs 4118 bytes. pdlang's object is smaller than hvcc's total on all 15 rows in both modes. Against hvcc's patch part alone (`Heavy_heavy*`, without hvcc's runtime), it is smaller on 15 of 15 rows in hvcc mode and 14 of 15 in libpd mode. The exception is `speed/test-14-obj-osc` in libpd mode: 12454 B against a 5888 B patch part (15848 B total).
- **`rintf` on thumbv7em (B105 (d))**: it is a **library call**, not an instruction. The libpd-mode objects have no `vrint*` instruction (Cortex-M4's FPv4-SP has none). They call newlib's `rintf`, which is 56 instructions in `thumb/v7e-m+fp/hard/libm.a` (a static count, not cycles). Where the calls are:
  - **With a constant frequency, `rintf` is only in `pdlang_init`:** 1 or 2 call sites on `test-osc`, `d1_dac2`, `j2_cos_hip`, `verbatim_test-wrap` (`phasor~`), `p2_tiny` and `r50_07`.
  - **`speed/test-14-obj-osc` has 50 call sites in `pdlang_process`.** That patch chains `osc~` into `osc~`, so the frequencies are signals.
  - The per-sample cost of those calls on a Cortex-M4 is **not measured**: there is no target hardware or cycle-accurate simulator here.
  - Other helper calls in libpd-mode `pdlang_process`: `fminf` / `fmaxf` (`clip~`, test-03-fire), `floorf` (`wrap~`), and the soft-double `__aeabi_dadd` / `__aeabi_dcmplt` on `r4_sig_bp_step` and `r50_07`. Pd-mode message timing keeps Pd's time in f64 (`docs/DESIGN-pd-ticks.md`, rule X). The hvcc-mode objects of those two rows have no call in `pdlang_process`. (For `r50_07`, the queue's `pdlang_q_t0` calls `fmaxf`.)

### Cycle 108: call-free rounding of libpd mode's phase grids (task 108.3, B105 (d) follow-up)

`llvm.rint.f32` + `fptosi` in libpd mode's `osc~` / `phasor~` steps is replaced by an exact, call-free form (`lrint_f32` and,
for the per-sample `osc~` split, `lrint_small_nonneg_i32` in `crates/pdlang-codegen/src/lower/kernels.rs`), proven equal on every f32
and byte-identical on 180 libpd-mode renders (141 rows). Details, commands and the per-row table: `35ea9b65:harness/evidence/pdcost-cycle108/RESULTS.md`.

```
python3 pdlang-tools/bench/bench_pd.py --bin <master pdlang> --log 35ea9b65:harness/evidence/pdcost-cycle108/bench_master.log --json <json>
python3 pdlang-tools/bench/bench_pd.py --bin <branch pdlang> --log 35ea9b65:harness/evidence/pdcost-cycle108/bench_branch.log --json <json>
```

| row | libpd-mode ns/s master / branch | pd/hvcc-mode | ARM .text pd (object) | `rintf` calls |
|---|---|---|---|---|
| speed/test-14-obj-osc | 268.43 / 273.11 | 4.166 / 4.238 | 12454 / 12770 | 51 / 0 |
| test-osc | 4.08 / 4.08 | 1.802 / 1.801 | 516 / 600 | 2 / 0 |
| d1_dac2 (`osc~`) | 2.24 / 2.24 | 1.812 / 1.812 | 332 / 384 | 1 / 0 |
| verbatim_test-wrap (`phasor~`) | 1.09 / 1.08 | 1.000 / 0.999 | 212 / 264 | 1 / 0 |
| j2_cos_hip (`cos~`) | 4.29 / 4.28 | 0.894 / 0.893 | 624 / 700 | 2 / 0 |

- **thumbv7em:** no libpd-mode object references `rintf` any more, so newlib's 180-byte `rintf` is not linked. Counting it,
  linked libpd-mode size goes down on every row except test-14 (+136 B, +1.1%). The object grows because the init / message-time
  (wide) sites inline the rounding (about 50-80 B each). Cortex-M4 cycles are **not measured** (no hardware).
- **x86-64 native: no gain.** LLVM already folds `fptosi(rint)` into one `vcvtss2si` for the host CPU, so master paid no call.
  The branch's 3-instruction split makes test-14 1.7% slower. hvcc mode is unchanged (IR identical on 2025/2025 emits).
- What is left of libpd mode's `osc~` cost on x86-64 (test-14: 273 vs 64 ns/sample) is not the rounding: it is the 4-word phase
  slot with its block-end rounding, the float split of the step and the 2048-point table read and lerp.

## What libpd mode's `osc~` cost is made of (cycle 109)

Measurement only (no compiler change): five variants of master's libpd-mode `osc~`, each removing or replacing one part, benched
with `pdlang-tools/bench/bench_pd.py` on 4 rows. Details, patches, commands and logs: `35ea9b65:harness/evidence/pdcost-cycle109/RESULTS.md`.

| row | libpd mode (master) | no block-end rounding (v1) | exact i64 split (v3) | 1-word phase + Pd table (v5) | hvcc mode |
|---|---|---|---|---|---|
| speed/test-14-obj-osc ns/sample | 273.16 | 207.60 | 159.21 | 48.44 | 64.43 |
| d1_dac2 ns/sample | 2.24 | 1.50 | 2.24 | 1.10 | 1.24 |
| test-14 thumbv7em `pdlang_process` bytes | 12106 | 9352 | 9130 (50 `__aeabi_f2lz` calls) | 3794 | 3832 |

- The cost is Pd's 43-bit phase (2^-43 cycles): the per-sample float split of the step, the second state word and the
  block-end rounding. Pd's table read and lerp is cheaper than hvcc's polynomial (hvcc's polynomial on pd's phase: 313.52).
- For |f| >= sr/512 Pd's f32 step has no bits below 2^-32 cycles, so a 1-word phase is exact there (v1 and v5 match libpd
  exactly on d1_dac2 and test-osc); test-14's chained oscillators run at |f| <= 1 Hz, where it is not (v5: 98.15 dB).
- Native x86-64 only for ns; Cortex-M cycles are not measured (no hardware). Every libpd-mode object also carries the
  8196-byte cosine table in `.rodata`.

## pdlang-mode columns (cycle 112)

Deliverable D1 (the default becomes `-fcompat=pdlang`): what pdlang mode costs, next to hvcc and libpd mode. This is a
measurement only (D19, K3: libpd / pdlang speed is tracked, never a bar; G4 applies to hvcc mode only). It makes no claim
beyond the numbers below (C6). Evidence: `35ea9b65:harness/evidence/pdlangbench-cycle112/`.

### Method

As in the cycle-107 section, with two changes to `pdlang-tools/bench/bench_pd.py`:

- **Every pdlang column names its mode (D112).** The columns are `pdlang -c -fcompat=hvcc` (pdlang-hvcc, with hvcc's
  pinned noise seeds), `-fcompat=libpd` (pdlang-pd) and `-fcompat=pdlang` (pdlang-pdlang, new), native and
  `--target=thumbv7em-none-eabihf`. `bench.sh` (`3539ec72:harness/bench.sh`) passes `-fcompat=hvcc` to
  `render-emit-mul`. So both benches measure the same thing before and after the default flips. Check: on master
  80c56c5a (default still hvcc), every hvcc-mode object both benches build is byte-identical with and without the pin:
  36 bench_pd.py objects (18 rows x native / thumbv7em; the 3 refused rows refuse with the same error) and bench.sh's
  `.o` and `.ll` (`pin_check.py`, `pin_check.log`).
- **The pdlang-pdlang column** gets the same timing, `.text` and oracle check (snr(libpd, pdlang-pdlang)), plus the
  ratio pdlang/libpd-mode = pdlang-pdlang / pdlang-pd and a "beyond spread" test in both directions.

pdlang mode is today identical to libpd mode (its deviation table is empty while escalation E1 on `osc~` is open). On
the bench's rows the two modes emit **byte-identical objects**: 30 of 30 native and thumbv7em objects that build
(`mode_check.py`, `mode_check.log`). So any difference between the two columns below is run-to-run noise.

### Command

```
python3 pdlang-tools/bench/bench_pd.py --log 35ea9b65:harness/evidence/pdlangbench-cycle112/bench_pd.run<i>.log \
    --json 35ea9b65:harness/evidence/pdlangbench-cycle112/bench_pd.run<i>.json        # i = 1, 2, 3, one after the other
python3 35ea9b65:harness/evidence/pdlangbench-cycle112/spread.py                    # run-to-run spread -> spread.md
```

Defaults: 11 rounds, 5 timed renders, 2 warmup, 750 blocks. Each run took 84 s for 18 rows.

### Rows

The same 18 rows as the cycle-107 section.

### Results (cycle 112, `cycle112/w2-benchpin` at c7bc243b, master 80c56c5a's compiler)

Host: the shared 16-core x86-64 dev box (build-host), in the pinned image `pdlang-ci:c31`, while
other loop workers were running. ns/sample is each column's minimum over the 3 runs (each run's number is its minimum
over 11 rounds); the percentage is the run-to-run spread (max - min) / min of the 3 run numbers. ARM `.text` bytes
were the same in all 3 runs. snr is the oracle check of run 1 (the same in every run).

| row | kernel | pdlang-hvcc | pdlang-pd (libpd mode) | pdlang-pdlang | hvcc-O2 | libpd | pdlang/libpd-mode (runs 1/2/3) | .text hvcc / libpd / pdlang | .text hvcc (patch) | snr hvcc / pd / pdlang |
|---|---|---|---|---|---|---|---|---|---|---|
| test-osc | hvcc signal test | 2.26 (0.2%) | 4.08 (0.0%) | 4.08 (0.0%) | 10.38 (0.1%) | 6.16 (0.2%) | 1.000 / 1.000 / 1.000 | 328 / 600 / 600 | 11016 (1056) | inf / inf / inf |
| speed/test-00-fire | hvcc speed test | FAIL | FAIL | FAIL | 65.58 (0.0%) | 69.32 (0.1%) | - | FAIL | 46200 (33196) | - |
| speed/test-01-fire | hvcc speed test | FAIL | FAIL | FAIL | 50.17 (0.1%) | 61.88 (0.1%) | - | FAIL | 45712 (32920) | - |
| speed/test-02-fire | hvcc speed test | FAIL | FAIL | FAIL | 20.69 (0.0%) | 21.20 (0.0%) | - | FAIL | 23652 (10796) | - |
| speed/test-03-fire | hvcc speed test | 5.48 (0.0%) | 5.53 (0.0%) | 5.53 (0.0%) | 9.55 (0.0%) | 11.56 (0.1%) | 1.000 / 1.000 / 1.000 | 776 / 792 / 792 | 16700 (4532) | inf / 65.35 / 65.35 |
| speed/test-10-obj-add | hvcc speed test | 0.81 (0.2%) | 0.82 (0.0%) | 0.81 (0.1%) | 0.88 (0.3%) | 7.49 (0.2%) | 1.000 / 1.000 / 1.000 | 64 / 64 / 64 | 10372 (812) | inf / inf / inf |
| speed/test-11-obj-bp | hvcc speed test | 174.15 (0.0%) | 174.22 (0.0%) | 174.22 (0.1%) | 182.94 (0.1%) | 111.18 (0.2%) | 1.000 / 1.001 / 1.000 | 6250 / 6250 / 6250 | 73804 (62044) | inf / 70.34 / 70.34 |
| speed/test-12-obj-mul | hvcc speed test | 0.81 (0.1%) | 0.81 (0.0%) | 0.82 (0.1%) | 0.87 (0.9%) | 7.49 (0.1%) | 1.000 / 1.001 / 1.001 | 60 / 60 / 60 | 10376 (816) | inf / inf / inf |
| speed/test-13-obj-noise | hvcc speed test | 2.48 (0.5%) | 1.08 (0.3%) | 1.08 (0.2%) | 14.35 (0.0%) | 50.51 (0.1%) | 0.997 / 1.002 / 1.000 | 116 / 132 / 132 | 29156 (17992) | inf / inf / inf |
| speed/test-14-obj-osc | hvcc speed test | 64.43 (0.0%) | 273.10 (0.0%) | 273.06 (0.0%) | 249.44 (0.0%) | 68.98 (0.0%) | 1.000 / 1.000 / 1.000 | 4118 / 12770 / 12770 | 15848 (5888) | inf / 206.01 / 206.01 |
| speed/test-15-obj-lop | hvcc speed test | 53.09 (1.0%) | 53.24 (0.9%) | 53.40 (0.3%) | 53.48 (0.1%) | 63.80 (0.1%) | 1.006 / 0.997 / 0.997 | 2658 / 2658 / 2658 | 39768 (28760) | inf / 89.70 / 89.70 |
| verbatim_test-wrap | phasor~ | 1.08 (0.1%) | 1.08 (0.2%) | 1.09 (0.2%) | 2.37 (0.2%) | 4.88 (0.0%) | 1.001 / 1.001 / 1.000 | 180 / 308 / 308 | 10948 (988) | inf / inf / inf |
| d1_dac2 | osc~ | 1.24 (0.2%) | 2.24 (0.1%) | 2.24 (0.1%) | 5.50 (0.1%) | 4.70 (0.1%) | 0.999 / 1.000 / 1.000 | 228 / 384 / 384 | 11004 (1044) | inf / inf / inf |
| j2_cos_hip | cos~ | 4.79 (0.1%) | 4.28 (0.2%) | 4.29 (0.1%) | 11.46 (0.0%) | 8.61 (0.1%) | 1.000 / 1.001 / 1.002 | 580 / 744 / 744 | 13356 (1948) | inf / inf / inf |
| verbatim_test-noise | noise~ | 2.48 (0.3%) | 1.08 (0.3%) | 1.08 (0.2%) | 2.67 (0.7%) | 4.39 (0.2%) | 0.999 / 0.999 / 1.000 | 116 / 132 / 132 | 12452 (1288) | inf / inf / inf |
| p2_tiny | delread~ | 2.84 (0.0%) | 2.99 (0.1%) | 2.99 (0.0%) | 83.01 (1.0%) | 6.58 (0.3%) | 1.000 / 1.000 / 0.999 | 442 / 662 / 662 | 16040 (3468) | inf / inf / inf |
| r4_sig_bp_step | static del -> sig~ | 5.01 (0.0%) | 4.91 (0.1%) | 4.91 (0.1%) | 5.57 (29.1%) | 7.20 (0.1%) | 1.000 / 1.000 / 0.999 | 576 / 684 / 684 | 15672 (3472) | inf / 102.46 / 102.46 |
| r50_07_tabread_in_queue | queue metro | 1.59 (0.1%) | 2.66 (0.0%) | 2.66 (0.2%) | 6.66 (0.2%) | 15.41 (0.8%) | 1.000 / 1.001 / 1.002 | 1616 / 2274 / 2274 | 14696 (2372) | inf / inf / inf |

The 3 FAIL rows are the refusals listed in the cycle-107 section, in all three pdlang modes (native and ARM).

### Readings (measurements only)

- **`pdlang` mode = `libpd` mode, within the run-to-run spread.** pdlang/libpd-mode is 0.997-1.006 on every row in every run.
  `bench_pd.py`'s own test (pdlang-pdlang vs pdlang-pd, beyond both round spreads, either direction) finds 0 rows in
  each of the 3 runs. The largest run-to-run spreads of the pdlang columns are 1.0% (hvcc), 0.9% (libpd) and 0.3%
  (pdlang), all on `speed/test-15-obj-lop`, and that row's ratio moves both ways (1.006, 0.997, 0.997). The thumbv7em
  `.text` of the two modes is equal on all 15 rows that build, and their objects are byte-identical (above), so the
  `.text` columns could not differ.
- **pdlang mode vs hvcc mode** is therefore libpd mode's cost, as measured in cycles 107-109: slower beyond the spread on
  every `osc~` row in all 3 runs (`test-osc`, `speed/test-14-obj-osc`, `d1_dac2`, `p2_tiny`, `r50_07`), and on
  `speed/test-03-fire` (1.01x) in run 1 only; this test compares pdlang-pd with pdlang-hvcc. Worst is `speed/test-14-obj-osc` at 4.24x (273.06 vs 64.43
  ns/sample) with 12770 vs 4118 `.text` bytes.
- **hvcc mode (G4) is unchanged by the pin**: the objects are byte-identical, and pdlang-hvcc's numbers are within the
  spreads of the cycle-107 table (e.g. 2.26 vs 2.26 on `test-osc`, 64.43 vs 64.43 on `speed/test-14-obj-osc`).
- libpd-mode `.text` grew since the cycle-107 table on the `osc~` / `phasor~` / `cos~` rows (e.g. `test-osc` 516 -> 600):
  that is cycle 108's call-free rounding (section above), not this cycle.
- `hvcc-O2` on `r4_sig_bp_step` has a 29.1% run-to-run spread and on `p2_tiny` a large in-run spread, as in cycle 107: those
  hvcc numbers are noisy on this host.
- Not measured: Cortex-M cycles (no hardware), and the numbers after w1-defaultflip merges (this branch is based on master;
  with the pin, the bench's commands do not depend on the default, which is what `pin_check.py` shows).

## IR mid-end (cycle 113)

Backlog B114: every emit now runs an in-process LLVM new-pass-manager pipeline first (`crates/pdlang-codegen/src/midend.rs`), on all three
targets. The driver's `-O1..-O3` and its default (`-O2`, also the `render-emit-*` default) run LLVM 23.1.4's
`default<O1..O3>`, written out, with two changes to every `simplifycfg`: `keep-loops` and `no-speculate-blocks`.
Stock `default<O2>` made the FascinationMachine patches 1.5-2x slower. Bisection (`opt -opt-bisect-limit`) found
both causes in the run-time control queue's scan loop (`pdlang_q_run`). `-O0` runs nothing and emits master's IR
byte for byte. No fast-math flag is added (C4). The code generator's level is unchanged. Evidence, commands and
logs: `35ea9b65:harness/evidence/midend-cycle113/` (`RESULTS.md`). This is a measurement (C6). The audio does not move: every
snr below equals the cycle-112 table's, and the full gate's audio legs hold (RESULTS.md).

### Command

```
python3 pdlang-tools/bench/bench_pd.py --bin <pdlang> --log <log> --json <json>                 # 3 runs per binary
bash ci/container.sh run python3 35ea9b65:harness/evidence/midend-cycle113/bench_fm.py --bin <pdlang> --log <log> --json <json>   # 2 runs
python3 35ea9b65:harness/evidence/midend-cycle113/summarize.py bench_pd 3     # -> bench_pd.summary.md (and bench_fm 2)
```

Before = master fd986d20's compiler, after = `cycle113/w3-midend` at 7be298c7, both release builds, in image
`pdlang-ci:c31` on the shared 16-core x86-64 dev box (AMD EPYC 9R14) while other loop workers were running. Each
cell is the minimum over the runs of each run's number (its minimum over 11 rounds); the percentage is the
run-to-run spread (max - min) / min. thumbv7em `.text` bytes were equal in every run.

### Results: hvcc mode (G4) and libpd mode

| row | pdlang-hvcc before | after | after / before | pdlang-pd before | after | after / before | .text hvcc mode before / after | hvcc .text (patch) | snr hvcc / pd |
|---|---|---|---|---|---|---|---|---|---|
| test-osc | 2.26 (0.0%) | 2.26 (0.0%) | 1.000 | 4.08 (0.0%) | 3.95 (0.0%) | 0.968 | 328 / 664 | 1056 | inf / inf |
| speed/test-03-fire | 5.48 (0.0%) | 5.65 (0.0%) | 1.032 | 5.53 (0.0%) | 5.63 (0.0%) | 1.018 | 776 / 1476 | 4532 | inf / 65.35 |
| speed/test-10-obj-add | 0.82 (0.1%) | 0.12 (0.2%) | 0.151 | 0.82 (0.1%) | 0.12 (0.2%) | 0.152 | 64 / 160 | 812 | inf / inf |
| speed/test-11-obj-bp | 174.23 (0.0%) | 174.22 (0.1%) | 1.000 | 174.11 (0.1%) | 174.27 (0.0%) | 1.001 | 6250 / 5850 | 62044 | inf / 70.34 |
| speed/test-12-obj-mul | 0.81 (0.2%) | 0.12 (0.2%) | 0.151 | 0.81 (0.2%) | 0.12 (0.3%) | 0.152 | 60 / 160 | 816 | inf / inf |
| speed/test-13-obj-noise | 2.49 (0.1%) | 2.48 (2.2%) | 0.996 | 1.08 (0.0%) | 1.08 (0.0%) | 0.998 | 116 / 408 | 17992 | inf / inf |
| speed/test-14-obj-osc | 64.43 (0.0%) | 22.86 (0.0%) | 0.355 | 273.21 (0.0%) | 279.65 (0.0%) | 1.024 | 4118 / 3882 | 5888 | inf / 206.01 |
| speed/test-15-obj-lop | 53.10 (0.9%) | 53.49 (0.2%) | 1.007 | 53.17 (1.0%) | 53.53 (0.1%) | 1.007 | 2658 / 2550 | 28760 | inf / 89.70 |
| verbatim_test-wrap | 1.08 (0.1%) | 0.84 (0.1%) | 0.779 | 1.08 (0.1%) | 0.82 (0.3%) | 0.753 | 180 / 572 | 988 | inf / inf |
| d1_dac2 | 1.24 (0.0%) | 1.13 (0.1%) | 0.916 | 2.24 (0.1%) | 2.28 (0.0%) | 1.016 | 228 / 748 | 1044 | inf / inf |
| j2_cos_hip | 4.79 (0.0%) | 4.78 (0.2%) | 0.998 | 4.28 (0.1%) | 4.75 (0.0%) | 1.108 | 580 / 1088 | 1948 | inf / inf |
| verbatim_test-noise | 2.48 (0.4%) | 2.49 (2.1%) | 1.000 | 1.08 (0.1%) | 1.08 (0.0%) | 0.998 | 116 / 408 | 1288 | inf / inf |
| p2_tiny | 2.84 (0.2%) | 2.81 (0.0%) | 0.989 | 2.99 (0.0%) | 3.02 (0.0%) | 1.008 | 442 / 734 | 3468 | inf / inf |
| r4_sig_bp_step | 5.01 (0.0%) | 4.91 (0.0%) | 0.980 | 4.91 (0.0%) | 4.91 (0.0%) | 1.000 | 576 / 912 | 3472 | inf / 102.46 |
| r50_07_tabread_in_queue | 1.59 (0.1%) | 1.56 (0.2%) | 0.979 | 2.66 (0.1%) | 2.63 (0.2%) | 0.991 | 1616 / 2064 | 2372 | inf / inf |
| FascinationMachineI | 64.19 (0.2%) | 42.14 (0.3%) | 0.657 | 91.53 (0.0%) | 74.14 (0.3%) | 0.810 | 71744 / 52418 | 42304 | inf / 0.46 |
| FascinationMachineII | not measured | | | 117.05 (0.2%) | 111.29 (0.3%) | 0.951 | - | 46804 | - / 0.00 |
| FascinationMachineIII | not measured | | | 105.77 (0.1%) | 84.84 (0.0%) | 0.802 | - | 38800 | - / 18.44 |
| FascinationMachineIV | not measured | | | 101.81 (1.1%) | 82.20 (0.0%) | 0.807 | - | 42528 | - / -4.30 |

pdlang mode (pdlang-pdlang) is within 0.5% of libpd mode on every row, as in cycle 112 (the summaries have it).
Not measured: `speed/test-00/01/02-fire` (bench_pd.py refuses them, backlog B116); FascinationMachineII-IV in hvcc
mode (bench_pd.py's row code gives no `--noise-seed` for their `noise~`: pdlang refuses the build); FascinationMachineV
in any mode (a host-parameter receive the bench's `pdlang -c` refuses); Cortex-M cycles (no hardware).
`bash ci/gate.sh bench` (bench.sh, test-osc only) was not re-run: `test-osc` is bench_pd.py's first row (2.26 before
and after).

### Readings (measurements only)

- **Faster in hvcc mode, beyond the spread:** the `+~` / `*~` rows by 6.8x (vectorised), `speed/test-14-obj-osc`
  2.8x (64.43 -> 22.86, now below hvcc -O2's 249), FascinationMachineI 1.52x (now below hvcc -O2's 68.3),
  `verbatim_test-wrap` 1.28x, `d1_dac2` 1.09x. **Slower beyond the spread:** `speed/test-03-fire` 3.2% (5.48 -> 5.65)
  and `speed/test-15-obj-lop` 0.7% (inside its before-spread of 0.9%). `speed/test-11-obj-bp` (the slowest row) does
  not move: its render loop has the same instructions and llvm-mca cycles at -O0 and -O2 (RESULTS.md).
- **libpd mode:** faster on FascinationMachine I-IV (0.80-0.95x) and `phasor~`; slower beyond the spread on
  `j2_cos_hip` (+10.8%), `speed/test-14-obj-osc` (+2.4%), `test-03` (+1.8%), `d1_dac2` (+1.6%). Not analysed.
- **thumbv7em `.text` (hvcc mode) grows on 13 of 15 rows** (e.g. `test-osc` 328 -> 664): LLVM unrolls the render loop
  on Cortex-M at -O2. It shrinks on the large rows (`test-11` 6250 -> 5850, FascinationMachineI 71744 -> 52418). It stays
  below hvcc's patch `.text` on every speed / kernel row. FascinationMachineI was above hvcc's before (71744 vs 42304)
  and still is (52418).
- Stock `default<O2>` (before the two simplifycfg changes) gave the same speed-row numbers but FascinationMachineI 94.83
  (hvcc mode) and 159-217 ns/sample (libpd mode on I-IV): `bench_*.stock*` in the evidence directory.

## IR mid-end merged (cycle 114)

Backlog B114, merged on `cycle114/w1-midend`: cycle 113's mid-end on master 94cb5acd, which has cycle 113's
`osc~` 1-word deviation in pdlang mode (backlog B117) and its `snapshot~` rule. Before = master 94cb5acd's compiler
(no mid-end), after = `cycle114/w1-midend` at 9d9a5a4d's code (the mid-end at `-O2`, plus the `env~` window-1 fix,
which no bench row uses). Both are release builds, run in image `pdlang-ci:c31` on the shared 16-core x86-64 dev box
while other loop workers were running. Before and after runs alternate. Each cell is the minimum over the runs of each
run's number (its minimum over 11 rounds); the percentage is the run-to-run spread (max - min) / min. thumbv7em `.text`
bytes were equal in every run. This is a measurement (C6). Evidence: `35ea9b65:harness/evidence/midend-cycle114/`
(`bench_{pd,fm}.{before,after}.run<i>.{log,json}`, `bench_pd.summary.md`, `bench_fm.summary.md`).

### Command

```
cargo build --release                                              # in the image, once per tree (master 94cb5acd, this branch)
sh 35ea9b65:harness/evidence/midend-cycle114/bench.sh <before pdlang> <after pdlang>
    # bench_pd.py 3 runs per binary, then 35ea9b65:harness/evidence/midend-cycle113/bench_fm.py 2 runs per binary
python3 35ea9b65:harness/evidence/midend-cycle114/summarize.py bench_pd 3   # -> bench_pd.summary.md
python3 35ea9b65:harness/evidence/midend-cycle114/summarize.py bench_fm 2   # -> bench_fm.summary.md
```

perf is not installed on the host or in the image, so nothing here is a perf profile; cycle 113's llvm-mca and
optimisation-remark analysis of `speed/test-11-obj-bp` (`35ea9b65:harness/evidence/midend-cycle113/RESULTS.md` section 3) still
applies, because that row's numbers do not move.

### Results: ns/sample, all three modes

| row | hvcc before | after | after / before | libpd before | after | after / before | pdlang before | after | after / before | snr after (hvcc / libpd / pdlang) |
|---|---|---|---|---|---|---|---|---|---|---|
| test-osc | 2.26 (0.0%) | 2.26 (0.0%) | 1.000 | 4.08 (0.0%) | 3.95 (0.0%) | 0.968 | 1.77 (0.0%) | 1.64 (0.0%) | 0.926 | inf / inf / inf |
| speed/test-03-fire | 5.48 (0.0%) | 5.65 (0.2%) | 1.031 | 5.53 (0.0%) | 5.64 (0.0%) | 1.019 | 5.53 (0.0%) | 5.64 (0.0%) | 1.019 | inf / 65.35 / 65.35 |
| speed/test-10-obj-add | 0.81 (0.1%) | 0.12 (0.3%) | 0.151 | 0.82 (0.0%) | 0.12 (0.0%) | 0.152 | 0.81 (0.2%) | 0.12 (0.3%) | 0.152 | inf / inf / inf |
| speed/test-11-obj-bp | 174.06 (0.1%) | 174.27 (0.0%) | 1.001 | 174.19 (0.1%) | 174.14 (0.1%) | 1.000 | 174.06 (0.1%) | 174.31 (0.0%) | 1.001 | inf / 70.34 / 70.34 |
| speed/test-12-obj-mul | 0.82 (0.1%) | 0.12 (0.3%) | 0.152 | 0.81 (0.1%) | 0.12 (0.3%) | 0.152 | 0.82 (0.1%) | 0.12 (0.2%) | 0.152 | inf / inf / inf |
| speed/test-13-obj-noise | 2.49 (0.2%) | 2.53 (0.7%) | 1.014 | 1.08 (0.3%) | 1.08 (0.0%) | 0.998 | 1.08 (0.1%) | 1.08 (0.0%) | 0.998 | inf / inf / inf |
| speed/test-14-obj-osc | 64.43 (0.0%) | 22.87 (0.0%) | 0.355 | 273.23 (0.0%) | 279.76 (0.0%) | 1.024 | 113.38 (0.0%) | 112.33 (0.0%) | 0.991 | inf / 206.01 / 98.15 |
| speed/test-15-obj-lop | 53.07 (1.0%) | 53.46 (0.2%) | 1.007 | 53.10 (0.9%) | 53.57 (0.1%) | 1.009 | 53.10 (0.7%) | 53.52 (0.2%) | 1.008 | inf / 89.70 / 89.70 |
| verbatim_test-wrap | 1.08 (0.1%) | 0.84 (0.0%) | 0.779 | 1.09 (0.1%) | 0.82 (0.2%) | 0.753 | 1.09 (0.1%) | 0.82 (0.0%) | 0.755 | inf / inf / inf |
| d1_dac2 | 1.24 (0.0%) | 1.13 (0.1%) | 0.917 | 2.24 (0.1%) | 2.28 (0.1%) | 1.016 | 1.10 (0.0%) | 0.93 (0.0%) | 0.844 | inf / inf / inf |
| j2_cos_hip | 4.79 (0.1%) | 4.79 (0.1%) | 1.000 | 4.28 (0.2%) | 4.75 (0.0%) | 1.110 | 4.15 (0.1%) | 4.32 (0.0%) | 1.040 | inf / inf / inf |
| verbatim_test-noise | 2.47 (0.8%) | 2.50 (1.7%) | 1.011 | 1.08 (0.0%) | 1.08 (0.0%) | 0.997 | 1.08 (0.1%) | 1.08 (0.0%) | 0.997 | inf / inf / inf |
| p2_tiny | 2.84 (0.1%) | 2.81 (0.1%) | 0.989 | 2.99 (0.1%) | 3.02 (0.1%) | 1.008 | 2.87 (0.0%) | 2.88 (0.1%) | 1.002 | inf / inf / inf |
| r4_sig_bp_step | 5.01 (0.1%) | 4.91 (0.0%) | 0.980 | 4.91 (0.0%) | 4.91 (0.0%) | 0.999 | 4.91 (0.1%) | 4.91 (0.0%) | 1.000 | inf / 102.46 / 102.46 |
| r50_07_tabread_in_queue | 1.59 (0.1%) | 1.56 (0.2%) | 0.978 | 2.66 (0.1%) | 2.63 (0.1%) | 0.990 | 1.56 (0.1%) | 1.38 (0.3%) | 0.885 | inf / inf / inf |
| FascinationMachineI | 64.28 (0.4%) | 42.13 (0.1%) | 0.655 | 76.10 (0.1%) | 66.67 (0.0%) | 0.876 | 62.92 (0.1%) | 53.58 (0.4%) | 0.852 | inf / 6.01 / 6.01 |
| FascinationMachineII | not built | | | 102.12 (0.3%) | 109.56 (1.7%) | 1.073 | 89.95 (0.0%) | 85.07 (0.6%) | 0.946 | - / 0.00 / 0.00 |
| FascinationMachineIII | not built | | | 84.17 (0.2%) | 72.38 (0.1%) | 0.860 | 79.48 (0.0%) | 66.99 (0.1%) | 0.843 | - / 21.95 / 21.96 |
| FascinationMachineIV | not built | | | 80.40 (0.5%) | 68.83 (0.1%) | 0.856 | 74.59 (0.0%) | 63.13 (0.2%) | 0.846 | - / 15.03 / 15.03 |

Not measured: `speed/test-00/01/02-fire` (bench_pd.py refuses them, backlog B116); FascinationMachineII-IV in hvcc
mode (the bench's row code passes no `--noise-seed` for their `noise~`, so pdlang refuses the build); FascinationMachineV
in every mode (a host-parameter receive that the bench's `pdlang -c` refuses); Cortex-M cycles (no hardware). The low
FascinationMachine pd-mode snr values against libpd are the patches' known pd-mode gaps, not the mid-end's: they are
the same before and after (`bench_fm.before.run1.json`).

### Results: thumbv7em `.text` bytes, before / after

| row | hvcc | libpd | pdlang |
|---|---|---|---|
| test-osc | 328 / 664 | 600 / 608 | 364 / 1128 |
| speed/test-03-fire | 776 / 1476 | 792 / 1516 | 792 / 1516 |
| speed/test-10-obj-add | 64 / 160 | 64 / 160 | 64 / 160 |
| speed/test-11-obj-bp | 6250 / 5850 | 6250 / 5850 | 6250 / 5850 |
| speed/test-12-obj-mul | 60 / 160 | 60 / 160 | 60 / 160 |
| speed/test-13-obj-noise | 116 / 408 | 132 / 484 | 132 / 484 |
| speed/test-14-obj-osc | 4118 / 3882 | 12770 / 13182 | 6526 / 5790 |
| speed/test-15-obj-lop | 2658 / 2550 | 2658 / 2550 | 2658 / 2550 |
| verbatim_test-wrap | 180 / 572 | 308 / 660 | 308 / 660 |
| d1_dac2 | 228 / 748 | 384 / 700 | 244 / 688 |
| j2_cos_hip | 580 / 1088 | 744 / 1320 | 628 / 1052 |
| verbatim_test-noise | 116 / 408 | 132 / 484 | 132 / 484 |
| p2_tiny | 442 / 734 | 662 / 1082 | 530 / 1198 |
| r4_sig_bp_step | 576 / 912 | 684 / 1112 | 684 / 1112 |
| r50_07_tabread_in_queue | 1616 / 2064 | 2274 / 2950 | 2162 / 2818 |
| FascinationMachineI | 71744 / 52418 | 73628 / 51090 | 72976 / 50306 |
| FascinationMachineII | - | 79956 / 57658 | 79244 / 56722 |
| FascinationMachineIII | - | 72676 / 52978 | 72292 / 52410 |
| FascinationMachineIV | - | 66968 / 48178 | 66520 / 47842 |

### Readings (measurements only)

- **hvcc mode (G4)** matches cycle 113's numbers within the spreads: `+~` / `*~` 6.8x faster, `speed/test-14-obj-osc`
  2.8x, FascinationMachineI 1.53x (64.28 -> 42.13), `verbatim_test-wrap` 1.29x, `d1_dac2` 1.09x. Slower beyond the
  spread: `speed/test-03-fire` 3.1% (5.48 -> 5.65); `speed/test-13-obj-noise` +1.4% and `verbatim_test-noise` +1.1% are
  inside their after-spreads (0.7%, 1.7%) or close to them.
- **libpd mode:** faster on FascinationMachine I, III, IV (0.86-0.88x) and `phasor~` (0.75x). Slower beyond the spread
  on `j2_cos_hip` (+11.0%), FascinationMachineII (+7.3%, after-spread 1.7%), `speed/test-14-obj-osc` (+2.4%),
  `speed/test-03-fire` (+1.9%), `d1_dac2` (+1.6%). Not analysed (backlog B118).
- **pdlang mode** is no longer equal to libpd mode on the `osc~` rows (B117, below). With the mid-end it is faster on
  FascinationMachine I-IV (0.84-0.95x), `d1_dac2` (0.84x), `r50_07` (0.89x), `test-osc` (0.93x) and `phasor~` (0.76x),
  and slower on `j2_cos_hip` (+4.0%) and `speed/test-03-fire` (+1.9%).
- **thumbv7em `.text`** grows on the small rows in every mode (LLVM unrolls the render loop on Cortex-M at -O2) and shrinks
  on the large ones (`speed/test-11`, FascinationMachine I-IV by 27-31%).
- **B117, pdlang-mode `osc~` rows since the cycle-112 table** (both master's compiler, no mid-end; cycle 112's pdlang
  column vs this table's "pdlang before"): `test-osc` 4.08 -> 1.77 ns/sample (`.text` 600 -> 364),
  `speed/test-14-obj-osc` 273.06 -> 113.38 (12770 -> 6526; snr vs libpd 206.01 -> 98.15, the deviation's documented
  cost), `d1_dac2` 2.24 -> 1.10 (384 -> 244), `j2_cos_hip` 4.29 -> 4.15 (744 -> 628), `p2_tiny` 2.99 -> 2.87
  (662 -> 530), `r50_07_tabread_in_queue` 2.66 -> 1.56 (2274 -> 2162). Every other row's pdlang column is within the
  spreads of cycle 112's, with equal `.text`.

## Every row that compiles, FascinationMachine I-V included (cycle 115)

Deliverable D3 (G4: hvcc mode no slower and no larger than hvcc). This section only measures; nothing was
optimised and the compiler is unchanged (C3): the pdlang binary is a release build of master 9fe0eb4e's code. What
changed is the bench (`pdlang-tools/bench/bench_pd.py`, `pdlang-tools/bench/bench_pd_driver.c`, the new `pdlang-tools/bench/bench_fm.py`):

- It builds pdlang with `cargo build --release` unless `--debug` or `--bin` says otherwise, and writes its log and
  json to `$SCRATCH_DIR/bench/` unless `--log` / `--json` name a file.
- hvcc is built with Python's `random` pinned (seed 1) when the patch **or one of its abstractions** has a `noise~`
  or `random`, and the hvcc-mode pdlang column gets the seeds hvcc baked into that same build
  (`param_vectors.hvcc_seeds`: `--noise-seed=` and `--random-seed=`, each position checked against hvcc's C). Until
  cycle 114 only a top-level `noise~` got a seed, so FascinationMachineII-V (whose `noise~` / `random` are in
  abstractions) and `speed/test-00/01/02-fire` (`random`) were refused in hvcc mode for want of a seed, not by the
  compiler. All of them now build in hvcc mode.
- `pdlang-tools/bench/bench_fm.py` runs the same row code on FascinationMachineI..V.pd (`$PDLANG_FM_SRC`). FascinationMachineV's
  host parameters (Birds, Tweetiness, Intensity) are driven by the full gate's event list
  (`harness/testdata/fm8-cycle72/FascinationMachineV.events.txt`, 8 sends over 400 x 512 samples), replayed in every
  render: pdlang through `pdlang_send_message` and hvcc through `hv_sendMessageToReceiverV`, both with the event's
  delay, and libpd through `libpd_float` at the block its delay falls in (libpd has no sub-block delay). The V
  render is 3200 blocks long (the event list), the others 750 (1 s).
- `bash ci/gate.sh bench` runs `bench_pd.py` and then `bench_fm.py` on a release build. It is report-only and fails
  only on a harness error. It no longer runs the first instrument, `bench.sh` (deleted; `git show 3539ec72:harness/bench.sh`).

Setup: image `pdlang-ci:c31`, the shared 16-core x86-64 dev box with other loop workers running. Three runs per
bench, alternating (bench_pd, bench_fm, bench_pd, ...), each with 11 interleaved rounds of 5 timed renders after 2
warm-up renders. Each cell is the minimum over the 3 runs of each run's number (its minimum over the rounds), and the
percentage is the run-to-run spread (max - min) / min. snr is run 1's first render (dB, worst channel): hvcc mode vs
hvcc -O2, `libpd` and `pdlang` mode vs the libpd library. This is a measurement (C6). perf is not installed, so there is no perf
profile and no Cortex-M cycle count (no hardware); `.text` is a static size. Evidence:
`35ea9b65:harness/evidence/bench-cycle115/` (`bench_{pd,fm}.run{1,2,3}.{log,json}`, `summary.md`, `fmv-pdmode-probe.txt`).

### Commands

```
bash ci/container.sh run cargo build --release          # $SCRATCH_DIR/pdlang_cargo_target/release/pdlang
sh 35ea9b65:harness/evidence/bench-cycle115/bench.sh              # bench_pd.py + bench_fm.py, 3 runs each, logs / json there
python3 35ea9b65:harness/evidence/bench-cycle115/summarize.py 3 > 35ea9b65:harness/evidence/bench-cycle115/summary.md
bash ci/gate.sh bench                                     # the same two benches, one run, log / json in scratch
```

### ns/sample, all three modes

| row | pdlang-hvcc | pdlang-libpd | pdlang-pdlang | hvcc -O2 | libpd | snr hvcc / libpd / pdlang |
|---|---|---|---|---|---|---|
| test-osc | 2.26 (0.0%) | 3.95 (0.0%) | 1.65 (0.0%) | 10.39 (0.1%) | 5.62 (0.1%) | inf / inf / inf |
| speed/test-00-fire | 57.66 (0.2%) | refused | refused | 65.27 (0.1%) | 68.91 (0.1%) | inf / - / - |
| speed/test-01-fire | 47.45 (0.3%) | refused | refused | 50.18 (0.1%) | 61.36 (0.1%) | inf / - / - |
| speed/test-02-fire | 9.72 (0.0%) | refused | refused | 20.69 (0.0%) | 20.70 (0.0%) | inf / - / - |
| speed/test-03-fire | 5.65 (0.0%) | 5.64 (0.0%) | 5.63 (0.0%) | 9.56 (0.0%) | 11.04 (0.1%) | inf / 65.35 / 65.35 |
| speed/test-10-obj-add | 0.12 (0.5%) | 0.12 (0.2%) | 0.12 (0.2%) | 0.93 (0.5%) | 6.96 (0.1%) | inf / inf / inf |
| speed/test-11-obj-bp | 174.34 (0.0%) | 174.33 (0.1%) | 174.37 (0.0%) | 183.32 (0.1%) | 110.71 (0.2%) | inf / 70.34 / 70.34 |
| speed/test-12-obj-mul | 0.12 (0.3%) | 0.12 (0.5%) | 0.12 (0.2%) | 0.93 (0.4%) | 6.95 (0.1%) | inf / inf / inf |
| speed/test-13-obj-noise | 2.53 (0.4%) | 1.08 (0.0%) | 1.08 (0.0%) | 14.35 (0.0%) | 49.97 (0.0%) | inf / inf / inf |
| speed/test-14-obj-osc | 22.87 (0.0%) | 279.71 (0.1%) | 112.40 (0.1%) | 249.47 (0.0%) | 68.28 (0.1%) | inf / 206.01 / 98.15 |
| speed/test-15-obj-lop | 53.51 (0.1%) | 53.56 (0.0%) | 53.58 (0.0%) | 53.59 (0.2%) | 63.34 (0.1%) | inf / 89.70 / 89.70 |
| verbatim_test-wrap | 0.84 (0.1%) | 0.82 (0.1%) | 0.82 (0.2%) | 2.37 (0.3%) | 4.33 (0.1%) | inf / inf / inf |
| d1_dac2 | 1.14 (0.0%) | 2.28 (0.1%) | 0.93 (0.0%) | 5.51 (0.1%) | 4.16 (0.1%) | inf / inf / inf |
| j2_cos_hip | 4.78 (0.3%) | 4.75 (0.0%) | 4.30 (0.4%) | 11.46 (2.3%) | 8.10 (0.0%) | inf / inf / inf |
| verbatim_test-noise | 2.52 (0.8%) | 1.08 (0.0%) | 1.08 (0.0%) | 2.69 (0.3%) | 3.85 (0.2%) | inf / inf / inf |
| p2_tiny | 2.81 (0.0%) | 3.02 (0.1%) | 2.88 (0.1%) | 82.61 (0.6%) | 6.04 (0.1%) | inf / inf / inf |
| r4_sig_bp_step | 4.91 (0.0%) | 4.91 (0.0%) | 4.91 (0.0%) | 5.58 (28.7%) | 6.67 (0.2%) | inf / 102.46 / 102.46 |
| r50_07_tabread_in_queue | 1.55 (0.1%) | 2.64 (0.2%) | 1.40 (0.2%) | 6.40 (0.1%) | 15.46 (0.7%) | inf / inf / inf |
| FascinationMachineI | 42.57 (0.1%) | 66.57 (0.1%) | 53.78 (0.2%) | 69.41 (0.1%) | 37.27 (0.5%) | inf / 6.01 / 6.01 |
| FascinationMachineII | 65.00 (2.6%) | 107.08 (1.8%) | 85.40 (0.5%) | 97.78 (2.1%) | 102.03 (0.5%) | inf / 0.00 / 0.00 |
| FascinationMachineIII | 63.14 (0.2%) | 72.10 (0.3%) | 66.82 (0.2%) | 80.77 (0.1%) | 44.39 (0.1%) | inf / 21.95 / 21.96 |
| FascinationMachineIV | 51.48 (0.1%) | 69.00 (0.0%) | 62.87 (0.2%) | 66.51 (0.5%) | 37.46 (0.4%) | inf / 15.03 / 15.03 |
| FascinationMachineV | 57.63 (0.1%) | refused | refused | 87.35 (0.1%) | 40.88 (0.2%) | inf / - / - |

### thumbv7em `.text` bytes

pdlang's columns: the `pdlang -c --target=thumbv7em-none-eabihf` object (patch and pdlang's runtime). hvcc: every
generated file at -O2 (total) and the patch part alone (`Heavy_heavy*`). The pdlang columns were equal in all three
runs; hvcc's `j2_cos_hip` build varied by 4 bytes (13352 / 1944 in run 1, 13356 / 1948 in runs 2 and 3; run 1 shown).

| row | pdlang-hvcc | pdlang-libpd | pdlang-pdlang | hvcc total | hvcc patch |
|---|---|---|---|---|---|
| test-osc | 664 | 608 | 1128 | 11016 | 1056 |
| speed/test-00-fire | 10866 | refused | refused | 46200 | 33196 |
| speed/test-01-fire | 10734 | refused | refused | 45712 | 32920 |
| speed/test-02-fire | 3838 | refused | refused | 23652 | 10796 |
| speed/test-03-fire | 1476 | 1516 | 1516 | 16700 | 4532 |
| speed/test-10-obj-add | 160 | 160 | 160 | 10372 | 812 |
| speed/test-11-obj-bp | 5850 | 5850 | 5850 | 73804 | 62044 |
| speed/test-12-obj-mul | 160 | 160 | 160 | 10376 | 816 |
| speed/test-13-obj-noise | 408 | 484 | 484 | 29156 | 17992 |
| speed/test-14-obj-osc | 3882 | 13182 | 5790 | 15848 | 5888 |
| speed/test-15-obj-lop | 2550 | 2550 | 2550 | 39768 | 28760 |
| verbatim_test-wrap | 572 | 660 | 660 | 10948 | 988 |
| d1_dac2 | 748 | 700 | 688 | 11004 | 1044 |
| j2_cos_hip | 1088 | 1320 | 1052 | 13352 | 1944 |
| verbatim_test-noise | 408 | 484 | 484 | 12452 | 1288 |
| p2_tiny | 734 | 1082 | 1198 | 16040 | 3468 |
| r4_sig_bp_step | 912 | 1112 | 1112 | 15672 | 3472 |
| r50_07_tabread_in_queue | 2064 | 2950 | 2818 | 14696 | 2372 |
| FascinationMachineI | 52418 | 51090 | 50306 | 55844 | 42304 |
| FascinationMachineII | 60306 | 57658 | 56722 | 60468 | 46804 |
| FascinationMachineIII | 60402 | 52978 | 52410 | 52512 | 38800 |
| FascinationMachineIV | 51034 | 48178 | 47842 | 56952 | 42528 |
| FascinationMachineV | 22898 | refused | refused | 44860 | 31124 |

### G4 per row (hvcc mode)

"ns" = pdlang-hvcc ns/sample <= hvcc -O2's; ".text" = pdlang-hvcc `.text` <= hvcc's patch part.

| row | pdlang-hvcc / hvcc -O2 | ns | .text |
|---|---|---|---|
| test-osc | 0.218 | yes | yes |
| speed/test-00-fire | 0.883 | yes | yes |
| speed/test-01-fire | 0.946 | yes | yes |
| speed/test-02-fire | 0.470 | yes | yes |
| speed/test-03-fire | 0.591 | yes | yes |
| speed/test-10-obj-add | 0.134 | yes | yes |
| speed/test-11-obj-bp | 0.951 | yes | yes |
| speed/test-12-obj-mul | 0.134 | yes | yes |
| speed/test-13-obj-noise | 0.176 | yes | yes |
| speed/test-14-obj-osc | 0.092 | yes | yes |
| speed/test-15-obj-lop | 0.998 | yes | yes |
| verbatim_test-wrap | 0.355 | yes | yes |
| d1_dac2 | 0.206 | yes | yes |
| j2_cos_hip | 0.417 | yes | yes |
| verbatim_test-noise | 0.938 | yes | yes |
| p2_tiny | 0.034 | yes | yes |
| r4_sig_bp_step | 0.880 | yes | yes |
| r50_07_tabread_in_queue | 0.243 | yes | yes |
| FascinationMachineI | 0.613 | yes | no (52418 vs 42304, +23.9%) |
| FascinationMachineII | 0.665 | yes | no (60306 vs 46804, +28.8%) |
| FascinationMachineIII | 0.782 | yes | no (60402 vs 38800, +55.7%) |
| FascinationMachineIV | 0.774 | yes | no (51034 vs 42528, +20.0%) |
| FascinationMachineV | 0.660 | yes | yes (22898 vs 31124) |

### Refused rows and their causes

- `speed/test-00-fire`, `-01-fire`, `-02-fire` in libpd and pdlang mode (native and ARM), backlog B116: `env~` (node
  2097153) "control that reads a signal is outside the static loadbang"; `random` (node 2097153) and `moses` (node 24)
  "value computation is not modelled by the static loadbang". hvcc mode builds them (above).
- FascinationMachineV in libpd and pdlang mode (native and ARM): without a seed, the run-time control queue refuses
  its `random` (`@hv __random`, node 5242994, inside `random` node 1048702), reported under the host-parameter refusal
  of `r` node 2. Pd seeds `random` itself, so the bench gives libpd / pdlang mode no seed. Given hvcc's seeds anyway
  (a probe, not a bench column), the next refusal is `delread~` (node 5242914): in libpd / pdlang mode its minimum
  delay follows Pd's DSP sort order, which is modelled only for a patch without sub-patches or abstractions (backlog
  B105 step 4). Both causes are in the compiler's control and lowering code (`crates/pdlang-control/src/control/`, `crates/pdlang-codegen/src/lower/`), not the
  driver, so this cycle does not change them. Probe output: `35ea9b65:harness/evidence/bench-cycle115/fmv-pdmode-probe.txt`.

### Readings (measurements only)

- **hvcc mode (G4):** pdlang-hvcc ns/sample is at most hvcc -O2's on every row, all 18 bench_pd rows and
  FascinationMachine I-V. The closest are `speed/test-15-obj-lop` (0.998, inside both spreads), `speed/test-11-obj-bp`
  (0.951) and `speed/test-01-fire` (0.946). `.text` is at most hvcc's patch part on every row except FascinationMachine
  I-IV, which are 20-56% larger than hvcc's patch part. Against hvcc's total (patch and runtime), FascinationMachine I,
  II and IV are smaller and III is larger (60402 vs 52512). FascinationMachineIII's hvcc-mode object is also larger
  than its libpd-mode one (60402 vs 52978). Not analysed here.
- **New rows since cycle 114:** hvcc mode of `speed/test-00/01/02-fire` and FascinationMachine II-V. These had been
  refused for want of a seed (see above). FascinationMachineV is new in every column that builds.
- **The rest** are within 2.3% of cycle 114's "after" columns, with equal `.text` (the same compiler code). The largest
  moves are FascinationMachineII libpd mode 109.56 -> 107.08 (-2.3%, spreads 1.7% / 1.8%) and FascinationMachineI hvcc
  mode 42.13 -> 42.57 (+1.0%, beyond its 0.1% spread). The hvcc -O2 and libpd
  columns were not in cycle 114's table.
- `r4_sig_bp_step`'s hvcc -O2 column has a 28.7% run-to-run spread (one run was slow on the shared box).

## FascinationMachine `.text`: the queue's searches re-rolled on Cortex-M (cycle 116)

Deliverable D3 (G4). FascinationMachine I-IV were the only rows whose hvcc-mode thumbv7em `.text` was above hvcc's
patch part (cycle 115, above). About half of each object was the run-time control queue's "first free node"
search: `QStmt::Sched` (crates/pdlang-codegen/src/lower/queue_gen.rs) writes it as a straight-line chain of load / compare / select, one
per queue node, and these patches have 8-10 such chains of 323-324 nodes (about 10 Thumb-2 bytes each). Pipeline
settings do not reach the bar: no late unrolling, no vectoriser, lower inline thresholds, `optsize` / `minsize` on
every function, `mergefunc`, LLVM's IR outliner and the machine outliner move FM `.text` by at most 9%. The change:
on 32-bit Arm only, at -O1 and above, the mid-end (crates/pdlang-codegen/src/midend.rs, `midend::plan` / `reroll_searches`) replaces every
such chain of 16 or more elements with a call of a small loop with the same result, and keeps `pdlang_q_run` out of
line, before the unchanged -O2 pipeline. Native and wasm32 run exactly master's mid-end: their `-S -emit-llvm` output
is byte-identical to master's on all 23 rows in all three modes. Analysis, every option tried and the commands:
`35ea9b65:harness/evidence/fmtext-cycle116/RESULTS.md`.

Setup: release builds of master 656fd7de ("before") and of `cycle116/w3-fmtext` ("after"), image `pdlang-ci:c31`,
the shared 16-core x86-64 dev box with other loop workers running. `.text` as in cycle 115 (`arm-none-eabi-size -A`,
every `.text*` section; hvcc's patch part `Heavy_heavy*`). Cortex-M speed is a static estimate: llvm-mca
-mcpu=cortex-m4 on the largest self-looping block of `pdlang_process` / `pdlang_q_run` (no hardware, no perf).
ns/sample is one `bash ci/gate.sh bench` run on the branch (each cell its minimum over 11 rounds; native code is
master's, so it measures the same code as cycle 115).

### Commands

```
bash ci/container.sh run cargo build --release
bash ci/container.sh run python3 35ea9b65:harness/evidence/fmtext-cycle116/ir_same.py $S/pdlang.master $S/pdlang.branch3 $S/irs3
bash ci/container.sh run python3 35ea9b65:harness/evidence/fmtext-cycle116/mca_thumb.py $S/pdlang.master $S/pdlang.branch3 $S/mca3
bash ci/gate.sh bench                      # 35ea9b65:harness/evidence/fmtext-cycle116/bench.gate.log, bench_{pd,fm}.{log,json}
```

### thumbv7em `.text` bytes, before / after

| row | pdlang-hvcc | pdlang-libpd | pdlang-pdlang | hvcc total | hvcc patch |
|---|---|---|---|---|---|
| test-osc | 664 / 664 | 608 / 608 | 1128 / 1128 | 11016 | 1056 |
| speed/test-00-fire | 10866 / 10866 | refused | refused | 46200 | 33196 |
| speed/test-01-fire | 10734 / 10838 | refused | refused | 45712 | 32920 |
| speed/test-02-fire | 3838 / 3838 | refused | refused | 23652 | 10796 |
| speed/test-03-fire | 1476 / 1476 | 1516 / 1516 | 1516 / 1516 | 16700 | 4532 |
| speed/test-10-obj-add | 160 / 160 | 160 / 160 | 160 / 160 | 10372 | 812 |
| speed/test-11-obj-bp | 5850 / 5850 | 5850 / 5850 | 5850 / 5850 | 73804 | 62044 |
| speed/test-12-obj-mul | 160 / 160 | 160 / 160 | 160 / 160 | 10376 | 816 |
| speed/test-13-obj-noise | 408 / 408 | 484 / 484 | 484 / 484 | 29156 | 17992 |
| speed/test-14-obj-osc | 3882 / 3882 | 13182 / 13182 | 5790 / 5790 | 15848 | 5888 |
| speed/test-15-obj-lop | 2550 / 2550 | 2550 / 2550 | 2550 / 2550 | 39768 | 28760 |
| verbatim_test-wrap | 572 / 572 | 660 / 660 | 660 / 660 | 10948 | 988 |
| d1_dac2 | 748 / 748 | 700 / 700 | 688 / 688 | 11004 | 1044 |
| j2_cos_hip | 1088 / 1088 | 1320 / 1320 | 1052 / 1052 | 13352 | 1944 |
| verbatim_test-noise | 408 / 408 | 484 / 484 | 484 / 484 | 12452 | 1288 |
| p2_tiny | 734 / 734 | 1082 / 1082 | 1198 / 1198 | 16040 | 3468 |
| r4_sig_bp_step | 912 / 912 | 1112 / 1112 | 1112 / 1112 | 15672 | 3472 |
| r50_07_tabread_in_queue | 2064 / 2064 | 2950 / 2950 | 2818 / 2818 | 14696 | 2372 |
| FascinationMachineI | 52418 / 27458 | 51090 / 30658 | 50306 / 29826 | 55844 | 42304 |
| FascinationMachineII | 60306 / 28970 | 57658 / 32666 | 56722 / 31762 | 60468 | 46804 |
| FascinationMachineIII | 60402 / 29914 | 52978 / 31994 | 52410 / 31514 | 52512 | 38800 |
| FascinationMachineIV | 51034 / 28162 | 48178 / 33122 | 47842 / 32602 | 56952 | 42528 |
| FascinationMachineV | 22898 / 20362 | refused | refused | 44860 | 31124 |

hvcc's columns are this run's (`bench.gate.log`), equal on every row to cycle 115's run 1.

### G4 per row (hvcc mode, after)

"ns" = pdlang-hvcc ns/sample <= hvcc -O2's; ".text" = pdlang-hvcc `.text` <= hvcc's patch part.

| row | pdlang-hvcc ns | hvcc -O2 ns | ratio | ns | .text (after / hvcc patch) |
|---|---|---|---|---|---|
| test-osc | 2.26 | 10.39 | 0.218 | yes | yes (664 / 1056) |
| speed/test-00-fire | 57.72 | 65.34 | 0.883 | yes | yes (10866 / 33196) |
| speed/test-01-fire | 47.27 | 50.19 | 0.942 | yes | yes (10838 / 32920) |
| speed/test-02-fire | 9.72 | 20.70 | 0.470 | yes | yes (3838 / 10796) |
| speed/test-03-fire | 5.65 | 9.56 | 0.591 | yes | yes (1476 / 4532) |
| speed/test-10-obj-add | 0.12 | 0.93 | 0.134 | yes | yes (160 / 812) |
| speed/test-11-obj-bp | 174.38 | 183.24 | 0.952 | yes | yes (5850 / 62044) |
| speed/test-12-obj-mul | 0.12 | 0.92 | 0.134 | yes | yes (160 / 816) |
| speed/test-13-obj-noise | 2.54 | 14.35 | 0.177 | yes | yes (408 / 17992) |
| speed/test-14-obj-osc | 22.88 | 249.52 | 0.092 | yes | yes (3882 / 5888) |
| speed/test-15-obj-lop | 53.59 | 53.62 | 0.9994 | yes | yes (2550 / 28760) |
| verbatim_test-wrap | 0.84 | 2.38 | 0.355 | yes | yes (572 / 988) |
| d1_dac2 | 1.14 | 5.52 | 0.206 | yes | yes (748 / 1044) |
| j2_cos_hip | 4.80 | 11.73 | 0.409 | yes | yes (1088 / 1944) |
| verbatim_test-noise | 2.53 | 2.68 | 0.943 | yes | yes (408 / 1288) |
| p2_tiny | 2.81 | 82.25 | 0.034 | yes | yes (734 / 3468) |
| r4_sig_bp_step | 4.91 | 5.58 | 0.880 | yes | yes (912 / 3472) |
| r50_07_tabread_in_queue | 1.55 | 6.40 | 0.243 | yes | yes (2064 / 2372) |
| FascinationMachineI | 42.61 | 69.51 | 0.613 | yes | yes (27458 / 42304, -35.1%) |
| FascinationMachineII | 66.51 | 96.53 | 0.689 | yes | yes (28970 / 46804, -38.1%) |
| FascinationMachineIII | 63.17 | 80.57 | 0.784 | yes | yes (29914 / 38800, -22.9%) |
| FascinationMachineIV | 51.51 | 66.59 | 0.773 | yes | yes (28162 / 42528, -33.8%) |
| FascinationMachineV | 57.64 | 87.32 | 0.660 | yes | yes (20362 / 31124) |

### Readings (measurements only)

- **G4 holds on every row in hvcc mode**: ns/sample and `.text` are both at most hvcc's on all 23 rows. The
  closest ns row is `speed/test-15-obj-lop` (53.59 vs 53.62, inside both 0.5% spreads, as in cycle 115's 0.998).
- **`.text`** moves on 6 rows: FascinationMachine I-V shrink by 11-52% in every mode that builds (FMIII hvcc mode is
  now below its libpd mode, 29914 vs 31994), and `speed/test-01-fire` grows by 104 bytes (10734 -> 10838; its node
  searches are 33 long, and `pdlang_q_run` stays out of line). Every other row is the same size. Re-rolling the
  8-slot searches as well made `speed/test-01-fire` 11446 and `r50_07_tabread_in_queue` 2080 (hvcc mode), hence the
  16-element threshold (RESULTS.md section 3).
- **Cortex-M speed (llvm-mca)**: the render loop's text is identical on every row the change does not touch; on the
  14 row / mode pairs it touches, cycles per iteration after / before are 0.993-1.012 (worst `speed/test-01-fire`
  hvcc mode 84 -> 85; FMI libpd / pdlang mode 1006 -> 1016). Without keeping `pdlang_q_run` out of line, FMIII hvcc
  mode was +3.6% (168 -> 174), so the change does that.
- **Native ns/sample**: the native code is master's (identical IR); every hvcc-mode cell is within 1.5% of cycle
  115's run 1 (`35ea9b65:harness/evidence/bench-cycle115/bench_{pd,fm}.run1.json`), run-to-run moves of the same code.

## hvcc mode's queue as hvcc's HvMessageQueue, and ACID_Groovebox (cycle 121, B115 part 1)

hvcc mode's run-time queue is now a node pool, a free list and a time-sorted pending list (`pdlang_q_ins`,
`pdlang_q_unlink`, a head-pop `pdlang_q_run`; docs/STATE-ABI.md 4r). Host messages are inserted directly. libpd and
pdlang mode are unchanged (IR identical to master e2b68b81 on 5927 comparisons each). Full evidence, commands and
readings: `35ea9b65:harness/evidence/hvqueue-cycle121/RESULTS.md`.

### Commands

    ci/container.sh run python3 35ea9b65:harness/evidence/hvqueue-cycle121/bench_acid.py --base $M --new $B --out DIR --rounds 11
    ci/container.sh run sh 35ea9b65:harness/evidence/hvqueue-cycle121/mca.sh $M $B DIR
    bash ci/gate.sh bench

`$M` is master e2b68b81's release pdlang and `$B` the branch's. bench_acid.py links each `pdlang -c` object into
pdlang-tools/bench/bench_pd_driver.c (gcc -O2) and replays K `Channel-A 0.5` host messages before each 64-frame block.

### ACID_Groovebox, native x86-64 ns/sample and the cost of a host message

| column | K=0 | K=1 | K=8 | K=64 | ns per message K=1 / 8 / 64 | thumbv7em .text | ctx bytes |
|---|---|---|---|---|---|---|---|
| master hvcc mode | 27.53 | 32.40 | 49.97 | 206.33 | 311.7 / 179.5 / 178.8 | 10776 | 7584 |
| branch hvcc mode | 27.53 | 27.88 | 30.40 | 107.96 | 22.9 / 23.0 / 80.4 | 11064 | 7584 |
| master pdlang mode (the next part's baseline) | 39.34 | 46.01 | 70.15 | 287.84 | 426.6 / 246.4 / 248.5 | 12368 | 8752 |

The output is byte-identical master vs branch for every K, in both modes. K = 64 at one timestamp keeps hvcc's
O(K^2) equal-time walk.

### G4 / D3 per row (hvcc mode, after)

All 23 rows (18 bench_pd + FM I-V) have ns/sample <= hvcc -O2 and thumbv7em `.text` <= hvcc's patch part; the
table is in RESULTS.md. `speed/test-15-obj-lop` (IR identical to master) read 1.001 in the gate run and 0.999 on a
21-round re-run, a tie inside the spread as in cycles 115 and 116. thumbv7em `.text` against cycle 116's "after"
column:

| row | cycle 116 | cycle 121 |
|---|---|---|
| speed/test-00-fire | 10866 | 10682 |
| speed/test-01-fire | 10838 | 9694 |
| speed/test-02-fire | 3838 | 3458 |
| r50_07_tabread_in_queue | 2064 | 1632 |
| FMI | 27458 | 24410 |
| FMII | 28970 | 25026 |
| FMIII | 29914 | 23234 |
| FMIV | 28162 | 23602 |
| FMV | 20362 | 20170 |

### Readings (measurements only)

- Without host input ACID costs the same (27.53 ns/sample). A host message costs 13.6x less at K = 1.
- `pdlang_q_ins` / `pdlang_q_unlink` are `noinline`. Inlined into every delay slot of every clear, they made FMIII
  39322 B (> hvcc's 38800). Out of line, ACID pays +288 B of `.text`.
- FascinationMachine hvcc mode, native ns/sample, master (`python3 pdlang-tools/bench/bench_fm.py --bin $M --rounds 5`) ->
  branch (the gate run): FMI 42.56 -> 22.04, FMII 68.16 -> 46.23, FMIII 63.11 -> 31.61, FMIV 51.55 -> 21.29, FMV
  57.60 -> 57.58. The O(N) pop scan and first-free searches were up to half of FM's time. FMV has the fewest queue
  nodes and does not move.

## libpd / pdlang mode's queue as a sorted list with a last-inserted hint (cycle 122, B115 part 2a)

The pd path's run-time queue is now Pd's `clock_set` list on hvcc mode's node pool: a free list, a list sorted by
`(s, insertion)`, a head pop and `q_hint`, the last node linked in, where an equal-or-later insert starts its walk
(docs/STATE-ABI.md "libpd mode: the run-time queue"). Output is unchanged in every mode: hvcc IR identical on 5972
comparisons, libpd and pdlang renders and prints byte-identical on 1484 rows each, ACID identical at every K. The
cycle-116 Arm search re-roll is removed (no search left to re-roll). Full evidence, every option and the commands:
`35ea9b65:harness/evidence/pdqueue-cycle122/RESULTS.md`.

### Commands

    ci/container.sh run python3 35ea9b65:harness/evidence/pdqueue-cycle122/bench_acid.py --base $M --new $P --variants scan,scanb,list,hint --out DIR --rounds 11
    ci/container.sh run python3 35ea9b65:harness/evidence/pdqueue-cycle122/bench_acid.py --base $M --new $B --out DIR --rounds 11
    python3 pdlang-tools/bench/bench_fm.py --bin $M --rounds 5; python3 pdlang-tools/bench/bench_fm.py --bin $B --rounds 5
    bash ci/gate.sh bench

`$M` is master 808122a6's release pdlang. `$P` is the prototype (commit 9aef97a9, variants behind `PDLANG_PDQ`) and
`$B` the branch. The host program is pdlang-tools/bench/bench_pd_driver.c (gcc -O2) with K `Channel-A 0.5` host messages
before each 64-frame block.

### ACID_Groovebox, native x86-64 ns/sample and the cost of a host message

Options: `scanb` is master's scan with the in-use test first and a high-water bound; `list` is the sorted list
without the hint; `hint` is built. The K = 1 per-message column is noisy (a 0.5 ns/sample difference).

| column | K=0 | K=1 | K=8 | K=64 | ns per message K=1 / 8 / 64 | thumbv7em .text | ctx bytes |
|---|---|---|---|---|---|---|---|
| master libpd mode | 43.28 | 48.07 | 74.06 | 292.11 | 306.6 / 246.2 / 248.8 | 12824 | 8752 |
| scanb libpd mode | 42.74 | 43.32 | 46.21 | 127.94 | 37.4 / 27.8 / 85.2 | 13304 | 8752 |
| list libpd mode | 42.57 | 42.72 | 45.22 | 125.90 | 9.2 / 21.1 / 83.3 | 11640 | 8752 |
| hint libpd mode | 42.40 | 42.72 | 45.33 | 65.17 | 20.3 / 23.5 / 22.8 | 11648 | 8752 |
| master pdlang mode | 39.38 | 45.98 | 70.05 | 288.02 | 422.7 / 245.4 / 248.6 | 12368 | 8752 |
| scanb pdlang mode | 39.00 | 39.03 | 42.25 | 125.89 | 2.0 / 26.0 / 86.9 | 12960 | 8752 |
| list pdlang mode | 38.49 | 38.89 | 41.30 | 122.16 | 25.8 / 22.5 / 83.7 | 11272 | 8752 |
| hint pdlang mode | 38.43 | 39.01 | 41.23 | 60.60 | 37.1 / 22.4 / 22.2 | 11280 | 8752 |
| **branch libpd mode** (final) | 42.59 | 42.78 | 45.36 | 65.12 | 12.1 / 22.1 / 22.5 | 11640 | 8752 |
| **branch pdlang mode** (final) | 38.44 | 38.98 | 41.31 | 60.49 | 34.4 / 22.9 / 22.0 | 11280 | 8752 |

(The final rows come from a second run against master, branch at 035fabf3: master libpd 43.40 ns/sample at K = 0,
298.6 / 247.4 / 248.3 ns per message; master pdlang 39.29, 429.7 / 246.8 / 248.6.)

### FascinationMachine, libpd / pdlang mode, master -> branch

| row | libpd mode ns/s | pdlang mode ns/s | .text libpd mode | .text pdlang mode |
|---|---|---|---|---|
| FMI | 65.32 -> 53.10 | 56.83 -> 45.84 | 30890 -> 25802 | 30034 -> 24946 |
| FMIII | 78.57 -> 58.57 | 74.93 -> 55.28 | 31682 -> 25258 | 31250 -> 24498 |
| FMIV | 74.92 -> 55.73 | 68.64 -> 50.00 | 32786 -> 27794 | 32194 -> 27226 |
| FMV | 115.71 -> 114.81 | 108.87 -> 110.25 | 17722 -> 16026 | 17050 -> 15426 |

FMII is refused in libpd / pdlang mode on master and the branch alike (a host-parameter refusal).

### Readings (measurements only)

- A host message costs 11x less at K = 64 (249 -> 22-23 ns) and 11-12x less at K = 8. Without the hint the list
  pays O(K^2) at one time (83 ns at K = 64, like hvcc mode in cycle 121).
- K = 0 is 1.9% (libpd) and 2.2% (pdlang) faster. ACID's thumbv7em `.text` is 1184 B / 1088 B smaller; the ctx size
  is unchanged (the free head and the hint reuse two words).
- FascinationMachine I, III, IV run 19-27% faster in libpd / pdlang mode and their `.text` is 15-22% smaller: master's
  O(N) pop scan and unrolled first-free chains are gone. FMV, with the fewest queue nodes, moves inside its spread.
- D3: 22 of 23 rows read yes in the gate run; `speed/test-15-obj-lop` (hvcc IR identical to master) read 1.001, and
  on a 21-round re-run 0.999 on the branch and 1.000 on master: the same tie as in cycles 115, 116 and 121.

## pdlang mode's queue on an integer sample clock (cycle 123, B115 part 2b-i)

pdlang mode's run-time queue keeps its times as i64 counts of 2^-24 samples instead of Pd's f64 time (deviation
`sample-clock`, docs/DESIGN-compat.md). libpd and hvcc mode are unchanged (IR identical). Full method, the rules
compared and the logs: `35ea9b65:harness/evidence/pdclock-cycle123/RESULTS.md`.

### Commands

    ci/container.sh run python3 35ea9b65:harness/evidence/pdqueue-cycle122/bench_acid.py --base $M --new $B --out DIR --rounds 11
    ci/container.sh run sh 35ea9b65:harness/evidence/pdclock-cycle123/mca.sh pdlang $M $B DIR
    ci/container.sh run python3 pdlang-tools/bench/bench_fm.py --bin <pdlang> --rounds 5

### ACID_Groovebox, pdlang mode, master -> branch

| | ns/sample K=0 | K=64 | ns per host message K=8 / 64 | thumbv7em .text | ctx bytes |
|---|---|---|---|---|---|
| native x86-64 | 41.45 -> 41.42 | 63.43 -> 68.21 | 22.5 / 22.0 -> 27.3 / 26.8 | 11560 -> 11700 | 8752 -> 8752 |

thumbv7em static counts (`llc -O2 -mcpu=cortex-m4`): `pdlang_q_ins` 124 -> 96 instructions and 7 -> 0 soft-double
calls (6 `__aeabi_dcmple`, 1 `__aeabi_dcmplt` gone: one per pending node walked); `pdlang_send_message` 316 -> 313,
`dadd` / `dcmplt` / `dmul` -> one `__aeabi_d2f` (the API's double delay); `pdlang_process` loses its `dcmplt` (the pop
test) and one `dadd` (the tick end) and grows 1117 -> 1197 instructions (each delay site's inlined conversion).

### FascinationMachine, pdlang mode, master -> branch

| row | ns/sample | thumbv7em .text |
|---|---|---|
| FMI | 49.12 -> 49.23 | 24986 -> 25046 |
| FMIII | 62.47 -> 62.49 | 24698 -> 24746 |
| FMIV | 53.40 -> 53.20 | 27434 -> 26826 |
| FMV | 110.34 -> 110.63 | 15946 -> 15798 |

### Readings (measurements only)

- Native x86-64 has a double FPU: K = 0 and FascinationMachine are unchanged within spread, and a host message costs
  about 5 ns more (f32 conversion and `d2f` in place of one double multiply and add).
- On thumbv7em the queue path calls no soft-double helper any more (static counts above); on-device cycles are not
  measured here.
- `.text`: ACID +140 B, FMI +60 B, FMIII +48 B, FMIV -608 B, FMV -148 B; ctx sizes unchanged.

## pdlang mode delivered every message at its own sample (cycle 124, B115 part 2b-ii; superseded by K4)

In cycle 124 pdlang mode's queue and static schedule delivered each message at its own sample (deviation
`sample-clock`, docs/DESIGN-compat.md); libpd and hvcc mode were unchanged (IR identical). Method and logs:
`35ea9b65:harness/evidence/pdsample-cycle124/RESULTS.md`. Superseded in cycle 129 (K4): only host messages are delivered at
their own sample, and everything the patch schedules runs on Pd's tick rule on the integer sample clock
(docs/DESIGN-pd-ticks.md, last section). The numbers below are cycle 124's; the bench after K4 is the next section.

### Commands

    ci/container.sh run python3 35ea9b65:harness/evidence/pdqueue-cycle122/bench_acid.py --base $M --new $B --out DIR --rounds 11
    ci/container.sh run sh 35ea9b65:harness/evidence/pdclock-cycle123/mca.sh pdlang $M $B DIR
    ci/container.sh run python3 pdlang-tools/bench/bench_fm.py --bin <pdlang> --rounds 5

### ACID_Groovebox, pdlang mode, master -> branch

| | ns/sample K=0 | K=8 | K=64 | ns per host message K=8 / 64 | thumbv7em .text | ctx bytes |
|---|---|---|---|---|---|---|
| native x86-64 | 41.47 -> 42.62 | 44.77 -> 46.12 | 68.09 -> 69.17 | 26.5 / 26.6 -> 28.0 / 26.5 | 11700 -> 11708 | 8752 -> 8752 |

thumbv7em static counts: `pdlang_q_ins` 96, `pdlang_send_message` 313, `pdlang_process` 1197 instructions on both, no
soft-double helper added.

### FascinationMachine, pdlang mode, master -> branch (ns/sample)

FMI 48.93 -> 48.25, FMIII 62.51 -> 61.96, FMIV 53.34 -> 53.22, FMV 110.33 -> 110.13.

### Readings (measurements only)

- ACID's output is byte-identical to master's at every K; K = 0 costs about 1.2 ns/sample more (2.8 %): the queue's step
  now runs at every sample instead of every 64th.
- FascinationMachine is unchanged within spread; ctx sizes of the STATE-ABI examples are unchanged.

## The pd-mode bench after K4 (cycle 130)

`bash ci/gate.sh bench` (bench_pd.py + bench_fm.py, one run, 11 rounds) re-run on a release build of master
3ca24bf2's compiler (cycle 129: host messages only sample-accurate, the `mtof~` family, `fma-fuse` removed). Tracked
numbers (D19), no bar. Image `pdlang-ci:c31`, the shared 16-core x86-64 dev box with other loop workers running. Logs
and json: `35ea9b65:harness/evidence/docs-cycle130/` (`gate-bench.log`, `bench_{pd,fm}.{log,json}`, `RESULTS.md`).

### Commands

    bash ci/gate.sh bench
    python3 35ea9b65:harness/evidence/docs-cycle130/fmv_zero_delay.py --bin <release pdlang> --rounds 3 --log F --json F

### ns/sample, libpd and pdlang mode (± the run's spread), snr vs the libpd library (dB, worst channel)

| row | pdlang-libpd | pdlang-pdlang | libpd | snr libpd / pdlang |
|---|---|---|---|---|
| test-osc | 3.95 ±0.3% | 1.69 ±2.6% | 5.62 ±0.8% | inf / inf |
| speed/test-00-fire | 80.43 ±1.3% | 81.55 ±70.0% | 68.89 ±0.3% | 42.74 / 42.74 |
| speed/test-01-fire | 71.26 ±5.8% | 70.76 ±1.8% | 61.40 ±0.4% | 43.58 / 43.58 |
| speed/test-02-fire | 17.33 ±1.6% | 17.16 ±3.2% | 20.70 ±0.7% | 39.41 / 39.41 |
| speed/test-03-fire | 10.00 ±1.3% | 9.99 ±0.7% | 11.04 ±2.9% | 65.35 / 65.35 |
| speed/test-10-obj-add | 0.12 ±1.2% | 0.12 ±1.0% | 6.96 ±3.1% | inf / inf |
| speed/test-11-obj-bp | 174.30 ±0.2% | 174.32 ±0.1% | 110.72 ±0.5% | 70.34 / 70.34 |
| speed/test-12-obj-mul | 0.12 ±1.2% | 0.12 ±2.4% | 6.97 ±2.7% | inf / inf |
| speed/test-13-obj-noise | 1.08 ±0.5% | 1.08 ±1.1% | 50.00 ±0.2% | inf / inf |
| speed/test-14-obj-osc | 279.66 ±0.1% | 112.33 ±0.7% | 68.29 ±1.1% | 206.01 / 98.15 |
| speed/test-15-obj-lop | 77.10 ±0.6% | 77.17 ±0.2% | 63.29 ±0.4% | inf / inf |
| verbatim_test-wrap | 0.82 ±0.7% | 0.82 ±0.8% | 4.34 ±0.7% | inf / inf |
| d1_dac2 | 2.28 ±0.3% | 0.93 ±1.0% | 4.17 ±8.8% | inf / inf |
| j2_cos_hip | 8.94 ±2.4% | 8.94 ±2.7% | 8.10 ±1.0% | inf / inf |
| verbatim_test-noise | 1.08 ±0.4% | 1.08 ±0.4% | 3.85 ±1.9% | inf / inf |
| p2_tiny | 3.02 ±1.5% | 2.88 ±3.3% | 6.06 ±1.7% | inf / inf |
| r4_sig_bp_step | 8.98 ±1.3% | 8.98 ±2.1% | 6.69 ±0.9% | 102.46 / 102.46 |
| r50_07_tabread_in_queue | 2.54 ±0.4% | 1.60 ±0.5% | 15.35 ±1.8% | inf / inf |
| FMI | 55.90 ±2.4% | 48.44 ±1.7% | 37.50 ±1.6% | inf / 98.22 |
| FMII | 72.26 ±1.0% | 63.78 ±0.9% | 102.07 ±2.4% | inf / 95.12 |
| FMIII | 64.02 ±0.3% | 58.23 ±0.5% | 44.44 ±0.8% | inf / 89.10 |
| FMIV | 57.25 ±0.9% | 51.26 ±0.7% | 37.33 ±1.7% | 146.53 / 92.78 |
| FMV | 116.10 ±1.2% | 109.66 ±1.1% | 40.91 ±1.2% | inf / 2.77 |

### Readings (measurements only)

- `speed/test-00/01/02-fire` now build in libpd and pdlang mode (refused in cycle 115, B116); their snr against libpd
  (39-44 dB, equal in both modes) is a first reading of these rows, not a fall: no gate holds them.
- FMI-FMIV's pdlang snr equals the cycle-129 judge's FascinationMachine probe (98.22 / 95.12 / 89.10 / 92.78 dB);
  FMIII's 89.10 dB is `osc-1word` (inf without it in that probe).
- FMV, driven by the host-event list: pdlang mode 2.77 dB (cycle 123's bench read 0.71 dB), libpd mode inf. With every
  event delay set to 0 (`fmv_zero_delay.py`, both modes then deliver at the block start) pdlang reads 7.96 dB, so the
  gap is not only K4's sample-accurate host offsets against libpd's block-quantised sends. Not diagnosed here.
- ns/sample: pdlang mode is faster than libpd mode beyond spread on test-osc, test-14-obj-osc, d1_dac2,
  r50_07_tabread_in_queue and FMI-FMV (the bench's own comparison lines).

## B111 evaluation: a block loop with block-rate control (cycle 134, a prototype, not merged)

This section measures a prototype; the compiler on master is unchanged. The prototype is
`35ea9b65:harness/evidence/blockeval-cycle134/prototype.patch` (applies on 7dd2348b). Full evidence, every row and the
readings are in `35ea9b65:harness/evidence/blockeval-cycle134/RESULTS.md`.

In `crates/pdlang-codegen/src/lower/abi.rs` `emit_block_loop` (render and ctx ABI), the prototype adds an outer loop over absolute blocks
of B = 64 samples. At a block start the outer loop delivers every due message (hvcc mode: `ts <= now + 63`; the pd
modes: their tick rule, unchanged) and loads the message-written cells once. An inner loop runs the per-sample body
without the delivery code, up to `min(block end, call end)`. hvcc and libpd mode are covered; pdlang mode (the K4
sample clock) keeps master's loop.

### Commands

    sh 35ea9b65:harness/evidence/blockeval-cycle134/bench.sh <master worktree> <proto worktree> <scratch> <evidence dir>
    python3 35ea9b65:harness/evidence/blockeval-cycle134/compare.py
    ci/container.sh run sh 35ea9b65:harness/evidence/blockeval-cycle134/mca.sh <master pdlang> <proto pdlang> <out>
    sh 35ea9b65:harness/evidence/blockeval-cycle134/parity.sh <proto worktree> <scratch> <evidence dir>

### Results (x86-64 ns/sample, min of 11 rounds; Cortex-M4 cycles: llvm-mca upper estimate of the per-sample loop)

| measure | hvcc mode master -> proto | libpd mode master -> proto |
|---|---|---|
| sum of ns/sample, 23 rows | 573.20 -> 553.08 (-3.5%) | 1111.47 -> 1095.97 (-1.4%) |
| FM I-V ns/sample | -5.1 / -10.7 / -8.1 / -6.4 / -12.6% | -4.2 / -7.9 / -13.2 / -1.8 / +3.8% (last two in spread) |
| r50_07_tabread_in_queue ns/sample | 1.56 -> 2.90 (+86%) | 2.55 -> 2.32 (-9%) |
| ACID_Groovebox, M4 cycles/sample | 928 -> 491 | 1877 -> 743 |
| FascinationMachine II, M4 cycles/sample | 1714 -> 1638 | - |
| thumbv7em .text, rows with control | +24..+552 B | +24..+420 B |
| inner loop vectorises | no (calls, recurrences; M4 has no vector unit) | no |
| output | moves: 29/250 quick-corpus rows, FM I-V, 7/45 library, 62 paramvec, 25 cyclone rows | pdref 250/250 held vs master, plibpd and fmpd as master; 2 snapshot~ unit tests fail |

Rows without control are unchanged, with identical code. pdlang mode is unchanged on all 23 rows.

### Recommendation

Do not build B111 in every mode now. hvcc mode would list most of its control-parity rows until B113, for a
-3.5% x86 gain, and the inner loop still does not vectorise. A libpd-mode-only block loop is the cheap part: B = 64 is
Pd's tick and the libpd corpora are unchanged. Build it if the operator wants the speed, after the `snapshot~` timing
and the queue capacity per block (an `env~ 0` unit test hangs) are fixed. Before relying on the Cortex-M4 gain,
confirm it with the OWL cycle counter. The host contract: blocks start at absolute multiples of B, and a host whose
calls are a multiple of B never makes a partial block.

## pdlang mode's per-object `osc~` choice (cycle 135, K6)

Operator decision K6 (E5 answered with option (a)): pdlang mode keeps the 1-word `osc~` kernel only for a constant
`osc~` whose step is Pd's exactly (\|f\| >= max_sr/512, nothing in its left inlet); every other `osc~` runs libpd mode's
exact kernel (docs/DESIGN-compat.md "pdlang-mode deviations"). Report only, no perf claim (C6). Master c88be38a vs branch
`cycle135/w1-oscchoice`, one `bash ci/gate.sh bench` run each, one after the other on the shared dev host (other loop
workers running). Evidence: `35ea9b65:harness/evidence/oscchoice-cycle135/` (`bench-rows.md`, `bench/`, `mca.txt`, RESULTS.md).

### Command

    bash ci/gate.sh bench          # in each worktree; then copy $SCRATCH_DIR/bench/*.json
    python3 35ea9b65:harness/evidence/oscchoice-cycle135/bench_rows.py <master bench dir> <branch bench dir>
    ci/container.sh run sh 35ea9b65:harness/evidence/oscchoice-cycle135/codegen.sh <release pdlang> mca

### x86-64 native, ns/sample (min of 11 rounds)

| row | pdlang mode, master | pdlang mode, branch | libpd mode | branch / master | branch / libpd mode | .text pdlang master / branch / libpd | snr pdlang master / branch |
|---|---|---|---|---|---|---|---|
| test-osc | 1.66 | 1.68 | 3.95 | 1.01 | 0.43 | 1128 / 1128 / 608 | inf / inf |
| speed/test-14-obj-osc | 112.35 | 279.69 | 279.64 | 2.49 | 1.00 | 5790 / 13182 / 13182 | 98.15 / 206.01 |
| d1_dac2 | 0.93 | 0.93 | 2.28 | 1.00 | 0.41 | 688 / 688 / 700 | inf / inf |
| FMI | 48.19 | 56.88 | 57.05 | 1.18 | 1.00 | 31394 / 32858 / 29818 | 98.22 / inf |
| FMII | 64.25 | 75.47 | 72.43 | 1.17 | 1.04 | 32290 / 33542 / 31314 | 95.12 / inf |
| FMIII | 58.57 | 63.66 | 63.54 | 1.09 | 1.00 | 28778 / 29410 / 27962 | 89.10 / inf |
| FMIV | 51.74 | 57.77 | 58.30 | 1.12 | 0.99 | 29802 / 30354 / 28698 | 92.78 / 146.53 |
| FMV | 109.75 | 118.38 | 115.58 | 1.08 | 1.02 | 36070 / 36686 / 21946 | 2.77 / inf |

### Cortex-M4, `llvm-mca -mcpu=cortex-m4` on the per-sample loop (thumbv7em `-S`, LLVM 23.1.4, 100 iterations)

| `osc~` | pdlang mode (branch) | libpd mode | cycles/sample pdlang / libpd |
|---|---|---|---|
| constant 440 Hz (1-word; loop unrolled by 4) | 8301 cycles / 4 samples | 9501 / 2 | 20.75 / 47.51 |
| constant 10 Hz (exact; unrolled by 2) | 9501 / 2 | 9501 / 2 | 47.51 / 47.51 |

One taken branch per iteration is not in the numbers (mca.py drops branches). ARM's default `--max-sample-rate` is 48 kHz,
so the 1-word bound in these objects is 93.75 Hz.

### Readings (measurements only)

- A constant audio-rate `osc~` keeps the 1-word kernel's cost (test-osc, d1_dac2: the same ns and `.text` as master).
- `speed/test-14-obj-osc` is a chain of 50 `osc~ 440`, each fed by the one before: all but the first are signal-driven, so
  they run libpd mode's kernel (K6: a signal-driven `osc~` is always exact) and the row costs libpd mode's 279.69 ns.
- FascinationMachine I-V cost 1.08-1.18x master's pdlang mode, within 0.99-1.04x of libpd mode (II and V slower than libpd
  mode beyond spread); their `osc~` are message- or signal-driven, or below the bound. Their bench oracle is inf in pdlang
  mode (IV 146.53, libpd mode's number); FM V's 2.77 dB (bench_fm's own render) is gone.

## `vcf~`'s table index without double maths (cycle 136, B123)

libpd and pdlang mode copy Pd's `vcf~` tabfudge (`dphase = (double)cfindx + UNITBIT32`, d_osc.h:164-169). On
Cortex-M4 every double operation is a libgcc call, so each signal-driven `vcf~` paid `f2d`, 2 `dadd` and `d2f` per
sample. The kernel now computes the same (index, fraction) without double: a float arm for cfindx = 0 or
2^-9 <= cfindx < 2^19 (`fptoui`, `uitofp`, `fsub`; the double sum is exact there), and 64-bit integer maths for every
other cfindx (`pd_vcf_tabfudge_int`, the double sum's rounding reproduced). Both are bit for bit: an exhaustive check of
all 2^31 non-negative non-NaN patterns gives 0 mismatches. Output is unchanged in every mode (no pdref, plibpd or fmpd
row moves). Evidence, commands and logs: `35ea9b65:harness/evidence/pdvcfint-cycle136/RESULTS.md`.

### Commands

    ci/container.sh run sh 35ea9b65:harness/evidence/pdvcfint-cycle136/codegen.sh <master pdlang> <branch pdlang>
    ci/container.sh run sh 35ea9b65:harness/evidence/pdvcfint-cycle136/mca.sh
    bash ci/gate.sh bench          (master and branch, report only)
    python3 35ea9b65:harness/evidence/pdvcfint-cycle136/bench_cmp.py <master bench dir> <branch bench dir>

### Double ops in the shipped thumbv7em `-O2` code (`pdlang_process*`, static count, master -> branch)

IR = IR instructions computing in double; calls = `bl __aeabi_*` in the assembly. The count covers `pdlang_process*`:
the per-sample loop and the message-queue code in it. Jet_Engine's 10 remaining `vcf~` ops were checked by hand: they
are in the sample loop.

| patch | mode | IR, all | IR, `vcf~` | calls |
|---|---|---|---|---|
| one `vcf~` (adc~ -> `vcf~ 4`) | libpd | 6 -> 0 | 6 -> 0 | 4 -> 0 |
| one `vcf~` (adc~ -> `vcf~ 4`) | pdlang | 6 -> 0 | 6 -> 0 | 4 -> 0 |
| Jet_Engine (2 `vcf~`) | libpd | 26 -> 14 | 22 -> 10 | 21 -> 13 |
| Jet_Engine (2 `vcf~`) | pdlang | 22 -> 10 | 22 -> 10 | 18 -> 10 |
| Fascination_III (2 `vcf~`, 2 `vd~`) | libpd | 74 -> 62 | 22 -> 10 | 56 -> 47 |
| Fascination_III (2 `vcf~`, 2 `vd~`) | pdlang | 60 -> 48 | 22 -> 10 | 52 -> 44 |

The `vcf~` ops left (5 per `vcf~`: `f2d`, `dadd`, `ddiv`, `dsub`, `d2f`) are `ampcorrect = 2 - 2 / ((double)q + 2)`
(d_osc.h:145). They are folded away for a creation `q`, but both patches set q with a message, so they run every sample.
They were left: no exact float or integer form was found, and caching them needs new state words. The rest of
Fascination_III's double ops are `vd~` (11 each, B125) and the `mtof~` family (`exp` in double).

### Cortex-M4, `llvm-mca -mcpu=cortex-m4` on the one-`vcf~` probe's per-sample loop (LLVM 23.1.4, 100 iterations)

| build | path | instructions | cycles / sample |
|---|---|---|---|
| master | the loop | 100 (4 of them `bl __aeabi_*`) | 96 without the calls, plus `f2d` + 2 `dadd` + `d2f` |
| branch | fast arm (0 or 2^-9 <= cfindx < 2^19) | 92 | 92 |
| branch | integer arm (the other cfindx) | 231 | 231 |

llvm-mca cannot see into the libgcc calls: with them left in, it reports 491 cycles for master's loop, which is its
model of `bl`, not a measurement. The libgcc bodies (thumb/v7e-m+fp/hard, static size up to the next symbol) are
`__aeabi_f2d` 22, `__adddf3` 203 and `__aeabi_d2f` 47 instructions. Dropped branches (mca.py drops them) are not in
the numbers: 1 on master's path, 3 on the fast arm. A centre of about sr / 2^20 to 1600 sr takes the fast arm.

### x86-64 native, `bash ci/gate.sh bench` rows with a `vcf~` (ns/sample, min of 11 rounds, report only)

| row | libpd mode master | libpd mode branch | pdlang mode master | pdlang mode branch | `.text` libpd / pdlang mode, master -> branch |
|---|---|---|---|---|---|
| FMI | 56.32 ±2.0% | 57.01 ±0.5% | 56.99 ±0.8% | 56.98 ±1.6% | 29818 -> 29818 / 33226 -> 33226 |
| FMII | 72.62 ±0.6% | 72.66 ±3.1% | 74.74 ±1.2% | 74.67 ±0.8% | 31314 -> 31314 / 33434 -> 33434 |
| FMIII | 63.53 ±0.4% | 66.29 ±1.0% | 64.13 ±0.3% | 66.16 ±0.4% | 27962 -> 28538 / 30134 -> 30366 |
| FMIV | 58.06 ±2.4% | 58.23 ±3.2% | 58.72 ±1.5% | 58.59 ±5.4% | 28698 -> 28698 / 30918 -> 30918 |
| FMV | 115.59 ±1.6% | 119.58 ±0.7% | 116.85 ±0.5% | 120.05 ±0.6% | 21946 -> 23082 / 37122 -> 38250 |

### Readings (measurements only)

- On thumbv7em, the per-sample tabfudge no longer calls libgcc: 4 calls fewer per signal-driven `vcf~` per sample, and the
  loop's own instructions go from 96 to 92 cycles on the fast arm.
- On x86-64, where double is in hardware, FMIII and FMV (whose `vcf~` centres are signals) are 3-4% slower than master,
  beyond spread. Their `.text` grows by the integer arm. FMI, FMII and FMIV have unchanged `.text` (why was not
  investigated). Other workers' load on the shared box during the bench is unknown.
- Not measured: cycles on the pedal. The note in RESULTS.md gives the steps.

## `vcf~`'s qinv / ampcorrect only when q changes (cycle 138, B123)

Pd computes `vcf~`'s `qinv` and `ampcorrect = (float)(2. - 2. / ((double)q + 2.))` once per block (d_osc.h:144-145).
libpd and pdlang mode computed them every sample. For a message-driven q that is 5 double ops (`f2d`, `dadd`, `ddiv`,
`dsub`, `d2f`) per `vcf~` per sample, all libgcc calls on Cortex-M4. The slot now caches q's bits with both values
(3 more words), and they are recomputed only on a sample whose q bits differ. Output is bit for bit unchanged: no
pdref, plibpd or fmpd row moves, and hvcc mode's IR is identical. Evidence, commands and logs:
`35ea9b65:harness/evidence/pdvcfamp-cycle138/RESULTS.md`.

### Commands

    ci/container.sh run sh 35ea9b65:harness/evidence/pdvcfint-cycle136/codegen.sh <master pdlang> <branch pdlang>
    ci/container.sh run sh 35ea9b65:harness/evidence/pdvcfamp-cycle138/dcount.sh
    ci/container.sh run sh 35ea9b65:harness/evidence/pdvcfamp-cycle138/codegen_v2.sh <master pdlang> <branch pdlang>
    ci/container.sh run sh 35ea9b65:harness/evidence/pdvcfamp-cycle138/mca.sh
    sh 35ea9b65:harness/evidence/pdvcfamp-cycle138/bench.sh <master worktree>     (bash ci/gate.sh bench on both, report only)

### `vcf~` double ops in the shipped thumbv7em `-O2` IR, per sample / on a q change, master -> branch

| patch | libpd mode | pdlang mode |
|---|---|---|
| Jet_Engine (2 `vcf~`) | 10 / 0 -> 0 / 10 | 10 / 0 -> 0 / 10 |
| Fascination_III (2 `vcf~`) | 10 / 0 -> 0 / 10 | 10 / 0 -> 0 / 10 |
| one `vcf~`, q from `r q` | 5 / 0 -> 0 / 5 | 5 / 0 -> 0 / 5 |

In the assembly every `f2d dadd ddiv dsub d2f` group sits behind the compare of q's bits (LLVM does not speculate it).

### Cortex-M4, `llvm-mca -mcpu=cortex-m4` on the per-sample path (LLVM 23.1.4, 100 iterations)

The path is the one taken with no control event due, through the tabfudge fast arm. llvm-mca cannot see into `bl`,
so master's number is its loop without the calls, with the calls on top.

| path | master | branch, q unchanged | branch, the sample q changed |
|---|---|---|---|
| one `vcf~` (q from `r q`), libpd mode | 146 + 5 calls | 119 | 150 + 5 calls |
| one `vcf~` (q from `r q`), pdlang mode | 164 + 5 calls | 138 | 170 + 5 calls |
| Jet_Engine, pdlang mode | 777 + 10 calls + 2 `fminf` | 718 + 2 `fminf` | 785 + 10 calls + 2 `fminf` |

Dropped (taken) branches are not counted: 4 -> 6 on the probe, 6 -> 10 on Jet_Engine.

### x86-64 native, `bash ci/gate.sh bench` rows with a `vcf~` (ns/sample, min of 11 rounds, report only)

| row | libpd mode master | libpd mode branch | pdlang mode master | pdlang mode branch | `.text` libpd / pdlang mode, master -> branch |
|---|---|---|---|---|---|
| FMI | 57.04 ±0.5% | 57.17 ±0.3% | 56.95 ±0.5% | 57.04 ±1.0% | 29818 -> 29818 / 33226 -> 33226 |
| FMII | 72.75 ±0.7% | 72.64 ±2.6% | 74.73 ±0.6% | 74.60 ±0.8% | 31314 -> 31314 / 33434 -> 33434 |
| FMIII | 64.88 ±1.3% | 64.44 ±0.8% | 64.95 ±0.6% | 65.29 ±2.1% | 34698 -> 34794 / 36994 -> 37082 |
| FMIV | 57.54 ±1.4% | 57.59 ±0.8% | 58.44 ±4.3% | 58.52 ±0.8% | 31442 -> 31442 / 33674 -> 33674 |
| FMV | 119.45 ±3.3% | 119.18 ±2.8% | 120.03 ±3.0% | 119.47 ±0.2% | 23082 -> 23266 / 38250 -> 38434 |

### Readings (measurements only)

- On thumbv7em no `vcf~` double op is left per sample for a message-driven q. With q unchanged, the probe's path
  drops from 146 cycles plus 5 libgcc calls to 119 (libpd mode), and Jet_Engine's from 777 plus 10 calls to 718.
- On a sample where q changes, the cost is master's plus a few cycles (the compare and the stores).
- On x86-64 every row is unchanged within spread. `.text` grows by the recompute block in FMIII and FMV.
- Not measured: cycles on the pedal (RESULTS.md section 7 gives the steps). The other workers' load on the shared
  host during the bench is unknown.

## `vd~` / `delread4~` in binary32 in pdlang mode: the deviation `vd-float` (cycle 139, B125)

Pd's `sigvd_perform` evaluates its interpolation tail in double (the C's `1.-frac`): 11 double operations per `vd~`
per sample, all libgcc soft-float calls on Cortex-M4. pdlang mode now runs the same terms in binary32 (the deviation
`vd-float`, `docs/DESIGN-compat.md`); libpd mode keeps Pd's double. Every `vd~` row is >= 148.91 dB against libpd.
Evidence, commands and logs: `35ea9b65:harness/evidence/vdfloat-cycle139/RESULTS.md`.

### Commands

    ci/container.sh run sh 35ea9b65:harness/evidence/vdfloat-cycle139/codegen.sh <master pdlang> <branch pdlang> \
        > 35ea9b65:harness/evidence/vdfloat-cycle139/dcount.txt
    ci/container.sh run sh 35ea9b65:harness/evidence/vdfloat-cycle139/mca.sh > 35ea9b65:harness/evidence/vdfloat-cycle139/mca.txt
    sh 35ea9b65:harness/evidence/vdfloat-cycle139/bench.sh <master worktree> > 35ea9b65:harness/evidence/vdfloat-cycle139/bench_cmp.txt
    ci/container.sh run sh 35ea9b65:harness/evidence/vdfloat-cycle139/bench_fm4.sh <master pdlang> <branch pdlang>

On the pedal: build Granular_Delay, Cloud_Delay, PD_Phaser, Flanjoe and Fascination_III with `-fcompat=pdlang` from
master a40ecbae and from this change (the OwlProgram flow), and read the CPU figure of each, as the operator's B125
numbers were read (hvcc mode vs pdlang mode: Granular_Delay 82% vs 204%, Cloud_Delay 59% vs 160%, PD_Phaser 42% vs
87%, Flanjoe 32% vs 90%, Fascination_III 116% vs 296%).

### Soft-float calls in `pdlang_process_in`, shipped thumbv7em `-O2`, pdlang mode, master -> branch

| patch (vd~) | IR double ops | `bl __aeabi_*` calls |
|---|---|---|
| Granular_Delay (5) | 121 -> 66 | 64 -> 13 |
| Cloud_Delay (4) | 44 -> 0 | 44 -> 0 |
| PD_Phaser (2) | 37 -> 15 | 24 -> 2 |
| Flanjoe (2) | 61 -> 39 | 32 -> 8 |

libpd mode is unchanged on all four. The calls left are other objects' double maths (`ddiv`, `d2f`).

### Cortex-M4, `llvm-mca -mcpu=cortex-m4` on Cloud_Delay's per-sample path (LLVM 23.1.4, 100 iterations)

master: 591 instructions plus 44 soft-float calls, 601 cycles per sample without the calls' bodies (a lower bound).
branch: 459 instructions, 464 cycles per sample, no calls.

### x86-64 native, `bash ci/gate.sh bench` rows with a `vd~` (ns/sample, min of 11 rounds, report only)

| row | libpd mode master | libpd mode branch | pdlang mode master | pdlang mode branch |
|---|---|---|---|---|
| FMI | 57.01 | 56.99 | 57.00 | 56.18 |
| FMII | 72.78 | 72.87 | 74.72 | 74.40 |
| FMIII | 64.61 | 64.61 | 65.26 | 64.34 |
| FMIV | 57.77 | 58.47 | 58.84 | 72.38 |
| FMV | 116.90 | 116.92 | 118.75 | 118.88 |

### Readings (measurements only)

- On Cortex-M4 the four `vd~` of Cloud_Delay lose all 44 soft-float calls per sample and the loop's own cycles drop
  from at least 601 to 464.
- On x86-64 FMIV's pdlang mode is 23% slower (58.62-59.16 -> 72.19-72.38 ns/sample over six runs each, two of them
  with x86 FTZ + DAZ set); its assembly is the same size with fewer conversions. The cause is not pinned (no `perf`
  here). FMI-III are slightly faster.
- Not measured: cycles on the pedal (the steps above).

## libpd mode's block loop with block-rate control (cycle 140, B111 step 1, operator decision K7)

libpd mode only: a patch with a libpd run-time queue or static tick schedule (no timed plan) runs an outer loop over
Pd's 64-sample ticks, delivers control at the tick start only and loads the message-written values once per tick
(`crates/pdlang-codegen/src/lower/abi.rs` `emit_block_loop`, `libpd_block_loop`). hvcc and pdlang mode are unchanged (IR identical on the
default irdiff rows, 6840/6840 each). Master 665a85fb vs branch cycle140/w2-libpdblock, shared 16-core x86-64 dev box,
image `pdlang-ci`. No Cortex-M hardware: the Cortex-M4 numbers are static (llvm-mca, `.text`).

### Commands

    sh 35ea9b65:harness/evidence/libpdblock-cycle140/bench.sh <master worktree> <branch worktree> <scratch> 35ea9b65:harness/evidence/libpdblock-cycle140
    python3 35ea9b65:harness/evidence/libpdblock-cycle140/compare.py > 35ea9b65:harness/evidence/libpdblock-cycle140/compare.md
    ci/container.sh run sh 35ea9b65:harness/evidence/libpdblock-cycle140/mca.sh <master release pdlang> <branch release pdlang> <out>

### x86-64 native, `bash ci/gate.sh bench`, libpd mode (ns/sample, min of 11 rounds; thumbv7em `.text` bytes)

| row | master | branch | change (spread) | .text master -> branch |
|---|---|---|---|---|
| FMI | 57.02 | 53.74 | -5.7% (in spread 11.5%) | 31394 -> 31770 |
| FMII | 73.01 | 67.65 | -7.3% (1.4%) | 32650 -> 33050 |
| FMIII | 64.50 | 58.95 | -8.6% (0.8%) | 35890 -> 36130 |
| FMIV | 57.67 | 57.26 | -0.7% (in spread 2.9%) | 33322 -> 33586 |
| FMV | 116.99 | 109.15 | -6.7% (2.8%) | 23530 -> 23826 |
| speed/test-00-fire | 82.03 | 80.81 | -1.5% (1.1%) | 13414 -> 13550 |
| r50_07_tabread_in_queue | 2.55 | 2.32 | -9.3% (0.8%) | 2270 -> 2350 |
| the other 16 rows | | | in spread | unchanged, except speed/test-01-fire 12622 -> 13042, test-02-fire 4562 -> 4698, r4_sig_bp_step 1344 -> 792 |

Summed over the 23 rows: libpd mode 1113.67 -> 1089.41 ns (-2.2%); hvcc mode -0.1% and pdlang mode +0.0% (every row
in spread, `.text` identical). The bench's libpd snr is unchanged on every row. All rows: `compare.md`.

### Cortex-M4 / x86-64, `llvm-mca -iterations=100` on `pdlang_process`'s per-sample loop, libpd mode (Total Cycles / 100)

| row | x86-64 master -> branch | Cortex-M4 master -> branch | instructions per iteration x86 / M4 |
|---|---|---|---|
| ACID_Groovebox | 398.3 -> 273.2 | 1361.0 -> 774.0 | 948 -> 687 / 1090 -> 707 |
| FascinationMachine II | 489.3 -> 434.4 | 5372.0 -> 4009.0 | 1219 -> 1099 / 1519 -> 1337 |
| r50_07_tabread_in_queue | 20.2 -> 14.3 | 293.0 -> 57.0 | 69 -> 47 / 92 -> 54 |

An upper estimate (every block of the loop counted once, rare branches included); the cycle numbers need the OWL
cycle counter before anyone relies on them. Full output: `35ea9b65:harness/evidence/libpdblock-cycle140/mca.log`.

## pdlang mode's block loop, split at host messages (cycle 141, B111 step 2, operator decisions K7 and K4)

pdlang mode (the default) now takes the 64-sample block loop libpd mode got in cycle 140: a plan with a sample-clock
run-time queue or static schedule (no timed plan) delivers at each run start what the per-sample loop delivers at that
sample, loads the message-written values once per run, and ends a run at the tick end, the buffer end or the sample
where a waiting host message is due (`crates/pdlang-codegen/src/lower/abi.rs` `emit_block_loop`, `block_loop_kind`;
`crates/pdlang-codegen/src/lower/queue_init.rs` `emit_pdlang_host_run`). The loop is picked by the mode passed in (`CtlRt::mode`). hvcc and
libpd mode are unchanged (IR identical on the default irdiff rows, 6844/6844 each); pdlang mode's output is unchanged
(pdref 250/250, plibpd 45/45, fmpd 7/7 rows the same as master). Master 15f41a3b vs branch cycle141/w2-pdlangblock,
shared 16-core x86-64 dev box, image `pdlang-ci`. No Cortex-M hardware: the Cortex-M4 numbers are static (llvm-mca,
`.text`).

### Commands

    sh 35ea9b65:harness/evidence/pdlangblock-cycle141/bench.sh <master worktree> <branch worktree> <scratch> 35ea9b65:harness/evidence/pdlangblock-cycle141
    python3 35ea9b65:harness/evidence/pdlangblock-cycle141/compare.py > 35ea9b65:harness/evidence/pdlangblock-cycle141/compare.md
    ci/container.sh run sh 35ea9b65:harness/evidence/pdlangblock-cycle141/mca.sh <master release pdlang> <branch release pdlang> <out>

### x86-64 native, `bash ci/gate.sh bench`, pdlang mode (ns/sample, min of 11 rounds; thumbv7em `.text` bytes)

| row | master | branch | change (spread) | .text master -> branch |
|---|---|---|---|---|
| FMI | 56.22 | 52.50 | -6.6% (0.5%) | 33962 -> 35430 |
| FMII | 74.26 | 68.36 | -7.9% (2.8%) | 33938 -> 34786 |
| FMIII | 64.40 | 57.99 | -10.0% (5.2%) | 37946 -> 38114 |
| FMIV | 72.24 | 70.02 | -3.1% (1.0%) | 35282 -> 35682 |
| FMV | 119.00 | 109.10 | -8.3% (0.6%) | 39002 -> 39486 |
| speed/test-00-fire | 83.02 | 80.32 | -3.3% (1.4%) | 13990 -> 14238 |
| r50_07_tabread_in_queue | 1.92 | 1.22 | -36.5% (1.5%) | 2186 -> 2394 |
| the other 16 rows | | | in spread | unchanged, except test-01-fire 13362 -> 13646, test-02-fire 4914 -> 5142, r4_sig_bp_step 1356 -> 944 |

Summed over the 23 rows: pdlang mode 1127.03 -> 1095.08 ns (-2.8%); hvcc mode +0.0% and libpd mode -0.0% (`.text`
identical on every row; libpd's r50_07 -4.3% is outside its 0.7% spread with identical code: run-to-run noise). The
bench's pdlang snr is unchanged on every row. `.text` grows by up to 4% (FMI +1468 bytes): the header and the per-run
loads. All rows: `35ea9b65:harness/evidence/pdlangblock-cycle141/compare.md`.

### Cortex-M4 / x86-64, `llvm-mca -iterations=100` on `pdlang_process`'s per-sample loop, pdlang mode (Total Cycles / 100)

| row | x86-64 master -> branch | Cortex-M4 master -> branch | instructions per iteration x86 / M4 |
|---|---|---|---|
| ACID_Groovebox | 404.3 -> 265.2 | 1140.0 -> 751.0 | 930 -> 662 / 1071 -> 685 |
| FascinationMachine II | 490.2 -> 435.4 | 2753.0 -> 1773.0 | 1211 -> 1093 / 1290 -> 1267 |
| r50_07_tabread_in_queue | 13.3 -> 7.3 | 64.0 -> 27.0 | 44 -> 22 / 60 -> 26 |
| p141b_host_metro_print (host + metro) | 10.1 -> 3.1 | 54.0 -> 46.0 | 35 -> 6 / 52 -> 45 |

An upper estimate (every block of the loop counted once, rare branches included); the cycle numbers need the OWL
cycle counter before anyone relies on them. The header (with the host split's division, behind a branch taken only
while a host message waits) runs once per run, not counted here. Full output:
`35ea9b65:harness/evidence/pdlangblock-cycle141/mca.log`.

## No SLP vectoriser at `-O2` / `-O3` (cycle 142, B126, operator decision K7)

`crates/pdlang-codegen/src/midend.rs`'s `PIPELINE_O2` / `PIPELINE_O3` no longer run `slp-vectorizer`, in every mode; `loop-vectorize` and
every other pass stay. In a per-sample body with feedback SLP packs unrelated scalars into vector lanes that wait on
their slowest lane across samples (35ea9b65:harness/evidence/fmivprof/); K7 plans the block loop for loop fission and pdlang's
own vector IR, not SLP. Without fast-math every float result stays IEEE-exact, so output does not move: pdref 250/250,
plibpd 45/45 and fmpd 7/7 rows the same as master in both libpd and pdlang mode, and all three gates PASS on both trees
(`gates.txt`, `moved.*.txt`). Master f0b0b836 vs branch cycle142/w2-noslp, shared 16-core AMD EPYC 9R14 (x86-64 with
AVX-512) dev box, image `pdlang-ci`. No Cortex-M hardware: the Cortex-M4 number is `.text` only.

### Commands

    sh 35ea9b65:harness/evidence/noslp-cycle142/bench.sh <master worktree> <branch worktree> <scratch> 35ea9b65:harness/evidence/noslp-cycle142
    python3 35ea9b65:harness/evidence/noslp-cycle142/compare.py > 35ea9b65:harness/evidence/noslp-cycle142/compare.md
    sh 35ea9b65:harness/evidence/noslp-cycle142/rebench.sh <master worktree> <branch worktree> <scratch> 35ea9b65:harness/evidence/noslp-cycle142
    python3 35ea9b65:harness/evidence/noslp-cycle142/rebench.py > 35ea9b65:harness/evidence/noslp-cycle142/rebench.md
    sh 35ea9b65:harness/evidence/noslp-cycle142/lop.sh <master worktree> <branch worktree> <scratch> 35ea9b65:harness/evidence/noslp-cycle142 > lop.txt
    ci/container.sh run sh 35ea9b65:harness/evidence/noslp-cycle142/objdiff.sh <scratch> <out> <patch.pd>...
    sh 35ea9b65:harness/evidence/noslp-cycle142/gates.sh <master worktree> <branch worktree> <scratch> 35ea9b65:harness/evidence/noslp-cycle142

### Cortex-M4 (thumbv7em `.text`)

Identical byte counts on every row in every mode (23 rows x 3 modes, `compare.md`): FPv4-SP has no float SIMD, so SLP
found nothing to pack there. The OWL target is unaffected; the change is an x86-64 (and wasm32) one.

### x86-64 native, `bash ci/gate.sh bench` (ns/sample, min of 11 rounds), rows that moved beyond their spread

| row | mode | master | branch | change (spread) |
|---|---|---|---|---|
| FMIV (FascinationMachineIV) | pdlang | 70.16 | 53.84 | -23.3% (0.7%) |
| FMIV | libpd | 57.29 | 55.47 | -3.2% (0.7%) |
| FMII | pdlang | 68.32 | 66.86 | -2.1% (1.1%) |
| speed/test-00-fire | hvcc / libpd / pdlang | 57.62 / 80.55 / 80.22 | 49.53 / 73.33 / 73.30 | -14.0% / -9.0% / -8.6% |
| speed/test-01-fire | hvcc / libpd / pdlang | 47.41 / 70.19 / 69.92 | 39.24 / 66.66 / 66.69 | -17.2% / -5.0% / -4.6% |
| speed/test-02-fire | libpd / pdlang | 17.96 / 17.87 | 16.97 / 16.92 | -5.5% / -5.3% |
| speed/test-03-fire | hvcc | 5.66 | 5.46 | -3.4% (0.4%) |
| speed/test-14-obj-osc | hvcc | 22.87 | 64.42 | **+181.7%** (0.2%) |
| FMI | libpd | 53.77 | 55.35 | **+3.0%** (0.5%) |
| FMV | libpd / pdlang | 109.17 / 109.02 | 116.37 / 116.29 | **+6.6% / +6.7%** (2.9% / 2.6%) |
| the other rows | every mode | | | in spread |

Summed over the 23 rows: hvcc mode 574.29 -> 598.20 ns (+4.2%, all of it test-14-obj-osc), libpd mode 1089.43 ->
1084.86 (-0.4%), pdlang mode 1095.01 -> 1074.29 (-1.9%). The re-bench of test-00-fire, test-14-obj-osc, test-15-obj-lop, FMI,
FMIV and FMV (`rebench.md`: 41 / 21 rounds, master and branch alternated twice) reproduces each change within 0.6
points, including FMI pdlang +1.9-2.2% (in spread in the first run). All rows: `35ea9b65:harness/evidence/noslp-cycle142/compare.md`.

The slowdowns are the other side of B126: rows of many independent identical kernels with no feedback between them are
what SLP is for. test-14-obj-osc is 50 parallel `osc~` (hvcc mode's table kernel): with SLP the x86-64 object packs
them into AVX-512 lanes (202 disassembly lines, 63 zmm / `vmovdqu64` lines); without it, 50 scalar copies (951 lines,
`vmulss` / `vaddss` / `vfmadd231ss`), `objdiff.txt`. In libpd / pdlang mode the same row is 279.7 ns on both trees.
FMV and FMI in the pd modes lose 3-7%; FMIV gains 23% in pdlang mode (the case B126 measured: 60.55 -> 57.86 ns at the
time, 70.16 -> 53.84 now, with `vd-float`).

### G4 (hvcc mode <= 1.00x hvcc -O2 ns/sample and <= hvcc's thumbv7em `.text`)

Every row passes in the first run (`compare.md`, G4 table); `.text` is unchanged and below hvcc's on every row.
test-14-obj-osc goes 0.092x -> 0.258x hvcc, still far under. The one row at the edge is test-15-obj-lop, which sits at
parity with hvcc on both trees, and its hvcc-mode code differs (463 -> 553 disassembly lines). 101 rounds, alternated
three times (`lop.txt`): ratio master 1.0012 / 1.0000 / 0.9981, branch 1.0017 / 0.9997 / 0.9994, median-round ratio
1.0011-1.0014 on both; branch / master ns 53.54 / 53.49, 53.51 / 53.53, 53.47 / 53.46, every pair inside the ~1%
spread. The change does not move the row measurably. Neither tree shows <= 1.00x in every run, so it stays where it
was before the change: at parity, as noisy as the measurement.

## OWL pedal (Cortex-M4F, 168 MHz), on-device cycles/sample (operator, 2026-11-14/15, pdlang 5fe23344, cycle 171)

First real Cortex-M4 hardware numbers (D16 lifted 2026-11-15). Measured on an OWL-PEDAL (OWL2, STM32F4) with
OpenWare `OWL Modular v22.2.0`, 48 kHz. The firmware reports CPU % = `cycles_per_block / blocksize /
ARM_CYCLES_PER_SAMPLE` (DWT `CYCCNT` across the patch's block call, `ARM_CYCLES_PER_SAMPLE = 168000000 / 48000 =
3500`), so cycles/sample = CPU % x 35 (resolution 35 cycles, spread about 3 points). The figure includes the
operator's OwlProgram wrapper (sends every declared input parameter every block, copies the buffers). Full write-up,
audio parity and the optimisation study: `docs/OWL-PROFILING.md` section 8.

### Commands

    pdlang -c --target=thumbv7em-none-eabihf -O2 -fcompat=<hvcc|pdlang> <patch.pd> -o patch.o
    make -C OwlProgram PATCHNAME=<n> PATCHCLASS=PdlangPatch PATCHFILE=PdlangPatch.hpp \
         PATCHSOURCE=<wrapper dir> LDSCRIPT=<fix/ld-data-align owl2.ld> LDLIBS="patch.o -lm" clean patch
    owlsend.py Build/patch.bin --listen 5     # upload, run, poll SYSEX_PROGRAM_STATS

### cycles/sample (CPU %), steady value

| patch | library sysex (hvcc < 0.17.3) | hvcc mode | pdlang mode |
|---|---|---|---|
| ACID_Groovebox | 1610 (46%) | 1365 (39%) | 1435 (41%) |
| Cloud_Delay | 2555 (73%) | 2065 (59%) | 1330 (38%) |
| Flanjoe | 1365 (39%) | 1120 (32%) | 1155 (33%) |
| Granular_Delay | 2870 (82%) | 2905 (83%) | 1995 (57%) |
| Jet_Engine | 1855 (53%) | 1505 (43%) | 1645 (47%) |
| Kick_Drum | 805 (23%) | 700 (20%) | 1015 (29%) |
| messydelay | - | 1295 (37%) | 1540 (44%) |
| PD_Phaser | 1470 (42%) | 1470 (42%) | 1050 (30%) |
| Wavefolder | 3220 (92%) | 2380 (68%) | 2100 (60%) |
| Lich_Margot_Chorus | 2660 (76%) | 1890 (54%) | 1785 (51%) |
| MonoLooper | 595 (17%) | 840 (24%) | 700 (20%) |
| GlitchyMonoLooper | 700 (20%) | 945 (27%) | 735 (21%) |
| PD_Sampler_Looper_tutorial | 560 (16%) | 700 (20%) | 525 (15%) |
| Desktop_Sampler | 455 (13%) | 525 (15%) | 455 (13%) |

- Unchanged from cycle 142 within the spread (cycles 143-171 target no performance).
- Cycle 159's tabread4~ f32 split (B125) measured: MonoLooper 1085 -> 700 cycles/sample, GlitchyMonoLooper
  1155 -> 735 (pdlang mode).
- The library column is server builds with an older hvcc, not G4's reference. Local hvcc 0.17.3 builds of
  `r Channel-X` patches need the c2owl default fix (`harness/owl/README.md`, `docs/OWL-PROFILING.md` section 8.3).
- On-device audio parity (USB capture): every generator probe sits at the 16-bit transport floor (84-93 dB) in both
  modes, equal to the native render and libpd (`docs/OWL-PROFILING.md` section 8.2). These are the first measured
  Cortex-M4 cycle counts; where other sections of this file say "no hardware / llvm-mca estimate", this run is the
  hardware check for the patches it covers.

## Cortex-M runtime unrolling

hvcc's `tests/pd/signal/test-osc.pd` in hvcc mode had 1382 bytes of thumbv7em `.text` against hvcc's 1056 bytes of
patch code: the one G4 `.text` row over hvcc. The cause is LLVM's loop unroller, asked by Arm's cost model
(`getUnrollingPreferences`, on every M-class core: runtime unrolling by 4 with the remainder unrolled too) to unroll a
small loop of a run-time trip count: the sample loop's body is in the object 7 times, a 4-sample body and 3
straight-line remainder samples. LLVM 23.1.4's `opt` with pdlang's `-O2` pipeline text on the loop's `-O0` IR prints
`unrolled loop by a factor of 4 with run-time trip count (remainder unrolled)` for thumbv7em cortex-m4 and no unroll
for x86-64; `-unroll-runtime=false` takes `pdlang_process` from 1128 to 204 bytes. a5defd8f marked the lowering's
sample loops `llvm.loop.unroll.runtime.disable` on thumbv7em (`midend::no_runtime_unroll`), which met the `.text`
clause and cost device cycles (the operator's Genius table, hvcc mode: osc~ on the M4 5,112 cycles a block against
hvcc's 4,824). The driver's `-fsample-unroll=1|2|4|8` (docs/CLI.md) now sets the most a sample loop is
runtime-unrolled by on thumbv7em, 4 by default at `-O1` .. `-O3` and 1 at `-Os` ("`-fsample-unroll=`" below): a loop of a constant trip count (a full
tick run) is unrolled as the cost model says at every value, a native or wasm32 object does not change, and the
output does not move (only branch metadata changes).

How it grew, test-osc's hvcc-mode `.text` (every `.text*` section, as `bench_pd.py` sums it) by commit, each built
with the current image (LLVM 23.1.4):

| commit | `.text` | `pdlang_process` | change |
|---|---|---|---|
| e1befcb9 (the mid-end's merge) | 664 | 556 | the pipeline runtime-unrolls the loop already (328 before the mid-end) |
| 3d01c286 | 806 | 556 | the block API: `pdlang_init_blocks` (104) and `pdlang_block_info` (38) |
| 4fd775ee | 1414 | 1164 | `noalias` ctx and alias scopes on the process function (state stays in registers across samples); the unrolled loop doubled |
| 99806477 (base) | 1382 | 1132 | |
| a5defd8f | 454 | 204 | the loop once |
| `-fsample-unroll=2` | 700 | 516 | a 2-sample body and 1 remainder sample (base abe30852: 396 / 212 at 1) |
| `-fsample-unroll=4` (the default) | 1324 | 1132 | the cost model's own unroll, a 4-sample body and 3 remainder samples; `-Os`: 384 |

Options measured (each on all 23 bench rows in 3 modes and the 54 gated OWL patches): the hint on the plain `i < n`
loops only (`i.check`) or on every sample loop (also the pd modes' tick-run and block loops and their part paths)
gave the same objects on every row; `llvm.loop.unroll.count 2` in place of the hint forces unrolling on loops the cost
model leaves alone (`speed/test-00-fire` 10702 -> 22914 bytes in hvcc mode) and was dropped. The hint is on every
sample loop in every mode: the pd modes' objects shrink on the same rows and the OWL builds do not move.

### `-fsample-unroll=`

`midend::run_unroll`: at 1 every sample loop is marked as a5defd8f marked it; at 4 none is marked (the cost model's
own unroll, never by more than 4); at 2 and 8 the pipeline first runs on a copy of the module with each sample loop
tagged, and the loops it runtime-unrolled there (an `<header>.epil` remainder) get `llvm.loop.unroll.count 2` (8), the
others the runtime-disable hint (`midend::cap_runtime_unroll`). The count alone is a pragma LLVM obeys whatever the
cost model says (MEASURED, cortex-m4 hvcc mode, every sample loop marked `count 2`: `speed/test-00-fire` 10812 ->
23024 bytes, an `[osc~] -> [exp~]` probe 308 -> 516; the copy-first form leaves both at 10812 and 308: the loop's
`expf` call keeps it rolled), so it goes only where the cost model unrolls; the extra pipeline run is the cost, on
thumbv7em objects at 2 and 8 only.

The default is 4 at `-O1` .. `-O3` (`midend::DEFAULT_SAMPLE_UNROLL`) and 1 at `-Os`. G4's `.text` clause is read on
an `-Os` build and its speed clause on the default build (the operator's change to G4 and DEL3), so the default is
chosen for device speed. The operator's device measurements (Genius, hvcc mode, a5defd8f with the count set at the IR
level on the sample loops of small probes; cycles a block): at 2 hvcc-mode osc~ on the M4 takes 4,479 cycles against
hvcc's 4,824 (5,112 at 1), and on the M7 2 leaves speed unused (hip~ 2,502 at 2, 1,985 at 4). Against 8 and 16 (the
operator's table, `.text` of each probe's object at 4 / 8 / 16):

| probe | M7 4 | M7 8 | M7 16 | M4 4 | M4 8 | M4 16 | M7 bytes 4 / 8 / 16 |
|---|---|---|---|---|---|---|---|
| lop~ | 1,740 | 1,660 | 1,946 | 2,545 | 2,504 | 2,478 | 732 / 1,156 / 1,996 |
| hip~ | 1,985 | 1,807 | 1,987 | 2,966 | 2,909 | 2,876 | 780 / 1,244 / 2,140 |
| bp~ | 2,786 | 2,896 | 2,874 | 3,875 | 3,233 | 3,043 | 988 / 1,684 / 2,892 |
| vd~ | 7,615 | 7,854 | 7,964 | 19,085 | 18,757 | 18,749 | 2,399 / 4,335 / 8,495 |
| osc~ | 2,650 | 2,593 | 2,770 | 4,428 | 4,374 | 4,359 | 876 / 1,516 / 2,756 |
| clip~ | 1,351 | 1,367 | 1,466 | 3,956 | 3,911 | 3,897 | 644 / 1,060 / 1,908 |

The operator's reading: on the M7, 8 is mixed against 4 (hip~ 9% and lop~ 5% faster, bp~ and vd~ 3-4% slower; the
six probes' sum within 0.3%) and 16 is slower than 8 almost everywhere; on the M4 larger unrolls help by 1-3%, except
bp~ (17% faster at 8). N=4 is the best overall on the M7 and close to the best on the M4; 8 adds 416-2,360 bytes over
4 per probe, and 16 is not worth its size anywhere. So 4. Why the larger unrolls are slower on the M7 is not measured.

At the default, the default build's thumbv7em `.text` is above hvcc's patch code on test-osc only (1324 / 1328 bytes on
cortex-m4 / cortex-m7 against 1056; 700 / 688 at 2), as the table below shows; every `-Os` build is within it (G4,
"`-fsample-unroll=` default 4: G4 on `-Os`" below).

thumbv7em `.text` (every `.text*` section, as `bench_pd.py`), hvcc mode, the bench's flags with `-mcpu=` and
`-fsample-unroll=` added; hvcc's patch code from the G4 table below (base abe30852; the base's objects are
byte-identical to `-fsample-unroll=1`'s on every row, mode and CPU, 138 objects):

| row | M4 1 | M4 2 | M4 4 | M7 1 | M7 2 | M7 4 | hvcc (patch) | 2 <= hvcc | 4 <= hvcc |
|---|---|---|---|---|---|---|---|---|---|
| test-osc | 396 | 700 | 1324 | 376 | 688 | 1328 | 1056 | yes | NO |
| speed/test-00-fire | 10812 | 10812 | 10812 | 10760 | 10760 | 10760 | 33196 | yes | yes |
| speed/test-01-fire | 9532 | 9532 | 9532 | 9056 | 9056 | 9056 | 32920 | yes | yes |
| speed/test-02-fire | 3520 | 3520 | 3520 | 3264 | 3264 | 3264 | 10796 | yes | yes |
| speed/test-03-fire | 952 | 1504 | 1504 | 784 | 1120 | 1120 | 4532 | yes | yes |
| speed/test-10-obj-add | 108 | 148 | 188 | 120 | 160 | 200 | 812 | yes | yes |
| speed/test-11-obj-bp | 5936 | 5936 | 5936 | 6072 | 6072 | 6072 | 62044 | yes | yes |
| speed/test-12-obj-mul | 108 | 152 | 192 | 120 | 160 | 200 | 816 | yes | yes |
| speed/test-13-obj-noise | 192 | 296 | 476 | 192 | 304 | 480 | 17992 | yes | yes |
| speed/test-14-obj-osc | 4456 | 4456 | 4456 | 4696 | 4696 | 4696 | 5888 | yes | yes |
| speed/test-15-obj-lop | 3212 | 3212 | 3212 | 3112 | 3112 | 3112 | 28760 | yes | yes |
| verbatim_test-wrap | 244 | 396 | 660 | 224 | 344 | 576 | 988 | yes | yes |
| d1_dac2 | 300 | 484 | 812 | 288 | 472 | 808 | 1044 | yes | yes |
| j2_cos_hip | 672 | 1156 | 1156 | 576 | 984 | 984 | 1948 | yes | yes |
| verbatim_test-noise | 192 | 296 | 476 | 192 | 304 | 480 | 1288 | yes | yes |
| p2_tiny | 504 | 824 | 1304 | 448 | 768 | 1264 | 3468 | yes | yes |
| r4_sig_bp_step | 680 | 952 | 1460 | 624 | 624 | 624 | 3472 | yes | yes |
| r50_07_tabread_in_queue | 1648 | 1648 | 1648 | 1648 | 1648 | 1648 | 2372 | yes | yes |
| FMI | 19720 | 19720 | 19720 | 18464 | 18464 | 18464 | 42304 | yes | yes |
| FMII | 20456 | 20456 | 20456 | 19392 | 19392 | 19392 | 46804 | yes | yes |
| FMIII | 18396 | 18396 | 18396 | 17384 | 17384 | 17384 | 38800 | yes | yes |
| FMIV | 18652 | 18652 | 18652 | 19720 | 19720 | 19720 | 42528 | yes | yes |
| FMV | 15936 | 15936 | 15936 | 14992 | 14992 | 14992 | 31124 | yes | yes |
| total | 136624 | 139184 | 141828 | 132504 | 134488 | 136624 | | | |

The pd modes' totals over the same rows (M4 1 / 2 / 4, M7 1 / 2 / 4): libpd 195844 / 196292 / 196972, 182936 /
183336 / 183976; pdlang 221704 / 222884 / 224828, 206056 / 207160 / 209032. The 54 gated OWL patches (OwlProgram's
flags, `llvm-size`), every one built at every value, summed `.text` the same at 1, 2 and 4 in each mode: cortex-m4
hvcc 385383, libpd 796202, pdlang 828926; cortex-m7 369687, 760806, 799454 (no OWL sample loop is runtime-unrolled
by the cost model). `bash ci/gate.sh bench` at 2, with `.text` read on the default build: every hvcc-mode row `.text <= hvcc patch` yes, every
ns/sample `<= hvcc` yes (native objects do not move). The scripts and logs: the loop's evidence
`cycle358-worker2-43w59uwz/`.

`-fsample-unroll=8` goes through the same trial copy with the count 8: a loop the cost model runtime-unrolls gets
`llvm.loop.unroll.count 8` (8 is above the cost model's own 4, but still only its loops get it), so the loop is in the
object 15 times, an 8-sample body and 7 straight-line remainder samples (test-osc's `pdlang_process`: 30 `dac~`
stores against 14 at 4; `midend::tests::thumbv7em_sample_loop_unrolls_by_8`). A loop the cost model leaves rolled
stays rolled (`thumbv7em_sample_unroll_never_forces_a_loop`, `exp~`'s `expf`: the same object at 1, 2, 4 and 8), as
on every row below whose `.text` is the same at 1 and 4. Each doubling of the value roughly doubles a loop's code
(2N - 1 copies of its body); a loop the cost model unrolls by only 2 (the rows equal at 2 and 4) grows about 3x from
4 to 8. thumbv7em `.text` (every `.text*` section, as `bench_pd.py`; the bench's flags with `-mcpu=` and
`-fsample-unroll=` added), hvcc mode, every row whose `.text` moves with the value, plus one that does not; hvcc's
patch code from the G4 table below:

| row | M4 1 | M4 2 | M4 4 | M4 8 | M7 1 | M7 2 | M7 4 | M7 8 | hvcc (patch) | 8 <= hvcc (M4 / M7) |
|---|---|---|---|---|---|---|---|---|---|---|
| test-osc | 396 | 700 | 1324 | 2432 | 376 | 688 | 1328 | 2456 | 1056 | NO / NO |
| speed/test-03-fire | 952 | 1504 | 1504 | 4552 | 784 | 1120 | 1120 | 3224 | 4532 | NO / yes |
| speed/test-10-obj-add | 108 | 148 | 188 | 280 | 120 | 160 | 200 | 288 | 812 | yes / yes |
| speed/test-12-obj-mul | 108 | 152 | 192 | 284 | 120 | 160 | 200 | 296 | 816 | yes / yes |
| speed/test-13-obj-noise | 192 | 296 | 476 | 844 | 192 | 304 | 480 | 856 | 17992 | yes / yes |
| verbatim_test-wrap | 244 | 396 | 660 | 1128 | 224 | 344 | 576 | 1032 | 988 | NO / NO |
| d1_dac2 | 300 | 484 | 812 | 1436 | 288 | 472 | 808 | 1464 | 1044 | NO / NO |
| j2_cos_hip | 672 | 1156 | 1156 | 3852 | 576 | 984 | 984 | 3240 | 1948 | NO / NO |
| verbatim_test-noise | 192 | 296 | 476 | 844 | 192 | 304 | 480 | 856 | 1288 | yes / yes |
| p2_tiny | 504 | 824 | 1304 | 2276 | 448 | 768 | 1264 | 2296 | 3468 | yes / yes |
| r4_sig_bp_step | 680 | 952 | 1460 | 2472 | 624 | 624 | 624 | 624 | 3472 | yes / yes |
| speed/test-00-fire | 10812 | 10812 | 10812 | 10812 | 10760 | 10760 | 10760 | 10760 | 33196 | yes / yes |
| total (18 rows) | 43464 | 46024 | 48668 | 59516 | 42552 | 44536 | 46672 | 55240 | | |

The total is over the 18 non-FM rows of the table above (the 6 rows not listed are the same at every value); the 5
FM rows are the same at 1 and 8 on both CPUs. The 1, 2 and 4 columns are the table above's, measured again on this
build. Device cycles at 8 are the operator's (Genius, hvcc mode, a5defd8f with the count set at the IR level on six
probes' sample loops, cycles a block, 4 -> 8): on the M7 mixed (hip~ 1,985 -> 1,807, -9.0%; lop~ -4.6%; bp~ +3.9%;
vd~ +3.1%; summed over the six probes within 0.3%), on the M4 1-2% fewer on most probes and bp~ 3,875 -> 3,233
(-16.6%); the probes' objects grew 416-2,360 bytes from 4 to 8. 16 (not accepted) was slower than 8 on the M7 on
every probe but bp~. The script and log: the loop's evidence `cycle360-worker4-q4vjj0dt/` (`bench_text.py`,
`bench_text.log`, `bench_text_fm.log`).

### `-fsample-unroll=` default 4: G4 on `-Os`

`bench_pd.py` (and `bench_fm.py`, through it) builds each row's hvcc-mode thumbv7em object twice: the default build
(the `.text pdlang-hvcc` columns, tracked) and `-Os` (`bench_pd.OS_COL`, `pdlang-hvcc-Os`), which the "hvcc mode vs
hvcc (G4)" table reads for `.text -Os <= hvcc patch`; its ns/sample stays the default build's. `bash ci/gate.sh bench`
at the default 4 (thumbv7em with no `-mcpu=`, as the bench; bytes; hvcc's patch part from `Heavy_heavy*`):

| row | `.text` `-Os` | `.text` default build | hvcc (patch) | `-Os` <= hvcc patch | ns <= hvcc |
|---|---|---|---|---|---|
| test-osc | 384 | 1324 | 1056 | yes | yes |
| speed/test-00-fire | 7494 | 10812 | 33196 | yes | yes |
| speed/test-01-fire | 8954 | 9532 | 32920 | yes | yes |
| speed/test-02-fire | 3214 | 3520 | 10796 | yes | yes |
| speed/test-03-fire | 934 | 1504 | 4532 | yes | yes |
| speed/test-10-obj-add | 92 | 188 | 812 | yes | yes |
| speed/test-11-obj-bp | 5916 | 5936 | 62044 | yes | yes |
| speed/test-12-obj-mul | 88 | 192 | 816 | yes | yes |
| speed/test-13-obj-noise | 172 | 476 | 17992 | yes | yes |
| speed/test-14-obj-osc | 4432 | 4456 | 5888 | yes | yes |
| speed/test-15-obj-lop | 3194 | 3212 | 28760 | yes | yes |
| verbatim_test-wrap | 228 | 660 | 988 | yes | yes |
| d1_dac2 | 284 | 812 | 1044 | yes | yes |
| j2_cos_hip | 658 | 1156 | 1948 | yes | yes |
| verbatim_test-noise | 172 | 476 | 1288 | yes | yes |
| p2_tiny | 490 | 1304 | 3468 | yes | yes |
| r4_sig_bp_step | 668 | 1460 | 3472 | yes | yes |
| r50_07_tabread_in_queue | 1514 | 1648 | 2372 | yes | yes |
| FMI | 18840 | 19720 | 42304 | yes | yes |
| FMII | 19724 | 20456 | 46804 | yes | yes |
| FMIII | 17510 | 18396 | 38800 | yes | yes |
| FMIV | 17768 | 18652 | 42528 | yes | yes |
| FMV | 15432 | 15936 | 31124 | yes | yes |

Every hvcc-mode row meets both G4 clauses: `.text` on `-Os` and ns/sample on the default build (native objects do
not move with the unroll). The default build is over hvcc's patch code on test-osc only. With `-mcpu=`, test-osc's
default build is byte-identical to `-fsample-unroll=4`'s: 1324 / 1328 bytes (cortex-m4 / cortex-m7), 700 / 688 at 2,
384 / 360 at `-Os`. The logs and script: the loop's evidence `cycle369-worker4-15u6hnh8/` (`bench_pd.log`,
`bench_fm.log`, `osc_sizes.sh`, `osc_sizes.log`).

### `-Os`

`-Os` (docs/CLI.md) is clang's `-Os` on LLVM 23.1.4: the `-O2` pipeline text (`opt` refuses `default<Os>`; clang's
`-Os` prints the same `-print-pipeline-passes` text as its `-O2`, x86-64 and thumbv7em) with every defined function
marked `optsize`, plus pdlang's size choices: no full-tick copy of a tick run (`midend::split_tick_runs`) and the
sample-loop unroll 1 unless `-fsample-unroll=` is given. With `optsize` Arm's cost model runtime-unrolls no loop, so
an `-Os` object is the same at every `-fsample-unroll=` value. test-osc's hvcc-mode thumbv7em `.text` (every
`.text*` section; the unit test `midend::tests::thumbv7em_os_is_no_larger_than_hvcc` pins `-Os <= 1056` and
`-Os <= -O2 -fsample-unroll=1`):

| CPU | `-O2` (the default, unroll 4) | `-O2 -fsample-unroll=2` | `-O2 -fsample-unroll=1` | `-Os` | hvcc (patch) |
|---|---|---|---|---|---|
| cortex-m4 | 1324 | 700 | 396 | 384 | 1056 |
| cortex-m7 | 1328 | 688 | 376 | 360 | 1056 |

The tables below are a5defd8f's measurement (the loops rolled, today's `-fsample-unroll=1`).

### Commands

```
bash ci/gate.sh bench                                                             # the G4 table below
ci/container.sh run sh measure_owl.sh pick.txt OUT base=<base pdlang> branch=<pdlang>   # 54 OWL patches, M4
ci/container.sh run sh census.sh <pdlang> cortex-m4|cortex-m7 OUT                 # harness/loop_census.py, the rows below
python3 census_cmp.py <base census.tsv> <branch census.tsv>
```

(the scripts and logs: the loop's evidence `cycle353-worker2-fhfh5q2i/`). Base: 99806477, release builds.

### G4 (hvcc mode vs hvcc), `bash ci/gate.sh bench`, after

| row | pdlang-hvcc ns/s | hvcc-O2 ns/s | `.text` pdlang-hvcc before / after | `.text` hvcc (patch) | `.text` <= hvcc patch |
|---|---|---|---|---|---|
| test-osc | 0.39 | 10.40 | 1382 / 454 | 11016 (1056) | yes |
| speed/test-00-fire | 49.53 | 65.31 | 10702 / 10702 | 46200 (33196) | yes |
| speed/test-01-fire | 39.36 | 50.18 | 9750 / 9750 | 45712 (32920) | yes |
| speed/test-02-fire | 9.57 | 20.69 | 3506 / 3506 | 23652 (10796) | yes |
| speed/test-03-fire | 3.38 | 9.56 | 1860 / 1308 | 16700 (4532) | yes |
| speed/test-10-obj-add | 0.12 | 0.93 | 158 / 78 | 10372 (812) | yes |
| speed/test-11-obj-bp | 174.15 | 183.52 | 5906 / 5906 | 73804 (62044) | yes |
| speed/test-12-obj-mul | 0.13 | 0.93 | 162 / 78 | 10376 (816) | yes |
| speed/test-13-obj-noise | 0.56 | 14.35 | 442 / 158 | 29156 (17992) | yes |
| speed/test-14-obj-osc | 64.28 | 249.42 | 4470 / 4470 | 15848 (5888) | yes |
| speed/test-15-obj-lop | 44.80 | 53.67 | 3182 / 3182 | 39768 (28760) | yes |
| verbatim_test-wrap | 0.16 | 2.38 | 654 / 238 | 10948 (988) | yes |
| d1_dac2 | 0.24 | 5.52 | 830 / 318 | 11004 (1044) | yes |
| j2_cos_hip | 4.50 | 11.46 | 1340 / 852 | 13356 (1948) | yes |
| verbatim_test-noise | 0.56 | 2.69 | 442 / 158 | 12452 (1288) | yes |
| p2_tiny | 2.73 | 82.30 | 1482 / 682 | 16040 (3468) | yes |
| r4_sig_bp_step | 2.47 | 7.19 | 1734 / 950 | 15672 (3472) | yes |
| r50_07_tabread_in_queue | 1.43 | 6.40 | 1908 / 1908 | 14696 (2372) | yes |
| FMI | 22.53 | 69.56 | 23906 / 23906 | 55844 (42304) | yes |
| FMII | 45.92 | 102.82 | 24634 / 24634 | 60468 (46804) | yes |
| FMIII | 31.96 | 80.72 | 22534 / 22534 | 52512 (38800) | yes |
| FMIV | 21.61 | 66.49 | 22662 / 22662 | 56952 (42528) | yes |
| FMV | 57.48 | 87.35 | 19242 / 19242 | 44860 (31124) | yes |

"before" is the previous bench run on the base's code (the loop's evidence `cycle352-curator-yj8681wv/bench-full.log`);
its hvcc-mode ns/sample are the same within their spread (native objects do not change).

### thumbv7em `.text` bytes of the bench rows, before -> after (the bench's flags; one number: unchanged)

| row | hvcc | libpd | pdlang |
|---|---|---|---|
| test-osc | 1382 -> 454 | 1544 | 1360 -> 544 |
| speed/test-00-fire | 10702 | 14542 | 15326 |
| speed/test-01-fire | 9750 | 12126 | 13222 |
| speed/test-02-fire | 3506 | 4718 | 5198 |
| speed/test-03-fire | 1860 -> 1308 | 1708 | 1708 |
| speed/test-10-obj-add | 158 -> 78 | 158 -> 78 | 158 -> 78 |
| speed/test-11-obj-bp | 5906 | 9338 | 9338 |
| speed/test-12-obj-mul | 162 -> 78 | 162 -> 78 | 162 -> 78 |
| speed/test-13-obj-noise | 442 -> 158 | 470 -> 174 | 470 -> 174 |
| speed/test-14-obj-osc | 4470 | 11310 | 11310 |
| speed/test-15-obj-lop | 3182 | 5022 | 5022 |
| verbatim_test-wrap | 654 -> 238 | 878 -> 502 | 878 -> 502 |
| d1_dac2 | 830 -> 318 | 948 | 868 -> 404 |
| j2_cos_hip | 1340 -> 852 | 1764 | 1648 |
| verbatim_test-noise | 442 -> 158 | 470 -> 174 | 470 -> 174 |
| p2_tiny | 1482 -> 682 | 1354 | 1498 -> 786 |
| r4_sig_bp_step | 1734 -> 950 | 1316 | 1458 |
| r50_07_tabread_in_queue | 1908 | 2006 | 1910 |

### The 54 gated OWL patches, cortex-m4, OwlProgram's flags, summed `.text` (llvm-size)

| mode | before | after |
|---|---|---|
| hvcc | 564507 | 564507 |
| libpd | 874446 | 874446 |
| pdlang | 906838 | 906838 |

All 162 objects are byte-identical: no OWL patch's sample loop was runtime-unrolled before (each holds a call or is
over the cost model's size limit).

### Loop census: asm instructions per sample, before -> after (`harness/loop_census.py`, one number: unchanged)

A static count of the sample loop's instructions over its unroll factor, so the loop's own add / compare / branch
count once a sample now, not once in 4. `*`: more than 5% worse.

| probe | hvcc M4 | libpd M4 | pdlang M4 | hvcc M7 | libpd M7 | pdlang M7 |
|---|---|---|---|---|---|---|
| test-osc | 34.5 -> 36 | 39.5 | 33.25 -> 32 | 34.5 -> 36 | 36 | 31.25 -> 30 |
| test-00-fire | 781 | 576 | 563 | 756 | 553 | 536 |
| test-01-fire | 579 | 531 | 532 | 563 | 473 | 455 |
| test-02-fire | 181 | 141 | 140 | 160 | 132 | 132 |
| test-03-fire | 61.5 -> 62 | 57.5 | 57.5 | 37 -> 44* | 46 | 42 |
| test-10-obj-add | 2.75 -> 4* | 2.75 -> 4* | 2.75 -> 4* | 2.75 -> 4* | 2.75 -> 4* | 2.75 -> 4* |
| test-11-obj-bp | 981 | 697 | 697 | 992 | 581 | 581 |
| test-12-obj-mul | 2.75 -> 4* | 2.75 -> 4* | 2.75 -> 4* | 2.75 -> 4* | 2.75 -> 4* | 2.75 -> 4* |
| test-13-obj-noise | 8.25 -> 11* | 10.25 -> 13* | 10.25 -> 13* | 8.5 -> 12* | 10.5 -> 14* | 10.5 -> 14* |
| test-14-obj-osc | 1065 | 2259 | 2259 | 1137 | 2013 | 2013 |
| test-15-obj-lop | 303 | 308 | 308 | 281 | 291 | 291 |
| test-wrap | 15.75 -> 16 | 13.75 -> 14 | 13.75 -> 14 | 13 -> 16* | 11 -> 14* | 11 -> 14* |
| d1_dac2 | 18.5 -> 20* | 19.5 | 17.25 -> 18 | 18.75 -> 21* | 18.5 | 16.25 -> 17 |
| j2_cos_hip | 56 -> 52 | 53.5 | 52 | 44 -> 47* | 48.5 | 47 |
| test-noise | 8.25 -> 11* | 10.25 -> 13* | 10.25 -> 13* | 8.5 -> 12* | 10.5 -> 14* | 10.5 -> 14* |
| p2_tiny | 36.25 -> 39* | 42 | 34.25 -> 37* | 36.25 -> 39* | 41 | 33.25 -> 36* |
| r4_sig_bp_step | 34.5 -> 43* | 21 | 21 | 39 | 16 | 16 |
| r50_07_tabread_in_queue | 39 | 19.75 | 20 | 39 | 18.5 | 19 |
| pdev_clip | 33 -> 32 | 41.5 | 37.25 -> 38 | 29 -> 31* | 35.5 | 28.5 -> 29 |
| pdev_combo | 131 | 315 | 312 | 119 | 300 | 282 |
| pdev_delay | 28.25 -> 30* | 31.25 -> 34* | 31.25 -> 34* | 29.25 -> 31* | 32.25 -> 35* | 32.25 -> 35* |
| pdev_hip | 19.5 -> 24* | 29 | 29 | 18.75 -> 24* | 26 | 26 |
| pdev_line | 38 | 22 | 22 | 37 | 21 | 21 |
| pdev_lop | 29.25 -> 31* | 34 | 32 | 28.5 -> 32* | 35 | 29.5 |
| pdev_noise | 15.25 -> 18* | 19.25 -> 22* | 19.25 -> 22* | 15.5 -> 19* | 19.5 -> 23* | 19.5 -> 23* |
| pdev_osc | 26.25 -> 28* | 31.5 | 27.5 -> 28 | 26.5 -> 29* | 30.25 | 26.5 -> 27 |
| pdev_param | 45 | 31 | 31 | 49 | 30.75 | 29.5 |
| pdev_phase | 60 | 30.5 | 58 | 58 | 30.25 | 58 |
| pdev_phasor | 17.25 -> 19* | 16.75 -> 19* | 16.75 -> 19* | 18.25 -> 20* | 17.25 -> 20* | 17.25 -> 20* |
| pdev_phhip | 21.5 -> 25* | 27 | 27 | 21.25 -> 25* | 24 | 24 |
| pdev_random | 32 | 16 | 16 | 32 | 17 | 17 |
| pdev_table | 112 | 118 | 111 | 109 | 112 | 104 |
| pdev_vcf | 84.5 -> 79 | 250 | 251 | 74 -> 70 | 241 | 238 |

The device specs (`+fmath=host+fprecision=single`) move as their plain spec, but `pdev_vcf` in hvcc mode (79 / 70
before and after). Rows more than 5% worse, by name: test-03-fire (hvcc, M7), test-10-obj-add and test-12-obj-mul
(every mode), test-13-obj-noise and test-noise (every mode), test-wrap (every mode, M7), d1_dac2 (hvcc), j2_cos_hip
(hvcc, M7), p2_tiny (hvcc, pdlang), r4_sig_bp_step (hvcc, M4), pdev_clip (hvcc, M7), pdev_delay (every mode),
pdev_hip, pdev_lop, pdev_osc and pdev_phhip (hvcc), pdev_noise and pdev_phasor (every mode). Each is a loop of at
most 45 instructions a sample, where the loop control is a large share; no OWL patch's loop moved.

## Every entry point in every object; no second block init

Every ctx object now defines the ten entry points of `pdlang.h`, a stub for each the patch does not use, and
`pdlang_init` calls `pdlang_init_blocks` through a `noinline` call site in place of holding an inlined copy of the
block init (STATE-ABI.md "Entry points"; docs/OWL-PROFILING.md section 28 has the stubs' sizes). The sample loop does
not change: the release irdiffs of every mode, `--all`, differ only by the stubs and the init call, the render kinds
identical. A small patch grows by its stubs (about 30 B); a patch whose `pdlang_init` held the inlined init shrinks.

### Commands

```
bash ci/gate.sh bench                      # on the base's worktree, then on this change's (each its own CARGO_TARGET_DIR)
```

(the logs: the loop's evidence `cycle355-worker1-ho7k5ao9/bench/{base,branch}-full.log`). Base: 92b92d1c, release builds.

### G4 (hvcc mode vs hvcc), `bash ci/gate.sh bench`, after

Every one of the 23 rows has `ns <= hvcc` and `.text <= hvcc patch` yes; the hvcc-mode ns/sample are the base's within
their spread (the sample loop's code does not change).

| row | pdlang-hvcc ns/s | hvcc-O2 ns/s | `.text` pdlang-hvcc | `.text` hvcc (patch) | `.text` <= hvcc patch |
|---|---|---|---|---|---|
| test-osc | 0.39 | 10.39 | 396 | 11016 (1056) | yes |
| speed/test-00-fire | 49.46 | 65.26 | 10812 | 46200 (33196) | yes |
| speed/test-01-fire | 39.35 | 50.18 | 9532 | 45712 (32920) | yes |
| speed/test-02-fire | 9.57 | 20.70 | 3520 | 23652 (10796) | yes |
| speed/test-03-fire | 3.40 | 9.56 | 952 | 16700 (4532) | yes |
| speed/test-10-obj-add | 0.12 | 0.93 | 108 | 10372 (812) | yes |
| speed/test-11-obj-bp | 174.35 | 183.09 | 5936 | 73804 (62044) | yes |
| speed/test-12-obj-mul | 0.12 | 0.93 | 108 | 10376 (816) | yes |
| speed/test-13-obj-noise | 0.56 | 14.35 | 192 | 29156 (17992) | yes |
| speed/test-14-obj-osc | 64.28 | 249.45 | 4456 | 15848 (5888) | yes |
| speed/test-15-obj-lop | 44.79 | 53.65 | 3212 | 39768 (28760) | yes |
| verbatim_test-wrap | 0.16 | 2.38 | 244 | 10948 (988) | yes |
| d1_dac2 | 0.24 | 5.52 | 300 | 11004 (1044) | yes |
| j2_cos_hip | 4.50 | 11.46 | 672 | 13356 (1948) | yes |
| verbatim_test-noise | 0.56 | 2.68 | 192 | 12452 (1288) | yes |
| p2_tiny | 2.73 | 83.34 | 504 | 16040 (3468) | yes |
| r4_sig_bp_step | 2.47 | 7.18 | 680 | 15672 (3472) | yes |
| r50_07_tabread_in_queue | 1.43 | 6.40 | 1648 | 14696 (2372) | yes |
| FMI | 22.53 | 69.53 | 19720 | 55844 (42304) | yes |
| FMII | 47.38 | 94.91 | 20456 | 60468 (46804) | yes |
| FMIII | 32.04 | 80.90 | 18396 | 52512 (38800) | yes |
| FMIV | 21.57 | 66.99 | 18652 | 56952 (42528) | yes |
| FMV | 57.55 | 87.33 | 15936 | 44860 (31124) | yes |

### thumbv7em `.text` bytes of the bench rows, base -> after (the bench's flags)

| row | hvcc | libpd | pdlang |
|---|---|---|---|
| test-osc | 454 -> 396 | 1544 -> 1332 | 544 -> 432 |
| speed/test-00-fire | 10782 -> 10812 | 14558 -> 14588 | 15326 -> 15356 |
| speed/test-01-fire | 9502 -> 9532 | 12126 -> 12156 | 13222 -> 13252 |
| speed/test-02-fire | 3490 -> 3520 | 4718 -> 4748 | 5198 -> 5228 |
| speed/test-03-fire | 1308 -> 952 | 1708 -> 1736 | 1708 -> 1736 |
| speed/test-10-obj-add | 78 -> 108 | 78 -> 108 | 78 -> 108 |
| speed/test-11-obj-bp | 5906 -> 5936 | 9338 -> 9368 | 9338 -> 9368 |
| speed/test-12-obj-mul | 78 -> 108 | 78 -> 108 | 78 -> 108 |
| speed/test-13-obj-noise | 158 -> 192 | 174 -> 208 | 174 -> 208 |
| speed/test-14-obj-osc | 4470 -> 4456 | 11310 -> 11340 | 11310 -> 11340 |
| speed/test-15-obj-lop | 3182 -> 3212 | 5022 -> 5052 | 5022 -> 5052 |
| verbatim_test-wrap | 238 -> 244 | 502 -> 372 | 502 -> 372 |
| d1_dac2 | 318 -> 300 | 948 -> 832 | 404 -> 332 |
| j2_cos_hip | 852 -> 672 | 1764 -> 1384 | 1648 -> 1304 |
| verbatim_test-noise | 158 -> 192 | 174 -> 208 | 174 -> 208 |
| p2_tiny | 682 -> 504 | 1354 -> 1068 | 786 -> 544 |
| r4_sig_bp_step | 950 -> 680 | 1316 -> 1344 | 1458 -> 1488 |
| r50_07_tabread_in_queue | 1620 -> 1648 | 2214 -> 2244 | 1978 -> 2008 |
| FMI | 19706 -> 19720 | 25174 -> 25188 | 27906 -> 27920 |
| FMII | 20442 -> 20456 | 28214 -> 28228 | 30678 -> 30692 |
| FMIII | 18382 -> 18396 | 26866 -> 26880 | 29318 -> 29332 |
| FMIV | 18638 -> 18652 | 26866 -> 26880 | 30106 -> 30120 |
| FMV | 15922 -> 15936 | 20458 -> 20472 | 35182 -> 35196 |

### The 54 gated OWL patches, cortex-m4, OwlProgram's flags, summed `.text` (llvm-size)

Measured against base 07bf77cc (docs/OWL-PROFILING.md section 28, its per-patch table in the loop's evidence
`cycle354-worker1-qyh79eja/owl/`), before this change was rebased onto 92b92d1c; not measured again on 92b92d1c.

| mode | before | after | change |
|---|---|---|---|
| hvcc | 388271 | 385383 | -2888 (-0.74%) |
| libpd | 795646 | 796238 | +592 (+0.07%) |
| pdlang | 826086 | 828906 | +2820 (+0.34%) |
