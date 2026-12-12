# An object box's `$<digit>` written with no backslash before it (file text `a$1`: a hand-written file; Pd saves
# `a\$1`) in libpd and pdlang mode. Pd evaluates the file with no arguments (src/m_binbuf.c `binbuf_evalfile`), so
# such a `$N` (N > 0) posts `<atom>: argument number out of range` there, in an abstraction too, and the atom is kept
# for the box's creation, which expands it as it expands `a\$1`; a whole `$1` is 0. pdlang reads the box as Pd
# creates it and does not make the load-time post: those rows are `exact` and `trace-except` with it. A `$0` alone
# expands with no post: that row is `exact` and `trace`. Each patch plays an `osc~` into the `dac~` and runs from its
# loadbang.

# A loadbang into `[pdul_ab foo]`, whose `[s a$1]` reaches the root's `[r afoo]`, and whose `[r b$1]` the root's
# `[s bfoo]` reaches, each printed.
pdul_a_abs-libpd pdul_a_abs-pdlang: golden/libpd/pdul_a_abs.out
	exact $@ $^
	trace-except $@ $^ 'argument number out of range$$'

# The root (no arguments): a loadbang into `[s a$1]`, which reaches `[r a$1]` (Pd's name `a$1` both), and into a
# whole `[f $1]`, Pd's `[f 0]`, each printed.
pdul_b_root-libpd pdul_b_root-pdlang: golden/libpd/pdul_b_root.out
	exact $@ $^
	trace-except $@ $^ 'argument number out of range$$'

# A loadbang into the root's `[s $0-a]`, which reaches its `[r $0-a]`, and into `[pdul_zab]`, whose own `[s $0-a]`
# reaches its `[r $0-a]` and `[r \$0-a]`, not the root's, each printed.
pdul_c_zero-libpd pdul_c_zero-pdlang: golden/libpd/pdul_c_zero.out
	exact $@ $^
	trace $@ $^
