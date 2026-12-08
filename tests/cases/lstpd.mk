# Pd's `list store` methods, `list split`'s split point and a `list append` fed back into itself (src/x_list.c at
# f009fd8d), at load in libpd and pdlang mode, on the static loadbang schedule. Pd's console posts (`badarg`, an index
# out of range, `no method`, `inlet_wrong`, `no such object`) are `error` lines of the trace, as pdlang prints them.
# Each patch prints what the list objects send, holds an idle `[r pin]` and a `[*~ 0]` carrier and drives a
# `dac~`; each row checks the audio and the trace vs libpd. Same row form as listbang.mk.

# `[1 2(` into `list append`, its output through `t a a` back into its own right inlet: `1 2`.
lspd_a_reentrant-libpd lspd_a_reentrant-pdlang: golden/libpd/lspd_a_reentrant.out
	exact $@ $^
	trace $@ $^

# `[symbol x(` into `list split`'s right inlet (Pd's float inlet posts "inlet: expected 'float' but got 'symbol'"
# and keeps the point 0), then `[1 2(`: an empty head (`bang`).
lspd_b_splitsym-libpd lspd_b_splitsym-pdlang: golden/libpd/lspd_b_splitsym.out
	exact $@ $^
	trace $@ $^

# `[get(` with no index into `list store` holding `1 2`: Pd's `badarg` post, nothing out.
lspd_c_getnoidx-libpd lspd_c_getnoidx-pdlang: golden/libpd/lspd_c_getnoidx.out
	exact $@ $^
	trace $@ $^

# `[set -1 5(` into `list store` holding `1 2`: Pd posts the index out of range; a bang then outputs `1 2`.
lspd_d_setneg-libpd lspd_d_setneg-pdlang: golden/libpd/lspd_d_setneg.out
	exact $@ $^
	trace $@ $^

# `[set 0 z(` through `list trim` into `list store` holding `1 2`, then a bang: `list z 2`.
lspd_e_setfed-libpd lspd_e_setfed-pdlang: golden/libpd/lspd_e_setfed.out
	exact $@ $^
	trace $@ $^

# Symbols stored from the right inlet, then get / set ranges (one `set` past the end posts), `insert` after them,
# `delete`, `append`, `prepend` and a float into the left inlet.
lspd_f_ranges-libpd lspd_f_ranges-pdlang: golden/libpd/lspd_f_ranges.out
	exact $@ $^
	trace $@ $^

# `[send foo(` into `list store` holding `10 20 30`: `[r foo]` prints it at once.
lspd_g_sendprint-libpd lspd_g_sendprint-pdlang: golden/libpd/lspd_g_sendprint.out
	exact $@ $^
	trace $@ $^

# `[send 5(` into `list store`: Pd's `badarg` post, nothing sent.
lspd_h_sendfloat-libpd lspd_h_sendfloat-pdlang: golden/libpd/lspd_h_sendfloat.out
	exact $@ $^
	trace $@ $^

# `[send foo(` into `list store` holding `3`, `[r foo] -> [+ 1] -> [print F]`: `4`.
lspd_i_sendrecv-libpd lspd_i_sendrecv-pdlang: golden/libpd/lspd_i_sendrecv.out
	exact $@ $^
	trace $@ $^

# `list store` holding `1 2 3`: get ranges (outside the list: a bang out of the right outlet), a `get` and a `delete`
# with a symbol argument (Pd's `badarg` posts), `set` past the end and up to it, `insert` / `delete` out of range,
# `foo 1` (Pd's `no method` post), `send bar` to a name nothing is bound to (Pd's `no such object` post), `delete 1`,
# and `send baz` into `[r baz]`.
lspd_j_methods-libpd lspd_j_methods-pdlang: golden/libpd/lspd_j_methods.out
	exact $@ $^
	trace $@ $^
