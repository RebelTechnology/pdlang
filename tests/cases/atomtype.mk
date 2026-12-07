# Atom typing in libpd and pdlang mode (docs/DESIGN-parser.md 2.24): Pd types a message box's atom once, as it reads
# the file (src/m_binbuf.c `binbuf_text`'s float state machine at f009fd8d), so `inf`, `nan`, `-infinity` and `+5`
# are symbols, never numbers; pdlang reads a message atom the same way (`pdlex::atom_float`). Each patch sends such an
# atom from its `loadbang` into a box Pd drops it at with an error post, or, for `[+ inf]` and `[+~ inf]`, gives one as
# a creation argument. A row that pdlang builds checks the audio and the trace vs libpd; a row whose symbol message
# the static loadbang schedule does not lower is a `refused` row holding the refusal, and so is a creation argument
# `inf` (pdlang refuses it in every mode; Pd does not create `[+ inf]`, so that patch has no golden).

# `[inf 2(` and `[nan(` into `+~`'s signal inlet: Pd posts `no method for` the selector and drops the message, so the
# inlet keeps its 0; pdlang drops it with no post.
atyp_a_msg-libpd atyp_a_msg-pdlang: golden/libpd/atyp_a_msg.out
	exact $@ $^
	trace-except $@ $^ 'no method for'

atyp_i_nan-libpd atyp_i_nan-pdlang: golden/libpd/atyp_i_nan.out
	exact $@ $^
	trace-except $@ $^ 'no method for'

# `[inf(` into `[route float]`: a symbol message, so it leaves by the reject outlet (`rej: inf`).
atyp_l_route-libpd atyp_l_route-pdlang: golden/libpd/atyp_l_route.out
	exact $@ $^
	trace $@ $^

# A symbol atom the static schedule takes nowhere: `[2 inf(` (a list into `+~`), `[-infinity(` and `[+5(` (a
# selector that starts with a sign, into `+~`).
atyp_b_list-libpd atyp_b_list-pdlang:
	refused $@ $^ 'symbol atom `inf`: symbols other than `stop` are not supported by the static schedule'

atyp_j_minf-libpd atyp_j_minf-pdlang:
	refused $@ $^ 'symbol atom `-infinity`: symbols other than `stop` are not supported by the static schedule'

atyp_k_plus-libpd atyp_k_plus-pdlang:
	refused $@ $^ 'symbol atom `+5`: symbols other than `stop` are not supported by the static schedule'

# A symbol `inf` reaching a value box: `[symbol inf(` -> `[$1 2(` (its list into `+~` is unpacked), `[list inf 2(`
# -> `[unpack f f]`, `[2 inf(` -> `[pack 0 0]`, `[inf(` -> `[f]`.
atyp_e_dollar-libpd atyp_e_dollar-pdlang:
	refused $@ $^ '`unpack` (a box the compiler adds): value computation is not modelled by the static loadbang schedule'

atyp_f_unpack-libpd atyp_f_unpack-pdlang:
	refused $@ $^ '`unpack` (object 2): value computation is not modelled by the static loadbang schedule'

atyp_g_pack-libpd atyp_g_pack-pdlang:
	refused $@ $^ '`pack` (object 2): value computation is not modelled by the static loadbang schedule'

atyp_h_float-libpd atyp_h_float-pdlang:
	refused $@ $^ '`f` (object 2): value computation is not modelled by the static loadbang schedule'

# A creation argument `inf`: `[+~ inf]` (Pd reads it as 0) and `[+ inf]` (Pd does not create the box).
atyp_c_sigarg-libpd atyp_c_sigarg-pdlang:
	refused $@ $^ '`+~` (object 1) creation argument 1 is the text `inf`'

atyp_d_ctlarg-libpd atyp_d_ctlarg-pdlang:
	refused $@ $^ '`+` (object 2) creation argument 1 is the text `inf`'
