# The run-time queue's interval fold (docs/DESIGN-control-runtime.md section 100.3, shape C): while the queue's
# simulator generates a message chain it keeps the set of each value it can bound (a `random`'s draw, a sum with a
# constant, what a number box or `f` stored), and a `select` case or a comparison that no value of the set can take is
# not generated. A synchronous message loop whose re-entry only such a case leads to then nests as deep as in Pd.
#
# The patch: shape C of section 100.1 (ChiptuneGroovebox's `[pd OCTAVE]` / `[pd pitch]`), a counter `[f] x [+ 1]`
# into `[select 0 4 8 12]` whose last case re-seeds it from `[random 9]` through a number box, bangs from the host
# into `[r go]` once a block. At the wrap the counter is entered three times (the case 12, the draw, the number box's
# bang), as Pd's trace shows; the draw is never 12, so the queue folds the case away on the re-entries. The `-hvcc` row
# is judged against hvcc's own C (golden/hvcc/), the `-libpd` / `-pdlang` rows against libpd; every row is exact, trace
# line-exact.

msgfold-chip-hvcc: golden/hvcc/msgfold-chip.out
	exact $@ $^
	trace $@ $^

msgfold-chip-libpd msgfold-chip-pdlang: golden/libpd/msgfold-chip.out
	exact $@ $^
	trace $@ $^
