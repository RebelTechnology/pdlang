# The inexact build flags' probes (docs/DESIGN-inexact.md section 4): the pinx_ patches, one per maths object the
# operator measured on the pedal, two channels to dac~ each, no host events. pinx_mtof: a slow phasor~ sweep MIDI 48..72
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
# Each pinx_ patch has an INEXACT argument, so its rows also run as `<row>-fsingle` (libpd, pdlang: the row's build with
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
#
# The -fprecision=single probes, `ppreccl_*` (control objects, each output through sig~ to dac~) and `pprecds_*`
# (signal objects), are verbatim copies of the probes of the harness/testdata/precision-ctl/ and precision-dsp/
# entries (in history at 844c83ab, each with the mkprobe.py spec that wrote it and says what it sweeps), which reach
# compiler lines no other row reaches under -fprecision=single (tests/README.md "Coverage"): control array quantile
# and sum over a table written at run time, dbtopow, dbtorms, env~, ftom, line, mtof, powtodb, rmstodb and
# tabread4; tabosc4~ tones, hip~ with stepped cutoffs, tabread4~ far into a table and vcf~
# with stepped q. ppreccl_env and ppreccl_line build with their idle [r pin] exposed (RECEIVE_ALL), as the entries
# built them: that puts them on the run-time queue (unexposed, the pd modes refuse env~ into sig~ and fold the
# loadbang line on the static schedule). Their default builds are exact vs libpd; their only inexact row is `-fsingle`, judged by the
# `single:` limits of each channel's kernel (a control object takes its signal object's: dbtopow~ for dbtopow), all
# of the kernel's measures but max_cents on a pitch kernel's own output (mtof, ftom), as pinx_mtof's and pinx_ftom's
# right channels.

# The arguments of this file's patches (tools/cases.py, tests/README.md "Arguments").
WASM_GOLDEN.pinx_sin := 1
RECEIVE_ALL.ppreccl_env := 1
RECEIVE_ALL.ppreccl_line := 1
INEXACT.pinx_mtof := fprecision=single ch0:max_cents=0.0015 ch1:max_rel=8.5e-7 fmath=host ch0:max_cents=0.6 ch1:max_rel=4e-4 fprecision=single+fmath=host ch0:max_cents=0.6 ch1:max_rel=4e-4
INEXACT.pinx_ftom := fprecision=single ch0:max_cents=0.003 ch1:max_abs=2.9e-5 fmath=host ch0:max_cents=0.6 ch1:max_abs=1.1e-3 fprecision=single+fmath=host ch0:max_cents=0.6 ch1:max_abs=1.1e-3
INEXACT.pinx_dbtorms := fprecision=single ch0:max_rel=2e-6 ch0:spec_max_db=2e-5 ch1:max_rel=2e-6 ch1:spec_max_db=2e-5 fmath=host ch0:max_rel=3.5e-4 ch0:spec_max_db=0.003 ch1:max_rel=3.5e-4 ch1:spec_max_db=0.003 fprecision=single+fmath=host ch0:max_rel=3.5e-4 ch0:spec_max_db=0.003 ch1:max_rel=3.5e-4 ch1:spec_max_db=0.003
INEXACT.pinx_rmstodb := fprecision=single ch0:max_abs=2.5e-5 ch1:max_abs=2.5e-5 fmath=host ch0:max_abs=5.4e-4 ch1:max_abs=5.4e-4 fprecision=single+fmath=host ch0:max_abs=5.4e-4 ch1:max_abs=5.4e-4
INEXACT.pinx_exp := fprecision=single ch0:max_rel=1.2e-7 ch1:max_rel=1.2e-7 fmath=host ch0:max_rel=3.5e-4 ch0:spec_max_db=0.003 ch1:max_rel=3.5e-4 ch1:spec_max_db=0.003 fprecision=single+fmath=host ch0:max_rel=3.5e-4 ch0:spec_max_db=0.003 ch1:max_rel=3.5e-4 ch1:spec_max_db=0.003
INEXACT.pinx_pow := fprecision=single ch0:max_rel=1.2e-7 ch1:max_rel=1.2e-7 fmath=host ch0:max_rel=4.4e-4 ch0:spec_max_db=0.004 ch1:max_rel=4.4e-4 ch1:spec_max_db=0.004 fprecision=single+fmath=host ch0:max_rel=4.4e-4 ch0:spec_max_db=0.004 ch1:max_rel=4.4e-4 ch1:spec_max_db=0.004
INEXACT.pinx_sin := fprecision=single ch0:max_abs=6.5e-8 ch1:max_abs=6.5e-8 fmath=host ch0:max_abs=3.8e-5 ch1:max_abs=3.8e-5 fprecision=single+fmath=host ch0:max_abs=3.8e-5 ch1:max_abs=3.8e-5
INEXACT.ppreccl_arrquant := fprecision=single ch0:max_abs=1 ch1:max_abs=1
INEXACT.ppreccl_arrsum := fprecision=single ch0:max_abs=8e-6 ch1:max_abs=8e-6
INEXACT.ppreccl_dbtopow := fprecision=single ch0:max_rel=4e-6 ch0:spec_max_db=3.5e-5 ch1:max_rel=4e-6 ch1:spec_max_db=3.5e-5
INEXACT.ppreccl_dbtorms := fprecision=single ch0:max_rel=2e-6 ch0:spec_max_db=2e-5 ch1:max_rel=2e-6 ch1:spec_max_db=2e-5
INEXACT.ppreccl_env := fprecision=single ch0:max_abs=2.3e-5 ch1:max_abs=2.3e-5
INEXACT.ppreccl_ftom := fprecision=single ch0:max_abs=2.9e-5 ch1:max_abs=2.9e-5
INEXACT.ppreccl_line := fprecision=single ch0:max_abs=6.6e-4 ch0:max_rel=3.2e-4 ch1:max_abs=6.6e-4 ch1:max_rel=3.2e-4
INEXACT.ppreccl_mtof := fprecision=single ch0:max_rel=8.5e-7 ch1:max_rel=8.5e-7
INEXACT.ppreccl_powtodb := fprecision=single ch0:max_abs=2.5e-5 ch1:max_abs=2.5e-5
INEXACT.ppreccl_rmstodb := fprecision=single ch0:max_abs=2.5e-5 ch1:max_abs=2.5e-5
INEXACT.ppreccl_tabread4 := fprecision=single ch0:max_abs=3.2e-7 ch1:max_abs=3.2e-7
INEXACT.pprecds_hip := fprecision=single ch0:ser_min_db=121 ch0:max_abs=3.8e-6 ch1:ser_min_db=121 ch1:max_abs=3.8e-6
INEXACT.pprecds_tabosc := fprecision=single ch0:max_cents=0.071 ch1:max_cents=0.071
INEXACT.pprecds_tr4 := fprecision=single ch0:max_abs=1.2e-5 ch1:max_abs=1.2e-5
INEXACT.pprecds_vcf := fprecision=single ch0:ser_min_db=132 ch1:ser_min_db=132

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

# The -fprecision=single probes (the header's second paragraph).
ppreccl_arrquant-libpd ppreccl_arrquant-pdlang: golden/libpd/ppreccl_arrquant.out
	exact $@ $^
	trace $@ $^

ppreccl_arrsum-libpd ppreccl_arrsum-pdlang: golden/libpd/ppreccl_arrsum.out
	exact $@ $^
	trace $@ $^

ppreccl_dbtopow-libpd ppreccl_dbtopow-pdlang: golden/libpd/ppreccl_dbtopow.out
	exact $@ $^
	trace $@ $^

ppreccl_dbtorms-libpd ppreccl_dbtorms-pdlang: golden/libpd/ppreccl_dbtorms.out
	exact $@ $^
	trace $@ $^

ppreccl_env-libpd ppreccl_env-pdlang: golden/libpd/ppreccl_env.out
	exact $@ $^
	trace $@ $^

ppreccl_ftom-libpd ppreccl_ftom-pdlang: golden/libpd/ppreccl_ftom.out
	exact $@ $^
	trace $@ $^

ppreccl_line-libpd ppreccl_line-pdlang: golden/libpd/ppreccl_line.out
	exact $@ $^
	trace $@ $^

ppreccl_mtof-libpd ppreccl_mtof-pdlang: golden/libpd/ppreccl_mtof.out
	exact $@ $^
	trace $@ $^

ppreccl_powtodb-libpd ppreccl_powtodb-pdlang: golden/libpd/ppreccl_powtodb.out
	exact $@ $^
	trace $@ $^

ppreccl_rmstodb-libpd ppreccl_rmstodb-pdlang: golden/libpd/ppreccl_rmstodb.out
	exact $@ $^
	trace $@ $^

ppreccl_tabread4-libpd ppreccl_tabread4-pdlang: golden/libpd/ppreccl_tabread4.out
	exact $@ $^
	trace $@ $^

pprecds_hip-libpd pprecds_hip-pdlang: golden/libpd/pprecds_hip.out
	exact $@ $^
	trace $@ $^

pprecds_tabosc-libpd pprecds_tabosc-pdlang: golden/libpd/pprecds_tabosc.out
	exact $@ $^
	trace $@ $^

pprecds_tr4-libpd pprecds_tr4-pdlang: golden/libpd/pprecds_tr4.out
	exact $@ $^
	trace $@ $^

pprecds_vcf-libpd pprecds_vcf-pdlang: golden/libpd/pprecds_vcf.out
	exact $@ $^
	trace $@ $^
