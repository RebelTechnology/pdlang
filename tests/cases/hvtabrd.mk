# A control float into `tabread~` / `tabread4~`'s left (index) inlet, the OWL library's Randelope shape
# (`[% 1] -> [tabread~ array1]`). hvcc's readers are libs/pd abstractions whose `[inlet~]` feeds the index signal and a
# `__switchcase set` with no default outlet, so hvcc drops the float and the reader reads table point 0 (0.5 here):
# hvcc mode drops the edge too (an `ignored-signal-message` warning), vs hvcc's own C. Pd reads the float as the
# inlet's scalar, the indexed point: the same patches vs libpd. Each patch sends a metro-fed counter into the reader
# and to a `[print idx]`; each row is judged on its audio (`exact`) and its print trace (`trace`). No patch has
# `noise~`, `random`, `adc~` or host events.

# The counter (0 to 7) into `[tabread~ t]`.
hvtabrd-tab-hvcc: golden/hvcc/hvtabrd-tab.out
	exact $@ $^
	trace $@ $^

hvtabrd-tab-libpd: golden/libpd/hvtabrd-tab.out
	exact $@ $^
	trace $@ $^

# Half steps (1 to 6.5) into `[tabread4~ t]`.
hvtabrd-tab4-hvcc: golden/hvcc/hvtabrd-tab4.out
	exact $@ $^
	trace $@ $^

hvtabrd-tab4-libpd: golden/libpd/hvtabrd-tab4.out
	exact $@ $^
	trace $@ $^
