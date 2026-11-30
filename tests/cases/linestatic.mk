# Pd's control `line` (src/x_time.c:241-335 at f009fd8d) on the static loadbang schedule in libpd and pdlang mode
# (docs/DESIGN-control-runtime.md, "Scope rule (B26)"): a `line` the loadbang instant and `del` bangs feed, whose output
# reaches a signal object, outputs Pd's per-grain values, each grain tick a scheduled dispatch. Each patch drives an
# `osc~`'s gain or frequency into both `dac~` channels; each row checks the audio and the trace in libpd and pdlang
# mode vs libpd. Same row form as signal.mk.

# A ramp into a `*~` right inlet, into a `sig~` with Pd's default grain (no creation argument), into an `osc~`'s
# frequency; a ramp time of 0 (a jump).
pls_a_mulright-libpd pls_a_mulright-pdlang: golden/libpd/pls_a_mulright.out
	exact $@ $^
	trace $@ $^

pls_b_sig_nograin-libpd pls_b_sig_nograin-pdlang: golden/libpd/pls_b_sig_nograin.out
	exact $@ $^
	trace $@ $^

pls_c_oscfreq-libpd pls_c_oscfreq-pdlang: golden/libpd/pls_c_oscfreq.out
	exact $@ $^
	trace $@ $^

pls_d_jump-libpd pls_d_jump-pdlang: golden/libpd/pls_d_jump.out
	exact $@ $^
	trace $@ $^

# Two messages into one line at load (the second ramp replaces the first), `stop` and `set` at load.
pls_e_two-libpd pls_e_two-pdlang: golden/libpd/pls_e_two.out
	exact $@ $^
	trace $@ $^

pls_f_stop-libpd pls_f_stop-pdlang: golden/libpd/pls_f_stop.out
	exact $@ $^
	trace $@ $^

pls_g_set-libpd pls_g_set-pdlang: golden/libpd/pls_g_set.out
	exact $@ $^
	trace $@ $^

# A line through a control binop; a list that sets the ramp time and the grain (a last tick shorter than the grain);
# grain ticks interleaved with a `del` bang; a jump through `mtof` (a lifted class, folded at load).
pls_h_add-libpd pls_h_add-pdlang: golden/libpd/pls_h_add.out
	exact $@ $^
	trace $@ $^

pls_i_grain-libpd pls_i_grain-pdlang: golden/libpd/pls_i_grain.out
	exact $@ $^
	trace $@ $^

pls_j_del-libpd pls_j_del-pdlang: golden/libpd/pls_j_del.out
	exact $@ $^
	trace $@ $^

pls_k_mtofjump-libpd pls_k_mtofjump-pdlang: golden/libpd/pls_k_mtofjump.out
	exact $@ $^
	trace $@ $^

# Ramps past 64 grain ticks (the schedule holds 4096 dispatches): 65 ticks and 100 ticks ending inside the render,
# 1000 ticks (the render, about 1 s from the loadbang, holds the first 50), 300 ticks at a 1 ms grain (several per
# 64-sample tick) ending inside the render, two long ramps at once, and a long ramp beside a `del`.
pls_l_65-libpd pls_l_65-pdlang: golden/libpd/pls_l_65.out
	exact $@ $^
	trace $@ $^

pls_m_100-libpd pls_m_100-pdlang: golden/libpd/pls_m_100.out
	exact $@ $^
	trace $@ $^

pls_n_1000-libpd pls_n_1000-pdlang: golden/libpd/pls_n_1000.out
	exact $@ $^
	trace $@ $^

pls_o_300-libpd pls_o_300-pdlang: golden/libpd/pls_o_300.out
	exact $@ $^
	trace $@ $^

pls_p_tworamps-libpd pls_p_tworamps-pdlang: golden/libpd/pls_p_tworamps.out
	exact $@ $^
	trace $@ $^

pls_q_longdel-libpd pls_q_longdel-pdlang: golden/libpd/pls_q_longdel.out
	exact $@ $^
	trace $@ $^

# Messages from `del` bangs into a line: a delayed start, a second del's ramp after the first ends, a retarget
# mid-ramp, `stop`, a second ramp past the render's end, del bangs at the same Pd time as a grain tick (one before
# the tick, one after), a retarget after 120 grain ticks, a jump and ramps into an `osc~`'s frequency, and `set`, a
# jump and a ramp after the first ends.
pls_r_delonly-libpd pls_r_delonly-pdlang: golden/libpd/pls_r_delonly.out
	exact $@ $^
	trace $@ $^

pls_s_twodel-libpd pls_s_twodel-pdlang: golden/libpd/pls_s_twodel.out
	exact $@ $^
	trace $@ $^

pls_t_retarget-libpd pls_t_retarget-pdlang: golden/libpd/pls_t_retarget.out
	exact $@ $^
	trace $@ $^

pls_u_stop-libpd pls_u_stop-pdlang: golden/libpd/pls_u_stop.out
	exact $@ $^
	trace $@ $^

pls_v_seq-libpd pls_v_seq-pdlang: golden/libpd/pls_v_seq.out
	exact $@ $^
	trace $@ $^

pls_w_sametime-libpd pls_w_sametime-pdlang: golden/libpd/pls_w_sametime.out
	exact $@ $^
	trace $@ $^

pls_x_retargetlong-libpd pls_x_retargetlong-pdlang: golden/libpd/pls_x_retargetlong.out
	exact $@ $^
	trace $@ $^

pls_y_delfreq-libpd pls_y_delfreq-pdlang: golden/libpd/pls_y_delfreq.out
	exact $@ $^
	trace $@ $^

pls_z_setjump-libpd pls_z_setjump-pdlang: golden/libpd/pls_z_setjump.out
	exact $@ $^
	trace $@ $^
