# Pd's garray method `normalize` (src/g_array.c at f009fd8d: garray_normalize) sent to an `#X array` at run time, a
# delay after load, which libpd and pdlang mode run on the table's run-time queue cells when the message arrives
# (docs/DESIGN-control-runtime.md, "A run-time `normalize` of a table"). The table's load-time `sinesum` is folded into
# its points first (garrload.mk). Each patch reads the table with `phasor~ -> *~ 64 -> +~ 1 -> tabread4~` into both
# `dac~` channels; each row checks the audio and the trace in libpd and pdlang mode vs libpd.

# `normalize 0.5` 5 ms after load (loadbang -> delay); the same with an `[r pin]` into the delay (the events send
# `pin`) and `normalize` with no argument (Pd's factor 1).
garrrt_norm-libpd garrrt_norm-pdlang: golden/libpd/garrrt_norm.out
	exact $@ $^
	trace $@ $^

garrrt_pin-libpd garrrt_pin-pdlang: golden/libpd/garrrt_pin.out
	exact $@ $^
	trace $@ $^

# A run-time `tabwrite` of 3 at point 40, then `normalize 0.5`, then 10 ms later `normalize 2`; point 40 printed after
# each normalize.
garrrt_twice-libpd garrrt_twice-pdlang: golden/libpd/garrrt_twice.out
	exact $@ $^
	trace $@ $^

# A run-time factor: the host floats 0.5, 2, 0 and -3 into `[r nf] -> [t b f]`, its float to `[; tq normalize $1(`
# (garrrt_host) or to `[normalize $1( -> [s tq]` (garrrt_relay), then point 40 printed; 0 and -3 are Pd's factor 1.
garrrt_host-libpd garrrt_host-pdlang: golden/libpd/garrrt_host.out
	exact $@ $^
	trace $@ $^

garrrt_relay-libpd garrrt_relay-pdlang: golden/libpd/garrrt_relay.out
	exact $@ $^
	trace $@ $^
