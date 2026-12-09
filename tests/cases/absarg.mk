# An abstraction's creation arguments parsed at load on the static loadbang schedule in libpd and pdlang mode
# (docs/DESIGN-control-runtime.md, "Scope rule"): each top-level patch is `osc~ 220 -> [paa_abs_<x> gain 0.5] ->
# dac~ 1`, and the abstraction (beside it, `inlet~ -> *~ -> outlet~`) turns its arguments into the `*~`'s gain from
# its loadbang, the value also printed (`v: ...`). The list holds the symbol `gain`: Pd's `list append` sends the
# list `gain 0.5` (`list_append_list`, src/x_list.c at f009fd8d), `list trim` the message `gain 0.5`
# (`list_trim_list`), which `route gain` matches by its selector (`route_anything`, src/x_connective.c). Each row
# checks the audio and the trace in libpd and pdlang mode vs libpd.

# `list append $1 $2 -> list trim -> route gain`: 0.5 into the `*~`.
paa_trim-libpd paa_trim-pdlang: golden/libpd/paa_trim.out
	exact $@ $^
	trace $@ $^

# The same, `route gain`'s output through `unpack f`.
paa_trim_up-libpd paa_trim_up-pdlang: golden/libpd/paa_trim_up.out
	exact $@ $^
	trace $@ $^

# `list append $1 $2 -> list split 1`, the tail through `unpack f`.
paa_split-libpd paa_split-pdlang: golden/libpd/paa_split.out
	exact $@ $^
	trace $@ $^

# `list append $1 $2 -> list length -> / 4`: the list's two atoms, 0.5.
paa_length-libpd paa_length-pdlang: golden/libpd/paa_length.out
	exact $@ $^
	trace $@ $^

# `symbol $1 -> sel gain -> f 0.5`: the symbol case matches.
paa_symsel-libpd paa_symsel-pdlang: golden/libpd/paa_symsel.out
	exact $@ $^
	trace $@ $^

# `f $2 -> list prepend $1 -> list trim -> route freq gain`, the `gain` case.
paa_prepend-libpd paa_prepend-pdlang: golden/libpd/paa_prepend.out
	exact $@ $^
	trace $@ $^

# Two instances of `paa_abs_trim`, `gain 0.5` and `gain 0.25`, in series: 0.125, two `v:` lines.
paa_two-libpd paa_two-pdlang: golden/libpd/paa_two.out
	exact $@ $^
	trace $@ $^

# `paa_abs_outer gain 0.5` passes `$1 $2` on to a `paa_abs_trim_up` inside it and prints its own `symbol $1`.
paa_nest-libpd paa_nest-pdlang: golden/libpd/paa_nest.out
	exact $@ $^
	trace $@ $^

# Silent in Pd, and so here. `list append $1 $2 -> route gain`: the list `gain 0.5` goes to route's list method,
# which matches its first atom only against float cases (`route_list`), so nothing is sent and nothing posted.
paa_noroute-libpd paa_noroute-pdlang: golden/libpd/paa_noroute.out
	exact $@ $^
	trace $@ $^

# `symbol $1 -> route gain -> f 0.5`: a `symbol gain` message's selector is `symbol` (`route_anything` matches the
# selector), so no case matches and the reject outlet, unconnected, sends nothing.
paa_symrt-libpd paa_symrt-pdlang: golden/libpd/paa_symrt.out
	exact $@ $^
	trace $@ $^

# `list append $1 $2 -> list trim -> route freq`: the reject outlet sends `gain 0.5` into `f 0.25`, which has no
# method for it (Pd posts "float: no method for 'gain'", in the trace; nothing is sent).
paa_rtrej-libpd paa_rtrej-pdlang: golden/libpd/paa_rtrej.out
	exact $@ $^
	trace $@ $^
