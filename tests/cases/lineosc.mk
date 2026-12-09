# Long control `line` ramps (src/x_time.c:241-335 at f009fd8d, a 1 ms grain) into an oscillator's frequency in
# libpd and pdlang mode: each grain tick is a dispatch of the static loadbang schedule, and the dispatches of one
# shape share one dispatch case that reads each tick's frequency from a compile-time table
# (docs/DESIGN-control-runtime.md, "Long control `line` ramps"). Each row checks the audio and the trace in libpd
# and pdlang mode vs libpd. Same row form as linestatic.mk.

# A 1000-tick ramp into an `osc~`'s frequency; the same into a `phasor~`'s (a control-driven `phasor~` builds on
# the run-time queue).
plt_a_osc1000-libpd plt_a_osc1000-pdlang: golden/libpd/plt_a_osc1000.out
	exact $@ $^
	trace $@ $^

plt_b_phasor1000-libpd plt_b_phasor1000-pdlang: golden/libpd/plt_b_phasor1000.out
	exact $@ $^
	trace $@ $^

# Two ramps at once into two `osc~`s (their grain ticks interleave), and a 4000-tick ramp (the render holds its
# first second).
plt_c_twoosc-libpd plt_c_twoosc-pdlang: golden/libpd/plt_c_twoosc.out
	exact $@ $^
	trace $@ $^

plt_d_osc4000-libpd plt_d_osc4000-pdlang: golden/libpd/plt_d_osc4000.out
	exact $@ $^
	trace $@ $^
