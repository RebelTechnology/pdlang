# Pd's `list append` / `prepend` / `split` (src/x_list.c at f009fd8d) whose right inlet is set at run time, on the
# run-time queue in libpd and pdlang mode (docs/DESIGN-control-runtime.md, "Lists' stored lists"): every message into
# the right inlet has the creation atoms' shape, its floats stored in queue cells, or is a constant the init target
# sends. Each patch is metro-driven, prints what the list sends and drives a `dac~`; each row checks the audio and
# the trace in libpd and pdlang mode vs libpd. Same row form as signal.mk.

# A metro an earlier-created loadbang starts bangs `list append` before a later-created loadbang sets its right inlet
# to a constant (the first tick sends the empty list, every later one `5 7`).
plr_a_load-libpd plr_a_load-pdlang: golden/libpd/plr_a_load.out
	exact $@ $^
	trace $@ $^

# A counter through `pack f 9` into `list append 1 2`'s right inlet each tick, then a bang into its left inlet.
plr_b_pack-libpd plr_b_pack-pdlang: golden/libpd/plr_b_pack.out
	exact $@ $^
	trace $@ $^

# A counter into `list prepend 0`'s right inlet (one run-time float), then a list into its left inlet.
plr_c_prepend-libpd plr_c_prepend-pdlang: golden/libpd/plr_c_prepend.out
	exact $@ $^
	trace $@ $^

# A run-time split point (-1.5 0 1.5 3 4.5 6) into `list split 2`, then a three-atom list: split inside, at either
# end, and past the end (outlet 2).
plr_d_split-libpd plr_d_split-pdlang: golden/libpd/plr_d_split.out
	exact $@ $^
	trace $@ $^

# Stored lists of symbols and a run-time float: `[foo $1(` into `list append foo 0`, `[bar $1 baz(` into
# `list prepend bar 0 baz`.
plr_e_sym-libpd plr_e_sym-pdlang: golden/libpd/plr_e_sym.out
	exact $@ $^
	trace $@ $^

# The right inlet set and the left one used in one tick, in both orders (`[t b f]` sets first, `[t f b]` sends first).
plr_f_order-libpd plr_f_order-pdlang: golden/libpd/plr_f_order.out
	exact $@ $^
	trace $@ $^
