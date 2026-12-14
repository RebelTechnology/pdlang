# Vanilla `savestate` (src/g_readwrite.c:20-88 at f009fd8d) in libpd and pdlang mode, in a patch that is never saved:
# its read-time replay. An `#A saved <atoms>` record after an abstraction instance's box in its parent file is the
# instance canvas's `saved` method (`canvas_saved`): each `savestate` of the canvas, and of its sub-patches that are
# not abstractions, sends the atoms from its list outlet as the file is read, before any loadbang. The bang outlet
# fires only while the parent is saved: never. A list (or a bang, a float, a symbol) into the box posts Pd's
# `savestate: ignoring message sent when not saving parent`, another selector `savestate: no method for '<sel>'`.
# Each patch plays an `osc~` into the `dac~`; each row checks the audio and the trace, posts included, vs libpd.
# hvcc mode refuses the class (hvcc has no `savestate`: ERROR_UNKNOWN_OBJECT).

# One instance and its two records (a list of numbers, one led by a symbol), before the instance's and the root's
# loadbangs; its bang outlet is wired (a `never-fires` warning).
pvss_a-libpd pvss_a-pdlang: golden/libpd/pvss_a.out
	exact $@ $^
	trace $@ $^

# The same instance with no record: it sends nothing.
pvss_b_none-libpd pvss_b_none-pdlang: golden/libpd/pvss_b_none.out
	exact $@ $^
	trace $@ $^

# Two instances, each with its own records (the first's after another box, which `#A` does not name).
pvss_c_two-libpd pvss_c_two-pdlang: golden/libpd/pvss_c_two.out
	exact $@ $^
	trace $@ $^

# Three `savestate`s of one instance (one in a sub-patch, between the other two): each record to all three in the
# canvas's order; a nested instance's own record, read with the abstraction's file, first.
pvss_d_sub-libpd pvss_d_sub-pdlang: golden/libpd/pvss_d_sub.out
	exact $@ $^
	trace $@ $^

# At load: `foo 1`, a float, a bang and a list into a root `savestate` (the two posts).
pvss_e_in-libpd pvss_e_in-pdlang: golden/libpd/pvss_e_in.out
	exact $@ $^
	trace $@ $^

# On the run-time queue: host messages into a root `savestate` (a bang, a list, a float, `foo 1`, a symbol), beside
# an instance's replay.
pvss_f_q-libpd pvss_f_q-pdlang: golden/libpd/pvss_f_q.out
	exact $@ $^
	trace $@ $^
