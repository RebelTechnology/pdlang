# `list store` (src/x_list.c `list_store_*` at f009fd8d) on the run-time queue in libpd and pdlang mode, driven by
# host bangs into plain receives that feed it through other objects than message boxes: the list method of a bang
# and `get` with constant floats. Each patch holds a `[*~ 0]` carrier fed by `sig~ 1` and drives a `dac~`; each row
# checks the audio and the trace vs libpd. Same row form as lssend.mk.

# A host bang straight from `[r pin]` into `list store 1 2 3` outputs the stored list: `L: 1 2 3`, twice.
lsqb_a_bang-libpd lsqb_a_bang-pdlang: golden/libpd/lsqb_a_bang.out
	exact $@ $^
	trace $@ $^

# `list store` with no creation atoms: a bang through `[r pin2] -> [t b]` outputs the empty list (`L: bang`); `[r pin]
# -> [t b b]` stores `4 5` into the right inlet, then bangs (`L: 4 5`); the next `pin2` bang outputs `4 5` again.
lsqb_b_trig-libpd lsqb_b_trig-pdlang: golden/libpd/lsqb_b_trig.out
	exact $@ $^
	trace $@ $^

# `get` into `list store 1 2 3`: `get 1 2` (`L: 2 3`), `get 0 -1` (to the end, `L: 1 2 3`), `get 3 1` (past the end: a
# bang out of outlet 1, `R: bang`), `get 2` (a count of 0 is 1, `L: 3`); after `7 8 9 10` into the right inlet the
# same messages take their slices of that list (`get 3 1`: `L: 10`).
lsqb_c_get-libpd lsqb_c_get-pdlang: golden/libpd/lsqb_c_get.out
	exact $@ $^
	trace $@ $^

# `get` of symbol atoms out of `list store a 2 b`: `get 0 1` (`L: symbol a`), `get 1 -1` (`L: 2 b`); after the message
# `x y 5` into the right inlet (stored with its selector), `L: symbol x` and `L: list y 5`.
lsqb_d_getsym-libpd lsqb_d_getsym-pdlang: golden/libpd/lsqb_d_getsym.out
	exact $@ $^
	trace $@ $^
