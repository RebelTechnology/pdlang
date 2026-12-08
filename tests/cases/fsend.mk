# Pd's `send` method of `float` / `int` and `float`'s `symbol` method (src/x_connective.c `pdfloat_send`,
# `pdint_send`, `pdfloat_symbol` at f009fd8d) in libpd and pdlang mode: the stored value (an `int`'s truncated toward
# zero) to the receives of the name, strtod's reading of a symbol's text, and Pd's console posts, which pdlang makes
# too (a `send` to a name nothing is bound to, a `send` without a symbol, a symbol strtod reads nothing of, a
# `symbol` into `int`). The `_q` rows run on the run-time queue from host bangs to `[r pin]`, the `_lb` rows on the
# static loadbang schedule (an idle `[r pin]`). Each patch plays an `osc~` into the `dac~`; each row checks the audio
# and the trace, posts included, vs libpd.

# A `send` to a name with no lowered receive is refused under a listed receive rule (the no-sender proof does not
# count a `send` message into a value object, so a receive of the name may have been dropped): the row that posts
# Pd's `no such object` builds with `--host-receive-all`, as plibpd does.
RECEIVE_ALL.fsnd_c_sendnone_lb := 1

# `[send pqx, 7, send pqx(` into `[f 3]`, `[r pqx] -> [print R]`: `R: 3`, `D: 7`, `R: 7`, per host bang.
fsnd_a_sendf_q-libpd fsnd_a_sendf_q-pdlang: golden/libpd/fsnd_a_sendf_q.out
	exact $@ $^
	trace $@ $^

# `send pqx` into `[int -0.5]`, `[i -2.5]`, `[int 3.7]` (a `[t b b b]`, right to left): `R: 0` (never -0), `R: -2`,
# `R: 3`.
fsnd_b_sendint_q-libpd fsnd_b_sendint_q-pdlang: golden/libpd/fsnd_b_sendint_q.out
	exact $@ $^
	trace $@ $^

# At load, `[send pqz, send, send 4, bang(` into `[f 3]`: `error: pqz: no such object`, twice `error: bad arguments
# for message 'send' to object 'float'`, then `D: 3`.
fsnd_c_sendnone_lb-libpd fsnd_c_sendnone_lb-pdlang: golden/libpd/fsnd_c_sendnone_lb.out
	exact $@ $^
	trace $@ $^

# At load, `symbol` messages into `[f 3]`: `pqy` and the empty symbol of `symbol 12` post `couldn't convert`; `inf`,
# `-3abc` (the prefix `-3`), `0x10`, `1e3x` and `0x1.8p1` are strtod's `inf`, `-3`, `16`, `1000`, `3`, each stored
# and output; the closing bang outputs `3`.
fsnd_d_sym_lb-libpd fsnd_d_sym_lb-pdlang: golden/libpd/fsnd_d_sym_lb.out
	exact $@ $^
	trace $@ $^

# The same from host bangs: `pqy` and a bare `symbol` post; `-inf`, `nan`, `-nan`, `.5e1x` (5) and `0X1P-3` (0.125);
# the bang outputs `0.125`.
fsnd_e_sym_q-libpd fsnd_e_sym_q-pdlang: golden/libpd/fsnd_e_sym_q.out
	exact $@ $^
	trace $@ $^

# `[symbol pqy, send pqx(` into `[int -3.7]`: `error: int: no method for 'symbol'`, then `R: -3`.
fsnd_f_symint_q-libpd fsnd_f_symint_q-pdlang: golden/libpd/fsnd_f_symint_q.out
	exact $@ $^
	trace $@ $^

# At load, `[symbol pqy, 2.5, symbol 4(` into `[i 3]`: `int` has no symbol method (a `symbol 4` is the empty
# symbol's message), so two posts around `D: 2`.
fsnd_g_symint_lb-libpd fsnd_g_symint_lb-pdlang: golden/libpd/fsnd_g_symint_lb.out
	exact $@ $^
	trace $@ $^
