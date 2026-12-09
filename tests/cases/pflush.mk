# A `pipe`'s `flush` and a `makenote`'s `stop` on the run-time queue in the pd modes (docs/DESIGN-delay.md): Pd sends
# the pending messages newest first (`pipe_flush`, `makenote_stop`: a LIFO hang list), a pool that may hold more than
# one message flushes by its slots' schedule numbers, and a metro-fed flushed pipe or makenote takes the pending bound
# of the same box unflushed. Each patch has a `metro 1000` (or its own `metro`) so it takes the queue. Each row checks
# the audio and the trace in libpd and pdlang mode vs libpd.

# Two messages (1, then 2) pending in a `pipe 100`, flushed at 50 ms: 2, then 1.
pfl_two-libpd pfl_two-pdlang: golden/libpd/pfl_two.out
	exact $@ $^
	trace $@ $^

# Three messages (1, 2, 3) pending in a `pipe 100`, flushed at 50 ms: 3, 2, 1.
pfl_three-libpd pfl_three-pdlang: golden/libpd/pfl_three.out
	exact $@ $^
	trace $@ $^

# A slot freed and taken again: 1 (10 ms) and 2 (100 ms) into a `pipe` at load, 3 (100 ms) at 20 ms into the slot 1
# left; flushed at 50 ms: 3, then 2 (newest first, not slot order).
pfl_reuse-libpd pfl_reuse-pdlang: golden/libpd/pfl_reuse.out
	exact $@ $^
	trace $@ $^

# A flushed message schedules one: 1 and 2 pending in a `pipe 100`, flushed at 50 ms (2, then 1), each plus 10 into a
# second `pipe 30` (12, then 11, at 80 ms).
pfl_chain-libpd pfl_chain-pdlang: golden/libpd/pfl_chain.out
	exact $@ $^
	trace $@ $^

# `makenote 64 500`: two notes (60, then 62), `stop` at 100 ms: the note-offs of 62, then 60.
pfl_mknote-libpd pfl_mknote-pdlang: golden/libpd/pfl_mknote.out
	exact $@ $^
	trace $@ $^

# A `metro 100` counter (+ 60) into a `makenote 64 350`, `stop` at 575 ms with three notes pending: the note-offs of
# 65, 64, 63; the metro goes on.
pfl_mkmetro-libpd pfl_mkmetro-pdlang: golden/libpd/pfl_mkmetro.out
	exact $@ $^
	trace $@ $^

# A `metro 100` counter into a `pipe 300`, flushed at 1000 ms with three messages pending: 9, 8, 7 (7 is due at
# 1000 ms too; the `del 1000`, set first, fires first).
pfl_metro-libpd pfl_metro-pdlang: golden/libpd/pfl_metro.out
	exact $@ $^
	trace $@ $^
