# `tabsend~` / `tabreceive~` across block lengths, in libpd and pdlang mode vs libpd. Pd's `tabsend_perform` stores
# min(N, points) samples of its input from point 0 at each run of its canvas and `tabreceive_perform` copies
# min(N', points) at each run of its own (zeros after them), in the order of the whole patch's DSP sort, which walks
# its sources from the last created one. A `tabreceive~` in a plain sub-patch of a `block~ 128` / `block~ 256 2`
# canvas reads a table a root `tabsend~` writes: in txb_r128r the reblocked canvas (created after the sender's
# `osc~`, a source) runs first and copies the tick before's 64 points, the table's saved points after them (and before
# the sender's first tick); in txb_r256s the `osc~` is created after the canvas, so the sender runs first and the
# canvas copies the 64 points of the tick it runs in, the rest of a 192-point table unwritten. Each row checks the
# audio and the print trace. Same row form as signal.mk.

txb_r128r-libpd txb_r128r-pdlang: golden/libpd/txb_r128r.out
	exact $@ $^
	trace $@ $^

txb_r256s-libpd txb_r256s-pdlang: golden/libpd/txb_r256s.out
	exact $@ $^
	trace $@ $^
