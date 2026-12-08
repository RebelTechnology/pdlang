# A root `tabsend~` and its root `tabreceive~` in a patch with a block unit (a `block~ 128` canvas, `osc~ 220 ->
# outlet~`, into `*~ 0.1 -> dac~`), in libpd and pdlang mode vs libpd: the cut tick orders the two as Pd's DSP sort
# does (lower/build.rs `bgm_units`). Pd runs the receiver created after its sender first, so it copies the 64 points
# the sender stored a tick ago (the sender's ring, read in the unit's segment); the receiver created before its sender
# runs after it and copies this tick's (the sender's input at the same sample). A sender fed by the unit runs after the
# unit, its receiver first in either creation order. Each table has 64 points unless a row says so. Same row form as
# tabsendread.mk.

# tsun_sfirst: root osc~ 440 -> tabsend~ ts, created before tabreceive~ ts -> dac~ right (the ring)
tsun_sfirst-libpd tsun_sfirst-pdlang: golden/libpd/tsun_sfirst.out
	exact $@ $^

# tsun_rfirst: as tsun_sfirst, the tabreceive~ created before the osc~ and the tabsend~ (this tick's points)
tsun_rfirst-libpd tsun_rfirst-pdlang: golden/libpd/tsun_rfirst.out
	exact $@ $^

# tsun_unitin: the unit's output into tabsend~ ts, created before tabreceive~ ts -> dac~ both channels (the ring)
tsun_unitin-libpd tsun_unitin-pdlang: golden/libpd/tsun_unitin.out
	exact $@ $^

# tsun_unitin_rfirst: as tsun_unitin, the tabreceive~ created first (the ring too: the sender runs after the unit)
tsun_unitin_rfirst-libpd tsun_unitin_rfirst-pdlang: golden/libpd/tsun_unitin_rfirst.out
	exact $@ $^

# tsun_into: osc~ 440 -> tabsend~ ts, created before tabreceive~ ts, which feeds the block~ 128 canvas's inlet~
# (inlet~ -> *~ 0.5 -> outlet~) into dac~ both channels (the ring, read in the unit's segment)
tsun_into-libpd tsun_into-pdlang: golden/libpd/tsun_into.out
	exact $@ $^

# tsun_into_rfirst: as tsun_into, the tabreceive~ created first (this tick's points, read in the unit's segment)
tsun_into_rfirst-libpd tsun_into_rfirst-pdlang: golden/libpd/tsun_into_rfirst.out
	exact $@ $^

# tsun_two: a 32-point table, one tabreceive~ created before osc~ 440 -> tabsend~ ts and one after, both to dac~ left
tsun_two-libpd tsun_two-pdlang: golden/libpd/tsun_two.out
	exact $@ $^

# tsun_plainsub: osc~ 440 -> tabsend~ ts inside a plain sub-patch (a canvas of 64 samples), created before the root
# tabreceive~ ts -> dac~ left
tsun_plainsub-libpd tsun_plainsub-pdlang: golden/libpd/tsun_plainsub.out
	exact $@ $^

# tsun_tabread: tsun_sfirst plus a control tabread of point 5 every 10 ms, from a metro the host's `pin` starts (the
# run-time queue), printed: the sender stores into the table's queue cells in the tick's last segment
tsun_tabread-libpd tsun_tabread-pdlang: golden/libpd/tsun_tabread.out
	exact $@ $^
	trace $@ $^
