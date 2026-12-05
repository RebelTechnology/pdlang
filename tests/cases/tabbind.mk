# A message sent to a name that a table and `receive` boxes share (docs/DESIGN-control-runtime.md, "A name bound by a
# table and receives"): Pd's `pd_bind` (src/m_pd.c at f009fd8d) keeps one bind list per name, newest-bound first, so
# the receives created after the table get the message before the table's `garray_list` writes it, and the ones
# created before it after. Each receive reads point 1 of the table (`[t b] -> [1( -> [tabread t] -> [print]`), so
# its print shows which side of the write it ran on; a `[phasor~] -> [tabread~ t]` plays the table into `dac~`. The
# rows check the audio and the trace in libpd and pdlang mode vs libpd.

# A load-time list (`[loadbang] -> [0 5 6 7( -> [s t]`) to an `#X array` created before its receive (the receive
# reads the saved point) and after it (the receive reads the written one); an unfed `[const 0(` into the send makes
# the array run-time cells, which a `[phasor~] -> [tabread~ t]` plays. tabbind-loadfold is MelSputter.pd's shape: the
# array created first and written by that list only, so the list is folded into its load-time contents; its sound is
# an `osc~ 440` (a signal reader over a list-written table is not lowered).
tabbind-loadfold-libpd tabbind-loadfold-pdlang: golden/libpd/tabbind-loadfold.out
	exact $@ $^
	trace $@ $^

tabbind-loadtf-libpd tabbind-loadtf-pdlang: golden/libpd/tabbind-loadtf.out
	exact $@ $^
	trace $@ $^

tabbind-loadrf-libpd tabbind-loadrf-pdlang: golden/libpd/tabbind-loadrf.out
	exact $@ $^
	trace $@ $^

# Run-time lists from host floats (`[r pin] -> [0 $1 7( -> [s t]`) into a `table` created before its receive (an
# unfed `[const 0(` into the send makes the table run-time cells); run-time floats and a bang from the host into an
# `#X array` created after its receive, which write nothing (`garray_list` returns on fewer than two atoms).
tabbind-rtlist-libpd tabbind-rtlist-pdlang: golden/libpd/tabbind-rtlist.out
	exact $@ $^
	trace $@ $^

tabbind-rtfloat-libpd tabbind-rtfloat-pdlang: golden/libpd/tabbind-rtfloat.out
	exact $@ $^
	trace $@ $^

# Two receives around a `table`, one created before it and one after, a load-time list and run-time lists.
tabbind-two-libpd tabbind-two-pdlang: golden/libpd/tabbind-two.out
	exact $@ $^
	trace $@ $^
