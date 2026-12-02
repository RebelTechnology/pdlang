# pdlang's hvcc-mode run-time control probes, and hvcc's own speed patches, in hvcc mode vs
# mainline hvcc's own C (the hvcc goldens, golden/hvcc/; tests/README.md): the run-time queue's timed objects into
# prints and into the signal graph (`random`, `,` messages, `line~` ramps, `bp~`'s centre frequency, `env~`, `moses`),
# hvcc's tests/pd/speed patches test-00-fire, test-01-fire, test-03-fire and test-10..15-obj-* (verbatim), GOP and
# `$N` abstractions, delay lines in signal sub-patches, and host events into the signal graph through the queue
# (`tgl`, `phasor~`, `snapshot~`, `lop~` / `hip~` cutoffs, `osc~` phase, `vcf~` q, `s~` / `r~` and `line` into
# `delread~` in sub-patches), host parameters with a declared range into `pipe` / `metro` / `delay` times, `sr~` and
# `bang~`, symbol atoms, poly.pd's counting loops, hvcc's control `tabwrite` / `tabread` tables (also `$0` tables of
# abstractions and tables across canvases) and hvcc's `poly` box. The probes of the host-parameter interface itself
# are cases/hvparam.mk's; a probe here that takes host events (its `.events` file) receives them through
# `@hv_param` / `@hv_event` receives, and a row of such a patch also checks its descriptor (`param-info`). Every
# row's trace is line-exact and its audio exact, and each also runs on wasm32 and thumbv7em (the derived rows). The
# speed patches render as long as hvcc's own speed runs (their -f<N> goldens: 312064 frames for test-00 /
# test-01, 96000 for the others), and p77b, p78a, p78b and j78a as long as their event lists ran (57600, 62400,
# 52800 and 62400 frames). The speed patches' `random` and `noise~` boxes take the seeds pdlang's hvcc mode
# gives them without seed options, which oracle/hvcc_gen.py writes into hvcc's C (hvcc draws fresh ones per build).
#
# The probes: p63a-d, j54 and the corpus rows herr35_*, herr39_e03, herr40_e01, ctl41_e07 (the run-time queue into
# prints, line~ and bp~); p64a-e, j56-j58 (env~ and moses on the queue); p65a-d, j59, j60, ctl42_e12 (GOP inlets and
# outlets, `$N` float and symbol arguments, one sub-canvas instanced twice, a number box with an extra argument);
# p66a-f, r62_04, j61-j63 (delwrite~ / delread~ / vd~ across signal sub-patches, two instances of one delay
# abstraction, feedback across a sub-patch); p67a-h, r59_02, r59_05, j67a, j67b (`tgl`, `phasor~`'s frequency and
# `snapshot~` stamps and order on the queue); p68a-f, r60_01, j68a, j68b (`lop~` / `hip~` cutoffs mid-block and
# clamped, `osc~` phase resets, an unfed `tgl`); p69a-d, j69a (`vcf~` with static, run-time and negative q, two in
# series, `vd~` with an extra argument); p70a-f, j70a, j70b (`snapshot~` outlet order in nested sub-patches, `vcf~` q
# from a `delay` / a loadbang message / a trigger, `phasor~` fed a signal frequency from the queue); p71f-h, j71c (`s~`
# / `r~` read before and after the write in a signal sub-patch, two instances of one `$0` abstraction); p72a-c (`line`
# into `delread~`, also in a sub-patch); p73e (a root-graph queue counter into an abstraction's `sig~`); p76a-c,
# j76b, p77a, p77b, p78a, p78b, j78a (a declared-range host parameter into a `pipe` delay or a `metro` period, a
# restarted `delay`, a `timer`, bursts through `sel`, `spigot` and `mod`); psr_print, psr_msgs, psr_audio (`sr~`);
# pbang_print, pbang_mix, pbang_audio (`bang~`); psa_load, psa_arith (symbol atoms); pc223a-d, pc223g, pc223h
# (poly.pd's counting loop, at load and host-fed); hq229a-j (control `tabwrite` / `tabread` of one table: indices out
# of range, fractions and negatives, a `set` of the writer's own table); hq230a-e, hq230g_a-f (`$0` tables of
# abstraction instances, a table read or written from another canvas); ppoly270_* (`poly`; the paramvec probe
# ppoly270_testpoly_x, a verbatim copy of hvcc's tests/pd/control/test-poly.pd, is the row
# `ctlvec-test-poly-hvcc`, whose golden is the same file). Each had a
# hand-written trace over the blocks its event list processed (32 to 312064 frames, in host calls of 16 to 512), which
# its golden's trace equals line for line over those frames but where its `random` draws depend on the seed (p63a)
# or a `bang~` print is stamped with the start of each host call, 64 frames here (pbang_print, pbang_mix); a
# host send inside a call at frame C with delay d is the `.events` line at the tick F before C with delay (C - F) / 48
# + d ms, rounded up at four decimals (the same sample on both sides). The audio spot goldens those probes carried are
# not carried: each golden's audio is hvcc's own render of the suite's input, which `exact` compares on every sample.

# The run-time queue into prints, line~ and bp~: p63a-d, j54, the corpus rows; hvcc's test-01-fire and test-03-fire.
hvctl-p63a_random_queue-hvcc: golden/hvcc/hvctl-p63a_random_queue.out
	exact $@ $^
	trace $@ $^

hvctl-p63b_msg_comma-hvcc: golden/hvcc/hvctl-p63b_msg_comma.out
	exact $@ $^
	trace $@ $^

hvctl-p63c_line_ramp_interrupted-hvcc: golden/hvcc/hvctl-p63c_line_ramp_interrupted.out
	exact $@ $^
	trace $@ $^

hvctl-p63d_bp_runtime_fc-hvcc: golden/hvcc/hvctl-p63d_bp_runtime_fc.out
	exact $@ $^
	trace $@ $^

hvctl-j54_line_edges-hvcc: golden/hvcc/hvctl-j54_line_edges.out
	exact $@ $^
	trace $@ $^

hvctl-herr35_h01_metro-hvcc: golden/hvcc/hvctl-herr35_h01_metro.out
	exact $@ $^
	trace $@ $^

hvctl-herr35_h02_value_f-hvcc: golden/hvcc/hvctl-herr35_h02_value_f.out
	exact $@ $^
	trace $@ $^

hvctl-herr35_h07_symbol-hvcc: golden/hvcc/hvctl-herr35_h07_symbol.out
	exact $@ $^
	trace $@ $^

hvctl-herr35_h14_comma-hvcc: golden/hvcc/hvctl-herr35_h14_comma.out
	exact $@ $^
	trace $@ $^

hvctl-herr35_h16_line_arg-hvcc: golden/hvcc/hvctl-herr35_h16_line_arg.out
	exact $@ $^
	trace $@ $^

hvctl-herr35_qe1_float_obj-hvcc: golden/hvcc/hvctl-herr35_qe1_float_obj.out
	exact $@ $^
	trace $@ $^

hvctl-herr39_e03_symbol_to_line-hvcc: golden/hvcc/hvctl-herr39_e03_symbol_to_line.out
	exact $@ $^
	trace $@ $^

hvctl-herr40_e01_fanout_binop_after_del-hvcc: golden/hvcc/hvctl-herr40_e01_fanout_binop_after_del.out
	exact $@ $^
	trace $@ $^

hvctl-ctl41_e07_comma_via_bus_to_line-hvcc: golden/hvcc/hvctl-ctl41_e07_comma_via_bus_to_line.out
	exact $@ $^
	trace $@ $^

hvctl-test-01-fire-hvcc: golden/hvcc-f312064/hvctl-test-01-fire.out
	exact $@ $^
	trace $@ $^

hvctl-test-03-fire-hvcc: golden/hvcc-f96000/hvctl-test-03-fire.out
	exact $@ $^
	trace $@ $^

# env~ and moses on the run-time queue: p64a-e, j56-j58; hvcc's test-00-fire and test-10..15-obj-*.
hvctl-p64a_env_sig_print-hvcc: golden/hvcc/hvctl-p64a_env_sig_print.out
	exact $@ $^
	trace $@ $^

hvctl-p64b_env_args_ramp-hvcc: golden/hvcc/hvctl-p64b_env_args_ramp.out
	exact $@ $^
	trace $@ $^

hvctl-p64c_env_to_sig-hvcc: golden/hvcc/hvctl-p64c_env_to_sig.out
	exact $@ $^
	trace $@ $^

hvctl-p64d_moses_queue-hvcc: golden/hvcc/hvctl-p64d_moses_queue.out
	exact $@ $^
	trace $@ $^

hvctl-p64e_env_args_300_200-hvcc: golden/hvcc/hvctl-p64e_env_args_300_200.out
	exact $@ $^
	trace $@ $^

hvctl-j56_env_overlap-hvcc: golden/hvcc/hvctl-j56_env_overlap.out
	exact $@ $^
	trace $@ $^

hvctl-j57_env_onearg-hvcc: golden/hvcc/hvctl-j57_env_onearg.out
	exact $@ $^
	trace $@ $^

hvctl-j58_env_midblock-hvcc: golden/hvcc/hvctl-j58_env_midblock.out
	exact $@ $^
	trace $@ $^

hvctl-test-00-fire-hvcc: golden/hvcc-f312064/hvctl-test-00-fire.out
	exact $@ $^
	trace $@ $^

hvctl-test-10-obj-add-hvcc: golden/hvcc-f96000/hvctl-test-10-obj-add.out
	exact $@ $^
	trace $@ $^

hvctl-test-11-obj-bp-hvcc: golden/hvcc-f96000/hvctl-test-11-obj-bp.out
	exact $@ $^
	trace $@ $^

hvctl-test-12-obj-mul-hvcc: golden/hvcc-f96000/hvctl-test-12-obj-mul.out
	exact $@ $^
	trace $@ $^

hvctl-test-13-obj-noise-hvcc: golden/hvcc-f96000/hvctl-test-13-obj-noise.out
	exact $@ $^
	trace $@ $^

hvctl-test-14-obj-osc-hvcc: golden/hvcc-f96000/hvctl-test-14-obj-osc.out
	exact $@ $^
	trace $@ $^

hvctl-test-15-obj-lop-hvcc: golden/hvcc-f96000/hvctl-test-15-obj-lop.out
	exact $@ $^
	trace $@ $^

# GOP and `$N` abstractions: p65a-d, j59, j60, ctl42_e12.
hvctl-p65a_gop_lets-hvcc: golden/hvcc/hvctl-p65a_gop_lets.out
	exact $@ $^
	trace $@ $^

hvctl-p65b_dollar_float-hvcc: golden/hvcc/hvctl-p65b_dollar_float.out
	exact $@ $^
	trace $@ $^

hvctl-p65c_dollar_symbol-hvcc: golden/hvcc/hvctl-p65c_dollar_symbol.out
	exact $@ $^
	trace $@ $^

hvctl-p65d_subcanvas_twice-hvcc: golden/hvcc/hvctl-p65d_subcanvas_twice.out
	exact $@ $^
	trace $@ $^

hvctl-j59_gopsub-hvcc: golden/hvcc/hvctl-j59_gopsub.out
	exact $@ $^
	trace $@ $^

hvctl-j60_num-hvcc: golden/hvcc/hvctl-j60_num.out
	exact $@ $^
	trace $@ $^

hvctl-ctl42_e12_number_obj_extra_arg-hvcc: golden/hvcc/hvctl-ctl42_e12_number_obj_extra_arg.out
	exact $@ $^
	trace $@ $^

# Delay lines in signal sub-patches: p66a-f, r62_04, j61-j63.
hvctl-p66a_same_sub_read_first-hvcc: golden/hvcc/hvctl-p66a_same_sub_read_first.out
	exact $@ $^
	trace $@ $^

hvctl-p66b_writer_in_sub-hvcc: golden/hvcc/hvctl-p66b_writer_in_sub.out
	exact $@ $^
	trace $@ $^

hvctl-p66c_reader_in_sub-hvcc: golden/hvcc/hvctl-p66c_reader_in_sub.out
	exact $@ $^
	trace $@ $^

hvctl-p66d_two_instances-hvcc: golden/hvcc/hvctl-p66d_two_instances.out
	exact $@ $^
	trace $@ $^

hvctl-p66e_pingpong_sub-hvcc: golden/hvcc/hvctl-p66e_pingpong_sub.out
	exact $@ $^
	trace $@ $^

hvctl-p66f_delread_in_sub-hvcc: golden/hvcc/hvctl-p66f_delread_in_sub.out
	exact $@ $^
	trace $@ $^

hvctl-r62_04_delay_in_sub-hvcc: golden/hvcc/hvctl-r62_04_delay_in_sub.out
	exact $@ $^
	trace $@ $^

hvctl-j61_sub_write_first-hvcc: golden/hvcc/hvctl-j61_sub_write_first.out
	exact $@ $^
	trace $@ $^

hvctl-j62_nested_write_in_inner-hvcc: golden/hvcc/hvctl-j62_nested_write_in_inner.out
	exact $@ $^
	trace $@ $^

hvctl-j63_feedback_across_sub-hvcc: golden/hvcc/hvctl-j63_feedback_across_sub.out
	exact $@ $^
	trace $@ $^

# tgl, phasor~ and snapshot~ on the run-time queue: p67a-h, r59_02, r59_05, j67a, j67b.
hvctl-p67a_phasor_freq_midblock-hvcc: golden/hvcc-info/hvctl-p67a_phasor_freq_midblock.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p67b_tgl_on_queue-hvcc: golden/hvcc-info/hvctl-p67b_tgl_on_queue.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p67c_chronos_rate-hvcc: golden/hvcc-info/hvctl-p67c_chronos_rate.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p67d_two_updates_one_instant-hvcc: golden/hvcc-info/hvctl-p67d_two_updates_one_instant.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p67e_snapshot_stamp_value-hvcc: golden/hvcc-info/hvctl-p67e_snapshot_stamp_value.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p67f_snapshot_into_phasor-hvcc: golden/hvcc-info/hvctl-p67f_snapshot_into_phasor.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p67g_two_snapshots_b_first-hvcc: golden/hvcc-info/hvctl-p67g_two_snapshots_b_first.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p67h_two_snapshots_a_first-hvcc: golden/hvcc-info/hvctl-p67h_two_snapshots_a_first.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-r59_02_param_to_phasor-hvcc: golden/hvcc-info/hvctl-r59_02_param_to_phasor.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-r59_05_param_snapshot-hvcc: golden/hvcc-info/hvctl-r59_05_param_snapshot.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-j67a_tgl_float_then_bangs-hvcc: golden/hvcc-info/hvctl-j67a_tgl_float_then_bangs.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-j67b_snapshot_bang_phasor750-hvcc: golden/hvcc-info/hvctl-j67b_snapshot_bang_phasor750.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

# lop~ / hip~ cutoffs and osc~ phase on the run-time queue: p68a-f, r60_01, j68a, j68b.
hvctl-p68a_lop_cutoff_midblock-hvcc: golden/hvcc-info/hvctl-p68a_lop_cutoff_midblock.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p68b_hip_cutoff_clamp-hvcc: golden/hvcc-info/hvctl-p68b_hip_cutoff_clamp.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p68c_osc_phase_sigfreq-hvcc: golden/hvcc-info/hvctl-p68c_osc_phase_sigfreq.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p68d_osc_phase_krate-hvcc: golden/hvcc-info/hvctl-p68d_osc_phase_krate.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p68e_lop_hip_one_param-hvcc: golden/hvcc-info/hvctl-p68e_lop_hip_one_param.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p68f_unfed_tgl_inert-hvcc: golden/hvcc-info/hvctl-p68f_unfed_tgl_inert.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-r60_01_metro_to_osc_phase-hvcc: golden/hvcc/hvctl-r60_01_metro_to_osc_phase.out
	exact $@ $^
	trace $@ $^

hvctl-j68a_hip_cutoff_clip0_twice-hvcc: golden/hvcc-info/hvctl-j68a_hip_cutoff_clip0_twice.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-j68b_krate_osc_phase_resets-hvcc: golden/hvcc-info/hvctl-j68b_krate_osc_phase_resets.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

# vcf~ with run-time and static q, vd~ with an extra argument: p69a-d, j69a.
hvctl-p69a_vcf_static_q_moving_f-hvcc: golden/hvcc/hvctl-p69a_vcf_static_q_moving_f.out
	exact $@ $^
	trace $@ $^

hvctl-p69b_vcf_runtime_q_param-hvcc: golden/hvcc-info/hvctl-p69b_vcf_runtime_q_param.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p69c_vcf_two_pole_series-hvcc: golden/hvcc-info/hvctl-p69c_vcf_two_pole_series.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p69d_vd_extra_arg_ignored-hvcc: golden/hvcc/hvctl-p69d_vd_extra_arg_ignored.out
	exact $@ $^
	trace $@ $^

hvctl-j69a_vcf_negative_q_passthrough-hvcc: golden/hvcc-info/hvctl-j69a_vcf_negative_q_passthrough.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

# snapshot~ outlet order in sub-patches, phasor~ and vcf~ fed from the queue: p70a-f, j70a, j70b.
hvctl-p70a_two_snaps_sub_outlet_order-hvcc: golden/hvcc-info/hvctl-p70a_two_snaps_sub_outlet_order.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p70b_nested_subs_outlet_order-hvcc: golden/hvcc-info/hvctl-p70b_nested_subs_outlet_order.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p70c_unconnected_outlet_leaf-hvcc: golden/hvcc-info/hvctl-p70c_unconnected_outlet_leaf.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p70d_j69b_vcf_q_from_delay-hvcc: golden/hvcc/hvctl-p70d_j69b_vcf_q_from_delay.out
	exact $@ $^
	trace $@ $^

hvctl-p70e_phasor_signal_freq_queue-hvcc: golden/hvcc-info/hvctl-p70e_phasor_signal_freq_queue.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p70f_vcf_q_from_loadbang_msg-hvcc: golden/hvcc/hvctl-p70f_vcf_q_from_loadbang_msg.out
	exact $@ $^
	trace $@ $^

hvctl-j70a_three_snaps_outlet_order-hvcc: golden/hvcc-info/hvctl-j70a_three_snaps_outlet_order.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-j70b_vcf_q_trigger_order-hvcc: golden/hvcc/hvctl-j70b_vcf_q_trigger_order.out
	exact $@ $^
	trace $@ $^

# s~ / r~ in a signal sub-patch, two instances of one $0 abstraction: p71f-h, j71c.
hvctl-p71f_sr_sub_read_first-hvcc: golden/hvcc/hvctl-p71f_sr_sub_read_first.out
	exact $@ $^
	trace $@ $^

hvctl-p71g_sr_sub_dac_write_first-hvcc: golden/hvcc/hvctl-p71g_sr_sub_dac_write_first.out
	exact $@ $^
	trace $@ $^

hvctl-p71h_two_instances_dollar0-hvcc: golden/hvcc/hvctl-p71h_two_instances_dollar0.out
	exact $@ $^
	trace $@ $^

hvctl-j71c_sr_sub_chain_read_first-hvcc: golden/hvcc/hvctl-j71c_sr_sub_chain_read_first.out
	exact $@ $^
	trace $@ $^

# `line` into delread~: p72a-c.
hvctl-p72a_line_into_delread-hvcc: golden/hvcc/hvctl-p72a_line_into_delread.out
	exact $@ $^
	trace $@ $^

hvctl-p72b_line_ramp_two_delreads-hvcc: golden/hvcc/hvctl-p72b_line_ramp_two_delreads.out
	exact $@ $^
	trace $@ $^

hvctl-p72c_sub_line_into_delread-hvcc: golden/hvcc/hvctl-p72c_sub_line_into_delread.out
	exact $@ $^
	trace $@ $^

# A root-graph run-time queue counter into an abstraction's sig~: p73e.
hvctl-p73e_root_graph_queue_sig_abs-hvcc: golden/hvcc/hvctl-p73e_root_graph_queue_sig_abs.out
	exact $@ $^
	trace $@ $^

# Host parameters with a declared range into pipe / metro / delay times, restarted delays, timers and bursts through
# sel / spigot / mod: p76a-c, j76b, p77a, p77b, p78a, p78b, j78a.
hvctl-p76a_param_pipe_delay-hvcc: golden/hvcc-info/hvctl-p76a_param_pipe_delay.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p76b_param_metro_period-hvcc: golden/hvcc-info/hvctl-p76b_param_metro_period.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p76c_two_params_pipe_metro-hvcc: golden/hvcc-info/hvctl-p76c_two_params_pipe_metro.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-j76b_negrange_small_delay-hvcc: golden/hvcc-info/hvctl-j76b_negrange_small_delay.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p77a_restart_del_pipe-hvcc: golden/hvcc-info/hvctl-p77a_restart_del_pipe.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p77b_timer_del_pipe-hvcc: golden/hvcc-f57600-info/hvctl-p77b_timer_del_pipe.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p78a_burst_sel_pipe-hvcc: golden/hvcc-f62400-info/hvctl-p78a_burst_sel_pipe.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p78b_burst_spigot_pipe-hvcc: golden/hvcc-f52800-info/hvctl-p78b_burst_spigot_pipe.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-j78a_burst_mod3_pipe-hvcc: golden/hvcc-f62400-info/hvctl-j78a_burst_mod3_pipe.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

# sr~ into prints, messages and the signal graph: psr_print, psr_msgs, psr_audio.
hvctl-psr_print-hvcc: golden/hvcc/hvctl-psr_print.out
	exact $@ $^
	trace $@ $^

hvctl-psr_msgs-hvcc: golden/hvcc/hvctl-psr_msgs.out
	exact $@ $^
	trace $@ $^

hvctl-psr_audio-hvcc: golden/hvcc/hvctl-psr_audio.out
	exact $@ $^
	trace $@ $^

# A bang into prints, mixed with floats, and into the signal graph: pbang_print, pbang_mix, pbang_audio.
hvctl-pbang_print-hvcc: golden/hvcc/hvctl-pbang_print.out
	exact $@ $^
	trace $@ $^

hvctl-pbang_mix-hvcc: golden/hvcc/hvctl-pbang_mix.out
	exact $@ $^
	trace $@ $^

hvctl-pbang_audio-hvcc: golden/hvcc/hvctl-pbang_audio.out
	exact $@ $^
	trace $@ $^

# Symbol atoms at load and in arithmetic: psa_load, psa_arith.
hvctl-psa_load-hvcc: golden/hvcc/hvctl-psa_load.out
	exact $@ $^
	trace $@ $^

hvctl-psa_arith-hvcc: golden/hvcc/hvctl-psa_arith.out
	exact $@ $^
	trace $@ $^

# poly.pd's counting loops (an `until` bounded by a count), static and host-fed: pc223a-d, pc223g, pc223h.
hvctl-pc223a_n0_print-hvcc: golden/hvcc/hvctl-pc223a_n0_print.out
	exact $@ $^
	trace $@ $^

hvctl-pc223b_n1_print-hvcc: golden/hvcc/hvctl-pc223b_n1_print.out
	exact $@ $^
	trace $@ $^

hvctl-pc223c_n8_print-hvcc: golden/hvcc/hvctl-pc223c_n8_print.out
	exact $@ $^
	trace $@ $^

hvctl-pc223d_twice_print-hvcc: golden/hvcc/hvctl-pc223d_twice_print.out
	exact $@ $^
	trace $@ $^

hvctl-pc223g_n8_both-hvcc: golden/hvcc/hvctl-pc223g_n8_both.out
	exact $@ $^
	trace $@ $^

hvctl-pc223h_host_print-hvcc: golden/hvcc-info/hvctl-pc223h_host_print.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

# hvcc's control tabwrite / tabread on one table, host-fed: hq229a-j.
hvctl-hq229a_write_read-hvcc: golden/hvcc-info/hvctl-hq229a_write_read.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-hq229b_two_indices-hvcc: golden/hvcc-info/hvctl-hq229b_two_indices.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-hq229c_initial-hvcc: golden/hvcc-info/hvctl-hq229c_initial.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-hq229d_overwrite-hvcc: golden/hvcc-info/hvctl-hq229d_overwrite.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-hq229e_last_index-hvcc: golden/hvcc-info/hvctl-hq229e_last_index.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-hq229f_metro_counter-hvcc: golden/hvcc-info/hvctl-hq229f_metro_counter.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-hq229g_out_of_range_then_in-hvcc: golden/hvcc-info/hvctl-hq229g_out_of_range_then_in.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-hq229h_size1-hvcc: golden/hvcc-info/hvctl-hq229h_size1.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-hq229i_fraction_negative-hvcc: golden/hvcc-info/hvctl-hq229i_fraction_negative.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-hq229j_set_own_table-hvcc: golden/hvcc-info/hvctl-hq229j_set_own_table.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

# hvcc's control tables in `$0` abstractions and read or written across canvases (sub-patches, abstractions, two
# instances): hq230a-e, hq230g_a-f.
hvctl-hq230a_write_read-hvcc: golden/hvcc-info/hvctl-hq230a_write_read.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-hq230b_unwritten-hvcc: golden/hvcc-info/hvctl-hq230b_unwritten.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-hq230c_host_fed-hvcc: golden/hvcc-info/hvctl-hq230c_host_fed.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-hq230d_metro_counter-hvcc: golden/hvcc-info/hvctl-hq230d_metro_counter.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-hq230e_two_instances-hvcc: golden/hvcc-info/hvctl-hq230e_two_instances.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-hq230g_a_top_table_sub_access-hvcc: golden/hvcc-info/hvctl-hq230g_a_top_table_sub_access.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-hq230g_b_abs_table_sub_access-hvcc: golden/hvcc-info/hvctl-hq230g_b_abs_table_sub_access.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-hq230g_c_two_subs-hvcc: golden/hvcc-info/hvctl-hq230g_c_two_subs.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-hq230g_d_abs_writer-hvcc: golden/hvcc-info/hvctl-hq230g_d_abs_writer.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-hq230g_e_top_write_sub_read-hvcc: golden/hvcc-info/hvctl-hq230g_e_top_write_sub_read.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-hq230g_f_two_instances_sub-hvcc: golden/hvcc-info/hvctl-hq230g_f_two_instances_sub.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

# hvcc's `poly` box: voice allocation with and without stealing, a repeated pitch, a note-off not held, velocity 0,
# `stop` and `clear`, one and 64 voices, no and one argument, host-fed notes, two boxes, and an abstraction instanced
# twice: ppoly270_* (hvcc's own test-poly patch is cases/ctlvec.mk's `ctlvec-test-poly-hvcc`).
hvctl-ppoly270_nosteal4_x-hvcc: golden/hvcc/hvctl-ppoly270_nosteal4_x.out
	exact $@ $^
	trace $@ $^

hvctl-ppoly270_steal2_x-hvcc: golden/hvcc/hvctl-ppoly270_steal2_x.out
	exact $@ $^
	trace $@ $^

hvctl-ppoly270_samepitch_x-hvcc: golden/hvcc/hvctl-ppoly270_samepitch_x.out
	exact $@ $^
	trace $@ $^

hvctl-ppoly270_offnotheld_x-hvcc: golden/hvcc/hvctl-ppoly270_offnotheld_x.out
	exact $@ $^
	trace $@ $^

hvctl-ppoly270_vel0_x-hvcc: golden/hvcc/hvctl-ppoly270_vel0_x.out
	exact $@ $^
	trace $@ $^

hvctl-ppoly270_stop_x-hvcc: golden/hvcc/hvctl-ppoly270_stop_x.out
	exact $@ $^
	trace $@ $^

hvctl-ppoly270_clear_x-hvcc: golden/hvcc/hvctl-ppoly270_clear_x.out
	exact $@ $^
	trace $@ $^

hvctl-ppoly270_stopclear_steal_x-hvcc: golden/hvcc/hvctl-ppoly270_stopclear_steal_x.out
	exact $@ $^
	trace $@ $^

hvctl-ppoly270_one_x-hvcc: golden/hvcc/hvctl-ppoly270_one_x.out
	exact $@ $^
	trace $@ $^

hvctl-ppoly270_v64_x-hvcc: golden/hvcc/hvctl-ppoly270_v64_x.out
	exact $@ $^
	trace $@ $^

hvctl-ppoly270_noarg_x-hvcc: golden/hvcc/hvctl-ppoly270_noarg_x.out
	exact $@ $^
	trace $@ $^

hvctl-ppoly270_onearg_x-hvcc: golden/hvcc/hvctl-ppoly270_onearg_x.out
	exact $@ $^
	trace $@ $^

hvctl-ppoly270_hostfed_x-hvcc: golden/hvcc-info/hvctl-ppoly270_hostfed_x.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-ppoly270_two_x-hvcc: golden/hvcc/hvctl-ppoly270_two_x.out
	exact $@ $^
	trace $@ $^

hvctl-ppoly270_abstwice_x-hvcc: golden/hvcc/hvctl-ppoly270_abstwice_x.out
	exact $@ $^
	trace $@ $^
