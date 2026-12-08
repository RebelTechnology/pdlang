# A message box's `float`, `bang` or `symbol` message with atoms past the ones its selector takes, in libpd and
# pdlang mode. The box sends through its responder (`messresponder`, src/g_text.c at f009fd8d) with `pd_typedmess`
# (src/m_class.c): `float` takes one float (`float` alone: 0), `symbol` one symbol and `bang` none, and the
# responder's method sends that alone, so `[float 3 foo(` sends the float 3, `[bang 5(` `bang` and
# `[symbol foo bar(` `symbol foo`; a `$k` box is cut after its expansion. Each row checks the audio and the trace
# vs libpd. The `s` patches run on the static loadbang schedule, the `t` patches from a `del` dispatch at 10 ms (the
# timed path), the `q` patches on the run-time queue (an `[r pin]` the `.events` file bangs, then a `del` at 10 ms).

# `[float 3 foo(`, `[bang 5(` and `[list 1 2(` into prints: `3`, `bang`, `1 2`.
mxa_s_fbl-libpd mxa_s_fbl-pdlang: golden/libpd/mxa_s_fbl.out
	exact $@ $^
	trace $@ $^

mxa_t_fbl-libpd mxa_t_fbl-pdlang: golden/libpd/mxa_t_fbl.out
	exact $@ $^
	trace $@ $^

mxa_q_fbl-libpd mxa_q_fbl-pdlang: golden/libpd/mxa_q_fbl.out
	exact $@ $^
	trace $@ $^

# `[symbol foo bar(` into a print: `symbol foo`.
mxa_s_sym-libpd mxa_s_sym-pdlang: golden/libpd/mxa_s_sym.out
	exact $@ $^
	trace $@ $^

mxa_t_sym-libpd mxa_t_sym-pdlang: golden/libpd/mxa_t_sym.out
	exact $@ $^
	trace $@ $^

mxa_q_sym-libpd mxa_q_sym-pdlang: golden/libpd/mxa_q_sym.out
	exact $@ $^
	trace $@ $^

# `[float 7 8(` then `[bang 5(` into `[f]`: `f` stores 7 and outputs it twice.
mxa_s_ff-libpd mxa_s_ff-pdlang: golden/libpd/mxa_s_ff.out
	exact $@ $^
	trace $@ $^

mxa_t_ff-libpd mxa_t_ff-pdlang: golden/libpd/mxa_t_ff.out
	exact $@ $^
	trace $@ $^

mxa_q_ff-libpd mxa_q_ff-pdlang: golden/libpd/mxa_q_ff.out
	exact $@ $^
	trace $@ $^

# `[3 4(` into `[float $1 $2(`, then a bare `[float(`: `3`, `0`.
mxa_s_dol-libpd mxa_s_dol-pdlang: golden/libpd/mxa_s_dol.out
	exact $@ $^
	trace $@ $^

mxa_t_dol-libpd mxa_t_dol-pdlang: golden/libpd/mxa_t_dol.out
	exact $@ $^
	trace $@ $^

mxa_q_dol-libpd mxa_q_dol-pdlang: golden/libpd/mxa_q_dol.out
	exact $@ $^
	trace $@ $^
