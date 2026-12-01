# A `snapshot~` on the run-time queue (banged by a `metro`) reading a `clip~` whose bound a message sets, in libpd and
# pdlang mode (Pd's `clip~`, src/d_math.c, and `snapshot~`, src/d_ctl.c, at f009fd8d). The lowering gives each
# message-fed bound a message-driven `sig~` (`expand_clip_controls`), whose value the queue's cell carries. Each patch
# drives the clipped `osc~` into both `dac~` channels and prints the snapshot~ at each metro tick; each row checks the
# audio and the trace in libpd and pdlang mode vs libpd. Same row form as signal.mk.

# The upper bound (inlet 2) set by a message each tick; the same with a `*~ 1` between the clip~ and the snapshot~.
clipsnap-a_hi-libpd clipsnap-a_hi-pdlang: golden/libpd/clipsnap-a_hi.out
	exact $@ $^
	trace $@ $^

clipsnap-b_mul-libpd clipsnap-b_mul-pdlang: golden/libpd/clipsnap-b_mul.out
	exact $@ $^
	trace $@ $^

# The lower bound (inlet 1) from a metro counter; both bounds from it.
clipsnap-c_lo-libpd clipsnap-c_lo-pdlang: golden/libpd/clipsnap-c_lo.out
	exact $@ $^
	trace $@ $^

clipsnap-d_both-libpd clipsnap-d_both-pdlang: golden/libpd/clipsnap-d_both.out
	exact $@ $^
	trace $@ $^

# The lower bound from a host receive `[r lo]` (clipsnap-e_rlo.events).
clipsnap-e_rlo-libpd clipsnap-e_rlo-pdlang: golden/libpd/clipsnap-e_rlo.out
	exact $@ $^
	trace $@ $^

# The clip~ inside a signal sub-patch, its upper bound through the sub-patch's control inlet.
clipsnap-f_sub-libpd clipsnap-f_sub-pdlang: golden/libpd/clipsnap-f_sub.out
	exact $@ $^
	trace $@ $^
