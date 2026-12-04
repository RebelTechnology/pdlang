# The inexact build flags' probes (docs/DESIGN-inexact.md section 4): one patch per maths object the operator
# measured on the pedal, two channels to dac~ each, no host events. pinx_mtof: a slow phasor~ sweep MIDI 48..72
# through mtof~ into osc~ (left, judged in cents) and mtof~ over MIDI 0..127 scaled by 2^-14 (right, its relative
# error); pinx_ftom: ftom~ -> mtof~ -> osc~ over 200..400 Hz (left) and ftom~ over 8.18..12500 Hz (right); the others
# their object on two ramps over its domain (dbtorms~ over 0..120 and 0..60 dB, rmstodb~ over 1e-5..10 and
# 1e-5..0.01, exp~ over [-10, 10] and [-10, 0], expr~ pow(x, 1.5) over (0, 1] and (0, 0.001], expr~ sin over
# [-pi, pi] and [0, pi/2]). Each is a copy of the leg's probe,
# harness/testdata/inexact/probes/<patch>/<patch>.pd, written by harness/mkprobe.py from the .spec kept there.
#
# The pd modes vs libpd: every probe is exact but pinx_exp and pinx_sin, where libpd's -ffast-math vector loops call
# glibc's libmvec (_ZGVbN2v_exp, _ZGVbN4v_sinf) and pdlang the scalar function: ulps on most samples, held at the
# measured SNR less 0.1 dB (deviations.tsv).
#
# Each patch has an INEXACT argument, so its rows also run as `<row>-fsingle` (tools/cases.py inexact_rows): the
# row's build with -fprecision=single (Pd's formulas in binary32), judged by `tol` against the row's own render, the
# default build. The limits are the `single:<object>` kernel limits of harness/inexact/limits.tsv, about twice each
# kernel's measured worst error over its input domain (harness/inexact/kernel_err.c; the table of
# docs/DESIGN-inexact.md), on the measures the leg judged each channel by (harness/testdata/inexact/probes.tsv's
# checks): a pitch kernel's tone (mtof~ into osc~) is held to cents only, since its phase drifts by the pitch error
# and a sample-wise measure on the tone grows without bound; the object's own output to its relative or absolute
# error (max_abs in the output's unit: MIDI pitch for ftom~, dB for rmstodb~); dbtorms~ also to the level of its
# loud third-octave bands (spec_max_db, dB). pinx_ftom's tone takes the looser of ftom~'s and mtof~'s cents (0.003).

# The arguments of this file's patches (tools/cases.py, tests/README.md "Arguments").
INEXACT.pinx_mtof := fprecision=single ch0:max_cents=0.0015 ch1:max_rel=8.5e-7
INEXACT.pinx_ftom := fprecision=single ch0:max_cents=0.003 ch1:max_abs=2.9e-5
INEXACT.pinx_dbtorms := fprecision=single ch0:max_rel=2e-6 ch0:spec_max_db=2e-5 ch1:max_rel=2e-6 ch1:spec_max_db=2e-5
INEXACT.pinx_rmstodb := fprecision=single ch0:max_abs=2.5e-5 ch1:max_abs=2.5e-5
INEXACT.pinx_exp := fprecision=single ch0:max_rel=1.2e-7 ch1:max_rel=1.2e-7
INEXACT.pinx_pow := fprecision=single ch0:max_rel=1.2e-7 ch1:max_rel=1.2e-7
INEXACT.pinx_sin := fprecision=single ch0:max_abs=6.5e-8 ch1:max_abs=6.5e-8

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
