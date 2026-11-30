# A `print` reached from a scheduled dispatch of the static loadbang schedule in libpd and pdlang mode
# (docs/DESIGN-control-runtime.md, the static schedule's print rule): a control `line`'s grain tick or a `del` bang
# prints at the dispatch's Pd time, its atoms the dispatch's values, as Pd's print. Each patch also drives an `osc~`'s
# gain or frequency into both `dac~` channels; each row checks the audio and the trace in libpd and pdlang mode vs
# libpd. Same row form as linestatic.mk.

# A loadbang ramp printed at each grain tick; the same ramp started by a `del`; `del` bangs straight into prints
# (one also setting a `*~` gain).
pli_a_loadramp-libpd pli_a_loadramp-pdlang: golden/libpd/pli_a_loadramp.out
	exact $@ $^
	trace $@ $^

pli_b_delramp-libpd pli_b_delramp-pdlang: golden/libpd/pli_b_delramp.out
	exact $@ $^
	trace $@ $^

pli_c_delbang-libpd pli_c_delbang-pdlang: golden/libpd/pli_c_delbang.out
	exact $@ $^
	trace $@ $^

# A print after a `[+ 0.5]` at each tick; two lines (different grains) into one print; a retarget mid-ramp from a
# `del`; a print through a `[t f f]`.
pli_d_add-libpd pli_d_add-pdlang: golden/libpd/pli_d_add.out
	exact $@ $^
	trace $@ $^

pli_e_twolines-libpd pli_e_twolines-pdlang: golden/libpd/pli_e_twolines.out
	exact $@ $^
	trace $@ $^

pli_f_retarget-libpd pli_f_retarget-pdlang: golden/libpd/pli_f_retarget.out
	exact $@ $^
	trace $@ $^

pli_g_trigger-libpd pli_g_trigger-pdlang: golden/libpd/pli_g_trigger.out
	exact $@ $^
	trace $@ $^
