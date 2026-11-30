# A signal fan-in (three sources into one inlet) in a patch that also holds a table reader, in libpd and pdlang mode
# vs libpd. Pd adds a fanned-in inlet's sources in its DSP sort order (d_ugen.c `ugen_doit`; sources with no signal
# connection in are scheduled newest first), and a `tabreceive~` / `tabread4~` is an ordinary ugen of that sort, so
# the sum is `(osc~ + phasor~ b) + phasor~ a`, not the connection order. Each row checks the audio and the print
# trace. Same row form as signal.mk.

# Two `phasor~` and an `osc~` into a `hip~ 10` at the root, a `tabreceive~` on the other channel.
peu_a-libpd peu_a-pdlang: golden/libpd/peu_a.out
	exact $@ $^
	trace $@ $^

# The same fan-in inside a sub-patch, a `tabread4~` at the root.
peu_b-libpd peu_b-pdlang: golden/libpd/peu_b.out
	exact $@ $^
	trace $@ $^

# The `tabreceive~` itself one of the fan-in's sources, into a `lop~ 5000`.
peu_c-libpd peu_c-pdlang: golden/libpd/peu_c.out
	exact $@ $^
	trace $@ $^
