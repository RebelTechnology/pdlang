# OWL profiling: every measurement of pdlang on the OWL pedal (Cortex-M4)

All the performance data we have for the OWL target, in one place. It has two kinds of numbers, and they are kept
apart:

- **Pedal measurements** (sections 2 to 4 and section 8), taken by the operator on real hardware. These are the
  only Cortex-M4 numbers that count as measured. Section 8 is the latest full run (cycle 171): on-device
  cycles/sample and, for the first time, on-device audio parity (USB capture).
- **Static estimates** (section 5), produced in the build image without hardware: `llvm-mca -mcpu=cortex-m4`,
  soft-float call counts and thumbv7em `.text`. They are upper or lower bounds and never a cycle count.

`docs/BENCH.md` has the full method and the x86-64 numbers for each change. This file summarises the Cortex-M4 side
and points there. Update it whenever a new pedal run or a new Cortex-M4 estimate comes in.

## 1. Method

**Pedal runs (operator).**
- Each patch is built with the OwlProgram flow (`pdlang -c` object, the operator's OwlProgram wrapper) and loaded onto
  the OWL pedal. The CPU and memory figures are the ones the pedal reports.
- "Library sysex" is the OWL patch library's own build. These are server builds made with an hvcc **older than 0.17.3**.
  For Wavefolder, the only patch built both ways, the library build reads 93% and a local hvcc 0.17.3 build 70%.
  - A device claim for G4 (hvcc mode at least as fast as hvcc) needs local hvcc 0.17.3 builds of the same patches,
    not the library's builds.
- The wrapper registers parameters itself. When a patch declares no `@owl` parameters, it falls back to Channel-A..
  (all of A..H before 2026-11-11, A..E after). This is because `pdlang_param_info` does not list plain `receive`s.
  Parameter counts are therefore not pdlang's.
- Memory figures are not comparable with the library's. pdlang's include the delay lines. For example, Cloud_Delay
  `delwrite~ 5000` is about 960 KB, and pdlang reports 971,000 B. The library's 7,864 B leaves hvcc's delay buffers out.
- Run-to-run spread: the same library build read 81/82%, 109/106%, 45/42% and 42/40% on two days. Treat differences
  of up to about 3 points as noise.
- **CPU % is a cycle count.** OwlProgram defines `ARM_CYCLES_PER_SAMPLE = 168000000 / AUDIO_SAMPLINGRATE` (168 MHz /
  48 kHz), so 100% is 3,500 Cortex-M4 cycles per sample and **1% is 35 cycles per sample** (operator, 2026-11-11). One
  point of noise is about 35 cycles. Every "cycles" figure derived from a pedal % below is this conversion.

**Native host (operator).** The same patch is built for native arm64 and timed in ns/frame (best of 5), with the
parameters sent every block or only on change.

**LLVM simulation (operator).** Used to estimate the effect of flags pdlang does not have yet:
1. take pdlang's `-O2` IR;
2. add the change (for example fast-math flags on every float operation plus clang's fast-math function attributes);
3. run `opt -O2`, then `llc` for Cortex-M4.

Without the change, this path gives the same CPU and object size as pdlang's own output.

**Profiling rule for every performance item (operator, 2026-11-06).**
- Measure on native patch builds: the patch linked into a real host, as OwlProgram builds it, plus a native x86-64 or
  arm64 host.
- Use LLVM's tools: `perf` or the Cortex-M cycle counter, `llvm-mca`, optimisation remarks, `llvm-objdump` /
  `llvm-size`.
- Record the commands so the operator can repeat them on OWL: CI cannot run on the device, the operator runs the pedal (D6). `perf` is not
  in the image yet (B8).

## 2. ACID_Groovebox (`acidmachine-osm.pd`, 2 `vcf~`, 5 parameters)

This was the first patch measured on the pedal, during the host-message-queue work (B115). All 5 parameters were sent
every block.

| Date, project master | Library | hvcc mode -O2 | pdlang mode -O2 | libpd mode -O2 |
|---|---|---|---|---|
| 2026-11-06 (before B115) | 46%, 7,032 B | "pdlang" 65%, 8,744 B (mode not recorded; 8,744 B is hvcc mode's later size) | - | - |
| 2026-11-10, before the queue fix | 46% | 75% | 260% | - |
| 2026-11-10, 7dd2348b (cycle 133) | 46% | 39%, 8,744 B, 29,044 B binary | 64%, 10,024 B, 32,900 B | 68%, 10,024 B, 33,972 B |
| 2026-11-11, after cycles 134-142 | 46% | 39% | 41% | - |

**At `-O0` (2026-11-10):**
- hvcc mode: 41%, 35,956 B binary.
- pdlang mode: 42,344 B binary. It did not start until a bug in OwlProgram's linker script was fixed (not pdlang's).
  With the fixed script it runs at 69%, 10,024 B.

**Native arm64, 2026-11-10 at 7dd2348b (ns/frame, best of 5):**

| Build | Parameters every block | Parameters on change |
|---|---|---|
| hvcc reference | 19.3 | 14.4 |
| hvcc mode -O2 | 20.2 | 18.7 |
| pdlang mode -O2 | 30.2 | 28.7 |
| libpd mode -O2 | 32.7 | 31.8 |

- The gap between the two columns fell from 20 or more ns to 1-2 ns, so the per-message cost is gone (B115).
- The pd modes were still about 10 ns/frame above hvcc mode natively, where double maths is free: Pd's slower kernels.

**Operator's analysis at 7dd2348b.**
- Every double operation in the shipped `-O2` IR was replaced by a counting call; the output was unchanged (RMS 0.1369).
- The count was about 8 double operations per frame: per `vcf~`, 1 `f2d`, 2 `dadd`, 1 `d2f`, from Pd's tabfudge.
- Each one is a software call on the M4. The operator estimated about 400+ cycles per frame out of a budget of about
  3,500. This is an estimate, not a measurement. Section 4's derived 94-160 cycles per call would make it about
  750-1,300 cycles per sample.
- This led to B123: `vcf~`'s table index without double, built in cycles 136 and 138.

**Fast-math simulation, 2026-11-10 at 7dd2348b (the LLVM path in section 1):**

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
- This is what B119 (a user `-ffast-math` flag) requires: keep the table-trick operations exact in the pd modes, or
  refuse the flag there.

## 3. The OWL library patches on the pedal

Two runs, both reported on 2026-11-11:
- **Run 1** was at project master 7dd2348b (cycle 133), the same tree as section 2's 2026-11-10 row.
- **Run 2** was after cycles 134-142: `vcf~` without double (cycles 136 and 138), `vd~` in float in pdlang mode (cycle
  139), the block loops (cycles 140 and 141), SLP off (cycle 142). The operator did not state the commit; cycle 142's
  accept is 2007dc70.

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
  - It is now the fastest build on Granular_Delay, Cloud_Delay, PD_Phaser, Margot Chorus and Wavefolder.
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
  Cloud_Delay, which has no `@owl` declaration, so the wrapper's fallback registers 5 (B68: plain `receive`s are not in
  `pdlang_param_info`).
- **Refusals:** the 3 refused patches are refused in hvcc mode and in pdlang mode (libpd mode was not built); hvcc
  itself accepts all three.
  The causes are `MIDI_SIGNAL_REFUSAL` (FmDronePoly) and `PARAM_SIGNAL_REFUSAL` (TralfamadorianDelay, Pluck). The
  backlog item is B-OP7.

**Run 1's explanation of the `vd~` cost (operator).**
- On a 4-`vd~` patch, pdlang mode did 44 double operations per frame against 0.5 in hvcc mode. All 44 were in the
  `vd~`, 11 per sample each.
- The cause is Pd's `sigvd_perform`, which writes `0.1666667f * (1.-frac)`: `1.` is a double literal, so the whole
  term is computed in double.
- This led to B125, the deviation `vd-float` in pdlang mode (cycle 139). libpd mode keeps Pd's double.

## 4. What the pedal confirmed about the static estimates

Pedal cycles are the CPU % times 35 (section 1).

| Change (cycle) | Static estimate (section 5), cycles per sample | Pedal, pdlang mode, run 1 -> 2 | Pedal cycles per sample, run 1 -> 2 |
|---|---|---|---|
| `vd~` in float (139) | Cloud_Delay loop >= 601 + 44 soft-float calls -> 464, no calls | Cloud_Delay 160 -> 38% | 5,600 -> 1,330 |
| `vcf~` without double (136, 138) | Jet_Engine 777 + 10 calls -> 718 (+ 2 `fminf`); 8 calls fewer in 136 | Jet_Engine 133 -> 47% | 4,655 -> 1,645 |
| pdlang block loop (141) | ACID_Groovebox 1,140 -> 751 (upper estimate) | ACID_Groovebox 64 -> 41% (with 136 and 138) | 2,240 -> 1,435 |

Derived from these (arithmetic on the rows above, not separate measurements):
- **Cost of a soft-double call on the pedal.**
  - Cloud_Delay lost 4,270 cycles per sample for 44 calls and 137 loop cycles, which is about **94 cycles per call**
    (mostly `dadd` / `dmul` / conversions).
  - Jet_Engine lost 3,010 cycles for 18 calls (`f2d`, `dadd`, `ddiv`, `dsub`, `d2f`) and about 67 loop cycles, which
    is about **160 cycles per call**. Its calls include a `ddiv`.
  - That is why soft double dominated: 44 calls at about 94 cycles is 4,100 of the 3,500-cycle budget.
- **The static loop estimate is well below the pedal.** After run 2 the measured cycles are 2.9x the llvm-mca loop
  figure on Cloud_Delay (1,330 vs 464), 2.3x on Jet_Engine (1,645 vs 718) and 1.9x on ACID_Groovebox (1,435 vs 751).
  hvcc mode's ACID_Groovebox is 1.5x (39% = 1,365 vs cycle 134's 928).
  - llvm-mca leaves out the calls it cannot see (`fminf`), memory wait states (flash, and SDRAM for large delay lines:
    Cloud_Delay's are about 960 KB) and the wrapper's own per-sample work. Which of these makes up the gap is not
    measured.
  - So llvm-mca ranks changes well, but its absolute cycles undercount by about 2-3x on the pedal.

No individual change has been measured alone on the pedal: run 2 measured cycles 134-142 together.

## 5. Static Cortex-M4 estimates (no hardware)

Every row is from `docs/BENCH.md` (the section named) and its evidence directory, which holds the exact commands.

**How these figures are made:**
- `llvm-mca -mcpu=cortex-m4` (LLVM 23.1.4, 100 iterations) on the per-sample loop.
- It drops taken branches and cannot see into `bl` calls. So a figure "+ N calls" is the loop without the calls'
  bodies (a lower bound).
- A block-loop figure counts every block of the loop once (an upper estimate).

| Cycle, change | Row | Estimate | Evidence |
|---|---|---|---|
| 116, queue searches re-rolled (32-bit Arm) | FascinationMachine I-IV hvcc-mode `.text` | 52418 -> 27458, 60306 -> 28970, 60402 -> 29914, 51034 -> 28162 B (hvcc's patch part 42304, 46804, 38800, 42528) | `35ea9b65:harness/evidence/fmtext-cycle116/` |
| 121, hvcc-mode queue as hvcc's | ACID_Groovebox `.text` | 10776 -> 11064 B, ctx 7584 B | `35ea9b65:harness/evidence/hvqueue-cycle121/` |
| 123, pdlang sample clock | `pdlang_q_ins` | 124 -> 96 instructions, 7 -> 0 soft-double calls | `35ea9b65:harness/evidence/pdclock-cycle123/` |
| 127, fma split vs fused | `*~` -> `+~` pair | split 3.0, fused 5.0 cycles per pair (D-OP5: pdlang splits) | `35ea9b65:harness/evidence/pdfma-cycle127/` |
| 134, block-loop prototype (not merged) | ACID_Groovebox hvcc / libpd mode | 928 -> 491, 1877 -> 743 cycles per sample | `35ea9b65:harness/evidence/blockeval-cycle134/` |
| 134, block-loop prototype | FascinationMachine II hvcc mode | 1714 -> 1638 | same |
| 135, per-object `osc~` (K6) | constant `osc~ 440` / `osc~ 10` | 20.75 / 47.51 cycles per sample (libpd mode 47.51) | `35ea9b65:harness/evidence/oscchoice-cycle135/` |
| 136, `vcf~` tabfudge without double | one `vcf~` | 96 + 4 calls -> 92 (fast arm), 231 (integer arm) | `35ea9b65:harness/evidence/pdvcfint-cycle136/` |
| 136 | Jet_Engine / Fascination_III soft-float calls, pdlang mode | 18 -> 10 / 52 -> 44 | same |
| 138, `vcf~` qinv / ampcorrect on a q change | one `vcf~`, pdlang mode | 164 + 5 calls -> 138 | `35ea9b65:harness/evidence/pdvcfamp-cycle138/` |
| 138 | Jet_Engine, pdlang mode | 777 + 10 calls + 2 `fminf` -> 718 + 2 `fminf` | same |
| 139, `vd~` in float (pdlang mode) | soft-float calls per sample: Granular_Delay, Cloud_Delay, PD_Phaser, Flanjoe | 64 -> 13, 44 -> 0, 24 -> 2, 32 -> 8 | `35ea9b65:harness/evidence/vdfloat-cycle139/` |
| 139 | Cloud_Delay loop | >= 601 + 44 calls -> 464 | same |
| 140, libpd block loop | ACID_Groovebox / FascinationMachine II / r50_07 | 1361 -> 774 / 5372 -> 4009 / 293 -> 57 | `35ea9b65:harness/evidence/libpdblock-cycle140/` |
| 141, pdlang block loop | ACID_Groovebox / FascinationMachine II / r50_07 | 1140 -> 751 / 2753 -> 1773 / 64 -> 27 | `35ea9b65:harness/evidence/pdlangblock-cycle141/` |
| 141 | the host split | one `__aeabi_uldivmod` per block header while a host message waits (not measured) | same |
| 142, SLP off | thumbv7em `.text`, 23 rows x 3 modes | identical (FPv4-SP has no float SIMD) | `35ea9b65:harness/evidence/noslp-cycle142/` |
| 159, `tabread4~` float split for a constant 0 onset (both pd modes, bit-exact) | MonoLooper (`Looper2.pd`) / GlitchyMonoLooper (`simpleSampler3.pd`), pdlang mode: soft-double calls in the per-sample loop; llvm-mca loop; `.text` | 7 -> 0 / 7 -> 0; 942 -> 225 / 944 -> 227 cycles per sample (157 -> 127 / 160 -> 129 instructions); 6548 -> 6464 / 8288 -> 7680 B | `35ea9b65:harness/evidence/tr4float-cycle159/` (`asm.sh`, `asm.txt`) |

Separately, D3's size check (`docs/STATUS.md`): hvcc mode's thumbv7em `.text` is 0.02-0.87x hvcc's on all 23 bench
rows.

## 6. Open questions for the next pedal run

1. **Kick_Drum and messydelay in pdlang mode** (+45% and +19% over hvcc mode, with no `vd~` or `vcf~`).
   - Candidates: B115's leftovers (the timed plan's hvcc-style delivery, f64 print maths) and Pd's slower kernels
     (B118).
   - A soft-float call count and an `llvm-mca` run on both patches would say which.
2. **Granular_Delay's 13 soft-float calls per sample left in pdlang mode** (B125). Their source is unknown.
3. **Fascination_III** is over 100% everywhere. pdlang mode is +13% over hvcc mode, and hvcc mode is +10 points over
   the library build. It needs a local hvcc 0.17.3 build and a soft-float count.
4. **hvcc mode against hvcc on the device (G4)** needs local hvcc 0.17.3 builds of the run-2 patches.
5. **Per-change pedal numbers.** The pedal's CPU % is already a cycle count (1% = 35 cycles per sample, section 1),
   but no change has been measured alone: run 2 covers cycles 134-142 together. To size the 2-3x gap between llvm-mca
   and the pedal (section 4), measure one patch per change, or read the Cortex-M cycle counter around the patch's
   process call.
6. **Not yet built or measured on the pedal:** `-ffast-math` (B119, simulated only), and the `fma` split's real cost
   (D-OP5, estimated only).
7. **`tabread4~`'s float split (cycle 159, B125).** The operator's hand-edited float split (reported 2026-11-12) took
   MonoLooper from 30-31% to 20% and GlitchyMonoLooper from 33% to 23% on the pedal. Cycle 159's compiler change
   (section 5's row: 7 -> 0 soft-double calls in each per-sample loop) was measured on the pedal in the cycle-171 run (section 8.3, Q7).
   Outside that loop, `pdlang_process_in` keeps its 2 soft-double call sites in MonoLooper and goes from 8 to 4 in
   GlitchyMonoLooper (2 `ddiv` and 2 `d2f` fewer); which of those run per sample was not measured.

## 8. Latest full pedal run (pdlang `5fe23344`, cycle 171, 2026-11-14/15)

OWL-PEDAL (OWL2: STM32F4, Cortex-M4F, 168 MHz, FPv4-SP-D16), OpenWare `OWL Modular v22.2.0`, 48 kHz. Build:
`pdlang -c --target=thumbv7em-none-eabihf -O2 -fcompat=<mode>`, linked with OwlProgram (arm-none-eabi-gcc 14.3.1,
`PLATFORM=OWL2`), via the operator's generic `PdlangPatch.hpp` wrapper and the OwlProgram `fix/ld-data-align` linker
script. Tools in `~/scratch/pdlang/tools/` (`owlsend.py`, `owlrec.py`, `tc_compare.py`); the operator's two raw
write-ups are committed at `35ea9b65:harness/evidence/owl-device-cycle171/` (`OWL-PEDAL-RESULTS.md`, `OWL-AUDIO-RESULTS.md`).
This run supersedes the `docs/BENCH.md` "no hardware" caveats for the patches it covers. The numbers below are
measured on real hardware, not llvm-mca estimates.

### 8.1 Cycles/sample (CPU % x 35; resolution 35 cycles, run-to-run spread about 3 points)

The full 14-patch table (library sysex vs hvcc mode vs pdlang mode) is in `docs/BENCH.md` under "OWL pedal
(Cortex-M4F)". Every row is unchanged from cycle 142 within the spread (cycles 143-171 target no performance). The
library column is server builds with an hvcc older than 0.17.3, so it is not G4's reference.

### 8.2 On-device audio parity (USB capture, stock firmware)

The pedal is a 48 kHz USB audio device; its USB TX is post-FX, so the Mac records the patch's output buffer
digitally (16-bit transport: max difference 2^-15, so SNR is capped at about 84-93 dB depending on level). A seeded
`noise~ x 0.5` timecode on one channel gives a single alignment; the test signal is compared on the other by median
SNR over 50 ms windows (the whole-overlap SNR is pulled down by a USB packet glitch every 5-8 s and is not the
figure to use). Method, tools and caveats: `35ea9b65:harness/evidence/owl-device-cycle171/OWL-AUDIO-RESULTS.md`.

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

- **Answered:** Q7 (the cycle-159 `tabread4~` f32 split matches the hand-edited split: MonoLooper 30-31% -> 20%,
  GlitchyMonoLooper 33% -> 21-22% in pdlang mode). Q6 (`-ffast-math` simulated on the pedal: full fast-math is safe
  only in hvcc mode; the `nnan`-on-`maxnum`/`minnum` subset gives the same gain in hvcc mode and is bit-identical --
  see 8.4). Q5 partly (per-change numbers for three changes, in `docs/BENCH.md` section 4).
- **Still open:** Q4 (device G4 vs hvcc 0.17.3). A c2owl `Channel-X` default bug (`None` instead of 0 in
  `HeavyOwlConstants.h`) fails local hvcc 0.17.3 builds of every `r Channel-X` patch. From the repo side the block is
  lifted (cycle 183): `harness/owl/c2owl-channel-default.patch` fixes the default and `harness/owl/hvcc_owl_ref.sh`
  builds a patched hvcc's OWL sources without touching the hvcc checkout (`harness/owl/README.md`). The device
  comparison itself is still the operator's (D6): build with OwlProgram, upload, compare per 8.2. Q1-Q3 and the Kick_Drum/messydelay and Granular_Delay soft-float questions are unchanged.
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

`harness/owl/README.md` section 1 is the operator's runbook: build, link, upload, record, compare. It repeats 8.2's
method without hand work on the loop side, and is not a gate leg.

- **Probes:** 15 timecoded probes in `harness/testdata/owl-devtest/probes/`. They are 8.2's nine tests, plus seeded
  `noise~` and `random`, `metro`-driven `line~` and phase resets, `tabwrite~` / `tabread4~`, and the `Channel-A` /
  `Channel-B` parameters.
- **Build:** `harness/owl/devtest/build.sh` builds, in both modes, the pedal objects and the native references, plus
  the libpd references in pdlang mode, with a sha256 manifest.
- **Compare:** `harness/owl/devtest/tc_compare.py` and `compare_all.sh` align each recording on the timecode and judge
  its median 50 ms-window SNR against the 16-bit floor.

Before any pedal run, every probe's native pdlang-mode render is bit-identical to libpd's on both channels.

## 7. Recorded LLVM tool commands (B-OP9)

The profiling tools the LLVM tool review adopted (`docs/RESEARCH-llvm-tools.md`), each with the script that ran it
on real builds. Every script is in `35ea9b65:harness/evidence/llvm-tools/` (`README.md` there: order and inputs); run from the
worktree root with `SCRATCH_DIR` set, in the image (`ci/container.sh run sh <script>`) unless marked host. In
the lines below `<pdlang>` is a release pdlang, `M4` is `-mtriple=thumbv7em-none-eabihf -mcpu=cortex-m4` and
`$PIPE` is `PIPELINE_O2` from `crates/pdlang-codegen/src/midend.rs`. The checks (verify / lint, llvm-diff, sanitizers, coverage) are in
`docs/JUDGING.md` section 8.

**On OWL (the operator runs the pedal, D6; hvcc reference: `harness/owl/README.md`): the DWT cycle counter.** In the OwlProgram wrapper, once:
`CoreDebug->DEMCR |= CoreDebug_DEMCR_TRCENA_Msk; DWT->CYCCNT = 0; DWT->CTRL |= DWT_CTRL_CYCCNTENA_Msk;`; around the
wrapper's `pdlang_process(ctx, out, n)`: `t0 = DWT->CYCCNT; ...; c = DWT->CYCCNT - t0;` and keep the minimum and mean of
`c / n` (cycles per sample; 3,500 = 100%). One object's cost, by difference (everything is inlined into
`pdlang_process`): the patch with the object, without it (or `[*~ 0]` in its place) and with it repeated N times; the
slope is the object. Not run yet: this is how to size the llvm-mca gap of section 4 (open question 5).

**Static estimates, thumbv7em.**
- llvm-mca on the per-sample loop (`s1_mca.sh`; the method of sections 4-5):
  `<pdlang> -S -emit-llvm --target=thumbv7em-none-eabihf -fcompat=<mode> p.pd -o p.ll`,
  `llc -O2 M4 p.ll -o p.s`, `python3 35ea9b65:harness/evidence/blockeval-cycle134/loops.py p.s pdlang_process --dump loop.s`,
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
- Which pass (`s2_bisect.sh`, with `35ea9b65:harness/evidence/midend-cycle113/bisect.sh`): `opt ... -passes="$PIPE"
  -opt-bisect-limit=-1 -disable-output p.O0.ll 2> list.txt`; bisect N; `opt ... -opt-bisect-limit=<N>
  -print-changed=diff-quiet -filter-print-funcs=pdlang_process`.
- The smallest IR that still shows it (`s2_reduce.sh`): `llvm-reduce --test=/bin/sh --test-arg=<test.sh> --output=r.ll p.O0.ll`.
- Opt input is pdlang's `-O0` IR, which has been through the code generator's IR passes once, so opt's numbers are
  close to, not equal to, pdlang's own.

**Native host builds (x86-64).**
- The host: `clang -O2 -static 35ea9b65:harness/evidence/llvm-tools/prof_host.c p.o -lm -o host` in the image, with `p.o`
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
