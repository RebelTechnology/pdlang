# Inexact build flags: `-fmath=host` and `-fprecision=single`

Two build flags trade exactness for speed on the Cortex-M4F (the OWL pedal), where the transcendental maths and
every double operation are the pd modes' main per-sample cost (`docs/OWL-PROFILING.md`):

- `-fmath=host`: the emitted object calls named host functions (`pdlang_expf`, `pdlang_exp`, ...) instead of
  libm / LLVM intrinsics, and the host maps them (the OWL wrapper to OwlProgram's table kernels).
- `-fprecision=single`: the pd modes (`libpd`, `pdlang`) compute in binary32 where Pd computes in double.

Neither build can match its reference bit for bit, so neither is judged by the exact gates. This document says how
a gate tells the two kinds of build apart, how an inexact build is judged (section 2), what the kernels' errors
are and the limits derived from them (section 3), which rows the tolerance leg runs and against what (section 4),
and how `-fprecision=single` is built (section 5). `docs/DESIGN-compat.md` "Inexact build flags" states the rule
for the compatibility modes.

## 1. Exact or tolerance, per build

A build is named by its spec, `mode[+flag...]` as `harness/irdiff_mode.sh --modes` writes it (`pdlang`,
`libpd+fprecision=single`, `pdlang+fmath=host`, `hvcc+fmath=host`). The rule:

- A spec is **inexact** when it carries `fmath=host`, or `fprecision=single` in a pd mode. Every other spec is
  **exact**: the default build of each mode (double in the pd modes, libm / intrinsics inline), `-ffast-math`
  builds (judged as today), and `hvcc+fprecision=single`, which is hvcc mode itself (hvcc mode is single
  precision: the flag names the trade hvcc mode already makes and brings it to the pd modes).
- An exact spec runs the exact gates, unchanged (pdref-gate, plibpd-gate, fmpd-gate, the vector legs, the
  sweep): SNR clusters at >= 90 dB, line-exact traces, `docs/DESIGN-compat.md`'s deviations. The default build
  never takes the tolerance path, and an exact gate never reads a tolerance limit.
- An inexact spec runs only the tolerance leg (section 4): its render is compared with the default build of the
  same mode at the same commit (the inexact flags dropped) by `harness/inexact/tolerance.py`, against the limits of
  the kernels the row uses. Its traces (print, host sends) must still be line-exact where they carry no maths
  result, and its control timing is the default build's: neither flag changes when anything happens (section 5.2).

The leg derives the kind from the spec, never from a list of rows: `inexact(spec) = "fmath=host" in flags or
("fprecision=single" in flags and mode in {libpd, pdlang})`, one function the leg's runner and its self-test share.

## 2. The tolerance comparison: `harness/inexact/tolerance.py`

Per output channel of the candidate against the reference render (pdref's render format), it reports C1's SER
(`sweep.snr_x`), the largest absolute error, the largest relative error over the samples above a floor (default
1e-3 of the channel's peak), the pitch error in cents over the tonal windows, the fundamental's phase difference,
pdref's lag report and pdref's spectrum (third-octave band differences, harmonics and spurs); it reuses
`pdref.py` / `sweep.py` / `harness.py` by import.

Pitch: per window of 4096 samples (hop 4096), when the reference has a clear fundamental (`pdref.harmonics` on the
window's 7-term Blackman-Harris spectrum), each render's frequency is the phase advance per sample of the
reference's peak bin (the bin of the window and of the window one sample later); the error is `1200 log2(f_cand /
f_ref)`. A window counts only when that bin holds a stationary partial: its power within 60 dB of the window's
strongest bin, DC included (pdref.harmonics looks above its DC guard only, so a window that is mostly a DC level or
a slow ramp can have a "clear" fundamental hundreds of dB down, whose phase advance is rounding noise), and the
reference's frequency at the bin within one bin of the spectrum's peak estimate (else a sweep or a beat in the
window; counted `rejected`). Without the two rules the leg's first run read 4.7-12 cents on exp~'s ramp and on
FascinationMachine I / III windows of that kind. The estimate is not limited by the bin width (11.7 Hz at 48 kHz) but by the samples' float32 rounding:
within 3e-6 cents of the true pitch on float32 tones from 110 Hz to 15 kHz, 0.007 cents at 30 Hz, where the
negative-frequency image enters the window's main lobe (a longer `--pitch-win` moves that edge down). The bias is
the same on two renders of one tone, so their difference resolves finer still.

Verdict: `--limits harness/inexact/limits.tsv --kernel NAME...` (the loosest limit of each measure over the
named kernels) gives PASS when every checked measure holds on every channel; a cents limit on a channel with no
tonal window is reported unchecked, never passed. A pitch error moves the sample-wise measures without bound (one
cent over 8192 samples at 440 Hz is a 16 dB SER), so a pitch kernel is bounded by cents and relative error, never
by SER; an amplitude kernel by relative error and the spectrum.

Checked on a real inexact pair, the `vd-float` deviation (pdlang mode's binary32 `vd~` against libpd), rows
`v2_frac` and `v5_mix`: tolerance.py's SER is pdref's to the digit (161.3089 / 161.4754 dB on the moved channel,
inf on the other), max absolute error 5.96e-8, max relative error 1.4e-6 / 4.0e-6, pitch 2e-8 cents (11 tonal
windows), phase 3e-8 degrees, band difference 0.00 dB. Evidence: the loop repo's `evidence/cycle198/` (`dod4_vd.log`,
the renders and their pdref logs; `kernel_err.tsv`, `build_owl_hostmath.log`, `pow_logf_probe.c`, `maths_rows.txt`
for sections 3 and 4).

## 3. Kernel accuracy and the limits

`harness/inexact/kernel_err.c` (built by `build_owl_hostmath.sh`) evaluates, for each object the operator measured
on the pedal, Pd 0.56-5's formula (`src/d_math.c`, `src/x_vexp_fun.c` at f009fd8d) at 2^22 inputs of its domain
against Pd's double expression unrounded ("libm double"):

- `pd`: Pd's own output, the double rounded to binary32: the floor of any binary32 output.
- `owl-firmware` / `owl-fallback`: pdlang mode with `-fmath=host` and the OWL map (`harness/inexact/owl_hostmath.c`)
  on the firmware-size tables (pow 2^11 = 2048, log 2^14 = 16384 entries, what the pedal's firmware supplies) and on
  OwlProgram's committed fallback tables (pow 64, log 256). The imports follow pdlang mode's widths: mtof~ /
  dbtorms~ the binary64 `exp`, ftom~ / rmstodb~ the binary64 `log`, `expr~ pow()` the binary64 `pow`, exp~ the
  binary32 `expf`, `expr~ sin()` the binary32 `sinf`.
- `single`: the `-fprecision=single` case, Pd's formula in binary32 throughout (float constants, the float libm
  function, float arithmetic), which is what hvcc mode computes.

Errors in the object's unit: cents for pitch (mtof~ `1200 log2(got / ref)`, ftom~ `100 (got - ref)`), dB for
amplitude (`20 log10(got / ref)`; rmstodb~ `got - ref`), absolute for sin; relative error beside a frequency or
amplitude output.

| Object (domain) | pd (binary32 output) | owl-firmware | owl-fallback | single |
|---|---|---|---|---|
| mtof~ (MIDI 0..127) | 1.0e-4 cents | 0.303 cents, rel 1.75e-4 | 9.39 cents, rel 5.4e-3 | 7.3e-4 cents, rel 4.2e-7 |
| ftom~ (8.18 Hz..12.5 kHz) | 3.8e-4 cents | 0.0534 cents | 3.38 cents | 1.4e-3 cents |
| dbtorms~ (0..120 dB) | 5.2e-7 dB | 1.5e-3 dB, rel 1.75e-4 | 0.047 dB, rel 5.4e-3 | 8.5e-6 dB, rel 9.8e-7 |
| rmstodb~ (1e-5..10) | 3.8e-6 dB | 2.7e-4 dB | 0.017 dB | 1.2e-5 dB |
| exp~ ([-10, 10]) | 5.2e-7 dB | 1.5e-3 dB, rel 1.75e-4 | 0.047 dB, rel 5.4e-3 | = pd |
| `expr~ pow($v1, 1.5)` ([1e-6, 1]) | 5.2e-7 dB | 1.9e-3 dB, rel 2.18e-4 | 0.072 dB, rel 8.2e-3 | = pd |
| `expr~ sin($v1)` ([-pi, pi]) | 3.0e-8 abs | 1.9e-5 abs | 1.9e-5 abs (no table) | 3.3e-8 abs |

Against the operator's pedal measurement (OWL Genius, `--target=thumbv7em-none-eabihf -O2` pdlang mode with the libm
calls renamed to OwlProgram's kernels): mtof~ 0.303 cents (0.30 measured), ftom~ 0.0534 cents (0.05),
exp / dbtorms~ relative 1.75e-4 (1.7e-4), fallback mtof~ 9.39 (9.4) and ftom~ 3.38 cents (3.4), relative 5.4e-3
(5.4e-3): all within 10%. `pow` is 2.18e-4, 28% above 1.7e-4: on the device `fast_powf`'s inner `logf` is itself
`fast_logf` (`basicmaths.h` maps it under `ARM_CORTEX` and `-ffast-math`, and the map's build states that mapping),
so pow carries the log table's error times the exponent on top of the exp table's; with libm's `logf` inside, the
same sweep gives 1.74e-4 (`pow_logf_probe.c` in the evidence). The operator's single "pow / exp 1.7e-4" matches exp,
and pow with a libm log; which one the pedal measurement saw is not known. The `single` column is the
`-fprecision=single` cost: at most 7.3e-4 cents and a relative 1e-6 on these objects; on exp~ and pow the float
function's worst error equals that of Pd's double rounded to binary32, and sin's is 3.3e-8 against 3.0e-8.

The limits (`harness/inexact/limits.tsv`, kernels `host:<object>` and `single:<object>`) are about twice each
measured worst error, rounded up: e.g. `host:mtof~` 0.6 cents and relative 4e-4 (measured 0.303 / 1.75e-4, margin
1.98x / 2.3x), `host:ftom~` 1.1e-3 MIDI (0.0534 cents = 5.3e-4: 2.06x), `single:mtof~` 0.0015 cents (7.3e-4: 2.04x).
The margin covers what the kernel sweep does not: the device's `-ffast-math` contraction in OwlProgram's kernels
(the native build compiles them with OwlProgram's own `-O3 -ffast-math` but without FMA) and inputs between the
sweep's points (2^22 per domain, finer than the table steps). A limit bounds a probe that exposes the object's
output; a whole patch takes the limits of the kernels it uses. Patch-level limits (a library or FascinationMachine
row, where errors pass through oscillators, filters and feedback) are set from the first tolerance run of section 4
with the same margin, never retaken to hide a fall (section 4.3).

OwlProgram has kernels for exp, pow, log, log2, log10 (`fast_*`, tables) and sin, cos (CMSIS-DSP's 512-point
`arm_sin_f32` / `arm_cos_f32`, which need no table from the firmware). It has none for expm1, log1p, asin, acos,
atan, sinh, cosh, cbrt; `fast_atan2f` exists in `basicmaths.c`, but `basicmaths.h` does not map `atan2` to it, so
an OWL build of an hvcc patch calls libm's `atan2f`, and so does the map. exp2 and exp10 have kernels
(`fast_exp2f`, `fast_exp10f`) but are not imports.

## 4. The tolerance leg

`ci/run.sh inexact [--spec SPEC] [--rows FILE]` (`harness/inexact/leg.py`, report-only, not in `full`; self-test
`harness/inexact/test_leg.py` in `quick`). It builds the OWL map (`build_owl_hostmath.sh` from
`PDLANG_OWLPROG_SRC`), then renders each row twice with one pdlang binary through the public driver (`pdlang -c`,
which takes the `-f` flags; the `render-emit-*` commands do not): the candidate under SPEC (default
`pdlang+fmath=host`) and the reference under the default spec of the same mode (the inexact flags dropped, any
other flag kept). With `fmath=host` the candidate is linked with `libowl_hostmath.a` ahead of libm, so its imports
are OwlProgram's kernels on the firmware-size tables. Both objects are linked with `harness/pdlang_param_shim.c`
(the ctx ABI) and run on the same event script twice: the audio run, judged by `tolerance.py` per channel, and the
print / host-send trace run, compared line by line and reported (`trace N/N exact` or the first differing line):
a trace line that carries a maths result may move, any other must not. A spec's flags are its driver options
without the dash for the inexact flags (`fmath=host` is `-fmath=host`) and `-f<flag>` for any other, as
`irdiff_mode.sh` (`fast-math` is `-ffast-math`). An exact spec is refused (exit 2); a spec whose flag the driver
refuses is reported `UNSUPPORTED` row by row with the driver's error (`libpd+fprecision=single` until S2:
`pdlang: error: unknown argument: '-fprecision=single'`). Verdicts: PASS, FAIL, UNSET (no patch-level limit),
REFUSED (the mode's default build refuses the patch), UNSUPPORTED, NO-IMPORT (a probe whose candidate imports
nothing), LIBM-LEFT (a transcendental libm call left in the candidate), ERROR; the leg exits 1 on a FAIL, ERROR,
NO-IMPORT or LIBM-LEFT row. About 30 s per spec warm (debug pdlang, 8 jobs).

### 4.1 Rows

- Probes (`harness/testdata/inexact/probes.tsv`, one folder per probe under `probes/`, written by
  `harness/mkprobe.py` from the `.spec` beside each), each object fed by `phasor~` (the operator's shape), two
  channels each, checked against the kernel's `host:` limits (`single:` under `fprecision=single`, both when a spec
  has both flags). `pinx_mtof`: a slow sweep MIDI 48..72 through mtof~ into osc~, held to cents only (the tone's
  phase drifts by its pitch error, so a sample-wise bound on it would grow without limit), and mtof~ over MIDI
  0..127 scaled by 2^-14, held to the relative error; `pinx_ftom`: 200..400 Hz through ftom~ and mtof~ into osc~
  (cents, ftom~'s and mtof~'s limits) and ftom~ over 8.18 Hz..12.5 kHz (absolute error in MIDI); `pinx_dbtorms`
  0..120 / 0..60 dB, `pinx_rmstodb` 1e-5..10 / ..0.01, `pinx_exp` [-10, 10] / [-10, 0], `pinx_pow`
  `expr~ pow($v1, 1.5)` over [1e-6, 1] / [1e-6, 1e-3], `pinx_sin` `expr~ sin($v1)` over [-pi, pi] / [0, pi / 2], each
  output held to all its kernel's measures. The events are plibpd's generated process lines (no receiver), 94 x 512
  frames.
- The OWL library: the plibpd gate rows (`harness/plib/gate-patches.txt`) whose candidate object has an undefined
  `pdlang_*` symbol other than the host hooks (`nm -u`), with plibpd's driven events and audio input. The selection
  is by the object, never a list: a value the static schedule computes at compile time (exact, in Rust) is no
  import, while the device's build would call its kernel. In pdlang and libpd mode it selects 16 rows: the 15 of the
  source scan (5_oscillator, Fascination_I / III / IV / V, Liches_Brew_v1, ACID_Groovebox, sawcv8stamp,
  sawcvstnoamp, Filtremolo, FmPerc, Kick_Drum, FmDroneDelay, Encrypter, Harmonic_Sweep) and Jet_Engine, which
  imports `cosf` with no maths box in its source (the import is inside one of its vanilla filter or oscillator
  objects; which one is not pinned); hvcc mode adds grstlzr (`cosf`, 17 rows). The other 33 (32) gate rows import nothing.
- FascinationMachine I-V at 1 s (fmpd's 750-tick rows, no events, host block 64), all of which import `exp`
  (control `mtof`). Without `PDLANG_FM_SRC` / `PDLANG_PLIB_SRC` the leg says the input is not mounted and runs the
  rest.

### 4.2 The first run (pdlang 2adced49, OwlProgram feature/pdlang 7b2f97c)

Every probe passes its `host:` limits in all three specs; the numbers reproduce section 3's sweep (worst error
on the object's output; the tone's pitch error is a window mean over a narrow sweep, so far below the kernel's
worst):

| Probe | checked (limit) | pdlang / libpd `+fmath=host` | hvcc `+fmath=host` |
|---|---|---|---|
| pinx_mtof | tone cents (0.6); output rel (4e-4) | 0.0096 cents; 1.75e-4 | 0.0096 cents; 1.75e-4 |
| pinx_ftom | tone cents (0.6); output abs MIDI (1.1e-3) | 0.032 cents; 5.26e-4 | 0.032 cents; 5.34e-4 |
| pinx_dbtorms | rel (3.5e-4), loud bands (0.003 dB) | 1.75e-4, 4.5e-5 dB | 1.75e-4, 4.5e-5 dB |
| pinx_rmstodb | abs dB (5.4e-4) | 2.67e-4 | 2.67e-4 |
| pinx_exp | rel (3.5e-4), loud bands (0.003 dB) | 1.75e-4, 1.2e-4 dB | 1.75e-4, 6.8e-5 dB |
| pinx_pow | rel (4.4e-4), loud bands (0.004 dB) | 2.16e-4, 2.6e-5 dB | 2.16e-4, 2.5e-5 dB |
| pinx_sin | abs (3.8e-5) | 1.89e-5 | 1.89e-5 |

Every trace is line-exact against its reference except hvcc+fmath=host's Liches_Brew_v1, whose last host send
(`@1000.021 send CV_OUT_1`) carries a computed value (0.628363 vs 0.716844), a maths result whose move the
row's audio error (SER -1.6 dB) already shows. Logs: `inexact_<spec>.log` in the evidence.

### 4.3 Patch-level limits

`harness/testdata/inexact/patch-limits.tsv`, one line per `<spec>/<row>` (`limits.tsv`'s format), from the first
run's `leg.py --write-patch-limits` (twice each measured error: SER less 6.02 dB rounded down, 200 dB for identical
renders; the loud bands' difference and the cents over tonal windows doubled, two digits up). For pdlang and libpd
`+fmath=host`, whose numbers are equal row for row, every library and FM row passes them. The errors are large
because each row's import sets a frequency (control mtof into `osc~` / `phasor~` / `fm~`, `pow~` as a pitch CV):
the candidate's oscillators drift in phase and the SER falls window after window over the second (`segser.txt` in
the evidence: e.g. FmPerc 19, 13, 8, 4 ... dB per 4096 samples, sawcv8stamp 32 to 17 dB), so the SER bound only
holds this render length and these events. The pitch error where a window is tonal is the mtof~ kernel's (FmPerc,
Kick_Drum, FmDroneDelay 0.29-0.30 cents against host:mtof~'s measured 0.303; Fascination_I and IV 0.10,
Fascination_V 0.0008); Fascination_III's 0.88 cents are a sideband of its `fm~` abstraction (a sideband's error is
the carrier's plus a multiple of the modulator's). Encrypter and Filtremolo differ only in the first one or two
windows; Jet_Engine and ACID_Groovebox render identically (the import's result does not reach the output under the
leg's events). hvcc+fmath=host has no patch limits, so its rows are UNSET: its pitch errors (11 cents on
Fascination_V and FascinationMachineV, 64 cents on one Filtremolo window, with powf and cosf imported) are far
above the kernels' and their cause is not found (section 6).

References, in order of arrival: (1) the default build's render, native (this leg); (2) the pedal's own render of
the same build (D6: the operator runs it); (3) OwlProgram's mainline-hvcc build of the patch, the device's current
maths (hvcc mode with OwlProgram's `-ffast-math` macros), compared with `hvcc+fmath=host`. The leg is report-only;
it can gate once the hvcc rows are explained. `-fprecision=single` uses the same leg and rows with the `single:`
limits; its rows need patch-level limits of their own from their first run.

## 5. `-fprecision=single`

### 5.1 The flag

`-fprecision=<double|single>`: the floating-point width of the maths pdlang emits where Pd computes in double.
Default `double` in the pd modes. hvcc mode is single precision already (hvcc computes in binary32 throughout), so
`-fprecision=single` with `-fcompat=hvcc` changes nothing and `-fprecision=double` with it is refused (`error:
'-fprecision=double' is not supported with '-fcompat=hvcc': hvcc mode is single precision`); an unknown value is
refused as `-fcompat=` refuses one. Not `-fsingle-precision-constant`: GCC uses that name for a narrower meaning
(only floating constants are single). The flag composes with `-fmath=host` (both: the binary32 imports
`pdlang_expf` ... in place of `pdlang_exp`) and with `-ffast-math`.

### 5.2 What it changes

Every f64 operation the pd-mode lowering emits is one of three kinds (`git grep -n 'f64_type()' crates`, tests
left out; `crates/pdlang-codegen/src/lower/` unless named):

| Kind | Sites | Under `-fprecision=single` |
|---|---|---|
| Per-sample signal maths, double as Pd's C | `kernels.rs` `pd_acoustic_f32` (signal mtof~, ftom~, dbtorms~, rmstodb~, dbtopow~, powtodb~: double `exp` / `log` and the double arithmetic around them), `pd_vcf_tabfudge_f64` (vcf~'s double table index); `delay.rs` `pd_vd_ir` (vd~ / delread4~ in `libpd` mode; `pdlang` mode is binary32 already, `vd-float`); `eval/tabsig.rs` `tabsig_sample_len` (tabread4~ with a non-zero onset: Pd's double index), `tabosc_sample` (tabosc4~'s double phase); `sigexpr.rs` `f64t` (pd-mode `expr~` scalar subtrees in double, x_vexp's `(double)` casts) | binary32: Pd's formula with float constants, the float libm function (or `pdlang_<name>f` with `-fmath=host`), float arithmetic in Pd's order |
| Control-rate and init maths | `queue_gen.rs` `pl_value` / `pl_diff` / `pl_since` (control `line`'s value), `tab4` (control tabread4), `cell_range` / `cell_quant` (`array` range / quantile), `pd_acoustic` (control mtof .. rmstodb); `kernels.rs` `pd_vcf_qcoefs_direct` (vcf~'s per-block q coefficients); `eval.rs` `pd_hip_coef` (hip~'s coefficient per frequency message); `tabsig.rs` `tabosc_apply` (a tabosc4~ phase message); `delay.rs` `pd_head_ir`, `build.rs` `bgm_vd_tables` (vd~ ring constants); `queue_init.rs` `build_pd_env_init`, `libm_call_f64` (env~'s window: double `cos`), `build_pd_env_kernel` (env~'s output, `powtodb` in double, once per period) | binary32 for the value maths (the result of a line, an mtof, a coefficient); integer and index arithmetic unchanged |
| Time, the ABI and compile-time values | `queue_init.rs` `qt_ty` / `qt_none` / `qt_zero`, `build_queue_init` (libpd mode's f64 Pd logical time in the queue; pdlang mode's sample clock is an i64), `build_queue_send`, `build_pd_thr_kernel` (threshold~'s ms per tick); `abi.rs` `emit_static_dispatch` (the static schedule's dispatch times), `emit_ctx_process` (`pdlang_send_message`'s `double delay_ms`); `rt.rs` `alloc_f64` / `load_f64` (pd-mode f64 ctx cells), `pd_print_ts_ir`, `pd_sclock_tick_ir`, `pd_tick_of_ir`, `emit` / `build_ctl_rt` (schedule times and sr constants); `queue_gen.rs` `stmts` (`timer`'s elapsed time); hvcc mode's `ld_sr` / `ms_samples` / `rt.rs` `ms2samples_ir` / `un` (hvcc's own arithmetic); `build.rs` `build_graph_module_inner` (the f64 type handle); `crates/pdlang-control/src/control/queue_libs.rs` (one f64: an abstraction argument parsed at compile time; the control crate's Pd arithmetic runs in Rust at compile time, never in the object) | unchanged: when a message happens is not maths precision (libpd mode keeps Pd's double logical time, pdlang mode its sample clock), the ctx ABI is the host interface (`docs/STATE-ABI.md`), and a compile-time value is computed once in Rust |

Per object: mtof~ / ftom~ / dbtorms~ / rmstodb~ (signal and control) move by at most 7.3e-4 cents / 1e-6
relative (section 3's `single` column); exp~ and `expr~ pow()` do not move on the sweep (the float function's worst
error is Pd's rounded double's), `expr~ sin()` by an ulp at most (3.3e-8 against 3.0e-8; pdlang mode calls `sinf`
there already); vd~ / delread4~ in `libpd` mode becomes `vd-float`'s kernel (pdlang mode's, 148.91 dB or more
against libpd on every moved row); tabread4~ with a non-zero onset, tabosc4~ and vcf~ lose the bits of a double
phase or index past binary32 (a long table read far from its onset, a slow oscillator's phase: the step that
measures them is S3's); control `line`'s ramp value, `array quantile`, env~'s dB output move in their last bits.
Every such change is a fall from bit-exact, judged by the tolerance leg, never listed as a `docs/DESIGN-compat.md`
deviation.

Relation to `vd-float` and hvcc mode: `vd-float` is one pdlang-mode deviation that already computes vd~ in
binary32 and still meets the exact gates (>= 90 dB, spectrum and phase, its DESIGN-compat row). Under
`-fprecision=single` every site of the first two kinds goes binary32 in both pd modes, including vd~ in
`libpd` mode, and the build is judged by tolerance instead, so a kernel need not meet 90 dB against libpd: a pitch
kernel is held to cents, an amplitude kernel to relative error. hvcc mode is this trade already; the flag brings
it to the pd modes, keeping their structure (Pd's object semantics, schedule and timing) while taking hvcc's
precision. On the Cortex-M4F this removes the soft-double calls (`__aeabi_d*`) around each maths call, which fast
maths alone cannot: with OWL fast maths mtof~ / ftom~ / dbtorms~ still cost 175-190 cycles per call on the pedal
(the operator's measurement), most of it the double arithmetic and conversions around the call.

### 5.3 Interaction with the two pd modes

`libpd` mode with the flag is no longer Pd's exact output; it keeps everything else of `libpd` mode (its kernels'
structure, Pd's double logical time). `pdlang` mode with the flag also keeps its deviations (`osc-1word`,
`sample-clock`, `vd-float`). A row's tolerance reference is always the default build of the same mode.

### 5.4 Build steps (one Worker task each)

- S1. The tolerance leg (`ci/run.sh inexact [--spec SPEC] [--rows FILE]`, report first): section 4's runner for
  `-fmath=host` (the flag itself is built separately): the spec rule of section 1 with its self-test, the
  probes, the `nm -u` row selection, renders of spec and default spec, `tolerance.py` with the kernel limits; the
  patch-level limits from its first run.
- S2. The flag: `-fprecision=<double|single>` in the driver (`docs/CLI.md`), a `Precision` in the lowering
  options, the refusals of 5.1; no IR change yet (`irdiff_mode.sh --modes pdlang,pdlang+fprecision=single --all`
  identical); S1's leg accepts the spec.
- S3. The acoustic kernels: `pd_acoustic_f32` and the control `pd_acoustic` in binary32 under the flag (mtof~,
  ftom~, dbtorms~, rmstodb~, dbtopow~, powtodb~, signal and control); probes against `single:` limits; the
  thumbv7em `__aeabi_d*` calls of each probe counted before and after (`llvm-objdump`).
- S4. The delay and table kernels: vd~ / delread4~ in `libpd` mode (`PdVd::float`), tabread4~ with an onset,
  tabosc4~, vcf~ (table index and q coefficients), hip~'s coefficient; probes that measure the phase and index
  loss (a long read far from the onset, a slow `tabosc4~`).
- S5. The control and expr sites: control `line`, `tabread4`, `array` range / quantile, env~ / threshold~, pd-mode
  `expr~` / `expr` double subtrees; probes.
- S6. The census: every `__aeabi_d*` call site per object over the corpus, the library and FascinationMachine
  (thumbv7em `llvm-objdump`) in the default and the `fprecision=single` build, each traced to its object and
  rate; the operator's pedal re-measure (D16).

Status. S2 is done: the driver parses `-fprecision=` (last one wins) and refuses as 5.1 says (in owl mode the
message names `-fcompat=owl`); `pdlang_front::pdparse::Precision` rides on the patch as `compat` does, and
`compile::build` lowers under it (`compile::lowering_precision`, `Single` only in a pd mode), so the lowering's
entry points keep their signature. The default build's IR is unchanged (`irdiff_mode.sh` hvcc, libpd and pdlang
vs the parent: 0 of 6894 comparisons differ each), and hvcc / owl mode's IR with `-fprecision=single` is the
default's. `irdiff_mode.sh` passes a spec's `+flag` as `-f<flag>`, so the spec is written
`pdlang+precision=single` (and `pdlang+math=host`); section 1's `fprecision=single` names the same build.

S3's signal half is done: `kernels::pd_acoustic_single_f32` is the six signal objects' Pd formula in binary32
(`harness/inexact/kernel_err.c`'s `single` case; the JIT equals it bit for bit at every branch edge and on a
dense ramp, `lower/kernels/precision_tests.rs`). `irdiff_mode.sh --modes pdlang,pdlang+precision=single` (default
rows) differs on 18 rows (36 comparisons, driver and thumbv7em), each holding one of the six objects. The probes
(`harness/testdata/precision/`: one per object on two ramps over its domain, and a tone probe judged in cents) pass
their `single:` limits in both pd modes, with and without `-fmath=host` (the host build linked with the libm map
renders what the plain single build renders). dbtopow~ and powtodb~ measure, by `kernel_err.c`'s method (2^22
inputs; dbtopow~ over 0..120 dB, powtodb~ over power 1e-10..100), a relative 1.90e-6 (8.3e-6 dB of power) and
1.23e-5 dB; their limits are `single:dbtopow~` relative 4e-6, spectrum 3.5e-5 dB, and `single:powtodb~` 2.5e-5 dB.
A pitch kernel's sample-wise columns bound a probe of the object's own output, never a tone (a pitch error moves an
oscillator's samples without bound, section 2), so the tone probe is judged by the two rows' cents alone.

thumbv7em (`--target=thumbv7em-none-eabihf -O2`), the same in libpd and pdlang mode: undefined `__aeabi_d*`
symbols (`nm -u`) / relocations against them (`llvm-objdump -r`) per probe, without and with
`-fprecision=single` (with `-fmath=host` as well: the same counts):

| Probe | double: symbols / relocations | single: symbols / relocations |
|---|---|---|
| pprec_mtof (mtof~) | 3 / 8 (6 in `pdlang_process`) | 2 / 2 |
| pprec_ftom (ftom~) | 3 / 8 (6) | 2 / 2 |
| pprec_dbtorms (dbtorms~) | 4 / 8 (6) | 2 / 2 |
| pprec_dbtopow (dbtopow~) | 4 / 8 (6) | 2 / 2 |
| pprec_rmstodb (exp~ -> rmstodb~) | 5 / 10 (8) | 2 / 2 |
| pprec_powtodb (exp~ -> powtodb~) | 5 / 10 (8) | 2 / 2 |
| pprec_tone (mtof~, ftom~ -> mtof~, osc~) | 4 / 10 (8) | 2 / 2 |

Under the flag `pdlang_process` calls no `__aeabi_d*` function; the two left (`__aeabi_ddiv`, `__aeabi_d2f`) are
`pdlang_init`'s, once per init. The calls are `expf` / `logf` (`pdlang_expf` / `pdlang_logf` with `-fmath=host`).
Evidence: the loop repo's `evidence/cycle199/w2-precflag/` (the irdiff logs, `precision_run.log`, `arm_perfn.log`,
`single_sweep.c` / `.tsv`).

Left: S3's control half (`queue_gen.rs` `pd_acoustic`, the control mtof .. rmstodb) is still double under the flag,
and so is every other site of section 5.2 (S4, S5); the leg runs the `single` spec with `fmath=host` but has no
`single` patch-level limits yet (section 6).

## 6. Unknowns

- The pedal's own render of a `-fmath=host` build has not been compared with the native map: the map compiles
  OwlProgram's kernels for x86-64 (same source and flags, no FMA); a device difference would show in section 4's
  reference (2).
- The firmware's table contents are assumed to be OwlProgram's generators' output at precision 11 / 14 (printed
  with `%u` / `%e`); the operator's numbers agree within 10% (section 3), which supports it but does not prove it.
- OwlProgram's mainline-hvcc build of a patch, the device's current maths, is not yet a reference of the leg
  (section 4.3's reference (3)), so `hvcc+fmath=host` is only compared with pdlang's own hvcc mode.
- The hvcc+fmath=host library and FM rows' pitch errors (11-64 cents where the kernels give at most 0.3) are not
  explained; those rows have no patch-level limit. Candidates not yet checked: hvcc mode's control `mtof` through
  `pdlang_powf` (fast_powf is 2^(y log2 x) with the log table, so its error grows with the exponent), `cosf` in
  hvcc mode's `vcf~` / `osc~` paths, and windows near silence where the pitch estimate is weak.
- The patch-level SER limits hold only the leg's 1 s render and plibpd's events: a frequency error drifts the
  oscillators' phase, so a longer render or other events would give a lower SER from the same kernels.
- `fprecision=single` has no patch-level limits. Its first run (`ci/run.sh inexact --spec
  libpd+fprecision=single+fmath=host`): the seven probes PASS their `host:` limits, the 16 selected library rows
  and FascinationMachine I-V are UNSET; their measures equal the `libpd+fmath=host` run's, as none of those rows
  uses a signal object S3 has moved. A spec without `fmath=host` (`libpd+fprecision=single`) reports every
  probe and FascinationMachine row LIBM-LEFT (the single build calls `expf` / `logf` directly) and selects no
  library row, since the selection reads `pdlang_*` imports.
- A row whose patch-level limit was set from a near-0 dB SER and no tonal window (FascinationMachine I at 1 s,
  FmPerc, Kick_Drum: SER -0.05 to 3.6 dB) passes almost any output: the limit records the drift, it cannot catch
  a regression on that row. Gating such a row needs a measure that holds over the render (per-window SER over the
  first windows, a spectral envelope).
