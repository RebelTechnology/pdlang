# The methods of an fexpr~'s left inlet in libpd and pdlang mode (hvcc mode refuses the class): `stop` outputs zeros
# and keeps the history as it was, `start` resumes from it, `clear` zeroes every input and output history buffer
# (src/x_vexp_if.c 456-460, 657-669, 788-804 at f009fd8d; their carriers: crates/pdlang-control's
# `desugar::pd_sigmeth_inlets`, the kernel: lower/sigexpr.rs `eval_pd_fexpr`; docs/DESIGN-parser.md, the fexpr~
# section).

# A `stop` at load: every output 0 from the first block.
fxmeth_stop-libpd fxmeth_stop-pdlang: golden/libpd/fxmeth_stop.out
	exact $@ $^
	trace $@ $^

# `stop` and `start` by turns from a metro into a two-expression box reading `$x1[-1]` and both `$y` (the run-time
# queue, fxmeth_ss.events).
fxmeth_ss-libpd fxmeth_ss-pdlang: golden/libpd/fxmeth_ss.out
	exact $@ $^
	trace $@ $^

# `clear` from a metro into a recursive `$y1` filter that also reads `$x1[-2]` (fxmeth_clear.events).
fxmeth_clear-libpd fxmeth_clear-pdlang: golden/libpd/fxmeth_clear.out
	exact $@ $^
	trace $@ $^

# `clear y1` and `clear x` (one buffer each, src/x_vexp_if.c 820-850) from two metros into fxmeth_clear's box
# (fxmeth_clearxy.events).
fxmeth_clearxy-libpd fxmeth_clearxy-pdlang: golden/libpd/fxmeth_clearxy.out
	exact $@ $^
	trace $@ $^

# `set 0.5 0.25` at load (each expression's `$y[-1]`) and `set y1 0.25 0.5` (`$y1[-1]`, `$y1[-2]`) from a metro into
# a two-expression box reading `$y1[-1]`, `$y1[-2]` and `$y2[-1]` (src/x_vexp_if.c 686-781; fxmeth_set.events).
fxmeth_set-libpd fxmeth_set-pdlang: golden/libpd/fxmeth_set.out
	exact $@ $^
	trace $@ $^

# `set x1 1 2 3` at load into a box reading `$x1[-3]` and `$x1[-1]` (the static schedule).
fxmeth_setx-libpd fxmeth_setx-pdlang: golden/libpd/fxmeth_setx.out
	exact $@ $^
	trace $@ $^
