# A `block~` that down-samples its sub-patch canvas, `block~ N 1 1/D` with `D` a power of two and `N D = 64`, one run
# a tick (lower/unit/region.rs; docs/DESIGN-block-unit.md section 9.6), in libpd and pdlang mode vs libpd. Each
# `inlet~` keeps parent samples `0, D, 2 D, ...` of the tick whatever its method, the canvas's signal objects run at
# `1 / D` of the patch's rate, and each `outlet~` up-samples its `N` inner samples back to 64 by its method (`hold`,
# `pad`, `lin`; none is `hold`), with no latency. Input of every patch but `pdsm_16d4l`: a counter `[sig~ 1] ->
# [rpole~ 1]` into `[pd a]`, whose two outlets go to the left and right channels. Same row form as signal.mk: each row
# checks the audio and the print trace.

# `block~ 32 1 0.5`: the counter out through `outlet~ hold` (left, `1 1 3 3 ...`) and `outlet~ lin` (right,
# `0.5 1 2 3 ...`).
pdsm_32d2h-libpd pdsm_32d2h-pdlang: golden/libpd/pdsm_32d2h.out
	exact $@ $^
	trace $@ $^

# `block~ 32 1 0.5`: an `inlet~ lin` (decimated as any) into `outlet~ pad` (left, `1 0 3 0 ...`), and a plain
# `inlet~` into an `outlet~` that names no method (right, `hold`).
pdsm_32d2p-libpd pdsm_32d2p-pdlang: golden/libpd/pdsm_32d2p.out
	exact $@ $^
	trace $@ $^

# `block~ 16 1 0.25`: the counter out through `outlet~ hold` (left, `1 1 1 1 5 ...`) and `outlet~ lin` (right,
# `0.25 0.5 0.75 1 2 ...`).
pdsm_16d4h-libpd pdsm_16d4h-pdlang: golden/libpd/pdsm_16d4h.out
	exact $@ $^
	trace $@ $^

# `block~ 16 1 0.25` with no input: an `osc~ 1000` (left) and a `phasor~ 700` (right) at 12 kHz, each out through an
# `outlet~ lin`.
pdsm_16d4l-libpd pdsm_16d4l-pdlang: golden/libpd/pdsm_16d4l.out
	exact $@ $^
	trace $@ $^

# `block~ 32 1 0.5`: the counter through `lop~ 2000` (left) and `hip~ 2000` (right), their coefficients from 24 kHz,
# out through `outlet~ hold`.
pdsm_32d2r-libpd pdsm_32d2r-pdlang: golden/libpd/pdsm_32d2r.out
	exact $@ $^
	trace $@ $^

# `block~ 32 1 0.5`: the counter through `bp~ 2000 5` to both channels, and a `samplerate~` printed at load (24000).
pdsm_32d2s-libpd pdsm_32d2s-pdlang: golden/libpd/pdsm_32d2s.out
	exact $@ $^
	trace $@ $^
