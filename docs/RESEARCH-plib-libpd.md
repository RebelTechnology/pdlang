# The gated OWL library patches in `libpd` / `pdlang` mode vs the libpd library: causes and fix order

Cycle 121 measurement (w2-plibpd) at master e2b68b81 of the 45 patches `ci/run.sh plib-gate` keeps matching hvcc (37
`MATCH`, 8 `MATCH-SILENT`). Evidence, commands and the per-patch table: `harness/evidence/plibpd-cycle121/RESULTS.md`.
Pd 0.56-5 source references are to pure-data commit f009fd8d.

## What was measured

`ci/gate.sh pdref` renders only 11 of the 45 rows: 34 stop at pdref runner limits (25 have an `adc~`, which its drivers
cannot feed; 7 have no `dac~`; 2 link against a render shim without the host-send hook). It also sends no events, so most
library patches play nothing. The driven run (`plibpd.py`) gives Pd and pdlang plib's own stimulus (knobs, buttons, notes,
the shared audio input) and compares audio and the print / host-send trace. Result, the same rows in both modes:

| | patches |
|---|---|
| audible, >= 90 dB | 21 (8 inf; Encrypter's inf render is near silence) |
| audible, < 90 dB | 11: 5_oscillator 19.2, Fascination_I 4.7, Fascination_III 79.4, Fascination_V 83.6, Liches_Brew_v1 -3.4, grstlzr 75.5, Jet_Engine 67.1, Flanjoe 51.6, _LICH_ADSR_envelope -7.3, ACID_Groovebox 5.5, Filtremolo 5.4 |
| refused by pdlang | 5 (cause R1) |
| silent on both sides | 8, the `MATCH-SILENT` ones; traces: 6 line-exact, 2 differ |
| trace differs (audio >= 90 or silent) | 7: _Lich_Dual_sample_and_hold, MagusCVTrigger, addi_seq, _Lich_tuplet_trigger_sequencer, _LICH_2LFO_GATER, FlynnsFrontier, Liches_Brew_v1 |

Cycle 123 (w3-adcorder), the baselines retaken at 9c5e2200 + R1 (`harness/baselines/plibpd-<mode>.json`,
`harness/evidence/adcorder-cycle123/baseline_<mode>.txt`); the same rows in both modes:

| | patches |
|---|---|
| audible, >= 90 dB | 27 (Jet_Engine 152.55 libpd / 125.24 pdlang, Flanjoe 142.48, ACID_Groovebox 150.47, messydelay 145.40, _LICH_Margot_Chorus 154.93, Granular_Delay 150.26) |
| audible, < 90 dB | 10: 5_oscillator 19.2, Fascination_I 4.7, Fascination_III 79.3, Fascination_V 83.3, Liches_Brew_v1 -3.4, grstlzr 75.5, _LICH_ADSR_envelope -7.3, Filtremolo 5.4, Cloud_Delay 0.0, PD_Phaser 0.7 (the last two: cause 8) |
| refused by pdlang | 0 |
| silent on both sides | 8 |
| trace differs | 9 |

## Causes, by number of patches

1. **R1: the B105 step 4 refusal (5 patches).** messydelay, Cloud_Delay, PD_Phaser, _LICH_Margot_Chorus,
   Granular_Delay: `GRAPH LOWERING FAILED: vd~ (node N): under -fcompat=libpd or pdlang its minimum delay follows Pd's
   DSP sort order; the connection from adc~ (node M) into node K is not modelled` (`delread~` for messydelay). An `adc~`
   feeding the delay's path is not in the DSP-order model that decides Pd's `x_zerodel` / one-block delay.
   **Fixed in cycle 123 (w3-adcorder):** `adc~` is a source of its canvas's sort (`pd_writer_first`); no other lowered
   signal source was missing. All five compile in both modes; driven, the same in both: messydelay 145.40,
   _LICH_Margot_Chorus 154.93 (trace: host-send times, cause 6), Granular_Delay 150.26, Cloud_Delay 0.01 and
   PD_Phaser 0.69 dB. The last two are a new cause, 8. Evidence: `harness/evidence/adcorder-cycle123/RESULTS.md`.
2. **`lop~` keeps hvcc's arithmetic (2 pinned, 3 more use it).** pdlang computes `y = x*k - (k-1)*y1` with
   `k = fc * 6.28319 / sr` (hvcc's lop~.pd, `src/slice0/build.rs` `FilterKind::Lop`) in every mode. Pd's
   `siglop_perf_scalar` (d_filter.c:170-196) computes `coef * in + (1 - coef) * last`, `coef = hz * (float)(2 * 3.14159 / sr)`
   clamped to [0, 1], `PD_BIGORSMALL` flush per block; the signal-cutoff path is `siglop_perf_vector` (d_filter.c:198-222).
   A few-ulp error per sample: 115.79 dB on noise (probe p5), but a slow `lop~` that sets an oscillator's frequency turns
   it into phase drift: Jet_Engine's `lop~ 0.2` into five `osc~`s is 58.97 dB (p6), 149.45 dB without it (p7). Variant
   `lopx` (Pd's lop~ written as `[*~ C] -> [rpole~]`, Pd's render byte-identical): Jet_Engine 67.08 -> 152.55 dB,
   Flanjoe 51.55 -> 142.48 dB. Liches_Brew_v1 (3 lop~s; the variant is then refused for an unrelated `snapshot~` order
   proof), Fascination_I and Fascination_III (`lop~ 3000` with a cutoff into inlet 1, and `lop~ 3`) are not measured.
   **Fixed in cycle 122 (w2-pdlop):** libpd / pdlang mode use Pd's lop~ and hip~ (`FilterKind::PdLop` / `PdHip`):
   p2, p3, p5, p6, p8 ch0 inf in both modes; driven, libpd mode: Jet_Engine 152.55, Flanjoe 142.48, Fascination_III
   79.34, Fascination_I 4.70 and Liches_Brew_v1 -3.40 dB (other causes); pdlang mode Jet_Engine 125.24 (`osc-1word`).
   Evidence: `harness/evidence/pdlop-cycle122/RESULTS.md`.
3. **`osc~` with a message-driven frequency is not Pd's (1 pinned).** A float into `osc~`'s left inlet (a scalar signal
   in Pd, `CLASS_MAINSIGNALIN`, d_osc.c:282) gives 90.94 dB at unit amplitude in both modes (p10: from sample 38, before
   any change of frequency, growing to 4.6e-05); `osc~ 440` is inf. grstlzr scales such an LFO by 10000 into a `vcf~`
   centre: the centre signal is 93.69 dB (`tap8`), the vcf~ output 102.21 (`tap6`), the patch 75.49. Filtremolo's first
   difference at sample 36 looks the same (two message-driven `osc~`s; not pinned).
   **Fixed in cycle 126 (w1-pdoscmsg), libpd mode:** the queue wrote only the step bits above the low 11 (they stayed
   the creation argument's); a second queue cell now holds them (`QueuePlan::pd_osc_lo`). p10 inf; driven, grstlzr
   75.49 -> 132.70 dB. pdlang mode keeps `osc-1word` (p10 90.94 dB, its listed drift below sr/512). Filtremolo stays
   5.35 dB: its two `osc~`s are -3.00 dB alone on master and branch (another cause, not pinned). FmPerc falls 91.40 ->
   85.38 dB: its modulator is now exact behind a Pd-identical note (`mtofx` variant: 122.65 -> inf), which shows the
   carrier `osc~`'s own drift behind pdlang's fused `*~` -> `+~` (85.65 dB; two more causes: control `mtof` is
   hvcc's `440 * 2^((x - 69) / 12)`, not Pd's, and the fusion). Evidence: `harness/evidence/pdoscmsg-cycle126/RESULTS.md`.
4. **A list sent to a `table`'s name is dropped (1 pinned).** Pd's `garray_list` (g_array.c:1072, `class_addlist`
   g_array.c:1384) writes the values from the index the list starts with; pdlang leaves the table at 0 (p13: Pd reads
   0 2 5 11, pdlang 0 0 0 0, both modes). ACID_Groovebox's `pd major` fills its scale table this way
   (`[0 0 2 4 5 7 9 11(` -> `[s major]`), so every note reads step 0: its saw `phasor~` plays 60 Hz where Pd plays 71 Hz
   (`tap27` 3.01 dB, from sample 1025); kick, hi-hat and filter centre are inf (`tap11`, `tap14`, `tap41`).
5. **`rpole~` ignores its creation argument (found here, no gated patch shown to need it).** Pd's `sigrpole_new`
   (d_filter.c:588-597) sets the coefficient inlet from the argument; pdlang follows hvcc (no `@hv_arg`) and uses 0:
   `rpole~ 0.999973834` is 0.00 dB (p8), the same coefficient by `[sig~]` is inf (p9).
6. **Unknown (not pinned):** 5_oscillator (first difference at sample 12339, phase 2), Fascination_I (31744),
   Fascination_III, Fascination_V (83.6 dB; FascinationMachine V is >= 122 dB since cycle 120, so the library copy differs),
   _LICH_ADSR_envelope (sample 1024, the first button press; `line~` from `pack 0 $2` / `del $2` with `$N` = 0 in a
   root patch), Liches_Brew_v1, and ACID_Groovebox once cause 4 is fixed. The trace differences: host sends 0.667-6 ms
   apart (Dual S&H line 39, MagusCVTrigger, Liches_Brew_v1, 2LFO_GATER) and different order or values at the same time
   (tuplet, FlynnsFrontier, addi_seq).
7. **pdref runner limits (34 rows, harness only).** No audio input, no `dac~`-less render, no host-send hook in the
   render shim, no events on the pdlang side. `plibpd.py` + `pd_io_driver.c` in the evidence dir do all four.
8. **`r~` walked before its `s~` reads the previous block (2 patches, found in cycle 123).** In Pd an `r~` is a DSP
   source; when its canvas's list (newest created first) reaches it before the `s~` chain, it copies the `s~` buffer
   before this block's `s~` wrote it: a one-block delay (d_global.c `sigreceive_perform`). pdlang reads the current
   block in every pd mode. Cloud_Delay's `r~ dry` and PD_Phaser's `r~ output1` / `r~ output2` are created after
   their `adc~`: 0.01 / 0.69 dB; with every `r~` created first (Pd then reads the current block) 126.98 / 92.14 dB.
   Probe s1 -2.89 dB, s2 inf (`harness/evidence/adcorder-cycle123/`).
   **Fixed in cycle 125** (`ReadKind::Block`, src/slice0/sendrecv.rs `pd_reads`, Pd's order by `pd_writer_first`; a
   `catch~` the same way): probes s1-s4 and the throw~ / catch~ probes t1-t4 inf in libpd and pdlang mode; driven,
   both modes: Cloud_Delay 0.01 -> 128.51 dB, PD_Phaser 0.69 -> 93.04 dB (and Fascination_V 83.33 -> 129.13 dB in
   libpd mode, 83.31 -> 125.76 dB in pdlang mode). Evidence: `harness/evidence/pdsendrecv-cycle125/RESULTS.md`.

Ruled out by probes (inf, or line-exact): `hsl` / `vsl` passing floats (p1), `noise~` -> `bp~` / `hip~` (p3), `phasor~`
frequency and phase reset by host message or by an in-patch `metro` (p11, p12).

## Proposed fixes (one engineer task each)

1. (Done in cycle 122, with `hip~`; the signal-cutoff form stays refused, see cause 2.) Pd's `lop~` in libpd / pdlang mode: `siglop_perf_scalar` and `siglop_perf_vector` exactly (the float conversion
   factor, clamp, `coef * in + (1 - coef) * last`, the block-end flush), as the `-ffast-math` libpd.a computes it; hvcc
   mode unchanged (C3). Gate: p5, p6, p8 inf; Jet_Engine and Flanjoe >= 140 dB driven; then re-measure Liches_Brew_v1 and
   Fascination_I / III. Probably also `hip~` (check against `sighip_perform` while there).
2. A list into a `table` / array name writes it (`garray_list`) in libpd / pdlang mode. Gate: p13 line-exact;
   ACID_Groovebox's `tap27` inf, then the whole patch driven.
3. (Done in cycle 126; FmPerc then shows two other causes, see cause 3.) Pd's `osc~` with a message-driven (scalar) frequency: the same phase increment as the constant-argument path. Gate: p10
   inf in libpd mode (pdlang mode within osc-1word's bar); grstlzr `tap8` inf; re-measure grstlzr and Filtremolo.
4. `rpole~` (and check `rzero~`, `rzero_rev~`) creation argument as the coefficient in libpd / pdlang mode. Gate: p8 inf.
5. (Done in cycle 123.) R1: model an `adc~` in the delay DSP-order rule (B105 step 4) so the 5 refused patches compile; gate them driven.
6. pdref (harness owner): adopt `plibpd.py` / `pd_io_driver.c` (audio input, host sends, plib events on both sides) so
   pdref covers the library patches, and give the render shim the host-send hook (the 2 link failures).
7. Re-measure all 45 driven after 1-4 and pin what is left (cause 6), including the trace timing differences.
8. Pd's `s~` / `r~` order in libpd / pdlang mode (cause 8): an `r~` that Pd's sort walks before its `s~` reads the
   previous block (src/slice0/sendrecv.rs, the same sort as `pd_writer_first`). Gate: probe s1 inf; Cloud_Delay and
   PD_Phaser driven >= 90 dB (their r~-first variants are 126.98 / 92.14 dB). Done in cycle 125: 128.51 / 93.04 dB.

Order: 1, 2, 3, 4 are small and independent (different kernels; 1 moves the most patches), 6 can run beside them
(harness only); 5 is medium; 7 last.
