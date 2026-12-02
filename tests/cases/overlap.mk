# Reblocked canvases with an overlap (`block~ N O`, O > 1) and the shapes of a spectral blur abstraction: `cos~`
# inside the canvas, a chain that never fires beside a live path (its boxes are no members of the region), and the
# signal half of a windowed rfft~ -> tabsend~ -> tabreceive~ -> cos~-of-noise~ -> rifft~ canvas
# (docs/DESIGN-block-unit.md "cos~ and the never-fires drop in a reblocked canvas"). One rule per patch, as in
# signal.mk.

# The arguments of this file's patches (tools/cases.py, tests/README.md "Arguments"), each written only where it
# deviates from the default.
HOST_BLOCKS.pov_osc_512_2 := 37 32 480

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

# pdlang mode runs the reblocked rfft~ / rifft~ in binary32 (`fft-float`): an SNR bar, measured 135.1 dB (1024) and
# 133.7 dB (4096); libpd mode is exact.
pov_blurlite_1024-libpd: golden/libpd/pov_blurlite_1024.out
	exact $@ $^

pov_blurlite_1024-pdlang: golden/libpd/pov_blurlite_1024.out
	snr $@ $^ 120

pov_blurlite_4096-libpd: golden/libpd/pov_blurlite_4096.out
	exact $@ $^

pov_blurlite_4096-pdlang: golden/libpd/pov_blurlite_4096.out
	snr $@ $^ 120

# `osc~` / `phasor~` inside a canvas with an overlap: Pd runs them at the canvas's rate, the overlap times the patch's
# (docs/DESIGN-block-unit.md "BT5b26"). A constant frequency (`pov_osc_*`,
# `pov_phasor_*`) and a signal one through the canvas's `inlet~` (`pov_oscsig_*`, `pov_phasorsig_*`).
pov_osc_256_2-libpd pov_osc_256_2-pdlang: golden/libpd/pov_osc_256_2.out
	exact $@ $^

pov_osc_256_4-libpd pov_osc_256_4-pdlang: golden/libpd/pov_osc_256_4.out
	exact $@ $^

pov_osc_512_2-libpd pov_osc_512_2-pdlang: golden/libpd/pov_osc_512_2.out
	exact $@ $^

pov_osc_512_4-libpd pov_osc_512_4-pdlang: golden/libpd/pov_osc_512_4.out
	exact $@ $^

pov_osc_1024_2-libpd pov_osc_1024_2-pdlang: golden/libpd/pov_osc_1024_2.out
	exact $@ $^

pov_osc_1024_4-libpd pov_osc_1024_4-pdlang: golden/libpd/pov_osc_1024_4.out
	exact $@ $^

pov_phasor_256_4-libpd pov_phasor_256_4-pdlang: golden/libpd/pov_phasor_256_4.out
	exact $@ $^

pov_phasor_512_2-libpd pov_phasor_512_2-pdlang: golden/libpd/pov_phasor_512_2.out
	exact $@ $^

pov_phasor_1024_4-libpd pov_phasor_1024_4-pdlang: golden/libpd/pov_phasor_1024_4.out
	exact $@ $^

pov_oscsig_256_4-libpd pov_oscsig_256_4-pdlang: golden/libpd/pov_oscsig_256_4.out
	exact $@ $^

pov_oscsig_512_2-libpd pov_oscsig_512_2-pdlang: golden/libpd/pov_oscsig_512_2.out
	exact $@ $^

pov_oscsig_1024_4-libpd pov_oscsig_1024_4-pdlang: golden/libpd/pov_oscsig_1024_4.out
	exact $@ $^

pov_phasorsig_256_2-libpd pov_phasorsig_256_2-pdlang: golden/libpd/pov_phasorsig_256_2.out
	exact $@ $^

pov_phasorsig_512_4-libpd pov_phasorsig_512_4-pdlang: golden/libpd/pov_phasorsig_512_4.out
	exact $@ $^

pov_phasorsig_1024_2-libpd pov_phasorsig_1024_2-pdlang: golden/libpd/pov_phasorsig_1024_2.out
	exact $@ $^

# An exact `osc~` in a reblocked canvas of overlap 1 (`block~ N`): Pd rounds its phase once per block of the canvas,
# N samples, not once per 64 (docs/DESIGN-block-unit.md "BT5b26"). A signal frequency through the canvas's `inlet~`
# (`pov_oscsig_*_1`) and a constant step with bits below 2^-32 cycles after 64 samples (`pov_osclow_256_1`).
pov_oscsig_128_1-libpd pov_oscsig_128_1-pdlang: golden/libpd/pov_oscsig_128_1.out
	exact $@ $^

pov_oscsig_256_1-libpd pov_oscsig_256_1-pdlang: golden/libpd/pov_oscsig_256_1.out
	exact $@ $^

pov_oscsig_1024_1-libpd pov_oscsig_1024_1-pdlang: golden/libpd/pov_oscsig_1024_1.out
	exact $@ $^

pov_osclow_256_1-libpd pov_osclow_256_1-pdlang: golden/libpd/pov_osclow_256_1.out
	exact $@ $^

# `samplerate~` in a canvas with an overlap reports the patch's rate: Pd's `canvas_getsr` scales it by the canvas's
# resampling only, not by its overlap (`src/d_ugen.c` 222-240).
pov_sr_256_4-libpd pov_sr_256_4-pdlang: golden/libpd/pov_sr_256_4.out
	exact $@ $^
	trace $@ $^
