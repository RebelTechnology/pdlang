# A `block~` that up-samples its sub-patch canvas and runs it once a tick, `block~ N 1 U` with `U` a power of two
# above 1 and `N = 64 U` (lower/unit/region.rs; docs/DESIGN-block-unit.md section 9), in libpd and pdlang mode vs
# libpd. Each `inlet~` makes the canvas's `N` samples from the parent's 64 by its method (`hold`, `pad`, `lin`; none is
# `hold`), the canvas's signal objects run at `U` times the patch's rate, and each `outlet~` decimates its `N` samples
# back to 64. Input of every patch: a counter `[sig~ 1] -> [rpole~ 1]` into `[pd a]`, whose two outlets go to the
# left and right channels. Same row form as signal.mk: each row checks the audio and the print trace.

# J07's shape, `block~ 1024 1 16`: the counter through `*~ 0.5` (left) and a `phasor~ 1000` stepping at 16 times the
# patch's rate (right).
prsm_1024x16-libpd prsm_1024x16-pdlang: golden/libpd/prsm_1024x16.out
	exact $@ $^
	trace $@ $^

# `block~ 1024 1 16` with an `inlet~ lin`: the counter through `rpole~ 0.9` (left) and straight through (right).
prsm_1024x16l-libpd prsm_1024x16l-pdlang: golden/libpd/prsm_1024x16l.out
	exact $@ $^
	trace $@ $^

# `block~ 128 1 2` with an `inlet~ hold`: the counter through `rpole~ 0.5` (left, which sees every inner sample) and
# through `*~ 0.5` (right, the decimated input).
prsm_128u2h-libpd prsm_128u2h-pdlang: golden/libpd/prsm_128u2h.out
	exact $@ $^
	trace $@ $^

# The same canvas with an `inlet~ pad`: each parent sample, then a zero.
prsm_128u2p-libpd prsm_128u2p-pdlang: golden/libpd/prsm_128u2p.out
	exact $@ $^
	trace $@ $^

# The same canvas with an `inlet~` that names no method: `hold`.
prsm_128u2n-libpd prsm_128u2n-pdlang: golden/libpd/prsm_128u2n.out
	exact $@ $^
	trace $@ $^

# The same canvas with an `inlet~ lin`: the inner samples interpolate from the previous parent sample.
prsm_128u2l-libpd prsm_128u2l-pdlang: golden/libpd/prsm_128u2l.out
	exact $@ $^
	trace $@ $^

# `block~ 128 1 2` at twice the patch's rate: the counter through `lop~ 5000` (left), an `osc~` whose frequency is the
# counter times 0.01 (right), and a `samplerate~` printed at load (96000).
prsm_128u2r-libpd prsm_128u2r-pdlang: golden/libpd/prsm_128u2r.out
	exact $@ $^
	trace $@ $^
