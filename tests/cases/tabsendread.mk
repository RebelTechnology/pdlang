# A control `tabread` of a table one `tabsend~` writes, in libpd and pdlang mode vs libpd: Pd's `tabsend_perform`
# stores min(N, points) samples of its input from point 0 at each run of its canvas (a `PD_BIGORSMALL` sample as 0),
# the points from there on keep their values, and the `tabread` reads the table at message time, between DSP ticks.
# At the root (N = 64) over tables of 64, 200 and 40 points, a flushed input, a reader before the first run and a `$0`
# name; in a `block~ 256 4 1` canvas with a `bang~` reader there, the blur's `bang~ -> until` frame loop, a reader at the
# root, tables of 600 and 100 points. Each row checks the audio and the print trace. Same row form as signal.mk.

tsr_root-libpd tsr_root-pdlang: golden/libpd/tsr_root.out
	exact $@ $^
	trace $@ $^

tsr_rlong-libpd tsr_rlong-pdlang: golden/libpd/tsr_rlong.out
	exact $@ $^
	trace $@ $^

tsr_rshort-libpd tsr_rshort-pdlang: golden/libpd/tsr_rshort.out
	exact $@ $^
	trace $@ $^

tsr_flush-libpd tsr_flush-pdlang: golden/libpd/tsr_flush.out
	exact $@ $^
	trace $@ $^

tsr_load-libpd tsr_load-pdlang: golden/libpd/tsr_load.out
	exact $@ $^
	trace $@ $^

tsr_dollar-libpd tsr_dollar-pdlang: golden/libpd/tsr_dollar.out
	exact $@ $^
	trace $@ $^

tsr_blk-libpd tsr_blk-pdlang: golden/libpd/tsr_blk.out
	exact $@ $^
	trace $@ $^

tsr_bloop-libpd tsr_bloop-pdlang: golden/libpd/tsr_bloop.out
	exact $@ $^
	trace $@ $^

tsr_bout-libpd tsr_bout-pdlang: golden/libpd/tsr_bout.out
	exact $@ $^
	trace $@ $^

tsr_blong-libpd tsr_blong-pdlang: golden/libpd/tsr_blong.out
	exact $@ $^
	trace $@ $^

tsr_bshort-libpd tsr_bshort-pdlang: golden/libpd/tsr_bshort.out
	exact $@ $^
	trace $@ $^
