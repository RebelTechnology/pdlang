# A control send a scheduled dispatch reaches, on the static loadbang schedule in libpd and pdlang mode
# (docs/DESIGN-control-runtime.md, "A control send at a scheduled dispatch"): an `[s NAME]` or a message box's `;` part
# to a literal name that a `del` bang or a control `line`'s grain tick reaches delivers to the receives of that name
# at the dispatch's time, in Pd's binding order, and what they reach is folded there. Each patch drives an `osc~`'s
# frequency into both `dac~` channels and prints the values; each row checks the audio and the trace in libpd and
# pdlang mode vs libpd. Same row form as deldval.mk.

# A del bang into `[5(` -> `[s]`; into a `;` part; two dels into a counter `[f]` -> `[+ 1]` -> `[s]` with two receives.
pdelsend_a_dels-libpd pdelsend_a_dels-pdlang: golden/libpd/pdelsend_a_dels.out
	exact $@ $^
	trace $@ $^

pdelsend_c_semi-libpd pdelsend_c_semi-pdlang: golden/libpd/pdelsend_c_semi.out
	exact $@ $^
	trace $@ $^

pdelsend_d_fsend-libpd pdelsend_d_fsend-pdlang: golden/libpd/pdelsend_d_fsend.out
	exact $@ $^
	trace $@ $^

# A control line's grain ticks into `[s]`; three receives of one name, each into a print (the receive created last
# first); a receive with a sender at the loadbang instant and another a del bang reaches.
pdelsend_l_line-libpd pdelsend_l_line-pdlang: golden/libpd/pdelsend_l_line.out
	exact $@ $^
	trace $@ $^

pdelsend_o_order-libpd pdelsend_o_order-pdlang: golden/libpd/pdelsend_o_order.out
	exact $@ $^
	trace $@ $^

pdelsend_h_load-libpd pdelsend_h_load-pdlang: golden/libpd/pdelsend_h_load.out
	exact $@ $^
	trace $@ $^
