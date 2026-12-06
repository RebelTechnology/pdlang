# The per-sample filters inside a reblocked canvas (`block~ N` with N > 64 in a sub-patch: lower/unit/region.rs
# `REGION_FILTERS`) in libpd and pdlang mode. Pd runs each filter's perform loop over the canvas's N samples once a
# run, its state carried in the object and, for the filters with a block-end `PD_BIGORSMALL` flush, flushed after the
# run's last sample (src/d_filter.c, src/d_osc.h at f009fd8d). Every row is `exact` and its print trace line-exact vs
# libpd. hvcc mode has no row here.

# lop~ in block~ 128 (noise in), hip~ in block~ 256, lop~ and hip~ in series beside an osc~ in block~ 256.
regfilt_lop128-libpd regfilt_lop128-pdlang: golden/libpd/regfilt_lop128.out
	exact $@ $^
	trace $@ $^

regfilt_hip256-libpd regfilt_hip256-pdlang: golden/libpd/regfilt_hip256.out
	exact $@ $^
	trace $@ $^

regfilt_series-libpd regfilt_series-pdlang: golden/libpd/regfilt_series.out
	exact $@ $^
	trace $@ $^

# A pulse into lop~ and rpole~ in block~ 512: between pulses their state decays to where Pd flushes it, after the last
# sample of each run of the canvas.
regfilt_flush-libpd regfilt_flush-pdlang: golden/libpd/regfilt_flush.out
	exact $@ $^
	trace $@ $^
