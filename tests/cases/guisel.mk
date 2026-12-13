# A message through a `[t a]` into an unnamed value GUI (a floatatom, an `nbx`, a radio), in libpd and pdlang mode: a
# selector the GUI's class has no method for is Pd's `<class>: no method for '<sel>'` post (src/m_class.c
# `pd_defaultanything` at f009fd8d; `gatom` for a floatatom, src/g_text.c), and the GUI outputs nothing; `symbol` into
# a floatatom stores and outputs 0 (`gatom_symbol`); a selector one of the GUI's methods takes stays refused. The `_q`
# rows run on the run-time queue from host bangs to `[r pin]`, the `_lb` rows on the static loadbang schedule. Each
# patch plays an `osc~` into the `dac~`; each row checks the audio and the trace, posts included, vs libpd.

# At load, `[foo(` into a floatatom: `error: gatom: no method for 'foo'`.
gsel_a_fatom_lb-libpd gsel_a_fatom_lb-pdlang: golden/libpd/gsel_a_fatom_lb.out
	exact $@ $^
	trace $@ $^

# Per host bang, `[foo(` into a floatatom: `error: gatom: no method for 'foo'`.
gsel_b_fatom_q-libpd gsel_b_fatom_q-pdlang: golden/libpd/gsel_b_fatom_q.out
	exact $@ $^
	trace $@ $^

# At load, `[foo(` into an `nbx`: `error: nbx: no method for 'foo'`.
gsel_c_nbx_lb-libpd gsel_c_nbx_lb-pdlang: golden/libpd/gsel_c_nbx_lb.out
	exact $@ $^
	trace $@ $^

# Per host bang, `[foo(` into an `nbx`: `error: nbx: no method for 'foo'`.
gsel_d_nbx_q-libpd gsel_d_nbx_q-pdlang: golden/libpd/gsel_d_nbx_q.out
	exact $@ $^
	trace $@ $^

# At load, `[set 5(` into a floatatom: Pd's `gatom_set` stores 5 and outputs nothing; the GUI's methods are not
# modelled, so the static schedule refuses the symbol message.
gsel_e_setfatom_lb-libpd gsel_e_setfatom_lb-pdlang:
	refused $@ $^ 'a symbol message into `f`, which takes numbers'

# At load, `[foo(` into an `hradio`: `error: hradio: no method for 'foo'`.
gsel_f_hradio_lb-libpd gsel_f_hradio_lb-pdlang: golden/libpd/gsel_f_hradio_lb.out
	exact $@ $^
	trace $@ $^

# Per host bang, `[symbol foo(` into a floatatom: it stores and outputs 0, `fa: 0`.
gsel_g_symfatom_q-libpd gsel_g_symfatom_q-pdlang: golden/libpd/gsel_g_symfatom_q.out
	exact $@ $^
	trace $@ $^
