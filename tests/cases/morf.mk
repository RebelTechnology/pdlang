# The FFT-corpus patch morf2's shapes, hand-written (docs/DESIGN-block-unit.md "BT5b22"): `abs~` in a reblocked canvas
# at `block~ 256` and `block~ 1024 4`; floats into an `expr~`'s `$v` inlet and into `$f` inlets read as a vector
# operator's operand (Pd's inlet scalar), at load in a `block~ 512` region, from GUI inits through the canvas's control
# inlets at `block~ 1024 4`, beside two `rfft~` and a `rifft~` (morf2's spectral selector), and from a `metro` counter in
# a `block~ 256` region and at the root; an `adc~` into a region (a block unit cuts the tick) and straight to `dac~`.

# The arguments of this file's patches (tools/cases.py, tests/README.md "Arguments"), each written only where it
# deviates from the default.
HOST_BLOCKS.pmorf_g_adcclip := 37 32 480

pmorf_a_abs256-libpd pmorf_a_abs256-pdlang: golden/libpd/pmorf_a_abs256.out
	exact $@ $^
	trace $@ $^

pmorf_b_abs1024o4-libpd pmorf_b_abs1024o4-pdlang: golden/libpd/pmorf_b_abs1024o4.out
	exact $@ $^
	trace $@ $^

pmorf_c_exprload-libpd pmorf_c_exprload-pdlang: golden/libpd/pmorf_c_exprload.out
	exact $@ $^
	trace $@ $^

pmorf_d_exprgui-libpd pmorf_d_exprgui-pdlang: golden/libpd/pmorf_d_exprgui.out
	exact $@ $^
	trace $@ $^

pmorf_e_fftsel-libpd: golden/libpd/pmorf_e_fftsel.out
	exact $@ $^
	trace $@ $^

# pdlang mode's transforms run in binary32 (`fft-float`): an SNR bar, measured 129.37 dB.
pmorf_e_fftsel-pdlang: golden/libpd/pmorf_e_fftsel.out
	snr $@ $^ 120
	trace $@ $^

pmorf_f_exprmetro-libpd pmorf_f_exprmetro-pdlang: golden/libpd/pmorf_f_exprmetro.out
	exact $@ $^
	trace $@ $^

pmorf_g_adcclip-libpd pmorf_g_adcclip-pdlang: golden/libpd/pmorf_g_adcclip.out
	exact $@ $^
	trace $@ $^

pmorf_h_exprroot-libpd pmorf_h_exprroot-pdlang: golden/libpd/pmorf_h_exprroot.out
	exact $@ $^
	trace $@ $^
