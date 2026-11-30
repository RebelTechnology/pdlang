# A `delread~` that reads its line in the same tick (Pd sorts its writer first and its delay is below one tick at
# 8000 Hz) beside a block unit, in libpd and pdlang mode (docs/DESIGN-block-unit.md, "Past the `*~`: a same-tick
# `delread~` beside the unit"): the cut tick writes the line in its first segment, beside the read. The unit of each
# patch is a reblocked canvas (`block~ 128`) on the left channel; the reads are on the right. Each row checks the
# audio and the trace in libpd and pdlang mode vs libpd. Same row form as signal.mk.

# One pair on the root canvas (the `delread~` created first, so Pd sorts the writer before it): a delay of 0 and of
# 7.9 ms, and a line shorter than a tick (`delwrite~ d 1`) read 10 ms back, which Pd clamps to the line.
prl_a_flat0-libpd prl_a_flat0-pdlang: golden/libpd/prl_a_flat0.out
	exact $@ $^
	trace $@ $^

prl_b_flat79-libpd prl_b_flat79-pdlang: golden/libpd/prl_b_flat79.out
	exact $@ $^
	trace $@ $^

prl_c_short-libpd prl_c_short-pdlang: golden/libpd/prl_c_short.out
	exact $@ $^
	trace $@ $^

# Three pairs, each writer in a sub-patch whose outlet feeds the reader's sub-patch (Pd runs the writer first), at
# 0.5, 1 and 2 ms.
prl_d_pairs-libpd prl_d_pairs-pdlang: golden/libpd/prl_d_pairs.out
	exact $@ $^
	trace $@ $^

# A message-driven `phasor~` (set by a `del` after load, changed by a later one) into the moved line's `delwrite~`
# and into the output, through a `vd~` whose delay time it drives: the last segment takes the line's input from a tap
# and does not evaluate the `vd~` under it again. pdlang mode's `vd~` interpolates in binary32 (`vd-float`,
# docs/DESIGN-compat.md): an SNR bar, measured 152.37 dB, the same as the patch without the `block~`.
prl_e_phasor-libpd: golden/libpd/prl_e_phasor.out
	exact $@ $^
	trace $@ $^

prl_e_phasor-pdlang: golden/libpd/prl_e_phasor.out
	snr $@ $^ 152.37
	trace $@ $^

# Four lines in cascade, the early reflections of Pd's `extra/rev3~` (1.5, 3.25, 5.2 and 7.8 ms, each line as long
# as its delay).
prl_f_four-libpd prl_f_four-pdlang: golden/libpd/prl_f_four.out
	exact $@ $^
	trace $@ $^
