# A `tabosc4~` / `tabplay~` over a table that a control `tabwrite` writes at run time. hvcc's `cTabwrite` writes the
# HvTable its `tabosc4~` reads, so hvcc mode's `tabosc4~` reads the run-time queue's cells of the table, vs hvcc's own
# C. hvcc mode lowers `tabplay~` as Pd's class (a vanilla row of docs/DESIGN-compat.md), so its hvcc-mode row is
# judged against the libpd golden, as tests/cases/tabsig.mk's are. Pd's readers read the array the `tabwrite`
# writes: the same patches vs libpd. Each row is judged on its audio (`exact`) and its trace (`trace`). No patch has
# `noise~`, `random`, `adc~` or host events.

# A loadbang metro 3 counter writes `value * 0.1` at index `% 8` of an 8-point table, read by `[tabosc4~ tq]` at
# 200 Hz (a `[200(` from the loadbang).
hvtabo_osc-hvcc: golden/hvcc/hvtabo_osc.out
	exact $@ $^
	trace $@ $^

# Pd's tabosc4~ refuses the 8-point table (not 2^k + 3 points): it outputs zeros and posts the error line, which
# pdlang does not post (tests/cases/tabsig.mk's p148g_sizes rows).
hvtabo_osc-libpd: golden/libpd/hvtabo_osc.out
	exact $@ $^
	trace-except $@ $^ "not a power of 2 plus three"

# The same over an 11-point table (2^3 + 3 points: Pd's tabosc4~ reads it; it refuses hvtabo_osc's 8 points).
hvtabo_osc11-hvcc: golden/hvcc/hvtabo_osc11.out
	exact $@ $^
	trace $@ $^

hvtabo_osc11-libpd: golden/libpd/hvtabo_osc11.out
	exact $@ $^
	trace $@ $^

# Only loadbang writes the table: `[t b b]` sets the index to 0, then `[delay 4] -> [0.7(` writes point 0 of an
# 11-point table, read by `[tabosc4~ tq]` at 200 Hz.
hvtabo_oscdel-hvcc: golden/hvcc/hvtabo_oscdel.out
	exact $@ $^
	trace $@ $^

hvtabo_oscdel-libpd: golden/libpd/hvtabo_oscdel.out
	exact $@ $^
	trace $@ $^

# The same with no `delay`: the write runs at load, before the first sample.
hvtabo_osclb-hvcc: golden/hvcc/hvtabo_osclb.out
	exact $@ $^
	trace $@ $^

hvtabo_osclb-libpd: golden/libpd/hvtabo_osclb.out
	exact $@ $^
	trace $@ $^

# No message into `[tabosc4~ tq]` (0 Hz, phase 0): `[t b b b b]` writes 0.7 at points 0 and 1 at load (hvcc's reader
# reads point 0 there, Pd's point 1). Only the table's cells take the patch to the run-time queue.
hvtabo_osc0-hvcc: golden/hvcc/hvtabo_osc0.out
	exact $@ $^
	trace $@ $^

hvtabo_osc0-libpd: golden/libpd/hvtabo_osc0.out
	exact $@ $^
	trace $@ $^

# The same counter, the table played by `[tabplay~ tq]`, which a loadbang `[metro 1]` restarts every millisecond.
hvtabo_play-hvcc hvtabo_play-libpd: golden/libpd/hvtabo_play.out
	exact $@ $^
	trace $@ $^

# Only loadbang writes the table and starts the play: `[t b b b]` sets the index to 0, writes 0.7 at point 0, then
# bangs `[tabplay~ tq]`.
hvtabo_playlb-hvcc hvtabo_playlb-libpd: golden/libpd/hvtabo_playlb.out
	exact $@ $^
	trace $@ $^

# The same, the write and the play deferred by `[delay 4]`.
hvtabo_playdel-hvcc hvtabo_playdel-libpd: golden/libpd/hvtabo_playdel.out
	exact $@ $^
	trace $@ $^
