# Message-box dollar symbols (Pd's A_DOLLSYM: `$1-tbl`, `pre$2`, `$1-$3`) on the static loadbang schedule in libpd and
# pdlang mode (docs/DESIGN-control-runtime.md, "Message-box atoms"): each `$N` realised from the incoming message as
# Pd's `binbuf_realizedollsym` does (src/m_binbuf.c ~530-583 at f009fd8d; a float argument as `atom_string`'s `%g`),
# as a message argument and as a `;` part's destination. Each patch plays an `osc~` tone; each row checks the audio
# and the trace in libpd and pdlang mode vs libpd. Same row form as linestatic.mk.

# timbrestamp1's resize: `[$0]` and a size into `pack f f` into `[; $1-tbl resize $2(`, which resizes the patch's own
# `$0-tbl` at load (nothing reads the table: the row checks that the patch builds and plays as Pd does).
pdollsym_a_resize-libpd pdollsym_a_resize-pdlang: golden/libpd/pdollsym_a_resize.out
	exact $@ $^
	trace $@ $^

# Dollar symbols as arguments into `print`: two in one symbol, floats written as `%g` (0.5, 1e+06), a symbol argument.
pdollsym_b_print-libpd pdollsym_b_print-pdlang: golden/libpd/pdollsym_b_print.out
	exact $@ $^
	trace $@ $^

# A `;` destination `$1-x` realised to `7-x`: `[r 7-x]` prints, `[r 8-x]` does not.
pdollsym_c_recv-libpd pdollsym_c_recv-pdlang: golden/libpd/pdollsym_c_recv.out
	exact $@ $^
	trace $@ $^

# Two instances of an abstraction (pdollsym_tbl.pd), each resizing its own `$0-tbl` to its argument at load.
pdollsym_d_abs-libpd pdollsym_d_abs-pdlang: golden/libpd/pdollsym_d_abs.out
	exact $@ $^
	trace $@ $^

# A dollar-symbol destination and argument reached from a `del` bang (a scheduled dispatch).
pdollsym_e_del-libpd pdollsym_e_del-pdlang: golden/libpd/pdollsym_e_del.out
	exact $@ $^
	trace $@ $^
