# A `symbolatom` / `listbox` used as a display in libpd and pdlang mode (src/g_text.c `gatom_bang` at f009fd8d sends to
# the atom's outlet and its send name only): a live box feeds it, it has no send name and its outlet is unconnected, so
# the pd modes drop it with the boxes that feed only it and a `display-chain` warning; the `pda_clk` rows' display
# chain holds a clock with a sample unit, dropped the same way. Each patch has a tone and prints something live; each
# row checks the audio and the trace in libpd and pdlang mode vs libpd.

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

# A clock with a sample unit, which the pd modes refuse, displayed only: `[metro 100 1 samp]` -> a counter ->
# `floatatom`, beside a `metro 50` counter's prints (the run-time queue).
pda_clkmetro-libpd pda_clkmetro-pdlang: golden/libpd/pda_clkmetro.out
	exact $@ $^
	trace $@ $^

# `[loadbang] -> [delay 64 1 samp] -> [f 5] -> floatatom`, beside a loadbang print.
pda_clkdel-libpd pda_clkdel-pdlang: golden/libpd/pda_clkdel.out
	exact $@ $^
	trace $@ $^

# A clock with a sample unit that never runs, its chain into a `print`: a `bng` with no receive name, no init and
# nothing wired into it -> `[metro 100 1 samp]` -> a counter -> `[print d]`, beside a `metro 50` counter's prints and
# a tone. The pd modes drop the dead chain with its `never-fires` warning; Pd prints only the live counter.
pda_deadbng-libpd pda_deadbng-pdlang: golden/libpd/pda_deadbng.out
	exact $@ $^
	trace $@ $^

# The same with a message box nothing is wired into as the chain's start: `[1( -> [metro 100 1 samp] -> [f] ->
# [print d]`.
pda_deadmsg-libpd pda_deadmsg-pdlang: golden/libpd/pda_deadmsg.out
	exact $@ $^
	trace $@ $^
