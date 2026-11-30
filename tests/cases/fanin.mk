# A signal fan-in fed by a source with two connected signal outlets, in libpd and pdlang mode vs libpd. Pd adds each
# connection into a fanned-in inlet when its DSP sort walks it (d_ugen.c `ugen_doit`): a source's outlets in order,
# each outlet's connections newest first, and a destination whose last connection in is walked is scheduled at once,
# its own connections walked before its source's next one. So the subtrees an outlet-0 connection schedules add
# before the same source's outlet-1 connection. Each patch feeds input 0 into `*~ 1048576` and `*~ -1048576` and
# both, with input 1 (y), into one inlet: Pd's sum `(b + a) + y` is y exactly, the sources' chain order
# `(y + b) + a` rounds it. Each row checks the audio and the print trace. Same row form as signal.mk.

# The fan-in into a `[pd mix]`'s `inlet~`, a `*~ 3` before its `outlet~` (harness/testdata/sigsub-cycle62's n62).
pfanin_n62-libpd pfanin_n62-pdlang: golden/libpd/pfanin_n62.out
	exact $@ $^
	trace $@ $^

# The `[pd mix]` passes its `inlet~` straight to its `outlet~` (p62b).
pfanin_p62b-libpd pfanin_p62b-pdlang: golden/libpd/pfanin_p62b.out
	exact $@ $^
	trace $@ $^

# As n62 (p62e).
pfanin_p62e-libpd pfanin_p62e-pdlang: golden/libpd/pfanin_p62e.out
	exact $@ $^
	trace $@ $^

# The sources a sub-patch box's two `outlet~`: the box's outlet-0 connections, with the `*~` they schedule, add
# before its outlet-1 connection.
pfanin_two_outlets-libpd pfanin_two_outlets-pdlang: golden/libpd/pfanin_two_outlets.out
	exact $@ $^
	trace $@ $^

# The fan-in two canvases down (`[pd outer]` -> `[pd inner]`), passed out through each canvas's `outlet~`.
pfanin_nested-libpd pfanin_nested-pdlang: golden/libpd/pfanin_nested.out
	exact $@ $^
	trace $@ $^
