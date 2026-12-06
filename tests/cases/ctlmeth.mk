# Control methods the pd modes dispatch by Pd's class tables (docs/DESIGN-suite-legs.md section 6): `line~`'s
# ramp time into its right inlet, used by the next float into its left inlet only, on the static schedule (at load
# and from a `delay`) and on the run-time queue (from a `metro`); a further inlet's method sent by name into the
# left inlet (`delay`'s / `metro`'s / `line`'s `ft1`, `timer`'s `bang2`, on the run-time queue and the timed path;
# an `ft1` with no float argument is Pd's "bad arguments" post);
# `makenote`'s `stop` and `clear` with notes pending (the timed path, `clear` on the queue). Each row checks the
# audio and the trace in libpd and pdlang mode vs libpd.

# `line~`: a ramp time into its right inlet and a target at load, a second target with no new time after 100 ms (a
# jump), a target and a ramp time as one list after 200 ms, then `stop`.
pcmeth_a_lineload-libpd pcmeth_a_lineload-pdlang: golden/libpd/pcmeth_a_lineload.out
	exact $@ $^
	trace $@ $^

# `line~`: a ramp time into its right inlet and a target from a `delay`, then a target with no new time (a jump).
pcmeth_b_linedel-libpd pcmeth_b_linedel-pdlang: golden/libpd/pcmeth_b_linedel.out
	exact $@ $^
	trace $@ $^

# `line~` on the run-time queue: a `metro` sends a ramp time into its right inlet and a target, a `delay` a target
# with no new time (a jump).
pcmeth_c_linequeue-libpd pcmeth_c_linequeue-pdlang: golden/libpd/pcmeth_c_linequeue.out
	exact $@ $^
	trace $@ $^

# `delay`, `metro`, `line`: `ft1` into the left inlet, then a bang or a target; `timer`: a bang, then `bang2` into
# its left inlet after 50 ms.
pcmeth_d_timers-libpd pcmeth_d_timers-pdlang: golden/libpd/pcmeth_d_timers.out
	exact $@ $^
	trace $@ $^

# `makenote 0 500`: two pitches, then `stop` (both note-offs, the newest first); two pitches, then `clear` (no
# note-off); a fifth pitch and its note-off.
pcmeth_e_makenote-libpd pcmeth_e_makenote-pdlang: golden/libpd/pcmeth_e_makenote.out
	exact $@ $^
	trace $@ $^

# On the timed path: `delay`'s `ft1` into the left inlet, then a bang; `timer`: a bang, then `bang2` into its left
# inlet after 50 ms.
pcmeth_g_timed-libpd pcmeth_g_timed-pdlang: golden/libpd/pcmeth_g_timed.out
	exact $@ $^
	trace $@ $^

# `makenote 100 300` on the run-time queue (pitches from a `metro`): `clear` twice, each with two notes pending.
# Not here: `stop` on the queue, a `flush` of its pipe (a metro-fed one the queue cannot bound; with more than one
# note pending its slot order is not Pd's newest first).
pcmeth_h_mkqueue-libpd pcmeth_h_mkqueue-pdlang: golden/libpd/pcmeth_h_mkqueue.out
	exact $@ $^
	trace $@ $^

# On the run-time queue: `ft1` with no argument and `ft1 foo` into a `delay` (then a bang), into a running `metro` and
# into a `line` between `ft1 40` and a target: each is Pd's "bad arguments for message 'ft1' to object '<class>'"
# post, and the delay time, the period and the ramp time stay as they were.
pcmeth_i_ft1bad-libpd pcmeth_i_ft1bad-pdlang: golden/libpd/pcmeth_i_ft1bad.out
	exact $@ $^
	trace $@ $^

# On the timed path: `delay`'s `ft1` with no argument (Pd's post), then `ft1 20`, then `ft1 foo` (the post), then a
# bang (at 20 ms); `timer`: a bang, then `bang2` into its left inlet after 50 ms.
pcmeth_j_ft1timed-libpd pcmeth_j_ft1timed-pdlang: golden/libpd/pcmeth_j_ft1timed.out
	exact $@ $^
	trace $@ $^
