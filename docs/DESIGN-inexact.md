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
f_ref)`. The estimate is not limited by the bin width (11.7 Hz at 48 kHz) but by the samples' float32 rounding:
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
output; a whole patch takes the limits of the kernels it uses. Patch-level limits (a FascinationMachine row, where
errors pass through filters and feedback) are not set here: the first tolerance run of section 4 measures them
and the limit is set with its margin from that run, never retaken to hide a fall.

OwlProgram has kernels for exp, pow, log, log2, log10 (`fast_*`, tables) and sin, cos (CMSIS-DSP's 512-point
`arm_sin_f32` / `arm_cos_f32`, which need no table from the firmware). It has none for expm1, log1p, asin, acos,
atan, sinh, cosh, cbrt; `fast_atan2f` exists in `basicmaths.c`, but `basicmaths.h` does not map `atan2` to it, so
an OWL build of an hvcc patch calls libm's `atan2f`, and so does the map. exp2 and exp10 have kernels
(`fast_exp2f`, `fast_exp10f`) but are not imports.

## 4. The tolerance leg

The leg (section 5.4 step S1) renders each row twice with one pdlang binary, the
inexact spec and the default spec of the same mode, and judges the pair with `tolerance.py`. For `-fmath=host`
the candidate is linked with `libowl_hostmath.a` (`harness/inexact/build_owl_hostmath.sh`, native) in place of
libm for the 32 imports; the reference is the same row without the flag. Rows:

- Probes of the objects the operator measured on the pedal, one per object, under `harness/testdata/inexact/`: mtof~ and ftom~
  (through `mtof~` into `osc~`, judged in cents), dbtorms~, rmstodb~, exp~, `expr~ pow($v1, 1.5)` and
  `expr~ sin($v1)` fed by `phasor~` (the operator's probe shape), each against its `host:` / `single:` limits.
- The OWL library rows whose object imports maths: the plibpd gate rows whose patch or abstractions hold an
  importing object are 5_oscillator, Fascination_I / III / IV / V, Liches_Brew_v1, ACID_Groovebox, sawcv8stamp,
  sawcvstnoamp, Filtremolo, FmPerc, Kick_Drum, FmDroneDelay, Encrypter and Harmonic_Sweep (source scan:
  `maths_rows.txt` in the evidence; `osc~` / `cos~` read Pd's table, no import). The leg selects by the object
  itself: a row runs when its `-fmath=host` object has an undefined `pdlang_*` symbol (`nm -u`), so a value the
  static schedule computes in Rust at compile time (exact libm, never an import, where the device's build would call its kernel) does
  not count. The driven events are plibpd's.
- FascinationMachine I-V (fmpd's rows), all of which use control `mtof`.

References, in order of arrival: (1) the default build's render, native (this design); (2) the pedal's own
render of the same build (D6: the operator runs it); (3) OwlProgram's mainline-hvcc build of the patch, the
device's current maths (hvcc mode with OwlProgram's `-ffast-math` macros), compared with `hvcc+fmath=host`.
The leg reports per row the measures and the verdict; it gates once its first run has set the patch-level limits
(section 3). `-fprecision=single` uses the same leg and rows with the `single:` limits.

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

## 6. Unknowns

- The pedal's own render of a `-fmath=host` build has not been compared with the native map: the map compiles
  OwlProgram's kernels for x86-64 (same source and flags, no FMA); a device difference would show in section 4's
  reference (2).
- The firmware's table contents are assumed to be OwlProgram's generators' output at precision 11 / 14 (printed
  with `%u` / `%e`); the operator's numbers agree within 10% (section 3), which supports it but does not prove it.
- Patch-level limits are unset until the leg's first run.
