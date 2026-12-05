# hvcc mode's OWL PatchLibrary shapes vs mainline hvcc's own C (the hvcc goldens, golden/hvcc/; tests/README.md).
# hvcc gives a table no receiver (pd2hv's PdTableObject.py emits a `table` with no name binding; hv2ir groups only
# `__receive` objects under a name), so a message sent to a table's name changes no point of it and its reader reads
# the saved `#A` contents; hv2ir gives a graph's signal inlet with no connection its zero buffer. Each row is judged
# on its audio (`exact`) and its print trace (`trace`). No patch has `noise~`, `random`, `adc~` or host events.

# A `tabread4~` over a saved table that a `[; t sinesum ...(` and a `[; t 0 1 2(` address at load
# (complexoscV2/buchla_sweep_u.pd's shape).
hvplib-msgtab-hvcc: golden/hvcc/hvplib-msgtab.out
	exact $@ $^
	trace $@ $^

# The same table addressed through `[s t]`, an `[r t] -> [print rt]` beside it: the receive prints the list.
hvplib-sendtab-hvcc: golden/hvcc/hvplib-sendtab.out
	exact $@ $^
	trace $@ $^

# A `hip~` with nothing connected to it, feeding a `*~` by an oscillator (ChiptuneGroovebox_v2.pd's [pd OCTAVE]
# shape), beside an audible oscillator.
hvplib-hip-hvcc: golden/hvcc/hvplib-hip.out
	exact $@ $^
	trace $@ $^

# The same with a `lop~`.
hvplib-lop-hvcc: golden/hvcc/hvplib-lop.out
	exact $@ $^
	trace $@ $^

# An `s~` in a sub-patch fed only by a `*~` hvcc deletes (no argument, nothing on its right inlet), its root `r~`
# into a `*~` by an oscillator into `dac~` (ChiptuneGroovebox_v2.pd's [pd BELL] shape), beside an audible oscillator:
# hvcc removes the send's only connection, then the `r~` with its connections.
hvplib-bell-hvcc: golden/hvcc/hvplib-bell.out
	exact $@ $^
	trace $@ $^
