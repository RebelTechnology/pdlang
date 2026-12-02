# Reblocked canvases (`block~ N [overlap]` in a sub-patch). One rule per patch, as in signal.mk.

# The arguments of this file's patches (tools/cases.py, tests/README.md "Arguments"), each written only where it
# deviates from the default.
HOST_BLOCKS.region-sendrecv-cur-2048-4 := 37 32 480

# A `send~` / `receive~` pair inside one reblocked canvas: the receiver Pd sorts before its sender reads the previous
# run of the canvas, one sorted after it the same run (docs/DESIGN-block-unit.md "BT5b15").
region-sendrecv-prev-256-1-libpd region-sendrecv-prev-256-1-pdlang: golden/libpd/region-sendrecv-prev-256-1.out
	exact $@ $^

region-sendrecv-prev-256-4-libpd region-sendrecv-prev-256-4-pdlang: golden/libpd/region-sendrecv-prev-256-4.out
	exact $@ $^

region-sendrecv-prev-2048-4-libpd region-sendrecv-prev-2048-4-pdlang: golden/libpd/region-sendrecv-prev-2048-4.out
	exact $@ $^

region-sendrecv-cur-256-1-libpd region-sendrecv-cur-256-1-pdlang: golden/libpd/region-sendrecv-cur-256-1.out
	exact $@ $^

region-sendrecv-cur-256-4-libpd region-sendrecv-cur-256-4-pdlang: golden/libpd/region-sendrecv-cur-256-4.out
	exact $@ $^

region-sendrecv-cur-2048-4-libpd region-sendrecv-cur-2048-4-pdlang: golden/libpd/region-sendrecv-cur-2048-4.out
	exact $@ $^

# Two pairs beside an rfft~ / rifft~ (I07's shape). A reblocked transform's results that cancel to near zero round to
# other binary32 neighbours than Pd's (tests/cases/blockunit.mk), and pdlang mode's run in binary32
# (`fft-float`): an SNR bar, measured 318.7 dB (libpd) and 138.8 dB (pdlang).
region-sendrecv-fft-libpd region-sendrecv-fft-pdlang: golden/libpd/region-sendrecv-fft.out
	snr $@ $^ 120

region-sendrecv-denormal-libpd region-sendrecv-denormal-pdlang: golden/libpd/region-sendrecv-denormal.out
	exact $@ $^

region-sendrecv-twopair-libpd region-sendrecv-twopair-pdlang: golden/libpd/region-sendrecv-twopair.out
	exact $@ $^

region-sendrecv-sub-libpd region-sendrecv-sub-pdlang: golden/libpd/region-sendrecv-sub.out
	exact $@ $^
