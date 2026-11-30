# hvcc's tests/test_signal_cyclone.py vectors and pdlang's own hvcc-mode probes of the cyclone signal objects hvcc
# ships (comparison, bitwise and transcendental operators, atan2~, cartopol~ / poltocar~, bitsafe~), in hvcc mode vs
# mainline hvcc's own C (the hvcc goldens, golden/hvcc/; tests/README.md). The family is hvcyclone, not cyclone: the
# pd-mode cyclone externals are another library (cases/externals.mk, the cyclone-ext leg). Every row's print trace is
# line-exact and its audio exact, and each also runs on wasm32 and thumbv7em (the derived rows).
#
# The vectors: the patches of hvcc's tests/pd/signal_cyclone, verbatim (tests/PROVENANCE), with the abstractions they
# load (t_delays.pd, t_delays_long.pd: patches/shared/, as the sigexpr- patches load them). hvcc's own test skips
# test_bit_shift ("Needs work for selecting modes"), which is no row; it renders 1 block of 1024 frames (2 for the
# three sinx / cosx / tanx vectors), all within FRAMES, and each golden's trace equals hvcc's .golden.txt of the patch.
#
# The probes: snapshot~ / threshold~ timing of signal comparisons, arguments against a signal or control right inlet,
# negative and large operands of the bitwise objects, symbols into a comparison's control inlets, infinities and the
# quadrants and origin of atan2~ / cartopol~; each had a hand-written trace over its first 1024 frames, which its
# golden's trace equals.

# hvcc's vectors: comparisons and bitwise operators.
hvcyclone-test-lt-gt-hvcc: golden/hvcc/hvcyclone-test-lt-gt.out
	exact $@ $^
	trace $@ $^

hvcyclone-test-lte-gte-hvcc: golden/hvcc/hvcyclone-test-lte-gte.out
	exact $@ $^
	trace $@ $^

hvcyclone-test-eq-neq-hvcc: golden/hvcc/hvcyclone-test-eq-neq.out
	exact $@ $^
	trace $@ $^

hvcyclone-test-bit-and-hvcc: golden/hvcc/hvcyclone-test-bit-and.out
	exact $@ $^
	trace $@ $^

hvcyclone-test-bit-not-hvcc: golden/hvcc/hvcyclone-test-bit-not.out
	exact $@ $^
	trace $@ $^

hvcyclone-test-bit-or-hvcc: golden/hvcc/hvcyclone-test-bit-or.out
	exact $@ $^
	trace $@ $^

hvcyclone-test-exc-or-hvcc: golden/hvcc/hvcyclone-test-exc-or.out
	exact $@ $^
	trace $@ $^

# hvcc's vectors: trigonometric and hyperbolic functions, atan2~, coordinates, bitsafe~.
hvcyclone-test-sinx-asin-sinh-asinh-hvcc: golden/hvcc/hvcyclone-test-sinx-asin-sinh-asinh.out
	exact $@ $^
	trace $@ $^

hvcyclone-test-cosx-acos-cosh-acosh-hvcc: golden/hvcc/hvcyclone-test-cosx-acos-cosh-acosh.out
	exact $@ $^
	trace $@ $^

hvcyclone-test-tanx-atan-tanh-atanh-hvcc: golden/hvcc/hvcyclone-test-tanx-atan-tanh-atanh.out
	exact $@ $^
	trace $@ $^

hvcyclone-test-atan2-hvcc: golden/hvcc/hvcyclone-test-atan2.out
	exact $@ $^
	trace $@ $^

hvcyclone-test-poltocar-cartopol-hvcc: golden/hvcc/hvcyclone-test-poltocar-cartopol.out
	exact $@ $^
	trace $@ $^

hvcyclone-test-bitsafe-hvcc: golden/hvcc/hvcyclone-test-bitsafe.out
	exact $@ $^
	trace $@ $^

# Probes: a comparison's argument vs a signal or control right inlet; bitwise operands; symbols into control inlets.
hvcyclone-p56a_cmp_arg_vs_signal_right-hvcc: golden/hvcc/hvcyclone-p56a_cmp_arg_vs_signal_right.out
	exact $@ $^
	trace $@ $^

hvcyclone-p57d_cmp_arg_control_left_var-hvcc: golden/hvcc/hvcyclone-p57d_cmp_arg_control_left_var.out
	exact $@ $^
	trace $@ $^

hvcyclone-p56b_bitwise_negative_fraction_large-hvcc: golden/hvcc/hvcyclone-p56b_bitwise_negative_fraction_large.out
	exact $@ $^
	trace $@ $^

hvcyclone-j39_bitnot_xor_into_gte-hvcc: golden/hvcc/hvcyclone-j39_bitnot_xor_into_gte.out
	exact $@ $^
	trace $@ $^

hvcyclone-j38_symbol_cmp_control_inlets-hvcc: golden/hvcc/hvcyclone-j38_symbol_cmp_control_inlets.out
	exact $@ $^
	trace $@ $^

# Probes: snapshot~ and threshold~ timing (several snapshots in one instant, a sig~ feeding both).
hvcyclone-p56c_two_snapshots_one_instant_six_dels-hvcc: golden/hvcc/hvcyclone-p56c_two_snapshots_one_instant_six_dels.out
	exact $@ $^
	trace $@ $^

hvcyclone-p56d_r53_01_two_snapshots_retired-hvcc: golden/hvcc/hvcyclone-p56d_r53_01_two_snapshots_retired.out
	exact $@ $^
	trace $@ $^

hvcyclone-j30_threshold_snapshot_one_sig-hvcc: golden/hvcc/hvcyclone-j30_threshold_snapshot_one_sig.out
	exact $@ $^
	trace $@ $^

# Probes: atan2~ quadrants and origin, cartopol~ / poltocar~, bitsafe~'s domain, infinities through the trig chain.
hvcyclone-p57a_atan2_four_quadrants_origin-hvcc: golden/hvcc/hvcyclone-p57a_atan2_four_quadrants_origin.out
	exact $@ $^
	trace $@ $^

hvcyclone-p57b_bitsafe_domain_negzero_five_snaps-hvcc: golden/hvcc/hvcyclone-p57b_bitsafe_domain_negzero_five_snaps.out
	exact $@ $^
	trace $@ $^

hvcyclone-p57c_cartopol_poltocar_both_outlets-hvcc: golden/hvcc/hvcyclone-p57c_cartopol_poltocar_both_outlets.out
	exact $@ $^
	trace $@ $^

hvcyclone-j41_cartopol_poltocar_roundtrip_ctl_right-hvcc: golden/hvcc/hvcyclone-j41_cartopol_poltocar_roundtrip_ctl_right.out
	exact $@ $^
	trace $@ $^

hvcyclone-j40_inf_through_trig_chain-hvcc: golden/hvcc/hvcyclone-j40_inf_through_trig_chain.out
	exact $@ $^
	trace $@ $^
