# A one-float list into a signal object in libpd and pdlang mode (src/m_obj.c at f009fd8d): Pd's `inlet_list` hands a
# list of one float atom to a further inlet as `inlet_float` (a signal inlet's scalar, a float inlet's method), and
# `pd_defaultlist` hands it to the main inlet as `pd_float`, so `[list 0.5(` sets what `[0.5(` sets. Each row checks
# the audio and the trace in libpd and pdlang mode vs libpd. Same row form as signal.mk.

# On the static loadbang schedule: into a `*~`'s right and left inlet, a `del` bang's list, an `osc~`'s phase and
# frequency, `line~`, `lop~`'s cutoff, `vline~`, `phasor~` and `sig~`.
lsg_a_rmul-libpd lsg_a_rmul-pdlang: golden/libpd/lsg_a_rmul.out
	exact $@ $^
	trace $@ $^

lsg_b_lmul-libpd lsg_b_lmul-pdlang: golden/libpd/lsg_b_lmul.out
	exact $@ $^
	trace $@ $^

lsg_g_del-libpd lsg_g_del-pdlang: golden/libpd/lsg_g_del.out
	exact $@ $^
	trace $@ $^

lsg_h_oscphase-libpd lsg_h_oscphase-pdlang: golden/libpd/lsg_h_oscphase.out
	exact $@ $^
	trace $@ $^

lsg_i_oscf-libpd lsg_i_oscf-pdlang: golden/libpd/lsg_i_oscf.out
	exact $@ $^
	trace $@ $^

lsg_j_line-libpd lsg_j_line-pdlang: golden/libpd/lsg_j_line.out
	exact $@ $^
	trace $@ $^

lsg_k_lop-libpd lsg_k_lop-pdlang: golden/libpd/lsg_k_lop.out
	exact $@ $^
	trace $@ $^

lsg_l_vline-libpd lsg_l_vline-pdlang: golden/libpd/lsg_l_vline.out
	exact $@ $^
	trace $@ $^

lsg_m_phasor-libpd lsg_m_phasor-pdlang: golden/libpd/lsg_m_phasor.out
	exact $@ $^
	trace $@ $^

lsg_n_sig-libpd lsg_n_sig-pdlang: golden/libpd/lsg_n_sig.out
	exact $@ $^
	trace $@ $^

# A list of two floats spread over a `*~`'s inlets and over `dac~`'s channels, and a bare float, for comparison.
lsg_c_spread-libpd lsg_c_spread-pdlang: golden/libpd/lsg_c_spread.out
	exact $@ $^
	trace $@ $^

lsg_d_dac-libpd lsg_d_dac-pdlang: golden/libpd/lsg_d_dac.out
	exact $@ $^
	trace $@ $^

lsg_e_bare-libpd lsg_e_bare-pdlang: golden/libpd/lsg_e_bare.out
	exact $@ $^
	trace $@ $^

# On the run-time queue, from a `metro`: the same targets.
lsg_f_metro-libpd lsg_f_metro-pdlang: golden/libpd/lsg_f_metro.out
	exact $@ $^
	trace $@ $^

lsg_q_lmul-libpd lsg_q_lmul-pdlang: golden/libpd/lsg_q_lmul.out
	exact $@ $^
	trace $@ $^

lsg_q_oscphase-libpd lsg_q_oscphase-pdlang: golden/libpd/lsg_q_oscphase.out
	exact $@ $^
	trace $@ $^

lsg_q_oscf-libpd lsg_q_oscf-pdlang: golden/libpd/lsg_q_oscf.out
	exact $@ $^
	trace $@ $^

lsg_q_line-libpd lsg_q_line-pdlang: golden/libpd/lsg_q_line.out
	exact $@ $^
	trace $@ $^

lsg_q_lop-libpd lsg_q_lop-pdlang: golden/libpd/lsg_q_lop.out
	exact $@ $^
	trace $@ $^

lsg_q_vline-libpd lsg_q_vline-pdlang: golden/libpd/lsg_q_vline.out
	exact $@ $^
	trace $@ $^

lsg_q_phasor-libpd lsg_q_phasor-pdlang: golden/libpd/lsg_q_phasor.out
	exact $@ $^
	trace $@ $^

lsg_q_sig-libpd lsg_q_sig-pdlang: golden/libpd/lsg_q_sig.out
	exact $@ $^
	trace $@ $^

# A one-float list from a `[t l]` and from a `[list append]` (a float in, `list 0.5` out), at load and from a `metro`.
lsg_t_tl-libpd lsg_t_tl-pdlang: golden/libpd/lsg_t_tl.out
	exact $@ $^
	trace $@ $^

lsg_u_tlq-libpd lsg_u_tlq-pdlang: golden/libpd/lsg_u_tlq.out
	exact $@ $^
	trace $@ $^

lsg_v_append-libpd lsg_v_append-pdlang: golden/libpd/lsg_v_append.out
	exact $@ $^
	trace $@ $^

lsg_w_appendq-libpd lsg_w_appendq-pdlang: golden/libpd/lsg_w_appendq.out
	exact $@ $^
	trace $@ $^

# On the timed path (a `snapshot~` and `del` bangs): into a `sig~` and a `*~`'s right inlet.
lsg_x_timed-libpd lsg_x_timed-pdlang: golden/libpd/lsg_x_timed.out
	exact $@ $^
	trace $@ $^

lsg_y_timedmul-libpd lsg_y_timedmul-pdlang: golden/libpd/lsg_y_timedmul.out
	exact $@ $^
	trace $@ $^
