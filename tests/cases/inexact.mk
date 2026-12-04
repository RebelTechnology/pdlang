# The inexact build flags' probes (docs/DESIGN-inexact.md section 4): one patch per maths object the operator
# measured on the pedal, two channels to dac~ each, no host events. pinx_mtof: a slow phasor~ sweep MIDI 48..72
# through mtof~ into osc~ (left, judged in cents) and mtof~ over MIDI 0..127 scaled by 2^-14 (right, its relative
# error); pinx_ftom: ftom~ -> mtof~ -> osc~ over 200..400 Hz (left) and ftom~ over 8.18..12500 Hz (right); the others
# their object on two ramps over its domain (dbtorms~ over 0..120 and 0..60 dB, rmstodb~ over 1e-5..10 and
# 1e-5..0.01, exp~ over [-10, 10] and [-10, 0], expr~ pow(x, 1.5) over (0, 1] and (0, 0.001], expr~ sin over
# [-pi, pi] and [0, pi/2]). Each was written by harness/mkprobe.py; pinx_pow's and pinx_sin's `$v1` are unescaped,
# as hvcc's expr parser needs them (Pd reads both forms).
#
# The pd modes vs libpd: every probe is exact but pinx_exp and pinx_sin, where libpd's -ffast-math vector loops call
# glibc's libmvec (_ZGVbN2v_exp, _ZGVbN4v_sinf) and pdlang the scalar function: ulps on most samples, held at the
# measured SNR less 0.1 dB (deviations.tsv). hvcc mode vs hvcc's own C: every probe exact; hvcc's emcc build of
# pinx_sin parts from its native build by an ulp of wasi-libc's sinf, so its wasm32 row is judged against it
# (WASM_GOLDEN).
#
# Each patch has an INEXACT argument, so its rows also run as `<row>-fsingle` (libpd, pdlang: the row's build with
# -fprecision=single, Pd's formulas in binary32), `<row>-fmathowl` (libpd, pdlang, hvcc: with -fmath=host, linked with
# the OWL map, rules.mk OWL_HOSTMATH: OwlProgram's kernels and the firmware-size tables, as on the pedal; also judged by
# `nolibm`) and `<row>-fsingleowl` (libpd, pdlang: both flags) (tools/cases.py inexact_rows), each judged by `tol`
# against the row's own render, the default build. The limits are the kernel limits of harness/inexact/limits.tsv,
# about twice each kernel's measured worst error over its input domain (harness/inexact/kernel_err.c; the table of
# docs/DESIGN-inexact.md): `single:<object>` for -fsingle, `host:<object>` for -fmathowl, the looser of the two for
# -fsingleowl (the host: ones, each the looser here; harness/test_inexact.py holds the arguments to the file). A pitch
# kernel's tone (mtof~ into osc~) is held to cents only, since its phase drifts by the pitch error and a sample-wise
# measure on the tone grows without bound; the object's own output to its relative or absolute error (max_abs in the
# output's unit: MIDI pitch for ftom~, dB for rmstodb~); dbtorms~, exp~ and pow also to the level of their loud
# third-octave bands (spec_max_db, dB) where their kernel has that limit. pinx_ftom's tone takes the looser of
# ftom~'s and mtof~'s cents (0.003 single, 0.6 host).

# The arguments of this file's patches (tools/cases.py, tests/README.md "Arguments").
WASM_GOLDEN.pinx_sin := 1
INEXACT.pinx_mtof := fprecision=single ch0:max_cents=0.0015 ch1:max_rel=8.5e-7 fmath=host ch0:max_cents=0.6 ch1:max_rel=4e-4 fprecision=single+fmath=host ch0:max_cents=0.6 ch1:max_rel=4e-4
INEXACT.pinx_ftom := fprecision=single ch0:max_cents=0.003 ch1:max_abs=2.9e-5 fmath=host ch0:max_cents=0.6 ch1:max_abs=1.1e-3 fprecision=single+fmath=host ch0:max_cents=0.6 ch1:max_abs=1.1e-3
INEXACT.pinx_dbtorms := fprecision=single ch0:max_rel=2e-6 ch0:spec_max_db=2e-5 ch1:max_rel=2e-6 ch1:spec_max_db=2e-5 fmath=host ch0:max_rel=3.5e-4 ch0:spec_max_db=0.003 ch1:max_rel=3.5e-4 ch1:spec_max_db=0.003 fprecision=single+fmath=host ch0:max_rel=3.5e-4 ch0:spec_max_db=0.003 ch1:max_rel=3.5e-4 ch1:spec_max_db=0.003
INEXACT.pinx_rmstodb := fprecision=single ch0:max_abs=2.5e-5 ch1:max_abs=2.5e-5 fmath=host ch0:max_abs=5.4e-4 ch1:max_abs=5.4e-4 fprecision=single+fmath=host ch0:max_abs=5.4e-4 ch1:max_abs=5.4e-4
INEXACT.pinx_exp := fprecision=single ch0:max_rel=1.2e-7 ch1:max_rel=1.2e-7 fmath=host ch0:max_rel=3.5e-4 ch0:spec_max_db=0.003 ch1:max_rel=3.5e-4 ch1:spec_max_db=0.003 fprecision=single+fmath=host ch0:max_rel=3.5e-4 ch0:spec_max_db=0.003 ch1:max_rel=3.5e-4 ch1:spec_max_db=0.003
INEXACT.pinx_pow := fprecision=single ch0:max_rel=1.2e-7 ch1:max_rel=1.2e-7 fmath=host ch0:max_rel=4.4e-4 ch0:spec_max_db=0.004 ch1:max_rel=4.4e-4 ch1:spec_max_db=0.004 fprecision=single+fmath=host ch0:max_rel=4.4e-4 ch0:spec_max_db=0.004 ch1:max_rel=4.4e-4 ch1:spec_max_db=0.004
INEXACT.pinx_sin := fprecision=single ch0:max_abs=6.5e-8 ch1:max_abs=6.5e-8 fmath=host ch0:max_abs=3.8e-5 ch1:max_abs=3.8e-5 fprecision=single+fmath=host ch0:max_abs=3.8e-5 ch1:max_abs=3.8e-5

pinx_mtof-libpd pinx_mtof-pdlang: golden/libpd/pinx_mtof.out
	exact $@ $^
	trace $@ $^

pinx_ftom-libpd pinx_ftom-pdlang: golden/libpd/pinx_ftom.out
	exact $@ $^
	trace $@ $^

pinx_dbtorms-libpd pinx_dbtorms-pdlang: golden/libpd/pinx_dbtorms.out
	exact $@ $^
	trace $@ $^

pinx_rmstodb-libpd pinx_rmstodb-pdlang: golden/libpd/pinx_rmstodb.out
	exact $@ $^
	trace $@ $^

pinx_exp-libpd pinx_exp-pdlang: golden/libpd/pinx_exp.out
	snr $@ $^ 142.88
	trace $@ $^

pinx_pow-libpd pinx_pow-pdlang: golden/libpd/pinx_pow.out
	exact $@ $^
	trace $@ $^

pinx_sin-libpd pinx_sin-pdlang: golden/libpd/pinx_sin.out
	snr $@ $^ 149.02
	trace $@ $^

pinx_mtof-hvcc: golden/hvcc/pinx_mtof.out
	exact $@ $^
	trace $@ $^

pinx_ftom-hvcc: golden/hvcc/pinx_ftom.out
	exact $@ $^
	trace $@ $^

pinx_dbtorms-hvcc: golden/hvcc/pinx_dbtorms.out
	exact $@ $^
	trace $@ $^

pinx_rmstodb-hvcc: golden/hvcc/pinx_rmstodb.out
	exact $@ $^
	trace $@ $^

pinx_exp-hvcc: golden/hvcc/pinx_exp.out
	exact $@ $^
	trace $@ $^

pinx_pow-hvcc: golden/hvcc/pinx_pow.out
	exact $@ $^
	trace $@ $^

pinx_sin-hvcc: golden/hvcc/pinx_sin.out
	exact $@ $^
	trace $@ $^
