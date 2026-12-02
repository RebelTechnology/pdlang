# A bang into Pd's `sel` / `select` (src/x_connective.c at f009fd8d), in libpd and pdlang mode: both select classes
# have only a float and a symbol method, so a bang falls to `pd_defaultanything` (src/m_class.c), which posts
# `select: no method for 'bang'` and sends nothing; the trace holds the post as an `error:` line. A float and a
# symbol through the same box keep the match and reject paths pinned. Each patch drives a `dac~`; each row checks
# the audio and the trace vs libpd. hvcc's `__switchcase` sends a bang out of the reject outlet: the `-hvcc` row.

# A loadbang into `sel 3` (the static loadbang schedule), then `3`, `4` and `symbol foo` through it.
psb_a_sel1-libpd psb_a_sel1-pdlang: golden/libpd/psb_a_sel1.out
	exact $@ $^
	trace $@ $^

# hvcc mode keeps hvcc's rule on the same patch: the bang leaves the reject outlet, as in hvcc's own C.
psb_a_sel1-hvcc: golden/hvcc/psb_a_sel1.out
	exact $@ $^
	trace $@ $^

# A loadbang into `sel foo`, then `symbol foo`, `symbol bar` and `3`.
psb_b_selsym-libpd psb_b_selsym-pdlang: golden/libpd/psb_b_selsym.out
	exact $@ $^
	trace $@ $^

# A loadbang into `sel 1 2` (Pd's `sel2` class), then `1`, `2`, `5` and `symbol x`.
psb_c_sel2-libpd psb_c_sel2-pdlang: golden/libpd/psb_c_sel2.out
	exact $@ $^
	trace $@ $^

# A loadbang into `select 3 4 5`, then `4`, `5` and `9`.
psb_d_select3-libpd psb_d_select3-pdlang: golden/libpd/psb_d_select3.out
	exact $@ $^
	trace $@ $^

# Host events into `[r sbx @hv_param] -> [sel 3]` (the run-time queue): a bang, `3`, `4`, a bang (no symbol
# event: the build's `pdlang_send` refuses a `symbol foo` msg event into this receive).
psb_e_host-libpd psb_e_host-pdlang: golden/libpd/psb_e_host.out
	exact $@ $^
	trace $@ $^

# `moses` has only a float method too (`moses_setup`): a loadbang into `moses 5` posts `moses: no method for 'bang'`
# and sends nothing (hvcc's moses.pd passes the bang to its `__if`); then `3` and `7` through it.
psb_f_moses-libpd psb_f_moses-pdlang: golden/libpd/psb_f_moses.out
	exact $@ $^
	trace $@ $^
