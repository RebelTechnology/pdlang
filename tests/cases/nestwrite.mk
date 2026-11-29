# A control table writer (tabwrite, array set) inside a sub-patch or abstraction of a patch that has a signal
# sub-patch, in libpd and pdlang mode, vs libpd. Same row form as signal.mk: each row checks the audio and the print
# trace. pnw_tabab.pd and pnw_fillab.pd are the abstractions pnw_abs2 and pnw_fill name.

# A metro-driven tabwrite in a control-only sub-patch beside a signal sub-patch, read back there by tabread and at
# the root by tabread~.
pnw_ctlsub-libpd pnw_ctlsub-pdlang: golden/libpd/pnw_ctlsub.out
	exact $@ $^
	trace $@ $^

# A writer and its control reader in an abstraction instanced twice, each over its own $0 table.
pnw_abs2-libpd pnw_abs2-pdlang: golden/libpd/pnw_abs2.out
	exact $@ $^
	trace $@ $^

# A loadbang until fill in a signal abstraction, read there by tabread4~ and tabread~.
pnw_fill-libpd pnw_fill-pdlang: golden/libpd/pnw_fill.out
	exact $@ $^
	trace $@ $^

# A metro-driven array set in a signal sub-patch, read there by tabread~.
pnw_arrset-libpd pnw_arrset-pdlang: golden/libpd/pnw_arrset.out
	exact $@ $^
	trace $@ $^

# A writer inside a signal sub-patch whose table the root reads, by tabread~ and by a control tabread.
pnw_rootrd-libpd pnw_rootrd-pdlang: golden/libpd/pnw_rootrd.out
	exact $@ $^
	trace $@ $^
