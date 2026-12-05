# fexpr~ history indices that are fractional or computed at every sample, in libpd and pdlang mode (hvcc mode
# refuses the class). Pd's rule (x_vexp.c eval_sigidx / cal_sigidx) and its lowering: docs/DESIGN-parser.md, the
# fexpr~ section. Each patch is two phasor~s into fexpr~ boxes into dac~, with no console post in range.

# Constant fractional indices on $x and $y: the two-sample blend.
fxidx_frac-libpd fxidx_frac-pdlang: golden/libpd/fxidx_frac.out
	exact $@ $^
	trace $@ $^

# Indices computed per sample from inlet 2 ([phasor~ 3] x 40: in (-41, 0]), on $x and $y.
fxidx_var-libpd fxidx_var-pdlang: golden/libpd/fxidx_var.out
	exact $@ $^
	trace $@ $^

# Inlet 1 typed by a bare $y (Pd never saves its block: its previous block reads 0), read back with indices computed
# per sample, integral and fractional.
fxidx_x1y-libpd fxidx_x1y-pdlang: golden/libpd/fxidx_x1y.out
	exact $@ $^
	trace $@ $^

# Indices computed per sample that leave Pd's history at some samples ([phasor~ 3] x 100): an $x index below -64
# reads the previous block's first sample, one above 0 index 0, a $y index of 0 or above index -1. Pd posts each
# once to its console, pdlang does not: the trace leaves those posts out, and each box has the
# `fexpr-run-time-index` warning (docs/CLI.md "Warnings").
fxidx_oob-libpd fxidx_oob-pdlang: golden/libpd/fxidx_oob.out
	exact $@ $^
	trace-except $@ $^ "^(error: )?(expr|fexpr~): "
	warned $@ $^ '`fexpr~` (object 3): a history index computed at every sample reads the samples vanilla Pd reads, but when it leaves the history Pd keeps (an `$$x` index above 0, a `$$y` index of 0 or above, or one before the previous 64-sample block) Pd posts to its console once and pdlang posts nothing [-Wfexpr-run-time-index]'
