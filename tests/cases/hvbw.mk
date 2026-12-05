# hvcc mode's send / receive words vs mainline hvcc's own C (the hvcc goldens, golden/hvcc/; tests/README.md).
# hvcc's send reads only its name and an `@hv_param` / `@hv_event` second word (pd2hv's PdSendObject.py), its
# receive its name and a second word that is `@hv_param`, `@hv_event` or a non-zero integer priority
# (PdReceiveObject.py: `int()` of the word; a word that is not an integer raises and is ignored); any other word is
# ignored, as hvcc mode drops it (an `extra-arguments` warning). Each patch sends a metro-fed counter through the box
# under test to a `[print rx]` and to an oscillator's gain; hvcc's golden is the same for all five. Each row is judged
# on its audio (`exact`) and its print trace (`trace`). No patch has `noise~`, `random`, `adc~` or host events.

# `[s x w]` (PolySequer's `[s time x2]`): a plain send to `x`.
hvbw-sw-hvcc: golden/hvcc/hvbw-sw.out
	exact $@ $^
	trace $@ $^

# `[s x 5]`: a number after a send's name is ignored too.
hvbw-s5-hvcc: golden/hvcc/hvbw-s5.out
	exact $@ $^
	trace $@ $^

# `[r x w]`: a plain receive of `x`.
hvbw-rw-hvcc: golden/hvcc/hvbw-rw.out
	exact $@ $^
	trace $@ $^

# `[r x 2.5]`: not an integer, so no priority.
hvbw-r25-hvcc: golden/hvcc/hvbw-r25.out
	exact $@ $^
	trace $@ $^

# `[r x 0]`: priority 0 is no priority.
hvbw-r0-hvcc: golden/hvcc/hvbw-r0.out
	exact $@ $^
	trace $@ $^
