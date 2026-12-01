# pdlang's hvcc-mode run-time control probes without a host parameter, and hvcc's own speed patches, in hvcc mode vs
# mainline hvcc's own C (the hvcc goldens, golden/hvcc/; tests/README.md): the run-time queue's timed objects into
# prints and into the signal graph (`random`, `,` messages, `line~` ramps, `bp~`'s centre frequency, `env~`, `moses`),
# hvcc's tests/pd/speed patches test-00-fire, test-01-fire, test-03-fire and test-10..15-obj-* (verbatim), GOP and
# `$N` abstractions, and delay lines in signal sub-patches. The host-parameter probes are cases/hvparam.mk's. Every
# row's trace is line-exact and its audio exact, and each also runs on wasm32 and thumbv7em (the derived rows). The
# speed patches render as long as hvcc's own speed runs did in the paramvec leg (their .frames markers: 312064 frames
# for test-00 / test-01, 96000 for the others). Their `random` and `noise~` boxes take the seeds pdlang's hvcc mode
# gives them without seed options, which oracle/hvcc_gen.py writes into hvcc's C (hvcc draws fresh ones per build).
#
# The probes: p63a-d, j54 and the corpus rows herr35_*, herr39_e03, herr40_e01, ctl41_e07 (the run-time queue into
# prints, line~ and bp~); p64a-e, j56-j58 (env~ and moses on the queue); p65a-d, j59, j60, ctl42_e12 (GOP inlets and
# outlets, `$N` float and symbol arguments, one sub-canvas instanced twice, a number box with an extra argument);
# p66a-f, r62_04, j61-j63 (delwrite~ / delread~ / vd~ across signal sub-patches, two instances of one delay
# abstraction, feedback across a sub-patch). Each had a hand-written trace over the blocks its event list processed
# (64 to 312064 frames), which its golden's trace equals line for line over those frames but where its `random`
# draws depend on the seed (p63a); the audio spot goldens those probes carried are not carried: each golden's audio is
# hvcc's own render of the suite's input, which `exact` compares on every sample.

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
