# Reblocked canvases with an overlap (`block~ N O`, O > 1) and the shapes of a spectral blur abstraction: `cos~`
# inside the canvas, a chain that never fires beside a live path (its boxes are no members of the region), and the
# signal half of a windowed rfft~ -> tabsend~ -> tabreceive~ -> cos~-of-noise~ -> rifft~ canvas
# (docs/DESIGN-block-unit.md "cos~ and the never-fires drop in a reblocked canvas"). One rule per patch, as in
# signal.mk.

pov_cos_256_4-libpd pov_cos_256_4-pdlang: golden/libpd/pov_cos_256_4.out
	exact $@ $^

pov_cos_1024_4-libpd pov_cos_1024_4-pdlang: golden/libpd/pov_cos_1024_4.out
	exact $@ $^

pov_cos_512_2-libpd pov_cos_512_2-pdlang: golden/libpd/pov_cos_512_2.out
	exact $@ $^

pov_deadosc_4-libpd pov_deadosc_4-pdlang: golden/libpd/pov_deadosc_4.out
	exact $@ $^

pov_deadosc_1-libpd pov_deadosc_1-pdlang: golden/libpd/pov_deadosc_1.out
	exact $@ $^

pov_deadosc_nest-libpd pov_deadosc_nest-pdlang: golden/libpd/pov_deadosc_nest.out
	exact $@ $^

# pdlang mode runs the reblocked rfft~ / rifft~ in binary32 (`fft-float`): an SNR bar, measured 135.2 dB (1024) and
# 133.9 dB (4096); libpd mode is exact.
pov_blurlite_1024-libpd: golden/libpd/pov_blurlite_1024.out
	exact $@ $^

pov_blurlite_1024-pdlang: golden/libpd/pov_blurlite_1024.out
	snr $@ $^ 120

pov_blurlite_4096-libpd: golden/libpd/pov_blurlite_4096.out
	exact $@ $^

pov_blurlite_4096-pdlang: golden/libpd/pov_blurlite_4096.out
	snr $@ $^ 120
