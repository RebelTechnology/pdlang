# pdlang's own hvcc-mode control probes vs mainline hvcc's own C (the hvcc goldens, golden/hvcc/; tests/README.md):
# print traces of message ordering, arithmetic, lists, timed objects (`delay`, `pipe`, `timer`, `metro`, control
# `line`), tables, GUI value objects, host-less receives, signal-to-control objects and `$`-arguments. Each patch is a
# verbatim copy of a probe under harness/testdata/ that other gates and unit tests still read, or moved here when none
# did; the abstractions a probe loads keep their names (the patches name them). Every row's trace is line-exact and
# its audio exact, each also on wasm32 and thumbv7em (the derived rows). Each probe had a hand-written trace beside it
# covering its first 1024 frames (2 to 11 x 1024 for the `list store` sends, snapshots and symbol-stopped timers that
# print in a later block); each golden's trace equals it over those frames, and the golden renders FRAMES frames,
# but for p52c and p52e: hvcc stamps their `list store` sends with the start of the host call that makes them, and
# the hand traces' host called hvcc with 1024 frames, the suite's with 64 (hvcc's C at 1024-frame calls gives the
# hand traces line for line; pdlang matches hvcc at both sizes).
# The rows whose print continues past FRAMES (free-running metros, makenote and pipe chains) render 1000 x 1024 frames
# (their -f1024000 goldens), hvcc's `test-line` and `test-makenote` 200 and 100 x 1024: capacity and drift over a long
# render. `-sr44100` copies render at 44.1 kHz (their -sr44100 goldens), for orders that move with the rate. The
# `ctlprobe-test-*` patches and `ctlprobe-variable_args` are copies of hvcc's own patches of tests/patches/ctlvec/ at
# those lengths, `variable_args.pd` as a top-level patch with no arguments.

# Floats, symbols and `$` in messages; outlet order; width of a dac~.
ctlprobe-p1_g_floats-hvcc: golden/hvcc/ctlprobe-p1_g_floats.out
	exact $@ $^
	trace $@ $^

ctlprobe-p2_symbols_dollar-hvcc: golden/hvcc/ctlprobe-p2_symbols_dollar.out
	exact $@ $^
	trace $@ $^

ctlprobe-p3_order_width_dac-hvcc: golden/hvcc/ctlprobe-p3_order_width_dac.out
	exact $@ $^
	trace $@ $^

ctlprobe-j1_g_lists_nested-hvcc: golden/hvcc/ctlprobe-j1_g_lists_nested.out
	exact $@ $^
	trace $@ $^

ctlprobe-j2_multi_label_tfab-hvcc: golden/hvcc/ctlprobe-j2_multi_label_tfab.out
	exact $@ $^
	trace $@ $^

# Fan-out order and binary operators' hot and cold inlets.
ctlprobe-f1_fanout_msgs-hvcc: golden/hvcc/ctlprobe-f1_fanout_msgs.out
	exact $@ $^
	trace $@ $^

ctlprobe-f2_fanout_hot_cold-hvcc: golden/hvcc/ctlprobe-f2_fanout_hot_cold.out
	exact $@ $^
	trace $@ $^

ctlprobe-f3_binop_semantics-hvcc: golden/hvcc/ctlprobe-f3_binop_semantics.out
	exact $@ $^
	trace $@ $^

ctlprobe-f4_fanout_div_abs-hvcc: golden/hvcc/ctlprobe-f4_fanout_div_abs.out
	exact $@ $^
	trace $@ $^

ctlprobe-j5_fanout_nested_tfeedback-hvcc: golden/hvcc/ctlprobe-j5_fanout_nested_tfeedback.out
	exact $@ $^
	trace $@ $^

ctlprobe-j6_list_cold_k_div_trunc-hvcc: golden/hvcc/ctlprobe-j6_list_cold_k_div_trunc.out
	exact $@ $^
	trace $@ $^

# Messages with `,` and `;`, the send / receive bus, sub-patch depth.
ctlprobe-c1_bus_recv_order-hvcc: golden/hvcc/ctlprobe-c1_bus_recv_order.out
	exact $@ $^
	trace $@ $^

ctlprobe-c2_remote_after_fanout_dollar_cold-hvcc: golden/hvcc/ctlprobe-c2_remote_after_fanout_dollar_cold.out
	exact $@ $^
	trace $@ $^

ctlprobe-c3_subpatch_depth_xsort-hvcc: golden/hvcc/ctlprobe-c3_subpatch_depth_xsort.out
	exact $@ $^
	trace $@ $^

ctlprobe-c4_comma_dollar_parts_bus_sym-hvcc: golden/hvcc/ctlprobe-c4_comma_dollar_parts_bus_sym.out
	exact $@ $^
	trace $@ $^

ctlprobe-c5_leading_semi_empty_remote-hvcc: golden/hvcc/ctlprobe-c5_leading_semi_empty_remote.out
	exact $@ $^
	trace $@ $^

ctlprobe-j7_leading_semi_local_bus-hvcc: golden/hvcc/ctlprobe-j7_leading_semi_local_bus.out
	exact $@ $^
	trace $@ $^

ctlprobe-j8_remote_parts_after_siblings-hvcc: golden/hvcc/ctlprobe-j8_remote_parts_after_siblings.out
	exact $@ $^
	trace $@ $^

# Binary and unary operators, `bang`, number boxes.
ctlprobe-g1_intcast_mod_shift_bits-hvcc: golden/hvcc/ctlprobe-g1_intcast_mod_shift_bits.out
	exact $@ $^
	trace $@ $^

ctlprobe-g2_pow_defaults_logic-hvcc: golden/hvcc/ctlprobe-g2_pow_defaults_logic.out
	exact $@ $^
	trace $@ $^

ctlprobe-g3_unop_edges_lists-hvcc: golden/hvcc/ctlprobe-g3_unop_edges_lists.out
	exact $@ $^
	trace $@ $^

ctlprobe-g4_cmp_cold_hot_bang_number-hvcc: golden/hvcc/ctlprobe-g4_cmp_cold_hot_bang_number.out
	exact $@ $^
	trace $@ $^

ctlprobe-j9_binop_unop_mix-hvcc: golden/hvcc/ctlprobe-j9_binop_unop_mix.out
	exact $@ $^
	trace $@ $^

# Value, routing and conversion objects.
ctlprobe-v1_f_i_cold_hot_lists-hvcc: golden/hvcc/ctlprobe-v1_f_i_cold_hot_lists.out
	exact $@ $^
	trace $@ $^

ctlprobe-v2_change_moses_spigot_edges-hvcc: golden/hvcc/ctlprobe-v2_change_moses_spigot_edges.out
	exact $@ $^
	trace $@ $^

ctlprobe-v3_sel_route_pack_unpack_mixed-hvcc: golden/hvcc/ctlprobe-v3_sel_route_pack_unpack_mixed.out
	exact $@ $^
	trace $@ $^

ctlprobe-v4_swap_clip_conversions-hvcc: golden/hvcc/ctlprobe-v4_swap_clip_conversions.out
	exact $@ $^
	trace $@ $^

ctlprobe-j10_value_route_mix-hvcc: golden/hvcc/ctlprobe-j10_value_route_mix.out
	exact $@ $^
	trace $@ $^

# The list family, `pack s`, `until`.
ctlprobe-l1_append_prepend_mixed_empty-hvcc: golden/hvcc/ctlprobe-l1_append_prepend_mixed_empty.out
	exact $@ $^
	trace $@ $^

ctlprobe-l2_split_at_below_above-hvcc: golden/hvcc/ctlprobe-l2_split_at_below_above.out
	exact $@ $^
	trace $@ $^

ctlprobe-l3_trim_float_vs_symbol_length-hvcc: golden/hvcc/ctlprobe-l3_trim_float_vs_symbol_length.out
	exact $@ $^
	trace $@ $^

ctlprobe-l5_store_ranges_literal_symbols-hvcc: golden/hvcc/ctlprobe-l5_store_ranges_literal_symbols.out
	exact $@ $^
	trace $@ $^

ctlprobe-l6_until_count_error_pack_symbols-hvcc: golden/hvcc/ctlprobe-l6_until_count_error_pack_symbols.out
	exact $@ $^
	trace $@ $^

ctlprobe-j11_list_prepend_length_trim_store-hvcc: golden/hvcc/ctlprobe-j11_list_prepend_length_trim_store.out
	exact $@ $^
	trace $@ $^

# Timed objects on the static schedule: `delay`, `pipe`, `timer`; the c6 order depends on the sample rate.
ctlprobe-t1_del_same_sample_fifo-hvcc: golden/hvcc/ctlprobe-t1_del_same_sample_fifo.out
	exact $@ $^
	trace $@ $^

ctlprobe-t3_pipe_pending_flush_slots-hvcc: golden/hvcc/ctlprobe-t3_pipe_pending_flush_slots.out
	exact $@ $^
	trace $@ $^

# Loadbang order: a sub-patch's loadbang fires before its parent's, the parent's in box order.
ctlprobe-t4_loadbang_subpatch_depth-hvcc: golden/hvcc/ctlprobe-t4_loadbang_subpatch_depth.out
	exact $@ $^
	trace $@ $^

ctlprobe-c1_del_retrigger_rightinlet-hvcc: golden/hvcc/ctlprobe-c1_del_retrigger_rightinlet.out
	exact $@ $^
	trace $@ $^

ctlprobe-c2_pipe_clear_between-hvcc: golden/hvcc/ctlprobe-c2_pipe_clear_between.out
	exact $@ $^
	trace $@ $^

ctlprobe-c3_timer_two_dels_restart-hvcc: golden/hvcc/ctlprobe-c3_timer_two_dels_restart.out
	exact $@ $^
	trace $@ $^

ctlprobe-c4_value_objects_in_del_dispatch-hvcc: golden/hvcc/ctlprobe-c4_value_objects_in_del_dispatch.out
	exact $@ $^
	trace $@ $^

ctlprobe-c5_horizon_edge-hvcc: golden/hvcc/ctlprobe-c5_horizon_edge.out
	exact $@ $^
	trace $@ $^

ctlprobe-c6_sr_dependent_order-hvcc: golden/hvcc/ctlprobe-c6_sr_dependent_order.out
	exact $@ $^
	trace $@ $^

ctlprobe-c6_sr_dependent_order_sr44100-hvcc: golden/hvcc-sr44100/ctlprobe-c6_sr_dependent_order_sr44100.out
	exact $@ $^
	trace $@ $^

ctlprobe-c7_comma_msg_in_del_dispatch-hvcc: golden/hvcc/ctlprobe-c7_comma_msg_in_del_dispatch.out
	exact $@ $^
	trace $@ $^

ctlprobe-j13_del_float_left_pipe_list_timer-hvcc: golden/hvcc/ctlprobe-j13_del_float_left_pipe_list_timer.out
	exact $@ $^
	trace $@ $^

ctlprobe-j14_pipe_flush_slot_order_timer-hvcc: golden/hvcc/ctlprobe-j14_pipe_flush_slot_order_timer.out
	exact $@ $^
	trace $@ $^

# Sends, operators, number boxes, prints, value and list objects fed from a `delay`.
ctlprobe-ctl41_e03_send_from_del-hvcc: golden/hvcc/ctlprobe-ctl41_e03_send_from_del.out
	exact $@ $^
	trace $@ $^

ctlprobe-ctl42_e01_unop_from_del-hvcc: golden/hvcc/ctlprobe-ctl42_e01_unop_from_del.out
	exact $@ $^
	trace $@ $^

ctlprobe-ctl42_e09_number_obj_from_del-hvcc: golden/hvcc/ctlprobe-ctl42_e09_number_obj_from_del.out
	exact $@ $^
	trace $@ $^

ctlprobe-herr39_e01_print_after_del-hvcc: golden/hvcc/ctlprobe-herr39_e01_print_after_del.out
	exact $@ $^
	trace $@ $^

ctlprobe-herr39_e05_print_retrigger_del-hvcc: golden/hvcc/ctlprobe-herr39_e05_print_retrigger_del.out
	exact $@ $^
	trace $@ $^

ctlprobe-herr43_e01_value_from_del-hvcc: golden/hvcc/ctlprobe-herr43_e01_value_from_del.out
	exact $@ $^
	trace $@ $^

ctlprobe-herr44_e01_list_from_del-hvcc: golden/hvcc/ctlprobe-herr44_e01_list_from_del.out
	exact $@ $^
	trace $@ $^

# The run-time control queue: `metro`, control `line`, metro-fed `pipe` / `timer` / `delay`.
ctlprobe-q1_metro_period_inlet_change-hvcc: golden/hvcc/ctlprobe-q1_metro_period_inlet_change.out
	exact $@ $^
	trace $@ $^

ctlprobe-q1_metro_period_inlet_change_sr44100-hvcc: golden/hvcc-sr44100/ctlprobe-q1_metro_period_inlet_change_sr44100.out
	exact $@ $^
	trace $@ $^

ctlprobe-q2_metro_stop_restart_by_dels-hvcc: golden/hvcc/ctlprobe-q2_metro_stop_restart_by_dels.out
	exact $@ $^
	trace $@ $^

ctlprobe-q4_line_ramp_stopped_on_tick-hvcc: golden/hvcc/ctlprobe-q4_line_ramp_stopped_on_tick.out
	exact $@ $^
	trace $@ $^

ctlprobe-ctl45_r01_metro_print-hvcc: golden/hvcc/ctlprobe-ctl45_r01_metro_print.out
	exact $@ $^
	trace $@ $^

ctlprobe-ctl45_r02_control_line-hvcc: golden/hvcc/ctlprobe-ctl45_r02_control_line.out
	exact $@ $^
	trace $@ $^

ctlprobe-ctl45_r03_self_rearming_del-hvcc: golden/hvcc/ctlprobe-ctl45_r03_self_rearming_del.out
	exact $@ $^
	trace $@ $^

ctlprobe-ctl45_r05_flush_reenters_pipe-hvcc: golden/hvcc/ctlprobe-ctl45_r05_flush_reenters_pipe.out
	exact $@ $^
	trace $@ $^

ctlprobe-p48a_metro_fed_pipe_shorter-hvcc: golden/hvcc/ctlprobe-p48a_metro_fed_pipe_shorter.out
	exact $@ $^
	trace $@ $^

ctlprobe-p48c_print_label_escaped_space-hvcc: golden/hvcc/ctlprobe-p48c_print_label_escaped_space.out
	exact $@ $^
	trace $@ $^

# The long renders, 1000 x 1024 frames (200 and 100 x 1024 for hvcc's test-line and test-makenote).
ctlprobe-test-metro-hvcc: golden/hvcc-f1024000/ctlprobe-test-metro.out
	exact $@ $^
	trace $@ $^

ctlprobe-test-line-hvcc: golden/hvcc-f204800/ctlprobe-test-line.out
	exact $@ $^
	trace $@ $^

ctlprobe-test-makenote-hvcc: golden/hvcc-f102400/ctlprobe-test-makenote.out
	exact $@ $^
	trace $@ $^

ctlprobe-t2_metro_stopped_by_del_timer-hvcc: golden/hvcc-f1024000/ctlprobe-t2_metro_stopped_by_del_timer.out
	exact $@ $^
	trace $@ $^

ctlprobe-j12_metro_stop_pipe_del_trunc-hvcc: golden/hvcc-f1024000/ctlprobe-j12_metro_stop_pipe_del_trunc.out
	exact $@ $^
	trace $@ $^

ctlprobe-q5_free_metros_counter_line-hvcc: golden/hvcc-f1024000/ctlprobe-q5_free_metros_counter_line.out
	exact $@ $^
	trace $@ $^

ctlprobe-j15_metro_float_start_stop0_period_tie-hvcc: golden/hvcc-f1024000/ctlprobe-j15_metro_float_start_stop0_period_tie.out
	exact $@ $^
	trace $@ $^

ctlprobe-j16_line_retarget_set_ramp_nogolden-hvcc: golden/hvcc-f1024000/ctlprobe-j16_line_retarget_set_ramp_nogolden.out
	exact $@ $^
	trace $@ $^

ctlprobe-p47c_makenote_overlap_durations-hvcc: golden/hvcc-f1024000/ctlprobe-p47c_makenote_overlap_durations.out
	exact $@ $^
	trace $@ $^

ctlprobe-j18_makenote_vel0_dur_change_stripnote-hvcc: golden/hvcc-f1024000/ctlprobe-j18_makenote_vel0_dur_change_stripnote.out
	exact $@ $^
	trace $@ $^

ctlprobe-q3_metro_pipe_timer-hvcc: golden/hvcc-f1024000/ctlprobe-q3_metro_pipe_timer.out
	exact $@ $^
	trace $@ $^

ctlprobe-q46_r02_metro_fed_pipe-hvcc: golden/hvcc-f1024000/ctlprobe-q46_r02_metro_fed_pipe.out
	exact $@ $^
	trace $@ $^

ctlprobe-p48b_metro_fed_timer_pipe-hvcc: golden/hvcc-f1024000/ctlprobe-p48b_metro_fed_timer_pipe.out
	exact $@ $^
	trace $@ $^

ctlprobe-p48d_metro_fed_pipe_ties-hvcc: golden/hvcc-f1024000/ctlprobe-p48d_metro_fed_pipe_ties.out
	exact $@ $^
	trace $@ $^

ctlprobe-j19_metro_two_pipes_escaped_label-hvcc: golden/hvcc-f1024000/ctlprobe-j19_metro_two_pipes_escaped_label.out
	exact $@ $^
	trace $@ $^

# `stripnote`, `random`, `makenote`, `tgl`; `declare` and `f` ordinals.
ctlprobe-p47a_stripnote_offs_lists-hvcc: golden/hvcc/ctlprobe-p47a_stripnote_offs_lists.out
	exact $@ $^
	trace $@ $^

ctlprobe-p47b_random_seeds-hvcc: golden/hvcc/ctlprobe-p47b_random_seeds.out
	exact $@ $^
	trace $@ $^

ctlprobe-p47d_tgl_bang_float_list-hvcc: golden/hvcc/ctlprobe-p47d_tgl_bang_float_list.out
	exact $@ $^
	trace $@ $^

ctlprobe-j17b_declare_f_ordinals-hvcc: golden/hvcc/ctlprobe-j17b_declare_f_ordinals.out
	exact $@ $^
	trace $@ $^

ctlprobe-j17_declare_f_ordinals_escaped_space-hvcc: golden/hvcc/ctlprobe-j17_declare_f_ordinals_escaped_space.out
	exact $@ $^
	trace $@ $^

# Print labels hvcc prints its own way (a space, two spaces, a backslash, a leading space): no hand-written trace.
ctlprobe-l1_space-hvcc: golden/hvcc/ctlprobe-l1_space.out
	exact $@ $^
	trace $@ $^

ctlprobe-l2_two_spaces-hvcc: golden/hvcc/ctlprobe-l2_two_spaces.out
	exact $@ $^
	trace $@ $^

ctlprobe-l4_backslash-hvcc: golden/hvcc/ctlprobe-l4_backslash.out
	exact $@ $^
	trace $@ $^

ctlprobe-l8_lead_space-hvcc: golden/hvcc/ctlprobe-l8_lead_space.out
	exact $@ $^
	trace $@ $^

# User abstractions: loadbang order through three depths, symbol `$1`, `$0` in print labels.
ctlprobe-q49a_loadbang_three_depths-hvcc: golden/hvcc/ctlprobe-q49a_loadbang_three_depths.out
	exact $@ $^
	trace $@ $^

ctlprobe-q49b_symbol_dollar1_two_instances-hvcc: golden/hvcc/ctlprobe-q49b_symbol_dollar1_two_instances.out
	exact $@ $^
	trace $@ $^

ctlprobe-q49c_dollar0_print_labels-hvcc: golden/hvcc/ctlprobe-q49c_dollar0_print_labels.out
	exact $@ $^
	trace $@ $^

ctlprobe-e04c49_print_label_dollar0-hvcc: golden/hvcc/ctlprobe-e04c49_print_label_dollar0.out
	exact $@ $^
	trace $@ $^

ctlprobe-j21_two_instances_one_depth_loadbang-hvcc: golden/hvcc/ctlprobe-j21_two_instances_one_depth_loadbang.out
	exact $@ $^
	trace $@ $^

ctlprobe-j22_dollar1_symbol_label_two_instances-hvcc: golden/hvcc/ctlprobe-j22_dollar1_symbol_label_two_instances.out
	exact $@ $^
	trace $@ $^

# Control tables: reads and writes at the edges, `set`, `$0` tables, timed writes; hvcc's variable_args.pd alone.
ctlprobe-p50a_read_edges-hvcc: golden/hvcc/ctlprobe-p50a_read_edges.out
	exact $@ $^
	trace $@ $^

ctlprobe-p50b_write_edges_set-hvcc: golden/hvcc/ctlprobe-p50b_write_edges_set.out
	exact $@ $^
	trace $@ $^

ctlprobe-p50c_dollar0_two_instances-hvcc: golden/hvcc/ctlprobe-p50c_dollar0_two_instances.out
	exact $@ $^
	trace $@ $^

ctlprobe-p50d_tabread_set_clamp-hvcc: golden/hvcc/ctlprobe-p50d_tabread_set_clamp.out
	exact $@ $^
	trace $@ $^

ctlprobe-p50e_timed_write_read-hvcc: golden/hvcc/ctlprobe-p50e_timed_write_read.out
	exact $@ $^
	trace $@ $^

ctlprobe-variable_args-hvcc: golden/hvcc/ctlprobe-variable_args.out
	exact $@ $^
	trace $@ $^

ctlprobe-j24_public_table_two_writers-hvcc: golden/hvcc/ctlprobe-j24_public_table_two_writers.out
	exact $@ $^
	trace $@ $^

ctlprobe-j23_array_finalize_sizes-hvcc: golden/hvcc/ctlprobe-j23_array_finalize_sizes.out
	exact $@ $^
	trace $@ $^

# GUI value objects.
ctlprobe-g51a_floatatom_send_recv-hvcc: golden/hvcc/ctlprobe-g51a_floatatom_send_recv.out
	exact $@ $^
	trace $@ $^

ctlprobe-g51b_iem_out_of_range_tgl-hvcc: golden/hvcc/ctlprobe-g51b_iem_out_of_range_tgl.out
	exact $@ $^
	trace $@ $^

ctlprobe-g51c_gui_dollar0_abstraction-hvcc: golden/hvcc/ctlprobe-g51c_gui_dollar0_abstraction.out
	exact $@ $^
	trace $@ $^

ctlprobe-g51d_b59_root_arrays-hvcc: golden/hvcc/ctlprobe-g51d_b59_root_arrays.out
	exact $@ $^
	trace $@ $^

ctlprobe-g51e_gui_send_receive_no_host_r-hvcc: golden/hvcc/ctlprobe-g51e_gui_send_receive_no_host_r.out
	exact $@ $^
	trace $@ $^

ctlprobe-j25_gui_subcanvas_floatatom_init-hvcc: golden/hvcc/ctlprobe-j25_gui_subcanvas_floatatom_init.out
	exact $@ $^
	trace $@ $^

ctlprobe-j26_nbx_bang_tgl_zero-hvcc: golden/hvcc/ctlprobe-j26_nbx_bang_tgl_zero.out
	exact $@ $^
	trace $@ $^

# Host-less receives; `list store` sends, which print at the start of the next block.
ctlprobe-p52a_hostless_r_beside_bus-hvcc: golden/hvcc/ctlprobe-p52a_hostless_r_beside_bus.out
	exact $@ $^
	trace $@ $^

ctlprobe-p52b_gui_recv_no_sender-hvcc: golden/hvcc/ctlprobe-p52b_gui_recv_no_sender.out
	exact $@ $^
	trace $@ $^

ctlprobe-p52c_list_store_send_next_block-hvcc: golden/hvcc/ctlprobe-p52c_list_store_send_next_block.out
	exact $@ $^
	trace $@ $^

ctlprobe-p52d_list_store_send_symbol_hash_two_r-hvcc: golden/hvcc/ctlprobe-p52d_list_store_send_symbol_hash_two_r.out
	exact $@ $^
	trace $@ $^

ctlprobe-p52e_list_store2_numeric-hvcc: golden/hvcc/ctlprobe-p52e_list_store2_numeric.out
	exact $@ $^
	trace $@ $^

ctlprobe-r51_04_gui_recv_host_input-hvcc: golden/hvcc/ctlprobe-r51_04_gui_recv_host_input.out
	exact $@ $^
	trace $@ $^

ctlprobe-e02_print_host_r-hvcc: golden/hvcc/ctlprobe-e02_print_host_r.out
	exact $@ $^
	trace $@ $^

ctlprobe-e05_list_store_send-hvcc: golden/hvcc/ctlprobe-e05_list_store_send.out
	exact $@ $^
	trace $@ $^

ctlprobe-j27b_list_store_send_plus_inpatch_s_outlet-hvcc: golden/hvcc/ctlprobe-j27b_list_store_send_plus_inpatch_s_outlet.out
	exact $@ $^
	trace $@ $^

ctlprobe-j28_hostless_dollar0_in_two_instances-hvcc: golden/hvcc/ctlprobe-j28_hostless_dollar0_in_two_instances.out
	exact $@ $^
	trace $@ $^

# Signal to control: `snapshot~`, `threshold~`, a sub-patch's `inlet~`.
ctlprobe-p53a_snapshot_phasor_times-hvcc: golden/hvcc/ctlprobe-p53a_snapshot_phasor_times.out
	exact $@ $^
	trace $@ $^

ctlprobe-p53b_threshold_phasor_debounce-hvcc: golden/hvcc/ctlprobe-p53b_threshold_phasor_debounce.out
	exact $@ $^
	trace $@ $^

ctlprobe-p53c_threshold_state_set_noop-hvcc: golden/hvcc/ctlprobe-p53c_threshold_state_set_noop.out
	exact $@ $^
	trace $@ $^

ctlprobe-p53d_subpatch_inlet_phasor-hvcc: golden/hvcc/ctlprobe-p53d_subpatch_inlet_phasor.out
	exact $@ $^
	trace $@ $^

ctlprobe-j29_snapshot_phasor440_blocks-hvcc: golden/hvcc/ctlprobe-j29_snapshot_phasor440_blocks.out
	exact $@ $^
	trace $@ $^

ctlprobe-j30b_threshold_snapshot_four_dels-hvcc: golden/hvcc/ctlprobe-j30b_threshold_snapshot_four_dels.out
	exact $@ $^
	trace $@ $^

ctlprobe-j31_snapshot_sig_same_instant_float_msg-hvcc: golden/hvcc/ctlprobe-j31_snapshot_sig_same_instant_float_msg.out
	exact $@ $^
	trace $@ $^

# `symbol stop` into `delay` and `metro`, `sel` of a symbol.
ctlprobe-p71a_del_symstop_same_instant-hvcc: golden/hvcc/ctlprobe-p71a_del_symstop_same_instant.out
	exact $@ $^
	trace $@ $^

ctlprobe-p71b_del_symdog_sym7_retrigger-hvcc: golden/hvcc/ctlprobe-p71b_del_symdog_sym7_retrigger.out
	exact $@ $^
	trace $@ $^

ctlprobe-p71c_metro_symstop-hvcc: golden/hvcc/ctlprobe-p71c_metro_symstop.out
	exact $@ $^
	trace $@ $^

ctlprobe-p71e_sel_symbol_prefix-hvcc: golden/hvcc/ctlprobe-p71e_sel_symbol_prefix.out
	exact $@ $^
	trace $@ $^

ctlprobe-j71a_del_comma_symstop_order-hvcc: golden/hvcc/ctlprobe-j71a_del_comma_symstop_order.out
	exact $@ $^
	trace $@ $^

ctlprobe-j71b_metro_fed_del_symstop-hvcc: golden/hvcc/ctlprobe-j71b_metro_fed_del_symstop.out
	exact $@ $^
	trace $@ $^

# `t s` into print, a symbol into pack's left inlet.
ctlprobe-p72d_trigger_s_casts-hvcc: golden/hvcc/ctlprobe-p72d_trigger_s_casts.out
	exact $@ $^
	trace $@ $^

ctlprobe-p72e_trigger_mixed_s_symbol-hvcc: golden/hvcc/ctlprobe-p72e_trigger_mixed_s_symbol.out
	exact $@ $^
	trace $@ $^

ctlprobe-p72f_pack_symbol_left-hvcc: golden/hvcc/ctlprobe-p72f_pack_symbol_left.out
	exact $@ $^
	trace $@ $^

ctlprobe-p72g_timed_trigger_s_pack-hvcc: golden/hvcc/ctlprobe-p72g_timed_trigger_s_pack.out
	exact $@ $^
	trace $@ $^

ctlprobe-j72a_del_trigger_s_f_b-hvcc: golden/hvcc/ctlprobe-j72a_del_trigger_s_f_b.out
	exact $@ $^
	trace $@ $^

ctlprobe-j72b_pack_symbol_then_right_then_bang-hvcc: golden/hvcc/ctlprobe-j72b_pack_symbol_then_right_then_bang.out
	exact $@ $^
	trace $@ $^

# Root `#X array` graphs, read-only `tabread` on the queue, a fractional / negative index.
ctlprobe-p73a_root_graph_static_read-hvcc: golden/hvcc/ctlprobe-p73a_root_graph_static_read.out
	exact $@ $^
	trace $@ $^

ctlprobe-p73b_root_graph_queue_counter-hvcc: golden/hvcc/ctlprobe-p73b_root_graph_queue_counter.out
	exact $@ $^
	trace $@ $^

ctlprobe-p73c_two_arrays_one_graph_flag0-hvcc: golden/hvcc/ctlprobe-p73c_two_arrays_one_graph_flag0.out
	exact $@ $^
	trace $@ $^

ctlprobe-j73a_queue_fractional_index-hvcc: golden/hvcc/ctlprobe-j73a_queue_fractional_index.out
	exact $@ $^
	trace $@ $^

ctlprobe-j73b_del_two_graphs_short_A-hvcc: golden/hvcc/ctlprobe-j73b_del_two_graphs_short_A.out
	exact $@ $^
	trace $@ $^

ctlprobe-e73a_array_graph_in_pd_sub-hvcc: golden/hvcc/ctlprobe-e73a_array_graph_in_pd_sub.out
	exact $@ $^
	trace $@ $^

# Shared run-time queue dispatch bodies: one receiver from two places, a re-entered body, a run-time parameter.
ctlprobe-p74a_two_dels_one_receiver_same_instant-hvcc: golden/hvcc/ctlprobe-p74a_two_dels_one_receiver_same_instant.out
	exact $@ $^
	trace $@ $^

ctlprobe-p74b_tbb_same_send_twice-hvcc: golden/hvcc/ctlprobe-p74b_tbb_same_send_twice.out
	exact $@ $^
	trace $@ $^

ctlprobe-p74c_del_metro_shared_body_rearm-hvcc: golden/hvcc/ctlprobe-p74c_del_metro_shared_body_rearm.out
	exact $@ $^
	trace $@ $^

ctlprobe-p74d_two_metros_one_receiver_same_instant-hvcc: golden/hvcc/ctlprobe-p74d_two_metros_one_receiver_same_instant.out
	exact $@ $^
	trace $@ $^

ctlprobe-j74a_shared_body_runtime_float_param-hvcc: golden/hvcc/ctlprobe-j74a_shared_body_runtime_float_param.out
	exact $@ $^
	trace $@ $^

ctlprobe-j74b_shared_body_branch_on_param-hvcc: golden/hvcc/ctlprobe-j74b_shared_body_branch_on_param.out
	exact $@ $^
	trace $@ $^

# A `spigot` pair, a run-time metro period, a `pipe` delay and a metro period from one value.
ctlprobe-p75a_metro_pipe_burst3_period_changed-hvcc: golden/hvcc/ctlprobe-p75a_metro_pipe_burst3_period_changed.out
	exact $@ $^
	trace $@ $^

ctlprobe-p75b_pair_gated_pipe-hvcc: golden/hvcc/ctlprobe-p75b_pair_gated_pipe.out
	exact $@ $^
	trace $@ $^

ctlprobe-p75c_runtime_tempo_pipe_metro-hvcc: golden/hvcc/ctlprobe-p75c_runtime_tempo_pipe_metro.out
	exact $@ $^
	trace $@ $^

ctlprobe-p75d_s48_r11_metro_period_changed-hvcc: golden/hvcc/ctlprobe-p75d_s48_r11_metro_period_changed.out
	exact $@ $^
	trace $@ $^

ctlprobe-j75b_pipe_three_quarter_period_two_per_tick-hvcc: golden/hvcc/ctlprobe-j75b_pipe_three_quarter_period_two_per_tick.out
	exact $@ $^
	trace $@ $^
