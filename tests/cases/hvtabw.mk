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

# Only `loadbang` writes the table: `[t b b]` sets `[tabwrite tq]`'s index to 0, then `[delay 4] -> [0.7(` writes
# point 0 of an 8-point table, read by `[sig~ 0] -> [tabread~ tq]`. With no timing class the patch takes the run-time
# queue for the table's cells alone.
hvtabw_del-hvcc: golden/hvcc/hvtabw_del.out
	exact $@ $^
	trace $@ $^

hvtabw_del-libpd: golden/libpd/hvtabw_del.out
	exact $@ $^
	trace $@ $^

# The same with no `delay`: the write runs at load, before the first sample.
hvtabw_lb-hvcc: golden/hvcc/hvtabw_lb.out
	exact $@ $^
	trace $@ $^

hvtabw_lb-libpd: golden/libpd/hvtabw_lb.out
	exact $@ $^
	trace $@ $^
