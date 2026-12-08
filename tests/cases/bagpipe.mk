# A `bag` with a creation flag other than `-u` and a `pipe` with a symbol delay, in libpd and pdlang mode against
# vanilla Pd. Pd's `bag_new` (src/x_midi.c:1172-1189 at f009fd8d) posts `bag <flag>: unknown flag` and makes a plain
# bag; `pipe_new` (src/x_time.c:437-466) posts `pipe: <atom>: bad time delay value` for a last argument that is not a
# float and makes a one-float pipe of delay 0. pdlang builds both boxes as Pd creates them and does not make the
# creation post: each row is `exact` and `trace-except` with that post. Each patch plays an `osc~` into the `dac~`.
#
# - bgpf_b1_bagfoo_st: loadbang -> `[t b b]` -> `[60 1(` then `[flush(` into `[bag foo]` -> `[print B]`, on the
#   static loadbang schedule (an idle `[r pin]`).
# - bgpf_b2_bagfoo_q: the same from a `[delay 1]` an `[r pin]` starts (the host bangs `pin` at frame 0), on the
#   run-time queue.
# - bgpf_p1_pipefoo_st: loadbang -> `[5(` -> `[pipe foo]` -> `[print P]` (an idle `[r pin]`).
# - bgpf_p2_pipefoo_q: the same from a `[delay 1]` an `[r pin]` starts, on the run-time queue.

bgpf_b1_bagfoo_st-libpd bgpf_b1_bagfoo_st-pdlang: golden/libpd/bgpf_b1_bagfoo_st.out
	exact $@ $^
	trace-except $@ $^ 'bag foo: unknown flag$$'

bgpf_b2_bagfoo_q-libpd bgpf_b2_bagfoo_q-pdlang: golden/libpd/bgpf_b2_bagfoo_q.out
	exact $@ $^
	trace-except $@ $^ 'bag foo: unknown flag$$'

bgpf_p1_pipefoo_st-libpd bgpf_p1_pipefoo_st-pdlang:
	refused $@ $^ '`pipe` (object 3): a periodic / runtime-timed control object is outside the static loadbang schedule'

bgpf_p2_pipefoo_q-libpd bgpf_p2_pipefoo_q-pdlang: golden/libpd/bgpf_p2_pipefoo_q.out
	exact $@ $^
	trace-except $@ $^ 'pipe: foo: bad time delay value$$'
