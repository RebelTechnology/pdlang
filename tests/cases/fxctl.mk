# Floats into fexpr~ inlets in libpd and pdlang mode (hvcc mode refuses the class): a `$f` / `$i` inlet reads the
# float last sent to it, a float into a `$x` inlet is that inlet's value, each from the block after it arrives
# (a `sig~` in front of the inlet: lower/sigexpr/inlets.rs; docs/DESIGN-parser.md, the fexpr~ section).

# `$f2` and `$i3` (truncated toward zero) fed from receives, and a `$f` read beside a `$y` (fxctl_f.events).
fxctl_f-libpd fxctl_f-pdlang: golden/libpd/fxctl_f.out
	exact $@ $^
	trace $@ $^

# Floats into `$x` inlets, the main one included, and into a box that reads its own `$y` (fxctl_x.events).
fxctl_x-libpd fxctl_x-pdlang: golden/libpd/fxctl_x.out
	exact $@ $^
	trace $@ $^

# A `$f` and an `$i` inlet nothing feeds read 0.
fxctl_unfed-libpd fxctl_unfed-pdlang: golden/libpd/fxctl_unfed.out
	exact $@ $^
	trace $@ $^

# `$i2` of positive and negative floats, one past the int range, in control expr's integer division and modulo
# (fxctl_i.events).
fxctl_i-libpd fxctl_i-pdlang: golden/libpd/fxctl_i.out
	exact $@ $^
	trace $@ $^

# A `$f` fed once from loadbang (the static schedule).
fxctl_lb-libpd fxctl_lb-pdlang: golden/libpd/fxctl_lb.out
	exact $@ $^
	trace $@ $^

# A host-fired `clear` into an fexpr~ zeroes its history (fxctl_clear.events; the methods: fxmeth.mk).
fxctl_clear-libpd fxctl_clear-pdlang: golden/libpd/fxctl_clear.out
	exact $@ $^
	trace $@ $^
