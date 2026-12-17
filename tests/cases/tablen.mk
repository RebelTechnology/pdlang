# An `#X array` saved with fewer values than its size keeps its size in Pd, the points past the values 0
# (`graph_array` / `garray_list`, src/g_array.c at f009fd8d): one of 100 points holding 1..10 read by `tabread~` and
# `tabread4~`, by `tabplay~`, and by the control `tabread`, `array size` and `array get` at load and from a host bang
# into `r go` (the run-time queue); a `tabread~` and a control `tabread` of one short array. Pd's other sizing rules
# over the same readers: a saved size of 0 is 100 points, and the values past the size are dropped. Each row checks
# the audio and the trace in libpd and pdlang mode vs libpd.

ptln_rd-libpd ptln_rd-pdlang: golden/libpd/ptln_rd.out
	exact $@ $^
	trace $@ $^

ptln_play-libpd ptln_play-pdlang: golden/libpd/ptln_play.out
	exact $@ $^
	trace $@ $^

ptln_ctl-libpd ptln_ctl-pdlang: golden/libpd/ptln_ctl.out
	exact $@ $^
	trace $@ $^

ptln_q-libpd ptln_q-pdlang: golden/libpd/ptln_q.out
	exact $@ $^
	trace $@ $^

ptln_ctlsig-libpd ptln_ctlsig-pdlang: golden/libpd/ptln_ctlsig.out
	exact $@ $^
	trace $@ $^

ptln_sz0-libpd ptln_sz0-pdlang: golden/libpd/ptln_sz0.out
	exact $@ $^
	trace $@ $^

ptln_long-libpd ptln_long-pdlang: golden/libpd/ptln_long.out
	exact $@ $^
	trace $@ $^

# A `table t [SIZE]` holds the points Pd's `table_donew` (src/x_array.c at f009fd8d) makes: a size truncated toward
# zero, 100 points when it is absent or below 1. `ptln_tbs_*`: a control `tabread` at load and `tabread~`s at points 1
# and 150 of an unwritten table, added to a tone; `ptln_tbq_*`: the table filled with `const 0.5` at load, read by a
# control `tabread` (points 1 and 150), `array size`, a `tabread~` and a `tabplay~` banged at load. Each at no size,
# 0, -3 and 2.7.

ptln_tbs_none-libpd ptln_tbs_none-pdlang: golden/libpd/ptln_tbs_none.out
	exact $@ $^
	trace $@ $^

ptln_tbs_zero-libpd ptln_tbs_zero-pdlang: golden/libpd/ptln_tbs_zero.out
	exact $@ $^
	trace $@ $^

ptln_tbs_neg-libpd ptln_tbs_neg-pdlang: golden/libpd/ptln_tbs_neg.out
	exact $@ $^
	trace $@ $^

ptln_tbs_frac-libpd ptln_tbs_frac-pdlang: golden/libpd/ptln_tbs_frac.out
	exact $@ $^
	trace $@ $^

ptln_tbq_none-libpd ptln_tbq_none-pdlang: golden/libpd/ptln_tbq_none.out
	exact $@ $^
	trace $@ $^

ptln_tbq_zero-libpd ptln_tbq_zero-pdlang: golden/libpd/ptln_tbq_zero.out
	exact $@ $^
	trace $@ $^

ptln_tbq_neg-libpd ptln_tbq_neg-pdlang: golden/libpd/ptln_tbq_neg.out
	exact $@ $^
	trace $@ $^

ptln_tbq_frac-libpd ptln_tbq_frac-pdlang: golden/libpd/ptln_tbq_frac.out
	exact $@ $^
	trace $@ $^
