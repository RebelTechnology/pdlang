# Atom typing in libpd and pdlang mode (docs/DESIGN-parser.md 2.24): Pd types a message box's atom once, as it reads
# the file (src/m_binbuf.c `binbuf_text`'s float state machine at f009fd8d), so `inf`, `nan`, `-infinity` and `+5`
# are symbols, never numbers; pdlang reads a message atom the same way (`pdlex::atom_float`). Each patch sends such an
# atom from its `loadbang` into a box Pd drops it at with an error post, or gives one as a creation argument, which
# Pd types by the same rule. A row that pdlang builds checks the audio and the trace vs libpd; a row whose symbol
# message the static loadbang schedule does not lower is a `refused` row holding the refusal, and so is a control
# binop given a symbol creation argument (Pd does not create `[+ inf]`, so that patch has no golden).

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
# -> `[unpack f f]`, `[2 inf(` -> `[pack 0 0]`; `[inf(` -> `[f]` builds (below).
atyp_e_dollar-libpd atyp_e_dollar-pdlang:
	refused $@ $^ '`unpack` (a box the compiler adds): value computation is not modelled by the static loadbang schedule'

atyp_f_unpack-libpd atyp_f_unpack-pdlang:
	refused $@ $^ '`unpack` (object 2): value computation is not modelled by the static loadbang schedule'

atyp_g_pack-libpd atyp_g_pack-pdlang:
	refused $@ $^ '`pack` (object 2): value computation is not modelled by the static loadbang schedule'

# `[inf(` -> `[f]`: Pd's `float` has no method for the selector `inf`; it posts "float: no method for 'inf'" and
# sends nothing, so the `sig~` keeps its 0, as here (the post in both traces).
atyp_h_float-libpd atyp_h_float-pdlang: golden/libpd/atyp_h_float.out
	exact $@ $^
	trace $@ $^

# A creation argument is typed by the same rule. `[+~ inf]`: a symbol argument of an `A_GIMME` class, read as 0.
atyp_c_sigarg-libpd atyp_c_sigarg-pdlang: golden/libpd/atyp_c_sigarg.out
	exact $@ $^
	trace $@ $^

# `[sel inf]` takes `symbol inf` by its symbol case (`SELHIT: bang`) and posts `no method for 'inf'` for the message
# `inf`; `[route nan]` routes the message `nan` (`RHIT: bang`).
atyp_m_selarg-libpd atyp_m_selarg-pdlang: golden/libpd/atyp_m_selarg.out
	exact $@ $^
	trace $@ $^

# `[symbol inf]` outputs `symbol inf`; `[list append +5]` appends the symbol `+5` (`LST: 1 +5`).
atyp_n_symarg-libpd atyp_n_symarg-pdlang: golden/libpd/atyp_n_symarg.out
	exact $@ $^
	trace $@ $^

# A control binop's creation argument is an `A_DEFFLOAT`: Pd does not create `[+ inf]` or `[+ foo]` (bad arguments),
# so these patches have no golden.
atyp_d_ctlarg-libpd atyp_d_ctlarg-pdlang:
	refused $@ $^ '`+` creation arg 1 is not a number: vanilla Pd does not create the object (bad arguments)'

atyp_o_fooctl-libpd atyp_o_fooctl-pdlang:
	refused $@ $^ '`+` creation arg 1 is not a number: vanilla Pd does not create the object (bad arguments)'

# The same rule holds for a box no message reaches (`[+ foo]` beside an audible `osc~`: Pd posts `couldn't create`
# and runs the patch without the box) and for every control binop (`[div foo]`, `[min foo]`, `[max foo]`,
# `[log foo]` fed at loadbang). hvcc mode reads hvcc's way: an unfed `[+ foo]` builds with k = 0 and the
# `-Wbinop-argument` warning, a fed `div` / `min` / `max` symbol argument and any `log` argument are refused.
atyp_p_binfoo-libpd atyp_p_binfoo-pdlang:
	refused $@ $^ '`+` (object 2): `+` creation arg 1 is not a number: vanilla Pd does not create the object (bad arguments)'

atyp_p_binfoo-hvcc: golden/hvcc/atyp_p_binfoo.out
	exact $@ $^
	trace $@ $^

atyp_q_divfoo-libpd atyp_q_divfoo-pdlang:
	refused $@ $^ '`div` (object 2): `div` creation arg 1 is not a number: vanilla Pd does not create the object (bad arguments)'

atyp_q_divfoo-hvcc:
	refused $@ $^ '`div` (object 2): a control binop needs no creation arg or one number (other args are not verified)'

atyp_r_mmlfoo-libpd atyp_r_mmlfoo-pdlang:
	refused $@ $^ '`min` (object 2): `min` creation arg 1 is not a number: vanilla Pd does not create the object (bad arguments)'
	refused $@ $^ '`max` (object 3): `max` creation arg 1 is not a number: vanilla Pd does not create the object (bad arguments)'
	refused $@ $^ '`log` (object 4): `log` creation arg 1 is not a number: vanilla Pd does not create the object (bad arguments)'

atyp_r_mmlfoo-hvcc:
	refused $@ $^ '`min` (object 2): a control binop needs no creation arg or one number (other args are not verified)'
	refused $@ $^ '`max` (object 3): a control binop needs no creation arg or one number (other args are not verified)'
	refused $@ $^ '`log` (object 4): a control unop takes no creation arg in hvcc (its libs/pd abstraction has no `$$1`), so one is not supported'
