# Pd's `sel` / `select` / `route` as `select_new` and `route_new` create them (src/x_connective.c at f009fd8d), in
# libpd and pdlang mode. A box of mixed arguments takes its first argument's type for every case (`atom_getfloatarg`:
# a symbol case of a float box is 0; `atom_getsymbolarg`: a float case of a symbol box is the empty symbol, which a
# bare `symbol` matches). Duplicate cases are accepted, the first one matching (`route_list`, `route_anything`,
# `sel2_float`, `sel2_symbol` return on the first hit). Both select classes have only a float and a symbol method, so
# any other selector falls to `pd_defaultanything` (src/m_class.c), which posts `select: no method for '<sel>'` and
# sends nothing; the trace holds the post as an `error:` line. Each patch drives a `dac~`; each row checks the audio
# and the trace vs libpd. The `q` patches take the run-time queue (an `[r pin]` the `.events` file bangs), the others
# the static loadbang schedule.

# Typing: `route 1 foo bar` (the cases 1 0 0: every message led by a symbol leaves the reject outlet whole), `sel 1
# foo` (`symbol foo` is rejected) and `sel foo 1` (a bare `symbol` matches the second case).
smx_a_type-libpd smx_a_type-pdlang: golden/libpd/smx_a_type.out
	exact $@ $^
	trace $@ $^

smx_b_typeq-libpd smx_b_typeq-pdlang: golden/libpd/smx_b_typeq.out
	exact $@ $^
	trace $@ $^

# Duplicate cases: `route 0 0`, `route 1 0 0`, `sel 1 1` and `route foo foo`, the first case taking each match
# (hvcc mode refuses each: hvrefused.mk's `e05_sel_duplicate_hash-hvcc`).
smx_c_dup-libpd smx_c_dup-pdlang: golden/libpd/smx_c_dup.out
	exact $@ $^
	trace $@ $^

smx_d_dupq-libpd smx_d_dupq-pdlang: golden/libpd/smx_d_dupq.out
	exact $@ $^
	trace $@ $^

# No method: `foo` into `sel 1 foo`, `foo` and `bar 1` into `sel foo bar`, `foo` into `sel 3` and `bar 1` into
# `select foo` post Pd's text; the floats and symbols beside them keep their paths.
smx_e_nometh-libpd smx_e_nometh-pdlang: golden/libpd/smx_e_nometh.out
	exact $@ $^
	trace $@ $^

smx_f_nomethq-libpd smx_f_nomethq-pdlang: golden/libpd/smx_f_nomethq.out
	exact $@ $^
	trace $@ $^
