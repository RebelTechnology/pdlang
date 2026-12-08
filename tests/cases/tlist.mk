# A one-atom or empty `list` message into `pack` and `route` (src/x_connective.c at f009fd8d), in libpd and pdlang
# mode. `pack_list` is `obj_list` (src/m_obj.c): `list 5` sets slot 0 and outputs, `list 6 7` spreads over the
# slots, and the empty list is `pd_emptylist`, the bang method (`pack_bang`: the slots as they are). A float-case
# `route` has a list method (`route_list`): `list 5` matches the case 5 and sends the atoms after it (none: a
# bang), `list 6` and the empty list are rejected (`outlet_list` of the atoms: `6`, a bang). Each patch drives a
# `dac~`; each row checks the audio and the trace vs libpd. The `s` patches run on the static loadbang schedule,
# the `t` patches from a `del` dispatch at 10 ms (the timed path), the `q` patches on the run-time queue (an
# `[r pin]` the `.events` file bangs, then a `del` at 10 ms).

# `list 5`, `list 6 7` and `list 8` into `[pack 0 0]`; `list 5` into `[pack 1 2 3]`.
tlst_s_pack1-libpd tlst_s_pack1-pdlang: golden/libpd/tlst_s_pack1.out
	exact $@ $^
	trace $@ $^

tlst_t_pack1-libpd tlst_t_pack1-pdlang: golden/libpd/tlst_t_pack1.out
	exact $@ $^
	trace $@ $^

tlst_q_pack1-libpd tlst_q_pack1-pdlang: golden/libpd/tlst_q_pack1.out
	exact $@ $^
	trace $@ $^

# `list 2 3`, the empty `list` and `list 9` into `[pack 0 0]`; the empty `list` into a fresh `[pack 4 5]`.
tlst_s_pack0-libpd tlst_s_pack0-pdlang: golden/libpd/tlst_s_pack0.out
	exact $@ $^
	trace $@ $^

tlst_t_pack0-libpd tlst_t_pack0-pdlang: golden/libpd/tlst_t_pack0.out
	exact $@ $^
	trace $@ $^

tlst_q_pack0-libpd tlst_q_pack0-pdlang: golden/libpd/tlst_q_pack0.out
	exact $@ $^
	trace $@ $^

# `list 5`, `list 6`, the empty `list` and `list 5 7` into `[route 5]` and `[route 4 5]`.
tlst_s_route1-libpd tlst_s_route1-pdlang: golden/libpd/tlst_s_route1.out
	exact $@ $^
	trace $@ $^

tlst_t_route1-libpd tlst_t_route1-pdlang: golden/libpd/tlst_t_route1.out
	exact $@ $^
	trace $@ $^

tlst_q_route1-libpd tlst_q_route1-pdlang: golden/libpd/tlst_q_route1.out
	exact $@ $^
	trace $@ $^

# Guards: `list 5` into `[unpack 0 0]` and `[sel 5]`, `list 2 3` into `[unpack 0 0]` and `[pack 0 0]`.
tlst_s_guard-libpd tlst_s_guard-pdlang: golden/libpd/tlst_s_guard.out
	exact $@ $^
	trace $@ $^

tlst_t_guard-libpd tlst_t_guard-pdlang: golden/libpd/tlst_t_guard.out
	exact $@ $^
	trace $@ $^

tlst_q_guard-libpd tlst_q_guard-pdlang: golden/libpd/tlst_q_guard.out
	exact $@ $^
	trace $@ $^
