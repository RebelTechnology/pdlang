# The judge probes and topic entries' probes that reach a line of pdlang no other row reaches: each patch is a
# verbatim copy of a probe of a harness/testdata/ entry that no gate read (docs/DESIGN-suite-legs.md section 7.5,
# step 10; the entries' probes, runners and results are in history at 5d0d5ee1,
# `git show 5d0d5ee1:harness/testdata/<entry>/<path>`), named `jbat-<probe>`. irdiff's driver kind compiled them
# with `--host-receive-all` (this family's RECEIVE_ALL argument), and each probe here reaches compiler lines the
# other rows did not (tests/README.md "Coverage"). Per probe: its `-libpd` and `-pdlang` rows, against libpd's
# golden (`exact` and `trace`) when the mode compiles the patch, else `refused` with today's diagnostic; and an
# `-hvcc` row where the hvcc-mode compile reaches such a line: against hvcc's own C (golden/hvcc/) when it
# compiles, `warned` with its warning when hvcc's C cannot render it, else `refused`. Each check below exact has its tests/deviations.tsv line. A reworded diagnostic fails
# its row: update the text here, never the patch. The comment above each rule names the probe's entry and its file.

# The arguments of this file's patches (tools/cases.py, tests/README.md "Arguments").
RECEIVE_ALL.jbat := 1

# judge-probes-cycle78/j78c_burst_mod2_refused.pd: a metro's bursts of nine counts, every second one (`% 2`, `sel 1`)
# into a `pipe` whose delay a host parameter sets
jbat-j78c_burst_mod2_refused-libpd jbat-j78c_burst_mod2_refused-pdlang: golden/libpd/jbat-j78c_burst_mod2_refused.out
	exact $@ $^
	trace $@ $^

jbat-j78c_burst_mod2_refused-hvcc: golden/hvcc/jbat-j78c_burst_mod2_refused.out
	exact $@ $^
	trace $@ $^

# judge-probes-cycle76/probes/nj76_negscale_pipe_overflow.pd: a metro's count into a `pipe` whose delay a host parameter
# scaled by -1000 sets
jbat-nj76_negscale_pipe_overflow-libpd jbat-nj76_negscale_pipe_overflow-pdlang: golden/libpd/jbat-nj76_negscale_pipe_overflow.out
	exact $@ $^
	trace $@ $^

jbat-nj76_negscale_pipe_overflow-hvcc: golden/hvcc/jbat-nj76_negscale_pipe_overflow.out
	exact $@ $^
	trace $@ $^

# judge-probes-cycle63/probes/j55_random_seed_range.pd: `random 100` seeded at load and banged by a 1 ms `metro`
jbat-j55_random_seed_range-libpd jbat-j55_random_seed_range-pdlang: golden/libpd/jbat-j55_random_seed_range.out
	exact $@ $^
	trace $@ $^

# judge-probes-cycle75/probes/j75a_pipe_delay_equals_period.pd: a `pipe` delay equal to the metro's period
jbat-j75a_pipe_delay_equals_period-libpd jbat-j75a_pipe_delay_equals_period-pdlang: golden/libpd/jbat-j75a_pipe_delay_equals_period.out
	exact $@ $^
	trace $@ $^

jbat-j75a_pipe_delay_equals_period-hvcc: golden/hvcc/jbat-j75a_pipe_delay_equals_period.out
	exact $@ $^
	trace $@ $^

# ctlmisc-cycle47/probes/p47d_tgl_bang_float_list.pd: a `tgl` fed a bang, a float and a list at load
jbat-p47d_tgl_bang_float_list-libpd jbat-p47d_tgl_bang_float_list-pdlang: golden/libpd/jbat-p47d_tgl_bang_float_list.out
	exact $@ $^
	trace $@ $^

# line-cycle35/stereo/p7-del-retrigger_st.pd: a `del` started twice at load, whose bang starts a `line~` ramp
jbat-p7-del-retrigger_st-libpd jbat-p7-del-retrigger_st-pdlang: golden/libpd/jbat-p7-del-retrigger_st.out
	exact $@ $^
	trace $@ $^

jbat-p7-del-retrigger_st-hvcc: golden/hvcc/jbat-p7-del-retrigger_st.out
	exact $@ $^
	trace $@ $^

# bitsafe-cycle191/pbs_denorm.pd: `bitsafe~` and `cyclone/bitsafe~` on a denormal and an audible signal
jbat-pbs_denorm-libpd jbat-pbs_denorm-pdlang:
	refused $@ $^ 'unsupported object class '"'"'bitsafe~'"'"': pdlang does not lower it yet'

# ctlvalue-cycle43/probes/v3_sel_route_pack_unpack_mixed.pd: `sel`, `route`, `pack` and `unpack` on mixed atoms
jbat-v3_sel_route_pack_unpack_mixed-libpd jbat-v3_sel_route_pack_unpack_mixed-pdlang:
	refused $@ $^ '`@hv __pack` (node 51): a message into a `pack` with a symbol slot whose atom does not match the slot it sets (vanilla Pd posts "wrong type" or "inlet: expected"), or a selector it has no method for, is not lowered (inside `pack`, node 32)'

# exprleg-cycle145/probes/pexl145e_bng/pexl145e_bng.pd: a `bng` a load-time `del` bangs, into a message box and `sig~`
jbat-pexl145e_bng-libpd jbat-pexl145e_bng-pdlang jbat-pexl145e_bng-hvcc:
	refused $@ $^ '`bng` (object 1): a loadbang / bng with an input (runtime input) is not supported'

# fm3-cycle67/retired/r59_05_param_snapshot.pd: a host parameter `r` and `snapshot~` into `print`
jbat-r59_05_param_snapshot-libpd jbat-r59_05_param_snapshot-pdlang: golden/libpd/jbat-r59_05_param_snapshot.out
	exact $@ $^
	trace $@ $^

# judge-probes-cycle75/probes/nj75_overlapping_gate_pair_pipe.pd: a metro's count through two overlapping `spigot`
# gates into one `pipe`; hvcc's own C asserts on it (`__delay` cannot track more than 8 messages), so its `-hvcc` row
# holds the compile's warning
jbat-nj75_overlapping_gate_pair_pipe-libpd jbat-nj75_overlapping_gate_pair_pipe-pdlang: golden/libpd/jbat-nj75_overlapping_gate_pair_pipe.out
	exact $@ $^
	trace $@ $^

jbat-nj75_overlapping_gate_pair_pipe-hvcc:
	warned $@ $^ '`pipe` (object 9): no rule bounds its pending messages by 8, so it keeps at most 8 as hvcc'"'"'s `__delay` does'
