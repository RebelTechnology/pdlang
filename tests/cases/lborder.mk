# The order loadbangs fire in across abstraction instances and sub-patches, libpd and pdlang mode vs libpd. Pd's
# load-time walk (`canvas_loadbang`, src/g_canvas.c 1137-1180 at f009fd8d): every abstraction instance whole (its
# own nested ones first), in file order through the sub-patch tree; then the sub-patches' own boxes, deepest first;
# then the canvas's own boxes, each canvas's boxes in file order (docs/DESIGN-control-runtime.md "Load-time
# loadbang order"). hvcc orders by canvas depth first, so hvcc mode has no row here.

# jp_root: [print], [jp_outer 7], [osc~], [jp_outer 8] and a [pd sub], each jp_outer holding two [jp_inner]; every
# canvas `[loadbang] -> [f $0] -> [print <name>]`, and host floats into the inner instances' `r $0-z`. The printed
# `$0` numbers are pdlang's, Pd's plus a constant (cases/dollar0.mk), so the trace compares them within 0.3 %.
jp_root-libpd jp_root-pdlang: golden/libpd/jp_root.out
	exact $@ $^
	trace-value $@ $^ 0.003

# lbabssub: an abstraction inside a sub-patch fires before a deeper sub-patch's loadbang (a, deep, outer, root).
lbabssub-libpd lbabssub-pdlang: golden/libpd/lbabssub.out
	exact $@ $^
	trace $@ $^

# lbsubabs: a sub-patch inside an abstraction fires with its instance, before the root's sub-patch (binner, b, rs,
# root).
lbsubabs-libpd lbsubabs-pdlang: golden/libpd/lbsubabs.out
	exact $@ $^
	trace $@ $^

# lbrev: two instances, the second on the canvas written first in the file, each holding a nested instance: file
# order, each instance whole (m2, n2, m1, n1, root).
lbrev-libpd lbrev-pdlang: golden/libpd/lbrev.out
	exact $@ $^
	trace $@ $^

# lbgui: a `tgl` with init beside a loadbang, in an abstraction and in the root, and a loadbang two sub-patches
# deep: a GUI's init fires at its own place in its canvas (t, g, s2, root, rt).
lbgui-libpd lbgui-pdlang: golden/libpd/lbgui.out
	exact $@ $^
	trace $@ $^

# lbmetro: the run-time queue's init order: a `metro` started by a loadbang in an instance fires before the
# sub-patches' loadbangs (q1, s2, s, root, then q1 every 400 ms).
lbmetro-libpd lbmetro-pdlang: golden/libpd/lbmetro.out
	exact $@ $^
	trace $@ $^
