# A `set` into a message box on the run-time queue that changes the box's atom count, in libpd and pdlang mode, vs
# libpd (Pd 0.56-5, pure-data f009fd8d): `message_set` (src/g_text.c) clears the box's binbuf and adds the `set`'s
# atoms, any count, with no output; a later bang makes the box send what it now holds (nothing when it is empty).
# Each patch runs from `[metro 100]` (a loadbang and a `[r pin]` into it, the `.events` file sending `pin` at frame
# 0) and plays an `osc~` into the `dac~`; each row checks the audio and the trace vs libpd.

# Per tick, `[t b b]`: `[set 7(` into an empty box, then a bang into it: `X: 7` each tick.
mset_a_setempty-libpd mset_a_setempty-pdlang: golden/libpd/mset_a_setempty.out
	exact $@ $^
	trace $@ $^

# Per tick, a counter `[t b f]`: `[set $1 7(` into the one-float box `[0.5(`, then a bang: the two floats `X: n 7`,
# and `[unpack f f]`'s right outlet `U: 7`.
mset_b_onetotwo-libpd mset_b_onetotwo-pdlang: golden/libpd/mset_b_onetotwo.out
	exact $@ $^
	trace $@ $^

# Per tick, a counter `[t b b b f]`: `[set $1(` into `[9(`, a bang (`X: n`), a bare `[set(` that empties the box, and
# a bang that sends nothing.
mset_c_bareset-libpd mset_c_bareset-pdlang: golden/libpd/mset_c_bareset.out
	exact $@ $^
	trace $@ $^

# Per tick, a counter through `[mod 2]` -> `[sel 0]` picks `[set 1 2 3(` or `[set $1(` into `[5 6(`, then a bang:
# `X: 1 2 3` and `X: 1` in turn.
mset_d_twosetters-libpd mset_d_twosetters-pdlang: golden/libpd/mset_d_twosetters.out
	exact $@ $^
	trace $@ $^
