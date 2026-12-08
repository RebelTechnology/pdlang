# A `delay` / `del` / `metro` / `timer` whose creation tempo is followed by the unit name `ms`, in libpd and pdlang
# mode against vanilla Pd. `parsetimeunits` (src/x_time.c:17-61 at f009fd8d) knows `msec` and `millisecond`, not
# `ms`: it posts `ms: unknown time unit` and sets the clock unit to 1 ms, so the clock runs in plain milliseconds.
# pdlang builds each box as Pd creates it and does not make the creation post: every row is `trace-except` with that
# post. Each patch plays an `osc~` into the `dac~`.
#
# - tmms_d1_delms_st: loadbang -> `[delay 10 2 ms]` -> `[print D]`, on the static loadbang schedule (an idle
#   `[r pin]`).
# - tmms_d2_delms_q: the same from an `[r pin]` into the delay (the host bangs `pin` at frame 0), on the run-time
#   queue.
# - tmms_d3_delaliasms_q: tmms_d2 with the alias, `[del 10 2 ms]`.
# - tmms_d4_delmsfloat_q: `[r pin]` -> `[20(` -> `[delay 10 3 ms]`: the float sets the time, 20 ms.
# - tmms_m1_metroms_q: `[r pin]` starts `[metro 10 2 ms]` (a counter into `[print M]`) and a `[delay 45]` that stops
#   it.
# - tmms_m2_metroms_lb: the same from a loadbang (an idle `[r pin]`).
# - tmms_t1_timerms_q: `[r pin]` resets `[timer 2 ms]` and starts a `[delay 20]` into its right inlet -> `[print T]`.

tmms_d1_delms_st-libpd tmms_d1_delms_st-pdlang: golden/libpd/tmms_d1_delms_st.out
	exact $@ $^
	trace-except $@ $^ 'ms: unknown time unit$$'

tmms_d2_delms_q-libpd tmms_d2_delms_q-pdlang: golden/libpd/tmms_d2_delms_q.out
	exact $@ $^
	trace-except $@ $^ 'ms: unknown time unit$$'

tmms_d3_delaliasms_q-libpd tmms_d3_delaliasms_q-pdlang: golden/libpd/tmms_d3_delaliasms_q.out
	exact $@ $^
	trace-except $@ $^ 'ms: unknown time unit$$'

tmms_d4_delmsfloat_q-libpd tmms_d4_delmsfloat_q-pdlang: golden/libpd/tmms_d4_delmsfloat_q.out
	exact $@ $^
	trace-except $@ $^ 'ms: unknown time unit$$'

tmms_m1_metroms_q-libpd tmms_m1_metroms_q-pdlang: golden/libpd/tmms_m1_metroms_q.out
	exact $@ $^
	trace-except $@ $^ 'ms: unknown time unit$$'

tmms_m2_metroms_lb-libpd tmms_m2_metroms_lb-pdlang: golden/libpd/tmms_m2_metroms_lb.out
	exact $@ $^
	trace-except $@ $^ 'ms: unknown time unit$$'

tmms_t1_timerms_q-libpd tmms_t1_timerms_q-pdlang: golden/libpd/tmms_t1_timerms_q.out
	exact $@ $^
	trace-except $@ $^ 'ms: unknown time unit$$'
