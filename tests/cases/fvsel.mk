# Pd's value objects `f` / `float` (src/x_connective.c at f009fd8d) holding 0 at creation, in libpd and pdlang mode:
# a selector the `float` class has no method for, into the left inlet of the user's own `[f]`, `[f 0]`, `[float]` or
# `[float 0]`, is Pd's `float: no method for '<sel>'` post (src/m_class.c `pd_defaultanything`), and nothing is
# stored, so the bang outputs 0. The cell pdlang makes of an unnamed value GUI takes the GUI class's methods instead
# (tests/cases/guisel.mk). The `_q` rows run on the run-time queue from host bangs to `[r pin]`, the `_lb` rows on the static
# loadbang schedule (an idle `[r pin]`). Each patch plays an `osc~` into the `dac~`; each row checks the audio and the
# trace, posts included, vs libpd.

# Per host bang, `[t b b]`: `[foo 1(` into `[f]`, then a bang: `error: float: no method for 'foo'`, `F: 0`.
fvsl_a_plainf_q-libpd fvsl_a_plainf_q-pdlang: golden/libpd/fvsl_a_plainf_q.out
	exact $@ $^
	trace $@ $^

# At load, `[t b b]`: `[foo 1(` into `[float 0]`, then a bang: `error: float: no method for 'foo'`, `F: 0`.
fvsl_b_plainfloat_lb-libpd fvsl_b_plainfloat_lb-pdlang: golden/libpd/fvsl_b_plainfloat_lb.out
	exact $@ $^
	trace $@ $^

# Per host bang, `[t b b]`: `[set 5(` into `[f]`, then a bang: `error: float: no method for 'set'`, `F: 0`.
fvsl_c_setf_q-libpd fvsl_c_setf_q-pdlang: golden/libpd/fvsl_c_setf_q.out
	exact $@ $^
	trace $@ $^

# At load, `[t b b]`: `[foo 1(` into `[float]`, then a bang: `error: float: no method for 'foo'`, `F: 0`.
fvsl_d_foofloat_lb-libpd fvsl_d_foofloat_lb-pdlang: golden/libpd/fvsl_d_foofloat_lb.out
	exact $@ $^
	trace $@ $^

# Per host bang, `[t b b b]`: `[set 5(` into `[f]`, `[7(` into an unnamed floatatom -> `[print G]`, then a bang into
# `[f]`: the user box posts beside the GUI, `error: float: no method for 'set'`, `G: 7`, `F: 0`.
fvsl_e_guibeside_q-libpd fvsl_e_guibeside_q-pdlang: golden/libpd/fvsl_e_guibeside_q.out
	exact $@ $^
	trace $@ $^
