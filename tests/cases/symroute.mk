# A constant message whose selector is a symbol (`-gain 0.5`) into `route` / `select` with symbol cases on the
# static loadbang schedule in libpd and pdlang mode (docs/DESIGN-control-runtime.md, "Scope rule"): the shape of an
# abstraction that parses its flags at load. Pd's `route_anything` (src/x_connective.c at f009fd8d) matches the
# selector against the symbol cases and sends the rest of the message (`outlet_anything` when the next atom is a
# symbol, `outlet_list` otherwise, a bang when nothing is left), the reject outlet the whole message; `route_list`
# matches a list by its type only (`list` for two or more atoms, `float` / `symbol` for one, `bang` for none);
# `sel1_symbol` / `sel2_symbol` match a `symbol` message. Each row is a constant tone from `osc~` through a `*~` (or an
# `osc~`) the routed value sets, its prints in the trace; each checks the audio and the trace in libpd and pdlang mode
# vs libpd.

# The abstraction `syr_abs_g`: `[-gain 0.5, -lo -0.25( -> [route -gain -lo]`, the gain into its `*~`, `-lo` printed.
syr_abs-libpd syr_abs-pdlang: golden/libpd/syr_abs.out
	exact $@ $^
	trace $@ $^

# The same at the top level: `[-gain 0.5( -> [route -gain]`.
syr_root-libpd syr_root-pdlang: golden/libpd/syr_root.out
	exact $@ $^
	trace $@ $^

# Type and symbol cases in one box, `route float bang list -gain -mode symbol`: a float, a bang, a list, two
# selectors, a selector no case names (the reject outlet), a `symbol` message and a bare selector (rejected whole).
syr_mix-libpd syr_mix-pdlang: golden/libpd/syr_mix.out
	exact $@ $^
	trace $@ $^

# `symbol` messages into `sel -mode -ramp`: each case bangs its `f`, a symbol no case names leaves by the reject
# outlet as `symbol zz`.
syr_sel-libpd syr_sel-pdlang: golden/libpd/syr_sel.out
	exact $@ $^
	trace $@ $^

# The one-case `select -mode` (Pd's `sel1_class`, a symbol right inlet).
syr_sel1-libpd syr_sel1-pdlang: golden/libpd/syr_sel1.out
	exact $@ $^
	trace $@ $^

# A case whose rest is led by a symbol (`-mode lin 0.4`) leaves as the message `lin 0.4`, which a second
# `route lin exp` matches.
syr_nest-libpd syr_nest-pdlang: golden/libpd/syr_nest.out
	exact $@ $^
	trace $@ $^

# The reject outlet of `route -gain` into `route -ramp`: each `*~` gets its own value.
syr_rej-libpd syr_rej-pdlang: golden/libpd/syr_rej.out
	exact $@ $^
	trace $@ $^

# Routed values into a signal object's control inlets: `osc~`'s frequency and phase, a `*~`'s gain (one message box
# each, from a `t b b b`).
syr_sig-libpd syr_sig-pdlang: golden/libpd/syr_sig.out
	exact $@ $^
	trace $@ $^

# Routed values into float boxes: `f -> + 1`, `* 2`, and a bare selector's bang into `f 0.125`.
syr_fbox-libpd syr_fbox-pdlang: golden/libpd/syr_fbox.out
	exact $@ $^
	trace $@ $^

# A list led by a symbol is matched by its type, not its first atom: `list -gain 0.5` leaves `route -gain` by the
# reject outlet and `route -gain list` by its `list` case as `-gain 0.5`; the one-symbol `list -gain` is
# `symbol -gain` and matches neither.
syr_h2-libpd syr_h2-pdlang: golden/libpd/syr_h2.out
	exact $@ $^
	trace $@ $^

# The abstraction's `[route $1]` given the symbol `-gain`: `-gain 0.5` matches, `-lo 0.125` is rejected.
syr_dol-libpd syr_dol-pdlang: golden/libpd/syr_dol.out
	exact $@ $^
	trace $@ $^

# A selector from `$` atoms: the abstraction's `list append $1 $2` (args `-gain 0.5`) into `[$1 $2(`, whose message
# `-gain 0.5` `route -gain -lo` matches.
syr_dmsg-libpd syr_dmsg-pdlang: golden/libpd/syr_dmsg.out
	exact $@ $^
	trace $@ $^

# The same at the top level, `[list -lo 0.25, list -gain 0.5( -> [$1 $2(`.
syr_rdmsg-libpd syr_rdmsg-pdlang: golden/libpd/syr_rdmsg.out
	exact $@ $^
	trace $@ $^
