# A float into the main signal inlet (Pd's `CLASS_MAINSIGNALIN` scalar) of `env~`, `log~ <base>`, the signal sinks `dac~`
# `s~` `throw~` `delwrite~` and of `biquad~`, with no signal connected there: Pd's DSP chain reads it as the inlet's
# constant signal (`src/d_ugen.c` `ugen_doit`). Each row checks the audio and the trace in libpd and pdlang mode vs
# libpd; `pms_c_queue` sends its floats from a `metro` an `[r pin]` starts (its `.events` file), on the run-time
# queue.

# `env~ 256` and `env~` fed a float at load; an `env~ 512` with a signal on its main inlet too ignores its float.
pms_a_env-libpd pms_a_env-pdlang: golden/libpd/pms_a_env.out
	exact $@ $^
	trace $@ $^

# `log~ 2`, `log~ 10` (a float base into its right inlet) and `log~ 0.5` (fed 0: Pd's -1000), each fed a float at load
# on its left inlet: Pd's scalar-base form promotes the left scalar to a signal.
pms_b_log-libpd pms_b_log-pdlang: golden/libpd/pms_b_log.out
	exact $@ $^
	trace $@ $^

# On the run-time queue: a `metro`'s count, scaled, into the main inlet of `env~ 256`.
pms_c_queue-libpd pms_c_queue-pdlang: golden/libpd/pms_c_queue.out
	exact $@ $^
	trace $@ $^

# A float at load into `dac~`'s left inlet, into `s~` (read by an `r~`) and into `throw~` (read by a `catch~`).
pms_d_sinks-libpd pms_d_sinks-pdlang: golden/libpd/pms_d_sinks.out
	exact $@ $^
	trace $@ $^

# A float at load into the main inlet of `biquad~ 0.5 0 1 0 0` and of `delwrite~` (read by a `delread~` at 10 ms and
# by one at 0 ms that Pd's sort runs before the writer).
pms_e_filt-libpd pms_e_filt-pdlang: golden/libpd/pms_e_filt.out
	exact $@ $^
	trace $@ $^
