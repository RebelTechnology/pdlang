# A `loadbang` sent to a `[pd]` sub-patch's name in libpd and pdlang mode. Each Pd canvas binds `pd-<its name>`
# (src/g_canvas.c `canvas_bind` at f009fd8d); the canvas's `loadbang` method, `canvas_loadbang`, loadbangs its
# abstraction instances first, then its sub-patches, then its own boxes, so each `[loadbang]` inside fires again, in
# that order, when the message is sent. hvcc mode reads no canvas name, so no hvcc row.

# pclb_msg: the root's `[loadbang] -> [; pd-inner loadbang(`, a `[pd inner]` holding `loadbang -> [f 3] -> print`:
# the print at load, then again (the static schedule).
pclb_msg-libpd pclb_msg-pdlang: golden/libpd/pclb_msg.out
	exact $@ $^
	trace $@ $^

# pclb_send: the same through `[loadbang( -> [s pd-inner]`.
pclb_send-libpd pclb_send-pdlang: golden/libpd/pclb_send.out
	exact $@ $^
	trace $@ $^

# pclb_nest: `; pd-outer loadbang` into a `[pd outer]` holding its own loadbang, a `[pd deep]` with one, and an
# abstraction instance `[pclb_nestx]` whose loadbang feeds two prints: the instance's first, then the sub-patch's,
# then the canvas's own.
pclb_nest-libpd pclb_nest-pdlang: golden/libpd/pclb_nest.out
	exact $@ $^
	trace $@ $^

# pclb_two: `; pd-a loadbang; pd-b loadbang` to a `[pd a]` and two `[pd b]`: the `[pd b]` bound last takes it first.
pclb_two-libpd pclb_two-pdlang: golden/libpd/pclb_two.out
	exact $@ $^
	trace $@ $^

# pclb_rt: host bangs on `[r pin]` into `[loadbang( -> [s pd-inner]`, whose loadbang drives a counter into a print:
# the counter steps at load and at each bang (the run-time queue).
pclb_rt-libpd pclb_rt-pdlang: golden/libpd/pclb_rt.out
	exact $@ $^
	trace $@ $^
