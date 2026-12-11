# A `print` on the run-time queue in libpd and pdlang mode writes each symbol after the message's first word as Pd's
# `print_anything` / `print_list` (src/x_interface.c:80-135 at f009fd8d) do, through `atom_string`
# (src/m_atom.c:83-109): a `;` `,` `\` and space quoted with a `\`, and a `$` before a digit. The id texts the
# queue's symbol table holds stay raw (they also name sends and receives); the print reads a quoted copy. Each patch
# drives a `dac~` and runs from its loadbang; each row checks the audio and the trace (Pd's posts included) in libpd
# and pdlang mode vs libpd.

# A constant `[symbol a-\\\$0]` (the plain symbol `a-$0`) and a constant `3` into `[makefilename \\\$0-rm-%d]`
# (the string `$0-rm-3`), each printed.
pqprt_a_sym-libpd pqprt_a_sym-pdlang: golden/libpd/pqprt_a_sym.out
	exact $@ $^
	trace $@ $^

# A `metro 100` counter through `mod 3` into `[makefilename \\\$0-rm-%d]` (run-time ids `$0-rm-0` to `$0-rm-2`),
# printed, and held by a `symbol` that a `sel 1` bangs into a second print.
pqprt_b_dollar-libpd pqprt_b_dollar-pdlang: golden/libpd/pqprt_b_dollar.out
	exact $@ $^
	trace $@ $^

# The counter into `[makefilename %3d]` (glibc pads with spaces) and `[makefilename x\ %d]`, each printed.
pqprt_c_pad-libpd pqprt_c_pad-pdlang: golden/libpd/pqprt_c_pad.out
	exact $@ $^
	trace $@ $^

# The counter into formats holding a `;`, a `,` and backslashes as the file spells them: `a\;%d` and `a\\\,%d` are
# `a;%d` and `a,%d`, `a\\%d` is `a%d` and `a\\\\%d` is `a\%d` (`binbuf_text`, then `binbuf_restore`, src/m_binbuf.c,
# each take one level of escapes off), each printed.
pqprt_d_sep-libpd pqprt_d_sep-pdlang: golden/libpd/pqprt_d_sep.out
	exact $@ $^
	trace $@ $^
