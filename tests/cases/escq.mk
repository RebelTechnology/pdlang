# Escaped texts in libpd and pdlang mode, read as Pd's `binbuf_text` + `binbuf_restore` read a box (src/m_binbuf.c
# at f009fd8d) and printed as `atom_string` writes a symbol (src/m_atom.c): a backslash before each `;` `,` `\`,
# space and a `$` before a digit. Each patch prints what its boxes send and drives a `dac~`; each row checks the audio
# and the trace vs libpd. Same row form as emptysym.mk.
# - pesq_a_mkfn: `makefilename` formats `%d\;y`, `a\;%d\;b`, `x\ y\;%d` and `x\ %d\,y` after a `[del 2]` (the
#   run-time queue): an escaped space beside an escaped `;` / `,` loses both escapes, so `x\ y\;%d` makes `x y;0`,
#   printed `x\ y\;0`.
# - pesq_b_symarg: a `[symbol x\\\,y]` banged after a `[del 2]` (the timed static schedule): the box holds `x,y`,
#   printed `x\,y`.
# - pesq_c_symargq: pesq_b_symarg banged by a `[metro 400]` (the run-time queue).
# - pesq_d_dolmsg: a message `[symbol \\\$0-c(` after a `[del 2]` (the timed static schedule): the plain symbol
#   `$0-c`, which no argument expands, printed `\$0-c`.
# - pesq_e_dolmsgq: pesq_d_dolmsg sent by a `[metro 400]` (the run-time queue).
# - pesq_f_spmsg: a message `[symbol x\ y(` after a `[del 2]` (the timed static schedule): one symbol `x y`, printed
#   `x\ y`.
# - pesq_f_spmsgq: pesq_f_spmsg with an `[r pin]` the host bangs at frame 0 into the `[del 2]` (the run-time queue).
# - pesq_g_semimsg: a message `[symbol a\\\;b(` after a `[del 2]` (the timed static schedule): the symbol `a;b`, no
#   `;` remote send, printed `a\;b`.
# - pesq_g_semimsgq: pesq_g_semimsg fed by an `[r pin]` as pesq_f_spmsgq (the run-time queue).
# - pesq_h_gluemsg: messages `[symbol x\,y(` and `[symbol foo\;bar(` after a `[del 2]` (the timed static schedule):
#   an escaped `,` / `;` inside a longer atom is part of the symbol, no separator, printed `x\,y` and `foo\;bar`.

pesq_a_mkfn-libpd pesq_a_mkfn-pdlang: golden/libpd/pesq_a_mkfn.out
	exact $@ $^
	trace $@ $^

pesq_b_symarg-libpd pesq_b_symarg-pdlang: golden/libpd/pesq_b_symarg.out
	exact $@ $^
	trace $@ $^

pesq_c_symargq-libpd pesq_c_symargq-pdlang: golden/libpd/pesq_c_symargq.out
	exact $@ $^
	trace $@ $^

pesq_d_dolmsg-libpd pesq_d_dolmsg-pdlang: golden/libpd/pesq_d_dolmsg.out
	exact $@ $^
	trace $@ $^

pesq_e_dolmsgq-libpd pesq_e_dolmsgq-pdlang: golden/libpd/pesq_e_dolmsgq.out
	exact $@ $^
	trace $@ $^

pesq_f_spmsg-libpd pesq_f_spmsg-pdlang: golden/libpd/pesq_f_spmsg.out
	exact $@ $^
	trace $@ $^

pesq_f_spmsgq-libpd pesq_f_spmsgq-pdlang: golden/libpd/pesq_f_spmsgq.out
	exact $@ $^
	trace $@ $^

pesq_g_semimsg-libpd pesq_g_semimsg-pdlang: golden/libpd/pesq_g_semimsg.out
	exact $@ $^
	trace $@ $^

pesq_g_semimsgq-libpd pesq_g_semimsgq-pdlang: golden/libpd/pesq_g_semimsgq.out
	exact $@ $^
	trace $@ $^

pesq_h_gluemsg-libpd pesq_h_gluemsg-pdlang: golden/libpd/pesq_h_gluemsg.out
	exact $@ $^
	trace $@ $^
