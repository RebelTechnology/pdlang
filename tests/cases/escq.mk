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
# - pesq_i_seqsp: a `,`-sequenced message `[symbol a\ b, symbol c\;d, 5(` after a `[del 2]` (the timed static
#   schedule): each part is one message, its escaped space or `;` held in its symbol (`c\;d` is no `;` remote send),
#   printed `a\ b`, `c\;d`, `5`.
# - pesq_j_seqcomma: `[symbol x\ y, 7, symbol p\,q(` after a `[del 2]` (the timed static schedule): the escaped `,`
#   inside `p\,q` is part of the symbol, no separator.
# - pesq_k_seqsemi: `[1, symbol a\\\;b, 2(` after a `[del 2]` (the timed static schedule): the symbol `a;b` between two
#   floats, printed `a\;b`.
# - pesq_l_seqq: pesq_i_seqsp's box fed by a `[metro 300]` that a `[del 500]` stops (the run-time queue).
# - pesq_m_dolsp: the abstraction pesq_abs_dolsp, given `foo`, sends its `[list append \$1]`'s `list foo` into a
#   message `[symbol \$1\ x(` after a `[del 2]` (the timed static schedule): `\$1\ x` is one dollar symbol, `$1 x`,
#   which the incoming `foo` realises to `foo x` (`binbuf_realizedollsym`), printed `foo\ x`.
# - pesq_m_dolspq: pesq_m_dolsp banged by a `[metro 400]` (the run-time queue).
# - pesq_n_dolseq: pesq_m_dolsp with the `,`-sequenced box `[symbol \$1\ x, 5(` (pesq_abs_dolseq): `foo\ x`, `5`.
# - pesq_n_dolseqq: pesq_n_dolseq banged by a `[metro 400]` (the run-time queue).
# - pesq_n_dolsemi: pesq_m_dolsp with `[symbol \$1\;x(` (pesq_abs_dolsemi): one dollar symbol `$1;x`, no `;`
#   remote send, printed `foo\;x`.
# - pesq_o_lsdol: `[symbol foo]` into `[list \$1 a\\\;b(` into a `[list store]` after a `[del 2]`: refused as the
#   same box without the symbol `a;b` is (the `symbol` feeding only plain message boxes into a `list store` is
#   stored as a hash, which no scheduled bang carries); Pd prints `list foo a\;b`.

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

pesq_i_seqsp-libpd pesq_i_seqsp-pdlang: golden/libpd/pesq_i_seqsp.out
	exact $@ $^
	trace $@ $^

pesq_j_seqcomma-libpd pesq_j_seqcomma-pdlang: golden/libpd/pesq_j_seqcomma.out
	exact $@ $^
	trace $@ $^

pesq_k_seqsemi-libpd pesq_k_seqsemi-pdlang: golden/libpd/pesq_k_seqsemi.out
	exact $@ $^
	trace $@ $^

pesq_l_seqq-libpd pesq_l_seqq-pdlang: golden/libpd/pesq_l_seqq.out
	exact $@ $^
	trace $@ $^

pesq_m_dolsp-libpd pesq_m_dolsp-pdlang: golden/libpd/pesq_m_dolsp.out
	exact $@ $^
	trace $@ $^

pesq_m_dolspq-libpd pesq_m_dolspq-pdlang: golden/libpd/pesq_m_dolspq.out
	exact $@ $^
	trace $@ $^

pesq_n_dolseq-libpd pesq_n_dolseq-pdlang: golden/libpd/pesq_n_dolseq.out
	exact $@ $^
	trace $@ $^

pesq_n_dolseqq-libpd pesq_n_dolseqq-pdlang: golden/libpd/pesq_n_dolseqq.out
	exact $@ $^
	trace $@ $^

pesq_n_dolsemi-libpd pesq_n_dolsemi-pdlang: golden/libpd/pesq_n_dolsemi.out
	exact $@ $^
	trace $@ $^

pesq_o_lsdol-libpd pesq_o_lsdol-pdlang:
	refused $@ $^ '`symbol` (object 4): a value / routing / conversion object'
