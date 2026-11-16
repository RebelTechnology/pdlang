# The gated OWL library patches in `libpd` / `pdlang` mode vs the libpd library: causes and fix order

Cycle 121 measurement (w2-plibpd) at master e2b68b81 of the 45 patches `ci/run.sh plib-gate` keeps matching hvcc (37
`MATCH`, 8 `MATCH-SILENT`). Evidence, commands and the per-patch table: `35ea9b65:harness/evidence/plibpd-cycle121/RESULTS.md`.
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
`35ea9b65:harness/evidence/adcorder-cycle123/baseline_<mode>.txt`); the same rows in both modes:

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
   PD_Phaser 0.69 dB. The last two are a new cause, 8. Evidence: `35ea9b65:harness/evidence/adcorder-cycle123/RESULTS.md`.
2. **`lop~` keeps hvcc's arithmetic (2 pinned, 3 more use it).** pdlang computes `y = x*k - (k-1)*y1` with
   `k = fc * 6.28319 / sr` (hvcc's lop~.pd, `src/lower/build.rs` `FilterKind::Lop`) in every mode. Pd's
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
   Evidence: `35ea9b65:harness/evidence/pdlop-cycle122/RESULTS.md`.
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
   hvcc's `440 * 2^((x - 69) / 12)`, not Pd's, and the fusion). Evidence: `35ea9b65:harness/evidence/pdoscmsg-cycle126/RESULTS.md`.
4. **A list sent to a `table`'s name is dropped (1 pinned).** Pd's `garray_list` (g_array.c:1072, `class_addlist`
   g_array.c:1384) writes the values from the index the list starts with; pdlang leaves the table at 0 (p13: Pd reads
   0 2 5 11, pdlang 0 0 0 0, both modes). ACID_Groovebox's `pd major` fills its scale table this way
   (`[0 0 2 4 5 7 9 11(` -> `[s major]`), so every note reads step 0: its saw `phasor~` plays 60 Hz where Pd plays 71 Hz
   (`tap27` 3.01 dB, from sample 1025); kick, hi-hat and filter centre are inf (`tap11`, `tap14`, `tap41`).
5. **`rpole~` ignores its creation argument (found here, no gated patch shown to need it).** Pd's `sigrpole_new`
   (d_filter.c:588-597) sets the coefficient inlet from the argument; pdlang follows hvcc (no `@hv_arg`) and uses 0:
   `rpole~ 0.999973834` is 0.00 dB (p8), the same coefficient by `[sig~]` is inf (p9).
6. **Unknown (not pinned):** Fascination_III, Fascination_V (83.6 dB; FascinationMachine V is >= 122 dB since cycle 120,
   so the library copy differs), and ACID_Groovebox once cause 4 is fixed. The trace differences: host sends 0.667-6 ms
   apart (Dual S&H line 39, MagusCVTrigger, Liches_Brew_v1, 2LFO_GATER) and different order or values at the same time
   (tuplet, FlynnsFrontier, addi_seq; cause 11 may explain some, not measured). **Pinned in cycle 130:**
   _LICH_ADSR_envelope (cause 9), 5_oscillator (10), Filtremolo (10), Fascination_I (11), Liches_Brew_v1 (12).
   Liches_Brew_v1's libpd-mode trace difference is a no-argument `[metro]`'s `CV_OUT_2` sends at 1, 21, 41 ms in Pd
   and 0, 20, 40 ms in pdlang (pdlang mode line-exact; not pinned).
7. **pdref runner limits (34 rows, harness only).** No audio input, no `dac~`-less render, no host-send hook in the
   render shim, no events on the pdlang side. `plibpd.py` + `pd_io_driver.c` in the evidence dir do all four.
8. **`r~` walked before its `s~` reads the previous block (2 patches, found in cycle 123).** In Pd an `r~` is a DSP
   source; when its canvas's list (newest created first) reaches it before the `s~` chain, it copies the `s~` buffer
   before this block's `s~` wrote it: a one-block delay (d_global.c `sigreceive_perform`). pdlang reads the current
   block in every pd mode. Cloud_Delay's `r~ dry` and PD_Phaser's `r~ output1` / `r~ output2` are created after
   their `adc~`: 0.01 / 0.69 dB; with every `r~` created first (Pd then reads the current block) 126.98 / 92.14 dB.
   Probe s1 -2.89 dB, s2 inf (`35ea9b65:harness/evidence/adcorder-cycle123/`).
   **Fixed in cycle 125** (`ReadKind::Block`, src/lower/sendrecv.rs `pd_reads`, Pd's order by `pd_writer_first`; a
   `catch~` the same way): probes s1-s4 and the throw~ / catch~ probes t1-t4 inf in libpd and pdlang mode; driven,
   both modes: Cloud_Delay 0.01 -> 128.51 dB, PD_Phaser 0.69 -> 93.04 dB (and Fascination_V 83.33 -> 129.13 dB in
   libpd mode, 83.31 -> 125.76 dB in pdlang mode). Evidence: `35ea9b65:harness/evidence/pdsendrecv-cycle125/RESULTS.md`.

Causes 9-12 come from cycle 130 (w3-plibpin) and are all new, none in BACKLOG. Cause 12 is next to B105's cycle-120
iemgui gaps and its load-order note, but it is a different rule. They cover the five rows below 90 dB in both pd
modes (judge 129). Each is shown by a probe and by a variant that keeps Pd's render and trace byte-identical; the
variant brings the row to libpd mode 113.83 dB to inf. In pdlang mode only `osc-1word` is left (the same variants
without it give the libpd-mode values). Evidence, per-row table and commands: `35ea9b65:harness/evidence/plibpin-cycle130/RESULTS.md`.

9. **A bang into `[trigger]`'s `f` outlet sends nothing (1 patch).** Pd's `trigger_list` with no atoms sends 0 from a
   float outlet; pdlang's `Cast::F` emits only on a float. _LICH_ADSR_envelope's `Button_1` bangs `[t f 0] -> [sel 0]`
   (Pd: `line~` to 0 at sample 1024): -7.32 dB; variant `[f]` in its place: inf in both modes. Probe a1.
10. **A bang into a control binop's left inlet is dropped (2 patches).** Pd's `binop1_bang` sends `f1 op f2` (f1 the
    last float of the left inlet); pdlang ignores a non-float there, as hvcc does, and keeps no f1. Filtremolo's
    `[t b f] -> [+]` (speed: Pd 10.01 Hz, pdlang 5.01 Hz; this is the "two `osc~`s -3.00 dB" of cause 3) and
    5_oscillator's six `bng`-driven `[+ 1]` / `[- 1]` / `[* 1]` in `pd saws`. Variant (`binbang.py`, a `[f]` holding f1):
    Filtremolo 5.35 -> 147.62 / 118.32 dB (libpd / pdlang mode), 5_oscillator 19.24 -> 147.03 / 102.12 dB. Probe f1.
11. **Receivers are called oldest first; Pd calls them newest first (1 patch).** `pd_bind` puts a new binding at the
    head of the name's bind list; pdlang keeps hvcc's creation order (probe r1: Pd R3 R2 R1, pdlang R1 R2 R3).
    Fascination_I's six `[r $0-intensity]`, one opening `$0-chaos` for another's `spigot`, set a different `scaling`
    range from 256 ms, and from 31744 Pd plays a note pdlang does not: 4.70 dB. Variant (`rorder.py`, one `[r]` ->
    `[t a ...]` in Pd's order): inf / 109.74 dB. Measured within one canvas only; across canvases and abstraction
    instances Pd's order is the reverse of the bind (instantiation) order, which is not hvcc's "deeper first".
12. **An init `tgl` is set again at load (1 patch).** Pd sets an init GUI's value when it is created and at load sends
    its CURRENT value (`canvas_loadbang`, object order). `lower_iemgui_init` (cycle 120) feeds the saved value at the
    GUI's place, so a `[loadbang]` that toggled the GUI earlier is undone (probe t1: Pd `A: 1, A: 1`, pdlang `A: 1,
    A: 0`). Liches_Brew_v1's two init `tgl`s gate both outputs: -3.40 dB. Variant (init off + a `[loadbang] -> [f]`
    mirror at the GUI's place): 113.83 / 87.32 dB. The 87.32 is `osc-1word` alone (113.83 without it), above K5's
    80 dB floor. A float-body init GUI (`hsl` ...) takes the same desugaring; only `tgl` is measured.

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
   previous block (src/lower/sendrecv.rs, the same sort as `pd_writer_first`). Gate: probe s1 inf; Cloud_Delay and
   PD_Phaser driven >= 90 dB (their r~-first variants are 126.98 / 92.14 dB). Done in cycle 125: 128.51 / 93.04 dB.

Order: 1, 2, 3, 4 are small and independent (different kernels; 1 moves the most patches), 6 can run beside them
(harness only); 5 is medium; 7 last.

### Cycle 130: the five rows below 90 dB in both pd modes (causes 9-12)

Each fix is for libpd / pdlang mode only; hvcc mode stays the same (C3). Each gate is the cause's probe line-exact in
both modes plus its rows driven (`ci/run.sh plibpd --rows`), then `ci/gate.sh plibpd-gate`. The rows' variant values
are the targets.

9. (cause 10, 2 rows) A control binop keeps f1 and a bang into its left inlet sends `f1 op f2` (`binop1_bang`):
   `src/control/sim.rs` `binop` (line 145) and `src/control/qsim.rs` `binop` (line 1405), the left cell in the
   stateful sets (`src/control/plan.rs:943`, `src/control/build_queue.rs:583`). Gate: probe f1; Filtremolo >= 147 /
   118 dB, 5_oscillator >= 147 / 102 dB.
   **Done (cycle 131, w1-pdbinoptrig):** probe f1 line-exact in both modes; Filtremolo 5.35 -> 147.62 libpd / 118.32
   pdlang, 5_oscillator 19.24 -> 147.03 / 102.12 dB (`35ea9b65:harness/evidence/pdbinop-cycle131/RESULTS.md`).
10. (cause 9, 1 row) A non-float message into `[trigger]` sends 0 from an `f` outlet: `src/control/sim.rs` and
    `src/control/qsim.rs` (`Cast::F`, lines ~1281 / ~1279). Gate: probe a1; _LICH_ADSR_envelope inf.
    **Done (cycle 131, w1-pdbinoptrig):** probes a1 and a2 line-exact in both modes; _LICH_ADSR_envelope -7.32 -> inf
    in both modes (`35ea9b65:harness/evidence/pdbinop-cycle131/RESULTS.md`).
11. (cause 12, 1 row) An init GUI starts at its saved value and sends its current value at load:
    `src/control/desugar.rs` `lower_iemgui_init` (line 1180) and `src/control/iemguiinit_cycle120_tests.rs`. Gate:
    probe t1; Liches_Brew_v1 >= 113 dB libpd, >= 87 dB pdlang (`osc-1word`, K5); the cycle-120 iemgui probes unchanged.
12. (cause 11, 1 row, the widest) A bus calls its receivers newest first: `src/control/plan.rs` (bus receivers, `rank`,
    lines ~871-900) and `src/control/build_queue.rs` (~lines 485-500). First probe cross-canvas and abstraction
    orders against Pd (only one canvas is measured). Every multi-receiver bus in a pd-mode patch is affected, so
    `full` (all pdref / plibpd / FM legs) must show no row falling. Gate: probe r1; Fascination_I inf / >= 109 dB; the
    7 trace-differing library rows re-checked (cause 6).
    **Done (cycle 132, w3-pdrecvorder):** probes against Pd showed the rule holds across sub-patches and abstraction
    instances: a bus calls its receivers in the reverse of creation (text) order, a sub-patch's or an instance's
    contents at their place in the text (r2, r3), for a send, a `;` message, a receiver that sends on and a host
    message (r4). Init / loadbang order is not a bind list, so it is unchanged and already matches (r6: Pd and pdlang
    B1 A1 A2 L1 L2). `plan.rs` / `build_queue.rs` sort a bus by `pd_bind_serial` in libpd / pdlang mode; hvcc mode
    keeps its order. r1-r4 and r6 line-exact in both modes; Fascination_I 4.70 -> inf libpd / 109.74 pdlang; no
    library row fell, and two trace-differing rows now first differ later (addi_seq line 2 -> 7 in both modes,
    Befaco tuplet line 0 -> 2 libpd and line-exact pdlang) (`35ea9b65:harness/evidence/pdrecvorder-cycle132/RESULTS.md`).

Order: 9 and 10 touch the same functions in `sim.rs` / `qsim.rs`: one task. 11 is independent (`desugar.rs`) and can
run beside it. 12 shares `plan.rs` / `build_queue.rs` with 9's stateful sets, so it goes after 9. It also moves the
most behaviour, so it comes last.
