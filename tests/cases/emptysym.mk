# Pd's empty symbol, in libpd and pdlang mode: a message `symbol` with no argument reaches every inlet as the symbol
# method with the empty symbol (`pd_typedmess`, src/m_class.c at f009fd8d: `&s_` unless a symbol argument follows), so
# `print` writes `symbol ` (a trailing space), `list trim` sends the selector `` and `list length` counts 1. Each patch
# prints what its boxes send and drives a `dac~`; each row checks the audio and the trace vs libpd. Same row form as
# signal.mk. Each patch is committed; it is written by tests/tools/mkprobe.py from a spec kept outside this repository.

# A bare `[symbol(` at load into `print`, `list trim`, `list length`, `unpack s f`, `[symbol]`, `route symbol` and
# `[list a $1(` (the static loadbang schedule).
pes_a_box-libpd pes_a_box-pdlang: golden/libpd/pes_a_box.out
	exact $@ $^
	trace $@ $^

# pes_a_box behind a `[del 1]` (the run-time queue).
pes_b_boxq-libpd pes_b_boxq-pdlang: golden/libpd/pes_b_boxq.out
	exact $@ $^
	trace $@ $^

# Other producers at load: a `[symbol]` with no argument banged, `[foo symbol(` through `route foo`, `[list symbol(`
# through `list trim`, a bare `[symbol(` through `[s]` / `[r]`, `[t a]`, `[list]` and `[list append x]`.
pes_c_strip-libpd pes_c_strip-pdlang: golden/libpd/pes_c_strip.out
	exact $@ $^
	trace $@ $^

# pes_c_strip behind a `[del 1]` (the run-time queue).
pes_d_stripq-libpd pes_d_stripq-pdlang: golden/libpd/pes_d_stripq.out
	exact $@ $^
	trace $@ $^

# A bare `[symbol(` behind a `[del 1]` into `print`, directly and through `[t a]` (the timed static schedule).
pes_e_timed-libpd pes_e_timed-pdlang: golden/libpd/pes_e_timed.out
	exact $@ $^
	trace $@ $^
