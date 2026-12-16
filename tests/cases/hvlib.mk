# `pd @hv_obj <type>` boxes in libpd and pdlang mode (docs/CLI.md "Warnings", `hv-obj-subpatch`). hvcc reads such a
# box as an object of its internal IR of type `<type>` and ignores the canvas's contents; Pd reads it as a sub-patch
# named `@hv_obj` (src/g_canvas.c `canvas_restore` at f009fd8d) and runs the boxes the canvas holds. heavylib writes
# each of its abstractions so that both readings compute the same thing: the canvas holds vanilla boxes doing what the
# IR object does. The pd modes compile such a box as Pd does, with one warning per file, when its canvas holds a box
# (an object, message, atom box, array, scalar or canvas, with or without lets); one holding no box (nothing, or
# comments only) is refused in every mode. hvcc mode refuses every such box (cases/hvrefused.mk), so no hvcc row.
#
# hvl_gt, hvl_mux, hvl_filt and hvl_osc load heavylib 0.5.0's abstractions (patches/hvlib/hv.*, hv.filters/,
# hv.osc/: verbatim copies, tests/PROVENANCE), which hold `pd @hv_obj __and~f`, `__gt~f`, `biquad`, ... boxes; the
# hvl_m* rows are written in their shapes. Audio and trace vs libpd.

# osc~ 220 against sig~ 0.2 into heavylib's hv.gt~ (its hv.gte~ and hv.lte~ inside): one warning per file.
hvl_gt-libpd hvl_gt-pdlang: golden/libpd/hvl_gt.out
	exact $@ $^
	trace $@ $^
	warned $@ $^ '`pd @hv_obj __and~f`: compiled as Pd compiles it, a sub-patch named `@hv_obj`'

# osc~ 220 / osc~ 330, selected by osc~ 3 against sig~ 0, into heavylib's hv.multiplex~.
hvl_mux-libpd hvl_mux-pdlang: golden/libpd/hvl_mux.out
	exact $@ $^
	trace $@ $^

# phasor~ 110 into heavylib's `hv.filter~ lowpass 800 1` (hv.filters/lowpass: a biquad of czero~ / cpole~ boxes).
hvl_filt-libpd hvl_filt-pdlang: golden/libpd/hvl_filt.out
	snr $@ $^ 134.77
	trace $@ $^

# sig~ 220 into heavylib's `hv.osc~ saw` (hv.osc/saw, a phasor~ with hv.osc/polyblep).
hvl_osc-libpd hvl_osc-pdlang: golden/libpd/hvl_osc.out
	snr $@ $^ 131.05
	trace $@ $^

# A `pd @hv_obj __gt~f` written as heavylib's hv.gt~ computes it: min~, -~, clip~ -1e-37 0, +~ 1e-37, *~ 1e+37.
hvl_mgt-libpd hvl_mgt-pdlang: golden/libpd/hvl_mgt.out
	exact $@ $^
	trace $@ $^
	warned $@ $^ '`pd @hv_obj __gt~f`: compiled as Pd compiles it, a sub-patch named `@hv_obj`'

# A `pd @hv_obj __and~f` holding a `*~` of its two inlets (osc~ 440, phasor~ 5).
hvl_mand-libpd hvl_mand-pdlang: golden/libpd/hvl_mand.out
	exact $@ $^
	trace $@ $^

# A `pd @hv_obj biquad` holding rzero~ 0.5 -> rpole~ 0.95.
hvl_mbiq-libpd hvl_mbiq-pdlang: golden/libpd/hvl_mbiq.out
	exact $@ $^
	trace $@ $^

# Two instances of the abstraction hvl_mabs_or~, which holds a `pd @hv_obj __or~f` (a `+~`): one warning.
hvl_mabs-libpd hvl_mabs-pdlang: golden/libpd/hvl_mabs.out
	exact $@ $^
	trace $@ $^

# Control lets: loadbang -> [220( -> `pd @hv_obj __add 2` (inlet, + 2, outlet) -> print and osc~.
hvl_mctl-libpd hvl_mctl-pdlang: golden/libpd/hvl_mctl.out
	exact $@ $^
	trace $@ $^

# A `pd @hv_obj __and~f` whose canvas holds nothing: to Pd an empty sub-patch, refused.
hvl_empty-libpd hvl_empty-pdlang:
	refused $@ $^ 'a `pd @hv_obj` box whose canvas holds no box (comments at most) is not lowered by pdlang'

# `-Werror=hv-obj-subpatch`: hvl_mand's box is refused.
WERROR.hvl_werror := hv-obj-subpatch
hvl_werror-libpd hvl_werror-pdlang:
	refused $@ $^ '`pd @hv_obj __and~f`: compiled as Pd compiles it, a sub-patch named `@hv_obj`'

# A `pd @hv_obj __print` holding loadbang -> print and no let, beside osc~ 220 -> dac~: Pd's sub-patch prints.
hvl_nolet-libpd hvl_nolet-pdlang: golden/libpd/hvl_nolet.out
	exact $@ $^
	trace $@ $^
	warned $@ $^ '`pd @hv_obj __print`: compiled as Pd compiles it, a sub-patch named `@hv_obj`'

# A `pd @hv_obj __rpole~f` holding osc~ 330 -> *~ 0.25 -> dac~ and no let, beside loadbang -> print.
hvl_ndsp-libpd hvl_ndsp-pdlang: golden/libpd/hvl_ndsp.out
	exact $@ $^
	trace $@ $^
	warned $@ $^ '`pd @hv_obj __rpole~f`: compiled as Pd compiles it, a sub-patch named `@hv_obj`'

# A `pd @hv_obj __add` whose canvas holds a comment only: no box, refused.
hvl_ncomment-libpd hvl_ncomment-pdlang:
	refused $@ $^ '`pd @hv_obj __add`: a `pd @hv_obj` box whose canvas holds no box (comments at most) is not lowered by pdlang'
