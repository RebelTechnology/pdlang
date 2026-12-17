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
