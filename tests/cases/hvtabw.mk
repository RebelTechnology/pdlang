# A `tabread~` / `tabread4~` over a table that a control `tabwrite` writes at run time, the OWL library's Randelope
# shape. hvcc's `cTabwrite` writes the HvTable its readers' `__tabread~if` reads, so a write is read from the next
# sample; hvcc mode reads the run-time queue's cells of the table, vs hvcc's own C. Pd's readers read the array the
# `tabwrite` writes: the same patches vs libpd. Each row is judged on its audio (`exact`) and its trace (`trace`). No
# patch has `noise~`, `random`, `adc~` or host events.

# A loadbang metro 3 counter writes `value * 0.1` at index `% 8` of an 8-point table, read by
# `[phasor~ 200] -> [*~ 8] -> [tabread~ tq]`.
hvtabw_ctr-hvcc: golden/hvcc/hvtabw_ctr.out
	exact $@ $^
	trace $@ $^

hvtabw_ctr-libpd: golden/libpd/hvtabw_ctr.out
	exact $@ $^
	trace $@ $^

# The same counter into `[tabread4~ tq]`, its index `[*~ 6]`.
hvtabw_ctr4-hvcc: golden/hvcc/hvtabw_ctr4.out
	exact $@ $^
	trace $@ $^

hvtabw_ctr4-libpd: golden/libpd/hvtabw_ctr4.out
	exact $@ $^
	trace $@ $^

# Inside a signal sub-patch a metro 2 bangs `snapshot~` of an `osc~ 3` into `[tabwrite ta]` at index 0 of a 1-point
# table, read by `[sig~ 0] -> [tabread~ ta] -> [outlet~]`.
hvtabw_sh-hvcc: golden/hvcc/hvtabw_sh.out
	exact $@ $^
	trace $@ $^

hvtabw_sh-libpd: golden/libpd/hvtabw_sh.out
	exact $@ $^
	trace $@ $^
