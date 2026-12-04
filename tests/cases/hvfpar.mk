# pdlang's hvcc-mode probes of the forms batches' host interface, in hvcc mode vs mainline hvcc's own C (the hvcc
# goldens, golden/hvcc/; tests/README.md): `random` at load from the build seed, `adc~` channels, host parameters
# (`@hv_param`) and events (`@hv_event`) into signal comparisons, `+~` / `*~`, `phasor~` phase and frequency, `clip~`
# thresholds, a `sig~` variable, `lop~` inlet 0, `line` arguments and an identity binop, plain receives and GUI
# receive names the host addresses (with or without an in-patch sender, in sub-patches, `$0` names in abstractions),
# every output channel written, and `adc~`, value GUIs and `delay` arguments on the run-time queue. Every row's trace
# is line-exact, its audio exact and its host-parameter descriptor hvcc's line for line (`param-info`; every patch
# has an -info golden), and each also runs on wasm32 and thumbv7em (the derived rows). r60_02 has a
# WASM_GOLDEN argument: its `phasor~`, whose frequency a 1 ms `metro` counter raises past the Nyquist frequency, parts
# hvcc's gcc build from its emcc build, so its wasm32 row is judged against the emcc build (tests/README.md, "Targets").
#
# Each probe's .events file is the event list its host ran, a send at frame C with delay d the line at the tick F
# before C with delay (C - F) / 48 + d ms, rounded up at four decimals (the same sample on both sides). A name the
# patch receives with `@hv_param` / `@hv_event` is sent by name; any other receive (a plain `r NAME`, a GUI's receive
# name, a `$0-NAME` as hvcc numbers `$0`: 1001 for the root, then each abstraction instance's own) by hvcc's hash of
# the name, a float or a list as `list 0x<hash>`, a bang as `msg 0x<hash> b`, as hvcc's host addresses it. `random`
# (f73_rn*) draws from the seeds pdlang's hvcc mode gives each box without seed options, which oracle/hvcc_gen.py
# writes into hvcc's C. Each probe had a hand-written trace over the frames its event list ran, which its golden's
# trace equals line for line over those frames; the audio spot goldens some carried are not carried: each golden's
# audio is hvcc's own render of the suite's input (tests/input.h), which `exact` compares on every sample. Two
# probes of the same batch are rows of other families: e97n_hip_in0_host (hvcc compiles it, hvcc mode refuses it) of
# cases/hvrefused.mk, hvdt_e97m_delread_time_host (exact vs hvcc) of cases/hvdelt.mk; their descriptors equal those
# of hp97d_lop_in0_host and hp97k_lop_vd_host here, one host parameter each of the same name and range.

# The arguments of this file's patches (tools/cases.py, tests/README.md "Arguments"), each written only where it
# deviates from the default.
WASM_GOLDEN.hvfpar-r60_02_metro_to_phasor := 1

# `random` at load from the build seed: f73_rn01, rn02, rn05, rn06 (batch 4).
hvfpar-f73_rn01-hvcc: golden/hvcc-info/hvfpar-f73_rn01.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-f73_rn02-hvcc: golden/hvcc-info/hvfpar-f73_rn02.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-f73_rn05-hvcc: golden/hvcc-info/hvfpar-f73_rn05.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-f73_rn06-hvcc: golden/hvcc-info/hvfpar-f73_rn06.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

# `adc~` channels into `dac~` and through signal objects: f83_ad01-ad06, ad11, ad13-ad16 (batch 14).
hvfpar-f83_ad01-hvcc: golden/hvcc-info/hvfpar-f83_ad01.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-f83_ad02-hvcc: golden/hvcc-info/hvfpar-f83_ad02.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-f83_ad03-hvcc: golden/hvcc-info/hvfpar-f83_ad03.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-f83_ad04-hvcc: golden/hvcc-info/hvfpar-f83_ad04.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-f83_ad05-hvcc: golden/hvcc-info/hvfpar-f83_ad05.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-f83_ad06-hvcc: golden/hvcc-info/hvfpar-f83_ad06.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-f83_ad11-hvcc: golden/hvcc-info/hvfpar-f83_ad11.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-f83_ad13-hvcc: golden/hvcc-info/hvfpar-f83_ad13.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-f83_ad14-hvcc: golden/hvcc-info/hvfpar-f83_ad14.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-f83_ad15-hvcc: golden/hvcc-info/hvfpar-f83_ad15.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-f83_ad16-hvcc: golden/hvcc-info/hvfpar-f83_ad16.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

# Signal comparisons with a host parameter: p90a, p90b.
hvfpar-p90_a_cmp_fc_param-hvcc: golden/hvcc-info/hvfpar-p90_a_cmp_fc_param.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-p90_b_cmp_left_none_param-hvcc: golden/hvcc-info/hvfpar-p90_b_cmp_left_none_param.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

# `+~` / `*~` with host parameters: p92a, p92b.
hvfpar-p92_a_addmul_param-hvcc: golden/hvcc-info/hvfpar-p92_a_addmul_param.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-p92_b_mulfoo_param-hvcc: golden/hvcc-info/hvfpar-p92_b_mulfoo_param.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

# Plain receives nothing in the patch sends to, addressed by the host: p93a-l (prints, signals, a GUI receive, a sub-patch, `del`, `metro`, `line`, `$0` names).
hvfpar-p93a_unsent_print-hvcc: golden/hvcc-info/hvfpar-p93a_unsent_print.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-p93b_beside_pair-hvcc: golden/hvcc-info/hvfpar-p93b_beside_pair.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-p93c_bang_counter-hvcc: golden/hvcc-info/hvfpar-p93c_bang_counter.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-p93d_unsent_into_signal-hvcc: golden/hvcc-info/hvfpar-p93d_unsent_into_signal.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-p93e_unsent_osc_freq-hvcc: golden/hvcc-info/hvfpar-p93e_unsent_osc_freq.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-p93f_bang_into_sig-hvcc: golden/hvcc-info/hvfpar-p93f_bang_into_sig.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-p93g_gui_receive-hvcc: golden/hvcc-info/hvfpar-p93g_gui_receive.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-p93h_subpatch_depth-hvcc: golden/hvcc-info/hvfpar-p93h_subpatch_depth.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-p93i_host_del-hvcc: golden/hvcc-info/hvfpar-p93i_host_del.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-p93l_dollar0_names-hvcc: golden/hvcc-info/hvfpar-p93l_dollar0_names.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-p93j_metro_host-hvcc: golden/hvcc-info/hvfpar-p93j_metro_host.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-p93k_line_host-hvcc: golden/hvcc-info/hvfpar-p93k_line_host.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

# Receives that also have an in-patch sender, `adc~` beside a parameter: h94a-j.
hvfpar-h94a_sent_name-hvcc: golden/hvcc-info/hvfpar-h94a_sent_name.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-h94b_two_senders-hvcc: golden/hvcc-info/hvfpar-h94b_two_senders.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-h94c_dollar0_sent-hvcc: golden/hvcc-info/hvfpar-h94c_dollar0_sent.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-h94d_sent_into_sig-hvcc: golden/hvcc-info/hvfpar-h94d_sent_into_sig.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-h94e_host_after_del-hvcc: golden/hvcc-info/hvfpar-h94e_host_after_del.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-h94f_del_then_host-hvcc: golden/hvcc-info/hvfpar-h94f_del_then_host.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-h94h_gui_sent-hvcc: golden/hvcc-info/hvfpar-h94h_gui_sent.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-h94i_adc_line_param-hvcc: golden/hvcc-info/hvfpar-h94i_adc_line_param.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-h94j_adc_lop_param-hvcc: golden/hvcc-info/hvfpar-h94j_adc_lop_param.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

# Every output channel written: ob94a (no `dac~`), ob94k (one channel).
hvfpar-ob94k_dac1-hvcc: golden/hvcc-info/hvfpar-ob94k_dac1.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-ob94a_nodac-hvcc: golden/hvcc-info/hvfpar-ob94a_nodac.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

# `phasor~` phase and frequency, `clip~` thresholds from the host and the queue: c95a-l, r60_02.
hvfpar-c95a_phasor_t_host-hvcc: golden/hvcc-info/hvfpar-c95a_phasor_t_host.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-c95b_phasor_metro-hvcc: golden/hvcc-info/hvfpar-c95b_phasor_metro.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-c95c_phase_midblock-hvcc: golden/hvcc-info/hvfpar-c95c_phase_midblock.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-c95d_list_inlets-hvcc: golden/hvcc-info/hvfpar-c95d_list_inlets.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-c95e_del_route-hvcc: golden/hvcc-info/hvfpar-c95e_del_route.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-c95f_wraps-hvcc: golden/hvcc-info/hvfpar-c95f_wraps.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-c95h_two_phasors-hvcc: golden/hvcc-info/hvfpar-c95h_two_phasors.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-c95i_sent_phase-hvcc: golden/hvcc-info/hvfpar-c95i_sent_phase.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-c95j_clip_ctl-hvcc: golden/hvcc-info/hvfpar-c95j_clip_ctl.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-c95k_clip_args_routes-hvcc: golden/hvcc-info/hvfpar-c95k_clip_args_routes.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-c95l_clip_static-hvcc: golden/hvcc-info/hvfpar-c95l_clip_static.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-r60_02_metro_to_phasor-hvcc: golden/hvcc-info/hvfpar-r60_02_metro_to_phasor.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

# Host parameters into a `sig~` variable, `lop~` inlet 0 and `line` arguments: hp97a-k.
hvfpar-hp97a_snap_sig_host-hvcc: golden/hvcc-info/hvfpar-hp97a_snap_sig_host.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-hp97c_snap_fanin_two_vars-hvcc: golden/hvcc-info/hvfpar-hp97c_snap_fanin_two_vars.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-hp97d_lop_in0_host-hvcc: golden/hvcc-info/hvfpar-hp97d_lop_in0_host.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-hp97g_lop_in0_and_cut_host-hvcc: golden/hvcc-info/hvfpar-hp97g_lop_in0_and_cut_host.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-hp97k_lop_vd_host-hvcc: golden/hvcc-info/hvfpar-hp97k_lop_vd_host.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-hp97i_line_args_host-hvcc: golden/hvcc-info/hvfpar-hp97i_line_args_host.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-hp97j_line_args_five_host-hvcc: golden/hvcc-info/hvfpar-hp97j_line_args_five_host.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

# A host-fed LFO through an identity binop into a dead `snapshot~`: fi01.
hvfpar-fi01_lfo_host_dead_snap-hvcc: golden/hvcc-info/hvfpar-fi01_lfo_host_dead_snap.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

# `adc~`, value-GUI receives and `delay` arguments on the run-time queue: q100a-h.
hvfpar-q100a_delay_extra_args-hvcc: golden/hvcc-info/hvfpar-q100a_delay_extra_args.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-q100b_delay_numeric_extras-hvcc: golden/hvcc-info/hvfpar-q100b_delay_numeric_extras.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-q100c_hsl_recv_into_binop-hvcc: golden/hvcc-info/hvfpar-q100c_hsl_recv_into_binop.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-q100d_vsl_recv_osc_freq-hvcc: golden/hvcc-info/hvfpar-q100d_vsl_recv_osc_freq.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-q100e_nbx_hradio_recv_sig-hvcc: golden/hvcc-info/hvfpar-q100e_nbx_hradio_recv_sig.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-q100f_hsl_dollar0_names-hvcc: golden/hvcc-info/hvfpar-q100f_hsl_dollar0_names.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-q100g_adc_env_float_hsl-hvcc: golden/hvcc-info/hvfpar-q100g_adc_env_float_hsl.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvfpar-q100h_adc_metro_lop-hvcc: golden/hvcc-info/hvfpar-q100h_adc_metro_lop.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
