# The FFT-corpus patch timbrestamp1's load side, hand-written (docs/DESIGN-block-unit.md "BT5b5"): a `set N O` that only
# load time sends into a reblocking `block~`, from a `loadbang` through a `select`, from a nameless `hradio` with its init
# flag through a `select`, and from an init `tgl` and an init `nbx` straight into the `set`, each at a block size other
# than the `block~`'s creation one; a `*~` region and, at `block~ 512 4`, an `rfft~` -> `rifft~` resynthesis.
ptimbre_a_select-libpd ptimbre_a_select-pdlang: golden/libpd/ptimbre_a_select.out
	exact $@ $^
	trace $@ $^

ptimbre_b_hradio-libpd ptimbre_b_hradio-pdlang: golden/libpd/ptimbre_b_hradio.out
	exact $@ $^
	trace $@ $^

ptimbre_c_tgl-libpd ptimbre_c_tgl-pdlang: golden/libpd/ptimbre_c_tgl.out
	exact $@ $^
	trace $@ $^

# A transform's results that cancel to near zero round to other binary32 neighbours than Pd's: measured 335.65 dB.
ptimbre_d_nbxfft-libpd: golden/libpd/ptimbre_d_nbxfft.out
	snr $@ $^ 335.65
	trace $@ $^

# pdlang mode's transforms run in binary32 (`fft-float`): measured 140.73 dB.
ptimbre_d_nbxfft-pdlang: golden/libpd/ptimbre_d_nbxfft.out
	snr $@ $^ 140.73
	trace $@ $^
