# A canvas of a larger block inside a canvas below one tick (`block~ M` in `block~ N`, N < M <= 64): Pd runs it once
# every M / N runs of its owner, over M samples, with each signal `inlet~` M - N samples late and each `outlet~` on
# time (`src/d_ugen.c` `ugen_done_graph`, `src/g_io.c`; docs/DESIGN-block-unit.md, the nest paragraph). Each patch
# runs one such nest and prints once at load; each row checks the audio and the print trace in libpd and pdlang mode
# vs libpd. Same row form as subtick.mk.

# `osc~ 440` alone in a `block~ 32` canvas inside `block~ 16` (no inlet: no lag).
pnst_osc32in16-libpd pnst_osc32in16-pdlang: golden/libpd/pnst_osc32in16.out
	exact $@ $^
	trace $@ $^

# A root FM `osc~` into `block~ 16`, through a `block~ 32` canvas's `inlet~` (16 samples late) and `lop~`, added to the
# outer canvas's own copy of the input, which is on time.
pnst_lop32in16-libpd pnst_lop32in16-pdlang: golden/libpd/pnst_lop32in16.out
	exact $@ $^
	trace $@ $^

# `block~ 8` in `block~ 4` (the inner canvas runs once every two runs of the outer): its `inlet~` (4 samples late)
# through a `lop~` and a `*~` summed, and the outer's input subtracted.
pnst_lop8in4-libpd pnst_lop8in4-pdlang: golden/libpd/pnst_lop8in4.out
	exact $@ $^
	trace $@ $^

# `block~ 64` in `block~ 16` (once a tick, its `inlet~` 48 samples late) with a `lop~`, plus the outer's input.
pnst_lop64in16-libpd pnst_lop64in16-pdlang: golden/libpd/pnst_lop64in16.out
	exact $@ $^
	trace $@ $^

# Two levels: `block~ 32` in `block~ 8` in `block~ 16` (the middle canvas has no lag, the inner one's `inlet~` is
# 32 - 8 = 24 samples late), the outer's input subtracted.
pnst_2lv32in8-libpd pnst_2lv32in8-pdlang: golden/libpd/pnst_2lv32in8.out
	exact $@ $^
	trace $@ $^
