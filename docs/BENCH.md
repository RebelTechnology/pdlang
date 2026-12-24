# pdlang — Benchmark

The bench scripts are kept outside this repository, in one directory (`bench_pd.py`, `bench_fm.py`,
`bench_pd_driver.c`, `test_bench_pd.py` and its `README.md`). Every `$PDLANG_BENCH_SRC/...` path below, and every bare
`bench_pd.py` / `bench_fm.py` / `bench_pd_driver.c`, names that directory.
`bash ci/gate.sh bench` runs them with `PDLANG_BENCH_SRC` set to that directory (`ci/README.md` "Inputs"):

    PDLANG_BENCH_SRC=<bench scripts dir> bash ci/gate.sh bench

## The bench's columns

What each compatibility mode costs next to hvcc and the libpd library. libpd and pdlang mode speed is tracked, not a
bar; hvcc mode is held to hvcc's ns/sample and thumbv7em `.text`. It makes no claim beyond the numbers below.

### Method

`$PDLANG_BENCH_SRC/bench_pd.py` with one driver, `$PDLANG_BENCH_SRC/bench_pd_driver.c`, compiled once per engine (`-DBENCH_ENGINE=1|2|3`):

| column | what is timed |
|---|---|
| pdlang-hvcc | `pdlang -c -fcompat=hvcc x.pd` through the persistent-state ABI (`pdlang_init`, then `pdlang_process`). Noise rows get hvcc's pinned seeds (`--noise-seed=`, hvcc seed 1, as `sweep.py` does). |
| pdlang-pd | `pdlang -c -fcompat=libpd x.pd`, same ABI |
| pdlang-pdlang | `pdlang -c -fcompat=pdlang x.pd`, same ABI |
| hvcc-O2 | hvcc's generated C, gcc/g++ `-O2 -DHV_SIMD_NONE` (the parity oracle's flags), `hv_processInline` |
| libpd | vanilla Pd 0.56-5: the static `/opt/libpd/lib/libpd.a`, `libpd_process_float` |

- **Equal geometry.** Every engine renders 64-frame blocks (Pd's tick) at 48 kHz, 750 blocks (48 000 frames) per render, with no input. The driver checks the frame count.
- **Timing.** Setup (context, patch open, buffers) is outside the clock. The first render from a fresh state is written out for the oracle check. Then 2 renders are discarded and 5 are timed one by one with `CLOCK_MONOTONIC`, and the state carries on between renders. The driver reports the minimum.
- **Interleaving.** For each row, 11 rounds each run every column once. A column's number is the minimum over the rounds. Its spread is (max - min) / min of the round minima.
- **ns/sample** means wall ns per output frame (one 48 kHz sample period), for all channels together. The libpd column also de-interleaves libpd's output inside the timed loop: about 128 copies per block, which is small next to these numbers.
- **Oracle check.** Run once per row on the first render: snr(hvcc-O2, pdlang-hvcc), snr(libpd, pdlang-pd) and snr(libpd, pdlang-pdlang), in dB, worst channel. It is reported, never gated.
- **ARM `.text`.** Bytes from `arm-none-eabi-size -A`, summing every `.text*` section. pdlang uses `pdlang -c --target=thumbv7em-none-eabihf -fcompat=<mode>` (the patch and pdlang's runtime). hvcc compiles every generated `.c` / `.cpp` with `arm-none-eabi-gcc/g++ -O2 -DHV_SIMD_NONE` and `control_vectors.ARM_FLAGS` (Cortex-M4F, hard float). The table shows hvcc's total, with the patch part (`Heavy_heavy*`) in parentheses. Neither side includes a host main.
- **`rintf` on thumbv7em.** The runner lists the `R_ARM_THM_CALL` relocations per function (`objdump -dr`) of the libpd-mode ARM object and checks for `vrint*` instructions. It also counts newlib's `rintf` in the libm.a the link would use.
- **Host.** A shared 16-core x86-64 dev box, while other builds were running. Treat these as informative numbers with that noise included.

### Command

One command from a fresh shell, at the repo root. It re-execs itself in the pinned image through `ci/container.sh` and runs `cargo build`:

```
python3 $PDLANG_BENCH_SRC/bench_pd.py            # options: --rounds 11 --inner 5 --warmup 2 --nblk 750 --only <row>
```

### Rows

The patch set has 18 rows:

- hvcc's `tests/pd/signal/test-osc.pd`.
- All 10 of hvcc's `tests/pd/speed/*.pd`. None of them takes host input.
- One `tests/corpus/corpus.txt` row per libpd-mode kernel: `phasor~` (`verbatim_test-wrap`), `osc~` (`d1_dac2`), `cos~` (`j2_cos_hip`), `noise~` (`verbatim_test-noise`), `delread~` (`p2_tiny`), a static-schedule `del` -> `sig~` (`r4_sig_bp_step`) and a run-time queue `metro` (`r50_07_tabread_in_queue`). The `metro` row is the only `metro` row in `corpus.txt`. Its metro drives a `tabread` -> `print`, not the audio.

## No SLP vectoriser at `-O2` / `-O3`

`crates/pdlang-codegen/src/midend.rs`'s `PIPELINE_O2` / `PIPELINE_O3` do not run `slp-vectorizer`, in every mode; `loop-vectorize` and
every other pass stay. In a per-sample body with feedback SLP packs unrelated scalars into vector lanes that wait on
their slowest lane across samples; the block loop is planned for loop fission and pdlang's
own vector IR, not SLP. Without fast-math every float result stays IEEE-exact, so output does not move: pdref 250/250,
plibpd 45/45 and fmpd 7/7 rows the same with and without SLP in both libpd and pdlang mode, and all three gates PASS
on both builds. pdlang with SLP against the same tree without it, shared 16-core AMD EPYC 9R14 (x86-64 with
AVX-512) dev box, image `pdlang-ci`. No Cortex-M hardware: the Cortex-M4 number is `.text` only.

### Cortex-M4 (thumbv7em `.text`)

Identical byte counts on every row in every mode (23 rows x 3 modes): FPv4-SP has no float SIMD, so SLP
found nothing to pack there. The OWL target is unaffected; the change is an x86-64 (and wasm32) one.

### x86-64 native, `bash ci/gate.sh bench` (ns/sample, min of 11 rounds), rows that moved beyond their spread

| row | mode | with SLP | without | change (spread) |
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
FMIV and FMV (41 / 21 rounds, the two builds alternated twice) reproduces each change within 0.6
points, including FMI pdlang +1.9-2.2% (in spread in the first run).

The slowdowns are the other side of the change: rows of many independent identical kernels with no feedback between them are
what SLP is for. test-14-obj-osc is 50 parallel `osc~` (hvcc mode's table kernel): with SLP the x86-64 object packs
them into AVX-512 lanes (202 disassembly lines, 63 zmm / `vmovdqu64` lines); without it, 50 scalar copies (951 lines,
`vmulss` / `vaddss` / `vfmadd231ss`). In libpd / pdlang mode the same row is 279.7 ns on both builds.
FMV and FMI in the pd modes lose 3-7%; FMIV gains 23% in pdlang mode (70.16 -> 53.84 ns, with
`vd-float`).

### hvcc mode's bar (<= 1.00x hvcc -O2 ns/sample and <= hvcc's thumbv7em `.text`)

Every row passes in the first run; `.text` is unchanged and below hvcc's on every row.
test-14-obj-osc goes 0.092x -> 0.258x hvcc, still far under. The one row at the edge is test-15-obj-lop, which sits at
parity with hvcc on both builds, and its hvcc-mode code differs (463 -> 553 disassembly lines). 101 rounds, alternated
three times: ratio with SLP 1.0012 / 1.0000 / 0.9981, without 1.0017 / 0.9997 / 0.9994, median-round ratio
1.0011-1.0014 on both; without / with ns 53.54 / 53.49, 53.51 / 53.53, 53.47 / 53.46, every pair inside the ~1%
spread. The change does not move the row measurably. Neither build shows <= 1.00x in every run: the row is at parity,
as noisy as the measurement.

## OWL pedal (Cortex-M4F, 168 MHz), on-device cycles/sample (2026-11-14/15)

Measured on an OWL-PEDAL (OWL2, STM32F4) with
OpenWare `OWL Modular v22.2.0`, 48 kHz. The firmware reports CPU % = `cycles_per_block / blocksize /
ARM_CYCLES_PER_SAMPLE` (DWT `CYCCNT` across the patch's block call, `ARM_CYCLES_PER_SAMPLE = 168000000 / 48000 =
3500`), so cycles/sample = CPU % x 35 (resolution 35 cycles, spread about 3 points). The figure includes the
OwlProgram wrapper (sends every declared input parameter every block, copies the buffers). Full write-up,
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

- `tabread4~`'s f32 split, against a build without it: MonoLooper 1085 -> 700 cycles/sample, GlitchyMonoLooper
  1155 -> 735 (pdlang mode).
- The library column is server builds with an older hvcc, not the hvcc that hvcc mode is held to. Local hvcc 0.17.3 builds of
  `r Channel-X` patches need the c2owl default fix (the OWL device test kit's runbook, kept outside this repository; `docs/OWL-PROFILING.md` section 8.3).
- On-device audio parity (USB capture): every generator probe sits at the 16-bit transport floor (84-93 dB) in both
  modes, equal to the native render and libpd (`docs/OWL-PROFILING.md` section 8.2).

## Cortex-M runtime unrolling

hvcc's `tests/pd/signal/test-osc.pd` in hvcc mode had 1382 bytes of thumbv7em `.text` against hvcc's 1056 bytes of
patch code: the one hvcc-mode `.text` row over hvcc's. The cause is LLVM's loop unroller, asked by Arm's cost model
(`getUnrollingPreferences`, on every M-class core: runtime unrolling by 4 with the remainder unrolled too) to unroll a
small loop of a run-time trip count: the sample loop's body is in the object 7 times, a 4-sample body and 3
straight-line remainder samples. LLVM 23.1.4's `opt` with pdlang's `-O2` pipeline text on the loop's `-O0` IR prints
`unrolled loop by a factor of 4 with run-time trip count (remainder unrolled)` for thumbv7em cortex-m4 and no unroll
for x86-64; `-unroll-runtime=false` takes `pdlang_process` from 1128 to 204 bytes. A first fix marked the lowering's
sample loops `llvm.loop.unroll.runtime.disable` on thumbv7em (`midend::no_runtime_unroll`), which met the `.text`
clause and cost device cycles (the Genius device table, hvcc mode: osc~ on the M4 5,112 cycles a block against
hvcc's 4,824). The driver's `-fsample-unroll=1|2|4|8` (docs/CLI.md) sets the most a sample loop is
runtime-unrolled by on thumbv7em, 4 by default at `-O1` .. `-O3` and 1 at `-Os` ("`-fsample-unroll=`" below): a loop of a constant trip count (a full
tick run) is unrolled as the cost model says at every value, a native or wasm32 object does not change, and the
output does not move (only branch metadata changes).

How it grew, test-osc's hvcc-mode `.text` (every `.text*` section, as `bench_pd.py` sums it) by change, each built
with the current image (LLVM 23.1.4):

| build | `.text` | `pdlang_process` | change |
|---|---|---|---|
| the mid-end's merge | 664 | 556 | the pipeline runtime-unrolls the loop already (328 before the mid-end) |
| the block API | 806 | 556 | the block API: `pdlang_init_blocks` (104) and `pdlang_block_info` (38) |
| `noalias` ctx | 1414 | 1164 | `noalias` ctx and alias scopes on the process function (state stays in registers across samples); the unrolled loop doubled |
| the tree before the fix (base) | 1382 | 1132 | |
| the first fix (the runtime-disable hint) | 454 | 204 | the loop once |
| `-fsample-unroll=2` | 700 | 516 | a 2-sample body and 1 remainder sample (the tree before `-fsample-unroll=`: 396 / 212 at 1) |
| `-fsample-unroll=4` (the default) | 1324 | 1132 | the cost model's own unroll, a 4-sample body and 3 remainder samples; `-Os`: 384 |

Options measured (each on all 23 bench rows in 3 modes and the 54 gated OWL patches): the hint on the plain `i < n`
loops only (`i.check`) or on every sample loop (also the pd modes' tick-run and block loops and their part paths)
gave the same objects on every row; `llvm.loop.unroll.count 2` in place of the hint forces unrolling on loops the cost
model leaves alone (`speed/test-00-fire` 10702 -> 22914 bytes in hvcc mode) and was dropped. The hint is on every
sample loop in every mode: the pd modes' objects shrink on the same rows and the OWL builds do not move.

### `-fsample-unroll=`

`midend::run_unroll`: at 1 every sample loop is marked as the first fix marked it; at 4 none is marked (the cost model's
own unroll, never by more than 4); at 2 and 8 the pipeline first runs on a copy of the module with each sample loop
tagged, and the loops it runtime-unrolled there (an `<header>.epil` remainder) get `llvm.loop.unroll.count 2` (8), the
others the runtime-disable hint (`midend::cap_runtime_unroll`). The count alone is a pragma LLVM obeys whatever the
cost model says (MEASURED, cortex-m4 hvcc mode, every sample loop marked `count 2`: `speed/test-00-fire` 10812 ->
23024 bytes, an `[osc~] -> [exp~]` probe 308 -> 516; the copy-first form leaves both at 10812 and 308: the loop's
`expf` call keeps it rolled), so it goes only where the cost model unrolls; the extra pipeline run is the cost, on
thumbv7em objects at 2 and 8 only.

The default is 4 at `-O1` .. `-O3` (`midend::DEFAULT_SAMPLE_UNROLL`) and 1 at `-Os`. hvcc mode's `.text` bar is read on
an `-Os` build and its speed bar on the default build, so the default is
chosen for device speed. The device measurements (Genius, hvcc mode, the first fix's build with the count set at the IR
level on the sample loops of small probes; cycles a block): at 2 hvcc-mode osc~ on the M4 takes 4,479 cycles against
hvcc's 4,824 (5,112 at 1), and on the M7 2 leaves speed unused (hip~ 2,502 at 2, 1,985 at 4). Against 8 and 16 (the
device table, `.text` of each probe's object at 4 / 8 / 16):

| probe | M7 4 | M7 8 | M7 16 | M4 4 | M4 8 | M4 16 | M7 bytes 4 / 8 / 16 |
|---|---|---|---|---|---|---|---|
| lop~ | 1,740 | 1,660 | 1,946 | 2,545 | 2,504 | 2,478 | 732 / 1,156 / 1,996 |
| hip~ | 1,985 | 1,807 | 1,987 | 2,966 | 2,909 | 2,876 | 780 / 1,244 / 2,140 |
| bp~ | 2,786 | 2,896 | 2,874 | 3,875 | 3,233 | 3,043 | 988 / 1,684 / 2,892 |
| vd~ | 7,615 | 7,854 | 7,964 | 19,085 | 18,757 | 18,749 | 2,399 / 4,335 / 8,495 |
| osc~ | 2,650 | 2,593 | 2,770 | 4,428 | 4,374 | 4,359 | 876 / 1,516 / 2,756 |
| clip~ | 1,351 | 1,367 | 1,466 | 3,956 | 3,911 | 3,897 | 644 / 1,060 / 1,908 |

The reading: on the M7, 8 is mixed against 4 (hip~ 9% and lop~ 5% faster, bp~ and vd~ 3-4% slower; the
six probes' sum within 0.3%) and 16 is slower than 8 almost everywhere; on the M4 larger unrolls help by 1-3%, except
bp~ (17% faster at 8). N=4 is the best overall on the M7 and close to the best on the M4; 8 adds 416-2,360 bytes over
4 per probe, and 16 is not worth its size anywhere. So 4. Why the larger unrolls are slower on the M7 is not measured.

At the default, the default build's thumbv7em `.text` is above hvcc's patch code on test-osc only (1324 / 1328 bytes on
cortex-m4 / cortex-m7 against 1056; 700 / 688 at 2), as the table below shows; every `-Os` build is within it
("`-fsample-unroll=` default 4: hvcc mode's bar on `-Os`" below).

thumbv7em `.text` (every `.text*` section, as `bench_pd.py`), hvcc mode, the bench's flags with `-mcpu=` and
`-fsample-unroll=` added; hvcc's patch code from the `-Os` table below (base: the tree before `-fsample-unroll=`; the base's objects are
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
ns/sample `<= hvcc` yes (native objects do not move).

`-fsample-unroll=8` goes through the same trial copy with the count 8: a loop the cost model runtime-unrolls gets
`llvm.loop.unroll.count 8` (8 is above the cost model's own 4, but still only its loops get it), so the loop is in the
object 15 times, an 8-sample body and 7 straight-line remainder samples (test-osc's `pdlang_process`: 30 `dac~`
stores against 14 at 4; `midend::tests::thumbv7em_sample_loop_unrolls_by_8`). A loop the cost model leaves rolled
stays rolled (`thumbv7em_sample_unroll_never_forces_a_loop`, `exp~`'s `expf`: the same object at 1, 2, 4 and 8), as
on every row below whose `.text` is the same at 1 and 4. Each doubling of the value roughly doubles a loop's code
(2N - 1 copies of its body); a loop the cost model unrolls by only 2 (the rows equal at 2 and 4) grows about 3x from
4 to 8. thumbv7em `.text` (every `.text*` section, as `bench_pd.py`; the bench's flags with `-mcpu=` and
`-fsample-unroll=` added), hvcc mode, every row whose `.text` moves with the value, plus one that does not; hvcc's
patch code from the `-Os` table below:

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
build. Device cycles at 8 (Genius, hvcc mode, the first fix's build with the count set at the IR level on six
probes' sample loops, cycles a block, 4 -> 8): on the M7 mixed (hip~ 1,985 -> 1,807, -9.0%; lop~ -4.6%; bp~ +3.9%;
vd~ +3.1%; summed over the six probes within 0.3%), on the M4 1-2% fewer on most probes and bp~ 3,875 -> 3,233
(-16.6%); the probes' objects grew 416-2,360 bytes from 4 to 8. 16 (not accepted) was slower than 8 on the M7 on
every probe but bp~.

### `-fsample-unroll=` default 4: hvcc mode's bar on `-Os`

`bench_pd.py` (and `bench_fm.py`, through it) builds each row's hvcc-mode thumbv7em object twice: the default build
(the `.text pdlang-hvcc` columns, tracked) and `-Os` (`bench_pd.OS_COL`, `pdlang-hvcc-Os`), which the "hvcc mode vs
hvcc" table reads for `.text -Os <= hvcc patch`; its ns/sample stays the default build's. `bash ci/gate.sh bench`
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

Every hvcc-mode row meets both clauses of hvcc mode's bar: `.text` on `-Os` and ns/sample on the default build (native objects do
not move with the unroll). The default build is over hvcc's patch code on test-osc only. With `-mcpu=`, test-osc's
default build is byte-identical to `-fsample-unroll=4`'s: 1324 / 1328 bytes (cortex-m4 / cortex-m7), 700 / 688 at 2,
384 / 360 at `-Os`.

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

### Host block multiple

`--host-block-multiple=<K>` (docs/CLI.md; docs/STATE-ABI.md "Host block multiple") runs each call over `n & -K`
frames, so a sample loop's trip count is known to be a multiple of `K` and a loop unrolled by a count that divides
`K` has no remainder; a call of fewer than `K` frames returns at once. hvcc's test-osc (`$PDLANG_HVCC_SRC/tests/pd/
signal/test-osc.pd`), `--target=thumbv7em-none-eabihf -mcpu=cortex-m4 -c`, the sum of every `.text*` section
(`arm-none-eabi-size -A`), a release build, 2026-12-15; `K` = 1 is the build without the flag:

| mode | build | K = 1 | K = 2 | K = 4 | K = 8 | K = 16 | K = 64 |
|---|---|---|---|---|---|---|---|
| hvcc | `-O2` (unroll 4) | 1324 | 1148 | 832 | 832 | 832 | 832 |
| hvcc | `-O2 -fsample-unroll=8` | 2432 | 2284 | 2000 | 1392 | 1392 | 1392 |
| hvcc | `-O2 -fsample-unroll=2` | 700 | 524 | 524 | 524 | 524 | 524 |
| hvcc | `-O2 -fsample-unroll=1` | 396 | 400 | 400 | 400 | 400 | 400 |
| hvcc | `-Os` | 384 | 388 | 388 | 388 | 388 | 388 |
| pdlang | `-O2` (unroll 4) | 1248 | 1120 | 840 | 840 | 840 | 840 |
| pdlang | `-O2 -fsample-unroll=8` | 2308 | 2192 | 1908 | 1368 | 1368 | 1368 |
| pdlang | `-O2 -fsample-unroll=2` | 716 | 556 | 556 | 556 | 556 | 556 |
| pdlang | `-O2 -fsample-unroll=1` | 432 | 436 | 436 | 436 | 436 | 436 |
| pdlang | `-Os` | 410 | 416 | 416 | 416 | 416 | 416 |

A loop unrolled by `u` keeps a remainder of up to `u - 1` samples until `K` is a multiple of `u`: at the default
unroll 4, `K` = 4 takes test-osc's hvcc-mode object from 1324 to 832 bytes, still above `-fsample-unroll=1`'s 396
(the unrolled body is in it once, without the 3 remainder copies); at `-fsample-unroll=8` it takes `K` = 8. A rolled
loop gains nothing and pays the mask and the guard, 4-6 bytes. The default build stays over hvcc's 1056 bytes of patch
code at no `K`: `-Os` is the size build. The native object (x86-64, `-c`) shrinks too, 1738 -> 1434 bytes in hvcc mode
at `K` = 4 or 8, 1626 -> 1322 / 1338 in pdlang mode; the wasm32 object, whose loops LLVM does not unroll, grows by the
mask, 514 -> 519 bytes of code (hvcc) and 516 -> 521 (pdlang). The device cycles of a build with the flag are not
measured.

## Every entry point in every object; no second block init

Every ctx object defines the ten entry points of `pdlang.h`, a stub for each the patch does not use, and
`pdlang_init` calls `pdlang_init_blocks` through a `noinline` call site in place of holding an inlined copy of the
block init (STATE-ABI.md "Entry points"; docs/OWL-PROFILING.md section 28 has the stubs' sizes). The sample loop does
not change: the release irdiffs of every mode, `--all`, differ only by the stubs and the init call, the render kinds
identical. A small patch grows by its stubs (about 30 B); a patch whose `pdlang_init` held the inlined init shrinks.
