# `list store`'s `send` into receives that feed other objects than `print` (src/x_list.c `list_store_send` at
# f009fd8d: `pd_list` on what the name is bound to, at once), in libpd and pdlang mode: on the static loadbang schedule,
# after a `delay` and on the run-time queue from host bangs. Each patch holds a `[*~ 0]` carrier fed by `sig~ 1` and
# drives a `dac~`; each row checks the audio and the trace vs libpd. Same row form as lstpd.mk.

# A loadbang stores `3 4` and sends it to two `[r foo]`: the later-created one, `[+ 1] -> [print B]`, first (`B: 7`),
# then `[print A]` (`A: 3 4`).
lssd_a_tworecv-libpd lssd_a_tworecv-pdlang: golden/libpd/lssd_a_tworecv.out
	exact $@ $^
	trace $@ $^

# `3 4` stored at load, `[send foo(` after `delay 5`: `[r foo] -> [+ 1] -> [print B]` prints `B: 7` at 5 ms.
lssd_b_delayed-libpd lssd_b_delayed-pdlang: golden/libpd/lssd_b_delayed.out
	exact $@ $^
	trace $@ $^

# A host bang into `[r pin]` stores `3 4` and sends it to `[r foo] -> [+ 1] -> [print B]`: `B: 7`, on the run-time
# queue.
lssd_c_queue-libpd lssd_c_queue-pdlang: golden/libpd/lssd_c_queue.out
	exact $@ $^
	trace $@ $^

# As lssd_c_queue, into `[r foo] -> [print A]`: `A: 3 4`.
lssd_d_qprint-libpd lssd_d_qprint-pdlang: golden/libpd/lssd_d_qprint.out
	exact $@ $^
	trace $@ $^

# `list store 1`: host bangs into `[r pin]` send the stored list to two `[r foo]` (`B: 2`, `A: 1`), into `[r pin3]`
# store `3 4` (`B: 7`, `A: 3 4` at the next send) and into `[r pin2]` store `5` (`B: 9`: `+` keeps the right operand
# 4 of the earlier list; `A: 5`): the queue's cell holds which constant list the store holds.
lssd_e_qswitch-libpd lssd_e_qswitch-pdlang: golden/libpd/lssd_e_qswitch.out
	exact $@ $^
	trace $@ $^
