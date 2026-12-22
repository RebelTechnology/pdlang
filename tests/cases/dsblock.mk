# A `block~` that down-samples its sub-patch canvas, `block~ N 1 1/D` with `D` a power of two up to 64 and `N` a
# power of two (lower/unit/region.rs; docs/DESIGN-block-unit.md section 9.6), in libpd and pdlang mode vs libpd. Each
# `inlet~` keeps parent samples `0, D, 2 D, ...` of the tick whatever its method, the canvas's signal objects run at
# `1 / D` of the patch's rate, and each `outlet~` up-samples the tick's `R = 64 / D` inner samples back to 64 by its
# method (`hold`, `pad`, `lin`; none is `hold`). The canvas runs once a tick (`N D = 64`), `64 / (N D)` times a tick
# with no latency (`N D < 64`), or once every `N D / 64` ticks with its input heard `N D - 64` samples late
# (`N D > 64`). Input of every patch but `pdsm_16d4l`, `pdsm_8d4o` and `pdsm_64d2o`: a counter `[sig~ 1] ->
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

# `block~ 16 1 0.5`, two runs a tick: the counter through `rpole~ 0.5` into `outlet~ hold` (left, its state carried
# across the runs: `1 1 3.5 3.5 6.75 ...`), straight into `outlet~ lin` (right).
pdsm_16d2h-libpd pdsm_16d2h-pdlang: golden/libpd/pdsm_16d2h.out
	exact $@ $^
	trace $@ $^

# `block~ 8 1 0.25`, two runs a tick, no input: an `osc~ 1000` (left) and a `phasor~ 1000` (right) at 12 kHz, each
# out through an `outlet~ hold`.
pdsm_8d4o-libpd pdsm_8d4o-pdlang: golden/libpd/pdsm_8d4o.out
	exact $@ $^
	trace $@ $^

# `block~ 16 1 0.5`, two runs a tick: a `bang~` into a counter printed (one `bang` a tick); the counter
# out through `outlet~ hold` (left) and `outlet~ lin` (right).
pdsm_16d2b-libpd pdsm_16d2b-pdlang: golden/libpd/pdsm_16d2b.out
	exact $@ $^
	trace $@ $^

# `block~ 1 1 0.5`, 32 runs of one sample a tick: the counter through `rpole~ 0.5` into `outlet~ hold` (left),
# straight into `outlet~ lin` (right).
pdsm_1d2-libpd pdsm_1d2-pdlang: golden/libpd/pdsm_1d2.out
	exact $@ $^
	trace $@ $^

# `block~ 64 1 0.5`, one run every 2 ticks, latency 64: the counter out through `outlet~ hold` (left) and
# `outlet~ lin` (right).
pdsm_64d2h-libpd pdsm_64d2h-pdlang: golden/libpd/pdsm_64d2h.out
	exact $@ $^
	trace $@ $^

# `block~ 32 1 0.25` (`R = 16`), one run every 2 ticks, latency 64: the counter out through `outlet~ hold` (left)
# and `outlet~ lin` (right).
pdsm_32d4h-libpd pdsm_32d4h-pdlang: golden/libpd/pdsm_32d4h.out
	exact $@ $^
	trace $@ $^

# `block~ 64 1 0.5`, one run every 2 ticks, no input: an `osc~ 1000` (left) and a `phasor~ 1000` (right) at 24 kHz,
# heard from tick 0, each out through an `outlet~ hold`.
pdsm_64d2o-libpd pdsm_64d2o-pdlang: golden/libpd/pdsm_64d2o.out
	exact $@ $^
	trace $@ $^

# `block~ 256 1 0.5`, one run every 8 ticks, latency 448: the counter through `rpole~ 0.5` into `outlet~ hold`
# (left), straight into `outlet~ lin` (right).
pdsm_256d2-libpd pdsm_256d2-pdlang: golden/libpd/pdsm_256d2.out
	exact $@ $^
	trace $@ $^

# `block~ 64 1 0.015625` (`D = 64`, `R = 1`), one run every 64 ticks, latency 4032: the counter out through
# `outlet~ hold` (left) and `outlet~ lin` (right).
pdsm_64d64-libpd pdsm_64d64-pdlang: golden/libpd/pdsm_64d64.out
	exact $@ $^
	trace $@ $^

# `block~ 64 1 0.5`, one run every 2 ticks: a `bang~` into a counter printed (one `bang` every 2 ticks); the counter
# out through `outlet~ hold` (left) and `outlet~ lin` (right).
pdsm_64d2b-libpd pdsm_64d2b-pdlang: golden/libpd/pdsm_64d2b.out
	exact $@ $^
	trace $@ $^

# A transform over each run's 64 points: `block~ 64 1 0.5`, an `osc~ 1000` through `rfft~ -> rifft~ -> *~ 0.015625`
# out through `outlet~ hold` (left); the counter out through `outlet~ hold` (right).
pdsm_64d2f-libpd: golden/libpd/pdsm_64d2f.out
	snr $@ $^ 180
	trace $@ $^

pdsm_64d2f-pdlang: golden/libpd/pdsm_64d2f.out
	snr $@ $^ 130
	trace $@ $^
