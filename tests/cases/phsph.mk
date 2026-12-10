# The phase inlet 1 of a `phasor~` whose frequency is a signal, set by a run-time message on the run-time queue in
# libpd / pdlang mode: Pd's `phasor_ft1` stores `x_phase = f` (no wrap) and the next tick's `phasor_perform` reads it
# as the low word of `f + UNITBIT32`. Each patch's `[r pin]` (its `.events` file) starts the messages; each row checks
# the audio and the trace in libpd and pdlang mode vs libpd.

# A `[delay]` into a `[-0.3(` box into the phase inlet (beside an `ft1` into an `osc~`).
phq_c4-libpd phq_c4-pdlang: golden/libpd/phq_c4.out
	exact $@ $^
	trace $@ $^

# A floatatom fed from a `[delay]` into the phase inlet.
phq_fa-libpd phq_fa-pdlang: golden/libpd/phq_fa.out
	exact $@ $^
	trace $@ $^

# Two phase messages in one tick: the last one sets the phase.
phq_two-libpd phq_two-pdlang: golden/libpd/phq_two.out
	exact $@ $^
	trace $@ $^

# A phase message in the same tick as a frequency step into the `sig~` that drives the `phasor~`.
phq_freq-libpd phq_freq-pdlang: golden/libpd/phq_freq.out
	exact $@ $^
	trace $@ $^

# Phases above 1 and below 0 (1.75, -0.3, -2.6), the phase read back by a `[metro]`-banged `snapshot~`.
phq_wrap-libpd phq_wrap-pdlang: golden/libpd/phq_wrap.out
	exact $@ $^
	trace $@ $^

# One phase message into a signal-frequency `phasor~` and a signal-frequency `osc~` of one `sig~` (each its own
# phase form: Pd's `phasor_ft1` and `osc_ft1`).
phq_osc-libpd phq_osc-pdlang: golden/libpd/phq_osc.out
	exact $@ $^
	trace $@ $^

# `ft1 <f>` into the frequency inlet 0 (the same `phasor_ft1`), beside an `ft1` into an `osc~`.
phq_ft1-libpd phq_ft1-pdlang: golden/libpd/phq_ft1.out
	exact $@ $^
	trace $@ $^

# Floats into the frequency inlet 0 beside the signal (Pd's unused scalar) around `ft1` messages, one box sending
# `ft1 1.3` then `0.2`.
phq_ft1f-libpd phq_ft1f-pdlang: golden/libpd/phq_ft1f.out
	exact $@ $^
	trace $@ $^
