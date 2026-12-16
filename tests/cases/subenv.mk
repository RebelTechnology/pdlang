# `env~` in a canvas below one tick (`block~ N`, N = 1 .. 32, no overlap): Pd runs the canvas 64 / N times a tick and
# `env_tilde_perform` over each run's N samples, its period rounded up to a multiple of N; a run that ends a period moves
# the clock an earlier run of the tick set, so one message a tick leaves, holding the tick's last result
# (docs/DESIGN-block-unit.md, "Canvases below one tick"). Each row's `env~` reads `osc~ 1000` times `phasor~ 5` and is
# printed at the root, beside an `osc~ 440` tone; the rows check the audio and the print trace in libpd and pdlang mode
# vs libpd. A row is `exact` where it matches Pd's samples bit for bit; a row below that has an `snr` bar, its measured
# dB rounded down to 0.01, and its `tests/deviations.tsv` line: there the heard signal is a transform's, whose
# deviation is the transforms' own; the `env~` trace is line-exact in every row. hvcc mode refuses a canvas below one
# tick and has no row here.

# `env~ 256 128` at `block~ 16`: a period of two ticks.
psen_env16-libpd psen_env16-pdlang: golden/libpd/psen_env16.out
	exact $@ $^
	trace $@ $^

# `env~ 32 16` at `block~ 16`: four results a tick, the last one printed.
psen_env16s-libpd psen_env16s-pdlang: golden/libpd/psen_env16s.out
	exact $@ $^
	trace $@ $^

# `env~ 128 50` at `block~ 4`: the period rounded up to 52.
psen_env4-libpd psen_env4-pdlang: golden/libpd/psen_env4.out
	exact $@ $^
	trace $@ $^

# `env~ 64 6` at `block~ 2` and `env~ 32 5` at `block~ 1`: libpd's sums below 4 samples are in order, not in lanes.
psen_env2-libpd psen_env2-pdlang: golden/libpd/psen_env2.out
	exact $@ $^
	trace $@ $^

psen_env1-libpd psen_env1-pdlang: golden/libpd/psen_env1.out
	exact $@ $^
	trace $@ $^

# `env~` (1024 / 512) at `block~ 32`, its output also heard through a `sig~`.
psen_env32-libpd psen_env32-pdlang: golden/libpd/psen_env32.out
	exact $@ $^
	trace $@ $^

# `env~ 32 8` in a `block~ 4` canvas inside a `block~ 16` one, after a `lop~` there.
psen_nest4-libpd psen_nest4-pdlang: golden/libpd/psen_nest4.out
	exact $@ $^
	trace $@ $^

# `env~ 64 16` in a `block~ 16` canvas inside a `block~ 4` one, which Pd runs once every 4 runs of its owner.
psen_nestup-libpd psen_nestup-pdlang: golden/libpd/psen_nestup.out
	exact $@ $^
	trace $@ $^

# `env~ 64 16` beside an `rfft~ -> rifft~` in one `block~ 16` canvas (a chunked unit), the transform's output heard.
psen_fft16-libpd: golden/libpd/psen_fft16.out
	snr $@ $^ 187.27
	trace $@ $^

psen_fft16-pdlang: golden/libpd/psen_fft16.out
	snr $@ $^ 141.25
	trace $@ $^

# `env~ 256 128` at `block~ 16` in a patch whose `block~ 256` canvas's `rfft~ -> rifft~` is heard (a block unit).
psen_unit-libpd: golden/libpd/psen_unit.out
	snr $@ $^ 303.92
	trace $@ $^

psen_unit-pdlang: golden/libpd/psen_unit.out
	snr $@ $^ 136.90
	trace $@ $^
