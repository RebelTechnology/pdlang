# The `outlet~` of a canvas Pd reblocks below one tick adds its input into a buffer it zeroes after each copy to the
# parent (`voutlet_perform`, `voutlet_doepilog`, `src/g_io.c`), so the parent reads `+0 + x`: a -0 leaves as +0. A
# borrowed `outlet~` (a plain sub-patch, `block~ 64` at the root, a `switch~` canvas at the parent's block) passes the
# -0 on. Each patch makes a -0 (`sig~ 0` into `*~ -1`, `min~ -0`, ...) inside a canvas and snapshots what leaves it
# at the root every 50 ms; each row checks the audio and the print trace in libpd and pdlang mode vs libpd. Same row
# form as subtick.mk.

# `block~ 1`, `block~ 4`, `block~ 32`: `*~ -1` and `min~ -0` of 0 leave as 0.
pvoa_b1-libpd pvoa_b1-pdlang: golden/libpd/pvoa_b1.out
	exact $@ $^
	trace $@ $^

pvoa_b4-libpd pvoa_b4-pdlang: golden/libpd/pvoa_b4.out
	exact $@ $^
	trace $@ $^

pvoa_b32-libpd pvoa_b32-pdlang: golden/libpd/pvoa_b32.out
	exact $@ $^
	trace $@ $^

# The -0 made in a plain sub-patch of the `block~ 4` canvas: the inner `outlet~` is borrowed, the canvas's adds.
pvoa_b4sub-libpd pvoa_b4sub-pdlang: golden/libpd/pvoa_b4sub.out
	exact $@ $^
	trace $@ $^

# `*~ -1`, `min~ -0`, `max~ -0` and `-~ 0` of the -0 in a `block~ 4` canvas: each leaves as 0.
pvoa_mm4-libpd pvoa_mm4-pdlang: golden/libpd/pvoa_mm4.out
	exact $@ $^
	trace $@ $^

# A `block~ 8` canvas in a `block~ 4` one (a nest) and a `block~ 2` canvas in a `block~ 4` one: both reblock.
pvoa_n8in4-libpd pvoa_n8in4-pdlang: golden/libpd/pvoa_n8in4.out
	exact $@ $^
	trace $@ $^

pvoa_n2in4-libpd pvoa_n2in4-pdlang: golden/libpd/pvoa_n2in4.out
	exact $@ $^
	trace $@ $^

# Borrowed and switched `outlet~`s: a plain sub-patch, `block~ 64` and a `switch~` canvas pass the -0 on.
pvoa_pass-libpd pvoa_pass-pdlang: golden/libpd/pvoa_pass.out
	exact $@ $^
	trace $@ $^
