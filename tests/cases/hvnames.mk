# Names hvcc mode reads as its own, read as Pd reads them in libpd and pdlang mode: a box argument holding `$1` and
# `$10` (Pd's load-time `binbuf_realizedollsym`, src/m_binbuf.c at f009fd8d: each `$` takes the longest number after
# it, a number past the arguments stays as written), a user `x.pd` in a declared folder beside Pd's `poly` (a C
# class, src/x_midi.c, which loads no file), and `__hv_init`, an ordinary send / receive name in Pd. hvcc mode
# refuses each of these patches. Each patch plays an `osc~` tone; each row checks the audio and the trace in libpd
# and pdlang mode vs libpd. Same row form as linestatic.mk.

# `[symbol \$1-\$10]` in the root (no arguments: it prints `\$1-\$10`), and in an abstraction given eleven
# arguments (`\$1-\$10`, `\$10\$1`, `\$11x\$1`, `\$100-\$2`: `a-j`, `ja`, `kxa`, `\$100-b`).
phn_a_dollroot-libpd phn_a_dollroot-pdlang: golden/libpd/phn_a_dollroot.out
	exact $@ $^
	trace $@ $^

phn_b_dollabs-libpd phn_b_dollabs-pdlang: golden/libpd/phn_b_dollabs.out
	exact $@ $^
	trace $@ $^

# `[poly 2]` fed `60 100` beside `declare -path phn_d`, whose `x.pd` hvcc's library `poly.pd` would load.
phn_c_poly-libpd phn_c_poly-pdlang: golden/libpd/phn_c_poly.out
	exact $@ $^
	trace $@ $^

# A `[; __hv_init bang(` 10 ms after load into `[r __hv_init]`; a `tgl` whose receive name is `__hv_init`, nothing
# sending to it, and the same `tgl` sent `1` at load.
phn_e_hvsend-libpd phn_e_hvsend-pdlang: golden/libpd/phn_e_hvsend.out
	exact $@ $^
	trace $@ $^

phn_f_hvgui-libpd phn_f_hvgui-pdlang: golden/libpd/phn_f_hvgui.out
	exact $@ $^
	trace $@ $^

phn_g_hvguiset-libpd phn_g_hvguiset-pdlang: golden/libpd/phn_g_hvguiset.out
	exact $@ $^
	trace $@ $^
