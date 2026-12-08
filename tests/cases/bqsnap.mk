# Creation arguments vanilla Pd creates a box with and does not read as given, in libpd and pdlang mode against
# vanilla Pd. Pd's `sigbiquad_list` (src/d_filter.c:438-444 at f009fd8d) reads each `biquad~` coefficient with
# `atom_getfloatarg`, so a symbol is 0; `snapshot_tilde_new` (src/d_ctl.c:438, its class made with no argument types)
# reads no argument; `pd_typedmess` (src/m_class.c) passes a float 0 in the time-unit slot of `delay` / `metro` /
# `timer` as the empty symbol, which `parsetimeunits` (src/x_time.c:17-61) posts as `tempo setting needs time unit
# ('sec', 'samp', 'permin', etc.` and reads as 1 ms. pdlang builds each box as Pd creates it and does not make the
# creation post: the time-unit rows are `trace-except` with that post. Each patch plays an `osc~` into the `dac~`.
#
# - bqsn_b1_bqfoo: `osc~ 330 -> [biquad~ foo]` (every coefficient 0: silence) on the left, the `osc~` on the right.
# - bqsn_b2_bqfoo5: `osc~ 330 -> [biquad~ 0.5 0 1 0 foo]` (the fifth coefficient 0).
# - bqsn_s1_snapfoo_st: loadbang -> `[delay 10]` -> `[snapshot~ foo]` of a `sig~ 0.25` -> `[print S]`, on the static
#   loadbang schedule (an idle `[r pin]`).
# - bqsn_s2_snapfoo_q: the same with `[snapshot~ 1 bar]`, the delay started by an `[r pin]` (the host bangs `pin` at
#   frame 0), on the run-time queue.
# - bqsn_d1_delay0_st: loadbang -> `[delay 10 1 0]` -> `[print D]`, on the static loadbang schedule (an idle
#   `[r pin]`).
# - bqsn_d2_delay0_q: the same from an `[r pin]` into the delay, on the run-time queue.
# - bqsn_m1_metro0_q: `[r pin]` starts `[metro 7 1 0]` (a counter into `[print M]`) and a `[delay 100]` that stops it.
# - bqsn_t1_timer0_q: `[r pin]` resets `[timer 1 0]` and starts a `[delay 25]` into its right inlet -> `[print T]`.

bqsn_b1_bqfoo-libpd bqsn_b1_bqfoo-pdlang: golden/libpd/bqsn_b1_bqfoo.out
	exact $@ $^
	trace $@ $^

bqsn_b2_bqfoo5-libpd bqsn_b2_bqfoo5-pdlang: golden/libpd/bqsn_b2_bqfoo5.out
	exact $@ $^
	trace $@ $^

bqsn_s1_snapfoo_st-libpd bqsn_s1_snapfoo_st-pdlang: golden/libpd/bqsn_s1_snapfoo_st.out
	exact $@ $^
	trace $@ $^

bqsn_s2_snapfoo_q-libpd bqsn_s2_snapfoo_q-pdlang: golden/libpd/bqsn_s2_snapfoo_q.out
	exact $@ $^
	trace $@ $^

bqsn_d1_delay0_st-libpd bqsn_d1_delay0_st-pdlang: golden/libpd/bqsn_d1_delay0_st.out
	exact $@ $^
	trace-except $@ $^ 'tempo setting needs time unit .*etc\.$$'

bqsn_d2_delay0_q-libpd bqsn_d2_delay0_q-pdlang: golden/libpd/bqsn_d2_delay0_q.out
	exact $@ $^
	trace-except $@ $^ 'tempo setting needs time unit .*etc\.$$'

bqsn_m1_metro0_q-libpd bqsn_m1_metro0_q-pdlang: golden/libpd/bqsn_m1_metro0_q.out
	exact $@ $^
	trace-except $@ $^ 'tempo setting needs time unit .*etc\.$$'

bqsn_t1_timer0_q-libpd bqsn_t1_timer0_q-pdlang: golden/libpd/bqsn_t1_timer0_q.out
	exact $@ $^
	trace-except $@ $^ 'tempo setting needs time unit .*etc\.$$'
