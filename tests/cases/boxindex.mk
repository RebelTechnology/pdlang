# The box-index rule (docs/DESIGN-parser.md, "Box indices"): a `#X` record takes the next index of its canvas exactly
# when Pd creates a box for it. Each patch puts a record kind between boxes a `#X connect` names by index: a loadbang
# sends 0.25 to a print and to the gain of an `osc~ 440` into both `dac~` channels, so a miscount rewires or refuses
# the patch. Each row checks the audio and the trace in libpd and pdlang mode vs libpd.

# A graph holding an array with its `#X coords` and axis labels (`#X xlabel` / `#X ylabel`: no box).
pbx_a_graph-libpd pbx_a_graph-pdlang: golden/libpd/pbx_a_graph.out
	exact $@ $^
	trace $@ $^

# A scalar (a box with no inlet or outlet) with its template (`#N struct`, before the root canvas: no box).
pbx_b_scalar-libpd pbx_b_scalar-pdlang: golden/libpd/pbx_b_scalar.out
	exact $@ $^
	trace $@ $^

# `#X declare` (a canvas record: no box) and a `[declare]` box (`#X obj ... declare`: a box).
pbx_c_declare-libpd pbx_c_declare-pdlang: golden/libpd/pbx_c_declare.out
	exact $@ $^
	trace $@ $^

# `#X f N` (the width of the box before it: no box) after an object, inside a sub-patch, after a `#X restore` and
# after a message box.
pbx_d_width-libpd pbx_d_width-pdlang: golden/libpd/pbx_d_width.out
	exact $@ $^
	trace $@ $^

# An unconnected list box (`#X listbox`: a box).
pbx_e_listbox-libpd pbx_e_listbox-pdlang: golden/libpd/pbx_e_listbox.out
	exact $@ $^
	trace $@ $^

# Sub-patches two deep, each canvas numbered on its own, with a `#X declare`, comments and an `#X f` inside.
pbx_f_nested-libpd pbx_f_nested-pdlang: golden/libpd/pbx_f_nested.out
	exact $@ $^
	trace $@ $^
