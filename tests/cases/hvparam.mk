# pdlang's hvcc-mode host-parameter probes: extern receives and sends (`@hv_param`, `@hv_event`, `@owl`, `@raw`) fed
# by host messages (each probe's .events file: floats and bangs at a block start, or with the delay of hvcc's
# hv_sendMessageToReceiver), run-time control into the signal graph without a host parameter, `adc~` audio input and
# signal sub-patches, and OwlProgram's HeavyTest.pd, witch-template.pd (as witch-template_run) and template.pd, in hvcc
# mode vs mainline hvcc's own C (the hvcc goldens, golden/hvcc/; tests/README.md). Every row's trace is line-exact, its
# audio exact and its host-parameter descriptor hvcc's line for line (`param-info`: the module's, native and wasm32, and
# the front end's), and each also runs on wasm32 and thumbv7em (the derived rows). hvcc's speed patches and the
# run-time control probes with no host parameter that came after these (env~, GOP / `$N` abstractions, delay lines in
# signal sub-patches) are cases/hvctl.mk's. Every patch has a -sends golden,
# so each extern send is a trace line (`send 0x<hash>: <values>`) on both sides, and is -info. j44 and
# j44b have a WASM_GOLDEN argument: their osc~ (libm cosf) at frequencies a counter raises parts glibc from emscripten
# by an ulp, so their wasm32 rows are judged against hvcc's emcc build (tests/README.md, "Targets").
#
# The probes: p58a-f (two receivers in one instant, a del into an extern send before the in-patch receive, OWL's
# default quirk, a digit-led event name, HeavyTest's control part, unconnected externs), j42-j43 (a parameter beside a
# bus receive, a metro period from a parameter); p59a-e (a mid-block osc~ frequency, *~ with both inlets from
# parameters, a del into a signal, two updates in one sample, mtof into osc~), r58_01, r57_03, q46_r06, HeavyTest, j44b,
# j45 (parameters into the signal graph); p60a-e, q46_r05, j44, j46b, j47 (run-time control into signals: mod / div /
# unops / bitwise / atan2 at a metro's ticks, without an extern); p61a-e, witch-template_run, template, j48b, j49 (adc~
# input, a missing channel, an adc~ beside a parameter print); p62a-f, j48, j50-j52 (signal sub-patches: nested
# outlets, interleaved outlets, two instances, fan-in at an inlet and fan-out, a signal abstraction (sgain62.pd), x-rank
# of inlets / outlets, a three-deep pass-through, a sub-patch chain). Each had a hand-written trace over the blocks its
# event list processed (64 to 1200 frames), which its golden's trace equals line for line over those frames; the audio
# spot goldens those probes carried (values at a few samples, for their own input) are not carried: each golden's audio
# is hvcc's own render of the suite's input (tests/input.h), which `exact` compares on every sample.

# The arguments of this file's patches (tools/cases.py, tests/README.md "Arguments"), each written only where it
# deviates from the default.
WASM_GOLDEN.hvparam-j44_metro_counter_into_signal := 1
WASM_GOLDEN.hvparam-j44b_metro_counter_with_param := 1

# Host parameters: p58a-f, j42-j43.
hvparam-p58a_two_params_one_instant-hvcc: golden/hvcc-sends-info/hvparam-p58a_two_params_one_instant.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-p58b_del_to_param_send-hvcc: golden/hvcc-sends-info/hvparam-p58b_del_to_param_send.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-p58c_owl_default_quirk-hvcc: golden/hvcc-sends-info/hvparam-p58c_owl_default_quirk.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-p58d_digit_name_event_out-hvcc: golden/hvcc-sends-info/hvparam-p58d_digit_name_event_out.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-p58e_heavytest_ctl-hvcc: golden/hvcc-sends-info/hvparam-p58e_heavytest_ctl.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-p58f_unconnected_externs-hvcc: golden/hvcc-sends-info/hvparam-p58f_unconnected_externs.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-j42_param_plus_bus_receive-hvcc: golden/hvcc-sends-info/hvparam-j42_param_plus_bus_receive.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-j43_param_metro_period-hvcc: golden/hvcc-sends-info/hvparam-j43_param_metro_period.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

# Parameters into the signal graph: HeavyTest, p59a-e, r58_01, r57_03, q46_r06, j44b, j45.
hvparam-HeavyTest-hvcc: golden/hvcc-sends-info/hvparam-HeavyTest.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-p59a_osc_freq_midblock-hvcc: golden/hvcc-sends-info/hvparam-p59a_osc_freq_midblock.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-p59b_mul_both_inlets-hvcc: golden/hvcc-sends-info/hvparam-p59b_mul_both_inlets.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-p59c_del_into_sig-hvcc: golden/hvcc-sends-info/hvparam-p59c_del_into_sig.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-p59d_two_updates_one_sample-hvcc: golden/hvcc-sends-info/hvparam-p59d_two_updates_one_sample.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-p59e_param_mtof_osc-hvcc: golden/hvcc-sends-info/hvparam-p59e_param_mtof_osc.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-r58_01_param_to_signal-hvcc: golden/hvcc-sends-info/hvparam-r58_01_param_to_signal.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-r57_03_vanilla_mul_control_left-hvcc: golden/hvcc-sends-info/hvparam-r57_03_vanilla_mul_control_left.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-q46_r06_runtime_pow-hvcc: golden/hvcc-sends-info/hvparam-q46_r06_runtime_pow.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-j44b_metro_counter_with_param-hvcc: golden/hvcc-sends-info/hvparam-j44b_metro_counter_with_param.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-j45_param_sub_div_edges-hvcc: golden/hvcc-sends-info/hvparam-j45_param_sub_div_edges.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

# Run-time control into signals: p60a-e, q46_r05, j44, j46b, j47.
hvparam-p60a_metro_mod_seq_no_extern-hvcc: golden/hvcc-sends-info/hvparam-p60a_metro_mod_seq_no_extern.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-p60b_runtime_mod_div_negative-hvcc: golden/hvcc-sends-info/hvparam-p60b_runtime_mod_div_negative.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-p60c_runtime_unops_domain_edges-hvcc: golden/hvcc-sends-info/hvparam-p60c_runtime_unops_domain_edges.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-p60d_runtime_bitwise_logical_atan2-hvcc: golden/hvcc-sends-info/hvparam-p60d_runtime_bitwise_logical_atan2.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-p60e_witch_ramp_sin_into_sig-hvcc: golden/hvcc-sends-info/hvparam-p60e_witch_ramp_sin_into_sig.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-q46_r05_runtime_unop-hvcc: golden/hvcc-sends-info/hvparam-q46_r05_runtime_unop.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-j44_metro_counter_into_signal-hvcc: golden/hvcc-sends-info/hvparam-j44_metro_counter_into_signal.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-j46b_del_only_into_fc_var_noprint-hvcc: golden/hvcc-sends-info/hvparam-j46b_del_only_into_fc_var_noprint.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-j47_runtime_negk_wrap_pow-hvcc: golden/hvcc-sends-info/hvparam-j47_runtime_negk_wrap_pow.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

# Audio input: p61a, p61c-e, witch-template_run, template, j48b, j49.
hvparam-p61a_adc_passthrough-hvcc: golden/hvcc-sends-info/hvparam-p61a_adc_passthrough.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-p61c_adc_missing_channel-hvcc: golden/hvcc-sends-info/hvparam-p61c_adc_missing_channel.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-p61d_adc_param_print-hvcc: golden/hvcc-sends-info/hvparam-p61d_adc_param_print.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-p61e_adc_var_binop_noprint-hvcc: golden/hvcc-sends-info/hvparam-p61e_adc_var_binop_noprint.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-witch-template_run-hvcc: golden/hvcc-sends-info/hvparam-witch-template_run.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-template-hvcc: golden/hvcc-sends-info/hvparam-template.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-j48b_adc_swap_fanin_root-hvcc: golden/hvcc-sends-info/hvparam-j48b_adc_swap_fanin_root.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-j49_adc_sigmul_sub-hvcc: golden/hvcc-sends-info/hvparam-j49_adc_sigmul_sub.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

# Signal sub-patches: p62a, p62c-f, j48, j50-j52.
hvparam-p62a_nested_outlet-hvcc: golden/hvcc-sends-info/hvparam-p62a_nested_outlet.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-p62c_interleaved_outlets-hvcc: golden/hvcc-sends-info/hvparam-p62c_interleaved_outlets.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-p62d_two_instances-hvcc: golden/hvcc-sends-info/hvparam-p62d_two_instances.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-p62e_fanin_inlet_fanout-hvcc: golden/hvcc-sends-info/hvparam-p62e_fanin_inlet_fanout.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-p62f_signal_abstraction-hvcc: golden/hvcc-sends-info/hvparam-p62f_signal_abstraction.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-j48_adc_subpatch_swap_fanin-hvcc: golden/hvcc-sends-info/hvparam-j48_adc_subpatch_swap_fanin.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-j50_let_xrank_sub-hvcc: golden/hvcc-sends-info/hvparam-j50_let_xrank_sub.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-j51_nest3_passthru-hvcc: golden/hvcc-sends-info/hvparam-j51_nest3_passthru.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^

hvparam-j52_sub_chain_fanin-hvcc: golden/hvcc-sends-info/hvparam-j52_sub_chain_fanin.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
