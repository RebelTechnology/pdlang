# Lists led by `list` and lists holding symbols on the static loadbang schedule in libpd and pdlang mode
# (docs/DESIGN-control-runtime.md, "Scope rule (B26)"): Pd's message box sends `list a b ...` as the list of the
# atoms after the word (`messresponder_list`, src/g_text.c at f009fd8d), `print` writes a list led by a float
# without it and a one-symbol list as `symbol s` (`print_list`, src/x_interface.c), and `unpack` sends each atom by
# its slot's type, a symbol as `symbol s` (`unpack_list`, src/x_connective.c). Each patch runs from its loadbang
# alone (no timing class) and drives a `dac~`; each row checks the audio and the trace in libpd and pdlang mode vs
# libpd. The run-time queue's rows of the same messages: listsel.mk.

# Six boxes (`list 0 7`, `list foo 3`, `foo 3`, `list foo`, `list`, `list 2 foo 7`) printed straight and three
# through `unpack f f` / `unpack s f` / `unpack f s f`; a constant tone.
pss_a_print-libpd pss_a_print-pdlang: golden/libpd/pss_a_print.out
	exact $@ $^
	trace $@ $^

# `[list foo 3( -> [unpack s 0]`, both outlets printed (`b: 3`, `a: symbol foo`).
pss_b_unps0print-libpd pss_b_unps0print-pdlang: golden/libpd/pss_b_unps0print.out
	exact $@ $^
	trace $@ $^

# `[foo 3( -> [unpack s f]` (atom 0 is the selector), the float outlet / 40 into a `sig~`.
pss_d_anyth-libpd pss_d_anyth-pdlang: golden/libpd/pss_d_anyth.out
	exact $@ $^
	trace $@ $^

# `[list foo 3( -> [list split 1]`, the tail `3` through `[f]` / 40 into a `sig~`.
pss_e_split-libpd pss_e_split-pdlang: golden/libpd/pss_e_split.out
	exact $@ $^
	trace $@ $^

# `[list 2 foo 7( -> [unpack f s f]`, outlets 0 and 2 summed / 40 into a `sig~`.
pss_f_unpfsf-libpd pss_f_unpfsf-pdlang: golden/libpd/pss_f_unpfsf.out
	exact $@ $^
	trace $@ $^

# `[list 0.5 7( -> [unpack f f]` (floats only): outlet 0 into the left channel's `sig~`, outlet 1 / 40 into the
# right's.
pss_g_floats-libpd pss_g_floats-pdlang: golden/libpd/pss_g_floats.out
	exact $@ $^
	trace $@ $^
