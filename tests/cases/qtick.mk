# `/~` in libpd and pdlang mode vs libpd. A `/~` with a creation argument is Pd's scalar class (`over_new`,
# src/d_arithmetic.c): `scalarover_perform` takes the float reciprocal of the divisor once and multiplies by it, so the
# quotient is `x * (1/g)`, not the correctly rounded `x / g`, and a divisor of 0 is a multiply by 0. The divisor is the
# argument or the float last sent to the right inlet (docs/DESIGN-pd-ticks.md, "The scalar-class /~"). Each row
# checks the audio and the print trace. Same row form as signal.mk.

# The argument alone: a cutoff-like signal over 44100, a sine over 7 and over 0.
pqtick_a-libpd pqtick_a-pdlang: golden/libpd/pqtick_a.out
	exact $@ $^
	trace $@ $^

# Floats into the right inlet from a metro (0, 101, ... 606, then 0 again), into a `/~ 44100` and a `/~ 3`.
pqtick_b-libpd pqtick_b-pdlang: golden/libpd/pqtick_b.out
	exact $@ $^
	trace $@ $^

# The FFT corpus patch qtfm1's cutoff shape in a sub-patch: a `samplerate~` nothing bangs on the right inlet.
pqtick_c-libpd pqtick_c-pdlang: golden/libpd/pqtick_c.out
	exact $@ $^
	trace $@ $^

# The rest of qtfm1's filter-coefficient chain, below exact in both modes: `expr~ tan($v1)` (libpd.a's vector loop
# calls glibc libmvec's `_ZGVbN4v_tanf`, not `tanf`) and the vector-class `/~` (a signal on the right inlet:
# libpd.a's `-ffast-math` `over_perf8` is `rcpps` and one Newton step, not a division).
pqtick_d-libpd pqtick_d-pdlang: golden/libpd/pqtick_d.out
	snr $@ $^ 142.13
	trace $@ $^
