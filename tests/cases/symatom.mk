# A connected `symbolatom` in libpd and pdlang mode: Pd's symbol atom box (src/g_text.c `gatom_*` at f009fd8d). A bang
# outputs the stored symbol (the empty symbol at load); a `symbol` message, a float, a `float` message or a list stores
# `atom_getsymbol` of its first atom (a float reads `float`) and outputs it; `set` stores without output; any other
# selector is Pd's `gatom: no method for '<sel>'` post. A send name sends the output to the name (the box has no outlet
# then), a receive name sent to in the patch feeds it (no inlet then). Each patch has a tone and prints what the box
# outputs; each row checks the audio and the trace in libpd and pdlang mode vs libpd.

# `[loadbang] -> [symbol foo( -> symbolatom -> [print out]` (the static loadbang schedule).
syat_load-libpd syat_load-pdlang: golden/libpd/syat_load.out
	exact $@ $^
	trace $@ $^

# The box's symbol into a `select` whose case sets the tone's gain (audible: the gain depends on the symbol).
syat_sig-libpd syat_sig-pdlang: golden/libpd/syat_sig.out
	exact $@ $^
	trace $@ $^

# A bang at load: the box's empty symbol into `[+ 1]`, Pd's `+: no method for 'symbol'` post.
syat_arith-libpd syat_arith-pdlang: golden/libpd/syat_arith.out
	exact $@ $^
	trace $@ $^

# The methods at load: a bang before any input, a float, `set` then a bang, an empty list, lists led by a symbol and
# by a float, `symbol` with no argument, `set` with a float, a `float` message, `set` with no atom.
syat_meth-libpd syat_meth-pdlang: golden/libpd/syat_meth.out
	exact $@ $^
	trace $@ $^

# A selector the box has no method for (`foo bar`): Pd's post, and the next bang outputs the symbol it held before.
syat_nometh-libpd syat_nometh-pdlang: golden/libpd/syat_nometh.out
	exact $@ $^
	trace $@ $^

# A box with a send name fed at load (`[r ss]` prints it), one with a receive name fed by `[s rr]` beside a plain
# `[r rr]` (Pd's bind order: the later-created plain receive first), and one with both names and no connection.
syat_names-libpd syat_names-pdlang: golden/libpd/syat_names.out
	exact $@ $^
	trace $@ $^

# A `metro`-driven counter picks `symbol lo`, `symbol mid` or `set hi` into the box (the run-time queue); its output
# prints and selects the tone's gain.
syat_queue-libpd syat_queue-pdlang: golden/libpd/syat_queue.out
	exact $@ $^
	trace $@ $^

# The methods on the run-time queue, one a tick: a symbol, a bang, a float, a list led by a symbol, `set` with a float
# and a selector it has no method for.
syat_qmeth-libpd syat_qmeth-pdlang: golden/libpd/syat_qmeth.out
	exact $@ $^
	trace $@ $^
