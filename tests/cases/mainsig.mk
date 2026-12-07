# A float into the main signal inlet (Pd's `CLASS_MAINSIGNALIN` scalar) of `env~`, `log~`, the signal sinks `dac~`
# `s~` `throw~` `delwrite~` and of `biquad~`, or into `dac~`'s other inlets, with no signal connected there: Pd's DSP
# chain reads it as the inlet's constant signal (`src/d_ugen.c` `ugen_doit`), or an argument-less `log~` as its
# scalar operand. Each row checks the audio and the trace in libpd and pdlang mode vs libpd; `pms_c_queue` and
# `pms_j_queue` send their floats from a `metro` an `[r pin]` starts (their `.events` files), on the run-time queue.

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

# An argument-less `log~` (`CLASS_NOPROMOTELEFT`) fed 3, 0 and -1 at load on its left inlet over a signal base 0..4:
# Pd's reverse scalar form (`log_tilde_perform_reversescalar`: -1000 for a base <= 1 or a value below 0, -inf for 0
# over a base > 1, clipped to -2000 so it stays apart from -1000).
pms_f_rev-libpd pms_f_rev-pdlang: golden/libpd/pms_f_rev.out
	exact $@ $^
	trace $@ $^

# An argument-less `log~` fed a float at load on its left inlet with nothing or a float on its right inlet: Pd's two
# scalar form (`log_tilde_perform_scalar` on one sample, copied over the block).
pms_g_two-libpd pms_g_two-pdlang: golden/libpd/pms_g_two.out
	exact $@ $^
	trace $@ $^

# Nothing on a `log~`'s left inlet (its scalar 0): the argument-less box over a signal base (the reverse scalar form),
# with nothing on either inlet, and `log~ 2`.
pms_h_none-libpd pms_h_none-pdlang: golden/libpd/pms_h_none.out
	exact $@ $^
	trace $@ $^

# A float at load into `dac~`'s inlet 1 and into inlet 2 of `dac~ 1 2 2` (signal inlets with a scalar, `src/d_dac.c`).
pms_i_dac-libpd pms_i_dac-pdlang: golden/libpd/pms_i_dac.out
	exact $@ $^
	trace $@ $^

# On the run-time queue: a `metro`'s count into an argument-less `log~`'s left inlet over a signal base and, scaled,
# into `dac~`'s inlet 1.
pms_j_queue-libpd pms_j_queue-pdlang: golden/libpd/pms_j_queue.out
	exact $@ $^
	trace $@ $^

# A two-atom list into `log~ 2`'s left inlet: Pd's `obj_list` (`src/m_obj.c`) sends the second atom to the base inlet,
# then the first to the value.
pms_k_list-libpd pms_k_list-pdlang: golden/libpd/pms_k_list.out
	exact $@ $^
	trace $@ $^

# The rows below send a list of two or more atoms into the left inlet of a box whose inlet 0 is a main signal inlet;
# `obj_list` spreads it over the inlets, atoms 2.. to the inlets 1.. and then atom 1 to the left inlet's scalar.
# `0.25 0.5` at load into `+~ 3` (0.5 replaces the argument), into an argument-less `+~` with an `osc~` on its right
# inlet (the right scalar is set but not read) and into one with nothing there (the right scalar).
pms_l_plus-libpd pms_l_plus-pdlang: golden/libpd/pms_l_plus.out
	exact $@ $^
	trace $@ $^

# `0.25 0.5` at load into `*~ 2`, `-~ 3`, `/~ 4` and into the argument-less `*~`, `-~`, `/~` with nothing on their
# right inlets.
pms_m_ops-libpd pms_m_ops-pdlang: golden/libpd/pms_m_ops.out
	exact $@ $^
	trace $@ $^

# `0.25 0.5` at load into `dac~ 1 2`'s inlet 0: one scalar per channel.
pms_n_dac-libpd pms_n_dac-pdlang: golden/libpd/pms_n_dac.out
	exact $@ $^
	trace $@ $^

# `8 2` at load into an argument-less `log~` with nothing on its right inlet (the two scalar form), and `3 7` into one
# with a signal base (`sig~ 2`: the 7 sets a scalar the reverse scalar form does not read).
pms_o_log-libpd pms_o_log-pdlang: golden/libpd/pms_o_log.out
	exact $@ $^
	trace $@ $^

# A list longer than the inlets, `0.25 0.5 7 9` at load, into `+~ 3`, an argument-less `log~` and `dac~`: the atoms past
# the last inlet are dropped.
pms_p_long-libpd pms_p_long-pdlang: golden/libpd/pms_p_long.out
	exact $@ $^
	trace $@ $^

# On the run-time queue: a `metro`'s count through `$1 0.5` into `+~ 3` and through `8 $1` into an argument-less `log~`
# (the count its base).
pms_q_queue-libpd pms_q_queue-pdlang: golden/libpd/pms_q_queue.out
	exact $@ $^
	trace $@ $^

# On the run-time queue: a `pack`'s list (`pack f 0.5`, `pack 0.25 f`) of a `metro`'s count into an argument-less `-~`
# with nothing on its right inlet and into `dac~`'s inlet 0.
pms_r_pack-libpd pms_r_pack-pdlang: golden/libpd/pms_r_pack.out
	exact $@ $^
	trace $@ $^
