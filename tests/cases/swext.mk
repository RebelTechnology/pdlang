# A `switch~` sub-patch canvas that does not reblock, switched through a `pipe` (lower/switch.rs, docs/DESIGN-control-
# runtime.md section "switch~"), in libpd and pdlang mode vs libpd. A `pipe` outlet whose creation slot is a float
# sends only floats (`pipe_new`, `hang_tick`, src/x_time.c), so it is no `bang` source into the `switch~` of a canvas
# that holds state. Same row form as signal.mk: each row checks the audio and the print trace.

# ELSE's mixer shape: host floats into `[r sw] -> [sel 0]`, `[1(` into the `switch~` (on now) and `[0( -> [pipe 50]`
# into it (off 50 ms later), with a `line~` fade and a `phasor~` inside: on, off, on, off.
swx_a_pipe-libpd swx_a_pipe-pdlang: golden/libpd/swx_a_pipe.out
	exact $@ $^
	trace $@ $^

# `[r sw] -> [pipe 30]` alone into the `switch~` of a canvas holding an `osc~` and a `lop~`: each host float turns
# it on or off 30 ms later, once between two ticks.
swx_b_pipeonly-libpd swx_b_pipeonly-pdlang: golden/libpd/swx_b_pipeonly.out
	exact $@ $^
	trace $@ $^
