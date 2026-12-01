# A message box that starts with `list` on the run-time queue in libpd and pdlang mode: Pd's box sends a list
# (`messresponder_list`, src/g_text.c at f009fd8d), so a consumer sees the atoms after the `list` word: `print`
# writes a list led by a float without it (`print_list`, src/x_interface.c), `unpack` splits the atoms and sends a
# symbol as `symbol s` (`unpack_list`, src/x_connective.c). Each patch is metro-driven, prints what it checks and
# drives a `dac~`; each row checks the audio and the trace in libpd and pdlang mode vs libpd. Same row form as
# listright.mk.

# `[list foo $1( -> [unpack s 0]`, the float outlet to audio.
plsel_a_unps0-libpd plsel_a_unps0-pdlang: golden/libpd/plsel_a_unps0.out
	exact $@ $^
	trace $@ $^

# `[list $1 foo( -> [unpack f s]`, the float outlet to audio.
plsel_b_unpfs-libpd plsel_b_unpfs-pdlang: golden/libpd/plsel_b_unpfs.out
	exact $@ $^
	trace $@ $^

# `[list foo $1( -> [unpack s f]`, both outlets printed (`a: symbol foo`, `b: 0`).
plsel_c_unpsf-libpd plsel_c_unpsf-pdlang: golden/libpd/plsel_c_unpsf.out
	exact $@ $^
	trace $@ $^

# The static loadbang schedule: a loadbang-only `[list foo 3( -> [unpack s 0]`, the float outlet to audio (the
# schedule's simulation carries the symbol to the symbol slot, tests/cases/simsym.mk).
plsel_d_static-libpd plsel_d_static-pdlang: golden/libpd/plsel_d_static.out
	exact $@ $^
	trace $@ $^

# `[foo $1( -> [unpack s f]`, no `list` word: atom 0 is the selector, sent as `symbol foo`.
plsel_e_anyth-libpd plsel_e_anyth-pdlang: golden/libpd/plsel_e_anyth.out
	exact $@ $^
	trace $@ $^

# `[list $1 7( -> [unpack f f]`, both outlets printed, outlet 0 to audio.
plsel_f_unpff-libpd plsel_f_unpff-pdlang: golden/libpd/plsel_f_unpff.out
	exact $@ $^
	trace $@ $^

# `[list $1 7(` printed straight (`m: 0 7`) and through `[list split 1]`.
plsel_g_print-libpd plsel_g_print-pdlang: golden/libpd/plsel_g_print.out
	exact $@ $^
	trace $@ $^

# `list`-led messages into `route`: float keys (`[route 0]`) and symbol keys (`[route foo list]`, where a list of
# two atoms or more is routed as `list`).
plsel_h_route-libpd plsel_h_route-pdlang: golden/libpd/plsel_h_route.out
	exact $@ $^
	trace $@ $^

# `[list $1 7(` into `[pack f f]` and `[pack 0 0 0]`, printed.
plsel_i_pack-libpd plsel_i_pack-pdlang: golden/libpd/plsel_i_pack.out
	exact $@ $^
	trace $@ $^

# `[list $1 7(` and `[list foo $1(` through `[t a]`, printed, then split by `unpack`.
plsel_j_trig-libpd plsel_j_trig-pdlang: golden/libpd/plsel_j_trig.out
	exact $@ $^
	trace $@ $^
