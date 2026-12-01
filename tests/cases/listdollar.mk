# List messages on the run-time queue in libpd and pdlang mode, vs Pd 0.56 (src/ at f009fd8d): `$k` of a message box
# a `list`-led message reaches names the atoms after the `list` word (`message_list`, src/g_text.c, hands
# `binbuf_eval` the list's atoms), in the box's own atoms and in its `;` parts; a bare `[list(` box sends the empty
# list, which `print` writes as `bang` (`print_list`, src/x_interface.c) and a value object takes as a bang
# (`pd_defaultlist`, src/m_class.c). Each patch is metro-driven, prints what it checks and drives a `dac~`; each row
# checks the audio and the trace in libpd and pdlang mode vs libpd. Same row form as listsel.mk.

# `[list foo $1( -> [$2 $1(` (`k: 0 foo`) and `[list foo bar $1( -> [$3 $1 $2(` (`k3: 0 foo bar`), printed.
pldl_a_listk-libpd pldl_a_listk-pdlang: golden/libpd/pldl_a_listk.out
	exact $@ $^
	trace $@ $^

# A bare `[list(` into `[print bare]` (`bare: bang`), `[f 5]` (`f5: 5`) and `[t b b]`.
pldl_b_baref-libpd pldl_b_baref-pdlang: golden/libpd/pldl_b_baref.out
	exact $@ $^
	trace $@ $^

# A bare `[list(` into `[print bare]` and `[t b b]` only.
pldl_d_bare-libpd pldl_d_bare-pdlang: golden/libpd/pldl_d_bare.out
	exact $@ $^
	trace $@ $^

# `[list foo $1( -> [; dst $2 $1(` and `[list foo bar $1( -> [; dst3 $3 $1 $2(`, each target printed.
pldl_e_semik-libpd pldl_e_semik-pdlang: golden/libpd/pldl_e_semik.out
	exact $@ $^
	trace $@ $^

# unpack's type check (`unpack_list`, src/x_connective.c): an atom whose type is not its slot's posts `unpack: type
# mismatch` and sends nothing from that slot; the other slots still send, right to left. `[list $1 2( -> [unpack s
# f]` (`b: 2`, the post; outlet 1 to audio), `[list $1 foo( -> [unpack s s]` (`d: symbol foo`, the post) and `->
# [unpack f f]` (the post, `e: 0`).
pldl_c_unptype-libpd pldl_c_unptype-pdlang: golden/libpd/pldl_c_unptype.out
	exact $@ $^
	trace $@ $^

# `[list foo $1(` into `[unpack symbol float]` and `[unpack s f]`: a slot's type is the first letter of its word
# (`unpack_new`, src/x_connective.c), so both send `symbol foo` and the count, each printed.
pldl_f_unpword-libpd pldl_f_unpword-pdlang: golden/libpd/pldl_f_unpword.out
	exact $@ $^
	trace $@ $^
