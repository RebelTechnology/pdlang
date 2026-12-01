# Pd's `list length`, `list split` and `list store` (src/x_list.c at f009fd8d) on a bang and with creation atoms, in
# libpd and pdlang mode: a bang is the empty list of Pd's list methods (`pd_defaultbang`), and `list store <atoms>`
# stores its creation atoms (`list_store_new`). Each patch prints what the list objects send and drives a `dac~`;
# each row checks the audio and the trace in libpd and pdlang mode vs libpd. Same row form as signal.mk.

# A bang (a `[bang(` and a loadbang's own), an empty `[list(` and `[foo 3(` into `list length` at load: 0, 0, 0, 2.
plb_a_length-libpd plb_a_length-pdlang: golden/libpd/plb_a_length.out
	exact $@ $^
	trace $@ $^

# A bang into `list split` with no creation argument (split at 0: outlet 1, then outlet 0) and into `list split 2`
# (outlet 2); `[1 2(` and `[foo 3(` into a bare `list split` at load.
plb_b_split-libpd plb_b_split-pdlang: golden/libpd/plb_b_split.out
	exact $@ $^
	trace $@ $^

# `list store 1 2` banged at load outputs `1 2`; `[3 4(` into `list store 9` outputs `3 4 9`.
plb_c_store-libpd plb_c_store-pdlang: golden/libpd/plb_c_store.out
	exact $@ $^
	trace $@ $^

# Symbol creation atoms (`list store foo 2`, `list store bar` banged), a list ahead of `x 1`, inlet 1 replacing
# `1 2`, `append 3 y` then a bang, and `[symbol z(` into `list store 1 w`.
plb_d_storesym-libpd plb_d_storesym-pdlang: golden/libpd/plb_d_storesym.out
	exact $@ $^
	trace $@ $^

# A metro's and a `del`'s bang into `list length` (the run-time queue): 0 each time.
plb_e_timed-libpd plb_e_timed-pdlang: golden/libpd/plb_e_timed.out
	exact $@ $^
	trace $@ $^

# A bang into `list append 5`, `list prepend 5`, `list trim`, a bare `list store`, `list` and `list append` at load.
plb_f_fine-libpd plb_f_fine-pdlang: golden/libpd/plb_f_fine.out
	exact $@ $^
	trace $@ $^

# A `del`'s bang into `list store 1 2` and into `list length` (scheduled dispatches of the static schedule).
plb_g_storedel-libpd plb_g_storedel-pdlang: golden/libpd/plb_g_storedel.out
	exact $@ $^
	trace $@ $^
