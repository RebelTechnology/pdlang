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

Magnitude spectrum (`mag_min_db`, `tolerance.mag_report`): per window of 4096 samples (hop 4096), the SER of the two
renders' BH7 magnitude spectra, `10 log10(max(sum R^2, P) / sum (R - C)^2)` with P 1e-6 of the reference's loudest
window's `sum R^2` (a near-silent window is judged against the render's level); the measure is the worst window.
The phase is dropped, so a small frequency error, which drifts an oscillator's phase over the render, keeps it
constant where the sample-wise SER falls window after window (`harness/test_inexact.py`: a tone 0.3 cents sharp
has a per-window SER of 25, 17, 13, 10 dB and a magnitude SER of 43 dB in each window), while the error still moves
it, linearly (30 times the frequency error: 29.5 dB lower; an amplitude error of 1e-3: 60 dB). Partials closer than
BH7's main lobe (8 bins) interfere by their phase difference, so a patch of beating partials holds a lower value.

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

`ci/run.sh inexact [--spec SPEC] [--rows FILE]` (`harness/inexact/leg.py`, report-only; self-test
`harness/inexact/test_leg.py` in `quick`), and `full`'s leg `inexact-gate` (`leg.py --gate` on `pdlang+fmath=host`,
`libpd+fmath=host`, `hvcc+fmath=host`, `pdlang+fprecision=single`, `libpd+fprecision=single`,
`pdlang+fprecision=single+fmath=host` and `libpd+fprecision=single+fmath=host`, leg.py's `GATED_SPECS`; section
4.3). It builds the OWL map (`build_owl_hostmath.sh` from
`PDLANG_OWLPROG_SRC`), then renders each row twice with one pdlang binary through the public driver (`pdlang -c`,
which takes the `-f` flags; the `render-emit-*` commands do not): the candidate under SPEC (default
`pdlang+fmath=host`) and the reference under the default spec of the same mode (the inexact flags dropped, any
other flag kept). With `fmath=host` the candidate is linked with `libowl_hostmath.a` ahead of libm, so its imports
are OwlProgram's kernels on the firmware-size tables. Both objects are linked with `harness/pdlang_param_shim.c`
(the ctx ABI) and run on the same event script twice: the audio run, judged by `tolerance.py` per channel, and the
print / host-send trace run, compared line by line and reported (`trace N/N exact` or the first differing line):
a trace line that carries a maths result may move, any other must not. A spec's flags are its driver options
without the dash for the inexact flags (`fmath=host` is `-fmath=host`; the leading `f` is optional, `math=host`
names the same flag) and `-f<flag>` for any other (`fast-math` is `-ffast-math`); `irdiff_mode.sh --modes` reads a
spec the same way (`harness/test_irdiff_mode.sh` checks both on the same specs). An exact spec is refused (exit 2);
a spec whose flag the driver refuses is reported `UNSUPPORTED` row by row with the driver's error. Verdicts: PASS,
FAIL, UNSET (no patch-level limit), REFUSED (the mode's default build refuses the patch), UNSUPPORTED, NO-IMPORT
(`fmath=host`: a `--rows` probe whose candidate imports nothing), LIBM-LEFT (`fmath=host`: a transcendental libm call left
in the candidate), ERROR, and under `--gate` NO-LIMIT (a library or FM row without a patch-level limit that is not
one of leg.py's `REPORT_ONLY`, so a row that newly imports a maths function cannot pass unjudged); the leg exits 1
on a FAIL, ERROR, NO-IMPORT, LIBM-LEFT or NO-LIMIT row, and refuses (exit 2, before any render) a `--json` or
`--write-patch-limits` path it cannot write (a container run cannot write outside its mounts). A spec without
`fmath=host` (`libpd+fprecision=single`) calls the float libm functions by design: it has neither NO-IMPORT nor
LIBM-LEFT, and selects the library rows by their libm calls (section 4.1). About 30-40 s per spec warm (debug
pdlang, 8 jobs); the gate's seven specs about 4 min.

Not the device's map (the leg's header line says so; work dir `<spec>+<perturbation>`): `--owl-tables fallback`
(OwlProgram's fallback tables from start-up), `--err-scale K` (every import with a kernel returns `libm + K (kernel -
libm)` at its own width) and `--libm NAME,...` (those imports call libm). The first two are the negative control of
section 4.3, the third a diagnosis (section 4.4). They link a generated C file ahead of `libowl_hostmath.a`
(`--allow-multiple-definition`: its definitions win).

### 4.1 Rows

- Probes: compliance-suite rows under every gated spec, not the leg's (`tests/patches/inexact/`,
  `tests/cases/inexact.mk`; written by `harness/mkprobe.py`), each object fed by `phasor~` (the operator's shape), two
  channels each, checked against the kernel's `host:` limits (`single:` under `fprecision=single`, both when a spec
  has both flags). `pinx_mtof`: a slow sweep MIDI 48..72 through mtof~ into osc~, held to cents only (the tone's
  phase drifts by its pitch error, so a sample-wise bound on it would grow without limit), and mtof~ over MIDI
  0..127 scaled by 2^-14, held to the relative error; `pinx_ftom`: 200..400 Hz through ftom~ and mtof~ into osc~
  (cents, ftom~'s and mtof~'s limits) and ftom~ over 8.18 Hz..12.5 kHz (absolute error in MIDI); `pinx_dbtorms`
  0..120 / 0..60 dB, `pinx_rmstodb` 1e-5..10 / ..0.01, `pinx_exp` [-10, 10] / [-10, 0], `pinx_pow`
  `expr~ pow($v1, 1.5)` over [1e-6, 1] / [1e-6, 1e-3], `pinx_sin` `expr~ sin($v1)` over [-pi, pi] / [0, pi / 2], each
  output held to all its kernel's measures. They have no host events; the suite renders 48128 frames, the first
  48128 of the leg's 94 x 512, so the measures are the leg's. Each probe's libpd, pdlang and hvcc rows derive
  `<row>-fsingle` (`fprecision=single`), `<row>-fmathowl` (`fmath=host`, linked with the OWL map, `OWL_HOSTMATH`;
  also `nolibm`: no libm call left, an import per maths call) and `<row>-fsingleowl` (both flags) in the modes the
  gate runs those specs, each judged by `tests/checks/tol` against the row's default build with these limits written
  in the row file (`tests/README.md` "Inexact builds"). The leg runs the rows below; `--rows FILE` judges any probe
  (`kind` `probe`, its kernels' limits) by hand, as for the `harness/testdata/precision*/` probes.
- The OWL library: the plibpd gate rows (`harness/plib/gate-patches.txt`) whose candidate object has an undefined
  `pdlang_*` symbol other than the host hooks (`nm -u`; under a spec without `fmath=host`, a transcendental libm
  call), with plibpd's driven events and audio input. The selection
  is by the object, never a list: a value the static schedule computes at compile time (exact, in Rust) is no
  import, while the device's build would call its kernel. In pdlang and libpd mode it selects 16 rows (pdlang
  669738c2): the 15 of the source scan (5_oscillator, Fascination_I / III / IV / V, Liches_Brew_v1, ACID_Groovebox,
  sawcv8stamp, sawcvstnoamp, Filtremolo, FmPerc, Kick_Drum, FmDroneDelay, Encrypter, Harmonic_Sweep) and quadsine
  (`exp`, `expf`); Jet_Engine, which imported `cosf` with no maths box in its source, imports nothing there now (its
  lines stay; the precision specs select it). hvcc mode adds Jet_Engine and grstlzr (`cosf`, 18 rows). The other 36
  (34) gate rows import nothing.
  Under `fprecision=single` (a pd mode) a row also runs when its candidate object differs from the object of the
  same spec without the flag (`leg.py` `selected_by()`, byte for byte: the driver's output depends only on the patch
  and the flags), so a row the flag moves through a kernel without a maths call is judged too (vd~, tabosc4~,
  control `line`, ...): 13 more rows in libpd mode (29), 10 in pdlang mode (26), Jet_Engine among them (section 4.3).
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

`harness/testdata/inexact/patch-limits.tsv`, one line per `<spec>/<row>` (`limits.tsv`'s format), for the three
`-fmath=host` specs (the `-fprecision=single` specs' at the end of this section), from `leg.py --write-patch-limits` at pdlang 2360e7bf (propose(): twice each measured error, so SER
and `mag_min_db` less 6.02 dB rounded down, 200 dB for identical renders; the loud bands' difference and the cents
over tonal windows doubled, two digits up). pdlang and libpd `+fmath=host` are equal row for row; their SER,
spectrum and cents limits are the first run's (pdlang 2adced49), which this run reproduces.

What the limits measure. In most rows the import's error sets a frequency (control mtof into `osc~` / `phasor~` /
`fm~`, `pow~` as a pitch CV; in hvcc mode also vcf~'s centre, section 4.4), so the candidate's oscillators drift in
phase and the sample-wise SER falls window after window (FmPerc 19, 13, 8, 4 ... dB per 4096 samples), down to a
near-0 dB whole-render SER (FascinationMachine I, FmPerc, Kick_Drum) that almost any output passes. The phase-free
measures hold over the render: the magnitude-spectrum SER (section 2; FmPerc 20-44 dB per window, no trend), the cents where a window is tonal (FmPerc, Kick_Drum, FmDroneDelay 0.29-0.30 cents, the mtof~ kernel's
0.303; Fascination_III's 0.88 cents are an `fm~` sideband's, the carrier's error plus a multiple of the
modulator's) and the loud bands' level difference. They are what a regression breaks; the SER limits stay, as a
bound for this render length and these events only.

The negative control (the loop repo's `evidence/cycle200/`, w3-tolgate: `negctl1_<spec>_<perturbation>.log`, and
`README.md` for the rest of 4.3 and 4.4): the leg on the committed limits with the
fallback tables (`--owl-tables fallback`: exp / pow / log errors about 30 times the firmware tables', section 3)
and with every kernel's error times 10 (`--err-scale 10`). Every library and FM row of the three specs FAILs at
least one of the two on a phase-free measure, magnitude SER, cents or loud bands (e.g. pdlang+fmath=host
Fascination_I: magnitude SER 27.6 dB, 1.8 with the fallback tables, 8.3 x10; FmPerc 20.2 / 7.1 / 8.2 dB and 0.29 /
9.4 / 2.9 cents; FascinationMachine I's loud bands 0.84 / 5.1 / 3.4 dB against its 1.7 dB limit), except where the
import's result does not reach the output: Jet_Engine and ACID_Groovebox in the pd modes and FascinationMachine II in
hvcc mode render identically under every map (their limits ask for identical renders, so an import that starts to
reach the output fails them). The rows whose import is only sin / cos (CMSIS-DSP's table, which no table set
changes) pass the fallback run and FAIL x10: Encrypter (the pd modes' table imports do not reach its output; its
first window differs by its sin / cos), and in hvcc mode Fascination_V, grstlzr, Jet_Engine, ACID_Groovebox,
Encrypter and FascinationMachine V (vcf~'s cos~).

Report-only, no line (leg.py's `REPORT_ONLY`): Liches_Brew_v1 in every spec, whose output diverges from the
reference within 0.3 s under any map and whose measures neither control moves (magnitude SER -0.7 dB firmware,
-0.6 fallback, -0.7 x10), and hvcc+fmath=host Harmonic_Sweep (two vcf~), whose first three windows already differ
in their spectrum with the device's map (magnitude SER 3 dB) and which passes x10. Under `--gate` any other row
without a line is NO-LIMIT.

quadsine has a line in all seven specs (from the leg's run at pdlang 669738c2), and a magnitude SER lower than its
error suggests. Its right channel is four `osc~` at control `mtof` of 32, 64, 96 and 128 (52, 330, 2093 and 13290 Hz,
rotated every 256 ms by its events), its left one adds a chorus and `mmp_delaywavey`, a feedback delay with a gain of
10 whose delay time is control `exp` of a ramp. The four tones are far apart, so they do not beat, but they leave no
tonal window (`cents=-(0/11)`): its phase-free measures are the magnitude SER and the loud bands. The frequencies,
printed from a copy of the patch under each `+fmath=host` spec (reference / candidate; the pd modes' `mtof` imports
`exp`, the delay time `expf`; hvcc mode imports `expf` and `powf`): 51.9131 /
51.916 Hz (+0.097 cents), 329.628 / 329.609 (-0.100), 2093 / 2093.36 (+0.298), 13289.8 / 13290.5 (+0.091; hvcc
mode's reference 13289.7, +0.104), all within the mtof kernel's 0.303 cents. The magnitude SER follows the shift in
Hz against the window's bins (11.7 Hz at 4096 samples), not the cents: 0.36 Hz at 2093 Hz and 0.7 Hz at 13290 Hz.
Four cosines at the printed frequencies alone measure 35.6 dB (hvcc mode 34.7) against the right channel's 35.1;
with `--libm exp` the right channel renders identically. The left channel's worst window (21.4 dB, samples
8192-12287) is the delay time's `expf` error (1.8e-4 relative) while the delay sweeps from 22 to 250 ms; with
`--libm expf` it is 23.4 dB, with `--libm exp` 29.9. Limits: magnitude SER 15 dB (hvcc mode 19), loud bands 2.4 dB
(2.2), SER -6 dB; both controls FAIL every `+fmath=host` spec on the magnitude SER and the loud bands (pdlang mode:
fallback tables 4.91 / 6.13 dB and 10.4 dB, x10 10.3 / 15.5 dB and 3.53 dB; hvcc mode 5.07 / 2.58 and 10.6 / 15.5
dB). The single-only specs' line (SER 49, magnitude SER 76) holds the binary32 change (56.5 / 82.6 dB measured).
Evidence: `.10km/evidence/cycle301-worker3-wk1x6ihn/` (`diag/` the frequencies, `limits/` the proposing and
control runs).

Fascination_II and TralfamadorianDelay (gate rows of `harness/plib/gate-patches.txt`) have a line in all seven specs,
from `leg.py --write-patch-limits` at pdlang 9f4b25a5 by the same rule. Their measures and the negative control
(worst channel; magnitude SER / loud bands / cents, measured, then fallback tables, then x10):

- pdlang, libpd and both `+fprecision=single+fmath=host` specs (equal row for row; imports `exp` or `expf`, and
  `powf`): Fascination_II magnitude SER 32.2 / 3.28 / 10.9 dB against a 26 dB limit, loud bands 0.137 / 1.27 / 1.93
  dB against 0.28, cents 2.11 / 278 / 10.5 against 4.3; TralfamadorianDelay magnitude SER 57.1 / 27.0 / 37.1 dB
  against 51, loud bands 0.0033 / 0.106 / 0.033 dB against 0.0067, cents 0.00035 / 0.0107 / 0.0034 against
  0.0007. Both FAIL both controls on all three phase-free measures.
- hvcc+fmath=host (`powf`): TralfamadorianDelay magnitude SER 54.4 / 14.7 / 34.4 dB against 48, loud bands 0.004 /
  0.385 / 0.04 dB against 0.008: FAILs both. Fascination_II's `powf` moves only the last 320 frames of the render
  (from frame 47808, 0.996 s, both channels), after the last 4096-sample window (45056), so its magnitude SER is inf
  and its loud bands 0 under every map, and the controls FAIL its SER alone (38.9 / 5.6 / 18.4 dB against 32). Its
  line keeps the magnitude SER at 200 dB and the loud bands at 0.001 dB: identical spectra in every window, so an
  import whose result starts to reach the output earlier fails a phase-free measure.
- `pdlang+fprecision=single`, `libpd+fprecision=single`: no import; Fascination_II's binary32 change measures SER 105
  dB and magnitude SER 105 (limits 98 / 99), TralfamadorianDelay renders identically (libpd mode: one sample differs
  by 2.4e-35, SER 714 dB; limits 200). Both pass both controls, as every row without an import does.

TralfamadorianDelay's trace differs from the reference's under every `+fmath=host` spec (a host send of a pow / exp
result, `CV_OUT_2`, at its fourth line): the leg reports a trace difference and never judges it (section 4).
Evidence: `.10km/evidence/cycle311-worker3-ci93p788/` (`limits/` the proposing runs, `negctl/` the control runs,
`hvcc_fascII_firstdiff.txt` the frames hvcc mode's import moves, `inexact-gate.log` the gate).

`-fprecision=single`. The four pd-mode specs, `pdlang+fprecision=single`, `libpd+fprecision=single` and both with
`+fmath=host`, have lines of their own, by the same rule, from `leg.py --write-patch-limits` at pdlang c43594a3
(the leg's selection of section 4.1; 30 lines per pdlang-mode spec, 33 per libpd-mode spec, less the
REPORT_ONLY row), and `leg.py --gate` passes each. The probes are held to the `single:` limits (and `host:` with
`+fmath=host`), and pass; they are the suite's `-fsingle` and `-fsingleowl` rows (section 4.1).

- Without `+fmath=host` the reference differs from the candidate by the precision alone, so a line is twice the
  binary32 change's own error on that row: worst-channel SER 39.5 (5_oscillator) to 154 dB, magnitude SER and
  cents alike (Fascination_I 0.0003 cents, limit 0.00063), and SER 200 where the two renders are identical (13 rows
  in pdlang mode, 12 in libpd mode, Liches_Brew_v1 among them, which the single-only specs therefore gate). There is
  no perturbation option for the precision; what these limits catch is a binary32 kernel that moves a row by more
  than about twice its present error (6 dB of SER or magnitude SER, twice the cents or the loud bands' difference),
  or any change at all on an identical row: a new site moved to float, a kernel's operation order changed, a
  double left where Pd's float build has a float, or one taken away.
- With `+fmath=host` a row that imports a maths function measures what the same row measures under `+fmath=host`
  alone (the lines are equal but for a last-digit rounding, FascinationMachineV's cents 0.002 against 0.0021), save
  Jet_Engine and ACID_Groovebox, whose imports do not reach the output and whose renders the precision moves (SER
  101 / 127 dB instead of identical). Liches_Brew_v1 diverges as under `+fmath=host` (magnitude SER -0.7 dB) and is
  REPORT_ONLY there. The negative control (`--owl-tables fallback`, `--err-scale 10`, on the committed lines) FAILs
  every row whose import reaches the output on at least one of the two, on a phase-free measure as above (e.g.
  pdlang+fprecision=single+fmath=host FmPerc: cents 9.37 / 2.93 against 0.59; Fascination_I: cents 3.12 / 0.97
  against 0.2); Encrypter passes the fallback run and FAILs x10 (its import is sin / cos, as above). The rows that
  pass both are those the map cannot reach: Jet_Engine and ACID_Groovebox (as above), and every row selected by the
  precision alone, which has no import (pdlang mode: _Lich_Dual_sample_and_hold, grstlzr, addi_seq,
  _Lich_tuplet_trigger_sequencer, Lich_DMTF, messydelay, Cloud_Delay, _LICH_Margot_Chorus, FlynnsFrontier; libpd
  mode also Flanjoe, PD_Phaser and Granular_Delay); their lines hold the precision change, as without
  `+fmath=host`.

Evidence: the loop repo's `evidence/cycle201/` (w1-precgate: `first/` the proposing run, `negctl/` the control and
`negtab.txt` its per-row table, `gate/` the seven specs under `--gate`, `objdiff.log` the objects the flag moves).

References, in order of arrival: (1) the default build's render, native (this leg); (2) the pedal's own render of
the same build (D6: the operator runs it); (3) OwlProgram's mainline-hvcc build of the patch, the device's current
maths (hvcc mode with OwlProgram's `-ffast-math` macros), compared with `hvcc+fmath=host`.

### 4.4 hvcc mode's vcf~ under `-fmath=host`

hvcc+fmath=host's library and FM rows had pitch errors of 11-64 cents (Fascination_V, FascinationMachine V,
Filtremolo), where the kernels give at most 0.3. Each import mapped to libm in turn (`leg.py --libm`; the evidence's
`dod2_libm-powf.log`, `dod2_libm-cosf.log`): with `powf` exact, Fascination_V and FascinationMachine V keep their
11.3-14.2 cents and Filtremolo drops from 64 to 3 cents; with `cosf` exact, Fascination_V and FascinationMachine V
fall to 0.0002-0.0009 cents (SER 92-99 dB) and grstlzr, Jet_Engine, ACID_Groovebox and Encrypter render
identically. So control `mtof` through `pdlang_powf` explains most of Filtremolo's error and none of the 11-cent
rows, and `cosf` explains the rest; windows near silence are ruled out by the probe below.

The `cosf` is hvcc's `vcf~.pd` (hvcc mode keeps hvcc's graph, C3): the pole's cosine comes from `cos~` of the centre
and its sine from `sqrt~(1 - cos^2)`, so an absolute cosine error `dc` moves the pole angle `w` (radians per
sample) by `dc / sin w`, a relative error `dc / (w sin w)`: about `1731 dc / w^2` cents. arm_cos_f32 (CMSIS-DSP's
512-point table with linear interpolation) errs by up to 1.9e-5, so the resonance moves by 46 cents at 100 Hz,
13.4 at 300 Hz, 0.84 at 1200 Hz (the map's cosine at each centre through the pole formula, `vcf_predict.c`); a
unit step ringing vcf~ at q 1000 under hvcc+fmath=host measures 13.4 and 0.845 cents (`dod2_vcf/`). An OWL build
of an hvcc patch calls arm_cos_f32 there too, so this is the device's error, not pdlang's: the hvcc rows take patch
limits from their run like the others (Fascination_V 29 cents, Filtremolo 130, FascinationMachine V 23). The pd
modes' vcf~ reads Pd's cosine table and imports nothing.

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
| Control-rate and init maths | `queue_gen.rs` `pl_value` / `pl_diff` / `pl_since` (control `line`'s value), `tab4` (control tabread4), `cell_range` / `cell_quant` (`array` range / quantile), `pd_acoustic` (control mtof .. rmstodb); `kernels.rs` `pd_vcf_qcoefs_direct` (vcf~'s per-block q coefficients); `eval.rs` `pd_hip_coef` (hip~'s coefficient per frequency message); `tabsig.rs` `tabosc_apply` (a tabosc4~ phase message); `delay.rs` `pd_head_ir`, `build.rs` `bgm_vd_tables` (vd~ ring constants; their `x_sr` keeps Pd's double product, Pd's float build's value, once per init: section 5.4's S4); `queue_init.rs` `build_pd_env_init`, `libm_call_f64` (env~'s window: double `cos`), `build_pd_env_kernel` (env~'s output, `powtodb` in double, once per period) | binary32 for the value maths (the result of a line, an mtof, a coefficient); integer and index arithmetic unchanged |
| Time, the ABI and compile-time values | `queue_init.rs` `qt_ty` / `qt_none` / `qt_zero`, `build_queue_init` (libpd mode's f64 Pd logical time in the queue; pdlang mode's sample clock is an i64), `build_queue_push`, `build_pd_thr_kernel` (threshold~'s ms per tick); `abi.rs` `emit_static_dispatch` (the static schedule's dispatch times), `emit_ctx_process` (`pdlang_send`'s `double delay_ms`); `rt.rs` `alloc_f64` / `load_f64` (pd-mode f64 ctx cells), `pd_print_ts_ir`, `pd_sclock_tick_ir`, `pd_tick_of_ir`, `emit` / `build_ctl_rt` (schedule times and sr constants); `queue_gen.rs` `stmts` (`timer`'s elapsed time); hvcc mode's `ld_sr` / `ms_samples` / `rt.rs` `ms2samples_ir` / `un` (hvcc's own arithmetic); `build.rs` `build_graph_module_inner` (the f64 type handle); `crates/pdlang-control/src/control/queue_libs.rs` (one f64: an abstraction argument parsed at compile time; the control crate's Pd arithmetic runs in Rust at compile time, never in the object) | unchanged: when a message happens is not maths precision (libpd mode keeps Pd's double logical time, pdlang mode its sample clock), the ctx ABI is the host interface (`docs/STATE-ABI.md`), and a compile-time value is computed once in Rust |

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

Status. S2 is done: the driver parses `-fprecision=` (last one wins) and refuses as 5.1 says;
`pdlang_front::pdparse::Precision` rides on the patch as `compat` does, and
`compile::build` lowers under it (`compile::lowering_precision`, `Single` only in a pd mode), so the lowering's
entry points keep their signature. The default build's IR is unchanged (`irdiff_mode.sh` hvcc, libpd and pdlang
vs the parent: 0 of 6894 comparisons differ each), and hvcc mode's IR with `-fprecision=single` is the
default's. `irdiff_mode.sh` and the leg read a spec alike (section 4): `pdlang+fprecision=single` and
`pdlang+precision=single` name the same build.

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

S3's control half and S5 are done. Under the flag the pd modes compute in binary32: control mtof .. rmstodb
(`queue_gen.rs` `pd_acoustic`: the signal objects' `pd_acoustic_single_f32`, x_acoustics.c's forms being
d_math.c's); control `exp`'s overflow test (`(double) f > MAXLOG` as a float compare against the largest float at
or below MAXLOG: the same result for every input); control `line`'s value (`((t - s) * (float) inv) * (float) d +
s`, the time difference and the per-unit `inv` staying the clock's and rounded to float at their use); control
`tabread4`'s tail; `array sum` and `array quantile` (the same lanes and order, in float); `array random`'s draw
(`(float) x_state * 2^-32f`, the double draw's value: a power-of-two scaling commutes with the rounding); env~'s
window (`queue_init.rs`: `(1 - cosf((float) i * (6.28318f * r))) * r`, `r = 1.0f / npoints`) and dB output
(powtodb~'s single kernel); and the `(double)` functions of control `expr`, `expr~` and `fexpr~` (`sigexpr.rs`
`call_vals_single`: the float libm function of `(float) x`, `min` / `max` with a float operand compared in float).
Left double, each section 5.2's third kind: threshold~'s ms per tick, control `line`'s times (`pl_since`, the done
test, the re-arm), `timer`, delay and pipe times, `random`'s range product (its result is an integer, `(int)(range
* state * 2^-32)`, which float would move), an osc~ / phasor~ frequency message's phase step (index arithmetic),
expr's `abs` / `min` / `max` of two longs (integer results), hvcc mode's own double arithmetic, and every
compile-time value. `lower/queue_gen/precision_tests.rs`: each moved kernel's JIT equals its binary32 formula bit
for bit at its branch edges and on a ramp in both pd modes (and the double build its double formula, so a model's
inputs, times, table contents and window order, are the build's), the IR has none of the moved double operations
(with `-fmath=host` the float imports `pdlang_expf` / `pdlang_logf` / `pdlang_cosf` / `pdlang_powf`), hvcc mode's
IR is unchanged by the flag.

The new kernels' worst single errors by `kernel_err.c`'s method (2^22 inputs; `ctl_kernel_err.c` in the evidence)
and their limits (`single:<kernel>` in `harness/inexact/limits.tsv`, about twice each): `line` (|s|, |t| <= 1000,
segments of 1 .. 10000 ms) relative 1.57e-4 with tolerance.py's 1e-3 floor, 3.3e-7 of the peak absolute (limits
3.2e-4, 6.6e-4 at a peak of 1000); `tabread4` (a table within [-1, 1]) 1.6e-7 (3.2e-7); `array sum` (at most 64
points within [-1, 1]) 3.95e-6 (8e-6); `array quantile` one index, at 9 of 2^22 draws (1); env~ (1024 / 512 and
256 / 128 windows, constant and sinusoidal inputs) 1.15e-5 dB (2.3e-5). The probes (`harness/testdata/precision-ctl/`,
13: the six control acoustic objects judged by their signal objects' rows, `line`, `tabread4`, `array sum`,
`array quantile`, env~, control `expr` and `expr~` `pow` judged by `single:pow`) pass in both pd modes, with and
without `-fmath=host`. `irdiff_mode.sh --modes pdlang,pdlang+precision=single` (default rows) differs on 107 rows
(214 comparisons, driver and thumbv7em), and `libpd,libpd+precision=single` on the same 107, each holding a moved
object (`--tag`: 102 in the row's own file, the five FascinationMachine rows in an abstraction; the signal half
alone: 18).

thumbv7em (`--target=thumbv7em-none-eabihf -O2`): undefined `__aeabi_d*` symbols / relocations per probe, without
and with `-fprecision=single` (with `-fmath=host` as well: the same counts), and in brackets the relocations in the
queue's dispatch (`pdlang_q_p0`, where the control objects run; for `line` and `expr~` in `pdlang_process`, for
env~ in `pdlang_init` + `pdlang_process`):

| Probe | libpd double | libpd single | pdlang double | pdlang single |
|---|---|---|---|---|
| ppreccl_mtof, _ftom, _dbtorms, _dbtopow | 5 / 20 (8) | 5 / 14 (2) | 7-8 / 18 (6) | 7 / 12 (0) |
| ppreccl_rmstodb, _powtodb | 6 / 22 (10) | 5 / 14 (2) | 8 / 20 (8) | 7 / 12 (0) |
| ppreccl_line | 8 / 117 (105) | 8 / 93 (81) | 10 / 67 (54) | 9 / 33 (20) |
| ppreccl_tabread4 | 6 / 28 (16) | 5 / 14 (2) | 8 / 26 (14) | 7 / 12 (0) |
| ppreccl_arrsum | 5 / 37 (25) | 5 / 14 (2) | 8 / 35 (23) | 7 / 12 (0) |
| ppreccl_arrquant | 6 / 34 (22) | 5 / 14 (2) | 9 / 32 (20) | 7 / 12 (0) |
| ppreccl_env | 8 / 59 (38 + 11) | 6 / 17 (4 + 3) | 9 / 57 (48 + 8) | 8 / 15 (14 + 0) |
| ppreccl_expr | 5 / 16 (4) | 5 / 14 (2) | 7 / 14 (2) | 7 / 12 (0) |
| ppreccl_sigexpr | 2 / 8 (6) | 2 / 2 (0) | 2 / 8 (6) | 2 / 2 (0) |

What is left under the flag is time: in pdlang mode `pdlang_init`'s 12 (the sample rate's clock constants) and
the host message input's one (its queueing, measured in ABI 1's `pdlang_send_message`, now `pdlang_q_push`); in libpd mode as well the queue's insert at a double Pd time (`pdlang_q_ins`, 7), the
metro's re-arm (`pdlang_q_p0`, 2) and `pdlang_process`'s tick clock (3); `line`'s 20 / 81 are its times (`pl_since`
per tick, the done test, the re-arm's rounding up, the two conversions to float). Evidence: the loop repo's
`evidence/cycle200/w1-precctl/` (`precision_ctl_run.log`, `ctl_kernel_err.c` / `.tsv`, the irdiff logs).

S4 is done. Under the flag, in both pd modes: `vd~` / `delread4~` take the binary32 interpolation (`PdVd::float`,
`vd-float`'s kernel) in libpd mode too, and Pd's `x_sr = s_sr * 0.001` of `vd~` and `delread~` (`delay.rs`
`pd_srms_ir`, from `pd_head_ir` and `build.rs` `bgm_vd_tables`) keeps its value, `(float)((double) sr * 0.001)`,
what Pd built with 32-bit floats computes (0.001 is a double literal: 48 at 48 kHz, where the float product
`sr * 0.001f` is 48.0000038). Both callers emit it on the init side (`pdlang_init`, or `pdlang_render`'s prologue),
once per init, so its double product is section 5.2's third kind and `pdlang_process` only loads the float
(`srms_is_pds_float_build_value`: every integer rate 1 ..= 768000 in both precisions; `srms_double_is_init_only`:
the IR's only double values of vd~ / delread~ under the flag are the product's, in `pdlang_init`); `tabread4~`
with an onset sums `in + onset` in float (`tabsig_sample_len`); `tabosc4~` keeps `x_phase` and `dphase` as floats,
`dphase` in table points split by a floor and renormalised at each tick end by its whole turns (`tabosc_sample_single`),
and a phase message stores the float (`tabosc_apply`); `vcf~`'s ampcorrect is `2.0f - 2.0f / (q + 2.0f)`
(`pd_vcf_qcoefs_direct`); `hip~`'s coefficient is `1.0f - (f * (float)(2 * 3.14159)) / sr` (`eval.rs` `pd_hip_coef`).
`vcf~`'s table index needs no change: the emitted tabfudge (`pd_vcf_tabfudge_split`) is integer and float only, and
`pd_vcf_tabfudge_f64` (section 5.2's table) is a test-only model. The JIT equals a Rust f32 model of each moved kernel
bit for bit, the moved kernels' IR holds no double value (but `x_sr`'s product), hvcc mode's IR is the same with
the flag and without (`lower/delay/precision_tests.rs`). The default build's IR is unchanged (`irdiff_mode.sh` hvcc,
libpd and pdlang vs the parent: 0 of 6926 comparisons differ each; for the `x_sr` change, release builds, default
rows, libpd and pdlang mode vs master 3e309732: 0 of 6962 each). `irdiff_mode.sh --modes pdlang,pdlang+precision=single` (default
rows) differs on 129 rows (258 comparisons, driver and thumbv7em), and `--modes libpd,libpd+precision=single` on the
same 129: S3's signal half's 18 and 111 that hold an S4 object (106 in the row's file, 5 FascinationMachine rows in
an abstraction); every one holds a moved object (`--tag`). With S3's control half and S5 also built, the number of
moved rows is not measured on the merged tree.

The probes (`harness/testdata/precision-dsp/`, one per kernel, a `.spec` beside each) pass their `single:` limits in
both pd modes, with and without `-fmath=host` (the same renders: these kernels import nothing). The kernels' errors
by `kernel_err.c`'s method over each probe's domain (2^22 inputs; a phase by simulating one second of it), against the
default build's:

| Kernel (probe domain) | kernel's worst error | probe (both pd modes) | limit |
|---|---|---|---|
| tabread4~ (findex 8000..8100; onset 30..8030, a 256-point cosine table) | 5.99e-6 abs (the float index's ulp, 2^-10 at 8000) | 5.57e-6 / 5.99e-6 abs | max_abs 1.2e-5 |
| tabosc4~ (2048 points, 48 kHz) | per step 0.035 cents at 110 Hz, 0.0060 at 441.3 (up to `sr 2^-24 / f` relative; 0.080 at 55 Hz); over a second 0.0076 / 0.0040 cents | 0.0079 / 0.0042 cents | max_cents 0.071 |
| vd~ (441.3 Hz cosine, 10..50 ms) | 5.96e-8 abs, the binary32 interpolation (`x_sr` is Pd's) | libpd 1.19e-7 abs, SER 162.0 dB (the right channel sums two readers); pdlang identical | SER 155 dB, max_abs 2.4e-7 |
| vcf~ (q 0.01..100) | ampcorrect relative 1.19e-7, so an output SER of 138.5 dB | SER 140.9 / 142.6 dB | SER 132 dB |
| hip~ (0..20 kHz at 48 kHz) | coefficient 1.08e-7 abs | SER 144.6 dB (cutoff steps 5..7845 Hz), 127.9 dB (88 Hz) | SER 121 dB, max_abs 3.8e-6 |

The limits are about twice the kernel's worst error where it bounds the probe's output measure (`tabread4~`'s abs,
`tabosc4~`'s cents at the slowest probe tone, `vcf~`'s SER); `vd~`'s and `hip~`'s output errors depend on the input
(a delay error times the input's slope; a coefficient error through the filter's recursion), so theirs are twice the
probe's measurement (SER less 6.02 dB). A `tabosc4~` tone below about 100 Hz has no clear fundamental in
tolerance.py's 4096-sample pitch window (55 Hz measures 0.0086 cents with `--pitch-win 16384`). pdlang mode's `vd~`
is binary32 already (`vd-float`) and its `x_sr` is Pd's, so the flag leaves pprecds_vd's render in pdlang mode
identical. (`x_sr` as the float product `sr * 0.001f` moved `vd~` in both modes at 48 kHz: the kernel by 1.41e-5
abs, the probe by 3.07e-5, SER 106 dB, against limits of SER 100 dB, max_abs 6.2e-5.)

thumbv7em, undefined `__aeabi_d*` symbols / relocations against them (all; in `pdlang_process`, `pdlang_init`), without
and with `-fprecision=single` (with `-fmath=host` as well: the same counts):

| Probe | libpd: double | libpd: single | pdlang: double | pdlang: single |
|---|---|---|---|---|
| pprecds_tr4 (tabread4~ with an onset) | 8 / 19 (15, 4) | 5 / 7 (3, 4) | 11 / 26 (12, 14) | 8 / 14 (0, 14) |
| pprecds_tabosc (tabosc4~) | 6 / 37 (33, 4) | 5 / 7 (3, 4) | 9 / 44 (30, 14) | 8 / 14 (0, 14) |
| pprecds_vd (vd~, delread4~, delread~) | 5 / 19 (14, 5) | 3 / 5 (0, 5) | 3 / 5 (0, 5) | 3 / 5 (0, 5) |
| pprecds_vcf (vcf~, q messages) | 7 / 20 (7, 4) | 6 / 16 (3, 4) | 9 / 18 (4, 14) | 8 / 14 (0, 14) |
| pprecds_hip (hip~, cutoff messages) | 6 / 21 (7, 5) | 5 / 14 (3, 2) | 9 / 19 (4, 15) | 7 / 12 (0, 12) |

Under the flag pdlang mode's `pdlang_process` calls no `__aeabi_d*` function. What is left is time and the ABI
(section 5.2's third kind): libpd mode's double logical time (3 relocations per tick in `pdlang_process`, and the
queue's `pdlang_q_ins` / `pdlang_q_p0` in a probe with messages), `pdlang_init`'s double sample rate, and pdlang mode's
sample clock at init. Not in section 5.2's table and left double: `lop~`'s `x_conversion = (2 * 3.14159) / sr`
(`eval.rs` `pd_lop_conv`, once per init); nor is `x_sr`'s product (pprecds_vd's `__aeabi_dmul` and two
relocations in `pdlang_init`, the default build's). Evidence: the loop repo's `evidence/cycle200/w2-precdsp/`
(`precision_dsp_run.sh` / `.log`, `dsp_kernel_err.c` / `.tsv`, the irdiff logs) and, for `x_sr` and the vd~ row,
`evidence/cycle201/` (w1-precgate: the same files re-run, `irdiff_libpd.log`, `irdiff_pdlang.log`).

S6 is done (on project master 3e309732, where vd~ / delread~'s `x_sr` was still the float product; the double
product in `pdlang_init` above adds at most `pdlang_init` relocations to the rows with a vd~ / delread~):
`harness/aeabi_census.py` builds the sweep corpus, the plibpd gate patches, FascinationMachine I-V and the 15
device-kit probes (275 rows) in libpd and pdlang mode, default, `+fprecision=single` and
`+fprecision=single+fmath=host`, and counts each object's soft-double relocations (every `__aeabi_d*` and the
conversions to double, `__aeabi_f2d` included, which the S3-S5 tables above leave out) per function, Pd object (by
the IR's value names) and rate. Under the flag no row calls a soft-double helper per sample in either mode (default:
vd~ in libpd mode, 546 sites in 27 rows; mtof~ .. powtodb~, 167 in 18). Per block only libpd mode's double logical
time is left (the queue's tick time, `queue_init.rs` `emit_queue_delivery_pd`, and the static schedule's, `abi.rs`
`emit_static_dispatch`: section 5.2's third kind). Everything else left is per message or per init: control `line`'s
times, `random`'s range, delay and pipe times, the queue's insert and the host message input's queueing (`pdlang_q_push`; the third kind),
`line~`'s `(float) sr` per message and osc~ / phasor~'s `1. / sr` per frequency message (both a value fixed at init,
recomputed). The tables, the attribution method and the pedal re-measure list are in `docs/OWL-PROFILING.md`
section 9; evidence: the loop repo's `evidence/cycle201/w4-aeabi/`.

The tolerance leg gates the four pd-mode `fprecision=single` specs (section 4.3). Left: the pedal's own numbers for
the flag (`docs/OWL-PROFILING.md` 9.4).

## 6. Unknowns

- The pedal's own render of a `-fmath=host` build has not been compared with the native map: the map compiles
  OwlProgram's kernels for x86-64 (same source and flags, no FMA); a device difference would show in section 4's
  reference (2).
- The firmware's table contents are assumed to be OwlProgram's generators' output at precision 11 / 14 (printed
  with `%u` / `%e`); the operator's numbers agree within 10% (section 3), which supports it but does not prove it.
- OwlProgram's mainline-hvcc build of a patch, the device's current maths, is not yet a reference of the leg
  (section 4.3's reference (3)), so `hvcc+fmath=host` is only compared with pdlang's own hvcc mode.
- The patch-level limits hold the leg's 1 s render and plibpd's events. The SER limits would fall on a longer
  render (a frequency error drifts the oscillators' phase); the phase-free ones (magnitude SER, cents, loud bands)
  should not, but no longer render has measured them.
- The negative control shows each gated row's limits break under a 10-30 times larger kernel error; how small a
  regression they catch is not measured per row (the magnitude SER moves linearly with a frequency error, so a
  limit 6 dB under the measured value catches about twice the error).
- Liches_Brew_v1 (every `fmath=host` spec) and hvcc+fmath=host Harmonic_Sweep stay report-only: their output
  differs from the reference within a few windows under the device's map, and neither control moves their measures
  (section 4.3). A measure for such a row (a per-window bound over the first windows only, or the trace of the
  decision that flips) is not built.
- The `fprecision=single` specs have no perturbation option for the precision: how small a binary32 regression
  their limits catch is argued (twice the present error, section 4.3), not measured by a control.
- The `inexact-gate` leg skips every spec without `PDLANG_OWLPROG_SRC`, the two single-only specs too, which need
  no OWL map.
