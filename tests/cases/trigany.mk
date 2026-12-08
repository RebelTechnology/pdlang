# Pd's `trigger` / `t` on a message whose selector is not bang, float, symbol or list, and on a `float` message
# (src/x_connective.c at f009fd8d), in libpd and pdlang mode. `trigger_anything` walks the outlets right to left: a
# `b` outlet bangs, an `a` outlet passes the message, and every other outlet (`f`, `s`, `l`) posts `trigger: generic
# messages can only be converted to 'b' or 'a'` and sends nothing (the trace holds each post as an `error:` line). A
# `float` message is `trigger_float` of its first argument, 0 without one (`pd_typedmess`, src/m_class.c): a bare
# `float` and `float 3 4` reach `trigger_list` as the floats 0 and 3, so an `a` outlet sends `0` / `3` and an `s`
# outlet `symbol float`. The `timedlist` row also checks the timed path's `print` of a `list` message, written as
# Pd's `print_list` writes it (`list 4` as `4`). Each row checks the audio and the trace vs libpd: the `static` patches
# run on the loadbang schedule, the `timed` ones from a `del 10` dispatch, the `queue` ones on the run-time queue
# (an `[r pin]` the `.events` file bangs at frames 1536 and 20480).

# Static: `foo 1` into `[t b f a]`.
trga_a_anyf-libpd trga_a_anyf-pdlang: golden/libpd/trga_a_anyf.out
	exact $@ $^
	trace $@ $^

# Static: `foo 1` into `[t s a]` and `[t b l s f a]` (one post per `s`, `l`, `f` outlet).
trga_b_anys-libpd trga_b_anys-pdlang: golden/libpd/trga_b_anys.out
	exact $@ $^
	trace $@ $^

# Static: a bare `float` and `float 3 4` into `[t s f a]` and `[t l]`.
trga_c_barefl-libpd trga_c_barefl-pdlang: golden/libpd/trga_c_barefl.out
	exact $@ $^
	trace $@ $^

# Static: a bare `symbol` and `bang` into `[t a]`.
trga_d_baresym-libpd trga_d_baresym-pdlang: golden/libpd/trga_d_baresym.out
	exact $@ $^
	trace $@ $^

# Timed: `list 4`, `list 4 5`, `list foo 3`, `list foo` and `list` into `print`.
trga_e_timedlist-libpd trga_e_timedlist-pdlang: golden/libpd/trga_e_timedlist.out
	exact $@ $^
	trace $@ $^

# Queue: `foo 1` and a bare `float` into `[t b f s a]`.
trga_f_queue-libpd trga_f_queue-pdlang: golden/libpd/trga_f_queue.out
	exact $@ $^
	trace $@ $^

# Timed: `foo 1`, a bare `float` and `float 3 4` into `[t b f a]`.
trga_g_timedany-libpd trga_g_timedany-pdlang: golden/libpd/trga_g_timedany.out
	exact $@ $^
	trace $@ $^

# Queue: a bare `float` into `[t b f s a]`.
trga_h_queuefl-libpd trga_h_queuefl-pdlang: golden/libpd/trga_h_queuefl.out
	exact $@ $^
	trace $@ $^

# Queue: `foo 1` into `[t b a]`.
trga_i_queueany-libpd trga_i_queueany-pdlang: golden/libpd/trga_i_queueany.out
	exact $@ $^
	trace $@ $^
