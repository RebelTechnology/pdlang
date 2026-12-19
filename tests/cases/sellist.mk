# A list into Pd's multi-case `sel` / `select` (`sel2_class`, src/x_connective.c `select_setup` at f009fd8d: a float
# and a symbol method only, no inlet past the first), in libpd and pdlang mode. A `list` reaches it through
# `pd_defaultlist` (src/m_class.c): one atom goes to the float or the symbol method; the empty list and a list of two
# or more atoms go to `obj_list` (src/m_obj.c), which drops the atoms after the first (no inlet takes them) and sends
# the first to the float or symbol method, and answers the empty list with `pd_emptylist`: no bang method, so the post
# `select: no method for 'bang'` and nothing sent (the trace holds the post as an `error:` line). So a list is its
# first atom: a hit bangs that case's outlet, a miss sends the float or `symbol s` out of the reject outlet. Each
# patch drives a `dac~`; each row checks the audio and the trace vs libpd. The `q` patches take the run-time queue (an
# `[r pin]` or host receive the `.events` file feeds), `static` the loadbang schedule, `timed` a `del` dispatch.

# Constant boxes into `[sel 0 2]` and `[select 0 2 4]`: `list 2`, `list foo`, `list`, `list 2 7`, `list foo 1`,
# `list 7 2`, the implicit list `7 2`, `2` and `list 0 foo bar`; `list 2`, `list 3` and `0 1 2`.
sls_a_floatq-libpd sls_a_floatq-pdlang: golden/libpd/sls_a_floatq.out
	exact $@ $^
	trace $@ $^

# Constant boxes into `[sel foo bar]`: `list foo`, `list 2`, `list`, `list foo bar`, `list 2 foo`, `list bar 2`,
# `symbol foo`, `list baz 1` and `5 foo`.
sls_b_symq-libpd sls_b_symq-pdlang: golden/libpd/sls_b_symq.out
	exact $@ $^
	trace $@ $^

# Run-time lists: host lists of one to three floats into `[r go] -> [sel 0 2]`, and a host float through `[pack f 7]`,
# `[list append foo]` and `[list prepend foo]` into it, `[list prepend foo]` and `[list prepend bar]` into
# `[sel foo bar]`.
sls_c_runq-libpd sls_c_runq-pdlang: golden/libpd/sls_c_runq.out
	exact $@ $^
	trace $@ $^

# The static loadbang schedule: `list 2`, `list 7 2`, `2`, `list`, `0 5` and `list 2 0` into `[sel 0 2]`; `list 2`,
# `list 2 7` and `list` into `[sel foo bar]`.
sls_d_static-libpd sls_d_static-pdlang: golden/libpd/sls_d_static.out
	exact $@ $^
	trace $@ $^

# A `del` dispatch: `list 2`, `list 7 2`, `2 5` and `list` into `[sel 0 2]` at 10 ms.
sls_e_timed-libpd sls_e_timed-pdlang: golden/libpd/sls_e_timed.out
	exact $@ $^
	trace $@ $^

# A one-case box (`sel1_class`) has a right inlet, the case's (`floatinlet_new` for a float case, `symbolinlet_new`
# for a symbol one, `select_new`): `obj_list` sends a list's atom 1 there before atom 0 to the float or symbol method,
# so the list replaces the case first, and an atom 1 of the other type is the inlet's post `inlet: expected 'float'
# but got 'symbol'` (or the reverse), the case kept. On the queue: `2 4` then `4` into `[select 1]`, `1 4` into
# `[sel 1]`, `2 float 4` into `[select 1]`, `1 2` into `[select foo]`, `list bar foo`, `symbol foo` and `symbol bar`
# into `[select foo]`, `3` into the right inlet of `[sel 1]` then `5 7`, `7`, `3` into its left, and `[pack f 2]`'s
# `2 2` into `[select 1]`.
sls_f_oneq-libpd sls_f_oneq-pdlang: golden/libpd/sls_f_oneq.out
	exact $@ $^
	trace $@ $^

# sls_f_oneq's number lists at load, on the static loadbang schedule.
sls_g_ones-libpd sls_g_ones-pdlang: golden/libpd/sls_g_ones.out
	exact $@ $^
	trace $@ $^
