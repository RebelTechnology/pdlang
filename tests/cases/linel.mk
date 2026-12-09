# Pd's control `line` (src/x_time.c:241-335 at f009fd8d) fed from another line's grain ticks on the static loadbang
# schedule in libpd and pdlang mode (docs/DESIGN-control-runtime.md, "Scope rule"): a tick's value into a line jumps
# it at the tick's time (no ramp time) or starts a ramp whose own ticks are scheduled dispatches, ordered with the
# first line's by Pd's scheduler. Each patch drives an `osc~`'s frequency or gain into both `dac~` channels and prints
# each line's values; each row checks the audio and the trace in libpd and pdlang mode vs libpd. Same row form as
# linestatic.mk.

# A line's ticks into a second line with no ramp time (a jump per tick); with a ramp time (`$1 25`), the second
# line's 7 ms ticks between the first's.
lnl_a_jump-libpd lnl_a_jump-pdlang: golden/libpd/lnl_a_jump.out
	exact $@ $^
	trace $@ $^

lnl_b_ramp-libpd lnl_b_ramp-pdlang: golden/libpd/lnl_b_ramp.out
	exact $@ $^
	trace $@ $^

# One line's ticks fanned out into two lines with their own ramp times and grains (ticks of one Pd time from both);
# a line's ticks into a `del`'s left inlet (each value restarts it), its bang ramping a second line; a line fed back
# into itself through `sel` and a `del` (the del's bang at the time of one of the line's ticks).
lnl_c_fanout-libpd lnl_c_fanout-pdlang: golden/libpd/lnl_c_fanout.out
	exact $@ $^
	trace $@ $^

lnl_d_del-libpd lnl_d_del-pdlang: golden/libpd/lnl_d_del.out
	exact $@ $^
	trace $@ $^

lnl_e_loop-libpd lnl_e_loop-pdlang: golden/libpd/lnl_e_loop.out
	exact $@ $^
	trace $@ $^
