# pdlang — Research note: validating & benchmarking against vanilla Pure Data (Phase 4b)

> **Status:** research note, grounded in a web survey of the libpd / vanilla-Pd
> offline-render landscape (2026-10-27). Feeds **Phase 4b (vanilla Pd comparison)**, per operator
> request: beyond hvcc, pdlang should be validated and benchmarked against **vanilla
> Pure Data itself** (Miller Puckette's `pd`, the actual reference implementation).
> **Why this matters:** hvcc is a reference *compiler* — it has its own codegen and
> its own numeric quirks (the osc~ slice is bit-identical to hvcc precisely because
> pdlang mirrored hvcc's op graph). hvcc and vanilla Pd are NOT guaranteed to agree
> sample-for-sample. Vanilla Pd is the ground-truth semantics; validating against it
> catches cases where pdlang+hvcc agree with each other but both diverge from what Pd
> actually does. **Scope:** Phase 4b only — not a Phase-1/2 gate. Honesty
> (C6): no vanilla-Pd number is claimed until the harness below is built and run.

---

## 1. The key structural insight (makes this cheap)

From the Bela project's own integration notes: the per-block processing entry point
is **`libpd_process_*()` for libpd** and **`hv_processInline()` for heavy (hvcc)**.
These are the SAME shape of call — give it a block of input, get a block of output.

pdlang's existing parity oracle (`harness/render_driver.c`) already drives
`hv_processInline()` in a fixed-geometry loop (sr=48000, bs=480, nblk=100, 2ch →
96000 samples) and clusters the result against pdlang's `pdlang_render()` via the
SNR oracle. **Adding vanilla Pd is therefore not a new harness — it is a THIRD
renderer plugged into the SAME driver**, linking libpd and calling its block
function where the hvcc driver calls `hv_processInline`. The oracle, geometry
assertion (R5), warmup/median/spread machinery, and `ci/run.sh` tiers all carry over
unchanged.

## 2. Two mechanisms for driving vanilla Pd offline (non-realtime)

### Option A — **libpd (embedded, PREFERRED)**

[libpd](https://github.com/libpd/libpd) is Pd's engine as an embeddable C library
(`git clone --recurse-submodules`; it vendors `pure-data/` as a submodule — the same
init-the-submodule discipline as the OwlProgram DaisySP note). Offline render loop:

```
libpd_init();
libpd_init_audio(inChans, outChans, sampleRate);   // 0 in, 2 out, 48000
// turn on DSP: send [; pd dsp 1(
libpd_start_message(1); libpd_add_float(1.0f); libpd_finish_message("pd", "dsp");
void* h = libpd_openfile("test-osc.pd", dir);
// block size is DEFDACBLKSIZE = 64 frames; render N ticks:
for (tick = 0; tick < totalFrames/64; tick++)
    libpd_process_float(1, inBuf, outBuf);          // 1 tick = 64 frames
```

- **Deterministic & non-realtime:** runs as fast as the CPU allows, no audio device,
  no clock — exactly what a reproducible oracle needs. (The `pd-offline` wrapper and
  Bela both use this path.)
- **Block-size caveat (grounded, libpd issue #177):** libpd processes in multiples of
  **`DEFDACBLKSIZE` = 64 frames** per tick. pdlang's oracle uses bs=480 — which IS a
  multiple of 64? No: 480 = 7.5×64. So the libpd driver must render in 64-frame ticks
  and the comparison must align on total sample count (96000 = 1500 ticks of 64), not
  on pdlang's 480-frame blocks. Equal-work assertion compares total samples, as it
  already does.
- **Licensing:** Pd/libpd is BSD-3 — safe to link into the harness.

### Option B — **headless `pd -nogui` + `writesf~` (fallback / cross-check)**

Vanilla `pd` can run without the GUI and render a patch to a wav file in non-realtime:

```
pd -nogui -nrt -batch -r 48000 -outchannels 2 render_wrapper.pd
```

where `render_wrapper.pd` instantiates the patch under test, drives `writesf~` to a
wav, and sends itself a timed stop. This is the classic "pd_abs_NRT" pattern (Pd +
a non-realtime driver patch). Downsides vs libpd: needs a `pd` binary installed,
needs a wrapper patch per test, and `writesf~` reliability has known freeze reports
(StackOverflow) — so it is the **cross-check**, not the primary. libpd is cleaner for
an automated harness.

## 3. Proposed Phase-4 harness (reuses the existing oracle)

1. **Vendor libpd** under the harness (submodule or pinned checkout), BSD-3, built once
   like the hvcc runtime. A toolchain-truth step records the libpd + pd version.
2. **`harness/pd_render_driver.c`** — a sibling of `render_driver.c` that links libpd,
   opens the patch, `pd dsp 1`, renders 1500×64-frame ticks into the pinned
   96000-sample / 384000-byte geometry, writes the same `.f32` candidate format the
   oracle already consumes.
3. **Three-way SNR cluster:** extend the oracle to cluster {vanilla-Pd, hvcc, pdlang}.
   Report the pairwise SNRs:
   - `snr(pd, pdlang)` — **the new ground-truth validation** (the headline for G1).
   - `snr(pd, hvcc)` — characterizes how far hvcc itself drifts from Pd (informative:
     if this is low, a pdlang-vs-hvcc `inf dB` does NOT prove pdlang matches Pd).
   - `snr(hvcc, pdlang)` — the existing gate, kept.
   Threshold: same ≥90 dB SNR-cluster rule (C1), per target. Expect pd↔pdlang to be
   lower than hvcc↔pdlang's `inf dB`, because Pd and hvcc are different engines — that
   is the whole point; the number quantifies true-to-Pd fidelity.
4. **Benchmark:** add a `pd` column to `ci/run.sh bench` / `BENCH-HISTORY.md` —
   cycles/sample for the libpd renderer alongside hvcc and pdlang, same clock method.
   This answers "is pdlang faster than *Pd itself*", the comparison a Pd user actually
   cares about (G4), not just faster than hvcc's generated C.

## 4. Honest caveats / open questions for the Phase-4 spike

1. **Pd is not bit-deterministic across builds either** (just like hvcc + LLVM): it
   uses its own `[random]` seeding, denormal handling, and 64-bit vs 32-bit internal
   paths. So the pd-vs-pdlang comparison MUST be SNR-cluster, never bitwise — and the
   N-rebuild clustering already in the oracle applies.
2. **Block-size / scheduling differences** (Pd's 64-frame DSP tick vs pdlang's block)
   can introduce boundary effects for stateful objects (delays, filters) — align on
   total samples and let a short warmup settle state.
3. **Object coverage:** vanilla Pd supports far more than hvcc's object surface.
   Validation against Pd is only meaningful for patches pdlang actually implements;
   the matrix's object set still bounds scope.
4. **Which Pd version** is the reference? Pin one (e.g. the current stable `pd`
   release matched to libpd's `pure-data` submodule tag) and record it in
   `TOOLCHAIN.md`, re-checked each hardening cycle.
5. **`fexpr~`/feedback and `expr~`** (Phase 5) especially want Pd validation, since
   their numeric behaviour is subtle and hvcc's expr codegen is a separate
   implementation from Pd's `expr` external.

## 5. One-line summary for the plan

Phase 4b adds vanilla Pd as a **third reference renderer via libpd** plugged into the
existing SNR-cluster oracle and bench harness (`libpd_process_float` where the hvcc
driver calls `hv_processInline`), giving a ground-truth `snr(pd, pdlang)` validation
and a `pd`-vs-`pdlang` cycles/sample number — with `pd -nogui -nrt` + `writesf~` as a
cross-check. BSD-3, deterministic-by-SNR-cluster, Phase-4 scope only.

## Status (cycle 102)

Phase 4b step 1 is built; it is **report-only** and gates nothing.

- **Pins:** libpd **0.16.1** (`ba0dc632…`) with vanilla Pd **0.56-5** (`f009fd8d…`, the commit libpd 0.16.1's
  `pure-data` submodule points at), two sha256-checked archives, built static float32 with libpd's default
  (Pd's own) flags into `/opt/libpd` of the **`pdlang-ci:c31`** image (`docs/TOOLCHAIN.md` has the digests).
- **Renderer:** `harness/pd_render_driver.c` opens the patch with libpd, `pd dsp 1`, renders 64-frame ticks
  until `bs * nblk` frames are covered (the last partial tick is cut), and writes `render_driver.c`'s `.f32`
  layout. It asserts the sample count and counts `couldn't create` console lines (`create_errors=`).
  Correction to section 2 above: 96000 samples at the default geometry are 2 channels × 48000 frames, i.e.
  **750** ticks, not 1500.
- **Report:** `harness/pdref.py` prints `snr(pd,pdlang)`, `snr(pd,hvcc)`, `snr(hvcc,pdlang)` per channel,
  native target only (the first-named render is the reference). Command, inside the image from the repo root:
  `python3 harness/pdref.py --bin $CARGO_TARGET_DIR/debug/pdlang --rows 35ea9b65:harness/evidence/libpd-cycle102/rows.txt`.
- **First rows and numbers:** `35ea9b65:harness/evidence/libpd-cycle102/RESULTS.md` (8 rows, B104's j98d / j98e
  included).
- **Not done:** gate wiring (`ci/run.sh`), the `pd` column in `ci/run.sh bench`, wasm / Cortex-M targets, a
  pd stability (N-rebuild) check, FascinationMachine and OWL library runs, and any noise~ seed alignment (Pd's
  `noise~` has its own generator, so noise rows compare different random streams).
