# pdlang's hvcc-mode run-time control probes, and hvcc's own speed patches, in hvcc mode vs
# mainline hvcc's own C (the hvcc goldens, golden/hvcc/; tests/README.md): the run-time queue's timed objects into
# prints and into the signal graph (`random`, `,` messages, `line~` ramps, `bp~`'s centre frequency, `env~`, `moses`),
# hvcc's tests/pd/speed patches test-00-fire, test-01-fire, test-03-fire and test-10..15-obj-* (verbatim), GOP and
# `$N` abstractions, delay lines in signal sub-patches, and host events into the signal graph through the queue
# (`tgl`, `phasor~`, `snapshot~`, `lop~` / `hip~` cutoffs, `osc~` phase, `vcf~` q, `s~` / `r~` and `line` into
# `delread~` in sub-patches). The probes of the host-parameter interface itself are cases/hvparam.mk's; a probe here
# that takes host events (its `.events` file) receives them through `@hv_param` / `@hv_event` receives, and a row of
# such a patch also checks its descriptor (`param-info`). Every
# row's trace is line-exact and its audio exact, and each also runs on wasm32 and thumbv7em (the derived rows). The
# speed patches render as long as hvcc's own speed runs did in the paramvec leg (their .frames markers: 312064 frames
# for test-00 / test-01, 96000 for the others). Their `random` and `noise~` boxes take the seeds pdlang's hvcc mode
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
# into `delread~`, also in a sub-patch); p73e (a root-graph queue counter into an abstraction's `sig~`). Each had a
# hand-written trace over the blocks its event list processed (32 to 312064 frames, in host calls of 16 to 512), which
# its golden's trace equals line for line over those frames but where its `random` draws depend on the seed (p63a); a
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

hvctl-test-01-fire-hvcc: golden/hvcc/hvctl-test-01-fire.out
	exact $@ $^
	trace $@ $^

hvctl-test-03-fire-hvcc: golden/hvcc/hvctl-test-03-fire.out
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

hvctl-test-00-fire-hvcc: golden/hvcc/hvctl-test-00-fire.out
	exact $@ $^
	trace $@ $^

hvctl-test-10-obj-add-hvcc: golden/hvcc/hvctl-test-10-obj-add.out
	exact $@ $^
	trace $@ $^

hvctl-test-11-obj-bp-hvcc: golden/hvcc/hvctl-test-11-obj-bp.out
	exact $@ $^
	trace $@ $^

hvctl-test-12-obj-mul-hvcc: golden/hvcc/hvctl-test-12-obj-mul.out
	exact $@ $^
	trace $@ $^

hvctl-test-13-obj-noise-hvcc: golden/hvcc/hvctl-test-13-obj-noise.out
	exact $@ $^
	trace $@ $^

hvctl-test-14-obj-osc-hvcc: golden/hvcc/hvctl-test-14-obj-osc.out
	exact $@ $^
	trace $@ $^

hvctl-test-15-obj-lop-hvcc: golden/hvcc/hvctl-test-15-obj-lop.out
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
hvctl-p67a_phasor_freq_midblock-hvcc: golden/hvcc/hvctl-p67a_phasor_freq_midblock.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p67b_tgl_on_queue-hvcc: golden/hvcc/hvctl-p67b_tgl_on_queue.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p67c_chronos_rate-hvcc: golden/hvcc/hvctl-p67c_chronos_rate.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p67d_two_updates_one_instant-hvcc: golden/hvcc/hvctl-p67d_two_updates_one_instant.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p67e_snapshot_stamp_value-hvcc: golden/hvcc/hvctl-p67e_snapshot_stamp_value.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p67f_snapshot_into_phasor-hvcc: golden/hvcc/hvctl-p67f_snapshot_into_phasor.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p67g_two_snapshots_b_first-hvcc: golden/hvcc/hvctl-p67g_two_snapshots_b_first.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p67h_two_snapshots_a_first-hvcc: golden/hvcc/hvctl-p67h_two_snapshots_a_first.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-r59_02_param_to_phasor-hvcc: golden/hvcc/hvctl-r59_02_param_to_phasor.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-r59_05_param_snapshot-hvcc: golden/hvcc/hvctl-r59_05_param_snapshot.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-j67a_tgl_float_then_bangs-hvcc: golden/hvcc/hvctl-j67a_tgl_float_then_bangs.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-j67b_snapshot_bang_phasor750-hvcc: golden/hvcc/hvctl-j67b_snapshot_bang_phasor750.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

# lop~ / hip~ cutoffs and osc~ phase on the run-time queue: p68a-f, r60_01, j68a, j68b.
hvctl-p68a_lop_cutoff_midblock-hvcc: golden/hvcc/hvctl-p68a_lop_cutoff_midblock.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p68b_hip_cutoff_clamp-hvcc: golden/hvcc/hvctl-p68b_hip_cutoff_clamp.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p68c_osc_phase_sigfreq-hvcc: golden/hvcc/hvctl-p68c_osc_phase_sigfreq.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p68d_osc_phase_krate-hvcc: golden/hvcc/hvctl-p68d_osc_phase_krate.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p68e_lop_hip_one_param-hvcc: golden/hvcc/hvctl-p68e_lop_hip_one_param.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p68f_unfed_tgl_inert-hvcc: golden/hvcc/hvctl-p68f_unfed_tgl_inert.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-r60_01_metro_to_osc_phase-hvcc: golden/hvcc/hvctl-r60_01_metro_to_osc_phase.out
	exact $@ $^
	trace $@ $^

hvctl-j68a_hip_cutoff_clip0_twice-hvcc: golden/hvcc/hvctl-j68a_hip_cutoff_clip0_twice.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-j68b_krate_osc_phase_resets-hvcc: golden/hvcc/hvctl-j68b_krate_osc_phase_resets.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

# vcf~ with run-time and static q, vd~ with an extra argument: p69a-d, j69a.
hvctl-p69a_vcf_static_q_moving_f-hvcc: golden/hvcc/hvctl-p69a_vcf_static_q_moving_f.out
	exact $@ $^
	trace $@ $^

hvctl-p69b_vcf_runtime_q_param-hvcc: golden/hvcc/hvctl-p69b_vcf_runtime_q_param.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p69c_vcf_two_pole_series-hvcc: golden/hvcc/hvctl-p69c_vcf_two_pole_series.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p69d_vd_extra_arg_ignored-hvcc: golden/hvcc/hvctl-p69d_vd_extra_arg_ignored.out
	exact $@ $^
	trace $@ $^

hvctl-j69a_vcf_negative_q_passthrough-hvcc: golden/hvcc/hvctl-j69a_vcf_negative_q_passthrough.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

# snapshot~ outlet order in sub-patches, phasor~ and vcf~ fed from the queue: p70a-f, j70a, j70b.
hvctl-p70a_two_snaps_sub_outlet_order-hvcc: golden/hvcc/hvctl-p70a_two_snaps_sub_outlet_order.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p70b_nested_subs_outlet_order-hvcc: golden/hvcc/hvctl-p70b_nested_subs_outlet_order.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p70c_unconnected_outlet_leaf-hvcc: golden/hvcc/hvctl-p70c_unconnected_outlet_leaf.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p70d_j69b_vcf_q_from_delay-hvcc: golden/hvcc/hvctl-p70d_j69b_vcf_q_from_delay.out
	exact $@ $^
	trace $@ $^

hvctl-p70e_phasor_signal_freq_queue-hvcc: golden/hvcc/hvctl-p70e_phasor_signal_freq_queue.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvctl-p70f_vcf_q_from_loadbang_msg-hvcc: golden/hvcc/hvctl-p70f_vcf_q_from_loadbang_msg.out
	exact $@ $^
	trace $@ $^

hvctl-j70a_three_snaps_outlet_order-hvcc: golden/hvcc/hvctl-j70a_three_snaps_outlet_order.out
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
