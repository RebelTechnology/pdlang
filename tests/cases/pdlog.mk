# Pd's control `[log]` (src/x_arithmetic.c at f009fd8d: `binop1_log_new`, `binop1_log_bang`, `binop1_log_float`), a
# binop1 class in libpd and pdlang mode: the base in its right inlet and creation argument (default 0), a bang
# re-outputs from the stored operands, -1000 for an input <= 0, the natural log for a base <= 0, and
# `logf(x) / logf(base)` otherwise (a base of 1 divides by 0). Each patch prints every result and plays a tone; the
# queue patches also play one `[log]`'s output through `sig~`. Each row checks the audio and the trace in libpd and
# pdlang mode vs libpd. hvcc mode keeps its one-inlet, argument-less unop (hvcc's `libs/pd/log.pd`).

# Static loadbang schedule: one value sequence (8 1000 2 0.5 1e-05 0 -5 3, then a bang) into `[log]` and
# `[log 2]` `[log 10]` `[log 0]` `[log -3]`; 8 0.5 2 -1 and a bang into `[log 1]` (+inf, -inf).
ppdlog_a_args-libpd ppdlog_a_args-pdlang: golden/libpd/ppdlog_a_args.out
	exact $@ $^
	trace $@ $^

# Static loadbang schedule: the base through the right inlet (10, -2, 1, 0.5) between values and bangs into the
# left; a two-float list `2 100` into the left inlet (the base 100, then 2); a bang into `[log 2]` before any float.
ppdlog_b_inlet-libpd ppdlog_b_inlet-pdlang: golden/libpd/ppdlog_b_inlet.out
	exact $@ $^
	trace $@ $^

# Run-time queue, metro-driven: x = -3 .. 8 into `[log]` and bases 2, 10, 0, -3 and 1 (x = 1 into `[log 1]` is
# 0 / 0); a run-time base (-2 .. 9) into a `[log]`'s right inlet, then 8 and a bang into its left.
ppdlog_c_queue-libpd ppdlog_c_queue-pdlang: golden/libpd/ppdlog_c_queue.out
	exact $@ $^
	trace $@ $^

# Run-time queue, host-fed (ppdlog_d_host.events): host values into `[log 10]` and a `[log]`, host bases into that
# `[log]`'s right inlet (2, 0, -1, 1, 0.1, 10), host bangs into its left (the first before any value).
ppdlog_d_host-libpd ppdlog_d_host-pdlang: golden/libpd/ppdlog_d_host.out
	exact $@ $^
	trace $@ $^
