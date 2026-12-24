# A `symbol` message whose first argument is a float, in libpd and pdlang mode: Pd's `pd_typedmess` (src/m_class.c at
# f009fd8d) calls a receiver's symbol method with the empty symbol unless the first argument is a symbol, so
# `[symbol 5(`, `[symbol 5 x(` and `[symbol $1(` fed a float or a bang (`$1` out of range is 0, with Pd's post) reach
# `print` as `symbol ` (a trailing space), `[symbol]` stores the empty symbol on either inlet and `list length` counts
# 1. Each patch prints what its boxes send and drives a `dac~`; each row checks the audio and the trace vs libpd. Same
# row form as emptysym.mk. Each patch is committed; it is written by tests/tools/mkprobe.py from a spec kept outside
# this repository.

# At load into `print`, both inlets of `[symbol]` and `list length` (the static loadbang schedule).
sfl_a_static-libpd sfl_a_static-pdlang: golden/libpd/sfl_a_static.out
	exact $@ $^
	trace $@ $^

# sfl_a_static behind a `[del 1]`.
sfl_b_del-libpd sfl_b_del-pdlang: golden/libpd/sfl_b_del.out
	exact $@ $^
	trace $@ $^

# Behind a `[del 1]` into `print`, directly and through `[t a]` (the timed static schedule).
sfl_c_timed-libpd sfl_c_timed-pdlang: golden/libpd/sfl_c_timed.out
	exact $@ $^
	trace $@ $^

# From a host `[r pin]` (the floats 3 and -2.5, then a bang) into `print` and both inlets of `[symbol]` (the run-time
# queue).
sfl_d_queue-libpd sfl_d_queue-pdlang: golden/libpd/sfl_d_queue.out
	exact $@ $^
	trace $@ $^
