# Signal writers and receives inside a `switch~` canvas that does not reblock (lower/switch.rs,
# docs/DESIGN-control-runtime.md section "switch~"), in libpd and pdlang mode vs libpd. Each patch's canvas is switched
# on at load, off at 50 ms, on at 400 ms, off at 700 ms and on at 760 ms by `del` bangs into its control inlet; while
# off Pd skips the canvas's DSP code: a `tabsend~` or `s~` leaves its table or buffer as the last tick on wrote it (its
# readers repeat that block), a `throw~` adds nothing to its `catch~`, and an `r~` / `tabreceive~` there reads nothing
# while the writers it reads, outside the canvas, run on. Same row form as signal.mk: each row checks the audio and the
# print trace.

# tabsend~: one table read by a root tabreceive~ Pd runs after the canvas, one by a reader it runs before.
sws_a_tab-libpd sws_a_tab-pdlang: golden/libpd/sws_a_tab.out
	exact $@ $^
	trace $@ $^

# s~: read by two root r~, one created before the canvas and one after.
sws_b_send-libpd sws_b_send-pdlang: golden/libpd/sws_b_send.out
	exact $@ $^
	trace $@ $^

# throw~: into a root catch~ created before the canvas and one created after, each also fed by a root throw~.
sws_c_throw-libpd sws_c_throw-pdlang: golden/libpd/sws_c_throw.out
	exact $@ $^
	trace $@ $^

# r~ of a root s~ and tabreceive~ of a root tabsend~ inside the canvas, whose root oscillators nothing else reads.
sws_d_recv-libpd sws_d_recv-pdlang: golden/libpd/sws_d_recv.out
	exact $@ $^
	trace $@ $^

# print~: banged while on and while off (Pd posts a block banged while off at the first tick on again).
sws_e_print-libpd sws_e_print-pdlang: golden/libpd/sws_e_print.out
	exact $@ $^
	trace $@ $^
