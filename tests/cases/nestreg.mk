# A `block~ M` canvas with M > 64 (a power of two, overlap 1) inside a canvas below one tick (`block~ N`, N < 64): a
# nested region. Pd runs it once every M / N runs of its owner, at the owner's first run of every (M / 64)th tick,
# after that tick's messages and after the owner's first N samples of the tick have reached its `inlet~` rings, so
# its input is M - N samples late, a generator in it is heard from sample 0 and a message into it is heard from its
# next run, as in a root `block~ M` (`src/d_ugen.c` `ugen_done_graph`, `block_prolog`; `src/g_io.c`
# `vinlet_doprolog`, `voutlet_doepilog`; docs/DESIGN-block-unit.md 9.7). "The counter" is `[sig~ 1] -> [rpole~ 1]`,
# a ramp 1, 2, 3, ... from sample 0. Each row checks the audio and the print trace in libpd and pdlang mode vs libpd.
# Same row form as nestmn.mk. The last rows are a nested region with an overlap of 2 or 4.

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

# An overlap: `block~ M O` (O 2 or 4) with a hop H = M / O of at least the owner's N runs once every H / N runs of
# its owner (at every run when H = N), its window the newest M samples, M - N late, and its `outlet~` the sum of the
# O windows that cover each sample. The counter through `block~ 32 2` in `block~ 16` (L: `2 4 6 ...` from sample
# 16) and the same with `rpole~ 0.5` inside (R, the filter run over the overlapping windows).
p385_ov32-libpd p385_ov32-pdlang: golden/libpd/p385_ov32.out
	exact $@ $^
	trace $@ $^

# `osc~ 440` (L, at twice the rate: 96 kHz) and `sig~ 1` (R: 1 for one window, then 2) in `block~ 32 2` in
# `block~ 16`, heard from sample 0.
p385_ovg-libpd p385_ovg-pdlang: golden/libpd/p385_ovg.out
	exact $@ $^
	trace $@ $^

# The counter through `block~ 256 2` in `block~ 16` (H = 128: once every 8 runs of its owner, the first of every
# second tick; L: `2 4 6 ...` from sample 240) and with `rpole~ 0.5` inside (R, from sample 128).
p385_ov256-libpd p385_ov256-pdlang: golden/libpd/p385_ov256.out
	exact $@ $^
	trace $@ $^

# The counter through `block~ 128 4` in `block~ 32` (H = 32 = N: every run of its owner; L: `4 8 12 ...` from sample
# 96) and `osc~ 440` there (R, at 192 kHz).
p385_ov128-libpd p385_ov128-pdlang: golden/libpd/p385_ov128.out
	exact $@ $^
	trace $@ $^

# A `switch~` with no block of its own, or a block M <= N, in a canvas in `block~ N`: a gate over the owner's runs, no
# latency; while off its `outlet~`s give zeros at once and its state holds (`src/d_ugen.c` `block_prolog`). In each
# row a host float turns it on at tick 9 through a `[delay 2]`, off at tick 24 and on again at tick 41.

# The counter through `rpole~ 0.5` under `switch~ 16` in `block~ 16` (L) and under `switch~ 8` there (R): equal.
p385_swle-libpd p385_swle-pdlang: golden/libpd/p385_swle.out
	exact $@ $^
	trace $@ $^

# A `delwrite~` / `delread~ 5` of the canvas, its line held while off: `switch~` in `block~ 8` (L), `switch~ 8` in
# `block~ 32` (R).
p385_swdl-libpd p385_swdl-pdlang: golden/libpd/p385_swdl.out
	exact $@ $^
	trace $@ $^

# Generators: `osc~ 440` under `switch~` in `block~ 16` (L), a `line~` ramp to 1000 in 40 ms under `switch~ 4` there
# (R), the ramp sent at tick 8.
p385_swgen-libpd p385_swgen-pdlang: golden/libpd/p385_swgen.out
	exact $@ $^
	trace $@ $^

# A message into the canvas while it is off: `osc~ 300` set to 500 at tick 24 under `switch~` in `block~ 16` (L);
# `phasor~ 77.7 -> lop~ 300` under `switch~ 0` in `block~ 4` (R).
p385_swmsg-libpd p385_swmsg-pdlang: golden/libpd/p385_swmsg.out
	exact $@ $^
	trace $@ $^

# The gate inside a canvas Pd runs less often than its owner: `switch~` in `block~ 32` in `block~ 16`, whose `inlet~`
# is 16 samples late (L), and in the `block~ 16` itself (R).
p385_swlag-libpd p385_swlag-pdlang: golden/libpd/p385_swlag.out
	exact $@ $^
	trace $@ $^

# A `switch~` canvas in a `switch~` canvas in `block~ 16`, the inner on at tick 48, off at 72, on at 96 (L); the outer
# alone (R).
p385_swsw-libpd p385_swsw-pdlang: golden/libpd/p385_swsw.out
	exact $@ $^
	trace $@ $^

# A `switch~ M` with M > N in a canvas in `block~ N`: a nested region with on / off. Pd's phase counts the owner's runs
# modulo P = M / N, but an on sets it to the tick count modulo P (`block_float`), so an on at tick t with t mod P not
# (64 t / N) mod P puts every run on a shifted grid, its window read from the `inlet~` ring in storage order.

# The counter through `switch~ 32` in `block~ 16`: on at tick 8, off at 40, on at 57 (L); on at 9, off at 40, on at 64
# (R). An on at an odd tick starts at the owner's second run of the tick (sample 592, 3664).
p385_sw32-libpd p385_sw32-pdlang: golden/libpd/p385_sw32.out
	exact $@ $^
	trace $@ $^

# The same through `switch~ 128` in `block~ 32`: the ons at 9 and 57 start at samples 672 and 3744.
p385_sw128-libpd p385_sw128-pdlang: golden/libpd/p385_sw128.out
	exact $@ $^
	trace $@ $^

# `rpole~ 0.5` over the rotated window: under `switch~ 32` in `block~ 16` (L) and `switch~ 128` in `block~ 32` (R), on at
# tick 9 (shifted), off at 40, on at 64 (aligned).
p385_swr-libpd p385_swr-pdlang: golden/libpd/p385_swr.out
	exact $@ $^
	trace $@ $^
