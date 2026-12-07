# A control object whose outlet is connected to one of its own inlets, in libpd and pdlang mode (docs/DESIGN-control.md,
# "Self-connections"). Pd appends each connection to its outlet's list (src/m_obj.c:694-702 at f009fd8d,
# `obj_connect`), so the outlet sends along the self-connection in the order the connections were made: a message
# into a cold inlet only stores, one into the hot inlet runs the object again. hvcc mode refuses these shapes (hvcc
# fails at generation; tests/cases/hvrefused.mk's j5x_selfcold_hvcc_crash-hvcc). Each patch plays a tone into both
# `dac~` channels; each row checks the audio and the trace in libpd and pdlang mode vs libpd.

# On the static loadbang schedule: the census patch's shape (`+ 1`'s outlet into its right inlet among other
# connections), `* 2` into its right inlet, value objects (`f`, `int`) into their right inlet, the self-connection
# before or after a connection that re-enters the hot inlet, and a hot-inlet self-connection that ends (`change`).
slc_a_j5x-libpd slc_a_j5x-pdlang: golden/libpd/slc_a_j5x.out
	exact $@ $^
	trace $@ $^

slc_b_mulcold-libpd slc_b_mulcold-pdlang: golden/libpd/slc_b_mulcold.out
	exact $@ $^
	trace $@ $^

slc_c_fcold-libpd slc_c_fcold-pdlang: golden/libpd/slc_c_fcold.out
	exact $@ $^
	trace $@ $^

slc_d_order-libpd slc_d_order-pdlang: golden/libpd/slc_d_order.out
	exact $@ $^
	trace $@ $^

slc_e_hotchange-libpd slc_e_hotchange-pdlang: golden/libpd/slc_e_hotchange.out
	exact $@ $^
	trace $@ $^

# On the run-time queue (a `metro` the host starts through `[r pin]`, the patch's .events file): `+ 1` and `* 1.5`
# into their right inlet, an `f` into its right inlet before or after its `+ 1` counter, and `list split 1`'s
# middle outlet into its own left inlet (a hot-inlet self-connection that ends with the list).
slc_f_qbinop-libpd slc_f_qbinop-pdlang: golden/libpd/slc_f_qbinop.out
	exact $@ $^
	trace $@ $^

slc_g_qforder-libpd slc_g_qforder-pdlang: golden/libpd/slc_g_qforder.out
	exact $@ $^
	trace $@ $^

slc_h_qdrip-libpd slc_h_qdrip-pdlang: golden/libpd/slc_h_qdrip.out
	exact $@ $^
	trace $@ $^

# On the run-time queue, `+ 1`'s outlet into its own left inlet: a loop that never ends, each pass one more of Pd's
# nested outlet calls, so each metro tick recurses to Pd's limit (STACKITER, src/m_obj.c:357-387) and posts
# `error: stack overflow` once (`outlet_stackerror`). hvcc fails at generation on it; hvcc mode refuses it.
slc_i_qhotloop-libpd slc_i_qhotloop-pdlang: golden/libpd/slc_i_qhotloop.out
	exact $@ $^
	trace $@ $^
