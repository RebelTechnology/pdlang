# A `tabplay~` whose done outlet is connected, in a patch with a block unit (a `block~ 128` canvas: `osc~ -> outlet~`),
# in libpd and pdlang mode vs libpd: the player's done test is a sink of the cut tick's last segment (lower/build.rs
# `bgm_units`), which steps the player and queues the done clock at the sample that reached the play's end, as on a
# patch without a unit. Each row's player runs on the run-time queue (a loadbang or a metro); the unit is created
# before or after the player (`_ufirst`: before). Same row form as srunit.mk.

# tpdu_s1: loadbang -> a 256-point tabplay~, done -> print; its signal plus the unit's output -> *~ 0.1 -> dac~ both
tpdu_s1-libpd tpdu_s1-pdlang: golden/libpd/tpdu_s1.out
	exact $@ $^
	trace $@ $^

# tpdu_ufirst: as tpdu_s1, the unit created first
tpdu_ufirst-libpd tpdu_ufirst-pdlang: golden/libpd/tpdu_ufirst.out
	exact $@ $^
	trace $@ $^

# tpdu_loop: loadbang -> a 200-point tabplay~ whose done outlet re-triggers it and reaches a print; the player into
# dac~ left, the unit -> *~ 0.1 -> dac~ right
tpdu_loop-libpd tpdu_loop-pdlang: golden/libpd/tpdu_loop.out
	exact $@ $^
	trace $@ $^

# tpdu_loop_ufirst: as tpdu_loop, the unit created first
tpdu_loop_ufirst-libpd tpdu_loop_ufirst-pdlang: golden/libpd/tpdu_loop_ufirst.out
	exact $@ $^
	trace $@ $^

# tpdu_metro: loadbang -> metro 10 -> a 32-point tabplay~, done -> print; the player -> *~ 0.1 -> dac~ right, the unit
# (created first) -> *~ 0.1 -> dac~ left
tpdu_metro-libpd tpdu_metro-pdlang: golden/libpd/tpdu_metro.out
	exact $@ $^
	trace $@ $^

# tpdu_nosig: as tpdu_loop with a 100-point table, the player's signal unconnected (the done test alone steps it); the
# unit -> *~ 0.1 -> dac~ both
tpdu_nosig-libpd tpdu_nosig-pdlang: golden/libpd/tpdu_nosig.out
	exact $@ $^
	trace $@ $^
