# A `block~ M` canvas with M > 64 (a power of two, overlap 1) inside a canvas below one tick (`block~ N`, N < 64): a
# nested region. Pd runs it once every M / N runs of its owner, at the owner's first run of every (M / 64)th tick,
# after that tick's messages and after the owner's first N samples of the tick have reached its `inlet~` rings, so
# its input is M - N samples late, a generator in it is heard from sample 0 and a message into it is heard from its
# next run, as in a root `block~ M` (`src/d_ugen.c` `ugen_done_graph`, `block_prolog`; `src/g_io.c`
# `vinlet_doprolog`, `voutlet_doepilog`; docs/DESIGN-block-unit.md 9.7). "The counter" is `[sig~ 1] -> [rpole~ 1]`,
# a ramp 1, 2, 3, ... from sample 0. Each row checks the audio and the print trace in libpd and pdlang mode vs libpd.
# Same row form as nestmn.mk.

# `osc~ 440` in `block~ 128` in `block~ 32` (L) beside the same in a root `block~ 128` (R): equal, from sample 0.
p385_g128-libpd p385_g128-pdlang: golden/libpd/p385_g128.out
	exact $@ $^
	trace $@ $^

# `osc~ 1000 -> lop~ 3000` in the same two places.
p385_l128-libpd p385_l128-pdlang: golden/libpd/p385_l128.out
	exact $@ $^
	trace $@ $^

# The counter through `block~ 128` in `block~ 32` (L, 96 = M - N samples late) and through a root `block~ 128` (R,
# 64 late).
p385_c128-libpd p385_c128-pdlang: golden/libpd/p385_c128.out
	exact $@ $^
	trace $@ $^

# The counter through `block~ 256` in `block~ 16` (L, 240 late) and through `block~ 64` in `block~ 16` (R, a lagged
# `inlet~`, 48 late).
p385_c256-libpd p385_c256-pdlang: golden/libpd/p385_c256.out
	exact $@ $^
	trace $@ $^

# Floats from host sends into `[r v] -> [sig~]` in `block~ 128` in `block~ 32` (L) and in a root `block~ 128` (R):
# three through a `[delay 2]` (heard at an odd tick), two straight from the host. Each value is heard from the
# canvas's next run, the same samples on both channels.
p385_m128-libpd p385_m128-pdlang: golden/libpd/p385_m128.out
	exact $@ $^
	trace $@ $^

# One `block~ 16` canvas holding the counter's `block~ 128` (L, 112 late) and `block~ 64` (R, 48 late) canvases: a
# nested region beside a lagged `inlet~` in one owner.
p385_mix-libpd p385_mix-pdlang: golden/libpd/p385_mix.out
	exact $@ $^
	trace $@ $^
