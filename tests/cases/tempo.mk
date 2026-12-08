# A `delay` / `metro` / `timer` creation tempo with no time unit or an unknown unit name, in libpd and pdlang mode
# against vanilla Pd. `parsetimeunits` (src/x_time.c:17-61 at f009fd8d) posts `tempo setting needs time unit ('sec',
# 'samp', 'permin', etc.` for a missing unit and `<name>: unknown time unit` for a name it does not know, and sets the
# clock unit to 1 ms: the clock runs in plain milliseconds. pdlang builds each box as Pd creates it and does not make
# the creation post: every row is `trace-except` with that post. Each patch plays an `osc~` into the `dac~`.
#
# - tmun_d1_delnounit_st: loadbang -> `[delay 10 2]` -> `[print D]`, on the static loadbang schedule (an idle
#   `[r pin]`).
# - tmun_d2_delnounit_q: the same from an `[r pin]` into the delay (the host bangs `pin` at frame 0), on the run-time
#   queue.
# - tmun_d3_delunknown_st: tmun_d1 with `[delay 10 2 foo]`.
# - tmun_d4_delunknown_q: tmun_d2 with `[delay 10 2 foo]`.
# - tmun_m1_metronounit_q: `[r pin]` starts `[metro 10 3]` (a counter into `[print M]`) and a `[delay 50]` that stops
#   it.
# - tmun_m2_metrounknown_q: tmun_m1 with `[metro 10 2 perpersec]` (`per` then `persec`: an unknown name).
# - tmun_t1_timernounit_q: `[r pin]` resets `[timer 5]` and starts a `[delay 20]` into its right inlet -> `[print T]`.
# - tmun_t2_timerunknown_q: the same with `[timer 2 ms2]` and a `[delay 25]`.

tmun_d1_delnounit_st-libpd tmun_d1_delnounit_st-pdlang: golden/libpd/tmun_d1_delnounit_st.out
	exact $@ $^
	trace-except $@ $^ 'tempo setting needs time unit .*etc\.$$'

tmun_d2_delnounit_q-libpd tmun_d2_delnounit_q-pdlang: golden/libpd/tmun_d2_delnounit_q.out
	exact $@ $^
	trace-except $@ $^ 'tempo setting needs time unit .*etc\.$$'

tmun_d3_delunknown_st-libpd tmun_d3_delunknown_st-pdlang: golden/libpd/tmun_d3_delunknown_st.out
	exact $@ $^
	trace-except $@ $^ 'foo: unknown time unit$$'

tmun_d4_delunknown_q-libpd tmun_d4_delunknown_q-pdlang: golden/libpd/tmun_d4_delunknown_q.out
	exact $@ $^
	trace-except $@ $^ 'foo: unknown time unit$$'

tmun_m1_metronounit_q-libpd tmun_m1_metronounit_q-pdlang: golden/libpd/tmun_m1_metronounit_q.out
	exact $@ $^
	trace-except $@ $^ 'tempo setting needs time unit .*etc\.$$'

tmun_m2_metrounknown_q-libpd tmun_m2_metrounknown_q-pdlang: golden/libpd/tmun_m2_metrounknown_q.out
	exact $@ $^
	trace-except $@ $^ 'perpersec: unknown time unit$$'

tmun_t1_timernounit_q-libpd tmun_t1_timernounit_q-pdlang: golden/libpd/tmun_t1_timernounit_q.out
	exact $@ $^
	trace-except $@ $^ 'tempo setting needs time unit .*etc\.$$'

tmun_t2_timerunknown_q-libpd tmun_t2_timerunknown_q-pdlang: golden/libpd/tmun_t2_timerunknown_q.out
	exact $@ $^
	trace-except $@ $^ 'ms2: unknown time unit$$'
