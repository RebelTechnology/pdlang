# The signal kernels and the load-time control that drives them, in patches both hvcc and Pd run: small patches that
# play by themselves (no host events), each with a `-hvcc` row against mainline hvcc's own C (golden/hvcc/, also run
# on wasm32 and linked for thumbv7em) and `-libpd` / `-pdlang` rows against libpd. They were chosen by kernel and by the
# ways two kernels meet: one operator or filter at a time (cps_slice0_*, the crates' unit-test patches of the same
# name), then mixes and cascades of them, feedback, the reader of a delay line or bus before its writer, fan-in at
# `dac~` with signed zeros and channel arguments, `throw~` / `catch~`, `samphold~`, the `mtof~` and `powtodb~` classes on
# ramps and on non-finite, denormal and large input, `osc~` with a signal frequency, delay lines inside signal
# sub-patches, and load-time control (`del`, `line~` retargets, trigger order, prints, control binops) into signal
# objects. Three are hvcc's own signal tests, verbatim (cps_v_test-delwrite, cps_v_test-vd, cps_verbatim_test-line,
# tests/PROVENANCE), here at more host blocks and rates than in cases/hvsignal.mk, whose other patches are not repeated.
# cps_p314* and cps_p316t send a list from `pack` / `list append` straight into a signal object, which hvcc reads as
# its element 0; the pd modes refuse three of the four (`refused`).
#
# hvcc mode is `exact` on every row. The pd modes are too, except (deviations.tsv, each line with its measure): `/~`,
# exp~ and powtodb~, whose loops in libpd.a are -ffast-math vector code (DIV2, j1_exp, j8, l7), and pdlang mode's
# binary32 vd~ / delread4~ (vd-float). A `trace-except` row is one where Pd posts to its console and pdlang does not.
#
# HOST_BLOCKS: the patches whose rows, in the three modes, also run with the host calling in blocks of 1, 37 or 480
# frames; every row runs at 64. The other patches run at 64 alone, in hvcc mode too: the block length reaches the
# generated code only as the frame count of the process call, and the patches named here cover what could carry it from
# one call to the next (delay lines, feedback, buses, a signal's phase, load-time control). A host block and another
# sample rate are not combined, for the same reason.
#
# A <patch>_sr<N> is a copy of <patch> with its rows in the three modes at N Hz (golden/hvcc-sr<N>/,
# golden/libpd-sr<N>/). cps_o3_neg_hi (a 30 kHz osc~): hvcc's emcc build parts from its native build (44031 of 96256
# samples, at most 3.6e-07), so its wasm32 row is judged against the emcc build (WASM_GOLDEN).

HOST_BLOCKS.cps_v_test-delwrite := 37
HOST_BLOCKS.cps_p6_feedback := 1
HOST_BLOCKS.cps_j18_quirk25 := 37
HOST_BLOCKS.cps_v6_fb := 1
HOST_BLOCKS.cps_v_test-vd := 37
HOST_BLOCKS.cps_j20_clampboth := 37
HOST_BLOCKS.cps_j21_modfb := 1
HOST_BLOCKS.cps_o5_negzero_fanin := 37
HOST_BLOCKS.cps_verbatim_test-line := 37
HOST_BLOCKS.cps_q4_chain_into_sigphasor := 1
HOST_BLOCKS.cps_d2_dac21 := 37
HOST_BLOCKS.cps_s2_osc_freq_del := 1
HOST_BLOCKS.cps_r6_dac21_fanin_negzero := 37
HOST_BLOCKS.cps_tc5 := 37
HOST_BLOCKS.cps_tc14_order := 1
HOST_BLOCKS.cps_sh3 := 37
HOST_BLOCKS.cps_mt2 := 1
HOST_BLOCKS.cps_l1_ftom_ramp := 1 37 480
HOST_BLOCKS.cps_l2_powtodb_rmstodb := 1 37 480
HOST_BLOCKS.cps_ctl41_s1_bus_to_sig_osc_g44 := 37
HOST_BLOCKS.cps_o2_fm := 1 37 480
HOST_BLOCKS.cps_o5_phase_msg := 1 37 480
HOST_BLOCKS.cps_j41s_bus_log2_chain := 1 37 480
HOST_BLOCKS.cps_j42s_osc_cascade_fanin := 1 37 480
WASM_GOLDEN.cps_o3_neg_hi := 1

cps_slice0_TEST_MUL_PD-libpd cps_slice0_TEST_MUL_PD-pdlang: golden/libpd/cps_slice0_TEST_MUL_PD.out
	exact $@ $^
	trace $@ $^

cps_slice0_TEST_MUL_PD-hvcc: golden/hvcc/cps_slice0_TEST_MUL_PD.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_slice0_TEST_MUL2_PD-libpd cps_slice0_TEST_MUL2_PD-pdlang: golden/libpd/cps_slice0_TEST_MUL2_PD.out
	exact $@ $^
	trace $@ $^

cps_slice0_TEST_MUL2_PD-hvcc: golden/hvcc/cps_slice0_TEST_MUL2_PD.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_slice0_TEST_ADD_PD-libpd cps_slice0_TEST_ADD_PD-pdlang: golden/libpd/cps_slice0_TEST_ADD_PD.out
	exact $@ $^
	trace $@ $^

cps_slice0_TEST_ADD_PD-hvcc: golden/hvcc/cps_slice0_TEST_ADD_PD.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_slice0_TEST_ADD2_PD-libpd cps_slice0_TEST_ADD2_PD-pdlang: golden/libpd/cps_slice0_TEST_ADD2_PD.out
	exact $@ $^
	trace $@ $^

cps_slice0_TEST_ADD2_PD-hvcc: golden/hvcc/cps_slice0_TEST_ADD2_PD.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_slice0_TEST_SUB_PD-libpd cps_slice0_TEST_SUB_PD-pdlang: golden/libpd/cps_slice0_TEST_SUB_PD.out
	exact $@ $^
	trace $@ $^

cps_slice0_TEST_SUB_PD-hvcc: golden/hvcc/cps_slice0_TEST_SUB_PD.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_slice0_TEST_SUB2_PD-libpd cps_slice0_TEST_SUB2_PD-pdlang: golden/libpd/cps_slice0_TEST_SUB2_PD.out
	exact $@ $^
	trace $@ $^

cps_slice0_TEST_SUB2_PD-hvcc: golden/hvcc/cps_slice0_TEST_SUB2_PD.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_slice0_TEST_DIV_PD-libpd cps_slice0_TEST_DIV_PD-pdlang: golden/libpd/cps_slice0_TEST_DIV_PD.out
	exact $@ $^
	trace $@ $^

cps_slice0_TEST_DIV_PD-hvcc: golden/hvcc/cps_slice0_TEST_DIV_PD.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_slice0_TEST_DIV2_PD-libpd cps_slice0_TEST_DIV2_PD-pdlang: golden/libpd/cps_slice0_TEST_DIV2_PD.out
	snr $@ $^ 149.9
	trace $@ $^

cps_slice0_TEST_DIV2_PD-hvcc: golden/hvcc/cps_slice0_TEST_DIV2_PD.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_slice0_TEST_SIG_PD-libpd cps_slice0_TEST_SIG_PD-pdlang: golden/libpd/cps_slice0_TEST_SIG_PD.out
	exact $@ $^
	trace $@ $^

cps_slice0_TEST_SIG_PD-hvcc: golden/hvcc/cps_slice0_TEST_SIG_PD.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_slice0_TEST_SIG_MUL_PD-libpd cps_slice0_TEST_SIG_MUL_PD-pdlang: golden/libpd/cps_slice0_TEST_SIG_MUL_PD.out
	exact $@ $^
	trace $@ $^

cps_slice0_TEST_SIG_MUL_PD-hvcc: golden/hvcc/cps_slice0_TEST_SIG_MUL_PD.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_slice0_TEST_SIG_NOARG_PD-libpd cps_slice0_TEST_SIG_NOARG_PD-pdlang: golden/libpd/cps_slice0_TEST_SIG_NOARG_PD.out
	exact $@ $^
	trace $@ $^

cps_slice0_TEST_SIG_NOARG_PD-hvcc: golden/hvcc/cps_slice0_TEST_SIG_NOARG_PD.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_slice0_TEST_MAX2_PD-libpd cps_slice0_TEST_MAX2_PD-pdlang: golden/libpd/cps_slice0_TEST_MAX2_PD.out
	exact $@ $^
	trace $@ $^

cps_slice0_TEST_MAX2_PD-hvcc: golden/hvcc/cps_slice0_TEST_MAX2_PD.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_slice0_TEST_MIN2_PD-libpd cps_slice0_TEST_MIN2_PD-pdlang: golden/libpd/cps_slice0_TEST_MIN2_PD.out
	exact $@ $^
	trace $@ $^

cps_slice0_TEST_MIN2_PD-hvcc: golden/hvcc/cps_slice0_TEST_MIN2_PD.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_slice0_TEST_MAX_SCALAR_PD-libpd cps_slice0_TEST_MAX_SCALAR_PD-pdlang: golden/libpd/cps_slice0_TEST_MAX_SCALAR_PD.out
	exact $@ $^
	trace $@ $^

cps_slice0_TEST_MAX_SCALAR_PD-hvcc: golden/hvcc/cps_slice0_TEST_MAX_SCALAR_PD.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_slice0_TEST_MIN_SCALAR_PD-libpd cps_slice0_TEST_MIN_SCALAR_PD-pdlang: golden/libpd/cps_slice0_TEST_MIN_SCALAR_PD.out
	exact $@ $^
	trace $@ $^

cps_slice0_TEST_MIN_SCALAR_PD-hvcc: golden/hvcc/cps_slice0_TEST_MIN_SCALAR_PD.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_slice0_TEST_CLIP_PD-libpd cps_slice0_TEST_CLIP_PD-pdlang: golden/libpd/cps_slice0_TEST_CLIP_PD.out
	exact $@ $^
	trace $@ $^

cps_slice0_TEST_CLIP_PD-hvcc: golden/hvcc/cps_slice0_TEST_CLIP_PD.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_slice0_TEST_CLIP_OSC_PD-libpd cps_slice0_TEST_CLIP_OSC_PD-pdlang: golden/libpd/cps_slice0_TEST_CLIP_OSC_PD.out
	exact $@ $^
	trace $@ $^

cps_slice0_TEST_CLIP_OSC_PD-hvcc: golden/hvcc/cps_slice0_TEST_CLIP_OSC_PD.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_slice0_TEST_PHASOR2_PD-libpd cps_slice0_TEST_PHASOR2_PD-pdlang: golden/libpd/cps_slice0_TEST_PHASOR2_PD.out
	exact $@ $^
	trace $@ $^

cps_slice0_TEST_PHASOR2_PD-hvcc: golden/hvcc/cps_slice0_TEST_PHASOR2_PD.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_slice0_TEST_WRAP_NEG_PD-libpd cps_slice0_TEST_WRAP_NEG_PD-pdlang: golden/libpd/cps_slice0_TEST_WRAP_NEG_PD.out
	exact $@ $^
	trace $@ $^

cps_slice0_TEST_WRAP_NEG_PD-hvcc: golden/hvcc/cps_slice0_TEST_WRAP_NEG_PD.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_slice0_TEST_WRAP_OSC_PD-libpd cps_slice0_TEST_WRAP_OSC_PD-pdlang: golden/libpd/cps_slice0_TEST_WRAP_OSC_PD.out
	exact $@ $^
	trace $@ $^

cps_slice0_TEST_WRAP_OSC_PD-hvcc: golden/hvcc/cps_slice0_TEST_WRAP_OSC_PD.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_slice0_TEST_LOP_OSC_PD-libpd cps_slice0_TEST_LOP_OSC_PD-pdlang: golden/libpd/cps_slice0_TEST_LOP_OSC_PD.out
	exact $@ $^
	trace $@ $^

cps_slice0_TEST_LOP_OSC_PD-hvcc: golden/hvcc/cps_slice0_TEST_LOP_OSC_PD.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_slice0_TEST_LOP_STEP_PD-libpd cps_slice0_TEST_LOP_STEP_PD-pdlang: golden/libpd/cps_slice0_TEST_LOP_STEP_PD.out
	exact $@ $^
	trace $@ $^

cps_slice0_TEST_LOP_STEP_PD-hvcc: golden/hvcc/cps_slice0_TEST_LOP_STEP_PD.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_slice0_TEST_LOP_SERIES_PD-libpd cps_slice0_TEST_LOP_SERIES_PD-pdlang: golden/libpd/cps_slice0_TEST_LOP_SERIES_PD.out
	exact $@ $^
	trace $@ $^

cps_slice0_TEST_LOP_SERIES_PD-hvcc: golden/hvcc/cps_slice0_TEST_LOP_SERIES_PD.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_slice0_TEST_LOP_FAN_PD-libpd cps_slice0_TEST_LOP_FAN_PD-pdlang: golden/libpd/cps_slice0_TEST_LOP_FAN_PD.out
	exact $@ $^
	trace $@ $^

cps_slice0_TEST_LOP_FAN_PD-hvcc: golden/hvcc/cps_slice0_TEST_LOP_FAN_PD.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_slice0_TEST_HIP_STEP_PD-libpd cps_slice0_TEST_HIP_STEP_PD-pdlang: golden/libpd/cps_slice0_TEST_HIP_STEP_PD.out
	exact $@ $^
	trace $@ $^

cps_slice0_TEST_HIP_STEP_PD-hvcc: golden/hvcc/cps_slice0_TEST_HIP_STEP_PD.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_slice0_TEST_HIP_OSC_PD-libpd cps_slice0_TEST_HIP_OSC_PD-pdlang: golden/libpd/cps_slice0_TEST_HIP_OSC_PD.out
	exact $@ $^
	trace $@ $^

cps_slice0_TEST_HIP_OSC_PD-hvcc: golden/hvcc/cps_slice0_TEST_HIP_OSC_PD.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_slice0_TEST_HIP_SERIES_PD-libpd cps_slice0_TEST_HIP_SERIES_PD-pdlang: golden/libpd/cps_slice0_TEST_HIP_SERIES_PD.out
	exact $@ $^
	trace $@ $^

cps_slice0_TEST_HIP_SERIES_PD-hvcc: golden/hvcc/cps_slice0_TEST_HIP_SERIES_PD.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_slice0_TEST_HIP_FAN_PD-libpd cps_slice0_TEST_HIP_FAN_PD-pdlang: golden/libpd/cps_slice0_TEST_HIP_FAN_PD.out
	exact $@ $^
	trace $@ $^

cps_slice0_TEST_HIP_FAN_PD-hvcc: golden/hvcc/cps_slice0_TEST_HIP_FAN_PD.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_slice0_TEST_HIP_BANDPASS_PD-libpd cps_slice0_TEST_HIP_BANDPASS_PD-pdlang: golden/libpd/cps_slice0_TEST_HIP_BANDPASS_PD.out
	exact $@ $^
	trace $@ $^

cps_slice0_TEST_HIP_BANDPASS_PD-hvcc: golden/hvcc/cps_slice0_TEST_HIP_BANDPASS_PD.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_slice0_TEST_NOISE2_ASYM_PD-libpd cps_slice0_TEST_NOISE2_ASYM_PD-pdlang: golden/libpd/cps_slice0_TEST_NOISE2_ASYM_PD.out
	exact $@ $^
	trace $@ $^

cps_slice0_TEST_NOISE2_ASYM_PD-hvcc: golden/hvcc/cps_slice0_TEST_NOISE2_ASYM_PD.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_slice0_TEST_SEND_RECEIVE_DIRECT_PD-libpd cps_slice0_TEST_SEND_RECEIVE_DIRECT_PD-pdlang: golden/libpd/cps_slice0_TEST_SEND_RECEIVE_DIRECT_PD.out
	exact $@ $^
	trace $@ $^

cps_slice0_TEST_SEND_RECEIVE_DIRECT_PD-hvcc: golden/hvcc/cps_slice0_TEST_SEND_RECEIVE_DIRECT_PD.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_slice0_TEST_SR_FEEDBACK_PD-libpd cps_slice0_TEST_SR_FEEDBACK_PD-pdlang: golden/libpd/cps_slice0_TEST_SR_FEEDBACK_PD.out
	exact $@ $^
	trace $@ $^

cps_slice0_TEST_SR_FEEDBACK_PD-hvcc: golden/hvcc/cps_slice0_TEST_SR_FEEDBACK_PD.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_slice0_TEST_SR_MULTISEND_PD-libpd cps_slice0_TEST_SR_MULTISEND_PD-pdlang: golden/libpd/cps_slice0_TEST_SR_MULTISEND_PD.out
	exact $@ $^
	trace-except $@ $^ 'm: multiply defined'

cps_slice0_TEST_SR_MULTISEND_PD-hvcc: golden/hvcc/cps_slice0_TEST_SR_MULTISEND_PD.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_slice0_TEST_CTX_ALLKINDS_PD-libpd cps_slice0_TEST_CTX_ALLKINDS_PD-pdlang: golden/libpd/cps_slice0_TEST_CTX_ALLKINDS_PD.out
	exact $@ $^
	trace $@ $^

cps_slice0_TEST_CTX_ALLKINDS_PD-hvcc: golden/hvcc/cps_slice0_TEST_CTX_ALLKINDS_PD.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_slice0_TEST_CTX_BP_OSC_PD-libpd cps_slice0_TEST_CTX_BP_OSC_PD-pdlang: golden/libpd/cps_slice0_TEST_CTX_BP_OSC_PD.out
	exact $@ $^
	trace $@ $^

cps_slice0_TEST_CTX_BP_OSC_PD-hvcc: golden/hvcc/cps_slice0_TEST_CTX_BP_OSC_PD.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_j1_exp-libpd cps_j1_exp-pdlang: golden/libpd/cps_j1_exp.out
	snr $@ $^ 142.0
	trace $@ $^

cps_j1_exp-hvcc: golden/hvcc/cps_j1_exp.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_j2_cos_hip-libpd cps_j2_cos_hip-pdlang: golden/libpd/cps_j2_cos_hip.out
	exact $@ $^
	trace $@ $^

cps_j2_cos_hip-hvcc: golden/hvcc/cps_j2_cos_hip.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_j3_noise_rzero-libpd cps_j3_noise_rzero-pdlang: golden/libpd/cps_j3_noise_rzero.out
	exact $@ $^
	trace $@ $^

cps_j3_noise_rzero-hvcc: golden/hvcc/cps_j3_noise_rzero.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_j4_sqrt_bp-libpd cps_j4_sqrt_bp-pdlang: golden/libpd/cps_j4_sqrt_bp.out
	exact $@ $^
	trace $@ $^

cps_j4_sqrt_bp-hvcc: golden/hvcc/cps_j4_sqrt_bp.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_j5_wrap_minmax-libpd cps_j5_wrap_minmax-pdlang: golden/libpd/cps_j5_wrap_minmax.out
	exact $@ $^
	trace $@ $^

cps_j5_wrap_minmax-hvcc: golden/hvcc/cps_j5_wrap_minmax.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_j6_bp_hip_fanin-libpd cps_j6_bp_hip_fanin-pdlang: golden/libpd/cps_j6_bp_hip_fanin.out
	exact $@ $^
	trace $@ $^

cps_j6_bp_hip_fanin-hvcc: golden/hvcc/cps_j6_bp_hip_fanin.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_j7_noise_lop_rpole-libpd cps_j7_noise_lop_rpole-pdlang: golden/libpd/cps_j7_noise_lop_rpole.out
	exact $@ $^
	trace $@ $^

cps_j7_noise_lop_rpole-hvcc: golden/hvcc/cps_j7_noise_lop_rpole.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_j8_exp_abs_wrap-libpd cps_j8_exp_abs_wrap-pdlang: golden/libpd/cps_j8_exp_abs_wrap.out
	snr $@ $^ 143.2
	trace $@ $^

cps_j8_exp_abs_wrap-hvcc: golden/hvcc/cps_j8_exp_abs_wrap.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_j9_bq_lowpass_phasor-libpd cps_j9_bq_lowpass_phasor-pdlang: golden/libpd/cps_j9_bq_lowpass_phasor.out
	exact $@ $^
	trace $@ $^

cps_j9_bq_lowpass_phasor-hvcc: golden/hvcc/cps_j9_bq_lowpass_phasor.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_j10_bq_noise_partial-libpd cps_j10_bq_noise_partial-pdlang: golden/libpd/cps_j10_bq_noise_partial.out
	exact $@ $^
	trace $@ $^

cps_j10_bq_noise_partial-hvcc: golden/hvcc/cps_j10_bq_noise_partial.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_j11_cpole_sigcoef-libpd cps_j11_cpole_sigcoef-pdlang: golden/libpd/cps_j11_cpole_sigcoef.out
	exact $@ $^
	trace $@ $^

cps_j11_cpole_sigcoef-hvcc: golden/hvcc/cps_j11_cpole_sigcoef.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_j12_cpole_czero_cascade-libpd cps_j12_cpole_czero_cascade-pdlang: golden/libpd/cps_j12_cpole_czero_cascade.out
	exact $@ $^
	trace $@ $^

cps_j12_cpole_czero_cascade-hvcc: golden/hvcc/cps_j12_cpole_czero_cascade.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_j13_czrev_noise_phasor-libpd cps_j13_czrev_noise_phasor-pdlang: golden/libpd/cps_j13_czrev_noise_phasor.out
	exact $@ $^
	trace $@ $^

cps_j13_czrev_noise_phasor-hvcc: golden/hvcc/cps_j13_czrev_noise_phasor.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_j14_all_four_mix-libpd cps_j14_all_four_mix-pdlang: golden/libpd/cps_j14_all_four_mix.out
	exact $@ $^
	trace $@ $^

cps_j14_all_four_mix-hvcc: golden/hvcc/cps_j14_all_four_mix.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_q_bq1_resonant-libpd cps_q_bq1_resonant-pdlang: golden/libpd/cps_q_bq1_resonant.out
	exact $@ $^
	trace $@ $^

cps_q_bq1_resonant-hvcc: golden/hvcc/cps_q_bq1_resonant.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_q_bq2_noise_longargs-libpd cps_q_bq2_noise_longargs-pdlang: golden/libpd/cps_q_bq2_noise_longargs.out
	exact $@ $^
	trace $@ $^

cps_q_bq2_noise_longargs-hvcc: golden/hvcc/cps_q_bq2_noise_longargs.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_q_bq3_cascade_partial-libpd cps_q_bq3_cascade_partial-pdlang: golden/libpd/cps_q_bq3_cascade_partial.out
	exact $@ $^
	trace $@ $^

cps_q_bq3_cascade_partial-hvcc: golden/hvcc/cps_q_bq3_cascade_partial.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_q_cp1_all-libpd cps_q_cp1_all-pdlang: golden/libpd/cps_q_cp1_all.out
	exact $@ $^
	trace $@ $^

cps_q_cp1_all-hvcc: golden/hvcc/cps_q_cp1_all.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_q_cp2_sigcoef_noise_fanin-libpd cps_q_cp2_sigcoef_noise_fanin-pdlang: golden/libpd/cps_q_cp2_sigcoef_noise_fanin.out
	exact $@ $^
	trace $@ $^

cps_q_cp2_sigcoef_noise_fanin-hvcc: golden/hvcc/cps_q_cp2_sigcoef_noise_fanin.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_q_cp3_feedback_r099-libpd cps_q_cp3_feedback_r099-pdlang: golden/libpd/cps_q_cp3_feedback_r099.out
	exact $@ $^
	trace $@ $^

cps_q_cp3_feedback_r099-hvcc: golden/hvcc/cps_q_cp3_feedback_r099.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_q_cz1_all-libpd cps_q_cz1_all-pdlang: golden/libpd/cps_q_cz1_all.out
	exact $@ $^
	trace $@ $^

cps_q_cz1_all-hvcc: golden/hvcc/cps_q_cz1_all.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_q_cz2_sigcoef-libpd cps_q_cz2_sigcoef-pdlang: golden/libpd/cps_q_cz2_sigcoef.out
	exact $@ $^
	trace $@ $^

cps_q_cz2_sigcoef-hvcc: golden/hvcc/cps_q_cz2_sigcoef.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_q_cz3_noise_lop-libpd cps_q_cz3_noise_lop-pdlang: golden/libpd/cps_q_cz3_noise_lop.out
	exact $@ $^
	trace $@ $^

cps_q_cz3_noise_lop-hvcc: golden/hvcc/cps_q_cz3_noise_lop.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_q_zr1_all-libpd cps_q_zr1_all-pdlang: golden/libpd/cps_q_zr1_all.out
	exact $@ $^
	trace $@ $^

cps_q_zr1_all-hvcc: golden/hvcc/cps_q_zr1_all.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_q_zr2_sigcoef-libpd cps_q_zr2_sigcoef-pdlang: golden/libpd/cps_q_zr2_sigcoef.out
	exact $@ $^
	trace $@ $^

cps_q_zr2_sigcoef-hvcc: golden/hvcc/cps_q_zr2_sigcoef.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_q_zr3_cpole_chain-libpd cps_q_zr3_cpole_chain-pdlang: golden/libpd/cps_q_zr3_cpole_chain.out
	exact $@ $^
	trace $@ $^

cps_q_zr3_cpole_chain-hvcc: golden/hvcc/cps_q_zr3_cpole_chain.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_v_test-delwrite-libpd cps_v_test-delwrite-pdlang: golden/libpd/cps_v_test-delwrite.out
	exact $@ $^
	trace $@ $^

cps_v_test-delwrite-hvcc: golden/hvcc/cps_v_test-delwrite.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_v_test-delwrite_sr44100-libpd cps_v_test-delwrite_sr44100-pdlang: golden/libpd-sr44100/cps_v_test-delwrite_sr44100.out
	exact $@ $^
	trace $@ $^

cps_v_test-delwrite_sr44100-hvcc: golden/hvcc-sr44100/cps_v_test-delwrite_sr44100.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_p1_quirk10ms-libpd cps_p1_quirk10ms-pdlang: golden/libpd/cps_p1_quirk10ms.out
	exact $@ $^
	trace $@ $^

cps_p1_quirk10ms-hvcc: golden/hvcc/cps_p1_quirk10ms.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_p2_tiny-libpd cps_p2_tiny-pdlang: golden/libpd/cps_p2_tiny.out
	exact $@ $^
	trace $@ $^

cps_p2_tiny-hvcc: golden/hvcc/cps_p2_tiny.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_p3_readshort-libpd cps_p3_readshort-pdlang: golden/libpd/cps_p3_readshort.out
	exact $@ $^
	trace $@ $^

cps_p3_readshort-hvcc: golden/hvcc/cps_p3_readshort.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_p4_tworeaders-libpd cps_p4_tworeaders-pdlang: golden/libpd/cps_p4_tworeaders.out
	exact $@ $^
	trace $@ $^

cps_p4_tworeaders-hvcc: golden/hvcc/cps_p4_tworeaders.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_p5_readfirst_file-libpd cps_p5_readfirst_file-pdlang: golden/libpd/cps_p5_readfirst_file.out
	exact $@ $^
	trace $@ $^

cps_p5_readfirst_file-hvcc: golden/hvcc/cps_p5_readfirst_file.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_p6_feedback-libpd cps_p6_feedback-pdlang: golden/libpd/cps_p6_feedback.out
	exact $@ $^
	trace $@ $^

cps_p6_feedback-hvcc: golden/hvcc/cps_p6_feedback.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_p7_lop-libpd cps_p7_lop-pdlang: golden/libpd/cps_p7_lop.out
	exact $@ $^
	trace $@ $^

cps_p7_lop-hvcc: golden/hvcc/cps_p7_lop.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_j15_clamp-libpd cps_j15_clamp-pdlang: golden/libpd/cps_j15_clamp.out
	exact $@ $^
	trace $@ $^

cps_j15_clamp-hvcc: golden/hvcc/cps_j15_clamp.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_j16_fblop-libpd cps_j16_fblop-pdlang: golden/libpd/cps_j16_fblop.out
	exact $@ $^
	trace $@ $^

cps_j16_fblop-hvcc: golden/hvcc/cps_j16_fblop.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_j17_twolines-libpd cps_j17_twolines-pdlang: golden/libpd/cps_j17_twolines.out
	exact $@ $^
	trace $@ $^

cps_j17_twolines-hvcc: golden/hvcc/cps_j17_twolines.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_j18_quirk25-libpd cps_j18_quirk25-pdlang: golden/libpd/cps_j18_quirk25.out
	exact $@ $^
	trace $@ $^

cps_j18_quirk25-hvcc: golden/hvcc/cps_j18_quirk25.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_j18_quirk25_sr44100-libpd cps_j18_quirk25_sr44100-pdlang: golden/libpd-sr44100/cps_j18_quirk25_sr44100.out
	exact $@ $^
	trace $@ $^

cps_j18_quirk25_sr44100-hvcc: golden/hvcc-sr44100/cps_j18_quirk25_sr44100.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_j19_bp-libpd cps_j19_bp-pdlang: golden/libpd/cps_j19_bp.out
	exact $@ $^
	trace $@ $^

cps_j19_bp-hvcc: golden/hvcc/cps_j19_bp.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_v1_int-libpd cps_v1_int-pdlang: golden/libpd/cps_v1_int.out
	exact $@ $^
	trace $@ $^

cps_v1_int-hvcc: golden/hvcc/cps_v1_int.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_v2_frac-libpd: golden/libpd/cps_v2_frac.out
	exact $@ $^
	trace $@ $^

cps_v2_frac-pdlang: golden/libpd/cps_v2_frac.out
	snr $@ $^ 161.2
	trace $@ $^

cps_v2_frac-hvcc: golden/hvcc/cps_v2_frac.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_v3_mod-libpd: golden/libpd/cps_v3_mod.out
	exact $@ $^
	trace $@ $^

cps_v3_mod-pdlang: golden/libpd/cps_v3_mod.out
	snr $@ $^ 164.1
	trace $@ $^

cps_v3_mod-hvcc: golden/hvcc/cps_v3_mod.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_v3_mod_sr96000-libpd: golden/libpd-sr96000/cps_v3_mod_sr96000.out
	exact $@ $^
	trace $@ $^

cps_v3_mod_sr96000-pdlang: golden/libpd-sr96000/cps_v3_mod_sr96000.out
	snr $@ $^ 165.9
	trace $@ $^

cps_v3_mod_sr96000-hvcc: golden/hvcc-sr96000/cps_v3_mod_sr96000.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_v4_zeroneg-libpd: golden/libpd/cps_v4_zeroneg.out
	exact $@ $^
	trace $@ $^

cps_v4_zeroneg-pdlang: golden/libpd/cps_v4_zeroneg.out
	snr $@ $^ 219.5
	trace $@ $^

cps_v4_zeroneg-hvcc: golden/hvcc/cps_v4_zeroneg.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_v5_mix-libpd: golden/libpd/cps_v5_mix.out
	exact $@ $^
	trace $@ $^

cps_v5_mix-pdlang: golden/libpd/cps_v5_mix.out
	snr $@ $^ 161.3
	trace $@ $^

cps_v5_mix-hvcc: golden/hvcc/cps_v5_mix.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_v6_fb-libpd: golden/libpd/cps_v6_fb.out
	exact $@ $^
	trace $@ $^

cps_v6_fb-pdlang: golden/libpd/cps_v6_fb.out
	snr $@ $^ 157.7
	trace $@ $^

cps_v6_fb-hvcc: golden/hvcc/cps_v6_fb.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_v7_lop-libpd: golden/libpd/cps_v7_lop.out
	exact $@ $^
	trace $@ $^

cps_v7_lop-pdlang: golden/libpd/cps_v7_lop.out
	snr $@ $^ 169.2
	trace $@ $^

cps_v7_lop-hvcc: golden/hvcc/cps_v7_lop.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_v8_first-libpd: golden/libpd/cps_v8_first.out
	exact $@ $^
	trace $@ $^

cps_v8_first-pdlang: golden/libpd/cps_v8_first.out
	snr $@ $^ 162.8
	trace $@ $^

cps_v8_first-hvcc: golden/hvcc/cps_v8_first.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_v9_mulin-libpd: golden/libpd/cps_v9_mulin.out
	exact $@ $^
	trace $@ $^

cps_v9_mulin-pdlang: golden/libpd/cps_v9_mulin.out
	snr $@ $^ 163.7
	trace $@ $^

cps_v9_mulin-hvcc: golden/hvcc/cps_v9_mulin.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_v_test-vd-libpd cps_v_test-vd-pdlang: golden/libpd/cps_v_test-vd.out
	exact $@ $^
	trace-except $@ $^ 'delread4~: name: no such delwrite~'

cps_v_test-vd-hvcc: golden/hvcc/cps_v_test-vd.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_v_test-vd_sr44100-libpd cps_v_test-vd_sr44100-pdlang: golden/libpd-sr44100/cps_v_test-vd_sr44100.out
	exact $@ $^
	trace-except $@ $^ 'delread4~: name: no such delwrite~'

cps_v_test-vd_sr44100-hvcc: golden/hvcc-sr44100/cps_v_test-vd_sr44100.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_v_test-vd_sr96000-libpd cps_v_test-vd_sr96000-pdlang: golden/libpd-sr96000/cps_v_test-vd_sr96000.out
	exact $@ $^
	trace-except $@ $^ 'delread4~: name: no such delwrite~'

cps_v_test-vd_sr96000-hvcc: golden/hvcc-sr96000/cps_v_test-vd_sr96000.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_j20_clampboth-libpd: golden/libpd/cps_j20_clampboth.out
	exact $@ $^
	trace $@ $^

cps_j20_clampboth-pdlang: golden/libpd/cps_j20_clampboth.out
	snr $@ $^ 175.3
	trace $@ $^

cps_j20_clampboth-hvcc: golden/hvcc/cps_j20_clampboth.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_j20_clampboth_sr44100-libpd: golden/libpd-sr44100/cps_j20_clampboth_sr44100.out
	exact $@ $^
	trace $@ $^

cps_j20_clampboth_sr44100-pdlang: golden/libpd-sr44100/cps_j20_clampboth_sr44100.out
	snr $@ $^ 172.9
	trace $@ $^

cps_j20_clampboth_sr44100-hvcc: golden/hvcc-sr44100/cps_j20_clampboth_sr44100.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_j21_modfb-libpd: golden/libpd/cps_j21_modfb.out
	exact $@ $^
	trace $@ $^

cps_j21_modfb-pdlang: golden/libpd/cps_j21_modfb.out
	snr $@ $^ 160.7
	trace $@ $^

cps_j21_modfb-hvcc: golden/hvcc/cps_j21_modfb.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_j22_twolines_edge-libpd: golden/libpd/cps_j22_twolines_edge.out
	exact $@ $^
	trace $@ $^

cps_j22_twolines_edge-pdlang: golden/libpd/cps_j22_twolines_edge.out
	snr $@ $^ 278.6
	trace $@ $^

cps_j22_twolines_edge-hvcc: golden/hvcc/cps_j22_twolines_edge.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_j23_sweep_filt-libpd: golden/libpd/cps_j23_sweep_filt.out
	exact $@ $^
	trace $@ $^

cps_j23_sweep_filt-pdlang: golden/libpd/cps_j23_sweep_filt.out
	snr $@ $^ 148.8
	trace $@ $^

cps_j23_sweep_filt-hvcc: golden/hvcc/cps_j23_sweep_filt.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_j24_vdfirst_mix-libpd: golden/libpd/cps_j24_vdfirst_mix.out
	exact $@ $^
	trace $@ $^

cps_j24_vdfirst_mix-pdlang: golden/libpd/cps_j24_vdfirst_mix.out
	snr $@ $^ 160.9
	trace $@ $^

cps_j24_vdfirst_mix-hvcc: golden/hvcc/cps_j24_vdfirst_mix.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_j24_vdfirst_mix_sr96000-libpd: golden/libpd-sr96000/cps_j24_vdfirst_mix_sr96000.out
	exact $@ $^
	trace $@ $^

cps_j24_vdfirst_mix_sr96000-pdlang: golden/libpd-sr96000/cps_j24_vdfirst_mix_sr96000.out
	snr $@ $^ 164.1
	trace $@ $^

cps_j24_vdfirst_mix_sr96000-hvcc: golden/hvcc-sr96000/cps_j24_vdfirst_mix_sr96000.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_o1_plain-libpd cps_o1_plain-pdlang: golden/libpd/cps_o1_plain.out
	exact $@ $^
	trace $@ $^

cps_o1_plain-hvcc: golden/hvcc/cps_o1_plain.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_o2_fanin3-libpd cps_o2_fanin3-pdlang: golden/libpd/cps_o2_fanin3.out
	exact $@ $^
	trace $@ $^

cps_o2_fanin3-hvcc: golden/hvcc/cps_o2_fanin3.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_o3_mul_dac-libpd cps_o3_mul_dac-pdlang: golden/libpd/cps_o3_mul_dac.out
	exact $@ $^
	trace $@ $^

cps_o3_mul_dac-hvcc: golden/hvcc/cps_o3_mul_dac.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_o4_negzero-libpd cps_o4_negzero-pdlang: golden/libpd/cps_o4_negzero.out
	exact $@ $^
	trace $@ $^

cps_o4_negzero-hvcc: golden/hvcc/cps_o4_negzero.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_o5_negzero_fanin-libpd cps_o5_negzero_fanin-pdlang: golden/libpd/cps_o5_negzero_fanin.out
	exact $@ $^
	trace $@ $^

cps_o5_negzero_fanin-hvcc: golden/hvcc/cps_o5_negzero_fanin.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_o5_negzero_fanin_sr44100-libpd cps_o5_negzero_fanin_sr44100-pdlang: golden/libpd-sr44100/cps_o5_negzero_fanin_sr44100.out
	exact $@ $^
	trace $@ $^

cps_o5_negzero_fanin_sr44100-hvcc: golden/hvcc-sr44100/cps_o5_negzero_fanin_sr44100.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_o6_negzero_osc-libpd cps_o6_negzero_osc-pdlang: golden/libpd/cps_o6_negzero_osc.out
	exact $@ $^
	trace $@ $^

cps_o6_negzero_osc-hvcc: golden/hvcc/cps_o6_negzero_osc.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_k1_cancel_order_a-libpd cps_k1_cancel_order_a-pdlang: golden/libpd/cps_k1_cancel_order_a.out
	exact $@ $^
	trace $@ $^

cps_k1_cancel_order_a-hvcc: golden/hvcc/cps_k1_cancel_order_a.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_k2_cancel_order_b-libpd cps_k2_cancel_order_b-pdlang: golden/libpd/cps_k2_cancel_order_b.out
	exact $@ $^
	trace $@ $^

cps_k2_cancel_order_b-hvcc: golden/hvcc/cps_k2_cancel_order_b.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_k3_right_only_negzero-libpd cps_k3_right_only_negzero-pdlang: golden/libpd/cps_k3_right_only_negzero.out
	exact $@ $^
	trace $@ $^

cps_k3_right_only_negzero-hvcc: golden/hvcc/cps_k3_right_only_negzero.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_k3_right_only_negzero_sr96000-libpd cps_k3_right_only_negzero_sr96000-pdlang: golden/libpd-sr96000/cps_k3_right_only_negzero_sr96000.out
	exact $@ $^
	trace $@ $^

cps_k3_right_only_negzero_sr96000-hvcc: golden/hvcc-sr96000/cps_k3_right_only_negzero_sr96000.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_k5_min_negzero_mix-libpd cps_k5_min_negzero_mix-pdlang: golden/libpd/cps_k5_min_negzero_mix.out
	exact $@ $^
	trace $@ $^

cps_k5_min_negzero_mix-hvcc: golden/hvcc/cps_k5_min_negzero_mix.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_verbatim_test-line-libpd cps_verbatim_test-line-pdlang: golden/libpd/cps_verbatim_test-line.out
	exact $@ $^
	trace $@ $^

cps_verbatim_test-line-hvcc: golden/hvcc/cps_verbatim_test-line.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_verbatim_test-line_sr44100-libpd cps_verbatim_test-line_sr44100-pdlang: golden/libpd-sr44100/cps_verbatim_test-line_sr44100.out
	exact $@ $^
	trace $@ $^

cps_verbatim_test-line_sr44100-hvcc: golden/hvcc-sr44100/cps_verbatim_test-line_sr44100.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_p1-del-midblock-libpd cps_p1-del-midblock-pdlang: golden/libpd/cps_p1-del-midblock.out
	exact $@ $^
	trace $@ $^

cps_p1-del-midblock-hvcc: golden/hvcc/cps_p1-del-midblock.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_p2-del-boundary-chain-libpd cps_p2-del-boundary-chain-pdlang: golden/libpd/cps_p2-del-boundary-chain.out
	exact $@ $^
	trace $@ $^

cps_p2-del-boundary-chain-hvcc: golden/hvcc/cps_p2-del-boundary-chain.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_p2-del-boundary-chain_sr96000-libpd cps_p2-del-boundary-chain_sr96000-pdlang: golden/libpd-sr96000/cps_p2-del-boundary-chain_sr96000.out
	exact $@ $^
	trace $@ $^

cps_p2-del-boundary-chain_sr96000-hvcc: golden/hvcc-sr96000/cps_p2-del-boundary-chain_sr96000.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_p3-retarget-stop-0ms-libpd cps_p3-retarget-stop-0ms-pdlang: golden/libpd/cps_p3-retarget-stop-0ms.out
	exact $@ $^
	trace $@ $^

cps_p3-retarget-stop-0ms-hvcc: golden/hvcc/cps_p3-retarget-stop-0ms.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_p4-trigger-order-libpd cps_p4-trigger-order-pdlang: golden/libpd/cps_p4-trigger-order.out
	exact $@ $^
	trace $@ $^

cps_p4-trigger-order-hvcc: golden/hvcc/cps_p4-trigger-order.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_p5-dollar-del-float-libpd cps_p5-dollar-del-float-pdlang: golden/libpd/cps_p5-dollar-del-float.out
	exact $@ $^
	trace $@ $^

cps_p5-dollar-del-float-hvcc: golden/hvcc/cps_p5-dollar-del-float.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_p6-phasor-retarget-phase-libpd cps_p6-phasor-retarget-phase-pdlang: golden/libpd/cps_p6-phasor-retarget-phase.out
	exact $@ $^
	trace $@ $^

cps_p6-phasor-retarget-phase-hvcc: golden/hvcc/cps_p6-phasor-retarget-phase.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_p7-del-retrigger-libpd cps_p7-del-retrigger-pdlang: golden/libpd/cps_p7-del-retrigger.out
	exact $@ $^
	trace $@ $^

cps_p7-del-retrigger-hvcc: golden/hvcc/cps_p7-del-retrigger.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_q1_two_lines-libpd cps_q1_two_lines-pdlang: golden/libpd/cps_q1_two_lines.out
	exact $@ $^
	trace $@ $^

cps_q1_two_lines-hvcc: golden/hvcc/cps_q1_two_lines.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_q2_env_osc_stop-libpd cps_q2_env_osc_stop-pdlang: golden/libpd/cps_q2_env_osc_stop.out
	exact $@ $^
	trace $@ $^

cps_q2_env_osc_stop-hvcc: golden/hvcc/cps_q2_env_osc_stop.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_q3_dollar_phasor-libpd cps_q3_dollar_phasor-pdlang: golden/libpd/cps_q3_dollar_phasor.out
	exact $@ $^
	trace $@ $^

cps_q3_dollar_phasor-hvcc: golden/hvcc/cps_q3_dollar_phasor.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_q4_chain_into_sigphasor-libpd cps_q4_chain_into_sigphasor-pdlang: golden/libpd/cps_q4_chain_into_sigphasor.out
	exact $@ $^
	trace $@ $^

cps_q4_chain_into_sigphasor-hvcc: golden/hvcc/cps_q4_chain_into_sigphasor.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_d1_dac2-libpd cps_d1_dac2-pdlang: golden/libpd/cps_d1_dac2.out
	exact $@ $^
	trace $@ $^

cps_d1_dac2-hvcc: golden/hvcc/cps_d1_dac2.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_d2_dac21-libpd cps_d2_dac21-pdlang: golden/libpd/cps_d2_dac21.out
	exact $@ $^
	trace $@ $^

cps_d2_dac21-hvcc: golden/hvcc/cps_d2_dac21.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_d2_dac21_sr44100-libpd cps_d2_dac21_sr44100-pdlang: golden/libpd-sr44100/cps_d2_dac21_sr44100.out
	exact $@ $^
	trace $@ $^

cps_d2_dac21_sr44100-hvcc: golden/hvcc-sr44100/cps_d2_dac21_sr44100.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_d3_dac12_ident-libpd cps_d3_dac12_ident-pdlang: golden/libpd/cps_d3_dac12_ident.out
	exact $@ $^
	trace $@ $^

cps_d3_dac12_ident-hvcc: golden/hvcc/cps_d3_dac12_ident.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_d4_dac21_fanin-libpd cps_d4_dac21_fanin-pdlang: golden/libpd/cps_d4_dac21_fanin.out
	exact $@ $^
	trace $@ $^

cps_d4_dac21_fanin-hvcc: golden/hvcc/cps_d4_dac21_fanin.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_d5_dac2_negzero-libpd cps_d5_dac2_negzero-pdlang: golden/libpd/cps_d5_dac2_negzero.out
	exact $@ $^
	trace $@ $^

cps_d5_dac2_negzero-hvcc: golden/hvcc/cps_d5_dac2_negzero.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_s1_sig_set_del-libpd cps_s1_sig_set_del-pdlang: golden/libpd/cps_s1_sig_set_del.out
	exact $@ $^
	trace $@ $^

cps_s1_sig_set_del-hvcc: golden/hvcc/cps_s1_sig_set_del.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_s2_osc_freq_del-libpd cps_s2_osc_freq_del-pdlang: golden/libpd/cps_s2_osc_freq_del.out
	exact $@ $^
	trace $@ $^

cps_s2_osc_freq_del-hvcc: golden/hvcc/cps_s2_osc_freq_del.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_s3_osc_phase-libpd cps_s3_osc_phase-pdlang: golden/libpd/cps_s3_osc_phase.out
	exact $@ $^
	trace $@ $^

cps_s3_osc_phase-hvcc: golden/hvcc/cps_s3_osc_phase.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_s4_trigger_both-libpd cps_s4_trigger_both-pdlang: golden/libpd/cps_s4_trigger_both.out
	exact $@ $^
	trace $@ $^

cps_s4_trigger_both-hvcc: golden/hvcc/cps_s4_trigger_both.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_s5_filter-libpd cps_s5_filter-pdlang: golden/libpd/cps_s5_filter.out
	exact $@ $^
	trace $@ $^

cps_s5_filter-hvcc: golden/hvcc/cps_s5_filter.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_s6_osc_neg_list-libpd cps_s6_osc_neg_list-pdlang: golden/libpd/cps_s6_osc_neg_list.out
	exact $@ $^
	trace $@ $^

cps_s6_osc_neg_list-hvcc: golden/hvcc/cps_s6_osc_neg_list.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_s7_osc_freq_dac21-libpd cps_s7_osc_freq_dac21-pdlang: golden/libpd/cps_s7_osc_freq_dac21.out
	exact $@ $^
	trace $@ $^

cps_s7_osc_freq_dac21-hvcc: golden/hvcc/cps_s7_osc_freq_dac21.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_mono_m1_dac1_sig-libpd cps_mono_m1_dac1_sig-pdlang: golden/libpd/cps_mono_m1_dac1_sig.out
	exact $@ $^
	trace $@ $^

cps_mono_m1_dac1_sig-hvcc: golden/hvcc/cps_mono_m1_dac1_sig.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_mono_m2_dac1_osc-libpd cps_mono_m2_dac1_osc-pdlang: golden/libpd/cps_mono_m2_dac1_osc.out
	exact $@ $^
	trace $@ $^

cps_mono_m2_dac1_osc-hvcc: golden/hvcc/cps_mono_m2_dac1_osc.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_mono_m2_dac1_osc_sr96000-libpd cps_mono_m2_dac1_osc_sr96000-pdlang: golden/libpd-sr96000/cps_mono_m2_dac1_osc_sr96000.out
	exact $@ $^
	trace $@ $^

cps_mono_m2_dac1_osc_sr96000-hvcc: golden/hvcc-sr96000/cps_mono_m2_dac1_osc_sr96000.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_f1_osc_fracarg_finding-libpd cps_f1_osc_fracarg_finding-pdlang: golden/libpd/cps_f1_osc_fracarg_finding.out
	exact $@ $^
	trace $@ $^

cps_f1_osc_fracarg_finding-hvcc: golden/hvcc/cps_f1_osc_fracarg_finding.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_r1_dac2_sigdel-libpd cps_r1_dac2_sigdel-pdlang: golden/libpd/cps_r1_dac2_sigdel.out
	exact $@ $^
	trace $@ $^

cps_r1_dac2_sigdel-hvcc: golden/hvcc/cps_r1_dac2_sigdel.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_r2_dac21_freq0-libpd cps_r2_dac21_freq0-pdlang: golden/libpd/cps_r2_dac21_freq0.out
	exact $@ $^
	trace $@ $^

cps_r2_dac21_freq0-hvcc: golden/hvcc/cps_r2_dac21_freq0.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_r3_osc_phase_wrap-libpd cps_r3_osc_phase_wrap-pdlang: golden/libpd/cps_r3_osc_phase_wrap.out
	exact $@ $^
	trace $@ $^

cps_r3_osc_phase_wrap-hvcc: golden/hvcc/cps_r3_osc_phase_wrap.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_r4_sig_bp_step-libpd cps_r4_sig_bp_step-pdlang: golden/libpd/cps_r4_sig_bp_step.out
	exact $@ $^
	trace $@ $^

cps_r4_sig_bp_step-hvcc: golden/hvcc/cps_r4_sig_bp_step.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_r5_dac1_mono_osc-libpd cps_r5_dac1_mono_osc-pdlang: golden/libpd/cps_r5_dac1_mono_osc.out
	exact $@ $^
	trace $@ $^

cps_r5_dac1_mono_osc-hvcc: golden/hvcc/cps_r5_dac1_mono_osc.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_r6_dac21_fanin_negzero-libpd cps_r6_dac21_fanin_negzero-pdlang: golden/libpd/cps_r6_dac21_fanin_negzero.out
	exact $@ $^
	trace $@ $^

cps_r6_dac21_fanin_negzero-hvcc: golden/hvcc/cps_r6_dac21_fanin_negzero.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_r6_dac21_fanin_negzero_sr44100-libpd cps_r6_dac21_fanin_negzero_sr44100-pdlang: golden/libpd-sr44100/cps_r6_dac21_fanin_negzero_sr44100.out
	exact $@ $^
	trace $@ $^

cps_r6_dac21_fanin_negzero_sr44100-hvcc: golden/hvcc-sr44100/cps_r6_dac21_fanin_negzero_sr44100.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_tc1-libpd cps_tc1-pdlang: golden/libpd/cps_tc1.out
	exact $@ $^
	trace $@ $^

cps_tc1-hvcc: golden/hvcc/cps_tc1.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_tc2-libpd cps_tc2-pdlang: golden/libpd/cps_tc2.out
	exact $@ $^
	trace $@ $^

cps_tc2-hvcc: golden/hvcc/cps_tc2.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_tc3-libpd cps_tc3-pdlang: golden/libpd/cps_tc3.out
	exact $@ $^
	trace $@ $^

cps_tc3-hvcc: golden/hvcc/cps_tc3.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_tc4-libpd cps_tc4-pdlang: golden/libpd/cps_tc4.out
	exact $@ $^
	trace $@ $^

cps_tc4-hvcc: golden/hvcc/cps_tc4.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_tc5-libpd cps_tc5-pdlang: golden/libpd/cps_tc5.out
	exact $@ $^
	trace $@ $^

cps_tc5-hvcc: golden/hvcc/cps_tc5.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_tc5_sr44100-libpd cps_tc5_sr44100-pdlang: golden/libpd-sr44100/cps_tc5_sr44100.out
	exact $@ $^
	trace $@ $^

cps_tc5_sr44100-hvcc: golden/hvcc-sr44100/cps_tc5_sr44100.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_tc6-libpd cps_tc6-pdlang: golden/libpd/cps_tc6.out
	exact $@ $^
	trace $@ $^

cps_tc6-hvcc: golden/hvcc/cps_tc6.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_tc7-libpd cps_tc7-pdlang: golden/libpd/cps_tc7.out
	exact $@ $^
	trace $@ $^

cps_tc7-hvcc: golden/hvcc/cps_tc7.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_tc8-libpd cps_tc8-pdlang: golden/libpd/cps_tc8.out
	exact $@ $^
	trace-except $@ $^ 'a: multiply defined'

cps_tc8-hvcc: golden/hvcc/cps_tc8.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_tc12-libpd cps_tc12-pdlang: golden/libpd/cps_tc12.out
	exact $@ $^
	trace $@ $^

cps_tc12-hvcc: golden/hvcc/cps_tc12.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_tc13-libpd cps_tc13-pdlang: golden/libpd/cps_tc13.out
	exact $@ $^
	trace $@ $^

cps_tc13-hvcc: golden/hvcc/cps_tc13.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_tc14_order-libpd cps_tc14_order-pdlang: golden/libpd/cps_tc14_order.out
	exact $@ $^
	trace $@ $^

cps_tc14_order-hvcc: golden/hvcc/cps_tc14_order.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_sh1-libpd cps_sh1-pdlang: golden/libpd/cps_sh1.out
	exact $@ $^
	trace $@ $^

cps_sh1-hvcc: golden/hvcc/cps_sh1.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_sh1_sr96000-libpd cps_sh1_sr96000-pdlang: golden/libpd-sr96000/cps_sh1_sr96000.out
	exact $@ $^
	trace $@ $^

cps_sh1_sr96000-hvcc: golden/hvcc-sr96000/cps_sh1_sr96000.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_sh2-libpd cps_sh2-pdlang: golden/libpd/cps_sh2.out
	exact $@ $^
	trace $@ $^

cps_sh2-hvcc: golden/hvcc/cps_sh2.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_sh3-libpd cps_sh3-pdlang: golden/libpd/cps_sh3.out
	exact $@ $^
	trace $@ $^

cps_sh3-hvcc: golden/hvcc/cps_sh3.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_sh3_sr44100-libpd cps_sh3_sr44100-pdlang: golden/libpd-sr44100/cps_sh3_sr44100.out
	exact $@ $^
	trace $@ $^

cps_sh3_sr44100-hvcc: golden/hvcc-sr44100/cps_sh3_sr44100.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_mt1-libpd cps_mt1-pdlang: golden/libpd/cps_mt1.out
	exact $@ $^
	trace $@ $^

cps_mt1-hvcc: golden/hvcc/cps_mt1.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_mt2-libpd cps_mt2-pdlang: golden/libpd/cps_mt2.out
	exact $@ $^
	trace $@ $^

cps_mt2-hvcc: golden/hvcc/cps_mt2.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_mt3-libpd cps_mt3-pdlang: golden/libpd/cps_mt3.out
	exact $@ $^
	trace $@ $^

cps_mt3-hvcc: golden/hvcc/cps_mt3.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_mt4-libpd cps_mt4-pdlang: golden/libpd/cps_mt4.out
	exact $@ $^
	trace $@ $^

cps_mt4-hvcc: golden/hvcc/cps_mt4.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_x1_combo-libpd cps_x1_combo-pdlang: golden/libpd/cps_x1_combo.out
	exact $@ $^
	trace $@ $^

cps_x1_combo-hvcc: golden/hvcc/cps_x1_combo.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_x1_combo_sr96000-libpd cps_x1_combo_sr96000-pdlang: golden/libpd-sr96000/cps_x1_combo_sr96000.out
	exact $@ $^
	trace $@ $^

cps_x1_combo_sr96000-hvcc: golden/hvcc-sr96000/cps_x1_combo_sr96000.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_k1_catchfirst_twobus-libpd cps_k1_catchfirst_twobus-pdlang: golden/libpd/cps_k1_catchfirst_twobus.out
	exact $@ $^
	trace $@ $^

cps_k1_catchfirst_twobus-hvcc: golden/hvcc/cps_k1_catchfirst_twobus.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_k2_feedback_extthrows-libpd cps_k2_feedback_extthrows-pdlang: golden/libpd/cps_k2_feedback_extthrows.out
	exact $@ $^
	trace $@ $^

cps_k2_feedback_extthrows-hvcc: golden/hvcc/cps_k2_feedback_extthrows.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_k3_samphold_noise_negphasor-libpd cps_k3_samphold_noise_negphasor-pdlang: golden/libpd/cps_k3_samphold_noise_negphasor.out
	exact $@ $^
	trace $@ $^

cps_k3_samphold_noise_negphasor-hvcc: golden/hvcc/cps_k3_samphold_noise_negphasor.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_k5_mtof_mul_throw_samphold-libpd cps_k5_mtof_mul_throw_samphold-pdlang: golden/libpd/cps_k5_mtof_mul_throw_samphold.out
	exact $@ $^
	trace $@ $^

cps_k5_mtof_mul_throw_samphold-hvcc: golden/hvcc/cps_k5_mtof_mul_throw_samphold.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_k4_mtof_db_clamps-libpd cps_k4_mtof_db_clamps-pdlang: golden/libpd/cps_k4_mtof_db_clamps.out
	exact $@ $^
	trace $@ $^

cps_k4_mtof_db_clamps-hvcc: golden/hvcc/cps_k4_mtof_db_clamps.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_m1_overflow_nan-libpd cps_m1_overflow_nan-pdlang: golden/libpd/cps_m1_overflow_nan.out
	exact $@ $^
	trace $@ $^

cps_m1_overflow_nan-hvcc: golden/hvcc/cps_m1_overflow_nan.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_s1_fanout_line_same_cell-libpd cps_s1_fanout_line_same_cell-pdlang: golden/libpd/cps_s1_fanout_line_same_cell.out
	exact $@ $^
	trace $@ $^

cps_s1_fanout_line_same_cell-hvcc: golden/hvcc/cps_s1_fanout_line_same_cell.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_s2_binop_to_sig_osc-libpd cps_s2_binop_to_sig_osc-pdlang: golden/libpd/cps_s2_binop_to_sig_osc.out
	exact $@ $^
	trace $@ $^

cps_s2_binop_to_sig_osc-hvcc: golden/hvcc/cps_s2_binop_to_sig_osc.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_s3_b34_overflow_ok-libpd cps_s3_b34_overflow_ok-pdlang: golden/libpd/cps_s3_b34_overflow_ok.out
	exact $@ $^
	trace $@ $^

cps_s3_b34_overflow_ok-hvcc: golden/hvcc/cps_s3_b34_overflow_ok.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_l1_ftom_ramp-libpd cps_l1_ftom_ramp-pdlang: golden/libpd/cps_l1_ftom_ramp.out
	exact $@ $^
	trace $@ $^

cps_l1_ftom_ramp-hvcc: golden/hvcc/cps_l1_ftom_ramp.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_l1_ftom_ramp_sr44100-libpd cps_l1_ftom_ramp_sr44100-pdlang: golden/libpd-sr44100/cps_l1_ftom_ramp_sr44100.out
	exact $@ $^
	trace $@ $^

cps_l1_ftom_ramp_sr44100-hvcc: golden/hvcc-sr44100/cps_l1_ftom_ramp_sr44100.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_l1_ftom_ramp_sr96000-libpd cps_l1_ftom_ramp_sr96000-pdlang: golden/libpd-sr96000/cps_l1_ftom_ramp_sr96000.out
	exact $@ $^
	trace $@ $^

cps_l1_ftom_ramp_sr96000-hvcc: golden/hvcc-sr96000/cps_l1_ftom_ramp_sr96000.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_l2_powtodb_rmstodb-libpd cps_l2_powtodb_rmstodb-pdlang: golden/libpd/cps_l2_powtodb_rmstodb.out
	exact $@ $^
	trace $@ $^

cps_l2_powtodb_rmstodb-hvcc: golden/hvcc/cps_l2_powtodb_rmstodb.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_l2_powtodb_rmstodb_sr44100-libpd cps_l2_powtodb_rmstodb_sr44100-pdlang: golden/libpd-sr44100/cps_l2_powtodb_rmstodb_sr44100.out
	exact $@ $^
	trace $@ $^

cps_l2_powtodb_rmstodb_sr44100-hvcc: golden/hvcc-sr44100/cps_l2_powtodb_rmstodb_sr44100.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_l2_powtodb_rmstodb_sr96000-libpd cps_l2_powtodb_rmstodb_sr96000-pdlang: golden/libpd-sr96000/cps_l2_powtodb_rmstodb_sr96000.out
	exact $@ $^
	trace $@ $^

cps_l2_powtodb_rmstodb_sr96000-hvcc: golden/hvcc-sr96000/cps_l2_powtodb_rmstodb_sr96000.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_l3_nonpos_osc-libpd cps_l3_nonpos_osc-pdlang: golden/libpd/cps_l3_nonpos_osc.out
	exact $@ $^
	trace $@ $^

cps_l3_nonpos_osc-hvcc: golden/hvcc/cps_l3_nonpos_osc.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_l4_nonfinite_in-libpd cps_l4_nonfinite_in-pdlang: golden/libpd/cps_l4_nonfinite_in.out
	exact $@ $^
	trace $@ $^

cps_l4_nonfinite_in-hvcc: golden/hvcc/cps_l4_nonfinite_in.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_l5_denormal-libpd cps_l5_denormal-pdlang: golden/libpd/cps_l5_denormal.out
	exact $@ $^
	trace $@ $^

cps_l5_denormal-hvcc: golden/hvcc/cps_l5_denormal.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_l6_large-libpd cps_l6_large-pdlang: golden/libpd/cps_l6_large.out
	exact $@ $^
	trace $@ $^

cps_l6_large-hvcc: golden/hvcc/cps_l6_large.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_l7_clamp_zero-libpd cps_l7_clamp_zero-pdlang: golden/libpd/cps_l7_clamp_zero.out
	snr $@ $^ 302.0
	trace $@ $^

cps_l7_clamp_zero-hvcc: golden/hvcc/cps_l7_clamp_zero.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_l8_chain-libpd cps_l8_chain-pdlang: golden/libpd/cps_l8_chain.out
	exact $@ $^
	trace $@ $^

cps_l8_chain-hvcc: golden/hvcc/cps_l8_chain.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_q1_osc_loadbang_print-libpd cps_q1_osc_loadbang_print-pdlang: golden/libpd/cps_q1_osc_loadbang_print.out
	exact $@ $^
	trace $@ $^

cps_q1_osc_loadbang_print-hvcc: golden/hvcc/cps_q1_osc_loadbang_print.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_q2_line_env_print-libpd cps_q2_line_env_print-pdlang: golden/libpd/cps_q2_line_env_print.out
	exact $@ $^
	trace $@ $^

cps_q2_line_env_print-hvcc: golden/hvcc/cps_q2_line_env_print.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_q3b_print_only_unconnected_dac-libpd cps_q3b_print_only_unconnected_dac-pdlang: golden/libpd/cps_q3b_print_only_unconnected_dac.out
	exact $@ $^
	trace $@ $^

cps_q3b_print_only_unconnected_dac-hvcc: golden/hvcc/cps_q3b_print_only_unconnected_dac.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_q4_phasor_left_two_prints-libpd cps_q4_phasor_left_two_prints-pdlang: golden/libpd/cps_q4_phasor_left_two_prints.out
	exact $@ $^
	trace $@ $^

cps_q4_phasor_left_two_prints-hvcc: golden/hvcc/cps_q4_phasor_left_two_prints.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_p3_order_width_dac-libpd cps_p3_order_width_dac-pdlang: golden/libpd/cps_p3_order_width_dac.out
	exact $@ $^
	trace $@ $^

cps_p3_order_width_dac-hvcc: golden/hvcc/cps_p3_order_width_dac.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_k6_binop_fanout_sig-libpd cps_k6_binop_fanout_sig-pdlang: golden/libpd/cps_k6_binop_fanout_sig.out
	exact $@ $^
	trace $@ $^

cps_k6_binop_fanout_sig-hvcc: golden/hvcc/cps_k6_binop_fanout_sig.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_ctl41_s1_bus_to_sig_osc-libpd cps_ctl41_s1_bus_to_sig_osc-pdlang: golden/libpd/cps_ctl41_s1_bus_to_sig_osc.out
	exact $@ $^
	trace $@ $^

cps_ctl41_s1_bus_to_sig_osc-hvcc: golden/hvcc/cps_ctl41_s1_bus_to_sig_osc.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_ctl41_s1_bus_to_sig_osc_g44-libpd cps_ctl41_s1_bus_to_sig_osc_g44-pdlang: golden/libpd/cps_ctl41_s1_bus_to_sig_osc_g44.out
	exact $@ $^
	trace $@ $^

cps_ctl41_s1_bus_to_sig_osc_g44-hvcc: golden/hvcc/cps_ctl41_s1_bus_to_sig_osc_g44.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_ctl41_s1_bus_to_sig_osc_g44_sr44100-libpd cps_ctl41_s1_bus_to_sig_osc_g44_sr44100-pdlang: golden/libpd-sr44100/cps_ctl41_s1_bus_to_sig_osc_g44_sr44100.out
	exact $@ $^
	trace $@ $^

cps_ctl41_s1_bus_to_sig_osc_g44_sr44100-hvcc: golden/hvcc-sr44100/cps_ctl41_s1_bus_to_sig_osc_g44_sr44100.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_o1_mtof-libpd cps_o1_mtof-pdlang: golden/libpd/cps_o1_mtof.out
	exact $@ $^
	trace $@ $^

cps_o1_mtof-hvcc: golden/hvcc/cps_o1_mtof.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_o2_fm-libpd cps_o2_fm-pdlang: golden/libpd/cps_o2_fm.out
	exact $@ $^
	trace $@ $^

cps_o2_fm-hvcc: golden/hvcc/cps_o2_fm.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_o2_fm_sr44100-libpd cps_o2_fm_sr44100-pdlang: golden/libpd-sr44100/cps_o2_fm_sr44100.out
	exact $@ $^
	trace $@ $^

cps_o2_fm_sr44100-hvcc: golden/hvcc-sr44100/cps_o2_fm_sr44100.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_o2_fm_sr96000-libpd cps_o2_fm_sr96000-pdlang: golden/libpd-sr96000/cps_o2_fm_sr96000.out
	exact $@ $^
	trace $@ $^

cps_o2_fm_sr96000-hvcc: golden/hvcc-sr96000/cps_o2_fm_sr96000.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_o3_neg_hi-libpd cps_o3_neg_hi-pdlang: golden/libpd/cps_o3_neg_hi.out
	exact $@ $^
	trace $@ $^

cps_o3_neg_hi-hvcc: golden/hvcc/cps_o3_neg_hi.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_o4_phasor_drv-libpd cps_o4_phasor_drv-pdlang: golden/libpd/cps_o4_phasor_drv.out
	exact $@ $^
	trace $@ $^

cps_o4_phasor_drv-hvcc: golden/hvcc/cps_o4_phasor_drv.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_o5_phase_msg-libpd cps_o5_phase_msg-pdlang: golden/libpd/cps_o5_phase_msg.out
	exact $@ $^
	trace $@ $^

cps_o5_phase_msg-hvcc: golden/hvcc/cps_o5_phase_msg.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_o5_phase_msg_sr44100-libpd cps_o5_phase_msg_sr44100-pdlang: golden/libpd-sr44100/cps_o5_phase_msg_sr44100.out
	exact $@ $^
	trace $@ $^

cps_o5_phase_msg_sr44100-hvcc: golden/hvcc-sr44100/cps_o5_phase_msg_sr44100.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_o5_phase_msg_sr96000-libpd cps_o5_phase_msg_sr96000-pdlang: golden/libpd-sr96000/cps_o5_phase_msg_sr96000.out
	exact $@ $^
	trace $@ $^

cps_o5_phase_msg_sr96000-hvcc: golden/hvcc-sr96000/cps_o5_phase_msg_sr96000.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_o6_sig0-libpd cps_o6_sig0-pdlang: golden/libpd/cps_o6_sig0.out
	exact $@ $^
	trace $@ $^

cps_o6_sig0-hvcc: golden/hvcc/cps_o6_sig0.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_o7_noise_fan-libpd cps_o7_noise_fan-pdlang: golden/libpd/cps_o7_noise_fan.out
	exact $@ $^
	trace $@ $^

cps_o7_noise_fan-hvcc: golden/hvcc/cps_o7_noise_fan.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_j41s_bus_log2_chain-libpd cps_j41s_bus_log2_chain-pdlang: golden/libpd/cps_j41s_bus_log2_chain.out
	exact $@ $^
	trace $@ $^

cps_j41s_bus_log2_chain-hvcc: golden/hvcc/cps_j41s_bus_log2_chain.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_j41s_bus_log2_chain_sr44100-libpd cps_j41s_bus_log2_chain_sr44100-pdlang: golden/libpd-sr44100/cps_j41s_bus_log2_chain_sr44100.out
	exact $@ $^
	trace $@ $^

cps_j41s_bus_log2_chain_sr44100-hvcc: golden/hvcc-sr44100/cps_j41s_bus_log2_chain_sr44100.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_j41s_bus_log2_chain_sr96000-libpd cps_j41s_bus_log2_chain_sr96000-pdlang: golden/libpd-sr96000/cps_j41s_bus_log2_chain_sr96000.out
	exact $@ $^
	trace $@ $^

cps_j41s_bus_log2_chain_sr96000-hvcc: golden/hvcc-sr96000/cps_j41s_bus_log2_chain_sr96000.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_j42s_osc_cascade_fanin-libpd cps_j42s_osc_cascade_fanin-pdlang: golden/libpd/cps_j42s_osc_cascade_fanin.out
	exact $@ $^
	trace $@ $^

cps_j42s_osc_cascade_fanin-hvcc: golden/hvcc/cps_j42s_osc_cascade_fanin.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_j42s_osc_cascade_fanin_sr44100-libpd cps_j42s_osc_cascade_fanin_sr44100-pdlang: golden/libpd-sr44100/cps_j42s_osc_cascade_fanin_sr44100.out
	exact $@ $^
	trace $@ $^

cps_j42s_osc_cascade_fanin_sr44100-hvcc: golden/hvcc-sr44100/cps_j42s_osc_cascade_fanin_sr44100.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_j42s_osc_cascade_fanin_sr96000-libpd cps_j42s_osc_cascade_fanin_sr96000-pdlang: golden/libpd-sr96000/cps_j42s_osc_cascade_fanin_sr96000.out
	exact $@ $^
	trace $@ $^

cps_j42s_osc_cascade_fanin_sr96000-hvcc: golden/hvcc-sr96000/cps_j42s_osc_cascade_fanin_sr96000.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_s62a_sub_gain-libpd cps_s62a_sub_gain-pdlang: golden/libpd/cps_s62a_sub_gain.out
	exact $@ $^
	trace $@ $^

cps_s62a_sub_gain-hvcc: golden/hvcc/cps_s62a_sub_gain.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_s62b_nested_fanin-libpd cps_s62b_nested_fanin-pdlang: golden/libpd/cps_s62b_nested_fanin.out
	exact $@ $^
	trace $@ $^

cps_s62b_nested_fanin-hvcc: golden/hvcc/cps_s62b_nested_fanin.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_s62c_sub_sources-libpd cps_s62c_sub_sources-pdlang: golden/libpd/cps_s62c_sub_sources.out
	exact $@ $^
	trace $@ $^

cps_s62c_sub_sources-hvcc: golden/hvcc/cps_s62c_sub_sources.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_s62d_sub_filter-libpd cps_s62d_sub_filter-pdlang: golden/libpd/cps_s62d_sub_filter.out
	exact $@ $^
	trace $@ $^

cps_s62d_sub_filter-hvcc: golden/hvcc/cps_s62d_sub_filter.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_herr32_e_edge-libpd cps_herr32_e_edge-pdlang: golden/libpd/cps_herr32_e_edge.out
	exact $@ $^
	trace-except $@ $^ 'audio signal outlet connected to nonsignal inlet'

cps_herr32_e_edge-hvcc: golden/hvcc/cps_herr32_e_edge.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_j72c_sig_into_delread_default-libpd cps_j72c_sig_into_delread_default-pdlang: golden/libpd/cps_j72c_sig_into_delread_default.out
	exact $@ $^
	trace-except $@ $^ 'audio signal outlet connected to nonsignal inlet'

cps_j72c_sig_into_delread_default-hvcc: golden/hvcc/cps_j72c_sig_into_delread_default.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_r50_07_tabread_in_queue-libpd cps_r50_07_tabread_in_queue-pdlang: golden/libpd/cps_r50_07_tabread_in_queue.out
	exact $@ $^
	trace $@ $^

cps_r50_07_tabread_in_queue-hvcc: golden/hvcc/cps_r50_07_tabread_in_queue.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_pc223e_n8_sig-libpd cps_pc223e_n8_sig-pdlang: golden/libpd/cps_pc223e_n8_sig.out
	exact $@ $^
	trace $@ $^

cps_pc223e_n8_sig-hvcc: golden/hvcc/cps_pc223e_n8_sig.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_pc223f_twice_sig-libpd cps_pc223f_twice_sig-pdlang: golden/libpd/cps_pc223f_twice_sig.out
	exact $@ $^
	trace $@ $^

cps_pc223f_twice_sig-hvcc: golden/hvcc/cps_pc223f_twice_sig.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_pc223g_n8_both-libpd cps_pc223g_n8_both-pdlang: golden/libpd/cps_pc223g_n8_both.out
	exact $@ $^
	trace $@ $^

cps_pc223g_n8_both-hvcc: golden/hvcc/cps_pc223g_n8_both.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_p314s_hv_pack_list_sig-libpd cps_p314s_hv_pack_list_sig-pdlang:
	refused $@ $^ '`pack` (object 2): value computation is not modelled by the static loadbang schedule'

cps_p314s_hv_pack_list_sig-hvcc: golden/hvcc/cps_p314s_hv_pack_list_sig.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_p314t_hv_pack_list_osc-libpd cps_p314t_hv_pack_list_osc-pdlang: golden/libpd/cps_p314t_hv_pack_list_osc.out
	exact $@ $^
	trace $@ $^

cps_p314t_hv_pack_list_osc-hvcc: golden/hvcc/cps_p314t_hv_pack_list_osc.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_p314u_hv_pack_list_mul_right-libpd cps_p314u_hv_pack_list_mul_right-pdlang:
	refused $@ $^ '`pack` (object 2): value computation is not modelled by the static loadbang schedule'

cps_p314u_hv_pack_list_mul_right-hvcc: golden/hvcc/cps_p314u_hv_pack_list_mul_right.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_p316t_hv_append_list_sig-libpd cps_p316t_hv_append_list_sig-pdlang:
	refused $@ $^ '`list` (object 2): value computation is not modelled by the static loadbang schedule'

cps_p316t_hv_append_list_sig-hvcc: golden/hvcc/cps_p316t_hv_append_list_sig.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_p325a_tc_recv-libpd: golden/libpd/cps_p325a_tc_recv.out
	exact $@ $^
	trace $@ $^

cps_p325a_tc_recv-pdlang: golden/libpd/cps_p325a_tc_recv.out
	snr $@ $^ 162.8
	trace $@ $^

cps_p325a_tc_recv-hvcc: golden/hvcc/cps_p325a_tc_recv.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_p325b_tc_send-libpd: golden/libpd/cps_p325b_tc_send.out
	exact $@ $^
	trace $@ $^

cps_p325b_tc_send-pdlang: golden/libpd/cps_p325b_tc_send.out
	snr $@ $^ 162.8
	trace $@ $^

cps_p325b_tc_send-hvcc: golden/hvcc/cps_p325b_tc_send.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_p325c_sr_recv-libpd: golden/libpd/cps_p325c_sr_recv.out
	exact $@ $^
	trace $@ $^

cps_p325c_sr_recv-pdlang: golden/libpd/cps_p325c_sr_recv.out
	snr $@ $^ 162.8
	trace $@ $^

cps_p325c_sr_recv-hvcc: golden/hvcc/cps_p325c_sr_recv.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_p325d_sr_send-libpd: golden/libpd/cps_p325d_sr_send.out
	exact $@ $^
	trace $@ $^

cps_p325d_sr_send-pdlang: golden/libpd/cps_p325d_sr_send.out
	snr $@ $^ 162.8
	trace $@ $^

cps_p325d_sr_send-hvcc: golden/hvcc/cps_p325d_sr_send.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_p325e_tc_loop-libpd cps_p325e_tc_loop-pdlang: golden/libpd/cps_p325e_tc_loop.out
	exact $@ $^
	trace $@ $^

cps_p325e_tc_loop-hvcc: golden/hvcc/cps_p325e_tc_loop.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_p325f_tc_free-libpd: golden/libpd/cps_p325f_tc_free.out
	exact $@ $^
	trace $@ $^

cps_p325f_tc_free-pdlang: golden/libpd/cps_p325f_tc_free.out
	snr $@ $^ 162.8
	trace $@ $^

cps_p325f_tc_free-hvcc: golden/hvcc/cps_p325f_tc_free.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_p325g_dollar_root-libpd cps_p325g_dollar_root-pdlang: golden/libpd/cps_p325g_dollar_root.out
	exact $@ $^
	trace $@ $^

cps_p325g_dollar_root-hvcc: golden/hvcc/cps_p325g_dollar_root.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_p325h_dollar_sub-libpd: golden/libpd/cps_p325h_dollar_sub.out
	exact $@ $^
	trace $@ $^

cps_p325h_dollar_sub-pdlang: golden/libpd/cps_p325h_dollar_sub.out
	snr $@ $^ 165.0
	trace $@ $^

cps_p325h_dollar_sub-hvcc: golden/hvcc/cps_p325h_dollar_sub.out
	exact $@ $^
	trace $@ $^
	fma $@ $^

cps_ds24_delay_sub_sr_root-libpd cps_ds24_delay_sub_sr_root-pdlang: golden/libpd/cps_ds24_delay_sub_sr_root.out
	exact $@ $^
	trace $@ $^

cps_ds24_delay_sub_sr_root-hvcc: golden/hvcc/cps_ds24_delay_sub_sr_root.out
	exact $@ $^
	trace $@ $^
	fma $@ $^
