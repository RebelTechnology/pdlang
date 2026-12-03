# A bang into the left inlet of a Pd class with no bang method (Pd 0.56-5 at f009fd8d), in libpd and pdlang mode:
# each class below has neither a bang, a list nor an anything method, so a bang falls to `pd_defaultanything`
# (src/m_class.c), which posts `<class>: no method for 'bang'` and sends nothing; the trace holds the post as an
# `error:` line. Each patch is `loadbang -> [CLASS ARGS]` (the static loadbang schedule), every control outlet to a
# `[print o<i>]`, a signal outlet to `dac~` beside an `osc~ 440` tone; each row checks the audio and the trace vs
# libpd. `sel` / `select` / `moses` are `selbang.mk`'s.

# x_acoustics.c: a float method only.
pnm_mtof-libpd pnm_mtof-pdlang: golden/libpd/pnm_mtof.out
	exact $@ $^
	trace $@ $^

pnm_ftom-libpd pnm_ftom-pdlang: golden/libpd/pnm_ftom.out
	exact $@ $^
	trace $@ $^

pnm_powtodb-libpd pnm_powtodb-pdlang: golden/libpd/pnm_powtodb.out
	exact $@ $^
	trace $@ $^

pnm_rmstodb-libpd pnm_rmstodb-pdlang: golden/libpd/pnm_rmstodb.out
	exact $@ $^
	trace $@ $^

pnm_dbtopow-libpd pnm_dbtopow-pdlang: golden/libpd/pnm_dbtopow.out
	exact $@ $^
	trace $@ $^

pnm_dbtorms-libpd pnm_dbtorms-pdlang: golden/libpd/pnm_dbtorms.out
	exact $@ $^
	trace $@ $^

# x_arithmetic.c: the unary maths classes, a float method only.
pnm_sin-libpd pnm_sin-pdlang: golden/libpd/pnm_sin.out
	exact $@ $^
	trace $@ $^

pnm_cos-libpd pnm_cos-pdlang: golden/libpd/pnm_cos.out
	exact $@ $^
	trace $@ $^

pnm_tan-libpd pnm_tan-pdlang: golden/libpd/pnm_tan.out
	exact $@ $^
	trace $@ $^

pnm_atan-libpd pnm_atan-pdlang: golden/libpd/pnm_atan.out
	exact $@ $^
	trace $@ $^

pnm_sqrt-libpd pnm_sqrt-pdlang: golden/libpd/pnm_sqrt.out
	exact $@ $^
	trace $@ $^

pnm_exp-libpd pnm_exp-pdlang: golden/libpd/pnm_exp.out
	exact $@ $^
	trace $@ $^

pnm_abs-libpd pnm_abs-pdlang: golden/libpd/pnm_abs.out
	exact $@ $^
	trace $@ $^

pnm_wrap-libpd pnm_wrap-pdlang: golden/libpd/pnm_wrap.out
	exact $@ $^
	trace $@ $^

# x_midi.c: `stripnote` has a float method only, `makenote` a float, `stop` and `clear` method (hvcc's makenote.pd,
# which the build expands, would send a note).
pnm_stripnote-libpd pnm_stripnote-pdlang: golden/libpd/pnm_stripnote.out
	exact $@ $^
	trace $@ $^

pnm_makenote-libpd pnm_makenote-pdlang: golden/libpd/pnm_makenote.out
	exact $@ $^
	trace $@ $^

# d_ctl.c: `line~` takes a float and `stop`. (Not `sig~`: the pd modes' own `sig~` before a message-fed signal
# inlet is not told from a user's, so a bang into a user `sig~` still lacks Pd's post.)
pnm_linesig-libpd pnm_linesig-pdlang: golden/libpd/pnm_linesig.out
	exact $@ $^
	trace $@ $^

# A scheduled `del 5` bang into `mtof` (Pd's post at 5 ms), after a `60` through the same box at load.
pnm_x_del-libpd pnm_x_del-pdlang: golden/libpd/pnm_x_del.out
	exact $@ $^
	trace $@ $^

# A bang into a sub-patch whose inlet feeds `abs` and `wrap` (one post each), then `-2.5` through both.
pnm_y_sub-libpd pnm_y_sub-pdlang: golden/libpd/pnm_y_sub.out
	exact $@ $^
	trace $@ $^

# One `t b b b` into `wrap`, `makenote` (the timed path: its `pipe`) and a `60` that plays a note through it.
pnm_z_fan-libpd pnm_z_fan-pdlang: golden/libpd/pnm_z_fan.out
	exact $@ $^
	trace $@ $^

# x_text.c: `text get` and `text delete` have a float method only (they build on the run-time queue, whose
# `error` print is the post). A bang into `text get`, then a `1` reads line 1.
pnm_textget-libpd pnm_textget-pdlang: golden/libpd/pnm_textget.out
	exact $@ $^
	trace $@ $^

# A bang into `text delete` (the text keeps its two lines), then a `0` deletes line 0: `text size` prints 1.
pnm_textdel-libpd pnm_textdel-pdlang: golden/libpd/pnm_textdel.out
	exact $@ $^
	trace $@ $^

# x_midi.c: `poly` takes a float, `stop`, `clear`, `resize` and `steal`. A bang at load, then at 5 ms from a `del`
# a bang and a note `60 100` (voice 1).
pnm_poly-libpd pnm_poly-pdlang: golden/libpd/pnm_poly.out
	exact $@ $^
	trace $@ $^
