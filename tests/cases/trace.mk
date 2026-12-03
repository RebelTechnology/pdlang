# Vanilla Pd's `trace` (src/x_interface.c at f009fd8d, `trace_new` / `trace_anything`), in libpd and pdlang mode: a
# message of any kind into the left inlet passes unchanged while the count (the right inlet's float, 0 at creation)
# converted to `int` is <= 0; a positive count, with Pd's tracing off (`backtracer_cantrace`, src/m_obj.c), posts
# `trace requested but tracing is not enabled` (the trace holds it as an `error:` line), resets the count to 0 and
# sends nothing. Each patch drives a `dac~` beside the trace; each row checks the audio and the trace vs libpd.
# hvcc has no `trace` (hvcc mode refuses it).

# The right inlet unconnected: a bang, a float, a symbol, a list and a selector message pass.
ptrc_a_pass-libpd ptrc_a_pass-pdlang: golden/libpd/ptrc_a_pass.out
	exact $@ $^
	trace $@ $^

# A name argument and the right inlet connected (a count of 0): the same five messages pass.
ptrc_b_named-libpd ptrc_b_named-pdlang: golden/libpd/ptrc_b_named.out
	exact $@ $^
	trace $@ $^

# A count of 2, then `foo 1` (Pd's post, the count reset to 0), `bar 2` and `3` (both pass).
ptrc_c_count-libpd ptrc_c_count-pdlang: golden/libpd/ptrc_c_count.out
	exact $@ $^
	trace $@ $^

# A count of -3 and of 0.9 (each passes the next message), then 1.5 (one post, the count reset): `a 1`, `b 2` and
# `d 4` pass, `c 3` is swallowed.
ptrc_d_negfrac-libpd ptrc_d_negfrac-pdlang: golden/libpd/ptrc_d_negfrac.out
	exact $@ $^
	trace $@ $^

# A metro-driven counter into trace (the run-time queue): a count of 1 set just before the 3, which posts and is
# swallowed; 0, 1, 2, 4, 5 and 6 pass, then the metro stops.
ptrc_e_metro-libpd ptrc_e_metro-pdlang: golden/libpd/ptrc_e_metro.out
	exact $@ $^
	trace $@ $^
