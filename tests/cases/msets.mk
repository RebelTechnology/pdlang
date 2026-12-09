# A `set` holding symbols into a message box on the run-time queue, and a box holding symbols that a `set` replaces,
# in libpd and pdlang mode, vs libpd (Pd 0.56-5, pure-data f009fd8d): `message_set` (src/g_text.c) clears the box's
# binbuf and adds the `set`'s atoms, symbols and floats alike, with no output; a later bang makes the box send what it
# now holds, a symbol first as that selector's message. Each patch runs from `[metro 100]` (a loadbang and a `[r pin]`
# into it, the `.events` file sending `pin` at frame 0) and plays an `osc~` into the `dac~`; each row checks the audio
# and the trace vs libpd.

# Per tick, a counter `[t b f]`: `[set foo $1(` into an empty box, then a bang: `X: foo n`, and `[route foo]`'s
# `R: n`.
mss_a_symset-libpd mss_a_symset-pdlang: golden/libpd/mss_a_symset.out
	exact $@ $^
	trace $@ $^

# Per tick, `[t b b b]`: a bang into `[foo 1(` (`X: foo 1` before the first `set`), then a counter through `[mod 2]`
# -> `[moses 1]` picks `[set bar $1 2(` or `[set 5(`, then a bang: `X: bar n 2` and `X: 5` in turn.
mss_b_symbox-libpd mss_b_symbox-pdlang: golden/libpd/mss_b_symbox.out
	exact $@ $^
	trace $@ $^

# Per tick, `[t b b b b b]`: a bang into `[7(` (`X: 7` the first tick, `X: 3` after), `[set foo(` and a bang
# (`X: foo`), `[set 3(` and a bang (`X: 3`): a symbol and a float of one count, told apart.
mss_c_symthenfloat-libpd mss_c_symthenfloat-pdlang: golden/libpd/mss_c_symthenfloat.out
	exact $@ $^
	trace $@ $^
