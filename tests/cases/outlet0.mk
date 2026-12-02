# An `outlet~` that nothing inside its canvas feeds, beside a connected one, in libpd and pdlang mode vs libpd.
# Pd fills the unconnected signal inlet of an `outlet~` from its scalar, 0 (d_ugen.c `ugen_doit`, "Fill in
# unconnected inlets"), so the parent's connection from that outlet carries silence. hvcc mode refuses such a canvas
# (it holds no signal object of its own); the pd modes compile it. Each patch takes `osc~ 440` through the connected
# outlet to one `dac~` channel and the unconnected one to the other; each row checks the audio and the (empty) print
# trace.

# A `[pd uo]`: its `inlet~` straight to one `outlet~`, a second `outlet~` below it unconnected. Both are at x 20, and
# Pd numbers outlets by x with the later box first at an equal x (g_graph.c `canvas_resortoutlets`), so the
# unconnected one is outlet 0: the left channel is silent, the right one the `osc~`.
puo_a-libpd puo_a-pdlang: golden/libpd/puo_a.out
	exact $@ $^
	trace $@ $^

# An abstraction (`puo_absx.pd`): its unconnected `outlet~` is its outlet 0 (leftmost), the connected one (through
# a `*~ 0.5`) its outlet 1.
puo_abs-libpd puo_abs-pdlang: golden/libpd/puo_abs.out
	exact $@ $^
	trace $@ $^

# Two canvases down (`[pd outer]` -> `[pd inner]`): the inner canvas's second `outlet~` is unconnected, and the
# outer canvas passes both inner outlets out through its own `outlet~`s.
puo_nest-libpd puo_nest-pdlang: golden/libpd/puo_nest.out
	exact $@ $^
	trace $@ $^
