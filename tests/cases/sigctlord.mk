# The order of the signal -> control clocks that fire in one tick (`env~`, `threshold~`) in libpd and pdlang mode vs
# libpd. Each sets a 0-delay clock from its perform routine (src/d_ctl.c `env_tilde_perform`, `threshold_tilde_perform`),
# so the clocks run in Pd's DSP chain order (d_ugen.c `ugen_done_graph`), which sorts each canvas on its own and puts
# a sub-patch's chain at its box's place in the parent's. A metro-fed `snapshot~` -> `sig~` is the sound. Each row
# checks the audio and the print trace.

# An `env~` and a `threshold~` in a `[pd]` with control lets only: the `threshold~`'s source is the canvas's newest,
# so where both fire (201.333 ms, 334.667 ms, ...) its bang prints first.
psco_sub-libpd psco_sub-pdlang: golden/libpd/psco_sub.out
	exact $@ $^
	trace $@ $^

# The same boxes in the root canvas.
psco_flat-libpd psco_flat-pdlang: golden/libpd/psco_flat.out
	exact $@ $^
	trace $@ $^

# Two levels: the `env~` in `[pd outer]`, the `threshold~` in a `[pd inner]` inside it, created after the `env~`.
psco_nest-libpd psco_nest-pdlang: golden/libpd/psco_nest.out
	exact $@ $^
	trace $@ $^

# Two `env~`s of one period in one `[pd]`, each on its own `osc~`: the one on the newer `osc~` prints first.
psco_twoenv-libpd psco_twoenv-pdlang: golden/libpd/psco_twoenv.out
	exact $@ $^
	trace $@ $^
