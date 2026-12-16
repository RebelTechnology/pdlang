# `framp~` in a canvas below one tick (`block~ N`, N = 4 .. 32, no overlap, in a sub-patch of the root): Pd runs the
# canvas 64 / N times a tick back to back and `framp~` over each run's N points, so it is a block unit over the tick's
# consecutive N-sample chunks, as the transforms there are (docs/DESIGN-block-unit.md, "Transforms below one tick").
# Each row checks the audio and the print trace in libpd and pdlang mode vs libpd. A row is `exact` where it matches
# Pd's samples bit for bit; a row below that has an `snr` bar, its measured dB rounded down to 0.01, and its
# `tests/deviations.tsv` line: libpd.a's `-ffast-math` `sigsqrt_perform` (framp~'s amplitude outlet) is up to two binary32
# ulps from the IEEE square root, as at 64 points (`tests/cases/blockunit.mk`, p244e); the frequency outlet and the fft~
# beside it are exact (a patch that holds framp~ keeps the binary64 transforms in pdlang mode). At N = 4 framp~ has no
# bin to measure (its loop covers bins 1 .. N/2 - 2) and writes zeros. hvcc mode refuses `framp~` and has no row here.

# rfft~ of `osc~ 1000` into framp~ at N = 4, 8 and 32: the frequency outlet left, the amplitude outlet right.
psfr_framp4-libpd psfr_framp4-pdlang: golden/libpd/psfr_framp4.out
	exact $@ $^
	trace $@ $^

psfr_framp8-libpd psfr_framp8-pdlang: golden/libpd/psfr_framp8.out
	snr $@ $^ 147.87
	trace $@ $^

psfr_framp32-libpd psfr_framp32-pdlang: golden/libpd/psfr_framp32.out
	snr $@ $^ 146.88
	trace $@ $^

# A `block~ 16` canvas: rfft~ -> framp~ of `osc~ 1000` (amplitude, left) beside an fft~ of `osc~ 1000` and `osc~ 300`
# (real part, right).
psfr_beside16-libpd psfr_beside16-pdlang: golden/libpd/psfr_beside16.out
	snr $@ $^ 141.85
	trace $@ $^

# framp~ at `block~ 2`: Pd posts `framp: minimum 4 points` and writes neither outlet; pdlang refuses it.
psfr_framp2-libpd psfr_framp2-pdlang:
	refused $@ $^ 'which Pd does not run below 4 points (it posts `framp: minimum 4 points` and writes neither outlet): not built'
