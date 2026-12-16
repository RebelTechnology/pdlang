# A `switch~` that reblocks its sub-patch canvas, `switch~ N` with `N` a power of two above 64 and overlap 1
# (lower/switch.rs, lower/unit/region.rs; docs/DESIGN-block-unit.md section 9), in libpd and pdlang mode vs libpd.
# The canvas is a region that runs on a due tick only while its switch~ is on: switched off, its inlet ring keeps
# filling and its outlet ring keeps being read and zeroed, so it plays the tail of its last run, then zeros, and its
# objects' state freezes; switched on, its next run falls on the next tick whose slot is a multiple of the period.
# Input of every patch: a counter `[sig~ 1] -> [rpole~ 1]` into `[pd A]` (the switch~ canvas) and `[pd B]` (the same
# canvas with a plain `block~ N`), A to the left channel, B to the right. Same row form as signal.mk: each row checks
# the audio and the print trace.

# `switch~ 1024` (period 16), off from load, on by a host float at tick 8: the first run at tick 16.
psrb_on8-libpd psrb_on8-pdlang: golden/libpd/psrb_on8.out
	exact $@ $^
	trace $@ $^

# `switch~ 1024`, on from load (`[loadbang] -> [1(`), off at tick 40 and on again at tick 72 by host floats: the
# last run's tail to tick 47, zeros from tick 48 to 79, then the plain block~'s output.
psrb_off40-libpd psrb_off40-pdlang: golden/libpd/psrb_off40.out
	exact $@ $^
	trace $@ $^

# The same patch off at tick 41 and on at tick 73: neither a 512-frame host block's start nor a period boundary.
psrb_off41-libpd psrb_off41-pdlang: golden/libpd/psrb_off41.out
	exact $@ $^
	trace $@ $^

# The same patch off at tick 48 and on at tick 80, each a tick the canvas is due: the float takes effect at its own
# tick, so the run of tick 48 is skipped and the run of tick 80 is made.
psrb_off48-libpd psrb_off48-pdlang: golden/libpd/psrb_off48.out
	exact $@ $^
	trace $@ $^

# A `switch~ 128` (period 2) on from load, off at tick 42 and on at tick 76 by host floats: due ticks that are no
# 512-frame host block's start.
psrb_n128h-libpd psrb_n128h-pdlang: golden/libpd/psrb_n128h.out
	exact $@ $^
	trace $@ $^

# `switch~ 128`, on from load: the plain block~'s output, 64 samples late.
psrb_n128-libpd psrb_n128-pdlang: golden/libpd/psrb_n128.out
	exact $@ $^
	trace $@ $^

# A `phasor~ 700` inside a `switch~ 256`, on at tick 8, off at tick 32, on at tick 64: the phasor~ resumes from the
# phase it froze at.
psrb_state-libpd psrb_state-pdlang: golden/libpd/psrb_state.out
	exact $@ $^
	trace $@ $^

# A host bang into the switch~'s receive is refused at the call (`pdlang_send` answers 0, `!sw`): Pd would run the
# canvas once at it, off the tick grid. `switch~ 1024` off from load, the bang at tick 24, on by a host float at
# tick 48.
psrb_bang24-libpd psrb_bang24-pdlang: golden/libpd/psrb_bang24.out
	exact $@ $^
	trace $@ $^

# The same refused bang at tick 24 into a `switch~ 1024` on from load (`[loadbang] -> [1(`).
psrb_bangon-libpd psrb_bangon-pdlang: golden/libpd/psrb_bangon.out
	exact $@ $^
	trace $@ $^

# An overlap above 1: `switch~ 4096 4` (hop 1024, period 16) beside a plain `block~ 4096 4`, on at tick 8 and off at
# tick 200 by host floats. The outlet adds at a head advanced by the hop per run, as Pd's, so the runs skipped while
# off before tick 8 leave it where the first run starts it.
psrb_ov4-libpd psrb_ov4-pdlang: golden/libpd/psrb_ov4.out
	exact $@ $^
	trace $@ $^

# The same `switch~ 4096 4` canvas fed by an `osc~ 1000`, beside a plain `block~ 64` (the input itself).
psrb_ov4c-libpd psrb_ov4c-pdlang: golden/libpd/psrb_ov4c.out
	exact $@ $^
	trace $@ $^

# A transform in an overlapping switched canvas: `osc~ 1000` into `rfft~ -> rifft~ -> *~ 0.001` under
# `switch~ 1024 4` (hop 256), on at tick 8 and off at tick 200, left channel only.
psrb_ov4f-libpd: golden/libpd/psrb_ov4f.out
	exact $@ $^
	trace $@ $^

psrb_ov4f-pdlang: golden/libpd/psrb_ov4f.out
	snr $@ $^ 130
	trace $@ $^

# A `switch~ N` below one tick (N a power of two below 64): its canvas runs 64 / N times a tick while on, with no
# latency, and outputs zeros while off; its state freezes. `switch~ 16` on at tick 8, off at tick 32 and on again at
# tick 72 by host floats into its receive.
psrb_sub16-libpd psrb_sub16-pdlang: golden/libpd/psrb_sub16.out
	exact $@ $^
	trace $@ $^

# `switch~ 1`, the same host floats through `[f]`, with a second outlet the canvas's `inlet~` feeds straight.
psrb_sub1-libpd psrb_sub1-pdlang: golden/libpd/psrb_sub1.out
	exact $@ $^
	trace $@ $^

# `switch~ 16` off from load: a host bang into its receive is refused at the call (`!sw`; Pd would run the canvas
# once at it, off the grid of its runs), then a host float turns it on at tick 48.
psrb_sub16b-libpd psrb_sub16b-pdlang: golden/libpd/psrb_sub16b.out
	exact $@ $^
	trace $@ $^
