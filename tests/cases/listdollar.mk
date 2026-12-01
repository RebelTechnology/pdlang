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
