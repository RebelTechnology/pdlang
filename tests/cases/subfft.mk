# Transforms in a canvas below one tick (`block~ N`, N = 4 .. 32, no overlap, in a sub-patch of the root): Pd runs the
# canvas 64 / N times a tick back to back, each run transforming its own N samples, so `fft~`, `ifft~`, `rfft~` and
# `rifft~` there are a block unit of 64 / N transforms of N points over the tick's consecutive chunks
# (docs/DESIGN-block-unit.md, "Transforms below one tick"). Each row checks the audio and the print trace in libpd and
# pdlang mode vs libpd. A row is `exact` where it matches Pd's samples bit for bit; a row below that has an `snr` bar,
# its measured dB rounded down to 0.01, and its `tests/deviations.tsv` line: pdlang mode runs the transforms in binary32
# (`fft-float`, docs/DESIGN-compat.md), and in libpd mode a few results that cancel to near zero round to other binary32
# neighbours than Pd's (a radix-2 kernel is not Ooura's own). hvcc mode refuses the transforms and has no row here.

# fft~ of `osc~ 1000` (real) and `osc~ 300` (imaginary) at N = 4, 8 and 32, both outlets to the dac~.
psff_fft4-libpd: golden/libpd/psff_fft4.out
	exact $@ $^
	trace $@ $^

psff_fft8-libpd: golden/libpd/psff_fft8.out
	exact $@ $^
	trace $@ $^

psff_fft32-libpd: golden/libpd/psff_fft32.out
	exact $@ $^
	trace $@ $^

psff_fft4-pdlang: golden/libpd/psff_fft4.out
	snr $@ $^ 148.76
	trace $@ $^

psff_fft8-pdlang: golden/libpd/psff_fft8.out
	snr $@ $^ 146.96
	trace $@ $^

psff_fft32-pdlang: golden/libpd/psff_fft32.out
	snr $@ $^ 140.84
	trace $@ $^

# rfft~ of `osc~ 1000`: the half spectrum's real and imaginary parts.
psff_rfft4-libpd: golden/libpd/psff_rfft4.out
	exact $@ $^
	trace $@ $^

psff_rfft8-libpd: golden/libpd/psff_rfft8.out
	exact $@ $^
	trace $@ $^

psff_rfft32-libpd: golden/libpd/psff_rfft32.out
	snr $@ $^ 282.19
	trace $@ $^

psff_rfft4-pdlang: golden/libpd/psff_rfft4.out
	snr $@ $^ 148.76
	trace $@ $^

psff_rfft8-pdlang: golden/libpd/psff_rfft8.out
	snr $@ $^ 142.15
	trace $@ $^

psff_rfft32-pdlang: golden/libpd/psff_rfft32.out
	snr $@ $^ 142.27
	trace $@ $^

# fft~ -> ifft~ of the two oscillators (both parts).
psff_pair4-libpd: golden/libpd/psff_pair4.out
	exact $@ $^
	trace $@ $^

psff_pair8-libpd: golden/libpd/psff_pair8.out
	exact $@ $^
	trace $@ $^

psff_pair32-libpd: golden/libpd/psff_pair32.out
	exact $@ $^
	trace $@ $^

psff_pair4-pdlang: golden/libpd/psff_pair4.out
	snr $@ $^ 145.86
	trace $@ $^

psff_pair8-pdlang: golden/libpd/psff_pair8.out
	snr $@ $^ 144.56
	trace $@ $^

psff_pair32-pdlang: golden/libpd/psff_pair32.out
	snr $@ $^ 139.37
	trace $@ $^

# rfft~ -> rifft~ of `osc~ 1000` on the left, the rfft~'s imaginary part on the right.
psff_rpair4-libpd: golden/libpd/psff_rpair4.out
	exact $@ $^
	trace $@ $^

psff_rpair8-libpd: golden/libpd/psff_rpair8.out
	snr $@ $^ 182.28
	trace $@ $^

psff_rpair32-libpd: golden/libpd/psff_rpair32.out
	snr $@ $^ 188.30
	trace $@ $^

psff_rpair4-pdlang: golden/libpd/psff_rpair4.out
	snr $@ $^ 145.93
	trace $@ $^

psff_rpair8-pdlang: golden/libpd/psff_rpair8.out
	snr $@ $^ 142.15
	trace $@ $^

psff_rpair32-pdlang: golden/libpd/psff_rpair32.out
	snr $@ $^ 138.91
	trace $@ $^

# A `block~ 16` canvas: `lop~ 2000` before the fft~, `*~ 0.25` after its real part and `lop~ 3000` after its imaginary
# part (state before and after the transform carried from run to run).
psff_lopmul16-libpd: golden/libpd/psff_lopmul16.out
	exact $@ $^
	trace $@ $^

psff_lopmul16-pdlang: golden/libpd/psff_lopmul16.out
	snr $@ $^ 143.57
	trace $@ $^

# Two canvases of one oscillator: rfft~ at `block~ 4` (real part, left) and fft~ at `block~ 32` (imaginary part, right).
psff_two-libpd: golden/libpd/psff_two.out
	snr $@ $^ 282.11
	trace $@ $^

psff_two-pdlang: golden/libpd/psff_two.out
	snr $@ $^ 142.27
	trace $@ $^

# fft~ at `block~ 2`: Pd posts `fft: minimum 4 points` and outputs zeros; pdlang refuses it.
psff_fft2-libpd psff_fft2-pdlang:
	refused $@ $^ 'which Pd does not run below 4 points (it posts `fft: minimum 4 points` and outputs zeros): not built'
