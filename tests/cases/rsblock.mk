# A `block~` that up-samples its sub-patch canvas, `block~ N 1 U` with `U` and `N` powers of two, `U` above 1 and
# `N >= 64`, `R = 64 U` (lower/unit/region.rs; docs/DESIGN-block-unit.md section 9), in libpd and pdlang mode vs libpd:
# the canvas runs `R / N` times a tick, once at `N = R`, once every `N / R` ticks above. Each `inlet~` makes the tick's
# `R` inner samples from the parent's 64 by its method (`hold`, `pad`, `lin`; none is `hold`), each run takes the next
# (or the last) `N` of them, the canvas's signal objects run at `U` times the patch's rate, and each `outlet~` decimates
# the tick's `R` samples back to 64. Input of every patch: a counter `[sig~ 1] -> [rpole~ 1]` into `[pd a]`, whose two outlets go to the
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

# Several runs a tick. `block~ 64 1 2` (two runs) with an `inlet~ hold`: the counter through `rpole~ 0.5` (left, its
# state carried from run to run) and through `*~ 0.5` (right, the decimated input).
prsm_64u2h-libpd prsm_64u2h-pdlang: golden/libpd/prsm_64u2h.out
	exact $@ $^
	trace $@ $^

# The same canvas with an `inlet~ pad`.
prsm_64u2p-libpd prsm_64u2p-pdlang: golden/libpd/prsm_64u2p.out
	exact $@ $^
	trace $@ $^

# The same canvas with an `inlet~` that names no method: `hold`.
prsm_64u2n-libpd prsm_64u2n-pdlang: golden/libpd/prsm_64u2n.out
	exact $@ $^
	trace $@ $^

# The same canvas with an `inlet~ lin`: the second run starts halfway through the tick's parent samples.
prsm_64u2l-libpd prsm_64u2l-pdlang: golden/libpd/prsm_64u2l.out
	exact $@ $^
	trace $@ $^

# `block~ 128 1 4` (two runs of 128) over the same canvas, no method.
prsm_128x4-libpd prsm_128x4-pdlang: golden/libpd/prsm_128x4.out
	exact $@ $^
	trace $@ $^

# `block~ 64 1 2` (two runs) with a `bang~` into a `print`: Pd re-arms the `bang~`'s clock at each run and it fires
# once after the tick, one `bang` a tick; the counter through `*~ 0.5` to both channels.
prsm_64u2b-libpd prsm_64u2b-pdlang: golden/libpd/prsm_64u2b.out
	exact $@ $^
	trace $@ $^

# `block~ 64 1 16` (sixteen runs): the counter through `*~ 0.5` (left) and a `phasor~ 1000` stepping at 16 times the
# patch's rate (right).
prsm_64x16-libpd prsm_64x16-pdlang: golden/libpd/prsm_64x16.out
	exact $@ $^
	trace $@ $^

# A transform over each run's 64 points: `block~ 64 1 4` with an `inlet~ lin`, the counter through
# `rfft~ -> rifft~ -> *~ 0.015625` (left) and through `rpole~ 0.9` (right).
prsm_64u4f-libpd: golden/libpd/prsm_64u4f.out
	exact $@ $^
	trace $@ $^

prsm_64u4f-pdlang: golden/libpd/prsm_64u4f.out
	snr $@ $^ 130
	trace $@ $^

# One run every several ticks (`N > R`). `block~ 256 1 2` (one run every 2 ticks) with an `inlet~ hold`: the counter
# through `rpole~ 0.5` (left) and `*~ 0.5` (right). The inlet ring holds the `N` inner samples of the last two ticks,
# so the input is heard `N / U - 64` = 64 parent samples late.
prsm_256u2h-libpd prsm_256u2h-pdlang: golden/libpd/prsm_256u2h.out
	exact $@ $^
	trace $@ $^

# The same canvas with an `inlet~ pad`.
prsm_256u2p-libpd prsm_256u2p-pdlang: golden/libpd/prsm_256u2p.out
	exact $@ $^
	trace $@ $^

# The same canvas with an `inlet~` that names no method: `hold`.
prsm_256u2n-libpd prsm_256u2n-pdlang: golden/libpd/prsm_256u2n.out
	exact $@ $^
	trace $@ $^

# The same canvas with an `inlet~ lin`.
prsm_256u2l-libpd prsm_256u2l-pdlang: golden/libpd/prsm_256u2l.out
	exact $@ $^
	trace $@ $^

# `block~ 1024 1 2` (one run every 8 ticks, the input 448 parent samples late) over the same canvas, no method.
prsm_1024x2-libpd prsm_1024x2-pdlang: golden/libpd/prsm_1024x2.out
	exact $@ $^
	trace $@ $^

# `block~ 512 1 4` (one run every 2 ticks): the counter through `*~ 0.5` (left) and a `phasor~ 1000` stepping at 4
# times the patch's rate (right), heard from the first tick.
prsm_512x4-libpd prsm_512x4-pdlang: golden/libpd/prsm_512x4.out
	exact $@ $^
	trace $@ $^

# `block~ 256 1 2` with a `bang~` into a `print`: one `bang` every 2 ticks, after each run; the counter through
# `*~ 0.5` to both channels.
prsm_256u2b-libpd prsm_256u2b-pdlang: golden/libpd/prsm_256u2b.out
	exact $@ $^
	trace $@ $^

# A transform over each run's 256 points: `block~ 256 1 2` with an `inlet~ lin`, the counter through
# `rfft~ -> rifft~ -> *~ 0.00390625` (left) and through `rpole~ 0.9` (right).
prsm_256u2f-libpd prsm_256u2f-pdlang: golden/libpd/prsm_256u2f.out
	snr $@ $^ 130
	trace $@ $^
