# Pd's value objects `f` / `float` / `int` / `i` (src/x_connective.c at f009fd8d) in libpd and pdlang mode: a selector
# the class has no method for is Pd's `<class>: no method for '<sel>'` post (src/m_class.c `pd_defaultanything`), any
# message but a float into the right inlet (a `floatinlet_new`) Pd's `inlet: expected 'float' but got '<sel>'`
# (src/m_obj.c `inlet_wrong`); nothing is stored, so the bang outputs the creation value. A message box's constant
# `send NAME` message is a sender of NAME. The `_q` rows run on the run-time queue from host bangs to `[r pin]`, the
# `_lb` rows on the static loadbang schedule (an idle `[r pin]`). Each patch plays an `osc~` into the `dac~`; each row
# checks the audio and the trace, posts included, vs libpd.

# At load, `[t b b b]`: `[set 5(` and `[foo 1(` into `[f 3]`, then a bang: `error: float: no method for 'set'`,
# `error: float: no method for 'foo'`, `F: 3`.
fval_a_nomethf_lb-libpd fval_a_nomethf_lb-pdlang: golden/libpd/fval_a_nomethf_lb.out
	exact $@ $^
	trace $@ $^

# The same per host bang into `[i 3]` with `[set 5(` and `[abc(`: `error: int: no method for 'set'`, `... 'abc'`,
# `F: 3`.
fval_b_nomethi_q-libpd fval_b_nomethi_q-pdlang: golden/libpd/fval_b_nomethi_q.out
	exact $@ $^
	trace $@ $^

# At load, `[symbol abc(` and `[foo 2(` into the right inlet of `[f 3]`, then a bang: `error: inlet: expected 'float'
# but got 'symbol'`, `... got 'foo'`, `F: 3`.
fval_c_symright_lb-libpd fval_c_symright_lb-pdlang: golden/libpd/fval_c_symright_lb.out
	exact $@ $^
	trace $@ $^

# The same per host bang into `[int 3]` with `[symbol abc(` and `[set 2(`.
fval_d_symright_q-libpd fval_d_symright_q-pdlang: golden/libpd/fval_d_symright_q.out
	exact $@ $^
	trace $@ $^

# Per host bang, `[send pqx(` through `[t a]` into `[i 3.7]`, `[r pqx] -> [print R]`: `R: 3`.
fval_e_sendt_q-libpd fval_e_sendt_q-pdlang: golden/libpd/fval_e_sendt_q.out
	exact $@ $^
	trace $@ $^

# At load, under the default receive rule (no name listed), `[send pqx(` into `[f 3]`, `[r pqx] -> [print R]`: the
# receive is kept, `R: 3`.
fval_f_sendf_lb-libpd fval_f_sendf_lb-pdlang: golden/libpd/fval_f_sendf_lb.out
	exact $@ $^
	trace $@ $^

# At load, `[t b b]`: `[bang(` into the right inlet of `[f 3]`, then a bang: `error: inlet: expected 'float' but got
# 'bang'`, `F: 3`.
fval_g_bangright_lb-libpd fval_g_bangright_lb-pdlang: golden/libpd/fval_g_bangright_lb.out
	exact $@ $^
	trace $@ $^

# At load, `[t b b b]`: `[1 2(` and the empty list `[list(` into the right inlet of `[f 3]`, then a bang: `error:
# inlet: expected 'float' but got 'list'` twice, `F: 3`.
fval_h_listright_lb-libpd fval_h_listright_lb-pdlang: golden/libpd/fval_h_listright_lb.out
	exact $@ $^
	trace $@ $^

# Per host bang, `[bang(` into the right inlet of `[int 3]`, then a bang: `error: inlet: expected 'float' but got
# 'bang'`, `F: 3`.
fval_i_bangright_q-libpd fval_i_bangright_q-pdlang: golden/libpd/fval_i_bangright_q.out
	exact $@ $^
	trace $@ $^

# The same per host bang with `[1 2(` and `[list(` into the right inlet of `[int 3]`, as `fval_h_listright_lb`.
fval_j_listright_q-libpd fval_j_listright_q-pdlang: golden/libpd/fval_j_listright_q.out
	exact $@ $^
	trace $@ $^
