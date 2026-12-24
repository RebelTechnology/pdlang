# OWL profiling: every measurement of pdlang on the OWL pedal (Cortex-M4)

All the performance data we have for the OWL target, in one place. It has two kinds of numbers, and they are kept
apart:

- **Pedal measurements** (sections 2 to 4 and section 8), taken on real hardware. These are the
  only Cortex-M4 numbers that count as measured. Section 8 is the latest full run (2026-11-14/15): on-device
  cycles/sample and, for the first time, on-device audio parity (USB capture).
- **Static estimates** (section 5), produced in the build image without hardware: `llvm-mca -mcpu=cortex-m4`,
  soft-float call counts and thumbv7em `.text`. They are upper or lower bounds and never a cycle count. Section 9 is
  the soft-double census: every `__aeabi_*` double call site of an object, per function, Pd object and rate.
- **The Cortex-M7** (section 13): the OWL3 target (`-mcpu=cortex-m7`), its first pedal measurement (through an `llc`
  wrapper) and its static object counts.

`docs/BENCH.md` has the full method and the x86-64 numbers for each change. This file summarises the Cortex-M4 side
and points there. Update it whenever a new pedal run or a new Cortex-M4 estimate comes in.

The measuring tools cited below are kept outside this repository: the soft-double and loop censuses
(`aeabi_census.py`, `loop_census.py`, the soft-double census's self-test `test_aeabi_census.py`, their probes and
fixtures, the loop census's probes `plc_*.pd`), the OWL device test kit (its probes `pdev_*.pd`) and hvcc's OWL
reference script (`hvcc_owl_ref.sh`, with a patch to c2owl's channel defaults). The tools' own runbook, kept with
them, says how to run each against a pdlang tree. A command below names such a tool or probe by its file name alone,
as it does a measurement's own script: it runs on a copy of the tools under `$SCRATCH_DIR` (the container mounts only
the pdlang tree and the scratch), from the pdlang tree's root.

## 1. Method

**Pedal runs.**
- Each patch is built with the OwlProgram flow (`pdlang -c` object, an OwlProgram wrapper for pdlang) and loaded onto
  the OWL pedal. The CPU and memory figures are the ones the pedal reports.
- "Library sysex" is the OWL patch library's own build. These are server builds made with an hvcc **older than 0.17.3**.
  For Wavefolder, the only patch built both ways, the library build reads 93% and a local hvcc 0.17.3 build 70%.
  - A device claim that hvcc mode is at least as fast as hvcc needs local hvcc 0.17.3 builds of the same patches,
    not the library's builds.
- The wrapper registers parameters itself. When a patch declares no `@owl` parameters, it falls back to Channel-A..
  (all of A..H before 2026-11-11, A..E after), plus Channel-Push and Channel-B1..B8, without reading the descriptor.
  pdlang exposes a plain `receive` only when `--host-receive` names it; each exposed one has a type-4
  `pdlang_param_info` entry (docs/STATE-ABI.md "Plain host receivers"). So the wrapper's `pdlang.mk` must pass
  `--host-receive=Channel-A,...,Channel-E,Channel-Push,Channel-B1,...,Channel-B8 -Wno-unused-host-receive`: without
  it a plain `[r Channel-A]` never fires. Parameter counts are therefore not pdlang's.
- Memory figures are not comparable with the library's. pdlang's include the delay lines. For example, Cloud_Delay
  `delwrite~ 5000` is about 960 KB, and pdlang reports 971,000 B. The library's 7,864 B leaves hvcc's delay buffers out.
- Run-to-run spread: the same library build read 81/82%, 109/106%, 45/42% and 42/40% on two days. Treat differences
  of up to about 3 points as noise.
- **CPU % is a cycle count.** OwlProgram defines `ARM_CYCLES_PER_SAMPLE = 168000000 / AUDIO_SAMPLINGRATE` (168 MHz /
  48 kHz), so 100% is 3,500 Cortex-M4 cycles per sample and **1% is 35 cycles per sample** (2026-11-11). One
  point of noise is about 35 cycles. Every "cycles" figure derived from a pedal % below is this conversion.

**Native host.** The same patch is built for native arm64 and timed in ns/frame (best of 5), with the
parameters sent every block or only on change.

**LLVM simulation.** Used to estimate the effect of flags pdlang does not have yet:
1. take pdlang's `-O2` IR;
2. add the change (for example fast-math flags on every float operation plus clang's fast-math function attributes);
3. run `opt -O2`, then `llc` for Cortex-M4.

Without the change, this path gives the same CPU and object size as pdlang's own output.

**Profiling rule for every performance item (2026-11-06).**
- Measure on native patch builds: the patch linked into a real host, as OwlProgram builds it, plus a native x86-64 or
  arm64 host.
- Use LLVM's tools: `perf` or the Cortex-M cycle counter, `llvm-mca`, optimisation remarks, `llvm-objdump` /
  `llvm-size`.
- Record the commands so they can be repeated on OWL: CI cannot run on the device. `perf` is not
  in the image yet.

## 2. ACID_Groovebox (`acidmachine-osm.pd`, 2 `vcf~`, 5 parameters)

This was the first patch measured on the pedal. All 5 parameters were sent
every block.

| Date, build | Library | hvcc mode -O2 | pdlang mode -O2 | libpd mode -O2 |
|---|---|---|---|---|
| 2026-11-10, first build | 46% | 39%, 8,744 B, 29,044 B binary | 64%, 10,024 B, 32,900 B | 68%, 10,024 B, 33,972 B |
| 2026-11-11, run 2 (section 3) | 46% | 39% | 41% | - |

**At `-O0` (2026-11-10):**
- hvcc mode: 41%, 35,956 B binary.
- pdlang mode: 42,344 B binary. It did not start until a bug in OwlProgram's linker script was fixed (not pdlang's).
  With the fixed script it runs at 69%, 10,024 B.

**Native arm64, 2026-11-10, the same build (ns/frame, best of 5):**

| Build | Parameters every block | Parameters on change |
|---|---|---|
| hvcc reference | 19.3 | 14.4 |
| hvcc mode -O2 | 20.2 | 18.7 |
| pdlang mode -O2 | 30.2 | 28.7 |
| libpd mode -O2 | 32.7 | 31.8 |

- The gap between the two columns fell from 20 or more ns to 1-2 ns, so the per-message cost is gone.
- The pd modes were still about 10 ns/frame above hvcc mode natively, where double maths is free: Pd's slower kernels.

**An analysis of the same build.**
- Every double operation in the shipped `-O2` IR was replaced by a counting call; the output was unchanged (RMS 0.1369).
- The count was about 8 double operations per frame: per `vcf~`, 1 `f2d`, 2 `dadd`, 1 `d2f`, from Pd's tabfudge.
- Each one is a software call on the M4, estimated at about 400+ cycles per frame out of a budget of about
  3,500. This is an estimate, not a measurement. Section 4's derived 94-160 cycles per call would make it about
  750-1,300 cycles per sample.
- pdlang computes `vcf~`'s table index without double (section 4 has the pedal's numbers).

**Fast-math simulation, 2026-11-10, the same build (the LLVM path in section 1):**

| Build | Pedal CPU | Audio vs the normal build |
|---|---|---|
| hvcc mode -O2 | 39% | - |
| hvcc mode -O2 + fast-math | 27-28% | 128 dB SNR, max difference 2.4e-7 |
| pdlang mode -O2 | 64% | - |
| pdlang mode -O2 + fast-math | 64% | 4.7 dB SNR, broken |

- hvcc mode gains because `fminf` / `fmaxf` become inline compare-and-select instead of newlib calls.
- pdlang mode gains nothing, because its cost was `vcf~`'s soft double.
- pdlang mode breaks because fast-math folds `(x + K) - K` to `x`. That defeats Pd's UNITBIT32 table trick, and the
  RMS drops from 0.137 to 0.081.
- So a user `-ffast-math` flag must keep the table-trick operations exact in the pd modes, or
  be refused there.

## 3. The OWL library patches on the pedal

Two runs, both reported on 2026-11-11:
- **Run 1** was on the same tree as section 2's 2026-11-10 row.
- **Run 2** was after `vcf~` without double, `vd~` in float in pdlang mode, the block loops and SLP off. Its build
  was not recorded.

The library column is from run 2; run 1's library figure is in brackets where it differs.

| Patch | Objects that matter | Library | hvcc mode, run 1 -> 2 | pdlang mode, run 1 -> 2 |
|---|---|---|---|---|
| Granular_Delay | `vd~` x5 | 82% (81) | 82 -> 83% | 204 -> 57% |
| Cloud_Delay | `vd~` x4 | 73% | 59 -> 59% | 160 -> 38% |
| PD_Phaser | `vd~` x2 | 42% (45) | 42 -> 41% | 87 -> 30% |
| Margot Chorus | `vd~` x4 | 75% | - -> 55% | 154 -> 51% |
| Flanjoe | `vd~` x2 | 40% (42) | 32 -> 32% | 90 -> 33% |
| Jet_Engine | `vcf~` x2 | 53% | 43 -> 43% | 133 -> 47% |
| Fascination_III (9 files) | `vd~` x2, `vcf~` x2 | 106% (109) | 116 -> 116% | 296 -> 131% |
| ACID_Groovebox | `vcf~` x2 | 46% | 39 -> 39% | 64 -> 41% |
| Wavefolder | - | 93% (local hvcc 0.17.3: 70%) | 69 -> 68% | 61 -> 60% |
| Kick_Drum | - | 23% | 21 -> 20% | 29 -> 29% |
| messydelay | - | no library build | 37 -> 37% | 48 -> 44% |
| FmDronePoly | `notein` -> signal | 49% | refused | refused |
| TralfamadorianDelay | `@owl` + control-to-signal edge | error (0x60 on the pedal) | refused | refused |
| Pluck | `@owl` + control-to-signal edge | 18% | refused | refused |

Margot Chorus and ACID_Groovebox were not in run 1's report. Their run-1 figures come from run 2's "before" column and
from section 2.

**Readings, run 2 (measurements only):**
- **pdlang mode** dropped 47-83% on every `vd~` / `vcf~` patch.
  - It is the fastest build on Granular_Delay, Cloud_Delay, PD_Phaser, Margot Chorus and Wavefolder.
  - It is slower than hvcc mode on Kick_Drum (29 vs 20%, +45%), messydelay (44 vs 37%, +19%), Fascination_III (131 vs
    116%, +13%), Jet_Engine (47 vs 43%) and ACID_Groovebox (41 vs 39%).
  - Kick_Drum and messydelay have no `vd~` or `vcf~`, and barely moved between the runs. Their gap has another cause,
    which is not identified yet.
- **hvcc mode** is unchanged within a point. It is faster than the library build on 8 of the 11 patches that have
  one. It is level on Granular_Delay and PD_Phaser, and 10 points slower on Fascination_III (see the hvcc 0.17.3 note
  in section 1).
- **Fascination_III** is over 100% in every build, including the library's.
- **Builds:** all 22 pdlang builds that compile also start on the pedal.
- **Parameters:** registered parameters match the library on 12 of the 13 patches that ran. The exception is
  Cloud_Delay, which has no `@owl` declaration, so the wrapper's fallback registers 5 (plain `receive`s were not in
  `pdlang_param_info` at that commit).
- **Refusals:** the 3 refused patches are refused in hvcc mode and in pdlang mode (libpd mode was not built); hvcc
  itself accepts all three.
  The causes are `MIDI_SIGNAL_REFUSAL` (FmDronePoly) and `PARAM_SIGNAL_REFUSAL` (TralfamadorianDelay, Pluck).

**Run 1's explanation of the `vd~` cost.**
- On a 4-`vd~` patch, pdlang mode did 44 double operations per frame against 0.5 in hvcc mode. All 44 were in the
  `vd~`, 11 per sample each.
- The cause is Pd's `sigvd_perform`, which writes `0.1666667f * (1.-frac)`: `1.` is a double literal, so the whole
  term is computed in double.
- pdlang mode's deviation `vd-float` computes it in float (`docs/DESIGN-compat.md`); libpd mode keeps Pd's double.

## 4. What the pedal confirmed about the static estimates

Pedal cycles are the CPU % times 35 (section 1).

| Change | Static estimate (llvm-mca, section 5), cycles per sample | Pedal, pdlang mode, run 1 -> 2 | Pedal cycles per sample, run 1 -> 2 |
|---|---|---|---|
| `vd~` in float | Cloud_Delay loop >= 601 + 44 soft-float calls -> 464, no calls | Cloud_Delay 160 -> 38% | 5,600 -> 1,330 |
| `vcf~` without double | Jet_Engine 777 + 10 calls -> 718 (+ 2 `fminf`); 8 calls fewer from the table index alone | Jet_Engine 133 -> 47% | 4,655 -> 1,645 |
| pdlang block loop | ACID_Groovebox 1,140 -> 751 (upper estimate) | ACID_Groovebox 64 -> 41% (with the `vcf~` changes) | 2,240 -> 1,435 |

Derived from these (arithmetic on the rows above, not separate measurements):
- **Cost of a soft-double call on the pedal.**
  - Cloud_Delay lost 4,270 cycles per sample for 44 calls and 137 loop cycles, which is about **94 cycles per call**
    (mostly `dadd` / `dmul` / conversions).
  - Jet_Engine lost 3,010 cycles for 18 calls (`f2d`, `dadd`, `ddiv`, `dsub`, `d2f`) and about 67 loop cycles, which
    is about **160 cycles per call**. Its calls include a `ddiv`.
  - That is why soft double dominated: 44 calls at about 94 cycles is 4,100 of the 3,500-cycle budget.
- **The static loop estimate is well below the pedal.** After run 2 the measured cycles are 2.9x the llvm-mca loop
  figure on Cloud_Delay (1,330 vs 464), 2.3x on Jet_Engine (1,645 vs 718) and 1.9x on ACID_Groovebox (1,435 vs 751).
  hvcc mode's ACID_Groovebox is 1.5x (39% = 1,365 vs llvm-mca's 928).
  - llvm-mca leaves out the calls it cannot see (`fminf`), memory wait states (flash, and SDRAM for large delay lines:
    Cloud_Delay's are about 960 KB) and the wrapper's own per-sample work. Which of these makes up the gap is not
    measured.
  - So llvm-mca ranks changes well, but its absolute cycles undercount by about 2-3x on the pedal.

No individual change has been measured alone on the pedal: run 2 measured these changes together.

## 5. Static Cortex-M4 estimates (no hardware)

Each row is a static measurement of the change it names, before -> after.

**How these figures are made:**
- `llvm-mca -mcpu=cortex-m4` (LLVM 23.1.4, 100 iterations) on the per-sample loop.
- It drops taken branches and cannot see into `bl` calls. So a figure "+ N calls" is the loop without the calls'
  bodies (a lower bound).
- A block-loop figure counts every block of the loop once (an upper estimate).

| Change | Row | Estimate |
|---|---|---|
| `minmax-nm`: pdlang mode's `max~` / `min~` / `clip~` compares and selects `nnan nsz` (docs/DESIGN-compat.md) | per-sample loop, cycles per sample (llvm-mca loop cycles / the loop's unroll factor), pdlang mode before -> after; libpd mode unchanged (its objects identical byte for byte). Cortex-M7: Wavefolder 147.0 -> 84.0 (libpd 147.0; the loop's 20 `vcmp` / `vmrs` / 20 `vsel` -> 10 `vmaxnm` + 10 `vminnm`), `osc~ -> clip~ -0.5 0.5` 28.8 -> 24.3 (libpd 35.0), `max~` of two `osc~` -> `min~ 0.25` 46.5 -> 39.8 (libpd 55.0). Cortex-M4: Wavefolder 125.0 -> 137.0 (libpd 125.0: the ten `clip~`s' compares were shared between the clips of one input, the min / max form compares each result again; 14 -> 20 `vcmp` per sample, no libm call), `clip~` 28.5 -> 28.0 (libpd 33.0), `max~` / `min~` 41.3 -> 41.3 (libpd 47.0) |
| `minmax-nm` on the Cortex-M4F: a pdlang-mode `clip~` with constant bounds in order keeps libpd mode's unflagged compare-and-select there (`compile::has_float_min_max`; the Cortex-M7, native and wasm32 keep the flagged max / min form) | Wavefolder (`wavefolder13.pd`), pdlang mode, `pdlang_process_in` before -> after: Cortex-M4 23 -> 17 `vcmp` / `vmrs` pairs (libpd 17), sample loop 137 -> 125 instructions, 20 -> 14 `vcmp` / `vmrs`, llvm-mca 137.0 -> 125.0 cycles per sample (libpd 125.0; the pedal measured 31,130 cycles per block with the flagged form against 24,203 before it); Cortex-M7 unchanged, object identical byte for byte (3 `vcmp`, none in the sample loop, 10 `vmaxnm` + 10 `vminnm`, 2 `vsel` outside the loop; sample loop 55 instructions, 88.0 cycles per sample against libpd's 149.0). `osc~ -> clip~ -0.5 0.5`: Cortex-M4 28.0 -> 28.5 cycles per sample (2 `vcmp` / `vmrs` per sample either way; libpd 33.0), Cortex-M7 unchanged (one `vminnm` + one `vmaxnm` per sample, no `vcmp` / `vsel`). libpd mode's objects identical byte for byte on both CPUs |

Separately, the size check of hvcc mode against hvcc (`docs/STATUS.md`): hvcc mode's thumbv7em `.text` is 0.02-0.87x hvcc's on all 23 bench
rows.

## 6. Open questions for the next pedal run

1. **Kick_Drum and messydelay in pdlang mode** (+45% and +19% over hvcc mode, with no `vd~` or `vcf~`).
   - Candidates: the timed plan's hvcc-style delivery, f64 print maths, and Pd's slower kernels.
   - A soft-float call count and an `llvm-mca` run on both patches would say which.
2. **Granular_Delay's 13 soft-float calls per sample left in pdlang mode**. Their source is unknown.
3. **Fascination_III** is over 100% everywhere. pdlang mode is +13% over hvcc mode, and hvcc mode is +10 points over
   the library build. It needs a local hvcc 0.17.3 build and a soft-float count.
4. **hvcc mode against hvcc on the device** needs local hvcc 0.17.3 builds of the run-2 patches.
5. **Per-change pedal numbers.** The pedal's CPU % is already a cycle count (1% = 35 cycles per sample, section 1),
   but no change has been measured alone: run 2 covers section 4's changes together. To size the 2-3x gap between llvm-mca
   and the pedal (section 4), measure one patch per change, or read the Cortex-M cycle counter around the patch's
   process call.
6. **Not yet built or measured on the pedal:** `-ffast-math` (simulated only), and the `fma` split's real cost
   (estimated only).
7. **`tabread4~`'s float split.** A hand-edited float split (reported 2026-11-12) took
   MonoLooper from 30-31% to 20% and GlitchyMonoLooper from 33% to 23% on the pedal. pdlang's float split
   (7 -> 0 soft-double calls in each per-sample loop) was measured on the pedal in section 8's run (section 8.3, Q7).
   Outside that loop, `pdlang_process_in` keeps its 2 soft-double call sites in MonoLooper and goes from 8 to 4 in
   GlitchyMonoLooper (2 `ddiv` and 2 `d2f` fewer); which of those run per sample was not measured.

## 8. Latest full pedal run (2026-11-14/15)

OWL-PEDAL (OWL2: STM32F4, Cortex-M4F, 168 MHz, FPv4-SP-D16), OpenWare `OWL Modular v22.2.0`, 48 kHz. Build:
`pdlang -c --target=thumbv7em-none-eabihf -O2 -fcompat=<mode>`, linked with OwlProgram (arm-none-eabi-gcc 14.3.1,
`PLATFORM=OWL2`), via a generic `PdlangPatch.hpp` wrapper and the OwlProgram `fix/ld-data-align` linker
script. Tools kept outside this repository (`owlsend.py`, `owlrec.py`, `tc_compare.py`).
The numbers below are measured on real hardware, not llvm-mca estimates.

### 8.1 Cycles/sample (CPU % x 35; resolution 35 cycles, run-to-run spread about 3 points)

The full 14-patch table (library sysex vs hvcc mode vs pdlang mode) is in `docs/BENCH.md` under "OWL pedal
(Cortex-M4F)". The
library column is server builds with an hvcc older than 0.17.3, so it is not the hvcc that hvcc mode is held to.

### 8.2 On-device audio parity (USB capture, stock firmware)

The pedal is a 48 kHz USB audio device; its USB TX is post-FX, so the Mac records the patch's output buffer
digitally (16-bit transport: max difference 2^-15, so SNR is capped at about 84-93 dB depending on level). A seeded
`noise~ x 0.5` timecode on one channel gives a single alignment; the test signal is compared on the other by median
SNR over 50 ms windows (the whole-overlap SNR is pulled down by a USB packet glitch every 5-8 s and is not the
figure to use).

Median 50 ms-window SNR vs the native pdlang render and vs libpd, both modes:

| test | hvcc vs native | pdlang vs native | pdlang vs libpd | note |
|---|---|---|---|---|
| `osc~ 331.5` x 0.5 | 86.1 | 86.0 | 86.0 | floor |
| `osc~ 331.5` -> `lop~ 1200` | 91.8 | 91.8 | 91.8 | floor |
| `osc~ 331.5` -> `vcf~ 4` (centre swept) | 77.4 | 77.3 | 77.3 | floor at level |
| `osc~ 220` x 1.5 -> `clip~ -0.9 0.9` | 92.8 | 92.8 | 92.8 | floor |
| `noise~` -> `delwrite~`/`delread~ 125` | 84.3 | 84.3 | 84.3 | floor; delay = 6000 samples (125.000 ms) |
| `noise~` -> `hip~ 40` | 84.3 | 84.3 | 84.3 | floor |
| `phasor~ 0.7` x 0.5 | 82.1 | 81.9 | 81.9 | floor |
| `phasor~ 0.7` -> `hip~ 40` x 0.5 | 38.9 (60.7 all) | 38.9 (60.7 all) | 38.6 | level effect, not a difference (error uniform 1.6e-5 RMS, gain 1.00006) |
| combined (8 objects + sums) | 78.8 | 78.8 | 78.8 | floor |

**Every generator row sits at the 16-bit transport floor for its signal level: the pedal's output equals the native
render and libpd in both modes, at 32-frame device blocks against 64-frame renders.** The one low median
(`phasor~`->`hip~`) is a level artefact (little signal per window between wraps), confirmed by the uniform error and
the 60.7 dB whole-overlap figure.

Library patches cannot be sample-aligned (random seeds, sequencer phase), so they are compared as averaged log
spectra (8192-point Hann, 30 Hz-16 kHz) with parameters A-E at 0.5 via MIDI CC: ACID_Groovebox correlation 0.972
(hvcc) / 0.955 (pdlang), mean difference about 1 dB; Jet_Engine 0.882 / 0.696, 3.2 / 5.6 dB (mostly noise, so the
pdlang-mode spread is likely Pd's `noise~`/`random` sequence differing from hvcc's, unconfirmed). Levels and DC agree
in every build.

### 8.3 What this run answers from section 6, and what it leaves

- **Answered:** Q7 (pdlang's `tabread4~` f32 split matches the hand-edited split: MonoLooper 30-31% -> 20%,
  GlitchyMonoLooper 33% -> 21-22% in pdlang mode). Q6 (`-ffast-math` simulated on the pedal: full fast-math is safe
  only in hvcc mode; the `nnan`-on-`maxnum`/`minnum` subset gives the same gain in hvcc mode and is bit-identical --
  see 8.4). Q5 partly (per-change numbers for three changes, section 4).
- **Still open:** Q4 (hvcc mode vs hvcc 0.17.3 on the device). A c2owl `Channel-X` default bug (`None` instead of 0 in
  `HeavyOwlConstants.h`) fails local hvcc 0.17.3 builds of every `r Channel-X` patch. From the repo side the block is
  lifted: the c2owl channel-default patch fixes the default and hvcc's OWL reference script (`hvcc_owl_ref.sh`)
  builds a patched hvcc's OWL sources without touching the hvcc checkout (the OWL device test kit's runbook). The device
  comparison itself is a device run: build with OwlProgram, upload, compare per 8.2. Q1-Q3 and the Kick_Drum/messydelay and Granular_Delay soft-float questions are unchanged.
- **Not yet tested on the device:** effect-patch input (needs the pre-FX firmware option `USE_USBD_AUDIO_RX_PRE_FX`,
  compile-time, only `XibecaDevKit` defines it), `vline~`, tables, the message queue at sample accuracy, and the
  host-parameter paths. The device test kit (8.5) has a timecoded probe for each of these except `vline~`,
  which pdlang does not lower.

### 8.4 Measured optimisation candidate: `nnan` on `llvm.maxnum`/`minnum` (hvcc mode)

FPv4-SP has no `vmaxnm`, so each `maxnum`/`minnum` lowers to a newlib `fmaxf`/`fminf` call. With `nnan`, LLVM emits
`vcmp`+`vsel` instead. Measured on the pedal (built from pdlang's -O2 IR via LLVM 23 `opt`/`llc`): ACID 39% -> 27%,
Jet_Engine 43% -> 27%, Margot 57% -> 35% in hvcc mode -- 11-22 points (385-770 cycles/sample) -- with
**bit-identical output** except when a NaN reaches `max`/`min`/`clip`. Full fast-math saves more but breaks 5 of 6
pdlang-mode patches; the `minmax` subset is the only strategy from the study worth carrying into the compiler. Study:
`~/scratch/pdlang/optstudy/`.

### 8.5 The device test kit for the next pedal run

The OWL device test kit's runbook (its `README.md` section 1, kept outside this repository) is the device run's
runbook: build, link, upload, record, compare. It repeats 8.2's method without hand work on the build side, and is
not a gate leg.

- **Probes:** 15 timecoded probes, the kit's `pdev_*.pd`. They are 8.2's nine tests, plus seeded
  `noise~` and `random`, `metro`-driven `line~` and phase resets, `tabwrite~` / `tabread4~`, and the `Channel-A` /
  `Channel-B` parameters.
- **Build:** the kit's `build.sh` builds, in both modes, the pedal objects and the native references, plus
  the libpd references in pdlang mode, with a sha256 manifest.
- **Compare:** the kit's `tc_compare.py` and `compare_all.sh` align each recording on the timecode and judge
  its median 50 ms-window SNR against the 16-bit floor.

Before any pedal run, every probe's native pdlang-mode render is bit-identical to libpd's on both channels.

## 7. Recorded LLVM tool commands

The profiling tools the LLVM tool review adopted (`docs/RESEARCH-llvm-tools.md`), each with the script that ran it
on real builds. The project does not ship those scripts (`s1_mca.sh`, ...): each line below gives the commands one ran; run from the
worktree root with `SCRATCH_DIR` set, in the image (`ci/container.sh run sh <script>`) unless marked host. In
the lines below `<pdlang>` is a release pdlang, `M4` is `-mtriple=thumbv7em-none-eabihf -mcpu=cortex-m4` and
`$PIPE` is `PIPELINE_O2` from `crates/pdlang-codegen/src/midend.rs`. The checks on a change (verify / lint, llvm-diff,
sanitizers, compiler coverage, the mid-end's pipeline text) close this section.

**On OWL (a device run; hvcc reference: the OWL device test kit's runbook): the DWT cycle counter.** In the OwlProgram wrapper, once:
`CoreDebug->DEMCR |= CoreDebug_DEMCR_TRCENA_Msk; DWT->CYCCNT = 0; DWT->CTRL |= DWT_CTRL_CYCCNTENA_Msk;`; around the
wrapper's `pdlang_process(ctx, out, n)`: `t0 = DWT->CYCCNT; ...; c = DWT->CYCCNT - t0;` and keep the minimum and mean of
`c / n` (cycles per sample; 3,500 = 100%). One object's cost, by difference (everything is inlined into
`pdlang_process`): the patch with the object, without it (or `[*~ 0]` in its place) and with it repeated N times; the
slope is the object. Not run yet: this is how to size the llvm-mca gap of section 4 (open question 5).

**Static estimates, thumbv7em.**
- llvm-mca on the per-sample loop (`s1_mca.sh`; the method of sections 4-5):
  `<pdlang> -S -emit-llvm --target=thumbv7em-none-eabihf -fcompat=<mode> p.pd -o p.ll`,
  `llc -O2 M4 p.ll -o p.s`, the per-sample loop of `pdlang_process` cut out of `p.s` into `loop.s` (a step the project ships no script for),
  `llvm-mca M4 -iterations=100 loop.s` (Total Cycles / 100 = cycles per sample, plus the `bl` calls it cannot see).
  A rank, not a cycle count: ACID_Groovebox reads 1.47x (hvcc mode) and 1.91x (pdlang mode) the estimate on the pedal.
- Size per function (`s3_size.sh`): `llvm-size p.o`; `llvm-nm --size-sort --radix=d p.o`; `llvm-readobj --sections p.o`;
  `llvm-objdump -d --disassemble-symbols=pdlang_process p.o`.
- Stack frame per function (`s3_size.sh`): `<pdlang> -c -emit-llvm --target=thumbv7em-none-eabihf -O2 p.pd -o p.bc`,
  `llc M4 -mattr=+vfp4d16sp -relocation-model=static -O2 -filetype=obj -stack-size-section p.bc -o p.o`,
  `llvm-readelf --stack-sizes p.o` (its `.text` is within 96 bytes of pdlang's own object).
- One function alone (`s2_extract.sh`): `llvm-extract --func=pdlang_q_unlink p.bc -o f.bc`, then llc / llvm-mca on it.

**Why the optimiser did (not) do something.**
- Remarks (`s2_remarks.sh`): `opt -mtriple=<t> -mcpu=<cpu> -passes="$PIPE" -disable-output
  -pass-remarks-missed='loop-vectorize|inline' -pass-remarks-analysis=loop-vectorize -pass-remarks-output=r.yaml p.O0.ll`;
  `llvm-remarkutil count --group-by=function --pass-name=loop-vectorize r.yaml`; per-function size and stack growth
  between two builds: `llvm-remarkutil size-diff a.yaml b.yaml` on the remarks of `llc M4 -filetype=null
  -pass-remarks-analysis='prologepilog|asm-printer' -pass-remarks-output=a.yaml p.bc` (`s3_size.sh`).
- Which pass (`s2_bisect.sh`; the project ships no bisect script): `opt ... -passes="$PIPE"
  -opt-bisect-limit=-1 -disable-output p.O0.ll 2> list.txt`; bisect N; `opt ... -opt-bisect-limit=<N>
  -print-changed=diff-quiet -filter-print-funcs=pdlang_process`.
- The smallest IR that still shows it (`s2_reduce.sh`): `llvm-reduce --test=/bin/sh --test-arg=<test.sh> --output=r.ll p.O0.ll`.
- Opt input is pdlang's `-O0` IR, the lowering's module with no pass run; pdlang's own pipeline input is
  `-O<n> -S -emit-llvm -Xclang -disable-llvm-passes` (pdlang's steps before the pipeline added), on which opt gives
  pdlang's `-S -emit-llvm` text (docs/CLI.md, "Reproducing the mid-end with `opt`").

**Native host builds (x86-64).**
- The host: `clang -O2 -static prof_host.c p.o -lm -o host` in the image (`prof_host.c`, a timing host, is not shipped), with `p.o`
  from `<pdlang> -c -O2 -fcompat=<mode> p.pd` (`s1_hostbuild.sh`); `host <blocks>` prints ns/frame. `-static`
  because the dev host's glibc (2.26) is older than the image's.
- perf (host, `s1_perf.sh`): `perf stat -e cycles:u,instructions:u host 20000` (cycles and instructions per frame =
  count / (3 x blocks x 64)); `perf record -e cycles:u -F 4999 -o d host 40000`, `perf report -i d --stdio --sort sym`,
  `perf annotate -i d --stdio -s pdlang_process`. fm1: hvcc mode 85.6 cycles / 310 instructions per frame, pdlang
  mode 198 / 769.
- Block counts of a patch (`s1_pgo.sh`): `opt -mcpu=<cpu> -relocation-model=pic -passes="pgo-instr-gen,instrprof,$PIPE"
  p.O0.ll -o i.bc`, `llc -relocation-model=pic -filetype=obj i.bc -o i.o`, `clang -O2 -fprofile-instr-generate
  prof_host.c i.o -lm -o hi`, `LLVM_PROFILE_FILE=p.profraw ./hi 20000`, `llvm-profdata merge -o p.profdata
  p.profraw`, `llvm-profdata show --counts --function=pdlang_process p.profdata`.

**Compile time.** `s1_timepasses.sh`: `opt M4 -passes="$PIPE" -disable-output -time-passes p.O0.ll` (the mid-end, by
pass), `-time-trace -time-trace-file=t.json` (Chrome trace), `llc M4 -O2 -filetype=obj -time-passes p.bc` (the code
generator). fm1 pdlang mode, thumbv7em: 655 ms in all, mid-end 0.21 s, code generation 0.34 s.

**Checks on a change (optional, by kind of change).** Only the verifier and lint has a gate tier (below). Run them
on pdlang's output for the change's own patches and probes, in the image (`ci/container.sh run ...`).
- IR verifier and lint (any lowering or kernel change; `s3_verify.sh`): `opt -passes=verify,lint -disable-output
  p.ll` on each emitted `-O0` / `-O2` module. It must exit 0 with no lint line; the check reports a null store and a
  division by zero. On the whole compliance suite (every row patch per mode at `-O2`, the hvcc-golden patches also
  for wasm32 and thumbv7em): the gate tier `bash ci/gate.sh irlint` (`tests/tools/irlint.sh`, `ci/README.md`).
- llvm-diff (when `tests/tools/irdiff_mode.sh` reports a DIFF; `s3_diff.sh`): `llvm-diff base.ll branch.ll` says
  whether the difference is only renaming (rc=0) and where the first structural change is. Triage only: irdiff's
  compare stays the check.
- ASan and MSan on a native patch build (a change to the state layout, `pdlang_init`, the run-time queue's cells or
  any indexed memory access; `s4_san.sh`): add the attribute to every defined function, build with the sanitizer and
  run `prof_host.c` with it: `sed '/^define/ s/ {$/ sanitize_address {/' p.O2.ll > a.ll`, `clang -O1
  -fsanitize=address -Wno-override-module -c a.ll -o a.o`, `clang -O1 -g -fsanitize=address prof_host.c a.o -lm -o
  h`, `./h 2000` (and the same with `sanitize_memory` / `-fsanitize=memory`). It must exit 0 with no report; `./h 10
  64 48000 64` (a state 64 bytes short) must report a heap-buffer-overflow, which shows the build is instrumented.
  x86-64 host only.
- Compiler coverage (a change that adds compiler code its probes should reach; `s4_cov.sh`):
  `LLVM_PROFILE_FILE=$SCRATCH_DIR/cov-build-%p.profraw RUSTFLAGS="-C instrument-coverage"
  CARGO_TARGET_DIR=$SCRATCH_DIR/t_cov cargo build --release` in the image (without `LLVM_PROFILE_FILE` the
  instrumented build scripts leave `default_*.profraw` files in the tree root), run that pdlang on the change's
  probes with `LLVM_PROFILE_FILE=$SCRATCH_DIR/cov/%p.profraw`, then `llvm-profdata merge -sparse -o c.profdata
  $SCRATCH_DIR/cov/*.profraw` and `llvm-cov show <that pdlang> -instr-profile=c.profdata
  crates/<crate>/src/<changed file>.rs`: lines with count 0 are code no probe ran, a finding to report, not a
  failure by itself. The compliance suite's own reading over every row is `make -C tests coverage-code`
  (`tests/README.md` "Coverage, and moving a gate leg into the suite").
- The mid-end's pipeline text (a change to `crates/pdlang-codegen/src/midend.rs` or an LLVM pin): regenerate and
  compare with `crates/pdlang-codegen/testdata/midend/gen_pipelines.sh` (`opt -print-pipeline-passes`;
  `s2_pipeline.sh` compares `default<O2>` with pdlang's O2).

## 9. The soft-double census (static)

Which software double-precision calls a thumbv7em object still makes, by function, Pd object and rate, in the default
build and under `-fprecision=single` (`docs/DESIGN-inexact.md` section 5, step S6). It is a count of call sites, not
of calls executed, and no cycle count: the pedal measures what the sites cost (section 9.4).

### 9.1 Method

`ci/container.sh run python3 aeabi_census.py --pdlang <release pdlang> --out <dir> --jobs 8` (self-test
`test_aeabi_census.py`; `--help` has the rules). Each row is built twice per spec with the public driver,
`pdlang -c` and `pdlang -S -emit-llvm`, both `--target=thumbv7em-none-eabihf -O2 -fcompat=<mode> [flags]`:

- **Count.** `llvm-objdump -dr` of the object: the relocations against a soft-double helper, per function and
  symbol. The helpers are every `__aeabi_d*` and the conversions to double (`__aeabi_f2d`, `__aeabi_i2d`,
  `__aeabi_ui2d`, `__aeabi_l2d`, `__aeabi_ul2d`). `docs/DESIGN-inexact.md` 5.4's S3-S5 tables count `__aeabi_d*`
  only, which leaves out `__aeabi_f2d`; the census gives both (pprecds_vd, libpd mode: 14 + 5 `__aeabi_d*`, as S4's
  table, plus 8 + 1 `__aeabi_f2d`).
- **Attribution.** The `-O2` IR keeps the value names the lowering gives (`pdvd0_fr64` is vd~ 0's, `pl.since` control
  `line`'s, `q.pa` the queue's tick time). Each double IR operation is mapped to the helper the Arm soft-float
  lowering calls for it (`fadd double` -> `__aeabi_dadd`, `fcmp one` -> `dcmplt` + `dcmpgt`, `fptoui.sat` -> `d2uiz`
  + `dcmpge` + `dcmpgt`) and named to an object class by its name (the tool's `CLASSES`, each with its source site),
  else by a named operand or user. A function's relocations of one helper are attributed when the IR's sites of that
  pair have the same count, or all have one class (the code generator merges or splits calls); otherwise they are
  counted unattributed, with the IR's candidate classes beside them. On these rows every double site got a class
  (26,588 by its own name, 134 through an operand or user), and the IR's count equals the object's on all but 472 of
  the 11,250 (row, spec, function, helper) pairs.
- **Rate.** `init` (`pdlang_init`), `message` (a queue function `pdlang_q_*`, `pdlang_send_message`, queue code
  inlined into `pdlang_process`, the static schedule's event loop), and in `pdlang_process` / `pdlang_process_in`
  `sample` (in the lowering's per-sample loop `i.body`), `block` (in another loop: once per 64-sample tick) or `call`
  (once per process call). A message-rate site runs when its message comes; on the pedal the wrapper sends every
  declared parameter every block, so a site a parameter drives runs once per device block.
- **Rows.** 275, all built in every spec: the sweep corpus (`tests/corpus/corpus.txt` with its `@anchors`, 206 rows), the
  49 plibpd gate patches (`tests/tools/plib/gate-patches.txt`), FascinationMachine I-V and the 15 device-kit probes
  (the OWL device test kit's `pdev_*.pd`). 6 specs: libpd and pdlang mode, each default, `+fprecision=single` and
  `+fprecision=single+fmath=host`. 1,650 builds in 51 s (8 jobs).

Run on one main-branch build. A later change to vd~ / delread~'s `x_sr` under the flag (`delay.rs` `pd_srms_ir`)
is not in it; it moves at most `pdlang_init`'s count of the rows with a vd~ or delread~.

### 9.2 Per spec and function

Rows with any soft-double call in `pdlang_process` / `pdlang_process_in` (of 275), and the relocations per function
summed over the rows (all helpers; `__aeabi_d*` only in brackets). The queue is `pdlang_q_ins`, `pdlang_q_run`, the
`pdlang_q_p<N>` dispatch functions and `pdlang_send_message`.

| Spec | rows | pdlang_process + _in | queue | pdlang_init |
|---|---|---|---|---|
| libpd | 121 | 1584 (1244) | 2864 (2312) | 1187 (1000) |
| libpd+fprecision=single | 90 | 705 (662) | 2180 (1885) | 881 (751) |
| libpd+fprecision=single+fmath=host | 90 | 705 (662) | 2176 (1881) | 881 (751) |
| pdlang | 55 | 673 (533) | 1621 (1125) | 2096 (1819) |
| pdlang+fprecision=single | 33 | 252 (224) | 838 (655) | 1790 (1570) |
| pdlang+fprecision=single+fmath=host | 33 | 250 (222) | 834 (651) | 1790 (1570) |

The queue's split under the flag (libpd / pdlang mode): `pdlang_q_ins` 441 / 0 (pdlang mode's sample clock inserts
without double), `pdlang_q_run` 573 / 310, `pdlang_q_p<N>` 992 / 470, `pdlang_send_message` 174 / 58.
`-fmath=host` moves 2-4 sites in all (osc~'s conv and `line~`'s tick count, merged differently by the code
generator).

`pdlang_process` + queue relocations by rate (`?` unattributed):

| Spec | sample | block | call | message | ? |
|---|---|---|---|---|---|
| libpd | 713 | 282 | 6 | 3083 | 364 |
| libpd+fprecision=single | 0 | 182 | 0 | 2484 | 219 |
| pdlang | 167 | 99 | 6 | 1845 | 177 |
| pdlang+fprecision=single | 0 | 0 | 0 | 1024 | 66 |

Under the flag no row calls a soft-double helper per sample, in either mode. Per sample in the default build: vd~
(libpd mode, 546 sites in 27 rows: 11 per vd~) and mtof~ .. powtodb~ (167 in 18 rows, both modes). Per block: vcf~'s q
coefficients (69 in 8 rows), hip~'s coefficient (28 in 3) and, in libpd mode only, the double logical time (below).

### 9.3 What is left under `-fprecision=single`, per object class

`pdlang_process` + queue sites (rows), each with its source site in `crates/pdlang-codegen/src/lower/` and
`docs/DESIGN-inexact.md` 5.2's kind (2 control-rate maths, 3 time and the ABI):

| Class (rate) | libpd single | pdlang single | Source | Kind |
|---|---|---|---|---|
| control `line`'s times (message) | 790 (12) | 383 (12) | `queue_gen.rs` `stmts`: `pl_since`, the done test, the re-arm, the two conversions to float | 3 |
| `line~`'s tick count (message) | 142 (23) | 242 (23) | `rt.rs` `pd_nticks_val_ir`: `(float) sr` of the ABI's double sample rate, per message | 3 |
| osc~ / phasor~ frequency message (message) | 125 (28) | 138 (31) | `kernels.rs` `pd_conv32` / `pd_conv43` from `freq_to_inc_pd`: Pd's `(float)(1. / sr)`, a `ddiv` and a `d2f` per message | 2 |
| `random`'s range (message) | 179 (8) | 203 (8) | `queue_gen.rs` `stmts`: `(int)(range * state * 2^-32)` | 3 |
| `pdlang_send_message`'s `delay_ms` (message) | 174 (58) | 58 (58) | `queue_init.rs` `build_queue_send` | 3 |
| delay / pipe times (message) | 524 (29) | 0 | `queue_gen.rs` `stmts` (`pdmse`, `pdd`, `pds`: Pd's double logical time) | 3 |
| the queue's insert (message) | 441 (63) | 0 | `queue_init.rs` `build_pd_list_fns` (`pdlang_q_ins`) | 3 |
| the queue's due test (message) | 63 (63) | 0 | `queue_gen.rs` `build_queue_run_pd` | 3 |
| `timer`, `print`'s time stamp (message) | 18 (8), 24 (1) | 0 | `queue_gen.rs` `stmts`, `rt.rs` `pd_print_ts_ir` | 3 |
| the queue's tick time (block) | 125 (63) | 0 | `queue_init.rs` `emit_queue_delivery_pd`: `a + tpt` and the due compare in double, per tick | 3 |
| the static schedule's tick time (block; message in its event loop) | 57 (27); 4 (3) | 0 | `abi.rs` `emit_static_dispatch` (`pd.a`, `pd.due`) | 3 |
| unattributed | 219 | 66 | candidates: the message classes above; 7 relocations of one row (Lich_Margot_Chorus, libpd) also have the queue's tick time among them | - |

The classes that still call per sample or per block under the flag, the candidates for a later step (none built
here): **only libpd mode's double logical time**, the queue's tick time (`queue_init.rs` `emit_queue_delivery_pd`,
2 calls per tick: `__aeabi_dadd`, `__aeabi_dcmplt`) and the static schedule's (`abi.rs` `emit_static_dispatch`: a
`__aeabi_dadd` and one or two compares per tick). Both are section 5.2's third kind, kept by design: libpd mode keeps Pd's double time, and pdlang mode's sample
clock already has none. pdlang mode under the flag has no soft-double site in `pdlang_process` outside message code.

Two message-rate classes recompute a value fixed at init, so they could go in both modes and without the flag with no
output change (not built; not a precision step): the osc~ / phasor~ conv (`1. / sr` per frequency message) and
`line~`'s `(float) sr` (per `line~` message with a time). A parameter that drives an osc~ frequency or a `line~` runs
them once per device block on the pedal.

### 9.4 The pedal re-measure list

The census removes no per-sample call from any pedal patch in pdlang mode: section 8.1's patches have none left there
in the default build (vcf~'s table index, `vd-float`, the `tabread4~` split). So in pdlang mode the
flag should move the pedal by its per-block and per-message sites only. A soft-double call costs about 94-160 cycles
on the pedal (section 4), so a call per 64-sample tick is 1.5-2.5 cycles per sample, under the 35-cycle resolution
unless there are many; a message-rate site costs per message it handles.

pdlang mode, `-fcompat=pdlang` vs `-fcompat=pdlang -fprecision=single` (the build of section 8.1, with the flag),
against section 8.1's pdlang-mode cycles/sample:

| Patch | Sites the flag removes (per function: `pdlang_process` + queue) | 8.1 pdlang mode |
|---|---|---|
| Jet_Engine | 10 per block (vcf~'s q coefficients, 2 vcf~): about 15-25 cycles/sample, at the resolution | 1645 (47%) |
| messydelay | 72 per message (control `line`'s value) | 1540 (44%) |
| Lich_Margot_Chorus | 72 per message (control `line`'s value) | 1785 (51%) |
| ACID_Groovebox | 4 per message (control mtof) | 1435 (41%) |
| Kick_Drum | 14 -> 6 message sites (control mtof's 7 go) | 1015 (29%) |
| Fascination_III | 10 per block (vcf~), 78 + 24 per message (`line`'s value, control mtof) | not in 8.1; section 3, run 2: 131% |
| Cloud_Delay, Flanjoe, Granular_Delay, PD_Phaser, Wavefolder, MonoLooper, GlitchyMonoLooper, PD_Sampler_Looper_tutorial, Desktop_Sampler | none in `pdlang_process` or the queue (only `pdlang_init`'s): the controls, expected unchanged within 3 points | 8.1's row |

libpd mode, where the flag removes per-sample calls. Section 8.1 has no libpd-mode figures: build both
`-fcompat=libpd` and `-fcompat=libpd -fprecision=single`. libpd mode with the flag has pdlang mode's `vd-float` kernel,
so its figure is expected near section 8.1's pdlang-mode one; libpd mode's default is expected far above it, as pdlang
mode was before `vd-float` (section 3, run 1: Cloud_Delay 160%).

| Patch | Per-sample sites the flag removes | Also | 8.1 pdlang mode (the expected level) |
|---|---|---|---|
| Granular_Delay | 50 (vd~ x5) | - | 1995 (57%) |
| Cloud_Delay | 44 (vd~ x4) | - | 1330 (38%) |
| Lich_Margot_Chorus | 44 (vd~ x4) | 64 per message (`line`'s value) | 1785 (51%) |
| PD_Phaser | 20 (vd~ x2) | - | 1050 (30%) |
| Flanjoe | 20 (vd~ x2) | - | 1155 (33%) |
| Jet_Engine | 0 | 10 per block (vcf~) | 1645 (47%) |

Every libpd-mode build keeps 2 calls per tick (the queue's tick time, section 9.3) and the queue's double time per
message. The 15 device-kit probes have no per-sample or per-block soft-double call in either mode, and the flag
moves only their `pdlang_init` (e.g. pdev_delay 4 -> 1, pdev_hip 5 -> 1): they are the parity kit, not a speed
probe for the flag; their pedal audio under the flag is judged by tolerance (`docs/DESIGN-inexact.md` section 1), not
by 8.2's floor.

The exact pd `osc~`'s block-end rounding at the tick-run end (section 17): re-measure both census probes in libpd and
pdlang mode, against the 2026-11-28 run's `osc~` figures (signal-frequency `osc~` +7,942 cycles per block over hvcc
mode in pdlang mode). Expected: lower in both pd modes for `plc_oscsig`, and in libpd mode for `plc_oscconst`;
pdlang mode's `plc_oscconst` (a 1-word slot) unchanged.

| Probe | Mode | Static count per sample, M4 IR / asm (section 17) |
|---|---|---|
| `plc_oscsig.pd` | libpd, pdlang | 69/72.5 -> 56/47 |
| `plc_oscconst.pd` | libpd | 36.5/39.5 -> 32/23 |
| `plc_oscconst.pd` | pdlang (the control) | 20.25/17.5, unchanged |

The pd modes' `vd~` / `delread4~` window over a guarded ring (section 18): re-measure both census probes in libpd and
pdlang mode against hvcc mode, and the library rows with `vd~` (Granular_Delay, Cloud_Delay, Lich_Margot_Chorus,
PD_Phaser, Flanjoe) in pdlang mode against section 8.1. Expected: lower in both pd modes; hvcc mode unchanged.

| Probe | Mode | Static count per sample, M4 IR / asm (section 18) |
|---|---|---|
| `plc_vd.pd` | libpd | 92/137 -> 82/124 |
| `plc_vd.pd` | pdlang | 87/98 -> 71/78 |
| `plc_delread4.pd` | libpd, pdlang | as `plc_vd` |
| `plc_vd.pd` | hvcc (the control) | 43/51.5, unchanged |

Section 6's open questions, statically: Q1 (Kick_Drum, messydelay +45% / +19% over hvcc mode in pdlang mode) is not
soft double per sample or per block: both have none in pdlang mode (14 and 135 message-rate sites). Q2 (Granular_Delay's
13 per-sample soft-float calls in pdlang mode) is gone in the census build: no per-sample or per-block site (5
message sites, 5 unattributed with message-rate candidates).

## 10. Genius pedal run: ctx blocks vs one flat ctx (2026-11-19)

Pedal run on **Genius / OWL3** (not the OWL2 of sections 2-8), block size 128, so **1% = 100 cycles/sample**
here (not 35; the device and its clock differ). Build: pdlang's main branch of that date,
`-fmath=host -fprecision=single`, linked with OwlProgram `feature/pdlang` and its block-allocating `PdlangPatch.cpp`.
RAM only. This is the first on-device measurement of the ctx-blocks ABI (blocks numbered by descending
per-sample frequency, host `aligned_alloc` fills fast memory first) and the first with `-fmath=host -fprecision=single`
on real patches.
Library and hvcc 0.17.3 columns are from `OWL-GENIUS-RESULTS.md` section 2 (same device, earlier firmware session).

**"flat" is a non-default ablation flag (`-DPDLANG_FLAT_CTX`), not the shipping build.** What ships on
`feature/pdlang` is the committed wrapper with the block-allocating default. Compare "pdlang blocks" against the
committed default, not against the flat-flag column.

| patch | blocks (sizes, bytes) | pdlang flat | pdlang blocks | hvcc-mode flat | hvcc-mode blocks | library | hvcc 0.17.3 |
|---|---|---|---|---|---|---|---|
| Cloud_Delay | hot 8816, 960272 | 15% | 11% | 20% | 12% | 15% | 11% |
| MonoLooper | hot 8912, 576000 | 9% | 5% | 10% | 5% | 4% | 4% |
| GlitchyMonoLooper | hot 8992, 576000 | 10% | 5% | 11% | 5% | 4% | 4% |
| PD_Sampler_Looper_tutorial | hot 8880, 576000 | 8% | 3% | 8% | 4% | 3% | 3% |
| Fascination_III | hot 12480, 2 x 384272 | 53% | 17% | 52% | 17% | 24% | (watchdog) |
| Granular_Delay | hot 8528, 96272 | 9% | 9% | 13% | 13% | 17% | 15% |
| Lich_Margot_Chorus | hot 10304, 2 x 19472 | 11% | 13% | 13% | 13% | 14% | 15% |
| Desktop_Sampler | hot 8880, 2 x 19200 | 3% | 3% | 4% | 4% | 3% | 2% |

**Readings (measurements only).**
- **The ctx-blocks ABI validates.** On the patches with a large cold working set, blocks roughly halve or better
  against flat: Fascination_III 53% -> 17% (pdlang mode), Cloud_Delay 15% -> 11%, the three 576 KB loopers 8-10% ->
  3-5%. The hot block stays in fast memory while the cold delay/sample buffers spill, which is the point of numbering
  the blocks by descending per-sample frequency.
- **pdlang beats the library and hvcc on the heaviest patches**, not just matches: Fascination_III 17% (pdlang
  blocks) vs 24% library, and it runs at all where **hvcc 0.17.3 trips the watchdog**; Granular_Delay 9% vs 17%
  library / 15% hvcc.
- **No regression against the shipping build.** Lich_Margot_Chorus reads 13% under blocks and 13% under the committed
  wrapper's default (non-blocked init) too (device re-measure, 2026-11-19); the 11% "flat" figure is the
  non-shipping `-DPDLANG_FLAT_CTX` variant. Its blocks are small (hot 10304, 2 x 19472), so the split neither helps
  nor hurts versus the default. Margot Chorus pdlang mode repeated 3x: flat 11/11/12%, blocks 13/13/13%; allocating
  the per-sample blocks in pdlang's rank order instead of smallest first is also 13%, so the rank ordering is not the
  cost on a small-block patch.
- **`-fmath=host -fprecision=single` holds up** on real patches: the figures are sane against the library and hvcc in
  both modes, no blow-ups.

This run is Genius/OWL3 and supersedes nothing in sections 2-8 (OWL2); it is the first ctx-blocks and first
`-fmath=host` device data. A per-object cycle breakdown (DWT counter, section 7) and a soft-double re-measure under
the flag (section 9.4) are the natural follow-ups at the next pedal run.

## 11. A patch with C externals on the OWL toolchain (static, linked, not run)

What an `avg~` patch costs in image size when it links the library of `externals/build.sh arm`
(`docs/DESIGN-externals.md` 1.5, `docs/USER-GUIDE.md` "C externals"), and which software-double and libm calls the
library's members make on a Cortex-M4F. A link and a count of symbols, no cycle count: the pedal measures what the
calls cost.

**Method.** Debug `pdlang`, the CI image's `arm-none-eabi-gcc` 15.2.1 (the OWL toolchain), nothing run.

1. The library: `ci/container.sh run sh externals/build.sh arm <out>/lib` (`-mcpu=cortex-m4 -mthumb -mfloat-abi=hard
   -mfpu=fpv4-sp-d16 -O2 -ffunction-sections -fdata-sections`). 21 of 21 classes and the externals runtime build.
2. The patch, pdlang-cyclone's `tests/lib/pextlib_a_avg_phasor.pd` (`phasor~ 220` into `avg~` and `dac~`; a
   `metro 25` banging `avg~`; its average through `sig~` into the right channel), with the device flags:
   `pdlang -c -fcompat=pdlang --target=thumbv7em-none-eabihf -fmath=host -fprecision=single p.pd -o p.o`. The device flag
   line's `-ffast-math` is left out: hvcc mode, the only mode it acts in, refuses every external, and pdlang mode ignores
   it with a warning.
3. The link, with and without `-Wl,--gc-sections`: `arm-none-eabi-gcc -mcpu=cortex-m4 -mthumb -mfloat-abi=hard
   -mfpu=fpv4-sp-d16 --specs=nosys.specs -O2 -o x.elf tests/tools/pdlang_ctx_shim.c p.o <out>/lib/libpdlang_ext.a -lm`. The host
   is the project's test host (`tests/tools/pdlang_ctx_shim.c`, which uses stdio: newlib's `vfprintf` and `strtod` are in every
   figure), so the **differences** are the figures to read. The baseline is the same graph with a message box `[1(` where
   `avg~` is and no library.
4. `arm-none-eabi-size`; `arm-none-eabi-nm -u` of each member of the library for the soft-double helpers (`__aeabi_d*`,
   `__aeabi_f2d`, `__aeabi_i2d`, `__aeabi_l2d`, ...) and libm names; `arm-none-eabi-nm -S` and `arm-none-eabi-objdump -d` of
   the linked ELF for the helpers it holds and the functions that call one.

**Image size** (bytes):

| Link | `.text` | `.data` | `.bss` |
|---|---|---|---|
| `avg~` patch, library, no gc | 88,404 | 2,372 | 176,616 |
| `avg~` patch, library, `--gc-sections` | 74,388 | 2,332 | 176,084 |
| `peakamp~` patch (a class with a clock), `--gc-sections` | 76,944 | 2,332 | 176,084 |
| baseline `[1(`, no library, no gc | 68,700 | 2,228 | 1,296 |
| baseline, `--gc-sections` | 59,836 | 2,188 | 828 |

With `--gc-sections` the `avg~` patch adds 14,552 bytes of `.text`, 144 of `.data` and 175,256 of `.bss` to the baseline;
the `peakamp~` patch adds 2,556 more `.text`. The `.text` is the runtime (`extrt.o` is 14,270 bytes of `.text` before gc),
`avg.o` (348) and, in the archive members the link map lists beyond the baseline's, newlib's `vsnprintf`, `setjmp`,
`memclr` and `memset` and libgcc's ARM unwinder (`unwind-arm`, `libunwind`, `pr-support`). The `.bss` is the runtime's one
global state (`S`, 175,248 bytes on this 32-bit target; `docs/STATE-ABI.md` gives 231,984 for a 64-bit host): its fixed heap
(`EXTRT_HEAP_BYTES`, 64 KiB), object pool (`EXTRT_OBJ_BYTES`, 16 KiB) and class, instance and clock tables. They are
compile-time macros of `externals/extrt/extrt.c` that `build.sh` does not set; whether 175 KB of `.bss` fits the OWL's RAM
region for a patch is not measured.

**Undefined soft-double and libm symbols of the library's members** (`nm -u` of the objects `build.sh arm` writes; a class
not listed has none):

| Member | Soft-double helpers | libm |
|---|---|---|
| `extrt.o` | `d2f dadd ddiv dmul dsub dcmpge dcmpgt dcmple dcmplt` | none |
| `bob~.o` | `d2f dadd ddiv dmul dsub f2d i2d dcmpgt dcmple dcmplt` | none |
| `phasewrap.o` | `d2f dadd dmul dsub f2d i2d` | none |
| `degrade.o` | `d2f dadd dmul f2d` | `fmod`, `pow` |
| `downsamp.o` | `d2f dadd f2d` | `fmod` |
| `choice.o` | `d2f ddiv f2d` | `log`, `sqrt` |
| `atodb.o` | `d2f dmul f2d` | `log10` |
| `peakamp.o` | `d2f dmul f2d` | none |
| `dbtoa.o`, `Pow~` (`pow.o`) | `d2f f2d` | `pow` |
| `modulo.o` | `d2f f2d` | `fmod` |
| `trunc.o` | `d2f f2d` | `trunc` |
| `avg.o`, `lrshift~.o`, `clip.o`, `delta.o`, `maximum.o`, `minimum.o`, `rdiv.o`, `rminus.o`, `thresh.o`, `zerox.o` | none | none |

The libm names come from newlib's libm (`-lm`), not from `-fmath=host`: eight of the 21 classes need it (`atodb~`,
`dbtoa~`, `Pow~`, `degrade~`, `downsamp~`, `modulo~`, `trunc~`, `choice`), which is a flash question for a patch that uses
one; an `avg~` or `lrshift~` patch links none of it.

**What the `avg~` link pulls in.** With `--gc-sections` the library's functions that call a soft-double helper in the
`avg~` image are the start (then `pdlang_ext_start`, now `pdlang_ext_start_block`) and `pdlang_ext_new_floats`: one `__aeabi_d2f` each (the sample rate and the creation
arguments arrive as `double`), run once at init. The `avg~` link adds no helper symbol to the baseline's, whose own object
(`-fprecision=single` keeps the double time of the queue, section 9.3) and the host's `vfprintf` already hold every helper
symbol the `avg~` image has (27, counting the `__muldf3` / `__aeabi_dmul` aliases).
The patch with `peakamp~`, the only lowered class with a clock, also reaches `clock_delay`, `pdlang_ext_clock_fire`,
`pdlang_ext_clock_take` and `peakamp_dsp` / `peakamp_new`, and the object's own `pdlang_process` and `pdlang_q_p0` call
helpers for the `double` time the clock entries take (`pdlang_ext_set_systime`, `pdlang_ext_clock_take`): per tick, once per
`perform` of a clock class. Whether an integer pair would pay is answered in `docs/DESIGN-externals.md` 2.9.

**Not measured.** Cycles of any of it (the pedal; the per-tick `clock_take` double in particular); a real OWL host
(OwlProgram's wrapper has no stdio and its own `pdlang_host_print`, so every figure above includes the test host's
`vfprintf` family); the OwlProgram link of a patch with externals (the project links with `arm-none-eabi-gcc` and
`--specs=nosys.specs`, not with OwlProgram's makefile); the RAM region the 175 KB `.bss` lands in.

### 11.1 The externals runtime pools an `avg~` patch needs, and the OWL2 stack they leave (static and native, not run on a device)

OwlProgram's OWL2 link script ends the stack at the patch RAM's start + 80 KiB (81,920 B), the image's `.text`, `.data` and
`.bss` from the start up, so the stack is 81,920 - `.text` - `.data` - `.bss`. The same reproducer as above
(pdlang-cyclone's `tests/lib/pextlib_a_avg_phasor.pd`, `--ext-path` its `descriptors/`, its `make lib` library).

**Method.** Debug `pdlang`, the CI image, nothing run on a device.

1. The smallest pools, natively: the patch compiled for the host (`pdlang -c --ext-path=<cyclone>/descriptors p.pd
   -emit-header -o p.o`), linked with the cyclone library (`make -C <cyclone> lib TARGET=native`), a runtime built with the
   arm case's `-D` values but the pool under test, and a host that sets `pdlang_ext_set_print` before `pdlang_init`, reads
   `pdlang_ext_failed()` / `pdlang_ext_inert(0)` after it and renders 94 blocks of 512 frames. A pool is bisected in 16 B steps
   (`pd_new` and the heap round to 16) down to the smallest at which `pdlang_ext_failed()` stays 0 and the render's checksum
   equals the arm-pool build's.
2. The other pools: `externals/ext_pool_check.sh --classes <file of avg~:src/avg.c> --src <cyclone> --inc <cyclone>/src/shared
   --desc-dir <cyclone>/descriptors`.
3. The Cortex-M link: `pdlang -c -fcompat=pdlang --target=thumbv7em-none-eabihf -fmath=host -fprecision=single
   --ext-path=<cyclone>/descriptors p.pd -emit-header -o p.o`, the library `make lib TARGET=arm`, the runtime `externals/build.sh
   arm <out> --extrt-only [--extrt-flags "-DEXTRT_HEAP_BYTES=<n> -DEXTRT_OBJ_BYTES=<m>"]`, linked `arm-none-eabi-gcc -mcpu=cortex-m4
   -mthumb -mfloat-abi=hard -mfpu=fpv4-sp-d16 --specs=nosys.specs -O2 -Wl,--gc-sections -Wl,-Map=x.map` with the least host
   (no stdio, no malloc: a static ctx of the patch's one block, the print hook, `pdlang_init`, a `pdlang_process` loop), then
   `arm-none-eabi-size`; the runtime's stack use from `--extrt-flags -fstack-usage`.

**The pools `avg~` uses** (one box; `avg~` is `size 64`, `heap_ctor const 0`, `heap_msg 0` in its descriptor):

| Pool | `avg~` patch uses | arm value |
|---|---|---|
| `EXTRT_HEAP_BYTES` | 0 (16 B, the smallest array, passes) | 36,864 |
| `EXTRT_OBJ_BYTES` | 64 (48 fails: `pdlang: avg~ object pool full (64 bytes requested), call abandoned`, the box inert) | 6,144 |
| `MAX_SYMS` / `SYM_CHARS` | 2 symbols, 9 characters | 128 / 1,024 |
| `MAX_METHODS` | 2 | 16 |
| `MAX_SIG` | 1 | 8 |
| `CHAIN_WORDS` | 5 | 24 |

`ext_pool_check.sh` reports the object pool as 2,048 (64 B x the 32 instances a patch may hold); one box uses 64. The 64 B is
the 64-bit host's struct; on Cortex-M it is no larger (its pointers are 4 B).

**The OWL2 stack** (bytes; `S` is the runtime's state, `arm-none-eabi-nm -S` of `extrt.o`):

| Runtime pools (heap / object) | `.text` | `.data` | `.bss` | `S` | stack under 80 KiB |
|---|---|---|---|---|---|
| arm values, 36,864 / 6,144 | 27,268 | 680 | 80,360 | 77,456 | -26,388 |
| 8,192 / 3,072 | 27,268 | 680 | 48,616 | 45,712 | 5,356 |
| 4,096 / 2,048 | 27,268 | 680 | 43,496 | 40,592 | 10,476 |
| 16 / 64 (the `avg~` patch's use) | 27,204 | 680 | 37,432 | 34,528 | 16,604 |
| the patch's own pools (then `--pools-from` its header; now its `externals` block): 16 / 64, 1 class of 2 methods, 1 instance, 1 let, 1 signal, 1 clock | 26,884 | 680 | 6,088 | 3,184 | 48,268 |

The host here is smaller than OwlProgram's (the device's 8 KB / 4 KB heap builds left 3,400 / 8,520 B), so on the device each
figure is lower by that difference, about 2 KB. With only the heap and the object pool at the patch's use the runtime's state is
still 34,528 B: the tables sized for the compiler's limits (32 classes of 16 methods, 32 instances with their signal records and
chains, 64 inlets and outlets). The last row is the runtime built for the patch (`externals/build.sh arm <out> --extrt-only
--pools-from p.h` as the library was then built; today the compiler sizes the same tables in the patch's `externals` block
and the heap the boxes share is the host's, given to `pdlang_init_blocks` (`pdlang_heap_size()` bytes at least, 0 for this
patch: `avg~` allocates nothing), which `pdlang_init` gives the start after `pdlang_extrt_abi_4`, docs/DESIGN-externals.md
1.1a, and `--pools-from` is a
usage error): every table at the
patch's count, the symbols (128 / 1,024) and the chain (24 words) at the arm values; natively the same patch renders the same
checksum with that runtime as with the default one, `pdlang_ext_failed()` 0.

**The stack the runtime needs** (`-fstack-usage`, arm, bytes per frame): `pdlang_ext_call_f` 2,088 (its 256-atom call buffer),
`vsay` 1,480 (a post's 1,000-character line), `pdlang_ext_new_floats` 560, `emit` 304, `pdlang_ext_new` 232, `pdlang_ext_dsp` 208,
`run_frame` 192. A message to `avg~` (`bang`, from the patch's `metro`) runs `pdlang_ext_call_f` -> `run_frame` -> `do_call` ->
`avg_bang` -> `emit`: at least 2,672 B in the runtime, plus 1,480 B when the call posts, on top of `pdlang_process`'s frames.

**Readings.**
- The device's small-pool builds (heap 4,096 / 8,192 with an object pool of 2,048 / 3,072) initialise `avg~` natively with
  `pdlang_ext_failed()` 0, the box not inert and the render's checksum, peak and RMS those of the arm-pool build. Their silence on OWL2
  (65 cycles a block, no message) is therefore not a pool too small in `pdlang_init`. A forced failure (an object pool of 16 B)
  leaves the left channel playing (`phasor~` -> `dac~` is no external) and only the right channel zero, so "does nothing" is not
  that failure's signature either. Unknown: what stops the device build; the next device run sets `pdlang_ext_set_print`
  before `pdlang_init` and reports `pdlang_ext_failed()`, which tells a runtime failure from anything else.
- The 8 KB-heap build's 3,400 B of device stack is close to one `avg~` message with a post (about 4,150 B in the runtime): a
  build for OWL2 takes the smallest pools the patch needs to leave the most stack.

## 12. Genius device run: C externals, the device kit, hvcc 0.17.3 and `-fprecision=single` (2026-11-22)

Device run on **OWL Genius** (OWL3, STM32H7), firmware Genius v22.4.0, 48 kHz, block 128, so **1% CPU = 100
cycles/sample** here. OwlProgram `feature/pdlang` at `45562f8f` (block-allocating wrapper), plus a wrapper change for
this run (`pdlang_host_print`, `pdlang_host_print_str` and its own `vsnprintf`). Every patch was loaded from RAM. Not
run on the OWL2 pedal; only the OWL2 link of 12.1 was tried. Measurements only below.

### 12.1 C externals (cyclone `avg~`): links and runs only after three fixes

Patches pdlang-cyclone's `tests/lib/pextlib_a_avg_phasor.pd` and `pextlib_b_avg_noise.pd`, built as section 11
(`-fcompat=pdlang -fmath=host -fprecision=single`) and linked with `libpdlang_ext.a` (51 of 51 classes built).

- **OWL2 pedal: does not link.** `.bss` overflows PATCHRAM by 87,112 B, and by 57,808 B with the wrapper fixes. The
  runtime's static state is 175 KB (`EXTRT_HEAP_BYTES` 64 KB, `EXTRT_OBJ_BYTES` 16 KB, plus the tables).
- **Genius: links only with two wrapper fixes.** The wrapper must define `pdlang_host_print` (referenced from
  `pdlang_q_xpost`). The externals runtime's `vsnprintf` pulls in newlib stdio and its file syscalls (`_close`, `_lseek`, `_read`,
  `_write`), which an OWL patch has none of; the wrapper now supplies a `vsnprintf` built on OWL's `msg_itoa` /
  `msg_ftoa`. Then about 29.4 KB binary, 176 KB `.bss` (fits the Genius's 512 KB PATCHRAM).
- **Load fails: a trap in the runtime.** `externals/extrt/extrt.c` lines 328 and 360 read `va_arg(ap, t_atomtype)`. GCC
  warns the code aborts and emits `udf #255` in `class_new` and `class_addmethod`, so the first external's setup
  traps. A value of a type narrower than `int` passed through `...` is promoted to `int`, so reading it back as the
  enum is undefined; on `arm-none-eabi` (AAPCS short enums, likely the reason) GCC replaces it with a trap. CI builds
  with clang on x86-64, where the enum is `int`-sized, so it never trapped there. A smaller heap fails the same way.
- **With `(t_atomtype)va_arg(ap, int)`** (a scratch copy of the runtime): both patches load and run, **2% CPU** and about
  **5.3 KB** memory each, stable over 20 s. Recording of patch a: left a 0..1 ramp at 219.8 Hz (the 220 Hz phasor),
  right a stepped signal (the stepped average). Patch b: noise left (RMS 0.29), a stepped average near 0.50 right.
  These patches have no timecode channel, so there is no aligned comparison against a render.

### 12.2 The device kit (15 probes, both modes): CPU only

All 30 builds load and run, 2-6% CPU, each registering 5 parameters.
**No recordings:** USB audio capture on this firmware twice ended in "ADC start failed" on the device, so
the kit's `compare_all.sh` was not run and section 8.5's audio check is still open on the Genius.

### 12.3 hvcc 0.17.3 against pdlang hvcc mode (hvcc mode against hvcc on the device, section 6 Q4)

hvcc 0.17.3 with the c2owl channel-default patch. pdlang hvcc mode built two ways: `-fmath=host
-fprecision=single` (OwlProgram's defaults) and `-fmath=libm`.

| Patch | hvcc 0.17.3 | pdlang hvcc, host | pdlang hvcc, libm |
|---|---|---|---|
| Kick_Drum | 5% | 4% | 4% |
| Flanjoe | 7% | 7% | 6% |
| messydelay | 4% | 3% | 3% |
| Wavefolder | 12% | 12% | 12% |
| Granular_Delay | 15% | 13% | 14% |
| Cloud_Delay | 11% | 12% | 12% |
| PD_Phaser | 9% | 9% | 9% |
| Jet_Engine | 11% | 10% | 10% |
| Lich_Margot_Chorus | 14% | 13% | 13% |
| ACID_Groovebox | 8% | 9% | 9% |
| Fascination_III | not run | 17% | 18% |
| MonoLooper | 3% | 5% | 5% |
| GlitchyMonoLooper | 3% | 5% | 5% |
| PD_Sampler_Looper_tutorial | 3% | 4% | 4% |
| Desktop_Sampler | 2% | 4% | 4% |

- Within one point on 10 of the 14 compared. pdlang hvcc mode is **1-2 points (100-200 cycles/sample) slower on the
  three loopers and Desktop_Sampler**, which run at 2-3% on hvcc: the open gap to hvcc on the device. Cloud_Delay and
  ACID_Groovebox are one point over, within the resolution.
- The program-stats memory figures are not comparable between builds (they count heap allocations only: Cloud_Delay
  8 KB with hvcc, 973 KB with pdlang).

### 12.4 `-fprecision=single` before and after (section 9.4's re-measure list)

libm maths, so only the precision changes.

| Patch | pdlang double | pdlang single | libpd double | libpd single |
|---|---|---|---|---|
| Kick_Drum | 6% | 6% | | |
| Flanjoe | 8% | 8% | 17% | 7% |
| messydelay | 5% | 5% | | |
| Wavefolder | 11% | 11% | | |
| Granular_Delay | 9% | 9% | 33% | 9% |
| Cloud_Delay | 11% | 11% | 30% | 11% |
| PD_Phaser | 7% | 7% | 16% | 7% |
| Jet_Engine | 12% | 11% | 12% | 11% |
| Lich_Margot_Chorus | 13% | 12% | 32% | 13% |
| ACID_Groovebox | 10% | 10% | | |
| Fascination_III | 17% | 17% | | |
| MonoLooper | 5% | 5% | | |
| GlitchyMonoLooper | 5% | 5% | | |
| PD_Sampler_Looper_tutorial | 3% | 3% | | |
| Desktop_Sampler | 3% | 3% | | |

As section 9.4 predicted: pdlang mode is unchanged within the 1% resolution (Jet_Engine and Margot Chorus one point
lower); libpd mode with `single` drops to pdlang mode's level wherever `vd~` dominates (Granular_Delay 33 to 9%,
Cloud_Delay 30 to 11%, Margot Chorus 32 to 13%), and Jet_Engine (no `vd~`) stays at 12 / 11%.

### 12.5 Still open after this run

Audio on the device (no recordings: the USB capture error), the OWL2 pedal run of anything with externals (the heap
does not fit), Fascination_III on hvcc 0.17.3, and the DWT cycle counts (section 7).

## 13. The Cortex-M7 target (`-mcpu=cortex-m7`, OWL3)

OWL2 (STM32F4, Cortex-M4F) is the thumbv7em default (`cortex-m4`, FPv4-SP-D16); OWL3, the Genius (STM32H7, Cortex-M7),
is `--target=thumbv7em-none-eabihf -mcpu=cortex-m7` (FPv5-D16, double precision; docs/CLI.md `-mcpu=`,
docs/TOOLCHAIN.md). OwlProgram builds `PLATFORM=OWL3` with `-mcpu=cortex-m7 -mfloat-abi=hard -mfpu=fpv5-d16`
(`compile.mk`), but its `pdlang.mk` passes no `-mcpu` to pdlang yet: an OWL3 build takes the M4F object until
OwlProgram adds `-mcpu=cortex-m7` to `PDLANGFLAGS` for `PLATFORM=OWL3`. That change is OwlProgram's.

### 13.1 First M7 measurement: an `llc` wrapper (Genius, 2026-11-26)

Taken before the flag existed: pdlang's own LLVM IR compiled with `llc -mcpu=cortex-m7 -mattr=+fp-armv8d16` (a wrapper
in place of `pdlang -c`) and linked through OwlProgram unchanged. CPU %:

| Patch | hvcc 0.17.3 | pdlang, M4F target | pdlang, M7 target |
|---|---|---|---|
| Wavefolder | 12 | 12 | 2 |
| Granular_Delay | 15 | 13 | 5 |
| Lich_Margot_Chorus | 14 | 13 | 6 |
| Cloud_Delay | 11 | 12 | 6-7 |
| Jet_Engine | 11 | 10 | 6 |
| PD_Phaser | 9 | 9 | 4 |
| ACID_Groovebox | 8 | 9 | 6 |
| Flanjoe | 7 | 6 | 4 |
| Kick_Drum | 5 | 4 | 2 |
| messydelay | 4 | 3 | 3 |
| MonoLooper, GlitchyMonoLooper (each) | 3 | 5 | 3 |
| PD_Sampler_Looper_tutorial | 3 | 4 | 3 |
| Desktop_Sampler | 2 | 4 | 2 |
| Fascination_III | - | 17 | 9 |
| Total (14, without Fascination_III) | 107 | 109 | 55 |

The cause: pdlang emits `llvm.maxnum` / `llvm.minnum` / `llvm.floor` as intrinsics. The M4F has no `vmaxnm` /
`vminnm` / `vrintm`, so LLVM lowers them to newlib `fmaxf` / `fminf` / `floorf` calls (tens of cycles each, through
`__fpclassifyf`); on the M7 each is one instruction. The M7's double-precision FPU also computes the initialisation's
double maths inline (`.f64` instructions in place of `__aeabi_d*` calls). The looper and Desktop_Sampler excess over
hvcc (1-2 points) is gone on the M7.

### 13.2 The same objects through the real flag (static, no hardware)

`pdlang -c --target=thumbv7em-none-eabihf [-mcpu=cortex-m7]`, the instructions of `llvm-objdump -d --mcpu=<cpu>` and the
call relocations: `.text` bytes and the `fmaxf` / `fminf` / `floorf` calls (M4F) against the `vmaxnm` / `vminnm` /
`vrintm` instructions (M7). hvcc mode is `-fcompat=hvcc`; pdlang mode has the OWL device flags `-fmath=host
-fprecision=single -ffast-math`.

| Patch | mode | M4F `.text` | M4F calls max / min / floor | M7 `.text` | M7 `vmaxnm` / `vminnm` / `vrintm` |
|---|---|---|---|---|---|
| Wavefolder | hvcc | 5864 | 17 / 19 / 0 | 5440 | 19 / 19 / 0 |
| Granular_Delay | hvcc | 7426 | 6 / 5 / 8 | 7236 | 6 / 5 / 8 |
| PD_Phaser | hvcc | 6290 | 3 / 3 / 6 | 6052 | 3 / 3 / 7 |
| Wavefolder | pdlang | 8604 | 8 / 10 / 0 | 8104 | 11 / 10 / 0 |
| Granular_Delay | pdlang | 9786 | 1 / 0 / 1 | 10764 | 1 / 0 / 1 |
| PD_Phaser | pdlang | 7762 | 2 / 1 / 2 | 7724 | 2 / 1 / 4 |

No M7 object calls `fmaxf`, `fminf` or `floorf`, and no M4F object has a `.f64` instruction. The M7 objects do have
`.f64` instructions (7 to 47 per patch: the double maths the M4F calls `__aeabi_d*` for), which is the likely reason
Granular_Delay's pdlang-mode M7 `.text` is the larger one (not broken down further). In hvcc mode with `-ffast-math` (the `nnan` marking of section 8.4) the M4F
objects change (compare and select in place of the calls) and the M7 objects are byte-identical to those without the
flag: `vmaxnm` / `vminnm` are IEEE maxNum / minNum, so the marking needs no CPU condition. Without `-mcpu` (and with
`-mcpu=cortex-m4`) the objects of these patches and of test-osc.pd are byte-identical to the build before the flag.

### 13.3 Re-measure through the real flag (a device claim needs a pedal run)

Section 13.1 measured `llc` on pdlang's IR, not `pdlang -c -mcpu=cortex-m7`: pdlang's own mid-end (`-O2`) now runs with
the M7's TargetMachine too, so the objects can differ from the wrapper's. To re-measure on the Genius with OwlProgram
passing `-mcpu=cortex-m7` for `PLATFORM=OWL3`: the 15 patches of the table (Wavefolder, Granular_Delay,
Lich_Margot_Chorus, Cloud_Delay, Jet_Engine, PD_Phaser, ACID_Groovebox, Flanjoe, Kick_Drum, messydelay, MonoLooper,
GlitchyMonoLooper, PD_Sampler_Looper_tutorial, Desktop_Sampler, Fascination_III), CPU % in hvcc and pdlang mode, and
the audio of Wavefolder and Granular_Delay (the largest drops) against the M4F build when the USB capture works.

## 14. The per-sample loop census (static, `-mcpu=cortex-m7`)

What each signal kernel's per-sample loop holds on `--target=thumbv7em-none-eabihf -mcpu=cortex-m7 -O2`, and which of
it only matters at a tick start, a tick end or a message. It scopes the code motion requested on 2026-11-27
(line~'s step into the run header, the pd filters' tick-end flush and tick counter out of the
loop, tabplay~ / tabwrite~'s message decoding at delivery, 32-bit sample counters). Static counts only: the device
figures quoted beside them are from OWL Genius on an earlier build, not re-measured here.

### 14.1 Method

- Probes: the loop census's `plc_*.pd`, written by its `gen_probes.py` (one kernel each, its signal inputs
  from `adc~`, its control inlets from an idle `[r pin]`, a ramping `line~`, a message-set `tabplay~`, an idle
  `tabwrite~`); `plc_base` is the `adc~ -> dac~` pass-through every loop also holds. 27 probes: the requested list
  (osc~ with a signal frequency and constant, line~, vd~, tabread4~, the pd filters, mtof~, biquad~, snapshot~,
  tabosc4~, vcf~, tabplay~, tabwrite~) plus every other kernel a grep of the lowering finds with a tick counter, a
  tick-position test or a 64-bit conversion (slop~, delread4~, phasor~ with a signal input, env~, threshold~), and
  delread~, tabread~, samphold~, noise~ as controls; since section 20 also `plc_vdpin` and `plc_vdlop`, a `vd~` in the
  pd modes' block loop (a parameter-set gain after it) and in their tick runs (a `lop~` after it): 29. Not covered: `vline~` (this form is refused in every mode:
  docs/FORMS.md), `slop~` in hvcc mode (unsupported).
- Builds: `pdlang -S -emit-llvm` and `pdlang -S`, both `-O2 --host-receive-all` (an `[r pin]` stays a live input, as
  an OWL parameter does), in six specs: each mode at the default precision and with the device flags `-fmath=host
  -fprecision=single`. The device specs are the tables' columns; the default precision differs only for vd~ /
  delread4~ (libpd 91/106 per sample against 86/101), env~ (+2), mtof~ (+2, a double `exp`) and tabosc4~ (asm 76
  against 81).
- Counting (`loop_census.py`; self-test `test_aeabi_census.py`): the sample loop is the IR's natural
  loop headed by the lowering's `i.body`, less any loop nested in it; per sample = its instructions / its unroll
  factor (the induction's step: hvcc mode unrolls a loop with no queue 4 times, a remainder loop is not counted). The
  count is static: each instruction once, whichever branch a sample takes; in brackets in 14.2, those on every
  iteration (blocks that dominate the latch), the rest sitting behind a once-per-tick branch. Each IR value gets a
  class from its name (the kernel's own values, the I/O, the loop control, the `ctl_now` sample clock, the queue).
  The asm count is pdlang's own `-S` text: its loops come from its control-flow graph and are named through llc,
  which writes the same IR as verbose assembly whose block comments carry the IR names; the loops are matched by
  order and depth (`map=ok` on all 160 builds; llc's registers differ from pdlang's, so only its loop names are
  used).
- Copies of the sample loop: a patch with a pd-mode `tabwrite~` gets the per-sample body twice, a recording copy
  (`i.body`) and an idle one (`i.body.idle`), and a run enters one of them (section 29.4); a later lowering may add
  other `i.body.<tag>` copies. The census groups the loops by copy (the header's name less a remainder's `.epil` /
  `.prol` / `.part` suffix), counts each copy alone (its own asm loop is llc's loop holding that copy's header, its
  own `map`), and a row's figures and flagged kinds are the most any one copy holds, so a row stays a per-sample cost
  comparable with a one-copy build; each copy's own figures are in `copies.tsv` and in braces in the summary. A
  build with one copy counts as before. On `Desktop_Sampler/sampletest.pd` (`--receives device`) the pdlang- and
  libpd-mode rows read 48 / 52 on the M7 (`i.body` 48 / 52, `i.body.idle` 25 / 22) and 48 / 51 on the M4 (25 / 23
  idle), where the sum was 73 / 74: the copies match 29.4's llc counts (52 / 22 and 51 / 23); hvcc mode, one copy,
  is unchanged (73 / 69 M7, 73 / 73 M4). Of the probes, only `plc_tabwrite`'s pd-mode rows move (50 / 43 to
  35 / 34; idle copy 15 / 9, 9.25 in pdlang mode).
- The flagged kinds per sample: IR `fdiv`, `fptosi` / `fptoui` to i64, i64 `add` / `sub`, `select`, compares, tick
  tests (`icmp eq|ne i32 %x, 63|64`, `and i32 %x, 63`), state and I/O loads / stores, tick-counter stores, calls; asm
  `vdiv`, `__aeabi_f2lz`, `__aeabi_uldivmod`, `adc` / `sbc` (the high halves of an i64 add, sub or compare), `vsel`,
  IT blocks, `vmrs`, loads, stores, calls; `fn_uldivmod` counts the division anywhere in the process function.

### 14.2 Instructions per sample (IR / asm; every iteration in brackets; device flags)

| probe | hvcc mode | libpd mode | pdlang mode | device, cycles/block hvcc -> pdlang |
|---|---|---|---|---|
| base (adc~ -> dac~) | 9.75/9 | 9.75/9 | 9.75/9 | baseline (noise~ -> dac~ 4,044) |
| osc~ signal freq (superseded: 30.2) | 27.75/28 | 73.5/76.5 | 73.5/76.5 | +8,712 |
| osc~ 440 | 23.75/23 | 46/47.5 | 21.75/20 | faster in pdlang mode |
| phasor~ signal freq | 21/20 | 39/44 | 39/44 | - |
| tabosc4~ signal freq | 45/60.5 | 80/81 | 80/81 | faster in pdlang mode |
| noise~ | 12.75/13 | 15.75/15 | 15.75/15 | - |
| line~ ramping | 39/32 (31/29) | 64/70 | 64/69 | +5,138 |
| vd~ | 45/58 | 86/101 | 86/101 | +4,747 |
| delread4~ | 45/58 | 86/101 | 86/101 | (vd~'s kernel) |
| delread~ 10 | 24/23 | 24/23 | 24/23 | - |
| tabread4~ | 33.5/43 | 46.5/45 | 46.5/45 | +3,450 |
| tabread~ | 18.75/23 | 17.75/19 | 17.75/19 | - |
| tabplay~ (message-set) | 80/140 (72/132) | 57/115 | 57/117 | ~23,000 above baseline, every mode |
| tabwrite~ (idle) | 53/56 (45/51) | 53/58 (52/56) | 53/58 (52/56) | hvcc mode ~+8,000 |
| lop~ | 38/30 (30/27) | 34/33 | 34/33 | +2,003 |
| hip~ | 42/33 (34/30) | 38/38 | 38/38 | +3,420 |
| bp~ | 27.5/22 | 39.5/38 | 39.5/38 | +1,648 |
| rpole~ | 13.75/12 | 33/32 | 33/32 | +1,366 |
| cpole~ | 20/19 | 49/45 | 49/45 | +3,450 |
| slop~ | refused | 44/45 | 44/45 | - |
| biquad~ | 27.5/22 | 37/30 | 37/30 | +486 |
| vcf~ | 63/52 (55/49) | 164/241 (99/84) | 164/243 (99/85) | faster in pdlang mode |
| mtof~ | 16/15 | 20/21 | 20/21 | +1,705 |
| samphold~ | 16/16 | 16/16 | 16/16 | - |
| snapshot~ | 41/42 (23/26) | 20/19 | 20/19 | faster in pdlang mode |
| env~ | 57/86 (30/39) | 65/67 (21/20) | 64/67 (21/20) | - |
| threshold~ | 86/118 (51/64) | 78/78 (18/17) | 78/81 (18/17) | - |

hvcc mode's loop is unrolled 4 times in a patch with no queue (a quarter of the loop control per sample); a patch
with a `[r pin]` (line~, lop~, hip~, snapshot~, tabplay~, tabwrite~, vcf~, env~, threshold~) tests the queue every
sample in hvcc mode and is not unrolled. The faster-in-pdlang-mode rows are consistent with these counts except
vcf~ and tabosc4~, whose larger static loops hold branches (vcf~ runs 99 of its 164 IR instructions on every
iteration; its exactness path sits behind a branch).

### 14.3 Each flagged group, classified (pdlang mode; libpd mode the same unless said)

Classes: **sample** (needed per sample), **tick start**, **tick end**, **message** (decoding a message value every
sample), **64-bit counter**, **aliasing** (a reload or store of the kernel's own state each sample only because the
ctx pointer is not `noalias`: a later step that makes it `noalias` may remove the load / store, never the test, select
or conversion). The move column names the request's point (1 tick start into the run header, 2 tick end at the run
end, 3 message decoding at delivery, 4 32-bit counters).

| kernel | per sample (pdlang mode) | class | IR that shows it | move |
|---|---|---|---|---|
| every pd-mode run loop (a queue patch or a kernel with a tick counter; 1 per sample there, 0.25-0.5 in an unrolled loop) | i64 induction add + compare: 2 `adc`/`sbc` | 64-bit counter | `%i.next = add i64 %i.1, 1`, `%blk.more = icmp ult i64 %i.next, %blk.jend.v` | 4: an i32 induction (a run is at most 64 samples) |
| every queue patch, every mode | sample clock: 1 load, 1 add, 1 store | aliasing + counter | `%ctl_now.v = load i32, ptr %ctx`, `%ctl_now.next = add i32 %ctl_now.v, 1`, `store i32 %ctl_now.next` | 4: the run's start plus the loop index |
| hvcc mode, every queue patch | queue due test: 1 load, 1 compare, 1 branch | message | `%q.min = load i32 ..`, `%q.due.not = icmp ugt i32 %q.min, %ctl_now.v` | hvcc-mode block processing |
| lop~, hip~, rpole~, slop~ (bp~, cpole~: 1 counter, 2 flushes) | tick counter: load, add, `icmp eq 64`, select, store | tick end (the counter itself: aliasing) | `%pdlop_n1 = add i32 %pdlop_n, 1`, `%pdlop_end = icmp eq i32 %pdlop_n1, 64`, `%pdlop_n2 = select ..`, `store i32 %pdlop_n2` | 2: the counter from the run's tick offset |
| the same | PD_BIGORSMALL flush: `lshr`, `xor`, `and`, `icmp`, `and`, select, store | tick end | `%pdlop_fl1 = and i1 %pdlop_end, %pdlop_big`, `%pdlop_st = select i1 %pdlop_fl1, float 0.0, float %pdlop_y` | 2: flush once at a run that ends the tick |
| the same | the state reload / store (`pdlop_last`) | aliasing | `%pdlop_last = load float, ptr %ctx` | the `noalias` step |
| hip~ | `coef < 1` test and 2 selects | message (Pd's sighip_perform tests it once per block) | `%2 = fcmp olt float %pdhip_coef, 1.0`, `%pdhip_out = select i1 %2, ..` | 3: decide per run |
| osc~ signal freq | tick counter + phase renormalisation: `icmp eq 64`, 3 selects, 3 stores (`hi`, `lo`, `cnt`) | tick end | `%pdosc_wrap = icmp eq i32 %pdosc_cnt1, 64`, `%pdosc_lo_out = select i1 %pdosc_wrap, i32 0, ..` | 2 |
| osc~ signal freq | the rest (63 IR): Pd's double phase in integers | sample | `%pdoss_*`, `%pdosc_*` | out of scope |
| osc~ 440 | none in pdlang mode (its 1-word constant path); libpd mode keeps the 2-word path's tick counter (2 stores) | - / tick end | `%pdosc_cnt_out` (libpd) | 2 (libpd mode) |
| tabosc4~, vcf~ | a tick counter: `icmp eq 64`, select, store | tick end | `st_tick` 1 in classes / sites | 2 |
| phasor~ signal freq | step rounding (`pd_step_*`: 3 compares, 3 selects) | sample | `%pd_step_ro = select ..` | none (Pd's double phase) |
| line~ ramping | the step `(target - value) / ticks`: `fsub`, `sitofp`, `fdiv` (`vdiv`), `fmul`, 3 selects | tick start | `%qpdln_bin = fdiv float %qpdln_d, %qpdln_rf`, `%qpdln_inc = select i1 %qpdln_ret, float %qpdln_iin, ..` | 1: the inner loop `value += inc` |
| line~ ramping | the tick-start flush and snap (`qpdln_flush`, `qpdln_snap`), `at0` tests, the kernel's 7 state loads and 6 stores | tick start (+ aliasing) | `%qpdln_at0 = icmp eq i32 %qpdln_lo, 0`, `%qpdln_v2 = select i1 %qpdln_snap, ..` | 1 |
| line~ ramping | the tick-end update (`at63`, `qpdln_vb = fadd`, select, the counter `tl2`) | tick end | `%qpdln_upd = and i1 %qpdln_at63, %qpdln_has`, `%qpdln_v3 = select i1 %qpdln_upd, ..` | 2 |
| line~ ramping | `f += inc`, the output select | sample | `%qpdln_f1 = fadd float %qpdln_f, %qpdln_inc` | keep |
| vd~ / delread4~ | the tick position `fn` as a float, its counter (`sub 1`, `and 63`; a register, the cell loaded and stored once per call) and `fn - 64` for the ring index, since section 20 (was `63 - tick`, `~tick` and the tick counter) | tick start (a counter) | `%pdvd0_fnf = sitofp i32 %pdvd_fn ..`, `%pdvd_fn.w = and i32 %pdvd_fn.n, 63`, `%pdvd0_m0.neg = add i32 %pdvd_fn, -64` | section 20: `fn` counts down itself; from the run's offset with no mask costs more (LSR) |
| vd~ / delread4~ | the clamp, index wrap and 4-point read (11 selects) | sample (Pd's sigvd_perform) | `%pdvd0_d1 = select ..`, `%pdvd0_cix = select i1 %pdvd0_cist.not, ..` | keep |
| vd~, osc~ | no `fptosi .. to i64` in the loop in the census build (0 in every spec; `pd_osc1_inc`'s i64 conversion is a constant osc~'s init) | - | - | the requested list's i64 rows are not reproduced here |
| tabread4~ | the index clamp (2 compares, 4 selects) on a saturating conversion with no range test since section 19 (`fptoui.sat` read as signed) | sample (Pd's own clamp, tabread4_tilde_perform) | `%tr4_i = tail call i32 @llvm.fptoui.sat.i32.f32(..)`, `%tr4_lo = icmp slt i32 %tr4_i, 1`, `%tr4_frac = select i1 %tr4_lo, float 0.0, ..` | none: no tick or message work found |
| tabplay~ (every mode) | the play message decoded every sample: flag tests, 2 range tests, 2 `fptosi float .. to i64` (`__aeabi_f2lz`), `smax`, `umin`, an i64 add, 5 selects, the flag cleared (`store float 0.0`) | message | `%tabp0_s_i = fptosi float %tabp0_on to i64`, `%tabp0_l_i = fptosi float %tabp0_len to i64`, `store float 0.0, ptr %sunkaddr27` | 3: convert at delivery, keep i32 phase / limit |
| tabplay~ | bounds test, read, phase step (`tp_*`) | sample | `%tp_on = and i1 %tp_nn, %tp_lt` | keep |
| tabwrite~ (pd modes) | the start / stop message decoded every sample (`tabw0_st`, `tabw0_sp`, `tabw0_pos`, 3 selects, the flag cleared) and a tick counter (`tabw0_k`, `== 63`) | message; tick end | `%tabw0_ph1 = select i1 %tabw0_st, ..`, `%tabw0_last = icmp eq i32 %tabw0_k, 63` | 3; 2 |
| tabwrite~ (hvcc mode) | the command decoded and the idle position compared and stored every sample | message | `%hvtabw0_rec = fcmp olt float %hvtabw0_h1, ..`, `store float %hvtabw0_h2, ptr %ctx` | 3: decide once per run |
| snapshot~ | the tick's first sample kept: tick test, select, store | tick start (Pd's snapshot_tilde_perform keeps `in[0]` of each block) | `%snap.last.i = icmp eq i32 %snap.low.i, 0`, `%snap.nv.i = select ..` | 1: store once in a run that starts the tick |
| env~ | the tick-end test every sample; the analysis behind it (not on every iteration) | tick end | `%last.i = icmp eq i32 %low.i, 63` | 2: test once per run |
| threshold~ | the tick-start test every sample; behind it a constant recomputed each tick | tick start | `%isfirst.i = icmp eq i32 %lo6.i, 0`; `%mspt.i = fdiv float 6.4e4, %thr.sr.i` | 1; the `fdiv` to init |
| biquad~ | Pd's per-sample denormal test | sample (Pd's own rule) | `%pdbq_big = icmp eq i32 %pdbq_bm, 0` | keep |
| mtof~ | the range tests and an `expf` call | sample | `%expf = tail call float @pdlang_expf(float %pdsa_m)` | keep |
| run header (pdlang mode, a queue patch) | `__aeabi_uldivmod` 1-3 per run, 0 in the sample loop (libpd and hvcc mode: 0) | per run | `fn_uldivmod` | 4: the clock's sample count carried alongside |

### 14.4 The static checks of the 2026-11-27 request, and their counts today

Each is a column of `census.tsv` (per sample, device specs; the same at the default precision). Counts on 2026-11-28
after the changes below (the census before the 2026-11-28 change, in brackets where it differs):

| check | column (probe) | hvcc / libpd / pdlang today |
|---|---|---|
| no `vdiv` in line~'s inner loop | `a_vdiv` (IR `fdiv`) of `plc_lineramp` | 0 / 0 / 0 |
| no `__aeabi_f2lz` in tabplay~'s loop | `a_f2lz` (IR `fpto64`) of `plc_tabplay` | 2 / 0 / 0, hvcc mode's 2 off the every-iteration path |
| no per-sample tick test or counter store in the pd filters | `tick` / `st_tick` of `plc_lop`, `plc_hip`, `plc_bp`, `plc_rpole`, `plc_cpole`, `plc_slop` | - / 0 / 0 each (`tick` 1 each in the pd modes; `st_tick` 0) |
| no adds / adc sample counter in a per-sample loop | `a_adc` (IR `i64add` of class loop) of every probe | 0 / 0 / 0 (2 in every run-loop probe, 0.25-0.5 in an unrolled loop); the kernels' own i64 arithmetic stays: `plc_vcf` 9 (`i64add` 10, every=n) in the pd modes, `plc_tabplay` 1 (`%tabp0_sum`, every=n) in hvcc mode |
| no `__aeabi_uldivmod` in a per-sample loop | `a_uldivmod`; `fn_uldivmod` for the whole function | 0 everywhere; `fn_uldivmod` 0 / 0 / 1 (`plc_lop`) |
| no per-sample command decode or tick counter in tabwrite~ | `select` / `tick` / `st_tick` of `plc_tabwrite` | 0 / 3 / 3 `select`, - / 0 / 0 `tick` and `st_tick` (6 / 6 / 6, 2 and 1 before) |

2026-11-28, `tabwrite~`'s command decode, idle path and tick counter off the sample loop's every-iteration path (no
value changes; IR only; `eval/tabsig.rs` `hv_tabw_sample`, `hv_tabw_decode`, `tabw_sample`, `tabw_apply`,
`tabw_commit`, `lower/abi.rs` `tabw_run`, `lower/queue_gen.rs`). hvcc mode: the queue decodes a command where it stores
it (the value cell then holds the head the command sets: `f >= 0 ? trunc(f) : stopped`, or stopped; the last command of
a sample wins as before), so a sample tests the pending flag only and loads the head behind it; the write, the step
and the head store sit behind the `head < n` branch, and a stopped head writes nothing (it wrote the slot's unused
word before). The pd modes: the block loop's run header applies a pending command to the phase (the run's
deliveries are the only writes of its cells), a sample stages its write at the run's place in the tick (`blk.low`
plus the run's sample index, no counter in the slot), and the run end (`tabw.end`) commits the tick's staged writes
when the run ends the tick (a run never crosses one). A writer a `set` re-targets (`tabw_sample_sel`) and a writer in
a segment with no block loop (a cut tick's later segment, a timed plan) keep the per-sample decode and counter.
Per sample, IR/asm (every iteration in brackets), cortex-m7, all six specs alike:

| probe | hvcc | libpd | pdlang |
|---|---|---|---|
| `plc_tabwrite` | 51/59 (43/51) -> 49/46 (28/24) | 52/54 (51/52) -> 35/34 (35/34) | 52/54 (51/52) -> 35/34 (35/34) |

hvcc mode's `select` 6 -> 0 and `a_vsel` 5 -> 0; the pd modes' `tick` 2 -> 0, `st_tick` 1 -> 0, `select` 6 -> 3. No
other default probe's count moved. The OWL Desktop Sampler (`Desktop_Sampler/sampletest.pd`, `--mcpu cortex-m4`):
hvcc 75/94 (67/87) -> 73/75 (54/58), with `-ffinite-math-only` 75/97 (67/94) -> 73/81 (54/64), pdlang 112/141
(111/139) -> 94/112 (94/112), libpd 112/142 (111/140) -> 95/112 (95/112); `truncf` per sample 1 -> 0 in every mode
(hvcc keeps `tabread~`'s `fmaxf` / `fminf`, 1 each), pdlang `tick` 4 -> 2 (the rest is `line~`'s `%qpdln_lo`,
`%qpdln_at63`) and `st_tick` 1 -> 0. Static counts only: no device figure was taken.

2026-11-28, the sample counter and the pd filters' tick test out of the sample loop (no value changes; IR only;
`lower/abi.rs` `emit_block_loop`, `eval.rs` `PD_TICK_RUN_KEY`). The sample loop counts in i32 in every mode (the host's
`n` is an `int32_t`), widened to i64 only for a pointer index, so a Cortex-M steps it with one add: `a_adc` goes from
2 (0.25-0.5 unrolled) to 0 on every probe but the two kernels above. LLVM then strength-reduces the i32 loop (an
address induction and a trip count down by the unroll factor; `loop_census.py` reads the unroll factor from
the induction the exit compare reads), so a probe's static IR count can rise by about 1 while its asm count falls.
The pd filters with a block-end flush (lop~, hip~, slop~, rpole~, cpole~, bp~) store their state unflushed each
sample; the loop runs in runs that never cross a tick (the block loop's, or for a patch with no control plan a tick-run
header keyed on the first filter's block count) and after a run that ends a tick flushes each stepped filter's state
(`PD_BIGORSMALL`) and stores its count once (`tr.end`, `tr.flush`). On the root canvas a filter's count is the run's
place in the tick; a cut tick (a patch with a block unit) and a filter in a `switch~`-ed canvas (it runs only while on)
keep the per-sample count. vcf~ (its count is in `kernels.rs`) joined the tick runs later (section 22). Per sample,
IR/asm on every iteration, device specs (libpd / pdlang; the `fprecision=single` specs the same unless said):

| probe | hvcc | libpd | pdlang |
|---|---|---|---|
| `plc_lop` | 29/25 -> 27/21 | 29/27 -> 23/14 | 29/27 -> 23/14 |
| `plc_hip` | 33/28 -> 31/24 | 33/33 -> 27/20 | 33/34 -> 27/20 |
| `plc_bp` | 19.75/14.75 -> 20.75/11.5 | 32.25/29.25 -> 24/16 | 32.25/29.25 -> 24/16 |
| `plc_rpole` | 12/10 -> 13/6.75 | 28/26 -> 22/14 | 28/26 -> 22/14 |
| `plc_cpole` | 16.25/15 -> 17.25/11.75 | 42/37 -> 29/18 | 42/37 -> 29/18 |
| `plc_slop` | - | 39/40 -> 33/27 | 39/40 -> 33/27 |
| `plc_biquad` | 19.75/14 -> 20.75/10.75 | 32/26 -> 37/25 | 32/26 -> 37/25 |
| `plc_base`, `plc_delread`, `plc_samphold`, `plc_tabread` | 9.75/9 -> 10.75/5.75, 20.25/20.25 -> 21.25/17.75, 12.25/12 -> 13.25/8.75, 18.75/23 -> 19.75/19.75 | the same, `plc_tabread` 17.75/19 -> 18.75/15.75 | as libpd |
| `plc_noise` | 11/11.5 -> 10.25/8.5 | 14/13 -> 13.25/10.5 | 14/13 -> 13.25/10.5 |
| `plc_mtof` | 15/14 -> 19/13 | 22/23 -> 26/22 | 22/23 -> 26/22 |
| `plc_oscconst` | 22.75/21.5 -> 22/19 | 38.5/42.5 -> 36.5/39.25 | 21/20 -> 20.25/16.5 |
| `plc_oscsig` | 26/26 -> 27/22.75 | 67.5/74.5 -> 69/68.5 | 67.5/74.5 -> 69/68.5 |
| `plc_phasorsig` | 16/16 -> 17/12.75 | 33/39 -> 34/35.75 | 33/39 -> 34/35.75 |
| `plc_delread4`, `plc_vd` | 41.5/53 -> 43/45.5 | 88/103 -> 92/99 | 83/98 -> 87/94 (both; libpd single 83/98 -> 87/94) |
| `plc_env` | 30/37 -> 28/33 | 21/20 -> 20/18 | 21/20 -> 20/18 |
| `plc_lineramp` | 31/27 -> 29/23 | 46/48 -> 49/46 | 46/48 -> 49/46 |
| `plc_snapshot` | 23/26 -> 21/23 | 19/16 -> 24/14 | 19/16 -> 24/14 |
| `plc_tabosc4` | 40/50.5 -> 41.5/47.5 | 68/59.5 -> 69.5/56 (single 68/71 -> 69.5/68.5) | the same |
| `plc_tabplay` | 46/51 -> 44/47 | 22/27 -> 19.75/23.75 | 22/27 -> 19.75/24.75 |
| `plc_tabread4` | 33.5/43 -> 35/40.5 | 46.5/45 -> 48/42.5 | 46.5/45 -> 48/42.5 |
| `plc_tabwrite` | 45/50 -> 43/51 | 52/55 -> 51/52 | 52/56 -> 51/52 |
| `plc_threshold` | 51/64 -> 49/61 | 18/17 -> 20/15 | 18/17 -> 20/15 |
| `plc_vcf` | 54/48 -> 52/45 | 88/76 -> 90/70 | 88/78 -> 90/70 |

The asm count on every iteration falls on every probe and spec but hvcc-mode `plc_tabwrite` (50 -> 51). On the host
(x86-64, `bench_pd.py`, 5 rounds, base vs this change): hvcc mode within 0.5% on every row; the pd modes
unchanged or faster, e.g. `speed/test-15-obj-lop` 74.7 -> 48.3 ns/sample, `r4_sig_bp_step` 7.10 -> 2.73,
`speed/test-11-obj-bp` 117.8 -> 106.5. Static counts and host timings only: no device figure was taken.

2026-11-27, per-tick work out of the sample loop (no value changes; IR only). hvcc mode's `tabplay~` decodes a
pending command (`eval/tabsig.rs` `tabplay_apply`) in a block of its own, entered at a tick start with the command
flag set; elsewhere the decode's stores wrote back what they loaded. `plc_tabplay` (hvcc, both precisions) goes from
79/140 (71/132) to 84/127 (46/51) per sample: the static count rises by the branch, the every-iteration count falls by
the decode. Its two `fptosi .. to i64` stay in the loop's static count (`a_f2lz` 2) behind that branch; taking them
out of the loop needs the queue to deliver the command as integers (the control layer). A pd-mode `line~` (queue and
static schedule) computes its retarget's `biginc = (target - value) / ticks` in the block loop's run header
(`rt.rs` `emit_pd_line_biginc`): a run that holds a tick start begins with it, so the header sees the cells' tick-start
values. `plc_lineramp` (libpd and pdlang, both precisions) goes from 50/53 and 50/55 to 46/48, with no `fdiv` / `vdiv`
left in the loop. A `line~` in a `block~` region keeps its in-loop division. No other probe's count moved (the
pd modes' `plc_tabplay` stays 22/27). Static counts only: no device figure was taken.

What is left of the request after these (device specs, the census after the `tabwrite~` change): hvcc-mode `tabwrite~`'s
two per-sample tests (`%hvtabw0_pend = fcmp une` of the command flag, `%hvtabw0_rec = fcmp olt` of the head, with
their two loads, every=y; the head lives in the ctx, so a run with no run header reloads it each sample);
hvcc-mode `tabplay~`'s two `fptosi .. to i64`
(`%tabp0_s_i`, `%tabp0_l_i`, `a_f2lz` 2, every=n), which need the queue to deliver the command as integers; the
pdlang-mode run header's `__aeabi_uldivmod` (`fn_uldivmod` 1-3: `plc_biquad`, `plc_cpole`, `plc_hip`, `plc_lineramp`,
`plc_lop`, `plc_rpole`, `plc_slop`, `plc_tabplay`, `plc_tabwrite`, `plc_vcf` 1, `plc_env`, `plc_threshold` 2,
`plc_snapshot` 3; 0 in libpd and hvcc mode). The other kernels' tick tests (`tick`: `plc_delread4`, `plc_vd`,
`plc_snapshot`, `plc_vcf`, `plc_oscsig`, `plc_tabosc4` 1, `plc_env`, `plc_lineramp`, `plc_threshold` 2, libpd-mode
`plc_oscconst` 1) are their own kernels' (`kernels.rs`, `eval/tabsig.rs`), not the filters'.

To re-run (a release `pdlang`, in the image for `llc`):

    ci/container.sh run python3 loop_census.py --pdlang <pdlang> --out $SCRATCH_DIR/loop-census --jobs 8
    python3 loop_census.py --summary $SCRATCH_DIR/loop-census

`census.tsv` holds the per-sample columns, `classes.tsv` the same per class, `sites.tsv` every flagged IR line
(with `every` = y when it runs on every iteration). The census was taken on a build before the aliasing facts of
section 15: its groups classified "aliasing" are the traffic those facts target; re-run it to see what is left.

## 15. The ctx ABI's aliasing facts: the sample loop's static counts on the M7 (static, no hardware)

`pdlang_process` / `pdlang_process_in` tell LLVM that the ctx, each host-placed block and the channel buffers do not
overlap (`noalias` ctx and an alias scope per block plus one for the audio buffers, docs/STATE-ABI.md "Aliasing"), so
state stays in registers across the samples of one call. Measured on `pdlang -S --target=thumbv7em-none-eabihf
-mcpu=cortex-m7 -O2`, without the device flags, before (section 14's census build) and after (the build with the facts): the instructions, loads and
stores (`ldr*` / `vldr` / `ldm` / `pop` and `str*` / `vstr` / `stm` / `push`, a multiple transfer counted once) from the
sample loop's label to its backward branch, divided by the loop's unroll factor (the step of the IR's sample counter).
`plop.pd` is `[adc~] -> [lop~ 500] -> [dac~]`; `pdel.pd` adds `[delwrite~ dd 100]` / `[delread~ dd 10]` before the
`lop~`; Cloud_Delay is the PatchLibrary's `Cloud_Delay/cloud_delay.pd`, plain and with `--host-receive-all` (its
Channel-A..D receives live, as OWL builds it).

| Patch | mode | instructions / sample, before -> after | loads | stores |
|---|---|---|---|---|
| plop | hvcc | 13.0 -> 11.0 | 2.0 -> 1.0 | 3.0 -> 2.0 |
| plop | libpd, pdlang | 27.0 -> 21.2 | 3.0 -> 1.0 | 4.0 -> 2.0 |
| pdel | hvcc | 27.2 -> 21.0 | 5.2 -> 2.0 | 6.0 -> 3.0 |
| pdel | libpd, pdlang | 42.0 -> 33.8 | 6.0 -> 3.2 | 7.0 -> 3.2 |
| Cloud_Delay | hvcc | 159 -> 126 | 32 -> 14 | 11 -> 4 |
| Cloud_Delay | libpd | 453 -> 428 | 78 -> 55 | 27 -> 18 |
| Cloud_Delay | pdlang | 412 -> 403 | 64 -> 60 | 21 -> 19 |
| Cloud_Delay, host receives | hvcc | 166 -> 166 | 37 -> 36 | 11 -> 11 |
| Cloud_Delay, host receives | libpd | 412 -> 425 | 81 -> 87 | 20 -> 21 |
| Cloud_Delay, host receives | pdlang | 387 -> 384 | 55 -> 61 | 20 -> 16 |

In `plop` the loop is left with the input load and the two output stores per sample, in every mode; in `pdel` also the
delay line's write and read (its indices and the filter's state are held in registers). What is left in Cloud_Delay is
not the ctx / block / buffer overlap: with live receives the control queue runs inside the sample loop (its inlined
code reads and writes the ctx), and in pd mode a `block~` region's 64-word ring in the ctx is indexed at run time, so
it may alias every other ctx cell. An experiment giving that ring a scope of its own (opt + llc on the IR) takes the
pdlang-mode loop's stores from 17 to 8, but the loads rise from 58 to 79 (register spills) and the instructions from 383
to 386: no static gain on the M7. The renders and traces of the table and vanilla-object rows, plibpd-gate and fmpd-gate are byte
for byte the base's. A CPU % needs a pedal run.

## 16. max~ / min~ in the pd modes on the Cortex-M4 (static, the base build -> this change, `-mcpu=cortex-m4`)

FPv4-SP has no min / max instruction, so every `llvm.maxnum.f32` / `llvm.minnum.f32` is a call to newlib's `fmaxf` /
`fminf` on the M4F (each with two `__fpclassifyf` NaN tests); the M7's FPv5 has `vmaxnm` / `vminnm`. Pd's own
`max~` / `min~` kernels are a compare and a select (`src/d_arithmetic.c` `max_perf8` / `scalarmax_perf8` `f > g ? f :
g`, `min_perf8` / `scalarmin_perf8` `f < g ? f : g`), and libpd's `-ffast-math` `d_arithmetic.o` orders each as one
`maxps` / `minps` (`maxss` / `minss`): two signals give `r > l ? r : l` (`r < l ? r : l`; inlet 0's value on a tie or
a NaN), a scalar right operand (the creation argument, or nothing on the inlet) gives `l > k ? l : k` (`l < k ? l :
k`; the scalar's). In libpd and pdlang mode `max~` / `min~` now lower to that `fcmp` and `select`
(`Signal::PdMax` / `PdMin`): Pd's value for a NaN and a signed zero, where `maxnum` gives the non-NaN operand and
either zero, and no libm call on any target. hvcc mode keeps hvcc's `fmaxf` / `fminf`. The p346 rows
(`tests/patches/vanobj/p346*`, `tests/cases/vanobj.mk`) pin the values against libpd.

Call sites in the object of `osc~ 3 -> min~ 0.5 -> max~ -0.5 -> wrap~ -> clip~ -0.3 0.3 -> dac~` (`pdlang -c
--target=thumbv7em-none-eabihf -mcpu=cortex-m4`, relocations counted):

| mode | fminf / fmaxf / floorf, before | `PdMax` / `PdMin` | and `PdClip` for every `clip~` |
|---|---|---|---|
| hvcc | 14 / 14 / 7 | 14 / 14 / 7 | 14 / 14 / 7 |
| libpd, pdlang | 6 / 6 / 3 | 3 / 3 / 3 | 0 / 0 / 3 |

The three left by `PdMax` / `PdMin` were the `clip~`: a pd-mode `clip~` whose bounds were constants in order was
still the `min~` / `max~` nest of `Signal::Min` / `Max`. Every pd-mode `clip~` now lowers to Pd's `CLIP_DO`
(`Signal::PdClip`, libpd's `clip_perform`: `lo <= f ? (f < hi ? f : hi) : lo`, read off the image's `d_math.o`,
scalar `comiss` / `minss` and vector `cmpleps` / `minps`), which also gives Pd's value for a NaN (`lo`) and a zero at
a bound (p348 rows, `tests/cases/vanobj.mk`); the last column is the build before -> the build with the `PdClip` change
(`-c --target=thumbv7em-none-eabihf -mcpu=cortex-m4`, relocations counted; the 3 `floorf` are the `wrap~`).
`driver/mcpu_tests.rs` `pd_mode_constant_clip_has_no_libm_call_on_the_m4` pins the M4 asm of a constant `clip~`.

The five library patches' sample loop in pdlang and libpd mode (`loop_census.py --mcpu cortex-m4 --spec
pdlang --spec libpd --probe ...`, the main files of `tests/tools/plib/main-files.txt`): instructions per sample in the -O2
IR / pdlang's assembly, and the loop's calls per sample (`calls.tsv`). `PdMax` / `PdMin` changed no column: none of
the five has a `max~` or `min~` in its signal path; their `fmaxf` / `fminf` calls were all constant `clip~`s
(Wavefolder's ten, Kick Drum's `clip~ 50 10000`). The third column is the build before -> the build with the `PdClip` change, both
release builds; it is the same as the experiment measured before that change.

| Patch | mode | IR / asm, before | calls / sample, before | with `PdClip` for every `clip~` |
|---|---|---|---|---|
| Wavefolder | pdlang, libpd | 67 / 99 | fmaxf 7, fminf 10 | 87 / 125, no calls |
| Kick Drum | pdlang | 156 / 212 | fminf 1 | 158 / 209, no calls |
| Kick Drum | libpd | 156 / 215 | fminf 1 | 158 / 226, no calls |
| Flanjoe | pdlang | 315 / 488 | none | unchanged |
| Flanjoe | libpd | 325 / 570 | `__aeabi_f2d` 8, `dmul` 6, `dadd` 4, `dsub` 2, `d2f` 2 | unchanged |
| PD Phaser | pdlang | 251 / 340 | floorf 1 | unchanged |
| PD Phaser | libpd | 261 / 433 | floorf 1, the same double helpers as Flanjoe | unchanged |
| LICH Margot Chorus | pdlang | 561 / 871 | none | 565 / 871 |
| LICH Margot Chorus | libpd | 581 / 1010 | `__aeabi_f2d` 16, `dmul` 12, `dadd` 8, `dsub` 4, `d2f` 4 | 585 / 1010 |

Margot Chorus's asm loop is `map=mismatch` (llc's loop list differs from pdlang's; its asm column counts llc's loop).
A static count weighs a 2-instruction `vcmp` / select and a `bl fminf` (a call, two classifications and a return)
alike, so Wavefolder's 99 -> 125 trades 17 calls for 26 inline instructions. The per-sample `floorf` of PD Phaser
and libpd mode's soft-double helpers (FPv4-SP has no double: a libpd-mode kernel that computes in double, as Pd's
does, calls `__aeabi_d*`) are the remaining libcalls of these loops. The device cycles are not measured.

Every other `llvm.maxnum.f32` / `llvm.minnum.f32` site (the pd-mode `expr~` `min` / `max` already lower to libpd's
fast-math vector order, `sigexpr.rs` `VEm::ev`, and the pd-mode control `expr` to `x > y ? x : y` / `x > y ? y : x`
in double, `PEm::call_vals` and `pdlang_front::expr::pdfold`; neither calls `maxnum`):

| Site | mode | what Pd's C does there | switched? |
|---|---|---|---|
| `eval.rs` `Signal::Max` / `Min` (`max~`, `min~`) | hvcc | hvcc's `fmaxf` / `fminf` | no: hvcc mode is hvcc's |
| `eval.rs` `Signal::Max` / `Min` from `resolve.rs` `clip~` | libpd, pdlang (constant bounds in order) | `clip_perform`, a compare and select (libpd: `lo <= f ? (f < hi ? f : hi) : lo`); for a NaN Pd gives `lo`, the nest `hi` | yes: `Signal::PdClip` (above) |
| `resolve.rs` `clip~`, `wrap~` / `tabread~` / `tabread4~` / `ftom~` / `powtodb~` / `rmstodb~` / `vcf~` expansions | hvcc | hvcc's abstractions' `min~` / `max~` | no: the pd modes lower their own kernels |
| `sigexpr.rs` `eval_sig_expr` / `CEm::ev` (`min`, `max`) | hvcc | hvcc's `fminf` / `fmaxf` | no |
| `eval.rs` hvcc `vd~` / `delread4~` | hvcc | `libs/pd/vd~.pd`'s `fminf` / `fmaxf` | no (pd mode: `delay.rs` `pd_vd_ir`) |
| `filters.rs` `bp_coeffs_ir`, `build.rs` `bgm_filt_hv` / `bgm_delay_lines` | hvcc | hvcc's `max` / `min` | no |
| `queue_gen.rs` `bin` `B::Max` / `Min` | hvcc | hvcc's control `max` / `min` | no (pd mode: `PdMax` / `PdMin`, `f > k ? f : k`) |
| `delay.rs` `pd_head_ms_ir`; `queue_gen.rs` the `del` / `pipe` ms clamps and `ms_samples`; `queue_init.rs` `emit_q_push` (`pdlang_q_push`) | libpd, pdlang | control-rate clamps of a delay time (`if (f < 0) f = 0` and int clamps), once per message or tick | no: no per-sample cost, and a NaN delay time is not a case Pd defines (its int conversion is undefined) |

## 17. The pd modes' exact `osc~`: block-end rounding at the tick-run end (static, the base build -> this change)

An OWL Genius run of 2026-11-28 put a signal-frequency `osc~` first among pdlang mode's single-object
costs over hvcc mode (+7,942 cycles per block). Pd keeps an `osc~` phase as a double and rounds it to 2^-32 cycles
only at the end of its DSP block (`d_osc.h:121-125`); the exact kernel (`kernels.rs` `pd_osc_step`, the 43-bit phase
of `PD_OSC_WORDS`) did that rounding inside every sample: it loaded and stored the block count (word 3), compared it
with 64 and chose the rounded phase with three `select`s. Now an exact pd `osc~` on the root canvas (and in plain
sub-patches) joins the pd filters' tick runs (`abi.rs` `emit_block_loop`, `eval::PD_TICK_RUN_KEY`): each sample
stores the unrounded phase, and the run's end (`emit_tick_run_end`) sets the block count to the run's place in the
tick and, after a tick's last sample, rounds the phase (`kernels::pd_osc_tick_round`). A cut tick (a patch with a
`block~` unit), a switched canvas and a reblocked one keep the per-sample count; a 1-word pdlang-mode slot has no
rounding.

A signal frequency's step split (`kernels::pd_osc_split_sig`) also lost what bit-exactness does not need: it takes
`in * f2sc` itself (the `* 2^11` and `* 2^-11` around it cancel wherever the split is defined) and truncates `q`
where it floored it (`q - trunc(q)` is exact; its scaled `rint` is now the signed three-instruction
`lrint_small_i32`, and an arithmetic shift carries -2048 / 2048 into the step). The whole-cycle reduction stays: a
signal frequency's range is not known, and without it a frequency at or above sr/2 overflows the i32 conversion.

The output is unchanged: Pd's bit for bit wherever it was (`lower/abi/osctick_tests.rs`: both pd modes, both loops,
host calls of 1 to 768 frames, phase messages at a tick start and inside a tick; `signal_split_is_pds_rounded_step`:
every defined input of a 2^32-pattern stride and every f32 with |q| in [2^-1, 2^12]); the same tests pass on the old
kernel. The one input where the reduction itself rounds (`q = 2^31 - 128`, a frequency of sr/2 * (1 - 2^-24), 128 *
2^-32 cycles per sample from Pd) is the old kernel's too.

The per-sample loop census, before -> after (`loop_census.py`, section 14.1; IR / asm instructions per
sample, every iteration in brackets; the six specs, the `-fmath=host -fprecision=single` ones equal to the defaults):

```sh
ci/container.sh run python3 loop_census.py --pdlang <release pdlang> --out $SCRATCH_DIR/lc --jobs 8 \
  --mcpu cortex-m4 --probe plc_oscsig.pd --probe plc_oscconst.pd
python3 loop_census.py --summary $SCRATCH_DIR/lc     # and the same with --mcpu cortex-m7
```

| Probe | CPU | hvcc (+ device flags) | libpd (+ device flags) | pdlang (+ device flags) |
|---|---|---|---|---|
| `plc_oscsig` | M4 | 27/22.75 -> 27/22.75 | 69/72.5 -> 56/47 (56/47) | 69/72.5 -> 56/47 (56/47) |
| `plc_oscsig` | M7 | 27/22.75 -> 27/22.75 | 69/68.5 -> 56/44 (56/44) | 69/68.5 -> 56/44 (56/44) |
| `plc_oscconst` | M4 | 22/18.75 -> 22/18.75 | 36.5/39.5 -> 32/23 (32/23) | 20.25/17.5 -> 20.25/17.5 |
| `plc_oscconst` | M7 | 22/19 -> 22/19 | 36.5/39.25 -> 32/22 (32/22) | 20.25/16.5 -> 20.25/16.5 |

In the pd modes' `plc_oscsig` loop the selects go 4 -> 1, the compares 5.5 -> 2, the tick tests 1 -> 0 and the M4's
IT blocks 4.5 -> 1 per sample; libpd mode's `plc_oscconst` loses its 3 selects, its tick test and its IT blocks. The
tick-run loops are no longer unrolled (2 and 4 before), so their loop control is counted once a sample where it was
halved or quartered. pdlang mode's `plc_oscconst` (a 1-word slot) and every hvcc-mode column are unchanged. The
device cycles are not measured: both probes are on section 9.4's re-measure list.

## 18. The pd modes' `vd~` / `delread4~`: one wrap test for the 4-point window (static and host, the base build -> this change)

pdlang mode's `vd~` cost 87 IR instructions a sample against hvcc mode's 43 (section 14's census on the base build), 69 of
them its own: besides Pd's two delay clamps and the interpolation, each of the window's four ring indices was wrapped
on its own (`b`'s with one test, `a`, `c` and `d` each a compare and a select against the ring's end), and with the
reader first the two cause-A re-wraps of `c` and `d` (docs/DESIGN-delay.md section 9's band) went back two more
samples, each step another compare and select: 11 selects and 11 compares a sample. Pd reads its window with one test
because its line keeps 4 guard samples before the ring (`XTRASAMPS`, `src/d_delay.c` 125-170, 342-391). A line a
pd-mode `vd~` reads now does the same (docs/DESIGN-delay.md section 14): the ring sits after 5 guard words holding
copies of its last 5 samples, which the writer stores with each sample (one compare, one select, one sub, one store
more a sample); the reader wraps the window's newest sample's index once and reads the other three, and cause A's two,
at fixed offsets from it. Cause A keeps one compare and one select each for `c` and `d` (reader first only).

The output is unchanged, bit for bit: the ring-edge tests (`lower/delay/pdvdguard_tests.rs`, against a port of Pd's
block code at the canvas's block length) and every earlier `vd~` test pass; `tests/tools/plibpd.py`'s 54 gated rows render
byte-identical files in both pd modes, base against branch (108 of 108); hvcc mode's IR is identical on the irdiff's
default rows (`differing=0`), libpd and pdlang mode differ on the same 87 rows, each holding a `delwrite~` (the 5 guard
words are in every pd-mode line's buffer, so the ctx size moves even where no `vd~` reads the line).

The per-sample loop census, before -> after (`loop_census.py`, section 14.1; IR / asm instructions per
sample; every iteration runs the whole loop; the device-flag specs, `-fmath=host -fprecision=single`, in brackets):

```sh
ci/container.sh run python3 loop_census.py --pdlang <release pdlang> --out $SCRATCH_DIR/lc --jobs 8 --mcpu cortex-m4
python3 loop_census.py --summary $SCRATCH_DIR/lc     # and the same with --mcpu cortex-m7
```

| Probe | CPU | hvcc (+ device flags) | libpd (+ device flags) | pdlang (+ device flags) |
|---|---|---|---|---|
| `plc_vd` | M4 | 43/51.5 -> 43/51.5 | 92/137 -> 82/124 (87/98 -> 71/78) | 87/98 -> 71/78 (87/98 -> 71/78) |
| `plc_vd` | M7 | 43/45.5 -> 43/45.5 | 92/99 -> 82/79 (87/94 -> 71/79) | 87/94 -> 71/79 (87/94 -> 71/79) |
| `plc_delread4` | M4 | 43/51.5 -> 43/51.5 | 92/137 -> 82/124 (87/98 -> 71/78) | 87/98 -> 71/78 (87/98 -> 71/78) |
| `plc_delread4` | M7 | 43/45.5 -> 43/45.5 | 92/99 -> 82/79 (87/94 -> 71/79) | 87/94 -> 71/79 (87/94 -> 71/79) |

No other probe of the 27 moved, in any spec, on either CPU. In the pd modes' loop the selects go 11 -> 7 and the
compares 12 -> 7.5 a sample (libpd mode's double interpolation: 8), the M4's IT blocks 11 -> 7 and its loads 10 ->
5.5; the state stores go 3 -> 4 (the guard copy). The binary32 loops (pdlang mode, and libpd mode under the device
flags) are now unrolled twice (they were not), so their loop control counts half a sample; libpd mode's default loop
(the double interpolation) is still not unrolled. The 7 selects left: Pd's two delay clamps, the write head's wrap, the guard copy's index, the
window's one wrap, cause A's two. The tick index (`fn = n - 1 - i` and its counter, 4 instructions) stays per sample;
section 20 takes it to 3.

Host timings (`bench_pd.py`'s columns and timing loop on two `vd~` rows, x86-64, ns per output frame, the
minimum of 11 interleaved rounds; two runs each of base and branch, alternating, whose pdlang columns agreed to 0.01
ns; vanilla libpd's column is the range over the four runs): a moving `vd~`
on a 1 s line (`pvdg_one`) and three `vd~`s on one line (`pvdg_three`). `.text` is the thumbv7em object's.

| Row | hvcc mode | libpd mode | pdlang mode | libpd (vanilla) | `.text` libpd / pdlang mode |
|---|---|---|---|---|---|
| `pvdg_one` | 6.23 -> 6.23 | 9.55 -> 9.15 | 8.80 -> 8.17 | 11.84 .. 11.90 | 1446 -> 1446 / 1606 -> 1574 |
| `pvdg_three` | 13.23 -> 13.22 | 22.80 -> 19.69 | 20.28 -> 17.44 | 22.64 .. 22.75 | 2210 -> 2090 / 2094 -> 1982 |

```sh
# the rows and the wrapper: bench_vd.py sets bench_pd.PATCHES
ci/container.sh run python3 <dir>/bench_vd.py --bin <release pdlang> --log <log> --json <json>
```

The device cycles are not measured: `plc_vd` and `plc_delread4` are on section 9.4's re-measure
list, with the library rows with `vd~` (section 3's `_LICH_Margot_Chorus`, Granular_Delay, Cloud_Delay, PD_Phaser,
Flanjoe), where a patch-level figure would show it.

## 19. The pd modes' `tabread4~`: a saturating conversion with no range test (static and host, the base build -> this change)

Before this change the pd-mode `tabread4~`'s f32 split (no onset, or a constant +-0 one; and the
`-fprecision=single` onset sum) converted its read position as x86's `cvttss2si` does, INT_MIN for NaN and
|x| >= 2^31: `fabs`, a compare against 2^31, `fptosi` and a select, then Pd's two clamps (`tr4_lo`, `tr4_hi`, the
index's `smax` / `umin`, two float selects for `frac`). On the Cortex-M4 that conversion alone was a `vabs`, a
`vcmp`, a `vmrs` and an IT block per sample. Pd takes its `index < 1` branch for x < 1, NaN and x >= 2^31, and that
is exactly where `fptoui.sat(x)` read as signed is below 1 (0 for x < 1 and NaN, trunc(x) up to 2^31 - 128, the
largest f32 below 2^31, and 2^31 or more, negative as signed, from 2^31 up). The split now converts with
`llvm.fptoui.sat.i32.f32` and tests `i < 1` (`lower/eval/tabsig.rs` `tr4_split_f32`, whose comment gives the
argument): on ARM the conversion is the saturating `vcvt.u32.f32` alone, and the compare that clamps the index to 1
is the low test. Pd's clamps and its 14-flop cubic are unchanged; so is the double split of a signal onset in the
default precision (a double can truncate to INT_MAX, which takes Pd's `index > maxindex` branch; no library box has
a signal onset), and `tabread~` and hvcc mode's readers, which keep `cvtt_i32`.

The output is unchanged, bit for bit: `lower/eval/tr4clamp_tests.rs` compares the JIT (-O0 and the host mid-end)
with `tabsig_ref` at each side of both clamps, of the int range and of the unsigned range, the zeros, infinities and
NaNs, over fixed tables (4, 5, 1024, 2^20 points), a resized table of capacity 16 at lengths 3, 4, 5 and 16, and
the `-fprecision=single` onset sum; every earlier `tabread4~` test passes. `tests/tools/plibpd.py`'s 54 gated rows move
0 rows in both pd modes; hvcc mode's IR is identical on the irdiff's default rows (`differing=0`); libpd and pdlang
mode differ on the same 47 rows, each holding a `tabread4~` (45 in the row's file, 2 through an abstraction).

The per-sample loop census, before -> after (`loop_census.py`, section 14.1; IR / asm instructions per
sample; every iteration runs the whole loop, both loops unrolled twice):

| Probe | CPU | hvcc | libpd | pdlang |
|---|---|---|---|---|
| `plc_tabread4` | M4 | 35/43 -> 35/43 | 48/49 -> 45/44 | 48/49 -> 45/44 |
| `plc_tabread4` | M7 | 35/40.5 -> 35/40.5 | 48/42.5 -> 45/37.5 | 48/42.5 -> 45/37.5 |

The device-flag specs (`-fmath=host -fprecision=single`) give the same numbers in each mode. No other probe of the
27 moved, in any spec, on either CPU. On the M4 the clamp went from 21 instructions a sample to 16 (no `vabs`,
`vcmp` or `vmrs`; IT blocks 5 -> 4). The same census of copies of the two library patches with `tabread4~`
(`--probe <copy>`; the default specs; IR / asm per sample, every iteration in brackets where it differs):

| Patch | CPU | hvcc | libpd | pdlang |
|---|---|---|---|---|
| MonoLooper `Looper2.pd` | M4 | 94/102 (72/83) -> the same | 83/92 -> 80/86 | 83/91 -> 80/85 |
| MonoLooper `Looper2.pd` | M7 | 94/97 (72/79) -> the same | 83/85 -> 80/79 | 83/85 -> 80/79 |
| GlitchyMonoLooper `simpleSampler3.pd` | M4 | 97/104 (75/85) -> the same | 84/93 -> 81/87 | 84/92 -> 81/86 |
| GlitchyMonoLooper `simpleSampler3.pd` | M7 | 97/102 (75/83) -> the same | 84/84 -> 81/78 | 84/86 -> 81/80 |

```sh
ci/container.sh run python3 loop_census.py --pdlang <release pdlang> --out $SCRATCH_DIR/lc --jobs 8 --mcpu cortex-m4
python3 loop_census.py --summary $SCRATCH_DIR/lc     # and the same with --mcpu cortex-m7
# the library patches: copies under $SCRATCH_DIR, each passed as --probe <copy>
```

Host timings: no row of `bench_pd.py`'s default list holds a `tabread4~`, so its columns and timing loop
ran on two rows of their own (x86-64, ns per output frame, the minimum of 11 interleaved rounds; two runs each of
base and branch, alternating, whose pd-mode columns agreed to 0.01 ns, the first of each shown; vanilla libpd's
column is the range over the four runs): one moving reader over 1024 points (`ptr4b_one`) and three (`ptr4b_three`, one sweeping past both of
Pd's clamps). `.text` is the thumbv7em object's.

| Row | hvcc mode | libpd mode | pdlang mode | libpd (vanilla) | `.text` libpd / pdlang mode |
|---|---|---|---|---|---|
| `ptr4b_one` | 1.86 -> 1.86 | 5.48 -> 5.64 | 5.48 -> 5.64 | 8.07 .. 8.10 | 900 -> 868 / 900 -> 868 |
| `ptr4b_three` | 3.85 -> 3.85 | 15.48 -> 14.72 | 15.49 -> 14.73 | 17.58 .. 17.63 | 1816 -> 1768 / 1816 -> 1768 |

x86-64 has no saturating conversion, so the host's gain is mixed (one reader 3% slower, three 5% faster); the
change is for the Cortex-M, where the conversion is one instruction.

```sh
# the rows and the wrapper: bench_tr4.py sets bench_pd.PATCHES
ci/container.sh run python3 <dir>/bench_tr4.py --bin <release pdlang> --log <log> --json <json>
```

The device cycles are not measured: `plc_tabread4`, MonoLooper and GlitchyMonoLooper are where
a device figure would show it.

## 20. The pd modes' `vd~` / `delread4~`: the tick index as a down counter (static and host, the base build -> this change)

Pd's `sigvd_perform` adds `fn = n - 1 - i` to each sample's delay, `i` the sample's index in its block. pdlang kept
the index `t` in a state cell, which `-O2` already holds in a register across the loop (one load before it, one store
after): per sample the step `(t + 1) & 63`, the kernel's `63 - t` for `fn` and a `~t` for the ring index `w - m`
(section 18's 4 instructions). Off a cut tick the loop now keeps `fn` itself (`lower/abi.rs` `emit_block_loop`,
`vd_slot`): `63 - t` of the cell at the call's first sample, stepped `(fn - 1) & 63`, written back as `63 - fn` at the
call's end; the kernel takes it as it is (`rt.rs` `PdTick::Down`; in a `block~ N` canvas below one tick, `fn & (N -
1)`). Per sample that leaves the step (a sub and the mask) and `fn - 64` in the ring index (the reader-first
`zerodel`): 3 instructions. The cell's meaning in the state (docs/STATE-ABI.md) is unchanged. A cut tick (a patch
with a block unit) reads and advances the cell per sample as before (`PdTick::Index`).

Tried and measured on the census, not kept:
- `fn` from the run's start: in the block loop the header's `63 - blk.low`, in the pd filters' tick runs the cell
  loaded in the run's header, then the run's samples count down by the loop counter with no mask (a run never crosses
  a tick). LLVM's loop strength reduction sees through that counter and rewrites the ring index around it into two
  more loop invariants, which spill on the M4: `plc_vdpin` pdlang 80/84 -> 78/86, `plc_vdlop` 81/87 -> 80/84. A
  loop-carried `fn` in a slot stepped by 1 gives the same IR (SCEV reads it as the same recurrence); a `freeze`
  around it is folded away. The mask (`and 63`) is what keeps the counter opaque, as it kept the old cell.
- Tick runs made for `vd~` alone in a loop with none (no control plan, no pd filter): the inner loop's trip count is
  no longer the call's, so the loop loses its 2x unrolling: `plc_vd` pdlang 71/78 -> 76/83.
- `fn` over the whole call as `(63 - t0 - i) & 63`: InstCombine turns it back into `((t0 + i) & 63) ^ 63`, no fewer
  instructions, asm 78 -> 80.

The output is unchanged, bit for bit: `lower/delay/pdvdrun_tests.rs` compares the JIT with the port of Pd's block
code (`pdvdguard_tests::pd_ref_n`) with a host message into the delay time at samples 1, 31, 63 and 64 of a tick
(pdlang mode's block loop splits at each; libpd mode delivers at the tick's start), the reader first and the writer
first, 1 ms and 10 ms lines swept through both clamps and across many ticks, on the root canvas and in `block~ 32` and
`block~ 16` canvases, at host blocks of 64, 37 and 1 samples; a mutant that restarts `fn` at each block-loop run
fails 3 of its 4 tests and no earlier one. Every earlier `vd~` test passes. `bash ci/gate.sh plibpd-gate`: 0 rows
moved in both pd modes; `fmpd-gate`: 0 moved in both; the vanilla-object leg, the block-unit leg (`tests/cases/blockunit.mk`), `pdref-gate` and `tests` pass.
hvcc mode's IR is identical on the irdiff's default rows (`differing=0`); libpd and pdlang mode differ on the same 33
rows (131 comparisons each), every one holding a `vd~` or `delread4~` (29 in the row's file, the 4 FascinationMachine
patches through an abstraction: `tests/tools/irdiff_mode.sh --tag --sel 'vd~|delread4~'`).

The per-sample loop census, before -> after (`loop_census.py`, section 14.1; IR / asm instructions per
sample; the device-flag specs, `-fmath=host -fprecision=single`, in brackets). `plc_vdpin` and `plc_vdlop` are new
probes (`gen_probes.py`): a `vd~` in the pd modes' block loop (a parameter-set `*~` after it) and in their tick runs
(a `lop~ 500` after it, no control).

| Probe | CPU | hvcc | libpd (+ device flags) | pdlang (+ device flags) |
|---|---|---|---|---|
| `plc_vd`, `plc_delread4` | M4 | 43/51.5 -> the same | 82/124 -> 81/123 (71/78 -> 70/77) | 71/78 -> 70/77 (71/78 -> 70/77) |
| `plc_vd`, `plc_delread4` | M7 | 43/45.5 -> the same | 82/79 -> 81/78 (71/79 -> 70/75) | 71/79 -> 70/75 (71/79 -> 70/75) |
| `plc_vdpin` | M4 | 64/75 -> the same | 85/127 -> 84/127 (80/84 -> 79/83) | 80/84 -> 79/83 (80/84 -> 79/83) |
| `plc_vdpin` | M7 | 64/72 -> the same | 85/83 -> 84/82 (80/78 -> 79/77) | 80/78 -> 79/78 (80/78 -> 79/78) |
| `plc_vdlop` | M4 | 46.5/54 -> the same | 86/127 -> 85/127 (81/87 -> 80/84) | 81/87 -> 80/84 (81/87 -> 80/84) |
| `plc_vdlop` | M7 | 46.5/47.5 -> the same | 86/89 -> 85/90 (81/92 -> 80/84) | 81/92 -> 80/84 (81/92 -> 80/84) |

No other probe of the 29 moved, in any spec, on either CPU. The one rise is libpd mode's default `plc_vdlop` asm on
the M7 (89 -> 90; the double interpolation's loop, register allocation).

```sh
ci/container.sh run python3 loop_census.py --pdlang <release pdlang> --out $SCRATCH_DIR/lc --jobs 8 --mcpu cortex-m4
python3 loop_census.py --summary $SCRATCH_DIR/lc     # and the same with --mcpu cortex-m7
```

Host timings with section 18's rows and wrapper (`bench_pd.py`'s columns and timing loop, x86-64, ns per
output frame, the minimum of 11 interleaved rounds; three runs each of base and branch, alternating, whose pd-mode
columns agreed to 0.01 ns; vanilla libpd's column is the range over the six runs). `.text` is the thumbv7em object's.

| Row | hvcc mode | libpd mode | pdlang mode | libpd (vanilla) | `.text` libpd / pdlang mode |
|---|---|---|---|---|---|
| `pvdg_one` | 6.23 -> 6.23 | 9.15 -> 8.92 | 8.18 -> 8.04 .. 8.05 | 11.82 .. 11.90 | 1446 -> 1446 / 1574 -> 1574 |
| `pvdg_three` | 13.23 .. 13.25 -> 13.23 | 19.69 .. 19.70 -> 19.51 | 17.43 .. 17.44 -> 17.36 .. 17.37 | 22.66 .. 22.74 | 2090 -> 2114 / 1982 -> 1982 |

```sh
# the rows and the wrapper: bench_vd.py sets bench_pd.PATCHES
ci/container.sh run python3 <dir>/bench_vd.py --bin <release pdlang> --log <log> --json <json>
```

The device cycles are not measured: `plc_vd`, `plc_delread4`, `plc_vdpin` and the library rows
with `vd~` (section 18's list) are where a device figure would show it.

## 21. The pd modes' `tabosc4~`: the tick start and end at the tick-run's (static, the base build -> this change)

Pd's `tabosc4_tilde_perform` (`d_osc.c`) computes `dphase = fnpoints * x_phase + UNITBIT32` in double at a tick's
start and renormalises `x_phase` from `dphase` after its last sample. The pd modes' kernel (`eval/tabsig.rs`
`tabosc_sample`) did both in every sample: it loaded the slot's tick index and `x_phase`, computed the tick start's
`dphase` and the tick end's `x_phase` and chose them with three `select`s, and on the Cortex-M4 the tick start's two
double operations and the tick end's three were soft-double calls each sample. Now a `tabosc4~` on the root canvas
over a fixed-length table joins the tick runs (section 17's mechanism; `abi.rs` `emit_block_loop`,
`eval::PD_TABOSC_RUN_KEY`), and turns them on by itself: the run that starts a tick computes `dphase` from `x_phase`
(`tabsig::tabosc_run_start`; in a block loop after the phase a message left, `tabosc_apply`), each sample steps
`dphase` alone, and the run's end stores the run's place in the tick as the tick index and, after a tick's last
sample, renormalises `x_phase` (`tabosc_run_end`). Both precisions; the binary32 kernel (`-fprecision=single`) moves
the same way. A cut tick (a patch with a block unit), a table `array size` resizes (its length is a queue cell, read
per sample) and a loop with a run-time queue but no block loop (its messages arrive inside a run) keep the per-sample
tick test (a `tabosc4~` in a `switch~` canvas is refused).

What stays per sample: the phase step (`in * fnpoints * x_conv`, widened, added to `dphase`), the index and fraction
from `dphase`'s bits, and the 4-point interpolation, whose last terms Pd computes in double (`(1 - frac) *
0.1666667f` and the two products and sums after it, widened from and rounded back to float): on the M4 these are the
15 soft-double calls a sample that are left.

The output is unchanged: Pd's bit for bit (`lower/abi/tabosctick_tests.rs`: both pd modes, both precisions, both
loops, host calls of 1 to 768 frames, phase messages at a tick start and, in pdlang mode, inside one, beside a `lop~`
and alone, a resized table, a cut tick); the same output tests pass on the old kernel.

The per-sample loop census, before -> after (`loop_census.py`, section 14.1; IR / asm instructions per
sample; the device-flag specs, `-fmath=host -fprecision=single`, in brackets):

| Probe | CPU | hvcc (+ device flags) | libpd (+ device flags) | pdlang (+ device flags) |
|---|---|---|---|---|
| `plc_tabosc4` | M4 | 41.5/48.5 -> the same | 76/132 -> 59/97 (69.5/76 -> 55/50) | 76/132 -> 59/97 (69.5/76 -> 55/50) |
| `plc_tabosc4` | M7 | 41.5/47.5 -> the same | 69.5/56 -> 59/40 (69.5/68.5 -> 55/45) | 69.5/56 -> 59/40 (69.5/68.5 -> 55/45) |

In both pd modes' default loop the selects go 3 -> 0, the compares 3 -> 1, the tick tests 1 -> 0 and the M4's IT
blocks 4 -> 0 a sample; under the device flags the selects 5 -> 1, the compares 6.5 -> 3 and the M4's IT blocks 7 ->
2. The M4's soft-double calls a sample (`calls.tsv`), both pd modes at the default precision: 20 -> 15
(`__aeabi_dadd` 7 -> 4, `__aeabi_dmul` 5 -> 3; `__aeabi_f2d` 5, `__aeabi_d2f` 2 and `__aeabi_dsub` 1 stay). No other
probe of the 29 moved, in any spec, on either CPU.

```sh
ci/container.sh run python3 loop_census.py --pdlang <release pdlang> --out $SCRATCH_DIR/lc --jobs 8 --mcpu cortex-m4
python3 loop_census.py --summary $SCRATCH_DIR/lc     # and the same with --mcpu cortex-m7
```

The device cycles are not measured: `plc_tabosc4` and the library rows with `tabosc4~` are where
a device figure would show it.

## 22. The pd modes' `vcf~`: the block-end flush at the tick-run end (static, the base build -> this change)

Pd's `sigvcf_perform` (`d_osc.h` 131-192) flushes its stored `c_re` / `c_im` to 0 after a block's last sample when
`PD_BIGORSMALL` (185-188). The pd modes' kernel (`kernels.rs` `pd_vcf_step`) counted its place in Pd's 64-sample
block every sample (slot word 2: a load, an add, the `== 64` test, a select and a store) and computed both
`PD_BIGORSMALL` tests and the two flush selects every sample. A `vcf~` on the root canvas now steps in the tick runs
as section 14's pd filters do (`eval::pd_tick_flush_kind`, `pd_tick_flush_cells`; its slot has `cpole~`'s layout, re,
im, then the count): the sample stores the unflushed re / im, and the run's end stores the run's place in the tick as
the count and, after a tick's last sample, flushes the two words (`abi.rs` `tr.end` / `tr.flush`). A cut tick (a patch
with a block unit) keeps the per-sample count (a `vcf~` in a `switch~` canvas is refused). hvcc mode's `vcf~` is
another kernel and does not move.

The output is unchanged: Pd's bit for bit (`lower/pdvcf_tests.rs`, the sample loop, host calls of 64 and 37
frames; `lower/abi/vcftick_tests.rs`, the block loop, host calls of 1 to 100 frames, with a state the flush changes).

The per-sample loop census, before -> after (`loop_census.py`, section 14.1, `-mcpu=cortex-m7`; IR / asm
instructions per sample, those on every iteration in brackets; the device-flag specs, `-fmath=host
-fprecision=single`, after the slash in each cell):

| Probe | hvcc | libpd | pdlang |
|---|---|---|---|
| `plc_vcf` | 60/48 (52/45) -> the same | 155/230 (90/70) -> 137/211 (72/51); 155/230 (90/70) -> 137/211 (72/51) | 155/231 (90/70) -> 137/209 (72/52); 155/231 (90/70) -> 137/211 (72/52) |

`tick` goes 1 -> 0 in both pd modes and every spec, the M7's `vsel` 6 -> 4 a sample; 18 IR instructions leave every
iteration (the count's 5, the two `PD_BIGORSMALL` tests and the flush's `and`s and selects). What stays is the
recurrence and the tabfudge; its integer arm (`kernels::pd_vcf_tabfudge_int`, behind a branch: `i64add` 10 and the
M7's `adc` 9, none on every iteration) builds the 53-bit significand of Pd's `(double)cfindx + UNITBIT32`, so its adds
are 64-bit by construction, and pdlang mode's one `__aeabi_uldivmod` call is outside the sample loop.

```sh
ci/container.sh run python3 loop_census.py --pdlang <release pdlang> --out $SCRATCH_DIR/lc --probe plc_vcf.pd --jobs 8
```

The device cycles are not measured: `plc_vcf` and the library rows with `vcf~` (Jet_Engine,
ACID_Groovebox, Fascination_III) are where a device figure would show it.

## 23. The pd modes' `env~`, `threshold~` and `snapshot~`: the tick's start and end at the block loop's run (static, the base build -> this change)

On the run-time queue the pd modes' signal -> control kernels (`queue_init.rs`) were called once per sample with the
sample's time and tested their place in the tick there: `env~` (`pdlang_env<k>`) stored the sample at `in[(ts - 1) &
63]` and, at `low == 63`, ran Pd's `env_tilde_perform` over the tick (`d_ctl.c:654-690`); `threshold~`
(`pdlang_qthr<k>`) ran its dead-time check at `lo6 == 0` and queued a marked clock at `lo6 == 63`; `snapshot~`
(`pdlang_qsnap<k>`) selected the sample into its value cell at `ts & 63 == 0`. A block loop's run never crosses a
tick and knows its place in it (`blk.low`), so each kernel is now split (`queue_init::PdTickParts`; `abi.rs`
`emit_block_loop`, `pd_parts`): each sample calls only the per-sample part (`pdlang_envin<k>` stores at the sample's
place, the run's place plus its place in the run; `pdlang_qthrscan<k>` looks for a crossing; a snapshot~ keeps the
sample in a register), the header of a run that starts a tick runs `threshold~`'s dead-time check after its
deliveries (`pdlang_qthrstart<k>`), and the end of a run that ends a tick (`sc.end`) stores `snapshot~`'s value
(`pdlang_qsnapend<k>`) and runs `env~`'s window sum and `threshold~`'s clock (`pdlang_envend<k>`,
`pdlang_qthrend<k>`) in the per-sample call order. The messages keep their queue time (Pd's `A`, which only a tick
start advances; the block loop delivers only in a header) and their order among the tick's env~ / threshold~ clocks.

What keeps the per-sample kernels and their tick tests: a cut tick (a patch with a block unit); the env~ and
threshold~ of a patch whose signal -> control order list also holds a `tabplay~` done clock or a `bang~` (both queue
at the tick's last sample, so moving only some clocks would reorder them; its snapshot~ still splits); a loop with a
queue and no block loop (a queue beside a timed plan or a static schedule the block loop does not take: its queue
delivers in each sample, so a run's start does not see a tick's messages); the static route's pd `snapshot~`
(`abi.rs`, `sc.pd_snap`, a timed plan: never a block loop); `vsnapshot~` and `print~`, other kernels; hvcc mode,
whose kernels are hvcc's.

The output is unchanged: the per-sample kernels' prints line for line (`lower/abi/sctick_tests.rs`: both pd modes,
host calls of 1 to 512 frames, env~ windows of one and several ticks and a period over a tick, threshold~ dead times
and crossings at a tick's first and last samples beside an env~, against the same patch with a `bang~`, which keeps
the per-sample kernels), a snapshot~ of an exact ramp banged inside ticks, and `envthr_tests`' libpd values.

The per-sample loop census, before -> after (`loop_census.py`, section 14.1, `-mcpu=cortex-m7`; IR / asm
instructions per sample, those on every iteration in brackets; the device-flag specs, `-fmath=host
-fprecision=single`, after the semicolon in each cell):

| Probe | hvcc | libpd | pdlang |
|---|---|---|---|
| `plc_snapshot` | 39/39 (21/23) -> the same | 24/14 (24/14) -> 15/9 (15/9); the same | 24/14 (24/14) -> 15/9.25 (15/9.25); the same |
| `plc_env` | 55/80 (28/33) -> the same | 66/67 (20/18) -> 24/16 (24/16); 64/65 (20/18) -> 24/16 (24/16) | 65/65 (20/18) -> 24/16 (24/16); 63/64 (20/18) -> 24/16 (24/16) |
| `plc_threshold` | 84/109 (49/61) -> the same | 80/74 (20/15) -> 45/41 (20/14); the same | 80/72 (20/15) -> 45/42 (20/14); the same |

`tick` goes 1 -> 0 (`plc_snapshot`) and 2 -> 0 (`plc_env`, `plc_threshold`) in both pd modes and every spec; the
selects 1 -> 0 and 2 -> 0, the M7's `vsel` 1 -> 0 (`plc_snapshot`, `plc_env`). What left the sample loop is mostly
code behind a branch: `env~`'s window sum, its `log` call and its queue insert, and `threshold~`'s dead-time check,
whose `fdiv` (`64 * 1000 / sr`, `a_vdiv` on the M7) is now in the header of a run that starts a tick (`fdiv` 1 -> 0
in both pd modes), and its queue insert. On every iteration `env~` trades the `and` / compare / branch for the
place's sub and add (IR 20 -> 24, asm 18 -> 16).

```sh
ci/container.sh run python3 loop_census.py --pdlang <release pdlang> --out $SCRATCH_DIR/lc --probe plc_env.pd --jobs 8
```

The device cycles are not measured: `plc_env`, `plc_threshold`, `plc_snapshot` and the library
rows with these classes are where a device figure would show it.

## 24. The pd modes' tick runs: a full-tick path (static, the base build -> this change)

A Genius run (OwlProgram feature/pdlang, an earlier pdlang build) measured the single-object `lop~` probe at
3,106 cycles a block in pdlang mode against 1,744 in hvcc mode (1.78x). The build that ran is OwlProgram's
(`pdlang.mk` lines 38-41: `--host-receive=Channel-A,Channel-B,Channel-C,Channel-D,Channel-E,Channel-Push
-Wno-unused-host-receive`, never `--host-receive-all`), so the probe's `[r pin]` is no host entry there and the patch
has no control plan; `loop_census.py --receives device` now builds with those flags. In that build
(`plc_lop`, `-O2`) the pd modes' per-sample loop held 13 instructions a sample on the M7 and the M4, hvcc mode's 7.75
(M7) and 8.75 (M4): the arithmetic is the same (one `vldr`, `vmul`, `vmla`, the `dac~` sum's `vadd`, two `vstr`), but
the pd modes' samples run in tick runs (`abi.rs` `emit_block_loop`, `tr.hdr` / `tr.end`) whose trip,
`umin(i + 64 - pos, n)`, the optimiser cannot know: it does not unroll the loop and keeps three pointer inductions
and the counter beside the body, where hvcc mode's `i < n` loop is unrolled 4 times. With `--host-receive-all` (the
census's default) the pd modes held 14 and hvcc mode 25 (its queue's per-sample test keeps its loop whole), which hid
the gap.

The change (`midend.rs` `split_tick_runs`, before the pipeline at `-O1` and above): a run that starts at a tick start
with a whole tick left in the host call holds exactly 64 samples, as every run of the OWL's 128-frame blocks does. Such
a run now loops over the body until its next sample is the run's first + 64 (an `ne` exit, whose trip count of 64 the
optimiser derives exactly), and every other run (a call's part tick, a pdlang-mode run a host message cuts short) loops
over a copy of the body (`i.body.part`) to its own end, as before. The optimiser unrolls the full path 8 times (`lop~`;
2-4 for the larger bodies) and folds its address inductions into one offset. A body of more than 120 instructions
(`TICK_RUN_SPLIT_MAX_INSTS`; `plc_vcf`'s 137) is not split: unrolled or not it gained nothing and cost 1-2% more. The
lowering's own IR (`-O0`, the unit tests' modules and goldens) does not move; hvcc mode has no tick run.

The output is unchanged: `lower/abi/fullrun_tests.rs` renders each pd filter with a tick-end step and an exact `osc~`,
in the sample loop and the block loop, in both pd modes, split and through the whole `-O2` mid-end, bit for bit as the
unsplit module, in host calls of 256, 128, 64, 1 to 65 and 37 / 91 frames (a state Pd flushes among them). The
release irdiff (`--all`, against the base build): hvcc mode 0 of 22,466 comparisons differ (suite 0 of 1,194); libpd mode
6,242 of 24,858 and pdlang mode 1,934 of 24,846, each of them a module whose new IR holds the split (`i.body.part`),
which the mid-end makes only beside a tick run's `tr.end` in the lowering's IR, itself unchanged.

The per-sample loop census, before -> after (`loop_census.py --receives device`, the device's receive flags;
IR / asm instructions per sample of the sample loop, a `.part` loop counted as a remainder; the device-flag specs,
`-fmath=host -fprecision=single`, are the same; every probe not listed is unchanged):

| Probe | CPU | hvcc | libpd | pdlang |
|---|---|---|---|---|
| `plc_lop` | M7 | 14/7.75 | 21/13 -> 13.5/6.88 | 21/13 -> 13.5/6.88 |
| `plc_lop` | M4 | 14/8.75 | 21/13 -> 13.5/7.88 | 21/13 -> 13.5/7.88 |
| `plc_hip` | M7 / M4 | 15.25/9 / 15.25/10 | 25/19 -> 16.62/11.12 / 25/21 -> 16.62/14.12 | the same as libpd |
| `plc_rpole` | M7 / M4 | 13/6.75 / 13/7.75 | 20/13 -> 12.5/5.88 / 20/12 -> 12.5/6.88 | the same as libpd |
| `plc_cpole` | M7 / M4 | 17.25/11.75 / the same | 27/17 -> 18.62/9.88 / 27/18 -> 18.62/12.88 | the same as libpd |
| `plc_bp` | M7 / M4 | 20.75/11.5 / 20.75/14 | 24/16 -> 15.62/7.88 / 24/17 -> 15.62/9.88 | the same as libpd |
| `plc_slop` | M7 / M4 | - | 31/26 -> 24/20.75 / 31/27 -> 24/22.75 | the same as libpd |
| `plc_oscconst` | M7 / M4 | 22/19 / 22/18.75 | 32/22 -> 25.5/18.5 / 32/23 -> 25.5/19.5 | 20.25/16.5 / 20.25/17.5, unchanged |
| `plc_oscsig` | M7 / M4 | 27/22.75 / the same | 56/44 -> 50/42 / 56/47 -> 50/44 | the same as libpd |
| `plc_tabosc4` | M7 / M4 | 41.5/47.5 / 41.5/48.5 | 59/40 -> 53.5/36.5 / 59/97 -> 59/91 | the same as libpd |
| `plc_vdlop` | M7 / M4 | 46.5/47.5 / 46.5/54 | 85/90 -> 85/85 / 85/127 -> 85/125 | 80/84 -> 73.5/75.5 / 80/84 -> 73.5/81 |

hvcc mode does not move. `plc_lop` in the pd modes is now below hvcc mode's count on both CPUs (6.88 against 7.75 on
the M7, 7.88 against 8.75 on the M4). With `--receives all` the pd modes move the same way (`plc_lop` 23/14 ->
13.5/6.88 on the M7, 13.5/7.88 on the M4) and no probe rises in either build. The cost is code: the process function's `.text` (device
build, M7) grows by 232-560 bytes on the moved probes (`plc_lop` 432 -> 696, `plc_vdlop` 1126 -> 1686).

```sh
ci/container.sh run python3 loop_census.py --pdlang <release pdlang> --out $SCRATCH_DIR/lc --receives device [--mcpu cortex-m4] --jobs 8
```

The device re-measure is not taken: the
single-object `lop~` probe in pdlang and hvcc mode is where it would show.

## 25. The pd modes' `line~`: the ramp's tick start and end at the block loop's run (static, the base build -> this change)

A pd-mode `line~` (`rt.rs` `emit_pd_line_sample`, Pd's `line_tilde_perform`, `d_ctl.c:92-124`) took its tick's steps
in every sample as straight-line selects on its seven cells: `lo = now & 63`; at `lo == 0` the big-or-small flush of
`value`, a pending retarget, the snap to `target` with no ticks left and `f = value`; each sample `f` (or `target`)
and `f += inc`; at `lo == 63` `value += biginc; ticksleft -= 1`; and the six cells stored back every sample. In a
block loop a run never crosses a tick start, knows its place in the tick (`blk.low`) and is the only writer of a
line's cells after its header's deliveries, so the two steps can hold only at a run's first and last samples: the
header of a run that starts a tick now takes the tick start (after its deliveries, beside the retarget's `biginc`,
section 23's pattern), each sample only outputs `has ? f : target` and steps `f` (kept in a register), and the end
of a run (`pdln.end`) takes the tick end when the run ends a tick and stores the cells once (`rt.rs` `PdLineRun`;
`abi.rs` `emit_block_loop`, `ln_run`). Both call sites move: the run-time queue's `line~` (`q.line_words`, names
`qpdln_*`) and the static schedule's (`cl.line_pd`, `pdline<k>_*`). The ops and their order on every sample are
those of the per-sample step, so the output is bit for bit the same.

What keeps the per-sample steps and their tick tests: a loop with no block loop (a timed plan, or a plan
`abi.rs` `block_loop_kind` does not take; it delivers in each sample, so a line's cells can change at any sample);
a cut tick (a patch with a block unit, its samples run in segments); a region's `line~` (`lower/unit/region.rs`, its
run's own block); hvcc mode, whose `line~` is hvcc's and does not move.

The output is unchanged: `lower/abi/linetick_tests.rs` renders the static schedule's and the queue's `line~` (a
`metro 7` retargeting every 7 ms) in both pd modes in host calls of 64, 37, 1, 480 and 100 frames, bit for bit as
`control::PdLine`, the model of `d_ctl.c`; `pdline_tests.rs` (libpd mode, the JIT against the model on
the static schedule and the queue) passes unchanged.

The per-sample loop census, before -> after (`loop_census.py`, section 14.1, `-mcpu=cortex-m7`; IR / asm
instructions per sample, those on every iteration in brackets; the device-flag specs, `-fmath=host
-fprecision=single`, are the same):

| Probe | hvcc | libpd | pdlang |
|---|---|---|---|
| `plc_lineramp` | 37/27 (29/23) -> the same | 49/46 (49/46) -> 15/10.5 (15/10.5) | 49/46 (49/46) -> 15/10.75 (15/10.75) |

`tick` goes 2 -> 0 and the selects 9 -> 1 (`has ? f : target`) in both pd modes, the M7's `vsel` 8 -> 1 (hvcc
mode's is 1), the compares 6 -> 2 (the loop's and `has`, which the optimiser sinks beside its select); the loop is
now unrolled 4 times. The pd modes' count is now below hvcc mode's. pdlang mode's one `__aeabi_uldivmod` call
(`fn_uldivmod` 1) is the run header's division for a waiting host message's sample (`emit_pdlang_host_run`,
`blk.hk = udiv i64`), not the `line~`'s, and stays.

```sh
ci/container.sh run python3 loop_census.py --pdlang <release pdlang> --out $SCRATCH_DIR/lc --probe plc_lineramp.pd --jobs 8
```

The device cycles are not measured: `plc_lineramp` and the library rows with a pd `line~` are where
a device figure would show it.

## 26. Host message dispatch: per-count targets against one target per receiver (static, M4 and M7)

docs/DESIGN-host-abi.md (host ABI 2) replaces the per-count host dispatch (one queue target per host receiver and float
count 1..4, plus a bang for an `@hv_event`: `control/build_queue.rs` `bq_host_targets`) with one target per receiver
that reads the message's count at run time. Before building it, this section measures both on the device toolchain.
Everything is static: object sizes and instruction counts, no hardware.

**Builds.** Every one of the 54 patches of `tests/tools/plib/gate-patches.txt` (all of them have a `Channel-*` receive or
an `@owl` name), in hvcc and pdlang mode, for `-mcpu=cortex-m4` and `-mcpu=cortex-m7`, with OwlProgram's flags
(`pdlang.mk`: `-c -O2 -fcompat=<mode> -fmath=host -fprecision=single --host-receive=Channel-A,Channel-B,Channel-C,
Channel-D,Channel-E,Channel-Push -Wno-unused-host-receive --target=thumbv7em-none-eabihf -mcpu=<cpu>`). `.text` is
`llvm-size`'s, the ctx is `pdlang_ctx_size`'s constant in the IR. The host targets are inlined into
`pdlang_process_in`, so their bytes are not a symbol's: they are measured by builds of a measurement-only prototype
(`hostabi-proto.patch`, never merged; its switch `PDLANG_PROTO_HOST`):

| build | what it is |
|---|---|
| base | today's compiler; the prototype with its switch unset gives the same object (`cmp`: 216 of 216 identical) |
| bodies emptied | today's per-count targets with empty bodies: base minus this is the targets' bodies ("bodies" below) |
| one target (AFTER) | one target per receiver, the payload's 4 floats plus a count word (word 4, as a float); the body tests the count: 0 is a bang into the receive, otherwise its first float goes out as today's 1-float target's does. `pdlang_send_message` matches the hash alone and stores the count. A 2-4-float message delivers its first float only (no list path) |
| one target, floats only | the same without the bang branch (today's plain receives take no bang) |
| one target, naive list | the AFTER build plus a list path that sends atoms 1..3 into inlets 1..3 of every first-hop box under `n > j` guards (DESIGN-host-abi.md section 2: why a list must be the class's own method instead) |

**`.text` summed over the 54 patches** (bytes; in brackets the change from base):

| mode, cpu | base | bodies emptied | one target (AFTER) | floats only | naive list |
|---|---|---|---|---|---|
| hvcc, M4 | 557523 | 492481 (-65042) | 534079 (-23444, -4.2%) | 532163 (-25360) | 539591 (-17932) |
| hvcc, M7 | 541467 | 477721 (-63746) | 515447 (-26020, -4.8%) | 513907 (-27560) | 521335 (-20132) |
| pdlang, M4 | 872497 | 742434 (-92845, 52 patches) | 850169 (-22328, -2.6%) | 844069 (-28428) | 856429 (-16068) |
| pdlang, M7 | 848221 | 718498 (-93989, 52 patches) | 821349 (-26872, -3.2%) | 815397 (-32824) | 828573 (-19648) |

Per patch, AFTER minus base: hvcc M4 -2624 / -316 / +200 (min / median / max; 53 smaller, 1 larger: Fascination_I
+200), hvcc M7 -2608 / -358 / -16 (all 54 smaller), pdlang M4 -2316 / -280 / +2408 (48 smaller; larger:
Fascination_II +2408, addi_seq +336, Fascination_III +472, three under +40), pdlang M7 -2128 / -384 / +2848 (52 smaller;
Fascination_II +2848, addi_seq +556). Fascination_II's pdlang-mode growth is not broken down (it is larger than the
naive-list build's, so it is the optimiser's inlining, not the dispatch's code). The bang branch every receiver gets
under ABI 2 costs 1.9 KB (hvcc) to 6.1 KB (pdlang) of the 54 patches' M4 sums (AFTER minus floats only). The bodies
emptied build is refused for messydelay and TralfamadorianDelay in pdlang mode (a queue bound), hence 52 patches there.
The naive list path costs 3.1 KB on FlynnsFrontier (hvcc M4: 16398 -> 19518) because a first-hop box without inlets
1..3 takes those sends as one of its own methods.

**ctx.** One payload word more per queue node (`QueuePlan::max_pay` 4 -> 5): +1024 to +1328 B in hvcc mode (median
1048), +1008 to +5296 B in pdlang mode (median 1040; TralfamadorianDelay, the plan with the most nodes, is the 5296).

**Per patch** (`.text` bytes base -> AFTER; bodies: the M4 per-count target bodies, base minus bodies emptied, `-` where
that build is refused):

| Patch | hvcc M4 | hvcc M7 | hvcc bodies | pdlang M4 | pdlang M7 | pdlang bodies |
|---|---|---|---|---|---|---|
| 5_oscillator | 8017 -> 7777 | 7653 -> 7405 | 720 | 16449 -> 15809 | 15801 -> 15193 | 2324 |
| 4_saw | 5569 -> 5241 | 5339 -> 5059 | 472 | 7945 -> 7125 | 8795 -> 6667 | 2068 |
| Fascination_I | 23797 -> 23997 | 22791 -> 22399 | 1504 | 35917 -> 35821 | 34931 -> 34851 | 3200 |
| Fascination_III | 22949 -> 22677 | 21927 -> 21567 | 1504 | 37273 -> 37745 | 36051 -> 36011 | 2412 |
| Fascination_IV | 24013 -> 23701 | 23503 -> 23327 | 1632 | 37777 -> 37509 | 36591 -> 36463 | 1900 |
| Wavefolder | 5981 -> 5909 | 5517 -> 5469 | 616 | 7561 -> 7477 | 7069 -> 6917 | 1268 |
| Fascination_V | 19821 -> 19469 | 18903 -> 18463 | 1304 | 43973 -> 43725 | 41779 -> 41379 | 1440 |
| _Lich_Dual_sample_and_hold | 10319 -> 9783 | 10257 -> 9569 | 360 | 7511 -> 7295 | 7233 -> 7041 | 628 |
| Liches_Brew_v1 | 12687 -> 12287 | 12353 -> 11473 | 520 | 18887 -> 18727 | 18485 -> 18269 | 760 |
| PD_Sine_Wave_Tutorial | 5267 -> 5075 | 5181 -> 4925 | 304 | 15155 -> 14891 | 15353 -> 14593 | 676 |
| grstlzr | 6100 -> 5828 | 5766 -> 5534 | 376 | 17556 -> 16572 | 17306 -> 16138 | 1500 |
| addi_seq | 11499 -> 10739 | 11229 -> 10405 | 3612 | 10091 -> 10427 | 9629 -> 10185 | 4640 |
| PdSineOscTest | 5978 -> 5406 | 5542 -> 5186 | 814 | 15550 -> 14662 | 15250 -> 14406 | 1378 |
| Jet_Engine | 6193 -> 6169 | 5855 -> 5831 | 16 | 17381 -> 17325 | 16915 -> 16891 | 40 |
| improved_PD_template | 4984 -> 4680 | 4874 -> 4570 | 0 | 5644 -> 5296 | 5506 -> 5138 | 272 |
| _Lich_tuplet_trigger_sequencer | 19215 -> 18727 | 19289 -> 18785 | 5072 | 26015 -> 26051 | 24909 -> 24773 | 4472 |
| Lich_DMTF | 8185 -> 7097 | 8219 -> 7275 | 2320 | 15741 -> 14625 | 15407 -> 14215 | 2412 |
| Roto | 5411 -> 5179 | 5213 -> 4981 | 272 | 14495 -> 14159 | 14433 -> 13897 | 644 |
| Flanjoe | 7163 -> 6955 | 6741 -> 6557 | 664 | 12587 -> 10271 | 11245 -> 10005 | 3264 |
| Gate_Logic_NOR_Lich_ | 4805 -> 4733 | 4687 -> 4599 | 208 | 5517 -> 5441 | 5247 -> 5079 | 556 |
| Gate_Logic_XOR_Lich_ | 5605 -> 5125 | 5351 -> 4919 | 976 | 6993 -> 6853 | 6631 -> 6455 | 2020 |
| Gate_Logic_AND_Lich_ | 4789 -> 4725 | 4671 -> 4607 | 192 | 5381 -> 5405 | 5247 -> 5079 | 424 |
| Gate_Logic_OR_Lich_ | 4797 -> 4733 | 4671 -> 4607 | 200 | 5377 -> 5397 | 5247 -> 5071 | 420 |
| _LICH_ADSR_envelope | 6311 -> 6031 | 6385 -> 5769 | 704 | 4471 -> 4271 | 4273 -> 4073 | 1128 |
| Gate_Logic_NAND_Lich_ | 4797 -> 4725 | 4687 -> 4599 | 200 | 5513 -> 5433 | 5247 -> 5079 | 552 |
| Gate_Logic_XNOR_Lich_ | 5613 -> 5125 | 5527 -> 4935 | 984 | 7049 -> 6905 | 6631 -> 6439 | 2072 |
| _LICH_VCA_and_LFO_vibratto | 5879 -> 5631 | 5793 -> 5529 | 456 | 15399 -> 15255 | 15237 -> 15117 | 548 |
| MagusCVTrigger | 11903 -> 11759 | 11773 -> 11645 | 3192 | 6955 -> 6691 | 6845 -> 6533 | 2972 |
| ACID_Groovebox | 11616 -> 8992 | 11010 -> 8402 | 5064 | 22120 -> 21356 | 21790 -> 20742 | 3716 |
| PhaseClocks | 5489 -> 5129 | 5305 -> 4985 | 392 | 6841 -> 6573 | 6649 -> 6217 | 1044 |
| messydelay | 15276 -> 15180 | 14918 -> 14742 | 2000 | 11492 -> 10940 | 10702 -> 10358 | - |
| Cloud_Delay | 6102 -> 5910 | 5888 -> 5680 | 368 | 8202 -> 7318 | 8096 -> 7192 | 1304 |
| PD_Phaser | 6505 -> 6241 | 6307 -> 5931 | 440 | 16173 -> 15613 | 16055 -> 15303 | 812 |
| _LICH_2LFO_GATER | 7887 -> 7687 | 7769 -> 7441 | 528 | 15467 -> 15355 | 15045 -> 14917 | 656 |
| _LICH_Margot_Chorus | 14031 -> 13711 | 13497 -> 13049 | 1632 | 22835 -> 22563 | 21917 -> 21645 | 2652 |
| FlynnsFrontier | 16902 -> 16398 | 16610 -> 16330 | 2496 | 27418 -> 25998 | 26638 -> 25118 | 5216 |
| Granular_Delay | 6894 -> 6534 | 6632 -> 6200 | 688 | 17006 -> 16370 | 17348 -> 16020 | 1176 |
| sawcv8stamp | 5832 -> 5512 | 5738 -> 5418 | 232 | 7872 -> 7324 | 7570 -> 6938 | 644 |
| sawcvstnoamp | 5776 -> 5456 | 5762 -> 5338 | 192 | 7736 -> 7208 | 7434 -> 6810 | 580 |
| Filtremolo | 8328 -> 7824 | 8114 -> 7674 | 880 | 15756 -> 14636 | 15502 -> 14374 | 1896 |
| FmPerc | 7568 -> 6976 | 7202 -> 6234 | 2064 | 19124 -> 18264 | 18726 -> 17734 | 3488 |
| Kick_Drum | 7216 -> 6680 | 7498 -> 6738 | 1536 | 18608 -> 17936 | 17982 -> 17246 | 2780 |
| FmDroneDelay | 8027 -> 6995 | 8053 -> 6837 | 1936 | 19051 -> 17335 | 19001 -> 17065 | 3104 |
| Encrypter | 17636 -> 16852 | 17126 -> 16510 | 656 | 23044 -> 22284 | 22154 -> 21506 | 1356 |
| Harmonic_Sweep | 18404 -> 16996 | 17598 -> 16110 | 2832 | 23956 -> 23388 | 23282 -> 22458 | 1940 |
| Desktop_Sampler | 24731 -> 24667 | 24609 -> 24529 | 144 | 25195 -> 25111 | 24961 -> 24881 | 284 |
| PD_Sampler_Looper_tutorial | 6333 -> 6173 | 6155 -> 6139 | 832 | 6053 -> 5941 | 5827 -> 5747 | 420 |
| MonoLooper | 6767 -> 6495 | 6601 -> 6425 | 904 | 6623 -> 6335 | 6385 -> 6073 | 608 |
| GlitchyMonoLooper | 7829 -> 7069 | 8007 -> 6935 | 1704 | 7369 -> 7049 | 7487 -> 6695 | 1064 |
| Quad_LFO | 8301 -> 8189 | 7991 -> 7583 | 1240 | 18173 -> 17901 | 17379 -> 17275 | 5392 |
| EggBeater | 6705 -> 6321 | 6397 -> 5989 | 872 | 17101 -> 16133 | 16617 -> 15689 | 2008 |
| quadsine | 11289 -> 10881 | 10923 -> 10499 | 632 | 19649 -> 19085 | 19135 -> 18343 | 1216 |
| Fascination_II | 24829 -> 24773 | 23375 -> 23119 | 2144 | 37744 -> 40152 | 36214 -> 39062 | 3499 |
| TralfamadorianDelay | 23603 -> 21155 | 22685 -> 20621 | 3440 | 25726 -> 24838 | 25032 -> 23984 | - |

**Per message: a 1-float host message, an instruction count of the path** (`pdlang -S`, the same flags; counted by
hand on a one-receiver probe, `phm_one`: `[r Channel-A] -> [* 2] -> [sig~] -> [dac~]`, written by
`tests/tools/mkprobe.py`). The send side is `pdlang_send_message` (with `pdlang_q_send` inlined) up to the shared
`pdlang_q_ins` call; the delivery side is the dispatch in `pdlang_process` from the load of the node's target to the
`pdlang_q_unlink` call.

| hvcc mode, M4 | base | AFTER |
|---|---|---|
| send: `pdlang_send_message`, all instructions (calls) | 111 (5) | 85 (5) |
| send: the target select, up to its first branch | 39 | 6 |
| delivery: target load .. `bl pdlang_q_unlink`, the float path | 18 | 20 |

Delivery today is a `tbb` jump table over the receiver's targets (`subs`, `cmp`, `bhi`, `add.w`, `addw`, `tbb`); one
target per receiver compares the target id and then the count (`cmp`, `bne`, two `add.w`, `addw`, `vldr`,
`vcmp.f32`, `vmrs`, `beq`): two instructions more, one of them a `vmrs` (the count is a float in the prototype; the
design's header word is an integer, a `cmp` and a branch). The M7 and pdlang mode have the same shape (the same
`tbb` -> compare pair in the probe's assembly). The 5 calls of the M4 send side are the soft-double timestamp maths
(`__aeabi_*`, hvcc's f64 `delay_ms * sr / 1000`) and `pdlang_q_ins`, the same in both builds; on the M7 they are 1.

The send side on 12 named library patches (`pmlist.txt`: Wavefolder, 5_oscillator, 4_saw, ACID_Groovebox,
FlynnsFrontier, Fascination_II, PD_Phaser, Cloud_Delay, MagusCVTrigger, TralfamadorianDelay, addi_seq, messydelay;
chosen for their spread of receiver counts and the size outliers above): today's select is a straight-line
compare-and-select group per host target, about 37 instructions per receiver (5 targets), 33 to 224 instructions in
all; the AFTER build's is 6 to 59 (`pdlang_send_message`: hvcc M4 105-317 -> 85-158 instructions, pdlang M4 120-331
-> 101-173; M7 the same shape, `permsg.log`). llvm-mca on the whole function as one straight-line block, the calls left
out (`-iterations=100`; the M7's model has no `it`, skipped there): hvcc M4 108-319 -> 87-160 cycles per call, a rank
as in section 7. ABI 2's index addressing removes the select entirely (DESIGN-host-abi.md section 4: a bounds check
and a table load).

**Answer.** On the M4 (and the M7) the general path costs LESS per message and LESS `.text` than today's per-count
targets, statically: per 1-float message 26 to 159 fewer instructions on the send side (more with more receivers) and
2 more on the delivery side; `.text` 4.2% (hvcc) and 2.6% (pdlang) smaller summed over the 54 patches, smaller on 53
and 48 of them, at most 200 B (hvcc) and 2408 B (pdlang, Fascination_II) larger on the others. What it costs is ctx:
about 1 KB per patch (one payload word per queue node), which the design's `--max-host-pending` can more than take
back. A device measurement would confirm the per-message side; the sizes are the object's.

```sh
# all in the image, SCRATCH_DIR set
sh pick.sh <worktree> $PDLANG_PLIB_SRC > pick.txt                      # host: the 54 patches and main files
ci/container.sh run sh measure.sh pick.txt <out>    > measure.log     # base, same, bodies emptied, naive list
ci/container.sh run sh measure_nb.sh pick.txt <out> > measure_nb.log  # naive list without the bang branch
ci/container.sh run sh measure_nl.sh pick.txt <out> > measure_nl.log  # AFTER (onenl) and floats only (onef)
python3 vsum.py measure.log measure_nb.log measure_nl.log; python3 mdtable.py pick.txt measure.log measure_nl.log
ci/container.sh run sh -c 'xargs sh permsg.sh <out> < pmlist.txt' > permsg.log   # per-message counts, llvm-mca
```

**The built step (H1, DESIGN-host-abi.md section 9).** One target per receiver whose body branches on
the message header (payload word 4, after the atoms) to one arm per count: 1 float, 2, 3 and 4 floats (each the list
sent into the receives, as the per-count targets did: every 2-4-float message behaves as before), and the bang of an
`@hv_event` receiver. It keeps the list bodies, so it saves the dispatch (the select and the target table) but not the
list paths the prototype's AFTER build dropped. The same 54 patches, flags and builds (all 432 objects built):

| mode, cpu | base | H1 (built) | per patch, H1 - base (min / median / max) | larger / smaller |
|---|---|---|---|---|
| hvcc, M4 | 557523 | 552859 (-4664, -0.8%) | -560 / -56 / +488 | 11 / 42 |
| hvcc, M7 | 541467 | 534067 (-7400, -1.4%) | -832 / -88 / +432 | 7 / 47 |
| pdlang, M4 | 872497 | 866901 (-5596, -0.6%) | -956 / -124 / +2580 | 7 / 47 |
| pdlang, M7 | 848221 | 837865 (-10356, -1.2%) | -1760 / -220 / +3064 | 8 / 46 |

The largest growths are Fascination_II (pdlang M4 +2580, M7 +3064) and addi_seq (pdlang +2384 / +2404), the two the
prototype's AFTER build also grew in pdlang mode (the optimiser's inlining of the larger target functions; not broken
down); hvcc mode's are under 0.5 KB (GlitchyMonoLooper M4 +488, FlynnsFrontier M7 +432). The base column equals the
measurement above (the same commit content for these files). ctx: +1024 / 1048 / 1328 B (min / median / max) in hvcc
mode, +1024 / 1040 / 5296 B in pdlang mode (TralfamadorianDelay), the one header word per node the prototype measured.
Sharing the list arms' first hop with the float arm (a run-time-length list method per first-hop class, section 2) is
what would take `.text` toward the prototype's -2.6% to -4.8%; it is not built.

```sh
# pdlang_base / pdlang_branch: release builds
ci/container.sh run sh measure_h1.sh pick.txt <out> > measure_h1.log   # base and H1, .text and the M4 ctx size
python3 sum_h1.py measure_h1.log > sum_h1.txt
```

**H2a (DESIGN-host-abi.md section 9).** `pdlang_send` by descriptor index beside `pdlang_send_message`,
both queueing through one non-inlined `pdlang_q_push`. The same 54 patches and flags, M4 only (all 216 objects built;
every AFTER object defines `pdlang_send`, no base object does):

| mode, cpu | base | H2a (built) | per patch, H2a - base (min / median / max) | larger / smaller |
|---|---|---|---|---|
| hvcc, M4 | 552859 | 563151 (+10292, +1.86%) | +12 / +192 / +224 | 54 / 0 |
| pdlang, M4 | 866901 | 876957 (+10056, +1.16%) | +12 / +190 / +236 | 54 / 0 |

The base equals H1's built column above. The growth is the new entry point (4_saw, hvcc: `pdlang_send` 126 B, the
bounds check, the table load, the count check and the four float atoms' type checks and copies) plus the call that now
joins `pdlang_send_message` (424 B -> 206 B) to `pdlang_q_push` (248 B); the +12 B rows (MagusCVTrigger) have no
descriptor input entry with a host target, so `pdlang_send` answers 0 at once. pdlang emits one `.text` section per
object, so the OWL link's `--gc-sections` keeps `pdlang_send` whether or not the host calls it: the growth is the
device's. A first build that inlined the queueing into both entries measured +21536 B (+3.9%, hvcc) and +25412 B
(+2.9%, pdlang), its log not kept. H2b removes `pdlang_send_message` from the ABI, and with it the second caller.

```sh
# pdlang_base / pdlang_branch: release builds
ci/container.sh run sh measure_h2a.sh pick.txt <out> > measure_h2a.log   # base and H2a, M4 .text, pdlang_send defined
python3 sum_h2a.py measure_h2a.log > sum_h2a.txt
```

**H2b1 (DESIGN-host-abi.md section 9).** A type-4 descriptor entry for each MIDI input receiver, so
`pdlang_send` reaches it by index. The same 54 patches, flags and scripts (`pdlang_branch` the H2b1 build), M4 only,
all 216 objects built: hvcc 563151 -> 563467 B (+316, +0.06%), pdlang 876957 -> 877265 B (+308, +0.04%); per patch
+0 / +0 / +208 (hvcc) and +0 / +0 / +200 (pdlang), 4 larger and 0 smaller in each mode. The four are the patches with a
`notein`: FmDroneDelay, FmPerc and Kick_Drum +36 B (the `__hv_notein` entry's descriptor record and name, and its index
table word); MagusCVTrigger +208 / +200 B, whose `notein` is its only host receiver: in the base its `pdlang_send` had no
target and answered 0 at once (4 B, hvcc) with the queueing inlined into `pdlang_send_message` (272 B); now both call
`pdlang_q_push` (248 B; `pdlang_send` 116 B, `pdlang_send_message` 58 B).

**H2b2-out (DESIGN-host-abi.md section 9).** `pdlang_host_send` takes the send's descriptor index and
`pdlang_atom`s (type-5 entries for the MIDI output sends; `PDLANG_CTX_ABI 2`). The same 54 patches, flags and script
(`measure_h2b2out.sh`: H2a's with the last column whether the object calls `pdlang_host_send`), M4 only, all 216 objects
built: hvcc 563467 -> 563311 B (-156, -0.03%), pdlang 877265 -> 876969 B (-296, -0.03%); per patch -284 / +0 / +96
(hvcc, 11 larger, 8 smaller) and -348 / +0 / +176 (pdlang, 10 larger, 7 smaller). None of the 54 has a MIDI output send,
so none gains an entry; the 20 per mode that call the hook (their `s NAME @owl` / `@hv_param` sends) are the only ones
that move. Each call now passes a small index where it passed a 32-bit hash, and writes three words per atom (type,
float, NULL) where it wrote one; the dispatch function holding the calls moves by the net of both and of the inliner's
choices (Gate_Logic_XNOR_Lich_, pdlang: `pdlang_q_p0` 608 -> 260 B, `pdlang_process` 1976 -> 1974 B).

**H2b2-rm (DESIGN-host-abi.md section 9).** `pdlang_send_message` and its by-hash target select
(`pdlang_q_send`) leave the ABI; `pdlang_send` is the host input. The same 54 patches, flags and script
(`measure_h2b2rm.sh`: H2b2-out's with the last column whether the object defines `pdlang_send_message`), M4 only, all
216 objects built: hvcc 563311 -> 552971 B (-10340, -1.84%), pdlang 876969 -> 866633 B (-10336, -1.18%); per patch
-272 / -216 / -68 in both modes, all 54 smaller. Every base object defines `pdlang_send_message` (each has
`Channel-*` receivers), and it is what goes: sawcvstnoamp (hvcc) loses its 240 B `pdlang_send_message` (the select
inlined, then a call of `pdlang_q_push`), `pdlang_send` (126 B) and `pdlang_q_push` (248 B) unchanged, -248 B with the
alignment.

**H3a (DESIGN-host-abi.md section 9).** libpd and pdlang mode give every host receiver a bang arm
(an `@hv_param` / `@owl` / `--host-receive` receive had none) and `pdlang_send` checks a kind mask instead of a count
range; hvcc mode is unchanged (its irdiff). The same 54 patches and flags, pdlang mode, M4 (`measure_h3a.sh`:
H2b2-rm's with the last column `pdlang_send`'s size), all 108 objects built: 866633 -> 873777 B (+7144, +0.82%); 27
patches larger, 3 the same, 24 smaller by what `pdlang_send` sheds (most 142 or 136 -> 126 B: a bit test for the
count range);
the median +0.00%, the largest addi_seq +11.22% (12411 -> 13803 B), and 13 patches grow more than 2% (the Gate_Logic
patches +3.6% to +5.9%, _LICH_ADSR_envelope +5.6%, PhaseClocks +3.6%, Lich_DMTF +2.8%). The cost is the bang arms of
the `Channel-*` receivers: a bang into a first-hop box runs that box's bang method and what follows it, code the float
arms do not share. OWL's hosts send these receivers floats only. Parts (2) and (3), the symbol lookup, `symbol S` and
selector arms, as first built: 866633 -> 889605 B (+22972, +2.65%), 32 patches past 2%, `pdlang_send` about 700 B.
ctx: unchanged on all 54 (`pdlang_ctx_size` of each `-S -emit-llvm` build, `measure_ctx_h3a.sh`): the arms add no
cell and no node word.

So H3a is built behind one build-wide flag, `--host-atoms=float|all` (docs/CLI.md):
`all`, the default, is parts (1) to (3); `float` builds no bang, symbol or selector arm (a bang only for an
`@hv_event` receiver, as before H3a), and its `pdlang_send` is part (1)'s kind-mask check with no symbol lookup. An
OWL build passes `--host-atoms=float`; putting it in OwlProgram's build (`pdlang.mk`) is OwlProgram's change.
The same 54 patches and flags, pdlang mode, M4, three builds each (`measure_atoms.sh`: the base build, the branch, the
branch with `--host-atoms=float`), all 162 objects built: **base 866633 B, `all` 888565 B (+2.53%, 32 patches
past 2%), `float` 866313 B (-0.04%)**; at `float` 50 patches are smaller (by 4 to 16 B: `pdlang_send`'s bit test, 126
or 122 B where the count range took 142 to 126), 3 the same, and one larger, MagusCVTrigger +0.69% (6939 -> 6987 B:
`pdlang_send` 116 -> 126 B and its index table, 36 B of rodata, now its own object where the base build's count words were
folded into the code). `all` is 1040 B below the first build of parts (2) and (3): a plan none of whose receivers takes
a symbol keeps part (1)'s `pdlang_send` (no header from the atoms, no `pdlang_q_symid`): 28 of the 54 at `all`, each
at its part (1) `.text` (addi_seq 13803 B, MagusCVTrigger 7019 B).

**H3b (DESIGN-host-abi.md section 9).** hvcc mode's bang into every receiver and typed element lists,
and the pd modes' symbol after the first atom, at `--host-atoms=all`. The same 54 patches and flags, M4, hvcc and pdlang
mode, four builds each (`measure_h3b.sh`: the base build at the default and at `--host-atoms=float`, the branch at both),
all 432 objects built. **hvcc mode: base 552971 B, `all` 564507 B (+2.09%; 27 patches differ, 11 past 2%), `float`
552971 B, every object the base's size.** **pdlang mode: base 891890 B, `all` 906838 B (+1.68%; 26 differ, 14 past 2%,
at most +11.35% grstlzr), `float` 869020 B, every object the base's `float` size.** In hvcc mode `all` adds a bang arm
to every receiver where it compiles and, for a plan with a typed-element arm, the atom loop and pair scan in
`pdlang_send` (126 B -> up to 776 B); the two past 5% are PhaseClocks +68.3% (5113 -> 8605 B) and Lich_DMTF +53.7%
(8209 -> 12613 B), both plans with a typed-element arm (`pdlang_send` 776 B and 416 B); the other 25 move by at most
5% (the bang arms; their `pdlang_send` keeps its size). Two earlier rules were measured and dropped: typed
arms for every receiver whose first-hop boxes take a run-time symbol, +47.58% (816047 B), and for receivers of
`[print]`, `route` / `select` and message boxes, +21.42% (671403 B); the built rule gives them only to a receiver of
`[print]`s. In pdlang mode the new arms (a float-led list with a symbol, a selector's symbol argument) are for
receivers whose boxes take a run-time symbol. An OWL build passes `--host-atoms=float`, where neither mode moves.

**H4 (DESIGN-host-abi.md section 9, parts (a)-(c)).** `--max-host-pending`, `--host-send` and the
`SENT_HOST_*` change. The same 54 patches and flags (M4, OwlProgram's `pdlang.mk` flags, `--host-receive=Channel-A,...`),
hvcc and pdlang mode, three builds each (`measure_h4.sh`: the base, the branch at the defaults, the branch at
`--max-host-pending=16`), all 324 objects built; ctx is `pdlang_ctx_size`'s constant in the same flags' IR. **At the
defaults every object's `.text` and ctx equal the base's, in both modes** (hvcc 564507 B, pdlang 906838 B summed).
**`--max-host-pending=16` saves 7680 B of ctx on every patch in hvcc mode (240 nodes x 8 words: P = 6) and 8640 to
9600 B in pdlang mode (P = 6 or 7 with the f64 time); the median ctx falls from 8960 to 1280 B (hvcc) and 11408 to
1808 B (pdlang)**, the section-3 estimate (6.7 to 7.7 KB at P = 5) plus a word per node. It also cuts `.text`: summed
-28.89% in hvcc mode (564507 -> 401395 B, every patch smaller) and -9.35% in pdlang mode (906838 -> 822038 B; 53
of 54 move, 5 grow by 8 to 164 B), because `pdlang_init_blocks` initialises the queue's free list with code per node
(5_oscillator hvcc: 3600 -> 576 B), so 240 fewer nodes are about 12.6 B each of `.text` less. `--host-send` and
`--host-receive=NAME` past the caps add code only where a build names them. FascinationMachine V's thumbv7em object
with all 17 of its sent buses named (part (c)): hvcc mode 22496 B (20036 under `--host-receive-all`, 19242 with none
exposed), pdlang mode 41232 B (36976, 35182). `bash ci/gate.sh bench` at the default `--host-atoms=all`: the 23
hvcc-mode rows' thumbv7em `.text` against hvcc's own patch code, ratios 0.025 (speed/test-13-obj-noise) to 1.309
(test-osc, 1382 B against hvcc's 1056, the one row above hvcc's).

**Queue init as loops (DESIGN-host-abi.md section 9).** `pdlang_init_blocks` set each queue node with
code per node (the per-node `.text` the `--max-host-pending=16` result above measures); now node 0 is set straight-line
and nodes 1..n in one loop the optimiser may not unroll, in every mode, with no layout, size or behaviour change. The
same 54 patches and flags (M4, OwlProgram's `pdlang.mk` flags), at the defaults, hvcc, libpd and pdlang mode, base vs
the branch (`measure_owl.sh`): **summed `.text` hvcc 564507 -> 388271 B (-31.2%, every patch smaller), libpd 874446 ->
795646 B (-9.0%), pdlang 906838 -> 826086 B (-8.9%)**; in the pd modes the 23 patches with a delay do not move (their
pooled plan already looped over nodes 1..n), the other 31 are smaller; no patch grows. `phab_list6` (thumbv7em)
`pdlang_init_blocks` at `--max-host-pending=256` / `16`: hvcc 3236 / 228 -> 152 / 120 B, libpd 2868 / 348 -> 244 /
212 B, pdlang 3100 / 572 -> 476 / 452 B. So `--max-host-pending=16` now saves ctx only, not `.text`. Per patch (M4
object `.text` in bytes, base -> after):

| patch | hvcc | libpd | pdlang |
|---|---|---|---|
| 5_oscillator | 7877 -> 4717 | 16241 -> 16241 | 16801 -> 16801 |
| 4_saw | 5481 -> 2597 | 6817 -> 4225 | 7493 -> 4885 |
| Fascination_I | 24201 -> 20001 | 33513 -> 33513 | 36245 -> 36245 |
| Fascination_III | 23021 -> 18893 | 34721 -> 34721 | 37909 -> 37909 |
| Fascination_IV | 24005 -> 19981 | 35745 -> 35745 | 37865 -> 37865 |
| Wavefolder | 6109 -> 3249 | 7221 -> 4613 | 7625 -> 4985 |
| Fascination_V | 19661 -> 16333 | 28797 -> 28797 | 43949 -> 43949 |
| _Lich_Dual_sample_and_hold | 10091 -> 6595 | 9631 -> 9631 | 8299 -> 8299 |
| Liches_Brew_v1 | 12571 -> 8931 | 20031 -> 20031 | 19763 -> 19763 |
| PD_Sine_Wave_Tutorial | 5283 -> 2363 | 14603 -> 12003 | 15075 -> 12459 |
| grstlzr | 5980 -> 3148 | 19444 -> 16836 | 20012 -> 17404 |
| addi_seq | 11335 -> 7831 | 13851 -> 13851 | 13803 -> 13803 |
| PdSineOscTest | 6214 -> 3246 | 16790 -> 14182 | 15706 -> 13098 |
| Jet_Engine | 6277 -> 3149 | 17065 -> 14465 | 17441 -> 14809 |
| improved_PD_template | 4644 -> 1696 | 5184 -> 2568 | 5584 -> 2976 |
| _Lich_tuplet_trigger_sequencer | 19039 -> 15559 | 26750 -> 26750 | 27358 -> 27358 |
| Lich_DMTF | 12613 -> 9325 | 16281 -> 16281 | 17077 -> 17077 |
| Roto | 5399 -> 2503 | 13955 -> 11347 | 14387 -> 11771 |
| Flanjoe | 7111 -> 4071 | 10779 -> 8179 | 11635 -> 9043 |
| Gate_Logic_NOR_Lich_ | 4877 -> 1945 | 5437 -> 3073 | 5641 -> 3033 |
| Gate_Logic_XOR_Lich_ | 5765 -> 2849 | 9185 -> 6865 | 7057 -> 4465 |
| Gate_Logic_AND_Lich_ | 4869 -> 1937 | 5389 -> 3025 | 5605 -> 2997 |
| Gate_Logic_OR_Lich_ | 4873 -> 1941 | 5381 -> 3017 | 5597 -> 2989 |
| _LICH_ADSR_envelope | 6223 -> 3151 | 5087 -> 5087 | 5263 -> 5263 |
| Gate_Logic_NAND_Lich_ | 4873 -> 1941 | 5429 -> 3065 | 5633 -> 3025 |
| Gate_Logic_XNOR_Lich_ | 5769 -> 2853 | 9269 -> 6945 | 7089 -> 4497 |
| _LICH_VCA_and_LFO_vibratto | 5835 -> 2967 | 15931 -> 13347 | 16303 -> 13727 |
| MagusCVTrigger | 11907 -> 7675 | 10538 -> 10538 | 7902 -> 7902 |
| ACID_Groovebox | 11532 -> 8404 | 25655 -> 23055 | 23799 -> 21199 |
| PhaseClocks | 8605 -> 5701 | 7209 -> 4617 | 7721 -> 5121 |
| messydelay | 15300 -> 11428 | 10472 -> 10472 | 11176 -> 11176 |
| Cloud_Delay | 6102 -> 3014 | 7122 -> 4522 | 7558 -> 4958 |
| PD_Phaser | 6473 -> 3369 | 15513 -> 12913 | 16041 -> 13433 |
| _LICH_2LFO_GATER | 7843 -> 4619 | 15763 -> 15763 | 16367 -> 16367 |
| _LICH_Margot_Chorus | 13911 -> 10199 | 22307 -> 22307 | 23563 -> 23563 |
| FlynnsFrontier | 16938 -> 12986 | 31606 -> 31606 | 30074 -> 30074 |
| Granular_Delay | 6734 -> 4014 | 16190 -> 13590 | 16586 -> 13986 |
| sawcv8stamp | 5724 -> 2868 | 7332 -> 4732 | 7716 -> 5108 |
| sawcvstnoamp | 5600 -> 2756 | 7140 -> 4540 | 7500 -> 4900 |
| Filtremolo | 8092 -> 4772 | 15755 -> 15755 | 16371 -> 16371 |
| FmPerc | 7488 -> 4636 | 18243 -> 15643 | 20147 -> 17555 |
| Kick_Drum | 7212 -> 4504 | 18535 -> 15935 | 19655 -> 17055 |
| FmDroneDelay | 8219 -> 5147 | 18870 -> 16246 | 19742 -> 17126 |
| Encrypter | 17056 -> 13392 | 23204 -> 23204 | 24872 -> 24872 |
| Harmonic_Sweep | 18004 -> 14132 | 23572 -> 23572 | 24816 -> 24816 |
| Desktop_Sampler | 24819 -> 21687 | 25850 -> 23582 | 26210 -> 23610 |
| PD_Sampler_Looper_tutorial | 6453 -> 3029 | 8176 -> 5568 | 7040 -> 4432 |
| MonoLooper | 7075 -> 3659 | 8754 -> 6154 | 7738 -> 5138 |
| GlitchyMonoLooper | 8297 -> 5221 | 9708 -> 7116 | 8832 -> 6232 |
| Quad_LFO | 8465 -> 5381 | 18097 -> 18097 | 18393 -> 18393 |
| EggBeater | 6473 -> 3725 | 16653 -> 14061 | 17233 -> 14633 |
| quadsine | 11153 -> 7649 | 17949 -> 17949 | 19453 -> 19453 |
| Fascination_II | 24973 -> 20781 | 38596 -> 38596 | 41280 -> 41280 |
| TralfamadorianDelay | 24063 -> 19751 | 27110 -> 27110 | 26838 -> 26838 |


## 27. Three single-object device gaps: `vcf~` in hvcc mode, `vd~` and `hip~` in pdlang mode (static, M4 and M7)

A Genius run of 2026-12-02 (OWL3, STM32H7; "M4" is the OWL2 build, `-mcpu=cortex-m4`, run on the H7;
cycles per block) left three single-object probes slower than their reference: (a) hvcc mode's
`vcf~` against hvcc's own C, M7 20,568 against 18,441 (1.12x), M4 code 23,293 against 20,320 (1.15x); (b) pdlang
mode's `vd~` against hvcc mode on the M7, 15,457 against 9,395 (1.65x; on M4 code 18,112 against 19,255, faster);
(c) pdlang mode's `hip~` against hvcc mode, M7 2,322 against 1,943 (1.20x), M4 code 3,671 against 2,955 (1.24x).
Per sample below, the device figures are divided by the 128-frame block (section 24). The probes are
the OWL device test kit's `pdev_vcf.pd`, `pdev_hip.pd` and `pdev_vd.pd`; the last is a hand-shaped `vd~`
probe (a `noise~` into `delwrite~ pdevvd 1000`, read by `vd~ pdevvd` at `osc~ 0.3` x 200 + 300 ms, x 0.7), not the
device run's own, which is not in this tree. All three hold the kit's `noise~` timecode on the right channel.

**Method.** Each probe is built as OwlProgram's `pdlang.mk` (e4d9ccd) builds it: `pdlang -c -O2 -fcompat=<mode>
-fmath=host -fprecision=single --host-receive=Channel-A,Channel-B,Channel-C,Channel-D,Channel-E,Channel-Push
-Wno-unused-host-receive --target=thumbv7em-none-eabihf -mcpu=<cpu>`. The objects of the device's build and of the build measured here are
byte-identical for all 12 builds (3 probes x 2 modes x 2 CPUs), so the device ran this code. Counts: the per-sample
loop census (`loop_census.py --receives device`, section 14.1: asm instructions per sample, the loop's unroll
factor divided out) and llvm-mca (`-iterations=100`, the per-sample loop of the llc verbose assembly of the same
`-O2` IR, `-skip-unsupported-instructions=lack-sched`: the M7 model has no class for `vcmp`). For (a), whose loops
call helpers, each probe is also linked through a copy of OwlProgram e4d9ccd in the image (`make PLATFORM=OWL2|OWL3
HEAVY=pdev_vcf` with hvcc 0.17.3 and the c2owl channel-default patch, `make PDLANG=pdev_vcf PDLANGMODE=hvcc`
with this pdlang), and one sample of the linked loop is traced with every called function's body in place of its
`bl` (branches as one sample takes them: the message queue empty, the arguments in range) and fed to llvm-mca.

### 27.1 (a) hvcc mode's `vcf~` against hvcc's C: no static cause

hvcc's `vcf~` (`hvcc/interpreters/pd2hv/libs/pd/vcf~.pd`) computes its coefficient per sample from the signal
centre, as pdlang's hvcc mode does (`resolve.rs`, `FilterKind::Vcf`: `max~ 1e-05`, `min~ q`, `cos~`, `1 - c*c`,
`sqrt~`, `cpole~`): there is nothing hvcc computes once per block or message that pdlang computes per sample. The
one maths function both call per sample is OWL's `arm_cos_f32` (hvcc's `hv_cos_f` on `ARM_CORTEX`; pdlang's
`-fmath=host` import `pdlang_cosf`, which OwlProgram's `PdlangPatch.cpp` defines as `arm_cos_f32`). In the linked
hvcc build gcc's LTO inlines `arm_cos_f32` into the loop, but the loop still calls `fabsf` twice (the two `osc~`),
`fmaxf`, `fminf` (newlib's, each through two `__fpclassifyf`) and `sqrtf`: OwlProgram compiles with `-fno-builtin`.
pdlang's M7 loop has `vmaxnm` / `vminnm` / `vabs` / `vsqrt` inline and calls `pdlang_cosf`; on the M4 it calls
`fmaxf` (no `vmaxnm` on FPv4) and `pdlang_cosf`.

One sample of the linked loop, callees in place (instructions, branches not counted; llvm-mca cycles):

| Build | M7 instructions | M7 mca cycles | M4 instructions | M4 mca cycles | Device per sample M7 / M4 |
|---|---|---|---|---|---|
| pdlang hvcc mode (`pdlang_cosf` inlined in the trace) | 100 | 169.0 | 131 | 149.0 | 160.7 / 182.0 |
| hvcc 0.17.3, OwlProgram's flags (5 libm calls) | 169 | 266.0 | 172 | 201.0 | 144.1 / 158.8 |
| hvcc 0.17.3 with `-fbuiltin` (a variant: the libm helpers inline but `sqrtf`) | 122 | 180.0 | 132 | 157.0 | - |

The unlinked objects agree: pdlang's hvcc-mode loop is 70 instructions and one call a sample on the M7 (79 and two
calls on the M4; `.text` 724 / 876 B), hvcc's per-file gcc object (no LTO) 102 / 103 and six maths calls
(`arm_cos_f32`, `arm_sqrtf`, `fabsf` twice, `fmaxf`, `fminf`; 2988 B).

So pdlang's hvcc mode executes fewer instructions than hvcc's C in every build, and llvm-mca puts it below hvcc's on
both CPUs, where the device has it 12-15% above. The model is close on pdlang's build (169 against 160.7 cycles on the
M7) and far off on hvcc's (266, or 180 with the builtins, against 144.1), so the hvcc build the pedal ran is either not
the one these flags give, or runs faster than the M7 model can say; the gap is not in a pdlang instruction the model
sees, and no fix is made. The one structural difference left is the cosine: hvcc's LTO inlines `arm_cos_f32` and
schedules its chain (about 30 dependent operations: the table index, two loads, a lerp) among the loop's other work,
where pdlang's object calls it across an object boundary (`-fmath=host` is a call by contract, and pdlang's maths
come from libm, LLVM intrinsics or the host, never a copied approximation: AGENTS.md section 3). What would settle it
is a device run:

1. `make PLATFORM=OWL3 HEAVY=pdev_vcf as` on the pedal's OwlProgram and toolchain: whether `Build/patch.s`'s
   `Heavy_owl::process` loop calls `fabsf`, `fmaxf`, `fminf` and `sqrtf` as here. If it does not, the reference build
   differs from OwlProgram e4d9ccd's flags (`compile.mk`) and the comparison is with that build.
2. The same hvcc build with `arm_cos_f32` kept out of line (the patch's object built without `-flto`): if hvcc then
   falls to or below pdlang's 20,568, the inlined cosine is the cause, and only a host-maths path that inlines
   (OwlProgram's, not pdlang's) closes it.

### 27.2 (b) pdlang mode's `vd~`: Pd's algorithms, not code layout

The M7-only gap is not layout or scheduling of the same IR (as an earlier `lop~` case was): the two modes run different
code. Per sample (census, device flags):

| Probe build | M7 asm | M7 mca cycles | M4 asm | M4 mca cycles | Device per sample M7 / M4 |
|---|---|---|---|---|---|
| `pdev_vd` hvcc mode (unrolled 2) | 74 | 84.5 | 86 + `floorf`, `fmaxf`, `fminf` calls | (calls) | 73.4 / 150.4 |
| `pdev_vd` pdlang mode | 121 | 135.0 | 128 | 128.0 | 120.8 / 141.5 |

The device's M7 cycles track the instruction counts (73.4 against 74, 120.8 against 121). By the `-O2` IR's value
names, a pdlang-mode sample holds 47 instructions of Pd's `vd~` (`sigvd_perform`: the `1.00001` / limit clamp, the
tick position, the 4-point window with its wrap tests of sections 18 and 20, Pd's cubic) against hvcc mode's 19
(hvcc's own `vd~.pd` abstraction), 17 of Pd's exact `osc~` (the 2^-43 phase, the cosine table and its lerp) against
about 13 for hvcc's polynomial, and 12 for the two `noise~` (Pd's `(val & 0x7fffffff) - 0x40000000` and its LCG step)
against 6. The M7 loop also spilled: 14 stack loads and stores a sample (llc's assembly of the same IR), from the
tick run's live values; section 36 takes the three of those values the ring's edge tests kept live (now 10). On M4 code
hvcc mode's `vd~` calls newlib's `floorf`, `fmaxf` and `fminf` each sample (the M7 has `vrintm` / `vmaxnm` /
`vminnm`), which costs more than pdlang mode's extra instructions: hence pdlang mode is faster there. Pdlang mode's
output is libpd's (the kit's native render against libpd: 146.6 dB), so the algorithms stay; what is left to take is
the spill (at most 14 of 121 instructions, by register pressure in the tick run), not the gap. Three of the values
behind it were `delay.rs` forms (section 36); the rest is the run's own state and addresses.

### 27.3 (c) pdlang mode's `hip~`: Pd's `coef < 1` test in every sample

Pd's `sighip_perform` (`d_filter.c`) tests `coef < 1` once per block and runs one of two loops (the filter, or
`out = in` with `last = 0`). pdlang mode (`eval.rs` `pd_hip_step`) evaluates the test in every sample and picks the
output and the next state with two `select`s: the compare is hoisted (one `vcmp` / `vmrs` per 4 samples) but the two
`vsel` stay in each. The full-tick path is unrolled 4 times, as hvcc mode's loop is; the `.part` loop is only the
remainder, so the third hypothesis (the part loop) does not hold. The rest of the difference is the probe's two Pd
`noise~` (6 instructions each against hvcc's 3).

| Build | M7 asm | M7 mca cycles | M4 asm | M4 mca cycles | Device per sample M7 / M4 |
|---|---|---|---|---|---|
| `pdev_hip` hvcc mode | 18.75 | 24.0 | 19.5 | 19.5 | 15.2 / 23.1 |
| `pdev_hip` pdlang mode | 26 | 29.8 | 29 | 29.3 | 18.1 / 28.7 |
| pdlang mode, `coef < 1` a constant true (a hand-edited IR variant) | 22.75 | 26.8 | 23.75 | 23.8 | - |

Hoisting the test would take about half the gap (M7 3.0 of 5.8 mca cycles, M4 5.5 of 9.8). It cannot be decided at
compile time: `coef` is `1 - f * 2pi / sr` clamped to [0, 1] from the host's `sr`, which `pdlang_init` does not
bound (`pdlang_ctx_max_sr` clamps only the delay tables), so a NaN, a non-positive or a vast `sr` takes Pd's other
loop. An exact form with no select is not available either (`out = in` exactly, `-0.0` and an `inf` included, needs
the select or a branch), and the mid-end's loop unswitching (`midend.rs`, trivial only) does not take a `select`.

What is built: the lowering versions the tick run on `coef < 1` (`lower/abi.rs` `emit_block_loop`, its `hip~`
copies). A run's coefficient is fixed once the run's header has read what it is made from (a block loop's header
loads the queue's cutoff cells and the carriers; with no block loop only the init-time constant qualifies), so the
run's `i.pick` computes each pd-mode `hip~`'s coefficient and gain from those values and takes a run in which every
one is below 1 to a copy of the body that steps each `hip~` as the filter alone (`%i.body.hip`, `eval.rs`
`pd_hip_step_lt1`: Pd's first loop); every other run takes the body with the per-sample test (`%i.body`), which the
optimiser folds to Pd's other loop where it can see `coef >= 1` (a lone `hip~`). Each copy has its own entry block,
so the mid-end's full-tick split takes both. A `hip~` in a reblocked canvas (`lower/unit/region.rs`) and every
`hip~` of a patch with a block unit keep the per-sample test. The output does not move (the suite's `hip~` rows, the
`plibpd`, `pdref` and `fmpd` gates); hvcc mode's code does not move (its `hip~` is hvcc's kernel). Per sample, each
copy's loop from llc's assembly, `loop_census.py --receives device` split by loop header (the census now
groups the copies itself, 14.1), llvm-mca `-iterations=100`:

| Build | M7 asm | M7 mca cycles | M4 asm | M4 mca cycles | process function `.text` M7 / M4 (bytes) |
|---|---|---|---|---|---|
| `pdev_hip` pdlang mode, before | 26 | 29.75 | 29 | 29.25 | 780 / 800 |
| `pdev_hip` pdlang mode, `coef < 1` copy | 22.5 | 25.5 | 23.5 | 23.5 | 1192 / 1190 |
| `pdev_hip` pdlang mode, tested copy | 19.5 | 20.75 | 19.5 | 19.75 | (the same function) |
| `pdev_hip` hvcc mode (unchanged) | 18.75 | 24.0 | 19.5 | 19.5 | 764 / 780 |
| `plc_hip` pdlang mode, before | 11.12 | 22.25 | 14.12 | 14.25 | 612 / 660 |
| `plc_hip` pdlang mode, `coef < 1` copy | 7.88 | 17.38 | 8.88 | 8.88 | 1014 / 1028 |
| `plc_hip` pdlang mode, tested copy | 1.09 | 1.05 | 1.09 | 1.31 | (the same function) |
| `plc_hip` hvcc mode (unchanged) | 9 | 17.5 | 10 | 10 | 368 / 400 |

libpd mode's rows are pdlang mode's. The `coef < 1` copy of `pdev_hip` is within a quarter instruction of the
hand-edited variant above (M7 22.5 against 22.75, M4 23.5 against 23.75) and takes 4.25 / 5.75 mca cycles a
sample off (M7 / M4), leaving the two Pd `noise~` (above) as most of the gap to hvcc mode; neither probe's loop holds a
`vsel` or `vmrs` any more. The cost is code: the process function grows by about 400 bytes on both probes, the body
emitted twice and each copy split into its full-tick and part paths (four sample loops in place of two). The device
re-measure is not taken.

```sh
# objects, census, llvm-mca of the unlinked objects (in the image, from the pdlang worktree)
ci/container.sh run sh measure.sh <pdlang> $SCRATCH_DIR/m/base <probe.pd>...
ci/container.sh run python3 loop_census.py --pdlang <pdlang> --out $SCRATCH_DIR/lc --receives device --mcpu cortex-m7|cortex-m4 --probe <probe.pd>...
# hvcc's per-file gcc object; the OwlProgram links; the per-sample traces
ci/container.sh run sh hvcc_owl_ref.sh pdev_vcf.pd $SCRATCH_DIR/m/hv_vcf
ci/container.sh run sh hvgcc.sh $SCRATCH_DIR/m/hv_vcf/Source <owlprog copy> pdev_vcf $SCRATCH_DIR/m/hvgcc_vcf
ci/container.sh run sh owlbuild.sh <OwlProgram copy> <hvcc src copy> <pdlang> <probe dir> pdev_vcf $SCRATCH_DIR/m/ob_vcf [hvcc-builtin]
ci/container.sh run sh vcf_traces.sh $SCRATCH_DIR/m/ob_vcf <out>
# the hip~ variant
ci/container.sh run sh hipvar_run.sh $SCRATCH_DIR/m/base <variant dir> <out>
```

`measure.sh`, `hvgcc.sh`, `owlbuild.sh`, `vcf_traces.sh` and the `hip~` variant's script are this measurement's
own, kept outside this repository: `measure.sh` builds each probe's object, IR, llc loop and llvm-mca output,
`hvgcc.sh` compiles hvcc's C per file with OwlProgram's gcc flags, `owlbuild.sh` links each build into an
OwlProgram patch and `vcf_traces.sh` renders the linked patches' per-sample traces. The device re-measure is not
taken: section 27.1's two builds, and
`pdev_vd` in both modes on both CPUs to tie the hand-shaped probe to the table's `vd~` row.

## 28. Every entry point in every object; pdlang_init calls pdlang_init_blocks (static, the base build -> this change, M4)

Two changes to what every ctx object holds (STATE-ABI.md "Entry points"). **(1)** Every object defines the ten entry
points of `pdlang.h`; one the patch does not use is a stub: `pdlang_num_inputs`, `pdlang_send` and
`pdlang_param_info` a `return` of a constant (4 B each on the M4), `pdlang_ctx_max_sr` `INT32_MAX` (6 B),
`pdlang_process_in` of a patch without `adc~` a tail call of `pdlang_process`, and `pdlang_process` of a patch with
one a clear of `out[0]` (`__aeabi_memclr4`) and a call of `pdlang_process_in` with every input `out[0]` (38 B for a
two-input patch). **(2)** `pdlang_init` calls `pdlang_init_blocks` through a `noinline` call site. Both functions
are exported and pdlang emits one `.text` section, so the OWL link's `--gc-sections` could not drop the copy of the
block init LLVM inlined into `pdlang_init` (in hvcc and libpd mode, once the queue init became loops, section 26
"Queue init as loops"); now `pdlang_init` is the 16-byte wrapper that fills the block array and calls it.

`phab_list6` (`tests/patches/hostabi/`) at `--max-host-pending=256 --max-host-atoms=8`, thumbv7em, before -> after:

| Mode | `pdlang_init` | `pdlang_init_blocks` | object `.text` |
|---|---|---|---|
| hvcc | 0x96 -> 0x10 | 0x96 | 3108 -> 3016 B |
| libpd | 0xfc -> 0x10 | 0xfc | 9388 -> 9196 B |
| pdlang | 0x10 (a tail call before too) | 0x1e4 | 4696 -> 4740 B (the stubs) |

The 54 gated OWL patches' cortex-m4 object `.text` at the defaults (section 26's flags: `-fmath=host
-fprecision=single`, the `Channel-*` host receives), summed, the base build -> this change:

| Mode | Base | After | Change | Per patch (min / median / max) | Smaller |
|---|---|---|---|---|---|
| hvcc | 388271 B | 385383 B | -2888 B (-0.74%) | -328 / +28 / +66 B | 25 of 54 |
| libpd | 795646 B | 796238 B | +592 B (+0.07%) | -298 / +50 / +66 B | 8 of 54 |
| pdlang | 826086 B | 828906 B | +2820 B (+0.34%) | +28 / +50 / +66 B | 0 of 54 |

A patch whose `pdlang_init` had the inlined init loses it (in hvcc mode 25 patches, 68 to 328 B net; in libpd mode
8); every other patch grows by its stubs alone, 28 B (no `adc~`: `pdlang_ctx_max_sr`, `pdlang_num_inputs`,
`pdlang_process_in`, and `pdlang_send` / `pdlang_param_info` where the patch has no host receive) to 66 B (an `adc~`
patch, whose `pdlang_process` stub is the larger one). pdlang mode already kept the tail call, so there it is the stubs
only. Nothing else moves: the release irdiffs of every mode, `--all`, differ only by the stubs and the init call
(hvcc 19776, libpd 15073, pdlang
15059 differing comparisons, every one equal once they are removed; the render kinds identical; again on a later
base: hvcc 19802, libpd 15178, pdlang 15164).

```sh
# the 54 patches, both binaries (section 26's pick list), then the per-mode sums
ci/container.sh run sh measure_owl.sh pick.txt $SCRATCH_DIR/owlm base=<base pdlang> new=<pdlang>
sh sum_owl.sh measure_owl.log base new
# one patch's entry points and .text, per mode
ci/container.sh run sh probe_init.sh $SCRATCH_DIR/pinit tests/patches/hostabi/phab_list6.pd base=<..> new=<..> -- --max-host-pending=256 --max-host-atoms=8
```


## 29. Desktop Sampler in pdlang mode: the idle `tabwrite~` stages a write every sample (static, M4 and M7)

A Genius run of 2026-12-06 (OWL3; "M4" is the OWL2 build run on the H7; cycles per block of 128
frames) has pdlang mode's Desktop Sampler (`Desktop_Sampler/sampletest.pd`, the Patch Library's
row 51) at 7,381 on the M7 against hvcc 0.17.3's 4,021 (+84%), and 8,028 against 5,770 on M4 code (+39%). The
patch is small: `line~` (a `1 100` ramp from the push button) into `*~ 4800` into `tabread~ sampler` into both
`dac~` channels, and `adc~` left + right into a `tabwrite~ sampler` that only an unconnected `start` message box
starts. On the pedal nothing sends `start`, so the writer is idle in every sample: hvcc's and Pd's writer do
nothing then (Pd's `tabwrite_tilde_perform` tests `phase < endphase` once per tick; hvcc's
`__hv_tabwrite_stoppable_f` a load, a compare and a branch per sample).

**Method.** Section 27's: each mode built as OwlProgram's `pdlang.mk` (e4d9ccd) builds it (`pdlang -c -O2
-fcompat=<mode> -fmath=host -fprecision=single --host-receive=Channel-A,...,Channel-Push -Wno-unused-host-receive
--target=thumbv7em-none-eabihf -mcpu=<cpu>`), for hvcc, libpd and pdlang mode on both CPUs. The 6 objects of
the device's build and of the build measured here are byte-identical. Counts: the per-sample loop census
(`loop_census.py --receives device`, section 14.1), llvm-mca (`-iterations=100`) of the per-sample loop of
the llc assembly of the same `-O2` IR, and the OwlProgram links (`make PLATFORM=OWL2|OWL3 HEAVY=sampletest` with
hvcc 0.17.3 and the c2owl patch; `make PDLANG=sampletest PDLANGMODE=<mode>`), whose loops are traced one sample
(section 27's `trace.py`, every callee in place of its `bl`, no message pending) and fed to llvm-mca. pdlang's
process function is a tick loop: a tick header (the queue and host-message checks, each object's tick-start
state), the per-sample run, a run tail, and at the tick's end `tabwrite~`'s commit loop (64 slots, unrolled 16).
A block's estimate is two ticks of header + 64 samples + tail + commit, each part's llvm-mca cycles.

### 29.1 The static model holds for pdlang mode; the device's hvcc build inlines its libm clamps

| Build (cycles per block of 128) | M7 instructions / sample | M7 mca | M4 instructions / sample | M4 mca | Device M7 / M4 |
|---|---|---|---|---|---|
| pdlang mode: loop 57 (51.0 mca M7, 58.0 M4), tick header 110 / 126, tail 26 / 24, commit 4 x 84 a tick | 57 + 7.4 (a tick's share) | 7,201 | 57 + 7.6 | 8,689 | 7,381 / 8,028 |
| hvcc 0.17.3, OwlProgram's flags (`-fno-builtin`: `fminf`, `fmaxf` called, each through two `__fpclassifyf`) | 75 + 24 branches | 11,267 | 77 + 24 branches | 10,497 | 4,021 / 5,770 |
| hvcc 0.17.3 with `-fbuiltin` (a variant: the clamps inline; gcc versions the loop on an empty queue) | 28 + 1 branch | 3,587 | 33 + 1 branch | 4,481 | - |

The model is within 2.5% of the device on pdlang's M7 build and 8% on its M4 build. The
OwlProgram-flag hvcc build cannot be the one the pedal ran: on the in-order M4 a sample of it executes 77
instructions and 24 branches, where the device spends 45 cycles a sample. The `-fbuiltin` build fits both CPUs (28
and 35 mca cycles a sample, before the block's queue and wrapper work, against the device's 31.4 and 45.1). So the
reference here is hvcc's loop with `fminf` / `fmaxf` inline (section 27.1's `vcf~` showed the same mismatch; its
device check 1 settles both). Either way the hvcc loop holds 3 instructions for the idle writer.

### 29.2 What the pdlang-mode sample holds (H1: the idle writer, confirmed)

The `-O2` IR's per-sample loop, 51 instructions, by value names: `tabwrite~` 19 (its inlet's sum of the two
`adc~` channels; the phase loaded, tested against 4800, converted, its `+ 1` selected and stored back; Pd's
`PD_BIGORSMALL` test of the sample; the staged index and value stored at the sample's place in the tick:
`%tabw0_ph0` ... `store float %tabw0_v`), `adc~` 4 (both inputs loaded only for the writer), `tabread~` 8 (x86's
`cvttss2si` range test, Pd's two clamps, the load), `dac~` 5, `line~` 4, `*~` 1, the sample clock 4 (`%ctl_now.v`
loaded, incremented and stored every sample), the loop 6. In the asm (57) the writer and its inputs are 26
instructions (two `vcmp` / `vmrs` pairs, two IT blocks, a `vsel`, a spill reload, three stores) and the clock 3; the
commit loop adds 84 instructions per 16 slots each tick (5.25 a sample: a load, a compare and a predicated
copy per slot, every slot -1 when idle). The writer stages because Pd's readers of a table run before its writer
in a tick (`tabsig.rs` `tabw_sample`'s comment): a sample's write must reach the table only after the tick.

The clock is in memory because of the staging: the staged stores index the ctx's block-0 region by the run's
sample index, and they share block 0's alias scope with the clock word (ctx + 528) and the phase (ctx + 0), so LICM
cannot promote either. H1 holds: the idle `tabwrite~` and what it keeps in memory are 29 of the 57 asm instructions
and the whole commit loop. H2 does not: hvcc mode (8,094 / 10,376 on the device) runs another loop (73 / 69 IR / asm
a sample, 54 / 53 every sample), whose `tabwrite~` is hvcc's per-sample branch; its excess is the per-sample queue
test (10 IR instructions) and kernel state in memory (8 loads, 6 stores a sample), the subject of hvcc mode's block
processing item, not the staging. libpd mode is pdlang mode with 2 more instructions (59). H3 does not hold: the
sample loop has no call and no f64 value. The linked process function's calls are off the sample path:
`__aeabi_uldivmod` (twice, a host message's wait), `pdlang_q_unlink` and `pdlang_host_print` (a delivery), and on
the M4 `__truncdfsf2` (`line~`'s message-time `fptrunc` in the dispatch) and newlib's `truncf`, once a tick in the
header (`tabwrite~`'s start offset; FPv4 has no `vrintz`; inside the header's 144 cycles above).

### 29.3 The cause, and the candidate fixes (hand-edited IR, measured)

The gap is the pd modes' `tabwrite~` staging its write in every sample whether it records or not, and the tick's
commit of 64 staged slots. Each candidate below is a hand edit of pdlang mode's `-O2` IR (`var/`), run again
through `opt -O2 -unroll-count=1` (so the pass the edit enables runs, and a loop it shrinks is not unrolled where
the base is not) and `llc -O2` per CPU; the base IR through the same steps is 52 / 56 mca (M7 / M4) against the
object's 51 / 58. The block figure takes the linked object's header, tail and commit cycles and the variant's loop.

| Variant (pdlang mode) | M7 loop instr / mca | M4 loop instr / mca | Commit | Block M7 / M4 (mca) |
|---|---|---|---|---|
| base (the unedited IR, same steps) | 56 / 52 | 55 / 56 | each tick | 7,329 / 8,433 |
| F2: the clock and phase words in a scope of their own | 51 / 47 | 52 / 52 | each tick | 6,689 / 7,921 |
| F3: `tabread~`'s index by `fptoui.sat` | 50 / 48 | 49 / 50 | each tick | 6,817 / 7,665 |
| F1: an idle writer's run (no staging; a clean tick not committed) | 26 / 29 | 27 / 27 | none | 3,969 / 3,793 |
| F1 + F3 | 21 / 27 | 22 / 22 | none | 3,713 / 3,153 |

Against hvcc 0.17.3 on the device (4,021 / 5,770), F1 alone brings pdlang mode level on the M7 (-1%) and 34% below
on the M4; with F3, 8% and 45% below. F1 is the fix that closes the gap; F2 and F3 are smaller and independent.
(Left to `opt -O2`'s unroller, F1 + F3's 21-instruction loop is unrolled 4 times: 13 mca cycles a sample on the
M7, `var/out_unrolled/`; pdlang's build does not unroll today's loop, and whether its mid-end would unroll the
smaller one is not measured.)

- **F1, an idle writer's run** (`lower/eval/tabsig.rs` `tabw_sample`, `lower/abi.rs` the block loop's run and its
  `tabw.end` commit). Within a run no message arrives (a run ends at each due host message, and the queue's
  messages land at the tick start), so a writer idle at the run's start (phase >= its table's length, after the
  tick's command is decoded) stays idle to its end. The run's body is emitted twice, every pd-mode `tabwrite~` idle
  or not, chosen once a run; the idle copy holds no writer code (and loads no `adc~` that feeds only a writer). The
  commit then needs to know which slots hold a staged write: a tick flag the recording copy sets, the commit
  skipped while it is clear and clearing it, and an idle run in a flagged tick (recording started or stopped mid-tick)
  writing -1 over its slots (one `memset` of 4 bytes a sample; not measured, it runs only in such a tick). The
  output is unchanged in every case: an idle writer writes nothing in Pd, and a committed slot of -1 stores
  nothing. Kept semantics: exact (bit-identical), both pd modes.
- **F2, the ctx scalars' own alias scope** (`lower/abi.rs`, the scopes of the ctx ABI's blocks, section 15). Giving
  the staging slots (or the ctx's scalar words) a scope of their own lets LICM keep the clock and the writer's phase
  in registers over the run: 5 asm instructions and 4-5 mca cycles a sample (M7), in every tick, recording or not.
  A recording writer keeps that gain where F1 has none. Exact: metadata only.
- **F3, `tabread~`'s index** (`lower/eval/tabsig.rs` `tabsig_sample_len`, the non-interpolating path). Section 19's
  argument for `tabread4~` holds here: `llvm.fptoui.sat.i32.f32` read as signed, then Pd's `smax 0` / `umin max`,
  gives the index x86's `cvttss2si` and Pd's clamps give for every input (NaN and x < 1: 0; [2^31, 2^32) negative
  as signed: 0; above, -1: 0), so the `vabs`, `vcmp`, `vmrs` and IT block go. Checked against the kernel's form on
  1,531,188 f32 patterns (every special, each power of two's neighbours, a stride over the bit space, random)
  times six table lengths: 0 mismatches (`var/tabread_index_check.txt`). Exact, both pd modes.

What stays after F1 + F3 (21 instructions a sample on the M7): `line~`'s per-sample choice of ramp or target
(`cmp` / `vseleq` on a run-invariant test, 2; loop unswitching would take it), `dac~`'s `+ 0.0` (Pd's sum into a
zeroed buffer: `-0.0` becomes `+0.0`) and two stores, the index's two clamps and load, and the loop. No fix is
made here: the device re-measure comes after F1 (with F2 and F3 if taken) lands.

```sh
# the three modes' objects, IR, llc loops and mca (the image, the pdlang worktree); the device build's into a second dir
ci/container.sh run sh measure.sh <pdlang> $SCRATCH_DIR/m/base <copy of sampletest.pd>
ci/container.sh run python3 loop_census.py --pdlang <pdlang> --out $SCRATCH_DIR/m/lc --receives device --mcpu cortex-m7|cortex-m4 --probe <sampletest.pd>
# hvcc's per-file gcc object; the OwlProgram links (hvcc, hvcc-builtin, the three pdlang modes); the traces
ci/container.sh run sh hvcc_owl_ref.sh <sampletest.pd> $SCRATCH_DIR/m/hv_ds
ci/container.sh run sh hvgcc.sh $SCRATCH_DIR/m/hv_ds/Source <OwlProgram> sampletest $SCRATCH_DIR/m/hvgcc_ds
ci/container.sh run sh owlbuild.sh <OwlProgram copy> <hvcc src copy> <pdlang> <probe dir> sampletest $SCRATCH_DIR/m/ob hvcc pdlang-pdlang pdlang-hvcc pdlang-libpd [hvcc-builtin]
ci/container.sh run sh traces.sh $SCRATCH_DIR/m/ob <out> $SCRATCH_DIR/m/tr
# the IR variants, and the tabread~ index check
ci/container.sh run env OPTFLAGS=-unroll-count=1 sh var_run.sh <variants dir> loops.py $SCRATCH_DIR/var/out1 base alias tabread idle idle_tabread
python3 -I tabread_index_check.py
# the per-block estimates of 29.1 and 29.3
python3 -I blocks.py <linked patches' disassembly> $SCRATCH_DIR/var/out1
```

The scripts named here without a directory (section 27's `measure.sh`, `hvgcc.sh` and `owlbuild.sh`; `traces.sh`,
the IR variants' runner, `loops.py`, `tabread_index_check.py`, `blocks.py`) are this measurement's own, kept outside
this repository. The IR variants were also run without `-unroll-count=1`.

### 29.4 F1 and F3 built: the idle writer's run and `tabread~`'s index (static, the base build -> this change)

F1 and F3 of 29.3 are built in both pd modes (`lower/abi.rs` the block loop, `lower/eval/tabsig.rs`); F2 is not.
The block loop's run header tests each pd-mode `tabwrite~` once (phase < its table's length) and marks the tick in
the slot's word 1 when one records; a picker block (`%i.pick`) enters the recording copy of the body (`%i.body`)
or the idle copy (`%i.body.idle`, no writer code; the writer's input is still evaluated). The run's end commits
only a marked tick, then resets the 64 staged indices to -1 and the mark to 0, so a later idle run in any tick
finds its slots clear and writes nothing (STATE-ABI.md, the block-loop mark). A patch without a pd-mode
`tabwrite~` emits the loop as before. `tabread~`'s index is `llvm.fptoui.sat` in the pd modes; hvcc mode's readers
keep `cvttss2si`'s form, so hvcc mode's IR does not move. Measured with 29's method on the branch's release build
against the base's, the same flags and `sampletest.pd`.

**The loop census** (`loop_census.py --receives device`; IR / asm instructions a sample):

| Mode | M7 base | M7 branch | M4 base | M4 branch |
|---|---|---|---|---|
| hvcc | 73 / 69 | 73 / 69 | 73 / 73 | 73 / 73 |
| libpd | 51 / 59 | 73 / 74 (`i.body:1,i.body.idle:1`) | 51 / 59 | 73 / 74 (two loops) |
| pdlang | 51 / 57 | 73 / 74 (`i.body:1,i.body.idle:1`) | 51 / 57 | 73 / 74 (two loops) |

The census sums every loop it finds headed by an `i.body*` block, so on the branch it adds the two copies, of which
a run executes one: its pd-mode rows are not a per-sample cost. Each copy alone, from the llc assembly
(`static/idle.sh`, `static/loopby.py`; llvm-mca `-iterations=100`, cycles a sample):

| pdlang mode (libpd mode) | M7 loop instr / mca | M4 loop instr / mca | run header (`%blk.hdr` loop) M7 / M4 instr |
|---|---|---|---|
| base: the one loop | 57 (59) / 51.02 | 57 (59) / 58.01 (61.01) | 180 (136) / 202 (154) |
| branch: recording copy | 52 (52) / 51.02 (50.02) | 51 (51) / 51.01 (52.01) | 217 (159) / 238 (178) |
| branch: idle copy | 22 (22) / 27.02 | 23 (23) / 24.01 | (the same header) |

The idle copy is 29.3's F1 + F3 variant on the M7 (22 against 21 instructions, 27 mca) and 2 cycles better on the
M4. The recording copy has F3's gain in instructions (52 / 51 against 57) and on the M4 in cycles (51 against
58); on the M7 its cycles do not move. The header grows by 37 instructions on the M7 (36 on the M4), most of them on
the commit's rare path (the reset's `__aeabi_memset4` call); the per-run additions are about 10: the record test
(`vcmp`, `vmrs`, branch), the mark's load, select and store, and the commit's mark test (load, compare, branch).

**The block estimate** (cycles per block of 128, two ticks; 29.1's linked header, tail and commit cycles, M7 106.02
+ 21.02 + 52.02 per 16 slots, M4 144.01 + 24.01 + 116.01, with the branch's loop; the header's ~10 added
instructions a run are not counted):

| pdlang mode | M7 | M4 |
|---|---|---|
| base (29.1) | 7,201 | 8,689 |
| branch, idle writer (the pedal: no commit) | 2 x (127.04 + 64 x 27.02) = 3,713 | 2 x (168.02 + 64 x 24.01) = 3,409 |
| branch, recording writer (commit every tick) | 2 x (127.04 + 64 x 51.02 + 4 x 52.02) = 7,201 | 2 x (168.02 + 64 x 51.01 + 4 x 116.01) = 7,793 |
| hvcc 0.17.3 on the device | 4,021 | 5,770 |

On the pedal the idle writer's block is estimated 48% below the base on the M7 and 61% below on the M4, and 8% and
41% below hvcc 0.17.3's device figures. **.text** (`pdlang_process` object, `measure.sh`): pdlang mode 3,992 ->
4,136 bytes on the M7 (+144), 4,148 -> 4,320 on the M4 (+172); libpd mode 3,640 -> 3,832 (+192) and 3,788 ->
3,900 (+112); hvcc mode 1,904 / 1,988, unchanged. The device re-measure is not taken.

```sh
# both trees' release builds; the objects, IR, llc loops and mca (the image, the pdlang worktree)
ci/container.sh run sh measure.sh <base pdlang> $SCRATCH_DIR/m/base <copy of sampletest.pd>
ci/container.sh run sh measure.sh <branch pdlang> $SCRATCH_DIR/m/br <copy of sampletest.pd>
# each copy's loop and the run header's size
ci/container.sh run sh idle.sh $SCRATCH_DIR/m/base
ci/container.sh run sh idle.sh $SCRATCH_DIR/m/br
# the census, per CPU, per tree
ci/container.sh run python3 loop_census.py --pdlang <pdlang> --out $SCRATCH_DIR/m/lc_<tree>_<cpu> --receives device --mcpu cortex-m7|cortex-m4 --probe <sampletest.pd>
```

`measure.sh` is 29.3's script; `idle.sh`, which takes the idle copy's loop and llvm-mca output from each build, is
this measurement's. Both are kept outside this repository.

### 29.5 F2 built: the staged writes' own alias scope (static, the base build -> this change)

F2 of 29.3 is built in both pd modes (`lower/abi.rs` `mark_process_aliasing`, `lower/eval/tabsig.rs`). Rather than
moving the ctx's scalar words to a scope of their own (29.3's hand edit, which needs every access to those words
found), the staged writes get one: the code that forms a staged word's address (`tabw_sample`'s two stores,
`tabw_commit`'s two loads) records each access, and the process function's alias pass gives exactly those a scope
`staged`, apart from every block's, the slot's own included. Nothing else that carries a scope reaches a staged word
(the slot's phase and tick are constant words, its points sit past the staged words at a clamped index, the reset's
`memset` is an unscoped call), so the split is sound; it is stated in STATE-ABI.md "Aliasing". LICM then keeps the
sample clock (`ctl_now`) and the writer's phase in registers over a recording run: loaded in the loop's preheader,
stored at its exit. hvcc mode's writer stages nothing; its module gets no scope and its IR does not move. Measured
with 29.4's method on the branch's release build against the base's, `sampletest.pd`.

**The loop census** (`loop_census.py --receives device`; IR / asm instructions a sample, each copy):

| Mode | M7 base | M7 branch | M4 base | M4 branch |
|---|---|---|---|---|
| hvcc | 73 / 69 | 73 / 69 | 73 / 73 | 73 / 73 |
| libpd `i.body` | 48 / 52 | 45 / 48 | 48 / 51 | 45 / 49 |
| libpd `i.body.idle` | 25 / 22 | 25 / 22 | 25 / 23 | 25 / 23 |
| pdlang `i.body` | 48 / 52 | 45 / 47 | 48 / 51 | 45 / 47 |
| pdlang `i.body.idle` | 25 / 22 | 25 / 22 | 25 / 23 | 25 / 23 |

With `--receives all` (every plain receive a live host input) the M7 rows are the same, base and branch: the
queue's delivery code, which carries no scope, runs in the run header, not in the sample loop, so it does not hold
the clock in memory here. The idle copy has no staged store, and its clock already stayed in a register.

**Each copy's llc loop** (`static/idle.sh`; llvm-mca `-iterations=100`, cycles a sample; run header the whole
`%blk.hdr` loop, rare paths included):

| pdlang mode (libpd mode) | M7 loop instr / mca | M4 loop instr / mca | run header M7 / M4 instr |
|---|---|---|---|
| base: recording copy | 51 (52) / 49.02 (50.02) | 51 (51) / 51.01 (52.01) | 224 (162) / 236 (178) |
| branch: recording copy | 47 (48) / 44.02 (45.02) | 47 (49) / 47.01 (49.01) | 249 (168) / 272 (182) |
| base: idle copy | 22 (22) / 27.02 (27.02) | 23 (23) / 24.01 (24.01) | (the same header) |
| branch: idle copy | 22 (22) / 27.02 (27.02) | 23 (23) / 23.01 (24.01) | (the same header) |

The recording copy loses the clock's and the phase's load and store: 4 instructions and 5 mca cycles a sample on the
M7 in pdlang mode (4 / 5 libpd), 4 and 4 on the M4 (2 / 3 libpd), close to 29.3's hand edit (5 / 5 M7, 3 / 4 M4).
What it costs is in the run header: the loads before the loop and the stores after it, and spills around them (the
loop holds two more live values), on every recording run; the header grows by 25 instructions on the M7 and 36 on
the M4 in pdlang mode (6 / 4 libpd), and the per-run part of that is not counted here. With 29.4's block estimate
for a recording writer (commit every tick; M7 106.02 + 21.02 + 52.02 per 16 slots, M4 144.01 + 24.01 + 116.01):
pdlang mode M7 2 x (127.04 + 64 x 49.02 + 4 x 52.02) = 6,945 -> 2 x (127.04 + 64 x 44.02 + 4 x 52.02) = 6,305
(-9%), M4 7,793 -> 7,281 (-7%), the header's added instructions not counted. On the pedal the writer is idle and
the idle copy is unchanged: no gain there. **.text** (`pdlang_process` object, `measure.sh`): pdlang mode 4,424 ->
4,520 bytes on the M7 (+96), 4,620 -> 4,728 on the M4 (+108); libpd mode 4,136 -> 4,144 (+8) and 4,196 -> 4,268
(+72); hvcc mode 1,904 / 1,988, unchanged. Every output is unchanged (metadata only; the release irdiffs, the
tabwrite~ suite rows and plibpd). The device re-measure is not taken.

```sh
# both trees' release builds; the objects, IR, llc loops and mca, and each copy's loop (the image, the pdlang worktree)
ci/container.sh run sh measure.sh <pdlang> $SCRATCH_DIR/static/<tree> <copy of sampletest.pd>
ci/container.sh run sh idle.sh $SCRATCH_DIR/static/<tree>
# the census, per CPU, per tree (census_all.sh: --receives all)
ci/container.sh run sh census.sh <tree> cortex-m7|cortex-m4
```

The scripts (29.4's `measure.sh`, `loops.py`, `idle.sh`, `loopby.py`, and `census.sh` / `census_all.sh`, which run
the loop census with `--receives device` / `--receives all`) are kept outside this repository.

## 30. pdlang mode's signal-frequency `osc~` on hvcc's kernel: what it would give up and gain (rendered and static, M4 and M7)

**Question.** In the pd modes an `osc~` whose frequency inlet takes a signal runs Pd's exact kernel
(`crates/pdlang-codegen/src/lower/eval.rs` `eval_osc_sig`: Pd's 43-bit phase in two words, the step split per
sample, Pd's 2048-point cosine table and lerp, the block-end phase rounding); hvcc mode runs hvcc's
(`__hv_phasor_f` then the `osc~` cosine stage: a 32-bit phase `phase += (int)(in * f2sc)` and a degree-5 odd
polynomial on `|p - 0.5| - 0.25` with two `llvm.fma`). How much fidelity against the default pdlang mode would
pdlang mode lose with hvcc's kernel there, and how many instructions and cycles per sample would it save on the M4
and the M7? The numbers only: the default is unchanged and no flag is added.

**The variant (a measurement build, never committed).** A patch to the base (`osc_hvcc_variant.patch` in this
measurement's evidence, 24 lines in `build.rs` and `eval.rs`): in pdlang mode only (the modes that deviate with
`osc-1word`), every `osc~` with a signal on its inlet 0 is listed in module metadata, and `eval_osc_sig` lowers
those slots with hvcc mode's code (the `oss_` values) instead of Pd's; such a slot also no longer forces the
sample loop into tick runs. The slot keeps its 4 words (only word 0, the phase on the 2^-32-cycle grid, is used;
it starts at 0, cos 0 = 1 in both kernels), and its scale stays the pd slot's `(float)(1/sr) * 2^32` in place of
hvcc's `(float)(2^32/sr)` (at most 1 ulp of the scale apart). A constant or message-driven `osc~` and libpd mode
are unchanged. The repository rule against copying hvcc's approximations into a new kernel (AGENTS.md section 3)
is why it is not built.

IR check on `plc_oscsig.pd` (`adc~ -> osc~ -> dac~`, `-O2 -S -emit-llvm`, the
variant's binary against the base's): libpd and hvcc mode's IR are byte-identical; pdlang mode's `pdlang_process`
is hvcc mode's but for the scale's slot (`%pdphs_conv32` at offset 20, against `%phs_f2sc` at 8) and the alias
metadata's numbering (`ir/procdiff.txt`: every differing line is one of those); its init still computes the unused
pd step words. The base binary's pdlang IR is unchanged (the branch holds no `crates/` diff).

**Method.** Each row rendered at 48 kHz with the base and the variant release builds in pdlang mode, and by vanilla
Pd (libpd): the FascinationMachine I-V rows with `tests/tools/fmpd.py` (`--bin`, `--work`; 2 channels, channel-major
per 64-frame tick: geometry `48000:64:<ticks>`), and the Patch Library rows and probes with
`tests/tools/plibpd.py --only <row>` (the plib events and adc input; `pdlang.ctx.f32` channel-major per 512-frame host
block, `48000:512:94`; `pd.f32` per 64-frame tick, `48000:64:752`, so pdlang's render is re-blocked to 64-frame
blocks before a comparison with Pd's, frames and channels unchanged). Then `tests/tools/inexact/tolerance.py REF CAND
--geom ... --channels 2 --json ...` on base -> variant, libpd -> base and libpd -> variant. The library rows are
every gated Patch Library row whose main patch or abstractions hold an `osc~` fed by a `~` box (a scan of the
patch text). The probes: `plc_oscsig`, and two of `tests/tools/mkprobe.py`'s: a 440 Hz and a 27.5 Hz tone, each a
`sig~` into an `osc~` (`pposc_tone`), and a 50-8,050 Hz sawtooth sweep (`phasor~ 0.25 -> *~ 8000 -> +~ 50`) and a
9 kHz `sig~` tone (`pposc_sweep`). Cost: section 27's device flags (`-O2 -fcompat=<mode> -fmath=host
-fprecision=single --host-receive=Channel-A,...,Channel-Push -Wno-unused-host-receive --target=thumbv7em-none-eabihf
-mcpu=<cpu>`); `loop_census.py --receives device` for IR / asm per sample; section 29's `measure.sh` with
one change (the sample loop is looked for in `pdlang_process` when `pdlang_process_in` has none: a patch with no
`adc~`) for llc's i.body loop and `llvm-mca -iterations=100` (on the M7 `-skip-unsupported-instructions=lack-sched`),
divided by 100 and the loop's unroll (the census's), and the `pdlang_process` + `pdlang_process_in` symbol bytes.

### 30.1 Fidelity

SER is the worst channel's, dB; max abs the largest sample difference; cents the largest pitch error over the
tonal 4096-sample windows (`-`: no tonal window); spectrum the worst 4096-sample magnitude-spectrum window's SER and
the largest loud-band difference (dB). The last two columns are each pdlang build against libpd, so the default's
own distance stands beside the variant's.

| row | variant vs base: SER | max abs | cents | spectrum SER / loud band | base vs libpd | variant vs libpd |
|---|---|---|---|---|---|---|
| FascinationMachineI 1 s | 28.78 | 0.032 | - | 19.57 / 0.09 | inf | 28.78 |
| FascinationMachineII 1 s | 69.63 | 3.8e-4 | - | 69.82 / 0.006 | inf | 69.63 |
| FascinationMachineII 4 s | 69.49 | 3.9e-4 | - | 68.20 / 0.006 | 194.22 | 69.49 |
| FascinationMachineIII 1 s | 66.69 | 3.1e-4 | - | 65.46 / 0.007 | inf | 66.69 |
| FascinationMachineIII 3 s | 8.80 | 0.27 | 7.72 | -1.12 / 3.44 | inf | 8.80 |
| FascinationMachineIV 1 s | 66.93 | 5.6e-4 | - | 64.93 / 0.02 | inf | 66.93 |
| FascinationMachineV 1 s | 67.38 | 5.8e-6 | 7.5e-5 | 67.18 / 0.004 | inf | 67.38 |
| Fascination_I | 28.42 | 0.015 | 1.0e-4 | 24.16 / 0.20 | 175.16 | 28.42 |
| Fascination_II | 66.45 | 2.5e-4 | 0.21 | 66.14 / 0.005 | 150.53 | 66.45 |
| Fascination_III | 66.18 | 2.8e-4 | 0.0056 | 65.22 / 0.01 | 168.87 | 66.18 |
| Fascination_IV | 66.57 | 3.6e-4 | - | 64.41 / 0.004 | inf | 66.57 |
| Fascination_V | 68.51 | 2.3e-5 | 0.011 | 67.39 / 0.005 | inf | 68.51 |
| FmPerc | 66.54 | 5.3e-4 | 3.4e-5 | 66.53 / 0.004 | inf | 66.54 |
| FmDroneDelay | 66.60 | 1.2e-5 | 3.7e-4 | 66.56 / 0.004 | 171.94 | 66.60 |
| FmDronePoly | 65.87 | 5.7e-6 | 0.011 | 65.46 / 0.004 | 171.13 | 65.87 |
| PdSineOscTest | 68.47 | 3.8e-4 | - | 68.34 / 0.006 | 146.96 | 68.47 |
| quadsine | 66.57 | 0.017 | - | 66.47 / 0.005 | 154.05 | 66.57 |
| Jet_Engine | 78.38 | 4.3e-5 | - | 71.14 / 0.0008 | inf | 78.38 |
| ACID_Groovebox | 73.59 | 1.3e-4 | - | 71.53 / 0.004 | inf | 73.59 |
| Kick_Drum | 119.59 | 9.8e-6 | 1.5e-7 | 104.85 / 5e-6 | inf | 119.59 |
| Karl_bird_generator | 66.32 | 3.1e-5 | - | 66.18 / 0.005 | inf | 66.32 |
| Liches_Brew_v1 | 21.59 | 1.10 | - | 16.09 / 0.31 | inf | 21.59 |
| _LICH_VCA_and_LFO_vibratto | 76.72 | 6.6e-4 | 1.6e-7 | 60.00 / 0.005 | inf | 76.72 |
| _Lich_tuplet_trigger_sequencer | 71.81 | 1.3e-4 | - | 71.81 / 0.002 | inf | 71.81 |
| Encrypter | inf | 0 | 0 | inf / 0 | inf | inf |
| plc_oscsig (adc input) | 70.75 | 2.9e-4 | - | 70.70 / 0.003 | inf | 70.75 |
| pposc_tone (440 / 27.5 Hz) | 66.55 | 6.7e-4 | 7.7e-8 / 1.8e-4 | 66.56 / 0.004 | inf | 66.55 |
| pposc_sweep (sweep / 9 kHz) | 66.56 | 6.6e-4 | 1.1e-5 | 66.54 / 0.004 | inf | 66.56 |

The 27.5 Hz channel has no tonal window of 4096 samples; its cents are from 16384-sample windows (`--pitch-win
16384`). On the 440 Hz tone the largest harmonic is -74.1 dB re the fundamental with the variant (-156.2 with the
base) and the largest spur -88.7 dB (-132.5); on the 9 kHz tone the polynomial's harmonics alias, the largest spur
-77.2 dB (-160.0). No row failed to render. 22 of the 28 rows fall from Pd-exact or 147 dB and above to 65.9-78.4
dB, the polynomial's error, with pitch moved by at most 0.21 cents. Kick_Drum stays at 119.6 dB, and Encrypter's
renders are equal although its object differs (neither was looked into). Four renders fall further:
FascinationMachine I (28.8 dB at 1 s under fmpd, 28.4 dB as the library's Fascination_I under plibpd),
FascinationMachine III past 1 s (66.7 dB at 1 s, 8.8 dB and 7.7 cents at 3 s; its FM depth is 0 until 1,000 ms,
`tests/tools/fmpd.py`) and Liches_Brew_v1 (21.6 dB, max abs 1.10). There the waveforms part while the loud-band spectra
stay within 0.2 dB (FM I), 0.3 dB (Liches_Brew_v1) and 3.4 dB (FM III at 3 s); the mechanism was not traced.
Against the pd modes' bar for a deviation (AGENTS.md section 3: >= 90 dB, spectrum and phase very close), 26 of
the 28 rows fall below it.

### 30.2 Cost (device flags; per sample)

asm / IR from the loop census; mca is llc's i.body loop through llvm-mca (it counts every block of the loop once,
the rarely taken ones too); bytes are `pdlang_process` + `pdlang_process_in`. hvcc is hvcc mode from the base binary.

| probe | CPU | asm base / variant / hvcc | IR base / variant / hvcc | mca cycles base / variant / hvcc | bytes base / variant / hvcc |
|---|---|---|---|---|---|
| plc_oscsig | M7 | 42 / 22.75 / 22.75 | 50 / 27 / 27 | 55.51 / 30.50 / 30.50 | 816 / 820 / 820 |
| plc_oscsig | M4 | 44 / 22.75 / 22.75 | 50 / 27 / 27 | 44.01 / 24.75 / 24.75 | 820 / 812 / 812 |
| pposc_tone | M7 | 36.25 / 34.5 / 34.5 | 44 / 38 / 38 | 41.51 / 43.25 / 43.25 | 1,204 / 1,212 / 1,204 |
| pposc_tone | M4 | 38 / 34.5 / 34.5 | 44 / 38 / 38 | 38.25 / 37.75 / 37.75 | 1,224 / 1,180 / 1,176 |
| FmPerc | M7 | 69 / 46.5 / 85 | 76 / 54.5 / 99 | 89.51 / 59.01 / 99.02 | 4,582 / 4,296 / 1,860 |
| FmPerc | M4 | 77 / 51.5 / 88 | 76 / 54.5 / 99 | 78.50 / 54.01 / 94.01 | 4,498 / 3,888 / 2,012 |
| FmDronePoly | M7 | 506 / 405 / 348 | 398 / 310 / 339 | 529.02 / 420.02 / 380.02 | 8,746 / 8,260 / 3,268 |
| FmDronePoly | M4 | 566 / 402 / 384 | 398 / 310 / 339 | 568.01 / 416.01 / 994.01 | 7,398 / 6,604 / 3,596 |
| Fascination_I | M7 | 414 / 341 / 400 | 298 / 246 / 366 | 417.02 / 367.02 / 606.02 | 14,812 / 14,196 / 9,876 |
| Fascination_I | M4 | 417 / 344 / 416 | 298 / 246 / 366 | 417.01 / 347.01 / 1,223.01 | 15,226 / 14,740 / 11,012 |

On one adc-driven `osc~` (plc_oscsig) the variant is hvcc mode's loop: 46% fewer asm and 45% fewer mca cycles per
sample on the M7 (48% and 44% on the M4). On the FM rows it saves 18-33% of the asm per sample and 12-34% of the mca
cycles (FmPerc 34% on the M7, FmDronePoly 21%, Fascination_I 12%) and 3-14% of the process bytes; FmPerc keeps
its tick runs (its other `osc~` is not signal-driven, so its slot stays Pd's). On `pposc_tone`'s constant
`sig~` inputs the base's step computation is loop-invariant (IR 44 against 38 for two oscillators), so the variant
saves 1.75-3.5 asm and mca puts it 1.74 cycles above the base on the M7. The FM rows' hvcc-mode mca figures are not
comparable with the pd modes': their loops are not unrolled, hold calls (`bl`: 8 in Fascination_I's M4 loop) whose
callees mca does not see, and FmDronePoly's and Fascination_I's come out 2.0-2.6 times the M7's on the M4. Fascination_I's census asm map is
`mismatch(llc=3,own=7)` in both pd builds (its asm column counts llc's loop, section 14.1). The loop census
supersedes 14.2's `osc~ signal freq` row (an older build): pdlang and libpd mode 50/42 on the M7 and 50/44 on the
M4 (IR/asm), hvcc mode 27/22.75 on both.

**Conclusion.** hvcc's kernel would take pdlang mode's signal-frequency `osc~` from Pd's exact output (inf to 147
dB SER against libpd on these rows) to 65.9-78.4 dB on 22 of the 28 rows measured, with at most 0.21 cents of
pitch error there, harmonics and spurs at -74 to -89 dB re a tone's fundamental, and four renders that part (FM I
28.4-28.8 dB; FM III 8.8 dB and 7.7 cents at 3 s; Liches_Brew_v1 21.6 dB). It would save about 19-21 asm and 19-25
mca cycles per sample per adc-driven `osc~`, 12-34% of an FM row's loop cycles and 3-14% of its process bytes. Whether that trade suits
pdlang mode is an open decision.

```sh
# the variant: a detached worktree of the base, the patch applied, both release builds (own target dirs)
git worktree add --detach $SCRATCH_DIR/var <base> && git -C $SCRATCH_DIR/var apply osc_hvcc_variant.patch
CARGO_TARGET_DIR=$SCRATCH_DIR/t_var ci/container.sh run cargo build --release     # from $SCRATCH_DIR/var
# renders: FascinationMachine rows, library rows, probes (each binary)
ci/container.sh run python3 tests/tools/fmpd.py --bin <pdlang> --mode pdlang --work $SCRATCH_DIR/fm_<b> --json ...
ci/container.sh run python3 tests/tools/plibpd.py --mode pdlang --bin <pdlang> --work $SCRATCH_DIR/pl_<b> --only FmPerc ...
ci/container.sh run python3 tests/tools/plibpd.py --rows <probe rows> --mode pdlang --bin <pdlang> --work $SCRATCH_DIR/pl_<b>
# tolerance: base vs variant, libpd vs each
sh tol_fm.sh <worktree> $SCRATCH_DIR <out>; python3 tol_plib.py <worktree> $SCRATCH_DIR/pl_base $SCRATCH_DIR/pl_var $SCRATCH_DIR/b64 <out>/tol <row>...
# cost: census and mca (in the image), then the table
ci/container.sh run sh run_census.sh $SCRATCH_DIR
ci/container.sh run sh run_mca.sh <dir with measure_osc.sh, loops.py, p/> <pdlang> <out>
python3 tol_summary.py <out>/tol; python3 cost_table.py <out>
```

The variant patch (`osc_hvcc_variant.patch`, hvcc's `osc~` kernel in pdlang mode's signal-frequency `osc~`) and the
scripts (`tol_fm.sh`, `tol_plib.py`, `tol_summary.py`, `run_census.sh`, `run_mca.sh` with `measure_osc.sh` and
`loops.py`, `cost_table.py`) are this measurement's own, kept outside this repository, with its probes and their
specs.

## 31. complexoscV2 and FmDronePoly slower in pdlang mode than in hvcc mode on the Lich3 (static, M7 and M4)

A Lich3 run of 2026-12-07 (cycles per block) has complexoscV2
(`complexoscV2/buchla_sweep_u.pd`, abstractions `fold_circuit.pd` and `volup.pd`) at 11,929 in pdlang mode against
9,460 in hvcc mode (+26%, a gap of 2,469), and FmDronePoly (`FmDronePoly/Fmdronepoly.pd`) at 19,694 against 13,497
(+46%, 6,197). The question: which objects and which code make the gap, and which fixes would close it while pdlang
mode keeps its semantics. No fix is built here.

**Which CPU, which block.** OwlProgram's README lists the Lich under OWL2 (Cortex-M4, 144 KB), but the measured
Lich3 refused builds over 80 KB, OWL3's limit (`PLATFORM=OWL3`, STM32H7, Cortex-M7, FPv5-D16 with double precision).
The M4 code cannot give the device's order: hvcc mode's complexoscV2 loop on the M4 calls `fminf` 12, `fmaxf` 9
and `floorf` once per sample (FPv4 has no `vminnm` / `vmaxnm`, and hvcc mode's `clip~` minnum carries no `nnan`),
where pdlang mode's makes no call; on the M7 neither does. So the M7 figures lead and the M4's are given beside them.
The block size is not reported; Desktop Sampler fixes it: on the Genius (M7, 128 frames) section 29's build ran 7,381
cycles a block and on the Lich3 2,087. With one per-sample cost s and one per-block cost F on both devices,
`128 s + F = 7,381` and `N s + F = 2,087` give s = 55.1 and F = 322 for N = 32, and a negative F for N = 64. So a
Lich3 block is taken as 32 frames: half a 64-sample tick, one run of the pd modes' block loop a block, a tick end
every other block. (On the Lich3 run's build section 29.4's idle-writer model gives 127 + 32 x 27.02 = 992 for the device's
1,166.)

**Method.** The patches built as OwlProgram's `pdlang.mk` builds them (section 27's flags: `-O2 -fcompat=<mode>
-fmath=host -fprecision=single --host-receive=Channel-A,...,Channel-Push --target=thumbv7em-none-eabihf
-mcpu=<cpu>`), with the base's release build and with section 30's signal-frequency `osc~` variant (hvcc's kernel
for such an `osc~` in pdlang mode; a measurement build in a detached worktree, never committed). Per build: the loop
census (`loop_census.py --receives device`, section 14.1; each run copy apart); llc's sample loop through
llvm-mca (`-iterations=100`, section 30's `measure_osc.sh`; it counts every block of the loop once); and the paths
outside the loop, each a list of llc's machine blocks by IR block name fed to llvm-mca as straight-line code
(`pathmca.py`, `blocks.sh`): per call (`entry`, the preheader, `i.end`), per run with no message due (pd modes:
`blk.hdr`, `q.done`, `blk.hjoin`, the run copy's preheader and loop exit, `tr.end` or `pdln.end`,
`i.check.backedge`), per tick end (`tr.flush`), and hvcc mode's sample with no message due (`i.body`, `q.done`, the
idle `tabwrite~` test: the census's every-iteration blocks). A block of 32 is one call, one run, half a flush and 32
samples (`model.py`). The host messages are outside that model: OwlProgram's wrapper (`PdlangPatch::processAudio`,
`e4d9ccd`) sends every mapped parameter, Channel-A to E, before each block (`pdlang_send` queues it; the next run's
header delivers it), in both modes alike; their static bound is the delivery's per-target code with every block
once (`msg`) and `pdlang_send` + `pdlang_q_push` + `pdlang_q_ins` with every block once (`send`), an upper bound
per message. Each object's own cost comes from single-object probes driven as the patches drive them (`gen_pg.py`:
`adc~` into a signal inlet, a live `r Channel-A` into a control inlet, the patches' arguments), and the sample
loop's IR by object from the value names (`irclass.py`).

### 31.1 What the patches hold

complexoscV2's signal path: one `+~` (a control `mtof` plus a message-driven `osc~` times a depth) drives one
`osc~`, three `phasor~` and, through one of them, `tabread4~` of a 2,051-point table, all on that one frequency
signal; then `*~` / `+~` / `-~` arithmetic, 12 `clip~` (9 in `fold_circuit`), `hip~ 30`, `lop~ 2000`, `dac~`. Its
`tabwrite~` (started only by an unconnected toggle's `metro`) is removed in the pd modes and kept idle in hvcc
mode. `hip~ 30` has coef < 1, so the pd modes run the `i.body.hip` copy (section 27.3). FmDronePoly: four voices of
two `osc~` each (four with a signal frequency, four message-driven), five `line~`, two `vd~` on one `delwrite~`,
`*~` / `+~`.

**The loop census** (IR / asm a sample; hvcc mode every iteration in brackets; complexoscV2's pd rows the hip copy,
`i.body` in braces; its map is `mismatch(llc=4,own=7)`, so its asm counts llc's loop: pdlang's own `-S` loops,
counted by back edge (`ownloops.py`), are 247 (hip) and 238 on the M7 and 371 and 345 on the M4):

| Build | complexoscV2 M7 | complexoscV2 M4 | FmDronePoly M7 | FmDronePoly M4 |
|---|---|---|---|---|
| pdlang | 218 / 242 {213 / 239} | 242 / 371 {237 / 348} | 398 / 506 | 398 / 566 |
| pdlang, osc variant | 196 / 218 {191 / 223} | 220 / 327 {215 / 315} | 310 / 405 | 310 / 402 |
| libpd | 242 / 308 {237 / 285} | 242 / 356 {237 / 345} | 408 / 497 | 408 / 615 |
| hvcc | 219 / 230 (198 / 208) | 219 / 291 (198 / 268), 22 calls | 339 / 348 (331 / 336) | 339 / 384 (331 / 370), 6 calls |

**.text** (bytes; `pdlang_process` + `pdlang_process_in` in brackets): complexoscV2 pdlang 31,584 (5,012) on the M7
and 33,156 (6,188) on the M4, the variant 31,392 (4,824) / 33,068 (6,100), libpd 31,760 (5,264) / 32,732 (5,984),
hvcc 4,464 (2,760) / 4,820 (3,012); 25,368 bytes of the pd modes' are `pdlang_init_blocks` (the `sinesum` /
`normalize` of the table at load), outside the block. FmDronePoly pdlang 16,360 (8,746) / 15,908 (7,398), the
variant 15,872 (8,260) / 15,112 (6,604), libpd 14,552 (8,086) / 14,276 (7,064), hvcc 11,688 (3,268) / 12,592 (3,596).

### 31.2 The block (M7, llvm-mca cycles)

| Path | complexoscV2 pdlang | variant | hvcc | FmDronePoly pdlang | variant | hvcc |
|---|---|---|---|---|---|---|
| a sample (pd: llc's loop; hvcc: its every-iteration path) | 308.02 | 278.02 | 249.02 | 529.02 | 420.02 | 372.02 |
| a call | 43.02 | 50.00 | 35.00 | 44.00 | 43.00 | 32.00 |
| a run (header and tail, no message) | 75.02 | 72.02 | - | 463.02 | 449.02 | - |
| a tick end (the flush) | 29.02 | 24.02 | - | 71.02 | 33.02 | - |
| block of 32: the model | 9,989 | 9,031 | 8,004 | 17,471 | 13,949 | 11,937 |
| messages: delivery bound (every target once) | 840 | 842 | 644 | 7,866 | 7,870 | 6,737 |
| messages: `send` bound, per message | 423 | 423 | 405 | 664 | 664 | 404 |
| device (Lich3, 2026-12-07) | 11,929 | - | 9,460 | 19,694 | - | 13,497 |

The model leaves 1,940 cycles of pdlang mode's complexoscV2 block and 1,456 of hvcc mode's to the five messages and
the wrapper (FmDronePoly: 2,223 and 1,560), within each mode's message bounds. FmDronePoly's bounds are far above one
delivery of five parameters: its delivery code holds the voice allocation (`poly`, `notein`) and its `pdlang_send` the
symbol lookup of a receiver that takes symbols (377 IR instructions, of which a float message runs about 30), both
on paths a parameter does not take. At 128 frames (two runs, two flushes) the model's gaps are 7,768 and 21,176.

**The cause tables** (cycles per block of 32, M7; the rows sum to the model, the last row to the device):

| complexoscV2 cause | Measure | Cycles | Share of 2,469 | Fix that keeps the semantics |
|---|---|---|---|---|
| exact signal-frequency `osc~` | pdlang 308.02 -> variant 278.02 a sample | 960 | 39% | the phase in double precision on the M7 (fixes.md FX1) |
| the rest of the sample loop | variant 278.02 against hvcc 249.02 a sample | 928 | 38% | FX1 for the three `phasor~`; none for `tabread4~` |
| run header, tail, half a flush, call | 132.5 against 35.0 | 98 | 4% | none needed |
| the messages | delivery bound +196, `send` bound +18 a message | <= 286 | <= 12% | none needed |
| left unexplained | device gap less the rows above | >= 197 | >= 8% | - |

| FmDronePoly cause | Measure | Cycles | Share of 6,197 | Fix that keeps the semantics |
|---|---|---|---|---|
| exact signal-frequency `osc~` (four) | pdlang 529.02 -> variant 420.02 a sample | 3,488 | 56% | FX1 |
| the rest of the sample loop | variant 420.02 against hvcc 372.02 a sample | 1,536 | 25% | none for `vd~`; FX1 for the message-driven `osc~` |
| run header and tail (five `line~`' run state), half a flush, call | 542.5 against 32.0 | 511 | 8% | FX2 (an idle `line~`'s run) |
| the messages and the wrapper | device gap less the rows above | 662 | 11% | within the bounds; not traced |

**The rest of the sample loop, by object** (IR a sample, M7; pdlang base / osc variant / hvcc, `irclass.py`;
hvcc's osc~ polynomial pieces are shared by its eight `osc~`):

| Object class | complexoscV2 | FmDronePoly |
|---|---|---|
| `phasor~` (pd: Pd's 43-bit phase and the step from the signal) | 43 / 43 / 23 | - |
| `osc~` with a signal frequency: the step split (pd) or hvcc's kernel | 19 / 16 / 28 (both `osc~`) | 80 / 68 / 108 (all eight) |
| `osc~`: Pd's cosine-table phase and read / hvcc's message-driven phase | 38 / 19 / 9 | 152 / 76 / 36 |
| `tabread4~` | 32 / 32 / 12 | - |
| `vd~` / `delwrite~` | - | 101 / 101 / 47 |
| `line~` | - | 20 / 20 / 50 |
| ctx loads (hvcc mode loads parameters and state every sample) | 0 / 0 / 32 | 0 / 0 / 59 |
| `clip~`, `hip~`, `lop~`, arithmetic, `dac~`, loop, clock, idle `tabwrite~` | 86 / 86 / 94 | 45 / 45 / 31 |
| total | 218 / 196 / 198 | 398 / 310 / 331 |

In IR the variant's loops are hvcc mode's size or smaller (196 against 198, 310 against 331): hvcc mode reloads its
parameters and states each sample, where the pd modes keep them in registers over a run. The cycles differ by
the kind of code: Pd's phase is an integer chain carried from sample to sample (the step's split into two words,
the carry, the round to Pd's 2^-32 grid), its table reads add an index, a fraction and two loads each, and `vd~`'s
Pd algorithm (section 27.2) holds the delay's clamps, the 4-point window's wrap and four loads per sample. The
single-object probes (`probes/pg_table.txt`, `pg_table.py`; asm a sample, M7, pdlang / hvcc, the probe's
`adc~ -> dac~` 5.75 included, hvcc's message probes 8 more for its per-sample queue test; mca cycles a sample in
brackets): signal `phasor~` 35.75 / 12.75 (46.8 / 13.0), signal `osc~` 42 / 22.75 (55.5 / 30.5), message `osc~`
18.5 / 33, `tabread4~` 37.5 / 40.5 (59.0 / 49.0), `vd~` 75 / 45.5 (93.4 / 49.4), message `line~` 10.75 / 27,
`clip~` 7.75 / 7.75, `hip~ 30` 7.88 / 9, `lop~` 6.88 / 7.75. They do not add up to a patch's loop: complexoscV2's four
signal kernels share the one frequency signal's step.

On the M4 the pd modes' `clip~` lowers to compare and select (FPv4 has no `vminnm`), 34 selects a sample against
10 on the M7, which is most of the M4's 371 against 242 asm; hvcc mode calls libm there instead (22 calls), whose
cost the census does not count, and llvm-mca's M4 model gives its loop 2,436 cycles for 268 instructions, so no M4
cycle gap is given.

### 31.3 The fixes, ranked

1. **FX1, Pd's phase in double precision on a double-precision FPU** (the pd modes' `osc~` and `phasor~`, every
   frequency inlet, on `-mcpu=cortex-m7`). Pd computes the phase in `double` (`d_osc.c`: `dphase += *in * conv`,
   the table index and fraction from the double's words); the pd modes emulate that in 32-bit words for every
   target. On the M7 the FPU has the double add, so Pd's own sequence is a few instructions: written out by hand,
   9 a sample for `phasor~` and 16 for `osc~`, llvm-mca 26 and 38 cycles alone (latency-bound), against
   the probes' 30 and 36 instructions and 46.8 and 55.5 cycles. Bit-identical to Pd and to today's emulation.
   Estimated gain: up to the variant's 960 (complexoscV2) and 3,488 (FmDronePoly) a block, plus part of
   complexoscV2's 928 for its three `phasor~`; 56% to 76% of each gap. The M4 keeps the emulation.
   Built for the signal-frequency inlets and measured in section 32: 2,883 (complexoscV2) and 2,598 (FmDronePoly)
   cycles a block of 32 on the M7.
2. **FX2, an idle `line~`'s run** (FmDronePoly: the run header's 283 instructions, 48 a `line~`, its run state
   whether it ramps or not). Estimated gain: up to about 390 cycles a block of 32 (the run's 463 less complexoscV2's
   75), 6% of the gap; less at bigger blocks. Exact. Built and measured in section 33: 566 cycles a block of 32 on
   the M7 with every `line~` idle (the run 276, the sample loop 9 a sample), 317 with every `line~` ramping.
3. **No exact fix found**: `vd~` (Pd's algorithm, section 27.2; +54 IR a sample for two), `tabread4~` (Pd's 4-point
   form, +20 IR) and the message path (both modes queue and deliver the same five messages).

**Conclusion.** On the M7 the static model explains 80% of complexoscV2's gap and 89% of FmDronePoly's, the rest
within the message bounds. Both gaps are the sample loop: the exact signal-frequency `osc~` (39% and 56%), Pd's
`phasor~` phase, Pd's table reads and `vd~`; the block-level cost is 4% and 8%. FX1 would keep pdlang mode exact
and recover most of the `osc~` and `phasor~` share on the OWL3. The device re-measure, and the device's block size,
are left for the next device run.

```sh
# the variant: a detached worktree of the base, section 30's patch applied; both release builds (own target dirs)
git worktree add --detach $SCRATCH_DIR/var <base> && git -C $SCRATCH_DIR/var apply osc_hvcc_variant.patch
CARGO_TARGET_DIR=$SCRATCH_DIR/t_var ci/container.sh run cargo build --release     # from $SCRATCH_DIR/var
# census (base, variant; M7, M4; three modes) and the single-object probes
ci/container.sh run sh run_census.sh $SCRATCH_DIR
python3 -I gen_pg.py <pdlang worktree> $SCRATCH_DIR/pg; ci/container.sh run sh run_pg.sh $SCRATCH_DIR
# objects, IR, llc loops and mca; the block paths; the model; the IR by object
ci/container.sh run sh measure_osc.sh <pdlang> $SCRATCH_DIR/mca/<base|var> <buchla_sweep_u.pd> <Fmdronepoly.pd>
ci/container.sh run sh blocks.sh $SCRATCH_DIR/mca/<base|var> $SCRATCH_DIR/blk_<base|var>
python3 -I model.py <base mca log> <variant mca log> <base block log> <variant block log> 32 64 128
sh cls_table.sh $SCRATCH_DIR <out>
# pdlang's own loops, by back edge; the hand-written double-precision kernels
python3 ownloops.py <census work>/pdlang/buchla_sweep_u/x.s pdlang_process
ci/container.sh run /opt/llvm/bin/llvm-mca -mtriple=thumbv7em-none-eabihf -mcpu=cortex-m7 -iterations=100 pd_osc_f64.s
```

The variant patch is section 30's; the scripts (`run_census.sh`, `gen_pg.py` and `run_pg.sh` for the single-object
probes, `measure_osc.sh`, `blocks.sh` for the block paths, `model.py`, `cls_table.sh`, `ownloops.py`) and the
hand-written double-precision kernels (`pd_osc_f64.s` and its `phasor~` twin) are this measurement's own, kept
outside this repository.

## 32. The pd modes' signal-frequency `osc~` / `phasor~` phase with Pd's double add on the Cortex-M7 (static, the base build -> this change, M7 and M4)

**What changed.** On a target whose FPU adds in double precision (`compile::has_double_fpu`: `-mcpu=cortex-m7` only;
set per compile by `compile::with_double_fpu` at both driver sites, read by the lowering, `false` outside one), the
pd modes' exact `osc~` and `phasor~` of a signal frequency step their phase with Pd's own double add (`d_osc.c`
`dphase += *in * conv`, the product a float): `kernels::pd_phase_add_f64` builds the double from two 32-bit words
in a binade whose ULP is the phase's grid unit, adds the f32 step extended, and returns the sum's words. `phasor~`'s
double is `1.5 * 2^52 + phase` (Pd's `dphase` times 2^32; the sum's low word is the next phase), `osc~`'s
`1.5 * 2^41 + (word 0 * 2^11 + word 1) * 2^-11` (Pd's table-unit `dphase` times 2^21, grid 2^-43 cycles; the sum's
low 43 mantissa bits are the next two words, `kernels::pd_osc_step_f64`). That replaces the 32-bit split of the step
(`pd_osc_split_sig`, its carry; `phasor~`'s `pd_step` with its parity fix). The state layout (`PD_OSC_WORDS`, the
`phasor~` word) is unchanged: the words stay the loop-carried values, so every other reader (the phase messages, the
region code, the queue) is untouched. The output, Pd's tick-end rounding (`pd_osc_tick_round`) and the
message-driven and constant forms (an integer add of a step rounded at message time, already one or two adds a
sample) keep their integer code. Native, wasm32 and the Cortex-M4 build exactly as before.

**Same output and state.** The two forms are bit for bit alike while a sample's step stays below 255 cycles in
magnitude (`osc~`; 2^19 for `phasor~`): the double's binade then holds the sum, and its round-to-nearest-even is the
emulation's rint with the phase's parity. Pd's own `dphase` leaves its binade once a tick's steps pass 256 cycles,
so no audio frequency gets near. `lower/abi/phasedbl_tests.rs` builds both forms on the JIT (the query forced each
way) and compares the output and every byte of the ctx after every host call: a signal sweep (440, -300, 0, 1e-3,
-2.5e-5, 1e-30, 24000 = sr/2, 24000.5, -50000, 1e6, -2e6 Hz, ...) at 48 and 44.1 kHz, both pd modes, the sample
loop's tick runs and the block loop, host calls of 1, 32, 64 and 100 frames and mid-tick splits, phase messages
inside a run, and message-driven frequencies with the phase set mid-run; the double form's `osc~` is also Pd's
(`pdosc_tests::pd_osc_ref_phase`). A measurement build with the query true on every target (never committed) passes
`plibpd-gate` (`plibpd moved (libpd): 0 row(s) changed`, `plibpd moved (pdlang): 0 row(s) changed`) and `fmpd-gate`
(`fmpd moved (libpd|pdlang): 0 row(s) changed`, 0 failures).

**The loop census** (IR / asm a sample, base -> this change; complexoscV2's pd rows the `i.body.hip` copy, `i.body`
in braces; hvcc mode does not move):

| Build | complexoscV2 M7 | complexoscV2 M4 | FmDronePoly M7 | FmDronePoly M4 |
|---|---|---|---|---|
| pdlang | 218 / 242 {213 / 239} -> 195 / 181 {190 / 180} | 242 / 371, unchanged | 398 / 506 -> 366 / 429 | 398 / 566, unchanged |
| libpd | 242 / 308 {237 / 285} -> 219 / 227 {214 / 226} | 242 / 356, unchanged | 408 / 497 -> 376 / 430 | 408 / 615, unchanged |
| hvcc | 219 / 230 | 219 / 291 | 339 / 348 | 339 / 384 |

The M7 sample loop (llc's, `measure_osc.sh`) holds `vadd.f64` where it held none: complexoscV2 four (its one signal
`osc~` and three signal `phasor~`, one `vcvt.f64.f32` of their shared step), FmDronePoly four (its four signal `osc~`,
four `vcvt.f64.f32`), in both pd modes. Each `osc~` keeps about seven integer instructions and two `vmov` a sample
to rebuild the double from its words and take them back.

**The block** (M7, llvm-mca cycles, section 31's model at N = 32; base -> this change):

| Path | complexoscV2 pdlang | libpd | hvcc | FmDronePoly pdlang | libpd | hvcc |
|---|---|---|---|---|---|---|
| a sample (pd: llc's loop) | 308.02 -> 218.02 | 399.02 -> 293.02 | 249.02 | 529.02 -> 447.02 | 523.02 -> 439.02 | 372.02 |
| a call | 43.02 -> 46.02 | | 35.00 | 44.00 -> 48.00 | | 32.00 |
| a run (header and tail, no message) | 75.02 -> 69.02 | | - | 463.02 -> 484.02 | | - |
| a tick end (the flush) | 29.02 -> 29.02 | | - | 71.02 -> 72.02 | | - |
| block of 32: the model | 9,989 -> 7,106 | | 8,004 | 17,471 -> 14,873 | | 11,937 |
| gap to hvcc mode at 32 | +1,986 -> -898 | | | +5,535 -> +2,936 | | |
| block of 64 / 128 | 19,860 / 39,678 -> 14,097 / 28,149 | | 15,972 / 31,910 | 34,435 / 68,827 -> 29,213 / 58,379 | | 23,841 / 47,651 |

So pdlang mode's complexoscV2 block of 32 drops by 2,883 cycles (29%), below hvcc mode's by the model (the three
`phasor~` gained with the `osc~`; section 31's estimate of 960 was the `osc~` alone), and FmDronePoly's by 2,598
(15%), 47% of section 31's modelled gap (the hvcc-kernel variant gave 3,522; Pd's double sequence keeps the table
read and the words' round trip). `.text` on the M7: complexoscV2 pdlang 31,584 (`pdlang_process` 5,012) -> 31,088
(4,516), libpd 31,760 (5,264) -> 31,128 (4,632); FmDronePoly pdlang 16,360 (8,746) -> 15,920 (8,308), libpd 14,552
(8,086) -> 14,336 (7,868). On the M4 every figure is the base's (census, loop and block mca, `.text`), and a release
irdiff in each mode reads `differing=0` for every row holding an `osc~` or `phasor~`.

**What is left.** The double is rebuilt from the slot's words each sample; a double kept in a register over a run
(loaded at the run's start, stored back as words at its end, the tick-end rounding then the double's own add of
`1.5 * 2^63 - 1.5 * 2^52`) would drop the round trip, about nine instructions an `osc~` sample, but needs a run start
and run end per slot in every loop shape of `abi::emit_block_loop` (both loops, the body copies). The message-driven
`osc~` (FmDronePoly's four) keep their integer step, already five integer instructions a sample (the low bits' add, the carry, the add). FmDronePoly's run grew by
21 cycles (register pressure in the run header). The device re-measure is left for the next device run.

```sh
# the base and branch release builds (own target dirs), copied; the measurement build: the query true everywhere
CARGO_TARGET_DIR=$SCRATCH_DIR/base_target ci/container.sh run cargo build --release   # from a worktree of the base
cp $SCRATCH_DIR/base_target/release/pdlang $SCRATCH_DIR/pdlang_base; cp <branch release> $SCRATCH_DIR/pdlang_var
git -C $SCRATCH_DIR/wt-meas apply meas.diff
CARGO_TARGET_DIR=$SCRATCH_DIR/t_wt-meas bash ci/gate.sh plibpd-gate; ... fmpd-gate       # from $SCRATCH_DIR/wt-meas
# section 31's scripts on both builds: census, loops and mca, block paths, the model
ci/container.sh run sh lich_all.sh $SCRATCH_DIR
ci/container.sh run bash tests/tools/irdiff_mode.sh <mode> $SCRATCH_DIR/pdlang_base $SCRATCH_DIR/pdlang_var \
  $SCRATCH_DIR/ird_<mode> --sel 'osc~|phasor~'
```

`meas.diff` (the measurement build's change, the double-FPU query true on every target) and `lich_all.sh` (section
31's scripts run on both builds) are kept outside this repository.

## 33. The pd modes' idle `line~` in the block loop's run: no run state (static, the base build -> this change, M7 and M4)

**What changed.** A pd-mode `line~` stepped in the block loop's runs (section 25; the queue's and the static
schedule's) computed its whole run state in every run's header: the retarget's `biginc` (an fdiv), the tick-start
step's selects and three cell stores, and at the run's end its tick-end step and three more stores, whether it ramped
or not. A run is idle when no ticks are left once its tick start has consumed a pending retarget (a retarget pending
at a tick start always leaves ticks, and no delivery reaches a run's samples). Then every sample outputs `target`,
`biginc`, `inc` and the retarget keep their values, `value` becomes `target` where the run starts a tick, the tick-end
step changes nothing, and `f` is dead (a tick start with ticks left sets `f = value` before any read; within a tick
only a ramping run reads it, and pdlang mode's mid-tick ramp sets it when it starts the ramp). So the run start
(`rt::emit_pd_line_run_start`) loads `ticksleft`, the retarget and `target`, tests for ticks left and branches: a
ramping run takes `<line>.ramp` (the `biginc` and the tick-start step, as before), an idle one `<line>.idle` (a select
and a store of `value`); the run end (`rt::emit_pd_line_run_end`) writes the cells behind the same test (`<line>.w`).
Each `line~` branches on its own (no body copy: the sample loop is one body, as before, and nothing multiplies with
the `hip~` and `tabwrite~` copies). Every output sample and every cell a later run reads are as before.
`lower/abi/lnidle_tests.rs` renders, on the JIT in both pd modes, the queue's host `line~` (ramps whose `biginc` steps
miss their target, then idle; a ramp at a tick start retargeted mid-tick inside a run; jumps mid-tick and into a
ramp) beside a `del`-driven `line~` that idles while the other ramps, and the static schedule's two `line~`s ramping
and idling in turn, over host calls of 1, 32, 64, 100 and mixed frames: each channel is the model's (`PdLine`) bit
for bit. The test fails on a mutant whose idle tick start leaves `value` as it is.

**An idle `line~`'s run state** (FmDronePoly, the M7's `-O2` IR of the first queue `line~`): the test

```llvm
  %qpdln_irt = load i32, ptr %sunkaddr1431          ; the retarget
  %qpdln_iret = and i1 %39, %qpdln_irnz              ; consumed where the run starts a tick (%39: blk.low == 0)
  %qpdln_itl0 = load i32, ptr %splitgep718           ; ticksleft
  %qpdln_itl1 = select i1 %qpdln_iret, i32 %qpdln_irt, i32 %qpdln_itl0
  %qpdln_ihas.not = icmp eq i32 %qpdln_itl1, 0
  %qpdln_itg = load float, ptr %sunkaddr1432         ; target
  %qpdln_iv0 = load float, ptr %sunkaddr1433         ; value
  br i1 %qpdln_ihas.not, label %qpdln.idle, label %qpdln.ramp
qpdln.idle:
  %qpdln_iv = select i1 %44, float %qpdln_itg, float %qpdln_iv0
  store float %qpdln_iv, ptr %sunkaddr1438
  br label %qpdln.join
```

and llc's idle block of the second queue `line~` (`qpdln.idle51`) on the M7 is seven instructions (a `cmp`, a `vseleq.f32`, a `vstr` of `value`, two moves and
two spills); the test is about 15 before it, and the run end's `cbz` past the line's write-back (`pdln<k>e.wj`). The
ramping path keeps the old state, with the `vdiv.f32`, about 30 instructions a `line~`.

**The loop census** (IR / asm a sample, base -> this change; hvcc mode and complexoscV2, which holds no `line~`, do not
move): FmDronePoly M7 pdlang 366 / 429 -> 366 / 427, libpd 376 / 430 -> 376 / 428; M4 pdlang 398 / 566 -> 398 / 558,
libpd 408 / 615 -> 408 / 619.

**The block** (FmDronePoly pdlang mode, llvm-mca cycles, section 31's model; the run with every `line~` idle, and in
brackets with every `line~` ramping, `blocks.sh`'s `run` and `runramp`; base -> this change):

| Path | M7 | M4 |
|---|---|---|
| a sample (llc's loop) | 447.02 -> 438.02 (425 -> 427 instructions) | 568.01 -> 564.01 (566 -> 563) |
| a call | 48.00 -> 48.00 | 60.01 -> 57.01 |
| a run (header and tail, no message) | 480.02 -> 204.02 [453.02] | 620.01 -> 302.01 [553.01] |
| a tick end (the flush) | 72.02 -> 69.02 | 106.01 -> 106.01 |
| block of 32: the model | 14,869 -> 14,303 [14,552] | 18,909 -> 18,460 [18,711] |
| block of 64 | 29,209 -> 28,354 [28,603] | 37,139 -> 36,562 [36,813] |
| block of 128 | 58,371 -> 56,661 [57,159] | 74,217 -> 73,066 [73,568] |
| gap to hvcc mode at 32 | +2,932 -> +2,366 (hvcc 11,937) | -12,487 -> -12,936 (hvcc 31,396) |

So with every `line~` idle a block of 32 drops by 566 cycles on the M7 (3.8%; the run 276, the sample loop 9 a
sample, the flush 3), 19% of FmDronePoly's gap to hvcc mode, above section 31's estimate of 390 (the sample loop also
moved); with every `line~` ramping by 317 (the run 27 cycles cheaper even then). On the M4 449 and 198. The run's
saving is per run, so a smaller share at bigger blocks (855 at 64 on the M7). libpd mode's sample loop moves the other
way by register allocation (llc's loop M7 413 -> 435 instructions, 439.02 -> 444.02 cycles; M4 546 -> 568, 549.01 ->
568.01, five more `vstr` spills a sample); its run path (`blk.join` in place of `q.done`) is not on `blocks.sh`'s
lists, so its run is not measured here. `.text`: M7 pdlang 15,920 (`pdlang_process` 8,308) -> 16,008 (8,400), libpd
14,336 (7,868) -> 14,424 (7,960); M4 pdlang 15,908 (7,398) -> 15,872 (7,362), libpd 14,276 (7,064) -> 14,420 (7,208).
A release irdiff reads `differing=0` in hvcc mode (every row); with `--sel 'line~'` libpd and pdlang mode each
differ in 120 of 855 comparisons (the suite's 20 patches whose `line~` runs in the block loop, 40 of 70), whose
suite rows all pass their checks; `plibpd-gate` and `fmpd-gate` move no row in either mode. The device re-measure is
left for the next device run.

```sh
# base release from a worktree of the base, branch release (own target dirs), copied; section 31's scripts with
# blocks.sh's run paths for the idle and ramping line~
cp <base release> $SCRATCH_DIR/pdlang_base; cp <branch release> $SCRATCH_DIR/pdlang_var
ci/container.sh run sh lich_all.sh $SCRATCH_DIR
ci/container.sh run bash tests/tools/irdiff_mode.sh <libpd|pdlang> $SCRATCH_DIR/pdlang_base $SCRATCH_DIR/pdlang_var \
  $SCRATCH_DIR/ird_<mode> --sel 'line~'
```

`lich_all.sh` and the scripts it runs are kept outside this repository.

## 34. The pd modes' double `osc~` / `phasor~` phase carried in a register over a run on the Cortex-M7 (static, the base build -> this change, M7 and M4)

**What changed.** Section 32's double form still kept the phase in the slot's 32-bit words: every sample loaded word
0 and word 1, built the double (`0x42880000 | w0 >> 21` over `w0 << 11 | w1`), added the step, split the sum back
and stored both words, about 7 integer instructions and 2 `vmov` an `osc~` sample. Now, on a target with a
double-precision FPU only, a run carries the double itself (`eval::pd_phase_run_slots`): the run's start
(`ph.start`, after the header's deliveries) builds it once from the words into an entry alloca (a register after
mem2reg), each sample reads the output off its bits (the table index is the high word's low 11 bits, the fraction
the low word: `kernels::pd_osc_run_sample_f64`) and adds the step, and the run's end (`ph.end`, before the tick-run
end's rounding, `pd_osc_tick_round`) splits it into the words (`kernels::pd_phase_run_store`). A signal-frequency
pd `phasor~` does the same with its `0x43380000` double (`pd_phasor_run_sample_f64`; its run end stores the low
word, Pd's block-end `x_phase`). This holds only where no write to the words comes inside a run, as section 33's
`line~` run state: a signal-frequency exact `osc~` in a block loop (its header delivers every message, a phase
message among them) or in the tick runs of a loop with no control plan, and a `phasor~` in a block loop. A
message-driven or constant frequency, a switched canvas, a canvas below one tick and a cut tick keep section 32's
per-sample form. The sum is the same double add, so within its binade (a run's steps below 255 cycles in all for an
`osc~`, Pd's own bound for a tick's `dphase`) every sample and every stored word is the per-sample form's bit for
bit: the carried sum and the rebuilt one differ by whole cycles, an even number of grid units, so each add rounds
alike. `lower/abi/phasedbl_tests.rs` renders both forms on the JIT (both pd modes, both loops, host calls of 1 to
768 frames, phase messages mid-run, an `osc~` frequency-modulating another beside a `phasor~` and a `lop~`) and
compares output and every ctx byte after each call; `a_run_carries_the_double_phase` reads the lowering's IR. A
mutant that skips the run-end store fails four of its tests. Native, wasm32 and the M4 keep the 32-bit form: their IR
does not move.

**Registers.** FmDronePoly runs four `osc~` together: the M7's loop keeps their doubles live but spills two of them
(two `vstr` / `vldr` pairs of d-registers a sample, `[sp]`), still a net saving. A double slot (a STATE-ABI change
for every reader of `kernels::PD_OSC_WORDS`) was measured first as a scratch build whose samples load and store the
double through the slot: LLVM promotes it to registers over the loop (the slots do not alias), the same shape with
four spill pairs a sample, 402.02 cycles a FmDronePoly pdlang sample (410.02 here) and 217.02 a complexoscV2 one
(206.03 here). It does not win, so it is not built.

**The loop census** (IR / asm a sample, base -> this change; hvcc mode and every M4 build do not move, the M4's `-O2`
IR byte for byte): FmDronePoly M7 pdlang 366 / 427 -> 314 / 359, libpd 376 / 428 -> 324 / 370; complexoscV2 M7
pdlang 195 / 181 -> 173 / 160, libpd 219 / 227 -> 197 / 202.

**The block** (pdlang mode, llvm-mca cycles, section 31's model; base -> this change):

| Path | FmDronePoly M7 | complexoscV2 M7 |
|---|---|---|
| a sample (llc's loop) | 438.02 -> 410.02 (427 -> 365 instructions) | 218.02 -> 206.03 (181 -> 159) |
| a call | 48.00 -> 45.00 | 46.02 -> 41.02 |
| a run (header and tail, no message) | 204.02 -> 238.02 | 69.02 -> 95.02 |
| a tick end (the flush) | 69.02 -> 68.02 | 29.02 -> 31.02 |
| block of 32: the model | 14,303 -> 13,438 | 7,106 -> 6,745 |
| block of 64 | 28,354 -> 26,592 | 14,097 -> 13,353 |
| block of 128 | 56,661 -> 53,140 | 28,149 -> 26,665 |
| gap to hvcc mode at 32 | +2,367 -> +1,501 (hvcc 11,937) | -897 -> -1,259 (hvcc 8,004) |

So a block of 32 drops by 865 cycles on FmDronePoly (6.0%, 37% of its gap to hvcc mode; the samples 28 cycles each,
less the run's start and end, 34 cycles a run) and by 361 on complexoscV2 (5.1%). libpd mode's FmDronePoly sample
444.02 -> 408.02 (435 -> 367 instructions). The M4 has no double form: its numbers are section 33's. `.text` M7:
FmDronePoly pdlang 16,008 (`pdlang_process` 8,400) -> 16,224 (8,612), libpd 14,424 (7,960) unchanged in size;
complexoscV2 pdlang 31,088 (4,516) -> 30,880 (4,312), libpd 31,128 (4,632) -> 30,920 (4,424). A release irdiff
reads `differing=0` in hvcc, libpd and pdlang mode (default rows: native IR has no double form); `plibpd-gate` and
`fmpd-gate` on a measurement build whose native target takes the double form (a scratch commit) move no row in
either mode. Left for the next device re-measure: FmDronePoly's and complexoscV2's cycles on the Lich3's M7
against this model, and whether the two d-register spill pairs cost there what llvm-mca says.

```sh
# base release from a worktree of the base, branch release (own target dirs), copied; section 31's scripts, with
# blocks.sh's complexoscV2 run path taking ph.end where llc merged tr.end into it (blocks2.sh)
cp <base release> $SCRATCH_DIR/pdlang_base; cp <branch release> $SCRATCH_DIR/pdlang_var
ci/container.sh run sh lich_all.sh $SCRATCH_DIR
ci/container.sh run sh blocks2.sh $SCRATCH_DIR/mca_<base|var> $SCRATCH_DIR/blk2_<base|var>
ci/container.sh run python3 -I model.py $SCRATCH_DIR/mca_base.log $SCRATCH_DIR/mca_var.log \
  $SCRATCH_DIR/blk2_base.log $SCRATCH_DIR/blk2_var.log 32 64 128
```

`lich_all.sh`, `blocks2.sh` and `model.py` are kept outside this repository.

## 35. The pd modes' all-idle `line~` run on a copy of the block loop's body (static, the base build -> this change, M7 and M4)

**What changed.** Section 33 left each sample of a run in which a pd-mode `line~` is idle loading the run's `f`,
selecting `target` on the run's fixed `has`, adding `inc` and storing `f` back: a per-sample test of a run-invariant
value (section 29.3). Now the block loop's body is emitted once more for a run in which every `line~` the body steps
is idle (`abi::emit_block_loop`'s `ln_dup`, the queue's and the static schedule's `line~`s alike): that copy
(`i.body.ln`) outputs each line's `target` (`rt::PdLineRun::idle_out`, loaded once by the run's start) and touches
no `f`, which is dead in an idle run (section 33: the run end writes no cell where `has` is false, and the next run's
start sets the slot). The run's `i.pick` tests whether any stepped `line~` ramps (`pdln.ramps`, an `or` of their
`has`) and takes an all-idle run to the copy; a run with a ramp takes the body as before. The copy is made as
`hip_dup`'s is: each copy the loop already has (`tabw_dup`'s two, the `hip~` copies) gets its line copy, while the
copies stay within `RUN_COPIES_MAX` (4). With a `tabwrite~` run and the `hip~` copies there are four already, and no
line copy is made; a `tabwrite~` or a `hip~` alone gives four with the line copies. The pick's tests run in the order
`hip~`, `line~`, `tabwrite~` (`emit_run_pick`), each copy entered from an `i.run..` block of its own once there are
`hip~` or line copies. Every output sample and ctx byte is the one-body build's: `lower/abi/lnrun_tests.rs` renders
two `line~`s idling and ramping in turn on the queue (a host's ramps, jumps and retargets, a `del` ramp) and on the
static schedule, alone and beside a `hip~`, over host calls of 1, 32, 64, 100 and mixed frames in both pd modes, and
compares output and every ctx byte after each call with the build without the copy (a test switch); it reads each
lowering's copies from the IR, the `tabwrite~` cases (one with, one past the bound) on their IR only, since the JIT
faults in `pdlang_init` on a queue `line~` beside a `tabwrite~` with or without the copy. A mutant that sends a
ramping run to the line copy, and one that takes a run with any idle `line~` there, each fail it. hvcc mode has no
`PdLineRun`: its IR does not move.

**The loop census** (IR / asm a sample, base -> this change, the copies in braces; hvcc mode does not move):
FmDronePoly M7 pdlang 314 / 359 -> {i.body 314 / 361, i.body.ln 280 / 293}, libpd 324 / 370 -> {324 / 373,
290 / 308}; M4 pdlang 398 / 558 -> {398 / 541, 364 / 469}, libpd 408 / 619 -> {408 / 619, 374 / 553}. complexoscV2
holds no `line~`: no build of it moves.

**The block** (FmDronePoly, llvm-mca cycles, section 31's model; base -> this change). The run paths now take the
run's pick and the taken copy's preheader where llc keeps them as blocks of their own (`lich/blocks.sh`): what the
mid-end hoists out of the line copy's loop (the per-sample arithmetic that a constant `line~` output makes
run-invariant) is counted once a run there. A build without the copy runs its one loop in either run.

| Path | M7 pdlang | M7 libpd | M4 pdlang |
|---|---|---|---|
| a sample, a run with a ramp (llc's `i.body` loop) | 410.02 -> 418.02 (365 -> 380 instructions) | 408.02 -> 423.02 (367 -> 385) | 564.01 -> 555.01 (563 -> 552) |
| a sample, an all-idle run (`i.body.ln`) | 410.02 -> 327.03 (365 -> 296) | 408.02 -> 335.02 (367 -> 299) | 564.01 -> 472.01 (563 -> 470) |
| a call | 45.00 -> 50.00 | 50.00 -> 47.00 | 57.01 -> 57.01 |
| a run, every `line~` idle | 238.02 -> 271.02 | 204.02 -> 250.02 | 302.01 -> 344.01 |
| a run, every `line~` ramping | 493.02 -> 495.02 | 451.02 -> 466.02 | 553.01 -> 552.01 |
| a tick end (the flush) | 68.02 -> 70.02 | 68.03 -> 70.02 | 106.01 -> 102.01 |
| block of 32, all idle | 13,438 -> 10,821 | 13,345 -> 11,053 | 18,460 -> 15,556 |
| block of 32, ramping | 13,693 -> 13,957 | 13,592 -> 14,085 | 18,711 -> 18,420 |
| block of 64, all idle / ramping | 26,592 -> 21,321 / 26,847 -> 27,368 | 26,435 -> 21,808 / 26,682 -> 27,656 | 36,562 -> 30,712 / 36,813 -> 36,232 |
| block of 128, all idle / ramping | 53,140 -> 42,592 / 53,650 -> 54,687 | 52,821 -> 43,570 / 53,315 -> 55,266 | 73,066 -> 61,366 / 73,568 -> 72,406 |
| gap to hvcc mode at 32, all idle | +1,501 -> -1,116 (hvcc 11,937) | +1,408 -> -884 | -12,936 -> -15,840 (hvcc 31,396) |

So an all-idle block of 32 drops by 2,617 cycles on the M7 in pdlang mode (19.5%), and FmDronePoly's pdlang mode
runs below hvcc mode's model there: the copy saves 69 instructions and 83 cycles a sample, not the 3 instructions a
`line~` the per-sample `f` step costs alone, because the five lines' constant outputs make what they feed
run-invariant and the mid-end takes it out of the loop. A run with a ramp costs 264 cycles more a block of 32 on the
M7 (2.0%: llc lays the ramping copy out with 15 instructions more a sample) and 291 fewer on the M4. FmDronePoly's
lines idle between its notes' ramps, so most of its runs take the copy. `.text`: FmDronePoly M7 pdlang 16,224
(`pdlang_process` 8,612) -> 17,680 (10,072), libpd 14,424 (7,960) -> 15,888 (9,424); M4 pdlang 15,872 (7,362) ->
18,248 (9,740), libpd 14,420 (7,208) -> 16,300 (9,088): the copy is about 1.5 kB on the M7 and 2.4 kB on the M4 in
pdlang mode. hvcc mode's builds and every complexoscV2 build are the same IR byte for byte. Left for the next
device re-measure: FmDronePoly's cycles on the Lich3's M7 with its lines idle and ramping, against this model.

```sh
# base release from a worktree of the base, branch release (own target dirs), copied; section 31's scripts with
# measure_osc.sh dumping the line copy's loop (loops.py's LOOP_IR=%i.body.ln), blocks.sh's run paths taking the pick
# and the copy's preheader, and model35.py's all-idle / ramping model
cp <base release> $SCRATCH_DIR/pdlang_base; cp <branch release> $SCRATCH_DIR/pdlang_var
cp -r <lich scripts> lich_all.sh $SCRATCH_DIR/
ci/container.sh run sh $SCRATCH_DIR/lich_all.sh $SCRATCH_DIR
```

`lich_all.sh` and the scripts it runs are kept outside this repository.

## 36. The pd modes' `vd~`: the ring's edge tests against constants (static, the base build -> this change, M7 and M4)

Section 27.2 left `pdev_vd`'s pdlang-mode M7 loop with 14 stack loads and stores a sample, llc's spills of the tick
run's live values. In the base loop (`pdlang -S`, device flags) the 11 reloads are the ring's base, its size `S`,
`S - 3`, `S - 4` and `S - 5`, the `osc~` step's two words, the run's end, and three values llc parks across the
sample (the `osc~` phase's high word, the right channel's output pointer, the sample counter), whose three stores
are the loop's 3 stack stores.

**What changed.** Three of those values were bounds that `delay.rs` derived from `S` once a run and compared each
sample: the guard copy's `w >= S - PD_VD_GUARD` (`pd_mirror_index`, the writer of a ring a pd-mode `vd~` reads),
and, with the reader before its writer, the stale window slots' `idel >= S - PD_RING_EXTRA - 1` and `- 2`
(`pd_vd_ir`). Each now compares a per-sample difference with a constant: `w - S >= -PD_VD_GUARD` on the `w - S` the
guard index needs anyway, and `idel - S >= -3` / `>= -4` on one `idel - S` a sample. The window's wrap (`a = wa + S`
when `wa < 0`, from `wa + S >= S`) tests `wa` against 0. The values are the same integers (`0 <= w < S`,
`1 <= idel < S`, `2 - S <= wa < S`, far from overflow), so every output sample and ctx byte is the earlier form's:
`lower/delay/pdvdreg_tests.rs` renders a `vd~` with the reader first and the writer first on a 1 ms line under a delay
sweeping past both clamps (`limit` included, where a tick's first sample reads the stale slots), the same in a
`block~ 64` canvas, and two `vd~` on one 10 ms line, over host calls of 1, 32, 64 and 100 frames in both pd modes,
and compares output and every ctx byte after each call with the earlier form (a test switch,
`delay::VD_EDGE_INVARIANT`). Mutants that take the wrap at `wa <= 0`, that move a stale bound by one, or the guard
bound by one, each fail it. hvcc mode has no guarded ring: its objects are byte-identical.

**The loop census** (`loop_census.py --receives device`, a sample; `pdev_vd`, base -> this change; libpd
mode's builds are pdlang mode's under `-fprecision=single`; llvm-mca `-iterations=100` of llc's loop, section 27's
method; stack: the loop's `[sp]` accesses):

| Build | IR | M7 asm | M7 `a_ldr` / `a_str` | M7 stack | M7 mca cycles | M4 asm | M4 `a_ldr` / `a_str` | M4 stack | M4 mca cycles |
|---|---|---|---|---|---|---|---|---|---|
| pdlang mode, base | 110 | 121 | 16 / 7 | 14 | 135.0 | 128 | 14 / 6 | 11 | 128.0 |
| pdlang mode, this change | 111 | 118 | 13 / 6 | 10 | 140.0 | 118 | 9 / 4 | 4 | 118.0 |
| hvcc mode (unchanged, unrolled 2) | 66 | 74 | 5 / 5 | - | 84.5 | 86 + 3 calls | 8.5 / 6.5 | - | (calls) |

`.text` (`pdlang_process`): M7 1232 (788) -> 1200 (760) bytes, M4 1252 (792) -> 1216 (756); hvcc mode 1384 (1060)
and 1544 (1188), unchanged. The loop keeps 14 integer values live over the run where the base kept 17 (two `noise~`
states, the `osc~` phase's and step's two words each, `w`, `fn`, the counter, the run's end, two output pointers, the
ring's base and `S`, and the three bounds), against the 14 allocatable registers (`r0`-`r12`, `lr`): the body's
temporaries still spill some. On the M4 the change takes 10 instructions and 7 stack accesses a sample, and 10 mca
cycles. On the M7 it takes 3 instructions and 4 stack accesses, but the model rises by 5 cycles: llvm-mca's in-order
M7 model runs this loop at about 0.85 instructions a cycle, its count set by stalls on the sample's dependent chain
(the delay, the index, the window's loads, the cubic), not by the spills. Section 27.2's device run tracked the M7's
instruction counts (120.8 cycles a sample against 121), not this model (135.0). What the M7 does with the new loop is
left for the next device re-measure.

**The hypotheses, measured.** The variants are hand-edited copies of the base's `-O2` IR (`varA.py` below) through
`llc -O2` for each CPU (the M4 column: the M7 IR with `-mcpu=cortex-m4`), instructions / stack accesses / mca cycles
a sample:

| Variant | M7 | M4 |
|---|---|---|
| base | 121 / 14 / 135.0 | 128 / 11 / 128.0 |
| M: the guard test on `w - S` | 117 / 7 / 141.0 | 125 / 7 / 125.0 |
| S: the stale tests on `idel - S` | 122 / 12 / 141.0 | 127 / 9 / 127.0 |
| C: the wrap on `wa < 0` | 122 / 16 / 138.0 | 124 / 10 / 125.0 |
| M + C | 112 / 7 / 135.0 | 120 / 7 / 121.0 |
| S + C | 118 / 10 / 137.0 | 124 / 9 / 124.0 |
| M + S | 119 / 10 / 142.0 | 120 / 4 / 120.0 |
| M + S + C (the form built) | 115 / 8 / 138.0 | 118 / 4 / 118.0 |
| B: `fn` affine in a run (its `& 63` in the run's header) | 126 / 15 / 144.0 | 123 / 10 / 123.0 |
| the built form's IR + B | 116 / 8 / 139.0 | 117 / 4 / 118.0 |

- H1, run-invariant address parts the body rebuilds from several live values: in part. The ring's base, `w` and `fn`
  are each used in their own form (`w` wraps at `S` inside a run and indexes the ring's stores, `fn` feeds the float
  delay), and `limit` lives in a float register, where there is no pressure; what could go were the three integer
  bounds, built. llc assigns registers differently for each variant, so the counts do not add: M + C alone has the
  fewest M7 instructions, M + S + C the fewest M4 cycles and stack accesses on both CPUs.
- H2, run state carried in memory: no. The `osc~` phase, both `noise~` states and `w` are already promoted to
  registers over the run (loaded in its preheader, stored at its end); the loop's stack stores are spill slots, and
  its two ring stores (the sample and the guard copy) are the line's data.
- H3, llc's scheduling of the same IR: the rest. With the bounds gone, the run's own 14 values fill the register
  file. B lets loop-strength reduction see `fn` as an induction variable; it saves 2 M7 instructions on top of the
  built form and nothing on the M4, by changing the sample loop's shared tick counter: not built.
- H4, hvcc mode: does not move (its `vd~` is hvcc's abstraction; objects byte-identical, census row unchanged).

A release irdiff against the base build reads `differing=0` in hvcc mode (4699 comparisons, the suite's 3306 among
them). In libpd and pdlang mode (`--sel 'vd~'`) 258 of 935 comparisons differ, in 96 rows: 92 whose patch holds a
`vd~` and the four FascinationMachine patches, whose abstraction does; the 63 suite patches among them, 126 rows
(`<stem>-libpd`, `<stem>-pdlang`), pass the compliance suite's checks (250 checks). `plibpd-gate` and `fmpd-gate`
move no row in either pd mode.

```sh
# base release and branch release, own target dirs, copied; OwlProgram's flags (section 27)
cp <base release> $SCRATCH_DIR/pdlang_base; cp <branch release> $SCRATCH_DIR/pdlang_new
cp <branch release> $SCRATCH_DIR/pdlang_var
ci/container.sh run sh census.sh $SCRATCH_DIR/cen       # loop_census.py, M7 and M4, both modes
ci/container.sh run env MODES="hvcc libpd pdlang" sh measure_osc.sh $SCRATCH_DIR/pdlang_<base|var> \
  $SCRATCH_DIR/mcaf_<base|var> pdev_vd.pd   # llc loop, llvm-mca, .text
python3 varA.py <base -O2 IR> <variant.ll> <letters>      # the hand-edited variants
ci/container.sh run sh mca_ll.sh <variant.ll>...
```

The scripts (`census.sh`, section 35's `measure_osc.sh` and `loops.py`, `varA.py`, which writes the hand-edited IR
variants, and `mca_ll.sh`) are kept outside this repository.

## 37. ELSE's `mov.avg~` on the OWL1: soft double in whole ticks over 32-frame calls (host-measured and static, M4)

**The pedal run** (a user's, 2026-12-17; the only Cortex-M4 cycles in this section): OWL1 (STM32F405, 168 MHz),
firmware v22.6.1, 32-frame blocks, a budget of 112,000 cycles a block, OwlProgram `feature/pdlang` cfff1f8 (ctx
ABI 3: `pdlang_heap_size()` bytes of heap given to `pdlang_init_blocks`), `-fextrt=embed`, `pdlang.mk`'s defaults
`-fmath=host -fprecision=single`, thumbv7em. Both patches are `osc~ 220 -> mov.avg~ -> dac~`, which the user expected
to cost about 1-2K cycles. The cost swings periodically between about 700 cycles and the maximum:

| Patch | Mode | CYC mean / min / max | Overruns |
|---|---|---|---|
| movavg (`mov.avg~ 64`, constant messages only; heap 864 B) | pdlang | 24,865 / 734 / 53,317 | 1, at the start |
| movavg | libpd | 25,918 / 704 / 51,930 | |
| movavgsize (`mov.avg~ 50`, `notein -> * 100 -> [size $1(`) | pdlang | 56,985 / 716 / 120,730 | about 830 a second from load, before any note |
| movavgsize | libpd | 58,152 / 762 / 123,102 | |

The single-object `osc~` probe costs 1,264 cycles a block in pdlang mode on the same pedal. With or without note 40
sent (a `size 4000`, past the heap), no `heap full ... dropped` post reached the device's message channel.

Probes of the same shapes (`pmavg_a.pd`, `pmavg_s.pd`; `pmavg_a50.pd` and `pmavg_s64.pd` with the windows swapped),
compiled with `--ext-path=<pdlang-else>/descriptors`: `pdlang_heap_size()` is 864 for each, as on the pedal. `dev
route` gives `route: none` for movavg and `route: queue` for movavgsize (its `static:` line: the static schedule
refuses the `notein` box, a host input). The x86-64 figures below are wall time per `pdlang_process` call on an AMD EPYC 9R14 (a timing host:
`clock_gettime` around each call, 12,000 calls of 32 frames or 6,000 of 64, the first 100 left out), with pdlang-else's
library built natively; the Cortex-M4 figures are static estimates.

### 37.1 The bursts are the whole-tick rule (host-measured)

A patch with a C external's signal let processes whole 64-sample ticks (`docs/DESIGN-block-unit.md` 2.3): a call runs
the ticks that cover it, the last one into a 64-frame output staging that the next call hands over first. On 32-frame
calls every other call runs a tick and the next only copies 32 frames out:

| Probe, mode | 32-frame calls: low / high cluster (median ns, count) | Order | 64-frame calls |
|---|---|---|---|
| movavg, pdlang | 30 (5,950) / 380 (5,950) | `HLHLHL...`: every high call of one parity | one cluster, 380 |
| movavg, libpd | 30 (5,945) / 470 (5,955) | `HLHL...` (5,950 of 5,955 high calls of one parity) | one cluster, 460 |
| movavgsize, pdlang | 30 (5,950) / 420 (5,950) | `HLHL...` | one cluster, 410 |
| movavgsize, libpd | 30 (5,946) / 500 (5,954) | `HLHL...` | one cluster, 500 |
| `mov.avg~ 50`, no `notein` (route none), pdlang | 30 / 390 | `HLHL...` | |
| `mov.avg~ 64` with `notein` (route queue), pdlang | 30 / 440 | `HLHL...` | |

So the pedal's minimum (~700 cycles) is a copy-only call, its maximum a call that runs a tick, and the mean is about
half the maximum. At 64-frame calls every call runs one tick: the same cycles a sample, with no burst.

### 37.2 What a tick costs: `mov.avg~`'s double arithmetic in libgcc (static, M4)

ELSE's `mov.avg~` keeps its window, sum and sample in `double` (pdlang-else `src/audio/mov.avg~.c`, vendored
unmodified). The Cortex-M4's FPU is single precision, so built for it (externals/build.sh's arm flags) `mavg_perform`
calls libgcc for each sample of a full window: `__aeabi_f2d`, `__aeabi_dsub` (the oldest sample out of the sum),
`__aeabi_dadd` (the new one in), `__aeabi_ui2d` (the count), `__aeabi_ddiv` (sum / count) and `__aeabi_d2f`, 6 calls;
and each time its read head wraps (every `nsamps` samples) it re-sums the window, `nsamps` more `__aeabi_dadd`.

The common paths of the image's libgcc (`arm-none-eabi-gcc` 15.2.1, multilib `thumb/v7e-m+fp/hard`, `objdump -d` of
`_arm_addsubdf3.o`, `_arm_muldivdf3.o`, `_arm_truncdfsf2.o`), cycles at 1 an instruction plus 2 a taken branch and the
push / pop costs, no wait states (an estimate):

| Routine | Common path | Instructions | Cycles (estimate) |
|---|---|---|---|
| `__aeabi_f2d` | normal float | 9 | ~11 |
| `__aeabi_d2f` | in range | 14 | ~16 |
| `__aeabi_ui2d` | through the normaliser | ~33 | ~42 |
| `__aeabi_dadd` | exponents 0-31 apart, one-bit normalise | ~60 | ~80-85 |
| `__aeabi_dsub` | as `dadd`, with the negate steps | ~64 | ~90 |
| `__aeabi_ddiv`, divisor a power of two | `orrs r5, r2, r3, lsl #12` finds no mantissa bit: the exponent alone | ~19 | ~30 |
| `__aeabi_ddiv`, any other divisor | restoring division, 4 quotient bits an iteration of 41 instructions, 13 iterations | ~600 | ~620 |

With `mavg_perform`'s own ~51 instructions a sample (~75 cycles) and ~24 for the calls: `mov.avg~ 64` is ~373 cycles a
sample plus the re-sum's 64 `dadd` once a tick (~89 a sample), **~29.6K cycles a tick**. Against the pedal's 53,317
less ~2.5K for `osc~` and the rest of the tick (twice the `osc~` probe's 1,264, an estimate), the pedal is 1.72x the
static figure, just below section 4's 1.9-2.9x for loops. So the tick-running call's ~50K cycles are `mov.avg~`'s
soft double, 64 samples of it at once.

**The same loop in `float`** (an estimate only; no such build exists): `vsub` / `vadd` 1 cycle, `vcvt.f32.u32` 1,
`vdiv.f32` 14 for any divisor, ~10 loads and stores, the re-sum ~3 an element: ~48 cycles a sample, **~3.1K a tick**
static (~5.3K at movavg's 1.72), about 2.6K a 32-frame call on average, which is the 1-2K cost the user expected plus
`osc~`.

### 37.3 movavgsize's larger maximum: a window of 50 is not a power of two (static, M4; host-measured route cost)

The count `mov.avg~` divides by is the window once it is full: 64 in movavg, 50 in movavgsize. libgcc's `ddiv` takes
its exponent-only exit for a divisor that is a power of two and runs the full division for any other, so the
divisor alone moves a sample from ~373 to ~963 cycles (static). With 50 the re-sum also runs once or twice in a
64-sample tick (twice in 14 ticks of 50), 4.45K cycles each, so the maximum tick is **~70.5K static**, 2.38x movavg's;
the pedal's ratio of the two maxima, less the same ~2.5K, is 2.33, and 70.5K at movavg's 1.72 plus 2.5K is ~124K
against the pedal's 120,730. Above the 112,000 budget, every tick-running call overruns from load, before any note.

What was ruled out: the run-time queue (`notein` puts the patch on it) adds ~40-60 ns to a tick on x86-64 (the last
two rows of 37.1: 380 -> 440 ns with the window held at 64), and the thumbv7em object of movavgsize has 8 soft-double
call sites in `pdlang_process` (4 `__aeabi_l2d`, 4 `__aeabi_dmul`; libpd mode's: 1 `dadd`, 2 `dcmplt`, the queue's
double time; movavg's has none), at most ~1.3K cycles a tick at section 4's 94-160 cycles a call even if all ran every tick. The x86-64
host cannot show the divisor (its division is one instruction for any operand): there the 50-window costs ~10 ns a
tick more than the 64-window (380 -> 390 ns). Not measured: the pedal's own split of a tick, and why it counts about
830 overruns a second where at most 750 calls a second (48 kHz / 64) run a tick.

### 37.4 The heap-full post reaches `pdlang_host_print` (host-measured)

A note 40 into movavgsize asks `mov.avg~` for 4,000 doubles, which the 864-byte heap cannot hold. On x86-64 (both pd
modes, the library with stdio, and the runtime alone with the device build's `-DEXTRT_NO_STDIO` formatter under
`-fextrt=external`) the `size` message is dropped and undone, `pdlang_heap_stats` counts 1 failed and 1 dropped, and
the runtime posts once:

```
pdlang_host_print: label pdlang_post: pdlang: mov.avg~ heap full (32016 bytes requested), message dropped
```

The post is made inside the message, so it goes to the host's `pdlang_host_print` with the label `pdlang_post` (one
symbol atom), not to the hook of `pdlang_ext_set_print`, which gets only the posts made outside a message (at load) and
got none here. OwlProgram's wrapper (cfff1f8) defines `pdlang_host_print` and passes a symbol atom to `debugMessage`,
which copies 63 characters of it. So the runtime and the wrapper both carry the post; what kept it from the pedal's
message channel is not known from the image (whether the note reached `[notein]`, and whether the firmware showed or
replaced the message while the patch overran). A `[print]` after `[notein]` and the wrapper showing
`pdlang_heap_stats`' `failed` / `dropped` counts would tell.

### 37.5 What would bring the tick down (estimates)

- Accept it: movavg fits (53K of 112K in its tick call); movavgsize does not.
- A power-of-two window (`mov.avg~ 64`, `size 64`): movavgsize's tick back to ~53K on the pedal (37.3); only the
  windows a patch can use change.
- 64-frame host blocks, where the firmware allows them: one tick a call, so no burst, and a budget of 224,000 a block
  for the same ~53K / ~121K; the cycles a sample do not change.
- A build of the class with `double` as `float` (an opt-in deviation, its output no longer libpd's): ~3.1K a tick
  static (37.2), any window.
- Spreading a tick over two calls is not open: a unit sees the whole tick (`docs/DESIGN-block-unit.md` 2.3).

```sh
# probes (mkprobe.py specs of the two shapes and their swapped windows), both pd modes, native and thumbv7em
pdlang -c -fcompat=<mode> --ext-path=<pdlang-else>/descriptors -emit-header pmavg_s.pd -o pmavg_s.<mode>.o
pdlang -c -fcompat=<mode> --ext-path=<pdlang-else>/descriptors --target=thumbv7em-none-eabihf -fmath=host \
  -fprecision=single -fextrt=embed pmavg_s.pd -o pmavg_s.<mode>.arm.o
pdlang dev route pmavg_s.pd -fcompat=<mode> --ext-path=<pdlang-else>/descriptors
make -C <pdlang-else> lib TARGET=native PDLANG=<pdlang tree> O=$SCRATCH_DIR/else
cc -O2 -I include -DPATCH_H='"pmavg_s.pdlang.h"' -o thost thost.c pmavg_s.pdlang.o $SCRATCH_DIR/else/lib/native/libpdlang_else.a -lm
./thost 32 12000 times.tsv [1000 40]      # frames, calls, per-call ns; a note 40 at call 1000
# libgcc: ar x of the multilib's libgcc.a, objdump -d of the three members
```

The timing host (`thost.c`), the cluster summary and the scripts are kept outside this repository.

## 38. What grew in the OWL1 objects from the tree of 8 December to that of 17 December (static, M4)

**The question.** A user's OWL1 run (2026-12-17, the run of section 37) found the patch binaries about 1.5-2K larger
than with the pdlang tree of 8 December, beyond OwlProgram's own growth. For example, `lop~` in hvcc mode went from
14,508 to 19,564 bytes, about 3K of which the user puts down to OwlProgram's fastmath change. Those are whole
binaries, linked with OwlProgram `feature/pdlang` cfff1f8 (ctx ABI 3). This section measures what pdlang's
own objects add, and what the libgcc / newlib members they pull add.

**Method.** Each tree was built as its own tree in its own target dir, each in the image its `ci/container.sh` names.
Every object was compiled as OwlProgram's `pdlang.mk` (e4d9ccd) and `compile.mk` build one for the OWL1:
`-c -O2|-Os -fcompat=hvcc|pdlang -fmath=host -fprecision=single --host-receive=Channel-A,...,Channel-Push
-Wno-unused-host-receive --target=thumbv7em-none-eabihf -mcpu=cortex-m4` (`pdlang.mk` builds at `-O2`; `-Os` is
here for comparison). The inputs were the OWL device test kit's probes `pdev_lop.pd` (`osc~ 331.5 -> lop~ 1200`),
`pdev_osc.pd` (`osc~ 331.5`) and `pdev_line.pd` (`metro 37`-driven `line~`), each with the kit's noise timecode,
and two OWL library patches, `$PDLANG_PLIB_SRC/Wavefolder/wavefolder13.pd` and `$PDLANG_PLIB_SRC/Kick_Drum/Kick.pd`.
For each object the measurement took `arm-none-eabi-size`, `nm -S --size-sort` and `nm -u`. Each object was then
linked alone against the image's newlib and libgcc for `thumb/v7e-m+fp/hard` (`-nostartfiles -Wl,--gc-sections`,
the object's defined globals as roots, two-byte stand-ins for the wrapper's `pdlang_powf` / `pdlang_expf` /
`pdlang_host_print`), and its link map gives the archive members the object pulls. Neither tree has any `.data` or
`.bss` in these objects. All 40 objects compiled in both trees.

**Sizes** (`.text` in bytes, the 8 December tree -> the 17 December tree; "linked": the object linked alone with
its archive members):

| Object | Mode | `-O2` object | `-O2` linked | `-Os` object | `-Os` linked |
|---|---|---|---|---|---|
| pdev_lop | hvcc | 1,432 -> 1,468 | 2,876 -> 2,896 | 582 -> 616 | 2,028 -> 2,208 |
| pdev_lop | pdlang | 9,492 -> 9,528 | 11,692 -> 11,712 | 8,934 -> 8,968 | 11,300 -> 11,316 |
| pdev_osc | hvcc | 1,188 -> 1,224 | 2,256 -> 2,276 | 420 -> 454 | 1,488 -> 1,672 |
| pdev_osc | pdlang | 9,408 -> 9,444 | 11,608 -> 11,628 | 8,670 -> 8,704 | 10,872 -> 11,052 |
| pdev_line | hvcc | 1,728 -> 1,764 | 3,060 -> 3,080 | 1,566 -> 1,600 | 3,064 -> 3,080 |
| pdev_line | pdlang | 2,592 -> 2,628 | 5,600 -> 5,620 | 2,390 -> 2,424 | 5,396 -> 5,416 |
| Wavefolder | hvcc | 3,033 -> 3,041 | 4,868 -> 4,860 | 3,279 -> 3,303 | 5,092 -> 5,100 |
| Wavefolder | pdlang | 5,109 -> 5,117 | 8,248 -> 8,240 | 4,951 -> 4,975 | 8,068 -> 8,076 |
| Kick Drum | hvcc | 4,176 -> 4,140 | 7,196 -> 7,144 | 3,820 -> 3,796 | 6,800 -> 6,760 |
| Kick Drum | pdlang | 18,667 -> 19,427 | 22,734 -> 23,262 | 16,071 -> 16,871 | 20,116 -> 20,692 |

(The pd-mode probes' 8 KB is Pd's cosine table, `pd_costab`, 8,196 bytes of read-only data, in both trees.)

**Undefined symbols.** At `-O2` each object's `nm -u` list is the same in both trees, except for Kick Drum in pdlang
mode, whose list loses `ceilf` and `fminf`. At `-Os`, three objects (`pdev_lop` and `pdev_osc` in hvcc mode,
`pdev_osc` in pdlang mode) gain `__aeabi_memclr4`. The 17 December tree's lists (`__aeabi_` dropped), the members
the link pulls for them, and those members' total:

| Object | Mode | Undefined (`-O2`; `-Os` adds) | Members, `-O2` / `-Os` |
|---|---|---|---|
| pdev_lop | hvcc | `d2f d2iz ddiv dmul fmaxf fminf` (+`memclr4`) | 1,516 / 1,678 |
| pdev_lop | pdlang | `d2f ddiv f2d f2lz` (+`memclr4`) | 2,272 / 2,434 |
| pdev_osc | hvcc | `d2iz ddiv dmul` (+`memclr4`) | 1,140 / 1,302 |
| pdev_osc | pdlang | `d2f ddiv f2lz` (+`memclr4`) | 2,272 / 2,434 |
| pdev_line | hvcc | `d2f d2uiz ddiv dmul fmaxf` (+`memclr4 memset4`) | 1,420 / 1,582 |
| pdev_line | pdlang | `d2f d2lz d2uiz dcmpge dcmpgt dmul dsub f2d l2d memclr4 uldivmod` (+`memset4`) | 3,102 / 3,102 |
| Wavefolder | hvcc | `d2f d2uiz dcmplt ddiv dmul memclr4 fmaxf fminf` | 1,934 / 1,934 |
| Wavefolder | pdlang | `d2f d2lz d2uiz dcmpge dcmpgt dmul dsub f2d l2d memclr4 uldivmod fmaxf` | 3,238 / 3,238 |
| Kick Drum | hvcc | `d2f d2uiz dcmplt ddiv dmul f2d memclr4 ceilf floorf fmaxf fminf pdlang_powf` | 3,114 / 3,114 |
| Kick Drum | pdlang | `d2f d2lz d2uiz dcmpge dcmpgt ddiv dmul dsub f2d f2lz l2d memclr4 uldivmod floorf fmaxf pdlang_expf pdlang_host_print pdlang_powf` | 3,950 / 3,950 |

The members, with their sizes in the image's archives (a member pulls in the ones it calls):

| Symbols | Member (bytes) |
|---|---|
| `dmul`, `ddiv` | libgcc `_arm_muldivdf3.o` (1,060); `dmul` without `ddiv`: `_arm_muldf3.o` (596) |
| `dsub`, `f2d`, `l2d` | libgcc `_arm_addsubdf3.o` (888) |
| `dcmpge`, `dcmpgt`, `dcmplt` | libgcc `_arm_cmpdf2.o` (272) |
| `d2f` | libgcc `_arm_truncdfsf2.o` (160) |
| `d2iz`, `d2uiz` | libgcc `_arm_fixdfsi.o` (80), `_arm_fixunsdfsi.o` (64) |
| `d2lz`, `f2lz` | libgcc `_fixdfdi.o` + `_fixunsdfdi.o` (108), `_fixsfdi.o` + `_fixunssfdi.o` (100) |
| `uldivmod` | libgcc `_udivmoddi4.o` + `_aeabi_uldivmod.o` + `_dvmd_tls.o` (852) |
| `fmaxf`, `fminf` | newlib libm `sf_fmax.o`, `sf_fmin.o` (80 each), with `sf_fpclassify.o` (56) |
| `floorf`, `ceilf` | newlib libm `sf_floor.o` (148), `sf_ceil.o` (144) |
| `memclr4`, `memset4` | newlib libc `aeabi_memclr.o` (8) and `aeabi_memset-soft.o` (154) |

Per object, the archive members' total is the same in both trees, with two exceptions. Kick Drum in pdlang mode
falls from 4,174 to 3,950 bytes (`sf_ceil.o` and `sf_fmin.o` dropped, 224 bytes). The three `-Os` objects that gain
`__aeabi_memclr4` add the 162 bytes of the memset members.

**Each symbol that grew, and the change that added it** (read in the code of the 17 December tree):

- `pdlang_heap_size` (4 bytes) and `pdlang_heap_stats` (16 bytes at `-O2`, 14 at `-Os`): ctx ABI 3 (15 December,
  `crates/pdlang-codegen/src/lower/abi.rs`; docs/STATE-ABI.md "C externals as units"). Every object defines both;
  a patch without C externals gets the stubs, which return 0 and fill the five fields of `*stats` with 0. At `-Os`,
  LLVM merges those five stores into `__aeabi_memclr4`, which pulls in newlib's memset (162 bytes) when nothing else
  in the link calls it. These two stubs are all of the three probes' growth: 34-36 bytes per object, 16-20 bytes
  once linked. `pdlang_init_blocks`' new `heap` and `heap_bytes` arguments cost nothing in such a patch: both are
  `readnone`, and the function's size is the same in both trees.
- `pdlang_param_info`, 10 to 72 bytes smaller in both library patches: since the evening of 8 December, a thumbv7em
  or wasm32 module is lowered with its target's data layout. Each record's pointers are 4 bytes and 4-aligned, where
  they were 8-aligned before (the record's last field at offset 24, not 28).
- Kick Drum in pdlang mode, +760 bytes at `-O2` (+800 at `-Os`): the pd modes' `int` / `i` (12 December,
  `pd_int_tmpl` in `crates/pdlang-control/src/control/expand.rs`). The patch has six `[i]` boxes. Each one used to be
  a `floor` or `ceil` chosen by an `__if`. It is now Pd's `(t_float)(int64_t)f` as libpd's x86-64 build gives it:
  clamp to [-2^63, 2^63], `floor`, then a branch-free fix-up. That lowering has no branch to inline twice. The
  run-time queue's procedures went from 19 to 14 (at `-O0`). After inlining, at `-O2`, their out-of-line bodies come
  to 1,416 -> 2,260 bytes, `pdlang_init_blocks` to 852 -> 948 and `pdlang_process` to 5,874 -> 5,740. The link loses
  `ceilf` and `fminf`, 224 bytes, so the image grows 528 bytes. The same run measured that patch 3.6% faster in
  pdlang mode (7,248 -> 6,985 cycles a block).

**What the measurement shows about the three guesses.**

- *"The 1.5-2K is libgcc's soft double, newly pulled in by init-time double maths": refuted.* At `-O2` every hvcc-mode
  object has the same `nm -u` list and the same members in both trees. Its soft-double calls
  (`__aeabi_ddiv`, `__aeabi_dmul`, `__aeabi_d2iz`, `__aeabi_d2f`, 1,300 bytes of libgcc) all come from
  `pdlang_init_blocks`, and the 8 December tree made them too. They are `osc~`'s phase step
  `(int32_t)(f * (2^32 / sr))` in double (`freq_to_inc`, `crates/pdlang-codegen/src/lower/kernels.rs`), which is
  hvcc's own `HvSignalPhasor.c` (`HV_PHASOR_2_32 4294967296.0`, a double `r`), and `lop~`'s `(float) sr`.
- *"The ctx ABI 3 entry points are the rest": confirmed, but they come to 20 bytes, not 1.5K.* They are the only
  symbols that grew in an hvcc-mode object (16-20 bytes linked at `-O2`). At `-Os` the memset they can pull adds
  162 bytes.
- *"The 3K of fastmath and the wrapper's own growth are OwlProgram's": the measurement supports this.* pdlang's
  objects and the members they pull grew by 16-20 bytes per probe at `pdlang.mk`'s `-O2`. Wavefolder and Kick Drum
  shrank in hvcc mode (by 8 and 52 bytes). Of what the user's binaries gained, only Kick Drum in pdlang mode
  (+528 bytes) comes from pdlang. So all but about 20 of the `lop~` binary's 5,056 new bytes come from outside
  pdlang's object: OwlProgram cfff1f8's wrapper (the heap it allocates, what it prints) and its fastmath change. A
  link of both trees' objects with one `PdlangPatch.cpp` was not possible here, because cfff1f8 is not checked out.
  Comparing the map files of the user's two images (`compile.mk`'s `-Wl,-Map` link) would name the rest.

**What a patch without C externals or a heap need not carry:**

- `pdlang_heap_size` / `pdlang_heap_stats` (20 bytes). These stay. docs/STATE-ABI.md defines both in every object,
  so a host can call them without knowing the patch (cfff1f8 does). Dropping them would make every host define
  weak defaults, to save 20 bytes.
- The memset that `pdlang_heap_stats`' zero-fill pulls at `-Os` (162 bytes). This is not open at `pdlang.mk`'s
  `-O2`, which keeps the five stores. At `-Os` it costs something only in an image that links no memset of its
  own, and an OwlProgram image very likely does. Removal sketch (optional): have the stub
  (`crates/pdlang-codegen/src/lower/abi.rs`, the heap stats stub for a module without externals) emit its five
  stores as `volatile`, or as one store of a `{i32 x5}` zero aggregate that LLVM cannot merge into a memset. The IR
  changes only in that stub. No row's audio can move, because the function has no state and the values are the
  same. Proof: the hvcc-mode irdiff differs only in `pdlang_heap_stats` (every row), and the thumbv7em suite rows'
  `link` passes.
- The soft double of the `osc~` / `phasor~` phase step (1,300 bytes, once per image). This stays in hvcc mode: it
  is hvcc's computation, rounding and all, and hvcc's own OWL build carries the same members. A float form would
  move the step by up to several units in the last place of its 32 bits, so every `osc~` row's phase would drift
  from hvcc's.
- `fmaxf` / `fminf` for `lop~`'s coefficient clamp (216 bytes with `sf_fpclassify.o`, once per image). hvcc's
  `hv_min_f` / `hv_max_f` are `fminf` / `fmaxf`. LLVM lowers `llvm.minnum` / `llvm.maxnum` to those calls on the
  Cortex-M4, which has no `VMINNM` (an Armv8 instruction). Removed in hvcc mode for `lop~` and `hip~`: section 38.1.

**Recommendation.** No compiler change for the growth the user saw. It is not in pdlang's objects: they grew by
16-20 bytes per patch at `-O2`, plus the 528 bytes Kick Drum's faster pd-mode `int` costs. The two removals above
are each under 220 bytes, and each saves something only in an image that does not link those members already. A
link of an OwlProgram image showed that only pdlang's object calls `fmaxf` / `fminf` (section 38.1), so that one was
made.

```sh
# per tree (8 / 17 December), in each tree's image; <p> a probe or library patch, its folder on -I
pdlang -c -O2 -fcompat=hvcc -fmath=host -fprecision=single -I <dir> --host-receive=Channel-A,Channel-B,Channel-C,\
Channel-D,Channel-E,Channel-Push -Wno-unused-host-receive --target=thumbv7em-none-eabihf -mcpu=cortex-m4 <p>.pd -o <p>.o
arm-none-eabi-size <p>.o; arm-none-eabi-nm -S --size-sort <p>.o; arm-none-eabi-nm -u <p>.o
# linked alone: the object's defined globals as roots, the wrapper's host functions as stand-ins
arm-none-eabi-gcc -mthumb -mcpu=cortex-m4 -mfloat-abi=hard -mfpu=fpv4-sp-d16 -nostartfiles -Wl,--gc-sections \
  -Wl,--entry=0 -Wl,--undefined=<each global> -Wl,-Map=<p>.map -o <p>.elf <p>.o hoststub.o -lm -lc -lgcc
```

The measurement scripts, the stand-in object's source and the raw tables are kept outside this repository.

### 38.1 hvcc mode's `lop~` / `hip~` clamps without `fmaxf` / `fminf` (static, M4; built)

**Does an OwlProgram image call them anyway?** No. OwlProgram e4d9ccd (`feature/pdlang`) built an OWL1 image of
`pdev_lop` in the pdlang image, from a `git archive` copy (`make libs PLATFORM=OWL1`, whose web library then fails
for want of `emar`; then `make PLATFORM=OWL1 PATCHSOURCE=<dir> PDLANG=pdev_lop PDLANG_BIN=<pdlang> patch`).
`arm-none-eabi-nm -u -A` of every object and of `Libraries/libowlprg.a`: `fmaxf` / `fminf` are undefined only in
`Build/pdlang_patch.o`, pdlang's object. (`memset` is undefined in OwlProgram's own `Patch.o`, `PatchProcessor.o`,
`heap_5.o` and more, so the `-Os` heap-stats zero-fill above costs no newlib member in such an image.)

**The change.** hvcc's `clip 0 1` on the run-time coefficient, `lop~`'s `k` and `hip~`'s `c` in
`pdlang_init_blocks` (`crates/pdlang-codegen/src/lower/build.rs`, `bgm_filt_hv`), is now `x < 1 ? x : 1`, then
`m > 0 ? m : 0`, as `fcmp olt` / `fcmp ogt` + `select`. `hip~`'s `fmaxf(fc, 1)` on its constant cutoff folds at
compile time and stays an intrinsic. The pd modes do not reach this code: a pdlang-mode irdiff (default rows, the
base tree vs this one) has 0 differing comparisons of 6,201.

**Same values.** Against a non-NaN bound, the select pair gives `fminf`'s / `fmaxf`'s value for every input; a NaN
gives the bound, as `fminf(NaN, 1)` does. Only a `-0` can come out `+0` where `fmaxf(-0, 0)` may keep `-0`, and only
for a cutoff of `-0` (`hip~`'s `1 - w` is never `-0`). No output carries that sign: with `k = ±0` and `b = -1`, the
first sample is `x * k - b * 0`, a `+0` whatever the sign of `x * k`, and so is every later one. Measured: probes of
`osc~ 100` into `lop~ -0` and `hip~ -0`, and into `lop~ 0` and `lop~ -100`, render bit for bit as hvcc's native
and emcc builds do (every zero `+0`), natively and in wasm32.

**The IR.** A release-build hvcc-mode irdiff of the base tree and this one, `--sel 'lop~|hip~'`: 228 of 909
comparisons differ, every one in a row holding a `lop~` / `hip~` (`own` or `abs`). The default rows: 170 of 4,811
differ, in 53 patches, all of which hold a `lop~` / `hip~`. In each differing comparison, once attribute groups are
compared by their text, only `pdlang_init_blocks` differs (`pdlang_render` in the render kinds, which hold the init
chain), along with the dropped `llvm.minnum` / `llvm.maxnum` declarations. The function's lines that change are
the clamp, the `nnan` flag LLVM inferred from `maxnum` on the arithmetic after it (`lop_b`, `hip_c1`, `hip_g`)
and, in `pdlang_render`, the numbers of its unnamed values.
The 66 hvcc-mode suite rows of patches holding `lop~` / `hip~` pass at their hvcc goldens, natively, in wasm32 and
in the thumbv7em link (399 checks).

**Sizes** (`.text` in bytes, the tree before -> this one; the objects built with `-c -O2|-Os -fcompat=hvcc
-fmath=host -fprecision=single --target=thumbv7em-none-eabihf`; the image as above):

| `pdev_lop`, hvcc mode | before | after | undefined after (`__aeabi_` dropped) |
|---|---|---|---|
| `-O2` object | 1,468 | 1,476 | `d2f d2iz ddiv dmul` |
| `-Os` object | 616 | 624 | `d2f d2iz ddiv dmul memclr4` |
| OWL1 image (OwlProgram e4d9ccd), `text` | 13,973 | 13,757 | — |

The object grows 8 bytes (two compares and selects in place of two calls). The image loses `fmaxf`, `fminf` and
`__fpclassifyf` (0x4e + 0x4e + 0x38 bytes) and is 216 bytes smaller; its `data` (220) and `bss` (772) do not move.

**Left.** `bp~`'s coefficient (`bp_coeffs_ir`, `crates/pdlang-codegen/src/lower/filters.rs`, its
`fminf(omega / qq, 1)`) still calls `fminf`, and a `vcf~` patch's `pdlang_process` calls `fmaxf` once per sample (a
`maxnum` without fast-math flags). An image with either keeps those members. (Both are gone on the Cortex-M4F
since: sections 38.2 and 38.4.)

The probes, the irdiff logs and the build script are kept outside this repository.

### 38.2 The run-time queue's `max` / `min` and `bp~`'s coefficient clamp without `fmaxf` / `fminf` (static, M4; built)

**The change.** The run-time queue's control `max` / `min`, in every mode (`crates/pdlang-codegen/src/lower/queue_gen.rs`,
`bin`; hvcc's `HvControlBinop.c` `hv_max_f` / `hv_min_f`, `fmaxf` / `fminf` in `HvUtils.h`), and `bp~`'s init clamp
`fminf(omega / qq, 1)` (`bp_coeffs_ir`, `crates/pdlang-codegen/src/lower/filters.rs`) are now compares and selects
(`build_libm_fminmax`, `crates/pdlang-codegen/src/lower/kernels.rs`): `s = x > y ? x : y` (`<` for min), then
`isnan(y) ? x : s`, the second select left out against a constant bound such as `bp~`'s 1. The queue's `max` / `min`
are in the queue tasks of a patch whose control clamps a run-time value: a parameter-driven `lop~` / `hip~`'s
coefficient recompute (`min(.., 1)`, `max(.., 0)`) and its parameter clamps in hvcc mode, `array set` / `quantile`
/ `random` / `metro` patches in the pd modes. `vcf~`'s per-sample `fmaxf` (the signal `max~` hvcc's `vcf~` expands
to, kept as `llvm.maxnum` with the other signal `max~` / `min~`) and `delread~`'s init `maxnum` are not changed here (`delread~`'s: section 38.3; `vcf~`'s: section 38.4).

**Same values.** newlib's `fmaxf` in the OWL image (`libm_a-sf_fmax.o` of arm-none-eabi-gcc's `libm.a`, disassembled):
`x` NaN gives `y`, `y` NaN gives `x`, else `x > y ? x : y` (`fminf` the same with `<`); both call `__fpclassifyf`.
The selects are that, signed zeros included (equal operands give `y`). Measured over every ordered pair of 15
values (both zeros, ±1, ±the smallest subnormal, ±`FLT_MAX`, both infinities, a quiet NaN of each sign, a signalling
NaN, 1000, 0.5), built for x86-64 and wasm32 by the image's LLVM:

- glibc 2.39's `fmaxf` / `fminf`, the C library of hvcc's native golden (gcc 13 at `-O2` calls `fmaxf`), equal the
  selects for every pair but those holding the signalling NaN, which glibc returns quieted;
- `llvm.maxnum` / `llvm.minnum` without flags, as the queue emitted them before: on x86-64 a `maxss` / `minss` and a
  `cmpunordss`, which give `x` for `(+0, -0)` and `(-0, +0)` where glibc and the selects give `y`, and when both
  operands are NaN the other one's bits; on wasm32 a call to wasi-libc's `fmaxf` / `fminf`, which prefer `+0` for max
  and `-0` for min and differ from the selects at the same two kinds of pairs (7 of 225 pairs each).

So the selects give hvcc's native value (the golden the native and wasm32 rows compare with) where `maxnum` could
give the other zero; no Pd message carries a signalling NaN. The hvcc-mode suite rows of the 382 patches whose IR
changes pass at their goldens (1,071 rows, 2,051 checks, natively, in wasm32 and in the thumbv7em link), and so do the
pd-mode rows of the 28 such patches (58 rows, 114 checks).

**Under `-ffast-math`.** hvcc mode's fast-math marks only `llvm.maxnum` / `llvm.minnum` calls `nnan`; the selects
carry no flag and need none. The `lophip_rt` probe's `-O2` IR is the same with and without `-ffast-math`, and its
`-O0` IR differs only in `hip~`'s `fmaxf(fc, 1)` on its constant cutoff, which folds.

**The IR.** Release-build irdiffs of the tree of 17 December before this change and this one, default rows: hvcc mode
1,116 of 4,811 comparisons differ (764 of 3,314 suite comparisons, 382 suite patches), pdlang mode 56 of 6,201,
libpd mode 56 of 6,241 (28 suite patches in each pd mode). Compared per function, attribute groups by their text,
every differing function holds a `maxnum` / `minnum` call in the earlier build's optimised IR, but for 4 hvcc-mode and
7 pd-mode comparisons (6 patches), where it is `pdlang_process` or a queue function that calls, inlined, a queue
function holding one at `-O0` (the optimiser had folded the call), and 10 pd-mode comparisons where
`pdlang_process` differs only in the numbers of its values.

**Sizes** (`.text` in bytes, the tree before -> this one; `-c -O2|-Os -fcompat=hvcc -fmath=host -fprecision=single
--target=thumbv7em-none-eabihf`). `lophip_rt`: `noise~ -> lop~ 800 -> hip~ 50 -> dac~`, `[r cut @hv_param 100 5000
800]` into `lop~`'s right inlet, `[r hpc @hv_param 10 1000 50]` into `hip~`'s; `bp`: `osc~ 330 -> bp~ 1000 4 ->
dac~`; `vcf`: `osc~ 330` and `sig~ 1000` into `vcf~ 4` into `dac~`.

| object | before | after | `fmaxf` / `fminf` undefined, before -> after |
|---|---|---|---|
| `lophip_rt` `-O2` | 2,147 | 2,223 | both -> neither |
| `lophip_rt` `-Os` | 1,983 | 2,059 | both -> neither |
| `bp` `-O2` | 1,428 | 1,436 | `fminf` -> neither |
| `bp` `-Os` | 680 | 680 | `fminf` -> neither |
| `vcf` `-O2` / `-Os` | 1,424 / 664 | 1,424 / 664 | `fmaxf` (unchanged) |

The objects grow (`lophip_rt` by 76 bytes: its queue tasks' clamps inline). An image whose other objects need neither
member drops `fmaxf`, `fminf` and `__fpclassifyf` (0x4e + 0x4e + 0x38 bytes) for `lophip_rt`, `fminf` and
`__fpclassifyf` for `bp`: about 136 and 126 bytes smaller (estimates from those sizes; no image of these probes was
built). A `vcf~` patch still linked `fmaxf` (no longer on the Cortex-M4F: section 38.4).

The probes, the measurement programs and the irdiff logs are kept outside this repository.

### 38.3 hvcc mode's `delread~` delay, delay times in samples and `line~` ramp times without `fmaxf` (static, M4; built)

**Where `fmaxf` came from.** OwlProgram's `pdlang.mk` (e4d9ccd, line 40) builds with `-c -O2 -fcompat=$(PDLANGMODE)
-fmath=$(PDLANGMATH) -fprecision=$(PDLANGPRECISION)` and the target: no `-ffast-math`. Every `llvm.maxnum.f32` /
`llvm.minnum.f32` without fast-math flags is then a newlib `fmaxf` / `fminf` call on the Cortex-M4F, which has no
VMAXNM / VMINNM. With `-ffast-math` each such call is flagged `nnan` and LLVM inlines it: none of the probes below
leaves `fmaxf` / `fminf` undefined then.

**The change.** In hvcc mode four clamps are now `build_libm_fminmax`'s compare and select against a constant bound
(`x > k ? x : k`; no NaN select, as `k` is not NaN), each hvcc's `fmaxf`:

- a `delread~`'s delay at init, `max(sr / 1000 * ms, 1)` (`crates/pdlang-codegen/src/lower/build.rs`, the
  `delr<k>_d` value; a pd-mode table's reader takes Pd's rule, `pd_head_ir`, and never reaches it);
- a queue-driven `delread~`'s delay, the same `max(.., 1)` when a message re-seeks the reader
  (`crates/pdlang-codegen/src/lower/delay.rs`, `hv_delread_apply`, hvcc mode only);
- a delay's time in samples from a run-time value, `max(0, x)` (`crates/pdlang-codegen/src/lower/queue_gen.rs`,
  `SetSamples`' hvcc arm: a `metro` or `delay` whose time is set at run time);
- a `line~` ramp's time from a run-time value, `max(x, 0)` (`queue_gen.rs`, `ms_samples`, hvcc's `line~` only).

`emit_q_push`'s `max(delay_ms, 0)` (`crates/pdlang-codegen/src/lower/queue_init.rs`) is pdlang mode's sample clock
only (`QLayout::sc` is `None` in hvcc and libpd mode), so it is left as it is.

**Same values.** Against a constant bound `k` that is not NaN the select gives newlib's `fmaxf(x, k)` for every
`x`: a NaN `x` gives `k`; equal operands give `k`. The only input where it may differ from `llvm.maxnum` is `x = -0`
against the bound `0` (a sample count or a ramp time), which the conversion to an unsigned sample count right after
makes 0 either way.

**The IR.** Release-build irdiffs of the tree before this change and this one, default rows: libpd mode 0 of 6,241
comparisons differ, pdlang mode 0 of 6,201; hvcc mode 937 of 4,811 (378 rows; 582 of 3,314 suite comparisons, 291
suite patches). Compared per function in the `-O0` driver IR with the lowering's value names, every function that
differs holds, in the earlier build, one of the four clamps as an unflagged `llvm.maxnum.f32` (the queue's task and
poll functions in most rows, `pdlang_init_blocks` for the init delay, `pdlang_process` in a few), and outside the
functions only the `llvm.maxnum.f32` declaration goes. One row differs only in the render kinds: they build with
every receive a host entry, which puts its `metro` on the run-time queue. The hvcc rows of the 291 suite patches pass
at their hvcc goldens, natively, in wasm32 and in the thumbv7em link.

**Sizes** (`.text` in bytes, the tree before -> this one; `-c -O2|-Os -fcompat=hvcc -fmath=host -fprecision=single
--target=thumbv7em-none-eabihf`, no `-ffast-math`). `delread`: `osc~ 220 -> delwrite~ d1 100`, `delread~ d1 12.5 ->
dac~`; `delreadq`: the same table, a `metro 7` counter `mod 4`, `* 5` into `delread~ d1 10`'s inlet; `metrovar`: a
`metro 3` counter `mod 4`, `+ 2` into the `metro`'s right inlet, the count into `sig~ -> dac~`; `linevar`: `[r lt
@hv_param] -> [1 $1( -> line~ -> dac~`.

| object | before | after | `fmaxf` undefined, before -> after |
|---|---|---|---|
| `delread` `-O2` / `-Os` | 1,451 / 681 | 1,459 / 689 | yes -> no |
| `delreadq` `-O2` / `-Os` | 2,279 / 1,977 | 2,311 / 2,007 | yes -> no |
| `metrovar` `-O2` / `-Os` | 1,632 / 1,480 | 1,652 / 1,500 | yes -> no |
| `linevar` `-O2` / `-Os` | 1,642 / 1,472 | 1,658 / 1,480 | yes -> no |

The objects grow by 8 to 32 bytes (a compare and select is about 14 bytes, a call 6). An image whose other objects
need no `fmaxf` drops it and `__fpclassifyf` (0x4e + 0x38 bytes), about 134 bytes (an estimate from those sizes; no
image of these probes was built).

**Not in this change: the per-sample clamps** (section 38.4 builds them as compares and selects on the Cortex-M4F).
hvcc mode's signal `max~` / `min~`, `vcf~`'s centre clamp, `vd~`'s delay bounds and `expr~`'s `min` / `max` were
`llvm.maxnum` / `llvm.minnum` on every target (hvcc's `fmaxf` / `fminf`, `Signal::Max` in
`crates/pdlang-codegen/src/lower/signal.rs`). Their cost, read from the `-O2` object of `vcfmax` (`noise~ -> vcf~ 5`,
its centre `osc~ 2` `*~ 400` `+~ 600`, then `max~ 0 -> min~ 0.5 -> dac~`; `.text` 776, `-Os` 760, both before and
after): of its four min / max calls per sample, `vcf~`'s `min(.., 5)` carries `nnan nsz` and is inlined (`vcmp`,
`vmov`, `vmrs`, `it`, `vmovlt`); the other three are calls (`fmaxf`, `fmaxf`, `fminf`). newlib's `fmaxf` / `fminf`
(arm-none-eabi-gcc's `thumb/v7e-m+fp/hard/libm.a`, disassembled) run 16 instructions of their own and call
`__fpclassifyf` on both operands, 8 instructions for a normal number and 5 for a zero; with the caller's argument
move and `bl`, a call is 34 instructions with two normal operands and 31 with a zero bound, 6 of them taken branches.
The compare and select against a constant bound is 4 (`vcmp`, `vmrs`, `it`, `vmov`), with no branch; against a
second signal it needs the NaN select too, about 8. For `vcfmax` that is 99 instructions per sample against 12, or
6,336 against 768 per 64-sample block (instruction counts, not cycles: no Cortex-M code runs here).

The probes and the irdiff logs are kept outside this repository.

### 38.4 hvcc mode's per-sample `fmaxf` / `fminf` on the Cortex-M4F, and the queue's delay times, without newlib (static, M4; built)

**The change.** hvcc mode's per-sample `fmaxf` / `fminf` are built by `build_hv_fminmax`
(`crates/pdlang-codegen/src/lower/kernels.rs`): where the target has a float min / max instruction
(`compile::lowering_has_float_min_max`, set per object by the driver: native, wasm32, the Cortex-M7) the
`llvm.maxnum.f32` / `llvm.minnum.f32` call as before, so those targets' IR and `-ffast-math`'s `nnan` marking do not
change; on the Cortex-M4F `build_libm_fminmax`'s compares and selects (section 38.2), the operands in hvcc's order.
The sites, all in `crates/pdlang-codegen/src/lower/`:

- `eval.rs`, `Signal::Max` / `Signal::Min`: the signal `max~` / `min~` and what hvcc builds of them (`clip~`'s pair,
  `vcf~`'s centre clamp, `tabread~` / `tabread4~`'s index clamp, the `ftom~` / `powtodb~` / `rmstodb~` floors);
- `eval.rs`, hvcc's `vd~` (`delread4~`): `fminf(d, SZ - 1)`, then `fmaxf(.., 0)`;
- `sigexpr.rs`, hvcc's `expr~` per sample: `min(a, b)` / `max(a, b)`.

The run-time queue's delay or pipe time from a run-time value, `hv_max_f(0.0f, ms)` (`queue_gen.rs`, `SetMs`' hvcc
arm, the value `msm`), is the compares and selects on every target, as the other control-rate clamps of section 38.3.
The pd modes build none of these sites (their `max~` / `min~` are `Signal::PdMax` / `PdMin`, their `vd~` Pd's
`sigvd_perform`, their `expr~` vanilla's), with one exception: a `vd~` reading a table that no `delwrite~` writes
(hvcc's `test-vd.pd`, its `table del-name`) takes hvcc's `vd~` in the pd modes too, so its Cortex-M4F IR moves there.

**Same values.** On the Cortex-M4F the change replaces newlib's `fmaxf` / `fminf` with the selects that section 38.2
measured equal to newlib's for every pair of operands. A unit test renders `max~` / `min~` of two signals with a
`clip~`, and a `vd~` whose delay crosses both of its bounds into an `expr~`'s `max` / `min`. It renders each built
both ways, and the two renders are equal sample for sample. On the other targets the IR is the earlier build's. The
`msm` clamp gives `fmaxf(ms, 0)` (`x > 0 ? x : 0`, a NaN 0): it differs from `fmaxf(0, ms)` only in the sign of a
zero, which the conversion to a sample count right after removes.

**Sizes** (`.text` in bytes, the tree before -> this one; `-c -O2|-Os -fcompat=hvcc -fmath=host -fprecision=single
--target=thumbv7em-none-eabihf`, no `-ffast-math`). `maxmin2`: `max~` of `osc~ 220` and `osc~ 3`, `min~` of that
and `osc~ 220`, `clip~ -0.5 0.5`, `dac~`; `vcfmax`: as section 38.3; `vdexpr`: an `osc~ 1` `*~ 20` `+~ 30` into a
`vd~` of a 100 ms `delwrite~`, then `expr~ max($v1, 0) + min($v1, 0.2)`; `pipevar`: a `pipe` whose time is set at
run time.

| object | `-O2` before -> after | `-Os` before -> after | undefined before -> after (`__aeabi_` dropped) |
|---|---|---|---|
| `maxmin2` | 1,724 -> 1,068 | 570 -> 590 | `fmaxf fminf` -> neither |
| `vcfmax` | 776 -> 800 | 760 -> 788 | `fmaxf fminf` -> neither (`pdlang_cosf` stays) |
| `vdexpr` | 1,711 -> 1,039 | 957 -> 1,013 | `ceilf floorf fmaxf fminf` -> `ceilf floorf` |
| `pipevar` | 5,195 -> 5,243 | 5,023 -> 5,071 | `fmaxf` -> neither |

At `-Os` each object grows by 20 to 56 bytes (each call becomes a compare and a select). At `-O2`, `maxmin2` and
`vdexpr` shrink by about 650 bytes. Without the calls in the sample loop, LLVM unrolls and schedules it differently.
An image whose other objects need neither member also drops `fmaxf`, `fminf` and `__fpclassifyf` (216 bytes,
section 38.1). On the Cortex-M7 (`-mcpu=cortex-m7`), `maxmin2`'s `-O2` assembly is the same as before this change:
28 `vmaxnm.f32` / `vminnm.f32` and no call.

**The IR.** Release-build irdiffs of the tree before this change and this one, default rows: libpd mode 1 of 6,241
comparisons differs and pdlang mode 1 of 6,201. Each is the Cortex-M4F IR of `test-vd.pd`, the exception above;
both modes' suite comparisons have 0 differing. hvcc mode: 271 of 4,811 comparisons differ (171 rows; 166 of 3,314
suite comparisons, 115 suite patches). In the `-O0` native driver IR with the lowering's value names, 67 rows
differ. Every function that differs holds the `msm` clamp in the earlier build, and outside the functions only the
`llvm.maxnum.f32` declaration goes. One more row differs only in the render kinds, which build with every receive a
host entry and so put its timing on the queue. Its `msm` calls become selects. 170 rows differ in the thumbv7em IR
(103 in it alone), each one holding the `msm` clamp or a per-sample site. Eight rows hold a site whose thumbv7em IR
does not move: the optimiser had folded their calls in the earlier build too. The hvcc rows of the 115 suite patches
pass at their hvcc goldens, natively, in wasm32 and in the thumbv7em link (327 rows, 719 checks).

**Left.** The control-rate `expr` emitter's `max` / `min` (`sigexpr.rs`, `CEm`) and the constant clamps that fold
at compile time (`hip~`'s cutoff, `bp~`'s `q`) still build `llvm.maxnum` / `llvm.minnum`. So do the pd modes' delay
times (`pdmsm`, `pdsmm`, `queue_gen.rs`), their `delread~` delay clamp (`pd_head_ms_ir`, `delay.rs`) and pdlang
mode's sample-clock push (`queue_init.rs`).

The probes, the irdiff logs and the per-function checker are kept outside this repository.

## 39. Stack frames and static call chains of the OWL library patches (static, M4 and M7)

**The question.** How much stack does each OWL library patch's compiled code take, in each mode? This is a report,
not a bar: the OWL's stack budget for a patch is unknown here, so no number below is judged.

**Method.** The `stacks` tier (`bash ci/gate.sh stacks`, `stack_report.py`, `ci/README.md`) on the tree of
18 December 2026, with a release build. It takes every patch of `tests/tools/plib/gate-patches.txt` (61 patches, the
ones that match hvcc), its main file from `tests/tools/plib/main-files.txt`, and builds it in hvcc, libpd and pdlang mode
with OwlProgram `pdlang.mk`'s flags (e4d9ccd): `-c -O2 -fcompat=<mode> -fmath=host -fprecision=single -I <the
patch's folder> --host-receive=Channel-A,...,Channel-Push -Wno-unused-host-receive --target=thumbv7em-none-eabihf`,
no `-ffast-math`. Each build is made twice: as bitcode (`-emit-llvm`) and as pdlang's own object. pdlang emits
through its in-process `TargetMachine`, which has no stack-size-section option, so the bitcode goes through
`llc -mtriple=thumbv7em-none-eabihf -mcpu=cortex-m4 -mattr=+vfp4d16sp -relocation-model=static -O2 -filetype=obj
-stack-size-section` (LLVM 23.1.4, the image's). `llvm-readelf --stack-sizes` gives each function's frame and
`llvm-objdump -d -r` the call graph. The M7 columns are a second llc build of the same bitcode with
`-mcpu=cortex-m7 -mattr=+fp-armv8d16`. For each object the report counts:
- a `bl` / `blx` to a function of the object as a call;
- a branch to another function's start as a tail call: the callee runs in place of the caller's frame;
- a call to a symbol outside the object as external, with an unknown frame counted 0: libm (`floorf`, `ceilf`,
  `truncf`, `fmaxf`, `fminf`, `floor`), the `__aeabi_*` soft-double and memory helpers, and the wrapper's
  `pdlang_sinf` / `pdlang_cosf` / `pdlang_expf` / `pdlang_logf` / `pdlang_powf` / `pdlang_host_print` /
  `pdlang_host_send`;
- `blx` / `bx` through a register as an indirect call.

A function's chain is its frame plus the deepest chain of its calls, or the deepest chain of its tail calls when that
is larger. The whole run takes 18 s at `--jobs 8` on the 16-core host, 24 s for the tier with a warm build. The M7
build adds about 2 s of that.

**llc's object against pdlang's.** The report prints both `.text` sizes, so a reader can see how close the measured
object is to the one pdlang ships. In hvcc mode all 61 are equal. In libpd mode 55 of 61 are equal, and llc's is 4-84
bytes smaller in the other 6 (Lich_DMTF -84). In pdlang mode 53 of 61 are equal, and the other 8 differ by -32 to +8
bytes. The bitcode has already been through the code generator's IR passes once, which is why the two are not
always byte-identical.

**What the numbers are, and are not.** They are frame sizes and static call chains: how deep the compiled
`pdlang_process` (one audio block), `pdlang_init` and `pdlang_send` (a host message) can call, summed over the call
graph. They are not a stack measured on a device. They leave out the frames of external callees (above), of
interrupts and of the OWL firmware that calls the patch. They also leave out the queue's run-time recursion: a cycle
(a function that can reach itself) makes a chain `unbounded`. The chain printed is then one pass through the cycle,
and the list under the table names each cycle. Only two patches have one: Karl_bird_generator and _Lich_Randelope,
in all three modes. Their cycles are the queue's re-entrant procedures (`pdlang_q_r<k>`, a message path that can
reach itself again), whose depth is set at run time by the patch's messages. No patch has an indirect call.
`pdlang_process` calls only the queue functions (`pdlang_q_*`) and, on silent input, `pdlang_process_in`.

**Summary** (bytes; `ci/run.sh stacks` prints the per-mode lines):

| Mode | Built | `pdlang_process` frame, median / largest | Process chain, median / deepest | Chains >= 1 KB | `pdlang_init` / `pdlang_send` chain, deepest | M7 - M4 process chain |
|---|---|---|---|---|---|---|
| hvcc | 61 of 61 | 32 / 1,328 (_Lich_Polysequencer) | 240 / 1,608 (_Lich_Polysequencer) | 2 | 168 / 128 | -376 to +32 |
| libpd | 61 of 61 | 32 / 2,568 (Fascination_I) | 528 / 3,896 (_Lich_Polysequencer) | 15 | 208 / 248 | -216 to +312 |
| pdlang | 61 of 61 | 32 / 2,488 (Fascination_I) | 296 / 3,204 (_Lich_Polysequencer) | 7 | 224 / 132 | -88 to +352 |

The large `pdlang_process` frames are the Fascination patches (1.7-2.6 KB in the pd modes, 0.24-0.86 KB in hvcc
mode) and _Lich_Polysequencer in hvcc mode. _Lich_Polysequencer's pd-mode chain is deep because of what
`pdlang_process` calls: its own frame is 248 bytes, and the rest is in `pdlang_q_run` and the queue functions below
it. In every mode no patch is refused: each builds in all three.

**The table** (as `ci/run.sh stacks` prints it; "process chain functions" is the deepest path from
`pdlang_process`; "functions" counts the object's functions):

| patch | mode | process frame | process chain | process chain functions | init chain | send chain | functions | .text pdlang | .text llc | M7 process frame | M7 process chain |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 5_oscillator | hvcc | 24 | 264 | pdlang_process > pdlang_process_in > pdlang_q_p0 > pdlang_q_p1 | 64 | 104 | 17 | 4594 | 4594 | 24 | 240 |
| 5_oscillator | libpd | 24 | 520 | pdlang_process > pdlang_process_in > pdlang_q_p0 > pdlang_q_ins | 96 | 240 | 16 | 7614 | 7614 | 24 | 480 |
| 5_oscillator | pdlang | 24 | 368 | pdlang_process > pdlang_process_in > pdlang_q_p0 > pdlang_q_ins | 112 | 128 | 16 | 8162 | 8162 | 24 | 372 |
| 4_saw | hvcc | 120 | 128 | pdlang_process > pdlang_q_unlink | 48 | 104 | 15 | 2204 | 2204 | 120 | 128 |
| 4_saw | libpd | 192 | 200 | pdlang_process > pdlang_q_unlink | 64 | 208 | 15 | 4028 | 4028 | 192 | 200 |
| 4_saw | pdlang | 152 | 160 | pdlang_process > pdlang_q_unlink | 72 | 104 | 15 | 4688 | 4688 | 152 | 160 |
| Fascination_I | hvcc | 856 | 1120 | pdlang_process > pdlang_q_p13 > pdlang_q_p14 > pdlang_q_p17 > pdlang_q_p20 > pdlang_q_p23 > pdlang_q_ins | 136 | 104 | 27 | 20064 | 20064 | 496 | 744 |
| Fascination_I | libpd | 2568 | 3008 | pdlang_process > pdlang_q_p41 > pdlang_q_p42 > pdlang_q_p43 > pdlang_q_p45 > pdlang_q_p46 > pdlang_q_p48 > pdlang_q_p51 > pdlang_q_ins | 152 | 208 | 31 | 32968 | 32968 | 2560 | 2960 |
| Fascination_I | pdlang | 2488 | 2840 | pdlang_process > pdlang_q_p41 > pdlang_q_p42 > pdlang_q_p43 > pdlang_q_p45 > pdlang_q_p46 > pdlang_q_p48 > pdlang_q_p51 > pdlang_q_ins | 160 | 104 | 31 | 35644 | 35644 | 2472 | 2820 |
| Fascination_III | hvcc | 528 | 656 | pdlang_process > pdlang_q_p8 > pdlang_q_p13 > pdlang_q_p14 > pdlang_q_ins | 144 | 104 | 23 | 19016 | 19016 | 384 | 504 |
| Fascination_III | libpd | 2024 | 2544 | pdlang_process > pdlang_q_p25 > pdlang_q_ins | 152 | 208 | 21 | 33552 | 33552 | 2008 | 2456 |
| Fascination_III | pdlang | 1704 | 1920 | pdlang_process > pdlang_q_p25 > pdlang_q_ins | 168 | 104 | 21 | 36440 | 36440 | 1688 | 1908 |
| Fascination_IV | hvcc | 552 | 728 | pdlang_process > pdlang_q_p10 > pdlang_q_p30 > pdlang_q_p32 > pdlang_q_p35 | 144 | 104 | 30 | 19316 | 19316 | 544 | 704 |
| Fascination_IV | libpd | 2184 | 2560 | pdlang_process > pdlang_q_p47 > pdlang_q_ins | 144 | 208 | 28 | 33064 | 33064 | 2160 | 2464 |
| Fascination_IV | pdlang | 2000 | 2224 | pdlang_process > pdlang_q_p47 > pdlang_q_p49 > pdlang_q_p52 | 160 | 104 | 28 | 35276 | 35276 | 1968 | 2176 |
| Wavefolder | hvcc | 32 | 160 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 48 | 104 | 16 | 3508 | 3508 | 32 | 160 |
| Wavefolder | libpd | 32 | 232 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 64 | 208 | 15 | 4580 | 4580 | 32 | 224 |
| Wavefolder | pdlang | 32 | 184 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 72 | 104 | 15 | 4932 | 4932 | 32 | 184 |
| Fascination_V | hvcc | 240 | 304 | pdlang_process > pdlang_q_p0 > pdlang_q_ins | 136 | 104 | 17 | 16324 | 16324 | 248 | 288 |
| Fascination_V | libpd | 840 | 1040 | pdlang_process > pdlang_q_p0 > pdlang_q_ins | 160 | 208 | 17 | 24932 | 24932 | 848 | 968 |
| Fascination_V | pdlang | 784 | 1176 | pdlang_process > pdlang_q_p0 > pdlang_q_p30 | 176 | 104 | 17 | 40084 | 40084 | 792 | 1088 |
| _Lich_Dual_sample_and_hold | hvcc | 32 | 296 | pdlang_process > pdlang_process_in > pdlang_q_p8 > pdlang_q_p10 > pdlang_q_ins | 48 | 104 | 21 | 6552 | 6552 | 32 | 296 |
| _Lich_Dual_sample_and_hold | libpd | 32 | 968 | pdlang_process > pdlang_process_in > pdlang_q_p2 > pdlang_q_ins | 72 | 240 | 17 | 9136 | 9136 | 32 | 792 |
| _Lich_Dual_sample_and_hold | pdlang | 32 | 416 | pdlang_process > pdlang_process_in > pdlang_q_p2 > pdlang_q_ins | 80 | 128 | 17 | 7808 | 7808 | 32 | 396 |
| Liches_Brew_v1 | hvcc | 32 | 336 | pdlang_process > pdlang_process_in > pdlang_q_p13 > pdlang_q_p15 > pdlang_q_ins | 120 | 104 | 19 | 8864 | 8864 | 32 | 328 |
| Liches_Brew_v1 | libpd | 32 | 960 | pdlang_process > pdlang_process_in > pdlang_q_p1 > pdlang_q_p2 > pdlang_q_ins | 152 | 240 | 19 | 11252 | 11252 | 32 | 856 |
| Liches_Brew_v1 | pdlang | 32 | 592 | pdlang_process > pdlang_process_in > pdlang_q_p1 > pdlang_q_p2 > pdlang_q_ins | 168 | 128 | 19 | 10936 | 10936 | 32 | 588 |
| PD_Sine_Wave_Tutorial | hvcc | 120 | 128 | pdlang_process > pdlang_q_unlink | 40 | 104 | 15 | 2028 | 2028 | 112 | 120 |
| PD_Sine_Wave_Tutorial | libpd | 240 | 248 | pdlang_process > pdlang_q_unlink | 64 | 208 | 15 | 3632 | 3632 | 248 | 256 |
| PD_Sine_Wave_Tutorial | pdlang | 192 | 200 | pdlang_process > pdlang_q_unlink | 72 | 104 | 15 | 4088 | 4084 | 192 | 200 |
| grstlzr | hvcc | 32 | 184 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 56 | 104 | 15 | 2740 | 2740 | 32 | 184 |
| grstlzr | libpd | 32 | 320 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 88 | 240 | 15 | 8036 | 8036 | 32 | 320 |
| grstlzr | pdlang | 32 | 288 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 96 | 128 | 15 | 8572 | 8572 | 32 | 288 |
| addi_seq | hvcc | 32 | 400 | pdlang_process > pdlang_process_in > pdlang_q_p23 > pdlang_q_p6 > pdlang_q_p10 > pdlang_q_p11 > pdlang_q_ins | 56 | 104 | 19 | 7560 | 7560 | 32 | 408 |
| addi_seq | libpd | 32 | 1032 | pdlang_process > pdlang_process_in > pdlang_q_p12 > pdlang_q_p3 > pdlang_q_ins | 72 | 208 | 17 | 16164 | 16164 | 32 | 856 |
| addi_seq | pdlang | 32 | 536 | pdlang_process > pdlang_process_in > pdlang_q_p12 > pdlang_q_p3 > pdlang_q_ins | 88 | 104 | 17 | 15852 | 15852 | 32 | 484 |
| PdSineOscTest | hvcc | 264 | 272 | pdlang_process > pdlang_q_unlink | 40 | 104 | 15 | 2852 | 2852 | 248 | 256 |
| PdSineOscTest | libpd | 480 | 488 | pdlang_process > pdlang_q_unlink | 72 | 208 | 15 | 5788 | 5788 | 480 | 488 |
| PdSineOscTest | pdlang | 312 | 320 | pdlang_process > pdlang_q_unlink | 88 | 104 | 15 | 4704 | 4704 | 312 | 320 |
| Jet_Engine | hvcc | 168 | 176 | pdlang_process > pdlang_q_unlink | 112 | 96 | 15 | 3164 | 3164 | 168 | 176 |
| Jet_Engine | libpd | 408 | 416 | pdlang_process > pdlang_q_unlink | 144 | 200 | 15 | 9232 | 9232 | 408 | 416 |
| Jet_Engine | pdlang | 360 | 368 | pdlang_process > pdlang_q_unlink | 144 | 96 | 15 | 9552 | 9552 | 360 | 368 |
| improved_PD_template | hvcc | 32 | 112 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 40 | 104 | 15 | 1364 | 1364 | 32 | 112 |
| improved_PD_template | libpd | 32 | 200 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 56 | 208 | 15 | 2368 | 2368 | 32 | 176 |
| improved_PD_template | pdlang | 32 | 136 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 64 | 104 | 15 | 2776 | 2776 | 32 | 136 |
| _Lich_tuplet_trigger_sequencer | hvcc | 176 | 280 | pdlang_process > pdlang_q_p35 > pdlang_q_p9 > pdlang_q_p10 > pdlang_q_ins | 112 | 104 | 23 | 15564 | 15564 | 208 | 312 |
| _Lich_tuplet_trigger_sequencer | libpd | 784 | 1256 | pdlang_process > pdlang_q_p53 > pdlang_q_p57 > pdlang_q_p58 > pdlang_q_p8 > pdlang_q_p9 > pdlang_q_ins | 128 | 240 | 26 | 23220 | 23220 | 808 | 1184 |
| _Lich_tuplet_trigger_sequencer | pdlang | 688 | 1032 | pdlang_process > pdlang_q_p53 > pdlang_q_p57 > pdlang_q_p58 > pdlang_q_p8 > pdlang_q_p9 > pdlang_q_ins | 144 | 128 | 26 | 23996 | 23996 | 704 | 980 |
| Lich_DMTF | hvcc | 16 | 216 | pdlang_process > pdlang_process_in > pdlang_q_ins | 64 | 112 | 15 | 5528 | 5528 | 16 | 224 |
| Lich_DMTF | libpd | 16 | 536 | pdlang_process > pdlang_process_in > pdlang_q_ins | 96 | 240 | 15 | 14856 | 14772 | 16 | 504 |
| Lich_DMTF | pdlang | 16 | 280 | pdlang_process > pdlang_process_in > pdlang_q_ins | 104 | 128 | 15 | 15644 | 15644 | 16 | 292 |
| Roto | hvcc | 32 | 184 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 48 | 104 | 15 | 2156 | 2156 | 32 | 160 |
| Roto | libpd | 32 | 240 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 64 | 208 | 15 | 2996 | 2996 | 32 | 224 |
| Roto | pdlang | 32 | 192 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 72 | 100 | 15 | 3420 | 3420 | 32 | 192 |
| Flanjoe | hvcc | 32 | 216 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 104 | 104 | 15 | 4124 | 4124 | 32 | 232 |
| Flanjoe | libpd | 32 | 376 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 120 | 208 | 15 | 8724 | 8724 | 32 | 392 |
| Flanjoe | pdlang | 32 | 368 | pdlang_process > pdlang_process_in > pdlang_q_p11 | 128 | 104 | 18 | 9400 | 9400 | 32 | 368 |
| Gate_Logic_NOR_Lich_ | hvcc | 88 | 96 | pdlang_process > pdlang_q_unlink | 40 | 104 | 15 | 1652 | 1652 | 88 | 96 |
| Gate_Logic_NOR_Lich_ | libpd | 248 | 256 | pdlang_process > pdlang_q_unlink | 56 | 208 | 15 | 2676 | 2676 | 224 | 232 |
| Gate_Logic_NOR_Lich_ | pdlang | 136 | 144 | pdlang_process > pdlang_q_unlink | 72 | 104 | 15 | 2880 | 2880 | 136 | 144 |
| Gate_Logic_XOR_Lich_ | hvcc | 112 | 120 | pdlang_process > pdlang_q_unlink | 48 | 104 | 15 | 2524 | 2524 | 112 | 120 |
| Gate_Logic_XOR_Lich_ | libpd | 384 | 480 | pdlang_process > pdlang_q_p0 | 56 | 208 | 16 | 6288 | 6288 | 368 | 448 |
| Gate_Logic_XOR_Lich_ | pdlang | 152 | 184 | pdlang_process > pdlang_q_p0 | 72 | 104 | 16 | 4288 | 4288 | 152 | 184 |
| Gate_Logic_AND_Lich_ | hvcc | 88 | 96 | pdlang_process > pdlang_q_unlink | 40 | 104 | 15 | 1644 | 1644 | 88 | 96 |
| Gate_Logic_AND_Lich_ | libpd | 248 | 256 | pdlang_process > pdlang_q_unlink | 56 | 208 | 15 | 2628 | 2628 | 224 | 232 |
| Gate_Logic_AND_Lich_ | pdlang | 136 | 144 | pdlang_process > pdlang_q_unlink | 72 | 104 | 15 | 2844 | 2844 | 136 | 144 |
| Gate_Logic_OR_Lich_ | hvcc | 88 | 96 | pdlang_process > pdlang_q_unlink | 40 | 104 | 15 | 1648 | 1648 | 88 | 96 |
| Gate_Logic_OR_Lich_ | libpd | 248 | 256 | pdlang_process > pdlang_q_unlink | 56 | 208 | 15 | 2620 | 2620 | 224 | 232 |
| Gate_Logic_OR_Lich_ | pdlang | 136 | 144 | pdlang_process > pdlang_q_unlink | 72 | 104 | 15 | 2836 | 2836 | 136 | 144 |
| _LICH_ADSR_envelope | hvcc | 32 | 184 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 48 | 104 | 15 | 2656 | 2656 | 32 | 184 |
| _LICH_ADSR_envelope | libpd | 32 | 320 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 64 | 240 | 15 | 4324 | 4324 | 32 | 312 |
| _LICH_ADSR_envelope | pdlang | 32 | 224 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 80 | 128 | 15 | 4872 | 4872 | 32 | 224 |
| Gate_Logic_NAND_Lich_ | hvcc | 88 | 96 | pdlang_process > pdlang_q_unlink | 40 | 104 | 15 | 1648 | 1648 | 88 | 96 |
| Gate_Logic_NAND_Lich_ | libpd | 248 | 256 | pdlang_process > pdlang_q_unlink | 56 | 208 | 15 | 2668 | 2668 | 224 | 232 |
| Gate_Logic_NAND_Lich_ | pdlang | 136 | 144 | pdlang_process > pdlang_q_unlink | 72 | 104 | 15 | 2872 | 2872 | 136 | 144 |
| Gate_Logic_XNOR_Lich_ | hvcc | 112 | 120 | pdlang_process > pdlang_q_unlink | 48 | 104 | 15 | 2528 | 2528 | 112 | 120 |
| Gate_Logic_XNOR_Lich_ | libpd | 384 | 480 | pdlang_process > pdlang_q_p0 | 56 | 208 | 16 | 6364 | 6364 | 368 | 448 |
| Gate_Logic_XNOR_Lich_ | pdlang | 152 | 184 | pdlang_process > pdlang_q_p0 | 72 | 104 | 16 | 4320 | 4320 | 152 | 184 |
| _LICH_VCA_and_LFO_vibratto | hvcc | 32 | 184 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 48 | 104 | 15 | 2516 | 2516 | 32 | 184 |
| _LICH_VCA_and_LFO_vibratto | libpd | 32 | 344 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 80 | 240 | 15 | 4684 | 4684 | 32 | 352 |
| _LICH_VCA_and_LFO_vibratto | pdlang | 32 | 272 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 96 | 128 | 15 | 5068 | 5076 | 32 | 256 |
| MagusCVTrigger | hvcc | 128 | 184 | pdlang_process > pdlang_q_p2 > pdlang_q_ins | 48 | 104 | 23 | 7356 | 7356 | 128 | 184 |
| MagusCVTrigger | libpd | 624 | 848 | pdlang_process > pdlang_q_p0 > pdlang_q_p1 > pdlang_q_ins | 64 | 208 | 25 | 10368 | 10368 | 584 | 768 |
| MagusCVTrigger | pdlang | 152 | 248 | pdlang_process > pdlang_q_p0 > pdlang_q_p1 > pdlang_q_ins | 72 | 104 | 25 | 7648 | 7648 | 136 | 244 |
| ACID_Groovebox | hvcc | 168 | 312 | pdlang_process > pdlang_q_p13 > pdlang_q_p6 | 96 | 104 | 21 | 8280 | 8280 | 168 | 216 |
| ACID_Groovebox | libpd | 464 | 640 | pdlang_process > pdlang_q_t6 > pdlang_q_p5 > pdlang_q_p6 | 144 | 240 | 19 | 18024 | 18024 | 496 | 608 |
| ACID_Groovebox | pdlang | 368 | 456 | pdlang_process > pdlang_q_p5 > pdlang_q_p6 | 144 | 128 | 20 | 18168 | 18168 | 416 | 464 |
| PhaseClocks | hvcc | 16 | 96 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 40 | 128 | 15 | 2620 | 2620 | 16 | 88 |
| PhaseClocks | libpd | 16 | 216 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 64 | 240 | 15 | 4096 | 4096 | 16 | 200 |
| PhaseClocks | pdlang | 16 | 176 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 80 | 128 | 15 | 4600 | 4600 | 16 | 176 |
| messydelay | hvcc | 32 | 344 | pdlang_process > pdlang_process_in > pdlang_q_p5 > pdlang_q_p6 > pdlang_q_p8 > pdlang_q_ins | 112 | 104 | 30 | 11244 | 11244 | 32 | 344 |
| messydelay | libpd | 32 | 1040 | pdlang_process > pdlang_process_in > pdlang_q_p0 > pdlang_q_ins | 136 | 208 | 16 | 10796 | 10796 | 32 | 960 |
| messydelay | pdlang | 32 | 592 | pdlang_process > pdlang_process_in > pdlang_q_p0 > pdlang_q_ins | 144 | 104 | 16 | 11516 | 11516 | 32 | 556 |
| Cloud_Delay | hvcc | 32 | 192 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 96 | 104 | 15 | 3012 | 3012 | 32 | 168 |
| Cloud_Delay | libpd | 32 | 288 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 104 | 208 | 15 | 5388 | 5388 | 32 | 344 |
| Cloud_Delay | pdlang | 32 | 232 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 112 | 104 | 15 | 5864 | 5864 | 32 | 280 |
| PD_Phaser | hvcc | 32 | 240 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 64 | 104 | 15 | 3216 | 3216 | 32 | 200 |
| PD_Phaser | libpd | 32 | 320 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 104 | 208 | 15 | 4432 | 4432 | 32 | 296 |
| PD_Phaser | pdlang | 32 | 264 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 120 | 104 | 15 | 4964 | 4964 | 32 | 248 |
| _LICH_2LFO_GATER | hvcc | 32 | 256 | pdlang_process > pdlang_process_in > pdlang_q_ins | 48 | 104 | 15 | 4408 | 4408 | 32 | 256 |
| _LICH_2LFO_GATER | libpd | 32 | 648 | pdlang_process > pdlang_process_in > pdlang_q_p0 > pdlang_q_ins | 96 | 240 | 16 | 7216 | 7216 | 32 | 600 |
| _LICH_2LFO_GATER | pdlang | 32 | 400 | pdlang_process > pdlang_process_in > pdlang_q_p0 > pdlang_q_ins | 96 | 128 | 16 | 8184 | 8184 | 32 | 404 |
| _LICH_Margot_Chorus | hvcc | 32 | 352 | pdlang_process > pdlang_process_in > pdlang_q_p10 > pdlang_q_ins | 88 | 104 | 17 | 10144 | 10144 | 32 | 296 |
| _LICH_Margot_Chorus | libpd | 32 | 1048 | pdlang_process > pdlang_process_in > pdlang_q_p0 > pdlang_q_ins | 136 | 240 | 17 | 14912 | 14912 | 32 | 976 |
| _LICH_Margot_Chorus | pdlang | 32 | 688 | pdlang_process > pdlang_process_in > pdlang_q_p0 > pdlang_q_ins | 136 | 128 | 17 | 16424 | 16424 | 32 | 660 |
| FlynnsFrontier | hvcc | 32 | 304 | pdlang_process > pdlang_process_in > pdlang_q_p26 > pdlang_q_p27 > pdlang_q_p28 > pdlang_q_p29 > pdlang_q_ins | 112 | 104 | 23 | 12936 | 12936 | 32 | 296 |
| FlynnsFrontier | libpd | 32 | 2088 | pdlang_process > pdlang_process_in > pdlang_q_run > pdlang_q_p2 > pdlang_q_p3 > pdlang_q_ins | 112 | 240 | 19 | 21992 | 21992 | 32 | 1872 |
| FlynnsFrontier | pdlang | 32 | 956 | pdlang_process > pdlang_process_in > pdlang_q_run > pdlang_q_p4 > pdlang_q_p3 > pdlang_q_ins | 112 | 124 | 19 | 20432 | 20428 | 32 | 904 |
| Granular_Delay | hvcc | 32 | 216 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 56 | 104 | 15 | 3616 | 3616 | 32 | 184 |
| Granular_Delay | libpd | 32 | 328 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 96 | 208 | 15 | 6668 | 6668 | 32 | 320 |
| Granular_Delay | pdlang | 32 | 264 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 104 | 104 | 15 | 7104 | 7104 | 32 | 256 |
| sawcv8stamp | hvcc | 32 | 184 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 56 | 104 | 15 | 2428 | 2428 | 32 | 176 |
| sawcv8stamp | libpd | 32 | 312 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 72 | 208 | 15 | 4532 | 4532 | 32 | 296 |
| sawcv8stamp | pdlang | 32 | 264 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 80 | 104 | 15 | 4908 | 4908 | 32 | 240 |
| sawcvstnoamp | hvcc | 32 | 184 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 56 | 104 | 15 | 2312 | 2312 | 32 | 184 |
| sawcvstnoamp | libpd | 32 | 304 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 72 | 208 | 15 | 4340 | 4340 | 32 | 288 |
| sawcvstnoamp | pdlang | 32 | 240 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 80 | 104 | 15 | 4700 | 4700 | 32 | 224 |
| Filtremolo | hvcc | 32 | 232 | pdlang_process > pdlang_process_in > pdlang_q_p5 > pdlang_q_ins | 56 | 104 | 17 | 4636 | 4636 | 32 | 232 |
| Filtremolo | libpd | 32 | 584 | pdlang_process > pdlang_process_in > pdlang_q_p8 > pdlang_q_p9 > pdlang_q_ins | 88 | 240 | 18 | 7664 | 7664 | 32 | 520 |
| Filtremolo | pdlang | 32 | 404 | pdlang_process > pdlang_process_in > pdlang_q_p8 > pdlang_q_p9 > pdlang_q_ins | 96 | 124 | 18 | 8136 | 8136 | 32 | 384 |
| FmPerc | hvcc | 128 | 272 | pdlang_process > pdlang_q_p13 > pdlang_q_p16 | 48 | 104 | 18 | 4228 | 4228 | 120 | 200 |
| FmPerc | libpd | 240 | 328 | pdlang_process > pdlang_q_p2 | 80 | 240 | 17 | 9628 | 9624 | 232 | 304 |
| FmPerc | pdlang | 192 | 296 | pdlang_process > pdlang_q_p2 | 88 | 128 | 17 | 10520 | 10528 | 192 | 280 |
| Kick_Drum | hvcc | 128 | 184 | pdlang_process > pdlang_q_p13 | 80 | 104 | 17 | 3984 | 3984 | 120 | 176 |
| Kick_Drum | libpd | 232 | 320 | pdlang_process > pdlang_q_p3 | 88 | 240 | 17 | 9612 | 9612 | 240 | 296 |
| Kick_Drum | pdlang | 192 | 296 | pdlang_process > pdlang_q_p3 | 104 | 128 | 17 | 10844 | 10844 | 192 | 264 |
| FmDroneDelay | hvcc | 136 | 224 | pdlang_process > pdlang_q_p7 | 80 | 104 | 16 | 4892 | 4892 | 144 | 216 |
| FmDroneDelay | libpd | 336 | 416 | pdlang_process > pdlang_q_p4 | 104 | 240 | 16 | 10240 | 10240 | 360 | 432 |
| FmDroneDelay | pdlang | 232 | 320 | pdlang_process > pdlang_q_p4 | 112 | 128 | 18 | 10852 | 10852 | 240 | 328 |
| Encrypter | hvcc | 32 | 312 | pdlang_process > pdlang_process_in > pdlang_q_p15 > pdlang_q_unlink | 144 | 104 | 21 | 13644 | 13644 | 32 | 280 |
| Encrypter | libpd | 32 | 920 | pdlang_process > pdlang_process_in > pdlang_q_p7 > pdlang_q_ins | 128 | 240 | 16 | 14924 | 14924 | 32 | 832 |
| Encrypter | pdlang | 32 | 552 | pdlang_process > pdlang_process_in > pdlang_q_p7 > pdlang_q_ins | 136 | 128 | 16 | 16632 | 16628 | 32 | 548 |
| Harmonic_Sweep | hvcc | 32 | 336 | pdlang_process > pdlang_process_in > pdlang_q_p22 > pdlang_q_p23 > pdlang_q_p24 > pdlang_q_ins | 144 | 104 | 24 | 14136 | 14136 | 32 | 312 |
| Harmonic_Sweep | libpd | 32 | 992 | pdlang_process > pdlang_process_in > pdlang_q_p13 > pdlang_q_ins | 104 | 240 | 16 | 24248 | 24228 | 32 | 888 |
| Harmonic_Sweep | pdlang | 32 | 540 | pdlang_process > pdlang_process_in > pdlang_q_p13 > pdlang_q_ins | 128 | 124 | 17 | 23748 | 23724 | 32 | 520 |
| Desktop_Sampler | hvcc | 32 | 168 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 64 | 96 | 15 | 2016 | 2016 | 32 | 168 |
| Desktop_Sampler | libpd | 32 | 288 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 72 | 224 | 15 | 4612 | 4612 | 32 | 296 |
| Desktop_Sampler | pdlang | 32 | 240 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 96 | 120 | 15 | 5048 | 5048 | 32 | 232 |
| PD_Sampler_Looper_tutorial | hvcc | 32 | 256 | pdlang_process > pdlang_process_in > pdlang_q_p1 > pdlang_q_ins | 48 | 96 | 16 | 2924 | 2924 | 32 | 248 |
| PD_Sampler_Looper_tutorial | libpd | 32 | 528 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 64 | 224 | 15 | 5368 | 5364 | 32 | 536 |
| PD_Sampler_Looper_tutorial | pdlang | 32 | 240 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 80 | 120 | 15 | 4808 | 4808 | 32 | 248 |
| MonoLooper | hvcc | 32 | 256 | pdlang_process > pdlang_process_in > pdlang_q_p1 > pdlang_q_ins | 48 | 104 | 16 | 3524 | 3524 | 32 | 248 |
| MonoLooper | libpd | 32 | 536 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 64 | 240 | 15 | 6080 | 6076 | 32 | 536 |
| MonoLooper | pdlang | 32 | 248 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 80 | 128 | 15 | 5472 | 5472 | 32 | 240 |
| GlitchyMonoLooper | hvcc | 32 | 256 | pdlang_process > pdlang_process_in > pdlang_q_p25 > pdlang_q_ins | 56 | 104 | 16 | 4684 | 4684 | 32 | 248 |
| GlitchyMonoLooper | libpd | 32 | 528 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 80 | 240 | 15 | 6784 | 6784 | 32 | 536 |
| GlitchyMonoLooper | pdlang | 32 | 248 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 88 | 124 | 15 | 6316 | 6316 | 32 | 240 |
| Quad_LFO | hvcc | 208 | 224 | pdlang_process > pdlang_q_ins | 40 | 104 | 15 | 4948 | 4948 | 168 | 184 |
| Quad_LFO | libpd | 248 | 504 | pdlang_process > pdlang_q_p0 > pdlang_q_ins | 64 | 208 | 21 | 9564 | 9564 | 248 | 456 |
| Quad_LFO | pdlang | 208 | 296 | pdlang_process > pdlang_q_p0 > pdlang_q_ins | 80 | 104 | 21 | 9760 | 9760 | 200 | 292 |
| EggBeater | hvcc | 32 | 168 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 48 | 104 | 15 | 3308 | 3308 | 32 | 160 |
| EggBeater | libpd | 32 | 264 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 88 | 240 | 15 | 5456 | 5456 | 32 | 256 |
| EggBeater | pdlang | 32 | 192 | pdlang_process > pdlang_process_in > pdlang_q_unlink | 96 | 128 | 15 | 5928 | 5928 | 32 | 192 |
| quadsine | hvcc | 224 | 288 | pdlang_process > pdlang_q_p10 > pdlang_q_p11 > pdlang_q_p13 > pdlang_q_ins | 128 | 104 | 19 | 7576 | 7576 | 184 | 240 |
| quadsine | libpd | 448 | 768 | pdlang_process > pdlang_q_p1 > pdlang_q_p2 > pdlang_q_ins | 160 | 208 | 17 | 11500 | 11500 | 424 | 680 |
| quadsine | pdlang | 352 | 528 | pdlang_process > pdlang_q_p1 > pdlang_q_p2 > pdlang_q_ins | 160 | 104 | 17 | 12592 | 12592 | 344 | 524 |
| Fascination_II | hvcc | 728 | 952 | pdlang_process > pdlang_q_p23 > pdlang_q_p25 > pdlang_q_p27 > pdlang_q_p30 > pdlang_q_p31 | 144 | 104 | 27 | 20860 | 20860 | 696 | 912 |
| Fascination_II | libpd | 2488 | 2912 | pdlang_process > pdlang_q_p44 > pdlang_q_p46 > pdlang_q_p48 > pdlang_q_p49 > pdlang_q_p51 > pdlang_q_ins | 160 | 248 | 32 | 43096 | 43096 | 2480 | 2856 |
| Fascination_II | pdlang | 2408 | 2712 | pdlang_process > pdlang_q_p44 > pdlang_q_p46 > pdlang_q_p48 > pdlang_q_p49 > pdlang_q_p51 > pdlang_q_p52 | 168 | 128 | 32 | 45320 | 45320 | 2416 | 2704 |
| TralfamadorianDelay | hvcc | 32 | 536 | pdlang_process > pdlang_process_in > pdlang_q_run > pdlang_q_p16 > pdlang_q_p17 > pdlang_q_p19 > pdlang_q_ins | 160 | 104 | 26 | 19580 | 19580 | 32 | 544 |
| TralfamadorianDelay | libpd | 32 | 1368 | pdlang_process > pdlang_process_in > pdlang_q_run > pdlang_q_p4 > pdlang_q_ins | 160 | 248 | 19 | 19828 | 19828 | 32 | 1304 |
| TralfamadorianDelay | pdlang | 32 | 620 | pdlang_process > pdlang_process_in > pdlang_q_p1 > pdlang_q_ins | 176 | 132 | 18 | 19512 | 19512 | 32 | 604 |
| gamAray | hvcc | 32 | 400 | pdlang_process > pdlang_process_in > pdlang_q_p0 > pdlang_q_ins | 168 | 104 | 16 | 6512 | 6512 | 32 | 376 |
| gamAray | libpd | 32 | 832 | pdlang_process > pdlang_process_in > pdlang_q_p0 > pdlang_q_ins | 208 | 240 | 16 | 15776 | 15776 | 32 | 784 |
| gamAray | pdlang | 32 | 528 | pdlang_process > pdlang_process_in > pdlang_q_p0 > pdlang_q_ins | 224 | 128 | 16 | 15772 | 15772 | 32 | 548 |
| modulAtron | hvcc | 32 | 272 | pdlang_process > pdlang_process_in > pdlang_q_p2 > pdlang_q_p3 > pdlang_q_ins | 64 | 104 | 19 | 5536 | 5536 | 32 | 272 |
| modulAtron | libpd | 32 | 528 | pdlang_process > pdlang_process_in > pdlang_q_p2 > pdlang_q_ins | 112 | 240 | 18 | 7920 | 7920 | 32 | 480 |
| modulAtron | pdlang | 32 | 344 | pdlang_process > pdlang_process_in > pdlang_q_p2 > pdlang_q_ins | 120 | 128 | 18 | 8056 | 8056 | 32 | 356 |
| Pluck | hvcc | 16 | 184 | pdlang_process > pdlang_process_in > pdlang_q_ins | 96 | 104 | 15 | 5196 | 5196 | 16 | 192 |
| Pluck | libpd | 16 | 1080 | pdlang_process > pdlang_process_in > pdlang_q_ins | 120 | 240 | 15 | 15928 | 15928 | 16 | 1072 |
| Pluck | pdlang | 16 | 264 | pdlang_process > pdlang_process_in > pdlang_q_ins | 128 | 128 | 15 | 15672 | 15672 | 16 | 276 |
| FmDronePoly | hvcc | 176 | 296 | pdlang_process > pdlang_q_p18 > pdlang_q_p24 > pdlang_q_p26 > pdlang_q_p27 | 96 | 104 | 28 | 12796 | 12796 | 176 | 296 |
| FmDronePoly | libpd | 600 | 768 | pdlang_process > pdlang_q_p10 > pdlang_q_p11 > pdlang_q_p13 | 104 | 240 | 22 | 20200 | 20200 | 592 | 752 |
| FmDronePoly | pdlang | 440 | 728 | pdlang_process > pdlang_q_run > pdlang_q_p10 > pdlang_q_p11 > pdlang_q_p13 | 112 | 128 | 23 | 23420 | 23420 | 440 | 720 |
| _Lich_Polysequencer | hvcc | 1328 | 1608 | pdlang_process > pdlang_q_p90 > pdlang_q_p100 > pdlang_q_p102 > pdlang_q_ins | 128 | 104 | 26 | 57560 | 57560 | 1384 | 1616 |
| _Lich_Polysequencer | libpd | 248 | 3896 | pdlang_process > pdlang_q_run > pdlang_q_p29 > pdlang_q_p30 > pdlang_q_p31 > pdlang_q_ins | 120 | 248 | 49 | 102812 | 102812 | 296 | 4208 |
| _Lich_Polysequencer | pdlang | 248 | 3204 | pdlang_process > pdlang_q_run > pdlang_q_p29 > pdlang_q_p30 > pdlang_q_p31 > pdlang_q_ins | 128 | 132 | 47 | 98848 | 98844 | 264 | 3556 |
| Karl_bird_generator | hvcc | 32 | 544 (unbounded: 4 cycle(s)) | pdlang_process > pdlang_process_in > pdlang_q_p4 > pdlang_q_r2 > pdlang_q_r3 > pdlang_q_ins | 80 | 104 | 23 | 23880 | 23880 | 32 | 472 (unbounded: 4 cycle(s)) |
| Karl_bird_generator | libpd | 32 | 2960 (unbounded: 7 cycle(s)) | pdlang_process > pdlang_process_in > pdlang_q_p1 > pdlang_q_r8 > pdlang_q_r9 > pdlang_q_ins | 120 | 240 | 42 | 137080 | 137080 | 32 | 2840 (unbounded: 7 cycle(s)) |
| Karl_bird_generator | pdlang | 32 | 704 (unbounded: 7 cycle(s)) | pdlang_process > pdlang_process_in > pdlang_q_p1 > pdlang_q_r4 > pdlang_q_r5 > pdlang_q_r6 > pdlang_q_ins | 128 | 128 | 41 | 105052 | 105052 | 32 | 668 (unbounded: 7 cycle(s)) |
| _Lich_Randelope | hvcc | 32 | 336 (unbounded: 2 cycle(s)) | pdlang_process > pdlang_process_in > pdlang_q_p12 > pdlang_q_p14 > pdlang_q_ins | 56 | 104 | 23 | 9752 | 9752 | 32 | 336 (unbounded: 2 cycle(s)) |
| _Lich_Randelope | libpd | 32 | 1272 (unbounded: 2 cycle(s)) | pdlang_process > pdlang_process_in > pdlang_q_r0 > pdlang_q_ins | 72 | 240 | 19 | 16428 | 16388 | 32 | 1184 (unbounded: 2 cycle(s)) |
| _Lich_Randelope | pdlang | 32 | 440 (unbounded: 2 cycle(s)) | pdlang_process > pdlang_process_in > pdlang_q_r0 > pdlang_q_ins | 88 | 128 | 18 | 13864 | 13832 | 32 | 404 (unbounded: 2 cycle(s)) |

Unbounded chains (the cycles and indirect calls reachable from each root; the chain above sums one pass):

- Karl_bird_generator hvcc `pdlang_process`: cycle pdlang_q_r0 > pdlang_q_r0; cycle pdlang_q_r1 > pdlang_q_r1; cycle pdlang_q_r2 > pdlang_q_r3 > pdlang_q_r2; cycle pdlang_q_r4 > pdlang_q_r4
- Karl_bird_generator libpd `pdlang_process`: cycle pdlang_q_r0 > pdlang_q_r0 + pdlang_q_r1; cycle pdlang_q_r10 > pdlang_q_r10 + pdlang_q_r11; cycle pdlang_q_r12 > pdlang_q_r12 + pdlang_q_r13; cycle pdlang_q_r14 > pdlang_q_r15 > pdlang_q_r14 + pdlang_q_r16 pdlang_q_r17; cycle pdlang_q_r2 > pdlang_q_r2 + pdlang_q_r3; cycle pdlang_q_r4 > pdlang_q_r5 > pdlang_q_r4 + pdlang_q_r6 pdlang_q_r7; cycle pdlang_q_r8 > pdlang_q_r8 + pdlang_q_r9
- Karl_bird_generator pdlang `pdlang_process`: cycle pdlang_q_r0 > pdlang_q_r0 + pdlang_q_r1; cycle pdlang_q_r10 > pdlang_q_r10 + pdlang_q_r11; cycle pdlang_q_r12 > pdlang_q_r12 + pdlang_q_r13; cycle pdlang_q_r14 > pdlang_q_r15 > pdlang_q_r14 + pdlang_q_r16 pdlang_q_r17; cycle pdlang_q_r2 > pdlang_q_r2 + pdlang_q_r3; cycle pdlang_q_r4 > pdlang_q_r5 > pdlang_q_r4 + pdlang_q_r6 pdlang_q_r7; cycle pdlang_q_r8 > pdlang_q_r8 + pdlang_q_r9
- _Lich_Randelope hvcc `pdlang_process`: cycle pdlang_q_r0 > pdlang_q_r0; cycle pdlang_q_r1 > pdlang_q_r1
- _Lich_Randelope libpd `pdlang_process`: cycle pdlang_q_r0 > pdlang_q_r0; cycle pdlang_q_r1 > pdlang_q_r1
- _Lich_Randelope pdlang `pdlang_process`: cycle pdlang_q_r0 > pdlang_q_r0; cycle pdlang_q_r1 > pdlang_q_r1

(A cycle `a > a + b c` is a group of functions that reach one another, named by its shortest cycle through its
first function; the other functions of the group follow the `+`.)

**Left.** A stack measured on the pedal (painting the stack and reading its high-water mark after a run) has not
been taken, and the OWL's budget for a patch's stack is not known here. Both are needed before these numbers can
become a bar. The frames of external callees are not counted: libm and the `__aeabi_*` helpers are linked from the
toolchain's archives, and the host wrapper's functions from OwlProgram. The queue's re-entrant procedures have no
static bound.
