# `line~` inside a `switch~` canvas that does not reblock (lower/switch.rs, docs/DESIGN-control-runtime.md section
# "switch~"), in libpd and pdlang mode vs libpd. Each patch's canvas holds `[inlet] -> [line~] -> [outlet~]` and an
# `[inlet] -> [switch~]`; it is switched on at load and off and on again by `del` bangs. Pd's `line~` takes its
# messages whether or not its canvas runs, and only its perform, skipped while the canvas is off, starts a pending
# ramp and steps it: a ramp freezes while off, a target sent then starts its whole ramp at the first tick on again,
# a time-0 jump or a `stop` sets its value at once. Same row form as signal.mk: each row checks the audio and the
# print trace.

# A 500 ms ramp from load, frozen from 100 ms to 300 ms.
swl_a_ramp-libpd swl_a_ramp-pdlang: golden/libpd/swl_a_ramp.out
	exact $@ $^
	trace $@ $^

# A ramp's target sent while off: the ramp starts at the first tick on, from the value the first one froze at.
swl_b_target-libpd swl_b_target-pdlang: golden/libpd/swl_b_target.out
	exact $@ $^
	trace $@ $^

# A time-0 jump while off: the first tick on outputs the jump's value; a ramp from there later.
swl_c_jump-libpd swl_c_jump-pdlang: golden/libpd/swl_c_jump.out
	exact $@ $^
	trace $@ $^

# `stop` while off: the first tick on holds the value the ramp froze at; a ramp from there later.
swl_d_stop-libpd swl_d_stop-pdlang: golden/libpd/swl_d_stop.out
	exact $@ $^
	trace $@ $^

# The same messages on the run-time queue (the dels start from the host's `pin`): a target, a `stop` and a jump, each
# sent while off.
swl_e_queue-libpd swl_e_queue-pdlang: golden/libpd/swl_e_queue.out
	exact $@ $^
	trace $@ $^

# The swl_f-h rows: a `catch~` fed by a `throw~` (of an `osc~ 330`) of its own switched canvas, on at load, off at
# 50 ms and on at 120 ms by `[inlet] -> [switch~]`. That `throw~` adds into the bus only while the canvas runs; Pd's
# DSP order decides whether the `catch~` reads it in the same block or the next one.
# The throw~ created after the catch~ (read in the same block), and a root throw~ (of a phasor~ 220) that keeps
# adding while off: the first block on again outputs the pile-up.
swl_f_catch-libpd swl_f_catch-pdlang: golden/libpd/swl_f_catch.out
	exact $@ $^
	trace $@ $^

# The own-canvas throw~ alone, created after the catch~: read in the same block, nothing left in the bus while off.
swl_g_catchown-libpd swl_g_catchown-pdlang: golden/libpd/swl_g_catchown.out
	exact $@ $^
	trace $@ $^

# The own-canvas throw~ alone, created before the catch~: read in the next block, so the block it threw in the last
# tick on stays in the bus and comes out in the first tick on again.
swl_h_catchnext-libpd swl_h_catchnext-pdlang: golden/libpd/swl_h_catchnext.out
	exact $@ $^
	trace $@ $^
