# A `tabsend~` in a plain sub-patch of the root (no `block~`, 64 samples), in libpd and pdlang mode vs libpd: Pd runs the
# sub-patch as one box of the root's DSP sort, and a root `tabreceive~` of the table runs before the sender (reading
# the points the last tick left, one tick late) or after it (this tick's), by creation order and the wires. Each patch
# feeds `osc~` into `[pd sp]` (`inlet~ -> tabsend~ ts`) over a 64-point array `ts`, and plays `tabreceive~ ts -> *~ 0.1`
# on the left channel. Creation order: `after`, array, `osc~`, the sub-patch, then the `tabreceive~` (Pd's sort runs
# the receiver first: one tick late); `before`, the `tabreceive~` before the sub-patch (this tick's points); `deep` /
# `deepb`, the same two orders with the `tabsend~` two plain sub-patches down (`[pd sp]` holding `[pd sq]`); `rsub`,
# the `tabreceive~` in a sub-patch `[pd rr]` (`-> outlet~`) created before `[pd sp]`; `wired`, `[pd sp]` also passes
# its input through an `outlet~` to the right channel, the `tabreceive~` created after it. `queue` is `after` with a
# control `tabread ts` of points 5 and 63 from a `metro 10` the host's `pin` starts (`tspl_queue.events`), read
# between DSP ticks, printed. Each row checks the audio and the print trace. Same row form as tabsendread.mk.

tspl_after-libpd tspl_after-pdlang: golden/libpd/tspl_after.out
	exact $@ $^
	trace $@ $^

tspl_before-libpd tspl_before-pdlang: golden/libpd/tspl_before.out
	exact $@ $^
	trace $@ $^

tspl_deep-libpd tspl_deep-pdlang: golden/libpd/tspl_deep.out
	exact $@ $^
	trace $@ $^

tspl_deepb-libpd tspl_deepb-pdlang: golden/libpd/tspl_deepb.out
	exact $@ $^
	trace $@ $^

tspl_rsub-libpd tspl_rsub-pdlang: golden/libpd/tspl_rsub.out
	exact $@ $^
	trace $@ $^

tspl_wired-libpd tspl_wired-pdlang: golden/libpd/tspl_wired.out
	exact $@ $^
	trace $@ $^

tspl_queue-libpd tspl_queue-pdlang: golden/libpd/tspl_queue.out
	exact $@ $^
	trace $@ $^
