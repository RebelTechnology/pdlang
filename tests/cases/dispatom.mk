# A `symbolatom` / `listbox` used as a display in libpd and pdlang mode (src/g_text.c `gatom_bang` at f009fd8d sends to
# the atom's outlet and its send name only): a live box feeds it, it has no send name and its outlet is unconnected, so
# the pd modes drop it with the boxes that feed only it and a `display-chain` warning. Each patch has a tone and prints
# something live; each row checks the audio and the trace in libpd and pdlang mode vs libpd.

# A `metro`-driven counter's `select` picks one of three `[symbol ...(` boxes into a `symbolatom` (the run-time queue).
pda_queue-libpd pda_queue-pdlang: golden/libpd/pda_queue.out
	exact $@ $^
	trace $@ $^

# `[loadbang] -> [symbol ionian( -> symbolatom` (the static loadbang schedule).
pda_load-libpd pda_load-pdlang: golden/libpd/pda_load.out
	exact $@ $^
	trace $@ $^

# A counter's count as a two-element list into a `listbox`.
pda_listbox-libpd pda_listbox-pdlang: golden/libpd/pda_listbox.out
	exact $@ $^
	trace $@ $^

# A sub-patch's outlet (`select` -> `[symbol ...(` boxes -> `outlet`) into a `symbolatom`.
pda_sub-libpd pda_sub-pdlang: golden/libpd/pda_sub.out
	exact $@ $^
	trace $@ $^

# A `symbolatom` with a receive name and no send name, set at load through its inlet.
pda_recv-libpd pda_recv-pdlang: golden/libpd/pda_recv.out
	exact $@ $^
	trace $@ $^
