# A `seed` whose value is known only at run time into Pd's `random` (src/x_misc.c:86-89, `x_state = f`, a `t_float`
# into an `unsigned int`) and `array random` (src/x_array.c, the same conversion), in libpd and pdlang mode; the run-time
# queue converts the value as gcc does (docs/DESIGN-control-runtime.md "Run-time seed"). Each patch's draws feed a
# `sig~` into both `dac~` channels; each row checks the audio and the trace vs libpd. Same row form as signal.mk.

# A metro counter (step 7) reseeds a `random` each tick before it draws.
prs_run-libpd prs_run-pdlang: golden/libpd/prs_run.out
	exact $@ $^
	trace $@ $^

# The conversion's cases on run-time values: negative and fractional seeds, 0, seeds >= 2^32 and |f| >= 2^63, +-inf
# and NaN, each chain reseeding its own `random`.
prs_conv-libpd prs_conv-pdlang: golden/libpd/prs_conv.out
	exact $@ $^
	trace $@ $^

# Two `random`s seeded from one value, a seed through a float atom and one from an nbx loaded at init, two draws
# between reseeds.
prs_two-libpd prs_two-pdlang: golden/libpd/prs_two.out
	exact $@ $^
	trace $@ $^

# `array random`'s run-time seed beside a `random`'s.
prs_arr-libpd prs_arr-pdlang: golden/libpd/prs_arr.out
	exact $@ $^
	trace $@ $^

# Load time only: seeds computed by [f] / [*] at load, draws between them.
prs_lb-libpd prs_lb-pdlang: golden/libpd/prs_lb.out
	exact $@ $^
	trace $@ $^
