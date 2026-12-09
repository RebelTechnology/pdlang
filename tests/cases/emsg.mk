# Message boxes in libpd and pdlang mode, vs libpd (Pd 0.56-5, pure-data f009fd8d). An empty message box: any message
# into it is `binbuf_eval` of an empty binbuf (src/g_text.c `message_bang` / `message_float` / `message_list` /
# `message_anything`, src/m_binbuf.c), so nothing is sent and nothing posted, on the static loadbang schedule (the
# `_lb` row, an idle `[r pin]`) and on the run-time queue (the `metro` rows, a `[r pin]` into the metro). A dollar
# symbol (`$0-$1`, `$1-x`) on the run-time queue, realised from the incoming message as Pd's
# `binbuf_realizedollsym` does (a message box's `$0` is 0, a float's text `%g`). Each patch plays an `osc~` into
# the `dac~`; each row checks the audio and the trace vs libpd.

# At load, `[t b b b]`: a bang into an empty box, `[3(` into another, then `[1(`: only `Y: 1` prints.
emsg_a_lbbang-libpd emsg_a_lbbang-pdlang: golden/libpd/emsg_a_lbbang.out
	exact $@ $^
	trace $@ $^

# Per `[metro 100]` tick, `[t b b]`: a bang into an empty box, then `[1(`: `Y: 1` each tick, never `X`.
emsg_b_metrobang-libpd emsg_b_metrobang-pdlang: golden/libpd/emsg_b_metrobang.out
	exact $@ $^
	trace $@ $^

# Per `[metro 100]` tick, `[t b b]`: `[f 3]`'s float into an empty box, then `[1(`: `Y: 1` each tick.
emsg_c_metrofloat-libpd emsg_c_metrofloat-pdlang: golden/libpd/emsg_c_metrofloat.out
	exact $@ $^
	trace $@ $^

# Per `[metro 100]` tick, `[t b b b]`: the list `[1 2 3(` and the message `[foo 4(` into an empty box, then `[1(`:
# `Y: 1` each tick.
emsg_d_metrolist-libpd emsg_d_metrolist-pdlang: golden/libpd/emsg_d_metrolist.out
	exact $@ $^
	trace $@ $^

# Per `[metro 100]` tick: `[f 5]` -> `[$0-$1(` -> `[print d]`: `d: 0-5`.
emsg_e_dzero-libpd emsg_e_dzero-pdlang: golden/libpd/emsg_e_dzero.out
	exact $@ $^
	trace $@ $^

# Per `[metro 100]` tick: `[f 5]` -> `[$1-x(` -> `[print d]`: `d: 5-x`.
emsg_f_donex-libpd emsg_f_donex-pdlang: golden/libpd/emsg_f_donex.out
	exact $@ $^
	trace $@ $^

# Per `[metro 100]` tick: a counter `[f]` x `[+ 1]` x `[mod 2]` -> `[sel 0]` picks `[symbol foo(` or `[symbol bar(`
# into `[symbol]` -> `[$1-x $0-$1(` -> `[print d]`: `d: foo-x 0-foo`, then `d: bar-x 0-bar`, in turn.
emsg_g_dsymid-libpd emsg_g_dsymid-pdlang: golden/libpd/emsg_g_dsymid.out
	exact $@ $^
	trace $@ $^
