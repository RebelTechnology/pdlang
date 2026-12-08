# A `set hi hidead lo lodead` into `threshold~` after load, from a `[delay]` a `loadbang` starts (the timed plan):
# Pd's `threshold_tilde_set` changes the thresholds and dead times from that tick on, the state and a running dead
# time stay; `lo > hi` sets `lo = hi`; fewer than four floats, or a symbol among them, is Pd's `bad arguments`
# post and no change. Each row checks the audio and the trace (Pd's post included) in libpd and pdlang mode vs
# libpd; an `osc~ 330` beside it makes the row audible.

# `threshold~ 0.5 10 -0.5 10` on an `osc~ 3`: `set 0.9 10 -0.9 10` after 100 ms.
thst_a_del-libpd thst_a_del-pdlang: golden/libpd/thst_a_del.out
	exact $@ $^
	trace $@ $^

# As `thst_a_del`, `set 0.9 10` (two floats) after 100 ms: Pd's post, no change.
thst_b_few-libpd thst_b_few-pdlang: golden/libpd/thst_b_few.out
	exact $@ $^
	trace $@ $^

# As `thst_a_del`, `set 0.9 10` at load: Pd's post at 0 ms, no change.
thst_c_loadfew-libpd thst_c_loadfew-pdlang: golden/libpd/thst_c_loadfew.out
	exact $@ $^
	trace $@ $^

# As `thst_a_del`, `set 0.5 10 0.9 10` after 100 ms: `lo` above `hi`, Pd sets it to 0.5.
thst_d_clamp-libpd thst_d_clamp-pdlang: golden/libpd/thst_d_clamp.out
	exact $@ $^
	trace $@ $^

# `threshold~ 0.5 25 -0.5 25` on an `osc~ 100` (each dead time ends inside a period): `set 0.5 5 -0.5 7` after
# 100 ms, while a dead time runs; that one keeps its length, the next ones take the new times.
thst_e_dead-libpd thst_e_dead-pdlang: golden/libpd/thst_e_dead.out
	exact $@ $^
	trace $@ $^

# As `thst_a_del`, `set 0.9 x -0.9 10` (a symbol) after 100 ms: Pd's post, no change.
thst_f_sym-libpd thst_f_sym-pdlang: golden/libpd/thst_f_sym.out
	exact $@ $^
	trace $@ $^
