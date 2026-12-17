# A `switch~` canvas inside another `switch~` canvas, neither reblocking (lower/switch.rs, docs/DESIGN-control-runtime.md
# section "switch~"), in libpd and pdlang mode vs libpd. Pd's `block_prolog` skips an off canvas's code with every
# canvas inside it, so an inner canvas runs only while each switch around it is on, and its state holds otherwise:
# the first tick on again goes on where the last tick on left it. Unless a row says otherwise, each canvas's switch~
# takes an `[inlet]`: both on at load, inner off at 100 ms, outer off at 200 ms, inner on at 300 ms (outer still off),
# outer on at 400 ms, inner off at 600 ms, outer off at 700 ms, outer on at 800 ms (inner still off), inner on at
# 900 ms. The frequencies' phases at those ticks are no whole cycles. Same row form as signal.mk: each row checks the
# audio and the print trace.

# phasor~ 77.7 in the inner canvas (L), phasor~ 33.3 in the outer (R).
swn_a_phasor-libpd swn_a_phasor-pdlang: golden/libpd/swn_a_phasor.out
	exact $@ $^
	trace $@ $^

# A root phasor~ through both canvases' inlet~s into the inner's lop~ 300, times a line~ ramp from load (L).
swn_b_lop-libpd swn_b_lop-pdlang: golden/libpd/swn_b_lop.out
	exact $@ $^
	trace $@ $^

# Three canvases deep, each switched apart, one by a `-3` (any non-zero float turns a switch~ on).
swn_c_three-libpd swn_c_three-pdlang: golden/libpd/swn_c_three.out
	exact $@ $^
	trace $@ $^

# The inner switch~ driven from inside the outer canvas (its own loadbang and dels), the outer from the root.
swn_d_local-libpd swn_d_local-pdlang: golden/libpd/swn_d_local.out
	exact $@ $^
	trace $@ $^

# Both switch~es driven by host floats into root receives through `[f]`s.
swn_e_host-libpd swn_e_host-pdlang: golden/libpd/swn_e_host.out
	exact $@ $^
	trace $@ $^

# A line~ and a vline~ in the inner canvas: ramps from load, targets sent while only the outer is off, a jump and
# a delayed segment sent while the inner is off.
swn_f_line-libpd swn_f_line-pdlang: golden/libpd/swn_f_line.out
	exact $@ $^
	trace $@ $^

# A delwrite~ with its delread~ in the inner canvas (L), and a delread~ there of a root line (R).
swn_g_delay-libpd swn_g_delay-pdlang: golden/libpd/swn_g_delay.out
	exact $@ $^
	trace $@ $^

# A tabwrite~ in the inner canvas banged while it is on, while only it is off and while only the outer is off, read
# by a root tabread~.
swn_h_tabwrite-libpd swn_h_tabwrite-pdlang: golden/libpd/swn_h_tabwrite.out
	exact $@ $^
	trace $@ $^

# The inner canvas off from load until 400 ms, its line~ ramp sent at load; the outer off from 600 ms to 800 ms.
swn_i_offload-libpd swn_i_offload-pdlang: golden/libpd/swn_i_offload.out
	exact $@ $^
	trace $@ $^
