# The block units (`fft~`, `ifft~`, `rfft~`, `rifft~`, `framp~`: lower/unit.rs) and reblocked canvases (`block~ N
# [overlap]` in a sub-patch: lower/unit/region.rs) in libpd and pdlang mode. One rule per patch, or per patch and mode
# where the checks differ. A row is `exact` where it matches Pd's samples bit for bit; a row below that has an `snr`
# bar, its measured dB rounded down to 0.01 (never below 120), and its `tests/deviations.tsv` line: pdlang mode runs
# the transforms in binary32 (`fft-float`, docs/DESIGN-compat.md), and a binary64 transform that is not Ooura's own
# differs from libpd's in an ulp of results that cancel to near zero (docs/DESIGN-block-unit.md). Every row's print
# trace is line-exact. hvcc mode refuses the units and has no row here.

# The arguments of this file's patches (tools/cases.py, tests/README.md "Arguments"), each written only where it
# deviates from the default.
HOST_BLOCKS.blockunit := 37 32 480
HOST_BLOCKS.p243k_hostfreq := 37 32 480

# p243: fft~ / ifft~ over the 64-point tick: a sine between bins, fft -> ifft (gain 1/64), a signal in the imaginary
# inlet, the inverse of a ramp and a sine spectrum, a Hann-windowed sine, both outlets on both channels, the tap (an
# osc~ into the unit and the dac~), two units in series (levels 0 and 1), the unit inside a delwrite~ / delread~ loop of
# 128 samples, a sig~ constant, a host message ([r fq], p243k_hostfreq.events) and a metro driving the osc~ frequency
# into the unit, and a float (a message box) on the left inlet
p243a_fftosc-libpd: golden/libpd/p243a_fftosc.out
	exact $@ $^
	trace $@ $^

p243a_fftosc-pdlang: golden/libpd/p243a_fftosc.out
	snr $@ $^ 140.12
	trace $@ $^

p243b_roundtrip-libpd: golden/libpd/p243b_roundtrip.out
	exact $@ $^
	trace $@ $^

p243b_roundtrip-pdlang: golden/libpd/p243b_roundtrip.out
	snr $@ $^ 138.02
	trace $@ $^

p243c_imag-libpd: golden/libpd/p243c_imag.out
	exact $@ $^
	trace $@ $^

p243c_imag-pdlang: golden/libpd/p243c_imag.out
	snr $@ $^ 139.47
	trace $@ $^

p243d_ifftspec-libpd: golden/libpd/p243d_ifftspec.out
	exact $@ $^
	trace $@ $^

p243d_ifftspec-pdlang: golden/libpd/p243d_ifftspec.out
	snr $@ $^ 144.25
	trace $@ $^

p243e_hann-libpd: golden/libpd/p243e_hann.out
	snr $@ $^ 267.45
	trace $@ $^

p243e_hann-pdlang: golden/libpd/p243e_hann.out
	snr $@ $^ 140.28
	trace $@ $^

p243f_both-libpd: golden/libpd/p243f_both.out
	exact $@ $^
	trace $@ $^

p243f_both-pdlang: golden/libpd/p243f_both.out
	snr $@ $^ 138.26
	trace $@ $^

p243g_fanout-libpd: golden/libpd/p243g_fanout.out
	exact $@ $^
	trace $@ $^

p243g_fanout-pdlang: golden/libpd/p243g_fanout.out
	snr $@ $^ 140.50
	trace $@ $^

p243h_series-libpd: golden/libpd/p243h_series.out
	snr $@ $^ 304.48
	trace $@ $^

p243h_series-pdlang: golden/libpd/p243h_series.out
	snr $@ $^ 136.98
	trace $@ $^

p243i_delayloop-libpd: golden/libpd/p243i_delayloop.out
	exact $@ $^
	trace $@ $^

p243i_delayloop-pdlang: golden/libpd/p243i_delayloop.out
	snr $@ $^ 140.52
	trace $@ $^

p243j_sigconst-libpd: golden/libpd/p243j_sigconst.out
	snr $@ $^ 294.08
	trace $@ $^

p243j_sigconst-pdlang: golden/libpd/p243j_sigconst.out
	snr $@ $^ 140.30
	trace $@ $^

p243k_hostfreq-libpd: golden/libpd/p243k_hostfreq.out
	snr $@ $^ 309.83
	trace $@ $^

p243k_hostfreq-pdlang: golden/libpd/p243k_hostfreq.out
	snr $@ $^ 140.80
	trace $@ $^

p243l_metrofreq-libpd: golden/libpd/p243l_metrofreq.out
	exact $@ $^
	trace $@ $^

p243l_metrofreq-pdlang: golden/libpd/p243l_metrofreq.out
	snr $@ $^ 140.63
	trace $@ $^

p243m_floatleft-libpd: golden/libpd/p243m_floatleft.out
	snr $@ $^ 294.08
	trace $@ $^

p243m_floatleft-pdlang: golden/libpd/p243m_floatleft.out
	snr $@ $^ 140.30
	trace $@ $^

# p244: rfft~ / rifft~ / framp~: the half spectrum of a sine, rfft~ -> rifft~ (gain 1/64), the inverse of a ramp and a
# sine half spectrum, the packed layout at bin 0 and bin 32, framp~ of an rfft~ (both outlets), of a faint spectrum
# (both sides of its `pow > 1e-19` test), of silence and of two oscillators, a spectral gain, a signal in the imaginary
# inlet, the pair inside a delwrite~ / delread~ loop of 128 samples, a host message into the osc~ frequency and a float
# on rifft~'s left inlet
p244a_rfftosc-libpd: golden/libpd/p244a_rfftosc.out
	exact $@ $^
	trace $@ $^

p244a_rfftosc-pdlang: golden/libpd/p244a_rfftosc.out
	snr $@ $^ 140.27
	trace $@ $^

p244b_roundtrip-libpd: golden/libpd/p244b_roundtrip.out
	snr $@ $^ 201.16
	trace $@ $^

p244b_roundtrip-pdlang: golden/libpd/p244b_roundtrip.out
	snr $@ $^ 138.02
	trace $@ $^

p244c_ifftspec-libpd: golden/libpd/p244c_ifftspec.out
	snr $@ $^ 322.74
	trace $@ $^

p244c_ifftspec-pdlang: golden/libpd/p244c_ifftspec.out
	snr $@ $^ 144.57
	trace $@ $^

p244d_packed-libpd: golden/libpd/p244d_packed.out
	snr $@ $^ 303.17
	trace $@ $^

p244d_packed-pdlang: golden/libpd/p244d_packed.out
	snr $@ $^ 147.96
	trace $@ $^

p244e_framp-libpd p244e_framp-pdlang: golden/libpd/p244e_framp.out
	snr $@ $^ 147.03
	trace $@ $^

p244f_frampfaint-libpd p244f_frampfaint-pdlang: golden/libpd/p244f_frampfaint.out
	snr $@ $^ 145.55
	trace $@ $^

p244g_frampsilent-libpd p244g_frampsilent-pdlang: golden/libpd/p244g_frampsilent.out
	exact $@ $^
	trace $@ $^

p244h_gain-libpd: golden/libpd/p244h_gain.out
	snr $@ $^ 209.10
	trace $@ $^

p244h_gain-pdlang: golden/libpd/p244h_gain.out
	snr $@ $^ 138.05
	trace $@ $^

p244i_imag-libpd: golden/libpd/p244i_imag.out
	snr $@ $^ 197.59
	trace $@ $^

p244i_imag-pdlang: golden/libpd/p244i_imag.out
	snr $@ $^ 141.08
	trace $@ $^

p244j_delayloop-libpd: golden/libpd/p244j_delayloop.out
	snr $@ $^ 176.93
	trace $@ $^

p244j_delayloop-pdlang: golden/libpd/p244j_delayloop.out
	snr $@ $^ 137.25
	trace $@ $^

p244k_hostfreq-libpd: golden/libpd/p244k_hostfreq.out
	snr $@ $^ 324.68
	trace $@ $^

p244k_hostfreq-pdlang: golden/libpd/p244k_hostfreq.out
	snr $@ $^ 140.80
	trace $@ $^

p244l_floatleft-libpd: golden/libpd/p244l_floatleft.out
	snr $@ $^ 188.59
	trace $@ $^

p244l_floatleft-pdlang: golden/libpd/p244l_floatleft.out
	snr $@ $^ 142.37
	trace $@ $^

p244m_frampdirect-libpd p244m_frampdirect-pdlang: golden/libpd/p244m_frampdirect.out
	snr $@ $^ 144.78
	trace $@ $^

p244n_twotone-libpd: golden/libpd/p244n_twotone.out
	snr $@ $^ 196.91
	trace $@ $^

p244n_twotone-pdlang: golden/libpd/p244n_twotone.out
	snr $@ $^ 137.98
	trace $@ $^

p244o_frampfloat-libpd p244o_frampfloat-pdlang: golden/libpd/p244o_frampfloat.out
	snr $@ $^ 147.67
	trace $@ $^

p244p_sweep-libpd p244p_sweep-pdlang: golden/libpd/p244p_sweep.out
	snr $@ $^ 190.13
	trace $@ $^

p244q_frampsigosc-libpd p244q_frampsigosc-pdlang: golden/libpd/p244q_frampsigosc.out
	snr $@ $^ 147.67
	trace $@ $^

p244r_frampsweepnoconst-libpd p244r_frampsweepnoconst-pdlang: golden/libpd/p244r_frampsweepnoconst.out
	snr $@ $^ 145.81
	trace $@ $^

# p280: reblocked canvases (`block~ N [overlap]` in a sub-patch: lower/unit/region.rs): a non-aligned osc~ through
# `block~ 256`, `1024` and `128` (the output N - 64 frames late), an osc~ and a phasor~ inside (state advancing N a
# run), `block~ 512 2`, `512 4` and `256 4` (overlap-add), two regions in series, two inlet~ and two outlet~, the region
# beside the direct osc~ on the other channel (the tap), a plain sub-patch inside the region and the region as an
# abstraction (`p280_region`)
p280a_pass256-libpd p280a_pass256-pdlang: golden/libpd/p280a_pass256.out
	exact $@ $^
	trace $@ $^

p280b_gain1024-libpd p280b_gain1024-pdlang: golden/libpd/p280b_gain1024.out
	exact $@ $^
	trace $@ $^

p280c_gain128-libpd p280c_gain128-pdlang: golden/libpd/p280c_gain128.out
	exact $@ $^
	trace $@ $^

p280d_innerosc-libpd p280d_innerosc-pdlang: golden/libpd/p280d_innerosc.out
	exact $@ $^
	trace $@ $^

p280e_innerphasor-libpd p280e_innerphasor-pdlang: golden/libpd/p280e_innerphasor.out
	exact $@ $^
	trace $@ $^

p280f_overlap2-libpd p280f_overlap2-pdlang: golden/libpd/p280f_overlap2.out
	exact $@ $^
	trace $@ $^

p280g_overlap4-libpd p280g_overlap4-pdlang: golden/libpd/p280g_overlap4.out
	exact $@ $^
	trace $@ $^

p280h_overlap4_256-libpd p280h_overlap4_256-pdlang: golden/libpd/p280h_overlap4_256.out
	exact $@ $^
	trace $@ $^

p280i_series-libpd p280i_series-pdlang: golden/libpd/p280i_series.out
	exact $@ $^
	trace $@ $^

p280j_twoio-libpd p280j_twoio-pdlang: golden/libpd/p280j_twoio.out
	exact $@ $^
	trace $@ $^

p280k_tap-libpd p280k_tap-pdlang: golden/libpd/p280k_tap.out
	exact $@ $^
	trace $@ $^

p280l_nestedplain-libpd p280l_nestedplain-pdlang: golden/libpd/p280l_nestedplain.out
	exact $@ $^
	trace $@ $^

p280m_abstraction-libpd p280m_abstraction-pdlang: golden/libpd/p280m_abstraction.out
	exact $@ $^
	trace $@ $^

# p283: the transforms over a reblocked canvas's block length (`fft~` / `ifft~` / `rfft~` / `rifft~` inside a `block~ N
# [overlap]` sub-patch: the inner graph cut around them, lower/unit/region.rs): rfft~ -> rifft~ (gain 1 / N) of a
# non-aligned osc~ at N = 512, 128 and 2048 (the output N - 64 frames late), `block~ 1024 4`, a spectral gain, the
# packed half spectrum straight to two outlet~s, fft~ -> ifft~ with a sig~ 0 imaginary input, two pairs in series, a
# noise~ read by the transform and directly (the tap), the region beside the direct osc~ and an outer 64-point rfft~ ->
# rifft~, and `block~ 512 2` with fft~ -> ifft~
p283a_rt512-libpd: golden/libpd/p283a_rt512.out
	snr $@ $^ 335.28
	trace $@ $^

p283a_rt512-pdlang: golden/libpd/p283a_rt512.out
	snr $@ $^ 136.82
	trace $@ $^

p283b_rt128-libpd: golden/libpd/p283b_rt128.out
	snr $@ $^ 200.34
	trace $@ $^

p283b_rt128-pdlang: golden/libpd/p283b_rt128.out
	snr $@ $^ 137.65
	trace $@ $^

p283c_rt2048-libpd: golden/libpd/p283c_rt2048.out
	snr $@ $^ 332.94
	trace $@ $^

p283c_rt2048-pdlang: golden/libpd/p283c_rt2048.out
	snr $@ $^ 135.62
	trace $@ $^

p283d_rt1024o4-libpd: golden/libpd/p283d_rt1024o4.out
	snr $@ $^ 330.89
	trace $@ $^

p283d_rt1024o4-pdlang: golden/libpd/p283d_rt1024o4.out
	snr $@ $^ 139.25
	trace $@ $^

p283e_gain512-libpd: golden/libpd/p283e_gain512.out
	snr $@ $^ 335.28
	trace $@ $^

p283e_gain512-pdlang: golden/libpd/p283e_gain512.out
	snr $@ $^ 136.82
	trace $@ $^

p283f_packed256-libpd: golden/libpd/p283f_packed256.out
	exact $@ $^
	trace $@ $^

p283f_packed256-pdlang: golden/libpd/p283f_packed256.out
	snr $@ $^ 139.02
	trace $@ $^

p283g_fftifft256-libpd: golden/libpd/p283g_fftifft256.out
	snr $@ $^ 335.19
	trace $@ $^

p283g_fftifft256-pdlang: golden/libpd/p283g_fftifft256.out
	snr $@ $^ 137.68
	trace $@ $^

p283h_series512-libpd: golden/libpd/p283h_series512.out
	snr $@ $^ 332.56
	trace $@ $^

p283h_series512-pdlang: golden/libpd/p283h_series512.out
	snr $@ $^ 132.82
	trace $@ $^

p283i_noise512-libpd: golden/libpd/p283i_noise512.out
	snr $@ $^ 192.55
	trace $@ $^

p283i_noise512-pdlang: golden/libpd/p283i_noise512.out
	snr $@ $^ 136.74
	trace $@ $^

p283j_beside-libpd: golden/libpd/p283j_beside.out
	snr $@ $^ 197.78
	trace $@ $^

p283j_beside-pdlang: golden/libpd/p283j_beside.out
	snr $@ $^ 136.82
	trace $@ $^

p283k_fft512o2-libpd: golden/libpd/p283k_fft512o2.out
	snr $@ $^ 332.33
	trace $@ $^

p283k_fft512o2-pdlang: golden/libpd/p283k_fft512o2.out
	snr $@ $^ 138.44
	trace $@ $^

# p284: `sqrt~`, `clip~`, `framp~` and `tabreceive~` over a reblocked canvas's block length: `sqrt~` of a squared signal
# and of one with negative samples, `clip~ -0.5 0.5` of a loud oscillator and `clip~` with no argument, `rfft~ ->
# framp~` at `block~ 512` and `1024 2` (frequency and amplitude out), `framp~` into `rifft~`, a 512-point Hann table at
# `block~ 512` and `1024` (zeros after its points), a table of 100 points at `block~ 256`, a `tabreceive~` with no
# argument, and a region beside a plain 64-sample canvas each holding a `tabreceive~` of one table
p284a_sqrt512-libpd p284a_sqrt512-pdlang: golden/libpd/p284a_sqrt512.out
	exact $@ $^
	trace $@ $^

p284b_sqrtneg256-libpd p284b_sqrtneg256-pdlang: golden/libpd/p284b_sqrtneg256.out
	exact $@ $^
	trace $@ $^

p284c_clip256-libpd p284c_clip256-pdlang: golden/libpd/p284c_clip256.out
	exact $@ $^
	trace $@ $^

p284d_clipnoarg-libpd p284d_clipnoarg-pdlang: golden/libpd/p284d_clipnoarg.out
	exact $@ $^
	trace $@ $^

p284e_framp512-libpd p284e_framp512-pdlang: golden/libpd/p284e_framp512.out
	snr $@ $^ 149.18
	trace $@ $^

p284f_framp1024o2-libpd p284f_framp1024o2-pdlang: golden/libpd/p284f_framp1024o2.out
	snr $@ $^ 147.32
	trace $@ $^

p284g_frampifft-libpd p284g_frampifft-pdlang: golden/libpd/p284g_frampifft.out
	snr $@ $^ 171.96
	trace $@ $^

p284h_tab512-libpd p284h_tab512-pdlang: golden/libpd/p284h_tab512.out
	exact $@ $^
	trace $@ $^

p284i_tab1024-libpd p284i_tab1024-pdlang: golden/libpd/p284i_tab1024.out
	exact $@ $^
	trace $@ $^

p284j_tab100-libpd p284j_tab100-pdlang: golden/libpd/p284j_tab100.out
	exact $@ $^
	trace $@ $^

p284k_tabnoarg-libpd p284k_tabnoarg-pdlang: golden/libpd/p284k_tabnoarg.out
	exact $@ $^
	trace $@ $^

p284l_tabboth-libpd p284l_tabboth-pdlang: golden/libpd/p284l_tabboth.out
	exact $@ $^
	trace $@ $^

p284m_clip1arg-libpd p284m_clip1arg-pdlang: golden/libpd/p284m_clip1arg.out
	exact $@ $^
	trace $@ $^

# p285: `expr~` and `tabsend~` over a reblocked canvas's block length: `expr~ 50 + 20 * log($v1)/log(10)` of a squared
# signal then `max~ 0` at `block~ 512`, two and three `$v` inlets, `block~ 1024 2` and `512 4`, a constant expression, a
# `;`-separated box with two outlets, a comparison with `abs`; a region's `inlet~ -> tabsend~` and `tabreceive~` of one
# table with the receiver sorted before and after the sender (the previous window's samples and the window's own), a
# table of 100 points in a block of 256, `block~ 512 2`, a table longer than the block, two receivers on both sides of
# the sender, and a sample `tabsend~` flushes to 0
p285a_exprlog512-libpd p285a_exprlog512-pdlang: golden/libpd/p285a_exprlog512.out
	snr $@ $^ 150.15
	trace $@ $^

p285b_expr2in-libpd p285b_expr2in-pdlang: golden/libpd/p285b_expr2in.out
	exact $@ $^
	trace $@ $^

p285c_expro2-libpd p285c_expro2-pdlang: golden/libpd/p285c_expro2.out
	exact $@ $^
	trace $@ $^

p285d_exprconst-libpd p285d_exprconst-pdlang: golden/libpd/p285d_exprconst.out
	exact $@ $^
	trace $@ $^

p285e_expr3in-libpd p285e_expr3in-pdlang: golden/libpd/p285e_expr3in.out
	exact $@ $^
	trace $@ $^

p285f_exprsemi-libpd p285f_exprsemi-pdlang: golden/libpd/p285f_exprsemi.out
	exact $@ $^
	trace $@ $^

p285g_exprsq512o4-libpd p285g_exprsq512o4-pdlang: golden/libpd/p285g_exprsq512o4.out
	exact $@ $^
	trace $@ $^

p285h_exprcmp128-libpd p285h_exprcmp128-pdlang: golden/libpd/p285h_exprcmp128.out
	exact $@ $^
	trace $@ $^

p285i_tabsend_recvfirst256-libpd p285i_tabsend_recvfirst256-pdlang: golden/libpd/p285i_tabsend_recvfirst256.out
	exact $@ $^
	trace $@ $^

p285j_tabsend_sendfirst256-libpd p285j_tabsend_sendfirst256-pdlang: golden/libpd/p285j_tabsend_sendfirst256.out
	exact $@ $^
	trace $@ $^

p285k_tabsend_short_recvfirst-libpd p285k_tabsend_short_recvfirst-pdlang: golden/libpd/p285k_tabsend_short_recvfirst.out
	exact $@ $^
	trace $@ $^

p285l_tabsend_short_sendfirst-libpd p285l_tabsend_short_sendfirst-pdlang: golden/libpd/p285l_tabsend_short_sendfirst.out
	exact $@ $^
	trace $@ $^

p285m_tabsend_o2_recvfirst-libpd p285m_tabsend_o2_recvfirst-pdlang: golden/libpd/p285m_tabsend_o2_recvfirst.out
	exact $@ $^
	trace $@ $^

p285n_tabsend_o2_sendfirst-libpd p285n_tabsend_o2_sendfirst-pdlang: golden/libpd/p285n_tabsend_o2_sendfirst.out
	exact $@ $^
	trace $@ $^

p285o_tabsend_long-libpd p285o_tabsend_long-pdlang: golden/libpd/p285o_tabsend_long.out
	exact $@ $^
	trace $@ $^

p285p_tabsend_tworeaders-libpd p285p_tabsend_tworeaders-pdlang: golden/libpd/p285p_tabsend_tworeaders.out
	exact $@ $^
	trace $@ $^

p285q_tabsend_flush-libpd p285q_tabsend_flush-pdlang: golden/libpd/p285q_tabsend_flush.out
	exact $@ $^
	trace $@ $^

# p307: signal -> control objects and `vd~` in a cut tick (`env~`, `threshold~`, `snapshot~` beside and after a region)
p307a_env_beside_region-libpd p307a_env_beside_region-pdlang: golden/libpd/p307a_env_beside_region.out
	exact $@ $^
	trace $@ $^

p307b_env_after_region-libpd p307b_env_after_region-pdlang: golden/libpd/p307b_env_after_region.out
	exact $@ $^
	trace $@ $^

p307c_env_after_transform-libpd: golden/libpd/p307c_env_after_transform.out
	snr $@ $^ 200.31
	trace $@ $^

p307c_env_after_transform-pdlang: golden/libpd/p307c_env_after_transform.out
	snr $@ $^ 137.55
	trace $@ $^

p307d_threshold_after_region-libpd p307d_threshold_after_region-pdlang: golden/libpd/p307d_threshold_after_region.out
	exact $@ $^
	trace $@ $^

p307e_snapshot_after_region-libpd p307e_snapshot_after_region-pdlang: golden/libpd/p307e_snapshot_after_region.out
	exact $@ $^
	trace $@ $^

p307f_vd_first_into_region-libpd: golden/libpd/p307f_vd_first_into_region.out
	exact $@ $^
	trace $@ $^

p307f_vd_first_into_region-pdlang: golden/libpd/p307f_vd_first_into_region.out
	snr $@ $^ 278.59
	trace $@ $^

p307g_vd_first_into_transform-libpd: golden/libpd/p307g_vd_first_into_transform.out
	snr $@ $^ 192.36
	trace $@ $^

p307g_vd_first_into_transform-pdlang: golden/libpd/p307g_vd_first_into_transform.out
	snr $@ $^ 137.45
	trace $@ $^

p307h_vd_moving_first_into_region-libpd: golden/libpd/p307h_vd_moving_first_into_region.out
	exact $@ $^
	trace $@ $^

p307h_vd_moving_first_into_region-pdlang: golden/libpd/p307h_vd_moving_first_into_region.out
	snr $@ $^ 157.39
	trace $@ $^

p307i_vd_writer_first_beside-libpd: golden/libpd/p307i_vd_writer_first_beside.out
	exact $@ $^
	trace $@ $^

p307i_vd_writer_first_beside-pdlang: golden/libpd/p307i_vd_writer_first_beside.out
	snr $@ $^ 156.73
	trace $@ $^

p307j_vd_block1_beside_transform-libpd: golden/libpd/p307j_vd_block1_beside_transform.out
	snr $@ $^ 198.91
	trace $@ $^

p307j_vd_block1_beside_transform-pdlang: golden/libpd/p307j_vd_block1_beside_transform.out
	snr $@ $^ 137.54
	trace $@ $^

p307k_env_and_vd_region-libpd: golden/libpd/p307k_env_and_vd_region.out
	exact $@ $^
	trace $@ $^

p307k_env_and_vd_region-pdlang: golden/libpd/p307k_env_and_vd_region.out
	snr $@ $^ 278.59
	trace $@ $^

# p309: what a reblocked canvas takes from load time (lower/unit/loadfix.rs): an argument-less `block~` a loadbang sets
# (overlap 1 and 4, through `s` / `r` and a `;` message), a load-time float into an argument-less `*~` and into `*~ 0.9`
# / `+~`, `tabsend~` / `tabreceive~` in a set-at-load canvas, the phase vocoder's load chain around `rfft~ -> rifft~`;
# and `rsqrt~` / `q8_rsqrt~` / `q8_sqrt~` in a region
p309a_set_load_o1-libpd p309a_set_load_o1-pdlang: golden/libpd/p309a_set_load_o1.out
	exact $@ $^
	trace $@ $^

p309b_set_load_o4-libpd p309b_set_load_o4-pdlang: golden/libpd/p309b_set_load_o4.out
	exact $@ $^
	trace $@ $^

p309c_set_send_recv-libpd p309c_set_send_recv-pdlang: golden/libpd/p309c_set_send_recv.out
	exact $@ $^
	trace $@ $^

p309d_set_semicolon-libpd p309d_set_semicolon-pdlang: golden/libpd/p309d_set_semicolon.out
	exact $@ $^
	trace $@ $^

p309e_load_float_mul-libpd p309e_load_float_mul-pdlang: golden/libpd/p309e_load_float_mul.out
	exact $@ $^
	trace $@ $^

p309f_load_float_args-libpd p309f_load_float_args-pdlang: golden/libpd/p309f_load_float_args.out
	exact $@ $^
	trace $@ $^

p309g_rsqrt_inside-libpd p309g_rsqrt_inside-pdlang: golden/libpd/p309g_rsqrt_inside.out
	snr $@ $^ 146.71
	trace $@ $^

p309h_set_tabsend-libpd p309h_set_tabsend-pdlang: golden/libpd/p309h_set_tabsend.out
	exact $@ $^
	trace $@ $^

p309i_pvoc_load-libpd: golden/libpd/p309i_pvoc_load.out
	snr $@ $^ 328.85
	trace $@ $^

p309i_pvoc_load-pdlang: golden/libpd/p309i_pvoc_load.out
	snr $@ $^ 139.45
	trace $@ $^

# p321: I04L's fft-analysis (`p321r_fft`; the region-control rows beside them are tests/cases/vanobj.mk's p318-p331): a
# `tabsend~` in a plain sub-canvas of a region with `rfft~` / `rifft~`, its `tabreceive~` before it (the ring,
# `p321s_ring`), beside a Hann `tabwrite~` set at load (`p321s_hann`), at `block~` 1024 4, 512 1, 1024 1, 2048 4, 256 1,
# 512 2, 1024 2 and 2048 2
p321c_i04_1024_4-libpd: golden/libpd/p321c_i04_1024_4.out
	snr $@ $^ 143.98
	trace $@ $^

p321c_i04_1024_4-pdlang: golden/libpd/p321c_i04_1024_4.out
	snr $@ $^ 123.00
	trace $@ $^

p321g_fft_512_1-libpd: golden/libpd/p321g_fft_512_1.out
	snr $@ $^ 141.98
	trace $@ $^

p321g_fft_512_1-pdlang: golden/libpd/p321g_fft_512_1.out
	snr $@ $^ 129.69
	trace $@ $^

p321l_fft_1024_1-libpd: golden/libpd/p321l_fft_1024_1.out
	snr $@ $^ 141.57
	trace $@ $^

p321l_fft_1024_1-pdlang: golden/libpd/p321l_fft_1024_1.out
	snr $@ $^ 127.42
	trace $@ $^

p321m_fft_2048_4-libpd: golden/libpd/p321m_fft_2048_4.out
	snr $@ $^ 143.42
	trace $@ $^

p321m_fft_2048_4-pdlang: golden/libpd/p321m_fft_2048_4.out
	snr $@ $^ 122.99
	trace $@ $^

p321n_fft_256_1-libpd: golden/libpd/p321n_fft_256_1.out
	snr $@ $^ 144.60
	trace $@ $^

p321n_fft_256_1-pdlang: golden/libpd/p321n_fft_256_1.out
	snr $@ $^ 134.24
	trace $@ $^

p321o_fft_512_2-libpd: golden/libpd/p321o_fft_512_2.out
	snr $@ $^ 143.87
	trace $@ $^

p321o_fft_512_2-pdlang: golden/libpd/p321o_fft_512_2.out
	snr $@ $^ 128.35
	trace $@ $^

p321p_fft_1024_2-libpd: golden/libpd/p321p_fft_1024_2.out
	snr $@ $^ 142.79
	trace $@ $^

p321p_fft_1024_2-pdlang: golden/libpd/p321p_fft_1024_2.out
	snr $@ $^ 124.95
	trace $@ $^

p321q_fft_2048_2-libpd: golden/libpd/p321q_fft_2048_2.out
	snr $@ $^ 148.44
	trace $@ $^

p321q_fft_2048_2-pdlang: golden/libpd/p321q_fft_2048_2.out
	snr $@ $^ 125.93
	trace $@ $^

# p323: I05L's fft-analysis without its gain (`p323r_fft`): two `tabreceive~` windows around `rfft~ -> rifft~` in a
# region whose Hann `tabwrite~` (a sub-canvas created after it, `p323s_hann`) Pd runs first, at `block~` 1024 4, 512 2,
# 2048 4, 256 1, 512 1, 1024 1, 1024 2 and 2048 2
p323m_fft_1024_4-libpd: golden/libpd/p323m_fft_1024_4.out
	snr $@ $^ 340.48
	trace $@ $^

p323m_fft_1024_4-pdlang: golden/libpd/p323m_fft_1024_4.out
	snr $@ $^ 139.25
	trace $@ $^

p323n_fft_512_2-libpd: golden/libpd/p323n_fft_512_2.out
	snr $@ $^ 338.00
	trace $@ $^

p323n_fft_512_2-pdlang: golden/libpd/p323n_fft_512_2.out
	snr $@ $^ 138.19
	trace $@ $^

p323o_fft_2048_4-libpd: golden/libpd/p323o_fft_2048_4.out
	snr $@ $^ 336.95
	trace $@ $^

p323o_fft_2048_4-pdlang: golden/libpd/p323o_fft_2048_4.out
	snr $@ $^ 138.83
	trace $@ $^

p323p_fft_256_1-libpd: golden/libpd/p323p_fft_256_1.out
	snr $@ $^ 323.62
	trace $@ $^

p323p_fft_256_1-pdlang: golden/libpd/p323p_fft_256_1.out
	snr $@ $^ 138.36
	trace $@ $^

p323q_fft_512_1-libpd: golden/libpd/p323q_fft_512_1.out
	snr $@ $^ 359.46
	trace $@ $^

p323q_fft_512_1-pdlang: golden/libpd/p323q_fft_512_1.out
	snr $@ $^ 138.24
	trace $@ $^

p323r_fft_1024_1-libpd: golden/libpd/p323r_fft_1024_1.out
	exact $@ $^
	trace $@ $^

p323r_fft_1024_1-pdlang: golden/libpd/p323r_fft_1024_1.out
	snr $@ $^ 138.14
	trace $@ $^

p323s_fft_1024_2-libpd: golden/libpd/p323s_fft_1024_2.out
	snr $@ $^ 335.56
	trace $@ $^

p323s_fft_1024_2-pdlang: golden/libpd/p323s_fft_1024_2.out
	snr $@ $^ 138.24
	trace $@ $^

p323t_fft_2048_2-libpd: golden/libpd/p323t_fft_2048_2.out
	snr $@ $^ 334.84
	trace $@ $^

p323t_fft_2048_2-pdlang: golden/libpd/p323t_fft_2048_2.out
	snr $@ $^ 137.86
	trace $@ $^

# p331: I07L's fft-analysis (`p331r_fft`): a Hann window (`p323s_hann`) around `rfft~ -> rifft~` in a region, each half
# spectrum summed with its neighbour bins (`lrshift~ 1` and `lrshift~ -1` into `+~`, twice), at `block~` 1024 4, 2048 4,
# 256 1, 512 1, 512 2, 1024 1, 1024 2 and 2048 2
p331s_fftsh_1024_4-libpd: golden/libpd/p331s_fftsh_1024_4.out
	exact $@ $^
	trace $@ $^

p331s_fftsh_1024_4-pdlang: golden/libpd/p331s_fftsh_1024_4.out
	snr $@ $^ 133.44
	trace $@ $^

p331t_fftsh_2048_4-libpd: golden/libpd/p331t_fftsh_2048_4.out
	exact $@ $^
	trace $@ $^

p331t_fftsh_2048_4-pdlang: golden/libpd/p331t_fftsh_2048_4.out
	snr $@ $^ 133.48
	trace $@ $^

p331u_fftsh_256_1-libpd: golden/libpd/p331u_fftsh_256_1.out
	exact $@ $^
	trace $@ $^

p331u_fftsh_256_1-pdlang: golden/libpd/p331u_fftsh_256_1.out
	snr $@ $^ 136.90
	trace $@ $^

p331v_fftsh_512_1-libpd: golden/libpd/p331v_fftsh_512_1.out
	snr $@ $^ 293.79
	trace $@ $^

p331v_fftsh_512_1-pdlang: golden/libpd/p331v_fftsh_512_1.out
	snr $@ $^ 137.09
	trace $@ $^

p331w_fftsh_512_2-libpd: golden/libpd/p331w_fftsh_512_2.out
	exact $@ $^
	trace $@ $^

p331w_fftsh_512_2-pdlang: golden/libpd/p331w_fftsh_512_2.out
	snr $@ $^ 137.00
	trace $@ $^

p331x_fftsh_1024_1-libpd: golden/libpd/p331x_fftsh_1024_1.out
	snr $@ $^ 341.89
	trace $@ $^

p331x_fftsh_1024_1-pdlang: golden/libpd/p331x_fftsh_1024_1.out
	snr $@ $^ 137.07
	trace $@ $^

p331y_fftsh_1024_2-libpd: golden/libpd/p331y_fftsh_1024_2.out
	exact $@ $^
	trace $@ $^

p331y_fftsh_1024_2-pdlang: golden/libpd/p331y_fftsh_1024_2.out
	snr $@ $^ 137.15
	trace $@ $^

p331z_fftsh_2048_2-libpd: golden/libpd/p331z_fftsh_2048_2.out
	exact $@ $^
	trace $@ $^

p331z_fftsh_2048_2-pdlang: golden/libpd/p331z_fftsh_2048_2.out
	snr $@ $^ 136.87
	trace $@ $^

# p337: a delay line a cut tick writes in its first segment (lower/unit.rs `plan_lines`), beside a `vd~` that reads the
# tick's own samples there: a `block~ 1` resonator recorded by an early `tabwrite~` read by a `block~ 128` region and at
# the root, a root `vd~` sorted after its writer into a region and into a transform, `block~ 1` / `2` / `4` resonators
# into a region or a transform (one created in the reverse order), a line with two `vd~`s in a `block~ 1` canvas and at
# the root on both sides of its writer
p337a_pvdtw_region-libpd p337a_pvdtw_region-pdlang: golden/libpd/p337a_pvdtw_region.out
	exact $@ $^
	trace $@ $^

p337b_pvdtw_root-libpd p337b_pvdtw_root-pdlang: golden/libpd/p337b_pvdtw_root.out
	exact $@ $^
	trace $@ $^

p337c_vd_writer_first_into_region-libpd: golden/libpd/p337c_vd_writer_first_into_region.out
	exact $@ $^
	trace $@ $^

p337c_vd_writer_first_into_region-pdlang: golden/libpd/p337c_vd_writer_first_into_region.out
	snr $@ $^ 156.73
	trace $@ $^

p337d_vd_writer_first_into_transform-libpd: golden/libpd/p337d_vd_writer_first_into_transform.out
	snr $@ $^ 187.27
	trace $@ $^

p337d_vd_writer_first_into_transform-pdlang: golden/libpd/p337d_vd_writer_first_into_transform.out
	snr $@ $^ 137.49
	trace $@ $^

p337e_reson1_into_region-libpd p337e_reson1_into_region-pdlang: golden/libpd/p337e_reson1_into_region.out
	exact $@ $^
	trace $@ $^

p337f_reson2_into_transform-libpd: golden/libpd/p337f_reson2_into_transform.out
	exact $@ $^
	trace $@ $^

p337f_reson2_into_transform-pdlang: golden/libpd/p337f_reson2_into_transform.out
	snr $@ $^ 138.43
	trace $@ $^

p337g_reson4_into_region-libpd p337g_reson4_into_region-pdlang: golden/libpd/p337g_reson4_into_region.out
	exact $@ $^
	trace $@ $^

p337h_reson1_reverse-libpd p337h_reson1_reverse-pdlang: golden/libpd/p337h_reson1_reverse.out
	exact $@ $^
	trace $@ $^

p337i_two_vd_block1-libpd: golden/libpd/p337i_two_vd_block1.out
	exact $@ $^
	trace $@ $^

p337i_two_vd_block1-pdlang: golden/libpd/p337i_two_vd_block1.out
	snr $@ $^ 159.77
	trace $@ $^

p337j_two_vd_writer_first-libpd: golden/libpd/p337j_two_vd_writer_first.out
	exact $@ $^
	trace $@ $^

p337j_two_vd_writer_first-pdlang: golden/libpd/p337j_two_vd_writer_first.out
	snr $@ $^ 160.68
	trace $@ $^
