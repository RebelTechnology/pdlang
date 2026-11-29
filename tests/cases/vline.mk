# `vline~` (src/d_ctl.c:217-425 at f009fd8d) on the run-time queue in libpd and pdlang mode (docs/DESIGN-vline.md):
# each patch feeds a `vline~` from message boxes at load, from `del` and from a `metro`, into both `dac~` channels;
# each row checks the audio and the trace in libpd and pdlang mode vs libpd. Same row form as signal.mk.

# A load-time sequence (a jump, a ramp, a delayed ramp that cuts it, a delayed jump), and a `metro`-fed ramp with a
# delay beside a `del`-fed one.
pvl_static-libpd pvl_static-pdlang: golden/libpd/pvl_static.out
	exact $@ $^
	trace $@ $^

pvl_queue-libpd pvl_queue-pdlang: golden/libpd/pvl_queue.out
	exact $@ $^
	trace $@ $^

# A ramp without a delay, then a later ramp from where it got to; ramps with delays.
pvl_ramp-libpd pvl_ramp-pdlang: golden/libpd/pvl_ramp.out
	exact $@ $^
	trace $@ $^

pvl_rampdel-libpd pvl_rampdel-pdlang: golden/libpd/pvl_rampdel.out
	exact $@ $^
	trace $@ $^

# Jumps (ramp time 0) at delays; delays that land mid-tick and between two samples.
pvl_jump-libpd pvl_jump-pdlang: golden/libpd/pvl_jump.out
	exact $@ $^
	trace $@ $^

pvl_midtick-libpd pvl_midtick-pdlang: golden/libpd/pvl_midtick.out
	exact $@ $^
	trace $@ $^

# Equal start times: a ramp supplants a ramp, a ramp after a jump is appended (jump and slide), a jump replaces a ramp
# from the middle of the list; a later message with an earlier start cuts the list.
pvl_supplant-libpd pvl_supplant-pdlang: golden/libpd/pvl_supplant.out
	exact $@ $^
	trace $@ $^

# A negative delay jumps and stops mid-ramp; `stop` holds the value; both followed by a new ramp.
pvl_neg-libpd pvl_neg-pdlang: golden/libpd/pvl_neg.out
	exact $@ $^
	trace $@ $^

pvl_stop-libpd pvl_stop-pdlang: golden/libpd/pvl_stop.out
	exact $@ $^
	trace $@ $^

# The right inlets set (ramp time, delay) and then a float; a float after them is a jump (they reset); a negative
# delay through inlet 2.
pvl_inlets-libpd pvl_inlets-pdlang: golden/libpd/pvl_inlets.out
	exact $@ $^
	trace $@ $^

# A `metro`-fed sequence (a counter into a `$1 2.3 0.4` message) and a `del` chain. pdlang mode takes a message's time
# from the sample clock, an exact sum where Pd's logical time rounds each `clock_delay` sum to a double, so a segment
# starts a few double ulps from Pd's and its ramp's samples move in the last binary32 bit (docs/DESIGN-compat.md
# `vline-time`).
pvl_metro-libpd: golden/libpd/pvl_metro.out
	exact $@ $^
	trace $@ $^

pvl_metro-pdlang: golden/libpd/pvl_metro.out
	snr $@ $^ 148
	trace $@ $^

pvl_del-libpd: golden/libpd/pvl_del.out
	exact $@ $^
	trace $@ $^

pvl_del-pdlang: golden/libpd/pvl_del.out
	snr $@ $^ 196
	trace $@ $^

# Messages `vline~` has no method for: a bang into inlet 0 and a `foo` message (Pd posts "no method"), a bang into
# the float inlet 1 (Pd posts "inlet: expected 'float' but got 'bang'"); the ramp beside them is unchanged.
pvl_nomethod-libpd pvl_nomethod-pdlang: golden/libpd/pvl_nomethod.out
	exact $@ $^
	trace $@ $^

# The segment cap: 42 segments pending at load in a box of 32; the 33rd and later are dropped and pdlang posts once
# (Pd's list is unbounded). The dropped segments start after the render ends, so the audio is Pd's; the trace has the
# post.
pvl_cap-libpd pvl_cap-pdlang: golden/libpd/pvl_cap.out
	exact $@ $^
