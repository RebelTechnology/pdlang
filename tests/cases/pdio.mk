# `dac~` / `adc~` channel arguments and the adds into one output channel (src/d_dac.c at f009fd8d). libpd and pdlang
# mode read a channel argument as Pd does (`dac_new` / `adc_new`: the atom's float truncated toward 0, a symbol 0): a
# `dac~` inlet whose channel is below 1 writes nothing (`dac_dsp`), an `adc~` outlet whose channel is below 1 is zero
# (`adc_dsp`; the oracle opens 2 in / 2 out). Several inlets on one channel each add into it (`plus_perform`), in
# inlet order, the `dac~`s in Pd's DSP order: the order decides the rounding of three or more adds (the `1e+08` /
# `-1e+08` shapes). Each row checks the audio and the trace vs libpd; the `-hvcc` rows (two `dac~` inlets on one
# channel, which hvcc builds) vs hvcc.

# `dac~ 1 2.0`, `dac~ 2.5 1`, `dac~ 1 1`, `dac~ 2 2`, `dac~ 1 -1` (channel 2 silent), `dac~ 1 left` (channel 2
# silent), `dac~ 2 1e0`.
pdio_a_dac2f-libpd pdio_a_dac2f-pdlang: golden/libpd/pdio_a_dac2f.out
	exact $@ $^
	trace $@ $^

pdio_b_dac25-libpd pdio_b_dac25-pdlang: golden/libpd/pdio_b_dac25.out
	exact $@ $^
	trace $@ $^

pdio_c_dac11-libpd pdio_c_dac11-pdlang: golden/libpd/pdio_c_dac11.out
	exact $@ $^
	trace $@ $^

pdio_d_dac22-libpd pdio_d_dac22-pdlang: golden/libpd/pdio_d_dac22.out
	exact $@ $^
	trace $@ $^

pdio_e_dacneg-libpd pdio_e_dacneg-pdlang: golden/libpd/pdio_e_dacneg.out
	exact $@ $^
	trace $@ $^

pdio_f_dacsym-libpd pdio_f_dacsym-pdlang: golden/libpd/pdio_f_dacsym.out
	exact $@ $^
	trace $@ $^

pdio_g_dac1e0-libpd pdio_g_dac1e0-pdlang: golden/libpd/pdio_g_dac1e0.out
	exact $@ $^
	trace $@ $^

# `adc~ 2.0`, `adc~ 2 -1` (outlet 1 zero), `adc~ 1.5 2`.
pdio_h_adc2f-libpd pdio_h_adc2f-pdlang: golden/libpd/pdio_h_adc2f.out
	exact $@ $^
	trace $@ $^

pdio_i_adcneg-libpd pdio_i_adcneg-pdlang: golden/libpd/pdio_i_adcneg.out
	exact $@ $^
	trace $@ $^

pdio_j_adc15-libpd pdio_j_adc15-pdlang: golden/libpd/pdio_j_adc15.out
	exact $@ $^
	trace $@ $^

# Three or more adds into one channel: two sub-patch `dac~`s and a root one (`1e+08`, `-1e+08`, `0.75`), `dac~`s in
# a sub-patch beside an `s~` / `r~` pair, `dac~ 1 1` beside `dac~ 1`, three flat `dac~`s, one `dac~ 1 1 1 2`, two
# sub-patch `dac~`s in a loop through `snapshot~`.
pdio_k_sameleaf-libpd pdio_k_sameleaf-pdlang: golden/libpd/pdio_k_sameleaf.out
	exact $@ $^
	trace $@ $^

pdio_l_sends-libpd pdio_l_sends-pdlang: golden/libpd/pdio_l_sends.out
	exact $@ $^
	trace $@ $^

pdio_m_dacset-libpd pdio_m_dacset-pdlang: golden/libpd/pdio_m_dacset.out
	exact $@ $^
	trace $@ $^

pdio_n_flat3-libpd pdio_n_flat3-pdlang: golden/libpd/pdio_n_flat3.out
	exact $@ $^
	trace $@ $^

pdio_o_dac111-libpd pdio_o_dac111-pdlang: golden/libpd/pdio_o_dac111.out
	exact $@ $^
	trace $@ $^

pdio_p_loop-libpd pdio_p_loop-pdlang: golden/libpd/pdio_p_loop.out
	exact $@ $^
	trace $@ $^

# The several-`dac~` probes whose pd-mode order moved off hvcc's (crates/pdlang-codegen/testdata/dac-cycle84/probes/):
# `dac~`s in two instances of an abstraction (pdio_dacab) beside root ones, a sub-patch feeding a root `dac~` beside
# the sub-patch's own, `dac~ 1` / `dac~ 2` / `dac~` / `dac~ 2 1` on one channel.
pdio_q_abs-libpd pdio_q_abs-pdlang: golden/libpd/pdio_q_abs.out
	exact $@ $^
	trace $@ $^

pdio_r_subout-libpd pdio_r_subout-pdlang: golden/libpd/pdio_r_subout.out
	exact $@ $^
	trace $@ $^

pdio_s_mixed-libpd pdio_s_mixed-pdlang: golden/libpd/pdio_s_mixed.out
	exact $@ $^
	trace $@ $^

# hvcc mode: `dac~ 1 1`, two adds into one output buffer (they commute bit for bit), vs hvcc's own C.
e05_dac_dup-hvcc: golden/hvcc/e05_dac_dup.out
	exact $@ $^
	trace $@ $^

re1_dac_11-hvcc: golden/hvcc/re1_dac_11.out
	exact $@ $^
	trace $@ $^
