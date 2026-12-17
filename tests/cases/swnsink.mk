# Signal writers, receives, `print~`, the signal -> control objects and `catch~` inside a `switch~` canvas nested in
# another `switch~` canvas, neither reblocking (lower/switch.rs, docs/DESIGN-control-runtime.md section "switch~"), in
# libpd and pdlang mode vs libpd. Pd's `block_prolog` skips an off canvas's code with every canvas inside it, so each
# box of the inner canvas runs only while both switches are on: a `tabsend~` or `s~` leaves its last block, a
# `throw~` adds nothing, a receive reads nothing, a `print~` posts nothing, a `snapshot~` keeps its last value, an
# `env~` or `threshold~` freezes, and a `catch~`'s bus piles up, until the first tick both are on again. Unless a row
# says otherwise, host floats switch the canvases through `[r swo] -> [f]` (outer) and `[r swi] -> [f]` (inner): both
# on at load, inner off at 100 ms, outer off at 200 ms, inner on at 300 ms (outer still off), outer on at 400 ms,
# inner off at 600 ms, outer off at 700 ms, outer on at 800 ms (inner still off), inner on at 900 ms. The
# frequencies' phases at those ticks are no whole cycles. Same row form as signal.mk: each row checks the audio and
# the print trace.

# tabsend~ and s~ in the inner canvas, read by a root tabreceive~ created after the canvases (L) and a root r~
# created before them (R): the last block held while either switch is off.
swk_a_tab-libpd swk_a_tab-pdlang: golden/libpd/swk_a_tab.out
	exact $@ $^
	trace $@ $^

# throw~ in the inner canvas into a root catch~ also fed by a root throw~ (L); send~ in the inner canvas read by a
# root receive~ (R).
swk_b_throw-libpd swk_b_throw-pdlang: golden/libpd/swk_b_throw.out
	exact $@ $^
	trace $@ $^

# A receive~ of a root send~ (L), an r~ of a root s~ plus a tabreceive~ of a root tabsend~ (R), in the inner canvas.
swk_c_recv-libpd swk_c_recv-pdlang: golden/libpd/swk_c_recv.out
	exact $@ $^
	trace $@ $^

# print~ in the inner canvas banged by the host while both are on, while only the inner is off, while both are off
# and while only the outer is off.
swk_d_print-libpd swk_d_print-pdlang: golden/libpd/swk_d_print.out
	exact $@ $^
	trace $@ $^

# snapshot~ of a phasor~ 3.7 in the inner canvas banged by the host every 52 ms, through every switch state.
swk_e_snap-libpd swk_e_snap-pdlang: golden/libpd/swk_e_snap.out
	exact $@ $^
	trace $@ $^

# env~ 256 128 of an osc~ in the inner canvas: its periods across every off span.
swk_f_env-libpd swk_f_env-pdlang: golden/libpd/swk_f_env.out
	exact $@ $^
	trace $@ $^

# threshold~ 0.6 30 0.3 30 of a phasor~ 4.3 in the inner canvas: its crossings and dead time across the off spans.
swk_g_thr-libpd swk_g_thr-pdlang: golden/libpd/swk_g_thr.out
	exact $@ $^
	trace $@ $^

# catch~ in the inner canvas fed by root throw~s created before and after the canvases: the bus piles up over each
# off span, a span with only the outer switch off included.
swk_h_catch-libpd swk_h_catch-pdlang: golden/libpd/swk_h_catch.out
	exact $@ $^
	trace $@ $^

# catch~ in the inner canvas fed by throw~s of its own canvas created before it and after it, and by a root throw~.
swk_i_own-libpd swk_i_own-pdlang: golden/libpd/swk_i_own.out
	exact $@ $^
	trace $@ $^

# Three canvases deep, each switched apart by host floats (`swa`, `swb`, `swc`, outermost first): in the innermost an
# s~ read by a root r~, a catch~ of a root throw~ and a print~ banged by the host.
swk_j_three-libpd swk_j_three-pdlang: golden/libpd/swk_j_three.out
	exact $@ $^
	trace $@ $^
